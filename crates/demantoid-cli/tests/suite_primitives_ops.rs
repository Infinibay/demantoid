//! Exhaustive end-to-end integration test suite for Demantoid primitive types,
//! literals, arithmetic, saturating blocks, 128-bit math, bitwise/shift ops,
//! hardware bit intrinsics, IEEE-754 floating-point, exact casts, short-circuit
//! booleans, chained comparisons, ranges/`in`, and Char/Str/Bytes/String/UTF-8.
//!
//! Every test compiles a real Demantoid program with `dm build`, executes the
//! compiled native binary to verify exact runtime outputs, AND inspects both
//! emitted LLVM IR (`--emit-llvm-unopt` / `--emit-llvm`) and disassembled
//! x86_64 machine code (`llvm-objdump -d`) to confirm faithful lowering.

use std::fs;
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

struct TempPaths(Vec<PathBuf>);

impl Drop for TempPaths {
    fn drop(&mut self) {
        for p in &self.0 {
            let _ = fs::remove_file(p);
        }
    }
}

struct BuildOutput {
    unopt_ir: String,
    opt_ir: String,
    disasm: String,
    stdout: String,
}

/// Extract only user-compiled function bodies (`<main>:`, `<dm_*:`, `<__dm_*:`)
/// from full `llvm-objdump -d` output so instruction assertions never match
/// unrelated runtime or libc code.
fn extract_user_disasm(full_disasm: &str) -> String {
    let mut out = String::new();
    let mut keep = false;
    for line in full_disasm.lines() {
        if let Some(lt) = line.find('<') {
            if line.ends_with(">:") {
                let sym = &line[lt + 1..line.len() - 2];
                keep = sym == "main"
                    || sym.starts_with("dm_fn_")
                    || sym.starts_with("__dm_")
                    || sym.starts_with("dm_cpu_")
                    || sym.starts_with("dm_cpudisp_");
            }
        }
        if keep {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

fn run_objdump(bin: &Path, full_user_syms: bool) -> String {
    let mut cmd = Command::new("llvm-objdump");
    cmd.arg("-d");
    if !full_user_syms {
        cmd.arg("--disassemble-symbols=main");
    }
    cmd.arg(bin);
    let out = cmd.output().expect("failed to execute llvm-objdump");
    assert!(
        out.status.success(),
        "llvm-objdump failed on {}:\n{}",
        bin.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    let raw = String::from_utf8_lossy(&out.stdout).into_owned();
    if full_user_syms {
        extract_user_disasm(&raw)
    } else {
        raw
    }
}

fn build_and_run_opts(
    tag: &str,
    src: &str,
    extra_build_args: &[&str],
    run_args: &[&str],
    full_user_syms: bool,
) -> BuildOutput {
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("dm_prim_{pid}_{seq}_{tag}"));
    let dm_path = base.with_extension("dm");
    let unopt_ll = PathBuf::from(format!("{}_unopt.ll", base.display()));
    let opt_ll = PathBuf::from(format!("{}_opt.ll", base.display()));
    let bin_path = PathBuf::from(format!("{}_bin", base.display()));

    let _guard = TempPaths(vec![
        dm_path.clone(),
        unopt_ll.clone(),
        opt_ll.clone(),
        bin_path.clone(),
    ]);

    fs::write(&dm_path, src).expect("write temp .dm source");

    let mut build_cmd = Command::new(dm_bin());
    build_cmd.current_dir(repo_root()).args([
        "build",
        dm_path.to_str().unwrap(),
        "-O2",
        "--lto",
        "none",
        "--emit-llvm-unopt",
        unopt_ll.to_str().unwrap(),
        "--emit-llvm",
        opt_ll.to_str().unwrap(),
        "-o",
        bin_path.to_str().unwrap(),
    ]);
    for a in extra_build_args {
        build_cmd.arg(a);
    }

    let build_out = build_cmd.output().expect("run dm build");
    assert!(
        build_out.status.success(),
        "dm build failed for `{tag}`:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );

    let unopt_ir = fs::read_to_string(&unopt_ll).expect("read unopt LLVM IR");
    let opt_ir = fs::read_to_string(&opt_ll).expect("read opt LLVM IR");
    let disasm = run_objdump(&bin_path, full_user_syms);

    let run_out = Command::new(&bin_path)
        .args(run_args)
        .output()
        .expect("run compiled binary");
    assert!(
        run_out.status.success(),
        "compiled binary failed for `{tag}` (exit={:?}):\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );

    BuildOutput {
        unopt_ir,
        opt_ir,
        disasm,
        stdout: String::from_utf8_lossy(&run_out.stdout).into_owned(),
    }
}

fn build_and_run(tag: &str, src: &str) -> BuildOutput {
    build_and_run_opts(tag, src, &[], &[], false)
}

fn build_and_run_full_disasm(tag: &str, src: &str, extra_build_args: &[&str]) -> BuildOutput {
    build_and_run_opts(tag, src, extra_build_args, &[], true)
}

fn assert_ir_contains(ir: &str, needle: &str, ctx: &str) {
    assert!(
        ir.contains(needle),
        "expected LLVM IR to contain `{needle}` ({ctx}), got IR snippet:\n{}",
        &ir[..ir.len().min(3000)]
    );
}

fn assert_asm_contains_any(disasm: &str, candidates: &[&str], ctx: &str) {
    let found = candidates.iter().any(|c| disasm.contains(c));
    assert!(
        found,
        "expected x86_64 disassembly to contain one of {candidates:?} ({ctx}), got:\n{}",
        &disasm[..disasm.len().min(3500)]
    );
}

// ============================================================================
// SECTION 1: ALL SCALAR TYPES & LITERALS (15 tests)
// ============================================================================

#[test]
fn scalar_int8_literals_and_bounds() {
    let out = build_and_run(
        "scalar_int8",
        r###"
module ScalarInt8
def main -> Int64
  k = Env.args_count
  a: Int8 = -128_i8
  b: Int8 = 127_i8
  c: Int8 = 0x7F_i8
  d: Int8 = 0b0101_0101_i8
  e: Int8 = 0o177_i8
  z: Int8 = 0_i8
  dyn_v: Int8 = (k.to_i8) + 10_i8
  assert(Mem.size_of[Int8]() == 1_u64)
  assert(Mem.align_of[Int8]() == 1_u64)
  assert(b == c && c == e)
  assert(a < z && z < b)
  puts "#{a},#{b},#{d},#{z},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-128,127,85,0,11");
    assert_ir_contains(&out.unopt_ir, "add i8", "Int8 addition in IR");
    assert_asm_contains_any(&out.disasm, &["addb", "addl", "leal", "movsbl", "movsbq"], "Int8 add/sign-ext");
}

#[test]
fn scalar_int16_literals_and_bounds() {
    let out = build_and_run(
        "scalar_int16",
        r###"
module ScalarInt16
def main -> Int64
  k = Env.args_count
  lo: Int16 = -32768_i16
  hi: Int16 = 32_767_i16
  hex: Int16 = 0x7FFF_i16
  bin: Int16 = 0b0000_1111_0000_1111_i16
  oct: Int16 = 0o77777_i16
  dyn_v: Int16 = (k.to_i16) * 1000_i16
  assert(Mem.size_of[Int16]() == 2_u64)
  assert(Mem.align_of[Int16]() == 2_u64)
  assert(hi == hex && hi == oct)
  assert(lo < 0_i16 && 0_i16 < hi)
  puts "#{lo},#{hi},#{bin},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-32768,32767,3855,1000");
    assert_ir_contains(&out.unopt_ir, "mul i16", "Int16 mul in IR");
    assert_asm_contains_any(&out.disasm, &["imul", "movswl", "movswq", "shll"], "Int16 arithmetic");
}

#[test]
fn scalar_int32_literals_and_minmax() {
    let out = build_and_run(
        "scalar_int32",
        r###"
module ScalarInt32
def main -> Int64
  k = Env.args_count
  lo: Int32 = Int32::MIN
  hi: Int32 = Int32::MAX
  hex: Int32 = 0x7FFF_FFFF_i32
  bin: Int32 = 0b1010_0101_i32
  oct: Int32 = 0o755_i32
  dyn_v: Int32 = (k.to_i32) + 41_i32
  assert(Mem.size_of[Int32]() == 4_u64)
  assert(Mem.align_of[Int32]() == 4_u64)
  assert(hi == hex)
  assert(lo < -1_i32 && hi > 1_i32)
  puts "#{lo},#{hi},#{bin},#{oct},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-2147483648,2147483647,165,493,42");
    assert_ir_contains(&out.unopt_ir, "add i32", "Int32 add in IR");
    assert_asm_contains_any(&out.disasm, &["addl", "leal", "movslq"], "Int32 add");
}

#[test]
fn scalar_int64_literals_and_minmax() {
    let out = build_and_run(
        "scalar_int64",
        r###"
module ScalarInt64
def main -> Int64
  k = Env.args_count
  lo: Int64 = Int64::MIN
  hi: Int64 = Int64::MAX
  dec: Int64 = 1_000_000_000_000_i64
  hex: Int64 = 0x00FF_FFFF_FFFF_FFFF_i64
  bin: Int64 = 0b1111_0000_1111_0000
  oct: Int64 = 0o77_777_777
  dyn_v: Int64 = k * 9_000_000_000
  assert(Mem.size_of[Int64]() == 8_u64)
  assert(Mem.align_of[Int64]() == 8_u64)
  assert(lo < 0 && hi > 0)
  puts "#{lo},#{hi},#{dec},#{hex},#{bin},#{oct},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "-9223372036854775808,9223372036854775807,1000000000000,72057594037927935,61680,16777215,9000000000"
    );
    assert_ir_contains(&out.unopt_ir, "mul i64", "Int64 mul in IR");
    assert_asm_contains_any(&out.disasm, &["imulq", "movabsq"], "Int64 mul/imm64");
}

#[test]
fn scalar_int128_literals_and_minmax() {
    let out = build_and_run(
        "scalar_int128",
        r###"
module ScalarInt128
def main -> Int64
  k = Env.args_count
  lo: Int128 = Int128::MIN
  hi: Int128 = Int128::MAX
  big_pos: Int128 = 100_000_000_000_000_000_000_000_i128
  big_neg: Int128 = -100_000_000_000_000_000_000_000_i128
  dyn_v: Int128 = big_pos + k.to_i128
  assert(Mem.size_of[Int128]() == 16_u64)
  assert(Mem.align_of[Int128]() == 16_u64)
  assert(big_pos + big_neg == 0_i128)
  assert(lo < big_neg && big_pos < hi)
  puts "#{lo}|#{hi}|#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "-170141183460469231731687303715884105728|170141183460469231731687303715884105727|100000000000000000000001"
    );
    assert_ir_contains(&out.unopt_ir, "add i128", "Int128 add in IR");
    assert_asm_contains_any(&out.disasm, &["adcq", "addq"], "Int128 64-bit pair add");
}

#[test]
fn scalar_uint8_literals_and_minmax() {
    let out = build_and_run(
        "scalar_uint8",
        r###"
module ScalarUInt8
def main -> Int64
  k = Env.args_count
  lo: UInt8 = UInt8::MIN
  hi: UInt8 = UInt8::MAX
  hex: UInt8 = 0xFF_u8
  bin: UInt8 = 0b1010_0101_u8
  oct: UInt8 = 0o377_u8
  dyn_v: UInt8 = (k.to_u8) + 200_u8
  assert(Mem.size_of[UInt8]() == 1_u64)
  assert(Mem.align_of[UInt8]() == 1_u64)
  assert(lo == 0_u8 && hi == 255_u8 && hi == hex && hi == oct)
  puts "#{lo},#{hi},#{bin},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "0,255,165,201");
    assert_ir_contains(&out.unopt_ir, "add i8", "UInt8 add in IR");
    assert_asm_contains_any(&out.disasm, &["movzbl", "addb", "addl", "leal"], "UInt8 ops");
}

#[test]
fn scalar_uint16_literals_and_bounds() {
    let out = build_and_run(
        "scalar_uint16",
        r###"
module ScalarUInt16
def main -> Int64
  k = Env.args_count
  lo: UInt16 = 0_u16
  hi: UInt16 = 65_535_u16
  hex: UInt16 = 0xCAFE_u16
  bin: UInt16 = 0b1111_0000_1010_0101_u16
  oct: UInt16 = 0o177777_u16
  dyn_v: UInt16 = (k.to_u16) + 50_000_u16
  assert(Mem.size_of[UInt16]() == 2_u64)
  assert(Mem.align_of[UInt16]() == 2_u64)
  assert(hi == oct && lo < hex && hex < hi)
  puts "#{lo},#{hi},#{hex},#{bin},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "0,65535,51966,61605,50001");
    assert_ir_contains(&out.unopt_ir, "add i16", "UInt16 add in IR");
    assert_asm_contains_any(&out.disasm, &["movzwl", "addw", "addl", "leal"], "UInt16 ops");
}

#[test]
fn scalar_uint32_literals_and_minmax() {
    let out = build_and_run(
        "scalar_uint32",
        r###"
module ScalarUInt32
def main -> Int64
  k = Env.args_count
  lo: UInt32 = UInt32::MIN
  hi: UInt32 = UInt32::MAX
  hex: UInt32 = 0xDEAD_BEEF_u32
  bin: UInt32 = 0b1100_0011_1100_0011_u32
  oct: UInt32 = 0o37777777777_u32
  dyn_v: UInt32 = (k.to_u32) + 3_000_000_000_u32
  assert(Mem.size_of[UInt32]() == 4_u64)
  assert(Mem.align_of[UInt32]() == 4_u64)
  assert(lo == 0_u32 && hi == 4294967295_u32 && hi == oct)
  puts "#{lo},#{hi},#{hex},#{bin},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "0,4294967295,3735928559,50115,3000000001"
    );
    assert_ir_contains(&out.unopt_ir, "add i32", "UInt32 add in IR");
    assert_asm_contains_any(&out.disasm, &["addl", "leal"], "UInt32 add");
}

#[test]
fn scalar_uint64_literals_and_minmax() {
    let out = build_and_run(
        "scalar_uint64",
        r###"
module ScalarUInt64
def main -> Int64
  k = Env.args_count
  lo: UInt64 = UInt64::MIN
  hi: UInt64 = UInt64::MAX
  hex: UInt64 = 0xFFFF_FFFF_FFFF_FFFF_u64
  sz: UInt64 = 4_096_size
  usz: UInt64 = 8_192_usize
  dyn_v: UInt64 = (k.to_u64) + 0x8000_0000_0000_0000_u64
  assert(Mem.size_of[UInt64]() == 8_u64)
  assert(Mem.align_of[UInt64]() == 8_u64)
  assert(lo == 0_u64 && hi == hex)
  puts "#{lo},#{hi},#{sz},#{usz},#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "0,18446744073709551615,4096,8192,9223372036854775809"
    );
    assert_ir_contains(&out.unopt_ir, "add i64", "UInt64 add in IR");
    assert_asm_contains_any(&out.disasm, &["movabsq", "addq"], "UInt64 imm64/add");
}

#[test]
fn scalar_uint128_literals_and_minmax() {
    let out = build_and_run(
        "scalar_uint128",
        r###"
module ScalarUInt128
def main -> Int64
  k = Env.args_count
  lo: UInt128 = UInt128::MIN
  hi: UInt128 = UInt128::MAX
  pow64: UInt128 = 0x1_0000_0000_0000_0000_u128
  dyn_v: UInt128 = pow64 + k.to_u128
  assert(Mem.size_of[UInt128]() == 16_u64)
  assert(Mem.align_of[UInt128]() == 16_u64)
  assert(lo == 0_u128 && pow64 < hi)
  puts "#{lo}|#{hi}|#{dyn_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "0|340282366920938463463374607431768211455|18446744073709551617"
    );
    assert_ir_contains(&out.unopt_ir, "add i128", "UInt128 add in IR");
    assert_asm_contains_any(&out.disasm, &["addq", "adcq"], "UInt128 add");
}

#[test]
fn scalar_float16_and_bfloat16_literals() {
    let out = build_and_run(
        "scalar_f16_bf16",
        r###"
module ScalarF16Bf16
def main -> Int64
  k = Env.args_count
  h1: Float16 = 1.5_f16
  h2: Float16 = -2.25_f16
  h3: Float16 = 4_f16
  hd: Float16 = k.to_f16 + h1
  bf1: BFloat16 = 2.5_bf16
  bf2: BFloat16 = -0.5_bf16
  bf3: BFloat16 = 3_bf16
  bfd: BFloat16 = k.to_bf16 + bf1
  assert(Mem.size_of[Float16]() == 2_u64)
  assert(Mem.align_of[Float16]() == 2_u64)
  assert(Mem.size_of[BFloat16]() == 2_u64)
  assert(Mem.align_of[BFloat16]() == 2_u64)
  assert((h1 + h2 + h3).to_f64 == 3.25)
  assert((bf1 + bf2 + bf3).to_f64 == 5.0)
  puts "#{hd.to_f64},#{bfd.to_f64}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "2.5,3.5");
    assert_ir_contains(&out.unopt_ir, "to half", "Float16 literal/trunc in IR");
    assert_ir_contains(&out.unopt_ir, "to bfloat", "BFloat16 literal/trunc in IR");
    assert_ir_contains(&out.unopt_ir, "fadd half", "Float16 fadd in IR");
    assert_ir_contains(&out.unopt_ir, "fadd bfloat", "BFloat16 fadd in IR");
}

#[test]
fn scalar_float32_and_float64_literals_scientific() {
    let out = build_and_run(
        "scalar_f32_f64",
        r###"
module ScalarF32F64
def main -> Int64
  k = Env.args_count
  a32: Float32 = 1.25_f32
  b32: Float32 = 2_f32
  s32: Float32 = a32 + b32 + k.to_f32
  a64: Float64 = 1_000.5_f64
  sci_pos: Float64 = 2.5e3
  sci_neg: Float64 = 1.25e-2
  s64: Float64 = a64 + sci_pos + sci_neg + k.to_f64
  assert(Mem.size_of[Float32]() == 4_u64)
  assert(Mem.align_of[Float32]() == 4_u64)
  assert(Mem.size_of[Float64]() == 8_u64)
  assert(Mem.align_of[Float64]() == 8_u64)
  assert(s64 == 3501.5125)
  puts "#{s32.to_f64},#{s64}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "4.25,3501.51");
    assert_ir_contains(&out.unopt_ir, "fadd float", "Float32 fadd in IR");
    assert_ir_contains(&out.unopt_ir, "fadd double", "Float64 fadd in IR");
    assert_asm_contains_any(&out.disasm, &["addss", "vaddss"], "Float32 addss");
    assert_asm_contains_any(&out.disasm, &["addsd", "vaddsd"], "Float64 addsd");
}

#[test]
fn scalar_bool_literals_and_size() {
    let out = build_and_run(
        "scalar_bool",
        r###"
module ScalarBool
def main -> Int64
  k = Env.args_count
  t: Bool = true
  f: Bool = false
  dyn_t: Bool = k > 0
  dyn_f: Bool = k < 0
  assert(Mem.size_of[Bool]() == 1_u64)
  assert(Mem.align_of[Bool]() == 1_u64)
  assert(t == dyn_t && f == dyn_f && t != f)
  puts "#{t},#{f},#{dyn_t},#{dyn_f}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,false,true,false");
    assert_ir_contains(&out.unopt_ir, "i1", "Bool is i1 in IR");
    assert_asm_contains_any(&out.disasm, &["testq", "cmpq", "setg", "sets"], "Bool comparison");
}

#[test]
fn scalar_char_literals_escapes_and_unicode() {
    let out = build_and_run(
        "scalar_char",
        r###"
module ScalarChar
def main -> Int64
  a: Char = 'A'
  hex_a: Char = '\x41'
  nl: Char = '\n'
  tab: Char = '\t'
  cr: Char = '\r'
  nul: Char = '\0'
  accent: Char = 'é'
  greek: Char = 'λ'
  emoji: Char = '🚀'
  assert(Mem.size_of[Char]() == 4_u64)
  assert(Mem.align_of[Char]() == 4_u64)
  assert(a == hex_a)
  assert(nul < tab && tab < nl && nl < cr && cr < a && a < accent && accent < greek && greek < emoji)
  puts "#{a}|#{hex_a}|#{accent}|#{greek}|#{emoji}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "A|A|é|λ|🚀");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_char(ptr", "Char push in IR");
    assert_ir_contains(&out.unopt_ir, "i32 128640", "4-byte UTF-8 Char U+1F680 in IR");
}

#[test]
fn scalar_unit_type_and_void_functions() {
    let out = build_and_run(
        "scalar_unit",
        r###"
module ScalarUnit
def side_effect(mut acc: Int64, delta: Int64)
  acc += delta
end

def explicit_unit(mut acc: Int64) -> Unit
  acc *= 2
end

def main -> Int64
  x = Env.args_count * 5
  side_effect(mut x, 7)
  explicit_unit(mut x)
  puts "#{x}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "24");
    assert_ir_contains(&out.unopt_ir, "define internal void @dm_fn_side_effect", "Unit lowers to void");
    assert_ir_contains(&out.unopt_ir, "define internal void @dm_fn_explicit_unit", "explicit Unit lowers to void");
}

// ============================================================================
// SECTION 2: SIGNED/UNSIGNED ARITHMETIC, SATURATING BLOCKS, 128-BIT MATH (18 tests)
// ============================================================================

#[test]
fn arith_signed_i64_add_sub_mul_neg() {
    let out = build_and_run(
        "arith_i64_basic",
        r###"
module ArithI64Basic
def main -> Int64
  k = Env.args_count
  a = k * 17
  b = k * 5 - 12
  sum = a + b
  diff = a - b
  prod = a * b
  neg_a = -a
  abs_b = b.abs
  puts "#{sum},#{diff},#{prod},#{neg_a},#{abs_b}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "10,24,-119,-17,7");
    assert_ir_contains(&out.unopt_ir, "add i64", "add i64");
    assert_ir_contains(&out.unopt_ir, "sub i64", "sub i64");
    assert_ir_contains(&out.unopt_ir, "mul i64", "mul i64");
    assert_asm_contains_any(&out.disasm, &["imulq", "imul"], "x86_64 imul");
}

#[test]
fn arith_signed_i64_div_rem_negatives() {
    let out = build_and_run(
        "arith_i64_div_rem",
        r###"
module ArithI64DivRem
def main -> Int64
  k = Env.args_count
  p7 = k * 7
  n7 = -p7
  p2 = k * 2
  n2 = -p2
  q1 = n7 / p2
  r1 = n7 % p2
  q2 = p7 / n2
  r2 = p7 % n2
  q3 = n7 / n2
  r3 = n7 % n2
  q4 = p7 / p2
  r4 = p7 % p2
  assert(q1 * p2 + r1 == n7)
  assert(q2 * n2 + r2 == p7)
  assert(q3 * n2 + r3 == n7)
  assert(q4 * p2 + r4 == p7)
  puts "#{q1},#{r1},#{q2},#{r2},#{q3},#{r3},#{q4},#{r4}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-3,-1,-3,1,3,-1,3,1");
    assert_ir_contains(&out.unopt_ir, "sdiv i64", "signed sdiv i64");
    assert_ir_contains(&out.unopt_ir, "srem i64", "signed srem i64");
    assert_asm_contains_any(&out.disasm, &["idivq", "cqto"], "signed idivq");
}

#[test]
fn arith_unsigned_u64_add_sub_mul_div_rem() {
    let out = build_and_run(
        "arith_u64_div_rem",
        r###"
module ArithU64DivRem
def main -> Int64
  k = Env.args_count.to_u64
  # Value > Int64::MAX so signed division would give a completely wrong answer!
  big: UInt64 = 0xC000_0000_0000_0000_u64 + k
  d: UInt64 = k + 2_u64
  q = big / d
  r = big % d
  assert(q * d + r == big && r < d)
  puts "#{q},#{r}"
  0
end
"###,
    );
    // 0xC000_0000_0000_0001 = 13835058055282163713; / 3 = 4611686018427387904, % 3 = 1
    assert_eq!(out.stdout.trim(), "4611686018427387904,1");
    assert_ir_contains(&out.unopt_ir, "udiv i64", "unsigned udiv i64");
    assert_ir_contains(&out.unopt_ir, "urem i64", "unsigned urem i64");
    assert_asm_contains_any(&out.disasm, &["divq"], "unsigned divq");
}

#[test]
fn arith_narrow_signed_i8_i16_i32_ops() {
    let out = build_and_run(
        "arith_narrow_signed",
        r###"
module ArithNarrowSigned
def main -> Int64
  k = Env.args_count
  a8: Int8 = (-37_i8) * k.to_i8
  d8: Int8 = 5_i8 + k.to_i8 - 1_i8
  q8 = a8 / d8
  r8 = a8 % d8

  a16: Int16 = (-1000_i16) * k.to_i16
  d16: Int16 = 300_i16 + k.to_i16 - 1_i16
  q16 = a16 / d16
  r16 = a16 % d16

  a32: Int32 = (-100_000_i32) * k.to_i32
  d32: Int32 = 33_333_i32 + k.to_i32 - 1_i32
  q32 = a32 / d32
  r32 = a32 % d32

  puts "#{q8},#{r8}|#{q16},#{r16}|#{q32},#{r32}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-7,-2|-3,-100|-3,-1");
    assert_ir_contains(&out.unopt_ir, "sdiv i8", "sdiv i8");
    assert_ir_contains(&out.unopt_ir, "sdiv i16", "sdiv i16");
    assert_ir_contains(&out.unopt_ir, "sdiv i32", "sdiv i32");
    assert_asm_contains_any(&out.disasm, &["idivb", "idivw", "idivl"], "narrow signed idiv");
}

#[test]
fn arith_narrow_unsigned_u8_u16_u32_ops() {
    let out = build_and_run(
        "arith_narrow_unsigned",
        r###"
module ArithNarrowUnsigned
def main -> Int64
  k = Env.args_count
  # High bit set in all three narrow unsigned types!
  a8: UInt8 = 199_u8 + k.to_u8
  d8: UInt8 = 2_u8 + k.to_u8
  q8 = a8 / d8
  r8 = a8 % d8

  a16: UInt16 = 39_999_u16 + k.to_u16
  d16: UInt16 = 2_u16 + k.to_u16
  q16 = a16 / d16
  r16 = a16 % d16

  a32: UInt32 = 2_999_999_999_u32 + k.to_u32
  d32: UInt32 = 2_u32 + k.to_u32
  q32 = a32 / d32
  r32 = a32 % d32

  puts "#{q8},#{r8}|#{q16},#{r16}|#{q32},#{r32}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "66,2|13333,1|1000000000,0");
    assert_ir_contains(&out.unopt_ir, "udiv i8", "udiv i8");
    assert_ir_contains(&out.unopt_ir, "udiv i16", "udiv i16");
    assert_ir_contains(&out.unopt_ir, "udiv i32", "udiv i32");
    assert_asm_contains_any(&out.disasm, &["divb", "divw", "divl"], "narrow unsigned div");
}

#[test]
fn arith_wrapping_two_complement_semantics() {
    let out = build_and_run(
        "arith_wrapping",
        r###"
module ArithWrapping
def main -> Int64
  k = Env.args_count
  u8_hi: UInt8 = 255_u8
  u8_lo: UInt8 = 0_u8
  w_u8_add = u8_hi + k.to_u8
  w_u8_sub = u8_lo - k.to_u8

  u32_hi: UInt32 = UInt32::MAX
  w_u32_add = u32_hi + k.to_u32

  u64_hi: UInt64 = UInt64::MAX
  w_u64_add = u64_hi + k.to_u64

  i32_hi: Int32 = Int32::MAX
  w_i32_add = i32_hi + k.to_i32

  i64_hi: Int64 = Int64::MAX
  w_i64_add = i64_hi + k

  assert(w_u8_add == 0_u8 && w_u8_sub == 255_u8)
  assert(w_u32_add == 0_u32 && w_u64_add == 0_u64)
  assert(w_i32_add == Int32::MIN && w_i64_add == Int64::MIN)
  puts "#{w_u8_add},#{w_u8_sub},#{w_u32_add},#{w_u64_add},#{w_i32_add},#{w_i64_add}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "0,255,0,0,-2147483648,-9223372036854775808"
    );
    // Unverified arithmetic must NOT carry `nsw` or `nuw` so two's complement wrapping is well-defined
    assert_ir_contains(&out.unopt_ir, "add i8", "wrapping i8 add");
    assert_ir_contains(&out.unopt_ir, "add i64", "wrapping i64 add");
}

#[test]
fn arith_compound_assignment_ops() {
    let out = build_and_run(
        "arith_compound_assign",
        r###"
module ArithCompoundAssign
def main -> Int64
  x: Int64 = Env.args_count * 10
  x += 15
  x -= 5
  x *= 3
  x /= 4
  u: UInt32 = Env.args_count.to_u32 * 100_u32
  u += 20_u32
  u -= 10_u32
  u *= 2_u32
  u /= 11_u32
  f: Float64 = Env.args_count.to_f64 * 4.0
  f += 2.0
  f *= 1.5
  f -= 1.0
  f /= 2.0
  puts "#{x},#{u},#{f}"
  0
end
"###,
    );
    // x: 10 -> 25 -> 20 -> 60 -> 15
    // u: 100 -> 120 -> 110 -> 220 -> 20
    // f: 4.0 -> 6.0 -> 9.0 -> 8.0 -> 4.0
    assert_eq!(out.stdout.trim(), "15,20,4");
    assert_ir_contains(&out.unopt_ir, "sdiv i64", "compound /= i64");
    assert_ir_contains(&out.unopt_ir, "udiv i32", "compound /= u32");
    assert_ir_contains(&out.unopt_ir, "fdiv double", "compound /= f64");
}

#[test]
fn arith_saturating_block_u8_add_sub() {
    let out = build_and_run(
        "sat_u8",
        r###"
module SatU8
def main -> Int64
  k = Env.args_count.to_u8
  hi = saturating do
    (249_u8 + k) + 20_u8
  end
  lo = saturating do
    (k + 2_u8) - 10_u8
  end
  mid = saturating do
    (99_u8 + k) + 50_u8
  end
  mid_sub = saturating do
    (100_u8 + k) - 40_u8
  end
  puts "#{hi},#{lo},#{mid},#{mid_sub}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "255,0,150,61");
    assert_ir_contains(&out.unopt_ir, "@llvm.uadd.sat.i8", "uadd.sat.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.usub.sat.i8", "usub.sat.i8");
    assert_asm_contains_any(&out.disasm, &["cmov", "sbb", "setb", "setae"], "x86_64 sat lowering");
}

#[test]
fn arith_saturating_block_i8_add_sub() {
    let out = build_and_run(
        "sat_i8",
        r###"
module SatI8
def main -> Int64
  k = Env.args_count.to_i8
  pos_sat = saturating do
    (119_i8 + k) + 20_i8
  end
  neg_sat = saturating do
    (-119_i8 - k) + (-20_i8)
  end
  sub_neg_sat = saturating do
    (-119_i8 - k) - 20_i8
  end
  sub_pos_sat = saturating do
    (119_i8 + k) - (-20_i8)
  end
  mid = saturating do
    (10_i8 * k) - 25_i8
  end
  puts "#{pos_sat},#{neg_sat},#{sub_neg_sat},#{sub_pos_sat},#{mid}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "127,-128,-128,127,-15");
    assert_ir_contains(&out.unopt_ir, "@llvm.sadd.sat.i8", "sadd.sat.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.ssub.sat.i8", "ssub.sat.i8");
    assert_asm_contains_any(&out.disasm, &["cmov", "seto", "sar", "addb"], "x86_64 signed sat i8");
}

#[test]
fn arith_saturating_block_u32_i32_add_sub() {
    let out = build_and_run(
        "sat_i32_u32",
        r###"
module SatI32U32
def main -> Int64
  k = Env.args_count
  u_hi = saturating do
    (UInt32::MAX - 5_u32) + (k.to_u32 * 100_u32)
  end
  u_lo = saturating do
    (k.to_u32 * 5_u32) - 100_u32
  end
  s_hi = saturating do
    (Int32::MAX - 5_i32) + (k.to_i32 * 100_i32)
  end
  s_lo = saturating do
    (Int32::MIN + 5_i32) - (k.to_i32 * 100_i32)
  end
  puts "#{u_hi},#{u_lo},#{s_hi},#{s_lo}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "4294967295,0,2147483647,-2147483648");
    assert_ir_contains(&out.unopt_ir, "@llvm.uadd.sat.i32", "uadd.sat.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.usub.sat.i32", "usub.sat.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.sadd.sat.i32", "sadd.sat.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.ssub.sat.i32", "ssub.sat.i32");
    assert_asm_contains_any(&out.disasm, &["cmov", "sbb"], "x86_64 32-bit saturating");
}

#[test]
fn arith_saturating_block_u64_i64_add_sub() {
    let out = build_and_run(
        "sat_i64_u64",
        r###"
module SatI64U64
def main -> Int64
  k = Env.args_count
  u_hi = saturating do
    (UInt64::MAX - 3_u64) + (k.to_u64 * 10_u64)
  end
  u_lo = saturating do
    (k.to_u64 * 3_u64) - 10_u64
  end
  s_hi = saturating do
    (Int64::MAX - 3) + (k * 10)
  end
  s_lo = saturating do
    (Int64::MIN + 3) - (k * 10)
  end
  puts "#{u_hi},#{u_lo},#{s_hi},#{s_lo}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "18446744073709551615,0,9223372036854775807,-9223372036854775808"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.uadd.sat.i64", "uadd.sat.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.usub.sat.i64", "usub.sat.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.sadd.sat.i64", "sadd.sat.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.ssub.sat.i64", "ssub.sat.i64");
    assert_asm_contains_any(&out.disasm, &["cmovbq", "cmovaq", "cmovoq", "cmovnoq", "sbbq"], "x86_64 64-bit saturating");
}

#[test]
fn arith_saturating_block_i128_u128_add_sub() {
    let out = build_and_run(
        "sat_i128_u128",
        r###"
module Sat128
def main -> Int64
  k = Env.args_count
  u_hi = saturating do
    (UInt128::MAX - 5_u128) + (k.to_u128 * 100_u128)
  end
  u_lo = saturating do
    (k.to_u128 * 5_u128) - 100_u128
  end
  s_hi = saturating do
    (Int128::MAX - 5_i128) + (k.to_i128 * 100_i128)
  end
  s_lo = saturating do
    (Int128::MIN + 5_i128) - (k.to_i128 * 100_i128)
  end
  assert(u_hi == UInt128::MAX && u_lo == 0_u128)
  assert(s_hi == Int128::MAX && s_lo == Int128::MIN)
  puts "#{u_hi}|#{u_lo}|#{s_hi}|#{s_lo}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "340282366920938463463374607431768211455|0|170141183460469231731687303715884105727|-170141183460469231731687303715884105728"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.uadd.sat.i128", "uadd.sat.i128");
    assert_ir_contains(&out.unopt_ir, "@llvm.usub.sat.i128", "usub.sat.i128");
    assert_ir_contains(&out.unopt_ir, "@llvm.sadd.sat.i128", "sadd.sat.i128");
    assert_ir_contains(&out.unopt_ir, "@llvm.ssub.sat.i128", "ssub.sat.i128");
    assert_asm_contains_any(&out.disasm, &["adcq", "sbbq", "cmov"], "128-bit saturating");
}

#[test]
fn arith_sat_add_sat_sub_methods_and_std_bits() {
    let out = build_and_run(
        "sat_methods_std_bits",
        r###"
module SatMethodsStdBits
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  a = (250_u8).sat_add(k.to_u8 * 20_u8)
  b = (k.to_u8 * 3_u8).sat_sub(10_u8)
  c = (Int32::MAX - 2_i32).sat_add(k.to_i32 * 50_i32)
  d = bits.saturating_add(UInt64::MAX - 1_u64, k.to_u64 * 10_u64)
  e = bits.saturating_sub(k.to_u64 * 5_u64, 99_u64)
  f = bits.clamp(k.to_u64 * 500_u64, 10_u64, 100_u64)
  g = bits.div_ceil(k.to_u64 * 10_u64, 3_u64)
  h = bits.align_up(k.to_u64 * 65_u64, 64_u64)
  i = bits.align_down(k.to_u64 * 130_u64, 64_u64)
  puts "#{a},#{b},#{c},#{d},#{e},#{f},#{g},#{h},#{i}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "255,0,2147483647,18446744073709551615,0,100,4,128,128"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.uadd.sat.i8", "method sat_add u8");
    assert_ir_contains(&out.unopt_ir, "@llvm.usub.sat.i8", "method sat_sub u8");
    assert_ir_contains(&out.unopt_ir, "@llvm.sadd.sat.i32", "method sat_add i32");
}

#[test]
fn arith_u128_add_sub_carry_borrow() {
    let out = build_and_run(
        "arith_u128_add_sub",
        r###"
module ArithU128AddSub
def main -> Int64
  k = Env.args_count.to_u128
  a: UInt128 = 0xFFFF_FFFF_FFFF_FFFF_u128
  # Crosses 64-bit limb boundary (requires carry into upper 64 bits)
  sum = a + k
  # Crosses back across 64-bit limb boundary (requires borrow from upper 64 bits)
  back = sum - k
  # Wraparound at UInt128::MAX
  wrap = UInt128::MAX + k
  puts "#{sum}|#{back}|#{wrap}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "18446744073709551616|18446744073709551615|0"
    );
    assert_ir_contains(&out.unopt_ir, "add i128", "add i128");
    assert_ir_contains(&out.unopt_ir, "sub i128", "sub i128");
    assert_asm_contains_any(&out.disasm, &["adcq", "sbbq"], "x86_64 128-bit adc/sbb");
}

#[test]
fn arith_i128_signed_add_sub_neg_abs() {
    let out = build_and_run(
        "arith_i128_signed",
        r###"
module ArithI128Signed
def main -> Int64
  k = Env.args_count.to_i128
  base: Int128 = -100_000_000_000_000_000_000_i128
  v = base - k * 5_i128
  neg_v = -v
  abs_v = v.abs
  diff = v + neg_v
  assert(neg_v == abs_v && diff == 0_i128)
  assert(Int128::MIN < v && v < 0_i128 && abs_v < Int128::MAX)
  puts "#{v}|#{neg_v}|#{abs_v}|#{diff}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "-100000000000000000005|100000000000000000005|100000000000000000005|0"
    );
    assert_ir_contains(&out.unopt_ir, "sub i128 0,", "unary neg i128");
    assert_ir_contains(&out.unopt_ir, "icmp slt i128", "signed icmp i128");
    assert_asm_contains_any(&out.disasm, &["sbbq", "adcq", "negq"], "x86_64 i128 add/sub/neg");
}

#[test]
fn arith_u128_and_i128_mul() {
    let out = build_and_run(
        "arith_128_mul",
        r###"
module Arith128Mul
def main -> Int64
  k = Env.args_count
  ua: UInt128 = 1_000_000_000_000_000_000_u128 * k.to_u128
  ub: UInt128 = 1_000_000_000_000_000_000_u128 + k.to_u128 - 1_u128
  uprod = ua * ub

  ia: Int128 = -1_000_000_000_000_000_000_i128 * k.to_i128
  ib: Int128 = 2_000_000_000_000_000_000_i128
  iprod = ia * ib
  iprod_pos = ia * (-ib)

  puts "#{uprod}|#{iprod}|#{iprod_pos}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "1000000000000000000000000000000000000|-2000000000000000000000000000000000000|2000000000000000000000000000000000000"
    );
    assert_ir_contains(&out.unopt_ir, "mul i128", "mul i128");
    assert_asm_contains_any(&out.disasm, &["mulq", "imulq"], "x86_64 128-bit mulq/imulq");
}

#[test]
fn arith_u128_div_rem_runtime_udivti3() {
    let out = build_and_run(
        "arith_u128_div_rem",
        r###"
module ArithU128DivRem
def main -> Int64
  k = Env.args_count.to_u128
  n: UInt128 = (1_000_000_000_000_000_000_000_000_000_000_000_000_u128) + k * 7_u128
  d: UInt128 = 1_000_000_000_000_000_000_u128 + k - 1_u128
  q = n / d
  r = n % d
  assert(q * d + r == n && r < d)
  puts "#{q}|#{r}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "1000000000000000000|7");
    assert_ir_contains(&out.unopt_ir, "udiv i128", "udiv i128");
    assert_ir_contains(&out.unopt_ir, "urem i128", "urem i128");
    assert_asm_contains_any(
        &out.disasm,
        &["__udivti3", "__umodti3", "__udivmodti4"],
        "128-bit unsigned div/mod runtime helper call",
    );
}

#[test]
fn arith_i128_signed_div_rem_runtime_divti3() {
    let out = build_and_run(
        "arith_i128_div_rem",
        r###"
module ArithI128DivRem
def main -> Int64
  k = Env.args_count.to_i128
  n: Int128 = -100_000_000_000_000_000_000_000_000_000_i128 - k * 13_i128
  d: Int128 = 1_000_000_000_000_000_000_i128 + k - 1_i128
  q = n / d
  r = n % d
  assert(q * d + r == n)
  puts "#{q}|#{r}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-100000000000|-13");
    assert_ir_contains(&out.unopt_ir, "sdiv i128", "sdiv i128");
    assert_ir_contains(&out.unopt_ir, "srem i128", "srem i128");
    assert_asm_contains_any(
        &out.disasm,
        &["__divti3", "__modti3", "__divmodti4"],
        "128-bit signed div/mod runtime helper call",
    );
}

// ============================================================================
// SECTION 3: BITWISE, SHIFTS & HARDWARE BIT INTRINSICS (21 tests)
// ============================================================================

#[test]
fn bitwise_and_or_xor_all_widths() {
    let out = build_and_run(
        "bitwise_all_widths",
        r###"
module BitwiseAllWidths
def main -> Int64
  k = Env.args_count
  a8: UInt8 = 0xAA_u8 | k.to_u8
  b8: UInt8 = 0x0F_u8
  r8 = (a8 & b8) ^ 0x05_u8

  a16: UInt16 = 0xFF00_u16 | k.to_u16
  b16: UInt16 = 0x0FF0_u16
  r16 = (a16 & b16) | (a16 ^ b16)

  a32: UInt32 = 0xF0F0_0000_u32 | k.to_u32
  b32: UInt32 = 0x0F0F_FFFF_u32
  r32_and = a32 & b32
  r32_or = a32 | b32
  r32_xor = a32 ^ b32

  a64: UInt64 = 0xFFFF_0000_FFFF_0000_u64 | k.to_u64
  b64: UInt64 = 0x0000_FFFF_0000_FFFF_u64
  r64 = (a64 | b64) ^ (a64 & b64)

  a128: UInt128 = (0xFFFF_0000_u128 << 64_u128) | k.to_u128
  b128: UInt128 = (0x0000_FFFF_u128 << 64_u128) | 0x00FF_u128
  r128_and = a128 & b128
  r128_xor = a128 ^ b128

  puts "#{r8}|#{r16}|#{r32_and},#{r32_or},#{r32_xor}|#{r64}|#{r128_and}|#{(r128_xor >> 64_u128).to_u64}"
  0
end
"###,
    );
    // a8=0xAB, a8&0x0F=0x0B, 0x0B^0x05=0x0E=14
    // a16=0xFF01, b16=0x0FF0 -> (a&b)|(a^b) == a|b == 0xFFF1 = 65521
    // a32=0xF0F00001, b32=0x0F0FFFFF -> and=1, or=0xFFFFFFFF=4294967295, xor=0xFFFFFFFE=4294967294
    // a64=0xFFFF0000FFFF0001, b64=0x0000FFFF0000FFFF -> (a|b)^(a&b) == a^b == 0xFFFFFFFFFFFFFFFE = 18446744073709551614
    // r128_and = 1, (r128_xor >> 64) = 0xFFFFFFFF = 4294967295
    assert_eq!(
        out.stdout.trim(),
        "14|65521|1,4294967295,4294967294|18446744073709551614|1|4294967295"
    );
    assert_ir_contains(&out.unopt_ir, "and i8", "and i8");
    assert_ir_contains(&out.unopt_ir, "or i16", "or i16");
    assert_ir_contains(&out.unopt_ir, "xor i32", "xor i32");
    assert_ir_contains(&out.unopt_ir, "xor i64", "xor i64");
    assert_ir_contains(&out.unopt_ir, "xor i128", "xor i128");
    assert_asm_contains_any(&out.disasm, &["andl", "andq"], "x86_64 and");
    assert_asm_contains_any(&out.disasm, &["orl", "orq"], "x86_64 or");
    assert_asm_contains_any(&out.disasm, &["xorl", "xorq"], "x86_64 xor");
}

#[test]
fn bitwise_xor_mask_inversion_no_tilde() {
    let out = build_and_run(
        "bitwise_xor_invert",
        r###"
module BitwiseXorInvert
def main -> Int64
  k = Env.args_count
  # Demantoid has no unary `~`; bitwise NOT is expressed via XOR with all-1s mask
  x8: UInt8 = (0xA0_u8 + k.to_u8) ^ 0xFF_u8
  x16: UInt16 = (0x0F00_u16 + k.to_u16) ^ 0xFFFF_u16
  x32: UInt32 = (0xFFFF_0000_u32 + k.to_u32) ^ 0xFFFF_FFFF_u32
  x64: UInt64 = (0xFFFF_FFFF_0000_0000_u64 + k.to_u64) ^ 0xFFFF_FFFF_FFFF_FFFF_u64
  s64: Int64 = (k * 42) ^ -1
  x128: UInt128 = (UInt128::MAX - k.to_u128) ^ UInt128::MAX
  assert(s64 == -43)
  assert(x128 == 1_u128)
  puts "#{x8},#{x16},#{x32},#{x64},#{s64},#{x128}"
  0
end
"###,
    );
    // x8 = 0xA1 ^ 0xFF = 0x5E = 94
    // x16 = 0x0F01 ^ 0xFFFF = 0xF0FE = 61694
    // x32 = 0xFFFF0001 ^ 0xFFFFFFFF = 0x0000FFFE = 65534
    // x64 = 0xFFFFFFFF00000001 ^ 0xFFFFFFFFFFFFFFFF = 0x00000000FFFFFFFE = 4294967294
    assert_eq!(out.stdout.trim(), "94,61694,65534,4294967294,-43,1");
    assert_ir_contains(&out.unopt_ir, "xor i64", "XOR mask inversion in IR");
    assert_asm_contains_any(&out.disasm, &["notq", "notl", "xorq", "xorl"], "x86_64 not/xor");
}

#[test]
fn shift_signed_ashr_vs_unsigned_lshr_i64_u64() {
    let out = build_and_run(
        "shift_ashr_vs_lshr_64",
        r###"
module ShiftAshrVsLshr64
def main -> Int64
  k = Env.args_count
  # Signed Int64 right shift MUST be arithmetic (sign-extending)
  s_neg: Int64 = -16 * k
  s_sh1 = s_neg >> (k + 1)
  s_min = Int64::MIN >> (k * 63)
  s_m1 = (-k) >> 10

  # Unsigned UInt64 right shift MUST be logical (zero-extending)
  u_msb: UInt64 = 0x8000_0000_0000_0000_u64
  u_sh63 = u_msb >> (k.to_u64 * 63_u64)
  u_max = UInt64::MAX >> k.to_u64

  # Print before asserting so LLVM -O2 cannot constant-fold away sarq/shrq via post-assert equivalence
  puts "#{s_sh1},#{s_min},#{s_m1}|#{u_sh63},#{u_max}"
  assert(s_sh1 == -4 && s_min == -1 && s_m1 == -1)
  assert(u_sh63 == 1_u64 && u_max == 0x7FFF_FFFF_FFFF_FFFF_u64)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-4,-1,-1|1,9223372036854775807");
    assert_ir_contains(&out.unopt_ir, "ashr i64", "signed Int64 ashr");
    assert_ir_contains(&out.unopt_ir, "lshr i64", "unsigned UInt64 lshr");
    assert_asm_contains_any(&out.disasm, &["sarq"], "x86_64 signed sarq");
    assert_asm_contains_any(&out.disasm, &["shrq"], "x86_64 unsigned shrq");
}

#[test]
fn shift_signed_ashr_vs_unsigned_lshr_narrow_i8_i16_i32() {
    let out = build_and_run(
        "shift_narrow_ashr_lshr",
        r###"
module ShiftNarrowAshrLshr
def main -> Int64
  k = Env.args_count
  # Int8 vs UInt8
  s8: Int8 = (-128_i8) >> (k.to_i8 * 7_i8)
  u8: UInt8 = (128_u8) >> (k.to_u8 * 7_u8)
  # Int16 vs UInt16
  s16: Int16 = (-32768_i16) >> (k.to_i16 * 15_i16)
  u16: UInt16 = (32768_u16) >> (k.to_u16 * 15_u16)
  # Int32 vs UInt32
  s32: Int32 = Int32::MIN >> (k.to_i32 * 31_i32)
  u32: UInt32 = (0x8000_0000_u32) >> (k.to_u32 * 31_u32)

  puts "#{s8},#{u8}|#{s16},#{u16}|#{s32},#{u32}"
  assert(s8 == -1_i8 && u8 == 1_u8)
  assert(s16 == -1_i16 && u16 == 1_u16)
  assert(s32 == -1_i32 && u32 == 1_u32)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-1,1|-1,1|-1,1");
    assert_ir_contains(&out.unopt_ir, "ashr i8", "ashr i8");
    assert_ir_contains(&out.unopt_ir, "lshr i8", "lshr i8");
    assert_ir_contains(&out.unopt_ir, "ashr i16", "ashr i16");
    assert_ir_contains(&out.unopt_ir, "lshr i16", "lshr i16");
    assert_ir_contains(&out.unopt_ir, "ashr i32", "ashr i32");
    assert_ir_contains(&out.unopt_ir, "lshr i32", "lshr i32");
    assert_asm_contains_any(&out.disasm, &["sarb", "sarw", "sarl"], "x86_64 narrow sar");
    assert_asm_contains_any(&out.disasm, &["shrb", "shrw", "shrl"], "x86_64 narrow shr");
}

#[test]
fn shift_left_shl_all_widths_including_128() {
    let out = build_and_run(
        "shift_left_all",
        r###"
module ShiftLeftAll
def main -> Int64
  k = Env.args_count
  l8: UInt8 = (k.to_u8) << 7_u8
  l16: UInt16 = (k.to_u16) << 15_u16
  l32: UInt32 = (k.to_u32) << 31_u32
  l64: UInt64 = (k.to_u64) << 63_u64
  l128_a: UInt128 = (k.to_u128) << 64_u128
  l128_b: UInt128 = (k.to_u128) << (k.to_u128 * 80_u128)
  l128_c: UInt128 = (k.to_u128) << 127_u128
  assert(l8 == 128_u8 && l16 == 32768_u16 && l32 == 0x8000_0000_u32 && l64 == 0x8000_0000_0000_0000_u64)
  assert((l128_a >> 64_u128).to_u64 == 1_u64)
  assert((l128_b >> 80_u128).to_u64 == 1_u64)
  assert((l128_c >> 127_u128).to_u64 == 1_u64)
  puts "#{l8},#{l16},#{l32},#{l64}|#{l128_a}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "128,32768,2147483648,9223372036854775808|18446744073709551616"
    );
    assert_ir_contains(&out.unopt_ir, "shl i8", "shl i8");
    assert_ir_contains(&out.unopt_ir, "shl i64", "shl i64");
    assert_ir_contains(&out.unopt_ir, "shl i128", "shl i128");
    assert_asm_contains_any(&out.disasm, &["shlq", "shll", "shldq", "shlb"], "x86_64 shl/shld");
}

#[test]
fn shift_right_128bit_signed_and_unsigned() {
    let out = build_and_run(
        "shift_right_128",
        r###"
module ShiftRight128
def main -> Int64
  k = Env.args_count
  # Shift counts < 64, == 64, > 64, 127
  s_lt: Int128 = Int128::MIN >> (k.to_i128 * 4_i128)
  s_64: Int128 = Int128::MIN >> 64_i128
  s_127: Int128 = Int128::MIN >> (k.to_i128 * 127_i128)
  u_msb: UInt128 = 1_u128 << 127_u128
  u_lt: UInt128 = u_msb >> (k.to_u128 * 63_u128)
  u_64: UInt128 = u_msb >> 64_u128
  u_127: UInt128 = u_msb >> (k.to_u128 * 127_u128)

  puts "#{s_64}|#{s_127}|#{u_64}|#{u_127}|#{u_lt == (1_u128 << 64_u128)}|#{s_lt < 0_i128}"
  assert(s_127 == -1_i128 && u_127 == 1_u128)
  assert(s_64 == -9223372036854775808_i128)
  assert(u_64 == 9223372036854775808_u128)
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "-9223372036854775808|-1|9223372036854775808|1|true|true"
    );
    assert_ir_contains(&out.unopt_ir, "ashr i128", "ashr i128");
    assert_ir_contains(&out.unopt_ir, "lshr i128", "lshr i128");
    assert_asm_contains_any(&out.disasm, &["sarq", "shrq", "shrdq"], "x86_64 128-bit right shift");
}

#[test]
fn bits_popcount_u8_u16_u32_u64_u128() {
    let out = build_and_run_opts(
        "bits_popcount",
        r###"
module BitsPopcount
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  p0 = (k - 1).to_u64.popcount
  p8 = (0xA5_u8 | k.to_u8).popcount
  p16 = (0x5555_u16 + k.to_u16 - 1_u16).popcount
  p32 = (0xFFFF_0000_u32 | k.to_u32).popcount
  p64 = bits.popcount(0x5555_5555_5555_5555_u64 + k.to_u64 - 1_u64)
  p64_max = UInt64::MAX.popcount
  p128 = (UInt128::MAX - k.to_u128).popcount
  puts "#{p0},#{p8},#{p16},#{p32},#{p64},#{p64_max},#{p128}"
  0
end
"###,
        &["--features", "+popcnt"],
        &[],
        false,
    );
    // p0=0, 0xA5=10100101 (4 bits), 0x5555 (8 bits), 0xFFFF0001 (17 bits), 0x5555... (32 bits), MAX (64 bits), UInt128::MAX-1 (127 bits)
    assert_eq!(out.stdout.trim(), "0,4,8,17,32,64,127");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i8", "ctpop.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i16", "ctpop.i16");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i32", "ctpop.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i64", "ctpop.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i128", "ctpop.i128");
    assert_asm_contains_any(&out.disasm, &["popcntq", "popcntl"], "x86_64 popcnt instruction");
}

#[test]
fn bits_clz_u8_u16_u32_u64_u128() {
    let out = build_and_run_opts(
        "bits_clz",
        r###"
module BitsClz
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  z = (k - 1).to_u64
  c8_z = (0_u8 + z.to_u8).clz
  c8_v = (0x10_u8 | z.to_u8).clz
  c16_v = (0x0100_u16 | z.to_u16).clz
  c32_v = (0x0080_0000_u32 | z.to_u32).clz
  c64_z = bits.clz(z)
  c64_1 = bits.clz(k.to_u64)
  c64_msb = bits.clz(0x8000_0000_0000_0000_u64 | z)
  c128_z = (z.to_u128).clz
  c128_1 = (k.to_u128).clz
  puts "#{c8_z},#{c8_v},#{c16_v},#{c32_v},#{c64_z},#{c64_1},#{c64_msb},#{c128_z},#{c128_1}"
  0
end
"###,
        &["--features", "+lzcnt"],
        &[],
        false,
    );
    assert_eq!(out.stdout.trim(), "8,3,7,8,64,63,0,128,127");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctlz.i8", "ctlz.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctlz.i64", "ctlz.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctlz.i128", "ctlz.i128");
    assert_asm_contains_any(&out.disasm, &["lzcntq", "lzcntl", "bsrq", "bsrl"], "x86_64 lzcnt/bsr");
}

#[test]
fn bits_ctz_u8_u16_u32_u64_u128() {
    let out = build_and_run_opts(
        "bits_ctz",
        r###"
module BitsCtz
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  z = (k - 1).to_u64
  t8_z = z.to_u8.ctz
  t8_v = (0x20_u8 | z.to_u8).ctz
  t16_v = (0x0400_u16 | z.to_u16).ctz
  t32_v = (0x0010_0000_u32 | z.to_u32).ctz
  t64_z = bits.ctz(z)
  t64_1 = bits.ctz(k.to_u64)
  t64_msb = bits.ctz(0x8000_0000_0000_0000_u64 | z)
  t128_z = z.to_u128.ctz
  t128_hi = (k.to_u128 << 70_u128).ctz
  puts "#{t8_z},#{t8_v},#{t16_v},#{t32_v},#{t64_z},#{t64_1},#{t64_msb},#{t128_z},#{t128_hi}"
  0
end
"###,
        &["--features", "+bmi"],
        &[],
        false,
    );
    assert_eq!(out.stdout.trim(), "8,5,10,20,64,0,63,128,70");
    assert_ir_contains(&out.unopt_ir, "@llvm.cttz.i8", "cttz.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.cttz.i64", "cttz.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.cttz.i128", "cttz.i128");
    assert_asm_contains_any(&out.disasm, &["tzcntq", "tzcntl", "bsfq", "bsfl"], "x86_64 tzcnt/bsf");
}

#[test]
fn bits_bswap_u16_u32_u64_u128() {
    let out = build_and_run(
        "bits_bswap",
        r###"
module BitsBswap
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  s16 = (0x1233_u16 + k.to_u16).bswap
  s32 = bits.bswap32(0x1234_5677_u32 + k.to_u32)
  s64 = bits.bswap64(0x0102_0304_0506_0707_u64 + k.to_u64)
  s128 = (0x0102_0304_0506_0708_090A_0B0C_0D0E_0F0F_u128 + k.to_u128).bswap
  puts "#{s16}|#{s32}|#{s64}|#{(s128 >> 64_u128).to_u64}"
  assert(s16 == 0x3412_u16)
  assert(s32 == 0x7856_3412_u32)
  assert(s64 == 0x0807_0605_0403_0201_u64)
  assert(s128 == 0x100F_0E0D_0C0B_0A09_0807_0605_0403_0201_u128)
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "13330|2018915346|578437695752307201|1157159078456920585"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.bswap.i16", "bswap.i16");
    assert_ir_contains(&out.unopt_ir, "@llvm.bswap.i32", "bswap.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.bswap.i64", "bswap.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.bswap.i128", "bswap.i128");
    assert_asm_contains_any(&out.disasm, &["bswapq", "bswapl"], "x86_64 bswap");
}

#[test]
fn bits_bitreverse_u8_u16_u32_u64_u128() {
    let out = build_and_run(
        "bits_bitreverse",
        r###"
module BitsBitreverse
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  r8 = (0x80_u8 + k.to_u8 - 1_u8).bit_reverse
  r16 = (0x8000_u16 + k.to_u16 - 1_u16).bit_reverse
  r32 = bits.bit_reverse32(0x8000_0001_u32 + k.to_u32 - 1_u32)
  r64 = bits.reverse64(0x8000_0000_0000_0001_u64 + k.to_u64 - 1_u64)
  v64 = 0x1234_5678_9ABC_DEF0_u64 ^ k.to_u64
  assert(v64.bit_reverse.bit_reverse == v64)
  r128 = (1_u128 << 127_u128).bit_reverse
  assert(r8 == 1_u8 && r16 == 1_u16 && r32 == 0x8000_0001_u32 && r64 == 0x8000_0000_0000_0001_u64 && r128 == 1_u128)
  puts "#{r8},#{r16},#{r32},#{r64},#{r128}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "1,1,2147483649,9223372036854775809,1"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.bitreverse.i8", "bitreverse.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.bitreverse.i16", "bitreverse.i16");
    assert_ir_contains(&out.unopt_ir, "@llvm.bitreverse.i32", "bitreverse.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.bitreverse.i64", "bitreverse.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.bitreverse.i128", "bitreverse.i128");
}

#[test]
fn bits_rotl_rotr_u8_u16_u32_u64_u128() {
    let out = build_and_run(
        "bits_rotate",
        r###"
module BitsRotate
import std.core.bits as bits

def main -> Int64
  k = Env.args_count
  r8l = (0x81_u8).rotl(k.to_u8)
  r8r = r8l.rotr(k.to_u8)
  r16l = (0x1234_u16).rotl(k.to_u16 * 4_u16)
  r32l = bits.rotl32(0x1234_5678_u32, k.to_u32 * 8_u32)
  r32r = bits.rotr32(r32l, k.to_u32 * 8_u32)
  r64l = bits.rotl64(0x0123_4567_89AB_CDEF_u64, k.to_u64 * 8_u64)
  r64r = bits.rotr64(r64l, k.to_u64 * 8_u64)
  r128l = (1_u128).rotl(k.to_u128 * 127_u128)
  r128r = r128l.rotr(k.to_u128 * 127_u128)
  assert(r8l == 3_u8 && r8r == 0x81_u8)
  assert(r16l == 0x2341_u16)
  assert(r32l == 0x3456_7812_u32 && r32r == 0x1234_5678_u32)
  assert(r64l == 0x2345_6789_ABCD_EF01_u64 && r64r == 0x0123_4567_89AB_CDEF_u64)
  assert(r128l == (1_u128 << 127_u128) && r128r == 1_u128)
  puts "#{r8l}|#{r16l}|#{r32l}|#{r64l}|#{r128r}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "3|9025|878082066|2541551405711093505|1"
    );
    assert_ir_contains(&out.unopt_ir, "@llvm.fshl.i8", "fshl.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.fshr.i8", "fshr.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.fshl.i32", "fshl.i32");
    assert_ir_contains(&out.unopt_ir, "@llvm.fshl.i64", "fshl.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.fshr.i64", "fshr.i64");
    assert_asm_contains_any(&out.disasm, &["rolq", "roll", "rolw", "rolb"], "x86_64 rol");
    assert_asm_contains_any(&out.disasm, &["rorq", "rorl", "rorw", "rorb"], "x86_64 ror");
}

#[test]
fn bits_pext_pdep_bmi2_and_portable() {
    let out = build_and_run_full_disasm(
        "bits_pext_pdep",
        r###"
module BitsPextPdep
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  x = 0x1234_5678_9ABC_DEF0_u64 | k
  # Extract even bits via std.core.bits (uses `dispatch cpu when x86_64("bmi2")`)
  m_even = 0x5555_5555_5555_5555_u64
  ex = bits.pext64(x, m_even)
  dep = bits.pdep64(ex, m_even)
  assert(dep == (x & m_even))
  # Edge masks: 0 and all-ones
  assert(bits.pext64(x, 0_u64) == 0_u64)
  assert(bits.pdep64(x, 0_u64) == 0_u64)
  assert(bits.pext64(x, UInt64::MAX) == x)
  assert(bits.pdep64(x, UInt64::MAX) == x)
  # Known bit-pattern test
  e1 = bits.pext64(0b1011_0101_u64, 0b1111_0000_u64)
  d1 = bits.pdep64(0b1011_u64, 0b1111_0000_u64)
  assert(e1 == 0b1011_u64 && d1 == 0b1011_0000_u64)
  # Portable fallback direct call (outside bmi2 target_feature) must match identically!
  assert(x.pext(m_even) == ex && ex.pdep(m_even) == dep)
  puts "#{e1},#{d1},#{ex == x.pext(m_even)}"
  0
end
"###,
        &[],
    );
    assert_eq!(out.stdout.trim(), "11,176,true");
    assert_ir_contains(&out.unopt_ir, "@llvm.x86.bmi.pext.64", "BMI2 pext intrinsic");
    assert_ir_contains(&out.unopt_ir, "@llvm.x86.bmi.pdep.64", "BMI2 pdep intrinsic");
    assert_asm_contains_any(&out.disasm, &["pextq"], "x86_64 pextq in bmi2 dispatch helper");
    assert_asm_contains_any(&out.disasm, &["pdepq"], "x86_64 pdepq in bmi2 dispatch helper");
}

#[test]
fn bits_clmul64_pclmulqdq_and_portable() {
    let out = build_and_run_full_disasm(
        "bits_clmul64",
        r###"
module BitsClmul64
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  # In GF(2)[x]: (x + 1) * (x + 1) = x^2 + 1 => 0b11 * 0b11 = 0b101 = 5
  p1 = bits.clmul64(k * 3_u64, 3_u64)
  # Identity and zero
  p0 = bits.clmul64(0_u64, 0xDEAD_BEEF_u64)
  pid = bits.clmul64(k, 0xCAFE_BABE_1234_5678_u64)
  # High-bit product: x^63 * x^63 = x^126
  phi = bits.clmul64(0x8000_0000_0000_0000_u64, 0x8000_0000_0000_0000_u64)
  # Portable fallback direct call must match pclmulqdq bit-for-bit!
  a = 0x1234_5678_9ABC_DEF0_u64 ^ k
  b = 0xFEDC_BA98_7654_3210_u64
  hw_res = bits.clmul64(a, b)
  sw_res = a.clmul(b)
  assert(p1 == 5_u128 && p0 == 0_u128 && pid == 0xCAFE_BABE_1234_5678_u128)
  assert(phi == (1_u128 << 126_u128))
  assert(hw_res == sw_res)
  puts "#{p1}|#{hw_res == sw_res}|#{(phi >> 64_u128).to_u64}"
  0
end
"###,
        &[],
    );
    assert_eq!(out.stdout.trim(), "5|true|4611686018427387904");
    assert_ir_contains(&out.unopt_ir, "@llvm.x86.pclmulqdq", "PCLMULQDQ intrinsic");
    assert_asm_contains_any(&out.disasm, &["pclmulqdq", "vpclmulqdq"], "x86_64 pclmulqdq");
}

#[test]
fn bits_widening_mul64_exact_and_mulq() {
    let out = build_and_run(
        "bits_widening_mul64",
        r###"
module BitsWideningMul64
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  # Use non-power-of-2 opaque multiplier so LLVM emits real x86_64 `mulq`
  (lo1, hi1) = bits.widening_mul64(UInt64::MAX - k + 1_u64, k * 3_u64)
  (lo2, hi2) = (UInt64::MAX).widening_mul(UInt64::MAX)
  (lo3, hi3) = (0x1_0000_0000_u64 * k).widening_mul(0x1_0000_0000_u64 + k - 1_u64)
  (lo4, hi4) = (0_u64).widening_mul(UInt64::MAX)
  puts "#{lo1},#{hi1}|#{lo2},#{hi2}|#{lo3},#{hi3}"
  assert(lo1 == 0xFFFF_FFFF_FFFF_FFFD_u64 && hi1 == 2_u64)
  assert(lo2 == 1_u64 && hi2 == (UInt64::MAX - 1_u64))
  assert(lo3 == 0_u64 && hi3 == 1_u64)
  assert(lo4 == 0_u64 && hi4 == 0_u64)
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "18446744073709551613,2|1,18446744073709551614|0,1"
    );
    assert_ir_contains(&out.unopt_ir, "mul i128", "widening_mul64 mul i128");
    assert_ir_contains(&out.unopt_ir, "lshr i128", "widening_mul64 hi extraction");
    assert_asm_contains_any(&out.disasm, &["mulq", "mulxq"], "x86_64 widening mulq");
}

#[test]
fn bits_carrying_add64_multi_limb_chain() {
    let out = build_and_run(
        "bits_carrying_add64",
        r###"
module BitsCarryingAdd64
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  (s1, c1) = bits.carrying_add64(UInt64::MAX, 0_u64, false)
  (s2, c2) = bits.carrying_add64(UInt64::MAX, 0_u64, true)
  (s3, c3) = (UInt64::MAX).carrying_add(UInt64::MAX, true)
  # 2-limb 128-bit addition using carrying_add
  a_lo: UInt64 = UInt64::MAX
  a_hi: UInt64 = 10_u64 * k
  b_lo: UInt64 = k * 5_u64
  b_hi: UInt64 = 20_u64
  (r_lo, carry0) = a_lo.carrying_add(b_lo, false)
  (r_hi, carry1) = a_hi.carrying_add(b_hi, carry0)
  assert(s1 == UInt64::MAX && !c1)
  assert(s2 == 0_u64 && c2)
  assert(s3 == UInt64::MAX && c3)
  assert(r_lo == 4_u64 && carry0 && r_hi == 31_u64 && !carry1)
  puts "#{r_lo},#{r_hi},#{carry0},#{carry1}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "4,31,true,false");
    assert_ir_contains(&out.unopt_ir, "zext i1", "carry-in zext i1 to i128");
    assert_ir_contains(&out.unopt_ir, "add i128", "carrying_add add i128");
    assert_asm_contains_any(&out.disasm, &["addq", "adcq"], "x86_64 addq/adcq");
}

#[test]
fn bits_borrowing_sub64_multi_limb_chain() {
    let out = build_and_run(
        "bits_borrowing_sub64",
        r###"
module BitsBorrowingSub64
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  (d1, b1) = bits.borrowing_sub64(0_u64, 0_u64, false)
  (d2, b2) = bits.borrowing_sub64(0_u64, 0_u64, true)
  (d3, b3) = (0_u64).borrowing_sub(UInt64::MAX, true)
  # 2-limb 128-bit subtraction: (20, 3) - (5, 10) => (14, MAX-6)
  a_lo: UInt64 = 3_u64 * k
  a_hi: UInt64 = 20_u64 * k
  b_lo: UInt64 = 10_u64
  b_hi: UInt64 = 5_u64
  (r_lo, brw0) = a_lo.borrowing_sub(b_lo, false)
  (r_hi, brw1) = a_hi.borrowing_sub(b_hi, brw0)
  assert(d1 == 0_u64 && !b1)
  assert(d2 == UInt64::MAX && b2)
  assert(d3 == 0_u64 && b3)
  assert(r_lo == (UInt64::MAX - 6_u64) && brw0 && r_hi == 14_u64 && !brw1)
  puts "#{r_lo},#{r_hi},#{brw0},#{brw1}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "18446744073709551609,14,true,false");
    assert_ir_contains(&out.unopt_ir, "sub i128", "borrowing_sub sub i128");
    assert_asm_contains_any(&out.disasm, &["subq", "sbbq"], "x86_64 subq/sbbq");
}

#[test]
fn bits_div_rem_u128_u64_exact() {
    let out = build_and_run(
        "bits_div_rem_u128_u64",
        r###"
module BitsDivRemU128U64
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  num1: UInt128 = 100_000_000_000_000_000_000_u128 + k.to_u128 * 777_u128
  d1: UInt64 = 1_000_000_000_u64 + k - 1_u64
  (q1, r1) = bits.div_rem_u128_u64(num1, d1)
  assert(q1.to_u128 * d1.to_u128 + r1.to_u128 == num1 && r1 < d1)

  num2: UInt128 = (1_u128 << 64_u128) + 12345_u128 * k.to_u128
  d2: UInt64 = 1000_u64
  (q2, r2) = num2.div_rem_u64(d2)
  assert(q2.to_u128 * d2.to_u128 + r2.to_u128 == num2 && r2 < d2)
  puts "#{q1},#{r1}|#{q2},#{r2}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "100000000000,777|18446744073709563,961"
    );
    assert_ir_contains(&out.unopt_ir, "udiv i128", "div_rem_u64 udiv i128");
    assert_ir_contains(&out.unopt_ir, "urem i128", "div_rem_u64 urem i128");
}

#[test]
fn bits_mask_ones_iterator_tzcnt_blsr() {
    let out = build_and_run_opts(
        "bits_mask_ones",
        r###"
module BitsMaskOnes
def main -> Int64
  k = Env.args_count.to_u64
  # Empty mask iterates 0 times
  cnt0: UInt64 = 0_u64
  for b in (k - 1_u64).ones
    cnt0 += 1_u64 + b
  end
  # Sparse mask with bits 0, 5, 63
  m1: UInt64 = k | (1_u64 << 5_u64) | (1_u64 << 63_u64)
  sum1: UInt64 = 0_u64
  for b in m1.ones
    sum1 += b
  end
  # Full 64-bit mask: sum(0..63) = 63*64/2 = 2016
  m_all: UInt64 = UInt64::MAX
  sum_all: UInt64 = 0_u64
  for b in m_all.ones
    sum_all += b
  end
  puts "#{cnt0},#{sum1},#{sum_all}"
  0
end
"###,
        &["--features", "+bmi"],
        &[],
        false,
    );
    assert_eq!(out.stdout.trim(), "0,68,2016");
    assert_ir_contains(&out.unopt_ir, "@llvm.cttz.i64", "mask.ones cttz.i64");
    assert_asm_contains_any(&out.disasm, &["tzcntq", "bsfq", "blsrq"], "x86_64 tzcnt/bsf/blsr");
}

#[test]
fn bits_std_core_bits_helpers_and_bitsets() {
    let out = build_and_run(
        "bits_std_helpers",
        r###"
module BitsStdHelpers
import std.core.bits as bits

def main -> Int64
  k = Env.args_count.to_u64
  x = bits.set(0_u64, 3_u64)
  x = bits.set(x, 60_u64)
  assert(bits.get?(x, 3_u64) && bits.get?(x, 60_u64) && !bits.get?(x, 4_u64) && !bits.get?(x, 64_u64))
  x = bits.toggle(x, 3_u64)
  assert(!bits.get?(x, 3_u64))
  x = bits.clear(x, 60_u64)
  assert(x == 0_u64)

  assert(bits.is_pow2?(1_u64) && bits.is_pow2?(1024_u64) && !bits.is_pow2?(0_u64) && !bits.is_pow2?(12_u64))
  assert(bits.next_pow2(0_u64) == 1_u64 && bits.next_pow2(1_u64) == 1_u64 && bits.next_pow2(17_u64) == 32_u64)

  bs = bits.BitSet64.new
  bs.set!(k)
  bs.set!(42_u64)
  assert(bs.count == 2_u64 && bs.has?(1_u64) && bs.has?(42_u64))

  bs256a = bits.BitSet256.new
  bs256a.set!(0_u64)
  bs256a.set!(130_u64)
  bs256a.set!(255_u64)
  bs256b = bits.BitSet256.new
  bs256b.set!(130_u64)
  bs256b.set!(200_u64)
  u = bs256a.union(bs256b)
  inter = bs256a.intersect(bs256b)
  puts "#{u.count},#{inter.count},#{inter.has?(130_u64)},#{bits.next_pow2(65_u64)}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "4,1,true,128");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctpop.i64", "BitSet count ctpop");
    assert_ir_contains(&out.unopt_ir, "@llvm.ctlz.i64", "next_pow2 ctlz");
}

#[test]
fn bitwise_operator_precedence_and_signed_mix() {
    let out = build_and_run(
        "bitwise_precedence",
        r###"
module BitwisePrecedence
def main -> Int64
  k = Env.args_count
  # Precedence: * > + > << >> > & > ^ > |
  p1 = k + 2 * 3                # 7
  p2 = k << 2 + 1               # 1 << 3 = 8
  p3 = 0xFF & (0x0F * k) << 4   # 0xFF & 0xF0 = 0xF0 = 240
  p4 = 0b1100 | 0b0110 & 0b0011 # 0b1100 | 0b0010 = 0b1110 = 14
  p5 = 0b1111 ^ 0b1010 & 0b0110 # 0b1111 ^ 0b0010 = 0b1101 = 13
  p6 = 0b0100 | 0b1100 ^ 0b1010 # 0b0100 | 0b0110 = 0b0110 = 6
  puts "#{p1},#{p2},#{p3},#{p4},#{p5},#{p6}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "7,8,240,14,13,6");
    assert_ir_contains(&out.unopt_ir, "shl i64", "shift in precedence check");
}

// ============================================================================
// SECTION 4: FLOATING-POINT (F16/BF16/F32/F64) & EXACT CASTS (18 tests)
// ============================================================================

#[test]
fn float64_arith_add_sub_mul_div_rem_neg() {
    let out = build_and_run(
        "float64_arith",
        r###"
module Float64Arith
def main -> Int64
  k = Env.args_count.to_f64
  a = k * 9.5
  b = k * 2.5
  sum = a + b
  diff = a - b
  prod = a * b
  quot = (a + 0.5) / b
  rem = a % b
  neg_a = -a
  sq = (k * 16.0).sqrt
  fl = (3.7 * k).floor
  ce = (3.2 * k).ceil
  rd = (3.6 * k).round
  ab = neg_a.abs
  puts "#{sum},#{diff},#{prod},#{quot},#{rem},#{neg_a},#{sq},#{fl},#{ce},#{rd},#{ab}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "12,7,23.75,4,2,-9.5,4,3,4,4,9.5");
    assert_ir_contains(&out.unopt_ir, "fadd double", "fadd double");
    assert_ir_contains(&out.unopt_ir, "fsub double", "fsub double");
    assert_ir_contains(&out.unopt_ir, "fmul double", "fmul double");
    assert_ir_contains(&out.unopt_ir, "fdiv double", "fdiv double");
    assert_ir_contains(&out.unopt_ir, "frem double", "frem double");
    assert_ir_contains(&out.unopt_ir, "fneg double", "fneg double");
    assert_ir_contains(&out.unopt_ir, "@llvm.sqrt.f64", "sqrt.f64");
    assert_asm_contains_any(&out.disasm, &["addsd", "vaddsd"], "x86_64 addsd");
    assert_asm_contains_any(&out.disasm, &["mulsd", "vmulsd"], "x86_64 mulsd");
    assert_asm_contains_any(&out.disasm, &["divsd", "vdivsd"], "x86_64 divsd");
    assert_asm_contains_any(&out.disasm, &["sqrtsd", "vsqrtsd"], "x86_64 sqrtsd");
}

#[test]
fn float32_arith_add_sub_mul_div_neg() {
    let out = build_and_run(
        "float32_arith",
        r###"
module Float32Arith
def main -> Int64
  k = Env.args_count.to_f32
  a: Float32 = k * 6.5_f32
  b: Float32 = k * 2.0_f32
  sum = a + b
  diff = a - b
  prod = a * b
  quot = a / b
  neg_a = -a
  # IEEE-754 binary32 24-bit mantissa: 2^24 + 1 == 2^24 in Float32 (unlike Float64!)
  big32: Float32 = 16777216.0_f32
  ulp_loss = (big32 + k) == big32
  puts "#{sum.to_f64},#{diff.to_f64},#{prod.to_f64},#{quot.to_f64},#{neg_a.to_f64},#{ulp_loss}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "8.5,4.5,13,3.25,-6.5,true");
    assert_ir_contains(&out.unopt_ir, "fadd float", "fadd float");
    assert_ir_contains(&out.unopt_ir, "fsub float", "fsub float");
    assert_ir_contains(&out.unopt_ir, "fmul float", "fmul float");
    assert_ir_contains(&out.unopt_ir, "fdiv float", "fdiv float");
    assert_ir_contains(&out.unopt_ir, "fneg float", "fneg float");
    assert_asm_contains_any(&out.disasm, &["addss", "vaddss"], "x86_64 addss");
    assert_asm_contains_any(&out.disasm, &["mulss", "vmulss"], "x86_64 mulss");
    assert_asm_contains_any(&out.disasm, &["divss", "vdivss"], "x86_64 divss");
}

#[test]
fn float16_arith_conversions_and_precision() {
    let out = build_and_run(
        "float16_arith",
        r###"
module Float16Arith
def main -> Int64
  k = Env.args_count.to_f16
  a: Float16 = 3.5_f16 * k
  b: Float16 = 1.5_f16 * k
  sum = a + b
  diff = a - b
  prod = a * b
  quot = (6.0_f16 * k) / b
  neg_a = -a
  # IEEE-754 binary16 has 11-bit significand: 2048.0_f16 + 1.0_f16 == 2048.0_f16
  mant_loss = (2048.0_f16 + k) == 2048.0_f16
  # Max finite binary16 is 65504.0; doubling overflows to +Inf
  ovf = 65504.0_f16 + 65504.0_f16
  assert(ovf.to_f64 > 1.0e100 && !ovf.finite?)
  puts "#{sum.to_f64},#{diff.to_f64},#{prod.to_f64},#{quot.to_f64},#{neg_a.to_f64},#{mant_loss},#{!ovf.finite?}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "5,2,5.25,4,-3.5,true,true");
    assert_ir_contains(&out.unopt_ir, "fadd half", "fadd half");
    assert_ir_contains(&out.unopt_ir, "fsub half", "fsub half");
    assert_ir_contains(&out.unopt_ir, "fmul half", "fmul half");
    assert_ir_contains(&out.unopt_ir, "fdiv half", "fdiv half");
    assert_ir_contains(&out.unopt_ir, "fpext half", "fpext half");
}

#[test]
fn bfloat16_arith_conversions_and_precision() {
    let out = build_and_run(
        "bfloat16_arith",
        r###"
module BFloat16Arith
def main -> Int64
  k = Env.args_count.to_bf16
  a: BFloat16 = 4.0_bf16 * k
  b: BFloat16 = 2.5_bf16 * k
  sum = a + b
  diff = a - b
  prod = a * b
  quot = (10.0_bf16 * k) / b
  # BFloat16 has 8-bit significand (7 explicit mantissa bits): 256.0_bf16 + 1.0_bf16 == 256.0_bf16
  mant_loss = (256.0_bf16 + k) == 256.0_bf16
  # Wide dynamic range like Float32: 1.0e20_bf16 is finite (unlike Float16!)
  wide: BFloat16 = 1.0e20_bf16
  assert(wide.finite?)
  # Cross conversion Float16 <-> BFloat16
  h: Float16 = 3.5_f16
  bf_from_h: BFloat16 = h.to_bf16
  h_from_bf: Float16 = bf_from_h.to_f16
  assert(h_from_bf.to_f64 == 3.5)
  puts "#{sum.to_f64},#{diff.to_f64},#{prod.to_f64},#{quot.to_f64},#{mant_loss},#{wide.finite?}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "6.5,1.5,10,4,true,true");
    assert_ir_contains(&out.unopt_ir, "fadd bfloat", "fadd bfloat");
    assert_ir_contains(&out.unopt_ir, "fmul bfloat", "fmul bfloat");
    assert_ir_contains(&out.unopt_ir, "fpext half", "half->double in half->bfloat");
    assert_ir_contains(&out.unopt_ir, "fptrunc double", "double->bfloat/half");
}

#[test]
fn float64_comparisons_and_ucomisd() {
    let out = build_and_run(
        "float64_cmp",
        r###"
module Float64Cmp
def main -> Int64
  k = Env.args_count.to_f64
  a = k * 2.5
  b = k * 3.5
  c = k * 2.5
  r_eq = a == c
  r_ne = a != b
  r_lt = a < b
  r_le = a <= c
  r_gt = b > a
  r_ge = b >= a
  r_fl = b < a
  puts "#{r_eq},#{r_ne},#{r_lt},#{r_le},#{r_gt},#{r_ge},#{r_fl}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,true,true,true,true,true,false");
    assert_ir_contains(&out.unopt_ir, "fcmp oeq double", "fcmp oeq double");
    assert_ir_contains(&out.unopt_ir, "fcmp une double", "fcmp une double");
    assert_ir_contains(&out.unopt_ir, "fcmp olt double", "fcmp olt double");
    assert_ir_contains(&out.unopt_ir, "fcmp ole double", "fcmp ole double");
    assert_ir_contains(&out.unopt_ir, "fcmp ogt double", "fcmp ogt double");
    assert_ir_contains(&out.unopt_ir, "fcmp oge double", "fcmp oge double");
    assert_asm_contains_any(&out.disasm, &["ucomisd", "vucomisd"], "x86_64 ucomisd");
}

#[test]
fn float32_comparisons_and_ucomiss() {
    let out = build_and_run(
        "float32_cmp",
        r###"
module Float32Cmp
def main -> Int64
  k = Env.args_count.to_f32
  a: Float32 = k * 1.25_f32
  b: Float32 = k * 4.75_f32
  c: Float32 = k * 1.25_f32
  r_eq = a == c
  r_ne = a != b
  r_lt = a < b
  r_le = a <= c
  r_gt = b > a
  r_ge = b >= a
  puts "#{r_eq},#{r_ne},#{r_lt},#{r_le},#{r_gt},#{r_ge}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,true,true,true,true,true");
    assert_ir_contains(&out.unopt_ir, "fcmp oeq float", "fcmp oeq float");
    assert_ir_contains(&out.unopt_ir, "fcmp olt float", "fcmp olt float");
    assert_ir_contains(&out.unopt_ir, "fcmp ogt float", "fcmp ogt float");
    assert_asm_contains_any(&out.disasm, &["ucomiss", "vucomiss"], "x86_64 ucomiss");
}

#[test]
fn float_nan_semantics_ieee754() {
    let out = build_and_run(
        "float_nan",
        r###"
module FloatNan
def main -> Int64
  z = (Env.args_count - 1).to_f64
  nan64: Float64 = z / z
  z32 = (Env.args_count - 1).to_f32
  nan32: Float32 = z32 / z32
  assert(nan64.nan? && !nan64.finite?)
  assert(Math.nan?(nan64) && !Math.finite?(nan64))
  assert(nan32.nan? && !nan32.finite?)
  # IEEE-754 unordered comparison semantics
  assert(!(nan64 == nan64))
  assert(nan64 != nan64)
  assert(!(nan64 < 0.0) && !(nan64 > 0.0) && !(nan64 <= 0.0) && !(nan64 >= 0.0))
  assert(!(nan32 == nan32) && (nan32 != nan32))
  # NaN propagation through arithmetic
  assert((nan64 + 1.0).nan? && (nan64 * 0.0).nan?)
  puts "NAN_OK:#{nan64.nan?},#{nan64 != nan64},#{nan64 == nan64}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "NAN_OK:true,true,false");
    assert_ir_contains(&out.unopt_ir, "fcmp uno double", "nan? emits fcmp uno double");
    assert_asm_contains_any(&out.disasm, &["ucomisd", "vucomisd", "setp", "jp"], "x86_64 NaN parity check");
}

#[test]
fn float_infinity_semantics_ieee754() {
    let out = build_and_run(
        "float_inf",
        r###"
module FloatInf
def main -> Int64
  k = Env.args_count.to_f64
  z = k - 1.0
  pinf = k / z
  ninf = (-k) / z
  pinf32: Float32 = Env.args_count.to_f32 / (Env.args_count - 1).to_f32
  puts "INF_OK:#{pinf > 1.0e300},#{ninf < -1.0e300},#{(pinf - pinf).nan?}"
  assert(!pinf.finite? && !pinf.nan?)
  assert(!ninf.finite? && !ninf.nan?)
  assert(!pinf32.finite? && !pinf32.nan?)
  assert(pinf > 1.0e300 && ninf < -1.0e300)
  assert(pinf == pinf && ninf == ninf && pinf != ninf && ninf < pinf)
  assert(1.0 / pinf == 0.0 && 1.0 / ninf == 0.0)
  assert((pinf + pinf) == pinf)
  assert((pinf + ninf).nan? && (pinf - pinf).nan? && (0.0 * pinf).nan?)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "INF_OK:true,true,true");
    assert_ir_contains(&out.unopt_ir, "0x7FF0000000000000", "finite? checks < +Inf");
    assert_asm_contains_any(&out.disasm, &["divsd", "vdivsd", "divpd", "vdivpd"], "x86_64 divsd/divpd for Inf");
}

#[test]
fn float_negative_zero_semantics_ieee754() {
    let out = build_and_run(
        "float_neg_zero",
        r###"
module FloatNegZero
def main -> Int64
  k = Env.args_count.to_f64
  pos0: Float64 = k - 1.0
  neg0: Float64 = -pos0
  # -0.0 == +0.0 numerically, but sign bit is observable via 1.0 / x
  assert(neg0 == pos0 && !(neg0 < pos0) && !(neg0 > pos0))
  assert((1.0 / neg0) < -1.0e300)
  assert((1.0 / pos0) > 1.0e300)
  # (-0.0).abs clears sign bit -> +0.0
  assert((1.0 / neg0.abs) > 1.0e300)
  # IEEE-754 addition sign rules: (-0.0) + (+0.0) = +0.0, (-0.0) + (-0.0) = -0.0
  assert((1.0 / (neg0 + pos0)) > 1.0e300)
  assert((1.0 / (neg0 + neg0)) < -1.0e300)
  # Float32 negative zero
  p32: Float32 = (Env.args_count - 1).to_f32
  n32: Float32 = -p32
  assert(n32 == p32 && (1.0_f32 / n32) < -1.0e30_f32)
  puts "NEG0_OK:#{neg0 == pos0},#{(1.0 / neg0) < 0.0},#{(1.0 / pos0) > 0.0}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "NEG0_OK:true,true,true");
    assert_ir_contains(&out.unopt_ir, "fneg double", "fneg double for -0.0");
    assert_ir_contains(&out.unopt_ir, "@llvm.fabs.f64", "fabs clears -0.0 sign bit");
}

#[test]
fn float_cbrt_and_math_builtins() {
    let out = build_and_run(
        "float_math_builtins",
        r###"
module FloatMathBuiltins
def main -> Int64
  k = Env.args_count.to_f64
  c1 = (8.0 * k).cbrt
  c2 = (-27.0 * k).cbrt
  s = Math.sqrt(25.0 * k)
  a = Math.abs(-42.5 * k)
  fl = Math.floor(-2.3 * k)
  ce = Math.ceil(-2.3 * k)
  rd = Math.round(2.5 * k)
  puts "#{c1},#{c2},#{s},#{a},#{fl},#{ce},#{rd}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "2,-3,5,42.5,-3,-2,3");
    assert_ir_contains(&out.unopt_ir, "@dm_f64_cbrt", "cbrt runtime call");
    assert_ir_contains(&out.unopt_ir, "@llvm.sqrt.f64", "Math.sqrt intrinsic");
    assert_ir_contains(&out.unopt_ir, "@llvm.floor.f64", "Math.floor intrinsic");
    assert_ir_contains(&out.unopt_ir, "@llvm.ceil.f64", "Math.ceil intrinsic");
}

#[test]
fn cast_int_sext_signed_widening() {
    let out = build_and_run(
        "cast_sext",
        r###"
module CastSext
def main -> Int64
  k = Env.args_count
  v8: Int8 = (-128_i8) + (k.to_i8 - 1_i8)
  v16: Int16 = v8.to_i16
  v32: Int32 = v16.to_i32
  v64: Int64 = v32.to_i64
  v128: Int128 = v64.to_i128
  puts "#{v16},#{v32},#{v64},#{v128}"
  assert(v16 == -128_i16 && v32 == -128_i32 && v64 == -128 && v128 == -128_i128)
  m1: Int8 = -k.to_i8
  assert(m1.to_i64 == -1 && m1.to_i128 == -1_i128)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-128,-128,-128,-128");
    assert_ir_contains(&out.unopt_ir, "sext i8", "sext i8 -> i16");
    assert_ir_contains(&out.unopt_ir, "sext i16", "sext i16 -> i32");
    assert_ir_contains(&out.unopt_ir, "sext i32", "sext i32 -> i64");
    assert_ir_contains(&out.unopt_ir, "sext i64", "sext i64 -> i128");
    assert_asm_contains_any(&out.disasm, &["movsb", "movsw", "movslq", "cltq", "sarq"], "x86_64 sign extension");
}

#[test]
fn cast_int_zext_unsigned_widening() {
    let out = build_and_run(
        "cast_zext",
        r###"
module CastZext
def main -> Int64
  k = Env.args_count
  v8: UInt8 = 254_u8 + k.to_u8
  v16: UInt16 = v8.to_u16
  v32: UInt32 = v16.to_u32
  v64: UInt64 = v32.to_u64
  v128: UInt128 = v64.to_u128
  big64: UInt64 = UInt64::MAX - (k.to_u64 - 1_u64)
  big128: UInt128 = big64.to_u128
  # Must zero-extend, NOT sign-extend!
  assert(v16 == 255_u16 && v32 == 255_u32 && v64 == 255_u64 && v128 == 255_u128)
  assert(big128 == 18446744073709551615_u128)
  puts "#{v16},#{v32},#{v64},#{v128}|#{big128}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "255,255,255,255|18446744073709551615");
    assert_ir_contains(&out.unopt_ir, "zext i8", "zext i8 -> i16");
    assert_ir_contains(&out.unopt_ir, "zext i16", "zext i16 -> i32");
    assert_ir_contains(&out.unopt_ir, "zext i32", "zext i32 -> i64");
    assert_ir_contains(&out.unopt_ir, "zext i64", "zext i64 -> i128");
    assert_asm_contains_any(&out.disasm, &["movzb", "movzw", "andl", "xorl"], "x86_64 zero extension");
}

#[test]
fn cast_int_trunc_narrowing() {
    let out = build_and_run(
        "cast_trunc",
        r###"
module CastTrunc
def main -> Int64
  k = Env.args_count
  v128: UInt128 = (0xDEAD_u128 << 64_u128) | (0x1234_5678_9ABC_DEEF_u128 + k.to_u128)
  v64: UInt64 = v128.to_u64
  v32: UInt32 = v64.to_u32
  v16: UInt16 = v32.to_u16
  v8: UInt8 = v16.to_u8
  s8: Int8 = (254_u16 + k.to_u16).to_i8
  assert(v64 == 0x1234_5678_9ABC_DEF0_u64)
  assert(v32 == 0x9ABC_DEF0_u32)
  assert(v16 == 0xDEF0_u16)
  assert(v8 == 0xF0_u8)
  assert(s8 == -1_i8)
  puts "#{v32},#{v16},#{v8},#{s8}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "2596069104,57072,240,-1");
    assert_ir_contains(&out.unopt_ir, "trunc i128", "trunc i128 -> i64");
    assert_ir_contains(&out.unopt_ir, "trunc i64", "trunc i64 -> i32");
    assert_ir_contains(&out.unopt_ir, "trunc i32", "trunc i32 -> i16");
    assert_ir_contains(&out.unopt_ir, "trunc i16", "trunc i16 -> i8");
}

#[test]
fn cast_signed_unsigned_same_width_bitcast() {
    let out = build_and_run(
        "cast_same_width_sign",
        r###"
module CastSameWidthSign
def main -> Int64
  k = Env.args_count
  m = -k
  u8: UInt8 = m.to_i8.to_u8
  u16: UInt16 = m.to_i16.to_u16
  u32: UInt32 = m.to_i32.to_u32
  u64: UInt64 = m.to_u64
  u128: UInt128 = m.to_i128.to_u128
  back64: Int64 = u64.to_i64
  back128: Int128 = u128.to_i128
  assert(u8 == 255_u8 && u16 == 65535_u16 && u32 == UInt32::MAX && u64 == UInt64::MAX && u128 == UInt128::MAX)
  assert(back64 == -1 && back128 == -1_i128)
  puts "#{u8},#{u16},#{u32},#{u64},#{back64},#{back128}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "255,65535,4294967295,18446744073709551615,-1,-1"
    );
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_u64", "unsigned reinterpretation printed as u64");
}

#[test]
fn cast_int_to_float_sitofp_uitofp() {
    let out = build_and_run(
        "cast_int_to_float",
        r###"
module CastIntToFloat
def main -> Int64
  k = Env.args_count
  si: Int64 = -42 * k
  ui: UInt64 = 0x8000_0000_0000_0000_u64 + (k.to_u64 - 1_u64)
  s32: Int32 = -17_i32 * k.to_i32
  u32: UInt32 = 3_000_000_000_u32 + (k.to_u32 - 1_u32)

  f_si: Float64 = si.to_f64
  f_ui: Float64 = ui.to_f64
  f_s32: Float32 = s32.to_f32
  f_u32: Float64 = u32.to_f64
  puts "#{f_si},#{f_ui > 9.2e18},#{f_s32.to_f64},#{f_u32}"
  # Unsigned 2^63 MUST convert to positive ~9.22e18, NOT negative!
  assert(f_ui > 9.2e18)
  assert(f_u32 == 3000000000.0)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-42,true,-17,3e+09");
    assert_ir_contains(&out.unopt_ir, "sitofp i64", "sitofp i64 -> double");
    assert_ir_contains(&out.unopt_ir, "uitofp i64", "uitofp i64 -> double");
    assert_ir_contains(&out.unopt_ir, "sitofp i32", "sitofp i32 -> float");
    assert_ir_contains(&out.unopt_ir, "uitofp i32", "uitofp i32 -> double");
    assert_asm_contains_any(&out.disasm, &["cvtsi2sd", "vcvtsi2sd"], "x86_64 cvtsi2sd");
    assert_asm_contains_any(&out.disasm, &["cvtsi2ss", "vcvtsi2ss"], "x86_64 cvtsi2ss");
}

#[test]
fn cast_float_to_int_truncation_and_saturation() {
    let out = build_and_run(
        "cast_float_to_int",
        r###"
module CastFloatToInt
def main -> Int64
  k = Env.args_count.to_f64
  # Normal truncation toward zero
  p = (3.9 * k).to_i64
  n = (-3.9 * k).to_i64
  # NaN saturates deterministically to 0 (no UB/poison)
  nan_v = (k - 1.0) / (k - 1.0)
  nan_i = nan_v.to_i64
  nan_u = nan_v.to_u64
  # Overflow saturates to MIN / MAX
  hi_i = (1.0e30 * k).to_i64
  lo_i = (-1.0e30 * k).to_i64
  hi_u = (1.0e30 * k).to_u64
  lo_u = (-5.0 * k).to_u64
  hi_u8 = (500.0 * k).to_u8
  lo_i8 = (-500.0 * k).to_i8
  assert(p == 3 && n == -3)
  assert(nan_i == 0 && nan_u == 0_u64)
  assert(hi_i == Int64::MAX && lo_i == Int64::MIN)
  assert(hi_u == UInt64::MAX && lo_u == 0_u64)
  assert(hi_u8 == 255_u8 && lo_i8 == -128_i8)
  puts "#{p},#{n},#{nan_i},#{nan_u},#{hi_u8},#{lo_i8}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "3,-3,0,0,255,-128");
    assert_ir_contains(&out.unopt_ir, "@llvm.fptosi.sat.i64.double", "fptosi.sat.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.fptoui.sat.i64.double", "fptoui.sat.i64");
    assert_ir_contains(&out.unopt_ir, "@llvm.fptoui.sat.i8.double", "fptoui.sat.i8");
    assert_ir_contains(&out.unopt_ir, "@llvm.fptosi.sat.i8.double", "fptosi.sat.i8");
    assert_asm_contains_any(&out.disasm, &["cvttsd2si", "vcvttsd2si"], "x86_64 cvttsd2si");
}

#[test]
fn cast_float_to_int128_fptosi_fptoui() {
    let out = build_and_run(
        "cast_float_to_128",
        r###"
module CastFloatTo128
def main -> Int64
  k = Env.args_count.to_f64
  # Exact power of 2 beyond 64-bit range: 2^70 = 1180591620717411303424
  p70 = 1180591620717411303424.0 * k
  u128_v: UInt128 = p70.to_u128
  i128_v: Int128 = (-p70).to_i128
  back_u: Float64 = u128_v.to_f64
  back_i: Float64 = i128_v.to_f64
  assert(u128_v == (1_u128 << 70_u128))
  assert(i128_v == -(1_i128 << 70_i128))
  assert(back_u == p70 && back_i == -p70)
  puts "#{u128_v}|#{i128_v}"
  0
end
"###,
    );
    assert_eq!(
        out.stdout.trim(),
        "1180591620717411303424|-1180591620717411303424"
    );
    assert_ir_contains(&out.unopt_ir, "fptoui double", "fptoui double -> i128");
    assert_ir_contains(&out.unopt_ir, "fptosi double", "fptosi double -> i128");
    assert_ir_contains(&out.unopt_ir, "uitofp i128", "uitofp i128 -> double");
    assert_ir_contains(&out.unopt_ir, "sitofp i128", "sitofp i128 -> double");
}

#[test]
fn cast_float_fpext_fptrunc_all_pairs() {
    let out = build_and_run(
        "cast_float_ext_trunc",
        r###"
module CastFloatExtTrunc
def main -> Int64
  k = Env.args_count.to_f64
  d: Float64 = k * 3.25
  f32: Float32 = d.to_f32
  d_back: Float64 = f32.to_f64
  f16: Float16 = f32.to_f16
  bf16: BFloat16 = f32.to_bf16
  puts "#{d_back},#{f16.to_f64},#{bf16.to_f64}"
  assert(d_back == 3.25 && f16.to_f32 == 3.25_f32 && bf16.to_f64 == 3.25)
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "3.25,3.25,3.25");
    assert_ir_contains(&out.unopt_ir, "fptrunc double", "fptrunc double -> float/half/bfloat");
    assert_ir_contains(&out.unopt_ir, "fpext float", "fpext float -> double");
    assert_ir_contains(&out.unopt_ir, "to half", "fptrunc -> half");
    assert_ir_contains(&out.unopt_ir, "to bfloat", "fptrunc -> bfloat");
    assert_asm_contains_any(&out.disasm, &["cvtsd2ss", "vcvtsd2ss"], "x86_64 cvtsd2ss");
    assert_asm_contains_any(&out.disasm, &["cvtss2sd", "vcvtss2sd"], "x86_64 cvtss2sd");
}

// ============================================================================
// SECTION 5: BOOLEANS, CHAINED COMPARISONS, RANGES/IN, CHAR/STR/BYTES/UTF-8 (14 tests)
// ============================================================================

#[test]
fn bool_short_circuit_and_skips_rhs_side_effect() {
    let out = build_and_run(
        "bool_sc_and",
        r###"
module BoolScAnd
def bump_true!(mut counter: Int64) -> Bool
  counter += 1
  true
end

def main -> Int64
  k = Env.args_count
  c: Int64 = 0
  # LHS is false (k == 0 is false since k == 1), so RHS MUST NOT run
  r1 = (k == 0) && bump_true!(mut c)
  assert(!r1 && c == 0)
  # LHS is true, so RHS MUST run
  r2 = (k == 1) && bump_true!(mut c)
  assert(r2 && c == 1)
  # Chained short-circuit: first false skips both subsequent calls
  r3 = (k == 99) && bump_true!(mut c) && bump_true!(mut c)
  assert(!r3 && c == 1)
  puts "#{r1},#{r2},#{r3},#{c}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "false,true,false,1");
    assert_ir_contains(&out.unopt_ir, "sc_rhs", "short-circuit && emits conditional branch");
    assert_asm_contains_any(&out.disasm, &["je", "jne", "jz", "jnz"], "x86_64 conditional branch for &&");
}

#[test]
fn bool_short_circuit_or_skips_rhs_side_effect() {
    let out = build_and_run(
        "bool_sc_or",
        r###"
module BoolScOr
def bump_false!(mut counter: Int64) -> Bool
  counter += 1
  false
end

def main -> Int64
  k = Env.args_count
  c: Int64 = 0
  # LHS is true, so RHS MUST NOT run
  r1 = (k == 1) || bump_false!(mut c)
  assert(r1 && c == 0)
  # LHS is false, so RHS MUST run
  r2 = (k == 0) || bump_false!(mut c)
  assert(!r2 && c == 1)
  # Classic zero-division guard via short-circuit && and ||
  d = k - 1
  guard_and = (d != 0) && ((100 / d) > 5)
  guard_or = (d == 0) || ((100 / d) > 5)
  assert(!guard_and && guard_or)
  puts "#{r1},#{r2},#{c},#{guard_and},#{guard_or}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,false,1,false,true");
    assert_ir_contains(&out.unopt_ir, "sc_rhs", "short-circuit || emits conditional branch");
    assert_asm_contains_any(&out.disasm, &["je", "jne", "jz", "jnz"], "x86_64 conditional branch for ||");
}

#[test]
fn bool_not_and_demorgan_laws() {
    let out = build_and_run(
        "bool_not_demorgan",
        r###"
module BoolNotDemorgan
def check_dm(a: Bool, b: Bool) -> Bool
  dm1 = !(a && b) == ((!a) || (!b))
  dm2 = !(a || b) == ((!a) && (!b))
  dbl = (!!a) == a
  dm1 && dm2 && dbl
end

def main -> Int64
  k = Env.args_count
  t = k > 0
  f = k < 0
  assert(check_dm(f, f))
  assert(check_dm(f, t))
  assert(check_dm(t, f))
  assert(check_dm(t, t))
  puts "#{!t},#{!f},#{!!t}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "false,true,true");
    assert_ir_contains(&out.unopt_ir, "xor i1", "logical ! lowers to xor i1 ..., true");
}

#[test]
fn chained_comparisons_int_and_float() {
    let out = build_and_run(
        "chained_cmp",
        r###"
module ChainedCmp
def main -> Int64
  k = Env.args_count
  x = k * 5
  assert(0 <= x <= 10)
  assert(5 <= x <= 5)
  assert(!(5 < x <= 10))
  assert(!(0 <= x < 5))
  assert(1 < 2 < 3 < x <= 10)
  assert(-10 < -5 < 0 < x)
  # Float chained comparison
  f = k.to_f64 * 0.5
  assert(0.0 <= f < 1.0)
  assert(!(0.5 < f < 1.0))
  # Unsigned chained comparison
  u: UInt64 = k.to_u64 * 100_u64
  assert(0_u64 <= u <= UInt64::MAX)
  puts "#{0 <= x <= 10},#{5 < x <= 10},#{0.0 <= f < 1.0}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,false,true");
    assert_ir_contains(&out.unopt_ir, "icmp sle i64", "chained <= icmp");
    assert_ir_contains(&out.unopt_ir, "fcmp olt double", "chained float < fcmp");
}

#[test]
fn range_membership_in_and_not_in_inclusive_exclusive() {
    let out = build_and_run(
        "range_in_not_in",
        r###"
module RangeInNotIn
def main -> Int64
  k = Env.args_count
  lo = k * 10
  hi = k * 20
  # Inclusive `..` and `..=` both include hi
  assert(!(9 in lo..hi))
  assert(10 in lo..hi)
  assert(20 in lo..hi)
  assert(!(21 in lo..hi))
  assert(20 in lo..=hi)
  assert(21 not in lo..=hi)
  assert(9 !in lo..hi)

  # Exclusive `...` excludes hi ([lo, hi))
  assert(10 in lo...hi)
  assert(19 in lo...hi)
  assert(!(20 in lo...hi))
  assert(20 not in lo...hi)
  assert(20 !in lo...hi)

  # Negative ranges
  assert(-5 in -10..-5)
  assert(!(-5 in -10...-5))
  assert(-6 in -10...-5)

  # Empty ranges
  assert(!(5 in 10..5))
  assert(!(5 in 5...5))
  puts "RANGE_OK:#{20 in lo..hi},#{20 in lo...hi},#{20 not in lo...hi}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "RANGE_OK:true,false,true");
    assert_ir_contains(&out.unopt_ir, "icmp sge i64", "range lower bound sge");
    assert_ir_contains(&out.unopt_ir, "icmp sle i64", "inclusive range upper bound sle");
    assert_ir_contains(&out.unopt_ir, "icmp slt i64", "exclusive range upper bound slt");
}

#[test]
fn membership_in_tuple_array_string_char() {
    let out = build_and_run(
        "membership_containers",
        r###"
module MembershipContainers
def main -> Int64
  m = Env.args_count * 6
  assert(m in (4, 6, 9, 11))
  assert(7 not in (4, 6, 9, 11))
  assert(7 !in (4, 6, 9, 11))

  arr: Array[Int64] = [10, 20, 30]
  assert(20 in arr)
  assert(25 not in arr)

  s = "foobar"
  assert("bar" in s)
  assert("baz" not in s)
  assert('o' in s)
  assert('z' !in s)
  puts "#{m in (4, 6, 9, 11)},#{20 in arr},#{"bar" in s},#{'z' not in s}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,true,true,true");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_index_of_str", "substring `in` call");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_index_of_char", "char `in` call");
}

#[test]
fn string_escapes_and_raw_strings() {
    let out = build_and_run(
        "string_escapes_raw",
        r###"
module StringEscapesRaw
def main -> Int64
  esc = "a\nb\rc\td\\e\"f\#g\0h\x41"
  assert(esc.size == 16_u64)
  assert(esc.byte_at(0) == 97_u8)   # 'a'
  assert(esc.byte_at(1) == 10_u8)   # '\n'
  assert(esc.byte_at(3) == 13_u8)   # '\r'
  assert(esc.byte_at(5) == 9_u8)    # '\t'
  assert(esc.byte_at(7) == 92_u8)   # '\\'
  assert(esc.byte_at(9) == 34_u8)   # '"'
  assert(esc.byte_at(11) == 35_u8)  # '#'
  assert(esc.byte_at(13) == 0_u8)   # '\0'
  assert(esc.byte_at(14) == 104_u8) # 'h'
  assert(esc.byte_at(15) == 65_u8)  # '\x41' == 'A'

  x = 42
  raw1 = r"a\nb#{x}"
  assert(raw1.size == 8_u64)
  assert(raw1.byte_at(1) == 92_u8 && raw1.byte_at(2) == 110_u8)

  raw2 = r#"say "hi" #{x}"#
  assert(raw2.size == 13_u64)
  assert(raw2.contains?("\"hi\""))
  assert(raw2.contains?("\#{x}"))
  puts "#{esc.size}|#{raw1}|#{raw2}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), r###"16|a\nb#{x}|say "hi" #{x}"###);
    assert_ir_contains(&out.unopt_ir, "@dm_rt_string_from_static", "static string literal");
}

#[test]
fn string_interpolation_all_primitive_types() {
    let out = build_and_run(
        "string_interp_all",
        r###"
module StringInterpAll
def main -> Int64
  i8: Int8 = -12_i8
  i16: Int16 = -345_i16
  i32: Int32 = -67890_i32
  i64: Int64 = -123456789012
  i128: Int128 = -100000000000000000000_i128
  u8: UInt8 = 250_u8
  u16: UInt16 = 60000_u16
  u32: UInt32 = 4000000000_u32
  u64: UInt64 = 18000000000000000000_u64
  u128: UInt128 = 300000000000000000000_u128
  f16: Float16 = 1.5_f16
  bf16: BFloat16 = 2.5_bf16
  f32: Float32 = 3.25_f32
  f64: Float64 = 4.5
  b: Bool = true
  c: Char = 'Z'
  st: Str = "view"
  s: String = "owned".to_string
  puts "#{i8}|#{i16}|#{i32}|#{i64}|#{i128}"
  puts "#{u8}|#{u16}|#{u32}|#{u64}|#{u128}"
  puts "#{f16}|#{bf16}|#{f32}|#{f64}|#{b}|#{c}|#{st}|#{s}|#{2 + 3 * 4}"
  0
end
"###,
    );
    let lines: Vec<&str> = out.stdout.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], "-12|-345|-67890|-123456789012|-100000000000000000000");
    assert_eq!(lines[1], "250|60000|4000000000|18000000000000000000|300000000000000000000");
    assert_eq!(lines[2], "1.5|2.5|3.25|4.5|true|Z|view|owned|14");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_i128", "i128 interp push");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_u128", "u128 interp push");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_f64", "float interp push");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_bool", "bool interp push");
    assert_ir_contains(&out.unopt_ir, "@dm_strbuf_push_char", "char interp push");
}

#[test]
fn string_sso_vs_heap_concat_and_equality() {
    let out = build_and_run(
        "string_sso_heap",
        r###"
module StringSsoHeap
def main -> Int64
  # Empty & SSO (<= 23 bytes)
  e = ""
  assert(e.empty? && e.blank? && e.size == 0_u64)
  assert("   \t\n ".blank? && !"  x  ".blank?)

  sso23 = "01234567890123456789012"
  assert(sso23.size == 23_u64)
  heap24 = sso23 + "3"
  assert(heap24.size == 24_u64)
  long_s = heap24 + "_" + heap24 + "_" + heap24
  assert(long_s.size == 74_u64)
  assert(long_s == "012345678901234567890123_012345678901234567890123_012345678901234567890123")
  assert(long_s != sso23)

  # Standard Str/String methods
  t = "  Hello, Demantoid!  ".trim
  assert(t == "Hello, Demantoid!")
  assert(t.upcase == "HELLO, DEMANTOID!")
  assert(t.downcase == "hello, demantoid!")
  assert(t.casecmp?("hElLo, dEmAnToId!"))
  assert(t.starts_with?("Hello") && t.ends_with?("toid!") && t.contains?("Demant"))
  assert(t.index_of("Demant") == 7)
  assert(t.slice(0_u64, 5_u64) == "Hello")
  assert(t.strip_prefix("Hello, ") == "Demantoid!")
  assert(t.strip_suffix("!") == "Hello, Demantoid")
  puts "#{sso23.size},#{heap24.size},#{long_s.size},#{t}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "23,24,74,Hello, Demantoid!");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_concat", "string concat runtime call");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_eq", "string eq runtime call");
}

#[test]
fn string_parsing_to_i64_and_to_f64() {
    let out = build_and_run(
        "string_parse_nums",
        r###"
module StringParseNums
def main -> Int64
  a = "42".to_i64
  b = "-9876543210".parse_i64
  c = "0".to_int
  f1 = "3.14159".to_f64
  f2 = "-2.5e3".parse_f64
  assert(a == 42 && b == -9876543210 && c == 0)
  assert(f1 > 3.14 && f1 < 3.15 && f2 == -2500.0)
  puts "#{a},#{b},#{c},#{f2}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "42,-9876543210,0,-2500");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_parse_i64", "parse_i64 call");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_parse_f64", "parse_f64 call");
}

#[test]
fn string_utf8_multibyte_chars_and_bytes() {
    let out = build_and_run(
        "string_utf8",
        r###"
module StringUtf8
def main -> Int64
  # 1-byte ('A'), 2-byte ('é' = C3 A9), 3-byte ('日' = E6 97 A5), 4-byte ('🦀' = F0 9F A6 80)
  s = "Aé日🦀"
  assert(s.byte_len == 10_u64)
  assert(s.byte_at(0) == 0x41_u8)
  assert(s.byte_at(1) == 0xC3_u8 && s.byte_at(2) == 0xA9_u8)
  assert(s.byte_at(3) == 0xE6_u8 && s.byte_at(4) == 0x97_u8 && s.byte_at(5) == 0xA5_u8)
  assert(s.byte_at(6) == 0xF0_u8 && s.byte_at(7) == 0x9F_u8 && s.byte_at(8) == 0xA6_u8 && s.byte_at(9) == 0x80_u8)
  # Character-aware slicing never splits a multi-byte UTF-8 sequence
  p2 = s.take_chars(2)
  p3 = s.take_chars(3)
  assert(p2 == "Aé" && p2.byte_len == 3_u64)
  assert(p3 == "Aé日" && p3.byte_len == 6_u64)
  puts "#{s.byte_len}|#{p2}|#{p3}|#{s}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "10|Aé|Aé日|Aé日🦀");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_str_take_chars", "UTF-8 take_chars call");
}

#[test]
fn bytes_view_slicing_indexing_and_to_array() {
    let out = build_and_run(
        "bytes_view",
        r###"
module BytesView
def checksum_bytes(b: Bytes) -> UInt64
  acc: UInt64 = 0_u64
  i: Int64 = 0
  n = b.len.to_int
  while i < n
    acc += b.byte_at(i).to_u64
    i += 1
  end
  acc
end

def main -> Int64
  s = "ABCDE"
  b: Bytes = s.as_bytes
  assert(!b.empty? && b.len == 5_u64 && b.size == 5_u64)
  sub: Bytes = b.slice(1_u64, 4_u64)
  assert(sub.len == 3_u64 && sub.byte_at(0) == 66_u8 && sub.byte_at(2) == 68_u8)
  assert(sub == "BCD".as_bytes)
  arr = sub.to_array
  assert(arr.len == 3_u64 && arr[0] == 66_u8 && arr[1] == 67_u8 && arr[2] == 68_u8)
  sum = checksum_bytes(sub)
  puts "#{b.len},#{sub.len},#{sum},#{arr[1]}"
  0
end
"###,
    );
    // 'B'(66) + 'C'(67) + 'D'(68) = 201
    assert_eq!(out.stdout.trim(), "5,3,201,67");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_bytes_to_array", "Bytes.to_array call");
    assert_ir_contains(&out.unopt_ir, "%DmStr", "Bytes uses %DmStr fat-pointer layout");
}

#[test]
fn stringbuf_push_and_freeze_zero_copy() {
    let out = build_and_run(
        "stringbuf_freeze",
        r###"
module StringBufFreeze
def main -> Int64
  k = Env.args_count
  buf = StringBuf.new
  assert(buf.empty? && buf.size == 0_u64)
  buf << "item="
  buf << "#{k * 77}"
  buf.push_byte!(58_u8) # ':'
  buf << "ok"
  assert(buf.size == 10_u64)
  assert(buf.as_str == "item=77:ok")
  frozen: String = buf.freeze
  assert(frozen == "item=77:ok" && frozen.size == 10_u64)
  puts "#{frozen}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "item=77:ok");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_strbuf_new", "StringBuf.new");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_strbuf_push_str", "fused StringBuf << push_str");
    assert_ir_contains(&out.unopt_ir, "@dm_rt_strbuf_freeze", "StringBuf.freeze");
}

#[test]
fn char_unicode_codepoints_comparisons_and_string_in() {
    let out = build_and_run(
        "char_unicode_cmp",
        r###"
module CharUnicodeCmp
def is_ascii_digit(c: Char) -> Bool
  '0' <= c <= '9'
end

def is_ascii_lower(c: Char) -> Bool
  c in 'a'..'z'
end

def main -> Int64
  assert(is_ascii_digit('0') && is_ascii_digit('5') && is_ascii_digit('9'))
  assert(!is_ascii_digit('a') && !is_ascii_digit('/'))
  assert(is_ascii_lower('a') && is_ascii_lower('z') && !is_ascii_lower('A'))
  assert('a' in 'a'...'z' && !('z' in 'a'...'z'))
  c1: Char = 'α'
  c2: Char = 'ω'
  assert(c1 < c2 && c1 != c2)
  assert('é' in "café")
  assert('ü' not in "café")
  puts "#{is_ascii_digit('7')},#{is_ascii_lower('m')},#{c1 < c2},#{'é' in "café"}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "true,true,true,true");
    assert_ir_contains(&out.unopt_ir, "icmp uge i32", "Char is unsigned i32 comparison");
    assert_ir_contains(&out.unopt_ir, "icmp ule i32", "Char inclusive range ule i32");
}

// ============================================================================
// SECTION 6: REGRESSION TESTS FOR #9 (ALL MIN/MAX CONSTANTS & EXACT CASTS) (4 tests)
// ============================================================================

fn build_and_expect_exit(tag: &str, src: &str, expected_code: i32) {
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let base = std::env::temp_dir().join(format!("dm_prim_{pid}_{seq}_{tag}"));
    let dm_path = base.with_extension("dm");
    let bin_path = PathBuf::from(format!("{}_bin", base.display()));
    let _guard = TempPaths(vec![dm_path.clone(), bin_path.clone()]);

    fs::write(&dm_path, src).expect("write temp .dm source");
    let build_out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            dm_path.to_str().unwrap(),
            "-O2",
            "--lto",
            "none",
            "-o",
            bin_path.to_str().unwrap(),
        ])
        .output()
        .expect("run dm build");
    assert!(
        build_out.status.success(),
        "dm build failed for `{tag}`:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&build_out.stdout),
        String::from_utf8_lossy(&build_out.stderr)
    );
    let run_out = Command::new(&bin_path).output().expect("run compiled binary");
    assert_eq!(
        run_out.status.code(),
        Some(expected_code),
        "expected exit code {expected_code} for `{tag}`, got {:?}\nstdout:\n{}\nstderr:\n{}",
        run_out.status.code(),
        String::from_utf8_lossy(&run_out.stdout),
        String::from_utf8_lossy(&run_out.stderr)
    );
}

#[test]
fn scalar_all_integer_minmax_constants_and_aliases() {
    let out = build_and_run(
        "scalar_all_int_minmax",
        r###"
module ScalarAllIntMinMax
def main -> Int64
  # Signed widths & aliases
  assert(Int8::MIN == -128_i8 && Int8::MAX == 127_i8)
  assert(I8::MIN == -128_i8 && I8::MAX == 127_i8)
  assert(Int16::MIN == -32768_i16 && Int16::MAX == 32767_i16)
  assert(I16::MIN == -32768_i16 && I16::MAX == 32767_i16)
  assert(Int32::MIN == -2147483648_i32 && Int32::MAX == 2147483647_i32)
  assert(I32::MIN == Int32::MIN && I32::MAX == Int32::MAX)
  assert(I64::MIN == Int64::MIN && I64::MAX == Int64::MAX)
  assert(Int::MIN == Int64::MIN && Int::MAX == Int64::MAX)
  assert(ISize::MIN == Int64::MIN && ISize::MAX == Int64::MAX)
  assert(I128::MIN == Int128::MIN && I128::MAX == Int128::MAX)

  # Unsigned widths & aliases
  assert(UInt8::MIN == 0_u8 && UInt8::MAX == 255_u8)
  assert(U8::MIN == 0_u8 && U8::MAX == 255_u8)
  assert(Byte::MIN == 0_u8 && Byte::MAX == 255_u8)
  assert(UInt16::MIN == 0_u16 && UInt16::MAX == 65535_u16)
  assert(U16::MIN == 0_u16 && U16::MAX == 65535_u16)
  assert(UInt32::MIN == 0_u32 && UInt32::MAX == 4294967295_u32)
  assert(U32::MIN == 0_u32 && U32::MAX == UInt32::MAX)
  assert(U64::MIN == 0_u64 && U64::MAX == UInt64::MAX)
  assert(Size::MIN == 0_u64 && Size::MAX == UInt64::MAX)
  assert(USize::MIN == 0_u64 && USize::MAX == UInt64::MAX)
  assert(U128::MIN == 0_u128 && U128::MAX == UInt128::MAX)

  puts "#{Int8::MIN},#{Int8::MAX},#{Int16::MIN},#{Int16::MAX},#{UInt16::MIN},#{UInt16::MAX}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "-128,127,-32768,32767,0,65535");
    assert_ir_contains(&out.unopt_ir, "i8 -128", "Int8::MIN exact i8 literal in IR");
    assert_ir_contains(&out.unopt_ir, "i16 -32768", "Int16::MIN exact i16 literal in IR");
}

#[test]
fn scalar_float_minmax_inf_nan_epsilon_constants() {
    let out = build_and_run(
        "scalar_float_consts",
        r###"
module ScalarFloatConsts
def main -> Int64
  # Float64 constants
  assert(Float64::MAX > 1.7e308 && Float64::MAX.finite?)
  assert(Float64::MIN < -1.7e308 && Float64::MIN.finite?)
  assert(!Float64::INFINITY.finite? && Float64::INFINITY > Float64::MAX)
  assert(!Float64::NEG_INFINITY.finite? && Float64::NEG_INFINITY < Float64::MIN)
  assert(Float64::NAN.nan? && !(Float64::NAN == Float64::NAN))
  assert(Float64::EPSILON > 0.0 && (1.0 + Float64::EPSILON) > 1.0)
  assert(F64::MAX == Float64::MAX && Float::EPSILON == Float64::EPSILON)

  # Float32 constants
  assert(Float32::MAX > 3.4e38_f32 && Float32::MAX.finite?)
  assert(Float32::MIN < -3.4e38_f32 && Float32::MIN.finite?)
  assert(!Float32::INFINITY.finite? && Float32::INFINITY > Float32::MAX)
  assert(!Float32::NEG_INFINITY.finite? && Float32::NEG_INFINITY < Float32::MIN)
  assert(Float32::NAN.nan?)
  assert(Float32::EPSILON > 0.0_f32 && (1.0_f32 + Float32::EPSILON) > 1.0_f32)
  assert(F32::MAX == Float32::MAX)
  puts "FLOAT_CONSTS_OK"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "FLOAT_CONSTS_OK");
    assert_ir_contains(&out.unopt_ir, "fcmp uno double", "NAN check in IR");
}

#[test]
fn cast_to_u64_exact_and_to_i64_exact_in_range_and_trap() {
    // 1. In-range exact casts across Int64, UInt64, Int128, UInt128
    let out = build_and_run(
        "cast_exact_ok",
        r###"
module CastExactOk
def main -> Int64
  k = Env.args_count
  a: Int64 = k * 42
  u1: UInt64 = a.to_u64_exact
  z: Int64 = k - 1
  u0: UInt64 = z.to_u64_exact
  big_i64: Int64 = Int64::MAX
  u_max: UInt64 = big_i64.to_u64_exact

  b: UInt64 = k.to_u64 * 1000_u64
  i1: Int64 = b.to_i64_exact
  i_max: Int64 = (9223372036854775807_u64).to_i64_exact

  # 128-bit in-range exact casts
  u128_in: UInt128 = k.to_u128 * 999_u128
  i128_in: Int128 = -(k.to_i128 * 555_i128)
  assert(u128_in.to_u64_exact == 999_u64)
  assert(i128_in.to_i64_exact == -555)
  assert(u1 == 42_u64 && u0 == 0_u64 && u_max == 9223372036854775807_u64)
  assert(i1 == 1000 && i_max == Int64::MAX)
  puts "#{u1},#{u0},#{i1},#{u128_in.to_u64_exact},#{i128_in.to_i64_exact}"
  0
end
"###,
    );
    assert_eq!(out.stdout.trim(), "42,0,1000,999,-555");
    assert_ir_contains(&out.unopt_ir, "@dm_contract_fail", "unverified exact cast emits bounds trap");

    // 2. Negative Int64 -> .to_u64_exact MUST trap with exit 101
    build_and_expect_exit(
        "cast_exact_trap_neg_to_u64",
        r###"
module CastExactTrapNeg
def main -> Int64
  x: Int64 = -Env.args_count
  u = x.to_u64_exact
  puts "#{u}"
  0
end
"###,
        101,
    );

    // 3. UInt64 > Int64::MAX -> .to_i64_exact MUST trap with exit 101
    build_and_expect_exit(
        "cast_exact_trap_u64_overflow_i64",
        r###"
module CastExactTrapU64Ovf
def main -> Int64
  u: UInt64 = 0x8000_0000_0000_0000_u64 + (Env.args_count.to_u64 - 1_u64)
  i = u.to_i64_exact
  puts "#{i}"
  0
end
"###,
        101,
    );

    // 4. UInt128 > UInt64::MAX -> .to_u64_exact MUST trap with exit 101
    build_and_expect_exit(
        "cast_exact_trap_u128_overflow_u64",
        r###"
module CastExactTrapU128Ovf
def main -> Int64
  u: UInt128 = (1_u128 << 80_u128) + Env.args_count.to_u128
  v = u.to_u64_exact
  puts "#{v}"
  0
end
"###,
        101,
    );
}

#[test]
fn cast_to_u64_exact_verified_elides_runtime_trap() {
    let out = build_and_run_opts(
        "cast_exact_verified",
        r###"
module CastExactVerified

verified total def nonneg_to_u64(x: Int64) -> res: UInt64
  requires x >= 0
  ensures  res.to_u128 == x.to_u128
  x.to_u64_exact
end

verified total def small_u64_to_i64(u: UInt64) -> res: Int64
  requires u <= 1_000_000_u64
  ensures  res >= 0
  u.to_i64_exact
end

def main -> Int64
  k = Env.args_count
  a = nonneg_to_u64(k * 77)
  b = small_u64_to_i64(k.to_u64 * 88_u64)
  puts "#{a},#{b}"
  0
end
"###,
        &["--verified"],
        &[],
        false,
    );
    assert_eq!(out.stdout.trim(), "77,88");
    // In verified -O2 builds, proven exact casts elide the runtime contract failure call!
    assert!(
        !out.opt_ir.contains("@dm_contract_fail"),
        "expected verified -O2 exact cast to elide @dm_contract_fail in opt IR"
    );
}
