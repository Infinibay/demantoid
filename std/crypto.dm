# Demantoid Standard Library — Production Cryptography Suite
# Pure Demantoid implementations + hardened dm_rt constant-time & volatile zeroization primitives:
#   - Hardened security primitives: ct_eq?, zeroize!, zeroize_fixed32!, zeroize_fixed48!, zeroize_fixed64!
#   - Fast non-crypto hashes: fnv1a_64, fnv1a_32, djb2_64
#   - Cryptographic hashes: SHA-256, SHA-384, SHA-512, SHA-1, BLAKE2s-256, SHA3-256 (FIPS 202 Keccak-f[1600])
#   - MACs & KDFs: HMAC-SHA256/384/512, HKDF-SHA256/384, PBKDF2-HMAC-SHA256
#   - AEAD ciphers: ChaCha20-Poly1305 (RFC 8439), AES-128-GCM & AES-256-GCM (NIST SP 800-38D)
#   - Asymmetric cryptography: X25519 (RFC 7748), Ed25519 (RFC 8032), NIST P-256 ECDH/ECDSA (RFC 6979), RSA PKCS#1 v1.5 & RSA-PSS (RFC 8017)

module StdCrypto

import std.prelude
import std.error
import std.math.bigint

extern_spec("dm_rt")
  def rt_ct_eq(a: Bytes, b: Bytes) -> Bool as "dm_crypto_ct_eq"
  def rt_array_u8_zeroize(mut buf: Array[UInt8]) as "dm_array_u8_zeroize"
  def rt_crypto_zeroize(ptr: RawPtr, len: Int64) as "dm_crypto_zeroize"
end

# ============================================================================
# Formally Verified Cryptographic Padding & Framing Kernels
# ============================================================================

pub verified total def sha256_padded_len(msg_len: UInt64) -> res: UInt64
  requires msg_len <= 1000000000
  ensures  res >= msg_len + 9 && (res % 64) == 0

  rem = (msg_len + 9) % 64
  if rem == 0
    msg_len + 9
  else
    msg_len + 9 + (64 - rem)
  end
end

pub verified total def sha512_padded_len(msg_len: UInt64) -> res: UInt64
  requires msg_len <= 1000000000
  ensures  res >= msg_len + 17 && (res % 128) == 0

  rem = (msg_len + 17) % 128
  if rem == 0
    msg_len + 17
  else
    msg_len + 17 + (128 - rem)
  end
end

pub verified total def pad16_len(len: UInt64) -> res: UInt64
  requires len <= 1000000000
  ensures  res < 16 && ((len + res) % 16) == 0

  rem = len % 16
  if rem == 0
    0
  else
    16 - rem
  end
end

pub verified total def hkdf_blocks(out_len: Int64) -> res: Int64
  requires out_len >= 0 && out_len <= 8160
  ensures  res >= 0 && res <= 255

  if out_len == 0
    0
  else
    (out_len + 31) / 32
  end
end

# ============================================================================
# Hardened Constant-Time Comparison & Volatile Zeroization (dm_rt)
# ============================================================================

pub def ct_eq?(a: Bytes, b: Bytes) -> Bool
  trusted(reason: "dm_crypto_ct_eq performs volatile constant-time byte comparison with atomic_signal_fence") do
    dm_rt.rt_ct_eq(a, b)
  end
end

pub def zeroize!(mut buf: Array[UInt8])
  trusted(reason: "dm_array_u8_zeroize scrubs Array[UInt8] backing memory via volatile writes and compiler fence") do
    dm_rt.rt_array_u8_zeroize(mut buf)
  end
end

pub def zeroize_fixed32!(mut buf: FixedArray[UInt8, 32])
  trusted(reason: "dm_crypto_zeroize scrubs 32-byte FixedArray via volatile writes and compiler fence") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 32)
  end
end

pub def zeroize_fixed64!(mut buf: FixedArray[UInt8, 64])
  trusted(reason: "dm_crypto_zeroize scrubs 64-byte FixedArray via volatile writes and compiler fence") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 64)
  end
end

def zeroize_fixed16!(mut buf: FixedArray[UInt8, 16])
  trusted(reason: "dm_crypto_zeroize scrubs 16-byte FixedArray via volatile writes and compiler fence") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 16)
  end
end

