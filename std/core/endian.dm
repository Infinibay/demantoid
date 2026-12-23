# Demantoid Standard Library — Endianness, Verified Byte Packing & Zero-Copy ByteReader
# 100% `no_alloc`: zero heap allocations, 2nd-class `view struct ByteReader` (0 <'a>).

module StdCoreEndian
no_alloc

# ============================================================
# Verified Byte-Packing & Unpacking Theorems (Formally Verified)
# ============================================================

pub verified total def pack_be_u16(b0: UInt64, b1: UInt64) -> res: UInt64
  requires b0 <= 255 && b1 <= 255
  ensures  res <= 65535 && (res / 256) == b0 && (res % 256) == b1

  b0 * 256 + b1
end

pub verified total def pack_le_u16(b0: UInt64, b1: UInt64) -> res: UInt64
  requires b0 <= 255 && b1 <= 255
  ensures  res <= 65535 && (res % 256) == b0 && (res / 256) == b1

  b1 * 256 + b0
end

pub verified total def unpack_u16_hi(v: UInt64) -> res: UInt64
  requires v <= 65535
  ensures  res <= 255 && res * 256 + (v % 256) == v

  v / 256
end

pub verified total def unpack_u16_lo(v: UInt64) -> res: UInt64
  requires v <= 65535
  ensures  res <= 255 && (v / 256) * 256 + res == v

  v % 256
end

pub verified total def pack_be_u32(b0: UInt64, b1: UInt64, b2: UInt64, b3: UInt64) -> res: UInt64
  requires b0 <= 255 && b1 <= 255 && b2 <= 255 && b3 <= 255
  ensures  res <= 4294967295
  ensures  (res / 16777216) == b0 && ((res / 65536) % 256) == b1
  ensures  ((res / 256) % 256) == b2 && (res % 256) == b3

  b0 * 16777216 + b1 * 65536 + b2 * 256 + b3
end

pub verified total def pack_le_u32(b0: UInt64, b1: UInt64, b2: UInt64, b3: UInt64) -> res: UInt64
  requires b0 <= 255 && b1 <= 255 && b2 <= 255 && b3 <= 255
  ensures  res <= 4294967295
  ensures  (res % 256) == b0 && ((res / 256) % 256) == b1
  ensures  ((res / 65536) % 256) == b2 && (res / 16777216) == b3

  b3 * 16777216 + b2 * 65536 + b1 * 256 + b0
end

# ============================================================
# Byte-Swap Operations (hardware-accelerated for 32/64-bit)
# ============================================================

pub def bswap16(x: UInt16) -> UInt16
  u = x.to_u64
  (((u & 0xFF_u64) << 8_u64) | ((u >> 8_u64) & 0xFF_u64)).to_u16
end

pub def bswap32(x: UInt32) -> UInt32 = Bits.bswap32(x)
pub def bswap64(x: UInt64) -> UInt64 = Bits.bswap64(x)

# ============================================================
# Bounds-Checked Zero-Copy Slice Readers over `Bytes`
# (Overflow-safe bounds checks: `off > b.size || b.size - off < N`)
# ============================================================

pub def try_read_be_u16(b: Bytes, off: Size) -> Option[UInt16]
  return None if off > b.size || b.size - off < 2_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  Some(((b0 << 8_u64) | b1).to_u16)
end

pub def try_read_le_u16(b: Bytes, off: Size) -> Option[UInt16]
  return None if off > b.size || b.size - off < 2_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  Some(((b1 << 8_u64) | b0).to_u16)
end

