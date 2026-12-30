//! Function- and module-fragment incremental LLVM compilation and smart versioned object cache.
//!
//! Splits Demantoid's deterministic LLVM 23 IR into self-contained Codegen Units (CGUs):
//! - Root/user functions compile as individual function fragments so editing one function
//!   recompiles ONLY that single fragment instead of the entire program.
//! - Imported / `std.*` modules compile as deterministically bucketed module fragments that
//!   are shared across all builds, runs, and tests in the project.
//! - Cache misses compile in parallel across CPU cores (`std::thread::scope`).
//! - Every cached `.o` artifact carries strict versioned metadata (schema, compiler version,
//!   compiler binary fingerprint, LLVM version, target/CPU/features/flags, symbols, byte size)
//!   and is integrity-verified before reuse.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use demantoid_ast::{Diagnostic, Span};
use demantoid_opt::{OptConfig, TargetOs};

pub const CACHE_SCHEMA_VERSION: &str = "dm-inc-v1";
const DEFAULT_MAX_CACHE_BYTES: u64 = 512 * 1024 * 1024; // 512 MiB
const MAX_SINGLE_FN_ROOT_CGUS: usize = 96;
const IMPORTED_MODULE_BUCKET_SIZE: usize = 24;

static TMP_WRITE_SEQ: AtomicUsize = AtomicUsize::new(0);
static TOOLCHAIN_FP: OnceLock<ToolchainFingerprint> = OnceLock::new();
static LLVM_VERSION_FULL: OnceLock<String> = OnceLock::new();

/// Exact toolchain fingerprint embedded in every cache key and `.meta` sidecar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolchainFingerprint {
    pub schema: String,
    pub compiler_version: String,
    pub compiler_fp: String,
    pub llvm_version: String,
}

impl ToolchainFingerprint {
    pub fn current() -> &'static Self {
        TOOLCHAIN_FP.get_or_init(|| {
            let compiler_fp = current_exe_fingerprint();
            let llvm_version = current_llvm_version_string();
            Self {
                schema: CACHE_SCHEMA_VERSION.to_string(),
                compiler_version: env!("CARGO_PKG_VERSION").to_string(),
                compiler_fp,
                llvm_version,
            }
        })
    }
}

pub fn current_exe_fingerprint() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "unknown".to_string();
    };
    let Ok(meta) = fs::metadata(&exe) else {
        return "unknown".to_string();
    };
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| (d.as_secs(), d.subsec_nanos()))
        .unwrap_or((0, 0));
    format!("{}:{secs}:{nanos}", meta.len())
}

pub fn current_llvm_version_string() -> String {
    LLVM_VERSION_FULL
        .get_or_init(|| {
            let Ok(out) = Command::new("opt").arg("--version").output() else {
                return "unknown".to_string();
            };
            if !out.status.success() {
                return "unknown".to_string();
            }
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let lower = line.to_ascii_lowercase();
                if let Some(pos) = lower.find("llvm version") {
                    let rest = line[pos + "llvm version".len()..]
                        .trim_start_matches([':', ' ', '\t'])
                        .trim();
                    if let Some(tok) = rest.split_whitespace().next() {
                        return tok.to_string();
                    }
                }
            }
            "unknown".to_string()
        })
        .clone()
}

// ============================================================================
// Fast 128-bit FNV-1a Hashing
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct Hasher128 {
    h1: u64,
    h2: u64,
}

impl Default for Hasher128 {
    fn default() -> Self {
        Self::new()
    }
}

impl Hasher128 {
    pub fn new() -> Self {
        Self {
            h1: 0xcbf2_9ce4_8422_2325,
            h2: 0x8422_2325_cbf2_9ce4,
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h1 ^= b as u64;
            self.h1 = self.h1.wrapping_mul(0x0000_0100_0000_01b3);
            self.h2 = self.h2.wrapping_mul(0x0000_0100_0000_01b3);
            self.h2 ^= b as u64;
        }
        self.h1 ^= 0xff;
        self.h2 ^= 0x5a;
    }

    pub fn feed_str(&mut self, s: &str) {
        self.feed(s.as_bytes());
    }

    pub fn finish_hex(&self) -> String {
        format!("{:016x}{:016x}", self.h1, self.h2)
    }

    pub fn finish_u64(&self) -> u64 {
        self.h1 ^ self.h2.rotate_left(29)
    }
}

pub fn hash_str_u64(s: &str) -> u64 {
    let mut h = Hasher128::new();
    h.feed_str(s);
    h.finish_u64()
}

// ============================================================================
// Structured LLVM IR Parser & Self-Contained Fragment Builder
// ============================================================================

#[derive(Debug, Clone)]
pub struct IrGlobal {
    pub name: String, // without leading `@`
    pub line: String,
    pub is_private_const: bool,
    pub is_const: bool,
    pub is_internal_or_private: bool,
    pub referenced_syms: BTreeSet<String>,
    pub referenced_types: BTreeSet<String>,
}

