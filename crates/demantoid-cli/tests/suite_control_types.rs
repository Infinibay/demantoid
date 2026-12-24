use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TestCaseDir {
    dir: PathBuf,
}

impl TestCaseDir {
    fn new(name: &str) -> Self {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("dm_ctrl_types_{name}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create test temp dir");
        Self { dir }
    }

    fn path(&self, file: &str) -> PathBuf {
        self.dir.join(file)
    }

    fn write(&self, file: &str, content: &str) -> PathBuf {
        let p = self.path(file);
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TestCaseDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

struct BuildArtifacts {
    _dir: TestCaseDir,
    stdout: String,
    unopt_ir: String,
    opt_ir: String,
    asm: String,
    bin_path: PathBuf,
}

impl BuildArtifacts {
    fn objdump_disasm(&self) -> String {
        let out = Command::new("llvm-objdump")
            .args(["-d", self.bin_path.to_str().unwrap()])
            .output()
            .expect("run llvm-objdump -d");
        assert!(
            out.status.success(),
            "llvm-objdump -d failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn nm_symbols(&self) -> String {
        let out = Command::new("nm")
            .arg(self.bin_path.to_str().unwrap())
            .output()
            .expect("run nm");
        assert!(
            out.status.success(),
            "nm failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

fn run_ok(name: &str, src: &str) -> String {
    let dir = TestCaseDir::new(name);
    let src_path = dir.write("main.dm", src);
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["run", src_path.to_str().unwrap()])
        .output()
        .expect("run dm run");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "dm run failed for `{name}`:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stdout
}

fn check_err(name: &str, src: &str) -> String {
    let dir = TestCaseDir::new(name);
    let src_path = dir.write("main.dm", src);
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["check", src_path.to_str().unwrap()])
        .output()
        .expect("run dm check");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        !out.status.success(),
        "expected dm check to FAIL for `{name}`, but it succeeded:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stderr
}

fn build_and_run(name: &str, src: &str, opt_flag: &str) -> BuildArtifacts {
    build_and_run_with_c(name, src, opt_flag, None)
}

fn build_and_run_with_c(
    name: &str,
    src: &str,
    opt_flag: &str,
    c_src: Option<(&str, &str)>,
) -> BuildArtifacts {
    let dir = TestCaseDir::new(name);
    let src_path = dir.write("main.dm", src);
    let unopt_ll = dir.path("unopt.ll");
    let opt_ll = dir.path("opt.ll");
    let asm_s = dir.path("out.s");
    let bin_path = dir.path("app_bin");

    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root()).args([
        "build",
        opt_flag,
        src_path.to_str().unwrap(),
        "--emit-llvm-unopt",
        unopt_ll.to_str().unwrap(),
        "--emit-llvm",
        opt_ll.to_str().unwrap(),
        "--emit-asm",
        asm_s.to_str().unwrap(),
        "-o",
        bin_path.to_str().unwrap(),
    ]);
    if let Some((cname, cbody)) = c_src {
        let c_path = dir.write(cname, cbody);
        cmd.args(["--c-src", c_path.to_str().unwrap()]);
    }

    let build = cmd.output().expect("run dm build");
    let b_stdout = String::from_utf8_lossy(&build.stdout);
    let b_stderr = String::from_utf8_lossy(&build.stderr);
    assert!(
        build.status.success(),
        "dm build {opt_flag} failed for `{name}`:\nstdout:\n{b_stdout}\nstderr:\n{b_stderr}"
    );

    let unopt_ir = fs::read_to_string(&unopt_ll).expect("read unopt.ll");
    let opt_ir = fs::read_to_string(&opt_ll).expect("read opt.ll");
    let asm = fs::read_to_string(&asm_s).expect("read out.s");

    let run = Command::new(&bin_path).output().expect("run compiled binary");
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(
        run.status.success(),
        "compiled binary failed for `{name}` (exit={:?}):\nstdout:\n{stdout}\nstderr:\n{stderr}",
        run.status.code()
    );

    BuildArtifacts {
        _dir: dir,
        stdout,
        unopt_ir,
        opt_ir,
        asm,
        bin_path,
    }
}

/// Extracts the LLVM IR body of the first function whose header contains `sym_substr`.
fn extract_ir_fn(ir: &str, sym_substr: &str) -> String {
    let mut collecting = false;
    let mut out = String::new();
    for line in ir.lines() {
        if !collecting {
            if line.starts_with("define ") && line.contains(sym_substr) {
                collecting = true;
                out.push_str(line);
                out.push('\n');
            }
        } else {
            out.push_str(line);
            out.push('\n');
            if line.trim() == "}" {
                break;
            }
        }
    }
    assert!(
        !out.is_empty(),
        "could not find LLVM IR function containing `{sym_substr}`"
    );
    out
}

/// Extracts the disassembled function block from `llvm-objdump -d` whose header contains `sym_substr`.
fn extract_objdump_fn(disasm: &str, sym_substr: &str) -> String {
    let mut collecting = false;
    let mut out = String::new();
    for line in disasm.lines() {
        if !collecting {
            if line.contains('<') && line.contains(">:") && line.contains(sym_substr) {
                collecting = true;
                out.push_str(line);
                out.push('\n');
            }
        } else {
            if line.contains('<') && line.contains(">:") && !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            out.push_str(line);
            out.push('\n');
        }
    }
    assert!(
        !out.is_empty(),
        "could not find disassembled symbol containing `{sym_substr}` in objdump output"
    );
    out
}

/// Checks whether an x86_64 disassembly snippet references a memory displacement of `offset` bytes
/// (matching AT&T `0x8(%reg)` / `8(%reg)` or Intel `+ 0x8]` / `+ 8]`).
fn has_x86_displacement(fn_disasm: &str, offset: usize) -> bool {
    let hex = format!("0x{offset:x}");
    let dec = format!("{offset}");
    fn_disasm.lines().any(|line| {
        line.contains(&format!("{hex}(%"))
            || line.contains(&format!(" {dec}(%"))
            || line.contains(&format!(",{dec}(%"))
            || line.contains(&format!("\t{dec}(%"))
            || line.contains(&format!("+ {hex}]"))
            || line.contains(&format!("+ {dec}]"))
    })
}

#[allow(dead_code)]
fn _keep_path_import(_p: &Path) {}

// ============================================================================
// SECTION 1: CONTROL FLOW (22 TESTS)
// ============================================================================

#[test]
fn cf_01_if_elsif_else_expression_and_sibling_scoping() {
    let out = run_ok(
        "cf_01",
        r#"module Cf01
def classify(n: Int64) -> String
  if n < 0
    tag = -n
    "neg:#{tag}"
  elsif n == 0
    tag = "zero"
    tag
  elsif n < 10
    tag = n * 10
    "small:#{tag}"
  else
    tag = n + 100
    "big:#{tag}"
  end
end

def main -> Int64
  assert classify(-7) == "neg:7"
  assert classify(0) == "zero"
  assert classify(4) == "small:40"
  assert classify(25) == "big:125"
  # Inline if-then-else expression
  v = if 3 < 5 then 111 else 222 end
  assert v == 111
  puts "CF01_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF01_OK");
}

#[test]
fn cf_02_unless_postfix_and_negated_branch() {
    let out = run_ok(
        "cf_02",
        r#"module Cf02
def check_unless(flag: Bool) -> Int64
  acc = 0
  acc += 10 unless flag
  return acc + 5 unless flag
  acc + 99
end

def main -> Int64
  assert check_unless(false) == 15
  assert check_unless(true) == 99

  # Postfix unless on loop control and assignments
  kept = 0
  for i in 1..10
    break unless i <= 6
    next unless i % 2 == 1
    kept += i
  end
  # 1 + 3 + 5 = 9
  assert kept == 9
  puts "CF02_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF02_OK");
}

#[test]
fn cf_03_postfix_if_unless_return_and_mutations() {
    let out = run_ok(
        "cf_03",
        r#"module Cf03
def guarded_div(a: Int64, b: Int64) -> Int64
  return -1 if b == 0
  return -2 unless a >= 0
  a / b
end

def main -> Int64
  assert guarded_div(10, 0) == -1
  assert guarded_div(-5, 2) == -2
  assert guarded_div(20, 4) == 5

  score = 0
  score += 10 if 2 + 2 == 4
  score += 100 if 2 + 2 == 5
  score += 7 unless 1 > 2
  score += 100 unless 1 < 2
  assert score == 17
  puts "CF03_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF03_OK");
}

#[test]
fn cf_04_postfix_break_if_and_next_unless_in_loops() {
    let out = run_ok(
        "cf_04",
        r#"module Cf04
def main -> Int64
  # Sum even numbers in 1..20 stopping when i > 10
  sum = 0
  for i in 1..20
    break if i > 10
    next unless i % 2 == 0
    sum += i
  end
  # 2 + 4 + 6 + 8 + 10 = 30
  assert sum == 30

  # Verify `break unless` and `next if` inside while
  wsum = 0
  k = 0
  while k < 100
    k += 1
    break unless k <= 8
    next if k % 3 == 0
    wsum += k
  end
  # 1+2+4+5+7+8 = 27
  assert wsum == 27
  puts "CF04_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF04_OK");
}

#[test]
fn cf_05_ternary_nested_and_short_circuit() {
    let out = run_ok(
        "cf_05",
        r#"module Cf05
def bump(mut counter: Int64, val: Int64) -> Int64
  counter += 1
  val
end

def sign_label(x: Int64) -> Int64
  x < 0 ? -1 : x == 0 ? 0 : 1
end

def main -> Int64
  assert sign_label(-42) == -1
  assert sign_label(0) == 0
  assert sign_label(99) == 1

  # Short-circuit: untaken ternary branch must not execute side effects
  calls = 0
  r1 = true ? bump(mut calls, 10) : bump(mut calls, 20)
  assert r1 == 10 && calls == 1
  r2 = false ? bump(mut calls, 30) : bump(mut calls, 40)
  assert r2 == 40 && calls == 2
  puts "CF05_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF05_OK");
}

#[test]
fn cf_06_chained_comparisons_and_membership() {
    let out = run_ok(
        "cf_06",
        r#"module Cf06
def main -> Int64
  x = 5
  assert 0 <= x <= 10
  assert 0 < x < 6
  assert !(0 < x < 5)
  assert !(6 <= x <= 10)

  # Membership over ranges (inclusive vs exclusive), tuples, arrays, strings
  assert 9 in 0..9
  assert 9 in 0..=9
  assert 9 not in 0...9
  assert 8 in 0...9
  assert 6 in (4, 6, 9, 11)
  assert 5 not in (4, 6, 9, 11)

  arr = [10, 20, 30, 40]
  assert 30 in arr
  assert 35 not in arr
  assert "mant" in "demantoid"
  assert "xyz" not in "demantoid"
  puts "CF06_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF06_OK");
}

#[test]
fn cf_07_while_and_infinite_while_true_with_break() {
    let out = run_ok(
        "cf_07",
        r#"module Cf07
def collatz_steps(start: Int64) -> Int64
  n = start
  steps = 0
  while true
    break if n == 1
    if n % 2 == 0
      n = n / 2
    else
      n = 3 * n + 1
    end
    steps += 1
  end
  steps
end

def main -> Int64
  assert collatz_steps(1) == 0
  assert collatz_steps(6) == 8
  assert collatz_steps(27) == 111

  # Standard countdown while
  acc = 1
  k = 5
  while k > 1
    acc *= k
    k -= 1
  end
  assert acc == 120
  puts "CF07_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF07_OK");
}

#[test]
fn cf_08_for_range_inclusive_dot_dot_and_dot_dot_eq() {
    let out = run_ok(
        "cf_08",
        r#"module Cf08
def main -> Int64
  # a..b is inclusive [a, b]
  s1 = 0
  c1 = 0
  for i in 1..5
    s1 += i
    c1 += 1
  end
  assert c1 == 5 && s1 == 15

  # a..=b is also inclusive [a, b]
  s2 = 0
  c2 = 0
  for i in 1..=5
    s2 += i
    c2 += 1
  end
  assert c2 == 5 && s2 == 15

  # Single-element inclusive range
  single = 0
  for i in 7..7
    single += i
  end
  assert single == 7

  # Empty descending inclusive range
  empty_cnt = 0
  for i in 5..4
    empty_cnt += 1
  end
  assert empty_cnt == 0

  # Negative inclusive range
  neg_sum = 0
  for i in -3..=1
    neg_sum += i
  end
  # -3 - 2 - 1 + 0 + 1 = -5
  assert neg_sum == -5

  # Inclusive range ending at UInt8::MAX (255) must terminate without wraparound!
  u8_cnt = 0
  u8_sum: UInt64 = 0_u64
  for b in 252_u8..=255_u8
    u8_cnt += 1
    u8_sum += b.to_u64
  end
  # 252 + 253 + 254 + 255 = 1014
  assert u8_cnt == 4 && u8_sum == 1014_u64
  puts "CF08_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF08_OK");
}

#[test]
fn cf_09_for_range_exclusive_dot_dot_dot_exact_off_by_one() {
    let out = run_ok(
        "cf_09",
        r#"module Cf09
def main -> Int64
  # a...b is exclusive [a, b): 0...5 MUST visit 0,1,2,3,4 (NOT 5!)
  sum = 0
  cnt = 0
  last = -999
  for i in 0...5
    sum += i
    cnt += 1
    last = i
  end
  assert cnt == 5 && sum == 10 && last == 4

  # Contrast with inclusive 0..5 which visits 0,1,2,3,4,5
  inc_cnt = 0
  inc_sum = 0
  for i in 0..5
    inc_cnt += 1
    inc_sum += i
  end
  assert inc_cnt == 6 && inc_sum == 15
  assert inc_sum - sum == 5

  # Degenerate exclusive ranges: 5...5 and 5...4 must execute 0 times
  zero1 = 0
  for i in 5...5
    zero1 += 1
  end
  assert zero1 == 0

  zero2 = 0
  for i in 5...4
    zero2 += 1
  end
  assert zero2 == 0

  # Negative exclusive range -3...2 => -3, -2, -1, 0, 1 (sum = -5, cnt = 5)
  nsum = 0
  ncnt = 0
  for i in -3...2
    nsum += i
    ncnt += 1
  end
  assert ncnt == 5 && nsum == -5
  puts "CF09_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF09_OK");
}

#[test]
fn cf_10_for_in_array_fixed_array_and_string_bytes() {
    let out = run_ok(
        "cf_10",
        r#"module Cf10
def main -> Int64
  arr = [10, 20, 30, 40]
  asum = 0
  for x in arr
    asum += x
  end
  assert asum == 100

  fa: FixedArray[Int64, 4] = FixedArray.filled(0)
  fa[0] = 3
  fa[1] = 6
  fa[2] = 9
  fa[3] = 12
  fsum = 0
  for x in fa
    fsum += x
  end
  assert fsum == 30

  # Byte iteration over string
  bsum: UInt64 = 0_u64
  bcnt = 0
  for ch in "ABC"
    bsum += ch.to_u64
    bcnt += 1
  end
  # 'A'(65) + 'B'(66) + 'C'(67) = 198
  assert bcnt == 3 && bsum == 198_u64
  puts "CF10_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF10_OK");
}

#[test]
fn cf_11_for_tuple_destructuring_in_map_and_zip_and_enumerate() {
    let out = run_ok(
        "cf_11",
        r#"module Cf11
import std.col.map
import std.col.iter

def main -> Int64
  m = { "alpha" => 10, "beta" => 25, "gamma" => 65 }
  total_v = 0
  total_klen: UInt64 = 0_u64
  entries = 0
  for (k, v) in m
    total_klen += k.size
    total_v += v
    entries += 1
  end
  # len("alpha")=5 + len("beta")=4 + len("gamma")=5 = 14
  assert entries == 3 && total_v == 100 && total_klen == 14_u64

  # Zip iterator tuple destructuring
  dot = 0
  for (a, b) in iter.zip_iter(iter.range_iter(1, 5), iter.range_iter(10, 14))
    dot += a * b
  end
  # 1*10 + 2*11 + 3*12 + 4*13 = 10+22+36+52 = 120
  assert dot == 120

  # Enumerate iterator tuple destructuring
  esum = 0
  for (idx, val) in iter.range_iter(50, 54).enumerate
    esum += idx * 100 + val
  end
  # (0+50)+(100+51)+(200+52)+(300+53) = 806
  assert esum == 806
  puts "CF11_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF11_OK");
}

#[test]
fn cf_12_nested_loops_break_and_next_isolation() {
    let out = run_ok(
        "cf_12",
        r#"module Cf12
def main -> Int64
  # 2-level nested loops: inner break and next must never break/skip outer loop
  outer_runs = 0
  pairs = 0
  for i in 1..4
    outer_runs += 1
    for j in 1..10
      next if j % 2 == 0
      break if j > 5
      pairs += i * j
    end
  end
  # Inner j visited: 1, 3, 5 (sum = 9). Outer i: 1+2+3+4 = 10. Total = 90.
  assert outer_runs == 4 && pairs == 90

  # 3-level nested while/for combination
  total = 0
  a = 0
  while a < 3
    a += 1
    for b in 0...3
      next if b == 1
      c = 0
      while c < 5
        c += 1
        break if c == 3
        total += 1
      end
    end
  end
  # a in {1,2,3} (3) * b in {0,2} (2) * c in {1,2} (2) = 12
  assert total == 12
  puts "CF12_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF12_OK");
}

#[test]
fn cf_13_or_break_and_or_next_on_option_and_result() {
    let out = run_ok(
        "cf_13",
        r#"module Cf13
def maybe_val(i: Int64) -> Option[Int64]
  if i == 3
    None
  else
    Some(i * 10)
  end
end

def maybe_ok(i: Int64) -> Result[Int64, Int64]
  if i % 2 == 0
    Ok(i)
  else
    Err(-i)
  end
end

def main -> Int64
  # Option `or break`: stops at i == 3
  sum1 = 0
  for i in 1..6
    v = maybe_val(i) or break
    sum1 += v
  end
  # i=1 -> 10, i=2 -> 20, i=3 -> break => 30
  assert sum1 == 30

  # Option `or next`: skips i == 3
  sum2 = 0
  for i in 1..5
    v = maybe_val(i) or next
    sum2 += v
  end
  # 10 + 20 + 40 + 50 = 120
  assert sum2 == 120

  # Result `or next` and `or break`
  even_sum = 0
  for i in 1..6
    v = maybe_ok(i) or next
    even_sum += v
  end
  # 2 + 4 + 6 = 12
  assert even_sum == 12

  stop_sum = 0
  for i in 2..6
    v = maybe_ok(i) or break
    stop_sum += v
  end
  # i=2 -> Ok(2), i=3 -> Err(-3) -> break => 2
  assert stop_sum == 2
  puts "CF13_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF13_OK");
}

#[test]
fn cf_14_or_return_or_fallback_and_or_do_block() {
    let out = run_ok(
        "cf_14",
        r#"module Cf14
def double_opt(opt: Option[Int64]) -> Int64
  v = opt or return -100
  v * 2
end

def check_res_or_ret(r: Result[Int64, StrView]) -> Result[Int64, StrView]
  v = r or return Err("propagated")
  Ok(v + 5)
end

def fallback_do(opt: Option[Int64], mult: Int64) -> Int64
  v = opt or do
    base = 7
    base * mult
  end
  v + 1
end

def early_return_do(opt: Option[Int64]) -> Int64
  v = opt or do
    return -77
  end
  v * 10
end

def main -> Int64
  assert double_opt(Some(21)) == 42
  assert double_opt(None) == -100

  r1 = check_res_or_ret(Ok(10))
  assert r1.ok? && r1.unwrap == 15
  r2 = check_res_or_ret(Err("boom"))
  assert r2.err?

  # Value fallback `or expr`
  x: Option[Int64] = None
  y: Option[Int64] = Some(9)
  vx = x or 55
  vy = y or 55
  assert vx == 55
  assert vy == 9

  assert fallback_do(Some(10), 3) == 11
  assert fallback_do(None, 3) == 22
  assert early_return_do(Some(4)) == 40
  assert early_return_do(None) == -77
  puts "CF14_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF14_OK");
}

#[test]
fn cf_15_try_result_error_propagation_chain() {
    let out = run_ok(
        "cf_15",
        r#"module Cf15
enum MathErr = DivZero | Negative | TooLarge

def safe_div(a: Int64, b: Int64) -> Result[Int64, MathErr]
  return Err(MathErr::DivZero) if b == 0
  Ok(a / b)
end

def require_nonneg(x: Int64) -> Result[Int64, MathErr]
  return Err(MathErr::Negative) if x < 0
  Ok(x)
end

def require_small(x: Int64) -> Result[Int64, MathErr]
  return Err(MathErr::TooLarge) if x > 100
  Ok(x)
end

def pipeline(a: Int64, b: Int64, bonus: Int64) -> Result[Int64, MathErr]
  q = try safe_div(a, b)
  nn = try require_nonneg(q)
  sm = try require_small(nn + bonus)
  Ok(sm * 2)
end

def err_code(r: Result[Int64, MathErr]) -> Int64
  match r
  when Ok(v) then v
  when Err(e)
    match e
    when MathErr::DivZero then -1
    when MathErr::Negative then -2
    when MathErr::TooLarge then -3
    end
  end
end

def main -> Int64
  assert err_code(pipeline(80, 4, 5)) == 50
  assert err_code(pipeline(80, 0, 5)) == -1
  assert err_code(pipeline(-80, 4, 5)) == -2
  assert err_code(pipeline(400, 2, 1)) == -3
  puts "CF15_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF15_OK");
}

#[test]
fn cf_16_option_coalesce_narrowing_and_if_let() {
    let out = run_ok(
        "cf_16",
        r#"module Cf16
struct Profile
  age: Int64
  tag: String
end

def side_default(mut calls: Int64) -> Int64
  calls += 1
  999
end

def narrow_early(o: Option[Int64]) -> Int64
  return -1 if o == nil
  o + 10
end

def narrow_branch(o: Option[Int64]) -> Int64
  if o != nil
    o * 3
  else
    0
  end
end

def main -> Int64
  # Lazy ?? must not evaluate RHS when Some
  calls = 0
  a: Option[Int64] = Some(12)
  b: Option[Int64] = None
  va = a ?? side_default(mut calls)
  assert va == 12 && calls == 0
  vb = b ?? side_default(mut calls)
  assert vb == 999 && calls == 1

  # ??= only initializes when None
  slot: Option[Int64] = None
  slot ??= 42
  slot ??= 88
  assert slot.unwrap == 42

  # if v = opt binding
  got = 0
  if v = a
    got = v + 1
  end
  assert got == 13
  if v = b
    got = v
  else
    got = -5
  end
  assert got == -5

  # Safe navigation ?.
  p_some: Option[Profile] = Some(Profile.new(age: 31, tag: "dev"))
  p_none: Option[Profile] = None
  age1 = p_some?.age ?? 0
  age2 = p_none?.age ?? 0
  assert age1 == 31
  assert age2 == 0

  # Control-flow narrowing
  assert narrow_early(Some(7)) == 17
  assert narrow_early(None) == -1
  assert narrow_branch(Some(8)) == 24
  assert narrow_branch(None) == 0
  puts "CF16_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF16_OK");
}

#[test]
fn cf_17_pipeline_and_parallel_multi_assign_swap() {
    let out = run_ok(
        "cf_17",
        r#"module Cf17
def add3(x: Int64) -> Int64 = x + 3
def mul4(x: Int64) -> Int64 = x * 4
def sub5(x: Int64) -> Int64 = x - 5

def main -> Int64
  res = 10 |> add3 |> mul4 |> sub5
  # ((10 + 3) * 4) - 5 = 47
  assert res == 47

  # Parallel Fibonacci step
  f0 = 0
  f1 = 1
  for _ in 0...10
    f0, f1 = f1, f0 + f1
  end
  assert f0 == 55 && f1 == 89

  # Parallel swap of scalars, strings, and array elements
  a = "first"
  b = "second"
  a, b = b, a
  assert a == "second" && b == "first"

  nums = [10, 20, 30, 40]
  nums[0], nums[3] = nums[3], nums[0]
  nums[1], nums[2] = nums[2], nums[1]
  assert nums[0] == 40 && nums[1] == 30 && nums[2] == 20 && nums[3] == 10
  puts "CF17_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CF17_OK");
}

#[test]
fn cf_18_defer_lifo_order_normal_return_and_ir() {
    let art = build_and_run(
        "cf_18",
        r#"module Cf18
pub def run_defers -> Int64
  puts "body:start"
  defer { puts "defer:1" }
  defer { puts "defer:2" }
  defer do
    puts "defer:3a"
    puts "defer:3b"
  end
  puts "body:end"
  42
end

def main -> Int64
  r = run_defers
  assert r == 42
  puts "after:#{r}"
  0
end
"#,
        "-O0",
    );
    let lines: Vec<&str> = art.stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            "body:start",
            "body:end",
            "defer:3a",
            "defer:3b",
            "defer:2",
            "defer:1",
            "after:42",
        ]
    );
    let fn_ir = extract_ir_fn(&art.unopt_ir, "run_defers");
    assert!(
        fn_ir.contains("defer_run") && fn_ir.contains("defer_skip"),
        "expected dynamic defer activation blocks in unopt IR:\n{fn_ir}"
    );
}

#[test]
fn cf_19_defer_lifo_on_early_return_and_try_err() {
    let out = run_ok(
        "cf_19",
        r#"module Cf19
def fail_if_zero(x: Int64) -> Result[Int64, StrView]
  return Err("zero") if x == 0
  Ok(100 / x)
end

def early_ret_demo(stop_early: Bool) -> Int64
  defer { puts "early:d1" }
  defer { puts "early:d2" }
  if stop_early
    puts "early:returning"
    return 11
  end
  defer { puts "early:d3_unreached_if_early" }
  puts "early:normal"
  22
end

def try_defer_demo(x: Int64) -> Result[Int64, StrView]
  defer { puts "try:d1" }
  v = try fail_if_zero(x)
  defer { puts "try:d2" }
  Ok(v + 1)
end

def main -> Int64
  assert early_ret_demo(true) == 11
  assert early_ret_demo(false) == 22
  r1 = try_defer_demo(0)
  assert r1.err?
  r2 = try_defer_demo(5)
  assert r2.ok? && r2.unwrap == 21
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "early:returning",
            "early:d2",
            "early:d1",
            "early:normal",
            "early:d3_unreached_if_early",
            "early:d2",
            "early:d1",
            "try:d1",
            "try:d2",
            "try:d1",
        ]
    );
}

