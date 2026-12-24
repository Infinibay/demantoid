use super::*;

pub(super) enum FlatCheck {
    Unsat,
    Sat(HashMap<String, BigInt>),
    Unknown(String),
}

#[derive(Debug, Clone)]
pub(super) struct UfApp {
    pub(super) func: String,
    pub(super) args: Vec<LinExpr>,
    pub(super) res: usize,
}

pub(super) struct TheoryBuilder {
    pub(super) var_ids: HashMap<String, usize>,
    pub(super) var_names: Vec<String>,
    pub(super) div_mod_map: HashMap<(LinExpr, LinExpr), (usize, usize)>,
    pub(super) div_mod_terms: Vec<DivModTerm>,
    pub(super) mul_map: HashMap<(LinExpr, LinExpr), usize>,
    pub(super) mul_terms: Vec<MulTerm>,
    pub(super) bit_map: HashMap<(BitOp, LinExpr, LinExpr), usize>,
    pub(super) bit_terms: Vec<BitwiseTerm>,
    pub(super) call_map: HashMap<(String, Vec<LinExpr>), usize>,
    pub(super) uf_apps: Vec<UfApp>,
    pub(super) tag_ids: HashMap<String, i64>,
}

impl TheoryBuilder {
    fn new() -> Self {
        Self {
            var_ids: HashMap::new(),
            var_names: Vec::new(),
            div_mod_map: HashMap::new(),
            div_mod_terms: Vec::new(),
            mul_map: HashMap::new(),
            mul_terms: Vec::new(),
            bit_map: HashMap::new(),
            bit_terms: Vec::new(),
            call_map: HashMap::new(),
            uf_apps: Vec::new(),
            tag_ids: HashMap::new(),
        }
    }

    fn tag_id(&mut self, tag: &str) -> BigInt {
        if let Some(&id) = self.tag_ids.get(tag) {
            return BigInt::from_i64(id);
        }
        let next_id = (self.tag_ids.len() as i64) + 1;
        self.tag_ids.insert(tag.to_string(), next_id);
        BigInt::from_i64(next_id)
    }

    fn intern_uf(&mut self, func: String, args: Vec<LinExpr>) -> LinExpr {
        let key = (func.clone(), args.clone());
        if let Some(&cid) = self.call_map.get(&key) {
            return LinExpr::from_var(cid);
        }
        let cid = self.fresh_aux("uf");
        self.call_map.insert(key, cid);
        self.uf_apps.push(UfApp {
            func,
            args,
            res: cid,
        });
        LinExpr::from_var(cid)
    }

    fn intern_var(&mut self, name: String) -> usize {
        if let Some(&id) = self.var_ids.get(&name) {
            return id;
        }
        let id = self.var_names.len();
        self.var_names.push(name.clone());
        self.var_ids.insert(name, id);
        id
    }

    fn fresh_aux(&mut self, prefix: &str) -> usize {
        let id = self.var_names.len();
        let name = format!("__aux_{prefix}_{id}");
        self.var_names.push(name.clone());
        self.var_ids.insert(name, id);
        id
    }

    pub(super) fn intern_div_mod(&mut self, num: LinExpr, den: LinExpr) -> (usize, usize) {
        let key = (num.clone(), den.clone());
        if let Some(&pair) = self.div_mod_map.get(&key) {
            return pair;
        }
        let q = self.fresh_aux("q");
        let r = self.fresh_aux("r");
        self.div_mod_map.insert(key, (q, r));
        self.div_mod_terms.push(DivModTerm { q, r, num, den });
        (q, r)
    }

