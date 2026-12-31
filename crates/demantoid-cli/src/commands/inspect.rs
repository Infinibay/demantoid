//! `dm inspect <lib.so|dylib|dll> [--check-header <file.dmh>] [--json]`
//!
//! Static, zero-execution binary inspector for Demantoid Native Dynamic Libraries (DLLD).
//! Scans the compiled `.so` / `.dylib` / `.dll` for the embedded `DMMETA v1` section,
//! validates its self-hash (`abi_hash`), and optionally cross-checks a companion `.dmh`
//! interface header against the binary.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use demantoid_ast::dm_meta::{
    param_mode_name, parse_dmh_headers, sha256_hex, DmMetaModule, DM_CAP_ENV, DM_CAP_FFI,
    DM_CAP_FS, DM_CAP_GPU, DM_CAP_NET, DM_CAP_PROC, DM_CAP_SYNC, DM_CAP_UNSAFE,
    DM_FLAG_FREESTANDING, DM_FLAG_NO_ALLOC, DM_FLAG_VERIFIED_ALL, DM_FN_TOTAL, DM_FN_VERIFIED,
    DM_META_MAGIC, DM_TY_HAS_DROP, DM_TY_LINEAR, DM_TY_REPR_C, DM_TY_VIEW,
};

use crate::util::cli_error;

pub(crate) fn extract_dm_meta_from_binary(bytes: &[u8]) -> Result<DmMetaModule, String> {
    let mut start = 0usize;
    let mut last_err: Option<String> = None;
    while start + DM_META_MAGIC.len() <= bytes.len() {
        let Some(rel) = bytes[start..]
            .windows(DM_META_MAGIC.len())
            .position(|w| w == DM_META_MAGIC)
        else {
            break;
        };
        let pos = start + rel;
        match DmMetaModule::decode(&bytes[pos..]) {
            Ok(meta) => {
                let recomputed = meta.compute_abi_hash();
                if meta.abi_hash == recomputed {
                    return Ok(meta);
                }
                last_err = Some(format!(
                    "embedded DMMETA abi_hash mismatch (stored={}, computed={})",
                    meta.abi_hash, recomputed
                ));
            }
            Err(e) => {
                last_err = Some(e);
            }
        }
        start = pos + 1;
    }
    Err(last_err.unwrap_or_else(|| {
        "no DMMETA v1 section found (not a Demantoid dynamic library — build with `--shared --dm-abi`)"
            .to_string()
    }))
}

