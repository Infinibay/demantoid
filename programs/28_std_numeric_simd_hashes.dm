# Program 28: Domain 9 — Numeric Computing, Portable SIMD, Exact Decimal, BigInt,
# Complex/FFT, Modern Hashes (CRC32C/xxHash64/SipHash-2-4/CRC64), Extended Math,
# Statistical Distributions, Linear Algebra Decompositions & Low-Level Upgrades.

module StdNumericSimdHashesSuite

import std.simd
import std.decimal
import std.bigint
import std.complex
import std.checksum
import std.math
import std.stats
import std.linalg
import std.endian
import std.bits
import std.pool
import std.region

def test_simd
  puts "[1/9] Testing std.simd (Vec4f64, Vec4i64, Vec8i32, Vec16u8) ..."

  # Verified lane & alignment kernels
  assert simd_lane_valid?(3_u64, 4_u64)
  assert !simd_lane_valid?(4_u64, 4_u64)
  assert simd_lane_clamp(99_u64, 4_u64) == 3_u64
  assert simd_vec_chunks(17_u64, 4_u64) == 4_u64
  assert simd_vec_tail(17_u64, 4_u64) == 1_u64
  assert simd_aligned_len(17_u64, 4_u64) == 16_u64
  assert simd_align4_down(19_u64) == 16_u64
  assert simd_align16_down(35_u64) == 32_u64

  # Vec4f64
  a = Vec4f64.from4(1.0, -2.0, 3.0, -4.0)
  b = Vec4f64.splat(2.0)
  s = a.add(b)
  assert approx_eq?(s.get(0_u64), 3.0, 0.000001)
  assert approx_eq?(s.get(1_u64), 0.0, 0.000001)
  assert approx_eq?(s.get(2_u64), 5.0, 0.000001)
  assert approx_eq?(s.get(3_u64), -2.0, 0.000001)
  assert approx_eq?(s.hsum, 6.0, 0.000001)

  d = a.sub(b)
  assert approx_eq?(d.get(0_u64), -1.0, 0.000001)
  p = a.mul(b)
  assert approx_eq?(p.get(2_u64), 6.0, 0.000001)
  f = a.fma(b, Vec4f64.splat(10.0))
  assert approx_eq?(f.get(0_u64), 12.0, 0.000001)
  assert approx_eq?(f.get(3_u64), 2.0, 0.000001)
  assert approx_eq?(a.dot(b), -4.0, 0.000001)
  assert approx_eq?(simd_vec4f64_dot(a, a), 30.0, 0.000001)

  aa = a.abs
  assert approx_eq?(aa.get(1_u64), 2.0, 0.000001)
  assert approx_eq?(aa.get(3_u64), 4.0, 0.000001)
  cl = a.clamp(-1.5, 2.5)
  assert approx_eq?(cl.get(1_u64), -1.5, 0.000001)
  assert approx_eq?(cl.get(2_u64), 2.5, 0.000001)
  mn = a.min(b)
  mx = a.max(b)
  assert approx_eq?(mn.get(2_u64), 2.0, 0.000001)
  assert approx_eq?(mx.get(2_u64), 3.0, 0.000001)

  # Vec4i64
  vi1 = Vec4i64.from4(-10, 20, -30, 40)
  vi2 = Vec4i64.splat(5)
  assert vi1.add(vi2).hsum == 40
  assert vi1.sub(vi2).get(0_u64) == -15
  assert vi1.mul(vi2).get(1_u64) == 100
  assert vi1.fma(vi2, Vec4i64.splat(1)).get(3_u64) == 201
  assert vi1.dot(vi2) == 100
  assert vi1.abs.hsum == 100
  assert vi1.clamp(-15, 25).get(2_u64) == -15
  assert vi1.clamp(-15, 25).get(3_u64) == 25
  assert vi1.min(vi2).get(1_u64) == 5
  assert vi1.max(vi2).get(0_u64) == 5

  # Vec8i32
  v8a = Vec8i32.from8(1_i32, -2_i32, 3_i32, -4_i32, 5_i32, -6_i32, 7_i32, -8_i32)
  v8b = Vec8i32.splat(3_i32)
  assert v8a.hsum == -4
  assert v8a.abs.hsum == 36
  assert v8a.dot(v8b) == -12
  assert v8a.add(v8b).get(0_u64) == 4_i32
  assert v8a.sub(v8b).get(0_u64) == -2_i32
  assert v8a.mul(v8b).get(4_u64) == 15_i32
  assert v8a.fma(v8b, Vec8i32.splat(2_i32)).get(4_u64) == 17_i32
  assert v8a.clamp(-3_i32, 4_i32).get(7_u64) == -3_i32
  assert v8a.clamp(-3_i32, 4_i32).get(6_u64) == 4_i32
  assert v8a.min(v8b).get(6_u64) == 3_i32
  assert v8a.max(v8b).get(1_u64) == 3_i32

  # Vec16u8
  u1 = Vec16u8.from_bytes("0123456789ABCDEF".bytes, 0_u64)
  u2 = Vec16u8.splat(10_u8)
  assert u1.get(0_u64) == 48_u8
  assert u1.get(15_u64) == 70_u8
  assert u1.add(u2).get(0_u64) == 58_u8
  assert u1.sub(u2).get(0_u64) == 38_u8
  assert Vec16u8.splat(250_u8).saturating_add(Vec16u8.splat(20_u8)).get(0_u64) == 255_u8
  assert Vec16u8.splat(5_u8).saturating_sub(Vec16u8.splat(20_u8)).get(0_u64) == 0_u8
  assert u1.eq_mask(u1) == 0xFFFF_u16
  assert u2.hsum == 160_u64
  assert u2.dot(Vec16u8.splat(2_u8)) == 320_u64
  assert simd_vec16u8_sad(Vec16u8.splat(10_u8), Vec16u8.splat(7_u8)) == 48_u64
  assert u1.clamp(50_u8, 60_u8).get(0_u64) == 50_u8
  assert u1.clamp(50_u8, 60_u8).get(15_u64) == 60_u8

  puts "      std.simd PASS"
