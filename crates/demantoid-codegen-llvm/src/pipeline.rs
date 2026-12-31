//! Architecture-aware LLVM 23 optimization, bitcode LTO, and native/cross-target
//! machine code generation pipeline for Demantoid.
//!
//! Pipeline stages:
//! 1. Pre-optimization IR line counting, optional unoptimized `.ll` dump, and private RAII temp dir setup.
//! 2. Target CPU & feature resolution (`resolved_cpu` / `resolved_features`) with LLVM 23 normalization.
//! 3. Full-LTO user C source bitcode linking (`clang -emit-llvm` + `llvm-link`) + pure-Rust `demantoid-rt` staticlib.
//! 4. Middle-end IR optimization via LLVM 23 `opt` across all 6 supported architectures.
//! 5. Target machine codegen via `llc` (assembly or object file) and native linking via `clang`.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};

use demantoid_ast::{Diagnostic, Span};
use demantoid_opt::{LtoMode, OptConfig, OptLevel, OptStats, TargetArch, TargetOs};

static PIPELINE_TMP_SEQ: AtomicUsize = AtomicUsize::new(0);
static HAS_LLD: OnceLock<bool> = OnceLock::new();
static HAS_BOLT: OnceLock<bool> = OnceLock::new();
static HAS_PGO_RUNTIME: OnceLock<bool> = OnceLock::new();
static SYSTEM_LLVM_MAJOR: OnceLock<Option<u32>> = OnceLock::new();
static RUSTC_LLVM_MAJOR: OnceLock<Option<u32>> = OnceLock::new();
static RT_BUILD_MU: Mutex<()> = Mutex::new(());

thread_local! {
    static ACTIVE_PIPELINE_OPTIONS: RefCell<Option<PipelineOptions>> = const { RefCell::new(None) };
}

/// Profile-Guided Optimization (PGO) mode for LLVM 23 middle-end optimization.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum PgoMode {
    /// Standard compilation without PGO instrumentation or profile consumption.
    #[default]
    None,
    /// Instrument IR with `pgo-instr-gen-pipeline` and link the Clang profile runtime.
    Generate,
    /// Optimize IR with `pgo-instr-use-pipeline` using a `.profdata` or `.profraw` profile.
    Use(PathBuf),
}

/// Pipeline-level PGO, BOLT relocation emission, and cross-language runtime bitcode LTO options.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PipelineOptions {
    pub pgo_mode: PgoMode,
    /// Pass `-Wl,--emit-relocs` at link time for post-link `llvm-bolt` optimization.
    pub emit_relocs: bool,
    /// Enable cross-language bitcode LTO with `libdemantoid_rt.bc` when LLVM versions match.
    pub rt_bitcode_lto: bool,
    /// Optional `.dm-cache/` directory for incremental per-fragment `.o` caching.
    pub cache_dir: Option<PathBuf>,
    /// Disable incremental `.o` cache reads/writes (e.g. `--no-cache` or `DM_NO_CACHE=1`).
    pub disable_cache: bool,
}

impl PipelineOptions {
    /// Constructs default pipeline options, reading `DEMANTOID_RT_LTO` and `DM_NO_CACHE` from the environment.
    pub fn from_env() -> Self {
        let rt_bitcode_lto = std::env::var("DEMANTOID_RT_LTO")
            .ok()
            .is_some_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            });
        let disable_cache = std::env::var("DM_NO_CACHE")
            .ok()
            .is_some_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "1" | "true" | "yes" | "on"
                )
            });
        let cache_dir = std::env::var("DM_CACHE_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        Self {
            pgo_mode: PgoMode::None,
            emit_relocs: false,
            rt_bitcode_lto,
            cache_dir,
            disable_cache,
        }
    }
}

/// Executes `f` with `opts` active for any [`run_llvm_pipeline`] calls on the current thread.
pub fn with_pipeline_options<T>(opts: PipelineOptions, f: impl FnOnce() -> T) -> T {
    struct ResetGuard(Option<PipelineOptions>);
    impl Drop for ResetGuard {
        fn drop(&mut self) {
            let prev = self.0.take();
            ACTIVE_PIPELINE_OPTIONS.with(|cell| {
                *cell.borrow_mut() = prev;
            });
        }
    }

    let prev = ACTIVE_PIPELINE_OPTIONS.with(|cell| cell.borrow_mut().replace(opts));
    let _guard = ResetGuard(prev);
    f()
}

fn rt_lib_filename() -> &'static str {
    if cfg!(all(windows, target_env = "msvc")) {
        "demantoid_rt.lib"
    } else {
        "libdemantoid_rt.a"
    }
}

