# Demantoid Standard Library — Compression (Pure Demantoid LZ4, RLE, DEFLATE/Gzip/Zlib + Lean 4 Verified Kernels)
# 100% portable with zero external library dependencies:
#   - LZ4 block codec (`comp_lz4_compress`, `comp_lz4_decompress`)
#   - PackBits-style RLE codec (`comp_rle_compress`, `comp_rle_decompress`)
#   - RFC 1951 DEFLATE (stored blocks + fixed-Huffman LZ77)
#   - RFC 1952 Gzip framing (header + DEFLATE + CRC32 + ISIZE)
#   - RFC 1950 Zlib framing (CMF/FLG + DEFLATE + Adler32)

module StdCompress

import std.checksum

# ---------------------------------------------------------------------------
# Lean 4 Verified Header, Alignment & Bound Kernels
# ---------------------------------------------------------------------------

pub verified total def comp_lz4_compress_bound(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= n && res >= 16

  n + (n / 255) + 16
end

pub verified total def comp_zlib_header_valid?(cmf: Int64, flg: Int64) -> res: Bool
  requires cmf >= 0 && cmf <= 255 && flg >= 0 && flg <= 255
  ensures  res == ((cmf % 16) == 8 && (cmf / 16) <= 7 && ((cmf * 256 + flg) % 31) == 0)

  (cmf % 16) == 8 && (cmf / 16) <= 7 && ((cmf * 256 + flg) % 31) == 0
end

pub verified total def comp_gzip_magic_valid?(b0: Int64, b1: Int64, cm: Int64) -> res: Bool
  requires b0 >= 0 && b0 <= 255 && b1 >= 0 && b1 <= 255 && cm >= 0 && cm <= 255
  ensures  res == (b0 == 31 && b1 == 139 && cm == 8)

  b0 == 31 && b1 == 139 && cm == 8
end

pub verified total def comp_deflate_nlen_valid?(len: Int64, nlen: Int64) -> res: Bool
  requires len >= 0 && len <= 65535 && nlen >= 0 && nlen <= 65535
  ensures  res == (len + nlen == 65535)

  len + nlen == 65535
end

pub verified total def comp_deflate_stored_blocks(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 1

  if n == 0
    1
  else
    (n + 65534) / 65535
  end
end

# ---------------------------------------------------------------------------
# Byte-Array Conversion & Checksum Helpers
# ---------------------------------------------------------------------------

pub def comp_str_to_bytes(s: Str) -> Array[UInt8]
  n = s.size.to_int
  out = Array[UInt8].with_capacity(n)
  i = 0
  while i < n
    out.push!(s.byte_at(i))
    i += 1
  end
  out
end

pub def comp_bytes_slice_to_array(b: Bytes) -> Array[UInt8]
  n = b.size.to_int
  out = Array[UInt8].with_capacity(n)
  i = 0
  while i < n
    out.push!(b.byte_at(i))
    i += 1
  end
  out
end

pub def comp_bytes_to_string(data: Array[UInt8]) -> String
  n = data.size.to_int
  buf = StringBuf.with_capacity(n.to_size)
  i = 0
  while i < n
    buf.push_byte!(data[i])
    i += 1
  end
  buf.freeze
end

pub def comp_bytes_eq?(a: Array[UInt8], b: Array[UInt8]) -> Bool
  return false if a.size != b.size
  n = a.size.to_int
  i = 0
  while i < n
    return false if a[i] != b[i]
    i += 1
  end
  true
end

def comp_crc32_arr(data: Array[UInt8]) -> UInt32
  s = comp_bytes_to_string(data)
  crc32_ieee(s.bytes)
end

def comp_adler32_arr(data: Array[UInt8]) -> UInt32
  s = comp_bytes_to_string(data)
  adler32(s.bytes)
end

# ---------------------------------------------------------------------------
# 1. PackBits-style RLE Codec
#    Control byte c:
#      0..127   -> copy next (c + 1) literal bytes
#      128..255 -> repeat next single byte (c - 128 + 3) times (runs of 3..130)
# ---------------------------------------------------------------------------

pub def comp_rle_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(n + 8)
  i = 0
  while i < n
    # Measure repeat run starting at i
    run_len = 1
    b = data[i]
    while i + run_len < n && run_len < 130 && data[i + run_len] == b
      run_len += 1
    end
    if run_len >= 3
      out.push!((128 + run_len - 3).to_u8)
      out.push!(b)
      i += run_len
    else
      # Gather literals up to 128 bytes or until a run of >= 3 starts
      lit_start = i
      lit_len = 0
      while i < n && lit_len < 128
        if i + 2 < n && data[i] == data[i + 1] && data[i] == data[i + 2]
          break
        end
        i += 1
        lit_len += 1
      end
      out.push!((lit_len - 1).to_u8)
      k = 0
      while k < lit_len
        out.push!(data[lit_start + k])
        k += 1
      end
    end
  end
  out
end

pub def comp_rle_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], String]
  return Err("max_out must be non-negative") if max_out < 0
  n = src.size.to_int
  out = Array[UInt8].new
  i = 0
  while i < n
    ctrl = src[i].to_i64
    i += 1
    if ctrl < 128
      lit_len = ctrl + 1
      return Err("truncated RLE literal run") if i + lit_len > n
      return Err("RLE output exceeds max_out") if out.size.to_int + lit_len > max_out
      k = 0
      while k < lit_len
        out.push!(src[i + k])
        k += 1
      end
      i += lit_len
    else
      run_len = ctrl - 128 + 3
      return Err("truncated RLE repeat byte") if i >= n
      return Err("RLE output exceeds max_out") if out.size.to_int + run_len > max_out
      b = src[i]
      i += 1
      k = 0
      while k < run_len
        out.push!(b)
        k += 1
      end
    end
  end
  Ok(out)
