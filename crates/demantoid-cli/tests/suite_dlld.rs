//! End-to-end test suite for Demantoid Native Dynamic Libraries (DLLD):
//!   1. `dm build --shared --dm-abi --verified --emit-dmh` + `dm inspect` + `--check-header` tampering check
//!   2. Closed-source `.dmh` + `.so` consumption (`dm verify`, `dm run`, negative contract & linear leak checks)
//!   3. Runtime `std.os.dynlib` loader (`DynLib.open_with_policy`, MVS/linear introspection, `Ffi.call`, negative checks)

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TestDir(PathBuf);

impl TestDir {
    fn new(tag: &str) -> Self {
        let id = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dm_dlld_test_{tag}_{}_{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let p = self.file(name);
        fs::write(&p, content).expect("write test file");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn shared_lib_name(stem: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("lib{stem}.dylib")
    } else if cfg!(target_os = "windows") {
        format!("{stem}.dll")
    } else {
        format!("lib{stem}.so")
    }
}

const VAULT_LIB_SRC: &str = r#"module Vault
no_alloc

#[repr(C)]
pub linear view struct VaultToken
  amount: UInt64
  nonce: UInt64
end

pub verified total def mint_token(amount: UInt64, nonce: UInt64) -> res: VaultToken
  requires amount > 0 && amount <= 1_000_000
  ensures res.amount == amount
  VaultToken.new(amount: amount, nonce: nonce)
end

pub verified total def redeem_token(take tok: VaultToken) -> res: UInt64
  ensures res == tok.amount
  { amount, nonce } = tok
  amount
end

pub verified total def safe_add_fee(base: UInt64, bps: UInt64) -> res: UInt64
  requires base <= 1_000_000_000 && bps <= 10_000
  ensures res >= base
  base + (base * bps) / 10_000
end
"#;

#[test]
fn dlld_01_build_inspect_and_header_integrity() {
    let dir = TestDir::new("dlld_01_inspect");
    let src = dir.write("vault.dm", VAULT_LIB_SRC);
    let lib_path = dir.file(&shared_lib_name("vault"));
    let dmh_path = dir.file("vault.dmh");

    let build = Command::new(dm_bin())
        .args([
            "build",
            "--shared",
            "--dm-abi",
            "--verified",
            "--emit-dmh",
            dmh_path.to_str().unwrap(),
            "-o",
            lib_path.to_str().unwrap(),
            src.to_str().unwrap(),
        ])
        .output()
        .expect("run dm build --shared --dm-abi");
    assert!(
        build.status.success(),
        "dm build --shared --dm-abi failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(lib_path.is_file(), "shared library not emitted");
    assert!(dmh_path.is_file(), ".dmh header not emitted");

    // `dm inspect` with `--check-header` MUST PASS
    let inspect = Command::new(dm_bin())
        .args([
            "inspect",
            lib_path.to_str().unwrap(),
            "--check-header",
            dmh_path.to_str().unwrap(),
        ])
        .output()
        .expect("run dm inspect");
    let stdout = String::from_utf8_lossy(&inspect.stdout);
    let stderr = String::from_utf8_lossy(&inspect.stderr);
    assert!(
        inspect.status.success(),
        "dm inspect failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("module:       Vault"), "stdout:\n{stdout}");
    assert!(stdout.contains("no_alloc:     true"), "stdout:\n{stdout}");
    assert!(stdout.contains("verified_all: true"), "stdout:\n{stdout}");
    assert!(stdout.contains("linear"), "stdout:\n{stdout}");
    assert!(stdout.contains("take linear tok: VaultToken"), "stdout:\n{stdout}");
    assert!(stdout.contains("HEADER CHECK: PASS"), "stdout:\n{stdout}");

    // `dm inspect --json`
    let inspect_json = Command::new(dm_bin())
        .args(["inspect", "--json", lib_path.to_str().unwrap()])
        .output()
        .expect("run dm inspect --json");
    assert!(inspect_json.status.success());
    let jout = String::from_utf8_lossy(&inspect_json.stdout);
    assert!(jout.contains("\"module\": \"Vault\""), "json:\n{jout}");
    assert!(jout.contains("\"no_alloc\": true"), "json:\n{jout}");
    assert!(jout.contains("\"verified_all\": true"), "json:\n{jout}");

    // Negative test: tamper with `abi_hash` in `.dmh` -> `dm inspect --check-header` MUST FAIL!
    let orig_dmh = std::fs::read_to_string(&dmh_path).unwrap();
    let tampered = orig_dmh.replacen("abi_hash=", "abi_hash=0000", 1);
    let bad_dmh = dir.write("vault_bad.dmh", &tampered);
    let inspect_bad = Command::new(dm_bin())
        .args([
            "inspect",
            lib_path.to_str().unwrap(),
            "--check-header",
            bad_dmh.to_str().unwrap(),
        ])
        .output()
        .expect("run dm inspect bad header");
    assert!(
        !inspect_bad.status.success(),
        "tampered .dmh MUST fail dm inspect --check-header"
    );
    let bad_err = String::from_utf8_lossy(&inspect_bad.stderr);
    assert!(
        bad_err.contains("abi_hash mismatch"),
        "expected abi_hash mismatch:\n{bad_err}"
    );
}

#[test]
fn dlld_02_closed_source_dmh_compile_verify_and_run_plus_negatives() {
    let dir = TestDir::new("dlld_02_closed_source");
    let src = dir.write("vault.dm", VAULT_LIB_SRC);
    let lib_path = dir.file(&shared_lib_name("vault"));
    let dmh_path = dir.file("vault.dmh");

    let build = Command::new(dm_bin())
        .args([
            "build",
            "--shared",
            "--dm-abi",
            "--verified",
            "--emit-dmh",
            dmh_path.to_str().unwrap(),
            "-o",
            lib_path.to_str().unwrap(),
            src.to_str().unwrap(),
        ])
        .output()
        .expect("build vault shared lib");
    assert!(
        build.status.success(),
        "vault build failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );

    // Delete the original `.dm` source! Only `libvault.so` + `vault.dmh` remain!
    std::fs::remove_file(&src).unwrap();
    assert!(!src.exists());

    let client = dir.write(
        "client.dm",
        r#"module Client
import vault

pub verified total def verified_fee(amount: UInt64) -> res: UInt64
  requires amount >= 100 && amount <= 10_000
  ensures res >= amount
  vault.safe_add_fee(amount, 250)
end

def main
  tok = vault.mint_token(1000, 42)
  raw = vault.redeem_token(take tok)
  total = verified_fee(raw)
  puts("total=#{total}")
end
"#,
    );

    // 1. Formal verification against ONLY `.dmh` (zero source code!)
    let ver = Command::new(dm_bin())
        .args(["verify", client.to_str().unwrap()])
        .output()
        .expect("dm verify client.dm");
    assert!(
        ver.status.success(),
        "dm verify against .dmh failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&ver.stdout),
        String::from_utf8_lossy(&ver.stderr)
    );

    // 2. Compile & run client linked automatically against `libvault.so` via `.dmh`!
    let run = Command::new(dm_bin())
        .args(["run", client.to_str().unwrap()])
        .output()
        .expect("dm run client.dm");
    let run_out = String::from_utf8_lossy(&run.stdout);
    let run_err = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "dm run against .dmh failed:\nstdout:\n{run_out}\nstderr:\n{run_err}"
    );
    assert!(
        run_out.contains("total=1025"),
        "expected total=1025, got:\n{run_out}"
    );

    // 3. Adversarial negative A: caller violates closed-source `requires amount > 0`
    let bad_req = dir.write(
        "bad_req.dm",
        r#"module BadReq
import vault

pub verified total def bad -> UInt64
  tok = vault.mint_token(0, 1)
  vault.redeem_token(take tok)
end
"#,
    );
    let ver_bad = Command::new(dm_bin())
        .args(["verify", bad_req.to_str().unwrap()])
        .output()
        .expect("dm verify bad_req.dm");
    assert!(
        !ver_bad.status.success(),
        "violating .dmh requires MUST fail dm verify"
    );

    // 4. Adversarial negative B: caller leaks closed-source `linear struct VaultToken`
    let bad_lin = dir.write(
        "bad_lin.dm",
        r#"module BadLin
import vault

def leak
  tok = vault.mint_token(50, 1)
end
"#,
    );
    let chk_bad = Command::new(dm_bin())
        .args(["check", bad_lin.to_str().unwrap()])
        .output()
        .expect("dm check bad_lin.dm");
    assert!(
        !chk_bad.status.success(),
        "leaking .dmh linear struct MUST fail dm check"
    );
}

#[test]
fn dlld_03_runtime_std_os_dynlib_policy_and_dynamic_call_plus_negatives() {
    let dir = TestDir::new("dlld_03_runtime_dynlib");
    let src = dir.write("vault.dm", VAULT_LIB_SRC);
    let lib_path = dir.file(&shared_lib_name("vault"));
    let dmh_path = dir.file("vault.dmh");

    let build = Command::new(dm_bin())
        .args([
            "build",
            "--shared",
            "--dm-abi",
            "--verified",
            "--emit-dmh",
            dmh_path.to_str().unwrap(),
            "-o",
            lib_path.to_str().unwrap(),
            src.to_str().unwrap(),
        ])
        .output()
        .expect("build vault shared lib");
    assert!(build.status.success(), "vault build failed");

    // Also build a plain C shared library (no `--dm-abi`, no `DMMETA`) for negative testing
    let plain_src = dir.write(
        "plain.dm",
        r#"module Plain
#[export("plain_add")]
pub def plain_add(a: Int64, b: Int64) -> Int64 = a + b
"#,
    );
    let plain_lib = dir.file(&shared_lib_name("plain"));
    let build_plain = Command::new(dm_bin())
        .args([
            "build",
            "--shared",
            "-o",
            plain_lib.to_str().unwrap(),
            plain_src.to_str().unwrap(),
        ])
        .output()
        .expect("build plain shared lib");
    assert!(build_plain.status.success(), "plain build failed");

    // Extract specs_hash from vault.dmh
    let dmh_text = std::fs::read_to_string(&dmh_path).unwrap();
    let hdrs = demantoid_ast::dm_meta::parse_dmh_headers(&dmh_text);
    let specs_hash = hdrs.get("specs_hash").cloned().unwrap_or_default();
    assert_eq!(specs_hash.len(), 64, "expected 64-hex specs_hash in .dmh");

    let loader = dir.write(
        "loader.dm",
        &format!(
            r#"module Loader
import std.os.dynlib
import std.os.ffi

def main
  lib_path = {:?}
  plain_path = {:?}
  expected_specs = {:?}

  # 1. Strict pure policy load MUST succeed
  pol = dynlib.DynLibPolicy.strict_pure(expected_specs)
  lib = match dynlib.DynLib.open_with_policy(lib_path, pol)
  when Ok(l)
    l
  when Err(e)
    puts("UNEXPECTED_ERR=#{{e}}")
    return
  end

  puts("mod=#{{lib.module_name}}")
  puts("no_alloc=#{{lib.no_alloc?}}")
  puts("verified=#{{lib.verified_all?}}")
  puts("caps=#{{lib.capabilities}}")

  # 2. Introspect MVS `take` + `linear` on `redeem_token`
  ridx = lib.find_symbol("redeem_token") ?? -1
  if ridx >= 0
    pmode = lib.symbol_param_mode(ridx.to_size, 0_u64)
    is_take = match pmode
    when dynlib.ParamMode::Take
      true
    when _
      false
    end
    is_lin = lib.symbol_param_linear?(ridx.to_size, 0_u64)
    puts("redeem_take=#{{is_take}} linear=#{{is_lin}}")
  end

  # 3. Resolve & dynamically call `safe_add_fee(1000, 250)` via Ffi.call
  fp = match lib.resolve_ptr("safe_add_fee")
  when Ok(p)
    p
  when Err(e)
    puts("RESOLVE_ERR=#{{e}}")
    return
  end
  fee_res = trusted(reason: "invoke verified DMMETA-validated safe_add_fee symbol") do
    Ffi.call[UInt64](fp, 1000_u64, 250_u64)
  end
  puts("dyn_fee=#{{fee_res}}")

  # 4. Negative A: tampered specs_hash MUST be rejected
  bad_pol = dynlib.DynLibPolicy.strict_pure("0000000000000000000000000000000000000000000000000000000000000000")
  bad_specs_rejected = match dynlib.DynLib.open_with_policy(lib_path, bad_pol)
  when Ok(_)
    false
  when Err(_)
    true
  end
  puts("bad_specs_rejected=#{{bad_specs_rejected}}")

  # 5. Negative B: plain C `.so` without DMMETA MUST be rejected
  plain_rejected = match dynlib.DynLib.open(plain_path)
  when Ok(_)
    false
  when Err(_)
    true
  end
  puts("plain_rejected=#{{plain_rejected}}")
end
"#,
            lib_path.to_str().unwrap(),
            plain_lib.to_str().unwrap(),
            specs_hash
        ),
    );

    let run = Command::new(dm_bin())
        .args(["run", loader.to_str().unwrap()])
        .output()
        .expect("dm run loader.dm");
    let out = String::from_utf8_lossy(&run.stdout);
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "loader.dm failed:\nstdout:\n{out}\nstderr:\n{err}"
    );
    assert!(out.contains("mod=Vault"), "stdout:\n{out}");
    assert!(out.contains("no_alloc=true"), "stdout:\n{out}");
    assert!(out.contains("verified=true"), "stdout:\n{out}");
    assert!(out.contains("caps=0"), "stdout:\n{out}");
    assert!(out.contains("redeem_take=true linear=true"), "stdout:\n{out}");
    assert!(out.contains("dyn_fee=1025"), "stdout:\n{out}");
    assert!(out.contains("bad_specs_rejected=true"), "stdout:\n{out}");
    assert!(out.contains("plain_rejected=true"), "stdout:\n{out}");
}