pub def try_read_be_u32(b: Bytes, off: Size) -> Option[UInt32]
  return None if off > b.size || b.size - off < 4_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  Some(((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32)
end

pub def try_read_le_u32(b: Bytes, off: Size) -> Option[UInt32]
  return None if off > b.size || b.size - off < 4_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  Some(((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32)
end

pub def try_read_be_u64(b: Bytes, off: Size) -> Option[UInt64]
  return None if off > b.size || b.size - off < 8_u64
  hi = read_be_u32(b, off).to_u64
  lo = read_be_u32(b, off + 4_u64).to_u64
  Some((hi << 32_u64) | lo)
end

pub def try_read_le_u64(b: Bytes, off: Size) -> Option[UInt64]
  return None if off > b.size || b.size - off < 8_u64
  lo = read_le_u32(b, off).to_u64
  hi = read_le_u32(b, off + 4_u64).to_u64
  Some((hi << 32_u64) | lo)
end

pub def try_read_le_i32(b: Bytes, off: Size) -> Option[Int32]
  opt = try_read_le_u32(b, off)
  return None if opt.none?
  res: Int32 = opt.unwrap.to_i64
  Some(res)
end

pub def try_read_be_i32(b: Bytes, off: Size) -> Option[Int32]
  opt = try_read_be_u32(b, off)
  return None if opt.none?
  res: Int32 = opt.unwrap.to_i64
  Some(res)
end

pub def try_read_le_i64(b: Bytes, off: Size) -> Option[Int64]
  opt = try_read_le_u64(b, off)
  return None if opt.none?
  Some(opt.unwrap.to_i64)
end

pub def try_read_be_i64(b: Bytes, off: Size) -> Option[Int64]
  opt = try_read_be_u64(b, off)
  return None if opt.none?
  Some(opt.unwrap.to_i64)
end

pub def read_be_u16(b: Bytes, off: Size) -> UInt16
  return 0_u16 if off > b.size || b.size - off < 2_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  ((b0 << 8_u64) | b1).to_u16
end

pub def read_le_u16(b: Bytes, off: Size) -> UInt16
  return 0_u16 if off > b.size || b.size - off < 2_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  ((b1 << 8_u64) | b0).to_u16
end

pub def read_be_u32(b: Bytes, off: Size) -> UInt32
  return 0_u32 if off > b.size || b.size - off < 4_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  ((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32
end

pub def read_le_u32(b: Bytes, off: Size) -> UInt32
  return 0_u32 if off > b.size || b.size - off < 4_u64
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  ((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32
end

pub def read_be_u64(b: Bytes, off: Size) -> UInt64
  return 0_u64 if off > b.size || b.size - off < 8_u64
  hi = read_be_u32(b, off).to_u64
  lo = read_be_u32(b, off + 4_u64).to_u64
  (hi << 32_u64) | lo
end

pub def read_le_u64(b: Bytes, off: Size) -> UInt64
  return 0_u64 if off > b.size || b.size - off < 8_u64
  lo = read_le_u32(b, off).to_u64
  hi = read_le_u32(b, off + 4_u64).to_u64
  (hi << 32_u64) | lo
end

pub def read_le_i32(b: Bytes, off: Size) -> Int32
  u = read_le_u32(b, off)
  res: Int32 = u.to_i64
  res
end

pub def read_be_i32(b: Bytes, off: Size) -> Int32
  u = read_be_u32(b, off)
  res: Int32 = u.to_i64
  res
end

pub def read_le_i64(b: Bytes, off: Size) -> Int64
  read_le_u64(b, off).to_i64
end

pub def read_be_i64(b: Bytes, off: Size) -> Int64
  read_be_u64(b, off).to_i64
end

# ============================================================
# Zero-Alloc Endian & LEB128 Varint Serializers
# ============================================================

pub def write_be_u16(v: UInt16) -> FixedArray[UInt8, 2]
  u = v.to_u64
  out: FixedArray[UInt8, 2] = FixedArray.filled(0_u8)
  out[0] = ((u >> 8_u64) & 255_u64).to_u8
  out[1] = (u & 255_u64).to_u8
  out
end

pub def write_le_u16(v: UInt16) -> FixedArray[UInt8, 2]
  u = v.to_u64
  out: FixedArray[UInt8, 2] = FixedArray.filled(0_u8)
  out[0] = (u & 255_u64).to_u8
  out[1] = ((u >> 8_u64) & 255_u64).to_u8
  out
end

pub def write_be_u32(v: UInt32) -> FixedArray[UInt8, 4]
  u = v.to_u64
  out: FixedArray[UInt8, 4] = FixedArray.filled(0_u8)
  out[0] = ((u >> 24_u64) & 255_u64).to_u8
  out[1] = ((u >> 16_u64) & 255_u64).to_u8
  out[2] = ((u >> 8_u64) & 255_u64).to_u8
  out[3] = (u & 255_u64).to_u8
  out
end

pub def write_le_u32(v: UInt32) -> FixedArray[UInt8, 4]
  u = v.to_u64
  out: FixedArray[UInt8, 4] = FixedArray.filled(0_u8)
  out[0] = (u & 255_u64).to_u8
  out[1] = ((u >> 8_u64) & 255_u64).to_u8
  out[2] = ((u >> 16_u64) & 255_u64).to_u8
  out[3] = ((u >> 24_u64) & 255_u64).to_u8
  out
end

pub def write_be_u64(v: UInt64) -> FixedArray[UInt8, 8]
  out: FixedArray[UInt8, 8] = FixedArray.filled(0_u8)
  out[0] = ((v >> 56_u64) & 255_u64).to_u8
  out[1] = ((v >> 48_u64) & 255_u64).to_u8
  out[2] = ((v >> 40_u64) & 255_u64).to_u8
  out[3] = ((v >> 32_u64) & 255_u64).to_u8
  out[4] = ((v >> 24_u64) & 255_u64).to_u8
  out[5] = ((v >> 16_u64) & 255_u64).to_u8
  out[6] = ((v >> 8_u64) & 255_u64).to_u8
  out[7] = (v & 255_u64).to_u8
  out
end

pub def write_le_u64(v: UInt64) -> FixedArray[UInt8, 8]
  out: FixedArray[UInt8, 8] = FixedArray.filled(0_u8)
  out[0] = (v & 255_u64).to_u8
  out[1] = ((v >> 8_u64) & 255_u64).to_u8
  out[2] = ((v >> 16_u64) & 255_u64).to_u8
  out[3] = ((v >> 24_u64) & 255_u64).to_u8
  out[4] = ((v >> 32_u64) & 255_u64).to_u8
  out[5] = ((v >> 40_u64) & 255_u64).to_u8
  out[6] = ((v >> 48_u64) & 255_u64).to_u8
  out[7] = ((v >> 56_u64) & 255_u64).to_u8
  out
end

# Encodes an unsigned 64-bit integer as LEB128 varint into `out`; returns bytes written (1..=10).
pub def write_varint!(val: UInt64, mut out: FixedArray[UInt8, 10]) -> Size
  v = val
  n: Size = 0_u64
  while n < 10_u64
    byte = (v & 127_u64).to_u8
    v = v >> 7_u64
    if v != 0_u64
      out[n] = byte | 128_u8
      n += 1_u64
    else
      out[n] = byte
      n += 1_u64
      return n
    end
  end
  n
end

# ============================================================
# Zero-Copy Binary Protocol Cursor (`view struct ByteReader`)
# ============================================================

pub view struct ByteReader
  data: Bytes
  pos: Size
end

impl ByteReader
  pub def from_bytes(b: Bytes) -> ByteReader
    ByteReader.new(data: b, pos: 0_u64)
  end

  pub def remaining -> Size
    if @pos >= @data.size then 0_u64 else @data.size - @pos end
  end

  pub def eof? -> Bool = @pos >= @data.size

  pub def peek_u8 -> UInt8
    return 0_u8 if @pos >= @data.size
    @data.byte_at(@pos)
  end

  pub def seek!(new_pos: Size) -> Bool
    return false if new_pos > @data.size
    @pos = new_pos
    true
  end

  pub def skip!(n: Size) -> Bool
    return false if n > remaining
    @pos += n
    true
  end

  pub def try_read_u8! -> Option[UInt8]
    return None if @pos >= @data.size
    v = @data.byte_at(@pos)
    @pos += 1_u64
    Some(v)
  end

  pub def try_read_be_u16! -> Option[UInt16]
    return None if remaining < 2_u64
    v = read_be_u16(@data, @pos)
    @pos += 2_u64
    Some(v)
  end

  pub def try_read_le_u16! -> Option[UInt16]
    return None if remaining < 2_u64
    v = read_le_u16(@data, @pos)
    @pos += 2_u64
    Some(v)
  end

  pub def try_read_be_u32! -> Option[UInt32]
    return None if remaining < 4_u64
    v = read_be_u32(@data, @pos)
    @pos += 4_u64
    Some(v)
  end

  pub def try_read_le_u32! -> Option[UInt32]
    return None if remaining < 4_u64
    v = read_le_u32(@data, @pos)
    @pos += 4_u64
    Some(v)
  end

  pub def try_read_be_u64! -> Option[UInt64]
    return None if remaining < 8_u64
    v = read_be_u64(@data, @pos)
    @pos += 8_u64
    Some(v)
  end

  pub def try_read_le_u64! -> Option[UInt64]
    return None if remaining < 8_u64
    v = read_le_u64(@data, @pos)
    @pos += 8_u64
    Some(v)
  end

  pub def try_read_le_i32! -> Option[Int32]
    opt = try_read_le_u32!
    return None if opt.none?
    res: Int32 = opt.unwrap.to_i64
    Some(res)
  end

  pub def try_read_be_i32! -> Option[Int32]
    opt = try_read_be_u32!
    return None if opt.none?
    res: Int32 = opt.unwrap.to_i64
    Some(res)
  end

  pub def try_read_le_i64! -> Option[Int64]
    opt = try_read_le_u64!
    return None if opt.none?
    Some(opt.unwrap.to_i64)
  end

  pub def try_read_be_i64! -> Option[Int64]
    opt = try_read_be_u64!
    return None if opt.none?
    Some(opt.unwrap.to_i64)
  end

  pub def read_u8! -> UInt8
    return 0_u8 if @pos >= @data.size
    v = @data.byte_at(@pos)
    @pos += 1_u64
    v
  end

  pub def read_be_u16! -> UInt16
    return 0_u16 if remaining < 2_u64
    v = read_be_u16(@data, @pos)
    @pos += 2_u64
    v
  end

  pub def read_le_u16! -> UInt16
    return 0_u16 if remaining < 2_u64
    v = read_le_u16(@data, @pos)
    @pos += 2_u64
    v
  end

  pub def read_be_u32! -> UInt32
    return 0_u32 if remaining < 4_u64
    v = read_be_u32(@data, @pos)
    @pos += 4_u64
    v
  end

  pub def read_le_u32! -> UInt32
    return 0_u32 if remaining < 4_u64
    v = read_le_u32(@data, @pos)
    @pos += 4_u64
    v
  end

  pub def read_be_u64! -> UInt64
    return 0_u64 if remaining < 8_u64
    v = read_be_u64(@data, @pos)
    @pos += 8_u64
    v
  end

  pub def read_le_u64! -> UInt64
    return 0_u64 if remaining < 8_u64
    v = read_le_u64(@data, @pos)
    @pos += 8_u64
    v
  end

  pub def read_le_i32! -> Int32
    u = read_le_u32!
    res: Int32 = u.to_i64
    res
  end

  pub def read_be_i32! -> Int32
    u = read_be_u32!
    res: Int32 = u.to_i64
    res
  end

  pub def read_le_i64! -> Int64
    read_le_u64!.to_i64
  end

  pub def read_be_i64! -> Int64
    read_be_u64!.to_i64
  end

  pub def read_bytes!(n: Size) -> Bytes
    rem = remaining
    take_n = if n > rem then rem else n end
    start = @pos
    @pos += take_n
    @data[start...start + take_n]
  end

  # Strict LEB128 unsigned 64-bit varint decoder: rejects >64-bit overflow and EOF truncation
  # without advancing `@pos` on error.
  pub def try_read_varint! -> Option[UInt64]
    orig = @pos
    result: UInt64 = 0_u64
    shift: UInt64 = 0_u64
    step = 0
    while step < 10
      if @pos >= @data.size
        @pos = orig
        return None
      end
      byte = @data.byte_at(@pos).to_u64
      @pos += 1_u64
      if step == 9 && byte > 1_u64
        # 10th byte can only carry bit 63 (0x00 or 0x01); anything >= 2 overflows 64 bits
        @pos = orig
        return None
      end
      result = result | ((byte & 127_u64) << shift)
      return Some(result) if (byte & 128_u64) == 0_u64
      shift += 7_u64
      step += 1
    end
    @pos = orig
    None
  end

  pub def read_varint! -> UInt64
    opt = try_read_varint!
    if opt.some? then opt.unwrap else 0_u64 end
  end
end

pub def try_read_varint!(mut rd: ByteReader) -> Option[UInt64]
  rd.try_read_varint!
end

pub def read_varint!(mut rd: ByteReader) -> UInt64
  rd.read_varint!
end
