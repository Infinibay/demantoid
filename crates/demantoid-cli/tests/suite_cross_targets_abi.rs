use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(name: &str) -> Self {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("dm_xtarget_{pid}_{seq}_{name}"));
        std::fs::create_dir_all(&path).expect("create test scratch dir");
        Self { path }
    }

    fn file(&self, rel: &str) -> PathBuf {
        self.path.join(rel)
    }

    fn write_dm(&self, filename: &str, src: &str) -> PathBuf {
        let p = self.file(filename);
        std::fs::write(&p, src).expect("write .dm source");
        p
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn run_tool_stdout(tool: &str, args: &[&str]) -> String {
    let out = Command::new(tool)
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("failed to invoke `{tool}`: {e}"));
    assert!(
        out.status.success(),
        "`{tool} {}` failed (status {}):\nstdout:\n{}\nstderr:\n{}",
        args.join(" "),
        out.status,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn readelf_header(path: &Path) -> String {
    run_tool_stdout("readelf", &["-h", path.to_str().unwrap()])
}

fn readelf_symbols(path: &Path) -> String {
    run_tool_stdout("readelf", &["-sW", path.to_str().unwrap()])
}

fn llvm_readobj_header(path: &Path) -> String {
    run_tool_stdout("llvm-readobj", &["-h", path.to_str().unwrap()])
}

fn llvm_nm_symbols(path: &Path) -> String {
    run_tool_stdout("llvm-nm", &[path.to_str().unwrap()])
}

fn objdump_disasm(path: &Path) -> String {
    run_tool_stdout(
        "llvm-objdump",
        &["-d", "--no-show-raw-insn", path.to_str().unwrap()],
    )
}

struct TargetObjArtifacts {
    ir_opt: String,
    ir_unopt: String,
    obj_bytes: Vec<u8>,
    readobj_h: String,
    elf_h: Option<String>,
    elf_s: Option<String>,
    nm: String,
    disasm: String,
}

/// Cross-compiles a Demantoid module for `target` (with optional `--os` and extra flags) into a
/// relocatable object file and collects IR, object headers, symbol tables, and disassembly.
/// Note: for native host `x86_64` (linux), uses `--emit-llvm` + `--emit-asm` + `llc -filetype=obj`
/// so library modules without `main` produce a clean unlinked `.o` without attempting host linking.
fn build_target_obj(
    test_name: &str,
    target: &str,
    os_override: Option<&str>,
    src: &str,
    extra_flags: &[&str],
) -> TargetObjArtifacts {
    let dir = TestDir::new(test_name);
    let dm_path = dir.write_dm("prog.dm", src);
    let ll_opt = dir.file("out.opt.ll");
    let ll_unopt = dir.file("out.unopt.ll");
    let obj_path = dir.file("out.o");
    let asm_path = dir.file("out.s");

    let is_host_linux_x64 =
        matches!(target, "x86_64" | "x86-64" | "amd64" | "linux") && os_override.is_none();

    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root())
        .arg("build")
        .arg("--target")
        .arg(target)
        .arg("--emit-llvm")
        .arg(&ll_opt)
        .arg("--emit-llvm-unopt")
        .arg(&ll_unopt);
    if let Some(os) = os_override {
        cmd.arg("--os").arg(os);
    }
    if is_host_linux_x64 {
        cmd.arg("--emit-asm").arg(&asm_path);
    } else {
        cmd.arg("-o").arg(&obj_path);
    }
    cmd.args(extra_flags);
    cmd.arg(&dm_path);

    let out = cmd.output().expect("run dm build cross-target");
    assert!(
        out.status.success(),
        "[{test_name}] `dm build --target {target}` (os={os_override:?}) failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    if is_host_linux_x64 {
        let _ = run_tool_stdout(
            "llc",
            &[
                "-mtriple=x86_64-pc-linux-gnu",
                "-filetype=obj",
                "-relocation-model=pic",
                "-O2",
                ll_opt.to_str().unwrap(),
                "-o",
                obj_path.to_str().unwrap(),
            ],
        );
    }

    let ir_opt = std::fs::read_to_string(&ll_opt).expect("read opt IR");
    let ir_unopt = std::fs::read_to_string(&ll_unopt).expect("read unopt IR");
    let obj_bytes = std::fs::read(&obj_path).expect("read object bytes");
    assert!(
        !obj_bytes.is_empty(),
        "[{test_name}] emitted object file is empty"
    );

    let readobj_h = llvm_readobj_header(&obj_path);
    let is_elf = obj_bytes.starts_with(b"\x7fELF");
    let (elf_h, elf_s) = if is_elf {
        (Some(readelf_header(&obj_path)), Some(readelf_symbols(&obj_path)))
    } else {
        (None, None)
    };
    let nm = llvm_nm_symbols(&obj_path);
    let disasm = objdump_disasm(&obj_path);

    TargetObjArtifacts {
        ir_opt,
        ir_unopt,
        obj_bytes,
        readobj_h,
        elf_h,
        elf_s,
        nm,
        disasm,
    }
}

fn assert_contains_any(haystack: &str, needles: &[&str], ctx: &str) {
    let lower = haystack.to_ascii_lowercase();
    assert!(
        needles.iter().any(|n| lower.contains(&n.to_ascii_lowercase())),
        "{ctx}: expected one of {needles:?}, not found.\nSnippet:\n{}",
        haystack.lines().take(120).collect::<Vec<_>>().join("\n")
    );
}

fn assert_no_heap_symbols_any_format(art: &TargetObjArtifacts, ctx: &str) {
    let forbidden = [
        "malloc",
        "calloc",
        "realloc",
        "free",
        "dm_alloc",
        "dm_realloc",
        "dm_free",
    ];
    for sym in forbidden {
        for line in art.nm.lines() {
            let raw = line.split_whitespace().last().unwrap_or("");
            let trimmed = raw.strip_prefix('_').unwrap_or(raw);
            assert!(
                trimmed != sym && !trimmed.starts_with(&format!("{sym}@")),
                "{ctx}: unexpected heap symbol `{raw}` in `llvm-nm`:\n{}",
                art.nm
            );
        }
        if let Some(ref elf_s) = art.elf_s {
            for line in elf_s.lines() {
                let raw = line.split_whitespace().last().unwrap_or("");
                assert!(
                    raw != sym && !raw.starts_with(&format!("{sym}@")),
                    "{ctx}: unexpected heap symbol `{raw}` in `readelf -sW`:\n{elf_s}"
                );
            }
        }
    }
}

/// Extract disassembly lines belonging to a specific symbol name (substring match on `<...name...>:`).
fn disasm_function_body(disasm: &str, sym_substr: &str) -> String {
    let mut collecting = false;
    let mut out = String::new();
    for line in disasm.lines() {
        if line.ends_with(">:") && line.contains('<') {
            if collecting {
                break;
            }
            if line.contains(sym_substr) {
                collecting = true;
                out.push_str(line);
                out.push('\n');
            }
        } else if collecting {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

const ALL_9_TARGETS: [(&str, &str); 9] = [
    ("x86_64", "ELF64"),
    ("arm64", "ELF64"),
    ("x86", "ELF32"),
    ("arm32", "ELF32"),
    ("riscv64", "ELF64"),
    ("wasm32", "WASM"),
    ("wasm32-wasi", "WASM"),
    ("x86_64-pc-windows-msvc", "COFF-x86-64"),
    ("aarch64-apple-darwin", "Mach-O arm64"),
];

fn assert_expected_format(art: &TargetObjArtifacts, target: &str, expected_fmt: &str) {
    match expected_fmt {
        "ELF64" => {
            let h = art.elf_h.as_deref().expect("expected ELF64 header");
            assert!(h.contains("ELF64"), "[{target}] expected ELF64:\n{h}");
        }
        "ELF32" => {
            let h = art.elf_h.as_deref().expect("expected ELF32 header");
            assert!(h.contains("ELF32"), "[{target}] expected ELF32:\n{h}");
        }
        "WASM" => {
            assert_eq!(
                &art.obj_bytes[..4],
                b"\x00asm",
                "[{target}] expected \\0asm magic bytes"
            );
            assert!(
                art.readobj_h.contains("Format: WASM"),
                "[{target}] expected WASM format:\n{}",
                art.readobj_h
            );
        }
        other => {
            assert!(
                art.readobj_h.contains(other),
                "[{target}] expected `{other}` in llvm-readobj -h:\n{}",
                art.readobj_h
            );
        }
    }
}

// ============================================================================
// SECTION 1: 32-bit `x86` (`i686-unknown-linux-gnu`) (Tests 1..=11)
// ============================================================================

#[test]
fn x86_01_triple_datalayout_and_elf32_i386_header() {
    let src = r#"
module X86Header
no_alloc

pub def add32(a: Int32, b: Int32) -> Int32 = a + b
"#;
    let art = build_target_obj("x86_01", "x86", None, src, &["--lto", "none"]);
    assert!(art
        .ir_unopt
        .contains("target triple = \"i686-unknown-linux-gnu\""));
    assert!(art.ir_unopt.contains("p:32:32"));
    let elf = art.elf_h.as_deref().unwrap();
    assert!(elf.contains("ELF32"), "expected ELF32:\n{elf}");
    assert!(elf.contains("little endian"), "expected little endian:\n{elf}");
    assert!(elf.contains("REL (Relocatable file)"), "expected REL:\n{elf}");
    assert!(elf.contains("Intel 80386"), "expected Intel 80386:\n{elf}");

    // Also verify `i686` alias resolves identically
    let alias = build_target_obj("x86_01_i686", "i686", None, src, &["--lto", "none"]);
    assert!(alias.elf_h.as_deref().unwrap().contains("Intel 80386"));
}

#[test]
fn x86_02_32bit_ptr_size_and_i64_align4_layout() {
    let src = r#"
module X86Layout32
no_alloc

#[repr(C)]
struct PtrPair
  tag: UInt8
  p: RawPtr
end

#[repr(C)]
struct I64Pair
  tag: UInt8
  val: Int64
end

pub def sz_ptr -> UInt64 = Mem.size_of[RawPtr]()
pub def al_i64 -> UInt64 = Mem.align_of[Int64]()
pub def sz_ptr_pair -> UInt64 = Mem.size_of[PtrPair]()
pub def sz_i64_pair -> UInt64 = Mem.size_of[I64Pair]()
"#;
    let x86 = build_target_obj("x86_02_x86", "x86", None, src, &["-O2", "--lto", "none"]);
    // On 32-bit x86 Linux: RawPtr = 4B, align_of(Int64) = 4, PtrPair = 8B, I64Pair = 12B!
    assert!(
        x86.ir_opt.contains("ret i64 4"),
        "expected 4-byte ptr / 4-byte i64 align on x86:\n{}",
        x86.ir_opt
    );
    assert!(
        x86.ir_opt.contains("ret i64 8"),
        "expected PtrPair size 8 on x86:\n{}",
        x86.ir_opt
    );
    assert!(
        x86.ir_opt.contains("ret i64 12"),
        "expected I64Pair size 12 (align 4) on x86:\n{}",
        x86.ir_opt
    );

    // Contrast against 64-bit x86_64: RawPtr = 8B, align_of(Int64) = 8, PtrPair = 16B, I64Pair = 16B!
    let x64 = build_target_obj("x86_02_x64", "x86_64", None, src, &["-O2", "--lto", "none"]);
    assert!(
        x64.ir_opt.contains("ret i64 16"),
        "expected 16-byte PtrPair/I64Pair on x86_64:\n{}",
        x64.ir_opt
    );
    assert!(
        !x64.ir_opt.contains("ret i64 12"),
        "x86_64 must not produce 12-byte I64Pair"
    );
}

#[test]
fn x86_03_dm_string_and_str_32bit_i32_length_types() {
    let src = r#"
module X86StrAbi
no_alloc

pub def str_len_32(s: StrView) -> UInt64
  s.bytes.size
end
"#;
    let x86 = build_target_obj("x86_03", "x86", None, src, &["--lto", "none"]);
    assert!(
        x86.ir_unopt.contains("%DmString = type { [3 x i32] }"),
        "expected 32-bit %DmString = type {{ [3 x i32] }} on x86"
    );
    assert!(
        x86.ir_unopt.contains("%DmStr = type { ptr, i32 }"),
        "expected 32-bit %DmStr with i32 len on x86"
    );
}

#[test]
fn x86_04_scalar_arithmetic_i32_i64_f64_disasm() {
    let src = r#"
module X86ScalarArith
no_alloc

pub def i32_arith(a: Int32, b: Int32) -> Int32
  (a + b) * (a - b)
end

pub def i64_add_pair(a: Int64, b: Int64) -> Int64
  a + b
end

pub def f64_mul_add(x: Float64, y: Float64, z: Float64) -> Float64
  x * y + z
end
"#;
    let art = build_target_obj("x86_04", "x86", None, src, &["-O2", "--lto", "none"]);
    let d32 = disasm_function_body(&art.disasm, "i32_arith");
    assert_contains_any(&d32, &["addl", "leal"], "x86 32-bit addl/leal");
    assert_contains_any(&d32, &["imull"], "x86 32-bit imull");
    assert_contains_any(&d32, &["retl", "ret"], "x86 32-bit retl");

    // 64-bit addition on 32-bit x86 lowers to 32-bit add + add-with-carry (`adcl`)!
    let d64 = disasm_function_body(&art.disasm, "i64_add_pair");
    assert_contains_any(&d64, &["addl"], "x86 64-bit low-word addl");
    assert_contains_any(&d64, &["adcl"], "x86 64-bit high-word adcl");

    let dfp = disasm_function_body(&art.disasm, "f64_mul_add");
    assert_contains_any(&dfp, &["mulsd", "fmul"], "x86 f64 mul");
    assert_contains_any(&dfp, &["addsd", "fadd"], "x86 f64 add");
}

#[test]
fn x86_05_cdecl_calling_convention_stack_args_and_ret_disasm() {
    let src = r#"
module X86CdeclAbi
no_alloc

pub def cdecl_sum3(a: Int32, b: Int32, c: Int32) -> Int32
  a + b + c
end
"#;
    let art = build_target_obj("x86_05", "x86", None, src, &["-O2", "--lto", "none"]);
    let dis = disasm_function_body(&art.disasm, "cdecl_sum3");
    // 32-bit cdecl passes arguments on the stack relative to `%esp` and returns in `%eax`
    assert_contains_any(&dis, &["(%esp)"], "x86 cdecl stack-passed arguments");
    assert_contains_any(&dis, &["%eax"], "x86 cdecl return in %eax");
}

#[test]
fn x86_06_simd_sse2_vector_codegen_disasm() {
    let src = r#"
module X86SimdSse2
no_alloc

pub def x86_f32x4_add(a: f32x4, b: f32x4) -> f32x4
  a + b
end

pub def x86_u8x16_sat_add(a: u8x16, b: u8x16) -> u8x16
  saturating do a + b end
end
"#;
    let art = build_target_obj("x86_06", "x86", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "x86_f32x4_add"),
        &["addps"],
        "x86 SSE2 addps",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "x86_u8x16_sat_add"),
        &["paddusb"],
        "x86 SSE2 paddusb",
    );
}

#[test]
fn x86_07_atomics_and_fences_32bit_disasm() {
    let src = r#"
module X86Atomics32
no_alloc

pub def x86_atomic_add32(p: RawPtr, d: Int32) -> Int32
  Atomic.fetch_add_i32(p, d)
end

pub def x86_atomic_cas32(p: RawPtr, exp: Int32, des: Int32) -> Bool
  Atomic.cas_i32(p, exp, des)
end

pub def x86_fence
  Atomic.fence_seq_cst()
end
"#;
    let art = build_target_obj("x86_07", "x86", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "x86_atomic_add32"),
        &["xaddl", "lock"],
        "x86 lock xaddl",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "x86_atomic_cas32"),
        &["cmpxchgl"],
        "x86 lock cmpxchgl",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "x86_fence"),
        &["mfence", "lock"],
        "x86 seq_cst fence",
    );
}

