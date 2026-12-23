# Demantoid Standard Library — Exact Base-10 Financial Decimal Arithmetic (Zero-Heap)
# 100% `no_alloc`: exact fixed-scale decimal values (up to 9 decimal places) with
# formally verified scaling, rounding, and financial conservation kernels.

module StdMathDecimal
no_alloc

# ============================================================
# Verified Scaling, Rounding & Conservation Kernels (Formally Verified)
# ============================================================

pub verified total def clamp_scale(scale: Int64) -> res: Int64
  ensures res >= 0 && res <= 9
  ensures scale < 0 ==> res == 0
  ensures scale > 9 ==> res == 9
  ensures (scale >= 0 && scale <= 9) ==> res == scale

  if scale < 0
    0
  elsif scale > 9
    9
  else
    scale
  end
end

pub verified total def pow10(scale: Int64) -> res: Int64
  requires scale >= 0 && scale <= 9
  ensures  res >= 1 && res <= 1000000000
  ensures  scale == 0 ==> res == 1
  ensures  scale == 2 ==> res == 100
  ensures  scale == 9 ==> res == 1000000000

  match scale
    when 0 then 1
    when 1 then 10
    when 2 then 100
    when 3 then 1000
    when 4 then 10000
    when 5 then 100000
    when 6 then 1000000
    when 7 then 10000000
    when 8 then 100000000
    when _ then 1000000000
  end
end

pub verified total def mul_drop_scale(sa: Int64, sb: Int64) -> res: Int64
  requires sa >= 0 && sa <= 9 && sb >= 0 && sb <= 9
  ensures  res >= 0 && res <= 9
  ensures  sa + sb - res <= 9
  ensures  sa + sb <= 9 ==> res == 0
  ensures  sa + sb > 9 ==> sa + sb - res == 9

  if sa + sb <= 9
    0
  else
    sa + sb - 9
  end
end

pub verified total def round_half_up_pos(val: Int64, factor: Int64) -> res: Int64
  requires val >= 0 && factor > 0 && val <= 1000000000000000 && factor <= 1000000000
  ensures  res == (val + factor / 2) / factor

  (val + factor / 2) / factor
end

pub verified total def round_cents_from_milli(val: Int64) -> res: Int64
  requires val >= 0 && val <= 1000000000000000
  ensures  res >= 0 && res == (val + 5) / 10

  (val + 5) / 10
end

pub verified total def transfer_conserved?(a: Int64, b: Int64, delta: Int64) -> res: Bool
  requires a >= -100000000000000 && a <= 100000000000000
  requires b >= -100000000000000 && b <= 100000000000000
  requires delta >= -100000000000000 && delta <= 100000000000000
  ensures  res == true

  ((a - delta) + (b + delta)) == (a + b)
end

# ============================================================
# Zero-Alloc Error Codes & Types
# ============================================================

pub enum DecimalError = Empty | MissingDigits | MultipleDots | Overflow | InvalidChar | DivByZero

impl DecimalError
  pub def code -> Int64
    match self
      when DecimalError::Empty then 1
      when DecimalError::MissingDigits then 2
      when DecimalError::MultipleDots then 3
      when DecimalError::Overflow then 4
      when DecimalError::InvalidChar then 5
      when DecimalError::DivByZero then 6
    end
  end

  pub def message -> Str
    match self
      when DecimalError::Empty then "empty decimal string"
      when DecimalError::MissingDigits then "missing digits in decimal string"
      when DecimalError::MultipleDots then "multiple decimal points"
      when DecimalError::Overflow then "decimal mantissa overflow"
      when DecimalError::InvalidChar then "invalid character in decimal string"
      when DecimalError::DivByZero then "decimal division by zero"
    end
  end
end

# Represents `mantissa * 10^(-scale)` with `0 <= scale <= 9`.
pub struct Decimal
  mantissa: Int64
  scale: Int64
end

