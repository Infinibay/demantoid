# Demantoid Standard Library — Thread-Safe Generic & Native MPMC Channels + SPSC Ring
# Provides generic `Channel[T]` (over Mutex + Condvar + Deque[T]), native pthread-backed
# `ChannelI64` & `ChannelStr`, and zero-heap `SpscRingI64`.

module StdSyncChannel

import std.error
import std.col.deque
import std.sync.mutex
import std.sync.thread

extern_spec("dm_rt")
  def dm_chan_i64_new(cap: Int64) -> RawPtr as "dm_chan_i64_new"
  def dm_chan_i64_free(ch: RawPtr) as "dm_chan_i64_free"
  def dm_chan_i64_send(ch: RawPtr, val: Int64) -> Int32 as "dm_chan_i64_send"
  def dm_chan_i64_try_send(ch: RawPtr, val: Int64) -> Int32 as "dm_chan_i64_try_send"
  def dm_chan_i64_recv(ch: RawPtr, mut out_val: Int64) -> Int32 as "dm_chan_i64_recv"
  def dm_chan_i64_try_recv(ch: RawPtr, mut out_val: Int64) -> Int32 as "dm_chan_i64_try_recv"
  def dm_chan_i64_close(ch: RawPtr) as "dm_chan_i64_close"
  def dm_chan_i64_len(ch: RawPtr) -> Int64 as "dm_chan_i64_len"
  def dm_chan_i64_is_closed(ch: RawPtr) -> Bool as "dm_chan_i64_is_closed"

  def dm_chan_str_new(cap: Int64) -> RawPtr as "dm_chan_str_new"
  def dm_chan_str_free(ch: RawPtr) as "dm_chan_str_free"
  def dm_chan_str_send(ch: RawPtr, s: StrView) -> Int32 as "dm_chan_str_send"
  def dm_chan_str_try_send(ch: RawPtr, s: StrView) -> Int32 as "dm_chan_str_try_send"
  def dm_chan_str_recv(ch: RawPtr, mut out_s: String) -> Int32 as "dm_chan_str_recv"
  def dm_chan_str_try_recv(ch: RawPtr, mut out_s: String) -> Int32 as "dm_chan_str_try_recv"
  def dm_chan_str_close(ch: RawPtr) as "dm_chan_str_close"
  def dm_chan_str_len(ch: RawPtr) -> Int64 as "dm_chan_str_len"
  def dm_chan_str_is_closed(ch: RawPtr) -> Bool as "dm_chan_str_is_closed"
end

# ============================================================================
# Formally Verified SPSC Ring Index Kernels
# ============================================================================

pub verified total def spsc_next(idx: UInt64, cap: UInt64) -> res: UInt64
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