#[derive(Debug, Clone)]
pub struct IrFunction {
    pub sym: String, // without leading `@`
    pub header: String,
    pub body: String,
    pub is_internal_or_private: bool,
    pub referenced_syms: BTreeSet<String>,
    pub referenced_types: BTreeSet<String>,
    pub referenced_attrs: BTreeSet<usize>,
    pub referenced_mds: BTreeSet<usize>,
    pub has_dbg: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedIrModule {
    pub header_lines: Vec<String>,
    pub module_asms: Vec<String>,
    pub type_defs: BTreeMap<String, String>,     // "%Name" -> full line
    pub globals: BTreeMap<String, IrGlobal>,     // "sym" -> IrGlobal
    pub declarations: BTreeMap<String, String>,  // "sym" -> full declare line
    pub functions: Vec<IrFunction>,
    pub fn_index: HashMap<String, usize>,
    pub attr_groups: BTreeMap<usize, String>,    // N -> full `attributes #N = { ... }` body inside `{ ... }`
    pub metadata_nodes: BTreeMap<usize, String>, // N -> RHS after `=`
    pub dbg_cu_line: Option<String>,
    pub module_flags_line: Option<String>,
}

impl ParsedIrModule {
    pub fn parse(raw_ir: &str) -> Self {
        let mut header_lines = Vec::new();
        let mut module_asms = Vec::new();
        let mut type_defs = BTreeMap::new();
        let mut globals = BTreeMap::new();
        let mut declarations = BTreeMap::new();
        let mut functions = Vec::new();
        let mut fn_index = HashMap::new();
        let mut attr_groups = BTreeMap::new();
        let mut metadata_nodes = BTreeMap::new();
        let mut dbg_cu_line = None;
        let mut module_flags_line = None;

        let lines: Vec<&str> = raw_ir.lines().collect();
        let mut i = 0usize;
        while i < lines.len() {
            let line = lines[i];
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with(';') {
                i += 1;
                continue;
            }
            if trimmed.starts_with("target datalayout") || trimmed.starts_with("target triple") {
                header_lines.push(trimmed.to_string());
                i += 1;
                continue;
            }
            if trimmed.starts_with("module asm ") {
                module_asms.push(trimmed.to_string());
                i += 1;
                continue;
            }
            if trimmed.starts_with('%') && trimmed.contains(" = type ") {
                if let Some(eq) = trimmed.find(" = type ") {
                    let ty_name = trimmed[..eq].trim().to_string();
                    type_defs.insert(ty_name, trimmed.to_string());
                }
                i += 1;
                continue;
            }
            if trimmed.starts_with('@') && trimmed.contains(" = ") {
                if let Some(eq) = trimmed.find(" = ") {
                    let raw_name = trimmed[1..eq].trim();
                    let name = raw_name.trim_matches('"').to_string();
                    let rhs = &trimmed[eq + 3..];
                    let is_private = rhs.starts_with("private ");
                    let is_internal = rhs.starts_with("internal ");
                    let is_const = rhs.contains(" constant ");
                    let is_private_const = is_private && is_const;
                    let mut ref_syms = BTreeSet::new();
                    let mut ref_types = BTreeSet::new();
                    scan_ir_refs_in_line(rhs, &mut ref_syms, &mut ref_types, &mut BTreeSet::new(), &mut BTreeSet::new());
                    ref_syms.remove(&name);
                    globals.insert(
                        name.clone(),
                        IrGlobal {
                            name,
                            line: trimmed.to_string(),
                            is_private_const,
                            is_const,
                            is_internal_or_private: is_private || is_internal,
                            referenced_syms: ref_syms,
                            referenced_types: ref_types,
                        },
                    );
                }
                i += 1;
                continue;
            }
            if trimmed.starts_with("declare ") {
                if let Some(sym) = extract_fn_sym_from_sig(trimmed) {
                    declarations.insert(sym, trimmed.to_string());
                }
                i += 1;
                continue;
            }
            if trimmed.starts_with("define ") {
                let header = trimmed.to_string();
                let sym = extract_fn_sym_from_sig(trimmed).unwrap_or_default();
                let is_internal_or_private =
                    trimmed.starts_with("define internal ") || trimmed.starts_with("define private ");
                let mut body = String::new();
                let mut ref_syms = BTreeSet::new();
                let mut ref_types = BTreeSet::new();
                let mut ref_attrs = BTreeSet::new();
                let mut ref_mds = BTreeSet::new();
                let mut has_dbg = header.contains("!dbg !");
                scan_ir_refs_in_line(&header, &mut ref_syms, &mut ref_types, &mut ref_attrs, &mut ref_mds);
                i += 1;
                while i < lines.len() {
                    let bline = lines[i];
                    body.push_str(bline);
                    body.push('\n');
                    if !has_dbg && bline.contains("!dbg !") {
                        has_dbg = true;
                    }
                    scan_ir_refs_in_line(bline, &mut ref_syms, &mut ref_types, &mut ref_attrs, &mut ref_mds);
                    i += 1;
                    if bline == "}" {
                        break;
                    }
                }
                ref_syms.remove(&sym);
                let idx = functions.len();
                fn_index.insert(sym.clone(), idx);
                functions.push(IrFunction {
                    sym,
                    header,
                    body,
                    is_internal_or_private,
                    referenced_syms: ref_syms,
                    referenced_types: ref_types,
                    referenced_attrs: ref_attrs,
                    referenced_mds: ref_mds,
                    has_dbg,
                });
                continue;
            }
            if trimmed.starts_with("attributes #") {
                if let Some(rest) = trimmed.strip_prefix("attributes #") {
                    if let Some(eq) = rest.find('=') {
                        if let Ok(id) = rest[..eq].trim().parse::<usize>() {
                            let rhs = rest[eq + 1..].trim().to_string();
                            attr_groups.insert(id, rhs);
                        }
                    }
                }
                i += 1;
                continue;
            }
            if trimmed.starts_with("!llvm.dbg.cu") {
                dbg_cu_line = Some(trimmed.to_string());
                i += 1;
                continue;
            }
            if trimmed.starts_with("!llvm.module.flags") {
                module_flags_line = Some(trimmed.to_string());
                i += 1;
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix('!') {
                if let Some(eq) = rest.find(" = ") {
                    if let Ok(id) = rest[..eq].trim().parse::<usize>() {
                        metadata_nodes.insert(id, rest[eq + 3..].trim().to_string());
                    }
                }
                i += 1;
                continue;
            }
            i += 1;
        }

        // Filter `referenced_types` down to actual named `%Type` definitions in `type_defs`.
        for f in &mut functions {
            f.referenced_types.retain(|t| type_defs.contains_key(t));
        }
        for g in globals.values_mut() {
            g.referenced_types.retain(|t| type_defs.contains_key(t));
        }

        Self {
            header_lines,
            module_asms,
            type_defs,
            globals,
            declarations,
            functions,
            fn_index,
            attr_groups,
            metadata_nodes,
            dbg_cu_line,
            module_flags_line,
        }
    }
}

/// String- and comment-aware scanner for `@sym`, `%Type`, `#attr`, and `!md` tokens in one IR line.
fn scan_ir_refs_in_line(
    line: &str,
    syms: &mut BTreeSet<String>,
    types: &mut BTreeSet<String>,
    attrs: &mut BTreeSet<usize>,
    mds: &mut BTreeSet<usize>,
) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut in_str = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < len {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b';' {
            break; // rest of line is comment
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'@' {
            if i + 1 < len && bytes[i + 1] == b'"' {
                let start = i + 2;
                let mut end = start;
                while end < len && bytes[end] != b'"' {
                    if bytes[end] == b'\\' && end + 1 < len {
                        end += 2;
                    } else {
                        end += 1;
                    }
                }
                if end > start {
                    syms.insert(line[start..end].to_string());
                }
                i = (end + 1).min(len);
                continue;
            }
            let start = i + 1;
            let mut end = start;
            while end < len && is_llvm_ident_byte(bytes[end]) {
                end += 1;
            }
            if end > start {
                syms.insert(line[start..end].to_string());
            }
            i = end;
            continue;
        }
        if b == b'%' {
            let start = i;
            let mut end = i + 1;
            while end < len && is_llvm_ident_byte(bytes[end]) {
                end += 1;
            }
            if end > start + 1 {
                types.insert(line[start..end].to_string());
            }
            i = end;
            continue;
        }
        if b == b'#' {
            let prev_ok = i == 0 || matches!(bytes[i - 1], b' ' | b'\t' | b')' | b',' | b'(');
            if prev_ok && i + 1 < len && bytes[i + 1].is_ascii_digit() {
                let start = i + 1;
                let mut end = start;
                while end < len && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if let Ok(id) = line[start..end].parse::<usize>() {
                    attrs.insert(id);
                }
                i = end;
                continue;
            }
        }
        if b == b'!' && i + 1 < len && bytes[i + 1].is_ascii_digit() {
            let prev_ok = i == 0 || !is_llvm_ident_byte(bytes[i - 1]);
            if prev_ok {
                let start = i + 1;
                let mut end = start;
                while end < len && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if let Ok(id) = line[start..end].parse::<usize>() {
                    mds.insert(id);
                }
                i = end;
                continue;
            }
        }
        i += 1;
    }
}

#[inline]
fn is_llvm_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'$' | b'-')
}

fn extract_fn_sym_from_sig(sig: &str) -> Option<String> {
    let bytes = sig.as_bytes();
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if b == b'@' {
            if i + 1 < bytes.len() && bytes[i + 1] == b'"' {
                let start = i + 2;
                let mut end = start;
                while end < bytes.len() && bytes[end] != b'"' {
                    end += 1;
                }
                return Some(sig[start..end].to_string());
            }
            let start = i + 1;
            let mut end = start;
            while end < bytes.len() && is_llvm_ident_byte(bytes[end]) {
                end += 1;
            }
            if end > start {
                return Some(sig[start..end].to_string());
            }
        }
        i += 1;
    }
    None
}

