//! Comprehensive E2E test suite for Demantoid's 63-module hierarchical standard library (`std/`),
//! Rust runtime (`crates/demantoid-rt`), and `dm` CLI subcommands.
//!
//! Every stdlib/runtime test compiles a fresh Demantoid program to a standalone native binary
//! via `dm build`, executes that binary directly, verifies exact stdout output, and cleans up
//! all temporary files via RAII guards so tests run safely in parallel.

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

fn unique_tag(name: &str) -> String {
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("dm_std_e2e_{}_{}_{}", std::process::id(), seq, name)
}

struct TempDirGuard(PathBuf);

impl TempDirGuard {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(unique_tag(name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Compiles `src` to a native executable using `dm build`, executes it with optional args & env,
/// asserts exit code 0, and returns trimmed stdout.
fn build_and_run_with(
    name: &str,
    src: &str,
    args: &[&str],
    envs: &[(&str, &str)],
) -> String {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new(name);
    let src_path = tmp.path().join(format!("{name}.dm"));
    let bin_ext = if cfg!(windows) { ".exe" } else { "" };
    let bin_path = tmp.path().join(format!("{name}_bin{bin_ext}"));

    fs::write(&src_path, src).expect("write temp .dm source");

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("invoke dm build");

    assert!(
        build.status.success(),
        "dm build failed for `{name}`:\n--- stdout ---\n{}\n--- stderr ---\n{}",
        String::from_utf8_lossy(&build.stdout),
        String::from_utf8_lossy(&build.stderr),
    );
    assert!(
        bin_path.is_file(),
        "expected native binary at {}",
        bin_path.display()
    );

    let mut cmd = Command::new(&bin_path);
    cmd.args(args);
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let run = cmd.output().expect("execute compiled Demantoid binary");
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();

    assert!(
        run.status.success(),
        "native binary `{name}` exited non-zero ({:?}):\n--- stdout ---\n{stdout}\n--- stderr ---\n{stderr}",
        run.status.code(),
    );
    stdout.trim().to_string()
}

fn build_and_run(name: &str, src: &str) -> String {
    build_and_run_with(name, src, &[], &[])
}

// ============================================================================
// Section 1: Root Modules (`std.prelude`, `std.error`, `std.test`)
// ============================================================================

#[test]
fn root_prelude_core_traits_and_primitive_impls() {
    let out = build_and_run(
        "root_prelude_traits",
        r#"module RootPreludeTraits

import std.prelude

struct Point
  x: Int64
  y: Int64
end

impl Equatable for Point
  pub def equals?(other: Self) -> Bool
    @x == other.x && @y == other.y
  end
end

impl Comparable for Point
  pub def compare(other: Self) -> Int64
    if @x != other.x
      @x.compare(other.x)
    else
      @y.compare(other.y)
    end
  end
end

impl Hashable for Point
  pub def hash64 -> UInt64
    (@x.hash64 * 31_u64) ^ @y.hash64
  end
end

impl Printable for Point
  pub def to_s -> String
    "(#{@x},#{@y})"
  end
end

impl Default for Point
  pub def default -> Self
    Point.new(x: 0, y: 0)
  end
end

impl Clone for Point
  pub def clone -> Self
    Point.new(x: @x, y: @y)
  end
end

def main -> Int64
  assert 42.equals?(42)
  assert !42.equals?(41)
  assert 10.compare(20) == -1
  assert 20.compare(20) == 0
  assert 30.compare(20) == 1
  assert 42.to_s == "42"
  assert Int64.default == 0
  assert 99.clone == 99

  assert "alpha".equals?("alpha")
  assert "alpha".compare("beta") == -1
  assert "alpha".hash64 == "alpha".hash64
  assert "hello".to_string.clone == "hello"
  assert String.default == ""
  assert true.to_s == "true" && !Bool.default
  assert "ab".as_bytes.equals?("ab".as_bytes)
  assert "ab".as_bytes.hash64 == "ab".as_bytes.hash64

  p0 = Point.default
  p1 = Point.new(x: 3, y: 4)
  p2 = p1.clone
  assert p0.equals?(Point.new(x: 0, y: 0))
  assert p1.equals?(p2)
  assert p0.compare(p1) == -1
  assert p1.hash64 == p2.hash64
  assert p1.to_s == "(3,4)"

  puts "PRELUDE_TRAITS_OK:#{p1.to_s}"
  0
end
"#,
    );
    assert_eq!(out, "PRELUDE_TRAITS_OK:(3,4)");
}

#[test]
fn root_prelude_verified_predicates() {
    let out = build_and_run(
        "root_prelude_predicates",
        r#"module RootPreludePredicates

import std.prelude

def main -> Int64
  assert prelude.even?(0) && prelude.even?(42) && !prelude.even?(7)
  assert prelude.odd?(7) && prelude.odd?(-3) && !prelude.odd?(8)
  assert prelude.positive?(1) && !prelude.positive?(0) && !prelude.positive?(-1)
  assert prelude.negative?(-5) && !prelude.negative?(0) && !prelude.negative?(5)
  assert prelude.zero?(0) && !prelude.zero?(1)
  assert prelude.nonzero?(-9) && !prelude.nonzero?(0)
  assert prelude.between?(5, 1, 10) && prelude.between?(1, 1, 10) && prelude.between?(10, 1, 10)
  assert !prelude.between?(11, 1, 10)
  assert prelude.in_range?(5, 1, 10) && !prelude.in_range?(10, 1, 10)
  assert prelude.divisible_by?(24, 6) && !prelude.divisible_by?(25, 6)
  puts "PRELUDE_PREDS_OK"
  0
end
"#,
    );
    assert_eq!(out, "PRELUDE_PREDS_OK");
}

#[test]
fn root_error_structured_types() {
    let out = build_and_run(
        "root_error_types",
        r#"module RootErrorTypes

import std.prelude
import std.error

def main -> Int64
  ioe = IoError.new_kind(IoErrorKind::NotFound, "missing file")
  assert ioe.not_found? && !ioe.timed_out?
  assert ioe.message == "missing file"
  assert !ioe.to_s.empty?

  eof = IoError.unexpected_eof("short read")
  assert eof.unexpected_eof?

  pe = ParseError.at_src("line1\nline2\nerr_here", 12, "bad token")
  assert pe.line == 3 && pe.col == 1
  assert pe.message == "bad token"
  assert !pe.to_s.empty?

  ne = NetError.new_kind(NetErrorKind::ConnectionRefused, "refused")
  assert ne.refused? && !ne.dns_failed?
  assert ne.message == "refused"

  ce = CryptoError.auth_failed("bad tag")
  assert ce.auth_failed? && !ce.weak_key?
  assert ce.message == "bad tag"

  te = TlsError.with_code(42, "handshake failed")
  assert te.code == 42 && te.message == "handshake failed"

  de = DbError.of(19, "constraint violation")
  assert de.code == 19 && de.message == "constraint violation"

  puts "ERROR_TYPES_OK:#{pe.line}:#{pe.col}:#{de.code}"
  0
end
"#,
    );
    assert_eq!(out, "ERROR_TYPES_OK:3:1:19");
}

#[test]
fn root_std_test_assertions_and_expectations() {
    let out = build_and_run(
        "root_std_test_asserts",
        r#"module RootStdTestAsserts

import std.prelude
import std.error
import std.test

def main -> Int64
  test.eq!(2 + 2, 4)
  test.ne!(2 + 2, 5)
  test.approx!(0.1 + 0.2, 0.3, 0.000001)
  test.true!(10 > 5, "ten gt five")
  test.false!(5 > 10, "five not gt ten")

  ok_res: Result[Int64, IoError] = Ok(77)
  assert test.ok!(ok_res) == 77
  ok_qual: Result[Int64, IoError] = Result::Ok(88)
  assert test.ok!(ok_qual) == 88
  err_res: Result[Int64, IoError] = Err(IoError.invalid("boom"))
  got_err = test.err!(err_res)
  assert got_err.message == "boom"
  err_qual: Result[Int64, IoError] = Result::Err(IoError.invalid("qual"))
  assert test.err!(err_qual).message == "qual"

  some_opt: Option[Int64] = Some(99)
  assert test.some!(some_opt) == 99
  some_qual: Option[Int64] = Option::Some(101)
  assert test.some!(some_qual) == 101
  none_opt: Option[Int64] = None
  test.none!(none_opt)
  none_qual: Option[Int64] = Option::None
  test.none!(none_qual)

  _ = test.expect(10).to_eq(10).not_to_eq(9).to_be_gt(5).to_be_ge(10).to_be_lt(20).to_be_le(10).to_be_between(1, 10)
  _ = test.expect_bool(true).to_be_true.to_eq(true)
  _ = test.expect_f64(3.14).to_approx(3.14, 0.001).not_to_be_nan.to_be_gt(3.0)
  _ = test.expect_str("demantoid").to_start_with("dem").to_end_with("toid").to_contain("ant").to_have_len(9)
  _ = test.expect_opt(some_opt).to_be_some.to_be_some_eq(99)
  _ = test.expect_opt(some_qual).to_be_some.to_be_some_eq(101)
  _ = test.expect_opt(none_opt).to_be_none
  _ = test.expect_res(ok_res).to_be_ok.to_be_ok_eq(77)
  _ = test.expect_res(ok_qual).to_be_ok.to_be_ok_eq(88)
  _ = test.expect_res(err_res).to_be_err
  _ = test.expect_res(err_qual).to_be_err

  test.expect_to_match(8, test.be_positive)
  test.expect_to_match(8, test.be_even)
  test.expect_to_match(8, test.be_in_range(1, 10))
  test.expect_not_to_match(7, test.be_even)

  bt = BenchTimer.start("noop", 10)
  assert bt.elapsed_ns >= 0
  assert bt.ns_per_op >= 0.0

  puts "STD_TEST_ASSERT_OK"
  0
end
"#,
    );
    assert_eq!(out, "STD_TEST_ASSERT_OK");
}

#[test]
fn root_std_test_spec_suite_describe_hooks() {
    let out = build_and_run(
        "root_std_test_spec_suite",
        r#"module RootStdTestSpecSuite

import std.test

def main -> Int64
  suite = SpecSuite.new
  suite.describe!("Arithmetic") do |mut s|
    s.it!("adds integers") do
      test.eq!(1 + 2, 3)
    end
    s.context!("multiplication") do |mut inner|
      inner.it!("multiplies") do
        test.eq!(6 * 7, 42)
      end
      inner.xit!("skipped example") do
        test.eq!(1, 2)
      end
    end
  end

  assert suite.ok?
  assert suite.passed == 2
  assert suite.failed == 0
  assert suite.pending == 1
  assert suite.total == 3

  puts "SPEC_SUITE_OK:#{suite.passed}:#{suite.failed}:#{suite.pending}"
  0
end
"#,
    );
    assert!(
        out.ends_with("SPEC_SUITE_OK:2:0:1"),
        "expected SPEC_SUITE_OK:2:0:1 at end of output, got:\n{out}"
    );
}

// ============================================================================
// Section 2: `std.core.*` (7 modules)
// ============================================================================

#[test]
fn core_bits_rotations_reverse_and_bit_ops() {
    let out = build_and_run(
        "core_bits_basic",
        r#"module CoreBitsBasic

import std.core.bits

def main -> Int64
  assert bits.popcount(0xF0F0_u64) == 8_u64
  assert bits.clz(1_u64) == 63_u64
  assert bits.ctz(8_u64) == 3_u64
  assert bits.bswap32(0x12345678_u32) == 0x78563412_u32
  assert bits.bswap64(0x0123456789ABCDEF_u64) == 0xEFCDAB8967452301_u64

  assert bits.rotl32(0x12345678_u32, 8_u32) == 0x34567812_u32
  assert bits.rotr32(0x34567812_u32, 8_u32) == 0x12345678_u32
  assert bits.rotl64(0x0123456789ABCDEF_u64, 16_u64) == 0x456789ABCDEF0123_u64
  assert bits.rotr64(0x456789ABCDEF0123_u64, 16_u64) == 0x0123456789ABCDEF_u64

  assert bits.bit_reverse64(1_u64) == 0x8000000000000000_u64
  assert bits.reverse64(0x8000000000000000_u64) == 1_u64
  assert bits.bit_reverse32(0x80000000_u32) == 1_u32

  v = bits.set(0_u64, 5_u64)
  assert bits.get?(v, 5_u64) && !bits.get?(v, 4_u64)
  v2 = bits.toggle(v, 5_u64)
  assert !bits.get?(v2, 5_u64)
  v3 = bits.clear(bits.set(0_u64, 7_u64), 7_u64)
  assert v3 == 0_u64

  assert bits.is_pow2?(64_u64) && !bits.is_pow2?(63_u64)
  assert bits.next_pow2(33_u64) == 64_u64

  puts "BITS_BASIC_OK"
  0
end
"#,
    );
    assert_eq!(out, "BITS_BASIC_OK");
}

#[test]
fn core_bits_pext_pdep_clmul_and_wide_arith() {
    let out = build_and_run(
        "core_bits_wide",
        r#"module CoreBitsWide

import std.core.bits

def main -> Int64
  # PEXT / PDEP round-trip
  mask: UInt64 = 0x0F0F0F0F_u64
  val: UInt64 = 0x12345678_u64
  ext = bits.pext64(val, mask)
  assert ext == 0x2468_u64
  assert bits.pdep64(ext, mask) == (val & mask)

  # Carryless multiplication in GF(2): (x^2 + 1) * (x + 1) = x^3 + x^2 + x + 1 => 0b101 * 0b11 = 0b1111
  cl = bits.clmul64(5_u64, 3_u64)
  assert cl == 15_u128

  # Widening 64x64 -> (hi, lo) or (lo, hi): check exact product
  a: UInt64 = 0x100000000_u64
  b: UInt64 = 0x200000000_u64
  w0, w1 = bits.widening_mul64(a, b)
  # 2^32 * 2^33 = 2^65 => lo=0, hi=2
  assert (w0 == 0_u64 && w1 == 2_u64) || (w0 == 2_u64 && w1 == 0_u64)

  # Carrying add & borrowing sub
  sum1, carry1 = bits.carrying_add64(0xFFFFFFFFFFFFFFFF_u64, 1_u64, false)
  assert sum1 == 0_u64 && carry1
  sum2, carry2 = bits.carrying_add64(10_u64, 20_u64, true)
  assert sum2 == 31_u64 && !carry2

  diff1, borrow1 = bits.borrowing_sub64(0_u64, 1_u64, false)
  assert diff1 == 0xFFFFFFFFFFFFFFFF_u64 && borrow1
  diff2, borrow2 = bits.borrowing_sub64(50_u64, 20_u64, true)
  assert diff2 == 29_u64 && !borrow2

  # u128 / u64 div_rem
  num: UInt128 = (1000000_u128 * 1000000_u128) + 77_u128
  q, r = bits.div_rem_u128_u64(num, 1000000_u64)
  assert q == 1000000_u64 && r == 77_u64

  # Verified alignment & saturating arithmetic
  assert bits.align_down(100_u64, 16_u64) == 96_u64
  assert bits.align_up(100_u64, 16_u64) == 112_u64
  assert bits.saturating_add(0xFFFFFFFFFFFFFFFF_u64, 10_u64) == 0xFFFFFFFFFFFFFFFF_u64
  assert bits.saturating_sub(5_u64, 10_u64) == 0_u64
  assert bits.clamp(50_u64, 10_u64, 40_u64) == 40_u64

  puts "BITS_WIDE_OK:#{q}:#{r}"
  0
end
"#,
    );
    assert_eq!(out, "BITS_WIDE_OK:1000000:77");
}

#[test]
fn core_bits_bitsets_64_and_256() {
    let out = build_and_run(
        "core_bits_bitsets",
        r#"module CoreBitsBitsets

import std.core.bits

def main -> Int64
  a = BitSet64.new
  assert a.empty? && a.count == 0_u64
  a.set!(1_u64)
  a.set!(10_u64)
  a.set!(63_u64)
  assert a.count == 3_u64 && a.has?(10_u64) && !a.has?(2_u64)
  a.toggle!(10_u64)
  assert !a.has?(10_u64) && a.count == 2_u64

  b = BitSet64.new
  b.set!(1_u64)
  b.set!(32_u64)
  u = a.union(b)
  inter = a.intersect(b)
  assert u.count == 3_u64 && inter.count == 1_u64 && inter.has?(1_u64)
  a.clear_all!
  assert a.empty?

  s1 = BitSet256.new
  s1.set!(0_u64)
  s1.set!(65_u64)
  s1.set!(130_u64)
  s1.set!(255_u64)
  assert s1.count == 4_u64 && s1.has?(255_u64)

  s2 = BitSet256.new
  s2.set!(65_u64)
  s2.set!(200_u64)
  assert s1.union(s2).count == 5_u64
  assert s1.intersect(s2).count == 1_u64 && s1.intersect(s2).has?(65_u64)

  puts "BITSETS_OK:#{s1.count}:#{s1.union(s2).count}"
  0
end
"#,
    );
    assert_eq!(out, "BITSETS_OK:4:5");
}

#[test]
fn core_cpu_features_cycles_and_backoff() {
    let out = build_and_run(
        "core_cpu",
        r#"module CoreCpu

import std.core.cpu

def main -> Int64
  mask = cpu.feature_mask
  assert mask == Cpu.feature_mask
  assert cpu.mask_matches?(0_u64)
  # Querying unknown feature returns false cleanly
  assert !cpu.has_feature?("nonexistent_isa_ext_xyz")
  assert !Cpu.has_feature?("nonexistent_isa_ext_xyz")

  c1 = cpu.cycles
  cpu.spin_hint
  cpu.spin_pause(4_u64)
  c2 = Cpu.cycles
  assert c2 >= c1

  assert cpu.backoff_next(0_u64, 64_u64) == 1_u64
  assert cpu.backoff_next(1_u64, 64_u64) == 2_u64
  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64
  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64

  puts "CPU_OK"
  0
end
"#,
    );
    assert_eq!(out, "CPU_OK");
}

#[test]
fn core_endian_pack_unpack_and_byte_reader() {
    let out = build_and_run(
        "core_endian",
        r#"module CoreEndian

import std.core.endian

def main -> Int64
  assert endian.bswap16(0x1234_u16) == 0x3412_u16
  assert endian.bswap32(0x12345678_u32) == 0x78563412_u32
  assert endian.bswap64(0x0102030405060708_u64) == 0x0807060504030201_u64

  be16 = endian.write_be_u16(0x1234_u16)
  assert be16[0] == 0x12_u8 && be16[1] == 0x34_u8
  le16 = endian.write_le_u16(0x1234_u16)
  assert le16[0] == 0x34_u8 && le16[1] == 0x12_u8

  be32 = endian.write_be_u32(0xDEADBEEF_u32)
  le32 = endian.write_le_u32(0xDEADBEEF_u32)
  assert be32[0] == 0xDE_u8 && le32[0] == 0xEF_u8

  be64 = endian.write_be_u64(0x0102030405060708_u64)
  le64 = endian.write_le_u64(0x0102030405060708_u64)
  assert be64[0] == 1_u8 && be64[7] == 8_u8
  assert le64[0] == 8_u8 && le64[7] == 1_u8

  # Assemble a packet and parse via ByteReader
  buf = Array[UInt8].new
  buf.push!(be16[0])
  buf.push!(be16[1])
  buf.push!(le16[0])
  buf.push!(le16[1])
  i = 0
  while i < 4
    buf.push!(be32[i])
    i += 1
  end
  i = 0
  while i < 8
    buf.push!(le64[i])
    i += 1
  end
  # Negative i64 (-42) in BE: 0xFFFFFFFFFFFFFFD6
  neg_be = endian.write_be_u64(0xFFFFFFFFFFFFFFD6_u64)
  i = 0
  while i < 8
    buf.push!(neg_be[i])
    i += 1
  end
  vbuf: FixedArray[UInt8, 10] = FixedArray.filled(0_u8)
  vlen = endian.write_varint!(300_u64, mut vbuf)
  j: Size = 0_u64
  while j < vlen
    buf.push!(vbuf[j.to_int])
    j += 1_u64
  end

  raw = buf.as_bytes
  assert endian.read_be_u16(raw, 0_u64) == 0x1234_u16
  assert endian.read_le_u16(raw, 2_u64) == 0x1234_u16
  assert endian.read_be_u32(raw, 4_u64) == 0xDEADBEEF_u32
  assert endian.read_le_u64(raw, 8_u64) == 0x0102030405060708_u64
  assert endian.read_be_i64(raw, 16_u64) == -42

  rd = ByteReader.from_bytes(raw)
  assert (rd.try_read_be_u16! ?? 0_u16) == 0x1234_u16
  assert (rd.try_read_le_u16! ?? 0_u16) == 0x1234_u16
  assert (rd.try_read_be_u32! ?? 0_u32) == 0xDEADBEEF_u32
  assert (rd.try_read_le_u64! ?? 0_u64) == 0x0102030405060708_u64
  assert (rd.try_read_be_i64! ?? 0) == -42
  assert (rd.try_read_varint! ?? 0_u64) == 300_u64
  assert rd.eof?

  puts "ENDIAN_OK"
  0
end
"#,
    );
    assert_eq!(out, "ENDIAN_OK");
}

#[test]
fn core_checksum_known_vectors() {
    let out = build_and_run(
        "core_checksum",
        r#"module CoreChecksum

import std.core.checksum
import std.crypto

def main -> Int64
  digits = "123456789".as_bytes
  # Standard IEEE CRC32 & Castagnoli CRC32C vectors
  assert checksum.crc32_ieee(digits) == 0xCBF43926_u32
  assert checksum.crc32c(digits) == 0xE3069283_u32
  assert checksum.crc64_ecma(digits) == 0x6C40DF5F0B497347_u64

  # Streaming Crc32
  c = Crc32.new
  c.update!("12345".as_bytes)
  c.update!("6789".as_bytes)
  assert c.finish == 0xCBF43926_u32
  c.reset!
  c.update!(digits)
  assert c.finish == 0xCBF43926_u32

  # Adler-32 ("Wikipedia" == 0x11E60398)
  assert checksum.adler32("Wikipedia".as_bytes) == 0x11E60398_u32

  # CRC16-CCITT, Fletcher16, XOR8
  assert checksum.crc16_ccitt(digits) == 0x29B1_u16
  assert checksum.fletcher16("abcde".as_bytes) != 0_u16
  assert checksum.xor8("AA".as_bytes) == 0_u8

  # xxHash64 & SipHash-2-4 known vectors
  assert checksum.xxhash64("".as_bytes, 0_u64) == 0xEF46DB3751D8E999_u64
  assert checksum.xxhash64(digits, 0_u64) == 0x8CB841DB40E6AE83_u64
  k0: UInt64 = 0x0706050403020100_u64
  k1: UInt64 = 0x0F0E0D0C0B0A0908_u64
  assert checksum.siphash24("".as_bytes, k0, k1) == 0x726FDB47DD0E0E31_u64

  # FNV-1a 32 & 64 official offset basis & "foobar" vectors
  assert crypto.fnv1a_32("".as_bytes) == 0x811C9DC5_u32
  assert crypto.fnv1a_32("foobar".as_bytes) == 0xBF9CF968_u32
  assert crypto.fnv1a_64("".as_bytes) == 0xCBF29CE484222325_u64
  assert crypto.fnv1a_64("foobar".as_bytes) == 0x85944171F73967E8_u64

  puts "CHECKSUM_OK"
  0
end
"#,
    );
    assert_eq!(out, "CHECKSUM_OK");
}

#[test]
fn core_mem_units_ringbuf_pool_arena_and_zeroize() {
    let out = build_and_run(
        "core_mem",
        r#"module CoreMem

import std.core.mem

def main -> Int64
  # Byte-size unit extensions on Int64 and UInt64
  assert 4.kb == 4096
  assert 2.mb == 2097152
  assert 1.gb == 1073741824
  assert 4_u64.kb == 4096_u64
  assert 2_u64.mb == 2097152_u64
  assert 1_u64.gb == 1073741824_u64
  assert mem.aligned?(4096_u64, 4096_u64) && !mem.aligned?(4097_u64, 4096_u64)
  assert mem.align_up(100_u64, 64_u64) == 128_u64

  # RingBuf64 & RingBufI64
  rb = RingBuf64.new
  assert rb.empty?
  assert rb.push!(10_u8) && rb.push!(20_u8) && rb.push!(30_u8)
  assert rb.size == 3_u64 && rb.peek_or_zero == 10_u8
  assert rb.pop_or_zero! == 10_u8 && rb.pop_or_zero! == 20_u8

  rbi = RingBufI64.new
  assert rbi.push!(-7) && rbi.push!(42)
  assert rbi.pop_or_zero! == -7 && rbi.pop_or_zero! == 42

  # FixedPool64
  fp = FixedPool64.new
  s0 = fp.alloc!(111) or return 1
  s1 = fp.alloc!(222) or return 1
  assert fp.used_count == 2_u64 && (fp.get(s0) ?? 0) == 111 && (fp.get(s1) ?? 0) == 222
  assert fp.set!(s0, 333) && (fp.get(s0) ?? 0) == 333
  assert fp.free!(s0) && !fp.is_allocated?(s0) && fp.used_count == 1_u64
  _ = fp.clear_secure!
  assert fp.empty?

  # BumpArena256
  arena = BumpArena256.new
  off1 = arena.alloc_aligned!(16_u64, 8_u64) or return 1
  assert arena.write_byte!(off1, 0xAB_u8)
  assert (arena.read_byte(off1) ?? 0_u8) == 0xAB_u8
  _ = arena.reset_secure!
  assert arena.used == 0_u64

  # FixedArray fill, copy, ct_eq, zero_secure
  a: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  b: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  mem.fill_64!(mut a, 0x5A_u8)
  mem.copy_64!(mut b, a, 64_u64)
  assert mem.ct_eq_64?(a, b)
  _ = mem.zero_secure_64!(mut a)
  assert a[0] == 0_u8 && a[63] == 0_u8 && !mem.ct_eq_64?(a, b)

  ps = PoolStats.from_counts(25_u64, 100_u64, 40_u64, 15_u64)
  assert ps.utilization_pct == 25 && ps.free_pct == 75

  puts "MEM_OK:#{4.kb}:#{ps.utilization_pct}"
  0
end
"#,
    );
    assert_eq!(out, "MEM_OK:4096:25");
}

#[test]
fn core_mmio_bitfields_and_volatile_regs() {
    let out = build_and_run(
        "core_mmio",
        r#"module CoreMmio

import std.core.mmio
import std.os.ffi

trusted(reason: "test volatile MMIO over FFI buffer")
def main -> Int64
  # Bitfield helpers
  assert mmio.mask32(4_u32, 4_u32) == 0xF0_u32
  reg32 = mmio.insert32(0_u32, 4_u32, 4_u32, 0xA_u32)
  assert mmio.extract32(reg32, 4_u32, 4_u32) == 0xA_u32
  assert mmio.test_bit32?(mmio.set_bits32(0_u32, 8_u32), 3_u32)
  assert mmio.clear_bits32(0xFF_u32, 0x0F_u32) == 0xF0_u32

  reg64 = mmio.insert64(0_u64, 40_u64, 8_u64, 0x5C_u64)
  assert mmio.extract64(reg64, 40_u64, 8_u64) == 0x5C_u64

  # Software-shadowed MmioReg32 / MmioReg64
  r32 = MmioReg32.with_mask(0x1000_u64, 0_u32, 0x00FF_u32)
  assert r32.aligned?
  r32.write!(0xFFFF_u32)
  assert r32.read == 0x00FF_u32
  r32.write_field!(4_u32, 4_u32, 0x3_u32)
  assert r32.read_field(4_u32, 4_u32) == 0x3_u32

  r64 = MmioReg64.at(0x2000_u64, 0_u64)
  assert r64.aligned?
  r64.set_bits!(0x10_u64)
  assert r64.test_bit?(4_u64)

  # Real volatile MMIO over heap-allocated backing buffer
  buf = ffi.alloc(16_u64)
  assert !ffi.null?(buf)
  hw32 = HwMmioReg32.from_ptr(buf)
  hw32.write_raw!(0xCAFEBABE_u32)
  mmio.compiler_barrier
  mmio.memory_barrier
  assert hw32.read_raw == 0xCAFEBABE_u32
  hw32.write_field!(0_u32, 8_u32, 0x42_u32)
  assert hw32.read_field(0_u32, 8_u32) == 0x42_u32

  hw64 = HwMmioReg64.from_ptr(ffi.ptr_add(buf, 8_u64))
  hw64.write_raw!(0x1122334455667788_u64)
  assert hw64.read_raw == 0x1122334455667788_u64
  ffi.free(buf)

  puts "MMIO_OK"
  0
end
"#,
    );
    assert_eq!(out, "MMIO_OK");
}

#[test]
fn core_simd_vectors_bitmask_shuffle_and_find_byte() {
    let out = build_and_run(
        "core_simd",
        r#"module CoreSimd

import std.core.simd
import std.math

def main -> Int64
  a = Vec4f64.from4(1.0, 2.0, 3.0, 4.0)
  b = Vec4f64.from4(4.0, 3.0, 2.0, 1.0)
  assert math.approx_eq?(a.add(b).hsum, 20.0, 0.000001)
  assert math.approx_eq?(a.dot(b), 20.0, 0.000001)
  assert math.approx_eq?(a.fma(Vec4f64.splat(2.0), b).get(0_u64), 6.0, 0.000001)

  fa = Vec4f32.from4(1.0.to_f32, 2.0.to_f32, 3.0.to_f32, 4.0.to_f32)
  fb = Vec4f32.splat(3.0.to_f32)
  assert math.approx_eq?(fa.dot(fb).to_f64, 30.0, 0.001)

  vi = Vec4i32.from4(10_i32, -5_i32, 20_i32, -15_i32)
  assert vi.hsum == 10_i32
  assert vi.mul(Vec4i32.splat(2_i32)).get(2_u64) == 40_i32

  u1 = Vec16u8.from_bytes("0123456789ABCDEF".as_bytes, 0_u64)
  assert u1.eq_mask(u1) == 0xFFFF_u16
  assert Vec16u8.splat(250_u8).saturating_add(Vec16u8.splat(50_u8)).get(0_u64) == 255_u8
  assert Vec16u8.splat(5_u8).saturating_sub(Vec16u8.splat(50_u8)).get(0_u64) == 0_u8

  # Vec16u8.shuffle via dispatch cpu (PSHUFB/TBL) + native u8x16.shuffle + eq_byte_mask16
  idx = Vec16u8.zero
  idx.set!(0_u64, 3_u8)
  idx.set!(1_u64, 2_u8)
  idx.set!(2_u64, 1_u8)
  idx.set!(3_u64, 0_u8)
  shuf = u1.shuffle(idx)
  assert shuf.get(0_u64) == 51_u8 && shuf.get(1_u64) == 50_u8 && shuf.get(2_u64) == 49_u8 && shuf.get(3_u64) == 48_u8

  raw_u = u8x16.from_array(u1.lanes)
  shuf_arr = raw_u.shuffle(u8x16.splat(3_u8)).to_array
  assert shuf_arr[0] == 51_u8 && shuf_arr[15] == 51_u8
  assert simd.eq_byte_mask16(raw_u, 48_u8) == 1_u64
  assert Vec16u8.splat(10_u8).sad(Vec16u8.splat(7_u8)) == 48_u64

  # SIMD byte search across > 16 bytes
  hay = "0123456789abcdef_TARGET_xyz".as_bytes
  pos = simd.find_byte(hay, 84_u8) # 'T'
  assert pos == 17
  assert simd.find_byte(hay, 33_u8) == -1

  # dot_i8x16
  va = i8x16.splat(2_i8)
  vb = i8x16.splat(3_i8)
  assert simd.dot_i8x16(va, vb) == 96_i32

  puts "SIMD_OK:#{pos}:#{simd.dot_i8x16(va, vb)}"
  0
end
"#,
    );
    assert_eq!(out, "SIMD_OK:17:96");
}

// ============================================================================
// Section 3: `std.col.*` (7 modules)
// ============================================================================

#[test]
fn col_iter_enumerable_methods() {
    let out = build_and_run(
        "col_iter_enum",
        r#"module ColIterEnum

import std.prelude
import std.col.iter

def main -> Int64
  ri = iter.range_iter(1, 11)
  arr = ri.to_a
  assert arr.size == 10_u64 && arr[0] == 1 && arr[9] == 10

  ai = iter.array_iter(arr)
  assert (ai.first ?? 0) == 1
  ai.reset!
  assert ai.count == 10
  ai.reset!
  assert ai.count_if { |x| x % 2 == 0 } == 5
  ai.reset!
  assert ai.any? { |x| x == 7 }
  ai.reset!
  assert ai.all? { |x| x > 0 }
  ai.reset!
  assert ai.none? { |x| x < 0 }
  ai.reset!
  assert (ai.find { |x| x * x > 40 } ?? 0) == 7

  ai.reset!
  evens = ai.select { |x| x % 2 == 0 }
  assert evens.size == 5_u64 && evens[0] == 2 && evens[4] == 10

  ai.reset!
  odds = ai.reject { |x| x % 2 == 0 }
  assert odds.size == 5_u64 && odds[0] == 1 && odds[4] == 9

  ai.reset!
  doubled = ai.map { |x| x * 2 }
  assert doubled.size == 10_u64 && doubled[0] == 2 && doubled[9] == 20

  ai.reset!
  total = ai.reduce(0) { |acc, x| acc + x }
  assert total == 55
  ai.reset!
  total2 = ai.inject(100) { |acc, x| acc + x }
  assert total2 == 155

  ai.reset!
  first3 = ai.take(3)
  assert first3.size == 3_u64 && first3[2] == 3
  ai.reset!
  after7 = ai.drop(7)
  assert after7.size == 3_u64 && after7[0] == 8

  ai.reset!
  min_v = ai.min_by { |x| (x - 6) * (x - 6) } or return 1
  ai.reset!
  max_v = ai.max_by { |x| x } or return 1
  assert min_v == 6 && max_v == 10

  ai.reset!
  idx_sum = 0
  ai.each_with_index do |v, idx|
    idx_sum += v * idx
  end
  assert idx_sum == 330

  puts "ITER_ENUM_OK:#{total}:#{idx_sum}"
  0
end
"#,
    );
    assert_eq!(out, "ITER_ENUM_OK:55:330");
}

#[test]
fn col_iter_lazy_adapters_take_drop_step_zip_enumerate() {
    let out = build_and_run(
        "col_iter_lazy",
        r#"module ColIterLazy

import std.prelude
import std.col.iter

def main -> Int64
  # Range 0..20 -> drop(2) -> step_by(3) -> take(4) => [2, 5, 8, 11]
  r = iter.range_iter(0, 20)
  d = iter.drop_iter(r, 2)
  sb = iter.step_by_iter(d, 3)
  tk = iter.take_iter(sb, 4)
  vals = tk.to_a
  assert vals.size == 4_u64
  assert vals[0] == 2 && vals[1] == 5 && vals[2] == 8 && vals[3] == 11

  # ZipIter combining two RangeIters
  z = iter.zip_iter(iter.range_iter(1, 5), iter.range_iter(10, 14))
  z_sum = 0
  while true
    nxt_v = z.next! or break
    a, b = nxt_v
    z_sum += a * b
  end
  # 1*10 + 2*11 + 3*12 + 4*13 = 10 + 22 + 36 + 52 = 120
  assert z_sum == 120

  # EnumerateIter
  en = iter.enumerate_iter(iter.range_iter(100, 104))
  e_sum = 0
  while true
    nxt_v = en.next! or break
    idx, val = nxt_v
    e_sum += idx + val
  end
  # (0+100) + (1+101) + (2+102) + (3+103) = 412
  assert e_sum == 412

  puts "ITER_LAZY_OK:#{z_sum}:#{e_sum}"
  0
end
"#,
    );
    assert_eq!(out, "ITER_LAZY_OK:120:412");
}

#[test]
fn col_map_crud_iteration_tally_and_group_by() {
    let out = build_and_run(
        "col_map",
        r#"module ColMap

import std.prelude
import std.col.map

def main -> Int64
  m = Map[String, Int64].new
  assert m.empty?
  m.set!("alpha".to_string, 10)
  m.set!("beta".to_string, 20)
  m.set!("gamma".to_string, 30)
  assert m.size == 3 && m.has?("beta".to_string)
  assert (m.get("beta".to_string) ?? 0) == 20
  assert m.get_or("missing".to_string, -1) == -1

  # Update existing key
  m.set!("beta".to_string, 25)
  assert (m.get("beta".to_string) ?? 0) == 25 && m.size == 3

  # Iterate via .iter and sum values
  it = m.iter
  val_sum = 0
  while true
    nxt_v = it.next! or break
    _k, v = nxt_v
    val_sum += v
  end
  assert val_sum == 65

  # Delete
  removed = m.delete!("alpha".to_string)
  assert (removed ?? 0) == 10 && !m.has?("alpha".to_string) && m.size == 2

  # tally
  words = ["a".to_string, "b".to_string, "a".to_string, "c".to_string, "a".to_string, "b".to_string]
  counts = map.tally(words)
  assert (counts.get("a".to_string) ?? 0) == 3
  assert (counts.get("b".to_string) ?? 0) == 2
  assert (counts.get("c".to_string) ?? 0) == 1

  # group_by parity
  nums = [1, 2, 3, 4, 5, 6]
  grouped = map.group_by(nums) { |n| n % 2 }
  g0 = grouped.get(0) or return 1
  g1 = grouped.get(1) or return 1
  assert g0.size == 3_u64
  assert g1.size == 3_u64

  m.clear!
  assert m.empty?

  puts "MAP_OK:#{val_sum}:#{counts.get("a".to_string) ?? 0}"
  0
end
"#,
    );
    assert_eq!(out, "MAP_OK:65:3");
}

#[test]
fn col_set_algebra_and_iteration() {
    let out = build_and_run(
        "col_set",
        r#"module ColSet

import std.prelude
import std.col.set

def main -> Int64
  a = Set[Int64].new
  assert a.add!(1) && a.add!(2) && a.add!(3) && !a.add!(2)
  assert a.size == 3 && a.has?(2)

  b = Set[Int64].new
  _ = b.add!(3)
  _ = b.add!(4)
  _ = b.add!(5)

  u = a.union(b)
  inter = a.intersection(b)
  diff = a.difference(b)

  assert u.size == 5
  assert inter.size == 1 && inter.has?(3)
  assert diff.size == 2 && diff.has?(1) && diff.has?(2) && !diff.has?(3)
  assert inter.subset?(a) && inter.subset?(b) && !a.subset?(b)
  assert diff.disjoint?(b) && !a.disjoint?(b)

  # Enumerable reduce over Set
  sum = u.reduce(0) { |acc, x| acc + x }
  assert sum == 15

  assert a.remove!(2) && !a.has?(2) && a.size == 2
  a.clear!
  assert a.empty?

  puts "SET_OK:#{u.size}:#{sum}"
  0
end
"#,
    );
    assert_eq!(out, "SET_OK:5:15");
}

#[test]
fn col_deque_and_binary_heap() {
    let out = build_and_run(
        "col_deque_heap",
        r#"module ColDequeHeap

import std.prelude
import std.col.deque

def main -> Int64
  d = Deque[Int64].new
  assert d.empty?
  d.push_back!(20)
  d.push_back!(30)
  d.push_front!(10)
  d.push_front!(5)
  assert d.size == 4
  assert (d.front ?? 0) == 5 && (d.back ?? 0) == 30
  assert (d.get(1) ?? 0) == 10 && (d.get(2) ?? 0) == 20

  dsum = d.reduce(0) { |acc, x| acc + x }
  assert dsum == 65
  assert (d.pop_front! ?? 0) == 5
  assert (d.pop_back! ?? 0) == 30
  assert d.size == 2

  # BinaryHeap pops in monotonic order
  h = BinaryHeap[Int64].new
  h.push!(42)
  h.push!(7)
  h.push!(99)
  h.push!(15)
  h.push!(3)
  assert h.size == 5
  first = h.pop! or return 1
  second = h.pop! or return 1
  third = h.pop! or return 1
  fourth = h.pop! or return 1
  fifth = h.pop! or return 1
  assert h.empty?
  # Support either max-heap or min-heap ordering while verifying strict monotonicity & exact multiset
  is_desc = first == 99 && second == 42 && third == 15 && fourth == 7 && fifth == 3
  is_asc = first == 3 && second == 7 && third == 15 && fourth == 42 && fifth == 99
  assert is_desc || is_asc

  puts "DEQUE_HEAP_OK:#{dsum}:#{first}:#{fifth}"
  0
end
"#,
    );
    assert!(out == "DEQUE_HEAP_OK:65:99:3" || out == "DEQUE_HEAP_OK:65:3:99", "got {out}");
}

#[test]
fn col_lru_cache_bitvec_and_union_find() {
    let out = build_and_run(
        "col_lru_bv_uf",
        r#"module ColLruBvUf

import std.prelude
import std.col.deque

def main -> Int64
  # LruCache with capacity 2
  lru = LruCache[String, Int64].with_capacity(2)
  lru.put!("a".to_string, 1)
  lru.put!("b".to_string, 2)
  assert lru.size == 2
  # Access "a" so "b" becomes LRU
  assert (lru.get!("a".to_string) ?? 0) == 1
  lru.put!("c".to_string, 3)
  assert lru.size == 2
  assert lru.has?("a".to_string) && lru.has?("c".to_string) && !lru.has?("b".to_string)

  # BitVec
  bv1 = BitVec.with_bits(128)
  bv1.set!(0)
  bv1.set!(64)
  bv1.set!(127)
  assert bv1.count == 3 && bv1.has?(64)
  bv1.toggle!(64)
  assert !bv1.has?(64) && bv1.count == 2

  bv2 = BitVec.with_bits(128)
  bv2.set!(127)
  bv2.set!(10)
  assert bv1.union(bv2).count == 3
  assert bv1.intersect(bv2).count == 1
  assert bv1.difference(bv2).count == 1

  # UnionFind
  uf = UnionFind.new(6)
  assert uf.components == 6
  assert uf.union!(0, 1)
  assert uf.union!(1, 2)
  assert !uf.union!(0, 2)
  assert uf.union!(3, 4)
  assert uf.connected!(0, 2) && !uf.connected!(0, 3)
  assert uf.component_size!(0) == 3
  assert uf.components == 3

  puts "LRU_BV_UF_OK:#{lru.size}:#{bv1.union(bv2).count}:#{uf.components}"
  0
end
"#,
    );
    assert_eq!(out, "LRU_BV_UF_OK:2:3:3");
}

#[test]
fn col_array_chunks_windows_flatten_and_helpers() {
    let out = build_and_run(
        "col_array",
        r#"module ColArray

import std.prelude
import std.col.array

def main -> Int64
  nums = [1, 2, 3, 4, 5]
  assert (array.first(nums) ?? 0) == 1
  assert (array.last(nums) ?? 0) == 5
  assert (array.min(nums) ?? 0) == 1
  assert (array.max(nums) ?? 0) == 5
  assert array.contains?(nums, 3) && !array.contains?(nums, 9)
  assert (array.index_of(nums, 4) ?? -1) == 3
  assert array.sum_i64(nums) == 15
  assert array.product_i64(nums) == 120

  ch = array.chunks(nums, 2)
  assert ch.size == 3_u64 && ch[0].size == 2_u64 && ch[2].size == 1_u64 && ch[2][0] == 5

  win = array.windows(nums, 3)
  assert win.size == 3_u64 && win[0][0] == 1 && win[2][2] == 5

  flat = array.flatten(ch)
  assert flat.size == 5_u64 && array.sum_i64(flat) == 15

  u = array.uniq([3, 1, 2, 1, 3, 4])
  assert u.size == 4_u64

  sl = array.slice(nums, 1, 4)
  assert sl.size == 3_u64 && sl[0] == 2 && sl[2] == 4

  cat = array.concat([1, 2], [3, 4])
  assert cat.size == 4_u64
  assert array.join(cat, "-") == "1-2-3-4"

  filled = array.fill(7, 4)
  assert filled.size == 4_u64 && array.sum_i64(filled) == 28

  ls = array.linspace(0.0, 1.0, 5)
  assert ls.size == 5_u64 && ls[2] > 0.49 && ls[2] < 0.51

  puts "ARRAY_OK:#{array.join(cat, "-")}"
  0
end
"#,
    );
    assert_eq!(out, "ARRAY_OK:1-2-3-4");
}

#[test]
fn col_algo_sort_bsearch_kadane_and_levenshtein() {
    let out = build_and_run(
        "col_algo",
        r#"module ColAlgo

import std.prelude
import std.col.algo

def main -> Int64
  arr = [9, 2, 7, 1, 5, 2, 8, 3, 2]
  assert !algo.sorted?(arr)
  algo.sort!(mut arr)
  assert algo.sorted?(arr)
  assert arr[0] == 1 && arr[8] == 9

  assert (algo.binary_search(arr, 7) ?? -1) == 6
  assert algo.binary_search(arr, 4).none?
  assert algo.lower_bound(arr, 2) == 1
  assert algo.upper_bound(arr, 2) == 4

  algo.dedup!(mut arr)
  assert arr.size == 7_u64

  algo.reverse!(mut arr)
  assert arr[0] == 9 && arr[6] == 1

  # Kadane max subarray sum: [-2, 1, -3, 4, -1, 2, 1, -5, 4] -> 6
  k = algo.kadane_f64([-2.0, 1.0, -3.0, 4.0, -1.0, 2.0, 1.0, -5.0, 4.0])
  assert k > 5.999 && k < 6.001

  # Levenshtein distance: "kitten" -> "sitting" == 3
  dist = algo.levenshtein("kitten", "sitting")
  assert dist == 3

  puts "ALGO_OK:#{dist}:#{arr.size}"
  0
end
"#,
    );
    assert_eq!(out, "ALGO_OK:3:7");
}

#[test]
fn col_range_int_range_ops_and_enumerable() {
    let out = build_and_run(
        "col_range",
        r#"module ColRange

import std.prelude
import std.col.range

def main -> Int64
  inc = IntRange.inclusive(1, 10)
  assert inc.size == 10 && !inc.empty? && inc.inclusive?
  assert inc.contains?(1) && inc.contains?(10) && !inc.contains?(11)
  assert inc.clamp(-5) == 1 && inc.clamp(99) == 10 && inc.clamp(5) == 5
  assert inc.sum == 55

  exc = IntRange.exclusive(5, 15)
  assert exc.size == 10 && exc.contains?(5) && !exc.contains?(15)
  assert inc.overlap?(exc)

  ov = range.intersect(inc, exc) or return 1
  assert ov.size == 6 && ov.contains?(5) && ov.contains?(10)

  stepped = inc.step_array(3)
  assert stepped.size == 4_u64 && stepped[0] == 1 && stepped[3] == 10

  rev = IntRange.inclusive(1, 4).reverse_array
  assert rev[0] == 4 && rev[3] == 1

  # Enumerable over IntRange
  even_sum = inc.select { |x| x % 2 == 0 }.size
  assert even_sum == 5_u64

  puts "RANGE_OK:#{inc.sum}:#{ov.size}"
  0
end
"#,
    );
    assert_eq!(out, "RANGE_OK:55:6");
}

// ============================================================================
// Section 4: `std.text.*` (5 modules)
// ============================================================================

#[test]
fn text_string_split_replace_trim_and_case_transforms() {
    let out = build_and_run(
        "text_string",
        r#"module TextString

import std.text.string

def main -> Int64
  assert string.ascii_digit?(53_u8) && string.ascii_alpha?(97_u8)
  assert string.ascii_to_upper(97_u8) == 65_u8
  assert string.ascii_to_lower(90_u8) == 122_u8

  parts = string.split("a::b::c", "::")
  assert parts.size == 3_u64 && parts[0] == "a" && parts[2] == "c"

  w = string.words("  one   two\tthree  ")
  assert w.size == 3_u64 && w[1] == "two"

  ls = string.lines("first\nsecond\r\nthird")
  assert ls.size == 3_u64 && ls[1] == "second"

  assert string.chomp("hello\r\n") == "hello"
  assert string.lstrip("   hi") == "hi"
  assert string.rstrip("hi   ") == "hi"
  assert string.replace("foo bar foo", "foo", "baz") == "baz bar baz"
  assert string.replace_first("foo bar foo", "foo", "baz") == "baz bar foo"

  assert (string.index_of("abcdef", "cd") ?? -1) == 2
  assert (string.rindex_of("ababa", "ba") ?? -1) == 3
  assert string.count_substr("banana", "an") == 2
  assert string.repeat("ab", 3) == "ababab"
  assert string.reverse("demantoid") == "diotnamed"

  assert string.ljust("hi", 5, ".") == "hi..."
  assert string.rjust("hi", 5, ".") == "...hi"
  assert string.center("hi", 6, "-") == "--hi--"
  assert string.truncate("hello world", 8, "...") == "hello..."

  assert string.snake_case("HelloWorldFoo") == "hello_world_foo"
  assert string.kebab_case("HelloWorldFoo") == "hello-world-foo"
  assert string.camel_case("hello_world_foo") == "helloWorldFoo"
  assert string.pascal_case("hello_world_foo") == "HelloWorldFoo"
  assert string.title_case("hello world") == "Hello World"

  puts "STRING_OK:#{string.snake_case("HelloWorldFoo")}"
  0
end
"#,
    );
    assert_eq!(out, "STRING_OK:hello_world_foo");
}

#[test]
fn text_unicode_utf8_decode_encode_and_width() {
    let out = build_and_run(
        "text_unicode_utf8",
        r#"module TextUnicodeUtf8

import std.text.unicode

def main -> Int64
  assert unicode.utf8_lead_len(0x41_u8) == 1
  assert unicode.utf8_lead_len(0xC3_u8) == 2
  assert unicode.utf8_lead_len(0xE2_u8) == 3
  assert unicode.utf8_lead_len(0xF0_u8) == 4
  assert unicode.encoded_len(0x1F600) == 4

  s = "Hi 日本語!"
  assert unicode.valid?(s)
  assert unicode.char_count(s) == 7
  assert unicode.display_width(s) == 10

  cps = unicode.codepoints(s)
  assert cps.size == 7_u64 && cps[0] == 72 && cps[3] == 0x65E5
  rebuilt = unicode.from_codepoints(cps)
  assert rebuilt == s

  dec_pair = unicode.decode_at(s, 3) or return 1
  cp, step = dec_pair
  assert cp == 0x65E5 && step == 3

  enc = unicode.encode_char(0x03B1) or return 1 # Greek alpha
  assert enc == "α"
  assert unicode.encode_char(0xD800).err? # surrogate rejected

  assert unicode.reverse("αβγ") == "γβα"
  assert unicode.truncate("αβγδε", 3) == "αβγ"

  puts "UNICODE_UTF8_OK:#{unicode.char_count(s)}:#{unicode.display_width(s)}"
  0
end
"#,
    );
    assert_eq!(out, "UNICODE_UTF8_OK:7:10");
}

#[test]
fn text_unicode_case_folding_normalization_and_graphemes() {
    let out = build_and_run(
        "text_unicode_norm",
        r#"module TextUnicodeNorm

import std.text.unicode

def main -> Int64
  # Latin, Greek, Cyrillic case conversion & case folding
  assert unicode.to_lower("CAFÉ Ω Δ") == "café ω δ"
  assert unicode.to_upper("café ω δ") == "CAFÉ Ω Δ"
  assert unicode.case_fold_eq?("Straße", "STRASSE") || unicode.case_fold_eq?("Café", "CAFÉ")
  assert unicode.case_fold_eq?("Ωmega", "ωMEGA")

  # NFC / NFD round-trip on "café" (precomposed U+00E9 vs decomposed 'e' + U+0301)
  precomposed = "café"
  nfd = unicode.normalize_nfd(precomposed)
  nfc = unicode.normalize_nfc(nfd.as_str)
  assert nfc == precomposed
  assert unicode.char_count(nfd.as_str) == 5
  assert unicode.char_count(nfc.as_str) == 4

  # Grapheme clusters keep base + combining mark together
  assert unicode.grapheme_count(nfd.as_str) == 4
  gs = unicode.graphemes(nfd.as_str)
  assert gs.size == 4_u64

  puts "UNICODE_NORM_OK:#{unicode.char_count(nfd.as_str)}:#{unicode.grapheme_count(nfd.as_str)}"
  0
end
"#,
    );
    assert_eq!(out, "UNICODE_NORM_OK:5:4");
}

#[test]
fn text_fmt_radix_grouped_human_padding_and_table() {
    let out = build_and_run(
        "text_fmt",
        r#"module TextFmt

import std.prelude
import std.text.fmt

def main -> Int64
  assert fmt.int_radix(255, 16) == "ff"
  assert fmt.hex_u64(0xCAFE_u64, true) == "CAFE"
  assert fmt.bin_u64(10_u64) == "1010"
  assert fmt.oct_u64(64_u64) == "100"
  assert fmt.float_fixed(3.14159, 2) == "3.14"
  assert fmt.int_grouped(1234567, ",") == "1,234,567"
  assert !fmt.bytes_human(2048_u64).empty?
  assert !fmt.sci_f64(1234.5, 2).empty?

  assert fmt.pad_left("42", 5, "0") == "00042"
  assert fmt.pad_right("hi", 5, ".") == "hi..."
  assert fmt.pad_center("x", 5, "-") == "--x--"
  assert fmt.join_printable([1, 2, 3], ", ") == "1, 2, 3"

  mut sb = String.new
  fmt.write_kv!(mut sb, "env", "prod")
  assert sb == "env=prod"

  tbl = fmt.table(
    ["Name".to_string, "Val".to_string],
    [["a".to_string, "1".to_string], ["bb".to_string, "22".to_string]],
  )
  assert tbl.as_str.contains?("Name") && tbl.as_str.contains?("22")

  puts "FMT_OK:#{fmt.int_grouped(1234567, ",")}"
  0
end
"#,
    );
    assert_eq!(out, "FMT_OK:1,234,567");
}

#[test]
fn text_regex_literals_classes_quantifiers_and_anchors() {
    let out = build_and_run(
        "text_regex_match",
        r#"module TextRegexMatch

import std.text.regex

def main -> Int64
  # Anchors & character classes & quantifiers
  re_id = Regex.compile("^[a-z_][a-z0-9_]*$") or return 1
  assert re_id.is_match?("hello_42")
  assert !re_id.is_match?("42_bad")

  # Alternation & grouping & optional quantifier
  re_alt = Regex.compile("(cat|dog)s?") or return 1
  assert re_alt.is_match?("cat")
  assert re_alt.is_match?("dogs")
  assert !re_alt.is_match?("bird")

  # find & find_all
  re_num = Regex.compile("[0-9]+") or return 1
  m0 = re_num.find("id=104, port=8080") or return 1
  assert m0.as_str == "104" && m0.start == 3 && m0.finish == 6 && m0.len == 3

  all = re_num.find_all("a12 b345 c6")
  assert all.size == 3_u64
  assert all[0].as_str == "12" && all[1].as_str == "345" && all[2].as_str == "6"

  # Negated class + plus
  re_nonspace = Regex.compile("[^ ]+") or return 1
  toks = re_nonspace.find_all("one two three")
  assert toks.size == 3_u64 && toks[1].as_str == "two"

  puts "REGEX_MATCH_OK:#{all.size}:#{m0.as_str}"
  0
end
"#,
    );
    assert_eq!(out, "REGEX_MATCH_OK:3:104");
}

#[test]
fn text_regex_replace_split_and_invalid_pattern_error() {
    let out = build_and_run(
        "text_regex_ops",
        r#"module TextRegexOps

import std.text.regex

def main -> Int64
  re = Regex.compile("[0-9]+") or return 1
  assert re.replace("x=10, y=20", "NUM") == "x=NUM, y=20"
  assert re.replace_all("x=10, y=20", "NUM") == "x=NUM, y=NUM"

  re_sep = Regex.compile("[,; ]+") or return 1
  parts = re_sep.split("a, b;  c")
  assert parts.size == 3_u64 && parts[0] == "a" && parts[1] == "b" && parts[2] == "c"

  # Top-level helpers
  assert regex.is_match?("^foo.*bar$", "foo123bar")
  assert regex.replace_all("a+", "baaaac", "X") == "bXc"

  # Invalid patterns return ParseError
  bad1 = Regex.compile("[unclosed")
  bad2 = Regex.compile("(unclosed")
  assert bad1.err? && bad2.err?

  puts "REGEX_OPS_OK:#{parts.size}"
  0
end
"#,
    );
    assert_eq!(out, "REGEX_OPS_OK:3");
}

#[test]
fn text_glob_wildcards_ranges_doublestar_and_filter() {
    let out = build_and_run(
        "text_glob",
        r#"module TextGlob

import std.text.glob

def main -> Int64
  assert glob.match?("*.dm", "main.dm")
  assert !glob.match?("*.dm", "main.rs")
  assert glob.match?("file_?.txt", "file_1.txt")
  assert !glob.match?("file_?.txt", "file_10.txt")
  assert glob.match?("[a-z][0-9].log", "a7.log")
  assert !glob.match?("[a-z][0-9].log", "A7.log")
  assert glob.match?("[!0-9]*.dm", "abc.dm")
  assert !glob.match?("[!0-9]*.dm", "9abc.dm")
  assert glob.match?("src/**/*.dm", "src/a/b/mod.dm")

  items = ["src/a.dm".to_string, "src/b.rs".to_string, "src/sub/c.dm".to_string]
  matched = glob.filter("src/**/*.dm", items)
  assert matched.size == 2_u64 && matched[0] == "src/a.dm" && matched[1] == "src/sub/c.dm"

  puts "GLOB_OK:#{matched.size}"
  0
end
"#,
    );
    assert_eq!(out, "GLOB_OK:2");
}

// ============================================================================
// Section 5: `std.io.*` (5 modules)
// ============================================================================

#[test]
fn io_cursor_reader_writer_seeker_and_copy() {
    let out = build_and_run(
        "io_cursor",
        r#"module IoCursor

import std.io

def main -> Int64
  cur = Cursor.new
  assert io.write_all!(mut cur, "Hello, Demantoid!".as_bytes).ok?
  assert cur.len == 17 && cur.position == 17 && cur.eof?

  # Seek back to start and read exact 5 bytes
  assert cur.seek!(SeekFrom::Start(0)).unwrap_or(-1) == 0
  first5 = io.read_exact!(mut cur, 5) or return 1
  assert first5.size == 5_u64 && first5[0] == 72_u8

  # Seek Current(+2) to skip ", " and read rest as string
  assert cur.seek!(SeekFrom::Current(2)).unwrap_or(-1) == 7
  rest = io.read_to_string!(mut cur) or return 1
  assert rest == "Demantoid!"

  # Seek End(-1) to inspect '!'
  assert cur.seek!(SeekFrom::End(-1)).unwrap_or(-1) == 16
  last1 = io.read_exact!(mut cur, 1) or return 1
  assert last1[0] == 33_u8

  # Generic copy! from Cursor to Cursor
  cur.rewind!
  dst = Cursor.new
  copied = io.copy!(mut cur, mut dst) or return 1
  assert copied == 17 && dst.to_string == "Hello, Demantoid!"

  puts "IO_CURSOR_OK:#{copied}:#{rest}"
  0
end
"#,
    );
    assert_eq!(out, "IO_CURSOR_OK:17:Demantoid!");
}

#[test]
fn io_buf_reader_and_buf_writer() {
    let out = build_and_run(
        "io_buffered",
        r#"module IoBuffered

import std.io

def main -> Int64
  src = Cursor.from_str("line1\nline2\nline3")
  br = BufReader[Cursor].with_capacity(take src, 8)
  lines = br.read_all_lines! or return 1
  assert lines.size == 3_u64
  assert lines[0] == "line1" && lines[1] == "line2" && lines[2] == "line3"

  src2 = Cursor.from_str("A:B:C")
  br2 = BufReader[Cursor].new(take src2)
  b_opt = br2.read_byte! or return 1
  assert (b_opt ?? 0_u8) == 65_u8
  chunk_opt = br2.read_until!(58_u8) or return 1
  chunk = chunk_opt or return 1
  assert chunk.size == 1_u64 && chunk[0] == 58_u8

  # BufWriter writing to Cursor
  bw = BufWriter[Cursor].with_capacity(Cursor.new, 64)
  assert bw.write_line!("hello").ok?
  assert bw.write_str!("world").ok?
  assert bw.buffered == 11
  assert bw.flush!.ok?
  assert bw.buffered == 0

  puts "IO_BUF_OK:#{lines.size}"
  0
end
"#,
    );
    assert_eq!(out, "IO_BUF_OK:3");
}

#[test]
fn io_bytes_search_hexdump_bytebuf_and_varints() {
    let out = build_and_run(
        "io_bytes",
        r#"module IoBytes

import std.io.bytes

def main -> Int64
  b = "demantoid-bytes".as_bytes
  assert bytes.eq?(b, "demantoid-bytes".as_bytes)
  assert bytes.starts_with?(b, "demantoid".as_bytes)
  assert bytes.ends_with?(b, "bytes".as_bytes)
  assert (bytes.index_of(b, 45_u8) ?? -1) == 9
  assert bytes.count(b, 101_u8) == 2 # 'e'
  assert !bytes.hexdump(b, 8).empty?

  # Zigzag varint encoding
  assert bytes.zigzag_decode_i64(bytes.zigzag_encode_i64(-123456)) == -123456
  assert bytes.zigzag_decode_i64(bytes.zigzag_encode_i64(987654)) == 987654

  # ByteBuf round-trip
  bb = ByteBuf.new
  bb.push_u8!(0x7F_u8)
  bb.push_be_u16!(0x1234_u16)
  bb.push_le_u32!(0x89ABCDEF_u32)
  bb.push_be_i64!(-9999999999)
  bb.push_varint!(16384_u64)
  bb.push_varint_i64!(-4242)
  bb.push_str!("OK!")

  assert bb.read_u8!.unwrap_or(0_u8) == 0x7F_u8
  assert bb.read_be_u16!.unwrap_or(0_u16) == 0x1234_u16
  assert bb.read_le_u32!.unwrap_or(0_u32) == 0x89ABCDEF_u32
  assert bb.read_be_i64!.unwrap_or(0) == -9999999999
  assert bb.read_varint!.unwrap_or(0_u64) == 16384_u64
  assert bb.read_varint_i64!.unwrap_or(0) == -4242
  assert bb.read_string!(3).unwrap_or("") == "OK!"
  assert bb.eof?

  puts "IO_BYTES_OK:#{bb.len}"
  0
end
"#,
    );
    assert_eq!(out, "IO_BYTES_OK:23");
}

#[test]
fn io_fs_file_crud_append_copy_rename_and_metadata() {
    let dir = TempDirGuard::new("io_fs_crud");
    let dir_str = dir.path().to_str().unwrap();
    let src = format!(
        r#"module IoFsCrud

import std.io
import std.io.fs
import std.io.path

def main -> Int64
  root = "{dir_str}"
  f1 = path.join(root, "alpha.txt")
  f2 = path.join(root, "beta.txt")
  f3 = path.join(root, "gamma.txt")

  assert fs.write_string(f1.as_str, "hello").ok?
  assert fs.exists?(f1.as_str) && fs.is_file?(f1.as_str) && !fs.is_dir?(f1.as_str)
  assert fs.append_string(f1.as_str, " world").ok?
  assert fs.read_string(f1.as_str).unwrap_or("") == "hello world"

  meta = fs.stat(f1.as_str) or return 1
  assert meta.is_file? && meta.size == 11

  copied = fs.copy_file(f1.as_str, f2.as_str) or return 1
  assert copied == 11
  assert fs.rename(f2.as_str, f3.as_str).ok?
  assert !fs.exists?(f2.as_str) && fs.read_string(f3.as_str).unwrap_or("") == "hello world"

  assert fs.write_str_atomic(f3.as_str, "atomic-v2").ok?
  assert fs.read_string(f3.as_str).unwrap_or("") == "atomic-v2"

  # Direct RAII File + Seek + Truncate
  fh = File.open_options(f1.as_str, OpenOptions.new.read(true).write(true)) or return 1
  assert fh.seek!(SeekFrom::Start(0)).unwrap_or(-1) == 0
  assert fh.truncate!(5).ok?
  assert fh.read_to_string!.unwrap_or("") == "hello"
  assert fh.close!.ok?

  assert fs.remove_file(f1.as_str).ok?
  assert fs.remove_file(f3.as_str).ok?
  assert !fs.exists?(f1.as_str)

  puts "FS_CRUD_OK"
  0
end
"#
    );
    let out = build_and_run("io_fs_crud", &src);
    assert_eq!(out, "FS_CRUD_OK");
}

#[test]
fn io_fs_directories_walk_symlink_and_temp_raii() {
    let dir = TempDirGuard::new("io_fs_dirs");
    let dir_str = dir.path().to_str().unwrap();
    let src = format!(
        r#"module IoFsDirs

import std.io.fs
import std.io.path

def main -> Int64
  root = "{dir_str}"
  nested = path.join3(root, "sub1", "sub2")
  assert fs.mkdir_all(nested.as_str, 493_i32).ok?
  assert fs.is_dir?(nested.as_str)

  leaf = path.join(nested.as_str, "leaf.txt")
  assert fs.write_string(leaf.as_str, "leaf-data").ok?

  # Symlink
  lnk = path.join(root, "leaf_link")
  assert fs.symlink(leaf.as_str, lnk.as_str).ok?
  assert fs.is_symlink?(lnk.as_str)
  assert fs.read_link(lnk.as_str).unwrap_or("") == leaf

  # read_dir & walk
  entries = fs.read_dir(root) or return 1
  assert entries.size >= 2_u64
  walked = fs.walk(root, 4) or return 1
  assert walked.size >= 3_u64

  # RAII TempFile & TempDir clean up on drop
  tf_path = ""
  if true
    tf = TempFile.create("dm_e2e_tf_") or return 1
    tf_path = tf.file_path.to_string
    assert tf.write_str!("temp-payload").ok?
    assert tf.rewind!.ok?
    assert tf.read_to_string!.unwrap_or("") == "temp-payload"
  end
  assert !fs.exists?(tf_path.as_str)

  td_path = ""
  if true
    td = TempDir.create("dm_e2e_td_") or return 1
    td_path = td.dir_path.to_string
    assert fs.is_dir?(td_path.as_str)
    child = td.child_path("inside.txt")
    assert fs.write_string(child.as_str, "x").ok?
  end
  assert !fs.exists?(td_path.as_str)

  assert fs.remove_dir_all(path.join(root, "sub1").as_str).ok?
  assert fs.remove_file(lnk.as_str).ok?

  puts "FS_DIRS_OK"
  0
end
"#
    );
    let out = build_and_run("io_fs_dirs", &src);
    assert_eq!(out, "FS_DIRS_OK");
}

#[test]
fn io_path_join_components_normalize_and_traversal_guard() {
    let out = build_and_run(
        "io_path",
        r#"module IoPath

import std.io.path

def main -> Int64
  j = path.join("/srv/app", "config.toml")
  assert j == "/srv/app/config.toml"
  assert path.dirname(j.as_str) == "/srv/app"
  assert path.basename(j.as_str) == "config.toml"
  assert path.extname(j.as_str) == ".toml"
  assert path.stem(j.as_str) == "config"
  assert path.has_ext?(j.as_str, ".toml")
  assert path.with_ext(j.as_str, ".json") == "/srv/app/config.json"

  norm = path.normalize("/a/b/../c/./d//e")
  assert norm == "/a/c/d/e"
  comps = path.split_components(norm.as_str)
  assert comps.size >= 4_u64

  # Path-traversal guard
  assert path.is_within_root?("/srv/public", "/srv/public/img/logo.png")
  assert !path.is_within_root?("/srv/public", "/srv/public/../../etc/passwd")
  assert !path.is_within_root?("/srv/public", "/srv/public_evil/secret")

  rel = path.relative_to("/a/b", "/a/b/c/d.dm") or return 1
  assert rel == "c/d.dm"

  fp = FilePath.of("/var/log").join("app.log").normalize
  assert fp.absolute? && !fp.relative?
  assert fp.file_name == "app.log" && fp.ext == ".log" && fp.stem == "app"
  assert fp.parent.as_str == "/var/log"

  puts "PATH_OK:#{norm}"
  0
end
"#,
    );
    assert_eq!(out, "PATH_OK:/a/c/d/e");
}

#[test]
fn io_compress_rle_and_lz4_roundtrip() {
    let out = build_and_run(
        "io_compress_rle_lz4",
        r#"module IoCompressRleLz4

import std.io.compress
import std.io.bytes

def main -> Int64
  mut sb = String.new
  i = 0
  while i < 20
    sb.push!("AAAAABBBBBCCCCCDDDDD_demantoid_lz4_block_")
    i += 1
  end
  payload = sb.as_bytes.to_array

  # RLE round-trip
  rle_c = compress.rle_compress(payload)
  rle_d = compress.rle_decompress(rle_c, 65536) or return 1
  assert bytes.eq?(rle_d.as_bytes, payload.as_bytes)

  # LZ4 round-trip & actual compression ratio
  lz4_c = compress.lz4_compress(payload)
  assert lz4_c.size < payload.size
  lz4_d = compress.lz4_decompress(lz4_c, 65536) or return 1
  assert bytes.eq?(lz4_d.as_bytes, payload.as_bytes)

  # Empty payload round-trip
  empty = Array[UInt8].new
  lz4_empty = compress.lz4_decompress(compress.lz4_compress(empty), 1024) or return 1
  assert lz4_empty.empty?

  puts "RLE_LZ4_OK:#{payload.size}:#{lz4_c.size}"
  0
end
"#,
    );
    assert!(out.starts_with("RLE_LZ4_OK:820:"), "unexpected stdout: {out}");
}

#[test]
fn io_compress_deflate_gzip_and_zlib_roundtrip() {
    let out = build_and_run(
        "io_compress_deflate_gz_zlib",
        r#"module IoCompressDeflateGzZlib

import std.io.compress
import std.io.bytes

def main -> Int64
  mut sb = String.new
  i = 0
  while i < 15
    sb.push!("The quick brown fox jumps over the lazy dog. 0123456789!\n")
    i += 1
  end
  payload = sb.as_bytes.to_array

  # DEFLATE dynamic + stored
  dc = compress.deflate_compress(payload)
  assert dc.size < payload.size
  dd = compress.deflate_decompress(dc, 65536) or return 1
  assert bytes.eq?(dd.as_bytes, payload.as_bytes)

  ds = compress.deflate_store(payload)
  dsd = compress.deflate_decompress(ds, 65536) or return 1
  assert bytes.eq?(dsd.as_bytes, payload.as_bytes)

  # Gzip round-trip + CRC tamper rejection
  gz = compress.gzip_compress(payload)
  assert gz[0] == 0x1F_u8 && gz[1] == 0x8B_u8
  gzd = compress.gzip_decompress(gz, 65536) or return 1
  assert bytes.eq?(gzd.as_bytes, payload.as_bytes)
  bad_gz = gz
  last = bad_gz.size.to_int - 1
  bad_gz[last] = bad_gz[last] ^ 1_u8
  assert compress.gzip_decompress(bad_gz, 65536).err?

  # Zlib round-trip + Adler32 tamper rejection
  zl = compress.zlib_compress(payload)
  zld = compress.zlib_decompress(zl, 65536) or return 1
  assert bytes.eq?(zld.as_bytes, payload.as_bytes)
  bad_zl = zl
  zlast = bad_zl.size.to_int - 1
  bad_zl[zlast] = bad_zl[zlast] ^ 1_u8
  assert compress.zlib_decompress(bad_zl, 65536).err?

  puts "DEFLATE_GZ_ZLIB_OK:#{payload.size}"
  0
end
"#,
    );
    assert_eq!(out, "DEFLATE_GZ_ZLIB_OK:855");
}

#[test]
fn io_compress_tar_and_targz_with_zip_slip_guard() {
    let out = build_and_run(
        "io_compress_tar",
        r#"module IoCompressTar

import std.io.compress

def main -> Int64
  # Zip-slip path safety checks
  assert compress.tar_safe_path?("docs/readme.md")
  assert !compress.tar_safe_path?("../etc/passwd")
  assert !compress.tar_safe_path?("/etc/passwd")
  assert !compress.tar_safe_path?("a/../../b")

  entries = Array[TarEntry].new
  entries.push!(TarEntry.dir("pkg/"))
  entries.push!(TarEntry.text_file("pkg/hello.txt", "hello tar world"))
  entries.push!(TarEntry.text_file("pkg/num.txt", "42"))

  archive = compress.tar_pack(entries) or return 1
  names = compress.tar_list(archive) or return 1
  assert names.size == 3_u64 && names[1] == "pkg/hello.txt"

  extracted = compress.tar_extract_entry(archive, "pkg/hello.txt") or return 1
  assert extracted.data_as_string == "hello tar world"

  unpacked = compress.tar_unpack(archive) or return 1
  assert unpacked.size == 3_u64 && unpacked[0].is_dir? && unpacked[2].data_as_string == "42"

  # TAR.GZ round-trip
  tgz = compress.targz_pack(entries) or return 1
  tgz_entries = compress.targz_unpack(tgz, 131072) or return 1
  assert tgz_entries.size == 3_u64 && tgz_entries[1].data_as_string == "hello tar world"

  puts "TAR_OK:#{tgz_entries.size}"
  0
end
"#,
    );
    assert_eq!(out, "TAR_OK:3");
}

// ============================================================================
// Section 6: `std.os.*` (8 modules)
// ============================================================================

#[test]
fn os_env_args_cwd_pid_and_paths() {
    let out = build_and_run_with(
        "os_env_args",
        r#"module OsEnvArgs

import std.os

def main -> Int64
  # Env passed from parent process
  assert os.env_has?("DM_E2E_KEY")
  assert (os.env("DM_E2E_KEY") ?? "") == "hello_env"
  assert (os.env_i64("DM_E2E_NUM") ?? 0) == 1234
  assert (os.env_bool("DM_E2E_BOOL") ?? false)
  assert os.env_or("DM_E2E_ABSENT_XYZ", "fallback") == "fallback"

  # Runtime set_env! & remove_env!
  assert os.set_env!("DM_E2E_DYNAMIC", "set_ok").ok?
  assert (os.env("DM_E2E_DYNAMIC") ?? "") == "set_ok"
  assert os.remove_env!("DM_E2E_DYNAMIC").ok?
  assert !os.env_has?("DM_E2E_DYNAMIC")

  # Args & arg0
  assert os.arg0.some?
  argv = os.args
  assert argv.size >= 3_u64
  assert argv[1] == "--flag" && argv[2] == "payload"

  # Process & host metadata
  assert os.pid > 0 && os.ppid > 0
  assert os.page_size >= 4096 && os.cpu_count >= 1
  cwd = os.cwd or return 1
  assert !cwd.empty?
  parts = os.split_paths("/usr/bin:/bin:/opt/dm")
  assert parts.size == 3_u64 && parts[2] == "/opt/dm"

  puts "OS_ENV_ARGS_OK:#{argv[1]}:#{argv[2]}"
  0
end
"#,
        &["--flag", "payload"],
        &[
            ("DM_E2E_KEY", "hello_env"),
            ("DM_E2E_NUM", "1234"),
            ("DM_E2E_BOOL", "true"),
        ],
    );
    assert_eq!(out, "OS_ENV_ARGS_OK:--flag:payload");
}

#[test]
fn os_sys_pipe_mmap_and_signals() {
    let out = build_and_run(
        "os_sys",
        r#"module OsSys

import std.os.sys

def main -> Int64
  assert sys.page_align_up(1_u64, 4096_u64) == 4096_u64
  assert sys.page_count(8193_u64, 4096_u64) == 3_u64
  assert sys.prot_flags(true, true, false) == 3
  assert !sys.prot_is_wx?(PROT_READ | PROT_WRITE)

  # Pipe write -> poll_readable -> read_string
  p = Pipe.create or return 1
  assert p.read_open? && p.write_open?
  assert p.write_str!("pipe-msg").unwrap_or(-1) == 8
  assert p.poll_readable(100_i32).unwrap_or(false)
  got = p.read_string!(64) or return 1
  assert got == "pipe-msg"
  p.close!

  # Anonymous Mmap + mprotect
  mm = Mmap.anon_rw(4096) or return 1
  assert mm.valid? && mm.readable? && mm.writable?
  assert mm.write_str!("mmap-data").unwrap_or(-1) == 9
  assert mm.equals_bytes?("mmap-data".as_bytes)
  assert mm.mprotect!(PROT_READ).ok?
  assert mm.readable? && !mm.writable?
  assert mm.unmap!.ok?

  # POSIX signal flag installation & self-raise
  assert sys.install_flag!(SIGUSR1).ok?
  assert !sys.check_flag?(SIGUSR1)
  assert sys.raise_signal!(SIGUSR1).ok?
  assert sys.take_flag!(SIGUSR1)
  assert !sys.check_flag?(SIGUSR1)

  puts "OS_SYS_OK:#{got}"
  0
end
"#,
    );
    assert_eq!(out, "OS_SYS_OK:pipe-msg");
}

#[test]
fn os_process_run_command_stdin_stdout_and_shell_quoting() {
    let out = build_and_run(
        "os_process",
        r#"module OsProcess

import std.os.process

def main -> Int64
  # echo via Command
  c = Command.new("echo")
  c.arg!("hello-from-child")
  res = c.output! or return 1
  assert res.success? && res.exit_code == 0_i32
  assert res.stdout.as_str.trim == "hello-from-child"

  # true / false exit codes
  assert Command.new("true").status!.unwrap_or(-1_i32) == 0_i32
  assert Command.new("false").status!.unwrap_or(0_i32) != 0_i32

  # stdin piping into cat
  cat_cmd = Command.new("cat")
  cat_cmd.stdin_str!("piped-into-cat")
  cat_out = cat_cmd.output! or return 1
  assert cat_out.ok? && cat_out.stdout == "piped-into-cat"

  # process.run & process.which
  r = process.run("echo", ["run-ok".to_string]) or return 1
  assert r.stdout.as_str.trim == "run-ok"
  assert process.which("echo").some?

  # Shell quoting & splitting
  q = process.quote_arg("hello world")
  assert q.as_str.contains?("hello world")
  toks = process.split_shell("dm build 'my file.dm' -O2") or return 1
  assert toks.size == 4_u64 && toks[2] == "my file.dm"

  puts "PROCESS_OK:#{cat_out.stdout}"
  0
end
"#,
    );
    assert_eq!(out, "PROCESS_OK:piped-into-cat");
}

#[test]
fn os_time_duration_units_and_monotonic_instant() {
    let out = build_and_run(
        "os_time_dur",
        r#"module OsTimeDur

import std.os.time

def main -> Int64
  assert 500.ns.as_ns == 500
  assert 2.us.as_ns == 2000
  assert 3.ms.as_us == 3000
  assert 4.sec.as_ms == 4000
  assert 4.seconds.as_secs == 4
  assert 2.min.as_secs == 120
  assert 2.minutes.as_secs == 120
  assert 1.hour.as_secs == 3600
  assert 2.hours.as_secs == 7200
  assert 1.day.as_secs == 86400
  assert 3.days.as_secs == 259200

  total = 1.seconds.add(500.ms)
  assert total.as_ms == 1500
  diff = total.sub(250.ms)
  assert diff.as_ms == 1250
  assert !diff.humanize.empty?

  # Monotonic Instant elapsed over a tiny 5ms sleep
  t0 = Instant.now
  time.sleep_ms(5)
  t1 = Instant.now
  dt = t1.duration_since(t0)
  assert dt.as_ns > 0 && t0.elapsed.as_ns >= dt.as_ns

  puts "TIME_DUR_OK:#{diff.as_ms}"
  0
end
"#,
    );
    assert_eq!(out, "TIME_DUR_OK:1250");
}

#[test]
fn os_time_datetime_parse_format_and_leap_years() {
    let out = build_and_run(
        "os_time_dt",
        r#"module OsTimeDt

import std.os.time

def main -> Int64
  assert time.is_leap_year?(2000) && time.is_leap_year?(2024)
  assert !time.is_leap_year?(1900) && !time.is_leap_year?(2025)
  assert time.days_in_month(2024, 2) == 29 && time.days_in_month(2025, 2) == 28

  epoch = DateTime.from_unix(0)
  assert epoch.year == 1970 && epoch.month == 1 && epoch.day == 1
  assert epoch.to_unix == 0

  dt = DateTime.parse_iso8601("2026-07-04T15:30:45Z") or return 1
  assert dt.year == 2026 && dt.month == 7 && dt.day == 4
  assert dt.hour == 15 && dt.min == 30 && dt.sec == 45
  assert dt.to_iso8601 == "2026-07-04T15:30:45Z"
  assert dt.format("%Y/%m/%d") == "2026/07/04"

  next_hour = dt.add_secs(3600)
  assert next_hour.hour == 16 && next_hour.to_unix == dt.to_unix + 3600

  utc = TimeZone.utc
  assert utc.offset_at(dt.to_unix) == 0_i32 && !utc.is_dst_at?(dt.to_unix)

  puts "TIME_DT_OK:#{dt.format("%Y/%m/%d")}"
  0
end
"#,
    );
    assert_eq!(out, "TIME_DT_OK:2026/07/04");
}

#[test]
fn os_cli_spec_flags_opts_subcommands_and_typos() {
    let out = build_and_run(
        "os_cli",
        r#"module OsCli

import std.os.cli

def main -> Int64
  spec = CliSpec.new("mytool", "1.2.3", "Demo CLI")
  spec.flag!("release", "r", "Release build")
  spec.count_flag!("verbose", "v", "Verbosity")
  spec.opt!("jobs", "j", "4", "", "Worker threads")
  spec.multi_opt!("include", "I", "Include path")
  spec.pos!("input", true, "Input file")
  spec.subcommand!("build", "Build project")

  argv = [
    "build".to_string,
    "-r".to_string,
    "-vv".to_string,
    "--jobs".to_string,
    "8".to_string,
    "-I".to_string,
    "src".to_string,
    "-I".to_string,
    "std".to_string,
    "app.dm".to_string,
  ]
  parsed = spec.parse(argv) or return 1
  assert (parsed.subcommand ?? "") == "build"
  assert parsed.has_flag?("release")
  assert parsed.flag_count("verbose") == 2
  assert parsed.get_opt_i64("jobs").unwrap_or(0) == 8
  incs = parsed.get_all("include")
  assert incs.size == 2_u64 && incs[0] == "src" && incs[1] == "std"
  assert (parsed.pos_by_name("input") ?? "") == "app.dm"

  # Unknown flag typo produces ParseError with suggestion
  bad = spec.parse(["--releas".to_string, "a.dm".to_string])
  assert bad.err?
  assert !spec.help_text.empty? && spec.version_text.as_str.contains?("1.2.3")

  puts "CLI_OK:#{parsed.get_opt_i64("jobs").unwrap_or(0)}:#{parsed.flag_count("verbose")}"
  0
end
"#,
    );
    assert_eq!(out, "CLI_OK:8:2");
}

#[test]
fn os_term_ansi_strip_progress_bar_and_table() {
    let out = build_and_run(
        "os_term",
        r#"module OsTerm

import std.os.term

def main -> Int64
  styled = term.bold(term.green("READY").as_str)
  assert term.strip(styled.as_str) == "READY"
  assert term.visible_width(styled.as_str) == 5

  rgb_txt = term.rgb(255, 128, 0, "orange")
  assert term.strip(rgb_txt.as_str) == "orange"

  assert term.progress_percent(50, 200) == 25
  assert term.progress_filled_cols(50, 100, 20) == 10
  bar = term.progress_bar(50, 100, 20)
  assert !bar.empty?

  tb = TableBuilder.new
  tb.header!(["Mod".to_string, "Status".to_string])
  tb.row!(["core".to_string, "ok".to_string])
  tb.row!(["net".to_string, "ok".to_string])
  rendered = tb.render
  assert rendered.as_str.contains?("core") && rendered.as_str.contains?("Status")

  puts "TERM_OK:#{term.visible_width(styled.as_str)}:#{term.progress_percent(50, 200)}"
  0
end
"#,
    );
    assert_eq!(out, "TERM_OK:5:25");
}

#[test]
fn os_log_plain_json_levels_and_writer_sink() {
    let out = build_and_run(
        "os_log",
        r#"module OsLog

import std.io
import std.os.log

def main -> Int64
  assert log.should_emit?(LogLevel::Warn, LogLevel::Info)
  assert !log.should_emit?(LogLevel::Debug, LogLevel::Info)
  assert log.level_name(LogLevel::Error) == "ERROR"

  plain = Logger.with_level("svc", LogLevel::Info).with_timestamps(false)
  line = plain.format_entry(LogLevel::Info, "started")
  assert line.as_str.contains?("INFO") && line.as_str.contains?("started")

  jlog = Logger.json("api", LogLevel::Info).with_timestamps(false)
  cur = Cursor.new
  # Debug is below min level -> writes nothing
  assert log.write_entry!(mut cur, jlog, LogLevel::Debug, "ignored").ok?
  assert cur.len == 0

  fields = [log.field("req_id", "abc-1"), log.field("status", "200")]
  assert log.write_entry_fields!(mut cur, jlog, LogLevel::Info, "served", fields).ok?
  written = cur.to_string
  assert written.as_str.contains?("\"msg\":\"served\"") || written.as_str.contains?("served")
  assert written.as_str.contains?("abc-1")

  puts "LOG_OK"
  0
end
"#,
    );
    assert_eq!(out, "LOG_OK");
}

#[test]
fn os_ffi_alloc_read_write_memmove_and_c_helpers() {
    let out = build_and_run(
        "os_ffi",
        r#"module OsFfi

import std.os.ffi

trusted(reason: "test raw FFI alloc/read/write/memmove helpers")
def main -> Int64
  assert ffi.null?(ffi.null)
  assert ffi.c_strlen("demantoid") == 9_u64
  assert ffi.c_atoi("-42") == -42_i32
  assert ffi.c_abs(-99_i32) == 99_i32
  assert ffi.c_getpid > 0_i32
  assert ffi.c_memcmp("abcd".as_bytes, "abcd".as_bytes, 4_u64) == 0_i32
  assert ffi.c_memcmp("abcd".as_bytes, "abce".as_bytes, 4_u64) < 0_i32

  p = ffi.alloc(32_u64)
  assert !ffi.null?(p)
  ffi.memset!(p, 0_u8, 32_u64)
  ffi.write_u8!(p, 0_u64, 0x11_u8)
  ffi.write_u16!(p, 2_u64, 0x2233_u16)
  ffi.write_u32!(p, 4_u64, 0x44556677_u32)
  ffi.write_u64!(p, 8_u64, 0x0102030405060708_u64)

  assert ffi.read_u8(p, 0_u64) == 0x11_u8
  assert ffi.read_u16(p, 2_u64) == 0x2233_u16
  assert ffi.read_u32(p, 4_u64) == 0x44556677_u32
  assert ffi.read_u64(p, 8_u64) == 0x0102030405060708_u64

  # memmove copy to upper 16 bytes
  ffi.memmove!(ffi.ptr_add(p, 16_u64), p, 16_u64)
  assert ffi.read_u64(p, 24_u64) == 0x0102030405060708_u64
  ffi.free(p)

  puts "FFI_OK"
  0
end
"#,
    );
    assert_eq!(out, "FFI_OK");
}

// ============================================================================
// Section 7: `std.sync.*` (6 modules)
// ============================================================================

#[test]
fn sync_atomic_i64_u64_bool_inline_and_u128() {
    let out = build_and_run(
        "sync_atomic",
        r#"module SyncAtomic

import std.sync.atomic

def main -> Int64
  ctr = AtomicI64.new(0)
  task_scope do |s|
    t1 = s.spawn do
      i = 0
      while i < 2000
        ctr.fetch_add!(1)
        i += 1
      end
      0
    end
    t2 = s.spawn do
      i = 0
      while i < 2000
        ctr.fetch_add!(1)
        i += 1
      end
      0
    end
    _ = t1.join + t2.join
  end
  assert ctr.load == 4000
  assert ctr.compare_exchange!(4000, 100)
  assert !ctr.compare_exchange!(4000, 200)
  assert ctr.swap!(0xF0) == 100
  assert ctr.fetch_or!(0x0F) == 0xF0
  assert ctr.fetch_and!(0x55) == 0xFF
  assert ctr.load == 0x55

  ab = AtomicBool.new(false)
  assert !ab.swap!(true) && ab.load
  assert ab.compare_exchange!(true, false) && !ab.load

  au = AtomicU64.new(10_u64)
  assert au.fetch_add!(5_u64) == 10_u64 && au.load_acquire == 15_u64

  inl = InlineAtomicI64.new(7)
  assert inl.fetch_add!(3) == 7 && inl.load == 10

  # 128-bit lock-free atomic CAS
  v0 = AtomicU128.pack(0x1111_u64, 0x2222_u64)
  v1 = AtomicU128.pack(0x3333_u64, 0x4444_u64)
  a128 = AtomicU128.new(v0)
  assert AtomicU128.unpack_lo(a128.load) == 0x1111_u64
  assert AtomicU128.unpack_hi(a128.load) == 0x2222_u64
  assert a128.compare_exchange!(v0, v1)
  assert AtomicU128.unpack_lo(a128.load) == 0x3333_u64
  assert AtomicU128.unpack_hi(a128.load) == 0x4444_u64

  atomic.fence_seq_cst
  puts "ATOMIC_OK:#{ctr.load}:#{inl.load}"
  0
end
"#,
    );
    assert_eq!(out, "ATOMIC_OK:85:10");
}

#[test]
fn sync_mutex_rwlock_barrier_semaphore() {
    let out = build_and_run(
        "sync_mutex",
        r#"module SyncMutex

import std.sync.mutex

def main -> Int64
  # MutexI64 across 2 threads
  mval = MutexI64.new(0)
  task_scope do |s|
    a = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    b = s.spawn do
      i = 0
      while i < 1000
        mval.add!(1)
        i += 1
      end
      0
    end
    _ = a.join + b.join
  end
  assert mval.get == 2000

  # RwLock exclusive vs shared
  rw = RwLock.new
  rw.write_lock!
  assert !rw.try_read_lock!
  rw.unlock!
  rw.read_lock!
  assert rw.try_read_lock!
  rw.unlock!
  rw.unlock!

  # Barrier with 3 parties -> exactly 1 leader
  bar = Barrier.new(3)
  leaders = task_scope do |s|
    w1 = s.spawn { if bar.wait! then 1 else 0 end }
    w2 = s.spawn { if bar.wait! then 1 else 0 end }
    l0 = if bar.wait! then 1 else 0 end
    l0 + w1.join + w2.join
  end
  assert leaders == 1

  # Semaphore permits
  sem = Semaphore.new(2)
  assert sem.available == 2
  assert sem.try_acquire! && sem.try_acquire! && !sem.try_acquire!
  sem.release_many!(2)
  assert sem.available == 2

  puts "MUTEX_OK:#{mval.get}:#{leaders}"
  0
end
"#,
    );
    assert_eq!(out, "MUTEX_OK:2000:1");
}

#[test]
fn sync_locked_and_once_cell_across_threads() {
    let out = build_and_run(
        "sync_locked_once",
        r#"module SyncLockedOnce

import std.prelude
import std.sync.mutex

def main -> Int64
  box = Locked[String].new("v0".to_string)
  assert box.lock! { |s| s == "v0" }
  prev = box.lock! do |mut s|
    old = s.clone
    s = "v1"
    old
  end
  assert prev == "v0" && box.lock! { |s| s == "v1" }
  box.lock! do |mut s|
    s = "v2"
  end
  assert box.lock! { |s| s == "v2" }

  cell = OnceCell[String].new
  assert !cell.is_init? && cell.get.none?
  winners = task_scope do |s|
    t1 = s.spawn { if cell.set!("t1".to_string) then 1 else 0 end }
    t2 = s.spawn { if cell.set!("t2".to_string) then 1 else 0 end }
    t3 = s.spawn { if cell.set!("t3".to_string) then 1 else 0 end }
    t1.join + t2.join + t3.join
  end
  assert winners == 1
  assert cell.is_init?
  val = cell.get_or_init!("never".to_string)
  assert val == (cell.get ?? -1)

  of = OnceFlag.new
  assert !of.completed? && of.try_claim! && of.completed? && !of.try_claim!

  final_val = box.lock! { |s| s.clone }
  puts "LOCKED_ONCE_OK:#{winners}:#{final_val}"
  0
end
"#,
    );
    assert_eq!(out, "LOCKED_ONCE_OK:1:v2");
}

#[test]
fn sync_channel_mpmc_generic_and_typed() {
    let out = build_and_run(
        "sync_channel",
        r#"module SyncChannel

import std.sync.channel

def main -> Int64
  # Generic bounded Channel[Int64] with 2 producers & 2 consumers
  ch = Channel[Int64].bounded(8)
  total = task_scope do |s|
    p1 = s.spawn do
      i = 1
      while i <= 100
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    p2 = s.spawn do
      i = 1
      while i <= 100
        assert ch.send!(i).ok?
        i += 1
      end
      0
    end
    c1 = s.spawn do
      acc = 0
      while true
        v = ch.recv! or break
        acc += v
      end
      acc
    end
    c2 = s.spawn do
      acc = 0
      while true
        v = ch.recv! or break
        acc += v
      end
      acc
    end
    _ = p1.join + p2.join
    ch.close!
    c1.join + c2.join
  end
  # 2 * sum(1..100) = 2 * 5050 = 10100
  assert total == 10100

  # ChannelStr
  cs = ChannelStr.unbounded
  assert cs.send!("alpha").ok? && cs.send!("beta").ok?
  assert (cs.recv! ?? "") == "alpha" && (cs.recv! ?? "") == "beta"
  cs.close!
  assert cs.closed?

  # SpscRingI64
  ring = SpscRingI64.new
  assert ring.empty? && ring.push!(11) && ring.push!(22)
  assert (ring.peek ?? 0) == 11
  assert (ring.pop! ?? 0) == 11 && (ring.pop! ?? 0) == 22 && ring.empty?

  puts "CHANNEL_OK:#{total}"
  0
end
"#,
    );
    assert_eq!(out, "CHANNEL_OK:10100");
}

#[test]
fn sync_thread_task_scope_parallel_sum_and_deadline() {
    let out = build_and_run(
        "sync_thread",
        r#"module SyncThread

import std.sync.thread

def sum_chunk(lo: Int64, hi: Int64) -> Int64
  acc = 0
  i = lo
  while i < hi
    acc += i
    i += 1
  end
  acc
end

def main -> Int64
  assert thread.current_id > 0_u64
  assert thread.available_parallelism >= 1
  thread.yield_now!

  # 4-way parallel sum of 1..=1000 => 500500
  total = task_scope do |s|
    t1 = s.spawn { sum_chunk(1, 251) }
    t2 = s.spawn { sum_chunk(251, 501) }
    t3 = s.spawn { sum_chunk(501, 751) }
    t4 = s.spawn { sum_chunk(751, 1001) }
    t1.join + t2.join + t3.join + t4.join
  end
  assert total == 500500

  dl = Deadline.after_ms(5)
  thread.sleep_ms(8)
  assert dl.expired? && dl.remaining_ns == 0

  puts "THREAD_OK:#{total}"
  0
end
"#,
    );
    assert_eq!(out, "THREAD_OK:500500");
}

#[test]
fn sync_par_parallel_reductions_and_scaling() {
    let out = build_and_run(
        "sync_par",
        r#"module SyncPar

import std.sync.par
import std.math

def main -> Int64
  assert par.num_threads >= 1
  s0, e0 = par.chunk_range(100, 4, 0)
  s3, e3 = par.chunk_range(100, 4, 3)
  assert s0 == 0 && e0 == 25 && s3 == 75 && e3 == 100

  ints = Array[Int64].new
  i = 1
  while i <= 400
    ints.push!(i)
    i += 1
  end
  assert par.sum_i64_with_threads(ints, 4) == 80200
  assert (par.min_i64(ints) ?? 0) == 1
  assert (par.max_i64(ints) ?? 0) == 400

  a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]
  b = [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]
  assert math.approx_eq?(par.sum_f64(a), 36.0, 0.000001)
  assert math.approx_eq?(par.dot_f64(a, b), 72.0, 0.000001)

  par.scale_f64!(mut a, 10.0)
  assert math.approx_eq?(a[0], 10.0, 0.000001) && math.approx_eq?(a[7], 80.0, 0.000001)

  puts "PAR_OK:#{par.sum_i64_with_threads(ints, 4)}"
  0
end
"#,
    );
    assert_eq!(out, "PAR_OK:80200");
}

#[test]
fn sync_reactor_pollset_timer_queue_and_cancel_token() {
    let out = build_and_run(
        "sync_reactor",
        r#"module SyncReactor

import std.os.sys
import std.sync.reactor
import std.sync.thread

def main -> Int64
  # CancelToken
  ct = CancelToken.new
  assert !ct.cancelled?
  ct.cancel!
  assert ct.cancelled?
  ct.reset!
  assert !ct.cancelled?

  # PollSet over real POSIX pipe
  p = Pipe.create or return 1
  ps = PollSet.new
  ps.register!(p.read_fd, POLL_IN)
  assert ps.count == 1
  # Not yet readable with 0ms poll
  evs0 = ps.poll!(0) or return 1
  assert evs0.empty?

  # Write to pipe -> PollSet detects POLL_IN
  assert p.write_str!("wake").unwrap_or(-1) == 4
  evs1 = ps.poll!(50) or return 1
  assert evs1.size == 1_u64 && evs1[0].readable?
  assert p.read_string!(16).unwrap_or("") == "wake"
  assert ps.deregister!(p.read_fd) && ps.empty?
  p.close!

  # TimerQueue schedule, cancel, and pop_expired!
  tq = TimerQueue.new
  id_cancel = tq.schedule_after_ms!(1)
  id_fire = tq.schedule_after_ms!(2)
  assert tq.active_count == 2
  assert tq.cancel!(id_cancel)
  assert tq.active_count == 1
  thread.sleep_ms(6)
  expired = tq.pop_expired!
  assert expired.size == 1_u64 && expired[0] == id_fire && tq.empty?

  puts "REACTOR_OK:#{expired.size}"
  0
end
"#,
    );
    assert_eq!(out, "REACTOR_OK:1");
}

// ============================================================================
// Section 8: `std.crypto.*` (4 modules)
// ============================================================================

#[test]
fn crypto_sha256_sha512_sha1_official_vectors() {
    let out = build_and_run(
        "crypto_sha_nist",
        r#"module CryptoShaNist

import std.crypto

def main -> Int64
  # FIPS 180-4 SHA-256 official vectors
  assert crypto.sha256_hex("".as_bytes) == "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
  assert crypto.sha256_hex("abc".as_bytes) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
  h256 = Sha256Hasher.new
  h256.update_str!("abcdbcdecdefdefgefghfghighij")
  h256.update_str!("hijkijkljklmklmnlmnomnopnopq")
  assert h256.finalize_hex == "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"

  # FIPS 180-4 SHA-512 official vectors
  assert crypto.sha512_hex("".as_bytes) == "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
  assert crypto.sha512_hex("abc".as_bytes) == "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"

  # FIPS 180-4 SHA-1 official vector
  assert crypto.sha1_hex("abc".as_bytes) == "a9993e364706816aba3e25717850c26c9cd0d89d"

  puts "CRYPTO_SHA_OK"
  0
end
"#,
    );
    assert_eq!(out, "CRYPTO_SHA_OK");
}

#[test]
fn crypto_sha3_256_and_blake2s_official_vectors() {
    let out = build_and_run(
        "crypto_sha3_blake2s",
        r#"module CryptoSha3Blake2s

import std.crypto

def main -> Int64
  # FIPS 202 SHA3-256 official vectors (empty, "abc", 448-bit vector, streaming)
  assert crypto.sha3_256_hex("".as_bytes) == "a7ffc6f8bf1ed76651c14756a061d662f580ff4de43b49fa82d80a4b80f8434a"
  assert crypto.sha3_256_hex("abc".as_bytes) == "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"
  assert crypto.sha3_256_hex("abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq".as_bytes) == "41c0dba2a9d6240849100376a8235e2c82e1b9998a999e21db32dd97496d3376"

  h3 = Sha3_256Hasher.new
  h3.update_str!("ab")
  h3.update_str!("c")
  assert h3.finalize_hex == "3a985da74fe225b2045c172d6bd390bd855f086e3e9d525b46bfe24511431532"

  # RFC 7693 BLAKE2s-256 official vectors (empty, "abc", streaming)
  assert crypto.blake2s_hex("".as_bytes) == "69217a3079908094e11121d042354a7c1f55b6482ca1a51e1b250dfd1ed0eef9"
  assert crypto.blake2s_hex("abc".as_bytes) == "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"
  hb = Blake2sHasher.new
  hb.update_str!("a")
  hb.update_str!("bc")
  assert hb.finalize_hex == "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"

  # Streaming byte-by-byte SHA-512 & SHA-1 verification
  h512 = Sha512Hasher.new
  h512.update_byte!(97_u8)
  h512.update_byte!(98_u8)
  h512.update_byte!(99_u8)
  assert h512.finalize_hex == "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"

  h1 = Sha1Hasher.new
  h1.update_str!("a")
  h1.update_str!("bc")
  assert h1.finalize_hex == "a9993e364706816aba3e25717850c26c9cd0d89d"

  puts "CRYPTO_SHA3_BLAKE2S_OK"
  0
end
"#,
    );
    assert_eq!(out, "CRYPTO_SHA3_BLAKE2S_OK");
}

#[test]
fn crypto_hmac_hkdf_and_pbkdf2_rfc_vectors() {
    let out = build_and_run(
        "crypto_hmac_kdf",
        r#"module CryptoHmacKdf

import std.crypto
import std.crypto.encoding

def main -> Int64
  # RFC 4231 Test Case 2: HMAC-SHA256 & HMAC-SHA512
  assert crypto.hmac_sha256_hex("Jefe".as_bytes, "what do ya want for nothing?".as_bytes) == "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
  assert crypto.hmac_sha512_hex("Jefe".as_bytes, "what do ya want for nothing?".as_bytes) == "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737"

  # RFC 5869 Test Case 1: HKDF-SHA256
  ikm = encoding.hex_decode("0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b") or return 1
  salt = encoding.hex_decode("000102030405060708090a0b0c") or return 1
  info = encoding.hex_decode("f0f1f2f3f4f5f6f7f8f9") or return 1
  prk = crypto.hkdf_sha256_extract(salt.as_bytes, ikm.as_bytes)
  assert crypto.fixed32_to_hex(prk) == "077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"
  assert crypto.hkdf_sha256_hex(salt.as_bytes, ikm.as_bytes, info.as_bytes, 42) == "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"

  # PBKDF2-HMAC-SHA256 (RFC 6070 / standard vectors, iter=1 and iter=2)
  assert crypto.pbkdf2_sha256_hex("password".as_bytes, "salt".as_bytes, 1, 32) == "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
  assert crypto.pbkdf2_sha256_hex("password".as_bytes, "salt".as_bytes, 2, 32) == "ae4d0c95af6b46d32d0adff928f06dd02a303f8ef3c251dfd6e2d85a95474c43"

  puts "CRYPTO_KDF_OK"
  0
end
"#,
    );
    assert_eq!(out, "CRYPTO_KDF_OK");
}

#[test]
fn crypto_chacha20_poly1305_roundtrip_and_tamper_rejection() {
    let out = build_and_run(
        "crypto_chacha_aead",
        r#"module CryptoChachaAead

import std.crypto
import std.crypto.encoding

def fixed32_from_hex(hex: StrView) -> FixedArray[UInt8, 32]
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def fixed12_from_hex(hex: StrView) -> FixedArray[UInt8, 12]
  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 12
    out[i] = arr[i]
    i += 1
  end
  out
end

def main -> Int64
  # RFC 8439 Section 2.8.2 Sunscreen vector
  key = fixed32_from_hex("808182838485868788898a8b8c8d8e8f909192939495969798999a9b9c9d9e9f")
  nonce = fixed12_from_hex("070000004041424344454647")
  aad = encoding.hex_decode("50515253c0c1c2c3c4c5c6c7") or return 1
  pt = "Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it."

  enc = crypto.chacha20_poly1305_encrypt(key, nonce, aad.as_bytes, pt.as_bytes)
  assert crypto.fixed16_to_hex(enc.tag) == "1ae10b594f09e26a7e902ecbd0600691"

  dec = crypto.chacha20_poly1305_decrypt(key, nonce, aad.as_bytes, enc.ciphertext.as_bytes, enc.tag) or return 1
  assert crypto.ct_eq?(dec.as_bytes, pt.as_bytes)

  # Tampered ciphertext, tampered tag, tampered AAD MUST all fail authentication
  bad_ct = enc.ciphertext
  bad_ct[0] = bad_ct[0] ^ 0xFF_u8
  assert crypto.chacha20_poly1305_decrypt(key, nonce, aad.as_bytes, bad_ct.as_bytes, enc.tag).err?

  bad_tag = enc.tag
  bad_tag[15] = bad_tag[15] ^ 1_u8
  assert crypto.chacha20_poly1305_decrypt(key, nonce, aad.as_bytes, enc.ciphertext.as_bytes, bad_tag).err?

  assert crypto.chacha20_poly1305_decrypt(key, nonce, "wrong-aad".as_bytes, enc.ciphertext.as_bytes, enc.tag).err?

  puts "CHACHA20_POLY1305_OK"
  0
end
"#,
    );
    assert_eq!(out, "CHACHA20_POLY1305_OK");
}

#[test]
fn crypto_aes256_gcm_roundtrip_and_tamper_rejection() {
    let out = build_and_run(
        "crypto_aes_gcm",
        r#"module CryptoAesGcm

import std.crypto
import std.crypto.encoding

def fixed32_from_hex(hex: StrView) -> FixedArray[UInt8, 32]
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def fixed12_from_hex(hex: StrView) -> FixedArray[UInt8, 12]
  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 12
    out[i] = arr[i]
    i += 1
  end
  out
end

def main -> Int64
  key = fixed32_from_hex("feffe9928665731c6d6a8f9467308308feffe9928665731c6d6a8f9467308308")
  nonce = fixed12_from_hex("cafebabefacedbaddecaf888")
  aad = "associated-header-v1"
  pt = "AES-256-GCM confidential payload with authentication tag!"

  enc = crypto.aes256_gcm_encrypt(key, nonce, aad.as_bytes, pt.as_bytes)
  dec = crypto.aes256_gcm_decrypt(key, nonce, aad.as_bytes, enc.ciphertext.as_bytes, enc.tag) or return 1
  assert crypto.ct_eq?(dec.as_bytes, pt.as_bytes)

  # Tamper ciphertext
  bad_ct = enc.ciphertext
  bad_ct[5] = bad_ct[5] ^ 0x80_u8
  assert crypto.aes256_gcm_decrypt(key, nonce, aad.as_bytes, bad_ct.as_bytes, enc.tag).err?

  # Tamper tag
  bad_tag = enc.tag
  bad_tag[0] = bad_tag[0] ^ 1_u8
  assert crypto.aes256_gcm_decrypt(key, nonce, aad.as_bytes, enc.ciphertext.as_bytes, bad_tag).err?

  # Tamper AAD
  assert crypto.aes256_gcm_decrypt(key, nonce, "forged-aad".as_bytes, enc.ciphertext.as_bytes, enc.tag).err?

  puts "AES256_GCM_OK"
  0
end
"#,
    );
    assert_eq!(out, "AES256_GCM_OK");
}

#[test]
fn crypto_x25519_key_agreement_and_rfc7748_vector() {
    let out = build_and_run(
        "crypto_x25519",
        r#"module CryptoX25519

import std.crypto
import std.crypto.encoding

def fixed32_from_hex(hex: StrView) -> FixedArray[UInt8, 32]
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def main -> Int64
  # RFC 7748 Section 6.1 official Alice/Bob test vector
  alice_priv = fixed32_from_hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
  bob_priv = fixed32_from_hex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
  alice_pub = crypto.x25519_public_key(alice_priv)
  bob_pub = crypto.x25519_public_key(bob_priv)

  assert crypto.fixed32_to_hex(alice_pub) == "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"
  assert crypto.fixed32_to_hex(bob_pub) == "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"

  shared_a = crypto.try_x25519(alice_priv, bob_pub) or return 1
  shared_b = crypto.try_x25519(bob_priv, alice_pub) or return 1
  assert crypto.x25519_valid_shared?(shared_a)
  assert crypto.ct_eq_fixed32?(shared_a, shared_b)
  assert crypto.fixed32_to_hex(shared_a) == "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742"

  # All-zero low-order point rejected by try_x25519
  zeros: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  assert crypto.try_x25519(alice_priv, zeros).err?

  puts "X25519_OK"
  0
end
"#,
    );
    assert_eq!(out, "X25519_OK");
}

#[test]
fn crypto_ed25519_sign_verify_and_tamper_rejection() {
    let out = build_and_run(
        "crypto_ed25519",
        r#"module CryptoEd25519

import std.crypto
import std.crypto.encoding

def fixed32_from_hex(hex: StrView) -> FixedArray[UInt8, 32]
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  arr = encoding.hex_decode(hex) or return out
  i = 0
  while i < 32
    out[i] = arr[i]
    i += 1
  end
  out
end

def main -> Int64
  # RFC 8032 Section 7.1 Test 1
  seed = fixed32_from_hex("9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60")
  pub_k = crypto.ed25519_public_key(seed)
  assert crypto.fixed32_to_hex(pub_k) == "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"

  sig_empty = crypto.ed25519_sign(seed, "".as_bytes)
  assert crypto.fixed64_to_hex(sig_empty) == "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"
  assert crypto.ed25519_verify(pub_k, "".as_bytes, sig_empty)

  # Custom message sign + verify + tamper checks
  msg = "demantoid-signed-payload".as_bytes
  sig = crypto.ed25519_sign(seed, msg)
  assert crypto.ed25519_verify(pub_k, msg, sig)
  assert !crypto.ed25519_verify(pub_k, "demantoid-tampered-payload".as_bytes, sig)

  bad_sig = sig
  bad_sig[63] = bad_sig[63] ^ 1_u8
  assert !crypto.ed25519_verify(pub_k, msg, bad_sig)

  puts "ED25519_OK"
  0
end
"#,
    );
    assert_eq!(out, "ED25519_OK");
}

#[test]
fn crypto_zeroize_ct_eq_and_rand() {
    let out = build_and_run(
        "crypto_zeroize_rand",
        r#"module CryptoZeroizeRand

import std.crypto
import std.crypto.rand

def main -> Int64
  # ct_eq? and zeroize!
  secret = "super-secret-bytes".as_bytes.to_array
  assert crypto.ct_eq?(secret.as_bytes, "super-secret-bytes".as_bytes)
  assert !crypto.ct_eq?(secret.as_bytes, "super-secret-bytez".as_bytes)
  crypto.zeroize!(mut secret)
  i = 0
  while i < secret.size.to_int
    assert secret[i] == 0_u8
    i += 1
  end

  f32: FixedArray[UInt8, 32] = FixedArray.filled(0xAA_u8)
  crypto.zeroize_fixed32!(mut f32)
  assert f32[0] == 0_u8 && f32[31] == 0_u8

  # CSPRNG
  r1 = rand.csprng_u64
  r2 = rand.csprng_u64
  assert r1 != r2
  bs = rand.csprng_bytes(32)
  assert bs.size == 32_u64
  j = 0
  while j < 50
    v = rand.csprng_range(-5, 5)
    assert v >= -5 && v <= 5
    j += 1
  end

  # Deterministic SplitMix64 Rng, Xoshiro256, and generic shuffle!
  g1 = Rng.seeded(98765_u64)
  g2 = Rng.seeded(98765_u64)
  assert g1.next_u64! == g2.next_u64!

  x1 = Xoshiro256.seeded(42_u64)
  x2 = Xoshiro256.seeded(42_u64)
  assert x1.next_u64! == x2.next_u64!

  deck = [1, 2, 3, 4, 5, 6, 7, 8]
  rand.shuffle!(mut g1, mut deck)
  sum = 0
  k = 0
  while k < deck.size.to_int
    sum += deck[k]
    k += 1
  end
  assert sum == 36

  puts "ZEROIZE_RAND_OK:#{sum}"
  0
end
"#,
    );
    assert_eq!(out, "ZEROIZE_RAND_OK:36");
}

#[test]
fn crypto_encoding_and_uuid() {
    let out = build_and_run(
        "crypto_enc_uuid",
        r#"module CryptoEncUuid

import std.crypto.encoding
import std.crypto.uuid
import std.io.bytes

def main -> Int64
  # Hex
  assert encoding.hex_encode("Hi!".as_bytes) == "486921"
  assert encoding.hex_encode_upper("Hi!".as_bytes) == "486921"
  assert encoding.hex_valid?("deadBEEF") && !encoding.hex_valid?("zz")
  h_dec = encoding.hex_decode("486921") or return 1
  assert bytes.eq?(h_dec.as_bytes, "Hi!".as_bytes)

  # Base64 & Base64URL & Base32 (RFC 4648 vectors)
  assert encoding.base64_encode("foobar".as_bytes) == "Zm9vYmFy"
  b64_dec = encoding.base64_decode_strict("Zm9vYmFy") or return 1
  assert bytes.eq?(b64_dec.as_bytes, "foobar".as_bytes)
  assert encoding.base64_decode_strict("Zm9").err?

  b64u = encoding.base64url_encode("a?b/c+d".as_bytes)
  b64u_dec = encoding.base64url_decode(b64u.as_str) or return 1
  assert bytes.eq?(b64u_dec.as_bytes, "a?b/c+d".as_bytes)

  assert encoding.base32_encode("foobar".as_bytes) == "MZXW6YTBOI======"
  b32_dec = encoding.base32_decode("MZXW6YTBOI======") or return 1
  assert bytes.eq?(b32_dec.as_bytes, "foobar".as_bytes)

  # UUID v4, v5 (RFC 4122 DNS "python.org"), v7 & parser
  u4a = Uuid.v4
  u4b = Uuid.v4
  assert u4a.version == 4 && !u4a.equals?(u4b)
  u4a_p = Uuid.parse(u4a.to_s.as_str) or return 1
  assert u4a_p.equals?(u4a)

  u5 = Uuid.v5(Uuid.namespace_dns, "python.org")
  assert u5.version == 5 && u5.to_s == "886313e1-3b8a-5372-9b90-0c9aee199e5d"

  gen = UuidV7Generator.new
  u7a = gen.next_with_ts!(1700000000000_u64)
  u7b = gen.next_with_ts!(1700000000000_u64)
  assert u7a.version == 7 && (u7a.v7_timestamp_ms ?? 0_u64) == 1700000000000_u64
  assert u7a.compare(u7b) < 0

  puts "ENC_UUID_OK:#{u5.to_s}"
  0
end
"#,
    );
    assert_eq!(out, "ENC_UUID_OK:886313e1-3b8a-5372-9b90-0c9aee199e5d");
}

// ============================================================================
// Section 9: `std.net.*` (6 modules — 100% offline/loopback only!)
// ============================================================================

#[test]
fn net_ip_parsing_v4_v6_cidr_and_socket_addr() {
    let out = build_and_run(
        "net_ip_parse",
        r#"module NetIpParse

import std.net

def main -> Int64
  v4 = Ipv4Addr.parse("192.168.1.42") or return 1
  assert v4.format == "192.168.1.42"
  assert v4.private? && !v4.loopback?
  cidr24 = Ipv4Addr.parse("192.168.1.0") or return 1
  cidr8 = Ipv4Addr.parse("10.0.0.0") or return 1
  assert v4.in_cidr?(cidr24, 24)
  assert !v4.in_cidr?(cidr8, 8)
  assert Ipv4Addr.localhost.loopback?
  assert Ipv4Addr.parse("999.0.0.1").err?

  v6_lo = Ipv6Addr.parse("::1") or return 1
  assert v6_lo.is_loopback? && v6_lo.equals?(Ipv6Addr.localhost)
  v6_doc = Ipv6Addr.parse("2001:db8::1") or return 1
  assert !v6_doc.is_loopback? && !v6_doc.is_unspecified?
  v6_mc = Ipv6Addr.parse("ff02::1") or return 1
  assert v6_mc.is_multicast?

  ip4 = net.parse_ip("127.0.0.1") or return 1
  ip6 = net.parse_ip("::1") or return 1
  assert net.ip_is_v4?(ip4) && net.ip_is_loopback?(ip4)
  assert net.ip_is_v6?(ip6) && net.ip_is_loopback?(ip6)

  sa = SocketAddr.parse("127.0.0.1:8080") or return 1
  assert sa.format == "127.0.0.1:8080"

  puts "NET_IP_OK:#{v4.format}:#{sa.format}"
  0
end
"#,
    );
    assert_eq!(out, "NET_IP_OK:192.168.1.42:127.0.0.1:8080");
}

#[test]
fn net_tcp_loopback_echo_server_and_client_threads() {
    let out = build_and_run(
        "net_tcp_echo",
        r#"module NetTcpEcho

import std.net

def tcp_client(port: Int64) -> String
  s = TcpStream.connect("127.0.0.1", port) or return ""
  _ = s.set_timeouts!(3000, 3000)
  _ = s.set_nodelay!(true)
  assert s.write_all_str!("ping-tcp-loopback").ok?
  _ = s.shutdown!(SHUTDOWN_WRITE)
  resp = s.read_all_str! or return ""
  s.close!
  resp
end

def main -> Int64
  listener = TcpListener.bind("127.0.0.1", 0) or return 1
  port = listener.local_port or return 1
  assert port > 0

  reply = task_scope do |s|
    cli = s.spawn { tcp_client(port) }
    match listener.accept!
    when Ok(pair)
      conn, _peer = pair
      _ = conn.set_timeouts!(3000, 3000)
      match conn.read_all_str!
      when Ok(req)
        assert conn.write_all_str!("echo:#{req}").ok?
        _ = conn.shutdown!(SHUTDOWN_WRITE)
      when Err(_)
        assert false
      end
      conn.close!
    when Err(_)
      assert false
    end
    cli.join
  end
  listener.close!
  assert reply == "echo:ping-tcp-loopback"

  puts "TCP_ECHO_OK:#{reply}"
  0
end
"#,
    );
    assert_eq!(out, "TCP_ECHO_OK:echo:ping-tcp-loopback");
}

#[test]
fn net_udp_loopback_send_and_recv() {
    let out = build_and_run(
        "net_udp_loopback",
        r#"module NetUdpLoopback

import std.net
import std.io.bytes

def main -> Int64
  srv = UdpSocket.bind("127.0.0.1", 0) or return 1
  srv_port = srv.local_port or return 1
  _ = srv.set_timeouts!(3000, 3000)

  cli = UdpSocket.bind("127.0.0.1", 0) or return 1
  cli_port = cli.local_port or return 1
  _ = cli.set_timeouts!(3000, 3000)

  sent = cli.send_to!("udp-hello".as_bytes, "127.0.0.1", srv_port) or return 1
  assert sent == 9

  pkt_pair = srv.recv_from!(128) or return 1
  pkt, _from = pkt_pair
  assert bytes.eq?(pkt.as_bytes, "udp-hello".as_bytes)

  assert srv.send_to!("udp-pong".as_bytes, "127.0.0.1", cli_port).ok?
  reply_pair = cli.recv_from!(128) or return 1
  reply, _from2 = reply_pair
  assert bytes.eq?(reply.as_bytes, "udp-pong".as_bytes)

  cli.close!
  srv.close!

  puts "UDP_OK:#{bytes.to_string(reply.as_bytes)}"
  0
end
"#,
    );
    assert_eq!(out, "UDP_OK:udp-pong");
}

#[test]
fn net_unix_socket_loopback_ipc() {
    let dir = TempDirGuard::new("net_unix_ipc");
    let sock = dir.path().join("echo.sock");
    let sock_str = sock.to_str().unwrap();
    let src = format!(
        r#"module NetUnixIpc

import std.net

def unix_cli(p: StrView) -> String
  c = UnixStream.connect(p) or return ""
  _ = c.set_timeouts!(3000, 3000)
  assert c.write_all!("unix-hi".as_bytes).ok?
  _ = c.shutdown!(SHUTDOWN_WRITE)
  r = c.read_all_str! or return ""
  c.close!
  r
end

def main -> Int64
  sp = "{sock_str}"
  ul = UnixListener.bind(sp) or return 1
  got = task_scope do |s|
    t = s.spawn {{ unix_cli(sp) }}
    match ul.accept!
    when Ok(conn)
      _ = conn.set_timeouts!(3000, 3000)
      match conn.read_all_str!
      when Ok(msg)
        assert conn.write_all!("ack:#{{msg}}".as_bytes).ok?
        _ = conn.shutdown!(SHUTDOWN_WRITE)
      when Err(_)
        assert false
      end
      conn.close!
    when Err(_)
      assert false
    end
    t.join
  end
  ul.close!
  assert got == "ack:unix-hi"

  puts "UNIX_IPC_OK:#{{got}}"
  0
end
"#
    );
    let out = build_and_run("net_unix_ipc", &src);
    assert_eq!(out, "UNIX_IPC_OK:ack:unix-hi");
}

#[test]
fn net_dns_wire_codec_and_tls_record_codec() {
    let out = build_and_run(
        "net_dns_tls_codec",
        r#"module NetDnsTlsCodec

import std.net.dns
import std.net.tls

def main -> Int64
  # Offline RFC 1035 DNS packet build & decode
  pkt = dns.build_query(0xBEEF_u16, "svc.example.local", TYPE_A) or return 1
  hdr = dns.parse_header(pkt) or return 1
  assert hdr.id == 0xBEEF_u16 && !hdr.is_response? && hdr.recursion_desired?
  assert hdr.qdcount == 1_u16 && hdr.ancount == 0_u16
  dn_pair = dns.decode_name(pkt, 12) or return 1
  qname, next_off = dn_pair
  assert qname == "svc.example.local" && next_off + 4 == pkt.size.to_int

  # Offline RFC 8446 TLS record header & SNI extension codec
  assert tls.record_total_size(256) == 261
  rec_bytes = tls.encode_record_header(22_u8, 0x0303_u16, 128_u16) or return 1
  rec = tls.parse_record_header(rec_bytes, 0) or return 1
  assert rec.total_size == 133
  assert rec.content_type_name == "Handshake"
  assert rec.version_name == "TLS 1.2"

  sni = tls.encode_sni_extension("api.local") or return 1
  assert sni.size > 9_u64

  cfg = TlsConfig.default("api.local")
  cfg.with_alpn!("h2")
  assert cfg.valid?

  puts "DNS_TLS_CODEC_OK:#{qname}:#{rec.total_size}"
  0
end
"#,
    );
    assert_eq!(out, "DNS_TLS_CODEC_OK:svc.example.local:133");
}

#[test]
fn net_url_parsing_encoding_and_query_builder() {
    let out = build_and_run(
        "net_url",
        r#"module NetUrl

import std.net.url

def main -> Int64
  u = "https://alice:secret@api.example.local:8443/v1/items?tag=a&tag=b&q=hello+world#top"
  parts = url.parse_strict(u) or return 1
  assert parts.scheme == "https"
  assert parts.path == "/v1/items"
  assert parts.fragment == "top"

  assert url.username(u) == "alice"
  assert url.password(u) == "secret"
  assert url.hostname(u) == "api.example.local"
  assert url.port(u) == 8443
  assert url.effective_port("https://example.local/x") == 443
  assert url.safe_scheme?(u) && !url.safe_scheme?("javascript:alert(1)")

  assert url.normalize_path("/a/b/../c/./d") == "/a/c/d"
  assert url.join("https://example.local/a/b", "c") == "https://example.local/a/c"

  enc = url.encode("hello world/100%")
  assert url.decode(enc.as_str).unwrap_or("") == "hello world/100%"
  assert url.form_decode("hello+world%21").unwrap_or("") == "hello world!"

  qs = url.query(u)
  assert (url.query_get(qs, "q") ?? "") == "hello world"
  tags = url.query_get_all(qs, "tag")
  assert tags.size == 2_u64 && tags[0] == "a" && tags[1] == "b"

  qb = QueryBuilder.new
  qb.add!("k", "v 1")
  qb.add_i64!("page", 2)
  built = qb.build!
  assert built == "k=v%201&page=2"

  puts "URL_OK:#{built}"
  0
end
"#,
    );
    assert_eq!(out, "URL_OK:k=v%201&page=2");
}

#[test]
fn net_http_request_response_chunked_router_and_loopback_server() {
    let out = build_and_run(
        "net_http",
        r#"module NetHttp

import std.net.http

def http_client_get(port: Int64) -> (Int64, String)
  conn = HttpConnection.connect("127.0.0.1", port, 3000) or return (-1, "")
  res = conn.get!("/greet/demantoid") or return (-1, "")
  code = res.status
  body = res.body_str
  conn.close!
  (code, body)
end

def main -> Int64
  # Request & Response parsing
  raw_req = "POST /api/v1/echo?lang=dm HTTP/1.1\r\nHost: localhost\r\nContent-Type: text/plain\r\nContent-Length: 5\r\n\r\nhello"
  req = http.parse_request(raw_req) or return 1
  assert req.method == "POST" && req.path == "/api/v1/echo"
  assert req.query("lang") == "dm" && req.body_str == "hello"

  raw_res = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\n\r\n{\"ok\":true}"
  res = http.parse_response(raw_res) or return 1
  assert res.ok? && res.status == 200 && res.body_str == "{\"ok\":true}"

  # Chunked transfer encoding round-trip
  chunked = http.chunked_encode_sized("hello chunked world", 5)
  assert http.chunked_decode(chunked.as_str).unwrap_or("") == "hello chunked world"

  # Multipart builder & parser
  mb = MultipartBuilder.with_boundary("dm_bound_42")
  mb.field!("title", "demo")
  mb.file!("upload", "note.txt", "text/plain", "file-body")
  mp_bytes = mb.build
  parts = http.parse_multipart(mb.content_type.as_str, mp_bytes.as_bytes) or return 1
  assert parts.size == 2_u64 && parts[0].data_str == "demo" && parts[1].is_file? && parts[1].data_str == "file-body"

  # Loopback HttpServer + HttpRouter + HttpConnection
  router = HttpRouter.new
  router.get!("/greet/:name") do |r|
    HttpResponse.text(200, "hi #{r.param("name")}")
  end

  srv = HttpServer.bind("127.0.0.1", 0) or return 1
  port = srv.local_port or return 1
  srv.set_timeout!(3000)

  code, body = task_scope do |s|
    cli = s.spawn { http_client_get(port) }
    assert srv.serve_one!(router).unwrap_or(false)
    cli.join
  end
  srv.close!
  assert code == 200 && body == "hi demantoid"

  puts "HTTP_OK:#{code}:#{body}"
  0
end
"#,
    );
    assert_eq!(out, "HTTP_OK:200:hi demantoid");
}

#[test]
fn net_ws_handshake_and_frame_encode_decode() {
    let out = build_and_run(
        "net_ws",
        r#"module NetWs

import std.io
import std.net.ws

def main -> Int64
  # RFC 6455 official Sec-WebSocket-Accept vector
  accept = ws.accept_key("dGhlIHNhbXBsZSBub25jZQ==")
  assert accept == "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="

  hreq = ws.handshake_request("localhost:8080", "/ws", "dGhlIHNhbXBsZSBub25jZQ==")
  hres = ws.handshake_response("dGhlIHNhbXBsZSBub25jZQ==")
  assert hreq.as_str.contains?("Upgrade: websocket")
  assert hres.as_str.contains?("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=")

  # Masked text frame encode/decode
  mk = ws.mask_key(0x37_u8, 0xFA_u8, 0x21_u8, 0x3D_u8)
  f_txt = ws.text_frame("Hello WebSocket!", true, mk)
  wire = ws.encode_frame(f_txt) or return 1
  dec_pair = ws.decode_frame(wire, 0) or return 1
  dec, consumed = dec_pair
  assert consumed == wire.size.to_int
  assert dec.opcode == OP_TEXT && dec.fin && dec.masked && dec.payload_str == "Hello WebSocket!"

  # Unmasked close frame via generic Writer/Reader (Cursor)
  f_close = ws.close_frame(CLOSE_NORMAL, "bye", false, WsMaskKey.none)
  cur = Cursor.new
  assert ws.write_frame!(mut cur, f_close).ok?
  cur.rewind!
  dec_close = ws.read_frame!(mut cur) or return 1
  assert dec_close.opcode == OP_CLOSE && dec_close.close_code == 1000

  puts "WS_OK:#{dec.payload_str}:#{dec_close.close_code}"
  0
end
"#,
    );
    assert_eq!(out, "WS_OK:Hello WebSocket!:1000");
}

// ============================================================================
// Section 10: `std.data.*` & `std.math.*` (12 modules)
// ============================================================================

#[test]
fn data_value_arena_dom_operations() {
    let out = build_and_run(
        "data_value_arena",
        r#"module DataValueArena

import std.data.value

def main -> Int64
  arena = ValueArena.new
  root = arena.add_object!
  arena.set_root!(root)

  inner = arena.add_object!
  arr = arena.add_array!
  n1 = arena.add_int!(10)
  n2 = arena.add_int!(20)
  arena.array_push!(arr, n1)
  arena.array_push!(arr, n2)

  s_name = arena.add_str!("demantoid")
  b_ok = arena.add_bool!(true)
  f_pi = arena.add_float!(3.14)
  v_nil = arena.add_null!

  arena.object_set!(inner, "name", s_name)
  arena.object_set!(inner, "nums", arr)
  arena.object_set!(root, "meta", inner)
  arena.object_set!(root, "ok", b_ok)
  arena.object_set!(root, "pi", f_pi)
  arena.object_set!(root, "empty", v_nil)

  assert arena.object_has?(root, "meta")
  empty_id = arena.object_get(root, "empty") or return 1
  assert arena.is_null?(empty_id)
  ok_id = arena.object_get(root, "ok") or return 1
  assert (arena.as_bool(ok_id) ?? false)
  mname_id = arena.path(root, "meta.name") or return 1
  assert (arena.as_str(mname_id) ?? "") == "demantoid"

  nums_id = arena.path(root, "meta.nums") or return 1
  assert arena.array_len(nums_id) == 2
  n1_id = arena.array_at(nums_id, 1) or return 1
  assert (arena.as_int(n1_id) ?? 0) == 20

  puts "VALUE_ARENA_OK:#{arena.size}"
  0
end
"#,
    );
    assert_eq!(out, "VALUE_ARENA_OK:9");
}

#[test]
fn data_json_parse_stringify_escapes_pointer_and_builders() {
    let out = build_and_run(
        "data_json",
        r#"module DataJson

import std.data.json
import std.data.value

def main -> Int64
  raw = "{\"user\":{\"name\":\"Ada \\\"Lovelace\\\"\\n\\u0041\",\"scores\":[10,20,30]},\"active\":true,\"nil\":null}"
  assert json.valid?(raw)
  arena = json.parse(raw) or return 1
  name_id = arena.path(arena.root, "user.name") or return 1
  assert (arena.as_str(name_id) ?? "") == "Ada \"Lovelace\"\nA"
  active_id = arena.path(arena.root, "active") or return 1
  assert (arena.as_bool(active_id) ?? false)
  nil_id = arena.path(arena.root, "nil") or return 1
  assert arena.is_null?(nil_id)

  # Round-trip stringify -> re-parse
  rt = json.stringify(arena)
  arena2 = json.parse(rt.as_str) or return 1
  uname2_id = arena2.path(arena2.root, "user.name") or return 1
  assert (arena2.as_str(uname2_id) ?? "") == "Ada \"Lovelace\"\nA"

  # JSON Pointer (RFC 6901) & minify & pretty
  assert (json.pointer(raw, "/user/scores/1") ?? "") == "20"
  assert !json.pretty(raw, 2).empty?
  assert !json.minify(" { \"a\" : 1 } ").as_str.contains?(" ")

  # Builders
  ab = JsonArrayBuilder.new
  ab.push_i64!(1)
  ab.push_i64!(2)
  jb = JsonBuilder.object
  jb.kv_str!("lang", "dm")
  jb.kv_raw!("xs", ab.finish!.as_str)
  jb.kv_bool!("fast", true)
  built = jb.finish_object!
  assert (json.get_str(built.as_str, "lang") ?? "") == "dm"
  assert (json.get_bool(built.as_str, "fast") ?? false)

  # Invalid JSON returns Err(ParseError)
  assert json.parse("{\"bad\": [1, 2,}").err?

  puts "JSON_OK:#{built}"
  0
end
"#,
    );
    assert_eq!(out, r#"JSON_OK:{"lang":"dm","xs":[1,2],"fast":true}"#);
}

#[test]
fn data_toml_parse_stringify_tables_and_builder() {
    let out = build_and_run(
        "data_toml",
        r#"module DataToml

import std.data.toml
import std.data.value

def main -> Int64
  doc = "title = \"demantoid\"\n\n[server]\nhost = \"127.0.0.1\"\nport = 8080\ntls = true\ntags = [\"fast\", \"safe\"]\n\n[[workers]]\nname = \"w1\"\nthreads = 4\n\n[[workers]]\nname = \"w2\"\nthreads = 8\n"

  arena = toml.parse(doc) or return 1
  t_id = arena.path(arena.root, "title") or return 1
  assert (arena.as_str(t_id) ?? "") == "demantoid"
  sp_id = arena.path(arena.root, "server.port") or return 1
  assert (arena.as_int(sp_id) ?? 0) == 8080
  st_id = arena.path(arena.root, "server.tls") or return 1
  assert (arena.as_bool(st_id) ?? false)
  assert !toml.stringify(arena).empty?

  assert (toml.get_str(doc, "server", "host") ?? "") == "127.0.0.1"
  assert (toml.get_i64(doc, "server", "port") ?? 0) == 8080
  assert (toml.get_bool(doc, "server", "tls") ?? false)
  tags = toml.get_array(doc, "server", "tags")
  assert tags.size == 2_u64 && tags[0] == "fast" && tags[1] == "safe"

  assert toml.array_table_count(doc, "workers") == 2
  assert (toml.array_table_get_str(doc, "workers", 1, "name") ?? "") == "w2"
  assert (toml.array_table_get_i64(doc, "workers", 1, "threads") ?? 0) == 8

  tb = TomlBuilder.new
  tb.table!("pkg")
  tb.set_str!("name", "app")
  tb.set_i64!("ver", 2)
  tb.set_bool!("ok", true)
  built = tb.build!
  assert (toml.get_str(built.as_str, "pkg", "name") ?? "") == "app"

  puts "TOML_OK:#{toml.get_i64(doc, "server", "port") ?? 0}"
  0
end
"#,
    );
    assert_eq!(out, "TOML_OK:8080");
}

#[test]
fn data_yaml_parse_stringify_nested_and_builder() {
    let out = build_and_run(
        "data_yaml",
        r#"module DataYaml

import std.data.yaml
import std.data.value

def main -> Int64
  doc = "app: demantoid\ndatabase:\n  host: localhost\n  port: 5432\n  ssl: true\nitems:\n  - alpha\n  - beta\n  - gamma\n"

  arena = yaml.parse(doc) or return 1
  app_id = arena.path(arena.root, "app") or return 1
  assert (arena.as_str(app_id) ?? "") == "demantoid"
  dp_id = arena.path(arena.root, "database.port") or return 1
  assert (arena.as_int(dp_id) ?? 0) == 5432
  ds_id = arena.path(arena.root, "database.ssl") or return 1
  assert (arena.as_bool(ds_id) ?? false)
  assert !yaml.stringify(arena).empty?

  assert (yaml.get_str(doc, "database", "host") ?? "") == "localhost"
  assert (yaml.get_i64(doc, "database", "port") ?? 0) == 5432
  assert (yaml.get_path(doc, "database.host") ?? "") == "localhost"

  list = yaml.get_list(doc, "items")
  assert list.size == 3_u64 && list[0] == "alpha" && list[2] == "gamma"

  yb = YamlBuilder.new
  yb.kv!("env", "test")
  yb.section!("limits")
  yb.nested_kv!("max", "100")
  built = yb.build!
  assert (yaml.get_str(built.as_str, "limits", "max") ?? "") == "100"

  puts "YAML_OK:#{list.size}"
  0
end
"#,
    );
    assert_eq!(out, "YAML_OK:3");
}

#[test]
fn data_csv_and_envfile_parse_and_build() {
    let out = build_and_run(
        "data_csv_env",
        r##"module DataCsvEnv

import std.data.csv
import std.data.envfile

def main -> Int64
  # RFC 4180 CSV with quoted commas and escaped double quotes
  text = "id,name,score\n1,\"Ada, \"\"The First\"\"\",95\n2,Bob,88\n"
  rows = csv.parse_rows(text) or return 1
  assert rows.size == 3_u64
  assert rows[1][1] == "Ada, \"The First\""
  assert (csv.get_by_header(text, 1, "name") ?? "") == "Bob"
  scores = csv.column_i64(text, "score")
  assert scores.size == 2_u64 && scores[0] == 95 && scores[1] == 88

  cb = CsvBuilder.new
  cb.row!(["k".to_string, "v".to_string])
  cb.row!(["a,b".to_string, "1".to_string])
  built_csv = cb.build!
  assert built_csv.as_str.contains?("\"a,b\",1")

  # dotenv & INI
  env_txt = "# config\nAPP_HOST=127.0.0.1\nAPP_PORT=9000\nENABLE_CACHE=true\n"
  m = envfile.dotenv_parse(env_txt) or return 1
  assert (m.get("APP_HOST".to_string) ?? "") == "127.0.0.1"
  assert (envfile.dotenv_get_i64(env_txt, "APP_PORT") ?? 0) == 9000
  assert envfile.dotenv_get_bool?(env_txt, "ENABLE_CACHE")

  ib = IniBuilder.new
  ib.section!("net")
  ib.set!("host", "localhost")
  ib.set_i64!("port", 443)
  ib.set_bool!("tls", true)
  ini_txt = ib.build!
  assert (envfile.ini_get(ini_txt.as_str, "net", "host") ?? "") == "localhost"
  assert (envfile.ini_get_i64(ini_txt.as_str, "net", "port") ?? 0) == 443
  assert envfile.ini_get_bool?(ini_txt.as_str, "net", "tls")

  puts "CSV_ENV_OK:#{scores[0]}:#{envfile.ini_get_i64(ini_txt.as_str, "net", "port") ?? 0}"
  0
end
"##,
    );
    assert_eq!(out, "CSV_ENV_OK:95:443");
}

#[test]
fn data_sqlite_memory_crud_prepared_stmt_types_and_tx() {
    let out = build_and_run(
        "data_sqlite",
        r#"module DataSqlite

import std.data.sqlite
import std.io.bytes

def main -> Int64
  assert !sqlite.libversion.empty?
  db = SqliteDb.open_memory or return 1
  assert db.open?
  assert db.exec!("CREATE TABLE records (id INTEGER PRIMARY KEY, note TEXT, ratio REAL, raw BLOB)").ok?

  # PreparedStmt with all 5 SqlValue types: Null, Int, Real, Text, Blob
  blob = [0x00_u8, 0xCA_u8, 0xFE_u8, 0xBA_u8, 0xBE_u8]
  stmt = db.prepare("INSERT INTO records (id, note, ratio, raw) VALUES (:id, :note, :ratio, :raw)") or return 1
  assert stmt.bind_named_int!(":id", 1).ok?
  assert stmt.bind_named_null!(":note").ok?
  assert stmt.bind_named_real!(":ratio", 3.5).ok?
  assert stmt.bind_named_blob!(":raw", blob.as_bytes).ok?
  assert stmt.exec_step!.unwrap_or(-1) == 1

  assert stmt.reset!.ok?
  assert stmt.clear_bindings!.ok?
  assert stmt.bind_named_value!(":id", SqlValue::Int(2)).ok?
  assert stmt.bind_named_value!(":note", SqlValue::Text("hello-sql".to_string)).ok?
  assert stmt.bind_named_value!(":ratio", SqlValue::Real(-1.25)).ok?
  assert stmt.bind_named_value!(":raw", SqlValue::Null).ok?
  assert stmt.exec_step!.unwrap_or(-1) == 1
  stmt.close!

  # Transaction rollback leaves count unchanged; commit persists
  tx_rb = db.transaction! or return 1
  assert tx_rb.exec!("INSERT INTO records (id, note, ratio, raw) VALUES (3, 'temp', 0.0, NULL)").ok?
  assert tx_rb.rollback!.ok?

  tx_ok = db.transaction! or return 1
  assert tx_ok.exec!("INSERT INTO records (id, note, ratio, raw) VALUES (4, 'committed', 9.0, NULL)").ok?
  assert tx_ok.commit!.ok?

  # Step through rows via PreparedStmt.step_row!
  sel = db.prepare("SELECT id, note, ratio, raw FROM records ORDER BY id ASC") or return 1
  r1_opt = sel.step_row! or return 1
  r1 = r1_opt or return 1
  assert (r1.get_int(0) ?? 0) == 1
  assert r1.is_null?(1)
  r1_v1 = r1.get(1) or return 1
  match r1_v1
    when SqlValue::Null then assert true
    when _ then assert false
  end
  r1_real = r1.get_real(2) or return 1
  assert r1_real > 3.49 && r1_real < 3.51
  r1_blob = r1.get_blob(3) or return 1
  assert bytes.eq?(r1_blob.as_bytes, blob.as_bytes)

  r2_opt = sel.step_row! or return 1
  r2 = r2_opt or return 1
  r2_note = r2.get_by_name("note") or return 1
  match r2_note
    when SqlValue::Text(s) then assert s == "hello-sql"
    when _ then assert false
  end

  r3_opt = sel.step_row! or return 1
  r3 = r3_opt or return 1
  assert (r3.get_int(0) ?? 0) == 4 && (r3.get_text(1) ?? "") == "committed"
  r4_opt = sel.step_row! or return 1
  assert r4_opt.none?
  sel.close!
  db.close!

  puts "SQLITE_OK:3"
  0
end
"#,
    );
    assert_eq!(out, "SQLITE_OK:3");
}

#[test]
fn math_integer_kernels_number_theory_float_and_complex() {
    let out = build_and_run(
        "math_core_complex",
        r#"module MathCoreComplex

import std.math

def main -> Int64
  assert math.abs_i64(-42) == 42
  assert math.clamp_i64(150, 0, 100) == 100
  assert math.safe_div(20, 4) == 5
  assert math.div_ceil(10, 3) == 4
  assert math.mod_euclid(-1, 5) == 4
  assert math.midpoint(10, 20) == 15
  assert math.saturating_add(Int64::MAX, 10) == Int64::MAX
  assert math.sum_range(1, 100) == 5050

  assert math.gcd(48, 18) == 6 && math.lcm(12, 18) == 36
  assert math.is_prime?(97) && !math.is_prime?(91)
  assert math.factorial(10) == 3628800
  assert math.binomial(10, 3) == 120
  assert math.mod_pow(2, 10, 1000) == 24
  eg = math.ext_gcd(240, 46)
  assert eg.gcd == 2 && 240 * eg.x + 46 * eg.y == 2

  assert math.approx_eq?(math.sin(math.PI / 2.0), 1.0, 0.000001)
  assert math.approx_eq?(math.cos(0.0), 1.0, 0.000001)
  assert math.approx_eq?(math.ln(math.E), 1.0, 0.000001)
  assert math.approx_eq?(math.hypot(3.0, 4.0), 5.0, 0.000001)
  assert math.approx_eq?(math.fma(2.0, 3.0, 4.0), 10.0, 0.000001)

  # Complex Euler identity: e^(i*pi) + 1 == 0
  z1 = Complex.new(re: 3.0, im: 4.0)
  z2 = Complex.new(re: 1.0, im: -2.0)
  assert math.approx_eq?(z1.norm, 5.0, 0.000001)
  assert z1.mul(z2).div(z2).approx_eq?(z1, 0.000001)
  euler = Complex.new(re: 0.0, im: math.PI).exp.add(Complex.one)
  assert euler.approx_eq?(Complex.zero, 0.000001)

  puts "MATH_COMPLEX_OK:#{math.sum_range(1, 100)}:#{math.binomial(10, 3)}"
  0
end
"#,
    );
    assert_eq!(out, "MATH_COMPLEX_OK:5050:120");
}

#[test]
fn math_decimal_exact_base10_and_rounding() {
    let out = build_and_run(
        "math_decimal",
        r#"module MathDecimal

import std.math.decimal

def main -> Int64
  # Exact base-10 arithmetic: 0.1 + 0.2 == 0.3 (ZERO binary float drift!)
  a = Decimal.parse("0.1") or return 1
  b = Decimal.parse("0.2") or return 1
  c = Decimal.parse("0.3") or return 1
  s = a.add(b)
  assert s.equals?(c)
  assert s.format.eq_str?("0.3")

  # Financial invoice calculation
  price = Decimal.from_cents(1999)
  sub = price.mul(Decimal.from_int(3))
  assert sub.format.eq_str?("59.97")
  tax_rate = Decimal.parse("0.0825") or return 1
  tax = sub.mul(tax_rate).round(2)
  assert tax.format.eq_str?("4.95")
  grand = sub.checked_add(tax) or return 1
  assert grand.format.eq_str?("64.92")
  grand_sub = grand.checked_sub(tax) or return 1
  assert grand_sub.equals?(sub)

  # Banker's rounding (round half to even)
  d25 = Decimal.parse("2.5") or return 1
  d35 = Decimal.parse("3.5") or return 1
  assert d25.round_half_even(0).format.eq_str?("2")
  assert d35.round_half_even(0).format.eq_str?("4")

  # Division & division-by-zero rejection
  d_div = Decimal.from_int(10).div(Decimal.from_int(3), 4) or return 1
  assert d_div.format.eq_str?("3.3333")
  assert Decimal.from_int(1).div(Decimal.zero, 2).err?
  assert decimal.transfer_conserved?(1000, 500, 250)

  puts "DECIMAL_OK:0.3:64.92"
  0
end
"#,
    );
    assert_eq!(out, "DECIMAL_OK:0.3:64.92");
}

#[test]
fn math_bigint_512bit_arithmetic_divrem_pow_gcd_modpow() {
    let out = build_and_run(
        "math_bigint",
        r#"module MathBigInt

import std.math.bigint

def main -> Int64
  # 512-bit+ arithmetic via 2^512 and 2^256
  p256 = BigInt.from_i64(2).pow(256)
  assert p256.to_s == "115792089237316195423570985008687907853269984665640564039457584007913129639936"

  p512 = p256.mul(p256)
  assert p512.equals?(BigInt.from_i64(2).pow(512))

  # Add, sub, mul, div_rem on 512-bit operands
  big_parsed = BigInt.parse("1234567890123456789012345678901234567890") or return 1
  big_a = p512.add(big_parsed)
  big_d = p256.add(BigInt.from_i64(97))
  dr = big_a.div_rem(big_d) or return 1
  assert dr.quot.mul(big_d).add(dr.rem).equals?(big_a)
  assert dr.rem.compare(BigInt.zero) >= 0 && dr.rem.compare(big_d) < 0
  assert big_a.sub(big_d).add(big_d).equals?(big_a)

  # GCD on large multiples
  g = p256.mul(BigInt.from_i64(42)).gcd(p256.mul(BigInt.from_i64(30)))
  assert g.equals?(p256.mul(BigInt.from_i64(6)))

  # Modular exponentiation
  mp = BigInt.from_i64(2).mod_pow(BigInt.from_i64(100), BigInt.from_i64(1000000007)) or return 1
  assert mp.to_s == "976371285"
  assert big_a.div_rem(BigInt.zero).err?

  puts "BIGINT_OK:#{mp.to_s}"
  0
end
"#,
    );
    assert_eq!(out, "BIGINT_OK:976371285");
}

#[test]
fn math_stats_welford_summary_regression_and_welch() {
    let out = build_and_run(
        "math_stats",
        r#"module MathStats

import std.math
import std.math.stats

def main -> Int64
  # Welford streaming variance/stddev
  w = WelfordStats.empty
  xs = [2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]
  i = 0
  while i < xs.size.to_int
    w.push!(xs[i])
    i += 1
  end
  assert math.approx_eq?(w.stddev, 2.0, 0.000001)
  assert math.approx_eq?(stats.mean(xs), 5.0, 0.000001)
  assert math.approx_eq?(stats.median(xs), 4.5, 0.000001)

  s5 = stats.summary(xs)
  assert s5.count == 8 && math.approx_eq?(s5.min, 2.0, 0.000001) && math.approx_eq?(s5.max, 9.0, 0.000001)

  # OLS linear regression y = 3x + 2
  rx = [1.0, 2.0, 3.0, 4.0, 5.0]
  ry = [5.0, 8.0, 11.0, 14.0, 17.0]
  fit = stats.linear_regression(rx, ry)
  assert math.approx_eq?(fit.slope, 3.0, 0.000001)
  assert math.approx_eq?(fit.intercept, 2.0, 0.000001)
  assert math.approx_eq?(fit.predict(10.0), 32.0, 0.000001)
  assert math.approx_eq?(stats.pearson_corr(rx, ry), 1.0, 0.000001)

  # Histogram & moving average & Welch t-test
  hist = stats.histogram([0.1, 0.2, 0.6, 0.9], 2)
  assert hist.size == 2_u64 && hist[0] == 2 && hist[1] == 2
  ma = stats.moving_avg([1.0, 2.0, 3.0, 4.0], 2)
  assert ma.size == 3_u64 && math.approx_eq?(ma[0], 1.5, 0.000001)

  wt = stats.t_test_welch([10.0, 11.0, 12.0, 13.0, 14.0], [2.0, 3.0, 4.0, 5.0, 6.0])
  assert math.approx_eq?(wt.mean_diff, 8.0, 0.000001)
  assert math.approx_eq?(stats.normal_cdf(0.0, 0.0, 1.0), 0.5, 0.0001)

  puts "STATS_OK:#{s5.count}"
  0
end
"#,
    );
    assert_eq!(out, "STATS_OK:8");
}

#[test]
fn math_linalg_matrix_lu_qr_cholesky_fft_and_activations() {
    let out = build_and_run(
        "math_linalg",
        r#"module MathLinalg

import std.math
import std.math.linalg

def main -> Int64
  # Vector ops & ML activations
  assert math.approx_eq?(linalg.dot([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0, 0.000001)
  assert math.approx_eq?(linalg.l2_norm([3.0, 4.0]), 5.0, 0.000001)
  assert math.approx_eq?(linalg.cosine_sim([1.0, 0.0], [0.0, 1.0]), 0.0, 0.000001)
  assert math.approx_eq?(linalg.relu(-3.0), 0.0, 0.000001) && math.approx_eq?(linalg.relu(4.0), 4.0, 0.000001)
  assert math.approx_eq?(linalg.sigmoid(0.0), 0.5, 0.000001)
  sm = linalg.softmax([1.0, 2.0, 3.0])
  assert math.approx_eq?(sm[0] + sm[1] + sm[2], 1.0, 0.000001)

  # Matrix LU solve, det, inverse
  a = Matrix.from_data(3, 3, [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0])
  sol = linalg.lu_solve(a, [3.0, 0.0, -1.0]) or return 1
  assert math.approx_eq?(sol[0], 1.0, 0.000001)
  assert math.approx_eq?(sol[1], 2.0, 0.000001)
  assert math.approx_eq?(sol[2], -1.0, 0.000001)

  inv = linalg.inverse(a) or return 1
  prod = a.matmul(inv) or return 1
  assert math.approx_eq?(prod.trace, 3.0, 0.0001)
  assert math.approx_eq?(linalg.det(Matrix.identity(3)), 1.0, 0.000001)

  # QR decomposition: Q * R == A
  qr = linalg.qr_decomp(a) or return 1
  rebuilt = qr.q.matmul(qr.r) or return 1
  assert math.approx_eq?(rebuilt.get(0, 1), 2.0, 0.0001)

  # Cholesky on SPD 2x2 [[4, 2], [2, 3]] -> L * L^T == SPD
  spd = Matrix.from_data(2, 2, [4.0, 2.0, 2.0, 3.0])
  chol = linalg.cholesky(spd) or return 1
  spd_rt = chol.matmul(chol.transpose) or return 1
  assert math.approx_eq?(spd_rt.get(1, 1), 3.0, 0.0001)

  # Radix-2 FFT / IFFT round-trip
  sig = [
    Complex.new(re: 1.0, im: 0.0),
    Complex.new(re: 2.0, im: 0.0),
    Complex.new(re: 3.0, im: 0.0),
    Complex.new(re: 4.0, im: 0.0),
  ]
  freq = linalg.fft(sig)
  back = linalg.ifft(freq)
  assert back[0].approx_eq?(sig[0], 0.00001) && back[3].approx_eq?(sig[3], 0.00001)

  puts "LINALG_OK"
  0
end
"#,
    );
    assert_eq!(out, "LINALG_OK");
}

// ============================================================================
// Section 11: `dm` CLI Subcommands (`parse`, `check`, `verify`, `audit`, `build`, `run`, `test`, `fmt`)
// ============================================================================

#[test]
fn cli_parse_and_fmt_roundtrip_and_errors() {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("cli_parse_fmt");

    let messy = tmp.path().join("messy.dm");
    fs::write(
        &messy,
        "  module MessyCli  \r\n   def add(a: Int64, b: Int64) -> Int64\r\na + b\r\n  end\r\n",
    )
    .unwrap();

    // `dm parse` succeeds on valid syntax
    let p_ok = Command::new(&dm)
        .current_dir(&root)
        .args(["parse", messy.to_str().unwrap()])
        .output()
        .expect("dm parse valid");
    assert!(p_ok.status.success());
    assert!(String::from_utf8_lossy(&p_ok.stdout).contains("module=MessyCli"));

    // `dm fmt --check` fails on messy formatting, `dm fmt` fixes it, then `--check` passes
    let chk1 = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", "--check", messy.to_str().unwrap()])
        .output()
        .expect("dm fmt --check messy");
    assert!(!chk1.status.success(), "messy file must fail fmt --check");

    let fmt_run = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", messy.to_str().unwrap()])
        .output()
        .expect("dm fmt");
    assert!(fmt_run.status.success());

    let chk2 = Command::new(&dm)
        .current_dir(&root)
        .args(["fmt", "--check", messy.to_str().unwrap()])
        .output()
        .expect("dm fmt --check clean");
    assert!(chk2.status.success(), "formatted file must pass fmt --check");

    // `dm parse` fails cleanly on syntax error
    let broken = tmp.path().join("broken.dm");
    fs::write(&broken, "module Broken\ndef f(\n").unwrap();
    let p_err = Command::new(&dm)
        .current_dir(&root)
        .args(["parse", broken.to_str().unwrap()])
        .output()
        .expect("dm parse broken");
    assert!(!p_err.status.success(), "broken syntax must fail dm parse");
}

#[test]
fn cli_check_multi_module_relative_imports_and_type_error() {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("cli_check_multimod");

    let util = tmp.path().join("calc_util.dm");
    let main_dm = tmp.path().join("main.dm");
    fs::write(
        &util,
        r#"module CalcUtil

pub def triple(x: Int64) -> Int64
  x * 3
end
"#,
    )
    .unwrap();
    fs::write(
        &main_dm,
        r#"module AppMain

import calc_util

def main -> Int64
  puts "MULTI_MOD:#{calc_util.triple(14)}"
  0
end
"#,
    )
    .unwrap();

    let chk = Command::new(&dm)
        .current_dir(&root)
        .args(["check", main_dm.to_str().unwrap()])
        .output()
        .expect("dm check multi-module");
    assert!(
        chk.status.success(),
        "dm check multi-module failed:\n{}",
        String::from_utf8_lossy(&chk.stderr)
    );
    assert!(String::from_utf8_lossy(&chk.stdout).contains("imports=1"));

    // Also run via `dm run` to verify multi-module execution
    let run = Command::new(&dm)
        .current_dir(&root)
        .args(["run", main_dm.to_str().unwrap()])
        .output()
        .expect("dm run multi-module");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "MULTI_MOD:42");

    // Type error inside imported module body fails `dm check` on the importing entry file too
    fs::write(
        &util,
        "module CalcUtil\npub def triple(x: Int64) -> Int64\n  \"not_an_int\"\nend\n",
    )
    .unwrap();
    let chk_import_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["check", main_dm.to_str().unwrap()])
        .output()
        .expect("dm check main with broken imported module");
    assert!(
        !chk_import_bad.status.success(),
        "type error in imported module body must fail dm check on entry file"
    );

    // Direct `dm check` on broken module also fails
    let chk_util_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["check", util.to_str().unwrap()])
        .output()
        .expect("dm check broken util");
    assert!(
        !chk_util_bad.status.success(),
        "return type mismatch in module must fail dm check"
    );

    // Restore valid util and verify wrong argument type in main.dm fails `dm check`
    fs::write(
        &util,
        "module CalcUtil\npub def triple(x: Int64) -> Int64\n  x * 3\nend\n",
    )
    .unwrap();
    fs::write(
        &main_dm,
        "module AppMain\nimport calc_util\ndef main -> Int64\n  calc_util.triple(\"wrong_type\")\nend\n",
    )
    .unwrap();
    let chk_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["check", main_dm.to_str().unwrap()])
        .output()
        .expect("dm check wrong arg to imported fn");
    assert!(
        !chk_bad.status.success(),
        "wrong argument type to imported function must fail dm check"
    );
}

#[test]
fn cli_verify_and_audit_subcommands() {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("cli_verify_audit");

    let good = tmp.path().join("verified_good.dm");
    fs::write(
        &good,
        r#"module VerifiedGood

verified total def clamp_nonneg(x: Int64) -> res: Int64
  requires x >= -1000 && x <= 1000
  ensures  res >= 0
  if x < 0
    0
  else
    x
  end
end

def main -> Int64
  clamp_nonneg(-5)
end
"#,
    )
    .unwrap();

    let v_ok = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", good.to_str().unwrap()])
        .output()
        .expect("dm verify good");
    let v_stdout = String::from_utf8_lossy(&v_ok.stdout);
    assert!(
        v_ok.status.success() && v_stdout.contains("verifier=PASS"),
        "dm verify failed:\n{v_stdout}\n{}",
        String::from_utf8_lossy(&v_ok.stderr)
    );

    let a_ok = Command::new(&dm)
        .current_dir(&root)
        .args(["audit", "--json", good.to_str().unwrap()])
        .output()
        .expect("dm audit --json");
    let a_stdout = String::from_utf8_lossy(&a_ok.stdout);
    assert!(
        a_ok.status.success()
            && a_stdout.contains("\"module\": \"VerifiedGood\"")
            && a_stdout.contains("\"verified_fns\": 1")
            && a_stdout.contains("\"total_fns\": 1"),
        "dm audit --json failed:\n{a_stdout}\n{}",
        String::from_utf8_lossy(&a_ok.stderr)
    );

    // False contract rejected by `dm verify`
    let bad = tmp.path().join("verified_bad.dm");
    fs::write(
        &bad,
        r#"module VerifiedBad

verified total def broken(x: Int64) -> res: Int64
  requires x > 0
  ensures  res > x
  x - 1
end
"#,
    )
    .unwrap();
    let v_bad = Command::new(&dm)
        .current_dir(&root)
        .args(["verify", bad.to_str().unwrap()])
        .output()
        .expect("dm verify bad");
    assert!(!v_bad.status.success(), "false contract must fail dm verify");
}

#[test]
fn cli_build_and_direct_binary_execution_with_opt_levels() {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("cli_build_direct");

    let src = tmp.path().join("app.dm");
    let bin = tmp.path().join("app_o2");
    fs::write(
        &src,
        r#"module BuildDirect

import std.os

def main -> Int64
  a = os.args
  if a.size >= 2_u64
    puts "DIRECT_BIN_OK:#{a[1]}"
    0
  else
    puts "MISSING_ARG"
    7
  end
end
"#,
    )
    .unwrap();

    let build = Command::new(&dm)
        .current_dir(&root)
        .args([
            "build",
            "-O2",
            src.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("dm build -O2");
    assert!(
        build.status.success(),
        "dm build -O2 failed:\n{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert!(bin.is_file());

    let run_ok = Command::new(&bin)
        .arg("hello42")
        .output()
        .expect("run compiled binary");
    assert!(run_ok.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_ok.stdout).trim(),
        "DIRECT_BIN_OK:hello42"
    );

    let run_exit7 = Command::new(&bin).output().expect("run binary exit 7");
    assert_eq!(run_exit7.status.code(), Some(7));
}

#[test]
fn cli_test_runner_pass_and_fail_exit_codes() {
    let root = repo_root();
    let dm = dm_bin();
    let tmp = TempDirGuard::new("cli_test_runner");

    let pass_test = tmp.path().join("math_pass_test.dm");
    fs::write(
        &pass_test,
        r#"module MathPassTest

import std.test

def main -> Int64
  test.eq!(6 * 7, 42)
  0
end
"#,
    )
    .unwrap();

    // 1. Only passing test -> exit 0, "1 passed; 0 failed"
    let t_pass = Command::new(&dm)
        .current_dir(&root)
        .args(["test", tmp.path().to_str().unwrap()])
        .output()
        .expect("dm test passing");
    let pass_stdout = String::from_utf8_lossy(&t_pass.stdout);
    assert!(
        t_pass.status.success() && pass_stdout.contains("1 passed; 0 failed"),
        "expected passing dm test:\nstdout:\n{pass_stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&t_pass.stderr)
    );

    // 2. Add failing test -> non-zero exit, "1 passed; 1 failed"
    let fail_test = tmp.path().join("math_fail_test.dm");
    fs::write(
        &fail_test,
        r#"module MathFailTest

import std.test

def main -> Int64
  test.eq!(2 + 2, 5)
  0
end
"#,
    )
    .unwrap();

    let t_fail = Command::new(&dm)
        .current_dir(&root)
        .args(["test", tmp.path().to_str().unwrap()])
        .output()
        .expect("dm test with failing case");
    let fail_stdout = String::from_utf8_lossy(&t_fail.stdout);
    assert!(
        !t_fail.status.success() && fail_stdout.contains("1 passed; 1 failed"),
        "expected failing dm test:\nstdout:\n{fail_stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&t_fail.stderr)
    );

    // 3. Filter to only the passing test -> exit 0
    let t_filt = Command::new(&dm)
        .current_dir(&root)
        .args(["test", tmp.path().to_str().unwrap(), "--filter", "math_pass"])
        .output()
        .expect("dm test --filter");
    let filt_stdout = String::from_utf8_lossy(&t_filt.stdout);
    assert!(
        t_filt.status.success() && filt_stdout.contains("1 passed; 0 failed"),
        "expected filtered dm test pass:\nstdout:\n{filt_stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&t_filt.stderr)
    );
}

#[test]
fn concurrency_alias_locked_take_spawn_and_async_dual_executors_e2e() {
    let out = build_and_run(
        "concurrency_v2_e2e",
        r##"module ConcurrencyV2E2e

import std.prelude
import std.sync.mutex
import std.sync.thread

struct Estado
  procesados: Int64
  ultimo_msg: String
end

#[alias("to_s")]
def saludar(nombre: StrView) -> String
  "hola #{nombre}"
end

impl Estado
  #[alias("summary", "to_s")]
  pub def describe -> String
    "#{@procesados}:#{@ultimo_msg}"
  end
end

async def compute_async(x: UInt64) -> Result[UInt64, String]
  if x == 0
    return Err("zero".to_string)
  end
  Ok(x * 2)
end

async def get_tid -> UInt64
  thread.current_id
end

def main -> Int64
  # 1. #[alias(...)] on top-level fn & impl method
  assert to_s("mundo") == "hola mundo"
  st0 = Estado.new(procesados: 7, ultimo_msg: "ok")
  assert st0.summary == "7:ok" && st0.to_s == "7:ok"

  # 2. Locked[Estado].lock! do |mut e| ... end (no Clone required!)
  caja = Locked[Estado].new(Estado.new(procesados: 0, ultimo_msg: "inicio"))
  task_scope do |s|
    t1 = s.spawn do
      caja.lock! do |mut e|
        e.procesados += 10
        e.ultimo_msg = "t1"
      end
      0
    end
    t2 = s.spawn do
      caja.lock! do |mut e|
        e.procesados += 20
        e.ultimo_msg = "t2"
      end
      0
    end
    _ = t1.join + t2.join
  end
  total = caja.lock! { |e| e.procesados }
  assert total == 30

  # 3. task_scope with explicit `s.spawn(take buf) do |mut b| ... end`
  buf = "base".to_string
  moved_res = task_scope do |s|
    tw = s.spawn(take buf) do |mut b|
      b << "-worker"
      b
    end
    tw.join
  end
  assert moved_res == "base-worker"

  # 4. async def + .wait / .await (concurrent OS threads)
  res1: Result[UInt64, String] = compute_async(21).wait
  val1 = match res1
    when Ok(v) then v
    when Err(_) then 0_u64
  end
  assert val1 == 42_u64

  res_err = compute_async(0).await
  assert res_err.err?

  # Parallel async tasks
  ta = compute_async(10)
  tb = compute_async(15)
  va = match ta.wait
    when Ok(v) then v
    when Err(_) then 0_u64
  end
  vb = match tb.await
    when Ok(v) then v
    when Err(_) then 0_u64
  end
  assert va + vb == 50_u64

  # 5. Dual executors: default/task_scope uses a worker OS thread, io_scope runs cooperatively on main thread!
  main_tid = thread.current_id
  bg_tid = get_tid().wait
  assert bg_tid != main_tid

  coop_tid = io_scope do |io|
    t_io = io.spawn { thread.current_id }
    t_async_io = get_tid()
    id1 = t_io.wait
    id2 = t_async_io.await
    assert id1 == main_tid && id2 == main_tid
    id1
  end
  assert coop_tid == main_tid

  puts "CONCURRENCY_V2_OK:#{total}:#{moved_res}:#{val1}:#{va + vb}"
  0
end
"##,
    );
    assert_eq!(out, "CONCURRENCY_V2_OK:30:base-worker:42:50");
}

#[test]
fn e2e_async_struct_method() {
    let out = build_and_run(
        "async_struct_method",
        r##"module AsyncMethodTest
import std.prelude

struct Multiplier
  factor: Int64
end

impl Multiplier
  pub async def scale(x: Int64) -> Int64
    @factor * x
  end
end

def main -> Int64
  m = Multiplier.new(factor: 7)
  t1 = m.scale(6)
  t2 = m.scale(3)
  sum = t1.await + t2.wait
  assert sum == 63
  puts "ASYNC_METHOD_OK:#{sum}"
  0
end
"##,
    );
    assert_eq!(out, "ASYNC_METHOD_OK:63");
}

#[test]
fn e2e_shared_arc_raii_and_multithreaded() {
    let out = build_and_run(
        "shared_arc_mt",
        r##"module SharedArcTest
import std.prelude
import std.sync.atomic

struct Config
  host: String
  port: Int64
end

struct TrackedResource
  counter: RawPtr
  id: Int64
end

impl Drop for TrackedResource
  def drop!
    _ = Atomic.fetch_add_i64(@counter, @id)
  end
end

def read_port(cfg: Shared[Config]) -> Int64
  cfg.get.port
end

def main -> Int64
  # 1. Scalar Shared[Int64]
  s1 = Shared.new(42)
  assert s1.get == 42
  assert s1.strong_count == 1
  s2 = s1.clone
  assert s1.ptr_eq?(s2)
  assert s1.strong_count == 2

  # 2. Custom Drop inside Shared[T]: must run exactly once when last handle drops
  drops = AtomicI64.new(0)
  if true
    r1 = Shared.new(TrackedResource.new(counter: drops.ptr, id: 77))
    r2 = r1.clone
    assert r1.strong_count == 2
    assert r2.strong_count == 2
  end
  assert drops.load == 77

  # 3. Multithreaded sharing across task_scope
  cfg = Shared.new(Config.new(host: "hyperion.local".to_string, port: 8443))
  total = task_scope do |scope|
    t1 = scope.spawn { read_port(cfg) }
    t2 = scope.spawn { cfg.get.port + cfg.get.host.size }
    t3 = scope.spawn { read_port(cfg) }
    t1.join + t2.join + t3.join
  end
  assert cfg.strong_count == 1
  puts "SHARED_OK:#{s1.get}:#{drops.load}:#{total}"
  0
end
"##,
    );
    assert_eq!(out, "SHARED_OK:42:77:25343");
}

#[test]
fn e2e_shared_negative_no_alloc_and_view_escape() {
    let dir = TempDirGuard::new("shared_neg");
    let f1 = dir.path().join("no_alloc.dm");
    fs::write(
        &f1,
        r##"module SharedNoAlloc
no_alloc
def main -> Int64
  s = Shared.new(10)
  s.get
end
"##,
    )
    .unwrap();
    let out1 = Command::new(dm_bin())
        .arg("check")
        .arg(&f1)
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(!out1.status.success(), "Shared.new must fail in no_alloc");
    let stderr1 = String::from_utf8_lossy(&out1.stderr);
    assert!(
        stderr1.contains("N0001"),
        "expected N0001 in stderr, got:\n{stderr1}"
    );

    let f2 = dir.path().join("view_escape.dm");
    fs::write(
        &f2,
        r##"module SharedViewEscape
def wrap(v: StrView) -> Int64
  s = Shared.new(v)
  s.strong_count
end
"##,
    )
    .unwrap();
    let out2 = Command::new(dm_bin())
        .arg("check")
        .arg(&f2)
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(
        !out2.status.success(),
        "Shared.new(StrView) must fail with M0005"
    );
    let stderr2 = String::from_utf8_lossy(&out2.stderr);
    assert!(
        stderr2.contains("M0005"),
        "expected M0005 in stderr, got:\n{stderr2}"
    );
}

#[test]
fn e2e_git_versioned_deps_lockfile_add_and_update() {
    let dir = TempDirGuard::new("git_deps_semver");
    let lib_repo = dir.path().join("mathlib_repo");
    fs::create_dir_all(lib_repo.join("src")).unwrap();

    // Helper to run git in lib_repo
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .args(args)
            .current_dir(&lib_repo)
            .env("GIT_AUTHOR_NAME", "Demantoid Test")
            .env("GIT_AUTHOR_EMAIL", "test@demantoid.dev")
            .env("GIT_COMMITTER_NAME", "Demantoid Test")
            .env("GIT_COMMITTER_EMAIL", "test@demantoid.dev")
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };

    git(&["init", "--quiet"]);
    fs::write(
        lib_repo.join("src").join("lib.dm"),
        "module MathLib\npub def magic -> Int64 = 100\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "v0.1.0", "--quiet"]);
    git(&["tag", "v0.1.0"]);

    // Add a breaking v0.2.0 tag (should NOT be selected by `^0.1.0`)
    fs::write(
        lib_repo.join("src").join("lib.dm"),
        "module MathLib\npub def magic -> Int64 = 999\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "v0.2.0", "--quiet"]);
    git(&["tag", "v0.2.0"]);

    // Create consumer project
    let app_dir = dir.path().join("my_app");
    fs::create_dir_all(app_dir.join("src")).unwrap();
    fs::write(
        app_dir.join("demantoid.toml"),
        "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\nentry = \"src/main.dm\"\n",
    )
    .unwrap();
    fs::write(
        app_dir.join("src").join("main.dm"),
        "module MyApp\nimport mathlib\ndef main -> Int64\n  puts \"MAGIC=#{mathlib.magic}\"\n  0\nend\n",
    )
    .unwrap();

    // 1. `dm add mathlib --git <local_repo> --version ^0.1.0`
    let add_out = Command::new(dm_bin())
        .args([
            "add",
            "mathlib",
            "--git",
            lib_repo.to_str().unwrap(),
            "--version",
            "^0.1.0",
        ])
        .current_dir(&app_dir)
        .output()
        .expect("dm add");
    assert!(
        add_out.status.success(),
        "dm add failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&add_out.stdout),
        String::from_utf8_lossy(&add_out.stderr)
    );
    let lock_src = fs::read_to_string(app_dir.join("demantoid.lock")).expect("demantoid.lock");
    assert!(lock_src.contains("name = \"mathlib\""), "lockfile:\n{lock_src}");
    assert!(lock_src.contains("tag = \"v0.1.0\""), "lockfile:\n{lock_src}");

    // 2. `dm run` resolves `import mathlib` from `.dm-cache/deps/` and outputs MAGIC=100
    let run1 = Command::new(dm_bin())
        .args(["run"])
        .current_dir(&app_dir)
        .output()
        .expect("dm run");
    assert!(
        run1.status.success(),
        "dm run failed:\nstderr: {}",
        String::from_utf8_lossy(&run1.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run1.stdout).trim(), "MAGIC=100");

    // 3. Publish compatible patch tag `v0.1.2` on v0.1.0 branch and run `dm update`
    git(&["checkout", "-q", "v0.1.0"]);
    fs::write(
        lib_repo.join("src").join("lib.dm"),
        "module MathLib\npub def magic -> Int64 = 102\n",
    )
    .unwrap();
    git(&["add", "."]);
    git(&["commit", "-m", "v0.1.2", "--quiet"]);
    git(&["tag", "v0.1.2"]);

    let upd = Command::new(dm_bin())
        .args(["update"])
        .current_dir(&app_dir)
        .output()
        .expect("dm update");
    assert!(
        upd.status.success(),
        "dm update failed:\nstderr: {}",
        String::from_utf8_lossy(&upd.stderr)
    );
    let lock_src2 = fs::read_to_string(app_dir.join("demantoid.lock")).expect("demantoid.lock 2");
    assert!(lock_src2.contains("tag = \"v0.1.2\""), "lockfile2:\n{lock_src2}");

    // 4. `dm run` invalidates cache automatically and outputs MAGIC=102
    let run2 = Command::new(dm_bin())
        .args(["run"])
        .current_dir(&app_dir)
        .output()
        .expect("dm run 2");
    assert!(
        run2.status.success(),
        "dm run 2 failed:\nstderr: {}",
        String::from_utf8_lossy(&run2.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run2.stdout).trim(), "MAGIC=102");
}

#[test]
fn e2e_io_scope_reactor_fibers_interleaving_timers_and_loopback_tcp() {
    let out = build_and_run(
        "io_scope_reactor_fibers",
        r##"module IoScopeReactorTest
import std.prelude
import std.net
import std.os.time
import std.sync.atomic
import std.sync.thread
import std.sync.reactor

async def timed_worker(ms: Int64, val: Int64) -> Int64
  reactor.io_sleep_ms!(ms)
  val
end

def main -> Int64
  main_tid = thread.current_id

  # 1. True cooperative interleaving on a SINGLE OS thread (impossible if inline/synchronous!)
  step = AtomicI64.new(0)
  seq = AtomicI64.new(0)
  interleaved = io_scope do |io|
    fa = io.spawn do
      assert thread.current_id == main_tid
      # Step 1 -> A runs first
      s1 = seq.fetch_add!(1)
      reactor.io_yield!
      # After yield, B must have incremented step to 1!
      b_ran = step.load
      s2 = seq.fetch_add!(10)
      b_ran + (s1 - s1) + (s2 - s2)
    end
    fb = io.spawn do
      assert thread.current_id == main_tid
      p1 = step.fetch_add!(1)
      reactor.io_yield!
      p2 = seq.fetch_add!(100)
      1 + (p1 - p1) + (p2 - p2)
    end
    fa.await + fb.await
  end
  assert interleaved == 2
  assert seq.load == 111

  # 2. Concurrent timers via reactor: 4 x 40ms tasks must finish well under 150ms (parallel!)
  t0 = Clock.monotonic_ns
  timer_sum = io_scope do |io|
    t1 = timed_worker(40, 10)
    t2 = timed_worker(40, 20)
    t3 = timed_worker(40, 30)
    t4 = timed_worker(40, 40)
    t1.await + t2.await + t3.await + t4.await
  end
  elapsed_ms = (Clock.monotonic_ns - t0) / 1_000_000
  assert timer_sum == 100
  assert elapsed_ms < 145

  # 3. Single-threaded loopback TCP server + client multiplexed via poll(2) inside io_scope!
  listener = TcpListener.bind("127.0.0.1", 0) or return 1
  nb0 = listener.set_nonblocking!(true)
  assert nb0.ok?
  port = listener.local_port or return 2
  lfd = listener.fd

  tcp_ok = io_scope do |io|
    srv = io.spawn do
      assert thread.current_id == main_tid
      ready = reactor.io_wait_readable!(lfd, 2000)
      assert ready
      (conn, _peer) = listener.accept! or return 0
      nb1 = conn.set_nonblocking!(true)
      assert nb1.ok?
      cfd = conn.fd
      assert reactor.io_wait_readable!(cfd, 2000)
      buf = Array[UInt8].new
      n = conn.read!(mut buf, 16) or return 0
      assert n == 4
      assert reactor.io_wait_writable!(cfd, 2000)
      w1 = conn.write_all!("PONG".as_bytes) or return 0
      conn.close!
      1
    end
    cli = io.spawn do
      assert thread.current_id == main_tid
      # Yield once so server registers on poll(2) before client connects
      reactor.io_yield!
      sock = TcpStream.connect("127.0.0.1", port) or return 0
      nb2 = sock.set_nonblocking!(true)
      assert nb2.ok?
      sfd = sock.fd
      assert reactor.io_wait_writable!(sfd, 2000)
      w2 = sock.write_all!("PING".as_bytes) or return 0
      assert reactor.io_wait_readable!(sfd, 2000)
      rbuf = Array[UInt8].new
      rn = sock.read!(mut rbuf, 16) or return 0
      sock.close!
      if rn == 4 && rbuf[0] == 80_u8 && rbuf[1] == 79_u8 && rbuf[2] == 78_u8 && rbuf[3] == 71_u8
        1
      else
        0
      end
    end
    srv.await + cli.await
  end
  listener.close!
  assert tcp_ok == 2

  puts "IO_REACTOR_OK:#{seq.load}:#{timer_sum}:#{tcp_ok}"
  0
end
"##,
    );
    assert_eq!(out, "IO_REACTOR_OK:111:100:2");
}
