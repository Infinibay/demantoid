mod audit;
pub mod bigint;
pub mod human;
pub mod simplex;
pub mod solver;
pub mod spec_audit;
mod specs_hash;
pub mod vir;

#[cfg(test)]
mod tests;

use std::collections::{BTreeSet, VecDeque};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, UNIX_EPOCH};

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::human::{collect_opaque_reasons, format_vir_human};
use crate::solver::{format_counterexample, prove_obligation, ProofResult};
use crate::vir::{ObligationKind, VirExpr, VirLowerer, VirObligation};

pub use crate::audit::{audit_program, AuditEntry, AuditReport, Capability, ModuleCapabilities};
pub use crate::spec_audit::{
    audit_specs, SpecAuditFinding, SpecAuditKind, SpecAuditReport, SpecWitness,
};
pub use crate::specs_hash::{compute_specs_hash, compute_specs_hash_checked};

#[derive(Debug, Clone)]
pub struct VerifyOptions {
    pub emit_cert_dir: Option<PathBuf>,
    pub run_verifier: bool,
    pub suggest: bool,
    pub audit_specs: bool,
    /// When true, prove obligations across all loaded non-stdlib project modules
    /// instead of only the root file.
    pub all_modules: bool,
    /// Optional `.dm-cache/` directory for sound per-obligation proof caching.
    pub cache_dir: Option<PathBuf>,
}

impl Default for VerifyOptions {
    fn default() -> Self {
        Self {
            emit_cert_dir: None,
            run_verifier: true,
            suggest: false,
            audit_specs: false,
            all_modules: false,
            cache_dir: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    pub module: String,
    pub theorems_generated: usize,
    pub theorems_proved: usize,
    pub certificate: String,
    pub verified: bool,
    pub audit: AuditReport,
    pub spec_audit: Option<SpecAuditReport>,
}

impl VerifyOutcome {
    pub fn is_verified(&self) -> bool {
        self.verified
    }

    pub fn certificate(&self) -> &str {
        &self.certificate
    }
}

// ==================== Native Demantoid Formal Contract Verifier ====================

pub fn verify_program(
    checked: &CheckedProgram,
    opts: &VerifyOptions,
) -> Result<VerifyOutcome, Vec<Diagnostic>> {
    let start = Instant::now();
    let audit = audit_program(checked);
    let module = audit.module.clone();

    let mut lowerer = VirLowerer::new(checked);
    let vir_mod = lowerer.lower_module_with_opts(&module, opts.all_modules)?;
    let theorems_generated = vir_mod.obligations.len();

    let mut cert = String::new();
    writeln!(
        cert,
        "# Demantoid Native Formal Verification Certificate (module `{module}`)"
    )
    .unwrap();
    writeln!(cert, "# Engine: demantoid-verify pure-Rust exact LIA + GMI + Bitwise + MVS").unwrap();
    writeln!(cert, "# Obligations: {theorems_generated}").unwrap();
    writeln!(cert).unwrap();

    if theorems_generated == 0 {
        if let Some(dir) = &opts.emit_cert_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated: 0,
            theorems_proved: 0,
            certificate: cert,
            verified: false,
            audit,
            spec_audit: if opts.audit_specs {
                Some(audit_specs(&vir_mod))
            } else {
                None
            },
        });
    }

    if !opts.run_verifier {
        for ob in &vir_mod.obligations {
            writeln!(cert, "[PENDING] {} ({}): {}", ob.name, ob.fn_name, ob.goal).unwrap();
        }
        if let Some(dir) = &opts.emit_cert_dir {
            write_certificate_file(dir, &module, &cert)?;
        }
        return Ok(VerifyOutcome {
            module,
            theorems_generated,
            theorems_proved: 0,
            certificate: cert,
            verified: false,
            audit,
            spec_audit: None,
        });
    }

    let mut proved = 0usize;
    let mut raw_failures: Vec<FailedObligation<'_>> = Vec::new();
    let cache_dir = opts.cache_dir.as_deref();