def zeroize_u32_60!(mut buf: FixedArray[UInt32, 60])
  trusted(reason: "dm_crypto_zeroize scrubs 240-byte AES-256 round key schedule via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 240)
  end
end

pub def ct_eq_fixed16?(a: FixedArray[UInt8, 16], b: FixedArray[UInt8, 16]) -> Bool
  ba = trusted(reason: "borrowing 16-byte FixedArray as Bytes slice for constant-time compare") do
    Ffi.bytes_from_ptr(a.as_ptr, 16)
  end
  bb = trusted(reason: "borrowing 16-byte FixedArray as Bytes slice for constant-time compare") do
    Ffi.bytes_from_ptr(b.as_ptr, 16)
  end
  ct_eq?(ba, bb)
end

pub def ct_eq_fixed32?(a: FixedArray[UInt8, 32], b: FixedArray[UInt8, 32]) -> Bool
  ba = trusted(reason: "borrowing 32-byte FixedArray as Bytes slice for constant-time compare") do
    Ffi.bytes_from_ptr(a.as_ptr, 32)
  end
  bb = trusted(reason: "borrowing 32-byte FixedArray as Bytes slice for constant-time compare") do
    Ffi.bytes_from_ptr(b.as_ptr, 32)
  end
  ct_eq?(ba, bb)
end

# ============================================================================
# Non-Cryptographic Fast Hashes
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

# ============================================================================
# Internal Bitwise & Formatting Helpers
# ============================================================================

def rotr32(x: UInt32, n: UInt32) -> UInt32 = x.rotr(n)

def rotl32(x: UInt32, n: UInt32) -> UInt32 = x.rotl(n)

def rotr64(x: UInt64, n: UInt64) -> UInt64 = x.rotr(n)

def rotl64(x: UInt64, n: UInt64) -> UInt64 = x.rotl(n)

def hex_nibble_lower(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

pub def bytes_to_hex(data: Bytes) -> String
  n = data.size.to_int
  mut buf = String.with_capacity(n * 2)
  i = 0
  while i < n
    b = data.byte_at(i).to_u32
    buf.push_byte!(hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf
end

pub def fixed16_to_hex(d: FixedArray[UInt8, 16]) -> String
  mut buf = String.with_capacity(32)
  i = 0
  while i < 16
    b = d[i].to_u32
    buf.push_byte!(hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf
end

pub def fixed20_to_hex(d: FixedArray[UInt8, 20]) -> String
  mut buf = String.with_capacity(40)
  i = 0
  while i < 20
    b = d[i].to_u32
    buf.push_byte!(hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf
end

pub def fixed32_to_hex(d: FixedArray[UInt8, 32]) -> String
  mut buf = String.with_capacity(64)
  i = 0
  while i < 32
    b = d[i].to_u32
    buf.push_byte!(hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf
end

pub def fixed64_to_hex(d: FixedArray[UInt8, 64]) -> String
  mut buf = String.with_capacity(128)
  i = 0
  while i < 64
    b = d[i].to_u32
    buf.push_byte!(hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf
end

def le32_fixed12(data: FixedArray[UInt8, 12], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def le32_fixed16(data: FixedArray[UInt8, 16], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def le32_fixed32(data: FixedArray[UInt8, 32], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def le32_fixed64(data: FixedArray[UInt8, 64], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  b0 | (b1 << 8_u32) | (b2 << 16_u32) | (b3 << 24_u32)
end

def be32_fixed32(data: FixedArray[UInt8, 32], off: Int64) -> UInt32
  b0 = data[off].to_u32
  b1 = data[off + 1].to_u32
  b2 = data[off + 2].to_u32
  b3 = data[off + 3].to_u32
  (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
end

def be64_fixed16(data: FixedArray[UInt8, 16], off: Int64) -> UInt64
  b0 = data[off].to_u64
  b1 = data[off + 1].to_u64
  b2 = data[off + 2].to_u64
  b3 = data[off + 3].to_u64
  b4 = data[off + 4].to_u64
  b5 = data[off + 5].to_u64
  b6 = data[off + 6].to_u64
  b7 = data[off + 7].to_u64
  (b0 << 56_u64) | (b1 << 48_u64) | (b2 << 40_u64) | (b3 << 32_u64) | (b4 << 24_u64) | (b5 << 16_u64) | (b6 << 8_u64) | b7
end

# ============================================================================
# SHA-256 (FIPS 180-4) — Streaming & One-Shot + HMAC-SHA256 (RFC 2104)
# ============================================================================

struct Sha256Ctx
  h: FixedArray[UInt32, 8]
  k: FixedArray[UInt32, 64]
  w: FixedArray[UInt32, 64]
  blk: FixedArray[UInt8, 64]
  blk_len: Int64
  total_bytes: UInt64
end

struct Hmac256Buf
  ipad: FixedArray[UInt8, 64]
  opad: FixedArray[UInt8, 64]
end

def sha256_init -> Sha256Ctx
  ctx = Sha256Ctx.new(blk_len: 0, total_bytes: 0_u64)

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

def sha256_compress_words!(mut ctx: Sha256Ctx)
  i = 16
  while i < 64
    w15 = ctx.w[i - 15]
    w2  = ctx.w[i - 2]
    s0 = w15.rotr(7_u32) ^ w15.rotr(18_u32) ^ (w15 >> 3_u32)
    s1 = w2.rotr(17_u32) ^ w2.rotr(19_u32) ^ (w2 >> 10_u32)
    ctx.w[i] = ctx.w[i - 16] + s0 + ctx.w[i - 7] + s1
    i += 1
  end

  dispatch cpu
    when x86_64("sha")
      s0_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
      s0_arr[0] = ctx.h[5]
      s0_arr[1] = ctx.h[4]
      s0_arr[2] = ctx.h[1]
      s0_arr[3] = ctx.h[0]
      s1_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
      s1_arr[0] = ctx.h[7]
      s1_arr[1] = ctx.h[6]
      s1_arr[2] = ctx.h[3]
      s1_arr[3] = ctx.h[2]
      abef = u32x4.from_array(s0_arr)
      cdgh = u32x4.from_array(s1_arr)
      wk_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
      r = 0
      while r < 64
        wk_arr[0] = ctx.w[r] + ctx.k[r]
        wk_arr[1] = ctx.w[r + 1] + ctx.k[r + 1]
        wk_arr[2] = ctx.w[r + 2] + ctx.k[r + 2]
        wk_arr[3] = ctx.w[r + 3] + ctx.k[r + 3]
        msg0 = u32x4.from_array(wk_arr)
        cdgh = CryptoHw.sha256_rnds2(cdgh, abef, msg0)
        wk_arr[0] = wk_arr[2]
        wk_arr[1] = wk_arr[3]
        msg1 = u32x4.from_array(wk_arr)
        abef = CryptoHw.sha256_rnds2(abef, cdgh, msg1)
        r += 4
      end
      f0 = abef.to_array
      f1 = cdgh.to_array
      ctx.h[0] = ctx.h[0] + f0[3]
      ctx.h[1] = ctx.h[1] + f0[2]
      ctx.h[2] = ctx.h[2] + f1[3]
      ctx.h[3] = ctx.h[3] + f1[2]
      ctx.h[4] = ctx.h[4] + f0[1]
      ctx.h[5] = ctx.h[5] + f0[0]
      ctx.h[6] = ctx.h[6] + f1[1]
      ctx.h[7] = ctx.h[7] + f1[0]
    else
      a = ctx.h[0]
      b = ctx.h[1]
      c = ctx.h[2]
      d = ctx.h[3]
      e = ctx.h[4]
      f = ctx.h[5]
      g = ctx.h[6]
      hh = ctx.h[7]

      j = 0
      while j < 64
        t1 = hh + (e.rotr(6_u32) ^ e.rotr(11_u32) ^ e.rotr(25_u32)) + (g ^ (e & (f ^ g))) + ctx.k[j] + ctx.w[j]
        d = d + t1
        hh = t1 + (a.rotr(2_u32) ^ a.rotr(13_u32) ^ a.rotr(22_u32)) + ((a & b) | (c & (a | b)))

        t1 = g + (d.rotr(6_u32) ^ d.rotr(11_u32) ^ d.rotr(25_u32)) + (f ^ (d & (e ^ f))) + ctx.k[j + 1] + ctx.w[j + 1]
        c = c + t1
        g = t1 + (hh.rotr(2_u32) ^ hh.rotr(13_u32) ^ hh.rotr(22_u32)) + ((hh & a) | (b & (hh | a)))

        t1 = f + (c.rotr(6_u32) ^ c.rotr(11_u32) ^ c.rotr(25_u32)) + (e ^ (c & (d ^ e))) + ctx.k[j + 2] + ctx.w[j + 2]
        b = b + t1
        f = t1 + (g.rotr(2_u32) ^ g.rotr(13_u32) ^ g.rotr(22_u32)) + ((g & hh) | (a & (g | hh)))

        t1 = e + (b.rotr(6_u32) ^ b.rotr(11_u32) ^ b.rotr(25_u32)) + (d ^ (b & (c ^ d))) + ctx.k[j + 3] + ctx.w[j + 3]
        a = a + t1
        e = t1 + (f.rotr(2_u32) ^ f.rotr(13_u32) ^ f.rotr(22_u32)) + ((f & g) | (hh & (f | g)))

        t1 = d + (a.rotr(6_u32) ^ a.rotr(11_u32) ^ a.rotr(25_u32)) + (c ^ (a & (b ^ c))) + ctx.k[j + 4] + ctx.w[j + 4]
        hh = hh + t1
        d = t1 + (e.rotr(2_u32) ^ e.rotr(13_u32) ^ e.rotr(22_u32)) + ((e & f) | (g & (e | f)))

        t1 = c + (hh.rotr(6_u32) ^ hh.rotr(11_u32) ^ hh.rotr(25_u32)) + (b ^ (hh & (a ^ b))) + ctx.k[j + 5] + ctx.w[j + 5]
        g = g + t1
        c = t1 + (d.rotr(2_u32) ^ d.rotr(13_u32) ^ d.rotr(22_u32)) + ((d & e) | (f & (d | e)))

        t1 = b + (g.rotr(6_u32) ^ g.rotr(11_u32) ^ g.rotr(25_u32)) + (a ^ (g & (hh ^ a))) + ctx.k[j + 6] + ctx.w[j + 6]
        f = f + t1
        b = t1 + (c.rotr(2_u32) ^ c.rotr(13_u32) ^ c.rotr(22_u32)) + ((c & d) | (e & (c | d)))

        t1 = a + (f.rotr(6_u32) ^ f.rotr(11_u32) ^ f.rotr(25_u32)) + (hh ^ (f & (g ^ hh))) + ctx.k[j + 7] + ctx.w[j + 7]
        e = e + t1
        a = t1 + (b.rotr(2_u32) ^ b.rotr(13_u32) ^ b.rotr(22_u32)) + ((b & c) | (d & (b | c)))

        j += 8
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
end

def sha256_compress!(mut ctx: Sha256Ctx)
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
  sha256_compress_words!(mut ctx)
end

def sha256_push_byte!(mut ctx: Sha256Ctx, byte: UInt8)
  ctx.blk[ctx.blk_len] = byte
  ctx.blk_len += 1
  ctx.total_bytes = ctx.total_bytes + 1_u64
  if ctx.blk_len == 64
    sha256_compress!(mut ctx)
    ctx.blk_len = 0
  end
end

def sha256_update_bytes!(mut ctx: Sha256Ctx, data: Bytes)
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
      sha256_compress!(mut ctx)
      ctx.blk_len = 0
    end
  end

  if i + 64 <= len
    p = data.as_ptr
    dispatch cpu
      when x86_64("sha")
        s0_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
        s1_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
        wk_arr: FixedArray[UInt32, 4] = FixedArray.filled(0_u32)
        while i + 64 <= len
          c0 = u32x4.load(p, i).to_array
          c1 = u32x4.load(p, i + 16).to_array
          c2 = u32x4.load(p, i + 32).to_array
          c3 = u32x4.load(p, i + 48).to_array
          ctx.w[0]  = Bits.bswap32(c0[0])
          ctx.w[1]  = Bits.bswap32(c0[1])
          ctx.w[2]  = Bits.bswap32(c0[2])
          ctx.w[3]  = Bits.bswap32(c0[3])
          ctx.w[4]  = Bits.bswap32(c1[0])
          ctx.w[5]  = Bits.bswap32(c1[1])
          ctx.w[6]  = Bits.bswap32(c1[2])
          ctx.w[7]  = Bits.bswap32(c1[3])
          ctx.w[8]  = Bits.bswap32(c2[0])
          ctx.w[9]  = Bits.bswap32(c2[1])
          ctx.w[10] = Bits.bswap32(c2[2])
          ctx.w[11] = Bits.bswap32(c2[3])
          ctx.w[12] = Bits.bswap32(c3[0])
          ctx.w[13] = Bits.bswap32(c3[1])
          ctx.w[14] = Bits.bswap32(c3[2])
          ctx.w[15] = Bits.bswap32(c3[3])
          k = 16
          while k < 64
            w15 = ctx.w[k - 15]
            w2  = ctx.w[k - 2]
            s0 = w15.rotr(7_u32) ^ w15.rotr(18_u32) ^ (w15 >> 3_u32)
            s1 = w2.rotr(17_u32) ^ w2.rotr(19_u32) ^ (w2 >> 10_u32)
            ctx.w[k] = ctx.w[k - 16] + s0 + ctx.w[k - 7] + s1
            k += 1
          end
          s0_arr[0] = ctx.h[5]
          s0_arr[1] = ctx.h[4]
          s0_arr[2] = ctx.h[1]
          s0_arr[3] = ctx.h[0]
          s1_arr[0] = ctx.h[7]
          s1_arr[1] = ctx.h[6]
          s1_arr[2] = ctx.h[3]
          s1_arr[3] = ctx.h[2]
          abef = u32x4.from_array(s0_arr)
          cdgh = u32x4.from_array(s1_arr)
          r = 0
          while r < 64
            wk_arr[0] = ctx.w[r] + ctx.k[r]
            wk_arr[1] = ctx.w[r + 1] + ctx.k[r + 1]
            wk_arr[2] = ctx.w[r + 2] + ctx.k[r + 2]
            wk_arr[3] = ctx.w[r + 3] + ctx.k[r + 3]
            msg0 = u32x4.from_array(wk_arr)
            cdgh = CryptoHw.sha256_rnds2(cdgh, abef, msg0)
            wk_arr[0] = wk_arr[2]
            wk_arr[1] = wk_arr[3]
            msg1 = u32x4.from_array(wk_arr)
            abef = CryptoHw.sha256_rnds2(abef, cdgh, msg1)
            r += 4
          end
          f0 = abef.to_array
          f1 = cdgh.to_array
          ctx.h[0] = ctx.h[0] + f0[3]
          ctx.h[1] = ctx.h[1] + f0[2]
          ctx.h[2] = ctx.h[2] + f1[3]
          ctx.h[3] = ctx.h[3] + f1[2]
          ctx.h[4] = ctx.h[4] + f0[1]
          ctx.h[5] = ctx.h[5] + f0[0]
          ctx.h[6] = ctx.h[6] + f1[1]
          ctx.h[7] = ctx.h[7] + f1[0]
          i += 64
        end
      else
        while i + 64 <= len
          c0 = u32x4.load(p, i).to_array
          c1 = u32x4.load(p, i + 16).to_array
          c2 = u32x4.load(p, i + 32).to_array
          c3 = u32x4.load(p, i + 48).to_array
          ctx.w[0]  = Bits.bswap32(c0[0])
          ctx.w[1]  = Bits.bswap32(c0[1])
          ctx.w[2]  = Bits.bswap32(c0[2])
          ctx.w[3]  = Bits.bswap32(c0[3])
          ctx.w[4]  = Bits.bswap32(c1[0])
          ctx.w[5]  = Bits.bswap32(c1[1])
          ctx.w[6]  = Bits.bswap32(c1[2])
          ctx.w[7]  = Bits.bswap32(c1[3])
          ctx.w[8]  = Bits.bswap32(c2[0])
          ctx.w[9]  = Bits.bswap32(c2[1])
          ctx.w[10] = Bits.bswap32(c2[2])
          ctx.w[11] = Bits.bswap32(c2[3])
          ctx.w[12] = Bits.bswap32(c3[0])
          ctx.w[13] = Bits.bswap32(c3[1])
          ctx.w[14] = Bits.bswap32(c3[2])
          ctx.w[15] = Bits.bswap32(c3[3])
          sha256_compress_words!(mut ctx)
          i += 64
        end
    end
  end

  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data.byte_at(i)
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def sha256_finish!(mut ctx: Sha256Ctx) -> FixedArray[UInt8, 32]
  bit_len: UInt64 = ctx.total_bytes * 8_u64

  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  if ctx.blk_len > 56
    while ctx.blk_len < 64
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    sha256_compress!(mut ctx)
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
  sha256_compress!(mut ctx)

  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 8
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

pub struct Sha256Hasher
  ctx: Sha256Ctx
end

impl Sha256Hasher
  pub def new -> Sha256Hasher
    Sha256Hasher.new(ctx: sha256_init())
  end

  pub def update!(data: Bytes)
    sha256_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    sha256_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def update_byte!(b: UInt8)
    sha256_push_byte!(mut @ctx, b)
  end

  pub def finalize -> FixedArray[UInt8, 32]
    c = @ctx
    sha256_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed32_to_hex(finalize)
  end
end

pub def sha256(data: Bytes) -> FixedArray[UInt8, 32]
  ctx = sha256_init()
  sha256_update_bytes!(mut ctx, data)
  sha256_finish!(mut ctx)
end

pub def sha256_hex(data: Bytes) -> String
  fixed32_to_hex(sha256(data))
end

# ============================================================================
# SHA-512 (FIPS 180-4)
# ============================================================================

struct Sha512Ctx
  h: FixedArray[UInt64, 8]
  k: FixedArray[UInt64, 80]
  w: FixedArray[UInt64, 80]
  blk: FixedArray[UInt8, 128]
  blk_len: Int64
  total_bytes: UInt64
end

struct Hmac512Buf
  ipad: FixedArray[UInt8, 128]
  opad: FixedArray[UInt8, 128]
end

def sha512_init -> Sha512Ctx
  ctx = Sha512Ctx.new(blk_len: 0, total_bytes: 0_u64)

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

def sha512_compress_words!(mut ctx: Sha512Ctx)
  i = 16
  while i < 80
    w15 = ctx.w[i - 15]
    w2  = ctx.w[i - 2]
    s0 = rotr64(w15, 1_u64) ^ rotr64(w15, 8_u64) ^ (w15 >> 7_u64)
    s1 = rotr64(w2, 19_u64) ^ rotr64(w2, 61_u64) ^ (w2 >> 6_u64)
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
    s1 = rotr64(e, 14_u64) ^ rotr64(e, 18_u64) ^ rotr64(e, 41_u64)
    ch = g ^ (e & (f ^ g))
    t1 = hh + s1 + ch + ctx.k[i] + ctx.w[i]
    s0 = rotr64(a, 28_u64) ^ rotr64(a, 34_u64) ^ rotr64(a, 39_u64)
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

def sha512_compress!(mut ctx: Sha512Ctx)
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
  sha512_compress_words!(mut ctx)
end

def sha512_push_byte!(mut ctx: Sha512Ctx, byte: UInt8)
  ctx.blk[ctx.blk_len] = byte
  ctx.blk_len += 1
  ctx.total_bytes = ctx.total_bytes + 1_u64
  if ctx.blk_len == 128
    sha512_compress!(mut ctx)
    ctx.blk_len = 0
  end
end

def sha512_update_bytes!(mut ctx: Sha512Ctx, data: Bytes)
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
      sha512_compress!(mut ctx)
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
    sha512_compress_words!(mut ctx)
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

def sha512_finish!(mut ctx: Sha512Ctx) -> FixedArray[UInt8, 64]
  bit_hi: UInt64 = ctx.total_bytes >> 61_u64
  bit_lo: UInt64 = ctx.total_bytes << 3_u64

  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  if ctx.blk_len > 112
    while ctx.blk_len < 128
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    sha512_compress!(mut ctx)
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
  sha512_compress!(mut ctx)

  out: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  i = 0
  while i < 8
    word = ctx.h[i]
    j = i * 8
    out[j]     = ((word >> 56_u64) & 255_u64).to_u8
    out[j + 1] = ((word >> 48_u64) & 255_u64).to_u8
    out[j + 2] = ((word >> 40_u64) & 255_u64).to_u8
    out[j + 3] = ((word >> 32_u64) & 255_u64).to_u8
    out[j + 4] = ((word >> 24_u64) & 255_u64).to_u8
    out[j + 5] = ((word >> 16_u64) & 255_u64).to_u8
    out[j + 6] = ((word >> 8_u64) & 255_u64).to_u8
    out[j + 7] = (word & 255_u64).to_u8
    i += 1
  end
  out
end

pub struct Sha512Hasher
  ctx: Sha512Ctx
end

impl Sha512Hasher
  pub def new -> Sha512Hasher
    Sha512Hasher.new(ctx: sha512_init())
  end

  pub def update!(data: Bytes)
    sha512_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    sha512_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def update_byte!(b: UInt8)
    sha512_push_byte!(mut @ctx, b)
  end

  pub def finalize -> FixedArray[UInt8, 64]
    c = @ctx
    sha512_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed64_to_hex(finalize)
  end
end

pub def sha512(data: Bytes) -> FixedArray[UInt8, 64]
  ctx = sha512_init()
  sha512_update_bytes!(mut ctx, data)
  sha512_finish!(mut ctx)
end

pub def sha512_hex(data: Bytes) -> String
  fixed64_to_hex(sha512(data))
end

# ============================================================================
# SHA-1 (FIPS 180-4 — Legacy / RFC 6455 WebSocket & UUIDv5)
# ============================================================================

struct Sha1Ctx
  h: FixedArray[UInt32, 5]
  w: FixedArray[UInt32, 80]
  blk: FixedArray[UInt8, 64]
  blk_len: Int64
  total_bytes: UInt64
end

def sha1_init -> Sha1Ctx
  ctx = Sha1Ctx.new(blk_len: 0, total_bytes: 0_u64)
  ctx.h[0] = 0x67452301_u32
  ctx.h[1] = 0xefcdab89_u32
  ctx.h[2] = 0x98badcfe_u32
  ctx.h[3] = 0x10325476_u32
  ctx.h[4] = 0xc3d2e1f0_u32
  ctx
end

def sha1_compress!(mut ctx: Sha1Ctx)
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
    ctx.w[i] = rotl32(ctx.w[i - 3] ^ ctx.w[i - 8] ^ ctx.w[i - 14] ^ ctx.w[i - 16], 1_u32)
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
    temp = rotl32(a, 5_u32) + f + e + k + ctx.w[i]
    e = d
    d = c
    c = rotl32(b, 30_u32)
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

def sha1_update_bytes!(mut ctx: Sha1Ctx, data: Bytes)
  len = data.size.to_int
  i = 0
  while i < len
    ctx.blk[ctx.blk_len] = data.byte_at(i)
    ctx.blk_len += 1
    ctx.total_bytes = ctx.total_bytes + 1_u64
    if ctx.blk_len == 64
      sha1_compress!(mut ctx)
      ctx.blk_len = 0
    end
    i += 1
  end
end

def sha1_finish!(mut ctx: Sha1Ctx) -> FixedArray[UInt8, 20]
  bit_len: UInt64 = ctx.total_bytes * 8_u64

  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  if ctx.blk_len > 56
    while ctx.blk_len < 64
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    sha1_compress!(mut ctx)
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
  sha1_compress!(mut ctx)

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
  ctx: Sha1Ctx
end

impl Sha1Hasher
  pub def new -> Sha1Hasher
    Sha1Hasher.new(ctx: sha1_init())
  end

  pub def update!(data: Bytes)
    sha1_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    sha1_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def finalize -> FixedArray[UInt8, 20]
    c = @ctx
    sha1_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed20_to_hex(finalize)
  end
end

pub def sha1(data: Bytes) -> FixedArray[UInt8, 20]
  ctx = sha1_init()
  sha1_update_bytes!(mut ctx, data)
  sha1_finish!(mut ctx)
end

pub def sha1_hex(data: Bytes) -> String
  fixed20_to_hex(sha1(data))
end

# ============================================================================
# BLAKE2s-256 (RFC 7693)
# ============================================================================

struct Blake2sCtx
  h: FixedArray[UInt32, 8]
  t0: UInt32
  t1: UInt32
  blk: FixedArray[UInt8, 64]
  blk_len: Int64
end

def blake2s_init -> Blake2sCtx
  ctx = Blake2sCtx.new(t0: 0_u32, t1: 0_u32, blk_len: 0)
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

def blake2s_g!(mut v: FixedArray[UInt32, 16], a: Int64, b: Int64, c: Int64, d: Int64, x: UInt32, y: UInt32)
  v[a] = v[a] + v[b] + x
  v[d] = rotr32(v[d] ^ v[a], 16_u32)
  v[c] = v[c] + v[d]
  v[b] = rotr32(v[b] ^ v[c], 12_u32)
  v[a] = v[a] + v[b] + y
  v[d] = rotr32(v[d] ^ v[a], 8_u32)
  v[c] = v[c] + v[d]
  v[b] = rotr32(v[b] ^ v[c], 7_u32)
end

def blake2s_sigma(r: Int64, idx: Int64) -> Int64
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

def blake2s_compress!(mut ctx: Blake2sCtx, is_last: Bool)
  m: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
  i = 0
  while i < 16
    m[i] = le32_fixed64(ctx.blk, i * 4)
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
    blake2s_g!(mut v, 0, 4, 8,  12, m[blake2s_sigma(r, 0)],  m[blake2s_sigma(r, 1)])
    blake2s_g!(mut v, 1, 5, 9,  13, m[blake2s_sigma(r, 2)],  m[blake2s_sigma(r, 3)])
    blake2s_g!(mut v, 2, 6, 10, 14, m[blake2s_sigma(r, 4)],  m[blake2s_sigma(r, 5)])
    blake2s_g!(mut v, 3, 7, 11, 15, m[blake2s_sigma(r, 6)],  m[blake2s_sigma(r, 7)])
    blake2s_g!(mut v, 0, 5, 10, 15, m[blake2s_sigma(r, 8)],  m[blake2s_sigma(r, 9)])
    blake2s_g!(mut v, 1, 6, 11, 12, m[blake2s_sigma(r, 10)], m[blake2s_sigma(r, 11)])
    blake2s_g!(mut v, 2, 7, 8,  13, m[blake2s_sigma(r, 12)], m[blake2s_sigma(r, 13)])
    blake2s_g!(mut v, 3, 4, 9,  14, m[blake2s_sigma(r, 14)], m[blake2s_sigma(r, 15)])
    r += 1
  end

  i = 0
  while i < 8
    ctx.h[i] = ctx.h[i] ^ v[i] ^ v[i + 8]
    i += 1
  end
  zeroize_u32_16!(mut m)
  zeroize_u32_16!(mut v)
end

def blake2s_inc!(mut ctx: Blake2sCtx, inc: UInt32)
  old_t0 = ctx.t0
  ctx.t0 = ctx.t0 + inc
  if ctx.t0 < old_t0
    ctx.t1 = ctx.t1 + 1_u32
  end
end

def blake2s_update_bytes!(mut ctx: Blake2sCtx, data: Bytes)
  len = data.size.to_int
  i = 0
  while i < len
    if ctx.blk_len == 64
      blake2s_inc!(mut ctx, 64_u32)
      blake2s_compress!(mut ctx, false)
      ctx.blk_len = 0
    end
    ctx.blk[ctx.blk_len] = data.byte_at(i)
    ctx.blk_len += 1
    i += 1
  end
end

def blake2s_finish!(mut ctx: Blake2sCtx) -> FixedArray[UInt8, 32]
  rem_len = ctx.blk_len.to_u32
  blake2s_inc!(mut ctx, rem_len)
  while ctx.blk_len < 64
    ctx.blk[ctx.blk_len] = 0_u8
    ctx.blk_len += 1
  end
  blake2s_compress!(mut ctx, true)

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
  i = 0
  while i < 64
    ctx.blk[i] = 0_u8
    i += 1
  end
  i = 0
  while i < 8
    ctx.h[i] = 0_u32
    i += 1
  end
  out
end

pub struct Blake2sHasher
  ctx: Blake2sCtx
end

impl Blake2sHasher
  pub def new -> Blake2sHasher
    Blake2sHasher.new(ctx: blake2s_init())
  end

  pub def update!(data: Bytes)
    blake2s_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    blake2s_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def finalize -> FixedArray[UInt8, 32]
    c = @ctx
    blake2s_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed32_to_hex(finalize)
  end
end

pub def blake2s(data: Bytes) -> FixedArray[UInt8, 32]
  ctx = blake2s_init()
  blake2s_update_bytes!(mut ctx, data)
  blake2s_finish!(mut ctx)
end

pub def blake2s_hex(data: Bytes) -> String
  fixed32_to_hex(blake2s(data))
end

# ============================================================================
# SHA3-256 (FIPS 202 — Pure Keccak-f[1600], Domain 0x06, Rate 136 Bytes)
# ============================================================================

struct Sha3Ctx
  st: FixedArray[UInt64, 25]
  blk: FixedArray[UInt8, 136]
  blk_len: Int64
end

def keccak_rc(round: Int64) -> UInt64
  if round == 0 then 0x0000000000000001_u64
  elsif round == 1 then 0x0000000000008082_u64
  elsif round == 2 then 0x800000000000808a_u64
  elsif round == 3 then 0x8000000080008000_u64
  elsif round == 4 then 0x000000000000808b_u64
  elsif round == 5 then 0x0000000080000001_u64
  elsif round == 6 then 0x8000000080008081_u64
  elsif round == 7 then 0x8000000000008009_u64
  elsif round == 8 then 0x000000000000008a_u64
  elsif round == 9 then 0x0000000000000088_u64
  elsif round == 10 then 0x0000000080008009_u64
  elsif round == 11 then 0x000000008000000a_u64
  elsif round == 12 then 0x000000008000808b_u64
  elsif round == 13 then 0x800000000000008b_u64
  elsif round == 14 then 0x8000000000008089_u64
  elsif round == 15 then 0x8000000000008003_u64
  elsif round == 16 then 0x8000000000008002_u64
  elsif round == 17 then 0x8000000000000080_u64
  elsif round == 18 then 0x000000000000800a_u64
  elsif round == 19 then 0x800000008000000a_u64
  elsif round == 20 then 0x8000000080008081_u64
  elsif round == 21 then 0x8000000000008080_u64
  elsif round == 22 then 0x0000000080000001_u64
  else 0x8000000080008008_u64
  end
end

def keccak_f1600!(mut a: FixedArray[UInt64, 25])
  c: FixedArray[UInt64, 5] = FixedArray.filled(0_u64)
  d: FixedArray[UInt64, 5] = FixedArray.filled(0_u64)
  row: FixedArray[UInt64, 5] = FixedArray.filled(0_u64)

  round = 0
  while round < 24
    # Theta
    x = 0
    while x < 5
      c[x] = a[x] ^ a[x + 5] ^ a[x + 10] ^ a[x + 15] ^ a[x + 20]
      x += 1
    end
    x = 0
    while x < 5
      d[x] = c[(x + 4) % 5] ^ rotl64(c[(x + 1) % 5], 1_u64)
      x += 1
    end
    y = 0
    while y < 5
      off = y * 5
      a[off]     = a[off] ^ d[0]
      a[off + 1] = a[off + 1] ^ d[1]
      a[off + 2] = a[off + 2] ^ d[2]
      a[off + 3] = a[off + 3] ^ d[3]
      a[off + 4] = a[off + 4] ^ d[4]
      y += 1
    end

    # Rho & Pi
    px = 1
    py = 0
    cur = a[1]
    t = 0
    while t < 24
      r = (((t + 1) * (t + 2)) / 2) % 64
      nx = py
      ny = (2 * px + 3 * py) % 5
      idx = nx + 5 * ny
      tmp = a[idx]
      a[idx] = rotl64(cur, r.to_u64)
      cur = tmp
      px = nx
      py = ny
      t += 1
    end

    # Chi
    y = 0
    while y < 5
      off = y * 5
      row[0] = a[off]
      row[1] = a[off + 1]
      row[2] = a[off + 2]
      row[3] = a[off + 3]
      row[4] = a[off + 4]
      x = 0
      while x < 5
        a[off + x] = row[x] ^ ((row[(x + 1) % 5] ^ 0xFFFFFFFFFFFFFFFF_u64) & row[(x + 2) % 5])
        x += 1
      end
      y += 1
    end

    # Iota
    a[0] = a[0] ^ keccak_rc(round)
    round += 1
  end
end

def sha3_absorb_block!(mut ctx: Sha3Ctx)
  i = 0
  while i < 17
    j = i * 8
    w = ctx.blk[j].to_u64 |
        (ctx.blk[j + 1].to_u64 << 8_u64) |
        (ctx.blk[j + 2].to_u64 << 16_u64) |
        (ctx.blk[j + 3].to_u64 << 24_u64) |
        (ctx.blk[j + 4].to_u64 << 32_u64) |
        (ctx.blk[j + 5].to_u64 << 40_u64) |
        (ctx.blk[j + 6].to_u64 << 48_u64) |
        (ctx.blk[j + 7].to_u64 << 56_u64)
    ctx.st[i] = ctx.st[i] ^ w
    i += 1
  end
  keccak_f1600!(mut ctx.st)
end

def sha3_init -> Sha3Ctx
  Sha3Ctx.new(st: FixedArray.filled(0_u64), blk: FixedArray.filled(0_u8), blk_len: 0)
end

def sha3_update_bytes!(mut ctx: Sha3Ctx, data: Bytes)
  len = data.size.to_int
  i = 0
  while i < len
    ctx.blk[ctx.blk_len] = data.byte_at(i)
    ctx.blk_len += 1
    if ctx.blk_len == 136
      sha3_absorb_block!(mut ctx)
      ctx.blk_len = 0
    end
    i += 1
  end
end

def sha3_finish!(mut ctx: Sha3Ctx) -> FixedArray[UInt8, 32]
  i = ctx.blk_len
  while i < 136
    ctx.blk[i] = 0_u8
    i += 1
  end
  # FIPS 202 SHA-3 domain suffix 0x06 and pad10*1 final bit 0x80
  ctx.blk[ctx.blk_len] = ctx.blk[ctx.blk_len] ^ 0x06_u8
  ctx.blk[135] = ctx.blk[135] ^ 0x80_u8
  sha3_absorb_block!(mut ctx)

  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 4
    w = ctx.st[i]
    j = i * 8
    out[j]     = (w & 255_u64).to_u8
    out[j + 1] = ((w >> 8_u64) & 255_u64).to_u8
    out[j + 2] = ((w >> 16_u64) & 255_u64).to_u8
    out[j + 3] = ((w >> 24_u64) & 255_u64).to_u8
    out[j + 4] = ((w >> 32_u64) & 255_u64).to_u8
    out[j + 5] = ((w >> 40_u64) & 255_u64).to_u8
    out[j + 6] = ((w >> 48_u64) & 255_u64).to_u8
    out[j + 7] = ((w >> 56_u64) & 255_u64).to_u8
    i += 1
  end
  out
end

pub struct Sha3_256Hasher
  ctx: Sha3Ctx
end

impl Sha3_256Hasher
  pub def new -> Sha3_256Hasher
    Sha3_256Hasher.new(ctx: sha3_init())
  end

  pub def update!(data: Bytes)
    sha3_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    sha3_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def finalize -> FixedArray[UInt8, 32]
    c = @ctx
    sha3_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed32_to_hex(finalize)
  end
end

pub def sha3_256(data: Bytes) -> FixedArray[UInt8, 32]
  ctx = sha3_init()
  sha3_update_bytes!(mut ctx, data)
  sha3_finish!(mut ctx)
end

pub def sha3_256_hex(data: Bytes) -> String
  fixed32_to_hex(sha3_256(data))
end

# ============================================================================
# HMAC-SHA256 & HMAC-SHA512 (RFC 2104 / RFC 4231)
# ============================================================================

def hmac_sha256_pads(key: Bytes) -> Hmac256Buf
  pads = Hmac256Buf.new
  klen = key.size.to_int
  if klen > 64
    kd = sha256(key)
    i = 0
    while i < 32
      pads.ipad[i] = kd[i] ^ 0x36_u8
      pads.opad[i] = kd[i] ^ 0x5c_u8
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

def hmac_sha256_with_pads(pads: Hmac256Buf, msg: Bytes) -> FixedArray[UInt8, 32]
  ictx = sha256_init()
  i = 0
  while i < 64
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 64_u64
  sha256_compress!(mut ictx)
  sha256_update_bytes!(mut ictx, msg)
  inner = sha256_finish!(mut ictx)

  octx = sha256_init()
  i = 0
  while i < 64
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 96_u64
  sha256_compress!(mut octx)
  i = 0
  while i < 32
    octx.blk[i] = inner[i]
    i += 1
  end
  octx.blk_len = 32
  sha256_finish!(mut octx)
end

def hmac_sha256_with_pads_fixed32(pads: Hmac256Buf, msg: FixedArray[UInt8, 32]) -> FixedArray[UInt8, 32]
  ictx = sha256_init()
  i = 0
  while i < 64
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 96_u64
  sha256_compress!(mut ictx)
  i = 0
  while i < 32
    ictx.blk[i] = msg[i]
    i += 1
  end
  ictx.blk_len = 32
  inner = sha256_finish!(mut ictx)

  octx = sha256_init()
  i = 0
  while i < 64
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 96_u64
  sha256_compress!(mut octx)
  i = 0
  while i < 32
    octx.blk[i] = inner[i]
    i += 1
  end
  octx.blk_len = 32
  sha256_finish!(mut octx)
end

def zeroize_hmac256_pads!(mut pads: Hmac256Buf)
  zeroize_fixed64!(mut pads.ipad)
  zeroize_fixed64!(mut pads.opad)
end

def zeroize_fixed128!(mut buf: FixedArray[UInt8, 128])
  trusted(reason: "dm_crypto_zeroize scrubs 128-byte fixed secret buffer via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 128)
  end
end

def zeroize_u64_8!(mut buf: FixedArray[UInt64, 8])
  trusted(reason: "dm_crypto_zeroize scrubs 64-byte SHA-512 state via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 64)
  end
end

def zeroize_u64_80!(mut buf: FixedArray[UInt64, 80])
  trusted(reason: "dm_crypto_zeroize scrubs 640-byte SHA-512 message schedule via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 640)
  end
end

def zeroize_u32_16!(mut buf: FixedArray[UInt32, 16])
  trusted(reason: "dm_crypto_zeroize scrubs 64-byte ChaCha20 state via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 64)
  end
end

def zeroize_sha512_ctx!(mut ctx: Sha512Ctx)
  zeroize_u64_8!(mut ctx.h)
  zeroize_u64_80!(mut ctx.w)
  zeroize_fixed128!(mut ctx.blk)
end

def zeroize_hmac512_pads!(mut pads: Hmac512Buf)
  zeroize_fixed128!(mut pads.ipad)
  zeroize_fixed128!(mut pads.opad)
end

def zeroize_i64_64!(mut buf: FixedArray[Int64, 64])
  trusted(reason: "dm_crypto_zeroize scrubs 512-byte Ed25519 scalar product buffer via volatile writes") do
    dm_rt.rt_crypto_zeroize(buf.as_mut_ptr, 512)
  end
end

def ct_is_zero_fixed32?(a: FixedArray[UInt8, 32]) -> Bool
  acc: UInt8 = 0_u8
  i = 0
  while i < 32
    acc = acc | a[i]
    i += 1
  end
  acc == 0_u8
end

pub def hmac_sha256(key: Bytes, msg: Bytes) -> FixedArray[UInt8, 32]
  pads = hmac_sha256_pads(key)
  res = hmac_sha256_with_pads(pads, msg)
  zeroize_hmac256_pads!(mut pads)
  res
end

pub def hmac_sha256_hex(key: Bytes, msg: Bytes) -> String
  fixed32_to_hex(hmac_sha256(key, msg))
end

pub def hmac_sha512(key: Bytes, msg: Bytes) -> FixedArray[UInt8, 64]
  pads = Hmac512Buf.new
  klen = key.size.to_int
  if klen > 128
    kd = sha512(key)
    i = 0
    while i < 64
      pads.ipad[i] = kd[i] ^ 0x36_u8
      pads.opad[i] = kd[i] ^ 0x5c_u8
      i += 1
    end
    while i < 128
      pads.ipad[i] = 0x36_u8
      pads.opad[i] = 0x5c_u8
      i += 1
    end
    zeroize_fixed64!(mut kd)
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

  ictx = sha512_init()
  i = 0
  while i < 128
    ictx.blk[i] = pads.ipad[i]
    i += 1
  end
  ictx.total_bytes = 128_u64
  sha512_compress!(mut ictx)
  sha512_update_bytes!(mut ictx, msg)
  inner = sha512_finish!(mut ictx)

  octx = sha512_init()
  i = 0
  while i < 128
    octx.blk[i] = pads.opad[i]
    i += 1
  end
  octx.total_bytes = 192_u64
  sha512_compress!(mut octx)
  i = 0
  while i < 64
    octx.blk[i] = inner[i]
    i += 1
  end
  octx.blk_len = 64
  out = sha512_finish!(mut octx)
  zeroize_hmac512_pads!(mut pads)
  zeroize_sha512_ctx!(mut ictx)
  zeroize_sha512_ctx!(mut octx)
  zeroize_fixed64!(mut inner)
  out
end

pub def hmac_sha512_hex(key: Bytes, msg: Bytes) -> String
  fixed64_to_hex(hmac_sha512(key, msg))
end

# ============================================================================
# HKDF-SHA256 (RFC 5869) & PBKDF2-HMAC-SHA256 (RFC 2898 / 6070)
# ============================================================================

pub def hkdf_sha256_extract(salt: Bytes, ikm: Bytes) -> FixedArray[UInt8, 32]
  if salt.size.to_int == 0
    zsalt: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
    zb = trusted(reason: "borrowing 32-byte zero salt FixedArray as Bytes slice") do
      Ffi.bytes_from_ptr(zsalt.as_ptr, 32)
    end
    return hmac_sha256(zb, ikm)
  end
  hmac_sha256(salt, ikm)
end

pub def try_hkdf_sha256_expand(prk: FixedArray[UInt8, 32], info: Bytes, out_len: Int64) -> Result[Array[UInt8], CryptoError]
  if out_len <= 0 || out_len > 8160
    return Err(CryptoError.invalid_input("hkdf_sha256_expand: out_len must be in 1..=8160 (got #{out_len})"))
  end
  out = Array[UInt8].with_capacity(out_len.to_u64)

  prk_b = trusted(reason: "borrowing 32-byte PRK FixedArray as Bytes slice") do
    Ffi.bytes_from_ptr(prk.as_ptr, 32)
  end
  pads = hmac_sha256_pads(prk_b)

  n_blocks = hkdf_blocks(out_len)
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
      msg.push!(info.byte_at(j))
      j += 1
    end
    msg.push!(counter.to_u8)

    prev = hmac_sha256_with_pads(pads, msg.as_bytes)
    zeroize!(mut msg)
    has_prev = true

    j = 0
    while j < 32 && out.size.to_int < out_len
      out.push!(prev[j])
      j += 1
    end
    counter += 1
  end
  zeroize_fixed32!(mut prev)
  zeroize_hmac256_pads!(mut pads)
  Ok(out)
end

pub def hkdf_sha256_expand(prk: FixedArray[UInt8, 32], info: Bytes, out_len: Int64) -> Array[UInt8]
  try_hkdf_sha256_expand(prk, info, out_len).unwrap_or(Array[UInt8].new)
end

pub def try_hkdf_sha256(salt: Bytes, ikm: Bytes, info: Bytes, out_len: Int64) -> Result[Array[UInt8], CryptoError]
  prk = hkdf_sha256_extract(salt, ikm)
  res = try_hkdf_sha256_expand(prk, info, out_len)
  zeroize_fixed32!(mut prk)
  res
end

pub def hkdf_sha256(salt: Bytes, ikm: Bytes, info: Bytes, out_len: Int64) -> Array[UInt8]
  prk = hkdf_sha256_extract(salt, ikm)
  res = hkdf_sha256_expand(prk, info, out_len)
  zeroize_fixed32!(mut prk)
  res
end

pub def hkdf_sha256_hex(salt: Bytes, ikm: Bytes, info: Bytes, out_len: Int64) -> String
  raw = hkdf_sha256(salt, ikm, info, out_len)
  bytes_to_hex(raw.as_bytes)
end

pub def try_pbkdf2_sha256(password: Bytes, salt: Bytes, iterations: Int64, dk_len: Int64) -> Result[Array[UInt8], CryptoError]
  if iterations <= 0
    return Err(CryptoError.invalid_input("pbkdf2_sha256: iterations must be >= 1"))
  end
  if dk_len <= 0 || dk_len > 137438953440
    return Err(CryptoError.invalid_input("pbkdf2_sha256: dk_len must be in 1..=(2^32 - 1) * 32"))
  end
  out = Array[UInt8].with_capacity(dk_len.to_u64)

  pads = hmac_sha256_pads(password)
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

    u = hmac_sha256_with_pads(pads, sb.as_bytes)
    t = u

    it = 1
    while it < iterations
      u = hmac_sha256_with_pads_fixed32(pads, u)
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
    zeroize_fixed32!(mut u)
    zeroize_fixed32!(mut t)
    zeroize!(mut sb)
    blk += 1
  end
  zeroize_hmac256_pads!(mut pads)
  Ok(out)
end

pub def pbkdf2_sha256(password: Bytes, salt: Bytes, iterations: Int64, dk_len: Int64) -> Array[UInt8]
  try_pbkdf2_sha256(password, salt, iterations, dk_len).unwrap_or(Array[UInt8].new)
end

pub def pbkdf2_sha256_hex(password: Bytes, salt: Bytes, iterations: Int64, dk_len: Int64) -> String
  raw = pbkdf2_sha256(password, salt, iterations, dk_len)
  bytes_to_hex(raw.as_bytes)
end

# ============================================================================
# Authenticated Encryption (AEAD) Shared Type
# ============================================================================

pub struct AeadCiphertext
  ciphertext: Array[UInt8]
  tag: FixedArray[UInt8, 16]
end

# ============================================================================
# ChaCha20 + Poly1305 + ChaCha20-Poly1305 AEAD (RFC 8439)
# ============================================================================

def chacha_qr!(mut s: FixedArray[UInt32, 16], a: Int64, b: Int64, c: Int64, d: Int64)
  s[a] = s[a] + s[b]
  s[d] = rotl32(s[d] ^ s[a], 16_u32)
  s[c] = s[c] + s[d]
  s[b] = rotl32(s[b] ^ s[c], 12_u32)
  s[a] = s[a] + s[b]
  s[d] = rotl32(s[d] ^ s[a], 8_u32)
  s[c] = s[c] + s[d]
  s[b] = rotl32(s[b] ^ s[c], 7_u32)
end

pub def chacha20_block(key: FixedArray[UInt8, 32], counter: UInt32, nonce: FixedArray[UInt8, 12]) -> FixedArray[UInt8, 64]
  init: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
  init[0]  = 0x61707865_u32
  init[1]  = 0x3320646e_u32
  init[2]  = 0x79622d32_u32
  init[3]  = 0x6b206574_u32
  init[4]  = le32_fixed32(key, 0)
  init[5]  = le32_fixed32(key, 4)
  init[6]  = le32_fixed32(key, 8)
  init[7]  = le32_fixed32(key, 12)
  init[8]  = le32_fixed32(key, 16)
  init[9]  = le32_fixed32(key, 20)
  init[10] = le32_fixed32(key, 24)
  init[11] = le32_fixed32(key, 28)
  init[12] = counter
  init[13] = le32_fixed12(nonce, 0)
  init[14] = le32_fixed12(nonce, 4)
  init[15] = le32_fixed12(nonce, 8)

  work = init
  r = 0
  while r < 10
    chacha_qr!(mut work, 0, 4, 8,  12)
    chacha_qr!(mut work, 1, 5, 9,  13)
    chacha_qr!(mut work, 2, 6, 10, 14)
    chacha_qr!(mut work, 3, 7, 11, 15)
    chacha_qr!(mut work, 0, 5, 10, 15)
    chacha_qr!(mut work, 1, 6, 11, 12)
    chacha_qr!(mut work, 2, 7, 8,  13)
    chacha_qr!(mut work, 3, 4, 9,  14)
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
  zeroize_u32_16!(mut init)
  zeroize_u32_16!(mut work)
  out
end

pub def chacha20_xor(key: FixedArray[UInt8, 32], counter: UInt32, nonce: FixedArray[UInt8, 12], data: Bytes) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(if n > 0 then n.to_u64 else 1_u64 end)
  off = 0
  ctr = counter
  while off < n
    ks = chacha20_block(key, ctr, nonce)
    j = 0
    while j < 64 && off + j < n
      out.push!(data.byte_at(off + j) ^ ks[j])
      j += 1
    end
    zeroize_fixed64!(mut ks)
    off += 64
    ctr = ctr + 1_u32
  end
  out
end

pub def poly1305_mac(key: FixedArray[UInt8, 32], msg: Bytes) -> FixedArray[UInt8, 16]
  t0 = le32_fixed32(key, 0).to_u64
  t1 = le32_fixed32(key, 4).to_u64
  t2 = le32_fixed32(key, 8).to_u64
  t3 = le32_fixed32(key, 12).to_u64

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
        blk[i] = msg.byte_at(off + i)
        i += 1
      end
      hibit = 1_u64 << 24_u64
      off += 16
    else
      i = 0
      while i < rem
        blk[i] = msg.byte_at(off + i)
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

    m0 = le32_fixed16(blk, 0).to_u64
    m1 = le32_fixed16(blk, 4).to_u64
    m2 = le32_fixed16(blk, 8).to_u64
    m3 = le32_fixed16(blk, 12).to_u64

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

  mask = (g4 >> 63_u64) - 1_u64
  inv_mask = mask ^ 0xFFFFFFFFFFFFFFFF_u64
  h0 = (h0 & inv_mask) | (g0 & mask)
  h1 = (h1 & inv_mask) | (g1 & mask)
  h2 = (h2 & inv_mask) | (g2 & mask)
  h3 = (h3 & inv_mask) | (g3 & mask)
  h4 = (h4 & inv_mask) | (g4 & mask)

  f0 = ((h0) | (h1 << 26_u64)) & 0xFFFFFFFF_u64
  f1 = ((h1 >> 6_u64) | (h2 << 20_u64)) & 0xFFFFFFFF_u64
  f2 = ((h2 >> 12_u64) | (h3 << 14_u64)) & 0xFFFFFFFF_u64
  f3 = ((h3 >> 18_u64) | (h4 << 8_u64)) & 0xFFFFFFFF_u64

  f0 = f0 + le32_fixed32(key, 16).to_u64
  f1 = f1 + le32_fixed32(key, 20).to_u64 + (f0 >> 32_u64)
  f2 = f2 + le32_fixed32(key, 24).to_u64 + (f1 >> 32_u64)
  f3 = f3 + le32_fixed32(key, 28).to_u64 + (f2 >> 32_u64)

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

def push_le64!(mut buf: Array[UInt8], v: UInt64)
  buf.push!((v & 255_u64).to_u8)
  buf.push!(((v >> 8_u64) & 255_u64).to_u8)
  buf.push!(((v >> 16_u64) & 255_u64).to_u8)
  buf.push!(((v >> 24_u64) & 255_u64).to_u8)
  buf.push!(((v >> 32_u64) & 255_u64).to_u8)
  buf.push!(((v >> 40_u64) & 255_u64).to_u8)
  buf.push!(((v >> 48_u64) & 255_u64).to_u8)
  buf.push!(((v >> 56_u64) & 255_u64).to_u8)
end

def chacha_aead_tag(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Bytes, ciphertext: Bytes) -> FixedArray[UInt8, 16]
  otk_blk = chacha20_block(key, 0_u32, nonce)
  otk: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    otk[i] = otk_blk[i]
    i += 1
  end
  zeroize_fixed64!(mut otk_blk)

  aad_len = aad.size.to_int
  ct_len = ciphertext.size.to_int
  aad_pad = pad16_len(aad_len.to_u64).to_int
  ct_pad = pad16_len(ct_len.to_u64).to_int
  total = aad_len + aad_pad + ct_len + ct_pad + 16

  mac_data = Array[UInt8].with_capacity(total.to_u64)
  i = 0
  while i < aad_len
    mac_data.push!(aad.byte_at(i))
    i += 1
  end
  i = 0
  while i < aad_pad
    mac_data.push!(0_u8)
    i += 1
  end
  i = 0
  while i < ct_len
    mac_data.push!(ciphertext.byte_at(i))
    i += 1
  end
  i = 0
  while i < ct_pad
    mac_data.push!(0_u8)
    i += 1
  end
  push_le64!(mut mac_data, aad_len.to_u64)
  push_le64!(mut mac_data, ct_len.to_u64)

  tag = poly1305_mac(otk, mac_data.as_bytes)
  zeroize_fixed32!(mut otk)
  tag
end

pub def chacha20_poly1305_encrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Bytes, plaintext: Bytes) -> AeadCiphertext
  ct = chacha20_xor(key, 1_u32, nonce, plaintext)
  tag = chacha_aead_tag(key, nonce, aad, ct.as_bytes)
  AeadCiphertext.new(ciphertext: ct, tag: tag)
end

pub def chacha20_poly1305_decrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Bytes, ciphertext: Bytes, tag: FixedArray[UInt8, 16]) -> Result[Array[UInt8], CryptoError]
  expected = chacha_aead_tag(key, nonce, aad, ciphertext)
  if !ct_eq_fixed16?(tag, expected)
    return Err(CryptoError.of("chacha20-poly1305: authentication tag mismatch"))
  end
  Ok(chacha20_xor(key, 1_u32, nonce, ciphertext))
end

# ============================================================================
# AES-256-GCM (FIPS 197 + NIST SP 800-38D, Constant-Time Algebraic S-Box & GHASH)
# ============================================================================

def aes_xtime(b: UInt8) -> UInt8
  hi = (b >> 7_u8) & 1_u8
  (b << 1_u8) ^ (hi * 0x1b_u8)
end

def aes_gf256_mul(a: UInt8, b: UInt8) -> UInt8
  p: UInt8 = 0_u8
  aa = a
  bb = b
  i = 0
  while i < 8
    mask = 0_u8 - (bb & 1_u8)
    p = p ^ (aa & mask)
    hi = (aa >> 7_u8) & 1_u8
    aa = (aa << 1_u8) ^ (hi * 0x1b_u8)
    bb = bb >> 1_u8
    i += 1
  end
  p
end

# Constant-time algebraic AES S-box (zero secret-indexed table lookups)
def aes_sbox(x: UInt8) -> UInt8
  x2 = aes_gf256_mul(x, x)
  x3 = aes_gf256_mul(x2, x)
  x6 = aes_gf256_mul(x3, x3)
  x12 = aes_gf256_mul(x6, x6)
  x15 = aes_gf256_mul(x12, x3)
  x30 = aes_gf256_mul(x15, x15)
  x60 = aes_gf256_mul(x30, x30)
  x120 = aes_gf256_mul(x60, x60)
  x240 = aes_gf256_mul(x120, x120)
  x252 = aes_gf256_mul(x240, x12)
  inv = aes_gf256_mul(x252, x2)

  u = inv.to_u32
  r1 = ((u << 1_u32) | (u >> 7_u32)) & 255_u32
  r2 = ((u << 2_u32) | (u >> 6_u32)) & 255_u32
  r3 = ((u << 3_u32) | (u >> 5_u32)) & 255_u32
  r4 = ((u << 4_u32) | (u >> 4_u32)) & 255_u32
  ((u ^ r1 ^ r2 ^ r3 ^ r4 ^ 0x63_u32) & 255_u32).to_u8
end

def aes_sub_word(w: UInt32) -> UInt32
  b0 = aes_sbox(((w >> 24_u32) & 255_u32).to_u8).to_u32
  b1 = aes_sbox(((w >> 16_u32) & 255_u32).to_u8).to_u32
  b2 = aes_sbox(((w >> 8_u32) & 255_u32).to_u8).to_u32
  b3 = aes_sbox((w & 255_u32).to_u8).to_u32
  (b0 << 24_u32) | (b1 << 16_u32) | (b2 << 8_u32) | b3
end

def aes256_key_schedule(key: FixedArray[UInt8, 32]) -> FixedArray[UInt32, 60]
  w: FixedArray[UInt32, 60] = FixedArray.filled(0_u32)
  i = 0
  while i < 8
    w[i] = be32_fixed32(key, i * 4)
    i += 1
  end
  rcon: UInt8 = 1_u8
  i = 8
  while i < 60
    temp = w[i - 1]
    if (i % 8) == 0
      temp = aes_sub_word(rotl32(temp, 8_u32)) ^ (rcon.to_u32 << 24_u32)
      rcon = aes_xtime(rcon)
    elsif (i % 8) == 4
      temp = aes_sub_word(temp)
    end
    w[i] = w[i - 8] ^ temp
    i += 1
  end
  w
end

def aes_add_round_key!(mut s: FixedArray[UInt8, 16], rk: FixedArray[UInt32, 60], round: Int64)
  c = 0
  while c < 4
    w = rk[round * 4 + c]
    off = c * 4
    s[off]     = s[off] ^ ((w >> 24_u32) & 255_u32).to_u8
    s[off + 1] = s[off + 1] ^ ((w >> 16_u32) & 255_u32).to_u8
    s[off + 2] = s[off + 2] ^ ((w >> 8_u32) & 255_u32).to_u8
    s[off + 3] = s[off + 3] ^ (w & 255_u32).to_u8
    c += 1
  end
end

def aes256_expand_key_bytes(rk: FixedArray[UInt32, 60]) -> FixedArray[UInt8, 240]
  out: FixedArray[UInt8, 240] = FixedArray.filled(0_u8)
  i = 0
  while i < 60
    w = rk[i]
    off = i * 4
    out[off]     = ((w >> 24_u32) & 255_u32).to_u8
    out[off + 1] = ((w >> 16_u32) & 255_u32).to_u8
    out[off + 2] = ((w >> 8_u32) & 255_u32).to_u8
    out[off + 3] = (w & 255_u32).to_u8
    i += 1
  end
  out
end

def zeroize_u8_240!(mut buf: FixedArray[UInt8, 240])
  trusted(reason: "dm_crypto_zeroize scrubs 240-byte AES-256 byte round key table via volatile writes") do
    CryptoRt.rt_crypto_zeroize(Mem.addr_of(mut buf), 240)
  end
end

def aes256_encrypt_block_fast(rk: FixedArray[UInt32, 60], rkb: FixedArray[UInt8, 240], inp: FixedArray[UInt8, 16]) -> FixedArray[UInt8, 16]
  dispatch cpu
    when x86_64("aes")
      p = Mem.addr_of(rkb)
      st = u8x16.from_array(inp) ^ u8x16.load(p, 0)
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 16))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 32))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 48))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 64))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 80))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 96))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 112))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 128))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 144))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 160))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 176))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 192))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 208))
      st = CryptoHw.aes_enc_last(st, u8x16.load(p, 224))
      st.to_array
    when aarch64("aes")
      p = Mem.addr_of(rkb)
      st = u8x16.from_array(inp) ^ u8x16.load(p, 0)
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 16))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 32))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 48))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 64))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 80))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 96))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 112))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 128))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 144))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 160))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 176))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 192))
      st = CryptoHw.aes_enc_round(st, u8x16.load(p, 208))
      st = CryptoHw.aes_enc_last(st, u8x16.load(p, 224))
      st.to_array
    else
      aes256_encrypt_block_sw(rk, inp)
  end