    fn lower_lin(&mut self, expr: &VirExpr) -> LinExpr {
        match expr {
            VirExpr::Int(n) => LinExpr::from_const(n.clone()),
            VirExpr::Bool(b) => LinExpr::from_const(BigInt::from_i64(if *b { 1 } else { 0 })),
            VirExpr::Var(v) => {
                let id = self.intern_var(v.clone());
                LinExpr::from_var(id)
            }
            VirExpr::Field { base, field } => match base.as_ref() {
                VirExpr::Select { array, index } => {
                    let li = self.lower_lin(index);
                    self.intern_uf(format!("__select_field:{array}.{field}"), vec![li])
                }
                VirExpr::CtorArg { expr, tag, index } => {
                    let le = self.lower_lin(expr);
                    self.intern_uf(format!("__ctor_arg_field:{tag}:{index}.{field}"), vec![le])
                }
                _ => {
                    let key = format!("{base}.{field}");
                    let id = self.intern_var(key);
                    LinExpr::from_var(id)
                }
            },
            VirExpr::Select { array, index } => {
                let li = self.lower_lin(index);
                self.intern_uf(format!("__select:{array}"), vec![li])
            }
            VirExpr::CtorArg { expr, tag, index } => {
                let le = self.lower_lin(expr);
                self.intern_uf(format!("__ctor_arg:{tag}:{index}"), vec![le])
            }
            VirExpr::CountBool { array, len, target } => {
                let ll = self.lower_lin(len);
                self.intern_uf(format!("__count_bool:{array}:{target}"), vec![ll])
            }
            VirExpr::SeqSum { array, len, field } => {
                let ll = self.lower_lin(len);
                self.intern_uf(format!("__seq_sum:{array}:{field:?}"), vec![ll])
            }
            VirExpr::Opaque(tag) => {
                let id = self.intern_var(format!("<opaque:{tag}>"));
                LinExpr::from_var(id)
            }
            VirExpr::Neg(a) => self.lower_lin(a).neg(),
            VirExpr::Add(a, b) => {
                let la = self.lower_lin(a);
                let lb = self.lower_lin(b);
                la.add(&lb)
            }
            VirExpr::Sub(a, b) => {
                let la = self.lower_lin(a);
                let lb = self.lower_lin(b);
                la.sub(&lb)
            }
            VirExpr::Mul(a, b) => {
                let la = self.lower_lin(a);
                let lb = self.lower_lin(b);
                if let Some(c) = la.as_const() {
                    return lb.scale(c);
                }
                if let Some(c) = lb.as_const() {
                    return la.scale(c);
                }
                let key = if la <= lb {
                    (la.clone(), lb.clone())
                } else {
                    (lb.clone(), la.clone())
                };
                if let Some(&pid) = self.mul_map.get(&key) {
                    return LinExpr::from_var(pid);
                }
                let pid = self.fresh_aux("mul");
                self.mul_map.insert(key, pid);
                self.mul_terms.push(MulTerm {
                    prod: pid,
                    lhs: la,
                    rhs: lb,
                });
                LinExpr::from_var(pid)
            }
            VirExpr::TDiv(a, b) => {
                let la = self.lower_lin(a);
                let lb = self.lower_lin(b);
                if let (Some(na), Some(nb)) = (la.as_const(), lb.as_const()) {
                    if !nb.is_zero() {
                        return LinExpr::from_const(na.tdiv(nb));
                    }
                }
                if let Some(nb) = lb.as_const() {
                    if nb.is_one() {
                        return la;
                    }
                    if *nb == BigInt::from_i64(-1) {
                        return la.neg();
                    }
                    if nb.is_neg() {
                        let (q, _) = self.intern_div_mod(la, LinExpr::from_const(-nb));
                        return LinExpr::from_var(q).neg();
                    }
                }
                let (q, _) = self.intern_div_mod(la, lb);
                LinExpr::from_var(q)
            }
            VirExpr::TMod(a, b) => {
                let la = self.lower_lin(a);
                let lb = self.lower_lin(b);
                if let (Some(na), Some(nb)) = (la.as_const(), lb.as_const()) {
                    if !nb.is_zero() {
                        return LinExpr::from_const(na.tmod(nb));
                    }
                }
                if let Some(nb) = lb.as_const() {
                    if nb.is_one() || *nb == BigInt::from_i64(-1) {
                        return LinExpr::zero();
                    }
                    if nb.is_neg() {
                        let (_, r) = self.intern_div_mod(la, LinExpr::from_const(-nb));
                        return LinExpr::from_var(r);
                    }
                }
                let (_, r) = self.intern_div_mod(la, lb);
                LinExpr::from_var(r)
            }
            VirExpr::BitAnd(a, b) => self.intern_bitwise(BitOp::And, a, b),
            VirExpr::BitOr(a, b) => self.intern_bitwise(BitOp::Or, a, b),
            VirExpr::BitXor(a, b) => self.intern_bitwise(BitOp::Xor, a, b),
            VirExpr::Shl(a, b) => self.intern_bitwise(BitOp::Shl, a, b),
            VirExpr::Shr(a, b) => self.intern_bitwise(BitOp::Shr, a, b),
            VirExpr::FnCall { name, args } => {
                let largs: Vec<LinExpr> = args.iter().map(|a| self.lower_lin(a)).collect();
                self.intern_uf(format!("__fn:{name}"), largs)
            }
            other => {
                let id = self.intern_var(format!("<term:{other}>"));
                LinExpr::from_var(id)
            }
        }
    }

