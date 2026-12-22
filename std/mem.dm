# Demantoid Standard Library — Bare-Metal Memory Math, Fixed Pools & Secure Zeroize
# 100% `no_alloc`: zero heap allocations, cross-compilable to x86_64/x86/arm64/arm32/riscv64/wasm32.

module StdMem
no_alloc

# ============================================================
# Verified Alignment & Slab Allocator Kernels (Lean 4)
# ============================================================

pub verified total def mem_align_down(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  res == addr - (addr % align)

  addr - (addr % align)
end

pub verified total def mem_align_up(addr: UInt64, align: UInt64) -> res: UInt64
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

pub verified total def mem_align16_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 16
  ensures  res >= addr && res < addr + 16 && (res % 16) == 0

  rem = addr % 16
  if rem == 0
    addr
  else
    addr + (16 - rem)
  end
end

pub verified total def mem_is_aligned?(addr: UInt64, align: UInt64) -> res: Bool
  requires align > 0
  ensures  res == ((addr % align) == 0)

  (addr % align) == 0
end

pub verified total def mem_pad_for_align(addr: UInt64, align: UInt64) -> res: UInt64
  requires align > 0
  ensures  ((addr % align) == 0 ==> res == 0)
  ensures  ((addr % align) != 0 ==> res == align - (addr % align))

  rem = addr % align
  if rem == 0
    0
  else
    align - rem
  end
end

pub verified total def mem_slab_slots(region_bytes: UInt64, block_size: UInt64) -> res: UInt64
  requires block_size > 0
  ensures  res == region_bytes / block_size

  region_bytes / block_size
end

pub verified total def mem_slab_slot_offset(slot_idx: UInt64, block_size: UInt64) -> res: UInt64
  requires block_size > 0
  requires slot_idx <= 1000000000 && block_size <= 1000000000
  ensures  res == slot_idx * block_size

  slot_idx * block_size
end

pub verified total def mem_slab_remaining(cap: UInt64, used: UInt64) -> res: UInt64
  requires used <= cap
  ensures  res + used == cap

  cap - used
end

pub verified total def mem_bump_can_alloc?(offset: UInt64, req_size: UInt64, cap: UInt64) -> res: Bool
  requires offset <= cap
  ensures  res == (req_size <= cap - offset)

  req_size <= cap - offset
end

# ============================================================
# Pure `no_alloc` Secure Scrub, Constant-Time Compare & Copy
# ============================================================

# Overwrites all 64 bytes with zero and returns an accumulator checksum (always 0_u8)
# to prevent dead-store elimination from removing the wipe.
pub def mem_zero_secure_64!(mut buf: FixedArray[UInt8, 64]) -> UInt8
  i: Size = 0_u64
  while i < 64_u64
    buf[i] = 0_u8
    i += 1_u64
  end
  acc: UInt8 = 0_u8
  i = 0_u64
  while i < 64_u64
    acc = acc | buf[i]
    i += 1_u64
  end
  acc
end

pub def mem_zero_secure_256!(mut buf: FixedArray[UInt8, 256]) -> UInt8
  i: Size = 0_u64
  while i < 256_u64
    buf[i] = 0_u8
    i += 1_u64
  end
  acc: UInt8 = 0_u8
  i = 0_u64
  while i < 256_u64
    acc = acc | buf[i]
    i += 1_u64
  end
  acc
end

pub def mem_fill_64!(mut buf: FixedArray[UInt8, 64], byte: UInt8)
  i: Size = 0_u64
  while i < 64_u64
    buf[i] = byte
    i += 1_u64
  end
end

pub def mem_copy_64!(mut dst: FixedArray[UInt8, 64], src: FixedArray[UInt8, 64], len: Size)
  limit = if len < 64_u64 then len else 64_u64 end
  i: Size = 0_u64
  while i < limit
    dst[i] = src[i]
    i += 1_u64
  end
end

# Constant-time equality over 64-byte fixed buffers (no secret-dependent early exits)
pub def mem_ct_eq_64?(a: FixedArray[UInt8, 64], b: FixedArray[UInt8, 64]) -> Bool
  diff: UInt8 = 0_u8
  i: Size = 0_u64
  while i < 64_u64
    diff = diff | (a[i] ^ b[i])
    i += 1_u64
  end
  diff == 0_u8
end

# ============================================================
# FixedPool64: O(1) Bitmap-Backed 64-Slot Stack Pool (`no_alloc`)
# ============================================================

pub struct FixedPool64
  occupied: UInt64
  values: FixedArray[Int64, 64]
end

impl FixedPool64
  pub def new -> FixedPool64
    FixedPool64.new(occupied: 0_u64, values: FixedArray.filled(0))
  end

  pub def capacity -> UInt64 = 64_u64
  pub def used_count -> UInt64 = Bits.popcount(@occupied)
  pub def free_count -> UInt64 = 64_u64 - Bits.popcount(@occupied)
  pub def empty? -> Bool = @occupied == 0_u64
  pub def full? -> Bool = @occupied == 0xFFFFFFFFFFFFFFFF_u64

  pub def is_allocated?(slot: UInt64) -> Bool
    return false if slot >= 64_u64
    ((@occupied >> slot) & 1_u64) != 0_u64
  end

  # O(1) slot allocation via hardware trailing-zero count on inverted occupancy bitmap
  pub def alloc!(val: Int64) -> Option[UInt64]
    free_mask = @occupied ^ 0xFFFFFFFFFFFFFFFF_u64
    return None if free_mask == 0_u64
    slot = Bits.ctz(free_mask)
    return None if slot >= 64_u64
    @occupied = @occupied | (1_u64 << slot)
    @values[slot.to_size] = val
    Some(slot)
  end

  pub def get(slot: UInt64) -> Option[Int64]
    return None if slot >= 64_u64
    return None if ((@occupied >> slot) & 1_u64) == 0_u64
    Some(@values[slot.to_size])
  end

  pub def set!(slot: UInt64, val: Int64) -> Bool
    return false if slot >= 64_u64
    return false if ((@occupied >> slot) & 1_u64) == 0_u64
    @values[slot.to_size] = val
    true
  end

  # Frees slot and zeroes its payload immediately
  pub def free!(slot: UInt64) -> Bool
    return false if slot >= 64_u64
    return false if ((@occupied >> slot) & 1_u64) == 0_u64
    @values[slot.to_size] = 0
    @occupied = @occupied & ((1_u64 << slot) ^ 0xFFFFFFFFFFFFFFFF_u64)
    true
  end

  # Securely scrubs all 64 slots and resets the occupancy bitmap
  pub def clear_secure! -> Int64
    i: Size = 0_u64
    while i < 64_u64
      @values[i] = 0
      i += 1_u64
    end
    @occupied = 0_u64
    acc = 0
    i = 0_u64
    while i < 64_u64
      acc = acc | @values[i]
      i += 1_u64
    end
    acc
  end
end

# ============================================================
# BumpArena256: Fixed-Capacity Aligned Stack Arena (`no_alloc`)
# ============================================================

pub struct BumpArena256
  data: FixedArray[UInt8, 256]
  offset: Size
end

impl BumpArena256
  pub def new -> BumpArena256
    BumpArena256.new(data: FixedArray.filled(0_u8), offset: 0_u64)
  end

  pub def capacity -> Size = 256_u64
  pub def used -> Size = @offset
  pub def remaining -> Size = 256_u64 - @offset

  pub def alloc_aligned!(req_size: Size, align: Size) -> Option[Size]
    return None if align == 0_u64 || align > 256_u64
    aligned = mem_align_up(@offset, align)
    return None if aligned > 256_u64
    return None if !mem_bump_can_alloc?(aligned, req_size, 256_u64)
    @offset = aligned + req_size
    Some(aligned)
  end

  pub def write_byte!(pos: Size, b: UInt8) -> Bool
    return false if pos >= 256_u64
    @data[pos] = b
    true
  end

  pub def read_byte(pos: Size) -> Option[UInt8]
    return None if pos >= 256_u64
    Some(@data[pos])
  end

  pub def reset_secure! -> UInt8
    @offset = 0_u64
    mem_zero_secure_256!(mut @data)
  end
end
