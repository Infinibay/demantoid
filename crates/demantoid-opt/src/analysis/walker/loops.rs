use std::collections::{HashMap, HashSet};

use demantoid_ast::*;
use demantoid_typeck::Ty;

use super::super::ast_helpers::{
    collect_const_pos_inc_vars, collect_modified_vars, collect_modified_vars_expr,
    expr_mentions_ident, extract_const_pos_inc, extract_var_plus_const, find_last_assign_expr,
    is_unit_increment, max_var_inc_delta_in_stmts, pattern_binds_ident, stmt_block_always_diverges,
    substitute_locals_bounded,
};
use super::super::classify::{
    is_builtin_readonly_aggregate_ty, is_impure_builtin_name, is_impure_module_or_type, is_int_ty,
    is_pure_math_method, is_readonly_aggregate_method, is_scalar_ty,
};
use super::super::facts::{eval_const_i128, split_conjunctions};
use super::super::types::{
    CandidateParLoop, CandidateVecLoop, IntRangeBound, ParallelLoopInfo, ReductionOp,
};
use super::FnWalker;

impl<'a> FnWalker<'a> {
    /// Generalizes `non_wrapping_inc_spans` beyond canonical `while idx < end; idx += 1`:
    /// - Supports `<`, `<=`, and `idx + c <= end` / `idx + c < end` (including conjunctions `&&`).
    /// - Supports constant positive non-unit strides (`i += 8`, `i += 3`, `o += 4`, `i += 2`, etc.).
    /// - Supports multi-latch / conditional increments inside `if`/`elsif`/`else`/`match` branches.
    /// - Uses proven upper bounds (constants, unmutated local inits, verified/contracted `param_bounds`,
    ///   `expr - k`, `expr / d`, `expr & mask`, and unconditional `arr[i]` / `arr[i + k]` bounds checks).
    /// - 100% sound: NEVER marks an increment `nsw`/`nuw` if overflow is possible.
    pub(super) fn analyze_while_non_wrapping_incs(
        &mut self,
        cond: &Expr,
        body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
    ) {
        if body.is_empty() {
            return;
        }
        let mut modified_in_loop = HashSet::new();
        collect_modified_vars(body, &mut modified_in_loop);

        let mut cand_vars = Vec::new();
        collect_const_pos_inc_vars(body, &self.index.const_vals, &mut cand_vars);
        if cand_vars.is_empty() {
            return;
        }
        cand_vars.sort();
        cand_vars.dedup();

        for var in cand_vars {
            let var_ty = block_inits
                .get(&var)
                .map(|(_, t)| t.clone())
                .or_else(|| self.local_types.get(&var).cloned())
                .unwrap_or(Ty::Unknown);
            let Some(var_bound) = IntRangeBound::from_ty(&var_ty) else {
                continue;
            };

            let header_max = self.compute_cond_upper_bound(
                cond,
                &var,
                &var_ty,
                &var_bound,
                body,
                block_inits,
                &modified_in_loop,
            );
            let mut cur_upper = Some(header_max);
            let mut seen_zero_idx = false;
            self.collect_safe_incs_in_stmts(
                body,
                &var,
                &var_ty,
                &var_bound,
                block_inits,
                &modified_in_loop,
                &mut cur_upper,
                &mut seen_zero_idx,
            );
        }
    }

    fn end_ty_matches_var(
        &self,
        end: &Expr,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
    ) -> bool {
        let end_ty = self.infer_expr_ty(end);
        let same_exact_int_ty =
            !matches!(end_ty.base_ty(), Ty::Unknown) && end_ty.base_ty() == var_ty.base_ty();
        let const_fits = eval_const_i128(end, &self.index.const_vals)
            .is_some_and(|c| c >= var_bound.type_min() && c <= var_bound.type_max());
        same_exact_int_ty || const_fits
    }

    fn expr_is_non_negative(
        &self,
        expr: &Expr,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        depth: u8,
    ) -> bool {
        if depth == 0 {
            return false;
        }
        if let Some(c) = eval_const_i128(expr, &self.index.const_vals) {
            return c >= 0;
        }
        let ty = self.infer_expr_ty(expr);
        if matches!(
            ty.base_ty(),
            Ty::UInt8 | Ty::UInt16 | Ty::UInt32 | Ty::UInt64
        ) {
            return true;
        }
        match &expr.kind {
            ExprKind::FieldAccess { base, field, .. }
                if matches!(field.as_str(), "len" | "length" | "size" | "byte_len" | "capacity") =>
            {
                let bty = self.infer_expr_ty(base);
                matches!(
                    bty.base_ty(),
                    Ty::Array(_) | Ty::FixedArray(_, _) | Ty::Str | Ty::String | Ty::Bytes
                )
            }
            ExprKind::Ident(name) => {
                if modified_in_loop.contains(name) {
                    return false;
                }
                if let Some((init, _)) = block_inits.get(name) {
                    if self.expr_is_non_negative(init, block_inits, modified_in_loop, depth - 1) {
                        return true;
                    }
                }
                if !self.all_mutated_params.contains(name) {
                    if let Some(b) = self.fn_param_bounds.get(name) {
                        if !b.is_empty() && b.min >= 0 {
                            return true;
                        }
                    }
                }
                false
            }
            _ => false,
        }
    }

