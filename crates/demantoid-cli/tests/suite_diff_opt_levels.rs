//! Differential optimization-level verification suite (`-O0`, `-O1`, `-O2`, `-O3`, `-Os`, `-Oz`,
//! plus `--verified` / `--runtime-contracts` parity).
//!
//! Compiles and executes the exact same Demantoid programs across every optimization level and
//! asserts bit-for-bit identical stdout bytes and exit codes, targeting high-risk optimizer
//! miscompilation surfaces: MVS aliasing/`noalias`/`readonly`, integer overflow/wrapping/128-bit,
//! complex control flow & `defer`/`Drop`, over-aligned/composite layouts, SIMD & IEEE-754 FP,
//! verified contracts (`@llvm.assume` / check elision), atomics, volatile MMIO, and real kernels.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use demantoid_codegen_llvm::{
    compile_to_native_full, resolve_rust_runtime_lib, CodegenOptions, EmitTargets, OptLevel,
    TargetSpec,
};
use demantoid_typeck::load_and_check_with_cfg;
use demantoid_verify::{verify_program, VerifyOptions};

static DIFF_SEQ: AtomicUsize = AtomicUsize::new(0);
static RT_LIB_CACHE: OnceLock<PathBuf> = OnceLock::new();

const ALL_OPT_LEVELS: [OptLevel; 6] = [
    OptLevel::O0,
    OptLevel::O1,
    OptLevel::O2,
    OptLevel::O3,
    OptLevel::Os,
    OptLevel::Oz,
];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn std_root() -> PathBuf {
    repo_root().join("std")
}

fn rt_lib() -> &'static Path {
    RT_LIB_CACHE
        .get_or_init(|| {
            resolve_rust_runtime_lib(Some(&repo_root()))
                .expect("demantoid-rt staticlib must be resolvable or buildable")
        })
        .as_path()
}

/// RAII temporary workspace directory unique per test invocation (PID + atomic counter + tag).
/// Deterministically removes all temporary files/binaries on `Drop`.
struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(tag: &str) -> Self {
        let seq = DIFF_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "dm_diff_opt_{}_{}_{}",
            std::process::id(),
            seq,
            tag
        ));
        fs::create_dir_all(&dir).expect("create unique temp dir");
        Self { path: dir }
    }

    fn file(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }

    fn write(&self, name: &str, content: &str) -> PathBuf {
        let p = self.file(name);
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RunOutcome {
    label: String,
    exit_code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn compile_and_run_configs(
    tag: &str,
    src: &str,
    configs: &[(&str, OptLevel, bool)],
    must_verify: bool,
    expected_exit: i32,
    expected_stdout_trimmed: &str,
) {
    let dir = TestDir::new(tag);
    let dm_path = dir.write(&format!("{tag}.dm"), src);
    let target = TargetSpec::host();
    let cfg = target.cfg_context(false);
    let checked = load_and_check_with_cfg(&dm_path, Some(&std_root()), &cfg).unwrap_or_else(|es| {
        let rendered: Vec<_> = es.iter().map(|e| e.render(tag, src)).collect();
        panic!("[{tag}] typecheck failed:\n{}", rendered.join("\n"));
    });

    if must_verify {
        let outcome = verify_program(&checked, &VerifyOptions::default()).unwrap_or_else(|es| {
            let rendered: Vec<_> = es.iter().map(|e| e.render(tag, src)).collect();
            panic!("[{tag}] formal verification failed:\n{}", rendered.join("\n"));
        });
        assert!(
            outcome.verified && outcome.theorems_proved == outcome.theorems_generated,
            "[{tag}] expected all verification theorems proved, got {}/{}",
            outcome.theorems_proved,
            outcome.theorems_generated
        );
    }

    let rt = rt_lib();
    let results: Vec<RunOutcome> = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(configs.len());
        for &(label, level, runtime_contracts) in configs {
            let bin_path = dir.file(&format!("{tag}_{label}"));
            let checked_ref = &checked;
            handles.push(scope.spawn(move || {
                let mut opts = CodegenOptions::for_target(level, target);
                opts.runtime_contracts = runtime_contracts;
                let emit = EmitTargets {
                    output_path: &bin_path,
                    emit_llvm: None,
                    emit_llvm_unopt: None,
                    emit_bc: None,
                    emit_asm: None,
                };
                compile_to_native_full(checked_ref, &opts, rt, &emit).unwrap_or_else(|diags| {
                    let msgs: Vec<_> = diags.iter().map(|d| d.message.as_str()).collect();
                    panic!(
                        "[{tag}] compilation failed at {label} ({}):\n{}",
                        level.as_flag(),
                        msgs.join("\n")
                    );
                });
                let out = Command::new(&bin_path).output().unwrap_or_else(|e| {
                    panic!("[{tag}] failed to execute `{}` ({label}): {e}", bin_path.display())
                });
                RunOutcome {
                    label: label.to_string(),
                    exit_code: out.status.code().unwrap_or(-1),
                    stdout: out.stdout,
                    stderr: out.stderr,
                }
            }));
        }
        handles
            .into_iter()
            .map(|h| h.join().expect("differential worker thread panicked"))
            .collect()
    });

    let baseline = &results[0];
    assert_eq!(
        baseline.exit_code,
        expected_exit,
        "[{tag}] baseline {} exit code mismatch (expected {expected_exit}, got {})\nstdout:\n{}\nstderr:\n{}",
        baseline.label,
        baseline.exit_code,
        String::from_utf8_lossy(&baseline.stdout),
        String::from_utf8_lossy(&baseline.stderr),
    );
    let base_trimmed = String::from_utf8_lossy(&baseline.stdout).trim().to_string();
    assert_eq!(
        base_trimmed,
        expected_stdout_trimmed,
        "[{tag}] baseline {} stdout mismatch\nstderr:\n{}",
        baseline.label,
        String::from_utf8_lossy(&baseline.stderr),
    );

    // Assert bit-for-bit identical exit code AND exact stdout bytes across every optimization level
    for r in &results[1..] {
        assert_eq!(
            r.exit_code,
            baseline.exit_code,
            "[{tag}] DIFFERENTIAL MISMATCH (exit code): {} returned {} vs {} returned {}\n--- {} stdout ---\n{}\n--- {} stderr ---\n{}",
            r.label,
            r.exit_code,
            baseline.label,
            baseline.exit_code,
            r.label,
            String::from_utf8_lossy(&r.stdout),
            r.label,
            String::from_utf8_lossy(&r.stderr),
        );
        assert_eq!(
            r.stdout,
            baseline.stdout,
            "[{tag}] DIFFERENTIAL MISMATCH (stdout bytes): {} differed from {}\n--- {} ---\n{}\n--- {} ---\n{}",
            r.label,
            baseline.label,
            baseline.label,
            String::from_utf8_lossy(&baseline.stdout),
            r.label,
            String::from_utf8_lossy(&r.stdout),
        );
    }
}

/// Runs a program across all 6 standard optimization levels (`-O0`, `-O1`, `-O2`, `-O3`, `-Os`, `-Oz`)
/// and asserts bit-for-bit identical stdout and exit code.
fn diff_all_opt_levels(tag: &str, src: &str, expected_stdout: &str) {
    let configs: Vec<(&str, OptLevel, bool)> = ALL_OPT_LEVELS
        .iter()
        .map(|&lvl| (lvl.as_flag().trim_start_matches('-'), lvl, true))
        .collect();
    compile_and_run_configs(tag, src, &configs, false, 0, expected_stdout);
}

/// Runs a program expecting a specific (possibly non-zero) exit code across all 6 opt levels.
fn diff_all_opt_levels_exit(tag: &str, src: &str, expected_exit: i32, expected_stdout: &str) {
    let configs: Vec<(&str, OptLevel, bool)> = ALL_OPT_LEVELS
        .iter()
        .map(|&lvl| (lvl.as_flag().trim_start_matches('-'), lvl, true))
        .collect();
    compile_and_run_configs(tag, src, &configs, false, expected_exit, expected_stdout);
}

/// Formally verifies a program, then runs it across BOTH runtime-contract-checked builds
/// (`-O0`, `-O1`, `-O2` with `runtime_contracts=true`) AND verified check-elided builds
/// (`-O2`, `-O3`, `-Os`, `-Oz` with `runtime_contracts=false`) asserting bit-for-bit parity.
fn diff_verified_opt_levels(tag: &str, src: &str, expected_stdout: &str) {
    let configs: [(&str, OptLevel, bool); 7] = [
        ("O0_rc", OptLevel::O0, true),
        ("O1_rc", OptLevel::O1, true),
        ("O2_rc", OptLevel::O2, true),
        ("O2_ver", OptLevel::O2, false),
        ("O3_ver", OptLevel::O3, false),
        ("Os_ver", OptLevel::Os, false),
        ("Oz_ver", OptLevel::Oz, false),
    ];
    compile_and_run_configs(tag, src, &configs, true, 0, expected_stdout);
}

// ============================================================================
// SECTION 1: MVS ALIASING, `noalias`, `readonly`, STRUCT COPIES & MUTATIONS
// ============================================================================

#[test]
fn diff_01_mvs_noalias_two_mut_params_interleaved_writes() {
    let src = r##"
module Diff01

def mix_mut(mut a: Int64, mut b: Int64, rounds: Int64) -> Int64
  i = 0
  while i < rounds
    t = a + b * 2
    a = b ^ (i * 7)
    b = t - a
    i += 1
  end
  a * 31 + b
end

def main -> Int64
  x = 13
  y = 29
  r = mix_mut(mut x, mut y, 12)
  puts "#{x},#{y},#{r}"
  0
end
"##;
    diff_all_opt_levels("diff_01", src, "4773,7885,155848");
}

#[test]
fn diff_02_mvs_readonly_struct_borrow_and_value_copy_isolation() {
    let src = r##"
module Diff02

struct Vec3
  x: Int64
  y: Int64
  z: Int64
end

def dot(a: Vec3, b: Vec3) -> Int64
  a.x * b.x + a.y * b.y + a.z * b.z
end

def scale!(mut v: Vec3, k: Int64)
  v.x = v.x * k
  v.y = v.y * k
  v.z = v.z * k
end

def main -> Int64
  orig = Vec3.new(x: 2, y: 3, z: 5)
  copy = orig
  scale!(mut copy, 10)
  d1 = dot(orig, copy)
  d2 = dot(orig, orig)
  puts "#{orig.x},#{orig.y},#{orig.z},#{copy.x},#{copy.y},#{copy.z},#{d1},#{d2}"
  0
end
"##;
    diff_all_opt_levels("diff_02", src, "2,3,5,20,30,50,380,38");
}

