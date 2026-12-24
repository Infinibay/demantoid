mod expr_ops;
mod lia_check;
mod prover;
mod simplify;
mod theory;
mod unfold;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use crate::bigint::BigInt;
use crate::simplex::{LiaResult, LiaSolver, LpResult};
use crate::vir::{i64_max, VirExpr, VirFnSummary, VirModule, VirObligation, VirType};

use expr_ops::*;
use lia_check::*;
use prover::*;
pub use simplify::simplify;
use simplify::*;
use theory::*;
use unfold::*;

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