    // Prove obligations in parallel when there are >= 4 obligations, with sound
    // per-obligation proof caching keyed on the exact obligation + transitive spec closure
    // + compiler binary fingerprint.
    let proof_results: Vec<(usize, ProofResult)> = if vir_mod.obligations.len() >= 4 {
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(8)
            .min(vir_mod.obligations.len());
        let next_idx = AtomicUsize::new(0);
        let collected: Mutex<Vec<(usize, ProofResult)>> =
            Mutex::new(Vec::with_capacity(vir_mod.obligations.len()));
        let vir_ref = &vir_mod;
        let next_ref = &next_idx;
        let col_ref = &collected;
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(move || loop {
                    let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if idx >= vir_ref.obligations.len() {
                        break;
                    }
                    let ob = &vir_ref.obligations[idx];
                    let res = prove_obligation_cached(vir_ref, ob, cache_dir);
                    col_ref
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push((idx, res));
                });
            }
        });
        let mut v = collected.into_inner().unwrap_or_else(|e| e.into_inner());
        v.sort_by_key(|(idx, _)| *idx);
        v
    } else {
        vir_mod
            .obligations
            .iter()
            .enumerate()
            .map(|(idx, ob)| (idx, prove_obligation_cached(&vir_mod, ob, cache_dir)))
            .collect()
    };

    for (idx, res) in proof_results {
        let ob = &vir_mod.obligations[idx];
        let kind_label = match &ob.kind {
            ObligationKind::DivSafe => "division safety".to_string(),
            ObligationKind::CallRequires { callee } => {
                format!("call precondition for `{callee}`")
            }
            ObligationKind::Decreases { callee } => {
                format!("termination (`decreases`) for `{callee}`")
            }
            ObligationKind::ExactCast => "exact integer cast bounds".to_string(),
            ObligationKind::Ensures => "postcondition (`ensures`)".to_string(),
            ObligationKind::StructInvariant { struct_name } => {
                format!("struct invariant for `{struct_name}`")
            }
            ObligationKind::LoopInvariantInit => "loop invariant initiation".to_string(),
            ObligationKind::LoopInvariantPreserve => "loop invariant preservation".to_string(),
            ObligationKind::LoopDecreases => "loop termination (`decreases`)".to_string(),
            ObligationKind::ProofLemma { lemma } => format!("proof lemma `{lemma}`"),
            ObligationKind::GpuBoundsSafe => "GPU buffer bounds safety (`0 <= idx < len`)".to_string(),
            ObligationKind::GpuBarrierConvergent => {
                "GPU barrier convergence (all workgroup threads must reach `gpu.barrier!` together)"
                    .to_string()
            }
            ObligationKind::GpuDataRaceFree { slice_name } => {
                format!("GPU inter-thread data-race freedom on `{slice_name}`")
            }
        };

        match res {
            ProofResult::Proved { branches } => {
                proved += 1;
                writeln!(
                    cert,
                    "[PROVED] {} ({kind_label}, {branches} branch{}): {}",
                    ob.name,
                    if branches == 1 { "" } else { "es" },
                    ob.goal
                )
                .unwrap();
            }
            ProofResult::Failed {
                reason,
                counterexample,
            } => {
                let cex_str = counterexample
                    .as_ref()
                    .filter(|c| !c.is_empty())
                    .map(|c| format_counterexample(c));
                let cex_note = match &cex_str {
                    Some(s) => format!("\n  counterexample: {s}"),
                    None => String::new(),
                };
                writeln!(cert, "[FAILED] {} ({kind_label}): {reason}{cex_note}", ob.name).unwrap();
                raw_failures.push(FailedObligation {
                    ob,
                    reason,
                    cex_str,
                });
            }
        }
    }

    let failures =
        group_and_build_diagnostics(&raw_failures, opts.suggest, &vir_mod.fn_source_files);

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;
    writeln!(
        cert,
        "\n# Summary: {proved}/{theorems_generated} proved in {elapsed_ms:.2} ms"
    )
    .unwrap();

    if let Some(dir) = &opts.emit_cert_dir {
        write_certificate_file(dir, &module, &cert)?;
    }

    if !failures.is_empty() {
        return Err(failures);
    }

    let spec_audit = if opts.audit_specs {
        Some(audit_specs(&vir_mod))
    } else {
        None
    };

    Ok(VerifyOutcome {
        module,
        theorems_generated,
        theorems_proved: proved,
        certificate: cert,
        verified: true,
        audit,
        spec_audit,
    })
}