fn find_workspace_root(hint: Option<&Path>) -> Option<PathBuf> {
    let is_root = |p: &Path| p.join("crates").join("demantoid-rt").join("Cargo.toml").is_file();
    if let Some(h) = hint {
        let mut cur = h;
        loop {
            if is_root(cur) {
                return Some(cur.to_path_buf());
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        let mut cur = cwd.as_path();
        loop {
            if is_root(cur) {
                return Some(cur.to_path_buf());
            }
            match cur.parent() {
                Some(p) => cur = p,
                None => break,
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        let mut cur = exe.parent();
        while let Some(dir) = cur {
            if is_root(dir) {
                return Some(dir.to_path_buf());
            }
            cur = dir.parent();
        }
    }
    None
}

fn newest_rt_source_mtime(root: &Path) -> SystemTime {
    let mut newest = SystemTime::UNIX_EPOCH;
    let rt_dir = root.join("crates").join("demantoid-rt");
    let mut stack = vec![rt_dir.join("Cargo.toml"), rt_dir.join("src")];
    while let Some(p) = stack.pop() {
        if let Ok(meta) = std::fs::metadata(&p) {
            if meta.is_dir() {
                if let Ok(rd) = std::fs::read_dir(&p) {
                    for entry in rd.flatten() {
                        stack.push(entry.path());
                    }
                }
            } else if let Ok(m) = meta.modified() {
                if m > newest {
                    newest = m;
                }
            }
        }
    }
    newest
}

/// Locates (or lazily builds) the pure-Rust `demantoid-rt` staticlib (`libdemantoid_rt.a`).
pub fn resolve_rust_runtime_lib(workspace_hint: Option<&Path>) -> Option<PathBuf> {
    if let Ok(override_path) = std::env::var("DM_RT_LIB") {
        let p = PathBuf::from(override_path);
        if p.is_file() {
            return Some(p);
        }
    }

    let lib_name = rt_lib_filename();

    if let Some(root) = find_workspace_root(workspace_hint) {
        let src_mtime = newest_rt_source_mtime(&root);
        let release_candidates = [
            root.join("target").join("release").join(lib_name),
            root.join("target")
                .join("dm-rt-cache")
                .join("release")
                .join(lib_name),
        ];
        let debug_candidate = root.join("target").join("debug").join(lib_name);
        // Prefer the most recently modified fresh release staticlib over debug so
        // optimized builds never accidentally link an unoptimized debug runtime.
        let mut best: Option<(SystemTime, PathBuf)> = None;
        for cand in release_candidates {
            if cand.is_file() {
                let mtime = std::fs::metadata(&cand)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if mtime < src_mtime {
                    continue;
                }
                let replace = match &best {
                    None => true,
                    Some((best_t, _)) => mtime > *best_t,
                };
                if replace {
                    best = Some((mtime, cand));
                }
            }
        }
        if let Some((_, path)) = best {
            return Some(path);
        }
        if debug_candidate.is_file() {
            let mtime = std::fs::metadata(&debug_candidate)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if mtime >= src_mtime {
                return Some(debug_candidate);
            }
        }

        // Auto-build into an isolated cache dir so it never deadlocks with an outer `cargo` lock.
        // Capture output instead of inheriting stdout so `dm lsp` / callers never get corrupted.
        let _guard = RT_BUILD_MU.lock().unwrap_or_else(|e| e.into_inner());
        let cache_dir = root.join("target").join("dm-rt-cache");
        let built = cache_dir.join("release").join(lib_name);
        if built.is_file() {
            let mtime = std::fs::metadata(&built)
                .and_then(|m| m.modified())
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if mtime >= src_mtime {
                return Some(built);
            }
        }
        let out = Command::new("cargo")
            .arg("build")
            .arg("-p")
            .arg("demantoid-rt")
            .arg("-p")
            .arg("demantoid-rt-core")
            .arg("--release")
            .arg("--target-dir")
            .arg(&cache_dir)
            .current_dir(&root)
            .output();
        if out.is_ok_and(|o| o.status.success()) && built.is_file() {
            return Some(built);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join(lib_name);
            if beside.is_file() {
                return Some(beside);
            }
        }
    }

    None
}

/// Parses the LLVM major version number from `opt --version` or `rustc --version --verbose` output.
pub fn parse_llvm_major_version(version_output: &str) -> Option<u32> {
    for line in version_output.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(pos) = lower.find("llvm version") {
            let rest = &line[pos + "llvm version".len()..];
            let trimmed = rest.trim_start_matches([':', ' ', '\t']);
            let major_str: String = trimmed
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(major) = major_str.parse::<u32>() {
                return Some(major);
            }
        }
    }
    None
}

/// Returns the major LLVM version of the system `opt` binary, if available.
pub fn system_llvm_major_version() -> Option<u32> {
    *SYSTEM_LLVM_MAJOR.get_or_init(|| {
        let out = Command::new("opt").arg("--version").output().ok()?;
        if !out.status.success() {
            return None;
        }
        parse_llvm_major_version(&String::from_utf8_lossy(&out.stdout))
    })
}

/// Returns the major LLVM version backing the installed `rustc`, if available.
pub fn rustc_llvm_major_version() -> Option<u32> {
    *RUSTC_LLVM_MAJOR.get_or_init(|| {
        let out = Command::new("rustc")
            .args(["--version", "--verbose"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        parse_llvm_major_version(&String::from_utf8_lossy(&out.stdout))
    })
}

/// Returns `true` when system `opt` and `rustc` share the same LLVM major version,
/// making cross-language Rust/Demantoid bitcode LTO safe to attempt.
pub fn llvm_versions_compatible_for_rt_lto() -> bool {
    matches!(
        (system_llvm_major_version(), rustc_llvm_major_version()),
        (Some(sys), Some(rc)) if sys == rc
    )
}

/// Locates a fresh, LLVM-version-compatible `libdemantoid_rt.bc` bitcode archive for
/// cross-language LTO, returning `None` to trigger seamless fallback to native `libdemantoid_rt.a`.
pub fn resolve_rust_runtime_bitcode(workspace_hint: Option<&Path>) -> Option<PathBuf> {
    if !llvm_versions_compatible_for_rt_lto() {
        return None;
    }

    if let Ok(override_path) = std::env::var("DM_RT_BC") {
        let p = PathBuf::from(override_path);
        if p.is_file() {
            return Some(p);
        }
    }

    const BC_NAME: &str = "libdemantoid_rt.bc";

    if let Some(root) = find_workspace_root(workspace_hint) {
        let src_mtime = newest_rt_source_mtime(&root);
        let candidates = [
            root.join("target").join("release").join(BC_NAME),
            root.join("target")
                .join("dm-rt-cache")
                .join("release")
                .join(BC_NAME),
            root.join("target")
                .join("release")
                .join("deps")
                .join("demantoid_rt.bc"),
        ];
        let mut best: Option<(SystemTime, PathBuf)> = None;
        for cand in candidates {
            if cand.is_file() {
                let mtime = std::fs::metadata(&cand)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if mtime < src_mtime {
                    continue;
                }
                let replace = match &best {
                    None => true,
                    Some((best_t, _)) => mtime > *best_t,
                };
                if replace {
                    best = Some((mtime, cand));
                }
            }
        }
        if let Some((_, path)) = best {
            return Some(path);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let beside = dir.join(BC_NAME);
            if beside.is_file() {
                return Some(beside);
            }
        }
    }

    None
}

fn resolve_rust_runtime_bitcode_for_runtime(runtime_lib_path: &Path) -> Option<PathBuf> {
    if !llvm_versions_compatible_for_rt_lto() {
        return None;
    }
    if let Ok(override_path) = std::env::var("DM_RT_BC") {
        let p = PathBuf::from(override_path);
        if p.is_file() {
            return Some(p);
        }
    }
    let sibling = runtime_lib_path.with_file_name("libdemantoid_rt.bc");
    if sibling.is_file() {
        return Some(sibling);
    }
    resolve_rust_runtime_bitcode(runtime_lib_path.parent())
}

/// Link-time inputs: Demantoid C runtime, additional C/object inputs, and libraries.
#[derive(Debug, Clone)]
pub struct LinkConfig {
    pub runtime_c_path: PathBuf,
    pub c_sources: Vec<PathBuf>,
    pub link_libs: Vec<String>,
    pub link_dirs: Vec<String>,
    pub auto_libs: Vec<String>,
    pub dmh_libs: Vec<PathBuf>,
    pub freestanding: bool,
    pub shared: bool,
    pub exported_syms: Vec<String>,
    pub linker_script: Option<PathBuf>,
    pub debug_info: bool,
    pub root_fn_syms: HashSet<String>,
    pub sym_to_module: HashMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RuntimeLinkMode {
    None,
    CoreOnly,
    Full,
}

const CORE_RT_SYMBOLS: &[&str] = &[
    "dm_puts_str",
    "dm_print_str",
    "dm_eputs_str",
    "dm_rt_puts_str",
    "dm_rt_print_str",
    "dm_rt_eputs_str",
    "dm_rt_eprint_str",
    "dm_puts_i64",
    "dm_puts_u64",
    "dm_puts_i128",
    "dm_puts_u128",
    "dm_puts_f64",
    "dm_puts_bool",
    "dm_rt_stdout_flush",
    "dm_rt_stderr_flush",
    "dm_contract_fail",
    "dm_panic",
    "dm_rt_panic",
    "dm_rt_oob_abort",
    "dm_rt_array_oob_abort",
    "dm_abort",
    "dm_rt_string_new",
    "dm_rt_string_with_capacity",
    "dm_rt_string_from_static",
    "dm_rt_string_from_bytes",
    "dm_rt_string_as_str",
    "dm_rt_string_clone",
    "dm_rt_string_drop",
    "dm_rt_string_push_str",
    "dm_rt_string_push_bytes",
    "dm_rt_string_push_byte",
    "dm_rt_string_push_char",
    "dm_rt_string_push_i64",
    "dm_rt_string_push_u64",
    "dm_rt_string_push_i128",
    "dm_rt_string_push_u128",
    "dm_rt_string_push_f64",
    "dm_rt_string_push_bool",
    "dm_rt_string_clear",
    "dm_rt_string_reserve",
    "dm_rt_string_truncate",
    "dm_rt_f64_format",
    "dm_rt_str_len",
    "dm_rt_str_is_empty",
    "dm_rt_str_is_blank",
    "dm_rt_str_eq",
    "dm_rt_str_trim",
    "dm_rt_str_starts_with",
    "dm_rt_str_ends_with",
    "dm_rt_str_contains",
    "dm_rt_str_index_of_char",
    "dm_rt_str_index_of_str",
    "dm_rt_str_rindex_of_char",
    "dm_rt_str_rindex_of_str",
    "dm_rt_str_strip_prefix",
    "dm_rt_str_strip_suffix",
    "dm_rt_str_slice",
    "dm_rt_str_take_chars",
    "dm_rt_str_byte_at",
    "dm_rt_str_to_string",
    "dm_rt_str_upcase",
    "dm_rt_str_downcase",
    "dm_rt_str_parse_i64",
    "dm_rt_str_concat",
    "dm_rt_str_eq_ci",
    "dm_rt_array_new",
    "dm_rt_array_with_capacity",
    "dm_rt_array_filled_zero",
    "dm_rt_array_grow_one",
    "dm_array_push",
    "dm_array_pop",
    "dm_array_get_ptr",
    "dm_array_len",
    "dm_array_clear",
    "dm_array_reverse",
    "dm_rt_array_resize_u8",
    "dm_rt_array_extend_bytes",
    "dm_array_free",
    "dm_cpu_feature_mask",
    "dm_cpu_mask_matches",
    "dm_cpu_spin_hint",
    "dm_cpu_cycles",
    "dm_rt_time_monotonic_ns",
];

fn select_runtime_link_mode_from_objs(
    obj_paths: &[PathBuf],
    defined_syms: &HashSet<&str>,
    fallback_ir: &str,
    has_core_lib: bool,
) -> RuntimeLinkMode {
    if obj_paths.is_empty() {
        return select_runtime_link_mode(fallback_ir, has_core_lib);
    }
    let mut cmd = Command::new("llvm-nm");
    cmd.args(["--undefined-only", "--just-symbol-name"]);
    for obj in obj_paths {
        cmd.arg(obj);
    }
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            let stdout = String::from_utf8_lossy(&out.stdout);
            let mut any_rt = false;
            for line in stdout.lines() {
                let raw = line.trim();
                if raw.is_empty() || raw.ends_with(':') {
                    continue;
                }
                if raw.starts_with("_ZN")
                    || raw.starts_with("__ZN")
                    || raw.starts_with("rust_")
                    || raw.starts_with("_rust_")
                {
                    return RuntimeLinkMode::Full;
                }
                let sym = raw
                    .strip_prefix('_')
                    .filter(|s| s.starts_with("dm_") || s.starts_with("dme_"))
                    .unwrap_or(raw);
                if defined_syms.contains(sym) {
                    continue;
                }
                if sym.starts_with("dm_") || sym.starts_with("dme_") {
                    any_rt = true;
                    if !has_core_lib || !CORE_RT_SYMBOLS.contains(&sym) {
                        return RuntimeLinkMode::Full;
                    }
                }
            }
            return if !any_rt {
                RuntimeLinkMode::None
            } else if has_core_lib {
                RuntimeLinkMode::CoreOnly
            } else {
                RuntimeLinkMode::Full
            };
        }
    }
    select_runtime_link_mode(fallback_ir, has_core_lib)
}

fn select_runtime_link_mode(ir: &str, has_core_lib: bool) -> RuntimeLinkMode {
    let mut defined: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for line in ir.lines() {
        let t = line.trim_start();
        if t.starts_with("define ") {
            if let Some(at) = t.find('@') {
                let rest = &t[at + 1..];
                let end = rest
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(rest.len());
                if end > 0 {
                    defined.insert(&rest[..end]);
                }
            }
        }
    }

    let mut in_body = false;
    let mut any_rt = false;
    for line in ir.lines() {
        let t = line.trim();
        if t.starts_with("define ") {
            in_body = true;
            continue;
        }
        if t == "}" {
            in_body = false;
            continue;
        }
        if !in_body {
            continue;
        }
        // Scan all `@dm_*` or `@dme_*` symbol references inside function bodies
        let bytes = t.as_bytes();
        let mut idx = 0;
        while idx < bytes.len() {
            if bytes[idx] == b'@' {
                let start = idx + 1;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                let sym = &t[start..end];
                if (sym.starts_with("dm_") || sym.starts_with("dme_")) && !defined.contains(sym) {
                    any_rt = true;
                    if !has_core_lib || !CORE_RT_SYMBOLS.contains(&sym) {
                        return RuntimeLinkMode::Full;
                    }
                }
                idx = end;
            } else {
                idx += 1;
            }
        }
    }

    if !any_rt {
        RuntimeLinkMode::None
    } else if has_core_lib {
        RuntimeLinkMode::CoreOnly
    } else {
        RuntimeLinkMode::Full
    }
}

/// Output artifact paths produced by the LLVM pipeline.
#[derive(Debug, Clone)]
pub struct EmitTargets<'a> {
    pub output_path: &'a Path,
    pub emit_llvm: Option<&'a Path>,       // Post-optimization LLVM IR (.ll)
    pub emit_llvm_unopt: Option<&'a Path>, // Pre-optimization raw LLVM IR (.ll)
    pub emit_bc: Option<&'a Path>,         // Post-optimization LLVM bitcode (.bc)
    pub emit_asm: Option<&'a Path>,        // Post-optimization target assembly (.s)
}

impl Default for EmitTargets<'_> {
    fn default() -> Self {
        Self {
            output_path: Path::new(""),
            emit_llvm: None,
            emit_llvm_unopt: None,
            emit_bc: None,
            emit_asm: None,
        }
    }
}

/// RAII guard that creates a private (mode 0700 on Unix) temporary directory
/// and deterministically removes all temporary files on scope exit.
struct TempFileGuard {
    dir: PathBuf,
    paths: Vec<PathBuf>,
}

impl TempFileGuard {
    fn new() -> Self {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..64 {
            let seq = PIPELINE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let nanos = std::time::SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let dir = base.join(format!("dm_build_{pid}_{seq}_{nanos:x}"));
            let created = {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::DirBuilderExt;
                    std::fs::DirBuilder::new().mode(0o700).create(&dir)
                }
                #[cfg(not(unix))]
                {
                    std::fs::create_dir(&dir)
                }
            };
            if created.is_ok() {
                return Self {
                    dir,
                    paths: Vec::new(),
                };
            }
        }
        Self {
            dir: base,
            paths: Vec::new(),
        }
    }

    fn make_temp(&mut self, prefix: &str, ext: &str) -> PathBuf {
        let seq = PIPELINE_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = self.dir.join(format!("{prefix}_{seq}.{ext}"));
        self.paths.push(path.clone());
        path
    }
}

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = std::fs::remove_file(path);
        }
        if self.dir != std::env::temp_dir() {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }
}

