use super::*;

#[derive(Clone, Default)]
pub(super) struct TheoryState {
    axiomatized_counts: HashSet<VirExpr>,
    axiomatized_count_foralls: HashSet<(VirExpr, VirExpr)>,
    axiomatized_count_selects: HashSet<(VirExpr, VirExpr)>,
    axiomatized_sums: HashSet<VirExpr>,
    instantiated_foralls: HashSet<(VirExpr, VirExpr)>,
}

pub(super) struct ProofCtx {
    pub(super) bool_vars: HashSet<String>,
    pub(super) user_vars: Vec<String>,
    pub(super) fresh_id: usize,
    pub(super) branches: usize,
    pub(super) max_branches: usize,
}

pub(super) type ProveResult = Result<(), (String, Option<Vec<(String, String)>>)>;

impl ProofCtx {
    fn fresh_var(&mut self, prefix: &str) -> String {
        let id = self.fresh_id;
        self.fresh_id += 1;
        format!("__{prefix}_{id}")
    }

    pub(super) fn prove_goal(&mut self, assumptions: &[VirExpr], goal: &VirExpr) -> ProveResult {
        let g = simplify(goal, &self.bool_vars);
        match g {
            VirExpr::Bool(true) => Ok(()),
            VirExpr::And(a, b) => {
                self.prove_goal(assumptions, &a)?;
                self.prove_goal(assumptions, &b)
            }
            VirExpr::Implies(p, q) => {
                let mut next = assumptions.to_vec();
                next.push(*p);
                self.prove_goal(&next, &q)
            }
            VirExpr::Let { name, val, body } => {
                if is_simple_subst_expr(&val, &self.bool_vars) {
                    let mut subst = HashMap::new();
                    subst.insert(name, *val);
                    let next_body = subst_capture_avoiding(&body, &subst);
                    self.prove_goal(assumptions, &next_body)
                } else {
                    let vname = self.fresh_var("let");
                    if is_bool_expr(&val, &self.bool_vars) {
                        self.bool_vars.insert(vname.clone());
                    }
                    let mut subst = HashMap::new();
                    subst.insert(name, VirExpr::Var(vname.clone()));
                    let next_body = subst_capture_avoiding(&body, &subst);
                    let mut next_assumptions = assumptions.to_vec();
                    next_assumptions.push(VirExpr::eq(VirExpr::Var(vname), *val));
                    self.prove_goal(&next_assumptions, &next_body)
                }
            }
            other => {
                let mut formulas = assumptions.to_vec();
                formulas.push(simplify(&VirExpr::not(other), &self.bool_vars));
                let mut bool_model = HashMap::new();
                let mut var_subst = HashMap::new();
                let mut theory_state = TheoryState::default();
                self.refute(formulas, &mut bool_model, &mut var_subst, &mut theory_state)
            }
        }
    }

