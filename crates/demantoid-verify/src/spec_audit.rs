use std::fmt::Write as _;

use demantoid_ast::Span;

use crate::human::format_vir_human;
use crate::solver::{format_counterexample, prove_obligation, ProofResult};
use crate::vir::{i64_max, i64_min, ObligationKind, VirExpr, VirFnSpecProfile, VirModule, VirObligation, VirType};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpecAuditKind {
    /// Preconditions (`requires` + parameter refinements/invariants) are unsatisfiable:
    /// any postcondition passes vacuously.
    VacuousRequires,
    /// An `ensures` clause holds for arbitrary unconstrained return values / post-state
    /// regardless of what the function body computes.
    TautologicalEnsures,
}

#[derive(Debug, Clone)]
pub struct SpecAuditFinding {
    pub kind: SpecAuditKind,
    pub fn_name: String,
    pub span: Span,
    pub message: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SpecWitness {
    pub fn_name: String,
    pub probe_label: String,
    pub assignment: String,
}

#[derive(Debug, Clone, Default)]
pub struct SpecAuditReport {
    pub functions_audited: usize,
    pub findings: Vec<SpecAuditFinding>,
    pub witnesses: Vec<SpecWitness>,
}

impl SpecAuditReport {
    pub fn has_vacuous(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.kind == SpecAuditKind::VacuousRequires)
    }

    pub fn format_text(&self) -> String {
        let mut out = String::new();
        writeln!(
            out,
            "Contract Integrity Audit (`--audit-specs`, {} function(s) audited):",
            self.functions_audited
        )
        .unwrap();
        if self.findings.is_empty() {
            writeln!(out, "  findings: none (no vacuous `requires` or tautological `ensures`)")
                .unwrap();
        } else {
            writeln!(out, "  findings: {} issue(s)", self.findings.len()).unwrap();
            for f in &self.findings {
                let tag = match f.kind {
                    SpecAuditKind::VacuousRequires => "VACUOUS_REQUIRES",
                    SpecAuditKind::TautologicalEnsures => "TAUTOLOGICAL_ENSURES",
                };
                match &f.detail {
                    Some(d) => writeln!(out, "    - [{tag}] {}: {} ({d})", f.fn_name, f.message).unwrap(),
                    None => writeln!(out, "    - [{tag}] {}: {}", f.fn_name, f.message).unwrap(),
                }
            }
        }
        if !self.witnesses.is_empty() {
            writeln!(out, "  adversarial contract witnesses (body ignored):").unwrap();
            for w in &self.witnesses {
                writeln!(
                    out,
                    "    - {} [{}]: {}",
                    w.fn_name, w.probe_label, w.assignment
                )
                .unwrap();
            }
        }
        out
    }
}

/// Runs contract-integrity auditing on every verified/total function profile in `vir_mod`:
/// 1. Vacuous `requires` check (unsatisfiable preconditions).
/// 2. Tautological `ensures` check (postcondition holds for arbitrary unconstrained outputs).
/// 3. Adversarial witness synthesis (extreme concrete `(input, output)` pairs permitted by the spec).
pub fn audit_specs(vir_mod: &VirModule) -> SpecAuditReport {
    let mut report = SpecAuditReport {
        functions_audited: vir_mod.spec_profiles.len(),
        findings: Vec::new(),
        witnesses: Vec::new(),
    };

    for profile in &vir_mod.spec_profiles {
        audit_single_fn(vir_mod, profile, &mut report);
    }

    report
}