end

# ---------------------------------------------------------------------------
# 2. Pure Demantoid LZ4 Block Codec (Standard LZ4 Block Format)
# ---------------------------------------------------------------------------

def comp_lz4_hash4(data: Array[UInt8], pos: Int64) -> Int64
  v = data[pos].to_u64 | (data[pos + 1].to_u64 << 8_u64) | (data[pos + 2].to_u64 << 16_u64) | (data[pos + 3].to_u64 << 24_u64)
  (((v * 2654435761_u64) >> 20_u64) & 4095_u64).to_i64
end

def comp_lz4_push_len!(mut out: Array[UInt8], extra: Int64)
  rem = extra
  while rem >= 255
    out.push!(255_u8)
    rem -= 255
  end
  out.push!(rem.to_u8)
end

pub def comp_lz4_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(n + 16)
  return out if n == 0

  # Hash table storing last seen position for each 4-byte sequence (-1 = empty)
  htable = Array[Int64].with_capacity(4096)
  hi = 0
  while hi < 4096
    htable.push!(-1)
    hi += 1
  end

  anchor = 0
  pos = 0
  # LZ4 spec: last 5 bytes are always literals, matches cannot start within last 12 bytes
  mflimit = n - 12
  match_limit = n - 5

  while pos <= mflimit
    h = comp_lz4_hash4(data, pos)
    cand = htable[h]
    htable[h] = pos

    if cand >= 0 && (pos - cand) > 0 && (pos - cand) <= 65535 &&
      data[cand] == data[pos] && data[cand + 1] == data[pos + 1] &&
      data[cand + 2] == data[pos + 2] && data[cand + 3] == data[pos + 3]
      # Extend match
      mlen = 4
      while pos + mlen < match_limit && data[cand + mlen] == data[pos + mlen]
        mlen += 1
      end

      lit_len = pos - anchor
      lit_tok = if lit_len >= 15 then 15 else lit_len end
      match_extra = mlen - 4
      match_tok = if match_extra >= 15 then 15 else match_extra end
      out.push!(((lit_tok * 16) + match_tok).to_u8)

      if lit_len >= 15
        comp_lz4_push_len!(mut out, lit_len - 15)
      end

      k = anchor
      while k < pos
        out.push!(data[k])
        k += 1
      end

      offset = pos - cand
      out.push!((offset & 255).to_u8)
      out.push!(((offset >> 8) & 255).to_u8)

      if match_extra >= 15
        comp_lz4_push_len!(mut out, match_extra - 15)
      end

      pos += mlen
      anchor = pos
    else
      pos += 1
    end
  end

  # Emit final literal sequence (no match)
  last_lits = n - anchor
  lit_tok = if last_lits >= 15 then 15 else last_lits end
  out.push!((lit_tok * 16).to_u8)
  if last_lits >= 15
    comp_lz4_push_len!(mut out, last_lits - 15)
  end
  k = anchor
  while k < n
    out.push!(data[k])
    k += 1
  end

  out