struct FailedObligation<'a> {
    ob: &'a VirObligation,
    reason: String,
    cex_str: Option<String>,
}

fn is_loop_kind(kind: &ObligationKind) -> bool {
    matches!(
        kind,
        ObligationKind::LoopInvariantPreserve
            | ObligationKind::LoopInvariantInit
            | ObligationKind::LoopDecreases
    )
}

fn loop_root_cause_priority(kind: &ObligationKind) -> u8 {
    match kind {
        ObligationKind::LoopInvariantPreserve => 0,
        ObligationKind::LoopInvariantInit => 1,
        ObligationKind::ExactCast | ObligationKind::DivSafe => 2,
        ObligationKind::LoopDecreases => 3,
        _ => 4,
    }
}

fn short_related_summary(f: &FailedObligation<'_>, primary_cex: Option<&str>) -> String {
    let human_goal = format_vir_human(&f.ob.goal);
    let kind_tag = match &f.ob.kind {
        ObligationKind::DivSafe => "division safety".to_string(),
        ObligationKind::ExactCast => "integer overflow/underflow".to_string(),
        ObligationKind::LoopInvariantInit => "loop invariant initiation".to_string(),
        ObligationKind::LoopInvariantPreserve => "loop invariant preservation".to_string(),
        ObligationKind::LoopDecreases => "loop termination".to_string(),
        ObligationKind::Decreases { callee } => format!("recursion termination (`{callee}`)"),
        ObligationKind::CallRequires { callee } => format!("call precondition (`{callee}`)"),
        ObligationKind::Ensures => "postcondition".to_string(),
        ObligationKind::StructInvariant { struct_name } => {
            format!("struct invariant (`{struct_name}`)")
        }
        ObligationKind::ProofLemma { lemma } => format!("proof lemma (`{lemma}`)"),
        ObligationKind::GpuBoundsSafe => "GPU bounds safety".to_string(),
        ObligationKind::GpuBarrierConvergent => "GPU barrier convergence".to_string(),
        ObligationKind::GpuDataRaceFree { slice_name } => {
            format!("GPU data-race freedom (`{slice_name}`)")
        }
    };
    let cex_suffix = match f.cex_str.as_deref() {
        Some(cex) if Some(cex) != primary_cex => format!(" (counterexample: {cex})"),
        _ => String::new(),
    };
    format!("  - {kind_tag}: `{human_goal}`{cex_suffix}")
}

/// Generates copyable contract clause suggestions (e.g. `requires n > 0`, `decreases energia`)
/// for a failed verification obligation, used by `dm verify --suggest` and LSP quick fixes.
pub fn suggest_fixes_for_failure(ob: &VirObligation) -> Vec<String> {
    let human_goal = format_vir_human(&ob.goal);
    match &ob.kind {
        ObligationKind::CallRequires { .. } => {
            vec![format!("requires {human_goal}")]
        }
        ObligationKind::DivSafe | ObligationKind::ExactCast => {
            vec![format!("requires {human_goal}")]
        }
        ObligationKind::LoopInvariantInit | ObligationKind::LoopInvariantPreserve => {
            vec![format!("invariant {human_goal}")]
        }
        ObligationKind::LoopDecreases | ObligationKind::Decreases { .. } => {
            // Goal is `(0 <= m_next) && (m_next < m_old)` -> suggest `decreases m_old`
            if let VirExpr::And(_, rhs) = &ob.goal {
                if let VirExpr::Lt(_, old_m) = rhs.as_ref() {
                    let measure = format_vir_human(old_m);
                    return vec![format!("decreases {measure}")];
                }
            }
            vec![format!("decreases {human_goal}")]
        }
        ObligationKind::Ensures => {
            vec![format!("ensures {human_goal}")]
        }
        ObligationKind::StructInvariant { .. } => {
            vec![format!("invariant {human_goal}")]
        }
        ObligationKind::GpuBoundsSafe => {
            vec![format!("requires {human_goal}")]
        }
        ObligationKind::GpuBarrierConvergent | ObligationKind::GpuDataRaceFree { .. } => Vec::new(),
        ObligationKind::ProofLemma { .. } => Vec::new(),
    }
}

