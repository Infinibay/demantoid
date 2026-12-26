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

fn collect_dm_files_recursive(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_dm_files_recursive(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "dm") {
                out.push(path);
            }
        }
    }
}

#[test]
fn checks_all_62_std_modules() {
    let root = repo_root();
    let dm = dm_bin();

    let mut std_files = Vec::new();
    collect_dm_files_recursive(&root.join("std"), &mut std_files);
    std_files.sort();
    assert_eq!(std_files.len(), 68, "expected 68 std/**/*.dm modules");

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
fn imports_all_62_std_modules_together_with_zero_collisions() {
    let root = repo_root();
    let dm = dm_bin();

    let mut std_files = Vec::new();
    collect_dm_files_recursive(&root.join("std"), &mut std_files);
    std_files.sort();
    assert_eq!(std_files.len(), 68);

    let mut src = String::from("module TotalImportE2e\n\n");
    for f in &std_files {
        let rel = f.strip_prefix(&root).unwrap().with_extension("");
        let import_path = rel
            .components()
            .filter_map(|c| c.as_os_str().to_str())
            .collect::<Vec<_>>()
            .join(".");
        src.push_str(&format!("import {import_path}\n"));
    }
    src.push_str("\ndef main -> Int64\n  puts \"ALL_62_STD_MODULES_OK\"\n  0\nend\n");

    let tmp = std::env::temp_dir().join(format!("dm_e2e_all62_{}.dm", std::process::id()));
    std::fs::write(&tmp, &src).unwrap();
    let out = Command::new(&dm)
        .current_dir(&root)
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .expect("run total import test");
    let _ = std::fs::remove_file(&tmp);
    assert!(
        out.status.success(),
        "total import of all 62 std modules failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "ALL_62_STD_MODULES_OK"
    );
}

#[test]
fn verifies_all_std_modules_natively() {
    let root = repo_root();
    let dm = dm_bin();

    let verified_files = [
        "std/col/algo.dm",
        "std/col/deque.dm",
        "std/col/map.dm",
        "std/col/range.dm",
        "std/core/bits.dm",
        "std/core/checksum.dm",
        "std/core/endian.dm",
        "std/core/mem.dm",
        "std/core/mmio.dm",
        "std/core/simd.dm",
        "std/crypto.dm",
        "std/crypto/encoding.dm",
        "std/crypto/rand.dm",
        "std/io.dm",
        "std/io/bytes.dm",
        "std/io/compress.dm",
        "std/io/fs.dm",
        "std/io/path.dm",
        "std/math.dm",
        "std/math/bigint.dm",
        "std/math/decimal.dm",
        "std/math/linalg.dm",
        "std/math/stats.dm",
        "std/net.dm",
        "std/net/http.dm",
        "std/net/tls.dm",
        "std/net/ws.dm",
        "std/os.dm",
        "std/os/cli.dm",
        "std/os/process.dm",
        "std/os/sys.dm",
        "std/os/term.dm",
        "std/os/time.dm",
        "std/prelude.dm",
        "std/sync/atomic.dm",
        "std/sync/channel.dm",
        "std/sync/mutex.dm",
        "std/sync/par.dm",
        "std/sync/reactor.dm",
        "std/sync/thread.dm",
        "std/text/fmt.dm",
        "std/text/regex.dm",
        "std/text/string.dm",
        "std/text/unicode.dm",
    ];
    assert_eq!(verified_files.len(), 44);

    let total_proved: usize = std::thread::scope(|s| {
        let mut handles = Vec::new();
        for chunk in verified_files.chunks(6) {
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
                        stdout.contains("verifier=PASS"),
                        "expected native verifier pass for {vf}: {stdout}"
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
        total_proved >= 319,
        "expected at least 319 non-trivial proved theorems across 44 std modules, got {total_proved}"
    );
}

#[test]
fn compiles_and_executes_all_29_programs_natively() {
    let root = repo_root();
    let dm = dm_bin();

    let mut programs: Vec<_> = std::fs::read_dir(root.join("programs"))
        .expect("programs dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
        .collect();
    programs.sort();
    assert_eq!(programs.len(), 32, "expected 32 runnable .dm programs");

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

    // 2. False contract is REJECTED by the native verifier and NO binary is emitted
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
        ("bits", "std/core/bits.dm"),
        ("endian", "std/core/endian.dm"),
        ("checksum", "std/core/checksum.dm"),
        ("mem", "std/core/mem.dm"),
        ("mmio", "std/core/mmio.dm"),
        ("simd", "std/core/simd.dm"),
        ("decimal", "std/math/decimal.dm"),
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
        r#"{{"jsonrpc":"2.0","method":"textDocument/didChange","params":{{"textDocument":{{"uri":"{uri}","version":2}},"contentChanges":[{{"text":"module LspBad\nstruct Bad\n  s: StrView\nend\n"}}]}}}}"#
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
    assert!(stdout.contains("VERIFIED"), "expected native verification pass:\n{stdout}");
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

#[test]
fn e2e_ruby_syntax_sugar_check_and_run() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let tmp = std::env::temp_dir().join(format!("dm_e2e_ruby_sugar_{pid}.dm"));

    let src = r#"module E2eRubySugar

import std.col.map

struct User
  id: Int64
  name: String
end

struct ServerCfg
  host: String
  port: Int64
  tls: Bool
end

struct LazyCache
  val: Option[Int64]
  computations: Int64
end

impl LazyCache
  def compute! -> Int64
    @computations += 1
    99
  end

  def get_or_init! -> Int64
    @val ??= self.compute!
    @val ?? 0
  end
end

def days_in_month(m: Int64) -> Int64
  case m
  when 4, 6, 9, 11 then 30
  when 2 then 28
  when 1..12 then 31
  when _ then 0
  end
end

def score_bucket(x: Int64) -> Int64
  match x
  when 0..9 then 1
  when 10..=19 then 2
  when 20...30 then 3
  when _ then 0
  end
end

def or_block_fallback(opt: Option[Int64]) -> Int64
  v = opt or do
    base = 40
    base + 2
  end
  v
end

def or_block_return(opt: Option[Int64]) -> Int64
  v = opt or do
    return -1
  end
  v * 3
end

def double_val(x: Int64) -> Int64 = x * 2
def add_seven(x: Int64) -> Int64 = x + 7

def main -> Int64
  # 1. Ternary & chained comparisons
  a = 12
  b = 5
  mn = a < b ? a : b
  assert mn == 5
  x = 6
  assert 0 <= x <= 8
  assert !(0 <= 9 <= 8)

  # 2. case/match with multi-patterns & range patterns
  assert days_in_month(4) == 30 && days_in_month(11) == 30
  assert days_in_month(2) == 28 && days_in_month(7) == 31 && days_in_month(99) == 0
  assert score_bucket(0) == 1 && score_bucket(9) == 1
  assert score_bucket(10) == 2 && score_bucket(19) == 2
  assert score_bucket(20) == 3 && score_bucket(29) == 3 && score_bucket(30) == 0

  # 3. `in` / `not in`
  assert 5 in 0..9
  assert 10 not in 0..9
  assert 6 in (4, 6, 9, 11)
  assert 7 not in (4, 6, 9, 11)
  arr = [10, 20, 30]
  assert 20 in arr && 99 not in arr
  assert "bar" in "foobar" && "baz" not in "foobar"

  # 4. `??=` lazy coalescing assignment
  slot: Option[Int64] = None
  slot ??= 15
  slot ??= 77
  assert (slot ?? 0) == 15
  cache = LazyCache.new(val: None, computations: 0)
  assert cache.get_or_init! == 99
  assert cache.get_or_init! == 99
  assert cache.computations == 1

  # 5. Postfix `if`/`unless` on general statements
  hits = 0
  hits += 10 if true
  hits += 100 if false
  hits += 5 unless false
  hits += 100 unless true
  assert hits == 15

  # 6. `or do ... end`
  assert or_block_fallback(Some(7)) == 7
  assert or_block_fallback(None) == 42
  assert or_block_return(Some(4)) == 12
  assert or_block_return(None) == -1

  # 7. Parallel swap (locals & array elements)
  p = 10
  q = 20
  p, q = q, p
  assert p == 20 && q == 10
  nums = [1, 2, 3, 4]
  nums[0], nums[3] = nums[3], nums[0]
  assert nums[0] == 4 && nums[3] == 1

  # 8. `cfg with { ... }` & named arg shorthand `User.new(id:, name:)`
  id = 42
  name = "Ada"
  u = User.new(id:, name:)
  assert u.id == 42 && u.name == "Ada"
  cfg = ServerCfg.new(host: "api.local", port: 8080, tls: false)
  https_cfg = cfg with { port: 443, tls: true }
  assert cfg.port == 8080 && !cfg.tls && cfg.host == "api.local"
  assert https_cfg.port == 443 && https_cfg.tls && https_cfg.host == "api.local"

  # 9. Pipeline `|>`
  piped = 5 |> double_val |> add_seven
  assert piped == 17

  # 10. Map literals `{ "a" => 1 }`
  m = { "a" => 1, "b" => 2 }
  assert m.size == 2 && "a" in m && "z" not in m
  assert (m["a"] ?? 0) == 1
  m["c"] = 3
  assert (m["c"] ?? 0) == 3

  # 11. `it` & `&:method`
  doubled = [1, 2, 3].map { it * 2 }
  assert doubled.size == 3_u64 && doubled[0] == 2 && doubled[2] == 6
  words = ["go", "rust", "demantoid"]
  lens = words.map(&:size)
  assert lens.size == 3_u64 && lens[0] == 2_u64 && lens[1] == 4_u64 && lens[2] == 9_u64

  puts "E2E_RUBY_SUGAR_OK"
  0
end
"#;
    std::fs::write(&tmp, src).unwrap();

    let check = Command::new(&dm)
        .current_dir(&root)
        .args(["check", tmp.to_str().unwrap()])
        .output()
        .expect("dm check ruby sugar");
    assert!(
        check.status.success(),
        "dm check ruby sugar failed:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );

    let run = Command::new(&dm)
        .current_dir(&root)
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .expect("dm run ruby sugar");
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "dm run ruby sugar failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(stdout.trim(), "E2E_RUBY_SUGAR_OK");
}

#[test]
fn e2e_typescript_syntax_sugar_check_and_run() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let tmp = std::env::temp_dir().join(format!("dm_e2e_ts_sugar_{pid}.dm"));

    let src = r##"module E2eTsSugar

struct NetCfg
  host: String
  port: Int64
  tls: Bool
end

def connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3) -> Int64
  host.size.to_int + port + retries
end

def narrow_early(opt: Option[Int64]) -> Int64
  return 0 if opt == nil
  opt * 10
end

def narrow_if(opt: Option[Int64]) -> Int64
  if opt != nil
    opt + 5
  else
    -1
  end
end

def narrow_string(opt: Option[String]) -> Int64
  return -1 if opt.none?
  opt.size.to_int
end

def main -> Int64
  # 1. Default parameter values (positional & named overrides)
  assert connect("local") == 5 + 8080 + 3
  assert connect("local", 443) == 5 + 443 + 3
  assert connect("local", retries: 9) == 5 + 8080 + 9
  assert connect("local", 9000, 1) == 5 + 9000 + 1

  # 2. Struct field destructuring (shorthand & renamed)
  cfg = NetCfg.new(host: "db.internal", port: 5432, tls: true)
  { host, port } = cfg
  assert host == "db.internal" && port == 5432
  { host: h, port: p, tls } = cfg
  assert h == "db.internal" && p == 5432 && tls

  # 3. Array spread `[...a, 99, ...b]`
  a = [1, 2]
  b = [3, 4]
  combined = [...a, 99, ...b]
  assert combined.size == 5_u64
  assert combined[0] == 1 && combined[2] == 99 && combined[4] == 4

  sa = ["x"]
  sb = ["z"]
  scombined = [...sa, "y", ...sb]
  assert scombined.size == 3_u64 && scombined[0] == "x" && scombined[1] == "y" && scombined[2] == "z"

  # 4. Raw strings (no escapes, no interpolation, hash-delimited quotes)
  x = 42
  r1 = r"a\nb#{x}"
  r2 = r#"say "hi""#
  assert r1.size == 8_u64
  assert r2.size == 8_u64
  assert x == 42

  # 5. Control-flow Option[T] narrowing
  assert narrow_early(None) == 0
  assert narrow_early(Some(7)) == 70
  assert narrow_if(None) == -1
  assert narrow_if(Some(12)) == 17
  assert narrow_string(None) == -1
  assert narrow_string(Some("hello")) == 5

  puts "E2E_TS_SUGAR_OK"
  0
end
"##;
    std::fs::write(&tmp, src).unwrap();

    let check = Command::new(&dm)
        .current_dir(&root)
        .args(["check", tmp.to_str().unwrap()])
        .output()
        .expect("dm check ts sugar");
    assert!(
        check.status.success(),
        "dm check ts sugar failed:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );

    let run = Command::new(&dm)
        .current_dir(&root)
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .expect("dm run ts sugar");
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "dm run ts sugar failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(stdout.trim(), "E2E_TS_SUGAR_OK");
}

#[test]
fn e2e_enumerable_lazy_iterators_for_in_and_extend_units() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let tmp = std::env::temp_dir().join(format!("dm_e2e_enum_units_{pid}.dm"));

    let src = r#"module E2eEnumUnits

import std.col.iter
import std.col.range
import std.col.deque
import std.col.map
import std.col.set
import std.col.array
import std.os.time
import std.core.mem

def main -> Int64
  # 1. RangeIter + Enumerable[Int64] + lazy adapters
  ri = iter.range_iter(1, 11)
  evens = ri.select { it % 2 == 0 }
  assert evens.size == 5_u64 && evens[0] == 2 && evens[4] == 10

  stepped = iter.range_iter(0, 20).step_by(3).to_a
  assert stepped.size == 7_u64 && stepped[0] == 0 && stepped[1] == 3 && stepped[6] == 18

  sliced = iter.drop_iter(iter.range_iter(10, 20), 2)
  taken = iter.take_iter(take sliced, 3).to_a
  assert taken.size == 3_u64 && taken[0] == 12 && taken[1] == 13 && taken[2] == 14

  zipped = iter.zip_iter(iter.range_iter(1, 4), iter.range_iter(10, 13))
  zsum = 0
  for (a, b) in zipped
    zsum += a * b
  end
  # 1*10 + 2*11 + 3*12 = 10 + 22 + 36 = 68
  assert zsum == 68

  enum_sum = 0
  for (idx, val) in iter.range_iter(100, 103).enumerate
    enum_sum += idx * 1000 + val
  end
  # (0 + 100) + (1000 + 101) + (2000 + 102) = 3303
  assert enum_sum == 3303

  # 2. IntRange + Enumerable[Int64] + for-in
  ir = IntRange.inclusive(1, 5)
  assert ir.reduce(0) { |acc, x| acc + x } == 15
  ir_sum = 0
  for n in ir
    ir_sum += n
  end
  assert ir_sum == 15

  # 3. ArrayIter[T] + Enumerable[T]
  ai = iter.array_iter([2, 4, 6, 8])
  assert ai.any? { it == 6 } && ai.all? { it % 2 == 0 }
  ai2 = iter.array_iter([1, 2, 3])
  sq = ai2.map { it * it }
  assert sq.size == 3_u64 && sq[2] == 9

  # 4. Deque[T] + Enumerable[T] + for-in
  dq = Deque[Int64].new
  dq.push_back!(20)
  dq.push_front!(10)
  dq.push_back!(30)
  dq_sum = 0
  for x in dq
    dq_sum += x
  end
  assert dq_sum == 60
  assert dq.reduce(0) { |acc, x| acc + x } == 60

  # 5. Map[K, V] + `for (k, v) in map` + `group_by`
  m = { "x" => 10, "y" => 20, "z" => 30 }
  m_sum = 0
  m_count = 0
  for (k, v) in m
    assert k.size == 1_u64
    m_sum += v
    m_count += 1
  end
  assert m_count == 3 && m_sum == 60

  grouped = map.group_by([1, 2, 3, 4, 5, 6]) { it % 2 }
  g0 = grouped.get(0) or return 1
  assert g0.size == 3_u64
  g1 = grouped.get(1) or return 1
  assert g1.size == 3_u64

  # 6. Set[T] + Enumerable[T] + for-in
  s = Set[Int64].new
  s.add!(5)
  s.add!(10)
  s.add!(15)
  s_sum = 0
  for v in s
    s_sum += v
  end
  assert s_sum == 30 && s.count == 3

  # 7. array.chunks / array.windows / array.flatten
  ch = array.chunks([1, 2, 3, 4, 5], 2)
  assert ch.size == 3_u64 && ch[0].size == 2_u64 && ch[2].size == 1_u64 && ch[2][0] == 5

  wins = array.windows([10, 20, 30, 40], 3)
  assert wins.size == 2_u64 && wins[0][0] == 10 && wins[0][2] == 30 && wins[1][0] == 20 && wins[1][2] == 40

  flat = array.flatten(ch)
  assert flat.size == 5_u64 && flat[0] == 1 && flat[4] == 5

  # 8. `extend` unit helpers (std.os.time & std.core.mem)
  d_ms = 500.ms
  d_sec = 5.seconds
  assert d_ms.as_ms == 500
  assert d_sec.as_ms == 5000
  assert 2.minutes.as_secs == 120
  assert 64.kb == 65536
  assert 16.mb == 16777216
  assert 2_u64.kb == 2048_u64

  puts "E2E_ENUM_UNITS_OK"
  0
end
"#;
    std::fs::write(&tmp, src).unwrap();

    let check = Command::new(&dm)
        .current_dir(&root)
        .args(["check", tmp.to_str().unwrap()])
        .output()
        .expect("dm check enumerable & units");
    assert!(
        check.status.success(),
        "dm check enumerable & units failed:\n{}",
        String::from_utf8_lossy(&check.stderr)
    );

    let run = Command::new(&dm)
        .current_dir(&root)
        .args(["run", tmp.to_str().unwrap()])
        .output()
        .expect("dm run enumerable & units");
    let _ = std::fs::remove_file(&tmp);
    let stdout = String::from_utf8_lossy(&run.stdout);
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "dm run enumerable & units failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert_eq!(stdout.trim(), "E2E_ENUM_UNITS_OK");
}

#[test]
fn e2e_native_pure_rust_verifier_sugar_bitwise_call_requires_and_counterexamples() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let ok_file = std::env::temp_dir().join(format!("dm_e2e_verify_ok_{pid}.dm"));
    let cert_dir = std::env::temp_dir().join(format!("dm_e2e_verify_certs_{pid}"));
    let ok_bin = std::env::temp_dir().join(format!("dm_e2e_verify_bin_{pid}"));
    let _ = std::fs::remove_dir_all(&cert_dir);

    let ok_src = r#"module E2eNativeVerify

struct Pair
  a: Int64
  b: Int64
end

struct PortCfg
  port: Int64
  retries: Int64
  tls: Bool
end

verified total def days_in_month(m: Int64 where 1 <= m <= 12) -> res: Int64 where 28 <= res <= 31
  ensures (m in (4, 6, 9, 11) ==> res == 30)
  ensures (m == 2 ==> res == 28)

  case m
  when 4, 6, 9, 11 then 30
  when 2 then 28
  when _ then 31
  end
end

verified total def bucket_range(x: Int64) -> res: Int64
  ensures 0 <= res <= 2
  ensures (x in 0..9 ==> res == 1)
  ensures (x in 10..=19 ==> res == 2)

  match x
  when 0..9 then 1
  when 10..=19 then 2
  when _ then 0
  end
end

verified total def clamp_elsif(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  lo <= res <= hi

  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end

verified total def min_ternary(a: Int64, b: Int64) -> res: Int64
  ensures res <= a && res <= b
  ensures res == a || res == b

  a < b ? a : b
end

verified total def enable_tls(cfg: PortCfg) -> res: PortCfg
  ensures res.port == 443 && res.retries == cfg.retries && res.tls == true

  cfg with { port: 443, tls: true }
end

verified total def sum_pair(pair: Pair) -> res: Int64
  ensures res == pair.a + pair.b

  { a, b } = pair
  a + b
end

verified total def low_byte(x: Int64) -> res: Int64
  ensures 0 <= res <= 255

  x & 255
end

verified total def div8_shr(x: UInt64) -> res: UInt64
  ensures res == x / 8 && res * 8 <= x

  x >> 3
end

verified total def safe_ratio(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 if b == 0
  a / b
end

verified total def checked_half(x: Int64) -> res: Int64
  requires 0 <= x <= 1000
  ensures  0 <= res <= 500 && res * 2 <= x

  x / 2
end

verified total def double_then_half(n: Int64) -> res: Int64
  requires 0 <= n <= 500
  ensures  0 <= res <= 500

  checked_half(n * 2)
end

def main -> Int64
  assert days_in_month(4) == 30
  assert bucket_range(5) == 1 && bucket_range(15) == 2
  assert clamp_elsif(99, 0, 10) == 10
  assert min_ternary(7, 3) == 3
  c = enable_tls(PortCfg.new(port: 80, retries: 3, tls: false))
  assert c.port == 443 && c.retries == 3 && c.tls
  assert sum_pair(Pair.new(a: 11, b: 31)) == 42
  assert low_byte(0x1234) == 0x34
  assert div8_shr(64_u64) == 8_u64
  assert safe_ratio(20, 0) == 0 && safe_ratio(20, 4) == 5
  assert double_then_half(25) == 25
  puts "E2E_NATIVE_VERIFY_OK"
  0
end
"#;
    std::fs::write(&ok_file, ok_src).unwrap();

    // 1. `dm verify --emit-cert` succeeds natively with verifier=PASS and writes `.vir.txt`
    let verify_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "verify",
            ok_file.to_str().unwrap(),
            "--emit-cert",
            cert_dir.to_str().unwrap(),
        ])
        .output()
        .expect("dm verify ok");
    let v_stdout = String::from_utf8_lossy(&verify_out.stdout);
    let v_stderr = String::from_utf8_lossy(&verify_out.stderr);
    assert!(
        verify_out.status.success(),
        "dm verify failed:\nstdout:\n{v_stdout}\nstderr:\n{v_stderr}"
    );
    assert!(
        v_stdout.contains("verifier=PASS"),
        "expected verifier=PASS:\n{v_stdout}"
    );
    let cert_file = cert_dir.join("E2eNativeVerify.vir.txt");
    assert!(cert_file.is_file(), "expected verification certificate at {}", cert_file.display());
    let cert_text = std::fs::read_to_string(&cert_file).unwrap();
    assert!(cert_text.contains("[PROVED]"), "certificate missing [PROVED]:\n{cert_text}");
    let _ = std::fs::remove_dir_all(&cert_dir);

    // 2. `dm build --verified` builds & runs cleanly
    let build_out = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            ok_file.to_str().unwrap(),
            "--verified",
            "-o",
            ok_bin.to_str().unwrap(),
        ])
        .output()
        .expect("dm build --verified ok");
    let b_stdout = String::from_utf8_lossy(&build_out.stdout);
    let b_stderr = String::from_utf8_lossy(&build_out.stderr);
    assert!(
        build_out.status.success(),
        "dm build --verified failed:\nstdout:\n{b_stdout}\nstderr:\n{b_stderr}"
    );
    assert!(b_stdout.contains("VERIFIED"), "{b_stdout}");
    let run_bin = Command::new(&ok_bin).output().expect("run verified binary");
    assert!(run_bin.status.success());
    assert_eq!(String::from_utf8_lossy(&run_bin.stdout).trim(), "E2E_NATIVE_VERIFY_OK");
    let _ = std::fs::remove_file(&ok_file);
    let _ = std::fs::remove_file(&ok_bin);

    // 3. False postcondition + violated call-site `requires` are REJECTED with counterexamples & no binary
    let bad_file = std::env::temp_dir().join(format!("dm_e2e_verify_bad_{pid}.dm"));
    let bad_bin = std::env::temp_dir().join(format!("dm_e2e_verify_bad_bin_{pid}"));
    let bad_src = r#"module E2eNativeVerifyBad

verified total def checked_half(x: Int64) -> res: Int64
  requires 0 <= x <= 1000
  ensures  0 <= res <= 500

  x / 2
end

verified total def bad_caller(n: Int64) -> res: Int64
  requires 0 <= n <= 600
  ensures  res >= 0

  checked_half(n * 2)
end

verified total def bad_mask(x: Int64) -> res: Int64
  ensures res <= 254

  x & 255
end

def main -> Int64 = bad_caller(10)
"#;
    std::fs::write(&bad_file, bad_src).unwrap();

    let bad_verify = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", bad_file.to_str().unwrap()])
        .output()
        .expect("dm verify bad");
    let bad_v_err = String::from_utf8_lossy(&bad_verify.stderr);
    assert!(!bad_verify.status.success(), "false contracts MUST fail dm verify");
    assert!(
        bad_v_err.contains("error[V00") && bad_v_err.contains("counterexample:"),
        "expected native verifier diagnostic with counterexample:\n{bad_v_err}"
    );
    assert!(
        bad_v_err.contains("call precondition") && bad_v_err.contains("bad_mask"),
        "expected both call-site requires and bad_mask failures:\n{bad_v_err}"
    );

    let bad_build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            bad_file.to_str().unwrap(),
            "--verified",
            "-o",
            bad_bin.to_str().unwrap(),
        ])
        .output()
        .expect("dm build --verified bad");
    let _ = std::fs::remove_file(&bad_file);
    assert!(!bad_build.status.success(), "false contracts MUST fail dm build --verified");
    assert!(!bad_bin.exists(), "no binary may be emitted on verification failure");
}

