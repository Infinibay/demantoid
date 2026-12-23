# Demantoid Standard Library — Core Bits, Hardware Bit Ops, Stack BitSets & Verified Alignment
# 100% `no_alloc`: zero heap allocations, cross-compilable to x86_64/x86/arm64/arm32/riscv64/wasm32.

module StdCoreBits
no_alloc

# ============================================================
# Hardware-Accelerated Bit Operations (wrapping `Bits.*`)
# ============================================================

pub def popcount(x: UInt64) -> UInt64 = Bits.popcount(x)
pub def clz(x: UInt64) -> UInt64 = Bits.clz(x)
pub def ctz(x: UInt64) -> UInt64 = Bits.ctz(x)
pub def bswap64(x: UInt64) -> UInt64 = Bits.bswap64(x)
pub def bswap32(x: UInt32) -> UInt32 = Bits.bswap32(x)

pub def rotl32(x: UInt32, r: UInt32) -> UInt32
  s = r & 31_u32
  return x if s == 0_u32
  (x << s) | (x >> (32_u32 - s))
end

pub def rotr32(x: UInt32, r: UInt32) -> UInt32
  s = r & 31_u32
  return x if s == 0_u32
  (x >> s) | (x << (32_u32 - s))
end

pub def rotl64(x: UInt64, r: UInt64) -> UInt64
  s = r & 63_u64
  return x if s == 0_u64
  (x << s) | (x >> (64_u64 - s))
end

pub def rotr64(x: UInt64, r: UInt64) -> UInt64
  s = r & 63_u64
  return x if s == 0_u64
  (x >> s) | (x << (64_u64 - s))
end

pub def get?(x: UInt64, pos: UInt64) -> Bool
  return false if pos >= 64_u64
  ((x >> pos) & 1_u64) != 0_u64
end

pub def set(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x | (1_u64 << pos)
end

pub def clear(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x & ((1_u64 << pos) ^ 0xFFFFFFFFFFFFFFFF_u64)
end

pub def toggle(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x ^ (1_u64 << pos)
end

pub def is_pow2?(x: UInt64) -> Bool
  x != 0_u64 && (x & (x - 1_u64)) == 0_u64
end

pub def next_pow2(x: UInt64) -> UInt64
  return 1_u64 if x <= 1_u64
  return 0_u64 if x > 0x8000000000000000_u64
  lz = Bits.clz(x - 1_u64)
  1_u64 << (64_u64 - lz)
end

# SWAR O(1) 64-bit bit reversal
pub def reverse64(x: UInt64) -> UInt64
  v = x
  v = ((v >> 1_u64) & 0x5555555555555555_u64) | ((v & 0x5555555555555555_u64) << 1_u64)
  v = ((v >> 2_u64) & 0x3333333333333333_u64) | ((v & 0x3333333333333333_u64) << 2_u64)
  v = ((v >> 4_u64) & 0x0F0F0F0F0F0F0F0F_u64) | ((v & 0x0F0F0F0F0F0F0F0F_u64) << 4_u64)
  Bits.bswap64(v)
end

# Parallel bit extract (BMI2 PEXT semantics): packs bits selected by `mask` into LSBs
pub def extract_u64(x: UInt64, mask: UInt64) -> UInt64
  res: UInt64 = 0_u64
  bb: UInt64 = 1_u64
  m = mask
  while m != 0_u64
    lsb = m & (0_u64 - m)
    if (x & lsb) != 0_u64
      res = res | bb
    end
    bb = bb << 1_u64
    m = m & (m - 1_u64)
  end
  res
end

# Parallel bit deposit (BMI2 PDEP semantics): scatters LSBs of `x` into `mask` positions
pub def deposit_u64(x: UInt64, mask: UInt64) -> UInt64
  res: UInt64 = 0_u64
  bb: UInt64 = 1_u64
  m = mask
  while m != 0_u64
    lsb = m & (0_u64 - m)
    if (x & bb) != 0_u64
      res = res | lsb
    end
    bb = bb << 1_u64
    m = m & (m - 1_u64)
  end
  res
end

# ============================================================
# Stack-Allocated BitSets (`BitSet64`, `BitSet256`)
# ============================================================

pub struct BitSet64
  bits: UInt64
end

impl BitSet64
  pub def new -> BitSet64
    BitSet64.new(bits: 0_u64)
  end

  pub def set!(pos: UInt64)
    if pos < 64_u64
      @bits = @bits | (1_u64 << pos)
    end
  end

  pub def clear!(pos: UInt64)
    if pos < 64_u64
      @bits = @bits & ((1_u64 << pos) ^ 0xFFFFFFFFFFFFFFFF_u64)
    end
  end

  pub def toggle!(pos: UInt64)
    if pos < 64_u64
      @bits = @bits ^ (1_u64 << pos)
    end
  end

  pub def has?(pos: UInt64) -> Bool
    return false if pos >= 64_u64
    ((@bits >> pos) & 1_u64) != 0_u64
  end

  pub def count -> UInt64 = Bits.popcount(@bits)
  pub def empty? -> Bool = @bits == 0_u64

  pub def clear_all!
    @bits = 0_u64
  end

  pub def union(other: BitSet64) -> BitSet64
    BitSet64.new(bits: @bits | other.bits)
  end

  pub def intersect(other: BitSet64) -> BitSet64
    BitSet64.new(bits: @bits & other.bits)
  end
end

pub struct BitSet256
  words: FixedArray[UInt64, 4]
end

impl BitSet256
  pub def new -> BitSet256
    BitSet256.new(words: FixedArray[UInt64, 4].filled(0_u64))
  end

  pub def set!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] | (1_u64 << bi)
    end
  end

  pub def clear!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] & ((1_u64 << bi) ^ 0xFFFFFFFFFFFFFFFF_u64)
    end
  end

  pub def has?(pos: UInt64) -> Bool
    return false if pos >= 256_u64
    wi = (pos >> 6_u64).to_size
    bi = pos & 63_u64
    ((@words[wi] >> bi) & 1_u64) != 0_u64
  end

  pub def count -> UInt64
    Bits.popcount(@words[0]) + Bits.popcount(@words[1]) + Bits.popcount(@words[2]) + Bits.popcount(@words[3])
  end

  pub def empty? -> Bool
    @words[0] == 0_u64 && @words[1] == 0_u64 && @words[2] == 0_u64 && @words[3] == 0_u64
  end

  pub def toggle!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] ^ (1_u64 << bi)
    end
  end

  pub def clear_all!
    @words[0] = 0_u64
    @words[1] = 0_u64
    @words[2] = 0_u64
    @words[3] = 0_u64
  end

  pub def union(other: BitSet256) -> BitSet256
    out = BitSet256.new
    out.words[0] = @words[0] | other.words[0]
    out.words[1] = @words[1] | other.words[1]
    out.words[2] = @words[2] | other.words[2]
    out.words[3] = @words[3] | other.words[3]
    out
  end

  pub def intersect(other: BitSet256) -> BitSet256
    out = BitSet256.new
    out.words[0] = @words[0] & other.words[0]
    out.words[1] = @words[1] & other.words[1]
    out.words[2] = @words[2] & other.words[2]
    out.words[3] = @words[3] & other.words[3]
    out
  end
