# Demantoid Standard Library — Core Bits, Hardware Bit Ops, Stack BitSets & Verified Alignment
# 100% `no_alloc`: zero heap allocations, cross-compilable to x86_64/x86/arm64/arm32/riscv64/wasm32.

module StdCoreBits
no_alloc

# ============================================================
# Hardware-Accelerated Bit Operations (wrapping `Bits.*`)
# ============================================================

pub total def popcount(x: UInt64) -> UInt64 = Bits.popcount(x)
pub total def clz(x: UInt64) -> UInt64 = Bits.clz(x)
pub total def ctz(x: UInt64) -> UInt64 = Bits.ctz(x)
pub total def bswap64(x: UInt64) -> UInt64 = Bits.bswap64(x)
pub total def bswap32(x: UInt32) -> UInt32 = Bits.bswap32(x)

pub total def rotl32(x: UInt32, r: UInt32) -> UInt32 = x.rotl(r)
pub total def rotr32(x: UInt32, r: UInt32) -> UInt32 = x.rotr(r)
pub total def rotl64(x: UInt64, r: UInt64) -> UInt64 = x.rotl(r)
pub total def rotr64(x: UInt64, r: UInt64) -> UInt64 = x.rotr(r)

pub verified total def get?(x: UInt64, pos: UInt64) -> res: Bool
  ensures pos >= 64_u64 ==> res == false

  return false if pos >= 64_u64
  ((x >> pos) & 1_u64) != 0_u64
end

pub verified total def set(x: UInt64, pos: UInt64) -> res: UInt64
  ensures pos >= 64_u64 ==> res == x

  return x if pos >= 64_u64
  x | (1_u64 << pos)
end

pub verified total def clear(x: UInt64, pos: UInt64) -> res: UInt64
  ensures pos >= 64_u64 ==> res == x

  return x if pos >= 64_u64
  x & ((1_u64 << pos) ^ 0xFFFFFFFFFFFFFFFF_u64)
end

pub verified total def toggle(x: UInt64, pos: UInt64) -> res: UInt64
  ensures pos >= 64_u64 ==> res == x

  return x if pos >= 64_u64
  x ^ (1_u64 << pos)
end

pub verified total def is_pow2?(x: UInt64) -> res: Bool
  ensures x == 0_u64 ==> res == false

  x != 0_u64 && (x & (x - 1_u64)) == 0_u64
end

pub def next_pow2(x: UInt64) -> UInt64
  return 1_u64 if x <= 1_u64
  return 0_u64 if x > 0x8000000000000000_u64
  lz = Bits.clz(x - 1_u64)
  1_u64 << (64_u64 - lz)
end

# Hardware 64-bit bit reversal (`RBIT` on ARM64 / `@llvm.bitreverse.i64`)
pub total def reverse64(x: UInt64) -> UInt64 = x.bit_reverse

# Parallel bit extract (`PEXT` on x86_64 BMI2 via `dispatch cpu`, portable exact fallback elsewhere)
pub def extract_u64(x: UInt64, mask: UInt64) -> UInt64
  dispatch cpu
    when x86_64("bmi2")
      x.pext(mask)
    else
      x.pext(mask)
  end
end

# Parallel bit deposit (`PDEP` on x86_64 BMI2 via `dispatch cpu`, portable exact fallback elsewhere)
pub def deposit_u64(x: UInt64, mask: UInt64) -> UInt64
  dispatch cpu
    when x86_64("bmi2")
      x.pdep(mask)
    else
      x.pdep(mask)
  end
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

  pub verified total def set!(pos: UInt64)
    ensures pos >= 64_u64 ==> @bits == old(@bits)

    if pos < 64_u64
      @bits = @bits | (1_u64 << pos)
    end
  end

  pub verified total def clear!(pos: UInt64)
    ensures pos >= 64_u64 ==> @bits == old(@bits)

    if pos < 64_u64
      @bits = @bits & ((1_u64 << pos) ^ 0xFFFFFFFFFFFFFFFF_u64)
    end
  end

  pub verified total def toggle!(pos: UInt64)
    ensures pos >= 64_u64 ==> @bits == old(@bits)

    if pos < 64_u64
      @bits = @bits ^ (1_u64 << pos)
    end
  end

  pub verified total def has?(pos: UInt64) -> res: Bool
    ensures pos >= 64_u64 ==> res == false

    return false if pos >= 64_u64
    ((@bits >> pos) & 1_u64) != 0_u64
  end

  pub total def count -> UInt64 = Bits.popcount(@bits)

  pub verified total def empty? -> res: Bool
    ensures res == (@bits == 0_u64)

    @bits == 0_u64
  end

  pub verified total def clear_all!
    ensures @bits == 0_u64

    @bits = 0_u64
  end

  pub total def union(other: BitSet64) -> BitSet64
    BitSet64.new(bits: @bits | other.bits)
  end

  pub total def intersect(other: BitSet64) -> BitSet64
    BitSet64.new(bits: @bits & other.bits)
  end
