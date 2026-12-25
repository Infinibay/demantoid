# Program 11: Low-Level `no_alloc` Stdlib Suite
# Tests std.core.bits, std.core.endian, std.core.checksum, std.core.mem in 0 heap allocations!
# Cross-compilable to x86_64, arm64, arm32, x86, riscv64, and wasm32.

module StdLowLevelNoAlloc
  no_alloc

import std.core.bits
import std.core.endian
import std.core.checksum
import std.core.mem

def test_bits
  assert bits.popcount(0_u64) == 0_u64
  assert bits.popcount(0xF0F0_u64) == 8_u64
  assert bits.popcount(0xFFFFFFFFFFFFFFFF_u64) == 64_u64
  assert bits.clz(0_u64) == 64_u64
  assert bits.ctz(0_u64) == 64_u64
  assert bits.clz(0x8000000000000000_u64) == 0_u64
  assert bits.ctz(8_u64) == 3_u64

  assert bits.rotl32(0x12345678_u32, 8_u32) == 0x34567812_u32
  assert bits.rotr32(0x12345678_u32, 8_u32) == 0x78123456_u32
  assert bits.rotl64(0x0102030405060708_u64, 8_u64) == 0x0203040506070801_u64
  assert bits.rotr64(0x0102030405060708_u64, 8_u64) == 0x0801020304050607_u64

  v = bits.set(0_u64, 5_u64)
  assert bits.get?(v, 5_u64)
  assert !bits.get?(v, 4_u64)
  v = bits.toggle(v, 5_u64)
  assert !bits.get?(v, 5_u64)
  v = bits.set(v, 63_u64)
  assert bits.get?(v, 63_u64)
  v = bits.clear(v, 63_u64)
  assert v == 0_u64

  assert !bits.is_pow2?(0_u64)
  assert bits.is_pow2?(1_u64)
  assert bits.is_pow2?(64_u64)
  assert !bits.is_pow2?(65_u64)
  assert bits.next_pow2(0_u64) == 1_u64
  assert bits.next_pow2(1_u64) == 1_u64
  assert bits.next_pow2(2_u64) == 2_u64
  assert bits.next_pow2(3_u64) == 4_u64
  assert bits.next_pow2(1000_u64) == 1024_u64

  # Verified arithmetic kernels
  assert bits.align_down(100_u64, 16_u64) == 96_u64
  assert bits.align_up(100_u64, 16_u64) == 112_u64
  assert bits.align_up(96_u64, 16_u64) == 96_u64
  assert bits.align64_down(130_u64) == 128_u64
  assert bits.align64_up(130_u64) == 192_u64
  assert bits.div_ceil(0_u64, 8_u64) == 0_u64
  assert bits.div_ceil(17_u64, 8_u64) == 3_u64
  assert bits.div_ceil(16_u64, 8_u64) == 2_u64
  assert bits.saturating_add(0xFFFFFFFFFFFFFFFE_u64, 10_u64) == 0xFFFFFFFFFFFFFFFF_u64
  assert bits.saturating_sub(5_u64, 12_u64) == 0_u64
  assert bits.saturating_sub(12_u64, 5_u64) == 7_u64
  assert bits.clamp(50_u64, 10_u64, 40_u64) == 40_u64

  # Stack BitSet64
  bs1 = BitSet64.new
  assert bs1.empty?
  bs1.set!(1_u64)
  bs1.set!(7_u64)
  bs1.set!(63_u64)
  assert bs1.count == 3_u64
  assert bs1.has?(7_u64)
  bs1.toggle!(7_u64)
  assert !bs1.has?(7_u64)

  bs2 = BitSet64.new
  bs2.set!(1_u64)
  bs2.set!(20_u64)
  u = bs1.union(bs2)
  inter = bs1.intersect(bs2)
  assert u.count == 3_u64
  assert inter.count == 1_u64
  assert inter.has?(1_u64)
  bs1.clear_all!
  assert bs1.empty?

  # Stack BitSet256
  big = BitSet256.new
  assert big.empty?
  big.set!(0_u64)
  big.set!(65_u64)
  big.set!(130_u64)
  big.set!(255_u64)
  assert big.count == 4_u64
  assert big.has?(130_u64)
  big.clear!(130_u64)
  assert !big.has?(130_u64)
  assert big.count == 3_u64
end

