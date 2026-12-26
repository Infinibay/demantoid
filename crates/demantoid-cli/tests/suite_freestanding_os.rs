//! End-to-end tests for Demantoid bare-metal & OS development (`freestanding` mode,
//! bare-metal `*-none` targets, kernel hooks, `static`, `packed`/`bitfield`, `asm`, and QEMU boot).

use std::path::PathBuf;

use demantoid_codegen_llvm::{
    compile_to_native_full, emit_llvm_ir, CodegenOptions, EmitTargets, OptLevel, TargetSpec,
};
use demantoid_typeck::{check_str, check_str_with_cfg};

#[test]
fn phase1_freestanding_directive_implies_no_alloc_and_cfg_flag() {
    let src = r#"
module BareMetalTest
freestanding

#[cfg(freestanding)]
pub def is_kernel_mode -> Int64 = 1

#[cfg(not(freestanding))]
pub def is_kernel_mode -> Int64 = 0

pub def halt_loop -> Never
  while true
  end
end

pub def add_u64(a: UInt64, b: UInt64) -> UInt64
  a + b
end
"#;
    let checked = check_str(src).expect("freestanding module must typecheck");
    assert!(checked.freestanding, "checked.freestanding must be true");
    assert!(checked.no_alloc, "freestanding must imply no_alloc");

    let target = TargetSpec::parse("x86_64-none").expect("x86_64-none must parse");
    assert_eq!(target.triple(), "x86_64-unknown-none-elf");
    assert!(target.is_bare_metal());
    assert!(!target.supports_native_host_link());

    let opts = CodegenOptions::for_target(OptLevel::O2, target);
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        !ir.contains("define i32 @main("),
        "freestanding IR must not emit hosted C main wrapper"
    );
    assert!(
        !ir.contains("call void @dm_rt_init_args"),
        "freestanding IR must not call dm_rt_init_args"
    );
    assert!(
        ir.contains("noredzone"),
        "x86_64 freestanding IR must set noredzone"
    );
    assert!(
        ir.contains("define weak ptr @memcpy(")
            && ir.contains("define weak ptr @memset(")
            && ir.contains("define weak ptr @memmove(")
            && ir.contains("define weak i32 @memcmp("),
        "freestanding IR must emit weak memcpy/memset/memmove/memcmp builtins"
    );
}

#[test]
fn phase1_freestanding_rejects_heap_allocation_without_alloc_hooks() {
    let src = r#"
module BadKernel
freestanding

def bad -> Int64
  xs = [1, 2, 3]
  xs.size.to_i64
end
"#;
    let errs = check_str(src).expect_err("heap allocation must be rejected in freestanding without alloc hooks");
    assert!(
        errs.iter().any(|e| e.message.contains("no_alloc")),
        "expected no_alloc diagnostic, got: {errs:?}"
    );
}

#[test]
fn phase1_never_type_coerces_to_any_expected_type() {
    let src = r#"
module NeverTest
freestanding

def abort_forever -> Never
  while true
  end
end

def check_val(x: Int64) -> Int64
  if x < 0
    abort_forever
  else
    x + 1
  end
end
"#;
    let checked = check_str(src).expect("Never must coerce to Int64 in if branch");
    assert!(checked.freestanding);
}

#[test]
fn phase1_bare_metal_targets_parse_and_compile_to_elf_object() {
    let src = r#"
module KernelObj
freestanding

pub def sum4(a: UInt64, b: UInt64, c: UInt64, d: UInt64) -> UInt64
  a + b + c + d
end
"#;
    for (name, expected_triple) in [
        ("x86_64-none", "x86_64-unknown-none-elf"),
        ("aarch64-none", "aarch64-unknown-none-elf"),
        ("riscv64-none", "riscv64-unknown-none-elf"),
    ] {
        let target = TargetSpec::parse(name).unwrap_or_else(|| panic!("target {name} must parse"));
        assert_eq!(target.triple(), expected_triple);
        assert!(target.is_bare_metal());

        let cfg = target.cfg_context(true);
        let checked = check_str_with_cfg(src, &cfg).expect("freestanding module must check");

        let out_obj = std::env::temp_dir().join(format!("dm_phase1_{name}.o"));
        let _ = std::fs::remove_file(&out_obj);

        let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
        opts.freestanding = true;
        let emit = EmitTargets {
            output_path: &out_obj,
            ..Default::default()
        };
        compile_to_native_full(&checked, &opts, &PathBuf::new(), &emit)
            .unwrap_or_else(|e| panic!("failed to emit freestanding object for {name}: {e:?}"));

        let bytes = std::fs::read(&out_obj).expect("object file must exist");
        assert!(
            bytes.starts_with(b"\x7fELF"),
            "{name} output must be a valid ELF object"
        );
        let _ = std::fs::remove_file(&out_obj);
    }
}

