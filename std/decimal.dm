# Demantoid Standard Library — Exact Base-10 Financial Decimal Arithmetic (Zero-Heap)
# 100% `no_alloc`: exact fixed-scale decimal values (up to 9 decimal places) with
# Lean-4 verified scaling, rounding, and financial conservation kernels.

module StdDecimal
no_alloc

# === Verified Scaling, Rounding & Conservation Kernels (Lean 4 Proved) ===

pub verified total def dec_clamp_scale(scale: Int64) -> res: Int64
  ensures res >= 0 && res <= 9

  if scale < 0
    0
  else
    if scale > 9 then 9 else scale end
  end
end

pub verified total def dec_pow10(scale: Int64) -> res: Int64
  requires scale >= 0 && scale <= 9
  ensures  res >= 1 && res <= 1000000000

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

pub verified total def dec_round_half_up_pos(val: Int64, factor: Int64) -> res: Int64
  requires val >= 0 && factor > 0 && val <= 1000000000000000 && factor <= 1000000000
  ensures  res == (val + factor / 2) / factor

  (val + factor / 2) / factor
end

pub verified total def dec_round_cents_from_milli(val: Int64) -> res: Int64
  requires val >= 0 && val <= 1000000000000000
  ensures  res >= 0 && res == (val + 5) / 10

  (val + 5) / 10
end

pub verified total def dec_transfer_conserved?(a: Int64, b: Int64, delta: Int64) -> res: Bool
  requires a >= -100000000000000 && a <= 100000000000000
  requires b >= -100000000000000 && b <= 100000000000000
  requires delta >= -100000000000000 && delta <= 100000000000000
  ensures  res == true

  ((a - delta) + (b + delta)) == (a + b)
end

pub verified total def dec_split_remainder(total: Int64, part_a: Int64) -> res: Int64
  requires total >= -100000000000000 && total <= 100000000000000
  requires part_a >= -100000000000000 && part_a <= 100000000000000
  ensures  part_a + res == total

  total - part_a
end

# === Decimal Representation ===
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

# === Constructors ===

pub def dec_new(mantissa: Int64, scale: Int64) -> Decimal
  sc = dec_clamp_scale(scale)
  Decimal.new(mantissa: mantissa, scale: sc)
end

pub def dec_from_int(n: Int64) -> Decimal
  Decimal.new(mantissa: n, scale: 0)
end

pub def dec_from_cents(cents: Int64) -> Decimal
  Decimal.new(mantissa: cents, scale: 2)
end

pub def dec_zero -> Decimal
  Decimal.new(mantissa: 0, scale: 0)
end

pub def dec_neg(d: Decimal) -> Decimal
  Decimal.new(mantissa: -d.mantissa, scale: d.scale)
end

pub def dec_abs(d: Decimal) -> Decimal
  m = if d.mantissa < 0 then -d.mantissa else d.mantissa end
  Decimal.new(mantissa: m, scale: d.scale)
end

pub def dec_is_zero?(d: Decimal) -> Bool
  d.mantissa == 0
end

# === Rounding & Rescaling ===

def dec_round_div_i64(num: Int64, den: Int64) -> Int64
  return 0 if den == 0
  neg = (num < 0 && den > 0) || (num > 0 && den < 0)
  an = if num < 0 then -num else num end
  ad = if den < 0 then -den else den end
  q = an / ad
  r = an % ad
  q_adj = if r * 2 >= ad then q + 1 else q end
  if neg then -q_adj else q_adj end
end

pub def dec_round(d: Decimal, places: Int64) -> Decimal
  target = dec_clamp_scale(places)
  sc = dec_clamp_scale(d.scale)
  if target == sc
    return Decimal.new(mantissa: d.mantissa, scale: target)
  end
  if target > sc
    factor = dec_pow10(target - sc)
    return Decimal.new(mantissa: d.mantissa * factor, scale: target)
  end
  factor = dec_pow10(sc - target)
  rounded = dec_round_div_i64(d.mantissa, factor)
  Decimal.new(mantissa: rounded, scale: target)
end

pub def dec_rescale(d: Decimal, new_scale: Int64) -> Decimal
  dec_round(d, new_scale)
end

# === Parsing (Zero-Heap) ===

