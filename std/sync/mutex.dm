# Demantoid Standard Library — Thread Synchronization Primitives & Guarded Values
# Provides Mutex, MutexI64, RwLock, Condvar, Barrier, OnceFlag, Semaphore, Locked[T], and OnceCell[T].

module StdSyncMutex

import std.prelude
import std.sync.atomic

extern_spec("dm_rt")
  def dm_sync_mutex_new -> RawPtr as "dm_sync_mutex_new"
  def dm_sync_mutex_free(p: RawPtr) as "dm_sync_mutex_free"
  def dm_sync_mutex_lock(p: RawPtr) as "dm_sync_mutex_lock"
  def dm_sync_mutex_try_lock(p: RawPtr) -> Bool as "dm_sync_mutex_try_lock"
  def dm_sync_mutex_unlock(p: RawPtr) as "dm_sync_mutex_unlock"

  def dm_sync_rwlock_new -> RawPtr as "dm_sync_rwlock_new"
  def dm_sync_rwlock_free(p: RawPtr) as "dm_sync_rwlock_free"
  def dm_sync_rwlock_read_lock(p: RawPtr) as "dm_sync_rwlock_read_lock"
  def dm_sync_rwlock_try_read_lock(p: RawPtr) -> Bool as "dm_sync_rwlock_try_read_lock"
  def dm_sync_rwlock_write_lock(p: RawPtr) as "dm_sync_rwlock_write_lock"
  def dm_sync_rwlock_try_write_lock(p: RawPtr) -> Bool as "dm_sync_rwlock_try_write_lock"
  def dm_sync_rwlock_unlock(p: RawPtr) as "dm_sync_rwlock_unlock"

  def dm_sync_cond_new -> RawPtr as "dm_sync_cond_new"
  def dm_sync_cond_free(p: RawPtr) as "dm_sync_cond_free"
  def dm_sync_cond_wait(cv: RawPtr, mu: RawPtr) as "dm_sync_cond_wait"
  def dm_sync_cond_wait_timeout_ms(cv: RawPtr, mu: RawPtr, timeout_ms: Int64) -> Bool as "dm_sync_cond_wait_timeout_ms"
  def dm_sync_cond_notify_one(cv: RawPtr) as "dm_sync_cond_notify_one"
  def dm_sync_cond_notify_all(cv: RawPtr) as "dm_sync_cond_notify_all"
end

# ============================================================================
# Formally Verified Synchronization Arithmetic Kernels
# ============================================================================

# Overflow-safe barrier generation advance: strictly changes generation and wraps cleanly at 2^32-1
pub verified total def barrier_next_gen(gen: Int64) -> res: Int64
  requires gen >= 0 && gen <= 4294967295
  ensures  res >= 0 && res <= 4294967295 && res != gen
  ensures  (gen < 4294967295 ==> res == gen + 1)
  ensures  (gen == 4294967295 ==> res == 0)

  if gen == 4294967295
    0
  else
    gen + 1
  end
end

# Overflow-safe saturating semaphore permit release
pub verified total def semaphore_add_permits(cur: Int64, delta: Int64) -> res: Int64
  requires cur >= 0 && delta >= 0
  ensures  res >= cur && res >= delta
  ensures  (cur <= Int64::MAX - delta ==> res == cur + delta)
  ensures  (cur > Int64::MAX - delta ==> res == Int64::MAX)

  if cur > Int64::MAX - delta
    Int64::MAX
  else
    cur + delta
  end
end

# ============================================================================
# Mutex (POSIX pthread_mutex_t with RAII `impl Drop`)
# ============================================================================

pub struct Mutex
  ptr: RawPtr
end

impl Drop for Mutex
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_sync_mutex_free destroys and frees owned pthread_mutex_t once on Drop") do
        dm_rt.dm_sync_mutex_free(p)
      end
    end
  end
end