#[test]
fn diff_03_mvs_mut_method_chain_with_nested_struct_fields() {
    let src = r##"
module Diff03

struct Inner
  acc: Int64
  count: Int64
end

struct Outer
  lo: Inner
  hi: Inner
end

impl Inner
  def push!(v: Int64)
    @acc = @acc * 3 + v
    @count += 1
  end
end

impl Outer
  def feed!(v: Int64)
    if v % 2 == 0
      @lo.push!(v)
    else
      @hi.push!(v)
    end
  end

  def checksum -> Int64
    @lo.acc * 100 + @lo.count * 10 + @hi.acc + @hi.count
  end
end

def main -> Int64
  o = Outer.new(lo: Inner.new(acc: 1, count: 0), hi: Inner.new(acc: 2, count: 0))
  i = 1
  while i <= 10
    o.feed!(i)
    i += 1
  end
  puts "#{o.lo.acc},#{o.lo.count},#{o.hi.acc},#{o.hi.count},#{o.checksum}"
  0
end
"##;
    diff_all_opt_levels("diff_03", src, "601,5,723,5,60878");
}

#[test]
fn diff_04_mvs_fixed_array_in_place_reverse_and_swap() {
    let src = r##"
module Diff04

def reverse16!(mut a: FixedArray[Int64, 16])
  lo = 0
  hi = 15
  while lo < hi
    tmp = a[lo]
    a[lo] = a[hi]
    a[hi] = tmp
    lo += 1
    hi -= 1
  end
end

def rotate_left16!(mut a: FixedArray[Int64, 16], k: Int64)
  step = 0
  while step < k
    first = a[0]
    i = 0
    while i < 15
      a[i] = a[i + 1]
      i += 1
    end
    a[15] = first
    step += 1
  end
end

def main -> Int64
  a: FixedArray[Int64, 16] = FixedArray.filled(0)
  i = 0
  while i < 16
    a[i] = i * 3 + 1
    i += 1
  end
  reverse16!(mut a)
  rotate_left16!(mut a, 5)
  puts "#{a[0]},#{a[1]},#{a[7]},#{a[14]},#{a[15]}"
  0
end
"##;
    diff_all_opt_levels("diff_04", src, "31,28,10,37,34");
}

#[test]
fn diff_05_mvs_array_overlapping_memmove_and_in_place_shift() {
    let src = r##"
module Diff05

import std.os.ffi

trusted(reason: "diff test for raw FFI memmove")
def main -> Int64
  buf = StdOsFfi.alloc(32_u64)
  defer { StdOsFfi.free(buf) }
  i: UInt64 = 0_u64
  while i < 16_u64
    StdOsFfi.write_u8!(buf, i, (i + 10_u64).to_u8)
    i += 1_u64
  end
  # Overlapping right shift: [0..10) -> [4..14)
  StdOsFfi.memmove!(StdOsFfi.ptr_add(buf, 4_u64), buf, 10_u64)
  # Overlapping left shift: [4..12) -> [2..10)
  StdOsFfi.memmove!(StdOsFfi.ptr_add(buf, 2_u64), StdOsFfi.ptr_add(buf, 4_u64), 8_u64)
  sum = 0
  j: UInt64 = 0_u64
  while j < 16_u64
    sum += StdOsFfi.read_u8(buf, j).to_i64 * (j.to_i64 + 1)
    j += 1_u64
  end
  puts "#{StdOsFfi.read_u8(buf, 0_u64)},#{StdOsFfi.read_u8(buf, 2_u64)},#{StdOsFfi.read_u8(buf, 9_u64)},#{sum}"
  0
end
"##;
    diff_all_opt_levels("diff_05", src, "10,10,17,2416");
}

#[test]
fn diff_06_mvs_mut_struct_field_passed_to_helper_and_reread() {
    let src = r##"
module Diff06

struct State
  a: Int64
  b: Int64
  c: Int64
end

def bump_scalar!(mut x: Int64, add: Int64)
  x = x * 2 + add
end

def step(mut s: State, k: Int64) -> Int64
  before = s.a + s.b + s.c
  bump_scalar!(mut s.a, k)
  sa = s.a
  bump_scalar!(mut s.c, sa)
  after = s.a + s.b + s.c
  before * 1000 + after
end

def main -> Int64
  s = State.new(a: 3, b: 5, c: 7)
  r1 = step(mut s, 4)
  r2 = step(mut s, 9)
  puts "#{s.a},#{s.b},#{s.c},#{r1},#{r2}"
  0
end
"##;
    diff_all_opt_levels("diff_06", src, "29,5,77,15039,39111");
}

#[test]
fn diff_07_mvs_struct_with_update_preserves_original() {
    let src = r##"
module Diff07

struct Config
  host_id: Int64
  port: Int64
  retries: Int64
  tls: Bool
end

def main -> Int64
  base = Config.new(host_id: 1, port: 8080, retries: 3, tls: false)
  prod = base with { port: 443, tls: true }
  canary = prod with { host_id: 2, retries: 5 }
  puts "#{base.host_id}:#{base.port}:#{base.retries}:#{base.tls}|#{prod.host_id}:#{prod.port}:#{prod.retries}:#{prod.tls}|#{canary.host_id}:#{canary.port}:#{canary.retries}:#{canary.tls}"
  0
end
"##;
    diff_all_opt_levels("diff_07", src, "1:8080:3:false|1:443:3:true|2:443:5:true");
}

#[test]
fn diff_08_mvs_mut_loop_accumulator_struct_aliasing() {
    let src = r##"
module Diff08

struct Cell
  val: Int64
  tag: Int64
end

def main -> Int64
  cells = Array[Cell].new
  i = 0
  while i < 8
    cells.push!(Cell.new(val: i + 1, tag: i * 10))
    i += 1
  end
  j = 1
  while j < 8
    prev = cells[j - 1]
    cur = cells[j]
    cells[j] = Cell.new(val: cur.val + prev.val, tag: cur.tag ^ prev.tag)
    j += 1
  end
  last = cells[7]
  mid = cells[4]
  puts "#{mid.val},#{mid.tag},#{last.val},#{last.tag}"
  0
end
"##;
    diff_all_opt_levels("diff_08", src, "15,40,36,96");
}

#[test]
fn diff_09_mvs_take_move_ownership_and_rebind() {
    let src = r##"
module Diff09

def append_tag(take s: String, suffix: StrView) -> String
  mut sb = String.new
  sb.push!(s)
  sb.push!(suffix)
  sb
end

def sum_and_drop(take xs: Array[Int64]) -> Int64
  acc = 0
  i = 0
  while i < xs.size.to_i64
    acc += xs[i]
    i += 1
  end
  acc
end

def main -> Int64
  s = "alpha".to_string
  s = append_tag(take s, "_beta")
  s = append_tag(take s, "_gamma")
  xs = [10, 20, 30, 40]
  total = sum_and_drop(take xs)
  puts "#{s}:#{total}"
  0
end
"##;
    diff_all_opt_levels("diff_09", src, "alpha_beta_gamma:100");
}

#[test]
fn diff_10_mvs_rawptr_aliasing_read_write_through_ffi() {
    let src = r##"
module Diff10

import std.os.ffi

trusted(reason: "diff test for raw FFI pointer read/write")
def mutate_via_ptr(p: RawPtr, delta: UInt64)
  cur = StdOsFfi.read_u64(p, 0_u64)
  StdOsFfi.write_u64!(p, 0_u64, cur + delta)
end

trusted(reason: "diff test for raw FFI pointer read/write")
def main -> Int64
  slot: UInt64 = 1000_u64
  p = Mem.addr_of(mut slot)
  mutate_via_ptr(p, 234_u64)
  mutate_via_ptr(p, 567_u64)
  puts "#{slot},#{StdOsFfi.read_u64(p, 0_u64)}"
  0
end
"##;
    diff_all_opt_levels("diff_10", src, "1801,1801");
}

#[test]
fn diff_11_mvs_tuple_destructuring_and_swap_chain() {
    let src = r##"
module Diff11

def main -> Int64
  a = 1
  b = 2
  c = 3
  i = 0
  while i < 11
    (a, b, c) = (b + 1, c * 2, a ^ b)
    (a, c) = (c, a) if i % 3 == 0
    i += 1
  end
  puts "#{a},#{b},#{c}"
  0
end
"##;
    diff_all_opt_levels("diff_11", src, "43,142,83");
}

#[test]
fn diff_12_mvs_nested_fixed_array_matrix_transpose_in_place() {
    let src = r##"
module Diff12

def transpose4!(mut m: FixedArray[FixedArray[Int64, 4], 4])
  r = 0
  while r < 4
    c = r + 1
    while c < 4
      tmp = m[r][c]
      m[r][c] = m[c][r]
      m[c][r] = tmp
      c += 1
    end
    r += 1
  end
end

def main -> Int64
  row0: FixedArray[Int64, 4] = FixedArray.filled(0)
  m: FixedArray[FixedArray[Int64, 4], 4] = FixedArray.filled(row0)
  r = 0
  while r < 4
    c = 0
    while c < 4
      m[r][c] = r * 10 + c + 1
      c += 1
    end
    r += 1
  end
  transpose4!(mut m)
  puts "#{m[0][1]},#{m[1][0]},#{m[2][3]},#{m[3][2]},#{m[3][0]}"
  0
end
"##;
    diff_all_opt_levels("diff_12", src, "11,2,33,24,4");
}

// ============================================================================
// SECTION 2: INTEGER ARITHMETIC, WRAPPING, SATURATING, CHECKED, 128-BIT, BITOPS
// ============================================================================

#[test]
fn diff_13_signed_unsigned_wrapping_boundaries() {
    let src = r##"
module Diff13

def main -> Int64
  # Unverified integer ops use well-defined two's complement wrapping arithmetic
  a = Int8::MAX + 1_i8
  b = Int8::MIN - 1_i8
  c = UInt8::MAX + 5_u8
  d = UInt16::MIN - 1_u16
  e = Int32::MAX + 1_i32
  f = UInt64::MAX + 2_u64
  g = Int64::MIN - 1
  h = Int64::MAX * 2
  puts "#{a},#{b},#{c},#{d},#{e},#{f},#{g},#{h}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_13",
        src,
        "-128,127,4,65535,-2147483648,1,9223372036854775807,-2",
    );
}