    fn expr_upper_bound(
        &self,
        expr: &Expr,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        depth: u8,
    ) -> i128 {
        let tmax = var_bound.type_max();
        if depth == 0 {
            return tmax;
        }
        if let Some(c) = eval_const_i128(expr, &self.index.const_vals) {
            if c >= var_bound.type_min() && c <= tmax {
                return c;
            }
            return tmax;
        }
        match &expr.kind {
            ExprKind::Ident(name) => {
                if modified_in_loop.contains(name) {
                    return tmax;
                }
                let mut best = tmax;
                if let Some((init, _)) = block_inits.get(name) {
                    best = best.min(self.expr_upper_bound(
                        init,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        depth - 1,
                    ));
                }
                if !self.all_mutated_params.contains(name) {
                    if let Some(b) = self.fn_param_bounds.get(name) {
                        if !b.is_empty()
                            && b.bits == var_bound.bits
                            && b.is_unsigned == var_bound.is_unsigned
                        {
                            best = best.min(b.max);
                        }
                    }
                }
                best
            }
            ExprKind::Binary {
                op: BinOp::Sub,
                left,
                right,
            } => {
                if let Some(k) = eval_const_i128(right, &self.index.const_vals) {
                    if !var_bound.is_unsigned
                        && (1..=1024).contains(&k)
                        && self.expr_is_non_negative(
                            left,
                            block_inits,
                            modified_in_loop,
                            depth - 1,
                        )
                    {
                        let lmax = self.expr_upper_bound(
                            left,
                            var_bound,
                            block_inits,
                            modified_in_loop,
                            depth - 1,
                        );
                        return lmax.saturating_sub(k).min(tmax);
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::Div,
                left: _,
                right,
            } => {
                if let Some(d) = eval_const_i128(right, &self.index.const_vals) {
                    if d >= 2 {
                        return (tmax / d).min(tmax);
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::BitAnd,
                left,
                right,
            } => {
                if let Some(m) = eval_const_i128(right, &self.index.const_vals) {
                    if m >= 0 && m <= tmax {
                        return m;
                    }
                }
                if let Some(m) = eval_const_i128(left, &self.index.const_vals) {
                    if m >= 0 && m <= tmax {
                        return m;
                    }
                }
                tmax
            }
            ExprKind::Binary {
                op: BinOp::Shr,
                left,
                right,
            } => {
                if let Some(s) = eval_const_i128(right, &self.index.const_vals) {
                    if (1..var_bound.bits as i128).contains(&s)
                        && (var_bound.is_unsigned
                            || self.expr_is_non_negative(
                                left,
                                block_inits,
                                modified_in_loop,
                                depth - 1,
                            ))
                    {
                        return (tmax >> (s as u32)).min(tmax);
                    }
                }
                tmax
            }
            _ => tmax,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn compute_cond_upper_bound(
        &self,
        cond: &Expr,
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
    ) -> i128 {
        let mut best = var_bound.type_max();
        for part in split_conjunctions(cond) {
            let ExprKind::Binary { op, left, right } = &part.kind else {
                continue;
            };
            // Normalize into `(lhs, is_strict_lt, rhs)` where `lhs < rhs` or `lhs <= rhs`.
            let (lhs, strict, rhs) = match op {
                BinOp::Lt => (left.as_ref(), true, right.as_ref()),
                BinOp::Le => (left.as_ref(), false, right.as_ref()),
                BinOp::Gt => (right.as_ref(), true, left.as_ref()),
                BinOp::Ge => (right.as_ref(), false, left.as_ref()),
                _ => continue,
            };
            if matches!(&lhs.kind, ExprKind::Ident(n) if n == var) {
                if self.end_ty_matches_var(rhs, var_ty, var_bound) {
                    let end_max =
                        self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                    let bound = if strict {
                        end_max.saturating_sub(1)
                    } else {
                        end_max
                    };
                    best = best.min(bound);
                }
            } else if let Some(c) = extract_var_plus_const(lhs, var, &self.index.const_vals) {
                if (1..=1024).contains(&c) && self.end_ty_matches_var(rhs, var_ty, var_bound) {
                    let end_max =
                        self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                    let eff_end = if strict {
                        end_max.saturating_sub(1)
                    } else {
                        end_max
                    };
                    // Soundness guard for `var + c <= end`: prove `var + c` itself cannot wrap!
                    // Requires `eff_end <= type_max - c`, `var` starts in `[0, type_max - c]`,
                    // and every path through `body` advances `var` by at most `c`.
                    let safe_ceiling = var_bound.type_max().saturating_sub(c);
                    let init_ok = block_inits
                        .get(var)
                        .and_then(|(e, _)| eval_const_i128(e, &self.index.const_vals))
                        .is_some_and(|start| start >= 0 && start <= safe_ceiling);
                    if eff_end <= safe_ceiling
                        && init_ok
                        && max_var_inc_delta_in_stmts(body, var, &self.index.const_vals)
                            .is_some_and(|d| d <= c)
                    {
                        best = best.min(eff_end.saturating_sub(c));
                    }
                }
            }
        }
        best
    }

    #[allow(clippy::too_many_arguments)]
    fn tighten_upper_from_if_cond(
        &self,
        cond: &IfCond,
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        incoming: Option<i128>,
    ) -> Option<i128> {
        let IfCond::Expr(e) = cond else {
            return incoming;
        };
        let mut best = incoming;
        for part in split_conjunctions(e) {
            let ExprKind::Binary { op, left, right } = &part.kind else {
                continue;
            };
            let (lhs, strict, rhs) = match op {
                BinOp::Lt => (left.as_ref(), true, right.as_ref()),
                BinOp::Le => (left.as_ref(), false, right.as_ref()),
                BinOp::Gt => (right.as_ref(), true, left.as_ref()),
                BinOp::Ge => (right.as_ref(), false, left.as_ref()),
                _ => continue,
            };
            if matches!(&lhs.kind, ExprKind::Ident(n) if n == var)
                && self.end_ty_matches_var(rhs, var_ty, var_bound)
            {
                let end_max =
                    self.expr_upper_bound(rhs, var_bound, block_inits, modified_in_loop, 4);
                let bound = if strict {
                    end_max.saturating_sub(1)
                } else {
                    end_max
                };
                best = Some(best.map_or(bound, |cur| cur.min(bound)));
            }
        }
        best
    }

    fn apply_unconditional_index_bounds_expr(
        &self,
        expr: &Expr,
        var: &str,
        var_ty: &Ty,
        cur_upper: &mut Option<i128>,
        seen_zero_idx: &mut bool,
    ) {
        if !matches!(var_ty.base_ty(), Ty::Int64) {
            return;
        }
        let mut offsets = Vec::new();
        self.collect_unconditional_index_offsets(expr, var, &mut offsets);
        if offsets.contains(&0) {
            *seen_zero_idx = true;
            let bound = i64::MAX as i128 - 1;
            *cur_upper = Some(cur_upper.map_or(bound, |u| u.min(bound)));
        }
        if *seen_zero_idx {
            for k in offsets {
                if (0..=1024).contains(&k) {
                    let bound = i64::MAX as i128 - 1 - k;
                    *cur_upper = Some(cur_upper.map_or(bound, |u| u.min(bound)));
                }
            }
        }
    }

    fn collect_unconditional_index_offsets(
        &self,
        expr: &Expr,
        var: &str,
        out: &mut Vec<i128>,
    ) {
        match &expr.kind {
            ExprKind::Index { base, index } => {
                self.collect_unconditional_index_offsets(base, var, out);
                self.collect_unconditional_index_offsets(index, var, out);
                let bty = self.infer_expr_ty(base);
                if matches!(
                    bty.base_ty(),
                    Ty::Array(_) | Ty::FixedArray(_, _) | Ty::Str | Ty::String | Ty::Bytes
                ) {
                    if matches!(&index.kind, ExprKind::Ident(n) if n == var) {
                        out.push(0);
                    } else if let Some(k) =
                        extract_var_plus_const(index, var, &self.index.const_vals)
                    {
                        if (0..=1024).contains(&k) {
                            out.push(k);
                        }
                    }
                }
            }
            ExprKind::Unary { expr: inner, .. } | ExprKind::Spread(inner) => {
                self.collect_unconditional_index_offsets(inner, var, out);
            }
            ExprKind::Binary { op, left, right } => {
                self.collect_unconditional_index_offsets(left, var, out);
                // Only descend into RHS for non-short-circuiting operators!
                if !matches!(op, BinOp::And | BinOp::Or | BinOp::Coalesce | BinOp::Implies) {
                    self.collect_unconditional_index_offsets(right, var, out);
                }
            }
            ExprKind::FieldAccess {
                base,
                safe_nav: false,
                ..
            } => {
                self.collect_unconditional_index_offsets(base, var, out);
            }
            ExprKind::Tuple(es) | ExprKind::ArrayLit(es) => {
                for e in es {
                    self.collect_unconditional_index_offsets(e, var, out);
                }
            }
            ExprKind::Call { callee, args, .. } => {
                self.collect_unconditional_index_offsets(callee, var, out);
                for a in args {
                    self.collect_unconditional_index_offsets(&a.value, var, out);
                }
            }
            _ => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_safe_incs_in_stmts(
        &mut self,
        stmts: &[Stmt],
        var: &str,
        var_ty: &Ty,
        var_bound: &IntRangeBound,
        block_inits: &HashMap<String, (Expr, Ty)>,
        modified_in_loop: &HashSet<String>,
        cur_upper: &mut Option<i128>,
        seen_zero_idx: &mut bool,
    ) {
        for stmt in stmts {
            // Direct constant positive increment of `var`: `var += s` or `var = var + s`.
            if let Some((inc_var, step)) = extract_const_pos_inc(stmt, &self.index.const_vals) {
                if inc_var == var {
                    if let Some(u) = *cur_upper {
                        if u.checked_add(step)
                            .is_some_and(|after| after <= var_bound.type_max())
                        {
                            self.non_wrapping_inc_spans.push(stmt.span);
                            *cur_upper = Some(u + step);
                        } else {
                            *cur_upper = None;
                        }
                    }
                    *seen_zero_idx = false;
                    continue;
                }
            }

            // Control-flow `if / elsif / else` expression statement.
            if let StmtKind::Expr(Expr {
                kind:
                    ExprKind::If {
                        cond,
                        then_branch,
                        elsifs,
                        else_branch,
                    },
                ..
            }) = &stmt.kind
            {
                let mut cond_mods = HashSet::new();
                match cond.as_ref() {
                    IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                        collect_modified_vars_expr(e, &mut cond_mods);
                    }
                }
                if cond_mods.contains(var) {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }
                if let IfCond::Expr(e) = cond.as_ref() {
                    self.apply_unconditional_index_bounds_expr(
                        e,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                }

                let incoming_upper = *cur_upper;
                let incoming_zero = *seen_zero_idx;
                let mut branch_uppers: Vec<Option<i128>> = Vec::new();

                let mut then_u = self.tighten_upper_from_if_cond(
                    cond,
                    var,
                    var_ty,
                    var_bound,
                    block_inits,
                    modified_in_loop,
                    incoming_upper,
                );
                let mut then_z = incoming_zero;
                self.collect_safe_incs_in_stmts(
                    then_branch,
                    var,
                    var_ty,
                    var_bound,
                    block_inits,
                    modified_in_loop,
                    &mut then_u,
                    &mut then_z,
                );
                if !stmt_block_always_diverges(then_branch) {
                    branch_uppers.push(then_u);
                }

                let mut elsif_mod = false;
                for (c, b) in elsifs {
                    let mut cmods = HashSet::new();
                    match c {
                        IfCond::Expr(e) | IfCond::Binding { value: e, .. } => {
                            collect_modified_vars_expr(e, &mut cmods);
                        }
                    }
                    if cmods.contains(var) {
                        elsif_mod = true;
                        break;
                    }
                    let mut bu = self.tighten_upper_from_if_cond(
                        c,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        incoming_upper,
                    );
                    let mut bz = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        b,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut bu,
                        &mut bz,
                    );
                    if !stmt_block_always_diverges(b) {
                        branch_uppers.push(bu);
                    }
                }

                if elsif_mod {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }

                if let Some(eb) = else_branch {
                    let mut eu = incoming_upper;
                    let mut ez = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        eb,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut eu,
                        &mut ez,
                    );
                    if !stmt_block_always_diverges(eb) {
                        branch_uppers.push(eu);
                    }
                } else {
                    branch_uppers.push(incoming_upper);
                }

                if !branch_uppers.is_empty() && branch_uppers.iter().all(Option::is_some) {
                    *cur_upper = branch_uppers.into_iter().flatten().max();
                } else {
                    *cur_upper = None;
                }
                *seen_zero_idx = false;
                continue;
            }

            // Control-flow `match` expression statement.
            if let StmtKind::Expr(Expr {
                kind: ExprKind::Match { scrutinee, arms },
                ..
            }) = &stmt.kind
            {
                let mut smods = HashSet::new();
                collect_modified_vars_expr(scrutinee, &mut smods);
                if smods.contains(var) {
                    *cur_upper = None;
                    *seen_zero_idx = false;
                    continue;
                }
                self.apply_unconditional_index_bounds_expr(
                    scrutinee,
                    var,
                    var_ty,
                    cur_upper,
                    seen_zero_idx,
                );
                let incoming_upper = *cur_upper;
                let incoming_zero = *seen_zero_idx;
                let mut arm_uppers = Vec::with_capacity(arms.len());
                for arm in arms {
                    if pattern_binds_ident(&arm.pattern, var) {
                        arm_uppers.push(None);
                        continue;
                    }
                    let mut au = incoming_upper;
                    let mut az = incoming_zero;
                    self.collect_safe_incs_in_stmts(
                        &arm.body,
                        var,
                        var_ty,
                        var_bound,
                        block_inits,
                        modified_in_loop,
                        &mut au,
                        &mut az,
                    );
                    arm_uppers.push(au);
                }
                if !arm_uppers.is_empty() && arm_uppers.iter().all(Option::is_some) {
                    *cur_upper = arm_uppers.into_iter().flatten().max();
                } else {
                    *cur_upper = None;
                }
                *seen_zero_idx = false;
                continue;
            }

            // General statement: first harvest unconditional array/str/bytes index bounds,
            // then check if this statement modifies `var`.
            match &stmt.kind {
                StmtKind::Expr(e) | StmtKind::TypedLet { value: e, .. } => {
                    self.apply_unconditional_index_bounds_expr(
                        e,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                }
                StmtKind::Assign { target, value, .. } => {
                    self.apply_unconditional_index_bounds_expr(
                        value,
                        var,
                        var_ty,
                        cur_upper,
                        seen_zero_idx,
                    );
                    match target {
                        AssignTarget::Expr(lhs) => {
                            self.apply_unconditional_index_bounds_expr(
                                lhs,
                                var,
                                var_ty,
                                cur_upper,
                                seen_zero_idx,
                            );
                        }
                        AssignTarget::Multi(ts) => {
                            for t in ts {
                                self.apply_unconditional_index_bounds_expr(
                                    t,
                                    var,
                                    var_ty,
                                    cur_upper,
                                    seen_zero_idx,
                                );
                            }
                        }
                        AssignTarget::Tuple(_) | AssignTarget::StructFields(_) => {}
                    }
                }
                _ => {}
            }

            let mut stmt_mods = HashSet::new();
            collect_modified_vars(std::slice::from_ref(stmt), &mut stmt_mods);
            if stmt_mods.contains(var) {
                *cur_upper = None;
                *seen_zero_idx = false;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn analyze_while_loop(
        &mut self,
        loop_span: Span,
        cond: &Expr,
        contracts: &[ContractClause],
        body: &[Stmt],
        prior_stmts: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) {
        let is_verified_bounded = self.f.decl.modifiers.is_verified
            && self.f.decl.modifiers.trusted_reason.is_none()
            && !self.cfg.runtime_contracts
            && contracts
                .iter()
                .any(|c| matches!(c.kind, ContractKind::Invariant | ContractKind::Decreases));

        // 1. Canonical `while idx < end` with trailing `idx += 1` / `idx = idx + 1`.
        let canonical = if body.len() >= 2 {
            match &cond.kind {
                ExprKind::Binary {
                    op: BinOp::Lt,
                    left,
                    right,
                } => match &left.kind {
                    ExprKind::Ident(n) => {
                        let step_stmt = body.last().unwrap();
                        if is_unit_increment(step_stmt, n) {
                            Some((n.clone(), right.as_ref().clone(), step_stmt.span, &body[..body.len() - 1]))
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            }
        } else {
            None
        };

        if let Some((idx_var, end_expr, _step_span, inner_body)) = canonical {
            // Ensure `idx_var` is not modified in `inner_body` and `end_expr` is loop-invariant.
            let mut modified_vars = HashSet::new();
            collect_modified_vars(inner_body, &mut modified_vars);
            let idx_clean = !modified_vars.contains(&idx_var);
            let end_inv = modified_vars
                .iter()
                .all(|mv| !expr_mentions_ident(&end_expr, mv));

            if idx_clean && end_inv && !inner_body.is_empty() {
                // Vectorizability check: pure/numeric body with no control jumps/defer/trusted/impure calls.
                let mut loop_callees = Vec::new();
                let is_vec_safe = self.is_expr_loop_pure(&end_expr, &mut loop_callees)
                    && self.is_body_vectorizable(inner_body, &mut loop_callees);
                if is_vec_safe {
                    self.vectorizable_loops.push(CandidateVecLoop {
                        span: loop_span,
                        callees: loop_callees.clone(),
                        is_verified_bounded,
                    });
                }

                // Parallel reduction loop check (when cfg.auto_parallel).
                if self.cfg.auto_parallel && is_vec_safe {
                    let idx_ty = block_inits
                        .get(&idx_var)
                        .map(|(_, t)| t.clone())
                        .or_else(|| self.local_types.get(&idx_var).cloned())
                        .unwrap_or(Ty::Unknown);
                    if matches!(idx_ty.base_ty(), Ty::Int64) {
                        let start_expr = match block_inits.get(&idx_var) {
                            Some((e, _)) => Some(e.clone()),
                            None => find_last_assign_expr(prior_stmts, &idx_var),
                        };
                        if let Some(start_expr) = start_expr {
                            if let Some((par_info, mut par_callees)) = self.match_parallel_reduction(
                                loop_span,
                                &idx_var,
                                start_expr,
                                end_expr,
                                inner_body,
                                block_inits,
                                prior_locals,
                            ) {
                                par_callees.extend(loop_callees);
                                self.parallel_loops.push(CandidateParLoop {
                                    span: loop_span,
                                    info: par_info,
                                    callees: par_callees,
                                });
                            }
                        }
                    }
                }
                return;
            }
        }

        // 2. General verified bounded `while` loop with `invariant`/`decreases`
        //    (e.g., `while i <= n`, decrementing `while i > 0`, or non-trailing step)
        //    when the condition & body are vectorizable!
        if is_verified_bounded && !body.is_empty() {
            let mut loop_callees = Vec::new();
            if self.is_expr_loop_pure(cond, &mut loop_callees)
                && self.is_body_vectorizable(body, &mut loop_callees)
            {
                self.vectorizable_loops.push(CandidateVecLoop {
                    span: loop_span,
                    callees: loop_callees,
                    is_verified_bounded: true,
                });
            }
        }
    }

    fn is_body_vectorizable(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        for s in stmts {
            match &s.kind {
                StmtKind::Return { .. }
                | StmtKind::Break { .. }
                | StmtKind::Next { .. }
                | StmtKind::While { .. }
                | StmtKind::Defer(_) => return false,
                StmtKind::Proof(_) => {}
                StmtKind::Expr(e) => {
                    if !self.is_expr_loop_pure(e, callees) {
                        return false;
                    }
                }
                StmtKind::TypedLet { value, .. } => {
                    if !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                }
                StmtKind::Assign { target, op, value } => {
                    if *op == AssignOp::CoalesceAssign || !self.is_expr_loop_pure(value, callees) {
                        return false;
                    }
                    match target {
                        AssignTarget::Expr(lhs) => match &lhs.kind {
                            ExprKind::Ident(_) => {}
                            ExprKind::Index { base, index } => {
                                if !self.is_expr_loop_pure(base, callees)
                                    || !self.is_expr_loop_pure(index, callees)
                                {
                                    return false;
                                }
                            }
                            _ => return false,
                        },
                        _ => return false,
                    }
                }
                StmtKind::For { .. } => return false,
            }
        }
        true
    }

    fn is_expr_loop_pure(&self, expr: &Expr, callees: &mut Vec<String>) -> bool {
        match &expr.kind {
            ExprKind::IntLit(_)
            | ExprKind::FloatLit(_)
            | ExprKind::CharLit(_)
            | ExprKind::BoolLit(_)
            | ExprKind::Nil
            | ExprKind::Symbol(_)
            | ExprKind::FieldRef(_) => true,
            ExprKind::Ident(n) => {
                if is_impure_builtin_name(n) || self.index.extern_methods.contains(n) {
                    return false;
                }
                if !self.local_types.contains_key(n)
                    && !self.index.const_names.contains(n)
                    && self.index.known_free_fns.contains(n)
                {
                    callees.push(n.clone());
                }
                true
            }
            ExprKind::StringLit(_) | ExprKind::InterpolatedString(_) | ExprKind::ArrayLit(_) => {
                false
            }
            ExprKind::Tuple(es) => es.iter().all(|e| self.is_expr_loop_pure(e, callees)),
            ExprKind::Unary { op, expr } => {
                !matches!(op, UnaryOp::Mut | UnaryOp::Take | UnaryOp::Try)
                    && self.is_expr_loop_pure(expr, callees)
            }
            ExprKind::Binary { op, left, right } => {
                if *op == BinOp::In {
                    return false;
                }
                if *op == BinOp::Shl && !is_int_ty(&self.infer_expr_ty(left)) {
                    return false;
                }
                if *op == BinOp::Add {
                    let lt = self.infer_expr_ty(left);
                    let rt = self.infer_expr_ty(right);
                    if matches!(lt.base_ty(), Ty::String | Ty::Str)
                        || matches!(rt.base_ty(), Ty::String | Ty::Str)
                    {
                        return false;
                    }
                }
                if matches!(op, BinOp::Div | BinOp::Rem) {
                    let safe_div = eval_const_i128(right, &self.index.const_vals)
                        .is_some_and(|v| v > 0)
                        || matches!(self.infer_expr_ty(left).base_ty(), Ty::Float64 | Ty::Float32);
                    if !safe_div {
                        return false;
                    }
                }
                self.is_expr_loop_pure(left, callees) && self.is_expr_loop_pure(right, callees)
            }
            ExprKind::Index { base, index } => {
                self.is_expr_loop_pure(base, callees) && self.is_expr_loop_pure(index, callees)
            }
            ExprKind::FieldAccess { base, field, .. } => {
                if field.ends_with('!')
                    || is_impure_builtin_name(field)
                    || matches!(field.as_str(), "unwrap" | "unwrap_err")
                {
                    return false;
                }
                if !self.is_expr_loop_pure(base, callees) {
                    return false;
                }
                let bty = self.infer_expr_ty(base);
                if let Ty::Struct { name, .. } = &bty {
                    if self
                        .index
                        .checked
                        .structs
                        .get(name)
                        .is_some_and(|st| st.field_map.contains_key(field))
                    {
                        return true;
                    }
                    let mkey = format!("{name}::{field}");
                    if self.index.known_fns.contains(&mkey) {
                        callees.push(mkey);
                        return true;
                    }
                    return false;
                }
                (is_scalar_ty(&bty) && is_pure_math_method(field))
                    || (is_builtin_readonly_aggregate_ty(&bty)
                        && is_readonly_aggregate_method(field))
            }
            ExprKind::Call {
                callee,
                args,
                block,
                ..
            } => {
                if block.is_some() {
                    return false;
                }
                if !args.iter().all(|a| self.is_expr_loop_pure(&a.value, callees)) {
                    return false;
                }
                match &callee.kind {
                    ExprKind::Ident(n) => {
                        if n.ends_with('!')
                            || is_impure_builtin_name(n)
                            || self.index.extern_methods.contains(n)
                        {
                            return false;
                        }
                        if is_pure_math_method(n) {
                            return true;
                        }
                        if self.index.known_free_fns.contains(n) {
                            callees.push(n.clone());
                            return true;
                        }
                        false
                    }
                    ExprKind::FieldAccess { base, field, .. } => {
                        if field.ends_with('!')
                            || is_impure_builtin_name(field)
                            || matches!(field.as_str(), "unwrap" | "unwrap_err")
                        {
                            return false;
                        }
                        if let ExprKind::Ident(bname) = &base.kind {
                            if bname == "Math" && is_pure_math_method(field) {
                                return true;
                            }
                            if is_impure_module_or_type(bname)
                                || self.index.extern_libs.contains(bname)
                            {
                                return false;
                            }
                        }
                        if !self.is_expr_loop_pure(base, callees) {
                            return false;
                        }
                        let bty = self.infer_expr_ty(base);
                        (is_scalar_ty(&bty) && is_pure_math_method(field))
                            || (is_builtin_readonly_aggregate_ty(&bty)
                                && is_readonly_aggregate_method(field))
                    }
                    _ => false,
                }
            }
            ExprKind::If {
                cond,
                then_branch,
                elsifs,
                else_branch,
            } => {
                let cond_ok = match cond.as_ref() {
                    IfCond::Expr(e) => self.is_expr_loop_pure(e, callees),
                    IfCond::Binding { .. } => false,
                };
                cond_ok
                    && self.is_pure_expr_branch(then_branch, callees)
                    && elsifs.iter().all(|(c, b)| {
                        matches!(c, IfCond::Expr(e) if self.is_expr_loop_pure(e, callees))
                            && self.is_pure_expr_branch(b, callees)
                    })
                    && else_branch
                        .as_deref()
                        .is_none_or(|b| self.is_pure_expr_branch(b, callees))
            }
            ExprKind::TrustedBlock { .. }
            | ExprKind::SaturatingBlock { .. }
            | ExprKind::FastMathBlock { .. }
            | ExprKind::DispatchCpu { .. }
            | ExprKind::DispatchGpu { .. }
            | ExprKind::Match { .. }
            | ExprKind::OrControl { .. }
            | ExprKind::Lambda { .. }
            | ExprKind::Range { .. }
            | ExprKind::Path { .. }
            | ExprKind::Forall { .. }
            | ExprKind::StructUpdate { .. }
            | ExprKind::MapLit(_)
            | ExprKind::Yield(_)
            | ExprKind::Spread(_)
            | ExprKind::MethodRef { .. } => false,
        }
    }

    fn is_pure_expr_branch(&self, stmts: &[Stmt], callees: &mut Vec<String>) -> bool {
        stmts.iter().all(|s| match &s.kind {
            StmtKind::Expr(e) => self.is_expr_loop_pure(e, callees),
            StmtKind::Proof(_) => true,
            _ => false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn match_parallel_reduction(
        &self,
        loop_span: Span,
        idx_var: &str,
        start_expr: Expr,
        end_expr: Expr,
        inner_body: &[Stmt],
        block_inits: &HashMap<String, (Expr, Ty)>,
        prior_locals: &HashSet<String>,
    ) -> Option<(ParallelLoopInfo, Vec<String>)> {
        // Must be zero or more pure local bindings followed by one reduction assignment.
        let (prefix_stmts, red_stmt) = inner_body.split_at(inner_body.len() - 1);
        let red_stmt = &red_stmt[0];

        let mut local_subs: Vec<(String, Expr)> = Vec::new();
        let mut loop_locals: HashSet<String> = HashSet::new();
        let mut callees: Vec<String> = Vec::new();

        for s in prefix_stmts {
            match &s.kind {
                StmtKind::TypedLet { name, value, .. } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals_bounded(value, &local_subs)?;
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                StmtKind::Assign {
                    target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(name), .. }),
                    op: AssignOp::Assign,
                    value,
                } => {
                    if name == idx_var
                        || block_inits.contains_key(name)
                        || prior_locals.contains(name)
                        || self.param_names.contains(name)
                    {
                        return None;
                    }
                    if !self.is_expr_loop_pure(value, &mut callees) {
                        return None;
                    }
                    let expanded = substitute_locals_bounded(value, &local_subs)?;
                    loop_locals.insert(name.clone());
                    local_subs.push((name.clone(), expanded));
                }
                _ => return None,
            }
        }

        // Extract reduction variable, operation kind (Add vs Mul), and RHS expression.
        let (red_var, is_mul, raw_rhs) = match &red_stmt.kind {
            StmtKind::Assign {
                target: AssignTarget::Expr(Expr { kind: ExprKind::Ident(acc), .. }),
                op,
                value,
            } => {
                if acc == idx_var || loop_locals.contains(acc) {
                    return None;
                }
                match op {
                    AssignOp::AddAssign => (acc.clone(), false, value.clone()),
                    AssignOp::MulAssign => (acc.clone(), true, value.clone()),
                    AssignOp::Assign => match &value.kind {
                        ExprKind::Binary {
                            op: BinOp::Add,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), false, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        ExprKind::Binary {
                            op: BinOp::Mul,
                            left,
                            right,
                        } => {
                            if matches!(&left.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, right.as_ref().clone())
                            } else if matches!(&right.kind, ExprKind::Ident(n) if n == acc) {
                                (acc.clone(), true, left.as_ref().clone())
                            } else {
                                return None;
                            }
                        }
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            _ => return None,
        };

        let rhs_expr = substitute_locals_bounded(&raw_rhs, &local_subs)?;

        // RHS must be pure and must NOT read `red_var` (no loop-carried dep outside reduction).
        if !self.is_expr_loop_pure(&rhs_expr, &mut callees) || expr_mentions_ident(&rhs_expr, &red_var) {
            return None;
        }
        // `red_var` must have been initialized before the loop.
        let acc_ty = block_inits
            .get(&red_var)
            .map(|(_, t)| t.clone())
            .or_else(|| self.local_types.get(&red_var).cloned())
            .unwrap_or(Ty::Unknown);
        let rhs_ty = self.infer_expr_ty(&rhs_expr);

        let is_f64 = matches!(acc_ty.base_ty(), Ty::Float64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Float64));
        let is_i64 = matches!(acc_ty.base_ty(), Ty::Int64)
            || (matches!(acc_ty, Ty::Unknown) && matches!(rhs_ty.base_ty(), Ty::Int64));

        let reduction_op = if is_f64 {
            if is_mul {
                ReductionOp::MulF64
            } else {
                ReductionOp::AddF64
            }
        } else if is_i64 {
            if is_mul {
                ReductionOp::MulI64
            } else {
                ReductionOp::AddI64
            }
        } else {
            return None;
        };

        Some((
            ParallelLoopInfo {
                loop_span,
                induction_var: idx_var.to_string(),
                start_expr,
                end_expr,
                reduction_var: red_var,
                reduction_op,
                rhs_expr,
            },
            callees,
        ))
    }
}
