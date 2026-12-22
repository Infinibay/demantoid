# Demantoid Standard Library — Zero-Copy Bytes Utilities & Verified Bounds

module StdBytes

# Verified bounds & slice-length kernels (Lean 4)
pub verified total def bytes_in_bounds?(len: UInt64, idx: UInt64) -> res: Bool
  ensures res == (idx < len)

  idx < len
end

pub verified total def bytes_slice_len(len: UInt64, start: UInt64, end_pos: UInt64) -> res: UInt64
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

# Zero-copy byte-slice equality
pub def bytes_eq?(a: Bytes, b: Bytes) -> Bool
  return false if a.size != b.size
  n = a.size
  i: Size = 0_u64
  while i < n
    return false if a.byte_at(i) != b.byte_at(i)
    i += 1_u64
  end
  true
end

# Zero-copy prefix check
pub def bytes_starts_with?(data: Bytes, prefix: Bytes) -> Bool
  pn = prefix.size
  return false if pn > data.size
  i: Size = 0_u64
  while i < pn
    return false if data.byte_at(i) != prefix.byte_at(i)
    i += 1_u64
  end
  true
end

# Zero-copy suffix check
pub def bytes_ends_with?(data: Bytes, suffix: Bytes) -> Bool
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

# First index of byte `needle` in `hay`, or -1 if absent
pub def bytes_index_of(hay: Bytes, needle: UInt8) -> Int64
  n = hay.size
  i: Size = 0_u64
  while i < n
    return i.to_i64 if hay.byte_at(i) == needle
    i += 1_u64
  end
  -1
end

# Count occurrences of byte `needle` in `hay`
pub def bytes_count(hay: Bytes, needle: UInt8) -> Int64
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

# Lexicographical unsigned byte comparison (-1, 0, 1)
pub def bytes_compare(a: Bytes, b: Bytes) -> Int64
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

def bytes_hex_char(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

# Classic hex + ASCII dump (e.g. width = 16 -> "0000: 48 65 6c 6c 6f  |Hello|")
pub def bytes_hexdump(data: Bytes, width: Int64) -> String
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
    # 4-digit hex offset
    u = off.to_u64
    buf.push_byte!(bytes_hex_char(((u >> 12_u64) & 15_u64).to_u8))
    buf.push_byte!(bytes_hex_char(((u >> 8_u64) & 15_u64).to_u8))
    buf.push_byte!(bytes_hex_char(((u >> 4_u64) & 15_u64).to_u8))
    buf.push_byte!(bytes_hex_char((u & 15_u64).to_u8))
    buf << ": "

    # Hex columns
    c = 0
    while c < w
      idx = off + c
      if idx < n
        b = data.byte_at(idx.to_size)
        buf.push_byte!(bytes_hex_char((b >> 4_u8) & 15_u8))
        buf.push_byte!(bytes_hex_char(b & 15_u8))
        buf.push_byte!(32_u8)
      else
        buf << "   "
      end
      c += 1
    end

    # ASCII gutter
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