end

def aes256_encrypt_block(rk: FixedArray[UInt32, 60], inp: FixedArray[UInt8, 16]) -> FixedArray[UInt8, 16]
  rkb = aes256_expand_key_bytes(rk)
  out = aes256_encrypt_block_fast(rk, rkb, inp)
  zeroize_u8_240!(mut rkb)
  out
end

def aes256_encrypt_block_sw(rk: FixedArray[UInt32, 60], inp: FixedArray[UInt8, 16]) -> FixedArray[UInt8, 16]
  s = inp
  aes_add_round_key!(mut s, rk, 0)

  round = 1
  while round <= 14
    # SubBytes
    i = 0
    while i < 16
      s[i] = aes_sbox(s[i])
      i += 1
    end

    # ShiftRows
    t1 = s[1]
    s[1] = s[5]
    s[5] = s[9]
    s[9] = s[13]
    s[13] = t1

    t2 = s[2]
    t6 = s[6]
    s[2] = s[10]
    s[6] = s[14]
    s[10] = t2
    s[14] = t6

    t15 = s[15]
    s[15] = s[11]
    s[11] = s[7]
    s[7] = s[3]
    s[3] = t15

    # MixColumns (rounds 1..13)
    if round < 14
      c = 0
      while c < 4
        base = c * 4
        a0 = s[base]
        a1 = s[base + 1]
        a2 = s[base + 2]
        a3 = s[base + 3]
        t = a0 ^ a1 ^ a2 ^ a3
        s[base]     = a0 ^ t ^ aes_xtime(a0 ^ a1)
        s[base + 1] = a1 ^ t ^ aes_xtime(a1 ^ a2)
        s[base + 2] = a2 ^ t ^ aes_xtime(a2 ^ a3)
        s[base + 3] = a3 ^ t ^ aes_xtime(a3 ^ a0)
        c += 1
      end
    end

    aes_add_round_key!(mut s, rk, round)
    round += 1
  end
  s
