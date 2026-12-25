# Demantoid Standard Library — Generic Hash Set (Open Addressing + Set Algebra)

module StdColSet

import std.prelude
import std.col.iter

# ============================================================
# Verified Hash Set Capacity & Probing Kernels (Formally Verified)
# ============================================================

pub verified total def set_next_cap(cap: Int64) -> res: Int64
  requires cap >= 0 && cap <= 536870912
  ensures  res >= 16 && res > cap

  if cap < 8
    16
  else
    cap * 2
  end
end

pub verified total def set_max_load(cap: Int64) -> res: Int64
  requires cap >= 16 && cap <= 1073741824
  ensures  res > 0 && res < cap

  (cap * 7) / 10
end

pub verified total def set_probe_advance(slot: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && slot >= 0 && slot < cap
  ensures  res >= 0 && res < cap

  if slot + 1 < cap
    slot + 1
  else
    0
  end
end

# ============================================================
# Private Helpers
# ============================================================

def set_next_pow2(n: Int64) -> Int64
  return 16 if n <= 16
  return 1073741824 if n >= 1073741824
  lz = Bits.clz((n - 1).to_u64)
  (1_u64 << (64_u64 - lz)).to_i64
end

# ============================================================
# Generic Open-Addressing Hash Set: Set[T: Hashable + Equatable]
# ============================================================
# Slot states: 0 = Empty, 1 = Occupied, 2 = Tombstone

pub struct Set[T: Hashable + Equatable]
  slots: Array[Option[T]]
  states: Array[UInt8]
  cap: Int64
  len: Int64
  used: Int64
end

impl[T: Hashable + Equatable] Set[T]
  pub def with_capacity(n: Int64) -> Set[T]
    need = if n <= 0 then 16 else ((n * 10) / 7) + 2 end
    c = set_next_pow2(need)
    sl = Array[Option[T]].with_capacity(c.to_u64)
    st = Array[UInt8].with_capacity(c.to_u64)
    i = 0
    while i < c
      sl.push!(None)
      st.push!(0_u8)
      i += 1
    end
    Set[T].new(slots: take sl, states: take st, cap: c, len: 0, used: 0)
  end

  pub def new -> Set[T]
    Set[T].with_capacity(16)
  end

  def find_slot(v: T) -> Int64
    mask = @cap - 1
    slot = (v.hash64 & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8
        if ev = @slots[slot]
          if ev.equals?(v)
            return slot
          end
        end
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def rehash!(new_cap: Int64)
    c = set_next_pow2(new_cap)
    mask = c - 1
    nsl = Array[Option[T]].with_capacity(c.to_u64)
    nst = Array[UInt8].with_capacity(c.to_u64)
    i = 0
    while i < c
      nsl.push!(None)
      nst.push!(0_u8)
      i += 1
    end
    new_len = 0
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          slot = (ev.hash64 & mask.to_u64).to_i64
          while nst[slot] != 0_u8
            slot = (slot + 1) & mask
          end
          nsl[slot] = Some(ev)
          nst[slot] = 1_u8
          new_len += 1
        end
      end
      i += 1
    end
    @slots = take nsl
    @states = take nst
    @cap = c
    @len = new_len
    @used = new_len
  end

  pub def add!(v: T) -> Bool
    if (@used + 1) * 10 >= @cap * 7
      next_c = if (@len + 1) * 2 >= @cap then @cap * 2 else @cap end
      rehash!(next_c)
    end
    mask = @cap - 1
    slot = (v.hash64 & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb < 0
          @used += 1
        end
        @slots[target] = Some(v)
        @states[target] = 1_u8
        @len += 1
        return true
      elsif s == 2_u8
        if first_tomb < 0
          first_tomb = slot
        end
      elsif s == 1_u8
        if ev = @slots[slot]
          if ev.equals?(v)
            return false
          end
        end
      end
      slot = (slot + 1) & mask
      step += 1
    end
    false
  end

  pub def remove!(v: T) -> Bool
    slot = find_slot(v)
    return false if slot < 0
    @slots[slot] = None
    @states[slot] = 2_u8
    @len -= 1
    true
  end

  pub def has?(v: T) -> Bool
    find_slot(v) >= 0
  end

  pub def size -> Int64
    @len
  end

  pub def len -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def to_array -> Array[T]
    out = Array[T].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          out.push!(ev)
        end
      end
      i += 1
    end
    out
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @slots[i] = None
        @states[i] = 0_u8
      end
      i += 1
    end
    @len = 0
    @used = 0
  end

  pub def union(other: Set[T]) -> Set[T]
    out = Set[T].with_capacity(@len + other.size)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          out.add!(ev)
        end
      end
      i += 1
    end
    other_arr = other.to_array
    n = other_arr.size.to_int
    j = 0
    while j < n
      out.add!(other_arr[j])
      j += 1
    end
    out
  end

  pub def intersection(other: Set[T]) -> Set[T]
    min_sz = if @len < other.size then @len else other.size end
    out = Set[T].with_capacity(min_sz)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          if other.has?(ev)
            out.add!(ev)
          end
        end
      end
      i += 1
    end
    out
  end

  pub def difference(other: Set[T]) -> Set[T]
    out = Set[T].with_capacity(@len)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          if !other.has?(ev)
            out.add!(ev)
          end
        end
      end
      i += 1
    end
    out
  end

  pub def subset?(other: Set[T]) -> Bool
    return false if @len > other.size
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          return false if !other.has?(ev)
        end
      end
      i += 1
    end
    true
  end

  pub def disjoint?(other: Set[T]) -> Bool
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          return false if other.has?(ev)
        end
      end
      i += 1
    end
    true
  end

  pub def iter -> SetIter[T]
    SetIter[T].new(items: to_array, pos: 0)
  end
end

pub struct SetIter[T]
  items: Array[T]
  pos: Int64
end

impl[T] SetIter[T]
  pub def next! -> Option[T]
    n = @items.size.to_int
    return None if @pos < 0 || @pos >= n
    v = @items[@pos]
    @pos += 1
    Some(v)
  end

  pub def remaining -> Int64
    n = @items.size.to_int
    if @pos >= n then 0 else n - @pos end
  end

  pub def empty? -> Bool
    @pos >= @items.size.to_int
  end
end

impl[T] Iterator[T] for SetIter[T]
end

impl[T] Enumerable[T] for SetIter[T]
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

impl[T: Hashable + Equatable] Enumerable[T] for Set[T]
  pub def each
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @slots[i]
          yield ev
        end
      end
      i += 1
    end
  end
end
