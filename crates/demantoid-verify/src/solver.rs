use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::bigint::BigInt;
use crate::simplex::{LiaResult, LiaSolver, LpResult};
use crate::vir::{i64_max, VirExpr, VirFnSummary, VirModule, VirObligation, VirType};

#[derive(Debug, Clone)]
pub enum ProofResult {
    Proved {
        branches: usize,
    },
    Failed {
        reason: String,
        counterexample: Option<Vec<(String, String)>>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct LinExpr {
    constant: BigInt,
    terms: BTreeMap<usize, BigInt>,
}

impl LinExpr {
    fn zero() -> Self {
        Self {
            constant: BigInt::zero(),
            terms: BTreeMap::new(),
        }
    }

    fn from_const(c: BigInt) -> Self {
        Self {
            constant: c,
            terms: BTreeMap::new(),
        }
    }

    fn from_var(v: usize) -> Self {
        let mut terms = BTreeMap::new();
        terms.insert(v, BigInt::one());
        Self {
            constant: BigInt::zero(),
            terms,
        }
    }

    fn as_const(&self) -> Option<&BigInt> {
        if self.terms.is_empty() {
            Some(&self.constant)
        } else {
            None
        }
    }

    fn neg(&self) -> Self {
        Self {
            constant: -&self.constant,
            terms: self.terms.iter().map(|(&v, c)| (v, -c)).collect(),
        }
    }

    fn add(&self, other: &Self) -> Self {
        let mut terms = self.terms.clone();
        for (&v, c) in &other.terms {
            let entry = terms.entry(v).or_insert_with(BigInt::zero);
            *entry = &*entry + c;
            if entry.is_zero() {
                terms.remove(&v);
            }
        }
        Self {
            constant: &self.constant + &other.constant,
            terms,
        }
    }

    fn sub(&self, other: &Self) -> Self {
        self.add(&other.neg())
    }

    fn scale(&self, k: &BigInt) -> Self {
        if k.is_zero() {
            return Self::zero();
        }
        Self {
            constant: &self.constant * k,
            terms: self.terms.iter().map(|(&v, c)| (v, c * k)).collect(),
        }
    }

    fn to_terms_vec(&self) -> Vec<(usize, BigInt)> {
        self.terms.iter().map(|(&v, c)| (v, c.clone())).collect()
    }

    fn eval(&self, model: &[BigInt]) -> BigInt {
        let mut acc = self.constant.clone();
        for (&v, c) in &self.terms {
            if let Some(val) = model.get(v) {
                acc = &acc + &(c * val);
            }
        }
        acc
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum BitOp {
    And,
    Or,
    Xor,
    Shl,
    Shr,
}

#[derive(Debug, Clone)]
struct DivModTerm {
    q: usize,
    r: usize,
    num: LinExpr,
    den: LinExpr,
}

#[derive(Debug, Clone)]
struct MulTerm {
    prod: usize,
    lhs: LinExpr,
    rhs: LinExpr,
}

#[derive(Debug, Clone)]
struct BitwiseTerm {
    res: usize,
    op: BitOp,
    lhs: LinExpr,
    rhs: LinExpr,
}

pub fn prove_obligation(module: &VirModule, ob: &VirObligation) -> ProofResult {
    let mut bool_vars: HashSet<String> = HashSet::new();
    let mut user_vars: Vec<String> = Vec::new();
    for (name, ty) in &ob.params {
        user_vars.push(name.clone());
        if *ty == VirType::Bool {
            bool_vars.insert(name.clone());
        }
    }

    // Unfold verified function calls (and collect contract summaries for any residual calls)
    let mut extra_assumptions: Vec<VirExpr> = Vec::new();
    let mut fresh_id = 0usize;

    let assumptions: Vec<VirExpr> = ob
        .assumptions
        .iter()
        .map(|a| {
            let unfolded = unfold_expr(a, &module.functions, &mut HashSet::new(), 0);
            let simplified = simplify(&unfolded, &bool_vars);
            collect_call_summaries(
                &simplified,
                &module.functions,
                &mut Vec::new(),
                &mut extra_assumptions,
                &mut fresh_id,
            );
            simplified
        })
        .collect();

    let unfolded_goal = unfold_expr(&ob.goal, &module.functions, &mut HashSet::new(), 0);
    let goal = simplify(&unfolded_goal, &bool_vars);
    collect_call_summaries(
        &goal,
        &module.functions,
        &mut Vec::new(),
        &mut extra_assumptions,
        &mut fresh_id,
    );

    let mut all_assumptions = assumptions;
    for ea in extra_assumptions {
        all_assumptions.push(simplify(&ea, &bool_vars));
    }

    let mut ctx = ProofCtx {
        bool_vars,
        user_vars,
        fresh_id,
        branches: 0,
        max_branches: 4096,
    };

    match ctx.prove_goal(&all_assumptions, &goal) {
        Ok(()) => ProofResult::Proved {
            branches: ctx.branches.max(1),
        },
        Err((reason, cex)) => ProofResult::Failed {
            reason,
            counterexample: cex,
        },
    }
}

fn unfold_expr(
    expr: &VirExpr,
    fns: &HashMap<String, VirFnSummary>,
    active: &mut HashSet<String>,
    depth: usize,
) -> VirExpr {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            expr.clone()
        }
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(unfold_expr(a, fns, active, depth))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(unfold_expr(a, fns, active, depth))),
        VirExpr::Add(a, b) => VirExpr::add(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(unfold_expr(a, fns, active, depth)),
            Box::new(unfold_expr(b, fns, active, depth)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            unfold_expr(a, fns, active, depth),
            unfold_expr(b, fns, active, depth),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            unfold_expr(c, fns, active, depth),
            unfold_expr(t, fns, active, depth),
            unfold_expr(e, fns, active, depth),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(unfold_expr(val, fns, active, depth)),
            body: Box::new(unfold_expr(body, fns, active, depth)),
        },
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(unfold_expr(base, fns, active, depth)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(unfold_expr(base, fns, active, depth)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), unfold_expr(v, fns, active, depth)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), unfold_expr(v, fns, active, depth)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| unfold_expr(a, fns, active, depth))
                .collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(unfold_expr(expr, fns, active, depth)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(unfold_expr(expr, fns, active, depth)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            index: Box::new(unfold_expr(index, fns, active, depth)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            index: Box::new(unfold_expr(index, fns, active, depth)),
            value: Box::new(unfold_expr(value, fns, active, depth)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => VirExpr::ForallRange {
            var: var.clone(),
            lo: Box::new(unfold_expr(lo, fns, active, depth)),
            hi: Box::new(unfold_expr(hi, fns, active, depth)),
            body: Box::new(unfold_expr(body, fns, active, depth)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            len: Box::new(unfold_expr(len, fns, active, depth)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(unfold_expr(array, fns, active, depth)),
            len: Box::new(unfold_expr(len, fns, active, depth)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => {
            let u_args: Vec<VirExpr> = args
                .iter()
                .map(|a| unfold_expr(a, fns, active, depth))
                .collect();
            if depth < 4 && !active.contains(name) {
                if let Some(summary) = fns.get(name) {
                    if let Some(body) = &summary.pure_body {
                        if summary.params.len() == u_args.len() && !contains_opaque(body) {
                            let mut subst = HashMap::new();
                            for ((pname, _), arg_e) in summary.params.iter().zip(u_args.iter()) {
                                subst.insert(pname.clone(), arg_e.clone());
                            }
                            let inlined = subst_capture_avoiding(body, &subst);
                            active.insert(name.clone());
                            let res = unfold_expr(&inlined, fns, active, depth + 1);
                            active.remove(name);
                            return res;
                        }
                    }
                }
            }
            VirExpr::FnCall {
                name: name.clone(),
                args: u_args,
            }
        }
    }
}

fn collect_call_summaries(
    expr: &VirExpr,
    fns: &HashMap<String, VirFnSummary>,
    path_cond: &mut Vec<VirExpr>,
    out: &mut Vec<VirExpr>,
    fresh_id: &mut usize,
) {
    match expr {
        VirExpr::FnCall { name, args } => {
            for a in args {
                collect_call_summaries(a, fns, path_cond, out, fresh_id);
            }
            if let Some(summary) = fns.get(name) {
                if summary.params.len() == args.len() && !summary.ensures.is_empty() {
                    let call_id = *fresh_id;
                    *fresh_id += 1;
                    let suffix = format!("call_{call_id}");

                    let mut param_subst = HashMap::new();
                    for ((pname, _), arg_e) in summary.params.iter().zip(args.iter()) {
                        param_subst.insert(pname.clone(), arg_e.clone());
                    }
                    let mut full_subst = param_subst.clone();
                    full_subst.insert(summary.ret_binding.clone(), expr.clone());

                    let mut pre_conds = path_cond.clone();
                    for pref in &summary.param_refinements {
                        let f_pref = freshen_opaques(pref, &suffix);
                        pre_conds.push(subst_capture_avoiding(&f_pref, &param_subst));
                    }
                    for req in &summary.requires {
                        let f_req = freshen_opaques(req, &suffix);
                        pre_conds.push(subst_capture_avoiding(&f_req, &param_subst));
                    }

                    for ens in &summary.ensures {
                        let f_ens = freshen_opaques(ens, &suffix);
                        let post = subst_capture_avoiding(&f_ens, &full_subst);
                        out.push(implies_all(&pre_conds, post));
                    }
                }
            }
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
        }
        VirExpr::And(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push((**a).clone());
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Or(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push(VirExpr::not((**a).clone()));
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Implies(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            path_cond.push((**a).clone());
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b) => {
            collect_call_summaries(a, fns, path_cond, out, fresh_id);
            collect_call_summaries(b, fns, path_cond, out, fresh_id);
        }
        VirExpr::Ite(c, t, e) => {
            collect_call_summaries(c, fns, path_cond, out, fresh_id);
            path_cond.push((**c).clone());
            collect_call_summaries(t, fns, path_cond, out, fresh_id);
            path_cond.pop();
            path_cond.push(VirExpr::not((**c).clone()));
            collect_call_summaries(e, fns, path_cond, out, fresh_id);
            path_cond.pop();
        }
        VirExpr::Let { name, val, body } => {
            collect_call_summaries(val, fns, path_cond, out, fresh_id);
            let mut local_path = Vec::new();
            let mut local_out = Vec::new();
            collect_call_summaries(body, fns, &mut local_path, &mut local_out, fresh_id);
            if let Some(conj) = and_all(local_out) {
                let scoped = VirExpr::Let {
                    name: name.clone(),
                    val: val.clone(),
                    body: Box::new(conj),
                };
                out.push(implies_all(path_cond, scoped));
            }
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_call_summaries(base, fns, path_cond, out, fresh_id);
            for (_, v) in updates {
                collect_call_summaries(v, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_call_summaries(v, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::Ctor { args, .. } => {
            for a in args {
                collect_call_summaries(a, fns, path_cond, out, fresh_id);
            }
        }
        VirExpr::Select { array, index } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(index, fns, path_cond, out, fresh_id);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(index, fns, path_cond, out, fresh_id);
            collect_call_summaries(value, fns, path_cond, out, fresh_id);
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_call_summaries(array, fns, path_cond, out, fresh_id);
            collect_call_summaries(len, fns, path_cond, out, fresh_id);
        }
        VirExpr::ForallRange { lo, hi, .. } => {
            collect_call_summaries(lo, fns, path_cond, out, fresh_id);
            collect_call_summaries(hi, fns, path_cond, out, fresh_id);
        }
        _ => {}
    }
}

#[derive(Clone, Default)]
struct TheoryState {
    axiomatized_counts: HashSet<VirExpr>,
    axiomatized_count_foralls: HashSet<(VirExpr, VirExpr)>,
    axiomatized_count_selects: HashSet<(VirExpr, VirExpr)>,
    axiomatized_sums: HashSet<VirExpr>,
    instantiated_foralls: HashSet<(VirExpr, VirExpr)>,
}

struct ProofCtx {
    bool_vars: HashSet<String>,
    user_vars: Vec<String>,
    fresh_id: usize,
    branches: usize,
    max_branches: usize,
}

type ProveResult = Result<(), (String, Option<Vec<(String, String)>>)>;

impl ProofCtx {
    fn fresh_var(&mut self, prefix: &str) -> String {
        let id = self.fresh_id;
        self.fresh_id += 1;
        format!("__{prefix}_{id}")
    }

    fn prove_goal(&mut self, assumptions: &[VirExpr], goal: &VirExpr) -> ProveResult {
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

fn is_simple_subst_expr(e: &VirExpr, _bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) => true,
        VirExpr::Field { base, .. } => is_simple_subst_expr(base, _bool_vars),
        VirExpr::Select { array, index } => {
            is_simple_subst_expr(array, _bool_vars) && is_simple_subst_expr(index, _bool_vars)
        }
        VirExpr::StructUpdate { .. } | VirExpr::StructLit { .. } | VirExpr::Store { .. } => {
            !contains_branch_or_let(e)
        }
        VirExpr::Ctor { args, .. } => args.iter().all(|a| !contains_branch_or_let(a)),
        _ => false,
    }
}

fn is_bool_expr(e: &VirExpr, bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Bool(_)
        | VirExpr::Not(_)
        | VirExpr::And(_, _)
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _)
        | VirExpr::Eq(_, _)
        | VirExpr::Ne(_, _)
        | VirExpr::Lt(_, _)
        | VirExpr::Le(_, _)
        | VirExpr::Gt(_, _)
        | VirExpr::Ge(_, _)
        | VirExpr::IsVariant { .. }
        | VirExpr::ForallRange { .. } => true,
        VirExpr::Var(v) => bool_vars.contains(v),
        VirExpr::Ite(_, t, el) => is_bool_expr(t, bool_vars) || is_bool_expr(el, bool_vars),
        VirExpr::Let { name, val, body } => {
            let val_is_bool = is_bool_expr(val, bool_vars);
            if val_is_bool == bool_vars.contains(name) {
                is_bool_expr(body, bool_vars)
            } else {
                let mut inner = bool_vars.clone();
                if val_is_bool {
                    inner.insert(name.clone());
                } else {
                    inner.remove(name);
                }
                is_bool_expr(body, &inner)
            }
        }
        _ => false,
    }
}

fn is_flat_atom(e: &VirExpr, bool_vars: &HashSet<String>) -> bool {
    match e {
        VirExpr::Eq(a, b) | VirExpr::Ne(a, b) => {
            !is_bool_expr(a, bool_vars)
                && !is_bool_expr(b, bool_vars)
                && !contains_branch_or_let(a)
                && !contains_branch_or_let(b)
                && !contains_unreduced_store(a)
                && !contains_unreduced_store(b)
        }
        VirExpr::Lt(a, b) | VirExpr::Le(a, b) | VirExpr::Gt(a, b) | VirExpr::Ge(a, b) => {
            !contains_branch_or_let(a)
                && !contains_branch_or_let(b)
                && !contains_unreduced_store(a)
                && !contains_unreduced_store(b)
        }
        VirExpr::IsVariant { expr, .. } => {
            !contains_branch_or_let(expr) && !contains_unreduced_store(expr)
        }
        VirExpr::Not(inner) => match inner.as_ref() {
            VirExpr::IsVariant { expr, .. } => {
                !contains_branch_or_let(expr) && !contains_unreduced_store(expr)
            }
            VirExpr::Select { .. }
            | VirExpr::Field { .. }
            | VirExpr::FnCall { .. }
            | VirExpr::CtorArg { .. } => {
                !contains_branch_or_let(inner) && !contains_unreduced_store(inner)
            }
            _ => false,
        },
        VirExpr::Select { .. }
        | VirExpr::Field { .. }
        | VirExpr::FnCall { .. }
        | VirExpr::CtorArg { .. } => !contains_branch_or_let(e) && !contains_unreduced_store(e),
        _ => false,
    }
}

fn contains_unreduced_store(e: &VirExpr) -> bool {
    match e {
        VirExpr::Select { array, index } => {
            matches!(array.as_ref(), VirExpr::Store { .. })
                || contains_unreduced_store(array)
                || contains_unreduced_store(index)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            matches!(array.as_ref(), VirExpr::Store { .. })
                || contains_unreduced_store(array)
                || contains_unreduced_store(len)
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_unreduced_store(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_unreduced_store(a) || contains_unreduced_store(b),
        VirExpr::Ite(c, t, el) => {
            contains_unreduced_store(c)
                || contains_unreduced_store(t)
                || contains_unreduced_store(el)
        }
        VirExpr::Let { val, body, .. } => {
            contains_unreduced_store(val) || contains_unreduced_store(body)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            contains_unreduced_store(array)
                || contains_unreduced_store(index)
                || contains_unreduced_store(value)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_unreduced_store(base)
                || updates.iter().any(|(_, v)| contains_unreduced_store(v))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| contains_unreduced_store(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_unreduced_store)
        }
        _ => false,
    }
}

fn contains_branch_or_let(e: &VirExpr) -> bool {
    match e {
        VirExpr::Ite(_, _, _) | VirExpr::Let { .. } | VirExpr::ForallRange { .. } => true,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_branch_or_let(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_branch_or_let(a) || contains_branch_or_let(b),
        VirExpr::Select { array, index } => {
            contains_branch_or_let(array) || contains_branch_or_let(index)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            contains_branch_or_let(array)
                || contains_branch_or_let(index)
                || contains_branch_or_let(value)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            contains_branch_or_let(array) || contains_branch_or_let(len)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_branch_or_let(base) || updates.iter().any(|(_, v)| contains_branch_or_let(v))
        }
        VirExpr::StructLit { fields, .. } => {
            fields.iter().any(|(_, v)| contains_branch_or_let(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_branch_or_let)
        }
        _ => false,
    }
}

fn find_first_ite_cond(formulas: &[VirExpr]) -> Option<(usize, VirExpr)> {
    for (idx, f) in formulas.iter().enumerate() {
        if let Some(cond) = find_ite_cond_in_expr(f) {
            return Some((idx, cond));
        }
    }
    None
}

fn find_ite_cond_in_expr(e: &VirExpr) -> Option<VirExpr> {
    match e {
        VirExpr::Ite(c, _, _) => {
            // If condition itself contains an Ite (outside Let/Or/Implies), split it first
            find_ite_cond_in_expr(c).or_else(|| Some((**c).clone()))
        }
        // Never hoist an Ite condition out of Let/ForallRange (would escape bound vars) or Or/Implies branches
        VirExpr::Let { .. }
        | VirExpr::ForallRange { .. }
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _) => None,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => find_ite_cond_in_expr(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b) => {
            find_ite_cond_in_expr(a).or_else(|| find_ite_cond_in_expr(b))
        }
        VirExpr::StructUpdate { base, updates } => find_ite_cond_in_expr(base)
            .or_else(|| updates.iter().find_map(|(_, v)| find_ite_cond_in_expr(v))),
        VirExpr::StructLit { fields, .. } => {
            fields.iter().find_map(|(_, v)| find_ite_cond_in_expr(v))
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().find_map(find_ite_cond_in_expr)
        }
        VirExpr::Select { array, index } => {
            find_ite_cond_in_expr(array).or_else(|| find_ite_cond_in_expr(index))
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => find_ite_cond_in_expr(array)
            .or_else(|| find_ite_cond_in_expr(index))
            .or_else(|| find_ite_cond_in_expr(value)),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            find_ite_cond_in_expr(array).or_else(|| find_ite_cond_in_expr(len))
        }
        _ => None,
    }
}

fn replace_first_ite(e: &VirExpr, take_then: bool) -> VirExpr {
    let mut done = false;
    replace_first_ite_rec(e, take_then, &mut done)
}

fn replace_first_ite_rec(e: &VirExpr, take_then: bool, done: &mut bool) -> VirExpr {
    if *done {
        return e.clone();
    }
    match e {
        VirExpr::Ite(c, t, el) => {
            if find_ite_cond_in_expr(c).is_some() {
                let nc = replace_first_ite_rec(c, take_then, done);
                VirExpr::ite(nc, (**t).clone(), (**el).clone())
            } else {
                *done = true;
                if take_then {
                    (**t).clone()
                } else {
                    (**el).clone()
                }
            }
        }
        // Match find_ite_cond_in_expr: never descend into Let, ForallRange, Or, or Implies
        VirExpr::Let { .. }
        | VirExpr::ForallRange { .. }
        | VirExpr::Or(_, _)
        | VirExpr::Implies(_, _) => e.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(replace_first_ite_rec(a, take_then, done))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(replace_first_ite_rec(a, take_then, done))),
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(replace_first_ite_rec(base, take_then, done)),
            field: field.clone(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(replace_first_ite_rec(expr, take_then, done)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(replace_first_ite_rec(expr, take_then, done)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Add(a, b) => VirExpr::add(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(replace_first_ite_rec(a, take_then, done)),
            Box::new(replace_first_ite_rec(b, take_then, done)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            replace_first_ite_rec(a, take_then, done),
            replace_first_ite_rec(b, take_then, done),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(replace_first_ite_rec(base, take_then, done)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), replace_first_ite_rec(v, take_then, done)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), replace_first_ite_rec(v, take_then, done)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| replace_first_ite_rec(a, take_then, done))
                .collect(),
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            index: Box::new(replace_first_ite_rec(index, take_then, done)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            index: Box::new(replace_first_ite_rec(index, take_then, done)),
            value: Box::new(replace_first_ite_rec(value, take_then, done)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            len: Box::new(replace_first_ite_rec(len, take_then, done)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(replace_first_ite_rec(array, take_then, done)),
            len: Box::new(replace_first_ite_rec(len, take_then, done)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| replace_first_ite_rec(a, take_then, done))
                .collect(),
        },
        _ => e.clone(),
    }
}

fn extract_useful_subst(a: &VirExpr, b: &VirExpr) -> Option<(String, VirExpr)> {
    match (a, b) {
        (VirExpr::Var(x), VirExpr::Int(c)) | (VirExpr::Int(c), VirExpr::Var(x)) => {
            Some((x.clone(), VirExpr::Int(c.clone())))
        }
        (VirExpr::Var(x), VirExpr::Var(y)) if x != y => {
            // Canonical orientation: replace lexicographically larger variable with smaller
            if x > y {
                Some((x.clone(), VirExpr::Var(y.clone())))
            } else {
                Some((y.clone(), VirExpr::Var(x.clone())))
            }
        }
        _ => None,
    }
}

fn occurs_in(var: &str, expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Var(v) => v == var,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => occurs_in(var, a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => occurs_in(var, a) || occurs_in(var, b),
        VirExpr::Ite(c, t, e) => occurs_in(var, c) || occurs_in(var, t) || occurs_in(var, e),
        VirExpr::Let { name, val, body } => {
            occurs_in(var, val) || (name != var && occurs_in(var, body))
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => occurs_in(var, lo) || occurs_in(var, hi) || (qv != var && occurs_in(var, body)),
        VirExpr::StructUpdate { base, updates } => {
            occurs_in(var, base) || updates.iter().any(|(_, v)| occurs_in(var, v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| occurs_in(var, v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| occurs_in(var, a))
        }
        VirExpr::Select { array, index } => occurs_in(var, array) || occurs_in(var, index),
        VirExpr::Store {
            array,
            index,
            value,
        } => occurs_in(var, array) || occurs_in(var, index) || occurs_in(var, value),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            occurs_in(var, array) || occurs_in(var, len)
        }
        _ => false,
    }
}

/// Returns true if `var` appears anywhere in `expr`, either free or as a binder.
fn occurs_anywhere(var: &str, expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Var(v) => v == var,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => occurs_anywhere(var, a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => occurs_anywhere(var, a) || occurs_anywhere(var, b),
        VirExpr::Ite(c, t, e) => {
            occurs_anywhere(var, c) || occurs_anywhere(var, t) || occurs_anywhere(var, e)
        }
        VirExpr::Let { name, val, body } => {
            name == var || occurs_anywhere(var, val) || occurs_anywhere(var, body)
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => {
            qv == var
                || occurs_anywhere(var, lo)
                || occurs_anywhere(var, hi)
                || occurs_anywhere(var, body)
        }
        VirExpr::StructUpdate { base, updates } => {
            occurs_anywhere(var, base) || updates.iter().any(|(_, v)| occurs_anywhere(var, v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| occurs_anywhere(var, v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(|a| occurs_anywhere(var, a))
        }
        VirExpr::Select { array, index } => {
            occurs_anywhere(var, array) || occurs_anywhere(var, index)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            occurs_anywhere(var, array)
                || occurs_anywhere(var, index)
                || occurs_anywhere(var, value)
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            occurs_anywhere(var, array) || occurs_anywhere(var, len)
        }
        _ => false,
    }
}

/// Capture-avoiding simultaneous substitution over `VirExpr`.
fn subst_capture_avoiding(expr: &VirExpr, subst: &HashMap<String, VirExpr>) -> VirExpr {
    if subst.is_empty() {
        return expr.clone();
    }
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Opaque(_) => expr.clone(),
        VirExpr::Var(name) => subst.get(name).cloned().unwrap_or_else(|| expr.clone()),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(subst_capture_avoiding(a, subst))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(subst_capture_avoiding(a, subst))),
        VirExpr::Add(a, b) => VirExpr::add(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(subst_capture_avoiding(a, subst)),
            Box::new(subst_capture_avoiding(b, subst)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            subst_capture_avoiding(a, subst),
            subst_capture_avoiding(b, subst),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            subst_capture_avoiding(c, subst),
            subst_capture_avoiding(t, subst),
            subst_capture_avoiding(e, subst),
        ),
        VirExpr::Let { name, val, body } => {
            let new_val = subst_capture_avoiding(val, subst);
            let mut inner_subst = subst.clone();
            inner_subst.remove(name);
            if inner_subst.is_empty() {
                return VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: body.clone(),
                };
            }
            let would_capture = inner_subst
                .iter()
                .any(|(k, v)| occurs_in(k, body) && occurs_in(name, v));
            if would_capture {
                let mut idx = 0usize;
                let fresh = loop {
                    let cand = format!("__cap_{name}_{idx}");
                    if !occurs_anywhere(&cand, body)
                        && !inner_subst.contains_key(&cand)
                        && !inner_subst.values().any(|v| occurs_anywhere(&cand, v))
                    {
                        break cand;
                    }
                    idx += 1;
                };
                inner_subst.insert(name.clone(), VirExpr::Var(fresh.clone()));
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::Let {
                    name: fresh,
                    val: Box::new(new_val),
                    body: Box::new(new_body),
                }
            } else {
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::Let {
                    name: name.clone(),
                    val: Box::new(new_val),
                    body: Box::new(new_body),
                }
            }
        }
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(subst_capture_avoiding(base, subst)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(subst_capture_avoiding(base, subst)),
            updates: updates
                .iter()
                .map(|(f, v)| (f.clone(), subst_capture_avoiding(v, subst)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(f, v)| (f.clone(), subst_capture_avoiding(v, subst)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| subst_capture_avoiding(a, subst))
                .collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(subst_capture_avoiding(expr, subst)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(subst_capture_avoiding(expr, subst)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(subst_capture_avoiding(array, subst)),
            index: Box::new(subst_capture_avoiding(index, subst)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(subst_capture_avoiding(array, subst)),
            index: Box::new(subst_capture_avoiding(index, subst)),
            value: Box::new(subst_capture_avoiding(value, subst)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => {
            let new_lo = subst_capture_avoiding(lo, subst);
            let new_hi = subst_capture_avoiding(hi, subst);
            let mut inner_subst = subst.clone();
            inner_subst.remove(var);
            if inner_subst.is_empty() {
                return VirExpr::ForallRange {
                    var: var.clone(),
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: body.clone(),
                };
            }
            let would_capture = inner_subst
                .iter()
                .any(|(k, v)| occurs_in(k, body) && occurs_in(var, v));
            if would_capture {
                let mut idx = 0usize;
                let fresh = loop {
                    let cand = format!("__qcap_{var}_{idx}");
                    if !occurs_anywhere(&cand, body)
                        && !inner_subst.contains_key(&cand)
                        && !inner_subst.values().any(|v| occurs_anywhere(&cand, v))
                    {
                        break cand;
                    }
                    idx += 1;
                };
                inner_subst.insert(var.clone(), VirExpr::Var(fresh.clone()));
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::ForallRange {
                    var: fresh,
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: Box::new(new_body),
                }
            } else {
                let new_body = subst_capture_avoiding(body, &inner_subst);
                VirExpr::ForallRange {
                    var: var.clone(),
                    lo: Box::new(new_lo),
                    hi: Box::new(new_hi),
                    body: Box::new(new_body),
                }
            }
        }
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(subst_capture_avoiding(array, subst)),
            len: Box::new(subst_capture_avoiding(len, subst)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(subst_capture_avoiding(array, subst)),
            len: Box::new(subst_capture_avoiding(len, subst)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| subst_capture_avoiding(a, subst))
                .collect(),
        },
    }
}

fn insert_var_subst(var_subst: &mut HashMap<String, VirExpr>, key: String, val: VirExpr) {
    let resolved = subst_capture_avoiding(&val, var_subst);
    let mut single = HashMap::new();
    single.insert(key.clone(), resolved.clone());
    for existing in var_subst.values_mut() {
        *existing = subst_capture_avoiding(existing, &single);
    }
    var_subst.insert(key, resolved);
}

fn contains_opaque(expr: &VirExpr) -> bool {
    match expr {
        VirExpr::Opaque(_) => true,
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => contains_opaque(a),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => contains_opaque(a) || contains_opaque(b),
        VirExpr::Ite(c, t, e) => contains_opaque(c) || contains_opaque(t) || contains_opaque(e),
        VirExpr::Let { val, body, .. } => contains_opaque(val) || contains_opaque(body),
        VirExpr::ForallRange { lo, hi, body, .. } => {
            contains_opaque(lo) || contains_opaque(hi) || contains_opaque(body)
        }
        VirExpr::StructUpdate { base, updates } => {
            contains_opaque(base) || updates.iter().any(|(_, v)| contains_opaque(v))
        }
        VirExpr::StructLit { fields, .. } => fields.iter().any(|(_, v)| contains_opaque(v)),
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            args.iter().any(contains_opaque)
        }
        VirExpr::Select { array, index } => contains_opaque(array) || contains_opaque(index),
        VirExpr::Store {
            array,
            index,
            value,
        } => contains_opaque(array) || contains_opaque(index) || contains_opaque(value),
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            contains_opaque(array) || contains_opaque(len)
        }
        _ => false,
    }
}

fn freshen_opaques(expr: &VirExpr, suffix: &str) -> VirExpr {
    match expr {
        VirExpr::Opaque(tag) => VirExpr::Opaque(format!("{tag}#{suffix}")),
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) => expr.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(freshen_opaques(a, suffix))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(freshen_opaques(a, suffix))),
        VirExpr::Add(a, b) => VirExpr::add(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Sub(a, b) => VirExpr::sub(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Mul(a, b) => VirExpr::mul(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::TDiv(a, b) => {
            VirExpr::tdiv(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::TMod(a, b) => {
            VirExpr::tmod(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(freshen_opaques(a, suffix)),
            Box::new(freshen_opaques(b, suffix)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Ne(a, b) => VirExpr::ne(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Lt(a, b) => VirExpr::lt(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Le(a, b) => VirExpr::le(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Gt(a, b) => VirExpr::gt(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Ge(a, b) => VirExpr::ge(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::And(a, b) => VirExpr::and(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Or(a, b) => VirExpr::or(freshen_opaques(a, suffix), freshen_opaques(b, suffix)),
        VirExpr::Implies(a, b) => {
            VirExpr::implies(freshen_opaques(a, suffix), freshen_opaques(b, suffix))
        }
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            freshen_opaques(c, suffix),
            freshen_opaques(t, suffix),
            freshen_opaques(e, suffix),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(freshen_opaques(val, suffix)),
            body: Box::new(freshen_opaques(body, suffix)),
        },
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(freshen_opaques(base, suffix)),
            field: field.clone(),
        },
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(freshen_opaques(base, suffix)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), freshen_opaques(v, suffix)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), freshen_opaques(v, suffix)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args.iter().map(|a| freshen_opaques(a, suffix)).collect(),
        },
        VirExpr::IsVariant { expr, tag } => VirExpr::IsVariant {
            expr: Box::new(freshen_opaques(expr, suffix)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg { expr, tag, index } => VirExpr::CtorArg {
            expr: Box::new(freshen_opaques(expr, suffix)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Select { array, index } => VirExpr::Select {
            array: Box::new(freshen_opaques(array, suffix)),
            index: Box::new(freshen_opaques(index, suffix)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::Store {
            array: Box::new(freshen_opaques(array, suffix)),
            index: Box::new(freshen_opaques(index, suffix)),
            value: Box::new(freshen_opaques(value, suffix)),
        },
        VirExpr::ForallRange { var, lo, hi, body } => VirExpr::ForallRange {
            var: var.clone(),
            lo: Box::new(freshen_opaques(lo, suffix)),
            hi: Box::new(freshen_opaques(hi, suffix)),
            body: Box::new(freshen_opaques(body, suffix)),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(freshen_opaques(array, suffix)),
            len: Box::new(freshen_opaques(len, suffix)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(freshen_opaques(array, suffix)),
            len: Box::new(freshen_opaques(len, suffix)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args.iter().map(|a| freshen_opaques(a, suffix)).collect(),
        },
    }
}

fn and_all(exprs: Vec<VirExpr>) -> Option<VirExpr> {
    exprs.into_iter().reduce(VirExpr::and)
}

fn implies_all(conds: &[VirExpr], body: VirExpr) -> VirExpr {
    if let Some(prem) = and_all(conds.to_vec()) {
        VirExpr::implies(prem, body)
    } else {
        body
    }
}

fn has_nonlinear_or_branch(formulas: &[VirExpr], var: &str) -> bool {
    formulas.iter().any(|f| expr_has_nonlinear_with(f, var, false))
}

fn expr_has_nonlinear_with(e: &VirExpr, var: &str, inside_nl: bool) -> bool {
    match e {
        VirExpr::Var(v) => inside_nl && v == var,
        VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b) => {
            expr_has_nonlinear_with(a, var, true) || expr_has_nonlinear_with(b, var, true)
        }
        VirExpr::Ite(c, t, el) => {
            expr_has_nonlinear_with(c, var, true)
                || expr_has_nonlinear_with(t, var, inside_nl)
                || expr_has_nonlinear_with(el, var, inside_nl)
        }
        VirExpr::Neg(a) | VirExpr::Not(a) | VirExpr::Field { base: a, .. } => {
            expr_has_nonlinear_with(a, var, inside_nl)
        }
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            expr_has_nonlinear_with(a, var, inside_nl)
                || expr_has_nonlinear_with(b, var, inside_nl)
        }
        VirExpr::Let { name, val, body } => {
            expr_has_nonlinear_with(val, var, inside_nl)
                || (name != var && expr_has_nonlinear_with(body, var, inside_nl))
        }
        VirExpr::Select { array, index } => {
            expr_has_nonlinear_with(array, var, true) || expr_has_nonlinear_with(index, var, true)
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            expr_has_nonlinear_with(array, var, true)
                || expr_has_nonlinear_with(index, var, true)
                || expr_has_nonlinear_with(value, var, inside_nl)
        }
        VirExpr::ForallRange {
            var: qv,
            lo,
            hi,
            body,
        } => {
            expr_has_nonlinear_with(lo, var, true)
                || expr_has_nonlinear_with(hi, var, true)
                || (qv != var && expr_has_nonlinear_with(body, var, true))
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            expr_has_nonlinear_with(array, var, true) || expr_has_nonlinear_with(len, var, true)
        }
        VirExpr::IsVariant { expr, .. } | VirExpr::CtorArg { expr, .. } => {
            expr_has_nonlinear_with(expr, var, true)
        }
        VirExpr::FnCall { args, .. } => args.iter().any(|a| expr_has_nonlinear_with(a, var, true)),
        _ => false,
    }
}

/// Simplification, constant folding, struct projection reduction, and linear additive cancellation.
pub fn simplify(expr: &VirExpr, bool_vars: &HashSet<String>) -> VirExpr {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {
            expr.clone()
        }
        VirExpr::Neg(a) => match simplify(a, bool_vars) {
            VirExpr::Int(n) => VirExpr::Int(-n),
            VirExpr::Neg(inner) => *inner,
            other => VirExpr::Neg(Box::new(other)),
        },
        VirExpr::Not(a) => match simplify(a, bool_vars) {
            VirExpr::Bool(b) => VirExpr::Bool(!b),
            VirExpr::Not(inner) => *inner,
            VirExpr::Eq(x, y) => simplify(&VirExpr::ne(*x, *y), bool_vars),
            VirExpr::Ne(x, y) => simplify(&VirExpr::eq(*x, *y), bool_vars),
            VirExpr::Lt(x, y) => simplify(&VirExpr::ge(*x, *y), bool_vars),
            VirExpr::Le(x, y) => simplify(&VirExpr::gt(*x, *y), bool_vars),
            VirExpr::Gt(x, y) => simplify(&VirExpr::le(*x, *y), bool_vars),
            VirExpr::Ge(x, y) => simplify(&VirExpr::lt(*x, *y), bool_vars),
            VirExpr::And(x, y) => simplify(&VirExpr::or(VirExpr::not(*x), VirExpr::not(*y)), bool_vars),
            VirExpr::Or(x, y) => simplify(&VirExpr::and(VirExpr::not(*x), VirExpr::not(*y)), bool_vars),
            VirExpr::Implies(x, y) => simplify(&VirExpr::and(*x, VirExpr::not(*y)), bool_vars),
            VirExpr::Ite(c, t, e) => simplify(&VirExpr::ite(*c, VirExpr::not(*t), VirExpr::not(*e)), bool_vars),
            other => VirExpr::not(other),
        },
        VirExpr::Add(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            simplify_additive_sum(VirExpr::add(sa, sb))
        }
        VirExpr::Sub(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            simplify_additive_sum(VirExpr::sub(sa, sb))
        }
        VirExpr::Mul(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Int(&x * &y),
                (VirExpr::Int(x), _) if x.is_zero() => VirExpr::Int(BigInt::zero()),
                (_, VirExpr::Int(y)) if y.is_zero() => VirExpr::Int(BigInt::zero()),
                (VirExpr::Int(x), y) if x.is_one() => y,
                (x, VirExpr::Int(y)) if y.is_one() => x,
                (VirExpr::Int(x), y) if x == BigInt::from_i64(-1) => simplify(&VirExpr::Neg(Box::new(y)), bool_vars),
                (x, VirExpr::Int(y)) if y == BigInt::from_i64(-1) => simplify(&VirExpr::Neg(Box::new(x)), bool_vars),
                (x, y) => VirExpr::mul(x, y),
            }
        }
        VirExpr::TDiv(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (&sa, &sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) if !y.is_zero() => VirExpr::Int(x.tdiv(y)),
                (_, VirExpr::Int(y)) if y.is_one() => sa,
                (_, VirExpr::Int(y)) if *y == BigInt::from_i64(-1) => {
                    simplify(&VirExpr::Neg(Box::new(sa)), bool_vars)
                }
                (VirExpr::Int(x), VirExpr::Int(y)) if x.is_zero() && !y.is_zero() => {
                    VirExpr::Int(BigInt::zero())
                }
                _ => VirExpr::tdiv(sa, sb),
            }
        }
        VirExpr::TMod(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            match (&sa, &sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) if !y.is_zero() => VirExpr::Int(x.tmod(y)),
                (_, VirExpr::Int(y)) if y.is_one() || *y == BigInt::from_i64(-1) => {
                    VirExpr::Int(BigInt::zero())
                }
                _ => VirExpr::tmod(sa, sb),
            }
        }
        VirExpr::BitAnd(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_and_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitAnd(Box::new(sa), Box::new(sb))
        }
        VirExpr::BitOr(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_or_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitOr(Box::new(sa), Box::new(sb))
        }
        VirExpr::BitXor(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Int(BigInt::zero());
            }
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if let Some(res) = x.bit_xor_nonneg(y) {
                    return VirExpr::Int(res);
                }
            }
            VirExpr::BitXor(Box::new(sa), Box::new(sb))
        }
        VirExpr::Shl(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if !x.is_neg() {
                    if let Some(k) = y.to_u64() {
                        if k == 0 {
                            return sa;
                        } else if k < 64 {
                            let shifted = x * &BigInt::pow2(k as u32);
                            if shifted <= i64_max() {
                                return VirExpr::Int(shifted);
                            }
                        }
                    }
                }
            }
            VirExpr::Shl(Box::new(sa), Box::new(sb))
        }
        VirExpr::Shr(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                if !x.is_neg() {
                    if let Some(k) = y.to_u64() {
                        if k < 64 {
                            return VirExpr::Int(x.tdiv(&BigInt::pow2(k as u32)));
                        }
                    }
                }
            }
            VirExpr::Shr(Box::new(sa), Box::new(sb))
        }
        VirExpr::Eq(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Bool(true);
            }
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Bool(x == y),
                (VirExpr::Bool(x), VirExpr::Bool(y)) => VirExpr::Bool(x == y),
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => x,
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => {
                    simplify(&VirExpr::not(x), bool_vars)
                }
                (
                    VirExpr::Ctor { tag: t1, args: a1 },
                    VirExpr::Ctor { tag: t2, args: a2 },
                ) => {
                    if t1 != t2 || a1.len() != a2.len() {
                        VirExpr::Bool(false)
                    } else if a1.is_empty() {
                        VirExpr::Bool(true)
                    } else {
                        let conj = a1
                            .into_iter()
                            .zip(a2)
                            .map(|(x, y)| VirExpr::eq(x, y))
                            .reduce(VirExpr::and)
                            .unwrap();
                        simplify(&conj, bool_vars)
                    }
                }
                (x, VirExpr::Ctor { tag, args }) | (VirExpr::Ctor { tag, args }, x)
                    if !matches!(x, VirExpr::Ite(_, _, _) | VirExpr::Let { .. }) =>
                {
                    let mut cond = VirExpr::is_variant(x.clone(), tag.clone());
                    for (idx, arg) in args.into_iter().enumerate() {
                        cond = VirExpr::and(
                            cond,
                            VirExpr::eq(VirExpr::ctor_arg(x.clone(), tag.clone(), idx), arg),
                        );
                    }
                    simplify(&cond, bool_vars)
                }
                (x, y) => VirExpr::eq(x, y),
            }
        }
        VirExpr::Ne(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if sa == sb {
                return VirExpr::Bool(false);
            }
            match (sa, sb) {
                (VirExpr::Int(x), VirExpr::Int(y)) => VirExpr::Bool(x != y),
                (VirExpr::Bool(x), VirExpr::Bool(y)) => VirExpr::Bool(x != y),
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => {
                    simplify(&VirExpr::not(x), bool_vars)
                }
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => x,
                (
                    VirExpr::Ctor { tag: t1, args: a1 },
                    VirExpr::Ctor { tag: t2, args: a2 },
                ) => {
                    if t1 != t2 || a1.len() != a2.len() {
                        VirExpr::Bool(true)
                    } else if a1.is_empty() {
                        VirExpr::Bool(false)
                    } else {
                        let disj = a1
                            .into_iter()
                            .zip(a2)
                            .map(|(x, y)| VirExpr::ne(x, y))
                            .reduce(VirExpr::or)
                            .unwrap();
                        simplify(&disj, bool_vars)
                    }
                }
                (x, VirExpr::Ctor { tag, args }) | (VirExpr::Ctor { tag, args }, x)
                    if !matches!(x, VirExpr::Ite(_, _, _) | VirExpr::Let { .. }) =>
                {
                    let mut disj = VirExpr::not(VirExpr::is_variant(x.clone(), tag.clone()));
                    for (idx, arg) in args.into_iter().enumerate() {
                        disj = VirExpr::or(
                            disj,
                            VirExpr::ne(VirExpr::ctor_arg(x.clone(), tag.clone(), idx), arg),
                        );
                    }
                    simplify(&disj, bool_vars)
                }
                (x, y) => VirExpr::ne(x, y),
            }
        }
        VirExpr::Lt(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x < y);
            }
            if sa == sb {
                return VirExpr::Bool(false);
            }
            VirExpr::lt(sa, sb)
        }
        VirExpr::Le(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x <= y);
            }
            if sa == sb {
                return VirExpr::Bool(true);
            }
            VirExpr::le(sa, sb)
        }
        VirExpr::Gt(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x > y);
            }
            if sa == sb {
                return VirExpr::Bool(false);
            }
            VirExpr::gt(sa, sb)
        }
        VirExpr::Ge(a, b) => {
            let sa = simplify(a, bool_vars);
            let sb = simplify(b, bool_vars);
            if let (VirExpr::Int(x), VirExpr::Int(y)) = (&sa, &sb) {
                return VirExpr::Bool(x >= y);
            }
            if sa == sb {
                return VirExpr::Bool(true);
            }
            VirExpr::ge(sa, sb)
        }
        VirExpr::And(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(false) {
                return VirExpr::Bool(false);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(true), x) | (x, VirExpr::Bool(true)) => x,
                (_, VirExpr::Bool(false)) => VirExpr::Bool(false),
                (x, y) if x == y => x,
                (x, y) => VirExpr::and(x, y),
            }
        }
        VirExpr::Or(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(true) {
                return VirExpr::Bool(true);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(false), x) | (x, VirExpr::Bool(false)) => x,
                (_, VirExpr::Bool(true)) => VirExpr::Bool(true),
                (x, y) if x == y => x,
                (x, y) => VirExpr::or(x, y),
            }
        }
        VirExpr::Implies(a, b) => {
            let sa = simplify(a, bool_vars);
            if sa == VirExpr::Bool(false) {
                return VirExpr::Bool(true);
            }
            let sb = simplify(b, bool_vars);
            match (sa, sb) {
                (VirExpr::Bool(true), q) => q,
                (_, VirExpr::Bool(true)) => VirExpr::Bool(true),
                (p, VirExpr::Bool(false)) => simplify(&VirExpr::not(p), bool_vars),
                (p, q) if p == q => VirExpr::Bool(true),
                (p, q) => VirExpr::implies(p, q),
            }
        }
        VirExpr::Ite(c, t, e) => {
            let sc = simplify(c, bool_vars);
            match sc {
                VirExpr::Bool(true) => simplify(t, bool_vars),
                VirExpr::Bool(false) => simplify(e, bool_vars),
                other_c => {
                    let st = simplify(t, bool_vars);
                    let se = simplify(e, bool_vars);
                    if st == se {
                        return st;
                    }
                    match (&st, &se) {
                        (VirExpr::Bool(true), VirExpr::Bool(false)) => other_c,
                        (VirExpr::Bool(false), VirExpr::Bool(true)) => {
                            simplify(&VirExpr::not(other_c), bool_vars)
                        }
                        _ => VirExpr::ite(other_c, st, se),
                    }
                }
            }
        }
        VirExpr::Let { name, val, body } => {
            let sv = simplify(val, bool_vars);
            if is_simple_subst_expr(&sv, bool_vars) {
                let mut subst = HashMap::new();
                subst.insert(name.clone(), sv);
                simplify(&subst_capture_avoiding(body, &subst), bool_vars)
            } else {
                let sb = simplify(body, bool_vars);
                if !occurs_in(name, &sb) {
                    sb
                } else {
                    VirExpr::Let {
                        name: name.clone(),
                        val: Box::new(sv),
                        body: Box::new(sb),
                    }
                }
            }
        }
        VirExpr::Field { base, field } => {
            let sb = simplify(base, bool_vars);
            match sb {
                VirExpr::StructUpdate {
                    base: inner,
                    updates,
                } => {
                    for (fname, fval) in updates.into_iter().rev() {
                        if fname == *field {
                            return simplify(&fval, bool_vars);
                        }
                    }
                    simplify(
                        &VirExpr::Field {
                            base: inner,
                            field: field.clone(),
                        },
                        bool_vars,
                    )
                }
                VirExpr::StructLit { name, fields } => {
                    for (fname, fval) in fields.iter().rev() {
                        if fname == field {
                            return simplify(fval, bool_vars);
                        }
                    }
                    VirExpr::Field {
                        base: Box::new(VirExpr::StructLit { name, fields }),
                        field: field.clone(),
                    }
                }
                VirExpr::Store { array, .. } if field == "size" || field == "len" => simplify(
                    &VirExpr::Field {
                        base: array,
                        field: field.clone(),
                    },
                    bool_vars,
                ),
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::Field {
                            base: t,
                            field: field.clone(),
                        },
                        VirExpr::Field {
                            base: e,
                            field: field.clone(),
                        },
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::Field {
                            base: body,
                            field: field.clone(),
                        }),
                    },
                    bool_vars,
                ),
                other => VirExpr::Field {
                    base: Box::new(other),
                    field: field.clone(),
                },
            }
        }
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(simplify(base, bool_vars)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), simplify(v, bool_vars)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), simplify(v, bool_vars)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args.iter().map(|a| simplify(a, bool_vars)).collect(),
        },
        VirExpr::IsVariant { expr, tag } => {
            let se = simplify(expr, bool_vars);
            match se {
                VirExpr::Ctor { tag: t1, .. } => VirExpr::Bool(t1 == *tag),
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::is_variant(*t, tag.clone()),
                        VirExpr::is_variant(*e, tag.clone()),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::is_variant(*body, tag.clone())),
                    },
                    bool_vars,
                ),
                other => VirExpr::is_variant(other, tag.clone()),
            }
        }
        VirExpr::CtorArg { expr, tag, index } => {
            let se = simplify(expr, bool_vars);
            match se {
                VirExpr::Ctor { tag: t1, mut args } if t1 == *tag && *index < args.len() => {
                    simplify(&args.swap_remove(*index), bool_vars)
                }
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::ctor_arg(*t, tag.clone(), *index),
                        VirExpr::ctor_arg(*e, tag.clone(), *index),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::ctor_arg(*body, tag.clone(), *index)),
                    },
                    bool_vars,
                ),
                other => VirExpr::ctor_arg(other, tag.clone(), *index),
            }
        }
        VirExpr::Select { array, index } => {
            let sa = simplify(array, bool_vars);
            let si = simplify(index, bool_vars);
            match sa {
                VirExpr::Store {
                    array: inner,
                    index: wi,
                    value: wv,
                } => {
                    if *wi == si {
                        simplify(&wv, bool_vars)
                    } else {
                        VirExpr::select(VirExpr::store(*inner, *wi, *wv), si)
                    }
                }
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::select(*t, si.clone()),
                        VirExpr::select(*e, si),
                    ),
                    bool_vars,
                ),
                VirExpr::Let { name, val, body } => simplify(
                    &VirExpr::Let {
                        name,
                        val,
                        body: Box::new(VirExpr::select(*body, si)),
                    },
                    bool_vars,
                ),
                other => VirExpr::select(other, si),
            }
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            simplify(array, bool_vars),
            simplify(index, bool_vars),
            simplify(value, bool_vars),
        ),
        VirExpr::ForallRange { var, lo, hi, body } => {
            let slo = simplify(lo, bool_vars);
            let shi = simplify(hi, bool_vars);
            if let (VirExpr::Int(a), VirExpr::Int(b)) = (&slo, &shi) {
                if a >= b {
                    return VirExpr::Bool(true);
                }
            }
            if slo == shi {
                return VirExpr::Bool(true);
            }
            let sb = if bool_vars.contains(var) {
                let mut inner_bv = bool_vars.clone();
                inner_bv.remove(var);
                simplify(body, &inner_bv)
            } else {
                simplify(body, bool_vars)
            };
            if sb == VirExpr::Bool(true) {
                return VirExpr::Bool(true);
            }
            VirExpr::ForallRange {
                var: var.clone(),
                lo: Box::new(slo),
                hi: Box::new(shi),
                body: Box::new(sb),
            }
        }
        VirExpr::CountBool { array, len, target } => {
            let sa = simplify(array, bool_vars);
            let sl = simplify(len, bool_vars);
            match sa {
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::CountBool {
                            array: t,
                            len: Box::new(sl.clone()),
                            target: *target,
                        },
                        VirExpr::CountBool {
                            array: e,
                            len: Box::new(sl),
                            target: *target,
                        },
                    ),
                    bool_vars,
                ),
                other => VirExpr::CountBool {
                    array: Box::new(other),
                    len: Box::new(sl),
                    target: *target,
                },
            }
        }
        VirExpr::SeqSum { array, len, field } => {
            let sa = simplify(array, bool_vars);
            let sl = simplify(len, bool_vars);
            match sa {
                VirExpr::Ite(c, t, e) => simplify(
                    &VirExpr::ite(
                        *c,
                        VirExpr::SeqSum {
                            array: t,
                            len: Box::new(sl.clone()),
                            field: field.clone(),
                        },
                        VirExpr::SeqSum {
                            array: e,
                            len: Box::new(sl),
                            field: field.clone(),
                        },
                    ),
                    bool_vars,
                ),
                other => VirExpr::SeqSum {
                    array: Box::new(other),
                    len: Box::new(sl),
                    field: field.clone(),
                },
            }
        }
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args.iter().map(|a| simplify(a, bool_vars)).collect(),
        },
    }
}

/// Rewrite the first `Select(Store(a, i, v), j)` (outside `ForallRange` bodies) via McCarthy ROW:
/// `Select(Store(a, i, v), j)` -> `Ite(Eq(i, j), v, Select(a, j))`.
fn rewrite_one_select_store(expr: &VirExpr) -> Option<VirExpr> {
    let mut done = false;
    let out = rewrite_one_select_store_rec(expr, &mut done);
    if done {
        Some(out)
    } else {
        None
    }
}

fn rewrite_one_select_store_rec(expr: &VirExpr, done: &mut bool) -> VirExpr {
    if *done {
        return expr.clone();
    }
    match expr {
        VirExpr::Select { array, index } => {
            if let VirExpr::Store {
                array: inner,
                index: wi,
                value: wv,
            } = array.as_ref()
            {
                *done = true;
                return VirExpr::ite(
                    VirExpr::eq((**wi).clone(), (**index).clone()),
                    (**wv).clone(),
                    VirExpr::select((**inner).clone(), (**index).clone()),
                );
            }
            let na = rewrite_one_select_store_rec(array, done);
            let ni = rewrite_one_select_store_rec(index, done);
            VirExpr::select(na, ni)
        }
        VirExpr::ForallRange { .. } => expr.clone(),
        VirExpr::Neg(a) => VirExpr::Neg(Box::new(rewrite_one_select_store_rec(a, done))),
        VirExpr::Not(a) => VirExpr::Not(Box::new(rewrite_one_select_store_rec(a, done))),
        VirExpr::Field { base, field } => VirExpr::Field {
            base: Box::new(rewrite_one_select_store_rec(base, done)),
            field: field.clone(),
        },
        VirExpr::IsVariant { expr: a, tag } => VirExpr::IsVariant {
            expr: Box::new(rewrite_one_select_store_rec(a, done)),
            tag: tag.clone(),
        },
        VirExpr::CtorArg {
            expr: a,
            tag,
            index,
        } => VirExpr::CtorArg {
            expr: Box::new(rewrite_one_select_store_rec(a, done)),
            tag: tag.clone(),
            index: *index,
        },
        VirExpr::Add(a, b) => VirExpr::add(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Sub(a, b) => VirExpr::sub(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Mul(a, b) => VirExpr::mul(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::TDiv(a, b) => VirExpr::tdiv(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::TMod(a, b) => VirExpr::tmod(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::BitAnd(a, b) => VirExpr::BitAnd(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::BitOr(a, b) => VirExpr::BitOr(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::BitXor(a, b) => VirExpr::BitXor(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Shl(a, b) => VirExpr::Shl(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Shr(a, b) => VirExpr::Shr(
            Box::new(rewrite_one_select_store_rec(a, done)),
            Box::new(rewrite_one_select_store_rec(b, done)),
        ),
        VirExpr::Eq(a, b) => VirExpr::eq(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ne(a, b) => VirExpr::ne(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Lt(a, b) => VirExpr::lt(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Le(a, b) => VirExpr::le(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Gt(a, b) => VirExpr::gt(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ge(a, b) => VirExpr::ge(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::And(a, b) => VirExpr::and(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Or(a, b) => VirExpr::or(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Implies(a, b) => VirExpr::implies(
            rewrite_one_select_store_rec(a, done),
            rewrite_one_select_store_rec(b, done),
        ),
        VirExpr::Ite(c, t, e) => VirExpr::ite(
            rewrite_one_select_store_rec(c, done),
            rewrite_one_select_store_rec(t, done),
            rewrite_one_select_store_rec(e, done),
        ),
        VirExpr::Let { name, val, body } => VirExpr::Let {
            name: name.clone(),
            val: Box::new(rewrite_one_select_store_rec(val, done)),
            body: Box::new(rewrite_one_select_store_rec(body, done)),
        },
        VirExpr::Store {
            array,
            index,
            value,
        } => VirExpr::store(
            rewrite_one_select_store_rec(array, done),
            rewrite_one_select_store_rec(index, done),
            rewrite_one_select_store_rec(value, done),
        ),
        VirExpr::StructUpdate { base, updates } => VirExpr::StructUpdate {
            base: Box::new(rewrite_one_select_store_rec(base, done)),
            updates: updates
                .iter()
                .map(|(k, v)| (k.clone(), rewrite_one_select_store_rec(v, done)))
                .collect(),
        },
        VirExpr::StructLit { name, fields } => VirExpr::StructLit {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), rewrite_one_select_store_rec(v, done)))
                .collect(),
        },
        VirExpr::Ctor { tag, args } => VirExpr::Ctor {
            tag: tag.clone(),
            args: args
                .iter()
                .map(|a| rewrite_one_select_store_rec(a, done))
                .collect(),
        },
        VirExpr::CountBool { array, len, target } => VirExpr::CountBool {
            array: Box::new(rewrite_one_select_store_rec(array, done)),
            len: Box::new(rewrite_one_select_store_rec(len, done)),
            target: *target,
        },
        VirExpr::SeqSum { array, len, field } => VirExpr::SeqSum {
            array: Box::new(rewrite_one_select_store_rec(array, done)),
            len: Box::new(rewrite_one_select_store_rec(len, done)),
            field: field.clone(),
        },
        VirExpr::FnCall { name, args } => VirExpr::FnCall {
            name: name.clone(),
            args: args
                .iter()
                .map(|a| rewrite_one_select_store_rec(a, done))
                .collect(),
        },
        _ => expr.clone(),
    }
}

fn collect_select_indices_for_array(
    expr: &VirExpr,
    target_arr: &VirExpr,
    out: &mut Vec<VirExpr>,
) {
    match expr {
        VirExpr::Select { array, index } => {
            if array.as_ref() == target_arr && !contains_branch_or_let(index)
                && !out.contains(index.as_ref()) {
                    out.push((**index).clone());
                }
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(index, target_arr, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_select_indices_for_array(a, target_arr, out);
        }
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            collect_select_indices_for_array(a, target_arr, out);
            collect_select_indices_for_array(b, target_arr, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_select_indices_for_array(c, target_arr, out);
            collect_select_indices_for_array(t, target_arr, out);
            collect_select_indices_for_array(e, target_arr, out);
        }
        VirExpr::Let { val, .. } => {
            collect_select_indices_for_array(val, target_arr, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(index, target_arr, out);
            collect_select_indices_for_array(value, target_arr, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_select_indices_for_array(base, target_arr, out);
            for (_, v) in updates {
                collect_select_indices_for_array(v, target_arr, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_select_indices_for_array(v, target_arr, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_select_indices_for_array(a, target_arr, out);
            }
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_select_indices_for_array(array, target_arr, out);
            collect_select_indices_for_array(len, target_arr, out);
        }
        _ => {}
    }
}

fn collect_count_bool_terms(expr: &VirExpr, out: &mut Vec<VirExpr>) {
    match expr {
        VirExpr::CountBool { array, len, .. } => {
            if !contains_branch_or_let(expr) {
                out.push(expr.clone());
            }
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(len, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => collect_count_bool_terms(a, out),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            collect_count_bool_terms(a, out);
            collect_count_bool_terms(b, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_count_bool_terms(c, out);
            collect_count_bool_terms(t, out);
            collect_count_bool_terms(e, out);
        }
        VirExpr::Let { val, .. } => {
            collect_count_bool_terms(val, out);
        }
        VirExpr::Select { array, index } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(index, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(index, out);
            collect_count_bool_terms(value, out);
        }
        VirExpr::SeqSum { array, len, .. } => {
            collect_count_bool_terms(array, out);
            collect_count_bool_terms(len, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_count_bool_terms(base, out);
            for (_, v) in updates {
                collect_count_bool_terms(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_count_bool_terms(v, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_count_bool_terms(a, out);
            }
        }
        _ => {}
    }
}

fn collect_seq_sum_terms(expr: &VirExpr, out: &mut Vec<VirExpr>) {
    match expr {
        VirExpr::SeqSum { array, len, .. } => {
            if !contains_branch_or_let(expr) {
                out.push(expr.clone());
            }
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(len, out);
        }
        VirExpr::ForallRange { .. } => {}
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => collect_seq_sum_terms(a, out),
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            collect_seq_sum_terms(a, out);
            collect_seq_sum_terms(b, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_seq_sum_terms(c, out);
            collect_seq_sum_terms(t, out);
            collect_seq_sum_terms(e, out);
        }
        VirExpr::Let { val, .. } => {
            collect_seq_sum_terms(val, out);
        }
        VirExpr::Select { array, index } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(index, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(index, out);
            collect_seq_sum_terms(value, out);
        }
        VirExpr::CountBool { array, len, .. } => {
            collect_seq_sum_terms(array, out);
            collect_seq_sum_terms(len, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_seq_sum_terms(base, out);
            for (_, v) in updates {
                collect_seq_sum_terms(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_seq_sum_terms(v, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_seq_sum_terms(a, out);
            }
        }
        _ => {}
    }
}

fn collect_forall_ground_terms(
    expr: &VirExpr,
    bool_vars: &HashSet<String>,
    seen: &mut HashSet<VirExpr>,
    out: &mut Vec<VirExpr>,
) {
    match expr {
        VirExpr::ForallRange { .. } => {}
        VirExpr::Select { array, index } => {
            if !contains_branch_or_let(index) && !is_bool_expr(index, bool_vars)
                && seen.insert((**index).clone()) {
                    out.push((**index).clone());
                }
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(index, bool_vars, seen, out);
        }
        VirExpr::Store {
            array,
            index,
            value,
        } => {
            if !contains_branch_or_let(index) && !is_bool_expr(index, bool_vars)
                && seen.insert((**index).clone()) {
                    out.push((**index).clone());
                }
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(index, bool_vars, seen, out);
            collect_forall_ground_terms(value, bool_vars, seen, out);
        }
        VirExpr::Var(v) if v.starts_with("__sk_") => {
            if seen.insert(expr.clone()) {
                out.push(expr.clone());
            }
        }
        VirExpr::Neg(a)
        | VirExpr::Not(a)
        | VirExpr::Field { base: a, .. }
        | VirExpr::IsVariant { expr: a, .. }
        | VirExpr::CtorArg { expr: a, .. } => {
            collect_forall_ground_terms(a, bool_vars, seen, out);
        }
        VirExpr::Add(a, b)
        | VirExpr::Sub(a, b)
        | VirExpr::Mul(a, b)
        | VirExpr::TDiv(a, b)
        | VirExpr::TMod(a, b)
        | VirExpr::BitAnd(a, b)
        | VirExpr::BitOr(a, b)
        | VirExpr::BitXor(a, b)
        | VirExpr::Shl(a, b)
        | VirExpr::Shr(a, b)
        | VirExpr::Eq(a, b)
        | VirExpr::Ne(a, b)
        | VirExpr::Lt(a, b)
        | VirExpr::Le(a, b)
        | VirExpr::Gt(a, b)
        | VirExpr::Ge(a, b)
        | VirExpr::And(a, b)
        | VirExpr::Or(a, b)
        | VirExpr::Implies(a, b) => {
            collect_forall_ground_terms(a, bool_vars, seen, out);
            collect_forall_ground_terms(b, bool_vars, seen, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_forall_ground_terms(c, bool_vars, seen, out);
            collect_forall_ground_terms(t, bool_vars, seen, out);
            collect_forall_ground_terms(e, bool_vars, seen, out);
        }
        VirExpr::Let { val, .. } => {
            collect_forall_ground_terms(val, bool_vars, seen, out);
        }
        VirExpr::StructUpdate { base, updates } => {
            collect_forall_ground_terms(base, bool_vars, seen, out);
            for (_, v) in updates {
                collect_forall_ground_terms(v, bool_vars, seen, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_forall_ground_terms(v, bool_vars, seen, out);
            }
        }
        VirExpr::Ctor { args, .. } | VirExpr::FnCall { args, .. } => {
            for a in args {
                collect_forall_ground_terms(a, bool_vars, seen, out);
            }
        }
        VirExpr::CountBool { array, len, .. } | VirExpr::SeqSum { array, len, .. } => {
            collect_forall_ground_terms(array, bool_vars, seen, out);
            collect_forall_ground_terms(len, bool_vars, seen, out);
        }
        _ => {}
    }
}

/// Collect additive terms (`Add`/`Sub`/`Neg`/`Int * term`) and cancel identical subterms
/// (so `(lo - lo + 1)` -> `1` and `(lo + lo)` -> `2 * lo`).
fn simplify_additive_sum(expr: VirExpr) -> VirExpr {
    if contains_branch_or_let(&expr) {
        return expr;
    }
    let mut constant = BigInt::zero();
    let mut terms: Vec<(VirExpr, BigInt)> = Vec::new();
    collect_add_terms(&expr, &BigInt::one(), &mut constant, &mut terms);

    // Combine matching syntactic terms
    let mut combined: Vec<(VirExpr, BigInt)> = Vec::new();
    for (t, c) in terms {
        if let Some((_, existing)) = combined.iter_mut().find(|(et, _)| *et == t) {
            *existing = &*existing + &c;
        } else {
            combined.push((t, c));
        }
    }
    combined.retain(|(_, c)| !c.is_zero());

    let mut result: Option<VirExpr> = None;
    for (t, c) in combined {
        let piece = if c.is_one() {
            t
        } else if c == BigInt::from_i64(-1) {
            VirExpr::Neg(Box::new(t))
        } else {
            VirExpr::mul(VirExpr::Int(c), t)
        };
        result = Some(match result {
            None => piece,
            Some(acc) => VirExpr::add(acc, piece),
        });
    }
    if !constant.is_zero() {
        result = Some(match result {
            None => VirExpr::Int(constant),
            Some(acc) => VirExpr::add(acc, VirExpr::Int(constant)),
        });
    }
    result.unwrap_or_else(|| VirExpr::Int(BigInt::zero()))
}

fn collect_add_terms(
    e: &VirExpr,
    scale: &BigInt,
    constant: &mut BigInt,
    terms: &mut Vec<(VirExpr, BigInt)>,
) {
    match e {
        VirExpr::Int(n) => {
            *constant = &*constant + &(n * scale);
        }
        VirExpr::Add(a, b) => {
            collect_add_terms(a, scale, constant, terms);
            collect_add_terms(b, scale, constant, terms);
        }
        VirExpr::Sub(a, b) => {
            collect_add_terms(a, scale, constant, terms);
            collect_add_terms(b, &(-scale), constant, terms);
        }
        VirExpr::Neg(a) => {
            collect_add_terms(a, &(-scale), constant, terms);
        }
        VirExpr::Mul(a, b) => match (a.as_ref(), b.as_ref()) {
            (VirExpr::Int(k), other) | (other, VirExpr::Int(k)) => {
                collect_add_terms(other, &(k * scale), constant, terms);
            }
            _ => terms.push((e.clone(), scale.clone())),
        },
        _ => terms.push((e.clone(), scale.clone())),
    }
}

enum FlatCheck {
    Unsat,
    Sat(HashMap<String, BigInt>),
    Unknown(String),
}

#[derive(Debug, Clone)]
struct UfApp {
    func: String,
    args: Vec<LinExpr>,
    res: usize,
}

struct TheoryBuilder {
    var_ids: HashMap<String, usize>,
    var_names: Vec<String>,
    div_mod_map: HashMap<(LinExpr, LinExpr), (usize, usize)>,
    div_mod_terms: Vec<DivModTerm>,
    mul_map: HashMap<(LinExpr, LinExpr), usize>,
    mul_terms: Vec<MulTerm>,
    bit_map: HashMap<(BitOp, LinExpr, LinExpr), usize>,
    bit_terms: Vec<BitwiseTerm>,
    call_map: HashMap<(String, Vec<LinExpr>), usize>,
    uf_apps: Vec<UfApp>,
    tag_ids: HashMap<String, i64>,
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

    fn intern_div_mod(&mut self, num: LinExpr, den: LinExpr) -> (usize, usize) {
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

fn check_flat_conjunction(atoms: &[&VirExpr], lp_only_prune: bool) -> FlatCheck {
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

fn lin_implies_ge(lia: &LiaSolver, expr: &LinExpr, bound: &BigInt) -> bool {
    // expr >= bound  <=>  -expr <= -bound
    let neg = expr.neg();
    // -expr <= -bound  <=>  sum(-c_i * x_i) <= -bound + expr.constant
    lia.lp_implies_le(&neg.to_terms_vec(), &expr.constant - bound)
}

fn lin_implies_le(lia: &LiaSolver, expr: &LinExpr, bound: &BigInt) -> bool {
    // expr <= bound  <=>  sum(c_i * x_i) <= bound - expr.constant
    lia.lp_implies_le(&expr.to_terms_vec(), bound - &expr.constant)
}

fn lin_bounds(lia: &LiaSolver, expr: &LinExpr) -> (Option<BigInt>, Option<BigInt>) {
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

fn add_lin_le(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr) {
    let diff = lhs.sub(rhs);
    lia.add_le(&diff.to_terms_vec(), -&diff.constant);
}

fn add_lin_ge(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr) {
    add_lin_le(lia, rhs, lhs);
}

fn add_lin_le_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_les: &mut Vec<LinExpr>) {
    let diff = lhs.sub(rhs);
    lia.add_le(&diff.to_terms_vec(), -&diff.constant);
    out_les.push(diff);
}

fn add_lin_ge_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_les: &mut Vec<LinExpr>) {
    add_lin_le_rec(lia, rhs, lhs, out_les);
}

fn add_lin_eq_rec(lia: &mut LiaSolver, lhs: &LinExpr, rhs: &LinExpr, out_eqs: &mut Vec<LinExpr>) {
    let diff = lhs.sub(rhs);
    lia.add_eq(&diff.to_terms_vec(), -&diff.constant);
    out_eqs.push(diff);
}

fn apply_theory_axioms(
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
fn apply_modular_and_elim_tightening(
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

fn apply_eager_congruence(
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

fn solve_lia_with_lazy_splits(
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

fn build_counterexample(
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

fn resolve_var_cex(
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

pub fn format_counterexample(cex: &[(String, String)]) -> String {
    cex.iter()
        .map(|(k, v)| format!("{k} = {v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl fmt::Display for ProofResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProofResult::Proved { branches } => {
                write!(f, "PROVED ({branches} branch{})", if *branches == 1 { "" } else { "es" })
            }
            ProofResult::Failed {
                reason,
                counterexample,
            } => {
                write!(f, "FAILED: {reason}")?;
                if let Some(cex) = counterexample {
                    write!(f, " [counterexample: {}]", format_counterexample(cex))?;
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vir::ObligationKind;
    use demantoid_ast::Span;

    fn empty_module() -> VirModule {
        VirModule {
            name: "Test".to_string(),
            functions: HashMap::new(),
            obligations: Vec::new(),
        }
    }

    fn make_ob(
        params: Vec<(&str, VirType)>,
        assumptions: Vec<VirExpr>,
        goal: VirExpr,
    ) -> VirObligation {
        VirObligation {
            name: "test_ob".to_string(),
            fn_name: "test_fn".to_string(),
            kind: ObligationKind::Ensures,
            span: Span::new(0, 0),
            params: params.into_iter().map(|(n, t)| (n.to_string(), t)).collect(),
            assumptions,
            goal,
        }
    }

    #[test]
    fn soundness_bitwise_and_shr_do_not_collide_with_simplex_slacks() {
        // Regression test: previously, multi-var constraints allocated slack IDs >= N in LiaSolver,
        // and then BitAnd (x & 255) / Shr (x >> 1) interned div_mod q/r at IDs N, N+1, colliding
        // with those slacks and falsely proving `y == 0`!
        let m = empty_module();

        // Case 1: BitAnd mask alongside multi-var linear constraints
        let false_ob_and = make_ob(
            vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
            vec![
                VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
                VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
                VirExpr::le(
                    VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                    VirExpr::int(10),
                ),
                VirExpr::eq(
                    VirExpr::Var("z".into()),
                    VirExpr::BitAnd(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(255))),
                ),
            ],
            VirExpr::eq(VirExpr::Var("y".into()), VirExpr::int(0)),
        );
        assert!(
            matches!(prove_obligation(&m, &false_ob_and), ProofResult::Failed { .. }),
            "must NOT prove false theorem y == 0 when x + y <= 10 and z == (x & 255)"
        );

        // Case 2: Shr alongside multi-var linear constraints
        let false_ob_shr = make_ob(
            vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
            vec![
                VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
                VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
                VirExpr::le(
                    VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                    VirExpr::int(10),
                ),
                VirExpr::eq(
                    VirExpr::Var("z".into()),
                    VirExpr::Shr(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(1))),
                ),
            ],
            VirExpr::eq(VirExpr::Var("y".into()), VirExpr::int(0)),
        );
        assert!(
            matches!(prove_obligation(&m, &false_ob_shr), ProofResult::Failed { .. }),
            "must NOT prove false theorem y == 0 when x + y <= 10 and z == (x >> 1)"
        );

        // Valid theorem with same setup MUST still be proved
        let valid_ob = make_ob(
            vec![("x", VirType::Int), ("y", VirType::Int), ("z", VirType::Int)],
            vec![
                VirExpr::ge(VirExpr::Var("x".into()), VirExpr::int(0)),
                VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
                VirExpr::le(
                    VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("y".into())),
                    VirExpr::int(10),
                ),
                VirExpr::eq(
                    VirExpr::Var("z".into()),
                    VirExpr::BitAnd(Box::new(VirExpr::Var("x".into())), Box::new(VirExpr::int(255))),
                ),
            ],
            VirExpr::eq(
                VirExpr::Var("z".into()),
                VirExpr::tmod(VirExpr::Var("x".into()), VirExpr::int(256)),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &valid_ob),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_fncall_summary_not_hoisted_out_of_untaken_branch_or_let() {
        // helper(a): requires a > 0, ensures res >= 1 && res <= a (no pure_body -> uses summary)
        let mut m = empty_module();
        m.functions.insert(
            "helper".to_string(),
            VirFnSummary {
                name: "helper".to_string(),
                params: vec![("a".to_string(), VirType::Int)],
                ret_binding: "res".to_string(),
                ret_ty: VirType::Int,
                has_mut_params: false,
                param_refinements: Vec::new(),
                requires: vec![VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0))],
                ensures: vec![VirExpr::and(
                    VirExpr::ge(VirExpr::Var("res".into()), VirExpr::int(1)),
                    VirExpr::le(VirExpr::Var("res".into()), VirExpr::Var("a".into())),
                )],
                pure_body: None,
            },
        );

        // False theorem: `let r = if a > 0 then helper(a) else 0; r >= 1`
        // (When a <= 0, r == 0; hoisting `1 <= helper(a) <= a` unconditionally made a <= 0 UNSAT!)
        let call_a = VirExpr::FnCall {
            name: "helper".to_string(),
            args: vec![VirExpr::Var("a".into())],
        };
        let ite_expr = VirExpr::ite(
            VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0)),
            call_a.clone(),
            VirExpr::int(0),
        );
        let false_ob = make_ob(
            vec![("a", VirType::Int)],
            vec![],
            VirExpr::ge(ite_expr.clone(), VirExpr::int(1)),
        );
        assert!(
            matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
            "must NOT prove false postcondition on untaken else branch"
        );

        // False theorem: dead branch `if false then helper(a) else 0` must NOT force `a > 0`
        let dead_branch_ob = make_ob(
            vec![("a", VirType::Int)],
            vec![VirExpr::eq(
                VirExpr::ite(VirExpr::Bool(false), call_a.clone(), VirExpr::int(0)),
                VirExpr::int(0),
            )],
            VirExpr::gt(VirExpr::Var("a".into()), VirExpr::int(0)),
        );
        assert!(
            matches!(prove_obligation(&m, &dead_branch_ob), ProofResult::Failed { .. }),
            "must NOT hoist summary from dead if-false branch"
        );

        // Valid theorem: `if a > 0 then helper(a) else 0` is always >= 0
        let valid_ob = make_ob(
            vec![("a", VirType::Int)],
            vec![],
            VirExpr::ge(ite_expr, VirExpr::int(0)),
        );
        assert!(matches!(
            prove_obligation(&m, &valid_ob),
            ProofResult::Proved { .. }
        ));

        // Scoped Let with shadowing: outer `a < 0`, inner `let a = y + 1; helper(a) >= 1` where `y >= 0`.
        // Must NOT confuse inner `a` with outer `a` (which would falsely prove `false`),
        // AND must prove `helper(a) >= 1`!
        let let_false_ob = make_ob(
            vec![("a", VirType::Int), ("y", VirType::Int)],
            vec![
                VirExpr::lt(VirExpr::Var("a".into()), VirExpr::int(0)),
                VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
            ],
            VirExpr::Let {
                name: "a".to_string(),
                val: Box::new(VirExpr::add(VirExpr::Var("y".into()), VirExpr::int(1))),
                body: Box::new(VirExpr::eq(call_a.clone(), VirExpr::int(999))),
            },
        );
        assert!(
            matches!(prove_obligation(&m, &let_false_ob), ProofResult::Failed { .. }),
            "must NOT falsely prove helper(a) == 999 under shadowed let"
        );

        let let_valid_ob = make_ob(
            vec![("a", VirType::Int), ("y", VirType::Int)],
            vec![
                VirExpr::lt(VirExpr::Var("a".into()), VirExpr::int(0)),
                VirExpr::ge(VirExpr::Var("y".into()), VirExpr::int(0)),
            ],
            VirExpr::Let {
                name: "a".to_string(),
                val: Box::new(VirExpr::add(VirExpr::Var("y".into()), VirExpr::int(1))),
                body: Box::new(VirExpr::ge(call_a, VirExpr::int(1))),
            },
        );
        assert!(matches!(
            prove_obligation(&m, &let_valid_ob),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_ite_splitting_respects_let_scope() {
        let m = empty_module();
        // Outer `x < 0`, `a == 5`, `!flag`.
        // Assumption: `flag || (let x = a + 1; res == (if x > 0 then 1 else 2))`
        // Inner `x = 6 > 0`, so `res == 1` (NOT `res == 2`).
        let inner_let = VirExpr::Let {
            name: "x".to_string(),
            val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
            body: Box::new(VirExpr::eq(
                VirExpr::Var("res".into()),
                VirExpr::ite(
                    VirExpr::gt(VirExpr::Var("x".into()), VirExpr::int(0)),
                    VirExpr::int(1),
                    VirExpr::int(2),
                ),
            )),
        };
        let base_assumptions = vec![
            VirExpr::lt(VirExpr::Var("x".into()), VirExpr::int(0)),
            VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(5)),
            VirExpr::not(VirExpr::Var("flag".into())),
            VirExpr::or(VirExpr::Var("flag".into()), inner_let),
        ];

        let false_ob = make_ob(
            vec![
                ("x", VirType::Int),
                ("a", VirType::Int),
                ("res", VirType::Int),
                ("flag", VirType::Bool),
            ],
            base_assumptions.clone(),
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
        );
        assert!(
            matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
            "must NOT escape Let scope during Ite splitting and prove res == 2"
        );

        let valid_ob = make_ob(
            vec![
                ("x", VirType::Int),
                ("a", VirType::Int),
                ("res", VirType::Int),
                ("flag", VirType::Bool),
            ],
            base_assumptions,
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
        );
        assert!(matches!(
            prove_obligation(&m, &valid_ob),
            ProofResult::Proved { .. }
        ));

        // Also test `Let` directly inside an `Ite` condition with shadowing outer `x < 0`
        let ite_cond_let = VirExpr::ite(
            VirExpr::Let {
                name: "x".to_string(),
                val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
                body: Box::new(VirExpr::gt(VirExpr::Var("x".into()), VirExpr::int(0))),
            },
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
        );
        let cond_assumptions = vec![
            VirExpr::lt(VirExpr::Var("x".into()), VirExpr::int(0)),
            VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(5)),
            ite_cond_let,
        ];
        let cond_false_ob = make_ob(
            vec![("x", VirType::Int), ("a", VirType::Int), ("res", VirType::Int)],
            cond_assumptions.clone(),
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(2)),
        );
        assert!(
            matches!(prove_obligation(&m, &cond_false_ob), ProofResult::Failed { .. }),
            "must NOT escape Let inside Ite condition and prove res == 2"
        );
        let cond_valid_ob = make_ob(
            vec![("x", VirType::Int), ("a", VirType::Int), ("res", VirType::Int)],
            cond_assumptions,
            VirExpr::eq(VirExpr::Var("res".into()), VirExpr::int(1)),
        );
        assert!(matches!(
            prove_obligation(&m, &cond_valid_ob),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn bool_shadowing_and_uninterpreted_predicate_contradiction() {
        let m = empty_module();
        // Bool param `b` shadowed by `let b = x + 1; b == x + 1` (int, not bool!)
        let ob = make_ob(
            vec![("b", VirType::Bool), ("x", VirType::Int)],
            vec![VirExpr::Var("b".into())],
            VirExpr::Let {
                name: "b".to_string(),
                val: Box::new(VirExpr::add(VirExpr::Var("x".into()), VirExpr::int(1))),
                body: Box::new(VirExpr::eq(
                    VirExpr::Var("b".into()),
                    VirExpr::add(VirExpr::Var("x".into()), VirExpr::int(1)),
                )),
            },
        );
        assert!(matches!(
            prove_obligation(&m, &ob),
            ProofResult::Proved { .. }
        ));

        // Uninterpreted boolean predicate `p(x)` assumed true proves `p(x)`
        let pred = VirExpr::FnCall {
            name: "p".to_string(),
            args: vec![VirExpr::Var("x".into())],
        };
        let pred_ob = make_ob(vec![("x", VirType::Int)], vec![pred.clone()], pred);
        assert!(matches!(
            prove_obligation(&m, &pred_ob),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_capture_avoiding_substitution_in_let_and_unfold() {
        let mut m = empty_module();
        // `let a = x; (let x = 1; a == 1)` with `x == 5` must be FALSE (outer x is 5, not 1)!
        let cap_expr = VirExpr::Let {
            name: "a".to_string(),
            val: Box::new(VirExpr::Var("x".into())),
            body: Box::new(VirExpr::Let {
                name: "x".to_string(),
                val: Box::new(VirExpr::int(1)),
                body: Box::new(VirExpr::eq(VirExpr::Var("a".into()), VirExpr::int(1))),
            }),
        };
        let false_ob = make_ob(
            vec![("x", VirType::Int)],
            vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
            cap_expr,
        );
        assert!(
            matches!(prove_obligation(&m, &false_ob), ProofResult::Failed { .. }),
            "variable capture must NOT prove 5 == 1"
        );

        // Unfolding `helper(a, b) = (let x = a + 1; x + b)` with `helper(10, x)` and `x == 5`:
        // Result is 11 + 5 = 16, NOT 11 + 11 = 22!
        m.functions.insert(
            "helper".to_string(),
            VirFnSummary {
                name: "helper".to_string(),
                params: vec![
                    ("a".to_string(), VirType::Int),
                    ("b".to_string(), VirType::Int),
                ],
                ret_binding: "res".to_string(),
                ret_ty: VirType::Int,
                has_mut_params: false,
                param_refinements: Vec::new(),
                requires: Vec::new(),
                ensures: Vec::new(),
                pure_body: Some(VirExpr::Let {
                    name: "x".to_string(),
                    val: Box::new(VirExpr::add(VirExpr::Var("a".into()), VirExpr::int(1))),
                    body: Box::new(VirExpr::add(VirExpr::Var("x".into()), VirExpr::Var("b".into()))),
                }),
            },
        );
        let call = VirExpr::FnCall {
            name: "helper".to_string(),
            args: vec![VirExpr::int(10), VirExpr::Var("x".into())],
        };
        let false_unfold = make_ob(
            vec![("x", VirType::Int)],
            vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
            VirExpr::eq(call.clone(), VirExpr::int(22)),
        );
        assert!(
            matches!(prove_obligation(&m, &false_unfold), ProofResult::Failed { .. }),
            "unfolding must NOT capture caller variable x"
        );
        let valid_unfold = make_ob(
            vec![("x", VirType::Int)],
            vec![VirExpr::eq(VirExpr::Var("x".into()), VirExpr::int(5))],
            VirExpr::eq(call, VirExpr::int(16)),
        );
        assert!(matches!(
            prove_obligation(&m, &valid_unfold),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_opaque_pure_body_and_contract_do_not_equate_distinct_calls() {
        let mut m = empty_module();
        // Function whose pure_body contains an Opaque node
        m.functions.insert(
            "lookup".to_string(),
            VirFnSummary {
                name: "lookup".to_string(),
                params: vec![("i".to_string(), VirType::Int)],
                ret_binding: "res".to_string(),
                ret_ty: VirType::Int,
                has_mut_params: false,
                param_refinements: Vec::new(),
                requires: Vec::new(),
                ensures: vec![VirExpr::eq(
                    VirExpr::Var("res".into()),
                    VirExpr::Opaque("arr_elem_0".into()),
                )],
                pure_body: Some(VirExpr::Opaque("arr_elem_0".into())),
            },
        );

        let c1 = VirExpr::FnCall {
            name: "lookup".to_string(),
            args: vec![VirExpr::int(1)],
        };
        let c2 = VirExpr::FnCall {
            name: "lookup".to_string(),
            args: vec![VirExpr::int(2)],
        };

        let false_eq = make_ob(vec![], vec![], VirExpr::eq(c1.clone(), c2));
        assert!(
            matches!(prove_obligation(&m, &false_eq), ProofResult::Failed { .. }),
            "must NOT prove lookup(1) == lookup(2) for opaque function"
        );

        let valid_refl = make_ob(vec![], vec![], VirExpr::eq(c1.clone(), c1));
        assert!(matches!(
            prove_obligation(&m, &valid_refl),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_shl_constant_folding_checks_i64_overflow() {
        let m = empty_module();
        // `1 << 63` wraps to i64::MIN (< 0) in signed 64-bit arithmetic; must NOT prove > 0!
        let false_shl_63 = make_ob(
            vec![],
            vec![],
            VirExpr::gt(
                VirExpr::Shl(Box::new(VirExpr::int(1)), Box::new(VirExpr::int(63))),
                VirExpr::int(0),
            ),
        );
        assert!(
            matches!(prove_obligation(&m, &false_shl_63), ProofResult::Failed { .. }),
            "must NOT fold 1 << 63 as positive 2^63"
        );

        // `2 << 63` overflows even u64; must NOT prove > 0!
        let false_shl_u64 = make_ob(
            vec![],
            vec![],
            VirExpr::gt(
                VirExpr::Shl(Box::new(VirExpr::int(2)), Box::new(VirExpr::int(63))),
                VirExpr::int(0),
            ),
        );
        assert!(
            matches!(prove_obligation(&m, &false_shl_u64), ProofResult::Failed { .. }),
            "must NOT fold 2 << 63 as positive 2^64"
        );

        // Safe shifts within i64::MAX must still fold and prove
        let valid_shl = make_ob(
            vec![],
            vec![],
            VirExpr::and(
                VirExpr::eq(
                    VirExpr::Shl(Box::new(VirExpr::int(3)), Box::new(VirExpr::int(2))),
                    VirExpr::int(12),
                ),
                VirExpr::eq(
                    VirExpr::Shl(Box::new(VirExpr::int(5)), Box::new(VirExpr::int(0))),
                    VirExpr::int(5),
                ),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &valid_shl),
            ProofResult::Proved { .. }
        ));
    }

    #[test]
    fn soundness_adt_constructors_tags_and_payloads() {
        let m = empty_module();

        // Negative: Some(v) == None MUST fail
        let some_eq_none = make_ob(
            vec![("v", VirType::Int)],
            vec![],
            VirExpr::eq(
                VirExpr::ctor("Some", vec![VirExpr::Var("v".into())]),
                VirExpr::ctor("None", vec![]),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &some_eq_none),
            ProofResult::Failed { .. }
        ));

        // Positive: Some(v) != None MUST prove
        let some_ne_none = make_ob(
            vec![("v", VirType::Int)],
            vec![],
            VirExpr::ne(
                VirExpr::ctor("Some", vec![VirExpr::Var("v".into())]),
                VirExpr::ctor("None", vec![]),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &some_ne_none),
            ProofResult::Proved { .. }
        ));

        // Symbolic Option: r == Some(5) ==> is_Some(r) && arg_Some_0(r) == 5
        let sym_ok = make_ob(
            vec![("r", VirType::Int)],
            vec![VirExpr::eq(
                VirExpr::Var("r".into()),
                VirExpr::ctor("Some", vec![VirExpr::int(5)]),
            )],
            VirExpr::and(
                VirExpr::is_variant(VirExpr::Var("r".into()), "Some"),
                VirExpr::eq(
                    VirExpr::ctor_arg(VirExpr::Var("r".into()), "Some", 0),
                    VirExpr::int(5),
                ),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &sym_ok),
            ProofResult::Proved { .. }
        ));

        // Negative: symbolic Option r == Some(5) MUST NOT prove arg == 6 or is_None(r)
        let sym_bad_arg = make_ob(
            vec![("r", VirType::Int)],
            vec![VirExpr::eq(
                VirExpr::Var("r".into()),
                VirExpr::ctor("Some", vec![VirExpr::int(5)]),
            )],
            VirExpr::eq(
                VirExpr::ctor_arg(VirExpr::Var("r".into()), "Some", 0),
                VirExpr::int(6),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &sym_bad_arg),
            ProofResult::Failed { .. }
        ));

        let sym_bad_tag = make_ob(
            vec![("r", VirType::Int)],
            vec![VirExpr::eq(
                VirExpr::Var("r".into()),
                VirExpr::ctor("Some", vec![VirExpr::int(5)]),
            )],
            VirExpr::is_variant(VirExpr::Var("r".into()), "None"),
        );
        assert!(matches!(
            prove_obligation(&m, &sym_bad_tag),
            ProofResult::Failed { .. }
        ));
    }

    #[test]
    fn soundness_array_row_and_congruence() {
        let m = empty_module();
        let a = VirExpr::Var("a".into());
        let i = VirExpr::Var("i".into());
        let j = VirExpr::Var("j".into());
        let v = VirExpr::Var("v".into());

        // Positive ROW same-index: select(store(a, i, v), i) == v
        let row_same = make_ob(
            vec![("i", VirType::Int), ("v", VirType::Int)],
            vec![],
            VirExpr::eq(
                VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), i.clone()),
                v.clone(),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &row_same),
            ProofResult::Proved { .. }
        ));

        // Positive ROW distinct-index: i != j ==> select(store(a, i, v), j) == select(a, j)
        let row_diff_ok = make_ob(
            vec![("i", VirType::Int), ("j", VirType::Int), ("v", VirType::Int)],
            vec![VirExpr::ne(i.clone(), j.clone())],
            VirExpr::eq(
                VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), j.clone()),
                VirExpr::select(a.clone(), j.clone()),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &row_diff_ok),
            ProofResult::Proved { .. }
        ));

        // Negative ROW without i != j: select(store(a, i, v), j) == select(a, j) MUST FAIL
        let row_diff_bad = make_ob(
            vec![("i", VirType::Int), ("j", VirType::Int), ("v", VirType::Int)],
            vec![],
            VirExpr::eq(
                VirExpr::select(VirExpr::store(a.clone(), i.clone(), v.clone()), j.clone()),
                VirExpr::select(a.clone(), j.clone()),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &row_diff_bad),
            ProofResult::Failed { .. }
        ));

        // Positive congruence: i == j ==> select(a, i) == select(a, j)
        let cong_ok = make_ob(
            vec![("i", VirType::Int), ("j", VirType::Int)],
            vec![VirExpr::eq(i.clone(), j.clone())],
            VirExpr::eq(VirExpr::select(a.clone(), i.clone()), VirExpr::select(a.clone(), j.clone())),
        );
        assert!(matches!(
            prove_obligation(&m, &cong_ok),
            ProofResult::Proved { .. }
        ));

        // Negative congruence: without i == j, select(a, i) == select(a, j) MUST FAIL
        let cong_bad = make_ob(
            vec![("i", VirType::Int), ("j", VirType::Int)],
            vec![],
            VirExpr::eq(VirExpr::select(a.clone(), i), VirExpr::select(a, j)),
        );
        assert!(matches!(
            prove_obligation(&m, &cong_bad),
            ProofResult::Failed { .. }
        ));
    }

    #[test]
    fn soundness_forall_range_and_count_bool_axioms() {
        let m = empty_module();
        let a = VirExpr::Var("a".into());
        let i = VirExpr::Var("i".into());
        let j = VirExpr::Var("j".into());
        let cap = VirExpr::Var("cap".into());

        // Positive: step extension `(forall k in 0..i: a[k]) && a[i] && 0 <= i ==> forall k in 0..(i+1): a[k]`
        let fa_i = VirExpr::ForallRange {
            var: "k".into(),
            lo: Box::new(VirExpr::int(0)),
            hi: Box::new(i.clone()),
            body: Box::new(VirExpr::select(a.clone(), VirExpr::Var("k".into()))),
        };
        let fa_i1 = VirExpr::ForallRange {
            var: "k".into(),
            lo: Box::new(VirExpr::int(0)),
            hi: Box::new(VirExpr::add(i.clone(), VirExpr::int(1))),
            body: Box::new(VirExpr::select(a.clone(), VirExpr::Var("k".into()))),
        };
        let step_ok = make_ob(
            vec![("i", VirType::Int)],
            vec![
                VirExpr::le(VirExpr::int(0), i.clone()),
                fa_i.clone(),
                VirExpr::select(a.clone(), i.clone()),
            ],
            fa_i1.clone(),
        );
        assert!(matches!(
            prove_obligation(&m, &step_ok),
            ProofResult::Proved { .. }
        ));

        // Negative: step extension WITHOUT a[i] MUST FAIL
        let step_bad = make_ob(
            vec![("i", VirType::Int)],
            vec![VirExpr::le(VirExpr::int(0), i.clone()), fa_i.clone()],
            fa_i1,
        );
        assert!(matches!(
            prove_obligation(&m, &step_bad),
            ProofResult::Failed { .. }
        ));

        // Negative: storing false at j < i violates forall k in 0..i: store(a, j, false)[k]
        let fa_stored = VirExpr::ForallRange {
            var: "k".into(),
            lo: Box::new(VirExpr::int(0)),
            hi: Box::new(i.clone()),
            body: Box::new(VirExpr::select(
                VirExpr::store(a.clone(), j.clone(), VirExpr::Bool(false)),
                VirExpr::Var("k".into()),
            )),
        };
        let store_violates = make_ob(
            vec![("i", VirType::Int), ("j", VirType::Int)],
            vec![
                VirExpr::le(VirExpr::int(0), j.clone()),
                VirExpr::lt(j.clone(), i.clone()),
                fa_i,
            ],
            fa_stored,
        );
        assert!(matches!(
            prove_obligation(&m, &store_violates),
            ProofResult::Failed { .. }
        ));

        // Negative: count_bool with out-of-bounds idx MUST NOT apply store-update decrement
        let count_oob_bad = make_ob(
            vec![("i", VirType::Int), ("cap", VirType::Int)],
            vec![
                VirExpr::gt(cap.clone(), VirExpr::int(0)),
                VirExpr::not(VirExpr::select(a.clone(), i.clone())),
            ],
            VirExpr::eq(
                VirExpr::CountBool {
                    array: Box::new(VirExpr::store(a.clone(), i, VirExpr::Bool(true))),
                    len: Box::new(cap.clone()),
                    target: false,
                },
                VirExpr::sub(
                    VirExpr::CountBool {
                        array: Box::new(a),
                        len: Box::new(cap),
                        target: false,
                    },
                    VirExpr::int(1),
                ),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &count_oob_bad),
            ProofResult::Failed { .. }
        ));

        // Negative (Bug #7): `forall k in 0..cap: select(select(cells, k), k)` (diagonal only)
        // MUST NOT match `count_bool(select(cells, k), cap, false) == 0` via variable capture!
        let cells = VirExpr::Var("cells".into());
        let k_free = VirExpr::Var("k".into());
        let cap2 = VirExpr::Var("cap".into());
        let diag_fa = VirExpr::ForallRange {
            var: "k".into(),
            lo: Box::new(VirExpr::int(0)),
            hi: Box::new(cap2.clone()),
            body: Box::new(VirExpr::select(
                VirExpr::select(cells.clone(), VirExpr::Var("k".into())),
                VirExpr::Var("k".into()),
            )),
        };
        let diag_bad = make_ob(
            vec![("k", VirType::Int), ("cap", VirType::Int)],
            vec![
                VirExpr::gt(cap2.clone(), VirExpr::int(1)),
                VirExpr::le(VirExpr::int(0), k_free.clone()),
                VirExpr::lt(k_free.clone(), cap2.clone()),
                diag_fa,
            ],
            VirExpr::eq(
                VirExpr::CountBool {
                    array: Box::new(VirExpr::select(cells, k_free)),
                    len: Box::new(cap2),
                    target: false,
                },
                VirExpr::int(0),
            ),
        );
        assert!(matches!(
            prove_obligation(&m, &diag_bad),
            ProofResult::Failed { .. }
        ));
    }
}
