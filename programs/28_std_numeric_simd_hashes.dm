# Program 28: Real LLVM SIMD, Bare-Metal Bits/Endian/Checksums/Mem, Exact `no_alloc` Decimal,
# BigInt, Complex, Extended Math, Statistics & SIMD Linear Algebra + Radix-2 FFT
#
# Showcases:
#   - `std.core.simd`: real LLVM hardware SIMD `Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`
#   - `std.core.bits`, `std.core.endian`, `std.core.checksum`, `std.core.mem`:
#     `BitSet256`, PEXT/PDEP, `ByteReader`, CRC32C/CRC64/xxHash64/SipHash-2-4, `PoolStats`/`RingBuf64`
#   - `std.math`: extended math (inverse trig, hyperbolic, hypot, expm1/ln1p, mod_pow, ext_gcd) & `Complex`
#   - `std.math.decimal` (`no_alloc`): exact financial arithmetic with zero binary float drift
#   - `std.math.bigint`: arbitrary-precision 2^128, 50!, multi-limb `div_rem`, `gcd`, `mod_pow`
#   - `std.math.stats`: Welford streaming, weighted mean, skewness, kurtosis, Spearman, normal PDF/CDF, Welch t-test
#   - `std.math.linalg`: SIMD dot/Matrix ops, LU solve, NxN det, inverse, QR, Cholesky & radix-2 FFT/IFFT

module StdNumericSimdHashesSuite

import std.core.simd
import std.core.bits
import std.core.endian
import std.core.checksum
import std.core.mem
import std.math
import std.math.decimal
import std.math.bigint
import std.math.stats
import std.math.linalg

def test_simd
  puts "  [1/8] Testing std.core.simd (real LLVM Vec4f64, Vec4f32, Vec4i32, Vec16u8) ..."

  assert simd.lane_clamp(99_u64, 4_u64) == 3_u64
  assert simd.align4_down(19_u64) == 16_u64
  assert simd.align16_down(35_u64) == 32_u64
  assert simd.chunks4(17_u64) == 4_u64 && simd.chunks16(35_u64) == 2_u64

  # Vec4f64
  a = Vec4f64.from4(1.0, -2.0, 3.0, -4.0)
  b = Vec4f64.splat(2.0)
  s = a.add(b)
  assert math.approx_eq?(s.get(0_u64), 3.0, 0.000001)
  assert math.approx_eq?(s.get(1_u64), 0.0, 0.000001)
  assert math.approx_eq?(s.hsum, 6.0, 0.000001)
  assert math.approx_eq?(a.sub(b).get(0_u64), -1.0, 0.000001)
  assert math.approx_eq?(a.mul(b).get(2_u64), 6.0, 0.000001)
  assert math.approx_eq?(a.fma(b, Vec4f64.splat(10.0)).get(0_u64), 12.0, 0.000001)
  assert math.approx_eq?(a.dot(b), -4.0, 0.000001)
  assert math.approx_eq?(a.dot(a), 30.0, 0.000001)
  assert math.approx_eq?(a.abs.get(3_u64), 4.0, 0.000001)
  assert math.approx_eq?(a.clamp(-1.5, 2.5).get(1_u64), -1.5, 0.000001)
  assert math.approx_eq?(a.min(b).get(2_u64), 2.0, 0.000001)
  assert math.approx_eq?(a.max(b).get(2_u64), 3.0, 0.000001)

  # Vec4f32
  fa = Vec4f32.from4(1.0.to_f32, 2.0.to_f32, 3.0.to_f32, 4.0.to_f32)
  fb = Vec4f32.splat(2.0.to_f32)
  assert math.approx_eq?(fa.add(fb).hsum.to_f64, 18.0, 0.001)
  assert math.approx_eq?(fa.dot(fb).to_f64, 20.0, 0.001)
  assert math.approx_eq?(fa.fma(fb, Vec4f32.splat(1.0.to_f32)).get(3_u64).to_f64, 9.0, 0.001)

  # Vec4i32
  vi1 = Vec4i32.from4(-10_i32, 20_i32, -30_i32, 40_i32)
  vi2 = Vec4i32.splat(5_i32)
  assert vi1.add(vi2).hsum == 40_i32
  assert vi1.sub(vi2).get(0_u64) == -15_i32
  assert vi1.mul(vi2).get(1_u64) == 100_i32
  assert vi1.dot(vi2) == 100_i32

  # Vec16u8
  u1 = Vec16u8.from_bytes("0123456789ABCDEF".as_bytes, 0_u64)
  u2 = Vec16u8.splat(10_u8)
  assert u1.get(0_u64) == 48_u8 && u1.get(15_u64) == 70_u8
  assert u1.add(u2).get(0_u64) == 58_u8 && u1.sub(u2).get(0_u64) == 38_u8
  assert Vec16u8.splat(250_u8).saturating_add(Vec16u8.splat(20_u8)).get(0_u64) == 255_u8
  assert Vec16u8.splat(5_u8).saturating_sub(Vec16u8.splat(20_u8)).get(0_u64) == 0_u8
  assert u1.eq_mask(u1) == 0xFFFF_u16
  assert u2.hsum == 160_u64
  assert Vec16u8.splat(10_u8).sad(Vec16u8.splat(7_u8)) == 48_u64
  assert u1.clamp(50_u8, 60_u8).get(0_u64) == 50_u8 && u1.clamp(50_u8, 60_u8).get(15_u64) == 60_u8

  puts "        PASS"