fn short_secondary_label(f: &FailedObligation<'_>) -> String {
    match &f.ob.kind {
        ObligationKind::ExactCast => "may overflow/underflow here".to_string(),
        ObligationKind::DivSafe => "possible division by zero here".to_string(),
        ObligationKind::LoopDecreases => "`decreases` measure may fail here".to_string(),
        ObligationKind::LoopInvariantPreserve => "loop invariant may fail here".to_string(),
        ObligationKind::LoopInvariantInit => "loop invariant may fail on entry here".to_string(),
        ObligationKind::CallRequires { callee } => {
            format!("precondition for `{callee}` not guaranteed here")
        }
        ObligationKind::Ensures => "postcondition may fail here".to_string(),
        _ => "related check failed here".to_string(),
    }
}

/// Groups multiple related loop failures within the same function into a single cohesive
/// root-cause `Diagnostic`, while keeping single failures clean and concise.
fn group_and_build_diagnostics(
    raw_failures: &[FailedObligation<'_>],
    include_suggestions: bool,
    fn_source_files: &std::collections::HashMap<String, PathBuf>,
) -> Vec<Diagnostic> {
    let mut fn_order: Vec<&str> = Vec::new();
    for f in raw_failures {
        if !fn_order.contains(&f.ob.fn_name.as_str()) {
            fn_order.push(f.ob.fn_name.as_str());
        }
    }

    let mut out = Vec::new();
    for fn_name in fn_order {
        let group: Vec<&FailedObligation<'_>> = raw_failures
            .iter()
            .filter(|f| f.ob.fn_name == fn_name)
            .collect();
        let start_len = out.len();

        if group.len() == 1 {
            let f = group[0];
            out.push(build_failure_diagnostic(
                f.ob,
                &f.reason,
                f.cex_str.as_deref(),
                include_suggestions,
            ));
            if let Some(src_path) = fn_source_files.get(fn_name) {
                for d in &mut out[start_len..] {
                    if d.file.is_none() {
                        d.file = Some(src_path.clone());
                    }
                }
            }
            continue;
        }

        let has_loop_failure = group.iter().any(|f| is_loop_kind(&f.ob.kind));
        if !has_loop_failure {
            for f in group {
                out.push(build_failure_diagnostic(
                    f.ob,
                    &f.reason,
                    f.cex_str.as_deref(),
                    include_suggestions,
                ));
            }
            if let Some(src_path) = fn_source_files.get(fn_name) {
                for d in &mut out[start_len..] {
                    if d.file.is_none() {
                        d.file = Some(src_path.clone());
                    }
                }
            }
            continue;
        }

        // Select the primary root cause: LoopInvariantPreserve > LoopInvariantInit >
        // ExactCast/DivSafe > LoopDecreases > others, preferring one with a counterexample.
        let (primary_idx, _) = group
            .iter()
            .enumerate()
            .min_by_key(|(_, f)| {
                (
                    loop_root_cause_priority(&f.ob.kind),
                    u8::from(f.cex_str.is_none()),
                    f.ob.span.start,
                )
            })
            .expect("group is non-empty");
        let primary = group[primary_idx];
        let extra_count = group.len() - 1;

        let mut secondary: Vec<&FailedObligation<'_>> = group
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != primary_idx)
            .map(|(_, f)| *f)
            .collect();
        secondary.sort_by_key(|f| f.ob.span.start);

        let related_lines: Vec<String> = secondary
            .iter()
            .map(|f| short_related_summary(f, primary.cex_str.as_deref()))
            .collect();
        let related_note = format!(
            "related checks in `{fn_name}`:\n{}",
            related_lines.join("\n")
        );

        let mut diag = build_failure_diagnostic(
            primary.ob,
            &primary.reason,
            primary.cex_str.as_deref(),
            include_suggestions,
        );
        let plural = if extra_count == 1 { "check" } else { "checks" };
        diag.message = format!("{} ({extra_count} related {plural} failed)", diag.message);
        // Attach secondary source labels for distinct spans in the loop body (up to 3).
        let mut added_spans = Vec::new();
        for sec in &secondary {
            let sp = sec.ob.span;
            if sp != primary.ob.span
                && sp != Span::default()
                && !added_spans.contains(&sp)
                && added_spans.len() < 3
            {
                added_spans.push(sp);
                diag = diag.with_secondary_label(sp, short_secondary_label(sec));
            }
        }
        diag = diag.with_note(related_note);
        diag.helps.clear();
        diag = diag.with_help(
            "strengthen the loop condition (e.g. guard against underflow/overflow before mutating loop variables) or update the loop invariant so all loop checks hold together",
        );
        if let Some(src_path) = fn_source_files.get(fn_name) {
            if diag.file.is_none() {
                diag.file = Some(src_path.clone());
            }
        }
        out.push(diag);
    }

    out
}