end

def test_decimal
  puts "[2/9] Testing std.decimal (exact financial math, parsing, formatting) ..."

  # Verified Lean 4 kernels
  assert dec_clamp_scale(-3) == 0
  assert dec_clamp_scale(15) == 9
  assert dec_pow10(0) == 1
  assert dec_pow10(2) == 100
  assert dec_pow10(9) == 1000000000
  assert dec_round_half_up_pos(125, 10) == 13
  assert dec_round_cents_from_milli(125) == 13
  assert dec_transfer_conserved?(10000, 5000, 2345)
  assert dec_split_remainder(1000, 333) == 667

  # Exact 0.10 + 0.20 == 0.30 (zero binary floating-point drift!)
  d1 = dec_parse("0.10").unwrap
  d2 = dec_parse("0.20").unwrap
  d3 = dec_parse("0.30").unwrap
  sum12 = dec_add(d1, d2)
  assert dec_eq?(sum12, d3)
  assert dec_format(sum12).eq_str?("0.30")

  # Mixed scales, subtraction, multiplication, division & rounding
  price = dec_from_cents(1999)
  assert dec_format(price).eq_str?("19.99")
  qty = dec_from_int(3)
  subtotal = dec_mul(price, qty)
  assert dec_format(subtotal).eq_str?("59.97")
  tax_rate = dec_parse("0.0825").unwrap
  tax_raw = dec_mul(subtotal, tax_rate)
  tax_cents = dec_round(tax_raw, 2)
  # 59.97 * 0.0825 = 4.947525 -> rounds half-up to 4.95
  assert dec_format(tax_cents).eq_str?("4.95")
  total = dec_add(subtotal, tax_cents)
  assert dec_format(total).eq_str?("64.92")

  # Exact division & error on divide-by-zero
  q1 = dec_div(dec_from_int(10), dec_from_int(3), 4).unwrap
  assert dec_format(q1).eq_str?("3.3333")
  q2 = dec_div(dec_from_int(2), dec_from_int(3), 4).unwrap
  assert dec_format(q2).eq_str?("0.6667")
  assert dec_div(dec_from_int(1), dec_zero, 2).err?

  # Negative values & leading-zero formatting
  neg_small = dec_parse("-0.05").unwrap
  assert dec_format(neg_small).eq_str?("-0.05")
  assert dec_cmp(neg_small, dec_zero) == -1
  assert dec_cmp(dec_parse("1.5").unwrap, dec_parse("1.500").unwrap) == 0
  assert dec_eq?(dec_sub(d3, d1), d2)

  # Parse rejection tests
  assert dec_parse("").err?
  assert dec_parse("1.2.3").err?
  assert dec_parse("12abc").err?

  puts "      std.decimal PASS"