#[test]
fn regression_runtime_utf8_char_ops_proc_sigpipe_and_condvar() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    let src_file = std::env::temp_dir().join(format!("dm_e2e_rt_reg_{pid}.dm"));
    let src = r#"module RuntimeRegressionTest

import std.prelude
import std.os.process
import std.os.sys
import std.sync.mutex
import std.crypto
import std.text.string

extern_spec("dm_rt")
  def rt_region_new(cap: Size) -> RawPtr as "dm_region_new"
  def rt_region_alloc(r: RawPtr, sz: Size, align: Size) -> RawPtr as "dm_region_alloc"
  def rt_region_free(r: RawPtr) as "dm_region_free"
  def rt_errno_to_kind(err: Int32) -> Int32 as "dm_os_errno_to_kind"
  def rt_parse_f64(s: StrView) -> Float64 as "dm_rt_str_parse_f64"
end

def main -> Int64
  # 1. Non-ASCII Char search must not truncate to low byte ('Ł' U+0141 != 'A' 0x41)
  assert "ABC".index_of('Ł') == -1
  assert "ABC".rindex_of('Ł') == -1
  assert "café!".index_of('é') == 3
  assert "café!é".rindex_of('é') == 6
  assert "a😀b😀c".index_of('😀') == 1
  assert "a😀b😀c".rindex_of('😀') == 6

  # 2. dm_rt_str_parse_f64 must not silently truncate floats longer than 127 bytes
  long_f = "0." + string.repeat("0", 140) + "5e141"
  parsed_f = trusted(reason: "calling runtime f64 parser on valid StrView") do
    dm_rt.rt_parse_f64(long_f.as_str)
  end
  assert parsed_f > 4.9 && parsed_f < 5.1

  # 3. dm_proc_run piping large stdin to a child that exits immediately must not die to SIGPIPE
  big_stdin = string.repeat("abcdefghij", 30000) # 300 KB > OS pipe buffer
  cmd = Command.new("true")
  cmd.stdin_str!(big_stdin.as_str)
  res = cmd.output!
  assert res.ok?
  res_v = res or return 1
  assert res_v.exit_code == 0_i32

  # 4. Condvar wait_timeout_ms! returns false on timeout
  mtx = Mutex.new
  cv = Condvar.new
  mtx.lock!
  notified = cv.wait_timeout_ms!(mtx, 5)
  mtx.unlock!
  assert !notified

  # 5. INT32_MIN error handling must not trigger signed overflow UB
  min_i32: Int32 = -2147483648_i32
  kind = trusted(reason: "pure errno mapping for INT32_MIN") do
    dm_rt.rt_errno_to_kind(min_i32)
  end
  assert kind == 0
  err_msg = sys.strerror(min_i32)
  assert !err_msg.empty?

  # 6. Region non-power-of-two alignment must not corrupt or overlap allocations
  trusted(reason: "testing dm_region_alloc non-power-of-two alignment rounding") do
    r = dm_rt.rt_region_new(4096_u64)
    p1 = dm_rt.rt_region_alloc(r, 10_u64, 24_u64)
    p2 = dm_rt.rt_region_alloc(r, 10_u64, 24_u64)
    assert !Ffi.null?(p1) && !Ffi.null?(p2)
    dm_rt.rt_region_free(r)
  end

  # 7. crypto.zeroize! scrubs allocated capacity even after clear!
  secret = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 16
    secret.push!(0xAA_u8)
    i += 1
  end
  secret.clear!
  crypto.zeroize!(mut secret)

  puts "RUNTIME_REGRESSIONS_OK"
  0