fn validate_link_inputs(link_cfg: &LinkConfig) -> Result<(), Vec<Diagnostic>> {
    for lib in link_cfg.link_libs.iter().chain(link_cfg.auto_libs.iter()) {
        if lib.is_empty()
            || lib.starts_with('-')
            || lib.contains('\0')
            || lib.chars().any(char::is_whitespace)
        {
            return Err(diag_coded(
                "G0005",
                format!(
                    "invalid library name `{lib}` (must not be empty, start with `-`, or contain whitespace)"
                ),
                "pass a bare library name without a leading `-` (e.g. `-l sqlite3` or `extern_spec(\"sqlite3\", link: \"sqlite3\")`)",
            ));
        }
    }
    for dir in &link_cfg.link_dirs {
        if dir.is_empty() || dir.starts_with('-') || dir.contains('\0') {
            return Err(diag_coded(
                "G0005",
                format!("invalid library search directory `{dir}` (must not be empty or start with `-`)"),
                "pass a directory path without a leading `-` (e.g. `-L /usr/local/lib`)",
            ));
        }
    }
    for src in &link_cfg.c_sources {
        let s = src.to_string_lossy();
        if s.starts_with('-') || s.contains('\0') {
            return Err(diag_coded(
                "G0005",
                format!("invalid C/object input path `{s}` (must not start with `-`)"),
                "pass a valid C or object file path without a leading `-` (e.g. `--c-src helper.c`)",
            ));
        }
    }
    Ok(())
}

fn diag(msg: impl Into<String>) -> Vec<Diagnostic> {
    vec![Diagnostic::new(msg, Span::default())
        .with_code("G0009")
        .with_help("check that the output directory exists and is writable")]
}

fn diag_coded(
    code: &'static str,
    msg: impl Into<String>,
    help: impl Into<String>,
) -> Vec<Diagnostic> {
    vec![Diagnostic::new(msg, Span::default())
        .with_code(code)
        .with_help(help)]
}

fn extract_missing_lib(details: &str) -> Option<String> {
    for line in details.lines() {
        for marker in [
            "cannot find -l",
            "unable to find library -l",
            "library not found for -l",
        ] {
            if let Some(pos) = line.find(marker) {
                let rest = &line[pos + marker.len()..];
                let name: String = rest
                    .chars()
                    .take_while(|c| !c.is_whitespace() && !matches!(c, ':' | ',' | '\'' | '"'))
                    .collect();
                if !name.is_empty() {
                    return Some(name);
                }
            }
        }
        if let Some(pos) = line.find("library '") {
            let rest = &line[pos + "library '".len()..];
            if let Some(end) = rest.find("' not found") {
                let name = rest[..end].trim();
                if !name.is_empty() {
                    return Some(name.to_string());
                }
            }
        }
    }
    None
}

fn extract_undefined_symbols(details: &str) -> Vec<String> {
    let mut syms = Vec::new();
    for line in details.lines() {
        let candidate = if let Some(pos) = line.find("undefined reference to `") {
            let rest = &line[pos + "undefined reference to `".len()..];
            rest.split('\'').next()
        } else if let Some(pos) = line.find("undefined reference to '") {
            let rest = &line[pos + "undefined reference to '".len()..];
            rest.split('\'').next()
        } else if let Some(pos) = line.find("undefined symbol: ") {
            let rest = &line[pos + "undefined symbol: ".len()..];
            Some(rest.trim())
        } else if let Some(pos) = line.find("unresolved external symbol ") {
            let rest = &line[pos + "unresolved external symbol ".len()..];
            rest.split_whitespace().next()
        } else {
            None
        };
        if let Some(sym) = candidate {
            let cleaned = sym.trim_matches(|c| matches!(c, '\'' | '`' | '"'));
            if !cleaned.is_empty() && !syms.iter().any(|s| s == cleaned) {
                syms.push(cleaned.to_string());
                if syms.len() >= 3 {
                    break;
                }
            }
        }
    }
    syms
}

fn run_tool(tool: &str, cmd: &mut Command, context: &str) -> Result<Output, Vec<Diagnostic>> {
    let out = cmd.output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            diag_coded(
                "G0001",
                format!("required toolchain binary `{tool}` was not found on PATH ({context})"),
                format!(
                    "install LLVM/Clang so `{tool}` is available on your PATH (e.g. `clang`, `opt`, `llc`, `llvm-link`)"
                ),
            )
        } else {
            diag_coded(
                "G0001",
                format!("failed to invoke `{tool}` ({context}): {e}"),
                format!("check that `{tool}` is executable and has valid permissions"),
            )
        }
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let details = if stderr.trim().is_empty() {
            stdout.trim()
        } else {
            stderr.trim()
        };
        if tool == "clang" && context.contains("link") {
            if let Some(lib) = extract_missing_lib(details) {
                return Err(diag_coded(
                    "G0002",
                    format!(
                        "linker could not find library `-l{lib}` while {context} (status {}):\n{details}",
                        out.status
                    ),
                    format!(
                        "install the development package for `lib{lib}`, pass `-L <dir>` pointing to its directory, or verify `extern_spec(..., link: \"{lib}\")`"
                    ),
                ));
            }
            let undef = extract_undefined_symbols(details);
            if !undef.is_empty() {
                let list = undef.join(", ");
                let help = if undef.iter().any(|s| s == "main" || s == "_main") {
                    "define an entry point `def main -> Int64` in your `.dm` file".to_string()
                } else {
                    "link the library defining these symbols via `-l <lib>` or `extern_spec(\"name\", link: \"<lib>\")`, or pass a C source file with `--c-src <file.c>`".to_string()
                };
                return Err(diag_coded(
                    "G0003",
                    format!(
                        "linker found undefined symbol(s): {list} ({context}, status {}):\n{details}",
                        out.status
                    ),
                    help,
                ));
            }
        }
        let help = if tool == "clang" {
            "check the linker/C compiler diagnostics above; pass `-l <lib>` / `-L <dir>` for external libraries or verify files passed to `--c-src`"
        } else if tool == "llvm-profdata" {
            "ensure the `.profraw` file was generated by a matching `--pgo-gen` build and is not corrupted"
        } else {
            "run `dm build --emit-llvm out.ll <file.dm>` to inspect the generated LLVM IR"
        };
        return Err(diag_coded(
            "G0004",
            format!("`{tool}` failed ({context}, status {}):\n{details}", out.status),
            help,
        ));
    }
    Ok(out)
}

fn has_lld() -> bool {
    *HAS_LLD.get_or_init(|| {
        Command::new("ld.lld")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

/// Returns `true` if `llvm-bolt` is installed and executable on the host.
pub fn has_bolt() -> bool {
    *HAS_BOLT.get_or_init(|| {
        Command::new("llvm-bolt")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success())
    })
}

/// Returns `true` if the Clang PGO profile runtime (`libclang_rt.profile.a`) is installed.
pub fn has_pgo_runtime() -> bool {
    *HAS_PGO_RUNTIME.get_or_init(|| {
        let Ok(out) = Command::new("clang")
            .arg("--print-file-name=libclang_rt.profile.a")
            .output()
        else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        let path_str = String::from_utf8_lossy(&out.stdout);
        let trimmed = path_str.trim();
        !trimmed.is_empty() && Path::new(trimmed).is_file()
    })
}

/// Builds the LLVM 23 `opt` CLI flags for Profile-Guided Optimization.
pub fn pgo_opt_args(pgo_mode: &PgoMode, resolved_profile: Option<&Path>) -> Vec<String> {
    match pgo_mode {
        PgoMode::None => Vec::new(),
        PgoMode::Generate => vec!["--pgo-kind=pgo-instr-gen-pipeline".to_string()],
        PgoMode::Use(path) => {
            let prof = resolved_profile.unwrap_or(path.as_path());
            vec![
                "--pgo-kind=pgo-instr-use-pipeline".to_string(),
                format!("--profile-file={}", prof.display()),
            ]
        }
    }
}

/// Builds the `clang` link-time flags for PGO runtime linking and BOLT relocation emission.
pub fn pgo_and_bolt_link_args(
    pgo_mode: &PgoMode,
    emit_relocs: bool,
    target_os: TargetOs,
) -> Vec<String> {
    let mut args = Vec::new();
    if matches!(pgo_mode, PgoMode::Generate) {
        args.push("-fprofile-instr-generate".to_string());
    }
    if emit_relocs && matches!(target_os, TargetOs::Linux | TargetOs::Freebsd) {
        args.push("-Wl,--emit-relocs".to_string());
    }
    args
}

fn resolve_pgo_profile_file(
    path: &Path,
    temps: &mut TempFileGuard,
) -> Result<PathBuf, Vec<Diagnostic>> {
    if !path.is_file() {
        return Err(diag_coded(
            "G0006",
            format!("PGO profile file `{}` does not exist", path.display()),
            "generate a profile first by building with `--pgo-gen`, running the binary to produce a `.profraw` file, and passing `--pgo-use <file.profraw>`",
        ));
    }
    let is_profraw = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("profraw"));
    if is_profraw {
        let merged = temps.make_temp("dm_pgo", "profdata");
        let mut merge_cmd = Command::new("llvm-profdata");
        merge_cmd
            .arg("merge")
            .arg(format!("-output={}", merged.display()))
            .arg(path);
        run_tool(
            "llvm-profdata",
            &mut merge_cmd,
            &format!("merge raw PGO profile `{}`", path.display()),
        )?;
        Ok(merged)
    } else {
        Ok(path.to_path_buf())
    }
}

fn is_generic_cpu(cpu: &str) -> bool {
    cpu.is_empty() || cpu.eq_ignore_ascii_case("generic")
}

/// Normalizes target feature names for LLVM 23 compatibility.
fn normalize_features(target: TargetArch, features: Vec<String>) -> Vec<String> {
    features
        .into_iter()
        .map(|feat| match (target, feat.as_str()) {
            // AArch64 in LLVM 23 names full FP16 support `fullfp16` rather than `fp16`.
            (TargetArch::Arm64, "+fp16") => "+fullfp16".to_string(),
            (TargetArch::Arm64, "-fp16") => "-fullfp16".to_string(),
            _ => feat,
        })
        .collect()
}

fn ir_defines_main(ir: &str) -> bool {
    ir.lines().any(|line| {
        let trimmed = line.trim_start();
        trimmed.starts_with("define ") && trimmed.contains("@main(")
    })
}

/// Builds the LLVM 23 `opt -passes=...` pipeline string for a given optimization level.
///
/// Note: LLVM 23 removed `default<Os>` and `default<Oz>`; size optimization uses
/// `default<O2>` guided by `optsize`/`minsize` function attributes already in the IR.
pub fn build_opt_pipeline(level: OptLevel, internalize: bool) -> Option<&'static str> {
    match level {
        OptLevel::O0 => None,
        OptLevel::O1 => Some("default<O1>"),
        OptLevel::O2 | OptLevel::Os | OptLevel::Oz => {
            if internalize {
                Some("internalize,default<O2>,globaldce")
            } else {
                Some("default<O2>")
            }
        }
        OptLevel::O3 | OptLevel::Ofast => {
            if internalize {
                Some(
                    "internalize,default<O3>,ipsccp,function(instcombine<no-verify-fixpoint>,simplifycfg<hoist-common-insts;sink-common-insts;speculate-unpredictables>,correlated-propagation,constraint-elimination,loop-mssa(licm),loop(indvars,loop-deletion),loop-distribute,loop-vectorize,slp-vectorizer,vector-combine,tailcallelim,aggressive-instcombine,simplifycfg<hoist-common-insts;sink-common-insts;speculate-unpredictables>),globaldce,mergefunc",
                )
            } else {
                Some(
                    "default<O3>,function(loop-distribute,loop-vectorize,slp-vectorizer,vector-combine,tailcallelim,aggressive-instcombine,simplifycfg<hoist-common-insts;sink-common-insts;speculate-unpredictables>),globaldce,mergefunc",
                )
            }
        }
    }
}

