# Demantoid Standard Library — Generic Iterators & Enumerable[T]
# Iterator[T] trait, Enumerable[T] zero-GC default methods, RangeIter, ArrayIter[T],
# zero-alloc lazy iterator adapters (TakeIter, DropIter, StepByIter, ZipIter, EnumerateIter),
# and range helpers.

module StdColIter

import std.prelude

# ============================================================
# Verified Iterator Remaining & Step Kernels (Formally Verified)
# ============================================================

pub verified total def iter_remaining(pos: Int64, len: Int64) -> res: Int64
  requires pos >= 0 && len >= 0
  ensures  res >= 0 && (pos >= len ==> res == 0) && (pos < len ==> pos + res == len)

  if pos >= len
    0
  else
    len - pos
  end
end

pub verified total def iter_step_count(len: Int64, step: Int64) -> res: Int64
  requires len >= 0 && step > 0 && len <= 1000000000 && step <= 1000000000
  ensures  res >= 0 && (len == 0 ==> res == 0)

  if len == 0
    0
  else
    ((len - 1) / step) + 1
  end
end

# ============================================================
# Iterator Trait
# ============================================================

pub trait Iterator[T]
  def next! -> Option[T]
end

# ============================================================
# Enumerable[T] Trait — Ruby-Grade Zero-GC Default Methods
# ============================================================

pub trait Enumerable[T]
  def each

  pub def each_with_index
    i = 0
    each do |x|
      yield(x, i)
      i += 1
    end
  end

  pub def to_a -> Array[T]
    out = Array[T].new
    each do |x|
      out.push!(x)
    end
    out
  end

  pub def first -> Option[T]
    each do |x|
      return Some(x)
    end
    None
  end

  pub def map[U] -> Array[U]
    out = Array[U].new
    each do |x|
      out.push!(yield(x))
    end
    out
  end

  pub def select -> Array[T]
    out = Array[T].new
    each do |x|
      if yield(x)
        out.push!(x)
      end
    end
    out
  end

  pub def reject -> Array[T]
    out = Array[T].new
    each do |x|
      if !yield(x)
        out.push!(x)
      end
    end
    out
  end

  pub def reduce[A](init: A) -> A
    acc = init
    each do |x|
      acc = yield(acc, x)
    end
    acc
  end

  pub def inject[A](init: A) -> A
    acc = init
    each do |x|
      acc = yield(acc, x)
    end
    acc
  end

  pub def find -> Option[T]
    each do |x|
      if yield(x)
        return Some(x)
      end
    end
    None
  end

  pub def any? -> Bool
    each do |x|
      if yield(x)
        return true
      end
    end
    false
  end

  pub def all? -> Bool
    each do |x|
      if !yield(x)
        return false
      end
    end
    true
  end

  pub def none? -> Bool
    each do |x|
      if yield(x)
        return false
      end
    end
    true
  end

  pub def count -> Int64
    n = 0
    each do |_x|
      n += 1
    end
    n
  end

  pub def count_if -> Int64
    n = 0
    each do |x|
      if yield(x)
        n += 1
      end
    end
    n
  end

  pub def take(n: Int64) -> Array[T]
    out = Array[T].new
    return out if n <= 0
    i = 0
    each do |x|
      break if i >= n
      out.push!(x)
      i += 1
    end
    out
  end

  pub def drop(n: Int64) -> Array[T]
    out = Array[T].new
    skip = if n < 0 then 0 else n end
    i = 0
    each do |x|
      if i >= skip
        out.push!(x)
      end
      i += 1
    end
    out
  end

  pub def flat_map[U] -> Array[U]
    out = Array[U].new
    each do |x|
      sub = yield(x)
      for y in sub
        out.push!(y)
      end
    end
    out
  end

  pub def min_by[K: Comparable] -> Option[T]
    best: Option[T] = None
    best_key: Option[K] = None
    each do |x|
      k = yield(x)
      match best_key
        when Some(bk)
          if k.compare(bk) < 0
            best = Some(x)
            best_key = Some(k)
          end
        when None
          best = Some(x)
          best_key = Some(k)
      end
    end
    best
  end

  pub def max_by[K: Comparable] -> Option[T]
    best: Option[T] = None
    best_key: Option[K] = None
    each do |x|
      k = yield(x)
      match best_key
        when Some(bk)
          if k.compare(bk) > 0
            best = Some(x)
            best_key = Some(k)
          end
        when None
          best = Some(x)
          best_key = Some(k)
      end
    end
    best
  end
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

  pub def take_iter(n: Int64) -> TakeIter[RangeIter, Int64]
    TakeIter[RangeIter, Int64].from_iter(RangeIter.new(cur: @cur, stop: @stop, step: @step), n)
  end

  pub def drop_iter(n: Int64) -> DropIter[RangeIter, Int64]
    DropIter[RangeIter, Int64].from_iter(RangeIter.new(cur: @cur, stop: @stop, step: @step), n)
  end

  pub def step_by(s: Int64) -> StepByIter[RangeIter, Int64]
    StepByIter[RangeIter, Int64].from_iter(RangeIter.new(cur: @cur, stop: @stop, step: @step), s)
  end

  pub def enumerate -> EnumerateIter[RangeIter, Int64]
    EnumerateIter[RangeIter, Int64].from_iter(RangeIter.new(cur: @cur, stop: @stop, step: @step))
  end
