# Demantoid Standard Library — Bits, Hardware Bit Ops, Stack BitSets & Verified Alignment
# 100% `no_alloc`: zero heap allocations, cross-compilable to x86_64/x86/arm64/arm32.

module StdBits
  no_alloc

# Hardware-accelerated bit operations (wrapping `Bits.*` builtins)
pub def bit_popcount(x: UInt64) -> UInt64 = Bits.popcount(x)
pub def bit_clz(x: UInt64) -> UInt64 = Bits.clz(x)
pub def bit_ctz(x: UInt64) -> UInt64 = Bits.ctz(x)

pub def bit_rotl32(x: UInt32, r: UInt32) -> UInt32
  s = r & 31_u32
  return x if s == 0_u32
  (x << s) | (x >> (32_u32 - s))
end

pub def bit_rotr32(x: UInt32, r: UInt32) -> UInt32
  s = r & 31_u32
  return x if s == 0_u32
  (x >> s) | (x << (32_u32 - s))
end

pub def bit_rotl64(x: UInt64, r: UInt64) -> UInt64
  s = r & 63_u64
  return x if s == 0_u64
  (x << s) | (x >> (64_u64 - s))
end

pub def bit_rotr64(x: UInt64, r: UInt64) -> UInt64
  s = r & 63_u64
  return x if s == 0_u64
  (x >> s) | (x << (64_u64 - s))
end

pub def bit_get?(x: UInt64, pos: UInt64) -> Bool
  return false if pos >= 64_u64
  ((x >> pos) & 1_u64) != 0_u64
end

pub def bit_set(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x | (1_u64 << pos)
end

pub def bit_clear(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x & ((1_u64 << pos) ^ 0xFFFFFFFFFFFFFFFF_u64)
end

pub def bit_toggle(x: UInt64, pos: UInt64) -> UInt64
  return x if pos >= 64_u64
  x ^ (1_u64 << pos)
end

pub def bit_is_pow2?(x: UInt64) -> Bool
  x != 0_u64 && (x & (x - 1_u64)) == 0_u64
end

pub def bit_next_pow2(x: UInt64) -> UInt64
  return 1_u64 if x <= 1_u64
  return 0_u64 if x > 0x8000000000000000_u64
  lz = Bits.clz(x - 1_u64)
  1_u64 << (64_u64 - lz)
end

# Stack-allocated 64-bit BitSet (zero heap allocations)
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

# Stack-allocated 256-bit BitSet (FixedArray on stack, zero heap allocations)
pub struct BitSet256
  words: FixedArray[UInt64, 4]
end

impl BitSet256
  pub def new -> BitSet256
    BitSet256.new(words: FixedArray.filled(0_u64))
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
end

# Verified arithmetic kernels (Lean 4)
pub verified total def bits_align_down(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  res == addr - (addr % align)

  addr - (addr % align)
end

pub verified total def bits_align_up(addr: UInt64, align: UInt64) -> res: UInt64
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

pub verified total def bits_align64_down(addr: UInt64) -> res: UInt64
  ensures res <= addr && (res % 64) == 0

  addr - (addr % 64)
end

pub verified total def bits_align64_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 64
  ensures  res >= addr && res < addr + 64 && (res % 64) == 0

  rem = addr % 64
  if rem == 0
    addr
  else
    addr + (64 - rem)
  end
end

pub verified total def bits_div_ceil_u64(a: UInt64, b: UInt64) -> res: UInt64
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

pub verified total def bits_saturating_add_u64(a: UInt64, b: UInt64) -> res: UInt64
  ensures res >= a && res >= b && res <= UInt64::MAX

  if a > UInt64::MAX - b
    UInt64::MAX
  else
    a + b
  end
end

pub verified total def bits_saturating_sub_u64(a: UInt64, b: UInt64) -> res: UInt64
  ensures res <= a && (a >= b ==> res == a - b) && (a < b ==> res == 0)

  if a >= b
    a - b
  else
    0
  end
end

pub verified total def bits_clamp_u64(x: UInt64, lo: UInt64, hi: UInt64) -> res: UInt64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
    lo
  else
    if x > hi then hi else x end
  end
end
