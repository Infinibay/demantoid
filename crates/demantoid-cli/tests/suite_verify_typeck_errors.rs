//! Comprehensive integration test suite covering:
//! (A) Demantoid's native pure-Rust formal verifier (`dm verify`) positive proofs
//!     AND compiled native execution (`dm run --verified`);
//! (B) Adversarial negative `dm verify` proofs & `specs.lock` drift detection;
//! (C) Compiler frontend negative/error diagnostics (lexer, parser, typechecker,
//!     MVS ownership/aliasing/view/uses/no_alloc checker, exhaustiveness checker,
//!     and verifier-mode restrictions) ensuring clean rejection without panics/ICEs.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TempFile(PathBuf);

impl TempFile {
    fn new(tag: &str, ext: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dm_vte_{tag}_{pid}_{seq}.{ext}"));
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn as_str(&self) -> &str {
        self.0.to_str().expect("temp path must be valid UTF-8")
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dm_vte_dir_{tag}_{pid}_{seq}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn as_str(&self) -> &str {
        self.0.to_str().expect("temp dir path must be valid UTF-8")
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn write_dm(tag: &str, src: &str) -> TempFile {
    let f = TempFile::new(tag, "dm");
    std::fs::write(f.path(), src).expect("write temp .dm file");
    f
}

fn run_dm(args: &[&str]) -> Output {
    Command::new(dm_bin())
        .current_dir(repo_root())
        .args(args)
        .output()
        .expect("execute dm CLI")
}

fn assert_no_ice(out: &Output, ctx: &str) {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !stderr.contains("panicked at")
            && !stderr.contains("RUST_BACKTRACE")
            && out.status.code() != Some(101),
        "{ctx}: compiler panicked / ICEd (exit {:?}):\n{stderr}",
        out.status.code()
    );
}

fn parse_theorem_counts(stdout: &str) -> Option<(usize, usize)> {
    let idx = stdout.find("theorems=")?;
    let rest = &stdout[idx + "theorems=".len()..];
    let end = rest.find(',').unwrap_or(rest.len());
    let (proved, generated) = rest[..end].split_once('/')?;
    Some((proved.trim().parse().ok()?, generated.trim().parse().ok()?))
}

fn assert_verify_pass(tag: &str, src: &str, min_theorems: usize) -> String {
    let f = write_dm(tag, src);
    let out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&out, tag);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "[{tag}] dm verify failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("verifier=PASS"),
        "[{tag}] expected verifier=PASS, got:\n{stdout}"
    );
    let (proved, generated) = parse_theorem_counts(&stdout)
        .unwrap_or_else(|| panic!("[{tag}] could not parse theorem counts from:\n{stdout}"));
    assert!(
        proved == generated && proved >= min_theorems,
        "[{tag}] expected >= {min_theorems} proved theorems (all proved), got {proved}/{generated}:\n{stdout}"
    );
    stdout
}

fn assert_verify_and_run_pass(tag: &str, src: &str, min_theorems: usize, expected_stdout: &str) {
    let f = write_dm(tag, src);

    // 1. Native formal verification
    let v_out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&v_out, tag);
    let v_stdout = String::from_utf8_lossy(&v_out.stdout);
    let v_stderr = String::from_utf8_lossy(&v_out.stderr);
    assert!(
        v_out.status.success(),
        "[{tag}] dm verify failed:\nstdout:\n{v_stdout}\nstderr:\n{v_stderr}"
    );
    assert!(
        v_stdout.contains("verifier=PASS"),
        "[{tag}] expected verifier=PASS:\n{v_stdout}"
    );
    let (proved, generated) = parse_theorem_counts(&v_stdout)
        .unwrap_or_else(|| panic!("[{tag}] could not parse theorems:\n{v_stdout}"));
    assert!(
        proved == generated && proved >= min_theorems,
        "[{tag}] expected >= {min_theorems} proved theorems, got {proved}/{generated}"
    );

    // 2. Compiled native execution under `--verified` gate
    let r_out = run_dm(&["run", "--verified", f.as_str()]);
    assert_no_ice(&r_out, tag);
    let r_stdout = String::from_utf8_lossy(&r_out.stdout);
    let r_stderr = String::from_utf8_lossy(&r_out.stderr);
    assert!(
        r_out.status.success(),
        "[{tag}] dm run --verified failed:\nstdout:\n{r_stdout}\nstderr:\n{r_stderr}"
    );
    assert_eq!(
        r_stdout.trim(),
        expected_stdout.trim(),
        "[{tag}] unexpected runtime output"
    );
}

fn assert_verify_fail(tag: &str, src: &str, expected_substr: Option<&str>) {
    let f = write_dm(tag, src);

    // Confirm the file parses and typechecks cleanly so the failure is strictly in `dm verify`
    let c_out = run_dm(&["check", f.as_str()]);
    assert_no_ice(&c_out, tag);
    assert!(
        c_out.status.success(),
        "[{tag}] adversarial verify test MUST typecheck cleanly first, but dm check failed:\n{}",
        String::from_utf8_lossy(&c_out.stderr)
    );

    let v_out = run_dm(&["verify", f.as_str()]);
    assert_no_ice(&v_out, tag);
    let v_stdout = String::from_utf8_lossy(&v_out.stdout);
    let v_stderr = String::from_utf8_lossy(&v_out.stderr);
    assert!(
        !v_out.status.success(),
        "[{tag}] dm verify MUST reject broken contract, but it PASSED:\n{v_stdout}"
    );
    assert!(
        !v_stderr.trim().is_empty(),
        "[{tag}] expected diagnostic on stderr"
    );
    if let Some(sub) = expected_substr {
        assert!(
            v_stderr.contains(sub),
            "[{tag}] expected `{sub}` in verifier diagnostic:\n{v_stderr}"
        );
    }
}

fn assert_check_fail(tag: &str, src: &str, expected_substr: &str) {
    let f = write_dm(tag, src);
    let out = run_dm(&["check", f.as_str()]);
    assert_no_ice(&out, tag);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "[{tag}] dm check MUST reject invalid program, but succeeded:\n{}",
        String::from_utf8_lossy(&out.stdout)
    );
    assert!(
        stderr.contains(expected_substr),
        "[{tag}] expected `{expected_substr}` in dm check stderr:\n{stderr}"
    );
}

fn assert_build_fail(tag: &str, src: &str, expected_substr: &str) {
    let f = write_dm(tag, src);
    let bin = TempFile::new(&format!("{tag}_bin"), "out");
    let out = run_dm(&["build", f.as_str(), "-o", bin.as_str()]);
    assert_no_ice(&out, tag);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success(),
        "[{tag}] dm build MUST reject invalid program, but succeeded"
    );
    assert!(
        !bin.path().exists(),
        "[{tag}] no output binary may exist when dm build fails"
    );
    assert!(
        stderr.contains(expected_substr),
        "[{tag}] expected `{expected_substr}` in dm build stderr:\n{stderr}"
    );
}

// ============================================================================
// PART A: Positive `dm verify` + Compiled Native Execution Tests (28 tests)
// ============================================================================

#[test]
fn verify_pos_lia_arithmetic_bounds_and_clamp() {
    let src = r##"
module PosLiaBounds

verified total def max_i64(a: Int64, b: Int64) -> res: Int64
  ensures res >= a && res >= b
  ensures res == a || res == b
  if a >= b then a else b end
end

verified total def clamp_i64(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi
  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end

verified total def abs_safe(x: Int64) -> res: Int64
  requires x > Int64::MIN
  ensures  res >= 0
  ensures  res == x || res == -x
  if x < 0 then -x else x end
end

def main -> Int64
  puts "#{max_i64(3, 9)},#{clamp_i64(150, 0, 100)},#{abs_safe(-42)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_lia_bounds", src, 5, "9,100,42");
}

#[test]
fn verify_pos_gmi_divisibility_and_nonlinear_percentile() {
    let src = r##"
module PosGmiNonlinear

verified total def unclamped_percentile(p: Int64, n: Int64) -> res: Int64
  requires p >= 0 && p <= 100 && n > 0 && n <= 1_000_000
  ensures  res >= 0 && res < n
  (p * (n - 1)) / 100
end

verified total def div400_implies_div4(y: Int64) -> res: Int64
  requires y >= 0 && (y % 400) == 0
  ensures  res == 0
  y % 4
end

verified total def neg_mod_sign(x: Int64) -> res: Int64
  requires x <= 0
  ensures  res <= 0 && res > -4
  x % 4
end

def main -> Int64
  puts "#{unclamped_percentile(95, 200)},#{div400_implies_div4(2000)},#{neg_mod_sign(-7)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_gmi_nl", src, 6, "189,0,-3");
}

