//! Content-addressed incremental binary cache (`.dm-cache/`) for fast `dm run` / `dm build` / `dm test`.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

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

    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h1 ^= b as u64;
            h1 = h1.wrapping_mul(0x0000_0100_0000_01b3);
            h2 = h2.wrapping_mul(0x0000_0100_0000_01b3);
            h2 ^= b as u64;
        }
        h1 ^= 0xff;
        h2 ^= 0x5a;
    };

    feed(env!("CARGO_PKG_VERSION").as_bytes());
    feed(opt_flag.as_bytes());
    feed(target_triple.as_bytes());
    feed(&[u8::from(verified_gate), u8::from(runtime_contracts)]);
    feed(&src);

    // Include runtime staticlib mtime/size so rebuilds of demantoid-rt invalidate cache
    if let Ok(meta) = fs::metadata(rt_path) {
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        feed(&meta.len().to_le_bytes());
        feed(&mtime.to_le_bytes());
    }

    for lib in link_libs {
        feed(lib.as_bytes());
    }
    for dir in link_dirs {
        feed(dir.as_bytes());
    }
    for csrc in c_sources {
        feed(csrc.to_string_lossy().as_bytes());
        if let Ok(bytes) = fs::read(csrc) {
            feed(&bytes);
        }
    }

    // Also invalidate if any direct local `import foo.bar` (non-std) exists alongside source
    if let Ok(src_str) = std::str::from_utf8(&src) {
        let base_dir = source_path.parent().unwrap_or_else(|| Path::new("."));
        for line in src_str.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("import ") {
                let mod_path = rest.split_whitespace().next().unwrap_or("");
                if !mod_path.starts_with("std.") && !mod_path.is_empty() {
                    let rel = mod_path.replace('.', "/") + ".dm";
                    let dep_file = base_dir.join(&rel);
                    if let Ok(dep_bytes) = fs::read(&dep_file) {
                        feed(rel.as_bytes());
                        feed(&dep_bytes);
                    }
                }
            }
        }
    }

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
    fn build_key_changes_when_source_or_opt_changes() {
        let dir = std::env::temp_dir().join(format!("dm_cache_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let f = dir.join("sample.dm");
        fs::write(&f, "def main -> Int64\n  1\nend\n").unwrap();
        let k1 = compute_build_key(&f, "-O1", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &f).unwrap();
        let k2 = compute_build_key(&f, "-O2", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &f).unwrap();
        assert_ne!(k1, k2);
        fs::write(&f, "def main -> Int64\n  2\nend\n").unwrap();
        let k3 = compute_build_key(&f, "-O1", "x86_64-unknown-linux-gnu", false, true, &[], &[], &[], &f).unwrap();
        assert_ne!(k1, k3);
        let _ = fs::remove_dir_all(&dir);
    }
}
