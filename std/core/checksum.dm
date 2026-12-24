# Demantoid Standard Library — Embedded Checksums, CRCs & Non-Crypto Hashes (Zero-Heap)
# 100% `no_alloc`: CRC-32 IEEE (4x-unrolled), CRC-32C, CRC-16/CCITT-FALSE, CRC-64/ECMA,
# Adler-32, Fletcher-16, XOR-8, xxHash64, SipHash-2-4, and streaming `Crc32`.

module StdCoreChecksum
no_alloc

# ============================================================
# Verified Modular Accumulator & Packing Theorems (Formally Verified)
# ============================================================

pub verified total def adler_step(acc: UInt64, byte: UInt64) -> res: UInt64
  requires acc < 65521 && byte <= 255
  ensures  res < 65521
  ensures  (acc + byte < 65521 ==> res == acc + byte)
  ensures  (acc + byte >= 65521 ==> res == acc + byte - 65521)

  (acc + byte) % 65521
end

pub verified total def fletcher_step(acc: UInt64, byte: UInt64) -> res: UInt64
  requires acc < 255 && byte <= 255
  ensures  res < 255
  ensures  (acc + byte < 255 ==> res == acc + byte)
  ensures  (acc + byte >= 255 ==> res == acc + byte - 255)

  (acc + byte) % 255
end

pub verified total def adler_pack(s1: UInt64, s2: UInt64) -> res: UInt64
  requires s1 < 65521 && s2 < 65521
  ensures  res <= 4294967295 && (res / 65536) == s2 && (res % 65536) == s1

  s2 * 65536 + s1
end

pub verified total def fletcher_pack(s1: UInt64, s2: UInt64) -> res: UInt64
  requires s1 < 255 && s2 < 255
  ensures  res <= 65535 && (res / 256) == s2 && (res % 256) == s1

  s2 * 256 + s1
end

# ============================================================
# Standard IEEE 802.3 CRC-32 (polynomial 0xEDB88320, reflected)
# Check vector: crc32_ieee("123456789".bytes) == 0xCBF43926_u32
# ============================================================

pub def crc32_ieee(data: Bytes) -> UInt32
  crc: UInt32 = 0xFFFFFFFF_u32
  n = data.size
  return 0_u32 if n == 0_u64

  # Constant 16-entry nibble table (0 heap, 0 bit-loop setup)
  nib: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
  nib[0]  = 0x00000000_u32
  nib[1]  = 0x1DB71064_u32
  nib[2]  = 0x3B6E20C8_u32
  nib[3]  = 0x26D930AC_u32
  nib[4]  = 0x76DC4190_u32
  nib[5]  = 0x6B6B51F4_u32
  nib[6]  = 0x4DB26158_u32
  nib[7]  = 0x5005713C_u32
  nib[8]  = 0xEDB88320_u32
  nib[9]  = 0xF00F9344_u32
  nib[10] = 0xD6D6A3E8_u32
  nib[11] = 0xCB61B38C_u32
  nib[12] = 0x9B64C2B0_u32
  nib[13] = 0x86D3D2D4_u32
  nib[14] = 0xA00AE278_u32
  nib[15] = 0xBDBDF21C_u32

  if n < 256_u64
    i: Size = 0_u64
    while i < n
      b = data.byte_at(i).to_u32
      crc = (crc >> 4_u32) ^ nib[((crc ^ b) & 15_u32).to_size]
      crc = (crc >> 4_u32) ^ nib[((crc ^ (b >> 4_u32)) & 15_u32).to_size]
      i += 1_u64
    end
    return crc ^ 0xFFFFFFFF_u32
  end

  # Build 256-entry byte table on stack from the 16-entry nibble table (no bit loop)
  tbl: FixedArray[UInt32, 256] = FixedArray.filled(0_u32)
  hi: Size = 0_u64
  while hi < 16_u64
    base_hi = nib[hi]
    row = hi << 4_u64
    lo: Size = 0_u64
    while lo < 16_u64
      v = nib[lo]
      tbl[row | lo] = (v >> 4_u32) ^ nib[(v & 15_u32).to_size] ^ base_hi
      lo += 1_u64
    end
    hi += 1_u64
  end

  i: Size = 0_u64
  while i + 4_u64 <= n
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 1_u64).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 2_u64).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 3_u64).to_u32) & 255_u32).to_size]
    i += 4_u64
  end
  while i < n
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i).to_u32) & 255_u32).to_size]
    i += 1_u64
  end
  crc ^ 0xFFFFFFFF_u32
end

# ============================================================
# Streaming IEEE CRC-32 (`Crc32`, 100% Zero-Heap)
# ============================================================

