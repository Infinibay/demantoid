/* Linker script for the 64-bit Demantoid Bare-Metal Mini-Kernel (QEMU x86_64 PVH) */
ENTRY(_boot32)

PHDRS {
  text PT_LOAD FLAGS(5);   /* R + X */
  data PT_LOAD FLAGS(6);   /* R + W */
  note PT_NOTE FLAGS(4);   /* R */
}

SECTIONS {
  . = 0x100000;

  .text : ALIGN(4096) {
    *(.text.boot)
    *(.text .text.*)
  } :text

  .rodata : ALIGN(4096) {
    *(.rodata .rodata.*)
  } :text

  .note.Xen : ALIGN(4) {
    *(.note.Xen)
  } :text :note

  .data : ALIGN(4096) {
    *(.data .data.*)
  } :data

  .bss : ALIGN(4096) {
    __bss_start = .;
    *(.bss.boot)
    *(.bss.stack)
    *(.bss .bss.*)
    *(COMMON)
    __bss_end = .;
  } :data

  __kernel_end = .;

  /DISCARD/ : {
    *(.eh_frame*)
    *(.comment)
  }
}
