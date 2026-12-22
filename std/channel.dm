# Demantoid Standard Library — Thread-Safe MPMC Channels & Zero-Heap SPSC Ring
# Provides `ChannelI64`, `ChannelStr` (bounded/unbounded MPMC with `impl Drop`), and `SpscRingI64` (zero-alloc ring).

module StdChannel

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
  def dm_chan_str_send(ch: RawPtr, s: Str) -> Int32 as "dm_chan_str_send"
  def dm_chan_str_try_send(ch: RawPtr, s: Str) -> Int32 as "dm_chan_str_try_send"
  def dm_chan_str_recv(ch: RawPtr, mut out_s: String) -> Int32 as "dm_chan_str_recv"
  def dm_chan_str_try_recv(ch: RawPtr, mut out_s: String) -> Int32 as "dm_chan_str_try_recv"
  def dm_chan_str_close(ch: RawPtr) as "dm_chan_str_close"
  def dm_chan_str_len(ch: RawPtr) -> Int64 as "dm_chan_str_len"
  def dm_chan_str_is_closed(ch: RawPtr) -> Bool as "dm_chan_str_is_closed"
end

# ============================================================================
# Lean 4 Verified Channel & SPSC Ring Index Kernels
# ============================================================================

pub verified total def chan_clamp_bounded_cap(cap: Int64) -> res: Int64
  ensures res >= 1

  if cap < 1
    1
  else
    cap
  end
end

pub verified total def chan_ring_next(idx: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && idx < cap
  ensures  res < cap

  if idx + 1 == cap
    0
  else
    idx + 1
  end
end

pub verified total def chan_ring_len(head: UInt64, tail: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && head < cap && tail < cap
  ensures  res < cap

  if tail >= head
    tail - head
  else
    cap - head + tail
  end
end

# ============================================================================
# ChannelI64 (Thread-Safe Bounded / Unbounded MPMC Queue with `impl Drop`)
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
    c = chan_clamp_bounded_cap(cap)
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

  pub def send!(val: Int64) -> Result[Bool, String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_send(@ptr, val)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err("channel: closed")
    end
  end

  pub def try_send!(val: Int64) -> Result[Bool, String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_try_send(@ptr, val)
    end
    if rc == 0_i32
      Ok(true)
    elsif rc == 1_i32
      Ok(false)
    else
      Err("channel: closed")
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

  pub def try_recv! -> Result[Option[Int64], String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    out_val = 0
    rc = trusted(reason: "@ptr is a valid ChannelI64 handle and out_val is stack-allocated") do
      dm_rt.dm_chan_i64_try_recv(@ptr, mut out_val)
    end
    if rc == 0_i32
      Ok(Some(out_val))
    elsif rc == 1_i32
      Ok(None)
    else
      Err("channel: closed")
    end
  end

  pub def close!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelI64 handle") do
      dm_rt.dm_chan_i64_close(@ptr)
    end
  end

  pub def len -> Int64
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
# ChannelStr (Thread-Safe Bounded / Unbounded MPMC String Queue with `impl Drop`)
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
    c = chan_clamp_bounded_cap(cap)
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

  pub def send!(s: Str) -> Result[Bool, String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and s is a valid DmStr view") do
      dm_rt.dm_chan_str_send(@ptr, s)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err("channel: closed")
    end
  end

  pub def try_send!(s: Str) -> Result[Bool, String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and s is a valid DmStr view") do
      dm_rt.dm_chan_str_try_send(@ptr, s)
    end
    if rc == 0_i32
      Ok(true)
    elsif rc == 1_i32
      Ok(false)
    else
      Err("channel: closed")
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

  pub def try_recv! -> Result[Option[String], String]
    return Err("channel: invalid handle") if Ffi.null?(@ptr)
    out_s = ""
    rc = trusted(reason: "@ptr is a valid ChannelStr handle and out_s is an owned String slot") do
      dm_rt.dm_chan_str_try_recv(@ptr, mut out_s)
    end
    if rc == 0_i32
      Ok(Some(out_s))
    elsif rc == 1_i32
      Ok(None)
    else
      Err("channel: closed")
    end
  end

  pub def close!
    return if Ffi.null?(@ptr)
    trusted(reason: "@ptr is a valid ChannelStr handle") do
      dm_rt.dm_chan_str_close(@ptr)
    end
  end

  pub def len -> Int64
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
# SpscRingI64 (Zero-Heap Fixed-Capacity Lock-Free-Style SPSC Ring Buffer)
# 256-slot power-of-two circular buffer (255 usable slots, 0 heap allocations).
# ============================================================================

pub struct SpscRingI64
  data: FixedArray[Int64, 256]
  head: UInt64
  tail: UInt64
end

impl SpscRingI64
  pub def new -> SpscRingI64
    SpscRingI64.new(data: FixedArray.filled(0), head: 0_u64, tail: 0_u64)
  end

  pub def capacity -> UInt64
    255_u64
  end

  pub def len -> UInt64
    chan_ring_len(@head, @tail, 256_u64)
  end

  pub def empty? -> Bool
    @head == @tail
  end

  pub def full? -> Bool
    chan_ring_next(@tail, 256_u64) == @head
  end

  pub def push!(val: Int64) -> Bool
    next_tail = chan_ring_next(@tail, 256_u64)
    return false if next_tail == @head
    @data[@tail] = val
    @tail = next_tail
    true
  end

  pub def pop! -> Option[Int64]
    return None if @head == @tail
    v = @data[@head]
    @head = chan_ring_next(@head, 256_u64)
    Some(v)
  end

  pub def peek -> Option[Int64]
    return None if @head == @tail
    Some(@data[@head])
  end

  pub def clear!
    @head = 0_u64
    @tail = 0_u64
  end
end
