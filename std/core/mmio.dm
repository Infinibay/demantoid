# Demantoid Standard Library — Bare-Metal MMIO Register Bitfields & Typed Wrappers
# 100% `no_alloc`: verified alignment/offset theorems + 32-bit/64-bit register wrappers.

module StdCoreMmio
no_alloc

# ============================================================
# Verified Register Alignment & Offset Theorems (Formally Verified)
# ============================================================

pub verified total def align_reg32_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 4
  ensures  res >= addr && res < addr + 4 && (res % 4) == 0

  rem = addr % 4
  if rem == 0
    addr
  else
    addr + (4 - rem)
  end
end

pub verified total def align_reg64_up(addr: UInt64) -> res: UInt64
  requires addr <= UInt64::MAX - 8
  ensures  res >= addr && res < addr + 8 && (res % 8) == 0

  rem = addr % 8
  if rem == 0
    addr
  else
    addr + (8 - rem)
  end
end

pub verified total def reg32_offset(base: UInt64, index: UInt64) -> res: UInt64
  requires (base % 4) == 0
  requires index <= 1073741823
  requires base <= UInt64::MAX - index * 4
  ensures  res >= base && (res % 4) == 0 && (res - base) / 4 == index

  base + index * 4
end

pub verified total def reg64_offset(base: UInt64, index: UInt64) -> res: UInt64
  requires (base % 8) == 0
  requires index <= 536870911
  requires base <= UInt64::MAX - index * 8
  ensures  res >= base && (res % 8) == 0 && (res - base) / 8 == index

  base + index * 8
end

pub verified total def field_high_bit(lsb: UInt64, width: UInt64) -> res: UInt64
  requires width > 0 && lsb + width <= 64
  ensures  res >= lsb && res < 64 && res + 1 == lsb + width

  lsb + width - 1
end

# ============================================================
# Register & Bitfield Bounds Predicates
# ============================================================

pub def field_valid_u32?(lsb: UInt64, width: UInt64) -> Bool
  width > 0_u64 && width <= 32_u64 && lsb < 32_u64 && lsb + width <= 32_u64
end

pub def field_valid_u64?(lsb: UInt64, width: UInt64) -> Bool
  width > 0_u64 && width <= 64_u64 && lsb < 64_u64 && lsb + width <= 64_u64
end

pub def bit_valid_u32?(bit: UInt64) -> Bool = bit < 32_u64
pub def bit_valid_u64?(bit: UInt64) -> Bool = bit < 64_u64
pub def aligned_u16?(addr: UInt64) -> Bool = (addr % 2_u64) == 0_u64
pub def aligned_u32?(addr: UInt64) -> Bool = (addr % 4_u64) == 0_u64
pub def aligned_u64?(addr: UInt64) -> Bool = (addr % 8_u64) == 0_u64

pub def reg_offset_valid?(base: UInt64, offset: UInt64, region_size: UInt64, reg_width: UInt64) -> Bool
  reg_width > 0_u64 && offset <= region_size && reg_width <= region_size - offset && (offset % reg_width) == 0_u64 && base <= UInt64::MAX - offset
end

# ============================================================
# 32-Bit Register Bitfield Kernels (`no_alloc`)
# ============================================================

pub def mask32(lsb: UInt32, width: UInt32) -> UInt32
  return 0_u32 if !field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    0xFFFFFFFF_u32
  else
    ((1_u32 << width) - 1_u32) << lsb
  end
end

pub def extract32(reg: UInt32, lsb: UInt32, width: UInt32) -> UInt32
  return 0_u32 if !field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    reg
  else
    raw_mask = (1_u32 << width) - 1_u32
    (reg >> lsb) & raw_mask
  end
end

pub def insert32(reg: UInt32, lsb: UInt32, width: UInt32, val: UInt32) -> UInt32
  return reg if !field_valid_u32?(lsb.to_u64, width.to_u64)
  if width == 32_u32
    val
  else
    raw_mask = (1_u32 << width) - 1_u32
    shifted_mask = raw_mask << lsb
    cleared = reg & (shifted_mask ^ 0xFFFFFFFF_u32)
    cleared | ((val & raw_mask) << lsb)
  end
end

pub def set_bits32(reg: UInt32, mask: UInt32) -> UInt32 = reg | mask
pub def clear_bits32(reg: UInt32, mask: UInt32) -> UInt32 = reg & (mask ^ 0xFFFFFFFF_u32)
pub def toggle_bits32(reg: UInt32, mask: UInt32) -> UInt32 = reg ^ mask