    /// Prove that the conjunction `formulas` is UNSAT.
    /// Returns `Ok(())` if UNSAT (proved!), or `Err((reason, cex))` if a satisfying branch exists.
    fn refute(
        &mut self,
        mut formulas: Vec<VirExpr>,
        bool_model: &mut HashMap<String, bool>,
        var_subst: &mut HashMap<String, VirExpr>,
        theory_state: &mut TheoryState,
    ) -> ProveResult {
        // 1. Flatten conjunctions, simplify, eliminate top-level Lets, Skolemize negated foralls,
        //    apply array ROW, CountBool, SeqSum, and forall instantiation axioms.
        loop {
            let mut changed = false;
            let mut next = Vec::with_capacity(formulas.len());

            for f in formulas {
                let f = if var_subst.is_empty() {
                    simplify(&f, &self.bool_vars)
                } else {
                    simplify(&subst_capture_avoiding(&f, var_subst), &self.bool_vars)
                };
                match f {
                    VirExpr::Bool(false) => return Ok(()),
                    VirExpr::Bool(true) => {}
                    VirExpr::And(a, b) => {
                        next.push(*a);
                        next.push(*b);
                        changed = true;
                    }
                    VirExpr::Var(v) if self.bool_vars.contains(&v) => {
                        if let Some(&prev) = bool_model.get(&v) {
                            if !prev {
                                return Ok(());
                            }
                        } else {
                            bool_model.insert(v.clone(), true);
                            insert_var_subst(var_subst, v, VirExpr::Bool(true));
                            changed = true;
                        }
                    }
                    VirExpr::Not(inner)
                        if matches!(inner.as_ref(), VirExpr::Var(v) if self.bool_vars.contains(v)) =>
                    {
                        if let VirExpr::Var(v) = *inner {
                            if let Some(&prev) = bool_model.get(&v) {
                                if prev {
                                    return Ok(());
                                }
                            } else {
                                bool_model.insert(v.clone(), false);
                                insert_var_subst(var_subst, v, VirExpr::Bool(false));
                                changed = true;
                            }
                        }
                    }
                    // Exact Skolemization of negated universal quantifier:
                    // `!(forall k in lo..hi: P(k))` <=> `exists k_sk. lo <= k_sk < hi && !P(k_sk)`
                    VirExpr::Not(inner)
                        if matches!(inner.as_ref(), VirExpr::ForallRange { .. }) =>
                    {
                        if let VirExpr::ForallRange { var, lo, hi, body } = *inner {
                            let sk = self.fresh_var("sk");
                            let sk_var = VirExpr::Var(sk);
                            let mut s = HashMap::new();
                            s.insert(var, sk_var.clone());
                            let inst_body = subst_capture_avoiding(&body, &s);
                            next.push(VirExpr::le(*lo, sk_var.clone()));
                            next.push(VirExpr::lt(sk_var, *hi));
                            next.push(VirExpr::not(inst_body));
                            changed = true;
                        }
                    }
                    other => {
                        // Lift any Let outside Ite branches/Or/Implies
                        if let Some((rewritten, lifted_eqs)) = self.lift_one_let(&other) {
                            next.push(rewritten);
                            next.extend(lifted_eqs);
                            changed = true;
                        } else if let Some(rewritten) = rewrite_one_select_store(&other) {
                            // McCarthy Read-Over-Write: `select(store(a, i, v), j)` -> `ite(i == j, v, select(a, j))`
                            next.push(rewritten);
                            changed = true;
                        } else {
                            next.push(other);
                        }
                    }
                }
            }

            // Emit sound CountBool axioms (bounds, Store-update, and forall-implies-zero/cap)
            let mut count_terms: Vec<VirExpr> = Vec::new();
            for f in &next {
                collect_count_bool_terms(f, &mut count_terms);
            }
            for cb in &count_terms {
                if let VirExpr::CountBool { array, len, target } = cb {
                    if theory_state.axiomatized_counts.insert(cb.clone()) {
                        // Bounds: 0 <= count <= len (when len >= 0)
                        next.push(VirExpr::le(VirExpr::int(0), cb.clone()));
                        next.push(VirExpr::implies(
                            VirExpr::ge((**len).clone(), VirExpr::int(0)),
                            VirExpr::le(cb.clone(), (**len).clone()),
                        ));
                        // Store-update axiom:
                        // 0 <= idx < len ==> count(store(a, idx, val), len, target)
                        //   == count(a, len, target) + (val == target ? 1 : 0) - (select(a, idx) == target ? 1 : 0)
                        if let VirExpr::Store {
                            array: inner,
                            index: idx,
                            value: val,
                        } = array.as_ref()
                        {
                            let inner_cb = VirExpr::CountBool {
                                array: inner.clone(),
                                len: len.clone(),
                                target: *target,
                            };
                            let add_one = VirExpr::ite(
                                VirExpr::eq((**val).clone(), VirExpr::Bool(*target)),
                                VirExpr::int(1),
                                VirExpr::int(0),
                            );
                            let sub_one = VirExpr::ite(
                                VirExpr::eq(
                                    VirExpr::select((**inner).clone(), (**idx).clone()),
                                    VirExpr::Bool(*target),
                                ),
                                VirExpr::int(1),
                                VirExpr::int(0),
                            );
                            let rhs = VirExpr::sub(VirExpr::add(inner_cb, add_one), sub_one);
                            let in_bounds = VirExpr::and(
                                VirExpr::le(VirExpr::int(0), (**idx).clone()),
                                VirExpr::lt((**idx).clone(), (**len).clone()),
                            );
                            next.push(VirExpr::implies(in_bounds, VirExpr::eq(cb.clone(), rhs)));
                        }
                        changed = true;
                    }
                    // Forall-implies-zero / cap axioms against any positive ForallRange in `next`
                    let snapshot_foralls: Vec<VirExpr> = next
                        .iter()
                        .filter(|f| matches!(f, VirExpr::ForallRange { .. }))
                        .cloned()
                        .collect();
                    for fa in snapshot_foralls {
                        if let VirExpr::ForallRange {
                            ref var,
                            ref lo,
                            ref hi,
                            ref body,
                        } = fa
                        {
                            let key = (cb.clone(), fa.clone());
                            if theory_state.axiomatized_count_foralls.contains(&key) {
                                continue;
                            }
                            let covers = VirExpr::and(
                                VirExpr::le((**lo).clone(), VirExpr::int(0)),
                                VirExpr::ge((**hi).clone(), (**len).clone()),
                            );
                            // `forall k in lo..hi: select(arr, k)` => if target==false then count == 0; if target==true then count == len
                            // Soundness guard: `var` must NOT occur free in `a2` (otherwise `forall k: cells[k][k]` would capture `k`!).
                            let is_all_true = matches!(
                                body.as_ref(),
                                VirExpr::Select { array: a2, index }
                                    if a2.as_ref() == array.as_ref()
                                        && !occurs_in(var, a2)
                                        && matches!(index.as_ref(), VirExpr::Var(v) if v == var)
                            );
                            let is_all_false = matches!(
                                body.as_ref(),
                                VirExpr::Not(inner)
                                    if matches!(
                                        inner.as_ref(),
                                        VirExpr::Select { array: a2, index }
                                            if a2.as_ref() == array.as_ref()
                                                && !occurs_in(var, a2)
                                                && matches!(index.as_ref(), VirExpr::Var(v) if v == var)
                                    )
                            );
                            if (is_all_true && !*target) || (is_all_false && *target) {
                                theory_state.axiomatized_count_foralls.insert(key);
                                next.push(VirExpr::implies(
                                    covers,
                                    VirExpr::eq(cb.clone(), VirExpr::int(0)),
                                ));
                                changed = true;
                            } else if (is_all_true && *target) || (is_all_false && !*target) {
                                theory_state.axiomatized_count_foralls.insert(key);
                                next.push(VirExpr::implies(
                                    VirExpr::and(
                                        covers,
                                        VirExpr::ge((**len).clone(), VirExpr::int(0)),
                                    ),
                                    VirExpr::eq(cb.clone(), (**len).clone()),
                                ));
                                changed = true;
                            }
                        }
                    }
                    // Pigeonhole witness axioms for any `Select(arr, idx)` on the same array:
                    // - `0 <= idx < len && select(arr, idx) == target ==> count >= 1`
                    // - `0 <= idx < len && select(arr, idx) != target ==> count <= len - 1`
                    let mut select_indices: Vec<VirExpr> = Vec::new();
                    for f in &next {
                        collect_select_indices_for_array(f, array, &mut select_indices);
                    }
                    for idx_e in select_indices {
                        let key = (cb.clone(), idx_e.clone());
                        if theory_state.axiomatized_count_selects.insert(key) {
                            let in_bounds = VirExpr::and(
                                VirExpr::le(VirExpr::int(0), idx_e.clone()),
                                VirExpr::lt(idx_e.clone(), (**len).clone()),
                            );
                            let sel = VirExpr::select((**array).clone(), idx_e);
                            let matches_target = VirExpr::eq(sel.clone(), VirExpr::Bool(*target));
                            let differs_target = VirExpr::ne(sel, VirExpr::Bool(*target));
                            next.push(VirExpr::implies(
                                VirExpr::and(in_bounds.clone(), matches_target),
                                VirExpr::ge(cb.clone(), VirExpr::int(1)),
                            ));
                            next.push(VirExpr::implies(
                                VirExpr::and(in_bounds, differs_target),
                                VirExpr::le(cb.clone(), VirExpr::sub((**len).clone(), VirExpr::int(1))),
                            ));
                            changed = true;
                        }
                    }
                }
            }

            // Emit sound SeqSum single-store update axioms
            let mut sum_terms: Vec<VirExpr> = Vec::new();
            for f in &next {
                collect_seq_sum_terms(f, &mut sum_terms);
            }
            for ss in &sum_terms {
                if let VirExpr::SeqSum { array, len, field } = ss {
                    if let VirExpr::Store {
                        array: inner,
                        index: idx,
                        value: val,
                    } = array.as_ref()
                    {
                        if theory_state.axiomatized_sums.insert(ss.clone()) {
                            let inner_ss = VirExpr::SeqSum {
                                array: inner.clone(),
                                len: len.clone(),
                                field: field.clone(),
                            };
                            let old_elem = VirExpr::select((**inner).clone(), (**idx).clone());
                            let (new_v, old_v) = match field {
                                Some(fld) => (
                                    VirExpr::Field {
                                        base: val.clone(),
                                        field: fld.clone(),
                                    },
                                    VirExpr::Field {
                                        base: Box::new(old_elem),
                                        field: fld.clone(),
                                    },
                                ),
                                None => ((**val).clone(), old_elem),
                            };
                            let rhs = VirExpr::sub(VirExpr::add(inner_ss, new_v), old_v);
                            let in_bounds = VirExpr::and(
                                VirExpr::le(VirExpr::int(0), (**idx).clone()),
                                VirExpr::lt((**idx).clone(), (**len).clone()),
                            );
                            next.push(VirExpr::implies(in_bounds, VirExpr::eq(ss.clone(), rhs)));
                            changed = true;
                        }
                    }
                }
            }

            // Sound ground instantiation of positive `ForallRange` assumptions
            {
                let foralls: Vec<VirExpr> = next
                    .iter()
                    .filter(|f| matches!(f, VirExpr::ForallRange { .. }))
                    .cloned()
                    .collect();
                if !foralls.is_empty() {
                    let mut candidates: Vec<VirExpr> = Vec::new();
                    let mut seen_cand: HashSet<VirExpr> = HashSet::new();
                    for f in &next {
                        collect_forall_ground_terms(
                            f,
                            &self.bool_vars,
                            &mut seen_cand,
                            &mut candidates,
                        );
                    }
                    for fa in foralls {
                        if let VirExpr::ForallRange {
                            ref var,
                            ref lo,
                            ref hi,
                            ref body,
                        } = fa
                        {
                            let mut count_for_fa = theory_state
                                .instantiated_foralls
                                .iter()
                                .filter(|(f0, _)| f0 == &fa)
                                .count();
                            for term in &candidates {
                                if count_for_fa >= 16 {
                                    break;
                                }
                                let key = (fa.clone(), term.clone());
                                if theory_state.instantiated_foralls.insert(key) {
                                    let mut s = HashMap::new();
                                    s.insert(var.clone(), term.clone());
                                    let inst_body = subst_capture_avoiding(body, &s);
                                    let guard = VirExpr::and(
                                        VirExpr::le((**lo).clone(), term.clone()),
                                        VirExpr::lt(term.clone(), (**hi).clone()),
                                    );
                                    next.push(VirExpr::implies(guard, inst_body));
                                    count_for_fa += 1;
                                    changed = true;
                                }
                            }
                        }
                    }
                }
            }

            // Detect equality bindings `x == const` or `x == y` (useful for simplifying nonlinear terms, selects, and foralls!)
            for f in &next {
                if let VirExpr::Eq(a, b) = f {
                    if !is_bool_expr(a, &self.bool_vars) && !is_bool_expr(b, &self.bool_vars) {
                        if let Some((var_name, target)) = extract_useful_subst(a, b) {
                            if !var_subst.contains_key(&var_name) && !occurs_in(&var_name, &target)
                                && has_nonlinear_or_branch(&next, &var_name) {
                                    insert_var_subst(var_subst, var_name, target);
                                    changed = true;
                                    break;
                                }
                        }
                    }
                }
            }

            // Deduplicate identical lifted-let definitions: `v1 == rhs` & `v2 == rhs` => `v1 == v2`
            if !changed {
                let mut rhs_to_var: HashMap<&VirExpr, &str> = HashMap::new();
                for f in &next {
                    if let VirExpr::Eq(a, b) = f {
                        if !is_bool_expr(a, &self.bool_vars) && !is_bool_expr(b, &self.bool_vars) {
                            let pair = match (a.as_ref(), b.as_ref()) {
                                (VirExpr::Var(v), rhs)
                                    if !matches!(rhs, VirExpr::Var(_) | VirExpr::Int(_))
                                        && !contains_branch_or_let(rhs) =>
                                {
                                    Some((v.as_str(), rhs))
                                }
                                (rhs, VirExpr::Var(v))
                                    if !matches!(rhs, VirExpr::Var(_) | VirExpr::Int(_))
                                        && !contains_branch_or_let(rhs) =>
                                {
                                    Some((v.as_str(), rhs))
                                }
                                _ => None,
                            };
                            if let Some((v, rhs)) = pair {
                                if let Some(&prev_v) = rhs_to_var.get(rhs) {
                                    if prev_v != v {
                                        let (hi, lo) = if v > prev_v {
                                            (v, prev_v)
                                        } else {
                                            (prev_v, v)
                                        };
                                        if !var_subst.contains_key(hi) {
                                            insert_var_subst(
                                                var_subst,
                                                hi.to_string(),
                                                VirExpr::Var(lo.to_string()),
                                            );
                                            changed = true;
                                            break;
                                        }
                                    }
                                } else {
                                    rhs_to_var.insert(rhs, v);
                                }
                            }
                        }
                    }
                }
            }

            formulas = next;
            if !changed {
                break;
            }
        }

        // 1b. Direct propositional contradiction check (`P` and `!P` for arbitrary boolean atoms)
        {
            let mut pos_atoms: HashSet<&VirExpr> = HashSet::new();
            for f in &formulas {
                if !matches!(f, VirExpr::Not(_)) {
                    pos_atoms.insert(f);
                }
            }
            for f in &formulas {
                if let VirExpr::Not(inner) = f {
                    if pos_atoms.contains(inner.as_ref()) {
                        return Ok(());
                    }
                }
            }
        }

        // 2. Quick prune: check if the already-flat linear constraints are UNSAT before splitting!
        let flat_only: Vec<&VirExpr> = formulas
            .iter()
            .filter(|f| is_flat_atom(f, &self.bool_vars))
            .collect();
        let all_flat = flat_only.len() == formulas.len();

        if !flat_only.is_empty() && !all_flat {
            if let FlatCheck::Unsat = check_flat_conjunction(&flat_only, true) {
                return Ok(());
            }
        }

        // 3. If any formula contains an `Ite`, simplify or split on it!
        if let Some((idx, cond)) = find_first_ite_cond(&formulas) {
            // Try pruning using current flat constraints BEFORE branching!
            if is_flat_atom(&cond, &self.bool_vars) {
                let neg_cond = simplify(&VirExpr::not(cond.clone()), &self.bool_vars);
                let mut probe_neg = flat_only.clone();
                probe_neg.push(&neg_cond);
                if matches!(check_flat_conjunction(&probe_neg, true), FlatCheck::Unsat) {
                    // `cond` is already entailed TRUE!
                    formulas[idx] = replace_first_ite(&formulas[idx], true);
                    return self.refute(formulas, bool_model, var_subst, theory_state);
                }
                let mut probe_pos = flat_only.clone();
                probe_pos.push(&cond);
                if matches!(check_flat_conjunction(&probe_pos, true), FlatCheck::Unsat) {
                    // `cond` is already entailed FALSE!
                    formulas[idx] = replace_first_ite(&formulas[idx], false);
                    return self.refute(formulas, bool_model, var_subst, theory_state);
                }
            }

            if self.branches >= self.max_branches {
                return Err((
                    "branch exploration limit reached before completing proof".to_string(),
                    None,
                ));
            }
            self.branches += 1;

            // Branch 1: cond is TRUE
            let mut b1 = formulas.clone();
            b1[idx] = replace_first_ite(&b1[idx], true);
            b1.push(cond.clone());
            let mut bm1 = bool_model.clone();
            let mut vs1 = var_subst.clone();
            let mut ts1 = theory_state.clone();
            self.refute(b1, &mut bm1, &mut vs1, &mut ts1)?;

            // Branch 2: cond is FALSE
            let mut b2 = formulas;
            b2[idx] = replace_first_ite(&b2[idx], false);
            b2.push(VirExpr::not(cond));
            let mut bm2 = bool_model.clone();
            let mut vs2 = var_subst.clone();
            let mut ts2 = theory_state.clone();
            return self.refute(b2, &mut bm2, &mut vs2, &mut ts2);
        }

        // 4. Split any Implies, Or, or Boolean Eq/Ne
        for (idx, f) in formulas.iter().enumerate() {
            match f {
                VirExpr::Implies(a, b) => {
                    let mut rest = formulas.clone();
                    rest.remove(idx);
                    return self.split_or(
                        rest,
                        VirExpr::not((**a).clone()),
                        (**b).clone(),
                        bool_model,
                        var_subst,
                        theory_state,
                    );
                }
                VirExpr::Or(a, b) => {
                    let mut rest = formulas.clone();
                    rest.remove(idx);
                    return self.split_or(
                        rest,
                        (**a).clone(),
                        (**b).clone(),
                        bool_model,
                        var_subst,
                        theory_state,
                    );
                }
                VirExpr::Eq(a, b)
                    if is_bool_expr(a, &self.bool_vars) || is_bool_expr(b, &self.bool_vars) =>
                {
                    let mut rest = formulas.clone();
                    rest.remove(idx);
                    let lhs = VirExpr::and((**a).clone(), (**b).clone());
                    let rhs = VirExpr::and(VirExpr::not((**a).clone()), VirExpr::not((**b).clone()));
                    return self.split_or(rest, lhs, rhs, bool_model, var_subst, theory_state);
                }
                VirExpr::Ne(a, b)
                    if is_bool_expr(a, &self.bool_vars) || is_bool_expr(b, &self.bool_vars) =>
                {
                    let mut rest = formulas.clone();
                    rest.remove(idx);
                    let lhs = VirExpr::and((**a).clone(), VirExpr::not((**b).clone()));
                    let rhs = VirExpr::and(VirExpr::not((**a).clone()), (**b).clone());
                    return self.split_or(rest, lhs, rhs, bool_model, var_subst, theory_state);
                }
                _ => {}
            }
        }

        // 5. All formulas are now flat arithmetic / theory literals! Run full LIA + theory solver!
        self.branches += 1;
        let refs: Vec<&VirExpr> = formulas.iter().collect();
        match check_flat_conjunction(&refs, false) {
            FlatCheck::Unsat => Ok(()),
            FlatCheck::Sat(int_model) => {
                let cex = build_counterexample(&self.user_vars, &int_model, bool_model, var_subst);
                Err((
                    "postcondition or safety obligation is not entailed on a reachable branch"
                        .to_string(),
                    cex,
                ))
            }
            FlatCheck::Unknown(msg) => Err((msg, None)),
        }
    }