# Stack-allocated decimal formatting buffer (zero heap allocations)
pub struct DecimalBuf
  bytes: FixedArray[UInt8, 32]
  len: Size
end

impl DecimalBuf
  pub def size -> Size = @len

  pub def byte_at(i: Size) -> UInt8
    return 0_u8 if i >= @len || i >= 32_u64
    @bytes[i]
  end

  pub def eq_str?(s: Str) -> Bool
    return false if s.size != @len
    i: Size = 0_u64
    while i < @len
      return false if @bytes[i] != s.byte_at(i)
      i += 1_u64
    end
    true
  end
end

# ============================================================
# Internal Exact 128-Bit & Rounding Helpers (Zero-Heap)
# ============================================================

struct U128
  hi: UInt64
  lo: UInt64
end

struct U128Div
  q_hi: UInt64
  q_lo: UInt64
  rem: UInt64
end

def abs_u64(v: Int64) -> UInt64
  if v >= 0
    v.to_u64
  elsif v == Int64::MIN
    9223372036854775808_u64
  else
    (-v).to_u64
  end
end

def u64_mul_wide(a: UInt64, b: UInt64) -> U128
  mask32: UInt64 = 0xFFFFFFFF_u64
  a0 = a & mask32
  a1 = a >> 32_u64
  b0 = b & mask32
  b1 = b >> 32_u64

  p00 = a0 * b0
  p01 = a0 * b1
  p10 = a1 * b0
  p11 = a1 * b1

  mid = (p00 >> 32_u64) + (p01 & mask32) + (p10 & mask32)
  lo = (p00 & mask32) | ((mid & mask32) << 32_u64)
  hi = p11 + (p01 >> 32_u64) + (p10 >> 32_u64) + (mid >> 32_u64)
  U128.new(hi: hi, lo: lo)
end

def u128_cmp(a: U128, b: U128) -> Int64
  if a.hi < b.hi
    -1
  elsif a.hi > b.hi
    1
  elsif a.lo < b.lo
    -1
  elsif a.lo > b.lo
    1
  else
    0
  end
end

# Exact 128-bit unsigned division by `d` (valid for 1 <= d < 2^63, e.g. powers of 10 up to 10^9).
def u128_div_u64(n: U128, d: UInt64) -> U128Div
  return U128Div.new(q_hi: 0_u64, q_lo: 0_u64, rem: 0_u64) if d == 0_u64
  q_hi: UInt64 = 0_u64
  q_lo: UInt64 = 0_u64
  rem: UInt64 = 0_u64
  i = 63
  while i >= 0
    bit = (n.hi >> i.to_u64) & 1_u64
    rem = (rem << 1_u64) | bit
    if rem >= d
      rem -= d
      q_hi = q_hi | (1_u64 << i.to_u64)
    end
    i -= 1
  end
  i = 63
  while i >= 0
    bit = (n.lo >> i.to_u64) & 1_u64
    rem = (rem << 1_u64) | bit
    if rem >= d
      rem -= d
      q_lo = q_lo | (1_u64 << i.to_u64)
    end
    i -= 1
  end
  U128Div.new(q_hi: q_hi, q_lo: q_lo, rem: rem)
end

def u64_to_signed_checked(mag: UInt64, neg: Bool) -> Result[Int64, DecimalError]
  if neg
    if mag > 9223372036854775808_u64
      return Err(DecimalError::Overflow)
    end
    if mag == 9223372036854775808_u64
      Ok(Int64::MIN)
    else
      Ok(0 - mag.to_i64)
    end
  else
    if mag > 9223372036854775807_u64
      return Err(DecimalError::Overflow)
    end
    Ok(mag.to_i64)
  end
end

def u64_to_signed_sat(mag: UInt64, neg: Bool) -> Int64
  if neg
    if mag >= 9223372036854775808_u64
      Int64::MIN
    else
      0 - mag.to_i64
    end
  else
    if mag >= 9223372036854775807_u64
      Int64::MAX
    else
      mag.to_i64
    end
  end
end