#[test]
fn x86_08_mmio_volatile_widths_and_o3_preservation() {
    let src = r#"
module X86MmioVolatile
no_alloc

pub def x86_mmio_burst(p: RawPtr) -> UInt32
  Mem.volatile_write_u32(p, 0x1001_u32)
  Mem.volatile_write_u32(p, 0x2002_u32)
  Mem.volatile_write_u32(p, 0x3003_u32)
  Mem.volatile_write_u32(p, 0x4004_u32)
  a = Mem.volatile_read_u32(p)
  b = Mem.volatile_read_u32(p)
  a ^ b
end

pub def x86_mmio_read64(p: RawPtr) -> UInt64
  Mem.volatile_read_u64(p)
end
"#;
    let art = build_target_obj("x86_08", "x86", None, src, &["-O3", "--lto", "none"]);
    assert_eq!(art.ir_opt.matches("store volatile i32").count(), 4);
    assert_eq!(art.ir_opt.matches("load volatile i32").count(), 2);
    // On 32-bit x86, 64-bit volatile load uses align 4
    assert!(art.ir_unopt.contains("load volatile i64, ptr"));
    assert!(art.ir_unopt.contains("align 4"));
}

#[test]
fn x86_09_cfg_arch_x86_and_i686_alias_selection() {
    let src = r#"
module X86CfgArch
no_alloc

#[cfg(arch = "x86")]
pub def only_x86_32 -> Int32 = 32_i32

#[cfg(arch = "i686")]
pub def only_i686_alias -> Int32 = 686_i32

#[cfg(arch = "x86_64")]
pub def only_x86_64 -> Int32 = 64_i32

#[cfg(not(arch = "x86_64"))]
pub def not_64bit_x86 -> Int32 = 1_i32
"#;
    let art = build_target_obj("x86_09", "x86", None, src, &["--lto", "none"]);
    assert!(art.nm.contains("only_x86_32"));
    assert!(art.nm.contains("only_i686_alias"));
    assert!(art.nm.contains("not_64bit_x86"));
    assert!(!art.nm.contains("only_x86_64"));
}

#[test]
fn x86_10_dispatch_cpu_and_multiversion_fallback() {
    let src = r#"
module X86DispatchFallback
no_alloc

#[multiversion("x86_64:avx2", "aarch64:neon")]
pub def mv_fn(x: Int32) -> Int32
  x * 3_i32 + 1_i32
end

pub def disp_crc(seed: UInt32, b: UInt8) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u8(seed, b)
    when aarch64("crc")
      CryptoHw.crc32c_u8(seed, b)
    else
      CryptoHw.crc32c_u8(seed, b)
  end
end
"#;
    let art = build_target_obj("x86_10", "x86", None, src, &["-O2", "--lto", "none"]);
    assert!(!art.ir_unopt.contains("@llvm.x86.sse42.crc32"));
    assert!(!art.ir_unopt.contains("@llvm.aarch64.crc32"));
    assert!(art.nm.contains("mv_fn__mv_base"));
    assert!(!art.nm.contains("mv_fn__mv_0"));
    assert!(art.nm.contains("disp_crc"));
}

#[test]
fn x86_11_baremetal_no_alloc_ringbuf_zero_heap_symbols() {
    let src = r#"
module X86BareMetal
no_alloc

import std.core.mem
import std.core.mmio

pub def x86_ring_mmio(dr: RawPtr, b: UInt8) -> UInt8
  rb = RingBuf64.new
  _ = rb.push!(b)
  out = rb.pop_or_zero!
  mmio.volatile_write_u8_ptr(dr, out)
  mmio.volatile_read_u8_ptr(dr)
end
"#;
    let art = build_target_obj("x86_11", "x86", None, src, &["-O2", "--lto", "none"]);
    assert!(art.elf_h.as_deref().unwrap().contains("ELF32"));
    assert!(art.elf_h.as_deref().unwrap().contains("Intel 80386"));
    assert_no_heap_symbols_any_format(&art, "x86 32-bit bare-metal ringbuf");
}

// ============================================================================
// SECTION 2: 32-bit `arm32` (`armv7-unknown-linux-gnueabihf`) (Tests 12..=21)
// ============================================================================

#[test]
fn arm32_12_triple_datalayout_and_elf32_arm_header() {
    let src = r#"
module Arm32Header
no_alloc

pub def add32(a: Int32, b: Int32) -> Int32 = a + b
"#;
    let art = build_target_obj("arm32_12", "arm32", None, src, &["--lto", "none"]);
    assert!(art
        .ir_unopt
        .contains("target triple = \"armv7-unknown-linux-gnueabihf\""));
    assert!(art.ir_unopt.contains("p:32:32"));
    let elf = art.elf_h.as_deref().unwrap();
    assert!(elf.contains("ELF32"), "expected ELF32:\n{elf}");
    assert!(elf.contains("ARM"), "expected ARM machine:\n{elf}");
    assert!(elf.contains("REL (Relocatable file)"), "expected REL:\n{elf}");

    let alias = build_target_obj("arm32_12_v7", "armv7", None, src, &["--lto", "none"]);
    assert!(alias.elf_h.as_deref().unwrap().contains("ARM"));
}

#[test]
fn arm32_13_32bit_ptr_and_arm_eabi_i64_align8_layout() {
    let src = r#"
module Arm32Layout
no_alloc

#[repr(C)]
struct PtrPair
  tag: UInt8
  p: RawPtr
end

#[repr(C)]
struct I64Pair
  tag: UInt8
  val: Int64
end

pub def sz_ptr -> UInt64 = Mem.size_of[RawPtr]()
pub def al_i64 -> UInt64 = Mem.align_of[Int64]()
pub def sz_ptr_pair -> UInt64 = Mem.size_of[PtrPair]()
pub def sz_i64_pair -> UInt64 = Mem.size_of[I64Pair]()
"#;
    let arm32 = build_target_obj("arm32_13", "arm32", None, src, &["-O2", "--lto", "none"]);
    // ARM EABI: 4-byte pointers (PtrPair = 8B), but 8-byte alignment for Int64 (I64Pair = 16B)!
    assert!(arm32.ir_opt.contains("ret i64 4"));
    assert!(arm32.ir_opt.contains("ret i64 8"));
    assert!(arm32.ir_opt.contains("ret i64 16"));
}

#[test]
fn arm32_14_scalar_int_and_vfp_float_disasm() {
    let src = r#"
module Arm32ScalarVfp
no_alloc

pub def arm32_int(a: Int32, b: Int32, c: Int32) -> Int32
  (a + b) * c ^ (a - b)
end

pub def arm32_vfp(x: Float64, y: Float64) -> Float64
  (x + y) * (x - y)
end
"#;
    let art = build_target_obj("arm32_14", "arm32", None, src, &["-O2", "--lto", "none"]);
    let di = disasm_function_body(&art.disasm, "arm32_int");
    assert_contains_any(&di, &["add"], "arm32 add");
    assert_contains_any(&di, &["mul"], "arm32 mul");
    assert_contains_any(&di, &["eor"], "arm32 eor");
    assert_contains_any(&di, &["bx", "pop"], "arm32 return");

    let df = disasm_function_body(&art.disasm, "arm32_vfp");
    assert_contains_any(&df, &["vadd.f64"], "arm32 VFP vadd.f64");
    assert_contains_any(&df, &["vsub.f64"], "arm32 VFP vsub.f64");
    assert_contains_any(&df, &["vmul.f64"], "arm32 VFP vmul.f64");
}

#[test]
fn arm32_15_neon_simd_codegen_disasm() {
    let src = r#"
module Arm32Neon
no_alloc

pub def arm32_f32x4(a: f32x4, b: f32x4) -> f32x4
  a + b
end

pub def arm32_u8x16_sat(a: u8x16, b: u8x16) -> u8x16
  saturating do a + b end
end
"#;
    let art = build_target_obj("arm32_15", "arm32", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "arm32_f32x4"),
        &["vadd.f32"],
        "arm32 NEON vadd.f32",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "arm32_u8x16_sat"),
        &["vqadd.u8"],
        "arm32 NEON vqadd.u8",
    );
}

#[test]
fn arm32_16_mmio_volatile_preserved_at_o3_disasm() {
    let src = r#"
module Arm32MmioO3
no_alloc

pub def arm32_mmio(reg: RawPtr) -> UInt32
  Mem.volatile_write_u32(reg, 0x11_u32)
  Mem.volatile_write_u32(reg, 0x22_u32)
  Mem.volatile_write_u32(reg, 0x33_u32)
  Mem.volatile_write_u32(reg, 0x44_u32)
  a = Mem.volatile_read_u32(reg)
  b = Mem.volatile_read_u32(reg)
  c = Mem.volatile_read_u32(reg)
  a + b + c
end
"#;
    let art = build_target_obj("arm32_16", "arm32", None, src, &["-O3", "--lto", "none"]);
    assert_eq!(art.ir_opt.matches("store volatile i32").count(), 4);
    assert_eq!(art.ir_opt.matches("load volatile i32").count(), 3);
    let body = disasm_function_body(&art.disasm, "arm32_mmio");
    let str_n = body
        .lines()
        .filter(|l| l.contains("\tstr\t") || l.contains(" str "))
        .count();
    let ldr_n = body
        .lines()
        .filter(|l| l.contains("\tldr\t") || l.contains(" ldr "))
        .count();
    assert!(str_n >= 4, "expected >=4 ARM32 str at -O3, got {str_n}:\n{body}");
    assert!(ldr_n >= 3, "expected >=3 ARM32 ldr at -O3, got {ldr_n}:\n{body}");
}

#[test]
fn arm32_17_atomics_and_dmb_fence_disasm() {
    let src = r#"
module Arm32Atomics
no_alloc

pub def arm32_add_atomic(p: RawPtr, d: Int32) -> Int32
  Atomic.fetch_add_i32(p, d)
end

pub def arm32_fence
  Atomic.fence_seq_cst()
end
"#;
    let art = build_target_obj("arm32_17", "arm32", None, src, &["-O2", "--lto", "none"]);
    let add_d = disasm_function_body(&art.disasm, "arm32_add_atomic");
    assert_contains_any(&add_d, &["ldrex"], "arm32 ldrex");
    assert_contains_any(&add_d, &["strex"], "arm32 strex");
    assert_contains_any(
        &disasm_function_body(&art.disasm, "arm32_fence"),
        &["dmb"],
        "arm32 dmb fence",
    );
}