impl Mutex
  pub def new -> Mutex
    p = trusted(reason: "dm_sync_mutex_new allocates and initializes a pthread_mutex_t") do
      dm_rt.dm_sync_mutex_new
    end
    Mutex.new(ptr: p)
  end

  pub def lock!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized Mutex handle") do
      dm_rt.dm_sync_mutex_lock(@ptr)
    end
  end

  pub def try_lock! -> Bool
    return false if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized Mutex handle") do
      dm_rt.dm_sync_mutex_try_lock(@ptr)
    end
  end

  pub def unlock!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized Mutex handle") do
      dm_rt.dm_sync_mutex_unlock(@ptr)
    end
  end

  pub def raw_handle -> RawPtr
    @ptr
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of Mutex handle") do
        dm_rt.dm_sync_mutex_free(p)
      end
    end
  end
end

# ============================================================================
# MutexI64 (Thread-Safe Mutex-Protected Int64 Cell)
# ============================================================================

pub struct MutexI64
  mtx: Mutex
  cell: AtomicI64
end

impl Drop for MutexI64
  def drop!
    @mtx.close!
    @cell.close!
  end
end

impl MutexI64
  pub def new(init: Int64) -> MutexI64
    MutexI64.new(mtx: Mutex.new, cell: AtomicI64.new(init))
  end

  pub def get -> Int64
    @mtx.lock!
    v = @cell.load_ord(ORDER_RELAXED)
    @mtx.unlock!
    v
  end

  pub def set!(val: Int64)
    @mtx.lock!
    @cell.store_ord!(val, ORDER_RELAXED)
    @mtx.unlock!
  end

  pub def add!(delta: Int64) -> Int64
    @mtx.lock!
    v = @cell.load_ord(ORDER_RELAXED) + delta
    @cell.store_ord!(v, ORDER_RELAXED)
    @mtx.unlock!
    v
  end

  pub def swap!(val: Int64) -> Int64
    @mtx.lock!
    old = @cell.load_ord(ORDER_RELAXED)
    @cell.store_ord!(val, ORDER_RELAXED)
    @mtx.unlock!
    old
  end
end

# ============================================================================
# RwLock (POSIX pthread_rwlock_t with RAII `impl Drop`)
# ============================================================================

pub struct RwLock
  ptr: RawPtr
end

impl Drop for RwLock
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_sync_rwlock_free destroys and frees owned pthread_rwlock_t once on Drop") do
        dm_rt.dm_sync_rwlock_free(p)
      end
    end
  end
end

impl RwLock
  pub def new -> RwLock
    p = trusted(reason: "dm_sync_rwlock_new allocates and initializes a pthread_rwlock_t") do
      dm_rt.dm_sync_rwlock_new
    end
    RwLock.new(ptr: p)
  end

  pub def read_lock!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized RwLock handle") do
      dm_rt.dm_sync_rwlock_read_lock(@ptr)
    end
  end

  pub def try_read_lock! -> Bool
    return false if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized RwLock handle") do
      dm_rt.dm_sync_rwlock_try_read_lock(@ptr)
    end
  end

  pub def write_lock!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized RwLock handle") do
      dm_rt.dm_sync_rwlock_write_lock(@ptr)
    end
  end

  pub def try_write_lock! -> Bool
    return false if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized RwLock handle") do
      dm_rt.dm_sync_rwlock_try_write_lock(@ptr)
    end
  end

  pub def unlock!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized RwLock handle") do
      dm_rt.dm_sync_rwlock_unlock(@ptr)
    end
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of RwLock handle") do
        dm_rt.dm_sync_rwlock_free(p)
      end
    end
  end
end

# ============================================================================
# Condvar (POSIX pthread_cond_t with RAII `impl Drop`)
# ============================================================================

pub struct Condvar
  ptr: RawPtr
end

impl Drop for Condvar
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_sync_cond_free destroys and frees owned pthread_cond_t once on Drop") do
        dm_rt.dm_sync_cond_free(p)
      end
    end
  end
end