end

def test_decimal
  puts "  [2/8] Testing std.math.decimal (no_alloc exact financial math) ..."

  d1 = Decimal.parse("0.10") or return
  d2 = Decimal.parse("0.20") or return
  d3 = Decimal.parse("0.30") or return
  sum12 = d1.add(d2)
  assert sum12.equals?(d3) && sum12.format.eq_str?("0.30")

  price = Decimal.from_cents(1999)
  assert price.format.eq_str?("19.99")
  subtotal = price.mul(Decimal.from_int(3))
  assert subtotal.format.eq_str?("59.97")
  tax_rate = Decimal.parse("0.0825") or return
  tax_cents = subtotal.mul(tax_rate).round(2)
  assert tax_cents.format.eq_str?("4.95")
  assert subtotal.add(tax_cents).format.eq_str?("64.92")

  q10_3 = Decimal.from_int(10).div(Decimal.from_int(3), 4) or return
  assert q10_3.format.eq_str?("3.3333")
  q2_3 = Decimal.from_int(2).div(Decimal.from_int(3), 4) or return
  assert q2_3.format.eq_str?("0.6667")
  assert Decimal.from_int(1).div(Decimal.zero, 2).err?

  neg_small = Decimal.parse("-0.05") or return
  assert neg_small.format.eq_str?("-0.05") && neg_small.compare(Decimal.zero) == -1
  d_15 = Decimal.parse("1.5") or return
  d_1500 = Decimal.parse("1.500") or return
  assert d_15.compare(d_1500) == 0
  assert Decimal.parse("12abc").err?

  puts "        PASS"
end

def test_bigint
  puts "  [3/8] Testing std.math.bigint (2^128, 50!, multi-limb div_rem, gcd & mod_pow) ..."

  p128 = BigInt.from_i64(2).pow(128)
  assert p128.to_s == "340282366920938463463374607431768211456"

  fact50 = BigInt.one
  k = 2
  while k <= 50
    fact50 = fact50.mul(BigInt.from_i64(k))
    k += 1
  end
  assert fact50.to_s == "30414093201713378043612608166064768844377641568960512000000000000"

  dr = fact50.div_rem(p128) or return
  assert dr.quot.mul(p128).add(dr.rem).equals?(fact50)
  assert dr.rem.compare(BigInt.zero) >= 0 && dr.rem.compare(p128) < 0

  big_a = BigInt.parse("123456789012345678901234567890") or return
  big_b = BigInt.parse("-98765432109876543210") or return
  s_ab = big_a.add(big_b)
  assert s_ab.to_s == "123456788913580246791358024680"
  assert s_ab.sub(big_b).equals?(big_a)
  assert BigInt.from_i64(Int64::MIN).to_s == "-9223372036854775808"

  g_base = BigInt.parse("99999999999999999999999") or return
  g_res = g_base.mul(BigInt.from_i64(48)).gcd(g_base.mul(BigInt.from_i64(18)))
  assert g_res.equals?(g_base.mul(BigInt.from_i64(6)))

  mp = BigInt.from_i64(2).mod_pow(BigInt.from_i64(100), BigInt.from_i64(1000000007)) or return
  assert mp.to_s == "976371285"
  assert big_a.div_rem(BigInt.zero).err?

  puts "        PASS"
