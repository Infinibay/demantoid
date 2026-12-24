# Demantoid Standard Library — Generic Hash Map (Open Addressing + Tombstones + Formally Verified Kernels)

module StdColMap

import std.prelude
import std.col.iter

# ============================================================
# Verified Open-Addressing Capacity & Probe Kernels (Formally Verified)
# ============================================================

pub verified total def map_next_cap(cap: Int64) -> res: Int64
  requires cap >= 0 && cap <= 1073741824
  ensures  res >= 16 && res > cap && (res % 2) == 0

  if cap < 8
    16
  else
    cap * 2
  end
end

pub verified total def map_probe_slot(base: Int64, step: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && base >= 0 && base < cap && step >= 0 && step < cap
  ensures  res >= 0 && res < cap && (base + step < cap ==> res == base + step) && (base + step >= cap ==> res == base + step - cap)

  if base < cap - step
    base + step
  else
    base - (cap - step)
  end
end

pub verified total def map_max_load(cap: Int64) -> res: Int64
  requires cap >= 16 && cap <= 1073741824
  ensures  res >= 11 && res < cap && res * 10 <= cap * 7

  (cap * 7) / 10
end

pub verified total def map_probe_advance(slot: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && slot >= 0 && slot < cap
  ensures  res >= 0 && res < cap && (cap > 1 ==> res != slot)

  if slot + 1 < cap
    slot + 1
  else
    0
  end
end

# ============================================================
# Private Helpers
# ============================================================

def next_pow2_cap(n: Int64) -> Int64
  return 16 if n <= 16
  return 1073741824 if n >= 1073741824
  lz = Bits.clz((n - 1).to_u64)
  (1_u64 << (64_u64 - lz)).to_i64
end

# ============================================================
# Generic Open-Addressing Hash Map: Map[K: Hashable + Equatable, V]
# ============================================================
# Slot states: 0 = Empty, 1 = Occupied, 2 = Tombstone

pub struct Map[K: Hashable + Equatable, V]
  keys_buf: Array[Option[K]]
  vals_buf: Array[Option[V]]
  states: Array[UInt8]
  cap: Int64
  len: Int64
  used: Int64
end

impl[K: Hashable + Equatable, V] Map[K, V]
  pub def with_capacity(n: Int64) -> Map[K, V]
    need = if n <= 0 then 16 else ((n * 10) / 7) + 2 end
    c = next_pow2_cap(need)
    kb = Array[Option[K]].with_capacity(c.to_u64)
    vb = Array[Option[V]].with_capacity(c.to_u64)
    st = Array[UInt8].with_capacity(c.to_u64)
    i = 0
    while i < c
      kb.push!(None)
      vb.push!(None)
      st.push!(0_u8)
      i += 1
    end
    Map[K, V].new(keys_buf: take kb, vals_buf: take vb, states: take st, cap: c, len: 0, used: 0)
  end

  pub def new -> Map[K, V]
    Map[K, V].with_capacity(16)
  end

  def find_slot(k: K) -> Int64
    mask = @cap - 1
    slot = (k.hash64 & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8
        if ek = @keys_buf[slot]
          if ek.equals?(k)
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
    c = next_pow2_cap(new_cap)
    mask = c - 1
    nkb = Array[Option[K]].with_capacity(c.to_u64)
    nvb = Array[Option[V]].with_capacity(c.to_u64)
    nst = Array[UInt8].with_capacity(c.to_u64)
    i = 0
    while i < c
      nkb.push!(None)
      nvb.push!(None)
      nst.push!(0_u8)
      i += 1
    end
    new_len = 0
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ek = @keys_buf[i]
          if ev = @vals_buf[i]
            slot = (ek.hash64 & mask.to_u64).to_i64
            while nst[slot] != 0_u8
              slot = (slot + 1) & mask
            end
            nkb[slot] = Some(ek)
            nvb[slot] = Some(ev)
            nst[slot] = 1_u8
            new_len += 1
          end
        end
      end
      i += 1
    end
    @keys_buf = take nkb
    @vals_buf = take nvb
    @states = take nst
    @cap = c
    @len = new_len
    @used = new_len
  end

  pub def set!(k: K, v: V)
    if (@used + 1) > map_max_load(@cap)
      next_c = if (@len + 1) * 2 >= @cap then map_next_cap(@cap) else @cap end
      rehash!(next_c)
    end
    mask = @cap - 1
    slot = (k.hash64 & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb < 0
          @used += 1
        end
        @keys_buf[target] = Some(k)
        @vals_buf[target] = Some(v)
        @states[target] = 1_u8
        @len += 1
        return
      elsif s == 2_u8
        if first_tomb < 0
          first_tomb = slot
        end
      elsif s == 1_u8
        if ek = @keys_buf[slot]
          if ek.equals?(k)
            @vals_buf[slot] = Some(v)
            return
          end
        end
      end
      slot = (slot + 1) & mask
      step += 1
    end
  end

  pub def get(k: K) -> Option[V]
    slot = find_slot(k)
    return None if slot < 0
    @vals_buf[slot]
  end

  pub def get_or(k: K, fallback: V) -> V
    slot = find_slot(k)
    return fallback if slot < 0
    if v = @vals_buf[slot]
      v
    else
      fallback
    end
  end

  pub def has?(k: K) -> Bool
    find_slot(k) >= 0
  end

  pub def delete!(k: K) -> Option[V]
    slot = find_slot(k)
    return None if slot < 0
    old_val = @vals_buf[slot]
    @keys_buf[slot] = None
    @vals_buf[slot] = None
    @states[slot] = 2_u8
    @len -= 1
    old_val
  end

  pub def keys -> Array[K]
    out = Array[K].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ek = @keys_buf[i]
          out.push!(ek)
        end
      end
      i += 1
    end
    out
  end

  pub def values -> Array[V]
    out = Array[V].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ev = @vals_buf[i]
          out.push!(ev)
        end
      end
      i += 1
    end
    out
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @keys_buf[i] = None
        @vals_buf[i] = None
        @states[i] = 0_u8
      end
      i += 1
    end
    @len = 0
    @used = 0
  end

  pub def iter -> MapIter[K, V]
    ks = Array[K].with_capacity(@len.to_u64)
    vs = Array[V].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ek = @keys_buf[i]
          if ev = @vals_buf[i]
            ks.push!(ek)
            vs.push!(ev)
          end
        end
      end
      i += 1
    end
    MapIter[K, V].new(keys: take ks, vals: take vs, pos: 0)
  end
end

pub struct MapIter[K, V]
  keys: Array[K]
  vals: Array[V]
  pos: Int64
end

impl[K, V] MapIter[K, V]
  pub def next! -> Option[(K, V)]
    n = @keys.size.to_int
    return None if @pos < 0 || @pos >= n
    k = @keys[@pos]
    v = @vals[@pos]
    @pos += 1
    Some((k, v))
  end

  pub def remaining -> Int64
    n = @keys.size.to_int
    if @pos >= n then 0 else n - @pos end
  end

  pub def empty? -> Bool
    @pos >= @keys.size.to_int
  end
end

impl[K, V] Iterator[(K, V)] for MapIter[K, V]
end

impl[K, V] Enumerable[(K, V)] for MapIter[K, V]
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

impl[K: Hashable + Equatable, V] Enumerable[(K, V)] for Map[K, V]
  pub def each
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        if ek = @keys_buf[i]
          if ev = @vals_buf[i]
            yield((ek, ev))
          end
        end
      end
      i += 1
    end
  end
end

# ============================================================
# Tally & Group-By Helpers
# ============================================================

pub def tally[K: Hashable + Equatable](items: Array[K]) -> Map[K, Int64]
  n = items.size.to_int
  m = Map[K, Int64].with_capacity(if n > 0 then n else 16 end)
  i = 0
  while i < n
    k = items[i]
    cur = m.get_or(k, 0)
    m.set!(k, cur + 1)
    i += 1
  end
  m
end

pub def group_by[T, K: Hashable + Equatable](items: Array[T]) -> Map[K, Array[T]]
  n = items.size.to_int
  m = Map[K, Array[T]].with_capacity(if n > 0 then n else 16 end)
  i = 0
  while i < n
    item = items[i]
    k = yield(item)
    if bucket = m.delete!(k)
      bucket.push!(item)
      m.set!(k, take bucket)
    else
      arr = Array[T].new
      arr.push!(item)
      m.set!(k, take arr)
    end
    i += 1
  end
  m
end