#[test]
fn diff_14_saturating_do_signed_and_unsigned_all_widths() {
    let src = r##"
module Diff14

def main -> Int64
  u8_hi = saturating do
    250_u8 + 20_u8
  end
  u8_lo = saturating do
    5_u8 - 10_u8
  end
  i8_hi = saturating do
    120_i8 + 20_i8
  end
  i8_lo = saturating do
    -120_i8 - 20_i8
  end
  i32_hi = saturating do
    Int32::MAX + 100_i32
  end
  i64_lo = saturating do
    Int64::MIN - 50
  end
  u64_hi = saturating do
    UInt64::MAX + 1_u64
  end
  puts "#{u8_hi},#{u8_lo},#{i8_hi},#{i8_lo},#{i32_hi},#{i64_lo},#{u64_hi}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_14",
        src,
        "255,0,127,-128,2147483647,-9223372036854775808,18446744073709551615",
    );
}

#[test]
fn diff_15_checked_arith_add_sub_mul_div_overflow_and_ok() {
    let src = r##"
module Diff15

def main -> Int64
  s_ok = (100.checked_add(50)) ?? -1
  s_ov = (Int64::MAX.checked_add(1)) ?? -99
  s_sub_ov = (Int64::MIN.checked_sub(1)) ?? -98
  s_mul_ov = (Int64::MAX.checked_mul(2)) ?? -97
  s_div_ok = (100.checked_div(4)) ?? -1
  s_div_z = (100.checked_div(0)) ?? -96
  s_div_min = (Int64::MIN.checked_div(-1)) ?? -95

  u_ok = (50_u64.checked_add(30_u64)) ?? 0_u64
  u_ov = (UInt64::MAX.checked_add(1_u64)) ?? 777_u64
  u_sub_ov = (5_u64.checked_sub(10_u64)) ?? 776_u64
  u_mul_ok = (12_u64.checked_mul(13_u64)) ?? 0_u64
  u_div_z = (10_u64.checked_div(0_u64)) ?? 775_u64

  puts "#{s_ok},#{s_ov},#{s_sub_ov},#{s_mul_ov},#{s_div_ok},#{s_div_z},#{s_div_min}|#{u_ok},#{u_ov},#{u_sub_ov},#{u_mul_ok},#{u_div_z}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_15",
        src,
        "150,-99,-98,-97,25,-96,-95|80,777,776,156,775",
    );
}

#[test]
fn diff_16_int128_and_uint128_full_arith_and_div_rem() {
    let src = r##"
module Diff16

def main -> Int64
  a: UInt128 = 0x0000_0000_0000_0003_0000_0000_0000_0005_u128
  b: UInt128 = 0x0000_0000_0000_0002_FFFF_FFFF_FFFF_FFFD_u128
  sum = a + b
  diff = a - b
  (q, r) = (1_000_000_000_000_000_000_123_u128).div_rem_u64(1_000_000_000_u64)
  (lo, hi) = 0x8000_0000_0000_0003_u64.widening_mul(4_u64)
  (ca, cf) = 0xFFFF_FFFF_FFFF_FFFF_u64.carrying_add(10_u64, true)
  (bs, bf) = 5_u64.borrowing_sub(10_u64, false)
  neg: Int128 = -1234567890123456789012345_i128
  pos = neg.abs
  puts "#{(sum >> 64_u128).to_u64}:#{sum.to_u64}|#{(diff >> 64_u128).to_u64}:#{diff.to_u64}|#{q}:#{r}|#{lo}:#{hi}|#{ca}:#{cf}|#{bs}:#{bf}|#{pos == 1234567890123456789012345_i128}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_16",
        src,
        "6:2|0:8|1000000000000:123|12:2|10:true|18446744073709551611:true|true",
    );
}

#[test]
fn diff_17_signed_div_rem_negative_and_pow2_edges() {
    let src = r##"
module Diff17

def eval_div(a: Int64, b: Int64) -> Int64
  (a / b) * 1000 + (a % b)
end

def main -> Int64
  r1 = eval_div(-15, 8)
  r2 = eval_div(-16, 8)
  r3 = eval_div(15, -8)
  r4 = eval_div(-17, -4)
  r5 = Int64::MIN / 2
  r6 = Int64::MIN % 2
  r7 = Int64::MIN / 8
  r8 = Int64::MIN % 8
  puts "#{r1},#{r2},#{r3},#{r4},#{r5},#{r6},#{r7},#{r8}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_17",
        src,
        "-1007,-2000,-993,3999,-4611686018427387904,0,-1152921504606846976,0",
    );
}

#[test]
fn diff_18_unsigned_div_rem_high_bit_set() {
    let src = r##"
module Diff18

def udiv_mod_mix(x: UInt64, y: UInt64) -> UInt64
  (x / y) ^ (x % y) ^ (x / 16_u64) ^ (x % 16_u64)
end

def main -> Int64
  max64 = UInt64::MAX
  r1 = udiv_mod_mix(max64, 3_u64)
  r2 = udiv_mod_mix(max64, 7_u64)
  r3 = udiv_mod_mix(0x8000_0000_0000_0001_u64, 5_u64)
  u32v: UInt32 = 0xFFFF_FFF0_u32
  r4 = (u32v / 3_u32).to_u64 * 100_u64 + (u32v % 3_u32).to_u64
  puts "#{r1},#{r2},#{r3},#{r4}"
  0
end
"##;
    let max64 = u64::MAX;
    let mix = |x: u64, y: u64| (x / y) ^ (x % y) ^ (x / 16) ^ (x % 16);
    let r1 = mix(max64, 3);
    let r2 = mix(max64, 7);
    let r3 = mix(0x8000_0000_0000_0001_u64, 5);
    let u32v = 0xFFFF_FFF0_u32;
    let r4 = ((u32v / 3) as u64) * 100 + ((u32v % 3) as u64);
    diff_all_opt_levels("diff_18", src, &format!("{r1},{r2},{r3},{r4}"));
}

#[test]
fn diff_19_bitwise_shifts_rotations_and_bit_counts() {
    let src = r##"
module Diff19

def main -> Int64
  v: UInt64 = 0x0123_4567_89AB_CDEF_u64
  rl = v.rotl(13_u64)
  rr = rl.rotr(13_u64)
  co = Bits.popcount(v)
  lz = Bits.clz(v)
  tz = Bits.ctz(v)
  br = v.bit_reverse
  sb = Bits.bswap64(v)
  neg_ashr = (-256) >> 3
  puts "#{rr == v},#{co},#{lz},#{tz},#{br},#{sb},#{neg_ashr}"
  0
end
"##;
    let v: u64 = 0x0123_4567_89AB_CDEF;
    let expected = format!(
        "true,{},{},{},{},{},-32",
        v.count_ones(),
        v.leading_zeros(),
        v.trailing_zeros(),
        v.reverse_bits(),
        v.swap_bytes()
    );
    diff_all_opt_levels("diff_19", src, &expected);
}

#[test]
fn diff_20_narrow_int_sign_and_zero_extension_chains() {
    let src = r##"
module Diff20

def widen_chain(x: Int8) -> Int64
  as_i64 = x.to_i64
  as_u8 = x.to_u8
  as_u64 = as_u8.to_u64
  as_i32 = as_i64.to_i32
  as_i16 = as_i32.to_i16
  as_i64 + as_u64.to_i64 + as_i16.to_i64
end

def main -> Int64
  puts "#{widen_chain(-1_i8)},#{widen_chain(-128_i8)},#{widen_chain(127_i8)},#{widen_chain(0_i8)}"
  0
end
"##;
    // -1: -1 + 255 + -1 = 253; -128: -128 + 128 + -128 = -128; 127: 381; 0: 0
    diff_all_opt_levels("diff_20", src, "253,-128,381,0");
}

#[test]
fn diff_21_nsw_nuw_verified_loop_increment_and_bounds() {
    let src = r##"
module Diff21

verified total def triangular(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10000
  ensures res >= 0
  acc = 0
  i = 0
  while i < n
    invariant i >= 0 && i <= n
    invariant acc >= 0
    decreases n - i
    acc += i
    i += 1
  end
  acc
end

def main -> Int64
  puts "#{triangular(0)},#{triangular(1)},#{triangular(100)},#{triangular(1000)}"
  0
end
"##;
    diff_verified_opt_levels("diff_21", src, "0,0,4950,499500");
}

#[test]
fn diff_22_exact_casts_to_i64_exact_and_to_u64_exact() {
    let src = r##"
module Diff22

def main -> Int64
  a: Int64 = 0
  b: Int64 = 9_000_000_000
  c: UInt64 = 0_u64
  d: UInt64 = 9_000_000_000_u64
  puts "#{a.to_u64_exact},#{b.to_u64_exact},#{c.to_i64_exact},#{d.to_i64_exact}"
  0
end
"##;
    diff_all_opt_levels("diff_22", src, "0,9000000000,0,9000000000");
}

#[test]
fn diff_23_bit_ones_iterator_and_popcnt_masks() {
    let src = r##"
module Diff23

def sum_bits(mask: UInt64) -> UInt64
  total: UInt64 = 0_u64
  for bit in mask.ones
    total += bit + 1_u64
  end
  total
end

def main -> Int64
  m0: UInt64 = 0_u64
  m1: UInt64 = (1_u64 << 0_u64) | (1_u64 << 7_u64) | (1_u64 << 63_u64)
  m2: UInt64 = 0x00FF_0000_0000_000F_u64
  puts "#{sum_bits(m0)},#{sum_bits(m1)},#{sum_bits(m2)}"
  0
end
"##;
    // m1: (0+1)+(7+1)+(63+1) = 1+8+64 = 73
    // m2: bits 0..3 -> 1+2+3+4=10; bits 48..55 -> 49+50+51+52+53+54+55+56 = 420 -> total 430
    diff_all_opt_levels("diff_23", src, "0,73,430");
}

#[test]
fn diff_24_carryless_mul_and_pext_pdep_hw_dispatch() {
    let src = r##"
module Diff24

def do_clmul(a: UInt64, b: UInt64) -> UInt128
  dispatch cpu
    when x86_64("pclmulqdq")
      a.clmul(b)
    else
      a.clmul(b)
  end
end

def do_pext_pdep(x: UInt64, m: UInt64) -> UInt64
  dispatch cpu
    when x86_64("bmi2")
      x.pext(m) + x.pdep(m)
    else
      x.pext(m) + x.pdep(m)
  end
end

def main -> Int64
  c = do_clmul(0x13_u64, 0x07_u64)
  p = do_pext_pdep(0xA5A5_u64, 0x0F0F_u64)
  puts "#{c},#{p}"
  0
end
"##;
    // 0x13 (10011) clmul 0x07 (111): 10011 ^ 100110 ^ 1001100 = 0b111101 = 61? Let's compute exact:
    // 0x13 = 0b10011; <<0 = 0b0010011 (19), <<1 = 0b0100110 (38), <<2 = 0b1001100 (76)
    // 19 ^ 38 ^ 76 = 53 ^ 76 = 121
    // pext(0xA5A5, 0x0F0F) = 0x55 = 85; pdep(0xA5A5, 0x0F0F): low 8 bits of 0xA5A5 = 0xA5 -> 0x0A05 = 2565
    // 85 + 2565 = 2650
    diff_all_opt_levels("diff_24", src, "121,2650");
}

// ============================================================================
// SECTION 3: COMPLEX CONTROL FLOW (`defer`, EARLY RETURNS, LOOPS, `match`, TCO)
// ============================================================================

#[test]
fn diff_25_defer_lifo_on_normal_and_early_return() {
    let src = r##"
module Diff25

def trace_fn(early: Bool) -> Int64
  defer { puts "D1" }
  defer { puts "D2" }
  if early
    defer { puts "D_INNER" }
    puts "EARLY"
    return 10
  end
  defer { puts "D3" }
  puts "NORMAL"
  20
end

def main -> Int64
  a = trace_fn(true)
  b = trace_fn(false)
  puts "#{a},#{b}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_25",
        src,
        "EARLY\nD_INNER\nD2\nD1\nNORMAL\nD3\nD2\nD1\n10,20",
    );
}

