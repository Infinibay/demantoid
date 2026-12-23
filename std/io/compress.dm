# Demantoid Standard Library — Compression & TAR/TAR.GZ Archives
# 100% pure Demantoid with zero external C library dependencies:
#   - PackBits-style RLE codec (`rle_compress`, `rle_decompress`)
#   - LZ4 block codec (`lz4_compress`, `lz4_decompress`)
#   - RFC 1951 DEFLATE: stored blocks (btype=0), fixed Huffman (btype=1), AND full canonical Dynamic Huffman (btype=2)
#   - RFC 1952 Gzip framing with zero-copy CRC32 (`checksum.crc32_ieee(data.as_bytes)`)
#   - RFC 1950 Zlib framing with zero-copy Adler32 (`checksum.adler32(data.as_bytes)`)
#   - POSIX ustar TAR & TAR.GZ archives (zip-slip hardened + formally verified alignment)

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

pub def tar_safe_path?(p: Str) -> Bool
  len = p.size.to_int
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
  pub def file(name: Str, data: Array[UInt8]) -> TarEntry
    copy = data.as_bytes.to_array
    sz = copy.size.to_int
    TarEntry.new(name: name.to_string, size: sz, mode: 420, mtime: 0, typeflag: 48_u8, data: take copy)
  end

  pub def text_file(name: Str, content: Str) -> TarEntry
    arr = content.as_bytes.to_array
    n = arr.size.to_int
    TarEntry.new(name: name.to_string, size: n, mode: 420, mtime: 0, typeflag: 48_u8, data: take arr)
  end

  pub def dir(name: Str) -> TarEntry
    empty = Array[UInt8].new
    TarEntry.new(name: name.to_string, size: 0, mode: 493, mtime: 0, typeflag: 53_u8, data: take empty)
  end

  pub def is_dir? -> Bool
    @typeflag == 53_u8
  end

  pub def data_as_string -> String
    n = @data.size.to_int
    return "" if n == 0
    buf = StringBuf.with_capacity(@data.size)
    i = 0
    while i < n
      buf.push_byte!(@data[i])
      i += 1
    end
    buf.freeze
  end
end

def tar_write_str_field!(mut hdr: Array[UInt8], off: Int64, max_len: Int64, s: Str)
  slen = s.size.to_int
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
  buf = StringBuf.with_capacity(max_len.to_size)
  i = 0
  while i < max_len
    b = archive[off + i]
    break if b == 0_u8
    buf.push_byte!(b)
    i += 1
  end
  buf.freeze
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
    buf = StringBuf.with_capacity(prefix.size + name.size + 2)
    buf << prefix
    buf.push_byte!(47_u8)
    buf << name
    buf.freeze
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
    if entries[idx].name.size.to_int > 100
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

pub def tar_extract_entry(archive: Array[UInt8], target_name: Str) -> Result[TarEntry, IoError]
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