    fn split_or(
        &mut self,
        base: Vec<VirExpr>,
        a: VirExpr,
        b: VirExpr,
        bool_model: &HashMap<String, bool>,
        var_subst: &HashMap<String, VirExpr>,
        theory_state: &TheoryState,
    ) -> ProveResult {
        if self.branches >= self.max_branches {
            return Err((
                "branch exploration limit reached before completing proof".to_string(),
                None,
            ));
        }
        let mut b1 = base.clone();
        b1.push(a);
        let mut bm1 = bool_model.clone();
        let mut vs1 = var_subst.clone();
        let mut ts1 = theory_state.clone();
        self.refute(b1, &mut bm1, &mut vs1, &mut ts1)?;

        let mut b2 = base;
        b2.push(b);
        let mut bm2 = bool_model.clone();
        let mut vs2 = var_subst.clone();
        let mut ts2 = theory_state.clone();
        self.refute(b2, &mut bm2, &mut vs2, &mut ts2)
    }

    fn lift_one_let(&mut self, expr: &VirExpr) -> Option<(VirExpr, Vec<VirExpr>)> {
        let mut lifted = Vec::new();
        let mut found = false;
        let rewritten = self.lift_let_rec(expr, &mut lifted, &mut found);
        if found {
            Some((rewritten, lifted))
        } else {
            None
        }
    }