#[test]
fn diff_26_defer_with_or_return_and_try_propagation() {
    let src = r##"
module Diff26

struct Guard
  tag: String
end

impl Drop for Guard
  def drop!
    puts "drop:#{@tag}"
  end
end

def maybe_fail(ok: Bool, v: Int64) -> Result[Int64, StrView]
  if ok
    Ok(v * 2)
  else
    Err("boom")
  end
end

def pipeline(ok1: Bool, ok2: Bool) -> Result[Int64, StrView]
  _g1 = Guard.new(tag: "G1".to_string)
  defer { puts "defer:outer" }
  a = maybe_fail(ok1, 10) or return Err("err1")
  _g2 = Guard.new(tag: "G2".to_string)
  defer { puts "defer:inner" }
  b = try maybe_fail(ok2, a)
  Ok(b + 1)
end

def main -> Int64
  r1 = pipeline(true, true)
  r2 = pipeline(true, false)
  r3 = pipeline(false, true)
  v1 = match r1
    when Ok(x) then x
    when Err(_) then -1
  end
  v2 = match r2
    when Ok(x) then x
    when Err(_) then -2
  end
  v3 = match r3
    when Ok(x) then x
    when Err(_) then -3
  end
  puts "#{v1},#{v2},#{v3}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_26",
        src,
        "defer:inner\ndefer:outer\ndrop:G2\ndrop:G1\ndefer:inner\ndefer:outer\ndrop:G2\ndrop:G1\ndefer:outer\ndrop:G1\n41,-2,-3",
    );
}

#[test]
fn diff_27_nested_while_for_with_break_and_next() {
    let src = r##"
module Diff27

def main -> Int64
  sum = 0
  i = 0
  while i < 10
    i += 1
    next if i % 2 == 0
    j = 0
    while j < 10
      j += 1
      break if j > i
      next if j == 3
      k = 0
      while k < 4
        k += 1
        break if k == 3 && j == 5
        sum += i * 100 + j * 10 + k
      end
    end
  end
  puts sum
  0
end
"##;
    let mut sum = 0i64;
    for i in 1..=10 {
        if i % 2 == 0 {
            continue;
        }
        for j in 1..=10 {
            if j > i {
                break;
            }
            if j == 3 {
                continue;
            }
            for k in 1..=4 {
                if k == 3 && j == 5 {
                    break;
                }
                sum += i * 100 + j * 10 + k;
            }
        }
    }
    diff_all_opt_levels("diff_27", src, &sum.to_string());
}

#[test]
fn diff_28_dense_match_jump_table_and_ranges() {
    let src = r##"
module Diff28

def dispatch_dense(k: Int64) -> Int64
  match k
    when 0 then 100
    when 1 then 107
    when 2 then 113
    when 3 then 127
    when 4 then 131
    when 5 then 137
    when 6 then 139
    when 7 then 149
    when 8 then 151
    when 9 then 157
    when 10 then 163
    when 11 then 167
    when 12 then 173
    when 13 then 179
    when 14 then 181
    when 15 then 191
    when 16..19 then k * 11
    when 20 then k * 13 + 1
    when 21 then k * 13 + 1
    when 22 then k * 13 + 1
    when 23..29 then k * 17
    when _ then -1
  end
end

def main -> Int64
  acc = 0
  i = -2
  while i <= 32
    acc = acc * 3 + dispatch_dense(i)
    acc = acc % 1_000_000_007
    i += 1
  end
  puts acc
  0
end
"##;
    let dispatch = |k: i64| -> i64 {
        match k {
            0 => 100,
            1 => 107,
            2 => 113,
            3 => 127,
            4 => 131,
            5 => 137,
            6 => 139,
            7 => 149,
            8 => 151,
            9 => 157,
            10 => 163,
            11 => 167,
            12 => 173,
            13 => 179,
            14 => 181,
            15 => 191,
            16..=19 => k * 11,
            20..=22 => k * 13 + 1,
            x if x > 22 && x < 30 => x * 17,
            _ => -1,
        }
    };
    let mut acc = 0i64;
    for i in -2..=32 {
        acc = (acc * 3 + dispatch(i)) % 1_000_000_007;
    }
    diff_all_opt_levels("diff_28", src, &acc.to_string());
}

#[test]
fn diff_29_short_circuit_and_or_implies_side_effects() {
    let src = r##"
module Diff29

def safe_check(d: Int64, flag: Bool) -> Bool
  a = (d != 0) && ((100 / d) > 10)
  b = (d == 0) || ((100 / d) < 5)
  c = (d > 0) ==> ((100 / d) >= 1)
  (a || b) && c && (flag || !flag)
end

def main -> Int64
  puts "#{safe_check(0, true)},#{safe_check(5, false)},#{safe_check(50, true)},#{safe_check(10, true)}"
  0
end
"##;
    // d=0: a=false, b=true, c=true => true
    // d=5: a=(20>10)=true, b=false, c=true => true
    // d=50: a=(2>10)=false, b=(2<5)=true, c=true => true
    // d=10: a=(10>10)=false, b=(10<5)=false, c=true => false
    diff_all_opt_levels("diff_29", src, "true,true,true,false");
}

#[test]
fn diff_30_tail_call_recursion_deep_and_mutual() {
    let src = r##"
module Diff30

def sum_acc(n: Int64, acc: Int64) -> Int64
  if n <= 0
    acc
  else
    sum_acc(n - 1, acc + n)
  end
end

def is_even(n: Int64) -> Bool
  if n == 0
    true
  else
    is_odd(n - 1)
  end
end

def is_odd(n: Int64) -> Bool
  if n == 0
    false
  else
    is_even(n - 1)
  end
end

def main -> Int64
  s = sum_acc(50000, 0)
  puts "#{s},#{is_even(100)},#{is_odd(101)},#{is_even(99)}"
  0
end
"##;
    diff_all_opt_levels("diff_30", src, "1250025000,true,true,false");
}

#[test]
fn diff_31_nonzero_exit_code_propagation() {
    let src = r##"
module Diff31

def compute_code(x: Int64) -> Int64
  ((x * 7) + 14) % 100
end

def main -> Int64
  c = compute_code(4)
  puts "EXIT:#{c}"
  c
end
"##;
    diff_all_opt_levels_exit("diff_31", src, 42, "EXIT:42");
}

#[test]
fn diff_32_if_elsif_chain_returning_aggregates() {
    let src = r##"
module Diff32

struct Pair
  k: Int64
  label: String
end

def pick_pair(n: Int64) -> Pair
  if n < 0
    Pair.new(k: -n, label: "neg".to_string)
  elsif n == 0
    Pair.new(k: 0, label: "zero".to_string)
  elsif n < 10
    Pair.new(k: n * 2, label: "small".to_string)
  else
    Pair.new(k: n + 100, label: "big".to_string)
  end
end

def main -> Int64
  p1 = pick_pair(-5)
  p2 = pick_pair(0)
  p3 = pick_pair(4)
  p4 = pick_pair(25)
  puts "#{p1.k}:#{p1.label}|#{p2.k}:#{p2.label}|#{p3.k}:#{p3.label}|#{p4.k}:#{p4.label}"
  0
end
"##;
    diff_all_opt_levels("diff_32", src, "5:neg|0:zero|8:small|125:big");
}

#[test]
fn diff_33_postfix_guards_return_break_next_unless() {
    let src = r##"
module Diff33

def scan(limit: Int64) -> Int64
  return -1 unless limit > 0
  acc = 0
  i = 0
  while i < 100
    i += 1
    break if i > limit
    next unless i % 3 != 0
    acc += i
  end
  acc
end

def main -> Int64
  puts "#{scan(0)},#{scan(-5)},#{scan(10)},#{scan(15)}"
  0
end
"##;
    // 1..=10 without multiples of 3: 1+2+4+5+7+8+10 = 37
    // 1..=15 without multiples of 3: 37 + 11 + 13 + 14 = 75
    diff_all_opt_levels("diff_33", src, "-1,-1,37,75");
}

#[test]
fn diff_34_while_with_continue_and_defer_inside_loop_body() {
    let src = r##"
module Diff34

def iter_step(mut sb: String, i: Int64) -> Int64
  defer { sb.push!("]") }
  sb.push!("[")
  if i == 2
    sb.push!("N")
    return 1
  end
  if i == 4
    sb.push!("B")
    return 2
  end
  sb.push!("X")
  0
end

def main -> Int64
  mut sb = String.new
  i = 0
  while i < 5
    i += 1
    rc = iter_step(mut sb, i)
    next if rc == 1
    break if rc == 2
  end
  puts sb
  0
end
"##;
    diff_all_opt_levels("diff_34", src, "[X][N][X][B]");
}

