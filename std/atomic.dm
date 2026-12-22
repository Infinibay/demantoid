# Demantoid Standard Library — C11 Hardware Atomics (AtomicI64, AtomicBool, Memory Fences)
# Backed by C11 `<stdatomic.h>` heap-allocated atomic cells safe to share across `task_scope` threads.

module StdAtomic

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

pub const ATOMIC_RELAXED: Int32 = 0_i32
pub const ATOMIC_ACQUIRE: Int32 = 1_i32
pub const ATOMIC_RELEASE: Int32 = 2_i32
pub const ATOMIC_ACQ_REL: Int32 = 3_i32
pub const ATOMIC_SEQ_CST: Int32 = 4_i32

# ============================================================================
# Lean 4 Verified Memory Ordering Validation
# ============================================================================

pub verified total def atomic_valid_order?(order: Int64) -> res: Bool
  ensures res == (order >= 0 && order <= 4)

  order >= 0 && order <= 4
end

pub verified total def atomic_clamp_order(order: Int64) -> res: Int64
  ensures res >= 0 && res <= 4

  if order < 0
    0
  else
    if order > 4
      4
    else
      order
    end
  end
end

pub def atomic_fence!(order: Int32)
  o = atomic_clamp_order(order.to_i64).to_i32
  trusted(reason: "dm_atomic_fence executes C11 atomic_thread_fence with validated memory order") do
    dm_rt.dm_atomic_fence(o)
  end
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
      dm_rt.dm_atomic_i64_load(@ptr, ATOMIC_SEQ_CST)
    end
  end

  pub def load_ord(order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_load(@ptr, o)
    end
  end

  pub def store!(val: Int64)
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_store(@ptr, val, ATOMIC_SEQ_CST)
    end
  end

  pub def store_ord!(val: Int64, order: Int32)
    return if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_store(@ptr, val, o)
    end
  end

  pub def swap!(val: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_swap(@ptr, val, ATOMIC_SEQ_CST)
    end
  end

  pub def swap_ord!(val: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_swap(@ptr, val, o)
    end
  end

  pub def compare_exchange!(expected: Int64, desired: Int64) -> Bool
    return false if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_cas(@ptr, expected, desired, ATOMIC_SEQ_CST)
    end
  end

  pub def compare_exchange_ord!(expected: Int64, desired: Int64, order: Int32) -> Bool
    return false if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_cas(@ptr, expected, desired, o)
    end
  end

  pub def fetch_add!(delta: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_add(@ptr, delta, ATOMIC_SEQ_CST)
    end
  end

  pub def fetch_add_ord!(delta: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_fetch_add(@ptr, delta, o)
    end
  end

  pub def fetch_sub!(delta: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_sub(@ptr, delta, ATOMIC_SEQ_CST)
    end
  end

  pub def fetch_sub_ord!(delta: Int64, order: Int32) -> Int64
    return 0 if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    trusted(reason: "@ptr is a non-null AtomicI64 handle and order is validated") do
      dm_rt.dm_atomic_i64_fetch_sub(@ptr, delta, o)
    end
  end

  pub def fetch_and!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_and(@ptr, mask, ATOMIC_SEQ_CST)
    end
  end

  pub def fetch_or!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_or(@ptr, mask, ATOMIC_SEQ_CST)
    end
  end

  pub def fetch_xor!(mask: Int64) -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a non-null AtomicI64 handle") do
      dm_rt.dm_atomic_i64_fetch_xor(@ptr, mask, ATOMIC_SEQ_CST)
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
      dm_rt.dm_atomic_i64_load(@ptr, ATOMIC_SEQ_CST)
    end
    v != 0
  end

  pub def load_ord(order: Int32) -> Bool
    return false if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    v = trusted(reason: "@ptr is a non-null AtomicBool handle and order is validated") do
      dm_rt.dm_atomic_i64_load(@ptr, o)
    end
    v != 0
  end

  pub def store!(val: Bool)
    return if Ffi.null?(@ptr)
    v = if val then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_store(@ptr, v, ATOMIC_SEQ_CST)
    end
  end

  pub def store_ord!(val: Bool, order: Int32)
    return if Ffi.null?(@ptr)
    o = atomic_clamp_order(order.to_i64).to_i32
    v = if val then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle and order is validated") do
      dm_rt.dm_atomic_i64_store(@ptr, v, o)
    end
  end

  pub def swap!(val: Bool) -> Bool
    return false if Ffi.null?(@ptr)
    v = if val then 1 else 0 end
    prev = trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_swap(@ptr, v, ATOMIC_SEQ_CST)
    end
    prev != 0
  end

  pub def compare_exchange!(expected: Bool, desired: Bool) -> Bool
    return false if Ffi.null?(@ptr)
    ev = if expected then 1 else 0 end
    dv = if desired then 1 else 0 end
    trusted(reason: "@ptr is a non-null AtomicBool handle") do
      dm_rt.dm_atomic_i64_cas(@ptr, ev, dv, ATOMIC_SEQ_CST)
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