pub def test_bit32?(reg: UInt32, bit: UInt32) -> Bool
  return false if !bit_valid_u32?(bit.to_u64)
  ((reg >> bit) & 1_u32) != 0_u32
end

# ============================================================
# 64-Bit Register Bitfield Kernels (`no_alloc`)
# ============================================================

pub def mask64(lsb: UInt64, width: UInt64) -> UInt64
  return 0_u64 if !field_valid_u64?(lsb, width)
  if width == 64_u64
    0xFFFFFFFFFFFFFFFF_u64
  else
    ((1_u64 << width) - 1_u64) << lsb
  end
end

pub def extract64(reg: UInt64, lsb: UInt64, width: UInt64) -> UInt64
  return 0_u64 if !field_valid_u64?(lsb, width)
  if width == 64_u64
    reg
  else
    raw_mask = (1_u64 << width) - 1_u64
    (reg >> lsb) & raw_mask
  end
end

pub def insert64(reg: UInt64, lsb: UInt64, width: UInt64, val: UInt64) -> UInt64
  return reg if !field_valid_u64?(lsb, width)
  if width == 64_u64
    val
  else
    raw_mask = (1_u64 << width) - 1_u64
    shifted_mask = raw_mask << lsb
    cleared = reg & (shifted_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    cleared | ((val & raw_mask) << lsb)
  end
end

pub def set_bits64(reg: UInt64, mask: UInt64) -> UInt64 = reg | mask
pub def clear_bits64(reg: UInt64, mask: UInt64) -> UInt64 = reg & (mask ^ 0xFFFFFFFFFFFFFFFF_u64)
pub def toggle_bits64(reg: UInt64, mask: UInt64) -> UInt64 = reg ^ mask

pub def test_bit64?(reg: UInt64, bit: UInt64) -> Bool
  return false if !bit_valid_u64?(bit)
  ((reg >> bit) & 1_u64) != 0_u64
end

# ============================================================
# Native LLVM Volatile MMIO Primitives & Barriers (0 C, `no_alloc`)
# ============================================================

pub def volatile_read_u8(addr: UInt64) -> UInt8
  Mem.volatile_read_u8(addr)
end

pub def volatile_read_u16(addr: UInt64) -> UInt16
  Mem.volatile_read_u16(addr)
end

pub def volatile_read_u32(addr: UInt64) -> UInt32
  Mem.volatile_read_u32(addr)
end

pub def volatile_read_u64(addr: UInt64) -> UInt64
  Mem.volatile_read_u64(addr)
end

pub def volatile_read_u8_ptr(ptr: RawPtr) -> UInt8
  Mem.volatile_read_u8(ptr)
end

pub def volatile_read_u16_ptr(ptr: RawPtr) -> UInt16
  Mem.volatile_read_u16(ptr)
end

pub def volatile_read_u32_ptr(ptr: RawPtr) -> UInt32
  Mem.volatile_read_u32(ptr)
end

pub def volatile_read_u64_ptr(ptr: RawPtr) -> UInt64
  Mem.volatile_read_u64(ptr)
end

pub def volatile_write_u8(addr: UInt64, val: UInt8)
  Mem.volatile_write_u8(addr, val)
end

pub def volatile_write_u16(addr: UInt64, val: UInt16)
  Mem.volatile_write_u16(addr, val)
end

pub def volatile_write_u32(addr: UInt64, val: UInt32)
  Mem.volatile_write_u32(addr, val)
end

pub def volatile_write_u64(addr: UInt64, val: UInt64)
  Mem.volatile_write_u64(addr, val)
end

pub def volatile_write_u8_ptr(ptr: RawPtr, val: UInt8)
  Mem.volatile_write_u8(ptr, val)
end

pub def volatile_write_u16_ptr(ptr: RawPtr, val: UInt16)
  Mem.volatile_write_u16(ptr, val)
end

pub def volatile_write_u32_ptr(ptr: RawPtr, val: UInt32)
  Mem.volatile_write_u32(ptr, val)
end

pub def volatile_write_u64_ptr(ptr: RawPtr, val: UInt64)
  Mem.volatile_write_u64(ptr, val)
end

pub def memory_barrier
  Mem.memory_fence()
end

pub def compiler_barrier
  Mem.compiler_fence()
end

# ============================================================
# Simulated/Verified MMIO Register Models (`MmioReg32`, `MmioReg64`)
# Safe for host-side testing and verification with unmapped addresses
# (e.g., `0x40020000_u64`). Also expose `read_hw`/`write_hw!` when `@addr`
# points to real mapped hardware memory, or use `HwMmioReg*` below.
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
  pub def aligned? -> Bool = aligned_u32?(@addr)
  pub def read -> UInt32 = @value

  pub def write!(val: UInt32)
    preserved = @value & (@write_mask ^ 0xFFFFFFFF_u32)
    @value = preserved | (val & @write_mask)
  end

  pub def read_field(lsb: UInt32, width: UInt32) -> UInt32
    extract32(@value, lsb, width)
  end

  pub def write_field!(lsb: UInt32, width: UInt32, val: UInt32)
    next_val = insert32(@value, lsb, width, val)
    preserved = @value & (@write_mask ^ 0xFFFFFFFF_u32)
    @value = preserved | (next_val & @write_mask)
  end

  pub def set_bits!(mask: UInt32)
    @value = set_bits32(@value, mask & @write_mask)
  end

  pub def clear_bits!(mask: UInt32)
    @value = clear_bits32(@value, mask & @write_mask)
  end

  pub def test_bit?(bit: UInt32) -> Bool
    test_bit32?(@value, bit)
  end

  # Direct hardware volatile read/write at `@addr` (requires mapped memory).
  pub def read_hw -> UInt32
    Mem.volatile_read_u32(@addr)
  end

  pub def write_hw!(val: UInt32)
    out = if @write_mask == 0xFFFFFFFF_u32
      val
    else
      cur = Mem.volatile_read_u32(@addr)
      preserved = cur & (@write_mask ^ 0xFFFFFFFF_u32)
      preserved | (val & @write_mask)
    end
    Mem.volatile_write_u32(@addr, out)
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
  pub def aligned? -> Bool = aligned_u64?(@addr)
  pub def read -> UInt64 = @value

  pub def write!(val: UInt64)
    preserved = @value & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    @value = preserved | (val & @write_mask)
  end

  pub def read_field(lsb: UInt64, width: UInt64) -> UInt64
    extract64(@value, lsb, width)
  end

  pub def write_field!(lsb: UInt64, width: UInt64, val: UInt64)
    next_val = insert64(@value, lsb, width, val)
    preserved = @value & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    @value = preserved | (next_val & @write_mask)
  end

  pub def set_bits!(mask: UInt64)
    @value = set_bits64(@value, mask & @write_mask)
  end

  pub def clear_bits!(mask: UInt64)
    @value = clear_bits64(@value, mask & @write_mask)
  end

  pub def test_bit?(bit: UInt64) -> Bool
    test_bit64?(@value, bit)
  end

  # Direct hardware volatile read/write at `@addr` (requires mapped memory).
  pub def read_hw -> UInt64
    Mem.volatile_read_u64(@addr)
  end

  pub def write_hw!(val: UInt64)
    out = if @write_mask == 0xFFFFFFFFFFFFFFFF_u64
      val
    else
      cur = Mem.volatile_read_u64(@addr)
      preserved = cur & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
      preserved | (val & @write_mask)
    end
    Mem.volatile_write_u64(@addr, out)
  end
end

# ============================================================
# Direct Hardware MMIO Register Wrappers (`HwMmioReg8/16/32/64`)
# Backed by native LLVM `load volatile` / `store volatile` (0 C, `no_alloc`).
# Construct via `.at(addr: UInt64)` for fixed hardware addresses or
# `.from_ptr(ptr: RawPtr)` for `Mem.addr_of` / `mmap` mapped memory.
# ============================================================

pub struct HwMmioReg8
  ptr: RawPtr
  addr: UInt64
  use_ptr: Bool
  write_mask: UInt8
end

impl HwMmioReg8
  pub def at(addr: UInt64) -> HwMmioReg8
    HwMmioReg8.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: 0xFF_u8)
  end

  pub def with_mask(addr: UInt64, write_mask: UInt8) -> HwMmioReg8
    HwMmioReg8.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: write_mask)
  end

  pub def from_ptr(ptr: RawPtr) -> HwMmioReg8
    HwMmioReg8.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: 0xFF_u8)
  end

  pub def from_ptr_masked(ptr: RawPtr, write_mask: UInt8) -> HwMmioReg8
    HwMmioReg8.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr

  pub def read_raw -> UInt8
    if @use_ptr
      Mem.volatile_read_u8(@ptr)
    else
      Mem.volatile_read_u8(@addr)
    end
  end

  pub def read -> UInt8
    read_raw
  end

  pub def write_raw!(val: UInt8)
    if @use_ptr
      Mem.volatile_write_u8(@ptr, val)
    else
      Mem.volatile_write_u8(@addr, val)
    end
  end

  pub def write!(val: UInt8)
    out = if @write_mask == 0xFF_u8
      val
    else
      cur = read_raw
      preserved = cur & (@write_mask ^ 0xFF_u8)
      preserved | (val & @write_mask)
    end
    write_raw!(out)
  end

  pub def set_bits!(mask: UInt8)
    cur = read_raw
    write_raw!(cur | (mask & @write_mask))
  end

  pub def clear_bits!(mask: UInt8)
    cur = read_raw
    eff = mask & @write_mask
    write_raw!(cur & (eff ^ 0xFF_u8))
  end

  pub def toggle_bits!(mask: UInt8)
    cur = read_raw
    write_raw!(cur ^ (mask & @write_mask))
  end

  pub def test_bit?(bit: UInt8) -> Bool
    return false if bit >= 8_u8
    ((read_raw >> bit) & 1_u8) != 0_u8
  end
