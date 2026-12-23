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
# ============================================================

pub def read_be_u16(b: Bytes, off: Size) -> UInt16
  return 0_u16 if off + 2_u64 > b.size
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  ((b0 << 8_u64) | b1).to_u16
end

pub def read_le_u16(b: Bytes, off: Size) -> UInt16
  return 0_u16 if off + 2_u64 > b.size
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  ((b1 << 8_u64) | b0).to_u16
end

pub def read_be_u32(b: Bytes, off: Size) -> UInt32
  return 0_u32 if off + 4_u64 > b.size
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  ((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32
end

pub def read_le_u32(b: Bytes, off: Size) -> UInt32
  return 0_u32 if off + 4_u64 > b.size
  b0 = b.byte_at(off).to_u64
  b1 = b.byte_at(off + 1_u64).to_u64
  b2 = b.byte_at(off + 2_u64).to_u64
  b3 = b.byte_at(off + 3_u64).to_u64
  ((b3 << 24_u64) | (b2 << 16_u64) | (b1 << 8_u64) | b0).to_u32
end

pub def read_be_u64(b: Bytes, off: Size) -> UInt64
  return 0_u64 if off + 8_u64 > b.size
  hi = read_be_u32(b, off).to_u64
  lo = read_be_u32(b, off + 4_u64).to_u64
  (hi << 32_u64) | lo
end

pub def read_le_u64(b: Bytes, off: Size) -> UInt64
  return 0_u64 if off + 8_u64 > b.size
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

  pub def read_u8! -> UInt8
    return 0_u8 if @pos >= @data.size
    v = @data.byte_at(@pos)
    @pos += 1_u64
    v
  end

  pub def read_be_u16! -> UInt16
    return 0_u16 if @pos + 2_u64 > @data.size
    v = read_be_u16(@data, @pos)
    @pos += 2_u64
    v
  end

  pub def read_le_u16! -> UInt16
    return 0_u16 if @pos + 2_u64 > @data.size
    v = read_le_u16(@data, @pos)
    @pos += 2_u64
    v
  end

  pub def read_be_u32! -> UInt32
    return 0_u32 if @pos + 4_u64 > @data.size
    v = read_be_u32(@data, @pos)
    @pos += 4_u64
    v
  end

  pub def read_le_u32! -> UInt32
    return 0_u32 if @pos + 4_u64 > @data.size
    v = read_le_u32(@data, @pos)
    @pos += 4_u64
    v
  end

  pub def read_be_u64! -> UInt64
    return 0_u64 if @pos + 8_u64 > @data.size
    v = read_be_u64(@data, @pos)
    @pos += 8_u64
    v
  end

  pub def read_le_u64! -> UInt64
    return 0_u64 if @pos + 8_u64 > @data.size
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
    @data[start..start + take_n]
  end

  pub def read_varint! -> UInt64
    result: UInt64 = 0_u64
    shift: UInt64 = 0_u64
    step = 0
    while step < 10 && @pos < @data.size
      byte = @data.byte_at(@pos).to_u64
      @pos += 1_u64
      result = result | ((byte & 127_u64) << shift)
      return result if (byte & 128_u64) == 0_u64
      shift += 7_u64
      step += 1
    end
    result
  end
end

pub def read_varint!(mut rd: ByteReader) -> UInt64
  rd.read_varint!
end