end

def test_math_and_complex
  puts "  [4/8] Testing std.math (Complex, inverse trig, hyperbolic, expm1/ln1p, mod_pow, ext_gcd) ..."

  assert math.approx_eq?(math.asin(0.5), math.PI / 6.0, 0.000001)
  assert math.approx_eq?(math.acos(0.5), math.PI / 3.0, 0.000001)
  assert math.approx_eq?(math.atan(1.0), math.PI / 4.0, 0.000001)
  x = 1.25
  sh = math.sinh(x)
  ch = math.cosh(x)
  assert math.approx_eq?(ch * ch - sh * sh, 1.0, 0.000001)
  assert math.approx_eq?(math.tanh(x), sh / ch, 0.000001)
  assert math.approx_eq?(math.hypot(3.0, 4.0), 5.0, 0.000001)
  assert math.approx_eq?(math.expm1(0.000001), 0.0000010000005, 0.0000000001)
  assert math.approx_eq?(math.ln1p(0.000001), 0.0000009999995, 0.0000000001)
  assert math.trunc(-3.9) == -3.0 && math.copysign(5.0, -2.0) == -5.0
  assert math.approx_eq?(math.fma(2.5, 4.0, 1.5), 11.5, 0.000001)
  assert math.inf?(1.0 / 0.0) && !math.inf?(42.0)
  assert math.mod_pow(3, 1000000006, 1000000007) == 1
  eg = math.ext_gcd(240, 46)
  assert eg.gcd == 2 && 240 * eg.x + 46 * eg.y == 2

  # Complex arithmetic & Euler's identity: exp(i * pi) + 1 == 0
  z1 = Complex.new(re: 3.0, im: 4.0)
  z2 = Complex.new(re: 1.0, im: -2.0)
  assert math.approx_eq?(z1.norm, 5.0, 0.000001)
  prod = z1.mul(z2)
  assert prod.approx_eq?(Complex.new(re: 11.0, im: -2.0), 0.000001)
  assert prod.div(z2).approx_eq?(z1, 0.000001)
  euler = Complex.new(re: 0.0, im: math.PI).exp.add(Complex.one)
  assert euler.approx_eq?(Complex.zero, 0.000001)
  zp = Complex.from_polar(5.0, math.PI / 4.0)
  assert math.approx_eq?(zp.norm, 5.0, 0.000001) && math.approx_eq?(zp.arg, math.PI / 4.0, 0.000001)

  puts "        PASS"
end

def test_checksums_and_hashes
  puts "  [5/8] Testing std.core.checksum (CRC32, CRC32C, CRC64/ECMA, xxHash64, SipHash-2-4) ..."

  digits = "123456789".as_bytes
  assert checksum.crc32c(digits) == 0xE3069283_u32
  assert checksum.crc64_ecma(digits) == 0x6C40DF5F0B497347_u64

  h = Crc32.new
  h.update!("1234".as_bytes)
  h.update!("567".as_bytes)
  h.update!("89".as_bytes)
  assert h.finish == 0xCBF43926_u32 && h.finish == checksum.crc32_ieee(digits)

  assert checksum.xxhash64("".as_bytes, 0_u64) == 0xEF46DB3751D8E999_u64
  assert checksum.xxhash64(digits, 0_u64) == 0x8CB841DB40E6AE83_u64
  long42 = "0123456789abcdef0123456789abcdef0123456789".as_bytes
  assert checksum.xxhash64(long42, 0_u64) == 0xA76190C3ACF08A1C_u64
  assert checksum.xxhash64(long42, 42_u64) == 0xEC3FAFAB8CF27C18_u64

  k0: UInt64 = 0x0706050403020100_u64
  k1: UInt64 = 0x0F0E0D0C0B0A0908_u64
  assert checksum.siphash24("".as_bytes, k0, k1) == 0x726FDB47DD0E0E31_u64
  msg15 = "\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E".as_bytes
  assert checksum.siphash24(msg15, k0, k1) == 0xA129CA6149BE45E5_u64

  puts "        PASS"