fn format_caps(mask: u64) -> Vec<&'static str> {
    let mut out = Vec::new();
    if (mask & DM_CAP_FS) != 0 {
        out.push("Fs");
    }
    if (mask & DM_CAP_NET) != 0 {
        out.push("Net");
    }
    if (mask & DM_CAP_PROC) != 0 {
        out.push("Process");
    }
    if (mask & DM_CAP_ENV) != 0 {
        out.push("Env");
    }
    if (mask & DM_CAP_FFI) != 0 {
        out.push("Ffi");
    }
    if (mask & DM_CAP_UNSAFE) != 0 {
        out.push("Unsafe");
    }
    if (mask & DM_CAP_GPU) != 0 {
        out.push("Gpu");
    }
    if (mask & DM_CAP_SYNC) != 0 {
        out.push("Sync");
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

pub(crate) fn cmd_inspect(args: &[String]) -> ExitCode {
    let mut bin_path: Option<PathBuf> = None;
    let mut check_header: Option<PathBuf> = None;
    let mut json_mode = false;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--json" => {
                json_mode = true;
                i += 1;
            }
            "--check-header" if i + 1 < args.len() => {
                check_header = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--check-header" => {
                cli_error(
                    "C0001",
                    "option `--check-header` requires a `.dmh` path",
                    Some("usage: `dm inspect <lib.so|dylib|dll> [--check-header <file.dmh>] [--json]`"),
                );
                return ExitCode::FAILURE;
            }
            other if other.starts_with('-') => {
                cli_error(
                    "C0001",
                    &format!("unknown option `{other}` for `dm inspect`"),
                    Some("usage: `dm inspect <lib.so|dylib|dll> [--check-header <file.dmh>] [--json]`"),
                );
                return ExitCode::FAILURE;
            }
            other => {
                if bin_path.is_some() {
                    cli_error(
                        "C0001",
                        &format!("`dm inspect` accepts only one library path (unexpected `{other}`)"),
                        None,
                    );
                    return ExitCode::FAILURE;
                }
                bin_path = Some(PathBuf::from(other));
                i += 1;
            }
        }
    }

    let Some(path) = bin_path else {
        cli_error(
            "C0002",
            "`dm inspect` requires a shared library path",
            Some("usage: `dm inspect <lib.so|dylib|dll> [--check-header <file.dmh>] [--json]`"),
        );
        return ExitCode::FAILURE;
    };

    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            cli_error(
                "C0002",
                &format!("failed to read `{}`: {e}", path.display()),
                None,
            );
            return ExitCode::FAILURE;
        }
    };

    let bin_sha = sha256_hex(&bytes);
    let meta = match extract_dm_meta_from_binary(&bytes) {
        Ok(m) => m,
        Err(msg) => {
            cli_error("C0010", &format!("{}: {msg}", path.display()), None);
            return ExitCode::FAILURE;
        }
    };

    // Optional `.dmh` header verification
    let mut header_errors: Vec<String> = Vec::new();
    if let Some(ref hdr_path) = check_header {
        match std::fs::read_to_string(hdr_path) {
            Ok(src) => {
                let hdrs = parse_dmh_headers(&src);
                if let Some(h_abi) = hdrs.get("abi_hash") {
                    if h_abi != &meta.abi_hash {
                        header_errors.push(format!(
                            "abi_hash mismatch: header={h_abi}, binary={}",
                            meta.abi_hash
                        ));
                    }
                } else {
                    header_errors.push("header missing `#!dmh abi_hash=...`".to_string());
                }
                if let Some(h_specs) = hdrs.get("specs_hash") {
                    if h_specs != &meta.specs_hash {
                        header_errors.push(format!(
                            "specs_hash mismatch: header={h_specs}, binary={}",
                            meta.specs_hash
                        ));
                    }
                }
                if let Some(h_bin) = hdrs.get("binary_sha256") {
                    if h_bin != &bin_sha {
                        header_errors.push(format!(
                            "binary_sha256 mismatch: header={h_bin}, binary={bin_sha}"
                        ));
                    }
                }
                if let Some(h_no_alloc) = hdrs.get("no_alloc") {
                    let actual = if (meta.flags & DM_FLAG_NO_ALLOC) != 0 {
                        "true"
                    } else {
                        "false"
                    };
                    if h_no_alloc != actual {
                        header_errors.push(format!(
                            "no_alloc mismatch: header={h_no_alloc}, binary={actual}"
                        ));
                    }
                }
                if let Some(h_target) = hdrs.get("target") {
                    if h_target != &meta.target_triple {
                        header_errors.push(format!(
                            "target mismatch: header={h_target}, binary={}",
                            meta.target_triple
                        ));
                    }
                }
            }
            Err(e) => {
                header_errors.push(format!("failed to read `{}`: {e}", hdr_path.display()));
            }
        }
    }

    let caps = format_caps(meta.capabilities);
    let no_alloc = (meta.flags & DM_FLAG_NO_ALLOC) != 0;
    let freestanding = (meta.flags & DM_FLAG_FREESTANDING) != 0;
    let verified_all = (meta.flags & DM_FLAG_VERIFIED_ALL) != 0;

    if json_mode {
        print_json(&path, &bin_sha, &meta, &caps, no_alloc, freestanding, verified_all, &header_errors);
    } else {
        println!("Demantoid Native Dynamic Library: {}", path.display());
        println!("  module:       {}", meta.module_name);
        println!("  abi_version:  {}", meta.abi_version);
        println!("  compiler:     dm {}", meta.compiler_version);
        println!("  target:       {}", meta.target_triple);
        println!("  no_alloc:     {no_alloc}");
        println!("  freestanding: {freestanding}");
        println!("  verified_all: {verified_all}");
        println!(
            "  capabilities: {}",
            if caps.is_empty() {
                "none (pure)".to_string()
            } else {
                caps.join(", ")
            }
        );
        println!("  abi_hash:     {}", meta.abi_hash);
        println!(
            "  specs_hash:   {}",
            if meta.specs_hash.is_empty() {
                "(none)"
            } else {
                &meta.specs_hash
            }
        );
        println!("  binary_sha256:{bin_sha}");

        if !meta.types.is_empty() {
            println!("\nExported Types ({}):", meta.types.len());
            for t in &meta.types {
                let mut tags = Vec::new();
                if (t.flags & DM_TY_LINEAR) != 0 {
                    tags.push("linear");
                }
                if (t.flags & DM_TY_VIEW) != 0 {
                    tags.push("view");
                }
                if (t.flags & DM_TY_REPR_C) != 0 {
                    tags.push("repr(C)");
                }
                if (t.flags & DM_TY_HAS_DROP) != 0 {
                    tags.push("Drop");
                }
                let tag_s = if tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", tags.join(", "))
                };
                println!(
                    "  struct {}{tag_s} (size={}, align={})",
                    t.name, t.size, t.align
                );
                for (fname, fty, off) in &t.fields {
                    println!("    +{off}: {fname}: {fty}");
                }
                for inv in &t.invariants {
                    println!("    invariant {inv}");
                }
            }
        }

        if !meta.symbols.is_empty() {
            println!("\nExported Symbols ({}):", meta.symbols.len());
            for s in &meta.symbols {
                let mut tags = Vec::new();
                if (s.fn_flags & DM_FN_VERIFIED) != 0 {
                    tags.push("verified");
                }
                if (s.fn_flags & DM_FN_TOTAL) != 0 {
                    tags.push("total");
                }
                let tag_s = if tags.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", tags.join(" "))
                };
                let params: Vec<String> = s
                    .params
                    .iter()
                    .map(|p| {
                        let lin = if p.is_linear { " linear" } else { "" };
                        format!(
                            "{}{lin} {}: {}",
                            param_mode_name(p.mode),
                            p.name,
                            p.type_str
                        )
                    })
                    .collect();
                println!(
                    "  {} -> {}({}){tag_s} -> {}",
                    s.exported_sym,
                    s.qualified_name,
                    params.join(", "),
                    s.ret_type
                );
                for req in &s.requires {
                    println!("    requires {req}");
                }
                for ens in &s.ensures {
                    println!("    ensures  {ens}");
                }
            }
        }

        if let Some(ref hdr) = check_header {
            if header_errors.is_empty() {
                println!("\nHEADER CHECK: PASS ({})", hdr.display());
            } else {
                eprintln!("\nHEADER CHECK: FAIL ({})", hdr.display());
                for err in &header_errors {
                    eprintln!("  error[C0011]: {err}");
                }
            }
        }
    }

    if !header_errors.is_empty() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[allow(clippy::too_many_arguments)]