pub verified total def spsc_len(head: UInt64, tail: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && head < cap && tail < cap
  ensures  res < cap
  ensures  (tail >= head ==> res == tail - head)
  ensures  (tail < head ==> res == cap - head + tail)

  if tail >= head
    tail - head
  else
    cap - head + tail
  end
end

# ============================================================================
# Generic Channel[T] (Thread-Safe Bounded / Unbounded MPMC over Mutex+Condvar+Deque)
# ============================================================================
# State lives in a fixed 1-element heap Array so shallow copies captured into `task_scope`
# threads share the exact same queue, capacity, and closed flag under `@mtx`.

struct ChannelState[T]
  buf: Deque[T]
  cap: Int64
  closed: Bool
end

pub struct Channel[T]
  mtx: Mutex
  not_empty: Condvar
  not_full: Condvar
  state: Array[ChannelState[T]]
end

impl[T] Drop for Channel[T]
  def drop!
    @mtx.close!
    @not_empty.close!
    @not_full.close!
  end
end

impl[T] Channel[T]
  pub def unbounded -> Channel[T]
    st = Array[ChannelState[T]].with_capacity(1_u64)
    st.push!(ChannelState[T].new(buf: Deque[T].new, cap: 0, closed: false))
    Channel[T].new(
      mtx: Mutex.new,
      not_empty: Condvar.new,
      not_full: Condvar.new,
      state: take st
    )
  end

  pub def bounded(cap: Int64) -> Channel[T]
    c = if cap < 1 then 1 else cap end
    st = Array[ChannelState[T]].with_capacity(1_u64)
    st.push!(ChannelState[T].new(buf: Deque[T].with_capacity(c), cap: c, closed: false))
    Channel[T].new(
      mtx: Mutex.new,
      not_empty: Condvar.new,
      not_full: Condvar.new,
      state: take st
    )
  end

  # Blocking send. Returns Ok(true) on delivery, or Err(BrokenPipe) if the channel is closed.
  pub def send!(take v: T) -> Result[Bool, IoError]
    @mtx.lock!
    while !@state[0].closed && @state[0].cap > 0 && @state[0].buf.size >= @state[0].cap
      @not_full.wait!(@mtx)
    end
    if @state[0].closed
      @mtx.unlock!
      return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
    @state[0].buf.push_back!(take v)
    @not_empty.notify_one!
    @mtx.unlock!
    Ok(true)
  end

  # Non-blocking send. Returns Ok(true) if queued, Ok(false) if full, Err(BrokenPipe) if closed.
  pub def try_send!(take v: T) -> Result[Bool, IoError]
    @mtx.lock!
    if @state[0].closed
      @mtx.unlock!
      return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
    if @state[0].cap > 0 && @state[0].buf.size >= @state[0].cap
      @mtx.unlock!
      return Ok(false)
    end
    @state[0].buf.push_back!(take v)
    @not_empty.notify_one!
    @mtx.unlock!
    Ok(true)
  end

  # Blocking receive. Drains buffered items after close, then returns None once empty & closed.
  pub def recv! -> Option[T]
    @mtx.lock!
    while @state[0].buf.empty? && !@state[0].closed
      @not_empty.wait!(@mtx)
    end
    if @state[0].buf.empty?
      @mtx.unlock!
      return None
    end
    val = @state[0].buf.pop_front!
    @not_full.notify_one!
    @mtx.unlock!
    val
  end

  # Non-blocking receive. Returns Some(v) if an item is available, else None.
  pub def try_recv! -> Option[T]
    @mtx.lock!
    if @state[0].buf.empty?
      @mtx.unlock!
      return None
    end
    val = @state[0].buf.pop_front!
    @not_full.notify_one!
    @mtx.unlock!
    val
  end

  # Blocking receive with a wall-clock timeout in milliseconds.
  # Returns `Some(v)` if an item arrives before `ms` elapses, else `None` (timeout or closed & empty).
  pub def recv_timeout!(ms: Int64) -> Option[T]
    return try_recv! if ms <= 0
    deadline_ns = Clock.monotonic_ns + (ms * 1000000)
    @mtx.lock!
    while @state[0].buf.empty? && !@state[0].closed
      now_ns = Clock.monotonic_ns
      if now_ns >= deadline_ns
        @mtx.unlock!
        return None
      end
      rem_ms = ((deadline_ns - now_ns) + 999999) / 1000000
      _ = @not_empty.wait_timeout_ms!(@mtx, rem_ms)
    end
    if @state[0].buf.empty?
      @mtx.unlock!
      return None
    end
    val = @state[0].buf.pop_front!
    @not_full.notify_one!
    @mtx.unlock!
    val
  end

  pub def close!
    @mtx.lock!
    @state[0].closed = true
    @not_empty.notify_all!
    @not_full.notify_all!
    @mtx.unlock!
  end

  pub def closed? -> Bool
    @mtx.lock!
    c = @state[0].closed
    @mtx.unlock!
    c
  end

  pub def size -> Int64
    @mtx.lock!
    n = @state[0].buf.size
    @mtx.unlock!
    n
  end

  pub def empty? -> Bool
    size == 0
  end

  pub def capacity -> Int64
    @state[0].cap
  end
end

# Polls two channels `a` and `b` until either yields an item or `timeout_ms` elapses.
# Returns `None` if both channels are closed and empty, or on timeout.
pub def select_first[T](mut a: Channel[T], mut b: Channel[T], timeout_ms: Int64) -> Option[T]
  deadline_ns = if timeout_ms > 0 then Clock.monotonic_ns + (timeout_ms * 1000000) else 0 end
  while true
    va = a.try_recv!
    if va.some?
      return va
    end
    vb = b.try_recv!
    if vb.some?
      return vb
    end
    if a.closed? && b.closed?
      return None
    end
    if timeout_ms <= 0 || Clock.monotonic_ns >= deadline_ns
      return None
    end
    thread.sleep_ms(1)
  end
  None
end

# ============================================================================
# ChannelI64 (Native Pthread-Backed MPMC Int64 Channel with `impl Drop`)
# ============================================================================

pub struct ChannelI64
  ptr: RawPtr
end

impl Drop for ChannelI64
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_chan_i64_free releases owned channel queue and pthread primitives once on Drop") do
        dm_rt.dm_chan_i64_free(p)
      end
    end
  end
end

impl ChannelI64
  pub def bounded(cap: Int64) -> ChannelI64
    c = if cap < 1 then 1 else cap end
    p = trusted(reason: "dm_chan_i64_new allocates a thread-safe bounded MPMC Int64 channel") do
      dm_rt.dm_chan_i64_new(c)
    end
    ChannelI64.new(ptr: p)
  end

  pub def unbounded -> ChannelI64
    p = trusted(reason: "dm_chan_i64_new(0) allocates a thread-safe unbounded MPMC Int64 channel") do
      dm_rt.dm_chan_i64_new(0)
    end
    ChannelI64.new(ptr: p)
  end

  pub def send!(val: Int64) -> Result[Bool, IoError]
    return Err(IoError.invalid("channel: invalid handle")) if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_send(@ptr, val)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
  end

  pub def try_send!(val: Int64) -> Result[Bool, IoError]
    return Err(IoError.invalid("channel: invalid handle")) if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_try_send(@ptr, val)
    end
    if rc == 0_i32
      Ok(true)
    elsif rc == 1_i32
      Ok(false)
    else
      Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
  end

  pub def recv! -> Option[Int64]
    return None if Ffi.null?(@ptr)
    out_val = 0
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle and out_val is stack-allocated") do
      dm_rt.dm_chan_i64_recv(@ptr, mut out_val)
    end
    if rc == 0_i32
      Some(out_val)
    else
      None
    end
  end

  pub def try_recv! -> Option[Int64]
    return None if Ffi.null?(@ptr)
    out_val = 0
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle and out_val is stack-allocated") do
      dm_rt.dm_chan_i64_try_recv(@ptr, mut out_val)
    end
    if rc == 0_i32
      Some(out_val)
    else
      None
    end
  end

  pub def close!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_close(@ptr)
    end
  end

  pub def size -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_len(@ptr)
    end
  end

  pub def closed? -> Bool
    return true if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_is_closed(@ptr)
    end
  end
end

# ============================================================================
# ChannelStr (Native Pthread-Backed MPMC String Channel with `impl Drop`)
# ============================================================================

pub struct ChannelStr
  ptr: RawPtr
end

impl Drop for ChannelStr
  def drop!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      trusted(reason: "dm_chan_str_free releases owned string channel and queued DmStrings once on Drop") do
        dm_rt.dm_chan_str_free(p)
      end
    end
  end
end

impl ChannelStr
  pub def bounded(cap: Int64) -> ChannelStr
    c = if cap < 1 then 1 else cap end
    p = trusted(reason: "dm_chan_str_new allocates a thread-safe bounded MPMC String channel") do
      dm_rt.dm_chan_str_new(c)
    end
    ChannelStr.new(ptr: p)
  end

  pub def unbounded -> ChannelStr
    p = trusted(reason: "dm_chan_str_new(0) allocates a thread-safe unbounded MPMC String channel") do
      dm_rt.dm_chan_str_new(0)
    end
    ChannelStr.new(ptr: p)
  end

  pub def send!(s: StrView) -> Result[Bool, IoError]
    return Err(IoError.invalid("channel: invalid handle")) if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and s is a valid DmStr view") do
      dm_rt.dm_chan_str_send(@ptr, s)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
  end

  pub def try_send!(s: StrView) -> Result[Bool, IoError]
    return Err(IoError.invalid("channel: invalid handle")) if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and s is a valid DmStr view") do
      dm_rt.dm_chan_str_try_send(@ptr, s)
    end
    if rc == 0_i32
      Ok(true)
    elsif rc == 1_i32
      Ok(false)
    else
      Err(IoError.new_kind(IoErrorKind::BrokenPipe, "channel closed"))
    end
  end

  pub def recv! -> Option[String]
    return None if Ffi.null?(@ptr)
    out_s = ""
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and out_s is an owned String slot") do
      dm_rt.dm_chan_str_recv(@ptr, mut out_s)
    end
    if rc == 0_i32
      Some(out_s)
    else
      None
    end
  end

  pub def try_recv! -> Option[String]
    return None if Ffi.null?(@ptr)
    out_s = ""
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and out_s is an owned String slot") do
      dm_rt.dm_chan_str_try_recv(@ptr, mut out_s)
    end
    if rc == 0_i32
      Some(out_s)
    else
      None
    end
  end

  pub def close!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelStr handle") do
      dm_rt.dm_chan_str_close(@ptr)
    end
  end

  pub def size -> Int64
    return 0 if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelStr handle") do
      dm_rt.dm_chan_str_len(@ptr)
    end
  end

  pub def closed? -> Bool
    return true if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelStr handle") do
      dm_rt.dm_chan_str_is_closed(@ptr)
    end
  end
end

# ============================================================================
# SpscRingI64 (Zero-Heap Lock-Free SPSC Ring Buffer — 255 usable slots)
# Uses native LLVM inline acquire/release atomics on `@head` and `@tail` (0 C, 0 malloc).
# ============================================================================

# Cache-line aligned lock-free SPSC ring buffer (`head` and `tail` on separate 64B cache lines to prevent false sharing).
#[repr(C, align(64))]
pub struct SpscRingI64
  data: FixedArray[Int64, 256]
  head: UInt64
  _pad_head: FixedArray[UInt64, 7]
  tail: UInt64
  _pad_tail: FixedArray[UInt64, 7]
end

impl SpscRingI64
  pub def new -> SpscRingI64
    SpscRingI64.new(
      data: FixedArray.filled(0),
      head: 0_u64,
      _pad_head: FixedArray.filled(0_u64),
      tail: 0_u64,
      _pad_tail: FixedArray.filled(0_u64)
    )
  end

  pub def capacity -> UInt64
    255_u64
  end

  pub def size -> UInt64
    h = Atomic.load_u64_acquire(Mem.addr_of(@head))
    t = Atomic.load_u64_acquire(Mem.addr_of(@tail))
    spsc_len(h, t, 256_u64)
  end

  pub def empty? -> Bool
    h = Atomic.load_u64_acquire(Mem.addr_of(@head))
    t = Atomic.load_u64_acquire(Mem.addr_of(@tail))
    h == t
  end

  pub def full? -> Bool
    h = Atomic.load_u64_acquire(Mem.addr_of(@head))
    t = Atomic.load_u64_acquire(Mem.addr_of(@tail))
    spsc_next(t, 256_u64) == h
  end

  pub def push!(val: Int64) -> Bool
    t = Atomic.load_u64_relaxed(Mem.addr_of(mut @tail))
    next_tail = spsc_next(t, 256_u64)
    h = Atomic.load_u64_acquire(Mem.addr_of(mut @head))
    return false if next_tail == h
    @data[t] = val
    Atomic.store_u64_release(Mem.addr_of(mut @tail), next_tail)
    true
  end

  pub def pop! -> Option[Int64]
    h = Atomic.load_u64_relaxed(Mem.addr_of(mut @head))
    t = Atomic.load_u64_acquire(Mem.addr_of(mut @tail))
    return None if h == t
    v = @data[h]
    Atomic.store_u64_release(Mem.addr_of(mut @head), spsc_next(h, 256_u64))
    Some(v)
  end

  pub def peek -> Option[Int64]
    h = Atomic.load_u64_relaxed(Mem.addr_of(@head))
    t = Atomic.load_u64_acquire(Mem.addr_of(@tail))
    return None if h == t
    Some(@data[h])
  end

  pub def clear!
    Atomic.store_u64_release(Mem.addr_of(mut @head), 0_u64)
    Atomic.store_u64_release(Mem.addr_of(mut @tail), 0_u64)
  end
end