end

pub def comp_lz4_compress_str(s: Str) -> Array[UInt8]
  comp_lz4_compress(comp_str_to_bytes(s))
end

pub def comp_lz4_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], String]
  return Err("max_out must be non-negative") if max_out < 0
  n = src.size.to_int
  out = Array[UInt8].new
  return Ok(out) if n == 0

  i = 0
  while i < n
    token = src[i].to_i64
    i += 1
    lit_len = token / 16
    match_len_base = token % 16

    if lit_len == 15
      while true
        return Err("truncated LZ4 literal length") if i >= n
        extra = src[i].to_i64
        i += 1
        lit_len += extra
        return Err("LZ4 literal length overflow") if lit_len > max_out
        break if extra != 255
      end
    end

    return Err("truncated LZ4 literals") if i + lit_len > n
    return Err("LZ4 output exceeds max_out") if out.size.to_int + lit_len > max_out
    k = 0
    while k < lit_len
      out.push!(src[i + k])
      k += 1
    end
    i += lit_len

    # End of block after final literals
    break if i == n

    return Err("truncated LZ4 match offset") if i + 2 > n
    offset = src[i].to_i64 + (src[i + 1].to_i64 * 256)
    i += 2
    return Err("invalid LZ4 offset 0") if offset == 0
    cur_out = out.size.to_int
    return Err("LZ4 match offset out of bounds") if offset > cur_out

    mlen = match_len_base + 4
    if match_len_base == 15
      while true
        return Err("truncated LZ4 match length") if i >= n
        extra = src[i].to_i64
        i += 1
        mlen += extra
        return Err("LZ4 match length overflow") if mlen > max_out
        break if extra != 255
      end
    end

    return Err("LZ4 output exceeds max_out") if out.size.to_int + mlen > max_out
    # Byte-by-byte copy handles overlapping RLE-like LZ4 matches correctly
    m = 0
    while m < mlen
      src_idx = out.size.to_int - offset
      out.push!(out[src_idx])
      m += 1
    end
  end

  Ok(out)
end

# ---------------------------------------------------------------------------
# 3. RFC 1951 DEFLATE (Fixed-Huffman LZ77 + Stored Blocks)
# ---------------------------------------------------------------------------

struct CompBitWriter
  bit_buf: UInt64
  bit_count: Int64
end