pub struct Crc32
  crc: UInt32
  nib: FixedArray[UInt32, 16]
end

impl Crc32
  pub def new -> Crc32
    h = Crc32.new(crc: 0xFFFFFFFF_u32)
    h.nib[0]  = 0x00000000_u32
    h.nib[1]  = 0x1DB71064_u32
    h.nib[2]  = 0x3B6E20C8_u32
    h.nib[3]  = 0x26D930AC_u32
    h.nib[4]  = 0x76DC4190_u32
    h.nib[5]  = 0x6B6B51F4_u32
    h.nib[6]  = 0x4DB26158_u32
    h.nib[7]  = 0x5005713C_u32
    h.nib[8]  = 0xEDB88320_u32
    h.nib[9]  = 0xF00F9344_u32
    h.nib[10] = 0xD6D6A3E8_u32
    h.nib[11] = 0xCB61B38C_u32
    h.nib[12] = 0x9B64C2B0_u32
    h.nib[13] = 0x86D3D2D4_u32
    h.nib[14] = 0xA00AE278_u32
    h.nib[15] = 0xBDBDF21C_u32
    h
  end

  pub def update!(data: Bytes)
    c = @crc
    n = data.size
    i: Size = 0_u64
    while i < n
      b = data.byte_at(i).to_u32
      c = (c >> 4_u32) ^ @nib[((c ^ b) & 15_u32).to_size]
      c = (c >> 4_u32) ^ @nib[((c ^ (b >> 4_u32)) & 15_u32).to_size]
      i += 1_u64
    end
    @crc = c
  end

  pub def finish -> UInt32
    @crc ^ 0xFFFFFFFF_u32
  end

  pub def reset!
    @crc = 0xFFFFFFFF_u32
  end
end

# ============================================================
# CRC-16/CCITT-FALSE, Adler-32, Fletcher-16, XOR-8
# ============================================================

# Check vector: crc16_ccitt("123456789".bytes) == 0x29B1_u16
pub def crc16_ccitt(data: Bytes) -> UInt16
  nib: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
  nib[0]  = 0x0000_u32
  nib[1]  = 0x1021_u32
  nib[2]  = 0x2042_u32
  nib[3]  = 0x3063_u32
  nib[4]  = 0x4084_u32
  nib[5]  = 0x50A5_u32
  nib[6]  = 0x60C6_u32
  nib[7]  = 0x70E7_u32
  nib[8]  = 0x8108_u32
  nib[9]  = 0x9129_u32
  nib[10] = 0xA14A_u32
  nib[11] = 0xB16B_u32
  nib[12] = 0xC18C_u32
  nib[13] = 0xD1AD_u32
  nib[14] = 0xE1CE_u32
  nib[15] = 0xF1EF_u32

  crc: UInt32 = 0xFFFF_u32
  n = data.size
  i: Size = 0_u64
  while i < n
    b = data.byte_at(i).to_u32
    idx1 = ((crc >> 12_u32) ^ (b >> 4_u32)) & 15_u32
    crc = ((crc << 4_u32) & 0xFFFF_u32) ^ nib[idx1.to_size]
    idx2 = ((crc >> 12_u32) ^ (b & 15_u32)) & 15_u32
    crc = ((crc << 4_u32) & 0xFFFF_u32) ^ nib[idx2.to_size]
    i += 1_u64
  end
  crc.to_u16
end

# RFC 1950 Adler-32 (deferred modulo per 5552-byte block, 4x unrolled + verified pack)
# Check vector: adler32("Wikipedia".bytes) == 0x11E60398_u32
#[multiversion("x86_64:avx2", "aarch64:neon")]
pub def adler32(data: Bytes) -> UInt32
  s1: UInt64 = 1_u64
  s2: UInt64 = 0_u64
  n = data.size
  i: Size = 0_u64
  while i < n
    rem = n - i
    chunk = if rem > 5552_u64 then 5552_u64 else rem end
    end_i = i + chunk
    while i + 4_u64 <= end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      s1 += data.byte_at(i + 1_u64).to_u64
      s2 += s1
      s1 += data.byte_at(i + 2_u64).to_u64
      s2 += s1
      s1 += data.byte_at(i + 3_u64).to_u64
      s2 += s1
      i += 4_u64
    end
    while i < end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      i += 1_u64
    end
    s1 = s1 % 65521_u64
    s2 = s2 % 65521_u64
  end
  adler_pack(s1, s2).to_u32
end