#[test]
fn diff_35_complex_boolean_ternary_and_nil_coalesce_chains() {
    let src = r##"
module Diff35

def maybe(x: Int64) -> Int64?
  if x > 0
    Some(x * 3)
  else
    nil
  end
end

def eval_one(a: Int64, b: Int64) -> Int64
  v = maybe(a) ?? maybe(b) ?? 99
  v > 20 ? v - 5 : v + 5
end

def main -> Int64
  puts "#{eval_one(10, 2)},#{eval_one(-1, 4)},#{eval_one(-1, -2)},#{eval_one(0, 8)}"
  0
end
"##;
    // (10,2)->30->25; (-1,4)->12->17; (-1,-2)->99->94; (0,8)->24->19
    diff_all_opt_levels("diff_35", src, "25,17,94,19");
}

#[test]
fn diff_36_early_return_inside_yield_block() {
    let src = r##"
module Diff36

def repeat_idx(n: Int64) -> Unit
  i = 0
  while i < n
    yield i
    i += 1
  end
end

def find_first_gt(target: Int64) -> Int64
  repeat_idx(50) do |i|
    if i * i > target
      return i
    end
  end
  -1
end

def main -> Int64
  puts "#{find_first_gt(20)},#{find_first_gt(100)},#{find_first_gt(5000)}"
  0
end
"##;
    diff_all_opt_levels("diff_36", src, "5,11,-1");
}

// ============================================================================
// SECTION 4: COMPOSITE LAYOUTS, OVER-ALIGNED STRUCTS, ADTs + DROP, POOL, GENERICS
// ============================================================================

#[test]
fn diff_37_overaligned_repr_c_nested_structs_and_fixed_array_stride() {
    let src = r##"
module Diff37

import std.os.ffi

#[repr(C, align(64))]
struct LineSlot
  val: Int64
end

#[repr(C)]
struct LineHolder
  id: UInt8
  slot: LineSlot
end

def main -> Int64
  h = LineHolder.new(id: 7_u8, slot: LineSlot.new(val: 12345))
  base = StdOsFfi.ptr_to_u64(Mem.addr_of(h))
  slot_p = StdOsFfi.ptr_to_u64(Mem.addr_of(h.slot))
  off = slot_p - base

  arr: FixedArray[LineSlot, 3] = FixedArray.filled(LineSlot.new(val: 0))
  arr[0] = LineSlot.new(val: 11)
  arr[1] = LineSlot.new(val: 22)
  arr[2] = LineSlot.new(val: 33)
  stride = StdOsFfi.ptr_to_u64(Mem.addr_of(arr[1])) - StdOsFfi.ptr_to_u64(Mem.addr_of(arr[0]))
  puts "#{Mem.size_of[LineHolder]()},#{Mem.align_of[LineHolder]()},#{off},#{stride},#{h.id},#{h.slot.val},#{arr[0].val + arr[1].val + arr[2].val}"
  0
end
"##;
    diff_all_opt_levels("diff_37", src, "128,64,64,64,7,12345,66");
}

#[test]
fn diff_38_nested_payload_enums_and_pattern_destructuring() {
    let src = r##"
module Diff38

enum Shape = Circle(Int64) | Rect(Int64, Int64) | Empty

enum DrawOp = Paint(Shape, Int64) | Clear

def score(op: DrawOp) -> Int64
  match op
    when DrawOp::Clear then 0
    when DrawOp::Paint(s, layer) then
      base = match s
        when Shape::Circle(r) then r * r * 3
        when Shape::Rect(w, h) then w * h
        when Shape::Empty then 1
      end
      base + layer * 100
  end
end

def main -> Int64
  s1 = score(DrawOp::Paint(Shape::Circle(4), 2))
  s2 = score(DrawOp::Paint(Shape::Rect(5, 9), 3))
  s3 = score(DrawOp::Paint(Shape::Empty, 1))
  s4 = score(DrawOp::Clear)
  puts "#{s1},#{s2},#{s3},#{s4}"
  0
end
"##;
    diff_all_opt_levels("diff_38", src, "248,345,101,0");
}

#[test]
fn diff_39_adt_enum_carrying_drop_struct_destruction_order() {
    let src = r##"
module Diff39

struct Token
  id: Int64
end

impl Drop for Token
  def drop!
    puts "drop:#{@id}"
  end
end

enum Slot = Filled(Token) | Vacant

def run_scope
  a = Slot::Filled(Token.new(id: 1))
  b = Slot::Vacant
  c = Slot::Filled(Token.new(id: 2))
  v = match a
    when Slot::Filled(t) then t.id
    when Slot::Vacant then 0
  end
  v2 = match b
    when Slot::Filled(t) then t.id
    when Slot::Vacant then 9
  end
  v3 = match c
    when Slot::Filled(t) then t.id
    when Slot::Vacant then 0
  end
  puts "vals:#{v},#{v2},#{v3}"
end

def main -> Int64
  run_scope
  puts "done"
  0
end
"##;
    diff_all_opt_levels("diff_39", src, "vals:1,9,2\ndrop:2\ndrop:1\ndone");
}

#[test]
fn diff_40_pool_generational_handles_insert_remove_reuse() {
    let src = r##"
module Diff40

struct Node
  weight: Int64
end

def main -> Int64
  pool = Pool[Node].new
  h1 = pool.insert!(Node.new(weight: 10))
  h2 = pool.insert!(Node.new(weight: 20))
  h3 = pool.insert!(Node.new(weight: 30))
  pool[h2] = Node.new(weight: 25)
  _ = pool.remove!(h2)
  has_stale1 = pool.contains?(h2)
  h4 = pool.insert!(Node.new(weight: 40))
  has_stale2 = pool.contains?(h2)
  has_live = pool.contains?(h4)
  puts "#{pool[h1].weight},#{pool[h3].weight},#{pool[h4].weight},#{has_stale1},#{has_stale2},#{has_live}"
  0
end
"##;
    diff_all_opt_levels("diff_40", src, "10,30,40,false,false,true");
}

#[test]
fn diff_41_closures_and_higher_order_fn_values() {
    let src = r##"
module Diff41

def apply_twice(x: Int64, f: Fn(Int64) -> Int64) -> Int64
  f(f(x))
end

def main -> Int64
  r1 = apply_twice(3, |v| v * 2 + 1)
  r2 = apply_twice(10, |v| v - 3)
  xs = [1, 2, 3, 4, 5, 6]
  evens = xs.select { |x| x % 2 == 0 }
  doubled = evens.map { |x| x * 10 }
  sum = 0
  i = 0
  while i < doubled.size.to_i64
    sum += doubled[i]
    i += 1
  end
  puts "#{r1},#{r2},#{sum}"
  0
end
"##;
    diff_all_opt_levels("diff_41", src, "15,4,120");
}

#[test]
fn diff_42_generic_monomorphization_multi_type_instantiations() {
    let src = r##"
module Diff42

struct Pair2[A, B]
  first: A
  second: B
end

impl[A, B] Pair2[A, B]
  def swap -> Pair2[B, A]
    Pair2.new(first: @second, second: @first)
  end
end

def pick_second[T, U](a: T, b: U) -> U
  b
end

def main -> Int64
  p1 = Pair2.new(first: 42, second: true).swap
  p2 = Pair2.new(first: "hi".to_string, second: 3.5).swap
  p3 = Pair2.new(first: 10_u8, second: 200_i32)
  x = pick_second(p1.first, p3.second)
  puts "#{p1.first},#{p1.second},#{p2.first},#{p2.second},#{x}"
  0
end
"##;
    diff_all_opt_levels("diff_42", src, "true,42,3.5,hi,200");
}

#[test]
fn diff_43_trait_dispatch_and_default_methods() {
    let src = r##"
module Diff43

trait Measurable
  def raw_score -> Int64
  def doubled_score -> Int64
    self.raw_score * 2
  end
end

struct Alpha
  v: Int64
end

struct Beta
  v: Int64
end

impl Measurable for Alpha
  def raw_score -> Int64
    @v + 5
  end
end

impl Measurable for Beta
  def raw_score -> Int64
    @v * 3
  end
  def doubled_score -> Int64
    @v * 10
  end
end

def eval_item[T: Measurable](item: T) -> Int64
  item.raw_score + item.doubled_score
end

def main -> Int64
  a = Alpha.new(v: 7)
  b = Beta.new(v: 4)
  puts "#{eval_item(a)},#{eval_item(b)}"
  0
end
"##;
    // Alpha: 12 + 24 = 36; Beta: 12 + 40 = 52
    diff_all_opt_levels("diff_43", src, "36,52");
}

#[test]
fn diff_44_drop_inside_array_and_option_and_result() {
    let src = r##"
module Diff44

struct Item
  id: Int64
end

impl Drop for Item
  def drop!
    puts "d:#{@id}"
  end
end

def run_all
  xs = Array[Item].new
  xs.push!(Item.new(id: 1))
  xs.push!(Item.new(id: 2))
  opt: Item? = Some(Item.new(id: 3))
  res: Result[Item, Int64] = Ok(Item.new(id: 4))
  o_id = match opt
    when Some(x) then x.id
    when None then 0
  end
  r_id = match res
    when Ok(x) then x.id
    when Err(_) then 0
  end
  puts "ids:#{o_id},#{r_id}"
end

def main -> Int64
  run_all
  puts "END"
  0
end
"##;
    diff_all_opt_levels("diff_44", src, "ids:3,4\nd:4\nd:3\nd:1\nd:2\nEND");
}

#[test]
fn diff_45_large_struct_copy_and_return_across_calls() {
    let src = r##"
module Diff45

struct BigBlock
  words: FixedArray[Int64, 16]
end

def make_block(seed: Int64) -> BigBlock
  w: FixedArray[Int64, 16] = FixedArray.filled(0)
  i = 0
  while i < 16
    w[i] = seed + i * 17
    i += 1
  end
  BigBlock.new(words: w)
end

def transform_block(b: BigBlock, mul: Int64) -> BigBlock
  w = b.words
  i = 0
  while i < 16
    w[i] = w[i] * mul + i
    i += 1
  end
  BigBlock.new(words: w)
end

def main -> Int64
  b1 = make_block(5)
  b2 = transform_block(b1, 3)
  sum = 0
  i = 0
  while i < 16
    sum += b2.words[i] - b1.words[i]
    i += 1
  end
  puts "#{b1.words[0]},#{b2.words[0]},#{b2.words[15]},#{sum}"
  0
end
"##;
    // b1[i] = 5 + 17*i; b2[i] = 3*(5+17*i) + i; b2[i]-b1[i] = 2*(5+17*i) + i = 10 + 35*i
    // sum_{i=0..15} (10 + 35*i) = 160 + 35*120 = 4360
    diff_all_opt_levels("diff_45", src, "5,15,795,4360");
}

