# Demantoid Standard Library — IntRange (Ruby Range Ergonomics + Lean 4 Verified Kernels)

module StdRange

# ============================================================
# Verified Range Arithmetic Kernels (Lean 4)
# ============================================================

pub verified total def range_len_excl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 0 && (lo < hi ==> res == hi - lo)

  if lo < hi
    hi - lo
  else
    0
  end
end

pub verified total def range_len_incl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 0 && (lo <= hi ==> res == hi - lo + 1)

  if lo <= hi
    hi - lo + 1
  else
    0
  end
end

pub verified total def range_contains_excl?(x: Int64, lo: Int64, hi: Int64) -> res: Bool
  ensures res == (x >= lo && x < hi)

  x >= lo && x < hi
end

pub verified total def range_overlap_excl?(a_lo: Int64, a_hi: Int64, b_lo: Int64, b_hi: Int64) -> res: Bool
  requires a_lo <= a_hi && b_lo <= b_hi
  ensures  res == (a_lo < b_hi && b_lo < a_hi)

  a_lo < b_hi && b_lo < a_hi
end

pub verified total def range_sum_incl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && hi >= 0 && hi <= 1000000000
  ensures  res >= 0 && (lo > hi ==> res == 0)

  s = ((hi - lo + 1) * (lo + hi)) / 2
  if lo > hi
    0
  else
    if s < 0 then 0 else s end
  end
end

# ============================================================
# IntRange Struct
# ============================================================

pub struct IntRange
  lo: Int64
  hi: Int64
  inclusive: Bool
end

impl IntRange
  pub def inclusive(lo: Int64, hi: Int64) -> IntRange
    IntRange.new(lo: lo, hi: hi, inclusive: true)
  end

  pub def exclusive(lo: Int64, hi: Int64) -> IntRange
    IntRange.new(lo: lo, hi: hi, inclusive: false)
  end

  pub def size -> Int64
    if @inclusive
      if @lo <= @hi then @hi - @lo + 1 else 0 end
    else
      if @lo < @hi then @hi - @lo else 0 end
    end
  end

  pub def empty? -> Bool
    if @inclusive then @lo > @hi else @lo >= @hi end
  end

  pub def contains?(x: Int64) -> Bool
    if @inclusive
      x >= @lo && x <= @hi
    else
      x >= @lo && x < @hi
    end
  end

  pub def clamp(x: Int64) -> Int64
    return @lo if empty?
    max_val = if @inclusive then @hi else @hi - 1 end
    if x < @lo
      @lo
    elsif x > max_val
      max_val
    else
      x
    end
  end

  pub def inclusive? -> Bool
    @inclusive
  end

  pub def overlap?(other: IntRange) -> Bool
    return false if empty? || other.empty?
    a_end = if @inclusive then @hi + 1 else @hi end
    b_end = if other.inclusive? then other.hi + 1 else other.hi end
    @lo < b_end && other.lo < a_end
  end

  pub def to_array -> Array[Int64]
    n = size
    out = Array[Int64].with_capacity(if n > 0 then n.to_u64 else 0_u64 end)
    return out if n <= 0
    i = 0
    while i < n
      out.push!(@lo + i)
      i += 1
    end
    out
  end

  # O(1) Gauss sum (funciona también con negativos)
  pub def sum -> Int64
    n = size
    return 0 if n <= 0
    last = if @inclusive then @hi else @hi - 1 end
    s = @lo + last
    if (n % 2) == 0
      (n / 2) * s
    else
      n * (s / 2)
    end
  end

  pub def step_array(step: Int64) -> Array[Int64]
    out = Array[Int64].new
    return out if step <= 0 || empty?
    end_excl = if @inclusive then @hi + 1 else @hi end
    cur = @lo
    while cur < end_excl
      out.push!(cur)
      break if end_excl - cur <= step
      cur += step
    end
    out
  end

  pub def reverse_array -> Array[Int64]
    n = size
    out = Array[Int64].with_capacity(if n > 0 then n.to_u64 else 0_u64 end)
    return out if n <= 0
    last = if @inclusive then @hi else @hi - 1 end
    i = 0
    while i < n
      out.push!(last - i)
      i += 1
    end
    out
  end
end

pub def range_intersect(a: IntRange, b: IntRange) -> Option[IntRange]
  return None if a.empty? || b.empty?
  a_end = if a.inclusive? then a.hi + 1 else a.hi end
  b_end = if b.inclusive? then b.hi + 1 else b.hi end
  lo = if a.lo >= b.lo then a.lo else b.lo end
  hi = if a_end <= b_end then a_end else b_end end
  if lo < hi
    Some(IntRange.exclusive(lo, hi))
  else
    None
  end
end

pub def range_reverse_array(r: IntRange) -> Array[Int64]
  r.reverse_array
end