    fn intern_bitwise(&mut self, op: BitOp, a: &VirExpr, b: &VirExpr) -> LinExpr {
        let la = self.lower_lin(a);
        let lb = self.lower_lin(b);
        if let (Some(x), Some(y)) = (la.as_const(), lb.as_const()) {
            match op {
                BitOp::And => {
                    if let Some(r) = x.bit_and_nonneg(y) {
                        return LinExpr::from_const(r);
                    }
                }
                BitOp::Or => {
                    if let Some(r) = x.bit_or_nonneg(y) {
                        return LinExpr::from_const(r);
                    }
                }
                BitOp::Xor => {
                    if let Some(r) = x.bit_xor_nonneg(y) {
                        return LinExpr::from_const(r);
                    }
                }
                BitOp::Shl => {
                    if !x.is_neg() {
                        if let Some(k) = y.to_u64() {
                            if k == 0 {
                                return LinExpr::from_const(x.clone());
                            } else if k < 64 {
                                let shifted = x * &BigInt::pow2(k as u32);
                                if shifted <= i64_max() {
                                    return LinExpr::from_const(shifted);
                                }
                            }
                        }
                    }
                }
                BitOp::Shr => {
                    if !x.is_neg() {
                        if let Some(k) = y.to_u64() {
                            if k < 64 {
                                return LinExpr::from_const(x.tdiv(&BigInt::pow2(k as u32)));
                            }
                        }
                    }
                }
            }
        }
        let key = match op {
            BitOp::And | BitOp::Or | BitOp::Xor => {
                if la <= lb {
                    (op, la.clone(), lb.clone())
                } else {
                    (op, lb.clone(), la.clone())
                }
            }
            BitOp::Shl | BitOp::Shr => (op, la.clone(), lb.clone()),
        };
        if let Some(&rid) = self.bit_map.get(&key) {
            return LinExpr::from_var(rid);
        }
        let rid = self.fresh_aux("bit");
        self.bit_map.insert(key, rid);
        self.bit_terms.push(BitwiseTerm {
            res: rid,
            op,
            lhs: la,
            rhs: lb,
        });
        LinExpr::from_var(rid)
    }
}

