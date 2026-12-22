# Demantoid Standard Library — Exact Base-10 Financial Decimal Arithmetic (Zero-Heap)
# 100% `no_alloc`: exact fixed-scale decimal values (up to 9 decimal places) with
# Lean-4 verified scaling, rounding, and financial conservation kernels.

module StdMathDecimal
no_alloc

# ============================================================
# Verified Scaling, Rounding & Conservation Kernels (Lean 4)
# ============================================================

pub verified total def clamp_scale(scale: Int64) -> res: Int64
  ensures res >= 0 && res <= 9
  ensures scale < 0 ==> res == 0
  ensures scale > 9 ==> res == 9
  ensures (scale >= 0 && scale <= 9) ==> res == scale

  if scale < 0
    0
  else
    if scale > 9 then 9 else scale end
  end
end

pub verified total def pow10(scale: Int64) -> res: Int64
  requires scale >= 0 && scale <= 9
  ensures  res >= 1 && res <= 1000000000
  ensures  scale == 0 ==> res == 1
  ensures  scale == 2 ==> res == 100
  ensures  scale == 9 ==> res == 1000000000

  if scale == 0
    1
  else
    if scale == 1
      10
    else
      if scale == 2
        100
      else
        if scale == 3
          1000
        else
          if scale == 4
            10000
          else
            if scale == 5
              100000
            else
              if scale == 6
                1000000
              else
                if scale == 7
                  10000000
                else
                  if scale == 8 then 100000000 else 1000000000 end
                end
              end
            end
          end
        end
      end
    end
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
# Internal Helpers
# ============================================================

def round_div_i64(num: Int64, den: Int64) -> Int64
  return 0 if den == 0
  neg = (num < 0 && den > 0) || (num > 0 && den < 0)
  an = if num < 0 then -num else num end
  ad = if den < 0 then -den else den end
  q = an / ad
  r = an % ad
  q_adj = if r * 2 >= ad then q + 1 else q end
  if neg then -q_adj else q_adj end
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

    mantissa: Int64 = 0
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
        d = (b - 48_u8).to_i64
        if seen_dot
          if scale < 9
            if mantissa > 900000000000000000
              return Err(DecimalError::Overflow)
            end
            mantissa = mantissa * 10 + d
            scale += 1
          end
        else
          if mantissa > 900000000000000000
            return Err(DecimalError::Overflow)
          end
          mantissa = mantissa * 10 + d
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
    final_m = if neg then -mantissa else mantissa end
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

  pub def rescale(new_scale: Int64) -> Decimal
    self.round(new_scale)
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

  pub def mul(other: Decimal) -> Decimal
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    prod = @mantissa * other.mantissa
    drop = mul_drop_scale(sa, sb)
    if drop == 0
      return Decimal.new(mantissa: prod, scale: sa + sb)
    end
    factor = pow10(drop)
    Decimal.new(mantissa: round_div_i64(prod, factor), scale: 9)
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

    if shift >= 0
      neg = (num < 0 && den > 0) || (num > 0 && den < 0)
      an = if num < 0 then -num else num end
      ad = if den < 0 then -den else den end
      q = an / ad
      r = an % ad
      s = 0
      while s < shift
        r = r * 10
        q = q * 10 + (r / ad)
        r = r % ad
        s += 1
      end
      if r * 2 >= ad
        q += 1
      end
      final_q = if neg then -q else q end
      return Ok(Decimal.new(mantissa: final_q, scale: ts))
    end

    neg_shift = -shift
    factor = pow10(clamp_scale(neg_shift))
    scaled_q = round_div_i64(num, den * factor)
    Ok(Decimal.new(mantissa: scaled_q, scale: ts))
  end

  pub def compare(other: Decimal) -> Int64
    sa = clamp_scale(@scale)
    sb = clamp_scale(other.scale)
    ma = @mantissa
    mb = other.mantissa
    if sa > sb
      mb = mb * pow10(sa - sb)
    elsif sb > sa
      ma = ma * pow10(sb - sa)
    end
    if ma < mb
      -1
    elsif ma > mb
      1
    else
      0
    end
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
      m = -m
    end

    tmp: FixedArray[UInt8, 24] = FixedArray.filled(48_u8)
    ndig: Int64 = 0
    if m == 0
      tmp[0] = 48_u8
      ndig = 1
    else
      v = m
      while v > 0 && ndig < 24
        tmp[ndig.to_size] = (48 + (v % 10)).to_u8
        v = v / 10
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
