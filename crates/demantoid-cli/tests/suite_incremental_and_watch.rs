//! End-to-end integration tests for:
//! 1. Function-level incremental compilation (`dm build` / `dm run`) & fragment `.o` caching
//! 2. Smart cache CLI (`dm cache status | verify [--repair] | gc | clean`)
//! 3. Online continuous watch test mode (`dm test --watch` / `--online`):
//!    - Initial full pass
//!    - Appending a new `it` test -> compiles & runs ONLY that new test
//!    - Modifying an existing `it` test -> compiles & runs ONLY that modified test
//!    - Modifying an imported library -> compiles & runs affected spec file

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dm_inc_watch_{tag}_{}_{seq}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn incremental_single_function_edit_recompiles_only_modified_fragment() {
    let dir = TempDir::new("single_fn_edit");
    let cache_dir = dir.path().join(".dm-cache");
    let src_path = dir.path().join("app.dm");
    let bin_path = dir.path().join("app_bin");

    let make_src = |alpha_delta: i64| {
        format!(
            r#"module IncApp

def alpha(x: Int64) -> Int64
  x + {alpha_delta}
end

def beta(x: Int64) -> Int64
  x * 3
end

def gamma(x: Int64) -> Int64
  x - 5
end

def delta(x: Int64) -> Int64
  x * 2 + 1
end

def main -> Int64
  puts alpha(10) + beta(4) + gamma(20) + delta(7)
  0
end
"#
        )
    };

    fs::write(&src_path, make_src(1)).unwrap();

    // 1. Cold build populates per-function `.o` cache and whole-binary cache
    let cold = Command::new(dm_bin())
        .current_dir(repo_root())
        .env("DM_CACHE_DIR", &cache_dir)
        .args([
            "build",
            "-O2",
            "--cache-stats",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("run cold dm build");
    let cold_stdout = String::from_utf8_lossy(&cold.stdout);
    let cold_stderr = String::from_utf8_lossy(&cold.stderr);
    assert!(
        cold.status.success(),
        "cold build failed:\nstdout:\n{cold_stdout}\nstderr:\n{cold_stderr}"
    );
    assert!(
        cold_stdout.contains("incremental=0/"),
        "expected cold build to report 0 cached fragments:\n{cold_stdout}"
    );
    let run1 = Command::new(&bin_path).output().expect("run v1");
    assert!(run1.status.success());
    assert_eq!(String::from_utf8_lossy(&run1.stdout).trim(), "53");

    // 2. Unchanged rebuild hits Level-1 whole-binary cache immediately
    let hit = Command::new(dm_bin())
        .current_dir(repo_root())
        .env("DM_CACHE_DIR", &cache_dir)
        .args([
            "build",
            "-O2",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("run cached dm build");
    let hit_stdout = String::from_utf8_lossy(&hit.stdout);
    assert!(hit.status.success(), "cached build failed:\n{hit_stdout}");
    assert!(
        hit_stdout.contains("cached)"),
        "expected whole-binary cache hit:\n{hit_stdout}"
    );

    // 3. Edit ONLY `def alpha`: all other functions (`beta`, `gamma`, `delta`, `dm_fn_main`, `main`)
    //    MUST be cache hits and ONLY 1 fragment (`alpha`) recompiles!
    fs::write(&src_path, make_src(100)).unwrap();
    let inc = Command::new(dm_bin())
        .current_dir(repo_root())
        .env("DM_CACHE_DIR", &cache_dir)
        .args([
            "build",
            "-O2",
            "--cache-stats",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("run incremental dm build");
    let inc_stdout = String::from_utf8_lossy(&inc.stdout);
    let inc_stderr = String::from_utf8_lossy(&inc.stderr);
    assert!(
        inc.status.success(),
        "incremental build failed:\nstdout:\n{inc_stdout}\nstderr:\n{inc_stderr}"
    );

    // Parse `incremental=C/T cached` and assert C == T - 1 (exactly 1 fragment recompiled!)
    let marker = "incremental=";
    let pos = inc_stdout
        .find(marker)
        .unwrap_or_else(|| panic!("expected incremental stats in stdout:\n{inc_stdout}"));
    let rest = &inc_stdout[pos + marker.len()..];
    let frac = rest.split_whitespace().next().unwrap();
    let (cached_s, total_s) = frac.split_once('/').unwrap();
    let cached: usize = cached_s.parse().unwrap();
    let total: usize = total_s.parse().unwrap();
    assert!(total >= 5, "expected at least 5 function fragments, got {total}");
    assert_eq!(
        cached,
        total - 1,
        "editing ONLY 1 function must reuse {}/{total} fragments (got {cached}/{total}):\n{inc_stdout}",
        total - 1
    );

    let run2 = Command::new(&bin_path).output().expect("run v2");
    assert!(run2.status.success());
    assert_eq!(String::from_utf8_lossy(&run2.stdout).trim(), "152");
}

#[test]
fn smart_cache_cli_status_verify_repair_gc_and_clean() {
    let dir = TempDir::new("cache_cli");
    let cache_dir = dir.path().join(".dm-cache");
    let src_path = dir.path().join("hello.dm");
    let bin_path = dir.path().join("hello_bin");

    fs::write(
        &src_path,
        "module HelloCache\ndef add(a: Int64, b: Int64) -> Int64 = a + b\ndef main -> Int64\n  puts add(20, 22)\n  0\nend\n",
    )
    .unwrap();

    let build = Command::new(dm_bin())
        .current_dir(repo_root())
        .env("DM_CACHE_DIR", &cache_dir)
        .args([
            "build",
            "-O1",
            "-o",
            bin_path.to_str().unwrap(),
            src_path.to_str().unwrap(),
        ])
        .output()
        .expect("build");
    assert!(build.status.success());

    // 1. `dm cache status`
    let status = Command::new(dm_bin())
        .args(["cache", "status", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("dm cache status");
    let st_out = String::from_utf8_lossy(&status.stdout);
    assert!(status.status.success());
    assert!(st_out.contains("Schema version:    dm-inc-v1"), "{st_out}");
    assert!(st_out.contains("Object fragments:"), "{st_out}");

    // 2. `dm cache verify` passes on clean cache
    let verify_ok = Command::new(dm_bin())
        .args(["cache", "verify", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("dm cache verify");
    assert!(
        verify_ok.status.success(),
        "clean cache verify failed:\n{}\n{}",
        String::from_utf8_lossy(&verify_ok.stdout),
        String::from_utf8_lossy(&verify_ok.stderr)
    );

    // 3. Inject a corrupted `.o` and a stale-version `.meta`, confirm `verify` catches them,
    //    then confirm `verify --repair` removes them cleanly.
    let objs = cache_dir.join("objs");
    fs::write(objs.join("deadbeef.o"), b"CORRUPT_DATA").unwrap();
    fs::write(
        objs.join("deadbeef.meta"),
        "schema=dm-inc-v1\ncompiler_version=0.0.1-stale\ncompiler_fp=0:0:0\nllvm_version=1.0.0\nsize_bytes=12\n",
    )
    .unwrap();

    let verify_fail = Command::new(dm_bin())
        .args(["cache", "verify", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("dm cache verify fail");
    assert!(
        !verify_fail.status.success(),
        "expected verify to fail on stale/corrupt entry"
    );

    let repair = Command::new(dm_bin())
        .args([
            "cache",
            "verify",
            "--repair",
            "--dir",
            cache_dir.to_str().unwrap(),
        ])
        .output()
        .expect("dm cache verify --repair");
    assert!(repair.status.success());
    assert!(!objs.join("deadbeef.o").exists());

    // 4. `dm cache gc` & `dm cache clean`
    let gc = Command::new(dm_bin())
        .args(["cache", "gc", "--max-mb", "64", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("dm cache gc");
    assert!(gc.status.success());

    let clean = Command::new(dm_bin())
        .args(["cache", "clean", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("dm cache clean");
    assert!(clean.status.success());
    let st_after = Command::new(dm_bin())
        .args(["cache", "status", "--dir", cache_dir.to_str().unwrap()])
        .output()
        .expect("status after clean");
    assert!(
        String::from_utf8_lossy(&st_after.stdout).contains("Total size:        0 B"),
        "{}",
        String::from_utf8_lossy(&st_after.stdout)
    );
}

#[test]
fn online_watch_test_mode_runs_new_modified_and_dep_affected_tests() {
    let dir = TempDir::new("online_watch");
    let cache_dir = dir.path().join(".dm-cache");
    let lib_path = dir.path().join("math_lib.dm");
    let spec_path = dir.path().join("math_spec.dm");

    fs::write(
        &lib_path,
        "module MathLib\npub def add(a: Int64, b: Int64) -> Int64 = a + b\npub def sub(a: Int64, b: Int64) -> Int64 = a - b\npub def mul(a: Int64, b: Int64) -> Int64 = a * b\n",
    )
    .unwrap();

    let spec_v1 = r#"module MathWatchSpec
import std.test
import math_lib

describe "Math" do
  it "adds numbers" do
    expect(math_lib.add(2, 3)).to_eq(5)
  end

  it "subtracts numbers" do
    expect(math_lib.sub(10, 4)).to_eq(6)
  end
end
"#;
    fs::write(&spec_path, spec_v1).unwrap();

    let mut child = Command::new(dm_bin())
        .current_dir(repo_root())
        .env("DM_CACHE_DIR", &cache_dir)
        .env("NO_COLOR", "1")
        .args([
            "test",
            "--watch",
            "--watch-poll-ms",
            "50",
            "--watch-max-events",
            "3",
            dir.path().to_str().unwrap(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn dm test --watch");

    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut log = String::new();

    let wait_for = |reader: &mut BufReader<_>, log: &mut String, needle: &str| {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut line = String::new();
        while Instant::now() < deadline {
            line.clear();
            let n = reader.read_line(&mut line).unwrap_or(0);
            if n == 0 {
                break;
            }
            log.push_str(&line);
            if log.contains(needle) {
                return true;
            }
        }
        false
    };

    // Wait for initial full pass to finish and watch loop to become active
    assert!(
        wait_for(&mut reader, &mut log, "online test mode active"),
        "watch did not complete initial pass:\n{log}"
    );
    assert!(log.contains("test result: ok. 1 passed; 0 failed"), "{log}");

    // Event 1: Append a brand-new `it` test -> must detect ONLY the new test and run ONLY 1 example!
    std::thread::sleep(Duration::from_millis(80));
    let spec_v2 = r#"module MathWatchSpec
import std.test
import math_lib

describe "Math" do
  it "adds numbers" do
    expect(math_lib.add(2, 3)).to_eq(5)
  end

  it "subtracts numbers" do
    expect(math_lib.sub(10, 4)).to_eq(6)
  end

  it "multiplies numbers" do
    expect(math_lib.mul(3, 4)).to_eq(12)
  end
end
"#;
    fs::write(&spec_path, spec_v2).unwrap();
    assert!(
        wait_for(&mut reader, &mut log, "multiplies numbers"),
        "watch did not detect new test:\n{log}"
    );
    assert!(
        wait_for(&mut reader, &mut log, "1 examples, 1 passed, 0 failed, 0 pending, 2 filtered"),
        "expected ONLY the 1 new test to run (2 filtered):\n{log}"
    );

    // Event 2: Modify an existing `it` test -> must detect ONLY that modified test and run ONLY 1 example!
    std::thread::sleep(Duration::from_millis(80));
    let prev_len = log.len();
    let spec_v3 = spec_v2.replace("expect(math_lib.sub(10, 4)).to_eq(6)", "expect(math_lib.sub(20, 7)).to_eq(13)");
    fs::write(&spec_path, spec_v3).unwrap();
    assert!(
        wait_for(&mut reader, &mut log, "~ Math > subtracts numbers"),
        "watch did not detect modified test:\n{}",
        &log[prev_len..]
    );
    // Wait until the targeted run prints its summary after prev_len
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut line = String::new();
    while Instant::now() < deadline && !log[prev_len..].contains("1 examples, 1 passed, 0 failed, 0 pending, 2 filtered") {
        line.clear();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        log.push_str(&line);
    }
    assert!(
        log[prev_len..].contains("1 examples, 1 passed, 0 failed, 0 pending, 2 filtered"),
        "expected ONLY the 1 modified test to run:\n{}",
        &log[prev_len..]
    );

    // Event 3: Edit imported library `math_lib.dm` -> must re-run all 3 tests in `math_spec.dm`!
    std::thread::sleep(Duration::from_millis(80));
    let prev_len2 = log.len();
    fs::write(
        &lib_path,
        "module MathLib\npub def add(a: Int64, b: Int64) -> Int64 = (a + b) + 0\npub def sub(a: Int64, b: Int64) -> Int64 = a - b\npub def mul(a: Int64, b: Int64) -> Int64 = a * b\n",
    )
    .unwrap();
    assert!(
        wait_for(&mut reader, &mut log, "watch result: 1 passed; 0 failed"),
        "watch did not re-run affected spec after library edit:\n{}",
        &log[prev_len2..]
    );
    assert!(
        log[prev_len2..].contains("3 examples, 3 passed"),
        "expected all 3 examples to re-run when imported lib changed:\n{}",
        &log[prev_len2..]
    );

    let status = child.wait().expect("wait for watch exit");
    assert!(status.success(), "watch exited with non-zero status:\n{log}");
}