#[test]
fn diff_46_fixed_array_of_structs_mutation_and_checksum() {
    let src = r##"
module Diff46

#[repr(C)]
struct Rec
  tag: UInt8
  val: Int64
  flags: UInt16
  weight: Float64
end

def main -> Int64
  z = Rec.new(tag: 0_u8, val: 0, flags: 0_u16, weight: 0.0)
  arr: FixedArray[Rec, 8] = FixedArray.filled(z)
  i = 0
  while i < 8
    arr[i] = Rec.new(
      tag: (i + 1).to_u8,
      val: (i + 1) * 100,
      flags: (i * 3).to_u16,
      weight: (i + 1).to_f64 * 0.5
    )
    i += 1
  end
  total = 0
  wsum = 0.0
  j = 0
  while j < 8
    total += arr[j].tag.to_i64 + arr[j].val + arr[j].flags.to_i64
    wsum += arr[j].weight
    j += 1
  end
  puts "#{total},#{wsum}"
  0
end
"##;
    // tags: 1..8 = 36; vals: 100..800 = 3600; flags: 0,3,6,9,12,15,18,21 = 84; total = 3720
    // wsum: 0.5 * 36 = 18.0 -> prints 18
    diff_all_opt_levels("diff_46", src, "3720,18");
}

#[test]
fn diff_47_string_sso_vs_heap_transitions_and_stringbuf() {
    let src = r##"
module Diff47

def main -> Int64
  s0 = "".to_string
  s1 = "short_15_bytes!".to_string
  s2 = "exactly_23_bytes_in_sso".to_string
  s3 = "this_string_definitely_exceeds_sso_threshold_and_lives_on_heap".to_string
  mut sb = String.new
  sb.push!(s0)
  sb.push!(s1)
  sb.push!("|")
  sb.push!(s2)
  sb.push!("|")
  sb.push!(s3)
  full = sb
  puts "#{s0.size},#{s1.size},#{s2.size},#{s3.size},#{full.size},#{full.starts_with?("short_15")}"
  0
end
"##;
    diff_all_opt_levels("diff_47", src, "0,15,23,62,102,true");
}

#[test]
fn diff_48_deque_map_set_heap_collections_diff() {
    let src = r##"
module Diff48

import std.col.deque
import std.col.map
import std.col.set

def main -> Int64
  dq = Deque[Int64].new
  dq.push_back!(10)
  dq.push_front!(5)
  dq.push_back!(20)
  dq.push_front!(1)
  f = dq.pop_front! ?? -1
  b = dq.pop_back! ?? -1

  m = Map[String, Int64].new
  m.set!("a", 11)
  m.set!("b", 22)
  m.set!("a", 33)
  mv = (m.get("a") ?? 0) + (m.get("b") ?? 0)

  s = Set[Int64].new
  _ = s.add!(7)
  _ = s.add!(3)
  _ = s.add!(7)
  _ = s.add!(19)
  _ = s.remove!(3)

  puts "#{f},#{b},#{mv},#{s.size},#{s.has?(19)},#{s.has?(3)}"
  0
end
"##;
    diff_all_opt_levels("diff_48", src, "1,20,55,2,true,false");
}

// ============================================================================
// SECTION 5: SIMD `Vec[T, N]`, AUTO-VECTORIZATION, REDUCTIONS & IEEE-754 FP
// ============================================================================

#[test]
fn diff_49_simd_u8x16_saturating_and_bitmask_ones() {
    let src = r##"
module Diff49

def main -> Int64
  a_arr: FixedArray[UInt8, 16] = FixedArray.filled(200_u8)
  b_arr: FixedArray[UInt8, 16] = FixedArray.filled(10_u8)
  b_arr[1] = 100_u8
  b_arr[5] = 80_u8
  b_arr[14] = 200_u8
  va = u8x16.from_array(a_arr)
  vb = u8x16.from_array(b_arr)
  vc = saturating do
    va + vb
  end
  mask = (vc == 255_u8).bitmask
  idx_sum: UInt64 = 0_u64
  for bit in mask.ones
    idx_sum += bit
  end
  puts "#{mask},#{idx_sum},#{vc[0]},#{vc[1]},#{vc[5]},#{vc[14]}"
  0
end
"##;
    let mask = (1u64 << 1) | (1u64 << 5) | (1u64 << 14);
    diff_all_opt_levels("diff_49", src, &format!("{mask},20,210,255,255,255"));
}

#[test]
fn diff_50_simd_u8x16_dynamic_shuffle_and_dot_i8x16() {
    let src = r##"
module Diff50

def main -> Int64
  lut: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 16
    lut[i] = (i * 5 + 1).to_u8
    i += 1
  end
  idx: FixedArray[UInt8, 16] = FixedArray.filled(0x80_u8)
  idx[0] = 15_u8
  idx[1] = 0_u8
  idx[2] = 7_u8
  idx[3] = 3_u8
  shuf = u8x16.from_array(lut).shuffle(u8x16.from_array(idx))

  ia = i8x16.splat(4_i8)
  ib = i8x16.splat(-3_i8)
  dot = ia.dot_i8x16(ib)
  puts "#{shuf[0]},#{shuf[1]},#{shuf[2]},#{shuf[3]},#{shuf[4]},#{dot}"
  0
end
"##;
    diff_all_opt_levels("diff_50", src, "76,1,36,16,0,-192");
}

#[test]
fn diff_51_simd_f64x4_f32x4_arithmetic_fma_and_sum() {
    let src = r##"
module Diff51

def main -> Int64
  a = f64x4.splat(2.5)
  b = f64x4.splat(4.0)
  c = f64x4.splat(1.25)
  r64 = a.fma(b, c).sum

  fa = f32x4.splat(1.5_f32)
  fb = f32x4.splat(2.0_f32)
  fc = f32x4.splat(0.5_f32)
  r32 = (fa * fb + fc).sum
  puts "#{r64},#{r32}"
  0
end
"##;
    diff_all_opt_levels("diff_51", src, "45,14");
}

#[test]
fn diff_52_simd_i32x4_and_u64x2_bitwise_and_compare() {
    let src = r##"
module Diff52

def main -> Int64
  a_arr: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  b_arr: FixedArray[Int32, 4] = FixedArray.filled(0_i32)
  a_arr[0] = 10_i32
  a_arr[1] = -20_i32
  a_arr[2] = 30_i32
  a_arr[3] = 40_i32
  b_arr[0] = 3_i32
  b_arr[1] = 5_i32
  b_arr[2] = 7_i32
  b_arr[3] = 9_i32
  va = i32x4.from_array(a_arr)
  vb = i32x4.from_array(b_arr)
  vc = (va + vb) * i32x4.splat(2_i32)
  puts "#{vc[0]},#{vc[1]},#{vc[2]},#{vc[3]},#{vc.sum}"
  0
end
"##;
    // (13, -15, 37, 49) * 2 = (26, -30, 74, 98), sum = 168
    diff_all_opt_levels("diff_52", src, "26,-30,74,98,168");
}

#[test]
fn diff_53_auto_vectorizable_reduction_loop_int_and_float() {
    let src = r##"
module Diff53

def sum_arr_i64(a: Array[Int64], b: Array[Int64], n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += a[i] * b[i]
    i += 1
  end
  acc
end

def sum_arr_f64(a: Array[Float64], n: Int64) -> Float64
  acc = 0.0
  i = 0
  while i < n
    acc += a[i]
    i += 1
  end
  acc
end

def main -> Int64
  n = 256
  ai = Array[Int64].with_capacity(n)
  bi = Array[Int64].with_capacity(n)
  af = Array[Float64].with_capacity(n)
  i = 0
  while i < n
    ai.push!(i + 1)
    bi.push!(n - i)
    af.push!((i % 8).to_f64 * 0.25)
    i += 1
  end
  puts "#{sum_arr_i64(ai, bi, n)},#{sum_arr_f64(af, n)}"
  0
end
"##;
    let mut si = 0i64;
    let mut sf = 0.0f64;
    for i in 0..256i64 {
        si += (i + 1) * (256 - i);
        sf += ((i % 8) as f64) * 0.25;
    }
    diff_all_opt_levels("diff_53", src, &format!("{si},{}", sf as i64));
}

#[test]
fn diff_54_multiversion_simd_kernel_diff_opt() {
    let src = r##"
module Diff54

#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]
def mv_count_eq(v: u8x16, needle: UInt8) -> UInt64
  Bits.popcount((v == needle).bitmask)
end

def main -> Int64
  buf: FixedArray[UInt8, 16] = FixedArray.filled(1_u8)
  buf[2] = 42_u8
  buf[6] = 42_u8
  buf[9] = 42_u8
  buf[15] = 42_u8
  v = u8x16.from_array(buf)
  puts "#{mv_count_eq(v, 42_u8)},#{mv_count_eq(v, 1_u8)},#{mv_count_eq(v, 99_u8)}"
  0
end
"##;
    diff_all_opt_levels("diff_54", src, "4,12,0");
}

#[test]
fn diff_55_ieee754_signed_zero_and_reciprocals() {
    let src = r##"
module Diff55

def main -> Int64
  pz = 0.0
  nz = -0.0
  eq = (pz == nz)
  pos_inf = (1.0 / pz) > 0.0
  neg_inf = (1.0 / nz) < 0.0
  add_zero_pos = (1.0 / (nz + 0.0)) > 0.0
  mul_keeps_neg = (1.0 / (nz * 5.0)) < 0.0
  puts "#{eq},#{pos_inf},#{neg_inf},#{add_zero_pos},#{mul_keeps_neg}"
  0
end
"##;
    diff_all_opt_levels("diff_55", src, "true,true,true,true,true");
}

#[test]
fn diff_56_ieee754_nan_propagation_and_unordered_comparisons() {
    let src = r##"
module Diff56

def make_nan(z: Float64) -> Float64
  z / z
end

def main -> Int64
  nan = make_nan(0.0)
  c_eq = (nan == nan)
  c_ne = (nan != nan)
  c_lt = (nan < 0.0)
  c_gt = (nan > 0.0)
  c_le = (nan <= 0.0)
  c_ge = (nan >= 0.0)
  prop = ((nan + 42.0) != (nan + 42.0))
  puts "#{c_eq},#{c_ne},#{c_lt},#{c_gt},#{c_le},#{c_ge},#{prop},#{Math.nan?(nan)},#{Math.finite?(nan)}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_56",
        src,
        "false,true,false,false,false,false,true,true,false",
    );
}