end

def test_stats
  puts "  [6/8] Testing std.math.stats (Welford, skewness, kurtosis, Spearman, normal, Welch t-test) ..."

  w = WelfordStats.empty
  w.push!(2.0)
  w.push!(4.0)
  w.push!(4.0)
  w.push!(4.0)
  w.push!(5.0)
  w.push!(5.0)
  w.push!(7.0)
  w.push!(9.0)
  assert math.approx_eq?(w.stddev, 2.0, 0.000001)

  assert math.approx_eq?(stats.weighted_mean([10.0, 20.0, 30.0], [1.0, 2.0, 1.0]), 20.0, 0.000001)
  sym = [1.0, 2.0, 3.0, 4.0, 5.0]
  assert math.approx_eq?(stats.skewness(sym), 0.0, 0.000001)
  assert math.approx_eq?(stats.kurtosis(sym), -1.3, 0.000001)
  assert math.approx_eq?(stats.spearman_corr(sym, [1.0, 8.0, 27.0, 64.0, 125.0]), 1.0, 0.000001)
  assert math.approx_eq?(stats.normal_pdf(0.0, 0.0, 1.0), 0.39894228, 0.000001)
  assert math.approx_eq?(stats.normal_cdf(1.959964, 0.0, 1.0), 0.975, 0.00001)

  wt = stats.t_test_welch([10.0, 11.0, 12.0, 13.0, 14.0], [2.0, 3.0, 4.0, 5.0, 6.0])
  assert math.approx_eq?(wt.mean_diff, 8.0, 0.000001)
  assert math.approx_eq?(wt.t_stat, 8.0, 0.000001)

  puts "        PASS"
end

def test_linalg_and_fft
  puts "  [7/8] Testing std.math.linalg (SIMD dot/Matrix, LU, det, inverse, QR, Cholesky & FFT/IFFT) ..."

  assert math.approx_eq?(linalg.dot([1.0, 2.0, 3.0, 4.0, 5.0], [2.0, 3.0, 4.0, 5.0, 6.0]), 70.0, 0.000001)

  a3 = Matrix.from_data(3, 3, [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0])
  sol3 = linalg.lu_solve(a3, [3.0, 0.0, -1.0]) or return
  assert math.approx_eq?(sol3[0], 1.0, 0.000001)
  assert math.approx_eq?(sol3[1], 2.0, 0.000001)
  assert math.approx_eq?(sol3[2], -1.0, 0.000001)

  sing = Matrix.from_data(2, 2, [1.0, 2.0, 2.0, 4.0])
  assert linalg.lu_solve(sing, [3.0, 6.0]).err? && linalg.inverse(sing).err?

  m4 = Matrix.from_data(4, 4, [
      1.0, 2.0, 3.0, 4.0,
      2.0, 5.0, 7.0, 3.0,
      4.0, 10.0, 14.0, 7.0,
      3.0, 4.0, 2.0, 1.0
  ])
  assert math.approx_eq?(linalg.det(m4), 5.0, 0.000001)
  inv4 = linalg.inverse(m4) or return
  prod4 = linalg.matmul(m4, inv4) or return
  r = 0
  while r < 4
    c = 0
    while c < 4
      expected = if r == c then 1.0 else 0.0 end
      assert math.approx_eq?(prod4.get(r, c), expected, 0.000001)
      c += 1
    end
    r += 1
  end

  # QR decomposition: Q * R == A and Q^T * Q == I
  qr = linalg.qr_decomp(a3) or return
  qr_prod = linalg.matmul(qr.q, qr.r) or return
  qt_q = linalg.matmul(qr.q.transpose, qr.q) or return
  r = 0
  while r < 3
    c = 0
    while c < 3
      assert math.approx_eq?(qr_prod.get(r, c), a3.get(r, c), 0.000001)
      assert math.approx_eq?(qt_q.get(r, c), if r == c then 1.0 else 0.0 end, 0.000001)
      c += 1
    end
    r += 1
  end

  # Cholesky: SPD A == L * L^T
  spd = Matrix.from_data(3, 3, [4.0, 12.0, -16.0, 12.0, 37.0, -43.0, -16.0, -43.0, 98.0])
  chol = linalg.cholesky(spd) or return
  recon = linalg.matmul(chol, chol.transpose) or return
  assert math.approx_eq?(recon.get(2, 2), 98.0, 0.000001)
  assert linalg.cholesky(Matrix.from_data(2, 2, [1.0, 0.0, 0.0, -1.0])).err?

  # Radix-2 FFT + IFFT round-trip on 8-sample signal (DC + cos(2*pi*k/8))
  sig = Array[Complex].with_capacity(8_u64)
  k = 0
  while k < 8
    ang = 2.0 * math.PI * k.to_f64 / 8.0
    sig.push!(Complex.new(re: 1.0 + math.cos(ang), im: 0.0))
    k += 1
  end
  spec = linalg.fft(sig)
  assert spec[0].approx_eq?(Complex.new(re: 8.0, im: 0.0), 0.000001)
  assert spec[1].approx_eq?(Complex.new(re: 4.0, im: 0.0), 0.000001)
  assert spec[2].approx_eq?(Complex.zero, 0.000001)
  assert spec[7].approx_eq?(Complex.new(re: 4.0, im: 0.0), 0.000001)
  recovered = linalg.ifft(spec)
  k = 0
  while k < 8
    assert recovered[k].approx_eq?(sig[k], 0.000001)
    k += 1
  end

  puts "        PASS"
