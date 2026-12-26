# Demantoid Standard Library — Compression & Archive Suite (ZIP, TAR, TAR.GZ, Bzip2, TAR.BZ2, Zstd, TAR.ZST)
# 100% pure Demantoid with zero external C library dependencies:
#   - PackBits-style RLE codec (`rle_compress`, `rle_decompress`)
#   - LZ4 block codec (`lz4_compress`, `lz4_decompress`)
#   - RFC 1951 DEFLATE: stored blocks (btype=0), fixed Huffman (btype=1), AND full canonical Dynamic Huffman (btype=2)
#   - RFC 1952 Gzip framing with zero-copy CRC32 (`checksum.crc32_ieee(data.as_bytes)`)
#   - RFC 1950 Zlib framing with zero-copy Adler32 (`checksum.adler32(data.as_bytes)`)
#   - POSIX ustar TAR, TAR.GZ, TAR.BZ2/TAR.BZ, TAR.ZST archives (zip-slip hardened + formally verified alignment)
#   - PKZIP (APPNOTE 6.3) ZIP archives (STORE + DEFLATE, UTF-8, CRC32, zip-slip & zip-bomb hardened)
#   - Bzip2 (.bz2) full BWT + MTF + RLE + Canonical Huffman codec (GNU bzip2 compatible)
#   - RFC 8878 Zstandard (.zst) frame/block codec with XXH64 checksums, FSE, and Huffman (zstd CLI compatible)

module StdIoCompress

import std.error
import std.core.checksum

# ============================================================
# 1. Formally Verified Compression Bounds & TAR Alignment Kernels
# ============================================================

