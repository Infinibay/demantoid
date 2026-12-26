# Demantoid Standard Library — Bare-Metal Synchronization Primitives (`no_alloc`)
# Zero-OS-dependency SpinLock, RAII SpinGuard, and OnceFlag built on native LLVM atomics.

module StdCoreSync
no_alloc

# ============================================================
# Verified Spin-Wait State Transitions (Formally Verified)
# ============================================================

pub const UNLOCKED: UInt64 = 0_u64
pub const LOCKED: UInt64 = 1_u64

pub verified total def next_spin_budget(cur: UInt64, limit: UInt64) -> res: UInt64
  requires limit >= 1 && limit <= 1024
  ensures  res >= 1 && res <= limit

  if cur == 0
    1
  elsif cur >= limit
    limit
  elsif cur * 2 > limit
    limit
  else
    cur * 2
  end
end

# ============================================================
# Bare-Metal SpinLock (`#[repr(C)]`, Embeddable in `static`)
# ============================================================

#[repr(C)]
pub struct SpinLock
  state: UInt64
end

impl SpinLock
  pub def new -> SpinLock
    SpinLock.new(state: UNLOCKED)
  end

  pub def locked? -> Bool
    p = Mem.addr_of(@state)
    Atomic.load_u64_acquire(p) != UNLOCKED
  end

  pub def try_lock? -> Bool
    p = Mem.addr_of(@state)
    Atomic.cas_u64(p, UNLOCKED, LOCKED)
  end

  pub def lock!
    p = Mem.addr_of(@state)
    mut spins: UInt64 = 1_u64
    while !Atomic.cas_u64(p, UNLOCKED, LOCKED)
      mut i: UInt64 = 0_u64
      while i < spins
        Cpu.spin_hint
        i += 1_u64
      end
      spins = next_spin_budget(spins, 64_u64)
    end
  end

  pub def unlock!
    p = Mem.addr_of(@state)
    Atomic.store_u64_release(p, UNLOCKED)
  end
end

# ============================================================
# RAII SpinGuard (`impl Drop` Releases Lock Automatically)
# ============================================================

pub struct SpinGuard
  lock_ptr: RawPtr
end

impl Drop for SpinGuard
  def drop!
    if !Ffi.null?(@lock_ptr)
      Atomic.store_u64_release(@lock_ptr, UNLOCKED)
      @lock_ptr = Ffi.null
    end
  end
end

impl SpinGuard
  pub def acquire(lock_state_ptr: RawPtr) -> SpinGuard
    mut spins: UInt64 = 1_u64
    while !Atomic.cas_u64(lock_state_ptr, UNLOCKED, LOCKED)
      mut i: UInt64 = 0_u64
      while i < spins
        Cpu.spin_hint
        i += 1_u64
      end
      spins = next_spin_budget(spins, 64_u64)
    end
    SpinGuard.new(lock_ptr: lock_state_ptr)
  end
end

# ============================================================
# Bare-Metal OnceFlag (Lock-Free One-Time Initialization)
# ============================================================

pub const ONCE_UNINIT: UInt64 = 0_u64
pub const ONCE_RUNNING: UInt64 = 1_u64
pub const ONCE_DONE: UInt64 = 2_u64

#[repr(C)]
pub struct OnceFlag
  state: UInt64
end

impl OnceFlag
  pub def new -> OnceFlag
    OnceFlag.new(state: ONCE_UNINIT)
  end

  pub def completed? -> Bool
    p = Mem.addr_of(@state)
    Atomic.load_u64_acquire(p) == ONCE_DONE
  end

  # Attempts to claim the one-time initialization slot.
  # Returns `true` to exactly one caller; all other callers spin until `finish!` is called.
  pub def try_begin? -> Bool
    p = Mem.addr_of(@state)
    if Atomic.load_u64_acquire(p) == ONCE_DONE
      return false
    end
    if Atomic.cas_u64(p, ONCE_UNINIT, ONCE_RUNNING)
      return true
    end
    while Atomic.load_u64_acquire(p) != ONCE_DONE
      Cpu.spin_hint
    end
    false
  end

  pub def finish!
    p = Mem.addr_of(@state)
    Atomic.store_u64_release(p, ONCE_DONE)
  end
end