    fn lift_let_rec(
        &mut self,
        expr: &VirExpr,
        lifted: &mut Vec<VirExpr>,
        found: &mut bool,
    ) -> VirExpr {
        if *found {
            return expr.clone();
        }
        match expr {
            VirExpr::Let { name, val, body } => {
                *found = true;
                if is_simple_subst_expr(val, &self.bool_vars) {
                    let mut subst = HashMap::new();
                    subst.insert(name.clone(), (**val).clone());
                    subst_capture_avoiding(body, &subst)
                } else {
                    let vname = self.fresh_var("let");
                    if is_bool_expr(val, &self.bool_vars) {
                        self.bool_vars.insert(vname.clone());
                    }
                    let mut subst = HashMap::new();
                    subst.insert(name.clone(), VirExpr::Var(vname.clone()));
                    lifted.push(VirExpr::eq(VirExpr::Var(vname), (**val).clone()));
                    subst_capture_avoiding(body, &subst)
                }
            }
            // Lift Let out of Ite condition (always evaluated), but never out of Ite/Or/Implies branches
            VirExpr::Ite(c, t, e) => VirExpr::ite(
                self.lift_let_rec(c, lifted, found),
                (**t).clone(),
                (**e).clone(),
            ),
            VirExpr::Or(_, _) | VirExpr::Implies(_, _) | VirExpr::ForallRange { .. } => {
                expr.clone()
            }
            VirExpr::Neg(a) => VirExpr::Neg(Box::new(self.lift_let_rec(a, lifted, found))),
            VirExpr::Not(a) => VirExpr::Not(Box::new(self.lift_let_rec(a, lifted, found))),
            VirExpr::Add(a, b) => VirExpr::add(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Sub(a, b) => VirExpr::sub(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Mul(a, b) => VirExpr::mul(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::TDiv(a, b) => VirExpr::tdiv(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::TMod(a, b) => VirExpr::tmod(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
                Box::new(self.lift_let_rec(a, lifted, found)),
                Box::new(self.lift_let_rec(b, lifted, found)),
            ),
            VirExpr::BitOr(a, b) => VirExpr::BitOr(
                Box::new(self.lift_let_rec(a, lifted, found)),
                Box::new(self.lift_let_rec(b, lifted, found)),
            ),
            VirExpr::BitXor(a, b) => VirExpr::BitXor(
                Box::new(self.lift_let_rec(a, lifted, found)),
                Box::new(self.lift_let_rec(b, lifted, found)),
            ),
            VirExpr::Shl(a, b) => VirExpr::Shl(
                Box::new(self.lift_let_rec(a, lifted, found)),
                Box::new(self.lift_let_rec(b, lifted, found)),
            ),
            VirExpr::Shr(a, b) => VirExpr::Shr(
                Box::new(self.lift_let_rec(a, lifted, found)),
                Box::new(self.lift_let_rec(b, lifted, found)),
            ),
            VirExpr::Eq(a, b) => VirExpr::eq(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Ne(a, b) => VirExpr::ne(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Lt(a, b) => VirExpr::lt(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Le(a, b) => VirExpr::le(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Gt(a, b) => VirExpr::gt(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Ge(a, b) => VirExpr::ge(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::And(a, b) => VirExpr::and(
                self.lift_let_rec(a, lifted, found),
                self.lift_let_rec(b, lifted, found),
            ),
            VirExpr::Field { base, field } => VirExpr::Field {
                base: Box::new(self.lift_let_rec(base, lifted, found)),
                field: field.clone(),
            },
            VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
                base: Box::new(self.lift_let_rec(base, lifted, found)),
                updates: updates
                    .iter()
                    .map(|(k, v)| (k.clone(), self.lift_let_rec(v, lifted, found)))
                    .collect(),
            },
            VirExpr::StructLit { name, fields } => VirExpr::StructLit {
                name: name.clone(),
                fields: fields
                    .iter()
                    .map(|(k, v)| (k.clone(), self.lift_let_rec(v, lifted, found)))
                    .collect(),
            },
            VirExpr::Ctor { tag, args } => VirExpr::Ctor {
                tag: tag.clone(),
                args: args
                    .iter()
                    .map(|a| self.lift_let_rec(a, lifted, found))
                    .collect(),
            },
            VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
                expr: Box::new(self.lift_let_rec(expr, lifted, found)),
                tag: tag.clone(),
            },
            VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
                expr: Box::new(self.lift_let_rec(expr, lifted, found)),
                tag: tag.clone(),
                index: *index,
            },
            VirExpr::Select { array, index } => VirExpr::Select {
                array: Box::new(self.lift_let_rec(array, lifted, found)),
                index: Box::new(self.lift_let_rec(index, lifted, found)),
            },
            VirExpr::Store {
                array,
                index,
                value,
            } => VirExpr::Store {
                array: Box::new(self.lift_let_rec(array, lifted, found)),
                index: Box::new(self.lift_let_rec(index, lifted, found)),
                value: Box::new(self.lift_let_rec(value, lifted, found)),
            },
            VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
                array: Box::new(self.lift_let_rec(array, lifted, found)),
                len: Box::new(self.lift_let_rec(len, lifted, found)),
                target: *target,
            },
            VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
                array: Box::new(self.lift_let_rec(array, lifted, found)),
                len: Box::new(self.lift_let_rec(len, lifted, found)),
                field: field.clone(),
            },
            VirExpr::FnCall { name, args } => VirExpr::FnCall {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| self.lift_let_rec(a, lifted, found))
                    .collect(),
            },
            _ => expr.clone(),
        }
    }
}