#[test]
fn phase2_kernel_hooks_ir_and_linker_script_elf() {
    let src = r#"
module KernelHooks
freestanding

#[entry]
#[section(".text.boot")]
pub def kernel_entry -> Never
  kmain(42_u64)
  while true
  end
end

#[export("kmain")]
pub def kmain(magic: UInt64) -> UInt64
  magic + 1_u64
end

#[panic_handler]
def on_panic(msg: StrView, file: StrView, line: Int32) -> Never
  while true
  end
end

#[alloc]
def kalloc(size: UInt64, align: UInt64) -> RawPtr
  Ffi.null
end

#[free]
def kfree(ptr: RawPtr, size: UInt64, align: UInt64)
end

#[oom_handler]
def on_oom(size: UInt64, align: UInt64) -> Never
  while true
  end
end

#[interrupt]
def on_timer(frame_ptr: RawPtr)
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(src, &cfg).expect("kernel hooks must typecheck");
    assert!(checked.freestanding);
    assert!(checked.has_alloc_hooks);
    assert!(
        !checked.no_alloc,
        "defining #[alloc] + #[free] in freestanding must progressively unlock heap"
    );

    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        ir.contains("define void @_start()") && ir.contains("section \".text.boot\""),
        "#[entry] + #[section] must emit @_start in .text.boot:\n{ir}"
    );
    assert!(
        ir.contains("define ") && ir.contains("@kmain("),
        "#[export(\"kmain\")] must emit unmangled @kmain"
    );
    assert!(
        ir.contains("define x86_intrcc void @"),
        "#[interrupt] on x86_64 must use x86_intrcc calling convention"
    );
    assert!(
        ir.contains("define internal void @dm_rt_panic_at(")
            && ir.contains("define internal ptr @dm_kernel_alloc(")
            && ir.contains("define internal void @dm_kernel_free(")
            && ir.contains("define internal ptr @dm_kernel_realloc("),
        "freestanding panic and alloc bridges must be emitted"
    );

    // Link a real bare-metal ELF using ld.lld + linker script!
    let ld_script = std::env::temp_dir().join("dm_phase2_kernel.ld");
    let out_elf = std::env::temp_dir().join("dm_phase2_kernel.elf");
    let _ = std::fs::remove_file(&out_elf);
    std::fs::write(
        &ld_script,
        r#"
ENTRY(_start)
SECTIONS {
  . = 0x100000;
  .text : { *(.text.boot) *(.text*) }
  .rodata : { *(.rodata*) }
  .data : { *(.data*) }
  .bss : { *(.bss*) }
}
"#,
    )
    .unwrap();

    opts.linker_script = Some(ld_script.clone());
    let emit = EmitTargets {
        output_path: &out_elf,
        ..Default::default()
    };
    compile_to_native_full(&checked, &opts, &PathBuf::new(), &emit)
        .expect("freestanding ELF link with ld.lld must succeed");

    let elf_bytes = std::fs::read(&out_elf).expect("linked ELF must exist");
    assert!(elf_bytes.starts_with(b"\x7fELF"), "output must be a valid ELF");
    let _ = std::fs::remove_file(&ld_script);
    let _ = std::fs::remove_file(&out_elf);
}

#[test]
fn phase2_alloc_hook_body_enforces_implicit_no_alloc_anti_recursion() {
    let src = r#"
module BadAllocBody
freestanding

#[alloc]
def kalloc(size: UInt64, align: UInt64) -> RawPtr
  _oops = [1, 2, 3]
  Ffi.null
end

#[free]
def kfree(ptr: RawPtr, size: UInt64, align: UInt64)
end
"#;
    let errs = check_str(src).expect_err("heap allocation inside #[alloc] body must be rejected");
    assert!(
        errs.iter().any(|e| e.message.contains("no_alloc")),
        "expected no_alloc error inside #[alloc], got: {errs:?}"
    );
}

#[test]
fn phase2_negative_hook_validation_errors() {
    // 1. #[alloc] without #[free]
    let missing_free = r#"
module M1
freestanding
#[alloc]
def kalloc(size: UInt64, align: UInt64) -> RawPtr = Ffi.null
"#;
    let errs = check_str(missing_free).expect_err("missing #[free] must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0001")));

    // 2. #[realloc] without #[alloc]/#[free]
    let orphan_realloc = r#"
module M2
freestanding
#[realloc]
def krealloc(p: RawPtr, o: UInt64, n: UInt64, a: UInt64) -> RawPtr = Ffi.null
"#;
    let errs = check_str(orphan_realloc).expect_err("orphan #[realloc] must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0002")));

    // 3. Duplicate #[panic_handler]
    let dup_panic = r#"
module M3
freestanding
#[panic_handler]
def p1(m: StrView, f: StrView, l: Int32) -> Never
  while true
  end
end
#[panic_handler]
def p2(m: StrView, f: StrView, l: Int32) -> Never
  while true
  end
end
"#;
    let errs = check_str(dup_panic).expect_err("duplicate #[panic_handler] must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0003")));

    // 4. Wrong signature on #[panic_handler]
    let bad_sig = r#"
module M4
freestanding
#[panic_handler]
def p1(x: Int64) -> Int64 = x
"#;
    let errs = check_str(bad_sig).expect_err("wrong #[panic_handler] signature must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0005")));
}

