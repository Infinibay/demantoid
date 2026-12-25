# Demantoid Standard Library — Generic Deque, BinaryHeap, LruCache, BitVec & UnionFind

module StdColDeque

import std.prelude
import std.col.iter

# ============================================================
# Verified Circular Buffer, Heap & BitVec Index Kernels (Formally Verified)
# ============================================================

pub verified total def ring_next(idx: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && idx >= 0 && idx < cap
  ensures  res >= 0 && res < cap && (cap > 1 ==> res != idx)

  if idx + 1 < cap
    idx + 1
  else
    0
  end
end

pub verified total def ring_prev(idx: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && idx >= 0 && idx < cap
  ensures  res >= 0 && res < cap && (cap > 1 ==> res != idx)

  if idx == 0
    cap - 1
  else
    idx - 1
  end
end

pub verified total def ring_index(head: Int64, offset: Int64, cap: Int64) -> res: Int64
  requires cap > 0 && head >= 0 && head < cap && offset >= 0 && offset < cap
  ensures  res >= 0 && res < cap && (head + offset < cap ==> res == head + offset) && (head + offset >= cap ==> res == head + offset - cap)

  if head < cap - offset
    head + offset
  else
    head - (cap - offset)
  end
end

pub verified total def heap_parent(idx: Int64) -> res: Int64
  requires idx > 0 && idx <= 1000000000
  ensures  res >= 0 && res < idx && res * 2 + 1 <= idx && idx <= res * 2 + 2

  (idx - 1) / 2
end

pub verified total def heap_left(idx: Int64) -> res: Int64
  requires idx >= 0 && idx <= 500000000
  ensures  res > idx && (res - 1) / 2 == idx

  idx * 2 + 1
end

pub verified total def heap_right(idx: Int64) -> res: Int64
  requires idx >= 0 && idx <= 500000000
  ensures  res > idx + 1 && (res - 1) / 2 == idx

  idx * 2 + 2
end

pub verified total def bitvec_word(bit_idx: Int64) -> res: Int64
  requires bit_idx >= 0 && bit_idx <= 1000000000
  ensures  res >= 0 && res * 64 <= bit_idx && bit_idx < (res + 1) * 64

  bit_idx / 64
end

pub verified total def bitvec_offset(bit_idx: Int64) -> res: Int64
  requires bit_idx >= 0 && bit_idx <= 1000000000
  ensures  res >= 0 && res < 64 && (bit_idx / 64) * 64 + res == bit_idx

  bit_idx % 64
end

# ============================================================
# Private Helpers
# ============================================================

def deque_next_pow2(n: Int64) -> Int64
  return 8 if n <= 8
  return 1073741824 if n >= 1073741824
  lz = Bits.clz((n - 1).to_u64)
  (1_u64 << (64_u64 - lz)).to_i64
end

def popcount_u64(x: UInt64) -> Int64
  Bits.popcount(x).to_i64
end

# ============================================================
# 1. Deque[T] — O(1) Generic Circular Buffer Double-Ended Queue
# ============================================================

pub struct Deque[T]
  buf: Array[Option[T]]
  head: Int64
  len: Int64
  cap: Int64
end

impl[T] Deque[T]
  pub def with_capacity(n: Int64) -> Deque[T]
    c = deque_next_pow2(n)
    b = Array[Option[T]].filled(c.to_u64, None)
    Deque[T].new(buf: take b, head: 0, len: 0, cap: c)
  end

  pub def new -> Deque[T]
    Deque[T].with_capacity(8)
  end

  def grow!
    new_cap = @cap * 2
    nb = Array[Option[T]].with_capacity(new_cap.to_u64)
    i = 0
    while i < @len
      idx = ring_index(@head, i, @cap)
      nb.push!(@buf[idx])
      i += 1
    end
    while i < new_cap
      nb.push!(None)
      i += 1
    end
    @buf = take nb
    @head = 0
    @cap = new_cap
  end

  pub def push_back!(val: T)
    if @len >= @cap
      grow!
    end
    tail = ring_index(@head, @len, @cap)
    @buf[tail] = Some(val)
    @len += 1
  end

  pub def push_front!(val: T)
    if @len >= @cap
      grow!
    end
    @head = ring_prev(@head, @cap)
    @buf[@head] = Some(val)
    @len += 1
  end

  pub def pop_front! -> Option[T]
    return None if @len == 0
    val = @buf[@head]
    @buf[@head] = None
    @head = ring_next(@head, @cap)
    @len -= 1
    val
  end

  pub def pop_back! -> Option[T]
    return None if @len == 0
    tail = ring_index(@head, @len - 1, @cap)
    val = @buf[tail]
    @buf[tail] = None
    @len -= 1
    val
  end

  pub def front -> Option[T]
    return None if @len == 0
    @buf[@head]
  end

  pub def back -> Option[T]
    return None if @len == 0
    tail = ring_index(@head, @len - 1, @cap)
    @buf[tail]
  end

  pub def get(idx: Int64) -> Option[T]
    return None if idx < 0 || idx >= @len
    slot = ring_index(@head, idx, @cap)
    @buf[slot]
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

  pub def clear!
    i = 0
    while i < @len
      slot = ring_index(@head, i, @cap)
      @buf[slot] = None
      i += 1
    end
    @head = 0
    @len = 0
  end

  pub def iter -> DequeIter[T]
    out = Array[T].with_capacity(@len.to_u64)
    i = 0
    while i < @len
      slot = ring_index(@head, i, @cap)
      if v = @buf[slot]
        out.push!(v)
      end
      i += 1
    end
    DequeIter[T].new(items: take out, pos: 0)
  end
end

pub struct DequeIter[T]
  items: Array[T]
  pos: Int64
end

impl[T] DequeIter[T]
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

impl[T] Iterator[T] for DequeIter[T]
end

impl[T] Enumerable[T] for DequeIter[T]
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

impl[T] Enumerable[T] for Deque[T]
  pub def each
    i = 0
    while i < @len
      slot = ring_index(@head, i, @cap)
      if v = @buf[slot]
        yield v
      end
      i += 1
    end
  end
end

# ============================================================
# 2. BinaryHeap[T: Comparable] — Generic Min-Heap
# ============================================================

pub struct BinaryHeap[T: Comparable]
  data: Array[T]
end

impl[T: Comparable] BinaryHeap[T]
  pub def new -> BinaryHeap[T]
    BinaryHeap[T].new(data: Array[T].new)
  end

  pub def push!(val: T)
    @data.push!(val)
    idx = @data.size.to_int - 1
    while idx > 0
      p = heap_parent(idx)
      if @data[idx].compare(@data[p]) < 0
        @data[idx], @data[p] = @data[p], @data[idx]
        idx = p
      else
        break
      end
    end
  end

  pub def pop! -> Option[T]
    n = @data.size.to_int
    return None if n == 0
    top = @data[0]
    if n == 1
      @data.pop!
      return Some(top)
    end
    @data[0] = @data[n - 1]
    @data.pop!
    new_n = n - 1
    idx = 0
    while true
      left = heap_left(idx)
      break if left >= new_n
      right = heap_right(idx)
      smallest = left
      if right < new_n && @data[right].compare(@data[left]) < 0
        smallest = right
      end
      if @data[smallest].compare(@data[idx]) < 0
        @data[idx], @data[smallest] = @data[smallest], @data[idx]
        idx = smallest
      else
        break
      end
    end
    Some(top)
  end

  pub def peek -> Option[T]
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
# 3. LruCache[K: Hashable + Equatable, V] — Bounded O(1) LRU Cache
# ============================================================

pub struct LruCache[K: Hashable + Equatable, V]
  node_keys: Array[Option[K]]
  node_vals: Array[Option[V]]
  node_prev: Array[Int64]
  node_next: Array[Int64]
  free_slots: Array[Int64]
  ht_keys: Array[Option[K]]
  ht_nodes: Array[Int64]
  ht_states: Array[UInt8]
  ht_cap: Int64
  ht_tomb: Int64
  head: Int64
  tail: Int64
  len: Int64
  max_cap: Int64
end

impl[K: Hashable + Equatable, V] LruCache[K, V]
  pub def with_capacity(cap: Int64) -> LruCache[K, V]
    mc = if cap < 1 then 1 else cap end
    hcap = deque_next_pow2(mc * 2 + 4)
    hks = Array[Option[K]].with_capacity(hcap.to_u64)
    hns = Array[Int64].with_capacity(hcap.to_u64)
    hst = Array[UInt8].with_capacity(hcap.to_u64)
    i = 0
    while i < hcap
      hks.push!(None)
      hns.push!(-1)
      hst.push!(0_u8)
      i += 1
    end
    LruCache[K, V].new(
      node_keys: Array[Option[K]].with_capacity(mc.to_u64),
      node_vals: Array[Option[V]].with_capacity(mc.to_u64),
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

  def ht_find_slot(k: K) -> Int64
    mask = @ht_cap - 1
    slot = (k.hash64 & mask.to_u64).to_i64
    step = 0
    while step < @ht_cap
      s = @ht_states[slot]
      if s == 0_u8
        return -1
      elsif s == 1_u8
        if ek = @ht_keys[slot]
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

  def ht_rehash!
    new_cap = if @len * 10 >= @ht_cap * 6 then @ht_cap * 2 else @ht_cap end
    new_mask = new_cap - 1
    nks = Array[Option[K]].with_capacity(new_cap.to_u64)
    nns = Array[Int64].with_capacity(new_cap.to_u64)
    nst = Array[UInt8].with_capacity(new_cap.to_u64)
    i = 0
    while i < new_cap
      nks.push!(None)
      nns.push!(-1)
      nst.push!(0_u8)
      i += 1
    end
    i = 0
    while i < @ht_cap
      if @ht_states[i] == 1_u8
        if ek = @ht_keys[i]
          slot = (ek.hash64 & new_mask.to_u64).to_i64
          while nst[slot] != 0_u8
            slot = (slot + 1) & new_mask
          end
          nks[slot] = Some(ek)
          nns[slot] = @ht_nodes[i]
          nst[slot] = 1_u8
        end
      end
      i += 1
    end
    @ht_keys = take nks
    @ht_nodes = take nns
    @ht_states = take nst
    @ht_cap = new_cap
    @ht_tomb = 0
  end

  def ht_insert!(k: K, node_idx: Int64)
    if (@len + @ht_tomb + 1) * 10 >= @ht_cap * 7
      ht_rehash!
    end
    mask = @ht_cap - 1
    slot = (k.hash64 & mask.to_u64).to_i64
    first_tomb = -1
    step = 0
    while step < @ht_cap
      s = @ht_states[slot]
      if s == 0_u8
        target = if first_tomb >= 0 then first_tomb else slot end
        if first_tomb >= 0
          @ht_tomb -= 1
        end
        @ht_keys[target] = Some(k)
        @ht_nodes[target] = node_idx
        @ht_states[target] = 1_u8
        return
      elsif s == 2_u8
        if first_tomb < 0
          first_tomb = slot
        end
      elsif s == 1_u8
        if ek = @ht_keys[slot]
          if ek.equals?(k)
            @ht_nodes[slot] = node_idx
            return
          end
        end
      end
      slot = (slot + 1) & mask
      step += 1
    end
  end

  def ht_delete!(k: K)
    slot = ht_find_slot(k)
    return if slot < 0
    @ht_keys[slot] = None
    @ht_nodes[slot] = -1
    @ht_states[slot] = 2_u8
    @ht_tomb += 1
  end

  def unlink!(idx: Int64)
    p = @node_prev[idx]
    nx = @node_next[idx]
    if p >= 0
      @node_next[p] = nx
    else
      @head = nx
    end
    if nx >= 0
      @node_prev[nx] = p
    else
      @tail = p
    end
    @node_prev[idx] = -1
    @node_next[idx] = -1
  end

  def link_front!(idx: Int64)
    @node_prev[idx] = -1
    @node_next[idx] = @head
    if @head >= 0
      @node_prev[@head] = idx
    else
      @tail = idx
    end
    @head = idx
  end

  def move_to_front!(idx: Int64)
    return if idx == @head
    unlink!(idx)
    link_front!(idx)
  end

  pub def get!(k: K) -> Option[V]
    slot = ht_find_slot(k)
    return None if slot < 0
    idx = @ht_nodes[slot]
    move_to_front!(idx)
    @node_vals[idx]
  end

  pub def has?(k: K) -> Bool
    ht_find_slot(k) >= 0
  end

  pub def put!(k: K, v: V)
    slot = ht_find_slot(k)
    if slot >= 0
      idx = @ht_nodes[slot]
      @node_vals[idx] = Some(v)
      move_to_front!(idx)
      return
    end

    node_idx = -1
    if @len >= @max_cap
      # Evict least recently used (tail)
      evict = @tail
      if evict >= 0
        if old_k = @node_keys[evict]
          ht_delete!(old_k)
        end
        unlink!(evict)
        @len -= 1
        node_idx = evict
        @node_keys[node_idx] = Some(k)
        @node_vals[node_idx] = Some(v)
      end
    elsif !@free_slots.empty?
      node_idx = @free_slots[@free_slots.size.to_int - 1]
      @free_slots.pop!
      @node_keys[node_idx] = Some(k)
      @node_vals[node_idx] = Some(v)
    else
      node_idx = @node_keys.size.to_int
      @node_keys.push!(Some(k))
      @node_vals.push!(Some(v))
      @node_prev.push!(-1)
      @node_next.push!(-1)
    end

    if node_idx >= 0
      link_front!(node_idx)
      @len += 1
      ht_insert!(k, node_idx)
    end
  end

  pub def size -> Int64
    @len
  end

  pub def len -> Int64
    @len
  end

  pub def clear!
    @node_keys.clear!
    @node_vals.clear!
    @node_prev.clear!
    @node_next.clear!
    @free_slots.clear!
    i = 0
    while i < @ht_cap
      @ht_keys[i] = None
      @ht_nodes[i] = -1
      @ht_states[i] = 0_u8
      i += 1
    end
    @ht_tomb = 0
    @head = -1
    @tail = -1
    @len = 0
  end
end

# ============================================================
# 4. BitVec — Dynamic Heap Bitvector
# ============================================================

pub struct BitVec
  words: Array[UInt64]
  nbits: Int64

  invariant @nbits >= 0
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
    w = bitvec_word(idx)
    while @words.size.to_int <= w
      @words.push!(0_u64)
    end
  end

  pub def set!(idx: Int64)
    return if idx < 0
    ensure_bit!(idx)
    w = bitvec_word(idx)
    off = bitvec_offset(idx).to_u64
    @words[w] = @words[w] | (1_u64 << off)
  end

  pub def clear!(idx: Int64)
    return if idx < 0 || idx >= @nbits
    w = bitvec_word(idx)
    return if w >= @words.size.to_int
    off = bitvec_offset(idx).to_u64
    mask = (1_u64 << off) ^ 0xFFFFFFFFFFFFFFFF_u64
    @words[w] = @words[w] & mask
  end

  pub def toggle!(idx: Int64)
    return if idx < 0
    ensure_bit!(idx)
    w = bitvec_word(idx)
    off = bitvec_offset(idx).to_u64
    @words[w] = @words[w] ^ (1_u64 << off)
  end

  pub def has?(idx: Int64) -> Bool
    return false if idx < 0 || idx >= @nbits
    w = bitvec_word(idx)
    return false if w >= @words.size.to_int
    off = bitvec_offset(idx).to_u64
    ((@words[w] >> off) & 1_u64) != 0_u64
  end

  pub def count -> Int64
    total = 0
    i = 0
    nw = @words.size.to_int
    while i < nw
      total += popcount_u64(@words[i])
      i += 1
    end
    total
  end

  pub verified total def len -> res: Int64
    ensures res == @nbits && res >= 0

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
# 5. UnionFind — Disjoint Set Union (Path Compression + Rank)
# ============================================================

pub struct UnionFind
  parent: Array[Int64]
  rank: Array[Int64]
  comp_size: Array[Int64]
  count: Int64
  n: Int64

  invariant @n >= 0 && @count >= 0 && @count <= @n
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
    return -1 if x < 0 || x >= @n
    root = x
    while @parent[root] != root
      root = @parent[root]
    end
    cur = x
    while @parent[cur] != root
      nxt = @parent[cur]
      @parent[cur] = root
      cur = nxt
    end
    root
  end

  pub def union!(a: Int64, b: Int64) -> Bool
    return false if a < 0 || a >= @n || b < 0 || b >= @n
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
    return false if a < 0 || a >= @n || b < 0 || b >= @n
    find!(a) == find!(b)
  end

  pub def component_size!(x: Int64) -> Int64
    r = find!(x)
    return 0 if r < 0
    @comp_size[r]
  end

  pub verified total def components -> res: Int64
    ensures res == @count && res >= 0 && res <= @n

    @count
  end

  pub verified total def size -> res: Int64
    ensures res == @n && res >= 0

    @n
  end
end