end

# ============================================================
# Verified Arithmetic & Alignment Kernels (Formally Verified)
# ============================================================

pub verified total def align_down(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  res + (addr % align) == addr

  addr - (addr % align)
end

pub verified total def align_up(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  requires addr <= UInt64::MAX - align
  ensures  ((addr % align) == 0 ==> res == addr)
  ensures  ((addr % align) != 0 ==> res == addr + (align - (addr % align)))

  rem = addr % align
  if rem == 0
    addr
  else
    addr + (align - rem)
  end
end

pub verified total def align64_down(addr: UInt64) -> res: UInt64
  ensures res <= addr && addr - res < 64 && (res % 64) == 0

  addr - (addr % 64)
end

pub verified total def align64_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 64
  ensures  res >= addr && res < addr + 64 && (res % 64) == 0

  rem = addr % 64
  if rem == 0
    addr
  else
    addr + (64 - rem)
  end
end

pub verified total def div_ceil(a: UInt64, b: UInt64) -> res: UInt64
  requires b > 0
  requires a <= UInt64::MAX - b
  ensures  (a == 0 ==> res == 0)
  ensures  (a > 0 ==> res == ((a - 1) / b) + 1)

  if a == 0
    0
  else
    ((a - 1) / b) + 1
  end
end

pub verified total def saturating_add(a: UInt64, b: UInt64) -> res: UInt64
  ensures res >= a && res >= b && res <= UInt64::MAX
  ensures (a <= UInt64::MAX - b ==> res == a + b)
  ensures (a > UInt64::MAX - b ==> res == UInt64::MAX)

  if a > UInt64::MAX - b
    UInt64::MAX
  else
    a + b
  end
end

pub verified total def saturating_sub(a: UInt64, b: UInt64) -> res: UInt64
  ensures res <= a && (a >= b ==> res == a - b) && (a < b ==> res == 0)

  if a >= b
    a - b
  else
    0
  end
end

pub verified total def clamp(x: UInt64, lo: UInt64, hi: UInt64) -> res: UInt64
  requires lo <= hi
  ensures  res >= lo && res <= hi
  ensures  (x >= lo && x <= hi ==> res == x)

  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end