#[test]
fn phase3_statics_and_linker_symbols_compile_and_link_elf() {
    let src = r#"
module KernelStatics
freestanding

pub static KERNEL_MAGIC: UInt64 = 0xDEADBEEF_u64

#[section(".bss.stack")]
#[align(16)]
static mut BOOT_STACK: FixedArray[UInt8, 4096]

static mut HEAP_POS: UInt64 = 0_u64

#[entry]
pub def kernel_entry -> Never
  bss_start = Mem.linker_symbol("__bss_start")
  bss_end = Mem.linker_symbol("__bss_end")
  trusted(reason: "Initialize bump allocator cursor from linker symbols during early boot") do
    HEAP_POS = bss_end
    _cur = HEAP_POS + KERNEL_MAGIC + bss_start
    _stack_ptr = Mem.addr_of(BOOT_STACK)
  end
  while true
  end
end

#[panic_handler]
def on_panic(msg: StrView, file: StrView, line: Int32) -> Never
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(src, &cfg).expect("statics and linker symbols must typecheck");

    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        ir.contains("@dm_static_KERNEL_MAGIC = constant i64"),
        "immutable static must emit LLVM constant global:\n{ir}"
    );
    assert!(
        ir.contains("@dm_static_BOOT_STACK = global [4096 x i8] zeroinitializer, section \".bss.stack\", align 16"),
        "zero-init static mut with section/align must emit expected global:\n{ir}"
    );
    assert!(
        ir.contains("@__bss_start = external global i8")
            && ir.contains("@__bss_end = external global i8"),
        "Mem.linker_symbol must declare external globals"
    );

    let ld_script = std::env::temp_dir().join("dm_phase3_statics.ld");
    let out_elf = std::env::temp_dir().join("dm_phase3_statics.elf");
    let _ = std::fs::remove_file(&out_elf);
    std::fs::write(
        &ld_script,
        r#"
ENTRY(_start)
SECTIONS {
  . = 0x100000;
  .text : { *(.text*) }
  .rodata : { *(.rodata*) }
  .data : { *(.data*) }
  .bss : {
    __bss_start = .;
    *(.bss.stack)
    *(.bss*)
    __bss_end = .;
  }
}
"#,
    )
    .unwrap();
    opts.linker_script = Some(ld_script.clone());
    let emit = EmitTargets {
        output_path: &out_elf,
        ..Default::default()
    };
    compile_to_native_full(&checked, &opts, &PathBuf::new(), &emit)
        .expect("freestanding ELF with statics + linker symbols must link cleanly");

    let bytes = std::fs::read(&out_elf).unwrap();
    assert!(bytes.starts_with(b"\x7fELF"));
    let _ = std::fs::remove_file(&ld_script);
    let _ = std::fs::remove_file(&out_elf);
}

#[test]
fn phase3_negative_static_mut_requires_trusted_and_immutable_static_rejects_write() {
    let untrusted_read = r#"
module BadStatic1
freestanding
static mut COUNTER: UInt64 = 0_u64
def read_counter -> UInt64 = COUNTER
"#;
    let errs = check_str(untrusted_read).expect_err("reading static mut outside trusted must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0006")));

    let untrusted_write = r#"
module BadStatic2
freestanding
static mut COUNTER: UInt64 = 0_u64
def bump
  COUNTER = 1_u64
end
"#;
    let errs = check_str(untrusted_write).expect_err("writing static mut outside trusted must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0006")));

    let write_imm = r#"
module BadStatic3
freestanding
static MAGIC: UInt64 = 1_u64
def mutate
  MAGIC = 2_u64
end
"#;
    let errs = check_str(write_imm).expect_err("writing immutable static must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0007")));
}

#[test]
fn phase4_repr_packed_and_bitfield_struct_ir_and_runtime_values() {
    let src = r#"
module HardwareLayouts
freestanding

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

#[export("make_pte")]
pub def make_pte(frame_idx: UInt64) -> UInt64
  pte = PageEntry.zero.with_present(true).with_writable(true).with_frame(frame_idx)
  pte.set_no_exec!(true)
  pte.raw
end

#[export("gdtr_size")]
pub def gdtr_size -> UInt64
  Mem.size_of[Gdtr]()
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(src, &cfg).expect("packed and bitfield structs must check");

    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        ir.contains("%struct.Gdtr = type <{ i16, i64 }>"),
        "#[repr(C, packed)] must emit packed LLVM struct <{{ ... }}>:\n{ir}"
    );
    assert!(
        ir.contains("ret i64 10") || ir.contains("i64 10"),
        "Gdtr packed size must be 10 bytes (2 + 8, no padding)"
    );

    // Also verify bitfield struct runtime bit exactness on host!
    let host_src = r#"
module BitfieldHostTest

#[repr(C, packed)]
struct Gdtr
  limit: UInt16
  base: UInt64
end

#[repr(u64)]
bitfield struct PageEntry
  present:  1
  writable: 1
  user:     1
  _res:     9
  frame:    40
  _avail:   11
  no_exec:  1
end

def main -> Int64
  return 7 if Mem.size_of[Gdtr]() != 10_u64
  return 8 if Mem.align_of[Gdtr]() != 1_u64
  pte = PageEntry.zero.with_present(true).with_writable(true).with_frame(0x12345_u64)
  pte.set_no_exec!(true)
  return 1 if !pte.present
  return 2 if !pte.writable
  return 3 if pte.user
  return 4 if pte.frame != 0x12345_u64
  return 5 if !pte.no_exec
  expected = 1_u64 | 2_u64 | (0x12345_u64 << 12_u64) | (1_u64 << 63_u64)
  return 6 if pte.raw != expected
  0
end
"#;
    let host_checked = check_str(host_src).expect("bitfield host test must check");
    let host_opts = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());
    let rt = demantoid_codegen_llvm::resolve_rust_runtime_lib(None).expect("rt lib");
    let exe = std::env::temp_dir().join("dm_phase4_bitfield_test");
    let _ = std::fs::remove_file(&exe);
    let emit = EmitTargets {
        output_path: &exe,
        ..Default::default()
    };
    compile_to_native_full(&host_checked, &host_opts, &rt, &emit).expect("host compile must pass");
    let status = std::process::Command::new(&exe).status().expect("run");
    let _ = std::fs::remove_file(&exe);
    assert!(status.success(), "bitfield runtime assertions failed with {status}");
}

#[test]
fn phase4_negative_bitfield_overflow_rejected() {
    let bad = r#"
module BadBitfield
#[repr(u8)]
bitfield struct TooWide
  a: 5
  b: 4
end
"#;
    let errs = demantoid_parser::parse_str(bad).expect_err("bitfield > 8 bits in u8 must fail");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0009")));
}