end

def test_bigint
  puts "[3/9] Testing std.bigint (2^128, 50!, multi-limb div_rem, gcd) ..."

  # Verified limb carry/borrow kernels
  assert bigint_limb_add_digit(999999999_u64, 5_u64, 1_u64) == 5_u64
  assert bigint_limb_add_carry(999999999_u64, 5_u64, 1_u64) == 1_u64
  assert bigint_limb_sub_digit(0_u64, 1_u64, 0_u64) == 999999999_u64
  assert bigint_limb_sub_borrow(0_u64, 1_u64, 0_u64) == 1_u64
  assert bigint_limb_mul_lo(123456_u64, 789_u64, 5_u64) == 97406789_u64

  # 2^128 exact decimal representation
  two = bigint_from_i64(2)
  p128 = bigint_pow(two, 128)
  assert bigint_to_string(p128) == "340282366920938463463374607431768211456"

  # 50! exact 65-digit factorial
  fact50 = bigint_from_i64(1)
  k = 2
  while k <= 50
    fact50 = bigint_mul(fact50, bigint_from_i64(k))
    k += 1
  end
  assert bigint_to_string(fact50) == "30414093201713378043612608166064768844377641568960512000000000000"

  # Multi-limb division: 50! / 2^128 -> check exact identity a == q * b + r and 0 <= r < b
  dr = bigint_div_rem(fact50, p128).unwrap
  reconstructed = bigint_add(bigint_mul(dr.quot, p128), dr.rem)
  assert bigint_eq?(reconstructed, fact50)
  assert bigint_cmp(dr.rem, bigint_zero) >= 0
  assert bigint_cmp(dr.rem, p128) < 0

  # Parse, signed arithmetic, Int64::MIN, GCD, div-by-zero
  big_a = bigint_parse("123456789012345678901234567890").unwrap
  big_b = bigint_parse("-98765432109876543210").unwrap
  s_ab = bigint_add(big_a, big_b)
  assert bigint_to_string(s_ab) == "123456788913580246791358024680"
  assert bigint_eq?(bigint_sub(s_ab, big_b), big_a)
  assert bigint_to_string(bigint_from_i64(Int64::MIN)) == "-9223372036854775808"

  # GCD of huge multiples
  g_base = bigint_parse("99999999999999999999999").unwrap
  g1 = bigint_mul(g_base, bigint_from_i64(48))
  g2 = bigint_mul(g_base, bigint_from_i64(18))
  g_res = bigint_gcd(g1, g2)
  assert bigint_eq?(g_res, bigint_mul(g_base, bigint_from_i64(6)))

  assert bigint_div_rem(big_a, bigint_zero).err?
  assert bigint_parse("12x34").err?

  puts "      std.bigint PASS"
end