impl CompBitWriter
  def create -> CompBitWriter
    CompBitWriter.new(bit_buf: 0_u64, bit_count: 0)
  end

  def write_bits!(mut out: Array[UInt8], val: UInt64, nbits: Int64)
    @bit_buf = @bit_buf | (val << @bit_count.to_u64)
    @bit_count += nbits
    while @bit_count >= 8
      out.push!((@bit_buf & 255_u64).to_u8)
      @bit_buf = @bit_buf >> 8_u64
      @bit_count -= 8
    end
  end

  # Writes `nbits` in MSB-first bit order (for canonical Huffman codes in DEFLATE)
  def write_bits_rev!(mut out: Array[UInt8], code: UInt64, nbits: Int64)
    rev: UInt64 = 0_u64
    i = 0
    while i < nbits
      bit = (code >> (nbits - 1 - i).to_u64) & 1_u64
      rev = rev | (bit << i.to_u64)
      i += 1
    end
    write_bits!(mut out, rev, nbits)
  end

  def flush_to_byte!(mut out: Array[UInt8])
    if @bit_count > 0
      out.push!((@bit_buf & 255_u64).to_u8)
      @bit_buf = 0_u64
      @bit_count = 0
    end
  end
end

struct CompBitReader
  byte_pos: Int64
  bit_buf: UInt64
  bit_count: Int64
end

impl CompBitReader
  def create(start: Int64) -> CompBitReader
    CompBitReader.new(byte_pos: start, bit_buf: 0_u64, bit_count: 0)
  end

  def ensure_bits!(src: Array[UInt8], nbits: Int64) -> Bool
    dlen = src.size.to_int
    while @bit_count < nbits
      return false if @byte_pos >= dlen
      @bit_buf = @bit_buf | (src[@byte_pos].to_u64 << @bit_count.to_u64)
      @byte_pos += 1
      @bit_count += 8
    end
    true
  end

  def read_bits!(src: Array[UInt8], nbits: Int64) -> Result[UInt64, String]
    return Ok(0_u64) if nbits == 0
    return Err("unexpected EOF in DEFLATE bitstream") if !ensure_bits!(src, nbits)
    mask = (1_u64 << nbits.to_u64) - 1_u64
    val = @bit_buf & mask
    @bit_buf = @bit_buf >> nbits.to_u64
    @bit_count -= nbits
    Ok(val)
  end

  def read_bit!(src: Array[UInt8]) -> Result[Int64, String]
    return Err("unexpected EOF in DEFLATE bitstream") if !ensure_bits!(src, 1)
    b = (@bit_buf & 1_u64).to_i64
    @bit_buf = @bit_buf >> 1_u64
    @bit_count -= 1
    Ok(b)
  end

  def align_byte!
    rem = @bit_count % 8
    if rem > 0
      @bit_buf = @bit_buf >> rem.to_u64
      @bit_count -= rem
    end
  end

  def read_aligned_byte!(src: Array[UInt8]) -> Result[UInt8, String]
    if @bit_count >= 8
      b = (@bit_buf & 255_u64).to_u8
      @bit_buf = @bit_buf >> 8_u64
      @bit_count -= 8
      return Ok(b)
    end
    return Err("unexpected EOF reading DEFLATE byte") if @byte_pos >= src.size.to_int
    b = src[@byte_pos]
    @byte_pos += 1
    Ok(b)
  end

  def consumed_bytes -> Int64
    @byte_pos - (@bit_count / 8)
  end
end

# RFC 1951 Fixed Huffman encoding for literal/length symbol 0..287
def comp_deflate_write_fixed_litlen!(mut bw: CompBitWriter, mut out: Array[UInt8], sym: Int64)
  if sym <= 143
    # 8 bits: 00110000 (48) + sym
    bw.write_bits_rev!(mut out, (48 + sym).to_u64, 8)
  elsif sym <= 255
    # 9 bits: 110010000 (400) + (sym - 144)
    bw.write_bits_rev!(mut out, (400 + (sym - 144)).to_u64, 9)
  elsif sym <= 279
    # 7 bits: 0000000 (0) + (sym - 256)
    bw.write_bits_rev!(mut out, (sym - 256).to_u64, 7)
  else
    # 8 bits: 11000000 (192) + (sym - 280)
    bw.write_bits_rev!(mut out, (192 + (sym - 280)).to_u64, 8)
  end
end