#[test]
fn phase5_inline_asm_and_global_asm_codegen_audit_and_host_exec() {
    let src = r#"
module KernelAsm
freestanding

global_asm(".section .note.dm, \"\"\n.ascii \"DM\"", reason: "Emit custom ELF note section")

pub def outb(port: UInt16, val: UInt8)
  trusted(reason: "Write byte to x86 I/O port") do
    asm("out dx, al", in("dx") p: port, in("al") v: val)
  end
end

pub def inb(port: UInt16) -> UInt8
  trusted(reason: "Read byte from x86 I/O port") do
    asm("in al, dx", in("dx") p: port, out("al") res: UInt8)
  end
end

pub def load_cr3!(phys: UInt64)
  trusted(reason: "Load page table root into CR3") do
    asm("mov cr3, {addr}", in(reg) addr: phys, clobbers: [:memory])
  end
end

#[entry]
pub def kernel_entry -> Never
  outb(0x3F8_u16, 65_u8)
  _st = inb(0x3FD_u16)
  load_cr3!(0x1000_u64)
  while true
    trusted(reason: "Halt CPU waiting for interrupt") do
      asm("hlt")
    end
  end
end

#[panic_handler]
def on_panic(msg: StrView, file: StrView, line: Int32) -> Never
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(src, &cfg).expect("inline asm & global_asm must typecheck");

    // Audit must record `global_asm` and `trusted_block` entries!
    let audit = demantoid_verify::audit_program(&checked);
    assert!(
        audit.entries.iter().any(|e| e.kind == "global_asm"),
        "dm audit must report global_asm in TCB"
    );

    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        ir.contains("module asm "),
        "global_asm must emit LLVM module asm"
    );
    assert!(
        ir.contains("asm sideeffect inteldialect \"out dx, al\", \"{dx},{al}\""),
        "outb inline asm must emit expected LLVM IR:\n{ir}"
    );
    assert!(
        ir.contains("asm sideeffect inteldialect \"in al, dx\", \"={al},{dx}\""),
        "inb inline asm must emit expected LLVM IR:\n{ir}"
    );
    assert!(
        ir.contains("asm sideeffect inteldialect \"mov cr3, $0\", \"r,~{memory}\""),
        "load_cr3 inline asm must emit expected LLVM IR:\n{ir}"
    );

    // Compile to real x86_64-none ELF object via opt + llc!
    let out_obj = std::env::temp_dir().join("dm_phase5_asm.o");
    let _ = std::fs::remove_file(&out_obj);
    let emit = EmitTargets {
        output_path: &out_obj,
        ..Default::default()
    };
    compile_to_native_full(&checked, &opts, &PathBuf::new(), &emit)
        .expect("x86_64-none object with inline & global asm must compile");
    let bytes = std::fs::read(&out_obj).unwrap();
    assert!(bytes.starts_with(b"\x7fELF"));
    let _ = std::fs::remove_file(&out_obj);

    // Also test real host execution of inline asm with input + output register!
    let host_asm = r#"
module HostAsmExec

def double_via_asm(x: UInt64) -> UInt64
  trusted(reason: "Test x86_64 inline asm register I/O") do
    asm("lea {res}, [{v} + {v}]", in(reg) v: x, out(reg) res: UInt64)
  end
end

def main -> Int64
  r = double_via_asm(21_u64)
  return 1 if r != 42_u64
  0
end
"#;
    let hchecked = check_str(host_asm).expect("host asm test must check");
    let hopts = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());
    let rt = demantoid_codegen_llvm::resolve_rust_runtime_lib(None).expect("rt");
    let exe = std::env::temp_dir().join("dm_phase5_host_asm");
    let _ = std::fs::remove_file(&exe);
    let hemit = EmitTargets {
        output_path: &exe,
        ..Default::default()
    };
    compile_to_native_full(&hchecked, &hopts, &rt, &hemit).expect("host asm compile");
    let status = std::process::Command::new(&exe).status().expect("run");
    let _ = std::fs::remove_file(&exe);
    assert!(status.success(), "host inline asm execution failed: {status}");
}

#[test]
fn phase5_negative_inline_asm_outside_trusted_rejected() {
    let bad = r#"
module BadAsm
freestanding
def oops
  asm("hlt")
end
"#;
    let errs = check_str(bad).expect_err("asm outside trusted must be rejected");
    assert!(errs.iter().any(|e| e.code.as_deref() == Some("K0010")));
}

#[test]
fn phase6_minikernel_verify_audit_build_and_qemu_boot() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kernel_dm = root.join("examples/os_minikernel/kernel.dm");
    let kernel_ld = root.join("examples/os_minikernel/kernel.ld");

    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = demantoid_typeck::load_and_check_with_cfg(&kernel_dm, Some(&root.join("std")), &cfg)
        .expect("examples/os_minikernel/kernel.dm must typecheck");
    assert!(checked.freestanding);
    assert!(checked.has_alloc_hooks);

    // 1. Formal verification of bump allocator alignment invariants
    let vres = demantoid_verify::verify_program(&checked, &demantoid_verify::VerifyOptions::default())
        .expect("minikernel verified contracts must pass");
    assert!(vres.theorems_proved >= 4, "expected >= 4 proved theorems");

    // 2. TCB audit
    let audit = demantoid_verify::audit_program(&checked);
    assert!(audit.entries.iter().any(|e| e.kind == "global_asm"));

    // 3. Build bare-metal ELF with ld.lld + kernel.ld
    let out_elf = std::env::temp_dir().join("dm_phase6_minikernel.elf");
    let _ = std::fs::remove_file(&out_elf);
    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    opts.linker_script = Some(kernel_ld);
    let emit = EmitTargets {
        output_path: &out_elf,
        ..Default::default()
    };
    compile_to_native_full(&checked, &opts, &PathBuf::new(), &emit)
        .expect("minikernel ELF build must succeed");

    // 4. Boot in QEMU x86_64 if available on PATH and assert COM1 serial output!
    if std::process::Command::new("qemu-system-x86_64")
        .arg("--version")
        .output()
        .is_ok()
    {
        let serial_out = std::env::temp_dir().join("dm_phase6_serial.out");
        let _ = std::fs::remove_file(&serial_out);
        let status = std::process::Command::new("timeout")
            .args([
                "5",
                "qemu-system-x86_64",
                "-machine",
                "pc",
                "-accel",
                "tcg",
                "-kernel",
            ])
            .arg(&out_elf)
            .args([
                "-display",
                "none",
                "-serial",
                &format!("file:{}", serial_out.display()),
                "-monitor",
                "none",
                "-no-reboot",
                "-device",
                "isa-debug-exit,iobase=0xf4,iosize=0x04",
            ])
            .status()
            .expect("failed to launch qemu-system-x86_64");

        let serial = std::fs::read_to_string(&serial_out).unwrap_or_default();
        let _ = std::fs::remove_file(&serial_out);
        let _ = std::fs::remove_file(&out_elf);

        // isa-debug-exit exits with (0 << 1) | 1 == 1 on clean shutdown
        assert_eq!(status.code(), Some(1), "unexpected QEMU exit status: {status}; serial: {serial:?}");
        assert!(
            serial.contains("Demantoid Kernel booted! pte=ok gdtr=10 heap=ok"),
            "unexpected kernel serial output: {serial:?}"
        );
    } else {
        let _ = std::fs::remove_file(&out_elf);
    }
}