end

impl Iterator[Int64] for RangeIter
end

impl Enumerable[Int64] for RangeIter
  pub def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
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

  def clone_iter -> ArrayIter[T]
    n = @items.size.to_int
    buf = Array[T].with_capacity(n.to_u64)
    i = 0
    while i < n
      buf.push!(@items[i])
      i += 1
    end
    ArrayIter[T].new(items: take buf, pos: @pos)
  end

  pub def take_iter(n: Int64) -> TakeIter[ArrayIter[T], T]
    TakeIter[ArrayIter[T], T].from_iter(clone_iter, n)
  end

  pub def drop_iter(n: Int64) -> DropIter[ArrayIter[T], T]
    DropIter[ArrayIter[T], T].from_iter(clone_iter, n)
  end

  pub def step_by(s: Int64) -> StepByIter[ArrayIter[T], T]
    StepByIter[ArrayIter[T], T].from_iter(clone_iter, s)
  end

  pub def enumerate -> EnumerateIter[ArrayIter[T], T]
    EnumerateIter[ArrayIter[T], T].from_iter(clone_iter)
  end
end

impl[T] Iterator[T] for ArrayIter[T]
end

impl[T] Enumerable[T] for ArrayIter[T]
  pub def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
  end
end

# ============================================================
# Zero-Alloc Lazy Iterator Adapters
# ============================================================

pub struct TakeIter[I, T]
  inner: I
  remaining: Int64
end

impl[I, T] TakeIter[I, T]
  pub def from_iter(inner: I, n: Int64) -> TakeIter[I, T]
    rem = if n < 0 then 0 else n end
    TakeIter[I, T].new(inner: take inner, remaining: rem)
  end

  pub def next! -> Option[T]
    return None if @remaining <= 0
    @remaining -= 1
    @inner.next!
  end

  pub def enumerate -> EnumerateIter[TakeIter[I, T], T]
    EnumerateIter[TakeIter[I, T], T].from_iter(TakeIter[I, T].new(inner: @inner, remaining: @remaining))
  end
end

impl[I, T] Iterator[T] for TakeIter[I, T]
end

impl[I, T] Enumerable[T] for TakeIter[I, T]
  pub def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
  end
end

pub struct DropIter[I, T]
  inner: I
  to_drop: Int64
end

impl[I, T] DropIter[I, T]
  pub def from_iter(inner: I, n: Int64) -> DropIter[I, T]
    skip = if n < 0 then 0 else n end
    DropIter[I, T].new(inner: take inner, to_drop: skip)
  end

  pub def next! -> Option[T]
    while @to_drop > 0
      @to_drop -= 1
      if @inner.next!.none?
        @to_drop = 0
        return None
      end
    end
    @inner.next!
  end

  pub def enumerate -> EnumerateIter[DropIter[I, T], T]
    EnumerateIter[DropIter[I, T], T].from_iter(DropIter[I, T].new(inner: @inner, to_drop: @to_drop))
  end
end

impl[I, T] Iterator[T] for DropIter[I, T]
end

impl[I, T] Enumerable[T] for DropIter[I, T]
  pub def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
  end
end

pub struct StepByIter[I, T]
  inner: I
  step: Int64
  first_done: Bool
end