# RFC 1951 length code tables (lengths 3..258 -> sym 257..285)
def comp_deflate_write_length!(mut bw: CompBitWriter, mut out: Array[UInt8], length: Int64)
  if length <= 10
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 254 + length)
  elsif length <= 18
    off = length - 11
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 265 + (off / 2))
    bw.write_bits!(mut out, (off % 2).to_u64, 1)
  elsif length <= 34
    off = length - 19
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 269 + (off / 4))
    bw.write_bits!(mut out, (off % 4).to_u64, 2)
  elsif length <= 66
    off = length - 35
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 273 + (off / 8))
    bw.write_bits!(mut out, (off % 8).to_u64, 3)
  elsif length <= 130
    off = length - 67
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 277 + (off / 16))
    bw.write_bits!(mut out, (off % 16).to_u64, 4)
  elsif length <= 257
    off = length - 131
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 281 + (off / 32))
    bw.write_bits!(mut out, (off % 32).to_u64, 5)
  else
    comp_deflate_write_fixed_litlen!(mut bw, mut out, 285)
  end
end

# RFC 1951 distance code (dist 1..32768 -> 5-bit MSB-first code + extra bits)
def comp_deflate_write_dist!(mut bw: CompBitWriter, mut out: Array[UInt8], dist: Int64)
  if dist <= 4
    bw.write_bits_rev!(mut out, (dist - 1).to_u64, 5)
    return
  end
  # Find code bucket: base_d = 1 + (2 | bit) << (eb - 1)
  code = 4
  base_d = 5
  eb = 1
  while code < 30
    span = 1 << eb
    if dist < base_d + span
      bw.write_bits_rev!(mut out, code.to_u64, 5)
      bw.write_bits!(mut out, (dist - base_d).to_u64, eb)
      return
    end
    base_d += span
    code += 1
    if dist < base_d + span
      bw.write_bits_rev!(mut out, code.to_u64, 5)
      bw.write_bits!(mut out, (dist - base_d).to_u64, eb)
      return
    end
    base_d += span
    code += 1
    eb += 1
  end
end

# Decode one fixed-Huffman lit/len symbol (0..287) from bitstream
def comp_deflate_read_fixed_litlen!(mut br: CompBitReader, src: Array[UInt8]) -> Result[Int64, String]
  # Read 7 bits MSB-first
  code = 0
  i = 0
  while i < 7
    b = try br.read_bit!(src)
    code = (code * 2) + b
    i += 1
  end
  # 7-bit codes: 0000000..0010111 (0..23) -> 256..279
  if code <= 23
    return Ok(256 + code)
  end
  # Read 8th bit
  b8 = try br.read_bit!(src)
  code = (code * 2) + b8
  # 8-bit codes: 00110000..10111111 (48..191) -> 0..143
  if code >= 48 && code <= 191
    return Ok(code - 48)
  end
  # 8-bit codes: 11000000..11000111 (192..199) -> 280..287
  if code >= 192 && code <= 199
    return Ok(280 + (code - 192))
  end
  # Read 9th bit: 110010000..111111111 (400..511) -> 144..255
  b9 = try br.read_bit!(src)
  code = (code * 2) + b9
  if code >= 400 && code <= 511
    return Ok(144 + (code - 400))
  end
  Err("invalid DEFLATE fixed Huffman code")
end

def comp_deflate_length_from_sym!(mut br: CompBitReader, src: Array[UInt8], sym: Int64) -> Result[Int64, String]
  return Err("invalid DEFLATE length symbol") if sym < 257 || sym > 285
  return Ok(258) if sym == 285
  if sym <= 264
    return Ok(sym - 254)
  end
  grp = sym - 265
  eb = (grp / 4) + 1
  sub = grp % 4
  base_len = if eb == 1
    11 + sub * 2
  elsif eb == 2
    19 + sub * 4
  elsif eb == 3
    35 + sub * 8
  elsif eb == 4
    67 + sub * 16
  else
    131 + sub * 32
  end
  extra = try br.read_bits!(src, eb)
  Ok(base_len + extra.to_i64)
