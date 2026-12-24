# Demantoid Standard Library — IntRange (O(1) Gauss Sum, Range Arithmetic & RangeIter)

module StdColRange

import std.col.iter

# ============================================================
# Verified Range Arithmetic & O(1) Gauss Sum Kernels (Formally Verified)
# ============================================================

pub verified total def range_len_excl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 0 && (lo < hi ==> lo + res == hi) && (lo >= hi ==> res == 0)

  if lo < hi
    hi - lo
  else
    0
  end
end

pub verified total def range_len_incl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 0 && (lo <= hi ==> lo + res == hi + 1) && (lo > hi ==> res == 0)

  if lo <= hi
    hi - lo + 1
  else
    0
  end
end

pub verified total def range_sum_incl(lo: Int64, hi: Int64) -> res: Int64
  requires lo >= 0 && hi >= 0 && hi <= 1000000000
  ensures  res >= 0 && (lo > hi ==> res == 0) && (lo == hi ==> res == lo)

  if lo > hi
    0
  else
    s = ((hi - lo + 1) * (lo + hi)) / 2
    if s < 0 then 0 else s end
  end
end

pub verified total def range_clamp_bound(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi && (x >= lo && x <= hi ==> res == x)

  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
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

  pub verified total def empty? -> res: Bool
    ensures @inclusive ==> (res == (@lo > @hi))
    ensures !@inclusive ==> (res == (@lo >= @hi))

    if @inclusive then @lo > @hi else @lo >= @hi end
  end

  pub verified total def inclusive? -> res: Bool
    ensures res == @inclusive

    @inclusive
  end

  pub verified total def contains?(x: Int64) -> res: Bool
    ensures @inclusive ==> (res == (x >= @lo && x <= @hi))
    ensures !@inclusive ==> (res == (x >= @lo && x < @hi))

    if @inclusive
      x >= @lo && x <= @hi
    else
      x >= @lo && x < @hi
    end
  end

  pub def clamp(x: Int64) -> Int64
    return @lo if empty?
    max_val = if @inclusive then @hi else @hi - 1 end
    range_clamp_bound(x, @lo, max_val)
  end

  pub def overlap?(other: IntRange) -> Bool
    return false if empty? || other.empty?
    a_last = if @inclusive then @hi else @hi - 1 end
    b_last = if other.inclusive? then other.hi else other.hi - 1 end
    @lo <= b_last && other.lo <= a_last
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

  # O(1) Gauss sum (works for negative ranges as well)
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

  pub def iter -> RangeIter
    if empty?
      RangeIter.new(cur: 0, stop: 0, step: 1)
    elsif @inclusive
      RangeIter.new(cur: @lo, stop: @hi + 1, step: 1)
    else
      RangeIter.new(cur: @lo, stop: @hi, step: 1)
    end
  end

  pub def step_array(step: Int64) -> Array[Int64]
    out = Array[Int64].new
    return out if step <= 0 || empty?
    last = if @inclusive then @hi else @hi - 1 end
    cur = @lo
    while true
      out.push!(cur)
      break if cur > Int64::MAX - step
      cur += step
      break if cur > last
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

impl Enumerable[Int64] for IntRange
  pub def each
    return if empty?
    last = if @inclusive then @hi else @hi - 1 end
    cur = @lo
    while true
      yield cur
      break if cur == last
      cur += 1
    end
  end
end

pub def intersect(a: IntRange, b: IntRange) -> Option[IntRange]
  return None if a.empty? || b.empty?
  a_last = if a.inclusive? then a.hi else a.hi - 1 end
  b_last = if b.inclusive? then b.hi else b.hi - 1 end
  lo = if a.lo >= b.lo then a.lo else b.lo end
  hi = if a_last <= b_last then a_last else b_last end
  if lo <= hi
    Some(IntRange.inclusive(lo, hi))
  else
    None
  end
end