end
"#;
    std::fs::write(&src_file, src).unwrap();
    let out = Command::new(&dm)
        .current_dir(&root)
        .args(["run", src_file.to_str().unwrap()])
        .output()
        .expect("run runtime regression test");
    let _ = std::fs::remove_file(&src_file);
    assert!(
        out.status.success(),
        "runtime regression test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "RUNTIME_REGRESSIONS_OK"
    );
}

#[test]
fn regression_rust_runtime_c_abi_direct_unit_checks() {
    let root = repo_root();
    let pid = std::process::id();
    let rt_lib = demantoid_codegen_llvm::resolve_rust_runtime_lib(Some(&root))
        .expect("locate or build demantoid-rt staticlib");
    let harness_c = std::env::temp_dir().join(format!("dm_rt_unit_{pid}.c"));
    let harness_bin = std::env::temp_dir().join(format!("dm_rt_unit_{pid}"));

    let c_src = r#"
#include <assert.h>
#include <limits.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef struct { uint8_t raw[sizeof(void *) * 3]; } DmString;
typedef struct { const char *ptr; size_t len; } DmStr;
typedef struct { uint8_t *data; size_t len; size_t cap; size_t elem_size; } DmArray;
typedef struct DmRegion DmRegion;

void dm_rt_string_new(DmString *out);
void dm_rt_string_push_char(DmString *s, int32_t ch);
DmStr dm_string_as_str(const DmString *s);
void dm_string_drop(DmString *s);
int64_t dm_str_index_of_char(DmStr s, int32_t ch);
int64_t dm_rt_str_rindex_of_char(const DmStr *s, int32_t ch);
DmRegion *dm_region_new(size_t initial_cap);
void *dm_region_alloc(DmRegion *r, size_t size, size_t align);
void dm_region_free(DmRegion *r);
DmArray dm_array_with_capacity(size_t elem_size, size_t cap);
void dm_array_push(DmArray *a, const void *elem);
void dm_array_clear(DmArray *a);
void dm_array_u8_zeroize(DmArray *a);
void dm_array_free(DmArray *a);
bool dm_crypto_ct_eq(const DmStr *a, const DmStr *b);
void dm_sys_strerror(DmString *out, int32_t err);
int32_t dm_os_errno_to_kind(int32_t err);
void *dm_sync_mutex_new(void);
void dm_sync_mutex_lock(void *p);
void dm_sync_mutex_unlock(void *p);
void dm_sync_mutex_free(void *p);
void *dm_sync_cond_new(void);
bool dm_sync_cond_wait_timeout_ms(void *cv, void *mu, int64_t timeout_ms);
void dm_sync_cond_free(void *p);

int main(void) {
    /* 1. dm_rt_string_push_char UTF-8 encoding + invalid surrogate replacement */
    DmString s;
    dm_rt_string_new(&s);
    dm_rt_string_push_char(&s, 'A');
    dm_rt_string_push_char(&s, 0x00E9);   /* é (2 bytes) */
    dm_rt_string_push_char(&s, 0x2014);   /* — (3 bytes) */
    dm_rt_string_push_char(&s, 0x1F600);  /* 😀 (4 bytes) */
    dm_rt_string_push_char(&s, 0xD800);   /* invalid surrogate -> U+FFFD */
    DmStr v = dm_string_as_str(&s);
    const char expected[] = "A\xC3\xA9\xE2\x80\x94\xF0\x9F\x98\x80\xEF\xBF\xBD";
    assert(v.len == sizeof(expected) - 1);
    assert(memcmp(v.ptr, expected, v.len) == 0);
    assert(dm_str_index_of_char(v, 0x0141) == -1);
    assert(dm_str_index_of_char(v, 0x00E9) == 1);
    assert(dm_rt_str_rindex_of_char(&v, 0x1F600) == 6);
    dm_string_drop(&s);

    /* 2. dm_region_alloc non-power-of-2 align rounds up to 32 and never overlaps */
    DmRegion *r = dm_region_new(4096);
    void *p1 = dm_region_alloc(r, 10, 24);
    void *p2 = dm_region_alloc(r, 10, 24);
    assert(((uintptr_t)p1 % 32u) == 0u);
    assert(((uintptr_t)p2 % 32u) == 0u);
    assert((uintptr_t)p2 >= (uintptr_t)p1 + 10u);
    dm_region_free(r);

    /* 3. dm_array_u8_zeroize scrubs backing capacity even after clear */
    DmArray secret = dm_array_with_capacity(1, 32);
    for (int i = 0; i < 16; i++) {
        uint8_t b = 0xAB;
        dm_array_push(&secret, &b);
    }
    dm_array_clear(&secret);
    assert(secret.len == 0);
    dm_array_u8_zeroize(&secret);
    for (int i = 0; i < 16; i++) {
        assert(secret.data[i] == 0);
    }
    dm_array_free(&secret);

    /* 4. dm_crypto_ct_eq NULL safety */
    DmStr null_nonempty = { NULL, 4 };
    DmStr ok_str = { "abcd", 4 };
    assert(!dm_crypto_ct_eq(&null_nonempty, &ok_str));
    DmStr empty_null = { NULL, 0 };
    assert(dm_crypto_ct_eq(&empty_null, &empty_null));

    /* 5. INT32_MIN error handling */
    assert(dm_os_errno_to_kind(INT32_MIN) == 0);
    DmString emsg;
    dm_sys_strerror(&emsg, INT32_MIN);
    assert(dm_string_as_str(&emsg).len > 0);
    dm_string_drop(&emsg);

    /* 6. Condvar timeout returns false on timeout */
    void *mu = dm_sync_mutex_new();
    void *cv = dm_sync_cond_new();
    dm_sync_mutex_lock(mu);
    bool woken = dm_sync_cond_wait_timeout_ms(cv, mu, 5);
    dm_sync_mutex_unlock(mu);
    assert(!woken);
    dm_sync_cond_free(cv);
    dm_sync_mutex_free(mu);

    puts("C_RT_UNIT_OK");
    return 0;
}
"#;
    std::fs::write(&harness_c, c_src).unwrap();
    let cc = Command::new("clang")
        .args([
            "-std=c11",
            "-Wall",
            "-Wextra",
            "-Werror",
            harness_c.to_str().unwrap(),
            rt_lib.to_str().unwrap(),
            "-lpthread",
            "-ldl",
            "-lm",
            "-o",
            harness_bin.to_str().unwrap(),
        ])
        .output()
        .expect("compile C runtime unit harness");
    let _ = std::fs::remove_file(&harness_c);
    assert!(
        cc.status.success(),
        "C runtime harness compile failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );
    let run = Command::new(&harness_bin)
        .output()
        .expect("run C runtime unit harness");
    let _ = std::fs::remove_file(&harness_bin);
    assert!(
        run.status.success(),
        "C runtime harness failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "C_RT_UNIT_OK");
}

#[test]
fn regression_stdlib_ws_path_base32_sqlite_compress() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    let src_file = std::env::temp_dir().join(format!("dm_e2e_std_reg_{pid}.dm"));
    let src = r#"module StdlibRegressionTest

import std.prelude
import std.net.ws
import std.io.path
import std.crypto.encoding
import std.data.sqlite
import std.io.compress

def main -> Int64
  # 1. WebSocket decode_frame must not overflow `pos + plen` when 64-bit plen == Int64::MAX
  bad_ws = Array[UInt8].new
  bad_ws.push!(0x82_u8) # FIN | BINARY
  bad_ws.push!(0x7F_u8) # 64-bit extended length, unmasked
  bad_ws.push!(0x7F_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  bad_ws.push!(0xFF_u8)
  ws_res = ws.decode_frame(bad_ws, 0)
  assert ws_res.err?

  # 2. path.is_within_root? with "." root must accept safe relative paths and reject escapes
  assert path.is_within_root?(".", "foo/bar")
  assert path.is_within_root?(".", "./a/b/../c")
  assert !path.is_within_root?(".", "../outside")
  assert !path.is_within_root?(".", "/etc/passwd")

  # 3. base32_decode must validate RFC 4648 padding
  assert encoding.base32_decode("=").err?
  assert encoding.base32_decode("======").err?
  assert encoding.base32_decode("MZXW6=").err?
  assert encoding.base32_decode("MZXW6=======").err?
  b32_ok = encoding.base32_decode("MZXW6===")
  assert b32_ok.ok?
  b32_v = b32_ok or return 1
  assert b32_v.size == 3_u64

  # 4. sqlite placeholder_count mixed ?1, ? and empty prepare error
  assert sqlite.placeholder_count("SELECT ?1, ?") == 2
  assert sqlite.placeholder_count("SELECT ?3, ?") == 4
  db = SqliteDb.open_memory or return 1
  assert db.prepare("").err?
  assert db.prepare("   -- just a comment").err?
  _ = db.exec!("CREATE TABLE t (s TEXT, b BLOB)")
  q = SqlQuery.of("INSERT INTO t VALUES (?1, ?)")
  q.bind_text!("hello")
  blob_in = Array[UInt8].new
  blob_in.push!(1_u8)
  blob_in.push!(0_u8)
  blob_in.push!(2_u8)
  q.bind_blob_array!(blob_in)
  assert db.exec_query!(q).ok?
  rows = db.query_sql!("SELECT s, b FROM t") or return 1
  assert rows.size == 1_u64
  assert (rows[0].get_text(0) ?? "") == "hello"
  b_out = rows[0].get_blob(1) or return 1
  assert b_out.size == 3_u64
  db.close!

  # 5. compress lz4_decompress overflow check with large max_out
  bad_lz4 = Array[UInt8].new
  bad_lz4.push!(0xF0_u8) # lit_len=15, match=0
  bad_lz4.push!(0x10_u8) # extra=16 -> total lit_len=31, but 0 literal bytes follow
  assert compress.lz4_decompress(bad_lz4, 9223372036854775807).err?

  puts "STDLIB_REGRESSIONS_OK"
  0
end
"#;
    std::fs::write(&src_file, src).unwrap();
    let out = Command::new(&dm)
        .current_dir(&root)
        .args(["run", src_file.to_str().unwrap()])
        .output()
        .expect("run stdlib regression test");
    let _ = std::fs::remove_file(&src_file);
    assert!(
        out.status.success(),
        "stdlib regression test failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "STDLIB_REGRESSIONS_OK"
    );
}

#[test]
fn regression_cli_flag_validation_audit_verify_init() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    // 1. `dm audit --bogus` must fail instead of silently ignoring unknown flags
    let audit_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["audit", "--bogus", "programs/02_verified_bank_and_math.dm"])
        .output()
        .expect("dm audit --bogus");
    assert!(!audit_bad.status.success());
    assert!(
        String::from_utf8_lossy(&audit_bad.stderr).contains("unknown option"),
        "{}",
        String::from_utf8_lossy(&audit_bad.stderr)
    );

    // 2. `dm verify <file> --lock-specs` without value must report missing value (not unknown option)
    let verify_missing = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", "programs/02_verified_bank_and_math.dm", "--lock-specs"])
        .output()
        .expect("dm verify --lock-specs missing");
    assert!(!verify_missing.status.success());
    assert!(
        String::from_utf8_lossy(&verify_missing.stderr).contains("requires a value"),
        "{}",
        String::from_utf8_lossy(&verify_missing.stderr)
    );

    // 3. `dm verify <file> --lock-specs=<path>` must work with `=` form
    let lock_path = std::env::temp_dir().join(format!("dm_e2e_eq_lock_{pid}.lock"));
    let verify_eq = Command::new(&dm)
        .current_dir(&root)
        .args([
            "verify",
            "programs/02_verified_bank_and_math.dm",
            &format!("--lock-specs={}", lock_path.display()),
        ])
        .output()
        .expect("dm verify --lock-specs=...");
    assert!(
        verify_eq.status.success(),
        "{}",
        String::from_utf8_lossy(&verify_eq.stderr)
    );
    assert!(lock_path.exists());
    let _ = std::fs::remove_file(&lock_path);

    // 4. `dm init --badflag` must fail and not create a directory named `--badflag`
    let tmp_cwd = std::env::temp_dir().join(format!("dm_e2e_init_guard_{pid}"));
    let _ = std::fs::create_dir_all(&tmp_cwd);
    let init_bad = Command::new(&dm)
        .current_dir(&tmp_cwd)
        .args(["init", "--badflag"])
        .output()
        .expect("dm init --badflag");
    assert!(!init_bad.status.success());
    assert!(!tmp_cwd.join("--badflag").exists());
    let _ = std::fs::remove_dir_all(&tmp_cwd);
}