end

def comp_deflate_dist_from_code!(mut br: CompBitReader, src: Array[UInt8], code: Int64) -> Result[Int64, String]
  return Err("invalid DEFLATE distance code") if code < 0 || code > 29
  return Ok(code + 1) if code <= 3
  eb = (code - 2) / 2
  half = code % 2
  base_d = (2 + half) * (1 << eb) + 1
  extra = try br.read_bits!(src, eb)
  Ok(base_d + extra.to_i64)
end

def comp_deflate_hash3(data: Array[UInt8], pos: Int64) -> Int64
  v = data[pos].to_u64 | (data[pos + 1].to_u64 << 8_u64) | (data[pos + 2].to_u64 << 16_u64)
  (((v * 2654435761_u64) >> 20_u64) & 4095_u64).to_i64
end

# Compress raw bytes into an RFC 1951 DEFLATE stream (fixed-Huffman LZ77)
pub def comp_deflate_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(n + 16)
  bw = CompBitWriter.create
  # BFINAL = 1, BTYPE = 01 (fixed Huffman)
  bw.write_bits!(mut out, 1_u64, 1)
  bw.write_bits!(mut out, 1_u64, 2)

  htable = Array[Int64].with_capacity(4096)
  hi = 0
  while hi < 4096
    htable.push!(-1)
    hi += 1
  end
  pos = 0
  while pos < n
    matched = false
    if pos + 2 < n
      h = comp_deflate_hash3(data, pos)
      cand = htable[h]
      htable[h] = pos
      if cand >= 0 && (pos - cand) > 0 && (pos - cand) <= 32768 &&
        data[cand] == data[pos] && data[cand + 1] == data[pos + 1] && data[cand + 2] == data[pos + 2]
        mlen = 3
        max_m = if n - pos < 258 then n - pos else 258 end
        while mlen < max_m && data[cand + mlen] == data[pos + mlen]
          mlen += 1
        end
        comp_deflate_write_length!(mut bw, mut out, mlen)
        comp_deflate_write_dist!(mut bw, mut out, pos - cand)
        pos += mlen
        matched = true
      end
    end
    if !matched
      comp_deflate_write_fixed_litlen!(mut bw, mut out, data[pos].to_i64)
      pos += 1
    end
  end

  # End-of-block symbol (256)
  comp_deflate_write_fixed_litlen!(mut bw, mut out, 256)
  bw.flush_to_byte!(mut out)
  out
end

