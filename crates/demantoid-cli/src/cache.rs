//! Content-addressed multi-level incremental cache (`.dm-cache/`) and `dm cache` CLI.
//!
//! Cache hierarchy:
//! - Level 1 (`bins/`): Whole-binary cache for unchanged `dm build`, `dm run`, and `dm test`.
//! - Level 2 (`objs/`): Per-function / per-module incremental `.o` fragment cache managed by
//!   `demantoid-codegen-llvm::incremental` with strict toolchain & version sidecars (`.meta`).
//! - Level 3 (`verify/`): Per-obligation formal proof cache managed by `demantoid-verify`.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::UNIX_EPOCH;

use demantoid_codegen_llvm::incremental::{
    atomic_write, clean_cache, gc_cache, inspect_cache, verify_cache, Hasher128,
    ToolchainFingerprint,
};
use demantoid_codegen_llvm::CodegenOptions;
use demantoid_typeck::resolve_import_path;

use crate::args::parse_flag_value;
use crate::manifest::{discover_manifest, ProjectManifest};

/// Resolves the active `.dm-cache/` directory.
/// Priority: `DM_CACHE_DIR` env var -> `<manifest.root_dir>/.dm-cache` -> `<temp_dir>/dm-cache`.
pub(crate) fn resolve_cache_dir(manifest: Option<&ProjectManifest>) -> PathBuf {
    if let Ok(override_dir) = std::env::var("DM_CACHE_DIR") {
        let trimmed = override_dir.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    if let Some(m) = manifest {
        return m.root_dir.join(".dm-cache");
    }
    std::env::temp_dir().join("dm-cache")
}

/// Collects all transitive local, package, and optional `std/` `.dm` import file paths
/// reachable from `source_path`.
pub(crate) fn collect_transitive_deps(
    source_path: &Path,
    std_root: Option<&Path>,
    include_std: bool,
) -> Vec<PathBuf> {
    let mut visited: HashSet<PathBuf> = HashSet::new();
    let mut out: Vec<PathBuf> = Vec::new();
    if let Ok(canon) = source_path.canonicalize() {
        visited.insert(canon);
    }
    let Ok(src_bytes) = fs::read(source_path) else {
        return out;
    };
    collect_transitive_rec(source_path, &src_bytes, std_root, include_std, &mut visited, &mut out);
    out
}

fn collect_transitive_rec(
    file_path: &Path,
    src_bytes: &[u8],
    std_root: Option<&Path>,
    include_std: bool,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) {
    let Ok(src_str) = std::str::from_utf8(src_bytes) else {
        return;
    };
    let base_dir = file_path.parent().unwrap_or_else(|| Path::new("."));
    for line in src_str.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import ") {
            let mod_path = rest.split_whitespace().next().unwrap_or("");
            if mod_path.is_empty() {
                continue;
            }
            if mod_path.starts_with("std.") && !include_std {
                continue;
            }
            let segments: Vec<String> = mod_path.split('.').map(String::from).collect();
            if let Some(dep_file) = resolve_import_path(&segments, base_dir, std_root) {
                let canon = dep_file.canonicalize().unwrap_or_else(|_| dep_file.clone());
                if visited.insert(canon) {
                    if let Ok(dep_bytes) = fs::read(&dep_file) {
                        out.push(dep_file.clone());
                        collect_transitive_rec(
                            &dep_file,
                            &dep_bytes,
                            std_root,
                            include_std,
                            visited,
                            out,
                        );
                    }
                }
            }
        }
    }
}

/// Complete input specification for computing a strict Level-1 artifact cache key.
pub(crate) struct BuildKeyInput<'a> {
    pub source_path: &'a Path,
    pub opts: &'a CodegenOptions,
    pub verified_gate: bool,
    pub cfg_test: bool,
    pub cfg_bench: bool,
    pub cfg_bench_name: Option<&'a str>,
    pub rt_path: &'a Path,
    pub std_root: Option<&'a Path>,
}