def checked_add_i64(a: Int64, b: Int64) -> Result[Int64, DecimalError]
  if b > 0 && a > Int64::MAX - b
    Err(DecimalError::Overflow)
  elsif b < 0 && a < Int64::MIN - b
    Err(DecimalError::Overflow)
  else
    Ok(a + b)
  end
end

def checked_mul_i64_pow10(v: Int64, factor: Int64) -> Result[Int64, DecimalError]
  return Ok(0) if v == 0
  return Ok(v) if factor == 1
  neg = v < 0
  prod = u64_mul_wide(abs_u64(v), factor.to_u64)
  if prod.hi != 0_u64
    return Err(DecimalError::Overflow)
  end
  u64_to_signed_checked(prod.lo, neg)
end

def round_div_i64(num: Int64, den: Int64) -> Int64
  return 0 if den == 0
  neg = (num < 0 && den > 0) || (num > 0 && den < 0)
  an = abs_u64(num)
  ad = abs_u64(den)
  q = an / ad
  r = an % ad
  q_adj = if r >= ad - r then q + 1_u64 else q end
  u64_to_signed_sat(q_adj, neg)
end

def round_half_even_i64(num: Int64, den: Int64) -> Int64
  return 0 if den == 0
  neg = (num < 0 && den > 0) || (num > 0 && den < 0)
  an = abs_u64(num)
  ad = abs_u64(den)
  q = an / ad
  r = an % ad
  other = ad - r
  round_up = if r > other
    true
  elsif r == other
    (q & 1_u64) == 1_u64
  else
    false
  end
  q_adj = if round_up then q + 1_u64 else q end
  u64_to_signed_sat(q_adj, neg)
end

# ============================================================
# Decimal Methods
# ============================================================

