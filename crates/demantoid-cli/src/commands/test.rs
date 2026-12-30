use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

use demantoid_ast::{Expr, ExprKind, FnBody, Item, ItemKind, Span, Stmt, StmtKind};
use demantoid_codegen_llvm::incremental::Hasher128;
use demantoid_codegen_llvm::pipeline::{self, PipelineOptions};
use demantoid_codegen_llvm::{
    compile_to_native_full, CodegenOptions, EmitTargets, OptLevel, TargetSpec,
};
use demantoid_parser::parse_str;
use demantoid_typeck::{load_and_check_with_cfg, CfgContext};
use demantoid_verify::{verify_program, VerifyOptions};

use crate::args::{parse_flag_value, OptOverrides};
use crate::cache::{
    collect_transitive_deps, compute_artifact_key, get_verified_cached_binary, resolve_cache_dir,
    store_cached_binary, BuildKeyInput,
};
use crate::manifest::discover_manifest;
use crate::util::{cli_error, make_unique_temp_bin, render_errors, CliTempFile};

// ============================================================================
// `dm test [path]` — Parallel Incremental Native Test Runner & Online Watch Mode
// ============================================================================

struct TestRunConfig<'a> {
    std_root: Option<&'a Path>,
    rt: &'a Path,
    cfg: &'a CfgContext,
    opts: &'a CodegenOptions,
    cache_dir: Option<&'a Path>,
    pipeline_base: &'a PipelineOptions,
    verified_gate: bool,
    ffi_debug: bool,
    update_snapshots: bool,
    filter: Option<&'a str>,
    cache_stats: bool,
}

struct TestOutcome {
    idx: usize,
    passed: bool,
    status_line: String,
    stdout: String,
    stderr: String,
    opt_report: Option<String>,
    diags: Vec<(String, Vec<demantoid_ast::Diagnostic>)>,
}