fn build_failure_diagnostic(
    ob: &VirObligation,
    reason: &str,
    cex_str: Option<&str>,
    include_suggestions: bool,
) -> Diagnostic {
    let human_goal = format_vir_human(&ob.goal);
    let fn_name = &ob.fn_name;

    let (code, message, label, required_note, help) = match &ob.kind {
        ObligationKind::DivSafe => (
            "V0001",
            format!("division safety check failed in `{fn_name}`: possible division by zero or signed overflow"),
            "denominator may be zero or trigger signed `MIN / -1` overflow".to_string(),
            Some(format!("required: {human_goal}")),
            "guard the division before dividing (e.g. add `requires <divisor> != 0` or check the divisor)".to_string(),
        ),
        ObligationKind::ExactCast => (
            "V0002",
            format!("possible integer overflow/underflow or exact integer cast out of bounds in `{fn_name}`"),
            "result may fall outside the valid integer range".to_string(),
            Some(format!("required: {human_goal}")),
            "guard the operation before adding/subtracting/casting (e.g. check bounds or use saturating arithmetic)".to_string(),
        ),
        ObligationKind::LoopInvariantInit => (
            "V0003",
            format!("loop invariant initiation failed in `{fn_name}`"),
            "loop invariant may not hold before entering the loop".to_string(),
            Some(format!("required: {human_goal}")),
            "ensure variables satisfy this invariant before the loop starts, or weaken the invariant".to_string(),
        ),
        ObligationKind::LoopInvariantPreserve => (
            "V0004",
            format!("loop invariant preservation failed in `{fn_name}`"),
            "this invariant may fail after an iteration of the loop body".to_string(),
            Some(format!("required: {human_goal}")),
            "strengthen the loop condition or update the invariant so it holds after each iteration".to_string(),
        ),
        ObligationKind::LoopDecreases => (
            "V0005",
            format!("loop termination check failed in `{fn_name}`"),
            "`decreases` measure may become negative or fail to strictly decrease".to_string(),
            Some(format!("required: {human_goal}")),
            "ensure the loop condition prevents underflow and every iteration strictly decreases this measure".to_string(),
        ),
        ObligationKind::Decreases { callee } => (
            "V0005",
            format!("termination check failed for recursive call to `{callee}` in `{fn_name}`"),
            "`decreases` measure may become negative or fail to strictly decrease".to_string(),
            Some(format!("required: {human_goal}")),
            "ensure every recursive call strictly decreases the `decreases` measure while staying >= 0".to_string(),
        ),
        ObligationKind::CallRequires { callee } => (
            "V0006",
            format!("call precondition for `{callee}` is not guaranteed in `{fn_name}`"),
            format!("cannot prove `{human_goal}` at this call"),
            None,
            format!("check `{human_goal}` before calling `{callee}`, or add `requires {human_goal}` to `{fn_name}`"),
        ),
        ObligationKind::Ensures => (
            "V0007",
            format!("postcondition may be violated in `{fn_name}`"),
            "return value may not satisfy the function's `ensures` contract".to_string(),
            Some(format!("required: {human_goal}")),
            format!("strengthen `{fn_name}`'s `requires` preconditions or fix the returned value"),
        ),
        ObligationKind::StructInvariant { struct_name } => (
            "V0008",
            format!("struct invariant for `{struct_name}` may not hold in `{fn_name}`"),
            format!("invariant of `{struct_name}` is not guaranteed here"),
            Some(format!("required: {human_goal}")),
            format!("ensure all fields of `{struct_name}` satisfy its invariant before returning"),
        ),
        ObligationKind::ProofLemma { lemma } => (
            "V0009",
            format!("proof lemma `{lemma}` could not be proved in `{fn_name}`"),
            "assertion is not entailed on all reachable paths".to_string(),
            Some(format!("required: {human_goal}")),
            "add intermediate assertions or strengthen preconditions/invariants".to_string(),
        ),
        ObligationKind::GpuBoundsSafe => (
            "V0010",
            format!("GPU buffer index may be out of bounds in `{fn_name}`"),
            "cannot prove `0 <= idx < len` for this buffer access".to_string(),
            Some(format!("required: {human_goal}")),
            "guard the GPU buffer access with a bounds check before indexing".to_string(),
        ),
        ObligationKind::GpuBarrierConvergent => (
            "V0014",
            format!("divergent `gpu.barrier!` in `{fn_name}` may deadlock the workgroup"),
            "not all threads in the workgroup are guaranteed to reach `gpu.barrier!` together".to_string(),
            Some(format!("required workgroup agreement: {human_goal}")),
            "move `gpu.barrier!` outside thread-divergent branches (`if`/`while`/`match` depending on `gpu.id`/`gpu.thread_id`) and before any thread-divergent early `return`".to_string(),
        ),
        ObligationKind::GpuDataRaceFree { slice_name } => (
            "V0015",
            format!("possible GPU data race writing to `{slice_name}` in `{fn_name}`"),
            format!("two distinct threads may write to the same index of `{slice_name}` concurrently"),
            Some(format!("required disjoint indices for `t1 != t2`: {human_goal}")),
            format!("index `{slice_name}` injectively by thread coordinate (e.g. `out[gpu.id]`) or guard the write so at most one thread writes each element"),
        ),
    };

    let mut diag = Diagnostic::new(message, ob.span)
        .with_code(code)
        .with_label(label);
    if let Some(req) = required_note {
        diag = diag.with_note(req);
    }
    if let Some(cex) = cex_str {
        diag = diag.with_note(format!("counterexample: {cex}"));
    } else if !reason.is_empty() && reason != "postcondition or safety obligation is not entailed on a reachable branch" {
        diag = diag.with_note(format!("reason: {reason}"));
    }
    let opaques = collect_opaque_reasons(&ob.assumptions, &ob.goal);
    if !opaques.is_empty() {
        diag = diag.with_note(format!(
            "verification treated {} as an opaque/unconstrained value",
            opaques.join(", ")
        ));
        if opaques.iter().any(|o| o.contains("unannotated `while` loop")) {
            diag = diag.with_help(
                "add an explicit `invariant ...` to the `while` loop so the verifier can track modified variables across iterations",
            );
        } else {
            diag = diag.with_help(
                "rewrite the opaque construct using simple arithmetic/control flow, or move this logic outside `verified`",
            );
        }
    }
    if include_suggestions {
        for clause in suggest_fixes_for_failure(ob) {
            diag = diag.with_note(format!("suggested clause: `{clause}`"));
        }
    }
    diag.with_help(help)
}

