mod audit;
pub mod bigint;
pub mod simplex;
pub mod solver;
mod specs_hash;
pub mod vir;

#[cfg(test)]
mod tests;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

use demantoid_ast::*;
use demantoid_typeck::CheckedProgram;

use crate::solver::{format_counterexample, prove_obligation, ProofResult};
use crate::vir::{ObligationKind, VirLowerer};

pub use crate::audit::{audit_program, AuditEntry, AuditReport};
pub use crate::specs_hash::{compute_specs_hash, compute_specs_hash_checked};

#[derive(Debug, Clone)]
pub struct VerifyOptions {
    pub emit_cert_dir: Option<PathBuf>,
    pub run_verifier: bool,
}

impl Default for VerifyOptions {
    fn default() -> Self {
        Self {
            emit_cert_dir: None,
            run_verifier: true,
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
    let vir_mod = lowerer.lower_module(&module)?;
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
        });
    }

    let mut proved = 0usize;
    let mut failures: Vec<Diagnostic> = Vec::new();

    for ob in &vir_mod.obligations {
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
        };

        match prove_obligation(&vir_mod, ob) {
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
                let cex_note = match counterexample {
                    Some(ref cex) if !cex.is_empty() => {
                        format!("\n  counterexample: {}", format_counterexample(cex))
                    }
                    _ => String::new(),
                };
                writeln!(cert, "[FAILED] {} ({kind_label}): {reason}{cex_note}", ob.name).unwrap();
                failures.push(Diagnostic::new(
                    format!(
                        "formal verification failed in Demantoid native verifier (module `{module}`, fn `{}`, obligation `{}` [{kind_label}]): {reason}\n  goal: {}{cex_note}",
                        ob.fn_name, ob.name, ob.goal
                    ),
                    ob.span,
                ));
            }
        }
    }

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

    Ok(VerifyOutcome {
        module,
        theorems_generated,
        theorems_proved: proved,
        certificate: cert,
        verified: true,
        audit,
    })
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
        )]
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