pub verified total def lz4_compress_bound(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= n && res >= 16

  n + (n / 255) + 16
end

pub verified total def deflate_stored_blocks(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 1

  if n == 0
    1
  else
    (n + 65534) / 65535
  end
end

pub verified total def tar_pad_size(size: Int64) -> res: Int64
  requires size >= 0 && size <= 1000000000000
  ensures  res >= 0 && res < 512 && ((size + res) % 512) == 0

  if (size % 512) == 0
    0
  else
    512 - (size % 512)
  end
end

pub verified total def tar_aligned_size(size: Int64) -> res: Int64
  requires size >= 0 && size <= 1000000000000
  ensures  res >= size && (res % 512) == 0 && res < size + 512

  if (size % 512) == 0
    size
  else
    size + (512 - (size % 512))
  end
end

pub verified total def zip_local_header_len(name_len: Int64, extra_len: Int64) -> res: Int64
  requires name_len >= 0 && name_len <= 65535
  requires extra_len >= 0 && extra_len <= 65535
  ensures  res >= 30 && res == 30 + name_len + extra_len

  30 + name_len + extra_len
end

pub verified total def bzip2_block_limit(level: Int64) -> res: Int64
  requires level >= 1 && level <= 9
  ensures  res >= 100000 && res <= 900000 && (res % 100000) == 0

  level * 100000
end

pub verified total def zstd_block_header_size(block_len: Int64) -> res: Int64
  requires block_len >= 0 && block_len <= 131072
  ensures  res >= 3 && res <= 131075

  3 + block_len
end

# ============================================================
# 2. PackBits-Style RLE Codec
# ============================================================

pub def rle_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity((n + 8).to_size)
  i = 0
  while i < n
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

pub def rle_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  n = src.size.to_int
  out = Array[UInt8].new
  i = 0
  while i < n
    ctrl = src[i].to_i64
    i += 1
    if ctrl < 128
      lit_len = ctrl + 1
      return Err(IoError.unexpected_eof("truncated RLE literal run")) if lit_len > n - i
      return Err(IoError.invalid("RLE output exceeds max_out")) if lit_len > max_out - out.size.to_int
      k = 0
      while k < lit_len
        out.push!(src[i + k])
        k += 1
      end
      i += lit_len
    else
      run_len = ctrl - 128 + 3
      return Err(IoError.unexpected_eof("truncated RLE repeat byte")) if i >= n
      return Err(IoError.invalid("RLE output exceeds max_out")) if run_len > max_out - out.size.to_int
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

# ============================================================
# 3. LZ4 Block Codec
# ============================================================

def lz4_hash4(data: Array[UInt8], pos: Int64) -> Int64
  v = data[pos].to_u64 | (data[pos + 1].to_u64 << 8_u64) | (data[pos + 2].to_u64 << 16_u64) | (data[pos + 3].to_u64 << 24_u64)
  (((v * 2654435761_u64) >> 20_u64) & 4095_u64).to_i64
end

def lz4_push_len!(mut out: Array[UInt8], extra: Int64)
  rem = extra
  while rem >= 255
    out.push!(255_u8)
    rem -= 255
  end
  out.push!(rem.to_u8)
end

pub def lz4_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity((n + 16).to_size)
  return out if n == 0

  htable = Array[Int64].with_capacity(4096_u64)
  hi = 0
  while hi < 4096
    htable.push!(-1)
    hi += 1
  end

  anchor = 0
  pos = 0
  mflimit = n - 12
  match_limit = n - 5

  while pos <= mflimit
    h = lz4_hash4(data, pos)
    cand = htable[h]
    htable[h] = pos

    if cand >= 0 && (pos - cand) > 0 && (pos - cand) <= 65535 &&
      data[cand] == data[pos] && data[cand + 1] == data[pos + 1] &&
      data[cand + 2] == data[pos + 2] && data[cand + 3] == data[pos + 3]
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
        lz4_push_len!(mut out, lit_len - 15)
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
        lz4_push_len!(mut out, match_extra - 15)
      end

      pos += mlen
      anchor = pos
    else
      pos += 1
    end
  end

  last_lits = n - anchor
  lit_tok = if last_lits >= 15 then 15 else last_lits end
  out.push!((lit_tok * 16).to_u8)
  if last_lits >= 15
    lz4_push_len!(mut out, last_lits - 15)
  end
  k = anchor
  while k < n
    out.push!(data[k])
    k += 1
  end

  out
end

pub def lz4_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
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
        return Err(IoError.unexpected_eof("truncated LZ4 literal length")) if i >= n
        extra = src[i].to_i64
        i += 1
        return Err(IoError.invalid("LZ4 literal length overflow")) if extra > max_out - lit_len
        lit_len += extra
        break if extra != 255
      end
    end

    return Err(IoError.unexpected_eof("truncated LZ4 literals")) if lit_len > n - i
    return Err(IoError.invalid("LZ4 output exceeds max_out")) if lit_len > max_out - out.size.to_int
    k = 0
    while k < lit_len
      out.push!(src[i + k])
      k += 1
    end
    i += lit_len

    break if i == n

    return Err(IoError.unexpected_eof("truncated LZ4 match offset")) if n - i < 2
    offset = src[i].to_i64 + (src[i + 1].to_i64 * 256)
    i += 2
    return Err(IoError.invalid("invalid LZ4 offset 0")) if offset == 0
    cur_out = out.size.to_int
    return Err(IoError.invalid("LZ4 match offset out of bounds")) if offset > cur_out

    mlen = match_len_base + 4
    if match_len_base == 15
      while true
        return Err(IoError.unexpected_eof("truncated LZ4 match length")) if i >= n
        extra = src[i].to_i64
        i += 1
        return Err(IoError.invalid("LZ4 match length overflow")) if extra > max_out - mlen
        mlen += extra
        break if extra != 255
      end
    end

    return Err(IoError.invalid("LZ4 output exceeds max_out")) if mlen > max_out - out.size.to_int
    m = 0
    while m < mlen
      src_idx = out.size.to_int - offset
      out.push!(out[src_idx])
      m += 1
    end
  end

  Ok(out)
end

# ============================================================
# 4. RFC 1951 DEFLATE (Stored + Fixed Huffman + Full Dynamic Huffman)
# ============================================================

struct BitWriter
  bit_buf: UInt64
  bit_count: Int64
end

impl BitWriter
  def create -> BitWriter
    BitWriter.new(bit_buf: 0_u64, bit_count: 0)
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

struct BitReader
  byte_pos: Int64
  bit_buf: UInt64
  bit_count: Int64
end

impl BitReader
  def create(start: Int64) -> BitReader
    BitReader.new(byte_pos: start, bit_buf: 0_u64, bit_count: 0)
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

  def read_bits!(src: Array[UInt8], nbits: Int64) -> Result[UInt64, IoError]
    return Ok(0_u64) if nbits == 0
    return Err(IoError.unexpected_eof("unexpected EOF in DEFLATE bitstream")) if !ensure_bits!(src, nbits)
    mask = (1_u64 << nbits.to_u64) - 1_u64
    val = @bit_buf & mask
    @bit_buf = @bit_buf >> nbits.to_u64
    @bit_count -= nbits
    Ok(val)
  end

  def read_bit!(src: Array[UInt8]) -> Result[Int64, IoError]
    return Err(IoError.unexpected_eof("unexpected EOF in DEFLATE bitstream")) if !ensure_bits!(src, 1)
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

  def read_aligned_byte!(src: Array[UInt8]) -> Result[UInt8, IoError]
    if @bit_count >= 8
      b = (@bit_buf & 255_u64).to_u8
      @bit_buf = @bit_buf >> 8_u64
      @bit_count -= 8
      return Ok(b)
    end
    return Err(IoError.unexpected_eof("unexpected EOF reading DEFLATE byte")) if @byte_pos >= src.size.to_int
    b = src[@byte_pos]
    @byte_pos += 1
    Ok(b)
  end

  def consumed_bytes -> Int64
    @byte_pos - (@bit_count / 8)
  end
end

# Canonical Huffman Decoding Table (RFC 1951 §3.2.2)
struct HuffTable
  counts: FixedArray[Int64, 16]
  first_code: FixedArray[Int64, 16]
  first_sym: FixedArray[Int64, 16]
  symbols: Array[Int64]
  max_bits: Int64
end

def build_huff_table(lengths: Array[Int64], num_syms: Int64) -> Result[HuffTable, IoError]
  counts: FixedArray[Int64, 16] = FixedArray.filled(0)
  max_b = 0
  total_syms = 0
  i = 0
  while i < num_syms
    l = lengths[i]
    if l < 0 || l > 15
      return Err(IoError.invalid("invalid Huffman code length"))
    end
    if l > 0
      counts[l.to_size] = counts[l.to_size] + 1
      total_syms += 1
      if l > max_b
        max_b = l
      end
    end
    i += 1
  end

  # Verify tree is not oversubscribed
  left = 1
  b = 1
  while b <= 15
    left = left * 2 - counts[b.to_size]
    if left < 0
      return Err(IoError.invalid("oversubscribed DEFLATE Huffman tree"))
    end
    b += 1
  end

  first_code: FixedArray[Int64, 16] = FixedArray.filled(0)
  first_sym: FixedArray[Int64, 16] = FixedArray.filled(0)
  offs: FixedArray[Int64, 16] = FixedArray.filled(0)

  code = 0
  sym_off = 0
  b = 1
  while b <= 15
    code = code * 2
    first_code[b.to_size] = code
    first_sym[b.to_size] = sym_off
    offs[b.to_size] = sym_off
    code += counts[b.to_size]
    sym_off += counts[b.to_size]
    b += 1
  end

  syms = Array[Int64].with_capacity(total_syms.to_size)
  si = 0
  while si < total_syms
    syms.push!(0)
    si += 1
  end

  i = 0
  while i < num_syms
    l = lengths[i]
    if l > 0
      idx = offs[l.to_size]
      syms[idx] = i
      offs[l.to_size] = idx + 1
    end
    i += 1
  end

  Ok(HuffTable.new(
    counts: counts,
    first_code: first_code,
    first_sym: first_sym,
    symbols: take syms,
    max_bits: max_b
  ))
end

impl HuffTable
  def decode!(mut br: BitReader, src: Array[UInt8]) -> Result[Int64, IoError]
    return Err(IoError.invalid("empty DEFLATE Huffman table")) if @max_bits == 0
    code = 0
    len = 1
    while len <= @max_bits
      bit = try br.read_bit!(src)
      code = (code * 2) + bit
      cnt = @counts[len.to_size]
      if cnt > 0
        diff = code - @first_code[len.to_size]
        if diff >= 0 && diff < cnt
          return Ok(@symbols[@first_sym[len.to_size] + diff])
        end
      end
      len += 1
    end
    Err(IoError.invalid("invalid DEFLATE dynamic Huffman code"))
  end
end

# Fixed Huffman encoder helpers
def deflate_write_fixed_litlen!(mut bw: BitWriter, mut out: Array[UInt8], sym: Int64)
  if sym <= 143
    bw.write_bits_rev!(mut out, (48 + sym).to_u64, 8)
  elsif sym <= 255
    bw.write_bits_rev!(mut out, (400 + (sym - 144)).to_u64, 9)
  elsif sym <= 279
    bw.write_bits_rev!(mut out, (sym - 256).to_u64, 7)
  else
    bw.write_bits_rev!(mut out, (192 + (sym - 280)).to_u64, 8)
  end
end

def deflate_write_length!(mut bw: BitWriter, mut out: Array[UInt8], length: Int64)
  if length <= 10
    deflate_write_fixed_litlen!(mut bw, mut out, 254 + length)
  elsif length <= 18
    off = length - 11
    deflate_write_fixed_litlen!(mut bw, mut out, 265 + (off / 2))
    bw.write_bits!(mut out, (off % 2).to_u64, 1)
  elsif length <= 34
    off = length - 19
    deflate_write_fixed_litlen!(mut bw, mut out, 269 + (off / 4))
    bw.write_bits!(mut out, (off % 4).to_u64, 2)
  elsif length <= 66
    off = length - 35
    deflate_write_fixed_litlen!(mut bw, mut out, 273 + (off / 8))
    bw.write_bits!(mut out, (off % 8).to_u64, 3)
  elsif length <= 130
    off = length - 67
    deflate_write_fixed_litlen!(mut bw, mut out, 277 + (off / 16))
    bw.write_bits!(mut out, (off % 16).to_u64, 4)
  elsif length <= 257
    off = length - 131
    deflate_write_fixed_litlen!(mut bw, mut out, 281 + (off / 32))
    bw.write_bits!(mut out, (off % 32).to_u64, 5)
  else
    deflate_write_fixed_litlen!(mut bw, mut out, 285)
  end
end

def deflate_write_dist!(mut bw: BitWriter, mut out: Array[UInt8], dist: Int64)
  if dist <= 4
    bw.write_bits_rev!(mut out, (dist - 1).to_u64, 5)
    return
  end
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

def deflate_read_fixed_litlen!(mut br: BitReader, src: Array[UInt8]) -> Result[Int64, IoError]
  code = 0
  i = 0
  while i < 7
    b = try br.read_bit!(src)
    code = (code * 2) + b
    i += 1
  end
  if code <= 23
    return Ok(256 + code)
  end
  b8 = try br.read_bit!(src)
  code = (code * 2) + b8
  if code >= 48 && code <= 191
    return Ok(code - 48)
  end
  if code >= 192 && code <= 199
    return Ok(280 + (code - 192))
  end
  b9 = try br.read_bit!(src)
  code = (code * 2) + b9
  if code >= 400 && code <= 511
    return Ok(144 + (code - 400))
  end
  Err(IoError.invalid("invalid DEFLATE fixed Huffman code"))
end

def deflate_length_from_sym!(mut br: BitReader, src: Array[UInt8], sym: Int64) -> Result[Int64, IoError]
  return Err(IoError.invalid("invalid DEFLATE length symbol")) if sym < 257 || sym > 285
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

def deflate_dist_from_code!(mut br: BitReader, src: Array[UInt8], code: Int64) -> Result[Int64, IoError]
  return Err(IoError.invalid("invalid DEFLATE distance code")) if code < 0 || code > 29
  return Ok(code + 1) if code <= 3
  eb = (code - 2) / 2
  half = code % 2
  base_d = (2 + half) * (1 << eb) + 1
  extra = try br.read_bits!(src, eb)
  Ok(base_d + extra.to_i64)
end

def deflate_hash3(data: Array[UInt8], pos: Int64) -> Int64
  v = data[pos].to_u64 | (data[pos + 1].to_u64 << 8_u64) | (data[pos + 2].to_u64 << 16_u64)
  (((v * 2654435761_u64) >> 20_u64) & 4095_u64).to_i64
end

pub def deflate_compress(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity((n + 16).to_size)
  bw = BitWriter.create
  bw.write_bits!(mut out, 1_u64, 1)
  bw.write_bits!(mut out, 1_u64, 2)

  htable = Array[Int64].with_capacity(4096_u64)
  hi = 0
  while hi < 4096
    htable.push!(-1)
    hi += 1
  end
  pos = 0
  while pos < n
    matched = false
    if pos + 2 < n
      h = deflate_hash3(data, pos)
      cand = htable[h]
      htable[h] = pos
      if cand >= 0 && (pos - cand) > 0 && (pos - cand) <= 32768 &&
        data[cand] == data[pos] && data[cand + 1] == data[pos + 1] && data[cand + 2] == data[pos + 2]
        mlen = 3
        max_m = if n - pos < 258 then n - pos else 258 end
        while mlen < max_m && data[cand + mlen] == data[pos + mlen]
          mlen += 1
        end
        deflate_write_length!(mut bw, mut out, mlen)
        deflate_write_dist!(mut bw, mut out, pos - cand)
        pos += mlen
        matched = true
      end
    end
    if !matched
      deflate_write_fixed_litlen!(mut bw, mut out, data[pos].to_i64)
      pos += 1
    end
  end

  deflate_write_fixed_litlen!(mut bw, mut out, 256)
  bw.flush_to_byte!(mut out)
  out
end

pub def deflate_store(data: Array[UInt8]) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity((n + 16).to_size)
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

# RFC 1951 §3.2.7: Decode a Dynamic Huffman block (`btype == 2`)
def deflate_decode_dynamic_block!(mut br: BitReader, src: Array[UInt8], mut out: Array[UInt8], max_out: Int64) -> Result[Unit, IoError]
  hlit = (try br.read_bits!(src, 5)).to_i64 + 257
  hdist = (try br.read_bits!(src, 5)).to_i64 + 1
  hclen = (try br.read_bits!(src, 4)).to_i64 + 4

  return Err(IoError.invalid("invalid DEFLATE HLIT (> 286)")) if hlit > 286
  return Err(IoError.invalid("invalid DEFLATE HDIST (> 32)")) if hdist > 32

  # RFC 1951 §3.2.7 code-length alphabet permutation order
  order: FixedArray[Int64, 19] = FixedArray.filled(0)
  order[0]  = 16
  order[1]  = 17
  order[2]  = 18
  order[3]  = 0
  order[4]  = 8
  order[5]  = 7
  order[6]  = 9
  order[7]  = 6
  order[8]  = 10
  order[9]  = 5
  order[10] = 11
  order[11] = 4
  order[12] = 12
  order[13] = 3
  order[14] = 13
  order[15] = 2
  order[16] = 14
  order[17] = 1
  order[18] = 15

  cl_lens = Array[Int64].with_capacity(19_u64)
  ci = 0
  while ci < 19
    cl_lens.push!(0)
    ci += 1
  end

  ci = 0
  while ci < hclen
    v = (try br.read_bits!(src, 3)).to_i64
    cl_lens[order[ci.to_size]] = v
    ci += 1
  end

  cl_tbl = try build_huff_table(cl_lens, 19)

  total_codes = hlit + hdist
  all_lens = Array[Int64].with_capacity(total_codes.to_size)
  while all_lens.size.to_int < total_codes
    sym = try cl_tbl.decode!(mut br, src)
    if sym < 16
      all_lens.push!(sym)
    elsif sym == 16
      return Err(IoError.invalid("DEFLATE repeat code 16 with no previous length")) if all_lens.empty?
      prev = all_lens[all_lens.size.to_int - 1]
      rep = (try br.read_bits!(src, 2)).to_i64 + 3
      return Err(IoError.invalid("DEFLATE code-length repeat overflow")) if all_lens.size.to_int + rep > total_codes
      r = 0
      while r < rep
        all_lens.push!(prev)
        r += 1
      end
    elsif sym == 17
      rep = (try br.read_bits!(src, 3)).to_i64 + 3
      return Err(IoError.invalid("DEFLATE zero-length repeat overflow")) if all_lens.size.to_int + rep > total_codes
      r = 0
      while r < rep
        all_lens.push!(0)
        r += 1
      end
    elsif sym == 18
      rep = (try br.read_bits!(src, 7)).to_i64 + 11
      return Err(IoError.invalid("DEFLATE long zero-length repeat overflow")) if all_lens.size.to_int + rep > total_codes
      r = 0
      while r < rep
        all_lens.push!(0)
        r += 1
      end
    else
      return Err(IoError.invalid("invalid DEFLATE code-length symbol"))
    end
  end

  return Err(IoError.invalid("DEFLATE dynamic block missing EOB symbol 256")) if all_lens[256] == 0

  lit_lens = Array[Int64].with_capacity(hlit.to_size)
  li = 0
  while li < hlit
    lit_lens.push!(all_lens[li])
    li += 1
  end

  dist_lens = Array[Int64].with_capacity(hdist.to_size)
  di = 0
  while di < hdist
    dist_lens.push!(all_lens[hlit + di])
    di += 1
  end

  lit_tbl = try build_huff_table(lit_lens, hlit)
  dist_tbl = try build_huff_table(dist_lens, hdist)

  while true
    sym = try lit_tbl.decode!(mut br, src)
    if sym < 256
      return Err(IoError.invalid("DEFLATE output exceeds max_out")) if out.size.to_int + 1 > max_out
      out.push!(sym.to_u8)
    elsif sym == 256
      break
    else
      mlen = try deflate_length_from_sym!(mut br, src, sym)
      dcode = try dist_tbl.decode!(mut br, src)
      dist = try deflate_dist_from_code!(mut br, src, dcode)
      return Err(IoError.invalid("DEFLATE distance out of bounds")) if dist > out.size.to_int
      return Err(IoError.invalid("DEFLATE output exceeds max_out")) if out.size.to_int + mlen > max_out
      m = 0
      while m < mlen
        src_idx = out.size.to_int - dist
        out.push!(out[src_idx])
        m += 1
      end
    end
  end

  Ok(Unit)
end

def deflate_decompress_into!(mut out: Array[UInt8], src: Array[UInt8], start_off: Int64, max_out: Int64) -> Result[Int64, IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  br = BitReader.create(start_off)

  while true
    bfinal = try br.read_bit!(src)
    btype = (try br.read_bits!(src, 2)).to_i64

    if btype == 0
      br.align_byte!
      lo = (try br.read_aligned_byte!(src)).to_i64
      hi = (try br.read_aligned_byte!(src)).to_i64
      nlo = (try br.read_aligned_byte!(src)).to_i64
      nhi = (try br.read_aligned_byte!(src)).to_i64
      blen = lo + hi * 256
      bnlen = nlo + nhi * 256
      return Err(IoError.invalid("corrupt DEFLATE stored block LEN/NLEN mismatch")) if blen + bnlen != 65535
      return Err(IoError.invalid("DEFLATE output exceeds max_out")) if out.size.to_int + blen > max_out
      k = 0
      while k < blen
        b = try br.read_aligned_byte!(src)
        out.push!(b)
        k += 1
      end
    elsif btype == 1
      while true
        sym = try deflate_read_fixed_litlen!(mut br, src)
        if sym < 256
          return Err(IoError.invalid("DEFLATE output exceeds max_out")) if out.size.to_int + 1 > max_out
          out.push!(sym.to_u8)
        elsif sym == 256
          break
        else
          mlen = try deflate_length_from_sym!(mut br, src, sym)
          dcode = 0
          di = 0
          while di < 5
            db = try br.read_bit!(src)
            dcode = (dcode * 2) + db
            di += 1
          end
          dist = try deflate_dist_from_code!(mut br, src, dcode)
          return Err(IoError.invalid("DEFLATE distance out of bounds")) if dist > out.size.to_int
          return Err(IoError.invalid("DEFLATE output exceeds max_out")) if out.size.to_int + mlen > max_out
          m = 0
          while m < mlen
            src_idx = out.size.to_int - dist
            out.push!(out[src_idx])
            m += 1
          end
        end
      end
    elsif btype == 2
      try deflate_decode_dynamic_block!(mut br, src, mut out, max_out)
    else
      return Err(IoError.invalid("invalid DEFLATE block type 3"))
    end

    break if bfinal == 1
  end

  br.align_byte!
  Ok(br.consumed_bytes)
end

pub def deflate_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  out = Array[UInt8].new
  _end = try deflate_decompress_into!(mut out, src, 0, max_out)
  Ok(out)
end

# ============================================================
# 5. RFC 1952 Gzip & RFC 1950 Zlib (Zero-Copy Checksums)
# ============================================================

def push_le_u32!(mut out: Array[UInt8], v: UInt32)
  u = v.to_u64
  out.push!((u & 255_u64).to_u8)
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
  out.push!(((u >> 16_u64) & 255_u64).to_u8)
  out.push!(((u >> 24_u64) & 255_u64).to_u8)
end

def read_le_u32(data: Array[UInt8], off: Int64) -> UInt32
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  (b0 | (b1 << 8_u64) | (b2 << 16_u64) | (b3 << 24_u64)).to_u32
end

def push_be_u32!(mut out: Array[UInt8], v: UInt32)
  u = v.to_u64
  out.push!(((u >> 24_u64) & 255_u64).to_u8)
  out.push!(((u >> 16_u64) & 255_u64).to_u8)
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
  out.push!((u & 255_u64).to_u8)
end

def read_be_u32(data: Array[UInt8], off: Int64) -> UInt32
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  ((b0 << 24_u64) | (b1 << 16_u64) | (b2 << 8_u64) | b3).to_u32
end

pub def gzip_compress(data: Array[UInt8]) -> Array[UInt8]
  deflated = deflate_compress(data)
  out = Array[UInt8].with_capacity((deflated.size.to_int + 18).to_size)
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

  crc = checksum.crc32_ieee(data.as_bytes)
  push_le_u32!(mut out, crc)
  push_le_u32!(mut out, (data.size & 0xFFFFFFFF_u64).to_u32)
  out
end

pub def gzip_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  n = src.size.to_int
  return Err(IoError.unexpected_eof("gzip input too short")) if n < 18
  if src[0] != 31_u8 || src[1] != 139_u8 || src[2] != 8_u8
    return Err(IoError.invalid("invalid gzip header magic or compression method"))
  end
  flg = src[3].to_i64
  pos = 10
  # FEXTRA (bit 2)
  if (flg & 4) != 0
    return Err(IoError.unexpected_eof("truncated gzip FEXTRA")) if pos + 2 > n
    xlen = src[pos].to_i64 + src[pos + 1].to_i64 * 256
    pos += 2 + xlen
    return Err(IoError.unexpected_eof("truncated gzip FEXTRA body")) if pos > n
  end
  # FNAME (bit 3)
  if (flg & 8) != 0
    while pos < n && src[pos] != 0_u8
      pos += 1
    end
    return Err(IoError.unexpected_eof("unterminated gzip FNAME")) if pos >= n
    pos += 1
  end
  # FCOMMENT (bit 4)
  if (flg & 16) != 0
    while pos < n && src[pos] != 0_u8
      pos += 1
    end
    return Err(IoError.unexpected_eof("unterminated gzip FCOMMENT")) if pos >= n
    pos += 1
  end
  # FHCRC (bit 1)
  if (flg & 2) != 0
    pos += 2
    return Err(IoError.unexpected_eof("truncated gzip FHCRC")) if pos > n
  end

  out = Array[UInt8].new
  end_pos = try deflate_decompress_into!(mut out, src, pos, max_out)
  return Err(IoError.unexpected_eof("truncated gzip trailer")) if end_pos + 8 > n

  expected_crc = read_le_u32(src, end_pos)
  expected_isize = read_le_u32(src, end_pos + 4)
  actual_crc = checksum.crc32_ieee(out.as_bytes)
  actual_isize = (out.size & 0xFFFFFFFF_u64).to_u32

  return Err(IoError.invalid("gzip CRC32 mismatch")) if actual_crc != expected_crc
  return Err(IoError.invalid("gzip ISIZE mismatch")) if actual_isize != expected_isize
  Ok(out)
end

pub def zlib_compress(data: Array[UInt8]) -> Array[UInt8]
  deflated = deflate_compress(data)
  out = Array[UInt8].with_capacity((deflated.size.to_int + 6).to_size)
  out.push!(0x78_u8)
  out.push!(0x9C_u8)

  i = 0
  dn = deflated.size.to_int
  while i < dn
    out.push!(deflated[i])
    i += 1
  end

  adler = checksum.adler32(data.as_bytes)
  push_be_u32!(mut out, adler)
  out
end

pub def zlib_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  n = src.size.to_int
  return Err(IoError.unexpected_eof("zlib input too short")) if n < 6
  cmf = src[0].to_i64
  flg = src[1].to_i64
  if (cmf % 16) != 8 || (cmf / 16) > 7 || ((cmf * 256 + flg) % 31) != 0
    return Err(IoError.invalid("invalid zlib header CMF/FLG"))
  end
  return Err(IoError.unsupported("zlib preset dictionary (FDICT) not supported")) if (flg & 32) != 0

  out = Array[UInt8].new
  end_pos = try deflate_decompress_into!(mut out, src, 2, max_out)
  return Err(IoError.unexpected_eof("truncated zlib Adler32 trailer")) if end_pos + 4 > n

  expected_adler = read_be_u32(src, end_pos)
  actual_adler = checksum.adler32(out.as_bytes)
  return Err(IoError.invalid("zlib Adler32 checksum mismatch")) if actual_adler != expected_adler
  Ok(out)
end

# ============================================================
# 6. POSIX ustar TAR & TAR.GZ Archives (Zip-Slip Hardened)
# ============================================================

pub def tar_safe_path?(p: StrView) -> Bool
  len = p.size
  return false if len == 0 || len > 255
  first = p.byte_at(0)
  return false if first == 47_u8 || first == 92_u8
  if len >= 2 && p.byte_at(1) == 58_u8
    return false
  end

  seg_start = 0
  i = 0
  while i <= len
    at_end = i == len
    b = if at_end then 47_u8 else p.byte_at(i) end
    return false if !at_end && (b == 0_u8 || b == 92_u8)
    if b == 47_u8
      seg_len = i - seg_start
      if seg_len == 2 && p.byte_at(seg_start) == 46_u8 && p.byte_at(seg_start + 1) == 46_u8
        return false
      end
      seg_start = i + 1
    end
    i += 1
  end
  true
end

pub struct TarEntry
  name: String
  size: Int64
  mode: Int64
  mtime: Int64
  typeflag: UInt8
  data: Array[UInt8]
end

impl TarEntry
  pub def file(name: StrView, data: Array[UInt8]) -> TarEntry
    copy = data.as_bytes.to_array
    sz = copy.size.to_int
    TarEntry.new(name: name.to_string, size: sz, mode: 420, mtime: 0, typeflag: 48_u8, data: take copy)
  end

  pub def text_file(name: StrView, content: StrView) -> TarEntry
    arr = content.as_bytes.to_array
    n = arr.size.to_int
    TarEntry.new(name: name.to_string, size: n, mode: 420, mtime: 0, typeflag: 48_u8, data: take arr)
  end

  pub def dir(name: StrView) -> TarEntry
    empty = Array[UInt8].new
    TarEntry.new(name: name.to_string, size: 0, mode: 493, mtime: 0, typeflag: 53_u8, data: take empty)
  end

  pub def is_dir? -> Bool
    @typeflag == 53_u8
  end

  pub def data_as_string -> String
    n = @data.size.to_int
    return "" if n == 0
    buf = String.with_capacity(n)
    i = 0
    while i < n
      buf.push_byte!(@data[i])
      i += 1
    end
    buf
  end
end

def tar_write_str_field!(mut hdr: Array[UInt8], off: Int64, max_len: Int64, s: StrView)
  slen = s.size
  lim = if slen < max_len then slen else max_len end
  i = 0
  while i < lim
    hdr[off + i] = s.byte_at(i)
    i += 1
  end
end

def tar_write_octal!(mut hdr: Array[UInt8], off: Int64, width: Int64, val: Int64)
  digits = width - 1
  v = if val < 0 then 0 else val end
  i = digits - 1
  while i >= 0
    hdr[off + i] = (48 + (v % 8)).to_u8
    v = v / 8
    i -= 1
  end
  hdr[off + digits] = 0_u8
end

def tar_read_cstr(archive: Array[UInt8], off: Int64, max_len: Int64) -> String
  buf = String.with_capacity(max_len)
  i = 0
  while i < max_len
    b = archive[off + i]
    break if b == 0_u8
    buf.push_byte!(b)
    i += 1
  end
  buf
end

def tar_read_octal(archive: Array[UInt8], off: Int64, width: Int64) -> Result[Int64, IoError]
  i = 0
  while i < width && (archive[off + i] == 32_u8 || archive[off + i] == 0_u8)
    i += 1
  end
  val = 0
  while i < width
    b = archive[off + i]
    break if b == 0_u8 || b == 32_u8
    return Err(IoError.invalid("invalid octal digit in TAR header")) if b < 48_u8 || b > 55_u8
    val = (val * 8) + (b - 48_u8).to_i64
    i += 1
  end
  Ok(val)
end

def tar_block_is_zero?(archive: Array[UInt8], off: Int64) -> Bool
  i = 0
  while i < 512
    return false if archive[off + i] != 0_u8
    i += 1
  end
  true
end

def tar_verify_header_checksum(archive: Array[UInt8], off: Int64) -> Result[Unit, IoError]
  stored = try tar_read_octal(archive, off + 148, 8)
  sum = 0
  i = 0
  while i < 512
    if i >= 148 && i < 156
      sum += 32
    else
      sum += archive[off + i].to_i64
    end
    i += 1
  end
  if sum == stored
    Ok(Unit)
  else
    Err(IoError.invalid("TAR header checksum mismatch"))
  end
end

def tar_parse_entry_name(archive: Array[UInt8], off: Int64) -> String
  name = tar_read_cstr(archive, off, 100)
  prefix = tar_read_cstr(archive, off + 345, 155)
  if prefix.empty?
    name
  else
    buf = String.with_capacity(prefix.size + name.size + 2)
    buf << prefix
    buf.push_byte!(47_u8)
    buf << name
    buf
  end
end

pub def tar_pack(entries: Array[TarEntry]) -> Result[Array[UInt8], IoError]
  out = Array[UInt8].new
  n = entries.size.to_int
  idx = 0
  while idx < n
    if !tar_safe_path?(entries[idx].name)
      return Err(IoError.invalid("unsafe archive entry path rejected: #{entries[idx].name}"))
    end
    if entries[idx].name.size > 100
      return Err(IoError.invalid("TAR entry name exceeds 100-byte ustar name field"))
    end
    dlen = entries[idx].data.size.to_int
    return Err(IoError.invalid("TAR entry size mismatch")) if dlen != entries[idx].size && entries[idx].typeflag != 53_u8
    if dlen < 0 || dlen >= 8589934592
      return Err(IoError.invalid("TAR entry exceeds ustar 8 GiB octal size limit"))
    end

    hdr = Array[UInt8].with_capacity(512_u64)
    hi = 0
    while hi < 512
      hdr.push!(0_u8)
      hi += 1
    end
    tar_write_str_field!(mut hdr, 0, 100, entries[idx].name)
    tar_write_octal!(mut hdr, 100, 8, entries[idx].mode)
    tar_write_octal!(mut hdr, 108, 8, 0)
    tar_write_octal!(mut hdr, 116, 8, 0)
    tar_write_octal!(mut hdr, 124, 12, dlen)
    tar_write_octal!(mut hdr, 136, 12, entries[idx].mtime)

    ci = 148
    while ci < 156
      hdr[ci] = 32_u8
      ci += 1
    end

    hdr[156] = entries[idx].typeflag
    tar_write_str_field!(mut hdr, 257, 6, "ustar")
    hdr[262] = 0_u8
    hdr[263] = 48_u8
    hdr[264] = 48_u8

    chksum = 0
    k = 0
    while k < 512
      chksum += hdr[k].to_i64
      k += 1
    end
    tar_write_octal!(mut hdr, 148, 7, chksum)
    hdr[155] = 32_u8

    k = 0
    while k < 512
      out.push!(hdr[k])
      k += 1
    end

    k = 0
    while k < dlen
      out.push!(entries[idx].data[k])
      k += 1
    end
    pad = tar_pad_size(dlen)
    k = 0
    while k < pad
      out.push!(0_u8)
      k += 1
    end

    idx += 1
  end

  z = 0
  while z < 1024
    out.push!(0_u8)
    z += 1
  end

  Ok(out)
end

pub def tar_unpack(archive: Array[UInt8]) -> Result[Array[TarEntry], IoError]
  total = archive.size.to_int
  return Err(IoError.unexpected_eof("TAR archive shorter than 512 bytes")) if total < 512
  entries = Array[TarEntry].new
  off = 0
  while off + 512 <= total
    break if tar_block_is_zero?(archive, off)
    try tar_verify_header_checksum(archive, off)
    name = tar_parse_entry_name(archive, off)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in TAR entry: #{name}"))
    end
    mode = try tar_read_octal(archive, off + 100, 8)
    fsize = try tar_read_octal(archive, off + 124, 12)
    mtime = try tar_read_octal(archive, off + 136, 12)
    typeflag = archive[off + 156]
    # Security: only allow regular files ('0' / NUL) and directories ('5'); reject symlinks/hardlinks/devices
    if typeflag != 0_u8 && typeflag != 48_u8 && typeflag != 53_u8
      return Err(IoError.invalid("unsafe TAR entry typeflag rejected (symlinks/hardlinks/special files disallowed): #{name}"))
    end
    return Err(IoError.invalid("negative TAR entry size")) if fsize < 0
    aligned = tar_aligned_size(fsize)
    return Err(IoError.unexpected_eof("truncated TAR entry payload")) if off + 512 + aligned > total

    payload = Array[UInt8].with_capacity(fsize.to_size)
    k = 0
    while k < fsize
      payload.push!(archive[off + 512 + k])
      k += 1
    end
    entries.push!(TarEntry.new(name: name, size: fsize, mode: mode, mtime: mtime, typeflag: typeflag, data: take payload))
    off = off + 512 + aligned
  end
  Ok(entries)
end

pub def tar_list(archive: Array[UInt8]) -> Result[Array[String], IoError]
  total = archive.size.to_int
  return Err(IoError.unexpected_eof("TAR archive shorter than 512 bytes")) if total < 512
  names = Array[String].new
  off = 0
  while off + 512 <= total
    break if tar_block_is_zero?(archive, off)
    try tar_verify_header_checksum(archive, off)
    name = tar_parse_entry_name(archive, off)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in TAR entry: #{name}"))
    end
    fsize = try tar_read_octal(archive, off + 124, 12)
    return Err(IoError.invalid("negative TAR entry size")) if fsize < 0
    aligned = tar_aligned_size(fsize)
    return Err(IoError.unexpected_eof("truncated TAR entry payload")) if off + 512 + aligned > total
    names.push!(name)
    off = off + 512 + aligned
  end
  Ok(names)
end

pub def tar_extract_entry(archive: Array[UInt8], target_name: StrView) -> Result[TarEntry, IoError]
  return Err(IoError.invalid("unsafe target path rejected")) if !tar_safe_path?(target_name)
  total = archive.size.to_int
  return Err(IoError.unexpected_eof("TAR archive shorter than 512 bytes")) if total < 512
  off = 0
  while off + 512 <= total
    break if tar_block_is_zero?(archive, off)
    try tar_verify_header_checksum(archive, off)
    name = tar_parse_entry_name(archive, off)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in TAR entry: #{name}"))
    end
    mode = try tar_read_octal(archive, off + 100, 8)
    fsize = try tar_read_octal(archive, off + 124, 12)
    mtime = try tar_read_octal(archive, off + 136, 12)
    typeflag = archive[off + 156]
    # Security: only allow regular files ('0' / NUL) and directories ('5'); reject symlinks/hardlinks/devices
    if typeflag != 0_u8 && typeflag != 48_u8 && typeflag != 53_u8
      return Err(IoError.invalid("unsafe TAR entry typeflag rejected (symlinks/hardlinks/special files disallowed): #{name}"))
    end
    return Err(IoError.invalid("negative TAR entry size")) if fsize < 0
    aligned = tar_aligned_size(fsize)
    return Err(IoError.unexpected_eof("truncated TAR entry payload")) if off + 512 + aligned > total

    if name == target_name
      payload = Array[UInt8].with_capacity(fsize.to_size)
      k = 0
      while k < fsize
        payload.push!(archive[off + 512 + k])
        k += 1
      end
      return Ok(TarEntry.new(name: name, size: fsize, mode: mode, mtime: mtime, typeflag: typeflag, data: take payload))
    end
    off = off + 512 + aligned
  end
  Err(IoError.new_kind(IoErrorKind::NotFound, "TAR entry not found: #{target_name}"))
end

pub def targz_pack(entries: Array[TarEntry]) -> Result[Array[UInt8], IoError]
  tar = try tar_pack(entries)
  Ok(gzip_compress(tar))
end

pub def targz_unpack(archive: Array[UInt8], max_out: Int64) -> Result[Array[TarEntry], IoError]
  tar = try gzip_decompress(archive, max_out)
  tar_unpack(tar)
end

# ============================================================
# 7. PKZIP (APPNOTE 6.3) ZIP Archives (Zip-Slip & Zip-Bomb Hardened)
# ============================================================

def push_le_u16!(mut out: Array[UInt8], v: UInt16)
  u = v.to_u64
  out.push!((u & 255_u64).to_u8)
  out.push!(((u >> 8_u64) & 255_u64).to_u8)
end

def read_le_u16(data: Array[UInt8], off: Int64) -> UInt16
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  (b0 | (b1 << 8_u64)).to_u16
end

def push_le_u64!(mut out: Array[UInt8], v: UInt64)
  out.push!((v & 255_u64).to_u8)
  out.push!(((v >> 8_u64) & 255_u64).to_u8)
  out.push!(((v >> 16_u64) & 255_u64).to_u8)
  out.push!(((v >> 24_u64) & 255_u64).to_u8)
  out.push!(((v >> 32_u64) & 255_u64).to_u8)
  out.push!(((v >> 40_u64) & 255_u64).to_u8)
  out.push!(((v >> 48_u64) & 255_u64).to_u8)
  out.push!(((v >> 56_u64) & 255_u64).to_u8)
end

def read_le_u64(data: Array[UInt8], off: Int64) -> UInt64
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  b4 = data[off + 4].to_u64
  b5 = data[off + 5].to_u64
  b6 = data[off + 6].to_u64
  b7 = data[off + 7].to_u64
  b0 | (b1 << 8_u64) | (b2 << 16_u64) | (b3 << 24_u64) | (b4 << 32_u64) | (b5 << 40_u64) | (b6 << 48_u64) | (b7 << 56_u64)
end

pub struct ZipEntry
  name: String
  data: Array[UInt8]
  method: UInt16
  crc32: UInt32
  compressed_size: Int64
  uncompressed_size: Int64
  is_dir: Bool
end

impl ZipEntry
  pub def file(name: StrView, data: Array[UInt8]) -> ZipEntry
    copy = data.as_bytes.to_array
    sz = copy.size.to_int
    crc = checksum.crc32_ieee(copy.as_bytes)
    ZipEntry.new(
      name: name.to_string,
      data: take copy,
      method: 8_u16,
      crc32: crc,
      compressed_size: sz,
      uncompressed_size: sz,
      is_dir: false
    )
  end

  pub def stored_file(name: StrView, data: Array[UInt8]) -> ZipEntry
    copy = data.as_bytes.to_array
    sz = copy.size.to_int
    crc = checksum.crc32_ieee(copy.as_bytes)
    ZipEntry.new(
      name: name.to_string,
      data: take copy,
      method: 0_u16,
      crc32: crc,
      compressed_size: sz,
      uncompressed_size: sz,
      is_dir: false
    )
  end

  pub def text_file(name: StrView, content: StrView) -> ZipEntry
    arr = content.as_bytes.to_array
    sz = arr.size.to_int
    crc = checksum.crc32_ieee(arr.as_bytes)
    ZipEntry.new(
      name: name.to_string,
      data: take arr,
      method: 8_u16,
      crc32: crc,
      compressed_size: sz,
      uncompressed_size: sz,
      is_dir: false
    )
  end

  pub def dir(name: StrView) -> ZipEntry
    dir_name = if name.size > 0 && name.byte_at(name.size - 1) == 47_u8
      name.to_string
    else
      s = String.with_capacity(name.size + 1)
      s << name
      s.push_byte!(47_u8)
      s
    end
    empty = Array[UInt8].new
    ZipEntry.new(
      name: dir_name,
      data: take empty,
      method: 0_u16,
      crc32: 0_u32,
      compressed_size: 0,
      uncompressed_size: 0,
      is_dir: true
    )
  end

  pub def is_dir? -> Bool
    @is_dir
  end

  pub def data_as_string -> String
    n = @data.size.to_int
    return "" if n == 0
    buf = String.with_capacity(n)
    i = 0
    while i < n
      buf.push_byte!(@data[i])
      i += 1
    end
    buf
  end
end

struct ZipCdMeta
  name: String
  method: UInt16
  crc32: UInt32
  comp_size: UInt32
  uncomp_size: UInt32
  local_offset: UInt32
  is_dir: Bool
end

pub def zip_pack(entries: Array[ZipEntry]) -> Result[Array[UInt8], IoError]
  n = entries.size.to_int
  return Err(IoError.invalid("ZIP archive exceeds 65535 entries (ZIP64 not used)")) if n > 65535
  out = Array[UInt8].new
  cd_metas = Array[ZipCdMeta].with_capacity(n.to_size)

  idx = 0
  while idx < n
    name = entries[idx].name
    if !tar_safe_path?(name)
      return Err(IoError.invalid("unsafe ZIP entry path rejected: #{name}"))
    end
    name_len = name.size
    return Err(IoError.invalid("ZIP entry name exceeds 65535 bytes")) if name_len > 65535
    uncomp_len = entries[idx].data.size.to_int
    return Err(IoError.invalid("ZIP entry exceeds 4 GiB limit")) if uncomp_len > 4294967295

    crc = checksum.crc32_ieee(entries[idx].data.as_bytes)
    local_off = out.size.to_int
    return Err(IoError.invalid("ZIP archive exceeds 4 GiB offset limit")) if local_off > 4294967295

    use_method = 0_u16
    payload = Array[UInt8].new
    if entries[idx].is_dir || uncomp_len == 0 || entries[idx].method == 0_u16
      use_method = 0_u16
      k = 0
      while k < uncomp_len
        payload.push!(entries[idx].data[k])
        k += 1
      end
    else
      deflated = deflate_compress(entries[idx].data)
      if deflated.size.to_int < uncomp_len
        use_method = 8_u16
        payload = take deflated
      else
        use_method = 0_u16
        k = 0
        while k < uncomp_len
          payload.push!(entries[idx].data[k])
          k += 1
        end
      end
    end

    comp_len = payload.size.to_int
    # Local File Header (0x04034B50)
    push_le_u32!(mut out, 0x04034B50_u32)
    push_le_u16!(mut out, 20_u16)          # version needed: 2.0
    push_le_u16!(mut out, 0x0800_u16)      # UTF-8 filename flag
    push_le_u16!(mut out, use_method)      # compression method (0=store, 8=deflate)
    push_le_u16!(mut out, 0_u16)           # mod time
    push_le_u16!(mut out, 0x0021_u16)      # mod date (1980-01-01)
    push_le_u32!(mut out, crc)
    push_le_u32!(mut out, comp_len.to_u32)
    push_le_u32!(mut out, uncomp_len.to_u32)
    push_le_u16!(mut out, name_len.to_u16)
    push_le_u16!(mut out, 0_u16)           # extra field length

    k = 0
    while k < name_len
      out.push!(name.byte_at(k))
      k += 1
    end
    k = 0
    while k < comp_len
      out.push!(payload[k])
      k += 1
    end

    cd_metas.push!(ZipCdMeta.new(
      name: name.to_string,
      method: use_method,
      crc32: crc,
      comp_size: comp_len.to_u32,
      uncomp_size: uncomp_len.to_u32,
      local_offset: local_off.to_u32,
      is_dir: entries[idx].is_dir
    ))
    idx += 1
  end

  cd_offset = out.size.to_int
  return Err(IoError.invalid("ZIP central directory offset exceeds 4 GiB")) if cd_offset > 4294967295

  idx = 0
  while idx < n
    nm = cd_metas[idx].name
    nlen = nm.size
    # Central Directory File Header (0x02014B50)
    push_le_u32!(mut out, 0x02014B50_u32)
    push_le_u16!(mut out, 0x0314_u16)      # version made by: Unix (3), 2.0 (20)
    push_le_u16!(mut out, 20_u16)          # version needed: 2.0
    push_le_u16!(mut out, 0x0800_u16)      # UTF-8 flag
    push_le_u16!(mut out, cd_metas[idx].method)
    push_le_u16!(mut out, 0_u16)           # mod time
    push_le_u16!(mut out, 0x0021_u16)      # mod date
    push_le_u32!(mut out, cd_metas[idx].crc32)
    push_le_u32!(mut out, cd_metas[idx].comp_size)
    push_le_u32!(mut out, cd_metas[idx].uncomp_size)
    push_le_u16!(mut out, nlen.to_u16)
    push_le_u16!(mut out, 0_u16)           # extra len
    push_le_u16!(mut out, 0_u16)           # comment len
    push_le_u16!(mut out, 0_u16)           # disk number start
    push_le_u16!(mut out, 0_u16)           # internal file attrs
    ext_attr = if cd_metas[idx].is_dir then 0x41ED0010_u32 else 0x81A40000_u32 end
    push_le_u32!(mut out, ext_attr)
    push_le_u32!(mut out, cd_metas[idx].local_offset)
    k = 0
    while k < nlen
      out.push!(nm.byte_at(k))
      k += 1
    end
    idx += 1
  end

  cd_size = out.size.to_int - cd_offset
  # End of Central Directory Record (0x06054B50)
  push_le_u32!(mut out, 0x06054B50_u32)
  push_le_u16!(mut out, 0_u16)             # disk number
  push_le_u16!(mut out, 0_u16)             # disk with CD
  push_le_u16!(mut out, n.to_u16)          # entries on this disk
  push_le_u16!(mut out, n.to_u16)          # total entries
  push_le_u32!(mut out, cd_size.to_u32)
  push_le_u32!(mut out, cd_offset.to_u32)
  push_le_u16!(mut out, 0_u16)             # comment length

  Ok(out)
end

def zip_find_eocd(archive: Array[UInt8]) -> Result[Int64, IoError]
  total = archive.size.to_int
  return Err(IoError.unexpected_eof("ZIP archive shorter than 22 bytes")) if total < 22
  min_pos = total - 22 - 65535
  min_pos = 0 if min_pos < 0
  pos = total - 22
  while pos >= min_pos
    if read_le_u32(archive, pos) == 0x06054B50_u32
      comment_len = read_le_u16(archive, pos + 20).to_i64
      if pos + 22 + comment_len == total
        return Ok(pos)
      end
    end
    pos -= 1
  end
  Err(IoError.invalid("ZIP End of Central Directory signature not found"))
end

def zip_read_name(archive: Array[UInt8], off: Int64, len: Int64) -> String
  buf = String.with_capacity(len)
  i = 0
  while i < len
    buf.push_byte!(archive[off + i])
    i += 1
  end
  buf
end

pub def zip_list(archive: Array[UInt8]) -> Result[Array[String], IoError]
  total = archive.size.to_int
  eocd = try zip_find_eocd(archive)
  num_entries = read_le_u16(archive, eocd + 10).to_i64
  cd_size = read_le_u32(archive, eocd + 12).to_i64
  cd_off = read_le_u32(archive, eocd + 16).to_i64
  return Err(IoError.invalid("ZIP central directory out of bounds")) if cd_off < 0 || cd_off + cd_size > total

  names = Array[String].with_capacity(num_entries.to_size)
  pos = cd_off
  cd_end = cd_off + cd_size
  idx = 0
  while idx < num_entries
    return Err(IoError.unexpected_eof("truncated ZIP central directory header")) if pos + 46 > cd_end
    sig = read_le_u32(archive, pos)
    return Err(IoError.invalid("invalid ZIP central directory signature")) if sig != 0x02014B50_u32
    name_len = read_le_u16(archive, pos + 28).to_i64
    extra_len = read_le_u16(archive, pos + 30).to_i64
    comment_len = read_le_u16(archive, pos + 32).to_i64
    return Err(IoError.unexpected_eof("truncated ZIP central directory variable fields")) if pos + 46 + name_len + extra_len + comment_len > cd_end
    name = zip_read_name(archive, pos + 46, name_len)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in ZIP entry: #{name}"))
    end
    names.push!(name)
    pos = pos + 46 + name_len + extra_len + comment_len
    idx += 1
  end
  Ok(names)
end

def zip_decode_entry_at(
  archive: Array[UInt8],
  cd_pos: Int64,
  name: StrView,
  max_entry_out: Int64
) -> Result[ZipEntry, IoError]
  total = archive.size.to_int
  method = read_le_u16(archive, cd_pos + 10)
  crc_expected = read_le_u32(archive, cd_pos + 16)
  comp_size = read_le_u32(archive, cd_pos + 20).to_i64
  uncomp_size = read_le_u32(archive, cd_pos + 24).to_i64
  local_off = read_le_u32(archive, cd_pos + 42).to_i64

  return Err(IoError.invalid("ZIP entry exceeds max_out limit (zip-bomb protection)")) if uncomp_size > max_entry_out
  return Err(IoError.unexpected_eof("ZIP local header out of bounds")) if local_off < 0 || local_off + 30 > total
  lsig = read_le_u32(archive, local_off)
  return Err(IoError.invalid("invalid ZIP local file header signature")) if lsig != 0x04034B50_u32

  lname_len = read_le_u16(archive, local_off + 26).to_i64
  lextra_len = read_le_u16(archive, local_off + 28).to_i64
  data_off = local_off + zip_local_header_len(lname_len, lextra_len)
  return Err(IoError.unexpected_eof("ZIP compressed payload out of bounds")) if data_off + comp_size > total
  # Security: verify local header filename matches central directory filename (anti-parser-differential)
  lname = zip_read_name(archive, local_off + 30, lname_len)
  return Err(IoError.invalid("ZIP local/central directory filename mismatch")) if lname != name

  is_dir = name.size > 0 && name.byte_at(name.size - 1) == 47_u8
  out = Array[UInt8].new
  if method == 0_u16
    return Err(IoError.invalid("ZIP STORE entry size mismatch")) if comp_size != uncomp_size
    out = Array[UInt8].with_capacity(comp_size.to_size)
    k = 0
    while k < comp_size
      out.push!(archive[data_off + k])
      k += 1
    end
  elsif method == 8_u16
    comp_slice = Array[UInt8].with_capacity(comp_size.to_size)
    k = 0
    while k < comp_size
      comp_slice.push!(archive[data_off + k])
      k += 1
    end
    out = try deflate_decompress(comp_slice, max_entry_out)
    return Err(IoError.invalid("ZIP DEFLATE uncompressed size mismatch")) if out.size.to_int != uncomp_size
  else
    return Err(IoError.invalid("unsupported ZIP compression method: #{method}"))
  end

  actual_crc = checksum.crc32_ieee(out.as_bytes)
  return Err(IoError.invalid("ZIP CRC-32 mismatch for entry: #{name}")) if actual_crc != crc_expected

  Ok(ZipEntry.new(
    name: name.to_string,
    data: take out,
    method: method,
    crc32: actual_crc,
    compressed_size: comp_size,
    uncompressed_size: uncomp_size,
    is_dir: is_dir
  ))
end

pub def zip_unpack(archive: Array[UInt8], max_out: Int64) -> Result[Array[ZipEntry], IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  total = archive.size.to_int
  eocd = try zip_find_eocd(archive)
  num_entries = read_le_u16(archive, eocd + 10).to_i64
  cd_size = read_le_u32(archive, eocd + 12).to_i64
  cd_off = read_le_u32(archive, eocd + 16).to_i64
  return Err(IoError.invalid("ZIP central directory out of bounds")) if cd_off < 0 || cd_off + cd_size > total

  entries = Array[ZipEntry].with_capacity(num_entries.to_size)
  pos = cd_off
  cd_end = cd_off + cd_size
  remaining = max_out
  idx = 0
  while idx < num_entries
    return Err(IoError.unexpected_eof("truncated ZIP central directory header")) if pos + 46 > cd_end
    sig = read_le_u32(archive, pos)
    return Err(IoError.invalid("invalid ZIP central directory signature")) if sig != 0x02014B50_u32
    name_len = read_le_u16(archive, pos + 28).to_i64
    extra_len = read_le_u16(archive, pos + 30).to_i64
    comment_len = read_le_u16(archive, pos + 32).to_i64
    return Err(IoError.unexpected_eof("truncated ZIP central directory variable fields")) if pos + 46 + name_len + extra_len + comment_len > cd_end
    name = zip_read_name(archive, pos + 46, name_len)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in ZIP entry: #{name}"))
    end
    entry = try zip_decode_entry_at(archive, pos, name, remaining)
    remaining -= entry.uncompressed_size
    entries.push!(take entry)
    pos = pos + 46 + name_len + extra_len + comment_len
    idx += 1
  end
  Ok(entries)
end

pub def zip_extract_entry(archive: Array[UInt8], target_name: StrView, max_out: Int64) -> Result[ZipEntry, IoError]
  return Err(IoError.invalid("unsafe target path rejected")) if !tar_safe_path?(target_name)
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  total = archive.size.to_int
  eocd = try zip_find_eocd(archive)
  num_entries = read_le_u16(archive, eocd + 10).to_i64
  cd_size = read_le_u32(archive, eocd + 12).to_i64
  cd_off = read_le_u32(archive, eocd + 16).to_i64
  return Err(IoError.invalid("ZIP central directory out of bounds")) if cd_off < 0 || cd_off + cd_size > total

  pos = cd_off
  cd_end = cd_off + cd_size
  idx = 0
  while idx < num_entries
    return Err(IoError.unexpected_eof("truncated ZIP central directory header")) if pos + 46 > cd_end
    sig = read_le_u32(archive, pos)
    return Err(IoError.invalid("invalid ZIP central directory signature")) if sig != 0x02014B50_u32
    name_len = read_le_u16(archive, pos + 28).to_i64
    extra_len = read_le_u16(archive, pos + 30).to_i64
    comment_len = read_le_u16(archive, pos + 32).to_i64
    return Err(IoError.unexpected_eof("truncated ZIP central directory variable fields")) if pos + 46 + name_len + extra_len + comment_len > cd_end
    name = zip_read_name(archive, pos + 46, name_len)
    if !tar_safe_path?(name)
      return Err(IoError.invalid("zip-slip path traversal rejected in ZIP entry: #{name}"))
    end
    if name == target_name
      return zip_decode_entry_at(archive, pos, name, max_out)
    end
    pos = pos + 46 + name_len + extra_len + comment_len
    idx += 1
  end
  Err(IoError.new_kind(IoErrorKind::NotFound, "ZIP entry not found: #{target_name}"))
end

# ============================================================
# 8. Pure-Demantoid Bzip2 (.bz2 & .tar.bz2 / .tar.bz) Codec
# ============================================================

def bz2_crc32_update(crc: UInt32, b: UInt8) -> UInt32
  c = crc ^ (b.to_u32 << 24_u32)
  i = 0
  while i < 8
    if (c & 0x80000000_u32) != 0_u32
      c = (c << 1_u32) ^ 0x04C11DB7_u32
    else
      c = c << 1_u32
    end
    i += 1
  end
  c
end

def bz2_crc32_bytes(data: Array[UInt8], start: Int64, len: Int64) -> UInt32
  crc = 0xFFFFFFFF_u32
  i = 0
  while i < len
    crc = bz2_crc32_update(crc, data[start + i])
    i += 1
  end
  crc ^ 0xFFFFFFFF_u32
end

def bz2_rotl32(v: UInt32) -> UInt32
  ((v << 1_u32) | (v >> 31_u32))
end

struct BzBitWriter
  out: Array[UInt8]
  acc: UInt64
  nbits: Int64
end

impl BzBitWriter
  def create -> BzBitWriter
    BzBitWriter.new(out: Array[UInt8].new, acc: 0_u64, nbits: 0)
  end

  def write_bits!(val: UInt64, count: Int64)
    return if count <= 0
    mask = if count >= 64 then 0xFFFFFFFFFFFFFFFF_u64 else (1_u64 << count.to_u64) - 1_u64 end
    @acc = (@acc << count.to_u64) | (val & mask)
    @nbits += count
    while @nbits >= 8
      @nbits -= 8
      b = ((@acc >> @nbits.to_u64) & 255_u64).to_u8
      @out.push!(b)
    end
  end

  def flush!
    if @nbits > 0
      b = ((@acc << (8 - @nbits).to_u64) & 255_u64).to_u8
      @out.push!(b)
      @acc = 0_u64
      @nbits = 0
    end
  end
end

struct BzBitReader
  src: Array[UInt8]
  pos: Int64
  acc: UInt64
  nbits: Int64
end

impl BzBitReader
  def create(src: Array[UInt8], start_pos: Int64) -> BzBitReader
    copy = src.as_bytes.to_array
    BzBitReader.new(src: take copy, pos: start_pos, acc: 0_u64, nbits: 0)
  end

  def read_bits!(count: Int64) -> Result[UInt64, IoError]
    return Ok(0_u64) if count <= 0
    slen = @src.size.to_int
    while @nbits < count
      return Err(IoError.unexpected_eof("unexpected EOF in bzip2 bitstream")) if @pos >= slen
      @acc = (@acc << 8_u64) | @src[@pos].to_u64
      @pos += 1
      @nbits += 8
    end
    @nbits -= count
    mask = if count >= 64 then 0xFFFFFFFFFFFFFFFF_u64 else (1_u64 << count.to_u64) - 1_u64 end
    Ok((@acc >> @nbits.to_u64) & mask)
  end
end

def bz2_rle1_encode(data: Array[UInt8], start: Int64, len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(len.to_size)
  i = 0
  while i < len
    b = data[start + i]
    run = 1
    while i + run < len && data[start + i + run] == b && run < 259
      run += 1
    end
    if run >= 4
      out.push!(b)
      out.push!(b)
      out.push!(b)
      out.push!(b)
      out.push!((run - 4).to_u8)
    else
      k = 0
      while k < run
        out.push!(b)
        k += 1
      end
    end
    i += run
  end
  out
end

struct BzBwtResult
  last_col: Array[UInt8]
  orig_ptr: Int64
end

# O(N log N) cyclic prefix-doubling Burrows-Wheeler Transform
def bz2_bwt_forward(block: Array[UInt8]) -> BzBwtResult
  n = block.size.to_int
  if n == 0
    return BzBwtResult.new(last_col: Array[UInt8].new, orig_ptr: 0)
  end
  if n == 1
    lc = Array[UInt8].new
    lc.push!(block[0])
    return BzBwtResult.new(last_col: take lc, orig_ptr: 0)
  end

  sa = Array[Int64].with_capacity(n.to_size)
  rank = Array[Int64].with_capacity(n.to_size)
  tmp_sa = Array[Int64].with_capacity(n.to_size)
  tmp_rank = Array[Int64].with_capacity(n.to_size)
  i = 0
  while i < n
    sa.push!(i)
    rank.push!(block[i].to_i64)
    tmp_sa.push!(0)
    tmp_rank.push!(0)
    i += 1
  end

  # Initial counting sort by first byte (256 buckets)
  cnt_sz = if n > 256 then n + 1 else 257 end
  cnt = Array[Int64].with_capacity(cnt_sz.to_size)
  i = 0
  while i < cnt_sz
    cnt.push!(0)
    i += 1
  end
  i = 0
  while i < n
    cnt[rank[i]] = cnt[rank[i]] + 1
    i += 1
  end
  i = 1
  while i < 256
    cnt[i] = cnt[i] + cnt[i - 1]
    i += 1
  end
  i = n - 1
  while i >= 0
    r = rank[i]
    cnt[r] = cnt[r] - 1
    sa[cnt[r]] = i
    i -= 1
  end

  # Assign compact initial classes
  tmp_rank[sa[0]] = 0
  classes = 1
  i = 1
  while i < n
    if block[sa[i]] != block[sa[i - 1]]
      classes += 1
    end
    tmp_rank[sa[i]] = classes - 1
    i += 1
  end
  i = 0
  while i < n
    rank[i] = tmp_rank[i]
    i += 1
  end

  # Doubling step h = 1, 2, 4, ...
  h = 1
  while h < n && classes < n
    i = 0
    while i < n
      p = sa[i] - h
      p += n if p < 0
      tmp_sa[i] = p
      i += 1
    end
    i = 0
    while i < classes
      cnt[i] = 0
      i += 1
    end
    i = 0
    while i < n
      r = rank[tmp_sa[i]]
      cnt[r] = cnt[r] + 1
      i += 1
    end
    i = 1
    while i < classes
      cnt[i] = cnt[i] + cnt[i - 1]
      i += 1
    end
    i = n - 1
    while i >= 0
      p = tmp_sa[i]
      r = rank[p]
      cnt[r] = cnt[r] - 1
      sa[cnt[r]] = p
      i -= 1
    end

    tmp_rank[sa[0]] = 0
    new_classes = 1
    i = 1
    while i < n
      cur = sa[i]
      prev = sa[i - 1]
      cur2 = cur + h
      cur2 -= n if cur2 >= n
      prev2 = prev + h
      prev2 -= n if prev2 >= n
      if rank[cur] != rank[prev] || rank[cur2] != rank[prev2]
        new_classes += 1
      end
      tmp_rank[cur] = new_classes - 1
      i += 1
    end
    i = 0
    while i < n
      rank[i] = tmp_rank[i]
      i += 1
    end
    classes = new_classes
    h = h * 2
  end

  last_col = Array[UInt8].with_capacity(n.to_size)
  orig_ptr = 0
  i = 0
  while i < n
    p = sa[i]
    if p == 0
      orig_ptr = i
      last_col.push!(block[n - 1])
    else
      last_col.push!(block[p - 1])
    end
    i += 1
  end
  BzBwtResult.new(last_col: take last_col, orig_ptr: orig_ptr)
end

# Build length-limited (<= 17 bits) canonical Huffman code lengths for bzip2 symbols
def bz2_build_huffman_lengths(freqs: Array[Int64], alpha_size: Int64) -> Array[Int64]
  lens = Array[Int64].with_capacity(alpha_size.to_size)
  i = 0
  while i < alpha_size
    lens.push!(0)
    i += 1
  end

  # Assign weights (at least 1 for every symbol in bzip2 alphabet)
  # Use iterative scaling if max_len > 17 (classic bzip2 approach)
  max_nodes = alpha_size * 2 + 2
  weights = Array[Int64].with_capacity(max_nodes.to_size)
  parent = Array[Int64].with_capacity(max_nodes.to_size)
  i = 0
  while i < max_nodes
    weights.push!(0)
    parent.push!(-1)
    i += 1
  end

  scale = 0
  done = false
  while !done
    i = 0
    while i < alpha_size
      f = freqs[i]
      f = 1 if f <= 0
      w = f >> scale
      w = 1 if w <= 0
      weights[i] = w
      parent[i] = -1
      i += 1
    end
    # Simple O(A^2) Huffman tree construction (alpha_size <= 258, super fast)
    active = Array[Bool].with_capacity(max_nodes.to_size)
    i = 0
    while i < max_nodes
      active.push!(i < alpha_size)
      i += 1
    end
    num_nodes = alpha_size
    num_active = alpha_size
    while num_active > 1
      m1 = -1
      m2 = -1
      k = 0
      while k < num_nodes
        if active[k]
          if m1 < 0 || weights[k] < weights[m1]
            m2 = m1
            m1 = k
          elsif m2 < 0 || weights[k] < weights[m2]
            m2 = k
          end
        end
        k += 1
      end
      active[m1] = false
      active[m2] = false
      parent[m1] = num_nodes
      parent[m2] = num_nodes
      parent[num_nodes] = -1
      weights[num_nodes] = weights[m1] + weights[m2]
      active[num_nodes] = true
      num_nodes += 1
      num_active -= 1
    end

    too_long = false
    i = 0
    while i < alpha_size
      depth = 0
      cur = i
      while parent[cur] >= 0
        cur = parent[cur]
        depth += 1
      end
      depth = 1 if depth == 0
      lens[i] = depth
      too_long = true if depth > 17
      i += 1
    end

    if !too_long || scale >= 20
      done = true
    else
      scale += 1
    end
  end

  # Safety clamp to 1..20
  i = 0
  while i < alpha_size
    lens[i] = 1 if lens[i] < 1
    lens[i] = 20 if lens[i] > 20
    i += 1
  end
  lens
end

def bz2_assign_codes(lens: Array[Int64], alpha_size: Int64) -> Array[UInt64]
  codes = Array[UInt64].with_capacity(alpha_size.to_size)
  i = 0
  while i < alpha_size
    codes.push!(0_u64)
    i += 1
  end
  min_len = 20
  max_len = 1
  i = 0
  while i < alpha_size
    l = lens[i]
    min_len = l if l < min_len
    max_len = l if l > max_len
    i += 1
  end
  code = 0_u64
  l = min_len
  while l <= max_len
    s = 0
    while s < alpha_size
      if lens[s] == l
        codes[s] = code
        code += 1_u64
      end
      s += 1
    end
    code = code << 1_u64
    l += 1
  end
  codes
end

pub def bzip2_compress(data: Array[UInt8]) -> Array[UInt8]
  bw = BzBitWriter.create
  # Stream header: "BZh1" (100KB blocks)
  bw.write_bits!(66_u64, 8)
  bw.write_bits!(90_u64, 8)
  bw.write_bits!(104_u64, 8)
  bw.write_bits!(49_u64, 8)

  total = data.size.to_int
  combined_crc = 0_u32
  block_cap = 90000
  off = 0
  while off < total
    blen = total - off
    blen = block_cap if blen > block_cap

    bcrc = bz2_crc32_bytes(data, off, blen)
    combined_crc = bz2_rotl32(combined_crc) ^ bcrc

    rle_block = bz2_rle1_encode(data, off, blen)
    bwt = bz2_bwt_forward(rle_block)
    last_col = bwt.last_col
    orig_ptr = bwt.orig_ptr
    n = last_col.size.to_int

    # Determine used symbols
    in_use = Array[Bool].with_capacity(256_u64)
    i = 0
    while i < 256
      in_use.push!(false)
      i += 1
    end
    i = 0
    while i < n
      in_use[last_col[i].to_i64] = true
      i += 1
    end

    mtf = Array[UInt8].new
    i = 0
    while i < 256
      if in_use[i]
        mtf.push!(i.to_u8)
      end
      i += 1
    end
    n_in_use = mtf.size.to_int
    alpha_size = n_in_use + 2
    eob = n_in_use + 1

    # MTF + RUNA/RUNB encode
    syms = Array[Int64].new
    freqs = Array[Int64].with_capacity(alpha_size.to_size)
    i = 0
    while i < alpha_size
      freqs.push!(0)
      i += 1
    end

    zero_run = 0
    i = 0
    while i < n
      b = last_col[i]
      pos = 0
      while mtf[pos] != b
        pos += 1
      end
      if pos == 0
        zero_run += 1
      else
        if zero_run > 0
          zr = zero_run
          while zr > 0
            if (zr & 1) == 1
              syms.push!(0)
              freqs[0] = freqs[0] + 1
            else
              syms.push!(1)
              freqs[1] = freqs[1] + 1
            end
            zr = (zr - 1) >> 1
          end
          zero_run = 0
        end
        # Move mtf[pos] to front
        k = pos
        while k > 0
          mtf[k] = mtf[k - 1]
          k -= 1
        end
        mtf[0] = b
        sym = pos + 1
        syms.push!(sym)
        freqs[sym] = freqs[sym] + 1
      end
      i += 1
    end
    if zero_run > 0
      zr = zero_run
      while zr > 0
        if (zr & 1) == 1
          syms.push!(0)
          freqs[0] = freqs[0] + 1
        else
          syms.push!(1)
          freqs[1] = freqs[1] + 1
        end
        zr = (zr - 1) >> 1
      end
    end
    syms.push!(eob)
    freqs[eob] = freqs[eob] + 1

    # Emit block magic 0x314159265359
    bw.write_bits!(0x314159_u64, 24)
    bw.write_bits!(0x265359_u64, 24)
    bw.write_bits!(bcrc.to_u64, 32)
    bw.write_bits!(0_u64, 1) # not randomised
    bw.write_bits!(orig_ptr.to_u64, 24)

    # Symbol bitmap
    group_mask = 0_u64
    g = 0
    while g < 16
      any_used = false
      j = 0
      while j < 16
        any_used = true if in_use[g * 16 + j]
        j += 1
      end
      if any_used
        group_mask = group_mask | (1_u64 << (15 - g).to_u64)
      end
      g += 1
    end
    bw.write_bits!(group_mask, 16)
    g = 0
    while g < 16
      if ((group_mask >> (15 - g).to_u64) & 1_u64) != 0_u64
        smask = 0_u64
        j = 0
        while j < 16
          if in_use[g * 16 + j]
            smask = smask | (1_u64 << (15 - j).to_u64)
          end
          j += 1
        end
        bw.write_bits!(smask, 16)
      end
      g += 1
    end

    # Huffman tables (2 groups, all selectors = 0)
    nsyms = syms.size.to_int
    n_selectors = (nsyms + 49) / 50
    n_selectors = 1 if n_selectors < 1
    bw.write_bits!(2_u64, 3)
    bw.write_bits!(n_selectors.to_u64, 15)
    si = 0
    while si < n_selectors
      bw.write_bits!(0_u64, 1) # MTF index 0 -> table 0
      si += 1
    end

    lens = bz2_build_huffman_lengths(freqs, alpha_size)
    codes = bz2_assign_codes(lens, alpha_size)

    # Emit 2 tables (identical lengths)
    t = 0
    while t < 2
      curr = lens[0]
      bw.write_bits!(curr.to_u64, 5)
      s = 0
      while s < alpha_size
        target = lens[s]
        while curr < target
          bw.write_bits!(2_u64, 2) # 1 then 0 (+1)
          curr += 1
        end
        while curr > target
          bw.write_bits!(3_u64, 2) # 1 then 1 (-1)
          curr -= 1
        end
        bw.write_bits!(0_u64, 1) # stop
        s += 1
      end
      t += 1
    end

    # Emit Huffman-coded symbols
    i = 0
    while i < nsyms
      s = syms[i]
      bw.write_bits!(codes[s], lens[s])
      i += 1
    end

    off += blen
  end

  # End-of-stream magic 0x177245385090 + combined CRC
  bw.write_bits!(0x177245_u64, 24)
  bw.write_bits!(0x385090_u64, 24)
  bw.write_bits!(combined_crc.to_u64, 32)
  bw.flush!
  bw.out
end

struct BzHuffTable
  min_len: Int64
  max_len: Int64
  limit: Array[Int64]
  base: Array[Int64]
  perm: Array[Int64]
end

def bz2_build_decode_table(lens: Array[Int64], alpha_size: Int64) -> BzHuffTable
  min_len = 20
  max_len = 1
  i = 0
  while i < alpha_size
    l = lens[i]
    min_len = l if l < min_len
    max_len = l if l > max_len
    i += 1
  end

  perm = Array[Int64].with_capacity(alpha_size.to_size)
  l = min_len
  while l <= max_len
    s = 0
    while s < alpha_size
      if lens[s] == l
        perm.push!(s)
      end
      s += 1
    end
    l += 1
  end

  base = Array[Int64].with_capacity(24_u64)
  limit = Array[Int64].with_capacity(24_u64)
  i = 0
  while i < 24
    base.push!(0)
    limit.push!(0)
    i += 1
  end

  i = 0
  while i < alpha_size
    idx = lens[i] + 1
    base[idx] = base[idx] + 1
    i += 1
  end
  i = 1
  while i < 23
    base[i] = base[i] + base[i - 1]
    i += 1
  end

  vec = 0
  i = min_len
  while i <= max_len
    vec += base[i + 1] - base[i]
    limit[i] = vec - 1
    vec = vec << 1
    i += 1
  end
  i = min_len + 1
  while i <= max_len
    base[i] = ((limit[i - 1] + 1) << 1) - base[i]
    i += 1
  end

  BzHuffTable.new(min_len: min_len, max_len: max_len, limit: take limit, base: take base, perm: take perm)
end

def bz2_decode_symbol!(mut br: BzBitReader, tbl: BzHuffTable) -> Result[Int64, IoError]
  zn = tbl.min_len
  zvec = (try br.read_bits!(zn)).to_i64
  while zvec > tbl.limit[zn]
    zn += 1
    return Err(IoError.invalid("invalid bzip2 Huffman code (length > 20)")) if zn > 20
    bit = (try br.read_bits!(1)).to_i64
    zvec = (zvec << 1) | bit
  end
  pidx = zvec - tbl.base[zn]
  return Err(IoError.invalid("bzip2 Huffman permutation index out of bounds")) if pidx < 0 || pidx >= tbl.perm.size.to_int
  Ok(tbl.perm[pidx])
end

pub def bzip2_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  slen = src.size.to_int
  return Err(IoError.unexpected_eof("bzip2 stream shorter than 4 bytes")) if slen < 4
  if src[0] != 66_u8 || src[1] != 90_u8 || src[2] != 104_u8
    return Err(IoError.invalid("invalid bzip2 magic header (expected 'BZh')"))
  end
  lvl = src[3]
  if lvl < 49_u8 || lvl > 57_u8
    return Err(IoError.invalid("invalid bzip2 block size level (expected '1'..'9')"))
  end
  block_max = bzip2_block_limit((lvl - 48_u8).to_i64)

  br = BzBitReader.create(src, 4)
  out = Array[UInt8].new
  combined_crc = 0_u32

  while true
    m_hi = try br.read_bits!(24)
    m_lo = try br.read_bits!(24)
    if m_hi == 0x177245_u64 && m_lo == 0x385090_u64
      stored_combined = (try br.read_bits!(32)).to_u32
      if stored_combined != combined_crc
        return Err(IoError.invalid("bzip2 combined stream CRC mismatch"))
      end
      break
    end
    if m_hi != 0x314159_u64 || m_lo != 0x265359_u64
      return Err(IoError.invalid("invalid bzip2 block magic"))
    end

    expected_crc = (try br.read_bits!(32)).to_u32
    randomised = try br.read_bits!(1)
    return Err(IoError.invalid("legacy randomised bzip2 blocks are unsupported")) if randomised != 0_u64
    orig_ptr = (try br.read_bits!(24)).to_i64

    # Read symbol bitmap
    group_mask = try br.read_bits!(16)
    mtf = Array[UInt8].new
    g = 0
    while g < 16
      if ((group_mask >> (15 - g).to_u64) & 1_u64) != 0_u64
        smask = try br.read_bits!(16)
        j = 0
        while j < 16
          if ((smask >> (15 - j).to_u64) & 1_u64) != 0_u64
            mtf.push!((g * 16 + j).to_u8)
          end
          j += 1
        end
      end
      g += 1
    end
    n_in_use = mtf.size.to_int
    return Err(IoError.invalid("bzip2 block has zero symbols")) if n_in_use == 0
    alpha_size = n_in_use + 2
    eob = n_in_use + 1

    # Read Huffman groups & selectors
    n_groups = (try br.read_bits!(3)).to_i64
    return Err(IoError.invalid("invalid bzip2 Huffman group count")) if n_groups < 2 || n_groups > 6
    n_selectors = (try br.read_bits!(15)).to_i64
    return Err(IoError.invalid("invalid bzip2 selector count")) if n_selectors < 1

    sel_mtf = Array[Int64].with_capacity(n_groups.to_size)
    i = 0
    while i < n_groups
      sel_mtf.push!(i)
      i += 1
    end
    selectors = Array[Int64].with_capacity(n_selectors.to_size)
    i = 0
    while i < n_selectors
      idx = 0
      while (try br.read_bits!(1)) == 1_u64
        idx += 1
        return Err(IoError.invalid("bzip2 selector MTF index out of bounds")) if idx >= n_groups
      end
      v = sel_mtf[idx]
      k = idx
      while k > 0
        sel_mtf[k] = sel_mtf[k - 1]
        k -= 1
      end
      sel_mtf[0] = v
      selectors.push!(v)
      i += 1
    end

    # Read Huffman code lengths for each group
    tables = Array[BzHuffTable].with_capacity(n_groups.to_size)
    t = 0
    while t < n_groups
      curr = (try br.read_bits!(5)).to_i64
      lens = Array[Int64].with_capacity(alpha_size.to_size)
      s = 0
      while s < alpha_size
        while (try br.read_bits!(1)) == 1_u64
          if (try br.read_bits!(1)) == 0_u64
            curr += 1
          else
            curr -= 1
          end
          return Err(IoError.invalid("bzip2 Huffman length out of range")) if curr < 1 || curr > 20
        end
        return Err(IoError.invalid("bzip2 Huffman length out of range")) if curr < 1 || curr > 20
        lens.push!(curr)
        s += 1
      end
      tables.push!(bz2_build_decode_table(lens, alpha_size))
      t += 1
    end

    # Decode MTF + RUNA/RUNB into BWT last column
    last_col = Array[UInt8].new
    group_no = -1
    group_pos = 0
    cur_tbl = 0
    while true
      if group_pos == 0
        group_no += 1
        return Err(IoError.invalid("bzip2 exceeded selector count")) if group_no >= n_selectors
        cur_tbl = selectors[group_no]
        group_pos = 50
      end
      group_pos -= 1
      sym = try bz2_decode_symbol!(mut br, tables[cur_tbl])
      if sym == 0 || sym == 1
        # Accumulate RUNA/RUNB run
        run_len = 0
        pow2 = 1
        cur_sym = sym
        while cur_sym == 0 || cur_sym == 1
          run_len += (cur_sym + 1) * pow2
          pow2 = pow2 * 2
          return Err(IoError.invalid("bzip2 RLE run exceeds block limit")) if last_col.size.to_int + run_len > block_max + 20
          if group_pos == 0
            group_no += 1
            return Err(IoError.invalid("bzip2 exceeded selector count")) if group_no >= n_selectors
            cur_tbl = selectors[group_no]
            group_pos = 50
          end
          group_pos -= 1
          cur_sym = try bz2_decode_symbol!(mut br, tables[cur_tbl])
        end
        ch = mtf[0]
        k = 0
        while k < run_len
          last_col.push!(ch)
          k += 1
        end
        sym = cur_sym
      end

      break if sym == eob
      idx = sym - 1
      return Err(IoError.invalid("bzip2 MTF symbol out of range")) if idx < 1 || idx >= n_in_use
      ch = mtf[idx]
      k = idx
      while k > 0
        mtf[k] = mtf[k - 1]
        k -= 1
      end
      mtf[0] = ch
      return Err(IoError.invalid("bzip2 block exceeds declared block size")) if last_col.size.to_int >= block_max + 20
      last_col.push!(ch)
    end

    # Inverse BWT (O(N) LF-mapping)
    n = last_col.size.to_int
    return Err(IoError.invalid("bzip2 orig_ptr out of bounds")) if orig_ptr < 0 || orig_ptr >= n
    cftab = Array[Int64].with_capacity(257_u64)
    i = 0
    while i < 257
      cftab.push!(0)
      i += 1
    end
    i = 0
    while i < n
      c = last_col[i].to_i64
      cftab[c + 1] = cftab[c + 1] + 1
      i += 1
    end
    i = 1
    while i < 257
      cftab[i] = cftab[i] + cftab[i - 1]
      i += 1
    end
    tt = Array[Int64].with_capacity(n.to_size)
    i = 0
    while i < n
      tt.push!(0)
      i += 1
    end
    i = 0
    while i < n
      c = last_col[i].to_i64
      tt[cftab[c]] = i
      cftab[c] = cftab[c] + 1
      i += 1
    end

    # Walk BWT + Inverse RLE1 + verify block CRC
    bcrc = 0xFFFFFFFF_u32
    tpos = tt[orig_ptr]
    prev_b = 0_u8
    run_cnt = 0
    expect_rep = false
    step = 0
    while step < n
      b = last_col[tpos]
      tpos = tt[tpos]
      if expect_rep
        rep = b.to_i64
        return Err(IoError.invalid("bzip2 output exceeds max_out limit")) if out.size.to_int + rep > max_out
        k = 0
        while k < rep
          out.push!(prev_b)
          bcrc = bz2_crc32_update(bcrc, prev_b)
          k += 1
        end
        run_cnt = 0
        expect_rep = false
      else
        return Err(IoError.invalid("bzip2 output exceeds max_out limit")) if out.size.to_int >= max_out
        out.push!(b)
        bcrc = bz2_crc32_update(bcrc, b)
        if run_cnt > 0 && b == prev_b
          run_cnt += 1
          if run_cnt == 4
            expect_rep = true
          end
        else
          prev_b = b
          run_cnt = 1
        end
      end
      step += 1
    end

    final_bcrc = bcrc ^ 0xFFFFFFFF_u32
    return Err(IoError.invalid("bzip2 block CRC-32 mismatch")) if final_bcrc != expected_crc
    combined_crc = bz2_rotl32(combined_crc) ^ final_bcrc
  end

  Ok(out)
end

pub def tarbz2_pack(entries: Array[TarEntry]) -> Result[Array[UInt8], IoError]
  tar = try tar_pack(entries)
  Ok(bzip2_compress(tar))
end

pub def tarbz2_unpack(archive: Array[UInt8], max_out: Int64) -> Result[Array[TarEntry], IoError]
  tar = try bzip2_decompress(archive, max_out)
  tar_unpack(tar)
end

pub def tarbz_pack(entries: Array[TarEntry]) -> Result[Array[UInt8], IoError]
  tarbz2_pack(entries)
end

pub def tarbz_unpack(archive: Array[UInt8], max_out: Int64) -> Result[Array[TarEntry], IoError]
  tarbz2_unpack(archive, max_out)
end

# ============================================================
# 9. RFC 8878 Zstandard (.zst & .tar.zst) Codec + XXH64
# ============================================================

def xxh64_rotl(v: UInt64, r: UInt64) -> UInt64
  (v << r) | (v >> (64_u64 - r))
end

def xxh64_round(acc: UInt64, input: UInt64) -> UInt64
  p1 = 0x9E3779B185EBCA87_u64
  p2 = 0xC2B2AE3D27D4EB4F_u64
  a = acc + (input * p2)
  a = xxh64_rotl(a, 31_u64)
  a * p1
end

def xxh64_merge_round(acc: UInt64, val: UInt64) -> UInt64
  p1 = 0x9E3779B185EBCA87_u64
  p4 = 0x85EBCA77C2B2AE63_u64
  v = xxh64_round(0_u64, val)
  a = acc ^ v
  (a * p1) + p4
end

pub def xxh64(data: Array[UInt8], seed: UInt64) -> UInt64
  p1 = 0x9E3779B185EBCA87_u64
  p2 = 0xC2B2AE3D27D4EB4F_u64
  p3 = 0x165667B19E3779F9_u64
  p4 = 0x85EBCA77C2B2AE63_u64
  p5 = 0x27D4EB2F165667C5_u64

  len = data.size.to_int
  h = 0_u64
  p = 0

  if len >= 32
    v1 = seed + p1 + p2
    v2 = seed + p2
    v3 = seed
    v4 = seed - p1
    limit = len - 32
    while p <= limit
      v1 = xxh64_round(v1, read_le_u64(data, p))
      v2 = xxh64_round(v2, read_le_u64(data, p + 8))
      v3 = xxh64_round(v3, read_le_u64(data, p + 16))
      v4 = xxh64_round(v4, read_le_u64(data, p + 24))
      p += 32
    end
    h = xxh64_rotl(v1, 1_u64) + xxh64_rotl(v2, 7_u64) + xxh64_rotl(v3, 12_u64) + xxh64_rotl(v4, 18_u64)
    h = xxh64_merge_round(h, v1)
    h = xxh64_merge_round(h, v2)
    h = xxh64_merge_round(h, v3)
    h = xxh64_merge_round(h, v4)
  else
    h = seed + p5
  end

  h = h + len.to_u64

  while p + 8 <= len
    k1 = xxh64_round(0_u64, read_le_u64(data, p))
    h = h ^ k1
    h = (xxh64_rotl(h, 27_u64) * p1) + p4
    p += 8
  end
  if p + 4 <= len
    h = h ^ (read_le_u32(data, p).to_u64 * p1)
    h = (xxh64_rotl(h, 23_u64) * p2) + p3
    p += 4
  end
  while p < len
    h = h ^ (data[p].to_u64 * p5)
    h = xxh64_rotl(h, 11_u64) * p1
    p += 1
  end

  h = h ^ (h >> 33_u64)
  h = h * p2
  h = h ^ (h >> 29_u64)
  h = h * p3
  h ^ (h >> 32_u64)
end

# Reverse bit reader for RFC 8878 Zstd Huffman & FSE backward bitstreams
struct ZstdRevBitReader
  src: Array[UInt8]
  start_off: Int64
  bit_pos: Int64
end

impl ZstdRevBitReader
  def create(src: Array[UInt8], start_off: Int64, byte_len: Int64) -> Result[ZstdRevBitReader, IoError]
    return Err(IoError.invalid("empty Zstd backward bitstream")) if byte_len <= 0
    last = src[start_off + byte_len - 1].to_i64
    return Err(IoError.invalid("invalid Zstd bitstream sentinel byte (0)")) if last == 0
    # Find highest set bit in last byte
    hi = 7
    while hi > 0 && ((last >> hi) & 1) == 0
      hi -= 1
    end
    total_bits = (byte_len - 1) * 8 + hi
    copy = src.as_bytes.to_array
    Ok(ZstdRevBitReader.new(src: take copy, start_off: start_off, bit_pos: total_bits))
  end

  def bits_remaining -> Int64
    @bit_pos
  end

  def read_bits!(n: Int64) -> UInt64
    return 0_u64 if n <= 0
    val = 0_u64
    i = 0
    while i < n
      @bit_pos -= 1
      bit = if @bit_pos >= 0
        byte_idx = @start_off + (@bit_pos >> 3)
        bit_idx = @bit_pos & 7
        ((@src[byte_idx].to_u64 >> bit_idx.to_u64) & 1_u64)
      else
        0_u64
      end
      val = (val << 1_u64) | bit
      i += 1
    end
    val
  end
end

struct ZstdFseTable
  accuracy_log: Int64
  symbols: Array[Int64]
  num_bits: Array[Int64]
  baselines: Array[Int64]
end

def zstd_build_fse_rle(sym: Int64) -> ZstdFseTable
  syms = Array[Int64].new
  nb = Array[Int64].new
  bl = Array[Int64].new
  syms.push!(sym)
  nb.push!(0)
  bl.push!(0)
  ZstdFseTable.new(accuracy_log: 0, symbols: take syms, num_bits: take nb, baselines: take bl)
end

def zstd_build_fse_table(norm: Array[Int64], accuracy_log: Int64) -> Result[ZstdFseTable, IoError]
  table_size = 1 << accuracy_log
  num_syms = norm.size.to_int
  syms = Array[Int64].with_capacity(table_size.to_size)
  nb = Array[Int64].with_capacity(table_size.to_size)
  bl = Array[Int64].with_capacity(table_size.to_size)
  i = 0
  while i < table_size
    syms.push!(0)
    nb.push!(0)
    bl.push!(0)
    i += 1
  end

  sym_next = Array[Int64].with_capacity(num_syms.to_size)
  high_thresh = table_size - 1
  s = 0
  while s < num_syms
    c = norm[s]
    if c == -1
      syms[high_thresh] = s
      high_thresh -= 1
      sym_next.push!(1)
    elsif c > 0
      sym_next.push!(c)
    else
      sym_next.push!(0)
    end
    s += 1
  end

  step = (table_size >> 1) + (table_size >> 3) + 3
  mask = table_size - 1
  pos = 0
  s = 0
  while s < num_syms
    c = norm[s]
    if c > 0
      k = 0
      while k < c
        syms[pos] = s
        pos = (pos + step) & mask
        while pos > high_thresh
          pos = (pos + step) & mask
        end
        k += 1
      end
    end
    s += 1
  end
  return Err(IoError.invalid("FSE table distribution did not fill table")) if pos != 0

  i = 0
  while i < table_size
    sym = syms[i]
    next_state = sym_next[sym]
    sym_next[sym] = next_state + 1
    # highbit of next_state
    hb = 0
    tmp = next_state
    while tmp > 1
      tmp = tmp >> 1
      hb += 1
    end
    n_bits = accuracy_log - hb
    nb[i] = n_bits
    bl[i] = (next_state << n_bits) - table_size
    i += 1
  end

  Ok(ZstdFseTable.new(accuracy_log: accuracy_log, symbols: take syms, num_bits: take nb, baselines: take bl))
end

def zstd_predef_ll_table -> Result[ZstdFseTable, IoError]
  d = [4, 3, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 2, 1, 1, 1, 1, 1, -1, -1, -1, -1]
  zstd_build_fse_table(d, 6)
end

def zstd_predef_ml_table -> Result[ZstdFseTable, IoError]
  d = [1, 4, 3, 2, 2, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1, -1, -1]
  zstd_build_fse_table(d, 6)
end

def zstd_predef_of_table -> Result[ZstdFseTable, IoError]
  d = [1, 1, 1, 1, 1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, -1, -1, -1, -1, -1]
  zstd_build_fse_table(d, 5)
end

struct ZstdFseHeaderRes
  table: ZstdFseTable
  bytes_read: Int64
end

def zstd_read_fse_header(src: Array[UInt8], start_off: Int64, end_off: Int64, max_sym: Int64, max_log: Int64) -> Result[ZstdFseHeaderRes, IoError]
  return Err(IoError.unexpected_eof("truncated FSE header")) if start_off >= end_off
  bit_off = 0
  total_bits = (end_off - start_off) * 8

  # Helper inline bit read from LSB-first forward bitstream
  acc_log = ((src[start_off].to_i64) & 15) + 5
  return Err(IoError.invalid("FSE accuracy_log exceeds max")) if acc_log > max_log
  bit_off = 4

  remaining = (1 << acc_log) + 1
  threshold = 1 << acc_log
  nb_bits = acc_log + 1
  norm = Array[Int64].new
  prev_zero = false

  while remaining > 1 && norm.size.to_int <= max_sym
    if prev_zero
      # Read 2-bit repeat count
      while true
        return Err(IoError.unexpected_eof("truncated FSE zero-repeat")) if bit_off + 2 > total_bits
        bidx = start_off + (bit_off >> 3)
        sh = bit_off & 7
        w = src[bidx].to_i64
        w = w | (src[bidx + 1].to_i64 << 8) if bidx + 1 < end_off
        rep = (w >> sh) & 3
        bit_off += 2
        k = 0
        while k < rep
          norm.push!(0)
          k += 1
        end
        break if rep < 3
      end
      prev_zero = false
      break if norm.size.to_int > max_sym
    end

    max_val = (2 * threshold) - 1 - remaining
    # Read nb_bits - 1 bits first
    small_bits = nb_bits - 1
    return Err(IoError.unexpected_eof("truncated FSE prob")) if bit_off + small_bits > total_bits
    raw = 0
    bi = 0
    while bi < small_bits
      bpos = bit_off + bi
      bit = (src[start_off + (bpos >> 3)].to_i64 >> (bpos & 7)) & 1
      raw = raw | (bit << bi)
      bi += 1
    end
    val = 0
    if raw < max_val
      val = raw
      bit_off += small_bits
    else
      return Err(IoError.unexpected_eof("truncated FSE prob high")) if bit_off + nb_bits > total_bits
      bpos = bit_off + small_bits
      hbit = (src[start_off + (bpos >> 3)].to_i64 >> (bpos & 7)) & 1
      val = raw | (hbit << small_bits)
      val -= max_val if val >= threshold
      bit_off += nb_bits
    end

    prob = val - 1
    norm.push!(prob)
    if prob == -1
      remaining -= 1
    else
      remaining -= prob
    end
    prev_zero = prob == 0

    while remaining < threshold && threshold > 1
      nb_bits -= 1
      threshold = threshold >> 1
    end
  end

  return Err(IoError.invalid("FSE header probabilities did not sum to table size")) if remaining != 1
  bytes_read = (bit_off + 7) >> 3
  tbl = try zstd_build_fse_table(norm, acc_log)
  Ok(ZstdFseHeaderRes.new(table: take tbl, bytes_read: bytes_read))
end

struct ZstdHuffTable
  max_bits: Int64
  symbols: Array[UInt8]
  num_bits: Array[Int64]
  valid: Bool
end

impl ZstdHuffTable
  def empty -> ZstdHuffTable
    ZstdHuffTable.new(max_bits: 0, symbols: Array[UInt8].new, num_bits: Array[Int64].new, valid: false)
  end
end

def zstd_build_huff_from_weights(weights: Array[Int64]) -> Result[ZstdHuffTable, IoError]
  nw = weights.size.to_int
  return Err(IoError.invalid("empty Zstd Huffman weights")) if nw == 0 || nw > 255
  weight_sum = 0
  i = 0
  while i < nw
    w = weights[i]
    return Err(IoError.invalid("Zstd Huffman weight out of range")) if w < 0 || w > 11
    weight_sum += (1 << (w - 1)) if w > 0
    i += 1
  end
  return Err(IoError.invalid("Zstd Huffman weight sum is zero")) if weight_sum == 0

  # Find max_bits = floor(log2(weight_sum)) + 1
  max_bits = 1
  tmp = weight_sum
  while tmp > 1
    tmp = tmp >> 1
    max_bits += 1
  end
  return Err(IoError.invalid("Zstd Huffman max_bits > 11")) if max_bits > 11

  total_space = 1 << max_bits
  left = total_space - weight_sum
  # left must be a power of 2
  return Err(IoError.invalid("Zstd Huffman weights do not form complete tree")) if left <= 0 || (left & (left - 1)) != 0
  last_w = 1
  ltmp = left
  while ltmp > 1
    ltmp = ltmp >> 1
    last_w += 1
  end

  all_w = Array[Int64].with_capacity((nw + 1).to_size)
  i = 0
  while i < nw
    all_w.push!(weights[i])
    i += 1
  end
  all_w.push!(last_w)
  num_syms = nw + 1

  # Convert weights to bit lengths: bl = max_bits + 1 - w (or 0 if w == 0)
  rank_cnt = Array[Int64].with_capacity(13_u64)
  i = 0
  while i < 13
    rank_cnt.push!(0)
    i += 1
  end
  i = 0
  while i < num_syms
    w = all_w[i]
    rank_cnt[w] = rank_cnt[w] + 1 if w > 0
    i += 1
  end

  # RFC 8878 Section 4.2.1.3 canonical prefix code assignment by weight ascending (longest codes first)
  table_sz = 1 << max_bits
  syms = Array[UInt8].with_capacity(table_sz.to_size)
  nb = Array[Int64].with_capacity(table_sz.to_size)
  i = 0
  while i < table_sz
    syms.push!(0_u8)
    nb.push!(0)
    i += 1
  end

  idx = 0
  w = 1
  while w <= max_bits
    bl = max_bits + 1 - w
    span = 1 << (w - 1)
    s = 0
    while s < num_syms
      if all_w[s] == w
        k = 0
        while k < span
          syms[idx] = s.to_u8
          nb[idx] = bl
          idx += 1
          k += 1
        end
      end
      s += 1
    end
    w += 1
  end

  Ok(ZstdHuffTable.new(max_bits: max_bits, symbols: take syms, num_bits: take nb, valid: true))
end

struct ZstdHuffHeaderRes
  table: ZstdHuffTable
  bytes_read: Int64
end

def zstd_read_huff_table(src: Array[UInt8], start_off: Int64, end_off: Int64) -> Result[ZstdHuffHeaderRes, IoError]
  return Err(IoError.unexpected_eof("truncated Zstd Huffman header")) if start_off >= end_off
  hbyte = src[start_off].to_i64
  weights = Array[Int64].new
  bytes_read = 0

  if hbyte >= 128
    num_weights = hbyte - 127
    need = (num_weights + 1) / 2
    return Err(IoError.unexpected_eof("truncated direct Zstd Huffman weights")) if start_off + 1 + need > end_off
    i = 0
    while i < num_weights
      b = src[start_off + 1 + (i / 2)].to_i64
      w = if (i & 1) == 0 then (b >> 4) & 15 else b & 15 end
      weights.push!(w)
      i += 1
    end
    bytes_read = 1 + need
  else
    comp_size = hbyte
    return Err(IoError.unexpected_eof("truncated FSE-compressed Zstd Huffman weights")) if start_off + 1 + comp_size > end_off
    fse_res = try zstd_read_fse_header(src, start_off + 1, start_off + 1 + comp_size, 12, 6)
    ftbl = fse_res.table
    bs_start = start_off + 1 + fse_res.bytes_read
    bs_len = comp_size - fse_res.bytes_read
    br = try ZstdRevBitReader.create(src, bs_start, bs_len)
    s1 = br.read_bits!(ftbl.accuracy_log).to_i64
    s2 = br.read_bits!(ftbl.accuracy_log).to_i64
    while true
      weights.push!(ftbl.symbols[s1])
      nb1 = ftbl.num_bits[s1]
      if br.bits_remaining < nb1
        weights.push!(ftbl.symbols[s2])
        break
      end
      s1 = ftbl.baselines[s1] + br.read_bits!(nb1).to_i64

      weights.push!(ftbl.symbols[s2])
      nb2 = ftbl.num_bits[s2]
      if br.bits_remaining < nb2
        weights.push!(ftbl.symbols[s1])
        break
      end
      s2 = ftbl.baselines[s2] + br.read_bits!(nb2).to_i64
      return Err(IoError.invalid("too many Zstd Huffman weights")) if weights.size.to_int > 255
    end
    bytes_read = 1 + comp_size
  end

  tbl = try zstd_build_huff_from_weights(weights)
  Ok(ZstdHuffHeaderRes.new(table: take tbl, bytes_read: bytes_read))
end

def zstd_decode_huff_stream!(mut out: Array[UInt8], src: Array[UInt8], start_off: Int64, byte_len: Int64, tbl: ZstdHuffTable) -> Result[Unit, IoError]
  br = try ZstdRevBitReader.create(src, start_off, byte_len)
  mb = tbl.max_bits
  mask = (1_u64 << mb.to_u64) - 1_u64
  state = br.read_bits!(mb)
  bits_left = br.bits_remaining + mb
  while bits_left > 0
    idx = (state & mask).to_i64
    sym = tbl.symbols[idx]
    nb = tbl.num_bits[idx]
    return Err(IoError.invalid("invalid Zstd Huffman symbol length 0")) if nb <= 0
    out.push!(sym)
    bits_left -= nb
    break if bits_left <= 0
    extra = br.read_bits!(nb)
    state = ((state << nb.to_u64) | extra) & mask
  end
  Ok(Unit)
end

def zstd_ll_base(code: Int64) -> Int64
  if code <= 15
    code
  else
    tbl = [16, 18, 20, 22, 24, 28, 32, 40, 48, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536]
    tbl[code - 16]
  end
end

def zstd_ll_bits(code: Int64) -> Int64
  if code <= 15
    0
  else
    tbl = [1, 1, 1, 1, 2, 2, 3, 3, 4, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    tbl[code - 16]
  end
end

def zstd_ml_base(code: Int64) -> Int64
  if code <= 31
    code + 3
  else
    tbl = [35, 37, 39, 41, 43, 47, 51, 59, 67, 83, 99, 131, 259, 515, 1027, 2051, 4099, 8195, 16387, 32771, 65539]
    tbl[code - 32]
  end
end

def zstd_ml_bits(code: Int64) -> Int64
  if code <= 31
    0
  else
    tbl = [1, 1, 1, 1, 2, 2, 3, 3, 4, 4, 5, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16]
    tbl[code - 32]
  end
end

pub def zstd_decompress(src: Array[UInt8], max_out: Int64) -> Result[Array[UInt8], IoError]
  return Err(IoError.invalid("max_out must be non-negative")) if max_out < 0
  slen = src.size.to_int
  return Err(IoError.unexpected_eof("Zstd stream shorter than 4 bytes")) if slen < 4

  out = Array[UInt8].new
  pos = 0

  while pos < slen
    return Err(IoError.unexpected_eof("truncated Zstd frame magic")) if pos + 4 > slen
    magic = read_le_u32(src, pos)
    pos += 4

    # Skippable frames: 0x184D2A50..0x184D2A5F
    if magic >= 0x184D2A50_u32 && magic <= 0x184D2A5F_u32
      return Err(IoError.unexpected_eof("truncated Zstd skippable frame size")) if pos + 4 > slen
      skip_len = read_le_u32(src, pos).to_i64
      pos += 4
      return Err(IoError.unexpected_eof("truncated Zstd skippable frame payload")) if pos + skip_len > slen
      pos += skip_len
      next
    end

    if magic != 0xFD2FB528_u32
      return Err(IoError.invalid("invalid Zstd frame magic"))
    end

    return Err(IoError.unexpected_eof("truncated Zstd frame header descriptor")) if pos >= slen
    fhd = src[pos].to_i64
    pos += 1

    fcs_flag = (fhd >> 6) & 3
    single_seg = ((fhd >> 5) & 1) == 1
    reserved = (fhd >> 3) & 1
    has_checksum = ((fhd >> 2) & 1) == 1
    dict_id_flag = fhd & 3
    return Err(IoError.invalid("Zstd frame reserved bit set")) if reserved != 0

    if !single_seg
      return Err(IoError.unexpected_eof("truncated Zstd window descriptor")) if pos >= slen
      pos += 1
    end

    dict_bytes = if dict_id_flag == 0 then 0 elsif dict_id_flag == 1 then 1 elsif dict_id_flag == 2 then 2 else 4 end
    return Err(IoError.unexpected_eof("truncated Zstd dict ID")) if pos + dict_bytes > slen
    pos += dict_bytes

    fcs_bytes = if fcs_flag == 0
      if single_seg then 1 else 0 end
    elsif fcs_flag == 1
      2
    elsif fcs_flag == 2
      4
    else
      8
    end
    return Err(IoError.unexpected_eof("truncated Zstd frame content size")) if pos + fcs_bytes > slen
    has_fcs = fcs_bytes > 0
    expected_fcs = 0
    if fcs_bytes == 1
      expected_fcs = src[pos].to_i64
    elsif fcs_bytes == 2
      expected_fcs = read_le_u16(src, pos).to_i64 + 256
    elsif fcs_bytes == 4
      expected_fcs = read_le_u32(src, pos).to_i64
    elsif fcs_bytes == 8
      expected_fcs = read_le_u64(src, pos).to_i64
    end
    pos += fcs_bytes
    if has_fcs && out.size.to_int + expected_fcs > max_out
      return Err(IoError.invalid("Zstd declared content size exceeds max_out"))
    end

    frame_start_out = out.size.to_int
    prev_huff = ZstdHuffTable.empty
    prev_ll = try zstd_predef_ll_table
    prev_of = try zstd_predef_of_table
    prev_ml = try zstd_predef_ml_table
    has_prev_seq = false
    rep1 = 1
    rep2 = 4
    rep3 = 8

    last_block = false
    while !last_block
      return Err(IoError.unexpected_eof("truncated Zstd block header")) if pos + 3 > slen
      bh = src[pos].to_i64 | (src[pos + 1].to_i64 << 8) | (src[pos + 2].to_i64 << 16)
      pos += 3
      last_block = (bh & 1) == 1
      btype = (bh >> 1) & 3
      bsize = bh >> 3
      return Err(IoError.invalid("Zstd reserved block type 3")) if btype == 3
      return Err(IoError.invalid("Zstd block size exceeds 128 KiB")) if bsize > 131072

      if btype == 0
        # Raw block
        return Err(IoError.unexpected_eof("truncated Zstd raw block")) if pos + bsize > slen
        return Err(IoError.invalid("Zstd output exceeds max_out")) if out.size.to_int + bsize > max_out
        k = 0
        while k < bsize
          out.push!(src[pos + k])
          k += 1
        end
        pos += bsize
      elsif btype == 1
        # RLE block
        return Err(IoError.unexpected_eof("truncated Zstd RLE block")) if pos >= slen
        return Err(IoError.invalid("Zstd output exceeds max_out")) if out.size.to_int + bsize > max_out
        b = src[pos]
        pos += 1
        k = 0
        while k < bsize
          out.push!(b)
          k += 1
        end
      else
        # Compressed block (type 2)
        return Err(IoError.unexpected_eof("truncated Zstd compressed block")) if pos + bsize > slen
        block_end = pos + bsize
        bp = pos

        # 1. Decode Literals Section
        return Err(IoError.unexpected_eof("truncated Zstd literals header")) if bp >= block_end
        lh0 = src[bp].to_i64
        lit_type = lh0 & 3
        size_fmt = (lh0 >> 2) & 3
        literals = Array[UInt8].new

        if lit_type == 0 || lit_type == 1
          # Raw or RLE literals
          regen_size = 0
          if size_fmt == 0 || size_fmt == 2
            regen_size = lh0 >> 3
            bp += 1
          elsif size_fmt == 1
            return Err(IoError.unexpected_eof("truncated Zstd 2-byte lit header")) if bp + 2 > block_end
            regen_size = (lh0 >> 4) | (src[bp + 1].to_i64 << 4)
            bp += 2
          else
            return Err(IoError.unexpected_eof("truncated Zstd 3-byte lit header")) if bp + 3 > block_end
            regen_size = (lh0 >> 4) | (src[bp + 1].to_i64 << 4) | (src[bp + 2].to_i64 << 12)
            bp += 3
          end
          if lit_type == 0
            return Err(IoError.unexpected_eof("truncated Zstd raw literals")) if bp + regen_size > block_end
            k = 0
            while k < regen_size
              literals.push!(src[bp + k])
              k += 1
            end
            bp += regen_size
          else
            return Err(IoError.unexpected_eof("truncated Zstd RLE literal byte")) if bp >= block_end
            lb = src[bp]
            bp += 1
            k = 0
            while k < regen_size
              literals.push!(lb)
              k += 1
            end
          end
        else
          # Compressed (2) or Treeless (3) Huffman literals
          four_streams = true
          regen_size = 0
          comp_size = 0
          if size_fmt == 0
            four_streams = false
            return Err(IoError.unexpected_eof("truncated Zstd comp lit header")) if bp + 3 > block_end
            v = lh0 | (src[bp + 1].to_i64 << 8) | (src[bp + 2].to_i64 << 16)
            regen_size = (v >> 4) & 1023
            comp_size = (v >> 14) & 1023
            bp += 3
          elsif size_fmt == 1
            return Err(IoError.unexpected_eof("truncated Zstd comp lit header")) if bp + 3 > block_end
            v = lh0 | (src[bp + 1].to_i64 << 8) | (src[bp + 2].to_i64 << 16)
            regen_size = (v >> 4) & 1023
            comp_size = (v >> 14) & 1023
            bp += 3
          elsif size_fmt == 2
            return Err(IoError.unexpected_eof("truncated Zstd comp lit header")) if bp + 4 > block_end
            v = read_le_u32(src, bp).to_i64
            regen_size = (v >> 4) & 16383
            comp_size = (v >> 18) & 16383
            bp += 4
          else
            return Err(IoError.unexpected_eof("truncated Zstd comp lit header")) if bp + 5 > block_end
            v = read_le_u32(src, bp).to_u64 | (src[bp + 4].to_u64 << 32_u64)
            regen_size = ((v >> 4_u64) & 262143_u64).to_i64
            comp_size = ((v >> 22_u64) & 262143_u64).to_i64
            bp += 5
          end
          return Err(IoError.unexpected_eof("truncated Zstd compressed literals payload")) if bp + comp_size > block_end
          lit_end = bp + comp_size
          if lit_type == 2
            hres = try zstd_read_huff_table(src, bp, lit_end)
            prev_huff = hres.table
            bp += hres.bytes_read
          else
            return Err(IoError.invalid("Zstd treeless literals without prior Huffman tree")) if !prev_huff.valid
          end
          rem_comp = lit_end - bp
          if !four_streams
            try zstd_decode_huff_stream!(mut literals, src, bp, rem_comp, prev_huff)
          else
            return Err(IoError.unexpected_eof("truncated Zstd 4-stream jump table")) if rem_comp < 6
            s1 = read_le_u16(src, bp).to_i64
            s2 = read_le_u16(src, bp + 2).to_i64
            s3 = read_le_u16(src, bp + 4).to_i64
            s4 = rem_comp - 6 - s1 - s2 - s3
            return Err(IoError.invalid("invalid Zstd 4-stream jump table sizes")) if s4 <= 0
            sp = bp + 6
            try zstd_decode_huff_stream!(mut literals, src, sp, s1, prev_huff)
            sp += s1
            try zstd_decode_huff_stream!(mut literals, src, sp, s2, prev_huff)
            sp += s2
            try zstd_decode_huff_stream!(mut literals, src, sp, s3, prev_huff)
            sp += s3
            try zstd_decode_huff_stream!(mut literals, src, sp, s4, prev_huff)
          end
          return Err(IoError.invalid("Zstd Huffman literals size mismatch")) if literals.size.to_int != regen_size
          bp = lit_end
        end

        # 2. Decode Sequences Section
        return Err(IoError.unexpected_eof("truncated Zstd sequences header")) if bp >= block_end
        nseq_b0 = src[bp].to_i64
        bp += 1
        num_seq = 0
        if nseq_b0 == 0
          num_seq = 0
        elsif nseq_b0 < 128
          num_seq = nseq_b0
        elsif nseq_b0 < 255
          return Err(IoError.unexpected_eof("truncated Zstd 2-byte num_seq")) if bp >= block_end
          num_seq = ((nseq_b0 - 128) << 8) + src[bp].to_i64
          bp += 1
        else
          return Err(IoError.unexpected_eof("truncated Zstd 3-byte num_seq")) if bp + 2 > block_end
          num_seq = read_le_u16(src, bp).to_i64 + 0x7F00
          bp += 2
        end

        lit_pos = 0
        lit_total = literals.size.to_int

        if num_seq > 0
          return Err(IoError.unexpected_eof("truncated Zstd compression modes byte")) if bp >= block_end
          modes = src[bp].to_i64
          bp += 1
          ll_mode = (modes >> 6) & 3
          of_mode = (modes >> 4) & 3
          ml_mode = (modes >> 2) & 3
          return Err(IoError.invalid("Zstd sequence modes reserved bits non-zero")) if (modes & 3) != 0

          # LL table
          if ll_mode == 0
            prev_ll = try zstd_predef_ll_table
          elsif ll_mode == 1
            return Err(IoError.unexpected_eof("truncated LL RLE symbol")) if bp >= block_end
            prev_ll = zstd_build_fse_rle(src[bp].to_i64)
            bp += 1
          elsif ll_mode == 2
            res = try zstd_read_fse_header(src, bp, block_end, 35, 9)
            prev_ll = res.table
            bp += res.bytes_read
          else
            return Err(IoError.invalid("Zstd LL repeat mode without prior table")) if !has_prev_seq
          end

          # OF table
          if of_mode == 0
            prev_of = try zstd_predef_of_table
          elsif of_mode == 1
            return Err(IoError.unexpected_eof("truncated OF RLE symbol")) if bp >= block_end
            prev_of = zstd_build_fse_rle(src[bp].to_i64)
            bp += 1
          elsif of_mode == 2
            res = try zstd_read_fse_header(src, bp, block_end, 31, 8)
            prev_of = res.table
            bp += res.bytes_read
          else
            return Err(IoError.invalid("Zstd OF repeat mode without prior table")) if !has_prev_seq
          end

          # ML table
          if ml_mode == 0
            prev_ml = try zstd_predef_ml_table
          elsif ml_mode == 1
            return Err(IoError.unexpected_eof("truncated ML RLE symbol")) if bp >= block_end
            prev_ml = zstd_build_fse_rle(src[bp].to_i64)
            bp += 1
          elsif ml_mode == 2
            res = try zstd_read_fse_header(src, bp, block_end, 52, 9)
            prev_ml = res.table
            bp += res.bytes_read
          else
            return Err(IoError.invalid("Zstd ML repeat mode without prior table")) if !has_prev_seq
          end
          has_prev_seq = true

          # Execute sequence bitstream (backward)
          br = try ZstdRevBitReader.create(src, bp, block_end - bp)
          ll_st = br.read_bits!(prev_ll.accuracy_log).to_i64
          of_st = br.read_bits!(prev_of.accuracy_log).to_i64
          ml_st = br.read_bits!(prev_ml.accuracy_log).to_i64

          seq_i = 0
          while seq_i < num_seq
            of_code = prev_of.symbols[of_st]
            ml_code = prev_ml.symbols[ml_st]
            ll_code = prev_ll.symbols[ll_st]
            return Err(IoError.invalid("Zstd LL code > 35")) if ll_code > 35
            return Err(IoError.invalid("Zstd ML code > 52")) if ml_code > 52
            return Err(IoError.invalid("Zstd OF code > 31")) if of_code > 31

            of_val = (1 << of_code) + br.read_bits!(of_code).to_i64
            ml_val = zstd_ml_base(ml_code) + br.read_bits!(zstd_ml_bits(ml_code)).to_i64
            ll_val = zstd_ll_base(ll_code) + br.read_bits!(zstd_ll_bits(ll_code)).to_i64

            if seq_i + 1 < num_seq
              ll_st = prev_ll.baselines[ll_st] + br.read_bits!(prev_ll.num_bits[ll_st]).to_i64
              ml_st = prev_ml.baselines[ml_st] + br.read_bits!(prev_ml.num_bits[ml_st]).to_i64
              of_st = prev_of.baselines[of_st] + br.read_bits!(prev_of.num_bits[of_st]).to_i64
            end

            # Resolve repeat offset (RFC 8878 Section 3.1.1.5)
            offset = 0
            if of_val > 3
              offset = of_val - 3
              rep3 = rep2
              rep2 = rep1
              rep1 = offset
            else
              adj = if ll_val == 0 then of_val else of_val - 1 end
              if adj == 0
                offset = rep1
              elsif adj == 1
                offset = rep2
                rep2 = rep1
                rep1 = offset
              elsif adj == 2
                offset = rep3
                rep3 = rep2
                rep2 = rep1
                rep1 = offset
              else
                offset = rep1 - 1
                return Err(IoError.invalid("Zstd repeat offset underflow")) if offset <= 0
                rep3 = rep2
                rep2 = rep1
                rep1 = offset
              end
            end

            # Emit literals
            return Err(IoError.invalid("Zstd sequence literal length exceeds buffer")) if lit_pos + ll_val > lit_total
            return Err(IoError.invalid("Zstd output exceeds max_out")) if out.size.to_int + ll_val + ml_val > max_out
            k = 0
            while k < ll_val
              out.push!(literals[lit_pos + k])
              k += 1
            end
            lit_pos += ll_val

            # Emit match
            cur_out = out.size.to_int
            return Err(IoError.invalid("Zstd match offset out of bounds")) if offset <= 0 || offset > cur_out - frame_start_out
            k = 0
            while k < ml_val
              out.push!(out[cur_out - offset + k])
              k += 1
            end

            seq_i += 1
          end
        end

        # Copy remaining literals
        rem_lits = lit_total - lit_pos
        return Err(IoError.invalid("Zstd output exceeds max_out")) if out.size.to_int + rem_lits > max_out
        k = 0
        while k < rem_lits
          out.push!(literals[lit_pos + k])
          k += 1
        end
        pos = block_end
      end
    end

    frame_out_len = out.size.to_int - frame_start_out
    if has_fcs && frame_out_len != expected_fcs
      return Err(IoError.invalid("Zstd frame content size mismatch"))
    end

    if has_checksum
      return Err(IoError.unexpected_eof("truncated Zstd content checksum")) if pos + 4 > slen
      expected_cksum = read_le_u32(src, pos)
      pos += 4
      frame_bytes = Array[UInt8].with_capacity(frame_out_len.to_size)
      k = 0
      while k < frame_out_len
        frame_bytes.push!(out[frame_start_out + k])
        k += 1
      end
      actual_cksum = (xxh64(frame_bytes, 0_u64) & 0xFFFFFFFF_u64).to_u32
      return Err(IoError.invalid("Zstd XXH64 content checksum mismatch")) if actual_cksum != expected_cksum
    end
  end

  Ok(out)
end

# Forward bit writer (LSB-first) for Zstd backward bitstreams (reversed when finalized)
struct ZstdBitBuf
  bits: Array[UInt8]
end

impl ZstdBitBuf
  def create -> ZstdBitBuf
    ZstdBitBuf.new(bits: Array[UInt8].new)
  end

  def push_bits_lsb!(val: UInt64, n: Int64)
    i = 0
    while i < n
      @bits.push!(((val >> i.to_u64) & 1_u64).to_u8)
      i += 1
    end
  end

  def finish_to_bytes -> Array[UInt8]
    # Add sentinel '1' bit at the end
    @bits.push!(1_u8)
    nbits = @bits.size.to_int
    nbytes = (nbits + 7) / 8
    out = Array[UInt8].with_capacity(nbytes.to_size)
    bi = 0
    while bi < nbytes
      b = 0_u8
      k = 0
      while k < 8
        idx = bi * 8 + k
        if idx < nbits && @bits[idx] != 0_u8
          b = b | (1_u8 << k.to_u8)
        end
        k += 1
      end
      out.push!(b)
      bi += 1
    end
    out
  end
end

def zstd_ll_encode_code(ll: Int64) -> Int64
  return ll if ll <= 15
  c = 16
  while c < 35
    if ll < zstd_ll_base(c + 1)
      return c
    end
    c += 1
  end
  35
end

def zstd_ml_encode_code(ml: Int64) -> Int64
  return ml - 3 if ml <= 34
  c = 32
  while c < 52
    if ml < zstd_ml_base(c + 1)
      return c
    end
    c += 1
  end
  52
end

def zstd_of_encode_code(of_val: Int64) -> Int64
  c = 0
  v = of_val
  while v > 1
    v = v >> 1
    c += 1
  end
  c
end

# Find a valid FSE state `st` in `tbl` that emits `sym` and transitions into `target_state`
def zstd_fse_find_prev_state(tbl: ZstdFseTable, sym: Int64, target_state: Int64) -> Int64
  tsz = tbl.symbols.size.to_int
  st = 0
  while st < tsz
    if tbl.symbols[st] == sym
      nb = tbl.num_bits[st]
      bl = tbl.baselines[st]
      span = 1 << nb
      if target_state >= bl && target_state < bl + span
        return st
      end
    end
    st += 1
  end
  -1
end

def zstd_fse_find_any_state(tbl: ZstdFseTable, sym: Int64) -> Int64
  tsz = tbl.symbols.size.to_int
  st = 0
  while st < tsz
    return st if tbl.symbols[st] == sym
    st += 1
  end
  -1
end

struct ZstdSeq
  ll: Int64
  of_val: Int64
  ml: Int64
end

def zstd_try_compress_block(data: Array[UInt8], start_off: Int64, blen: Int64) -> Option[Array[UInt8]]
  return None if blen < 16

  # Simple fast LZ77 match finder within block (hash table of 4-byte prefixes)
  ht_size = 4096
  ht = Array[Int64].with_capacity(ht_size.to_size)
  i = 0
  while i < ht_size
    ht.push!(-1)
    i += 1
  end

  lits = Array[UInt8].new
  seqs = Array[ZstdSeq].new
  anchor = 0
  p = 0
  limit = blen - 4

  while p <= limit
    h = (((data[start_off + p].to_u64 * 2654435761_u64) ^ (data[start_off + p + 1].to_u64 << 8_u64) ^ (data[start_off + p + 2].to_u64 << 16_u64) ^ (data[start_off + p + 3].to_u64 << 24_u64)) & 4095_u64).to_i64
    cand = ht[h]
    ht[h] = p
    if cand >= 0 && p - cand <= 65535 &&
       data[start_off + cand] == data[start_off + p] &&
       data[start_off + cand + 1] == data[start_off + p + 1] &&
       data[start_off + cand + 2] == data[start_off + p + 2] &&
       data[start_off + cand + 3] == data[start_off + p + 3]
      ml = 4
      max_ml = blen - p
      max_ml = 65538 if max_ml > 65538
      while ml < max_ml && data[start_off + cand + ml] == data[start_off + p + ml]
        ml += 1
      end
      ll = p - anchor
      k = anchor
      while k < p
        lits.push!(data[start_off + k])
        k += 1
      end
      offset = p - cand
      seqs.push!(ZstdSeq.new(ll: ll, of_val: offset + 3, ml: ml))
      p += ml
      anchor = p
    else
      p += 1
    end
  end

  return None if seqs.size.to_int == 0

  # Remaining trailing literals
  k = anchor
  while k < blen
    lits.push!(data[start_off + k])
    k += 1
  end

  # Encode sequences using predefined FSE tables (RFC 8878)
  ll_tbl = zstd_predef_ll_table or return None
  of_tbl = zstd_predef_of_table or return None
  ml_tbl = zstd_predef_ml_table or return None

  nseq = seqs.size.to_int
  return None if nseq > 32000

  # Walk sequences backwards to compute FSE states & extra bits
  bb = ZstdBitBuf.create
  last_s = seqs[nseq - 1]
  ll_c = zstd_ll_encode_code(last_s.ll)
  ml_c = zstd_ml_encode_code(last_s.ml)
  of_c = zstd_of_encode_code(last_s.of_val)
  return None if of_c > 28

  ll_st = zstd_fse_find_any_state(ll_tbl, ll_c)
  ml_st = zstd_fse_find_any_state(ml_tbl, ml_c)
  of_st = zstd_fse_find_any_state(of_tbl, of_c)
  return None if ll_st < 0 || ml_st < 0 || of_st < 0

  # Emit last sequence extra bits in reverse read order: LL, ML, OF
  # (Decoder reads forward from top of stack: OF, ML, LL)
  bb.push_bits_lsb!((last_s.ll - zstd_ll_base(ll_c)).to_u64, zstd_ll_bits(ll_c))
  bb.push_bits_lsb!((last_s.ml - zstd_ml_base(ml_c)).to_u64, zstd_ml_bits(ml_c))
  bb.push_bits_lsb!((last_s.of_val - (1 << of_c)).to_u64, of_c)

  si = nseq - 2
  while si >= 0
    s = seqs[si]
    lc = zstd_ll_encode_code(s.ll)
    mc = zstd_ml_encode_code(s.ml)
    oc = zstd_of_encode_code(s.of_val)
    return None if oc > 28

    prev_ll_st = zstd_fse_find_prev_state(ll_tbl, lc, ll_st)
    prev_ml_st = zstd_fse_find_prev_state(ml_tbl, mc, ml_st)
    prev_of_st = zstd_fse_find_prev_state(of_tbl, oc, of_st)
    return None if prev_ll_st < 0 || prev_ml_st < 0 || prev_of_st < 0

    # Decoder after reading extra bits for seq `si` updates: LL, ML, OF
    # So push backwards: OF update, ML update, LL update
    bb.push_bits_lsb!((of_st - of_tbl.baselines[prev_of_st]).to_u64, of_tbl.num_bits[prev_of_st])
    bb.push_bits_lsb!((ml_st - ml_tbl.baselines[prev_ml_st]).to_u64, ml_tbl.num_bits[prev_ml_st])
    bb.push_bits_lsb!((ll_st - ll_tbl.baselines[prev_ll_st]).to_u64, ll_tbl.num_bits[prev_ll_st])

    # Decoder reads extra bits: OF, ML, LL -> push backwards: LL, ML, OF
    bb.push_bits_lsb!((s.ll - zstd_ll_base(lc)).to_u64, zstd_ll_bits(lc))
    bb.push_bits_lsb!((s.ml - zstd_ml_base(mc)).to_u64, zstd_ml_bits(mc))
    bb.push_bits_lsb!((s.of_val - (1 << oc)).to_u64, oc)

    ll_st = prev_ll_st
    ml_st = prev_ml_st
    of_st = prev_of_st
    si -= 1
  end

  # Decoder reads initial states: LL, OF, ML -> push backwards: ML, OF, LL
  bb.push_bits_lsb!(ml_st.to_u64, ml_tbl.accuracy_log)
  bb.push_bits_lsb!(of_st.to_u64, of_tbl.accuracy_log)
  bb.push_bits_lsb!(ll_st.to_u64, ll_tbl.accuracy_log)

  seq_bs = bb.finish_to_bytes

  # Assemble compressed block payload: Raw literals + Sequences
  out = Array[UInt8].new
  lsize = lits.size.to_int
  if lsize < 32
    out.push!((lsize << 3).to_u8) # lit_type=0, size_fmt=0
  elsif lsize < 4096
    out.push!((4 | ((lsize & 15) << 4)).to_u8) # lit_type=0, size_fmt=1
    out.push!(((lsize >> 4) & 255).to_u8)
  else
    out.push!((12 | ((lsize & 15) << 4)).to_u8) # lit_type=0, size_fmt=3
    out.push!(((lsize >> 4) & 255).to_u8)
    out.push!(((lsize >> 12) & 255).to_u8)
  end
  k = 0
  while k < lsize
    out.push!(lits[k])
    k += 1
  end

  # Sequences header
  if nseq < 128
    out.push!(nseq.to_u8)
  else
    out.push!((128 + (nseq >> 8)).to_u8)
    out.push!((nseq & 255).to_u8)
  end
  out.push!(0_u8) # all 3 predefined FSE modes (LL=0, OF=0, ML=0)

  k = 0
  sblen = seq_bs.size.to_int
  while k < sblen
    out.push!(seq_bs[k])
    k += 1
  end

  if out.size.to_int < blen
    Some(out)
  else
    None
  end
end

pub def zstd_compress(data: Array[UInt8]) -> Array[UInt8]
  total = data.size.to_int
  out = Array[UInt8].new

  # Frame Magic (0xFD2FB528)
  push_le_u32!(mut out, 0xFD2FB528_u32)

  # Frame Header Descriptor: Single_Segment=1 (0x20) + Content_Checksum=1 (0x04)
  if total < 256
    out.push!(0x24_u8) # FCS_Flag=0 (1-byte FCS), Single_Segment=1, Checksum=1
    out.push!(total.to_u8)
  elsif total < 65792
    out.push!(0x64_u8) # FCS_Flag=1 (2-byte FCS + 256), Single_Segment=1, Checksum=1
    push_le_u16!(mut out, (total - 256).to_u16)
  else
    out.push!(0xA4_u8) # FCS_Flag=2 (4-byte FCS), Single_Segment=1, Checksum=1
    push_le_u32!(mut out, total.to_u32)
  end

  if total == 0
    # Empty final Raw block (last=1, type=0, size=0 -> header = 1)
    out.push!(1_u8)
    out.push!(0_u8)
    out.push!(0_u8)
  else
    block_max = 131072
    off = 0
    while off < total
      blen = total - off
      blen = block_max if blen > block_max
      is_last = (off + blen) >= total
      last_bit = if is_last then 1 else 0 end

      # Check if entire block is a single repeated byte (RLE block)
      all_same = blen >= 4
      if all_same
        first_b = data[off]
        k = 1
        while k < blen
          if data[off + k] != first_b
            all_same = false
            break
          end
          k += 1
        end
      end

      if all_same
        bh = last_bit | (1 << 1) | (blen << 3)
        out.push!((bh & 255).to_u8)
        out.push!(((bh >> 8) & 255).to_u8)
        out.push!(((bh >> 16) & 255).to_u8)
        out.push!(data[off])
      else
        match zstd_try_compress_block(data, off, blen)
          when Some(comp)
            clen = comp.size.to_int
            bh = last_bit | (2 << 1) | (clen << 3)
            out.push!((bh & 255).to_u8)
            out.push!(((bh >> 8) & 255).to_u8)
            out.push!(((bh >> 16) & 255).to_u8)
            k = 0
            while k < clen
              out.push!(comp[k])
              k += 1
            end
          when None
            bh = last_bit | (0 << 1) | (blen << 3)
            out.push!((bh & 255).to_u8)
            out.push!(((bh >> 8) & 255).to_u8)
            out.push!(((bh >> 16) & 255).to_u8)
            k = 0
            while k < blen
              out.push!(data[off + k])
              k += 1
            end
        end
      end
      off += blen
    end
  end

  cksum = (xxh64(data, 0_u64) & 0xFFFFFFFF_u64).to_u32
  push_le_u32!(mut out, cksum)
  out
end

pub def tarzst_pack(entries: Array[TarEntry]) -> Result[Array[UInt8], IoError]
  tar = try tar_pack(entries)
  Ok(zstd_compress(tar))
end

pub def tarzst_unpack(archive: Array[UInt8], max_out: Int64) -> Result[Array[TarEntry], IoError]
  tar = try zstd_decompress(archive, max_out)
  tar_unpack(tar)
end