#[test]
fn verify_pos_width_aware_div_safe_all_signed_widths() {
    let src = r##"
module PosWidthDiv

verified total def div_i8(a: Int8, b: Int8) -> res: Int8
  requires b != 0 && !(a == Int8::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def div_i16(a: Int16, b: Int16) -> res: Int16
  requires b != 0 && !(a == Int16::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def div_i32(a: Int32, b: Int32) -> res: Int32
  requires b != 0 && !(a == Int32::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def div_i64(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def div_u64(a: UInt64, b: UInt64) -> res: UInt64
  requires b > 0
  ensures  res <= a
  a / b
end

def main -> Int64
  puts "#{div_i8(-20_i8, 3_i8)},#{div_i16(-100_i16, 7_i16)},#{div_i32(500_i32, 9_i32)},#{div_i64(100, 6)},#{div_u64(100_u64, 4_u64)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_width_div", src, 10, "-6,-14,55,16,25");
}

#[test]
fn verify_pos_u128_widening_and_to_u64_exact_cast() {
    let src = r##"
module PosU128Exact

type BasisPoints = UInt64 where self <= 10_000

verified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64
  ensures fee <= amount
  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000
  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128
  wide.to_u64_exact
end

verified total def safe_u128_div(a: UInt128, d: UInt64) -> res: UInt128
  requires d > 0
  ensures  res <= a
  a / d.to_u128
end

def main -> Int64
  f1 = compute_fee(50_000_u64, 250_u64)
  f2 = safe_u128_div(1000_u128, 8_u64)
  puts "#{f1},#{f2}"
  0
end
"##;
    assert_verify_and_run_pass("pos_u128_exact", src, 4, "1250,125");
}

#[test]
fn verify_pos_checked_arith_runtime_overflow_and_normal() {
    let src = r##"
module PosCheckedArith

verified total def checked_add_u64_safe(a: UInt64, b: UInt64) -> res: UInt64
  ensures res >= a || res == 0_u64
  a.checked_add(b) or return 0_u64
end

def main -> Int64
  ok_add = 50_u64.checked_add(30_u64) ?? 0_u64
  ov_add = UInt64::MAX.checked_add(1_u64) ?? 999_u64
  ok_sub = 50_u64.checked_sub(20_u64) ?? 0_u64
  uf_sub = 5_u64.checked_sub(10_u64) ?? 888_u64
  ok_mul = 7_i64.checked_mul(6_i64) ?? 0
  ov_mul = Int64::MAX.checked_mul(2_i64) ?? -777
  ok_div = 42_i64.checked_div(6_i64) ?? 0
  z_div  = 42_i64.checked_div(0_i64) ?? -666
  m_div  = Int64::MIN.checked_div(-1_i64) ?? -555
  v_fn   = checked_add_u64_safe(100_u64, 25_u64)
  puts "#{ok_add},#{ov_add},#{ok_sub},#{uf_sub},#{ok_mul},#{ov_mul},#{ok_div},#{z_div},#{m_div},#{v_fn}"
  0
end
"##;
    assert_verify_and_run_pass(
        "pos_checked_arith",
        src,
        1,
        "80,999,30,888,42,-777,7,-666,-555,125",
    );
}

#[test]
fn verify_pos_overflow_safety_bounded_arith_and_u8() {
    let src = r##"
module PosOverflowSafe

verified total def bounded_linear(x: Int64, y: Int64) -> res: Int64
  requires x >= -1_000_000 && x <= 1_000_000
  requires y >= -1_000_000 && y <= 1_000_000
  ensures  res == 2 * x - y
  (x + x) - y
end

verified total def safe_u8_avg(a: UInt8, b: UInt8) -> res: UInt8
  requires a <= 120_u8 && b <= 120_u8
  ensures  res <= 120_u8
  (a + b) / 2_u8
end

def main -> Int64
  puts "#{bounded_linear(15, 7)},#{safe_u8_avg(80_u8, 40_u8)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_overflow_safe", src, 4, "23,60");
}

#[test]
fn verify_pos_bitwise_masks_xor_or_and_bounds() {
    let src = r##"
module PosBitwiseMasks

verified total def low_byte(x: Int64) -> res: Int64
  ensures res >= 0 && res <= 255
  x & 255
end

verified total def low_nibble(x: UInt64) -> res: UInt64
  ensures res <= 15_u64
  x & 15_u64
end

verified total def set_low_bit(x: UInt64) -> res: UInt64
  requires x <= 1024_u64
  ensures  res >= 1_u64
  x | 1_u64
end

verified total def invert_byte(b: UInt8) -> res: UInt8
  ensures res <= 255_u8
  b ^ 255_u8
end

def main -> Int64
  puts "#{low_byte(515)},#{low_nibble(0xAB_u64)},#{set_low_bit(10_u64)},#{invert_byte(0x0F_u8)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_bitwise_masks", src, 4, "3,11,11,240");
}

#[test]
fn verify_pos_bitwise_shifts_and_power_of_two_alignment() {
    let src = r##"
module PosShiftsAlign

verified total def page_aligned?(addr: UInt64) -> res: Bool
  ensures res == ((addr % 4096_u64) == 0_u64)
  (addr & 4095_u64) == 0_u64
end

verified total def div8_shr(x: UInt64) -> res: UInt64
  ensures res == x / 8_u64 && res * 8_u64 <= x
  x >> 3
end

verified total def mul4_shl(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1_000_000
  ensures  res == x * 4 && (res % 4) == 0
  x << 2
end

verified total def align16_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 16_u64
  ensures  res >= addr && res < addr + 16_u64 && (res % 16_u64) == 0_u64
  rem = addr % 16_u64
  if rem == 0_u64
    addr
  else
    addr + (16_u64 - rem)
  end
end

def main -> Int64
  puts "#{page_aligned?(8192_u64)},#{div8_shr(65_u64)},#{mul4_shl(12)},#{align16_up(19_u64)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_shifts_align", src, 6, "true,8,48,32");
}

#[test]
fn verify_pos_if_elsif_else_chains_and_short_circuit_guards() {
    let src = r##"
module PosElsifShortCircuit

verified total def classify(x: Int64) -> res: Int64
  ensures res >= -1 && res <= 2
  ensures (x < 0 ==> res == -1)
  ensures (x == 0 ==> res == 0)
  ensures (x > 0 && x <= 10 ==> res == 1)
  ensures (x > 10 ==> res == 2)
  if x < 0
    -1
  elsif x == 0
    0
  elsif x <= 10
    1
  else
    2
  end
end

verified total def guarded_and(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)
  b != 0 && (a / b) > 0
end

verified total def guarded_or(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)
  b == 0 || (a / b) >= 0
end

def main -> Int64
  puts "#{classify(-5)},#{classify(0)},#{classify(7)},#{classify(99)},#{guarded_and(10, 0)},#{guarded_or(10, 0)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_elsif_sc", src, 7, "-1,0,1,2,false,true");
}

#[test]
fn verify_pos_match_literals_or_and_range_patterns() {
    let src = r##"
module PosMatchPatterns

verified total def days_in_month(m: Int64) -> res: Int64
  requires 1 <= m <= 12
  ensures  28 <= res <= 31
  ensures  (m in (4, 6, 9, 11) ==> res == 30)
  ensures  (m == 2 ==> res == 28)
  case m
  when 4, 6, 9, 11
    30
  when 2
    28
  when _
    31
  end
end

verified total def bucket(x: Int64) -> res: Int64
  ensures 0 <= res <= 3
  ensures (x in 0..9 ==> res == 1)
  ensures (x in 10..=19 ==> res == 2)
  ensures (x in 20...30 ==> res == 3)
  match x
  when 0..9
    1
  when 10..=19
    2
  when 20...30
    3
  when _
    0
  end
end

verified total def range_guarded_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)
  match b
  when -1..0
    0
  when _
    a / b
  end
end

def main -> Int64
  puts "#{days_in_month(2)},#{days_in_month(6)},#{bucket(15)},#{bucket(29)},#{bucket(30)},#{range_guarded_div(20, 4)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_match_pats", src, 9, "28,30,2,3,0,5");
}

#[test]
fn verify_pos_match_option_result_and_adt_variants() {
    let src = r##"
module PosAdtMatch

enum CheckErr = NonPositive | TooLarge

struct Token
  index: Size
end

verified total def validate(x: Int64) -> res: Result[Int64, CheckErr]
  ensures match res
    when Ok(v) then v > 0 && v <= 100 && v == x
    when Err(_) then x <= 0 || x > 100
  end
  return Err(CheckErr::NonPositive) if x <= 0
  return Err(CheckErr::TooLarge) if x > 100
  Ok(x)
end

verified total def make_token(i: Size, cap: Size) -> res: Token?
  ensures match res
    when Some(tok) then tok.index == i && tok.index < cap
    when None then i >= cap
  end
  return nil if i >= cap
  Token.new(index: i)
end

def main -> Int64
  r1 = match validate(42)
    when Ok(v) then v
    when Err(_) then -1
  end
  r2 = match validate(0)
    when Ok(v) then v
    when Err(_) then -1
  end
  t = match make_token(3, 8)
    when Some(tok) then tok.index.to_i64
    when None then -1
  end
  puts "#{r1},#{r2},#{t}"
  0
end
"##;
    assert_verify_and_run_pass("pos_adt_match", src, 2, "42,-1,3");
}

#[test]
fn verify_pos_nil_checks_and_guarded_returns_if_unless() {
    let src = r##"
module PosGuardedReturns

verified total def safe_ratio_if(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)
  return 0 if b == 0
  a / b
end

verified total def safe_ratio_unless(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)
  return 0 unless b != 0
  a / b
end

verified total def opt_nil_gate(flag: Bool, x: Int64) -> res: Int64?
  ensures flag ==> res != nil
  ensures !flag ==> res == nil
  return nil unless flag
  x
end

def main -> Int64
  v = opt_nil_gate(true, 77) ?? 0
  w = opt_nil_gate(false, 77) ?? 9
  puts "#{safe_ratio_if(21, 3)},#{safe_ratio_unless(21, 0)},#{v},#{w}"
  0
end
"##;
    assert_verify_and_run_pass("pos_guarded_ret", src, 8, "7,0,77,9");
}

#[test]
fn verify_pos_ternary_chained_comparisons_and_in_not_in() {
    let src = r##"
module PosTernaryChainedIn

verified total def min_ternary(a: Int64, b: Int64) -> res: Int64
  ensures res <= a && res <= b
  ensures res == a || res == b
  a < b ? a : b
end

verified total def scale_chained(bits: Int64) -> res: Int64
  requires 0 <= bits <= 8
  ensures  0 <= res <= 16
  bits * 2
end

verified total def is_digit(x: Int64) -> res: Bool
  ensures (x in 0..9 ==> res == true)
  ensures (x not in 0..9 ==> res == false)
  x in 0..9
end

verified total def safe_not_in_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)
  return a / b if b not in -1..0
  0
end

def main -> Int64
  puts "#{min_ternary(12, 5)},#{scale_chained(6)},#{is_digit(7)},#{is_digit(12)},#{safe_not_in_div(30, 5)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_ternary_in", src, 8, "5,12,true,false,6");
}

#[test]
fn verify_pos_struct_direct_invariants_and_ring_buffer() {
    let src = r##"
module PosStructInvRing

const RING_CAP: Size = 2

struct Ring2
  data: FixedArray[UInt8, 2]
  head: Size
  len: Size

  invariant @head < RING_CAP
  invariant @len <= RING_CAP
end

impl Ring2
  verified total def push!(b: UInt8) -> pushed: Bool
    ensures pushed  ==> @len == old(@len) + 1
    ensures !pushed ==> @len == old(@len)
    return false if @len == RING_CAP
    dist = RING_CAP - @head
    tail = if @len < dist then @head + @len else @len - dist end
    @data[tail] = b
    @len += 1
    true
  end

  verified total def pop! -> res: UInt8?
    ensures old(@len) == 0 ==> (res == nil && @len == 0)
    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)
    return nil if @len == 0
    v = @data[@head]
    @head = if @head + 1 == RING_CAP then 0 else @head + 1 end
    @len -= 1
    v
  end
end

def main -> Int64
  r = Ring2.new(data: FixedArray.filled(0_u8), head: 0, len: 0)
  p1 = r.push!(11_u8)
  p2 = r.push!(22_u8)
  p3 = r.push!(33_u8)
  v1 = r.pop! ?? 0_u8
  puts "#{p1},#{p2},#{p3},#{v1},#{r.len}"
  0
end
"##;
    assert_verify_and_run_pass("pos_struct_ring", src, 6, "true,true,false,11,1");
}

#[test]
fn verify_pos_const_generic_struct_invariants() {
    let src = r##"
module PosConstGenInv

struct Ring[const N: Size]
  data: FixedArray[UInt8, N]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push!(b: UInt8) -> pushed: Bool
    ensures pushed  ==> @len == old(@len) + 1
    ensures !pushed ==> @len == old(@len)
    return false if @len == N
    dist = N - @head
    tail = if @len < dist then @head + @len else @len - dist end
    @data[tail] = b
    @len += 1
    true
  end
end
"##;
    assert_verify_pass("pos_const_gen_inv", src, 4);
}

#[test]
fn verify_pos_nested_struct_invariants_preserved() {
    let src = r##"
module PosNestedStructInv

const INNER_CAP: Size = 4

struct Inner4
  len: Size
  invariant @len <= INNER_CAP
end

impl Inner4
  verified total def inc_bounded! -> ok: Bool
    ensures ok  ==> @len == old(@len) + 1
    ensures !ok ==> @len == old(@len)
    return false if @len == INNER_CAP
    @len += 1
    true
  end

  verified total def reset!
    ensures @len == 0
    @len = 0
  end
end

struct Outer
  buf: Inner4
end

impl Outer
  verified total def step! -> ok: Bool
    @buf.inc_bounded!()
  end

  verified total def clear!
    @buf.reset!()
  end
end

def main -> Int64
  o = Outer.new(buf: Inner4.new(len: 0))
  a = o.step!
  b = o.step!
  l1 = o.buf.len
  o.clear!
  puts "#{a},#{b},#{l1},#{o.buf.len}"
  0
end
"##;
    assert_verify_and_run_pass("pos_nested_inv", src, 6, "true,true,2,0");
}

