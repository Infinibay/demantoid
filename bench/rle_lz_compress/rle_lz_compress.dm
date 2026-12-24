# Compression Benchmark: Fast LZ77/LZ4-style hash-table compressor + decompressor
# 8 MiB structured repetitive byte buffer, repeated 4 times with round-trip verification.

module BenchRleLzCompress

def lz_compress!(src: Array[UInt8], src_len: Int64, mut dst: Array[UInt8], mut ht: Array[Int32]) -> Int64
  hi = 0
  while hi < 4096
    ht[hi] = -1_i32
    hi += 1
  end

  anchor = 0
  pos = 0
  limit = src_len - 12
  out_pos = 0

  while pos < limit
    v = src[pos].to_u32 |
        (src[pos + 1].to_u32 << 8_u32) |
        (src[pos + 2].to_u32 << 16_u32) |
        (src[pos + 3].to_u32 << 24_u32)
    h = (((v * 2654435761_u32) >> 20_u32) & 4095_u32).to_i64
    cand = ht[h].to_i64
    ht[h] = pos.to_i32

    if cand >= 0 && (pos - cand) <= 65535 && (pos - cand) > 0 &&
       src[cand] == src[pos] && src[cand + 1] == src[pos + 1] &&
       src[cand + 2] == src[pos + 2] && src[cand + 3] == src[pos + 3]
      mlen = 4
      while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]
        mlen += 1
      end

      lit_len = pos - anchor
      m_code = mlen - 4
      tok_lit = lit_len < 15 ? lit_len : 15
      tok_mat = m_code < 15 ? m_code : 15
      dst[out_pos] = ((tok_lit << 4) | tok_mat).to_u8
      out_pos += 1

      if lit_len >= 15
        rem = lit_len - 15
        while rem >= 255
          dst[out_pos] = 255_u8
          out_pos += 1
          rem -= 255
        end
        dst[out_pos] = rem.to_u8
        out_pos += 1
      end

      k = 0
      while k < lit_len
        dst[out_pos] = src[anchor + k]
        out_pos += 1
        k += 1
      end

      offset = pos - cand
      dst[out_pos] = (offset & 255).to_u8
      dst[out_pos + 1] = ((offset >> 8) & 255).to_u8
      out_pos += 2

      if m_code >= 15
        rem = m_code - 15
        while rem >= 255
          dst[out_pos] = 255_u8
          out_pos += 1
          rem -= 255
        end
        dst[out_pos] = rem.to_u8
        out_pos += 1
      end

      pos += mlen
      anchor = pos
    else
      pos += 1
    end
  end

  lit_len = src_len - anchor
  tok_lit = lit_len < 15 ? lit_len : 15
  dst[out_pos] = (tok_lit << 4).to_u8
  out_pos += 1
  if lit_len >= 15
    rem = lit_len - 15
    while rem >= 255
      dst[out_pos] = 255_u8
      out_pos += 1
      rem -= 255
    end
    dst[out_pos] = rem.to_u8
    out_pos += 1
  end
  k = 0
  while k < lit_len
    dst[out_pos] = src[anchor + k]
    out_pos += 1
    k += 1
  end

  out_pos
end

def lz_decompress!(comp: Array[UInt8], comp_len: Int64, mut dst: Array[UInt8]) -> Int64
  ip = 0
  op = 0

  while ip < comp_len
    tok = comp[ip].to_i64
    ip += 1

    lit_len = tok >> 4
    if lit_len == 15
      while true
        b = comp[ip].to_i64
        ip += 1
        lit_len += b
        break if b != 255
      end
    end

    k = 0
    while k < lit_len
      dst[op] = comp[ip]
      op += 1
      ip += 1
      k += 1
    end
    break if ip >= comp_len

    offset = comp[ip].to_i64 | (comp[ip + 1].to_i64 << 8)
    ip += 2

    m_code = tok & 15
    mlen = m_code + 4
    if m_code == 15
      while true
        b = comp[ip].to_i64
        ip += 1
        mlen += b
        break if b != 255
      end
    end

    mpos = op - offset
    k = 0
    while k < mlen
      dst[op] = dst[mpos]
      op += 1
      mpos += 1
      k += 1
    end
  end

  op
end

def main
  buf_len = 8 * 1024 * 1024
  comp_cap = buf_len + buf_len / 16 + 64

  mut src = Array[UInt8].with_capacity(buf_len.to_u64)
  mut comp = Array[UInt8].with_capacity(comp_cap.to_u64)
  mut decomp = Array[UInt8].with_capacity(buf_len.to_u64)
  mut ht = Array[Int32].with_capacity(4096_u64)

  state = 0x12345678_u32
  i = 0
  while i < buf_len
    if (i & 63) < 40
      src.push!((((i & 31) + ((i >> 10) & 15) * 3) & 255).to_u8)
    else
      state = state ^ (state << 13_u32)
      state = state ^ (state >> 17_u32)
      state = state ^ (state << 5_u32)
      src.push!((state & 255_u32).to_u8)
    end
    decomp.push!(0_u8)
    i += 1
  end

  i = 0
  while i < comp_cap
    comp.push!(0_u8)
    i += 1
  end

  i = 0
  while i < 4096
    ht.push!(-1_i32)
    i += 1
  end

  last_comp_len = 0
  mismatches = 0
  rep = 0
  while rep < 4
    last_comp_len = lz_compress!(src, buf_len, mut comp, mut ht)
    dec_len = lz_decompress!(comp, last_comp_len, mut decomp)
    if dec_len != buf_len
      mismatches += 1
    end
    i = 0
    while i < buf_len
      if decomp[i] != src[i]
        mismatches += 1
      end
      i += 1
    end
    rep += 1
  end

  checksum = 14695981039346656037_u64
  i = 0
  while i < last_comp_len
    checksum = checksum ^ comp[i].to_u64
    checksum = checksum * 1099511628211_u64
    i += 1
  end

  puts "#{last_comp_len} #{mismatches} #{checksum}"
end