#[test]
fn cf_20_defer_conditional_branch_and_nested_scopes_with_drop() {
    let out = run_ok(
        "cf_20",
        r#"module Cf20
struct Scoped
  label: String
end

impl Drop for Scoped
  def drop!
    puts "drop:#{@label}"
  end
end

def cond_defer(enter_branch: Bool) -> Int64
  _outer = Scoped.new(label: "outer")
  defer { puts "defer:outer" }
  if enter_branch
    _inner = Scoped.new(label: "inner")
    defer { puts "defer:branch" }
    puts "in_branch"
  end
  puts "after_if"
  0
end

def main -> Int64
  cond_defer(false)
  puts "---"
  cond_defer(true)
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "after_if",
            "defer:outer",
            "drop:outer",
            "---",
            "in_branch",
            "drop:inner",
            "after_if",
            "defer:branch",
            "defer:outer",
            "drop:outer",
        ]
    );
}

#[test]
fn cf_21_for_bit_ones_and_saturating_do_ir() {
    let art = build_and_run(
        "cf_21",
        r#"module Cf21
pub def sat_add_u8(a: UInt8, b: UInt8) -> UInt8
  saturating do
    a + b
  end
end

pub def sat_sub_u8(a: UInt8, b: UInt8) -> UInt8
  saturating do
    a - b
  end
end

pub def sum_set_bits(mask: UInt64) -> UInt64
  acc: UInt64 = 0_u64
  for bit in mask.ones
    acc += bit
  end
  acc
end

def main -> Int64
  assert sat_add_u8(200_u8, 100_u8) == 255_u8
  assert sat_add_u8(10_u8, 20_u8) == 30_u8
  assert sat_sub_u8(10_u8, 50_u8) == 0_u8
  assert sat_sub_u8(50_u8, 12_u8) == 38_u8

  # Bits 0, 3, 7, 15 => 0 + 3 + 7 + 15 = 25
  mask: UInt64 = (1_u64 << 0) | (1_u64 << 3) | (1_u64 << 7) | (1_u64 << 15)
  assert sum_set_bits(mask) == 25_u64
  assert sum_set_bits(0_u64) == 0_u64
  puts "CF21_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "CF21_OK");
    assert!(
        art.unopt_ir.contains("@llvm.uadd.sat.i8"),
        "expected @llvm.uadd.sat.i8 in unopt IR"
    );
    assert!(
        art.unopt_ir.contains("@llvm.usub.sat.i8"),
        "expected @llvm.usub.sat.i8 in unopt IR"
    );
    assert!(
        art.unopt_ir.contains("@llvm.cttz.i64"),
        "expected @llvm.cttz.i64 for mask.ones in unopt IR"
    );
}

#[test]
fn cf_22_ir_branch_lowering_and_o2_constant_branch_folding() {
    let art = build_and_run(
        "cf_22",
        r#"module Cf22
#[target_feature("sse2")]
pub def branch_select(cond: Bool, a: Int64, b: Int64) -> Int64
  if cond
    a + 7
  else
    b + 13
  end
end

#[target_feature("sse2")]
pub def const_fold_branch(x: Int64) -> Int64
  if 10 > 2
    x * 3
  else
    x * 999
  end
end

def main -> Int64
  assert branch_select(true, 5, 6) == 12
  assert branch_select(false, 5, 6) == 19
  assert const_fold_branch(14) == 42
  assert const_fold_branch(7) == 21
  puts "CF22_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "CF22_OK");
    let unopt_br = extract_ir_fn(&art.unopt_ir, "branch_select");
    assert!(
        unopt_br.contains("br i1 "),
        "expected conditional branch in unopt IR:\n{unopt_br}"
    );
    let opt_fold = extract_ir_fn(&art.opt_ir, "const_fold_branch");
    assert!(
        !opt_fold.contains("999"),
        "expected dead branch (* 999) folded away at -O2:\n{opt_fold}"
    );
}

// ============================================================================
// SECTION 2: PATTERN MATCHING & DESTRUCTURING (20 TESTS)
// ============================================================================

#[test]
fn pat_23_match_and_case_integer_literals_negative_and_wildcard() {
    let out = run_ok(
        "pat_23",
        r#"module Pat23
def decode_match(n: Int64) -> Int64
  match n
  when -10 then 100
  when -1 then 101
  when 0 then 102
  when 1 then 103
  when 42 then 142
  when _ then -999
  end
end

def decode_case(n: Int64) -> StrView
  case n
  when -5 then "neg5"
  when 0 then "zero"
  when 7 then "seven"
  when _ then "other"
  end
end

def main -> Int64
  assert decode_match(-10) == 100
  assert decode_match(-1) == 101
  assert decode_match(0) == 102
  assert decode_match(1) == 103
  assert decode_match(42) == 142
  assert decode_match(999) == -999

  assert decode_case(-5) == "neg5"
  assert decode_case(0) == "zero"
  assert decode_case(7) == "seven"
  assert decode_case(8) == "other"
  puts "PAT23_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT23_OK");
}

#[test]
fn pat_24_match_range_inclusive_and_exclusive_boundaries() {
    let out = run_ok(
        "pat_24",
        r#"module Pat24
def bucket(x: Int64) -> Int64
  match x
  when -10..-1 then 1
  when 0..9 then 2
  when 10..=19 then 3
  when 20...30 then 4
  when _ then 0
  end
end

def main -> Int64
  assert bucket(-11) == 0
  assert bucket(-10) == 1
  assert bucket(-1) == 1
  assert bucket(0) == 2
  assert bucket(9) == 2
  assert bucket(10) == 3
  assert bucket(19) == 3
  assert bucket(20) == 4
  assert bucket(29) == 4
  # Exact exclusive upper bound: 30 MUST NOT match 20...30!
  assert bucket(30) == 0
  puts "PAT24_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT24_OK");
}

#[test]
fn pat_25_match_or_multi_patterns_and_ranges() {
    let out = run_ok(
        "pat_25",
        r#"module Pat25
def days_in_month(m: Int64) -> Int64
  case m
  when 4, 6, 9, 11 then 30
  when 2 then 28
  when 1, 3, 5, 7, 8, 10, 12 then 31
  when _ then 0
  end
end

def digit_class(c: Int64) -> Int64
  match c
  when 0, 2, 4, 6, 8 then 2
  when 1, 3, 5, 7, 9 then 1
  when 10..20, 30..40 then 3
  when _ then 0
  end
end

def main -> Int64
  assert days_in_month(1) == 31 && days_in_month(2) == 28
  assert days_in_month(4) == 30 && days_in_month(6) == 30
  assert days_in_month(9) == 30 && days_in_month(11) == 30
  assert days_in_month(12) == 31 && days_in_month(13) == 0

  assert digit_class(4) == 2 && digit_class(7) == 1
  assert digit_class(15) == 3 && digit_class(35) == 3 && digit_class(25) == 0
  puts "PAT25_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT25_OK");
}

#[test]
fn pat_26_match_variable_binding_and_guarded_dispatch() {
    let out = run_ok(
        "pat_26",
        r#"module Pat26
def guarded_classify(x: Int64, threshold: Int64) -> Int64
  match x
  when 0 then 0
  when n
    return n * 100 if n > threshold
    return -n if n < 0
    n + 1
  end
end

def main -> Int64
  assert guarded_classify(0, 10) == 0
  assert guarded_classify(25, 10) == 2500
  assert guarded_classify(-8, 10) == 8
  assert guarded_classify(5, 10) == 6
  puts "PAT26_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT26_OK");
}

#[test]
fn pat_27_dense_integer_match_switch_lowering_in_ir_and_objdump() {
    let art = build_and_run(
        "pat_27",
        r#"module Pat27
#[target_feature("sse2")]
pub def dense_dispatch(op: Int64, x: Int64) -> Int64
  match op
  when 0 then x + 11
  when 1 then x * 3 + 7
  when 2 then x - 19
  when 3 then (x ^ 0x55) + 2
  when 4 then x * x + 1
  when 5 then (x << 2) + 5
  when 6 then x * 7 - 3
  when 7 then (x >> 1) + 41
  when 8 then x * 13 + 9
  when 9 then (x & 0xFF) * 5
  when _ then -1
  end
end

def main -> Int64
  # Call with varying x values so IPSCCP keeps `x` dynamic and LLVM emits a real `switch i64`
  assert dense_dispatch(0, 10) == 21
  assert dense_dispatch(1, 12) == 43
  assert dense_dispatch(2, 30) == 11
  assert dense_dispatch(3, 10) == 97
  assert dense_dispatch(4, 9) == 82
  assert dense_dispatch(5, 7) == 33
  assert dense_dispatch(6, 11) == 74
  assert dense_dispatch(7, 14) == 48
  assert dense_dispatch(8, 5) == 74
  assert dense_dispatch(9, 10) == 50
  assert dense_dispatch(10, 10) == -1
  assert dense_dispatch(-1, 10) == -1
  puts "PAT27_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "PAT27_OK");
    assert!(
        art.asm.contains("dense_dispatch"),
        "expected dense_dispatch in emitted assembly"
    );

    let opt_fn = extract_ir_fn(&art.opt_ir, "dense_dispatch");
    assert!(
        opt_fn.contains("switch i64 "),
        "expected LLVM -O2 to lower dense 10-arm match to `switch i64`:\n{opt_fn}"
    );

    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "dense_dispatch");
    assert!(
        fn_asm.contains("jmp") || fn_asm.contains("ja") || fn_asm.contains("cmp"),
        "expected jump-table or range-checked switch dispatch in x86_64 disassembly:\n{fn_asm}"
    );
}

#[test]
fn pat_28_match_char_bool_and_string_literals() {
    let out = run_ok(
        "pat_28",
        r#"module Pat28
def char_kind(c: Char) -> Int64
  match c
  when 'a', 'e', 'i', 'o', 'u' then 1
  when '0'..'9' then 2
  when _ then 0
  end
end

def bool_code(b: Bool) -> Int64
  match b
  when true then 10
  when false then 20
  end
end

def http_code(method: StrView) -> Int64
  match method
  when "GET" then 1
  when "POST" then 2
  when "PUT", "PATCH" then 3
  when "DELETE" then 4
  when _ then 0
  end
end

def main -> Int64
  assert char_kind('e') == 1 && char_kind('7') == 2 && char_kind('z') == 0
  assert bool_code(true) == 10 && bool_code(false) == 20
  assert http_code("GET") == 1
  assert http_code("POST") == 2
  assert http_code("PATCH") == 3
  assert http_code("DELETE") == 4
  assert http_code("HEAD") == 0
  puts "PAT28_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT28_OK");
}

#[test]
fn pat_29_match_unit_enum_ir_i32_and_switch() {
    let art = build_and_run(
        "pat_29",
        r#"module Pat29
enum Color = Red | Green | Blue | Yellow | Purple | Cyan

#[target_feature("sse2")]
pub def color_weight(c: Color, scale: Int64) -> Int64
  match c
  when Color::Red then scale * 2 + 1
  when Color::Green then scale * 3 + 5
  when Color::Blue then scale * 5 + 9
  when Color::Yellow then scale * 7 + 13
  when Color::Purple then scale * 11 + 17
  when Color::Cyan then scale * 13 + 21
  end
end

def main -> Int64
  assert color_weight(Color::Red, 10) == 21
  assert color_weight(Color::Green, 11) == 38
  assert color_weight(Color::Blue, 12) == 69
  assert color_weight(Color::Yellow, 13) == 104
  assert color_weight(Color::Purple, 14) == 171
  assert color_weight(Color::Cyan, 15) == 216
  puts "PAT29_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "PAT29_OK");
    let unopt_fn = extract_ir_fn(&art.unopt_ir, "color_weight");
    assert!(
        unopt_fn.contains("i32 %arg_c") || unopt_fn.contains("icmp eq i32"),
        "expected i32 unit enum discriminant in unopt IR:\n{unopt_fn}"
    );
    let opt_fn = extract_ir_fn(&art.opt_ir, "color_weight");
    assert!(
        opt_fn.contains("switch i32 ") || opt_fn.contains("@switch.table."),
        "expected `switch i32` or `@switch.table` lowering in -O2 IR:\n{opt_fn}"
    );
}

#[test]
fn pat_30_match_option_some_none_nil_scalars_and_aggregates() {
    let out = run_ok(
        "pat_30",
        r##"module Pat30
struct Item
  id: Int64
  name: String
end

def match_opt_int(o: Option[Int64]) -> Int64
  match o
  when Some(0) then 100
  when Some(v) then v * 2
  when None then -1
  end
end

def match_opt_nil(o: Option[Int64]) -> Int64
  match o
  when nil then -5
  when Some(v) then v + 5
  end
end

def match_opt_struct(o: Option[Item]) -> String
  match o
  when Some(it) then "#{it.id}:#{it.name}"
  when None then "empty"
  end
end

def main -> Int64
  assert match_opt_int(Some(0)) == 100
  assert match_opt_int(Some(21)) == 42
  assert match_opt_int(None) == -1

  assert match_opt_nil(nil) == -5
  assert match_opt_nil(Some(10)) == 15

  assert match_opt_struct(Some(Item.new(id: 7, name: "gem"))) == "7:gem"
  assert match_opt_struct(None) == "empty"
  puts "PAT30_OK"
  0
end
"##,
    );
    assert_eq!(out.trim(), "PAT30_OK");
}

#[test]
fn pat_31_match_result_ok_err_with_struct_and_enum_payloads() {
    let out = run_ok(
        "pat_31",
        r#"module Pat31
enum ParseErr = Empty | BadByte(UInt8) | Overflow(Int64)

struct Parsed
  val: Int64
  consumed: Int64
end

def describe_res(r: Result[Parsed, ParseErr]) -> String
  match r
  when Ok(p) then "ok:#{p.val}@#{p.consumed}"
  when Err(e)
    match e
    when ParseErr::Empty then "err:empty"
    when ParseErr::BadByte(b) then "err:byte:#{b.to_i64}"
    when ParseErr::Overflow(n) then "err:ovf:#{n}"
    end
  end
end

def main -> Int64
  assert describe_res(Ok(Parsed.new(val: 42, consumed: 2))) == "ok:42@2"
  assert describe_res(Err(ParseErr::Empty)) == "err:empty"
  assert describe_res(Err(ParseErr::BadByte(65_u8))) == "err:byte:65"
  assert describe_res(Err(ParseErr::Overflow(999))) == "err:ovf:999"
  puts "PAT31_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT31_OK");
}

#[test]
fn pat_32_match_payload_enum_heterogeneous_variants_and_ir() {
    let art = build_and_run(
        "pat_32",
        r#"module Pat32
struct Point
  x: Int64
  y: Int64
end

enum Geom = Empty | Circle(Float64) | Rect(Float64, Float64) | Labeled(Point, String)

pub def geom_score(g: Geom) -> Int64
  match g
  when Geom::Empty then 0
  when Geom::Circle(r) then (r * 10.0).to_i64
  when Geom::Rect(w, h) then (w * h).to_i64
  when Geom::Labeled(pt, name) then pt.x + pt.y + name.size.to_i64
  end
end

def main -> Int64
  assert geom_score(Geom::Empty) == 0
  assert geom_score(Geom::Circle(3.5)) == 35
  assert geom_score(Geom::Rect(4.0, 6.0)) == 24
  assert geom_score(Geom::Labeled(Point.new(x: 10, y: 20), "origin")) == 36
  puts "PAT32_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "PAT32_OK");
    assert!(
        art.unopt_ir.contains("%enum.Geom = type { i32, ["),
        "expected tagged payload enum %enum.Geom in unopt IR"
    );
}

#[test]
fn pat_33_nested_adt_option_in_result_and_enum_in_struct() {
    let out = run_ok(
        "pat_33",
        r#"module Pat33
enum Payload = Num(Int64) | Pair(Int64, Int64) | Nothing

struct Envelope
  seq: Int64
  body: Payload
end

def eval_env(e: Envelope) -> Int64
  match e.body
  when Payload::Num(n) then e.seq * 10 + n
  when Payload::Pair(a, b) then e.seq * 10 + a * b
  when Payload::Nothing then e.seq
  end
end

def eval_nested(r: Result[Option[Int64], Int64]) -> Int64
  match r
  when Ok(opt)
    match opt
    when Some(v) then v + 100
    when None then 50
    end
  when Err(code) then -code
  end
end

def main -> Int64
  assert eval_env(Envelope.new(seq: 3, body: Payload::Num(7))) == 37
  assert eval_env(Envelope.new(seq: 2, body: Payload::Pair(4, 5))) == 40
  assert eval_env(Envelope.new(seq: 9, body: Payload::Nothing)) == 9

  assert eval_nested(Ok(Some(23))) == 123
  assert eval_nested(Ok(None)) == 50
  assert eval_nested(Err(17)) == -17
  puts "PAT33_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT33_OK");
}

#[test]
fn pat_34_recursive_adt_expression_tree_via_pool_handles() {
    let out = run_ok(
        "pat_34",
        r#"module Pat34
enum ExprNode = Lit(Int64) | Neg(Handle[ExprNode]) | Add(Handle[ExprNode], Handle[ExprNode]) | Mul(Handle[ExprNode], Handle[ExprNode])

def eval_tree(pool: Pool[ExprNode], h: Handle[ExprNode]) -> Int64
  node = pool[h]
  match node
  when ExprNode::Lit(n) then n
  when ExprNode::Neg(inner) then -eval_tree(pool, inner)
  when ExprNode::Add(lhs, rhs) then eval_tree(pool, lhs) + eval_tree(pool, rhs)
  when ExprNode::Mul(lhs, rhs) then eval_tree(pool, lhs) * eval_tree(pool, rhs)
  end
end

def main -> Int64
  # Build AST for: -( (3 + 4) * (10 + -2) ) = -(7 * 8) = -56
  pool = Pool[ExprNode].new
  n3 = pool.insert!(ExprNode::Lit(3))
  n4 = pool.insert!(ExprNode::Lit(4))
  add1 = pool.insert!(ExprNode::Add(n3, n4))

  n10 = pool.insert!(ExprNode::Lit(10))
  n2 = pool.insert!(ExprNode::Lit(2))
  neg2 = pool.insert!(ExprNode::Neg(n2))
  add2 = pool.insert!(ExprNode::Add(n10, neg2))

  prod = pool.insert!(ExprNode::Mul(add1, add2))
  root = pool.insert!(ExprNode::Neg(prod))

  assert eval_tree(pool, root) == -56
  puts "PAT34_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT34_OK");
}

#[test]
fn pat_35_match_tuple_patterns_and_nested_tuples() {
    let out = run_ok(
        "pat_35",
        r#"module Pat35
def classify_pair(p: (Int64, Int64)) -> Int64
  match p
  when (0, 0) then 0
  when (0, y) then y
  when (x, 0) then x * 10
  when (1..5, 10..20) then 999
  when (x, y) then x + y
  end
end

def fizzbuzz_code(n: Int64) -> Int64
  match (n % 3 == 0, n % 5 == 0)
  when (true, true) then 15
  when (true, false) then 3
  when (false, true) then 5
  when (false, false) then n
  end
end

def main -> Int64
  assert classify_pair((0, 0)) == 0
  assert classify_pair((0, 7)) == 7
  assert classify_pair((4, 0)) == 40
  assert classify_pair((3, 15)) == 999
  assert classify_pair((8, 9)) == 17

  assert fizzbuzz_code(30) == 15
  assert fizzbuzz_code(9) == 3
  assert fizzbuzz_code(25) == 5
  assert fizzbuzz_code(11) == 11
  puts "PAT35_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT35_OK");
}

#[test]
fn pat_36_match_constant_patterns() {
    let out = run_ok(
        "pat_36",
        r#"module Pat36
const CODE_OK: Int64 = 200
const CODE_NOT_FOUND: Int64 = 404
const CODE_ERR: Int64 = 500

def status_group(code: Int64) -> Int64
  match code
  when CODE_OK then 1
  when CODE_NOT_FOUND then 2
  when CODE_ERR then 3
  when _ then 0
  end
end

def main -> Int64
  assert status_group(200) == 1
  assert status_group(404) == 2
  assert status_group(500) == 3
  assert status_group(302) == 0
  puts "PAT36_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT36_OK");
}

#[test]
fn pat_37_struct_destructuring_shorthand_renamed_and_independence() {
    let out = run_ok(
        "pat_37",
        r#"module Pat37
struct Record
  id: Int64
  title: String
  score: Float64
end

def main -> Int64
  rec = Record.new(id: 42, title: "demantoid_long_string_beyond_sso_24bytes", score: 9.5)
  { id, title } = rec
  assert id == 42 && title == "demantoid_long_string_beyond_sso_24bytes"

  { id: r_id, title: r_title, score: r_score } = rec
  assert r_id == 42 && r_title == "demantoid_long_string_beyond_sso_24bytes" && r_score == 9.5

  # Mutating destructured local does not mutate original struct
  r_id = 999
  assert rec.id == 42 && r_id == 999
  puts "PAT37_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT37_OK");
}

#[test]
fn pat_38_tuple_destructuring_bare_parenthesized_and_returns() {
    let out = run_ok(
        "pat_38",
        r#"module Pat38
def divmod_i64(a: Int64, b: Int64) -> (Int64, Int64)
  (a / b, a % b)
end

def triple_vals(n: Int64) -> (Int64, String, Bool)
  (n * 2, "n=#{n}", n > 0)
end

def main -> Int64
  # Bare destructuring
  q, r = divmod_i64(29, 5)
  assert q == 5 && r == 4

  # Parenthesized destructuring
  (q2, r2) = divmod_i64(100, 7)
  assert q2 == 14 && r2 == 2

  # 3-tuple with owned String + Bool + wildcard discard
  (doubled, label, pos) = triple_vals(12)
  assert doubled == 24 && label == "n=12" && pos
  (_, only_str, _) = triple_vals(-3)
  assert only_str == "n=-3"
  puts "PAT38_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT38_OK");
}

#[test]
fn pat_39_match_expression_returning_owned_aggregates() {
    let out = run_ok(
        "pat_39",
        r#"module Pat39
struct Config
  host: String
  port: Int64
end

def select_cfg(env: Int64) -> Config
  match env
  when 0 then Config.new(host: "localhost_development_long_hostname", port: 8080)
  when 1 then Config.new(host: "staging.internal.example.org", port: 8443)
  when _ then Config.new(host: "prod.example.org", port: 443)
  end
end

def select_opt_str(flag: Int64) -> Option[String]
  match flag
  when 0 then None
  when 1 then Some("alpha_heap_string_exceeding_sso_limit")
  when _ then Some("beta")
  end
end

def main -> Int64
  c0 = select_cfg(0)
  c1 = select_cfg(1)
  c2 = select_cfg(9)
  assert c0.host == "localhost_development_long_hostname" && c0.port == 8080
  assert c1.host == "staging.internal.example.org" && c1.port == 8443
  assert c2.host == "prod.example.org" && c2.port == 443

  assert select_opt_str(0).none?
  assert select_opt_str(1).unwrap == "alpha_heap_string_exceeding_sso_limit"
  assert select_opt_str(2).unwrap == "beta"
  puts "PAT39_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT39_OK");
}

#[test]
fn pat_40_match_arms_with_early_return_break_and_next() {
    let out = run_ok(
        "pat_40",
        r#"module Pat40
def scan_codes(codes: Array[Int64]) -> Int64
  sum = 0
  for c in codes
    match c
    when 0 then next
    when -1 then break
    when 999 then return 9999
    when v then sum += v
    end
  end
  sum
end

def main -> Int64
  assert scan_codes([10, 0, 20, -1, 50]) == 30
  assert scan_codes([1, 2, 999, 4]) == 9999
  assert scan_codes([0, 0, 5, 6]) == 11
  puts "PAT40_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "PAT40_OK");
}

#[test]
fn pat_41_match_hoists_tag_load_once_in_ir() {
    let art = build_and_run(
        "pat_41",
        r#"module Pat41
enum Event = Ping | Data(Int64) | Pair(Int64, Int64) | Close(Int64)

pub def handle_event(ev: Event) -> Int64
  match ev
  when Event::Ping then 1
  when Event::Data(x) then x + 2
  when Event::Pair(a, b) then a + b
  when Event::Close(c) then -c
  end
end

def main -> Int64
  assert handle_event(Event::Ping) == 1
  assert handle_event(Event::Data(10)) == 12
  assert handle_event(Event::Pair(3, 4)) == 7
  assert handle_event(Event::Close(5)) == -5
  puts "PAT41_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "PAT41_OK");
    let fn_ir = extract_ir_fn(&art.unopt_ir, "handle_event");
    let tag_gep_count = fn_ir
        .matches("getelementptr inbounds %enum.Event, ptr %arg_ev, i32 0, i32 0")
        .count();
    assert_eq!(
        tag_gep_count, 1,
        "expected hoisted tag load (1 GEP to tag field 0 across 4 arms), got {tag_gep_count}:\n{fn_ir}"
    );
}

#[test]
fn pat_42_match_payload_enum_raii_drop_only_active_variant() {
    let out = run_ok(
        "pat_42",
        r#"module Pat42
struct Token
  id: Int64
end

impl Drop for Token
  def drop!
    puts "drop_tok:#{@id}"
  end
end

enum Boxed = Held(Token) | Plain(Int64) | Empty

def test_variants
  a = Boxed::Held(Token.new(id: 11))
  b = Boxed::Plain(99)
  c = Boxed::Empty
  match a
  when Boxed::Held(t) then puts "held:#{t.id}"
  when _ then puts "other"
  end
  match b
  when Boxed::Plain(v) then puts "plain:#{v}"
  when _ then puts "other"
  end
  match c
  when Boxed::Empty then puts "empty"
  when _ then puts "other"
  end
end

def main -> Int64
  test_variants
  puts "done"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, vec!["held:11", "plain:99", "empty", "drop_tok:11", "done"]);
}

// ============================================================================
// SECTION 3: COMPOSITE TYPES & ABI MEMORY LAYOUT (21 TESTS)
// ============================================================================

#[test]
fn layout_43_repr_c_mixed_primitives_size_align_offsets_ir_and_objdump() {
    let art = build_and_run(
        "layout_43",
        r#"module Layout43
no_alloc

#[repr(C)]
struct HardwareRegs
  tag: UInt8
  flags: UInt16
  counter: UInt32
  value: UInt64
end

#[target_feature("sse2")]
pub def read_regs_sum(r: HardwareRegs) -> UInt64
  r.tag.to_u64 + r.flags.to_u64 + r.counter.to_u64 + r.value
end

def main -> Int64
  # Exact C ABI layout: tag@0 (1B), pad(1), flags@2 (2B), counter@4 (4B), value@8 (8B) => 16B, align 8
  assert Mem.size_of[HardwareRegs]() == 16_u64
  assert Mem.align_of[HardwareRegs]() == 8_u64

  r = HardwareRegs.new(
    tag: 0x11_u8,
    flags: 0x2233_u16,
    counter: 0x44556677_u32,
    value: 0x8899AABBCCDDEEFF_u64,
  )
  r2 = HardwareRegs.new(tag: 1_u8, flags: 2_u16, counter: 3_u32, value: 4_u64)
  assert read_regs_sum(r) == 0x11_u64 + 0x2233_u64 + 0x44556677_u64 + 0x8899AABBCCDDEEFF_u64
  assert read_regs_sum(r2) == 10_u64

  # Verify exact runtime byte offsets in little-endian memory via Mem.addr_of + Ffi.bytes_from_ptr
  raw = Ffi.bytes_from_ptr(Mem.addr_of(mut r), 16_u64)
  # tag @ offset 0
  assert raw[0] == 0x11_u8
  # flags @ offset 2 (little-endian 0x2233 -> [0x33, 0x22])
  assert raw[2] == 0x33_u8 && raw[3] == 0x22_u8
  # counter @ offset 4 (little-endian 0x44556677 -> [0x77, 0x66, 0x55, 0x44])
  assert raw[4] == 0x77_u8 && raw[5] == 0x66_u8 && raw[6] == 0x55_u8 && raw[7] == 0x44_u8
  # value @ offset 8 (little-endian 0x8899AABBCCDDEEFF -> [0xFF, 0xEE, ..., 0x88])
  assert raw[8] == 0xFF_u8 && raw[9] == 0xEE_u8 && raw[14] == 0x99_u8 && raw[15] == 0x88_u8

  puts "LAYOUT43_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT43_OK");

    // Verify LLVM IR struct type & GEP field indices
    assert!(
        art.unopt_ir
            .contains("%struct.HardwareRegs = type { i8, i16, i32, i64 }"),
        "missing %struct.HardwareRegs definition in unopt IR"
    );
    let unopt_fn = extract_ir_fn(&art.unopt_ir, "read_regs_sum");
    for idx in 0..4 {
        let gep = format!("getelementptr inbounds nuw %struct.HardwareRegs, ptr %arg_r, i32 0, i32 {idx}");
        assert!(
            unopt_fn.contains(&gep),
            "missing GEP index {idx} in unopt IR:\n{unopt_fn}"
        );
    }

    // Verify x86_64 machine code load displacements in llvm-objdump -d
    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "read_regs_sum");
    assert!(
        has_x86_displacement(&fn_asm, 2),
        "expected offset +2 load for flags in x86_64 disasm:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 4),
        "expected offset +4 load for counter in x86_64 disasm:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 8),
        "expected offset +8 load for value in x86_64 disasm:\n{fn_asm}"
    );
}

#[test]
fn layout_44_repr_c_tail_padding_and_interleaved_padding_disasm() {
    let art = build_and_run(
        "layout_44",
        r#"module Layout44
no_alloc

#[repr(C)]
struct TailPadded
  big: UInt64
  small: UInt8
end

#[repr(C)]
struct Interleaved
  a: UInt8
  b: UInt64
  c: UInt8
  d: UInt32
end

#[target_feature("sse2")]
pub def sum_interleaved(x: Interleaved) -> UInt64
  x.a.to_u64 + x.b + x.c.to_u64 + x.d.to_u64
end

def main -> Int64
  # TailPadded: big@0 (8B), small@8 (1B), tail pad(7B) => 16B, align 8
  assert Mem.size_of[TailPadded]() == 16_u64
  assert Mem.align_of[TailPadded]() == 8_u64

  # Interleaved: a@0 (1B), pad(7), b@8 (8B), c@16 (1B), pad(3), d@20 (4B) => 24B, align 8
  assert Mem.size_of[Interleaved]() == 24_u64
  assert Mem.align_of[Interleaved]() == 8_u64

  v = Interleaved.new(a: 0xAA_u8, b: 0x0102030405060708_u64, c: 0xBB_u8, d: 0x11223344_u32)
  v2 = Interleaved.new(a: 1_u8, b: 2_u64, c: 3_u8, d: 4_u32)
  assert sum_interleaved(v) == 0xAA_u64 + 0x0102030405060708_u64 + 0xBB_u64 + 0x11223344_u64
  assert sum_interleaved(v2) == 10_u64

  raw = Ffi.bytes_from_ptr(Mem.addr_of(mut v), 24_u64)
  assert raw[0] == 0xAA_u8
  assert raw[8] == 0x08_u8 && raw[15] == 0x01_u8
  assert raw[16] == 0xBB_u8
  assert raw[20] == 0x44_u8 && raw[23] == 0x11_u8

  puts "LAYOUT44_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT44_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.Interleaved = type { i8, i64, i8, i32 }"),
        "missing %struct.Interleaved type in unopt IR"
    );
    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "sum_interleaved");
    assert!(
        has_x86_displacement(&fn_asm, 8),
        "expected +0x8 displacement for field b:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 16),
        "expected +0x10 displacement for field c:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 20),
        "expected +0x14 displacement for field d:\n{fn_asm}"
    );
}

#[test]
fn layout_45_repr_c_explicit_align16_align32_align64_in_ir() {
    let art = build_and_run(
        "layout_45",
        r#"module Layout45
no_alloc

#[repr(C, align(16))]
struct Aligned16
  lo: UInt64
  hi: UInt64
end

#[align(32)]
struct Aligned32
  val: UInt64
end

#[repr(C, align(64))]
struct CacheLine
  counter: UInt64
end

pub def touch_aligned -> UInt64
  a = Aligned16.new(lo: 10_u64, hi: 20_u64)
  b = Aligned32.new(val: 30_u64)
  c = CacheLine.new(counter: 40_u64)
  a.lo + a.hi + b.val + c.counter
end

def main -> Int64
  assert Mem.align_of[Aligned16]() == 16_u64
  assert Mem.size_of[Aligned16]() == 16_u64

  assert Mem.align_of[Aligned32]() == 32_u64
  assert Mem.size_of[Aligned32]() == 32_u64

  assert Mem.align_of[CacheLine]() == 64_u64
  assert Mem.size_of[CacheLine]() == 64_u64

  assert touch_aligned == 100_u64
  puts "LAYOUT45_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT45_OK");
    let fn_ir = extract_ir_fn(&art.unopt_ir, "touch_aligned");
    assert!(
        fn_ir.contains("alloca %struct.Aligned16, align 16"),
        "missing `align 16` alloca for Aligned16:\n{fn_ir}"
    );
    assert!(
        fn_ir.contains("alloca %struct.Aligned32, align 32"),
        "missing `align 32` alloca for Aligned32:\n{fn_ir}"
    );
    assert!(
        fn_ir.contains("alloca %struct.CacheLine, align 64"),
        "missing `align 64` alloca for CacheLine:\n{fn_ir}"
    );
}

#[test]
fn layout_46_nested_structs_offsets_ir_and_objdump() {
    let art = build_and_run(
        "layout_46",
        r#"module Layout46
no_alloc

#[repr(C)]
struct Inner
  x: UInt32
  y: UInt64
end

#[repr(C)]
struct Outer
  tag: UInt8
  inner: Inner
  tail: UInt16
end

#[target_feature("sse2")]
pub def read_outer(o: Outer) -> UInt64
  o.tag.to_u64 + o.inner.x.to_u64 + o.inner.y + o.tail.to_u64
end

def main -> Int64
  # Inner: x@0(4B), pad(4), y@8(8B) => 16B, align 8
  assert Mem.size_of[Inner]() == 16_u64
  assert Mem.align_of[Inner]() == 8_u64
  # Outer: tag@0(1B), pad(7), inner@8(16B: x@8, y@16), tail@24(2B), pad(6) => 32B, align 8
  assert Mem.size_of[Outer]() == 32_u64
  assert Mem.align_of[Outer]() == 8_u64

  o = Outer.new(
    tag: 0x12_u8,
    inner: Inner.new(x: 0x3456789A_u32, y: 0x0102030405060708_u64),
    tail: 0xBEEF_u16,
  )
  o2 = Outer.new(tag: 1_u8, inner: Inner.new(x: 2_u32, y: 3_u64), tail: 4_u16)
  assert read_outer(o) == 0x12_u64 + 0x3456789A_u64 + 0x0102030405060708_u64 + 0xBEEF_u64
  assert read_outer(o2) == 10_u64

  raw = Ffi.bytes_from_ptr(Mem.addr_of(mut o), 32_u64)
  assert raw[0] == 0x12_u8
  assert raw[8] == 0x9A_u8 && raw[11] == 0x34_u8
  assert raw[16] == 0x08_u8 && raw[23] == 0x01_u8
  assert raw[24] == 0xEF_u8 && raw[25] == 0xBE_u8

  puts "LAYOUT46_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT46_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.Outer = type { i8, %struct.Inner, i16 }"),
        "missing nested %struct.Outer definition in unopt IR"
    );
    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "read_outer");
    assert!(
        has_x86_displacement(&fn_asm, 8),
        "expected +0x8 displacement for inner.x:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 16),
        "expected +0x10 displacement for inner.y:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 24),
        "expected +0x18 displacement for tail:\n{fn_asm}"
    );
}

#[test]
fn layout_47_forward_referenced_nested_structs_and_payload_enum() {
    let out = run_ok(
        "layout_47",
        r#"module Layout47
no_alloc

# Declared BEFORE NestedLeaf and BigChoice!
struct ForwardOuter
  id: UInt8
  leaf: NestedLeaf
  choice: BigChoice
end

struct NestedLeaf
  a: UInt64
  b: UInt64
end

enum BigChoice = Wide(UInt64, UInt64, UInt64) | Empty

def main -> Int64
  assert Mem.size_of[NestedLeaf]() == 16_u64
  assert Mem.align_of[NestedLeaf]() == 8_u64
  # BigChoice: 4-byte i32 tag + 4B pad + 24-byte aligned [3 x i64] payload = 32B, align 8
  assert Mem.size_of[BigChoice]() == 32_u64
  assert Mem.align_of[BigChoice]() == 8_u64
  # ForwardOuter (auto-reordered): choice@0(32B), leaf@32(16B), id@48(1B), pad(7) => 56B, align 8
  assert Mem.size_of[ForwardOuter]() == 56_u64
  assert Mem.align_of[ForwardOuter]() == 8_u64

  fo = ForwardOuter.new(
    id: 7_u8,
    leaf: NestedLeaf.new(a: 100_u64, b: 200_u64),
    choice: BigChoice::Wide(1_u64, 2_u64, 3_u64),
  )
  assert fo.id == 7_u8 && fo.leaf.a == 100_u64 && fo.leaf.b == 200_u64
  sum = match fo.choice
  when BigChoice::Wide(x, y, z) then x + y + z
  when BigChoice::Empty then 0_u64
  end
  assert sum == 6_u64
  puts "LAYOUT47_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT47_OK");
}

#[test]
fn layout_48_single_field_wrapper_and_empty_marker_structs() {
    let art = build_and_run(
        "layout_48",
        r#"module Layout48
no_alloc

struct Marker
end

#[repr(C)]
struct WrapU8
  v: UInt8
end

#[repr(C)]
struct WrapU64
  v: UInt64
end

pub def unwrap_u64(w: WrapU64) -> UInt64 = w.v

def main -> Int64
  assert Mem.size_of[Marker]() == 1_u64
  assert Mem.align_of[Marker]() == 1_u64

  assert Mem.size_of[WrapU8]() == Mem.size_of[UInt8]()
  assert Mem.align_of[WrapU8]() == Mem.align_of[UInt8]()

  assert Mem.size_of[WrapU64]() == Mem.size_of[UInt64]()
  assert Mem.align_of[WrapU64]() == Mem.align_of[UInt64]()

  w = WrapU64.new(v: 0xDEAD_BEEF_u64)
  assert unwrap_u64(w) == 0xDEAD_BEEF_u64
  puts "LAYOUT48_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT48_OK");
    assert!(art.unopt_ir.contains("%struct.Marker = type { i8 }"));
    assert!(art.unopt_ir.contains("%struct.WrapU8 = type { i8 }"));
    assert!(art.unopt_ir.contains("%struct.WrapU64 = type { i64 }"));
}

#[test]
fn layout_49_int128_uint128_and_half_floats_struct_layout_and_ir() {
    let art = build_and_run(
        "layout_49",
        r#"module Layout49
no_alloc

#[repr(C)]
struct WideRecord
  b: UInt8
  h: Float16
  bf: BFloat16
  wide: UInt128
end

pub def read_wide(w: WideRecord) -> UInt128
  w.wide
end

def main -> Int64
  assert Mem.size_of[Int128]() == 16_u64
  assert Mem.align_of[Int128]() == 16_u64
  assert Mem.size_of[Float16]() == 2_u64
  assert Mem.align_of[Float16]() == 2_u64
  assert Mem.size_of[BFloat16]() == 2_u64
  assert Mem.align_of[BFloat16]() == 2_u64

  # WideRecord: b@0(1B), pad(1), h@2(2B), bf@4(2B), pad(10), wide@16(16B) => 32B, align 16
  assert Mem.size_of[WideRecord]() == 32_u64
  assert Mem.align_of[WideRecord]() == 16_u64

  w = WideRecord.new(
    b: 0x5A_u8,
    h: 1.5_f16,
    bf: 2.0_bf16,
    wide: 0x0102030405060708_090A0B0C0D0E0F10_u128,
  )
  assert read_wide(w) == 0x0102030405060708_090A0B0C0D0E0F10_u128

  raw = Ffi.bytes_from_ptr(Mem.addr_of(mut w), 32_u64)
  assert raw[0] == 0x5A_u8
  # wide starts at offset 16 (little-endian LSB = 0x10, MSB @ offset 31 = 0x01)
  assert raw[16] == 0x10_u8 && raw[17] == 0x0F_u8 && raw[31] == 0x01_u8
  puts "LAYOUT49_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT49_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.WideRecord = type { i8, half, bfloat, i128 }"),
        "expected half, bfloat, i128 fields in %struct.WideRecord:\n{}",
        art.unopt_ir
    );
    assert!(
        art.unopt_ir
            .contains("alloca %struct.WideRecord, align 16"),
        "expected align 16 stack allocation for WideRecord"
    );
}

