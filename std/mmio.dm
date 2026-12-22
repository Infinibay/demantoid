# Demantoid Standard Library — Bare-Metal MMIO Register Bitfields & Typed Wrappers
# 100% `no_alloc`: verified bitfield/address bounds + 32-bit/64-bit register wrappers.

module StdMmio
no_alloc

# ============================================================
# Verified Register & Bitfield Bounds Kernels (Lean 4)
# ============================================================

pub verified total def mmio_field_valid_u32?(lsb: UInt64, width: UInt64) -> res: Bool
  ensures res == (width > 0 && width <= 32 && lsb < 32 && lsb + width <= 32)

  width > 0 && width <= 32 && lsb < 32 && lsb + width <= 32
end

pub verified total def mmio_field_valid_u64?(lsb: UInt64, width: UInt64) -> res: Bool
  ensures res == (width > 0 && width <= 64 && lsb < 64 && lsb + width <= 64)

  width > 0 && width <= 64 && lsb < 64 && lsb + width <= 64
end

pub verified total def mmio_bit_valid_u32?(bit: UInt64) -> res: Bool
  ensures res == (bit < 32)

  bit < 32
end

pub verified total def mmio_bit_valid_u64?(bit: UInt64) -> res: Bool
  ensures res == (bit < 64)

  bit < 64
end

pub verified total def mmio_aligned_u32?(addr: UInt64) -> res: Bool
  ensures res == ((addr % 4) == 0)

  (addr % 4) == 0
end

pub verified total def mmio_aligned_u64?(addr: UInt64) -> res: Bool
  ensures res == ((addr % 8) == 0)

  (addr % 8) == 0
end

pub verified total def mmio_reg_offset_valid?(base: UInt64, offset: UInt64, region_size: UInt64, reg_width: UInt64) -> res: Bool
  requires reg_width > 0
  ensures  res == (offset <= region_size && reg_width <= region_size - offset && (offset % reg_width) == 0 && base <= UInt64::MAX - offset)

  offset <= region_size && reg_width <= region_size - offset && (offset % reg_width) == 0 && base <= UInt64::MAX - offset
end

pub verified total def mmio_reg_addr(base: UInt64, offset: UInt64) -> res: UInt64
  requires base <= UInt64::MAX - offset
  ensures  res == base + offset

  base + offset
end

# ============================================================
# 32-Bit Register Bitfield Kernels (`no_alloc`, no unary `~`)
# ============================================================

pub def mmio_mask32(lsb: UInt32, width: UInt32) -> UInt32
  return 0_u32 if !mmio_field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    0xFFFFFFFF_u32
  else
    ((1_u32 << width) - 1_u32) << lsb
  end
end

pub def mmio_extract32(reg: UInt32, lsb: UInt32, width: UInt32) -> UInt32
  return 0_u32 if !mmio_field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    reg
  else
    raw_mask = (1_u32 << width) - 1_u32
    (reg >> lsb) & raw_mask
  end
end

pub def mmio_insert32(reg: UInt32, lsb: UInt32, width: UInt32, val: UInt32) -> UInt32
  return reg if !mmio_field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    val
  else
    raw_mask = (1_u32 << width) - 1_u32
    shifted_mask = raw_mask << lsb
    cleared = reg & (shifted_mask ^ 0xFFFFFFFF_u32)
    cleared | ((val & raw_mask) << lsb)
  end
end

pub def mmio_set_bits32(reg: UInt32, mask: UInt32) -> UInt32
  reg | mask
end

pub def mmio_clear_bits32(reg: UInt32, mask: UInt32) -> UInt32
  reg & (mask ^ 0xFFFFFFFF_u32)
end

pub def mmio_toggle_bits32(reg: UInt32, mask: UInt32) -> UInt32
  reg ^ mask
end

pub def mmio_test_bit32?(reg: UInt32, bit: UInt32) -> Bool
  return false if !mmio_bit_valid_u32?(bit.to_u64)
  ((reg >> bit) & 1_u32) != 0_u32
end

# ============================================================
# 64-Bit Register Bitfield Kernels (`no_alloc`, no unary `~`)
# ============================================================

pub def mmio_mask64(lsb: UInt64, width: UInt64) -> UInt64
  return 0_u64 if !mmio_field_valid_u64?(lsb, width)
  if width == 64_u64
    0xFFFFFFFFFFFFFFFF_u64
  else
    ((1_u64 << width) - 1_u64) << lsb
  end
end