#[test]
fn arm32_18_cfg_arch_arm32_and_armv7_aliases() {
    let src = r#"
module Arm32Cfg
no_alloc

#[cfg(arch = "arm32")]
pub def only_arm32 -> Int32 = 32_i32

#[cfg(arch = "armv7")]
pub def only_armv7 -> Int32 = 7_i32

#[cfg(arch = "arm")]
pub def only_arm_short -> Int32 = 1_i32

#[cfg(arch = "aarch64")]
pub def only_aarch64 -> Int32 = 64_i32
"#;
    let art = build_target_obj("arm32_18", "arm32", None, src, &["--lto", "none"]);
    assert!(art.nm.contains("only_arm32"));
    assert!(art.nm.contains("only_armv7"));
    assert!(art.nm.contains("only_arm_short"));
    assert!(!art.nm.contains("only_aarch64"));
}

#[test]
fn arm32_19_non_leaf_aapcs_frame_push_pop_bl_disasm() {
    let src = r#"
module Arm32Frame
no_alloc

extern_spec("ext")
  def hook32(x: Int32) -> Int32 as "hook32"
end

pub def arm32_caller(x: Int32) -> Int32
  a = trusted(reason: "extern test") do ext.hook32(x) end
  b = trusted(reason: "extern test") do ext.hook32(a + 1_i32) end
  a + b
end
"#;
    let art = build_target_obj("arm32_19", "arm32", None, src, &["-O2", "--lto", "none"]);
    let body = disasm_function_body(&art.disasm, "arm32_caller");
    assert_contains_any(&body, &["push"], "arm32 AAPCS push");
    assert_contains_any(&body, &["bl"], "arm32 AAPCS bl");
    assert_contains_any(&body, &["pop"], "arm32 AAPCS pop");
}

#[test]
fn arm32_20_opt_levels_o0_o2_o3_and_cortex_cpu() {
    let src = r#"
module Arm32Tiers
no_alloc

pub def loop_sum(n: Int32) -> Int32
  acc: Int32 = 0_i32
  i: Int32 = 0_i32
  while i < n
    acc += i * 2_i32 + 1_i32
    i += 1_i32
  end
  acc
end
"#;
    for (tag, flags) in [
        ("o0", vec!["-O0"]),
        ("o2", vec!["-O2"]),
        ("o3", vec!["-O3"]),
        ("a7", vec!["-O2", "--cpu", "cortex-a7"]),
    ] {
        let art = build_target_obj(&format!("arm32_20_{tag}"), "arm32", None, src, &flags);
        assert!(art.elf_h.as_deref().unwrap().contains("ELF32"));
        assert!(art.elf_h.as_deref().unwrap().contains("ARM"));
        assert!(art.nm.contains("loop_sum"));
    }
}

#[test]
fn arm32_21_baremetal_no_alloc_uart_ringbuf_zero_heap_symbols() {
    let src = r#"
module Arm32BareMetalUart
no_alloc

import std.core.mem
import std.core.mmio

pub def arm32_uart_irq(dr: RawPtr, fr: RawPtr) -> UInt8
  rb = RingBuf64.new
  st = mmio.volatile_read_u32_ptr(fr)
  if (st & 16_u32) == 0_u32
    b = (mmio.volatile_read_u32_ptr(dr) & 0xFF_u32).to_u8
    _ = rb.push!(b)
  end
  rb.pop_or_zero!
end
"#;
    let art = build_target_obj("arm32_21", "arm32", None, src, &["-O2", "--lto", "none"]);
    assert!(art.elf_h.as_deref().unwrap().contains("ELF32"));
    assert!(art.elf_h.as_deref().unwrap().contains("ARM"));
    assert_no_heap_symbols_any_format(&art, "arm32 bare-metal UART ringbuf");
}

// ============================================================================
// SECTION 3: `wasm32` & `wasm32-wasi` (Tests 22..=32)
// ============================================================================

#[test]
fn wasm_22_unknown_triple_datalayout_and_magic_header() {
    let src = r#"
module WasmUnknown
no_alloc

pub def add64(a: Int64, b: Int64) -> Int64 = a + b
"#;
    let art = build_target_obj("wasm_22", "wasm32", None, src, &["--lto", "none"]);
    assert!(art
        .ir_unopt
        .contains("target triple = \"wasm32-unknown-unknown\""));
    assert!(art.ir_unopt.contains("p:32:32"));
    assert_eq!(&art.obj_bytes[..4], b"\x00asm", "expected \\0asm magic bytes");
    assert!(art.readobj_h.contains("Format: WASM"));
    assert!(art.readobj_h.contains("Arch: wasm32"));
}

#[test]
fn wasm_23_wasi_triple_and_os_flag_equivalence() {
    let src = r#"
module WasmWasi
no_alloc

pub def mul32(a: Int32, b: Int32) -> Int32 = a * b
"#;
    let a1 = build_target_obj("wasm_23_t1", "wasm32-wasi", None, src, &["--lto", "none"]);
    let a2 = build_target_obj("wasm_23_t2", "wasi", None, src, &["--lto", "none"]);
    let a3 = build_target_obj("wasm_23_t3", "wasm32", Some("wasi"), src, &["--lto", "none"]);
    for (name, art) in [("wasm32-wasi", a1), ("wasi", a2), ("--os wasi", a3)] {
        assert!(
            art.ir_unopt
                .contains("target triple = \"wasm32-unknown-wasi\""),
            "[{name}] expected wasm32-unknown-wasi triple"
        );
        assert_eq!(&art.obj_bytes[..4], b"\x00asm");
        assert!(art.readobj_h.contains("Format: WASM"));
    }
}

#[test]
fn wasm_24_32bit_ptr_and_size_lowering_in_ir() {
    let src = r#"
module WasmPtrSize
no_alloc

#[repr(C)]
struct PtrWrap
  tag: UInt8
  ptr: RawPtr
end

pub def ptr_sz -> UInt64 = Mem.size_of[RawPtr]()
pub def wrap_sz -> UInt64 = Mem.size_of[PtrWrap]()
pub def str_bytes_len(s: StrView) -> UInt64 = s.bytes.size
"#;
    let art = build_target_obj("wasm_24", "wasm32", None, src, &["-O2", "--lto", "none"]);
    assert!(art.ir_unopt.contains("%DmStr = type { ptr, i32 }"));
    assert!(art.ir_unopt.contains("%DmString = type { [3 x i32] }"));
    assert!(art.ir_opt.contains("ret i64 4"));
    assert!(art.ir_opt.contains("ret i64 8"));
}

#[test]
fn wasm_25_scalar_int_float_disasm() {
    let src = r#"
module WasmScalarDisasm
no_alloc

pub def wasm_i64_ops(a: Int64, b: Int64) -> Int64
  (a + b) * (a ^ b)
end

pub def wasm_f64_ops(x: Float64, y: Float64) -> Float64
  (x + y) * (x - y)
end
"#;
    let art = build_target_obj("wasm_25", "wasm32", None, src, &["-O2", "--lto", "none"]);
    let di = disasm_function_body(&art.disasm, "wasm_i64_ops");
    assert_contains_any(&di, &["local.get"], "wasm local.get");
    assert_contains_any(&di, &["i64.add"], "wasm i64.add");
    assert_contains_any(&di, &["i64.xor"], "wasm i64.xor");
    assert_contains_any(&di, &["i64.mul"], "wasm i64.mul");
    assert_contains_any(&di, &["\tend", "end_function"], "wasm function end");

    let df = disasm_function_body(&art.disasm, "wasm_f64_ops");
    assert_contains_any(&df, &["f64.add"], "wasm f64.add");
    assert_contains_any(&df, &["f64.sub"], "wasm f64.sub");
    assert_contains_any(&df, &["f64.mul"], "wasm f64.mul");
}

#[test]
fn wasm_26_simd128_vector_codegen_disasm() {
    let src = r#"
module WasmSimd128
no_alloc

pub def wasm_f32x4_add(a: f32x4, b: f32x4) -> f32x4
  a + b
end

pub def wasm_i32x4_add(a: i32x4, b: i32x4) -> i32x4
  a + b
end

pub def wasm_u8x16_sat(a: u8x16, b: u8x16) -> u8x16
  saturating do a + b end
end
"#;
    let art = build_target_obj("wasm_26", "wasm32", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "wasm_f32x4_add"),
        &["f32x4.add"],
        "wasm SIMD128 f32x4.add",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "wasm_i32x4_add"),
        &["i32x4.add"],
        "wasm SIMD128 i32x4.add",
    );
    assert_contains_any(
        &disasm_function_body(&art.disasm, "wasm_u8x16_sat"),
        &["i8x16.add_sat_u"],
        "wasm SIMD128 i8x16.add_sat_u",
    );
}

#[test]
fn wasm_27_structs_fixed_array_and_linear_memory_disasm() {
    let src = r#"
module WasmLinearMem
no_alloc

#[repr(C)]
struct Point
  x: Int64
  y: Int64
end

pub def read_sum_pt(p: Point) -> Int64
  p.x + p.y
end

pub def write_volatile_u32(p: RawPtr, v: UInt32)
  Mem.volatile_write_u32(p, v)
end
"#;
    let art = build_target_obj("wasm_27", "wasm32", None, src, &["-O2", "--lto", "none"]);
    let dp = disasm_function_body(&art.disasm, "read_sum_pt");
    assert_contains_any(&dp, &["i64.load"], "wasm linear memory i64.load");
    let dw = disasm_function_body(&art.disasm, "write_volatile_u32");
    assert_contains_any(&dw, &["i32.store"], "wasm linear memory i32.store");
}

#[test]
fn wasm_28_match_jump_table_and_control_flow_disasm() {
    let src = r#"
module WasmControlFlow
no_alloc

pub def wasm_dispatch(code: Int32) -> Int32
  match code
    when 0_i32 then 10_i32
    when 1_i32 then 23_i32
    when 2_i32 then 47_i32
    when 3_i32 then 89_i32
    when 4_i32 then 131_i32
    when 5_i32 then 251_i32
    when _ then -1_i32
  end
end

pub def wasm_loop_acc(n: Int32) -> Int32
  acc: Int32 = 0_i32
  i: Int32 = 0_i32
  while i < n
    acc += (i ^ 7_i32)
    i += 1_i32
  end
  acc
end
"#;
    let art = build_target_obj("wasm_28", "wasm32", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "wasm_loop_acc"),
        &["loop", "br_if"],
        "wasm structured loop/br_if",
    );
    let dm = disasm_function_body(&art.disasm, "wasm_dispatch");
    assert_contains_any(&dm, &["br_table", "i32.load", "block"], "wasm match dispatch");
}

#[test]
fn wasm_29_cfg_wasm_wasi_family_and_target_builtins() {
    let src = r#"
module WasmCfg
no_alloc

#[cfg(wasm)]
pub def has_wasm_flag -> Int32 = 1_i32

#[cfg(family = "wasm")]
pub def has_wasm_family -> Int32 = 2_i32

#[cfg(arch = "wasm32")]
pub def has_wasm32_arch -> Int32 = 3_i32

#[cfg(wasi)]
pub def only_wasi_fn -> Int32 = 4_i32

#[cfg(unix)]
pub def only_unix_fn -> Int32 = 5_i32

pub def check_is_wasm -> Bool = Target.is_wasm?
"#;
    let bare = build_target_obj("wasm_29_bare", "wasm32", None, src, &["--lto", "none"]);
    assert!(bare.nm.contains("has_wasm_flag"));
    assert!(bare.nm.contains("has_wasm_family"));
    assert!(bare.nm.contains("has_wasm32_arch"));
    assert!(!bare.nm.contains("only_wasi_fn"));
    assert!(!bare.nm.contains("only_unix_fn"));

    let wasi = build_target_obj("wasm_29_wasi", "wasm32-wasi", None, src, &["--lto", "none"]);
    assert!(wasi.nm.contains("has_wasm_flag"));
    assert!(wasi.nm.contains("only_wasi_fn"));
    assert!(!wasi.nm.contains("only_unix_fn"));
}