pub def dec_parse(s: Str) -> Result[Decimal, String]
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
    return Err("empty decimal string")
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
    return Err("missing digits in decimal string")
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
        return Err("multiple decimal points")
      end
      seen_dot = true
    elsif b >= 48_u8 && b <= 57_u8
      d = (b - 48_u8).to_i64
      if seen_dot
        if scale < 9
          if mantissa > 900000000000000000
            return Err("decimal mantissa overflow")
          end
          mantissa = mantissa * 10 + d
          scale += 1
        end
      else
        if mantissa > 900000000000000000
          return Err("decimal mantissa overflow")
        end
        mantissa = mantissa * 10 + d
      end
      digits += 1
    elsif b == 95_u8
      # allow underscore digit separators
    else
      return Err("invalid character in decimal string")
    end
    i += 1_u64
  end

  if digits == 0
    return Err("no digits in decimal string")
  end
  final_m = if neg then -mantissa else mantissa end
  Ok(Decimal.new(mantissa: final_m, scale: scale))
end

# === Exact Arithmetic ===

pub def dec_add(a: Decimal, b: Decimal) -> Decimal
  sa = dec_clamp_scale(a.scale)
  sb = dec_clamp_scale(b.scale)
  if sa == sb
    return Decimal.new(mantissa: a.mantissa + b.mantissa, scale: sa)
  end
  if sa > sb
    factor = dec_pow10(sa - sb)
    return Decimal.new(mantissa: a.mantissa + b.mantissa * factor, scale: sa)
  end
  factor = dec_pow10(sb - sa)
  Decimal.new(mantissa: a.mantissa * factor + b.mantissa, scale: sb)
end

pub def dec_sub(a: Decimal, b: Decimal) -> Decimal
  dec_add(a, dec_neg(b))
end

pub def dec_mul(a: Decimal, b: Decimal) -> Decimal
  sa = dec_clamp_scale(a.scale)
  sb = dec_clamp_scale(b.scale)
  prod = a.mantissa * b.mantissa
  total_scale = sa + sb
  if total_scale <= 9
    return Decimal.new(mantissa: prod, scale: total_scale)
  end
  drop_places = total_scale - 9
  factor = dec_pow10(dec_clamp_scale(drop_places))
  Decimal.new(mantissa: dec_round_div_i64(prod, factor), scale: 9)
end

pub def dec_div(a: Decimal, b: Decimal, target_scale: Int64) -> Result[Decimal, String]
  if b.mantissa == 0
    return Err("decimal division by zero")
  end
  ts = dec_clamp_scale(target_scale)
  sa = dec_clamp_scale(a.scale)
  sb = dec_clamp_scale(b.scale)

  # Exact result = (a.mantissa / b.mantissa) * 10^(sb - sa + ts) at scale ts
  shift = sb - sa + ts
  num = a.mantissa
  den = b.mantissa

  if shift >= 0
    # Compute integer + fractional quotient incrementally to avoid Int64 overflow!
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
    # Round half up based on remaining fraction r / ad
    if r * 2 >= ad
      q += 1
    end
    final_q = if neg then -q else q end
    return Ok(Decimal.new(mantissa: final_q, scale: ts))
  end

  neg_shift = -shift
  factor = dec_pow10(dec_clamp_scale(neg_shift))
  # Divide by (den * factor)
  scaled_q = dec_round_div_i64(num, den * factor)
  Ok(Decimal.new(mantissa: scaled_q, scale: ts))
end

# === Comparison ===

pub def dec_cmp(a: Decimal, b: Decimal) -> Int64
  sa = dec_clamp_scale(a.scale)
  sb = dec_clamp_scale(b.scale)
  ma = a.mantissa
  mb = b.mantissa
  if sa > sb
    mb = mb * dec_pow10(sa - sb)
  elsif sb > sa
    ma = ma * dec_pow10(sb - sa)
  end
  if ma < mb
    -1
  elsif ma > mb
    1
  else
    0
  end
end

pub def dec_eq?(a: Decimal, b: Decimal) -> Bool
  dec_cmp(a, b) == 0
end

# === Buffer-Friendly Zero-Heap Formatting ===

pub def dec_format_into(d: Decimal, mut out: FixedArray[UInt8, 32]) -> Size
  sc = dec_clamp_scale(d.scale)
  m = d.mantissa
  pos: Size = 0_u64
  if m < 0
    out[pos] = 45_u8
    pos += 1_u64
    m = -m
  end

  # Extract digits in reverse into stack scratch buffer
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

pub def dec_format(d: Decimal) -> DecimalBuf
  res = DecimalBuf.new(len: 0_u64)
  n = dec_format_into(d, mut res.bytes)
  res.len = n
  res
end
