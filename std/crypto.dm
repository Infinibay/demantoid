# Demantoid Standard Library — Hashing, SHA-256 (FIPS 180-4), HMAC-SHA256 (RFC 2104) & Constant-Time Ops
# Zero heap allocations inside SHA-256 compression & HMAC block processing.

module StdCrypto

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

# Non-cryptographic fast hashes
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

# Constant-time equality over equal-length slices (never short-circuits on byte mismatch)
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

# === SHA-256 (FIPS 180-4) ===

def crypto_rotr32(x: UInt32, n: UInt32) -> UInt32
  (x >> n) | (x << (32_u32 - n))
end

def crypto_hex_nibble_lower(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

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

  # 8x unrolled SHA-256 round loop: rotates (a..hh) statically, eliminating 512 copies/block!
  i = 0
  while i < 64
    # Round i+0: (a,b,c,d,e,f,g,hh)
    t1 = hh + (((e >> 6_u32) | (e << 26_u32)) ^ ((e >> 11_u32) | (e << 21_u32)) ^ ((e >> 25_u32) | (e << 7_u32))) + (g ^ (e & (f ^ g))) + ctx.k[i] + ctx.w[i]
    d = d + t1
    hh = t1 + (((a >> 2_u32) | (a << 30_u32)) ^ ((a >> 13_u32) | (a << 19_u32)) ^ ((a >> 22_u32) | (a << 10_u32))) + ((a & b) | (c & (a | b)))

    # Round i+1: (hh,a,b,c,d,e,f,g)
    t1 = g + (((d >> 6_u32) | (d << 26_u32)) ^ ((d >> 11_u32) | (d << 21_u32)) ^ ((d >> 25_u32) | (d << 7_u32))) + (f ^ (d & (e ^ f))) + ctx.k[i + 1] + ctx.w[i + 1]
    c = c + t1
    g = t1 + (((hh >> 2_u32) | (hh << 30_u32)) ^ ((hh >> 13_u32) | (hh << 19_u32)) ^ ((hh >> 22_u32) | (hh << 10_u32))) + ((hh & a) | (b & (hh | a)))

    # Round i+2: (g,hh,a,b,c,d,e,f)
    t1 = f + (((c >> 6_u32) | (c << 26_u32)) ^ ((c >> 11_u32) | (c << 21_u32)) ^ ((c >> 25_u32) | (c << 7_u32))) + (e ^ (c & (d ^ e))) + ctx.k[i + 2] + ctx.w[i + 2]
    b = b + t1
    f = t1 + (((g >> 2_u32) | (g << 30_u32)) ^ ((g >> 13_u32) | (g << 19_u32)) ^ ((g >> 22_u32) | (g << 10_u32))) + ((g & hh) | (a & (g | hh)))

    # Round i+3: (f,g,hh,a,b,c,d,e)
    t1 = e + (((b >> 6_u32) | (b << 26_u32)) ^ ((b >> 11_u32) | (b << 21_u32)) ^ ((b >> 25_u32) | (b << 7_u32))) + (d ^ (b & (c ^ d))) + ctx.k[i + 3] + ctx.w[i + 3]
    a = a + t1
    e = t1 + (((f >> 2_u32) | (f << 30_u32)) ^ ((f >> 13_u32) | (f << 19_u32)) ^ ((f >> 22_u32) | (f << 10_u32))) + ((f & g) | (hh & (f | g)))

    # Round i+4: (e,f,g,hh,a,b,c,d)
    t1 = d + (((a >> 6_u32) | (a << 26_u32)) ^ ((a >> 11_u32) | (a << 21_u32)) ^ ((a >> 25_u32) | (a << 7_u32))) + (c ^ (a & (b ^ c))) + ctx.k[i + 4] + ctx.w[i + 4]
    hh = hh + t1
    d = t1 + (((e >> 2_u32) | (e << 30_u32)) ^ ((e >> 13_u32) | (e << 19_u32)) ^ ((e >> 22_u32) | (e << 10_u32))) + ((e & f) | (g & (e | f)))

    # Round i+5: (d,e,f,g,hh,a,b,c)
    t1 = c + (((hh >> 6_u32) | (hh << 26_u32)) ^ ((hh >> 11_u32) | (hh << 21_u32)) ^ ((hh >> 25_u32) | (hh << 7_u32))) + (b ^ (hh & (a ^ b))) + ctx.k[i + 5] + ctx.w[i + 5]
    g = g + t1
    c = t1 + (((d >> 2_u32) | (d << 30_u32)) ^ ((d >> 13_u32) | (d << 19_u32)) ^ ((d >> 22_u32) | (d << 10_u32))) + ((d & e) | (f & (d | e)))

    # Round i+6: (c,d,e,f,g,hh,a,b)
    t1 = b + (((g >> 6_u32) | (g << 26_u32)) ^ ((g >> 11_u32) | (g << 21_u32)) ^ ((g >> 25_u32) | (g << 7_u32))) + (a ^ (g & (hh ^ a))) + ctx.k[i + 6] + ctx.w[i + 6]
    f = f + t1
    b = t1 + (((c >> 2_u32) | (c << 30_u32)) ^ ((c >> 13_u32) | (c << 19_u32)) ^ ((c >> 22_u32) | (c << 10_u32))) + ((c & d) | (e & (c | d)))

    # Round i+7: (b,c,d,e,f,g,hh,a)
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

  # Finish partial buffered block if any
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

  # Fast path: compress full 64-byte blocks directly from `data` without staging into `ctx.blk`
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

  # Stage trailing bytes (< 64)
  bl = ctx.blk_len
  while i < len
    ctx.blk[bl] = data.byte_at(i)
    bl += 1
    i += 1
  end
  ctx.blk_len = bl
end

def crypto_sha256_finish!(mut ctx: CryptoSha256Ctx) -> CryptoSha256Digest
  bit_len: UInt64 = ctx.total_bytes * 8_u64

  # Append 0x80
  ctx.blk[ctx.blk_len] = 0x80_u8
  ctx.blk_len += 1

  # If not enough room for 8-byte length, pad to 64 and compress
  if ctx.blk_len > 56
    while ctx.blk_len < 64
      ctx.blk[ctx.blk_len] = 0_u8
      ctx.blk_len += 1
    end
    crypto_sha256_compress!(mut ctx)
    ctx.blk_len = 0
  end

  # Zero pad to byte 56
  while ctx.blk_len < 56
    ctx.blk[ctx.blk_len] = 0_u8
    ctx.blk_len += 1
  end

  # Append 64-bit big-endian bit length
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
  buf = StringBuf.with_capacity(64)
  i = 0
  while i < 32
    b = d.bytes[i].to_u32
    buf.push_byte!(crypto_hex_nibble_lower(b >> 4_u32))
    buf.push_byte!(crypto_hex_nibble_lower(b & 15_u32))
    i += 1
  end
  buf.freeze
end

pub def sha256_hex(data: Bytes) -> String
  ctx = crypto_sha256_init
  crypto_sha256_update_bytes!(mut ctx, data)
  digest = crypto_sha256_finish!(mut ctx)
  crypto_digest_to_hex(digest)
end

pub def hmac_sha256_hex(key: Bytes, msg: Bytes) -> String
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

  # Inner hash: SHA256(ipad || msg)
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

  # Outer hash: SHA256(opad || inner)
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
  outer = crypto_sha256_finish!(mut octx)

  crypto_digest_to_hex(outer)
end
