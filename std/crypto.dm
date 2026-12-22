# Demantoid Standard Library — Production Cryptography Suite (Pure Demantoid, Zero TCB)
# Preserves all v0.2 APIs (FNV-1a, DJB2, ct_eq?, sha256_hex, hmac_sha256_hex) and adds:
#   - Streaming Sha256Hasher, sha256_bytes, hmac_sha256_bytes
#   - SHA-512 (FIPS 180-4): Sha512Hasher, sha512_bytes, sha512_hex
#   - HMAC-SHA512 (RFC 2104 / RFC 4231): hmac_sha512_bytes, hmac_sha512_hex
#   - HKDF-SHA256 (RFC 5869): hkdf_sha256_extract, hkdf_sha256_expand, hkdf_sha256, hkdf_sha256_hex
#   - PBKDF2-HMAC-SHA256 (RFC 2898 / 6070): pbkdf2_sha256, pbkdf2_sha256_hex
#   - BLAKE2s-256 (RFC 7693): Blake2sHasher, blake2s_bytes, blake2s_hex
#   - SHA-1 (FIPS 180-4 / RFC 6455 WebSocket handshake): Sha1Hasher, sha1_bytes, sha1_hex
#   - ChaCha20 + Poly1305 + ChaCha20-Poly1305 AEAD (RFC 8439)
#   - Constant-time comparisons & secret zeroization (crypto_zeroize_u8!)

module StdCrypto

# ============================================================================
# Lean 4 Verified Cryptographic Padding & Framing Kernels
# ============================================================================

pub verified total def crypto_sha256_padded_len(msg_len: UInt64) -> res: UInt64
  requires msg_len <= 1000000000
  ensures  res >= msg_len + 9 && (res % 64) == 0

  rem = (msg_len + 9) % 64
  if rem == 0
    msg_len + 9
  else
    msg_len + 9 + (64 - rem)
  end
end

pub verified total def crypto_sha512_padded_len(msg_len: UInt64) -> res: UInt64
  requires msg_len <= 1000000000
  ensures  res >= msg_len + 17 && (res % 128) == 0

  rem = (msg_len + 17) % 128
  if rem == 0
    msg_len + 17
  else
    msg_len + 17 + (128 - rem)
  end
end

pub verified total def crypto_pad16_len(len: UInt64) -> res: UInt64
  requires len <= 1000000000
  ensures  res < 16 && ((len + res) % 16) == 0

  rem = len % 16
  if rem == 0
    0
  else
    16 - rem
  end
end

pub verified total def crypto_hkdf_blocks(out_len: Int64) -> res: Int64
  requires out_len >= 0 && out_len <= 8160
  ensures  res >= 0 && res <= 255

  if out_len == 0
    0
  else
    (out_len + 31) / 32
  end
end

# ============================================================================
# Non-Cryptographic Fast Hashes & Constant-Time / Hygiene Utilities
# ============================================================================

pub def fnv1a_64(data: Bytes) -> UInt64
  h: UInt64 = 0xcbf29ce484222325_u64
  prime: UInt64 = 0x100000001b3_u64
  len = data.size.to_int
  i = 0
  while i < len
    h = (h ^ data.byte_at(i).to_u64) * prime
    i += 1
  end
  h
end

pub def fnv1a_32(data: Bytes) -> UInt32
  h: UInt32 = 0x811c9dc5_u32
  prime: UInt32 = 0x01000193_u32
  len = data.size.to_int
  i = 0
  while i < len
    h = (h ^ data.byte_at(i).to_u32) * prime
    i += 1
  end
  h
end

pub def djb2_64(data: Bytes) -> UInt64
  h: UInt64 = 5381_u64
  len = data.size.to_int
  i = 0
  while i < len
    h = ((h << 5_u64) + h) + data.byte_at(i).to_u64
    i += 1
  end
  h
end

# Constant-time equality over equal-length byte slices (never short-circuits on byte mismatch)
pub def ct_eq?(a: Bytes, b: Bytes) -> Bool
  la = a.size.to_int
  lb = b.size.to_int
  return false if la != lb
  diff: UInt8 = 0_u8
  i = 0
  while i < la
    diff = diff | (a.byte_at(i) ^ b.byte_at(i))
    i += 1
  end
  diff == 0_u8
end

pub def crypto_ct_eq_arr?(a: Array[UInt8], b: Array[UInt8]) -> Bool
  la = a.size.to_int
  lb = b.size.to_int
  return false if la != lb
  diff: UInt8 = 0_u8
  i = 0
  while i < la
    diff = diff | (a[i] ^ b[i])
    i += 1
  end
  diff == 0_u8
end

pub def crypto_ct_eq_fixed16?(a: FixedArray[UInt8, 16], b: FixedArray[UInt8, 16]) -> Bool
  diff: UInt8 = 0_u8
  i = 0
  while i < 16
    diff = diff | (a[i] ^ b[i])
    i += 1
  end
  diff == 0_u8
end

# Scrub secret byte arrays to zero in-place
pub def crypto_zeroize_u8!(mut buf: Array[UInt8])
  n = buf.size.to_int
  i = 0
  while i < n
    buf[i] = 0_u8
    i += 1
  end
end

pub def crypto_zeroize_fixed32!(mut buf: FixedArray[UInt8, 32])
  i = 0
  while i < 32
    buf[i] = 0_u8
    i += 1
  end
end

pub def crypto_zeroize_fixed64!(mut buf: FixedArray[UInt8, 64])
  i = 0
  while i < 64
    buf[i] = 0_u8
    i += 1
  end
end

# ============================================================================
# Shared Bitwise & Hex Conversion Helpers
# ============================================================================

def crypto_rotr32(x: UInt32, n: UInt32) -> UInt32
  (x >> n) | (x << (32_u32 - n))
end

def crypto_rotl32(x: UInt32, n: UInt32) -> UInt32
  (x << n) | (x >> (32_u32 - n))
end

def crypto_rotr64(x: UInt64, n: UInt64) -> UInt64
  (x >> n) | (x << (64_u64 - n))
end