end

pub struct HwMmioReg16
  ptr: RawPtr
  addr: UInt64
  use_ptr: Bool
  write_mask: UInt16
end

impl HwMmioReg16
  pub def at(addr: UInt64) -> HwMmioReg16
    HwMmioReg16.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: 0xFFFF_u16)
  end

  pub def with_mask(addr: UInt64, write_mask: UInt16) -> HwMmioReg16
    HwMmioReg16.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: write_mask)
  end

  pub def from_ptr(ptr: RawPtr) -> HwMmioReg16
    HwMmioReg16.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: 0xFFFF_u16)
  end

  pub def from_ptr_masked(ptr: RawPtr, write_mask: UInt16) -> HwMmioReg16
    HwMmioReg16.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr
  pub def aligned? -> Bool = @use_ptr || aligned_u16?(@addr)

  pub def read_raw -> UInt16
    if @use_ptr
      Mem.volatile_read_u16(@ptr)
    else
      Mem.volatile_read_u16(@addr)
    end
  end

  pub def read -> UInt16
    read_raw
  end

  pub def write_raw!(val: UInt16)
    if @use_ptr
      Mem.volatile_write_u16(@ptr, val)
    else
      Mem.volatile_write_u16(@addr, val)
    end
  end

  pub def write!(val: UInt16)
    out = if @write_mask == 0xFFFF_u16
      val
    else
      cur = read_raw
      preserved = cur & (@write_mask ^ 0xFFFF_u16)
      preserved | (val & @write_mask)
    end
    write_raw!(out)
  end

  pub def set_bits!(mask: UInt16)
    cur = read_raw
    write_raw!(cur | (mask & @write_mask))
  end

  pub def clear_bits!(mask: UInt16)
    cur = read_raw
    eff = mask & @write_mask
    write_raw!(cur & (eff ^ 0xFFFF_u16))
  end

  pub def toggle_bits!(mask: UInt16)
    cur = read_raw
    write_raw!(cur ^ (mask & @write_mask))
  end

  pub def test_bit?(bit: UInt16) -> Bool
    return false if bit >= 16_u16
    ((read_raw >> bit) & 1_u16) != 0_u16
  end