#[test]
fn wasm_30_dispatch_cpu_clean_fallback_zero_x86_arm_intrinsics() {
    let src = r#"
module WasmNoTargetIntrinsics
no_alloc

pub def portable_crc(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(c, q)
    when aarch64("crc")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end

pub def portable_shuffle(t: u8x16, idx: u8x16) -> u8x16
  dispatch cpu
    when x86_64("ssse3")
      t.shuffle(idx)
    when aarch64("neon")
      t.shuffle(idx)
    else
      t.shuffle(idx)
  end
end
"#;
    let art = build_target_obj("wasm_30", "wasm32", None, src, &["-O2", "--lto", "none"]);
    assert!(!art.ir_unopt.contains("@llvm.x86."));
    assert!(!art.ir_unopt.contains("@llvm.aarch64."));
    assert_eq!(&art.obj_bytes[..4], b"\x00asm");
    assert!(art.nm.contains("portable_crc"));
    assert!(art.nm.contains("portable_shuffle"));
}

#[test]
fn wasm_31_llc_from_emitted_ll_produces_valid_wasm_obj() {
    let src = r#"
module WasmLlcRoundtrip
no_alloc

pub def dot2(a: f64x2, b: f64x2) -> Float64
  a.dot(b)
end
"#;
    let dir = TestDir::new("wasm_31");
    let dm_path = dir.write_dm("prog.dm", src);
    let ll_path = dir.file("out.ll");
    let dm_obj = dir.file("dm.o");
    let llc_obj = dir.file("llc.o");

    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "wasm32",
            "-O2",
            "--lto",
            "none",
            "--emit-llvm",
            ll_path.to_str().unwrap(),
            "-o",
            dm_obj.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build wasm32");
    assert!(
        out.status.success(),
        "dm build wasm32 failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let _ = run_tool_stdout(
        "llc",
        &[
            "-mtriple=wasm32-unknown-unknown",
            "-mattr=+simd128",
            "-filetype=obj",
            "-O2",
            ll_path.to_str().unwrap(),
            "-o",
            llc_obj.to_str().unwrap(),
        ],
    );
    let bytes = std::fs::read(&llc_obj).unwrap();
    assert_eq!(&bytes[..4], b"\x00asm");
    let dis = objdump_disasm(&llc_obj);
    assert_contains_any(&dis, &["f64x2.mul", "f64.mul"], "llc wasm32 f64x2/f64 mul");
}

#[test]
fn wasm_32_no_alloc_packet_and_checksum_zero_heap_symbols() {
    let src = r#"
module WasmNoAllocChecksum
no_alloc

import std.core.checksum
import std.core.mem

pub def wasm_ring_and_adler(b0: UInt8, b1: UInt8) -> UInt64
  rb = RingBuf64.new
  _ = rb.push!(b0)
  _ = rb.push!(b1)
  s1 = checksum.adler_step(1_u64, rb.pop_or_zero!.to_u64)
  checksum.adler_step(s1, rb.pop_or_zero!.to_u64)
end
"#;
    let art = build_target_obj("wasm_32", "wasm32", None, src, &["-O2", "--lto", "none"]);
    assert_eq!(&art.obj_bytes[..4], b"\x00asm");
    assert_no_heap_symbols_any_format(&art, "wasm32 no_alloc checksum/ringbuf");
}

// ============================================================================
// SECTION 4: `riscv64` (`riscv64-unknown-linux-gnu`) (Tests 33..=42)
// ============================================================================

#[test]
fn rv64_33_triple_datalayout_and_elf64_riscv_header() {
    let src = r#"
module Rv64Header
no_alloc

pub def add64(a: Int64, b: Int64) -> Int64 = a + b
"#;
    let art = build_target_obj("rv64_33", "riscv64", None, src, &["--lto", "none"]);
    assert!(art
        .ir_unopt
        .contains("target triple = \"riscv64-unknown-linux-gnu\""));
    let elf = art.elf_h.as_deref().unwrap();
    assert!(elf.contains("ELF64"), "expected ELF64:\n{elf}");
    assert!(elf.contains("RISC-V"), "expected RISC-V:\n{elf}");
    assert!(elf.contains("REL (Relocatable file)"), "expected REL:\n{elf}");

    let alias = build_target_obj("rv64_33_alias", "rv64", None, src, &["--lto", "none"]);
    assert!(alias.elf_h.as_deref().unwrap().contains("RISC-V"));
}

#[test]
fn rv64_34_scalar_int_and_fp_disasm() {
    let src = r#"
module Rv64Scalar
no_alloc

pub def rv_int(a: Int64, b: Int64, c: Int64) -> Int64
  (a + b + 7) * c ^ a
end

pub def rv_fp(x: Float64, y: Float64) -> Float64
  (x + y) * (x - y)
end
"#;
    let art = build_target_obj("rv64_34", "riscv64", None, src, &["-O2", "--lto", "none"]);
    let di = disasm_function_body(&art.disasm, "rv_int");
    assert_contains_any(&di, &["addi"], "riscv64 addi");
    assert_contains_any(&di, &["add"], "riscv64 add");
    assert_contains_any(&di, &["mul"], "riscv64 mul");
    assert_contains_any(&di, &["xor"], "riscv64 xor");
    assert_contains_any(&di, &["ret"], "riscv64 ret");

    let df = disasm_function_body(&art.disasm, "rv_fp");
    assert_contains_any(&df, &["fadd.d"], "riscv64 fadd.d");
    assert_contains_any(&df, &["fsub.d"], "riscv64 fsub.d");
    assert_contains_any(&df, &["fmul.d"], "riscv64 fmul.d");
}

#[test]
fn rv64_35_non_leaf_frame_sd_ld_call_disasm() {
    let src = r#"
module Rv64Frame
no_alloc

extern_spec("ext")
  def rv_hook(x: Int64) -> Int64 as "rv_hook"
end

pub def rv_caller(x: Int64) -> Int64
  a = trusted(reason: "extern call") do ext.rv_hook(x) end
  b = trusted(reason: "extern call") do ext.rv_hook(a + 1) end
  a + b
end
"#;
    let art = build_target_obj("rv64_35", "riscv64", None, src, &["-O2", "--lto", "none"]);
    let body = disasm_function_body(&art.disasm, "rv_caller");
    assert_contains_any(&body, &["sd"], "riscv64 frame sd");
    assert_contains_any(&body, &["ld"], "riscv64 frame ld");
    assert_contains_any(&body, &["addi"], "riscv64 sp adjustment addi");
    assert_contains_any(&body, &["call", "jal", "auipc"], "riscv64 call");
    assert_contains_any(&body, &["ret"], "riscv64 ret");
}

#[test]
fn rv64_36_structs_and_64bit_repr_c_layout() {
    let src = r#"
module Rv64Layout
no_alloc

#[repr(C, align(16))]
struct AlignedNode
  tag: UInt8
  ptr: RawPtr
end

pub def node_sz -> UInt64 = Mem.size_of[AlignedNode]()
pub def node_al -> UInt64 = Mem.align_of[AlignedNode]()
pub def read_ptr_tag(n: AlignedNode) -> UInt64 = n.tag.to_u64
"#;
    let art = build_target_obj("rv64_36", "riscv64", None, src, &["-O2", "--lto", "none"]);
    assert!(art.ir_opt.contains("ret i64 16"));
    assert_contains_any(
        &disasm_function_body(&art.disasm, "read_ptr_tag"),
        &["lbu", "lb"],
        "riscv64 struct field byte load",
    );
}

#[test]
fn rv64_37_atomics_amoadd_lr_sc_and_fence_disasm() {
    let src = r#"
module Rv64Atomics
no_alloc

pub def rv_atomic_add(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

pub def rv_atomic_cas(p: RawPtr, e: Int64, d: Int64) -> Bool
  Atomic.cas_i64(p, e, d)
end

pub def rv_fence
  Atomic.fence_seq_cst()
end
"#;
    let art = build_target_obj("rv64_37", "riscv64", None, src, &["-O2", "--lto", "none"]);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "rv_atomic_add"),
        &["amoadd.d"],
        "riscv64 amoadd.d",
    );
    let cas_d = disasm_function_body(&art.disasm, "rv_atomic_cas");
    assert_contains_any(&cas_d, &["lr.d"], "riscv64 lr.d");
    assert_contains_any(&cas_d, &["sc.d"], "riscv64 sc.d");
    assert_contains_any(
        &disasm_function_body(&art.disasm, "rv_fence"),
        &["fence"],
        "riscv64 fence",
    );
}

#[test]
fn rv64_38_mmio_volatile_preserved_at_o3_disasm() {
    let src = r#"
module Rv64MmioO3
no_alloc

pub def rv_mmio_seq(reg: RawPtr) -> UInt32
  Mem.volatile_write_u32(reg, 0x10_u32)
  Mem.volatile_write_u32(reg, 0x20_u32)
  Mem.volatile_write_u32(reg, 0x30_u32)
  Mem.volatile_write_u32(reg, 0x40_u32)
  a = Mem.volatile_read_u32(reg)
  b = Mem.volatile_read_u32(reg)
  c = Mem.volatile_read_u32(reg)
  a + b + c
end
"#;
    let art = build_target_obj("rv64_38", "riscv64", None, src, &["-O3", "--lto", "none"]);
    assert_eq!(art.ir_opt.matches("store volatile i32").count(), 4);
    assert_eq!(art.ir_opt.matches("load volatile i32").count(), 3);
    let body = disasm_function_body(&art.disasm, "rv_mmio_seq");
    let sw_n = body
        .lines()
        .filter(|l| l.contains("\tsw\t") || l.contains(" sw "))
        .count();
    let lw_n = body
        .lines()
        .filter(|l| l.contains("\tlw\t") || l.contains(" lw "))
        .count();
    assert!(sw_n >= 4, "expected >=4 RV64 sw at -O3, got {sw_n}:\n{body}");
    assert!(lw_n >= 3, "expected >=3 RV64 lw at -O3, got {lw_n}:\n{body}");
}

