//! Content-addressed incremental binary cache (`.dm-cache/`) for fast `dm run` / `dm build` / `dm test`.
//!
//! Recursively walks all transitive local & package dependency `.dm` imports so editing any
//! transitive module invalidates the cache accurately.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use demantoid_typeck::resolve_import_path;

fn feed_bytes(h1: &mut u64, h2: &mut u64, bytes: &[u8]) {
    for &b in bytes {
        *h1 ^= b as u64;
        *h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
        *h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
        *h2 ^= b as u64;
    }
    *h1 ^= 0xff;
    *h2 ^= 0x5a;
}

fn feed_transitive_imports(
    file_path: &Path,
    src_bytes: &[u8],
    visited: &mut HashSet<PathBuf>,
    h1: &mut u64,
    h2: &mut u64,
) {
    let Ok(src_str) = std::str::from_utf8(src_bytes) else {
        return;
    };
    let base_dir = file_path.parent().unwrap_or_else(|| Path::new("."));
    for line in src_str.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("import ") {
            let mod_path = rest.split_whitespace().next().unwrap_or("");
            if mod_path.is_empty() || mod_path.starts_with("std.") {
                continue;
            }
            let segments: Vec<String> = mod_path.split('.').map(String::from).collect();
            if let Some(dep_file) = resolve_import_path(&segments, base_dir, None) {
                let canon = dep_file.canonicalize().unwrap_or(dep_file.clone());
                if visited.insert(canon) {
                    if let Ok(dep_bytes) = fs::read(&dep_file) {
                        feed_bytes(h1, h2, mod_path.as_bytes());
                        feed_bytes(h1, h2, &dep_bytes);
                        feed_transitive_imports(&dep_file, &dep_bytes, visited, h1, h2);
                    }
                }
            }
        }
    }
}

/// Computes a deterministic 128-bit FNV-1a hex fingerprint for a compiled artifact.
#[allow(clippy::too_many_arguments)]
pub(crate) fn compute_build_key(
    source_path: &Path,
    opt_flag: &str,
    target_triple: &str,
    verified_gate: bool,
    runtime_contracts: bool,
    link_libs: &[String],
    link_dirs: &[String],
    c_sources: &[PathBuf],
    rt_path: &Path,
) -> Option<String> {
    let src = fs::read(source_path).ok()?;
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;

    feed_bytes(&mut h1, &mut h2, env!("CARGO_PKG_VERSION").as_bytes());
    feed_bytes(&mut h1, &mut h2, opt_flag.as_bytes());
    feed_bytes(&mut h1, &mut h2, target_triple.as_bytes());
    feed_bytes(
        &mut h1,
        &mut h2,
        &[u8::from(verified_gate), u8::from(runtime_contracts)],
    );
    feed_bytes(&mut h1, &mut h2, &src);

    // Include compiler binary (`dm`) mtime/size so compiler upgrades always invalidate `.dm-cache/`.
    if let Ok(exe) = std::env::current_exe() {
        if let Ok(meta) = fs::metadata(&exe) {
            let (secs, nanos) = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| (d.as_secs(), d.subsec_nanos()))
                .unwrap_or((0, 0));
            feed_bytes(&mut h1, &mut h2, &meta.len().to_le_bytes());
            feed_bytes(&mut h1, &mut h2, &secs.to_le_bytes());
            feed_bytes(&mut h1, &mut h2, &nanos.to_le_bytes());
        }
    }

    // Include runtime staticlib mtime/size so rebuilds of demantoid-rt invalidate cache
    if let Ok(meta) = fs::metadata(rt_path) {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        feed_bytes(&mut h1, &mut h2, &meta.len().to_le_bytes());
        feed_bytes(&mut h1, &mut h2, &mtime.to_le_bytes());
    }

    for lib in link_libs {
        feed_bytes(&mut h1, &mut h2, lib.as_bytes());
    }
    for dir in link_dirs {
        feed_bytes(&mut h1, &mut h2, dir.as_bytes());
    }
    for csrc in c_sources {
        feed_bytes(&mut h1, &mut h2, csrc.to_string_lossy().as_bytes());
        if let Ok(bytes) = fs::read(csrc) {
            feed_bytes(&mut h1, &mut h2, &bytes);
        }
    }

    // Recursively hash all transitive local and package dependency `.dm` imports
    let mut visited = HashSet::new();
    if let Ok(canon) = source_path.canonicalize() {
        visited.insert(canon);
    }
    feed_transitive_imports(source_path, &src, &mut visited, &mut h1, &mut h2);

    Some(format!("{h1:016x}{h2:016x}"))
}

/// Returns the `.dm-cache/` path for a given cache key (if writable).
pub(crate) fn cache_bin_path(cache_root: &Path, key: &str) -> PathBuf {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    cache_root.join(".dm-cache").join(format!("bin_{key}{ext}"))
}

/// Saves a compiled binary into `.dm-cache/` (best-effort; never fails compilation).
pub(crate) fn store_cached_binary(cache_root: &Path, key: &str, built_bin: &Path) {
    let dir = cache_root.join(".dm-cache");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let dst = cache_bin_path(cache_root, key);
    let _ = fs::copy(built_bin, &dst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_key_changes_when_source_or_transitive_dep_changes() {
        let dir = std::env::temp_dir().join(format!("dm_cache_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(&dir);
        let leaf = dir.join("leaf.dm");
        let mid = dir.join("mid.dm");
        let main_f = dir.join("main.dm");
        fs::write(&leaf, "module Leaf\npub def v -> Int64 = 1\n").unwrap();
        fs::write(&mid, "module Mid\nimport leaf\npub def m -> Int64 = leaf.v\n").unwrap();
        fs::write(&main_f, "import mid\ndef main -> Int64 = mid.m\n").unwrap();

        let k1 = compute_build_key(&main_f, "-O1", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &main_f).unwrap();
        let k2 = compute_build_key(&main_f, "-O2", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &main_f).unwrap();
        assert_ne!(k1, k2);

        // Changing a 2-hop transitive dependency must invalidate the build key!
        fs::write(&leaf, "module Leaf\npub def v -> Int64 = 2\n").unwrap();
        let k3 = compute_build_key(&main_f, "-O1", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &main_f).unwrap();
        assert_ne!(k1, k3);
        let _ = fs::remove_dir_all(&dir);
    }
}