#[test]
fn layout_50_fixed_array_size_align_nested_offsets_and_ir() {
    let art = build_and_run(
        "layout_50",
        r#"module Layout50
no_alloc

#[repr(C)]
struct PacketBuf
  hdr: UInt8
  words: FixedArray[UInt32, 4]
  crc: UInt64
end

#[target_feature("sse2")]
pub def sum_packet_words(p: PacketBuf) -> UInt64
  p.words[0].to_u64 + p.words[1].to_u64 + p.words[2].to_u64 + p.words[3].to_u64 + p.crc
end

def main -> Int64
  assert Mem.size_of[FixedArray[UInt8, 13]]() == 13_u64
  assert Mem.align_of[FixedArray[UInt8, 13]]() == 1_u64
  assert Mem.size_of[FixedArray[UInt32, 4]]() == 16_u64
  assert Mem.align_of[FixedArray[UInt32, 4]]() == 4_u64
  assert Mem.size_of[FixedArray[UInt64, 3]]() == 24_u64
  assert Mem.align_of[FixedArray[UInt64, 3]]() == 8_u64

  # PacketBuf: hdr@0(1B), pad(3), words@4(16B: [4,8,12,16]), pad(4), crc@24(8B) => 32B, align 8
  assert Mem.size_of[PacketBuf]() == 32_u64
  assert Mem.align_of[PacketBuf]() == 8_u64

  arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
  arr[0] = 0x11111111_u32
  arr[1] = 0x22222222_u32
  arr[2] = 0x33333333_u32
  arr[3] = 0x44444444_u32
  pkt = PacketBuf.new(hdr: 0xFE_u8, words: arr, crc: 0x0102030405060708_u64)
  pkt2 = PacketBuf.new(hdr: 1_u8, words: FixedArray.filled(2_u32), crc: 3_u64)

  raw = Ffi.bytes_from_ptr(Mem.addr_of(mut pkt), 32_u64)
  assert raw[0] == 0xFE_u8
  assert raw[4] == 0x11_u8 && raw[8] == 0x22_u8 && raw[12] == 0x33_u8 && raw[16] == 0x44_u8
  assert raw[24] == 0x08_u8 && raw[31] == 0x01_u8
  assert sum_packet_words(pkt) == 0x11111111_u64 + 0x22222222_u64 + 0x33333333_u64 + 0x44444444_u64 + 0x0102030405060708_u64
  assert sum_packet_words(pkt2) == 11_u64

  puts "LAYOUT50_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT50_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.PacketBuf = type { i8, [4 x i32], i64 }"),
        "missing %struct.PacketBuf with [4 x i32] in unopt IR"
    );
    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "sum_packet_words");
    assert!(
        has_x86_displacement(&fn_asm, 4) && has_x86_displacement(&fn_asm, 24),
        "expected +0x4 and +0x18 displacements in x86_64 disassembly:\n{fn_asm}"
    );
}