def test_complex_and_fft
  puts "[4/9] Testing std.complex & radix-2 FFT/IFFT ..."

  # Verified complex/FFT kernels
  assert cplx_butterfly_valid?(2_u64, 4_u64, 8_u64)
  assert !cplx_butterfly_valid?(5_u64, 4_u64, 8_u64)
  assert cplx_stride_stages(16_u64) == 8_u64
  assert cplx_quadrant_sign(2) == 1
  assert cplx_quadrant_sign(3) == -1

  z1 = cplx_new(3.0, 4.0)
  z2 = cplx_new(1.0, -2.0)
  assert approx_eq?(z1.norm_sq, 25.0, 0.000001)
  assert approx_eq?(z1.norm, 5.0, 0.000001)
  assert cplx_add(z1, z2).approx_eq?(cplx_new(4.0, 2.0), 0.000001)
  assert cplx_sub(z1, z2).approx_eq?(cplx_new(2.0, 6.0), 0.000001)
  # (3+4i)*(1-2i) = 11 - 2i
  prod = cplx_mul(z1, z2)
  assert prod.approx_eq?(cplx_new(11.0, -2.0), 0.000001)
  assert cplx_div(prod, z2).approx_eq?(z1, 0.000001)
  assert z1.conj.approx_eq?(cplx_new(3.0, -4.0), 0.000001)

  # Euler's identity: exp(i * pi) + 1 == 0
  euler = cplx_exp(cplx_new(0.0, math_pi)).add(Complex.one)
  assert euler.approx_eq?(Complex.zero, 0.000001)

  # Polar round-trip
  zp = Complex.from_polar(5.0, math_pi / 4.0)
  assert approx_eq?(zp.norm, 5.0, 0.000001)
  assert approx_eq?(zp.arg, math_pi / 4.0, 0.000001)

  # Radix-2 FFT + IFFT round-trip on 8-sample signal (DC + cos(2*pi*k/8))
  sig = Array[Complex].with_capacity(8_u64)
  k = 0
  while k < 8
    ang = 2.0 * math_pi * k.to_f64 / 8.0
    sig.push!(cplx_new(1.0 + Math.cos(ang), 0.0))
    k += 1
  end
  spec = cplx_fft(sig)
  assert spec.size.to_int == 8
  # DC bin = 8, bin 1 and bin 7 = 4, other bins = 0
  assert spec[0].approx_eq?(cplx_new(8.0, 0.0), 0.000001)
  assert spec[1].approx_eq?(cplx_new(4.0, 0.0), 0.000001)
  assert spec[2].approx_eq?(Complex.zero, 0.000001)
  assert spec[7].approx_eq?(cplx_new(4.0, 0.0), 0.000001)

  recovered = cplx_ifft(spec)
  k = 0
  while k < 8
    assert recovered[k].approx_eq?(sig[k], 0.000001)
    k += 1
  end

  puts "      std.complex + FFT PASS"
end

def test_checksums_and_hashes
  puts "[5/9] Testing std.checksum (CRC32C, xxHash64, SipHash-2-4, CRC64/ECMA, Crc32Hasher) ..."

  digits = "123456789".bytes
  # Official Castagnoli CRC32C check vector
  assert crc32c(digits) == 0xE3069283_u32
  assert crc32c("".bytes) == 0_u32

  # Exercise >= 256-byte fast table path for CRC32C vs streaming / small path consistency
  big_buf = StringBuf.with_capacity(300_u64)
  i = 0
  while i < 300
    big_buf.push_byte!((65 + (i % 26)).to_u8)
    i += 1
  end
  big_s = big_buf.freeze
  assert crc32c(big_s.bytes) != 0_u32

  # Official CRC-64/ECMA-182 check vector
  assert crc64_ecma(digits) == 0x6C40DF5F0B497347_u64

  # Streaming Crc32Hasher matches one-shot crc32_ieee across arbitrary chunk splits
  h = Crc32Hasher.new
  h.update!("1234".bytes)
  h.update!("567".bytes)
  h.update!("89".bytes)
  assert h.finish == 0xCBF43926_u32
  assert h.finish == crc32_ieee(digits)
  h.reset!
  h.update!(big_s.bytes)
  assert h.finish == crc32_ieee(big_s.bytes)

  # Official xxHash64 test vectors (short, medium, and 42-byte 4-stripe path)
  assert xxhash64("".bytes, 0_u64) == 0xEF46DB3751D8E999_u64
  assert xxhash64(digits, 0_u64) == 0x8CB841DB40E6AE83_u64
  long42 = "0123456789abcdef0123456789abcdef0123456789".bytes
  assert xxhash64(long42, 0_u64) == 0xA76190C3ACF08A1C_u64
  assert xxhash64(long42, 42_u64) == 0xEC3FAFAB8CF27C18_u64

  # Official SipHash-2-4 test vectors (Aumasson & Bernstein)
  k0: UInt64 = 0x0706050403020100_u64
  k1: UInt64 = 0x0F0E0D0C0B0A0908_u64
  assert siphash24("".bytes, k0, k1) == 0x726FDB47DD0E0E31_u64
  msg15 = "\x00\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D\x0E".bytes
  assert siphash24(msg15, k0, k1) == 0xA129CA6149BE45E5_u64

  puts "      std.checksum PASS"
end

