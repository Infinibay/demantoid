# Demantoid Standard Library — Rich Data Structures
# DequeI64, DequeStr, MinHeapI64, MaxHeapI64, LruCacheStr, BitVec, UnionFind, Trie, IntGraph

module StdCollections

# ============================================================
# Verified Index & Bound Kernels (Lean 4 Proved)
# ============================================================

pub verified total def col_ring_next(idx: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && idx >= 0 && idx < cap
  ensures  res >= 0 && res < cap

  if idx + 1 < cap
    idx + 1
  else
    0
  end
end

pub verified total def col_ring_prev(idx: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && idx >= 0 && idx < cap
  ensures  res >= 0 && res < cap

  if idx == 0
    cap - 1
  else
    idx - 1
  end
end

pub verified total def col_ring_index(head: Int64, offset: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && head >= 0 && head < cap && offset >= 0 && offset < cap
  ensures  res >= 0 && res < cap

  if head + offset < cap
    head + offset
  else
    head + offset - cap
  end
end

pub verified total def col_heap_parent(idx: Int64) -> res: Int64
  requires idx > 0 && idx <= 1000000000
  ensures  res >= 0 && res < idx

  (idx - 1) / 2
end

pub verified total def col_heap_left(idx: Int64) -> res: Int64
  requires idx >= 0 && idx <= 500000000
  ensures  res == idx * 2 + 1 && res > idx

  idx * 2 + 1
end

pub verified total def col_heap_right(idx: Int64) -> res: Int64
  requires idx >= 0 && idx <= 500000000
  ensures  res == idx * 2 + 2 && res > idx

  idx * 2 + 2
end

pub verified total def col_dsu_valid_id?(x: Int64, n: Int64) -> res: Bool
  requires n >= 0
  ensures  res == (x >= 0 && x < n)

  x >= 0 && x < n
end

pub verified total def col_bitvec_word(bit_idx: Int64) -> res: Int64
  requires bit_idx >= 0 && bit_idx <= 1000000000
  ensures  res >= 0 && res == bit_idx / 64

  bit_idx / 64
end

pub verified total def col_bitvec_offset(bit_idx: Int64) -> res: Int64
  requires bit_idx >= 0 && bit_idx <= 1000000000
  ensures  res >= 0 && res < 64

  bit_idx % 64
end

# ============================================================
# Internal Helpers
# ============================================================

def col_next_pow2(n: Int64) -> Int64
  cap = 8
  target = if n <= 8 then 8 else n end
  while cap < target && cap < 1073741824
    cap = cap * 2
  end
  cap
end

def col_fnv1a_64(s: Str) -> UInt64
  h = 0xcbf29ce484222325_u64
  i = 0
  len = s.size.to_int
  while i < len
    h = (h ^ s.byte_at(i).to_u64) * 0x100000001b3_u64
    i += 1
  end
  h
end

def col_popcount_u64(x: UInt64) -> Int64
  v = x
  v = v - ((v >> 1_u64) & 0x5555555555555555_u64)
  v = (v & 0x3333333333333333_u64) + ((v >> 2_u64) & 0x3333333333333333_u64)
  v = (v + (v >> 4_u64)) & 0x0f0f0f0f0f0f0f0f_u64
  ((v * 0x0101010101010101_u64) >> 56_u64).to_i64
end

# ============================================================
# 1. DequeI64 — O(1) Circular Buffer Double-Ended Queue
# ============================================================

pub struct DequeI64
  buf: Array[Int64]
  head: Int64
  len: Int64
  cap: Int64
end

impl DequeI64
  pub def with_capacity(n: Int64) -> DequeI64
    cap = col_next_pow2(n)
    b = Array[Int64].with_capacity(cap.to_u64)
    i = 0
    while i < cap
      b.push!(0)
      i += 1
    end
    DequeI64.new(buf: take b, head: 0, len: 0, cap: cap)
  end

  pub def new -> DequeI64
    DequeI64.with_capacity(8)
  end

  def grow!
    new_cap = @cap * 2
    nb = Array[Int64].with_capacity(new_cap.to_u64)
    i = 0
    while i < @len
      slot = col_ring_index(@head, i, @cap)
      nb.push!(@buf[slot])
      i += 1
    end
    while nb.size.to_int < new_cap
      nb.push!(0)
    end
    @buf = take nb
    @head = 0
    @cap = new_cap
  end

  pub def push_back!(val: Int64)
    if @len == @cap
      grow!
    end
    slot = col_ring_index(@head, @len, @cap)
    @buf[slot] = val
    @len += 1
  end

  pub def push_front!(val: Int64)
    if @len == @cap
      grow!
    end
    @head = col_ring_prev(@head, @cap)
    @buf[@head] = val
    @len += 1
  end

  pub def pop_front! -> Option[Int64]
    return None if @len == 0
    val = @buf[@head]
    @head = col_ring_next(@head, @cap)
    @len -= 1
    Some(val)
  end

  pub def pop_back! -> Option[Int64]
    return None if @len == 0
    @len -= 1
    slot = col_ring_index(@head, @len, @cap)
    Some(@buf[slot])
  end

  pub def front -> Option[Int64]
    return None if @len == 0
    Some(@buf[@head])
  end

  pub def back -> Option[Int64]
    return None if @len == 0
    slot = col_ring_index(@head, @len - 1, @cap)
    Some(@buf[slot])
  end

  pub def get(idx: Int64) -> Option[Int64]
    return None if idx < 0 || idx >= @len
    Some(@buf[col_ring_index(@head, idx, @cap)])
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def clear!
    @head = 0
    @len = 0
  end
end

# ============================================================
# 2. DequeStr — O(1) Circular Buffer String Deque
# ============================================================

pub struct DequeStr
  buf: Array[String]
  head: Int64
  len: Int64
  cap: Int64
end

impl DequeStr
  pub def with_capacity(n: Int64) -> DequeStr
    cap = col_next_pow2(n)
    b = Array[String].with_capacity(cap.to_u64)
    empty_s = ""
    i = 0
    while i < cap
      b.push!(empty_s)
      i += 1
    end
    DequeStr.new(buf: take b, head: 0, len: 0, cap: cap)
  end

  pub def new -> DequeStr
    DequeStr.with_capacity(8)
  end

  def grow!
    new_cap = @cap * 2
    nb = Array[String].with_capacity(new_cap.to_u64)
    i = 0
    while i < @len
      slot = col_ring_index(@head, i, @cap)
      nb.push!(@buf[slot].to_string)
      i += 1
    end
    empty_s = ""
    while nb.size.to_int < new_cap
      nb.push!(empty_s)
    end
    @buf = take nb
    @head = 0
    @cap = new_cap
  end

  pub def push_back!(val: Str)
    if @len == @cap
      grow!
    end
    slot = col_ring_index(@head, @len, @cap)
    @buf[slot] = val.to_string
    @len += 1
  end

  pub def push_front!(val: Str)
    if @len == @cap
      grow!
    end
    @head = col_ring_prev(@head, @cap)
    @buf[@head] = val.to_string
    @len += 1
  end

  pub def pop_front! -> Option[String]
    return None if @len == 0
    val = @buf[@head].to_string
    @buf[@head] = ""
    @head = col_ring_next(@head, @cap)
    @len -= 1
    Some(val)
  end

  pub def pop_back! -> Option[String]
    return None if @len == 0
    @len -= 1
    slot = col_ring_index(@head, @len, @cap)
    val = @buf[slot].to_string
    @buf[slot] = ""
    Some(val)
  end

  pub def front -> Option[String]
    return None if @len == 0
    Some(@buf[@head].to_string)
  end

  pub def back -> Option[String]
    return None if @len == 0
    slot = col_ring_index(@head, @len - 1, @cap)
    Some(@buf[slot].to_string)
  end

  pub def get(idx: Int64) -> Option[String]
    return None if idx < 0 || idx >= @len
    Some(@buf[col_ring_index(@head, idx, @cap)].to_string)
  end

  pub def size -> Int64
    @len
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def clear!
    i = 0
    while i < @len
      slot = col_ring_index(@head, i, @cap)
      @buf[slot] = ""
      i += 1
    end
    @head = 0
    @len = 0
  end
end

# ============================================================
# 3. MinHeapI64 & MaxHeapI64 — Binary Priority Queues O(log N)
# ============================================================

pub struct MinHeapI64
  data: Array[Int64]
end

impl MinHeapI64
  pub def with_capacity(n: Int64) -> MinHeapI64
    cap = if n < 0 then 0 else n end
    MinHeapI64.new(data: Array[Int64].with_capacity(cap.to_u64))
  end

  pub def new -> MinHeapI64
    MinHeapI64.new(data: Array[Int64].new)
  end

  pub def push!(val: Int64)
    @data.push!(val)
    idx = @data.size.to_int - 1
    while idx > 0
      p = col_heap_parent(idx)
      if @data[idx] < @data[p]
        tmp = @data[idx]
        @data[idx] = @data[p]
        @data[p] = tmp
        idx = p
      else
        break
      end
    end
  end

  pub def pop! -> Option[Int64]
    n = @data.size.to_int
    return None if n == 0
    top = @data[0]
    last = @data.pop!
    n -= 1
    if n > 0
      @data[0] = last
      idx = 0
      while true
        l = col_heap_left(idx)
        r = col_heap_right(idx)
        smallest = idx
        if l < n && @data[l] < @data[smallest]
          smallest = l
        end
        if r < n && @data[r] < @data[smallest]
          smallest = r
        end
        break if smallest == idx
        tmp = @data[idx]
        @data[idx] = @data[smallest]
        @data[smallest] = tmp
        idx = smallest
      end
    end
    Some(top)
  end

  pub def peek -> Option[Int64]
    return None if @data.empty?
    Some(@data[0])
  end

  pub def size -> Int64
    @data.size.to_int
  end

  pub def empty? -> Bool
    @data.empty?
  end

  pub def clear!
    @data.clear!
  end

  pub def to_sorted_array! -> Array[Int64]
    out = Array[Int64].with_capacity(@data.size)
    while !@data.empty?
      v = pop!
      if v.some?
        out.push!(v.unwrap)
      end
    end
    out
  end
end

pub struct MaxHeapI64
  data: Array[Int64]
end

impl MaxHeapI64
  pub def with_capacity(n: Int64) -> MaxHeapI64
    cap = if n < 0 then 0 else n end
    MaxHeapI64.new(data: Array[Int64].with_capacity(cap.to_u64))
  end

  pub def new -> MaxHeapI64
    MaxHeapI64.new(data: Array[Int64].new)
  end

  pub def push!(val: Int64)
    @data.push!(val)
    idx = @data.size.to_int - 1
    while idx > 0
      p = col_heap_parent(idx)
      if @data[idx] > @data[p]
        tmp = @data[idx]
        @data[idx] = @data[p]
        @data[p] = tmp
        idx = p
      else
        break
      end
    end
  end

  pub def pop! -> Option[Int64]
    n = @data.size.to_int
    return None if n == 0
    top = @data[0]
    last = @data.pop!
    n -= 1
    if n > 0
      @data[0] = last
      idx = 0
      while true
        l = col_heap_left(idx)
        r = col_heap_right(idx)
        largest = idx
        if l < n && @data[l] > @data[largest]
          largest = l
        end
        if r < n && @data[r] > @data[largest]
          largest = r
        end
        break if largest == idx
        tmp = @data[idx]
        @data[idx] = @data[largest]
        @data[largest] = tmp
        idx = largest
      end
    end
    Some(top)
  end

  pub def peek -> Option[Int64]
    return None if @data.empty?
    Some(@data[0])
  end

  pub def size -> Int64
    @data.size.to_int
  end

  pub def empty? -> Bool
    @data.empty?
  end

  pub def clear!
    @data.clear!
  end
end

# ============================================================
# 4. LruCacheStr — O(1) Bounded LRU Cache (Hash Index + DLL)
# ============================================================

pub struct LruCacheStr
  node_keys: Array[String]
  node_vals: Array[String]
  node_prev: Array[Int64]
  node_next: Array[Int64]
  free_slots: Array[Int64]
  ht_keys: Array[String]
  ht_nodes: Array[Int64]
  ht_states: Array[UInt8]
  ht_cap: Int64
  ht_tomb: Int64
  head: Int64
  tail: Int64
  len: Int64
  max_cap: Int64
end

impl LruCacheStr
  pub def new(capacity: Int64) -> LruCacheStr
    mc = if capacity < 1 then 1 else capacity end
    hcap = col_next_pow2(mc * 2 + 4)
    hks = Array[String].with_capacity(hcap.to_u64)
    hns = Array[Int64].with_capacity(hcap.to_u64)
    hst = Array[UInt8].with_capacity(hcap.to_u64)
    empty_s = ""
    i = 0
    while i < hcap
      hks.push!(empty_s)
      hns.push!(-1)
      hst.push!(0_u8)
      i += 1
    end
    LruCacheStr.new(
      node_keys: Array[String].with_capacity(mc.to_u64),
      node_vals: Array[String].with_capacity(mc.to_u64),
      node_prev: Array[Int64].with_capacity(mc.to_u64),
      node_next: Array[Int64].with_capacity(mc.to_u64),
      free_slots: Array[Int64].new,
      ht_keys: take hks,
      ht_nodes: take hns,
      ht_states: take hst,
      ht_cap: hcap,
      ht_tomb: 0,
      head: -1,
      tail: -1,
      len: 0,
      max_cap: mc
    )
  end

  def ht_find_slot(k: Str) -> Int64
    mask = @ht_cap - 1
    slot = (col_fnv1a_64(k) & mask.to_u64).to_i64
    step = 0
    while step < @ht_cap
      s = @ht_states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8 && @ht_keys[slot].as_str == k
        return slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
    -1
  end

  def ht_rehash!
    new_cap = if @len * 10 >= @ht_cap * 6 then @ht_cap * 2 else @ht_cap end
    new_mask = new_cap - 1
    nks = Array[String].with_capacity(new_cap.to_u64)
    nns = Array[Int64].with_capacity(new_cap.to_u64)
    nst = Array[UInt8].with_capacity(new_cap.to_u64)
    empty_s = ""
    i = 0
    while i < new_cap
      nks.push!(empty_s)
      nns.push!(-1)
      nst.push!(0_u8)
      i += 1
    end
    i = 0
    while i < @ht_cap
      if @ht_states[i] == 1_u8
        slot = (col_fnv1a_64(@ht_keys[i].as_str) & new_mask.to_u64).to_i64
        while nst[slot] != 0_u8
          slot = (slot + 1) & new_mask
        end
        nks[slot] = @ht_keys[i].to_string
        nns[slot] = @ht_nodes[i]
        nst[slot] = 1_u8
      end
      i += 1
    end
    @ht_keys = take nks
    @ht_nodes = take nns
    @ht_states = take nst
    @ht_cap = new_cap
    @ht_tomb = 0
  end

  def ht_put!(k: Str, node_id: Int64)
    if (@len + @ht_tomb + 1) * 10 >= @ht_cap * 7
      ht_rehash!
    end
    mask = @ht_cap - 1
    slot = (col_fnv1a_64(k) & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @ht_cap
      s = @ht_states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @ht_tomb -= 1
        end
        @ht_keys[target] = k.to_string
        @ht_nodes[target] = node_id
        @ht_states[target] = 1_u8
        return
      elsif s == 1_u8 && @ht_keys[slot].as_str == k
        @ht_nodes[slot] = node_id
        return
      elsif s == 2_u8 && first_tomb < 0
        first_tomb = slot
      end
      slot = (slot + 1) & mask
      step += 1
    end
  end

  def ht_delete!(k: Str)
    slot = ht_find_slot(k)
    return if slot < 0
    @ht_states[slot] = 2_u8
    @ht_keys[slot] = ""
    @ht_nodes[slot] = -1
    @ht_tomb += 1
  end

  def dll_detach!(nid: Int64)
    p = @node_prev[nid]
    n = @node_next[nid]
    if p >= 0
      @node_next[p] = n
    else
      @head = n
    end
    if n >= 0
      @node_prev[n] = p
    else
      @tail = p
    end
    @node_prev[nid] = -1
    @node_next[nid] = -1
  end

  def dll_push_front!(nid: Int64)
    @node_prev[nid] = -1
    @node_next[nid] = @head
    if @head >= 0
      @node_prev[@head] = nid
    else
      @tail = nid
    end
    @head = nid
  end

  def alloc_node!(k: Str, v: Str) -> Int64
    if !@free_slots.empty?
      nid = @free_slots.pop!
      @node_keys[nid] = k.to_string
      @node_vals[nid] = v.to_string
      @node_prev[nid] = -1
      @node_next[nid] = -1
      return nid
    end
    nid = @node_keys.size.to_int
    @node_keys.push!(k.to_string)
    @node_vals.push!(v.to_string)
    @node_prev.push!(-1)
    @node_next.push!(-1)
    nid
  end

  pub def get!(k: Str) -> Option[String]
    slot = ht_find_slot(k)
    return None if slot < 0
    nid = @ht_nodes[slot]
    if nid != @head
      dll_detach!(nid)
      dll_push_front!(nid)
    end
    Some(@node_vals[nid].to_string)
  end

  pub def peek(k: Str) -> Option[String]
    slot = ht_find_slot(k)
    return None if slot < 0
    nid = @ht_nodes[slot]
    Some(@node_vals[nid].to_string)
  end

  pub def contains?(k: Str) -> Bool
    ht_find_slot(k) >= 0
  end

  pub def put!(k: Str, v: Str)
    slot = ht_find_slot(k)
    if slot >= 0
      nid = @ht_nodes[slot]
      @node_vals[nid] = v.to_string
      if nid != @head
        dll_detach!(nid)
        dll_push_front!(nid)
      end
      return
    end

    if @len >= @max_cap && @tail >= 0
      evict_id = @tail
      evict_key = @node_keys[evict_id].to_string
      dll_detach!(evict_id)
      ht_delete!(evict_key)
      @node_keys[evict_id] = k.to_string
      @node_vals[evict_id] = v.to_string
      dll_push_front!(evict_id)
      ht_put!(k, evict_id)
      return
    end

    nid = alloc_node!(k, v)
    dll_push_front!(nid)
    @len += 1
    ht_put!(k, nid)
  end

  pub def remove!(k: Str) -> Bool
    slot = ht_find_slot(k)
    return false if slot < 0
    nid = @ht_nodes[slot]
    ht_delete!(k)
    dll_detach!(nid)
    @node_keys[nid] = ""
    @node_vals[nid] = ""
    @free_slots.push!(nid)
    @len -= 1
    true
  end

  pub def size -> Int64
    @len
  end

  pub def capacity -> Int64
    @max_cap
  end

  pub def empty? -> Bool
    @len == 0
  end

  pub def clear!
    i = 0
    while i < @ht_cap
      @ht_states[i] = 0_u8
      @ht_keys[i] = ""
      @ht_nodes[i] = -1
      i += 1
    end
    @ht_tomb = 0
    @node_keys.clear!
    @node_vals.clear!
    @node_prev.clear!
    @node_next.clear!
    @free_slots.clear!
    @head = -1
    @tail = -1
    @len = 0
  end
end

# ============================================================
# 5. BitVec — Dynamic Heap Bitvector
# ============================================================

pub struct BitVec
  words: Array[UInt64]
  nbits: Int64
end

impl BitVec
  pub def with_bits(n: Int64) -> BitVec
    nb = if n < 0 then 0 else n end
    nw = if nb == 0 then 0 else (nb + 63) / 64 end
    ws = Array[UInt64].with_capacity(nw.to_u64)
    i = 0
    while i < nw
      ws.push!(0_u64)
      i += 1
    end
    BitVec.new(words: take ws, nbits: nb)
  end

  pub def new -> BitVec
    BitVec.with_bits(0)
  end

  def ensure_bit!(idx: Int64)
    if idx >= @nbits
      @nbits = idx + 1
    end
    w = col_bitvec_word(idx)
    while @words.size.to_int <= w
      @words.push!(0_u64)
    end
  end

  pub def set!(idx: Int64)
    return if idx < 0
    ensure_bit!(idx)
    w = col_bitvec_word(idx)
    off = col_bitvec_offset(idx).to_u64
    @words[w] = @words[w] | (1_u64 << off)
  end

  pub def clear!(idx: Int64)
    return if idx < 0 || idx >= @nbits
    w = col_bitvec_word(idx)
    return if w >= @words.size.to_int
    off = col_bitvec_offset(idx).to_u64
    mask = (1_u64 << off) ^ 0xFFFFFFFFFFFFFFFF_u64
    @words[w] = @words[w] & mask
  end

  pub def toggle!(idx: Int64)
    return if idx < 0
    ensure_bit!(idx)
    w = col_bitvec_word(idx)
    off = col_bitvec_offset(idx).to_u64
    @words[w] = @words[w] ^ (1_u64 << off)
  end

  pub def has?(idx: Int64) -> Bool
    return false if idx < 0 || idx >= @nbits
    w = col_bitvec_word(idx)
    return false if w >= @words.size.to_int
    off = col_bitvec_offset(idx).to_u64
    ((@words[w] >> off) & 1_u64) != 0_u64
  end

  pub def count -> Int64
    total = 0
    i = 0
    nw = @words.size.to_int
    while i < nw
      total += col_popcount_u64(@words[i])
      i += 1
    end
    total
  end

  pub def len -> Int64
    @nbits
  end

  pub def union(other: BitVec) -> BitVec
    max_bits = if @nbits >= other.nbits then @nbits else other.nbits end
    nw_a = @words.size.to_int
    nw_b = other.words.size.to_int
    nw = if nw_a >= nw_b then nw_a else nw_b end
    ws = Array[UInt64].with_capacity(nw.to_u64)
    i = 0
    while i < nw
      wa = if i < nw_a then @words[i] else 0_u64 end
      wb = if i < nw_b then other.words[i] else 0_u64 end
      ws.push!(wa | wb)
      i += 1
    end
    BitVec.new(words: take ws, nbits: max_bits)
  end

  pub def intersect(other: BitVec) -> BitVec
    min_bits = if @nbits <= other.nbits then @nbits else other.nbits end
    nw_a = @words.size.to_int
    nw_b = other.words.size.to_int
    nw = if nw_a <= nw_b then nw_a else nw_b end
    ws = Array[UInt64].with_capacity(nw.to_u64)
    i = 0
    while i < nw
      ws.push!(@words[i] & other.words[i])
      i += 1
    end
    BitVec.new(words: take ws, nbits: min_bits)
  end

  pub def difference(other: BitVec) -> BitVec
    nw_a = @words.size.to_int
    nw_b = other.words.size.to_int
    ws = Array[UInt64].with_capacity(nw_a.to_u64)
    i = 0
    while i < nw_a
      wb = if i < nw_b then other.words[i] else 0_u64 end
      not_b = wb ^ 0xFFFFFFFFFFFFFFFF_u64
      ws.push!(@words[i] & not_b)
      i += 1
    end
    BitVec.new(words: take ws, nbits: @nbits)
  end

  pub def clear_all!
    i = 0
    nw = @words.size.to_int
    while i < nw
      @words[i] = 0_u64
      i += 1
    end
  end
end

# ============================================================
# 6. UnionFind — Disjoint Set Union (Path Compression + Rank)
# ============================================================

pub struct UnionFind
  parent: Array[Int64]
  rank: Array[Int64]
  comp_size: Array[Int64]
  count: Int64
  n: Int64
end

impl UnionFind
  pub def new(n: Int64) -> UnionFind
    sz = if n < 0 then 0 else n end
    p = Array[Int64].with_capacity(sz.to_u64)
    r = Array[Int64].with_capacity(sz.to_u64)
    cs = Array[Int64].with_capacity(sz.to_u64)
    i = 0
    while i < sz
      p.push!(i)
      r.push!(0)
      cs.push!(1)
      i += 1
    end
    UnionFind.new(parent: take p, rank: take r, comp_size: take cs, count: sz, n: sz)
  end

  pub def find!(x: Int64) -> Int64
    return -1 if !col_dsu_valid_id?(x, @n)
    root = x
    while @parent[root] != root
      root = @parent[root]
    end
    # Iterative path compression
    cur = x
    while @parent[cur] != root
      nxt = @parent[cur]
      @parent[cur] = root
      cur = nxt
    end
    root
  end

  pub def union!(a: Int64, b: Int64) -> Bool
    return false if !col_dsu_valid_id?(a, @n) || !col_dsu_valid_id?(b, @n)
    ra = find!(a)
    rb = find!(b)
    return false if ra == rb
    if @rank[ra] < @rank[rb]
      @parent[ra] = rb
      @comp_size[rb] += @comp_size[ra]
    elsif @rank[ra] > @rank[rb]
      @parent[rb] = ra
      @comp_size[ra] += @comp_size[rb]
    else
      @parent[rb] = ra
      @rank[ra] += 1
      @comp_size[ra] += @comp_size[rb]
    end
    @count -= 1
    true
  end

  pub def connected!(a: Int64, b: Int64) -> Bool
    return false if !col_dsu_valid_id?(a, @n) || !col_dsu_valid_id?(b, @n)
    find!(a) == find!(b)
  end

  pub def component_size!(x: Int64) -> Int64
    r = find!(x)
    return 0 if r < 0
    @comp_size[r]
  end

  pub def components -> Int64
    @count
  end

  pub def size -> Int64
    @n
  end
end

# ============================================================
# 7. Trie — Prefix Tree (Compact Sorted-Sibling Arena)
# ============================================================

pub struct Trie
  first_child: Array[Int64]
  next_sibling: Array[Int64]
  edge_byte: Array[UInt8]
  is_end: Array[UInt8]
  word_count: Int64
end

impl Trie
  pub def new -> Trie
    fc = Array[Int64].new
    ns = Array[Int64].new
    eb = Array[UInt8].new
    ie = Array[UInt8].new
    # Root node = index 0
    fc.push!(-1)
    ns.push!(-1)
    eb.push!(0_u8)
    ie.push!(0_u8)
    Trie.new(first_child: take fc, next_sibling: take ns, edge_byte: take eb, is_end: take ie, word_count: 0)
  end

  def find_child(node: Int64, b: UInt8) -> Int64
    ch = @first_child[node]
    while ch >= 0
      cb = @edge_byte[ch]
      return ch if cb == b
      return -1 if cb > b
      ch = @next_sibling[ch]
    end
    -1
  end

  def get_or_add_child!(node: Int64, b: UInt8) -> Int64
    prev = -1
    cur = @first_child[node]
    while cur >= 0 && @edge_byte[cur] < b
      prev = cur
      cur = @next_sibling[cur]
    end
    if cur >= 0 && @edge_byte[cur] == b
      return cur
    end
    nid = @first_child.size.to_int
    @first_child.push!(-1)
    @next_sibling.push!(cur)
    @edge_byte.push!(b)
    @is_end.push!(0_u8)
    if prev < 0
      @first_child[node] = nid
    else
      @next_sibling[prev] = nid
    end
    nid
  end

  pub def insert!(word: Str)
    node = 0
    i = 0
    len = word.size.to_int
    while i < len
      node = get_or_add_child!(node, word.byte_at(i))
      i += 1
    end
    if @is_end[node] == 0_u8
      @is_end[node] = 1_u8
      @word_count += 1
    end
  end

  def walk(s: Str) -> Int64
    node = 0
    i = 0
    len = s.size.to_int
    while i < len
      node = find_child(node, s.byte_at(i))
      return -1 if node < 0
      i += 1
    end
    node
  end

  pub def contains?(word: Str) -> Bool
    node = walk(word)
    node >= 0 && @is_end[node] == 1_u8
  end

  pub def starts_with?(prefix: Str) -> Bool
    walk(prefix) >= 0
  end

  pub def remove!(word: Str) -> Bool
    node = walk(word)
    return false if node < 0 || @is_end[node] == 0_u8
    @is_end[node] = 0_u8
    @word_count -= 1
    true
  end

  def collect_dfs(node: Int64, mut path: Array[UInt8], mut out: Array[String])
    if @is_end[node] == 1_u8
      buf = StringBuf.with_capacity(path.size)
      j = 0
      plen = path.size.to_int
      while j < plen
        buf.push_byte!(path[j])
        j += 1
      end
      out.push!(buf.freeze)
    end
    ch = @first_child[node]
    while ch >= 0
      path.push!(@edge_byte[ch])
      collect_dfs(ch, mut path, mut out)
      path.pop!
      ch = @next_sibling[ch]
    end
  end

  pub def keys_with_prefix(prefix: Str) -> Array[String]
    out = Array[String].new
    node = walk(prefix)
    return out if node < 0
    path = Array[UInt8].with_capacity((prefix.size.to_int + 16).to_u64)
    i = 0
    plen = prefix.size.to_int
    while i < plen
      path.push!(prefix.byte_at(i))
      i += 1
    end
    collect_dfs(node, mut path, mut out)
    out
  end

  pub def size -> Int64
    @word_count
  end

  pub def empty? -> Bool
    @word_count == 0
  end
end

# ============================================================
# 8. IntGraph — Adjacency List (BFS, DFS, Dijkstra, Toposort)
# ============================================================

pub struct IntGraph
  adj_to: Array[Array[Int64]]
  adj_w: Array[Array[Int64]]
  n: Int64
end

impl IntGraph
  pub def new(num_vertices: Int64) -> IntGraph
    nv = if num_vertices < 0 then 0 else num_vertices end
    to_list = Array[Array[Int64]].with_capacity(nv.to_u64)
    w_list = Array[Array[Int64]].with_capacity(nv.to_u64)
    i = 0
    while i < nv
      to_list.push!(Array[Int64].new)
      w_list.push!(Array[Int64].new)
      i += 1
    end
    IntGraph.new(adj_to: take to_list, adj_w: take w_list, n: nv)
  end

  pub def vertex_count -> Int64
    @n
  end

  pub def add_edge!(u: Int64, v: Int64, weight: Int64)
    return if u < 0 || u >= @n || v < 0 || v >= @n
    @adj_to[u].push!(v)
    @adj_w[u].push!(weight)
  end

  pub def add_undirected_edge!(u: Int64, v: Int64, weight: Int64)
    add_edge!(u, v, weight)
    add_edge!(v, u, weight)
  end

  pub def neighbors(u: Int64) -> Array[Int64]
    out = Array[Int64].new
    return out if u < 0 || u >= @n
    deg = @adj_to[u].size.to_int
    i = 0
    while i < deg
      out.push!(@adj_to[u][i])
      i += 1
    end
    out
  end

  pub def bfs(start: Int64) -> Array[Int64]
    order = Array[Int64].new
    return order if start < 0 || start >= @n
    vis = Array[UInt8].with_capacity(@n.to_u64)
    i = 0
    while i < @n
      vis.push!(0_u8)
      i += 1
    end
    q = DequeI64.with_capacity(@n)
    vis[start] = 1_u8
    q.push_back!(start)
    while !q.empty?
      u = q.pop_front!.unwrap
      order.push!(u)
      deg = @adj_to[u].size.to_int
      j = 0
      while j < deg
        v = @adj_to[u][j]
        if vis[v] == 0_u8
          vis[v] = 1_u8
          q.push_back!(v)
        end
        j += 1
      end
    end
    order
  end

  pub def dfs(start: Int64) -> Array[Int64]
    order = Array[Int64].new
    return order if start < 0 || start >= @n
    vis = Array[UInt8].with_capacity(@n.to_u64)
    i = 0
    while i < @n
      vis.push!(0_u8)
      i += 1
    end
    stack = Array[Int64].with_capacity(@n.to_u64)
    stack.push!(start)
    while !stack.empty?
      u = stack.pop!
      next if vis[u] == 1_u8
      vis[u] = 1_u8
      order.push!(u)
      # Push neighbors in reverse so first neighbor is visited first
      deg = @adj_to[u].size.to_int
      j = deg - 1
      while j >= 0
        v = @adj_to[u][j]
        if vis[v] == 0_u8
          stack.push!(v)
        end
        j -= 1
      end
    end
    order
  end

  # Dijkstra shortest distances from `start` (-1 indicates unreachable)
  pub def dijkstra(start: Int64) -> Array[Int64]
    dist = Array[Int64].with_capacity(@n.to_u64)
    i = 0
    while i < @n
      dist.push!(-1)
      i += 1
    end
    return dist if start < 0 || start >= @n

    dist[start] = 0
    # Binary min-heap of (distance, vertex) stored in parallel arrays
    hq_d = Array[Int64].new
    hq_v = Array[Int64].new
    hq_d.push!(0)
    hq_v.push!(start)

    while !hq_d.empty?
      # Pop min
      cur_d = hq_d[0]
      u = hq_v[0]
      last_d = hq_d.pop!
      last_v = hq_v.pop!
      hsz = hq_d.size.to_int
      if hsz > 0
        hq_d[0] = last_d
        hq_v[0] = last_v
        idx = 0
        while true
          l = col_heap_left(idx)
          r = col_heap_right(idx)
          sm = idx
          if l < hsz && hq_d[l] < hq_d[sm]
            sm = l
          end
          if r < hsz && hq_d[r] < hq_d[sm]
            sm = r
          end
          break if sm == idx
          td = hq_d[idx]
          tv = hq_v[idx]
          hq_d[idx] = hq_d[sm]
          hq_v[idx] = hq_v[sm]
          hq_d[sm] = td
          hq_v[sm] = tv
          idx = sm
        end
      end

      next if dist[u] >= 0 && cur_d > dist[u]

      deg = @adj_to[u].size.to_int
      j = 0
      while j < deg
        v = @adj_to[u][j]
        w = @adj_w[u][j]
        if w >= 0
          nd = cur_d + w
          if dist[v] < 0 || nd < dist[v]
            dist[v] = nd
            hq_d.push!(nd)
            hq_v.push!(v)
            ci = hq_d.size.to_int - 1
            while ci > 0
              p = col_heap_parent(ci)
              if hq_d[ci] < hq_d[p]
                td = hq_d[ci]
                tv = hq_v[ci]
                hq_d[ci] = hq_d[p]
                hq_v[ci] = hq_v[p]
                hq_d[p] = td
                hq_v[p] = tv
                ci = p
              else
                break
              end
            end
          end
        end
        j += 1
      end
    end

    dist
  end

  # Shortest path vertices from `start` to `target` via Dijkstra
  pub def shortest_path(start: Int64, target: Int64) -> Option[Array[Int64]]
    return None if start < 0 || start >= @n || target < 0 || target >= @n
    dist = Array[Int64].with_capacity(@n.to_u64)
    prev = Array[Int64].with_capacity(@n.to_u64)
    i = 0
    while i < @n
      dist.push!(-1)
      prev.push!(-1)
      i += 1
    end

    dist[start] = 0
    hq_d = Array[Int64].new
    hq_v = Array[Int64].new
    hq_d.push!(0)
    hq_v.push!(start)

    while !hq_d.empty?
      cur_d = hq_d[0]
      u = hq_v[0]
      last_d = hq_d.pop!
      last_v = hq_v.pop!
      hsz = hq_d.size.to_int
      if hsz > 0
        hq_d[0] = last_d
        hq_v[0] = last_v
        idx = 0
        while true
          l = col_heap_left(idx)
          r = col_heap_right(idx)
          sm = idx
          if l < hsz && hq_d[l] < hq_d[sm]
            sm = l
          end
          if r < hsz && hq_d[r] < hq_d[sm]
            sm = r
          end
          break if sm == idx
          td = hq_d[idx]
          tv = hq_v[idx]
          hq_d[idx] = hq_d[sm]
          hq_v[idx] = hq_v[sm]
          hq_d[sm] = td
          hq_v[sm] = tv
          idx = sm
        end
      end

      break if u == target
      next if dist[u] >= 0 && cur_d > dist[u]

      deg = @adj_to[u].size.to_int
      j = 0
      while j < deg
        v = @adj_to[u][j]
        w = @adj_w[u][j]
        if w >= 0
          nd = cur_d + w
          if dist[v] < 0 || nd < dist[v]
            dist[v] = nd
            prev[v] = u
            hq_d.push!(nd)
            hq_v.push!(v)
            ci = hq_d.size.to_int - 1
            while ci > 0
              p = col_heap_parent(ci)
              if hq_d[ci] < hq_d[p]
                td = hq_d[ci]
                tv = hq_v[ci]
                hq_d[ci] = hq_d[p]
                hq_v[ci] = hq_v[p]
                hq_d[p] = td
                hq_v[p] = tv
                ci = p
              else
                break
              end
            end
          end
        end
        j += 1
      end
    end

    return None if dist[target] < 0
    rev = Array[Int64].new
    cur = target
    while cur >= 0
      rev.push!(cur)
      break if cur == start
      cur = prev[cur]
    end
    path = Array[Int64].with_capacity(rev.size)
    k = rev.size.to_int - 1
    while k >= 0
      path.push!(rev[k])
      k -= 1
    end
    Some(take path)
  end

  # Kahn's topological sort — returns None if graph contains a cycle
  pub def toposort -> Option[Array[Int64]]
    indeg = Array[Int64].with_capacity(@n.to_u64)
    i = 0
    while i < @n
      indeg.push!(0)
      i += 1
    end
    u = 0
    while u < @n
      deg = @adj_to[u].size.to_int
      j = 0
      while j < deg
        v = @adj_to[u][j]
        indeg[v] += 1
        j += 1
      end
      u += 1
    end

    q = DequeI64.with_capacity(@n)
    i = 0
    while i < @n
      if indeg[i] == 0
        q.push_back!(i)
      end
      i += 1
    end

    order = Array[Int64].with_capacity(@n.to_u64)
    while !q.empty?
      cur = q.pop_front!.unwrap
      order.push!(cur)
      deg = @adj_to[cur].size.to_int
      j = 0
      while j < deg
        v = @adj_to[cur][j]
        indeg[v] -= 1
        if indeg[v] == 0
          q.push_back!(v)
        end
        j += 1
      end
    end

    if order.size.to_int == @n
      Some(take order)
    else
      None
    end
  end
end
