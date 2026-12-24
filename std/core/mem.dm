# Demantoid Standard Library — Bare-Metal Memory Math, Arenas, Pools & Stack Ring Buffers
# 100% `no_alloc`: consolidates alignment/region math, generational pool stats, fixed pools,
# stack bump arena, secure scrub/compare, and fixed-capacity stack ring buffers.

module StdCoreMem
no_alloc

# ============================================================
# Verified Alignment & Memory Budget Kernels (Formally Verified)
# ============================================================

pub verified total def align_down(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  res + (addr % align) == addr

  addr - (addr % align)
end

pub verified total def align_up(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  requires addr <= UInt64::MAX - align
  ensures  ((addr % align) == 0 ==> res == addr)
  ensures  ((addr % align) != 0 ==> res == addr + (align - (addr % align)))

  rem = addr % align
  if rem == 0
    addr
  else
    addr + (align - rem)
  end
end

pub verified total def align16_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 16
  ensures  res >= addr && res < addr + 16 && (res % 16) == 0

  rem = addr % 16
  if rem == 0
    addr
  else
    addr + (16 - rem)
  end
end

pub verified total def align_page_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 4096
  ensures  res >= addr && res < addr + 4096 && (res % 4096) == 0

  rem = addr % 4096
  if rem == 0
    addr
  else
    addr + (4096 - rem)
  end
end

pub verified total def pad_bytes(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  ((addr % align) == 0 ==> res == 0)
  ensures  ((addr % align) != 0 ==> res == align - (addr % align))

  rem = addr % align
  if rem == 0
    0
  else
    align - rem
  end
end

pub verified total def kb(n: UInt64) -> res: UInt64
  requires n <= 18014398509481983
  ensures  (res % 1024) == 0 && (res / 1024) == n

  n * 1024
end

pub verified total def mb(n: UInt64) -> res: UInt64
  requires n <= 17592186044415
  ensures  (res % 1048576) == 0 && (res / 1048576) == n

  n * 1048576
end

pub verified total def gb(n: UInt64) -> res: UInt64
  requires n <= 17179869183
  ensures  (res % 1073741824) == 0 && (res / 1073741824) == n

  n * 1073741824
end

# Ergonomic byte-size unit extensions (`no_alloc`): `64.kb`, `16.mb`, `2.gb`
extend Int64
  pub def kb -> Int64 = self * 1024
  pub def mb -> Int64 = self * 1048576
  pub def gb -> Int64 = self * 1073741824
end

extend UInt64
  pub def kb -> UInt64 = self * 1024_u64
  pub def mb -> UInt64 = self * 1048576_u64
  pub def gb -> UInt64 = self * 1073741824_u64
end

# Non-verified lightweight predicates
pub def aligned?(addr: UInt64, align: UInt64) -> Bool
  align > 0_u64 && (addr % align) == 0_u64
end

pub def slab_slots(region_bytes: UInt64, block_size: UInt64) -> UInt64
  return 0_u64 if block_size == 0_u64
  region_bytes / block_size
end

pub def bump_can_alloc?(offset: UInt64, req_size: UInt64, cap: UInt64) -> Bool
  offset <= cap && req_size <= cap - offset
end

# ============================================================
# Verified Generational Pool & Ring Buffer Index Kernels (Formally Verified)
# ============================================================

pub verified total def pool_next_gen(gen: UInt64) -> res: UInt64
  requires gen <= 4294967295
  ensures  res >= 1 && res <= 4294967295
  ensures  (gen < 4294967295 ==> res == gen + 1)
  ensures  (gen == 4294967295 ==> res == 1)

  if gen >= 4294967295
    1
  else
    gen + 1
  end
end

pub verified total def pool_next_cap(cap: UInt64) -> res: UInt64
  requires cap <= 1073741824
  ensures  res >= 16 && res > cap && res <= 2147483648

  if cap < 16
    16
  else
    cap * 2
  end
end

pub verified total def ring_next_idx(idx: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && idx < cap
  ensures  res < cap
  ensures  (idx + 1 == cap ==> res == 0)
  ensures  (idx + 1 < cap ==> res == idx + 1)

  if idx + 1 == cap
    0
  else
    idx + 1
  end
end

pub verified total def ring_tail_idx(head: UInt64, len: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && head < cap && len < cap
  ensures  res < cap
  ensures  (head + len < cap ==> res == head + len)
  ensures  (head + len >= cap ==> res == head + len - cap)

  dist = cap - head
  if len < dist
    head + len
  else
    len - dist
  end
end

pub verified total def ring_free_space(len: UInt64, cap: UInt64) -> res: UInt64
  requires len <= cap
  ensures  res <= cap && res + len == cap

  cap - len
end

# ============================================================
# Generational Pool Types (`GraphNode`, `PoolStats`)
# ============================================================

pub struct GraphNode
  label: String
  weight: Int64
  parent_idx: Int64
  has_parent: Bool
end

impl GraphNode
  pub def root(label: String, weight: Int64) -> GraphNode
    GraphNode.new(label: take label, weight: weight, parent_idx: -1, has_parent: false)
  end

  pub def child(label: String, weight: Int64, parent_idx: Int64) -> GraphNode
    GraphNode.new(label: take label, weight: weight, parent_idx: parent_idx, has_parent: true)
  end
end

pub struct PoolStats
  active: Size
  capacity: Size
  free_slots: Size
  total_inserts: UInt64
  total_removes: UInt64

  invariant @free_slots <= @capacity
end

impl PoolStats
  pub verified total def from_counts(active: Size, capacity: Size, total_inserts: UInt64, total_removes: UInt64) -> res: PoolStats
    ensures res.active == active && res.capacity == capacity && res.free_slots <= res.capacity

    free = if capacity >= active then capacity - active else 0_u64 end
    PoolStats.new(
      active: active,
      capacity: capacity,
      free_slots: free,
      total_inserts: total_inserts,
      total_removes: total_removes
    )
  end

  pub def utilization_pct -> Int64
    return 0 if @capacity == 0_u64
    ((@active * 100_u64) / @capacity).to_i64
  end

  pub def free_pct -> Int64
    return 0 if @capacity == 0_u64
    ((@free_slots * 100_u64) / @capacity).to_i64
  end
end

# ============================================================
# Fixed-Capacity Stack Ring Buffers (`RingBuf64`, `RingBuf256`, `RingBufI64`)
# ============================================================

#[align(64)]
pub struct RingBuf64
  data: FixedArray[UInt8, 64]
  head: Size
  len: Size

  invariant @head < 64_u64 && @len <= 64_u64
end

impl RingBuf64
  pub def new -> RingBuf64
    RingBuf64.new(data: FixedArray.filled(0_u8), head: 0_u64, len: 0_u64)
  end

  pub verified total def empty? -> res: Bool
    ensures res == (@len == 0_u64)

    @len == 0_u64
  end

  pub verified total def full? -> res: Bool
    ensures res == (@len == 64_u64)

    @len == 64_u64
  end

  pub verified total def size -> res: Size
    ensures res == @len && res <= 64_u64

    @len
  end

  pub verified total def remaining -> res: Size
    ensures res == 64_u64 - @len && res <= 64_u64

    ring_free_space(@len, 64_u64)
  end

  pub verified total def push!(byte: UInt8) -> res: Bool
    ensures old(@len) == 64_u64 ==> (res == false && @len == old(@len))
    ensures old(@len) < 64_u64 ==> (res == true && @len == old(@len) + 1_u64)

    return false if @len == 64_u64
    tail = ring_tail_idx(@head, @len, 64_u64)
    @data[tail] = byte
    @len += 1_u64
    true
  end

  pub verified total def pop_or_zero! -> UInt8
    ensures old(@len) == 0_u64 ==> @len == 0_u64
    ensures old(@len) > 0_u64 ==> @len == old(@len) - 1_u64

    return 0_u8 if @len == 0_u64
    val = @data[@head]
    @head = ring_next_idx(@head, 64_u64)
    @len -= 1_u64
    val
  end

  pub verified total def peek_or_zero -> UInt8
    return 0_u8 if @len == 0_u64
    @data[@head]
  end

  pub verified total def clear!
    ensures @head == 0_u64 && @len == 0_u64

    @head = 0_u64
    @len = 0_u64
  end
end

#[align(64)]
pub struct RingBuf256
  data: FixedArray[UInt8, 256]
  head: Size
  len: Size

  invariant @head < 256_u64 && @len <= 256_u64
end

impl RingBuf256
  pub def new -> RingBuf256
    RingBuf256.new(data: FixedArray.filled(0_u8), head: 0_u64, len: 0_u64)
  end

  pub verified total def empty? -> res: Bool
    ensures res == (@len == 0_u64)

    @len == 0_u64
  end

  pub verified total def full? -> res: Bool
    ensures res == (@len == 256_u64)

    @len == 256_u64
  end

  pub verified total def size -> res: Size
    ensures res == @len && res <= 256_u64

    @len
  end

  pub verified total def remaining -> res: Size
    ensures res == 256_u64 - @len && res <= 256_u64

    ring_free_space(@len, 256_u64)
  end

  pub verified total def push!(byte: UInt8) -> res: Bool
    ensures old(@len) == 256_u64 ==> (res == false && @len == old(@len))
    ensures old(@len) < 256_u64 ==> (res == true && @len == old(@len) + 1_u64)

    return false if @len == 256_u64
    tail = ring_tail_idx(@head, @len, 256_u64)
    @data[tail] = byte
    @len += 1_u64
    true
  end

  pub verified total def pop_or_zero! -> UInt8
    ensures old(@len) == 0_u64 ==> @len == 0_u64
    ensures old(@len) > 0_u64 ==> @len == old(@len) - 1_u64

    return 0_u8 if @len == 0_u64
    val = @data[@head]
    @head = ring_next_idx(@head, 256_u64)
    @len -= 1_u64
    val
  end

  pub verified total def peek_or_zero -> UInt8
    return 0_u8 if @len == 0_u64
    @data[@head]
  end

  pub verified total def clear!
    ensures @head == 0_u64 && @len == 0_u64

    @head = 0_u64
    @len = 0_u64
  end
end

#[align(64)]
pub struct RingBufI64
  data: FixedArray[Int64, 64]
  head: Size
  len: Size

  invariant @head < 64_u64 && @len <= 64_u64
end

impl RingBufI64
  pub def new -> RingBufI64
    RingBufI64.new(data: FixedArray.filled(0), head: 0_u64, len: 0_u64)
  end

  pub verified total def empty? -> res: Bool
    ensures res == (@len == 0_u64)

    @len == 0_u64
  end

  pub verified total def full? -> res: Bool
    ensures res == (@len == 64_u64)

    @len == 64_u64
  end

  pub verified total def size -> res: Size
    ensures res == @len && res <= 64_u64

    @len
  end

  pub verified total def remaining -> res: Size
    ensures res == 64_u64 - @len && res <= 64_u64

    ring_free_space(@len, 64_u64)
  end

  pub verified total def push!(val: Int64) -> res: Bool
    ensures old(@len) == 64_u64 ==> (res == false && @len == old(@len))
    ensures old(@len) < 64_u64 ==> (res == true && @len == old(@len) + 1_u64)

    return false if @len == 64_u64
    tail = ring_tail_idx(@head, @len, 64_u64)
    @data[tail] = val
    @len += 1_u64
    true
  end

  pub verified total def pop_or_zero! -> Int64
    ensures old(@len) == 0_u64 ==> @len == 0_u64
    ensures old(@len) > 0_u64 ==> @len == old(@len) - 1_u64

    return 0 if @len == 0_u64
    val = @data[@head]
    @head = ring_next_idx(@head, 64_u64)
    @len -= 1_u64
    val
  end

  pub verified total def peek_or_zero -> Int64
    return 0 if @len == 0_u64
    @data[@head]
  end

  pub verified total def clear!
    ensures @head == 0_u64 && @len == 0_u64

    @head = 0_u64
    @len = 0_u64
  end
end

# ============================================================
# Pure `no_alloc` Secure Scrub, Constant-Time Compare & Copy
# Backed by native LLVM `Mem.volatile_zero`, `Mem.volatile_read_u8`,
# and `Mem.compiler_fence` so `-O3` DSE / short-circuiting cannot strip them.
# ============================================================

pub def zero_secure_ptr!(ptr: RawPtr, len: UInt64)
  return if Ffi.null?(ptr) || len == 0_u64
  Mem.volatile_zero(ptr, len)
  Mem.compiler_fence()
end

pub def zero_secure_64!(mut buf: FixedArray[UInt8, 64]) -> UInt8
  Mem.volatile_zero(Mem.addr_of(mut buf), 64_u64)
  Mem.compiler_fence()
  acc: UInt8 = 0_u8
  i: Size = 0_u64
  while i < 64_u64
    acc = acc | Mem.volatile_read_u8(Mem.addr_of(buf[i]))
    i += 1_u64
  end
  Mem.compiler_fence()
  acc
end

pub def zero_secure_256!(mut buf: FixedArray[UInt8, 256]) -> UInt8
  Mem.volatile_zero(Mem.addr_of(mut buf), 256_u64)
  Mem.compiler_fence()
  acc: UInt8 = 0_u8
  i: Size = 0_u64
  while i < 256_u64
    acc = acc | Mem.volatile_read_u8(Mem.addr_of(buf[i]))
    i += 1_u64
  end
  Mem.compiler_fence()
  acc
end

pub verified total def fill_64!(mut buf: FixedArray[UInt8, 64], byte: UInt8)
  i: Size = 0_u64
  while i < 64_u64
    invariant i <= 64_u64
    decreases 64_u64 - i
    buf[i] = byte
    i += 1_u64
  end
end

pub verified total def copy_64!(mut dst: FixedArray[UInt8, 64], src: FixedArray[UInt8, 64], len: Size)
  limit = if len < 64_u64 then len else 64_u64 end
  i: Size = 0_u64
  while i < limit
    invariant i <= limit && limit <= 64_u64
    decreases limit - i
    dst[i] = src[i]
    i += 1_u64
  end
end

pub def ct_eq_64?(a: FixedArray[UInt8, 64], b: FixedArray[UInt8, 64]) -> Bool
  diff: UInt8 = 0_u8
  i: Size = 0_u64
  while i < 64_u64
    ba = Mem.volatile_read_u8(Mem.addr_of(a[i]))
    bb = Mem.volatile_read_u8(Mem.addr_of(b[i]))
    diff = diff | (ba ^ bb)
    Mem.compiler_fence()
    i += 1_u64
  end
  Mem.compiler_fence()
  diff == 0_u8
end

pub def ct_eq_bytes?(a: Bytes, b: Bytes) -> Bool
  na = a.size
  nb = b.size
  return false if na != nb
  diff: UInt8 = 0_u8
  i: Size = 0_u64
  while i < na
    ba = Mem.volatile_read_u8(a.slice(i, i + 1_u64).as_ptr)
    bb = Mem.volatile_read_u8(b.slice(i, i + 1_u64).as_ptr)
    diff = diff | (ba ^ bb)
    Mem.compiler_fence()
    i += 1_u64
  end
  Mem.compiler_fence()
  diff == 0_u8
end

# ============================================================
# FixedPool64: O(1) Bitmap-Backed 64-Slot Stack Pool (`no_alloc`)
# ============================================================

pub struct FixedPool64
  occupied: UInt64
  values: FixedArray[Int64, 64]
end

impl FixedPool64
  pub def new -> FixedPool64
    FixedPool64.new(occupied: 0_u64, values: FixedArray.filled(0))
  end

  pub def capacity -> UInt64 = 64_u64
  pub def used_count -> UInt64 = Bits.popcount(@occupied)
  pub def free_count -> UInt64 = 64_u64 - Bits.popcount(@occupied)
  pub def empty? -> Bool = @occupied == 0_u64
  pub def full? -> Bool = @occupied == 0xFFFFFFFFFFFFFFFF_u64

  pub def is_allocated?(slot: UInt64) -> Bool
    return false if slot >= 64_u64
    ((@occupied >> slot) & 1_u64) != 0_u64
  end

  pub def alloc!(val: Int64) -> Option[UInt64]
    free_mask = @occupied ^ 0xFFFFFFFFFFFFFFFF_u64
    return None if free_mask == 0_u64
    slot = Bits.ctz(free_mask)
    return None if slot >= 64_u64
    @occupied = @occupied | (1_u64 << slot)
    @values[slot.to_size] = val
    Some(slot)
  end

  pub def get(slot: UInt64) -> Option[Int64]
    return None if slot >= 64_u64
    return None if ((@occupied >> slot) & 1_u64) == 0_u64
    Some(@values[slot.to_size])
  end

  pub def set!(slot: UInt64, val: Int64) -> Bool
    return false if slot >= 64_u64
    return false if ((@occupied >> slot) & 1_u64) == 0_u64
    @values[slot.to_size] = val
    true
  end

  pub def free!(slot: UInt64) -> Bool
    return false if slot >= 64_u64
    return false if ((@occupied >> slot) & 1_u64) == 0_u64
    @values[slot.to_size] = 0
    @occupied = @occupied & ((1_u64 << slot) ^ 0xFFFFFFFFFFFFFFFF_u64)
    true
  end

  pub def clear_secure! -> Int64
    Mem.volatile_zero(Mem.addr_of(mut @values), 512_u64)
    Mem.compiler_fence()
    @occupied = 0_u64
    acc = 0
    i: Size = 0_u64
    while i < 64_u64
      v = Mem.volatile_read_u64(Mem.addr_of(@values[i])).to_i64
      acc = acc | v
      i += 1_u64
    end
    Mem.compiler_fence()
    acc
  end
end

# ============================================================
# BumpArena256: Fixed-Capacity Aligned Stack Arena (`no_alloc`)
# ============================================================

#[align(64)]
pub struct BumpArena256
  data: FixedArray[UInt8, 256]
  offset: Size

  invariant @offset <= 256_u64
end

impl BumpArena256
  pub def new -> BumpArena256
    BumpArena256.new(data: FixedArray.filled(0_u8), offset: 0_u64)
  end

  pub verified total def capacity -> res: Size
    ensures res == 256_u64

    256_u64
  end

  pub verified total def used -> res: Size
    ensures res == @offset && res <= 256_u64

    @offset
  end

  pub verified total def remaining -> res: Size
    ensures res == 256_u64 - @offset && res <= 256_u64

    256_u64 - @offset
  end

  pub verified total def alloc_aligned!(req_size: Size, align: Size) -> Option[Size]
    return None if align == 0_u64 || align > 256_u64
    aligned = align_up(@offset, align)
    return None if aligned > 256_u64
    return None if req_size > 256_u64 - aligned
    @offset = aligned + req_size
    Some(aligned)
  end

  pub verified total def write_byte!(pos: Size, b: UInt8) -> res: Bool
    ensures pos >= 256_u64 ==> res == false
    ensures pos < 256_u64 ==> res == true

    return false if pos >= 256_u64
    @data[pos] = b
    true
  end

  pub verified total def read_byte(pos: Size) -> Option[UInt8]
    return None if pos >= 256_u64
    Some(@data[pos])
  end

  pub def reset_secure! -> UInt8
    @offset = 0_u64
    zero_secure_256!(mut @data)
  end
end

# ============================================================
# Cache Prefetch & Non-Temporal Streaming Memory Primitives
# ============================================================

# Prefetches cache line at `ptr` for reading (`PREFETCHT0/1/2/NTA` on x86_64, `PRFM` on ARM64).
pub def prefetch_read(ptr: RawPtr, locality: Int64 = 3)
  Mem.prefetch_read(ptr, locality)
end

# Prefetches cache line at `ptr` for writing (`PREFETCHW` on x86_64, `PRFM PSTL1KEEP` on ARM64).
pub def prefetch_write(ptr: RawPtr, locality: Int64 = 3)
  Mem.prefetch_write(ptr, locality)
end

# Non-temporal 64-bit store bypassing L1/L2 cache (`MOVNTI` on x86_64, `STNP` on ARM64).
pub def stream_store_u64!(ptr: RawPtr, val: UInt64)
  Mem.stream_store_u64(ptr, val)
end

# Non-temporal 128-bit store bypassing L1/L2 cache (pointer must be 16-byte aligned).
pub def stream_store_u128!(ptr: RawPtr, val: UInt128)
  Mem.stream_store_u128(ptr, val)
end

# Non-temporal streaming copy for large framebuffers / DMA buffers without polluting L1/L2 cache.
pub def stream_copy!(dst: RawPtr, src: RawPtr, len: Size)
  Mem.stream_copy!(dst, src, len)
end
