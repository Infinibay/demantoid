use super::*;

pub(super) fn apply_theory_axioms(
    tb: &mut TheoryBuilder,
    lia: &mut LiaSolver,
    unknown_sign_divs: &mut Vec<(LinExpr, usize, usize, BigInt)>,
    out_eqs: &mut Vec<LinExpr>,
    out_les: &mut Vec<LinExpr>,
) {
    // 1. Bitwise axioms (may introduce new div/mod terms for exact mask/shift identities!)
    let bit_terms = tb.bit_terms.clone();
    for bt in bit_terms {
        let res_lin = LinExpr::from_var(bt.res);
        lia.ensure_var(bt.res);
        let lhs_nonneg = lin_implies_ge(lia, &bt.lhs, &BigInt::zero());
        let rhs_nonneg = lin_implies_ge(lia, &bt.rhs, &BigInt::zero());
        match bt.op {
            BitOp::And => {
                // Constant mask `x & c` with `c >= 0`: ALWAYS `0 <= (x & c) <= c`
                let const_and_other = if let Some(c) = bt.rhs.as_const() {
                    if !c.is_neg() {
                        Some((c.clone(), bt.lhs.clone(), lhs_nonneg))
                    } else {
                        None
                    }
                } else if let Some(c) = bt.lhs.as_const() {
                    if !c.is_neg() {
                        Some((c.clone(), bt.rhs.clone(), rhs_nonneg))
                    } else {
                        None
                    }
                } else {
                    None
                };

                if let Some((c, other, other_nonneg)) = const_and_other {
                    add_lin_ge_rec(lia, &res_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &res_lin, &LinExpr::from_const(c.clone()), out_les);
                    if other_nonneg {
                        add_lin_le_rec(lia, &res_lin, &other, out_les);
                        if let Some(k) = c.as_pow2_minus_one() {
                            if (1..=63).contains(&k) {
                                let modulus = BigInt::pow2(k);
                                let (_q, r) =
                                    tb.intern_div_mod(other, LinExpr::from_const(modulus));
                                lia.ensure_var(r);
                                add_lin_eq_rec(lia, &res_lin, &LinExpr::from_var(r), out_eqs);
                            }
                        }
                    }
                } else if lhs_nonneg && rhs_nonneg {
                    add_lin_ge_rec(lia, &res_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &res_lin, &bt.lhs, out_les);
                    add_lin_le_rec(lia, &res_lin, &bt.rhs, out_les);
                }
            }
            BitOp::Or => {
                if lhs_nonneg && rhs_nonneg {
                    add_lin_ge_rec(lia, &res_lin, &bt.lhs, out_les);
                    add_lin_ge_rec(lia, &res_lin, &bt.rhs, out_les);
                    add_lin_le_rec(lia, &res_lin, &bt.lhs.add(&bt.rhs), out_les);
                    let (_, u1) = lin_bounds(lia, &bt.lhs);
                    let (_, u2) = lin_bounds(lia, &bt.rhs);
                    if let (Some(a), Some(b)) = (u1, u2) {
                        if !a.is_neg() && !b.is_neg() {
                            let bits = a.bit_len().max(b.bit_len());
                            if bits <= 64 {
                                let mask = &BigInt::pow2(bits) - &BigInt::one();
                                add_lin_le_rec(lia, &res_lin, &LinExpr::from_const(mask), out_les);
                            }
                        }
                    }
                }
            }
            BitOp::Xor => {
                if bt.lhs == bt.rhs {
                    add_lin_eq_rec(lia, &res_lin, &LinExpr::zero(), out_eqs);
                } else if bt.lhs.as_const().is_some_and(BigInt::is_zero) {
                    add_lin_eq_rec(lia, &res_lin, &bt.rhs, out_eqs);
                } else if bt.rhs.as_const().is_some_and(BigInt::is_zero) {
                    add_lin_eq_rec(lia, &res_lin, &bt.lhs, out_eqs);
                } else if lhs_nonneg && rhs_nonneg {
                    add_lin_ge_rec(lia, &res_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &res_lin, &bt.lhs.add(&bt.rhs), out_les);
                    let (_, u1) = lin_bounds(lia, &bt.lhs);
                    let (_, u2) = lin_bounds(lia, &bt.rhs);
                    if let (Some(a), Some(b)) = (u1, u2) {
                        if !a.is_neg() && !b.is_neg() {
                            let bits = a.bit_len().max(b.bit_len());
                            if bits <= 64 {
                                let mask = &BigInt::pow2(bits) - &BigInt::one();
                                add_lin_le_rec(lia, &res_lin, &LinExpr::from_const(mask), out_les);
                            }
                        }
                    }
                }
            }
            BitOp::Shr => {
                if let Some(k_big) = bt.rhs.as_const() {
                    if let Some(k) = k_big.to_u64() {
                        if k < 64 && lhs_nonneg {
                            if k == 0 {
                                add_lin_eq_rec(lia, &res_lin, &bt.lhs, out_eqs);
                            } else {
                                let div = BigInt::pow2(k as u32);
                                let (q, _r) =
                                    tb.intern_div_mod(bt.lhs.clone(), LinExpr::from_const(div));
                                lia.ensure_var(q);
                                add_lin_eq_rec(lia, &res_lin, &LinExpr::from_var(q), out_eqs);
                            }
                        }
                    }
                }
            }
            BitOp::Shl => {
                if let Some(k_big) = bt.rhs.as_const() {
                    if let Some(k) = k_big.to_u64() {
                        if k < 64 && lhs_nonneg {
                            if k == 0 {
                                add_lin_eq_rec(lia, &res_lin, &bt.lhs, out_eqs);
                            } else {
                                let mult = BigInt::pow2(k as u32);
                                let shifted = bt.lhs.scale(&mult);
                                if lin_implies_le(lia, &shifted, &i64_max()) {
                                    add_lin_eq_rec(lia, &res_lin, &shifted, out_eqs);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 2. Nonlinear multiplication axioms (sign + partial linear bounds + McCormick envelopes)
    for mt in &tb.mul_terms {
        let p_lin = LinExpr::from_var(mt.prod);
        lia.ensure_var(mt.prod);
        let (lx_opt, ux_opt) = lin_bounds(lia, &mt.lhs);
        let (ly_opt, uy_opt) = lin_bounds(lia, &mt.rhs);

        if let (Some(lx), Some(ux)) = (&lx_opt, &ux_opt) {
            if lx == ux {
                add_lin_eq_rec(lia, &p_lin, &mt.rhs.scale(lx), out_eqs);
                continue;
            }
        }
        if let (Some(ly), Some(uy)) = (&ly_opt, &uy_opt) {
            if ly == uy {
                add_lin_eq_rec(lia, &p_lin, &mt.lhs.scale(ly), out_eqs);
                continue;
            }
        }

        let x_ge0 = lin_implies_ge(lia, &mt.lhs, &BigInt::zero());
        let x_le0 = lin_implies_le(lia, &mt.lhs, &BigInt::zero());
        let y_ge0 = lin_implies_ge(lia, &mt.rhs, &BigInt::zero());
        let y_le0 = lin_implies_le(lia, &mt.rhs, &BigInt::zero());

        if (x_ge0 && y_ge0) || (x_le0 && y_le0) {
            add_lin_ge_rec(lia, &p_lin, &LinExpr::zero(), out_les);
        }
        if (x_ge0 && y_le0) || (x_le0 && y_ge0) {
            add_lin_le_rec(lia, &p_lin, &LinExpr::zero(), out_les);
        }
        if lin_implies_ge(lia, &mt.lhs, &BigInt::one())
            && lin_implies_ge(lia, &mt.rhs, &BigInt::one())
        {
            add_lin_ge_rec(lia, &p_lin, &LinExpr::from_const(BigInt::one()), out_les);
        }

        // Partial linear envelopes (sound whenever one side has known sign!)
        if y_ge0 {
            if let Some(lx) = &lx_opt {
                add_lin_ge_rec(lia, &p_lin, &mt.rhs.scale(lx), out_les);
            }
            if let Some(ux) = &ux_opt {
                add_lin_le_rec(lia, &p_lin, &mt.rhs.scale(ux), out_les);
            }
        }
        if x_ge0 {
            if let Some(ly) = &ly_opt {
                add_lin_ge_rec(lia, &p_lin, &mt.lhs.scale(ly), out_les);
            }
            if let Some(uy) = &uy_opt {
                add_lin_le_rec(lia, &p_lin, &mt.lhs.scale(uy), out_les);
            }
        }
        if y_le0 {
            if let Some(lx) = &lx_opt {
                add_lin_le_rec(lia, &p_lin, &mt.rhs.scale(lx), out_les);
            }
            if let Some(ux) = &ux_opt {
                add_lin_ge_rec(lia, &p_lin, &mt.rhs.scale(ux), out_les);
            }
        }
        if x_le0 {
            if let Some(ly) = &ly_opt {
                add_lin_le_rec(lia, &p_lin, &mt.lhs.scale(ly), out_les);
            }
            if let Some(uy) = &uy_opt {
                add_lin_ge_rec(lia, &p_lin, &mt.lhs.scale(uy), out_les);
            }
        }

        // Full McCormick envelopes when both variables are bounded
        if let (Some(lx), Some(ux), Some(ly), Some(uy)) = (&lx_opt, &ux_opt, &ly_opt, &uy_opt) {
            let env1 = mt
                .rhs
                .scale(lx)
                .add(&mt.lhs.scale(ly))
                .sub(&LinExpr::from_const(lx * ly));
            add_lin_ge_rec(lia, &p_lin, &env1, out_les);
            let env2 = mt
                .rhs
                .scale(ux)
                .add(&mt.lhs.scale(uy))
                .sub(&LinExpr::from_const(ux * uy));
            add_lin_ge_rec(lia, &p_lin, &env2, out_les);
            let env3 = mt
                .rhs
                .scale(ux)
                .add(&mt.lhs.scale(ly))
                .sub(&LinExpr::from_const(ux * ly));
            add_lin_le_rec(lia, &p_lin, &env3, out_les);
            let env4 = mt
                .rhs
                .scale(lx)
                .add(&mt.lhs.scale(uy))
                .sub(&LinExpr::from_const(lx * uy));
            add_lin_le_rec(lia, &p_lin, &env4, out_les);
        }
    }

    // 3. Truncated division & modulo axioms
    for dm in &tb.div_mod_terms {
        lia.ensure_var(dm.q);
        lia.ensure_var(dm.r);
        let q_lin = LinExpr::from_var(dm.q);
        let r_lin = LinExpr::from_var(dm.r);

        if let Some(c) = dm.den.as_const() {
            if c.is_pos() {
                // Exact linear relation: num == c * q + r
                let rhs = q_lin.scale(c).add(&r_lin);
                add_lin_eq_rec(lia, &dm.num, &rhs, out_eqs);

                let c_minus_1 = c - &BigInt::one();
                add_lin_le_rec(lia, &r_lin, &LinExpr::from_const(c_minus_1.clone()), out_les);
                add_lin_ge_rec(lia, &r_lin, &LinExpr::from_const(-&c_minus_1), out_les);

                if lin_implies_ge(lia, &dm.num, &BigInt::zero()) {
                    add_lin_ge_rec(lia, &r_lin, &LinExpr::zero(), out_les);
                    add_lin_ge_rec(lia, &q_lin, &LinExpr::zero(), out_les);
                } else if lin_implies_le(lia, &dm.num, &BigInt::zero()) {
                    add_lin_le_rec(lia, &r_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &q_lin, &LinExpr::zero(), out_les);
                } else {
                    unknown_sign_divs.push((dm.num.clone(), dm.q, dm.r, c.clone()));
                }
            }
        } else {
            // Variable divisor `den`
            let den_pos = lin_implies_ge(lia, &dm.den, &BigInt::one());
            if den_pos {
                let den_m1 = dm.den.sub(&LinExpr::from_const(BigInt::one()));
                add_lin_le_rec(lia, &r_lin, &den_m1, out_les);
                add_lin_ge_rec(lia, &r_lin, &den_m1.neg(), out_les);

                let num_ge0 = lin_implies_ge(lia, &dm.num, &BigInt::zero());
                let num_le0 = lin_implies_le(lia, &dm.num, &BigInt::zero());
                if num_ge0 && num_le0 {
                    add_lin_eq_rec(lia, &q_lin, &LinExpr::zero(), out_eqs);
                    add_lin_eq_rec(lia, &r_lin, &LinExpr::zero(), out_eqs);
                } else if num_ge0 {
                    add_lin_ge_rec(lia, &r_lin, &LinExpr::zero(), out_les);
                    add_lin_ge_rec(lia, &q_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &q_lin, &dm.num, out_les);
                    if lin_implies_le(lia, &dm.num.sub(&dm.den), &BigInt::from_i64(-1)) {
                        add_lin_eq_rec(lia, &q_lin, &LinExpr::zero(), out_eqs);
                        add_lin_eq_rec(lia, &r_lin, &dm.num, out_eqs);
                    }
                } else if num_le0 {
                    add_lin_le_rec(lia, &r_lin, &LinExpr::zero(), out_les);
                    add_lin_le_rec(lia, &q_lin, &LinExpr::zero(), out_les);
                }
            }
        }
    }
}

/// Exact integer algebraic reasoning over linear equalities & inequalities:
/// 1. Modular interval tightening: from `d * K + E == 0` where `d > 1` divides a subset of
///    coefficients and the remaining terms `E` have finite bounds `[E_min, E_max]`, deduce
///    `ceil(-E_max / d) <= K <= floor(-E_min / d)` (which collapses `K == 0` for byte packing!).
/// 2. Unit-coefficient Gaussian elimination: substitute `v = expr` across all equalities and
///    inequalities so shared variables (like `msg_len` or `y`) cancel and expose divisibility
///    contradictions (like `1 <= 64*(q1 - q2) <= 63` or `1 <= 4*(100*q1 - q2) <= 3`)!
pub(super) fn apply_modular_and_elim_tightening(
    lia: &mut LiaSolver,
    orig_eqs: &[LinExpr],
    orig_les: &[LinExpr],
) {
    if orig_eqs.is_empty() || lia.is_unsat() {
        return;
    }

    let mut work_eqs: Vec<LinExpr> = orig_eqs.to_vec();
    let mut work_les: Vec<LinExpr> = orig_les.to_vec();

    // Run up to 3 rounds of (modular interval tightening -> unit-coeff elimination)
    for _round in 0..3 {
        let mut derived_eqs: Vec<LinExpr> = Vec::new();
        let mut derived_les: Vec<LinExpr> = Vec::new();

        // Pass A: Modular interval tightening on every equality `sum(a_i * x_i) + c == 0`
        for eq in &work_eqs {
            if eq.terms.len() < 2 {
                continue;
            }
            // Collect distinct candidate moduli `d = |a_i| > 1`
            let mut moduli: Vec<BigInt> = eq
                .terms
                .values()
                .map(BigInt::abs)
                .filter(|c| *c > BigInt::one())
                .collect();
            moduli.sort();
            moduli.dedup();

            for d in moduli {
                let mut k_terms: BTreeMap<usize, BigInt> = BTreeMap::new();
                let mut e_expr = LinExpr::from_const(eq.constant.clone());
                for (&v, c) in &eq.terms {
                    if c.tmod(&d).is_zero() {
                        k_terms.insert(v, c.tdiv(&d));
                    } else {
                        e_expr.terms.insert(v, c.clone());
                    }
                }
                if k_terms.is_empty() || e_expr.terms.is_empty() {
                    continue;
                }
                let (e_min_opt, e_max_opt) = lin_bounds(lia, &e_expr);
                let k_vec: Vec<(usize, BigInt)> =
                    k_terms.iter().map(|(&v, c)| (v, c.clone())).collect();
                let mut k_lo: Option<BigInt> = None;
                let mut k_hi: Option<BigInt> = None;
                if let Some(e_min) = e_min_opt {
                    // d * K = -E <= -e_min  =>  K <= floor(-e_min / d)
                    let ub = (-&e_min).div_floor(&d);
                    lia.add_le(&k_vec, ub.clone());
                    k_hi = Some(ub);
                }
                if let Some(e_max) = e_max_opt {
                    // d * K = -E >= -e_max  =>  K >= ceil(-e_max / d)
                    let lb = (-&e_max).div_ceil(&d);
                    lia.add_ge(&k_vec, lb.clone());
                    k_lo = Some(lb);
                }
                if lia.is_unsat() {
                    return;
                }
                if let (Some(lb), Some(ub)) = (k_lo, k_hi) {
                    if lb == ub {
                        // Exact integer equality K == lb deduced!
                        let new_eq = LinExpr {
                            constant: -&lb,
                            terms: k_terms,
                        };
                        lia.add_eq(&new_eq.to_terms_vec(), -&new_eq.constant);
                        derived_eqs.push(new_eq);
                        // Also E == -d * lb!
                        let rem_eq = e_expr.add(&LinExpr::from_const(&d * &lb));
                        lia.add_eq(&rem_eq.to_terms_vec(), -&rem_eq.constant);
                        derived_eqs.push(rem_eq);
                    }
                }
            }
        }

        work_eqs.extend(derived_eqs);

        // Pass B: Unit-coefficient Gaussian elimination across a working copy of equalities & inequalities
        let mut elim_eqs = work_eqs.clone();
        let mut elim_les = work_les.clone();
        // Also include direct variable bounds from `lia` for variables appearing in `work_eqs`
        let mut eq_vars: Vec<usize> = work_eqs
            .iter()
            .flat_map(|e| e.terms.keys().copied())
            .collect();
        eq_vars.sort();
        eq_vars.dedup();
        for v in eq_vars {
            let (lb, ub) = lia.var_bounds(v);
            if let Some(l) = lb {
                // l - v <= 0
                elim_les.push(LinExpr::from_const(l).sub(&LinExpr::from_var(v)));
            }
            if let Some(u) = ub {
                // v - u <= 0
                elim_les.push(LinExpr::from_var(v).sub(&LinExpr::from_const(u)));
            }
        }

        let mut used = vec![false; elim_eqs.len()];
        for i in 0..elim_eqs.len() {
            if used[i] {
                continue;
            }
            // Pick a variable with coefficient +1 or -1 in elim_eqs[i]
            let pivot = elim_eqs[i]
                .terms
                .iter()
                .find(|(_, c)| c.is_one() || **c == BigInt::from_i64(-1))
                .map(|(&v, c)| (v, c.clone()));
            let Some((piv_var, piv_coeff)) = pivot else {
                continue;
            };
            used[i] = true;
            // Express piv_var = rhs_expr
            let mut rhs_expr = elim_eqs[i].clone();
            rhs_expr.terms.remove(&piv_var);
            if piv_coeff.is_one() {
                rhs_expr = rhs_expr.neg();
            }

            // Substitute piv_var into all other equalities
            for (j, eq) in elim_eqs.iter_mut().enumerate() {
                if j == i {
                    continue;
                }
                if let Some(c) = eq.terms.remove(&piv_var) {
                    let sub_term = rhs_expr.scale(&c);
                    *eq = eq.add(&sub_term);
                    if !eq.terms.is_empty() {
                        lia.add_eq(&eq.to_terms_vec(), -&eq.constant);
                        if lia.is_unsat() {
                            return;
                        }
                    } else if !eq.constant.is_zero() {
                        lia.add_eq(&[], BigInt::one()); // UNSAT!
                        return;
                    }
                }
            }

            // Substitute piv_var into all inequalities (exposes GCD tightening like 1 <= 64*k <= 63!)
            for le in &mut elim_les {
                if let Some(c) = le.terms.remove(&piv_var) {
                    let sub_term = rhs_expr.scale(&c);
                    *le = le.add(&sub_term);
                    lia.add_le(&le.to_terms_vec(), -&le.constant);
                    if lia.is_unsat() {
                        return;
                    }
                    derived_les.push(le.clone());
                }
            }
        }

        // Keep any newly reduced non-trivial equalities for the next round of modular tightening
        let prev_len = work_eqs.len();
        for eq in elim_eqs {
            if !eq.terms.is_empty() && !work_eqs.contains(&eq) {
                work_eqs.push(eq);
            }
        }
        work_les.extend(derived_les);
        if work_eqs.len() == prev_len {
            break;
        }
    }
}

pub(super) fn apply_eager_congruence(
    uf_apps: &[UfApp],
    lia: &mut LiaSolver,
    all_eqs: &mut Vec<LinExpr>,
) {
    if uf_apps.len() < 2 {
        return;
    }
    for i in 0..uf_apps.len() {
        for j in (i + 1)..uf_apps.len() {
            let a = &uf_apps[i];
            let b = &uf_apps[j];
            if a.func != b.func || a.args.len() != b.args.len() || a.res == b.res {
                continue;
            }
            let all_args_eq = a.args.iter().zip(b.args.iter()).all(|(x, y)| {
                let diff = x.sub(y);
                lin_implies_le(lia, &diff, &BigInt::zero())
                    && lin_implies_ge(lia, &diff, &BigInt::zero())
            });
            if all_args_eq {
                add_lin_eq_rec(lia, &LinExpr::from_var(a.res), &LinExpr::from_var(b.res), all_eqs);
                if lia.is_unsat() {
                    return;
                }
            }
        }
    }
}

pub(super) fn solve_lia_with_lazy_splits(
    lia: &mut LiaSolver,
    diseqs: &[LinExpr],
    unknown_sign_divs: &[(LinExpr, usize, usize, BigInt)],
    uf_apps: &[UfApp],
    all_eqs: &[LinExpr],
    all_les: &[LinExpr],
    budget: &mut usize,
) -> LiaResult {
    match lia.solve_int() {
        LiaResult::Unsat => LiaResult::Unsat,
        LiaResult::Unknown => LiaResult::Unknown,
        LiaResult::Sat(model) => {
            // 1. Check unknown-sign truncated division consistency on the model
            for (num, q, r, c) in unknown_sign_divs {
                let nv = num.eval(&model);
                let rv = model.get(*r).cloned().unwrap_or_else(BigInt::zero);
                let bad_pos = !nv.is_neg() && rv.is_neg();
                let bad_neg = nv.is_neg() && rv.is_pos();
                if bad_pos || bad_neg {
                    if *budget == 0 {
                        return LiaResult::Unknown;
                    }
                    *budget -= 1;
                    let c_m1 = c - &BigInt::one();

                    // Sub 1: num >= 0 => 0 <= r <= c-1, q >= 0
                    let mut s1 = lia.clone();
                    add_lin_ge(&mut s1, num, &LinExpr::zero());
                    add_lin_ge(&mut s1, &LinExpr::from_var(*r), &LinExpr::zero());
                    add_lin_le(&mut s1, &LinExpr::from_var(*r), &LinExpr::from_const(c_m1.clone()));
                    add_lin_ge(&mut s1, &LinExpr::from_var(*q), &LinExpr::zero());
                    apply_modular_and_elim_tightening(&mut s1, all_eqs, all_les);
                    match solve_lia_with_lazy_splits(
                        &mut s1,
                        diseqs,
                        unknown_sign_divs,
                        uf_apps,
                        all_eqs,
                        all_les,
                        budget,
                    ) {
                        LiaResult::Unsat => {}
                        other => return other,
                    }

                    // Sub 2: num <= -1 => -(c-1) <= r <= 0, q <= 0
                    let mut s2 = lia.clone();
                    add_lin_le(&mut s2, num, &LinExpr::from_const(BigInt::from_i64(-1)));
                    add_lin_le(&mut s2, &LinExpr::from_var(*r), &LinExpr::zero());
                    add_lin_ge(&mut s2, &LinExpr::from_var(*r), &LinExpr::from_const(-c_m1));
                    add_lin_le(&mut s2, &LinExpr::from_var(*q), &LinExpr::zero());
                    apply_modular_and_elim_tightening(&mut s2, all_eqs, all_les);
                    return solve_lia_with_lazy_splits(
                        &mut s2,
                        diseqs,
                        unknown_sign_divs,
                        uf_apps,
                        all_eqs,
                        all_les,
                        budget,
                    );
                }
            }

            // 2. Check all disequalities (`expr != 0`) on the model
            for d in diseqs {
                if d.eval(&model).is_zero() {
                    if *budget == 0 {
                        return LiaResult::Unknown;
                    }
                    *budget -= 1;

                    // Sub 1: d <= -1
                    let mut s1 = lia.clone();
                    s1.add_le(&d.to_terms_vec(), &(-&d.constant) - &BigInt::one());
                    let mut les1 = all_les.to_vec();
                    les1.push(d.add(&LinExpr::from_const(BigInt::one())));
                    apply_modular_and_elim_tightening(&mut s1, all_eqs, &les1);
                    match solve_lia_with_lazy_splits(
                        &mut s1,
                        diseqs,
                        unknown_sign_divs,
                        uf_apps,
                        all_eqs,
                        &les1,
                        budget,
                    ) {
                        LiaResult::Unsat => {}
                        other => return other,
                    }

                    // Sub 2: d >= 1
                    let mut s2 = lia.clone();
                    s2.add_ge(&d.to_terms_vec(), &(-&d.constant) + &BigInt::one());
                    let mut les2 = all_les.to_vec();
                    les2.push(d.neg().add(&LinExpr::from_const(BigInt::one())));
                    apply_modular_and_elim_tightening(&mut s2, all_eqs, &les2);
                    return solve_lia_with_lazy_splits(
                        &mut s2,
                        diseqs,
                        unknown_sign_divs,
                        uf_apps,
                        all_eqs,
                        &les2,
                        budget,
                    );
                }
            }

            // 3. Check EUF / Array-Select congruence on the candidate integer model:
            //    if f(x1..xk) and f(y1..yk) have equal arg values under `model` yet different results,
            //    lazily split on (args equal => res equal) vs (some arg differs)!
            for i in 0..uf_apps.len() {
                for j in (i + 1)..uf_apps.len() {
                    let a = &uf_apps[i];
                    let b = &uf_apps[j];
                    if a.func != b.func || a.args.len() != b.args.len() || a.res == b.res {
                        continue;
                    }
                    let ra = model.get(a.res).cloned().unwrap_or_else(BigInt::zero);
                    let rb = model.get(b.res).cloned().unwrap_or_else(BigInt::zero);
                    if ra == rb {
                        continue;
                    }
                    let args_equal_in_model = a
                        .args
                        .iter()
                        .zip(b.args.iter())
                        .all(|(x, y)| x.eval(&model) == y.eval(&model));
                    if !args_equal_in_model {
                        continue;
                    }
                    if *budget == 0 {
                        return LiaResult::Unknown;
                    }
                    *budget -= 1;

                    // Branch 0: all args equal AND results equal!
                    {
                        let mut s_eq = lia.clone();
                        let mut eqs_eq = all_eqs.to_vec();
                        for (x, y) in a.args.iter().zip(b.args.iter()) {
                            add_lin_eq_rec(&mut s_eq, x, y, &mut eqs_eq);
                        }
                        add_lin_eq_rec(
                            &mut s_eq,
                            &LinExpr::from_var(a.res),
                            &LinExpr::from_var(b.res),
                            &mut eqs_eq,
                        );
                        apply_modular_and_elim_tightening(&mut s_eq, &eqs_eq, all_les);
                        match solve_lia_with_lazy_splits(
                            &mut s_eq,
                            diseqs,
                            unknown_sign_divs,
                            uf_apps,
                            &eqs_eq,
                            all_les,
                            budget,
                        ) {
                            LiaResult::Unsat => {}
                            other => return other,
                        }
                    }

                    // Other branches: for each arg k, either arg_a[k] < arg_b[k] or arg_a[k] > arg_b[k]
                    for (x, y) in a.args.iter().zip(b.args.iter()) {
                        let d = x.sub(y);
                        if d.as_const().is_some_and(BigInt::is_zero) {
                            continue;
                        }
                        // d <= -1
                        let mut s1 = lia.clone();
                        s1.add_le(&d.to_terms_vec(), &(-&d.constant) - &BigInt::one());
                        let mut les1 = all_les.to_vec();
                        les1.push(d.add(&LinExpr::from_const(BigInt::one())));
                        apply_modular_and_elim_tightening(&mut s1, all_eqs, &les1);
                        match solve_lia_with_lazy_splits(
                            &mut s1,
                            diseqs,
                            unknown_sign_divs,
                            uf_apps,
                            all_eqs,
                            &les1,
                            budget,
                        ) {
                            LiaResult::Unsat => {}
                            other => return other,
                        }

                        // d >= 1
                        let mut s2 = lia.clone();
                        s2.add_ge(&d.to_terms_vec(), &(-&d.constant) + &BigInt::one());
                        let mut les2 = all_les.to_vec();
                        les2.push(d.neg().add(&LinExpr::from_const(BigInt::one())));
                        apply_modular_and_elim_tightening(&mut s2, all_eqs, &les2);
                        match solve_lia_with_lazy_splits(
                            &mut s2,
                            diseqs,
                            unknown_sign_divs,
                            uf_apps,
                            all_eqs,
                            &les2,
                            budget,
                        ) {
                            LiaResult::Unsat => {}
                            other => return other,
                        }
                    }
                    return LiaResult::Unsat;
                }
            }

            LiaResult::Sat(model)
        }
    }
}

pub(super) fn build_counterexample(
    user_vars: &[String],
    int_model: &HashMap<String, BigInt>,
    bool_model: &HashMap<String, bool>,
    var_subst: &HashMap<String, VirExpr>,
) -> Option<Vec<(String, String)>> {
    let mut entries = Vec::new();
    for v in user_vars {
        if let Some(b) = bool_model.get(v) {
            entries.push((v.clone(), b.to_string()));
        } else if let Some(val) = int_model.get(v) {
            entries.push((v.clone(), val.to_string()));
        } else if let Some(val) = resolve_var_cex(v, int_model, bool_model, var_subst, 0) {
            entries.push((v.clone(), val));
        }
    }
    // Also include struct field variables for user params (e.g. `from.balance`)
    let mut field_entries: Vec<(String, String)> = int_model
        .iter()
        .filter(|(k, _)| {
            !k.starts_with("__")
                && !k.starts_with('<')
                && k.contains('.')
                && user_vars.iter().any(|u| k.starts_with(&format!("{u}.")))
        })
        .map(|(k, v)| (k.clone(), v.to_string()))
        .collect();
    field_entries.sort();
    entries.extend(field_entries);

    if entries.is_empty() {
        None
    } else {
        Some(entries)
    }
}

pub(super) fn resolve_var_cex(
    name: &str,
    int_model: &HashMap<String, BigInt>,
    bool_model: &HashMap<String, bool>,
    var_subst: &HashMap<String, VirExpr>,
    depth: usize,
) -> Option<String> {
    if depth > 8 {
        return None;
    }
    if let Some(b) = bool_model.get(name) {
        return Some(b.to_string());
    }
    if let Some(val) = int_model.get(name) {
        return Some(val.to_string());
    }
    if let Some(sub) = var_subst.get(name) {
        return match sub {
            VirExpr::Int(n) => Some(n.to_string()),
            VirExpr::Bool(b) => Some(b.to_string()),
            VirExpr::Var(other) => {
                resolve_var_cex(other, int_model, bool_model, var_subst, depth + 1)
            }
            _ => None,
        };
    }
    None
}

