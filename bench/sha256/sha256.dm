# Classic Crypto/Bitwise Benchmark: Pure SHA-256 (32 MiB)
# Hashes a 1 MiB deterministic buffer 32 times using standard FIPS 180-4 rounds.

module BenchSha256

def rotr32(x: UInt32, n: UInt32) -> UInt32
  (x >> n) | (x << (32_u32 - n))
end

def sha256_compress!(mut state: Array[UInt32], k_tbl: Array[UInt32], buf: Array[UInt8], off: Int64, mut w: Array[UInt32])
  i = 0
  while i < 16
    j = off + i * 4
    w[i] = (buf[j].to_u32 << 24_u32) |
           (buf[j + 1].to_u32 << 16_u32) |
           (buf[j + 2].to_u32 << 8_u32) |
           buf[j + 3].to_u32
    i += 1
  end

  i = 16
  while i < 64
    s0 = rotr32(w[i - 15], 7_u32) ^ rotr32(w[i - 15], 18_u32) ^ (w[i - 15] >> 3_u32)
    s1 = rotr32(w[i - 2], 17_u32) ^ rotr32(w[i - 2], 19_u32) ^ (w[i - 2] >> 10_u32)
    w[i] = w[i - 16] + s0 + w[i - 7] + s1
    i += 1
  end

  a = state[0]
  b = state[1]
  c = state[2]
  d = state[3]
  e = state[4]
  f = state[5]
  g = state[6]
  h = state[7]

  i = 0
  while i < 64
    s1 = rotr32(e, 6_u32) ^ rotr32(e, 11_u32) ^ rotr32(e, 25_u32)
    ch = (e & f) ^ ((e ^ 0xFFFFFFFF_u32) & g)
    temp1 = h + s1 + ch + k_tbl[i] + w[i]
    s0 = rotr32(a, 2_u32) ^ rotr32(a, 13_u32) ^ rotr32(a, 22_u32)
    maj = (a & b) ^ (a & c) ^ (b & c)
    temp2 = s0 + maj

    h = g
    g = f
    f = e
    e = d + temp1
    d = c
    c = b
    b = a
    a = temp1 + temp2
    i += 1
  end

  state[0] = state[0] + a
  state[1] = state[1] + b
  state[2] = state[2] + c
  state[3] = state[3] + d
  state[4] = state[4] + e
  state[5] = state[5] + f
  state[6] = state[6] + g
  state[7] = state[7] + h
end

def main
  k_tbl = [
    0x428a2f98_u32, 0x71374491_u32, 0xb5c0fbcf_u32, 0xe9b5dba5_u32,
    0x3956c25b_u32, 0x59f111f1_u32, 0x923f82a4_u32, 0xab1c5ed5_u32,
    0xd807aa98_u32, 0x12835b01_u32, 0x243185be_u32, 0x550c7dc3_u32,
    0x72be5d74_u32, 0x80deb1fe_u32, 0x9bdc06a7_u32, 0xc19bf174_u32,
    0xe49b69c1_u32, 0xefbe4786_u32, 0x0fc19dc6_u32, 0x240ca1cc_u32,
    0x2de92c6f_u32, 0x4a7484aa_u32, 0x5cb0a9dc_u32, 0x76f988da_u32,
    0x983e5152_u32, 0xa831c66d_u32, 0xb00327c8_u32, 0xbf597fc7_u32,
    0xc6e00bf3_u32, 0xd5a79147_u32, 0x06ca6351_u32, 0x14292967_u32,
    0x27b70a85_u32, 0x2e1b2138_u32, 0x4d2c6dfc_u32, 0x53380d13_u32,
    0x650a7354_u32, 0x766a0abb_u32, 0x81c2c92e_u32, 0x92722c85_u32,
    0xa2bfe8a1_u32, 0xa81a664b_u32, 0xc24b8b70_u32, 0xc76c51a3_u32,
    0xd192e819_u32, 0xd6990624_u32, 0xf40e3585_u32, 0x106aa070_u32,
    0x19a4c116_u32, 0x1e376c08_u32, 0x2748774c_u32, 0x34b0bcb5_u32,
    0x391c0cb3_u32, 0x4ed8aa4a_u32, 0x5b9cca4f_u32, 0x682e6ff3_u32,
    0x748f82ee_u32, 0x78a5636f_u32, 0x84c87814_u32, 0x8cc70208_u32,
    0x90befffa_u32, 0xa4506ceb_u32, 0xbef9a3f7_u32, 0xc67178f2_u32
  ]

  buf_len = 1024 * 1024
  mut buf = Array[UInt8].with_capacity(buf_len.to_u64)
  i = 0
  while i < buf_len
    buf.push!(((i * 131 + 7) & 255).to_u8)
    i += 1
  end

  mut state = [
    0x6a09e667_u32, 0xbb67ae85_u32, 0x3c6ef372_u32, 0xa54ff53a_u32,
    0x510e527f_u32, 0x9b05688c_u32, 0x1f83d9ab_u32, 0x5be0cd19_u32
  ]
  mut w = Array[UInt32].with_capacity(64_u64)
  i = 0
  while i < 64
    w.push!(0_u32)
    i += 1
  end

  rep = 0
  while rep < 32
    off = 0
    while off < buf_len
      sha256_compress!(mut state, k_tbl, buf, off, mut w)
      off += 64
    end
    rep += 1
  end

  puts "#{state[0]} #{state[1]} #{state[2]} #{state[3]} #{state[4]} #{state[5]} #{state[6]} #{state[7]}"
end
