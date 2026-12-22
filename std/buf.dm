# Demantoid Standard Library — Mutable Binary Buffers & Checked Byte Cursors
# Tier A/C: `ByteBuf` (growable binary encoder/decoder, BE/LE/Varint) & `ByteCursor`
# (`Option`/`Result`-returning reader/seeker/peeker) with Lean-4 verified bounds kernels.

module StdBuf

# ---------------------------------------------------------------------------
# 1. Lean-4 Verified Bounds & Varint Length Kernels (Tier A)
# ---------------------------------------------------------------------------

pub verified total def buf_can_read?(pos: Int64, len: Int64, need: Int64) -> res: Bool
  requires pos >= 0 && len >= 0 && need >= 0 && pos <= len
  ensures  res == (pos + need <= len)

  pos + need <= len
end

pub verified total def buf_remaining(pos: Int64, len: Int64) -> res: Int64
  requires pos >= 0 && len >= 0 && pos <= len
  ensures  res >= 0 && pos + res == len

  len - pos
end

pub verified total def buf_clamp_read(pos: Int64, len: Int64, want: Int64) -> res: Int64
  requires pos >= 0 && len >= 0 && pos <= len && want >= 0
  ensures  res >= 0 && res <= want && pos + res <= len

  rem = len - pos
  if want <= rem
    want
  else
    rem
  end
end

# origin: 0 = Start, 1 = Current, 2 = End. Returns new offset in [0, len], or -1 if out of bounds.
pub verified total def buf_seek_target(origin: Int64, pos: Int64, len: Int64, offset: Int64) -> res: Int64
  requires pos >= 0 && len >= 0 && pos <= len && origin >= 0 && origin <= 2
  ensures  res == -1 || (res >= 0 && res <= len)

  if origin == 0
    if offset >= 0 && offset <= len
      offset
    else
      -1
    end
  else
    if origin == 1
      if offset >= 0
        if offset <= len - pos then pos + offset else -1 end
      else
        if pos + offset >= 0 then pos + offset else -1 end
      end
    else
      if offset <= 0
        if len + offset >= 0 then len + offset else -1 end
      else
        -1
      end
    end
  end
end

# Exact unsigned LEB128 encoded byte length (always in 1..=10 for UInt64).
pub verified total def buf_varint_len_u64(v: UInt64) -> res: UInt64
  ensures res >= 1 && res <= 10

  if v < 128
    1
  else
    if v < 16384
      2
    else
      if v < 2097152
        3
      else
        if v < 268435456
          4
        else
          if v < 34359738368
            5
          else
            if v < 4398046511104
              6
            else
              if v < 562949953421312
                7
              else
                if v < 72057594037927936
                  8
                else
                  if v < 9223372036854775808
                    9
                  else
                    10
                  end
                end
              end
            end
          end
        end
      end
    end
  end
end

pub verified total def buf_varint_shift_valid?(shift: UInt64) -> res: Bool
  ensures res == (shift <= 63)

  shift <= 63
end

# ---------------------------------------------------------------------------
# 2. Error & Seek Types
# ---------------------------------------------------------------------------

pub enum BufError = UnexpectedEof | InvalidSeek | VarintOverflow | InvalidLength

pub enum BufSeekFrom = Start(Int64) | Current(Int64) | End(Int64)

pub def buf_error_message(err: BufError) -> Str
  match err
    when BufError::UnexpectedEof then "unexpected end of buffer"
    when BufError::InvalidSeek then "seek position out of bounds"
    when BufError::VarintOverflow then "varint exceeds 64-bit range"
    when BufError::InvalidLength then "negative or invalid length"
  end
end

# ZigZag encoding/decoding for signed 64-bit varints
pub def buf_zigzag_encode_i64(n: Int64) -> UInt64
  u = n.to_u64
  if n >= 0
    u << 1_u64
  else
    (u << 1_u64) ^ 0xFFFFFFFFFFFFFFFF_u64
  end
end

pub def buf_zigzag_decode_i64(u: UInt64) -> Int64
  half = u >> 1_u64
  if (u & 1_u64) == 0_u64
    half.to_i64
  else
    (half ^ 0xFFFFFFFFFFFFFFFF_u64).to_i64
  end
