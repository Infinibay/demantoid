use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

fn parse_theorem_counts(stdout: &str) -> Option<(usize, usize)> {
    let idx = stdout.find("theorems=")?;
    let rest = &stdout[idx + "theorems=".len()..];
    let end = rest.find(',').unwrap_or(rest.len());
    let (proved, generated) = rest[..end].split_once('/')?;
    Some((proved.trim().parse().ok()?, generated.trim().parse().ok()?))
}

#[test]
fn checks_all_76_std_modules() {
    let root = repo_root();
    let dm = dm_bin();

    let mut std_files: Vec<_> = std::fs::read_dir(root.join("std"))
        .expect("std dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
        .collect();
    std_files.sort();
    assert_eq!(std_files.len(), 76, "expected 76 std/*.dm modules");

    for f in std_files {
        let out = Command::new(&dm)
            .current_dir(&root)
            .arg("check")
            .arg(&f)
            .output()
            .expect("run dm check");
        assert!(
            out.status.success(),
            "dm check {} failed:\n{}",
            f.display(),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn verifies_all_64_std_modules_in_lean4() {
    let root = repo_root();
    let dm = dm_bin();

    let verified_files = [
        "std/algo.dm",
        "std/ansi.dm",
        "std/archive.dm",
        "std/async.dm",
        "std/atomic.dm",
        "std/bigint.dm",
        "std/bits.dm",
        "std/buf.dm",
        "std/bytes.dm",
        "std/cbor.dm",
        "std/channel.dm",
        "std/checksum.dm",
        "std/cli.dm",
        "std/collections.dm",
        "std/complex.dm",
        "std/compress.dm",
        "std/crypto.dm",
        "std/decimal.dm",
        "std/diff.dm",
        "std/dns.dm",
        "std/encoding.dm",
        "std/endian.dm",
        "std/fmt.dm",
        "std/fs.dm",
        "std/html.dm",
        "std/http.dm",
        "std/linalg.dm",
        "std/log.dm",
        "std/map.dm",
        "std/math.dm",
        "std/mem.dm",
        "std/mmio.dm",
        "std/net.dm",
        "std/os.dm",
        "std/par.dm",
        "std/path.dm",
        "std/pool.dm",
        "std/prelude.dm",
        "std/process.dm",
        "std/rand.dm",
        "std/range.dm",
        "std/regex.dm",
        "std/region.dm",
        "std/ringbuf.dm",
        "std/sanitize.dm",
        "std/semver.dm",
        "std/shell.dm",
        "std/signal.dm",
        "std/simd.dm",
        "std/sqlite.dm",
        "std/sse.dm",
        "std/stats.dm",
        "std/string.dm",
        "std/sync.dm",
        "std/sys.dm",
        "std/term.dm",
        "std/thread.dm",
        "std/time.dm",
        "std/tls.dm",
        "std/unicode.dm",
        "std/url.dm",
        "std/uuid.dm",
        "std/ws.dm",
        "std/xml.dm",
    ];
    assert_eq!(verified_files.len(), 64);

    let total_proved: usize = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in verified_files.chunks(8) {
            let root = &root;
            let dm = &dm;
            handles.push(s.spawn(move || -> usize {
                let mut sum = 0usize;
                for vf in chunk {
                    let out = Command::new(dm)
                        .current_dir(root)
                        .args(["verify", vf])
                        .output()
                        .expect("run dm verify");
                    let stdout = String::from_utf8_lossy(&out.stdout);
                    let stderr = String::from_utf8_lossy(&out.stderr);
                    assert!(
                        out.status.success(),
                        "dm verify {vf} failed:\n{stdout}\n{stderr}"
                    );
                    assert!(
                        stdout.contains("lean_kernel=PASS"),
                        "expected Lean 4 pass for {vf}: {stdout}"
                    );
                    let (proved, generated) = parse_theorem_counts(&stdout)
                        .unwrap_or_else(|| panic!("could not parse theorems for {vf}: {stdout}"));
                    assert!(
                        proved > 0 && proved == generated,
                        "expected all theorems proved for {vf}, got {proved}/{generated}: {stdout}"
                    );
                    sum += proved;
                }
                sum
            }));
        }
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    });

    assert!(
        total_proved >= 392,
        "expected at least 392 proved Lean 4 theorems across 64 std modules, got {total_proved}"
    );
}

#[test]
fn compiles_and_executes_all_28_programs_natively() {
    let root = repo_root();
    let dm = dm_bin();

    let mut programs: Vec<_> = std::fs::read_dir(root.join("programs"))
        .expect("programs dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
        .collect();
    programs.sort();
    assert_eq!(programs.len(), 28, "expected 28 runnable .dm programs");

    for prog in programs {
        let mut cmd = Command::new(&dm);
        cmd.current_dir(&root).arg("run");
        if prog.file_name().and_then(|n| n.to_str()) == Some("16_c_ffi_library.dm") {
            cmd.args(["--c-src", "programs/c_lib_demo/counter_c.c"]);
        }
        let out = cmd.arg(&prog).output().expect("run dm run");
        assert!(
            out.status.success(),
            "dm run {} failed:\nstdout:\n{}\nstderr:\n{}",
            prog.display(),
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn verified_build_gate_blocks_false_contracts_and_allows_proved_ones() {
    let root = repo_root();
    let dm = dm_bin();

    // 1. Valid verified program passes `--verified` build
    let ok_bin = std::env::temp_dir().join(format!("dm_e2e_ok_{}", std::process::id()));
    let out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            "programs/02_verified_bank_and_math.dm",
            "--verified",
            "-o",
            ok_bin.to_str().unwrap(),
        ])
        .output()
        .expect("run dm build --verified");
    assert!(
        out.status.success(),
        "valid verified build failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(ok_bin.exists());
    let _ = std::fs::remove_file(&ok_bin);

    // 2. False contract is REJECTED by Lean 4 and NO binary is emitted
    let bad_src = std::env::temp_dir().join(format!("dm_e2e_bad_{}.dm", std::process::id()));
    let bad_bin = std::env::temp_dir().join(format!("dm_e2e_bad_bin_{}", std::process::id()));
    std::fs::write(
        &bad_src,
        r#"
module BadContract
verified total def wrong(x: Int64) -> res: Int64
  requires x > 0
  ensures  res > x
  x - 5
end
def main -> Int64 = wrong(10)
"#,
    )
    .unwrap();

    let out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            bad_src.to_str().unwrap(),
            "--verified",
            "-o",
            bad_bin.to_str().unwrap(),
        ])
        .output()
        .expect("run dm build --verified on bad contract");
    let _ = std::fs::remove_file(&bad_src);
    assert!(!out.status.success(), "false contract MUST fail --verified build");
    assert!(!bad_bin.exists(), "no binary may be emitted on failed verification");
}

#[test]
fn specs_lock_detects_contract_tampering() {
    let root = repo_root();
    let dm = dm_bin();

    let tmp_src = std::env::temp_dir().join(format!("dm_e2e_lock_{}.dm", std::process::id()));
    let tmp_lock = std::env::temp_dir().join(format!("dm_e2e_lock_{}.lock", std::process::id()));
    std::fs::write(
        &tmp_src,
        r#"
module LockDemo
verified total def double_pos(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res == x + x
  x + x
end
"#,
    )
    .unwrap();

    let lock_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "verify",
            tmp_src.to_str().unwrap(),
            "--lock-specs",
            tmp_lock.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(lock_out.status.success());

    // Tamper with contract (spec gaming: weaken ensures to `true`!)
    std::fs::write(
        &tmp_src,
        r#"
module LockDemo
verified total def double_pos(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  true
  x + x
end
"#,
    )
    .unwrap();

    let check_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "verify",
            tmp_src.to_str().unwrap(),
            "--check-lock",
            tmp_lock.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&tmp_src);
    let _ = std::fs::remove_file(&tmp_lock);
    assert!(
        !check_out.status.success(),
        "specs.lock MUST reject weakened contract"
    );
    assert!(
        String::from_utf8_lossy(&check_out.stderr).contains("specs.lock mismatch"),
        "expected mismatch error"
    );
}

#[test]
fn cross_compiles_no_alloc_programs_to_x86_arm64_and_arm32() {
    let root = repo_root();
    let dm = dm_bin();

    let no_alloc_programs = [
        ("p06", "programs/06_lowlevel_ringbuf_packet.dm"),
        ("p11", "programs/11_std_lowlevel_noalloc.dm"),
    ];

    for (tag, prog) in no_alloc_programs {
        for target in ["x86", "arm64", "arm32"] {
            let obj = std::env::temp_dir()
                .join(format!("dm_e2e_cross_{tag}_{target}_{}.o", std::process::id()));
            let out = Command::new(&dm)
                .current_dir(&root)
                .args([
                    "build",
                    prog,
                    "--target",
                    target,
                    "-o",
                    obj.to_str().unwrap(),
                ])
                .output()
                .expect("cross-compile");
            assert!(
                out.status.success(),
                "cross-compile of {prog} for {target} failed:\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(obj.exists() && std::fs::metadata(&obj).unwrap().len() > 0);
            let _ = std::fs::remove_file(&obj);
        }
    }
}

#[test]
fn cross_compiles_new_no_alloc_std_modules_to_arm64_and_x86() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    let no_alloc_modules = [
        ("mem", "std/mem.dm"),
        ("mmio", "std/mmio.dm"),
        ("simd", "std/simd.dm"),
        ("decimal", "std/decimal.dm"),
        ("complex", "std/complex.dm"),
    ];

    for (tag, module_path) in no_alloc_modules {
        for target in ["arm64", "x86"] {
            let obj = std::env::temp_dir()
                .join(format!("dm_e2e_noalloc_{tag}_{target}_{pid}.o"));
            let out = Command::new(&dm)
                .current_dir(&root)
                .args([
                    "build",
                    module_path,
                    "--target",
                    target,
                    "-o",
                    obj.to_str().unwrap(),
                ])
                .output()
                .expect("cross-compile no_alloc std module");
            assert!(
                out.status.success(),
                "cross-compile of {module_path} for {target} failed:\n{}",
                String::from_utf8_lossy(&out.stderr)
            );
            assert!(obj.exists() && std::fs::metadata(&obj).unwrap().len() > 0);
            let _ = std::fs::remove_file(&obj);
        }
    }
}

#[test]
fn dm_fmt_check_and_roundtrip_formats_messy_file() {
    let root = repo_root();
    let dm = dm_bin();

    // Existing v0.2 showcase programs pass `dm fmt --check`
    let clean_check = Command::new(&dm)
        .current_dir(&root)
        .args([
            "fmt",
            "--check",
            "programs/18_generics_option_result.dm",
            "programs/19_raii_and_task_scope.dm",
        ])
        .output()
        .expect("run dm fmt --check");
    assert!(
        clean_check.status.success(),
        "dm fmt --check failed on clean programs:\n{}",
        String::from_utf8_lossy(&clean_check.stdout)
    );

    // Messy file fails `--check`, formats cleanly, passes `--check` & `dm parse`
    let tmp = std::env::temp_dir().join(format!("dm_e2e_fmt_{}.dm", std::process::id()));
    std::fs::write(
        &tmp,
        "# header   \r\n  module MessyFmt   \r\n    struct Item\r\nval: Int64  \r\n    end\r\n  def label(n: Int64) -> String\r\nif n > 0\r\n      \"if end stays verbatim\"  \r\n    elsif n == 0\r\n  \"zero\"\r\n      else\r\n  \"neg\"\r\n    end\r\n  end\r\n\r\n",
    )
    .unwrap();

    let diff_out = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", "--check", tmp.to_str().unwrap()])
        .output()
        .expect("dm fmt --check messy");
    assert!(!diff_out.status.success(), "messy file must fail --check");

    let fmt_out = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", tmp.to_str().unwrap()])
        .output()
        .expect("dm fmt messy");
    assert!(fmt_out.status.success(), "dm fmt failed");

    let ok_out = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", "--check", tmp.to_str().unwrap()])
        .output()
        .expect("dm fmt --check formatted");
    assert!(ok_out.status.success(), "formatted file must pass --check");

    let parse_out = Command::new(&dm)
        .current_dir(&root)
        .args(["parse", tmp.to_str().unwrap()])
        .output()
        .expect("dm parse formatted");
    let formatted = std::fs::read_to_string(&tmp).unwrap();
    let _ = std::fs::remove_file(&tmp);

    assert!(parse_out.status.success(), "formatted file must parse cleanly");
    assert!(formatted.contains("\"if end stays verbatim\""));
    assert!(!formatted.contains('\r'));
    assert!(formatted.ends_with('\n') && !formatted.ends_with("\n\n"));
}

#[test]
fn dm_init_scaffolds_project_and_dm_test_runs_natively() {
    let root = repo_root();
    let dm = dm_bin();
    let dir = std::env::temp_dir().join(format!("dm_e2e_init_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    let init_out = Command::new(&dm)
        .current_dir(&root)
        .args(["init", dir.to_str().unwrap()])
        .output()
        .expect("run dm init");
    assert!(
        init_out.status.success(),
        "dm init failed:\n{}",
        String::from_utf8_lossy(&init_out.stderr)
    );
    assert!(dir.join("demantoid.toml").is_file());
    assert!(dir.join("src/main.dm").is_file());
    assert!(dir.join("tests/main_test.dm").is_file());
    assert!(dir.join("specs/.keep").is_file());

    let fmt_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "fmt",
            "--check",
            dir.join("src/main.dm").to_str().unwrap(),
            dir.join("tests/main_test.dm").to_str().unwrap(),
        ])
        .output()
        .expect("dm fmt --check scaffold");
    assert!(fmt_out.status.success(), "scaffolded files must pass dm fmt --check");

    let test_out = Command::new(&dm)
        .current_dir(&root)
        .args(["test", dir.to_str().unwrap()])
        .output()
        .expect("run dm test");
    let _ = std::fs::remove_dir_all(&dir);

    let stdout = String::from_utf8_lossy(&test_out.stdout);
    let stderr = String::from_utf8_lossy(&test_out.stderr);
    assert!(
        test_out.status.success(),
        "dm test failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("test result: ok. 1 passed; 0 failed"),
        "unexpected dm test output:\n{stdout}"
    );
}

#[test]
fn dm_lsp_stdio_jsonrpc_e2e() {
    let root = repo_root();
    let dm = dm_bin();

    fn frame(body: &str) -> String {
        format!("Content-Length: {}\r\n\r\n{}", body.len(), body)
    }

    let uri = "file:///tmp/e2e_lsp.dm";
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let initialized = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    let did_open_ok = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{uri}","languageId":"demantoid","version":1,"text":"module LspOk\nimport std.math\ndef main -> Int64\n  abs_i64(-3)\nend\n"}}}}}}"#
    );
    let did_change_err = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":2}},"contentChanges":[{{"text":"module LspBad\nstruct Bad\n  s: Str\nend\n"}}]}}}}"#
    );
    let shutdown = r#"{"jsonrpc":"2.0","id":2,"method":"shutdown","params":null}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit","params":null}"#;

    let mut child = Command::new(&dm)
        .current_dir(&root)
        .arg("lsp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn dm lsp");

    {
        let stdin = child.stdin.as_mut().expect("stdin");
        let payload = format!(
            "{}{}{}{}{}{}",
            frame(init),
            frame(initialized),
            frame(&did_open_ok),
            frame(&did_change_err),
            frame(shutdown),
            frame(exit)
        );
        stdin.write_all(payload.as_bytes()).expect("write lsp frames");
    }

    let output = child.wait_with_output().expect("wait dm lsp");
    assert!(
        output.status.success(),
        "dm lsp exited non-zero: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    // Parse framed responses from stdout
    let stdout = output.stdout;
    let mut frames = Vec::new();
    let mut pos = 0usize;
    while pos < stdout.len() {
        let hdr_rel = stdout[pos..]
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("missing CRLFCRLF header terminator");
        let hdr = std::str::from_utf8(&stdout[pos..pos + hdr_rel]).unwrap();
        let len: usize = hdr
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length:"))
            .expect("missing Content-Length")
            .trim()
            .parse()
            .unwrap();
        let body_start = pos + hdr_rel + 4;
        let body = std::str::from_utf8(&stdout[body_start..body_start + len]).unwrap();
        frames.push(body.to_string());
        pos = body_start + len;
    }

    assert_eq!(frames.len(), 4, "expected 4 JSON-RPC frames, got {frames:?}");
    assert!(frames[0].contains(r#""hoverProvider":true"#), "{}", frames[0]);
    assert!(frames[0].contains(r#""definitionProvider":true"#), "{}", frames[0]);
    assert!(
        frames[1].contains(r#""method":"textDocument/publishDiagnostics""#)
            && frames[1].contains(r#""diagnostics":[]"#),
        "{}",
        frames[1]
    );
    assert!(
        frames[2].contains(r#""method":"textDocument/publishDiagnostics""#)
            && frames[2].contains("MVS rule"),
        "{}",
        frames[2]
    );
    assert!(frames[3].contains(r#""id":2"#) && frames[3].contains(r#""result":null"#), "{}", frames[3]);
}

#[test]
fn optimizer_levels_o0_to_ofast_lto_and_opt_report_e2e() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    let prog = "programs/20_optimizer_simd_parallel_bench.dm";
    let unopt_ll = std::env::temp_dir().join(format!("dm_e2e_opt_unopt_{pid}.ll"));
    let opt_ll = std::env::temp_dir().join(format!("dm_e2e_opt_post_{pid}.ll"));
    let opt_bc = std::env::temp_dir().join(format!("dm_e2e_opt_post_{pid}.bc"));
    let bin_o3 = std::env::temp_dir().join(format!("dm_e2e_opt_o3_{pid}"));

    // 1. Build at -O3 --verified --opt-report with all IR/BC emits
    let build_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            prog,
            "-O3",
            "--verified",
            "--opt-report",
            "--emit-llvm-unopt",
            unopt_ll.to_str().unwrap(),
            "--emit-llvm",
            opt_ll.to_str().unwrap(),
            "--emit-bc",
            opt_bc.to_str().unwrap(),
            "-o",
            bin_o3.to_str().unwrap(),
        ])
        .output()
        .expect("dm build -O3 --verified --opt-report");
    let stdout = String::from_utf8_lossy(&build_out.stdout);
    let stderr = String::from_utf8_lossy(&build_out.stderr);
    assert!(
        build_out.status.success(),
        "dm build -O3 failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("VERIFIED"), "expected Lean 4 verification pass:\n{stdout}");
    assert!(stdout.contains("opt=-O3"), "expected -O3 summary:\n{stdout}");
    assert!(unopt_ll.is_file() && opt_ll.is_file() && opt_bc.is_file() && bin_o3.is_file());

    let unopt_ir = std::fs::read_to_string(&unopt_ll).unwrap();
    let post_ir = std::fs::read_to_string(&opt_ll).unwrap();
    // Pre-opt IR contains datalayout, hardware intrinsics, and dead fn eliminated by AST DFE
    assert!(unopt_ir.contains("target datalayout ="), "missing target datalayout");
    assert!(unopt_ir.contains("@llvm.ctpop.i64"), "missing popcount hardware intrinsic");
    assert!(
        !unopt_ir.contains("optbench_dead_helper_never_called"),
        "dead function should be eliminated by demantoid-opt DFE"
    );
    assert!(
        unopt_ir.contains("@dm_par_reduce_i64") || unopt_ir.contains("@dm_par_reduce_f64"),
        "expected auto-parallel reduction call in -O3 IR"
    );
    assert!(
        post_ir.contains("define ") && !post_ir.contains("optbench_dead_helper_never_called"),
        "post-opt IR should be valid and free of dead functions"
    );

    // Run the -O3 native binary
    let run_o3 = Command::new(&bin_o3).output().expect("run -O3 binary");
    assert!(
        run_o3.status.success(),
        "-O3 binary failed:\n{}",
        String::from_utf8_lossy(&run_o3.stderr)
    );
    let _ = std::fs::remove_file(&unopt_ll);
    let _ = std::fs::remove_file(&opt_ll);
    let _ = std::fs::remove_file(&opt_bc);
    let _ = std::fs::remove_file(&bin_o3);

    // 2. Verify all remaining opt levels execute cleanly via `dm run`
    for lvl in ["-O0", "-O1", "-O2", "-Os", "-Oz", "-Ofast"] {
        let out = Command::new(&dm)
            .current_dir(&root)
            .args(["run", lvl, "programs/02_verified_bank_and_math.dm"])
            .output()
            .expect("dm run opt level");
        assert!(
            out.status.success(),
            "dm run {lvl} failed:\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn cross_compiles_o3_optimized_asm_and_obj_across_all_6_architectures() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let prog = "programs/11_std_lowlevel_noalloc.dm";

    for target in ["x86_64", "x86", "arm64", "arm32", "riscv64", "wasm32"] {
        let asm = std::env::temp_dir().join(format!("dm_e2e_6arch_{target}_{pid}.s"));
        let out_asm = Command::new(&dm)
            .current_dir(&root)
            .args([
                "build",
                prog,
                "-O3",
                "--target",
                target,
                "--emit-asm",
                asm.to_str().unwrap(),
            ])
            .output()
            .expect("emit asm");
        assert!(
            out_asm.status.success(),
            "dm build -O3 --target {target} --emit-asm failed:\n{}",
            String::from_utf8_lossy(&out_asm.stderr)
        );
        let asm_text = std::fs::read_to_string(&asm).unwrap();
        assert!(!asm_text.trim().is_empty(), "empty asm for {target}");
        let _ = std::fs::remove_file(&asm);

        if target != "x86_64" {
            let obj = std::env::temp_dir().join(format!("dm_e2e_6arch_{target}_{pid}.o"));
            let out_obj = Command::new(&dm)
                .current_dir(&root)
                .args([
                    "build",
                    prog,
                    "-O3",
                    "--target",
                    target,
                    "-o",
                    obj.to_str().unwrap(),
                ])
                .output()
                .expect("emit obj");
            assert!(
                out_obj.status.success(),
                "dm build -O3 --target {target} obj failed:\n{}",
                String::from_utf8_lossy(&out_obj.stderr)
            );
            assert!(obj.exists() && std::fs::metadata(&obj).unwrap().len() > 0);
            let _ = std::fs::remove_file(&obj);
        }
    }
}

#[test]
fn dm_bench_compiles_and_benchmarks_multiple_levels_in_parallel() {
    let root = repo_root();
    let dm = dm_bin();

    let out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "bench",
            "programs/02_verified_bank_and_math.dm",
            "--levels",
            "O0,O2,O3",
        ])
        .output()
        .expect("run dm bench");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm bench failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("-O0") && stdout.contains("-O2") && stdout.contains("-O3"), "{stdout}");
    assert!(stdout.contains("Speedup"), "{stdout}");
}
