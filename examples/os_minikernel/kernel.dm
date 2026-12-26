# Demantoid Bare-Metal 64-Bit x86_64 Mini-Kernel
# Boots directly in QEMU (`qemu-system-x86_64 -kernel kernel.elf -nographic -device isa-debug-exit,iobase=0xf4,iosize=0x04`)
# Showcases: `freestanding`, `global_asm`, inline `asm` in `trusted`, `#[entry]`, `#[panic_handler]`,
# `#[alloc]`/`#[free]`, `static mut`, `#[repr(C, packed)]`, `bitfield struct`, and `verified total def`.

module DemantoidMiniKernel
freestanding

# ============================================================================
# 1. PVH ELF64 -> 64-Bit Long Mode Boot Trampoline (32-bit entry -> `_start`)
# ============================================================================

global_asm(
  ".section .note.Xen, \"a\", @note\n.align 4\n.long 4\n.long 4\n.long 18\n.asciz \"Xen\"\n.align 4\n.long _boot32\n.section .bss.boot, \"aw\", @nobits\n.align 4096\nboot_pml4: .skip 4096\nboot_pdpt: .skip 4096\nboot_pd: .skip 4096\n.align 16\nboot_stack_bottom: .skip 16384\nboot_stack_top:\n.section .rodata\n.align 8\nboot_gdt:\n.quad 0\n.quad 0x00AF9A000000FFFF\n.quad 0x00AF92000000FFFF\nboot_gdt_desc:\n.word 23\n.quad boot_gdt\n.section .text.boot, \"ax\"\n.code32\n.global _boot32\n_boot32:\n  cli\n  movl $boot_pdpt, %eax\n  orl $3, %eax\n  movl %eax, boot_pml4\n  movl $boot_pd, %eax\n  orl $3, %eax\n  movl %eax, boot_pdpt\n  movl $0x83, boot_pd\n  movl $0x200083, boot_pd+8\n  movl %cr4, %eax\n  orl $0x20, %eax\n  movl %eax, %cr4\n  movl $boot_pml4, %eax\n  movl %eax, %cr3\n  movl $0xC0000080, %ecx\n  rdmsr\n  orl $0x100, %eax\n  wrmsr\n  movl %cr0, %eax\n  orl $0x80000001, %eax\n  movl %eax, %cr0\n  lgdt boot_gdt_desc\n  ljmp $8, $_boot64\n.code64\n_boot64:\n  movw $16, %ax\n  movw %ax, %ds\n  movw %ax, %es\n  movw %ax, %ss\n  movq $boot_stack_top, %rsp\n  call _start\n1:\n  hlt\n  jmp 1b\n",
  reason: "PVH 32-bit boot trampoline: identity-maps first 4 MiB, enables 64-bit Long Mode, and calls Demantoid `_start`"
)

# ============================================================================
# 2. Hardware Layouts: `#[repr(C, packed)]` GDTR & `bitfield struct` PageEntry
# ============================================================================

#[repr(C, packed)]
pub struct Gdtr
  limit: UInt16
  base: UInt64
end

#[repr(u64)]
pub bitfield struct PageEntry
  present:  1
  writable: 1
  user:     1
  _res:     9
  frame:    40
  _avail:   11
  no_exec:  1
end

# ============================================================================
# 3. Formally Verified Bump Allocator (`verified total def`) + `#[alloc]`/`#[free]`
# ============================================================================

pub const HEAP_CAP: UInt64 = 65536_u64

#[section(".bss")]
#[align(16)]
static mut KERNEL_HEAP: FixedArray[UInt8, 65536]

static mut HEAP_CURSOR: UInt64 = 0_u64

pub verified total def bump_align_up(pos: UInt64, align: UInt64) -> res: UInt64
  requires align == 1 || align == 2 || align == 4 || align == 8 || align == 16
  requires pos <= 65536
  ensures  res >= pos && res < pos + align && (res % align) == 0

  rem = pos % align
  if rem == 0
    pos
  else
    pos + (align - rem)
  end