#[test]
fn layout_51_fixed_array_mutation_value_copy_and_ptr_methods() {
    let out = run_ok(
        "layout_51",
        r#"module Layout51
no_alloc

def bump_all!(mut a: FixedArray[Int64, 4], delta: Int64)
  for i in 0...4
    a[i] = a[i] + delta
  end
end

def main -> Int64
  a: FixedArray[Int64, 4] = FixedArray.filled(10)
  assert a.size == 4_u64
  b = a
  bump_all!(mut b, 5)
  # MVS value independence: mutating copy `b` must not mutate `a`
  assert a[0] == 10 && a[3] == 10
  assert b[0] == 15 && b[3] == 15

  # as_mut_ptr / as_ptr non-null and points to element 0
  p = b.as_mut_ptr
  assert !Ffi.null?(p)
  assert Mem.volatile_read_u64(p) == 15_u64
  puts "LAYOUT51_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT51_OK");
}

#[test]
fn layout_52_view_struct_zero_copy_and_mvs_escape_rejection() {
    let out = run_ok(
        "layout_52",
        r#"module Layout52
no_alloc

view struct HeaderView
  version: UInt8
  kind: UInt8
  body: Bytes
end

def parse_hdr(raw: Bytes) -> HeaderView
  HeaderView.new(version: raw[0], kind: raw[1], body: raw[2...raw.size])
end

def main -> Int64
  msg = "\x02\x09PAYLOAD"
  hdr = parse_hdr(msg.bytes)
  assert hdr.version == 2_u8 && hdr.kind == 9_u8
  assert hdr.body == "PAYLOAD" && hdr.body.size == 7_u64
  # HeaderView: version@0(1B), kind@1(1B), pad(6), body@8(16B) => 24B, align 8
  assert Mem.size_of[HeaderView]() == 24_u64
  assert Mem.align_of[HeaderView]() == 8_u64
  puts "LAYOUT52_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT52_OK");

    // Negative check: normal struct CANNOT store StrView, Bytes, or a view struct
    let err1 = check_err(
        "layout_52_bad_str",
        r#"module BadStrField
struct Illegal
  s: StrView
end
def main -> Int64 = 0
"#,
    );
    assert!(
        err1.contains("MVS") || err1.contains("view") || err1.contains("StrView"),
        "expected MVS view-escape error for StrView in normal struct:\n{err1}"
    );

    let err2 = check_err(
        "layout_52_bad_view",
        r#"module BadViewField
view struct SliceView
  data: Bytes
end
struct IllegalOwner
  v: SliceView
end
def main -> Int64 = 0
"#,
    );
    assert!(
        err2.contains("MVS") || err2.contains("view") || err2.contains("SliceView"),
        "expected MVS view-escape error for view struct inside normal struct:\n{err2}"
    );
}