def test_math_ext
  puts "[6/9] Testing std.math upgrades (inverse trig, hyperbolic, hypot, expm1/ln1p, mod_pow, ext_gcd) ..."

  assert approx_eq?(asin_f64(0.5), math_pi / 6.0, 0.000001)
  assert approx_eq?(asin_f64(1.0), math_pi / 2.0, 0.000001)
  assert approx_eq?(acos_f64(0.5), math_pi / 3.0, 0.000001)
  assert approx_eq?(acos_f64(-1.0), math_pi, 0.000001)
  assert approx_eq?(atan_f64(1.0), math_pi / 4.0, 0.000001)

  # Hyperbolic identity: cosh^2(x) - sinh^2(x) == 1
  x = 1.25
  sh = sinh_f64(x)
  ch = cosh_f64(x)
  assert approx_eq?(ch * ch - sh * sh, 1.0, 0.000001)
  assert approx_eq?(tanh_f64(x), sh / ch, 0.000001)
  assert approx_eq?(tanh_f64(50.0), 1.0, 0.000001)

  assert approx_eq?(hypot_f64(3.0, 4.0), 5.0, 0.000001)
  assert approx_eq?(expm1_f64(0.000001), 0.0000010000005, 0.0000000001)
  assert approx_eq?(ln1p_f64(0.000001), 0.0000009999995, 0.0000000001)
  assert trunc_f64(3.9) == 3.0
  assert trunc_f64(-3.9) == -3.0
  assert copysign_f64(5.0, -2.0) == -5.0
  assert copysign_f64(-5.0, 2.0) == 5.0
  assert approx_eq?(fma_f64(2.5, 4.0, 1.5), 11.5, 0.000001)
  assert !is_inf?(42.0)
  assert is_inf?(1.0 / 0.0)
  assert !is_inf?(Math.sqrt(-1.0))

  # Modular exponentiation (Fermat's little theorem & RSA-style check)
  assert math_mod_pow(2, 10, 1000) == 24
  assert math_mod_pow(3, 1000000006, 1000000007) == 1

  # Extended GCD: a*x + b*y == gcd(a, b)
  eg = math_ext_gcd(240, 46)
  assert eg.gcd == 2
  assert 240 * eg.x + 46 * eg.y == 2

  puts "      std.math upgrades PASS"
end

def test_stats_ext
  puts "[7/9] Testing std.stats upgrades (skewness, kurtosis, spearman, normal pdf/cdf, Welch t-test) ..."

  # Weighted mean
  wm = stat_weighted_mean([10.0, 20.0, 30.0], [1.0, 2.0, 1.0])
  assert approx_eq?(wm, 20.0, 0.000001)

  # Symmetric distribution -> skewness == 0
  sym = [1.0, 2.0, 3.0, 4.0, 5.0]
  assert approx_eq?(stat_skewness(sym), 0.0, 0.000001)
  # Uniform discrete [1..5] has negative excess kurtosis (-1.3)
  assert approx_eq?(stat_kurtosis(sym), -1.3, 0.000001)
  # Right-skewed sample -> positive skewness
  assert stat_skewness([1.0, 1.0, 1.0, 2.0, 10.0]) > 1.0

  # Spearman rank correlation: nonlinear strictly monotonic y = x^3 -> rho == 1.0!
  xs = [1.0, 2.0, 3.0, 4.0, 5.0]
  ys = [1.0, 8.0, 27.0, 64.0, 125.0]
  assert approx_eq?(stat_spearman_corr(xs, ys), 1.0, 0.000001)
  # Monotonic decreasing -> -1.0
  assert approx_eq?(stat_spearman_corr(xs, [100.0, 50.0, 20.0, 5.0, 1.0]), -1.0, 0.000001)

  # Standard normal PDF & CDF
  assert approx_eq?(stat_normal_pdf(0.0, 0.0, 1.0), 0.39894228, 0.000001)
  assert approx_eq?(stat_normal_cdf(0.0, 0.0, 1.0), 0.5, 0.000001)
  assert approx_eq?(stat_normal_cdf(1.959964, 0.0, 1.0), 0.975, 0.00001)
  assert approx_eq?(stat_normal_cdf(-1.959964, 0.0, 1.0), 0.025, 0.00001)

  # Welch two-sample t-test
  g1 = [10.0, 11.0, 12.0, 13.0, 14.0]
  g2 = [2.0, 3.0, 4.0, 5.0, 6.0]
  wt = stat_t_test_welch(g1, g2)
  assert approx_eq?(wt.mean_diff, 8.0, 0.000001)
  assert approx_eq?(wt.t_stat, 8.0, 0.000001)
  assert approx_eq?(wt.df, 8.0, 0.000001)

  puts "      std.stats upgrades PASS"
