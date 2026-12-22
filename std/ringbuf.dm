# Demantoid Standard Library — Fixed-Capacity Stack Ring Buffers (Zero-Heap)
# 100% `no_alloc`: verified circular index math + reusable stack ring buffers.

module StdRingBuf
  no_alloc

# Verified circular index & capacity invariants (Lean 4)
pub verified total def ringbuf_next_idx(idx: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && idx < cap
  ensures  res < cap

  if idx + 1 == cap
    0
  else
    idx + 1
  end
end

pub verified total def ringbuf_tail_idx(head: UInt64, len: UInt64, cap: UInt64) -> res: UInt64
  requires cap > 0 && head < cap && len < cap
  ensures  res < cap

  dist = cap - head
  if len < dist
    head + len
  else
    len - dist
  end
end

pub verified total def ringbuf_free_space(len: UInt64, cap: UInt64) -> res: UInt64
  requires len <= cap
  ensures  res + len == cap

  cap - len
end

pub verified total def ringbuf_can_push?(len: UInt64, cap: UInt64) -> res: Bool
  requires len <= cap
  ensures  res == (len < cap)

  len < cap
end

# 256-byte stack ring buffer (0 heap allocations)
pub struct RingBuf256
  data: FixedArray[UInt8, 256]
  head: Size
  len: Size
end

impl RingBuf256
  pub def new -> RingBuf256
    RingBuf256.new(data: FixedArray.filled(0_u8), head: 0_u64, len: 0_u64)
  end

  pub def empty? -> Bool = @len == 0_u64
  pub def full? -> Bool = @len == 256_u64
  pub def size -> Size = @len
  pub def remaining -> Size = 256_u64 - @len

  pub def push!(byte: UInt8) -> Bool
    return false if @len == 256_u64
    tail = (@head + @len) & 255_u64
    @data[tail] = byte
    @len += 1_u64
    true
  end

  pub def pop_or_zero! -> UInt8
    return 0_u8 if @len == 0_u64
    val = @data[@head]
    @head = (@head + 1_u64) & 255_u64
    @len -= 1_u64
    val
  end

  pub def peek_or_zero -> UInt8
    return 0_u8 if @len == 0_u64
    @data[@head]
  end

  pub def clear!
    @head = 0_u64
    @len = 0_u64
  end
end

# 64-byte stack ring buffer (0 heap allocations)
pub struct RingBuf64
  data: FixedArray[UInt8, 64]
  head: Size
  len: Size
end

impl RingBuf64
  pub def new -> RingBuf64
    RingBuf64.new(data: FixedArray.filled(0_u8), head: 0_u64, len: 0_u64)
  end

  pub def empty? -> Bool = @len == 0_u64
  pub def full? -> Bool = @len == 64_u64
  pub def size -> Size = @len
  pub def remaining -> Size = 64_u64 - @len

  pub def push!(byte: UInt8) -> Bool
    return false if @len == 64_u64
    tail = (@head + @len) & 63_u64
    @data[tail] = byte
    @len += 1_u64
    true
  end

  pub def pop_or_zero! -> UInt8
    return 0_u8 if @len == 0_u64
    val = @data[@head]
    @head = (@head + 1_u64) & 63_u64
    @len -= 1_u64
    val
  end

  pub def peek_or_zero -> UInt8
    return 0_u8 if @len == 0_u64
    @data[@head]
  end

  pub def clear!
    @head = 0_u64
    @len = 0_u64
  end
end

# 64-slot Int64 stack ring buffer (0 heap allocations)
pub struct RingBufI64
  data: FixedArray[Int64, 64]
  head: Size
  len: Size
end

impl RingBufI64
  pub def new -> RingBufI64
    RingBufI64.new(data: FixedArray.filled(0), head: 0_u64, len: 0_u64)
  end

  pub def empty? -> Bool = @len == 0_u64
  pub def full? -> Bool = @len == 64_u64
  pub def size -> Size = @len
  pub def remaining -> Size = 64_u64 - @len

  pub def push!(val: Int64) -> Bool
    return false if @len == 64_u64
    tail = (@head + @len) & 63_u64
    @data[tail] = val
    @len += 1_u64
    true
  end

  pub def pop_or_zero! -> Int64
    return 0 if @len == 0_u64
    val = @data[@head]
    @head = (@head + 1_u64) & 63_u64
    @len -= 1_u64
    val
  end

  pub def peek_or_zero -> Int64
    return 0 if @len == 0_u64
    @data[@head]
  end

  pub def clear!
    @head = 0_u64
    @len = 0_u64
  end
end
