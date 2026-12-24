# Kostya Benchmark: Base64 Encode + Decode
# Encodes and decodes a 3 MiB buffer 15 times, verifying round-trip checksum.

module BenchBase64

def b64_encode!(src: Array[UInt8], enc_tbl: Array[UInt8], mut dst: Array[UInt8]) -> Int64
  len = src.len
  i = 0
  o = 0
  while i + 3 <= len
    v = (src[i].to_u32 << 16_u32) | (src[i + 1].to_u32 << 8_u32) | src[i + 2].to_u32
    dst[o]     = enc_tbl[((v >> 18_u32) & 63_u32).to_i64]
    dst[o + 1] = enc_tbl[((v >> 12_u32) & 63_u32).to_i64]
    dst[o + 2] = enc_tbl[((v >> 6_u32) & 63_u32).to_i64]
    dst[o + 3] = enc_tbl[(v & 63_u32).to_i64]
    i += 3
    o += 4
  end
  o
end

def b64_decode!(src: Array[UInt8], len: Int64, dec_tbl: Array[UInt8], mut dst: Array[UInt8]) -> Int64
  i = 0
  o = 0
  while i + 4 <= len
    v = (dec_tbl[src[i].to_i64].to_u32 << 18_u32) |
        (dec_tbl[src[i + 1].to_i64].to_u32 << 12_u32) |
        (dec_tbl[src[i + 2].to_i64].to_u32 << 6_u32) |
        dec_tbl[src[i + 3].to_i64].to_u32
    dst[o]     = ((v >> 16_u32) & 255_u32).to_u8
    dst[o + 1] = ((v >> 8_u32) & 255_u32).to_u8
    dst[o + 2] = (v & 255_u32).to_u8
    i += 4
    o += 3
  end
  o
end

def main
  alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
  mut enc_tbl = Array[UInt8].with_capacity(64_u64)
  mut dec_tbl = Array[UInt8].with_capacity(256_u64)
  i = 0
  while i < 256
    dec_tbl.push!(0_u8)
    i += 1
  end
  i = 0
  while i < 64
    c = alphabet[i]
    enc_tbl.push!(c)
    dec_tbl[c.to_i64] = i.to_u8
    i += 1
  end

  n = 3 * 1024 * 1024
  enc_len = (n / 3) * 4

  mut src = Array[UInt8].with_capacity(n.to_u64)
  mut enc = Array[UInt8].with_capacity(enc_len.to_u64)
  mut dec = Array[UInt8].with_capacity(n.to_u64)

  i = 0
  while i < n
    src.push!(((i * 31 + 17) & 255).to_u8)
    dec.push!(0_u8)
    i += 1
  end
  i = 0
  while i < enc_len
    enc.push!(0_u8)
    i += 1
  end

  total_enc: UInt64 = 0_u64
  total_dec: UInt64 = 0_u64
  rep = 0
  while rep < 15
    el = b64_encode!(src, enc_tbl, mut enc)
    dl = b64_decode!(enc, el, dec_tbl, mut dec)
    total_enc += el.to_u64 + enc[rep].to_u64 + enc[el - 1].to_u64
    total_dec += dl.to_u64 + dec[rep].to_u64 + dec[dl - 1].to_u64
    rep += 1
  end

  puts "#{total_enc} #{total_dec}"
end