fn write_certificate_file(dir: &std::path::Path, module: &str, cert: &str) -> Result<(), Vec<Diagnostic>> {
    let _ = std::fs::create_dir_all(dir);
    let out_file = dir.join(format!("{module}.vir.txt"));
    std::fs::write(&out_file, cert).map_err(|e| {
        vec![Diagnostic::new(
            format!(
                "failed to write verification certificate `{}`: {e}",
                out_file.display()
            ),
            Span::default(),
        )
        .with_code("V0013")
        .with_label("could not write `.vir.txt` verification certificate")
        .with_help("check that the `--emit-cert` output directory exists and is writable")]
    })
}

pub(crate) fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                write!(out, "\\u{:04x}", c as u32).unwrap();
            }
            c => out.push(c),
        }
    }
    out
}

// Minimal, dependency-free SHA-256 for `specs.lock`
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
        0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        let vals = [a, b, c, d, e, f, g, hh];
        for i in 0..8 {
            h[i] = h[i].wrapping_add(vals[i]);
        }
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        write!(hex, "{word:08x}").unwrap();
    }
    hex
}

// ============================================================================
// Sound Per-Obligation Verification Proof Cache (`.dm-cache/verify/`)
// ============================================================================

const VERIFY_CACHE_SCHEMA: &str = "dm-inc-v1";
static VERIFY_EXE_FP: OnceLock<String> = OnceLock::new();
static VERIFY_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn verifier_exe_fingerprint() -> &'static str {
    VERIFY_EXE_FP.get_or_init(|| {
        let Ok(exe) = std::env::current_exe() else {
            return "unknown".to_string();
        };
        let Ok(meta) = std::fs::metadata(&exe) else {
            return "unknown".to_string();
        };
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or((0, 0));
        format!("{}:{secs}:{nanos}", meta.len())
    })
}