pub(super) fn check_flat_conjunction(atoms: &[&VirExpr], lp_only_prune: bool) -> FlatCheck {
    let mut tb = TheoryBuilder::new();
    let mut eqs: Vec<LinExpr> = Vec::new();
    let mut les: Vec<LinExpr> = Vec::new(); // expr <= 0
    let mut diseqs: Vec<LinExpr> = Vec::new(); // expr != 0

    for &atom in atoms {
        match atom {
            VirExpr::Eq(a, b) => {
                let diff = tb.lower_lin(a).sub(&tb.lower_lin(b));
                eqs.push(diff);
            }
            VirExpr::Ne(a, b) => {
                let diff = tb.lower_lin(a).sub(&tb.lower_lin(b));
                if let Some(c) = diff.as_const() {
                    if c.is_zero() {
                        return FlatCheck::Unsat;
                    }
                } else {
                    diseqs.push(diff);
                }
            }
            VirExpr::Le(a, b) => {
                let diff = tb.lower_lin(a).sub(&tb.lower_lin(b));
                les.push(diff);
            }
            VirExpr::Lt(a, b) => {
                // a < b <=> a - b + 1 <= 0
                let diff = tb
                    .lower_lin(a)
                    .sub(&tb.lower_lin(b))
                    .add(&LinExpr::from_const(BigInt::one()));
                les.push(diff);
            }
            VirExpr::Ge(a, b) => {
                // a >= b <=> b - a <= 0
                let diff = tb.lower_lin(b).sub(&tb.lower_lin(a));
                les.push(diff);
            }
            VirExpr::Gt(a, b) => {
                // a > b <=> b - a + 1 <= 0
                let diff = tb
                    .lower_lin(b)
                    .sub(&tb.lower_lin(a))
                    .add(&LinExpr::from_const(BigInt::one()));
                les.push(diff);
            }
            VirExpr::IsVariant { expr, tag } => {
                let le = tb.lower_lin(expr);
                let tv = tb.intern_uf("__adt_tag".to_string(), vec![le]);
                let tid = tb.tag_id(tag);
                eqs.push(tv.sub(&LinExpr::from_const(tid)));
            }
            VirExpr::Not(inner) => match inner.as_ref() {
                VirExpr::IsVariant { expr, tag } => {
                    let le = tb.lower_lin(expr);
                    let tv = tb.intern_uf("__adt_tag".to_string(), vec![le]);
                    let tid = tb.tag_id(tag);
                    let diff = tv.sub(&LinExpr::from_const(tid));
                    if let Some(c) = diff.as_const() {
                        if c.is_zero() {
                            return FlatCheck::Unsat;
                        }
                    } else {
                        diseqs.push(diff);
                    }
                }
                VirExpr::Select { .. }
                | VirExpr::Field { .. }
                | VirExpr::FnCall { .. }
                | VirExpr::CtorArg { .. }
                | VirExpr::Opaque(_)
                | VirExpr::Var(_) => {
                    let lv = tb.lower_lin(inner);
                    eqs.push(lv);
                }
                _ => {}
            },
            VirExpr::Select { .. }
            | VirExpr::Field { .. }
            | VirExpr::FnCall { .. }
            | VirExpr::CtorArg { .. }
            | VirExpr::Opaque(_)
            | VirExpr::Var(_) => {
                let lv = tb.lower_lin(atom);
                eqs.push(lv.sub(&LinExpr::from_const(BigInt::one())));
            }
            VirExpr::ForallRange { .. } => {}
            _ => {}
        }
    }

    let mut lia = LiaSolver::new(tb.var_names.len());
    for e in &eqs {
        lia.add_eq(&e.to_terms_vec(), -&e.constant);
    }
    for e in &les {
        lia.add_le(&e.to_terms_vec(), -&e.constant);
    }
    if lia.is_unsat() || lia.check_lp() == LpResult::Unsat {
        return FlatCheck::Unsat;
    }

    // Add bitwise, div/mod, and nonlinear multiplication axioms!
    let mut unknown_sign_divs: Vec<(LinExpr, usize, usize, BigInt)> = Vec::new();
    let mut all_eqs = eqs.clone();
    let mut all_les = les.clone();
    // Tighten integer disequalities `d != 0` when LP already proves `d >= 0` (=> `d >= 1`)
    // or `d <= 0` (=> `d <= -1`), unlocking division/bitwise axioms before lazy splitting!
    let mut tightened = false;
    for d in &diseqs {
        if lin_implies_ge(&lia, d, &BigInt::zero()) {
            add_lin_ge_rec(&mut lia, d, &LinExpr::from_const(BigInt::one()), &mut all_les);
            tightened = true;
        } else if lin_implies_le(&lia, d, &BigInt::zero()) {
            add_lin_le_rec(
                &mut lia,
                d,
                &LinExpr::from_const(BigInt::from_i64(-1)),
                &mut all_les,
            );
            tightened = true;
        }
    }
    if tightened && (lia.is_unsat() || lia.check_lp() == LpResult::Unsat) {
        return FlatCheck::Unsat;
    }
    apply_theory_axioms(
        &mut tb,
        &mut lia,
        &mut unknown_sign_divs,
        &mut all_eqs,
        &mut all_les,
    );

    if lia.is_unsat() || lia.check_lp() == LpResult::Unsat {
        return FlatCheck::Unsat;
    }

    // Second pass of axioms (now that first-pass bounds may have tightened!)
    if !tb.mul_terms.is_empty() || !tb.div_mod_terms.is_empty() || !tb.bit_terms.is_empty() {
        let mut dummy = Vec::new();
        apply_theory_axioms(
            &mut tb,
            &mut lia,
            &mut dummy,
            &mut all_eqs,
            &mut all_les,
        );
        if lia.is_unsat() || lia.check_lp() == LpResult::Unsat {
            return FlatCheck::Unsat;
        }
    }

    // Eager EUF / Array-Select congruence propagation for LP-implied equal arguments
    apply_eager_congruence(&tb.uf_apps, &mut lia, &mut all_eqs);
    if lia.is_unsat() || lia.check_lp() == LpResult::Unsat {
        return FlatCheck::Unsat;
    }

    // Exact algebraic equality elimination + modular interval tightening!
    // Derives sound implied integer equalities/inequalities (e.g. divisibility congruence & byte packing).
    apply_modular_and_elim_tightening(&mut lia, &all_eqs, &all_les);
    if lia.is_unsat() || lia.check_lp() == LpResult::Unsat {
        return FlatCheck::Unsat;
    }

    if lp_only_prune {
        // Fast LP-only pruning check: didn't prove UNSAT yet
        return FlatCheck::Unknown("lp-sat".to_string());
    }

    // Full LIA solve with lazy splitting on unknown-sign tdiv/tmod, disequalities, and EUF congruence
    let mut split_budget = 64usize;
    match solve_lia_with_lazy_splits(
        &mut lia,
        &diseqs,
        &unknown_sign_divs,
        &tb.uf_apps,
        &all_eqs,
        &all_les,
        &mut split_budget,
    ) {
        LiaResult::Unsat => FlatCheck::Unsat,
        LiaResult::Sat(model) => {
            let mut map = HashMap::new();
            for (i, name) in tb.var_names.iter().enumerate() {
                if let Some(val) = model.get(i) {
                    map.insert(name.clone(), val.clone());
                }
            }
            FlatCheck::Sat(map)
        }
        LiaResult::Unknown => FlatCheck::Unknown(
            "native integer arithmetic solver exceeded search budget on this branch".to_string(),
        ),
    }
}