#[test]
fn rv64_39_bitops_and_dispatch_cpu_fallback() {
    let src = r#"
module Rv64BitOps
no_alloc

pub def rv_bits(x: UInt64) -> UInt64
  x.rotl(7_u64) ^ x.bswap + x.popcount + x.clz
end

pub def rv_crc_fallback(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(c, q)
    when aarch64("crc")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end
"#;
    let art = build_target_obj("rv64_39", "riscv64", None, src, &["-O2", "--lto", "none"]);
    assert!(!art.ir_unopt.contains("@llvm.x86."));
    assert!(!art.ir_unopt.contains("@llvm.aarch64."));
    assert!(art.nm.contains("rv_bits"));
    assert!(art.nm.contains("rv_crc_fallback"));
}

#[test]
fn rv64_40_cfg_arch_riscv64_and_freebsd_triple() {
    let src = r#"
module Rv64Cfg
no_alloc

#[cfg(arch = "riscv64")]
pub def only_rv64 -> Int64 = 64

#[cfg(arch = "rv64")]
pub def only_rv64_alias -> Int64 = 65

#[cfg(freebsd)]
pub def only_freebsd -> Int64 = 100

#[cfg(linux)]
pub def only_linux -> Int64 = 200
"#;
    let linux = build_target_obj("rv64_40_lin", "riscv64", None, src, &["--lto", "none"]);
    assert!(linux.nm.contains("only_rv64"));
    assert!(linux.nm.contains("only_rv64_alias"));
    assert!(linux.nm.contains("only_linux"));
    assert!(!linux.nm.contains("only_freebsd"));

    let bsd = build_target_obj(
        "rv64_40_bsd",
        "riscv64-unknown-freebsd",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(bsd
        .ir_unopt
        .contains("target triple = \"riscv64-unknown-freebsd\""));
    assert!(bsd.nm.contains("only_rv64"));
    assert!(bsd.nm.contains("only_freebsd"));
    assert!(!bsd.nm.contains("only_linux"));
}

#[test]
fn rv64_41_opt_levels_o0_o2_o3_and_emit_bc() {
    let src = r#"
module Rv64OptBc
no_alloc

pub def rv_sum_loop(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
    acc += i
    i += 1
  end
  acc
end
"#;
    for opt in ["-O0", "-O2", "-O3"] {
        let art = build_target_obj(
            &format!("rv64_41_{}", opt.trim_start_matches('-')),
            "riscv64",
            None,
            src,
            &[opt, "--lto", "none"],
        );
        assert!(art.elf_h.as_deref().unwrap().contains("RISC-V"));
        assert!(art.nm.contains("rv_sum_loop"));
    }

    let dir = TestDir::new("rv64_41_bc");
    let dm_path = dir.write_dm("prog.dm", src);
    let bc = dir.file("rv.bc");
    let o1 = dir.file("dm.o");
    let o2 = dir.file("llc.o");
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "riscv64",
            "-O2",
            "--emit-bc",
            bc.to_str().unwrap(),
            "-o",
            o1.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build rv64 emit-bc");
    assert!(out.status.success());
    let _ = run_tool_stdout(
        "llc",
        &[
            "-mtriple=riscv64-unknown-linux-gnu",
            "-filetype=obj",
            "-O2",
            bc.to_str().unwrap(),
            "-o",
            o2.to_str().unwrap(),
        ],
    );
    assert!(readelf_header(&o2).contains("RISC-V"));
}

#[test]
fn rv64_42_baremetal_no_alloc_uart_ringbuf_zero_heap_symbols() {
    let src = r#"
module Rv64BareMetalUart
no_alloc

import std.core.mem
import std.core.mmio

pub def rv64_uart_poll(dr: RawPtr, lsr: RawPtr) -> UInt8
  rb = RingBuf64.new
  st = mmio.volatile_read_u8_ptr(lsr)
  if (st & 1_u8) != 0_u8
    _ = rb.push!(mmio.volatile_read_u8_ptr(dr))
  end
  rb.pop_or_zero!
end
"#;
    let art = build_target_obj("rv64_42", "riscv64", None, src, &["-O2", "--lto", "none"]);
    assert!(art.elf_h.as_deref().unwrap().contains("ELF64"));
    assert!(art.elf_h.as_deref().unwrap().contains("RISC-V"));
    assert_no_heap_symbols_any_format(&art, "riscv64 bare-metal UART ringbuf");
}

// ============================================================================
// SECTION 5: Windows (`x86_64`, `x86`, `arm64`, MSVC & GNU) (Tests 43..=54)
// ============================================================================

#[test]
fn win_43_x86_64_msvc_triple_datalayout_and_coff_header() {
    let src = r#"
module Win64Msvc
no_alloc

pub def win_add(a: Int64, b: Int64) -> Int64 = a + b
"#;
    let a1 = build_target_obj("win_43_a", "windows", None, src, &["--lto", "none"]);
    let a2 = build_target_obj(
        "win_43_b",
        "x86_64",
        Some("windows"),
        src,
        &["--lto", "none"],
    );
    let a3 = build_target_obj(
        "win_43_c",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["--lto", "none"],
    );
    for (tag, art) in [("windows", a1), ("x86_64 --os windows", a2), ("triple", a3)] {
        assert!(
            art.ir_unopt
                .contains("target triple = \"x86_64-pc-windows-msvc\""),
            "[{tag}] expected x86_64-pc-windows-msvc triple"
        );
        assert!(art.ir_unopt.contains("e-m:w-"), "[{tag}] expected Win64 datalayout");
        assert!(
            art.readobj_h.contains("Format: COFF-x86-64"),
            "[{tag}] expected COFF-x86-64:\n{}",
            art.readobj_h
        );
    }
}

#[test]
fn win_44_x86_64_gnu_mingw_triple_and_coff_header() {
    let src = r#"
module Win64Gnu
no_alloc

pub def mingw_mul(a: Int64, b: Int64) -> Int64 = a * b
"#;
    let art = build_target_obj(
        "win_44",
        "x86_64-pc-windows-gnu",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(art
        .ir_unopt
        .contains("target triple = \"x86_64-pc-windows-gnu\""));
    assert!(art.readobj_h.contains("Format: COFF-x86-64"));
    assert!(art.nm.contains("mingw_mul"));
}

#[test]
fn win_45_win64_abi_integer_args_rcx_rdx_r8_r9_disasm() {
    let src = r#"
module Win64IntAbi
no_alloc

pub def win64_sum4(a: Int64, b: Int64, c: Int64, d: Int64) -> Int64
  (a + b) ^ (c + d)
end
"#;
    let art = build_target_obj(
        "win_45",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    let dis = disasm_function_body(&art.disasm, "win64_sum4");
    // Win64 ABI passes first 4 integer arguments in rcx, rdx, r8, r9 (NOT SysV rdi/rsi!)
    assert_contains_any(&dis, &["%rcx"], "Win64 arg1 %rcx");
    assert_contains_any(&dis, &["%rdx"], "Win64 arg2 %rdx");
    assert_contains_any(&dis, &["%r8"], "Win64 arg3 %r8");
    assert_contains_any(&dis, &["%r9"], "Win64 arg4 %r9");
    assert!(
        !dis.contains("%rdi") && !dis.contains("%rsi"),
        "Win64 leaf function must NOT read SysV %rdi/%rsi:\n{dis}"
    );
}

#[test]
fn win_46_win64_abi_float_args_xmm0_to_xmm3_disasm() {
    let src = r#"
module Win64FloatAbi
no_alloc

pub def win64_fsum4(a: Float64, b: Float64, c: Float64, d: Float64) -> Float64
  (a * b) + (c * d)
end
"#;
    let art = build_target_obj(
        "win_46",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    let dis = disasm_function_body(&art.disasm, "win64_fsum4");
    assert_contains_any(&dis, &["%xmm0"], "Win64 float arg1 %xmm0");
    assert_contains_any(&dis, &["%xmm1"], "Win64 float arg2 %xmm1");
    assert_contains_any(&dis, &["%xmm2"], "Win64 float arg3 %xmm2");
    assert_contains_any(&dis, &["%xmm3"], "Win64 float arg4 %xmm3");
    assert_contains_any(&dis, &["mulsd", "vmulsd"], "Win64 mulsd");
    assert_contains_any(&dis, &["addsd", "vaddsd"], "Win64 addsd");
}

#[test]
fn win_47_win64_abi_shadow_space_32bytes_on_non_leaf_call() {
    let src = r#"
module Win64ShadowSpace
no_alloc

extern_spec("winext")
  def win_callee(a: Int64, b: Int64) -> Int64 as "win_callee"
end

pub def win64_caller(x: Int64, y: Int64) -> Int64
  r = trusted(reason: "extern Win64 call") do winext.win_callee(x, y) end
  r + 1
end
"#;
    let art = build_target_obj(
        "win_47",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    let dis = disasm_function_body(&art.disasm, "win64_caller");
    // Win64 requires at least 32 bytes (0x20) shadow space + 8-byte alignment => `subq $0x28, %rsp`
    assert_contains_any(
        &dis,
        &["subq\t$0x28, %rsp", "subq $0x28, %rsp", "subq\t$0x38, %rsp", "subq\t$0x20, %rsp"],
        "Win64 32-byte shadow space allocation",
    );
    assert_contains_any(&dis, &["callq"], "Win64 callq");
}

#[test]
fn win_48_win64_extern_struct_sret_12byte_and_16byte_vs_8byte() {
    let src = r#"
module Win64ExternSret
no_alloc

#[repr(C)]
struct Small8
  a: Int32
  b: Int32
end

#[repr(C)]
struct Pair16
  a: Int64
  b: Int64
end

extern_spec("clib")
  def make_small8(x: Int32) -> Small8 as "make_small8"
  def make_pair16(x: Int64) -> Pair16 as "make_pair16"
end

pub def call_both(x: Int64) -> Int64
  s = trusted(reason: "extern abi test") do clib.make_small8(x.to_i32) end
  p = trusted(reason: "extern abi test") do clib.make_pair16(x) end
  s.a.to_i64 + p.a + p.b
end
"#;
    // On Win64: 8B struct returns in register (no sret), 16B struct MUST use sret (`ptr sret(%struct.Pair16)`)!
    let win = build_target_obj(
        "win_48_win",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(
        win.ir_unopt.contains("@make_pair16(ptr sret"),
        "expected Win64 sret for 16-byte struct:\n{}",
        win.ir_unopt
            .lines()
            .filter(|l| l.contains("make_small8") || l.contains("make_pair16"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        !win.ir_unopt.contains("@make_small8(ptr sret"),
        "expected Win64 direct register return for 8-byte struct"
    );

    // Contrast with SysV x86_64 Linux: 16B struct fits in 2 regs (no sret)!
    let sysv = build_target_obj("win_48_sysv", "x86_64", None, src, &["-O2", "--lto", "none"]);
    assert!(
        !sysv.ir_unopt.contains("@make_pair16(ptr sret"),
        "expected SysV x86_64 direct register return for 16-byte struct"
    );
}

#[test]
fn win_49_x86_32bit_windows_msvc_and_gnu_coff_i386() {
    let src = r#"
module Win32Coff
no_alloc

pub def win32_ptr_sz -> UInt64 = Mem.size_of[RawPtr]()
pub def win32_add(a: Int32, b: Int32) -> Int32 = a + b
"#;
    let msvc = build_target_obj("win_49_msvc", "win32", None, src, &["-O2", "--lto", "none"]);
    assert!(msvc
        .ir_unopt
        .contains("target triple = \"i686-pc-windows-msvc\""));
    assert!(msvc.ir_unopt.contains("e-m:x-"));
    assert!(msvc.ir_opt.contains("ret i64 4"));
    assert!(
        msvc.readobj_h.contains("Format: COFF-i386"),
        "expected COFF-i386:\n{}",
        msvc.readobj_h
    );

    let gnu = build_target_obj(
        "win_49_gnu",
        "i686-pc-windows-gnu",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(gnu
        .ir_unopt
        .contains("target triple = \"i686-pc-windows-gnu\""));
    assert!(gnu.readobj_h.contains("Format: COFF-i386"));
}

#[test]
fn win_50_arm64_windows_msvc_coff_arm64() {
    let src = r#"
module WinArm64
no_alloc

pub def win_arm64_math(a: Int64, b: Int64) -> Int64
  (a + b) * 3
end
"#;
    let art = build_target_obj(
        "win_50",
        "aarch64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(art
        .ir_unopt
        .contains("target triple = \"aarch64-pc-windows-msvc\""));
    assert!(art.ir_unopt.contains("e-m:w-"));
    assert!(
        art.readobj_h.contains("Format: COFF-ARM64"),
        "expected COFF-ARM64:\n{}",
        art.readobj_h
    );
    let body = disasm_function_body(&art.disasm, "win_arm64_math");
    assert_contains_any(&body, &["add"], "WinARM64 add");
    assert_contains_any(&body, &["ret"], "WinARM64 ret");
}

#[test]
fn win_51_cfg_windows_and_not_unix_branch_selection() {
    let src = r#"
module WinCfgSelect
no_alloc

#[cfg(windows)]
pub def win_flag_fn -> Int64 = 1

#[cfg(os = "windows")]
pub def win_os_fn -> Int64 = 2

#[cfg(family = "windows")]
pub def win_family_fn -> Int64 = 3

#[cfg(not(unix))]
pub def win_not_unix_fn -> Int64 = 4

#[cfg(unix)]
pub def unix_only_fn -> Int64 = 5

#[cfg(linux)]
pub def linux_only_fn -> Int64 = 6
"#;
    let art = build_target_obj(
        "win_51",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(art.nm.contains("win_flag_fn"));
    assert!(art.nm.contains("win_os_fn"));
    assert!(art.nm.contains("win_family_fn"));
    assert!(art.nm.contains("win_not_unix_fn"));
    assert!(!art.nm.contains("unix_only_fn"));
    assert!(!art.nm.contains("linux_only_fn"));
}

#[test]
fn win_52_simd_avx2_and_crc32c_dispatch_on_win64() {
    let src = r#"
module Win64SimdCrc
no_alloc

pub def win_simd_add(a: f32x4, b: f32x4) -> f32x4
  a + b
end

pub def win_crc64(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when x86_64("sse4.2")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end
"#;
    let art = build_target_obj(
        "win_52",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(art.readobj_h.contains("Format: COFF-x86-64"));
    assert_contains_any(
        &disasm_function_body(&art.disasm, "win_simd_add"),
        &["addps", "vaddps"],
        "Win64 SSE addps",
    );
    assert_contains_any(&art.disasm, &["crc32q"], "Win64 crc32q");
}

#[test]
fn win_53_mmio_volatile_and_atomics_on_win64() {
    let src = r#"
module Win64MmioAtomic
no_alloc

pub def win_mmio_4(p: RawPtr) -> UInt32
  Mem.volatile_write_u32(p, 1_u32)
  Mem.volatile_write_u32(p, 2_u32)
  Mem.volatile_write_u32(p, 3_u32)
  Mem.volatile_write_u32(p, 4_u32)
  Mem.volatile_read_u32(p)
end

pub def win_atomic_add(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end
"#;
    let art = build_target_obj(
        "win_53",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O3", "--lto", "none"],
    );
    assert_eq!(art.ir_opt.matches("store volatile i32").count(), 4);
    assert_contains_any(
        &disasm_function_body(&art.disasm, "win_atomic_add"),
        &["xaddq", "lock"],
        "Win64 atomic lock xaddq",
    );
}

#[test]
fn win_54_no_alloc_baremetal_zero_heap_symbols_coff() {
    let src = r#"
module Win64NoAlloc
no_alloc

import std.core.mem
import std.core.mmio

pub def win_noalloc_step(p: RawPtr, b: UInt8) -> UInt8
  rb = RingBuf64.new
  _ = rb.push!(b)
  v = rb.pop_or_zero!
  mmio.volatile_write_u8_ptr(p, v)
  v
end
"#;
    let art = build_target_obj(
        "win_54",
        "x86_64-pc-windows-msvc",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(art.readobj_h.contains("Format: COFF-x86-64"));
    assert_no_heap_symbols_any_format(&art, "Win64 COFF no_alloc");
}

// ============================================================================
// SECTION 6: macOS / Apple Darwin (`arm64` & `x86_64`) + FreeBSD (Tests 55..=66)
// ============================================================================

#[test]
fn macos_55_arm64_darwin_triple_datalayout_and_macho_header() {
    let src = r#"
module MacArm64
no_alloc

pub def mac_add(a: Int64, b: Int64) -> Int64 = a + b
"#;
    let a1 = build_target_obj("macos_55_a", "macos", None, src, &["--lto", "none"]);
    let a2 = build_target_obj("macos_55_b", "arm64", Some("macos"), src, &["--lto", "none"]);
    let a3 = build_target_obj(
        "macos_55_c",
        "aarch64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    for (tag, art) in [("macos", a1), ("arm64 --os macos", a2), ("triple", a3)] {
        assert!(
            art.ir_unopt
                .contains("target triple = \"aarch64-apple-darwin\""),
            "[{tag}] expected aarch64-apple-darwin triple"
        );
        assert!(art.ir_unopt.contains("e-m:o-"), "[{tag}] expected Mach-O datalayout");
        assert!(
            art.readobj_h.contains("Format: Mach-O arm64"),
            "[{tag}] expected Mach-O arm64:\n{}",
            art.readobj_h
        );
    }
}

#[test]
fn macos_56_x86_64_darwin_triple_datalayout_and_macho_header() {
    let src = r#"
module MacX64
no_alloc

pub def mac_x64_mul(a: Int64, b: Int64) -> Int64 = a * b
"#;
    let a1 = build_target_obj(
        "macos_56_a",
        "x86_64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    let a2 = build_target_obj(
        "macos_56_b",
        "x86_64",
        Some("macos"),
        src,
        &["--lto", "none"],
    );
    for (tag, art) in [("triple", a1), ("x86_64 --os macos", a2)] {
        assert!(
            art.ir_unopt
                .contains("target triple = \"x86_64-apple-darwin\""),
            "[{tag}] expected x86_64-apple-darwin triple"
        );
        assert!(art.ir_unopt.contains("e-m:o-"), "[{tag}] expected Mach-O datalayout");
        assert!(
            art.readobj_h.contains("Format: Mach-O 64-bit x86-64"),
            "[{tag}] expected Mach-O 64-bit x86-64:\n{}",
            art.readobj_h
        );
    }
}

#[test]
fn macos_57_darwin_leading_underscore_symbol_mangling() {
    let src = r#"
module MacSymMangle
no_alloc

pub def apple_exported_fn(x: Int64) -> Int64 = x + 42
"#;
    let arm = build_target_obj(
        "macos_57_arm",
        "aarch64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    let x64 = build_target_obj(
        "macos_57_x64",
        "x86_64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    // Mach-O ABI prefixes C/LLVM symbol names with a leading underscore `_`!
    assert!(
        arm.nm.contains("_dm_fn_apple_exported_fn"),
        "expected leading `_` Mach-O symbol on arm64:\n{}",
        arm.nm
    );
    assert!(
        x64.nm.contains("_dm_fn_apple_exported_fn"),
        "expected leading `_` Mach-O symbol on x86_64:\n{}",
        x64.nm
    );
}

#[test]
fn macos_58_arm64_darwin_calling_convention_and_neon_disasm() {
    let src = r#"
module MacArm64Neon
no_alloc

extern_spec("macext")
  def mac_hook(x: Int64) -> Int64 as "mac_hook"
end

pub def mac_nonleaf(x: Int64) -> Int64
  a = trusted(reason: "extern") do macext.mac_hook(x) end
  b = trusted(reason: "extern") do macext.mac_hook(a + 1) end
  a + b
end

pub def mac_neon_ops(a: f32x4, b: f32x4) -> f32x4
  (a + b) * a
end

pub def mac_neon_sat(a: u8x16, b: u8x16) -> u8x16
  saturating do a + b end
end
"#;
    let art = build_target_obj(
        "macos_58",
        "aarch64-apple-darwin",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    // On Mach-O arm64, the first function at offset 0x0 may be labeled `<ltmp0>` by llvm-objdump;
    // inspect the full Mach-O disassembly for all target instructions.
    assert_contains_any(&art.disasm, &["stp"], "Darwin ARM64 stp");
    assert_contains_any(&art.disasm, &["bl"], "Darwin ARM64 bl");
    assert_contains_any(&art.disasm, &["ldp"], "Darwin ARM64 ldp");
    assert_contains_any(&art.disasm, &["ret"], "Darwin ARM64 ret");

    let ndis = disasm_function_body(&art.disasm, "mac_neon_ops");
    assert_contains_any(&ndis, &["fadd"], "Darwin ARM64 NEON fadd");
    assert_contains_any(&ndis, &["fmul"], "Darwin ARM64 NEON fmul");

    let sdis = disasm_function_body(&art.disasm, "mac_neon_sat");
    assert_contains_any(&sdis, &["uqadd"], "Darwin ARM64 NEON uqadd");
}

#[test]
fn macos_59_x86_64_darwin_sysv_calling_convention_and_sse_disasm() {
    let src = r#"
module MacX64Sysv
no_alloc

pub def mac_sysv_sum(a: Int64, b: Int64, c: Int64) -> Int64
  (a + b) ^ c
end

pub def mac_sse_add(a: f64x2, b: f64x2) -> f64x2
  a + b
end
"#;
    let art = build_target_obj(
        "macos_59",
        "x86_64-apple-darwin",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    let sdis = disasm_function_body(&art.disasm, "mac_sysv_sum");
    // macOS x86_64 uses SysV AMD64 ABI (%rdi, %rsi, %rdx)
    assert_contains_any(&sdis, &["%rdi"], "macOS x86_64 arg1 %rdi");
    assert_contains_any(&sdis, &["%rsi"], "macOS x86_64 arg2 %rsi");
    assert_contains_any(&sdis, &["%rdx"], "macOS x86_64 arg3 %rdx");

    let vdis = disasm_function_body(&art.disasm, "mac_sse_add");
    assert_contains_any(&vdis, &["addpd", "vaddpd"], "macOS x86_64 addpd");
}

#[test]
fn macos_60_cfg_macos_darwin_unix_and_not_linux_selection() {
    let src = r#"
module MacCfgSelect
no_alloc

#[cfg(macos)]
pub def mac_flag -> Int64 = 1

#[cfg(darwin)]
pub def darwin_alias -> Int64 = 2

#[cfg(os = "macos")]
pub def mac_os -> Int64 = 3

#[cfg(unix)]
pub def mac_unix -> Int64 = 4

#[cfg(all(macos, arch = "aarch64"))]
pub def apple_silicon_only -> Int64 = 5

#[cfg(all(macos, arch = "x86_64"))]
pub def intel_mac_only -> Int64 = 6

#[cfg(linux)]
pub def linux_only -> Int64 = 7

#[cfg(windows)]
pub def win_only -> Int64 = 8
"#;
    let arm = build_target_obj(
        "macos_60_arm",
        "aarch64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(arm.nm.contains("mac_flag"));
    assert!(arm.nm.contains("darwin_alias"));
    assert!(arm.nm.contains("mac_os"));
    assert!(arm.nm.contains("mac_unix"));
    assert!(arm.nm.contains("apple_silicon_only"));
    assert!(!arm.nm.contains("intel_mac_only"));
    assert!(!arm.nm.contains("linux_only"));
    assert!(!arm.nm.contains("win_only"));

    let x64 = build_target_obj(
        "macos_60_x64",
        "x86_64-apple-darwin",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(x64.nm.contains("intel_mac_only"));
    assert!(!x64.nm.contains("apple_silicon_only"));
}

#[test]
fn macos_61_multiversion_and_dispatch_cpu_on_apple_silicon() {
    let src = r#"
module MacArm64MvCrc
no_alloc

#[multiversion("x86_64:avx2", "aarch64:neon", "aarch64:dotprod")]
pub def mac_mv_dot(a: i8x16, b: i8x16) -> Int32
  a.dot_i8x16(b)
end

pub def mac_crc(c: UInt32, q: UInt64) -> UInt32
  dispatch cpu
    when aarch64("crc")
      CryptoHw.crc32c_u64(c, q)
    else
      CryptoHw.crc32c_u64(c, q)
  end
end
"#;
    let art = build_target_obj(
        "macos_61",
        "aarch64-apple-darwin",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(art.nm.contains("mac_mv_dot__mv_base"));
    assert!(!art.nm.contains("mac_mv_dot__mv_0"));
    assert!(art.nm.contains("mac_mv_dot__mv_1"));
    assert!(art.nm.contains("mac_mv_dot__mv_2"));
    assert_contains_any(&art.disasm, &["crc32cx"], "Darwin ARM64 crc32cx");
}

#[test]
fn macos_62_atomics_and_volatile_mmio_on_arm64_darwin() {
    let src = r#"
module MacArm64AtomicMmio
no_alloc

pub def mac_atomic_add(p: RawPtr, d: Int64) -> Int64
  Atomic.fetch_add_i64(p, d)
end

pub def mac_mmio_burst(p: RawPtr) -> UInt32
  Mem.volatile_write_u32(p, 0x10_u32)
  Mem.volatile_write_u32(p, 0x20_u32)
  Mem.volatile_write_u32(p, 0x30_u32)
  Mem.volatile_write_u32(p, 0x40_u32)
  Mem.volatile_read_u32(p)
end
"#;
    let art = build_target_obj(
        "macos_62",
        "aarch64-apple-darwin",
        None,
        src,
        &["-O3", "--lto", "none"],
    );
    assert_eq!(art.ir_opt.matches("store volatile i32").count(), 4);
    assert_contains_any(&art.disasm, &["ldaddal"], "Darwin ARM64 LSE ldaddal");
}

#[test]
fn macos_63_no_alloc_zero_heap_symbols_macho_arm64_and_x86_64() {
    let src = r#"
module MacNoAlloc
no_alloc

import std.core.mem
import std.core.mmio

pub def mac_ring_step(p: RawPtr, b: UInt8) -> UInt8
  rb = RingBuf64.new
  _ = rb.push!(b)
  v = rb.pop_or_zero!
  mmio.volatile_write_u8_ptr(p, v)
  v
end
"#;
    let arm = build_target_obj(
        "macos_63_arm",
        "aarch64-apple-darwin",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(arm.readobj_h.contains("Format: Mach-O arm64"));
    assert_no_heap_symbols_any_format(&arm, "macOS arm64 no_alloc");

    let x64 = build_target_obj(
        "macos_63_x64",
        "x86_64-apple-darwin",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(x64.readobj_h.contains("Format: Mach-O 64-bit x86-64"));
    assert_no_heap_symbols_any_format(&x64, "macOS x86_64 no_alloc");
}

#[test]
fn freebsd_64_x86_64_and_arm64_elf64_and_cfg_freebsd() {
    let src = r#"
module FreeBsdTarget
no_alloc

#[cfg(freebsd)]
pub def bsd_only -> Int64 = 1

#[cfg(unix)]
pub def bsd_is_unix -> Int64 = 2

#[cfg(linux)]
pub def linux_excluded -> Int64 = 3
"#;
    let x64 = build_target_obj("freebsd_64_x64", "freebsd", None, src, &["--lto", "none"]);
    assert!(x64
        .ir_unopt
        .contains("target triple = \"x86_64-unknown-freebsd\""));
    assert!(x64.elf_h.as_deref().unwrap().contains("ELF64"));
    assert!(x64.nm.contains("bsd_only") && x64.nm.contains("bsd_is_unix"));
    assert!(!x64.nm.contains("linux_excluded"));

    let arm = build_target_obj(
        "freebsd_64_arm",
        "aarch64-unknown-freebsd",
        None,
        src,
        &["--lto", "none"],
    );
    assert!(arm
        .ir_unopt
        .contains("target triple = \"aarch64-unknown-freebsd\""));
    assert!(arm.elf_h.as_deref().unwrap().contains("AArch64"));
    assert!(arm.nm.contains("bsd_only"));
}

#[test]
fn macos_65_llc_macho_roundtrip_from_emitted_bc() {
    let src = r#"
module MacBcRoundtrip
no_alloc

pub def mac_vec_fma(a: f32x4, b: f32x4, c: f32x4) -> f32x4
  a.fma(b, c)
end
"#;
    let dir = TestDir::new("macos_65");
    let dm_path = dir.write_dm("prog.dm", src);
    let bc = dir.file("mac.bc");
    let o1 = dir.file("dm.o");
    let o2 = dir.file("llc.o");

    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "--target",
            "aarch64-apple-darwin",
            "-O2",
            "--lto",
            "none",
            "--emit-bc",
            bc.to_str().unwrap(),
            "-o",
            o1.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("dm build macos emit-bc");
    assert!(out.status.success());

    let _ = run_tool_stdout(
        "llc",
        &[
            "-mtriple=aarch64-apple-darwin",
            "-filetype=obj",
            "-O2",
            bc.to_str().unwrap(),
            "-o",
            o2.to_str().unwrap(),
        ],
    );
    let h = llvm_readobj_header(&o2);
    assert!(h.contains("Format: Mach-O arm64"), "expected Mach-O arm64:\n{h}");
    assert_contains_any(&objdump_disasm(&o2), &["fmla"], "Darwin ARM64 NEON fmla");
}

#[test]
fn cli_66_target_os_flag_matrix_and_invalid_target_rejection() {
    let src = r#"
module CliFlagMatrix
no_alloc

pub def id(x: Int64) -> Int64 = x
"#;
    let dir = TestDir::new("cli_66");
    let dm_path = dir.write_dm("prog.dm", src);

    for (target, os) in [
        ("arm64", "macos"),
        ("x86_64", "windows"),
        ("x86", "windows"),
        ("arm64", "freebsd"),
        ("wasm32", "wasi"),
    ] {
        let chk = Command::new(dm_bin())
            .current_dir(repo_root())
            .args(["check", "--target", target, "--os", os, dm_path.to_str().unwrap()])
            .output()
            .expect("dm check matrix");
        assert!(
            chk.status.success(),
            "dm check --target {target} --os {os} failed:\n{}",
            String::from_utf8_lossy(&chk.stderr)
        );
    }

    // Invalid target and invalid OS must fail cleanly with non-zero exit
    for bad_args in [
        vec!["check", "--target", "bogus_arch_999"],
        vec!["check", "--os", "plan9_bogus"],
    ] {
        let mut cmd = Command::new(dm_bin());
        cmd.current_dir(repo_root())
            .args(&bad_args)
            .arg(&dm_path);
        let res = cmd.output().expect("run dm check invalid");
        assert!(
            !res.status.success(),
            "expected failure for args {bad_args:?}"
        );
    }
}

// ============================================================================
// SECTION 7: Cross-Target Parity Matrix Across ALL 9 Targets (Tests 67..=75)
// ============================================================================

#[test]
fn parity_67_arithmetic_and_bitwise_all_9_targets() {
    let src = r#"
module ParityArithBits
no_alloc

pub def arith_mix(a: Int64, b: Int64) -> Int64
  s = saturating do a + b end
  (s - a) ^ (b * 3)
end

pub def u64_bitops(x: UInt64) -> UInt64
  x.rotl(11_u64) ^ x.rotr(5_u64) ^ x.bswap + x.popcount + x.clz + x.ctz
end

pub def fp_poly(x: Float64, y: Float64) -> Float64
  x * x + 2.0 * x * y + y * y
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p67_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert!(art.nm.contains("arith_mix"), "[{target}] missing arith_mix");
        assert!(art.nm.contains("u64_bitops"), "[{target}] missing u64_bitops");
        assert!(art.nm.contains("fp_poly"), "[{target}] missing fp_poly");
    }
}

#[test]
fn parity_68_structs_and_repr_c_alignment_all_9_targets() {
    let src = r#"
module ParityStructs
no_alloc

#[repr(C)]
struct Header
  version: UInt8
  flags: UInt16
  length: UInt32
  handle: RawPtr
end

#[repr(C, align(16))]
struct AlignedBlock
  lo: UInt64
  hi: UInt64
end

pub def hdr_size -> UInt64 = Mem.size_of[Header]()
pub def blk_size -> UInt64 = Mem.size_of[AlignedBlock]()
pub def blk_sum(b: AlignedBlock) -> UInt64 = b.lo + b.hi
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p68_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        // Header: version(1)+pad(1)+flags(2)+length(4) = 8; then RawPtr (4B on 32-bit -> 12B, 8B on 64-bit -> 16B)
        let is_32bit = matches!(target, "x86" | "arm32" | "wasm32" | "wasm32-wasi");
        if is_32bit {
            assert!(
                art.ir_opt.contains("ret i64 12"),
                "[{target}] expected 12-byte Header on 32-bit target:\n{}",
                art.ir_opt
            );
        } else {
            assert!(
                art.ir_opt.contains("ret i64 16"),
                "[{target}] expected 16-byte Header on 64-bit target:\n{}",
                art.ir_opt
            );
        }
        assert!(art.nm.contains("blk_sum"), "[{target}] missing blk_sum");
    }
}

#[test]
fn parity_69_dense_match_and_payload_enum_all_9_targets() {
    let src = r#"
module ParityMatchEnum
no_alloc

enum PacketKind = Empty | Ping(Int32) | Data(Int64, UInt32)

pub def score_packet(p: PacketKind) -> Int64
  match p
    when Empty then 0
    when Ping(seq) then seq.to_i64 * 2
    when Data(ts, len) then ts + len.to_i64
  end
end

pub def dense_lut(k: Int32) -> Int32
  match k
    when 0_i32 then 11_i32
    when 1_i32 then 22_i32
    when 2_i32 then 33_i32
    when 3_i32 then 44_i32
    when 4_i32 then 55_i32
    when _ then -1_i32
  end
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p69_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert!(art.nm.contains("score_packet"), "[{target}] missing score_packet");
        assert!(art.nm.contains("dense_lut"), "[{target}] missing dense_lut");
    }
}

#[test]
fn parity_70_simd_vectors_all_9_targets() {
    let src = r#"
module ParitySimd
no_alloc

pub def vec_f32_blend(a: f32x4, b: f32x4) -> f32x4
  (a + b) * f32x4.splat(0.5_f32)
end

pub def vec_i32_sum(a: i32x4, b: i32x4) -> Int32
  (a + b).sum
end

pub def vec_u8_sat_mask(a: u8x16, b: u8x16) -> UInt64
  s = saturating do a + b end
  (s == 255_u8).bitmask
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p70_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert!(art.ir_unopt.contains("<4 x float>"));
        assert!(art.ir_unopt.contains("<16 x i8>"));
        assert!(art.nm.contains("vec_u8_sat_mask"));
    }
}

#[test]
fn parity_71_atomics_and_fences_all_threaded_targets() {
    let src = r#"
module ParityAtomics
no_alloc

pub def atomic_inc32(p: RawPtr) -> Int32
  prev = Atomic.fetch_add_i32(p, 1_i32)
  Atomic.fence_seq_cst()
  prev
end

pub def atomic_cas32(p: RawPtr, e: Int32, d: Int32) -> Bool
  Atomic.cas_i32(p, e, d)
end
"#;
    let targets = [
        ("x86_64", "ELF64"),
        ("arm64", "ELF64"),
        ("x86", "ELF32"),
        ("arm32", "ELF32"),
        ("riscv64", "ELF64"),
        ("x86_64-pc-windows-msvc", "COFF-x86-64"),
        ("aarch64-apple-darwin", "Mach-O arm64"),
        ("x86_64-apple-darwin", "Mach-O 64-bit x86-64"),
    ];
    for (target, fmt) in targets {
        let art = build_target_obj(
            &format!("p71_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert!(art.ir_unopt.contains("atomicrmw add ptr"));
        assert!(art.ir_unopt.contains("cmpxchg ptr"));
        assert!(art.ir_unopt.contains("fence seq_cst"));
        assert!(art.nm.contains("atomic_inc32"));
        assert!(art.nm.contains("atomic_cas32"));
    }
}

#[test]
fn parity_72_volatile_mmio_preservation_all_9_targets() {
    let src = r#"
module ParityVolatileMmio
no_alloc

pub def mmio_4w_3r(reg: RawPtr) -> UInt32
  Mem.volatile_write_u32(reg, 10_u32)
  Mem.volatile_write_u32(reg, 20_u32)
  Mem.volatile_write_u32(reg, 30_u32)
  Mem.volatile_write_u32(reg, 40_u32)
  a = Mem.volatile_read_u32(reg)
  b = Mem.volatile_read_u32(reg)
  c = Mem.volatile_read_u32(reg)
  a ^ b ^ c
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p72_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O3", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert_eq!(
            art.ir_opt.matches("store volatile i32").count(),
            4,
            "[{target}] expected 4 volatile stores preserved at -O3"
        );
        assert_eq!(
            art.ir_opt.matches("load volatile i32").count(),
            3,
            "[{target}] expected 3 volatile loads preserved at -O3"
        );
    }
}

#[test]
fn parity_73_no_alloc_ringbuf_packet_parser_zero_heap_all_9_targets() {
    let src = r#"
module ParityBareMetalPacket
no_alloc

import std.core.mem
import std.core.mmio

pub def process_frame(frame: FixedArray[UInt8, 16], reg: RawPtr) -> UInt32
  rb = RingBuf64.new
  i: Size = 0_u64
  while i < 16_u64
    _ = rb.push!(frame[i])
    i += 1_u64
  end
  crc: UInt32 = 0xFFFFFFFF_u32
  while !rb.empty?
    b = rb.pop_or_zero!
    crc = dispatch cpu
      when x86_64("sse4.2")
        CryptoHw.crc32c_u8(crc, b)
      when aarch64("crc")
        CryptoHw.crc32c_u8(crc, b)
      else
        CryptoHw.crc32c_u8(crc, b)
    end
  end
  final_crc = crc ^ 0xFFFFFFFF_u32
  mmio.volatile_write_u32_ptr(reg, final_crc)
  final_crc
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p73_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert_no_heap_symbols_any_format(&art, &format!("{target} bare-metal packet parser"));
    }
}

#[test]
fn parity_74_cfg_conditional_matrix_all_os_and_arch_targets() {
    let src = r#"
module ParityCfgMatrix
no_alloc

#[cfg(arch = "x86_64")]
pub def tag_arch_x86_64 -> Int32 = 1_i32

#[cfg(arch = "aarch64")]
pub def tag_arch_aarch64 -> Int32 = 2_i32

#[cfg(arch = "x86")]
pub def tag_arch_x86 -> Int32 = 3_i32

#[cfg(arch = "arm32")]
pub def tag_arch_arm32 -> Int32 = 4_i32

#[cfg(arch = "riscv64")]
pub def tag_arch_riscv64 -> Int32 = 5_i32

#[cfg(arch = "wasm32")]
pub def tag_arch_wasm32 -> Int32 = 6_i32

#[cfg(os = "linux")]
pub def tag_os_linux -> Int32 = 10_i32

#[cfg(os = "windows")]
pub def tag_os_windows -> Int32 = 20_i32

#[cfg(os = "macos")]
pub def tag_os_macos -> Int32 = 30_i32

#[cfg(os = "wasi")]
pub def tag_os_wasi -> Int32 = 40_i32
"#;
    let matrix = [
        ("x86_64", "tag_arch_x86_64", Some("tag_os_linux")),
        ("arm64", "tag_arch_aarch64", Some("tag_os_linux")),
        ("x86", "tag_arch_x86", Some("tag_os_linux")),
        ("arm32", "tag_arch_arm32", Some("tag_os_linux")),
        ("riscv64", "tag_arch_riscv64", Some("tag_os_linux")),
        ("wasm32", "tag_arch_wasm32", None),
        ("wasm32-wasi", "tag_arch_wasm32", Some("tag_os_wasi")),
        ("x86_64-pc-windows-msvc", "tag_arch_x86_64", Some("tag_os_windows")),
        ("aarch64-apple-darwin", "tag_arch_aarch64", Some("tag_os_macos")),
    ];
    let all_arch_tags = [
        "tag_arch_x86_64",
        "tag_arch_aarch64",
        "tag_arch_x86",
        "tag_arch_arm32",
        "tag_arch_riscv64",
        "tag_arch_wasm32",
    ];
    let all_os_tags = ["tag_os_linux", "tag_os_windows", "tag_os_macos", "tag_os_wasi"];

    for (target, want_arch, want_os) in matrix {
        let art = build_target_obj(
            &format!("p74_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["--lto", "none"],
        );
        let has_exact_sym = |tag: &str| -> bool {
            let suffix = format!("dm_fn_{tag}");
            art.nm
                .lines()
                .any(|l| l.split_whitespace().last().is_some_and(|s| s.ends_with(&suffix)))
        };
        for tag in all_arch_tags {
            let present = has_exact_sym(tag);
            assert_eq!(
                present,
                tag == want_arch,
                "[{target}] arch tag `{tag}` expected={}: nm:\n{}",
                tag == want_arch,
                art.nm
            );
        }
        for tag in all_os_tags {
            let present = has_exact_sym(tag);
            let want = want_os == Some(tag);
            assert_eq!(
                present, want,
                "[{target}] os tag `{tag}` expected={want}: nm:\n{}",
                art.nm
            );
        }
    }
}

#[test]
fn parity_75_std_lowlevel_modules_cross_compile_all_9_targets() {
    let src = r#"
module ParityStdCore
no_alloc

import std.core.bits
import std.core.endian
import std.core.checksum
import std.core.mem
import std.core.mmio
import std.core.cpu
import std.core.simd

pub def std_core_all(x: UInt64) -> UInt64
  a = bits.rotl64(x, 7_u64)
  b = endian.pack_le_u16((x & 0xFF_u64), ((x >> 8_u64) & 0xFF_u64))
  c = checksum.adler_step(1_u64, x & 0xFF_u64)
  d = mem.align_up(x & 4095_u64, 16_u64)
  e = mmio.align_reg32_up(x & 4095_u64)
  f = cpu.backoff_next(x & 15_u64, 64_u64)
  g = simd.align16_down(x & 4095_u64)
  a ^ b ^ c ^ d ^ e ^ f ^ g
end
"#;
    for (target, fmt) in ALL_9_TARGETS {
        let art = build_target_obj(
            &format!("p75_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        assert_expected_format(&art, target, fmt);
        assert!(art.nm.contains("std_core_all"), "[{target}] missing std_core_all");
        assert_no_heap_symbols_any_format(&art, &format!("{target} std.core.* no_alloc"));
    }
}

#[test]
fn m0_dm01_freestanding_win64_chkstk_noimplicitfloat_and_zero_xmm() {
    let src = r#"
module Win64KmdFreestanding
freestanding

#[panic_handler]
def my_panic(msg: StrView, file: StrView, line: Int32) -> Never
  _ = (msg, file, line)
  while true
  end
end

#[export("KmdBigStack")]
pub def kmd_big_stack(out: RawPtr, seed: UInt64) -> UInt64
  mut buf: FixedArray[UInt64, 1024] = FixedArray.filled(0_u64)
  mut acc: UInt64 = seed
  mut i: Int64 = 0
  while i < 1024
    buf[i] = acc ^ i.to_u64
    acc = (acc * 131_u64) + buf[i]
    i += 1
  end
  trusted(reason: "write result to caller pointer") do
    Mem.volatile_write_u64(out, buf[1023])
  end
  acc
end
"#;
    let art = build_target_obj(
        "m0_dm01_win64_kmd",
        "x86_64-pc-windows-gnu",
        None,
        src,
        &["--freestanding", "-O3", "--lto", "none"],
    );
    // 1. Attribute groups #0 and #14 must carry probe-stack=__chkstk + noimplicitfloat, #11 must have noredzone.
    let attr0 = art
        .ir_unopt
        .lines()
        .find(|l| l.starts_with("attributes #0 ="))
        .expect("missing attributes #0");
    let attr11 = art
        .ir_unopt
        .lines()
        .find(|l| l.starts_with("attributes #11 ="))
        .expect("missing attributes #11");
    let attr14 = art
        .ir_unopt
        .lines()
        .find(|l| l.starts_with("attributes #14 ="))
        .expect("missing attributes #14");
    assert!(
        attr0.contains("\"probe-stack\"=\"__chkstk\"") && attr0.contains("noimplicitfloat"),
        "expected __chkstk + noimplicitfloat in #0: {attr0}"
    );
    assert!(
        attr14.contains("\"probe-stack\"=\"__chkstk\"") && attr14.contains("noimplicitfloat"),
        "expected __chkstk + noimplicitfloat in #14: {attr14}"
    );
    assert!(
        attr11.contains("noredzone"),
        "expected noredzone in #11: {attr11}"
    );

    // 2. Disassembly must probe stack via `__chkstk` (never `___chkstk_ms`) and emit ZERO XMM/YMM/ZMM/MM ops.
    let dis = disasm_function_body(&art.disasm, "KmdBigStack");
    assert!(
        art.nm.contains("__chkstk") && !art.nm.contains("___chkstk_ms"),
        "expected __chkstk and zero ___chkstk_ms in nm:\n{}",
        art.nm
    );
    for forbidden in ["%xmm", "%ymm", "%zmm", "%mm0", "%mm1"] {
        assert!(
            !art.disasm.contains(forbidden),
            "freestanding Win64 kernel .text must not contain `{forbidden}`:\n{dis}"
        );
    }
}

#[test]
fn m0_dm02_dm05_win32_i686_i64_align_8_and_offset_of() {
    let src = r#"
module Win32LayoutCheck
no_alloc

#[repr(C)]
struct Mixed64
  tag: UInt32
  val: UInt64
end

#[export("get_size")]
pub def get_size -> UInt64
  Mem.size_of[Mixed64]()
end

#[export("get_align")]
pub def get_align -> UInt64
  Mem.align_of[Mixed64]()
end

#[export("get_off_sym")]
pub def get_off_sym -> UInt64
  Mem.offset_of[Mixed64, :val]()
end

#[export("get_off_str")]
pub def get_off_str -> UInt64
  Mem.offset_of[Mixed64]("val")
end
"#;
    // Win32 (`i686-pc-windows-gnu`): UInt64 aligns to 8 -> size=16, align=8, offset(val)=8
    let win32 = build_target_obj(
        "m0_dm02_win32",
        "i686-pc-windows-gnu",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(
        win32.ir_opt.contains("define noundef i64 @get_size()") && win32.ir_opt.contains("ret i64 16"),
        "expected Win32 Mixed64 size == 16:\n{}",
        win32.ir_opt
    );
    assert!(
        win32.ir_opt.contains("define noundef i64 @get_align()") && win32.ir_opt.contains("ret i64 8"),
        "expected Win32 Mixed64 align == 8:\n{}",
        win32.ir_opt
    );
    // Both :val and "val" fold to 8 on Win32
    let off_sym_fn = win32
        .ir_opt
        .split("define ")
        .find(|s| s.contains("@get_off_sym()"))
        .expect("missing @get_off_sym");
    assert!(
        off_sym_fn.contains("ret i64 8"),
        "expected Win32 offset_of(:val) == 8:\n{off_sym_fn}"
    );
    let off_str_fn = win32
        .ir_opt
        .split("define ")
        .find(|s| s.contains("@get_off_str()"))
        .expect("missing @get_off_str");
    assert!(
        off_str_fn.contains("ret i64 8"),
        "expected Win32 offset_of(\"val\") == 8:\n{off_str_fn}"
    );

    // Linux 32-bit SysV (`x86`): UInt64 aligns to 4 -> size=12, align=4, offset(val)=4
    let lin32 = build_target_obj(
        "m0_dm02_lin32",
        "x86",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    let lin_size_fn = lin32
        .ir_opt
        .split("define ")
        .find(|s| s.contains("@get_size()"))
        .expect("missing @get_size");
    assert!(
        lin_size_fn.contains("ret i64 12"),
        "expected Linux i686 Mixed64 size == 12:\n{lin_size_fn}"
    );
    let lin_off_fn = lin32
        .ir_opt
        .split("define ")
        .find(|s| s.contains("@get_off_sym()"))
        .expect("missing @get_off_sym");
    assert!(
        lin_off_fn.contains("ret i64 4"),
        "expected Linux i686 offset_of(:val) == 4:\n{lin_off_fn}"
    );
}

#[test]
fn m0_dm03_stdcall_and_system_cc_win32_vs_win64() {
    let src = r#"
module Win32StdcallTest
no_alloc

extern_spec("win32lib", cc: :stdcall)
  def ext_add(a: UInt32, b: UInt32) -> UInt32 as "ExtAdd"
end

#[export("OpenAdapter10_2", cc: "stdcall")]
pub def open_adapter(a: UInt32, b: UInt32) -> UInt32
  a + b
end

#[extern_c(no_unwind, system)]
pub def sys_cb(x: UInt32, y: UInt32) -> UInt32
  x ^ y
end

#[export("CallIndirect", cc: :system)]
pub def call_indirect(fp: RawPtr, a: UInt32, b: UInt32) -> UInt32
  trusted(reason: "indirect stdcall/system ABI test") do
    r1 = win32lib.ext_add(a, b)
    r2 = Ffi.call_stdcall[UInt32](fp, r1, b)
    r3 = Ffi.call_system[UInt32](fp, r2, a)
    r3
  end
end
"#;
    // Win32 (`i686-pc-windows-gnu`): x86_stdcallcc everywhere + callee stack cleanup (`retl $8`)
    let win32 = build_target_obj(
        "m0_dm03_win32",
        "i686-pc-windows-gnu",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(
        win32.ir_unopt.contains("define x86_stdcallcc") && win32.ir_unopt.contains("@OpenAdapter10_2("),
        "expected x86_stdcallcc on OpenAdapter10_2:\n{}",
        win32.ir_unopt
    );
    assert!(
        win32.ir_unopt.contains("declare x86_stdcallcc i32 @ExtAdd(i32, i32)"),
        "expected x86_stdcallcc on extern_spec ExtAdd:\n{}",
        win32.ir_unopt
    );
    assert!(
        win32.ir_unopt.contains("call x86_stdcallcc i32 %"),
        "expected x86_stdcallcc on Ffi.call_stdcall/call_system:\n{}",
        win32.ir_unopt
    );
    let dis_open = disasm_function_body(&win32.disasm, "OpenAdapter10_2");
    assert_contains_any(
        &dis_open,
        &["retl\t$8", "retl $8", "ret\t$8", "ret $8", "retl\t$0x8", "ret\t$0x8"],
        "Win32 stdcall 2x u32 callee stack cleanup `retl $8`",
    );

    // Win64 (`x86_64-pc-windows-gnu`): NO x86_stdcallcc (unified Win64 ABI)
    let win64 = build_target_obj(
        "m0_dm03_win64",
        "x86_64-pc-windows-gnu",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    assert!(
        !win64.ir_unopt.contains("x86_stdcallcc"),
        "Win64 must NOT emit x86_stdcallcc:\n{}",
        win64.ir_unopt
    );
}

#[test]
fn m0_dm04_win_c_abi_small_struct_by_value_and_sret() {
    let src = r#"
module WinCAbiStructs
no_alloc

#[repr(C)]
struct Handle8
  lo: UInt32
  hi: UInt32
end

#[repr(C)]
struct Odd12
  a: UInt32
  b: UInt32
  c: UInt32
end

#[repr(C)]
struct Alloc16
  size: UInt64
  align: UInt64
end

#[export("TransformHandle")]
pub def transform_handle(h: Handle8, delta: UInt32) -> Handle8
  Handle8.new(lo: h.lo + delta, hi: h.hi ^ delta)
end

#[extern_c]
pub def make_odd12(x: UInt32) -> Odd12
  Odd12.new(a: x, b: x + 1_u32, c: x + 2_u32)
end

#[export("GetAlloc16")]
pub def get_alloc16(h: Handle8) -> Alloc16
  Alloc16.new(size: h.lo.to_u64, align: h.hi.to_u64)
end

#[export("DirectCaller")]
pub def direct_caller(v: UInt32) -> UInt64
  h = Handle8.new(lo: v, hi: 64_u32)
  h2 = transform_handle(h, 1_u32)
  o = make_odd12(h2.lo)
  a = get_alloc16(h2)
  a.size + a.align + o.c.to_u64
end
"#;
    for target in ["x86_64-pc-windows-gnu", "i686-pc-windows-gnu"] {
        let art = build_target_obj(
            &format!("m0_dm04_{}", target.replace('-', "_")),
            target,
            None,
            src,
            &["-O2", "--lto", "none"],
        );
        // 8-byte #[repr(C)] struct param & return pass as i64 register!
        assert!(
            art.ir_unopt.contains("define noundef i64 @TransformHandle(i64 noundef %arg_h, i32 noundef %arg_delta)"),
            "[{target}] expected 8B Handle8 param & ret in i64:\n{}",
            art.ir_unopt
        );
        // 12-byte non-pow2 #[repr(C)] struct on #[extern_c] uses ptr sret(%struct.Odd12) and NOT fastcc!
        let odd_line = art
            .ir_unopt
            .lines()
            .find(|l| l.starts_with("define ") && l.contains("@dm_fn_make_odd12("))
            .expect("missing @dm_fn_make_odd12 definition");
        assert!(
            !odd_line.contains("fastcc") && odd_line.contains("ptr sret(%struct.Odd12)"),
            "[{target}] expected non-fastcc sret(%struct.Odd12) on #[extern_c]:\n{odd_line}"
        );
        // 16-byte #[repr(C)] struct on #[export] uses ptr sret(%struct.Alloc16) and takes Handle8 as i64!
        let alloc_line = art
            .ir_unopt
            .lines()
            .find(|l| l.starts_with("define ") && l.contains("@GetAlloc16("))
            .expect("missing @GetAlloc16 definition");
        assert!(
            alloc_line.contains("ptr sret(%struct.Alloc16)") && alloc_line.contains("i64 noundef %arg_h"),
            "[{target}] expected sret(%struct.Alloc16) + i64 param on GetAlloc16:\n{alloc_line}"
        );
    }
}

#[test]
fn m0_dm06_ffi_fn_addr_zero_arg_safe_and_non_fastcc() {
    let src = r#"
module FfiFnAddrTest
no_alloc

#[repr(C)]
struct VTable
  pfn_zero: RawPtr
  pfn_add: RawPtr
end

def zero_cb -> UInt32
  42_u32
end

def add_cb(a: UInt32, b: UInt32) -> UInt32
  a + b
end

#[export("BuildAndInvoke")]
pub def build_and_invoke(x: UInt32) -> UInt32
  vt = VTable.new(pfn_zero: Ffi.fn_addr(zero_cb), pfn_add: Ffi.fn_addr(add_cb))
  trusted(reason: "invoke vtable callbacks") do
    z = Ffi.call[UInt32](vt.pfn_zero)
    Ffi.call[UInt32](vt.pfn_add, z, x)
  end
end
"#;
    let art = build_target_obj(
        "m0_dm06_win64",
        "x86_64-pc-windows-gnu",
        None,
        src,
        &["-O2", "--lto", "none"],
    );
    // zero_cb address must be stored as @dm_fn_zero_cb (not called directly inside VTable.new)
    assert!(
        art.ir_unopt.contains("store ptr @dm_fn_zero_cb"),
        "expected Ffi.fn_addr(zero_cb) to store @dm_fn_zero_cb:\n{}",
        art.ir_unopt
    );
    // Address-taken targets must NOT be fastcc!
    for sym in ["@dm_fn_zero_cb(", "@dm_fn_add_cb("] {
        let def_line = art
            .ir_unopt
            .lines()
            .find(|l| l.starts_with("define ") && l.contains(sym))
            .unwrap_or_else(|| panic!("missing definition for {sym}"));
        assert!(
            !def_line.contains("fastcc"),
            "address-taken `{sym}` must stay non-fastcc:\n{def_line}"
        );
    }
}