impl Condvar
  pub def new -> Condvar
    p = trusted(reason: "dm_sync_cond_new allocates and initializes a pthread_cond_t") do
      dm_rt.dm_sync_cond_new
    end
    Condvar.new(ptr: p)
  end

  pub def wait!(mtx: Mutex)
    return if Ffi.null?(@ptr) || Ffi.null?(mtx.raw_handle)
    trusted(reason: "both Condvar and Mutex handles are non-null and initialized") do
      dm_rt.dm_sync_cond_wait(@ptr, mtx.raw_handle)
    end
  end

  pub def wait_timeout_ms!(mtx: Mutex, timeout_ms: Int64) -> Bool
    return false if Ffi.null?(@ptr) || Ffi.null?(mtx.raw_handle)
    t = if timeout_ms < 0 then 0 else timeout_ms end
    trusted(reason: "both Condvar and Mutex handles are non-null and timeout_ms >= 0") do
      dm_rt.dm_sync_cond_wait_timeout_ms(@ptr, mtx.raw_handle, t)
    end
  end

  pub def notify_one!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized Condvar handle") do
      dm_rt.dm_sync_cond_notify_one(@ptr)
    end
  end

  pub def notify_all!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid initialized Condvar handle") do
      dm_rt.dm_sync_cond_notify_all(@ptr)
    end
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "idempotent manual release of Condvar handle") do
        dm_rt.dm_sync_cond_free(p)
      end
    end
  end
end

# ============================================================================
# Barrier (Reusable Multi-Thread Rendezvous Barrier)
# ============================================================================

pub struct Barrier
  parties: Int64
  mtx: Mutex
  cv: Condvar
  arrived: AtomicI64
  generation: AtomicI64
end

impl Drop for Barrier
  def drop!
    @mtx.close!
    @cv.close!
    @arrived.close!
    @generation.close!
  end
end

impl Barrier
  pub def new(parties: Int64) -> Barrier
    p = if parties < 1 then 1 else parties end
    Barrier.new(
      parties: p,
      mtx: Mutex.new,
      cv: Condvar.new,
      arrived: AtomicI64.new(0),
      generation: AtomicI64.new(0)
    )
  end

  # Blocks until all `parties` threads reach the barrier. Returns true for the single leader thread.
  pub def wait! -> Bool
    @mtx.lock!
    gen = @generation.load
    count = @arrived.fetch_add!(1) + 1
    if count >= @parties
      @arrived.store!(0)
      next_gen = if gen < 0 || gen > 4294967295 then 0 else barrier_next_gen(gen) end
      @generation.store!(next_gen)
      @cv.notify_all!
      @mtx.unlock!
      return true
    end
    while @generation.load == gen
      @cv.wait!(@mtx)
    end
    @mtx.unlock!
    false
  end
end

# ============================================================================
# OnceFlag (Lock-Free Single-Execution Initialization Gate)
# ============================================================================

pub struct OnceFlag
  done: AtomicBool
end

impl Drop for OnceFlag
  def drop!
    @done.close!
  end
end

impl OnceFlag
  pub def new -> OnceFlag
    OnceFlag.new(done: AtomicBool.new(false))
  end

  pub def completed? -> Bool
    @done.load
  end

  # Atomically claims one-time execution. Returns true for exactly one caller.
  pub def try_claim! -> Bool
    @done.compare_exchange!(false, true)
  end

  pub def reset!
    @done.store!(false)
  end
end

# ============================================================================
# Semaphore (Counting Semaphore with RAII `impl Drop`)
# ============================================================================

pub struct Semaphore
  mtx: Mutex
  cv: Condvar
  permits: AtomicI64
end

impl Drop for Semaphore
  def drop!
    @mtx.close!
    @cv.close!
    @permits.close!
  end
end

