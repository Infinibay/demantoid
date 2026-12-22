# Demantoid Standard Library — Hash Maps (SipHash-2-4 Keyed StrMap, IntMap, FloatMap, IntIntMap + Lean 4 Kernels)

module StdMap

# ============================================================
# Verified Open-Addressing Table Kernels (Lean 4)
# ============================================================

pub verified total def map_next_cap(cap: Int64) -> res: Int64
  requires cap >= 0 && cap <= 1073741824
  ensures  res >= 16 && res > cap

  if cap < 8
    16
  else
    cap * 2
  end
end

pub verified total def map_probe_slot(base: Int64, step: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && base >= 0 && base < cap && step >= 0 && step < cap
  ensures  res >= 0 && res < cap

  if base + step < cap
    base + step
  else
    base + step - cap
  end
end

pub verified total def map_needs_grow?(used: Int64, cap: Int64) -> res: Bool
  requires cap > 0 && used >= 0 && used <= 1000000000 && cap <= 1000000000
  ensures  res == (used * 10 >= cap * 7)

  used * 10 >= cap * 7
end

# ============================================================
# SipHash-2-4 Keyed Hash (HashDoS-Resistant) & Helpers
# ============================================================

def map_rotl64(x: UInt64, b: UInt64) -> UInt64
  (x << b) | (x >> (64_u64 - b))
end

def map_sipround(mut v0: UInt64, mut v1: UInt64, mut v2: UInt64, mut v3: UInt64)
  v0 = v0 + v1
  v1 = map_rotl64(v1, 13_u64) ^ v0
  v0 = map_rotl64(v0, 32_u64)
  v2 = v2 + v3
  v3 = map_rotl64(v3, 16_u64) ^ v2
  v0 = v0 + v3
  v3 = map_rotl64(v3, 21_u64) ^ v0
  v2 = v2 + v1
  v1 = map_rotl64(v1, 17_u64) ^ v2
  v2 = map_rotl64(v2, 32_u64)
end

pub def map_siphash24(s: Str, k0: UInt64, k1: UInt64) -> UInt64
  v0 = 0x736f6d6570736575_u64 ^ k0
  v1 = 0x646f72616e646f6d_u64 ^ k1
  v2 = 0x6c7967656e657261_u64 ^ k0
  v3 = 0x7465646279746573_u64 ^ k1

  len = s.size.to_int
  full_end = (len / 8) * 8
  i = 0
  while i < full_end
    m = s.byte_at(i).to_u64 |
    (s.byte_at(i + 1).to_u64 << 8_u64) |
    (s.byte_at(i + 2).to_u64 << 16_u64) |
    (s.byte_at(i + 3).to_u64 << 24_u64) |
    (s.byte_at(i + 4).to_u64 << 32_u64) |
    (s.byte_at(i + 5).to_u64 << 40_u64) |
    (s.byte_at(i + 6).to_u64 << 48_u64) |
    (s.byte_at(i + 7).to_u64 << 56_u64)
    v3 = v3 ^ m
    map_sipround(mut v0, mut v1, mut v2, mut v3)
    map_sipround(mut v0, mut v1, mut v2, mut v3)
    v0 = v0 ^ m
    i += 8
  end

  b = (len.to_u64 & 0xFF_u64) << 56_u64
  rem = len - full_end
  if rem >= 7
    b = b | (s.byte_at(full_end + 6).to_u64 << 48_u64)
  end
  if rem >= 6
    b = b | (s.byte_at(full_end + 5).to_u64 << 40_u64)
  end
  if rem >= 5
    b = b | (s.byte_at(full_end + 4).to_u64 << 32_u64)
  end
  if rem >= 4
    b = b | (s.byte_at(full_end + 3).to_u64 << 24_u64)
  end
  if rem >= 3
    b = b | (s.byte_at(full_end + 2).to_u64 << 16_u64)
  end
  if rem >= 2
    b = b | (s.byte_at(full_end + 1).to_u64 << 8_u64)
  end
  if rem >= 1
    b = b | s.byte_at(full_end).to_u64
  end

  v3 = v3 ^ b
  map_sipround(mut v0, mut v1, mut v2, mut v3)
  map_sipround(mut v0, mut v1, mut v2, mut v3)
  v0 = v0 ^ b

  v2 = v2 ^ 0xff_u64
  map_sipround(mut v0, mut v1, mut v2, mut v3)
  map_sipround(mut v0, mut v1, mut v2, mut v3)
  map_sipround(mut v0, mut v1, mut v2, mut v3)
  map_sipround(mut v0, mut v1, mut v2, mut v3)

  v0 ^ v1 ^ v2 ^ v3
end

pub def map_hash_i64_seeded(v: Int64, k0: UInt64, k1: UInt64) -> UInt64
  x = (v.to_u64 ^ k0) + 0x9e3779b97f4a7c15_u64
  x = (x ^ (x >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
  x = ((x ^ k1) ^ (x >> 27_u64)) * 0x94d049bb133111eb_u64
  x ^ (x >> 31_u64)
end

def map_default_k0 -> UInt64
  0x0706050403020100_u64
end

def map_default_k1 -> UInt64
  0x0f0e0d0c0b0a0908_u64
end

def map_initial_cap(n: Int64) -> Int64
  cap = 16
  target = if n <= 0 then 16 else (n * 10) / 7 + 2 end
  while cap < target && cap < 1073741824
    cap = cap * 2
  end
  cap
end

# ============================================================
# StrMap: Str -> String (Open-Addressing Linear Probing + SipHash-2-4)
# states: 0 = empty, 1 = occupied, 2 = tombstone
# ============================================================

pub struct StrMap
  keys: Array[String]
  vals: Array[String]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
  seed0: UInt64
  seed1: UInt64
end

impl StrMap
  pub def with_capacity_and_keys(n: Int64, k0: UInt64, k1: UInt64) -> StrMap
    cap = map_initial_cap(n)
    ks = Array[String].with_capacity(cap.to_u64)
    vs = Array[String].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    empty_s = ""
    i = 0
    while i < cap
      ks.push!(empty_s)
      vs.push!(empty_s)
      st.push!(0_u8)
      i += 1
    end
    StrMap.new(keys: take ks, vals: take vs, states: take st, len: 0, tombstones: 0, cap: cap, seed0: k0, seed1: k1)
  end

  pub def with_capacity(n: Int64) -> StrMap
    StrMap.with_capacity_and_keys(n, map_default_k0, map_default_k1)
  end

  pub def with_seed(seed: UInt64) -> StrMap
    StrMap.with_capacity_and_keys(16, seed, seed ^ 0x9e3779b97f4a7c15_u64)
  end

  pub def with_keys(k0: UInt64, k1: UInt64) -> StrMap
    StrMap.with_capacity_and_keys(16, k0, k1)
  end

  pub def new -> StrMap
    StrMap.with_capacity(16)
  end

  def find_slot(k: Str) -> Int64
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot].as_str == k
        return slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def grow!
    new_cap = if @cap < 8 then 16 else @cap * 2 end
    new_mask = new_cap - 1
    new_ks = Array[String].with_capacity(new_cap.to_u64)
    new_vs = Array[String].with_capacity(new_cap.to_u64)
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    empty_s = ""
    i = 0
    while i < new_cap
      new_ks.push!(empty_s)
      new_vs.push!(empty_s)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        k_str = @keys[i].as_str
        slot = (map_siphash24(k_str, @seed0, @seed1) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = @keys[i]
        new_vs[slot] = @vals[i]
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @vals = take new_vs
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def set!(k: Str, v: Str)
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k.to_string
        @vals[target] = v.to_string
        @states[target] = 1_u8
        @len += 1
        return
      elsif s == 1_u8 && @keys[slot].as_str == k
        @vals[slot] = v.to_string
        return
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k.to_string
      @vals[first_tomb] = v.to_string
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
  end

  pub def get(k: Str) -> String
    slot = find_slot(k)
    if slot < 0 then "" else @vals[slot].to_string end
  end

  pub def get_or(k: Str, fallback: Str) -> String
    slot = find_slot(k)
    if slot < 0 then fallback.to_string else @vals[slot].to_string end
  end

  pub def get_opt(k: Str) -> Option[String]
    slot = find_slot(k)
    if slot < 0 then None else Some(@vals[slot].to_string) end
  end

  pub def has?(k: Str) -> Bool
    find_slot(k) >= 0
  end

  pub def delete!(k: Str) -> Bool
    slot = find_slot(k)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = ""
    @vals[slot] = ""
    @len -= 1
    @tombstones += 1
    true
  end

  pub def merge!(other: StrMap)
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        set!(other.keys[i].as_str, other.vals[i].as_str)
      end
      i += 1
    end
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def keys -> Array[String]
    out = Array[String].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@keys[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def values -> Array[String]
    out = Array[String].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@vals[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = ""
        @vals[i] = ""
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end
end

# ============================================================
# IntMap: Str -> Int64 (with .inc!, .get_opt, .merge!, SipHash-2-4)
# ============================================================

pub struct IntMap
  keys: Array[String]
  vals: Array[Int64]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
  seed0: UInt64
  seed1: UInt64
end

impl IntMap
  pub def with_capacity_and_keys(n: Int64, k0: UInt64, k1: UInt64) -> IntMap
    cap = map_initial_cap(n)
    ks = Array[String].with_capacity(cap.to_u64)
    vs = Array[Int64].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    empty_s = ""
    i = 0
    while i < cap
      ks.push!(empty_s)
      vs.push!(0)
      st.push!(0_u8)
      i += 1
    end
    IntMap.new(keys: take ks, vals: take vs, states: take st, len: 0, tombstones: 0, cap: cap, seed0: k0, seed1: k1)
  end

  pub def with_capacity(n: Int64) -> IntMap
    IntMap.with_capacity_and_keys(n, map_default_k0, map_default_k1)
  end

  pub def with_seed(seed: UInt64) -> IntMap
    IntMap.with_capacity_and_keys(16, seed, seed ^ 0x9e3779b97f4a7c15_u64)
  end

  pub def with_keys(k0: UInt64, k1: UInt64) -> IntMap
    IntMap.with_capacity_and_keys(16, k0, k1)
  end

  pub def new -> IntMap
    IntMap.with_capacity(16)
  end

  def find_slot(k: Str) -> Int64
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot].as_str == k
        return slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def grow!
    new_cap = if @cap < 8 then 16 else @cap * 2 end
    new_mask = new_cap - 1
    new_ks = Array[String].with_capacity(new_cap.to_u64)
    new_vs = Array[Int64].with_capacity(new_cap.to_u64)
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    empty_s = ""
    i = 0
    while i < new_cap
      new_ks.push!(empty_s)
      new_vs.push!(0)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        k_str = @keys[i].as_str
        slot = (map_siphash24(k_str, @seed0, @seed1) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = @keys[i]
        new_vs[slot] = @vals[i]
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @vals = take new_vs
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def set!(k: Str, v: Int64)
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k.to_string
        @vals[target] = v
        @states[target] = 1_u8
        @len += 1
        return
      elsif s == 1_u8 && @keys[slot].as_str == k
        @vals[slot] = v
        return
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k.to_string
      @vals[first_tomb] = v
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
  end

  pub def inc!(k: Str, delta: Int64) -> Int64
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k.to_string
        @vals[target] = delta
        @states[target] = 1_u8
        @len += 1
        return delta
      elsif s == 1_u8 && @keys[slot].as_str == k
        nv = @vals[slot] + delta
        @vals[slot] = nv
        return nv
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k.to_string
      @vals[first_tomb] = delta
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
    delta
  end

  pub def get(k: Str) -> Int64
    slot = find_slot(k)
    if slot < 0 then 0 else @vals[slot] end
  end

  pub def get_or(k: Str, fallback: Int64) -> Int64
    slot = find_slot(k)
    if slot < 0 then fallback else @vals[slot] end
  end

  pub def get_opt(k: Str) -> Option[Int64]
    slot = find_slot(k)
    if slot < 0 then None else Some(@vals[slot]) end
  end

  pub def has?(k: Str) -> Bool
    find_slot(k) >= 0
  end

  pub def delete!(k: Str) -> Bool
    slot = find_slot(k)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = ""
    @vals[slot] = 0
    @len -= 1
    @tombstones += 1
    true
  end

  pub def merge!(other: IntMap)
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        set!(other.keys[i].as_str, other.vals[i])
      end
      i += 1
    end
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def keys -> Array[String]
    out = Array[String].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@keys[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def values -> Array[Int64]
    out = Array[Int64].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@vals[i])
      end
      i += 1
    end
    out
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = ""
        @vals[i] = 0
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end
end

# ============================================================
# FloatMap: Str -> Float64 (SipHash-2-4 Keyed)
# ============================================================

pub struct FloatMap
  keys: Array[String]
  vals: Array[Float64]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
  seed0: UInt64
  seed1: UInt64
end

impl FloatMap
  pub def with_capacity_and_keys(n: Int64, k0: UInt64, k1: UInt64) -> FloatMap
    cap = map_initial_cap(n)
    ks = Array[String].with_capacity(cap.to_u64)
    vs = Array[Float64].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    empty_s = ""
    i = 0
    while i < cap
      ks.push!(empty_s)
      vs.push!(0.0)
      st.push!(0_u8)
      i += 1
    end
    FloatMap.new(keys: take ks, vals: take vs, states: take st, len: 0, tombstones: 0, cap: cap, seed0: k0, seed1: k1)
  end

  pub def with_capacity(n: Int64) -> FloatMap
    FloatMap.with_capacity_and_keys(n, map_default_k0, map_default_k1)
  end

  pub def with_seed(seed: UInt64) -> FloatMap
    FloatMap.with_capacity_and_keys(16, seed, seed ^ 0x9e3779b97f4a7c15_u64)
  end

  pub def new -> FloatMap
    FloatMap.with_capacity(16)
  end

  def find_slot(k: Str) -> Int64
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot].as_str == k
        return slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def grow!
    new_cap = if @cap < 8 then 16 else @cap * 2 end
    new_mask = new_cap - 1
    new_ks = Array[String].with_capacity(new_cap.to_u64)
    new_vs = Array[Float64].with_capacity(new_cap.to_u64)
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    empty_s = ""
    i = 0
    while i < new_cap
      new_ks.push!(empty_s)
      new_vs.push!(0.0)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        k_str = @keys[i].as_str
        slot = (map_siphash24(k_str, @seed0, @seed1) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = @keys[i]
        new_vs[slot] = @vals[i]
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @vals = take new_vs
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def set!(k: Str, v: Float64)
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_siphash24(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k.to_string
        @vals[target] = v
        @states[target] = 1_u8
        @len += 1
        return
      elsif s == 1_u8 && @keys[slot].as_str == k
        @vals[slot] = v
        return
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k.to_string
      @vals[first_tomb] = v
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
  end

  pub def get(k: Str) -> Float64
    slot = find_slot(k)
    if slot < 0 then 0.0 else @vals[slot] end
  end

  pub def get_or(k: Str, fallback: Float64) -> Float64
    slot = find_slot(k)
    if slot < 0 then fallback else @vals[slot] end
  end

  pub def get_opt(k: Str) -> Option[Float64]
    slot = find_slot(k)
    if slot < 0 then None else Some(@vals[slot]) end
  end

  pub def has?(k: Str) -> Bool
    find_slot(k) >= 0
  end

  pub def delete!(k: Str) -> Bool
    slot = find_slot(k)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = ""
    @vals[slot] = 0.0
    @len -= 1
    @tombstones += 1
    true
  end

  pub def merge!(other: FloatMap)
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        set!(other.keys[i].as_str, other.vals[i])
      end
      i += 1
    end
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def keys -> Array[String]
    out = Array[String].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@keys[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def values -> Array[Float64]
    out = Array[Float64].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@vals[i])
      end
      i += 1
    end
    out
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = ""
        @vals[i] = 0.0
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end
end

# ============================================================
# IntIntMap: Int64 -> Int64 (Keyed Open-Addressing Hash Map)
# ============================================================

pub struct IntIntMap
  keys: Array[Int64]
  vals: Array[Int64]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
  seed0: UInt64
  seed1: UInt64
end

impl IntIntMap
  pub def with_capacity_and_keys(n: Int64, k0: UInt64, k1: UInt64) -> IntIntMap
    cap = map_initial_cap(n)
    ks = Array[Int64].with_capacity(cap.to_u64)
    vs = Array[Int64].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    i = 0
    while i < cap
      ks.push!(0)
      vs.push!(0)
      st.push!(0_u8)
      i += 1
    end
    IntIntMap.new(keys: take ks, vals: take vs, states: take st, len: 0, tombstones: 0, cap: cap, seed0: k0, seed1: k1)
  end

  pub def with_capacity(n: Int64) -> IntIntMap
    IntIntMap.with_capacity_and_keys(n, map_default_k0, map_default_k1)
  end

  pub def with_seed(seed: UInt64) -> IntIntMap
    IntIntMap.with_capacity_and_keys(16, seed, seed ^ 0x9e3779b97f4a7c15_u64)
  end

  pub def new -> IntIntMap
    IntIntMap.with_capacity(16)
  end

  def find_slot(k: Int64) -> Int64
    mask = @cap - 1
    slot = (map_hash_i64_seeded(k, @seed0, @seed1) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot] == k
        return slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def grow!
    new_cap = if @cap < 8 then 16 else @cap * 2 end
    new_mask = new_cap - 1
    new_ks = Array[Int64].with_capacity(new_cap.to_u64)
    new_vs = Array[Int64].with_capacity(new_cap.to_u64)
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    i = 0
    while i < new_cap
      new_ks.push!(0)
      new_vs.push!(0)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        kv = @keys[i]
        slot = (map_hash_i64_seeded(kv, @seed0, @seed1) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = kv
        new_vs[slot] = @vals[i]
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @vals = take new_vs
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def set!(k: Int64, v: Int64)
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_hash_i64_seeded(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k
        @vals[target] = v
        @states[target] = 1_u8
        @len += 1
        return
      elsif s == 1_u8 && @keys[slot] == k
        @vals[slot] = v
        return
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k
      @vals[first_tomb] = v
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
  end

  pub def inc!(k: Int64, delta: Int64) -> Int64
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (map_hash_i64_seeded(k, @seed0, @seed1) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = k
        @vals[target] = delta
        @states[target] = 1_u8
        @len += 1
        return delta
      elsif s == 1_u8 && @keys[slot] == k
        nv = @vals[slot] + delta
        @vals[slot] = nv
        return nv
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = k
      @vals[first_tomb] = delta
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
    end
    delta
  end

  pub def get(k: Int64) -> Int64
    slot = find_slot(k)
    if slot < 0 then 0 else @vals[slot] end
  end

  pub def get_or(k: Int64, fallback: Int64) -> Int64
    slot = find_slot(k)
    if slot < 0 then fallback else @vals[slot] end
  end

  pub def get_opt(k: Int64) -> Option[Int64]
    slot = find_slot(k)
    if slot < 0 then None else Some(@vals[slot]) end
  end

  pub def has?(k: Int64) -> Bool
    find_slot(k) >= 0
  end

  pub def delete!(k: Int64) -> Bool
    slot = find_slot(k)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = 0
    @vals[slot] = 0
    @len -= 1
    @tombstones += 1
    true
  end

  pub def merge!(other: IntIntMap)
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        set!(other.keys[i], other.vals[i])
      end
      i += 1
    end
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def keys -> Array[Int64]
    out = Array[Int64].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@keys[i])
      end
      i += 1
    end
    out
  end

  pub def values -> Array[Int64]
    out = Array[Int64].with_capacity(@len.to_u64)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        out.push!(@vals[i])
      end
      i += 1
    end
    out
  end

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = 0
        @vals[i] = 0
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end
end