end

#[align(16)]
struct GcmState
  hi: UInt64
  lo: UInt64
end

# Constant-time GF(2^128) multiplication (NIST SP 800-38D Algorithm 1) — portable fallback
def ghash_mul_sw(x: GcmState, y: GcmState) -> GcmState
  z_hi: UInt64 = 0_u64
  z_lo: UInt64 = 0_u64
  v_hi = y.hi
  v_lo = y.lo

  i = 0
  while i < 128
    bit = if i < 64
      (x.hi >> (63 - i).to_u64) & 1_u64
    else
      (x.lo >> (127 - i).to_u64) & 1_u64
    end
    mask = 0_u64 - bit
    z_hi = z_hi ^ (v_hi & mask)
    z_lo = z_lo ^ (v_lo & mask)

    rmask = 0_u64 - (v_lo & 1_u64)
    v_lo = (v_lo >> 1_u64) | (v_hi << 63_u64)
    v_hi = (v_hi >> 1_u64) ^ (0xe100000000000000_u64 & rmask)
    i += 1
  end
  GcmState.new(hi: z_hi, lo: z_lo)
end

# Hardware-accelerated GF(2^128) GHASH multiply (`PCLMULQDQ` on x86_64, `PMULL` on ARM64 via `dispatch cpu`),
# using Karatsuba 3-CLMUL + 2-CLMUL reduction mod x^128 + x^7 + x^2 + x + 1.
def ghash_mul(x: GcmState, y: GcmState) -> GcmState
  dispatch cpu
    when x86_64("pclmulqdq")
      a0 = x.hi.bit_reverse
      a1 = x.lo.bit_reverse
      b0 = y.hi.bit_reverse
      b1 = y.lo.bit_reverse
      p0 = CryptoHw.clmul64(a0, b0)
      p2 = CryptoHw.clmul64(a1, b1)
      p1 = CryptoHw.clmul64(a0 ^ a1, b0 ^ b1) ^ p0 ^ p2
      c0 = p0.to_u64
      c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
      c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
      c3 = (p2 >> 64_u128).to_u64
      r3 = CryptoHw.clmul64(c3, 0x87_u64)
      c1 = c1 ^ r3.to_u64
      c2 = c2 ^ (r3 >> 64_u128).to_u64
      r2 = CryptoHw.clmul64(c2, 0x87_u64)
      c0 = c0 ^ r2.to_u64
      c1 = c1 ^ (r2 >> 64_u128).to_u64
      GcmState.new(hi: c0.bit_reverse, lo: c1.bit_reverse)
    when aarch64("pmull")
      a0 = x.hi.bit_reverse
      a1 = x.lo.bit_reverse
      b0 = y.hi.bit_reverse
      b1 = y.lo.bit_reverse
      p0 = CryptoHw.clmul64(a0, b0)
      p2 = CryptoHw.clmul64(a1, b1)
      p1 = CryptoHw.clmul64(a0 ^ a1, b0 ^ b1) ^ p0 ^ p2
      c0 = p0.to_u64
      c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
      c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
      c3 = (p2 >> 64_u128).to_u64
      r3 = CryptoHw.clmul64(c3, 0x87_u64)
      c1 = c1 ^ r3.to_u64
      c2 = c2 ^ (r3 >> 64_u128).to_u64
      r2 = CryptoHw.clmul64(c2, 0x87_u64)
      c0 = c0 ^ r2.to_u64
      c1 = c1 ^ (r2 >> 64_u128).to_u64
      GcmState.new(hi: c0.bit_reverse, lo: c1.bit_reverse)
    else
      ghash_mul_sw(x, y)
  end
end

def ghash_update_bytes!(mut y: GcmState, h: GcmState, data: Bytes)
  n = data.size.to_int
  return if n == 0
  p = data.as_ptr
  dispatch cpu
    when x86_64("pclmulqdq")
      b0 = h.hi.bit_reverse
      b1 = h.lo.bit_reverse
      b01 = b0 ^ b1
      off = 0
      while off + 16 <= n
        v = u64x2.load(p, off).to_array
        y.hi = y.hi ^ Bits.bswap64(v[0])
        y.lo = y.lo ^ Bits.bswap64(v[1])
        a0 = y.hi.bit_reverse
        a1 = y.lo.bit_reverse
        p0 = CryptoHw.clmul64(a0, b0)
        p2 = CryptoHw.clmul64(a1, b1)
        p1 = CryptoHw.clmul64(a0 ^ a1, b01) ^ p0 ^ p2
        c0 = p0.to_u64
        c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
        c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
        c3 = (p2 >> 64_u128).to_u64
        r3 = CryptoHw.clmul64(c3, 0x87_u64)
        c1 = c1 ^ r3.to_u64
        c2 = c2 ^ (r3 >> 64_u128).to_u64
        r2 = CryptoHw.clmul64(c2, 0x87_u64)
        c0 = c0 ^ r2.to_u64
        c1 = c1 ^ (r2 >> 64_u128).to_u64
        y.hi = c0.bit_reverse
        y.lo = c1.bit_reverse
        off += 16
      end
      if off < n
        blk: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
        rem = n - off
        i = 0
        while i < rem
          blk[i] = data.byte_at(off + i)
          i += 1
        end
        y.hi = y.hi ^ be64_fixed16(blk, 0)
        y.lo = y.lo ^ be64_fixed16(blk, 8)
        a0 = y.hi.bit_reverse
        a1 = y.lo.bit_reverse
        p0 = CryptoHw.clmul64(a0, b0)
        p2 = CryptoHw.clmul64(a1, b1)
        p1 = CryptoHw.clmul64(a0 ^ a1, b01) ^ p0 ^ p2
        c0 = p0.to_u64
        c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
        c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
        c3 = (p2 >> 64_u128).to_u64
        r3 = CryptoHw.clmul64(c3, 0x87_u64)
        c1 = c1 ^ r3.to_u64
        c2 = c2 ^ (r3 >> 64_u128).to_u64
        r2 = CryptoHw.clmul64(c2, 0x87_u64)
        c0 = c0 ^ r2.to_u64
        c1 = c1 ^ (r2 >> 64_u128).to_u64
        y.hi = c0.bit_reverse
        y.lo = c1.bit_reverse
      end
    when aarch64("pmull")
      b0 = h.hi.bit_reverse
      b1 = h.lo.bit_reverse
      b01 = b0 ^ b1
      off = 0
      while off + 16 <= n
        v = u64x2.load(p, off).to_array
        y.hi = y.hi ^ Bits.bswap64(v[0])
        y.lo = y.lo ^ Bits.bswap64(v[1])
        a0 = y.hi.bit_reverse
        a1 = y.lo.bit_reverse
        p0 = CryptoHw.clmul64(a0, b0)
        p2 = CryptoHw.clmul64(a1, b1)
        p1 = CryptoHw.clmul64(a0 ^ a1, b01) ^ p0 ^ p2
        c0 = p0.to_u64
        c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
        c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
        c3 = (p2 >> 64_u128).to_u64
        r3 = CryptoHw.clmul64(c3, 0x87_u64)
        c1 = c1 ^ r3.to_u64
        c2 = c2 ^ (r3 >> 64_u128).to_u64
        r2 = CryptoHw.clmul64(c2, 0x87_u64)
        c0 = c0 ^ r2.to_u64
        c1 = c1 ^ (r2 >> 64_u128).to_u64
        y.hi = c0.bit_reverse
        y.lo = c1.bit_reverse
        off += 16
      end
      if off < n
        blk: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
        rem = n - off
        i = 0
        while i < rem
          blk[i] = data.byte_at(off + i)
          i += 1
        end
        y.hi = y.hi ^ be64_fixed16(blk, 0)
        y.lo = y.lo ^ be64_fixed16(blk, 8)
        a0 = y.hi.bit_reverse
        a1 = y.lo.bit_reverse
        p0 = CryptoHw.clmul64(a0, b0)
        p2 = CryptoHw.clmul64(a1, b1)
        p1 = CryptoHw.clmul64(a0 ^ a1, b01) ^ p0 ^ p2
        c0 = p0.to_u64
        c1 = (p0 >> 64_u128).to_u64 ^ p1.to_u64
        c2 = (p1 >> 64_u128).to_u64 ^ p2.to_u64
        c3 = (p2 >> 64_u128).to_u64
        r3 = CryptoHw.clmul64(c3, 0x87_u64)
        c1 = c1 ^ r3.to_u64
        c2 = c2 ^ (r3 >> 64_u128).to_u64
        r2 = CryptoHw.clmul64(c2, 0x87_u64)
        c0 = c0 ^ r2.to_u64
        c1 = c1 ^ (r2 >> 64_u128).to_u64
        y.hi = c0.bit_reverse
        y.lo = c1.bit_reverse
      end
    else
      off = 0
      blk: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
      while off < n
        rem = n - off
        chunk = if rem >= 16 then 16 else rem end
        i = 0
        while i < chunk
          blk[i] = data.byte_at(off + i)
          i += 1
        end
        while i < 16
          blk[i] = 0_u8
          i += 1
        end
        y.hi = y.hi ^ be64_fixed16(blk, 0)
        y.lo = y.lo ^ be64_fixed16(blk, 8)
        y = ghash_mul_sw(y, h)
        off += chunk
      end
  end
end

def gcm_inc32!(mut ctr: FixedArray[UInt8, 16])
  w = (ctr[12].to_u32 << 24_u32) | (ctr[13].to_u32 << 16_u32) | (ctr[14].to_u32 << 8_u32) | ctr[15].to_u32
  w = w + 1_u32
  ctr[12] = ((w >> 24_u32) & 255_u32).to_u8
  ctr[13] = ((w >> 16_u32) & 255_u32).to_u8
  ctr[14] = ((w >> 8_u32) & 255_u32).to_u8
  ctr[15] = (w & 255_u32).to_u8