impl Semaphore
  pub def new(initial: Int64) -> Semaphore
    p = if initial < 0 then 0 else initial end
    Semaphore.new(
      mtx: Mutex.new,
      cv: Condvar.new,
      permits: AtomicI64.new(p)
    )
  end

  pub def available -> Int64
    @permits.load
  end

  pub def acquire!
    @mtx.lock!
    while @permits.load <= 0
      @cv.wait!(@mtx)
    end
    @permits.fetch_sub!(1)
    @mtx.unlock!
  end

  pub def try_acquire! -> Bool
    @mtx.lock!
    ok = false
    if @permits.load > 0
      @permits.fetch_sub!(1)
      ok = true
    end
    @mtx.unlock!
    ok
  end

  pub def release!
    @mtx.lock!
    cur = @permits.load_ord(ORDER_RELAXED)
    nxt = if cur < 0 then 1 else semaphore_add_permits(cur, 1) end
    @permits.store_ord!(nxt, ORDER_RELEASE)
    @cv.notify_one!
    @mtx.unlock!
  end

  pub def release_many!(n: Int64)
    return if n <= 0
    @mtx.lock!
    cur = @permits.load_ord(ORDER_RELAXED)
    nxt = if cur < 0 then n else semaphore_add_permits(cur, n) end
    @permits.store_ord!(nxt, ORDER_RELEASE)
    @cv.notify_all!
    @mtx.unlock!
  end
end

# ============================================================================
# Locked[T: Clone] (Generic Mutex-Protected Heap Value Safe Across `task_scope`)
# ============================================================================
# Backed by a fixed 1-element heap slot so copies captured into `task_scope` threads
# synchronize through the exact same Mutex and underlying storage.

pub struct Locked[T: Clone]
  mtx: Mutex
  slot: Array[T]
end

impl[T: Clone] Drop for Locked[T]
  def drop!
    @mtx.close!
  end
end

impl[T: Clone] Locked[T]
  pub def new(take val: T) -> Locked[T]
    buf = Array[T].with_capacity(1_u64)
    buf.push!(take val)
    Locked[T].new(mtx: Mutex.new, slot: take buf)
  end

  pub def get_copy -> T
    @mtx.lock!
    v = @slot[0].clone
    @mtx.unlock!
    v
  end

  pub def set!(take val: T)
    @mtx.lock!
    _old = @slot[0]
    @slot[0] = take val
    @mtx.unlock!
  end

  pub def swap!(take val: T) -> T
    @mtx.lock!
    old = @slot[0]
    @slot[0] = take val
    @mtx.unlock!
    old
  end
end

# ============================================================================
# OnceCell[T: Clone] (Thread-Safe One-Time Initialization Cell)
# ============================================================================

pub struct OnceCell[T: Clone]
  mtx: Mutex
  ready: AtomicBool
  slot: Array[Option[T]]
end

impl[T: Clone] Drop for OnceCell[T]
  def drop!
    @mtx.close!
    @ready.close!
  end
end

impl[T: Clone] OnceCell[T]
  pub def new -> OnceCell[T]
    buf = Array[Option[T]].with_capacity(1_u64)
    buf.push!(None)
    OnceCell[T].new(mtx: Mutex.new, ready: AtomicBool.new(false), slot: take buf)
  end

  pub def is_init? -> Bool
    @ready.load
  end

  # Sets the value if not yet initialized. Returns true for the winning initializer, false otherwise.
  pub def set!(take val: T) -> Bool
    return false if @ready.load
    @mtx.lock!
    if @ready.load
      @mtx.unlock!
      return false
    end
    @slot[0] = Some(take val)
    @ready.store!(true)
    @mtx.unlock!
    true
  end

  # Returns a cloned copy of the initialized value, or None if uninitialized.
  pub def get -> Option[T]
    return None if !@ready.load
    @mtx.lock!
    res: Option[T] = if v = @slot[0]
      Some(v.clone)
    else
      None
    end
    @mtx.unlock!
    res
  end

  # Initializes the cell with `val` if empty, then returns a cloned copy of the stored value.
  pub def get_or_init!(take val: T) -> T
    @mtx.lock!
    if !@ready.load
      res_init = val.clone
      @slot[0] = Some(take val)
      @ready.store!(true)
      @mtx.unlock!
      return res_init
    end
    res = if v = @slot[0]
      v.clone
    else
      val.clone
    end
    @mtx.unlock!
    res
  end

  # Removes and returns the stored value, resetting the cell to uninitialized.
  pub def take_value! -> Option[T]
    @mtx.lock!
    if !@ready.load
      @mtx.unlock!
      return None
    end
    val = @slot[0]
    @slot[0] = None
    @ready.store!(false)
    @mtx.unlock!
    val
  end
end