# Fletcher-16 checksum (deferred modulo per 4096-byte block, 4x unrolled + verified pack)
# Check vector: fletcher16("abcde".bytes) == 0xC8F0_u16
#[multiversion("x86_64:avx2", "aarch64:neon")]
pub def fletcher16(data: Bytes) -> UInt16
  s1: UInt64 = 0_u64
  s2: UInt64 = 0_u64
  n = data.size
  i: Size = 0_u64
  while i < n
    rem = n - i
    chunk = if rem > 4096_u64 then 4096_u64 else rem end
    end_i = i + chunk
    while i + 4_u64 <= end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      s1 += data.byte_at(i + 1_u64).to_u64
      s2 += s1
      s1 += data.byte_at(i + 2_u64).to_u64
      s2 += s1
      s1 += data.byte_at(i + 3_u64).to_u64
      s2 += s1
      i += 4_u64
    end
    while i < end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      i += 1_u64
    end
    s1 = s1 % 255_u64
    s2 = s2 % 255_u64
  end
  fletcher_pack(s1, s2).to_u16
end

# Simple 8-bit XOR checksum (SIMD 16-byte / 32-byte accelerated via multiversion)
#[multiversion("x86_64:avx2", "aarch64:neon")]
pub def xor8(data: Bytes) -> UInt8
  n = data.size
  i: Size = 0_u64
  p = data.as_ptr
  vacc = u8x16.splat(0_u8)
  while i + 16_u64 <= n
    vacc = vacc ^ u8x16.load(p, i.to_i64)
    i += 16_u64
  end
  lanes = vacc.to_array
  acc: UInt8 = lanes[0] ^ lanes[1] ^ lanes[2] ^ lanes[3] ^ lanes[4] ^ lanes[5] ^ lanes[6] ^ lanes[7] ^ lanes[8] ^ lanes[9] ^ lanes[10] ^ lanes[11] ^ lanes[12] ^ lanes[13] ^ lanes[14] ^ lanes[15]
  while i < n
    acc = acc ^ data.byte_at(i)
    i += 1_u64
  end
  acc
end

# ============================================================
# CRC-32C (Castagnoli), CRC-64/ECMA, xxHash64, SipHash-2-4
# ============================================================

total def rotl64_inner(x: UInt64, r: UInt64) -> UInt64 = x.rotl(r)

def read_le_u32_inner(data: Bytes, off: Size) -> UInt64
  b0 = data.byte_at(off).to_u64
  b1 = data.byte_at(off + 1_u64).to_u64
  b2 = data.byte_at(off + 2_u64).to_u64
  b3 = data.byte_at(off + 3_u64).to_u64
  b0 | (b1 << 8_u64) | (b2 << 16_u64) | (b3 << 24_u64)
end

def read_le_u64_inner(data: Bytes, off: Size) -> UInt64
  lo = read_le_u32_inner(data, off)
  hi = read_le_u32_inner(data, off + 4_u64)
  lo | (hi << 32_u64)
end

# Check vector: crc32c("123456789".bytes) == 0xE3069283_u32
# Automatically uses hardware SSE4.2 (`CRC32Q`/`CRC32B`) on x86_64 and ARMv8-CRC (`CRC32CX`/`CRC32CB`)
# on ARM64 via `dispatch cpu`, with zero-heap portable nibble/table fallback.
pub def crc32c(data: Bytes) -> UInt32
  n = data.size
  return 0_u32 if n == 0_u64
  p = data.as_ptr
  dispatch cpu
    when x86_64("sse4.2")
      crc: UInt32 = 0xFFFFFFFF_u32
      i: Size = 0_u64
      while i + 16_u64 <= n
        v = u64x2.load(p, i.to_i64).to_array
        crc = CryptoHw.crc32c_u64(crc, v[0])
        crc = CryptoHw.crc32c_u64(crc, v[1])
        i += 16_u64
      end
      while i + 8_u64 <= n
        crc = CryptoHw.crc32c_u64(crc, read_le_u64_inner(data, i))
        i += 8_u64
      end
      while i < n
        crc = CryptoHw.crc32c_u8(crc, data.byte_at(i))
        i += 1_u64
      end
      crc ^ 0xFFFFFFFF_u32
    when aarch64("crc")
      crc: UInt32 = 0xFFFFFFFF_u32
      i: Size = 0_u64
      while i + 16_u64 <= n
        v = u64x2.load(p, i.to_i64).to_array
        crc = CryptoHw.crc32c_u64(crc, v[0])
        crc = CryptoHw.crc32c_u64(crc, v[1])
        i += 16_u64
      end
      while i + 8_u64 <= n
        crc = CryptoHw.crc32c_u64(crc, read_le_u64_inner(data, i))
        i += 8_u64
      end
      while i < n
        crc = CryptoHw.crc32c_u8(crc, data.byte_at(i))
        i += 1_u64
      end
      crc ^ 0xFFFFFFFF_u32
    else
      crc32c_sw(data)
  end