pub(super) fn lin_implies_ge(lia: &LiaSolver, expr: &LinExpr, bound: &BigInt) -> bool {
    // expr >= bound  <=>  -expr <= -bound
    let neg = expr.neg();
    // -expr <= -bound  <=>  sum(-c_i * x_i) <= -bound + expr.constant
    lia.lp_implies_le(&neg.to_terms_vec(), &expr.constant - bound)
}

pub(super) fn lin_implies_le(lia: &LiaSolver, expr: &LinExpr, bound: &BigInt) -> bool {
    // expr <= bound  <=>  sum(c_i * x_i) <= bound - expr.constant
    lia.lp_implies_le(&expr.to_terms_vec(), bound - &expr.constant)
}

pub(super) fn lin_bounds(lia: &LiaSolver, expr: &LinExpr) -> (Option<BigInt>, Option<BigInt>) {
    if let Some(c) = expr.as_const() {
        return (Some(c.clone()), Some(c.clone()));
    }
    let mut lo = Some(expr.constant.clone());
    let mut hi = Some(expr.constant.clone());
    for (&v, c) in &expr.terms {
        let (vl, vh) = lia.var_bounds(v);
        if c.is_pos() {
            lo = match (lo, vl) {
                (Some(a), Some(b)) => Some(&a + &(c * &b)),
                _ => None,
            };
            hi = match (hi, vh) {
                (Some(a), Some(b)) => Some(&a + &(c * &b)),
                _ => None,
            };
        } else {
            lo = match (lo, vh) {
                (Some(a), Some(b)) => Some(&a + &(c * &b)),
                _ => None,
            };
            hi = match (hi, vl) {
                (Some(a), Some(b)) => Some(&a + &(c * &b)),
                _ => None,
            };
        }
    }
    (lo, hi)
}

pub(super) fn add_lin_le(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr) {
    let diff = lhs.sub(rhs);
    lia.add_le(&diff.to_terms_vec(), -&diff.constant);
}

pub(super) fn add_lin_ge(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr) {
    add_lin_le(lia, rhs, lhs);
}

pub(super) fn add_lin_le_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_les: &mut Vec<LinExpr>) {
    let diff = lhs.sub(rhs);
    lia.add_le(&diff.to_terms_vec(), -&diff.constant);
    out_les.push(diff);
}

pub(super) fn add_lin_ge_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_les: &mut Vec<LinExpr>) {
    add_lin_le_rec(lia, rhs, lhs, out_les);
}

pub(super) fn add_lin_eq_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_eqs: &mut Vec<LinExpr>) {
    let diff = lhs.sub(rhs);
    lia.add_eq(&diff.to_terms_vec(), -&diff.constant);
    out_eqs.push(diff);
}