#[test]
fn verified_o3_build_opt_report_and_bench_e2e() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();

    let src_file = std::env::temp_dir().join(format!("dm_e2e_vopt_{pid}.dm"));
    let bin_o0 = std::env::temp_dir().join(format!("dm_e2e_vopt_o0_{pid}"));
    let bin_o3 = std::env::temp_dir().join(format!("dm_e2e_vopt_o3_{pid}"));
    let bin_rt = std::env::temp_dir().join(format!("dm_e2e_vopt_rt_{pid}"));
    let ll_o3 = std::env::temp_dir().join(format!("dm_e2e_vopt_o3_{pid}.ll"));
    let ll_rt = std::env::temp_dir().join(format!("dm_e2e_vopt_rt_{pid}.ll"));

    let src = r##"module VerifiedOptE2E
  no_alloc

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000
type NonZeroI64  = Int64  where self != 0

struct Gauge
  val: Int64
  cap: Int64
  invariant @val >= 0 && @val <= @cap
end

impl Gauge
  verified total def value -> res: Int64
    ensures res >= 0
    if @val < 0
      return 987_654
    end
    @val
  end
end

verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures res == a / b
  a / b
end

verified total def compute_scaled(bps: BasisPoints) -> res: UInt64
  ensures res >= 1_u64 && res <= 10_001_u64
  if bps > 10_000_u64
    return 876_543_u64
  end
  bps + 1_u64
end

verified total def verified_loop_sum(n: Int64 where 0 <= n <= 10000) -> res: Int64
  ensures res >= 0
  acc = 0
  i = 0
  while i < n
    invariant i >= 0 && i <= n && acc >= 0
    decreases n - i
    acc += i
    i += 1
  end
  acc
end

def main -> Int64
  g = Gauge.new(val: 42, cap: 100)
  gv = g.value
  dv = safe_div(84, 2)
  sc = compute_scaled(500_u64)
  ls = verified_loop_sum(200)
  puts gv
  puts dv
  puts sc
  puts ls
  0
