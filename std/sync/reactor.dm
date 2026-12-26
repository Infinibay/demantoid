# Demantoid Standard Library — Multi-FD Event Reactor, Min-Heap TimerQueue & CancelToken
# Backed by POSIX multi-fd `poll(2)` (`dm_sys_poll_many`), O(log N) `BinaryHeap[TimerEntry]`
# with automatic cancelled-entry pruning (zero unbounded growth), and atomic cancellation.

module StdSyncReactor

import std.prelude
import std.error
import std.col.deque
import std.col.set
import std.sync.atomic
import std.sync.thread

extern_spec("dm_rt")
  def dm_sys_poll_many(fds: RawPtr, events: RawPtr, revents: RawPtr, count: Int32, timeout_ms: Int32) -> Int32 as "dm_sys_poll_many"
  def dm_io_yield as "dm_io_yield"
  def dm_io_sleep_ms(ms: Int64) as "dm_io_sleep_ms"
  def dm_io_wait_fd(fd: Int32, events: Int16, timeout_ms: Int64) -> Int32 as "dm_io_wait_fd"
end

# Cooperative `io_scope` fiber & reactor primitives (single-threaded, zero pthread_create).
pub def io_yield!
  trusted(reason: "dm_io_yield cooperatively yields current io_scope fiber to the reactor scheduler") do
    dm_rt.dm_io_yield
  end
end

pub def io_sleep_ms!(ms: Int64)
  trusted(reason: "dm_io_sleep_ms parks current io_scope fiber until monotonic timer deadline") do
    dm_rt.dm_io_sleep_ms(ms)
  end
end

pub def io_wait_readable!(fd: Int32, timeout_ms: Int64) -> Bool
  rc = trusted(reason: "dm_io_wait_fd multiplexes non-blocking fd readability over poll(2) reactor") do
    dm_rt.dm_io_wait_fd(fd, POLL_IN, timeout_ms)
  end
  rc > 0_i32
end

pub def io_wait_writable!(fd: Int32, timeout_ms: Int64) -> Bool
  rc = trusted(reason: "dm_io_wait_fd multiplexes non-blocking fd writability over poll(2) reactor") do
    dm_rt.dm_io_wait_fd(fd, POLL_OUT, timeout_ms)
  end
  rc > 0_i32
end

pub const POLL_IN: Int16 = 1_i16
pub const POLL_OUT: Int16 = 4_i16
pub const POLL_ERR: Int16 = 8_i16
pub const POLL_HUP: Int16 = 16_i16
pub const POLL_NVAL: Int16 = 32_i16

# ============================================================================
# Formally Verified Poll Timeout Clamping & Coalescing Kernels
# ============================================================================

pub verified total def clamp_timeout_ms(ms: Int64) -> res: Int64
  ensures res >= -1 && res <= 2147483647
  ensures (ms < -1 ==> res == -1)
  ensures (ms > 2147483647 ==> res == 2147483647)
  ensures (ms >= -1 && ms <= 2147483647 ==> res == ms)

  if ms < -1
    -1
  elsif ms > 2147483647
    2147483647
  else
    ms
  end
end