#[test]
fn verify_pos_struct_update_with_syntax() {
    let src = r##"
module PosStructUpdate

struct ServerCfg
  port: Int64
  retries: Int64
  tls: Bool
end

verified total def enable_https(cfg: ServerCfg) -> res: ServerCfg
  ensures res.port == 443
  ensures res.retries == cfg.retries
  ensures res.tls == true
  cfg with { port: 443, tls: true }
end

def main -> Int64
  c0 = ServerCfg.new(port: 80, retries: 3, tls: false)
  c1 = enable_https(c0)
  puts "#{c1.port},#{c1.retries},#{c1.tls}"
  0
end
"##;
    assert_verify_and_run_pass("pos_struct_with", src, 3, "443,3,true");
}

#[test]
fn verify_pos_struct_destructuring_and_rename() {
    let src = r##"
module PosStructDestruct

struct Pair
  a: Int64
  b: Int64
end

verified total def safe_pair_div(p: Pair, use_rename: Bool) -> res: Int64
  requires !(p.a == Int64::MIN && p.b == -1)
  ensures  (p.b == 0 ==> res == 0)
  ensures  (p.b != 0 && use_rename ==> res == p.a / p.b)
  if use_rename
    { a: num, b: den } = p
    return 0 if den == 0
    num / den
  else
    { a, b } = p
    return 0 if b == 0
    a / b
  end
end

def main -> Int64
  p1 = Pair.new(a: 42, b: 6)
  p2 = Pair.new(a: 42, b: 0)
  puts "#{safe_pair_div(p1, true)},#{safe_pair_div(p1, false)},#{safe_pair_div(p2, true)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_struct_destruct", src, 4, "7,7,0");
}

#[test]
fn verify_pos_inline_where_refinements_and_refined_aliases() {
    let src = r##"
module PosInlineWhere

type Percent = Int64 where self >= 0 && self <= 100

verified total def complement(p: Percent) -> res: Percent
  ensures res + p == 100
  100 - p
end

verified total def double_small(x: Int64 where 0 <= x <= 50) -> res: Int64 where 0 <= res <= 100
  x + x
end

def main -> Int64
  puts "#{complement(35)},#{double_small(25)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_inline_where", src, 4, "65,50");
}

#[test]
fn verify_pos_mvs_mut_struct_transforms_with_old() {
    let src = r##"
module PosMvsMutOld

struct Account
  balance: UInt64
end

verified total def transfer!(mut from: Account, mut to: Account, amount: UInt64)
  requires from.balance >= amount
  requires to.balance <= UInt64::MAX - amount
  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)
  ensures  from.balance == old(from.balance) - amount
  ensures  to.balance   == old(to.balance) + amount
  from.balance -= amount
  to.balance   += amount
end

verified total def maybe_debit!(mut w: Account, amt: UInt64)
  ensures (old(w.balance) < amt ==> w.balance == old(w.balance))
  ensures (old(w.balance) >= amt ==> w.balance == old(w.balance) - amt)
  return if w.balance < amt
  w.balance -= amt
end

def main -> Int64
  a = Account.new(balance: 500_u64)
  b = Account.new(balance: 200_u64)
  transfer!(mut a, mut b, 150_u64)
  maybe_debit!(mut b, 50_u64)
  maybe_debit!(mut b, 999_u64)
  puts "#{a.balance},#{b.balance}"
  0
end
"##;
    assert_verify_and_run_pass("pos_mvs_mut_old", src, 5, "350,300");
}

#[test]
fn verify_pos_while_loop_invariant_and_decreases() {
    let src = r##"
module PosWhileLoop

verified total def count_to(n: Size) -> res: Size
  ensures res == n
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 1
  end
  i
end

verified total def double_via_loop(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10_000
  ensures  res == 2 * n
  i: Int64 = 0
  acc: Int64 = 0
  while i < n
    invariant 0 <= i <= n
    invariant acc == 2 * i
    decreases n - i
    acc += 2
    i += 1
  end
  acc
end

def main -> Int64
  puts "#{count_to(12)},#{double_via_loop(15)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_while_loop", src, 8, "12,30");
}

#[test]
fn verify_pos_while_loop_forall_half_open_range() {
    let src = r##"
module PosWhileForall

const SLAB_CAP: Size = 3

struct SlotToken
  index: Size
end

struct TinySlab3
  used: FixedArray[Bool, 3]
  free_count: Size

  invariant @free_count <= SLAB_CAP
  invariant @free_count == @used.view.count(|u| !u)
end

impl TinySlab3
  verified total def alloc! -> res: SlotToken?
    ensures match res
      when Some(tok) then tok.index < SLAB_CAP && @used[tok.index] && @free_count == old(@free_count) - 1
      when None      then @free_count == 0
    end
    return nil if @free_count == 0
    i: Size = 0
    while i < SLAB_CAP
      invariant i <= SLAB_CAP
      invariant forall k in 0...i: @used[k]
      decreases SLAB_CAP - i
      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return SlotToken.new(index: i)
      end
      i += 1
    end
    nil
  end
end

def main -> Int64
  s = TinySlab3.new(used: FixedArray.filled(false), free_count: 3)
  t0 = match s.alloc!
    when Some(tok) then tok.index.to_i64
    when None then -1
  end
  t1 = match s.alloc!
    when Some(tok) then tok.index.to_i64
    when None then -1
  end
  puts "#{t0},#{t1},#{s.free_count}"
  0
end
"##;
    assert_verify_and_run_pass("pos_while_forall", src, 6, "0,1,1");
}

#[test]
fn verify_pos_field_granular_array_select_store_row() {
    let src = r##"
module PosArrayRow

struct Slot
  tag: Int64
  val: UInt64
end

struct Table
  slots: Array[Slot]
end

impl Table
  verified total def update_val_preserve_sibling!(i: Size, j: Size, v: UInt64)
    requires i < @slots.size && j < @slots.size
    requires i != j
    ensures  @slots[i].val == v
    ensures  @slots[i].tag == old(@slots[i].tag)
    ensures  @slots[j].val == old(@slots[j].val)
    @slots[i].val = v
  end
end

def main -> Int64
  t = Table.new(slots: [Slot.new(tag: 7, val: 10_u64), Slot.new(tag: 9, val: 20_u64)])
  t.update_val_preserve_sibling!(0, 1, 99_u64)
  puts "#{t.slots[0].tag},#{t.slots[0].val},#{t.slots[1].val}"
  0
end
"##;
    assert_verify_and_run_pass("pos_array_row", src, 3, "7,99,20");
}

#[test]
fn verify_pos_loop_break_next_return_continuations() {
    let src = r##"
module PosLoopContinuations

verified total def count_evens_with_next(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000
  ensures  res >= 0 && res <= n
  i: Int64 = 0
  hits: Int64 = 0
  while i < n
    invariant 0 <= i <= n
    invariant 0 <= hits <= i
    decreases n - i
    cur = i
    i += 1
    next if (cur % 2) != 0
    hits += 1
  end
  hits
end

verified total def break_safe_div_in_loop(n: Int64, cap: Int64) -> res: Int64
  requires n >= 0 && cap >= 1 && n <= 1000
  ensures  res == 0
  i: Int64 = 1
  while i <= n
    invariant 1 <= i <= n + 1
    decreases n + 1 - i
    _q = 100 / i
    break if i == cap
    i += 1
  end
  0
end

verified total def early_return_in_loop(n: Int64, target: Int64) -> res: Int64
  requires n >= 0 && n <= 1000
  ensures  res >= 0 && res <= n
  i: Int64 = 0
  while i < n
    invariant 0 <= i <= n
    decreases n - i
    return i if i == target
    i += 1
  end
  i
end

def main -> Int64
  puts "#{count_evens_with_next(10)},#{break_safe_div_in_loop(10, 4)},#{early_return_in_loop(10, 6)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_loop_ctrl", src, 12, "5,0,6");
}

#[test]
fn verify_pos_recursive_decreases_termination() {
    let src = r##"
module PosRecDecreases

verified total def count_down(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res == 0
  if n == 0
    0
  else
    count_down(n - 1)
  end
end

verified total def step_sum(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000
  decreases n
  ensures res == n
  if n == 0
    0
  else
    1 + step_sum(n - 1)
  end
end

def main -> Int64
  puts "#{count_down(5)},#{step_sum(8)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_rec_dec", src, 6, "0,8");
}

#[test]
fn verify_pos_spec_def_and_proof_seq_sum_lemma() {
    let src = r##"
module PosSpecProofLemma

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TxErr = Insufficient | Overflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def transfer_by_index!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TxErr]
    requires i < @accounts.size && j < @accounts.size
    requires i != j
    ensures  total_supply == old(total_supply)

    from_acc = @accounts[i]
    to_acc   = @accounts[j]
    return Err(TxErr::Insufficient) if from_acc.balance < amount
    new_to = to_acc.balance.checked_add(amount) or return Err(TxErr::Overflow)

    @accounts[i].balance = from_acc.balance - amount
    @accounts[j].balance = new_to

    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end

def main -> Int64
  l = Ledger.new(accounts: [Account.new(balance: 100_u64), Account.new(balance: 50_u64)])
  _r = l.transfer_by_index!(0, 1, 30_u64)
  puts "#{l.accounts[0].balance},#{l.accounts[1].balance}"
  0
end
"##;
    assert_verify_and_run_pass("pos_spec_proof", src, 2, "70,80");
}

#[test]
fn verify_pos_call_site_requires_and_named_args() {
    let src = r##"
module PosCallSiteReqs

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500 && res * 2 <= x
  x / 2
end

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  ensures  res == a / b
  a / b
end

verified total def caller(n: Int64) -> res: Int64
  requires n >= 0 && n <= 500
  ensures  res >= 5 && res <= 505
  checked_half(n * 2) + div_req(b: 2, a: 10)
end

def main -> Int64
  puts "#{caller(20)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_call_reqs", src, 6, "25");
}

#[test]
fn verify_pos_verified_methods_in_impl_and_extend() {
    let src = r##"
module PosImplAndExtend

struct Counter
  val: Int64
end

impl Counter
  verified total def add!(delta: Int64)
    requires delta >= 0 && delta <= 1000
    requires @val >= 0 && @val <= 1_000_000
    ensures  @val == old(@val) + delta
    @val += delta
  end
end

extend Int64
  verified total def clamped_nonneg -> res: Int64
    ensures res >= 0
    ensures (self >= 0 ==> res == self)
    if self < 0 then 0 else self end
  end
end

def main -> Int64
  c = Counter.new(val: 10)
  c.add!(25)
  puts "#{c.val},#{(-7).clamped_nonneg},#{14.clamped_nonneg}"
  0
end
"##;
    assert_verify_and_run_pass("pos_impl_extend", src, 3, "35,0,14");
}

#[test]
fn verify_pos_verified_defs_in_nested_modules_and_consts() {
    let src = r##"
module PosOuterMod

module InnerMath
  pub const MIN_HDR: Int64 = 16
  pub const ZERO_CODE: Int64 = 0

  pub verified total def payload_len(total: Int64) -> res: Int64
    ensures res >= 0
    return 0 if total < MIN_HDR
    total - MIN_HDR
  end

  pub verified total def safe_inv(x: Int64) -> res: Int64
    requires x >= 0
    ensures  x == 0 ==> res == 0
    ensures  x > 0 ==> res == 100 / x
    match x
    when ZERO_CODE
      0
    when _
      100 / x
    end
  end
end

def main -> Int64
  puts "#{payload_len(40)},#{payload_len(10)},#{safe_inv(5)},#{safe_inv(0)}"
  0
end
"##;
    assert_verify_and_run_pass("pos_nested_mod", src, 4, "24,0,20,0");
}