impl Decimal
  pub def of(mantissa: Int64, scale: Int64) -> Decimal
    Decimal.new(mantissa: mantissa, scale: clamp_scale(scale))
  end

  pub def from_int(n: Int64) -> Decimal
    Decimal.new(mantissa: n, scale: 0)
  end

  pub def from_cents(cents: Int64) -> Decimal
    Decimal.new(mantissa: cents, scale: 2)
  end

  pub def zero -> Decimal
    Decimal.new(mantissa: 0, scale: 0)
  end

  pub def parse(s: Str) -> Result[Decimal, DecimalError]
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
      return Err(DecimalError::Empty)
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
      return Err(DecimalError::MissingDigits)
    end

    limit: UInt64 = if neg then 9223372036854775808_u64 else 9223372036854775807_u64 end
    mantissa: UInt64 = 0_u64
    scale: Int64 = 0
    seen_dot = false
    digits: Int64 = 0
    i = lo
    while i < hi
      b = s.byte_at(i)
      if b == 46_u8
        if seen_dot
          return Err(DecimalError::MultipleDots)
        end
        seen_dot = true
      elsif b >= 48_u8 && b <= 57_u8
        d = (b - 48_u8).to_u64
        if seen_dot
          if scale >= 9
            return Err(DecimalError::Overflow)
          end
          if mantissa > (limit - d) / 10_u64
            return Err(DecimalError::Overflow)
          end
          mantissa = mantissa * 10_u64 + d
          scale += 1
        else
          if mantissa > (limit - d) / 10_u64
            return Err(DecimalError::Overflow)
          end
          mantissa = mantissa * 10_u64 + d
        end
        digits += 1
      elsif b == 95_u8
        # allow underscore digit separators
      else
        return Err(DecimalError::InvalidChar)
      end
      i += 1_u64
    end

    if digits == 0
      return Err(DecimalError::MissingDigits)
    end
    final_m = try u64_to_signed_checked(mantissa, neg)
    Ok(Decimal.new(mantissa: final_m, scale: scale))
  end

  pub def neg -> Decimal
    Decimal.new(mantissa: -@mantissa, scale: @scale)
  end

  pub def abs -> Decimal
    m = if @mantissa < 0 then -@mantissa else @mantissa end
    Decimal.new(mantissa: m, scale: @scale)
  end

  pub def zero? -> Bool
    @mantissa == 0
  end

  pub def round(places: Int64) -> Decimal
    target = clamp_scale(places)
    sc = clamp_scale(@scale)
    if target == sc
      return Decimal.new(mantissa: @mantissa, scale: target)
    end
    if target > sc
      factor = pow10(target - sc)
      return Decimal.new(mantissa: @mantissa * factor, scale: target)
    end
    factor = pow10(sc - target)
    rounded = round_div_i64(@mantissa, factor)
    Decimal.new(mantissa: rounded, scale: target)
  end

  # Banker's rounding (IEEE 754 / financial half-to-even rounding) to `places` decimal places.
  pub def round_half_even(places: Int64) -> Decimal
    target = clamp_scale(places)
    sc = clamp_scale(@scale)
    if target == sc
      return Decimal.new(mantissa: @mantissa, scale: target)
    end
    if target > sc
      factor = pow10(target - sc)
      scaled = checked_mul_i64_pow10(@mantissa, factor)
      if scaled.ok?
        return Decimal.new(mantissa: scaled.unwrap, scale: target)
      else
        return Decimal.new(mantissa: if @mantissa < 0 then Int64::MIN else Int64::MAX end, scale: target)
      end
    end
    factor = pow10(sc - target)
    rounded = round_half_even_i64(@mantissa, factor)
    Decimal.new(mantissa: rounded, scale: target)
  end

  pub def rescale(new_scale: Int64) -> Decimal
    self.round(new_scale)
  end

  pub def checked_add(other: Decimal) -> Result[Decimal, DecimalError]
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    if sa == sb
      sum = try checked_add_i64(@mantissa, other.mantissa)
      return Ok(Decimal.new(mantissa: sum, scale: sa))
    end
    if sa > sb
      factor = pow10(sa - sb)
      scaled_b = try checked_mul_i64_pow10(other.mantissa, factor)
      sum = try checked_add_i64(@mantissa, scaled_b)
      return Ok(Decimal.new(mantissa: sum, scale: sa))
    end
    factor = pow10(sb - sa)
    scaled_a = try checked_mul_i64_pow10(@mantissa, factor)
    sum = try checked_add_i64(scaled_a, other.mantissa)
    Ok(Decimal.new(mantissa: sum, scale: sb))
  end

  pub def checked_sub(other: Decimal) -> Result[Decimal, DecimalError]
    if other.mantissa == Int64::MIN
      return Err(DecimalError::Overflow)
    end
    self.checked_add(other.neg)
  end

  pub def add(other: Decimal) -> Decimal
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    if sa == sb
      return Decimal.new(mantissa: @mantissa + other.mantissa, scale: sa)
    end
    if sa > sb
      factor = pow10(sa - sb)
      return Decimal.new(mantissa: @mantissa + other.mantissa * factor, scale: sa)
    end
    factor = pow10(sb - sa)
    Decimal.new(mantissa: @mantissa * factor + other.mantissa, scale: sb)
  end

  pub def sub(other: Decimal) -> Decimal
    self.add(other.neg)
  end

  # Checked exact multiplication using 128-bit intermediate product (never silently overflows).
  pub def checked_mul(other: Decimal) -> Result[Decimal, DecimalError]
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    if @mantissa == 0 || other.mantissa == 0
      drop0 = mul_drop_scale(sa, sb)
      out_sc0 = if drop0 == 0 then sa + sb else 9 end
      return Ok(Decimal.new(mantissa: 0, scale: out_sc0))
    end
    neg = (@mantissa < 0 && other.mantissa > 0) || (@mantissa > 0 && other.mantissa < 0)
    prod = u64_mul_wide(abs_u64(@mantissa), abs_u64(other.mantissa))
    drop = mul_drop_scale(sa, sb)
    if drop == 0
      if prod.hi != 0_u64
        return Err(DecimalError::Overflow)
      end
      m = try u64_to_signed_checked(prod.lo, neg)
      return Ok(Decimal.new(mantissa: m, scale: sa + sb))
    end
    factor = pow10(drop).to_u64
    dv = u128_div_u64(prod, factor)
    q_hi = dv.q_hi
    q_lo = dv.q_lo
    if dv.rem >= factor - dv.rem
      if q_lo == 18446744073709551615_u64
        q_lo = 0_u64
        q_hi += 1_u64
      else
        q_lo += 1_u64
      end
    end
    if q_hi != 0_u64
      return Err(DecimalError::Overflow)
    end
    m = try u64_to_signed_checked(q_lo, neg)
    Ok(Decimal.new(mantissa: m, scale: 9))
  end

  pub def mul(other: Decimal) -> Decimal
    res = self.checked_mul(other)
    if res.ok?
      return res.unwrap
    end
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    drop = mul_drop_scale(sa, sb)
    out_sc = if drop == 0 then sa + sb else 9 end
    neg = (@mantissa < 0 && other.mantissa > 0) || (@mantissa > 0 && other.mantissa < 0)
    Decimal.new(mantissa: if neg then Int64::MIN else Int64::MAX end, scale: out_sc)
  end

  pub def div(other: Decimal, target_scale: Int64) -> Result[Decimal, DecimalError]
    if other.mantissa == 0
      return Err(DecimalError::DivByZero)
    end
    ts = clamp_scale(target_scale)
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)

    shift = sb - sa + ts
    num = @mantissa
    den = other.mantissa
    neg = (num < 0 && den > 0) || (num > 0 && den < 0)
    an: UInt64 = abs_u64(num)
    ad: UInt64 = abs_u64(den)
    max_pos: UInt64 = 9223372036854775807_u64
    max_mag: UInt64 = if neg then 9223372036854775808_u64 else max_pos end

    if shift >= 0
      q: UInt64 = an / ad
      r: UInt64 = an % ad
      s = 0
      while s < shift
        if q > max_mag / 10_u64
          return Err(DecimalError::Overflow)
        end
        # Compute (r * 10) / ad and (r * 10) % ad without overflowing UInt64
        w = u64_mul_wide(r, 10_u64)
        # Since r < ad, (r * 10) / ad is in 0..9; find exact digit d via repeated subtraction or 64-bit fast path
        d: UInt64 = 0_u64
        if w.hi == 0_u64
          d = w.lo / ad
          r = w.lo % ad
        else
          # Binary search digit d in 0..=9 such that d * ad <= r * 10
          cur = w
          di: UInt64 = 0_u64
          ad_w = U128.new(hi: 0_u64, lo: ad)
          while di < 9_u64 && u128_cmp(cur, ad_w) >= 0
            # cur -= ad
            borrow: UInt64 = if cur.lo < ad then 1_u64 else 0_u64 end
            cur = U128.new(hi: cur.hi - borrow, lo: cur.lo - ad)
            di += 1_u64
          end
          d = di
          r = cur.lo
        end
        q10 = q * 10_u64
        if q10 > max_mag - d
          return Err(DecimalError::Overflow)
        end
        q = q10 + d
        s += 1
      end
      # Half-up rounding without overflowing `r * 2`
      half_ad = (ad / 2_u64) + (ad & 1_u64)
      if r >= half_ad
        if q >= max_mag
          return Err(DecimalError::Overflow)
        end
        q += 1_u64
      end
      final_q = if neg
        if q == 9223372036854775808_u64 then Int64::MIN else -(q.to_i64) end
      else
        q.to_i64
      end
      return Ok(Decimal.new(mantissa: final_q, scale: ts))
    end

    # shift < 0: divide an by (ad * 10^(-shift)) safely using 128-bit product
    neg_shift = -shift
    factor: UInt64 = pow10(clamp_scale(neg_shift)).to_u64
    # First divide an by ad -> (q0, r0), then divide (q0 + r0/ad) by factor
    q0 = an / ad
    r0 = an % ad
    q = q0 / factor
    rem_q = q0 % factor
    # Remainder is (rem_q * ad + r0) out of (factor * ad); compare 2 * rem vs denom
    twice_rem_q = rem_q * 2_u64
    round_up = if twice_rem_q > factor
      true
    elsif twice_rem_q < factor
      false
    else
      # Exact tie on rem_q: check 2 * r0 >= ad (safe since r0 < ad)
      r0 >= (ad / 2_u64) + (ad & 1_u64)
    end
    if round_up
      if q >= max_mag
        return Err(DecimalError::Overflow)
      end
      q += 1_u64
    end
    final_q = if neg
      if q == 9223372036854775808_u64 then Int64::MIN else -(q.to_i64) end
    else
      q.to_i64
    end
    Ok(Decimal.new(mantissa: final_q, scale: ts))
  end

  # Overflow-free exact comparison using 128-bit scaled magnitudes.
  pub def compare(other: Decimal) -> Int64
    if @mantissa == 0 && other.mantissa == 0
      return 0
    end
    if @mantissa < 0 && other.mantissa >= 0
      return -1
    end
    if @mantissa >= 0 && other.mantissa < 0
      return 1
    end
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    fa = if sb > sa then pow10(sb - sa).to_u64 else 1_u64 end
    fb = if sa > sb then pow10(sa - sb).to_u64 else 1_u64 end
    wa = u64_mul_wide(abs_u64(@mantissa), fa)
    wb = u64_mul_wide(abs_u64(other.mantissa), fb)
    c = u128_cmp(wa, wb)
    if @mantissa < 0 then -c else c end
  end

  pub def equals?(other: Decimal) -> Bool
    self.compare(other) == 0
  end

  pub def format_into(mut out: FixedArray[UInt8, 32]) -> Size
    sc = clamp_scale(@scale)
    m = @mantissa
    pos: Size = 0_u64
    if m < 0
      out[pos] = 45_u8
      pos += 1_u64
    end
    mag: UInt64 = abs_u64(m)

    tmp: FixedArray[UInt8, 24] = FixedArray.filled(48_u8)
    ndig: Int64 = 0
    if mag == 0_u64
      tmp[0] = 48_u8
      ndig = 1
    else
      v: UInt64 = mag
      while v > 0_u64 && ndig < 24
        tmp[ndig.to_size] = (48_u64 + (v % 10_u64)).to_u8
        v = v / 10_u64
        ndig += 1
      end
    end

    if sc == 0
      k = ndig - 1
      while k >= 0 && pos < 32_u64
        out[pos] = tmp[k.to_size]
        pos += 1_u64
        k -= 1
      end
      return pos
    end

    if ndig <= sc
      if pos < 32_u64
        out[pos] = 48_u8
        pos += 1_u64
      end
      if pos < 32_u64
        out[pos] = 46_u8
        pos += 1_u64
      end
      z = sc - ndig
      while z > 0 && pos < 32_u64
        out[pos] = 48_u8
        pos += 1_u64
        z -= 1
      end
      k = ndig - 1
      while k >= 0 && pos < 32_u64
        out[pos] = tmp[k.to_size]
        pos += 1_u64
        k -= 1
      end
      return pos
    end

    int_digits = ndig - sc
    k = ndig - 1
    written = 0
    while k >= 0 && pos < 32_u64
      if written == int_digits
        out[pos] = 46_u8
        pos += 1_u64
      end
      if pos < 32_u64
        out[pos] = tmp[k.to_size]
        pos += 1_u64
      end
      written += 1
      k -= 1
    end
    pos
  end

  pub def format -> DecimalBuf
    res = DecimalBuf.new(len: 0_u64)
    n = self.format_into(mut res.bytes)
    res.len = n
    res
  end
end

# Module-level convenience wrapper
pub def parse(s: Str) -> Result[Decimal, DecimalError]
  Decimal.parse(s)
end
