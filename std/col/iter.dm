# Demantoid Standard Library — Generic Iterators
# Iterator[T] trait, RangeIter, ArrayIter[T], and range helpers.

module StdColIter

import std.prelude

# ============================================================
# Iterator Trait
# ============================================================

pub trait Iterator[T]
  def next! -> Option[T]
end

# ============================================================
# RangeIter — Lazy Half-Open / Stepped Integer Iterator
# ============================================================

pub struct RangeIter
  cur: Int64
  stop: Int64
  step: Int64
end

impl RangeIter
  pub def from_bounds(start: Int64, stop: Int64, step: Int64) -> RangeIter
    RangeIter.new(cur: start, stop: stop, step: step)
  end

  pub def next! -> Option[Int64]
    if @step > 0
      return None if @cur >= @stop
      v = @cur
      if @stop - @cur <= @step
        @cur = @stop
      else
        @cur += @step
      end
      Some(v)
    elsif @step < 0
      return None if @cur <= @stop
      v = @cur
      dist = @cur - @stop
      neg_step = 0 - @step
      if dist <= neg_step
        @cur = @stop
      else
        @cur += @step
      end
      Some(v)
    else
      None
    end
  end

  pub def empty? -> Bool
    if @step > 0
      @cur >= @stop
    elsif @step < 0
      @cur <= @stop
    else
      true
    end
  end

  pub def remaining -> Int64
    count_range(@cur, @stop, @step)
  end

  pub def to_array! -> Array[Int64]
    rem = remaining
    out = Array[Int64].with_capacity(if rem > 0 then rem.to_u64 else 0_u64 end)
    while true
      item = next!
      if v = item
        out.push!(v)
      else
        break
      end
    end
    out
  end

  pub def sum! -> Int64
    total = 0
    while true
      item = next!
      if v = item
        total += v
      else
        break
      end
    end
    total
  end

  pub def count! -> Int64
    n = 0
    while true
      item = next!
      if item.some?
        n += 1
      else
        break
      end
    end
    n
  end
end

# ============================================================
# ArrayIter[T] — Generic Index-Backed Array Iterator
# ============================================================

pub struct ArrayIter[T]
  items: Array[T]
  pos: Int64
end

impl[T] ArrayIter[T]
  pub def from_array(items: Array[T]) -> ArrayIter[T]
    n = items.size.to_int
    buf = Array[T].with_capacity(n.to_u64)
    i = 0
    while i < n
      buf.push!(items[i])
      i += 1
    end
    ArrayIter[T].new(items: take buf, pos: 0)
  end

  pub def next! -> Option[T]
    n = @items.size.to_int
    return None if @pos < 0 || @pos >= n
    v = @items[@pos]
    @pos += 1
    Some(v)
  end

  pub def peek -> Option[T]
    n = @items.size.to_int
    return None if @pos < 0 || @pos >= n
    Some(@items[@pos])
  end

  pub def remaining -> Int64
    n = @items.size.to_int
    if @pos >= n then 0 else n - @pos end
  end

  pub def empty? -> Bool
    @pos >= @items.size.to_int
  end

  pub def reset!
    @pos = 0
  end
end

# ============================================================
# Constructors & Helpers
# ============================================================

pub def range_iter(start: Int64, stop: Int64) -> RangeIter
  RangeIter.new(cur: start, stop: stop, step: 1)
end

pub def range_iter_step(start: Int64, stop: Int64, step: Int64) -> RangeIter
  RangeIter.new(cur: start, stop: stop, step: step)
end

pub def array_iter[T](items: Array[T]) -> ArrayIter[T]
  ArrayIter[T].from_array(items)
end

pub def count_range(start: Int64, stop: Int64, step: Int64) -> Int64
  if step > 0
    return 0 if start >= stop
    ((stop - start - 1) / step) + 1
  elsif step < 0
    return 0 if start <= stop
    neg_step = 0 - step
    ((start - stop - 1) / neg_step) + 1
  else
    0
  end
end
