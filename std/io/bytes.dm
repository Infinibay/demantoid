# Demantoid Standard Library — Zero-Copy Bytes Helpers & Mutable Binary Buffer (`ByteBuf`)
# Consolidates zero-copy `Bytes` utilities with growable binary encoder/reader `ByteBuf`.

module StdIoBytes

import std.prelude
import std.error

# ============================================================
# 1. Verified Bounds & LEB128 Length Kernels (Lean 4)
# ============================================================

pub verified total def slice_len(len: UInt64, start: UInt64, end_pos: UInt64) -> res: UInt64
  ensures res <= len

  if start >= len
    0
  else
    if end_pos > len
      len - start
    else
      if end_pos <= start then 0 else end_pos - start end
    end
  end
end

# Exact unsigned LEB128 encoded byte length (always in 1..=10 for UInt64).
pub verified total def varint_len_u64(v: UInt64) -> res: UInt64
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

# ============================================================
# 2. Zero-Copy `Bytes` Utilities
# ============================================================

pub def eq?(a: Bytes, b: Bytes) -> Bool
  return false if a.size != b.size
  n = a.size
  i: Size = 0_u64
  while i < n
    return false if a.byte_at(i) != b.byte_at(i)
    i += 1_u64
  end
  true
end

pub def starts_with?(data: Bytes, prefix: Bytes) -> Bool
  pn = prefix.size
  return false if pn > data.size
  i: Size = 0_u64
  while i < pn
    return false if data.byte_at(i) != prefix.byte_at(i)
    i += 1_u64
  end
  true
end

pub def ends_with?(data: Bytes, suffix: Bytes) -> Bool
  sn = suffix.size
  dn = data.size
  return false if sn > dn
  off = dn - sn
  i: Size = 0_u64
  while i < sn
    return false if data.byte_at(off + i) != suffix.byte_at(i)
    i += 1_u64
  end
  true
end

pub def index_of(hay: Bytes, needle: UInt8) -> Option[Int64]
  n = hay.size
  i: Size = 0_u64
  while i < n
    return Some(i.to_i64) if hay.byte_at(i) == needle
    i += 1_u64
  end
  None
end

pub def count(hay: Bytes, needle: UInt8) -> Int64
  n = hay.size
  i: Size = 0_u64
  cnt = 0
  while i < n
    if hay.byte_at(i) == needle
      cnt += 1
    end
    i += 1_u64
  end
  cnt
end

pub def compare(a: Bytes, b: Bytes) -> Int64
  an = a.size
  bn = b.size
  min_n = if an < bn then an else bn end
  i: Size = 0_u64
  while i < min_n
    ba = a.byte_at(i)
    bb = b.byte_at(i)
    if ba < bb
      return -1
    elsif ba > bb
      return 1
    end
    i += 1_u64
  end
  if an < bn
    -1
  elsif an > bn
    1
  else
    0
  end
end

def bytes_to_string_inner(data: Bytes) -> String
  n = data.size
  return "" if n == 0_u64
  sb = StringBuf.with_capacity(n)
  i: Size = 0_u64
  while i < n
    sb.push_byte!(data.byte_at(i))
    i += 1_u64
  end
  sb.freeze
end

pub def to_string(data: Bytes) -> String
  bytes_to_string_inner(data)
end