#[test]
fn review_fixes_packed_align1_mut_reject_static_compound_ffi_alloc_and_att_dollar_escape() {
    // 1. Packed struct field load/store uses `align 1`, and `mut g.base` is rejected with K0008
    let packed_src = r#"
module PackedAlignTest
freestanding

#[repr(C, packed)]
struct Gdtr
  limit: UInt16
  base: UInt64
end

#[export("read_base")]
pub def read_base(lim: UInt16, addr: UInt64) -> UInt64
  g = Gdtr.new(limit: lim, base: addr)
  g.base
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(packed_src, &cfg).expect("packed read_base must check");
    let mut opts = CodegenOptions::for_target(OptLevel::O0, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR emission must succeed");
    assert!(
        ir.contains("store i64 ") && ir.contains(", align 1") && ir.contains("load i64, ptr "),
        "packed field load/store must emit align 1:\n{ir}"
    );

    let bad_packed_mut = r#"
module BadPackedMut
#[repr(C, packed)]
struct Gdtr
  limit: UInt16
  base: UInt64
end
def bump(mut x: UInt64)
  x += 1_u64
end
def bad
  g = Gdtr.new(limit: 23_u16, base: 0x1000_u64)
  bump(mut g.base)
end
"#;
    let errs = check_str(bad_packed_mut).expect_err("mut borrow of packed field must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("K0008")),
        "expected K0008, got: {errs:?}"
    );

    // 2. Compound assign on immutable `static` rejected with K0007
    let bad_static_compound = r#"
module BadStaticCompound
freestanding
static MAGIC: UInt64 = 1_u64
def oops
  MAGIC += 1_u64
end
"#;
    let errs = check_str(bad_static_compound).expect_err("compound assign on immutable static must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("K0007")),
        "expected K0007, got: {errs:?}"
    );

    // 3. 32-bit bare-metal target (`i686-unknown-none-elf`) + `Ffi.alloc`/`Ffi.free` routing to `@dm_kernel_alloc`
    let fs32_src = r#"
module Fs32Test
freestanding

#[panic_handler]
def on_panic(m: StrView, f: StrView, l: Int32) -> Never
  while true
  end
end

#[alloc]
def kalloc(sz: UInt64, align: UInt64) -> RawPtr = Ffi.null

#[free]
def kfree(p: RawPtr, sz: UInt64, align: UInt64)
end

#[export("alloc_test")]
pub def alloc_test -> RawPtr
  p = Ffi.alloc(64_u64)
  Ffi.free(p)
  p
end
"#;
    let t32 = TargetSpec::parse("i686-unknown-none-elf").expect("i686-unknown-none-elf must parse");
    let cfg32 = t32.cfg_context(true);
    let checked32 = check_str_with_cfg(fs32_src, &cfg32).expect("32-bit freestanding must check");
    let mut opts32 = CodegenOptions::for_target(OptLevel::O2, t32);
    opts32.freestanding = true;
    let ir32 = emit_llvm_ir(&checked32, &opts32).expect("32-bit IR must emit");
    assert!(
        ir32.contains("call ptr @dm_kernel_alloc(") && ir32.contains("call void @dm_kernel_free("),
        "Ffi.alloc/free in freestanding must route to @dm_kernel_alloc/@dm_kernel_free:\n{ir32}"
    );
    let out32 = std::env::temp_dir().join("dm_review_fs32.o");
    let _ = std::fs::remove_file(&out32);
    compile_to_native_full(
        &checked32,
        &opts32,
        &PathBuf::new(),
        &EmitTargets {
            output_path: &out32,
            ..Default::default()
        },
    )
    .expect("32-bit bare-metal freestanding object must compile through opt+llc");
    let _ = std::fs::remove_file(&out32);

    // 4. AT&T syntax `$` immediate escaping (`$42` -> `$$42`) executes cleanly on host!
    let att_src = r#"
module AttDollarTest
def get_42 -> UInt64
  trusted(reason: "Verify AT&T immediate dollar escaping in inline asm") do
    asm("movq $42, {res}", out(reg) res: UInt64, options: [:att_syntax])
  end
end
def main -> Int64
  return 1 if get_42 != 42_u64
  0
end
"#;
    let att_checked = check_str(att_src).expect("AT&T asm test must check");
    let att_opts = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());
    let rt = demantoid_codegen_llvm::resolve_rust_runtime_lib(None).expect("rt");
    let att_exe = std::env::temp_dir().join("dm_review_att_dollar");
    let _ = std::fs::remove_file(&att_exe);
    compile_to_native_full(
        &att_checked,
        &att_opts,
        &rt,
        &EmitTargets {
            output_path: &att_exe,
            ..Default::default()
        },
    )
    .expect("AT&T asm host binary must compile");
    let status = std::process::Command::new(&att_exe).status().expect("run");
    let _ = std::fs::remove_file(&att_exe);
    assert!(status.success(), "AT&T immediate $42 test failed: {status}");
}