end

def gcm_gctr(rk: FixedArray[UInt32, 60], rkb: FixedArray[UInt8, 240], icb: FixedArray[UInt8, 16], data: Bytes) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(if n > 0 then n.to_u64 else 1_u64 end)
  return out if n == 0
  cb = icb
  dispatch cpu
    when x86_64("aes")
      p = Mem.addr_of(rkb)
      k0 = u8x16.load(p, 0)
      k1 = u8x16.load(p, 16)
      k2 = u8x16.load(p, 32)
      k3 = u8x16.load(p, 48)
      k4 = u8x16.load(p, 64)
      k5 = u8x16.load(p, 80)
      k6 = u8x16.load(p, 96)
      k7 = u8x16.load(p, 112)
      k8 = u8x16.load(p, 128)
      k9 = u8x16.load(p, 144)
      k10 = u8x16.load(p, 160)
      k11 = u8x16.load(p, 176)
      k12 = u8x16.load(p, 192)
      k13 = u8x16.load(p, 208)
      k14 = u8x16.load(p, 224)
      off = 0
      while off < n
        st = u8x16.from_array(cb) ^ k0
        st = CryptoHw.aes_enc_round(st, k1)
        st = CryptoHw.aes_enc_round(st, k2)
        st = CryptoHw.aes_enc_round(st, k3)
        st = CryptoHw.aes_enc_round(st, k4)
        st = CryptoHw.aes_enc_round(st, k5)
        st = CryptoHw.aes_enc_round(st, k6)
        st = CryptoHw.aes_enc_round(st, k7)
        st = CryptoHw.aes_enc_round(st, k8)
        st = CryptoHw.aes_enc_round(st, k9)
        st = CryptoHw.aes_enc_round(st, k10)
        st = CryptoHw.aes_enc_round(st, k11)
        st = CryptoHw.aes_enc_round(st, k12)
        st = CryptoHw.aes_enc_round(st, k13)
        st = CryptoHw.aes_enc_last(st, k14)
        ks = st.to_array
        j = 0
        while j < 16 && off + j < n
          out.push!(data.byte_at(off + j) ^ ks[j])
          j += 1
        end
        zeroize_fixed16!(mut ks)
        gcm_inc32!(mut cb)
        off += 16
      end
    when aarch64("aes")
      p = Mem.addr_of(rkb)
      k0 = u8x16.load(p, 0)
      k1 = u8x16.load(p, 16)
      k2 = u8x16.load(p, 32)
      k3 = u8x16.load(p, 48)
      k4 = u8x16.load(p, 64)
      k5 = u8x16.load(p, 80)
      k6 = u8x16.load(p, 96)
      k7 = u8x16.load(p, 112)
      k8 = u8x16.load(p, 128)
      k9 = u8x16.load(p, 144)
      k10 = u8x16.load(p, 160)
      k11 = u8x16.load(p, 176)
      k12 = u8x16.load(p, 192)
      k13 = u8x16.load(p, 208)
      k14 = u8x16.load(p, 224)
      off = 0
      while off < n
        st = u8x16.from_array(cb) ^ k0
        st = CryptoHw.aes_enc_round(st, k1)
        st = CryptoHw.aes_enc_round(st, k2)
        st = CryptoHw.aes_enc_round(st, k3)
        st = CryptoHw.aes_enc_round(st, k4)
        st = CryptoHw.aes_enc_round(st, k5)
        st = CryptoHw.aes_enc_round(st, k6)
        st = CryptoHw.aes_enc_round(st, k7)
        st = CryptoHw.aes_enc_round(st, k8)
        st = CryptoHw.aes_enc_round(st, k9)
        st = CryptoHw.aes_enc_round(st, k10)
        st = CryptoHw.aes_enc_round(st, k11)
        st = CryptoHw.aes_enc_round(st, k12)
        st = CryptoHw.aes_enc_round(st, k13)
        st = CryptoHw.aes_enc_last(st, k14)
        ks = st.to_array
        j = 0
        while j < 16 && off + j < n
          out.push!(data.byte_at(off + j) ^ ks[j])
          j += 1
        end
        zeroize_fixed16!(mut ks)
        gcm_inc32!(mut cb)
        off += 16
      end
    else
      off = 0
      while off < n
        ks = aes256_encrypt_block_sw(rk, cb)
        j = 0
        while j < 16 && off + j < n
          out.push!(data.byte_at(off + j) ^ ks[j])
          j += 1
        end
        zeroize_fixed16!(mut ks)
        gcm_inc32!(mut cb)
        off += 16
      end
  end
  out
end

def gcm_compute_tag(rk: FixedArray[UInt32, 60], rkb: FixedArray[UInt8, 240], j0: FixedArray[UInt8, 16], aad: Bytes, ciphertext: Bytes) -> FixedArray[UInt8, 16]
  zeros: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  h_blk = aes256_encrypt_block_fast(rk, rkb, zeros)
  h = GcmState.new(hi: be64_fixed16(h_blk, 0), lo: be64_fixed16(h_blk, 8))
  zeroize_fixed16!(mut h_blk)

  s = GcmState.new(hi: 0_u64, lo: 0_u64)
  ghash_update_bytes!(mut s, h, aad)
  ghash_update_bytes!(mut s, h, ciphertext)

  # Final length block: 64-bit big-endian bit lengths of AAD and ciphertext
  s.hi = s.hi ^ (aad.size * 8_u64)
  s.lo = s.lo ^ (ciphertext.size * 8_u64)
  s = ghash_mul(s, h)

  mask = aes256_encrypt_block_fast(rk, rkb, j0)
  tag: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 8
    shift = ((7 - i) * 8).to_u64
    tag[i]     = (((s.hi >> shift) & 255_u64).to_u8) ^ mask[i]
    tag[i + 8] = (((s.lo >> shift) & 255_u64).to_u8) ^ mask[i + 8]
    i += 1
  end
  zeroize_fixed16!(mut mask)
  tag
end

def gcm_make_j0(nonce: FixedArray[UInt8, 12]) -> FixedArray[UInt8, 16]
  j0: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 12
    j0[i] = nonce[i]
    i += 1
  end
  j0[15] = 1_u8
  j0
end

pub def aes256_gcm_encrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Bytes, plaintext: Bytes) -> AeadCiphertext
  rk = aes256_key_schedule(key)
  rkb = aes256_expand_key_bytes(rk)
  j0 = gcm_make_j0(nonce)
  icb = j0
  gcm_inc32!(mut icb)
  ct = gcm_gctr(rk, rkb, icb, plaintext)
  tag = gcm_compute_tag(rk, rkb, j0, aad, ct.as_bytes)
  zeroize_u8_240!(mut rkb)
  zeroize_u32_60!(mut rk)
  AeadCiphertext.new(ciphertext: ct, tag: tag)
end

pub def aes256_gcm_decrypt(key: FixedArray[UInt8, 32], nonce: FixedArray[UInt8, 12], aad: Bytes, ciphertext: Bytes, tag: FixedArray[UInt8, 16]) -> Result[Array[UInt8], CryptoError]
  if ciphertext.size.to_int > 68719476704
    return Err(CryptoError.invalid_input("aes256-gcm: ciphertext exceeds NIST SP 800-38D 64 GiB counter limit"))
  end
  rk = aes256_key_schedule(key)
  rkb = aes256_expand_key_bytes(rk)
  j0 = gcm_make_j0(nonce)
  expected = gcm_compute_tag(rk, rkb, j0, aad, ciphertext)
  if !ct_eq_fixed16?(tag, expected)
    zeroize_u8_240!(mut rkb)
    zeroize_u32_60!(mut rk)
    return Err(CryptoError.of("aes256-gcm: authentication tag mismatch"))
  end
  icb = j0
  gcm_inc32!(mut icb)
  pt = gcm_gctr(rk, rkb, icb, ciphertext)
  zeroize_u8_240!(mut rkb)
  zeroize_u32_60!(mut rk)
  Ok(pt)
end

# ============================================================================
# GF(2^255 - 19) Field Arithmetic (16 x 16-bit Signed Limbs, Constant-Time)
# ============================================================================

struct Fe25519
  v: FixedArray[Int64, 16]
end

def fe_zero -> Fe25519
  Fe25519.new(v: FixedArray.filled(0))
end

def fe_one -> Fe25519
  o = fe_zero()
  o.v[0] = 1
  o
end

def fe_car!(mut o: Fe25519)
  i = 0
  while i < 16
    o.v[i] = o.v[i] + 65536
    c = o.v[i] >> 16
    if i < 15
      o.v[i + 1] = o.v[i + 1] + c - 1
    else
      o.v[0] = o.v[0] + 38 * (c - 1)
    end
    o.v[i] = o.v[i] - (c << 16)
    i += 1
  end
end

def fe_sel!(mut p: Fe25519, mut q: Fe25519, b: Int64)
  c = 0 - (b & 1)
  i = 0
  while i < 16
    t = c & (p.v[i] ^ q.v[i])
    p.v[i] = p.v[i] ^ t
    q.v[i] = q.v[i] ^ t
    i += 1
  end
end

def fe_add(a: Fe25519, b: Fe25519) -> Fe25519
  o = fe_zero()
  i = 0
  while i < 16
    o.v[i] = a.v[i] + b.v[i]
    i += 1
  end
  o
end

def fe_sub(a: Fe25519, b: Fe25519) -> Fe25519
  o = fe_zero()
  i = 0
  while i < 16
    o.v[i] = a.v[i] - b.v[i]
    i += 1
  end
  o
end

def fe_mul(a: Fe25519, b: Fe25519) -> Fe25519
  t: FixedArray[Int64, 31] = FixedArray.filled(0)
  i = 0
  while i < 16
    ai = a.v[i]
    j = 0
    while j < 16
      t[i + j] = t[i + j] + ai * b.v[j]
      j += 1
    end
    i += 1
  end
  i = 0
  while i < 15
    t[i] = t[i] + 38 * t[i + 16]
    i += 1
  end
  o = fe_zero()
  i = 0
  while i < 16
    o.v[i] = t[i]
    i += 1
  end
  fe_car!(mut o)
  fe_car!(mut o)
  o
end

def fe_sq(a: Fe25519) -> Fe25519
  fe_mul(a, a)
end

def fe_inv(i: Fe25519) -> Fe25519
  c = i
  a = 253
  while a >= 0
    c = fe_sq(c)
    if a != 2 && a != 4
      c = fe_mul(c, i)
    end
    a -= 1
  end
  c
end

def fe_pow2523(i: Fe25519) -> Fe25519
  c = i
  a = 250
  while a >= 0
    c = fe_sq(c)
    if a != 1
      c = fe_mul(c, i)
    end
    a -= 1
  end
  c
end

def fe_unpack(inp: FixedArray[UInt8, 32]) -> Fe25519
  o = fe_zero()
  i = 0
  while i < 16
    o.v[i] = inp[2 * i].to_i64 + (inp[2 * i + 1].to_i64 << 8)
    i += 1
  end
  o.v[15] = o.v[15] & 0x7fff
  o
end

def fe_pack(n: Fe25519) -> FixedArray[UInt8, 32]
  t = n
  fe_car!(mut t)
  fe_car!(mut t)
  fe_car!(mut t)

  m = fe_zero()
  j = 0
  while j < 2
    m.v[0] = t.v[0] - 0xffed
    i = 1
    while i < 15
      m.v[i] = t.v[i] - 0xffff - ((m.v[i - 1] >> 16) & 1)
      m.v[i - 1] = m.v[i - 1] & 0xffff
      i += 1
    end
    m.v[15] = t.v[15] - 0x7fff - ((m.v[14] >> 16) & 1)
    b = (m.v[15] >> 16) & 1
    m.v[14] = m.v[14] & 0xffff
    fe_sel!(mut t, mut m, 1 - b)
    j += 1
  end

  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 16
    out[2 * i]     = (t.v[i] & 255).to_u8
    out[2 * i + 1] = ((t.v[i] >> 8) & 255).to_u8
    i += 1
  end
  out
end

def fe_parity(a: Fe25519) -> UInt8
  d = fe_pack(a)
  d[0] & 1_u8
end

def fe_neq?(a: Fe25519, b: Fe25519) -> Bool
  pa = fe_pack(a)
  pb = fe_pack(b)
  !ct_eq_fixed32?(pa, pb)
end

# ============================================================================
# X25519 Diffie-Hellman Key Agreement (RFC 7748)
# ============================================================================

pub def x25519(scalar: FixedArray[UInt8, 32], u_coord: FixedArray[UInt8, 32]) -> FixedArray[UInt8, 32]
  z = scalar
  z[0] = z[0] & 248_u8
  z[31] = (z[31] & 127_u8) | 64_u8

  x = fe_unpack(u_coord)
  a = fe_one()
  b = x
  c = fe_zero()
  d = fe_one()

  a24 = fe_zero()
  a24.v[0] = 0xdb41
  a24.v[1] = 1

  i = 254
  while i >= 0
    r = ((z[i >> 3] >> (i & 7).to_u8) & 1_u8).to_i64
    fe_sel!(mut a, mut b, r)
    fe_sel!(mut c, mut d, r)

    e = fe_add(a, c)
    a = fe_sub(a, c)
    c = fe_add(b, d)
    b = fe_sub(b, d)
    dd = fe_sq(e)
    f = fe_sq(a)
    a = fe_mul(c, a)
    c = fe_mul(b, e)
    e = fe_add(a, c)
    a = fe_sub(a, c)
    b = fe_sq(a)
    c = fe_sub(dd, f)
    a = fe_mul(c, a24)
    a = fe_add(a, dd)
    c = fe_mul(c, a)
    a = fe_mul(dd, f)
    d = fe_mul(b, x)
    b = fe_sq(e)

    fe_sel!(mut a, mut b, r)
    fe_sel!(mut c, mut d, r)
    i -= 1
  end

  zeroize_fixed32!(mut z)
  fe_pack(fe_mul(a, fe_inv(c)))
end

# Safe X25519 key agreement enforcing RFC 7748 Section 6.1 contributory check:
# rejects low-order peer points that produce an all-zero shared secret.
pub def try_x25519(scalar: FixedArray[UInt8, 32], u_coord: FixedArray[UInt8, 32]) -> Result[FixedArray[UInt8, 32], CryptoError]
  shared = x25519(scalar, u_coord)
  if ct_is_zero_fixed32?(shared)
    zeroize_fixed32!(mut shared)
    return Err(CryptoError.weak_key("x25519: all-zero shared secret rejected (low-order peer public key, RFC 7748 §6.1)"))
  end
  Ok(shared)
end

pub def x25519_valid_shared?(shared: FixedArray[UInt8, 32]) -> Bool
  !ct_is_zero_fixed32?(shared)
end

pub def x25519_public_key(secret: FixedArray[UInt8, 32]) -> FixedArray[UInt8, 32]
  base: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  base[0] = 9_u8
  x25519(secret, base)
end

# ============================================================================
# Ed25519 Digital Signatures (RFC 8032)
# ============================================================================

struct EdPoint
  x: Fe25519
  y: Fe25519
  z: Fe25519
  t: Fe25519
end

def ed_const_d -> Fe25519
  o = fe_zero()
  o.v[0]  = 0x78a3
  o.v[1]  = 0x1359
  o.v[2]  = 0x4dca
  o.v[3]  = 0x75eb
  o.v[4]  = 0xd8ab
  o.v[5]  = 0x4141
  o.v[6]  = 0x0a4d
  o.v[7]  = 0x0070
  o.v[8]  = 0xe898
  o.v[9]  = 0x7779
  o.v[10] = 0x4079
  o.v[11] = 0x8cc7
  o.v[12] = 0xfe73
  o.v[13] = 0x2b6f
  o.v[14] = 0x6cee
  o.v[15] = 0x5203
  o
end

def ed_const_d2 -> Fe25519
  o = fe_zero()
  o.v[0]  = 0xf159
  o.v[1]  = 0x26b2
  o.v[2]  = 0x9b94
  o.v[3]  = 0xebd6
  o.v[4]  = 0xb156
  o.v[5]  = 0x8283
  o.v[6]  = 0x149a
  o.v[7]  = 0x00e0
  o.v[8]  = 0xd130
  o.v[9]  = 0xeef3
  o.v[10] = 0x80f2
  o.v[11] = 0x198e
  o.v[12] = 0xfce7
  o.v[13] = 0x56df
  o.v[14] = 0xd9dc
  o.v[15] = 0x2406
  o
end

def ed_const_sqrtm1 -> Fe25519
  o = fe_zero()
  o.v[0]  = 0xa0b0
  o.v[1]  = 0x4a0e
  o.v[2]  = 0x1b27
  o.v[3]  = 0xc4ee
  o.v[4]  = 0xe478
  o.v[5]  = 0xad2f
  o.v[6]  = 0x1806
  o.v[7]  = 0x2f43
  o.v[8]  = 0xd7a7
  o.v[9]  = 0x3dfb
  o.v[10] = 0x0099
  o.v[11] = 0x2b4d
  o.v[12] = 0xdf0b
  o.v[13] = 0x4fc1
  o.v[14] = 0x2480
  o.v[15] = 0x2b83
  o
end

def ed_basepoint -> EdPoint
  bx = fe_zero()
  bx.v[0]  = 0xd51a
  bx.v[1]  = 0x8f25
  bx.v[2]  = 0x2d60
  bx.v[3]  = 0xc956
  bx.v[4]  = 0xa7b2
  bx.v[5]  = 0x9525
  bx.v[6]  = 0xc760
  bx.v[7]  = 0x692c
  bx.v[8]  = 0xdc5c
  bx.v[9]  = 0xfdd6
  bx.v[10] = 0xe231
  bx.v[11] = 0xc0a4
  bx.v[12] = 0x53fe
  bx.v[13] = 0xcd6e
  bx.v[14] = 0x36d3
  bx.v[15] = 0x2169

  by = fe_zero()
  by.v[0] = 0x6658
  i = 1
  while i < 16
    by.v[i] = 0x6666
    i += 1
  end

  EdPoint.new(x: bx, y: by, z: fe_one(), t: fe_mul(bx, by))
end

def ed_neutral -> EdPoint
  EdPoint.new(x: fe_zero(), y: fe_one(), z: fe_one(), t: fe_zero())
end

def ed_cswap!(mut p: EdPoint, mut q: EdPoint, b: Int64)
  fe_sel!(mut p.x, mut q.x, b)
  fe_sel!(mut p.y, mut q.y, b)
  fe_sel!(mut p.z, mut q.z, b)
  fe_sel!(mut p.t, mut q.t, b)
end

# Complete unified addition in extended twisted Edwards coordinates
def ed_add(p: EdPoint, q: EdPoint) -> EdPoint
  d2 = ed_const_d2()
  a = fe_mul(fe_sub(p.y, p.x), fe_sub(q.y, q.x))
  b = fe_mul(fe_add(p.y, p.x), fe_add(q.y, q.x))
  c = fe_mul(fe_mul(p.t, d2), q.t)
  zz = fe_mul(p.z, q.z)
  d = fe_add(zz, zz)
  e = fe_sub(b, a)
  f = fe_sub(d, c)
  g = fe_add(d, c)
  h = fe_add(b, a)
  EdPoint.new(x: fe_mul(e, f), y: fe_mul(g, h), z: fe_mul(f, g), t: fe_mul(e, h))