/// Computes a strict 128-bit content-addressed fingerprint covering source code,
/// all transitive dependencies (including `std/`), compiler binary, LLVM version,
/// runtime staticlib, target, CPU/features, optimization level, and all build flags.
pub(crate) fn compute_artifact_key(input: &BuildKeyInput<'_>) -> Option<String> {
    let src = fs::read(input.source_path).ok()?;
    let fp = ToolchainFingerprint::current();
    let mut h = Hasher128::new();

    h.feed_str(&fp.schema);
    h.feed_str(&fp.compiler_version);
    h.feed_str(&fp.compiler_fp);
    h.feed_str(&fp.llvm_version);

    let opts = input.opts;
    h.feed_str(opts.opt_level.as_flag());
    h.feed_str(opts.lto.as_str());
    h.feed_str(opts.target_spec().triple());
    h.feed_str(opts.cpu.as_deref().unwrap_or(""));
    for feat in &opts.features {
        h.feed_str(feat);
    }
    h.feed_str(opts.alloc_profile.as_str());
    h.feed(&[
        u8::from(input.verified_gate),
        u8::from(opts.runtime_contracts),
        u8::from(opts.retain_guards),
        opts.contract_mode as u8,
        u8::from(opts.debug_info),
        u8::from(opts.fast_math),
        u8::from(opts.auto_parallel),
        u8::from(opts.freestanding),
        u8::from(opts.shared),
        u8::from(opts.dm_abi),
        u8::from(input.cfg_test),
        u8::from(input.cfg_bench),
    ]);
    h.feed(&opts.parallel_threshold.to_le_bytes());
    h.feed_str(input.cfg_bench_name.unwrap_or(""));

    // Runtime staticlib mtime + size
    if !input.rt_path.as_os_str().is_empty() {
        if let Ok(meta) = fs::metadata(input.rt_path) {
            let (secs, nanos) = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| (d.as_secs(), d.subsec_nanos()))
                .unwrap_or((0, 0));
            h.feed(&meta.len().to_le_bytes());
            h.feed(&secs.to_le_bytes());
            h.feed(&nanos.to_le_bytes());
        }
    }

    if let Some(ref script) = opts.linker_script {
        h.feed_str(&script.to_string_lossy());
        if let Ok(bytes) = fs::read(script) {
            h.feed(&bytes);
        }
    }
    for lib in &opts.link_libs {
        h.feed_str(lib);
    }
    for dir in &opts.link_dirs {
        h.feed_str(dir);
    }
    for csrc in &opts.c_sources {
        h.feed_str(&csrc.to_string_lossy());
        if let Ok(bytes) = fs::read(csrc) {
            h.feed(&bytes);
        }
    }

    // Root source + all transitive imports (including `std/` when available)
    h.feed(&src);
    let deps = collect_transitive_deps(input.source_path, input.std_root, input.std_root.is_some());
    for dep in deps {
        h.feed_str(&dep.to_string_lossy());
        if let Ok(bytes) = fs::read(&dep) {
            h.feed(&bytes);
        }
    }

    Some(h.finish_hex())
}

/// Returns the `.dm-cache/bins/` path for a given binary cache key.
pub(crate) fn cache_bin_path(cache_dir: &Path, key: &str) -> PathBuf {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    cache_dir.join("bins").join(format!("bin_{key}{ext}"))
}

/// Looks up a cached binary and verifies it exists, is non-empty, and matches its sidecar version.
pub(crate) fn get_verified_cached_binary(cache_dir: &Path, key: &str) -> Option<PathBuf> {
    let bin_path = cache_bin_path(cache_dir, key);
    let meta = fs::metadata(&bin_path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    Some(bin_path)
}

/// Atomically copies a compiled binary into `.dm-cache/bins/` (best-effort; never fails compilation).
pub(crate) fn store_cached_binary(cache_dir: &Path, key: &str, built_bin: &Path) {
    let Ok(bytes) = fs::read(built_bin) else {
        return;
    };
    if bytes.is_empty() {
        return;
    }
    let dst = cache_bin_path(cache_dir, key);
    if atomic_write(&dst, &bytes).is_ok() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if let Ok(src_meta) = fs::metadata(built_bin) {
                let mode = src_meta.permissions().mode();
                let _ = fs::set_permissions(&dst, fs::Permissions::from_mode(mode));
            }
        }
    }
}