#[test]
fn verify_pos_emit_certificate_and_audit_json() {
    let src = r##"
module PosCertAudit

verified total def inc_bounded(x: Int64) -> res: Int64
  requires x >= 0 && x < 1000
  ensures  res == x + 1
  x + 1
end

def main -> Int64 = inc_bounded(41)
"##;
    let f = write_dm("pos_cert_audit", src);
    let cert_dir = TempDir::new("pos_cert");

    let v_out = run_dm(&["verify", f.as_str(), "--emit-cert", cert_dir.as_str()]);
    assert_no_ice(&v_out, "pos_cert_audit");
    assert!(
        v_out.status.success(),
        "dm verify --emit-cert failed:\n{}",
        String::from_utf8_lossy(&v_out.stderr)
    );
    let cert_files: Vec<PathBuf> = std::fs::read_dir(cert_dir.path())
        .expect("read cert dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    assert!(!cert_files.is_empty(), "expected emitted certificate file");
    let cert_text = std::fs::read_to_string(&cert_files[0]).expect("read cert");
    assert!(cert_text.contains("[PROVED]"), "certificate missing [PROVED]:\n{cert_text}");
    assert!(!cert_text.contains("sorry"), "certificate must not contain sorry");

    let a_out = run_dm(&["audit", "--json", f.as_str()]);
    assert_no_ice(&a_out, "pos_audit_json");
    assert!(a_out.status.success());
    let a_stdout = String::from_utf8_lossy(&a_out.stdout);
    assert!(a_stdout.contains("\"module\": \"PosCertAudit\""), "{a_stdout}");
    assert!(a_stdout.contains("\"verified_fns\": 1"), "{a_stdout}");
    assert!(a_stdout.contains("\"specs_hash\":"), "{a_stdout}");
}

// ============================================================================
// PART B: Adversarial NEGATIVE `dm verify` & `specs.lock` Drift Tests (32 tests)
// ============================================================================

#[test]
fn verify_neg_off_by_one_forall_exclusive_to_inclusive() {
    let src = r##"
module NegOffByOneForall

struct Buf[const N: Size]
  flags: FixedArray[Bool, N]
end

impl[const N: Size] Buf[N]
  verified total def bad_promote(n: Size) -> Bool
    requires n < N
    requires forall k in 0...n: @flags[k]
    ensures  forall k in 0..n: @flags[k]
    true
  end
end
"##;
    assert_verify_fail("neg_forall_offby1", src, Some("error[V00"));
}

#[test]
fn verify_neg_off_by_one_loop_scan_misses_last_slot() {
    let src = r##"
module NegOffByOneLoop

struct SlotToken
  index: Size
end

struct Slab[const CAP: Size]
  used: FixedArray[Bool, CAP]
  free_count: Size

  invariant CAP > 0
  invariant @free_count <= CAP
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAP: Size] Slab[CAP]
  verified total def bad_alloc! -> res: SlotToken?
    ensures match res
      when Some(tok) then tok.index < CAP && @used[tok.index] && @free_count == old(@free_count) - 1
      when None      then @free_count == 0
    end
    return nil if @free_count == 0
    i: Size = 0
    while i < CAP - 1
      invariant i <= CAP - 1
      invariant forall k in 0...i: @used[k]
      decreases (CAP - 1) - i
      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return SlotToken.new(index: i)
      end
      i += 1
    end
    nil
  end
end
"##;
    assert_verify_fail("neg_loop_offby1", src, Some("error[V00"));
}

#[test]
fn verify_neg_unchecked_div_by_zero_int64() {
    let src = r##"
module NegDivZero

verified total def bad_div(a: Int64, b: Int64) -> res: Int64
  a / b
end
"##;
    assert_verify_fail("neg_div_zero", src, Some("division safety"));
}

#[test]
fn verify_neg_signed_div_missing_int64_min_neg1_guard() {
    let src = r##"
module NegI64MinDiv

type NonZeroI64 = Int64 where self != 0

verified total def bad_div(a: Int64, b: NonZeroI64) -> res: Int64
  a / b
end
"##;
    assert_verify_fail("neg_i64_min_div", src, Some("-9223372036854775808"));
}

#[test]
fn verify_neg_narrow_signed_div_int32_min_neg1() {
    let src = r##"
module NegI32MinDiv

verified total def bad_div32(a: Int32, b: Int32) -> res: Int32
  requires b != 0
  a / b
end
"##;
    assert_verify_fail("neg_i32_min_div", src, Some("-2147483648"));
}

#[test]
fn verify_neg_int128_min_neg1_div_trap() {
    let src = r##"
module NegI128MinDiv

verified total def bad_div128(a: Int128, b: Int128) -> res: Int128
  requires b != 0
  ensures  res == a / b
  a / b
end
"##;
    assert_verify_fail("neg_i128_min_div", src, Some("error[V00"));
}

#[test]
fn verify_neg_integer_overflow_u8_add() {
    let src = r##"
module NegU8Overflow

verified total def bad_u8_add -> res: Bool
  ensures res == true
  (200_u8 + 100_u8) > 200_u8
end
"##;
    assert_verify_fail("neg_u8_overflow", src, Some("error[V00"));
}

#[test]
fn verify_neg_integer_underflow_u64_sub() {
    let src = r##"
module NegU64Underflow

verified total def bad_sub(a: UInt64, b: UInt64) -> res: UInt64
  ensures res <= a
  a - b
end
"##;
    assert_verify_fail("neg_u64_underflow", src, Some("error[V00"));
}

#[test]
fn verify_neg_unary_negation_int64_min_overflow() {
    let src = r##"
module NegUnaryMin

verified total def bad_neg(x: Int64) -> res: Int64
  requires x < 0
  ensures  res > 0
  -x
end
"##;
    assert_verify_fail("neg_unary_min", src, Some("error[V00"));
}