end

def ed_scalarmult(q: EdPoint, s: FixedArray[UInt8, 32]) -> EdPoint
  p = ed_neutral()
  qq = q
  i = 255
  while i >= 0
    b = ((s[i >> 3] >> (i & 7).to_u8) & 1_u8).to_i64
    ed_cswap!(mut p, mut qq, b)
    qq = ed_add(qq, p)
    p = ed_add(p, p)
    ed_cswap!(mut p, mut qq, b)
    i -= 1
  end
  p
end

def ed_pack(p: EdPoint) -> FixedArray[UInt8, 32]
  zi = fe_inv(p.z)
  tx = fe_mul(p.x, zi)
  ty = fe_mul(p.y, zi)
  r = fe_pack(ty)
  r[31] = r[31] ^ (fe_parity(tx) << 7_u8)
  r
end

struct EdUnpackResult
  ok: Bool
  point: EdPoint
end

# Unpacks 32-byte Ed25519 point and returns -A (negated X & T) for verification equation S*B + k*(-A) == R
def ed_unpack_neg(pk: FixedArray[UInt8, 32]) -> EdUnpackResult
  y = fe_unpack(pk)
  # Check y < p (RFC 8032 canonical encoding check)
  y_canon = fe_pack(y)
  y_in = pk
  y_in[31] = y_in[31] & 0x7f_u8
  if !ct_eq_fixed32?(y_canon, y_in)
    return EdUnpackResult.new(ok: false, point: ed_neutral())
  end

  d = ed_const_d()
  y2 = fe_sq(y)
  num = fe_sub(y2, fe_one())
  den = fe_add(fe_mul(y2, d), fe_one())
  den2 = fe_sq(den)
  den3 = fe_mul(den2, den)
  den7 = fe_mul(fe_sq(den3), den)

  x = fe_mul(fe_mul(num, den3), fe_pow2523(fe_mul(num, den7)))
  chk = fe_mul(den, fe_sq(x))
  if fe_neq?(chk, num)
    if fe_neq?(chk, fe_sub(fe_zero(), num))
      return EdUnpackResult.new(ok: false, point: ed_neutral())
    end
    x = fe_mul(x, ed_const_sqrtm1())
  end

  sign_bit = (pk[31] >> 7_u8) & 1_u8
  if !fe_neq?(x, fe_zero()) && sign_bit == 1_u8
    return EdUnpackResult.new(ok: false, point: ed_neutral())
  end
  if fe_parity(x) != sign_bit
    x = fe_sub(fe_zero(), x)
  end

  # Negate X to yield -A = (-X, Y, 1, -X*Y)
  neg_x = fe_sub(fe_zero(), x)
  EdUnpackResult.new(ok: true, point: EdPoint.new(x: neg_x, y: y, z: fe_one(), t: fe_mul(neg_x, y)))
end

def ed_l_byte(i: Int64) -> Int64
  if i == 0 then 0xed
  elsif i == 1 then 0xd3
  elsif i == 2 then 0xf5
  elsif i == 3 then 0x5c
  elsif i == 4 then 0x1a
  elsif i == 5 then 0x63
  elsif i == 6 then 0x12
  elsif i == 7 then 0x58
  elsif i == 8 then 0xd6
  elsif i == 9 then 0x9c
  elsif i == 10 then 0xf7
  elsif i == 11 then 0xa2
  elsif i == 12 then 0xde
  elsif i == 13 then 0xf9
  elsif i == 14 then 0xde
  elsif i == 15 then 0x14
  elsif i == 31 then 0x10
  else 0
  end
end

def ed_mod_l(mut x: FixedArray[Int64, 64]) -> FixedArray[UInt8, 32]
  i = 63
  while i >= 32
    carry: Int64 = 0
    j = i - 32
    k = i - 12
    while j < k
      x[j] = x[j] + carry - 16 * x[i] * ed_l_byte(j - (i - 32))
      carry = (x[j] + 128) >> 8
      x[j] = x[j] - (carry << 8)
      j += 1
    end
    x[j] = x[j] + carry
    x[i] = 0
    i -= 1
  end

  carry: Int64 = 0
  j = 0
  while j < 32
    x[j] = x[j] + carry - (x[31] >> 4) * ed_l_byte(j)
    carry = x[j] >> 8
    x[j] = x[j] & 255
    j += 1
  end
  j = 0
  while j < 32
    x[j] = x[j] - carry * ed_l_byte(j)
    j += 1
  end

  r: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    if i < 31
      x[i + 1] = x[i + 1] + (x[i] >> 8)
    end
    r[i] = (x[i] & 255).to_u8
    i += 1
  end
  r
end

def ed_reduce64(h: FixedArray[UInt8, 64]) -> FixedArray[UInt8, 32]
  x: FixedArray[Int64, 64] = FixedArray.filled(0)
  i = 0
  while i < 64
    x[i] = h[i].to_i64
    i += 1
  end
  ed_mod_l(mut x)
end

def ed_scalar_lt_l?(s: FixedArray[UInt8, 32]) -> Bool
  i = 31
  while i >= 0
    sb = s[i].to_i64
    lb = ed_l_byte(i)
    return true if sb < lb
    return false if sb > lb
    i -= 1
  end
  false
end

pub def ed25519_public_key(seed: FixedArray[UInt8, 32]) -> FixedArray[UInt8, 32]
  sb = trusted(reason: "borrowing 32-byte Ed25519 seed as Bytes slice for SHA-512") do
    Ffi.bytes_from_ptr(seed.as_ptr, 32)
  end
  h = sha512(sb)
  a: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    a[i] = h[i]
    i += 1
  end
  a[0] = a[0] & 248_u8
  a[31] = (a[31] & 127_u8) | 64_u8

  pk = ed_pack(ed_scalarmult(ed_basepoint(), a))
  zeroize_fixed64!(mut h)
  zeroize_fixed32!(mut a)
  pk
end

pub def ed25519_sign(seed: FixedArray[UInt8, 32], msg: Bytes) -> FixedArray[UInt8, 64]
  sb = trusted(reason: "borrowing 32-byte Ed25519 seed as Bytes slice for SHA-512") do
    Ffi.bytes_from_ptr(seed.as_ptr, 32)
  end
  h = sha512(sb)
  a: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    a[i] = h[i]
    i += 1
  end
  a[0] = a[0] & 248_u8
  a[31] = (a[31] & 127_u8) | 64_u8

  bp = ed_basepoint()
  pk = ed_pack(ed_scalarmult(bp, a))

  # r = SHA-512(prefix || msg) mod L
  rh = Sha512Hasher.new
  i = 32
  while i < 64
    rh.update_byte!(h[i])
    i += 1
  end
  rh.update!(msg)
  r_digest = rh.finalize
  r_scalar = ed_reduce64(r_digest)
  r_bytes = ed_pack(ed_scalarmult(bp, r_scalar))

  # k = SHA-512(R || A || msg) mod L
  kh = Sha512Hasher.new
  i = 0
  while i < 32
    kh.update_byte!(r_bytes[i])
    i += 1
  end
  i = 0
  while i < 32
    kh.update_byte!(pk[i])
    i += 1
  end
  kh.update!(msg)
  k_digest = kh.finalize
  k_scalar = ed_reduce64(k_digest)

  # S = (r + k * a) mod L
  x: FixedArray[Int64, 64] = FixedArray.filled(0)
  i = 0
  while i < 32
    x[i] = r_scalar[i].to_i64
    i += 1
  end
  i = 0
  while i < 32
    ki = k_scalar[i].to_i64
    j = 0
    while j < 32
      x[i + j] = x[i + j] + ki * a[j].to_i64
      j += 1
    end
    i += 1
  end
  s_bytes = ed_mod_l(mut x)

  sig: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    sig[i] = r_bytes[i]
    sig[i + 32] = s_bytes[i]
    i += 1
  end

  zeroize_i64_64!(mut x)
  zeroize_sha512_ctx!(mut rh.ctx)
  zeroize_fixed64!(mut h)
  zeroize_fixed32!(mut a)
  zeroize_fixed64!(mut r_digest)
  zeroize_fixed32!(mut r_scalar)
  zeroize_fixed64!(mut k_digest)
  zeroize_fixed32!(mut k_scalar)
  sig
end

pub def ed25519_verify(pub_key: FixedArray[UInt8, 32], msg: Bytes, sig: FixedArray[UInt8, 64]) -> Bool
  r_sig: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  s_sig: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    r_sig[i] = sig[i]
    s_sig[i] = sig[i + 32]
    i += 1
  end

  # RFC 8032 Section 5.1.7: S must be strictly less than L (non-malleable)
  return false if !ed_scalar_lt_l?(s_sig)

  unpacked = ed_unpack_neg(pub_key)
  return false if !unpacked.ok

  # k = SHA-512(R || A || msg) mod L
  kh = Sha512Hasher.new
  i = 0
  while i < 32
    kh.update_byte!(r_sig[i])
    i += 1
  end
  i = 0
  while i < 32
    kh.update_byte!(pub_key[i])
    i += 1
  end
  kh.update!(msg)
  k_scalar = ed_reduce64(kh.finalize)

  # Check S*B + k*(-A) == R
  sb_pt = ed_scalarmult(ed_basepoint(), s_sig)
  ka_pt = ed_scalarmult(unpacked.point, k_scalar)
  r_check = ed_pack(ed_add(sb_pt, ka_pt))

  ct_eq_fixed32?(r_check, r_sig)
end

# ============================================================================
# SHA-384 (FIPS 180-4) + HMAC-SHA384 + HKDF-SHA384
# ============================================================================

pub def zeroize_fixed48!(mut buf: FixedArray[UInt8, 48])
  i = 0
  while i < 48
    buf[i] = 0_u8
    i += 1
  end
end

pub def ct_eq_fixed48?(a: FixedArray[UInt8, 48], b: FixedArray[UInt8, 48]) -> Bool
  diff = 0_u8
  i = 0
  while i < 48
    diff = diff | (a[i] ^ b[i])
    i += 1
  end
  diff == 0_u8
end

pub def fixed48_to_hex(d: FixedArray[UInt8, 48]) -> String
  out = String.with_capacity(96)
  i = 0
  while i < 48
    b = d[i].to_u32
    out.push_byte!(hex_nibble_lower(b >> 4_u32))
    out.push_byte!(hex_nibble_lower(b & 15_u32))
    i += 1
  end
  out
end

def sha384_init -> Sha512Ctx
  ctx = sha512_init()
  ctx.h[0] = 0xcbbb9d5dc1059ed8_u64
  ctx.h[1] = 0x629a292a367cd507_u64
  ctx.h[2] = 0x9159015a3070dd17_u64
  ctx.h[3] = 0x152fecd8f70e5939_u64
  ctx.h[4] = 0x67332667ffc00b31_u64
  ctx.h[5] = 0x8eb44a8768581511_u64
  ctx.h[6] = 0xdb0c2e0d64f98fa7_u64
  ctx.h[7] = 0x47b5481dbefa4fa4_u64
  ctx
end

def sha384_finish!(mut ctx: Sha512Ctx) -> FixedArray[UInt8, 48]
  full = sha512_finish!(mut ctx)
  out: FixedArray[UInt8, 48] = FixedArray.filled(0_u8)
  i = 0
  while i < 48
    out[i] = full[i]
    i += 1
  end
  out
end

pub struct Sha384Hasher
  ctx: Sha512Ctx
end

impl Sha384Hasher
  pub def new -> Sha384Hasher
    Sha384Hasher.new(ctx: sha384_init())
  end

  pub def update!(data: Bytes)
    sha512_update_bytes!(mut @ctx, data)
  end

  pub def update_str!(s: StrView)
    sha512_update_bytes!(mut @ctx, s.as_bytes)
  end

  pub def update_byte!(b: UInt8)
    sha512_push_byte!(mut @ctx, b)
  end

  pub def finalize -> FixedArray[UInt8, 48]
    c = @ctx
    sha384_finish!(mut c)
  end

  pub def finalize_hex -> String
    fixed48_to_hex(finalize)
  end
end

pub def sha384(data: Bytes) -> FixedArray[UInt8, 48]
  ctx = sha384_init()
  sha512_update_bytes!(mut ctx, data)
  sha384_finish!(mut ctx)
end

pub def sha384_hex(data: Bytes) -> String
  fixed48_to_hex(sha384(data))
end

pub def hmac_sha384(key: Bytes, msg: Bytes) -> FixedArray[UInt8, 48]
  kblk: FixedArray[UInt8, 128] = FixedArray.filled(0_u8)
  klen = key.size.to_int
  if klen > 128
    kh = sha384(key)
    i = 0
    while i < 48
      kblk[i] = kh[i]
      i += 1
    end
  else
    i = 0
    while i < klen
      kblk[i] = key.byte_at(i)
      i += 1
    end
  end

  inner = Sha384Hasher.new
  i = 0
  while i < 128
    inner.update_byte!(kblk[i] ^ 0x36_u8)
    i += 1
  end
  inner.update!(msg)
  idig = inner.finalize

  outer = Sha384Hasher.new
  i = 0
  while i < 128
    outer.update_byte!(kblk[i] ^ 0x5c_u8)
    i += 1
  end
  i = 0
  while i < 48
    outer.update_byte!(idig[i])
    i += 1
  end
  outer.finalize
end

pub def hmac_sha384_hex(key: Bytes, msg: Bytes) -> String
  fixed48_to_hex(hmac_sha384(key, msg))
end

pub def hkdf_sha384_extract(salt: Bytes, ikm: Bytes) -> FixedArray[UInt8, 48]
  if salt.size.to_int == 0
    zeros = Array[UInt8].with_capacity(48_u64)
    i = 0
    while i < 48
      zeros.push!(0_u8)
      i += 1
    end
    hmac_sha384(zeros.as_bytes, ikm)
  else
    hmac_sha384(salt, ikm)
  end
end

pub def try_hkdf_sha384_expand(prk: FixedArray[UInt8, 48], info: Bytes, out_len: Int64) -> Result[Array[UInt8], CryptoError]
  return Err(CryptoError.invalid_input("hkdf-sha384: invalid out_len")) if out_len < 0 || out_len > 12240
  out = Array[UInt8].with_capacity(out_len.to_size)
  return Ok(out) if out_len == 0
  prk_arr = Array[UInt8].with_capacity(48_u64)
  i = 0
  while i < 48
    prk_arr.push!(prk[i])
    i += 1
  end
  nblocks = (out_len + 47) / 48
  prev = Array[UInt8].new
  ctr = 1
  while ctr <= nblocks
    msg = Array[UInt8].with_capacity((prev.size.to_int + info.size.to_int + 1).to_size)
    k = 0
    while k < prev.size.to_int
      msg.push!(prev[k])
      k += 1
    end
    k = 0
    while k < info.size.to_int
      msg.push!(info.byte_at(k))
      k += 1
    end
    msg.push!(ctr.to_u8)
    t = hmac_sha384(prk_arr.as_bytes, msg.as_bytes)
    prev = Array[UInt8].with_capacity(48_u64)
    k = 0
    while k < 48
      prev.push!(t[k])
      if out.size.to_int < out_len
        out.push!(t[k])
      end
      k += 1
    end
    ctr += 1
  end
  zeroize!(mut prk_arr)
  zeroize!(mut prev)
  Ok(out)
end

pub def hkdf_sha384_expand(prk: FixedArray[UInt8, 48], info: Bytes, out_len: Int64) -> Array[UInt8]
  try_hkdf_sha384_expand(prk, info, out_len).unwrap_or(Array[UInt8].new)
end

pub def try_hkdf_sha384(salt: Bytes, ikm: Bytes, info: Bytes, out_len: Int64) -> Result[Array[UInt8], CryptoError]
  prk = hkdf_sha384_extract(salt, ikm)
  res = try_hkdf_sha384_expand(prk, info, out_len)
  zeroize_fixed48!(mut prk)
  res
end

pub def hkdf_sha384(salt: Bytes, ikm: Bytes, info: Bytes, out_len: Int64) -> Array[UInt8]
  try_hkdf_sha384(salt, ikm, info, out_len).unwrap_or(Array[UInt8].new)
end

# ============================================================================
# AES-128-GCM (NIST SP 800-38D — Mandatory TLS 1.3 Cipher Suite)
# ============================================================================

def zeroize_u32_44!(mut buf: FixedArray[UInt32, 44])
  i = 0
  while i < 44
    buf[i] = 0_u32
    i += 1
  end
end

def aes128_rot_word(w: UInt32) -> UInt32
  (w << 8_u32) | (w >> 24_u32)
end

def aes128_key_schedule(key: FixedArray[UInt8, 16]) -> FixedArray[UInt32, 44]
  rcon = [0x01000000_u32, 0x02000000_u32, 0x04000000_u32, 0x08000000_u32, 0x10000000_u32, 0x20000000_u32, 0x40000000_u32, 0x80000000_u32, 0x1b000000_u32, 0x36000000_u32]
  w: FixedArray[UInt32, 44] = FixedArray.filled(0_u32)
  i = 0
  while i < 4
    j = i * 4
    w[i] = (key[j].to_u32 << 24_u32) | (key[j + 1].to_u32 << 16_u32) | (key[j + 2].to_u32 << 8_u32) | key[j + 3].to_u32
    i += 1
  end
  i = 4
  while i < 44
    tmp = w[i - 1]
    if (i % 4) == 0
      tmp = aes_sub_word(aes128_rot_word(tmp)) ^ rcon[(i / 4) - 1]
    end
    w[i] = w[i - 4] ^ tmp
    i += 1
  end
  w
end

def aes128_add_round_key!(mut s: FixedArray[UInt8, 16], rk: FixedArray[UInt32, 44], round: Int64)
  c = 0
  while c < 4
    word = rk[round * 4 + c]
    base = c * 4
    s[base]     = s[base]     ^ ((word >> 24_u32) & 255_u32).to_u8
    s[base + 1] = s[base + 1] ^ ((word >> 16_u32) & 255_u32).to_u8
    s[base + 2] = s[base + 2] ^ ((word >> 8_u32)  & 255_u32).to_u8
    s[base + 3] = s[base + 3] ^ (word & 255_u32).to_u8
    c += 1
  end
end

def aes128_sub_bytes!(mut s: FixedArray[UInt8, 16])
  i = 0
  while i < 16
    s[i] = aes_sbox(s[i])
    i += 1
  end
end

def aes128_shift_rows!(mut s: FixedArray[UInt8, 16])
  t = s[1]
  s[1] = s[5]
  s[5] = s[9]
  s[9] = s[13]
  s[13] = t

  t1 = s[2]
  t2 = s[6]
  s[2] = s[10]
  s[6] = s[14]
  s[10] = t1
  s[14] = t2

  t3 = s[15]
  s[15] = s[11]
  s[11] = s[7]
  s[7] = s[3]
  s[3] = t3