# Emit RFC 1951 DEFLATE stored blocks (BTYPE=00)
pub def comp_deflate_store(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(n + 16)
  if n == 0
    out.push!(1_u8)
    out.push!(0_u8)
    out.push!(0_u8)
    out.push!(255_u8)
    out.push!(255_u8)
    return out
  end
  pos = 0
  while pos < n
    rem = n - pos
    chunk = if rem > 65535 then 65535 else rem end
    is_final = pos + chunk >= n
    out.push!(if is_final then 1_u8 else 0_u8 end)
    out.push!((chunk & 255).to_u8)
    out.push!(((chunk >> 8) & 255).to_u8)
    nlen = 65535 - chunk
    out.push!((nlen & 255).to_u8)
    out.push!(((nlen >> 8) & 255).to_u8)
    k = 0
    while k < chunk
      out.push!(data[pos + k])
      k += 1
    end
    pos += chunk
  end
  out
end

# Decompress RFC 1951 DEFLATE stream starting at `start_off` into `out`, returning end byte position
def comp_deflate_decompress_into!(mut out: Array[UInt8], src: Array[UInt8], start_off: Int64, max_out: Int64) -> Result[Int64, String]
  return Err("max_out must be non-negative") if max_out < 0
  br = CompBitReader.create(start_off)

  while true
    bfinal = try br.read_bit!(src)
    btype = (try br.read_bits!(src, 2)).to_i64

    if btype == 0
      # Stored block
      br.align_byte!
      lo = (try br.read_aligned_byte!(src)).to_i64
      hi = (try br.read_aligned_byte!(src)).to_i64
      nlo = (try br.read_aligned_byte!(src)).to_i64
      nhi = (try br.read_aligned_byte!(src)).to_i64
      blen = lo + hi * 256
      bnlen = nlo + nhi * 256
      return Err("corrupt DEFLATE stored block LEN/NLEN mismatch") if !comp_deflate_nlen_valid?(blen, bnlen)
      return Err("DEFLATE output exceeds max_out") if out.size.to_int + blen > max_out
      k = 0
      while k < blen
        b = try br.read_aligned_byte!(src)
        out.push!(b)
        k += 1
      end
    elsif btype == 1
      # Fixed Huffman block
      while true
        sym = try comp_deflate_read_fixed_litlen!(mut br, src)
        if sym < 256
          return Err("DEFLATE output exceeds max_out") if out.size.to_int + 1 > max_out
          out.push!(sym.to_u8)
        elsif sym == 256
          break
        else
          mlen = try comp_deflate_length_from_sym!(mut br, src, sym)
          # 5-bit distance code MSB-first
          dcode = 0
          di = 0
          while di < 5
            db = try br.read_bit!(src)
            dcode = (dcode * 2) + db
            di += 1
          end
          dist = try comp_deflate_dist_from_code!(mut br, src, dcode)
          return Err("DEFLATE distance out of bounds") if dist > out.size.to_int
          return Err("DEFLATE output exceeds max_out") if out.size.to_int + mlen > max_out
          m = 0
          while m < mlen
            src_idx = out.size.to_int - dist
            out.push!(out[src_idx])
            m += 1
          end
        end
      end
    elsif btype == 2
      return Err("dynamic Huffman DEFLATE blocks not supported by pure codec")
    else
      return Err("invalid DEFLATE block type 3")
    end

    break if bfinal == 1
  end

  br.align_byte!
  Ok(br.consumed_bytes)
end

pub def comp_deflate_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], String]
  out = Array[UInt8].new
  _end = try comp_deflate_decompress_into!(mut out, src, 0, max_out)
  Ok(out)
end

# ---------------------------------------------------------------------------
# 4. RFC 1952 Gzip Framing (Header + DEFLATE + CRC32 + ISIZE)
# ---------------------------------------------------------------------------

def comp_push_le_u32!(mut out: Array[UInt8], v: UInt32)
  u = v.to_u64
  out.push!((u & 255_u64).to_u8)
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
  out.push!(((u >> 16_u64) & 255_u64).to_u8)
  out.push!(((u >> 24_u64) & 255_u64).to_u8)
end

def comp_read_le_u32(data: Array[UInt8], off: Int64) -> UInt32
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  (b0 | (b1 << 8_u64) | (b2 << 16_u64) | (b3 << 24_u64)).to_u32
end

def comp_push_be_u32!(mut out: Array[UInt8], v: UInt32)
  u = v.to_u64
  out.push!(((u >> 24_u64) & 255_u64).to_u8)
  out.push!(((u >> 16_u64) & 255_u64).to_u8)
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
  out.push!((u & 255_u64).to_u8)
end

