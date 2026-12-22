# Demantoid Standard Library — Hash Sets (Pure-Demantoid StrSet & IntSet + Set Algebra)

module StdSet

def set_fnv1a_64(s: Str) -> UInt64
  h = 0xcbf29ce484222325_u64
  i = 0
  len = s.size.to_int
  while i < len
    h = (h ^ s.byte_at(i).to_u64) * 0x100000001b3_u64
    i += 1
  end
  h
end

def set_hash_i64(v: Int64) -> UInt64
  x = v.to_u64 + 0x9e3779b97f4a7c15_u64
  x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9_u64
  x = (x ^ (x >> 27)) * 0x94d049bb133111eb_u64
  x ^ (x >> 31)
end

def set_initial_cap(n: Int64) -> Int64
  cap = 16
  target = if n <= 0 then 16 else (n * 10) / 7 + 2 end
  while cap < target && cap < 1073741824
    cap = cap * 2
  end
  cap
end

def set_probe(base: Int64, step: Int64, cap: Int64) -> Int64
  if base + step < cap then base + step else base + step - cap end
end

# ============================================================
# StrSet: Open-Addressing String Set
# ============================================================

pub struct StrSet
  keys: Array[String]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
end

impl StrSet
  pub def with_capacity(n: Int64) -> StrSet
    cap = set_initial_cap(n)
    ks = Array[String].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    empty_s = ""
    i = 0
    while i < cap
      ks.push!(empty_s)
      st.push!(0_u8)
      i += 1
    end
    StrSet.new(keys: take ks, states: take st, len: 0, tombstones: 0, cap: cap)
  end

  pub def new -> StrSet
    StrSet.with_capacity(16)
  end

  def find_slot(v: Str) -> Int64
    mask = @cap - 1
    slot = (set_fnv1a_64(v) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot].as_str == v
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
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    empty_s = ""
    i = 0
    while i < new_cap
      new_ks.push!(empty_s)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        k_str = @keys[i].as_str
        slot = (set_fnv1a_64(k_str) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = @keys[i]
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def add!(v: Str) -> Bool
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (set_fnv1a_64(v) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = v.to_string
        @states[target] = 1_u8
        @len += 1
        return true
      elsif s == 1_u8 && @keys[slot].as_str == v
        return false
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = v.to_string
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
      return true
    end
    false
  end

  pub def has?(v: Str) -> Bool
    find_slot(v) >= 0
  end

  pub def remove!(v: Str) -> Bool
    slot = find_slot(v)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = ""
    @len -= 1
    @tombstones += 1
    true
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def to_array -> Array[String]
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

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = ""
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end

  pub def disjoint?(other: StrSet) -> Bool
    i = 0
    while i < @cap
      if @states[i] == 1_u8 && other.has?(@keys[i].as_str)
        return false
      end
      i += 1
    end
    true
  end

  pub def superset?(other: StrSet) -> Bool
    return false if @len < other.size
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8 && !has?(other.keys[i].as_str)
        return false
      end
      i += 1
    end
    true
  end

  pub def symmetric_difference(other: StrSet) -> StrSet
    out = StrSet.with_capacity(@len + other.size)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        k = @keys[i].as_str
        if !other.has?(k)
          out.add!(k)
        end
      end
      i += 1
    end
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        k = other.keys[i].as_str
        if !has?(k)
          out.add!(k)
        end
      end
      i += 1
    end
    out
  end
end

# ============================================================
# IntSet: Open-Addressing Int64 Set
# ============================================================

pub struct IntSet
  keys: Array[Int64]
  states: Array[UInt8]
  len: Int64
  tombstones: Int64
  cap: Int64
end

impl IntSet
  pub def with_capacity(n: Int64) -> IntSet
    cap = set_initial_cap(n)
    ks = Array[Int64].with_capacity(cap.to_u64)
    st = Array[UInt8].with_capacity(cap.to_u64)
    i = 0
    while i < cap
      ks.push!(0)
      st.push!(0_u8)
      i += 1
    end
    IntSet.new(keys: take ks, states: take st, len: 0, tombstones: 0, cap: cap)
  end

  pub def new -> IntSet
    IntSet.with_capacity(16)
  end

  def find_slot(v: Int64) -> Int64
    mask = @cap - 1
    slot = (set_hash_i64(v) & mask.to_u64).to_i64
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @keys[slot] == v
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
    new_st = Array[UInt8].with_capacity(new_cap.to_u64)
    i = 0
    while i < new_cap
      new_ks.push!(0)
      new_st.push!(0_u8)
      i += 1
    end

    old_cap = @cap
    i = 0
    while i < old_cap
      if @states[i] == 1_u8
        k_val = @keys[i]
        slot = (set_hash_i64(k_val) & new_mask.to_u64).to_i64
        while new_st[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        new_ks[slot] = k_val
        new_st[slot] = 1_u8
      end
      i += 1
    end

    @keys = take new_ks
    @states = take new_st
    @cap = new_cap
    @tombstones = 0
  end

  pub def add!(v: Int64) -> Bool
    if (@len + @tombstones + 1) * 10 >= @cap * 7
      grow!
    end
    mask = @cap - 1
    slot = (set_hash_i64(v) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @cap
      s = @states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @tombstones -= 1
        end
        @keys[target] = v
        @states[target] = 1_u8
        @len += 1
        return true
      elsif s == 1_u8 && @keys[slot] == v
        return false
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    if first_tomb >= 0
      @keys[first_tomb] = v
      @states[first_tomb] = 1_u8
      @tombstones -= 1
      @len += 1
      return true
    end
    false
  end

  pub def has?(v: Int64) -> Bool
    find_slot(v) >= 0
  end

  pub def remove!(v: Int64) -> Bool
    slot = find_slot(v)
    return false if slot < 0
    @states[slot] = 2_u8
    @keys[slot] = 0
    @len -= 1
    @tombstones += 1
    true
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def to_array -> Array[Int64]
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

  pub def clear!
    i = 0
    while i < @cap
      if @states[i] != 0_u8
        @states[i] = 0_u8
        @keys[i] = 0
      end
      i += 1
    end
    @len = 0
    @tombstones = 0
  end

  pub def disjoint?(other: IntSet) -> Bool
    i = 0
    while i < @cap
      if @states[i] == 1_u8 && other.has?(@keys[i])
        return false
      end
      i += 1
    end
    true
  end

  pub def superset?(other: IntSet) -> Bool
    return false if @len < other.size
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8 && !has?(other.keys[i])
        return false
      end
      i += 1
    end
    true
  end

  pub def symmetric_difference(other: IntSet) -> IntSet
    out = IntSet.with_capacity(@len + other.size)
    i = 0
    while i < @cap
      if @states[i] == 1_u8
        k = @keys[i]
        if !other.has?(k)
          out.add!(k)
        end
      end
      i += 1
    end
    i = 0
    while i < other.cap
      if other.states[i] == 1_u8
        k = other.keys[i]
        if !has?(k)
          out.add!(k)
        end
      end
      i += 1
    end
    out
  end
end

# ============================================================
# Set Algebra Free Functions
# ============================================================

pub def strset_union(a: StrSet, b: StrSet) -> StrSet
  out = StrSet.with_capacity(a.size + b.size)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      out.add!(a.keys[i].as_str)
    end
    i += 1
  end
  i = 0
  while i < b.cap
    if b.states[i] == 1_u8
      out.add!(b.keys[i].as_str)
    end
    i += 1
  end
  out
end

pub def strset_intersection(a: StrSet, b: StrSet) -> StrSet
  small_cap = if a.size < b.size then a.size else b.size end
  out = StrSet.with_capacity(small_cap)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      k = a.keys[i].as_str
      if b.has?(k)
        out.add!(k)
      end
    end
    i += 1
  end
  out
end

pub def strset_difference(a: StrSet, b: StrSet) -> StrSet
  out = StrSet.with_capacity(a.size)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      k = a.keys[i].as_str
      if !b.has?(k)
        out.add!(k)
      end
    end
    i += 1
  end
  out
end

pub def strset_subset?(a: StrSet, b: StrSet) -> Bool
  return false if a.size > b.size
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      if !b.has?(a.keys[i].as_str)
        return false
      end
    end
    i += 1
  end
  true
end

pub def intset_union(a: IntSet, b: IntSet) -> IntSet
  out = IntSet.with_capacity(a.size + b.size)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      out.add!(a.keys[i])
    end
    i += 1
  end
  i = 0
  while i < b.cap
    if b.states[i] == 1_u8
      out.add!(b.keys[i])
    end
    i += 1
  end
  out
end

pub def intset_intersection(a: IntSet, b: IntSet) -> IntSet
  small_cap = if a.size < b.size then a.size else b.size end
  out = IntSet.with_capacity(small_cap)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      k = a.keys[i]
      if b.has?(k)
        out.add!(k)
      end
    end
    i += 1
  end
  out
end

pub def intset_difference(a: IntSet, b: IntSet) -> IntSet
  out = IntSet.with_capacity(a.size)
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      k = a.keys[i]
      if !b.has?(k)
        out.add!(k)
      end
    end
    i += 1
  end
  out
end

pub def intset_subset?(a: IntSet, b: IntSet) -> Bool
  return false if a.size > b.size
  i = 0
  while i < a.cap
    if a.states[i] == 1_u8
      if !b.has?(a.keys[i])
        return false
      end
    end
    i += 1
  end
  true
end

pub def set_str_symmetric_difference(a: StrSet, b: StrSet) -> StrSet
  a.symmetric_difference(b)
end

pub def set_str_disjoint?(a: StrSet, b: StrSet) -> Bool
  a.disjoint?(b)
end

pub def set_str_superset?(a: StrSet, b: StrSet) -> Bool
  a.superset?(b)
end

pub def set_int_symmetric_difference(a: IntSet, b: IntSet) -> IntSet
  a.symmetric_difference(b)
end

pub def set_int_disjoint?(a: IntSet, b: IntSet) -> Bool
  a.disjoint?(b)
end

pub def set_int_superset?(a: IntSet, b: IntSet) -> Bool
  a.superset?(b)
end