/// Builds architecture-aware LLVM 23 `llc` CLI arguments.
pub fn llc_args(opt_cfg: &OptConfig, cpu: &str, mattr_arg: Option<&str>) -> Vec<String> {
    let use_fast_math = opt_cfg.fast_math || opt_cfg.level.is_fast_math();
    let mut args = Vec::with_capacity(8);

    args.push(format!("-mtriple={}", opt_cfg.target_spec().triple()));

    if !is_generic_cpu(cpu) {
        args.push(format!("-mcpu={cpu}"));
    }

    if let Some(mattr) = mattr_arg {
        args.push(mattr.to_string());
    }

    args.push(format!("-O{}", opt_cfg.level.llvm_numeric().min(3)));

    if matches!(
        opt_cfg.target,
        TargetArch::X86_64 | TargetArch::Arm64 | TargetArch::Riscv64
    ) {
        args.push("-relocation-model=pic".to_string());
    }

    // LLVM 23 X86 backend ignores --fp-contract (and emits a warning) in favor of IR
    // fast-math flags; non-x86 backends (ARM64/ARM32/RISC-V/Wasm32) honor it cleanly.
    if (opt_cfg.level.is_aggressive() || use_fast_math)
        && !matches!(opt_cfg.target, TargetArch::X86_64 | TargetArch::X86)
    {
        args.push("-fp-contract=fast".to_string());
    }

    // Note: LLVM 23 removed `-enable-unsafe-fp-math`; IR fast-math flags drive unsafe
    // FP transforms, while `--enable-no-trapping-fp-math` disables FP exception traps.
    if use_fast_math {
        args.push("--enable-no-trapping-fp-math".to_string());
    }

    args
}

fn clang_opt_flag(level: OptLevel) -> &'static str {
    if level.is_minsize() {
        "-Oz"
    } else if level.is_size() {
        "-Os"
    } else {
        match level {
            OptLevel::O0 => "-O0",
            OptLevel::O1 => "-O1",
            OptLevel::O2 => "-O2",
            OptLevel::O3 | OptLevel::Ofast => "-O3",
            OptLevel::Os => "-Os",
            OptLevel::Oz => "-Oz",
        }
    }
}

fn clang_bitcode_opt_flag(level: OptLevel) -> &'static str {
    if level.is_minsize() {
        "-Oz"
    } else if level.is_size() {
        "-Os"
    } else {
        "-O3"
    }
}

fn append_clang_target_args(
    cmd: &mut Command,
    target: TargetArch,
    cpu: &str,
    features: &[String],
    use_fast_math: bool,
) {
    if !is_generic_cpu(cpu) {
        match target {
            TargetArch::X86_64 | TargetArch::X86 => {
                cmd.arg(format!("-march={cpu}"));
            }
            TargetArch::Arm64 | TargetArch::Arm32 => {
                cmd.arg(format!("-mcpu={cpu}"));
            }
            TargetArch::Riscv64 | TargetArch::Wasm32 => {}
        }
    }

    for feat in features {
        if !feat.is_empty() {
            cmd.arg("-Xclang")
                .arg("-target-feature")
                .arg("-Xclang")
                .arg(feat);
        }
    }

    if use_fast_math {
        // Keep finite-math-only disabled so runtime `isnan()`/`isfinite()` remain sound.
        cmd.arg("-ffast-math").arg("-fno-finite-math-only");
    }
}

fn compile_c_to_bc(
    c_path: &Path,
    out_bc: &Path,
    opt_cfg: &OptConfig,
    cpu: &str,
    features: &[String],
    use_fast_math: bool,
) -> Result<(), Vec<Diagnostic>> {
    let mut cmd = Command::new("clang");
    cmd.arg(format!("--target={}", opt_cfg.target_spec().triple()))
        .arg("-std=c11")
        .arg(clang_bitcode_opt_flag(opt_cfg.level))
        .arg("-fno-math-errno");
    append_clang_target_args(&mut cmd, opt_cfg.target, cpu, features, use_fast_math);
    cmd.arg("-emit-llvm")
        .arg("-c")
        .arg(c_path)
        .arg("-o")
        .arg(out_bc);

    run_tool(
        "clang",
        &mut cmd,
        &format!("compile C bitcode `{}`", c_path.display()),
    )?;
    Ok(())
}