#[test]
fn verify_neg_subtle_off_by_one_ensures_mutation() {
    let src = r##"
module NegSubtlePost

verified total def clamp_mutated(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res > lo && res <= hi
  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end
"##;
    assert_verify_fail("neg_subtle_post", src, Some("postcondition"));
}

#[test]
fn verify_neg_unsatisfied_callee_requires_positional() {
    let src = r##"
module NegCalleeReq

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500
  x / 2
end

verified total def caller_bad(n: Int64) -> res: Int64
  requires n >= 0 && n <= 600
  ensures  res >= 0
  checked_half(n * 2)
end
"##;
    assert_verify_fail("neg_callee_req", src, Some("call precondition"));
}

#[test]
fn verify_neg_unsatisfied_callee_requires_swapped_named_args() {
    let src = r##"
module NegNamedReq

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  a / b
end

verified total def call_swapped -> res: Int64
  div_req(b: 0, a: 10)
end
"##;
    assert_verify_fail("neg_named_req", src, Some("call precondition"));
}

#[test]
fn verify_neg_unsatisfied_impl_method_requires() {
    let src = r##"
module NegImplReq

struct Meter
  limit: Int64
end

impl Meter
  verified total def scale(factor: Int64) -> res: Int64
    requires factor > 0 && factor <= 100
    requires @limit >= 0 && @limit <= 1000
    ensures  res == @limit * factor
    @limit * factor
  end
end

verified total def bad_caller(m: Meter) -> res: Int64
  requires m.limit >= 0 && m.limit <= 1000
  m.scale(0)
end
"##;
    assert_verify_fail("neg_impl_req", src, Some("Meter.scale"));
}

#[test]
fn verify_neg_while_loop_non_decreasing_measure() {
    let src = r##"
module NegLoopNonDec

verified total def stuck(n: Size) -> res: Size
  ensures res == n
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 0
  end
  i
end
"##;
    assert_verify_fail("neg_loop_nondec", src, Some("termination"));
}

#[test]
fn verify_neg_while_loop_invariant_not_established_on_init() {
    let src = r##"
module NegLoopInit

verified total def bad_init(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n
  i: Size = 5
  while i < n
    invariant i <= n
    decreases n - i
    i += 1
  end
  i
end
"##;
    assert_verify_fail("neg_loop_init", src, Some("loop invariant initiation"));
}

#[test]
fn verify_neg_while_loop_invariant_not_preserved() {
    let src = r##"
module NegLoopPreserve

verified total def bad_step(n: Size) -> res: Size
  ensures res == n
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    i += 2
  end
  i
end
"##;
    assert_verify_fail("neg_loop_preserve", src, Some("loop invariant preservation"));
}

#[test]
fn verify_neg_recursion_missing_decreases() {
    let src = r##"
module NegRecNoDec

verified total def circular(n: Int64) -> res: Int64
  requires n >= 0
  ensures  res == 42
  circular(n)
end
"##;
    assert_verify_fail("neg_rec_nodec", src, Some("decreases"));
}

#[test]
fn verify_neg_recursion_non_decreasing_measure() {
    let src = r##"
module NegRecNonDec

verified total def bad_rec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures  res == 0
  if n == 0
    0
  else
    bad_rec(n)
  end
end
"##;
    assert_verify_fail("neg_rec_nondec", src, Some("termination"));
}

#[test]
fn verify_neg_recursion_negative_measure() {
    let src = r##"
module NegRecNegMeasure

verified total def bad_neg_dec(n: Int64) -> res: Int64
  decreases n
  ensures res == 0
  if n == 0
    0
  else
    bad_neg_dec(n - 1)
  end
end
"##;
    assert_verify_fail("neg_rec_neg_dec", src, Some("termination"));
}

#[test]
fn verify_neg_direct_struct_invariant_violated_on_exit() {
    let src = r##"
module NegDirectInv

struct Ring[const N: Size]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push_unchecked!
    @len += 1
  end
end
"##;
    assert_verify_fail("neg_direct_inv", src, Some("struct invariant"));
}

#[test]
fn verify_neg_nested_struct_invariant_violated_on_exit() {
    let src = r##"
module NegNestedInv

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def corrupt!
    @buf.len = 999
  end
end
"##;
    assert_verify_fail("neg_nested_inv", src, Some("struct invariant"));
}

#[test]
fn verify_neg_mut_transform_violates_struct_invariant() {
    let src = r##"
module NegMutStructInv

struct Bounded
  val: Int64
  invariant @val >= 0 && @val <= 100
end

verified total def break_bounded!(mut b: Bounded)
  b.val = 101
end
"##;
    assert_verify_fail("neg_mut_struct_inv", src, Some("struct invariant"));
}

#[test]
fn verify_neg_bitwise_wrong_mask_bound() {
    let src = r##"
module NegMaskBound

verified total def bad_low_byte(x: Int64) -> res: Int64
  ensures res <= 254
  x & 255
end
"##;
    assert_verify_fail("neg_mask_bound", src, Some("postcondition"));
}

#[test]
fn verify_neg_bitwise_signed_mask_not_equal_mod() {
    let src = r##"
module NegSignedMaskMod

verified total def bad_signed_mask(x: Int64) -> res: Int64
  ensures res == x % 256
  x & 255
end
"##;
    assert_verify_fail("neg_signed_mask", src, Some("postcondition"));
}

#[test]
fn verify_neg_bitwise_shift_exceeds_bitwidth() {
    let src = r##"
module NegShiftWidth

verified total def bad_u8_shl -> res: UInt8
  1_u8 << 8_u8
end
"##;
    assert_verify_fail("neg_shift_width", src, Some("error[V00"));
}

#[test]
fn verify_neg_loop_break_violates_postcondition() {
    let src = r##"
module NegLoopBreak

verified total def early_break(n: Size) -> res: Size
  requires n == 10
  ensures  res == 10
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    break if i == 0
    i += 1
  end
  i
end
"##;
    assert_verify_fail("neg_loop_break", src, Some("postcondition"));
}

#[test]
fn verify_neg_loop_next_before_increment_violates_decreases() {
    let src = r##"
module NegLoopNext

verified total def inf_next(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    if i == 0
      next
    end
    i += 1
  end
  i
end
"##;
    assert_verify_fail("neg_loop_next", src, Some("termination"));
}

#[test]
fn verify_neg_loop_early_return_violates_postcondition() {
    let src = r##"
module NegLoopReturn

verified total def sneaky_return(n: Size) -> res: Size
  requires n >= 2
  ensures  res == n
  i: Size = 0
  while i < n
    invariant i <= n
    decreases n - i
    return 999 if i == 1
    i += 1
  end
  i
end
"##;
    assert_verify_fail("neg_loop_return", src, Some("postcondition"));
}

#[test]
fn verify_neg_proof_block_false_lemma_not_trusted() {
    let src = r##"
module NegFalseProof

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TxErr = Overflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
    @accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def inflate!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TxErr]
    requires i < @accounts.size && j < @accounts.size
    requires i != j
    ensures  total_supply == old(total_supply)

    from_acc = @accounts[i]
    to_acc   = @accounts[j]
    nf = from_acc.balance.checked_add(amount) or return Err(TxErr::Overflow)
    nt = to_acc.balance.checked_add(amount) or return Err(TxErr::Overflow)
    @accounts[i].balance = nf
    @accounts[j].balance = nt

    proof {
      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
    }

    Ok(Unit)
  end
end
"##;
    assert_verify_fail("neg_false_proof", src, Some("error[V00"));
}

#[test]
fn verify_neg_array_store_missing_index_distinctness() {
    let src = r##"
module NegArrayAlias

struct ArrBox
  vals: Array[UInt64]
end

impl ArrBox
  verified total def write_maybe_alias!(i: Size, j: Size, v: UInt64)
    requires i < @vals.size && j < @vals.size
    ensures  @vals[j] == old(@vals[j])
    @vals[i] = v
  end
end
"##;
    assert_verify_fail("neg_array_alias", src, Some("postcondition"));
}

#[test]
fn verify_neg_transitive_non_bang_self_mutation_and_unsound_old() {
    let src_trans = r##"
module NegTransitiveSelfMut

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  def corrupt_leaf
    @buf.len = 999
  end

  def corrupt_wrap
    corrupt_leaf
  end

  verified total def attack!
    corrupt_wrap
  end
end
"##;
    assert_verify_fail("neg_trans_self_mut", src_trans, Some("struct invariant"));

    let src_old = r##"
module NegUnsoundOld

struct Wallet
  balance: Int64
end

verified total def shadow_param_bug!(mut w: Wallet, x: Int64)
  requires w.balance >= 0 && w.balance <= 1000
  requires x >= 0 && x <= 1000
  ensures  w.balance == old(w.balance) + x
  x = 999
  w.balance += x
end
"##;
    assert_verify_fail("neg_unsound_old", src_old, Some("postcondition"));
}

#[test]
fn verify_neg_exact_cast_to_u64_exact_and_to_int_bounds() {
    let src_u64_exact = r##"
module NegExactCast

verified total def bad_exact(x: Int64) -> res: UInt64
  x.to_u64_exact
end
"##;
    assert_verify_fail("neg_exact_cast", src_u64_exact, Some("exact integer cast"));

    let src_to_int = r##"
module NegU64ToInt

verified total def bad_to_int(x: UInt64) -> res: Int64
  ensures res >= 0
  x.to_int
end
"##;
    assert_verify_fail("neg_u64_to_int", src_to_int, Some("error[V00"));
}

#[test]
fn verify_neg_specs_lock_drift_weakened_ensures_and_requires() {
    let base_src = r##"
module LockDriftTest

const LIMIT: Int64 = 1000

verified total def double_bounded(x: Int64) -> res: Int64
  requires x >= 0 && x <= LIMIT
  ensures  res == x + x && res >= 0
  x + x
end
"##;
    let commented_src = format!("# Span-shifting comment\n\n{base_src}");
    let weakened_ensures = base_src.replace("ensures  res == x + x && res >= 0", "ensures  true");
    let changed_requires = base_src.replace("requires x >= 0 && x <= LIMIT", "requires x >= 1 && x <= LIMIT");
    let changed_const = base_src.replace("const LIMIT: Int64 = 1000", "const LIMIT: Int64 = 2000");

    let dm_file = write_dm("lock_drift", base_src);
    let lock_file = TempFile::new("lock_drift", "lock");

    // 1. Lock specs
    let lock_out = run_dm(&["verify", dm_file.as_str(), "--lock-specs", lock_file.as_str()]);
    assert_no_ice(&lock_out, "lock_drift_write");
    assert!(
        lock_out.status.success(),
        "failed to create specs.lock:\n{}",
        String::from_utf8_lossy(&lock_out.stderr)
    );

    // 2. Unmodified (with comments shifting spans) MUST pass --check-lock
    std::fs::write(dm_file.path(), &commented_src).unwrap();
    let ok_out = run_dm(&["verify", dm_file.as_str(), "--check-lock", lock_file.as_str()]);
    assert_no_ice(&ok_out, "lock_drift_ok");
    assert!(
        ok_out.status.success() && String::from_utf8_lossy(&ok_out.stdout).contains("LOCK OK"),
        "comment-only edit must pass --check-lock:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&ok_out.stdout),
        String::from_utf8_lossy(&ok_out.stderr)
    );

    // 3. Weakened ensures, altered requires, and mutated const MUST all fail --check-lock
    for (label, mutated) in [
        ("weakened_ensures", weakened_ensures),
        ("changed_requires", changed_requires),
        ("changed_const", changed_const),
    ] {
        std::fs::write(dm_file.path(), &mutated).unwrap();
        let bad_out = run_dm(&["verify", dm_file.as_str(), "--check-lock", lock_file.as_str()]);
        assert_no_ice(&bad_out, label);
        let stderr = String::from_utf8_lossy(&bad_out.stderr);
        assert!(
            !bad_out.status.success(),
            "[{label}] --check-lock MUST fail on contract drift!"
        );
        assert!(
            stderr.contains("specs.lock mismatch"),
            "[{label}] expected `specs.lock mismatch`:\n{stderr}"
        );
    }
}

#[test]
fn verify_neg_dm_build_verified_gate_blocks_false_contract() {
    let src = r##"
module NegBuildVerifiedGate

verified total def wrong_inc(x: Int64) -> res: Int64
  requires x >= 0 && x <= 100
  ensures  res > x
  x - 1
end

def main -> Int64 = wrong_inc(5)
"##;
    let f = write_dm("neg_build_gate", src);
    let bin = TempFile::new("neg_build_gate_bin", "out");

    let out = run_dm(&["build", f.as_str(), "--verified", "-o", bin.as_str()]);
    assert_no_ice(&out, "neg_build_gate");
    assert!(!out.status.success(), "dm build --verified MUST reject false contract");
    assert!(!bin.path().exists(), "no binary may be emitted on verification failure");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("error[V00"), "{stderr}");
}

// ============================================================================
// PART C: Frontend, Typechecker, MVS, Exhaustiveness & Verifier Restrictions (28 tests)
// ============================================================================

#[test]
fn err_lexer_unterminated_string_literal() {
    let src = "module LexBadStr\ndef main -> String\n  \"unterminated\nend\n";
    assert_check_fail("lex_unterm_str", src, "unterminated string literal");
}

#[test]
fn err_lexer_unterminated_raw_string_and_interpolation() {
    let src_raw = "module LexBadRaw\ndef main -> String\n  r#\"no closing hash\nend\n";
    assert_check_fail("lex_unterm_raw", src_raw, "unterminated raw string literal");

    let src_interp = "module LexBadInterp\ndef main -> String\n  \"val=#{1 + 2\"\nend\n";
    assert_check_fail("lex_unterm_interp", src_interp, "unterminated string");
}

#[test]
fn err_lexer_unterminated_and_empty_char_literal() {
    let src_empty = "module LexEmptyChar\ndef main -> Char\n  ''\nend\n";
    assert_check_fail("lex_empty_char", src_empty, "empty character literal");

    let src_unterm = "module LexUntermChar\ndef main -> Char\n  'a\nend\n";
    assert_check_fail("lex_unterm_char", src_unterm, "unterminated character literal");
}

#[test]
fn err_lexer_invalid_numeric_literals() {
    let src_bin = "module LexBadBin\ndef main -> Int64 = 0b102\n";
    assert_check_fail("lex_bad_bin", src_bin, "invalid binary digit");

    let src_oct = "module LexBadOct\ndef main -> Int64 = 0o789\n";
    assert_check_fail("lex_bad_oct", src_oct, "invalid octal digit");

    let src_hex = "module LexEmptyHex\ndef main -> Int64 = 0x\n";
    assert_check_fail("lex_empty_hex", src_hex, "invalid numeric literal");

    let src_exp = "module LexBadExp\ndef main -> Float64 = 1.5e+\n";
    assert_check_fail("lex_bad_exp", src_exp, "expected digits in float exponent");
}

#[test]
fn err_lexer_unsupported_unary_tilde_bitwise_not() {
    let src = r##"
module LexTilde

def invert(x: UInt32) -> UInt32
  ~x
end
"##;
    assert_check_fail("lex_tilde", src, "unexpected character `~`");
}

#[test]
fn err_lexer_invalid_hex_escape_and_bare_at() {
    let src_hex = "module LexBadHexEsc\ndef main -> String = \"\\xZZ\"\n";
    assert_check_fail("lex_bad_hex_esc", src_hex, "invalid hex escape");

    let src_at = "module LexBareAt\ndef main -> Int64 = @\n";
    assert_check_fail("lex_bare_at", src_at, "expected field name after `@`");
}

#[test]
fn err_parser_missing_end_delimiter() {
    let src = r##"
module ParseMissingEnd

def broken(x: Int64) -> Int64
  if x > 0
    x + 1
  else
    0
end
"##;
    assert_check_fail("parse_missing_end", src, "expected");
}

#[test]
fn err_parser_malformed_match_syntax() {
    let src = r##"
module ParseBadMatch

def broken(x: Int64) -> Int64
  match x
    1 => 10
  end
end
"##;
    assert_check_fail("parse_bad_match", src, "expected");
}

#[test]
fn err_parser_malformed_struct_declaration() {
    let src = r##"
module ParseBadStruct

struct Broken
  x:
  y: Int64
end
"##;
    assert_check_fail("parse_bad_struct", src, "expected");
}

#[test]
fn err_parser_malformed_fn_signature_and_trusted_reason() {
    let src_fn = r##"
module ParseBadFn

def (x: Int64) -> Int64
  x
end
"##;
    assert_check_fail("parse_bad_fn", src_fn, "expected");

    let src_trusted = r##"
module ParseBadTrusted

def bad -> Int64
  trusted(reason: 123) do
    1
  end
end
"##;
    assert_check_fail("parse_bad_trusted", src_trusted, "expected string literal");
}

#[test]
fn err_typeck_return_type_mismatch_and_bare_return() {
    let src_ret = r##"
module TypeBadRet
def f -> Int64
  "hello"
end
"##;
    assert_check_fail("type_bad_ret", src_ret, "return type mismatch");

    let src_bare = r##"
module TypeBareRet
def f -> Int64
  return
end
"##;
    assert_check_fail("type_bare_ret", src_bare, "missing return value");
}

#[test]
fn err_typeck_let_binding_and_assignment_type_mismatch() {
    let src_let = r##"
module TypeBadLet
def main
  x: Int64 = "not_int"
end
"##;
    assert_check_fail("type_bad_let", src_let, "type mismatch");

    let src_assign = r##"
module TypeBadAssign
struct Boxed
  val: Int64
end
def main
  b = Boxed.new(val: 10)
  b.val = true
end
"##;
    assert_check_fail("type_bad_assign", src_assign, "type mismatch");

    let src_compound = r##"
module TypeBadCompoundAssign
def main
  x: Int64 = 10
  x += "oops"
end
"##;
    assert_check_fail("type_bad_compound_assign", src_compound, "type mismatch");
}

#[test]
fn err_typeck_call_argument_and_default_param_mismatch() {
    let src_arg = r##"
module TypeBadCallArg
def add(a: Int64, b: Int64) -> Int64 = a + b
def main -> Int64
  add(1, "two")
end
"##;
    assert_check_fail("type_bad_call_arg", src_arg, "type mismatch");

    let src_def = r##"
module TypeBadDefault
def connect(port: Int64 = false) -> Int64 = port
"##;
    assert_check_fail("type_bad_default", src_def, "default value for parameter `port`");
}

#[test]
fn err_typeck_if_else_branch_and_const_mismatch() {
    let src_branch = r##"
module TypeBadBranch
def pick(c: Bool) -> Int64
  if c then 1 else "nope" end
end
"##;
    assert_check_fail("type_bad_branch", src_branch, "type mismatch");

    let src_const = r##"
module TypeBadConst
const MAX_CONN: Int64 = "bad"
"##;
    assert_check_fail("type_bad_const", src_const, "type mismatch in const `MAX_CONN`");
}

#[test]
fn err_typeck_call_wrong_arity_too_many_and_missing_required() {
    let src_too_many = r##"
module TypeTooManyArgs
def f(a: Int64) -> Int64 = a
def main -> Int64 = f(1, 2, 3)
"##;
    assert_check_fail("type_too_many_args", src_too_many, "too many arguments");

    let src_missing = r##"
module TypeMissingArg
def f(a: Int64, b: Int64) -> Int64 = a + b
def main -> Int64 = f(1)
"##;
    assert_check_fail("type_missing_arg", src_missing, "missing required argument `b`");
}

#[test]
fn err_typeck_unknown_import_module() {
    let src = r##"
module TypeUnknownImport
import std.nonexistent.ghost_module
def main -> Int64 = 0
"##;
    assert_check_fail("type_unknown_import", src, "cannot resolve import");
}

#[test]
fn err_typeck_unknown_struct_field_across_ctor_with_destructure_and_fieldref() {
    let src_ctor = r##"
module TypeBadCtorField
struct Cfg
  port: Int64
end
def main
  _c = Cfg.new(port: 80, bogus: 1)
end
"##;
    assert_check_fail("type_ctor_field", src_ctor, "unknown field `bogus`");

    let src_with = r##"
module TypeBadWithField
struct Cfg
  port: Int64
end
def f(c: Cfg) -> Cfg = c with { missing: 2 }
"##;
    assert_check_fail("type_with_field", src_with, "unknown field `missing`");

    let src_destr = r##"
module TypeBadDestrField
struct Cfg
  port: Int64
end
def f(c: Cfg)
  { ghost } = c
end
"##;
    assert_check_fail("type_destr_field", src_destr, "unknown field `ghost`");

    let src_fref = r##"
module TypeBadFieldRef
struct Cfg
  port: Int64
end
impl Cfg
  def f -> Int64 = @nope
end
"##;
    assert_check_fail("type_field_ref", src_fref, "unknown field `@nope`");
}

#[test]
fn err_typeck_unknown_enum_variant_and_wrong_variant_arity() {
    let src_var = r##"
module TypeBadVariant
enum Color = Red | Green
def f -> Color = Color::Purple
"##;
    assert_check_fail("type_bad_variant", src_var, "unknown variant `Purple`");

    let src_arity = r##"
module TypeBadOptArity
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(a, b) then a + b
  when None then 0
  end
end
"##;
    assert_check_fail("type_bad_opt_arity", src_arity, "pattern `Some` expects 1 argument");
}

#[test]
fn err_typeck_duplicate_ctor_field_and_duplicate_named_arg() {
    let src_ctor = r##"
module TypeDupCtor
struct Cfg
  port: Int64
end
def main
  _c = Cfg.new(port: 80, port: 443)
end
"##;
    assert_check_fail("type_dup_ctor", src_ctor, "duplicate field `port`");

    let src_arg = r##"
module TypeDupArg
def add(a: Int64, b: Int64) -> Int64 = a + b
def main -> Int64 = add(a: 1, a: 2)
"##;
    assert_check_fail("type_dup_arg", src_arg, "duplicate argument `a`");
}

#[test]
fn err_typeck_non_exhaustive_match_enum_option_result_bool() {
    let src_enum = r##"
module TypeNonExEnum
enum Light = Red | Yellow | Green
def go(l: Light) -> Int64
  match l
  when Red then 0
  when Yellow then 1
  end
end
"##;
    assert_check_fail("type_nonex_enum", src_enum, "non-exhaustive");

    let src_opt = r##"
module TypeNonExOpt
def f(o: Option[Int64]) -> Int64
  match o
  when Some(v) then v
  end
end
"##;
    assert_check_fail("type_nonex_opt", src_opt, "non-exhaustive");

    let src_res = r##"
module TypeNonExRes
def f(r: Result[Int64, Int64]) -> Int64
  match r
  when Ok(v) then v
  end
end
"##;
    assert_check_fail("type_nonex_res", src_res, "non-exhaustive");

    let src_bool = r##"
module TypeNonExBool
def f(b: Bool) -> Int64
  match b
  when true then 1
  end
end
"##;
    assert_check_fail("type_nonex_bool", src_bool, "non-exhaustive");
}

#[test]
fn err_typeck_generic_unification_trait_bound_and_missing_trait_method() {
    let src_unify = r##"
module TypeBadGenericUnify
def same[T](a: T, b: T) -> T = a
def main
  _ = same(1, "hello")
end
"##;
    assert_check_fail("type_gen_unify", src_unify, "type mismatch");

    let src_bound = r##"
module TypeBadTraitBound
trait Render
  def render -> String
end
struct Plain
  x: Int64
end
def show_it[T: Render](v: T) -> String = v.render
def main -> String = show_it(Plain.new(x: 1))
"##;
    assert_check_fail("type_trait_bound", src_bound, "does not satisfy trait bound `Render`");

    let src_missing = r##"
module TypeMissingTraitMethod
trait Greeter
  def greet -> String
end
struct Bot
  id: Int64
end
impl Greeter for Bot
end
"##;
    assert_check_fail("type_missing_trait_method", src_missing, "missing required method `greet`");
}

#[test]
fn err_mvs_mutable_aliasing_double_mut_and_receiver_alias() {
    let src_double = r##"
module MvsDoubleMut
struct Acc
  bal: Int64
end
def swap!(mut a: Acc, mut b: Acc)
  a.bal += b.bal
end
def main
  acc = Acc.new(bal: 10)
  swap!(mut acc, mut acc)
end
"##;
    assert_check_fail("mvs_double_mut", src_double, "mutable aliasing");

    let src_omitted = r##"
module MvsOmittedMut
struct Acc
  bal: Int64
end
def swap!(mut a: Acc, mut b: Acc)
  a.bal += b.bal
end
def main
  acc = Acc.new(bal: 10)
  swap!(acc, acc)
end
"##;
    assert_check_fail("mvs_omitted_mut", src_omitted, "MVS exclusive mutability");

    let src_recv = r##"
module MvsRecvAlias
struct Acc
  bal: Int64
end
impl Acc
  def merge!(mut other: Acc)
    @bal += other.bal
  end
end
def main
  a = Acc.new(bal: 10)
  a.merge!(mut a)
end
"##;
    assert_check_fail("mvs_recv_alias", src_recv, "MVS rule");
}

#[test]
fn err_mvs_use_after_move_linear_conditional_and_loop() {
    let src_linear = r##"
module MvsLinearMove
struct Boxed
  v: Int64
end
def drop_it(take b: Boxed) -> Int64 = b.v
def main -> Int64
  x = Boxed.new(v: 1)
  y = drop_it(take x)
  y + x.v
end
"##;
    assert_check_fail("mvs_linear_move", src_linear, "use of moved value");

    let src_if = r##"
module MvsCondMove
struct Boxed
  v: Int64
end
def drop_it(take b: Boxed) -> Int64 = b.v
def main(c: Bool) -> Int64
  x = Boxed.new(v: 1)
  if c
    _ = drop_it(take x)
  end
  x.v
end
"##;
    assert_check_fail("mvs_cond_move", src_if, "use of moved value");

    let src_loop = r##"
module MvsLoopMove
struct Boxed
  v: Int64
end
def drop_it(take b: Boxed) -> Int64 = b.v
def main(n: Int64)
  x = Boxed.new(v: 1)
  i = 0
  while i < n
    _ = drop_it(take x)
    i += 1
  end
end
"##;
    assert_check_fail("mvs_loop_move", src_loop, "use of moved value");
}

#[test]
fn err_mvs_read_only_uses_clause_mutation_rejected() {
    let src_direct = r##"
module MvsUsesReadOnlyDirect
struct State
  count: Int64
end
impl State
  def bad(uses(@count))
    @count += 1
  end
end
"##;
    assert_check_fail("mvs_uses_ro_direct", src_direct, "cannot mutate `@count`");

    let src_mut_pass = r##"
module MvsUsesReadOnlyPass
struct State
  count: Int64
end
def bump!(mut x: Int64)
  x += 1
end
impl State
  def bad(uses(@count))
    bump!(mut @count)
  end
end
"##;
    assert_check_fail("mvs_uses_ro_pass", src_mut_pass, "cannot mutate `@count`");
}

#[test]
fn err_mvs_view_in_persistent_struct_and_view_escape() {
    let src_struct = r##"
module MvsViewStruct
struct Holder
  name: StrView
end
"##;
    assert_check_fail("mvs_view_struct", src_struct, "second-class view");

    let src_escape = r##"
module MvsViewEscape
def leak -> StrView
  local_s = "tmp #{42}"
  local_s.as_str
end
"##;
    assert_check_fail("mvs_view_escape", src_escape, "view escape");
}

#[test]
fn err_mvs_no_alloc_violation_and_lambda_capture_rejected() {
    let src_no_alloc = r##"
module MvsNoAllocViol
  no_alloc
def bad(a: StrView, b: StrView) -> String
  a + b
end
"##;
    assert_check_fail("mvs_no_alloc", src_no_alloc, "no_alloc");

    let src_capture = r##"
module MvsBadCapture
def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)
def main -> Int64
  k = 10
  apply(|x| x + k, 5)
end
"##;
    assert_check_fail("mvs_bad_capture", src_capture, "cannot capture local variable `k`");
}