end
"##;
    std::fs::write(&src_file, src).unwrap();

    // 1. Build at -O3 --verified --opt-report --emit-llvm
    let b_o3 = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            src_file.to_str().unwrap(),
            "--verified",
            "-O3",
            "--opt-report",
            "--emit-llvm",
            ll_o3.to_str().unwrap(),
            "-o",
            bin_o3.to_str().unwrap(),
        ])
        .output()
        .expect("dm build --verified -O3");
    let o3_stdout = String::from_utf8_lossy(&b_o3.stdout);
    let o3_stderr = String::from_utf8_lossy(&b_o3.stderr);
    assert!(
        b_o3.status.success(),
        "dm build --verified -O3 failed:\nstdout:\n{o3_stdout}\nstderr:\n{o3_stderr}"
    );
    assert!(o3_stdout.contains("VERIFIED"), "expected VERIFIED:\n{o3_stdout}");
    assert!(o3_stdout.contains("contracts=false"), "expected auto contracts=false:\n{o3_stdout}");
    assert!(o3_stdout.contains("Verification-Driven Optimizations"), "missing opt report section:\n{o3_stdout}");
    assert!(o3_stdout.contains("Assumes emitted:"), "missing Assumes emitted:\n{o3_stdout}");
    assert!(o3_stdout.contains("Range attrs emitted:"), "missing Range attrs emitted:\n{o3_stdout}");
    assert!(o3_stdout.contains("Proven nsw/nuw ops:"), "missing Proven nsw/nuw ops:\n{o3_stdout}");
    assert!(o3_stdout.contains("NoFree fns (no_alloc/pure):"), "missing NoFree fns:\n{o3_stdout}");
    assert!(o3_stdout.contains("Verified elided checks:"), "missing Verified elided checks:\n{o3_stdout}");

    // 2. Build at -O0 (with runtime contracts) and verify semantic equivalence!
    let b_o0 = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            src_file.to_str().unwrap(),
            "-O0",
            "-o",
            bin_o0.to_str().unwrap(),
        ])
        .output()
        .expect("dm build -O0");
    assert!(b_o0.status.success(), "dm build -O0 failed:\n{}", String::from_utf8_lossy(&b_o0.stderr));

    // 3. Build at -O3 --verified --runtime-contracts and verify flag override keeps contracts=true!
    let b_rt = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            src_file.to_str().unwrap(),
            "--verified",
            "-O3",
            "--runtime-contracts",
            "--opt-report",
            "--emit-llvm",
            ll_rt.to_str().unwrap(),
            "-o",
            bin_rt.to_str().unwrap(),
        ])
        .output()
        .expect("dm build --verified -O3 --runtime-contracts");
    let rt_stdout = String::from_utf8_lossy(&b_rt.stdout);
    assert!(b_rt.status.success(), "dm build --runtime-contracts failed:\n{}", String::from_utf8_lossy(&b_rt.stderr));
    assert!(rt_stdout.contains("contracts=true"), "expected explicit --runtime-contracts to keep contracts=true:\n{rt_stdout}");

    // 4. Execute O0 & O3 binaries and verify identical outputs + dead branch elimination in post-opt IR!
    let run_o0 = Command::new(&bin_o0).output().expect("run O0");
    let run_o3 = Command::new(&bin_o3).output().expect("run O3");
    assert!(run_o0.status.success());
    assert!(run_o3.status.success());
    assert_eq!(run_o0.stdout, run_o3.stdout);
    assert_eq!(
        String::from_utf8_lossy(&run_o3.stdout).trim(),
        "42\n42\n501\n19900"
    );

    let ir_o3 = std::fs::read_to_string(&ll_o3).expect("read o3 ll");
    assert!(!ir_o3.contains("987654"), "dead invariant branch 987654 should be eliminated in post-opt IR");
    assert!(!ir_o3.contains("876543"), "dead refinement branch 876543 should be eliminated in post-opt IR");

    // 5. Run `dm bench --verified --levels O0,O3 --opt-report`
    let bench = Command::new(&dm)
        .current_dir(&root)
        .args([
            "bench",
            src_file.to_str().unwrap(),
            "--verified",
            "--levels",
            "O0,O3",
            "--opt-report",
        ])
        .output()
        .expect("dm bench --verified --opt-report");
    let bench_stdout = String::from_utf8_lossy(&bench.stdout);
    assert!(
        bench.status.success(),
        "dm bench failed:\nstdout:\n{bench_stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&bench.stderr)
    );
    assert!(bench_stdout.contains("verified=yes"));
    assert!(bench_stdout.contains("Demantoid Optimization Report"));
    assert!(bench_stdout.contains("Verification-Driven Optimizations"));

    let _ = std::fs::remove_file(&src_file);
    let _ = std::fs::remove_file(&bin_o0);
    let _ = std::fs::remove_file(&bin_o3);
    let _ = std::fs::remove_file(&bin_rt);
    let _ = std::fs::remove_file(&ll_o3);
    let _ = std::fs::remove_file(&ll_rt);
}

#[test]
fn e2e_mod_consts_and_std_os_ffi_sys_primitives() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let src_file = std::env::temp_dir().join(format!("dm_std_ffi_sys_e2e_{pid}.dm"));
    let bin_file = std::env::temp_dir().join(format!("dm_std_ffi_sys_e2e_{pid}.bin"));

    let prog = r#"
module StdFfiSysE2e

import std.os.ffi
import std.os.sys

def classify_poll(ev: Int32) -> Int64
  match ev
  when sys.POLLIN
    1
  when sys.POLLOUT, sys.POLLERR
    2
  when sys.POLLHUP
    3
  when _
    0
  end
end

trusted(reason: "e2e test for std.os.ffi raw primitives")
def main
  # 1. Module-qualified std.os.sys constants evaluate to exact values
  assert sys.POLLIN == 1_i32
  assert sys.POLLOUT == 2_i32
  assert sys.POLLERR == 4_i32
  assert sys.POLLHUP == 8_i32
  assert sys.PROT_READ == 1_i32
  assert sys.PROT_WRITE == 2_i32
  assert sys.EFD_CLOEXEC == 1_i32
  assert sys.EFD_NONBLOCK == 2_i32
  assert sys.MFD_CLOEXEC == 1_u32
  assert classify_poll(sys.POLLIN) == 1
  assert classify_poll(sys.POLLOUT) == 2
  assert classify_poll(sys.POLLERR) == 2
  assert classify_poll(sys.POLLHUP) == 3
  assert classify_poll(0_i32) == 0

  # 2. std.os.ffi raw pointer arithmetic, typed R/W, memmove!, memset!
  buf = ffi.alloc(64_u64)
  defer do
    ffi.free(buf)
  end
  assert !ffi.null?(buf)
  addr = ffi.ptr_to_u64(buf)
  assert addr != 0_u64
  assert ffi.ptr_to_u64(ffi.u64_to_ptr(addr)) == addr
  p8 = ffi.ptr_add(buf, 8_u64)
  assert ffi.ptr_to_u64(p8) == addr + 8_u64

  ffi.memset!(buf, 0xAA_u8, 64_u64)
  assert ffi.read_u8(buf, 0_u64) == 0xAA_u8
  assert ffi.read_u8(buf, 63_u64) == 0xAA_u8

  ffi.write_u8!(buf, 0_u64, 0x12_u8)
  ffi.write_u16!(buf, 2_u64, 0x3456_u16)
  ffi.write_u32!(buf, 4_u64, 0x789ABCDE_u32)
  ffi.write_u64!(buf, 8_u64, 0x0123456789ABCDEF_u64)

  assert ffi.read_u8(buf, 0_u64) == 0x12_u8
  assert ffi.read_u16(buf, 2_u64) == 0x3456_u16
  assert ffi.read_u32(buf, 4_u64) == 0x789ABCDE_u32
  assert ffi.read_u64(buf, 8_u64) == 0x0123456789ABCDEF_u64
  assert ffi.read_u64(p8, 0_u64) == 0x0123456789ABCDEF_u64

  # Overlapping memmove! check
  ffi.memmove!(ffi.ptr_add(buf, 12_u64), ffi.ptr_add(buf, 8_u64), 8_u64)
  assert ffi.read_u64(buf, 12_u64) == 0x0123456789ABCDEF_u64

  # 3. std.os.sys eventfd + memfd_create + madvise_dontneed + ioctl_ptr
  efd = sys.eventfd(3_u32, sys.EFD_CLOEXEC | sys.EFD_NONBLOCK) or return 1
  assert efd.valid?
  val_buf = ffi.alloc(8_u64)
  defer do
    ffi.free(val_buf)
  end
  n_read = efd.read_raw!(val_buf, 8) or return 1
  assert n_read == 8
  assert ffi.read_u64(val_buf, 0_u64) == 3_u64

  mfd = sys.memfd_create("dm_test_memfd", sys.MFD_CLOEXEC) or return 1
  assert mfd.valid?

  mm = sys.mmap_anon_rw(4096) or return 1
  ffi.write_u64!(mm.as_ptr, 0_u64, 0xDEADBEEF_u64)
  assert ffi.read_u64(mm.as_ptr, 0_u64) == 0xDEADBEEF_u64
  assert sys.madvise_dontneed(mm.as_ptr, 4096).ok?
  assert ffi.read_u64(mm.as_ptr, 0_u64) == 0_u64

  # ioctl_ptr with FIONREAD (0x541B) on a pipe with 5 bytes queued
  p = sys.pipe or return 1
  assert p.write_str!("hello").ok?
  avail_buf = ffi.alloc(4_u64)
  defer do
    ffi.free(avail_buf)
  end
  rc = sys.ioctl_ptr(p.read_fd, 0x541B_u64, avail_buf) or return 1
  assert rc == 0_i32
  assert ffi.read_u32(avail_buf, 0_u64) == 5_u32

  # ioctl_val on invalid fd returns Err
  bad = sys.ioctl_val(-1_i32, 0_u64, 0_u64)
  assert bad.err?

  puts("STD_FFI_SYS_E2E_OK")
end
"#;
    std::fs::write(&src_file, prog).expect("write e2e prog");

    let build = Command::new(&dm)
        .current_dir(&root)
        .args(["build", src_file.to_str().unwrap(), "-o", bin_file.to_str().unwrap()])
        .output()
        .expect("dm build std_ffi_sys_e2e");
    assert!(
        build.status.success(),
        "dm build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&bin_file).output().expect("run std_ffi_sys_e2e");
    assert!(
        run.status.success(),
        "std_ffi_sys_e2e exited with {:?}\nstdout:\n{}\nstderr:\n{}",
        run.status.code(),
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "STD_FFI_SYS_E2E_OK"
    );

    let _ = std::fs::remove_file(&src_file);
    let _ = std::fs::remove_file(&bin_file);
}

#[test]
fn cfg_conditional_compilation_positive_negative_and_extern_link_filtering() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let src_file = std::env::temp_dir().join(format!("dm_cfg_pos_neg_{pid}.dm"));
    let bin_file = std::env::temp_dir().join(format!("dm_cfg_pos_neg_{pid}.out"));

    let prog = r##"module CfgE2eHost

#[cfg(os = "windows")]
import definitely_nonexistent_win32_module

#[cfg(windows)]
extern_spec("fake_win", link: "definitely_nonexistent_win32_lib_xyz")
  def win_only_c_fn() -> Int32
end

#[cfg(os = "windows")]
def broken_on_windows -> Int64
  bad: Int64 = "windows_only_type_error"
  bad
end

struct PlatHandle
  #[cfg(unix)]
  fd: Int32
  #[cfg(windows)]
  handle: Int64
end

impl PlatHandle
  #[cfg(unix)]
  def raw_id -> Int64
    @fd.to_i64
  end

  #[cfg(windows)]
  def raw_id -> Int64
    @handle
  end
end

extend Int64
  #[cfg(family = "unix")]
  def plat_bonus -> Int64
    self + 10
  end

  #[cfg(family = "windows")]
  def plat_bonus -> Int64
    self + 20
  end
end

#[cfg(all(unix, not(os = "macos")))]
def linux_like_tag -> StrView
  "linux_like"
end

#[cfg(os = "macos")]
def linux_like_tag -> StrView
  "macos"
end

#[cfg(windows)]
def linux_like_tag -> StrView
  "windows"
