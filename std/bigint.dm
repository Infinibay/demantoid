# Demantoid Standard Library — Arbitrary-Precision Signed Integers (BigInt)
# Base-10^9 little-endian limbs in `Array[UInt32]` + sign, with Lean-4 verified
# limb carry/borrow kernels.

module StdBigInt

const BIGINT_BASE_U64: UInt64 = 1000000000_u64
const BIGINT_BASE_I64: Int64  = 1000000000

# === Verified Limb Carry/Borrow Kernels (Lean 4 Proved) ===

pub verified total def bigint_limb_add_digit(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry <= 1
  ensures  res < 1000000000

  s = a + b + carry
  if s >= 1000000000
    s - 1000000000
  else
    s
  end
end

pub verified total def bigint_limb_add_carry(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry <= 1
  ensures  res <= 1

  s = a + b + carry
  if s >= 1000000000
    1
  else
    0
  end
end

pub verified total def bigint_limb_sub_digit(a: UInt64, b: UInt64, borrow: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && borrow <= 1
  ensures  res < 1000000000

  sub_total = b + borrow
  if a >= sub_total
    a - sub_total
  else
    a + 1000000000 - sub_total
  end
end

pub verified total def bigint_limb_sub_borrow(a: UInt64, b: UInt64, borrow: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && borrow <= 1
  ensures  res <= 1

  sub_total = b + borrow
  if a >= sub_total
    0
  else
    1
  end
end

pub verified total def bigint_limb_mul_lo(a: UInt64, b: UInt64, carry: UInt64) -> res: UInt64
  requires a < 1000000000 && b < 1000000000 && carry < 1000000000
  ensures  res < 1000000000

  (a * b + carry) % 1000000000
end

# === BigInt Types ===

pub struct BigInt
  neg: Bool
  limbs: Array[UInt32]
end

pub struct BigIntDivRem
  quot: BigInt
  rem: BigInt
end

# === Internal Normalization & Magnitude Helpers ===

def bigint_normalize(neg: Bool, limbs: Array[UInt32]) -> BigInt
  n = limbs.size.to_int
  while n > 0 && limbs[n - 1] == 0_u32
    n -= 1
  end
  if n == 0
    return BigInt.new(neg: false, limbs: Array[UInt32].new)
  end
  out = Array[UInt32].with_capacity(n.to_u64)
  i = 0
  while i < n
    out.push!(limbs[i])
    i += 1
  end
  BigInt.new(neg: neg, limbs: take out)
end

def bigint_cmp_mag(a: Array[UInt32], b: Array[UInt32]) -> Int64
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

def bigint_add_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  nb = b.size.to_int
  n = if na > nb then na else nb end
  out = Array[UInt32].with_capacity((n + 1).to_u64)
  carry: UInt64 = 0_u64
  i = 0
  while i < n
    va: UInt64 = if i < na then a[i].to_u64 else 0_u64 end
    vb: UInt64 = if i < nb then b[i].to_u64 else 0_u64 end
    digit = bigint_limb_add_digit(va, vb, carry)
    carry = bigint_limb_add_carry(va, vb, carry)
    out.push!(digit.to_u32)
    i += 1
  end
  if carry != 0_u64
    out.push!(carry.to_u32)
  end
  out
end

# Precondition: |a| >= |b|
def bigint_sub_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
  na = a.size.to_int
  nb = b.size.to_int
  out = Array[UInt32].with_capacity(na.to_u64)
  borrow: UInt64 = 0_u64
  i = 0
  while i < na
    va: UInt64 = a[i].to_u64
    vb: UInt64 = if i < nb then b[i].to_u64 else 0_u64 end
    digit = bigint_limb_sub_digit(va, vb, borrow)
    borrow = bigint_limb_sub_borrow(va, vb, borrow)
    out.push!(digit.to_u32)
    i += 1
  end
  out
end

def bigint_mul_mag(a: Array[UInt32], b: Array[UInt32]) -> Array[UInt32]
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

def bigint_mul_small_mag(a: Array[UInt32], m: UInt64) -> Array[UInt32]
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

def bigint_shift_add_limb(rem: Array[UInt32], limb: UInt32) -> Array[UInt32]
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

# === Constructors & Predicates ===

pub def bigint_zero -> BigInt
  BigInt.new(neg: false, limbs: Array[UInt32].new)
end

pub def bigint_one -> BigInt
  ls = Array[UInt32].with_capacity(1_u64)
  ls.push!(1_u32)
  BigInt.new(neg: false, limbs: take ls)
end

pub def bigint_from_i64(n: Int64) -> BigInt
  return bigint_zero if n == 0
  neg = n < 0
  # Convert magnitude to UInt64 safely (handles Int64::MIN too!)
  mag: UInt64 = if n == Int64::MIN
    9223372036854775808_u64
  elsif neg
    (-n).to_u64
  else
    n.to_u64
  end
  ls = Array[UInt32].with_capacity(3_u64)
  while mag > 0_u64
    ls.push!((mag % BIGINT_BASE_U64).to_u32)
    mag = mag / BIGINT_BASE_U64
  end
  BigInt.new(neg: neg, limbs: take ls)
end

pub def bigint_is_zero?(a: BigInt) -> Bool
  a.limbs.size.to_int == 0
end

pub def bigint_is_neg?(a: BigInt) -> Bool
  a.neg && a.limbs.size.to_int > 0
end

pub def bigint_neg(a: BigInt) -> BigInt
  return bigint_zero if bigint_is_zero?(a)
  bigint_normalize(!a.neg, a.limbs)
end

pub def bigint_abs(a: BigInt) -> BigInt
  bigint_normalize(false, a.limbs)
end

# === Parsing & Formatting ===

pub def bigint_parse(s: Str) -> Result[BigInt, String]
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
    return Err("empty bigint string")
  end

  neg = false
  first = s.byte_at(lo)
  if first == 45_u8
    neg = true
    lo += 1_u64
  elsif first == 43_u8
    lo += 1_u64
  end
  if lo >= hi
    return Err("missing digits in bigint string")
  end

  # Validate digits and strip underscores
  clean = Array[UInt8].with_capacity(hi - lo)
  i = lo
  while i < hi
    b = s.byte_at(i)
    if b >= 48_u8 && b <= 57_u8
      clean.push!(b - 48_u8)
    elsif b == 95_u8
      # ignore underscore separators
    else
      return Err("invalid character in bigint string")
    end
    i += 1_u64
  end

  cn = clean.size.to_int
  if cn == 0
    return Err("no digits in bigint string")
  end

  # Pack 9 decimal digits at a time from right to left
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

  Ok(bigint_normalize(neg, limbs))
end

pub def bigint_to_string(a: BigInt) -> String
  n = a.limbs.size.to_int
  return "0" if n == 0

  buf = StringBuf.with_capacity((n * 9 + 2).to_u64)
  if a.neg
    buf.push_byte!(45_u8)
  end

  # Top limb without leading zeros
  top = a.limbs[n - 1].to_u64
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

  # Remaining limbs zero-padded to exactly 9 decimal digits
  i = n - 2
  while i >= 0
    v = a.limbs[i].to_u64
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

# === Comparison ===

pub def bigint_cmp(a: BigInt, b: BigInt) -> Int64
  az = bigint_is_zero?(a)
  bz = bigint_is_zero?(b)
  return 0 if az && bz
  if a.neg && !b.neg
    return -1
  elsif !a.neg && b.neg
    return 1
  end
  c = bigint_cmp_mag(a.limbs, b.limbs)
  if a.neg then -c else c end
end

pub def bigint_eq?(a: BigInt, b: BigInt) -> Bool
  bigint_cmp(a, b) == 0
end

# === Arithmetic ===

pub def bigint_add(a: BigInt, b: BigInt) -> BigInt
  if a.neg == b.neg
    return bigint_normalize(a.neg, bigint_add_mag(a.limbs, b.limbs))
  end
  c = bigint_cmp_mag(a.limbs, b.limbs)
  return bigint_zero if c == 0
  if c > 0
    bigint_normalize(a.neg, bigint_sub_mag(a.limbs, b.limbs))
  else
    bigint_normalize(b.neg, bigint_sub_mag(b.limbs, a.limbs))
  end
end

pub def bigint_sub(a: BigInt, b: BigInt) -> BigInt
  bigint_add(a, bigint_neg(b))
end

pub def bigint_mul(a: BigInt, b: BigInt) -> BigInt
  return bigint_zero if bigint_is_zero?(a) || bigint_is_zero?(b)
  neg = a.neg != b.neg
  bigint_normalize(neg, bigint_mul_mag(a.limbs, b.limbs))
end

pub def bigint_div_rem(a: BigInt, b: BigInt) -> Result[BigIntDivRem, String]
  if bigint_is_zero?(b)
    return Err("bigint division by zero")
  end
  if bigint_is_zero?(a)
    return Ok(BigIntDivRem.new(quot: bigint_zero, rem: bigint_zero))
  end

  c = bigint_cmp_mag(a.limbs, b.limbs)
  if c < 0
    return Ok(BigIntDivRem.new(quot: bigint_zero, rem: bigint_normalize(a.neg, a.limbs)))
  end

  q_neg = a.neg != b.neg
  r_neg = a.neg
  na = a.limbs.size.to_int
  nb = b.limbs.size.to_int

  # Fast path: single-limb divisor
  if nb == 1
    d = b.limbs[0].to_u64
    q_rev = Array[UInt32].with_capacity(na.to_u64)
    rem_val: UInt64 = 0_u64
    i = na - 1
    while i >= 0
      cur = rem_val * BIGINT_BASE_U64 + a.limbs[i].to_u64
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
        quot: bigint_normalize(q_neg, q_limbs),
        rem: bigint_normalize(r_neg, r_limbs)
    ))
  end

  # General multi-limb long division (base 10^9, exact binary search per quotient limb)
  q_rev = Array[UInt32].with_capacity(na.to_u64)
  rem_limbs = Array[UInt32].new
  i = na - 1
  while i >= 0
    rem_limbs = bigint_shift_add_limb(rem_limbs, a.limbs[i])
    if bigint_cmp_mag(rem_limbs, b.limbs) < 0
      q_rev.push!(0_u32)
    else
      lo: UInt64 = 1_u64
      hi: UInt64 = BIGINT_BASE_U64 - 1_u64
      best: UInt64 = 0_u64
      while lo <= hi
        mid = lo + (hi - lo) / 2_u64
        prod = bigint_mul_small_mag(b.limbs, mid)
        cmp = bigint_cmp_mag(prod, rem_limbs)
        if cmp <= 0
          best = mid
          lo = mid + 1_u64
        else
          hi = mid - 1_u64
        end
      end
      q_rev.push!(best.to_u32)
      if best > 0_u64
        sub_prod = bigint_mul_small_mag(b.limbs, best)
        rem_limbs = bigint_sub_mag(rem_limbs, sub_prod)
        # Strip trailing zeros from rem_limbs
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
      quot: bigint_normalize(q_neg, q_limbs),
      rem: bigint_normalize(r_neg, rem_limbs)
  ))
end

pub def bigint_pow(base: BigInt, exp: Int64) -> BigInt
  return bigint_zero if exp < 0
  return bigint_one if exp == 0
  result = bigint_from_i64(1)
  b = bigint_normalize(base.neg, base.limbs)
  e = exp
  while e > 0
    if (e % 2) == 1
      result = bigint_mul(result, b)
    end
    e = e / 2
    if e > 0
      b = bigint_mul(b, b)
    end
  end
  result
end

pub def bigint_gcd(a: BigInt, b: BigInt) -> BigInt
  x = bigint_abs(a)
  y = bigint_abs(b)
  while !bigint_is_zero?(y)
    dr = bigint_div_rem(x, y)
    if dr.err?
      return x
    end
    r = bigint_abs(dr.unwrap.rem)
    x = take y
    y = take r
  end
  x
end