#[test]
fn layout_53_slices_str_bytes_string_abi_and_slicing_bounds() {
    let out = run_ok(
        "layout_53",
        r#"module Layout53
def main -> Int64
  # 64-bit ABI sizes: String = 24B, StrView = 16B, Bytes = 16B
  assert Mem.size_of[String]() == 24_u64
  assert Mem.align_of[String]() == 8_u64
  assert Mem.size_of[StrView]() == 16_u64
  assert Mem.align_of[StrView]() == 8_u64
  assert Mem.size_of[Bytes]() == 16_u64
  assert Mem.align_of[Bytes]() == 8_u64

  # Exclusive vs inclusive slicing on Bytes
  s = "0123456789"
  b = s.bytes
  ex = b[2...6]
  assert ex.size == 4_u64 && ex == "2345"
  inc = b[2..6]
  assert inc.size == 5_u64 && inc == "23456"
  inc_eq = b[2..=6]
  assert inc_eq.size == 5_u64 && inc_eq == "23456"
  empty_slice = b[4...4]
  assert empty_slice.size == 0_u64
  puts "LAYOUT53_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT53_OK");
}

#[test]
fn layout_54_tuples_mixed_types_size_align_and_ir() {
    let art = build_and_run(
        "layout_54",
        r#"module Layout54
no_alloc

pub def make_mixed(a: UInt8, b: UInt64) -> (UInt8, UInt64)
  (a, b)
end

pub def make_triple(a: UInt8, b: UInt16, c: UInt32) -> (UInt8, UInt16, UInt32)
  (a, b, c)
end

def main -> Int64
  # (UInt8, UInt64): i8@0, pad(7), i64@8 => 16B, align 8
  assert Mem.size_of[(UInt8, UInt64)]() == 16_u64
  assert Mem.align_of[(UInt8, UInt64)]() == 8_u64

  # (UInt8, UInt16, UInt32): i8@0, pad(1), i16@2, i32@4 => 8B, align 4
  assert Mem.size_of[(UInt8, UInt16, UInt32)]() == 8_u64
  assert Mem.align_of[(UInt8, UInt16, UInt32)]() == 4_u64

  # (Int64, Int64, Int64) => 24B, align 8
  assert Mem.size_of[(Int64, Int64, Int64)]() == 24_u64

  (x, y) = make_mixed(7_u8, 0xCAFE_u64)
  assert x == 7_u8 && y == 0xCAFE_u64
  (p, q, r) = make_triple(1_u8, 2_u16, 3_u32)
  assert p == 1_u8 && q == 2_u16 && r == 3_u32
  puts "LAYOUT54_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT54_OK");
    assert!(
        art.unopt_ir.contains("{ i8, i64 }"),
        "expected unboxed tuple `{{ i8, i64 }}` in unopt IR"
    );
    assert!(
        art.unopt_ir.contains("{ i8, i16, i32 }"),
        "expected unboxed tuple `{{ i8, i16, i32 }}` in unopt IR"
    );
}

