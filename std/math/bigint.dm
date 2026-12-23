# Demantoid Standard Library — Arbitrary-Precision Signed Integers (BigInt)
# Base-10^9 little-endian limbs in `Array[UInt32]` + sign, with formally verified
# limb carry/borrow/multiply kernels.

module StdMathBigInt

import std.prelude
import std.error

const BIGINT_BASE_U64: UInt64 = 1000000000_u64

# ============================================================
# Verified Limb Carry / Borrow / Multiply Kernels (Formally Verified)
# ============================================================

pub verified total def limb_add_digit(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry <= 1
  ensures  res < 1000000000
  ensures  a + b + carry < 1000000000 ==> res == a + b + carry
  ensures  a + b + carry >= 1000000000 ==> res == a + b + carry - 1000000000

  s = a + b + carry
  if s >= 1000000000
    s - 1000000000
  else
    s
  end
end

pub verified total def limb_add_carry(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry <= 1
  ensures  res <= 1
  ensures  a + b + carry < 1000000000 ==> res == 0
  ensures  a + b + carry >= 1000000000 ==> res == 1

  s = a + b + carry
  if s >= 1000000000
    1
  else
    0
  end
end

pub verified total def limb_sub_digit(a: UInt64, b: UInt64, borrow: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && borrow <= 1
  ensures  res < 1000000000
  ensures  a >= b + borrow ==> res == a - (b + borrow)
  ensures  a < b + borrow ==> res == a + 1000000000 - (b + borrow)

  sub_total = b + borrow
  if a >= sub_total
    a - sub_total
  else
    a + 1000000000 - sub_total
  end
end

pub verified total def limb_sub_borrow(a: UInt64, b: UInt64, borrow: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && borrow <= 1
  ensures  res <= 1
  ensures  a >= b + borrow ==> res == 0
  ensures  a < b + borrow ==> res == 1

  sub_total = b + borrow
  if a >= sub_total
    0
  else
    1
  end
end

pub verified total def limb_mul_lo(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry < 1000000000
  ensures  res < 1000000000

  (a * b + carry) % 1000000000
end

# ============================================================
# BigInt Types
# ============================================================

pub struct BigInt
  negative: Bool
  limbs: Array[UInt32]
end

pub struct BigIntDivRem
  quot: BigInt
  rem: BigInt
end

# ============================================================
# Internal Normalization & Magnitude Helpers
# ============================================================

def normalize_limbs(neg: Bool, limbs: Array[UInt32]) -> BigInt
  n = limbs.size.to_int
  while n > 0 && limbs[n - 1] == 0_u32
    n -= 1
  end
  if n == 0
    return BigInt.new(negative: false, limbs: Array[UInt32].new)
  end
  out = Array[UInt32].with_capacity(n.to_u64)
  i = 0
  while i < n
    out.push!(limbs[i])
    i += 1
  end
  BigInt.new(negative: neg, limbs: take out)
end

def cmp_mag(a: Array[UInt32], b: Array[UInt32]) -> Int64
  na = a.size.to_int
  nb = b.size.to_int
  return -1 if na < nb
  return 1 if na > nb
  i = na - 1
  while i >= 0
    va = a[i]
    vb = b[i]
    return -1 if va < vb
    return 1 if va > vb
    i -= 1
  end
  0
end

def add_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na > nb then na else nb end
  out = Array[UInt32].with_capacity((n + 1).to_u64)
  carry: UInt64 = 0_u64
  i = 0
  while i < n
    va: UInt64 = if i < na then a[i].to_u64 else 0_u64 end
    vb: UInt64 = if i < nb then b[i].to_u64 else 0_u64 end
    digit = limb_add_digit(va, vb, carry)
    carry = limb_add_carry(va, vb, carry)
    out.push!(digit.to_u32)
    i += 1
  end
  if carry != 0_u64
    out.push!(carry.to_u32)
  end
  out
end

# Precondition: |a| >= |b|
def sub_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  nb = b.size.to_int
  out = Array[UInt32].with_capacity(na.to_u64)
  borrow: UInt64 = 0_u64
  i = 0
  while i < na
    va: UInt64 = a[i].to_u64
    vb: UInt64 = if i < nb then b[i].to_u64 else 0_u64 end
    digit = limb_sub_digit(va, vb, borrow)
    borrow = limb_sub_borrow(va, vb, borrow)
    out.push!(digit.to_u32)
    i += 1
  end
  out
end

def mul_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  nb = b.size.to_int
  return Array[UInt32].new if na == 0 || nb == 0
  total = na + nb
  out = Array[UInt32].with_capacity(total.to_u64)
  i = 0
  while i < total
    out.push!(0_u32)
    i += 1
  end
  i = 0
  while i < na
    ai = a[i].to_u64
    carry: UInt64 = 0_u64
    j = 0
    while j < nb
      cur = out[i + j].to_u64 + ai * b[j].to_u64 + carry
      out[i + j] = (cur % BIGINT_BASE_U64).to_u32
      carry = cur / BIGINT_BASE_U64
      j += 1
    end
    k = i + nb
    while carry > 0_u64
      cur = out[k].to_u64 + carry
      out[k] = (cur % BIGINT_BASE_U64).to_u32
      carry = cur / BIGINT_BASE_U64
      k += 1
    end
    i += 1
  end
  out
end

def mul_small_mag(a: Array[UInt32], m: UInt64) -> Array[UInt32]
  return Array[UInt32].new if m == 0_u64 || a.size.to_int == 0
  na = a.size.to_int
  out = Array[UInt32].with_capacity((na + 1).to_u64)
  carry: UInt64 = 0_u64
  i = 0
  while i < na
    cur = a[i].to_u64 * m + carry
    out.push!((cur % BIGINT_BASE_U64).to_u32)
    carry = cur / BIGINT_BASE_U64
    i += 1
  end
  if carry > 0_u64
    out.push!(carry.to_u32)
  end
  out
end

def shift_add_limb(rem: Array[UInt32], limb: UInt32) -> Array[UInt32]
  nr = rem.size.to_int
  if nr == 0
    if limb == 0_u32
      return Array[UInt32].new
    end
    out = Array[UInt32].with_capacity(1_u64)
    out.push!(limb)
    return out
  end
  out = Array[UInt32].with_capacity((nr + 1).to_u64)
  out.push!(limb)
  i = 0
  while i < nr
    out.push!(rem[i])
    i += 1
  end
  out
end

def div2_mag(a: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  return Array[UInt32].new if na == 0
  q_rev = Array[UInt32].with_capacity(na.to_u64)
  rem: UInt64 = 0_u64
  i = na - 1
  while i >= 0
    cur = rem * BIGINT_BASE_U64 + a[i].to_u64
    q_rev.push!((cur / 2_u64).to_u32)
    rem = cur % 2_u64
    i -= 1
  end
  q_limbs = Array[UInt32].with_capacity(na.to_u64)
  i = na - 1
  while i >= 0
    q_limbs.push!(q_rev[i])
    i -= 1
  end
  q_limbs
end

# ============================================================
# BigInt Methods & Trait Implementations
# ============================================================

impl BigInt
  pub def zero -> BigInt
    BigInt.new(negative: false, limbs: Array[UInt32].new)
  end

  pub def one -> BigInt
    ls = Array[UInt32].with_capacity(1_u64)
    ls.push!(1_u32)
    BigInt.new(negative: false, limbs: take ls)
  end

  pub def from_i64(n: Int64) -> BigInt
    return BigInt.zero if n == 0
    is_neg = n < 0
    mag: UInt64 = if n == Int64::MIN
      9223372036854775808_u64
    elsif is_neg
      (-n).to_u64
    else
      n.to_u64
    end
    ls = Array[UInt32].with_capacity(3_u64)
    while mag > 0_u64
      ls.push!((mag % BIGINT_BASE_U64).to_u32)
      mag = mag / BIGINT_BASE_U64
    end
    BigInt.new(negative: is_neg, limbs: take ls)
  end

  pub def parse(s: Str) -> Result[BigInt, ParseError]
    n = s.size
    lo: Size = 0_u64
    hi: Size = n
    while lo < hi && (s.byte_at(lo) == 32_u8 || s.byte_at(lo) == 9_u8 || s.byte_at(lo) == 10_u8 || s.byte_at(lo) == 13_u8)
      lo += 1_u64
    end
    while hi > lo && (s.byte_at(hi - 1_u64) == 32_u8 || s.byte_at(hi - 1_u64) == 9_u8 || s.byte_at(hi - 1_u64) == 10_u8 || s.byte_at(hi - 1_u64) == 13_u8)
      hi -= 1_u64
    end
    if lo >= hi
      return Err(ParseError.at(0, "empty bigint string"))
    end

    is_neg = false
    first = s.byte_at(lo)
    if first == 45_u8
      is_neg = true
      lo += 1_u64
    elsif first == 43_u8
      lo += 1_u64
    end
    if lo >= hi
      return Err(ParseError.at(lo.to_int, "missing digits in bigint string"))
    end

    clean = Array[UInt8].with_capacity(hi - lo)
    i = lo
    while i < hi
      b = s.byte_at(i)
      if b >= 48_u8 && b <= 57_u8
        clean.push!(b - 48_u8)
      elsif b == 95_u8
        # ignore underscore separators
      else
        return Err(ParseError.at(i.to_int, "invalid character in bigint string"))
      end
      i += 1_u64
    end

    cn = clean.size.to_int
    if cn == 0
      return Err(ParseError.at(lo.to_int, "no digits in bigint string"))
    end

    limbs = Array[UInt32].with_capacity(((cn + 8) / 9).to_u64)
    end_idx = cn
    while end_idx > 0
      start_idx = if end_idx >= 9 then end_idx - 9 else 0 end
      val: UInt64 = 0_u64
      k = start_idx
      while k < end_idx
        val = val * 10_u64 + clean[k].to_u64
        k += 1
      end
      limbs.push!(val.to_u32)
      end_idx = start_idx
    end

    Ok(normalize_limbs(is_neg, limbs))
  end

  pub def zero? -> Bool
    @limbs.size.to_int == 0
  end

  pub def neg? -> Bool
    @negative && @limbs.size.to_int > 0
  end

  pub def odd? -> Bool
    @limbs.size.to_int > 0 && (@limbs[0] % 2_u32) == 1_u32
  end

  pub def even? -> Bool
    !self.odd?
  end

  pub def neg -> BigInt
    return BigInt.zero if self.zero?
    normalize_limbs(!@negative, @limbs)
  end

  pub def abs -> BigInt
    normalize_limbs(false, @limbs)
  end

  pub def add(other: BigInt) -> BigInt
    if @negative == other.negative
      return normalize_limbs(@negative, add_mag(@limbs, other.limbs))
    end
    c = cmp_mag(@limbs, other.limbs)
    return BigInt.zero if c == 0
    if c > 0
      normalize_limbs(@negative, sub_mag(@limbs, other.limbs))
    else
      normalize_limbs(other.negative, sub_mag(other.limbs, @limbs))
    end
  end

  pub def sub(other: BigInt) -> BigInt
    self.add(other.neg)
  end

  pub def mul(other: BigInt) -> BigInt
    return BigInt.zero if self.zero? || other.zero?
    is_neg = @negative != other.negative
    normalize_limbs(is_neg, mul_mag(@limbs, other.limbs))
  end

  pub def div_rem(other: BigInt) -> Result[BigIntDivRem, ParseError]
    if other.zero?
      return Err(ParseError.simple("bigint division by zero"))
    end
    if self.zero?
      return Ok(BigIntDivRem.new(quot: BigInt.zero, rem: BigInt.zero))
    end

    c = cmp_mag(@limbs, other.limbs)
    if c < 0
      return Ok(BigIntDivRem.new(quot: BigInt.zero, rem: normalize_limbs(@negative, @limbs)))
    end

    q_neg = @negative != other.negative
    r_neg = @negative
    na = @limbs.size.to_int
    nb = other.limbs.size.to_int

    # Fast path: single-limb divisor
    if nb == 1
      d = other.limbs[0].to_u64
      q_rev = Array[UInt32].with_capacity(na.to_u64)
      rem_val: UInt64 = 0_u64
      i = na - 1
      while i >= 0
        cur = rem_val * BIGINT_BASE_U64 + @limbs[i].to_u64
        q_rev.push!((cur / d).to_u32)
        rem_val = cur % d
        i -= 1
      end
      q_limbs = Array[UInt32].with_capacity(na.to_u64)
      i = na - 1
      while i >= 0
        q_limbs.push!(q_rev[i])
        i -= 1
      end
      r_limbs = Array[UInt32].with_capacity(1_u64)
      if rem_val > 0_u64
        r_limbs.push!(rem_val.to_u32)
      end
      return Ok(BigIntDivRem.new(
        quot: normalize_limbs(q_neg, q_limbs),
        rem: normalize_limbs(r_neg, r_limbs)
      ))
    end

    # General multi-limb long division (base 10^9, exact binary search per quotient limb)
    q_rev = Array[UInt32].with_capacity(na.to_u64)
    rem_limbs = Array[UInt32].new
    i = na - 1
    while i >= 0
      rem_limbs = shift_add_limb(rem_limbs, @limbs[i])
      if cmp_mag(rem_limbs, other.limbs) < 0
        q_rev.push!(0_u32)
      else
        lo: UInt64 = 1_u64
        hi: UInt64 = BIGINT_BASE_U64 - 1_u64
        best: UInt64 = 0_u64
        while lo <= hi
          mid = lo + (hi - lo) / 2_u64
          prod = mul_small_mag(other.limbs, mid)
          cmp = cmp_mag(prod, rem_limbs)
          if cmp <= 0
            best = mid
            lo = mid + 1_u64
          else
            hi = mid - 1_u64
          end
        end
        q_rev.push!(best.to_u32)
        if best > 0_u64
          sub_prod = mul_small_mag(other.limbs, best)
          rem_limbs = sub_mag(rem_limbs, sub_prod)
          rn = rem_limbs.size.to_int
          while rn > 0 && rem_limbs[rn - 1] == 0_u32
            rn -= 1
          end
          trimmed = Array[UInt32].with_capacity(rn.to_u64)
          k = 0
          while k < rn
            trimmed.push!(rem_limbs[k])
            k += 1
          end
          rem_limbs = take trimmed
        end
      end
      i -= 1
    end

    q_limbs = Array[UInt32].with_capacity(na.to_u64)
    i = na - 1
    while i >= 0
      q_limbs.push!(q_rev[i])
      i -= 1
    end

    Ok(BigIntDivRem.new(
      quot: normalize_limbs(q_neg, q_limbs),
      rem: normalize_limbs(r_neg, rem_limbs)
    ))
  end

  pub def pow(exp: Int64) -> BigInt
    return BigInt.zero if exp < 0
    return BigInt.one if exp == 0
    result = BigInt.one
    b = normalize_limbs(@negative, @limbs)
    e = exp
    while e > 0
      if (e % 2) == 1
        result = result.mul(b)
      end
      e = e / 2
      if e > 0
        b = b.mul(b)
      end
    end
    result
  end

  pub def gcd(other: BigInt) -> BigInt
    x = self.abs
    y = other.abs
    while !y.zero?
      dr = x.div_rem(y)
      if dr.err?
        return x
      end
      r = dr.unwrap.rem.abs
      x = take y
      y = take r
    end
    x
  end

  pub def mod_pow(exp: BigInt, modulus: BigInt) -> Result[BigInt, ParseError]
    if modulus.zero? || modulus.neg?
      return Err(ParseError.simple("bigint mod_pow requires positive modulus"))
    end
    if exp.neg?
      return Err(ParseError.simple("bigint mod_pow requires non-negative exponent"))
    end
    if modulus.compare(BigInt.one) == 0
      return Ok(BigInt.zero)
    end

    # Reduce base modulo `modulus` into [0, modulus - 1]
    base_dr = self.div_rem(modulus)
    if base_dr.err?
      return Err(base_dr.unwrap_err)
    end
    b = base_dr.unwrap.rem.clone
    if b.neg?
      b = b.add(modulus)
    end

    result = BigInt.one
    e = normalize_limbs(false, exp.limbs)
    while !e.zero?
      if e.odd?
        prod = result.mul(b)
        pdr = prod.div_rem(modulus)
        if pdr.err?
          return Err(pdr.unwrap_err)
        end
        result = pdr.unwrap.rem.clone
      end
      e = normalize_limbs(false, div2_mag(e.limbs))
      if !e.zero?
        sq = b.mul(b)
        sdr = sq.div_rem(modulus)
        if sdr.err?
          return Err(sdr.unwrap_err)
        end
        b = sdr.unwrap.rem.clone
      end
    end
    Ok(result)
  end
end

impl Equatable for BigInt
  pub def equals?(other: Self) -> Bool
    self.compare(other) == 0
  end
end

impl Comparable for BigInt
  pub def compare(other: Self) -> Int64
    az = self.zero?
    bz = other.zero?
    return 0 if az && bz
    if @negative && !other.negative
      return -1
    elsif !@negative && other.negative
      return 1
    end
    c = cmp_mag(@limbs, other.limbs)
    if @negative then -c else c end
  end
end

impl Printable for BigInt
  pub def to_s -> String
    n = @limbs.size.to_int
    return "0".to_string if n == 0

    buf = StringBuf.with_capacity((n * 9 + 2).to_u64)
    if @negative
      buf.push_byte!(45_u8)
    end

    top = @limbs[n - 1].to_u64
    tmp: FixedArray[UInt8, 12] = FixedArray.filled(48_u8)
    nd = 0
    if top == 0_u64
      tmp[0] = 48_u8
      nd = 1
    else
      v = top
      while v > 0_u64
        tmp[nd.to_size] = (48_u64 + (v % 10_u64)).to_u8
        v = v / 10_u64
        nd += 1
      end
    end
    k = nd - 1
    while k >= 0
      buf.push_byte!(tmp[k.to_size])
      k -= 1
    end

    i = n - 2
    while i >= 0
      v = @limbs[i].to_u64
      d = 8
      while d >= 0
        tmp[d.to_size] = (48_u64 + (v % 10_u64)).to_u8
        v = v / 10_u64
        d -= 1
      end
      d = 0
      while d < 9
        buf.push_byte!(tmp[d.to_size])
        d += 1
      end
      i -= 1
    end

    buf.freeze
  end
end

impl Default for BigInt
  pub def default -> Self
    BigInt.zero
  end
end

impl Clone for BigInt
  pub def clone -> Self
    normalize_limbs(@negative, @limbs)
  end
end

# Module-level convenience wrapper
pub def parse(s: Str) -> Result[BigInt, ParseError]
  BigInt.parse(s)
end