end

#[alloc]
def kernel_alloc(size: UInt64, align: UInt64) -> RawPtr
  eff_align = if align <= 1_u64
    1_u64
  elsif align <= 2_u64
    2_u64
  elsif align <= 4_u64
    4_u64
  elsif align <= 8_u64
    8_u64
  else
    16_u64
  end
  trusted(reason: "Bump-allocate aligned slice from static KERNEL_HEAP buffer") do
    cur = HEAP_CURSOR
    return Ffi.null if cur > HEAP_CAP
    aligned = bump_align_up(cur, eff_align)
    return Ffi.null if size > HEAP_CAP || aligned > HEAP_CAP - size
    HEAP_CURSOR = aligned + size
    base = Mem.addr_of(KERNEL_HEAP)
    Ffi.ptr_add(base, aligned)
  end
end

#[free]
def kernel_free(ptr: RawPtr, size: UInt64, align: UInt64)
  # Bump allocator: frees are a no-op during early boot
end

# ============================================================================
# 4. COM1 Serial Driver (0x3F8) & QEMU Exit via Trusted Inline `asm`
# ============================================================================

pub const COM1_DATA: UInt16 = 0x3F8_u16
pub const COM1_LSR: UInt16 = 0x3FD_u16
pub const QEMU_DEBUG_EXIT: UInt16 = 0xF4_u16

def outb(port: UInt16, val: UInt8)
  trusted(reason: "Write single byte to x86 I/O port") do
    asm("out dx, al", in("dx") p: port, in("al") v: val)
  end
end

def inb(port: UInt16) -> UInt8
  trusted(reason: "Read single byte from x86 I/O port") do
    asm("in al, dx", in("dx") p: port, out("al") res: UInt8)
  end
end

def serial_write_byte(b: UInt8)
  while (inb(COM1_LSR) & 0x20_u8) == 0_u8
    Cpu.spin_hint
  end
  outb(COM1_DATA, b)
end

def serial_write(s: StrView)
  mut i: UInt64 = 0_u64
  n = s.size
  while i < n
    serial_write_byte(s.byte_at(i))
    i += 1_u64
  end
end

def qemu_exit(code: UInt8) -> Never
  outb(QEMU_DEBUG_EXIT, code)
  while true
    trusted(reason: "Halt CPU after signaling QEMU exit") do
      asm("hlt")
    end
  end
end

# ============================================================================
# 5. Kernel Entry Point (`#[entry]`) & Panic Handler (`#[panic_handler]`)
# ============================================================================

#[panic_handler]
def on_panic(msg: StrView, file: StrView, line: Int32) -> Never
  serial_write("KERNEL PANIC: ")
  serial_write(msg)
  serial_write("\n")
  qemu_exit(1_u8)
end

#[entry]
pub def kernel_entry -> Never
  serial_write("Demantoid Kernel booted!")

  # 1. Verify bitfield struct PageEntry
  pte = PageEntry.zero.with_present(true).with_writable(true).with_frame(0x100_u64)
  if pte.present && pte.writable && !pte.user && pte.frame == 0x100_u64
    serial_write(" pte=ok")
  else
    serial_write(" pte=FAIL")
  end

  # 2. Verify #[repr(C, packed)] Gdtr exact size (10 bytes, no padding)
  if Mem.size_of[Gdtr]() == 10_u64
    serial_write(" gdtr=10")
  else
    serial_write(" gdtr=FAIL")
  end

  # 3. Verify freestanding #[alloc] + volatile memory write/read
  buf = kernel_alloc(64_u64, 16_u64)
  if !Ffi.null?(buf)
    Mem.volatile_write_u64(buf, 0xCAFEBABE_u64)
    if Mem.volatile_read_u64(buf) == 0xCAFEBABE_u64
      serial_write(" heap=ok")
    else
      serial_write(" heap=FAIL")
    end
  else
    serial_write(" heap=NULL")
  end

  serial_write("\n")
  qemu_exit(0_u8)
end
