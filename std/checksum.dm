# Demantoid Standard Library — Embedded Checksums & CRCs (Zero-Heap)
# 100% `no_alloc`: CRC-32 IEEE, CRC-16/CCITT-FALSE, Adler-32, Fletcher-16, XOR.

module StdChecksum
  no_alloc

# Verified modular accumulator step invariants (Lean 4)
pub verified total def checksum_adler_step(acc: UInt64, byte: UInt64) -> res: UInt64
  requires acc < 65521 && byte <= 255
  ensures  res < 65521

  (acc + byte) % 65521
end

pub verified total def checksum_fletcher_step(acc: UInt64, byte: UInt64) -> res: UInt64
  requires acc < 255 && byte <= 255
  ensures  res < 255

  (acc + byte) % 255
end

# Standard IEEE 802.3 CRC-32 (polynomial 0xEDB88320, reflected)
# Check vector: crc32_ieee("123456789".bytes) == 0xCBF43926_u32
# 100% no_alloc: uses stack 16-entry nibble table for small inputs and
# stack 256-entry byte table with 4x unrolling for inputs >= 256 bytes.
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

  # Build 256-entry byte table on stack from the 16-entry nibble table (no bit loop!)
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

# Standard CRC-16/CCITT-FALSE (polynomial 0x1021, init 0xFFFF, no final XOR)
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

# RFC 1950 Adler-32 checksum (deferred modulo per 5552-byte block)
# Check vector: adler32("Wikipedia".bytes) == 0x11E60398_u32
pub def adler32(data: Bytes) -> UInt32
  s1: UInt64 = 1_u64
  s2: UInt64 = 0_u64
  n = data.size
  i: Size = 0_u64
  while i < n
    rem = n - i
    chunk = if rem > 5552_u64 then 5552_u64 else rem end
    end_i = i + chunk
    while i < end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      i += 1_u64
    end
    s1 = s1 % 65521_u64
    s2 = s2 % 65521_u64
  end
  ((s2 << 16_u64) | s1).to_u32
end

# Fletcher-16 checksum (deferred modulo per 4096-byte block)
# Check vector: fletcher16("abcde".bytes) == 0xC8F0_u16
pub def fletcher16(data: Bytes) -> UInt16
  s1: UInt64 = 0_u64
  s2: UInt64 = 0_u64
  n = data.size
  i: Size = 0_u64
  while i < n
    rem = n - i
    chunk = if rem > 4096_u64 then 4096_u64 else rem end
    end_i = i + chunk
    while i < end_i
      s1 += data.byte_at(i).to_u64
      s2 += s1
      i += 1_u64
    end
    s1 = s1 % 255_u64
    s2 = s2 % 255_u64
  end
  ((s2 << 8_u64) | s1).to_u16
end

# Simple 8-bit XOR checksum (longitudinal redundancy check)
pub def xor_checksum(data: Bytes) -> UInt8
  acc: UInt8 = 0_u8
  n = data.size
  i: Size = 0_u64
  while i < n
    acc = acc ^ data.byte_at(i)
    i += 1_u64
  end
  acc
end