end

def aes128_mix_columns!(mut s: FixedArray[UInt8, 16])
  c = 0
  while c < 4
    i = c * 4
    a0 = s[i]
    a1 = s[i + 1]
    a2 = s[i + 2]
    a3 = s[i + 3]
    s[i]     = aes_xtime(a0) ^ aes_xtime(a1) ^ a1 ^ a2 ^ a3
    s[i + 1] = a0 ^ aes_xtime(a1) ^ aes_xtime(a2) ^ a2 ^ a3
    s[i + 2] = a0 ^ a1 ^ aes_xtime(a2) ^ aes_xtime(a3) ^ a3
    s[i + 3] = aes_xtime(a0) ^ a0 ^ a1 ^ a2 ^ aes_xtime(a3)
    c += 1
  end
end

def aes128_encrypt_block(rk: FixedArray[UInt32, 44], input: FixedArray[UInt8, 16]) -> FixedArray[UInt8, 16]
  s = input
  aes128_add_round_key!(mut s, rk, 0)
  r = 1
  while r <= 9
    aes128_sub_bytes!(mut s)
    aes128_shift_rows!(mut s)
    aes128_mix_columns!(mut s)
    aes128_add_round_key!(mut s, rk, r)
    r += 1
  end
  aes128_sub_bytes!(mut s)
  aes128_shift_rows!(mut s)
  aes128_add_round_key!(mut s, rk, 10)
  s
end

def gcm128_gctr(rk: FixedArray[UInt32, 44], icb: FixedArray[UInt8, 16], data: Bytes) -> Array[UInt8]
  n = data.size.to_int
  out = Array[UInt8].with_capacity(n.to_size)
  cb = icb
  off = 0
  while off < n
    ks = aes128_encrypt_block(rk, cb)
    j = 0
    while j < 16 && off + j < n
      out.push!(data.byte_at(off + j) ^ ks[j])
      j += 1
    end
    zeroize_fixed16!(mut ks)
    gcm_inc32!(mut cb)
    off += 16
  end
  out
end

def gcm128_compute_tag(rk: FixedArray[UInt32, 44], j0: FixedArray[UInt8, 16], aad: Bytes, ciphertext: Bytes) -> FixedArray[UInt8, 16]
  zeros: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  h_blk = aes128_encrypt_block(rk, zeros)
  h = GcmState.new(hi: be64_fixed16(h_blk, 0), lo: be64_fixed16(h_blk, 8))
  zeroize_fixed16!(mut h_blk)

  s = GcmState.new(hi: 0_u64, lo: 0_u64)
  ghash_update_bytes!(mut s, h, aad)
  ghash_update_bytes!(mut s, h, ciphertext)
  s.hi = s.hi ^ (aad.size * 8_u64)
  s.lo = s.lo ^ (ciphertext.size * 8_u64)
  s = ghash_mul(s, h)

  mask = aes128_encrypt_block(rk, j0)
  tag: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 8
    shift = ((7 - i) * 8).to_u64
    tag[i]     = (((s.hi >> shift) & 255_u64).to_u8) ^ mask[i]
    tag[i + 8] = (((s.lo >> shift) & 255_u64).to_u8) ^ mask[i + 8]
    i += 1
  end
  zeroize_fixed16!(mut mask)
  tag
end

pub def aes128_gcm_encrypt(key: FixedArray[UInt8, 16], nonce: FixedArray[UInt8, 12], aad: Bytes, plaintext: Bytes) -> AeadCiphertext
  rk = aes128_key_schedule(key)
  j0 = gcm_make_j0(nonce)
  icb = j0
  gcm_inc32!(mut icb)
  ct = gcm128_gctr(rk, icb, plaintext)
  tag = gcm128_compute_tag(rk, j0, aad, ct.as_bytes)
  zeroize_u32_44!(mut rk)
  AeadCiphertext.new(ciphertext: ct, tag: tag)
end

pub def aes128_gcm_decrypt(key: FixedArray[UInt8, 16], nonce: FixedArray[UInt8, 12], aad: Bytes, ciphertext: Bytes, tag: FixedArray[UInt8, 16]) -> Result[Array[UInt8], CryptoError]
  if ciphertext.size.to_int > 68719476704
    return Err(CryptoError.invalid_input("aes128-gcm: ciphertext exceeds 64 GiB counter limit"))
  end
  rk = aes128_key_schedule(key)
  j0 = gcm_make_j0(nonce)
  expected = gcm128_compute_tag(rk, j0, aad, ciphertext)
  if !ct_eq_fixed16?(tag, expected)
    zeroize_u32_44!(mut rk)
    return Err(CryptoError.of("aes128-gcm: authentication tag mismatch"))
  end
  icb = j0
  gcm_inc32!(mut icb)
  pt = gcm128_gctr(rk, icb, ciphertext)
  zeroize_u32_44!(mut rk)
  Ok(pt)
end

# ============================================================================
# BigInt Big-Endian Byte Helpers (for NIST P-256 & RSA)
# ============================================================================

pub def bigint_from_be_bytes(data: Bytes) -> BigInt
  n = data.size.to_int
  acc = BigInt.zero
  base24 = BigInt.from_i64(16777216)
  base8 = BigInt.from_i64(256)
  i = 0
  while i + 3 <= n
    chunk = (data.byte_at(i).to_i64 << 16) | (data.byte_at(i + 1).to_i64 << 8) | data.byte_at(i + 2).to_i64
    acc = acc.mul(base24).add(BigInt.from_i64(chunk))
    i += 3
  end
  while i < n
    acc = acc.mul(base8).add(BigInt.from_i64(data.byte_at(i).to_i64))
    i += 1
  end
  acc
end

