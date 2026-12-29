use std::collections::BTreeMap;

use crate::bigint::{BigInt, BigRat};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LpResult {
    Sat,
    Unsat,
    Limit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiaResult {
    Sat(Vec<BigInt>),
    Unsat,
    Unknown,
}

/// Exact arbitrary-precision Linear Integer Arithmetic (QF_LIA) solver
/// using Dutertre-de Moura Simplex + Gomory Mixed-Integer (GMI) Cuts + Branch-and-Bound.
#[derive(Clone)]
pub struct LiaSolver {
    /// Maps external user variable ID -> internal tableau variable ID.
    /// Keeps dynamically added user/theory variables completely disjoint from slack variables.
    user_to_internal: Vec<usize>,
    is_slack: Vec<bool>,
    lower: Vec<Option<BigInt>>,
    upper: Vec<Option<BigInt>>,
    is_basic: Vec<bool>,
    basic_rows: BTreeMap<usize, BTreeMap<usize, BigRat>>,
    vals: Vec<BigRat>,
    unsat: bool,
}

impl LiaSolver {
    pub fn new(num_vars: usize) -> Self {
        Self {
            user_to_internal: (0..num_vars).collect(),
            is_slack: vec![false; num_vars],
            lower: vec![None; num_vars],
            upper: vec![None; num_vars],
            is_basic: vec![false; num_vars],
            basic_rows: BTreeMap::new(),
            vals: vec![BigRat::zero(); num_vars],
            unsat: false,
        }
    }

    pub fn is_unsat(&self) -> bool {
        self.unsat
    }

    pub fn ensure_var(&mut self, var: usize) {
        while self.user_to_internal.len() <= var {
            let col = self.lower.len();
            self.lower.push(None);
            self.upper.push(None);
            self.is_basic.push(false);
            self.is_slack.push(false);
            self.vals.push(BigRat::zero());
            self.user_to_internal.push(col);
        }
    }

    #[inline]
    fn intern_user_var(&mut self, var: usize) -> usize {
        self.ensure_var(var);
        self.user_to_internal[var]
    }

    pub fn var_bounds(&self, var: usize) -> (Option<BigInt>, Option<BigInt>) {
        if let Some(&col) = self.user_to_internal.get(var) {
            (self.lower[col].clone(), self.upper[col].clone())
        } else {
            (None, None)
        }
    }

    /// Add integer linear inequality `sum(coeff * var) <= rhs` over external user variable IDs.
    pub fn add_le(&mut self, raw_terms: &[(usize, BigInt)], rhs: BigInt) {
        if self.unsat {
            return;
        }
        let mut mapped = Vec::with_capacity(raw_terms.len());
        for (v, c) in raw_terms {
            if c.is_zero() {
                continue;
            }
            let col = self.intern_user_var(*v);
            mapped.push((col, c.clone()));
        }
        self.add_le_internal(&mapped, rhs);
    }

    fn add_le_internal(&mut self, raw_terms: &[(usize, BigInt)], mut rhs: BigInt) {
        if self.unsat {
            return;
        }
        let mut combined: BTreeMap<usize, BigInt> = BTreeMap::new();
        for (v, c) in raw_terms {
            if c.is_zero() {
                continue;
            }
            let entry = combined.entry(*v).or_insert_with(BigInt::zero);
            *entry = &*entry + c;
        }
        combined.retain(|_, c| !c.is_zero());

        if combined.is_empty() {
            if rhs.is_neg() {
                self.unsat = true;
            }
            return;
        }

        // Exact integer GCD tightening: if g | all a_i, divide by g and floor rhs
        let g = gcd_coeffs(&combined);
        if !g.is_one() && !g.is_zero() {
            for c in combined.values_mut() {
                *c = c.tdiv(&g);
            }
            rhs = rhs.div_floor(&g);
        }

        if combined.len() == 1 {
            let (&v, c) = combined.iter().next().unwrap();
            if c.is_pos() {
                let bound = rhs.div_floor(c);
                self.tighten_upper(v, bound);
            } else {
                let bound = rhs.div_ceil(c);
                self.tighten_lower(v, bound);
            }
            return;
        }

        self.add_row_constraint(&combined, None, Some(rhs));
    }

    /// Add integer linear inequality `sum(coeff * var) >= rhs`.
    pub fn add_ge(&mut self, raw_terms: &[(usize, BigInt)], rhs: BigInt) {
        let neg_terms: Vec<(usize, BigInt)> = raw_terms.iter().map(|(v, c)| (*v, -c)).collect();
        self.add_le(&neg_terms, -rhs);
    }

    /// Add integer linear equality `sum(coeff * var) == rhs` over external user variable IDs.
    pub fn add_eq(&mut self, raw_terms: &[(usize, BigInt)], mut rhs: BigInt) {
        if self.unsat {
            return;
        }
        let mut combined: BTreeMap<usize, BigInt> = BTreeMap::new();
        for (v, c) in raw_terms {
            if c.is_zero() {
                continue;
            }
            let col = self.intern_user_var(*v);
            let entry = combined.entry(col).or_insert_with(BigInt::zero);
            *entry = &*entry + c;
        }
        combined.retain(|_, c| !c.is_zero());

        if combined.is_empty() {
            if !rhs.is_zero() {
                self.unsat = true;
            }
            return;
        }

        // Exact Diophantine GCD check
        let g = gcd_coeffs(&combined);
        if !g.is_one() && !g.is_zero() {
            if !rhs.tmod(&g).is_zero() {
                self.unsat = true;
                return;
            }
            for c in combined.values_mut() {
                *c = c.tdiv(&g);
            }
            rhs = rhs.tdiv(&g);
        }

        if combined.len() == 1 {
            let (&v, c) = combined.iter().next().unwrap();
            if !rhs.tmod(c).is_zero() {
                self.unsat = true;
                return;
            }
            let val = rhs.tdiv(c);
            self.tighten_lower(v, val.clone());
            self.tighten_upper(v, val);
            return;
        }

        self.add_row_constraint(&combined, Some(rhs.clone()), Some(rhs));
    }

    fn add_row_constraint(
        &mut self,
        combined: &BTreeMap<usize, BigInt>,
        lb: Option<BigInt>,
        ub: Option<BigInt>,
    ) {
        // Express `sum(c * v)` in terms of current non-basic variables
        let mut row: BTreeMap<usize, BigRat> = BTreeMap::new();
        for (&v, c) in combined {
            let cr = BigRat::from_int(c.clone());
            if self.is_basic[v] {
                if let Some(brow) = self.basic_rows.get(&v) {
                    for (&nb, bc) in brow {
                        let prod = &cr * bc;
                        let entry = row.entry(nb).or_insert_with(BigRat::zero);
                        *entry = &*entry + &prod;
                    }
                }
            } else {
                let entry = row.entry(v).or_insert_with(BigRat::zero);
                *entry = &*entry + &cr;
            }
        }
        row.retain(|_, c| !c.is_zero());

        if row.is_empty() {
            if let Some(l) = &lb {
                if l.is_pos() {
                    self.unsat = true;
                }
            }
            if let Some(u) = &ub {
                if u.is_neg() {
                    self.unsat = true;
                }
            }
            return;
        }

        let mut val_s = BigRat::zero();
        for (&nb, coeff) in &row {
            val_s = &val_s + &(coeff * &self.vals[nb]);
        }

        let s = self.lower.len();
        self.lower.push(lb);
        self.upper.push(ub);
        self.is_basic.push(true);
        self.is_slack.push(true);
        self.vals.push(val_s);
        self.basic_rows.insert(s, row);
    }

    fn tighten_lower(&mut self, v: usize, bound: BigInt) {
        if self.unsat {
            return;
        }
        let updated = match &self.lower[v] {
            Some(cur) if bound <= *cur => false,
            _ => {
                self.lower[v] = Some(bound.clone());
                true
            }
        };
        if !updated {
            return;
        }
        if let Some(u) = &self.upper[v] {
            if bound > *u {
                self.unsat = true;
                return;
            }
        }
        if !self.is_basic[v] {
            let br = BigRat::from_int(bound);
            if self.vals[v] < br {
                self.update_nonbasic(v, br);
            }
        }
    }

    fn tighten_upper(&mut self, v: usize, bound: BigInt) {
        if self.unsat {
            return;
        }
        let updated = match &self.upper[v] {
            Some(cur) if bound >= *cur => false,
            _ => {
                self.upper[v] = Some(bound.clone());
                true
            }
        };
        if !updated {
            return;
        }
        if let Some(l) = &self.lower[v] {
            if bound < *l {
                self.unsat = true;
                return;
            }
        }
        if !self.is_basic[v] {
            let br = BigRat::from_int(bound);
            if self.vals[v] > br {
                self.update_nonbasic(v, br);
            }
        }
    }

    fn update_nonbasic(&mut self, nb: usize, new_val: BigRat) {
        let delta = &new_val - &self.vals[nb];
        if delta.is_zero() {
            return;
        }
        self.vals[nb] = new_val;
        for (&b, row) in &self.basic_rows {
            if let Some(c) = row.get(&nb) {
                self.vals[b] = &self.vals[b] + &(c * &delta);
            }
        }
    }

    fn pivot_and_update(&mut self, leaving: usize, entering: usize, target_val: BigRat) -> bool {
        const MAX_COEFF_BITS: u32 = 4096;
        let row_i = self
            .basic_rows
            .remove(&leaving)
            .expect("leaving var must be basic");
        let a_ij = row_i
            .get(&entering)
            .expect("entering var must appear in leaving row")
            .clone();
        let theta = (&target_val - &self.vals[leaving]).div(&a_ij);

        self.vals[leaving] = target_val;
        self.vals[entering] = &self.vals[entering] + &theta;
        let mut blowup = self.vals[entering].num.bit_len() > MAX_COEFF_BITS
            || self.vals[entering].den.bit_len() > MAX_COEFF_BITS;

        // Build new row for `entering`:
        // entering = (1 / a_ij) * leaving + sum_{k != entering} (-a_ik / a_ij) * x_k
        let inv_a = a_ij.recip();
        let mut new_row_j: BTreeMap<usize, BigRat> = BTreeMap::new();
        new_row_j.insert(leaving, inv_a.clone());
        for (k, a_ik) in row_i {
            if k != entering && !a_ik.is_zero() {
                let coeff = -(&a_ik * &inv_a);
                if !coeff.is_zero() {
                    if coeff.num.bit_len() > MAX_COEFF_BITS || coeff.den.bit_len() > MAX_COEFF_BITS
                    {
                        blowup = true;
                    }
                    new_row_j.insert(k, coeff);
                }
            }
        }

        // Substitute `entering` out of all other basic rows and update their values
        for (&b, row_b) in &mut self.basic_rows {
            if let Some(c) = row_b.remove(&entering) {
                if !c.is_zero() {
                    self.vals[b] = &self.vals[b] + &(&c * &theta);
                    if self.vals[b].num.bit_len() > MAX_COEFF_BITS
                        || self.vals[b].den.bit_len() > MAX_COEFF_BITS
                    {
                        blowup = true;
                    }
                    for (&k, nj_k) in &new_row_j {
                        let prod = &c * nj_k;
                        let entry = row_b.entry(k).or_insert_with(BigRat::zero);
                        *entry = &*entry + &prod;
                        if entry.is_zero() {
                            row_b.remove(&k);
                        } else if entry.num.bit_len() > MAX_COEFF_BITS
                            || entry.den.bit_len() > MAX_COEFF_BITS
                        {
                            blowup = true;
                        }
                    }
                }
            }
        }

        self.is_basic[leaving] = false;
        self.is_basic[entering] = true;
        self.basic_rows.insert(entering, new_row_j);
        !blowup
    }

    /// Run exact rational Simplex (Dutertre-de Moura with Bland's rule).
    pub fn check_lp(&mut self) -> LpResult {
        if self.unsat {
            return LpResult::Unsat;
        }
        const MAX_PIVOTS: usize = 50_000;
        for _ in 0..MAX_PIVOTS {
            // Bland's rule: pick smallest-index basic variable violating its bounds
            let mut violating: Option<(usize, bool, BigRat)> = None; // (var, too_low, target)
            for &b in self.basic_rows.keys() {
                if let Some(lb) = &self.lower[b] {
                    let lbr = BigRat::from_int(lb.clone());
                    if self.vals[b] < lbr {
                        violating = Some((b, true, lbr));
                        break;
                    }
                }
                if let Some(ub) = &self.upper[b] {
                    let ubr = BigRat::from_int(ub.clone());
                    if self.vals[b] > ubr {
                        violating = Some((b, false, ubr));
                        break;
                    }
                }
            }

            let Some((i, too_low, target)) = violating else {
                return LpResult::Sat;
            };

            // Bland's rule: pick smallest-index suitable non-basic variable
            let mut chosen: Option<usize> = None;
            if let Some(row) = self.basic_rows.get(&i) {
                for (&j, a_ij) in row {
                    if a_ij.is_zero() {
                        continue;
                    }
                    let can_inc = match &self.upper[j] {
                        None => true,
                        Some(u) => self.vals[j] < BigRat::from_int(u.clone()),
                    };
                    let can_dec = match &self.lower[j] {
                        None => true,
                        Some(l) => self.vals[j] > BigRat::from_int(l.clone()),
                    };
                    let ok = if too_low {
                        (a_ij.is_pos() && can_inc) || (a_ij.is_neg() && can_dec)
                    } else {
                        (a_ij.is_neg() && can_inc) || (a_ij.is_pos() && can_dec)
                    };
                    if ok {
                        chosen = Some(j);
                        break;
                    }
                }
            }

            match chosen {
                Some(j) => {
                    if !self.pivot_and_update(i, j, target) {
                        return LpResult::Limit;
                    }
                }
                None => {
                    // Zero-search independent Farkas row certificate check:
                    // verify from raw variable bounds alone that row `i` is truly infeasible
                    // before declaring UNSAT (fail-closed to `Limit` on any internal discrepancy).
                    if self.verify_unsat_row_certificate(i, too_low) {
                        self.unsat = true;
                        return LpResult::Unsat;
                    }
                    return LpResult::Limit;
                }
            }
        }
        LpResult::Limit
    }

    /// Independent, zero-search Farkas certificate check for a Simplex UNSAT tableau row.
    ///
    /// Given basic row `x_i = sum_j a_ij * x_j`:
    /// - If `too_low` (`x_i` needs to increase to `lb_i`): every `a_ij > 0` must have a finite
    ///   `ub_j` and every `a_ij < 0` must have a finite `lb_j`, and the exact rational maximum
    ///   `sum_{a_ij > 0} a_ij * ub_j + sum_{a_ij < 0} a_ij * lb_j` must be strictly `< lb_i`.
    /// - If `!too_low` (`x_i` needs to decrease to `ub_i`): every `a_ij > 0` must have a finite
    ///   `lb_j` and every `a_ij < 0` must have a finite `ub_j`, and the exact rational minimum
    ///   `sum_{a_ij > 0} a_ij * lb_j + sum_{a_ij < 0} a_ij * ub_j` must be strictly `> ub_i`.
    pub fn verify_unsat_row_certificate(&self, basic_var: usize, too_low: bool) -> bool {
        let Some(row) = self.basic_rows.get(&basic_var) else {
            return false;
        };
        if too_low {
            let Some(lb_i) = &self.lower[basic_var] else {
                return false;
            };
            let mut max_rhs = BigRat::zero();
            for (&j, a_ij) in row {
                if a_ij.is_zero() {
                    continue;
                }
                let bound = if a_ij.is_pos() {
                    self.upper.get(j).and_then(|b| b.as_ref())
                } else {
                    self.lower.get(j).and_then(|b| b.as_ref())
                };
                let Some(b) = bound else {
                    return false;
                };
                max_rhs = &max_rhs + &(a_ij * &BigRat::from_int(b.clone()));
            }
            max_rhs < BigRat::from_int(lb_i.clone())
        } else {
            let Some(ub_i) = &self.upper[basic_var] else {
                return false;
            };
            let mut min_rhs = BigRat::zero();
            for (&j, a_ij) in row {
                if a_ij.is_zero() {
                    continue;
                }
                let bound = if a_ij.is_pos() {
                    self.lower.get(j).and_then(|b| b.as_ref())
                } else {
                    self.upper.get(j).and_then(|b| b.as_ref())
                };
                let Some(b) = bound else {
                    return false;
                };
                min_rhs = &min_rhs + &(a_ij * &BigRat::from_int(b.clone()));
            }
            min_rhs > BigRat::from_int(ub_i.clone())
        }
    }

    /// Push any non-basic variable with a fractional coefficient in row `i` to one of its bounds
    /// so that a Gomory Mixed-Integer (GMI) cut can be legally derived from row `i`.
    fn push_nonbasics_to_bounds_for_row(&mut self, basic_var: usize) -> bool {
        let to_push: Vec<(usize, BigInt)> = {
            let Some(row) = self.basic_rows.get(&basic_var) else {
                return false;
            };
            let mut list = Vec::new();
            for (&j, a_ij) in row {
                if a_ij.is_int() {
                    continue;
                }
                let at_lb = self.lower[j]
                    .as_ref()
                    .is_some_and(|l| self.vals[j] == BigRat::from_int(l.clone()));
                let at_ub = self.upper[j]
                    .as_ref()
                    .is_some_and(|u| self.vals[j] == BigRat::from_int(u.clone()));
                if !at_lb && !at_ub {
                    if let Some(l) = &self.lower[j] {
                        list.push((j, l.clone()));
                    } else if let Some(u) = &self.upper[j] {
                        list.push((j, u.clone()));
                    } else {
                        return false; // truly unbounded free variable with fractional coeff
                    }
                }
            }
            list
        };
        if to_push.is_empty() {
            return true;
        }
        for (j, target) in to_push {
            self.update_nonbasic(j, BigRat::from_int(target));
        }
        false // caller should re-run check_lp()
    }

    /// Attempt to derive and add a sound Gomory Mixed-Integer (GMI) cut from a fractional basic row.
    /// Returns `Some(true)` if a cut was added (or UNSAT detected), `Some(false)` if a non-basic
    /// variable was pushed to a bound (re-solve LP), or `None` if no GMI cut could be formed.
    fn try_gmi_cut(&mut self) -> Option<bool> {
        // Find a fractional basic variable (prefer original variables first, then slacks)
        let mut frac_basics: Vec<usize> = self
            .basic_rows
            .keys()
            .copied()
            .filter(|&b| !self.vals[b].is_int())
            .collect();
        frac_basics.sort_by_key(|&b| (self.is_slack[b], b));

        for b in frac_basics {
            let row = self.basic_rows.get(&b)?.clone();
            // Check whether every non-integer-coeff non-basic var is at a bound
            let mut need_push = false;
            let mut has_free_frac = false;
            for (&j, a_ij) in &row {
                if a_ij.is_int() {
                    continue;
                }
                let at_lb = self.lower[j]
                    .as_ref()
                    .is_some_and(|l| self.vals[j] == BigRat::from_int(l.clone()));
                let at_ub = self.upper[j]
                    .as_ref()
                    .is_some_and(|u| self.vals[j] == BigRat::from_int(u.clone()));
                if !at_lb && !at_ub {
                    if self.lower[j].is_none() && self.upper[j].is_none() {
                        has_free_frac = true;
                        break;
                    } else {
                        need_push = true;
                    }
                }
            }
            if has_free_frac {
                continue;
            }
            if need_push {
                self.push_nonbasics_to_bounds_for_row(b);
                return Some(false);
            }

            // Build the exact GMI cut:
            // f0 = frac(vals[b]) in (0, 1)
            let f0 = self.vals[b].frac();
            if f0.is_zero() {
                continue;
            }
            let one_minus_f0 = &BigRat::one() - &f0;

            // Each term: (nb_var, is_lower_bound, alpha_j > 0)
            // representing alpha_j * (x_j - l_j) [if lower] or alpha_j * (u_j - x_j) [if upper]
            let mut cut_terms: Vec<(usize, bool, BigRat)> = Vec::new();
            for (&j, a_ij) in &row {
                if a_ij.is_int() {
                    continue;
                }
                let at_lb = self.lower[j]
                    .as_ref()
                    .is_some_and(|l| self.vals[j] == BigRat::from_int(l.clone()));
                let at_ub = self.upper[j]
                    .as_ref()
                    .is_some_and(|u| self.vals[j] == BigRat::from_int(u.clone()));
                if at_lb && at_ub {
                    // Fixed variable: y_j == 0 identically, contributes 0!
                    continue;
                }
                let (is_lb, c_j) = if at_lb {
                    (true, a_ij.clone())
                } else {
                    (false, -a_ij)
                };
                let g_j = c_j.frac();
                if g_j.is_zero() {
                    continue;
                }
                let alpha_j = if g_j <= one_minus_f0 {
                    g_j.div(&one_minus_f0)
                } else {
                    (&BigRat::one() - &g_j).div(&f0)
                };
                cut_terms.push((j, is_lb, alpha_j));
            }

            if cut_terms.is_empty() {
                // 0 >= 1 -> IMMEDIATE UNSAT!
                self.unsat = true;
                return Some(true);
            }

            // Clear denominators with exact LCM (skip if denominator grows too large to avoid BigInt blowup)
            let mut denom_lcm = BigInt::one();
            let mut too_large = false;
            for (_, _, alpha) in &cut_terms {
                denom_lcm = denom_lcm.lcm(&alpha.den);
                if denom_lcm.bit_len() > 64 {
                    too_large = true;
                    break;
                }
            }
            if too_large {
                continue;
            }

            // Build integer `sum(coeff_j * x_j) <= rhs`
            // From: sum_{lb} c_j*(x_j - l_j) + sum_{ub} c_j*(u_j - x_j) >= D
            // <=> sum_{lb} (-c_j)*x_j + sum_{ub} c_j*x_j <= -D - sum_{lb} c_j*l_j + sum_{ub} c_j*u_j
            let mut rhs = -&denom_lcm;
            let mut int_terms: Vec<(usize, BigInt)> = Vec::with_capacity(cut_terms.len());
            for (j, is_lb, alpha) in cut_terms {
                let scale = denom_lcm.tdiv(&alpha.den);
                let cj = &alpha.num * &scale;
                if is_lb {
                    let lj = self.lower[j].as_ref().unwrap();
                    rhs = &rhs - &(&cj * lj);
                    int_terms.push((j, -cj));
                } else {
                    let uj = self.upper[j].as_ref().unwrap();
                    rhs = &rhs + &(&cj * uj);
                    int_terms.push((j, cj));
                }
            }

            self.add_le_internal(&int_terms, rhs);
            return Some(true);
        }
        None
    }

    /// Solve the integer linear system via Simplex + GMI cuts + Branch-and-Bound.
    pub fn solve_int(&mut self) -> LiaResult {
        let mut nodes_left = 256usize;
        self.solve_int_rec(&mut nodes_left, 0)
    }

    fn solve_int_rec(&mut self, nodes_left: &mut usize, depth: usize) -> LiaResult {
        if self.unsat {
            return LiaResult::Unsat;
        }
        if *nodes_left == 0 || depth > 40 {
            return LiaResult::Unknown;
        }
        *nodes_left -= 1;

        // Round of LP + GMI cuts
        const MAX_GMI_ROUNDS: usize = 8;
        for _ in 0..MAX_GMI_ROUNDS {
            match self.check_lp() {
                LpResult::Unsat => return LiaResult::Unsat,
                LpResult::Limit => return LiaResult::Unknown,
                LpResult::Sat => {}
            }
            if let Some(frac_var) = self.first_fractional_orig_var() {
                let _ = frac_var;
                match self.try_gmi_cut() {
                    Some(true) => {
                        if self.unsat {
                            return LiaResult::Unsat;
                        }
                        continue;
                    }
                    Some(false) => {
                        // Non-basic pushed to bound, re-check LP
                        continue;
                    }
                    None => break,
                }
            } else {
                // All original variables are integers!
                let model = self
                    .user_to_internal
                    .iter()
                    .map(|&col| self.vals[col].num.clone())
                    .collect();
                return LiaResult::Sat(model);
            }
        }

        match self.check_lp() {
            LpResult::Unsat => return LiaResult::Unsat,
            LpResult::Limit => return LiaResult::Unknown,
            LpResult::Sat => {}
        }

        let Some(branch_var) = self.first_fractional_orig_var() else {
            let model = self
                .user_to_internal
                .iter()
                .map(|&col| self.vals[col].num.clone())
                .collect();
            return LiaResult::Sat(model);
        };

        // Branch-and-Bound on `branch_var`: either `<= floor(v)` or `>= ceil(v)`
        let fl = self.vals[branch_var].floor();
        let cl = self.vals[branch_var].ceil();

        let mut left = self.clone();
        left.tighten_upper(branch_var, fl);
        match left.solve_int_rec(nodes_left, depth + 1) {
            LiaResult::Sat(m) => return LiaResult::Sat(m),
            LiaResult::Unknown => return LiaResult::Unknown,
            LiaResult::Unsat => {}
        }

        let mut right = self.clone();
        right.tighten_lower(branch_var, cl);
        right.solve_int_rec(nodes_left, depth + 1)
    }

    fn first_fractional_orig_var(&self) -> Option<usize> {
        self.user_to_internal
            .iter()
            .copied()
            .find(|&col| !self.vals[col].is_int())
    }

    /// Soundly check whether `sum(terms) <= rhs` is implied by the current linear constraints
    /// using fast LP relaxation (no branching, fast!).
    pub fn lp_implies_le(&self, terms: &[(usize, BigInt)], rhs: BigInt) -> bool {
        if self.unsat {
            return true;
        }
        let mut probe = self.clone();
        // Negation of `sum <= rhs` over Z is `sum >= rhs + 1`
        probe.add_ge(terms, &rhs + &BigInt::one());
        probe.check_lp() == LpResult::Unsat
    }
}

fn gcd_coeffs(map: &BTreeMap<usize, BigInt>) -> BigInt {
    let mut g = BigInt::zero();
    for c in map.values() {
        g = g.gcd(c);
        if g.is_one() {
            return g;
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gmi_cut_solves_divisibility_and_endian_packing_in_one_shot() {
        // Prove: 256 * (q - b0) = b1 - r, 0 <= b1 <= 255, 0 <= r <= 255, r >= b1 + 1 is UNSAT!
        // vars: 0=q, 1=b0, 2=b1, 3=r
        let mut s = LiaSolver::new(4);
        s.add_ge(&[(2, BigInt::one())], BigInt::zero());
        s.add_le(&[(2, BigInt::one())], BigInt::from_i64(255));
        s.add_ge(&[(3, BigInt::one())], BigInt::zero());
        s.add_le(&[(3, BigInt::one())], BigInt::from_i64(255));
        // 256*q - 256*b0 - b1 + r == 0
        s.add_eq(
            &[
                (0, BigInt::from_i64(256)),
                (1, BigInt::from_i64(-256)),
                (2, BigInt::from_i64(-1)),
                (3, BigInt::one()),
            ],
            BigInt::zero(),
        );
        // Negated goal: r - b1 >= 1
        s.add_ge(&[(3, BigInt::one()), (2, BigInt::from_i64(-1))], BigInt::one());
        assert_eq!(s.solve_int(), LiaResult::Unsat);
    }

    #[test]
    fn gmi_cut_solves_leap_year_divisibility() {
        // y = 400*q1, y = 4*q2 + r2, 1 <= r2 <= 3 => UNSAT!
        // vars: 0=y, 1=q1, 2=q2, 3=r2
        let mut s = LiaSolver::new(4);
        s.add_ge(&[(0, BigInt::one())], BigInt::one());
        s.add_le(&[(0, BigInt::one())], BigInt::from_i64(9999));
        s.add_eq(&[(0, BigInt::one()), (1, BigInt::from_i64(-400))], BigInt::zero());
        s.add_eq(
            &[
                (0, BigInt::one()),
                (2, BigInt::from_i64(-4)),
                (3, BigInt::from_i64(-1)),
            ],
            BigInt::zero(),
        );
        s.add_ge(&[(3, BigInt::one())], BigInt::one());
        s.add_le(&[(3, BigInt::one())], BigInt::from_i64(3));
        assert_eq!(s.solve_int(), LiaResult::Unsat);
    }

    #[test]
    fn lia_finds_counterexample_when_sat() {
        // x < 10, x - 1 <= x (always true) -> SAT with integer model
        let mut s = LiaSolver::new(1);
        s.add_le(&[(0, BigInt::one())], BigInt::from_i64(9));
        match s.solve_int() {
            LiaResult::Sat(m) => assert!(m[0] <= BigInt::from_i64(9)),
            other => panic!("expected Sat, got {other:?}"),
        }
    }

    #[test]
    fn dynamic_vars_do_not_collide_with_existing_slacks() {
        // Allocate 3 user vars (0, 1, 2), then add multi-var constraints creating slacks
        // at internal columns 3 and 4. Dynamically adding user vars 3 and 4 MUST NOT alias
        // those slack variables!
        let mut s = LiaSolver::new(3);
        // x0 + x1 == 10 (creates slack)
        s.add_eq(&[(0, BigInt::one()), (1, BigInt::one())], BigInt::from_i64(10));
        // x1 + x2 <= 5 (creates slack)
        s.add_le(&[(1, BigInt::one()), (2, BigInt::one())], BigInt::from_i64(5));

        // Now add dynamic user vars 3 and 4 with values that contradict 10 and <= 5
        s.ensure_var(4);
        s.add_eq(&[(3, BigInt::one())], BigInt::from_i64(100));
        s.add_eq(&[(4, BigInt::one())], BigInt::from_i64(200));

        // lp_implies_le must not falsely claim var 3 <= 10 or var 4 <= 5
        assert!(!s.lp_implies_le(&[(3, BigInt::one())], BigInt::from_i64(10)));
        assert!(!s.lp_implies_le(&[(4, BigInt::one())], BigInt::from_i64(5)));

        match s.solve_int() {
            LiaResult::Sat(m) => {
                assert_eq!(m.len(), 5);
                assert_eq!(&m[0] + &m[1], BigInt::from_i64(10));
                assert!(&m[1] + &m[2] <= BigInt::from_i64(5));
                assert_eq!(m[3], BigInt::from_i64(100));
                assert_eq!(m[4], BigInt::from_i64(200));
            }
            other => panic!("expected Sat, got {other:?}"),
        }
    }

    #[test]
    fn gmi_cut_preserves_sat_integer_solutions() {
        // 2*x + 2*y == 6, x >= 0, y >= 0, 3*x + y >= 5 -> SAT (e.g., x=2, y=1)
        let mut s = LiaSolver::new(2);
        s.add_ge(&[(0, BigInt::one())], BigInt::zero());
        s.add_ge(&[(1, BigInt::one())], BigInt::zero());
        s.add_eq(
            &[(0, BigInt::from_i64(2)), (1, BigInt::from_i64(2))],
            BigInt::from_i64(6),
        );
        s.add_ge(
            &[(0, BigInt::from_i64(3)), (1, BigInt::one())],
            BigInt::from_i64(5),
        );
        match s.solve_int() {
            LiaResult::Sat(m) => {
                assert!(m[0] >= BigInt::zero() && m[1] >= BigInt::zero());
                assert_eq!(&m[0] + &m[1], BigInt::from_i64(3));
                assert!(&(&BigInt::from_i64(3) * &m[0]) + &m[1] >= BigInt::from_i64(5));
            }
            other => panic!("expected Sat, got {other:?}"),
        }
    }

    #[test]
    fn unsat_row_certificate_accepts_infeasible_and_rejects_feasible() {
        // Infeasible LP: x <= 5, y <= 3, x + y >= 10 -> stored as slack s = -x - y <= -10 (too_low = false)
        let mut s = LiaSolver::new(2);
        s.add_le(&[(0, BigInt::one())], BigInt::from_i64(5));
        s.add_le(&[(1, BigInt::one())], BigInt::from_i64(3));
        s.add_ge(&[(0, BigInt::one()), (1, BigInt::one())], BigInt::from_i64(10));
        assert_eq!(s.check_lp(), LpResult::Unsat);
        let slack = *s.basic_rows.keys().next().expect("slack row exists");
        assert!(
            s.verify_unsat_row_certificate(slack, false),
            "valid Farkas UNSAT row must pass certificate verification"
        );
        assert!(
            !s.verify_unsat_row_certificate(slack, true),
            "wrong direction must fail certificate verification"
        );

        // Feasible LP: x <= 5, y <= 5, x + y >= 10 -> min(-x - y) = -10 is NOT > -10 -> MUST reject!
        let mut sat = LiaSolver::new(2);
        sat.add_le(&[(0, BigInt::one())], BigInt::from_i64(5));
        sat.add_le(&[(1, BigInt::one())], BigInt::from_i64(5));
        sat.add_ge(&[(0, BigInt::one()), (1, BigInt::one())], BigInt::from_i64(10));
        let sat_slack = *sat.basic_rows.keys().next().expect("slack row exists");
        assert!(
            !sat.verify_unsat_row_certificate(sat_slack, false),
            "feasible row MUST be rejected by independent UNSAT certificate checker"
        );
        assert_eq!(sat.check_lp(), LpResult::Sat);
    }
}