#[test]
fn gap1_user_export_memcpy_overrides_weak_builtin_and_links_elf() {
    let src = r#"
module CustomMemcpyKernel
freestanding

#[export("memcpy")]
pub def my_memcpy(dst: RawPtr, src: RawPtr, n: UInt64) -> RawPtr
  dst
end

#[entry]
pub def kernel_entry -> Never
  _p = my_memcpy(Ffi.null, Ffi.null, 0_u64)
  while true
  end
end

#[panic_handler]
def on_panic(m: StrView, f: StrView, l: Int32) -> Never
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let cfg = target.cfg_context(true);
    let checked = check_str_with_cfg(src, &cfg).expect("custom memcpy must check");
    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR must emit");
    assert!(
        !ir.contains("define weak ptr @memcpy("),
        "user #[export(\"memcpy\")] must suppress weak builtin memcpy:\n{ir}"
    );
    assert!(
        ir.contains("@memcpy("),
        "user #[export(\"memcpy\")] must be emitted"
    );
    assert!(
        ir.contains("define weak ptr @memset("),
        "other weak builtins like memset must still be emitted"
    );

    let out_obj = std::env::temp_dir().join("dm_gap1_custom_memcpy.o");
    let _ = std::fs::remove_file(&out_obj);
    compile_to_native_full(
        &checked,
        &opts,
        &PathBuf::new(),
        &EmitTargets {
            output_path: &out_obj,
            ..Default::default()
        },
    )
    .expect("custom memcpy freestanding object must compile");
    let _ = std::fs::remove_file(&out_obj);
}

#[test]
fn gap2_custom_realloc_hook_and_attribute_negative_matrix() {
    // Positive: custom #[realloc] is called directly by @dm_kernel_realloc (not synthesized)
    let src = r#"
module CustomRealloc
freestanding

#[alloc]
def kalloc(sz: UInt64, align: UInt64) -> RawPtr = Ffi.null

#[free]
def kfree(p: RawPtr, sz: UInt64, align: UInt64)
end

#[realloc]
def krealloc(p: RawPtr, old_sz: UInt64, new_sz: UInt64, align: UInt64) -> RawPtr
  p
end

#[panic_handler]
def on_panic(m: StrView, f: StrView, l: Int32) -> Never
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let checked = check_str_with_cfg(src, &target.cfg_context(true)).expect("custom realloc must check");
    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR must emit");
    assert!(
        ir.contains("call ptr @dm_fn_krealloc("),
        "custom #[realloc] must be wired into @dm_kernel_realloc:\n{ir}"
    );

    // Negative matrix: bad signatures on #[alloc], #[free], #[realloc], #[oom_handler], empty #[export]/#[section]
    let bad_cases = [
        (
            "bad_alloc_sig",
            "module M\nfreestanding\n#[alloc]\ndef a(x: Int64) -> RawPtr = Ffi.null\n#[free]\ndef f(p: RawPtr, s: UInt64, a: UInt64)\nend\n",
            "K0005",
        ),
        (
            "bad_free_sig",
            "module M\nfreestanding\n#[alloc]\ndef a(s: UInt64, al: UInt64) -> RawPtr = Ffi.null\n#[free]\ndef f(p: RawPtr)\nend\n",
            "K0005",
        ),
        (
            "bad_realloc_sig",
            "module M\nfreestanding\n#[alloc]\ndef a(s: UInt64, al: UInt64) -> RawPtr = Ffi.null\n#[free]\ndef f(p: RawPtr, s: UInt64, al: UInt64)\nend\n#[realloc]\ndef r(p: RawPtr) -> RawPtr = p\n",
            "K0005",
        ),
        (
            "bad_oom_sig",
            "module M\nfreestanding\n#[alloc]\ndef a(s: UInt64, al: UInt64) -> RawPtr = Ffi.null\n#[free]\ndef f(p: RawPtr, s: UInt64, al: UInt64)\nend\n#[oom_handler]\ndef o(s: UInt64) -> UInt64 = s\n",
            "K0005",
        ),
        (
            "empty_export",
            "module M\n#[export(\"\")]\ndef f\nend\n",
            "K0004",
        ),
        (
            "empty_section",
            "module M\n#[section(\"\")]\ndef f\nend\n",
            "K0004",
        ),
        (
            "generic_export",
            "module M\n#[export(\"g\")]\ndef g[T](x: T) -> T = x\n",
            "K0004",
        ),
    ];
    for (label, code, expected_code) in bad_cases {
        let errs = check_str(code).expect_err(&format!("{label} unexpectedly passed"));
        assert!(
            errs.iter().any(|e| e.code.as_deref() == Some(expected_code)),
            "{label}: expected error {expected_code}, got {errs:?}"
        );
    }
}