end

def test_linalg_ext
  puts "[8/9] Testing std.linalg upgrades (mat_sub, LU solve, NxN det, inverse, QR, Cholesky) ..."

  # mat_sub
  a2 = Matrix.from_data(2, 2, [5.0, 7.0, 9.0, 11.0])
  b2 = Matrix.from_data(2, 2, [1.0, 2.0, 3.0, 4.0])
  diff2 = mat_sub(a2, b2)
  assert approx_eq?(diff2.at(0, 0), 4.0, 0.000001)
  assert approx_eq?(diff2.at(1, 1), 7.0, 0.000001)

  # mat_lu_solve: 3x3 system requiring partial pivoting!
  # [0 2 1; 1 -2 -3; -1 1 2] * [1, 2, -1]^T = [3, 0, -1]^T
  a3 = Matrix.from_data(3, 3, [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0])
  rhs3 = [3.0, 0.0, -1.0]
  sol3 = mat_lu_solve(a3, rhs3).unwrap
  assert approx_eq?(sol3[0], 1.0, 0.000001)
  assert approx_eq?(sol3[1], 2.0, 0.000001)
  assert approx_eq?(sol3[2], -1.0, 0.000001)

  # Singular matrix rejected cleanly
  sing = Matrix.from_data(2, 2, [1.0, 2.0, 2.0, 4.0])
  assert mat_lu_solve(sing, [3.0, 6.0]).err?
  assert mat_inverse(sing).err?

  # General 4x4 determinant:
  # Row3 - 2*Row2 = [0,0,0,1], cofactor at (3,4) has sign (-1)^(3+4) = -1:
  # det = -1 * det([[1,2,3],[2,5,7],[3,4,2]]) = -1 * (-5) = +5.0
  m4 = Matrix.from_data(4, 4, [
      1.0, 2.0, 3.0, 4.0,
      2.0, 5.0, 7.0, 3.0,
      4.0, 10.0, 14.0, 7.0,
      3.0, 4.0, 2.0, 1.0
  ])
  assert approx_eq?(mat_det(m4), 5.0, 0.000001)

  # Matrix inverse: A * A^-1 == I4
  inv4 = mat_inverse(m4).unwrap
  prod4 = matmul(m4, inv4)
  r = 0
  while r < 4
    c = 0
    while c < 4
      expected = if r == c then 1.0 else 0.0 end
      assert approx_eq?(prod4.at(r, c), expected, 0.000001)
      c += 1
    end
    r += 1
  end

  # QR decomposition: Q * R == A and Q^T * Q == I
  qr = mat_qr_decomp(a3).unwrap
  qr_prod = matmul(qr.q, qr.r)
  qt_q = matmul(qr.q.transpose, qr.q)
  r = 0
  while r < 3
    c = 0
    while c < 3
      assert approx_eq?(qr_prod.at(r, c), a3.at(r, c), 0.000001)
      exp_id = if r == c then 1.0 else 0.0 end
      assert approx_eq?(qt_q.at(r, c), exp_id, 0.000001)
      c += 1
    end
    r += 1
  end

  # Cholesky decomposition: SPD matrix A = L * L^T
  spd = Matrix.from_data(3, 3, [4.0, 12.0, -16.0, 12.0, 37.0, -43.0, -16.0, -43.0, 98.0])
  chol = mat_cholesky(spd).unwrap
  recon = matmul(chol, chol.transpose)
  r = 0
  while r < 3
    c = 0
    while c < 3
      assert approx_eq?(recon.at(r, c), spd.at(r, c), 0.000001)
      c += 1
    end
    r += 1
  end
  # Non-SPD matrix rejected cleanly
  assert mat_cholesky(Matrix.from_data(2, 2, [1.0, 0.0, 0.0, -1.0])).err?

  puts "      std.linalg upgrades PASS"