def crypto_hex_nibble_lower(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

def crypto_hex_val(ch: UInt8) -> Int64
  if ch >= 48_u8 && ch <= 57_u8
    (ch - 48_u8).to_i64
  elsif ch >= 97_u8 && ch <= 102_u8
    (ch - 87_u8).to_i64
  elsif ch >= 65_u8 && ch <= 70_u8
    (ch - 55_u8).to_i64
  else
    -1
  end
end

pub def crypto_bytes_to_hex(data: Array[UInt8]) -> String
  n = data.size.to_int
  buf = StringBuf.with_capacity((n * 2).to_u64)
  i = 0
  while i < n
    b = data[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def crypto_fixed16_to_hex(d: FixedArray[UInt8, 16]) -> String
  buf = StringBuf.with_capacity(32)
  i = 0
  while i < 16
    b = d[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def crypto_fixed20_to_hex(d: FixedArray[UInt8, 20]) -> String
  buf = StringBuf.with_capacity(40)
  i = 0
  while i < 20
    b = d[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def crypto_fixed32_to_hex(d: FixedArray[UInt8, 32]) -> String
  buf = StringBuf.with_capacity(64)
  i = 0
  while i < 32
    b = d[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def crypto_fixed64_to_hex(d: FixedArray[UInt8, 64]) -> String
  buf = StringBuf.with_capacity(128)
  i = 0
  while i < 64
    b = d[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def crypto_hex_to_bytes(hex: Str) -> Result[Array[UInt8], String]
  n = hex.size.to_int
  if (n % 2) != 0
    return Err("crypto_hex_to_bytes: odd hex string length")
  end
  out = Array[UInt8].with_capacity((n / 2).to_u64)
  i = 0
  while i < n
    hi = crypto_hex_val(hex.byte_at(i))
    lo = crypto_hex_val(hex.byte_at(i + 1))
    if hi < 0 || lo < 0
      return Err("crypto_hex_to_bytes: invalid hex digit")
    end
    out.push!(((hi << 4) | lo).to_u8)
    i += 2
  end
  Ok(out)
end

pub def crypto_str_to_u8_arr(s: Str) -> Array[UInt8]
  n = s.size.to_int
  out = Array[UInt8].with_capacity(n.to_u64)
  i = 0
  while i < n
    out.push!(s.byte_at(i))
    i += 1
  end
  out
end

def crypto_le32_arr(data: Array[UInt8], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def crypto_le32_fixed32(data: FixedArray[UInt8, 32], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def crypto_le32_fixed12(data: FixedArray[UInt8, 12], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def crypto_le32_fixed16(data: FixedArray[UInt8, 16], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def crypto_le32_fixed64(data: FixedArray[UInt8, 64], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

# ============================================================================
# SHA-256 (FIPS 180-4) — Streaming & One-Shot + HMAC-SHA256 (RFC 2104)
# ============================================================================

struct CryptoSha256Digest
  bytes: FixedArray[UInt8, 32]
end

struct CryptoSha256Ctx
  h: FixedArray[UInt32, 8]
  k: FixedArray[UInt32, 64]
  w: FixedArray[UInt32, 64]
  blk: FixedArray[UInt8, 64]
  blk_len: Int64
  total_bytes: UInt64
end

struct CryptoHmacBuf
  ipad: FixedArray[UInt8, 64]
  opad: FixedArray[UInt8, 64]
end

def crypto_sha256_init -> CryptoSha256Ctx
  ctx = CryptoSha256Ctx.new(blk_len: 0, total_bytes: 0_u64)

  ctx.h[0] = 0x6a09e667_u32
  ctx.h[1] = 0xbb67ae85_u32
  ctx.h[2] = 0x3c6ef372_u32
  ctx.h[3] = 0xa54ff53a_u32
  ctx.h[4] = 0x510e527f_u32
  ctx.h[5] = 0x9b05688c_u32
  ctx.h[6] = 0x1f83d9ab_u32
  ctx.h[7] = 0x5be0cd19_u32

  ctx.k[0]  = 0x428a2f98_u32
  ctx.k[1]  = 0x71374491_u32
  ctx.k[2]  = 0xb5c0fbcf_u32
  ctx.k[3]  = 0xe9b5dba5_u32
  ctx.k[4]  = 0x3956c25b_u32
  ctx.k[5]  = 0x59f111f1_u32
  ctx.k[6]  = 0x923f82a4_u32
  ctx.k[7]  = 0xab1c5ed5_u32
  ctx.k[8]  = 0xd807aa98_u32
  ctx.k[9]  = 0x12835b01_u32
  ctx.k[10] = 0x243185be_u32
  ctx.k[11] = 0x550c7dc3_u32
  ctx.k[12] = 0x72be5d74_u32
  ctx.k[13] = 0x80deb1fe_u32
  ctx.k[14] = 0x9bdc06a7_u32
  ctx.k[15] = 0xc19bf174_u32
  ctx.k[16] = 0xe49b69c1_u32
  ctx.k[17] = 0xefbe4786_u32
  ctx.k[18] = 0x0fc19dc6_u32
  ctx.k[19] = 0x240ca1cc_u32
  ctx.k[20] = 0x2de92c6f_u32
  ctx.k[21] = 0x4a7484aa_u32
  ctx.k[22] = 0x5cb0a9dc_u32
  ctx.k[23] = 0x76f988da_u32
  ctx.k[24] = 0x983e5152_u32
  ctx.k[25] = 0xa831c66d_u32
  ctx.k[26] = 0xb00327c8_u32
  ctx.k[27] = 0xbf597fc7_u32
  ctx.k[28] = 0xc6e00bf3_u32
  ctx.k[29] = 0xd5a79147_u32
  ctx.k[30] = 0x06ca6351_u32
  ctx.k[31] = 0x14292967_u32
  ctx.k[32] = 0x27b70a85_u32
  ctx.k[33] = 0x2e1b2138_u32
  ctx.k[34] = 0x4d2c6dfc_u32
  ctx.k[35] = 0x53380d13_u32
  ctx.k[36] = 0x650a7354_u32
  ctx.k[37] = 0x766a0abb_u32
  ctx.k[38] = 0x81c2c92e_u32
  ctx.k[39] = 0x92722c85_u32
  ctx.k[40] = 0xa2bfe8a1_u32
  ctx.k[41] = 0xa81a664b_u32
  ctx.k[42] = 0xc24b8b70_u32
  ctx.k[43] = 0xc76c51a3_u32
  ctx.k[44] = 0xd192e819_u32
  ctx.k[45] = 0xd6990624_u32
  ctx.k[46] = 0xf40e3585_u32
  ctx.k[47] = 0x106aa070_u32
  ctx.k[48] = 0x19a4c116_u32
  ctx.k[49] = 0x1e376c08_u32
  ctx.k[50] = 0x2748774c_u32
  ctx.k[51] = 0x34b0bcb5_u32
  ctx.k[52] = 0x391c0cb3_u32
  ctx.k[53] = 0x4ed8aa4a_u32
  ctx.k[54] = 0x5b9cca4f_u32
  ctx.k[55] = 0x682e6ff3_u32
  ctx.k[56] = 0x748f82ee_u32
  ctx.k[57] = 0x78a5636f_u32
  ctx.k[58] = 0x84c87814_u32
  ctx.k[59] = 0x8cc70208_u32
  ctx.k[60] = 0x90befffa_u32
  ctx.k[61] = 0xa4506ceb_u32
  ctx.k[62] = 0xbef9a3f7_u32
  ctx.k[63] = 0xc67178f2_u32
  ctx
end

def crypto_sha256_compress_words!(mut ctx: CryptoSha256Ctx)
  i = 16
  while i < 64
    w15 = ctx.w[i - 15]
    w2  = ctx.w[i - 2]
    s0 = ((w15 >> 7_u32) | (w15 << 25_u32)) ^ ((w15 >> 18_u32) | (w15 << 14_u32)) ^ (w15 >> 3_u32)
    s1 = ((w2 >> 17_u32) | (w2 << 15_u32)) ^ ((w2 >> 19_u32) | (w2 << 13_u32)) ^ (w2 >> 10_u32)
    ctx.w[i] = ctx.w[i - 16] + s0 + ctx.w[i - 7] + s1
    i += 1
  end

  a = ctx.h[0]
  b = ctx.h[1]
  c = ctx.h[2]
  d = ctx.h[3]
  e = ctx.h[4]
  f = ctx.h[5]
  g = ctx.h[6]
  hh = ctx.h[7]

  i = 0
  while i < 64
    t1 = hh + (((e >> 6_u32) | (e << 26_u32)) ^ ((e >> 11_u32) | (e << 21_u32)) ^ ((e >> 25_u32) | (e << 7_u32))) + (g ^ (e & (f ^ g))) + ctx.k[i] + ctx.w[i]
    d = d + t1
    hh = t1 + (((a >> 2_u32) | (a << 30_u32)) ^ ((a >> 13_u32) | (a << 19_u32)) ^ ((a >> 22_u32) | (a << 10_u32))) + ((a & b) | (c & (a | b)))

    t1 = g + (((d >> 6_u32) | (d << 26_u32)) ^ ((d >> 11_u32) | (d << 21_u32)) ^ ((d >> 25_u32) | (d << 7_u32))) + (f ^ (d & (e ^ f))) + ctx.k[i + 1] + ctx.w[i + 1]
    c = c + t1
    g = t1 + (((hh >> 2_u32) | (hh << 30_u32)) ^ ((hh >> 13_u32) | (hh << 19_u32)) ^ ((hh >> 22_u32) | (hh << 10_u32))) + ((hh & a) | (b & (hh | a)))

    t1 = f + (((c >> 6_u32) | (c << 26_u32)) ^ ((c >> 11_u32) | (c << 21_u32)) ^ ((c >> 25_u32) | (c << 7_u32))) + (e ^ (c & (d ^ e))) + ctx.k[i + 2] + ctx.w[i + 2]
    b = b + t1
    f = t1 + (((g >> 2_u32) | (g << 30_u32)) ^ ((g >> 13_u32) | (g << 19_u32)) ^ ((g >> 22_u32) | (g << 10_u32))) + ((g & hh) | (a & (g | hh)))

    t1 = e + (((b >> 6_u32) | (b << 26_u32)) ^ ((b >> 11_u32) | (b << 21_u32)) ^ ((b >> 25_u32) | (b << 7_u32))) + (d ^ (b & (c ^ d))) + ctx.k[i + 3] + ctx.w[i + 3]
    a = a + t1
    e = t1 + (((f >> 2_u32) | (f << 30_u32)) ^ ((f >> 13_u32) | (f << 19_u32)) ^ ((f >> 22_u32) | (f << 10_u32))) + ((f & g) | (hh & (f | g)))

    t1 = d + (((a >> 6_u32) | (a << 26_u32)) ^ ((a >> 11_u32) | (a << 21_u32)) ^ ((a >> 25_u32) | (a << 7_u32))) + (c ^ (a & (b ^ c))) + ctx.k[i + 4] + ctx.w[i + 4]
    hh = hh + t1
    d = t1 + (((e >> 2_u32) | (e << 30_u32)) ^ ((e >> 13_u32) | (e << 19_u32)) ^ ((e >> 22_u32) | (e << 10_u32))) + ((e & f) | (g & (e | f)))

    t1 = c + (((hh >> 6_u32) | (hh << 26_u32)) ^ ((hh >> 11_u32) | (hh << 21_u32)) ^ ((hh >> 25_u32) | (hh << 7_u32))) + (b ^ (hh & (a ^ b))) + ctx.k[i + 5] + ctx.w[i + 5]
    g = g + t1
    c = t1 + (((d >> 2_u32) | (d << 30_u32)) ^ ((d >> 13_u32) | (d << 19_u32)) ^ ((d >> 22_u32) | (d << 10_u32))) + ((d & e) | (f & (d | e)))

    t1 = b + (((g >> 6_u32) | (g << 26_u32)) ^ ((g >> 11_u32) | (g << 21_u32)) ^ ((g >> 25_u32) | (g << 7_u32))) + (a ^ (g & (hh ^ a))) + ctx.k[i + 6] + ctx.w[i + 6]
    f = f + t1
    b = t1 + (((c >> 2_u32) | (c << 30_u32)) ^ ((c >> 13_u32) | (c << 19_u32)) ^ ((c >> 22_u32) | (c << 10_u32))) + ((c & d) | (e & (c | d)))

    t1 = a + (((f >> 6_u32) | (f << 26_u32)) ^ ((f >> 11_u32) | (f << 21_u32)) ^ ((f >> 25_u32) | (f << 7_u32))) + (hh ^ (f & (g ^ hh))) + ctx.k[i + 7] + ctx.w[i + 7]
    e = e + t1
    a = t1 + (((b >> 2_u32) | (b << 30_u32)) ^ ((b >> 13_u32) | (b << 19_u32)) ^ ((b >> 22_u32) | (b << 10_u32))) + ((b & c) | (d & (b | c)))

    i += 8
  end

  ctx.h[0] = ctx.h[0] + a
  ctx.h[1] = ctx.h[1] + b
  ctx.h[2] = ctx.h[2] + c
  ctx.h[3] = ctx.h[3] + d
  ctx.h[4] = ctx.h[4] + e
  ctx.h[5] = ctx.h[5] + f
  ctx.h[6] = ctx.h[6] + g
  ctx.h[7] = ctx.h[7] + hh
end

def crypto_sha256_compress!(mut ctx: CryptoSha256Ctx)
  i = 0
  while i < 16
    j = i * 4
    b0 = ctx.blk[j].to_u32
    b1 = ctx.blk[j + 1].to_u32
    b2 = ctx.blk[j + 2].to_u32
    b3 = ctx.blk[j + 3].to_u32
    ctx.w[i] = (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
    i += 1
  end
  crypto_sha256_compress_words!(mut ctx)
end

def crypto_sha256_push_byte!(mut ctx: CryptoSha256Ctx, byte: UInt8)
  ctx.blk[ctx.blk_len] = byte
  ctx.blk_len += 1
  ctx.total_bytes = ctx.total_bytes + 1_u64
  if ctx.blk_len == 64
    crypto_sha256_compress!(mut ctx)
    ctx.blk_len = 0
  end
end

def crypto_sha256_update_bytes!(mut ctx: CryptoSha256Ctx, data: Bytes)
  len = data.size.to_int
  return if len == 0
  ctx.total_bytes = ctx.total_bytes + len.to_u64
  i = 0

  if ctx.blk_len > 0
    bl = ctx.blk_len
    while i < len && bl < 64
      ctx.blk[bl] = data.byte_at(i)
      bl += 1
      i += 1
    end
    ctx.blk_len = bl
    if bl == 64
      crypto_sha256_compress!(mut ctx)
      ctx.blk_len = 0
    end
  end

  while i + 64 <= len
    wi = 0
    off = i
    while wi < 16
      b0 = data.byte_at(off).to_u32
      b1 = data.byte_at(off + 1).to_u32
      b2 = data.byte_at(off + 2).to_u32
      b3 = data.byte_at(off + 3).to_u32
      ctx.w[wi] = (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
      off += 4
      wi += 1
    end
    crypto_sha256_compress_words!(mut ctx)
    i += 64
  end

  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data.byte_at(i)
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def crypto_sha256_update_arr!(mut ctx: CryptoSha256Ctx, data: Array[UInt8])
  len = data.size.to_int
  return if len == 0
  ctx.total_bytes = ctx.total_bytes + len.to_u64
  i = 0

  if ctx.blk_len > 0
    bl = ctx.blk_len
    while i < len && bl < 64
      ctx.blk[bl] = data[i]
      bl += 1
      i += 1
    end
    ctx.blk_len = bl
    if bl == 64
      crypto_sha256_compress!(mut ctx)
      ctx.blk_len = 0
    end
  end

  while i + 64 <= len
    wi = 0
    off = i
    while wi < 16
      b0 = data[off].to_u32
      b1 = data[off + 1].to_u32
      b2 = data[off + 2].to_u32
      b3 = data[off + 3].to_u32
      ctx.w[wi] = (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
      off += 4
      wi += 1
    end
    crypto_sha256_compress_words!(mut ctx)
    i += 64
  end

  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data[i]
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def crypto_sha256_finish!(mut ctx: CryptoSha256Ctx) -> CryptoSha256Digest
  bit_len: UInt64 = ctx.total_bytes * 8_u64

  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  if ctx.blk_len > 56
    while ctx.blk_len < 64
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    crypto_sha256_compress!(mut ctx)
    ctx.blk_len = 0
  end

  while ctx.blk_len < 56
    ctx.blk[ctx.blk_len] = 0_u8
    ctx.blk_len += 1
  end

  ctx.blk[56] = ((bit_len >> 56_u64) & 255_u64).to_u8
  ctx.blk[57] = ((bit_len >> 48_u64) & 255_u64).to_u8
  ctx.blk[58] = ((bit_len >> 40_u64) & 255_u64).to_u8
  ctx.blk[59] = ((bit_len >> 32_u64) & 255_u64).to_u8
  ctx.blk[60] = ((bit_len >> 24_u64) & 255_u64).to_u8
  ctx.blk[61] = ((bit_len >> 16_u64) & 255_u64).to_u8
  ctx.blk[62] = ((bit_len >> 8_u64) & 255_u64).to_u8
  ctx.blk[63] = (bit_len & 255_u64).to_u8
  crypto_sha256_compress!(mut ctx)

  out = CryptoSha256Digest.new
  i = 0
  while i < 8
    word = ctx.h[i]
    j = i * 4
    out.bytes[j]     = ((word >> 24_u32) & 255_u32).to_u8
    out.bytes[j + 1] = ((word >> 16_u32) & 255_u32).to_u8
    out.bytes[j + 2] = ((word >> 8_u32) & 255_u32).to_u8
    out.bytes[j + 3] = (word & 255_u32).to_u8
    i += 1
  end
  out
end

def crypto_digest_to_hex(d: CryptoSha256Digest) -> String
  crypto_fixed32_to_hex(d.bytes)
end

# Public streaming SHA-256 hasher
pub struct Sha256Hasher
  ctx: CryptoSha256Ctx
end

impl Sha256Hasher
  pub def new -> Sha256Hasher
    Sha256Hasher.new(ctx: crypto_sha256_init)
  end

  pub def update_bytes!(data: Bytes)
    crypto_sha256_update_bytes!(mut @ctx, data)
  end

  pub def update_arr!(data: Array[UInt8])
    crypto_sha256_update_arr!(mut @ctx, data)
  end

  pub def update_str!(s: Str)
    crypto_sha256_update_bytes!(mut @ctx, s.bytes)
  end

  pub def update_byte!(b: UInt8)
    crypto_sha256_push_byte!(mut @ctx, b)
  end

  pub def finalize_bytes -> FixedArray[UInt8, 32]
    c = @ctx
    d = crypto_sha256_finish!(mut c)
    d.bytes
  end

  pub def finalize_hex -> String
    c = @ctx
    d = crypto_sha256_finish!(mut c)
    crypto_digest_to_hex(d)
  end
end

pub def sha256_bytes(data: Bytes) -> FixedArray[UInt8, 32]
  ctx = crypto_sha256_init
  crypto_sha256_update_bytes!(mut ctx, data)
  d = crypto_sha256_finish!(mut ctx)
  d.bytes
end

pub def sha256_arr(data: Array[UInt8]) -> FixedArray[UInt8, 32]
  ctx = crypto_sha256_init
  crypto_sha256_update_arr!(mut ctx, data)
  d = crypto_sha256_finish!(mut ctx)
  d.bytes
end

pub def sha256_hex(data: Bytes) -> String
  ctx = crypto_sha256_init
  crypto_sha256_update_bytes!(mut ctx, data)
  digest = crypto_sha256_finish!(mut ctx)
  crypto_digest_to_hex(digest)
end

def crypto_hmac_sha256_pads_bytes(key: Bytes) -> CryptoHmacBuf
  pads = CryptoHmacBuf.new
  klen = key.size.to_int
  if klen > 64
    kctx = crypto_sha256_init
    crypto_sha256_update_bytes!(mut kctx, key)
    kd = crypto_sha256_finish!(mut kctx)
    i = 0
    while i < 32
      pads.ipad[i] = kd.bytes[i] ^ 0x36_u8
      pads.opad[i] = kd.bytes[i] ^ 0x5c_u8
      i += 1
    end
    while i < 64
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  else
    i = 0
    while i < klen
      kb = key.byte_at(i)
      pads.ipad[i] = kb ^ 0x36_u8
      pads.opad[i] = kb ^ 0x5c_u8
      i += 1
    end
    while i < 64
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  end
  pads
end

def crypto_hmac_sha256_pads_arr(key: Array[UInt8]) -> CryptoHmacBuf
  pads = CryptoHmacBuf.new
  klen = key.size.to_int
  if klen > 64
    kctx = crypto_sha256_init
    crypto_sha256_update_arr!(mut kctx, key)
    kd = crypto_sha256_finish!(mut kctx)
    i = 0
    while i < 32
      pads.ipad[i] = kd.bytes[i] ^ 0x36_u8
      pads.opad[i] = kd.bytes[i] ^ 0x5c_u8
      i += 1
    end
    while i < 64
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  else
    i = 0
    while i < klen
      kb = key[i]
      pads.ipad[i] = kb ^ 0x36_u8
      pads.opad[i] = kb ^ 0x5c_u8
      i += 1
    end
    while i < 64
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  end
  pads
end

def crypto_hmac_sha256_with_pads_bytes(pads: CryptoHmacBuf, msg: Bytes) -> CryptoSha256Digest
  ictx = crypto_sha256_init
  i = 0
  while i < 64
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 64_u64
  crypto_sha256_compress!(mut ictx)
  crypto_sha256_update_bytes!(mut ictx, msg)
  inner = crypto_sha256_finish!(mut ictx)

  octx = crypto_sha256_init
  i = 0
  while i < 64
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 96_u64
  crypto_sha256_compress!(mut octx)
  i = 0
  while i < 32
    octx.blk[i] = inner.bytes[i]
    i += 1
  end
  octx.blk_len = 32
  crypto_sha256_finish!(mut octx)
end

def crypto_hmac_sha256_with_pads_arr(pads: CryptoHmacBuf, msg: Array[UInt8]) -> CryptoSha256Digest
  ictx = crypto_sha256_init
  i = 0
  while i < 64
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 64_u64
  crypto_sha256_compress!(mut ictx)
  crypto_sha256_update_arr!(mut ictx, msg)
  inner = crypto_sha256_finish!(mut ictx)

  octx = crypto_sha256_init
  i = 0
  while i < 64
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 96_u64
  crypto_sha256_compress!(mut octx)
  i = 0
  while i < 32
    octx.blk[i] = inner.bytes[i]
    i += 1
  end
  octx.blk_len = 32
  crypto_sha256_finish!(mut octx)
end

def crypto_hmac_sha256_with_pads_fixed32(pads: CryptoHmacBuf, msg: FixedArray[UInt8, 32]) -> CryptoSha256Digest
  ictx = crypto_sha256_init
  i = 0
  while i < 64
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 96_u64
  crypto_sha256_compress!(mut ictx)
  i = 0
  while i < 32
    ictx.blk[i] = msg[i]
    i += 1
  end
  ictx.blk_len = 32
  inner = crypto_sha256_finish!(mut ictx)

  octx = crypto_sha256_init
  i = 0
  while i < 64
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 96_u64
  crypto_sha256_compress!(mut octx)
  i = 0
  while i < 32
    octx.blk[i] = inner.bytes[i]
    i += 1
  end
  octx.blk_len = 32
  crypto_sha256_finish!(mut octx)
end

pub def hmac_sha256_bytes(key: Bytes, msg: Bytes) -> FixedArray[UInt8, 32]
  pads = crypto_hmac_sha256_pads_bytes(key)
  d = crypto_hmac_sha256_with_pads_bytes(pads, msg)
  d.bytes
end

pub def hmac_sha256_arr(key: Array[UInt8], msg: Array[UInt8]) -> FixedArray[UInt8, 32]
  pads = crypto_hmac_sha256_pads_arr(key)
  d = crypto_hmac_sha256_with_pads_arr(pads, msg)
  d.bytes
end

pub def hmac_sha256_hex(key: Bytes, msg: Bytes) -> String
  pads = crypto_hmac_sha256_pads_bytes(key)
  outer = crypto_hmac_sha256_with_pads_bytes(pads, msg)
  crypto_digest_to_hex(outer)
end

# ============================================================================
# SHA-512 (FIPS 180-4) & HMAC-SHA512 (RFC 2104 / RFC 4231)
# ============================================================================

struct CryptoSha512Digest
  bytes: FixedArray[UInt8, 64]
end

struct CryptoSha512Ctx
  h: FixedArray[UInt64, 8]
  k: FixedArray[UInt64, 80]
  w: FixedArray[UInt64, 80]
  blk: FixedArray[UInt8, 128]
  blk_len: Int64
  total_bytes: UInt64
end

struct CryptoHmac512Buf
  ipad: FixedArray[UInt8, 128]
  opad: FixedArray[UInt8, 128]
end

def crypto_sha512_init -> CryptoSha512Ctx
  ctx = CryptoSha512Ctx.new(blk_len: 0, total_bytes: 0_u64)

  ctx.h[0] = 0x6a09e667f3bcc908_u64
  ctx.h[1] = 0xbb67ae8584caa73b_u64
  ctx.h[2] = 0x3c6ef372fe94f82b_u64
  ctx.h[3] = 0xa54ff53a5f1d36f1_u64
  ctx.h[4] = 0x510e527fade682d1_u64
  ctx.h[5] = 0x9b05688c2b3e6c1f_u64
  ctx.h[6] = 0x1f83d9abfb41bd6b_u64
  ctx.h[7] = 0x5be0cd19137e2179_u64

  ctx.k[0]  = 0x428a2f98d728ae22_u64
  ctx.k[1]  = 0x7137449123ef65cd_u64
  ctx.k[2]  = 0xb5c0fbcfec4d3b2f_u64
  ctx.k[3]  = 0xe9b5dba58189dbbc_u64
  ctx.k[4]  = 0x3956c25bf348b538_u64
  ctx.k[5]  = 0x59f111f1b605d019_u64
  ctx.k[6]  = 0x923f82a4af194f9b_u64
  ctx.k[7]  = 0xab1c5ed5da6d8118_u64
  ctx.k[8]  = 0xd807aa98a3030242_u64
  ctx.k[9]  = 0x12835b0145706fbe_u64
  ctx.k[10] = 0x243185be4ee4b28c_u64
  ctx.k[11] = 0x550c7dc3d5ffb4e2_u64
  ctx.k[12] = 0x72be5d74f27b896f_u64
  ctx.k[13] = 0x80deb1fe3b1696b1_u64
  ctx.k[14] = 0x9bdc06a725c71235_u64
  ctx.k[15] = 0xc19bf174cf692694_u64
  ctx.k[16] = 0xe49b69c19ef14ad2_u64
  ctx.k[17] = 0xefbe4786384f25e3_u64
  ctx.k[18] = 0x0fc19dc68b8cd5b5_u64
  ctx.k[19] = 0x240ca1cc77ac9c65_u64
  ctx.k[20] = 0x2de92c6f592b0275_u64
  ctx.k[21] = 0x4a7484aa6ea6e483_u64
  ctx.k[22] = 0x5cb0a9dcbd41fbd4_u64
  ctx.k[23] = 0x76f988da831153b5_u64
  ctx.k[24] = 0x983e5152ee66dfab_u64
  ctx.k[25] = 0xa831c66d2db43210_u64
  ctx.k[26] = 0xb00327c898fb213f_u64
  ctx.k[27] = 0xbf597fc7beef0ee4_u64
  ctx.k[28] = 0xc6e00bf33da88fc2_u64
  ctx.k[29] = 0xd5a79147930aa725_u64
  ctx.k[30] = 0x06ca6351e003826f_u64
  ctx.k[31] = 0x142929670a0e6e70_u64
  ctx.k[32] = 0x27b70a8546d22ffc_u64
  ctx.k[33] = 0x2e1b21385c26c926_u64
  ctx.k[34] = 0x4d2c6dfc5ac42aed_u64
  ctx.k[35] = 0x53380d139d95b3df_u64
  ctx.k[36] = 0x650a73548baf63de_u64
  ctx.k[37] = 0x766a0abb3c77b2a8_u64
  ctx.k[38] = 0x81c2c92e47edaee6_u64
  ctx.k[39] = 0x92722c851482353b_u64
  ctx.k[40] = 0xa2bfe8a14cf10364_u64
  ctx.k[41] = 0xa81a664bbc423001_u64
  ctx.k[42] = 0xc24b8b70d0f89791_u64
  ctx.k[43] = 0xc76c51a30654be30_u64
  ctx.k[44] = 0xd192e819d6ef5218_u64
  ctx.k[45] = 0xd69906245565a910_u64
  ctx.k[46] = 0xf40e35855771202a_u64
  ctx.k[47] = 0x106aa07032bbd1b8_u64
  ctx.k[48] = 0x19a4c116b8d2d0c8_u64
  ctx.k[49] = 0x1e376c085141ab53_u64
  ctx.k[50] = 0x2748774cdf8eeb99_u64
  ctx.k[51] = 0x34b0bcb5e19b48a8_u64
  ctx.k[52] = 0x391c0cb3c5c95a63_u64
  ctx.k[53] = 0x4ed8aa4ae3418acb_u64
  ctx.k[54] = 0x5b9cca4f7763e373_u64
  ctx.k[55] = 0x682e6ff3d6b2b8a3_u64
  ctx.k[56] = 0x748f82ee5defb2fc_u64
  ctx.k[57] = 0x78a5636f43172f60_u64
  ctx.k[58] = 0x84c87814a1f0ab72_u64
  ctx.k[59] = 0x8cc702081a6439ec_u64
  ctx.k[60] = 0x90befffa23631e28_u64
  ctx.k[61] = 0xa4506cebde82bde9_u64
  ctx.k[62] = 0xbef9a3f7b2c67915_u64
  ctx.k[63] = 0xc67178f2e372532b_u64
  ctx.k[64] = 0xca273eceea26619c_u64
  ctx.k[65] = 0xd186b8c721c0c207_u64
  ctx.k[66] = 0xeada7dd6cde0eb1e_u64
  ctx.k[67] = 0xf57d4f7fee6ed178_u64
  ctx.k[68] = 0x06f067aa72176fba_u64
  ctx.k[69] = 0x0a637dc5a2c898a6_u64
  ctx.k[70] = 0x113f9804bef90dae_u64
  ctx.k[71] = 0x1b710b35131c471b_u64
  ctx.k[72] = 0x28db77f523047d84_u64
  ctx.k[73] = 0x32caab7b40c72493_u64
  ctx.k[74] = 0x3c9ebe0a15c9bebc_u64
  ctx.k[75] = 0x431d67c49c100d4c_u64
  ctx.k[76] = 0x4cc5d4becb3e42b6_u64
  ctx.k[77] = 0x597f299cfc657e2a_u64
  ctx.k[78] = 0x5fcb6fab3ad6faec_u64
  ctx.k[79] = 0x6c44198c4a475817_u64
  ctx
end

def crypto_sha512_compress_words!(mut ctx: CryptoSha512Ctx)
  i = 16
  while i < 80
    w15 = ctx.w[i - 15]
    w2  = ctx.w[i - 2]
    s0 = crypto_rotr64(w15, 1_u64) ^ crypto_rotr64(w15, 8_u64) ^ (w15 >> 7_u64)
    s1 = crypto_rotr64(w2, 19_u64) ^ crypto_rotr64(w2, 61_u64) ^ (w2 >> 6_u64)
    ctx.w[i] = ctx.w[i - 16] + s0 + ctx.w[i - 7] + s1
    i += 1
  end

  a = ctx.h[0]
  b = ctx.h[1]
  c = ctx.h[2]
  d = ctx.h[3]
  e = ctx.h[4]
  f = ctx.h[5]
  g = ctx.h[6]
  hh = ctx.h[7]

  i = 0
  while i < 80
    s1 = crypto_rotr64(e, 14_u64) ^ crypto_rotr64(e, 18_u64) ^ crypto_rotr64(e, 41_u64)
    ch = g ^ (e & (f ^ g))
    t1 = hh + s1 + ch + ctx.k[i] + ctx.w[i]
    s0 = crypto_rotr64(a, 28_u64) ^ crypto_rotr64(a, 34_u64) ^ crypto_rotr64(a, 39_u64)
    maj = (a & b) | (c & (a | b))
    t2 = s0 + maj

    hh = g
    g = f
    f = e
    e = d + t1
    d = c
    c = b
    b = a
    a = t1 + t2
    i += 1
  end

  ctx.h[0] = ctx.h[0] + a
  ctx.h[1] = ctx.h[1] + b
  ctx.h[2] = ctx.h[2] + c
  ctx.h[3] = ctx.h[3] + d
  ctx.h[4] = ctx.h[4] + e
  ctx.h[5] = ctx.h[5] + f
  ctx.h[6] = ctx.h[6] + g
  ctx.h[7] = ctx.h[7] + hh
end

def crypto_sha512_compress!(mut ctx: CryptoSha512Ctx)
  i = 0
  while i < 16
    j = i * 8
    b0 = ctx.blk[j].to_u64
    b1 = ctx.blk[j + 1].to_u64
    b2 = ctx.blk[j + 2].to_u64
    b3 = ctx.blk[j + 3].to_u64
    b4 = ctx.blk[j + 4].to_u64
    b5 = ctx.blk[j + 5].to_u64
    b6 = ctx.blk[j + 6].to_u64
    b7 = ctx.blk[j + 7].to_u64
    ctx.w[i] = (b0 << 56_u64) | (b1 << 48_u64) | (b2 << 40_u64) | (b3 << 32_u64) | (b4 << 24_u64) | (b5 << 16_u64) | (b6 << 8_u64) | b7
    i += 1
  end
  crypto_sha512_compress_words!(mut ctx)
end

def crypto_sha512_update_bytes!(mut ctx: CryptoSha512Ctx, data: Bytes)
  len = data.size.to_int
  return if len == 0
  ctx.total_bytes = ctx.total_bytes + len.to_u64
  i = 0

  if ctx.blk_len > 0
    bl = ctx.blk_len
    while i < len && bl < 128
      ctx.blk[bl] = data.byte_at(i)
      bl += 1
      i += 1
    end
    ctx.blk_len = bl
    if bl == 128
      crypto_sha512_compress!(mut ctx)
      ctx.blk_len = 0
    end
  end

  while i + 128 <= len
    wi = 0
    off = i
    while wi < 16
      b0 = data.byte_at(off).to_u64
      b1 = data.byte_at(off + 1).to_u64
      b2 = data.byte_at(off + 2).to_u64
      b3 = data.byte_at(off + 3).to_u64
      b4 = data.byte_at(off + 4).to_u64
      b5 = data.byte_at(off + 5).to_u64
      b6 = data.byte_at(off + 6).to_u64
      b7 = data.byte_at(off + 7).to_u64
      ctx.w[wi] = (b0 << 56_u64) | (b1 << 48_u64) | (b2 << 40_u64) | (b3 << 32_u64) | (b4 << 24_u64) | (b5 << 16_u64) | (b6 << 8_u64) | b7
      off += 8
      wi += 1
    end
    crypto_sha512_compress_words!(mut ctx)
    i += 128
  end

  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data.byte_at(i)
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def crypto_sha512_update_arr!(mut ctx: CryptoSha512Ctx, data: Array[UInt8])
  len = data.size.to_int
  return if len == 0
  ctx.total_bytes = ctx.total_bytes + len.to_u64
  i = 0

  if ctx.blk_len > 0
    bl = ctx.blk_len
    while i < len && bl < 128
      ctx.blk[bl] = data[i]
      bl += 1
      i += 1
    end
    ctx.blk_len = bl
    if bl == 128
      crypto_sha512_compress!(mut ctx)
      ctx.blk_len = 0
    end
  end

  while i + 128 <= len
    wi = 0
    off = i
    while wi < 16
      b0 = data[off].to_u64
      b1 = data[off + 1].to_u64
      b2 = data[off + 2].to_u64
      b3 = data[off + 3].to_u64
      b4 = data[off + 4].to_u64
      b5 = data[off + 5].to_u64
      b6 = data[off + 6].to_u64
      b7 = data[off + 7].to_u64
      ctx.w[wi] = (b0 << 56_u64) | (b1 << 48_u64) | (b2 << 40_u64) | (b3 << 32_u64) | (b4 << 24_u64) | (b5 << 16_u64) | (b6 << 8_u64) | b7
      off += 8
      wi += 1
    end
    crypto_sha512_compress_words!(mut ctx)
    i += 128
  end

  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data[i]
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def crypto_sha512_finish!(mut ctx: CryptoSha512Ctx) -> CryptoSha512Digest
  bit_hi: UInt64 = ctx.total_bytes >> 61_u64
  bit_lo: UInt64 = ctx.total_bytes << 3_u64

  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  if ctx.blk_len > 112
    while ctx.blk_len < 128
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    crypto_sha512_compress!(mut ctx)
    ctx.blk_len = 0
  end

  while ctx.blk_len < 112
    ctx.blk[ctx.blk_len] = 0_u8
    ctx.blk_len += 1
  end

  ctx.blk[112] = ((bit_hi >> 56_u64) & 255_u64).to_u8
  ctx.blk[113] = ((bit_hi >> 48_u64) & 255_u64).to_u8
  ctx.blk[114] = ((bit_hi >> 40_u64) & 255_u64).to_u8
  ctx.blk[115] = ((bit_hi >> 32_u64) & 255_u64).to_u8
  ctx.blk[116] = ((bit_hi >> 24_u64) & 255_u64).to_u8
  ctx.blk[117] = ((bit_hi >> 16_u64) & 255_u64).to_u8
  ctx.blk[118] = ((bit_hi >> 8_u64) & 255_u64).to_u8
  ctx.blk[119] = (bit_hi & 255_u64).to_u8

  ctx.blk[120] = ((bit_lo >> 56_u64) & 255_u64).to_u8
  ctx.blk[121] = ((bit_lo >> 48_u64) & 255_u64).to_u8
  ctx.blk[122] = ((bit_lo >> 40_u64) & 255_u64).to_u8
  ctx.blk[123] = ((bit_lo >> 32_u64) & 255_u64).to_u8
  ctx.blk[124] = ((bit_lo >> 24_u64) & 255_u64).to_u8
  ctx.blk[125] = ((bit_lo >> 16_u64) & 255_u64).to_u8
  ctx.blk[126] = ((bit_lo >> 8_u64) & 255_u64).to_u8
  ctx.blk[127] = (bit_lo & 255_u64).to_u8
  crypto_sha512_compress!(mut ctx)

  out = CryptoSha512Digest.new
  i = 0
  while i < 8
    word = ctx.h[i]
    j = i * 8
    out.bytes[j]     = ((word >> 56_u64) & 255_u64).to_u8
    out.bytes[j + 1] = ((word >> 48_u64) & 255_u64).to_u8
    out.bytes[j + 2] = ((word >> 40_u64) & 255_u64).to_u8
    out.bytes[j + 3] = ((word >> 32_u64) & 255_u64).to_u8
    out.bytes[j + 4] = ((word >> 24_u64) & 255_u64).to_u8
    out.bytes[j + 5] = ((word >> 16_u64) & 255_u64).to_u8
    out.bytes[j + 6] = ((word >> 8_u64) & 255_u64).to_u8
    out.bytes[j + 7] = (word & 255_u64).to_u8
    i += 1
  end
  out
end

pub struct Sha512Hasher
  ctx: CryptoSha512Ctx
end

impl Sha512Hasher
  pub def new -> Sha512Hasher
    Sha512Hasher.new(ctx: crypto_sha512_init)
  end

  pub def update_bytes!(data: Bytes)
    crypto_sha512_update_bytes!(mut @ctx, data)
  end

  pub def update_arr!(data: Array[UInt8])
    crypto_sha512_update_arr!(mut @ctx, data)
  end

  pub def update_str!(s: Str)
    crypto_sha512_update_bytes!(mut @ctx, s.bytes)
  end

  pub def finalize_bytes -> FixedArray[UInt8, 64]
    c = @ctx
    d = crypto_sha512_finish!(mut c)
    d.bytes
  end

  pub def finalize_hex -> String
    c = @ctx
    d = crypto_sha512_finish!(mut c)
    crypto_fixed64_to_hex(d.bytes)
  end
end

pub def sha512_bytes(data: Bytes) -> FixedArray[UInt8, 64]
  ctx = crypto_sha512_init
  crypto_sha512_update_bytes!(mut ctx, data)
  d = crypto_sha512_finish!(mut ctx)
  d.bytes
end

pub def sha512_hex(data: Bytes) -> String
  crypto_fixed64_to_hex(sha512_bytes(data))
end

pub def hmac_sha512_bytes(key: Bytes, msg: Bytes) -> FixedArray[UInt8, 64]
  pads = CryptoHmac512Buf.new
  klen = key.size.to_int

  if klen > 128
    kctx = crypto_sha512_init
    crypto_sha512_update_bytes!(mut kctx, key)
    kd = crypto_sha512_finish!(mut kctx)
    i = 0
    while i < 64
      pads.ipad[i] = kd.bytes[i] ^ 0x36_u8
      pads.opad[i] = kd.bytes[i] ^ 0x5c_u8
      i += 1
    end
    while i < 128
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  else
    i = 0
    while i < klen
      kb = key.byte_at(i)
      pads.ipad[i] = kb ^ 0x36_u8
      pads.opad[i] = kb ^ 0x5c_u8
      i += 1
    end
    while i < 128
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
  end

  ictx = crypto_sha512_init
  i = 0
  while i < 128
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 128_u64
  crypto_sha512_compress!(mut ictx)
  crypto_sha512_update_bytes!(mut ictx, msg)
  inner = crypto_sha512_finish!(mut ictx)

  octx = crypto_sha512_init
  i = 0
  while i < 128
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 192_u64
  crypto_sha512_compress!(mut octx)
  i = 0
  while i < 64
    octx.blk[i] = inner.bytes[i]
    i += 1
  end
  octx.blk_len = 64
  outer = crypto_sha512_finish!(mut octx)
  outer.bytes
end

pub def hmac_sha512_hex(key: Bytes, msg: Bytes) -> String
  crypto_fixed64_to_hex(hmac_sha512_bytes(key, msg))
end

# ============================================================================
# HKDF-SHA256 (RFC 5869)
# ============================================================================

pub def hkdf_sha256_extract(salt: Array[UInt8], ikm: Array[UInt8]) -> FixedArray[UInt8, 32]
  if salt.size.to_int == 0
    zsalt = Array[UInt8].with_capacity(32)
    i = 0
    while i < 32
      zsalt.push!(0_u8)
      i += 1
    end
    return hmac_sha256_arr(zsalt, ikm)
  end
  hmac_sha256_arr(salt, ikm)
end

pub def hkdf_sha256_expand(prk: FixedArray[UInt8, 32], info: Array[UInt8], out_len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(if out_len > 0 then out_len.to_u64 else 1_u64 end)
  return out if out_len <= 0 || out_len > 8160

  prk_arr = Array[UInt8].with_capacity(32)
  i = 0
  while i < 32
    prk_arr.push!(prk[i])
    i += 1
  end
  pads = crypto_hmac_sha256_pads_arr(prk_arr)

  n_blocks = (out_len + 31) / 32
  info_len = info.size.to_int
  prev: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  has_prev = false

  counter = 1
  while counter <= n_blocks
    msg = Array[UInt8].with_capacity((32 + info_len + 1).to_u64)
    if has_prev
      j = 0
      while j < 32
        msg.push!(prev[j])
        j += 1
      end
    end
    j = 0
    while j < info_len
      msg.push!(info[j])
      j += 1
    end
    msg.push!(counter.to_u8)

    t = crypto_hmac_sha256_with_pads_arr(pads, msg)
    prev = t.bytes
    has_prev = true

    j = 0
    while j < 32 && out.size.to_int < out_len
      out.push!(prev[j])
      j += 1
    end
    counter += 1
  end
  out
end

pub def hkdf_sha256(salt: Array[UInt8], ikm: Array[UInt8], info: Array[UInt8], out_len: Int64) -> Array[UInt8]
  prk = hkdf_sha256_extract(salt, ikm)
  hkdf_sha256_expand(prk, info, out_len)
end

pub def hkdf_sha256_hex(salt: Array[UInt8], ikm: Array[UInt8], info: Array[UInt8], out_len: Int64) -> String
  crypto_bytes_to_hex(hkdf_sha256(salt, ikm, info, out_len))
end

# ============================================================================
# PBKDF2-HMAC-SHA256 (RFC 2898 / RFC 6070 / RFC 7914)
# ============================================================================

pub def pbkdf2_sha256(password: Bytes, salt: Bytes, iterations: Int64, dk_len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(if dk_len > 0 then dk_len.to_u64 else 1_u64 end)
  return out if dk_len <= 0 || iterations <= 0

  pads = crypto_hmac_sha256_pads_bytes(password)
  slen = salt.size.to_int
  blocks = (dk_len + 31) / 32

  blk = 1
  while blk <= blocks
    sb = Array[UInt8].with_capacity((slen + 4).to_u64)
    i = 0
    while i < slen
      sb.push!(salt.byte_at(i))
      i += 1
    end
    b_u32 = blk.to_u32
    sb.push!(((b_u32 >> 24_u32) & 255_u32).to_u8)
    sb.push!(((b_u32 >> 16_u32) & 255_u32).to_u8)
    sb.push!(((b_u32 >> 8_u32) & 255_u32).to_u8)
    sb.push!((b_u32 & 255_u32).to_u8)

    u = crypto_hmac_sha256_with_pads_arr(pads, sb).bytes
    t = u

    it = 1
    while it < iterations
      u = crypto_hmac_sha256_with_pads_fixed32(pads, u).bytes
      j = 0
      while j < 32
        t[j] = t[j] ^ u[j]
        j += 1
      end
      it += 1
    end

    j = 0
    while j < 32 && out.size.to_int < dk_len
      out.push!(t[j])
      j += 1
    end
    blk += 1
  end
  out
end

pub def pbkdf2_sha256_hex(password: Bytes, salt: Bytes, iterations: Int64, dk_len: Int64) -> String
  crypto_bytes_to_hex(pbkdf2_sha256(password, salt, iterations, dk_len))
end

# ============================================================================
# BLAKE2s-256 (RFC 7693)
# ============================================================================

struct CryptoBlake2sCtx
  h: FixedArray[UInt32, 8]
  t0: UInt32
  t1: UInt32
  blk: FixedArray[UInt8, 64]
  blk_len: Int64
end

def crypto_blake2s_init -> CryptoBlake2sCtx
  ctx = CryptoBlake2sCtx.new(t0: 0_u32, t1: 0_u32, blk_len: 0)
  # IV XOR param block (digest_len=32, key_len=0, fanout=1, depth=1 -> 0x01010020)
  ctx.h[0] = 0x6a09e667_u32 ^ 0x01010020_u32
  ctx.h[1] = 0xbb67ae85_u32
  ctx.h[2] = 0x3c6ef372_u32
  ctx.h[3] = 0xa54ff53a_u32
  ctx.h[4] = 0x510e527f_u32
  ctx.h[5] = 0x9b05688c_u32
  ctx.h[6] = 0x1f83d9ab_u32
  ctx.h[7] = 0x5be0cd19_u32
  ctx
end

def crypto_blake2s_g!(mut v: FixedArray[UInt32, 16], a: Int64, b: Int64, c: Int64, d: Int64, x: UInt32, y: UInt32)
  v[a] = v[a] + v[b] + x
  v[d] = crypto_rotr32(v[d] ^ v[a], 16_u32)
  v[c] = v[c] + v[d]
  v[b] = crypto_rotr32(v[b] ^ v[c], 12_u32)
  v[a] = v[a] + v[b] + y
  v[d] = crypto_rotr32(v[d] ^ v[a], 8_u32)
  v[c] = v[c] + v[d]
  v[b] = crypto_rotr32(v[b] ^ v[c], 7_u32)
end

def crypto_blake2s_sigma(r: Int64, idx: Int64) -> Int64
  # RFC 7693 Section 2.7 SIGMA schedule (10 rounds x 16 entries)
  if r == 0
    if idx == 0 then 0 elsif idx == 1 then 1 elsif idx == 2 then 2 elsif idx == 3 then 3
    elsif idx == 4 then 4 elsif idx == 5 then 5 elsif idx == 6 then 6 elsif idx == 7 then 7
    elsif idx == 8 then 8 elsif idx == 9 then 9 elsif idx == 10 then 10 elsif idx == 11 then 11
    elsif idx == 12 then 12 elsif idx == 13 then 13 elsif idx == 14 then 14 else 15 end
    elsif r == 1
      if idx == 0 then 14 elsif idx == 1 then 10 elsif idx == 2 then 4 elsif idx == 3 then 8
      elsif idx == 4 then 9 elsif idx == 5 then 15 elsif idx == 6 then 13 elsif idx == 7 then 6
      elsif idx == 8 then 1 elsif idx == 9 then 12 elsif idx == 10 then 0 elsif idx == 11 then 2
      elsif idx == 12 then 11 elsif idx == 13 then 7 elsif idx == 14 then 5 else 3 end
      elsif r == 2
        if idx == 0 then 11 elsif idx == 1 then 8 elsif idx == 2 then 12 elsif idx == 3 then 0
        elsif idx == 4 then 5 elsif idx == 5 then 2 elsif idx == 6 then 15 elsif idx == 7 then 13
        elsif idx == 8 then 10 elsif idx == 9 then 14 elsif idx == 10 then 3 elsif idx == 11 then 6
        elsif idx == 12 then 7 elsif idx == 13 then 1 elsif idx == 14 then 9 else 4 end
        elsif r == 3
          if idx == 0 then 7 elsif idx == 1 then 9 elsif idx == 2 then 3 elsif idx == 3 then 1
          elsif idx == 4 then 13 elsif idx == 5 then 12 elsif idx == 6 then 11 elsif idx == 7 then 14
          elsif idx == 8 then 2 elsif idx == 9 then 6 elsif idx == 10 then 5 elsif idx == 11 then 10
          elsif idx == 12 then 4 elsif idx == 13 then 0 elsif idx == 14 then 15 else 8 end
          elsif r == 4
            if idx == 0 then 9 elsif idx == 1 then 0 elsif idx == 2 then 5 elsif idx == 3 then 7
            elsif idx == 4 then 2 elsif idx == 5 then 4 elsif idx == 6 then 10 elsif idx == 7 then 15
            elsif idx == 8 then 14 elsif idx == 9 then 1 elsif idx == 10 then 11 elsif idx == 11 then 12
            elsif idx == 12 then 6 elsif idx == 13 then 8 elsif idx == 14 then 3 else 13 end
            elsif r == 5
              if idx == 0 then 2 elsif idx == 1 then 12 elsif idx == 2 then 6 elsif idx == 3 then 10
              elsif idx == 4 then 0 elsif idx == 5 then 11 elsif idx == 6 then 8 elsif idx == 7 then 3
              elsif idx == 8 then 4 elsif idx == 9 then 13 elsif idx == 10 then 7 elsif idx == 11 then 5
              elsif idx == 12 then 15 elsif idx == 13 then 14 elsif idx == 14 then 1 else 9 end
              elsif r == 6
                if idx == 0 then 12 elsif idx == 1 then 5 elsif idx == 2 then 1 elsif idx == 3 then 15
                elsif idx == 4 then 14 elsif idx == 5 then 13 elsif idx == 6 then 4 elsif idx == 7 then 10
                elsif idx == 8 then 0 elsif idx == 9 then 7 elsif idx == 10 then 6 elsif idx == 11 then 3
                elsif idx == 12 then 9 elsif idx == 13 then 2 elsif idx == 14 then 8 else 11 end
                elsif r == 7
                  if idx == 0 then 13 elsif idx == 1 then 11 elsif idx == 2 then 7 elsif idx == 3 then 14
                  elsif idx == 4 then 12 elsif idx == 5 then 1 elsif idx == 6 then 3 elsif idx == 7 then 9
                  elsif idx == 8 then 5 elsif idx == 9 then 0 elsif idx == 10 then 15 elsif idx == 11 then 4
                  elsif idx == 12 then 8 elsif idx == 13 then 6 elsif idx == 14 then 2 else 10 end
                  elsif r == 8
                    if idx == 0 then 6 elsif idx == 1 then 15 elsif idx == 2 then 14 elsif idx == 3 then 9
                    elsif idx == 4 then 11 elsif idx == 5 then 3 elsif idx == 6 then 0 elsif idx == 7 then 8
                    elsif idx == 8 then 12 elsif idx == 9 then 2 elsif idx == 10 then 13 elsif idx == 11 then 7
                    elsif idx == 12 then 1 elsif idx == 13 then 4 elsif idx == 14 then 10 else 5 end
                    else
                      if idx == 0 then 10 elsif idx == 1 then 2 elsif idx == 2 then 8 elsif idx == 3 then 4
                      elsif idx == 4 then 7 elsif idx == 5 then 6 elsif idx == 6 then 1 elsif idx == 7 then 5
                      elsif idx == 8 then 15 elsif idx == 9 then 11 elsif idx == 10 then 9 elsif idx == 11 then 14
                      elsif idx == 12 then 3 elsif idx == 13 then 12 elsif idx == 14 then 13 else 0 end
                      end
                    end

                    def crypto_blake2s_compress!(mut ctx: CryptoBlake2sCtx, is_last: Bool)
                      m: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
                      i = 0
                      while i < 16
                        m[i] = crypto_le32_fixed64(ctx.blk, i * 4)
                        i += 1
                      end

                      v: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
                      i = 0
                      while i < 8
                        v[i] = ctx.h[i]
                        i += 1
                      end
                      v[8]  = 0x6a09e667_u32
                      v[9]  = 0xbb67ae85_u32
                      v[10] = 0x3c6ef372_u32
                      v[11] = 0xa54ff53a_u32
                      v[12] = 0x510e527f_u32 ^ ctx.t0
                      v[13] = 0x9b05688c_u32 ^ ctx.t1
                      v[14] = if is_last then 0x1f83d9ab_u32 ^ 0xFFFFFFFF_u32 else 0x1f83d9ab_u32 end
                      v[15] = 0x5be0cd19_u32

                      r = 0
                      while r < 10
                        crypto_blake2s_g!(mut v, 0, 4, 8,  12, m[crypto_blake2s_sigma(r, 0)],  m[crypto_blake2s_sigma(r, 1)])
                        crypto_blake2s_g!(mut v, 1, 5, 9,  13, m[crypto_blake2s_sigma(r, 2)],  m[crypto_blake2s_sigma(r, 3)])
                        crypto_blake2s_g!(mut v, 2, 6, 10, 14, m[crypto_blake2s_sigma(r, 4)],  m[crypto_blake2s_sigma(r, 5)])
                        crypto_blake2s_g!(mut v, 3, 7, 11, 15, m[crypto_blake2s_sigma(r, 6)],  m[crypto_blake2s_sigma(r, 7)])
                        crypto_blake2s_g!(mut v, 0, 5, 10, 15, m[crypto_blake2s_sigma(r, 8)],  m[crypto_blake2s_sigma(r, 9)])
                        crypto_blake2s_g!(mut v, 1, 6, 11, 12, m[crypto_blake2s_sigma(r, 10)], m[crypto_blake2s_sigma(r, 11)])
                        crypto_blake2s_g!(mut v, 2, 7, 8,  13, m[crypto_blake2s_sigma(r, 12)], m[crypto_blake2s_sigma(r, 13)])
                        crypto_blake2s_g!(mut v, 3, 4, 9,  14, m[crypto_blake2s_sigma(r, 14)], m[crypto_blake2s_sigma(r, 15)])
                        r += 1
                      end

                      i = 0
                      while i < 8
                        ctx.h[i] = ctx.h[i] ^ v[i] ^ v[i + 8]
                        i += 1
                      end
                    end

                    def crypto_blake2s_inc!(mut ctx: CryptoBlake2sCtx, inc: UInt32)
                      old_t0 = ctx.t0
                      ctx.t0 = ctx.t0 + inc
                      if ctx.t0 < old_t0
                        ctx.t1 = ctx.t1 + 1_u32
                      end
                    end

                    def crypto_blake2s_update_bytes!(mut ctx: CryptoBlake2sCtx, data: Bytes)
                      len = data.size.to_int
                      i = 0
                      while i < len
                        if ctx.blk_len == 64
                          crypto_blake2s_inc!(mut ctx, 64_u32)
                          crypto_blake2s_compress!(mut ctx, false)
                          ctx.blk_len = 0
                        end
                        ctx.blk[ctx.blk_len] = data.byte_at(i)
                        ctx.blk_len += 1
                        i += 1
                      end
                    end

                    def crypto_blake2s_finish!(mut ctx: CryptoBlake2sCtx) -> FixedArray[UInt8, 32]
                      rem_len = ctx.blk_len.to_u32
                      crypto_blake2s_inc!(mut ctx, rem_len)
                      while ctx.blk_len < 64
                        ctx.blk[ctx.blk_len] = 0_u8
                        ctx.blk_len += 1
                      end
                      crypto_blake2s_compress!(mut ctx, true)

                      out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
                      i = 0
                      while i < 8
                        w = ctx.h[i]
                        j = i * 4
                        out[j]     = (w & 255_u32).to_u8
                        out[j + 1] = ((w >> 8_u32) & 255_u32).to_u8
                        out[j + 2] = ((w >> 16_u32) & 255_u32).to_u8
                        out[j + 3] = ((w >> 24_u32) & 255_u32).to_u8
                        i += 1
                      end
                      out
                    end

                    pub struct Blake2sHasher
                      ctx: CryptoBlake2sCtx
                    end

                    impl Blake2sHasher
                      pub def new -> Blake2sHasher
                        Blake2sHasher.new(ctx: crypto_blake2s_init)
                      end

                      pub def update_bytes!(data: Bytes)
                        crypto_blake2s_update_bytes!(mut @ctx, data)
                      end

                      pub def update_str!(s: Str)
                        crypto_blake2s_update_bytes!(mut @ctx, s.bytes)
                      end

                      pub def finalize_bytes -> FixedArray[UInt8, 32]
                        c = @ctx
                        crypto_blake2s_finish!(mut c)
                      end

                      pub def finalize_hex -> String
                        c = @ctx
                        crypto_fixed32_to_hex(crypto_blake2s_finish!(mut c))
                      end
                    end

                    pub def blake2s_bytes(data: Bytes) -> FixedArray[UInt8, 32]
                      ctx = crypto_blake2s_init
                      crypto_blake2s_update_bytes!(mut ctx, data)
                      crypto_blake2s_finish!(mut ctx)
                    end

                    pub def blake2s_hex(data: Bytes) -> String
                      crypto_fixed32_to_hex(blake2s_bytes(data))
                    end

                    # ============================================================================
                    # SHA-1 (FIPS 180-4 — Legacy / RFC 6455 WebSocket Handshake Only)
                    # ============================================================================

                    struct CryptoSha1Ctx
                      h: FixedArray[UInt32, 5]
                      w: FixedArray[UInt32, 80]
                      blk: FixedArray[UInt8, 64]
                      blk_len: Int64
                      total_bytes: UInt64
                    end

                    def crypto_sha1_init -> CryptoSha1Ctx
                      ctx = CryptoSha1Ctx.new(blk_len: 0, total_bytes: 0_u64)
                      ctx.h[0] = 0x67452301_u32
                      ctx.h[1] = 0xefcdab89_u32
                      ctx.h[2] = 0x98badcfe_u32
                      ctx.h[3] = 0x10325476_u32
                      ctx.h[4] = 0xc3d2e1f0_u32
                      ctx
                    end

                    def crypto_sha1_compress!(mut ctx: CryptoSha1Ctx)
                      i = 0
                      while i < 16
                        j = i * 4
                        b0 = ctx.blk[j].to_u32
                        b1 = ctx.blk[j + 1].to_u32
                        b2 = ctx.blk[j + 2].to_u32
                        b3 = ctx.blk[j + 3].to_u32
                        ctx.w[i] = (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
                        i += 1
                      end
                      while i < 80
                        ctx.w[i] = crypto_rotl32(ctx.w[i - 3] ^ ctx.w[i - 8] ^ ctx.w[i - 14] ^ ctx.w[i - 16], 1_u32)
                        i += 1
                      end

                      a = ctx.h[0]
                      b = ctx.h[1]
                      c = ctx.h[2]
                      d = ctx.h[3]
                      e = ctx.h[4]

                      i = 0
                      while i < 80
                        f: UInt32 = 0_u32
                        k: UInt32 = 0_u32
                        if i < 20
                          f = (b & c) | ((b ^ 0xFFFFFFFF_u32) & d)
                          k = 0x5a827999_u32
                        elsif i < 40
                          f = b ^ c ^ d
                          k = 0x6ed9eba1_u32
                        elsif i < 60
                          f = (b & c) | (b & d) | (c & d)
                          k = 0x8f1bbcdc_u32
                        else
                          f = b ^ c ^ d
                          k = 0xca62c1d6_u32
                        end
                        temp = crypto_rotl32(a, 5_u32) + f + e + k + ctx.w[i]
                        e = d
                        d = c
                        c = crypto_rotl32(b, 30_u32)
                        b = a
                        a = temp
                        i += 1
                      end

                      ctx.h[0] = ctx.h[0] + a
                      ctx.h[1] = ctx.h[1] + b
                      ctx.h[2] = ctx.h[2] + c
                      ctx.h[3] = ctx.h[3] + d
                      ctx.h[4] = ctx.h[4] + e
                    end

                    def crypto_sha1_update_bytes!(mut ctx: CryptoSha1Ctx, data: Bytes)
                      len = data.size.to_int
                      i = 0
                      while i < len
                        ctx.blk[ctx.blk_len] = data.byte_at(i)
                        ctx.blk_len += 1
                        ctx.total_bytes = ctx.total_bytes + 1_u64
                        if ctx.blk_len == 64
                          crypto_sha1_compress!(mut ctx)
                          ctx.blk_len = 0
                        end
                        i += 1
                      end
                    end

                    def crypto_sha1_finish!(mut ctx: CryptoSha1Ctx) -> FixedArray[UInt8, 20]
                      bit_len: UInt64 = ctx.total_bytes * 8_u64

                      ctx.blk[ctx.blk_len] = 0x80_u8
                      ctx.blk_len += 1

                      if ctx.blk_len > 56
                        while ctx.blk_len < 64
                          ctx.blk[ctx.blk_len] = 0_u8
                          ctx.blk_len += 1
                        end
                        crypto_sha1_compress!(mut ctx)
                        ctx.blk_len = 0
                      end

                      while ctx.blk_len < 56
                        ctx.blk[ctx.blk_len] = 0_u8
                        ctx.blk_len += 1
                      end

                      ctx.blk[56] = ((bit_len >> 56_u64) & 255_u64).to_u8
                      ctx.blk[57] = ((bit_len >> 48_u64) & 255_u64).to_u8
                      ctx.blk[58] = ((bit_len >> 40_u64) & 255_u64).to_u8
                      ctx.blk[59] = ((bit_len >> 32_u64) & 255_u64).to_u8
                      ctx.blk[60] = ((bit_len >> 24_u64) & 255_u64).to_u8
                      ctx.blk[61] = ((bit_len >> 16_u64) & 255_u64).to_u8
                      ctx.blk[62] = ((bit_len >> 8_u64) & 255_u64).to_u8
                      ctx.blk[63] = (bit_len & 255_u64).to_u8
                      crypto_sha1_compress!(mut ctx)

                      out: FixedArray[UInt8, 20] = FixedArray.filled(0_u8)
                      i = 0
                      while i < 5
                        word = ctx.h[i]
                        j = i * 4
                        out[j]     = ((word >> 24_u32) & 255_u32).to_u8
                        out[j + 1] = ((word >> 16_u32) & 255_u32).to_u8
                        out[j + 2] = ((word >> 8_u32) & 255_u32).to_u8
                        out[j + 3] = (word & 255_u32).to_u8
                        i += 1
                      end
                      out
                    end

                    pub struct Sha1Hasher
                      ctx: CryptoSha1Ctx
                    end

                    impl Sha1Hasher
                      pub def new -> Sha1Hasher
                        Sha1Hasher.new(ctx: crypto_sha1_init)
                      end

                      pub def update_bytes!(data: Bytes)
                        crypto_sha1_update_bytes!(mut @ctx, data)
                      end

                      pub def update_str!(s: Str)
                        crypto_sha1_update_bytes!(mut @ctx, s.bytes)
                      end

                      pub def finalize_bytes -> FixedArray[UInt8, 20]
                        c = @ctx
                        crypto_sha1_finish!(mut c)
                      end

                      pub def finalize_hex -> String
                        c = @ctx
                        crypto_fixed20_to_hex(crypto_sha1_finish!(mut c))
                      end
                    end

                    pub def sha1_bytes(data: Bytes) -> FixedArray[UInt8, 20]
                      ctx = crypto_sha1_init
                      crypto_sha1_update_bytes!(mut ctx, data)
                      crypto_sha1_finish!(mut ctx)
                    end

                    pub def sha1_hex(data: Bytes) -> String
                      crypto_fixed20_to_hex(sha1_bytes(data))
                    end

                    # ============================================================================
                    # ChaCha20 Stream Cipher (RFC 8439 Section 2.3 & 2.4)
                    # ============================================================================

                    def crypto_chacha_qr!(mut s: FixedArray[UInt32, 16], a: Int64, b: Int64, c: Int64, d: Int64)
                      s[a] = s[a] + s[b]
                      s[d] = crypto_rotl32(s[d] ^ s[a], 16_u32)
                      s[c] = s[c] + s[d]
                      s[b] = crypto_rotl32(s[b] ^ s[c], 12_u32)
                      s[a] = s[a] + s[b]
                      s[d] = crypto_rotl32(s[d] ^ s[a], 8_u32)
                      s[c] = s[c] + s[d]
                      s[b] = crypto_rotl32(s[b] ^ s[c], 7_u32)
                    end

                    pub def chacha20_block(key: FixedArray[UInt8, 32], counter: UInt32, nonce: FixedArray[UInt8, 12]) -> FixedArray[UInt8, 64]
                      init: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
                      init[0]  = 0x61707865_u32
                      init[1]  = 0x3320646e_u32
                      init[2]  = 0x79622d32_u32
                      init[3]  = 0x6b206574_u32
                      init[4]  = crypto_le32_fixed32(key, 0)
                      init[5]  = crypto_le32_fixed32(key, 4)
                      init[6]  = crypto_le32_fixed32(key, 8)
                      init[7]  = crypto_le32_fixed32(key, 12)
                      init[8]  = crypto_le32_fixed32(key, 16)
                      init[9]  = crypto_le32_fixed32(key, 20)
                      init[10] = crypto_le32_fixed32(key, 24)
                      init[11] = crypto_le32_fixed32(key, 28)
                      init[12] = counter
                      init[13] = crypto_le32_fixed12(nonce, 0)
                      init[14] = crypto_le32_fixed12(nonce, 4)
                      init[15] = crypto_le32_fixed12(nonce, 8)

                      work = init
                      r = 0
                      while r < 10
                        crypto_chacha_qr!(mut work, 0, 4, 8,  12)
                        crypto_chacha_qr!(mut work, 1, 5, 9,  13)
                        crypto_chacha_qr!(mut work, 2, 6, 10, 14)
                        crypto_chacha_qr!(mut work, 3, 7, 11, 15)
                        crypto_chacha_qr!(mut work, 0, 5, 10, 15)
                        crypto_chacha_qr!(mut work, 1, 6, 11, 12)
                        crypto_chacha_qr!(mut work, 2, 7, 8,  13)
                        crypto_chacha_qr!(mut work, 3, 4, 9,  14)
                        r += 1
                      end

                      out: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
                      i = 0
                      while i < 16
                        w = work[i] + init[i]
                        j = i * 4
                        out[j]     = (w & 255_u32).to_u8
                        out[j + 1] = ((w >> 8_u32) & 255_u32).to_u8
                        out[j + 2] = ((w >> 16_u32) & 255_u32).to_u8
                        out[j + 3] = ((w >> 24_u32) & 255_u32).to_u8
                        i += 1
                      end
                      out
                    end

                    pub def chacha20_xor(key: FixedArray[UInt8, 32], counter: UInt32, nonce: FixedArray[UInt8, 12], data: Array[UInt8]) -> Array[UInt8]
                      n = data.size.to_int
                      out = Array[UInt8].with_capacity(n.to_u64)
                      off = 0
                      ctr = counter
                      while off < n
                        ks = chacha20_block(key, ctr, nonce)
                        j = 0
                        while j < 64 && off + j < n
                          out.push!(data[off + j] ^ ks[j])
                          j += 1
                        end
                        off += 64
                        ctr = ctr + 1_u32
                      end
                      out
                    end

                    # ============================================================================
                    # Poly1305 One-Time Authenticator (RFC 8439 Section 2.5 — 26-bit Donna Limbs)
                    # ============================================================================

                    pub def poly1305_mac(key: FixedArray[UInt8, 32], msg: Array[UInt8]) -> FixedArray[UInt8, 16]
                      t0 = crypto_le32_fixed32(key, 0).to_u64
                      t1 = crypto_le32_fixed32(key, 4).to_u64
                      t2 = crypto_le32_fixed32(key, 8).to_u64
                      t3 = crypto_le32_fixed32(key, 12).to_u64

                      r0 = t0 & 0x03ffffff_u64
                      r1 = ((t0 >> 26_u64) | (t1 << 6_u64)) & 0x03ffff03_u64
                      r2 = ((t1 >> 20_u64) | (t2 << 12_u64)) & 0x03ffc0ff_u64
                      r3 = ((t2 >> 14_u64) | (t3 << 18_u64)) & 0x03f03fff_u64
                      r4 = (t3 >> 8_u64) & 0x000fffff_u64

                      s1 = r1 * 5_u64
                      s2 = r2 * 5_u64
                      s3 = r3 * 5_u64
                      s4 = r4 * 5_u64

                      h0: UInt64 = 0_u64
                      h1: UInt64 = 0_u64
                      h2: UInt64 = 0_u64
                      h3: UInt64 = 0_u64
                      h4: UInt64 = 0_u64

                      n = msg.size.to_int
                      off = 0
                      blk: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)

                      while off < n
                        rem = n - off
                        hibit: UInt64 = 0_u64
                        if rem >= 16
                          i = 0
                          while i < 16
                            blk[i] = msg[off + i]
                            i += 1
                          end
                          hibit = 1_u64 << 24_u64
                          off += 16
                        else
                          i = 0
                          while i < rem
                            blk[i] = msg[off + i]
                            i += 1
                          end
                          blk[rem] = 1_u8
                          i = rem + 1
                          while i < 16
                            blk[i] = 0_u8
                            i += 1
                          end
                          hibit = 0_u64
                          off = n
                        end

                        m0 = crypto_le32_fixed16(blk, 0).to_u64
                        m1 = crypto_le32_fixed16(blk, 4).to_u64
                        m2 = crypto_le32_fixed16(blk, 8).to_u64
                        m3 = crypto_le32_fixed16(blk, 12).to_u64

                        h0 = h0 + (m0 & 0x03ffffff_u64)
                        h1 = h1 + (((m0 >> 26_u64) | (m1 << 6_u64)) & 0x03ffffff_u64)
                        h2 = h2 + (((m1 >> 20_u64) | (m2 << 12_u64)) & 0x03ffffff_u64)
                        h3 = h3 + (((m2 >> 14_u64) | (m3 << 18_u64)) & 0x03ffffff_u64)
                        h4 = h4 + ((m3 >> 8_u64) | hibit)

                        d0 = h0 * r0 + h1 * s4 + h2 * s3 + h3 * s2 + h4 * s1
                        d1 = h0 * r1 + h1 * r0 + h2 * s4 + h3 * s3 + h4 * s2
                        d2 = h0 * r2 + h1 * r1 + h2 * r0 + h3 * s4 + h4 * s3
                        d3 = h0 * r3 + h1 * r2 + h2 * r1 + h3 * r0 + h4 * s4
                        d4 = h0 * r4 + h1 * r3 + h2 * r2 + h3 * r1 + h4 * r0

                        c = d0 >> 26_u64
                        h0 = d0 & 0x03ffffff_u64
                        d1 = d1 + c

                        c = d1 >> 26_u64
                        h1 = d1 & 0x03ffffff_u64
                        d2 = d2 + c

                        c = d2 >> 26_u64
                        h2 = d2 & 0x03ffffff_u64
                        d3 = d3 + c

                        c = d3 >> 26_u64
                        h3 = d3 & 0x03ffffff_u64
                        d4 = d4 + c

                        c = d4 >> 26_u64
                        h4 = d4 & 0x03ffffff_u64
                        h0 = h0 + c * 5_u64

                        c = h0 >> 26_u64
                        h0 = h0 & 0x03ffffff_u64
                        h1 = h1 + c
                      end

                      # Final full carry propagation
                      c = h1 >> 26_u64
                      h1 = h1 & 0x03ffffff_u64
                      h2 = h2 + c

                      c = h2 >> 26_u64
                      h2 = h2 & 0x03ffffff_u64
                      h3 = h3 + c

                      c = h3 >> 26_u64
                      h3 = h3 & 0x03ffffff_u64
                      h4 = h4 + c

                      c = h4 >> 26_u64
                      h4 = h4 & 0x03ffffff_u64
                      h0 = h0 + c * 5_u64

                      c = h0 >> 26_u64
                      h0 = h0 & 0x03ffffff_u64
                      h1 = h1 + c

                      # Compute h - p = h + 5 - 2^130
                      g0 = h0 + 5_u64
                      c = g0 >> 26_u64
                      g0 = g0 & 0x03ffffff_u64

                      g1 = h1 + c
                      c = g1 >> 26_u64
                      g1 = g1 & 0x03ffffff_u64

                      g2 = h2 + c
                      c = g2 >> 26_u64
                      g2 = g2 & 0x03ffffff_u64

                      g3 = h3 + c
                      c = g3 >> 26_u64
                      g3 = g3 & 0x03ffffff_u64

                      g4 = h4 + c - (1_u64 << 26_u64)

                      # Constant-time select h if g4 underflowed (bit 63 == 1), else g
                      mask = (g4 >> 63_u64) - 1_u64
                      inv_mask = mask ^ 0xFFFFFFFFFFFFFFFF_u64
                      h0 = (h0 & inv_mask) | (g0 & mask)
                      h1 = (h1 & inv_mask) | (g1 & mask)
                      h2 = (h2 & inv_mask) | (g2 & mask)
                      h3 = (h3 & inv_mask) | (g3 & mask)
                      h4 = (h4 & inv_mask) | (g4 & mask)

                      # Recombine limbs into 32-bit words and add s = key[16..32]
                      f0 = ((h0) | (h1 << 26_u64)) & 0xFFFFFFFF_u64
                      f1 = ((h1 >> 6_u64) | (h2 << 20_u64)) & 0xFFFFFFFF_u64
                      f2 = ((h2 >> 12_u64) | (h3 << 14_u64)) & 0xFFFFFFFF_u64
                      f3 = ((h3 >> 18_u64) | (h4 << 8_u64)) & 0xFFFFFFFF_u64

                      f0 = f0 + crypto_le32_fixed32(key, 16).to_u64
                      f1 = f1 + crypto_le32_fixed32(key, 20).to_u64 + (f0 >> 32_u64)
                      f2 = f2 + crypto_le32_fixed32(key, 24).to_u64 + (f1 >> 32_u64)
                      f3 = f3 + crypto_le32_fixed32(key, 28).to_u64 + (f2 >> 32_u64)

                      tag: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
                      tag[0]  = (f0 & 255_u64).to_u8
                      tag[1]  = ((f0 >> 8_u64) & 255_u64).to_u8
                      tag[2]  = ((f0 >> 16_u64) & 255_u64).to_u8
                      tag[3]  = ((f0 >> 24_u64) & 255_u64).to_u8

                      tag[4]  = (f1 & 255_u64).to_u8
                      tag[5]  = ((f1 >> 8_u64) & 255_u64).to_u8
                      tag[6]  = ((f1 >> 16_u64) & 255_u64).to_u8
                      tag[7]  = ((f1 >> 24_u64) & 255_u64).to_u8

                      tag[8]  = (f2 & 255_u64).to_u8
                      tag[9]  = ((f2 >> 8_u64) & 255_u64).to_u8
                      tag[10] = ((f2 >> 16_u64) & 255_u64).to_u8
                      tag[11] = ((f2 >> 24_u64) & 255_u64).to_u8

                      tag[12] = (f3 & 255_u64).to_u8
                      tag[13] = ((f3 >> 8_u64) & 255_u64).to_u8
                      tag[14] = ((f3 >> 16_u64) & 255_u64).to_u8
                      tag[15] = ((f3 >> 24_u64) & 255_u64).to_u8
                      tag
                    end

                    # ============================================================================
                    # ChaCha20-Poly1305 AEAD (RFC 8439 Section 2.8)
                    # ============================================================================

                    pub struct AeadCiphertext
                      ciphertext: Array[UInt8]
                      tag: FixedArray[UInt8, 16]
                    end

                    def crypto_push_le64!(mut buf: Array[UInt8], v: UInt64)
                      buf.push!((v & 255_u64).to_u8)
                      buf.push!(((v >> 8_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 16_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 24_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 32_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 40_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 48_u64) & 255_u64).to_u8)
                      buf.push!(((v >> 56_u64) & 255_u64).to_u8)
                    end

                    def crypto_aead_compute_tag(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Array[UInt8], ciphertext: Array[UInt8]) -> FixedArray[UInt8, 16]
                      otk_blk = chacha20_block(key, 0_u32, nonce)
                      otk: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
                      i = 0
                      while i < 32
                        otk[i] = otk_blk[i]
                        i += 1
                      end

                      aad_len = aad.size.to_int
                      ct_len = ciphertext.size.to_int
                      aad_pad = crypto_pad16_len(aad_len.to_u64).to_int
                      ct_pad = crypto_pad16_len(ct_len.to_u64).to_int
                      total = aad_len + aad_pad + ct_len + ct_pad + 16

                      mac_data = Array[UInt8].with_capacity(total.to_u64)
                      i = 0
                      while i < aad_len
                        mac_data.push!(aad[i])
                        i += 1
                      end
                      i = 0
                      while i < aad_pad
                        mac_data.push!(0_u8)
                        i += 1
                      end
                      i = 0
                      while i < ct_len
                        mac_data.push!(ciphertext[i])
                        i += 1
                      end
                      i = 0
                      while i < ct_pad
                        mac_data.push!(0_u8)
                        i += 1
                      end
                      crypto_push_le64!(mut mac_data, aad_len.to_u64)
                      crypto_push_le64!(mut mac_data, ct_len.to_u64)

                      tag = poly1305_mac(otk, mac_data)
                      crypto_zeroize_fixed32!(mut otk)
                      tag
                    end

                    pub def chacha20_poly1305_encrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Array[UInt8], plaintext: Array[UInt8]) -> AeadCiphertext
                      ct = chacha20_xor(key, 1_u32, nonce, plaintext)
                      tag = crypto_aead_compute_tag(key, nonce, aad, ct)
                      AeadCiphertext.new(ciphertext: ct, tag: tag)
                    end

                    pub def chacha20_poly1305_decrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Array[UInt8], ciphertext: Array[UInt8], tag: FixedArray[UInt8, 16]) -> Result[Array[UInt8], String]
                      expected = crypto_aead_compute_tag(key, nonce, aad, ciphertext)
                      if !crypto_ct_eq_fixed16?(tag, expected)
                        return Err("chacha20-poly1305: authentication tag mismatch")
                      end
                      Ok(chacha20_xor(key, 1_u32, nonce, ciphertext))
                    end