end

def crc32c_sw(data: Bytes) -> UInt32
  crc: UInt32 = 0xFFFFFFFF_u32
  n = data.size
  return 0_u32 if n == 0_u64

  nib: FixedArray[UInt32, 16] = FixedArray.filled(0_u32)
  nib[0]  = 0x00000000_u32
  nib[1]  = 0x105EC76F_u32
  nib[2]  = 0x20BD8EDE_u32
  nib[3]  = 0x30E349B1_u32
  nib[4]  = 0x417B1DBC_u32
  nib[5]  = 0x5125DAD3_u32
  nib[6]  = 0x61C69362_u32
  nib[7]  = 0x7198540D_u32
  nib[8]  = 0x82F63B78_u32
  nib[9]  = 0x92A8FC17_u32
  nib[10] = 0xA24BB5A6_u32
  nib[11] = 0xB21572C9_u32
  nib[12] = 0xC38D26C4_u32
  nib[13] = 0xD3D3E1AB_u32
  nib[14] = 0xE330A81A_u32
  nib[15] = 0xF36E6F75_u32

  if n < 256_u64
    i: Size = 0_u64
    while i < n
      b = data.byte_at(i).to_u32
      crc = (crc >> 4_u32) ^ nib[((crc ^ b) & 15_u32).to_size]
      crc = (crc >> 4_u32) ^ nib[((crc ^ (b >> 4_u32)) & 15_u32).to_size]
      i += 1_u64
    end
    return crc ^ 0xFFFFFFFF_u32
  end

  tbl: FixedArray[UInt32, 256] = FixedArray.filled(0_u32)
  hi: Size = 0_u64
  while hi < 16_u64
    base_hi = nib[hi]
    row = hi << 4_u64
    lo: Size = 0_u64
    while lo < 16_u64
      v = nib[lo]
      tbl[row | lo] = (v >> 4_u32) ^ nib[(v & 15_u32).to_size] ^ base_hi
      lo += 1_u64
    end
    hi += 1_u64
  end

  i: Size = 0_u64
  while i + 4_u64 <= n
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 1_u64).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 2_u64).to_u32) & 255_u32).to_size]
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i + 3_u64).to_u32) & 255_u32).to_size]
    i += 4_u64
  end
  while i < n
    crc = (crc >> 8_u32) ^ tbl[((crc ^ data.byte_at(i).to_u32) & 255_u32).to_size]
    i += 1_u64
  end
  crc ^ 0xFFFFFFFF_u32
end

# Check vector: crc64_ecma("123456789".bytes) == 0x6C40DF5F0B497347_u64
# Nibble-table accelerated (2x4-bit steps/byte instead of 8-bit inner loop; zero heap).
pub def crc64_ecma(data: Bytes) -> UInt64
  poly: UInt64 = 0x42F0E1EBA9EA3693_u64
  nib: FixedArray[UInt64, 16] = FixedArray.filled(0_u64)
  k: Size = 0_u64
  while k < 16_u64
    c: UInt64 = k << 60_u64
    b = 0
    while b < 4
      if (c & 0x8000000000000000_u64) != 0_u64
        c = (c << 1_u64) ^ poly
      else
        c = c << 1_u64
      end
      b += 1
    end
    nib[k] = c
    k += 1_u64
  end
  crc: UInt64 = 0_u64
  n = data.size
  i: Size = 0_u64
  while i < n
    byte = data.byte_at(i).to_u64
    idx1 = ((crc >> 60_u64) ^ (byte >> 4_u64)) & 15_u64
    crc = (crc << 4_u64) ^ nib[idx1.to_size]
    idx2 = ((crc >> 60_u64) ^ (byte & 15_u64)) & 15_u64
    crc = (crc << 4_u64) ^ nib[idx2.to_size]
    i += 1_u64
  end
  crc
end

def xxh64_round(acc: UInt64, input: UInt64) -> UInt64
  p1: UInt64 = 0x9E3779B185EBCA87_u64
  p2: UInt64 = 0xC2B2AE3D27D4EB4F_u64
  rotl64_inner(acc + input * p2, 31_u64) * p1
end

def xxh64_merge_round(acc: UInt64, val: UInt64) -> UInt64
  p1: UInt64 = 0x9E3779B185EBCA87_u64
  p4: UInt64 = 0x85EBCA77C2B2AE63_u64
  v = xxh64_round(0_u64, val)
  ((acc ^ v) * p1) + p4