/// Converts a `define ... @sym(...) ... {` header into a valid cross-CGU `declare` prototype.
fn synthesize_declare_from_header(header: &str) -> String {
    let without_brace = header.trim_end().trim_end_matches('{').trim_end();
    // Split around the `@sym(` boundary so we clean linkage on the left and def-only attrs on the right.
    let Some(at_pos) = find_top_level_at(without_brace) else {
        return without_brace.replacen("define ", "declare ", 1);
    };
    let lhs = without_brace[..at_pos].trim();
    let rest = &without_brace[at_pos..];

    // Find matching closing `)` of parameter list
    let Some(close_paren_rel) = find_matching_param_close(rest) else {
        return without_brace.replacen("define ", "declare ", 1);
    };
    let sig_core = &rest[..=close_paren_rel];
    let rhs = rest[close_paren_rel + 1..].trim();

    // Clean LHS: drop `define` and definition-only linkage/visibility keywords
    let mut lhs_tokens = Vec::new();
    for tok in lhs.split_whitespace() {
        if matches!(
            tok,
            "define"
                | "internal"
                | "private"
                | "weak"
                | "weak_odr"
                | "linkonce"
                | "linkonce_odr"
                | "common"
                | "available_externally"
                | "dso_local"
                | "dso_preemptable"
                | "hidden"
                | "protected"
                | "default"
                | "unnamed_addr"
                | "local_unnamed_addr"
        ) {
            continue;
        }
        lhs_tokens.push(tok);
    }

    // Clean RHS: keep safe function attrs (`#N`, `willreturn`, `nofree`, `nosync`, `memory(...)`,
    // `nounwind`, `noreturn`, `cold`), drop metadata (`!dbg !N`), `section "..."`, `align N`,
    // and inlining/definition-only attrs (`alwaysinline`, `noinline`, `inlinehint`, `optnone`, `naked`).
    let mut rhs_clean = Vec::new();
    let rhs_bytes = rhs.as_bytes();
    let mut i = 0usize;
    while i < rhs_bytes.len() {
        while i < rhs_bytes.len() && rhs_bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= rhs_bytes.len() {
            break;
        }
        if rhs_bytes[i] == b'!' {
            // Trailing metadata attachment (`!dbg !12`, `!prof !5`) — skip token and its `!N` arg
            while i < rhs_bytes.len() && !rhs_bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            while i < rhs_bytes.len() && rhs_bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < rhs_bytes.len() && rhs_bytes[i] == b'!' {
                while i < rhs_bytes.len() && !rhs_bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
            }
            continue;
        }
        // Parse one attribute token (handling parenthesized `memory(...)` or `section "..."`)
        let start = i;
        let mut depth = 0usize;
        let mut in_q = false;
        while i < rhs_bytes.len() {
            let b = rhs_bytes[i];
            if in_q {
                if b == b'\\' && i + 1 < rhs_bytes.len() {
                    i += 2;
                    continue;
                }
                if b == b'"' {
                    in_q = false;
                }
                i += 1;
                continue;
            }
            if b == b'"' {
                in_q = true;
                i += 1;
                continue;
            }
            if b == b'(' {
                depth += 1;
                i += 1;
                continue;
            }
            if b == b')' {
                depth = depth.saturating_sub(1);
                i += 1;
                continue;
            }
            if depth == 0 && b.is_ascii_whitespace() {
                break;
            }
            i += 1;
        }
        let tok = &rhs[start..i];
        if tok == "section" || tok == "align" || tok == "comdat" || tok == "personality" {
            // Skip following operand token
            while i < rhs_bytes.len() && rhs_bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < rhs_bytes.len() && rhs_bytes[i] == b'"' {
                i += 1;
                while i < rhs_bytes.len() && rhs_bytes[i] != b'"' {
                    if rhs_bytes[i] == b'\\' && i + 1 < rhs_bytes.len() {
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                if i < rhs_bytes.len() {
                    i += 1;
                }
            } else {
                while i < rhs_bytes.len() && !rhs_bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
            }
            continue;
        }
        if matches!(
            tok,
            "alwaysinline" | "noinline" | "inlinehint" | "optnone" | "naked" | "uwtable"
        ) || tok.starts_with("comdat(")
        {
            continue;
        }
        rhs_clean.push(tok);
    }

    let mut out = String::from("declare ");
    if !lhs_tokens.is_empty() {
        out.push_str(&lhs_tokens.join(" "));
        out.push(' ');
    }
    out.push_str(sig_core);
    if !rhs_clean.is_empty() {
        out.push(' ');
        out.push_str(&rhs_clean.join(" "));
    }
    out
}

fn find_top_level_at(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut in_str = false;
    let mut i = 0;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
        } else if bytes[i] == b'"' {
            in_str = true;
        } else if bytes[i] == b'@' {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn find_matching_param_close(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut seen_open = false;
    let mut in_str = false;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if b == b'"' {
            in_str = true;
        } else if b == b'(' {
            depth += 1;
            seen_open = true;
        } else if b == b')' {
            depth = depth.saturating_sub(1);
            if seen_open && depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn promote_define_linkage(header: &str, target_os: TargetOs) -> String {
    let replacement = if target_os == TargetOs::Windows {
        "define dso_local "
    } else {
        "define hidden "
    };
    if let Some(rest) = header.strip_prefix("define internal ") {
        format!("{replacement}{rest}")
    } else if let Some(rest) = header.strip_prefix("define private ") {
        format!("{replacement}{rest}")
    } else {
        header.to_string()
    }
}

fn promote_global_linkage(line: &str, target_os: TargetOs) -> String {
    let Some(eq) = line.find(" = ") else {
        return line.to_string();
    };
    let lhs = &line[..eq];
    let rhs = &line[eq + 3..];
    let vis = if target_os == TargetOs::Windows {
        "dso_local "
    } else {
        "hidden "
    };
    if let Some(rest) = rhs.strip_prefix("internal ") {
        format!("{lhs} = {vis}{rest}")
    } else if let Some(rest) = rhs.strip_prefix("private ") {
        format!("{lhs} = {vis}{rest}")
    } else {
        line.to_string()
    }
}

fn rewrite_attr_and_md_ids(
    text: &str,
    attr_map: &HashMap<usize, usize>,
    md_map: &HashMap<usize, usize>,
) -> String {
    let bytes = text.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut in_str = false;

    while i < len {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < len {
                out.push_str(&text[i..i + 2]);
                i += 2;
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            out.push(b as char);
            i += 1;
            continue;
        }
        if b == b';' {
            // Comment until end of line
            let nl = text[i..].find('\n').map(|p| i + p).unwrap_or(len);
            out.push_str(&text[i..nl]);
            i = nl;
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'#' {
            let prev_ok = i == 0 || matches!(bytes[i - 1], b' ' | b'\t' | b')' | b',' | b'(' | b'\n');
            if prev_ok && i + 1 < len && bytes[i + 1].is_ascii_digit() {
                let start = i + 1;
                let mut end = start;
                while end < len && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if let Ok(old_id) = text[start..end].parse::<usize>() {
                    if let Some(&new_id) = attr_map.get(&old_id) {
                        let _ = write!(out, "#{new_id}");
                        i = end;
                        continue;
                    }
                }
            }
        }
        if b == b'!' && i + 1 < len && bytes[i + 1].is_ascii_digit() {
            let prev_ok = i == 0 || !is_llvm_ident_byte(bytes[i - 1]);
            if prev_ok {
                let start = i + 1;
                let mut end = start;
                while end < len && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if let Ok(old_id) = text[start..end].parse::<usize>() {
                    if let Some(&new_id) = md_map.get(&old_id) {
                        let _ = write!(out, "!{new_id}");
                        i = end;
                        continue;
                    }
                }
            }
        }
        // Safe UTF-8 step
        let ch = text[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

// ============================================================================
// CGU Partitioning & Deterministic Canonical IR Emission
// ============================================================================

#[derive(Debug, Clone)]
pub struct CodegenUnit {
    pub label: String,
    pub module_hint: String,
    pub fn_indices: Vec<usize>,
    pub include_shared_globals: bool,
}

/// Partitions a parsed LLVM IR module into cache-friendly Codegen Units (CGUs):
/// - Single-caller `internal`/`private` helpers (lambdas, tasks, par chunks, mock helpers)
///   are bundled directly into their unique caller's CGU.
/// - Root/user functions become individual 1-function CGUs (up to `MAX_SINGLE_FN_ROOT_CGUS`)
///   so editing a single function recompiles ONLY that fragment.
/// - Imported / `std.*` functions are grouped by module and deterministically hash-bucketed
///   so cold builds parallelize cleanly across cores and cached stdlib `.o`s are shared
///   across all builds and tests.
pub fn partition_into_cgus(
    parsed: &ParsedIrModule,
    root_fn_syms: &HashSet<String>,
    sym_to_module: &HashMap<String, String>,
) -> Vec<CodegenUnit> {
    let n_fns = parsed.functions.len();
    if n_fns == 0 {
        return Vec::new();
    }

    // 1. Build reverse caller map among functions + shared globals
    let mut callers: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n_fns];
    let mut referenced_by_shared_global: HashSet<usize> = HashSet::new();
    for g in parsed.globals.values() {
        if !g.is_private_const {
            for s in &g.referenced_syms {
                if let Some(&idx) = parsed.fn_index.get(s) {
                    referenced_by_shared_global.insert(idx);
                }
            }
        }
    }
    for (caller_idx, f) in parsed.functions.iter().enumerate() {
        for s in &f.referenced_syms {
            if let Some(&callee_idx) = parsed.fn_index.get(s) {
                if callee_idx != caller_idx {
                    callers[callee_idx].insert(caller_idx);
                }
            }
        }
    }

    // 2. Attach single-caller internal/private outlined helpers (`__dm_lambda_*`, `dm_task_*`,
    //    `dm_par_chunk_*`, `dm_cpudisp_*`, `__dm_mock_*`) and `#[multiversion]` clones (`*__mv_*`)
    //    to their unique owner / dispatcher function so target-feature ABIs & local helpers stay together.
    let mut attached_to: Vec<Option<usize>> = vec![None; n_fns];
    for (idx, f) in parsed.functions.iter().enumerate() {
        if let Some((base_sym, _)) = f.sym.split_once("__mv_") {
            if let Some(&disp_idx) = parsed.fn_index.get(base_sym) {
                if disp_idx != idx {
                    attached_to[idx] = Some(disp_idx);
                    continue;
                }
            }
        }
        let is_outlined_helper = f.is_internal_or_private
            && (f.sym.starts_with("__dm_lambda_")
                || f.sym.starts_with("dm_task_")
                || f.sym.starts_with("dm_par_chunk_")
                || f.sym.starts_with("dm_cpudisp_")
                || f.sym.starts_with("__dm_mock_")
                || f.sym.starts_with("__dm_gpu_cpu_"));
        if is_outlined_helper
            && !referenced_by_shared_global.contains(&idx)
            && callers[idx].len() == 1
        {
            if let Some(&parent) = callers[idx].iter().next() {
                attached_to[idx] = Some(parent);
            }
        }
    }

    // Resolve transitive parent chain (guarding against cycles)
    let mut root_owner: Vec<usize> = (0..n_fns).collect();
    for (idx, slot) in root_owner.iter_mut().enumerate() {
        let mut cur = idx;
        let mut steps = 0usize;
        while let Some(p) = attached_to[cur] {
            if p == idx || steps > 16 {
                break;
            }
            cur = p;
            steps += 1;
        }
        *slot = cur;
    }

    let mut clusters: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (idx, &owner) in root_owner.iter().enumerate() {
        clusters.entry(owner).or_default().push(idx);
    }

    // 3. Classify cluster owners into root/user vs imported modules
    let mut root_clusters: Vec<(String, Vec<usize>)> = Vec::new();
    let mut imported_by_mod: BTreeMap<String, Vec<(String, Vec<usize>)>> = BTreeMap::new();

    for (owner_idx, mut members) in clusters {
        members.sort();
        let sym = &parsed.functions[owner_idx].sym;
        let is_root = root_fn_syms.contains(sym)
            || sym == "main"
            || (root_fn_syms.is_empty() && !sym.starts_with("dm_mod_"));
        if is_root {
            root_clusters.push((sym.clone(), members));
        } else {
            let mod_name = sym_to_module
                .get(sym)
                .cloned()
                .unwrap_or_else(|| infer_module_bucket_from_sym(sym));
            imported_by_mod
                .entry(mod_name)
                .or_default()
                .push((sym.clone(), members));
        }
    }

    let mut cgus: Vec<CodegenUnit> = Vec::new();

    // Shared globals + module_asm get a dedicated tiny CGU if any exist
    let has_shared_globals =
        !parsed.module_asms.is_empty() || parsed.globals.values().any(|g| !g.is_private_const);
    if has_shared_globals {
        cgus.push(CodegenUnit {
            label: "__dm_globals".to_string(),
            module_hint: "__globals".to_string(),
            fn_indices: Vec::new(),
            include_shared_globals: true,
        });
    }

    // Root/user clusters: 1 CGU per function (up to MAX_SINGLE_FN_ROOT_CGUS) so any
    // single-function edit compiles ONLY that 1 fragment!
    root_clusters.sort_by(|a, b| a.0.cmp(&b.0));
    if root_clusters.len() <= MAX_SINGLE_FN_ROOT_CGUS {
        for (sym, members) in root_clusters {
            let mod_hint = sym_to_module
                .get(&sym)
                .cloned()
                .unwrap_or_else(|| "__main".to_string());
            cgus.push(CodegenUnit {
                label: format!("fn:{sym}"),
                module_hint: mod_hint,
                fn_indices: members,
                include_shared_globals: false,
            });
        }
    } else {
        // Deterministic hash bucketing for huge user files (>96 fns): editing 1 fn invalidates
        // only 1/64th of the file instead of shifting sequential chunks.
        let num_buckets = 64usize;
        let mut buckets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (sym, members) in root_clusters {
            let b = (hash_str_u64(&sym) as usize) % num_buckets;
            buckets.entry(b).or_default().extend(members);
        }
        for (b, mut members) in buckets {
            members.sort();
            cgus.push(CodegenUnit {
                label: format!("root_bucket:{b}"),
                module_hint: "__main".to_string(),
                fn_indices: members,
                include_shared_globals: false,
            });
        }
    }

    // Imported modules: deterministically bucketed per module so:
    // - small imported modules = 1 CGU per module (great intra-module inlining & cache reuse)
    // - large imported modules = deterministic hash buckets of ~24 fns (parallel cold compile)
    for (mod_name, mut mod_clusters) in imported_by_mod {
        mod_clusters.sort_by(|a, b| a.0.cmp(&b.0));
        let total_fns: usize = mod_clusters.iter().map(|(_, m)| m.len()).sum();
        if total_fns <= IMPORTED_MODULE_BUCKET_SIZE {
            let mut members = Vec::with_capacity(total_fns);
            for (_, m) in mod_clusters {
                members.extend(m);
            }
            members.sort();
            cgus.push(CodegenUnit {
                label: format!("mod:{mod_name}"),
                module_hint: mod_name,
                fn_indices: members,
                include_shared_globals: false,
            });
        } else {
            let num_buckets = total_fns.div_ceil(IMPORTED_MODULE_BUCKET_SIZE).max(2);
            let mut buckets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
            for (sym, members) in mod_clusters {
                let b = (hash_str_u64(&sym) as usize) % num_buckets;
                buckets.entry(b).or_default().extend(members);
            }
            for (b, mut members) in buckets {
                members.sort();
                cgus.push(CodegenUnit {
                    label: format!("mod:{mod_name}#b{b}"),
                    module_hint: mod_name.clone(),
                    fn_indices: members,
                    include_shared_globals: false,
                });
            }
        }
    }

    cgus
}

fn infer_module_bucket_from_sym(sym: &str) -> String {
    if let Some(rest) = sym.strip_prefix("dm_mod_") {
        if let Some(pos) = rest.find("__") {
            return rest[..pos].to_string();
        }
    }
    if let Some(rest) = sym.strip_prefix("dm_") {
        if let Some(pos) = rest.find("__") {
            return format!("type_{}", &rest[..pos]);
        }
    }
    "__shared".to_string()
}

/// Builds a 100% self-contained, deterministic, canonical LLVM IR string for a single CGU.
pub fn build_cgu_ir(
    parsed: &ParsedIrModule,
    cgu: &CodegenUnit,
    cross_cgu_used_syms: &HashSet<String>,
    target_os: TargetOs,
) -> String {
    let mut local_fn_syms: HashSet<&str> = HashSet::with_capacity(cgu.fn_indices.len());
    for &idx in &cgu.fn_indices {
        local_fn_syms.insert(parsed.functions[idx].sym.as_str());
    }

    // 1. Collect directly referenced symbols, types, attribute groups, and metadata IDs
    let mut needed_syms: BTreeSet<String> = BTreeSet::new();
    let mut needed_types: BTreeSet<String> = BTreeSet::new();
    let mut needed_attrs: BTreeSet<usize> = BTreeSet::new();
    let mut needed_mds: BTreeSet<usize> = BTreeSet::new();
    let mut needs_dbg_cu = false;

    for &idx in &cgu.fn_indices {
        let f = &parsed.functions[idx];
        needed_syms.extend(f.referenced_syms.iter().cloned());
        needed_types.extend(f.referenced_types.iter().cloned());
        needed_attrs.extend(f.referenced_attrs.iter().copied());
        needed_mds.extend(f.referenced_mds.iter().copied());
        if f.has_dbg {
            needs_dbg_cu = true;
        }
    }

    if cgu.include_shared_globals {
        for g in parsed.globals.values() {
            if !g.is_private_const {
                needed_syms.extend(g.referenced_syms.iter().cloned());
                needed_types.extend(g.referenced_types.iter().cloned());
            }
        }
    }

    // 2. Transitive closure over private constant globals
    let mut included_priv_consts: BTreeSet<String> = BTreeSet::new();
    let mut sym_queue: VecDeque<String> = needed_syms.iter().cloned().collect();
    while let Some(sym) = sym_queue.pop_front() {
        if let Some(g) = parsed.globals.get(&sym) {
            if g.is_private_const && included_priv_consts.insert(sym) {
                needed_types.extend(g.referenced_types.iter().cloned());
                for r in &g.referenced_syms {
                    if needed_syms.insert(r.clone()) {
                        sym_queue.push_back(r.clone());
                    }
                }
            }
        }
    }

    // 3. Gather external declarations needed by this CGU (runtime/extern + cross-CGU functions)
    let mut ext_decls: BTreeMap<String, String> = BTreeMap::new();
    let mut ext_globals: BTreeMap<String, bool> = BTreeMap::new(); // sym -> is_const

    for sym in &needed_syms {
        if local_fn_syms.contains(sym.as_str()) {
            continue;
        }
        if included_priv_consts.contains(sym) {
            continue;
        }
        if let Some(g) = parsed.globals.get(sym) {
            if !g.is_private_const && !cgu.include_shared_globals {
                ext_globals.insert(sym.clone(), g.is_const);
            }
            continue;
        }
        if let Some(decl_line) = parsed.declarations.get(sym) {
            scan_ir_refs_in_line(
                decl_line,
                &mut BTreeSet::new(),
                &mut needed_types,
                &mut needed_attrs,
                &mut needed_mds,
            );
            ext_decls.insert(sym.clone(), decl_line.clone());
            continue;
        }
        if let Some(&fn_idx) = parsed.fn_index.get(sym) {
            let synth = synthesize_declare_from_header(&parsed.functions[fn_idx].header);
            scan_ir_refs_in_line(
                &synth,
                &mut BTreeSet::new(),
                &mut needed_types,
                &mut needed_attrs,
                &mut needed_mds,
            );
            ext_decls.insert(sym.clone(), synth);
        }
    }

    // 4. Transitive closure over `%Type` definitions
    let mut all_types: BTreeSet<String> = BTreeSet::new();
    let mut type_queue: VecDeque<String> = needed_types
        .into_iter()
        .filter(|t| parsed.type_defs.contains_key(t))
        .collect();
    while let Some(ty) = type_queue.pop_front() {
        if all_types.insert(ty.clone()) {
            if let Some(def_line) = parsed.type_defs.get(&ty) {
                let mut sub_types = BTreeSet::new();
                scan_ir_refs_in_line(
                    def_line,
                    &mut BTreeSet::new(),
                    &mut sub_types,
                    &mut BTreeSet::new(),
                    &mut BTreeSet::new(),
                );
                for st in sub_types {
                    if parsed.type_defs.contains_key(&st) && !all_types.contains(&st) {
                        type_queue.push_back(st);
                    }
                }
            }
        }
    }

    // 5. Deterministic attribute group renumbering (`#0..#k` sorted by attribute text)
    let mut attr_entries: Vec<(String, usize)> = needed_attrs
        .iter()
        .filter_map(|&id| parsed.attr_groups.get(&id).map(|body| (body.clone(), id)))
        .collect();
    attr_entries.sort();
    let mut attr_map: HashMap<usize, usize> = HashMap::with_capacity(attr_entries.len());
    let mut new_attr_defs: Vec<(usize, String)> = Vec::with_capacity(attr_entries.len());
    for (new_id, (body, old_id)) in attr_entries.into_iter().enumerate() {
        attr_map.insert(old_id, new_id);
        new_attr_defs.push((new_id, body));
    }

    // 6. Transitive metadata closure & deterministic BFS renumbering (`!0..#m`)
    let mut md_roots: Vec<usize> = needed_mds.iter().copied().collect();
    if needs_dbg_cu {
        if let Some(ref cu) = parsed.dbg_cu_line {
            let mut extra = BTreeSet::new();
            scan_ir_refs_in_line(cu, &mut BTreeSet::new(), &mut BTreeSet::new(), &mut BTreeSet::new(), &mut extra);
            md_roots.extend(extra);
        }
        if let Some(ref fl) = parsed.module_flags_line {
            let mut extra = BTreeSet::new();
            scan_ir_refs_in_line(fl, &mut BTreeSet::new(), &mut BTreeSet::new(), &mut BTreeSet::new(), &mut extra);
            md_roots.extend(extra);
        }
    }
    let mut md_order: Vec<usize> = Vec::new();
    let mut md_map: HashMap<usize, usize> = HashMap::new();
    let mut md_queue: VecDeque<usize> = md_roots.into_iter().collect();
    while let Some(old_id) = md_queue.pop_front() {
        if md_map.contains_key(&old_id) {
            continue;
        }
        if let Some(rhs) = parsed.metadata_nodes.get(&old_id) {
            let new_id = md_order.len();
            md_map.insert(old_id, new_id);
            md_order.push(old_id);
            let mut sub_mds = BTreeSet::new();
            scan_ir_refs_in_line(
                rhs,
                &mut BTreeSet::new(),
                &mut BTreeSet::new(),
                &mut BTreeSet::new(),
                &mut sub_mds,
            );
            for sm in sub_mds {
                if !md_map.contains_key(&sm) {
                    md_queue.push_back(sm);
                }
            }
        }
    }

    // 7. Assemble deterministic canonical IR
    let mut ir = String::with_capacity(4096);
    for h in &parsed.header_lines {
        ir.push_str(h);
        ir.push('\n');
    }
    ir.push('\n');

    if cgu.include_shared_globals {
        for asm in &parsed.module_asms {
            ir.push_str(asm);
            ir.push('\n');
        }
    }

    for ty in &all_types {
        if let Some(def) = parsed.type_defs.get(ty) {
            ir.push_str(def);
            ir.push('\n');
        }
    }
    if !all_types.is_empty() {
        ir.push('\n');
    }

    // External shared global declarations
    for (gsym, is_const) in &ext_globals {
        let kind = if *is_const { "constant" } else { "global" };
        let _ = writeln!(ir, "@{gsym} = external {kind} i8");
    }
    // Shared global definitions (only in globals CGU)
    if cgu.include_shared_globals {
        for g in parsed.globals.values() {
            if !g.is_private_const {
                let line = if g.is_internal_or_private {
                    promote_global_linkage(&g.line, target_os)
                } else {
                    g.line.clone()
                };
                ir.push_str(&line);
                ir.push('\n');
            }
        }
    }
    // Private constant globals referenced by this CGU
    for psym in &included_priv_consts {
        if let Some(g) = parsed.globals.get(psym) {
            ir.push_str(&g.line);
            ir.push('\n');
        }
    }
    ir.push('\n');

    // External declarations (rewriting `#attr` IDs)
    for decl_line in ext_decls.values() {
        let rewritten = rewrite_attr_and_md_ids(decl_line, &attr_map, &md_map);
        ir.push_str(&rewritten);
        ir.push('\n');
    }
    ir.push('\n');

    // Function definitions sorted by symbol name for 100% order-independence
    let mut sorted_fns: Vec<&IrFunction> = cgu
        .fn_indices
        .iter()
        .map(|&idx| &parsed.functions[idx])
        .collect();
    sorted_fns.sort_by(|a, b| a.sym.cmp(&b.sym));

    for f in sorted_fns {
        let hdr = if f.is_internal_or_private && cross_cgu_used_syms.contains(&f.sym) {
            promote_define_linkage(&f.header, target_os)
        } else {
            f.header.clone()
        };
        ir.push_str(&rewrite_attr_and_md_ids(&hdr, &attr_map, &md_map));
        ir.push('\n');
        ir.push_str(&rewrite_attr_and_md_ids(&f.body, &attr_map, &md_map));
        ir.push('\n');
    }

    // Attribute group definitions
    for (new_id, body) in &new_attr_defs {
        let _ = writeln!(ir, "attributes #{new_id} = {body}");
    }

    // Named & numbered metadata nodes
    if needs_dbg_cu {
        if let Some(ref cu) = parsed.dbg_cu_line {
            ir.push_str(&rewrite_attr_and_md_ids(cu, &attr_map, &md_map));
            ir.push('\n');
        }
        if let Some(ref fl) = parsed.module_flags_line {
            ir.push_str(&rewrite_attr_and_md_ids(fl, &attr_map, &md_map));
            ir.push('\n');
        }
    }
    for (new_id, &old_id) in md_order.iter().enumerate() {
        if let Some(rhs) = parsed.metadata_nodes.get(&old_id) {
            let rewritten = rewrite_attr_and_md_ids(rhs, &attr_map, &md_map);
            let _ = writeln!(ir, "!{new_id} = {rewritten}");
        }
    }

    ir
}

/// Computes the set of function symbols that are referenced from OUTSIDE their owning CGU.
pub fn compute_cross_cgu_used_syms(
    parsed: &ParsedIrModule,
    cgus: &[CodegenUnit],
) -> HashSet<String> {
    let mut sym_to_cgu: HashMap<&str, usize> = HashMap::with_capacity(parsed.functions.len());
    for (cgu_idx, cgu) in cgus.iter().enumerate() {
        for &fn_idx in &cgu.fn_indices {
            sym_to_cgu.insert(parsed.functions[fn_idx].sym.as_str(), cgu_idx);
        }
    }

    let mut cross_used: HashSet<String> = HashSet::new();
    for (cgu_idx, cgu) in cgus.iter().enumerate() {
        for &fn_idx in &cgu.fn_indices {
            for r in &parsed.functions[fn_idx].referenced_syms {
                if let Some(&owner_cgu) = sym_to_cgu.get(r.as_str()) {
                    if owner_cgu != cgu_idx {
                        cross_used.insert(r.clone());
                    }
                }
            }
        }
        if cgu.include_shared_globals {
            for g in parsed.globals.values() {
                if !g.is_private_const {
                    for r in &g.referenced_syms {
                        if let Some(&owner_cgu) = sym_to_cgu.get(r.as_str()) {
                            if owner_cgu != cgu_idx {
                                cross_used.insert(r.clone());
                            }
                        }
                    }
                }
            }
        }
    }
    cross_used
}

// ============================================================================
// Versioned Smart Object Cache (`.dm-cache/objs/`) + Integrity Verification
// ============================================================================

#[derive(Debug, Clone)]
pub struct CachedObjMeta {
    pub schema: String,
    pub compiler_version: String,
    pub compiler_fp: String,
    pub llvm_version: String,
    pub target: String,
    pub opt_level: String,
    pub cpu: String,
    pub features: String,
    pub label: String,
    pub module_hint: String,
    pub symbols: String,
    pub size_bytes: u64,
    pub created_at: u64,
}

impl CachedObjMeta {
    fn serialize(&self) -> String {
        format!(
            "schema={}\ncompiler_version={}\ncompiler_fp={}\nllvm_version={}\ntarget={}\nopt_level={}\ncpu={}\nfeatures={}\nlabel={}\nmodule_hint={}\nsymbols={}\nsize_bytes={}\ncreated_at={}\n",
            self.schema,
            self.compiler_version,
            self.compiler_fp,
            self.llvm_version,
            self.target,
            self.opt_level,
            self.cpu,
            self.features,
            self.label,
            self.module_hint,
            self.symbols,
            self.size_bytes,
            self.created_at,
        )
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut map: HashMap<&str, &str> = HashMap::new();
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim(), v.trim());
            }
        }
        Some(Self {
            schema: (*map.get("schema")?).to_string(),
            compiler_version: (*map.get("compiler_version")?).to_string(),
            compiler_fp: (*map.get("compiler_fp")?).to_string(),
            llvm_version: (*map.get("llvm_version")?).to_string(),
            target: map.get("target").copied().unwrap_or("").to_string(),
            opt_level: map.get("opt_level").copied().unwrap_or("").to_string(),
            cpu: map.get("cpu").copied().unwrap_or("").to_string(),
            features: map.get("features").copied().unwrap_or("").to_string(),
            label: map.get("label").copied().unwrap_or("").to_string(),
            module_hint: map.get("module_hint").copied().unwrap_or("").to_string(),
            symbols: map.get("symbols").copied().unwrap_or("").to_string(),
            size_bytes: map.get("size_bytes")?.parse().ok()?,
            created_at: map.get("created_at").and_then(|s| s.parse().ok()).unwrap_or(0),
        })
    }

    pub fn matches_toolchain(&self, fp: &ToolchainFingerprint) -> bool {
        self.schema == fp.schema
            && self.compiler_version == fp.compiler_version
            && self.compiler_fp == fp.compiler_fp
            && self.llvm_version == fp.llvm_version
    }
}

/// Validates object file magic bytes (ELF, Mach-O, COFF/x64/ARM64, Wasm) so truncated
/// or corrupted cache files are never silently handed to the linker.
pub fn is_valid_object_magic(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    // ELF: 0x7f 'E' 'L' 'F'
    if bytes[..4] == [0x7f, b'E', b'L', b'F'] {
        return true;
    }
    // Mach-O 32/64/universal
    if matches!(
        &bytes[..4],
        [0xcf, 0xfa, 0xed, 0xfe]
            | [0xfe, 0xed, 0xfa, 0xcf]
            | [0xce, 0xfa, 0xed, 0xfe]
            | [0xfe, 0xed, 0xfa, 0xce]
            | [0xca, 0xfe, 0xba, 0xbe]
    ) {
        return true;
    }
    // Wasm: \0asm
    if bytes[..4] == [0x00, b'a', b's', b'm'] {
        return true;
    }
    // COFF object (x86_64 0x8664, i386 0x014c, arm64 0xaa64)
    if matches!(
        &bytes[..2],
        [0x64, 0x86] | [0x4c, 0x01] | [0x64, 0xaa]
    ) {
        return true;
    }
    false
}

/// Computes a strict 128-bit content-addressed key for a single CGU `.o` file.
#[allow(clippy::too_many_arguments)]
pub fn compute_cgu_cache_key(
    fp: &ToolchainFingerprint,
    opt_cfg: &OptConfig,
    cpu: &str,
    mattr_arg: Option<&str>,
    pass_pipeline: Option<&str>,
    backend_args: &[String],
    shared: bool,
    debug_info: bool,
    cgu_ir: &str,
) -> String {
    let mut h = Hasher128::new();
    h.feed_str(&fp.schema);
    h.feed_str(&fp.compiler_version);
    h.feed_str(&fp.compiler_fp);
    h.feed_str(&fp.llvm_version);
    h.feed_str(opt_cfg.target_spec().triple());
    h.feed_str(opt_cfg.level.as_flag());
    h.feed_str(opt_cfg.lto.as_str());
    h.feed_str(cpu);
    h.feed_str(mattr_arg.unwrap_or(""));
    h.feed_str(pass_pipeline.unwrap_or("none"));
    for a in backend_args {
        h.feed_str(a);
    }
    h.feed(&[
        u8::from(shared),
        u8::from(debug_info),
        u8::from(opt_cfg.fast_math),
    ]);
    h.feed_str(cgu_ir);
    h.finish_hex()
}

fn objs_dir(cache_dir: &Path) -> PathBuf {
    cache_dir.join("objs")
}

fn obj_paths(cache_dir: &Path, key: &str) -> (PathBuf, PathBuf) {
    let dir = objs_dir(cache_dir);
    (dir.join(format!("{key}.o")), dir.join(format!("{key}.meta")))
}

/// Verifies and returns an existing cached `.o` path if valid and matching the current toolchain.
pub fn try_get_verified_cached_obj(
    cache_dir: &Path,
    key: &str,
    fp: &ToolchainFingerprint,
) -> Option<PathBuf> {
    let (obj_path, meta_path) = obj_paths(cache_dir, key);
    let meta_text = fs::read_to_string(&meta_path).ok()?;
    let meta = CachedObjMeta::parse(&meta_text)?;
    if !meta.matches_toolchain(fp) {
        return None;
    }
    let file_meta = fs::metadata(&obj_path).ok()?;
    if !file_meta.is_file() || file_meta.len() == 0 || file_meta.len() != meta.size_bytes {
        return None;
    }
    // Verify object header magic (reads only first 4 bytes!)
    use std::io::Read;
    let mut f = fs::File::open(&obj_path).ok()?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).ok()?;
    if !is_valid_object_magic(&magic) {
        return None;
    }
    Some(obj_path)
}

/// Atomically writes `data` to `dst` using a unique temp file in the same directory + rename.
pub fn atomic_write(dst: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = TMP_WRITE_SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = dst.with_extension(format!("tmp.{}.{seq}", std::process::id()));
    fs::write(&tmp, data)?;
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Atomically stores a compiled `.o` file and its versioned `.meta` sidecar into `.dm-cache/objs/`.
pub fn store_cached_obj(
    cache_dir: &Path,
    key: &str,
    built_obj: &Path,
    mut meta: CachedObjMeta,
) -> Option<PathBuf> {
    let bytes = fs::read(built_obj).ok()?;
    if !is_valid_object_magic(&bytes) {
        return None;
    }
    meta.size_bytes = bytes.len() as u64;
    meta.created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let (obj_path, meta_path) = obj_paths(cache_dir, key);
    atomic_write(&obj_path, &bytes).ok()?;
    atomic_write(&meta_path, meta.serialize().as_bytes()).ok()?;
    Some(obj_path)
}

/// Result of compiling all CGUs for a program via the incremental parallel backend.
#[derive(Debug)]
pub struct IncrementalBuildResult {
    pub obj_paths: Vec<PathBuf>,
    pub cgu_total: usize,
    pub cgu_cached: usize,
    pub cgu_compiled: usize,
    pub llvm_opt_ms: u64,
}

/// Compiles a parsed IR module using function/module-fragment CGUs with parallel `opt`+`llc`
/// and optional persistent versioned `.o` caching.
#[allow(clippy::too_many_arguments)]
pub fn compile_module_incremental(
    parsed: &ParsedIrModule,
    root_fn_syms: &HashSet<String>,
    sym_to_module: &HashMap<String, String>,
    opt_cfg: &OptConfig,
    cpu: &str,
    mattr_arg: Option<&str>,
    pass_pipeline: Option<&str>,
    backend_args: &[String],
    shared: bool,
    debug_info: bool,
    cache_dir: Option<&Path>,
    temp_dir: &Path,
) -> Result<IncrementalBuildResult, Vec<Diagnostic>> {
    let t_start = Instant::now();
    let fp = ToolchainFingerprint::current();
    let cgus = partition_into_cgus(parsed, root_fn_syms, sym_to_module);
    let cross_used = compute_cross_cgu_used_syms(parsed, &cgus);
    let target_os = opt_cfg.target_os;

    struct PendingJob {
        idx: usize,
        label: String,
        module_hint: String,
        symbols: String,
        key: String,
        ir: String,
        temp_ll: PathBuf,
        temp_bc: PathBuf,
        temp_o: PathBuf,
    }

    let cgu_total = cgus.len();
    let mut final_objs: Vec<Option<PathBuf>> = vec![None; cgu_total];
    let mut jobs: Vec<PendingJob> = Vec::new();
    let mut cached_count = 0usize;

    for (idx, cgu) in cgus.iter().enumerate() {
        let ir = build_cgu_ir(parsed, cgu, &cross_used, target_os);
        let key = compute_cgu_cache_key(
            fp,
            opt_cfg,
            cpu,
            mattr_arg,
            pass_pipeline,
            backend_args,
            shared,
            debug_info,
            &ir,
        );
        if let Some(cdir) = cache_dir {
            if let Some(hit_path) = try_get_verified_cached_obj(cdir, &key, fp) {
                final_objs[idx] = Some(hit_path);
                cached_count += 1;
                continue;
            }
        }
        let mut syms: Vec<&str> = cgu
            .fn_indices
            .iter()
            .take(6)
            .map(|&fi| parsed.functions[fi].sym.as_str())
            .collect();
        syms.sort();
        let symbols = if cgu.fn_indices.len() > 6 {
            format!("{},+{}", syms.join(","), cgu.fn_indices.len() - 6)
        } else {
            syms.join(",")
        };
        jobs.push(PendingJob {
            idx,
            label: cgu.label.clone(),
            module_hint: cgu.module_hint.clone(),
            symbols,
            key,
            ir,
            temp_ll: temp_dir.join(format!("cgu_{idx}.ll")),
            temp_bc: temp_dir.join(format!("cgu_{idx}.bc")),
            temp_o: temp_dir.join(format!("cgu_{idx}.o")),
        });
    }

    let compiled_count = jobs.len();

    if !jobs.is_empty() {
        let max_workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
            .min(16)
            .min(jobs.len());

        type CguJobResult = Result<(usize, PathBuf), Vec<Diagnostic>>;
        let next_job = AtomicUsize::new(0);
        let results: std::sync::Mutex<Vec<CguJobResult>> =
            std::sync::Mutex::new(Vec::with_capacity(jobs.len()));

        let jobs_ref = &jobs;
        let results_ref = &results;
        let next_ref = &next_job;
        let triple = opt_cfg.target_spec().triple().to_string();
        let opt_flag = opt_cfg.level.as_flag().to_string();
        let is_agg = opt_cfg.level.is_aggressive();
        let is_x86_64 = opt_cfg.target_spec().arch == demantoid_opt::TargetArch::X86_64;
        let generic_cpu = cpu.is_empty() || cpu.eq_ignore_ascii_case("generic");

        std::thread::scope(|scope| {
            for _ in 0..max_workers {
                let triple_ref = &triple;
                let opt_flag_ref = &opt_flag;
                scope.spawn(move || loop {
                    let j_idx = next_ref.fetch_add(1, Ordering::Relaxed);
                    if j_idx >= jobs_ref.len() {
                        break;
                    }
                    let job = &jobs_ref[j_idx];
                    let res = (|| -> Result<(usize, PathBuf), Vec<Diagnostic>> {
                        fs::write(&job.temp_ll, job.ir.as_bytes()).map_err(|e| {
                            vec![Diagnostic::new(
                                format!("failed to write CGU IR `{}`: {e}", job.temp_ll.display()),
                                Span::default(),
                            )
                            .with_code("G0009")]
                        })?;

                        let codegen_in: &Path = if let Some(pipeline) = pass_pipeline {
                            let mut opt_cmd = Command::new("opt");
                            opt_cmd.arg(format!("-passes={pipeline}"));
                            if is_agg {
                                opt_cmd.arg("-enable-loop-distribute");
                                opt_cmd.arg("-enable-loop-flatten");
                                if is_x86_64 {
                                    opt_cmd.arg("-slp-threshold=4");
                                }
                            }
                            opt_cmd.arg(format!("-mtriple={triple_ref}"));
                            if !generic_cpu {
                                opt_cmd.arg(format!("-mcpu={cpu}"));
                            }
                            if let Some(mattr) = mattr_arg {
                                opt_cmd.arg(mattr);
                            }
                            opt_cmd.arg(&job.temp_ll).arg("-o").arg(&job.temp_bc);
                            let out = opt_cmd.output().map_err(|e| {
                                vec![Diagnostic::new(
                                    format!("failed to invoke `opt` for CGU `{}`: {e}", job.label),
                                    Span::default(),
                                )
                                .with_code("G0001")]
                            })?;
                            if !out.status.success() {
                                let err = String::from_utf8_lossy(&out.stderr);
                                return Err(vec![Diagnostic::new(
                                    format!(
                                        "`opt` failed on incremental CGU `{}` (status {}):\n{}",
                                        job.label,
                                        out.status,
                                        err.trim()
                                    ),
                                    Span::default(),
                                )
                                .with_code("G0004")]);
                            }
                            &job.temp_bc
                        } else {
                            &job.temp_ll
                        };

                        let mut llc_cmd = Command::new("llc");
                        llc_cmd
                            .args(backend_args)
                            .arg("-function-sections")
                            .arg("-data-sections")
                            .arg("-filetype=obj")
                            .arg(codegen_in)
                            .arg("-o")
                            .arg(&job.temp_o);
                        let out = llc_cmd.output().map_err(|e| {
                            vec![Diagnostic::new(
                                format!("failed to invoke `llc` for CGU `{}`: {e}", job.label),
                                Span::default(),
                            )
                            .with_code("G0001")]
                        })?;
                        if !out.status.success() {
                            let err = String::from_utf8_lossy(&out.stderr);
                            return Err(vec![Diagnostic::new(
                                format!(
                                    "`llc` failed on incremental CGU `{}` (status {}):\n{}",
                                    job.label,
                                    out.status,
                                    err.trim()
                                ),
                                Span::default(),
                            )
                            .with_code("G0004")]);
                        }

                        // Persist into smart cache (best-effort; falls back to temp `.o` if read-only)
                        let final_path = if let Some(cdir) = cache_dir {
                            let meta = CachedObjMeta {
                                schema: fp.schema.clone(),
                                compiler_version: fp.compiler_version.clone(),
                                compiler_fp: fp.compiler_fp.clone(),
                                llvm_version: fp.llvm_version.clone(),
                                target: triple_ref.clone(),
                                opt_level: opt_flag_ref.clone(),
                                cpu: cpu.to_string(),
                                features: mattr_arg.unwrap_or("").to_string(),
                                label: job.label.clone(),
                                module_hint: job.module_hint.clone(),
                                symbols: job.symbols.clone(),
                                size_bytes: 0,
                                created_at: 0,
                            };
                            store_cached_obj(cdir, &job.key, &job.temp_o, meta)
                                .unwrap_or_else(|| job.temp_o.clone())
                        } else {
                            job.temp_o.clone()
                        };
                        Ok((job.idx, final_path))
                    })();

                    results_ref
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .push(res);
                });
            }
        });

        let mut errors = Vec::new();
        for res in results.into_inner().unwrap_or_else(|e| e.into_inner()) {
            match res {
                Ok((idx, path)) => final_objs[idx] = Some(path),
                Err(mut ds) => errors.append(&mut ds),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }

        // Opportunistic lightweight size guard when we added new entries
        if let Some(cdir) = cache_dir {
            maybe_enforce_cache_budget(cdir);
        }
    }

    let obj_paths: Vec<PathBuf> = final_objs.into_iter().flatten().collect();
    let llvm_opt_ms = t_start.elapsed().as_millis() as u64;

    Ok(IncrementalBuildResult {
        obj_paths,
        cgu_total,
        cgu_cached: cached_count,
        cgu_compiled: compiled_count,
        llvm_opt_ms,
    })
}

/// Opportunistically checks total cache budget when `DM_CACHE_MAX_MB` or default 512 MB is exceeded.
fn maybe_enforce_cache_budget(cache_dir: &Path) {
    let max_bytes = std::env::var("DM_CACHE_MAX_MB")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map(|mb| mb.saturating_mul(1024 * 1024))
        .unwrap_or(DEFAULT_MAX_CACHE_BYTES);
    if max_bytes == 0 {
        return;
    }
    let status = inspect_cache(cache_dir);
    if status.total_bytes > max_bytes {
        let _ = gc_cache(cache_dir, max_bytes);
    }
}

// ============================================================================
// Cache Inspection, Verification, GC & Cleanup API (used by `dm cache`)
// ============================================================================

#[derive(Debug, Clone, Default)]
pub struct CacheStatus {
    pub cache_dir: PathBuf,
    pub obj_entries: usize,
    pub obj_bytes: u64,
    pub bin_entries: usize,
    pub bin_bytes: u64,
    pub verify_entries: usize,
    pub verify_bytes: u64,
    pub stale_entries: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CacheVerifyReport {
    pub checked_objs: usize,
    pub valid_objs: usize,
    pub stale_version_objs: usize,
    pub corrupted_objs: usize,
    pub orphaned_files: usize,
    pub checked_bins: usize,
    pub valid_bins: usize,
    pub checked_verify: usize,
    pub valid_verify: usize,
    pub repaired_files: usize,
    pub reclaimed_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct CacheGcReport {
    pub removed_stale: usize,
    pub removed_orphans: usize,
    pub removed_lru: usize,
    pub reclaimed_bytes: u64,
    pub remaining_bytes: u64,
}

pub fn inspect_cache(cache_dir: &Path) -> CacheStatus {
    let fp = ToolchainFingerprint::current();
    let mut st = CacheStatus {
        cache_dir: cache_dir.to_path_buf(),
        ..Default::default()
    };

    let objs = cache_dir.join("objs");
    if let Ok(rd) = fs::read_dir(&objs) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
            st.obj_bytes += sz;
            if p.extension().and_then(|e| e.to_str()) == Some("o") {
                st.obj_entries += 1;
                let mp = p.with_extension("meta");
                let fresh = fs::read_to_string(&mp)
                    .ok()
                    .and_then(|t| CachedObjMeta::parse(&t))
                    .is_some_and(|m| m.matches_toolchain(fp));
                if !fresh {
                    st.stale_entries += 1;
                }
            }
        }
    }

    // Legacy root `bin_*` + structured `bins/`
    for bdir in [cache_dir.to_path_buf(), cache_dir.join("bins")] {
        if let Ok(rd) = fs::read_dir(&bdir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let name = entry.file_name();
                let n = name.to_string_lossy();
                if n.starts_with("bin_") && !n.ends_with(".meta") && !n.contains(".tmp.") {
                    st.bin_entries += 1;
                    st.bin_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                } else if n.starts_with("bin_") && n.ends_with(".meta") {
                    st.bin_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                }
            }
        }
    }

    let vdir = cache_dir.join("verify");
    if let Ok(rd) = fs::read_dir(&vdir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.is_file() {
                st.verify_entries += 1;
                st.verify_bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }

    st.total_bytes = st.obj_bytes + st.bin_bytes + st.verify_bytes;
    st
}

pub fn verify_cache(cache_dir: &Path, repair: bool) -> CacheVerifyReport {
    let fp = ToolchainFingerprint::current();
    let mut rep = CacheVerifyReport::default();

    let objs = cache_dir.join("objs");
    if let Ok(rd) = fs::read_dir(&objs) {
        let mut o_files = Vec::new();
        let mut meta_files = Vec::new();
        let mut other_files = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            match p.extension().and_then(|e| e.to_str()) {
                Some("o") => o_files.push(p),
                Some("meta") => meta_files.push(p),
                _ => other_files.push(p),
            }
        }
        for p in other_files {
            rep.orphaned_files += 1;
            if repair {
                rep.reclaimed_bytes += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(&p).is_ok() {
                    rep.repaired_files += 1;
                }
            }
        }
        for mp in meta_files {
            let op = mp.with_extension("o");
            if !op.is_file() {
                rep.orphaned_files += 1;
                if repair {
                    rep.reclaimed_bytes += fs::metadata(&mp).map(|m| m.len()).unwrap_or(0);
                    if fs::remove_file(&mp).is_ok() {
                        rep.repaired_files += 1;
                    }
                }
            }
        }
        for op in o_files {
            rep.checked_objs += 1;
            let mp = op.with_extension("meta");
            let parsed_meta = fs::read_to_string(&mp)
                .ok()
                .and_then(|t| CachedObjMeta::parse(&t));
            let Some(meta) = parsed_meta else {
                rep.corrupted_objs += 1;
                if repair {
                    remove_pair(&op, &mp, &mut rep.repaired_files, &mut rep.reclaimed_bytes);
                }
                continue;
            };
            if !meta.matches_toolchain(fp) {
                rep.stale_version_objs += 1;
                if repair {
                    remove_pair(&op, &mp, &mut rep.repaired_files, &mut rep.reclaimed_bytes);
                }
                continue;
            }
            let sz_ok = fs::metadata(&op)
                .map(|m| m.len() == meta.size_bytes && m.len() > 0)
                .unwrap_or(false);
            let magic_ok = fs::File::open(&op)
                .ok()
                .and_then(|mut f| {
                    use std::io::Read;
                    let mut buf = [0u8; 4];
                    f.read_exact(&mut buf).ok()?;
                    Some(is_valid_object_magic(&buf))
                })
                .unwrap_or(false);
            if !sz_ok || !magic_ok {
                rep.corrupted_objs += 1;
                if repair {
                    remove_pair(&op, &mp, &mut rep.repaired_files, &mut rep.reclaimed_bytes);
                }
            } else {
                rep.valid_objs += 1;
            }
        }
    }

    for bdir in [cache_dir.to_path_buf(), cache_dir.join("bins")] {
        if let Ok(rd) = fs::read_dir(&bdir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let n = entry.file_name().to_string_lossy().to_string();
                if !n.starts_with("bin_") || n.ends_with(".meta") {
                    continue;
                }
                rep.checked_bins += 1;
                let ok = fs::metadata(&p).map(|m| m.len() > 0).unwrap_or(false);
                if ok {
                    rep.valid_bins += 1;
                } else if repair {
                    rep.reclaimed_bytes += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    if fs::remove_file(&p).is_ok() {
                        rep.repaired_files += 1;
                    }
                }
            }
        }
    }

    let vdir = cache_dir.join("verify");
    if let Ok(rd) = fs::read_dir(&vdir) {
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            rep.checked_verify += 1;
            let text = fs::read_to_string(&p).unwrap_or_default();
            let valid = text.contains(&format!("compiler_fp={}", fp.compiler_fp))
                && text.contains(&format!("schema={}", fp.schema));
            if valid {
                rep.valid_verify += 1;
            } else {
                rep.stale_version_objs += 1;
                if repair {
                    rep.reclaimed_bytes += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                    if fs::remove_file(&p).is_ok() {
                        rep.repaired_files += 1;
                    }
                }
            }
        }
    }

    rep
}

fn remove_pair(a: &Path, b: &Path, count: &mut usize, bytes: &mut u64) {
    for p in [a, b] {
        if let Ok(m) = fs::metadata(p) {
            *bytes += m.len();
            if fs::remove_file(p).is_ok() {
                *count += 1;
            }
        }
    }
}

pub fn gc_cache(cache_dir: &Path, max_bytes: u64) -> CacheGcReport {
    let mut rep = CacheGcReport::default();
    let vrep = verify_cache(cache_dir, true);
    rep.removed_stale = vrep.stale_version_objs;
    rep.removed_orphans = vrep.orphaned_files + vrep.corrupted_objs;
    rep.reclaimed_bytes = vrep.reclaimed_bytes;

    // Collect remaining entries sorted oldest-first for LRU eviction
    let mut entries: Vec<(SystemTime, u64, Vec<PathBuf>)> = Vec::new();
    let mut total: u64 = 0;

    let objs = cache_dir.join("objs");
    if let Ok(rd) = fs::read_dir(&objs) {
        for entry in rd.flatten() {
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) == Some("o") {
                let mp = p.with_extension("meta");
                let m = entry.metadata().ok();
                let sz = m.as_ref().map(|x| x.len()).unwrap_or(0)
                    + fs::metadata(&mp).map(|x| x.len()).unwrap_or(0);
                let t = m
                    .and_then(|x| x.modified().ok())
                    .unwrap_or(UNIX_EPOCH);
                total += sz;
                entries.push((t, sz, vec![p, mp]));
            }
        }
    }

    for bdir in [cache_dir.to_path_buf(), cache_dir.join("bins")] {
        if let Ok(rd) = fs::read_dir(&bdir) {
            for entry in rd.flatten() {
                let p = entry.path();
                let n = entry.file_name().to_string_lossy().to_string();
                if p.is_file() && n.starts_with("bin_") && !n.ends_with(".meta") {
                    let m = entry.metadata().ok();
                    let sz = m.as_ref().map(|x| x.len()).unwrap_or(0);
                    let t = m
                        .and_then(|x| x.modified().ok())
                        .unwrap_or(UNIX_EPOCH);
                    total += sz;
                    entries.push((t, sz, vec![p]));
                }
            }
        }
    }

    let target_bytes = max_bytes.saturating_mul(85) / 100;
    if total > max_bytes {
        entries.sort_by_key(|(t, _, _)| *t);
        for (_, sz, paths) in entries {
            if total <= target_bytes {
                break;
            }
            for p in paths {
                let _ = fs::remove_file(&p);
            }
            total = total.saturating_sub(sz);
            rep.removed_lru += 1;
            rep.reclaimed_bytes += sz;
        }
    }
    rep.remaining_bytes = total;
    rep
}

pub fn clean_cache(cache_dir: &Path) -> (usize, u64) {
    let mut removed = 0usize;
    let mut bytes = 0u64;
    for sub in ["objs", "bins", "verify"] {
        let dir = cache_dir.join(sub);
        if let Ok(rd) = fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let p = entry.path();
                if p.is_file() {
                    bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                    if fs::remove_file(&p).is_ok() {
                        removed += 1;
                    }
                }
            }
        }
    }
    if let Ok(rd) = fs::read_dir(cache_dir) {
        for entry in rd.flatten() {
            let p = entry.path();
            let n = entry.file_name().to_string_lossy().to_string();
            if p.is_file() && n.starts_with("bin_") {
                bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
                if fs::remove_file(&p).is_ok() {
                    removed += 1;
                }
            }
        }
    }
    (removed, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_build_deterministic_fragments_isolate_function_edits() {
        let ir_v1 = r#"target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"

%struct.Pair = type { i64, i64 }

@.str.aaa = private unnamed_addr constant [4 x i8] c"one\00", align 1
@.str.bbb = private unnamed_addr constant [4 x i8] c"two\00", align 1

declare void @dm_puts_i64(i64) #0

define internal fastcc i64 @dm_fn_alpha(i64 %arg_x) #0 willreturn nofree nosync memory(none) {
entry:
  %t0 = add i64 %arg_x, 1
  ret i64 %t0
}

define internal fastcc i64 @dm_fn_beta(i64 %arg_x) #0 willreturn nofree nosync memory(none) {
entry:
  %t0 = mul i64 %arg_x, 7
  ret i64 %t0
}

define i32 @main() #0 {
entry:
  %a = call fastcc i64 @dm_fn_alpha(i64 5)
  %b = call fastcc i64 @dm_fn_beta(i64 %a)
  call void @dm_puts_i64(i64 %b)
  ret i32 0
}