end

def stmt_cfg_pick -> StrView
  #[cfg(windows)]
  return 12345
  #[cfg(unix)]
  return "stmt_ok"
end

def main -> Int64
  h = PlatHandle.new(fd: 7_i32)
  assert h.raw_id == 7
  assert 5.plat_bonus == 15
  assert stmt_cfg_pick == "stmt_ok"
  assert Target.is_unix?
  assert !Target.is_windows?
  assert !Target.is_wasm?
  puts "#{Target.os}|#{Target.family}|#{linux_like_tag}|#{stmt_cfg_pick}"
  0
end
"##;
    std::fs::write(&src_file, prog).expect("write cfg e2e file");

    // 1. Host (Linux) check passes — inactive Windows import, extern_spec, and type error are ignored
    let chk_host = Command::new(&dm)
        .current_dir(&root)
        .args(["check", src_file.to_str().unwrap()])
        .output()
        .expect("dm check host");
    assert!(
        chk_host.status.success(),
        "dm check on host failed:\n{}",
        String::from_utf8_lossy(&chk_host.stderr)
    );

    // 2. Negative tests: targeting Windows activates the broken branch and nonexistent import -> MUST FAIL
    for target_args in [
        vec!["check", "--target", "windows", src_file.to_str().unwrap()],
        vec!["check", "--os", "windows", src_file.to_str().unwrap()],
        vec![
            "check",
            "--target",
            "x86_64-pc-windows-gnu",
            src_file.to_str().unwrap(),
        ],
    ] {
        let out = Command::new(&dm)
            .current_dir(&root)
            .args(&target_args)
            .output()
            .expect("dm check windows");
        assert!(
            !out.status.success(),
            "expected failure for {target_args:?}, but succeeded!\nstdout:\n{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }

    // 3. Native build & run succeeds (confirming inactive extern_spec link lib was NOT linked!)
    let build = Command::new(&dm)
        .current_dir(&root)
        .args(["build", src_file.to_str().unwrap(), "-o", bin_file.to_str().unwrap()])
        .output()
        .expect("dm build cfg");
    assert!(
        build.status.success(),
        "dm build failed (inactive extern_spec link lib may have leaked!):\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&bin_file).output().expect("run cfg binary");
    assert!(
        run.status.success(),
        "cfg binary failed:\nstderr: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "linux|unix|linux_like|stmt_ok"
    );

    let _ = std::fs::remove_file(&src_file);
    let _ = std::fs::remove_file(&bin_file);
}

#[test]
fn cfg_negative_linux_branch_passes_on_windows_macos_wasi_and_emits_triples() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let src_file = std::env::temp_dir().join(format!("dm_cfg_xplat_{pid}.dm"));

    let prog = r#"module CfgXplatTest

#[cfg(os = "linux")]
verified def broken_on_linux(x: Int64) -> res: Int64
  ensures res > 0
  bad: Int64 = "linux_type_error"
  bad
end

#[cfg(any(os = "windows", os = "macos", wasm))]
verified total def safe_abs(x: Int64) -> res: Int64
  requires x > -1000 && x < 1000
  ensures res >= 0

  if x < 0
    -x
  else
    x
  end
end

#[cfg(any(os = "windows", os = "macos", wasm))]
def main -> Int64
  #[cfg(os = "linux")]
  return "impossible_on_non_linux"
  safe_abs(-42)
end
"#;
    std::fs::write(&src_file, prog).expect("write xplat cfg file");

    // 1. Fails on host Linux because the Linux branch has a type error
    let chk_linux = Command::new(&dm)
        .current_dir(&root)
        .args(["check", src_file.to_str().unwrap()])
        .output()
        .expect("dm check linux");
    assert!(
        !chk_linux.status.success(),
        "expected dm check to fail on Linux"
    );

    // 2. Passes dm check for Windows, macOS, and WASI targets (including --os override)
    for extra in [
        vec!["--target", "windows"],
        vec!["--target", "x86_64-pc-windows-gnu"],
        vec!["--target", "x86_64-pc-windows-msvc"],
        vec!["--target", "aarch64-pc-windows-msvc"],
        vec!["--target", "macos"],
        vec!["--target", "aarch64-apple-darwin"],
        vec!["--target", "x86_64-apple-darwin"],
        vec!["--target", "arm64", "--os", "macos"],
        vec!["--target", "wasm32-wasi"],
        vec!["--target", "wasm32", "--os", "wasi"],
    ] {
        let mut args = vec!["check"];
        args.extend(extra.iter().copied());
        args.push(src_file.to_str().unwrap());
        let out = Command::new(&dm)
            .current_dir(&root)
            .args(&args)
            .output()
            .expect("dm check xplat");
        assert!(
            out.status.success(),
            "dm {args:?} failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    // 3. `dm verify --target windows` proves the active Windows branch cleanly!
    let verify_win = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", "--target", "windows", src_file.to_str().unwrap()])
        .output()
        .expect("dm verify windows");
    assert!(
        verify_win.status.success(),
        "dm verify --target windows failed:\n{}",
        String::from_utf8_lossy(&verify_win.stderr)
    );

    // 4. Cross-target LLVM IR & object/asm emission for Windows GNU, macOS ARM64, and WASI
    for (target, expected_triple, expected_dl_prefix) in [
        ("x86_64-pc-windows-gnu", "x86_64-pc-windows-gnu", "e-m:w-"),
        ("aarch64-apple-darwin", "aarch64-apple-darwin", "e-m:o-"),
        ("wasm32-wasi", "wasm32-unknown-wasi", "e-m:e-p:32:32-"),
    ] {
        let ll = std::env::temp_dir().join(format!("dm_cfg_xplat_{target}_{pid}.ll"));
        let obj = std::env::temp_dir().join(format!("dm_cfg_xplat_{target}_{pid}.o"));
        let build = Command::new(&dm)
            .current_dir(&root)
            .args([
                "build",
                src_file.to_str().unwrap(),
                "--target",
                target,
                "--emit-llvm-unopt",
                ll.to_str().unwrap(),
                "-o",
                obj.to_str().unwrap(),
            ])
            .output()
            .expect("dm build cross");
        assert!(
            build.status.success(),
            "dm build --target {target} failed:\n{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let ir = std::fs::read_to_string(&ll).expect("read emitted ll");
        assert!(
            ir.contains(&format!("target triple = \"{expected_triple}\"")),
            "IR missing expected triple {expected_triple}:\n{ir}"
        );
        assert!(
            ir.contains(&format!("target datalayout = \"{expected_dl_prefix}")),
            "IR missing expected datalayout prefix {expected_dl_prefix}:\n{ir}"
        );
        assert!(obj.is_file() && std::fs::metadata(&obj).unwrap().len() > 0);
        let _ = std::fs::remove_file(&ll);
        let _ = std::fs::remove_file(&obj);
    }

    let _ = std::fs::remove_file(&src_file);
}

#[test]
fn cfg_filters_imported_local_modules_before_typeck_and_codegen() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("dm_cfg_imp_dir_{pid}"));
    let _ = std::fs::create_dir_all(&dir);
    let helper_file = dir.join("plat_helper.dm");
    let main_file = dir.join("main_app.dm");

    let helper_src = r#"module PlatHelper

#[cfg(windows)]
pub def label -> Int64
  broken: Int64 = "bad_in_imported_win_module"
  broken
end

#[cfg(unix)]
pub def label -> StrView
  "unix_imported_ok"
end
"#;
    let main_src = r#"module MainApp
import plat_helper

def main -> Int64
  msg: StrView = plat_helper.label
  puts msg
  0
end
"#;
    std::fs::write(&helper_file, helper_src).expect("write helper");
    std::fs::write(&main_file, main_src).expect("write main");

    // Host Linux: dm check helper and dm run main succeed and print "unix_imported_ok"
    let chk_helper_linux = Command::new(&dm)
        .current_dir(&root)
        .args(["check", helper_file.to_str().unwrap()])
        .output()
        .expect("dm check helper linux");
    assert!(
        chk_helper_linux.status.success(),
        "dm check helper on Linux failed:\n{}",
        String::from_utf8_lossy(&chk_helper_linux.stderr)
    );

    let run = Command::new(&dm)
        .current_dir(&root)
        .args(["run", main_file.to_str().unwrap()])
        .output()
        .expect("dm run imported cfg");
    assert!(
        run.status.success(),
        "dm run with cfg-filtered import failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "unix_imported_ok"
    );

    // Targeting Windows: fails on helper directly AND on main because imported `label` is Int64 on Windows!
    let chk_helper_win = Command::new(&dm)
        .current_dir(&root)
        .args(["check", "--target", "windows", helper_file.to_str().unwrap()])
        .output()
        .expect("dm check helper windows");
    assert!(
        !chk_helper_win.status.success(),
        "expected dm check --target windows to fail on broken windows branch inside helper module"
    );

    let chk_win = Command::new(&dm)
        .current_dir(&root)
        .args(["check", "--target", "windows", main_file.to_str().unwrap()])
        .output()
        .expect("dm check imported cfg windows");
    assert!(
        !chk_win.status.success(),
        "expected dm check --target windows to fail because imported `plat_helper.label` signature changed under Windows cfg"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lang_ext_fn_types_lambdas_callbacks_and_rspec_blocks_e2e() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let src_file = std::env::temp_dir().join(format!("dm_lang_ext_fn_{pid}.dm"));
    let bin_file = std::env::temp_dir().join(format!("dm_lang_ext_fn_{pid}.out"));

    let prog = r##"module LangExtFnE2e

struct Route
  path: String
  handler: Fn(Int64) -> Int64
end

impl Route
  def dispatch(req: Int64) -> Int64
    @handler(req)
  end

  def on(path: String, cb: Fn(Int64) -> Int64) -> Route
    Route.new(path: take path, handler: cb)
  end
end

def double_val(x: Int64) -> Int64
  x * 2
end

def zero_arg_const -> Int64
  99
end

def apply_i64(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  f(x)
end

def run_thunk(f: Fn() -> Int64) -> Int64
  f()
end

def apply_str(f: Fn(Int64) -> String, x: Int64) -> String
  f(x)
end

def make_adder(use_ten: Bool) -> Fn(Int64) -> Int64
  if use_ten
    |x| x + 10
  else
    |x| x + 1
  end
end

def describe(title: StrView, body: Fn() -> Unit) -> Unit
  puts "suite:#{title}"
  body()
end

def it(name: StrView, body: Fn() -> Unit) -> Unit
  body()
  puts "spec:#{name}"
end

def before_each(body: Fn() -> Unit) -> Unit
  body()
end

def main -> Int64
  # 1. Top-level fn ref + expression lambda + block lambda
  a = apply_i64(double_val, 21)
  assert a == 42
  b = apply_i64(|n| n * 3, 14)
  assert b == 42
  block_fn: Fn(Int64, Int64) -> Int64 = |x: Int64, y: Int64| -> Int64 do
    s = x + y
    s * 2
  end
  assert block_fn(10, 11) == 42

  # 2. Zero-arg lambda & zero-arg top-level fn ref
  assert run_thunk(|| 77) == 77
  assert run_thunk(zero_arg_const) == 99

  # 3. Struct Fn field: direct `r.handler(x)`, `@handler(x)` in impl, and trailing block `on(...) do |req| ... end`
  r1 = Route.new(path: "/a", handler: |x| x + 5)
  assert r1.handler(37) == 42
  assert r1.dispatch(37) == 42
  r2 = r1.on("/b") do |code|
    code + 100
  end
  assert r2.dispatch(200) == 300

  # 4. Array of Fn values + returning Fn from function + aggregate String return (sret)
  ops: Array[Fn(Int64) -> Int64] = [double_val, |x| x + 1]
  assert ops[0](20) == 40
  assert ops[1](41) == 42
  assert make_adder(true)(32) == 42
  assert make_adder(false)(41) == 42

  msg = apply_str(|n| "val=#{n}", 42)
  assert msg == "val=42"

  # 5. RSpec-style DSL: trailing `do ... end`, `do ... end` argument, nested `describe`/`it`, and 0-arg trailing block
  before_each do
    assert 1 + 1 == 2
  end
  describe("math") do
    it("adds", do
      assert 2 + 2 == 4
    end)
    it("subtracts") do
      assert 5 - 3 == 2
    end
  end

  puts "FN_E2E_OK"
  0
end
"##;
    std::fs::write(&src_file, prog).expect("write fn e2e");

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            "-O2",
            src_file.to_str().unwrap(),
            "-o",
            bin_file.to_str().unwrap(),
        ])
        .output()
        .expect("dm build fn e2e");
    assert!(
        build.status.success(),
        "dm build fn e2e failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let run = Command::new(&bin_file).output().expect("run fn e2e");
    assert!(
        run.status.success(),
        "fn e2e binary failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert!(out.contains("suite:math"), "stdout:\n{out}");
    assert!(out.contains("spec:adds"), "stdout:\n{out}");
    assert!(out.contains("FN_E2E_OK"), "stdout:\n{out}");

    let _ = std::fs::remove_file(&src_file);
    let _ = std::fs::remove_file(&bin_file);
}

#[test]
fn lang_ext_llvm_volatile_fence_atomic_and_repr_c_e2e() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let src_file = std::env::temp_dir().join(format!("dm_lang_ext_lowlevel_{pid}.dm"));
    let ll_file = std::env::temp_dir().join(format!("dm_lang_ext_lowlevel_{pid}.ll"));
    let bin_file = std::env::temp_dir().join(format!("dm_lang_ext_lowlevel_{pid}.out"));

    let prog = r#"module LangExtLowLevelE2e
no_alloc

#[repr(C)]
struct HardwareRegs
  tag: UInt8
  flags: UInt16
  counter: UInt32
  value: UInt64
end

def main -> Int64
  # 1. #[repr(C)] exact layout: tag@0 (1B), pad(1), flags@2 (2B), counter@4 (4B), value@8 (8B) => 16B, align 8
  assert Mem.size_of[HardwareRegs]() == 16_u64
  assert Mem.align_of[HardwareRegs]() == 8_u64
  assert Mem.size_of[UInt32]() == 4_u64
  assert Mem.align_of[UInt16]() == 2_u64

  # 2. Volatile read/write u8/u16/u32/u64 + fences + volatile_zero on stack buffer (100% no_alloc!)
  b8: UInt8 = 0_u8
  p8 = Mem.addr_of(mut b8)
  Mem.volatile_write_u8(p8, 0xAB_u8)
  assert Mem.volatile_read_u8(p8) == 0xAB_u8

  b16: UInt16 = 0_u16
  p16 = Mem.addr_of(mut b16)
  Mem.volatile_write_u16(p16, 0x1234_u16)
  assert Mem.volatile_read_u16(p16) == 0x1234_u16

  b32: UInt32 = 0_u32
  p32 = Mem.addr_of(mut b32)
  Mem.volatile_write_u32(p32, 0xDEADBEEF_u32)
  assert Mem.volatile_read_u32(p32) == 0xDEADBEEF_u32

  b64: UInt64 = 0_u64
  p64 = Mem.addr_of(mut b64)
  Mem.volatile_write_u64(p64, 0x0123456789ABCDEF_u64)
  assert Mem.volatile_read_u64(p64) == 0x0123456789ABCDEF_u64

  Mem.compiler_fence()
  Mem.memory_fence()

  Mem.volatile_zero(p64, 8_u64)
  assert Mem.volatile_read_u64(p64) == 0_u64

  # 3. Native LLVM inline atomics (i64, u64, i32, acquire/release/seq_cst, CAS, fences)
  ai64: Int64 = 10
  pa64 = Mem.addr_of(mut ai64)
  Atomic.store_i64(pa64, 100)
  assert Atomic.load_i64(pa64) == 100
  prev_add = Atomic.fetch_add_i64(pa64, 25)
  assert prev_add == 100
  assert Atomic.load_i64_acquire(pa64) == 125
  prev_sub = Atomic.fetch_sub_i64(pa64, 5)
  assert prev_sub == 125
  assert Atomic.load_i64_relaxed(pa64) == 120
  prev_xchg = Atomic.exchange_i64(pa64, 50)
  assert prev_xchg == 120
  assert Atomic.cas_i64(pa64, 50, 77)
  assert !Atomic.cas_i64(pa64, 50, 99)
  assert Atomic.load_i64(pa64) == 77
  Atomic.store_i64_release(pa64, 88)
  assert Atomic.load_i64_acquire(pa64) == 88

  au64: UInt64 = 1_u64
  pau64 = Mem.addr_of(mut au64)
  assert Atomic.fetch_add_u64(pau64, 9_u64) == 1_u64
  assert Atomic.cas_u64(pau64, 10_u64, 20_u64)
  assert Atomic.load_u64(pau64) == 20_u64

  ai32: Int32 = 3_i32
  pa32 = Mem.addr_of(mut ai32)
  assert Atomic.fetch_add_i32(pa32, 4_i32) == 3_i32
  assert Atomic.cas_i32(pa32, 7_i32, 9_i32)
  assert Atomic.load_i32(pa32) == 9_i32

  Atomic.fence_acquire()
  Atomic.fence_release()
  Atomic.fence_seq_cst()

  puts "LOWLEVEL_INTRINSICS_OK"
  0
end
"#;
    std::fs::write(&src_file, prog).expect("write lowlevel e2e");

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            "-O3",
            src_file.to_str().unwrap(),
            "--emit-llvm-unopt",
            ll_file.to_str().unwrap(),
            "-o",
            bin_file.to_str().unwrap(),
        ])
        .output()
        .expect("dm build lowlevel e2e");
    assert!(
        build.status.success(),
        "dm build -O3 lowlevel e2e failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    let ir = std::fs::read_to_string(&ll_file).expect("read unopt IR");
    for needle in [
        "load volatile i8",
        "load volatile i16",
        "load volatile i32",
        "load volatile i64",
        "store volatile i8",
        "store volatile i16",
        "store volatile i32",
        "store volatile i64",
        "fence syncscope(\"singlethread\") seq_cst",
        "fence seq_cst",
        "fence acquire",
        "fence release",
        "@llvm.memset.p0.i64(",
        ", i1 true)",
        "load atomic i64",
        "store atomic i64",
        "atomicrmw add ptr",
        "cmpxchg ptr",
    ] {
        assert!(
            ir.contains(needle),
            "emitted LLVM IR missing native instruction `{needle}`:\n{ir}"
        );
    }

    let run = Command::new(&bin_file).output().expect("run lowlevel e2e");
    assert!(
        run.status.success(),
        "lowlevel e2e binary failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "LOWLEVEL_INTRINSICS_OK"
    );

    let _ = std::fs::remove_file(&src_file);
    let _ = std::fs::remove_file(&ll_file);
    let _ = std::fs::remove_file(&bin_file);
}

#[test]
fn cfg_test_flag_and_dm_test_filter_e2e() {
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("dm_cfg_test_dir_{pid}"));
    let _ = std::fs::create_dir_all(&dir);

    let alpha = dir.join("alpha_test.dm");
    let beta = dir.join("beta_test.dm");
    let dual = dir.join("dual_mode.dm");

    std::fs::write(
        &alpha,
        r#"module AlphaTest
#[cfg(test)]
def secret_test_val -> Int64 = 42

#[cfg(not(test))]
def broken_if_not_test -> Int64
  x: Int64 = "must_be_filtered_under_dm_test"
  x
end

def main -> Int64
  assert secret_test_val == 42
  assert Env.get("DM_TEST_FILTER") == "alpha"
  0
end
"#,
    )
    .unwrap();

    std::fs::write(
        &beta,
        r#"module BetaTest
def main -> Int64
  assert false
  0
end
"#,
    )
    .unwrap();

    std::fs::write(
        &dual,
        r#"module DualMode
#[cfg(test)]
def test_only_broken -> Int64
  bad: Int64 = "only_fails_with_test_flag"
  bad
end

#[cfg(not(test))]
def mode_tag -> StrView = "prod"

def main -> Int64
  puts mode_tag
  0
end
"#,
    )
    .unwrap();

    // 1. Production check passes (ignores #[cfg(test)] broken fn), while `--test` fails!
    let prod_chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", dual.to_str().unwrap()])
        .output()
        .expect("dm check prod");
    assert!(
        prod_chk.status.success(),
        "prod check should ignore #[cfg(test)]:\n{}",
        String::from_utf8_lossy(&prod_chk.stderr)
    );

    let test_chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", "--test", dual.to_str().unwrap()])
        .output()
        .expect("dm check --test");
    assert!(
        !test_chk.status.success(),
        "dm check --test must activate #[cfg(test)] and catch error"
    );

    // 2. `dm test <dir> --filter alpha` runs ONLY alpha_test.dm with #[cfg(test)] + DM_TEST_FILTER=alpha!
    let test_run = Command::new(&dm)
        .current_dir(&root)
        .args(["test", dir.to_str().unwrap(), "--filter", "alpha"])
        .output()
        .expect("dm test --filter alpha");
    let stdout = String::from_utf8_lossy(&test_run.stdout);
    let stderr = String::from_utf8_lossy(&test_run.stderr);
    assert!(
        test_run.status.success(),
        "dm test --filter alpha failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("running 1 test file(s)"), "stdout:\n{stdout}");
    assert!(stdout.contains("1 passed; 0 failed"), "stdout:\n{stdout}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_cfg_bench_flag_and_dm_bench_activation() {
    let dm = dm_bin();
    let root = repo_root();
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("dm_cfg_bench_e2e_{unique}"));
    std::fs::create_dir_all(&dir).unwrap();

    let bad_bench = dir.join("bad_bench.dm");
    let dual_bench = dir.join("dual_bench.dm");

    std::fs::write(
        &bad_bench,
        r#"module BadBench
#[cfg(bench)]
def bench_only_broken -> Int64
  bad: Int64 = "only_fails_with_bench_flag"
  bad
end

def main -> Int64 = 0
"#,
    )
    .unwrap();

    std::fs::write(
        &dual_bench,
        r#"module DualBench
#[cfg(bench)]
def mode_tag -> StrView = "bench-mode"

#[cfg(not(bench))]
def mode_tag -> StrView = "prod-mode"

def main -> Int64
  puts mode_tag
  0
end
"#,
    )
    .unwrap();

    // 1. Production check ignores #[cfg(bench)], while `dm check --bench` catches errors inside it.
    let prod_chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", bad_bench.to_str().unwrap()])
        .output()
        .expect("dm check prod");
    assert!(
        prod_chk.status.success(),
        "prod check should ignore #[cfg(bench)]:\n{}",
        String::from_utf8_lossy(&prod_chk.stderr)
    );

    let bench_chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", "--bench", bad_bench.to_str().unwrap()])
        .output()
        .expect("dm check --bench");
    assert!(
        !bench_chk.status.success(),
        "dm check --bench must activate #[cfg(bench)] and catch error"
    );

    // 2. `dm run` vs `dm run --bench` selects #[cfg(not(bench))] vs #[cfg(bench)].
    let run_prod = Command::new(&dm)
        .current_dir(&root)
        .args(["run", dual_bench.to_str().unwrap()])
        .output()
        .expect("dm run prod");
    assert!(
        run_prod.status.success(),
        "dm run prod failed:\n{}",
        String::from_utf8_lossy(&run_prod.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run_prod.stdout).trim(), "prod-mode");

    let run_bench = Command::new(&dm)
        .current_dir(&root)
        .args(["run", "--bench", dual_bench.to_str().unwrap()])
        .output()
        .expect("dm run --bench");
    assert!(
        run_bench.status.success(),
        "dm run --bench failed:\n{}",
        String::from_utf8_lossy(&run_bench.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run_bench.stdout).trim(), "bench-mode");

    // 3. `dm bench` automatically activates #[cfg(bench)]!
    let dm_bench_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["bench", bad_bench.to_str().unwrap(), "--levels", "O0", "--runs", "1"])
        .output()
        .expect("dm bench bad");
    assert!(
        !dm_bench_bad.status.success(),
        "dm bench must activate #[cfg(bench)] and reject broken bench-only code"
    );

    let dm_bench_ok = Command::new(&dm)
        .current_dir(&root)
        .args(["bench", dual_bench.to_str().unwrap(), "--levels", "O0", "--runs", "1"])
        .output()
        .expect("dm bench dual");
    assert!(
        dm_bench_ok.status.success(),
        "dm bench dual failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&dm_bench_ok.stdout),
        String::from_utf8_lossy(&dm_bench_ok.stderr)
    );

    // 4. Named benchmark selection: #[cfg(bench = "sort")] vs #[cfg(bench = "hash")]
    let named_bench = dir.join("named_bench.dm");
    std::fs::write(
        &named_bench,
        r##"module NamedBench
#[cfg(bench)]
def shared_prefix -> StrView = "bench:"

#[cfg(bench = "sort")]
def run_sort -> Int64
  puts "#{shared_prefix}sort"
  1
end

#[cfg(bench = "hash")]
def run_hash -> Int64
  puts "#{shared_prefix}hash"
  2
end

def main -> Int64
  #[cfg(bench = "sort")]
  run_sort
  #[cfg(bench = "hash")]
  run_hash
  0
end
"##,
    )
    .unwrap();

    // `dm run --bench` activates all named benchmarks
    let run_all = Command::new(&dm)
        .current_dir(&root)
        .args(["run", "--bench", named_bench.to_str().unwrap()])
        .output()
        .expect("dm run --bench all");
    assert!(
        run_all.status.success(),
        "dm run --bench all failed:\n{}",
        String::from_utf8_lossy(&run_all.stderr)
    );
    let out_all = String::from_utf8_lossy(&run_all.stdout);
    assert!(out_all.contains("bench:sort"), "expected sort:\n{out_all}");
    assert!(out_all.contains("bench:hash"), "expected hash:\n{out_all}");

    // `dm run --bench=sort` runs ONLY sort (and keeps shared #[cfg(bench)] helpers)
    let run_sort = Command::new(&dm)
        .current_dir(&root)
        .args(["run", "--bench=sort", named_bench.to_str().unwrap()])
        .output()
        .expect("dm run --bench=sort");
    assert!(
        run_sort.status.success(),
        "dm run --bench=sort failed:\n{}",
        String::from_utf8_lossy(&run_sort.stderr)
    );
    let out_sort = String::from_utf8_lossy(&run_sort.stdout);
    assert_eq!(out_sort.trim(), "bench:sort");

    // `dm bench <file> --name sort` skips broken code inside #[cfg(bench = "hash")]
    let named_broken = dir.join("named_broken_bench.dm");
    std::fs::write(
        &named_broken,
        r#"module NamedBrokenBench
#[cfg(bench = "sort")]
def active_bench -> Int64 = 1

#[cfg(bench = "hash")]
def broken_hash_bench -> Int64
  bad: Int64 = "must_be_filtered_when_name_is_sort"
  bad
end

def main -> Int64
  #[cfg(bench = "sort")]
  _x = active_bench
  0
end
"#,
    )
    .unwrap();

    let dm_bench_sort = Command::new(&dm)
        .current_dir(&root)
        .args([
            "bench",
            named_broken.to_str().unwrap(),
            "--name",
            "sort",
            "--levels",
            "O0",
            "--runs",
            "1",
        ])
        .output()
        .expect("dm bench --name sort");
    assert!(
        dm_bench_sort.status.success(),
        "dm bench --name sort should skip #[cfg(bench = \"hash\")]:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&dm_bench_sort.stdout),
        String::from_utf8_lossy(&dm_bench_sort.stderr)
    );

    let dm_bench_hash = Command::new(&dm)
        .current_dir(&root)
        .args([
            "bench",
            named_broken.to_str().unwrap(),
            "--filter",
            "hash",
            "--levels",
            "O0",
            "--runs",
            "1",
        ])
        .output()
        .expect("dm bench --filter hash");
    assert!(
        !dm_bench_hash.status.success(),
        "dm bench --filter hash must activate #[cfg(bench = \"hash\")] and fail"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_regression_module_qualified_array_generic_instantiation() {
    // Regression for Infinibay/Hyperion bug:
    // `Array[mod_abi.Entry].new` and `arr[0]` on an array of a module-qualified struct
    // must parse as generic type instantiation (never `Index(Array, mod.Type)`) and never
    // emit fallback `ptr 0` in LLVM IR.
    let root = repo_root();
    let dm = dm_bin();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("dm_e2e_mod_qual_arr_{pid}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let abi_file = dir.join("kvm_abi.dm");
    let main_file = dir.join("main.dm");
    let ir_file = dir.join("unopt.ll");
    let bin_file = dir.join("app_bin");

    std::fs::write(
        &abi_file,
        r#"module KvmAbi

pub struct KvmCpuidEntry2
  function: UInt32
  index: UInt32
  flags: UInt32
  eax: UInt32
  ebx: UInt32
  ecx: UInt32
  edx: UInt32
end

pub def make_entry(fn_id: UInt32, eax_val: UInt32) -> KvmCpuidEntry2
  KvmCpuidEntry2(
    function: fn_id,
    index: 0_u32,
    flags: 1_u32,
    eax: eax_val,
    ebx: 2_u32,
    ecx: 3_u32,
    edx: 4_u32,
  )
end

pub def clone_entry(e: KvmCpuidEntry2, bump: Bool) -> KvmCpuidEntry2
  KvmCpuidEntry2(
    function: e.function,
    index: e.index,
    flags: e.flags,
    eax: bump ? e.eax + 10_u32 : e.eax,
    ebx: e.ebx,
    ecx: e.ecx,
    edx: e.edx,
  )
end
"#,
    )
    .unwrap();

    std::fs::write(
        &main_file,
        r#"module HyperionRepro

import kvm_abi

pub def supported_cpuid(fd: Int32) -> Array[kvm_abi.KvmCpuidEntry2]
  return Array[kvm_abi.KvmCpuidEntry2].new if fd < 0_i32
  out = Array[kvm_abi.KvmCpuidEntry2].new
  out.push!(kvm_abi.make_entry(7_u32, 42_u32))
  out
end

def main -> Int64
  empty = supported_cpuid(-1_i32)
  assert empty.len == 0
  entries = supported_cpuid(3_i32)
  assert entries.len == 1
  cloned = kvm_abi.clone_entry(entries[0], true)
  assert cloned.function == 7_u32 && cloned.eax == 52_u32
  puts "MOD_QUAL_ARR_OK:#{cloned.function}:#{cloned.eax}"
  0
end
"#,
    )
    .unwrap();

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            main_file.to_str().unwrap(),
            "--emit-llvm-unopt",
            ir_file.to_str().unwrap(),
            "-o",
            bin_file.to_str().unwrap(),
        ])
        .output()
        .expect("dm build mod qual array repro");
    assert!(
        build.status.success(),
        "dm build failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    let ir_text = std::fs::read_to_string(&ir_file).unwrap();
    assert!(
        !ir_text.contains("ptr 0"),
        "LLVM IR must never contain fallback `ptr 0`"
    );

    let run = Command::new(&bin_file).output().expect("run compiled binary");
    assert!(
        run.status.success(),
        "binary failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let out = String::from_utf8_lossy(&run.stdout);
    assert_eq!(out.trim(), "MOD_QUAL_ARR_OK:7:52");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_vendor_neutral_gpu_llm_verified_and_run() {
    let root = repo_root();
    let dm = dm_bin();
    let demo = root.join("examples").join("gpu_llm_demo.dm");

    // 1. Formal verification must pass (`verifier=PASS`)
    let ver = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", demo.to_str().unwrap()])
        .output()
        .expect("dm verify gpu_llm_demo.dm");
    assert!(
        ver.status.success(),
        "dm verify failed:\n{}",
        String::from_utf8_lossy(&ver.stderr)
    );
    let ver_out = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver_out.contains("verifier=PASS"),
        "expected verifier=PASS, got:\n{ver_out}"
    );

    // 2. Run on active hardware GPU (or automatic CPU fallback)
    let run_gpu = Command::new(&dm)
        .current_dir(&root)
        .args(["run", "--verified", demo.to_str().unwrap()])
        .output()
        .expect("dm run gpu_llm_demo.dm");
    assert!(
        run_gpu.status.success(),
        "dm run gpu failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run_gpu.stdout),
        String::from_utf8_lossy(&run_gpu.stderr)
    );
    let gpu_stdout = String::from_utf8_lossy(&run_gpu.stdout);
    assert!(
        gpu_stdout.contains("PASS: GPU LLM Demo verified and executed cleanly!"),
        "unexpected gpu stdout:\n{gpu_stdout}"
    );

    // 3. Run in explicit CPU fallback mode and confirm identical results
    let run_cpu = Command::new(&dm)
        .current_dir(&root)
        .env("DEMANTOID_GPU_BACKEND", "cpu")
        .args(["run", "--verified", demo.to_str().unwrap()])
        .output()
        .expect("dm run gpu_llm_demo.dm cpu fallback");
    assert!(
        run_cpu.status.success(),
        "dm run cpu fallback failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run_cpu.stdout),
        String::from_utf8_lossy(&run_cpu.stderr)
    );
    let cpu_stdout = String::from_utf8_lossy(&run_cpu.stdout);
    assert!(
        cpu_stdout.contains("Host CPU SIMD Fallback")
            && cpu_stdout.contains("PASS: GPU LLM Demo verified and executed cleanly!"),
        "unexpected cpu fallback stdout:\n{cpu_stdout}"
    );
}