end

# ---------------------------------------------------------------------------
# 3. Mutable Binary Buffer (`ByteBuf`)
# ---------------------------------------------------------------------------

pub struct ByteBuf
  data: Array[UInt8]
  cap: Int64
end

impl ByteBuf
  pub def new -> ByteBuf
    ByteBuf.new(data: Array[UInt8].new, cap: 0)
  end

  pub def with_capacity(cap: Int64) -> ByteBuf
    c = if cap < 0 then 0 else cap end
    ByteBuf.new(data: Array[UInt8].with_capacity(c.to_size), cap: c)
  end

  pub def from_bytes(b: Bytes) -> ByteBuf
    n = b.size.to_i64
    arr = Array[UInt8].with_capacity(b.size)
    i = 0
    while i < n
      arr.push!(b.byte_at(i.to_size))
      i += 1
    end
    ByteBuf.new(data: arr, cap: n)
  end

  pub def from_str(s: Str) -> ByteBuf
    ByteBuf.from_bytes(s.bytes)
  end

  pub def from_array(arr: Array[UInt8]) -> ByteBuf
    n = arr.size.to_i64
    out = Array[UInt8].with_capacity(arr.size)
    i = 0
    while i < n
      out.push!(arr[i])
      i += 1
    end
    ByteBuf.new(data: out, cap: n)
  end

  pub def len -> Int64 = @data.size.to_i64
  pub def size -> Size = @data.size
  pub def capacity -> Int64 = if @cap > @data.size.to_i64 then @cap else @data.size.to_i64 end
  pub def empty? -> Bool = @data.empty?

  pub def clear!
    @data.clear!
  end

  pub def reserve!(additional: Int64)
    return if additional <= 0
    needed = @data.size.to_i64 + additional
    cur_cap = capacity
    return if needed <= cur_cap
    new_cap = if cur_cap * 2 > needed then cur_cap * 2 else needed end
    grown = Array[UInt8].with_capacity(new_cap.to_size)
    n = @data.size.to_i64
    i = 0
    while i < n
      grown.push!(@data[i])
      i += 1
    end
    @data = grown
    @cap = new_cap
  end

  pub def truncate!(new_len: Int64)
    cur = @data.size.to_i64
    return if new_len >= cur
    target = if new_len < 0 then 0 else new_len end
    shrunk = Array[UInt8].with_capacity(target.to_size)
    i = 0
    while i < target
      shrunk.push!(@data[i])
      i += 1
    end
    @data = shrunk
  end

  pub def get(idx: Int64) -> Option[UInt8]
    if idx < 0 || idx >= @data.size.to_i64
      None
    else
      Some(@data[idx])
    end
  end

  pub def byte_at(idx: Int64) -> UInt8
    @data[idx]
  end

  pub def set!(idx: Int64, val: UInt8) -> Bool
    return false if idx < 0 || idx >= @data.size.to_i64
    @data[idx] = val
    true
  end

  # --- Push / Write Methods ---

  pub def push_u8!(v: UInt8)
    @data.push!(v)
  end

  pub def push_be_u16!(v: UInt16)
    u = v.to_u64
    @data.push!(((u >> 8_u64) & 0xFF_u64).to_u8)
    @data.push!((u & 0xFF_u64).to_u8)
  end

  pub def push_le_u16!(v: UInt16)
    u = v.to_u64
    @data.push!((u & 0xFF_u64).to_u8)
    @data.push!(((u >> 8_u64) & 0xFF_u64).to_u8)
  end

  pub def push_be_u32!(v: UInt32)
    u = v.to_u64
    @data.push!(((u >> 24_u64) & 0xFF_u64).to_u8)
    @data.push!(((u >> 16_u64) & 0xFF_u64).to_u8)
    @data.push!(((u >> 8_u64) & 0xFF_u64).to_u8)
    @data.push!((u & 0xFF_u64).to_u8)
  end

  pub def push_le_u32!(v: UInt32)
    u = v.to_u64
    @data.push!((u & 0xFF_u64).to_u8)
    @data.push!(((u >> 8_u64) & 0xFF_u64).to_u8)
    @data.push!(((u >> 16_u64) & 0xFF_u64).to_u8)
    @data.push!(((u >> 24_u64) & 0xFF_u64).to_u8)
  end

  pub def push_be_u64!(v: UInt64)
    @data.push!(((v >> 56_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 48_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 40_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 32_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 24_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 16_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 8_u64) & 0xFF_u64).to_u8)
    @data.push!((v & 0xFF_u64).to_u8)
  end

  pub def push_le_u64!(v: UInt64)
    @data.push!((v & 0xFF_u64).to_u8)
    @data.push!(((v >> 8_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 16_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 24_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 32_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 40_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 48_u64) & 0xFF_u64).to_u8)
    @data.push!(((v >> 56_u64) & 0xFF_u64).to_u8)
  end

  pub def push_be_i64!(v: Int64)
    push_be_u64!(v.to_u64)
  end

  pub def push_le_i64!(v: Int64)
    push_le_u64!(v.to_u64)
  end

  pub def push_varint_u64!(v: UInt64)
    cur = v
    while cur >= 128_u64
      @data.push!(((cur & 0x7F_u64) | 0x80_u64).to_u8)
      cur = cur >> 7_u64
    end
    @data.push!((cur & 0x7F_u64).to_u8)
  end

  pub def push_varint_i64!(v: Int64)
    push_varint_u64!(buf_zigzag_encode_i64(v))
  end

  pub def push_bytes!(b: Bytes)
    n = b.size.to_i64
    i = 0
    while i < n
      @data.push!(b.byte_at(i.to_size))
      i += 1
    end
  end

  pub def push_str!(s: Str)
    push_bytes!(s.bytes)
  end

  pub def push_array!(arr: Array[UInt8])
    n = arr.size.to_i64
    i = 0
    while i < n
      @data.push!(arr[i])
      i += 1
    end
  end

  pub def push_buf!(other: ByteBuf)
    n = other.len
    i = 0
    while i < n
      @data.push!(other.byte_at(i))
      i += 1
    end
  end

  # --- Random-Access Checked Readers ---

  pub def read_be_u16(off: Int64) -> Option[UInt16]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 2)
    b0 = @data[off].to_u64
    b1 = @data[off + 1].to_u64
    Some(((b0 << 8_u64) | b1).to_u16)
  end

  pub def read_le_u16(off: Int64) -> Option[UInt16]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 2)
    b0 = @data[off].to_u64
    b1 = @data[off + 1].to_u64
    Some(((b1 << 8_u64) | b0).to_u16)
  end

  pub def read_be_u32(off: Int64) -> Option[UInt32]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 4)
    b0 = @data[off].to_u64
    b1 = @data[off + 1].to_u64
    b2 = @data[off + 2].to_u64
    b3 = @data[off + 3].to_u64
    Some(((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32)
  end

  pub def read_le_u32(off: Int64) -> Option[UInt32]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 4)
    b0 = @data[off].to_u64
    b1 = @data[off + 1].to_u64
    b2 = @data[off + 2].to_u64
    b3 = @data[off + 3].to_u64
    Some(((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32)
  end

  pub def read_be_u64(off: Int64) -> Option[UInt64]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 8)
    hi = (read_be_u32(off) or return None).to_u64
    lo = (read_be_u32(off + 4) or return None).to_u64
    Some((hi << 32_u64) | lo)
  end

  pub def read_le_u64(off: Int64) -> Option[UInt64]
    n = @data.size.to_i64
    return None if off < 0 || !buf_can_read?(off, n, 8)
    lo = (read_le_u32(off) or return None).to_u64
    hi = (read_le_u32(off + 4) or return None).to_u64
    Some((hi << 32_u64) | lo)
  end

  pub def read_be_i64(off: Int64) -> Option[Int64]
    v = read_be_u64(off) or return None
    Some(v.to_i64)
  end

  pub def read_le_i64(off: Int64) -> Option[Int64]
    v = read_le_u64(off) or return None
    Some(v.to_i64)
  end

  # --- Conversions & Cursor ---

  pub def to_string -> String
    n = @data.size.to_i64
    return "" if n == 0
    sb = StringBuf.with_capacity(@data.size)
    i = 0
    while i < n
      sb.push_byte!(@data[i])
      i += 1
    end
    sb.freeze
  end

  pub def to_array -> Array[UInt8]
    n = @data.size.to_i64
    out = Array[UInt8].with_capacity(@data.size)
    i = 0
    while i < n
      out.push!(@data[i])
      i += 1
    end
    out
  end

  pub def eq?(other: ByteBuf) -> Bool
    n = @data.size.to_i64
    return false if n != other.len
    i = 0
    while i < n
      return false if @data[i] != other.byte_at(i)
      i += 1
    end
    true
  end

  pub def cursor -> ByteCursor
    ByteCursor.from_array(@data)
  end
end

# ---------------------------------------------------------------------------
# 4. Checked Binary Cursor (`ByteCursor`)
# ---------------------------------------------------------------------------

pub struct ByteCursor
  data: Array[UInt8]
  pos: Int64
end

impl ByteCursor
  pub def from_array(arr: Array[UInt8]) -> ByteCursor
    n = arr.size.to_i64
    copy = Array[UInt8].with_capacity(arr.size)
    i = 0
    while i < n
      copy.push!(arr[i])
      i += 1
    end
    ByteCursor.new(data: copy, pos: 0)
  end

  pub def from_bytes(b: Bytes) -> ByteCursor
    n = b.size.to_i64
    copy = Array[UInt8].with_capacity(b.size)
    i = 0
    while i < n
      copy.push!(b.byte_at(i.to_size))
      i += 1
    end
    ByteCursor.new(data: copy, pos: 0)
  end

  pub def from_str(s: Str) -> ByteCursor
    ByteCursor.from_bytes(s.bytes)
  end

  pub def from_buf(buf: ByteBuf) -> ByteCursor
    buf.cursor
  end

  pub def pos -> Int64 = @pos
  pub def len -> Int64 = @data.size.to_i64
  pub def remaining -> Int64 = buf_remaining(@pos, @data.size.to_i64)
  pub def eof? -> Bool = @pos >= @data.size.to_i64

  pub def rewind!
    @pos = 0
  end

  pub def seek!(from: BufSeekFrom) -> Result[Int64, BufError]
    n = @data.size.to_i64
    target = match from
      when BufSeekFrom::Start(off) then buf_seek_target(0, @pos, n, off)
      when BufSeekFrom::Current(off) then buf_seek_target(1, @pos, n, off)
      when BufSeekFrom::End(off) then buf_seek_target(2, @pos, n, off)
    end
    if target < 0
      Err(BufError::InvalidSeek)
    else
      @pos = target
      Ok(target)
    end
  end

  pub def seek_to!(offset: Int64) -> Result[Int64, BufError]
    seek!(BufSeekFrom::Start(offset))
  end

  pub def skip!(n: Int64) -> Result[Int64, BufError]
    return Err(BufError::InvalidLength) if n < 0
    seek!(BufSeekFrom::Current(n))
  end

  pub def peek_u8 -> Option[UInt8]
    if @pos >= @data.size.to_i64
      None
    else
      Some(@data[@pos])
    end
  end

  pub def peek_at(rel_offset: Int64) -> Option[UInt8]
    idx = @pos + rel_offset
    if rel_offset < 0 || idx >= @data.size.to_i64
      None
    else
      Some(@data[idx])
    end
  end

  pub def read_u8! -> Option[UInt8]
    if !buf_can_read?(@pos, @data.size.to_i64, 1)
      None
    else
      v = @data[@pos]
      @pos += 1
      Some(v)
    end
  end

  pub def read_be_u16! -> Option[UInt16]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 2)
    b0 = @data[@pos].to_u64
    b1 = @data[@pos + 1].to_u64
    @pos += 2
    Some(((b0 << 8_u64) | b1).to_u16)
  end

  pub def read_le_u16! -> Option[UInt16]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 2)
    b0 = @data[@pos].to_u64
    b1 = @data[@pos + 1].to_u64
    @pos += 2
    Some(((b1 << 8_u64) | b0).to_u16)
  end

  pub def read_be_u32! -> Option[UInt32]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 4)
    b0 = @data[@pos].to_u64
    b1 = @data[@pos + 1].to_u64
    b2 = @data[@pos + 2].to_u64
    b3 = @data[@pos + 3].to_u64
    @pos += 4
    Some(((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32)
  end

  pub def read_le_u32! -> Option[UInt32]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 4)
    b0 = @data[@pos].to_u64
    b1 = @data[@pos + 1].to_u64
    b2 = @data[@pos + 2].to_u64
    b3 = @data[@pos + 3].to_u64
    @pos += 4
    Some(((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32)
  end

  pub def read_be_u64! -> Option[UInt64]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 8)
    hi = (read_be_u32! or return None).to_u64
    lo = (read_be_u32! or return None).to_u64
    Some((hi << 32_u64) | lo)
  end

  pub def read_le_u64! -> Option[UInt64]
    n = @data.size.to_i64
    return None if !buf_can_read?(@pos, n, 8)
    lo = (read_le_u32! or return None).to_u64
    hi = (read_le_u32! or return None).to_u64
    Some((hi << 32_u64) | lo)
  end

  pub def read_be_i64! -> Option[Int64]
    v = read_be_u64! or return None
    Some(v.to_i64)
  end

  pub def read_le_i64! -> Option[Int64]
    v = read_le_u64! or return None
    Some(v.to_i64)
  end

  pub def read_varint_u64! -> Result[UInt64, BufError]
    n = @data.size.to_i64
    start_pos = @pos
    acc: UInt64 = 0_u64
    shift: UInt64 = 0_u64
    while true
      if !buf_can_read?(@pos, n, 1)
        @pos = start_pos
        return Err(BufError::UnexpectedEof)
      end
      b = @data[@pos]
      @pos += 1
      # 10th byte (shift == 63) may only carry bit 0 (value 0 or 1)
      if shift == 63_u64 && (b > 1_u8)
        @pos = start_pos
        return Err(BufError::VarintOverflow)
      end
      if !buf_varint_shift_valid?(shift)
        @pos = start_pos
        return Err(BufError::VarintOverflow)
      end
      payload = (b & 0x7F_u8).to_u64
      acc = acc | (payload << shift)
      if (b & 0x80_u8) == 0_u8
        return Ok(acc)
      end
      shift += 7_u64
    end
    Err(BufError::VarintOverflow)
  end

  pub def read_varint_i64! -> Result[Int64, BufError]
    u = try read_varint_u64!
    Ok(buf_zigzag_decode_i64(u))
  end

  pub def read_exact!(count: Int64) -> Result[ByteBuf, BufError]
    return Err(BufError::InvalidLength) if count < 0
    n = @data.size.to_i64
    return Err(BufError::UnexpectedEof) if !buf_can_read?(@pos, n, count)
    out = ByteBuf.with_capacity(count)
    i = 0
    while i < count
      out.push_u8!(@data[@pos + i])
      i += 1
    end
    @pos += count
    Ok(out)
  end

  pub def read_bytes!(count: Int64) -> ByteBuf
    return ByteBuf.new if count <= 0
    take_n = buf_clamp_read(@pos, @data.size.to_i64, count)
    out = ByteBuf.with_capacity(take_n)
    i = 0
    while i < take_n
      out.push_u8!(@data[@pos + i])
      i += 1
    end
    @pos += take_n
    out
  end

  pub def read_string!(count: Int64) -> Result[String, BufError]
    chunk = try read_exact!(count)
    Ok(chunk.to_string)
  end

  pub def read_until!(delim: UInt8) -> Option[ByteBuf]
    n = @data.size.to_i64
    return None if @pos >= n
    i = @pos
    while i < n
      if @data[i] == delim
        out = ByteBuf.with_capacity(i - @pos + 1)
        j = @pos
        while j <= i
          out.push_u8!(@data[j])
          j += 1
        end
        @pos = i + 1
        return Some(out)
      end
      i += 1
    end
    None
  end
end
