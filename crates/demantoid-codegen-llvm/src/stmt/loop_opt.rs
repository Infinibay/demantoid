use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use demantoid_ast::*;
use demantoid_opt::{ParallelLoopInfo, ReductionOp};

use crate::*;

impl LlvmCodegen {
    // ==================== Pre-Loop Bounds-Check Versioning (AOT BCE) ====================

    pub(crate) fn count_stmts_and_check_versionable(stmts: &[Stmt]) -> Option<usize> {
        let mut count = 0usize;
        for s in stmts {
            count += 1;
            if count > 40 {
                return None;
            }
            match &s.kind {
                StmtKind::While { .. }
                | StmtKind::For { .. }
                | StmtKind::Next { .. }
                | StmtKind::Defer(_) => return None,
                StmtKind::Assign { value, .. } | StmtKind::TypedLet { value, .. } => {
                    count += Self::count_expr_nested_stmts_and_check(value)?;
                }
                StmtKind::Expr(e) => {
                    count += Self::count_expr_nested_stmts_and_check(e)?;
                }
                StmtKind::Return { value, guard } => {
                    if let Some(e) = value {
                        count += Self::count_expr_nested_stmts_and_check(e)?;
                    }
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        count += Self::count_expr_nested_stmts_and_check(g)?;
                    }
                }
                StmtKind::Break { guard } => {
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        count += Self::count_expr_nested_stmts_and_check(g)?;
                    }
                }
                StmtKind::Proof(_) => {}
            }
            if count > 40 {
                return None;
            }
        }
        Some(count)
    }

    pub(crate) fn count_expr_nested_stmts_and_check(expr: &Expr) -> Option<usize> {
        match &expr.kind {
            ExprKind::TrustedBlock { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::DispatchCpu { .. }
            | ExprKind::DispatchGpu { .. }
            | ExprKind::SaturatingBlock { .. }
            | ExprKind::FastMathBlock { .. } => None,
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let mut n = match cond.as_ref() {
                    IfCond::Expr(e) => Self::count_expr_nested_stmts_and_check(e)?,
                    IfCond::Binding { value, .. } => {
                        Self::count_expr_nested_stmts_and_check(value)?
                    }
                };
                n += Self::count_stmts_and_check_versionable(then_branch)?;
                for (ec, eb) in elsifs {
                    n += match ec {
                        IfCond::Expr(e) => Self::count_expr_nested_stmts_and_check(e)?,
                        IfCond::Binding { value, .. } => {
                            Self::count_expr_nested_stmts_and_check(value)?
                        }
                    };
                    n += Self::count_stmts_and_check_versionable(eb)?;
                }
                if let Some(eb) = else_branch {
                    n += Self::count_stmts_and_check_versionable(eb)?;
                }
                Some(n)
            }
            ExprKind::Match { scrutinee, arms } => {
                let mut n = Self::count_expr_nested_stmts_and_check(scrutinee)?;
                for arm in arms {
                    n += Self::count_stmts_and_check_versionable(&arm.body)?;
                }
                Some(n)
            }
            ExprKind::Binary { left, right, .. }
            | ExprKind::Index {
                base: left,
                index: right,
            } => Some(
                Self::count_expr_nested_stmts_and_check(left)?
                    + Self::count_expr_nested_stmts_and_check(right)?,
            ),
            ExprKind::Unary { expr, .. }
            | ExprKind::Spread(expr)
            | ExprKind::FieldAccess { base: expr, .. } => {
                Self::count_expr_nested_stmts_and_check(expr)
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return None;
                }
                let mut n = Self::count_expr_nested_stmts_and_check(callee)?;
                for a in args {
                    n += Self::count_expr_nested_stmts_and_check(&a.value)?;
                }
                Some(n)
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                let mut n = 0usize;
                for e in es {
                    n += Self::count_expr_nested_stmts_and_check(e)?;
                }
                Some(n)
            }
            _ => Some(0),
        }
    }

    pub(crate) fn collect_expr_array_uses<'a>(
        expr: &'a Expr,
        reads: &mut Vec<(String, &'a Expr)>,
        writes: &mut Vec<(String, &'a Expr)>,
        disqualified: &mut HashSet<String>,
        assign_counts: &mut HashMap<String, usize>,
    ) {
        match &expr.kind {
            ExprKind::Index { base, index } => {
                if let ExprKind::Ident(arr) = &base.kind {
                    reads.push((arr.clone(), index));
                } else {
                    Self::collect_expr_array_uses(base, reads, writes, disqualified, assign_counts);
                }
                Self::collect_expr_array_uses(index, reads, writes, disqualified, assign_counts);
            }
            ExprKind::Call { callee, args, .. } => {
                if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                    if let ExprKind::Ident(arr) = &base.kind {
                        if !matches!(field.as_str(), "len" | "size" | "empty?") {
                            disqualified.insert(arr.clone());
                        }
                    } else {
                        Self::collect_expr_array_uses(
                            base,
                            reads,
                            writes,
                            disqualified,
                            assign_counts,
                        );
                    }
                } else {
                    Self::collect_expr_array_uses(
                        callee,
                        reads,
                        writes,
                        disqualified,
                        assign_counts,
                    );
                }
                for a in args {
                    match &a.value.kind {
                        ExprKind::Ident(n) => {
                            disqualified.insert(n.clone());
                        }
                        ExprKind::Unary { expr: inner, .. } => {
                            if let ExprKind::Ident(n) = &inner.kind {
                                disqualified.insert(n.clone());
                            }
                            Self::collect_expr_array_uses(
                                inner,
                                reads,
                                writes,
                                disqualified,
                                assign_counts,
                            );
                        }
                        _ => Self::collect_expr_array_uses(
                            &a.value,
                            reads,
                            writes,
                            disqualified,
                            assign_counts,
                        ),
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
                    IfCond::Expr(e) => {
                        Self::collect_expr_array_uses(e, reads, writes, disqualified, assign_counts)
                    }
                    IfCond::Binding { value, .. } => Self::collect_expr_array_uses(
                        value,
                        reads,
                        writes,
                        disqualified,
                        assign_counts,
                    ),
                }
                Self::collect_loop_array_uses(
                    then_branch,
                    reads,
                    writes,
                    disqualified,
                    assign_counts,
                );
                for (ec, eb) in elsifs {
                    match ec {
                        IfCond::Expr(e) => Self::collect_expr_array_uses(
                            e,
                            reads,
                            writes,
                            disqualified,
                            assign_counts,
                        ),
                        IfCond::Binding { value, .. } => Self::collect_expr_array_uses(
                            value,
                            reads,
                            writes,
                            disqualified,
                            assign_counts,
                        ),
                    }
                    Self::collect_loop_array_uses(eb, reads, writes, disqualified, assign_counts);
                }
                if let Some(eb) = else_branch {
                    Self::collect_loop_array_uses(eb, reads, writes, disqualified, assign_counts);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                Self::collect_expr_array_uses(
                    scrutinee,
                    reads,
                    writes,
                    disqualified,
                    assign_counts,
                );
                for arm in arms {
                    Self::collect_loop_array_uses(
                        &arm.body,
                        reads,
                        writes,
                        disqualified,
                        assign_counts,
                    );
                }
            }
            ExprKind::Binary { left, right, .. } => {
                Self::collect_expr_array_uses(left, reads, writes, disqualified, assign_counts);
                Self::collect_expr_array_uses(right, reads, writes, disqualified, assign_counts);
            }
            ExprKind::Unary { expr, .. }
            | ExprKind::Spread(expr)
            | ExprKind::FieldAccess { base: expr, .. } => {
                Self::collect_expr_array_uses(expr, reads, writes, disqualified, assign_counts);
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                for e in es {
                    Self::collect_expr_array_uses(e, reads, writes, disqualified, assign_counts);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn collect_loop_array_uses<'a>(
        stmts: &'a [Stmt],
        reads: &mut Vec<(String, &'a Expr)>,
        writes: &mut Vec<(String, &'a Expr)>,
        disqualified: &mut HashSet<String>,
        assign_counts: &mut HashMap<String, usize>,
    ) {
        let visit_expr = Self::collect_expr_array_uses;

        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    *assign_counts.entry(name.clone()).or_insert(0) += 1;
                    disqualified.insert(name.clone());
                    visit_expr(value, reads, writes, disqualified, assign_counts);
                }
                StmtKind::Assign { target, op, value } => {
                    visit_expr(value, reads, writes, disqualified, assign_counts);
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(n) => {
                                *assign_counts.entry(n.clone()).or_insert(0) += 1;
                                disqualified.insert(n.clone());
                            }
                            ExprKind::Index { base, index } => {
                                if let ExprKind::Ident(arr) = &base.kind {
                                    writes.push((arr.clone(), index));
                                    if *op != AssignOp::Assign {
                                        reads.push((arr.clone(), index));
                                    }
                                } else {
                                    visit_expr(base, reads, writes, disqualified, assign_counts);
                                }
                                visit_expr(index, reads, writes, disqualified, assign_counts);
                            }
                            _ => visit_expr(lhs, reads, writes, disqualified, assign_counts),
                        },
                        AssignTarget::Tuple(names) => {
                            for n in names {
                                *assign_counts.entry(n.clone()).or_insert(0) += 1;
                                disqualified.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(targets) => {
                            for t in targets {
                                if let ExprKind::Ident(n) = &t.kind {
                                    *assign_counts.entry(n.clone()).or_insert(0) += 1;
                                    disqualified.insert(n.clone());
                                } else {
                                    visit_expr(t, reads, writes, disqualified, assign_counts);
                                }
                            }
                        }
                        AssignTarget::StructFields(fields) => {
                            for (_, n) in fields {
                                *assign_counts.entry(n.clone()).or_insert(0) += 1;
                                disqualified.insert(n.clone());
                            }
                        }
                    }
                }
                StmtKind::Expr(e) => {
                    visit_expr(e, reads, writes, disqualified, assign_counts);
                }
                StmtKind::Return { value, guard } => {
                    if let Some(e) = value {
                        visit_expr(e, reads, writes, disqualified, assign_counts);
                    }
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        visit_expr(g, reads, writes, disqualified, assign_counts);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        visit_expr(g, reads, writes, disqualified, assign_counts);
                    }
                }
                StmtKind::While { .. }
                | StmtKind::For { .. }
                | StmtKind::Defer(_)
                | StmtKind::Proof(_) => {}
            }
        }
    }

    pub(crate) fn is_pos_unit_inc_stmt(stmt: &Stmt, var: &str) -> bool {
        match &stmt.kind {
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                op: AssignOp::AddAssign,
                value,
            } if lhs == var => {
                matches!(&value.kind, ExprKind::IntLit(s) if parse_int_literal(s) == Some(1))
            }
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                op: AssignOp::Assign,
                value:
                    Expr {
                        kind:
                            ExprKind::Binary {
                                op: BinOp::Add,
                                left,
                                right,
                            },
                        ..
                    },
            } if lhs == var => {
                (matches!(&left.kind, ExprKind::Ident(l) if l == var)
                    && matches!(&right.kind, ExprKind::IntLit(s) if parse_int_literal(s) == Some(1)))
                    || (matches!(&right.kind, ExprKind::Ident(r) if r == var)
                        && matches!(&left.kind, ExprKind::IntLit(s) if parse_int_literal(s) == Some(1)))
            }
            _ => false,
        }
    }

    pub(crate) fn extract_iv_step_stmt<'a>(stmt: &'a Stmt, var: &str) -> Option<&'a Expr> {
        match &stmt.kind {
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                op: AssignOp::AddAssign,
                value,
            } if lhs == var => Some(value),
            StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                op: AssignOp::Assign,
                value:
                    Expr {
                        kind:
                            ExprKind::Binary {
                                op: BinOp::Add,
                                left,
                                right,
                            },
                        ..
                    },
            } if lhs == var => {
                if matches!(&left.kind, ExprKind::Ident(l) if l == var) {
                    Some(right)
                } else if matches!(&right.kind, ExprKind::Ident(r) if r == var) {
                    Some(left)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(crate) fn is_loop_invariant_int_expr(
        expr: &Expr,
        assigned_vars: &HashSet<String>,
        fctx: &FnEmitCtx,
    ) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_) => true,
            ExprKind::Ident(v) => {
                !assigned_vars.contains(v)
                    && fctx
                        .locals
                        .get(v)
                        .is_some_and(|s| matches!(s.ty, CgTy::I64 | CgTy::U64))
            }
            ExprKind::Binary {
                op: BinOp::Add | BinOp::Sub,
                left,
                right,
            } => {
                Self::is_loop_invariant_int_expr(left, assigned_vars, fctx)
                    && Self::is_loop_invariant_int_expr(right, assigned_vars, fctx)
            }
            _ => false,
        }
    }

    pub(crate) fn try_emit_assume_guarded_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if fctx.in_assume_guarded_loop {
            return false;
        }
        let ExprKind::Binary { op, left, right } = &cond.kind else {
            return false;
        };
        if !matches!(op, BinOp::Lt | BinOp::Le) {
            return false;
        }
        let ExprKind::Ident(iv_name) = &left.kind else {
            return false;
        };
        let Some(iv_slot) = fctx.locals.get(iv_name).cloned() else {
            return false;
        };
        if !matches!(iv_slot.ty, CgTy::I64 | CgTy::U64) {
            return false;
        }

        fn expr_mentions_ident(e: &Expr, target: &str) -> bool {
            match &e.kind {
                ExprKind::Ident(n) => n == target,
                ExprKind::Binary { left, right, .. }
                | ExprKind::Index {
                    base: left,
                    index: right,
                } => expr_mentions_ident(left, target) || expr_mentions_ident(right, target),
                ExprKind::Unary { expr, .. }
                | ExprKind::Spread(expr)
                | ExprKind::FieldAccess { base: expr, .. } => expr_mentions_ident(expr, target),
                ExprKind::Call { callee, args, .. } => {
                    expr_mentions_ident(callee, target)
                        || args.iter().any(|a| expr_mentions_ident(&a.value, target))
                }
                _ => false,
            }
        }

        fn extract_iv_plus_const(e: &Expr, iv_name: &str) -> Option<u64> {
            match &e.kind {
                ExprKind::Binary {
                    op: BinOp::Add,
                    left,
                    right,
                } => {
                    if matches!(&left.kind, ExprKind::Ident(n) if n == iv_name) {
                        if let ExprKind::IntLit(raw) = &right.kind {
                            let c = parse_int_literal(raw)?;
                            if c > 0 && c <= 16 {
                                return Some(c as u64);
                            }
                        }
                    } else if matches!(&right.kind, ExprKind::Ident(n) if n == iv_name) {
                        if let ExprKind::IntLit(raw) = &left.kind {
                            let c = parse_int_literal(raw)?;
                            if c > 0 && c <= 16 {
                                return Some(c as u64);
                            }
                        }
                    }
                    None
                }
                _ => None,
            }
        }

        // Recursively collect IV-indexed arrays, unconditional top-level `iv + c` max offsets,
        // disqualified arrays, assigned vars, and statement count (including nested `while` loops).
        #[allow(clippy::too_many_arguments)]
        fn collect_nested(
            stmts: &[Stmt],
            iv_name: &str,
            unconditional: bool,
            read_arrs: &mut HashSet<String>,
            max_top_off: &mut HashMap<String, u64>,
            disqualified: &mut HashSet<String>,
            assigned_vars: &mut HashSet<String>,
            count: &mut usize,
        ) -> bool {
            #[allow(clippy::too_many_arguments)]
            fn visit_e(
                e: &Expr,
                iv_name: &str,
                unconditional: bool,
                read_arrs: &mut HashSet<String>,
                max_top_off: &mut HashMap<String, u64>,
                disqualified: &mut HashSet<String>,
                assigned_vars: &mut HashSet<String>,
                count: &mut usize,
            ) -> bool {
                match &e.kind {
                    ExprKind::TrustedBlock { .. } | ExprKind::Lambda { .. } => false,
                    ExprKind::Index { base, index } => {
                        if let ExprKind::Ident(arr) = &base.kind {
                            if expr_mentions_ident(index, iv_name) {
                                read_arrs.insert(arr.clone());
                                if unconditional {
                                    if let Some(c) = extract_iv_plus_const(index, iv_name) {
                                        let entry = max_top_off.entry(arr.clone()).or_insert(0);
                                        if c > *entry {
                                            *entry = c;
                                        }
                                    }
                                }
                            }
                        } else if !visit_e(
                            base,
                            iv_name,
                            unconditional,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        visit_e(
                            index,
                            iv_name,
                            unconditional,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        )
                    }
                    ExprKind::Call { callee, args, block, .. } => {
                        if block.is_some() {
                            return false;
                        }
                        if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                            if let ExprKind::Ident(arr) = &base.kind {
                                if !matches!(field.as_str(), "len" | "size" | "empty?") {
                                    disqualified.insert(arr.clone());
                                }
                            } else if !visit_e(
                                base,
                                iv_name,
                                unconditional,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        } else if !visit_e(
                            callee,
                            iv_name,
                            unconditional,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        for a in args {
                            if let ExprKind::Ident(n) = &a.value.kind {
                                disqualified.insert(n.clone());
                            } else if let ExprKind::Unary { expr: inner, .. } = &a.value.kind {
                                if let ExprKind::Ident(n) = &inner.kind {
                                    disqualified.insert(n.clone());
                                }
                            }
                            if !visit_e(
                                &a.value,
                                iv_name,
                                unconditional,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        true
                    }
                    ExprKind::If {
                        cond,
                        then_branch,
                        elsifs,
                        else_branch,
                    } => {
                        match cond.as_ref() {
                            IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                                if !visit_e(
                                    c,
                                    iv_name,
                                    unconditional,
                                    read_arrs,
                                    max_top_off,
                                    disqualified,
                                    assigned_vars,
                                    count,
                                ) {
                                    return false;
                                }
                            }
                        }
                        if !collect_nested(
                            then_branch,
                            iv_name,
                            false,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        for (ec, eb) in elsifs {
                            match ec {
                                IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                                    if !visit_e(
                                        c,
                                        iv_name,
                                        false,
                                        read_arrs,
                                        max_top_off,
                                        disqualified,
                                        assigned_vars,
                                        count,
                                    ) {
                                        return false;
                                    }
                                }
                            }
                            if !collect_nested(
                                eb,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        if let Some(eb) = else_branch {
                            if !collect_nested(
                                eb,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        true
                    }
                    ExprKind::Match { scrutinee, arms } => {
                        if !visit_e(
                            scrutinee,
                            iv_name,
                            unconditional,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        for arm in arms {
                            if !collect_nested(
                                &arm.body,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        true
                    }
                    ExprKind::Binary { op, left, right } => {
                        let rhs_uncond =
                            unconditional && !matches!(op, BinOp::And | BinOp::Or);
                        visit_e(
                            left,
                            iv_name,
                            unconditional,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) && visit_e(
                            right,
                            iv_name,
                            rhs_uncond,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        )
                    }
                    ExprKind::Unary { expr, .. }
                    | ExprKind::Spread(expr)
                    | ExprKind::FieldAccess { base: expr, .. } => visit_e(
                        expr,
                        iv_name,
                        unconditional,
                        read_arrs,
                        max_top_off,
                        disqualified,
                        assigned_vars,
                        count,
                    ),
                    ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                        for x in es {
                            if !visit_e(
                                x,
                                iv_name,
                                unconditional,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        true
                    }
                    _ => true,
                }
            }

            let mut cur_uncond = unconditional;
            for s in stmts {
                *count += 1;
                if *count > 80 {
                    return false;
                }
                match &s.kind {
                    StmtKind::Defer(_) => return false,
                    StmtKind::While { cond, body, .. } => {
                        cur_uncond = false;
                        if !visit_e(
                            cond,
                            iv_name,
                            false,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) || !collect_nested(
                            body,
                            iv_name,
                            false,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                    }
                    StmtKind::For { iter, body, .. } => {
                        cur_uncond = false;
                        if !visit_e(
                            iter,
                            iv_name,
                            false,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) || !collect_nested(
                            body,
                            iv_name,
                            false,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                    }
                    StmtKind::TypedLet { name, value, .. } => {
                        if name == iv_name {
                            cur_uncond = false;
                        }
                        assigned_vars.insert(name.clone());
                        disqualified.insert(name.clone());
                        if !visit_e(
                            value,
                            iv_name,
                            cur_uncond,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                    }
                    StmtKind::Assign { target, value, .. } => {
                        if !visit_e(
                            value,
                            iv_name,
                            cur_uncond,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        match target {
                            AssignTarget::Expr(lhs) => match &lhs.kind {
                                ExprKind::Ident(n) => {
                                    if n == iv_name {
                                        cur_uncond = false;
                                    }
                                    assigned_vars.insert(n.clone());
                                    disqualified.insert(n.clone());
                                }
                                ExprKind::Index { base, index } => {
                                    if let ExprKind::Ident(arr) = &base.kind {
                                        if expr_mentions_ident(index, iv_name) {
                                            read_arrs.insert(arr.clone());
                                            if cur_uncond {
                                                if let Some(c) =
                                                    extract_iv_plus_const(index, iv_name)
                                                {
                                                    let entry = max_top_off
                                                        .entry(arr.clone())
                                                        .or_insert(0);
                                                    if c > *entry {
                                                        *entry = c;
                                                    }
                                                }
                                            }
                                        }
                                    } else if !visit_e(
                                        base,
                                        iv_name,
                                        cur_uncond,
                                        read_arrs,
                                        max_top_off,
                                        disqualified,
                                        assigned_vars,
                                        count,
                                    ) {
                                        return false;
                                    }
                                    if !visit_e(
                                        index,
                                        iv_name,
                                        cur_uncond,
                                        read_arrs,
                                        max_top_off,
                                        disqualified,
                                        assigned_vars,
                                        count,
                                    ) {
                                        return false;
                                    }
                                }
                                _ => {
                                    if !visit_e(
                                        lhs,
                                        iv_name,
                                        cur_uncond,
                                        read_arrs,
                                        max_top_off,
                                        disqualified,
                                        assigned_vars,
                                        count,
                                    ) {
                                        return false;
                                    }
                                }
                            },
                            AssignTarget::Tuple(ns) => {
                                for n in ns {
                                    if n == iv_name {
                                        cur_uncond = false;
                                    }
                                    assigned_vars.insert(n.clone());
                                    disqualified.insert(n.clone());
                                }
                            }
                            AssignTarget::Multi(ts) => {
                                for t in ts {
                                    if let ExprKind::Ident(n) = &t.kind {
                                        if n == iv_name {
                                            cur_uncond = false;
                                        }
                                        assigned_vars.insert(n.clone());
                                        disqualified.insert(n.clone());
                                    }
                                }
                            }
                            AssignTarget::StructFields(fs) => {
                                for (_, n) in fs {
                                    if n == iv_name {
                                        cur_uncond = false;
                                    }
                                    assigned_vars.insert(n.clone());
                                    disqualified.insert(n.clone());
                                }
                            }
                        }
                    }
                    StmtKind::Expr(e) => {
                        if !visit_e(
                            e,
                            iv_name,
                            cur_uncond,
                            read_arrs,
                            max_top_off,
                            disqualified,
                            assigned_vars,
                            count,
                        ) {
                            return false;
                        }
                        if matches!(&e.kind, ExprKind::If { .. } | ExprKind::Match { .. }) {
                            cur_uncond = false;
                        }
                    }
                    StmtKind::Return { value, guard } => {
                        if let Some(e) = value {
                            if !visit_e(
                                e,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                            if !visit_e(
                                g,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        cur_uncond = false;
                    }
                    StmtKind::Break { guard } | StmtKind::Next { guard } => {
                        if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                            if !visit_e(
                                g,
                                iv_name,
                                false,
                                read_arrs,
                                max_top_off,
                                disqualified,
                                assigned_vars,
                                count,
                            ) {
                                return false;
                            }
                        }
                        cur_uncond = false;
                    }
                    StmtKind::Proof(_) => {}
                }
            }
            true
        }

        let mut read_arrs: HashSet<String> = HashSet::new();
        let mut max_top_off: HashMap<String, u64> = HashMap::new();
        let mut disqualified: HashSet<String> = HashSet::new();
        let mut assigned_vars: HashSet<String> = HashSet::new();
        let mut count = 0usize;
        if !collect_nested(
            body,
            iv_name,
            true,
            &mut read_arrs,
            &mut max_top_off,
            &mut disqualified,
            &mut assigned_vars,
            &mut count,
        ) {
            return false;
        }
        if !Self::is_loop_invariant_int_expr(right, &assigned_vars, fctx) {
            return false;
        }

        let mut cands: Vec<(String, LocalSlot, u64)> = read_arrs
            .into_iter()
            .filter(|a| !disqualified.contains(a))
            .filter_map(|a| {
                let slot = fctx.locals.get(&a)?.clone();
                if let CgTy::DmArray(ref elem) = slot.ty {
                    if self.can_direct_gep_array_elem_checked(elem) {
                        let off = max_top_off.get(&a).copied().unwrap_or(0);
                        return Some((a, slot, off));
                    }
                }
                None
            })
            .collect();
        if cands.is_empty() || cands.len() > 4 {
            return false;
        }
        cands.sort_by(|a, b| a.0.cmp(&b.0));

        // Emit preheader check: `bound >= 0 && bound + max_off <= arr.len` (or `< arr.len` for `<=`).
        // Fast path gives LLVM `@llvm.assume(bound_ok)` and runs the exact same checked loop
        // so LLVM eliminates every provably-safe bounds check while preserving 100% soundness.
        let sz = self.opts.target.size_ty();
        let max_signed_sz: u64 = if sz == "i32" {
            i32::MAX as u64
        } else {
            i64::MAX as u64
        };
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let likely_md = self.likely_branch_md();
        let bound_raw = self.emit_expr(right, fctx);
        let bound_sz = self.coerce_size(bound_raw.clone());

        let mut cond_reg = if !bound_raw.ty.is_unsigned() {
            let b64 = self.coerce_val(bound_raw, &CgTy::I64);
            let nonneg = self.fresh_tmp();
            writeln!(self.body_ir, "  {nonneg} = icmp sge i64 {}, 0", b64.reg).unwrap();
            Some(nonneg)
        } else {
            None
        };

        let cmp_op = if *op == BinOp::Le { "ult" } else { "ule" };
        for (_, slot, max_off) in &cands {
            let len_gep = self.fresh_tmp();
            let len_val = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
            )
            .unwrap();
            let ok = if *max_off == 0 {
                let cmp = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cmp} = icmp {cmp_op} {sz} {}, {len_val}",
                    bound_sz.reg
                )
                .unwrap();
                cmp
            } else {
                let no_ovf = self.fresh_tmp();
                let limit_max = max_signed_sz - *max_off;
                writeln!(
                    self.body_ir,
                    "  {no_ovf} = icmp ule {sz} {}, {limit_max}",
                    bound_sz.reg
                )
                .unwrap();
                let b_plus = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {b_plus} = add {sz} {}, {}",
                    bound_sz.reg, max_off
                )
                .unwrap();
                let cmp = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cmp} = icmp {cmp_op} {sz} {b_plus}, {len_val}"
                )
                .unwrap();
                let both = self.fresh_tmp();
                writeln!(self.body_ir, "  {both} = and i1 {no_ovf}, {cmp}").unwrap();
                both
            };
            cond_reg = match cond_reg {
                None => Some(ok),
                Some(prev) => {
                    let combined = self.fresh_tmp();
                    writeln!(self.body_ir, "  {combined} = and i1 {prev}, {ok}").unwrap();
                    Some(combined)
                }
            };
        }
        let guard_reg = cond_reg.unwrap();

        let fast_lbl = self.fresh_lbl("while_bce_fast");
        let slow_lbl = self.fresh_lbl("while_bce_slow");
        let done_lbl = self.fresh_lbl("while_bce_done");
        writeln!(
            self.body_ir,
            "  br i1 {guard_reg}, label %{fast_lbl}, label %{slow_lbl}, !prof !{likely_md}"
        )
        .unwrap();

        let saved_in_ver = fctx.in_versioned_loop;
        let saved_in_assume = fctx.in_assume_guarded_loop;
        fctx.in_assume_guarded_loop = true;

        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        writeln!(self.body_ir, "  call void @llvm.assume(i1 {guard_reg})").unwrap();
        self.stats.assumes_emitted += 1;
        // Keep `in_versioned_loop = false` on the fast path so innermost leaf loops
        // (e.g., merge loops and copy loops inside an outer pass loop) can still run
        // pre-loop BCE versioning and emit unchecked + `!noalias` fast paths.
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        let fast_term = fctx.terminated;
        if !fast_term {
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        }
        fctx.terminated = false;

        writeln!(self.body_ir, "{slow_lbl}:").unwrap();
        fctx.in_versioned_loop = true;
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        let slow_term = fctx.terminated;
        if !slow_term {
            writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();
        }
        fctx.in_versioned_loop = saved_in_ver;
        fctx.in_assume_guarded_loop = saved_in_assume;

        if fast_term && slow_term {
            fctx.terminated = true;
        } else {
            fctx.terminated = false;
            writeln!(self.body_ir, "{done_lbl}:").unwrap();
        }
        true
    }

    pub(crate) fn try_emit_versioned_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if Self::count_stmts_and_check_versionable(body).is_none()
            || Self::count_expr_nested_stmts_and_check(cond).is_none()
        {
            return self.try_emit_assume_guarded_while(cond, contracts, body, vectorize, fctx);
        }
        let mut reads: Vec<(String, &Expr)> = Vec::new();
        let mut writes: Vec<(String, &Expr)> = Vec::new();
        let mut disqualified: HashSet<String> = HashSet::new();
        let mut assign_counts: HashMap<String, usize> = HashMap::new();
        Self::collect_expr_array_uses(
            cond,
            &mut reads,
            &mut writes,
            &mut disqualified,
            &mut assign_counts,
        );
        Self::collect_loop_array_uses(
            body,
            &mut reads,
            &mut writes,
            &mut disqualified,
            &mut assign_counts,
        );
        let assigned_vars: HashSet<String> = assign_counts.keys().cloned().collect();
        if reads.is_empty() && writes.is_empty() {
            return self.try_emit_versioned_push_while(
                cond,
                contracts,
                body,
                vectorize,
                &assign_counts,
                &assigned_vars,
                fctx,
            );
        }

        // Collect single-assignment top-level local aliases (e.g. `tw_idx = j * step`).
        let mut local_aliases: HashMap<String, &Expr> = HashMap::new();
        for s in body {
            if let StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                op: AssignOp::Assign,
                value,
            } = &s.kind
            {
                if assign_counts.get(lhs).copied() == Some(1) {
                    local_aliases.insert(lhs.clone(), value);
                }
            }
        }

        // Candidate arrays: DmArray locals with direct checked GEP support, not disqualified.
        let mut read_set: HashSet<String> = HashSet::new();
        let mut write_set: HashSet<String> = HashSet::new();
        let mut all_arr_uses: HashMap<String, Vec<&Expr>> = HashMap::new();
        for (a, idx) in &reads {
            read_set.insert(a.clone());
            all_arr_uses.entry(a.clone()).or_default().push(*idx);
        }
        for (a, idx) in &writes {
            write_set.insert(a.clone());
            all_arr_uses.entry(a.clone()).or_default().push(*idx);
        }

        // Try Pattern B (2-way merge: `while i < mid && j < right`) first, then Pattern A.
        if self.try_emit_versioned_merge_while(
            cond,
            contracts,
            body,
            vectorize,
            &all_arr_uses,
            &read_set,
            &write_set,
            &disqualified,
            &assign_counts,
            &assigned_vars,
            fctx,
        ) {
            return true;
        }

        self.try_emit_versioned_counted_while(
            cond,
            contracts,
            body,
            vectorize,
            &all_arr_uses,
            &read_set,
            &write_set,
            &disqualified,
            &assign_counts,
            &assigned_vars,
            &local_aliases,
            fctx,
        )
    }

    /// Emit non-overlap check for `(r_arr, w_arr)` data buffers and return `i1` reg.
    pub(crate) fn emit_non_overlap_check(
        &mut self,
        r_data: &str,
        r_len: &str,
        r_esz: usize,
        w_data: &str,
        w_len: &str,
        w_esz: usize,
    ) -> String {
        let sz = self.opts.target.size_ty();
        let r_start = self.fresh_tmp();
        let w_start = self.fresh_tmp();
        let r_bytes = self.fresh_tmp();
        let w_bytes = self.fresh_tmp();
        let r_end = self.fresh_tmp();
        let w_end = self.fresh_tmp();
        let r_no_wrap = self.fresh_tmp();
        let w_no_wrap = self.fresh_tmp();
        let r_before_w = self.fresh_tmp();
        let w_before_r = self.fresh_tmp();
        let disj = self.fresh_tmp();
        let no_wrap = self.fresh_tmp();
        let ok = self.fresh_tmp();
        writeln!(self.body_ir, "  {r_start} = ptrtoint ptr {r_data} to {sz}").unwrap();
        writeln!(self.body_ir, "  {w_start} = ptrtoint ptr {w_data} to {sz}").unwrap();
        writeln!(self.body_ir, "  {r_bytes} = mul {sz} {r_len}, {r_esz}").unwrap();
        writeln!(self.body_ir, "  {w_bytes} = mul {sz} {w_len}, {w_esz}").unwrap();
        writeln!(self.body_ir, "  {r_end} = add {sz} {r_start}, {r_bytes}").unwrap();
        writeln!(self.body_ir, "  {w_end} = add {sz} {w_start}, {w_bytes}").unwrap();
        writeln!(
            self.body_ir,
            "  {r_no_wrap} = icmp uge {sz} {r_end}, {r_start}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {w_no_wrap} = icmp uge {sz} {w_end}, {w_start}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {r_before_w} = icmp ule {sz} {r_end}, {w_start}"
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {w_before_r} = icmp ule {sz} {w_end}, {r_start}"
        )
        .unwrap();
        writeln!(self.body_ir, "  {disj} = or i1 {r_before_w}, {w_before_r}").unwrap();
        writeln!(self.body_ir, "  {no_wrap} = and i1 {r_no_wrap}, {w_no_wrap}").unwrap();
        writeln!(self.body_ir, "  {ok} = and i1 {no_wrap}, {disj}").unwrap();
        ok
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn emit_versioned_fast_slow(
        &mut self,
        guard_reg: &str,
        unchecked_map: HashMap<String, UncheckedArrayInfo>,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        fctx: &mut FnEmitCtx,
    ) {
        let likely_md = self.likely_branch_md();
        let fast_lbl = self.fresh_lbl("while_fast");
        let slow_lbl = self.fresh_lbl("while_slow");
        let done_lbl = self.fresh_lbl("while_ver_done");
        writeln!(
            self.body_ir,
            "  br i1 {guard_reg}, label %{fast_lbl}, label %{slow_lbl}, !prof !{likely_md}"
        )
        .unwrap();

        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        let prev_in_ver = fctx.in_versioned_loop;
        let prev_unchecked = std::mem::replace(&mut fctx.unchecked_arrays, unchecked_map);
        fctx.in_versioned_loop = true;
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        fctx.unchecked_arrays = prev_unchecked;
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{slow_lbl}:").unwrap();
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        fctx.in_versioned_loop = prev_in_ver;
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{done_lbl}:").unwrap();
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_emit_versioned_merge_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        all_arr_uses: &HashMap<String, Vec<&Expr>>,
        read_set: &HashSet<String>,
        write_set: &HashSet<String>,
        disqualified: &HashSet<String>,
        assign_counts: &HashMap<String, usize>,
        assigned_vars: &HashSet<String>,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        // Match `while i < mid && j < right`
        let ExprKind::Binary {
            op: BinOp::And,
            left,
            right,
        } = &cond.kind
        else {
            return false;
        };
        let (
            ExprKind::Binary {
                op: BinOp::Lt,
                left: l1,
                right: mid_expr,
            },
            ExprKind::Binary {
                op: BinOp::Lt,
                left: l2,
                right: right_expr,
            },
        ) = (&left.kind, &right.kind)
        else {
            return false;
        };
        let (ExprKind::Ident(iv_i), ExprKind::Ident(iv_j)) = (&l1.kind, &l2.kind) else {
            return false;
        };
        if iv_i == iv_j {
            return false;
        }
        let (Some(slot_i), Some(slot_j)) = (
            fctx.locals.get(iv_i).cloned(),
            fctx.locals.get(iv_j).cloned(),
        ) else {
            return false;
        };
        if !matches!(slot_i.ty, CgTy::I64) || !matches!(slot_j.ty, CgTy::I64) {
            return false;
        }
        if !Self::is_loop_invariant_int_expr(mid_expr, assigned_vars, fctx)
            || !Self::is_loop_invariant_int_expr(right_expr, assigned_vars, fctx)
        {
            return false;
        }
        // Verify `iv_i` and `iv_j` are each assigned exactly once (inside the if/else branches)
        // as `+= 1`, and check optional `k += 1` top-level counter.
        if assign_counts.get(iv_i).copied() != Some(1)
            || assign_counts.get(iv_j).copied() != Some(1)
        {
            return false;
        }
        let mut found_if_inc = false;
        let mut k_var: Option<String> = None;
        for s in body {
            if let StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        then_branch,
                        elsifs,
                        else_branch: Some(else_body),
                        ..
                    },
                ..
            }) = &s.kind
            {
                if elsifs.is_empty() {
                    let then_i = then_branch
                        .iter()
                        .any(|st| Self::is_pos_unit_inc_stmt(st, iv_i));
                    let else_j = else_body
                        .iter()
                        .any(|st| Self::is_pos_unit_inc_stmt(st, iv_j));
                    let then_j = then_branch
                        .iter()
                        .any(|st| Self::is_pos_unit_inc_stmt(st, iv_j));
                    let else_i = else_body
                        .iter()
                        .any(|st| Self::is_pos_unit_inc_stmt(st, iv_i));
                    if (then_i && else_j && !then_j && !else_i)
                        || (then_j && else_i && !then_i && !else_j)
                    {
                        found_if_inc = true;
                    }
                }
            } else if let StmtKind::Assign {
                target:
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(lhs),
                        ..
                    }),
                ..
            } = &s.kind
            {
                if lhs != iv_i
                    && lhs != iv_j
                    && assign_counts.get(lhs).copied() == Some(1)
                    && Self::is_pos_unit_inc_stmt(s, lhs)
                    && fctx
                        .locals
                        .get(lhs)
                        .is_some_and(|sl| matches!(sl.ty, CgTy::I64))
                {
                    k_var = Some(lhs.clone());
                }
            }
        }
        if !found_if_inc {
            return false;
        }

        // Classify each candidate array's index uses (`i`, `j`, or `k`).
        #[derive(Clone, Copy)]
        enum MergeIdxKind {
            I,
            J,
            K,
        }
        let mut guarded_arrs: Vec<(String, LocalSlot, CgTy, Vec<MergeIdxKind>)> = Vec::new();
        let mut arr_names: Vec<&String> = all_arr_uses.keys().collect();
        arr_names.sort();
        for arr_name in arr_names {
            if disqualified.contains(arr_name) {
                continue;
            }
            let Some(slot) = fctx.locals.get(arr_name).cloned() else {
                continue;
            };
            let CgTy::DmArray(elem) = slot.ty.clone() else {
                continue;
            };
            if !self.can_direct_gep_array_elem_checked(&elem) {
                continue;
            }
            let uses = &all_arr_uses[arr_name];
            let mut kinds = Vec::new();
            let mut all_ok = true;
            for idx_e in uses {
                if let ExprKind::Ident(v) = &idx_e.kind {
                    if v == iv_i {
                        kinds.push(MergeIdxKind::I);
                    } else if v == iv_j {
                        kinds.push(MergeIdxKind::J);
                    } else if k_var.as_deref() == Some(v.as_str()) {
                        kinds.push(MergeIdxKind::K);
                    } else {
                        all_ok = false;
                        break;
                    }
                } else {
                    all_ok = false;
                    break;
                }
            }
            if all_ok && !kinds.is_empty() {
                guarded_arrs.push((arr_name.clone(), slot, *elem, kinds));
            }
        }
        if guarded_arrs.is_empty() {
            return false;
        }

        // Zero-trip fast skip: if `!(i < mid && j < right)`, skip the entire BCE guard!
        let sz = self.opts.target.size_ty();
        let i_init = self.load_slot(&slot_i);
        let j_init = self.load_slot(&slot_j);
        let mid_v = self.emit_expr(mid_expr, fctx);
        let mid_i64 = self.coerce_val(mid_v, &CgTy::I64);
        let right_v = self.emit_expr(right_expr, fctx);
        let right_i64 = self.coerce_val(right_v, &CgTy::I64);

        let skip_lbl = self.fresh_lbl("while_merge_skip");
        let guard_lbl = self.fresh_lbl("while_merge_guard");
        let has_i = self.fresh_tmp();
        let has_j = self.fresh_tmp();
        let has_both = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {has_i} = icmp slt i64 {}, {}",
            i_init.reg, mid_i64.reg
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  {has_j} = icmp slt i64 {}, {}",
            j_init.reg, right_i64.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  {has_both} = and i1 {has_i}, {has_j}").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {has_both}, label %{guard_lbl}, label %{skip_lbl}"
        )
        .unwrap();
        writeln!(self.body_ir, "{guard_lbl}:").unwrap();

        let mut conds: Vec<String> = Vec::new();
        let mut push_icmp = |this: &mut Self, pred: &str, ty: &str, a: &str, b: &str| {
            let t = this.fresh_tmp();
            writeln!(this.body_ir, "  {t} = icmp {pred} {ty} {a}, {b}").unwrap();
            conds.push(t);
        };
        push_icmp(self, "sge", "i64", &i_init.reg, "0");
        push_icmp(self, "sge", "i64", &j_init.reg, "0");
        push_icmp(self, "sle", "i64", &i_init.reg, &mid_i64.reg);
        push_icmp(self, "sle", "i64", &j_init.reg, &right_i64.reg);
        push_icmp(self, "sle", "i64", &mid_i64.reg, "9223372036854775806");
        push_icmp(self, "sle", "i64", &right_i64.reg, "9223372036854775806");

        let k_end_128: Option<String> = if let Some(ref kv) = k_var {
            let slot_k = fctx.locals[kv].clone();
            let k_init = self.load_slot(&slot_k);
            push_icmp(self, "sge", "i64", &k_init.reg, "0");
            // Compute `(mid - i) + (right - j)` directly in `i128` after `zext` so LLVM can
            // algebraically cancel `k + (mid - i) + (right - j)` -> `right` when `k == i && j == mid`.
            let i128_v = self.fresh_tmp();
            let j128_v = self.fresh_tmp();
            let m128_v = self.fresh_tmp();
            let r128_v = self.fresh_tmp();
            let k128 = self.fresh_tmp();
            let ri128 = self.fresh_tmp();
            let rj128 = self.fresh_tmp();
            let s1 = self.fresh_tmp();
            let k_end = self.fresh_tmp();
            writeln!(self.body_ir, "  {i128_v} = zext i64 {} to i128", i_init.reg).unwrap();
            writeln!(self.body_ir, "  {j128_v} = zext i64 {} to i128", j_init.reg).unwrap();
            writeln!(self.body_ir, "  {m128_v} = zext i64 {} to i128", mid_i64.reg).unwrap();
            writeln!(self.body_ir, "  {r128_v} = zext i64 {} to i128", right_i64.reg).unwrap();
            writeln!(self.body_ir, "  {k128} = zext i64 {} to i128", k_init.reg).unwrap();
            writeln!(self.body_ir, "  {ri128} = sub i128 {m128_v}, {i128_v}").unwrap();
            writeln!(self.body_ir, "  {rj128} = sub i128 {r128_v}, {j128_v}").unwrap();
            writeln!(self.body_ir, "  {s1} = add i128 {k128}, {ri128}").unwrap();
            writeln!(self.body_ir, "  {k_end} = add i128 {s1}, {rj128}").unwrap();
            push_icmp(self, "ule", "i128", &k_end, "9223372036854775806");
            Some(k_end)
        } else {
            None
        };

        let mid_sz = self.coerce_size(mid_i64.clone());
        let right_sz = self.coerce_size(right_i64.clone());

        let mut hoisted: Vec<(String, String, String, usize)> = Vec::new();
        for (arr_name, slot, elem, kinds) in &guarded_arrs {
            let (data_ptr, len_val) = self.hoist_array_data_and_len(&slot.ptr);
            let mut need_i = false;
            let mut need_j = false;
            let mut need_k = false;
            for k in kinds {
                match k {
                    MergeIdxKind::I => need_i = true,
                    MergeIdxKind::J => need_j = true,
                    MergeIdxKind::K => need_k = true,
                }
            }
            if need_i {
                push_icmp(self, "ule", sz, &mid_sz.reg, &len_val);
            }
            if need_j {
                push_icmp(self, "ule", sz, &right_sz.reg, &len_val);
            }
            if need_k {
                if let Some(ref ke128) = k_end_128 {
                    let len128 = self.fresh_tmp();
                    writeln!(self.body_ir, "  {len128} = zext {sz} {len_val} to i128").unwrap();
                    push_icmp(self, "ule", "i128", ke128, &len128);
                }
            }
            let esz = elem
                .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                .max(1);
            hoisted.push((arr_name.clone(), data_ptr, len_val, esz));
        }

        // If there is a single read-only array and a single write-only array (e.g. `src` and `dst`),
        // attach disjoint `!alias.scope`/`!noalias` metadata (guaranteed disjoint outside `trusted`
        // blocks by Demantoid MVS Rule 3 `M0004` + unique `DmArray` buffer ownership).
        let mut alias_map: HashMap<String, (usize, usize)> = HashMap::new();
        let ro_arrs: Vec<_> = hoisted
            .iter()
            .filter(|(n, _, _, _)| read_set.contains(n) && !write_set.contains(n))
            .collect();
        let wo_arrs: Vec<_> = hoisted
            .iter()
            .filter(|(n, _, _, _)| write_set.contains(n) && !read_set.contains(n))
            .collect();
        if ro_arrs.len() == 1 && wo_arrs.len() == 1 {
            let (r_name, r_data, r_len, r_esz) = ro_arrs[0];
            let (w_name, w_data, w_len, w_esz) = wo_arrs[0];
            if fctx.in_trusted_block {
                let disj =
                    self.emit_non_overlap_check(r_data, r_len, *r_esz, w_data, w_len, *w_esz);
                conds.push(disj);
            }
            let (list_r, list_w) = self.alloc_noalias_pair_mds();
            alias_map.insert(r_name.clone(), (list_r, list_w));
            alias_map.insert(w_name.clone(), (list_w, list_r));
        }

        let mut guard = conds[0].clone();
        for c in &conds[1..] {
            let next = self.fresh_tmp();
            writeln!(self.body_ir, "  {next} = and i1 {guard}, {c}").unwrap();
            guard = next;
        }

        let mut unchecked_map = HashMap::new();
        for (arr_name, data_ptr, _, _) in hoisted {
            let alias_mds = alias_map.get(&arr_name).copied();
            unchecked_map.insert(
                arr_name,
                UncheckedArrayInfo {
                    data_ptr,
                    alias_mds,
                },
            );
        }

        self.emit_versioned_fast_slow(&guard, unchecked_map, cond, contracts, body, vectorize, fctx);
        writeln!(self.body_ir, "  br label %{skip_lbl}").unwrap();
        writeln!(self.body_ir, "{skip_lbl}:").unwrap();
        true
    }

    /// AOT pre-loop capacity-versioning for counted `push!` fill/init loops:
    /// `while iv < end { arr.push!(val); ...; iv += 1 }`.
    /// When `arr.len + iters * max_pushes_per_iter <= arr.cap` holds at loop entry,
    /// the fast path hoists `arr.data`, tracks `arr.len` in a local SSA slot, eliminates
    /// per-iteration `len < cap` branches & `@dm_rt_array_grow_one` calls, and writes back
    /// `arr.len` once on loop exit — unlocking `llvm.memset` / vectorization automatically.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_emit_versioned_push_while(
        &mut self,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        vectorize: bool,
        assign_counts: &HashMap<String, usize>,
        assigned_vars: &HashSet<String>,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if !contracts.is_empty() {
            return false;
        }
        let ExprKind::Binary {
            op: cmp_op @ (BinOp::Lt | BinOp::Le),
            left,
            right: end_expr,
        } = &cond.kind
        else {
            return false;
        };
        let ExprKind::Ident(iv_name) = &left.kind else {
            return false;
        };
        let Some(iv_slot) = fctx.locals.get(iv_name).cloned() else {
            return false;
        };
        if !matches!(iv_slot.ty, CgTy::I64 | CgTy::U64) {
            return false;
        }
        let is_signed = matches!(iv_slot.ty, CgTy::I64);
        if !Self::is_loop_invariant_int_expr(end_expr, assigned_vars, fctx) {
            return false;
        }
        if assign_counts.get(iv_name).copied() != Some(1) {
            return false;
        }
        if !body.iter().any(|s| Self::is_pos_unit_inc_stmt(s, iv_name)) {
            return false;
        }

        // Collect all `arr.push!(val)` max-pushes-per-iteration and disqualify any variable
        // referenced anywhere outside its own `arr.push!(arg)` receiver (so `arr.len`/self-alias
        // can never observe stale header state before post-loop write-back). Also reject `return`
        // so loop exits always pass through the write-back epilogue.
        fn mark_expr_idents(e: &Expr, out: &mut HashSet<String>) {
            match &e.kind {
                ExprKind::Ident(n) => {
                    out.insert(n.clone());
                }
                ExprKind::Binary { left, right, .. }
                | ExprKind::Index {
                    base: left,
                    index: right,
                } => {
                    mark_expr_idents(left, out);
                    mark_expr_idents(right, out);
                }
                ExprKind::Unary { expr, .. }
                | ExprKind::Spread(expr)
                | ExprKind::FieldAccess { base: expr, .. } => mark_expr_idents(expr, out),
                ExprKind::Call { callee, args, .. } => {
                    mark_expr_idents(callee, out);
                    for a in args {
                        mark_expr_idents(&a.value, out);
                    }
                }
                ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                    for x in es {
                        mark_expr_idents(x, out);
                    }
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    match cond.as_ref() {
                        IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                            mark_expr_idents(c, out)
                        }
                    }
                    for s in then_branch {
                        mark_stmt_idents(s, out);
                    }
                    for (ec, eb) in elsifs {
                        match ec {
                            IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                                mark_expr_idents(c, out)
                            }
                        }
                        for s in eb {
                            mark_stmt_idents(s, out);
                        }
                    }
                    if let Some(eb) = else_branch {
                        for s in eb {
                            mark_stmt_idents(s, out);
                        }
                    }
                }
                ExprKind::Match { scrutinee, arms } => {
                    mark_expr_idents(scrutinee, out);
                    for arm in arms {
                        for s in &arm.body {
                            mark_stmt_idents(s, out);
                        }
                    }
                }
                _ => {}
            }
        }
        fn mark_stmt_idents(s: &Stmt, out: &mut HashSet<String>) {
            match &s.kind {
                StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                    mark_expr_idents(e, out)
                }
                StmtKind::Assign { target, value, .. } => {
                    mark_expr_idents(value, out);
                    match target {
                        AssignTarget::Expr(e) => mark_expr_idents(e, out),
                        AssignTarget::Tuple(ns) => {
                            for n in ns {
                                out.insert(n.clone());
                            }
                        }
                        AssignTarget::Multi(ts) => {
                            for t in ts {
                                mark_expr_idents(t, out);
                            }
                        }
                        AssignTarget::StructFields(fs) => {
                            for (_, n) in fs {
                                out.insert(n.clone());
                            }
                        }
                    }
                }
                StmtKind::Return { value, guard } => {
                    if let Some(e) = value {
                        mark_expr_idents(e, out);
                    }
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        mark_expr_idents(g, out);
                    }
                }
                StmtKind::Break { guard } | StmtKind::Next { guard } => {
                    if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                        mark_expr_idents(g, out);
                    }
                }
                _ => {}
            }
        }

        fn analyze_stmts(
            stmts: &[Stmt],
            disq: &mut HashSet<String>,
        ) -> Option<HashMap<String, u64>> {
            let mut totals: HashMap<String, u64> = HashMap::new();
            for s in stmts {
                match &s.kind {
                    StmtKind::Return { .. }
                    | StmtKind::While { .. }
                    | StmtKind::For { .. }
                    | StmtKind::Next { .. }
                    | StmtKind::Defer(_) => return None,
                    StmtKind::Expr(e) => {
                        let sub = analyze_expr(e, disq)?;
                        for (k, v) in sub {
                            *totals.entry(k).or_insert(0) += v;
                        }
                    }
                    StmtKind::TypedLet { name, value, .. } => {
                        disq.insert(name.clone());
                        mark_expr_idents(value, disq);
                    }
                    StmtKind::Assign { target, value, .. } => {
                        mark_expr_idents(value, disq);
                        match target {
                            AssignTarget::Expr(e) => mark_expr_idents(e, disq),
                            AssignTarget::Tuple(ns) => {
                                for n in ns {
                                    disq.insert(n.clone());
                                }
                            }
                            AssignTarget::Multi(ts) => {
                                for t in ts {
                                    mark_expr_idents(t, disq);
                                }
                            }
                            AssignTarget::StructFields(fs) => {
                                for (_, n) in fs {
                                    disq.insert(n.clone());
                                }
                            }
                        }
                    }
                    StmtKind::Break { guard } => {
                        if let Some(PostfixGuard::If(g) | PostfixGuard::Unless(g)) = guard {
                            mark_expr_idents(g, disq);
                        }
                    }
                    StmtKind::Proof(_) => {}
                }
            }
            Some(totals)
        }

        fn analyze_expr(e: &Expr, disq: &mut HashSet<String>) -> Option<HashMap<String, u64>> {
            match &e.kind {
                ExprKind::Call {
                    callee,
                    args,
                    block: None,
                    ..
                } => {
                    if let ExprKind::FieldAccess { base, field, .. } = &callee.kind {
                        if field == "push!" && args.len() == 1 {
                            if let ExprKind::Ident(arr_name) = &base.kind {
                                mark_expr_idents(&args[0].value, disq);
                                let mut m = HashMap::new();
                                m.insert(arr_name.clone(), 1);
                                return Some(m);
                            }
                        }
                    }
                    mark_expr_idents(e, disq);
                    Some(HashMap::new())
                }
                ExprKind::If {
                    cond,
                    then_branch,
                    elsifs,
                    else_branch,
                } => {
                    match cond.as_ref() {
                        IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                            mark_expr_idents(c, disq)
                        }
                    }
                    let mut merged = analyze_stmts(then_branch, disq)?;
                    for (ec, eb) in elsifs {
                        match ec {
                            IfCond::Expr(c) | IfCond::Binding { value: c, .. } => {
                                mark_expr_idents(c, disq)
                            }
                        }
                        let bm = analyze_stmts(eb, disq)?;
                        for (k, v) in bm {
                            let entry = merged.entry(k).or_insert(0);
                            if v > *entry {
                                *entry = v;
                            }
                        }
                    }
                    if let Some(eb) = else_branch {
                        let bm = analyze_stmts(eb, disq)?;
                        for (k, v) in bm {
                            let entry = merged.entry(k).or_insert(0);
                            if v > *entry {
                                *entry = v;
                            }
                        }
                    }
                    Some(merged)
                }
                ExprKind::Match { scrutinee, arms } => {
                    mark_expr_idents(scrutinee, disq);
                    let mut merged: HashMap<String, u64> = HashMap::new();
                    for arm in arms {
                        let bm = analyze_stmts(&arm.body, disq)?;
                        for (k, v) in bm {
                            let entry = merged.entry(k).or_insert(0);
                            if v > *entry {
                                *entry = v;
                            }
                        }
                    }
                    Some(merged)
                }
                _ => {
                    mark_expr_idents(e, disq);
                    Some(HashMap::new())
                }
            }
        }

        let mut disq: HashSet<String> = HashSet::new();
        mark_expr_idents(cond, &mut disq);
        let Some(push_counts) = analyze_stmts(body, &mut disq) else {
            return false;
        };

        let mut push_cands: Vec<(String, LocalSlot, u64)> = push_counts
            .into_iter()
            .filter(|(name, cnt)| {
                *cnt >= 1
                    && *cnt <= 4
                    && !disq.contains(name)
                    && !fctx.active_stack_promoted_arrays.contains(name)
            })
            .filter_map(|(name, cnt)| {
                let slot = fctx.locals.get(&name)?.clone();
                if let CgTy::DmArray(ref elem) = slot.ty {
                    if !elem.is_aggregate() && self.can_direct_gep_array_elem_checked(elem) {
                        return Some((name, slot, cnt));
                    }
                }
                None
            })
            .collect();
        if push_cands.is_empty() || push_cands.len() > 4 {
            return false;
        }
        push_cands.sort_by(|a, b| a.0.cmp(&b.0));

        // Emit pre-loop guard verifying `len + iters * max_pushes <= cap` in `i128` (zero overflow).
        let sz = self.opts.target.size_ty();
        let max_signed_sz: u64 = if sz == "i32" {
            i32::MAX as u64
        } else {
            i64::MAX as u64
        };
        let hdr_tbaa = self.tbaa_dm_array_hdr_md();
        let len_range = self.nonneg_size_range_md();
        let iv_init = self.load_slot(&iv_slot);
        let end_v = self.emit_expr(end_expr, fctx);
        let end_ty_v = self.coerce_val(end_v, &iv_slot.ty);

        let mut conds: Vec<String> = Vec::new();
        let mut push_icmp = |this: &mut Self, pred: &str, ty: &str, a: &str, b: &str| {
            let t = this.fresh_tmp();
            writeln!(this.body_ir, "  {t} = icmp {pred} {ty} {a}, {b}").unwrap();
            conds.push(t);
        };

        if is_signed {
            push_icmp(self, "sge", "i64", &iv_init.reg, "0");
            push_icmp(self, "sge", "i64", &end_ty_v.reg, "0");
            push_icmp(self, "sle", "i64", &iv_init.reg, &end_ty_v.reg);
            push_icmp(self, "sle", "i64", &end_ty_v.reg, "9223372036854775806");
        } else {
            push_icmp(self, "ule", "i64", &iv_init.reg, &end_ty_v.reg);
            push_icmp(self, "ule", "i64", &end_ty_v.reg, "18446744073709551614");
        }

        let iv_128 = self.fresh_tmp();
        let end_128 = self.fresh_tmp();
        let diff_128 = self.fresh_tmp();
        writeln!(self.body_ir, "  {iv_128} = zext i64 {} to i128", iv_init.reg).unwrap();
        writeln!(self.body_ir, "  {end_128} = zext i64 {} to i128", end_ty_v.reg).unwrap();
        writeln!(self.body_ir, "  {diff_128} = sub i128 {end_128}, {iv_128}").unwrap();
        let iters_128 = if *cmp_op == BinOp::Le {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = add i128 {diff_128}, 1").unwrap();
            t
        } else {
            diff_128
        };

        // Load `(data, len, cap)` for each candidate and check `len + iters * max_k <= cap`.
        let mut hoisted: Vec<(String, String, String, String, String)> = Vec::new();
        for (arr_name, slot, max_k) in &push_cands {
            let data_ptr = self.fresh_tmp();
            let len_gep = self.fresh_tmp();
            let len_val = self.fresh_tmp();
            let cap_gep = self.fresh_tmp();
            let cap_val = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {data_ptr} = load ptr, ptr {}, !tbaa !{hdr_tbaa}",
                slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {len_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 1",
                slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {len_val} = load {sz}, ptr {len_gep}, !tbaa !{hdr_tbaa}, !range !{len_range}"
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {cap_gep} = getelementptr inbounds nuw %DmArray, ptr {}, i32 0, i32 2",
                slot.ptr
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  {cap_val} = load {sz}, ptr {cap_gep}, !tbaa !{hdr_tbaa}"
            )
            .unwrap();

            let len_128 = self.fresh_tmp();
            let cap_128 = self.fresh_tmp();
            writeln!(self.body_ir, "  {len_128} = zext {sz} {len_val} to i128").unwrap();
            writeln!(self.body_ir, "  {cap_128} = zext {sz} {cap_val} to i128").unwrap();
            let add_128 = if *max_k == 1 {
                iters_128.clone()
            } else {
                let m = self.fresh_tmp();
                writeln!(self.body_ir, "  {m} = mul i128 {iters_128}, {max_k}").unwrap();
                m
            };
            let need_128 = self.fresh_tmp();
            writeln!(self.body_ir, "  {need_128} = add i128 {len_128}, {add_128}").unwrap();
            push_icmp(self, "ule", "i128", &need_128, &cap_128);
            push_icmp(
                self,
                "ule",
                "i128",
                &need_128,
                &max_signed_sz.to_string(),
            );
            hoisted.push((arr_name.clone(), data_ptr, len_gep, len_val, slot.ptr.clone()));
        }

        let mut guard = conds[0].clone();
        for c in &conds[1..] {
            let next = self.fresh_tmp();
            writeln!(self.body_ir, "  {next} = and i1 {guard}, {c}").unwrap();
            guard = next;
        }

        // Attach disjoint MVS `!alias.scope` / `!noalias` when pushing to 2 distinct arrays
        // in the same loop (e.g. `src` and `decomp`, or `arr` and `aux`).
        let mut alias_map: HashMap<String, (usize, usize)> = HashMap::new();
        if !fctx.in_trusted_block && hoisted.len() == 2 {
            let (list_a, list_b) = self.alloc_noalias_pair_mds();
            alias_map.insert(hoisted[0].0.clone(), (list_a, list_b));
            alias_map.insert(hoisted[1].0.clone(), (list_b, list_a));
        }

        let likely_md = self.likely_branch_md();
        let fast_lbl = self.fresh_lbl("while_push_fast");
        let slow_lbl = self.fresh_lbl("while_push_slow");
        let done_lbl = self.fresh_lbl("while_push_done");
        writeln!(
            self.body_ir,
            "  br i1 {guard}, label %{fast_lbl}, label %{slow_lbl}, !prof !{likely_md}"
        )
        .unwrap();

        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        let mut push_map: HashMap<String, UncheckedPushInfo> = HashMap::new();
        let mut writebacks: Vec<(String, String)> = Vec::new();
        for (arr_name, data_ptr, len_gep, len_val, _) in &hoisted {
            let len_slot_ptr = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {len_slot_ptr} = alloca {sz}").unwrap();
            writeln!(self.body_ir, "  store {sz} {len_val}, ptr {len_slot_ptr}").unwrap();
            push_map.insert(
                arr_name.clone(),
                UncheckedPushInfo {
                    data_ptr: data_ptr.clone(),
                    len_slot_ptr: len_slot_ptr.clone(),
                    alias_mds: alias_map.get(arr_name).copied(),
                },
            );
            writebacks.push((len_slot_ptr, len_gep.clone()));
        }

        let prev_in_ver = fctx.in_versioned_loop;
        let prev_push = std::mem::replace(&mut fctx.unchecked_push_arrays, push_map);
        fctx.in_versioned_loop = true;
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        fctx.unchecked_push_arrays = prev_push;

        // Flush updated lengths back to each `DmArray.len` header once on exit.
        for (len_slot_ptr, len_gep) in &writebacks {
            let final_len = self.fresh_tmp();
            writeln!(self.body_ir, "  {final_len} = load {sz}, ptr {len_slot_ptr}").unwrap();
            writeln!(
                self.body_ir,
                "  store {sz} {final_len}, ptr {len_gep}, !tbaa !{hdr_tbaa}"
            )
            .unwrap();
        }
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{slow_lbl}:").unwrap();
        self.emit_sequential_while_raw(cond, contracts, body, vectorize, fctx);
        fctx.in_versioned_loop = prev_in_ver;
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{done_lbl}:").unwrap();
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_emit_versioned_counted_while<'a>(
        &mut self,
        cond: &'a Expr,
        contracts: &[ContractClause],
        body: &'a [Stmt],
        vectorize: bool,
        all_arr_uses: &HashMap<String, Vec<&'a Expr>>,
        read_set: &HashSet<String>,
        write_set: &HashSet<String>,
        disqualified: &HashSet<String>,
        assign_counts: &HashMap<String, usize>,
        assigned_vars: &HashSet<String>,
        local_aliases: &HashMap<String, &'a Expr>,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        // Match `while iv < end`, `while iv <= end`, `while (base + iv) < end`,
        // or a short-circuit `&&` whose LHS is one of those bounds (e.g.
        // `while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]`).
        let bound_cond = match &cond.kind {
            ExprKind::Binary {
                op: BinOp::And,
                left,
                ..
            } => left.as_ref(),
            _ => cond,
        };
        let ExprKind::Binary {
            op: cmp_op @ (BinOp::Lt | BinOp::Le),
            left,
            right: end_expr,
        } = &bound_cond.kind
        else {
            return false;
        };
        let (iv_name, base_offset_expr): (&String, Option<&Expr>) = match &left.kind {
            ExprKind::Ident(n) => (n, None),
            ExprKind::Binary {
                op: BinOp::Add,
                left: al,
                right: ar,
            } => match (&al.kind, &ar.kind) {
                (ExprKind::Ident(n), _)
                    if assign_counts.get(n).copied() == Some(1)
                        && Self::is_loop_invariant_int_expr(ar, assigned_vars, fctx) =>
                {
                    (n, Some(ar.as_ref()))
                }
                (_, ExprKind::Ident(n))
                    if assign_counts.get(n).copied() == Some(1)
                        && Self::is_loop_invariant_int_expr(al, assigned_vars, fctx) =>
                {
                    (n, Some(al.as_ref()))
                }
                _ => return false,
            },
            _ => return false,
        };
        let Some(iv_slot) = fctx.locals.get(iv_name).cloned() else {
            return false;
        };
        if !matches!(iv_slot.ty, CgTy::I64 | CgTy::U64) {
            return false;
        }
        let is_signed = matches!(iv_slot.ty, CgTy::I64);
        if base_offset_expr.is_some() && !is_signed {
            return false;
        }
        if !Self::is_loop_invariant_int_expr(end_expr, assigned_vars, fctx) {
            return false;
        }
        // `iv_name` must be assigned exactly once in the body, as `iv += step` where `step` is invariant.
        if assign_counts.get(iv_name).copied() != Some(1) {
            return false;
        }
        let mut step_expr: Option<&Expr> = None;
        for s in body {
            if let Some(st) = Self::extract_iv_step_stmt(s, iv_name) {
                step_expr = Some(st);
                break;
            }
        }
        let Some(step_expr) = step_expr else {
            return false;
        };
        let const_step: Option<i64> = match &step_expr.kind {
            ExprKind::IntLit(raw) => {
                let Some(v) = parse_int_literal(raw) else {
                    return false;
                };
                if v <= 0 {
                    return false;
                }
                Some(v)
            }
            _ => {
                if !Self::is_loop_invariant_int_expr(step_expr, assigned_vars, fctx) {
                    return false;
                }
                None
            }
        };

        // Detect secondary unit-incremented top-level counters (e.g. `k += 1` when `iv += 1`).
        let mut sec_counters: HashSet<String> = HashSet::new();
        if const_step == Some(1) && is_signed {
            for s in body {
                if let StmtKind::Assign {
                    target:
                        AssignTarget::Expr(Expr {
                            kind: ExprKind::Ident(lhs),
                            ..
                        }),
                    ..
                } = &s.kind
                {
                    if lhs != iv_name
                        && assign_counts.get(lhs).copied() == Some(1)
                        && Self::is_pos_unit_inc_stmt(s, lhs)
                        && fctx
                            .locals
                            .get(lhs)
                            .is_some_and(|sl| matches!(sl.ty, CgTy::I64))
                    {
                        sec_counters.insert(lhs.clone());
                    }
                }
            }
        }

        // Classify index expressions on each candidate array.
        #[derive(Clone)]
        enum CountedIdxBound<'a> {
            /// `iv + c` (`c >= 0`)
            PrimaryPlusConst(u64),
            /// `iv + inv1` or `iv + inv1 + inv2`
            PrimaryPlusInv(&'a Expr, Option<&'a Expr>),
            /// `iv * stride`
            PrimaryMulInv(&'a Expr),
            /// Secondary unit-incremented counter `k`
            SecondaryIv(String),
        }

        let classify_idx = |raw_idx: &'a Expr| -> Option<CountedIdxBound<'a>> {
            let idx = if let ExprKind::Ident(v) = &raw_idx.kind {
                if let Some(&aliased) = local_aliases.get(v) {
                    aliased
                } else {
                    raw_idx
                }
            } else {
                raw_idx
            };
            match &idx.kind {
                ExprKind::Ident(v) if v == iv_name => Some(CountedIdxBound::PrimaryPlusConst(0)),
                ExprKind::Ident(v) if sec_counters.contains(v) => {
                    Some(CountedIdxBound::SecondaryIv(v.clone()))
                }
                ExprKind::Binary {
                    op: BinOp::Add,
                    left,
                    right,
                } => {
                    // `iv + c` or `c + iv`
                    if matches!(&left.kind, ExprKind::Ident(v) if v == iv_name) {
                        if let ExprKind::IntLit(raw) = &right.kind {
                            let c = parse_int_literal(raw)?;
                            if c >= 0 {
                                return Some(CountedIdxBound::PrimaryPlusConst(c as u64));
                            }
                            return None;
                        }
                        if Self::is_loop_invariant_int_expr(right, assigned_vars, fctx) {
                            return Some(CountedIdxBound::PrimaryPlusInv(right.as_ref(), None));
                        }
                    }
                    if matches!(&right.kind, ExprKind::Ident(v) if v == iv_name) {
                        if let ExprKind::IntLit(raw) = &left.kind {
                            let c = parse_int_literal(raw)?;
                            if c >= 0 {
                                return Some(CountedIdxBound::PrimaryPlusConst(c as u64));
                            }
                            return None;
                        }
                        if Self::is_loop_invariant_int_expr(left, assigned_vars, fctx) {
                            return Some(CountedIdxBound::PrimaryPlusInv(left.as_ref(), None));
                        }
                    }
                    // `(inv1 + iv) + inv2` or `(iv + inv1) + inv2` (e.g. `i + j + half`)
                    if let ExprKind::Binary {
                        op: BinOp::Add,
                        left: ll,
                        right: lr,
                    } = &left.kind
                    {
                        if Self::is_loop_invariant_int_expr(right, assigned_vars, fctx) {
                            if matches!(&ll.kind, ExprKind::Ident(v) if v == iv_name)
                                && Self::is_loop_invariant_int_expr(lr, assigned_vars, fctx)
                            {
                                return Some(CountedIdxBound::PrimaryPlusInv(
                                    lr.as_ref(),
                                    Some(right.as_ref()),
                                ));
                            }
                            if matches!(&lr.kind, ExprKind::Ident(v) if v == iv_name)
                                && Self::is_loop_invariant_int_expr(ll, assigned_vars, fctx)
                            {
                                return Some(CountedIdxBound::PrimaryPlusInv(
                                    ll.as_ref(),
                                    Some(right.as_ref()),
                                ));
                            }
                        }
                    }
                    None
                }
                ExprKind::Binary {
                    op: BinOp::Mul,
                    left,
                    right,
                } => {
                    if matches!(&left.kind, ExprKind::Ident(v) if v == iv_name)
                        && Self::is_loop_invariant_int_expr(right, assigned_vars, fctx)
                    {
                        Some(CountedIdxBound::PrimaryMulInv(right.as_ref()))
                    } else if matches!(&right.kind, ExprKind::Ident(v) if v == iv_name)
                        && Self::is_loop_invariant_int_expr(left, assigned_vars, fctx)
                    {
                        Some(CountedIdxBound::PrimaryMulInv(left.as_ref()))
                    } else {
                        None
                    }
                }
                _ => None,
            }
        };

        let mut guarded_arrs: Vec<(String, LocalSlot, CgTy, Vec<CountedIdxBound<'_>>)> = Vec::new();
        let mut arr_names: Vec<&String> = all_arr_uses.keys().collect();
        arr_names.sort();
        for arr_name in arr_names {
            if disqualified.contains(arr_name) {
                continue;
            }
            let Some(slot) = fctx.locals.get(arr_name).cloned() else {
                continue;
            };
            let CgTy::DmArray(elem) = slot.ty.clone() else {
                continue;
            };
            if !self.can_direct_gep_array_elem_checked(&elem) {
                continue;
            }
            let uses = &all_arr_uses[arr_name];
            let mut bounds = Vec::new();
            let mut all_ok = true;
            for idx_e in uses {
                if let Some(b) = classify_idx(idx_e) {
                    bounds.push(b);
                } else {
                    all_ok = false;
                    break;
                }
            }
            if all_ok && !bounds.is_empty() {
                guarded_arrs.push((arr_name.clone(), slot, *elem, bounds));
            }
        }
        if guarded_arrs.is_empty() {
            return false;
        }

        // Emit pre-loop guard (with zero-trip fast skip when `base_offset_expr.is_none()`,
        // so empty tail loops like `while i < mid` in mergesort or `lit_len == 0` in LZ4
        // skip the entire BCE guard in a single `cmp + jge` instruction!).
        let sz = self.opts.target.size_ty();
        let iv_init = self.load_slot(&iv_slot);
        let end_v = self.emit_expr(end_expr, fctx);
        let end_ty_v = self.coerce_val(end_v, &iv_slot.ty);
        let skip_lbl = if base_offset_expr.is_none() {
            let sl = self.fresh_lbl("while_cnt_skip");
            let gl = self.fresh_lbl("while_cnt_guard");
            let pred = match (is_signed, cmp_op) {
                (true, BinOp::Lt) => "slt",
                (true, BinOp::Le) => "sle",
                (false, BinOp::Lt) => "ult",
                (false, BinOp::Le) => "ule",
                _ => unreachable!(),
            };
            let has_iter = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {has_iter} = icmp {pred} i64 {}, {}",
                iv_init.reg, end_ty_v.reg
            )
            .unwrap();
            writeln!(
                self.body_ir,
                "  br i1 {has_iter}, label %{gl}, label %{sl}"
            )
            .unwrap();
            writeln!(self.body_ir, "{gl}:").unwrap();
            Some(sl)
        } else {
            None
        };
        let step_ty_v = if let Some(c) = const_step {
            Val {
                reg: c.to_string(),
                ty: iv_slot.ty.clone(),
            }
        } else {
            let sv = self.emit_expr(step_expr, fctx);
            self.coerce_val(sv, &iv_slot.ty)
        };

        let mut conds: Vec<String> = Vec::new();
        let mut push_icmp = |this: &mut Self, pred: &str, ty: &str, a: &str, b: &str| {
            let t = this.fresh_tmp();
            writeln!(this.body_ir, "  {t} = icmp {pred} {ty} {a}, {b}").unwrap();
            conds.push(t);
        };

        if is_signed {
            push_icmp(self, "sge", "i64", &iv_init.reg, "0");
            if const_step.is_none() {
                push_icmp(self, "sgt", "i64", &step_ty_v.reg, "0");
            }
            let max_end = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {max_end} = sub i64 9223372036854775807, {}",
                step_ty_v.reg
            )
            .unwrap();
            push_icmp(self, "sle", "i64", &end_ty_v.reg, &max_end);
            push_icmp(self, "sge", "i64", &end_ty_v.reg, "0");
        } else {
            if const_step.is_none() {
                push_icmp(self, "ugt", "i64", &step_ty_v.reg, "0");
            }
            let max_end = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {max_end} = sub i64 -1, {}",
                step_ty_v.reg
            )
            .unwrap();
            push_icmp(self, "ule", "i64", &end_ty_v.reg, &max_end);
        }

        // `end_excl_128` = upper bound on `iv` (exclusive):
        //   - For `iv < end`: `end` (or `end + 1` for `<=`)
        //   - For `base + iv < end`: `end - base` (or `end - base + 1` for `<=`)
        // Computed in `i128` after guarding `0 <= base <= end` (zero overflow!).
        let eff_end_i64 = if let Some(base_e) = base_offset_expr {
            let bv = self.emit_expr(base_e, fctx);
            let b_i64 = self.coerce_val(bv, &CgTy::I64);
            push_icmp(self, "sge", "i64", &b_i64.reg, "0");
            push_icmp(self, "sle", "i64", &b_i64.reg, &end_ty_v.reg);
            let diff = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {diff} = sub i64 {}, {}",
                end_ty_v.reg, b_i64.reg
            )
            .unwrap();
            // Prevent signed overflow in `base + iv` on entry when `iv_init > end - base`.
            push_icmp(self, "sle", "i64", &iv_init.reg, &diff);
            Val {
                reg: diff,
                ty: CgTy::I64,
            }
        } else {
            end_ty_v.clone()
        };
        let end_128 = self.fresh_tmp();
        writeln!(self.body_ir, "  {end_128} = zext i64 {} to i128", eff_end_i64.reg).unwrap();
        let end_excl_128 = if *cmp_op == BinOp::Le {
            let t = self.fresh_tmp();
            writeln!(self.body_ir, "  {t} = add i128 {end_128}, 1").unwrap();
            t
        } else {
            end_128.clone()
        };

        // Precompute `iters_128` if any secondary counter is used.
        let need_sec = guarded_arrs.iter().any(|(_, _, _, bs)| {
            bs.iter()
                .any(|b| matches!(b, CountedIdxBound::SecondaryIv(_)))
        });
        let iters_128 = if need_sec {
            push_icmp(self, "sle", "i64", &iv_init.reg, &eff_end_i64.reg);
            let iv_128 = self.fresh_tmp();
            let it = self.fresh_tmp();
            writeln!(self.body_ir, "  {iv_128} = zext i64 {} to i128", iv_init.reg).unwrap();
            writeln!(self.body_ir, "  {it} = sub i128 {end_excl_128}, {iv_128}").unwrap();
            Some(it)
        } else {
            None
        };

        let mut hoisted: Vec<(String, String, String, usize)> = Vec::new();
        for (arr_name, slot, elem, bounds) in &guarded_arrs {
            let (data_ptr, len_val) = self.hoist_array_data_and_len(&slot.ptr);
            let len_128 = self.fresh_tmp();
            writeln!(self.body_ir, "  {len_128} = zext {sz} {len_val} to i128").unwrap();
            let mut max_const_off: Option<u64> = None;
            for b in bounds {
                match b {
                    CountedIdxBound::PrimaryPlusConst(c) => {
                        max_const_off = Some(max_const_off.map_or(*c, |m| m.max(*c)));
                    }
                    CountedIdxBound::PrimaryPlusInv(inv1, inv2) => {
                        let v1 = self.emit_expr(inv1, fctx);
                        let v1_i64 = self.coerce_val(v1, &CgTy::I64);
                        push_icmp(self, "sge", "i64", &v1_i64.reg, "0");
                        let v1_128 = self.fresh_tmp();
                        writeln!(self.body_ir, "  {v1_128} = zext i64 {} to i128", v1_i64.reg)
                            .unwrap();
                        let s1 = self.fresh_tmp();
                        writeln!(self.body_ir, "  {s1} = add i128 {v1_128}, {end_excl_128}")
                            .unwrap();
                        let total = if let Some(i2) = inv2 {
                            let v2 = self.emit_expr(i2, fctx);
                            let v2_i64 = self.coerce_val(v2, &CgTy::I64);
                            push_icmp(self, "sge", "i64", &v2_i64.reg, "0");
                            let v2_128 = self.fresh_tmp();
                            writeln!(
                                self.body_ir,
                                "  {v2_128} = zext i64 {} to i128",
                                v2_i64.reg
                            )
                            .unwrap();
                            let s2 = self.fresh_tmp();
                            writeln!(self.body_ir, "  {s2} = add i128 {s1}, {v2_128}").unwrap();
                            s2
                        } else {
                            s1
                        };
                        push_icmp(self, "ule", "i128", &total, &len_128);
                    }
                    CountedIdxBound::PrimaryMulInv(stride_e) => {
                        let sv = self.emit_expr(stride_e, fctx);
                        let sv_i64 = self.coerce_val(sv, &CgTy::I64);
                        push_icmp(self, "sge", "i64", &sv_i64.reg, "0");
                        if *cmp_op == BinOp::Lt {
                            push_icmp(self, "sgt", "i64", &eff_end_i64.reg, "0");
                        }
                        let max_iv_128 = if *cmp_op == BinOp::Lt {
                            let m = self.fresh_tmp();
                            writeln!(self.body_ir, "  {m} = sub i128 {end_128}, 1").unwrap();
                            m
                        } else {
                            end_128.clone()
                        };
                        let sv_128 = self.fresh_tmp();
                        let prod = self.fresh_tmp();
                        writeln!(
                            self.body_ir,
                            "  {sv_128} = zext i64 {} to i128",
                            sv_i64.reg
                        )
                        .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {prod} = mul i128 {max_iv_128}, {sv_128}"
                        )
                        .unwrap();
                        push_icmp(self, "ult", "i128", &prod, &len_128);
                    }
                    CountedIdxBound::SecondaryIv(kv) => {
                        let k_slot = fctx.locals[kv].clone();
                        let k_init = self.load_slot(&k_slot);
                        push_icmp(self, "sge", "i64", &k_init.reg, "0");
                        let k_128 = self.fresh_tmp();
                        let k_end = self.fresh_tmp();
                        writeln!(self.body_ir, "  {k_128} = zext i64 {} to i128", k_init.reg)
                            .unwrap();
                        writeln!(
                            self.body_ir,
                            "  {k_end} = add i128 {k_128}, {}",
                            iters_128.as_ref().unwrap()
                        )
                        .unwrap();
                        push_icmp(self, "ule", "i128", &k_end, &len_128);
                        push_icmp(self, "ule", "i128", &k_end, "9223372036854775806");
                    }
                }
            }
            if let Some(max_c) = max_const_off {
                if max_c == 0 {
                    push_icmp(self, "ule", "i128", &end_excl_128, &len_128);
                } else {
                    let sum = self.fresh_tmp();
                    writeln!(self.body_ir, "  {sum} = add i128 {end_excl_128}, {max_c}").unwrap();
                    push_icmp(self, "ule", "i128", &sum, &len_128);
                }
            }
            let esz = elem
                .byte_size(self.opts.target_spec(), &self.structs, &self.payload_enums)
                .max(1);
            hoisted.push((arr_name.clone(), data_ptr, len_val, esz));
        }

        // Optional MVS disjoint `!noalias` when there is a single read-only and single write-only array.
        let mut alias_map: HashMap<String, (usize, usize)> = HashMap::new();
        let ro_arrs: Vec<_> = hoisted
            .iter()
            .filter(|(n, _, _, _)| read_set.contains(n) && !write_set.contains(n))
            .collect();
        let wo_arrs: Vec<_> = hoisted
            .iter()
            .filter(|(n, _, _, _)| write_set.contains(n) && !read_set.contains(n))
            .collect();
        if ro_arrs.len() == 1 && wo_arrs.len() == 1 {
            let (r_name, r_data, r_len, r_esz) = ro_arrs[0];
            let (w_name, w_data, w_len, w_esz) = wo_arrs[0];
            if fctx.in_trusted_block {
                let disj =
                    self.emit_non_overlap_check(r_data, r_len, *r_esz, w_data, w_len, *w_esz);
                conds.push(disj);
            }
            let (list_r, list_w) = self.alloc_noalias_pair_mds();
            alias_map.insert(r_name.clone(), (list_r, list_w));
            alias_map.insert(w_name.clone(), (list_w, list_r));
        }

        let mut guard = conds[0].clone();
        for c in &conds[1..] {
            let next = self.fresh_tmp();
            writeln!(self.body_ir, "  {next} = and i1 {guard}, {c}").unwrap();
            guard = next;
        }

        let mut unchecked_map = HashMap::new();
        for (arr_name, data_ptr, _, _) in hoisted {
            let alias_mds = alias_map.get(&arr_name).copied();
            unchecked_map.insert(
                arr_name,
                UncheckedArrayInfo {
                    data_ptr,
                    alias_mds,
                },
            );
        }

        self.emit_versioned_fast_slow(&guard, unchecked_map, cond, contracts, body, vectorize, fctx);
        if let Some(sl) = skip_lbl {
            writeln!(self.body_ir, "  br label %{sl}").unwrap();
            writeln!(self.body_ir, "{sl}:").unwrap();
        }
        true
    }

    pub(crate) fn collect_body_assigned_idents(stmts: &[Stmt], out: &mut HashSet<String>) {
        for s in stmts {
            match &s.kind {
                StmtKind::TypedLet { name, .. } => {
                    out.insert(name.clone());
                }
                StmtKind::Assign { target, .. } => match target {
                    AssignTarget::Expr(Expr {
                        kind: ExprKind::Ident(n),
                        ..
                    }) => {
                        out.insert(n.clone());
                    }
                    AssignTarget::Tuple(names) => {
                        for n in names {
                            out.insert(n.clone());
                        }
                    }
                    AssignTarget::Multi(targets) => {
                        for t in targets {
                            if let ExprKind::Ident(n) = &t.kind {
                                out.insert(n.clone());
                            }
                        }
                    }
                    AssignTarget::StructFields(fields) => {
                        for (_, local_name) in fields {
                            out.insert(local_name.clone());
                        }
                    }
                    _ => {}
                },
                StmtKind::For { body, .. }
                | StmtKind::While { body, .. }
                | StmtKind::Defer(body) => {
                    Self::collect_body_assigned_idents(body, out);
                }
                StmtKind::Expr(e) => {
                    Self::collect_expr_assigned_idents(e, out);
                }
                _ => {}
            }
        }
    }

    pub(crate) fn collect_expr_assigned_idents(expr: &Expr, out: &mut HashSet<String>) {
        match &expr.kind {
            ExprKind::If {
                then_branch,
                elsifs,
                else_branch,
                ..
            } => {
                Self::collect_body_assigned_idents(then_branch, out);
                for (_, b) in elsifs {
                    Self::collect_body_assigned_idents(b, out);
                }
                if let Some(eb) = else_branch {
                    Self::collect_body_assigned_idents(eb, out);
                }
            }
            ExprKind::Match { arms, .. } => {
                for a in arms {
                    Self::collect_body_assigned_idents(&a.body, out);
                }
            }
            ExprKind::OrControl {
                fallback: OrFallback::Block(stmts),
                ..
            }
            | ExprKind::TrustedBlock { body: stmts, .. }
            | ExprKind::SaturatingBlock { body: stmts } => {
                Self::collect_body_assigned_idents(stmts, out);
            }
            ExprKind::DispatchCpu { arms, fallback } => {
                for arm in arms {
                    Self::collect_body_assigned_idents(&arm.body, out);
                }
                Self::collect_body_assigned_idents(fallback, out);
            }
            ExprKind::Call { block: Some(blk), .. } => {
                Self::collect_body_assigned_idents(&blk.body, out);
            }
            _ => {}
        }
    }

    pub(crate) fn try_emit_parallel_while(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        par_info: &ParallelLoopInfo,
        is_vec: bool,
        fctx: &mut FnEmitCtx,
    ) -> bool {
        if fctx.owner.is_some() {
            return false;
        }
        let Some(idx_slot) = fctx.locals.get(&par_info.induction_var).cloned() else {
            return false;
        };
        if idx_slot.ty != CgTy::I64 {
            return false;
        }
        let Some(acc_slot) = fctx.locals.get(&par_info.reduction_var).cloned() else {
            return false;
        };
        let (acc_ty, acc_ll, id_lit, rt_fn, combiner) = match par_info.reduction_op {
            ReductionOp::AddI64 => (
                CgTy::I64,
                "i64",
                "0",
                "dm_par_reduce_i64",
                "dm_combine_add_i64",
            ),
            ReductionOp::MulI64 => (
                CgTy::I64,
                "i64",
                "1",
                "dm_par_reduce_i64",
                "dm_combine_mul_i64",
            ),
            ReductionOp::AddF64 => (
                CgTy::F64,
                "double",
                "0.0",
                "dm_par_reduce_f64",
                "dm_combine_add_f64",
            ),
            ReductionOp::MulF64 => (
                CgTy::F64,
                "double",
                "1.0",
                "dm_par_reduce_f64",
                "dm_combine_mul_f64",
            ),
        };
        if acc_slot.ty != acc_ty {
            return false;
        }

        // Reject any unexpected control flow or outer-variable shadowing inside body.
        for s in body {
            if matches!(
                s.kind,
                StmtKind::Return { .. }
                    | StmtKind::Break { .. }
                    | StmtKind::Next { .. }
                    | StmtKind::Defer(_)
            ) {
                return false;
            }
        }
        let mut body_assigned = HashSet::new();
        Self::collect_body_assigned_idents(body, &mut body_assigned);
        body_assigned.remove(&par_info.induction_var);
        body_assigned.remove(&par_info.reduction_var);
        for assigned in &body_assigned {
            if fctx.locals.contains_key(assigned) {
                return false;
            }
        }

        let mut ref_names = HashSet::new();
        for s in body {
            Self::collect_stmt_idents(s, &mut ref_names);
        }
        let mut captures: Vec<(String, LocalSlot)> = Vec::new();
        for name in ref_names {
            if name == par_info.induction_var
                || name == par_info.reduction_var
                || body_assigned.contains(&name)
            {
                continue;
            }
            if let Some(slot) = fctx.locals.get(&name) {
                if matches!(slot.ty, CgTy::TaskScope | CgTy::TaskHandle(_) | CgTy::Void) {
                    return false;
                }
                captures.push((name, slot.clone()));
            }
        }
        captures.sort_by(|a, b| a.0.cmp(&b.0));

        let par_id = self.par_counter;
        self.par_counter += 1;
        let parent_tag = sanitize_sym(&fctx.llvm_name);
        let chunk_fn_name = format!("dm_par_chunk_{parent_tag}_{par_id}");
        let env_ty_name = format!("%par_env_{parent_tag}_{par_id}");

        // Outline `@dm_par_chunk_<id>(i64 %lo, i64 %hi, ptr %env)`
        let parent_body = std::mem::take(&mut self.body_ir);
        let parent_allocas = std::mem::take(&mut self.entry_allocas);

        let mut chunk_fctx = FnEmitCtx {
            fn_name: chunk_fn_name.clone(),
            llvm_name: chunk_fn_name.clone(),
            is_tail_recursive: false,
            is_verified: false,
            in_trusted_block: false,
            saturating_mode: false,
            active_cpu_features: Vec::new(),
            task_env_ty: None,
            immutable_param_bounds: HashMap::new(),
            owner: None,
            ret_ty: acc_ty.clone(),
            ret_binding: "result".to_string(),
            locals: HashMap::new(),
            old_snapshots: HashMap::new(),
            contracts: Vec::new(),
            defers: Vec::new(),
            drop_scopes: vec![Vec::new()],
            task_scopes: Vec::new(),
            in_io_scope: false,
            lock_guards: Vec::new(),
            loop_stack: Vec::new(),
            yield_stack: Vec::new(),
            inline_ret_stack: Vec::new(),
            narrowed_option_origins: HashMap::new(),
            terminated: false,
            subst: fctx.subst.clone(),
            expected_ty: None,
            mock_builders: HashMap::new(),
            coalesced_array_bounds: HashMap::new(),
            unchecked_arrays: HashMap::new(),
            unchecked_push_arrays: HashMap::new(),
            in_versioned_loop: false,
            in_assume_guarded_loop: false,
            ret_by_val: false,
            ret_int_abi_ty: None,
            rvo_dest: None,
            allow_verified_opts: false,
            verified_in_bounds: HashSet::new(),
            stack_promoted_arrays: HashMap::new(),
            active_stack_promoted_arrays: HashSet::new(),
            container_alloc_hints: HashMap::new(),
            mut_params: HashSet::new(),
        };

        let local_idx_ptr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {local_idx_ptr} = alloca i64").unwrap();
        writeln!(self.body_ir, "  store i64 %lo, ptr {local_idx_ptr}").unwrap();
        chunk_fctx.locals.insert(
            par_info.induction_var.clone(),
            LocalSlot {
                ptr: local_idx_ptr.clone(),
                ty: CgTy::I64,
            },
        );

        let local_acc_ptr = self.fresh_tmp();
        writeln!(self.entry_allocas, "  {local_acc_ptr} = alloca {acc_ll}").unwrap();
        writeln!(self.body_ir, "  store {acc_ll} {id_lit}, ptr {local_acc_ptr}").unwrap();
        chunk_fctx.locals.insert(
            par_info.reduction_var.clone(),
            LocalSlot {
                ptr: local_acc_ptr.clone(),
                ty: acc_ty.clone(),
            },
        );

        for (i, (cname, slot)) in captures.iter().enumerate() {
            let gep = self.fresh_tmp();
            writeln!(
                self.body_ir,
                "  {gep} = getelementptr inbounds {env_ty_name}, ptr %env, i32 0, i32 {i}"
            )
            .unwrap();
            if slot.ty.is_aggregate() {
                let agg_ptr = self.fresh_tmp();
                writeln!(self.body_ir, "  {agg_ptr} = load ptr, ptr {gep}").unwrap();
                chunk_fctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: agg_ptr,
                        ty: slot.ty.clone(),
                    },
                );
            } else {
                chunk_fctx.locals.insert(
                    cname.clone(),
                    LocalSlot {
                        ptr: gep,
                        ty: slot.ty.clone(),
                    },
                );
            }
        }

        let par_cond = self.fresh_lbl("par_c");
        let par_body = self.fresh_lbl("par_b");
        let par_end = self.fresh_lbl("par_e");
        let chunk_md = self.alloc_loop_vectorize_md();

        writeln!(self.body_ir, "  br label %{par_cond}").unwrap();
        writeln!(self.body_ir, "{par_cond}:").unwrap();
        let i_cur = self.fresh_tmp();
        let cmp = self.fresh_tmp();
        writeln!(self.body_ir, "  {i_cur} = load i64, ptr {local_idx_ptr}").unwrap();
        writeln!(self.body_ir, "  {cmp} = icmp slt i64 {i_cur}, %hi").unwrap();
        writeln!(
            self.body_ir,
            "  br i1 {cmp}, label %{par_body}, label %{par_end}"
        )
        .unwrap();

        writeln!(self.body_ir, "{par_body}:").unwrap();
        chunk_fctx.drop_scopes.push(Vec::new());
        for s in body {
            self.emit_stmt(s, &mut chunk_fctx);
        }
        let body_drops = chunk_fctx.drop_scopes.pop().unwrap_or_default();
        if !chunk_fctx.terminated {
            self.emit_drop_scope_vars(&body_drops);
            writeln!(self.body_ir, "  br label %{par_cond}{chunk_md}").unwrap();
        }
        writeln!(self.body_ir, "{par_end}:").unwrap();
        let final_acc = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {final_acc} = load {acc_ll}, ptr {local_acc_ptr}"
        )
        .unwrap();
        writeln!(self.body_ir, "  ret {acc_ll} {final_acc}").unwrap();

        let chunk_body = std::mem::replace(&mut self.body_ir, parent_body);
        let chunk_allocas = std::mem::replace(&mut self.entry_allocas, parent_allocas);

        if !captures.is_empty() {
            let env_fields: Vec<String> = captures
                .iter()
                .map(|(_, slot)| {
                    if slot.ty.is_aggregate() {
                        "ptr".to_string()
                    } else {
                        slot.ty.llvm_slot_name(self.opts.target)
                    }
                })
                .collect();
            self.extra_types
                .push(format!("{env_ty_name} = type {{ {} }}", env_fields.join(", ")));
        }

        writeln!(
            self.outlined_fns,
            "\ndefine internal {acc_ll} @{chunk_fn_name}(i64 %lo, i64 %hi, ptr %env) #0 {{"
        )
        .unwrap();
        writeln!(self.outlined_fns, "entry:").unwrap();
        self.outlined_fns.push_str(&chunk_allocas);
        self.outlined_fns.push_str(&chunk_body);
        writeln!(self.outlined_fns, "}}").unwrap();

        // Emit runtime threshold check & parallel fast-path / sequential fallback
        let start_v = self.load_slot(&idx_slot);
        let end_raw = self.emit_expr(&par_info.end_expr, fctx);
        let end_v = self.coerce_val(end_raw, &CgTy::I64);
        let trip = self.fresh_tmp();
        let use_par = self.fresh_tmp();
        let thresh = self.opts.parallel_threshold.max(1);
        writeln!(
            self.body_ir,
            "  {trip} = sub i64 {}, {}",
            end_v.reg, start_v.reg
        )
        .unwrap();
        writeln!(self.body_ir, "  {use_par} = icmp sge i64 {trip}, {thresh}").unwrap();

        let fast_lbl = self.fresh_lbl("par_fast");
        let seq_lbl = self.fresh_lbl("par_seq");
        let done_lbl = self.fresh_lbl("par_done");
        writeln!(
            self.body_ir,
            "  br i1 {use_par}, label %{fast_lbl}, label %{seq_lbl}"
        )
        .unwrap();

        // Parallel fast path
        writeln!(self.body_ir, "{fast_lbl}:").unwrap();
        let env_ptr = if captures.is_empty() {
            "null".to_string()
        } else {
            let ep = self.fresh_tmp();
            writeln!(self.entry_allocas, "  {ep} = alloca {env_ty_name}").unwrap();
            for (i, (_, slot)) in captures.iter().enumerate() {
                let cgep = self.fresh_tmp();
                writeln!(
                    self.body_ir,
                    "  {cgep} = getelementptr inbounds {env_ty_name}, ptr {ep}, i32 0, i32 {i}"
                )
                .unwrap();
                if slot.ty.is_aggregate() {
                    writeln!(self.body_ir, "  store ptr {}, ptr {cgep}", slot.ptr).unwrap();
                } else {
                    let cap_val = self.load_slot(slot);
                    self.store_into_ptr(&cgep, &cap_val);
                }
            }
            ep
        };

        let g_div = self.fresh_tmp();
        let g_cmp = self.fresh_tmp();
        let grain = self.fresh_tmp();
        writeln!(self.body_ir, "  {g_div} = sdiv i64 {trip}, 32").unwrap();
        writeln!(self.body_ir, "  {g_cmp} = icmp sgt i64 {g_div}, 1024").unwrap();
        writeln!(
            self.body_ir,
            "  {grain} = select i1 {g_cmp}, i64 {g_div}, i64 1024"
        )
        .unwrap();

        let par_res = self.fresh_tmp();
        writeln!(
            self.body_ir,
            "  {par_res} = call {acc_ll} @{rt_fn}(i64 {}, i64 {}, i64 {grain}, {acc_ll} {id_lit}, ptr @{chunk_fn_name}, ptr @{combiner}, ptr {env_ptr})",
            start_v.reg, end_v.reg
        )
        .unwrap();

        let old_acc = self.load_slot(&acc_slot);
        let merged = self.fresh_tmp();
        let fmf = self.fmf();
        match par_info.reduction_op {
            ReductionOp::AddI64 => {
                writeln!(self.body_ir, "  {merged} = add i64 {}, {par_res}", old_acc.reg).unwrap();
            }
            ReductionOp::MulI64 => {
                writeln!(self.body_ir, "  {merged} = mul i64 {}, {par_res}", old_acc.reg).unwrap();
            }
            ReductionOp::AddF64 => {
                writeln!(
                    self.body_ir,
                    "  {merged} = fadd {fmf}double {}, {par_res}",
                    old_acc.reg
                )
                .unwrap();
            }
            ReductionOp::MulF64 => {
                writeln!(
                    self.body_ir,
                    "  {merged} = fmul {fmf}double {}, {par_res}",
                    old_acc.reg
                )
                .unwrap();
            }
        }
        writeln!(
            self.body_ir,
            "  store {acc_ll} {merged}, ptr {}",
            acc_slot.ptr
        )
        .unwrap();
        writeln!(
            self.body_ir,
            "  store i64 {}, ptr {}",
            end_v.reg, idx_slot.ptr
        )
        .unwrap();
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        // Sequential fallback
        writeln!(self.body_ir, "{seq_lbl}:").unwrap();
        self.emit_sequential_while(cond, &[], body, is_vec, fctx);
        writeln!(self.body_ir, "  br label %{done_lbl}").unwrap();

        writeln!(self.body_ir, "{done_lbl}:").unwrap();
        true
    }

}
