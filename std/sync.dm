# Demantoid Standard Library — Thread Synchronization Primitives (RAII `impl Drop`)
# Provides Mutex, MutexI64, RwLock, Condvar, Barrier, OnceFlag, and Semaphore.

module StdSync

import std.atomic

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
# Lean 4 Verified Synchronization Bounds
# ============================================================================

pub verified total def sync_clamp_parties(n: Int64) -> res: Int64
  ensures res >= 1

  if n < 1
    1
  else
    n
  end
end

pub verified total def sync_clamp_permits(n: Int64) -> res: Int64
  ensures res >= 0

  if n < 0
    0
  else
    n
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
    v = @cell.load_ord(ATOMIC_RELAXED)
    @mtx.unlock!
    v
  end

  pub def set!(val: Int64)
    @mtx.lock!
    @cell.store_ord!(val, ATOMIC_RELAXED)
    @mtx.unlock!
  end

  pub def add!(delta: Int64) -> Int64
    @mtx.lock!
    v = @cell.load_ord(ATOMIC_RELAXED) + delta
    @cell.store_ord!(v, ATOMIC_RELAXED)
    @mtx.unlock!
    v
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
    p = sync_clamp_parties(parties)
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
      @generation.store!(gen + 1)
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
    p = sync_clamp_permits(initial)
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
    @permits.fetch_add!(1)
    @cv.notify_one!
    @mtx.unlock!
  end

  pub def release_many!(n: Int64)
    return if n <= 0
    @mtx.lock!
    @permits.fetch_add!(n)
    @cv.notify_all!
    @mtx.unlock!
  end
end