end

def test_lowlevel_upgrades
  puts "[9/9] Testing std.endian, std.bits, std.pool, std.region upgrades ..."

  # std.endian: peek_u8, seek!, signed LE/BE i32/i64, LEB128 varint
  # Build exact raw byte sequence via push_byte! (non-ASCII bytes >= 0x80 are UTF-8 encoded in string literals)
  rb = StringBuf.with_capacity(18_u64)
  rb.push_byte!(0xFF_u8)
  rb.push_byte!(0xFF_u8)
  rb.push_byte!(0xFF_u8)
  rb.push_byte!(0xFF_u8)
  rb.push_byte!(0x80_u8)
  rb.push_byte!(0x00_u8)
  rb.push_byte!(0x00_u8)
  rb.push_byte!(0x00_u8)
  rb.push_byte!(0xAC_u8)
  rb.push_byte!(0x02_u8)
  raw_s = rb.freeze
  raw = raw_s.bytes
  assert endian_read_le_i32(raw, 0_u64) == -1_i32
  assert endian_read_be_i32(raw, 0_u64) == -1_i32
  assert endian_read_be_i32(raw, 4_u64).to_i64 == -2147483648

  rb8 = StringBuf.with_capacity(8_u64)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFF_u8)
  rb8.push_byte!(0xFE_u8)
  raw8_s = rb8.freeze
  raw8 = raw8_s.bytes
  assert endian_read_be_i64(raw8, 0_u64) == -2
  assert endian_read_le_i64(raw8, 0_u64) == -72057594037927937

  rd = ByteReader.from_bytes(raw)
  assert rd.peek_u8 == 0xFF_u8
  assert rd.seek!(8_u64)
  assert !rd.seek!(99_u64)
  # LEB128 0xAC 0x02 == 300
  v = endian_varint_read!(mut rd)
  assert v == 300_u64
  assert rd.eof?

  # std.bits: BitSet256 toggle!/clear_all!/union/intersect + reverse64 + extract/deposit
  b1 = BitSet256.new
  b1.set!(5_u64)
  b1.set!(130_u64)
  b1.toggle!(5_u64)
  assert !b1.has?(5_u64)
  b1.toggle!(5_u64)
  assert b1.has?(5_u64)

  b2 = BitSet256.new
  b2.set!(130_u64)
  b2.set!(250_u64)
  bu = b1.union(b2)
  bi = b1.intersect(b2)
  assert bu.count == 3_u64
  assert bi.count == 1_u64
  assert bi.has?(130_u64)
  b1.clear_all!
  assert b1.empty?

  assert bit_reverse64(0x8000000000000001_u64) == 0x8000000000000001_u64
  assert bit_reverse64(0x0000000000000001_u64) == 0x8000000000000000_u64
  assert bit_reverse64(bit_reverse64(0x123456789ABCDEF0_u64)) == 0x123456789ABCDEF0_u64
  # PEXT / PDEP round-trip
  mask: UInt64 = 0x0F0F0F0F0000FFFF_u64
  src: UInt64  = 0x123456789ABCDEF0_u64
  ext = bit_extract_u64(src, mask)
  dep = bit_deposit_u64(ext, mask)
  assert dep == (src & mask)

  # std.pool & std.region upgrades
  ps = PoolStats.from_counts(25_u64, 100_u64, 40_u64, 15_u64)
  assert ps.utilization_pct == 25
  assert ps.free_pct == 75
  assert region_gb(2_u64) == 2147483648_u64
  assert region_is_aligned?(4096_u64, 64_u64)
  assert !region_is_aligned?(4097_u64, 64_u64)

  puts "      std.endian + std.bits + std.pool + std.region PASS"
end

def main -> Int64
  puts "=== Program 28: Numeric Computing, Portable SIMD, Exact Decimal, BigInt, Complex & Hashes ==="
  test_simd
  test_decimal
  test_bigint
  test_complex_and_fft
  test_checksums_and_hashes
  test_math_ext
  test_stats_ext
  test_linalg_ext
  test_lowlevel_upgrades
  puts "ALL DOMAIN 9 NUMERIC, SIMD & HASH TESTS PASSED!"
  0
end