fn compile_c_sources_to_bc_parallel(
    c_sources: &[PathBuf],
    opt_cfg: &OptConfig,
    cpu: &str,
    features: &[String],
    use_fast_math: bool,
    temps: &mut TempFileGuard,
) -> Result<(Vec<PathBuf>, Vec<bool>), Vec<Diagnostic>> {
    let mut linked_flags = vec![false; c_sources.len()];
    let mut jobs: Vec<(usize, &Path, PathBuf)> = Vec::new();

    for (idx, path) in c_sources.iter().enumerate() {
        let is_c_file = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("c"));
        if is_c_file {
            let out_bc = temps.make_temp("dm_csrc", "bc");
            jobs.push((idx, path.as_path(), out_bc));
        }
    }

    if jobs.is_empty() {
        return Ok((Vec::new(), linked_flags));
    }

    let results: Vec<Result<(usize, PathBuf), Vec<Diagnostic>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .into_iter()
            .map(|(idx, src_path, out_bc)| {
                scope.spawn(move || {
                    compile_c_to_bc(src_path, &out_bc, opt_cfg, cpu, features, use_fast_math)?;
                    Ok((idx, out_bc))
                })
            })
            .collect();

        handles
            .into_iter()
            .map(|h| match h.join() {
                Ok(res) => res,
                Err(_) => Err(diag_coded(
                    "G0007",
                    "internal compiler error: parallel C bitcode compilation worker panicked",
                    "verify the C source files passed via `--c-src`; if the issue persists, please report a compiler bug",
                )),
            })
            .collect()
    });

    let mut bc_paths = Vec::with_capacity(results.len());
    let mut errors = Vec::new();
    for res in results {
        match res {
            Ok((idx, bc_path)) => {
                linked_flags[idx] = true;
                bc_paths.push(bc_path);
            }
            Err(mut diags) => errors.append(&mut diags),
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    Ok((bc_paths, linked_flags))
}

/// Runs the complete LLVM 23 optimization, bitcode LTO, codegen, and linking pipeline.
pub fn run_llvm_pipeline(
    raw_ir: &str,
    opt_cfg: &OptConfig,
    link_cfg: &LinkConfig,
    emit: &EmitTargets<'_>,
    stats: &mut OptStats,
) -> Result<(), Vec<Diagnostic>> {
    let pipeline_opts = ACTIVE_PIPELINE_OPTIONS
        .with(|cell| cell.borrow().clone())
        .unwrap_or_else(PipelineOptions::from_env);
    run_llvm_pipeline_with_options(raw_ir, opt_cfg, link_cfg, emit, &pipeline_opts, stats)
}

/// Runs the complete LLVM 23 optimization, PGO, BOLT relocs, cross-language bitcode LTO,
/// codegen, and linking pipeline with explicit [`PipelineOptions`].
pub fn run_llvm_pipeline_with_options(
    raw_ir: &str,
    opt_cfg: &OptConfig,
    link_cfg: &LinkConfig,
    emit: &EmitTargets<'_>,
    pipeline_opts: &PipelineOptions,
    stats: &mut OptStats,
) -> Result<(), Vec<Diagnostic>> {
    validate_link_inputs(link_cfg)?;
    let mut temps = TempFileGuard::new();

    // -------------------------------------------------------------------------
    // Stage 1: Pre-Opt IR Counting & Optional Unoptimized IR Dump
    // -------------------------------------------------------------------------
    stats.ir_lines_before = raw_ir.lines().count();

    if let Some(unopt_path) = emit.emit_llvm_unopt {
        std::fs::write(unopt_path, raw_ir).map_err(|e| {
            diag(format!(
                "failed to write unoptimized LLVM IR `{}`: {e}",
                unopt_path.display()
            ))
        })?;
    }

    let raw_ll_path = temps.make_temp("dm_raw", "ll");
    std::fs::write(&raw_ll_path, raw_ir).map_err(|e| {
        diag(format!(
            "failed to write temporary LLVM IR `{}`: {e}",
            raw_ll_path.display()
        ))
    })?;

    // -------------------------------------------------------------------------
    // Stage 2: Target CPU & Feature Resolution
    // -------------------------------------------------------------------------
    let freestanding_x64_no_feats = (link_cfg.freestanding || opt_cfg.target_spec().is_bare_metal())
        && opt_cfg.target == TargetArch::X86_64
        && opt_cfg.features.is_empty();
    let cpu = if freestanding_x64_no_feats && opt_cfg.cpu.is_none() {
        "x86-64".to_string()
    } else {
        opt_cfg
            .target
            .resolved_cpu(opt_cfg.cpu.as_deref(), opt_cfg.level)
    };
    let mut raw_features = opt_cfg
        .target
        .resolved_features(opt_cfg.cpu.as_deref(), &opt_cfg.features, opt_cfg.level);
    // In bare-metal/freestanding x86_64 kernel mode, disable MMX/SSE/SSE2/AVX by default unless
    // the caller explicitly enabled SSE/AVX features, preventing unexpected XMM/YMM/ZMM
    // register spills in kernel/ISR/DIRQL code.
    if freestanding_x64_no_feats {
        raw_features.clear();
        raw_features.push("-mmx".to_string());
        raw_features.push("-sse".to_string());
        raw_features.push("-sse2".to_string());
        raw_features.push("-avx".to_string());
    }
    let features = normalize_features(opt_cfg.target, raw_features);
    let mattr_arg = if features.is_empty() {
        None
    } else {
        Some(format!("-mattr={}", features.join(",")))
    };
    let use_fast_math = opt_cfg.fast_math || opt_cfg.level.is_fast_math();

    // -------------------------------------------------------------------------
    // Fast Path: Function/Module-Fragment Incremental Compilation + Parallel CGUs
    // -------------------------------------------------------------------------
    let spec = opt_cfg.target_spec();
    let use_incremental_cgus = spec.supports_native_host_link()
        && !link_cfg.freestanding
        && emit.emit_llvm.is_none()
        && emit.emit_llvm_unopt.is_none()
        && emit.emit_bc.is_none()
        && emit.emit_asm.is_none()
        && pipeline_opts.pgo_mode == PgoMode::None
        && !pipeline_opts.rt_bitcode_lto
        && opt_cfg.lto != LtoMode::Full;

    if use_incremental_cgus {
        let parsed = crate::incremental::ParsedIrModule::parse(raw_ir);
        if !parsed.functions.is_empty() {
            let mut backend_args = llc_args(opt_cfg, &cpu, mattr_arg.as_deref());
            if link_cfg.shared
                && !matches!(spec.os, TargetOs::Windows | TargetOs::Wasi)
                && spec.arch != TargetArch::Wasm32
                && !backend_args.iter().any(|a| a.starts_with("-relocation-model="))
            {
                backend_args.push("-relocation-model=pic".to_string());
            }
            let cgu_pipeline = build_opt_pipeline(opt_cfg.level, false);
            let effective_cache_dir = if pipeline_opts.disable_cache {
                None
            } else {
                pipeline_opts.cache_dir.as_deref()
            };
            let inc = crate::incremental::compile_module_incremental(
                &parsed,
                &link_cfg.root_fn_syms,
                &link_cfg.sym_to_module,
                opt_cfg,
                &cpu,
                mattr_arg.as_deref(),
                cgu_pipeline,
                &backend_args,
                link_cfg.shared,
                link_cfg.debug_info,
                effective_cache_dir,
                &temps.dir,
            )?;
            stats.cgu_total = inc.cgu_total;
            stats.cgu_cached = inc.cgu_cached;
            stats.cgu_compiled = inc.cgu_compiled;
            stats.llvm_opt_ms = inc.llvm_opt_ms;
            stats.ir_lines_after = stats.ir_lines_before;

            let defined_syms: HashSet<&str> = parsed
                .functions
                .iter()
                .map(|f| f.sym.as_str())
                .collect();
            let c_linked = vec![false; link_cfg.c_sources.len()];
            link_native_objects(
                &inc.obj_paths,
                &defined_syms,
                raw_ir,
                opt_cfg,
                link_cfg,
                pipeline_opts,
                emit,
                &cpu,
                &features,
                use_fast_math,
                &c_linked,
                false,
                &mut temps,
            )?;
            drop(temps);
            return Ok(());
        }
    }

    // -------------------------------------------------------------------------
    // Stage 3: Full-LTO User C Source Bitcode Linking + Optional Rust Runtime Bitcode LTO
    // -------------------------------------------------------------------------
    let mut c_sources_linked_in_ir = vec![false; link_cfg.c_sources.len()];
    let mut opt_input_path = raw_ll_path.clone();

    let should_link_user_c_bc = opt_cfg.target_spec().supports_native_host_link()
        && opt_cfg.lto == LtoMode::Full
        && opt_cfg.level != OptLevel::O0
        && !link_cfg.c_sources.is_empty();

    if should_link_user_c_bc {
        let (extra_bc_paths, flags) = compile_c_sources_to_bc_parallel(
            &link_cfg.c_sources,
            opt_cfg,
            &cpu,
            &features,
            use_fast_math,
            &mut temps,
        )?;
        c_sources_linked_in_ir = flags;

        if !extra_bc_paths.is_empty() {
            let merged_bc = temps.make_temp("dm_merged", "bc");
            let mut link_cmd = Command::new("llvm-link");
            link_cmd.arg(&raw_ll_path);
            for extra_bc in &extra_bc_paths {
                link_cmd.arg(extra_bc);
            }
            link_cmd.arg("-o").arg(&merged_bc);

            run_tool(
                "llvm-link",
                &mut link_cmd,
                "merge Demantoid IR with user C bitcode",
            )?;

            opt_input_path = merged_bc;
        }
    }

    // Optional cross-language bitcode LTO with `libdemantoid_rt.bc` when enabled and
    // LLVM major versions match; automatically falls back to native `libdemantoid_rt.a`.
    let mut rt_bitcode_merged = false;
    if pipeline_opts.rt_bitcode_lto
        && !link_cfg.freestanding
        && opt_cfg.target_spec().supports_native_host_link()
        && opt_cfg.lto != LtoMode::None
        && opt_cfg.level != OptLevel::O0
    {
        if let Some(rt_bc) = resolve_rust_runtime_bitcode_for_runtime(&link_cfg.runtime_c_path) {
            let merged_rt_bc = temps.make_temp("dm_rt_lto", "bc");
            let mut rt_link_cmd = Command::new("llvm-link");
            rt_link_cmd
                .arg(&opt_input_path)
                .arg(&rt_bc)
                .arg("-o")
                .arg(&merged_rt_bc);
            if run_tool(
                "llvm-link",
                &mut rt_link_cmd,
                "merge Demantoid IR with demantoid-rt bitcode",
            )
            .is_ok()
            {
                opt_input_path = merged_rt_bc;
                rt_bitcode_merged = true;
            }
        }
    }

    // -------------------------------------------------------------------------
    // Stage 4: LLVM 23 Middle-End IR Optimizer (`opt`) — All 6 Architectures
    // -------------------------------------------------------------------------
    let resolved_pgo_profile = match &pipeline_opts.pgo_mode {
        PgoMode::Use(path) => Some(resolve_pgo_profile_file(path, &mut temps)?),
        PgoMode::None | PgoMode::Generate => None,
    };

    let has_main = ir_defines_main(raw_ir);
    let has_unlinked_c_sources = c_sources_linked_in_ir.iter().any(|&linked| !linked);
    let public_api_list: Option<String> = if link_cfg.shared {
        if !link_cfg.exported_syms.is_empty() {
            Some(link_cfg.exported_syms.join(","))
        } else {
            None
        }
    } else if has_main {
        if link_cfg.exported_syms.is_empty() {
            Some("main".to_string())
        } else {
            let mut list = vec!["main".to_string()];
            list.extend(link_cfg.exported_syms.iter().cloned());
            Some(list.join(","))
        }
    } else {
        None
    };
    let can_internalize = !link_cfg.freestanding
        && opt_cfg.target_spec().supports_native_host_link()
        && opt_cfg.lto != LtoMode::None
        && opt_cfg.level != OptLevel::O0
        && public_api_list.is_some()
        && !has_unlinked_c_sources;

    let selected_pipeline = build_opt_pipeline(opt_cfg.level, can_internalize).or_else(|| {
        if pipeline_opts.pgo_mode != PgoMode::None {
            Some("default<O1>")
        } else {
            None
        }
    });

    let codegen_input_path: PathBuf = if let Some(pass_pipeline) = selected_pipeline {
        let opt_bc = temps.make_temp("dm_opt", "bc");
        let opt_start = Instant::now();

        let mut opt_cmd = Command::new("opt");
        opt_cmd.arg(format!("-passes={pass_pipeline}"));
        if opt_cfg.level.is_aggressive() {
            opt_cmd.arg("-enable-loop-distribute");
            opt_cmd.arg("-enable-loop-flatten");
            if opt_cfg.target_spec().arch == TargetArch::X86_64 {
                // Avoid unprofitable high-shuffle/high-spill SLP trees (e.g. mixed
                // 128/256-bit sqrt/div trees on AVX2) while keeping profitable SIMD.
                opt_cmd.arg("-slp-threshold=4");
            }
        }
        if can_internalize && pass_pipeline.starts_with("internalize") {
            if let Some(ref api_list) = public_api_list {
                opt_cmd.arg(format!("-internalize-public-api-list={api_list}"));
            }
        }
        for pgo_arg in pgo_opt_args(&pipeline_opts.pgo_mode, resolved_pgo_profile.as_deref()) {
            opt_cmd.arg(pgo_arg);
        }
        opt_cmd.arg(format!("-mtriple={}", opt_cfg.target_spec().triple()));
        if !is_generic_cpu(&cpu) {
            opt_cmd.arg(format!("-mcpu={cpu}"));
        }
        if let Some(ref mattr) = mattr_arg {
            opt_cmd.arg(mattr);
        }
        opt_cmd.arg(&opt_input_path).arg("-o").arg(&opt_bc);

        run_tool(
            "opt",
            &mut opt_cmd,
            &format!(
                "LLVM middle-end optimization ({}, {})",
                opt_cfg.target_spec().triple(),
                opt_cfg.level.as_flag()
            ),
        )?;
        stats.llvm_opt_ms = opt_start.elapsed().as_millis() as u64;

        if let Some(bc_path) = emit.emit_bc {
            std::fs::copy(&opt_bc, bc_path).map_err(|e| {
                diag(format!(
                    "failed to write optimized LLVM bitcode `{}`: {e}",
                    bc_path.display()
                ))
            })?;
        }

        if emit.emit_llvm.is_some() || opt_cfg.emit_opt_report {
            let mut dis_cmd = Command::new("llvm-dis");
            dis_cmd.arg(&opt_bc).arg("-o").arg("-");
            let dis_out = run_tool("llvm-dis", &mut dis_cmd, "disassemble optimized bitcode")?;
            let dis_ir = String::from_utf8_lossy(&dis_out.stdout);
            stats.ir_lines_after = dis_ir.lines().count();

            if let Some(ll_path) = emit.emit_llvm {
                std::fs::write(ll_path, dis_ir.as_bytes()).map_err(|e| {
                    diag(format!(
                        "failed to write optimized LLVM IR `{}`: {e}",
                        ll_path.display()
                    ))
                })?;
            }
        }

        opt_bc
    } else {
        // -O0: skip `opt`
        stats.llvm_opt_ms = 0;
        stats.ir_lines_after = stats.ir_lines_before;

        if let Some(ll_path) = emit.emit_llvm {
            std::fs::write(ll_path, raw_ir).map_err(|e| {
                diag(format!(
                    "failed to write LLVM IR `{}`: {e}",
                    ll_path.display()
                ))
            })?;
        }

        if let Some(bc_path) = emit.emit_bc {
            let mut as_cmd = Command::new("llvm-as");
            as_cmd.arg(&raw_ll_path).arg("-o").arg(bc_path);
            run_tool("llvm-as", &mut as_cmd, "assemble -O0 LLVM bitcode")?;
        }

        raw_ll_path
    };

    // -------------------------------------------------------------------------
    // Stage 5: Architecture-Specific Machine Codegen (`llc`) & Linking (`clang`)
    // -------------------------------------------------------------------------
    let mut backend_args = llc_args(opt_cfg, &cpu, mattr_arg.as_deref());
    let spec = opt_cfg.target_spec();
    if link_cfg.shared
        && !matches!(spec.os, TargetOs::Windows | TargetOs::Wasi)
        && spec.arch != TargetArch::Wasm32
        && !backend_args.iter().any(|a| a.starts_with("-relocation-model="))
    {
        backend_args.push("-relocation-model=pic".to_string());
    }

    if let Some(asm_path) = emit.emit_asm {
        let mut llc_cmd = Command::new("llc");
        llc_cmd
            .args(&backend_args)
            .arg("-filetype=asm")
            .arg(&codegen_input_path)
            .arg("-o")
            .arg(asm_path);

        run_tool(
            "llc",
            &mut llc_cmd,
            &format!("emit assembly for {}", spec.triple()),
        )?;
        if emit.output_path.as_os_str().is_empty() || emit.output_path == asm_path {
            return Ok(());
        }
    }

    if link_cfg.freestanding {
        let wants_obj_only = link_cfg.linker_script.is_none()
            && emit
                .output_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("o"));

        if wants_obj_only {
            let mut llc_cmd = Command::new("llc");
            llc_cmd
                .args(&backend_args)
                .arg("-filetype=obj")
                .arg(&codegen_input_path)
                .arg("-o")
                .arg(emit.output_path);

            run_tool(
                "llc",
                &mut llc_cmd,
                &format!("emit freestanding object for {}", spec.triple()),
            )?;
        } else {
            let obj_path = temps.make_temp("dm_freestanding", "o");
            let mut llc_cmd = Command::new("llc");
            llc_cmd
                .args(&backend_args)
                .arg("-filetype=obj")
                .arg(&codegen_input_path)
                .arg("-o")
                .arg(&obj_path);

            run_tool(
                "llc",
                &mut llc_cmd,
                &format!("emit freestanding object for {}", spec.triple()),
            )?;

            let mut link_cmd = Command::new("ld.lld");
            if link_cfg.shared {
                link_cmd.arg("-shared");
                if !link_cfg.exported_syms.is_empty()
                    && matches!(spec.os, TargetOs::Linux | TargetOs::Freebsd)
                {
                    let ver_path = temps.make_temp("dm_exports", "ver");
                    let mut script = String::from("{\n  global:\n");
                    for sym in &link_cfg.exported_syms {
                        script.push_str(&format!("    {sym};\n"));
                    }
                    script.push_str("  local:\n    *;\n};\n");
                    std::fs::write(&ver_path, script).map_err(|e| {
                        diag(format!("failed to write linker version script: {e}"))
                    })?;
                    link_cmd.arg(format!("--version-script={}", ver_path.display()));
                }
            }
            if let Some(ref script) = link_cfg.linker_script {
                link_cmd.arg("-T").arg(script);
            }
            link_cmd.arg(&obj_path);
            for (idx, c_src) in link_cfg.c_sources.iter().enumerate() {
                if !c_sources_linked_in_ir.get(idx).copied().unwrap_or(false) {
                    link_cmd.arg(c_src);
                }
            }
            for dir in &link_cfg.link_dirs {
                link_cmd.arg(format!("-L{dir}"));
            }
            for lib in &link_cfg.link_libs {
                link_cmd.arg(format!("-l{lib}"));
            }
            link_cmd.arg("-o").arg(emit.output_path);

            run_tool(
                "ld.lld",
                &mut link_cmd,
                &format!("freestanding link for {}", spec.triple()),
            )?;
        }
    } else if spec.supports_native_host_link() {
        let obj_path = temps.make_temp("dm_obj", "o");
        let mut llc_cmd = Command::new("llc");
        llc_cmd
            .args(&backend_args)
            .arg("-function-sections")
            .arg("-data-sections")
            .arg("-filetype=obj")
            .arg(&codegen_input_path)
            .arg("-o")
            .arg(&obj_path);

        run_tool(
            "llc",
            &mut llc_cmd,
            &format!("emit native object for {}", spec.triple()),
        )?;

        let empty_defined = HashSet::new();
        link_native_objects(
            &[obj_path],
            &empty_defined,
            raw_ir,
            opt_cfg,
            link_cfg,
            pipeline_opts,
            emit,
            &cpu,
            &features,
            use_fast_math,
            &c_sources_linked_in_ir,
            rt_bitcode_merged,
            &mut temps,
        )?;
    } else {
        // Cross-target object emission (x86 / ARM64 / ARM32 / RISC-V 64 / Wasm32 / Windows / macOS / FreeBSD / WASI)
        let mut llc_cmd = Command::new("llc");
        llc_cmd
            .args(&backend_args)
            .arg("-filetype=obj")
            .arg(&codegen_input_path)
            .arg("-o")
            .arg(emit.output_path);

        run_tool(
            "llc",
            &mut llc_cmd,
            &format!("emit cross-target object for {}", spec.triple()),
        )?;
    }

    drop(temps);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn link_native_objects(
    obj_paths: &[PathBuf],
    defined_syms: &HashSet<&str>,
    raw_ir: &str,
    opt_cfg: &OptConfig,
    link_cfg: &LinkConfig,
    pipeline_opts: &PipelineOptions,
    emit: &EmitTargets<'_>,
    cpu: &str,
    features: &[String],
    use_fast_math: bool,
    c_sources_linked_in_ir: &[bool],
    rt_bitcode_merged: bool,
    temps: &mut TempFileGuard,
) -> Result<(), Vec<Diagnostic>> {
    let spec = opt_cfg.target_spec();
    let mut link_cmd = Command::new("clang");
    link_cmd.arg(format!("--target={}", spec.triple()));
    if link_cfg.shared {
        if spec.os == TargetOs::Macos {
            link_cmd.arg("-dynamiclib");
        } else {
            link_cmd.arg("-shared");
        }
    }
    if opt_cfg.level == OptLevel::O0 || link_cfg.debug_info {
        link_cmd.arg("-g");
    }
    if matches!(spec.os, TargetOs::Linux | TargetOs::Freebsd) && has_lld() {
        link_cmd.arg("-fuse-ld=lld");
    }
    // Smart dead-stripping: only link referenced functions/data from user code, std/, and demantoid-rt.
    let strip_all = opt_cfg.level.is_size() && !link_cfg.debug_info && !link_cfg.shared;
    match spec.os {
        TargetOs::Linux | TargetOs::Freebsd => {
            link_cmd.arg("-Wl,--gc-sections");
            if has_lld() {
                link_cmd.arg("-Wl,--icf=safe");
            }
            if link_cfg.shared {
                link_cmd.arg("-Wl,--exclude-libs,ALL");
                if !link_cfg.exported_syms.is_empty() {
                    let ver_path = temps.make_temp("dm_exports", "ver");
                    let mut script = String::from("{\n  global:\n");
                    for sym in &link_cfg.exported_syms {
                        script.push_str(&format!("    {sym};\n"));
                    }
                    script.push_str("  local:\n    *;\n};\n");
                    std::fs::write(&ver_path, script)
                        .map_err(|e| diag(format!("failed to write linker version script: {e}")))?;
                    link_cmd.arg(format!("-Wl,--version-script={}", ver_path.display()));
                }
            }
            if strip_all {
                link_cmd.arg("-Wl,--strip-all");
            } else if opt_cfg.level != OptLevel::O0 && !link_cfg.debug_info {
                link_cmd.arg("-Wl,--strip-debug");
            }
        }
        TargetOs::Macos => {
            link_cmd.arg("-Wl,-dead_strip");
            if link_cfg.shared && !link_cfg.exported_syms.is_empty() {
                let exp_path = temps.make_temp("dm_exports", "exp");
                let mut list = String::new();
                for sym in &link_cfg.exported_syms {
                    list.push_str(&format!("_{sym}\n"));
                }
                std::fs::write(&exp_path, list).map_err(|e| {
                    diag(format!("failed to write macOS exported symbols list: {e}"))
                })?;
                link_cmd.arg("-Wl,-exported_symbols_list").arg(&exp_path);
            }
            if strip_all {
                link_cmd.arg("-Wl,-S").arg("-Wl,-x");
            } else if opt_cfg.level != OptLevel::O0 && !link_cfg.debug_info {
                link_cmd.arg("-Wl,-S");
            }
        }
        TargetOs::Windows => {
            if spec.triple().contains("msvc") {
                link_cmd.arg("-Wl,/OPT:REF");
            } else {
                link_cmd.arg("-Wl,--gc-sections");
                if link_cfg.shared {
                    link_cmd.arg("-Wl,--exclude-libs,ALL");
                }
                if strip_all {
                    link_cmd.arg("-Wl,--strip-all");
                } else if opt_cfg.level != OptLevel::O0 && !link_cfg.debug_info {
                    link_cmd.arg("-Wl,--strip-debug");
                }
            }
        }
        _ => {}
    }
    for flag in pgo_and_bolt_link_args(
        &pipeline_opts.pgo_mode,
        pipeline_opts.emit_relocs,
        spec.os,
    ) {
        link_cmd.arg(flag);
    }
    for obj in obj_paths {
        link_cmd.arg(obj);
    }

    let has_unlinked_c_file = link_cfg.c_sources.iter().enumerate().any(|(idx, path)| {
        !c_sources_linked_in_ir.get(idx).copied().unwrap_or(false)
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("c"))
    });

    if has_unlinked_c_file {
        link_cmd
            .arg(clang_opt_flag(opt_cfg.level))
            .arg("-fno-math-errno");
        append_clang_target_args(&mut link_cmd, opt_cfg.target, cpu, features, use_fast_math);
    }

    for (idx, c_src) in link_cfg.c_sources.iter().enumerate() {
        if !c_sources_linked_in_ir.get(idx).copied().unwrap_or(false) {
            link_cmd.arg(c_src);
        }
    }

    // Smart 3-tier runtime selection:
    //   - None:     zero external `@dm_*` calls -> skip runtime completely (~4 KB binary!)
    //   - CoreOnly: all `@dm_*` calls satisfied by `#![no_std]` `libdemantoid_rt_core.a` (~8-20 KB, 0 Rust std!)
    //   - Full:     needs full `libdemantoid_rt.a` (String/Array/DME/FS/Net/Sync/GPU)
    let rt_core_name = if cfg!(windows) {
        "demantoid_rt_core.lib"
    } else {
        "libdemantoid_rt_core.a"
    };
    let rt_core_path = link_cfg.runtime_c_path.with_file_name(rt_core_name);
    let rt_mode = if rt_bitcode_merged {
        RuntimeLinkMode::Full
    } else {
        select_runtime_link_mode_from_objs(obj_paths, defined_syms, raw_ir, rt_core_path.is_file())
    };
    match rt_mode {
        RuntimeLinkMode::None => {}
        RuntimeLinkMode::CoreOnly => {
            link_cmd.arg(&rt_core_path);
        }
        RuntimeLinkMode::Full => {
            link_cmd.arg(&link_cfg.runtime_c_path);
        }
    }

    for dir in &link_cfg.link_dirs {
        link_cmd.arg(format!("-L{dir}"));
    }
    for lib in &link_cfg.link_libs {
        link_cmd.arg(format!("-l{lib}"));
    }
    for lib in &link_cfg.auto_libs {
        if !link_cfg.link_libs.contains(lib) {
            link_cmd.arg(format!("-l{lib}"));
        }
    }
    for dmh_lib in &link_cfg.dmh_libs {
        link_cmd.arg(dmh_lib);
        if spec.os != TargetOs::Windows {
            if let Some(parent) = dmh_lib.parent() {
                if !parent.as_os_str().is_empty() {
                    let abs_dir = parent.canonicalize().unwrap_or_else(|_| parent.to_path_buf());
                    link_cmd.arg(format!("-Wl,-rpath,{}", abs_dir.display()));
                }
            }
        }
    }

    if spec.os == TargetOs::Windows {
        link_cmd.args(["-lws2_32", "-lbcrypt", "-luserenv", "-lntdll"]);
    } else {
        if spec.needs_libm() {
            link_cmd.arg("-lm");
        }
        if spec.needs_lpthread() {
            link_cmd.arg("-lpthread");
        }
        if spec.os == TargetOs::Linux {
            link_cmd.arg("-ldl");
        }
    }
    link_cmd.arg("-o").arg(emit.output_path);

    run_tool("clang", &mut link_cmd, "native link")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime_c_path() -> PathBuf {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        resolve_rust_runtime_lib(Some(&root))
            .expect("demantoid-rt staticlib must be resolvable or buildable")
    }

    fn empty_link_cfg() -> LinkConfig {
        LinkConfig {
            runtime_c_path: runtime_c_path(),
            c_sources: Vec::new(),
            link_libs: Vec::new(),
            link_dirs: Vec::new(),
            auto_libs: Vec::new(),
            dmh_libs: Vec::new(),
            freestanding: false,
            shared: false,
            exported_syms: Vec::new(),
            linker_script: None,
            debug_info: false,
            root_fn_syms: HashSet::new(),
            sym_to_module: HashMap::new(),
        }
    }

    #[test]
    fn opt_pipeline_strings_are_llvm23_valid() {
        assert_eq!(build_opt_pipeline(OptLevel::O0, false), None);
        assert_eq!(build_opt_pipeline(OptLevel::O0, true), None);
        assert_eq!(build_opt_pipeline(OptLevel::O1, false), Some("default<O1>"));
        assert_eq!(build_opt_pipeline(OptLevel::O2, false), Some("default<O2>"));
        assert_eq!(build_opt_pipeline(OptLevel::Os, false), Some("default<O2>"));
        assert_eq!(build_opt_pipeline(OptLevel::Oz, false), Some("default<O2>"));
        assert_eq!(
            build_opt_pipeline(OptLevel::O2, true),
            Some("internalize,default<O2>,globaldce")
        );
        let o3 = build_opt_pipeline(OptLevel::O3, false).unwrap();
        assert!(o3.starts_with("default<O3>,function("));
        assert!(o3.contains("loop-vectorize"));
        assert!(o3.ends_with(",globaldce,mergefunc"));

        let o3_int = build_opt_pipeline(OptLevel::Ofast, true).unwrap();
        assert!(o3_int.starts_with("internalize,default<O3>,ipsccp,function("));
    }

    #[test]
    fn llc_args_respect_arch_and_llvm23_flags() {
        let cfg_x64 = OptConfig::for_level(OptLevel::Ofast, TargetArch::X86_64);
        let args_x64 = llc_args(&cfg_x64, "native", None);
        assert!(args_x64.contains(&"-mtriple=x86_64-pc-linux-gnu".to_string()));
        assert!(args_x64.contains(&"-mcpu=native".to_string()));
        assert!(args_x64.contains(&"-O3".to_string()));
        assert!(args_x64.contains(&"-relocation-model=pic".to_string()));
        assert!(args_x64.contains(&"--enable-no-trapping-fp-math".to_string()));
        assert!(!args_x64.contains(&"-fp-contract=fast".to_string()));
        assert!(!args_x64.contains(&"-enable-unsafe-fp-math".to_string()));

        let cfg_arm64 = OptConfig::for_level(OptLevel::O3, TargetArch::Arm64);
        let args_arm64 = llc_args(&cfg_arm64, "neoverse-v2", Some("-mattr=+neon,+fullfp16"));
        assert!(args_arm64.contains(&"-relocation-model=pic".to_string()));
        assert!(args_arm64.contains(&"-fp-contract=fast".to_string()));

        let cfg_wasm = OptConfig::for_level(OptLevel::O2, TargetArch::Wasm32);
        let args_wasm = llc_args(&cfg_wasm, "generic", Some("-mattr=+simd128"));
        assert!(!args_wasm.iter().any(|a| a.starts_with("-mcpu=")));
        assert!(!args_wasm.contains(&"-relocation-model=pic".to_string()));
    }

    #[test]
    fn normalize_features_handles_arm64_fp16() {
        let out = normalize_features(
            TargetArch::Arm64,
            vec!["+neon".into(), "+fp16".into(), "-fp16".into()],
        );
        assert_eq!(out, vec!["+neon", "+fullfp16", "-fullfp16"]);
    }

    #[test]
    fn end_to_end_native_x86_64_full_lto_and_emits() {
        let ir = r#"target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"

declare void @dm_puts_i64(i64)

define i64 @dead_helper(i64 %x) {
  %r = add i64 %x, 99
  ret i64 %r
}

define i32 @main() {
entry:
  call void @dm_puts_i64(i64 42)
  ret i32 0
}
"#;
        let mut guard = TempFileGuard::new();
        let bin = guard.make_temp("dm_test_bin", "out");
        let ll_opt = guard.make_temp("dm_test_opt", "ll");
        let ll_unopt = guard.make_temp("dm_test_unopt", "ll");
        let bc_opt = guard.make_temp("dm_test_opt", "bc");

        let mut cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        cfg.emit_opt_report = true;
        let emit = EmitTargets {
            output_path: &bin,
            emit_llvm: Some(&ll_opt),
            emit_llvm_unopt: Some(&ll_unopt),
            emit_bc: Some(&bc_opt),
            emit_asm: None,
        };
        let mut stats = OptStats::default();
        run_llvm_pipeline(ir, &cfg, &empty_link_cfg(), &emit, &mut stats)
            .expect("native O3 Full-LTO pipeline should succeed");

        assert!(stats.ir_lines_before > 0);
        assert!(stats.ir_lines_after > 0);
        assert!(ll_opt.is_file());
        assert!(ll_unopt.is_file());
        assert!(bc_opt.is_file());

        let opt_ir_text = std::fs::read_to_string(&ll_opt).unwrap();
        assert!(!opt_ir_text.contains("@dead_helper"));

        let run = Command::new(&bin).output().expect("execute built binary");
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "42");
    }

    #[test]
    fn end_to_end_o0_skips_opt_and_emits_bitcode() {
        let ir = r#"target triple = "x86_64-pc-linux-gnu"

declare void @dm_puts_i64(i64)

define i32 @main() {
entry:
  call void @dm_puts_i64(i64 7)
  ret i32 0
}
"#;
        let mut guard = TempFileGuard::new();
        let bin = guard.make_temp("dm_test_o0", "out");
        let bc = guard.make_temp("dm_test_o0", "bc");
        let cfg = OptConfig::for_level(OptLevel::O0, TargetArch::X86_64);
        let emit = EmitTargets {
            output_path: &bin,
            emit_bc: Some(&bc),
            ..Default::default()
        };
        let mut stats = OptStats::default();
        run_llvm_pipeline(ir, &cfg, &empty_link_cfg(), &emit, &mut stats)
            .expect("O0 pipeline should succeed");

        assert_eq!(stats.llvm_opt_ms, 0);
        assert_eq!(stats.ir_lines_before, stats.ir_lines_after);
        assert!(bc.is_file());

        let run = Command::new(&bin).output().expect("execute O0 binary");
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "7");
    }

    #[test]
    fn end_to_end_all_six_architectures_asm_and_cross_obj() {
        let ir = r#"define i64 @add_mul(i64 %a, i64 %b) {
entry:
  %s = add i64 %a, %b
  %m = mul i64 %s, 3
  ret i64 %m
}
"#;
        let targets = [
            TargetArch::X86_64,
            TargetArch::X86,
            TargetArch::Arm64,
            TargetArch::Arm32,
            TargetArch::Riscv64,
            TargetArch::Wasm32,
        ];

        let mut guard = TempFileGuard::new();
        for target in targets {
            let cfg = OptConfig::for_level(OptLevel::O3, target);
            let asm = guard.make_temp(&format!("dm_asm_{target}"), "s");
            let emit_asm = EmitTargets {
                emit_asm: Some(&asm),
                ..Default::default()
            };
            let mut stats = OptStats::default();
            run_llvm_pipeline(ir, &cfg, &empty_link_cfg(), &emit_asm, &mut stats)
                .unwrap_or_else(|e| panic!("asm failed for {target}: {e:?}"));
            assert!(std::fs::metadata(&asm).unwrap().len() > 0);

            if !target.supports_native_host_link() {
                let obj = guard.make_temp(&format!("dm_obj_{target}"), "o");
                let emit_obj = EmitTargets {
                    output_path: &obj,
                    ..Default::default()
                };
                let mut obj_stats = OptStats::default();
                run_llvm_pipeline(ir, &cfg, &empty_link_cfg(), &emit_obj, &mut obj_stats)
                    .unwrap_or_else(|e| panic!("obj failed for {target}: {e:?}"));
                assert!(std::fs::metadata(&obj).unwrap().len() > 0);
            }
        }
    }

    #[test]
    fn end_to_end_full_lto_parallel_c_sources() {
        let mut guard = TempFileGuard::new();
        let c1 = guard.make_temp("dm_extra1", "c");
        let c2 = guard.make_temp("dm_extra2", "c");
        std::fs::write(&c1, "long long extra_a(long long x) { return x * 10; }\n").unwrap();
        std::fs::write(&c2, "long long extra_b(long long x) { return x + 5; }\n").unwrap();

        let ir = r#"target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"

declare i64 @extra_a(i64)
declare i64 @extra_b(i64)
declare void @dm_puts_i64(i64)

define i32 @main() {
entry:
  %a = call i64 @extra_a(i64 4)
  %b = call i64 @extra_b(i64 %a)
  call void @dm_puts_i64(i64 %b)
  ret i32 0
}
"#;
        let bin = guard.make_temp("dm_csrc_lto", "out");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let mut link_cfg = empty_link_cfg();
        link_cfg.c_sources = vec![c1, c2];
        let emit = EmitTargets {
            output_path: &bin,
            ..Default::default()
        };
        let mut stats = OptStats::default();
        run_llvm_pipeline(ir, &cfg, &link_cfg, &emit, &mut stats)
            .expect("Full LTO with parallel C sources should succeed");

        let run = Command::new(&bin).output().expect("execute binary");
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "45");
    }

    #[test]
    fn pgo_opt_args_and_bolt_link_args() {
        assert!(pgo_opt_args(&PgoMode::None, None).is_empty());
        assert_eq!(
            pgo_opt_args(&PgoMode::Generate, None),
            vec!["--pgo-kind=pgo-instr-gen-pipeline"]
        );
        let prof = PathBuf::from("/tmp/example.profdata");
        assert_eq!(
            pgo_opt_args(&PgoMode::Use(prof.clone()), Some(&prof)),
            vec![
                "--pgo-kind=pgo-instr-use-pipeline",
                "--profile-file=/tmp/example.profdata",
            ]
        );

        assert!(pgo_and_bolt_link_args(&PgoMode::None, false, TargetOs::Linux).is_empty());
        assert_eq!(
            pgo_and_bolt_link_args(&PgoMode::Generate, false, TargetOs::Linux),
            vec!["-fprofile-instr-generate"]
        );
        assert_eq!(
            pgo_and_bolt_link_args(&PgoMode::None, true, TargetOs::Linux),
            vec!["-Wl,--emit-relocs"]
        );
        assert_eq!(
            pgo_and_bolt_link_args(&PgoMode::Generate, true, TargetOs::Freebsd),
            vec!["-fprofile-instr-generate", "-Wl,--emit-relocs"]
        );
        // Non-ELF targets do not emit GNU/ELF `--emit-relocs`
        assert!(pgo_and_bolt_link_args(&PgoMode::None, true, TargetOs::Macos).is_empty());
        assert!(pgo_and_bolt_link_args(&PgoMode::None, true, TargetOs::Windows).is_empty());

        // `has_bolt()` must never panic regardless of whether llvm-bolt is installed
        let _ = has_bolt();
    }

    #[test]
    fn llvm_major_version_parsing_and_rt_bitcode_fallback() {
        assert_eq!(
            parse_llvm_major_version("LLVM (http://llvm.org/):\n  LLVM version 23.1.7\n"),
            Some(23)
        );
        assert_eq!(
            parse_llvm_major_version("rustc 1.100.1\nLLVM version: 23.1.5\n"),
            Some(23)
        );
        assert_eq!(parse_llvm_major_version("no version here"), None);
        assert!(system_llvm_major_version().is_some());

        // Even with rt_bitcode_lto enabled and no libdemantoid_rt.bc present, pipeline falls back
        // seamlessly to native libdemantoid_rt.a.
        let ir = r#"target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"

declare void @dm_puts_i64(i64)

define i32 @main() {
entry:
  call void @dm_puts_i64(i64 123)
  ret i32 0
}
"#;
        let mut guard = TempFileGuard::new();
        let bin = guard.make_temp("dm_rt_lto_fallback", "out");
        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
        let pipe_opts = PipelineOptions {
            pgo_mode: PgoMode::None,
            emit_relocs: false,
            rt_bitcode_lto: true,
            cache_dir: None,
            disable_cache: false,
        };
        let emit = EmitTargets {
            output_path: &bin,
            ..Default::default()
        };
        let mut stats = OptStats::default();
        run_llvm_pipeline_with_options(ir, &cfg, &empty_link_cfg(), &emit, &pipe_opts, &mut stats)
            .expect("rt_bitcode_lto should fall back cleanly to native staticlib");

        let run = Command::new(&bin).output().expect("execute binary");
        assert!(run.status.success());
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "123");
    }

    #[test]
    fn end_to_end_pgo_generate_merge_use_and_emit_relocs() {
        if !has_pgo_runtime() {
            // Gracefully skip on hosts without compiler-rt profile library installed.
            return;
        }

        let ir = r#"target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-pc-linux-gnu"

declare void @dm_puts_i64(i64)

define i64 @branchy(i64 %x) {
entry:
  %c = icmp sgt i64 %x, 0
  br i1 %c, label %pos, label %neg
pos:
  %a = add i64 %x, 1
  ret i64 %a
neg:
  %b = sub i64 0, %x
  ret i64 %b
}

define i32 @main() {
entry:
  br label %loop
loop:
  %i = phi i64 [ 0, %entry ], [ %next, %loop ]
  %acc = phi i64 [ 0, %entry ], [ %acc2, %loop ]
  %v = call i64 @branchy(i64 %i)
  %acc2 = add i64 %acc, %v
  %next = add i64 %i, 1
  %done = icmp eq i64 %next, 100
  br i1 %done, label %exit, label %loop
exit:
  call void @dm_puts_i64(i64 %acc2)
  ret i32 0
}
"#;
        let mut guard = TempFileGuard::new();
        let gen_bin = guard.make_temp("dm_pgo_gen", "out");
        let profraw = guard.make_temp("dm_pgo", "profraw");
        let profdata = guard.make_temp("dm_pgo_explicit", "profdata");
        let use_bin_raw = guard.make_temp("dm_pgo_use_raw", "out");
        let use_bin_data = guard.make_temp("dm_pgo_use_data", "out");
        let use_ll = guard.make_temp("dm_pgo_use", "ll");

        let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);

        // 1. Build instrumented binary (`PgoMode::Generate`)
        let gen_opts = PipelineOptions {
            pgo_mode: PgoMode::Generate,
            emit_relocs: false,
            rt_bitcode_lto: false,
            cache_dir: None,
            disable_cache: false,
        };
        let mut stats = OptStats::default();
        run_llvm_pipeline_with_options(
            ir,
            &cfg,
            &empty_link_cfg(),
            &EmitTargets {
                output_path: &gen_bin,
                ..Default::default()
            },
            &gen_opts,
            &mut stats,
        )
        .expect("PGO generate build should succeed");

        // 2. Run instrumented binary to produce `.profraw`
        let run_gen = Command::new(&gen_bin)
            .env("LLVM_PROFILE_FILE", &profraw)
            .output()
            .expect("execute PGO instrumented binary");
        assert!(run_gen.status.success());
        assert_eq!(String::from_utf8_lossy(&run_gen.stdout).trim(), "5049");
        assert!(profraw.is_file(), "expected .profraw to be written");

        // 3. Recompile directly from `.profraw` (auto-merged via llvm-profdata) + `--emit-relocs`
        let use_raw_opts = PipelineOptions {
            pgo_mode: PgoMode::Use(profraw.clone()),
            emit_relocs: true,
            rt_bitcode_lto: false,
            cache_dir: None,
            disable_cache: false,
        };
        let mut use_raw_stats = OptStats::default();
        run_llvm_pipeline_with_options(
            ir,
            &cfg,
            &empty_link_cfg(),
            &EmitTargets {
                output_path: &use_bin_raw,
                emit_llvm: Some(&use_ll),
                ..Default::default()
            },
            &use_raw_opts,
            &mut use_raw_stats,
        )
        .expect("PGO use from .profraw with --emit-relocs should succeed");

        let opt_ir = std::fs::read_to_string(&use_ll).expect("read PGO-optimized IR");
        assert!(
            opt_ir.contains("!prof") && opt_ir.contains("function_entry_count"),
            "expected PGO profile metadata in optimized IR"
        );

        let run_use_raw = Command::new(&use_bin_raw)
            .output()
            .expect("execute PGO-optimized binary");
        assert!(run_use_raw.status.success());
        assert_eq!(String::from_utf8_lossy(&run_use_raw.stdout).trim(), "5049");

        // 4. Also verify explicit `llvm-profdata merge` -> `.profdata` -> `PgoMode::Use`
        let merge_out = Command::new("llvm-profdata")
            .arg("merge")
            .arg(format!("-output={}", profdata.display()))
            .arg(&profraw)
            .output()
            .expect("run llvm-profdata merge");
        assert!(merge_out.status.success());

        let use_data_opts = PipelineOptions {
            pgo_mode: PgoMode::Use(profdata),
            emit_relocs: true,
            rt_bitcode_lto: false,
            cache_dir: None,
            disable_cache: false,
        };
        let mut use_data_stats = OptStats::default();
        run_llvm_pipeline_with_options(
            ir,
            &cfg,
            &empty_link_cfg(),
            &EmitTargets {
                output_path: &use_bin_data,
                ..Default::default()
            },
            &use_data_opts,
            &mut use_data_stats,
        )
        .expect("PGO use from .profdata should succeed");

        let run_use_data = Command::new(&use_bin_data)
            .output()
            .expect("execute PGO-optimized binary from .profdata");
        assert!(run_use_data.status.success());
        assert_eq!(String::from_utf8_lossy(&run_use_data.stdout).trim(), "5049");
    }

    #[test]
    fn linker_error_extractors_identify_missing_libs_and_symbols() {
        assert_eq!(
            extract_missing_lib("/usr/bin/ld: cannot find -lsqlite3: No such file or directory"),
            Some("sqlite3".to_string())
        );
        assert_eq!(
            extract_missing_lib("ld.lld: error: unable to find library -lzstd"),
            Some("zstd".to_string())
        );
        assert_eq!(
            extract_missing_lib("ld: library 'crypto' not found"),
            Some("crypto".to_string())
        );
        assert_eq!(
            extract_undefined_symbols("ld.lld: error: undefined symbol: sqlite3_open_v2\nld.lld: error: undefined symbol: sqlite3_close_v2"),
            vec!["sqlite3_open_v2".to_string(), "sqlite3_close_v2".to_string()]
        );
        assert_eq!(
            extract_undefined_symbols("main.o: undefined reference to `ZSTD_compress'"),
            vec!["ZSTD_compress".to_string()]
        );
    }
}