end

def test_core_bits_endian_mem
  puts "  [8/8] Testing std.core.bits, std.core.endian & std.core.mem ..."

  mut raw_s = String.with_capacity(12)
  raw_s.push_byte!(0xFF_u8)
  raw_s.push_byte!(0xFF_u8)
  raw_s.push_byte!(0xFF_u8)
  raw_s.push_byte!(0xFF_u8)
  raw_s.push_byte!(0x80_u8)
  raw_s.push_byte!(0x00_u8)
  raw_s.push_byte!(0x00_u8)
  raw_s.push_byte!(0x00_u8)
  raw_s.push_byte!(0xAC_u8)
  raw_s.push_byte!(0x02_u8)
  raw = raw_s.as_bytes
  assert endian.read_le_i32(raw, 0_u64) == -1_i32
  assert endian.read_be_i32(raw, 4_u64).to_i64 == -2147483648

  rd = ByteReader.from_bytes(raw)
  assert rd.peek_u8 == 0xFF_u8 && rd.seek!(8_u64) && !rd.seek!(99_u64)
  assert rd.read_varint! == 300_u64 && rd.eof?

  # BitSet256 + reverse64 + PEXT/PDEP
  b1 = BitSet256.new
  b1.set!(5_u64)
  b1.set!(130_u64)
  b1.toggle!(5_u64)
  assert !b1.has?(5_u64)
  b1.toggle!(5_u64)
  b2 = BitSet256.new
  b2.set!(130_u64)
  b2.set!(250_u64)
  assert b1.union(b2).count == 3_u64 && b1.intersect(b2).count == 1_u64

  assert bits.reverse64(0x0000000000000001_u64) == 0x8000000000000000_u64
  mask: UInt64 = 0x0F0F0F0F0000FFFF_u64
  src: UInt64 = 0x123456789ABCDEF0_u64
  assert bits.deposit_u64(bits.extract_u64(src, mask), mask) == (src & mask)

  ps = PoolStats.from_counts(25_u64, 100_u64, 40_u64, 15_u64)
  assert ps.utilization_pct == 25 && ps.free_pct == 75
  assert mem.gb(2_u64) == 2147483648_u64 && mem.aligned?(4096_u64, 64_u64)

  puts "        PASS"
end

def main -> Int64
  puts "=== Program 28: std.core (SIMD/Bits/Endian/Checksum/Mem) & std.math (Decimal/BigInt/Stats/LinAlg+FFT) ==="
  test_simd
  test_decimal
  test_bigint
  test_math_and_complex
  test_checksums_and_hashes
  test_stats
  test_linalg_and_fft
  test_core_bits_endian_mem
  puts "ALL PROGRAM 28 (SIMD / NUMERIC / HASHES / LINALG / FFT) TESTS PASSED!"
  0
end