#[test]
fn layout_55_option_and_result_unboxed_abi_in_ir() {
    let art = build_and_run(
        "layout_55",
        r#"module Layout55
no_alloc

pub def wrap_opt(x: Int64) -> Option[Int64]
  Some(x)
end

pub def wrap_res(x: Int64) -> Result[Int64, UInt8]
  Ok(x)
end

def main -> Int64
  # Option[Int64] = { i8, i64 } => tag@0(1B), pad(7), val@8(8B) => 16B, align 8
  assert Mem.size_of[Option[Int64]]() == 16_u64
  assert Mem.align_of[Option[Int64]]() == 8_u64

  # Option[UInt8] = { i8, i8 } => 2B, align 1
  assert Mem.size_of[Option[UInt8]]() == 2_u64
  assert Mem.align_of[Option[UInt8]]() == 1_u64

  # Result[Int64, UInt8] = { i8, [1 x i64] } => tag@0(1B), pad(7), union payload@8(8B) => 16B, align 8
  assert Mem.size_of[Result[Int64, UInt8]]() == 16_u64
  assert Mem.align_of[Result[Int64, UInt8]]() == 8_u64

  assert wrap_opt(77).unwrap == 77
  assert wrap_res(88).unwrap == 88
  puts "LAYOUT55_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT55_OK");
    let opt_fn = extract_ir_fn(&art.unopt_ir, "wrap_opt");
    assert!(
        opt_fn.contains("{ i8, i64 }"),
        "expected unboxed Option `{{ i8, i64 }}` in IR:\n{opt_fn}"
    );
    assert!(
        art.unopt_ir
            .contains("%res.i64__u8 = type { i8, [1 x i64] }"),
        "expected overlapping union Result `%res.i64__u8 = type {{ i8, [1 x i64] }}` in IR"
    );
    let res_fn = extract_ir_fn(&art.unopt_ir, "wrap_res");
    assert!(
        res_fn.contains("%res.i64__u8"),
        "expected unboxed union Result `%res.i64__u8` in IR:\n{res_fn}"
    );
}

#[test]
fn layout_56_unit_enum_vs_payload_enum_abi_in_ir() {
    let art = build_and_run(
        "layout_56",
        r#"module Layout56
no_alloc

enum UnitKind = A | B | C | D

enum Msg = Ping | Small(UInt8) | Wide(UInt64, UInt64)

pub def msg_tag_val(m: Msg) -> Int64
  match m
  when Msg::Ping then 0
  when Msg::Small(b) then b.to_i64
  when Msg::Wide(x, y) then (x + y).to_i64
  end
end

def main -> Int64
  # Unit enum is i32 (4B, align 4)
  assert Mem.size_of[UnitKind]() == 4_u64
  assert Mem.align_of[UnitKind]() == 4_u64

  # Payload enum Msg: i32 tag (4B) + 4B pad + [2 x i64] aligned payload (16B) => 24B, align 8
  assert Mem.size_of[Msg]() == 24_u64
  assert Mem.align_of[Msg]() == 8_u64

  assert msg_tag_val(Msg::Ping) == 0
  assert msg_tag_val(Msg::Small(5_u8)) == 5
  assert msg_tag_val(Msg::Wide(10_u64, 32_u64)) == 42
  puts "LAYOUT56_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT56_OK");
    assert!(
        art.unopt_ir
            .contains("%enum.Msg = type { i32, [2 x i64] }"),
        "expected `%enum.Msg = type {{ i32, [2 x i64] }}` in unopt IR"
    );
}

#[test]
fn layout_57_struct_update_with_owned_and_punning_fields() {
    let out = run_ok(
        "layout_57",
        r#"module Layout57
struct ServiceCfg
  name: String
  host: String
  port: Int64
  tls: Bool
end

def main -> Int64
  base = ServiceCfg.new(
    name: "payments_service_long_heap_backed_name",
    host: "api.internal.local.domain",
    port: 8080,
    tls: false,
  )
  port = 443
  tls_cfg = base with { port:, tls: true }
  renamed = tls_cfg with { name: "billing_service_long_heap_backed_name" }

  # Original and derived copies stay completely independent
  assert base.port == 8080 && !base.tls
  assert base.name == "payments_service_long_heap_backed_name"
  assert tls_cfg.port == 443 && tls_cfg.tls
  assert tls_cfg.name == "payments_service_long_heap_backed_name"
  assert tls_cfg.host == "api.internal.local.domain"
  assert renamed.name == "billing_service_long_heap_backed_name"
  assert renamed.host == "api.internal.local.domain" && renamed.port == 443 && renamed.tls
  puts "LAYOUT57_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT57_OK");
}

#[test]
fn layout_58_struct_mut_store_displacements_in_x86_64_objdump() {
    let art = build_and_run(
        "layout_58",
        r#"module Layout58
no_alloc

#[repr(C)]
struct ControlBlock
  mode: UInt8
  flags: UInt16
  count: UInt32
  stamp: UInt64
end

#[target_feature("sse2")]
pub def init_block!(mut cb: ControlBlock, m: UInt8, f: UInt16, c: UInt32, s: UInt64)
  cb.mode = m
  cb.flags = f
  cb.count = c
  cb.stamp = s
end

def main -> Int64
  cb = ControlBlock.new(mode: 0_u8, flags: 0_u16, count: 0_u32, stamp: 0_u64)
  init_block!(mut cb, 7_u8, 0x1234_u16, 0x56789ABC_u32, 0x1122334455667788_u64)
  assert cb.mode == 7_u8
  assert cb.flags == 0x1234_u16
  assert cb.count == 0x56789ABC_u32
  assert cb.stamp == 0x1122334455667788_u64
  init_block!(mut cb, 2_u8, 0x00FF_u16, 0x10_u32, 0x20_u64)
  assert cb.mode == 2_u8 && cb.flags == 0x00FF_u16 && cb.count == 0x10_u32 && cb.stamp == 0x20_u64
  puts "LAYOUT58_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT58_OK");

    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "init_block");
    assert!(
        has_x86_displacement(&fn_asm, 2),
        "expected store at +0x2 for flags:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 4),
        "expected store at +0x4 for count:\n{fn_asm}"
    );
    assert!(
        has_x86_displacement(&fn_asm, 8),
        "expected store at +0x8 for stamp:\n{fn_asm}"
    );
}

#[test]
fn layout_59_repr_c_matches_host_c_compiler_sizeof_and_offsetof() {
    let c_code = r#"
#include <stddef.h>
#include <stdint.h>

typedef struct {
    uint8_t  a;
    uint16_t b;
    uint32_t c;
    uint64_t d;
    uint8_t  e;
} AbiPacket;

uint64_t c_sizeof_packet(void)  { return (uint64_t)sizeof(AbiPacket); }
uint64_t c_alignof_packet(void) { return (uint64_t)_Alignof(AbiPacket); }
uint64_t c_off_a(void) { return (uint64_t)offsetof(AbiPacket, a); }
uint64_t c_off_b(void) { return (uint64_t)offsetof(AbiPacket, b); }
uint64_t c_off_c(void) { return (uint64_t)offsetof(AbiPacket, c); }
uint64_t c_off_d(void) { return (uint64_t)offsetof(AbiPacket, d); }
uint64_t c_off_e(void) { return (uint64_t)offsetof(AbiPacket, e); }

uint64_t c_checksum_packet(const AbiPacket *p) {
    return (uint64_t)p->a + (uint64_t)p->b + (uint64_t)p->c + p->d + (uint64_t)p->e;
}
"#;
    let dm_code = r#"module Layout59

#[repr(C)]
struct AbiPacket
  a: UInt8
  b: UInt16
  c: UInt32
  d: UInt64
  e: UInt8
end

extern_spec("abi_c")
  def c_sizeof_packet -> UInt64 as "c_sizeof_packet"
  def c_alignof_packet -> UInt64 as "c_alignof_packet"
  def c_off_a -> UInt64 as "c_off_a"
  def c_off_b -> UInt64 as "c_off_b"
  def c_off_c -> UInt64 as "c_off_c"
  def c_off_d -> UInt64 as "c_off_d"
  def c_off_e -> UInt64 as "c_off_e"
  def c_checksum_packet(p: AbiPacket) -> UInt64 as "c_checksum_packet"
end

def main -> Int64
  pkt = AbiPacket.new(a: 11_u8, b: 222_u16, c: 33333_u32, d: 4444444_u64, e: 55_u8)
  trusted(reason: "ABI layout verification against host C compiler") do
    assert Mem.size_of[AbiPacket]() == abi_c.c_sizeof_packet()
    assert Mem.align_of[AbiPacket]() == abi_c.c_alignof_packet()
    assert abi_c.c_off_a() == 0_u64
    assert abi_c.c_off_b() == 2_u64
    assert abi_c.c_off_c() == 4_u64
    assert abi_c.c_off_d() == 8_u64
    assert abi_c.c_off_e() == 16_u64
    assert abi_c.c_checksum_packet(pkt) == 11_u64 + 222_u64 + 33333_u64 + 4444444_u64 + 55_u64
  end
  puts "LAYOUT59_OK"
  0
end
"#;
    let art = build_and_run_with_c("layout_59", dm_code, "-O2", Some(("abi_check.c", c_code)));
    assert_eq!(art.stdout.trim(), "LAYOUT59_OK");
}

#[test]
fn layout_60_array_of_padded_structs_contiguous_stride() {
    let out = run_ok(
        "layout_60",
        r#"module Layout60
#[repr(C)]
struct PaddedItem
  tag: UInt8
  val: UInt64
end

def main -> Int64
  assert Mem.size_of[PaddedItem]() == 16_u64
  items = Array[PaddedItem].new
  items.push!(PaddedItem.new(tag: 0x11_u8, val: 0x0100_u64))
  items.push!(PaddedItem.new(tag: 0x22_u8, val: 0x0200_u64))
  items.push!(PaddedItem.new(tag: 0x33_u8, val: 0x0300_u64))

  assert items.size == 3_u64
  assert items[0].tag == 0x11_u8 && items[0].val == 0x0100_u64
  assert items[1].tag == 0x22_u8 && items[1].val == 0x0200_u64
  assert items[2].tag == 0x33_u8 && items[2].val == 0x0300_u64

  # Verify contiguous 16-byte stride in backing buffer
  raw = Ffi.bytes_from_ptr(items.as_ptr, 48_u64)
  assert raw[0] == 0x11_u8 && raw[9] == 0x01_u8
  assert raw[16] == 0x22_u8 && raw[25] == 0x02_u8
  assert raw[32] == 0x33_u8 && raw[41] == 0x03_u8
  puts "LAYOUT60_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "LAYOUT60_OK");
}

#[test]
fn layout_61_simd_vec_in_struct_alignment_and_ir() {
    let art = build_and_run(
        "layout_61",
        r#"module Layout61
no_alloc

#[repr(C)]
struct SimdFrame
  tag: UInt8
  lanes: f32x4
end

pub def sum_frame(f: SimdFrame) -> Float32
  f.lanes.sum
end

def main -> Int64
  # Regression #22.2: lowercase SIMD aliases & canonical Vec[T, N] both report exact size/align
  assert Mem.size_of[Vec[Float32, 4]]() == 16_u64
  assert Mem.align_of[Vec[Float32, 4]]() == 16_u64
  assert Mem.size_of[f32x4]() == 16_u64
  assert Mem.align_of[f32x4]() == 16_u64
  assert Mem.size_of[u8x16]() == 16_u64
  assert Mem.align_of[u8x16]() == 16_u64
  assert Mem.size_of[f64x4]() == 32_u64
  assert Mem.align_of[f64x4]() == 32_u64
  # SimdFrame: tag@0(1B), pad(15), lanes@16(16B) => 32B, align 16
  assert Mem.size_of[SimdFrame]() == 32_u64
  assert Mem.align_of[SimdFrame]() == 16_u64

  v = f32x4.splat(2.5_f32)
  fr = SimdFrame.new(tag: 1_u8, lanes: v)
  assert sum_frame(fr) == 10.0_f32
  puts "LAYOUT61_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT61_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.SimdFrame = type { i8, <4 x float> }"),
        "missing <4 x float> in %struct.SimdFrame"
    );
    assert!(
        art.unopt_ir
            .contains("alloca %struct.SimdFrame, align 16"),
        "expected align 16 for SimdFrame"
    );
}

#[test]
fn layout_62_overaligned_struct_fixed_array_stride_and_nested_align() {
    let art = build_and_run(
        "layout_62",
        r#"module Layout62
no_alloc

#[repr(C, align(64))]
struct LineSlot
  seq: UInt64
end

#[repr(C)]
struct LineHolder
  id: UInt8
  slot: LineSlot
end

#[target_feature("sse2")]
pub def read_holder_seq(h: LineHolder) -> UInt64
  h.id.to_u64 + h.slot.seq
end

def main -> Int64
  # Regression #22.1: over-aligned #[repr(C, align(64))] struct emits explicit LLVM padding
  # so nested field offsets AND FixedArray element strides match C ABI 64B alignment!
  assert Mem.size_of[LineSlot]() == 64_u64
  assert Mem.align_of[LineSlot]() == 64_u64

  # Array of 3 cache-line-aligned structs: 3 * 64 = 192B, align 64
  assert Mem.size_of[FixedArray[LineSlot, 3]]() == 192_u64
  assert Mem.align_of[FixedArray[LineSlot, 3]]() == 64_u64

  # Nested struct inherits 64-byte alignment: id@0(1B), pad(63), slot@64(64B) => 128B, align 64
  assert Mem.size_of[LineHolder]() == 128_u64
  assert Mem.align_of[LineHolder]() == 64_u64

  h = LineHolder.new(id: 0x77_u8, slot: LineSlot.new(seq: 0x0102030405060708_u64))
  h2 = LineHolder.new(id: 1_u8, slot: LineSlot.new(seq: 2_u64))
  assert read_holder_seq(h) == 0x77_u64 + 0x0102030405060708_u64
  assert read_holder_seq(h2) == 3_u64

  # Exact runtime memory byte-offset check: id@0, slot.seq@64..72
  raw_h = Ffi.bytes_from_ptr(Mem.addr_of(mut h), 128_u64)
  assert raw_h[0] == 0x77_u8
  assert raw_h[64] == 0x08_u8 && raw_h[65] == 0x07_u8 && raw_h[71] == 0x01_u8

  # Exact 64-byte stride in FixedArray[LineSlot, 3]: elems at bytes 0, 64, 128
  slots: FixedArray[LineSlot, 3] = FixedArray.filled(LineSlot.new(seq: 0_u64))
  slots[0] = LineSlot.new(seq: 0x11_u64)
  slots[1] = LineSlot.new(seq: 0x22_u64)
  slots[2] = LineSlot.new(seq: 0x33_u64)
  raw_fa = Ffi.bytes_from_ptr(slots.as_ptr, 192_u64)
  assert raw_fa[0] == 0x11_u8 && raw_fa[64] == 0x22_u8 && raw_fa[128] == 0x33_u8

  puts "LAYOUT62_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT62_OK");
    assert!(
        art.unopt_ir
            .contains("%struct.LineSlot = type { i64, [56 x i8] }"),
        "expected explicit 56-byte tail padding in %struct.LineSlot:\n{}",
        art.unopt_ir
    );
    assert!(
        art.unopt_ir
            .contains("alloca %struct.LineHolder, align 64"),
        "expected align 64 for LineHolder in unopt IR"
    );
    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "read_holder_seq");
    assert!(
        has_x86_displacement(&fn_asm, 64),
        "expected +0x40 (64B) displacement for over-aligned nested field `slot.seq` in x86_64 disasm:\n{fn_asm}"
    );
}