impl[I, T] StepByIter[I, T]
  pub def from_iter(inner: I, step: Int64) -> StepByIter[I, T]
    s = if step <= 0 then 1 else step end
    StepByIter[I, T].new(inner: take inner, step: s, first_done: false)
  end

  pub def next! -> Option[T]
    if !@first_done
      @first_done = true
      return @inner.next!
    end
    skip = @step - 1
    i = 0
    while i < skip
      return None if @inner.next!.none?
      i += 1
    end
    @inner.next!
  end

  pub def enumerate -> EnumerateIter[StepByIter[I, T], T]
    EnumerateIter[StepByIter[I, T], T].from_iter(StepByIter[I, T].new(inner: @inner, step: @step, first_done: @first_done))
  end
end

impl[I, T] Iterator[T] for StepByIter[I, T]
end

impl[I, T] Enumerable[T] for StepByIter[I, T]
  pub def each
    while true
      if v = next!
        yield v
      else
        break
      end
    end
  end
end

pub struct ZipIter[A, B, IA, IB]
  first: IA
  second: IB
end

impl[A, B, IA, IB] ZipIter[A, B, IA, IB]
  pub def from_iters(a: IA, b: IB) -> ZipIter[A, B, IA, IB]
    ZipIter[A, B, IA, IB].new(first: take a, second: take b)
  end

  pub def next! -> Option[(A, B)]
    if va = @first.next!
      if vb = @second.next!
        return Some((va, vb))
      end
    end
    None
  end

  pub def take_n(n: Int64) -> TakeIter[ZipIter[A, B, IA, IB], (A, B)]
    TakeIter[ZipIter[A, B, IA, IB], (A, B)].from_iter(ZipIter[A, B, IA, IB].new(first: @first, second: @second), n)
  end

  pub def drop_n(n: Int64) -> DropIter[ZipIter[A, B, IA, IB], (A, B)]
    DropIter[ZipIter[A, B, IA, IB], (A, B)].from_iter(ZipIter[A, B, IA, IB].new(first: @first, second: @second), n)
  end

  pub def step_by(s: Int64) -> StepByIter[ZipIter[A, B, IA, IB], (A, B)]
    StepByIter[ZipIter[A, B, IA, IB], (A, B)].from_iter(ZipIter[A, B, IA, IB].new(first: @first, second: @second), s)
  end

  pub def enumerate -> EnumerateIter[ZipIter[A, B, IA, IB], (A, B)]
    EnumerateIter[ZipIter[A, B, IA, IB], (A, B)].from_iter(ZipIter[A, B, IA, IB].new(first: @first, second: @second))
  end
end

impl[A, B, IA, IB] Iterator[(A, B)] for ZipIter[A, B, IA, IB]
end

impl[A, B, IA, IB] Enumerable[(A, B)] for ZipIter[A, B, IA, IB]
  pub def each
    while true
      if pair = next!
        yield pair
      else
        break
      end
    end
  end
end

pub struct EnumerateIter[I, T]
  inner: I
  idx: Int64
end

impl[I, T] EnumerateIter[I, T]
  pub def from_iter(inner: I) -> EnumerateIter[I, T]
    EnumerateIter[I, T].new(inner: take inner, idx: 0)
  end

  pub def next! -> Option[(Int64, T)]
    if v = @inner.next!
      cur = @idx
      @idx += 1
      Some((cur, v))
    else
      None
    end
  end
end

impl[I, T] Iterator[(Int64, T)] for EnumerateIter[I, T]
end

impl[I, T] Enumerable[(Int64, T)] for EnumerateIter[I, T]
  pub def each
    while true
      if pair = next!
        yield pair
      else
        break
      end
    end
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

pub def take_iter[I: Iterator[T], T](iter: I, n: Int64) -> TakeIter[I, T]
  TakeIter[I, T].from_iter(take iter, n)
end

pub def drop_iter[I: Iterator[T], T](iter: I, n: Int64) -> DropIter[I, T]
  DropIter[I, T].from_iter(take iter, n)
end

pub def step_by_iter[I: Iterator[T], T](iter: I, step: Int64) -> StepByIter[I, T]
  StepByIter[I, T].from_iter(take iter, step)
end

pub def zip_iter[A, B, IA: Iterator[A], IB: Iterator[B]](a: IA, b: IB) -> ZipIter[A, B, IA, IB]
  ZipIter[A, B, IA, IB].from_iters(take a, take b)
end

pub def enumerate_iter[I: Iterator[T], T](iter: I) -> EnumerateIter[I, T]
  EnumerateIter[I, T].from_iter(take iter)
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