def test_endian
  assert endian.pack_be_u16(0x12_u64, 0x34_u64) == 0x1234_u64
  assert endian.pack_le_u16(0x34_u64, 0x12_u64) == 0x1234_u64
  assert endian.unpack_u16_hi(0x1234_u64) == 0x12_u64
  assert endian.unpack_u16_lo(0x1234_u64) == 0x34_u64
  assert endian.pack_be_u32(0x12_u64, 0x34_u64, 0x56_u64, 0x78_u64) == 0x12345678_u64
  assert endian.pack_le_u32(0x78_u64, 0x56_u64, 0x34_u64, 0x12_u64) == 0x12345678_u64

  assert endian.bswap16(0x1234_u16) == 0x3412_u16
  assert endian.bswap32(0x12345678_u32) == 0x78563412_u32
  assert endian.bswap64(0x0102030405060708_u64) == 0x0807060504030201_u64

  # Zero-copy binary packet parsed via ByteReader view struct
  # Header: magic BE 0x444D ("DM"), flags 0x07, len LE u16 0x0004, seq BE u32 0x0000002A, payload "TEST"
  pkt = "DM\x07\x04\x00\x00\x00\x00\x2ATEST".bytes
  assert endian.read_be_u16(pkt, 0_u64) == 0x444D_u16
  assert endian.read_le_u16(pkt, 3_u64) == 4_u16
  assert endian.read_be_u32(pkt, 5_u64) == 42_u32

  rd = ByteReader.from_bytes(pkt)
  assert rd.remaining == 13_u64
  assert !rd.eof?
  magic = rd.read_be_u16!
  flags = rd.read_u8!
  plen = rd.read_le_u16!
  seq = rd.read_be_u32!
  payload = rd.read_bytes!(plen.to_size)
  assert magic == 0x444D_u16
  assert flags == 7_u8
  assert plen == 4_u16
  assert seq == 42_u32
  assert payload.size == 4_u64
  assert payload.byte_at(0_u64) == 84_u8
  assert payload.byte_at(3_u64) == 84_u8
  # Zero-copy 64-bit endian reads + skip!
  raw8 = "\x01\x02\x03\x04\x05\x06\x07\x08".bytes
  assert endian.read_be_u64(raw8, 0_u64) == 0x0102030405060708_u64
  assert endian.read_le_u64(raw8, 0_u64) == 0x0807060504030201_u64
  rd8 = ByteReader.from_bytes(raw8)
  assert rd8.read_be_u64! == 0x0102030405060708_u64
  assert rd8.eof?
  rd8b = ByteReader.from_bytes(raw8)
  assert rd8b.skip!(4_u64)
  assert rd8b.read_le_u32! == 0x08070605_u32
  assert rd8b.eof?
end

def test_checksum
  # Verified step invariants
  assert checksum.adler_step(1_u64, 65_u64) == 66_u64
  assert checksum.fletcher_step(250_u64, 10_u64) == 5_u64

  # Standard RFC/IEEE test vectors
  digits = "123456789".bytes
  assert checksum.crc32_ieee(digits) == 0xCBF43926_u32
  assert checksum.crc16_ccitt(digits) == 0x29B1_u16
  assert checksum.adler32("Wikipedia".bytes) == 0x11E60398_u32
  assert checksum.adler32(digits) == 0x091E01DE_u32
  assert checksum.fletcher16("abcde".bytes) == 0xC8F0_u16
  assert checksum.xor8("\x55\x2A\x7F".bytes) == 0_u8
  assert checksum.xor8("AB".bytes) == (65_u8 ^ 66_u8)
end

def test_mem_ringbuf
  assert mem.align_down(100_u64, 16_u64) == 96_u64
  assert mem.align_up(100_u64, 16_u64) == 112_u64
  assert mem.pad_bytes(100_u64, 16_u64) == 12_u64
  assert mem.ring_next_idx(63_u64, 64_u64) == 0_u64
  assert mem.ring_next_idx(10_u64, 64_u64) == 11_u64
  assert mem.ring_tail_idx(60_u64, 10_u64, 64_u64) == 6_u64
  assert mem.ring_free_space(10_u64, 64_u64) == 54_u64

  # Wraparound stress on RingBuf64
  rb64 = RingBuf64.new
  assert rb64.empty?
  assert rb64.remaining == 64_u64
  i = 0
  while i < 64
    assert rb64.push!(i.to_u8)
    i += 1
  end
  assert rb64.full?
  assert !rb64.push!(99_u8)
  assert rb64.peek_or_zero == 0_u8

  # Pop 32, push 32 (exercises wraparound!)
  i = 0
  while i < 32
    assert rb64.pop_or_zero! == i.to_u8
    i += 1
  end
  assert rb64.size == 32_u64
  i = 0
  while i < 32
    assert rb64.push!((100 + i).to_u8)
    i += 1
  end
  assert rb64.full?
  assert rb64.pop_or_zero! == 32_u8
  rb64.clear!
  assert rb64.empty?

  # RingBuf256
  rb256 = RingBuf256.new
  assert rb256.push!(65_u8)
  assert rb256.push!(66_u8)
  assert rb256.peek_or_zero == 65_u8
  assert rb256.pop_or_zero! == 65_u8
  assert rb256.pop_or_zero! == 66_u8
  assert rb256.empty?

  # RingBufI64
  rbi = RingBufI64.new
  assert rbi.push!(-1000)
  assert rbi.push!(2026)
  assert rbi.peek_or_zero == -1000
  assert rbi.pop_or_zero! == -1000
  assert rbi.pop_or_zero! == 2026
  assert rbi.empty?

  # Stack FixedPool64 & BumpArena256
  fp = FixedPool64.new
  assert fp.empty?
  s0 = fp.alloc!(42) or return
  assert fp.get(s0).unwrap_or(-1) == 42
  assert fp.free!(s0)
  assert fp.empty?

  ba = BumpArena256.new
  off = ba.alloc_aligned!(16_u64, 8_u64) or return
  assert off == 0_u64
  assert ba.write_byte!(0_u64, 0xAB_u8)
  assert ba.read_byte(0_u64).unwrap_or(0_u8) == 0xAB_u8
  _ = ba.reset_secure!
  assert ba.used == 0_u64
end

def main -> Int64
  puts "=== Program 11: Low-Level [no_alloc] Stdlib Verification ==="
  test_bits
  puts "  [OK] std.core.bits"
  test_endian
  puts "  [OK] std.core.endian"
  test_checksum
  puts "  [OK] std.core.checksum"
  test_mem_ringbuf
  puts "  [OK] std.core.mem (RingBuf + FixedPool64 + BumpArena256)"
  puts "ALL NO_ALLOC LOW-LEVEL TESTS PASSED!"
  0
end