#[test]
fn layout_63_mvs_noalias_and_readonly_llvm_param_attrs() {
    let art = build_and_run(
        "layout_63",
        r#"module Layout63
no_alloc

struct Vec2
  x: Int64
  y: Int64
end

pub def add_into!(mut dst: Vec2, src: Vec2)
  dst.x += src.x
  dst.y += src.y
end

def main -> Int64
  a = Vec2.new(x: 10, y: 20)
  b = Vec2.new(x: 3, y: 4)
  add_into!(mut a, b)
  assert a.x == 13 && a.y == 24
  puts "LAYOUT63_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "LAYOUT63_OK");
    let fn_ir = extract_ir_fn(&art.unopt_ir, "add_into");
    let header = fn_ir.lines().next().unwrap_or("");
    assert!(
        header.contains("noalias") && (header.contains("readonly") || header.contains("%struct.Vec2 %arg_src")),
        "expected MVS `noalias` on mut param and `readonly` or direct-reg on immutable struct param:\n{header}"
    );
}

// ============================================================================
// SECTION 4: GENERICS, TRAITS, EXTEND, MVS, DROP, CLOSURES & RECURSION (21 TESTS)
// ============================================================================

#[test]
fn gen_64_generic_structs_monomorphization_in_ir_and_nm() {
    let art = build_and_run(
        "gen_64",
        r#"module Gen64
struct Box[T]
  val: T
end

impl[T] Box[T]
  def get -> T = @val
  def set!(v: T)
    @val = v
  end
end

struct Pair[A, B]
  first: A
  second: B
end

def main -> Int64
  bi = Box[Int64].new(val: 10)
  bi.set!(42)
  assert bi.get == 42

  bu = Box[UInt8].new(val: 7_u8)
  bu.set!(9_u8)
  assert bu.get == 9_u8

  bs = Box[String].new(val: "hello")
  bs.set!("monomorphized_string_value")
  assert bs.get == "monomorphized_string_value"

  p1 = Pair[Int64, String].new(first: 1, second: "one")
  p2 = Pair[Float64, Bool].new(first: 3.5, second: true)
  assert p1.first == 1 && p1.second == "one"
  assert p2.first == 3.5 && p2.second
  puts "GEN64_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "GEN64_OK");

    // Verify distinct monomorphized struct types in LLVM IR
    for ty in [
        "%struct.Box__i64 = type { i64 }",
        "%struct.Box__u8 = type { i8 }",
        "%struct.Box__DmString = type { %DmString }",
        "%struct.Pair__i64_DmString = type { %DmString, i64 }",
        "%struct.Pair__f64_i1 = type { double, i1 }",
    ] {
        assert!(
            art.unopt_ir.contains(ty),
            "missing monomorphized struct `{ty}` in unopt IR"
        );
    }

    // Verify distinct monomorphized method symbols in binary via `nm`
    let syms = art.nm_symbols();
    assert!(
        syms.contains("Box__i64") && syms.contains("Box__u8") && syms.contains("Box__DmString"),
        "expected distinct monomorphized Box symbols in `nm` output:\n{syms}"
    );
}

#[test]
fn gen_65_generic_functions_monomorphized_symbols_in_ir_and_nm() {
    let art = build_and_run(
        "gen_65",
        r#"module Gen65
struct Tag
  code: Int64
end

def identity[T](x: T) -> T
  x
end

def swap![T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def main -> Int64
  assert identity(42) == 42
  assert identity(2.5) == 2.5
  assert identity("demantoid") == "demantoid"
  t = identity(Tag.new(code: 77))
  assert t.code == 77

  x = 10
  y = 20
  swap!(mut x, mut y)
  assert x == 20 && y == 10

  s1 = "alpha"
  s2 = "omega"
  swap!(mut s1, mut s2)
  assert s1 == "omega" && s2 == "alpha"
  puts "GEN65_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "GEN65_OK");
    let syms = art.nm_symbols();
    assert!(
        syms.contains("identity") && syms.contains("swap"),
        "expected monomorphized generic fn symbols in `nm`:\n{syms}"
    );
    let mono_ident_defs = art
        .unopt_ir
        .lines()
        .filter(|l| l.starts_with("define ") && l.contains("identity"))
        .count();
    assert!(
        mono_ident_defs >= 4,
        "expected at least 4 monomorphized `identity` instantiations (i64, f64, DmString, Tag), got {mono_ident_defs}"
    );
}

#[test]
fn gen_66_nested_generic_structs_and_generic_methods() {
    let out = run_ok(
        "gen_66",
        r#"module Gen66
struct Wrapper[T]
  inner: T
end

impl[T] Wrapper[T]
  def unwrap_val -> T = @inner
  def replace!(v: T)
    @inner = v
  end
end

struct Couple[A, B]
  left: A
  right: B
end

impl[A, B] Couple[A, B]
  def first -> A = @left
  def second -> B = @right
end

def main -> Int64
  c = Couple[Int64, String].new(left: 11, right: "nested_generic_heap_string")
  w = Wrapper[Couple[Int64, String]].new(inner: c)
  got = w.unwrap_val
  assert got.first == 11 && got.second == "nested_generic_heap_string"

  w.replace!(Couple[Int64, String].new(left: 99, right: "replaced"))
  got2 = w.unwrap_val
  assert got2.first == 99 && got2.second == "replaced"
  puts "GEN66_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "GEN66_OK");
}

#[test]
fn trait_67_static_dispatch_monomorphization_across_types_ir() {
    let art = build_and_run(
        "trait_67",
        r#"module Trait67
trait Scorable
  def score -> Int64
end

struct Alpha
  pts: Int64
end

impl Scorable for Alpha
  def score -> Int64 = @pts * 2
end

struct Beta
  base: Int64
  bonus: Int64
end

impl Scorable for Beta
  def score -> Int64 = @base + @bonus
end

def boosted_score(item: Scorable) -> Int64
  item.score + 10
end

def main -> Int64
  a = Alpha.new(pts: 15)
  b = Beta.new(base: 20, bonus: 7)
  assert boosted_score(a) == 40
  assert boosted_score(b) == 37
  puts "TRAIT67_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "TRAIT67_OK");
    let mono_defs = art
        .unopt_ir
        .lines()
        .filter(|l| l.starts_with("define ") && l.contains("boosted_score"))
        .count();
    assert!(
        mono_defs >= 2,
        "expected static monomorphization of boosted_score for Alpha and Beta, got {mono_defs}"
    );
}

#[test]
fn trait_68_custom_enumerable_default_methods_with_yield() {
    let out = run_ok(
        "trait_68",
        r#"module Trait68
import std.col.iter

struct StepSeq
  start: Int64
  count_n: Int64
  step: Int64
end

impl Enumerable[Int64] for StepSeq
  def each
    i = 0
    cur = @start
    while i < @count_n
      yield cur
      cur += @step
      i += 1
    end
  end
end

def main -> Int64
  seq = StepSeq.new(start: 2, count_n: 6, step: 3)
  # Elements: 2, 5, 8, 11, 14, 17
  arr = seq.to_a
  assert arr.size == 6_u64 && arr[0] == 2 && arr[5] == 17

  assert seq.first.unwrap == 2
  assert seq.count == 6
  assert seq.count_if { it > 10 } == 3

  evens = seq.select { it % 2 == 0 }
  assert evens.size == 3_u64 && evens[0] == 2 && evens[1] == 8 && evens[2] == 14

  odds = seq.reject { it % 2 == 0 }
  assert odds.size == 3_u64 && odds[0] == 5 && odds[2] == 17

  doubled = seq.map { it * 2 }
  assert doubled[0] == 4 && doubled[5] == 34

  sum = seq.reduce(0) { |acc, x| acc + x }
  # 2+5+8+11+14+17 = 57
  assert sum == 57

  found = seq.find { it > 9 }
  assert found.unwrap == 11
  assert seq.any? { it == 14 }
  assert seq.all? { it > 0 }
  assert seq.none? { it < 0 }

  taken = seq.take(3)
  assert taken.size == 3_u64 && taken[2] == 8
  dropped = seq.drop(4)
  assert dropped.size == 2_u64 && dropped[0] == 14 && dropped[1] == 17

  # Works directly in `for ... in` too!
  fsum = 0
  for v in seq
    fsum += v
  end
  assert fsum == 57
  puts "TRAIT68_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "TRAIT68_OK");
}

#[test]
fn trait_69_iterator_lazy_combinators_pipeline() {
    let out = run_ok(
        "trait_69",
        r#"module Trait69
import std.col.iter

def main -> Int64
  # range_iter(0, 30) -> step_by(2) -> drop 3 (skip 0,2,4) -> take 5 (6,8,10,12,14)
  dropped = iter.drop_iter(iter.range_iter(0, 30).step_by(2), 3)
  taken = iter.take_iter(take dropped, 5).to_a
  assert taken.size == 5_u64
  assert taken[0] == 6 && taken[1] == 8 && taken[4] == 14

  # ArrayIter[Int64] combinators
  ai = iter.array_iter([5, 10, 15, 20])
  assert ai.reduce(0) { |acc, x| acc + x } == 50

  # Zip + Enumerate combinators (including #22.3 regression: zip_iter(...).enumerate)
  zsum = 0
  for (a, b) in iter.zip_iter(iter.range_iter(1, 4), iter.range_iter(10, 13))
    zsum += a * b
  end
  # 1*10 + 2*11 + 3*12 = 68
  assert zsum == 68

  esum = 0
  for (idx, val) in iter.range_iter(100, 104).enumerate
    esum += idx * 1000 + val
  end
  # (0+100)+(1000+101)+(2000+102)+(3000+103) = 6406
  assert esum == 6406

  # Chained zip_iter(...).enumerate yielding (idx, (a, b))
  chained = 0
  chained_cnt = 0
  for (idx, pair) in iter.zip_iter(iter.range_iter(1, 4), iter.range_iter(10, 13)).enumerate
    (a, b) = pair
    chained += idx * 100 + a * b
    chained_cnt += 1
  end
  # idx=0: 10; idx=1: 122; idx=2: 236 => 368
  assert chained_cnt == 3 && chained == 368
  puts "TRAIT69_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "TRAIT69_OK");
}

#[test]
fn trait_70_delegation_via_field_and_delegate_methods() {
    let out = run_ok(
        "trait_70",
        r##"module Trait70
trait Tracked
  def label -> String
  def bump!
end

struct Meta
  owner: String
  rev: Int64
end

impl Tracked for Meta
  def label -> String = "#{@owner}@#{@rev}"
  def bump!
    @rev += 1
  end
end

struct Doc
  title: String
  meta: Meta
end

impl Tracked for Doc via @meta

struct Note
  body: String
  meta: Meta
end

impl Note
  delegate :label, :bump! to: @meta
end

def main -> Int64
  d = Doc.new(title: "RFC", meta: Meta.new(owner: "alice", rev: 1))
  d.bump!
  d.bump!
  assert d.label == "alice@3"

  n = Note.new(body: "todo", meta: Meta.new(owner: "bob", rev: 5))
  n.bump!
  assert n.label == "bob@6"
  puts "TRAIT70_OK"
  0
end
"##,
    );
    assert_eq!(out.trim(), "TRAIT70_OK");
}

#[test]
fn trait_71_default_params_and_trait_with_std_prelude_printable() {
    let out = run_ok(
        "trait_71",
        r##"module Trait71
import std.prelude

struct Metric
  name: String
  val: Int64
end

impl Printable for Metric
  def to_s -> String = "#{@name}=#{@val}"
end

def make_metric(name: StrView, val: Int64 = 100, scale: Int64 = 1) -> Metric
  Metric.new(name: name.to_string, val: val * scale)
end

def main -> Int64
  m1 = make_metric("cpu")
  m2 = make_metric("mem", 512)
  m3 = make_metric("net", scale: 4)
  assert m1.to_s == "cpu=100"
  assert m2.to_s == "mem=512"
  assert m3.to_s == "net=400"
  prelude.print_printable(m1)
  prelude.print_printable(m2)
  prelude.print_printable(m3)
  0
end
"##,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, vec!["cpu=100", "mem=512", "net=400"]);
}

#[test]
fn extend_72_custom_primitive_methods_and_std_mem_time_units() {
    let out = run_ok(
        "extend_72",
        r#"module Extend72
import std.core.mem
import std.os.time

extend Int64
  def squared -> Int64 = self * self
  def cubed -> Int64 = self * self * self
  def clamp_pos(hi: Int64) -> Int64
    if self < 0
      0
    elsif self > hi
      hi
    else
      self
    end
  end
end

def main -> Int64
  assert 7.squared == 49
  assert 4.cubed == 64
  assert (-5).clamp_pos(10) == 0
  assert 25.clamp_pos(10) == 10
  assert 6.clamp_pos(10) == 6

  # std.core.mem unit extensions
  assert 4.kb == 4096
  assert 2.mb == 2097152
  assert 1.gb == 1073741824
  assert 8_u64.kb == 8192_u64

  # std.os.time unit extensions
  assert 250.ms.as_ms == 250
  assert 3.seconds.as_ms == 3000
  assert 2.minutes.as_secs == 120
  assert 1.hours.as_secs == 3600
  puts "EXTEND72_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "EXTEND72_OK");
}

#[test]
fn drop_73_lifo_scope_exit_nested_blocks_runtime_and_ir() {
    let art = build_and_run(
        "drop_73",
        r#"module Drop73
struct Guard
  id: Int64
end

impl Drop for Guard
  def drop!
    puts "drop:#{@id}"
  end
end

pub def nested_drop_scopes
  _g1 = Guard.new(id: 1)
  _g2 = Guard.new(id: 2)
  if true
    _g3 = Guard.new(id: 3)
    _g4 = Guard.new(id: 4)
    puts "inner"
  end
  puts "after_inner"
end

def main -> Int64
  nested_drop_scopes
  puts "done"
  0
end
"#,
        "-O0",
    );
    let lines: Vec<&str> = art.stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            "inner",
            "drop:4",
            "drop:3",
            "after_inner",
            "drop:2",
            "drop:1",
            "done",
        ]
    );
    let fn_ir = extract_ir_fn(&art.unopt_ir, "nested_drop_scopes");
    let drop_calls = fn_ir.matches("call void @dm_Guard__drop_bang(").count();
    assert!(
        drop_calls >= 4,
        "expected >= 4 explicit RAII drop calls in unopt IR, got {drop_calls}:\n{fn_ir}"
    );
}

#[test]
fn drop_74_early_return_try_err_and_reassignment_drop() {
    let out = run_ok(
        "drop_74",
        r#"module Drop74
struct Res
  id: Int64
end

impl Drop for Res
  def drop!
    puts "drop:#{@id}"
  end
end

def maybe_fail(fail: Bool) -> Result[Int64, StrView]
  return Err("nope") if fail
  Ok(10)
end

def early_ret(flag: Bool) -> Int64
  _a = Res.new(id: 1)
  _b = Res.new(id: 2)
  if flag
    puts "ret_early"
    return 99
  end
  _c = Res.new(id: 3)
  0
end

def try_err_drop -> Result[Int64, StrView]
  _a = Res.new(id: 10)
  _v = try maybe_fail(true)
  _b = Res.new(id: 11)
  Ok(1)
end

def reassign_drop
  r = Res.new(id: 20)
  puts "before_reassign"
  r = Res.new(id: 21)
  puts "after_reassign:#{r.id}"
end

def main -> Int64
  assert early_ret(true) == 99
  r = try_err_drop
  assert r.err?
  reassign_drop
  puts "all_done"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "ret_early",
            "drop:2",
            "drop:1",
            "drop:10",
            "before_reassign",
            "drop:20",
            "after_reassign:21",
            "drop:21",
            "all_done",
        ]
    );
}

#[test]
fn drop_75_take_move_and_return_suppress_caller_double_drop() {
    let out = run_ok(
        "drop_75",
        r#"module Drop75
struct HandleRes
  id: Int64
end

impl Drop for HandleRes
  def drop!
    puts "drop:#{@id}"
  end
end

def make_res(id: Int64) -> HandleRes
  r = HandleRes.new(id: id)
  puts "made:#{r.id}"
  r
end

def consume(take r: HandleRes) -> Int64
  puts "consumed:#{r.id}"
  r.id
end

def main -> Int64
  a = make_res(1)
  b = make_res(2)
  cid = consume(take b)
  assert cid == 2
  puts "after_consume:#{a.id}"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "made:1",
            "made:2",
            "consumed:2",
            "drop:2",
            "after_consume:1",
            "drop:1",
        ]
    );
}

#[test]
fn drop_76_generic_drop_and_nested_field_recursive_drop() {
    let out = run_ok(
        "drop_76",
        r#"module Drop76
struct Leaf
  id: Int64
end

impl Drop for Leaf
  def drop!
    puts "leaf:#{@id}"
  end
end

struct TrackedBox[T]
  tag: Int64
  val: T
end

impl[T] Drop for TrackedBox[T]
  def drop!
    puts "box:#{@tag}"
  end
end

struct Holder
  first: Leaf
  boxed: TrackedBox[Int64]
end

def run_nested
  _h = Holder.new(
    first: Leaf.new(id: 7),
    boxed: TrackedBox[Int64].new(tag: 88, val: 123),
  )
  _bs = TrackedBox[String].new(tag: 99, val: "owned_string_payload")
  puts "in_scope"
end

def main -> Int64
  run_nested
  puts "done"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    // _bs drops first (box:99), then _h drops its fields recursively (box:88 and leaf:7)
    assert_eq!(lines[0], "in_scope");
    assert_eq!(lines[1], "box:99");
    assert!(lines.contains(&"box:88"), "expected generic box:88 drop: {lines:?}");
    assert!(lines.contains(&"leaf:7"), "expected nested leaf:7 drop: {lines:?}");
    assert_eq!(*lines.last().unwrap(), "done");
}

#[test]
fn mvs_77_value_independence_copy_vs_mut_param() {
    let out = run_ok(
        "mvs_77",
        r#"module Mvs77
struct Account
  owner: String
  balance: Int64
end

def deposit!(mut acc: Account, amount: Int64)
  acc.balance += amount
end

def read_only_balance(acc: Account) -> Int64
  acc.balance
end

def main -> Int64
  orig = Account.new(owner: "alice_long_heap_allocated_owner_name", balance: 100)

  # Value copy: mutating copy MUST NOT affect original
  copy = orig
  deposit!(mut copy, 50)
  assert copy.balance == 150
  assert orig.balance == 100
  assert orig.owner == "alice_long_heap_allocated_owner_name"
  assert copy.owner == "alice_long_heap_allocated_owner_name"

  # Mutating orig via `mut` parameter updates caller's orig
  deposit!(mut orig, 25)
  assert read_only_balance(orig) == 125
  assert read_only_balance(copy) == 150
  puts "MVS77_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "MVS77_OK");
}

#[test]
fn mvs_78_aliasing_and_use_after_take_rejected_by_typeck() {
    let alias_err = check_err(
        "mvs_78_alias",
        r#"module MvsAliasBad
struct Acc
  bal: Int64
end

def transfer!(mut from: Acc, mut to: Acc, n: Int64)
  from.bal -= n
  to.bal += n
end

def main -> Int64
  a = Acc.new(bal: 100)
  transfer!(mut a, mut a, 10)
  0
end
"#,
    );
    assert!(
        alias_err.contains("alias") || alias_err.contains("mut") || alias_err.contains("MVS"),
        "expected MVS mutable aliasing error:\n{alias_err}"
    );

    let uaf_err = check_err(
        "mvs_78_take",
        r#"module MvsTakeBad
struct Token
  id: Int64
end

def consume(take t: Token) -> Int64 = t.id

def main -> Int64
  tok = Token.new(id: 5)
  _x = consume(take tok)
  tok.id
end
"#,
    );
    assert!(
        uaf_err.contains("moved") || uaf_err.contains("take") || uaf_err.contains("tok"),
        "expected use-after-take error:\n{uaf_err}"
    );
}

#[test]
fn mvs_79_partial_borrows_uses_fields() {
    let out = run_ok(
        "mvs_79",
        r#"module Mvs79
struct Counter
  step: Int64
  total: Int64
end

impl Counter
  def advance!(uses(mut @total, @step))
    @total += @step
  end

  def current(uses(@total)) -> Int64 = @total
end

def main -> Int64
  c = Counter.new(step: 7, total: 10)
  c.advance!
  c.advance!
  c.advance!
  assert c.current == 31
  puts "MVS79_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "MVS79_OK");
}

#[test]
fn closure_80_inline_blocks_capturing_outer_locals_and_control_flow() {
    let out = run_ok(
        "closure_80",
        r#"module Closure80
def repeat_n(n: Int64)
  i = 0
  while i < n
    yield i
    i += 1
  end
end

def find_first_gt(limit: Int64) -> Int64
  repeat_n(100) do |i|
    return i if i > limit
  end
  -1
end

def main -> Int64
  # Inline zero-GC block capturing and mutating outer locals
  factor = 3
  acc = 0
  repeat_n(6) do |i|
    next if i == 2
    break if i == 5
    acc += i * factor
  end
  # i in {0, 1, 3, 4} => (0 + 1 + 3 + 4) * 3 = 24
  assert acc == 24

  # Early return from inside yield block returns from enclosing function
  assert find_first_gt(41) == 42

  # Implicit `it` and symbol-to-proc `&:size` with outer capture
  scale = 10
  nums = [1, 2, 3, 4]
  scaled = nums.map { it * scale }
  assert scaled[0] == 10 && scaled[3] == 40

  words = ["a", "bb", "ccc"]
  lens = words.map(&:size)
  assert lens[0] == 1_u64 && lens[1] == 2_u64 && lens[2] == 3_u64
  puts "CLOSURE80_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "CLOSURE80_OK");
}

#[test]
fn closure_81_fn_pointers_lambdas_indirect_call_ir_and_capture_rejection() {
    let art = build_and_run(
        "closure_81",
        r#"module Closure81
struct Handler
  f: Fn(Int64) -> Int64
end

def triple(x: Int64) -> Int64 = x * 3

pub def apply_twice(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  f(f(x))
end

def pick_op(mult: Bool) -> Fn(Int64) -> Int64
  if mult
    |x| x * 5
  else
    |x| x + 5
  end
end

def main -> Int64
  # Top-level function pointer & expression lambda
  assert apply_twice(triple, 2) == 18
  assert apply_twice(|n| n + 4, 10) == 18

  # Block lambda with explicit types
  comb: Fn(Int64, Int64) -> Int64 = |a: Int64, b: Int64| -> Int64 do
    a * 10 + b
  end
  assert comb(4, 2) == 42

  # Struct field Fn + array of Fn + returning Fn
  h = Handler.new(f: |x| x * x)
  assert h.f(7) == 49

  table: Array[Fn(Int64) -> Int64] = [triple, |x| x + 1, |x| x - 1]
  assert table[0](5) == 15 && table[1](5) == 6 && table[2](5) == 4

  op1 = pick_op(true)
  op2 = pick_op(false)
  assert op1(6) == 30 && op2(6) == 11
  puts "CLOSURE81_OK"
  0
end
"#,
        "-O0",
    );
    assert_eq!(art.stdout.trim(), "CLOSURE81_OK");
    assert!(
        art.unopt_ir.contains("__dm_lambda_"),
        "expected outlined __dm_lambda_ functions in unopt IR"
    );
    let apply_ir = extract_ir_fn(&art.unopt_ir, "apply_twice");
    assert!(
        apply_ir.contains("call i64 %"),
        "expected indirect call through function pointer in apply_twice:\n{apply_ir}"
    );

    // Negative check: Fn(...) lambdas are zero-alloc function pointers and reject capturing locals
    let cap_err = check_err(
        "closure_81_bad_capture",
        r#"module BadFnCapture
def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)
def main -> Int64
  delta = 7
  apply(|x| x + delta, 10)
end
"#,
    );
    assert!(
        cap_err.contains("cannot capture local variable `delta`"),
        "expected explicit capture rejection diagnostic:\n{cap_err}"
    );
}

#[test]
fn rec_82_direct_recursion_fib_gcd_and_ackermann() {
    let out = run_ok(
        "rec_82",
        r#"module Rec82
def fib(n: Int64) -> Int64
  return n if n <= 1
  fib(n - 1) + fib(n - 2)
end

def gcd(a: Int64, b: Int64) -> Int64
  return a if b == 0
  gcd(b, a % b)
end

def ack(m: Int64, n: Int64) -> Int64
  if m == 0
    n + 1
  elsif n == 0
    ack(m - 1, 1)
  else
    ack(m - 1, ack(m, n - 1))
  end
end

def main -> Int64
  assert fib(0) == 0 && fib(1) == 1 && fib(12) == 144
  assert gcd(1071, 462) == 21
  assert gcd(48, 18) == 6
  assert ack(0, 5) == 6
  assert ack(2, 3) == 9
  assert ack(3, 4) == 125
  puts "REC82_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "REC82_OK");
}

#[test]
fn rec_83_mutual_recursion_even_odd_and_three_state_cycle() {
    let out = run_ok(
        "rec_83",
        r#"module Rec83
def is_even?(n: Int64) -> Bool
  return true if n == 0
  is_odd?(n - 1)
end

def is_odd?(n: Int64) -> Bool
  return false if n == 0
  is_even?(n - 1)
end

def step_a(n: Int64, acc: Int64) -> Int64
  return acc if n <= 0
  step_b(n - 1, acc + 1)
end

def step_b(n: Int64, acc: Int64) -> Int64
  return acc if n <= 0
  step_c(n - 1, acc + 10)
end

def step_c(n: Int64, acc: Int64) -> Int64
  return acc if n <= 0
  step_a(n - 1, acc + 100)
end

def main -> Int64
  assert is_even?(0) && !is_odd?(0)
  assert !is_even?(17) && is_odd?(17)
  assert is_even?(42) && !is_odd?(42)
  # 6 steps: +1, +10, +100, +1, +10, +100 = 222
  assert step_a(6, 0) == 222
  # 4 steps: +1, +10, +100, +1 = 112
  assert step_a(4, 0) == 112
  puts "REC83_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "REC83_OK");
}

#[test]
fn rec_84_tail_call_optimization_ir_o2_loop_and_deep_recursion() {
    let art = build_and_run(
        "rec_84",
        r#"module Rec84
#[target_feature("sse2")]
pub def sum_acc(n: Int64, acc: Int64) -> Int64
  if n <= 0
    acc
  else
    sum_acc(n - 1, acc + n)
  end
end

#[target_feature("sse2")]
pub def fact_acc(n: Int64, acc: Int64) -> Int64
  if n <= 1
    acc
  else
    fact_acc(n - 1, acc * n)
  end
end

def main -> Int64
  assert fact_acc(12, 1) == 479001600
  assert fact_acc(5, 1) == 120
  # Deep recursion n=200_000 verifies TCO eliminates stack growth
  assert sum_acc(200_000, 0) == 20_000_100_000
  assert sum_acc(10, 0) == 55
  puts "REC84_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(art.stdout.trim(), "REC84_OK");

    // Verify codegen emits `tail call` in unopt IR
    let unopt_sum = extract_ir_fn(&art.unopt_ir, "sum_acc");
    assert!(
        unopt_sum.contains("tail call fastcc i64 @dm_fn_sum_acc("),
        "expected `tail call fastcc i64 @dm_fn_sum_acc(` in unopt IR:\n{unopt_sum}"
    );
    let unopt_fact = extract_ir_fn(&art.unopt_ir, "fact_acc");
    assert!(
        unopt_fact.contains("tail call fastcc i64 @dm_fn_fact_acc("),
        "expected `tail call fastcc i64 @dm_fn_fact_acc(` in unopt IR:\n{unopt_fact}"
    );

    // Verify LLVM -O2 eliminates recursive call completely (loop or closed-form)
    let opt_sum = extract_ir_fn(&art.opt_ir, "sum_acc");
    assert!(
        !opt_sum.contains("call i64 @dm_fn_sum_acc("),
        "expected -O2 TCO to eliminate recursive call in sum_acc:\n{opt_sum}"
    );

    let disasm = art.objdump_disasm();
    let fn_asm = extract_objdump_fn(&disasm, "sum_acc");
    assert!(
        !fn_asm.contains("callq") && !fn_asm.contains("\tcall\t"),
        "expected zero recursive call instructions in x86_64 disassembly of sum_acc:\n{fn_asm}"
    );
}