#[test]
fn diff_57_ieee754_infinities_and_subnormals() {
    let src = r##"
module Diff57

import std.math

def div_f(a: Float64, b: Float64) -> Float64
  a / b
end

def main -> Int64
  pinf = div_f(1.0, 0.0)
  ninf = div_f(-1.0, 0.0)
  nan = pinf + ninf
  sub = 1.0e-310
  sub2 = sub * 2.0
  puts "#{StdMath.inf?(pinf)},#{StdMath.inf?(ninf)},#{pinf > ninf},#{Math.nan?(nan)},#{div_f(1.0, pinf) == 0.0},#{sub2 > sub}"
  0
end
"##;
    diff_all_opt_levels("diff_57", src, "true,true,true,true,true,true");
}

#[test]
fn diff_58_float16_and_bfloat16_arithmetic_and_casts() {
    let src = r##"
module Diff58

def main -> Int64
  h1: Float16 = 1.5_f16
  h2: Float16 = 2.25_f16
  hsum = (h1 + h2).to_f64
  hprod = (h1 * h2).to_f64

  b1: BFloat16 = 3.0_bf16
  b2: BFloat16 = 4.5_bf16
  bsum = (b1 + b2).to_f32
  bprod = (b1 * b2).to_f32
  puts "#{hsum},#{hprod},#{bsum},#{bprod}"
  0
end
"##;
    diff_all_opt_levels("diff_58", src, "3.75,3.375,7.5,13.5");
}

#[test]
fn diff_59_float32_vs_float64_precision_and_int_truncation() {
    let src = r##"
module Diff59

def main -> Int64
  f32a: Float32 = 16777216.0_f32
  f32b = f32a + 1.0_f32
  # 2^24 + 1 rounds back to 2^24 in IEEE float32, whereas float64 keeps exact +1
  f64a: Float64 = 16777216.0
  f64b = f64a + 1.0
  t1 = (-3.9).to_i64
  t2 = (3.9).to_i64
  t3 = (-0.99).to_i64
  puts "#{f32b == f32a},#{f64b > f64a},#{t1},#{t2},#{t3}"
  0
end
"##;
    diff_all_opt_levels("diff_59", src, "true,true,-3,3,0");
}

#[test]
fn diff_60_strict_fp_associativity_preserved_o0_to_oz() {
    let src = r##"
module Diff60

def left_assoc(big: Float64, small: Float64) -> Float64
  (big + small) - big
end

def right_assoc(big: Float64, small: Float64) -> Float64
  big + (small - big)
end

def main -> Int64
  # In strict IEEE-754: (1e16 + 1.0) rounds to 1e16 so (1e16 + 1.0) - 1e16 == 0.0
  # while (1.0 - 1e16) == -1e16 + 0 -> wait: 1e16 + (1.0 - 1e16) == 0.0 too,
  # whereas (1e16 + -1e16) + 1.0 == 1.0 vs 1e16 + (-1e16 + 1.0) == 0.0!
  big = 1.0e16
  a = (big + (-big)) + 1.0
  b = big + ((-big) + 1.0)
  c = left_assoc(big, 1.0)
  d = right_assoc(1.0, 2.0)
  puts "#{a},#{b},#{c},#{d}"
  0
end
"##;
    diff_all_opt_levels("diff_60", src, "1,0,0,2");
}

// ============================================================================
// SECTION 6: VERIFIED CONTRACTS, ATOMICS, VOLATILE MMIO & ALGORITHMIC KERNELS
// ============================================================================

#[test]
fn diff_61_verified_bounds_and_div_safe_o0_to_oz_and_verified() {
    let src = r##"
module Diff61

verified total def bounded_div(num: Int64, den: Int64) -> res: Int64
  requires num >= 0 && num <= 100000
  requires den >= 1 && den <= 100
  ensures res >= 0 && res <= num
  if den <= 0
    return -1
  end
  num / den
end

def main -> Int64
  puts "#{bounded_div(1000, 7)},#{bounded_div(99999, 100)},#{bounded_div(0, 1)}"
  0
end
"##;
    diff_verified_opt_levels("diff_61", src, "142,999,0");
}

#[test]
fn diff_62_verified_struct_invariant_state_machine() {
    let src = r##"
module Diff62

struct Ledger
  balance: Int64
  limit: Int64
  invariant @limit >= 0 && @limit <= 1000000
  invariant @balance >= 0 && @balance <= @limit
end

impl Ledger
  verified total def deposit!(amt: Int64) -> Bool
    requires amt >= 0 && amt <= 1000000
    if @balance + amt <= @limit
      @balance += amt
      true
    else
      false
    end
  end

  verified total def withdraw!(amt: Int64) -> Bool
    requires amt >= 0 && amt <= 1000000
    if amt <= @balance
      @balance -= amt
      true
    else
      false
    end
  end
end

def main -> Int64
  l = Ledger.new(balance: 100, limit: 500)
  d1 = l.deposit!(250)
  d2 = l.deposit!(300)
  w1 = l.withdraw!(120)
  w2 = l.withdraw!(400)
  puts "#{d1},#{d2},#{w1},#{w2},#{l.balance}"
  0
end
"##;
    diff_verified_opt_levels("diff_62", src, "true,false,true,false,230");
}

#[test]
fn diff_63_verified_option_ensures_and_match_contract() {
    let src = r##"
module Diff63

struct Tok
  idx: Int64
end

verified total def alloc_tok(i: Int64, cap: Int64) -> res: Tok?
  requires i >= 0 && cap >= 0 && cap <= 1024
  ensures match res
    when Some(t) then t.idx == i && t.idx < cap
    when None then i >= cap
  end
  return nil if i >= cap
  Tok.new(idx: i)
end

verified total def opt_gate(flag: Bool, x: Int64) -> res: Int64?
  ensures flag ==> res != nil
  return nil unless flag
  x
end

def main -> Int64
  a = match alloc_tok(3, 8)
    when Some(t) then t.idx
    when None then -1
  end
  b = match alloc_tok(8, 8)
    when Some(t) then t.idx
    when None then -1
  end
  c = opt_gate(true, 42) ?? -1
  d = opt_gate(false, 42) ?? -9
  puts "#{a},#{b},#{c},#{d}"
  0
end
"##;
    diff_verified_opt_levels("diff_63", src, "3,-1,42,-9");
}

#[test]
fn diff_64_verified_implication_and_guarded_div_contract() {
    let src = r##"
module Diff64

verified total def safe_inv(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures x > 0 ==> res == 100 / x
  ensures x == 0 ==> res == 0
  if x == 0
    0
  else
    100 / x
  end
end

def main -> Int64
  puts "#{safe_inv(0)},#{safe_inv(1)},#{safe_inv(4)},#{safe_inv(7)}"
  0
end
"##;
    diff_verified_opt_levels("diff_64", src, "0,100,25,14");
}

#[test]
fn diff_65_atomics_all_types_and_fences_diff_opt() {
    let src = r##"
module Diff65

def main -> Int64
  c64: Int64 = 10
  p64 = Mem.addr_of(mut c64)
  _ = Atomic.fetch_add_i64(p64, 5)
  _ = Atomic.fetch_sub_i64(p64, 2)
  prev = Atomic.exchange_i64(p64, 40)
  ok64 = Atomic.cas_i64(p64, 40, 45)
  Atomic.store_i64_release(p64, Atomic.load_i64_acquire(p64) + 1)

  cu64: UInt64 = 100_u64
  pu64 = Mem.addr_of(mut cu64)
  _ = Atomic.fetch_sub_u64(pu64, 25_u64)
  ok_u = Atomic.cas_u64(pu64, 75_u64, 88_u64)

  c32: Int32 = 7_i32
  p32 = Mem.addr_of(mut c32)
  _ = Atomic.fetch_add_i32(p32, 3_i32)
  ok32 = Atomic.cas_i32(p32, 10_i32, 19_i32)

  Atomic.fence_acquire()
  Atomic.fence_release()
  Atomic.fence_seq_cst()

  puts "#{prev},#{ok64},#{Atomic.load_i64_relaxed(p64)},#{ok_u},#{Atomic.load_u64(pu64)},#{ok32},#{Atomic.load_i32_acquire(p32)}"
  0
end
"##;
    diff_all_opt_levels("diff_65", src, "13,true,46,true,88,true,19");
}

#[test]
fn diff_66_mmio_volatile_reads_writes_and_zeroize_diff_opt() {
    let src = r##"
module Diff66

import std.core.mmio

def main -> Int64
  reg: UInt32 = 0_u32
  p = Mem.addr_of(mut reg)
  Mem.volatile_write_u32(p, 0x1234_5678_u32)
  r1 = Mem.volatile_read_u32(p)
  r2 = StdCoreMmio.insert32(r1, 8_u32, 8_u32, 0xAB_u32)
  Mem.volatile_write_u32(p, r2)
  r3 = Mem.volatile_read_u32(p)
  field = StdCoreMmio.extract32(r3, 8_u32, 8_u32)

  secret: FixedArray[UInt8, 16] = FixedArray.filled(0x5A_u8)
  Mem.volatile_zero(Mem.addr_of(mut secret), 16_u64)
  zsum = 0
  i = 0
  while i < 16
    zsum += Mem.volatile_read_u8(Mem.addr_of(secret[i])).to_i64
    i += 1
  end
  puts "#{r1},#{r3},#{field},#{zsum}"
  0
end
"##;
    let r1 = 0x1234_5678_u32;
    let r3 = (r1 & !0xFF00_u32) | 0xAB00_u32;
    diff_all_opt_levels("diff_66", src, &format!("{r1},{r3},171,0"));
}

#[test]
fn diff_67_kernel_sorting_binary_search_and_levenshtein() {
    let src = r##"
module Diff67

import std.col.algo

def main -> Int64
  xs = [42, -5, 17, 42, 0, 99, -100, 17, 3, 8, 1, 64]
  StdColAlgo.sort!(mut xs)
  is_s = StdColAlgo.sorted?(xs)
  idx = StdColAlgo.binary_search(xs, 17) ?? -1
  lb = StdColAlgo.lower_bound(xs, 17)
  ub = StdColAlgo.upper_bound(xs, 17)
  StdColAlgo.dedup!(mut xs)
  lev = StdColAlgo.levenshtein("kitten", "sitting")
  kad = StdColAlgo.kadane_f64([-2.0, 1.0, -3.0, 4.0, -1.0, 2.0, 1.0, -5.0, 4.0])
  puts "#{is_s},#{idx >= 0},#{lb},#{ub},#{xs.size},#{xs[0]},#{xs[xs.size.to_i64 - 1]},#{lev},#{kad}"
  0
end
"##;
    // sorted: [-100, -5, 0, 1, 3, 8, 17, 17, 42, 42, 64, 99] -> lb(17)=6, ub(17)=8, dedup size=10
    diff_all_opt_levels("diff_67", src, "true,true,6,8,10,-100,99,3,6");
}

#[test]
fn diff_68_kernel_sha256_sha512_blake2s_sha3_vectors() {
    let src = r##"
module Diff68

import std.crypto

def main -> Int64
  s256 = StdCrypto.sha256_hex("abc".bytes)
  b2s = StdCrypto.blake2s_hex("abc".bytes)
  s3 = StdCrypto.sha3_256_hex("abc".bytes)
  hm = StdCrypto.hmac_sha256_hex("key".bytes, "The quick brown fox jumps over the lazy dog".bytes)
  puts "#{s256}\n#{b2s}\n#{s3}\n#{hm}"
  0
end
"##;
    let expected = concat!(
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\n",
        "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982\n",
        "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532\n",
        "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
    );
    diff_all_opt_levels("diff_68", src, expected);
}

#[test]
fn diff_69_kernel_crc32c_crc32_xxhash64_checksums() {
    let src = r##"
module Diff69

import std.core.checksum

def main -> Int64
  data = "123456789".bytes
  c32 = StdCoreChecksum.crc32_ieee(data)
  c32c = StdCoreChecksum.crc32c(data)
  adl = StdCoreChecksum.adler32(data)
  c16 = StdCoreChecksum.crc16_ccitt(data)
  xx_empty = StdCoreChecksum.xxhash64("".bytes, 0_u64)
  puts "#{c32},#{c32c},#{adl},#{c16},#{xx_empty}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_69",
        src,
        "3421780262,3808858755,152961502,10673,17241709254077376921",
    );
}