#[test]
fn gap3_naked_and_interrupt_with_typed_struct_frame() {
    let src = r#"
module IntrNakedTest
freestanding

#[repr(C)]
pub struct InterruptFrame
  rip: UInt64
  cs: UInt64
  rflags: UInt64
  rsp: UInt64
  ss: UInt64
end

#[interrupt]
pub def on_page_fault(frame: InterruptFrame)
  _ip = frame.rip
end

#[naked]
#[export("raw_stub")]
pub def raw_stub -> Never
  trusted(reason: "Naked assembly trampoline") do
    asm("hlt")
  end
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let checked = check_str_with_cfg(src, &target.cfg_context(true)).expect("naked + struct interrupt must check");
    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    let ir = emit_llvm_ir(&checked, &opts).expect("IR must emit");
    assert!(
        ir.contains("define x86_intrcc void @dm_fn_on_page_fault(ptr byval(%struct.InterruptFrame)"),
        "#[interrupt] with InterruptFrame struct must emit ptr byval(%struct.InterruptFrame):\n{ir}"
    );
    assert!(
        ir.contains("define void @raw_stub()") && ir.contains(" naked"),
        "#[naked] must emit LLVM naked attribute:\n{ir}"
    );

    let out_obj = std::env::temp_dir().join("dm_gap3_intr_naked.o");
    let _ = std::fs::remove_file(&out_obj);
    compile_to_native_full(
        &checked,
        &opts,
        &PathBuf::new(),
        &EmitTargets {
            output_path: &out_obj,
            ..Default::default()
        },
    )
    .expect("naked + typed interrupt object must compile");
    let _ = std::fs::remove_file(&out_obj);
}

#[test]
fn gap4_bitfield_u8_u16_u32_clear_and_overwrite_without_neighbor_corruption() {
    let src = r#"
module BitfieldWidthsTest

#[repr(u8)]
bitfield struct Status8
  ready: 1
  mode:  3
  err:   1
  code:  3
end

#[repr(u16)]
bitfield struct Segment16
  rpl:   2
  ti:    1
  index: 13
end

#[repr(u32)]
bitfield struct Reg32
  en:    1
  div:   7
  flags: 8
  addr:  16
end

def main -> Int64
  # u8: set, overwrite multi-bit, clear 1-bit without corrupting neighbors
  s = Status8.zero.with_ready(true).with_mode(5_u8).with_err(true).with_code(6_u8)
  s.set_ready!(false)
  s.set_mode!(2_u8)
  return 1 if s.ready
  return 2 if s.mode != 2_u8
  return 3 if !s.err
  return 4 if s.code != 6_u8

  # u16: x86 segment selector
  sel = Segment16.zero.with_rpl(3_u16).with_ti(true).with_index(42_u16)
  sel.set_ti!(false)
  return 5 if sel.rpl != 3_u16
  return 6 if sel.ti
  return 7 if sel.index != 42_u16

  # u32: register bitfield
  r = Reg32.zero.with_en(true).with_div(99_u32).with_flags(0xA5_u32).with_addr(0xBEEF_u32)
  r.set_flags!(0x3C_u32)
  return 8 if !r.en
  return 9 if r.div != 99_u32
  return 10 if r.flags != 0x3C_u32
  return 11 if r.addr != 0xBEEF_u32
  0
end
"#;
    let checked = check_str(src).expect("bitfield u8/u16/u32 test must check");
    let opts = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());
    let rt = demantoid_codegen_llvm::resolve_rust_runtime_lib(None).expect("rt");
    let exe = std::env::temp_dir().join("dm_gap4_bitfields");
    let _ = std::fs::remove_file(&exe);
    compile_to_native_full(
        &checked,
        &opts,
        &rt,
        &EmitTargets {
            output_path: &exe,
            ..Default::default()
        },
    )
    .expect("bitfield widths host test must compile");
    let status = std::process::Command::new(&exe).status().expect("run");
    let _ = std::fs::remove_file(&exe);
    assert!(status.success(), "bitfield widths runtime test failed: {status}");
}

#[test]
fn gap5_std_core_sync_spinlock_raii_guard_and_once_flag_runtime() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = r#"
module CoreSyncRuntimeTest
import std.core.sync

def scoped_lock_test(lock_ptr: RawPtr) -> Int64
  _g = sync.SpinGuard.acquire(lock_ptr)
  1
end

def main -> Int64
  # 1. SpinLock try_lock? / locked? / unlock!
  lk = sync.SpinLock.new
  return 1 if lk.locked?
  return 2 if !lk.try_lock?
  return 3 if !lk.locked?
  return 4 if lk.try_lock?
  lk.unlock!
  return 5 if lk.locked?

  # 2. SpinGuard RAII releases lock automatically on scope exit
  p = Mem.addr_of(lk)
  _r = scoped_lock_test(p)
  return 6 if lk.locked?
  return 7 if !lk.try_lock?
  lk.unlock!

  # 3. OnceFlag single-initialization semantics
  once = sync.OnceFlag.new
  return 8 if once.completed?
  return 9 if !once.try_begin?
  once.finish!
  return 10 if !once.completed?
  return 11 if once.try_begin?
  0
end
"#;
    let tmp_dm = std::env::temp_dir().join("dm_gap5_core_sync.dm");
    std::fs::write(&tmp_dm, src).unwrap();
    let cfg = TargetSpec::host().cfg_context(false);
    let checked = demantoid_typeck::load_and_check_with_cfg(&tmp_dm, Some(&root.join("std")), &cfg)
        .expect("std.core.sync runtime test must check");
    let _ = std::fs::remove_file(&tmp_dm);

    let opts = CodegenOptions::for_target(OptLevel::O2, TargetSpec::host());
    let rt = demantoid_codegen_llvm::resolve_rust_runtime_lib(None).expect("rt");
    let exe = std::env::temp_dir().join("dm_gap5_core_sync");
    let _ = std::fs::remove_file(&exe);
    compile_to_native_full(
        &checked,
        &opts,
        &rt,
        &EmitTargets {
            output_path: &exe,
            ..Default::default()
        },
    )
    .expect("std.core.sync runtime test must compile");
    let status = std::process::Command::new(&exe).status().expect("run");
    let _ = std::fs::remove_file(&exe);
    assert!(status.success(), "std.core.sync runtime assertions failed: {status}");
}