#[test]
fn err_verify_restriction_float_and_heap_string_in_verified_def() {
    let src_float = r##"
module VerifyRestrictFloat

verified total def bad_float_proof(x: Float64) -> res: Float64
  ensures res == x + 1.0
  x + 1.0
end
"##;
    assert_verify_fail("restrict_float", src_float, Some("error[V00"));

    let src_heap_str = r##"
module VerifyRestrictHeapStr

verified total def bad_string_proof(s: String) -> res: Size
  ensures res == 42
  t = s + "!"
  t.size
end
"##;
    assert_verify_fail("restrict_heap_str", src_heap_str, Some("error[V00"));
}

#[test]
fn err_verify_restriction_unannotated_while_loop_in_verified_def() {
    let src = r##"
module VerifyRestrictUnannotatedLoop

verified total def unannotated_loop(n: Int64) -> res: Int64
  requires n >= 1 && n <= 100
  ensures  res == 0
  x = n
  while x > 0
    x = x / 2
  end
  x
end
"##;
    assert_verify_fail("restrict_unannotated_loop", src, Some("error[V00"));
}

#[test]
fn err_build_rejects_control_flow_and_operator_errors_without_binary() {
    let src_break = r##"
module BuildBadBreak
def main -> Int64
  break
  0
end
"##;
    assert_build_fail("build_bad_break", src_break, "outside of a loop");

    let src_coalesce = r##"
module BuildBadCoalesce
def main -> Int64
  x: Int64 = 1
  x ??= 2
  x
end
"##;
    assert_build_fail("build_bad_coalesce", src_coalesce, "Option[T]");

    let src_in = r##"
module BuildBadIn
def main -> Int64
  _b = 1 in 42
  0
end
"##;
    assert_build_fail("build_bad_in", src_in, "right-hand side of `in`");

    let src_or_pat = r##"
module BuildBadOrPat
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(x), None then 1
  when _ then 0
  end
end
def main -> Int64 = f(None)
"##;
    assert_build_fail("build_bad_or_pat", src_or_pat, "same set of variables");
}