def hex_nibble(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

pub def hexdump(data: Bytes, width: Int64) -> String
  w = if width <= 0 then 16 else width end
  n = data.size.to_i64
  return "" if n == 0
  rows = (n + w - 1) / w
  buf = StringBuf.with_capacity((rows * (w * 4 + 16)).to_u64)
  off = 0
  while off < n
    if off > 0
      buf.push_byte!(10_u8)
    end
    u = off.to_u64
    buf.push_byte!(hex_nibble(((u >> 12_u64) & 15_u64).to_u8))
    buf.push_byte!(hex_nibble(((u >> 8_u64) & 15_u64).to_u8))
    buf.push_byte!(hex_nibble(((u >> 4_u64) & 15_u64).to_u8))
    buf.push_byte!(hex_nibble((u & 15_u64).to_u8))
    buf << ": "

    c = 0
    while c < w
      idx = off + c
      if idx < n
        b = data.byte_at(idx.to_size)
        buf.push_byte!(hex_nibble((b >> 4_u8) & 15_u8))
        buf.push_byte!(hex_nibble(b & 15_u8))
        buf.push_byte!(32_u8)
      else
        buf << "   "
      end
      c += 1
    end

    buf << " |"
    c = 0
    while c < w && off + c < n
      b = data.byte_at((off + c).to_size)
      if b >= 32_u8 && b <= 126_u8
        buf.push_byte!(b)
      else
        buf.push_byte!(46_u8)
      end
      c += 1
    end
    buf.push_byte!(124_u8)

    off += w
  end
  buf.freeze
end

# ZigZag encoding/decoding for signed 64-bit varints
pub def zigzag_encode_i64(n: Int64) -> UInt64
  u = n.to_u64
  if n >= 0
    u << 1_u64
  else
    (u << 1_u64) ^ 0xFFFFFFFFFFFFFFFF_u64
  end
end

pub def zigzag_decode_i64(u: UInt64) -> Int64
  half = u >> 1_u64
  if (u & 1_u64) == 0_u64
    half.to_i64
  else
    (half ^ 0xFFFFFFFFFFFFFFFF_u64).to_i64
  end
end

# ============================================================
# 3. Mutable Binary Buffer (`ByteBuf`) — Zero-Copy View + Checked Reader/Writer
# ============================================================

pub struct ByteBuf
  data: Array[UInt8]
  rpos: Int64
end

impl Equatable for ByteBuf
  pub def equals?(other: Self) -> Bool
    eq?(@data.as_bytes, other.as_bytes)
  end
end

impl ByteBuf
  pub def new -> ByteBuf
    ByteBuf.new(data: Array[UInt8].new, rpos: 0)
  end

  pub def with_capacity(cap: Int64) -> ByteBuf
    c = if cap < 0 then 0 else cap end
    ByteBuf.new(data: Array[UInt8].with_capacity(c.to_size), rpos: 0)
  end

  pub def from_bytes(b: Bytes) -> ByteBuf
    ByteBuf.new(data: b.to_array, rpos: 0)
  end

  pub def from_str(s: Str) -> ByteBuf
    ByteBuf.from_bytes(s.as_bytes)
  end

  pub def from_array(arr: Array[UInt8]) -> ByteBuf
    ByteBuf.new(data: arr.as_bytes.to_array, rpos: 0)
  end

  pub def len -> Int64 = @data.size.to_i64
  pub def size -> Size = @data.size
  pub def empty? -> Bool = @data.empty?
  pub def read_pos -> Int64 = @rpos
  pub def remaining -> Int64 = if @rpos >= @data.size.to_i64 then 0 else @data.size.to_i64 - @rpos end
  pub def eof? -> Bool = @rpos >= @data.size.to_i64

  # Zero-copy view over the entire buffer.
  pub def as_bytes -> Bytes = @data.as_bytes

  # Zero-copy view over unread bytes starting at `rpos`.
  pub def unread_bytes -> Bytes
    n = @data.size
    rp = @rpos.to_size
    if rp >= n
      @data.as_bytes.slice(n, n)
    else
      @data.as_bytes.slice(rp, n)
    end
  end

  pub def clear!
    @data.clear!
    @rpos = 0
  end

  pub def rewind!
    @rpos = 0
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

  pub def to_string -> String
    bytes_to_string_inner(@data.as_bytes)
  end

  pub def to_array -> Array[UInt8]
    @data.as_bytes.to_array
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

  pub def push_bytes!(b: Bytes)
    n = b.size.to_i64
    i = 0
    while i < n
      @data.push!(b.byte_at(i.to_size))
      i += 1
    end
  end

  pub def push_str!(s: Str)
    push_bytes!(s.as_bytes)
  end

  pub def push_array!(arr: Array[UInt8])
    push_bytes!(arr.as_bytes)
  end

  pub def push_varint!(v: UInt64)
    cur = v
    while cur >= 128_u64
      @data.push!(((cur & 0x7F_u64) | 0x80_u64).to_u8)
      cur = cur >> 7_u64
    end
    @data.push!((cur & 0x7F_u64).to_u8)
  end

  pub def push_varint_i64!(v: Int64)
    push_varint!(zigzag_encode_i64(v))
  end

  # --- Checked Sequential Read Methods (Result[T, IoError]) ---

  pub def peek_u8 -> Option[UInt8]
    if @rpos >= @data.size.to_i64
      None
    else
      Some(@data[@rpos])
    end
  end

  pub def read_u8! -> Result[UInt8, IoError]
    if @rpos >= @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_u8!: unexpected EOF"))
    end
    v = @data[@rpos]
    @rpos += 1
    Ok(v)
  end

  pub def read_be_u16! -> Result[UInt16, IoError]
    if @rpos + 2 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_be_u16!: unexpected EOF"))
    end
    b0 = @data[@rpos].to_u64
    b1 = @data[@rpos + 1].to_u64
    @rpos += 2
    Ok(((b0 << 8_u64) | b1).to_u16)
  end

  pub def read_le_u16! -> Result[UInt16, IoError]
    if @rpos + 2 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_le_u16!: unexpected EOF"))
    end
    b0 = @data[@rpos].to_u64
    b1 = @data[@rpos + 1].to_u64
    @rpos += 2
    Ok(((b1 << 8_u64) | b0).to_u16)
  end

  pub def read_be_u32! -> Result[UInt32, IoError]
    if @rpos + 4 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_be_u32!: unexpected EOF"))
    end
    b0 = @data[@rpos].to_u64
    b1 = @data[@rpos + 1].to_u64
    b2 = @data[@rpos + 2].to_u64
    b3 = @data[@rpos + 3].to_u64
    @rpos += 4
    Ok(((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32)
  end

  pub def read_le_u32! -> Result[UInt32, IoError]
    if @rpos + 4 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_le_u32!: unexpected EOF"))
    end
    b0 = @data[@rpos].to_u64
    b1 = @data[@rpos + 1].to_u64
    b2 = @data[@rpos + 2].to_u64
    b3 = @data[@rpos + 3].to_u64
    @rpos += 4
    Ok(((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32)
  end

  pub def read_be_u64! -> Result[UInt64, IoError]
    if @rpos + 8 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_be_u64!: unexpected EOF"))
    end
    hi = (try read_be_u32!).to_u64
    lo = (try read_be_u32!).to_u64
    Ok((hi << 32_u64) | lo)
  end

  pub def read_le_u64! -> Result[UInt64, IoError]
    if @rpos + 8 > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_le_u64!: unexpected EOF"))
    end
    lo = (try read_le_u32!).to_u64
    hi = (try read_le_u32!).to_u64
    Ok((hi << 32_u64) | lo)
  end

  pub def read_be_i64! -> Result[Int64, IoError]
    v = try read_be_u64!
    Ok(v.to_i64)
  end

  pub def read_le_i64! -> Result[Int64, IoError]
    v = try read_le_u64!
    Ok(v.to_i64)
  end

  pub def read_varint! -> Result[UInt64, IoError]
    n = @data.size.to_i64
    start_pos = @rpos
    acc: UInt64 = 0_u64
    shift: UInt64 = 0_u64
    while true
      if @rpos >= n
        @rpos = start_pos
        return Err(IoError.unexpected_eof("ByteBuf.read_varint!: unexpected EOF"))
      end
      b = @data[@rpos]
      @rpos += 1
      if shift == 63_u64 && b > 1_u8
        @rpos = start_pos
        return Err(IoError.invalid("ByteBuf.read_varint!: varint exceeds 64-bit range"))
      end
      if shift > 63_u64
        @rpos = start_pos
        return Err(IoError.invalid("ByteBuf.read_varint!: varint exceeds 64-bit range"))
      end
      payload = (b & 0x7F_u8).to_u64
      acc = acc | (payload << shift)
      if (b & 0x80_u8) == 0_u8
        return Ok(acc)
      end
      shift += 7_u64
    end
    Err(IoError.invalid("ByteBuf.read_varint!: varint overflow"))
  end

  pub def read_varint_i64! -> Result[Int64, IoError]
    u = try read_varint!
    Ok(zigzag_decode_i64(u))
  end

  pub def read_exact!(count: Int64) -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("ByteBuf.read_exact!: negative count")) if count < 0
    if @rpos + count > @data.size.to_i64
      return Err(IoError.unexpected_eof("ByteBuf.read_exact!: unexpected EOF"))
    end
    out = Array[UInt8].with_capacity(count.to_size)
    i = 0
    while i < count
      out.push!(@data[@rpos + i])
      i += 1
    end
    @rpos += count
    Ok(out)
  end

  pub def read_string!(count: Int64) -> Result[String, IoError]
    chunk = try read_exact!(count)
    Ok(bytes_to_string_inner(chunk.as_bytes))
  end
end