end

pub struct HwMmioReg32
  ptr: RawPtr
  addr: UInt64
  use_ptr: Bool
  write_mask: UInt32
end

impl HwMmioReg32
  pub def at(addr: UInt64) -> HwMmioReg32
    HwMmioReg32.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: 0xFFFFFFFF_u32)
  end

  pub def with_mask(addr: UInt64, write_mask: UInt32) -> HwMmioReg32
    HwMmioReg32.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: write_mask)
  end

  pub def from_ptr(ptr: RawPtr) -> HwMmioReg32
    HwMmioReg32.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: 0xFFFFFFFF_u32)
  end

  pub def from_ptr_masked(ptr: RawPtr, write_mask: UInt32) -> HwMmioReg32
    HwMmioReg32.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr
  pub def aligned? -> Bool = @use_ptr || aligned_u32?(@addr)

  pub def read_raw -> UInt32
    if @use_ptr
      Mem.volatile_read_u32(@ptr)
    else
      Mem.volatile_read_u32(@addr)
    end
  end

  pub def read -> UInt32
    read_raw
  end

  pub def write_raw!(val: UInt32)
    if @use_ptr
      Mem.volatile_write_u32(@ptr, val)
    else
      Mem.volatile_write_u32(@addr, val)
    end
  end

  pub def write!(val: UInt32)
    out = if @write_mask == 0xFFFFFFFF_u32
      val
    else
      cur = read_raw
      preserved = cur & (@write_mask ^ 0xFFFFFFFF_u32)
      preserved | (val & @write_mask)
    end
    write_raw!(out)
  end

  pub def read_field(lsb: UInt32, width: UInt32) -> UInt32
    extract32(read_raw, lsb, width)
  end

  pub def write_field!(lsb: UInt32, width: UInt32, val: UInt32)
    cur = read_raw
    next_val = insert32(cur, lsb, width, val)
    preserved = cur & (@write_mask ^ 0xFFFFFFFF_u32)
    write_raw!(preserved | (next_val & @write_mask))
  end

  pub def set_bits!(mask: UInt32)
    cur = read_raw
    write_raw!(set_bits32(cur, mask & @write_mask))
  end

  pub def clear_bits!(mask: UInt32)
    cur = read_raw
    write_raw!(clear_bits32(cur, mask & @write_mask))
  end

  pub def toggle_bits!(mask: UInt32)
    cur = read_raw
    write_raw!(toggle_bits32(cur, mask & @write_mask))
  end

  pub def test_bit?(bit: UInt32) -> Bool
    test_bit32?(read_raw, bit)
  end