pub def bigint_to_be_bytes(val: BigInt, out_len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(out_len.to_size)
  i = 0
  while i < out_len
    out.push!(0_u8)
    i += 1
  end
  cur = val.abs
  base256 = BigInt.from_i64(256)
  pos = out_len - 1
  while pos >= 0 && !cur.zero?
    dr = cur.div_rem(base256) or break
    rem_s = dr.rem.to_s
    rem_v = 0
    ri = 0
    while ri < rem_s.size
      rem_v = rem_v * 10 + (rem_s.byte_at(ri).to_i64 - 48)
      ri += 1
    end
    out[pos] = rem_v.to_u8
    cur = dr.quot
    pos -= 1
  end
  out
end

def bigint_mod(a: BigInt, m: BigInt) -> BigInt
  dr = a.div_rem(m) or return BigInt.zero
  r = dr.rem
  if r.neg?
    r.add(m)
  else
    r
  end
end

def bigint_mod_inv(a: BigInt, m: BigInt) -> Result[BigInt, CryptoError]
  # Fermat's little theorem for prime m: a^(m - 2) mod m
  a_mod = bigint_mod(a, m)
  return Err(CryptoError.invalid_input("modular inverse of zero")) if a_mod.zero?
  exp = m.sub(BigInt.from_i64(2))
  match a_mod.mod_pow(exp, m)
    when Ok(v)  then Ok(v)
    when Err(_) then Err(CryptoError.of("mod_pow failed"))
  end
end

# ============================================================================
# NIST P-256 (secp256r1) Elliptic Curve — ECDH & ECDSA (RFC 6979)
# ============================================================================

def p256_p -> BigInt
  # 2^256 - 2^224 + 2^192 + 2^96 - 1
  BigInt.parse("115792089210356248762697446949407573530086143415290314195533631308867097853951").unwrap_or(BigInt.zero)
end

def p256_n -> BigInt
  BigInt.parse("115792089210356248762697446949407573529996955224135760342422259061068512044369").unwrap_or(BigInt.zero)
end

def p256_b -> BigInt
  BigInt.parse("41058363725152142129326129780047268409114441015993725554835256314039467401291").unwrap_or(BigInt.zero)
end

def p256_gx -> BigInt
  BigInt.parse("48439561293906451759052585252797914202762949526041747995844080717082404635286").unwrap_or(BigInt.zero)
end

def p256_gy -> BigInt
  BigInt.parse("36134250956749795798585127919587881956611106672985015071877198253568414405109").unwrap_or(BigInt.zero)
end

struct P256Jac
  x: BigInt
  y: BigInt
  z: BigInt
  inf: Bool
end

impl P256Jac
  def infinity -> P256Jac
    P256Jac.new(x: BigInt.zero, y: BigInt.one, z: BigInt.zero, inf: true)
  end

  def from_affine(x: BigInt, y: BigInt) -> P256Jac
    P256Jac.new(x: x, y: y, z: BigInt.one, inf: false)
  end
end

def p256_double(pt: P256Jac, p: BigInt) -> P256Jac
  return P256Jac.infinity if pt.inf || pt.y.zero?
  # Standard Jacobian doubling for a = -3:
  # delta = Z^2
  # gamma = Y^2
  # beta  = X * gamma
  # alpha = 3 * (X - delta) * (X + delta)
  # X3 = alpha^2 - 8*beta
  # Z3 = (Y + Z)^2 - gamma - delta
  # Y3 = alpha * (4*beta - X3) - 8*gamma^2
  delta = bigint_mod(pt.z.mul(pt.z), p)
  gamma = bigint_mod(pt.y.mul(pt.y), p)
  beta  = bigint_mod(pt.x.mul(gamma), p)
  alpha = bigint_mod(BigInt.from_i64(3).mul(pt.x.sub(delta)).mul(pt.x.add(delta)), p)
  x3 = bigint_mod(alpha.mul(alpha).sub(BigInt.from_i64(8).mul(beta)), p)
  yz = pt.y.add(pt.z)
  z3 = bigint_mod(yz.mul(yz).sub(gamma).sub(delta), p)
  y3 = bigint_mod(alpha.mul(BigInt.from_i64(4).mul(beta).sub(x3)).sub(BigInt.from_i64(8).mul(gamma).mul(gamma)), p)
  P256Jac.new(x: x3, y: y3, z: z3, inf: false)
end

def p256_add(a: P256Jac, b: P256Jac, p: BigInt) -> P256Jac
  return b if a.inf
  return a if b.inf
  z1z1 = bigint_mod(a.z.mul(a.z), p)
  z2z2 = bigint_mod(b.z.mul(b.z), p)
  u1 = bigint_mod(a.x.mul(z2z2), p)
  u2 = bigint_mod(b.x.mul(z1z1), p)
  s1 = bigint_mod(a.y.mul(b.z).mul(z2z2), p)
  s2 = bigint_mod(b.y.mul(a.z).mul(z1z1), p)
  h = bigint_mod(u2.sub(u1), p)
  r = bigint_mod(s2.sub(s1), p)
  if h.zero?
    if r.zero?
      return p256_double(a, p)
    else
      return P256Jac.infinity
    end
  end
  hh = bigint_mod(h.mul(h), p)
  hhh = bigint_mod(h.mul(hh), p)
  v = bigint_mod(u1.mul(hh), p)
  x3 = bigint_mod(r.mul(r).sub(hhh).sub(BigInt.from_i64(2).mul(v)), p)
  y3 = bigint_mod(r.mul(v.sub(x3)).sub(s1.mul(hhh)), p)
  z3 = bigint_mod(h.mul(a.z).mul(b.z), p)
  P256Jac.new(x: x3, y: y3, z: z3, inf: false)
end

def p256_scalar_mul(pt: P256Jac, scalar: BigInt, p: BigInt) -> P256Jac
  s_bytes = bigint_to_be_bytes(scalar, 32)
  res = P256Jac.infinity
  bi = 0
  while bi < 32
    b = s_bytes[bi].to_i64
    bit = 7
    while bit >= 0
      res = p256_double(res, p)
      if ((b >> bit) & 1) == 1
        res = p256_add(res, pt, p)
      end
      bit -= 1
    end
    bi += 1
  end
  res
end

struct P256Affine
  x: BigInt
  y: BigInt
end

def p256_to_affine(pt: P256Jac, p: BigInt) -> Result[P256Affine, CryptoError]
  return Err(CryptoError.invalid_input("P-256 point at infinity")) if pt.inf || pt.z.zero?
  zinv = try bigint_mod_inv(pt.z, p)
  zinv2 = bigint_mod(zinv.mul(zinv), p)
  zinv3 = bigint_mod(zinv2.mul(zinv), p)
  ax = bigint_mod(pt.x.mul(zinv2), p)
  ay = bigint_mod(pt.y.mul(zinv3), p)
  Ok(P256Affine.new(x: ax, y: ay))
end

def p256_parse_uncompressed(pub_bytes: Bytes, p: BigInt) -> Result[P256Jac, CryptoError]
  return Err(CryptoError.invalid_input("P-256 public key must be 65 bytes uncompressed (0x04 || X || Y)")) if pub_bytes.size.to_int != 65 || pub_bytes.byte_at(0) != 0x04_u8
  xb = Array[UInt8].with_capacity(32_u64)
  yb = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    xb.push!(pub_bytes.byte_at(1 + i))
    yb.push!(pub_bytes.byte_at(33 + i))
    i += 1
  end
  x = bigint_from_be_bytes(xb.as_bytes)
  y = bigint_from_be_bytes(yb.as_bytes)
  return Err(CryptoError.invalid_input("P-256 coordinates >= p")) if x.compare(p) >= 0 || y.compare(p) >= 0
  # Verify y^2 == x^3 - 3x + b (mod p)
  lhs = bigint_mod(y.mul(y), p)
  rhs = bigint_mod(x.mul(x).mul(x).sub(BigInt.from_i64(3).mul(x)).add(p256_b()), p)
  return Err(CryptoError.invalid_input("P-256 point not on curve")) if lhs.compare(rhs) != 0
  Ok(P256Jac.from_affine(x, y))
end

pub def p256_public_key(priv: FixedArray[UInt8, 32]) -> Result[FixedArray[UInt8, 65], CryptoError]
  p = p256_p()
  n = p256_n()
  pb = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    pb.push!(priv[i])
    i += 1
  end
  d = bigint_from_be_bytes(pb.as_bytes)
  zeroize!(mut pb)
  return Err(CryptoError.invalid_input("P-256 private scalar out of range [1, n-1]")) if d.zero? || d.compare(n) >= 0
  g = P256Jac.from_affine(p256_gx(), p256_gy())
  q = p256_scalar_mul(g, d, p)
  aff = try p256_to_affine(q, p)
  xb = bigint_to_be_bytes(aff.x, 32)
  yb = bigint_to_be_bytes(aff.y, 32)
  out: FixedArray[UInt8, 65] = FixedArray.filled(0_u8)
  out[0] = 0x04_u8
  i = 0
  while i < 32
    out[1 + i] = xb[i]
    out[33 + i] = yb[i]
    i += 1
  end
  Ok(out)
end

pub def p256_ecdh(priv: FixedArray[UInt8, 32], peer_pub: Bytes) -> Result[FixedArray[UInt8, 32], CryptoError]
  p = p256_p()
  n = p256_n()
  pb = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    pb.push!(priv[i])
    i += 1
  end
  d = bigint_from_be_bytes(pb.as_bytes)
  zeroize!(mut pb)
  return Err(CryptoError.invalid_input("P-256 private scalar out of range")) if d.zero? || d.compare(n) >= 0
  peer = try p256_parse_uncompressed(peer_pub, p)
  shared = p256_scalar_mul(peer, d, p)
  aff = try p256_to_affine(shared, p)
  xb = bigint_to_be_bytes(aff.x, 32)
  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    out[i] = xb[i]
    i += 1
  end
  zeroize!(mut xb)
  Ok(out)
end

# RFC 6979 deterministic nonce generation (HMAC-SHA256) for P-256
def p256_rfc6979_k(priv: FixedArray[UInt8, 32], digest32: Array[UInt8], n: BigInt) -> BigInt
  v = Array[UInt8].with_capacity(32_u64)
  k = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    v.push!(0x01_u8)
    k.push!(0x00_u8)
    i += 1
  end

  # K = HMAC(K, V || 0x00 || priv || h1)
  m0 = Array[UInt8].with_capacity(97_u64)
  i = 0
  while i < 32
    m0.push!(v[i])
    i += 1
  end
  m0.push!(0x00_u8)
  i = 0
  while i < 32
    m0.push!(priv[i])
    i += 1
  end
  i = 0
  while i < 32
    m0.push!(digest32[i])
    i += 1
  end
  kh = hmac_sha256(k.as_bytes, m0.as_bytes)
  i = 0
  while i < 32
    k[i] = kh[i]
    i += 1
  end
  vh = hmac_sha256(k.as_bytes, v.as_bytes)
  i = 0
  while i < 32
    v[i] = vh[i]
    i += 1
  end

  # K = HMAC(K, V || 0x01 || priv || h1)
  i = 0
  while i < 32
    m0[i] = v[i]
    i += 1
  end
  m0[32] = 0x01_u8
  kh2 = hmac_sha256(k.as_bytes, m0.as_bytes)
  i = 0
  while i < 32
    k[i] = kh2[i]
    i += 1
  end
  vh2 = hmac_sha256(k.as_bytes, v.as_bytes)
  i = 0
  while i < 32
    v[i] = vh2[i]
    i += 1
  end

  while true
    vh3 = hmac_sha256(k.as_bytes, v.as_bytes)
    i = 0
    while i < 32
      v[i] = vh3[i]
      i += 1
    end
    cand = bigint_from_be_bytes(v.as_bytes)
    if !cand.zero? && cand.compare(n) < 0
      zeroize!(mut m0)
      zeroize!(mut k)
      zeroize!(mut v)
      return cand
    end
    # Retry with K = HMAC(K, V || 0x00)
    m_retry = Array[UInt8].with_capacity(33_u64)
    i = 0
    while i < 32
      m_retry.push!(v[i])
      i += 1
    end
    m_retry.push!(0x00_u8)
    kr = hmac_sha256(k.as_bytes, m_retry.as_bytes)
    i = 0
    while i < 32
      k[i] = kr[i]
      i += 1
    end
    vr = hmac_sha256(k.as_bytes, v.as_bytes)
    i = 0
    while i < 32
      v[i] = vr[i]
      i += 1
    end
  end
  BigInt.one
end

pub def p256_sign_digest(priv: FixedArray[UInt8, 32], digest: Bytes) -> Result[FixedArray[UInt8, 64], CryptoError]
  p = p256_p()
  n = p256_n()
  pb = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    pb.push!(priv[i])
    i += 1
  end
  d = bigint_from_be_bytes(pb.as_bytes)
  zeroize!(mut pb)
  return Err(CryptoError.invalid_input("P-256 private key out of range")) if d.zero? || d.compare(n) >= 0

  # Truncate/left-pad digest to 32 bytes
  d32 = Array[UInt8].with_capacity(32_u64)
  dlen = digest.size.to_int
  if dlen >= 32
    i = 0
    while i < 32
      d32.push!(digest.byte_at(i))
      i += 1
    end
  else
    i = 0
    while i < 32 - dlen
      d32.push!(0_u8)
      i += 1
    end
    i = 0
    while i < dlen
      d32.push!(digest.byte_at(i))
      i += 1
    end
  end
  z = bigint_from_be_bytes(d32.as_bytes)
  k = p256_rfc6979_k(priv, d32, n)
  g = P256Jac.from_affine(p256_gx(), p256_gy())
  rp = p256_scalar_mul(g, k, p)
  aff = try p256_to_affine(rp, p)
  r = bigint_mod(aff.x, n)
  return Err(CryptoError.of("P-256 r == 0")) if r.zero?
  kinv = try bigint_mod_inv(k, n)
  s = bigint_mod(kinv.mul(z.add(r.mul(d))), n)
  return Err(CryptoError.of("P-256 s == 0")) if s.zero?

  rb = bigint_to_be_bytes(r, 32)
  sb = bigint_to_be_bytes(s, 32)
  sig: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  i = 0
  while i < 32
    sig[i] = rb[i]
    sig[32 + i] = sb[i]
    i += 1
  end
  Ok(sig)
end

pub def p256_sign(priv: FixedArray[UInt8, 32], msg: Bytes) -> Result[FixedArray[UInt8, 64], CryptoError]
  h = sha256(msg)
  ha = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    ha.push!(h[i])
    i += 1
  end
  p256_sign_digest(priv, ha.as_bytes)
end

pub def p256_verify_digest(pub_key: Bytes, digest: Bytes, sig_rs: Bytes) -> Bool
  return false if sig_rs.size.to_int != 64
  p = p256_p()
  n = p256_n()
  q = match p256_parse_uncompressed(pub_key, p)
    when Ok(pt) then pt
    when Err(_) then return false
  end

  rb = Array[UInt8].with_capacity(32_u64)
  sb = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    rb.push!(sig_rs.byte_at(i))
    sb.push!(sig_rs.byte_at(32 + i))
    i += 1
  end
  r = bigint_from_be_bytes(rb.as_bytes)
  s = bigint_from_be_bytes(sb.as_bytes)
  return false if r.zero? || r.compare(n) >= 0 || s.zero? || s.compare(n) >= 0

  # Leftmost 32 bytes of digest
  dlen = digest.size.to_int
  use_len = if dlen > 32 then 32 else dlen end
  db = Array[UInt8].with_capacity(use_len.to_size)
  i = 0
  while i < use_len
    db.push!(digest.byte_at(i))
    i += 1
  end
  z = bigint_from_be_bytes(db.as_bytes)

  w = match bigint_mod_inv(s, n)
    when Ok(v)  then v
    when Err(_) then return false
  end
  u1 = bigint_mod(z.mul(w), n)
  u2 = bigint_mod(r.mul(w), n)

  g = P256Jac.from_affine(p256_gx(), p256_gy())
  p1 = p256_scalar_mul(g, u1, p)
  p2 = p256_scalar_mul(q, u2, p)
  sum = p256_add(p1, p2, p)
  aff = match p256_to_affine(sum, p)
    when Ok(a)  then a
    when Err(_) then return false
  end
  bigint_mod(aff.x, n).compare(r) == 0
end

pub def p256_verify(pub_key: Bytes, msg: Bytes, sig_rs: Bytes) -> Bool
  h = sha256(msg)
  ha = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    ha.push!(h[i])
    i += 1
  end
  p256_verify_digest(pub_key, ha.as_bytes, sig_rs)
end

# ============================================================================
# RSA (RFC 8017 — PKCS#1 v1.5 & RSA-PSS with SHA-256 / SHA-384)
# ============================================================================

pub def rsa_mgf1_sha256(seed: Bytes, mask_len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(mask_len.to_size)
  ctr = 0_u32
  slen = seed.size.to_int
  while out.size.to_int < mask_len
    buf = Array[UInt8].with_capacity((slen + 4).to_size)
    i = 0
    while i < slen
      buf.push!(seed.byte_at(i))
      i += 1
    end
    buf.push!(((ctr >> 24_u32) & 255_u32).to_u8)
    buf.push!(((ctr >> 16_u32) & 255_u32).to_u8)
    buf.push!(((ctr >> 8_u32) & 255_u32).to_u8)
    buf.push!((ctr & 255_u32).to_u8)
    h = sha256(buf.as_bytes)
    i = 0
    while i < 32 && out.size.to_int < mask_len
      out.push!(h[i])
      i += 1
    end
    ctr += 1_u32
  end
  out
end

pub def rsa_mgf1_sha384(seed: Bytes, mask_len: Int64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(mask_len.to_size)
  ctr = 0_u32
  slen = seed.size.to_int
  while out.size.to_int < mask_len
    buf = Array[UInt8].with_capacity((slen + 4).to_size)
    i = 0
    while i < slen
      buf.push!(seed.byte_at(i))
      i += 1
    end
    buf.push!(((ctr >> 24_u32) & 255_u32).to_u8)
    buf.push!(((ctr >> 16_u32) & 255_u32).to_u8)
    buf.push!(((ctr >> 8_u32) & 255_u32).to_u8)
    buf.push!((ctr & 255_u32).to_u8)
    h = sha384(buf.as_bytes)
    i = 0
    while i < 48 && out.size.to_int < mask_len
      out.push!(h[i])
      i += 1
    end
    ctr += 1_u32
  end
  out
end

def rsa_modulus_byte_len(n_be: Bytes) -> Int64
  # Strip leading zero bytes
  i = 0
  len = n_be.size.to_int
  while i < len && n_be.byte_at(i) == 0_u8
    i += 1
  end
  len - i
end

def rsa_modulus_bit_len(n_be: Bytes) -> Int64
  i = 0
  len = n_be.size.to_int
  while i < len && n_be.byte_at(i) == 0_u8
    i += 1
  end
  return 0 if i >= len
  top = n_be.byte_at(i).to_i64
  bits = 0
  while top > 0
    top = top >> 1
    bits += 1
  end
  (len - i - 1) * 8 + bits
end

def rsa_verify_pkcs1_v15_digest(n_be: Bytes, e_be: Bytes, digest_prefix: Array[UInt8], digest: Bytes, sig: Bytes) -> Bool
  k = rsa_modulus_byte_len(n_be)
  return false if k < 64 || sig.size.to_int != k
  n = bigint_from_be_bytes(n_be)
  e = bigint_from_be_bytes(e_be)
  s = bigint_from_be_bytes(sig)
  return false if s.compare(n) >= 0 || e.zero?
  m = match s.mod_pow(e, n)
    when Ok(v)  then v
    when Err(_) then return false
  end
  em = bigint_to_be_bytes(m, k)

  t_len = digest_prefix.size.to_int + digest.size.to_int
  return false if k < t_len + 11

  # Build expected EM: 0x00 || 0x01 || 0xFF...0xFF || 0x00 || DigestInfo
  expected = Array[UInt8].with_capacity(k.to_size)
  expected.push!(0x00_u8)
  expected.push!(0x01_u8)
  ps_len = k - t_len - 3
  i = 0
  while i < ps_len
    expected.push!(0xFF_u8)
    i += 1
  end
  expected.push!(0x00_u8)
  i = 0
  while i < digest_prefix.size.to_int
    expected.push!(digest_prefix[i])
    i += 1
  end
  i = 0
  while i < digest.size.to_int
    expected.push!(digest.byte_at(i))
    i += 1
  end
  ct_eq?(em.as_bytes, expected.as_bytes)
end

pub def rsa_pkcs1_v15_verify_sha256(n_be: Bytes, e_be: Bytes, msg: Bytes, sig: Bytes) -> Bool
  prefix = [0x30_u8, 0x31_u8, 0x30_u8, 0x0d_u8, 0x06_u8, 0x09_u8, 0x60_u8, 0x86_u8, 0x48_u8, 0x01_u8, 0x65_u8, 0x03_u8, 0x04_u8, 0x02_u8, 0x01_u8, 0x05_u8, 0x00_u8, 0x04_u8, 0x20_u8]
  h = sha256(msg)
  ha = Array[UInt8].with_capacity(32_u64)
  i = 0
  while i < 32
    ha.push!(h[i])
    i += 1
  end
  rsa_verify_pkcs1_v15_digest(n_be, e_be, prefix, ha.as_bytes, sig)
end

pub def rsa_pkcs1_v15_verify_sha384(n_be: Bytes, e_be: Bytes, msg: Bytes, sig: Bytes) -> Bool
  prefix = [0x30_u8, 0x41_u8, 0x30_u8, 0x0d_u8, 0x06_u8, 0x09_u8, 0x60_u8, 0x86_u8, 0x48_u8, 0x01_u8, 0x65_u8, 0x03_u8, 0x04_u8, 0x02_u8, 0x02_u8, 0x05_u8, 0x00_u8, 0x04_u8, 0x30_u8]
  h = sha384(msg)
  ha = Array[UInt8].with_capacity(48_u64)
  i = 0
  while i < 48
    ha.push!(h[i])
    i += 1
  end
  rsa_verify_pkcs1_v15_digest(n_be, e_be, prefix, ha.as_bytes, sig)
end

pub def rsa_pkcs1_v15_sign_sha256(n_be: Bytes, d_be: Bytes, msg: Bytes) -> Result[Array[UInt8], CryptoError]
  k = rsa_modulus_byte_len(n_be)
  prefix = [0x30_u8, 0x31_u8, 0x30_u8, 0x0d_u8, 0x06_u8, 0x09_u8, 0x60_u8, 0x86_u8, 0x48_u8, 0x01_u8, 0x65_u8, 0x03_u8, 0x04_u8, 0x02_u8, 0x01_u8, 0x05_u8, 0x00_u8, 0x04_u8, 0x20_u8]
  t_len = prefix.size.to_int + 32
  return Err(CryptoError.invalid_input("RSA modulus too small for PKCS#1 v1.5 SHA-256")) if k < t_len + 11

  h = sha256(msg)
  em = Array[UInt8].with_capacity(k.to_size)
  em.push!(0x00_u8)
  em.push!(0x01_u8)
  ps_len = k - t_len - 3
  i = 0
  while i < ps_len
    em.push!(0xFF_u8)
    i += 1
  end
  em.push!(0x00_u8)
  i = 0
  while i < prefix.size.to_int
    em.push!(prefix[i])
    i += 1
  end
  i = 0
  while i < 32
    em.push!(h[i])
    i += 1
  end

  n = bigint_from_be_bytes(n_be)
  d = bigint_from_be_bytes(d_be)
  m = bigint_from_be_bytes(em.as_bytes)
  sig_int = match m.mod_pow(d, n)
    when Ok(v)  then v
    when Err(_) then return Err(CryptoError.of("RSA mod_pow failed"))
  end
  Ok(bigint_to_be_bytes(sig_int, k))
end

pub def rsa_pss_verify_sha256(n_be: Bytes, e_be: Bytes, msg: Bytes, sig: Bytes) -> Bool
  k = rsa_modulus_byte_len(n_be)
  mod_bits = rsa_modulus_bit_len(n_be)
  em_bits = mod_bits - 1
  em_len = (em_bits + 7) / 8
  h_len = 32
  s_len = 32
  return false if k < 64 || sig.size.to_int != k || em_len < h_len + s_len + 2

  n = bigint_from_be_bytes(n_be)
  e = bigint_from_be_bytes(e_be)
  s = bigint_from_be_bytes(sig)
  return false if s.compare(n) >= 0 || e.zero?
  m = match s.mod_pow(e, n)
    when Ok(v)  then v
    when Err(_) then return false
  end
  em = bigint_to_be_bytes(m, em_len)

  return false if em[em_len - 1] != 0xBC_u8
  db_len = em_len - h_len - 1
  masked_db = Array[UInt8].with_capacity(db_len.to_size)
  i = 0
  while i < db_len
    masked_db.push!(em[i])
    i += 1
  end
  h_arr = Array[UInt8].with_capacity(h_len.to_size)
  i = 0
  while i < h_len
    h_arr.push!(em[db_len + i])
    i += 1
  end

  top_zero_bits = 8 * em_len - em_bits
  if top_zero_bits > 0
    top_mask = (0xFF_u64 << (8 - top_zero_bits).to_u64) & 0xFF_u64
    return false if (masked_db[0].to_u64 & top_mask) != 0_u64
  end

  db_mask = rsa_mgf1_sha256(h_arr.as_bytes, db_len)
  db = Array[UInt8].with_capacity(db_len.to_size)
  i = 0
  while i < db_len
    db.push!(masked_db[i] ^ db_mask[i])
    i += 1
  end
  if top_zero_bits > 0
    keep_mask = (0xFF_u64 >> top_zero_bits.to_u64).to_u8
    db[0] = db[0] & keep_mask
  end

  ps_end = db_len - s_len - 1
  i = 0
  while i < ps_end
    return false if db[i] != 0x00_u8
    i += 1
  end
  return false if db[ps_end] != 0x01_u8

  m_hash = sha256(msg)
  m_prime = Array[UInt8].with_capacity((8 + h_len + s_len).to_size)
  i = 0
  while i < 8
    m_prime.push!(0x00_u8)
    i += 1
  end
  i = 0
  while i < h_len
    m_prime.push!(m_hash[i])
    i += 1
  end
  i = 0
  while i < s_len
    m_prime.push!(db[ps_end + 1 + i])
    i += 1
  end

  h_prime = sha256(m_prime.as_bytes)
  hp_arr = Array[UInt8].with_capacity(h_len.to_size)
  i = 0
  while i < h_len
    hp_arr.push!(h_prime[i])
    i += 1
  end
  ct_eq?(h_arr.as_bytes, hp_arr.as_bytes)
end

pub def rsa_pss_verify_sha384(n_be: Bytes, e_be: Bytes, msg: Bytes, sig: Bytes) -> Bool
  k = rsa_modulus_byte_len(n_be)
  mod_bits = rsa_modulus_bit_len(n_be)
  em_bits = mod_bits - 1
  em_len = (em_bits + 7) / 8
  h_len = 48
  s_len = 48
  return false if k < 128 || sig.size.to_int != k || em_len < h_len + s_len + 2

  n = bigint_from_be_bytes(n_be)
  e = bigint_from_be_bytes(e_be)
  s = bigint_from_be_bytes(sig)
  return false if s.compare(n) >= 0 || e.zero?
  m = match s.mod_pow(e, n)
    when Ok(v)  then v
    when Err(_) then return false
  end
  em = bigint_to_be_bytes(m, em_len)

  return false if em[em_len - 1] != 0xBC_u8
  db_len = em_len - h_len - 1
  masked_db = Array[UInt8].with_capacity(db_len.to_size)
  i = 0
  while i < db_len
    masked_db.push!(em[i])
    i += 1
  end
  h_arr = Array[UInt8].with_capacity(h_len.to_size)
  i = 0
  while i < h_len
    h_arr.push!(em[db_len + i])
    i += 1
  end

  top_zero_bits = 8 * em_len - em_bits
  if top_zero_bits > 0
    top_mask = (0xFF_u64 << (8 - top_zero_bits).to_u64) & 0xFF_u64
    return false if (masked_db[0].to_u64 & top_mask) != 0_u64
  end

  db_mask = rsa_mgf1_sha384(h_arr.as_bytes, db_len)
  db = Array[UInt8].with_capacity(db_len.to_size)
  i = 0
  while i < db_len
    db.push!(masked_db[i] ^ db_mask[i])
    i += 1
  end
  if top_zero_bits > 0
    keep_mask = (0xFF_u64 >> top_zero_bits.to_u64).to_u8
    db[0] = db[0] & keep_mask
  end

  ps_end = db_len - s_len - 1
  i = 0
  while i < ps_end
    return false if db[i] != 0x00_u8
    i += 1
  end
  return false if db[ps_end] != 0x01_u8

  m_hash = sha384(msg)
  m_prime = Array[UInt8].with_capacity((8 + h_len + s_len).to_size)
  i = 0
  while i < 8
    m_prime.push!(0x00_u8)
    i += 1
  end
  i = 0
  while i < h_len
    m_prime.push!(m_hash[i])
    i += 1
  end
  i = 0
  while i < s_len
    m_prime.push!(db[ps_end + 1 + i])
    i += 1
  end

  h_prime = sha384(m_prime.as_bytes)
  hp_arr = Array[UInt8].with_capacity(h_len.to_size)
  i = 0
  while i < h_len
    hp_arr.push!(h_prime[i])
    i += 1
  end
  ct_eq?(h_arr.as_bytes, hp_arr.as_bytes)
end

pub def rsa_pss_sign_sha256(n_be: Bytes, d_be: Bytes, msg: Bytes, salt: Bytes) -> Result[Array[UInt8], CryptoError]
  k = rsa_modulus_byte_len(n_be)
  mod_bits = rsa_modulus_bit_len(n_be)
  em_bits = mod_bits - 1
  em_len = (em_bits + 7) / 8
  h_len = 32
  s_len = salt.size.to_int
  return Err(CryptoError.invalid_input("RSA-PSS salt must be 32 bytes for SHA-256")) if s_len != 32
  return Err(CryptoError.invalid_input("RSA modulus too small for RSA-PSS SHA-256")) if em_len < h_len + s_len + 2

  m_hash = sha256(msg)
  m_prime = Array[UInt8].with_capacity((8 + h_len + s_len).to_size)
  i = 0
  while i < 8
    m_prime.push!(0x00_u8)
    i += 1
  end
  i = 0
  while i < h_len
    m_prime.push!(m_hash[i])
    i += 1
  end
  i = 0
  while i < s_len
    m_prime.push!(salt.byte_at(i))
    i += 1
  end
  h = sha256(m_prime.as_bytes)
  h_arr = Array[UInt8].with_capacity(h_len.to_size)
  i = 0
  while i < h_len
    h_arr.push!(h[i])
    i += 1
  end

  db_len = em_len - h_len - 1
  db = Array[UInt8].with_capacity(db_len.to_size)
  ps_len = db_len - s_len - 1
  i = 0
  while i < ps_len
    db.push!(0x00_u8)
    i += 1
  end
  db.push!(0x01_u8)
  i = 0
  while i < s_len
    db.push!(salt.byte_at(i))
    i += 1
  end

  db_mask = rsa_mgf1_sha256(h_arr.as_bytes, db_len)
  em = Array[UInt8].with_capacity(em_len.to_size)
  i = 0
  while i < db_len
    em.push!(db[i] ^ db_mask[i])
    i += 1
  end
  top_zero_bits = 8 * em_len - em_bits
  if top_zero_bits > 0
    keep_mask = (0xFF_u64 >> top_zero_bits.to_u64).to_u8
    em[0] = em[0] & keep_mask
  end
  i = 0
  while i < h_len
    em.push!(h_arr[i])
    i += 1
  end
  em.push!(0xBC_u8)

  n = bigint_from_be_bytes(n_be)
  d = bigint_from_be_bytes(d_be)
  m = bigint_from_be_bytes(em.as_bytes)
  sig_int = match m.mod_pow(d, n)
    when Ok(v)  then v
    when Err(_) then return Err(CryptoError.of("RSA-PSS mod_pow failed"))
  end
  Ok(bigint_to_be_bytes(sig_int, k))
end