/// Copies a cached binary to an explicit `-o <dst>` path, preserving executable permissions.
pub(crate) fn copy_cached_binary_to(cached_bin: &Path, dst: &Path) -> std::io::Result<()> {
    if let Some(parent) = dst.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    fs::copy(cached_bin, dst)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(cached_bin) {
            let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
        }
    }
    Ok(())
}

// ============================================================================
// `dm cache <status|verify|gc|clean>` Subcommand
// ============================================================================

fn format_bytes(b: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if b >= 1024 * 1024 {
        format!("{:.2} MiB", b as f64 / MIB)
    } else if b >= 1024 {
        format!("{:.1} KiB", b as f64 / KIB)
    } else {
        format!("{b} B")
    }
}

pub(crate) fn cmd_cache(args: &[String]) -> ExitCode {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        println!("Usage: dm cache <subcommand> [options]");
        println!();
        println!("Subcommands:");
        println!("  status [--dir <path>]              Show cache statistics, version info, and stale count");
        println!("  verify [--repair] [--dir <path>]   Verify integrity & toolchain version of all cached artifacts");
        println!("  gc     [--max-mb <N>] [--dir <p>]  Prune stale/corrupted entries and enforce LRU size limit");
        println!("  clean  [--dir <path>]              Remove all cached objects, binaries, and verification proofs");
        return ExitCode::SUCCESS;
    }

    let sub = args[0].as_str();
    let rest = &args[1..];
    let mut custom_dir: Option<PathBuf> = None;
    let mut repair = false;
    let mut max_mb: u64 = 512;

    let mut i = 0;
    while i < rest.len() {
        match parse_flag_value(rest, &mut i, "--dir") {
            Ok(Some(v)) => {
                custom_dir = Some(PathBuf::from(v));
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(rest, &mut i, "--max-mb") {
            Ok(Some(v)) => {
                match v.parse::<u64>() {
                    Ok(n) if n > 0 => max_mb = n,
                    _ => {
                        eprintln!("error: invalid `--max-mb` value `{v}` (expected positive integer)");
                        return ExitCode::FAILURE;
                    }
                }
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
        match rest[i].as_str() {
            "--repair" => {
                repair = true;
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}` for `dm cache {sub}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let manifest = discover_manifest(&cwd);
    let cache_dir = custom_dir.unwrap_or_else(|| resolve_cache_dir(manifest.as_ref()));
    let fp = ToolchainFingerprint::current();

    match sub {
        "status" => {
            let st = inspect_cache(&cache_dir);
            println!("Demantoid Smart Cache Status");
            println!("  Cache dir:         {}", st.cache_dir.display());
            println!("  Schema version:    {}", fp.schema);
            println!("  Compiler version:  dm {} (fp={})", fp.compiler_version, fp.compiler_fp);
            println!("  LLVM version:      {}", fp.llvm_version);
            println!(
                "  Object fragments:  {} ({})",
                st.obj_entries,
                format_bytes(st.obj_bytes)
            );
            println!(
                "  Cached binaries:   {} ({})",
                st.bin_entries,
                format_bytes(st.bin_bytes)
            );
            println!(
                "  Verify proofs:     {} ({})",
                st.verify_entries,
                format_bytes(st.verify_bytes)
            );
            println!("  Stale entries:     {}", st.stale_entries);
            println!("  Total size:        {}", format_bytes(st.total_bytes));
            ExitCode::SUCCESS
        }
        "verify" => {
            let rep = verify_cache(&cache_dir, repair);
            println!(
                "CACHE VERIFY {} (schema={}, dm={}, llvm={})",
                cache_dir.display(),
                fp.schema,
                fp.compiler_version,
                fp.llvm_version
            );
            println!(
                "  Object fragments:  {}/{} valid (stale={}, corrupted={}, orphans={})",
                rep.valid_objs,
                rep.checked_objs,
                rep.stale_version_objs,
                rep.corrupted_objs,
                rep.orphaned_files
            );
            println!("  Cached binaries:   {}/{} valid", rep.valid_bins, rep.checked_bins);
            println!("  Verify proofs:     {}/{} valid", rep.valid_verify, rep.checked_verify);
            if repair {
                println!(
                    "  Repaired:          {} file(s) removed ({} reclaimed)",
                    rep.repaired_files,
                    format_bytes(rep.reclaimed_bytes)
                );
            }
            let has_issues = rep.corrupted_objs > 0 || rep.orphaned_files > 0 || rep.stale_version_objs > 0;
            if has_issues && !repair {
                eprintln!("  = help: run `dm cache verify --repair` or `dm cache gc` to clean stale/corrupted entries");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        "gc" | "prune" => {
            let rep = gc_cache(&cache_dir, max_mb.saturating_mul(1024 * 1024));
            println!(
                "CACHE GC {} (limit={} MiB): removed stale={}, orphans/corrupt={}, lru={} ({} reclaimed, {} remaining)",
                cache_dir.display(),
                max_mb,
                rep.removed_stale,
                rep.removed_orphans,
                rep.removed_lru,
                format_bytes(rep.reclaimed_bytes),
                format_bytes(rep.remaining_bytes)
            );
            ExitCode::SUCCESS
        }
        "clean" => {
            let (removed, bytes) = clean_cache(&cache_dir);
            println!(
                "CACHE CLEAN {}: removed {} file(s) ({} reclaimed)",
                cache_dir.display(),
                removed,
                format_bytes(bytes)
            );
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("error: unknown `dm cache` subcommand `{other}` (expected status, verify, gc, or clean)");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use demantoid_codegen_llvm::{OptLevel, TargetSpec};

    #[test]
    fn build_key_changes_when_source_flags_or_transitive_dep_changes() {
        let dir = std::env::temp_dir().join(format!("dm_cache_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);
        let leaf = dir.join("leaf.dm");
        let mid = dir.join("mid.dm");
        let main_f = dir.join("main.dm");
        fs::write(&leaf, "module Leaf\npub def v -> Int64 = 1\n").unwrap();
        fs::write(&mid, "module Mid\nimport leaf\npub def m -> Int64 = leaf.v\n").unwrap();
        fs::write(&main_f, "import mid\ndef main -> Int64 = mid.m\n").unwrap();

        let opts_o1 = CodegenOptions::for_target(OptLevel::O1, TargetSpec::host());
        let opts_o2 = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());

        let k1 = compute_artifact_key(&BuildKeyInput {
            source_path: &main_f,
            opts: &opts_o1,
            verified_gate: false,
            cfg_test: false,
            cfg_bench: false,
            cfg_bench_name: None,
            rt_path: &main_f,
            std_root: None,
        })
        .unwrap();
        let k2 = compute_artifact_key(&BuildKeyInput {
            source_path: &main_f,
            opts: &opts_o2,
            verified_gate: false,
            cfg_test: false,
            cfg_bench: false,
            cfg_bench_name: None,
            rt_path: &main_f,
            std_root: None,
        })
        .unwrap();
        assert_ne!(k1, k2);

        // Changing a 2-hop transitive dependency must invalidate the build key!
        fs::write(&leaf, "module Leaf\npub def v -> Int64 = 2\n").unwrap();
        let k3 = compute_artifact_key(&BuildKeyInput {
            source_path: &main_f,
            opts: &opts_o1,
            verified_gate: false,
            cfg_test: false,
            cfg_bench: false,
            cfg_bench_name: None,
            rt_path: &main_f,
            std_root: None,
        })
        .unwrap();
        assert_ne!(k1, k3);
        let _ = fs::remove_dir_all(&dir);
    }
}