#[test]
fn err_typeck_mismatched_binary_comparisons_rejected() {
    let cases = [
        (
            "cmp_int_str",
            "module Cmp1\ndef f -> Bool = 0 == \"0\"\n",
        ),
        (
            "cmp_int_bool",
            "module Cmp2\ndef f -> Bool = 0 == false\n",
        ),
        (
            "cmp_int_float",
            "module Cmp3\ndef f -> Bool = 1 == 1.0\n",
        ),
        (
            "cmp_bool_str",
            "module Cmp4\ndef f -> Bool = true == \"true\"\n",
        ),
        (
            "cmp_lt_int_str",
            "module Cmp5\ndef f -> Bool = 1 < \"2\"\n",
        ),
        (
            "cmp_ne_bool_int",
            "module Cmp6\ndef f -> Bool = true != 1\n",
        ),
        (
            "cmp_int_struct",
            "module Cmp7\nstruct Boxed\n  v: Int64\nend\ndef f(b: Boxed) -> Bool = 1 == b\n",
        ),
    ];

    for (tag, src) in cases {
        let f = write_dm(tag, src);
        let out = run_dm(&["check", f.as_str()]);
        assert_no_ice(&out, tag);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !out.status.success(),
            "[{tag}] mismatched comparison MUST be rejected by dm check:\n{src}"
        );
        assert!(
            stderr.contains("cannot compare") || stderr.contains("type mismatch"),
            "[{tag}] expected comparison type error diagnostic, got:\n{stderr}"
        );
    }
}

#[test]
fn err_typeck_undeclared_mut_arg_rejected() {
    let src = r##"
module TypeUndeclaredMut

def bump!(mut x: Int64)
  x += 1
end

def main -> Int64
  bump!(mut ghost_var)
  0
end
"##;
    assert_check_fail("type_undeclared_mut", src, "ghost_var");
}