end

pub struct HwMmioReg64
  ptr: RawPtr
  addr: UInt64
  use_ptr: Bool
  write_mask: UInt64
end

impl HwMmioReg64
  pub def at(addr: UInt64) -> HwMmioReg64
    HwMmioReg64.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: 0xFFFFFFFFFFFFFFFF_u64)
  end

  pub def with_mask(addr: UInt64, write_mask: UInt64) -> HwMmioReg64
    HwMmioReg64.new(ptr: Ffi.null, addr: addr, use_ptr: false, write_mask: write_mask)
  end

  pub def from_ptr(ptr: RawPtr) -> HwMmioReg64
    HwMmioReg64.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: 0xFFFFFFFFFFFFFFFF_u64)
  end

  pub def from_ptr_masked(ptr: RawPtr, write_mask: UInt64) -> HwMmioReg64
    HwMmioReg64.new(ptr: ptr, addr: 0_u64, use_ptr: true, write_mask: write_mask)
  end

  pub def address -> UInt64 = @addr
  pub def aligned? -> Bool = @use_ptr || aligned_u64?(@addr)

  pub def read_raw -> UInt64
    if @use_ptr
      Mem.volatile_read_u64(@ptr)
    else
      Mem.volatile_read_u64(@addr)
    end
  end

  pub def read -> UInt64
    read_raw
  end

  pub def write_raw!(val: UInt64)
    if @use_ptr
      Mem.volatile_write_u64(@ptr, val)
    else
      Mem.volatile_write_u64(@addr, val)
    end
  end

  pub def write!(val: UInt64)
    out = if @write_mask == 0xFFFFFFFFFFFFFFFF_u64
      val
    else
      cur = read_raw
      preserved = cur & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
      preserved | (val & @write_mask)
    end
    write_raw!(out)
  end

  pub def read_field(lsb: UInt64, width: UInt64) -> UInt64
    extract64(read_raw, lsb, width)
  end

  pub def write_field!(lsb: UInt64, width: UInt64, val: UInt64)
    cur = read_raw
    next_val = insert64(cur, lsb, width, val)
    preserved = cur & (@write_mask ^ 0xFFFFFFFFFFFFFFFF_u64)
    write_raw!(preserved | (next_val & @write_mask))
  end

  pub def set_bits!(mask: UInt64)
    cur = read_raw
    write_raw!(set_bits64(cur, mask & @write_mask))
  end

  pub def clear_bits!(mask: UInt64)
    cur = read_raw
    write_raw!(clear_bits64(cur, mask & @write_mask))
  end

  pub def toggle_bits!(mask: UInt64)
    cur = read_raw
    write_raw!(toggle_bits64(cur, mask & @write_mask))
  end

  pub def test_bit?(bit: UInt64) -> Bool
    test_bit64?(read_raw, bit)
  end
end