attributes #0 = { nounwind }
"#;
        let ir_v2 = ir_v1.replace("add i64 %arg_x, 1", "add i64 %arg_x, 99");

        let p1 = ParsedIrModule::parse(ir_v1);
        let p2 = ParsedIrModule::parse(&ir_v2);
        let roots: HashSet<String> = ["dm_fn_alpha", "dm_fn_beta", "main"]
            .into_iter()
            .map(String::from)
            .collect();
        let mods = HashMap::new();

        let cgus1 = partition_into_cgus(&p1, &roots, &mods);
        let cgus2 = partition_into_cgus(&p2, &roots, &mods);
        let cross1 = compute_cross_cgu_used_syms(&p1, &cgus1);
        let cross2 = compute_cross_cgu_used_syms(&p2, &cgus2);

        assert_eq!(cgus1.len(), 3);
        let mut by_label1 = HashMap::new();
        for c in &cgus1 {
            by_label1.insert(c.label.clone(), build_cgu_ir(&p1, c, &cross1, TargetOs::Linux));
        }
        let mut by_label2 = HashMap::new();
        for c in &cgus2 {
            by_label2.insert(c.label.clone(), build_cgu_ir(&p2, c, &cross2, TargetOs::Linux));
        }

        // Only `dm_fn_alpha` changed; `dm_fn_beta` and `main` MUST have byte-identical CGU IR!
        assert_ne!(by_label1["fn:dm_fn_alpha"], by_label2["fn:dm_fn_alpha"]);
        assert_eq!(by_label1["fn:dm_fn_beta"], by_label2["fn:dm_fn_beta"]);
        assert_eq!(by_label1["fn:main"], by_label2["fn:main"]);

        // Cross-CGU internal functions must be promoted to `hidden` and declared in callers
        assert!(by_label1["fn:dm_fn_alpha"].contains("define hidden fastcc i64 @dm_fn_alpha"));
        assert!(by_label1["fn:main"].contains("declare fastcc i64 @dm_fn_alpha"));
    }

    #[test]
    fn cache_verify_detects_corruption_and_repairs() {
        let dir = std::env::temp_dir().join(format!(
            "dm_inc_cache_verify_{}_{}",
            std::process::id(),
            TMP_WRITE_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        let fp = ToolchainFingerprint::current();

        // Write one valid ELF-magic object and one corrupted object
        let valid_obj = dir.join("valid_src.o");
        fs::create_dir_all(&dir).unwrap();
        fs::write(&valid_obj, [0x7f, b'E', b'L', b'F', 2, 1, 1, 0]).unwrap();
        let meta = CachedObjMeta {
            schema: fp.schema.clone(),
            compiler_version: fp.compiler_version.clone(),
            compiler_fp: fp.compiler_fp.clone(),
            llvm_version: fp.llvm_version.clone(),
            target: "x86_64-pc-linux-gnu".to_string(),
            opt_level: "-O2".to_string(),
            cpu: "generic".to_string(),
            features: String::new(),
            label: "fn:good".to_string(),
            module_hint: "Main".to_string(),
            symbols: "good".to_string(),
            size_bytes: 0,
            created_at: 0,
        };
        assert!(store_cached_obj(&dir, "aaaa", &valid_obj, meta.clone()).is_some());
        assert!(try_get_verified_cached_obj(&dir, "aaaa", fp).is_some());

        // Write corrupted `.o` directly
        let (bad_o, bad_m) = obj_paths(&dir, "bbbb");
        fs::write(&bad_o, b"NOT_AN_ELF").unwrap();
        fs::write(&bad_m, meta.serialize()).unwrap();
        assert!(try_get_verified_cached_obj(&dir, "bbbb", fp).is_none());

        let rep = verify_cache(&dir, true);
        assert_eq!(rep.checked_objs, 2);
        assert_eq!(rep.valid_objs, 1);
        assert_eq!(rep.corrupted_objs, 1);
        assert!(rep.repaired_files >= 2);
        assert!(!bad_o.exists());
        assert!(try_get_verified_cached_obj(&dir, "aaaa", fp).is_some());

        let _ = fs::remove_dir_all(&dir);
    }
}