#[test]
fn gap6_freestanding_oob_triggers_real_panic_handler_in_qemu() {
    if std::process::Command::new("qemu-system-x86_64")
        .arg("--version")
        .output()
        .is_err()
    {
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kernel_ld = root.join("examples/os_minikernel/kernel.ld");

    // Minimal freestanding kernel that deliberately indexes out-of-bounds on a StrView
    // and verifies that our `#[panic_handler]` catches `@dm_rt_array_oob_abort` and prints
    // `KERNEL PANIC: index out of bounds` over COM1 serial!
    let src = r#"
module PanicKernelTest
freestanding

global_asm(
  ".section .note.Xen, \"a\", @note\n.align 4\n.long 4\n.long 4\n.long 18\n.asciz \"Xen\"\n.align 4\n.long _boot32\n.section .bss.boot, \"aw\", @nobits\n.align 4096\nboot_pml4: .skip 4096\nboot_pdpt: .skip 4096\nboot_pd: .skip 4096\n.align 16\nboot_stack_bottom: .skip 16384\nboot_stack_top:\n.section .rodata\n.align 8\nboot_gdt:\n.quad 0\n.quad 0x00AF9A000000FFFF\n.quad 0x00AF92000000FFFF\nboot_gdt_desc:\n.word 23\n.quad boot_gdt\n.section .text.boot, \"ax\"\n.code32\n.global _boot32\n_boot32:\n  cli\n  movl $boot_pdpt, %eax\n  orl $3, %eax\n  movl %eax, boot_pml4\n  movl $boot_pd, %eax\n  orl $3, %eax\n  movl %eax, boot_pdpt\n  movl $0x83, boot_pd\n  movl $0x200083, boot_pd+8\n  movl %cr4, %eax\n  orl $0x20, %eax\n  movl %eax, %cr4\n  movl $boot_pml4, %eax\n  movl %eax, %cr3\n  movl $0xC0000080, %ecx\n  rdmsr\n  orl $0x100, %eax\n  wrmsr\n  movl %cr0, %eax\n  orl $0x80000001, %eax\n  movl %eax, %cr0\n  lgdt boot_gdt_desc\n  ljmp $8, $_boot64\n.code64\n_boot64:\n  movw $16, %ax\n  movw %ax, %ds\n  movw %ax, %es\n  movw %ax, %ss\n  movq $boot_stack_top, %rsp\n  call _start\n1:\n  hlt\n  jmp 1b\n",
  reason: "PVH 64-bit boot trampoline for panic handler test"
)

def outb(port: UInt16, val: UInt8)
  trusted(reason: "COM1 / QEMU exit I/O port write") do
    asm("out dx, al", in("dx") p: port, in("al") v: val)
  end
end

def serial_write(s: StrView)
  mut i: UInt64 = 0_u64
  n = s.size
  while i < n
    outb(0x3F8_u16, s.byte_at(i))
    i += 1_u64
  end
end

#[panic_handler]
def on_panic(msg: StrView, file: StrView, line: Int32) -> Never
  serial_write("KERNEL PANIC: ")
  serial_write(msg)
  serial_write("\n")
  outb(0xF4_u16, 0_u8)
  while true
    trusted(reason: "Halt after panic") do
      asm("hlt")
    end
  end
end

#[entry]
pub def kernel_entry -> Never
  s = "hi"
  _boom = s.byte_at(99_u64)
  outb(0xF4_u16, 2_u8)
  while true
  end
end
"#;
    let target = TargetSpec::parse("x86_64-none").unwrap();
    let checked = check_str_with_cfg(src, &target.cfg_context(true)).expect("panic kernel must check");
    let out_elf = std::env::temp_dir().join("dm_gap6_panic_kernel.elf");
    let serial_out = std::env::temp_dir().join("dm_gap6_panic_serial.out");
    let _ = std::fs::remove_file(&out_elf);
    let _ = std::fs::remove_file(&serial_out);

    let mut opts = CodegenOptions::for_target(OptLevel::O2, target);
    opts.freestanding = true;
    opts.linker_script = Some(kernel_ld);
    compile_to_native_full(
        &checked,
        &opts,
        &PathBuf::new(),
        &EmitTargets {
            output_path: &out_elf,
            ..Default::default()
        },
    )
    .expect("panic kernel ELF must build");

    let status = std::process::Command::new("timeout")
        .args([
            "5",
            "qemu-system-x86_64",
            "-machine",
            "pc",
            "-accel",
            "tcg",
            "-kernel",
        ])
        .arg(&out_elf)
        .args([
            "-display",
            "none",
            "-serial",
            &format!("file:{}", serial_out.display()),
            "-monitor",
            "none",
            "-no-reboot",
            "-device",
            "isa-debug-exit,iobase=0xf4,iosize=0x04",
        ])
        .status()
        .expect("qemu run");

    let serial = std::fs::read_to_string(&serial_out).unwrap_or_default();
    let _ = std::fs::remove_file(&out_elf);
    let _ = std::fs::remove_file(&serial_out);

    assert_eq!(status.code(), Some(1), "panic_handler should cleanly exit QEMU with code 1; serial={serial:?}");
    assert!(
        serial.contains("KERNEL PANIC: index out of bounds"),
        "expected panic_handler serial message, got: {serial:?}"
    );
}