end

#[align(32)]
pub struct BitSet256
  words: FixedArray[UInt64, 4]
end

impl BitSet256
  pub total def new -> BitSet256
    BitSet256.new(words: FixedArray[UInt64, 4].filled(0_u64))
  end

  pub total def set!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] | (1_u64 << bi)
    end
  end

  pub total def clear!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] & ((1_u64 << bi) ^ 0xFFFFFFFFFFFFFFFF_u64)
    end
  end

  pub total def has?(pos: UInt64) -> Bool
    return false if pos >= 256_u64
    wi = (pos >> 6_u64).to_size
    bi = pos & 63_u64
    ((@words[wi] >> bi) & 1_u64) != 0_u64
  end

  pub total def count -> UInt64
    Bits.popcount(@words[0]) + Bits.popcount(@words[1]) + Bits.popcount(@words[2]) + Bits.popcount(@words[3])
  end

  pub total def empty? -> Bool
    (@words[0] | @words[1] | @words[2] | @words[3]) == 0_u64
  end

  pub total def toggle!(pos: UInt64)
    if pos < 256_u64
      wi = (pos >> 6_u64).to_size
      bi = pos & 63_u64
      @words[wi] = @words[wi] ^ (1_u64 << bi)
    end
  end

  pub total def clear_all!
    @words[0] = 0_u64
    @words[1] = 0_u64
    @words[2] = 0_u64
    @words[3] = 0_u64
  end

  pub total def union(other: BitSet256) -> BitSet256
    a = u64x4.from_array(@words)
    b = u64x4.from_array(other.words)
    BitSet256.new(words: (a | b).to_array)
  end

  pub total def intersect(other: BitSet256) -> BitSet256
    a = u64x4.from_array(@words)
    b = u64x4.from_array(other.words)
    BitSet256.new(words: (a & b).to_array)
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

# ============================================================
# Hardware Bit Manipulation, Carry-Less Multiply & 128-bit Widening Ops
# ============================================================

pub total def bit_reverse64(x: UInt64) -> UInt64 = x.bit_reverse
pub total def bit_reverse32(x: UInt32) -> UInt32 = x.bit_reverse
pub total def pext64(x: UInt64, mask: UInt64) -> UInt64 = extract_u64(x, mask)
pub total def pdep64(x: UInt64, mask: UInt64) -> UInt64 = deposit_u64(x, mask)

# GF(2) carry-less 64x64 -> 128 multiplication (`PCLMULQDQ` on x86_64, `PMULL` on ARM64).
pub total def clmul64(a: UInt64, b: UInt64) -> UInt128
  dispatch cpu
    when x86_64("pclmulqdq")
      a.clmul(b)
    when aarch64("pmull")
      a.clmul(b)
    else
      a.clmul(b)
  end
end

# Widening 64x64 -> (lo, hi) multiplication (`MULQ`/`MULX` on x86_64, `MUL`+`UMULH` on ARM64).
pub total def widening_mul64(a: UInt64, b: UInt64) -> (UInt64, UInt64)
  a.widening_mul(b)
end

# Add with carry-in -> (sum, carry_out) (`ADC` on x86_64, `ADCS` on ARM64).
pub total def carrying_add64(a: UInt64, b: UInt64, carry_in: Bool) -> (UInt64, Bool)
  a.carrying_add(b, carry_in)
end

# Subtract with borrow-in -> (diff, borrow_out) (`SBB` on x86_64, `SBCS` on ARM64).
pub total def borrowing_sub64(a: UInt64, b: UInt64, borrow_in: Bool) -> (UInt64, Bool)
  a.borrowing_sub(b, borrow_in)
end

# 128-bit by 64-bit unsigned division and remainder (`DIVQ` when hi < divisor).
pub def div_rem_u128_u64(num: UInt128, divisor: UInt64) -> (UInt64, UInt64)
  num.div_rem_u64(divisor)
end