fn print_json(
    path: &Path,
    bin_sha: &str,
    meta: &DmMetaModule,
    caps: &[&str],
    no_alloc: bool,
    freestanding: bool,
    verified_all: bool,
    header_errors: &[String],
) {
    let caps_json: Vec<String> = caps.iter().map(|c| json_escape(c)).collect();
    let errs_json: Vec<String> = header_errors.iter().map(|e| json_escape(e)).collect();
    println!("{{");
    println!("  \"path\": {},", json_escape(&path.display().to_string()));
    println!("  \"module\": {},", json_escape(&meta.module_name));
    println!("  \"abi_version\": {},", meta.abi_version);
    println!("  \"compiler\": {},", json_escape(&meta.compiler_version));
    println!("  \"target\": {},", json_escape(&meta.target_triple));
    println!("  \"no_alloc\": {no_alloc},");
    println!("  \"freestanding\": {freestanding},");
    println!("  \"verified_all\": {verified_all},");
    println!("  \"capabilities\": [{}],", caps_json.join(", "));
    println!("  \"abi_hash\": {},", json_escape(&meta.abi_hash));
    println!("  \"specs_hash\": {},", json_escape(&meta.specs_hash));
    println!("  \"binary_sha256\": {},", json_escape(bin_sha));
    println!("  \"types_count\": {},", meta.types.len());
    println!("  \"symbols_count\": {},", meta.symbols.len());
    println!("  \"header_errors\": [{}]", errs_json.join(", "));
    println!("}}");
}
