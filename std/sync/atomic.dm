# Demantoid Standard Library — C11 Hardware Atomics (AtomicI64, AtomicBool, Memory Fences)
# Backed by C11 `<stdatomic.h>` heap-allocated atomic cells safe to share across `task_scope` threads.

module StdSyncAtomic

extern_spec("dm_rt")
  def dm_atomic_i64_new(init: Int64) -> RawPtr as "dm_atomic_i64_new"
  def dm_atomic_i64_free(p: RawPtr) as "dm_atomic_i64_free"
  def dm_atomic_i64_load(p: RawPtr, order: Int32) -> Int64 as "dm_atomic_i64_load"
  def dm_atomic_i64_store(p: RawPtr, val: Int64, order: Int32) as "dm_atomic_i64_store"
  def dm_atomic_i64_swap(p: RawPtr, val: Int64, order: Int32) -> Int64 as "dm_atomic_i64_swap"
  def dm_atomic_i64_cas(p: RawPtr, expected: Int64, desired: Int64, order: Int32) -> Bool as "dm_atomic_i64_cas"
  def dm_atomic_i64_fetch_add(p: RawPtr, delta: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_add"
  def dm_atomic_i64_fetch_sub(p: RawPtr, delta: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_sub"
  def dm_atomic_i64_fetch_and(p: RawPtr, mask: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_and"
  def dm_atomic_i64_fetch_or(p: RawPtr, mask: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_or"
  def dm_atomic_i64_fetch_xor(p: RawPtr, mask: Int64, order: Int32) -> Int64 as "dm_atomic_i64_fetch_xor"
  def dm_atomic_fence(order: Int32) as "dm_atomic_fence"
end

pub const ORDER_RELAXED: Int32 = 0_i32
pub const ORDER_ACQUIRE: Int32 = 1_i32
pub const ORDER_RELEASE: Int32 = 2_i32
pub const ORDER_ACQ_REL: Int32 = 3_i32
pub const ORDER_SEQ_CST: Int32 = 4_i32

# ============================================================================
# Formally Verified Memory Ordering Clamping
# ============================================================================

pub verified total def clamp_order(order: Int64) -> res: Int64
  ensures res >= 0 && res <= 4
  ensures (order < 0 ==> res == 0)
  ensures (order > 4 ==> res == 4)
  ensures (order >= 0 && order <= 4 ==> res == order)

  if order < 0
    0
  elsif order > 4
    4
  else
    order
  end
end

pub def fence!(order: Int32)
  o = clamp_order(order.to_i64).to_i32
  if o == ORDER_ACQUIRE
    Atomic.fence_acquire()
  elsif o == ORDER_RELEASE
    Atomic.fence_release()
  elsif o == ORDER_SEQ_CST || o == ORDER_ACQ_REL
    Atomic.fence_seq_cst()
  else
    Mem.compiler_fence()
  end
end

pub def fence_acquire
  Atomic.fence_acquire()
end

pub def fence_release
  Atomic.fence_release()
end

pub def fence_seq_cst
  Atomic.fence_seq_cst()
end

# ============================================================================
# AtomicI64 (RAII Handle with `impl Drop`, Thread-Safe Across `task_scope`)
# ============================================================================

pub struct AtomicI64
  ptr: RawPtr
end

impl Drop for AtomicI64
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_atomic_i64_free releases owned C11 atomic cell exactly once on Drop") do
        dm_rt.dm_atomic_i64_free(p)
      end
    end
  end
end

impl AtomicI64
  pub def new(init: Int64) -> AtomicI64
    p = trusted(reason: "dm_atomic_i64_new allocates an initialized C11 _Atomic int64_t owned by AtomicI64") do
      dm_rt.dm_atomic_i64_new(init)
    end
    AtomicI64.new(ptr: p)
  end

  pub def load -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_load(@ptr, ORDER_SEQ_CST)
    end
  end

  pub def load_ord(order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_load(@ptr, o)
    end
  end

  pub def store!(val: Int64)
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_store(@ptr, val, ORDER_SEQ_CST)
    end
  end

  pub def store_ord!(val: Int64, order: Int32)
    return if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_store(@ptr, val, o)
    end
  end

  pub def swap!(val: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_swap(@ptr, val, ORDER_SEQ_CST)
    end
  end

  pub def swap_ord!(val: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_swap(@ptr, val, o)
    end
  end

  pub def compare_exchange!(expected: Int64, desired: Int64) -> Bool
    return false if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_cas(@ptr, expected, desired, ORDER_SEQ_CST)
    end
  end

  pub def compare_exchange_ord!(expected: Int64, desired: Int64, order: Int32) -> Bool
    return false if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_cas(@ptr, expected, desired, o)
    end
  end

  pub def fetch_add!(delta: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_add(@ptr, delta, ORDER_SEQ_CST)
    end
  end

  pub def fetch_add_ord!(delta: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_fetch_add(@ptr, delta, o)
    end
  end

  pub def fetch_sub!(delta: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_sub(@ptr, delta, ORDER_SEQ_CST)
    end
  end

  pub def fetch_sub_ord!(delta: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_fetch_sub(@ptr, delta, o)
    end
  end

  pub def fetch_and!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_and(@ptr, mask, ORDER_SEQ_CST)
    end
  end

  pub def fetch_or!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_or(@ptr, mask, ORDER_SEQ_CST)
    end
  end

  pub def fetch_xor!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_xor(@ptr, mask, ORDER_SEQ_CST)
    end
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of AtomicI64 handle") do
        dm_rt.dm_atomic_i64_free(p)
      end
    end
  end
end

# ============================================================================
# AtomicBool (RAII Handle with `impl Drop`, Thread-Safe Across `task_scope`)
# ============================================================================

pub struct AtomicBool
  ptr: RawPtr
end

impl Drop for AtomicBool
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_atomic_i64_free releases owned AtomicBool cell exactly once on Drop") do
        dm_rt.dm_atomic_i64_free(p)
      end
    end
  end
end

impl AtomicBool
  pub def new(init: Bool) -> AtomicBool
    v = if init then 1 else 0 end
    p = trusted(reason: "dm_atomic_i64_new allocates an initialized C11 atomic cell for AtomicBool") do
      dm_rt.dm_atomic_i64_new(v)
    end
    AtomicBool.new(ptr: p)
  end

  pub def load -> Bool
    return false if Ffi.null?(@ptr)
    v = trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_load(@ptr, ORDER_SEQ_CST)
    end
    v != 0
  end

  pub def load_ord(order: Int32) -> Bool
    return false if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    v = trusted(reason: "@ptr is a non-null AtomicBool handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_load(@ptr, o)
    end
    v != 0
  end

  pub def store!(val: Bool)
    return if Ffi.null?(@ptr)
    v = if val then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_store(@ptr, v, ORDER_SEQ_CST)
    end
  end

  pub def store_ord!(val: Bool, order: Int32)
    return if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    v = if val then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle and order is clamped to [0, 4]") do
      dm_rt.dm_atomic_i64_store(@ptr, v, o)
    end
  end

  pub def swap!(val: Bool) -> Bool
    return false if Ffi.null?(@ptr)
    v = if val then 1 else 0 end
    prev = trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_swap(@ptr, v, ORDER_SEQ_CST)
    end
    prev != 0
  end

  pub def compare_exchange!(expected: Bool, desired: Bool) -> Bool
    return false if Ffi.null?(@ptr)
    ev = if expected then 1 else 0 end
    dv = if desired then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_cas(@ptr, ev, dv, ORDER_SEQ_CST)
    end
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of AtomicBool handle") do
        dm_rt.dm_atomic_i64_free(p)
      end
    end
  end
end

# ============================================================================
# AtomicU64 (Heap-Allocated RAII Handle, LLVM Native Atomics, Thread-Safe)
# ============================================================================

pub struct AtomicU64
  ptr: RawPtr
end

impl Drop for AtomicU64
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "Ffi.free releases owned AtomicU64 cell exactly once on Drop") do
        Ffi.free(p)
      end
    end
  end
end

impl AtomicU64
  pub def new(init: UInt64) -> AtomicU64
    p = trusted(reason: "Ffi.alloc allocates an 8-byte aligned cell owned by AtomicU64") do
      Ffi.alloc(8_u64)
    end
    if !Ffi.null?(p)
      Atomic.store_u64(p, init)
    end
    AtomicU64.new(ptr: p)
  end

  pub def load -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.load_u64(@ptr)
  end

  pub def load_acquire -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.load_u64_acquire(@ptr)
  end

  pub def load_relaxed -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.load_u64_relaxed(@ptr)
  end

  pub def load_ord(order: Int32) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.load_u64_relaxed(@ptr)
    elsif o == ORDER_ACQUIRE
      Atomic.load_u64_acquire(@ptr)
    else
      Atomic.load_u64(@ptr)
    end
  end

  pub def store!(val: UInt64)
    return if Ffi.null?(@ptr)
    Atomic.store_u64(@ptr, val)
  end

  pub def store_release!(val: UInt64)
    return if Ffi.null?(@ptr)
    Atomic.store_u64_release(@ptr, val)
  end

  pub def store_relaxed!(val: UInt64)
    return if Ffi.null?(@ptr)
    Atomic.store_u64_relaxed(@ptr, val)
  end

  pub def store_ord!(val: UInt64, order: Int32)
    return if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.store_u64_relaxed(@ptr, val)
    elsif o == ORDER_RELEASE
      Atomic.store_u64_release(@ptr, val)
    else
      Atomic.store_u64(@ptr, val)
    end
  end

  pub def swap!(val: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.exchange_u64(@ptr, val)
  end

  pub def compare_exchange!(expected: UInt64, desired: UInt64) -> Bool
    return false if Ffi.null?(@ptr)
    Atomic.cas_u64(@ptr, expected, desired)
  end

  pub def fetch_add!(delta: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.fetch_add_u64(@ptr, delta)
  end

  pub def fetch_sub!(delta: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    Atomic.fetch_sub_u64(@ptr, delta)
  end

  pub def fetch_and!(mask: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    while true
      cur = Atomic.load_u64_relaxed(@ptr)
      if Atomic.cas_u64(@ptr, cur, cur & mask)
        return cur
      end
    end
    0_u64
  end

  pub def fetch_or!(mask: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    while true
      cur = Atomic.load_u64_relaxed(@ptr)
      if Atomic.cas_u64(@ptr, cur, cur | mask)
        return cur
      end
    end
    0_u64
  end

  pub def fetch_xor!(mask: UInt64) -> UInt64
    return 0_u64 if Ffi.null?(@ptr)
    while true
      cur = Atomic.load_u64_relaxed(@ptr)
      if Atomic.cas_u64(@ptr, cur, cur ^ mask)
        return cur
      end
    end
    0_u64
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of AtomicU64 handle") do
        Ffi.free(p)
      end
    end
  end
end

# ============================================================================
# AtomicI32 (Heap-Allocated RAII Handle, LLVM Native Atomics, Thread-Safe)
# ============================================================================

pub struct AtomicI32
  ptr: RawPtr
end

impl Drop for AtomicI32
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "Ffi.free releases owned AtomicI32 cell exactly once on Drop") do
        Ffi.free(p)
      end
    end
  end
end

impl AtomicI32
  pub def new(init: Int32) -> AtomicI32
    p = trusted(reason: "Ffi.alloc allocates a 4-byte aligned cell owned by AtomicI32") do
      Ffi.alloc(4_u64)
    end
    if !Ffi.null?(p)
      Atomic.store_i32(p, init)
    end
    AtomicI32.new(ptr: p)
  end

  pub def load -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.load_i32(@ptr)
  end

  pub def load_acquire -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.load_i32_acquire(@ptr)
  end

  pub def load_relaxed -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.load_i32_relaxed(@ptr)
  end

  pub def load_ord(order: Int32) -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.load_i32_relaxed(@ptr)
    elsif o == ORDER_ACQUIRE
      Atomic.load_i32_acquire(@ptr)
    else
      Atomic.load_i32(@ptr)
    end
  end

  pub def store!(val: Int32)
    return if Ffi.null?(@ptr)
    Atomic.store_i32(@ptr, val)
  end

  pub def store_release!(val: Int32)
    return if Ffi.null?(@ptr)
    Atomic.store_i32_release(@ptr, val)
  end

  pub def store_relaxed!(val: Int32)
    return if Ffi.null?(@ptr)
    Atomic.store_i32_relaxed(@ptr, val)
  end

  pub def store_ord!(val: Int32, order: Int32)
    return if Ffi.null?(@ptr)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.store_i32_relaxed(@ptr, val)
    elsif o == ORDER_RELEASE
      Atomic.store_i32_release(@ptr, val)
    else
      Atomic.store_i32(@ptr, val)
    end
  end

  pub def swap!(val: Int32) -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.exchange_i32(@ptr, val)
  end

  pub def compare_exchange!(expected: Int32, desired: Int32) -> Bool
    return false if Ffi.null?(@ptr)
    Atomic.cas_i32(@ptr, expected, desired)
  end

  pub def fetch_add!(delta: Int32) -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.fetch_add_i32(@ptr, delta)
  end

  pub def fetch_sub!(delta: Int32) -> Int32
    return 0_i32 if Ffi.null?(@ptr)
    Atomic.fetch_sub_i32(@ptr, delta)
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of AtomicI32 handle") do
        Ffi.free(p)
      end
    end
  end
end

# ============================================================================
# Zero-Alloc Inline LLVM Atomics (0 malloc, 0 C FFI)
# Ideal for stack/struct-embedded atomics, lock-free rings, and shared buffers.
# ============================================================================

pub struct InlineAtomicI64
  val: Int64
end

impl InlineAtomicI64
  pub def new(init: Int64) -> InlineAtomicI64
    InlineAtomicI64.new(val: init)
  end

  pub def as_ptr -> RawPtr
    Mem.addr_of(@val)
  end

  pub def load -> Int64
    Atomic.load_i64(Mem.addr_of(@val))
  end

  pub def load_acquire -> Int64
    Atomic.load_i64_acquire(Mem.addr_of(@val))
  end

  pub def load_relaxed -> Int64
    Atomic.load_i64_relaxed(Mem.addr_of(@val))
  end

  pub def load_ord(order: Int32) -> Int64
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.load_i64_relaxed(Mem.addr_of(@val))
    elsif o == ORDER_ACQUIRE
      Atomic.load_i64_acquire(Mem.addr_of(@val))
    else
      Atomic.load_i64(Mem.addr_of(@val))
    end
  end

  pub def store!(v: Int64)
    Atomic.store_i64(Mem.addr_of(mut @val), v)
  end

  pub def store_release!(v: Int64)
    Atomic.store_i64_release(Mem.addr_of(mut @val), v)
  end

  pub def store_relaxed!(v: Int64)
    Atomic.store_i64_relaxed(Mem.addr_of(mut @val), v)
  end

  pub def store_ord!(v: Int64, order: Int32)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.store_i64_relaxed(Mem.addr_of(mut @val), v)
    elsif o == ORDER_RELEASE
      Atomic.store_i64_release(Mem.addr_of(mut @val), v)
    else
      Atomic.store_i64(Mem.addr_of(mut @val), v)
    end
  end

  pub def swap!(v: Int64) -> Int64
    Atomic.exchange_i64(Mem.addr_of(mut @val), v)
  end

  pub def compare_exchange!(expected: Int64, desired: Int64) -> Bool
    Atomic.cas_i64(Mem.addr_of(mut @val), expected, desired)
  end

  pub def fetch_add!(delta: Int64) -> Int64
    Atomic.fetch_add_i64(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_sub!(delta: Int64) -> Int64
    Atomic.fetch_sub_i64(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_and!(mask: Int64) -> Int64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i64_relaxed(p)
      if Atomic.cas_i64(p, cur, cur & mask)
        return cur
      end
    end
    0
  end

  pub def fetch_or!(mask: Int64) -> Int64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i64_relaxed(p)
      if Atomic.cas_i64(p, cur, cur | mask)
        return cur
      end
    end
    0
  end

  pub def fetch_xor!(mask: Int64) -> Int64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i64_relaxed(p)
      if Atomic.cas_i64(p, cur, cur ^ mask)
        return cur
      end
    end
    0
  end
end

pub struct InlineAtomicU64
  val: UInt64
end

impl InlineAtomicU64
  pub def new(init: UInt64) -> InlineAtomicU64
    InlineAtomicU64.new(val: init)
  end

  pub def as_ptr -> RawPtr
    Mem.addr_of(@val)
  end

  pub def load -> UInt64
    Atomic.load_u64(Mem.addr_of(@val))
  end

  pub def load_acquire -> UInt64
    Atomic.load_u64_acquire(Mem.addr_of(@val))
  end

  pub def load_relaxed -> UInt64
    Atomic.load_u64_relaxed(Mem.addr_of(@val))
  end

  pub def load_ord(order: Int32) -> UInt64
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.load_u64_relaxed(Mem.addr_of(@val))
    elsif o == ORDER_ACQUIRE
      Atomic.load_u64_acquire(Mem.addr_of(@val))
    else
      Atomic.load_u64(Mem.addr_of(@val))
    end
  end

  pub def store!(v: UInt64)
    Atomic.store_u64(Mem.addr_of(mut @val), v)
  end

  pub def store_release!(v: UInt64)
    Atomic.store_u64_release(Mem.addr_of(mut @val), v)
  end

  pub def store_relaxed!(v: UInt64)
    Atomic.store_u64_relaxed(Mem.addr_of(mut @val), v)
  end

  pub def store_ord!(v: UInt64, order: Int32)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.store_u64_relaxed(Mem.addr_of(mut @val), v)
    elsif o == ORDER_RELEASE
      Atomic.store_u64_release(Mem.addr_of(mut @val), v)
    else
      Atomic.store_u64(Mem.addr_of(mut @val), v)
    end
  end

  pub def swap!(v: UInt64) -> UInt64
    Atomic.exchange_u64(Mem.addr_of(mut @val), v)
  end

  pub def compare_exchange!(expected: UInt64, desired: UInt64) -> Bool
    Atomic.cas_u64(Mem.addr_of(mut @val), expected, desired)
  end

  pub def fetch_add!(delta: UInt64) -> UInt64
    Atomic.fetch_add_u64(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_sub!(delta: UInt64) -> UInt64
    Atomic.fetch_sub_u64(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_and!(mask: UInt64) -> UInt64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_u64_relaxed(p)
      if Atomic.cas_u64(p, cur, cur & mask)
        return cur
      end
    end
    0_u64
  end

  pub def fetch_or!(mask: UInt64) -> UInt64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_u64_relaxed(p)
      if Atomic.cas_u64(p, cur, cur | mask)
        return cur
      end
    end
    0_u64
  end

  pub def fetch_xor!(mask: UInt64) -> UInt64
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_u64_relaxed(p)
      if Atomic.cas_u64(p, cur, cur ^ mask)
        return cur
      end
    end
    0_u64
  end
end

pub struct InlineAtomicI32
  val: Int32
end

impl InlineAtomicI32
  pub def new(init: Int32) -> InlineAtomicI32
    InlineAtomicI32.new(val: init)
  end

  pub def as_ptr -> RawPtr
    Mem.addr_of(@val)
  end

  pub def load -> Int32
    Atomic.load_i32(Mem.addr_of(@val))
  end

  pub def load_acquire -> Int32
    Atomic.load_i32_acquire(Mem.addr_of(@val))
  end

  pub def load_relaxed -> Int32
    Atomic.load_i32_relaxed(Mem.addr_of(@val))
  end

  pub def load_ord(order: Int32) -> Int32
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.load_i32_relaxed(Mem.addr_of(@val))
    elsif o == ORDER_ACQUIRE
      Atomic.load_i32_acquire(Mem.addr_of(@val))
    else
      Atomic.load_i32(Mem.addr_of(@val))
    end
  end

  pub def store!(v: Int32)
    Atomic.store_i32(Mem.addr_of(mut @val), v)
  end

  pub def store_release!(v: Int32)
    Atomic.store_i32_release(Mem.addr_of(mut @val), v)
  end

  pub def store_relaxed!(v: Int32)
    Atomic.store_i32_relaxed(Mem.addr_of(mut @val), v)
  end

  pub def store_ord!(v: Int32, order: Int32)
    o = clamp_order(order.to_i64).to_i32
    if o == ORDER_RELAXED
      Atomic.store_i32_relaxed(Mem.addr_of(mut @val), v)
    elsif o == ORDER_RELEASE
      Atomic.store_i32_release(Mem.addr_of(mut @val), v)
    else
      Atomic.store_i32(Mem.addr_of(mut @val), v)
    end
  end

  pub def swap!(v: Int32) -> Int32
    Atomic.exchange_i32(Mem.addr_of(mut @val), v)
  end

  pub def compare_exchange!(expected: Int32, desired: Int32) -> Bool
    Atomic.cas_i32(Mem.addr_of(mut @val), expected, desired)
  end

  pub def fetch_add!(delta: Int32) -> Int32
    Atomic.fetch_add_i32(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_sub!(delta: Int32) -> Int32
    Atomic.fetch_sub_i32(Mem.addr_of(mut @val), delta)
  end

  pub def fetch_and!(mask: Int32) -> Int32
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i32_relaxed(p)
      if Atomic.cas_i32(p, cur, cur & mask)
        return cur
      end
    end
    0_i32
  end

  pub def fetch_or!(mask: Int32) -> Int32
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i32_relaxed(p)
      if Atomic.cas_i32(p, cur, cur | mask)
        return cur
      end
    end
    0_i32
  end

  pub def fetch_xor!(mask: Int32) -> Int32
    p = Mem.addr_of(mut @val)
    while true
      cur = Atomic.load_i32_relaxed(p)
      if Atomic.cas_i32(p, cur, cur ^ mask)
        return cur
      end
    end
    0_i32
  end
end

pub struct InlineAtomicBool
  val: Int32
end

impl InlineAtomicBool
  pub def new(init: Bool) -> InlineAtomicBool
    InlineAtomicBool.new(val: if init then 1_i32 else 0_i32 end)
  end

  pub def as_ptr -> RawPtr
    Mem.addr_of(@val)
  end

  pub def load -> Bool
    Atomic.load_i32(Mem.addr_of(@val)) != 0_i32
  end

  pub def load_acquire -> Bool
    Atomic.load_i32_acquire(Mem.addr_of(@val)) != 0_i32
  end

  pub def load_relaxed -> Bool
    Atomic.load_i32_relaxed(Mem.addr_of(@val)) != 0_i32
  end

  pub def load_ord(order: Int32) -> Bool
    o = clamp_order(order.to_i64).to_i32
    v = if o == ORDER_RELAXED
      Atomic.load_i32_relaxed(Mem.addr_of(@val))
    elsif o == ORDER_ACQUIRE
      Atomic.load_i32_acquire(Mem.addr_of(@val))
    else
      Atomic.load_i32(Mem.addr_of(@val))
    end
    v != 0_i32
  end

  pub def store!(v: Bool)
    Atomic.store_i32(Mem.addr_of(mut @val), if v then 1_i32 else 0_i32 end)
  end

  pub def store_release!(v: Bool)
    Atomic.store_i32_release(Mem.addr_of(mut @val), if v then 1_i32 else 0_i32 end)
  end

  pub def store_relaxed!(v: Bool)
    Atomic.store_i32_relaxed(Mem.addr_of(mut @val), if v then 1_i32 else 0_i32 end)
  end

  pub def store_ord!(v: Bool, order: Int32)
    o = clamp_order(order.to_i64).to_i32
    iv = if v then 1_i32 else 0_i32 end
    if o == ORDER_RELAXED
      Atomic.store_i32_relaxed(Mem.addr_of(mut @val), iv)
    elsif o == ORDER_RELEASE
      Atomic.store_i32_release(Mem.addr_of(mut @val), iv)
    else
      Atomic.store_i32(Mem.addr_of(mut @val), iv)
    end
  end

  pub def swap!(v: Bool) -> Bool
    Atomic.exchange_i32(Mem.addr_of(mut @val), if v then 1_i32 else 0_i32 end) != 0_i32
  end

  pub def compare_exchange!(expected: Bool, desired: Bool) -> Bool
    ev = if expected then 1_i32 else 0_i32 end
    dv = if desired then 1_i32 else 0_i32 end
    Atomic.cas_i32(Mem.addr_of(mut @val), ev, dv)
  end
end

# ============================================================================
# AtomicU128 (16-Byte Aligned Inline Cell: LOCK CMPXCHG16B on x86_64 / CASP on ARM64)
# Eliminates ABA races by atomically packing `(ptr_u64, generation_u64)` in 128 bits.
# ============================================================================

#[repr(C, align(16))]
pub struct AtomicU128
  val: UInt128
end

impl AtomicU128
  pub def new(init: UInt128) -> AtomicU128
    AtomicU128.new(val: init)
  end

  pub def pack(lo: UInt64, hi: UInt64) -> UInt128
    lo.to_u128 | (hi.to_u128 << 64_u128)
  end

  pub def unpack_lo(v: UInt128) -> UInt64
    v.to_u64
  end

  pub def unpack_hi(v: UInt128) -> UInt64
    (v >> 64_u128).to_u64
  end

  pub def load -> UInt128
    Atomic.load_u128(Mem.addr_of(@val))
  end

  pub def load_acquire -> UInt128
    Atomic.load_u128_acquire(Mem.addr_of(@val))
  end

  pub def load_relaxed -> UInt128
    Atomic.load_u128_relaxed(Mem.addr_of(@val))
  end

  pub def store!(v: UInt128)
    Atomic.store_u128(Mem.addr_of(mut @val), v)
  end

  pub def store_release!(v: UInt128)
    Atomic.store_u128_release(Mem.addr_of(mut @val), v)
  end

  pub def store_relaxed!(v: UInt128)
    Atomic.store_u128_relaxed(Mem.addr_of(mut @val), v)
  end

  pub def swap!(v: UInt128) -> UInt128
    Atomic.exchange_u128(Mem.addr_of(mut @val), v)
  end

  pub def compare_exchange!(expected: UInt128, desired: UInt128) -> Bool
    Atomic.cas_u128(Mem.addr_of(mut @val), expected, desired)
  end
end