pub def mmio_extract64(reg: UInt64, lsb: UInt64, width: UInt64) -> UInt64
  return 0_u64 if !mmio_field_valid_u64?(lsb, width)
  if width == 64_u64
    reg
  else
    raw_mask = (1_u64 << width) - 1_u64
    (reg >> lsb) & raw_mask
  end
end

pub def mmio_insert64(reg: UInt64, lsb: UInt64, width: UInt64, val: UInt64) -> UInt64
  return reg if !mmio_field_valid_u64?(lsb, width)
  if width == 64_u64
    val
  else
    raw_mask = (1_u64 << width) - 1_u64
    shifted_mask = raw_mask << lsb
    cleared = reg & (shifted_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    cleared | ((val & raw_mask) << lsb)
  end
end

pub def mmio_set_bits64(reg: UInt64, mask: UInt64) -> UInt64
  reg | mask
end

pub def mmio_clear_bits64(reg: UInt64, mask: UInt64) -> UInt64
  reg & (mask ^ 0xFFFFFFFFFFFFFFFF_u64)
end

pub def mmio_toggle_bits64(reg: UInt64, mask: UInt64) -> UInt64
  reg ^ mask
end

pub def mmio_test_bit64?(reg: UInt64, bit: UInt64) -> Bool
  return false if !mmio_bit_valid_u64?(bit)
  ((reg >> bit) & 1_u64) != 0_u64
end

# ============================================================
# Typed MMIO Register Wrappers (`MmioReg32` & `MmioReg64`)
# ============================================================

pub struct MmioReg32
  addr: UInt64
  value: UInt32
  write_mask: UInt32
end

impl MmioReg32
  pub def at(addr: UInt64, reset_val: UInt32) -> MmioReg32
    MmioReg32.new(addr: addr, value: reset_val, write_mask: 0xFFFFFFFF_u32)
  end

  pub def with_mask(addr: UInt64, reset_val: UInt32, write_mask: UInt32) -> MmioReg32
    MmioReg32.new(addr: addr, value: reset_val, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr
  pub def aligned? -> Bool = mmio_aligned_u32?(@addr)
  pub def read -> UInt32 = @value

  pub def write!(val: UInt32)
    preserved = @value & (@write_mask ^ 0xFFFFFFFF_u32)
    @value = preserved | (val & @write_mask)
  end

  pub def read_field(lsb: UInt32, width: UInt32) -> UInt32
    mmio_extract32(@value, lsb, width)
  end

  pub def write_field!(lsb: UInt32, width: UInt32, val: UInt32)
    next_val = mmio_insert32(@value, lsb, width, val)
    preserved = @value & (@write_mask ^ 0xFFFFFFFF_u32)
    @value = preserved | (next_val & @write_mask)
  end

  pub def set_bits!(mask: UInt32)
    @value = mmio_set_bits32(@value, mask & @write_mask)
  end

  pub def clear_bits!(mask: UInt32)
    @value = mmio_clear_bits32(@value, mask & @write_mask)
  end

  pub def test_bit?(bit: UInt32) -> Bool
    mmio_test_bit32?(@value, bit)
  end
end

pub struct MmioReg64
  addr: UInt64
  value: UInt64
  write_mask: UInt64
end

impl MmioReg64
  pub def at(addr: UInt64, reset_val: UInt64) -> MmioReg64
    MmioReg64.new(addr: addr, value: reset_val, write_mask: 0xFFFFFFFFFFFFFFFF_u64)
  end

  pub def with_mask(addr: UInt64, reset_val: UInt64, write_mask: UInt64) -> MmioReg64
    MmioReg64.new(addr: addr, value: reset_val, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr
  pub def aligned? -> Bool = mmio_aligned_u64?(@addr)
  pub def read -> UInt64 = @value

  pub def write!(val: UInt64)
    preserved = @value & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    @value = preserved | (val & @write_mask)
  end

  pub def read_field(lsb: UInt64, width: UInt64) -> UInt64
    mmio_extract64(@value, lsb, width)
  end

  pub def write_field!(lsb: UInt64, width: UInt64, val: UInt64)
    next_val = mmio_insert64(@value, lsb, width, val)
    preserved = @value & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    @value = preserved | (next_val & @write_mask)
  end

  pub def set_bits!(mask: UInt64)
    @value = mmio_set_bits64(@value, mask & @write_mask)
  end

  pub def clear_bits!(mask: UInt64)
    @value = mmio_clear_bits64(@value, mask & @write_mask)
  end

  pub def test_bit?(bit: UInt64) -> Bool
    mmio_test_bit64?(@value, bit)
  end
end