pub(crate) fn cmd_test(
    args: &[String],
    std_root: Option<&Path>,
    rt_path: Option<&Path>,
) -> ExitCode {
    let Some(rt) = rt_path else {
        cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
        return ExitCode::FAILURE;
    };

    let mut target: Option<PathBuf> = None;
    let mut filter: Option<String> = None;
    let mut opt_overrides = OptOverrides::default();
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();
    let mut verified_gate = false;
    let mut ffi_debug = false;
    let mut update_snapshots = false;
    let mut watch_mode = false;
    let mut watch_poll_ms: u64 = 150;
    let mut watch_max_events: Option<usize> = None;

    let mut i = 0;
    while i < args.len() {
        match opt_overrides.try_parse_arg(args, &mut i, false) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--filter") {
            Ok(Some(val)) => {
                filter = Some(val.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--watch-poll-ms") {
            Ok(Some(val)) => {
                match val.parse::<u64>() {
                    Ok(ms) if ms >= 20 => watch_poll_ms = ms,
                    _ => {
                        eprintln!("error: invalid `--watch-poll-ms` value `{val}` (expected integer >= 20)");
                        return ExitCode::FAILURE;
                    }
                }
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        match parse_flag_value(args, &mut i, "--watch-max-events") {
            Ok(Some(val)) => {
                match val.parse::<usize>() {
                    Ok(n) => watch_max_events = Some(n),
                    Err(_) => {
                        eprintln!("error: invalid `--watch-max-events` value `{val}` (expected non-negative integer)");
                        return ExitCode::FAILURE;
                    }
                }
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }
        let cur = args[i].as_str();
        match cur {
            "--watch" | "--online" | "-w" => {
                watch_mode = true;
                i += 1;
            }
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--ffi-debug" => {
                ffi_debug = true;
                i += 1;
            }
            "--update-snapshots" => {
                update_snapshots = true;
                i += 1;
            }
            "-l" if i + 1 < args.len() => {
                link_libs.push(args[i + 1].clone());
                i += 2;
            }
            "-l" => {
                eprintln!("error: option `-l` requires a value");
                return ExitCode::FAILURE;
            }
            "-L" if i + 1 < args.len() => {
                link_dirs.push(args[i + 1].clone());
                i += 2;
            }
            "-L" => {
                eprintln!("error: option `-L` requires a value");
                return ExitCode::FAILURE;
            }
            "--c-src" if i + 1 < args.len() => {
                c_sources.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--c-src" => {
                eprintln!("error: option `--c-src` requires a value");
                return ExitCode::FAILURE;
            }
            other if other.starts_with("-l") && other.len() > 2 => {
                link_libs.push(other[2..].to_string());
                i += 1;
            }
            other if other.starts_with("-L") && other.len() > 2 => {
                link_dirs.push(other[2..].to_string());
                i += 1;
            }
            other if !other.starts_with('-') => {
                if target.is_some() {
                    eprintln!(
                        "error: `dm test` accepts only one target path (unexpected `{other}`)"
                    );
                    return ExitCode::FAILURE;
                }
                target = Some(PathBuf::from(other));
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let target = target.unwrap_or_else(|| PathBuf::from("."));

    // Inherit link settings from optional `demantoid.toml` if present
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let manifest = discover_manifest(&target).or_else(|| discover_manifest(&cwd));
    if let Some(ref m) = manifest {
        for lib in &m.link_libs {
            if !link_libs.contains(lib) {
                link_libs.push(lib.clone());
            }
        }
        for dir in &m.link_dirs {
            if !link_dirs.contains(dir) {
                link_dirs.push(dir.clone());
            }
        }
        for csrc in m.resolved_c_sources() {
            if !c_sources.contains(&csrc) {
                c_sources.push(csrc);
            }
        }
    }

    let mut test_files = discover_filtered_tests(&target, filter.as_deref());
    if test_files.is_empty() {
        cli_error(
            "C0008",
            &format!(
                "no `*_test.dm` or `*_spec.dm` files found under `{}`{}",
                target.display(),
                filter
                    .as_deref()
                    .map(|f| format!(" matching filter `{f}`"))
                    .unwrap_or_default()
            ),
            Some("name test files `*_test.dm` or `*_spec.dm` (e.g. `tests/math_test.dm`), or pass a `.dm` file path directly"),
        );
        return ExitCode::FAILURE;
    }

    let host_target = TargetSpec::host();
    let cfg = host_target.cfg_context(false).with_test(true);
    let opts = opt_overrides.to_codegen_options(
        OptLevel::O1,
        host_target,
        verified_gate,
        link_libs,
        link_dirs,
        c_sources,
    );
    let use_cache = !opt_overrides.no_cache;
    let cache_dir_buf = resolve_cache_dir(manifest.as_ref());
    let mut pipeline_base = opt_overrides.to_pipeline_options();
    if use_cache && pipeline_base.cache_dir.is_none() {
        pipeline_base.cache_dir = Some(cache_dir_buf.clone());
    }

    let run_cfg = TestRunConfig {
        std_root,
        rt,
        cfg: &cfg,
        opts: &opts,
        cache_dir: if use_cache {
            Some(cache_dir_buf.as_path())
        } else {
            None
        },
        pipeline_base: &pipeline_base,
        verified_gate,
        ffi_debug,
        update_snapshots,
        filter: filter.as_deref(),
        cache_stats: opt_overrides.cache_stats,
    };

    if !watch_mode {
        let (passed, failed) = run_test_batch(&test_files, &run_cfg, false);
        println!();
        return if failed == 0 {
            println!("test result: ok. {passed} passed; 0 failed");
            ExitCode::SUCCESS
        } else {
            println!("test result: FAILED. {passed} passed; {failed} failed");
            ExitCode::FAILURE
        };
    }

    // ========================================================================
    // Online Continuous Watch Mode (`dm test --watch` / `--online` / `-w`)
    // ========================================================================
    run_online_watch_loop(
        &target,
        &mut test_files,
        &run_cfg,
        Duration::from_millis(watch_poll_ms),
        watch_max_events,
    )
}

fn discover_filtered_tests(target: &Path, filter: Option<&str>) -> Vec<PathBuf> {
    let mut test_files = Vec::new();
    discover_test_files(target, &mut test_files);
    test_files.sort();
    test_files.dedup();
    if let Some(flt) = filter {
        if target.is_dir() {
            let matching_paths: Vec<PathBuf> = test_files
                .iter()
                .filter(|p| p.to_string_lossy().contains(flt))
                .cloned()
                .collect();
            if !matching_paths.is_empty() {
                test_files = matching_paths;
            }
        }
    }
    test_files
}

fn run_single_test_file(
    idx: usize,
    path: &Path,
    run_cfg: &TestRunConfig<'_>,
    exact_tests: Option<&[String]>,
    show_pass_stdout: bool,
) -> TestOutcome {
    let start = Instant::now();
    let path_str = path.to_string_lossy().to_string();

    // Level-1 whole-binary cache fast path for unchanged test files
    let can_use_bin_cache = run_cfg.cache_dir.is_some() && !run_cfg.opts.emit_opt_report;
    let bin_cache_key = if can_use_bin_cache {
        let mut opts_with_src = run_cfg.opts.clone();
        opts_with_src.source_file = Some(path.to_path_buf());
        compute_artifact_key(&BuildKeyInput {
            source_path: path,
            opts: &opts_with_src,
            verified_gate: run_cfg.verified_gate,
            cfg_test: true,
            cfg_bench: false,
            cfg_bench_name: None,
            rt_path: run_cfg.rt,
            std_root: run_cfg.std_root,
        })
    } else {
        None
    };

    let mut tmp_guard: Option<CliTempFile> = None;
    let mut opt_report: Option<String> = None;
    let mut cache_note = String::new();

    let exe_path: PathBuf = if let (Some(cdir), Some(ref key)) = (run_cfg.cache_dir, &bin_cache_key)
    {
        if let Some(cached) = get_verified_cached_binary(cdir, key) {
            cache_note = " [cached]".to_string();
            cached
        } else {
            match compile_test_binary(idx, path, run_cfg) {
                Ok((guard, stats)) => {
                    let bin = guard.0.clone();
                    store_cached_binary(cdir, key, &bin);
                    if run_cfg.opts.emit_opt_report {
                        opt_report = Some(stats.format_report(&run_cfg.opts.to_opt_config()));
                    }
                    if stats.cgu_total > 0 && (run_cfg.cache_stats || stats.cgu_cached > 0) {
                        cache_note = format!(
                            " [incremental {}/{} cached]",
                            stats.cgu_cached, stats.cgu_total
                        );
                    }
                    tmp_guard = Some(guard);
                    bin
                }
                Err(outcome) => return *outcome,
            }
        }
    } else {
        match compile_test_binary(idx, path, run_cfg) {
            Ok((guard, stats)) => {
                let bin = guard.0.clone();
                if run_cfg.opts.emit_opt_report {
                    opt_report = Some(stats.format_report(&run_cfg.opts.to_opt_config()));
                }
                tmp_guard = Some(guard);
                bin
            }
            Err(outcome) => return *outcome,
        }
    };

    let mut run_cmd = Command::new(&exe_path);
    if std::env::var_os("DM_BACKTRACE").is_none() {
        run_cmd.env("DM_BACKTRACE", "1");
    }
    if run_cfg.ffi_debug {
        run_cmd.env("DM_ALLOC_DEBUG", "1");
    }
    if run_cfg.update_snapshots {
        run_cmd.env("DM_UPDATE_SNAPSHOTS", "1");
    }
    if let Some(flt) = run_cfg.filter {
        run_cmd.env("DM_TEST_FILTER", flt);
    }
    if let Some(exact) = exact_tests {
        if !exact.is_empty() {
            run_cmd.env("DM_TEST_EXACT_FILTERS", exact.join("\n"));
        }
    }
    let output = run_cmd.output();
    drop(tmp_guard);
    let elapsed_ms = start.elapsed().as_millis();

    match output {
        Ok(out) if out.status.success() => TestOutcome {
            idx,
            passed: true,
            status_line: format!(
                "test {} ... ok ({elapsed_ms}ms){cache_note}",
                path.display()
            ),
            stdout: if show_pass_stdout {
                String::from_utf8_lossy(&out.stdout).into_owned()
            } else {
                String::new()
            },
            stderr: String::new(),
            opt_report,
            diags: Vec::new(),
        },
        Ok(out) => TestOutcome {
            idx,
            passed: false,
            status_line: format!(
                "test {} ... FAILED (exit {}, {elapsed_ms}ms){cache_note}",
                path.display(),
                out.status.code().unwrap_or(1)
            ),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            opt_report,
            diags: Vec::new(),
        },
        Err(e) => TestOutcome {
            idx,
            passed: false,
            status_line: format!("test {} ... FAILED ({e})", path.display()),
            stdout: String::new(),
            stderr: String::new(),
            opt_report,
            diags: vec![(path_str, Vec::new())],
        },
    }
}

fn compile_test_binary(
    idx: usize,
    path: &Path,
    run_cfg: &TestRunConfig<'_>,
) -> Result<(CliTempFile, demantoid_codegen_llvm::OptStats), Box<TestOutcome>> {
    let path_str = path.to_string_lossy().to_string();
    let checked = match load_and_check_with_cfg(path, run_cfg.std_root, run_cfg.cfg) {
        Ok(c) => c,
        Err(diags) => {
            return Err(Box::new(TestOutcome {
                idx,
                passed: false,
                status_line: format!("test {} ... FAILED (typecheck)", path.display()),
                stdout: String::new(),
                stderr: String::new(),
                opt_report: None,
                diags: vec![(path_str, diags)],
            }));
        }
    };

    if run_cfg.verified_gate {
        let v_opts = VerifyOptions {
            cache_dir: run_cfg.cache_dir.map(|p| p.to_path_buf()),
            ..VerifyOptions::default()
        };
        if let Err(diags) = verify_program(&checked, &v_opts) {
            return Err(Box::new(TestOutcome {
                idx,
                passed: false,
                status_line: format!("test {} ... FAILED (verify)", path.display()),
                stdout: String::new(),
                stderr: String::new(),
                opt_report: None,
                diags: vec![(path_str, diags)],
            }));
        }
    }

    let tmp_guard = CliTempFile(make_unique_temp_bin(&format!("dm_test_{idx}")));
    let tmp_bin = tmp_guard.0.clone();
    let emit = EmitTargets {
        output_path: &tmp_bin,
        emit_llvm: None,
        emit_llvm_unopt: None,
        emit_bc: None,
        emit_asm: None,
    };

    let mut file_opts = run_cfg.opts.clone();
    file_opts.source_file = Some(path.to_path_buf());
    let pipe_opts = run_cfg.pipeline_base.clone();

    match pipeline::with_pipeline_options(pipe_opts, || {
        compile_to_native_full(&checked, &file_opts, run_cfg.rt, &emit)
    }) {
        Ok(stats) => Ok((tmp_guard, stats)),
        Err(diags) => Err(Box::new(TestOutcome {
            idx,
            passed: false,
            status_line: format!("test {} ... FAILED (codegen)", path.display()),
            stdout: String::new(),
            stderr: String::new(),
            opt_report: None,
            diags: vec![(path_str, diags)],
        })),
    }
}

fn run_test_batch(
    test_files: &[PathBuf],
    run_cfg: &TestRunConfig<'_>,
    show_pass_stdout: bool,
) -> (usize, usize) {
    println!("running {} test file(s)", test_files.len());

    let next_idx = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
        .min(8)
        .min(test_files.len().max(1));

    let results: Mutex<Vec<TestOutcome>> = Mutex::new(Vec::with_capacity(test_files.len()));
    let next_ref = &next_idx;
    let results_ref = &results;

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(move || loop {
                let idx = next_ref.fetch_add(1, Ordering::Relaxed);
                if idx >= test_files.len() {
                    break;
                }
                let outcome =
                    run_single_test_file(idx, &test_files[idx], run_cfg, None, show_pass_stdout);
                results_ref
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .push(outcome);
            });
        }
    });

    let mut outcomes = results.into_inner().unwrap_or_else(|e| e.into_inner());
    outcomes.sort_by_key(|o| o.idx);

    let mut passed = 0usize;
    let mut failed = 0usize;
    for o in outcomes {
        print_test_outcome(&o);
        if o.passed {
            passed += 1;
        } else {
            failed += 1;
        }
    }
    (passed, failed)
}

fn print_test_outcome(o: &TestOutcome) {
    if let Some(ref rep) = o.opt_report {
        print!("{rep}");
    }
    println!("{}", o.status_line);
    for (p, diags) in &o.diags {
        if !diags.is_empty() {
            render_errors(p, diags);
        }
    }
    if !o.stdout.trim().is_empty() {
        if o.passed {
            println!("{}", o.stdout.trim_end());
        } else {
            println!("--- stdout ---\n{}", o.stdout.trim_end());
        }
    }
    if !o.stderr.trim().is_empty() {
        eprintln!("--- stderr ---\n{}", o.stderr.trim_end());
    }
    let _ = std::io::stdout().flush();
}

// ============================================================================
// AST-Level Spec Case Snapshot & Diff Engine (for Online Continuous Testing)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    mtime_secs: u64,
    mtime_nanos: u32,
    content_hash: String,
}

impl FileStamp {
    fn read(path: &Path) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        let (mtime_secs, mtime_nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or((0, 0));
        let bytes = fs::read(path).ok()?;
        let mut h = Hasher128::new();
        h.feed(&bytes);
        Some(Self {
            len: meta.len(),
            mtime_secs,
            mtime_nanos,
            content_hash: h.finish_hex(),
        })
    }

    fn quick_matches(&self, path: &Path) -> bool {
        let Ok(meta) = fs::metadata(path) else {
            return false;
        };
        let (secs, nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| (d.as_secs(), d.subsec_nanos()))
            .unwrap_or((0, 0));
        meta.len() == self.len && secs == self.mtime_secs && nanos == self.mtime_nanos
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SpecSnapshot {
    /// Map from full example name (`"Group > Subgroup > example"`) -> normalized body hash.
    cases: BTreeMap<String, String>,
    /// Hash of all non-comment, non-whitespace source outside `it`/`xit`/`it!`/`xit!` blocks
    /// (imports, helpers, structs, factories, `before_each`/`after_each` hooks, etc.).
    shared_hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum SpecDiff {
    /// Only specific test cases were added and/or modified; run ONLY these exact tests!
    Targeted {
        added: Vec<String>,
        modified: Vec<String>,
    },
    /// Shared helpers, hooks, factories, or non-RSpec `def main` changed; run entire test file.
    FullFile,
    /// Only whitespace/comments changed or tests were solely removed; nothing new/modified to run.
    NoTestsAffected,
}

fn hash_normalized_source(slice: &str) -> String {
    let mut h = Hasher128::new();
    for line in slice.lines() {
        let stripped = strip_line_comment(line).trim();
        if !stripped.is_empty() {
            h.feed_str(stripped);
        }
    }
    h.finish_hex()
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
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
        } else if bytes[i] == b'#' {
            return &line[..i];
        }
        i += 1;
    }
    line
}

fn extract_spec_snapshot(src: &str) -> Option<SpecSnapshot> {
    let prog = parse_str(src).ok()?;
    let mut cases: BTreeMap<String, String> = BTreeMap::new();
    let mut test_spans: Vec<(usize, usize)> = Vec::new();
    let mut group_stack: Vec<String> = Vec::new();

    walk_items_for_specs(
        &prog.items,
        src,
        &mut group_stack,
        &mut cases,
        &mut test_spans,
    );

    // Build shared hash from all source segments outside individual `it` spans
    test_spans.sort_by_key(|&(s, e)| (s, e));
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (s, e) in test_spans {
        let s = s.min(src.len());
        let e = e.min(src.len());
        if s >= e {
            continue;
        }
        if let Some(last) = merged.last_mut() {
            if s <= last.1 {
                last.1 = last.1.max(e);
                continue;
            }
        }
        merged.push((s, e));
    }

    let mut shared_buf = String::with_capacity(src.len());
    let mut cursor = 0usize;
    for (s, e) in merged {
        if cursor < s {
            shared_buf.push_str(&src[cursor..s]);
            shared_buf.push('\n');
        }
        cursor = e;
    }
    if cursor < src.len() {
        shared_buf.push_str(&src[cursor..]);
    }

    Some(SpecSnapshot {
        cases,
        shared_hash: hash_normalized_source(&shared_buf),
    })
}

fn walk_items_for_specs(
    items: &[Item],
    src: &str,
    group_stack: &mut Vec<String>,
    cases: &mut BTreeMap<String, String>,
    test_spans: &mut Vec<(usize, usize)>,
) {
    for item in items {
        match &item.kind {
            ItemKind::Module(m) => {
                walk_items_for_specs(&m.items, src, group_stack, cases, test_spans);
            }
            ItemKind::Fn(f) => {
                if let Some(ref body) = f.body {
                    match body {
                        FnBody::Block(stmts) => {
                            walk_stmts_for_specs(stmts, src, group_stack, cases, test_spans);
                        }
                        FnBody::Expr(e) => {
                            walk_expr_for_specs(e, e.span, src, group_stack, cases, test_spans);
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

fn walk_stmts_for_specs(
    stmts: &[Stmt],
    src: &str,
    group_stack: &mut Vec<String>,
    cases: &mut BTreeMap<String, String>,
    test_spans: &mut Vec<(usize, usize)>,
) {
    for stmt in stmts {
        match &stmt.kind {
            StmtKind::Expr(e) => {
                walk_expr_for_specs(e, stmt.span, src, group_stack, cases, test_spans);
            }
            StmtKind::While { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Defer(body) => {
                walk_stmts_for_specs(body, src, group_stack, cases, test_spans);
            }
            _ => {}
        }
    }
}

fn first_str_arg(args: &[demantoid_ast::Arg]) -> Option<String> {
    let first = args.first()?;
    if let ExprKind::StringLit(s) = &first.value.kind {
        Some(s.clone())
    } else {
        None
    }
}

fn walk_expr_for_specs(
    expr: &Expr,
    stmt_span: Span,
    src: &str,
    group_stack: &mut Vec<String>,
    cases: &mut BTreeMap<String, String>,
    test_spans: &mut Vec<(usize, usize)>,
) {
    match &expr.kind {
        ExprKind::Call {
            callee,
            args,
            block: Some(blk),
            ..
        } => {
            let call_name = match &callee.kind {
                ExprKind::Ident(fname) => Some(fname.as_str()),
                ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
                _ => None,
            };
            if let Some(fname) = call_name {
                match fname {
                    "describe" | "context" | "describe!" | "context!" => {
                        if let Some(title) = first_str_arg(args) {
                            group_stack.push(title);
                            walk_stmts_for_specs(&blk.body, src, group_stack, cases, test_spans);
                            group_stack.pop();
                            return;
                        }
                    }
                    "it" | "xit" | "it!" | "xit!" => {
                        if let Some(ex_name) = first_str_arg(args) {
                            let full = if group_stack.is_empty() {
                                ex_name
                            } else {
                                format!("{} > {ex_name}", group_stack.join(" > "))
                            };
                            let start = stmt_span.start.min(src.len());
                            let end = stmt_span.end.min(src.len());
                            let slice = if start < end { &src[start..end] } else { "" };
                            cases.insert(full, hash_normalized_source(slice));
                            test_spans.push((start, end));
                            return;
                        }
                    }
                    "run_specs!" => {
                        walk_stmts_for_specs(&blk.body, src, group_stack, cases, test_spans);
                        return;
                    }
                    _ => {}
                }
            }
            walk_stmts_for_specs(&blk.body, src, group_stack, cases, test_spans);
        }
        ExprKind::If {
            then_branch,
            elsifs,
            else_branch,
            ..
        } => {
            walk_stmts_for_specs(then_branch, src, group_stack, cases, test_spans);
            for (_, body) in elsifs {
                walk_stmts_for_specs(body, src, group_stack, cases, test_spans);
            }
            if let Some(eb) = else_branch {
                walk_stmts_for_specs(eb, src, group_stack, cases, test_spans);
            }
        }
        _ => {}
    }
}

fn diff_spec_snapshots(old: Option<&SpecSnapshot>, new: Option<&SpecSnapshot>) -> SpecDiff {
    let (Some(old), Some(new)) = (old, new) else {
        return SpecDiff::FullFile;
    };
    if new.cases.is_empty() {
        return SpecDiff::FullFile;
    }
    if old.shared_hash != new.shared_hash {
        return SpecDiff::FullFile;
    }
    let mut added = Vec::new();
    let mut modified = Vec::new();
    for (name, new_hash) in &new.cases {
        match old.cases.get(name) {
            None => added.push(name.clone()),
            Some(old_hash) if old_hash != new_hash => modified.push(name.clone()),
            Some(_) => {}
        }
    }
    if added.is_empty() && modified.is_empty() {
        SpecDiff::NoTestsAffected
    } else {
        SpecDiff::Targeted { added, modified }
    }
}

fn run_online_watch_loop(
    target: &Path,
    test_files: &mut Vec<PathBuf>,
    run_cfg: &TestRunConfig<'_>,
    poll_interval: Duration,
    max_events: Option<usize>,
) -> ExitCode {
    println!("[watch] initial full test pass...");
    let (passed, failed) = run_test_batch(test_files, run_cfg, false);
    println!();
    if failed == 0 {
        println!("test result: ok. {passed} passed; 0 failed");
    } else {
        println!("test result: FAILED. {passed} passed; {failed} failed");
    }

    // Build initial file stamps, spec case snapshots, and transitive dependency graph
    let mut test_snapshots: HashMap<PathBuf, Option<SpecSnapshot>> = HashMap::new();
    let mut test_deps: HashMap<PathBuf, Vec<PathBuf>> = HashMap::new();
    let mut watched_stamps: HashMap<PathBuf, FileStamp> = HashMap::new();

    for tf in test_files.iter() {
        refresh_test_tracking(
            tf,
            run_cfg.std_root,
            &mut test_snapshots,
            &mut test_deps,
            &mut watched_stamps,
        );
    }

    println!(
        "[watch] online test mode active — watching {} test file(s) and {} total file(s) (save to run new/modified tests; Ctrl+C to exit)",
        test_files.len(),
        watched_stamps.len()
    );
    let _ = std::io::stdout().flush();

    let mut events_handled = 0usize;
    loop {
        if let Some(limit) = max_events {
            if events_handled >= limit {
                return ExitCode::SUCCESS;
            }
        }
        std::thread::sleep(poll_interval);

        // 1. Check for newly added test files in target directory
        let current_discovered = discover_filtered_tests(target, run_cfg.filter);
        let prev_set: HashSet<PathBuf> = test_files.iter().cloned().collect();
        let mut newly_created_tests: Vec<PathBuf> = Vec::new();
        for f in &current_discovered {
            if !prev_set.contains(f) {
                newly_created_tests.push(f.clone());
            }
        }
        *test_files = current_discovered;

        // 2. Detect modified files among all watched test & source files
        let mut changed_files: Vec<PathBuf> = Vec::new();
        let tracked_paths: Vec<PathBuf> = watched_stamps.keys().cloned().collect();
        for p in tracked_paths {
            if let Some(prev) = watched_stamps.get(&p) {
                if prev.quick_matches(&p) {
                    continue;
                }
                if let Some(now) = FileStamp::read(&p) {
                    if now.content_hash != prev.content_hash {
                        changed_files.push(p.clone());
                        watched_stamps.insert(p, now);
                    } else {
                        // Only mtime touched; update stamp without triggering run
                        watched_stamps.insert(p, now);
                    }
                }
            }
        }

        if newly_created_tests.is_empty() && changed_files.is_empty() {
            continue;
        }

        // Brief debounce settle window so editors finishing multi-step writes complete cleanly
        std::thread::sleep(Duration::from_millis(25));

        let test_set: HashSet<PathBuf> = test_files.iter().cloned().collect();
        let mut changed_test_files: BTreeSet<PathBuf> = BTreeSet::new();
        let mut changed_source_files: Vec<PathBuf> = Vec::new();

        for cf in changed_files {
            if test_set.contains(&cf) {
                changed_test_files.insert(cf);
            } else {
                changed_source_files.push(cf);
            }
        }

        // Find all test files affected by changed imported source files
        let mut full_rerun_from_dep: BTreeSet<PathBuf> = BTreeSet::new();
        if !changed_source_files.is_empty() {
            let changed_canons: HashSet<PathBuf> = changed_source_files
                .iter()
                .map(|p| p.canonicalize().unwrap_or_else(|_| p.clone()))
                .collect();
            for (tf, deps) in &test_deps {
                let depends = deps.iter().any(|d| {
                    let c = d.canonicalize().unwrap_or_else(|_| d.clone());
                    changed_canons.contains(&c)
                });
                if depends {
                    full_rerun_from_dep.insert(tf.clone());
                }
            }
        }

        // Handle newly created test files
        for nf in &newly_created_tests {
            println!("\n[watch] detected new test file: {}", nf.display());
            refresh_test_tracking(
                nf,
                run_cfg.std_root,
                &mut test_snapshots,
                &mut test_deps,
                &mut watched_stamps,
            );
            let outcome = run_single_test_file(0, nf, run_cfg, None, true);
            print_test_outcome(&outcome);
            events_handled += 1;
        }

        // Handle modified test files with AST-level new/modified test detection!
        for tf in &changed_test_files {
            let old_snap = test_snapshots.get(tf).and_then(|s| s.as_ref()).cloned();
            let new_src = fs::read_to_string(tf).unwrap_or_default();
            let new_snap = extract_spec_snapshot(&new_src);

            // Re-sync stamp & deps in case new imports were added
            if let Some(st) = FileStamp::read(tf) {
                watched_stamps.insert(tf.clone(), st);
            }
            let deps = collect_transitive_deps(tf, run_cfg.std_root, false);
            for d in &deps {
                if !watched_stamps.contains_key(d) {
                    if let Some(st) = FileStamp::read(d) {
                        watched_stamps.insert(d.clone(), st);
                    }
                }
            }
            test_deps.insert(tf.clone(), deps);

            // Only advance snapshot when the file parsed cleanly so syntax errors during typing
            // don't lose the previous known test baseline!
            if new_snap.is_some() {
                test_snapshots.insert(tf.clone(), new_snap.clone());
            }

            if full_rerun_from_dep.remove(tf) {
                println!(
                    "\n[watch] dependency and spec changed -> re-running {}",
                    tf.display()
                );
                let outcome = run_single_test_file(0, tf, run_cfg, None, true);
                print_test_outcome(&outcome);
                events_handled += 1;
                continue;
            }

            match diff_spec_snapshots(old_snap.as_ref(), new_snap.as_ref()) {
                SpecDiff::Targeted { added, modified } => {
                    println!(
                        "\n[watch] detected {} new, {} modified test(s) in {}:",
                        added.len(),
                        modified.len(),
                        tf.display()
                    );
                    for name in &added {
                        println!("  + {name}");
                    }
                    for name in &modified {
                        println!("  ~ {name}");
                    }
                    let mut exact: Vec<String> = Vec::with_capacity(added.len() + modified.len());
                    exact.extend(added);
                    exact.extend(modified);
                    let outcome = run_single_test_file(0, tf, run_cfg, Some(&exact), true);
                    print_test_outcome(&outcome);
                    events_handled += 1;
                }
                SpecDiff::FullFile => {
                    println!(
                        "\n[watch] spec file updated -> compiling & running {}",
                        tf.display()
                    );
                    let outcome = run_single_test_file(0, tf, run_cfg, None, true);
                    print_test_outcome(&outcome);
                    events_handled += 1;
                }
                SpecDiff::NoTestsAffected => {
                    println!(
                        "\n[watch] {} saved (no new or modified test cases)",
                        tf.display()
                    );
                    let _ = std::io::stdout().flush();
                }
            }
        }

        // Handle test files affected purely by an edited imported source module
        if !full_rerun_from_dep.is_empty() {
            let src_list: Vec<String> = changed_source_files
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            println!(
                "\n[watch] source modified ({}) -> re-running {} affected test file(s)",
                src_list.join(", "),
                full_rerun_from_dep.len()
            );
            let affected: Vec<PathBuf> = full_rerun_from_dep.into_iter().collect();
            let (p, f) = run_test_batch(&affected, run_cfg, true);
            println!("watch result: {p} passed; {f} failed");
            let _ = std::io::stdout().flush();
            events_handled += 1;
        }
    }
}

fn refresh_test_tracking(
    tf: &Path,
    std_root: Option<&Path>,
    test_snapshots: &mut HashMap<PathBuf, Option<SpecSnapshot>>,
    test_deps: &mut HashMap<PathBuf, Vec<PathBuf>>,
    watched_stamps: &mut HashMap<PathBuf, FileStamp>,
) {
    if let Some(st) = FileStamp::read(tf) {
        watched_stamps.insert(tf.to_path_buf(), st);
    }
    let src = fs::read_to_string(tf).unwrap_or_default();
    test_snapshots.insert(tf.to_path_buf(), extract_spec_snapshot(&src));
    let deps = collect_transitive_deps(tf, std_root, false);
    for d in &deps {
        if !watched_stamps.contains_key(d) {
            if let Some(st) = FileStamp::read(d) {
                watched_stamps.insert(d.clone(), st);
            }
        }
    }
    test_deps.insert(tf.to_path_buf(), deps);
}

fn discover_test_files(path: &Path, out: &mut Vec<PathBuf>) {
    if path.is_file() {
        if path.extension().and_then(|e| e.to_str()) == Some("dm") {
            out.push(path.to_path_buf());
        }
        return;
    }
    if !path.is_dir() {
        return;
    }
    let tests_subdir = path.join("tests");
    let spec_subdir = path.join("spec");
    let specs_subdir = path.join("specs");
    let has_test_dir = tests_subdir.is_dir() || spec_subdir.is_dir() || specs_subdir.is_dir();
    if tests_subdir.is_dir() {
        walk_test_dir(&tests_subdir, out);
    }
    if spec_subdir.is_dir() {
        walk_test_dir(&spec_subdir, out);
    }
    if specs_subdir.is_dir() {
        walk_test_dir(&specs_subdir, out);
    }
    if has_test_dir {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() && is_test_dm_file(&p) {
                    out.push(p);
                }
            }
        }
    } else {
        walk_test_dir(path, out);
    }
}

fn walk_test_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if p.is_dir() {
            if matches!(name_str.as_ref(), "target" | ".git" | ".dm-cache" | "node_modules") {
                continue;
            }
            walk_test_dir(&p, out);
        } else if is_test_dm_file(&p) {
            out.push(p);
        }
    }
}

fn is_test_dm_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.ends_with("_test.dm") || n.ends_with("_spec.dm"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_snapshot_detects_added_and_modified_tests_precisely() {
        let v1 = r#"
module MathSpec
import std.test

describe "Math" do
  it "adds positive numbers" do
    expect(2 + 3).to_eq(5)
  end

  it "subtracts cleanly" do
    expect(10 - 4).to_eq(6)
  end
end
"#;
        // 1. Add a brand new test -> ONLY the new test is detected
        let v2 = r#"
module MathSpec
import std.test

describe "Math" do
  it "adds positive numbers" do
    expect(2 + 3).to_eq(5)
  end

  it "subtracts cleanly" do
    expect(10 - 4).to_eq(6)
  end

  it "multiplies numbers" do
    expect(3 * 4).to_eq(12)
  end
end
"#;
        // 2. Modify an existing test -> ONLY that modified test is detected
        let v3 = v2.replace("expect(10 - 4).to_eq(6)", "expect(10 - 3).to_eq(7)");

        // 3. Edit a shared helper outside `it` -> triggers FullFile re-run
        let v4 = v3.replace("import std.test\n", "import std.test\ndef helper -> Int64 = 1\n");

        let s1 = extract_spec_snapshot(v1).unwrap();
        let s2 = extract_spec_snapshot(v2).unwrap();
        let s3 = extract_spec_snapshot(&v3).unwrap();
        let s4 = extract_spec_snapshot(&v4).unwrap();

        assert_eq!(
            diff_spec_snapshots(Some(&s1), Some(&s2)),
            SpecDiff::Targeted {
                added: vec!["Math > multiplies numbers".to_string()],
                modified: Vec::new(),
            }
        );
        assert_eq!(
            diff_spec_snapshots(Some(&s2), Some(&s3)),
            SpecDiff::Targeted {
                added: Vec::new(),
                modified: vec!["Math > subtracts cleanly".to_string()],
            }
        );
        assert_eq!(
            diff_spec_snapshots(Some(&s3), Some(&s4)),
            SpecDiff::FullFile
        );
    }
}