fn collect_fn_calls_in_vir(expr: &VirExpr, out: &mut BTreeSet<String>) {
    match expr {
        VirExpr::Int(_) | VirExpr::Bool(_) | VirExpr::Unit | VirExpr::Var(_) | VirExpr::Opaque(_) => {}
        VirExpr::Neg(a) | VirExpr::Not(a) | VirExpr::IsVariant { expr: a, .. } | VirExpr::CtorArg { expr: a, .. } => {
            collect_fn_calls_in_vir(a, out);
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
        | VirExpr::Implies(a, b)
        | VirExpr::Select { array: a, index: b }
        | VirExpr::CountBool { array: a, len: b, .. }
        | VirExpr::SeqSum { array: a, len: b, .. } => {
            collect_fn_calls_in_vir(a, out);
            collect_fn_calls_in_vir(b, out);
        }
        VirExpr::Ite(c, t, e) => {
            collect_fn_calls_in_vir(c, out);
            collect_fn_calls_in_vir(t, out);
            collect_fn_calls_in_vir(e, out);
        }
        VirExpr::Let { val, body, .. } => {
            collect_fn_calls_in_vir(val, out);
            collect_fn_calls_in_vir(body, out);
        }
        VirExpr::Field { base, .. } => collect_fn_calls_in_vir(base, out),
        VirExpr::StructUpdate { base, updates } => {
            collect_fn_calls_in_vir(base, out);
            for (_, v) in updates {
                collect_fn_calls_in_vir(v, out);
            }
        }
        VirExpr::StructLit { fields, .. } => {
            for (_, v) in fields {
                collect_fn_calls_in_vir(v, out);
            }
        }
        VirExpr::Ctor { args, .. } => {
            for a in args {
                collect_fn_calls_in_vir(a, out);
            }
        }
        VirExpr::Store { array, index, value } => {
            collect_fn_calls_in_vir(array, out);
            collect_fn_calls_in_vir(index, out);
            collect_fn_calls_in_vir(value, out);
        }
        VirExpr::ForallRange { lo, hi, body, .. } => {
            collect_fn_calls_in_vir(lo, out);
            collect_fn_calls_in_vir(hi, out);
            collect_fn_calls_in_vir(body, out);
        }
        VirExpr::FnCall { name, args } => {
            out.insert(name.clone());
            for a in args {
                collect_fn_calls_in_vir(a, out);
            }
        }
    }
}

fn compute_obligation_cache_key(
    vir_mod: &crate::vir::VirModule,
    ob: &VirObligation,
) -> String {
    // Collect transitive closure of all `VirFnSummary` entries referenced by this obligation
    // so editing an unrelated function never invalidates this obligation's proof, while editing
    // ANY transitively called function's contract or pure body immediately invalidates it.
    let mut visited: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = VecDeque::new();
    let mut seeds = BTreeSet::new();
    for a in &ob.assumptions {
        collect_fn_calls_in_vir(a, &mut seeds);
    }
    collect_fn_calls_in_vir(&ob.goal, &mut seeds);
    for s in seeds {
        if visited.insert(s.clone()) {
            queue.push_back(s);
        }
    }
    while let Some(fname) = queue.pop_front() {
        if let Some(summary) = vir_mod.functions.get(&fname) {
            let mut next = BTreeSet::new();
            for r in &summary.param_refinements {
                collect_fn_calls_in_vir(r, &mut next);
            }
            for r in &summary.requires {
                collect_fn_calls_in_vir(r, &mut next);
            }
            for e in &summary.ensures {
                collect_fn_calls_in_vir(e, &mut next);
            }
            if let Some(ref body) = summary.pure_body {
                collect_fn_calls_in_vir(body, &mut next);
            }
            for n in next {
                if visited.insert(n.clone()) {
                    queue.push_back(n);
                }
            }
        }
    }

    let mut payload = String::with_capacity(512);
    let _ = writeln!(payload, "schema={VERIFY_CACHE_SCHEMA}");
    let _ = writeln!(payload, "version={}", env!("CARGO_PKG_VERSION"));
    let _ = writeln!(payload, "compiler_fp={}", verifier_exe_fingerprint());
    let _ = writeln!(payload, "kind={:?}", ob.kind);
    let _ = writeln!(payload, "params={:?}", ob.params);
    let _ = writeln!(payload, "assumptions={:?}", ob.assumptions);
    let _ = writeln!(payload, "goal={:?}", ob.goal);
    for fname in &visited {
        if let Some(summary) = vir_mod.functions.get(fname) {
            let _ = writeln!(payload, "fn:{fname}={summary:?}");
        }
    }
    sha256_hex(payload.as_bytes())
}

fn prove_obligation_cached(
    vir_mod: &crate::vir::VirModule,
    ob: &VirObligation,
    cache_dir: Option<&Path>,
) -> ProofResult {
    let Some(cdir) = cache_dir else {
        return prove_obligation(vir_mod, ob);
    };
    let key = compute_obligation_cache_key(vir_mod, ob);
    let vdir = cdir.join("verify");
    let proof_file = vdir.join(format!("proof_{}.ok", &key[..32]));
    let expected_fp = verifier_exe_fingerprint();

    if let Ok(text) = std::fs::read_to_string(&proof_file) {
        let mut schema_ok = false;
        let mut fp_ok = false;
        let mut key_ok = false;
        let mut branches: Option<usize> = None;
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "schema" => schema_ok = v.trim() == VERIFY_CACHE_SCHEMA,
                    "compiler_fp" => fp_ok = v.trim() == expected_fp,
                    "key" => key_ok = v.trim() == key,
                    "branches" => branches = v.trim().parse().ok(),
                    _ => {}
                }
            }
        }
        if schema_ok && fp_ok && key_ok {
            if let Some(b) = branches {
                return ProofResult::Proved { branches: b };
            }
        }
    }

    let res = prove_obligation(vir_mod, ob);
    if let ProofResult::Proved { branches } = res {
        if std::fs::create_dir_all(&vdir).is_ok() {
            let content = format!(
                "schema={VERIFY_CACHE_SCHEMA}\ncompiler_version={}\ncompiler_fp={expected_fp}\nkey={key}\nfn_name={}\nbranches={branches}\n",
                env!("CARGO_PKG_VERSION"),
                ob.fn_name,
            );
            let seq = VERIFY_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp = vdir.join(format!("proof_{}.tmp.{}.{seq}", &key[..16], std::process::id()));
            if std::fs::write(&tmp, content.as_bytes()).is_ok()
                && std::fs::rename(&tmp, &proof_file).is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }
    res
}