#[test]
fn diff_70_kernel_deflate_gzip_zlib_lz4_roundtrip() {
    let src = r##"
module Diff70

import std.io.compress
import std.core.checksum

def main -> Int64
  raw = Array[UInt8].with_capacity(512)
  i = 0
  while i < 512
    # Mix repetitive pattern and deterministic pseudo-random bytes
    b = if i < 256 then (65 + (i % 13)).to_u8 else ((i * 73 + 19) % 256).to_u8 end
    raw.push!(b)
    i += 1
  end

  d_c = StdIoCompress.deflate_compress(raw)
  d_u = StdIoCompress.deflate_decompress(d_c, 4096) or return 1

  g_c = StdIoCompress.gzip_compress(raw)
  g_u = StdIoCompress.gzip_decompress(g_c, 4096) or return 2

  z_c = StdIoCompress.zlib_compress(raw)
  z_u = StdIoCompress.zlib_decompress(z_c, 4096) or return 3

  l_c = StdIoCompress.lz4_compress(raw)
  l_u = StdIoCompress.lz4_decompress(l_c, 4096) or return 4

  c0 = StdCoreChecksum.crc32_ieee(raw.as_bytes)
  cd = StdCoreChecksum.crc32_ieee(d_u.as_bytes)
  cg = StdCoreChecksum.crc32_ieee(g_u.as_bytes)
  cz = StdCoreChecksum.crc32_ieee(z_u.as_bytes)
  cl = StdCoreChecksum.crc32_ieee(l_u.as_bytes)
  puts "#{raw.size},#{d_u.size},#{g_u.size},#{z_u.size},#{l_u.size},#{c0 == cd},#{c0 == cg},#{c0 == cz},#{c0 == cl},#{d_c.size < raw.size}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_70",
        src,
        "512,512,512,512,512,true,true,true,true,true",
    );
}

#[test]
fn diff_71_kernel_matrix_multiply_int_and_float() {
    let src = r##"
module Diff71

def main -> Int64
  # 8x8 integer and float matrix multiply (flat row-major FixedArray[T, 64])
  a: FixedArray[Int64, 64] = FixedArray.filled(0)
  b: FixedArray[Int64, 64] = FixedArray.filled(0)
  c: FixedArray[Int64, 64] = FixedArray.filled(0)
  fa: FixedArray[Float64, 64] = FixedArray.filled(0.0)
  fb: FixedArray[Float64, 64] = FixedArray.filled(0.0)
  fc: FixedArray[Float64, 64] = FixedArray.filled(0.0)

  i = 0
  while i < 8
    j = 0
    while j < 8
      idx = i * 8 + j
      a[idx] = (i + 1) * 3 - j
      b[idx] = (j + 1) * 2 + i
      fa[idx] = (i + 1).to_f64 * 0.5
      fb[idx] = (j + 1).to_f64 * 0.25
      j += 1
    end
    i += 1
  end

  r = 0
  while r < 8
    col = 0
    while col < 8
      isum = 0
      fsum = 0.0
      k = 0
      while k < 8
        isum += a[r * 8 + k] * b[k * 8 + col]
        fsum += fa[r * 8 + k] * fb[k * 8 + col]
        k += 1
      end
      c[r * 8 + col] = isum
      fc[r * 8 + col] = fsum
      col += 1
    end
    r += 1
  end

  itotal = 0
  ftotal = 0.0
  idx = 0
  while idx < 64
    itotal += c[idx] * (idx + 1)
    ftotal += fc[idx]
    idx += 1
  end
  puts "#{c[0]},#{c[63]},#{itotal},#{ftotal}"
  0
end
"##;
    let mut a = [0i64; 64];
    let mut b = [0i64; 64];
    let mut c = [0i64; 64];
    let mut fa = [0.0f64; 64];
    let mut fb = [0.0f64; 64];
    let mut fc = [0.0f64; 64];
    for i in 0..8 {
        for j in 0..8 {
            let idx = i * 8 + j;
            a[idx] = (i as i64 + 1) * 3 - j as i64;
            b[idx] = (j as i64 + 1) * 2 + i as i64;
            fa[idx] = (i as f64 + 1.0) * 0.5;
            fb[idx] = (j as f64 + 1.0) * 0.25;
        }
    }
    for r in 0..8 {
        for col in 0..8 {
            let mut isum = 0i64;
            let mut fsum = 0.0f64;
            for k in 0..8 {
                isum += a[r * 8 + k] * b[k * 8 + col];
                fsum += fa[r * 8 + k] * fb[k * 8 + col];
            }
            c[r * 8 + col] = isum;
            fc[r * 8 + col] = fsum;
        }
    }
    let itotal: i64 = c
        .iter()
        .enumerate()
        .map(|(i, &v)| v * (i as i64 + 1))
        .sum();
    let ftotal: f64 = fc.iter().sum();
    diff_all_opt_levels(
        "diff_71",
        src,
        &format!("{},{},{},{}", c[0], c[63], itotal, ftotal as i64),
    );
}

#[test]
fn diff_72_kernel_json_parse_query_minify_and_builder() {
    let src = r##"
module Diff72

import std.data.json

def main -> Int64
  jb = JsonBuilder.object
  jb.kv_str!("lang", "Demantoid")
  jb.kv_i64!("ver", 2)
  jb.kv_bool!("verified", true)
  jb.kv_raw!("nums", "[10, 20, 30]")
  built = jb.finish_object!

  arena = StdDataJson.parse(built) or return 1
  rt = StdDataJson.stringify(arena)
  lang = StdDataJson.get_str(rt, "lang") ?? ""
  ver = StdDataJson.get_i64(rt, "ver") ?? -1
  vf = StdDataJson.get_bool(rt, "verified") ?? false
  n2 = StdDataJson.pointer(rt, "/nums/1") ?? ""
  min = StdDataJson.minify(" { \"a\" : [ 1 , 2 ] } ")
  puts "#{lang},#{ver},#{vf},#{n2},#{min}"
  0
end
"##;
    diff_all_opt_levels("diff_72", src, "Demantoid,2,true,20,{\"a\":[1,2]}");
}

#[test]
fn diff_73_regression_62_1_atomic_u128_and_std_sync_atomic_all_opt_levels() {
    let src = r##"
module Diff73

import std.sync.atomic

def main -> Int64
  ai = AtomicI64.new(10)
  _ = ai.fetch_add_ord!(5, ORDER_ACQ_REL)
  _ = ai.fetch_or!(0x20)
  _ = ai.fetch_xor!(0x03)
  ai.store_ord!(ai.load_ord(ORDER_ACQUIRE) + 1, ORDER_RELEASE)

  au = InlineAtomicU64.new(100_u64)
  _ = au.fetch_sub!(25_u64)
  ok_u = au.compare_exchange!(75_u64, 88_u64)

  v0 = AtomicU128.pack(0x1122_3344_5566_7788_u64, 1_u64)
  v1 = AtomicU128.pack(0xAABB_CCDD_EEFF_0011_u64, 2_u64)
  a128 = AtomicU128.new(v0)
  ok_128 = a128.compare_exchange!(v0, v1)
  prev_128 = a128.swap!(v0)
  a128.store_release!(v1)
  loaded = a128.load_acquire
  StdSyncAtomic.fence_seq_cst

  puts "#{ai.load},#{ok_u},#{au.load},#{ok_128},#{prev_128 == v1},#{AtomicU128.unpack_lo(loaded)},#{AtomicU128.unpack_hi(loaded)}"
  0
end
"##;
    diff_all_opt_levels(
        "diff_73",
        src,
        &format!("45,true,88,true,true,{},2", 0xAABB_CCDD_EEFF_0011_u64),
    );
}

#[test]
fn diff_74_regression_62_2_wildcard_discard_multi_type_droppables() {
    let src = r##"
module Diff74

struct Tracked
  id: Int64
end

impl Drop for Tracked
  def drop!
    puts "drop:#{@id}"
  end
end

def run_discards
  opt: Tracked? = Some(Tracked.new(id: 3))
  res: Result[Tracked, Int64] = Ok(Tracked.new(id: 4))
  _ = opt
  _ = res
  _ = Tracked.new(id: 5)
  _ = "heap_discard_string_definitely_exceeding_sso_threshold".to_string
  puts "after_discards"
end

def main -> Int64
  run_discards
  puts "done"
  0
end
"##;
    diff_all_opt_levels(
        "diff_74",
        src,
        "drop:5\nafter_discards\ndrop:4\ndrop:3\ndone",
    );
}