#[test]
fn refinement_type_try_new_runtime_ok_and_err() {
    let src = r##"
module RefinedTryNewRt

pub type PositiveU64 = UInt64 where self > 0

def main -> Int64
  ok_val = match PositiveU64.try_new(10)
    when Ok(v) then v.to_int
    when Err(_) then -1
  end
  err_ok = match PositiveU64.try_new(0)
    when Ok(_) then 0
    when Err(_) then 1
  end
  puts "#{ok_val},#{err_ok}"
  0
end
"##;
    let f = write_dm("refined_try_new_rt", src);
    let out = run_dm(&["run", f.as_str()]);
    assert_no_ice(&out, "refined_try_new_rt");
    assert!(
        out.status.success(),
        "dm run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(stdout.trim(), "10,1");
}

#[test]
fn e2e_silent_lowering_four_compiler_bugs_cli_and_runtime() {
    // Bug 1: dm check rejects unknown nested indexed struct field access
    let bad_field = r##"
module CliBug1
struct GpuVramLedger
  total_mb: UInt64
end
struct ManagedGpuEntry
  ledger: GpuVramLedger
end
struct HostState
  gpus: Array[ManagedGpuEntry]
end
def bad(state: HostState, ord: UInt32) -> UInt64
  state.gpus[ord.to_i64].ledger.vram_total_mb * 1_048_576_u64
end
"##;
    assert_check_fail("cli_bug1_unknown_field", bad_field, "vram_total_mb");

    // Bug 2: dm check rejects `.clone` on user struct without `def clone` AND on `Array[UInt8]`
    let bad_struct_clone = r##"
module CliBug2Struct
struct Entry
  name: String
end
def bad(e: Entry) -> Entry = e.clone
"##;
    assert_check_fail("cli_bug2_struct_clone", bad_struct_clone, "does not implement `clone`");

    let bad_arr_clone = r##"
module CliBug2Array
def bad(a: Array[UInt8]) -> Array[UInt8] = a.clone
"##;
    assert_check_fail("cli_bug2_array_clone", bad_arr_clone, "does not implement `.clone`");

    // Bug 3 & Bug 4: multi-file CLI check + native execution with two modules defining
    // identical unqualified struct/enum names (`PacketHeader` + `ErrKind`) and misqualified enum call
    let dir = std::env::temp_dir().join(format!(
        "dm_four_bugs_e2e_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();

    std::fs::write(
        dir.join("mod_a.dm"),
        r##"
module ModA

pub struct PacketHeader
  magic: UInt32
  tag: Int64
end

impl PacketHeader
  pub def from_le_bytes(v: Int64) -> PacketHeader
    PacketHeader.new(magic: 0xAAAA_u32, tag: v + 100)
  end

  pub def tag_val -> Int64 = @tag
end

pub enum ErrKind =
  | BadMagic(Int64)
  | Truncated

pub def from_geom_err(code: Int64) -> ErrKind
  ErrKind::BadMagic(code)
end
"##,
    )
    .unwrap();

    std::fs::write(
        dir.join("mod_b.dm"),
        r##"
module ModB

pub struct PacketHeader
  flags: UInt64
  len: UInt64
  kind: Int64
end

impl PacketHeader
  pub def from_le_bytes(v: Int64) -> PacketHeader
    PacketHeader.new(flags: 0xBBBB_u64, len: 64_u64, kind: v * 7)
  end

  pub def kind_val -> Int64 = @kind
end

pub enum ErrKind =
  | Overflow
  | BadCrc(Int64)
"##,
    )
    .unwrap();

    // Bug 3 negative: misqualified `a.ErrKind.from_geom_err(9)` must fail `dm check`
    let bad_bug3 = dir.join("bad_bug3.dm");
    std::fs::write(
        &bad_bug3,
        r##"
module BadBug3
import mod_a as a

def main -> Int64
  _e = a.ErrKind.from_geom_err(9)
  0
end
"##,
    )
    .unwrap();
    let out_b3 = run_dm(&["check", bad_bug3.to_str().unwrap()]);
    assert_no_ice(&out_b3, "cli_bug3");
    assert!(
        !out_b3.status.success(),
        "misqualified a.ErrKind.from_geom_err MUST fail dm check"
    );
    let stderr_b3 = String::from_utf8_lossy(&out_b3.stderr);
    assert!(
        stderr_b3.contains("from_geom_err") && stderr_b3.contains("a.from_geom_err"),
        "expected diagnostic suggesting a.from_geom_err, got:\n{stderr_b3}"
    );

    // Bug 4 positive E2E: both `mod_a.PacketHeader` and `mod_b.PacketHeader` compile & run natively
    // without method shadowing or struct layout collision!
    let good_bug4 = dir.join("main_bug4.dm");
    std::fs::write(
        &good_bug4,
        r##"
module MainBug4
import mod_a as a
import mod_b as b

def main -> Int64
  ha = a.PacketHeader.from_le_bytes(5)
  hb = b.PacketHeader.from_le_bytes(5)
  assert(ha.magic == 0xAAAA_u32)
  assert(ha.tag_val == 105)
  assert(hb.flags == 0xBBBB_u64)
  assert(hb.len == 64_u64)
  assert(hb.kind_val == 35)
  ea = a.from_geom_err(11)
  eb = b.ErrKind::BadCrc(22)
  va = match ea
    when a.ErrKind::BadMagic(c) then c
    when a.ErrKind::Truncated then -1
  end
  vb = match eb
    when b.ErrKind::Overflow then -1
    when b.ErrKind::BadCrc(c) then c
  end
  puts "#{ha.tag_val},#{hb.kind_val},#{va},#{vb}"
  0
end
"##,
    )
    .unwrap();
    let out_b4 = run_dm(&["run", good_bug4.to_str().unwrap()]);
    assert_no_ice(&out_b4, "cli_bug4_run");
    assert!(
        out_b4.status.success(),
        "Bug 4 multi-module disambiguated run failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_b4.stdout),
        String::from_utf8_lossy(&out_b4.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_b4.stdout).trim(), "105,35,11,22");

    // Bug 4 negative: unqualified colliding `PacketHeader` fails `dm check`
    let bad_bug4 = dir.join("bad_bug4.dm");
    std::fs::write(
        &bad_bug4,
        r##"
module BadBug4
import mod_a as a
import mod_b as b

def main -> Int64
  _h = PacketHeader.from_le_bytes(5)
  0
end
"##,
    )
    .unwrap();
    let out_b4_neg = run_dm(&["check", bad_bug4.to_str().unwrap()]);
    assert_no_ice(&out_b4_neg, "cli_bug4_neg");
    assert!(
        !out_b4_neg.status.success(),
        "unqualified colliding PacketHeader MUST fail dm check"
    );
    let stderr_b4_neg = String::from_utf8_lossy(&out_b4_neg.stderr);
    assert!(
        stderr_b4_neg.contains("ambiguous"),
        "expected ambiguity diagnostic, got:\n{stderr_b4_neg}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_wrapping_ops_and_pop_variant_match_diagnostics_and_runtime() {
    let dir = std::env::temp_dir().join(format!(
        "dm_wrap_pop_e2e_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);

    // 1. Positive runtime: wrapping_add/sub/mul/neg + Array[UInt32].pop!
    let good = dir.join("good_wrap_pop.dm");
    std::fs::write(
        &good,
        r##"
module GoodWrapPop

def main -> Int64
  a = 0xFFFF_FFFF_u32.wrapping_add(1_u32)
  b = 0_u32.wrapping_sub(1_u32)
  c = 0x8000_0001_u32.wrapping_mul(3_u32)
  mut fl = Array[UInt32].new
  fl.push!(3_u32)
  fl.push!(2_u32)
  fl.push!(1_u32)
  fl.push!(0_u32)
  p0 = fl.pop!
  p1 = fl.pop!
  p2 = fl.pop!
  p3 = fl.pop!
  puts "#{a},#{b},#{c},#{p0},#{p1},#{p2},#{p3}"
  0
end
"##,
    )
    .unwrap();
    let out_ok = run_dm(&["run", good.to_str().unwrap()]);
    assert_no_ice(&out_ok, "cli_wrap_pop_ok");
    assert!(
        out_ok.status.success(),
        "good_wrap_pop failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_ok.stdout),
        String::from_utf8_lossy(&out_ok.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out_ok.stdout).trim(),
        "0,4294967295,2147483651,0,1,2,3"
    );

    // 2. Negative: unknown integer method must fail `dm check` with T0003
    let bad_int = dir.join("bad_int_method.dm");
    std::fs::write(
        &bad_int,
        r##"
module BadIntMethod
def main -> Int64
  _x = 1_u32.nonexistent_op(2_u32)
  0
end
"##,
    )
    .unwrap();
    let out_bad_int = run_dm(&["check", bad_int.to_str().unwrap()]);
    assert_no_ice(&out_bad_int, "cli_bad_int_method");
    assert!(!out_bad_int.status.success());
    let stderr_bi = String::from_utf8_lossy(&out_bad_int.stderr);
    assert!(
        stderr_bi.contains("T0003") && stderr_bi.contains("nonexistent_op"),
        "expected T0003 for unknown int method, got:\n{stderr_bi}"
    );

    // 3. Negative: matching `Some(s)` on `Array[UInt32].pop!` must fail `dm check` with T0006
    let bad_pop = dir.join("bad_pop_match.dm");
    std::fs::write(
        &bad_pop,
        r##"
module BadPopMatch
def main -> Int64
  mut fl = Array[UInt32].new
  fl.push!(1_u32)
  _v = match fl.pop!
    when Some(s) then s
    when None then 0_u32
  end
  0
end
"##,
    )
    .unwrap();
    let out_bad_pop = run_dm(&["check", bad_pop.to_str().unwrap()]);
    assert_no_ice(&out_bad_pop, "cli_bad_pop_match");
    assert!(!out_bad_pop.status.success());
    let stderr_bp = String::from_utf8_lossy(&out_bad_pop.stderr);
    assert!(
        stderr_bp.contains("T0006") && stderr_bp.contains("non-Option"),
        "expected T0006 for matching Some on Array.pop!, got:\n{stderr_bp}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_ffi_indirect_call_cli_check_and_run() {
    let dir = std::env::temp_dir().join(format!(
        "dm_ffi_call_cli_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);

    // Positive: live libc dlsym + Ffi.call[Size] & Ffi.call[Int32]
    let good = dir.join("good_ffi_call.dm");
    std::fs::write(
        &good,
        r##"
module GoodFfiCall

extern_spec("dl")
  def dlopen(filename: RawPtr, flags: Int32) -> RawPtr as "dlopen"
  def dlsym(handle: RawPtr, sym: CStr) -> RawPtr as "dlsym"
end

def main -> Int64
  trusted(reason: "cli dlsym + Ffi.call test") do
    h = dl.dlopen(Ffi.null, 1_i32)
    fp_len = dl.dlsym(h, "strlen".to_string.as_cstr)
    fp_abs = dl.dlsym(h, "abs".to_string.as_cstr)
    n = Ffi.call[Size](fp_len, "helios".to_string.as_cstr)
    a = Ffi.call[Int32](fp_abs, -77_i32)
    puts "#{n},#{a}"
  end
  0
end
"##,
    )
    .unwrap();
    let out_ok = run_dm(&["run", good.to_str().unwrap()]);
    assert_no_ice(&out_ok, "cli_ffi_call_run");
    assert!(
        out_ok.status.success(),
        "good_ffi_call failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_ok.stdout),
        String::from_utf8_lossy(&out_ok.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out_ok.stdout).trim(), "6,77");

    // Negative: outside trusted -> F0001
    let bad = dir.join("bad_ffi_call.dm");
    std::fs::write(
        &bad,
        r##"
module BadFfiCall
def main -> Int64
  _ = Ffi.call[Int32](Ffi.null, 1_i32)
  0
end
"##,
    )
    .unwrap();
    let out_bad = run_dm(&["check", bad.to_str().unwrap()]);
    assert_no_ice(&out_bad, "cli_ffi_call_bad");
    assert!(!out_bad.status.success());
    let stderr_bad = String::from_utf8_lossy(&out_bad.stderr);
    assert!(
        stderr_bad.contains("F0001") && stderr_bad.contains("trusted"),
        "expected F0001 trusted error, got:\n{stderr_bad}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_forall_runtime_contract_verify_and_dm_test() {
    let dir = std::env::temp_dir().join(format!(
        "dm_forall_e2e_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);

    let file = dir.join("forall_contract_test.dm");
    std::fs::write(
        &file,
        r##"
module ForallContractTest

import std.test as t

pub verified total def sum_nonneg(arr: FixedArray[Int64, 4], n: UInt64) -> res: Int64
  requires n <= 4_u64
  requires forall k in 0...n: arr[k] >= 0
  requires forall k in 0...n: arr[k] <= 100
  ensures  res >= 0
  ensures  forall k in 0...n: res >= arr[k]

  mut total: Int64 = 0
  mut i: UInt64 = 0_u64
  while i < n
    invariant i <= n
    invariant total >= 0
    invariant forall k in 0...i: total >= arr[k]
    decreases n - i
    total += arr[i]
    i += 1_u64
  end
  total
end

def main -> Int64
  mut arr: FixedArray[Int64, 4] = FixedArray.filled(0)
  arr[0] = 3
  arr[1] = 7
  arr[2] = 11
  arr[3] = 19
  t.eq!(sum_nonneg(arr, 0_u64), 0)
  t.eq!(sum_nonneg(arr, 4_u64), 40)
  t.true!(forall k in 0..3: arr[k] > 0, "all positive")
  t.false!(forall k in 0...4: arr[k] < 15, "not all < 15")
  0
end
"##,
    )
    .unwrap();

    // 1. `dm verify` proves the `forall` contracts statically
    let out_v = run_dm(&["verify", file.to_str().unwrap()]);
    assert_no_ice(&out_v, "cli_forall_verify");
    assert!(
        out_v.status.success(),
        "dm verify failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_v.stdout),
        String::from_utf8_lossy(&out_v.stderr)
    );

    // 2. `dm test` compiles with runtime contracts enabled and executes cleanly!
    let out_t = run_dm(&["test", file.to_str().unwrap()]);
    assert_no_ice(&out_t, "cli_forall_test");
    assert!(
        out_t.status.success(),
        "dm test with `requires/ensures forall` failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out_t.stdout),
        String::from_utf8_lossy(&out_t.stderr)
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn e2e_shared_cdylib_build_std_net_symbol_isolation_and_c11_dlopen() {
    let dir = std::env::temp_dir().join(format!(
        "dm_shared_so_e2e_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::create_dir_all(&dir);

    let dm_src = dir.join("shared_api.dm");
    std::fs::write(
        &dm_src,
        r##"
module SharedApiTest

import std.net as net

def internal_helper(a: Int64, b: Int64) -> Int64
  mut xs = Array[Int64].new
  xs.push!(a)
  xs.push!(b)
  xs.push!(a + b)
  s = "sum=#{xs[2]}"
  xs[2] + s.size
end

#[export("dm_shared_compute")]
pub def dm_shared_compute(a: Int64, b: Int64) -> Int64
  internal_helper(a, b)
end

#[export("dm_shared_net_bind")]
pub def dm_shared_net_bind -> Int64
  match net.TcpListener.bind("127.0.0.1", 0)
    when Ok(listener)
      res = match listener.local_port
        when Ok(p) then if p > 0 then 1 else -1 end
        when Err(_) then -3
      end
      listener.close!
      res
    when Err(_)
      -2
  end
end

# Also define a CLI self-test `main` to verify `--shared` does NOT export `main`
# and DFE does NOT drop `#[export]` symbols!
def main -> Int64
  0
end
"##,
    )
    .unwrap();

    let so_explicit = dir.join("libshared_explicit.so");
    let so_auto = dir.join("libshared_auto.so");

    // 1. Explicit `--shared` at `-O3`
    let out1 = run_dm(&[
        "build",
        "--shared",
        "-O3",
        "-o",
        so_explicit.to_str().unwrap(),
        dm_src.to_str().unwrap(),
    ]);
    assert_no_ice(&out1, "shared_explicit_o3");
    assert!(
        out1.status.success(),
        "dm build --shared -O3 failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out1.stdout),
        String::from_utf8_lossy(&out1.stderr)
    );

    // 2. Auto-detected `.so` at `-O2`
    let out2 = run_dm(&[
        "build",
        "-O2",
        "-o",
        so_auto.to_str().unwrap(),
        dm_src.to_str().unwrap(),
    ]);
    assert_no_ice(&out2, "shared_auto_o2");
    assert!(
        out2.status.success(),
        "dm build -o *.so failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out2.stdout),
        String::from_utf8_lossy(&out2.stderr)
    );

    // 3. Verify symbol isolation via `nm -D --defined-only`: ONLY `#[export]` symbols visible!
    for so_path in [&so_explicit, &so_auto] {
        let nm = std::process::Command::new("nm")
            .args(["-D", "--defined-only", "-g", "--format=posix"])
            .arg(so_path)
            .output()
            .expect("run nm -D");
        assert!(nm.status.success(), "nm -D failed on {}", so_path.display());
        let syms: Vec<String> = String::from_utf8_lossy(&nm.stdout)
            .lines()
            .filter_map(|line| line.split_whitespace().next().map(String::from))
            .filter(|s| !s.starts_with('_')) // allow ELF standard _init/_fini/__bss_start if any
            .collect();
        assert_eq!(
            syms,
            vec![
                "dm_shared_compute".to_string(),
                "dm_shared_net_bind".to_string()
            ],
            "shared library {} leaked unexpected dynamic symbols: {:?}",
            so_path.display(),
            syms
        );
    }

    // 4. Verify live `dlopen` + `dlsym` execution from a strict C11 harness!
    let harness_c = dir.join("harness.c");
    let harness_bin = dir.join("harness");
    std::fs::write(
        &harness_c,
        r#"
#include <dlfcn.h>
#include <stdint.h>
#include <stdio.h>

typedef int64_t (*compute_fn)(int64_t, int64_t);
typedef int64_t (*net_bind_fn)(void);

int main(int argc, char **argv) {
    if (argc < 2) return 2;
    void *h = dlopen(argv[1], RTLD_NOW | RTLD_LOCAL);
    if (!h) {
        fprintf(stderr, "dlopen failed: %s\n", dlerror());
        return 3;
    }
    compute_fn f_comp = (compute_fn)dlsym(h, "dm_shared_compute");
    net_bind_fn f_net = (net_bind_fn)dlsym(h, "dm_shared_net_bind");
    void *f_hidden = dlsym(h, "internal_helper");
    void *f_main = dlsym(h, "main");
    if (!f_comp || !f_net || f_hidden != NULL || f_main != NULL) {
        fprintf(stderr, "symbol check failed: comp=%p net=%p hidden=%p main=%p\n",
                (void*)f_comp, (void*)f_net, f_hidden, f_main);
        return 4;
    }
    /* a=10, b=20 => sum=30, "sum=30".size == 6 => 36 */
    int64_t r1 = f_comp(10, 20);
    int64_t r2 = f_net();
    printf("SHARED_OK:%lld:%lld\n", (long long)r1, (long long)r2);
    dlclose(h);
    return (r1 == 36 && r2 == 1) ? 0 : 5;
}
"#,
    )
    .unwrap();

    let cc = std::process::Command::new("cc")
        .args(["-std=c11", "-Wall", "-Wextra", "-Werror"])
        .arg(&harness_c)
        .arg("-ldl")
        .arg("-o")
        .arg(&harness_bin)
        .output()
        .expect("compile C11 harness");
    assert!(
        cc.status.success(),
        "C11 harness compile failed:\n{}",
        String::from_utf8_lossy(&cc.stderr)
    );

    for so_path in [&so_explicit, &so_auto] {
        let run = std::process::Command::new(&harness_bin)
            .arg(so_path)
            .output()
            .expect("run C11 harness");
        assert!(
            run.status.success(),
            "C11 dlopen harness failed on {}:\nstdout: {}\nstderr: {}",
            so_path.display(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "SHARED_OK:36:1"
        );
    }

    let _ = std::fs::remove_dir_all(&dir);
}
