use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

use demantoid_ast::Diagnostic;
use demantoid_codegen_llvm::{
    compile_to_native_full, CodegenOptions, EmitTargets, LtoMode, OptLevel, OptStats, TargetSpec,
};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{verify_program, VerifyOptions};

use crate::args::parse_flag_value;
use crate::util::{make_unique_temp_bin, render_errors};

// ============================================================================
// `dm bench <file.dm>` — Multi-Tier Parallel Compiler & Runtime Benchmark
// ============================================================================

struct BenchCompiled {
    level: OptLevel,
    lto: LtoMode,
    cpu: String,
    bin_path: PathBuf,
    compile_ms: f64,
    binary_bytes: u64,
    stats: OptStats,
}

struct BenchRow {
    level: OptLevel,
    lto: LtoMode,
    cpu: String,
    compile_ms: f64,
    run_ms: f64,
    binary_bytes: u64,
    stats: OptStats,
}

pub(crate) fn cmd_bench(args: &[String], std_root: Option<&Path>, rt_path: Option<&Path>) -> ExitCode {
    let mut file: Option<String> = None;
    let mut bench_name: Option<String> = None;
    let mut verified_gate = false;
    let mut runtime_contracts_override: Option<bool> = None;
    let mut emit_opt_report = false;
    let mut cpu_override: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    let mut runs: usize = 1;
    let mut levels: Vec<OptLevel> = vec![
        OptLevel::O0,
        OptLevel::O1,
        OptLevel::O2,
        OptLevel::O3,
        OptLevel::Ofast,
    ];
    let mut link_libs: Vec<String> = Vec::new();
    let mut link_dirs: Vec<String> = Vec::new();
    let mut c_sources: Vec<PathBuf> = Vec::new();
    let mut pass_args: Vec<String> = Vec::new();

    let mut i = 0;
    while i < args.len() {
        if args[i] == "--" {
            pass_args.extend(args[i + 1..].iter().cloned());
            break;
        }

        if let Some(val) = args[i].strip_prefix("--bench=") {
            let trimmed = val.trim();
            if trimmed.is_empty() {
                eprintln!("error: `--bench=<name>` requires a non-empty benchmark name");
                return ExitCode::FAILURE;
            }
            bench_name = Some(trimmed.to_string());
            i += 1;
            continue;
        }

        match parse_flag_value(args, &mut i, "--name") {
            Ok(Some(val)) => {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    eprintln!("error: `--name` requires a non-empty benchmark name");
                    return ExitCode::FAILURE;
                }
                bench_name = Some(trimmed.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--filter") {
            Ok(Some(val)) => {
                let trimmed = val.trim();
                if trimmed.is_empty() {
                    eprintln!("error: `--filter` requires a non-empty benchmark name");
                    return ExitCode::FAILURE;
                }
                bench_name = Some(trimmed.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--cpu") {
            Ok(Some(val)) => {
                cpu_override = Some(val.to_string());
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--features") {
            Ok(Some(val)) => {
                for feat in val.split(',') {
                    let trimmed = feat.trim();
                    if !trimmed.is_empty() {
                        features.push(trimmed.to_string());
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

        match parse_flag_value(args, &mut i, "--runs") {
            Ok(Some(val)) => {
                let Ok(k) = val.parse::<usize>() else {
                    eprintln!("error: invalid `--runs` value `{val}` (expected positive integer)");
                    return ExitCode::FAILURE;
                };
                if k == 0 {
                    eprintln!("error: `--runs` must be at least 1");
                    return ExitCode::FAILURE;
                }
                runs = k;
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match parse_flag_value(args, &mut i, "--levels") {
            Ok(Some(val)) => {
                let mut parsed_levels = Vec::new();
                for item in val.split(',') {
                    let trimmed = item.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Some(lvl) = OptLevel::from_str(trimmed) else {
                        eprintln!(
                            "error: unsupported optimization level `{trimmed}` in `--levels` (use O0, O1, O2, O3, Os, Oz, Ofast)"
                        );
                        return ExitCode::FAILURE;
                    };
                    parsed_levels.push(lvl);
                }
                if parsed_levels.is_empty() {
                    eprintln!("error: `--levels` must specify at least one optimization level");
                    return ExitCode::FAILURE;
                }
                levels = parsed_levels;
                continue;
            }
            Ok(None) => {}
            Err(msg) => {
                eprintln!("error: {msg}");
                return ExitCode::FAILURE;
            }
        }

        match args[i].as_str() {
            "--verified" => {
                verified_gate = true;
                i += 1;
            }
            "--runtime-contracts" => {
                runtime_contracts_override = Some(true);
                i += 1;
            }
            "--no-runtime-contracts" => {
                runtime_contracts_override = Some(false);
                i += 1;
            }
            "--opt-report" => {
                emit_opt_report = true;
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
                if file.is_some() {
                    eprintln!("error: `dm bench` accepts only one `.dm` file (unexpected `{other}`)");
                    return ExitCode::FAILURE;
                }
                file = Some(other.to_string());
                i += 1;
            }
            other => {
                eprintln!("error: unknown option `{other}`");
                return ExitCode::FAILURE;
            }
        }
    }

    let Some(path) = file else {
        crate::util::cli_error(
            "C0002",
            "`dm bench` requires a `.dm` file",
            Some("usage: `dm bench <file.dm> [--levels O0,O2,O3] [--runs <k>] [--verified]`"),
        );
        return ExitCode::FAILURE;
    };
    let Some(rt) = rt_path else {
        crate::util::cli_error(
            "C0004",
            "cannot locate or build Rust runtime `libdemantoid_rt.a`",
            Some("build the runtime with `cargo build -p demantoid-rt --release` or run `dm` from the Demantoid workspace root"),
        );
        return ExitCode::FAILURE;
    };

    let target = TargetSpec::host();
    let checked = match load_and_check_with_cfg(
        Path::new(&path),
        std_root,
        &target
            .cfg_context(false)
            .with_bench(true)
            .with_bench_name(bench_name),
    ) {
        Ok(c) => c,
        Err(diags) => {
            render_errors(&path, &diags);
            return ExitCode::FAILURE;
        }
    };

    if verified_gate {
        match verify_program(&checked, &VerifyOptions::default()) {
            Ok(outcome) => {
                println!(
                    "VERIFIED {path} ({}/{} theorems proved by native Demantoid verifier)",
                    outcome.theorems_proved, outcome.theorems_generated
                );
            }
            Err(diags) => {
                let count = diags.len();
                render_errors(&path, &diags);
                eprintln!(
                    "BENCH ABORTED (--verified gate rejected {count} unproved obligation(s))"
                );
                eprintln!(
                    "  = help: run `dm verify {path}` to inspect the failing contract(s) before benchmarking"
                );
                return ExitCode::FAILURE;
            }
        }
    }

    // Compile all requested optimization levels in parallel using std::thread::scope.
    type BenchCompileResult = Result<BenchCompiled, (OptLevel, PathBuf, Vec<Diagnostic>)>;
    let compile_results: Vec<BenchCompileResult> =
        std::thread::scope(|scope| {
            let mut handles = Vec::with_capacity(levels.len());
            for (idx, &level) in levels.iter().enumerate() {
                let checked_ref = &checked;
                let cpu_ref = cpu_override.as_deref();
                let features_ref = &features;
                let libs_ref = &link_libs;
                let dirs_ref = &link_dirs;
                let csrc_ref = &c_sources;

                handles.push(scope.spawn(move || {
                    let bin_path = make_unique_temp_bin(&format!("dm_bench_{idx}"));
                    let mut opts = CodegenOptions::for_target(level, target);
                    opts.runtime_contracts = runtime_contracts_override
                        .unwrap_or(!(verified_gate && level.llvm_numeric() >= 2));
                    opts.emit_opt_report = true;
                    if let Some(cpu) = cpu_ref {
                        opts.cpu = Some(cpu.to_string());
                    }
                    if !features_ref.is_empty() {
                        opts.features.extend(features_ref.iter().cloned());
                    }
                    opts.link_libs = libs_ref.clone();
                    opts.link_dirs = dirs_ref.clone();
                    opts.c_sources = csrc_ref.clone();

                    let resolved_cpu = target.arch.resolved_cpu(opts.cpu.as_deref(), level);
                    let lto = opts.lto;
                    let emit = EmitTargets {
                        output_path: &bin_path,
                        emit_llvm: None,
                        emit_llvm_unopt: None,
                        emit_bc: None,
                        emit_asm: None,
                    };

                    let t0 = Instant::now();
                    match compile_to_native_full(checked_ref, &opts, rt, &emit) {
                        Ok(stats) => {
                            let compile_ms = t0.elapsed().as_secs_f64() * 1000.0;
                            let binary_bytes =
                                fs::metadata(&bin_path).map(|m| m.len()).unwrap_or(0);
                            Ok(BenchCompiled {
                                level,
                                lto,
                                cpu: resolved_cpu,
                                bin_path,
                                compile_ms,
                                binary_bytes,
                                stats,
                            })
                        }
                        Err(diags) => Err((level, bin_path, diags)),
                    }
                }));
            }

            handles
                .into_iter()
                .map(|h| h.join().expect("benchmark compiler thread panicked"))
                .collect()
        });

    let mut compiled: Vec<BenchCompiled> = Vec::with_capacity(compile_results.len());
    let mut build_failed = false;
    for res in compile_results {
        match res {
            Ok(item) => compiled.push(item),
            Err((level, bin_path, diags)) => {
                let _ = fs::remove_file(&bin_path);
                eprintln!("error: compilation failed at {}", level.as_flag());
                render_errors(&path, &diags);
                build_failed = true;
            }
        }
    }
    if build_failed {
        for item in &compiled {
            let _ = fs::remove_file(&item.bin_path);
        }
        return ExitCode::FAILURE;
    }

    // Execute each compiled binary sequentially for accurate wall-clock measurements.
    let mut rows: Vec<BenchRow> = Vec::with_capacity(compiled.len());
    let mut run_failed = false;
    for item in &compiled {
        let mut total_run_ms = 0.0f64;
        for run_idx in 0..runs {
            let r0 = Instant::now();
            match Command::new(&item.bin_path).args(&pass_args).output() {
                Ok(out) if out.status.success() => {
                    total_run_ms += r0.elapsed().as_secs_f64() * 1000.0;
                }
                Ok(out) => {
                    eprintln!(
                        "error: benchmark binary for {} exited with status {} (run {}/{})",
                        item.level.as_flag(),
                        out.status.code().unwrap_or(1),
                        run_idx + 1,
                        runs
                    );
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    if !stdout.trim().is_empty() {
                        eprintln!("--- stdout ---\n{}", stdout.trim_end());
                    }
                    if !stderr.trim().is_empty() {
                        eprintln!("--- stderr ---\n{}", stderr.trim_end());
                    }
                    run_failed = true;
                    break;
                }
                Err(e) => {
                    eprintln!(
                        "error: failed to execute benchmark binary for {}: {e}",
                        item.level.as_flag()
                    );
                    run_failed = true;
                    break;
                }
            }
        }
        let _ = fs::remove_file(&item.bin_path);
        if run_failed {
            break;
        }
        rows.push(BenchRow {
            level: item.level,
            lto: item.lto,
            cpu: item.cpu.clone(),
            compile_ms: item.compile_ms,
            run_ms: total_run_ms / (runs as f64),
            binary_bytes: item.binary_bytes,
            stats: item.stats.clone(),
        });
    }

    if run_failed {
        for item in &compiled {
            let _ = fs::remove_file(&item.bin_path);
        }
        return ExitCode::FAILURE;
    }

    // Determine speedup baseline (prefer O0, else first level).
    let (baseline_ms, speedup_header) =
        if let Some(o0) = rows.iter().find(|r| r.level == OptLevel::O0) {
            (o0.run_ms, "Speedup vs O0".to_string())
        } else {
            let first = &rows[0];
            (
                first.run_ms,
                format!("Speedup vs {}", first.level.as_flag().trim_start_matches('-')),
            )
        };

    println!(
        "Benchmark: {} (target={}, runs={}, verified={})",
        path,
        target.triple(),
        runs,
        if verified_gate { "yes" } else { "no" }
    );

    let formatted: Vec<[String; 9]> = rows
        .iter()
        .map(|r| {
            let speedup = if r.run_ms > 0.0 && baseline_ms > 0.0 {
                format!("{:.2}x", baseline_ms / r.run_ms)
            } else {
                "1.00x".to_string()
            };
            let opt_ms = format!("{}/{}ms", r.stats.ast_opt_ms, r.stats.llvm_opt_ms);
            let ir_lines = format!("{} -> {}", r.stats.ir_lines_before, r.stats.ir_lines_after);
            [
                r.level.as_flag().to_string(),
                r.lto.as_str().to_string(),
                r.cpu.clone(),
                format!("{:.1}", r.compile_ms),
                opt_ms,
                format!("{:.2}", r.run_ms),
                speedup,
                format!("{:.1}", r.binary_bytes as f64 / 1024.0),
                ir_lines,
            ]
        })
        .collect();

    let headers: [&str; 9] = [
        "Level",
        "LTO",
        "CPU",
        "Compile(ms)",
        "Opt(ast/llvm)",
        "Run(ms)",
        &speedup_header,
        "Binary(KB)",
        "IR Lines",
    ];
    let right_align = [false, false, false, true, true, true, true, true, true];
    let mut widths: [usize; 9] = headers.map(|h| h.len());
    for row in &formatted {
        for (c, cell) in row.iter().enumerate() {
            if cell.len() > widths[c] {
                widths[c] = cell.len();
            }
        }
    }

    let make_border = |widths: &[usize; 9]| -> String {
        let mut s = String::from("+");
        for w in widths {
            s.push_str(&"-".repeat(*w + 2));
            s.push('+');
        }
        s
    };

    let border = make_border(&widths);
    println!("{border}");
    print!("|");
    for (c, h) in headers.iter().enumerate() {
        print!(" {:<width$} |", h, width = widths[c]);
    }
    println!();
    println!("{border}");
    for row in &formatted {
        print!("|");
        for (c, cell) in row.iter().enumerate() {
            if right_align[c] {
                print!(" {:>width$} |", cell, width = widths[c]);
            } else {
                print!(" {:<width$} |", cell, width = widths[c]);
            }
        }
        println!();
    }
    println!("{border}");

    if emit_opt_report {
        if let Some(best) = rows
            .iter()
            .max_by_key(|r| (r.level.llvm_numeric(), usize::from(r.level == OptLevel::Ofast)))
        {
            let mut rep_opts = CodegenOptions::for_target(best.level, target);
            rep_opts.runtime_contracts = runtime_contracts_override
                .unwrap_or(!(verified_gate && best.level.llvm_numeric() >= 2));
            rep_opts.cpu = cpu_override.clone();
            rep_opts.features = features.clone();
            rep_opts.emit_opt_report = true;
            println!();
            print!("{}", best.stats.format_report(&rep_opts.to_opt_config()));
        }
    }

    ExitCode::SUCCESS
}