fn audit_single_fn(
    vir_mod: &VirModule,
    profile: &VirFnSpecProfile,
    report: &mut SpecAuditReport,
) {
    // 1. Vacuity check: can `pre_assumptions` ever be satisfied?
    // If `pre_assumptions => false` is proved, the preconditions are contradictory!
    if profile.has_explicit_requires {
        let vac_ob = VirObligation {
            name: format!("{}_audit_vacuity", profile.fn_name),
            fn_name: profile.fn_name.clone(),
            kind: ObligationKind::Ensures,
            span: profile.span,
            params: profile.params.clone(),
            assumptions: profile.pre_assumptions.clone(),
            goal: VirExpr::Bool(false),
        };
        if matches!(prove_obligation(vir_mod, &vac_ob), ProofResult::Proved { .. }) {
            report.findings.push(SpecAuditFinding {
                kind: SpecAuditKind::VacuousRequires,
                fn_name: profile.fn_name.clone(),
                span: profile.span,
                message: "preconditions (`requires` / parameter refinements) are unsatisfiable; all postconditions pass vacuously".to_string(),
                detail: None,
            });
            // Skip tautology & witness synthesis when preconditions are already impossible.
            return;
        }
    }

    if profile.ensures_clauses.is_empty() {
        return;
    }

    let mut all_params = profile.params.clone();
    all_params.extend(profile.post_params.iter().cloned());

    let mut base_assumptions = profile.pre_assumptions.clone();
    base_assumptions.extend(profile.post_type_bounds.iter().cloned());

    // 2. Tautology check: does any `ensures` clause hold for an arbitrary unconstrained
    // return value and arbitrary post-state `mut` parameters (completely ignoring the body)?
    for (idx, (span, ens_expr)) in profile.ensures_clauses.iter().enumerate() {
        let taut_ob = VirObligation {
            name: format!("{}_audit_tautology_{idx}", profile.fn_name),
            fn_name: profile.fn_name.clone(),
            kind: ObligationKind::Ensures,
            span: *span,
            params: all_params.clone(),
            assumptions: base_assumptions.clone(),
            goal: ens_expr.clone(),
        };
        if matches!(prove_obligation(vir_mod, &taut_ob), ProofResult::Proved { .. }) {
            report.findings.push(SpecAuditFinding {
                kind: SpecAuditKind::TautologicalEnsures,
                fn_name: profile.fn_name.clone(),
                span: *span,
                message: "postcondition is tautological (holds for arbitrary outputs regardless of function body)".to_string(),
                detail: Some(format_vir_human(ens_expr)),
            });
        }
    }

    // 3. Adversarial witness synthesis: find up to 2 concrete extreme `(inputs, outputs)`
    // allowed by `requires && ensures` while completely ignoring the implementation body.
    let mut sat_assumptions = base_assumptions;
    for (_, ens_expr) in &profile.ensures_clauses {
        sat_assumptions.push(ens_expr.clone());
    }

    let mut seen_assignments: Vec<String> = Vec::new();
    let max_witnesses = 2usize;

    let mut found_any = false;
    let mut try_probe = |label: &str, goal: VirExpr| {
        if seen_assignments.len() >= max_witnesses {
            return;
        }
        let ob = VirObligation {
            name: format!("{}_audit_witness_{label}", profile.fn_name),
            fn_name: profile.fn_name.clone(),
            kind: ObligationKind::Ensures,
            span: profile.span,
            params: all_params.clone(),
            assumptions: sat_assumptions.clone(),
            goal,
        };
        if let ProofResult::Failed {
            counterexample: Some(cex),
            ..
        } = prove_obligation(vir_mod, &ob)
        {
            if !cex.is_empty() {
                let formatted = format_counterexample(&cex);
                if !seen_assignments.contains(&formatted) {
                    seen_assignments.push(formatted.clone());
                    found_any = true;
                    report.witnesses.push(SpecWitness {
                        fn_name: profile.fn_name.clone(),
                        probe_label: label.to_string(),
                        assignment: formatted,
                    });
                }
            }
        }
    };

    if matches!(profile.ret_ty, VirType::Int) {
        let ret_var = VirExpr::Var(profile.ret_binding.clone());
        // Probe extreme / boundary outputs allowed by the contract
        try_probe("zero_output", VirExpr::ne(ret_var.clone(), VirExpr::int(0)));
        try_probe(
            "max_i64_output",
            VirExpr::ne(ret_var.clone(), VirExpr::Int(i64_max())),
        );
        try_probe("large_output", VirExpr::ne(ret_var.clone(), VirExpr::int(1_000_000)));
        try_probe(
            "min_i64_output",
            VirExpr::ne(ret_var.clone(), VirExpr::Int(i64_min())),
        );
        try_probe("neg_one_output", VirExpr::ne(ret_var, VirExpr::int(-1)));
    }
    try_probe("any_allowed", VirExpr::Bool(false));
    let _ = found_any;
}