def comp_read_be_u32(data: Array[UInt8], off: Int64) -> UInt32
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  ((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32
end

pub def comp_gzip_compress(data: Array[UInt8]) -> Array[UInt8]
  deflated = comp_deflate_compress(data)
  out = Array[UInt8].with_capacity(deflated.size.to_int + 18)
  # 10-byte RFC 1952 header: ID1=0x1f, ID2=0x8b, CM=8, FLG=0, MTIME=0, XFL=0, OS=255
  out.push!(31_u8)
  out.push!(139_u8)
  out.push!(8_u8)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(255_u8)

  i = 0
  dn = deflated.size.to_int
  while i < dn
    out.push!(deflated[i])
    i += 1
  end

  # 8-byte trailer: CRC32 (LE) + ISIZE (LE)
  crc = comp_crc32_arr(data)
  comp_push_le_u32!(mut out, crc)
  comp_push_le_u32!(mut out, (data.size & 0xFFFFFFFF_u64).to_u32)
  out
end

pub def comp_gzip_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], String]
  n = src.size.to_int
  return Err("gzip input too short") if n < 18
  if !comp_gzip_magic_valid?(src[0].to_i64, src[1].to_i64, src[2].to_i64)
    return Err("invalid gzip header magic or compression method")
  end
  flg = src[3].to_i64
  pos = 10
  # FEXTRA (bit 2)
  if (flg & 4) != 0
    return Err("truncated gzip FEXTRA") if pos + 2 > n
    xlen = src[pos].to_i64 + src[pos + 1].to_i64 * 256
    pos += 2 + xlen
    return Err("truncated gzip FEXTRA body") if pos > n
  end
  # FNAME (bit 3)
  if (flg & 8) != 0
    while pos < n && src[pos] != 0_u8
      pos += 1
    end
    return Err("unterminated gzip FNAME") if pos >= n
    pos += 1
  end
  # FCOMMENT (bit 4)
  if (flg & 16) != 0
    while pos < n && src[pos] != 0_u8
      pos += 1
    end
    return Err("unterminated gzip FCOMMENT") if pos >= n
    pos += 1
  end
  # FHCRC (bit 1)
  if (flg & 2) != 0
    pos += 2
    return Err("truncated gzip FHCRC") if pos > n
  end

  out = Array[UInt8].new
  end_pos = try comp_deflate_decompress_into!(mut out, src, pos, max_out)
  return Err("truncated gzip trailer") if end_pos + 8 > n

  expected_crc = comp_read_le_u32(src, end_pos)
  expected_isize = comp_read_le_u32(src, end_pos + 4)
  actual_crc = comp_crc32_arr(out)
  actual_isize = (out.size & 0xFFFFFFFF_u64).to_u32

  return Err("gzip CRC32 mismatch") if actual_crc != expected_crc
  return Err("gzip ISIZE mismatch") if actual_isize != expected_isize
  Ok(out)
end

# ---------------------------------------------------------------------------
# 5. RFC 1950 Zlib Framing (CMF/FLG + DEFLATE + Adler32)
# ---------------------------------------------------------------------------

pub def comp_zlib_compress(data: Array[UInt8]) -> Array[UInt8]
  deflated = comp_deflate_compress(data)
  out = Array[UInt8].with_capacity(deflated.size.to_int + 6)
  # CMF = 0x78 (DEFLATE, 32K window), FLG = 0x9C -> (0x789C % 31) == 0
  out.push!(0x78_u8)
  out.push!(0x9C_u8)

  i = 0
  dn = deflated.size.to_int
  while i < dn
    out.push!(deflated[i])
    i += 1
  end

  adler = comp_adler32_arr(data)
  comp_push_be_u32!(mut out, adler)
  out
end

pub def comp_zlib_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], String]
  n = src.size.to_int
  return Err("zlib input too short") if n < 6
  cmf = src[0].to_i64
  flg = src[1].to_i64
  return Err("invalid zlib header CMF/FLG") if !comp_zlib_header_valid?(cmf, flg)
  return Err("zlib preset dictionary (FDICT) not supported") if (flg & 32) != 0

  out = Array[UInt8].new
  end_pos = try comp_deflate_decompress_into!(mut out, src, 2, max_out)
  return Err("truncated zlib Adler32 trailer") if end_pos + 4 > n

  expected_adler = comp_read_be_u32(src, end_pos)
  actual_adler = comp_adler32_arr(out)
  return Err("zlib Adler32 checksum mismatch") if actual_adler != expected_adler
  Ok(out)
end