pub verified total def min_timeout_ms(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && b >= 0
  ensures  res >= 0 && res <= a && res <= b
  ensures  (res == a || res == b)

  if a <= b
    a
  else
    b
  end
end

pub verified total def effective_timeout_ms(max_ms: Int64, next_timer_ms: Int64) -> res: Int64
  requires max_ms >= -1 && max_ms <= 2147483647
  requires next_timer_ms >= -1 && next_timer_ms <= 2147483647
  ensures  res >= -1 && res <= 2147483647
  ensures  (next_timer_ms < 0 ==> res == max_ms)
  ensures  (next_timer_ms >= 0 && max_ms < 0 ==> res == next_timer_ms)
  ensures  (next_timer_ms >= 0 && max_ms >= 0 ==> (res >= 0 && res <= max_ms && res <= next_timer_ms))

  if next_timer_ms < 0
    max_ms
  elsif max_ms < 0
    next_timer_ms
  elsif max_ms <= next_timer_ms
    max_ms
  else
    next_timer_ms
  end
end

# ============================================================================
# CancelToken (Thread-Safe Cooperative Cancellation Token with `impl Drop`)
# ============================================================================

pub struct CancelToken
  flag: AtomicBool
end

impl Drop for CancelToken
  def drop!
    @flag.close!
  end
end

impl CancelToken
  pub def new -> CancelToken
    CancelToken.new(flag: AtomicBool.new(false))
  end

  pub def cancel!
    @flag.store!(true)
  end

  pub def cancelled? -> Bool
    @flag.load
  end

  pub def reset!
    @flag.store!(false)
  end

  pub def close!
    @flag.close!
  end
end

# ============================================================================
# PollEvent & Multi-FD PollSet (Real N-FD POSIX `poll(2)` Wrapper)
# ============================================================================

pub struct PollEvent
  fd: Int32
  revents: Int16
end

impl PollEvent
  pub def readable? -> Bool
    (@revents.to_i32 & POLL_IN.to_i32) != 0_i32
  end

  pub def writable? -> Bool
    (@revents.to_i32 & POLL_OUT.to_i32) != 0_i32
  end

  pub def error? -> Bool
    (@revents.to_i32 & POLL_ERR.to_i32) != 0_i32
  end

  pub def hangup? -> Bool
    (@revents.to_i32 & POLL_HUP.to_i32) != 0_i32
  end

  pub def invalid? -> Bool
    (@revents.to_i32 & POLL_NVAL.to_i32) != 0_i32
  end
end

pub struct PollSet
  fds: Array[Int32]
  events: Array[Int16]
  revents: Array[Int16]
end

impl PollSet
  pub def new -> PollSet
    PollSet.new(
      fds: Array[Int32].new,
      events: Array[Int16].new,
      revents: Array[Int16].new
    )
  end

  def find_index(fd: Int32) -> Int64
    n = @fds.size.to_int
    i = 0
    while i < n
      return i if @fds[i] == fd
      i += 1
    end
    -1
  end

  # Registers `fd` with `events` interest mask (updates interest mask if already registered).
  pub def register!(fd: Int32, events: Int16)
    idx = find_index(fd)
    if idx >= 0
      @events[idx] = events
      return
    end
    @fds.push!(fd)
    @events.push!(events)
    @revents.push!(0_i16)
  end

  # Updates the interest mask of an already-registered fd. Returns false if not registered.
  pub def modify!(fd: Int32, events: Int16) -> Bool
    idx = find_index(fd)
    return false if idx < 0
    @events[idx] = events
    true
  end

  # Removes `fd` from the PollSet in O(1) after lookup. Returns false if not registered.
  pub def deregister!(fd: Int32) -> Bool
    idx = find_index(fd)
    return false if idx < 0
    last = @fds.size.to_int - 1
    if idx != last
      @fds[idx] = @fds[last]
      @events[idx] = @events[last]
      @revents[idx] = @revents[last]
    end
    @fds.pop!
    @events.pop!
    @revents.pop!
    true
  end

  pub def count -> Int64
    @fds.size.to_int
  end

  pub def empty? -> Bool
    @fds.empty?
  end

  pub def clear!
    @fds.clear!
    @events.clear!
    @revents.clear!
  end

  # Polls all registered fds up to `timeout_ms` (-1 = block indefinitely, 0 = non-blocking).
  pub def poll!(timeout_ms: Int64) -> Result[Array[PollEvent], IoError]
    n = @fds.size.to_int
    t = clamp_timeout_ms(timeout_ms).to_i32
    if n == 0
      rc0 = trusted(reason: "dm_sys_poll_many with count=0 safely sleeps for positive timeout_ms") do
        dm_rt.dm_sys_poll_many(Ffi.null, Ffi.null, Ffi.null, 0_i32, t)
      end
      if rc0 < 0_i32
        return Err(IoError.from_errno(0_i32 - rc0))
      end
      return Ok(Array[PollEvent].new)
    end
    i = 0
    while i < n
      @revents[i] = 0_i16
      i += 1
    end
    rc = trusted(reason: "fds, events, and revents are contiguous arrays of length n >= 1") do
      dm_rt.dm_sys_poll_many(@fds.as_ptr, @events.as_ptr, @revents.as_mut_ptr, n.to_i32, t)
    end
    if rc < 0_i32
      return Err(IoError.from_errno(0_i32 - rc))
    end
    ready = Array[PollEvent].with_capacity(rc.to_u64)
    if rc > 0_i32
      i = 0
      while i < n
        re = @revents[i]
        if re != 0_i16
          ready.push!(PollEvent.new(fd: @fds[i], revents: re))
        end
        i += 1
      end
    end
    Ok(take ready)
  end
end

# ============================================================================
# TimerEntry & O(log N) Min-Heap TimerQueue with Automatic Cancelled Pruning
# ============================================================================

pub struct TimerEntry
  deadline_ns: Int64
  id: Int64
end

impl Comparable for TimerEntry
  pub def compare(other: Self) -> Int64
    if @deadline_ns < other.deadline_ns
      -1
    elsif @deadline_ns > other.deadline_ns
      1
    elsif @id < other.id
      -1
    elsif @id > other.id
      1
    else
      0
    end
  end
end

pub struct TimerQueue
  heap: BinaryHeap[TimerEntry]
  cancelled: Set[Int64]
  live_ids: Set[Int64]
  next_id: Int64
end

impl TimerQueue
  pub def new -> TimerQueue
    TimerQueue.new(
      heap: BinaryHeap[TimerEntry].new,
      cancelled: Set[Int64].new,
      live_ids: Set[Int64].new,
      next_id: 1
    )
  end

  # Prunes cancelled entries at the top of the heap and compacts if cancelled tombstones dominate.
  def prune_cancelled!
    if @live_ids.empty?
      @heap.clear!
      @cancelled.clear!
      return
    end
    while true
      if top = @heap.peek
        if @cancelled.remove!(top.id)
          @heap.pop!
        else
          break
        end
      else
        break
      end
    end
    if @cancelled.size > @live_ids.size && @heap.size > 64
      compact!
    end
  end

  def compact!
    rebuilt = BinaryHeap[TimerEntry].new
    while true
      if entry = @heap.pop!
        if !@cancelled.remove!(entry.id)
          rebuilt.push!(entry)
        end
      else
        break
      end
    end
    @heap = take rebuilt
    @cancelled.clear!
  end

  pub def schedule_at_ns!(deadline_ns: Int64) -> Int64
    tid = @next_id
    @next_id += 1
    @heap.push!(TimerEntry.new(deadline_ns: deadline_ns, id: tid))
    @live_ids.add!(tid)
    tid
  end

  pub def schedule_after_ms!(delay_ms: Int64) -> Int64
    now = Clock.monotonic_ns
    d = if delay_ms <= 0
      0
    elsif delay_ms > 1000000000000
      1000000000000 * 1000000
    else
      delay_ms * 1000000
    end
    schedule_at_ns!(now + d)
  end

  pub def cancel!(id: Int64) -> Bool
    return false if !@live_ids.remove!(id)
    @cancelled.add!(id)
    prune_cancelled!
    true
  end

  pub def active_count -> Int64
    @live_ids.size
  end

  pub def heap_size -> Int64
    @heap.size
  end

  pub def empty? -> Bool
    @live_ids.empty?
  end

  # Milliseconds until the next live timer deadline, or -1 if no timers are active.
  pub def next_deadline_ms -> Int64
    prune_cancelled!
    if top = @heap.peek
      now = Clock.monotonic_ns
      if now >= top.deadline_ns
        0
      else
        rem_ns = top.deadline_ns - now
        (rem_ns + 999999) / 1000000
      end
    else
      -1
    end
  end

  # Pops and returns all live timer IDs whose deadline <= now (pruning cancelled timers in O(log N)).
  pub def pop_expired! -> Array[Int64]
    prune_cancelled!
    now = Clock.monotonic_ns
    ready = Array[Int64].new
    while true
      if top = @heap.peek
        if @cancelled.remove!(top.id)
          @heap.pop!
        elsif top.deadline_ns <= now
          @heap.pop!
          @live_ids.remove!(top.id)
          ready.push!(top.id)
        else
          break
        end
      else
        break
      end
    end
    if @live_ids.empty?
      @heap.clear!
      @cancelled.clear!
    end
    ready
  end

  # Sleeps until the next live timer expires and returns its ID, or None if queue is empty.
  pub def wait_next! -> Option[Int64]
    prune_cancelled!
    if top = @heap.peek
      now = Clock.monotonic_ns
      if top.deadline_ns > now
        sleep_ns(top.deadline_ns - now)
      end
      prune_cancelled!
      if popped = @heap.pop!
        @live_ids.remove!(popped.id)
        if @live_ids.empty?
          @heap.clear!
          @cancelled.clear!
        end
        return Some(popped.id)
      end
    end
    None
  end
end