end

pub def xxhash64(data: Bytes, seed: UInt64) -> UInt64
  p1: UInt64 = 0x9E3779B185EBCA87_u64
  p2: UInt64 = 0xC2B2AE3D27D4EB4F_u64
  p3: UInt64 = 0x165667B19E3779F9_u64
  p4: UInt64 = 0x85EBCA77C2B2AE63_u64
  p5: UInt64 = 0x27D4EB2F165667C5_u64

  n = data.size
  i: Size = 0_u64
  h: UInt64 = 0_u64

  if n >= 32_u64
    v1 = seed + p1 + p2
    v2 = seed + p2
    v3 = seed
    v4 = seed - p1
    while i + 32_u64 <= n
      v1 = xxh64_round(v1, read_le_u64_inner(data, i))
      v2 = xxh64_round(v2, read_le_u64_inner(data, i + 8_u64))
      v3 = xxh64_round(v3, read_le_u64_inner(data, i + 16_u64))
      v4 = xxh64_round(v4, read_le_u64_inner(data, i + 24_u64))
      i += 32_u64
    end
    h = rotl64_inner(v1, 1_u64) + rotl64_inner(v2, 7_u64) + rotl64_inner(v3, 12_u64) + rotl64_inner(v4, 18_u64)
    h = xxh64_merge_round(h, v1)
    h = xxh64_merge_round(h, v2)
    h = xxh64_merge_round(h, v3)
    h = xxh64_merge_round(h, v4)
  else
    h = seed + p5
  end

  h = h + n

  while i + 8_u64 <= n
    k1 = xxh64_round(0_u64, read_le_u64_inner(data, i))
    h = rotl64_inner(h ^ k1, 27_u64) * p1 + p4
    i += 8_u64
  end

  while i + 4_u64 <= n
    k1 = read_le_u32_inner(data, i) * p1
    h = rotl64_inner(h ^ k1, 23_u64) * p2 + p3
    i += 4_u64
  end

  while i < n
    k1 = data.byte_at(i).to_u64 * p5
    h = rotl64_inner(h ^ k1, 11_u64) * p1
    i += 1_u64
  end

  h = h ^ (h >> 33_u64)
  h = h * p2
  h = h ^ (h >> 29_u64)
  h = h * p3
  h = h ^ (h >> 32_u64)
  h
end

struct SipState
  v0: UInt64
  v1: UInt64
  v2: UInt64
  v3: UInt64
end

def sipround!(mut st: SipState)
  st.v0 = st.v0 + st.v1
  st.v1 = rotl64_inner(st.v1, 13_u64) ^ st.v0
  st.v0 = rotl64_inner(st.v0, 32_u64)
  st.v2 = st.v2 + st.v3
  st.v3 = rotl64_inner(st.v3, 16_u64) ^ st.v2
  st.v0 = st.v0 + st.v3
  st.v3 = rotl64_inner(st.v3, 21_u64) ^ st.v0
  st.v2 = st.v2 + st.v1
  st.v1 = rotl64_inner(st.v1, 17_u64) ^ st.v2
  st.v2 = rotl64_inner(st.v2, 32_u64)
end

pub def siphash24(data: Bytes, k0: UInt64, k1: UInt64) -> UInt64
  st = SipState.new(
    v0: k0 ^ 0x736F6D6570736575_u64,
    v1: k1 ^ 0x646F72616E646F6D_u64,
    v2: k0 ^ 0x6C7967656E657261_u64,
    v3: k1 ^ 0x7465646279746573_u64
  )

  n = data.size
  i: Size = 0_u64
  while i + 8_u64 <= n
    m = read_le_u64_inner(data, i)
    st.v3 = st.v3 ^ m
    sipround!(mut st)
    sipround!(mut st)
    st.v0 = st.v0 ^ m
    i += 8_u64
  end

  b: UInt64 = (n & 255_u64) << 56_u64
  rem = n - i
  j: Size = 0_u64
  while j < rem
    b = b | (data.byte_at(i + j).to_u64 << (j * 8_u64))
    j += 1_u64
  end

  st.v3 = st.v3 ^ b
  sipround!(mut st)
  sipround!(mut st)
  st.v0 = st.v0 ^ b

  st.v2 = st.v2 ^ 0xFF_u64
  sipround!(mut st)
  sipround!(mut st)
  sipround!(mut st)
  sipround!(mut st)

  st.v0 ^ st.v1 ^ st.v2 ^ st.v3
end
