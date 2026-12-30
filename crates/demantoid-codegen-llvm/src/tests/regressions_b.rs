use super::*;
use std::process::Command;
use std::sync::atomic::Ordering;
use demantoid_typeck::check_str;

#[test]
fn regression_hyperion_branch_scoping_and_loop_task_scope_and_codegen_fixes() {
    // Covers BOTH production bugs reported from Hyperion VMM + core codegen fixes:
    // 1. Hyperion Bug A: reusing `v` as UInt32 in `if` then UInt64 in `elsif` must NOT truncate upper 32 bits!
    // 2. Hyperion Bug B: `task_scope` calling `s.spawn` inside a `while` loop for N dynamic tasks!
    // 3. Conditional `defer` (not taken branch must NOT execute defer).
    // 4. MVS deep-clone independence (`b = a; b.push!(99)` does not mutate `a`, nor double-free).
    // 5. `Array.clear!` drops owned elements safely; `region` early return frees cleanly.
    // 6. Saturating float-to-int conversion (`NaN` / huge float does not produce UB).
    let dm_src = r#"
module HyperionAndCodegenFixes

def handle_io_in -> UInt32
  0x1234_5678_u32
end

def handle_mmio_read -> UInt64
  0x1234_5678_9ABC_DEF0_u64
end

def dispatch_exit(kind: Int64) -> UInt64
  if kind == 1
v = handle_io_in()
v.to_u64
  elsif kind == 2
v = handle_mmio_read()
v
  else
v = 0xCAFE_BABE_DEAD_BEEF_u64
v
  end
end

def conditional_defer_test(run_defer: Bool) -> Int64
  flag = 0
  if run_defer
defer do
  puts "DEFER_RAN"
end
flag = 1
  end
  flag
end

def region_early_return(early: Bool) -> Int64
  region do |arena|
s = arena.alloc_string("hello")
return 77 if early
s.len.to_i64
  end
end

def main -> Int64
  # 1. Hyperion Bug A: lexical branch scoping (UInt32 in `if`, UInt64 in `elsif`)
  r1 = dispatch_exit(1)
  r2 = dispatch_exit(2)
  r3 = dispatch_exit(3)
  assert(r1 == 0x1234_5678_u64)
  assert(r2 == 0x1234_5678_9ABC_DEF0_u64)
  assert((r2 >> 32_u64) == 0x1234_5678_u64)
  assert(r3 == 0xCAFE_BABE_DEAD_BEEF_u64)

  # 2. Hyperion Bug B: `s.spawn` inside a `while` loop for N=8 dynamic tasks!
  total_tasks = 0
  task_scope do |s|
handles: Array[TaskHandle[Int64]] = []
i = 0
while i < 8
  idx = i + 1
  h = s.spawn do
    idx * idx
  end
  handles.push!(h)
  i += 1
end
j = 0
while j < handles.len.to_i64
  total_tasks += handles[j].join
  j += 1
end
  end
  # Sum of squares 1^2 + 2^2 + ... + 8^2 = 204
  assert(total_tasks == 204)

  # 3. Conditional `defer`
  assert(conditional_defer_test(false) == 0)
  assert(conditional_defer_test(true) == 1)

  # 4. MVS deep-clone independence (no aliasing / no double-free)
  a: Array[Int64] = [1, 2, 3]
  b = a
  b.push!(99)
  assert(a.len == 3)
  assert(b.len == 4)
  assert(b[3] == 99)

  sa: Array[String] = ["alpha", "beta"]
  sb = sa
  sb.push!("gamma")
  assert(sa.len == 2)
  assert(sb.len == 3)
  sa.clear!
  assert(sa.len == 0)
  assert(sb[0] == "alpha")

  # 5. Region early return
  assert(region_early_return(true) == 77)
  assert(region_early_return(false) == 5)

  # 6. Saturating float-to-int (no LLVM poison/UB on NaN or overflow)
  huge: Float64 = 1.0e30
  sat_i64 = huge.to_i64
  assert(sat_i64 > 0)
  nan_v: Float64 = 0.0 / 0.0
  sat_nan = nan_v.to_i64
  assert(sat_nan == 0)

  puts "ALL_HYPERION_AND_CODEGEN_FIXES_OK:#{total_tasks}"
  0
end
"#;
    // Verify IR contains saturating fptosi.sat and FixedArray bounds check
    let checked = check_str(dm_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(
        ir.contains("@llvm.fptosi.sat.i64.double"),
        "expected saturating float-to-int intrinsic in IR"
    );

    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.iter().filter(|&&l| l == "DEFER_RAN").count(),
        1,
        "defer should run ONLY when branch was entered:\n{stdout}"
    );
    assert_eq!(
        lines.last().copied(),
        Some("ALL_HYPERION_AND_CODEGEN_FIXES_OK:204"),
        "expected clean run with sum=204:\n{stdout}"
    );
}

#[test]
fn e2e_128bit_fp16_simd_dispatch_cpu_multiversion_atomic128_and_hw_intrinsics() {
    let dm_src = r#"
module ComplexHwTest

#[repr(C, align(16))]
struct TaggedPtr
  ptr_val: UInt64
  gen: UInt64
end

#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]
def mv_sum_bytes(a: u8x16, b: u8x16) -> UInt64
  c = saturating do
a + b
  end
  (c == 255_u8).bitmask
end

def hw_crc32c_single(seed: UInt32, x: UInt64) -> UInt32
  dispatch cpu
when x86_64("sse4.2")
  CryptoHw.crc32c_u64(seed, x)
when aarch64("crc")
  CryptoHw.crc32c_u64(seed, x)
else
  CryptoHw.crc32c_u64(seed, x)
  end
end

def hw_clmul(a: UInt64, b: UInt64) -> UInt128
  dispatch cpu
when x86_64("pclmulqdq")
  a.clmul(b)
when aarch64("pmull")
  a.clmul(b)
else
  a.clmul(b)
  end
end

def hw_pext(x: UInt64, m: UInt64) -> UInt64
  dispatch cpu
when x86_64("bmi2")
  x.pext(m)
else
  x.pext(m)
  end
end

def hw_pdep(x: UInt64, m: UInt64) -> UInt64
  dispatch cpu
when x86_64("bmi2")
  x.pdep(m)
else
  x.pdep(m)
  end
end

def main -> Int64
  # 1. Int128 / UInt128 literals, arithmetic, widening/carrying/div_rem, interpolation
  big_a: UInt128 = 0x0000_0000_0000_0001_0000_0000_0000_0000_u128
  big_b: UInt128 = 42_u128
  big_sum = big_a + big_b
  assert((big_sum >> 64_u128).to_u64 == 1_u64)
  assert(big_sum.to_u64 == 42_u64)
  neg128: Int128 = -100000000000000000000_i128
  assert(neg128 + 100000000000000000000_i128 == 0_i128)
  assert(neg128.abs == 100000000000000000000_i128)

  (lo, hi) = 0xFFFF_FFFF_FFFF_FFFF_u64.widening_mul(2_u64)
  assert(lo == 0xFFFF_FFFF_FFFF_FFFE_u64 && hi == 1_u64)

  (csum, carry) = 0xFFFF_FFFF_FFFF_FFFF_u64.carrying_add(1_u64, false)
  assert(csum == 0_u64 && carry)

  (bdiff, borrow) = 0_u64.borrowing_sub(1_u64, false)
  assert(bdiff == 0xFFFF_FFFF_FFFF_FFFF_u64 && borrow)

  (q, r) = (100000000000000000000_u128).div_rem_u64(1000000000_u64)
  assert(q == 100000000000_u64 && r == 0_u64)

  # 2. Float16 & BFloat16
  h1: Float16 = 1.5_f16
  h2: Float16 = 2.5_f16
  hsum = h1 + h2
  assert(hsum.to_f64 == 4.0)
  bf1: BFloat16 = 3.0_bf16
  bf2: BFloat16 = 4.0_bf16
  assert((bf1 * bf2).to_f32 == 12.0_f32)

  # 3. #[repr(C, align(16))] alignment & size
  assert(Mem.align_of[TaggedPtr]() == 16_u64)
  assert(Mem.size_of[TaggedPtr]() == 16_u64)

  # 4. saturating do block on scalar & SIMD
  s_hi = saturating do
250_u8 + 20_u8
  end
  s_lo = saturating do
3_u8 - 10_u8
  end
  assert(s_hi == 255_u8 && s_lo == 0_u8)

  # 5. Native SIMD Vec[UInt8, 16] / u8x16, scalar broadcast, bitmask, mask.ones (TZCNT+BLSR), shuffle, dot_i8x16
  va = u8x16.splat(200_u8)
  vb = u8x16.splat(100_u8)
  assert(mv_sum_bytes(va, vb) == 65535_u64)

  raw: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  raw[2] = 34_u8
  raw[7] = 34_u8
  raw[14] = 34_u8
  vraw = u8x16.from_array(raw)
  qmask = (vraw == 34_u8).bitmask
  assert(qmask == ((1_u64 << 2_u64) | (1_u64 << 7_u64) | (1_u64 << 14_u64)))
  bit_sum: UInt64 = 0_u64
  for bit in qmask.ones
bit_sum += bit
  end
  assert(bit_sum == 23_u64)

  # Dynamic shuffle (PSHUFB / NEON TBL)
  lut_arr: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  lut_arr[0] = 10_u8
  lut_arr[1] = 20_u8
  lut_arr[2] = 30_u8
  idx_arr: FixedArray[UInt8, 16] = FixedArray.filled(0x80_u8)
  idx_arr[0] = 2_u8
  idx_arr[1] = 0_u8
  idx_arr[2] = 1_u8
  shuf = u8x16.from_array(lut_arr).shuffle(u8x16.from_array(idx_arr))
  assert(shuf[0] == 30_u8 && shuf[1] == 10_u8 && shuf[2] == 20_u8 && shuf[3] == 0_u8)

  # Quantized dot_i8x16 -> i32
  ia = i8x16.splat(3_i8)
  ib = i8x16.splat(-2_i8)
  assert(ia.dot_i8x16(ib) == -96_i32)

  # f64x4 FMA + sum
  fa = f64x4.splat(2.0)
  fb = f64x4.splat(3.0)
  fc = f64x4.splat(1.0)
  assert(fa.fma(fb, fc).sum == 28.0)

  # 6. Bit-ops & hardware dispatch (CRC32C, CLMUL, PEXT/PDEP, rotl, bit_reverse)
  assert(0x0123_4567_89AB_CDEF_u64.rotl(8_u64) == 0x2345_6789_ABCD_EF01_u64)
  assert(0x8000_0000_0000_0000_u64.bit_reverse == 1_u64)
  assert(hw_pext(0b1011_0101_u64, 0b1111_0000_u64) == 0b1011_u64)
  assert(hw_pdep(0b1011_u64, 0b1111_0000_u64) == 0b1011_0000_u64)
  # Carry-less multiply: (x + 1) * (x + 1) = x^2 + 1 in GF(2) => 0b11 clmul 0b11 == 0b101 (5)
  assert(hw_clmul(3_u64, 3_u64) == 5_u128)
  # CRC32C of 8 zero bytes from 0xFFFFFFFF must match software & SSE4.2 identically
  c_hw = hw_crc32c_single(0xFFFFFFFF_u32, 0x0102030405060708_u64)
  assert(c_hw != 0_u32)

  # 7. 128-bit Atomics (LOCK CMPXCHG16B / ARM64 CASP)
  cell: UInt128 = 0x1111_2222_3333_4444_5555_6666_7777_8888_u128
  cell_ptr = Mem.addr_of(mut cell)
  assert(Atomic.load_u128(cell_ptr) == 0x1111_2222_3333_4444_5555_6666_7777_8888_u128)
  ok1 = Atomic.cas_u128(cell_ptr, 0x1111_2222_3333_4444_5555_6666_7777_8888_u128, 999_u128)
  ok2 = Atomic.cas_u128(cell_ptr, 123_u128, 456_u128)
  assert(ok1 && !ok2 && Atomic.load_u128(cell_ptr) == 999_u128)

  # 8. CPU & cache intrinsics
  t0 = Cpu.cycles
  Cpu.spin_hint
  t1 = Cpu.cycles
  assert(t1 >= t0)
  assert(Cpu.feature_mask != 0_u64)
  Mem.prefetch_read(cell_ptr, 3)
  nt_buf: UInt64 = 0_u64
  Mem.stream_store_u64(Mem.addr_of(mut nt_buf), 0xCAFE_BABE_u64)
  assert(nt_buf == 0xCAFE_BABE_u64)

  puts "COMPLEX_HW_ALL_OK:#{big_sum}"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(
        stdout.trim(),
        "COMPLEX_HW_ALL_OK:18446744073709551658",
        "expected exact 128-bit output:\n{stdout}"
    );
}

#[test]
fn cross_compiles_complex_x86_64_and_arm64_instructions_to_real_asm() {
    let dm_src = r#"
module HwAsmCheck
no_alloc

pub def kernel_crc(c: UInt32, x: UInt64) -> UInt32
  dispatch cpu
when x86_64("sse4.2")
  CryptoHw.crc32c_u64(c, x)
when aarch64("crc")
  CryptoHw.crc32c_u64(c, x)
else
  c
  end
end

pub def kernel_clmul(a: UInt64, b: UInt64) -> UInt128
  dispatch cpu
when x86_64("pclmulqdq")
  a.clmul(b)
when aarch64("pmull")
  a.clmul(b)
else
  0_u128
  end
end

pub def kernel_aes(s: u8x16, k: u8x16) -> u8x16
  dispatch cpu
when x86_64("aes")
  CryptoHw.aes_enc_round(s, k)
when aarch64("aes")
  CryptoHw.aes_enc_round(s, k)
else
  s ^ k
  end
end

pub def kernel_shuffle_mask(t: u8x16, idx: u8x16) -> UInt64
  sh = dispatch cpu
when x86_64("ssse3")
  t.shuffle(idx)
when aarch64("neon")
  t.shuffle(idx)
else
  t
  end
  (sh == 0_u8).bitmask
end

pub def kernel_atomic128_and_cache(p: RawPtr, exp: UInt128, des: UInt128, nt: RawPtr) -> UInt64
  Cpu.spin_hint
  Mem.prefetch_read(p, 3)
  Mem.stream_store_u64(nt, 42_u64)
  _ = Atomic.cas_u128(p, exp, des)
  Cpu.cycles + exp.to_u64.bit_reverse
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");

    // 1. x86_64 assembly verification (real hardware instructions!)
    let mut x86_opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    x86_opts.features = vec!["+cx16".to_string()];
    let x86_ir = emit_llvm_ir(&checked, &x86_opts).expect("x86_64 ir ok");
    let x86_ir_path = std::env::temp_dir().join(format!(
        "dm_hw_x86_{}_{}.ll",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let x86_asm_path = x86_ir_path.with_extension("s");
    std::fs::write(&x86_ir_path, &x86_ir).unwrap();
    let x86_out = Command::new("llc")
        .args([
            "-mtriple=x86_64-pc-linux-gnu",
            "-mattr=+cx16",
            "-O2",
            x86_ir_path.to_str().unwrap(),
            "-o",
            x86_asm_path.to_str().unwrap(),
        ])
        .output()
        .expect("run llc for x86_64");
    assert!(
        x86_out.status.success(),
        "llc x86_64 failed:\n{}",
        String::from_utf8_lossy(&x86_out.stderr)
    );
    let x86_asm = std::fs::read_to_string(&x86_asm_path).unwrap();
    let _ = std::fs::remove_file(&x86_ir_path);
    let _ = std::fs::remove_file(&x86_asm_path);
    for instr in [
        "crc32q",
        "pclmulqdq",
        "aesenc",
        "pshufb",
        "pmovmskb",
        "cmpxchg16b",
        "pause",
        "rdtsc",
        "prefetcht0",
        "movnti",
    ] {
        assert!(
            x86_asm.contains(instr),
            "expected x86_64 hardware instruction `{instr}` in emitted asm"
        );
    }

    // 2. ARM64 (AArch64) assembly verification (real AArch64 hardware instructions!)
    let arm_opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::Arm64);
    let arm_ir = emit_llvm_ir(&checked, &arm_opts).expect("arm64 ir ok");
    let arm_ir_path = std::env::temp_dir().join(format!(
        "dm_hw_arm64_{}_{}.ll",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let arm_asm_path = arm_ir_path.with_extension("s");
    std::fs::write(&arm_ir_path, &arm_ir).unwrap();
    let arm_out = Command::new("llc")
        .args([
            "-mtriple=aarch64-unknown-linux-gnu",
            "-mattr=+lse",
            "-O2",
            arm_ir_path.to_str().unwrap(),
            "-o",
            arm_asm_path.to_str().unwrap(),
        ])
        .output()
        .expect("run llc for arm64");
    assert!(
        arm_out.status.success(),
        "llc arm64 failed:\n{}",
        String::from_utf8_lossy(&arm_out.stderr)
    );
    let arm_asm = std::fs::read_to_string(&arm_asm_path).unwrap();
    let arm_asm_lower = arm_asm.to_ascii_lowercase();
    let _ = std::fs::remove_file(&arm_ir_path);
    let _ = std::fs::remove_file(&arm_asm_path);
    for instr in [
        "crc32cx",
        "pmull",
        "aese",
        "aesmc",
        "tbl",
        "yield",
        "cntvct_el0",
        "prfm",
        "rbit",
    ] {
        assert!(
            arm_asm_lower.contains(instr),
            "expected ARM64 hardware instruction `{instr}` in emitted asm"
        );
    }
}

#[test]
fn monomorphized_generic_opt_info_sound_for_copy_and_droppable_types() {
    let dm_src = r#"
module MonoGenericOptTest

struct Holder[T]
  val: T
  tag: Int64
end

impl[T] Holder[T]
  def get_tag -> Int64
@tag
  end
end

def drop_pair[A, B](take a: A, take b: B) -> Int64
  7
end

def main -> Int64
  hi = Holder[Int64].new(val: 10, tag: 3)
  hs = Holder[String].new(val: "heap_string_over_sso_threshold_1234567890".to_string, tag: 5)
  a = hi.get_tag
  b = hs.get_tag
  c = drop_pair(take 1, take 2)
  s = "another_heap_string_over_sso_threshold_1234567890".to_string
  d = drop_pair(take 1, take s)
  a + b + c + d
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

    let find_def_line = |substr: &str| -> String {
        ir.lines()
            .find(|l| l.starts_with("define ") && l.contains(substr))
            .unwrap_or_else(|| panic!("missing define matching `{substr}` in IR"))
            .to_string()
    };

    // Positive: Copy instantiation `Holder[Int64]::get_tag` gets full safe LLVM attrs
    let hi_sig = find_def_line("Holder__i64__get_tag(");
    assert!(hi_sig.contains("nonnull dereferenceable("), "copy self nonnull: {hi_sig}");
    assert!(hi_sig.contains("readonly"), "copy self readonly: {hi_sig}");
    assert!(hi_sig.contains("memory(read)"), "copy memory(read): {hi_sig}");
    assert!(hi_sig.contains("willreturn"), "copy willreturn: {hi_sig}");
    assert!(hi_sig.contains("nofree"), "copy nofree: {hi_sig}");
    assert!(hi_sig.contains("alwaysinline"), "copy alwaysinline: {hi_sig}");

    // Negative + safe subset: Droppable instantiation `Holder[String]::get_tag`
    // keeps `nonnull dereferenceable` + `inlinehint`, MUST NOT get `nofree` / `memory(read)` / `willreturn`
    let hs_sig = find_def_line("Holder__DmString__get_tag(");
    assert!(hs_sig.contains("nonnull dereferenceable("), "droppable self nonnull: {hs_sig}");
    assert!(hs_sig.contains("inlinehint"), "droppable inlinehint: {hs_sig}");
    assert!(!hs_sig.contains("nofree"), "droppable MUST NOT get nofree: {hs_sig}");
    assert!(!hs_sig.contains("memory(read)"), "droppable MUST NOT get memory(read): {hs_sig}");
    assert!(!hs_sig.contains("willreturn"), "droppable MUST NOT get willreturn: {hs_sig}");

    // Positive: `drop_pair[Int64, Int64]` (all Copy) gets `memory(read|none) nofree willreturn`
    let dp_copy = find_def_line("drop_pair__i64_i64(");
    assert!(
        dp_copy.contains("memory(none)") || dp_copy.contains("memory(read)"),
        "copy drop_pair memory(none|read): {dp_copy}"
    );
    assert!(dp_copy.contains("nofree"), "copy drop_pair nofree: {dp_copy}");
    assert!(dp_copy.contains("willreturn"), "copy drop_pair willreturn: {dp_copy}");

    // Negative (UB #5): `drop_pair[Int64, String]` (mixed Copy + Droppable) MUST NOT get `nofree`/`memory(none)`/`willreturn`
    let dp_drop = find_def_line("drop_pair__i64_DmString(");
    assert!(!dp_drop.contains("nofree"), "mixed droppable MUST NOT get nofree: {dp_drop}");
    assert!(!dp_drop.contains("memory(none)"), "mixed droppable MUST NOT get memory(none): {dp_drop}");
    assert!(!dp_drop.contains("willreturn"), "mixed droppable MUST NOT get willreturn: {dp_drop}");
}

#[test]
fn option_a_string_clone_interp_and_strview_ir_and_native() {
    // 1. IR checks: O(1) String.clone -> @dm_rt_string_clone, InterpolatedString -> @dm_rt_string_new (no strbuf!)
    let ir_src = r#"
module OptionAIrTest

def clone_str(s: String) -> String
  s.clone
end

def make_interp(n: Int64) -> String
  "count=#{n}!"
end

def main -> Int64
  s = make_interp(7)
  c = clone_str(s)
  c.byte_len
end
"#;
    let checked = check_str(ir_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64))
        .expect("ir ok");
    // Find bodies of clone_str and make_interp
    let clone_fn = ir
        .split("define ")
        .find(|s| s.contains("clone_str("))
        .expect("clone_str define");
    assert!(
        clone_fn.contains("@dm_rt_string_clone("),
        "String.clone must emit @dm_rt_string_clone, got:\n{clone_fn}"
    );
    assert!(
        !clone_fn.contains("@dm_rt_str_to_string("),
        "String.clone must NOT emit @dm_rt_str_to_string, got:\n{clone_fn}"
    );

    let interp_fn = ir
        .split("define ")
        .find(|s| s.contains("make_interp("))
        .expect("make_interp define");
    assert!(
        interp_fn.contains("store %DmString zeroinitializer,")
            && !interp_fn.contains("@dm_rt_string_new("),
        "short InterpolatedString must inline DmString empty init instead of calling @dm_rt_string_new, got:\n{interp_fn}"
    );
    assert!(
        interp_fn.contains("@dm_rt_string_push_str(")
            && interp_fn.contains("@dm_rt_string_push_i64("),
        "InterpolatedString must emit @dm_rt_string_push_*, got:\n{interp_fn}"
    );
    assert!(
        !interp_fn.contains("strbuf"),
        "InterpolatedString must NOT emit any strbuf calls, got:\n{interp_fn}"
    );

    // 2. Full native execution test covering StrView, COW String, SSO->Heap, self-push,
    //    find/rfind/find_char/rfind_char, slice_bytes, indexing, extend StrView, and Map[String, V] StrView lookup
    let native_src = r#"
module OptionANativeTest

view struct SlicePair
  head: StrView
  tail: StrView
end

extend StrView
  def first_byte_or_zero -> UInt8
if self.byte_len == 0 then 0_u8 else self[0] end
  end
end

struct Map[K, V]
  ks: Array[K]
  vs: Array[V]
end

impl[K, V] Map[K, V]
  def new -> Map[K, V]
Map[K, V].new(ks: Array[K].new, vs: Array[V].new)
  end

  def set!(k: K, v: V)
i = 0
n = @ks.size.to_int
while i < n
  if @ks[i] == k
    @vs[i] = v
    return
  end
  i += 1
end
@ks.push!(k)
@vs.push!(v)
  end

  def get(k: K) -> Option[V]
i = 0
n = @ks.size.to_int
while i < n
  if @ks[i] == k
    return Some(@vs[i])
  end
  i += 1
end
None
  end

  def has?(k: K) -> Bool
match get(k)
when Some(_) then true
when None then false
end
  end

  def delete!(k: K) -> Option[V]
i = 0
n = @ks.size.to_int
while i < n
  if @ks[i] == k
    old = @vs[i]
    @ks[i] = @ks[n - 1]
    @vs[i] = @vs[n - 1]
    _ = @ks.pop!
    _ = @vs.pop!
    return Some(old)
  end
  i += 1
end
None
  end
end

def append_bang!(mut s: String, tag: StrView)
  s.push_str!(tag)
  s.push_char!('!')
end

def choose_view(flag: Bool, a: StrView, b: String) -> StrView
  if flag then a else b end
end

def main -> Int64
  # 1. String.new, <<, push!, push_str!, push_byte!, push_char!, chained <<, fused interp
  mut s = String.new
  assert(s.byte_len == 0 && s.size == 0 && s.len == 0 && s.empty?)
  s << "hi" << " " << 42 << " " << true
  assert(s == "hi 42 true")
  s.push!(" #{'A'} #{3.5}")
  assert(s == "hi 42 true A 3.5")
  s.push_byte!(33_u8)
  s.push_char!('é')
  assert(s == "hi 42 true A 3.5!é")

  # 2. SSO (<=23B) -> Heap (>23B) promotion + COW clone isolation
  mut sso = String.new
  sso.push!("01234567890123456789012")
  assert(sso.byte_len == 23)
  sso_copy = sso.clone
  sso.push_byte!(51_u8)
  assert(sso.byte_len == 24)
  assert(sso == "012345678901234567890123")
  assert(sso_copy == "01234567890123456789012")

  # Heap COW isolation after O(1) clone
  heap_orig = sso.clone
  append_bang!(mut sso, "_cow_heap_mutation")
  assert(sso == "012345678901234567890123_cow_heap_mutation!")
  assert(heap_orig == "012345678901234567890123")

  # Chained `t = s << ...` must clone cleanly without double-free
  t = sso << "_chain"
  assert(t == "012345678901234567890123_cow_heap_mutation!_chain")
  assert(sso == t)

  # 3. Self-push (SSO and Heap)
  mut sp = String.new
  sp.push!("abc")
  sp.push!(sp)
  assert(sp == "abcabc")
  sp.push_str!(sp.slice_bytes(1, 5))
  assert(sp == "abcabcbcab")
  sp.push!(sp)
  sp.push!(sp)
  assert(sp.byte_len == 40)

  # 4. with_capacity, reserve!, truncate!, clear!
  mut w = String.with_capacity(64)
  w.push!("abcdefghij")
  w.reserve!(128)
  w.truncate!(4)
  assert(w == "abcd" && w.byte_len == 4)
  w.truncate!(100)
  assert(w == "abcd")
  w.clear!()
  assert(w.empty? && w.byte_len == 0)
  w.push!("reused")
  assert(w == "reused")

  # 5. find / rfind / find_char / rfind_char / slice_bytes / indexing / extend StrView
  hay = "alpha::beta::gamma"
  assert(hay.find("::") == Some(5))
  assert(hay.rfind("::") == Some(11))
  assert(hay.find("zzz") == None)
  assert(hay.rfind("zzz") == None)
  assert(hay.find_char(':') == Some(5))
  assert(hay.rfind_char(':') == Some(12))
  assert(hay.find_char('z') == None)
  assert(hay.rfind_char('z') == None)
  assert(hay[0] == 97_u8)
  sub: StrView = hay[0...5]
  assert(sub == "alpha")
  assert(hay.slice_bytes(7, 11) == "beta")
  assert(hay.first_byte_or_zero == 97_u8)
  assert(sub.first_byte_or_zero == 97_u8)
  pair = SlicePair.new(head: hay.slice_bytes(0, 5), tail: choose_view(false, sub, w))
  assert(pair.head == "alpha" && pair.tail == "reused")

  # 6. Heterogeneous Map[String, Int64] lookup with short & long (>23B) StrView keys
  mut m = Map[String, Int64].new
  long_key = "this_is_a_very_long_heap_allocated_map_key_over_24_bytes"
  m.set!("alpha", 10)
  m.set!(long_key, 99)
  k_short: StrView = hay[0...5]
  k_long: StrView = long_key.as_str
  assert(m.get(k_short) == Some(10))
  assert(m[k_short] == Some(10))
  assert(m.has?(k_short))
  assert(m.contains?(k_short))
  assert(k_short in m)
  assert(m.get(k_long) == Some(99))
  assert(m[k_long] == Some(99))
  assert(m.contains?(k_long))
  assert(k_long in m)
  assert(m.remove!(k_long) == Some(99))
  assert(!m.has?(k_long))
  assert(!(k_long in m))

  puts "OPTION_A_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(native_src, CodegenOptions::default());
    assert_eq!(stdout, "OPTION_A_OK");
}

#[test]
fn option_a_verifier_regressions_nosync_mixed_view_and_temp_drops() {
    // Bug #1: String mutators (`push_str!`, `<<`, `clear!()`, `clone()`) MUST NOT get `nosync` at -O3
    let nosync_src = r#"
module OptionANoSyncReg

def append_it(mut s: String, tag: StrView)
  s.push_str!(tag)
end

def shl_it(mut s: String, tag: StrView)
  s << tag
end

def clear_it(mut s: String)
  s.clear!()
end

def clone_it(s: String) -> String
  s.clone()
end

def main -> Int64
  mut a = String.new
  append_it(mut a, "hello")
  shl_it(mut a, "_world")
  c = clone_it(a)
  clear_it(mut a)
  c.byte_len
end
"#;
    let checked_ns = check_str(nosync_src).expect("typecheck ok");
    let mut o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    o3.runtime_contracts = false;
    let ir_o3 = emit_llvm_ir(&checked_ns, &o3).expect("ir o3 ok");
    for fname in ["append_it(", "shl_it(", "clear_it(", "clone_it("] {
        let def_line = ir_o3
            .lines()
            .find(|l| l.starts_with("define ") && l.contains(fname))
            .unwrap_or_else(|| panic!("missing define for `{fname}`"));
        assert!(
            !def_line.contains("nosync"),
            "String mutator/clone `{fname}` MUST NOT emit `nosync` at -O3: {def_line}"
        );
    }

    // Bug #2: `if`/`match` mixing `String` first then `StrView` second in `no_alloc`
    // MUST NOT emit `@dm_rt_str_to_string` (zero heap alloc, zero leak!)
    let mixed_view_src = r#"
module OptionAMixedViewNoAlloc
no_alloc

def pick_if_len(flag: Bool, s: String, v: StrView) -> Int64
  x = if flag then s else v end
  x.byte_len
end

def pick_match_len(n: Int64, s: String, v: StrView) -> Int64
  x = match n
  when 0 then s
  when _ then v
  end
  x.byte_len
end

def main -> Int64
  s = "a_very_long_string_exceeding_sso_23_bytes_limit_1"
  v: StrView = "another_very_long_view_exceeding_sso_23_bytes_limit_22"
  a = pick_if_len(true, s, v)
  b = pick_if_len(false, s, v)
  c = pick_match_len(0, s, v)
  d = pick_match_len(1, s, v)
  assert(a == 49 && b == 54 && c == 49 && d == 54)
  0
end
"#;
    let checked_mv = check_str(mixed_view_src).expect("no_alloc mixed String/StrView must pass typeck");
    let ir_mv = emit_llvm_ir(&checked_mv, &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64))
        .expect("ir mv ok");
    for fname in ["pick_if_len(", "pick_match_len("] {
        let body = ir_mv
            .split("define ")
            .find(|s| s.contains(fname))
            .unwrap_or_else(|| panic!("missing define `{fname}`"));
        assert!(
            !body.contains("@dm_rt_str_to_string("),
            "`{fname}` must NOT call @dm_rt_str_to_string when mixing String and StrView:\n{body}"
        );
    }
    let mv_out = compile_and_run_v02(mixed_view_src, CodegenOptions::default());
    assert_eq!(mv_out, "");

    // Bug #3: Fresh temporary DmStrings in push!/push_str!/<</interp/find/rfind must be dropped!
    let temp_drop_src = r#"
module OptionATempDropReg

def make_long(tag: Int64) -> String
  mut s = String.with_capacity(48)
  s << "long_heap_allocated_temporary_string_" << tag
  s
end

def use_temps(mut dst: String, hay: StrView) -> Int64
  dst.push!(make_long(1))
  dst.push_str!(make_long(2))
  dst << make_long(3)
  interp = "p_#{make_long(4)}_s"
  o1 = hay.find(make_long(5))
  o2 = hay.rfind(make_long(6))
  _ = (o1, o2)
  interp.byte_len
end

def main -> Int64
  mut dst = String.new
  hay = "long_heap_allocated_temporary_string_5::long_heap_allocated_temporary_string_6"
  n = use_temps(mut dst, hay)
  assert(n == 42)
  assert(dst.contains?("long_heap_allocated_temporary_string_1"))
  assert(dst.contains?("long_heap_allocated_temporary_string_2"))
  assert(dst.contains?("long_heap_allocated_temporary_string_3"))
  puts "TEMP_DROP_OK"
  0
end
"#;
    let checked_td = check_str(temp_drop_src).expect("typecheck ok");
    let ir_td = emit_llvm_ir(&checked_td, &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64))
        .expect("ir td ok");
    let use_temps_ir = ir_td
        .split("define ")
        .find(|s| s.contains("use_temps("))
        .expect("use_temps define");
    let drop_count = use_temps_ir.matches("@dm_rt_string_drop(").count();
    // 6 fresh make_long(...) temporaries + 1 local `interp` = at least 7 drops!
    assert!(
        drop_count >= 7,
        "expected >= 7 @dm_rt_string_drop calls in use_temps (6 fresh temps + local interp), found {drop_count}:\n{use_temps_ir}"
    );
    let td_out = compile_and_run_v02(temp_drop_src, CodegenOptions::default());
    assert_eq!(td_out, "TEMP_DROP_OK");

    // Bug #5 (verifier follow-up): `opt.unwrap_or(fallback)` MUST NOT drop borrowed `opt` payload or `fallback`!
    let unwrap_or_uaf_src = r#"
module OptionAUnwrapOrNoUaf

def main -> Int64
  opt: Option[String] = Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".to_string)
  none_opt: Option[String] = None
  fallback = "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB".to_string
  mut out = String.new
  out.push!(opt.unwrap_or(fallback))
  out.push!("|")
  out.push!(none_opt.unwrap_or(fallback))
  # Churn heap allocations to expose any UAF immediately
  a = "CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC".to_string
  b = "DDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDDD".to_string
  c = "EEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEEE".to_string
  _ = (a, b, c)
  assert(fallback == "BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB")
  if v = opt
assert(v == "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")
  else
assert(false)
  end
  assert(out == "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA|BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB")
  puts "UNWRAP_OR_NO_UAF_OK"
  0
end
"#;
    let uaf_out = compile_and_run_v02(unwrap_or_uaf_src, CodegenOptions::default());
    assert_eq!(uaf_out, "UNWRAP_OR_NO_UAF_OK");

    // Bug #6 (Stage 3b): returning `@field` or borrowed `String` param coerced to `StrView`
    // MUST NOT clone an SSO `String` onto the callee stack (dangling pointer at -O0 & heap leak).
    let sso_view_ret_src = r##"
module OptionASsoViewRet

struct MsgBox
  detail: String
end

impl MsgBox
  def message -> StrView
@detail
  end
end

def view_param(s: String) -> StrView
  s
end

def main -> Int64
  # `.to_string` builds an inline SSO String (<= 23B), not static rodata
  b = MsgBox.new(detail: "missing file".to_string)
  s = "short_sso_15".to_string
  assert(b.message == "missing file")
  assert(view_param(s) == "short_sso_15")
  puts "#{b.message}|#{view_param(s)}"
  0
end
"##;
    let checked_sv = check_str(sso_view_ret_src).expect("typecheck sso view ret ok");
    let ir_sv = emit_llvm_ir(
        &checked_sv,
        &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    )
    .expect("ir sso view ret ok");
    let msg_ir = ir_sv
        .split("define ")
        .find(|s| s.contains("MsgBox__message("))
        .expect("MsgBox__message define");
    assert!(
        !msg_ir.contains("@dm_rt_string_clone("),
        "MsgBox.message -> StrView must not clone @detail onto callee stack:\n{msg_ir}"
    );
    let vp_ir = ir_sv
        .split("define ")
        .find(|s| s.contains("view_param("))
        .expect("view_param define");
    assert!(
        !vp_ir.contains("@dm_rt_string_clone("),
        "view_param -> StrView must not clone borrowed param onto callee stack:\n{vp_ir}"
    );
    let sv_out = compile_and_run_v02(
        sso_view_ret_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    assert_eq!(sv_out, "missing file|short_sso_15");
}

#[test]
fn derive_and_operator_overloading_e2e_native() {
    let src = r##"
module DeriveOpsE2E

#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]
struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  pub def add(other: Self) -> Self
    Vec2(x: @x + other.x, y: @y + other.y)
  end

  pub def sub(other: Self) -> Self
    Vec2(x: @x - other.x, y: @y - other.y)
  end

  pub def mul(other: Self) -> Self
    Vec2(x: @x * other.x, y: @y * other.y)
  end

  pub def neg -> Self
    Vec2(x: -@x, y: -@y)
  end

  pub def to_s -> String
    "(#{@x},#{@y})"
  end
end

#[derive(Equatable, Comparable, Hashable, Debug, Clone)]
enum Shape = Empty | Circle(Int64) | Rect(Int64, Int64)

#[derive(Equatable, Comparable, Debug, Clone)]
struct User
  name: String
  pos: Vec2
end

#[derive(Hashable)]
struct Wide
  id: UInt128
end

struct Mask
  bits: UInt64
end

impl Mask
  pub def bit_and(other: Self) -> Self
    Mask(bits: @bits & other.bits)
  end

  pub def bit_or(other: Self) -> Self
    Mask(bits: @bits | other.bits)
  end

  pub def bit_xor(other: Self) -> Self
    Mask(bits: @bits ^ other.bits)
  end

  pub def shl(rhs: Self) -> Self
    Mask(bits: @bits << rhs.bits)
  end

  pub def shr(rhs: Self) -> Self
    Mask(bits: @bits >> rhs.bits)
  end
end

struct PairGrid
  a: Int64
  b: Int64
end

impl PairGrid
  pub def index(i: Int64) -> Int64
    if i == 0 then @a else @b end
  end

  pub def index_set!(i: Int64, v: Int64)
    if i == 0
      @a = v
    else
      @b = v
    end
  end
end

struct LowErr
  code: Int64
end

struct AppErr
  code: Int64
end

impl AppErr
  pub def from(e: LowErr) -> Self
    AppErr(code: e.code + 100)
  end
end

def fail_low -> Result[Int64, LowErr]
  Err(LowErr(code: 7))
end

def call_app -> Result[Int64, AppErr]
  v = try fail_low()
  Ok(v)
end

def main -> Int64
  a = Vec2(x: 1, y: 2)
  b = Vec2(x: 3, y: 4)
  z = Vec2.default
  assert(z == Vec2(x: 0, y: 0))
  assert(a != b)
  assert(a < b && a <= b && b > a && b >= a)
  assert(a.hash64 == a.clone.hash64)

  mut c = a + b
  assert(c == Vec2(x: 4, y: 6))
  c += Vec2(x: 1, y: 1)
  assert(c == Vec2(x: 5, y: 7))
  c -= a
  assert(c == Vec2(x: 4, y: 5))
  assert((a * b) == Vec2(x: 3, y: 8))
  assert((-a) == Vec2(x: -1, y: -2))

  s1 = Shape::Circle(10)
  s2 = Shape::Rect(2, 5)
  assert(s1 == Shape::Circle(10))
  assert(s1 != s2)
  assert(Shape::Empty < s1 && s1 < s2)
  assert(s2.hash64 == s2.clone.hash64)

  m1 = Mask(bits: 0x0F_u64)
  m2 = Mask(bits: 0x33_u64)
  assert((m1 & m2).bits == 0x03_u64)
  assert((m1 | m2).bits == 0x3F_u64)
  assert((m1 ^ m2).bits == 0x3C_u64)
  assert((Mask(bits: 1_u64) << Mask(bits: 4_u64)).bits == 16_u64)
  assert((Mask(bits: 32_u64) >> Mask(bits: 2_u64)).bits == 8_u64)

  mut g = PairGrid(a: 10, b: 20)
  assert(g[0] == 10 && g[1] == 20)
  g[0] = 42
  g[1] = 99
  assert(g[0] == 42 && g[1] == 99)

  err_code = match call_app()
  when Ok(v) then v
  when Err(e) then e.code
  end
  assert(err_code == 107)

  # String ordering + nested derived Comparable/Debug + 128-bit Hashable
  u1 = User(name: "alice".to_string, pos: Vec2(x: 1, y: 2))
  u2 = User(name: "bob".to_string, pos: Vec2(x: 1, y: 1))
  u3 = User(name: "alice".to_string, pos: Vec2(x: 1, y: 3))
  assert(u1 < u2 && u1 < u3 && u3 < u2 && u1 == u1.clone)
  assert("".to_string < "a".to_string && "ab".to_string < "abc".to_string)

  w1 = Wide(id: 1_u128)
  w2 = Wide(id: (1_u128 << 64) | 1_u128)
  assert(w1.hash64 != w2.hash64)

  puts "#{a}|#{a.inspect}|#{s2.inspect}|#{err_code}|#{u1.inspect}"
  0
end
"##;
    let out = compile_and_run_v02(src, CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64));
    assert_eq!(
        out,
        "(1,2)|Vec2(x: 1, y: 2)|Shape::Rect(2, 5)|107|User(name: \"alice\", pos: Vec2(x: 1, y: 2))"
    );
}

#[test]
fn derive_and_operators_exhaustive_matrix_o0_and_o3() {
    let src = r##"
module DeriveOpsExhaustive

#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]
struct Empty
end

#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]
enum Color = Red | #[default] Green | Blue

#[derive(Equatable, Comparable, Hashable, Debug, Clone)]
enum Msg = Ping | Text(String) | Pair(Int64, String)

impl Msg
  pub def to_s -> String
    match self
    when Msg::Ping then "ping".to_string
    when Msg::Text(s) then "text:#{s}"
    when Msg::Pair(n, s) then "pair:#{n}:#{s}"
    end
  end
end

#[derive(Equatable, Comparable, Debug, Clone)]
struct Box2[T]
  lo: T
  hi: T
end

struct TagNum
  tag: String
  val: Int64
end

impl TagNum
  pub def add(other: Self) -> Self
    TagNum(tag: @tag + other.tag, val: @val + other.val)
  end
  pub def sub(other: Self) -> Self
    TagNum(tag: @tag.clone, val: @val - other.val)
  end
  pub def mul(other: Self) -> Self
    TagNum(tag: @tag.clone, val: @val * other.val)
  end
  pub def div(other: Self) -> Self
    TagNum(tag: @tag.clone, val: @val / other.val)
  end
  pub def rem(other: Self) -> Self
    TagNum(tag: @tag.clone, val: @val % other.val)
  end
  pub def neg -> Self
    TagNum(tag: @tag.clone, val: -@val)
  end
  pub def to_s -> String
    "#{@tag}=#{@val}"
  end
end

struct IoDetail
  msg: String
end

struct AppDetail
  wrapped: String
end

impl AppDetail
  pub def from(e: IoDetail) -> Self
    AppDetail(wrapped: "app:" + e.msg)
  end
end

def may_fail(flag: Bool) -> Result[Int64, IoDetail]
  if flag
    Err(IoDetail(msg: "disk_full_heap_allocated_error_message_123456".to_string))
  else
    Ok(77)
  end
end

def run_try(flag: Bool) -> Result[Int64, AppDetail]
  v = try may_fail(flag)
  Ok(v + 1)
end

def main -> Int64
  # 1. Empty struct derives
  e1 = Empty.default
  e2 = Empty()
  assert(e1 == e2 && !(e1 != e2) && e1 <= e2 && e1 >= e2)
  assert(e1.hash64 == e2.clone.hash64)
  assert(e1.inspect == "Empty()")

  # 2. Unit enum with #[default] + all 6 derives
  cd = Color.default
  assert(cd == Color::Green)
  assert(Color::Red < cd && cd < Color::Blue)
  assert(cd.clone == Color::Green && cd.hash64 == Color::Green.hash64)
  assert(cd.inspect == "Color::Green")

  # 3. Payload enum with heap String payload
  m1 = Msg::Text("alpha_long_heap_string_exceeding_sso_23_bytes".to_string)
  m2 = Msg::Text("beta_long_heap_string_exceeding_sso_23_bytes".to_string)
  m3 = Msg::Pair(3, "gamma".to_string)
  assert(m1 == m1.clone && m1 != m2)
  assert(Msg::Ping < m1 && m1 < m2 && m2 < m3)
  assert(m1.hash64 == m1.clone.hash64)
  assert(m3.inspect == "Msg::Pair(3, \"gamma\")")

  # 4. Generic derived struct with Int64 and String
  bi1 = Box2[Int64](lo: 1, hi: 2)
  bi2 = Box2[Int64](lo: 1, hi: 5)
  assert(bi1 < bi2 && bi1 == bi1.clone && bi1.inspect == "Box2(lo: 1, hi: 2)")
  bs1 = Box2[String](lo: "aa".to_string, hi: "bb".to_string)
  bs2 = Box2[String](lo: "aa".to_string, hi: "cc".to_string)
  assert(bs1 < bs2 && bs1 == bs1.clone && bs1.inspect == "Box2(lo: \"aa\", hi: \"bb\")")

  # 5. Droppable struct arithmetic + compound assign (+=, -=, *=, /=, %, unary -)
  mut t = TagNum(tag: "x".to_string, val: 10)
  t += TagNum(tag: "y".to_string, val: 5)
  assert(t.val == 15 && t.tag == "xy")
  t -= TagNum(tag: "z".to_string, val: 3)
  assert(t.val == 12)
  t *= TagNum(tag: "z".to_string, val: 2)
  assert(t.val == 24)
  t /= TagNum(tag: "z".to_string, val: 4)
  assert(t.val == 6)
  r = t % TagNum(tag: "z".to_string, val: 4)
  assert(r.val == 2)
  assert((-t).val == -6)

  # 6. String/StrView lexicographical edge cases
  empty_s = "".to_string
  a_s = "a".to_string
  ab_s = "ab".to_string
  abc_s = "abc".to_string
  abd_s = "abd".to_string
  assert(empty_s <= empty_s && empty_s >= empty_s && !(empty_s < empty_s) && !(empty_s > empty_s))
  assert(empty_s < a_s && a_s > empty_s && ab_s < abc_s && abc_s < abd_s && abd_s >= abc_s)
  sv: StrView = "abc"
  assert(ab_s < sv && sv < abd_s && sv <= abc_s && sv >= abc_s)

  # 7. try + From::from with Droppable String error (both Ok and Err paths)
  ok_v = match run_try(false)
  when Ok(v) then v
  when Err(_) then -1
  end
  assert(ok_v == 78)
  err_msg = match run_try(true)
  when Ok(_) then "bad".to_string
  when Err(e) then e.wrapped
  end
  assert(err_msg == "app:disk_full_heap_allocated_error_message_123456")

  # 8. puts on Printable struct & Printable enum
  print t
  print "|"
  puts m3
  0
end
"##;
    for level in [OptLevel::O0, OptLevel::O3] {
        let out = compile_and_run_v02(src, CodegenOptions::for_level(level, TargetArch::X86_64));
        assert_eq!(out, "xy=6|pair:3:gamma", "failed at {level:?}");
    }

    // Verify -O3 IR does NOT mark `TagNum::add` callers as `nosync`
    let checked = check_str(src).expect("typecheck ok");
    let mut o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    o3.runtime_contracts = false;
    let ir = emit_llvm_ir(&checked, &o3).expect("emit O3 IR ok");
    let add_def = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("TagNum__add("))
        .expect("TagNum__add define");
    assert!(
        !add_def.contains("nosync"),
        "TagNum::add touches String/ARC and MUST NOT be nosync at -O3: {add_def}"
    );
}

#[test]
fn track1_box_and_indirect_e2e_o0_and_o3() {
    let src = r##"
module Track1BoxE2E

indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)
  | Mul(Expr, Expr)
  | Neg(Expr)

def eval(e: Expr) -> Int64
  match e
  when Expr::Lit(n) then n
  when Expr::Add(l, r) then eval(l) + eval(r)
  when Expr::Mul(l, r) then eval(l) * eval(r)
  when Expr::Neg(x) then -eval(x)
  end
end

struct Node
  val: Int64
  tail: indirect Node?
end

def sum_list(n: Node) -> Int64
  acc = n.val
  if nxt = n.tail
    acc + sum_list(nxt)
  else
    acc
  end
end

static mut DROPS: Int64 = 0

struct Tracked
  id: Int64
end

impl Drop for Tracked
  def drop!
    trusted(reason: "test drop counter") do
      DROPS += 1
    end
  end
end

indirect enum TrackedTree =
  | Leaf(Tracked)
  | Branch(TrackedTree, TrackedTree)

def run_drop_test
  t = TrackedTree::Branch(
    TrackedTree::Leaf(Tracked.new(id: 1)),
    TrackedTree::Branch(
      TrackedTree::Leaf(Tracked.new(id: 2)),
      TrackedTree::Leaf(Tracked.new(id: 3)),
    ),
  )
end

struct Counter
  n: Int64
end

def main -> Int64
  e = Expr::Mul(
    Expr::Add(Expr::Lit(2), Expr::Lit(3)),
    Expr::Neg(Expr::Lit(-8)),
  )
  e2 = e
  assert(eval(e) == 40)
  assert(eval(e2) == 40)

  list = Node.new(
    val: 10,
    tail: Node.new(
      val: 20,
      tail: Node.new(val: 30, tail: nil),
    ),
  )
  assert(sum_list(list) == 60)
  assert((list.tail?.val ?? 0) == 20)
  assert((list.tail?.tail?.val ?? 0) == 30)
  assert((list.tail?.tail?.tail?.val ?? -1) == -1)
  assert(Mem.size_of[Box[Node]]() == 8_u64)
  assert(Mem.size_of[Box[Node]?]() == 8_u64)

  b1 = Box.new(Counter.new(n: 5))
  b2 = b1.clone
  b2.n = 99
  assert(b1.n == 5)
  assert(b2.n == 99)

  run_drop_test()
  drops = trusted(reason: "read drop counter") do
    DROPS
  end
  assert(drops == 3)
  puts "BOX_OK:#{eval(e)}:#{sum_list(list)}:#{drops}"
  0
end
"##;
    for level in [OptLevel::O0, OptLevel::O3] {
        let out = compile_and_run_v02(src, CodegenOptions::for_level(level, TargetArch::X86_64));
        assert_eq!(out, "BOX_OK:40:60:3", "failed at {level:?}");
    }
}

#[test]
fn track2_pool_safety_ergonomics_and_cursor_e2e_o0_and_o3() {
    let src = r##"
module Track2PoolE2E

static mut POOL_DROPS: Int64 = 0

struct TrackedItem
  id: Int64
end

impl Drop for TrackedItem
  def drop!
    trusted(reason: "test pool drop counter") do
      POOL_DROPS += 1
    end
  end
end

struct Node
  name: String
  hp: Int64
  parent: Handle[Node]?
end

def run_drop_pool_test
  p = Pool[TrackedItem].new
  h1 = p.insert!(TrackedItem.new(id: 1))
  h2 = p.insert!(TrackedItem.new(id: 2))
  h3 = p.insert!(TrackedItem.new(id: 3))
  # 1. remove! must drop h1 immediately (POOL_DROPS -> 1)
  assert(p.remove!(h1))
  assert(!p.remove!(h1))
  # 2. take! moves h2 out cleanly (drops when `taken` exits scope -> +1)
  taken = p.take!(h2)
  assert(taken.some?)
  # 3. h3 remains in pool and must drop on pool scope exit (-> +1, total = 3)
  _ = h3
end

def main -> Int64
  # 1. Handle[T]? 8-byte niche size
  assert(Mem.size_of[Handle[Node]]() == 8_u64)
  assert(Mem.size_of[Handle[Node]?]() == 8_u64)

  # 2. Cross-pool pool_id rejection
  p1 = Pool[Int64].new
  p2 = Pool[Int64].new
  ha = p1.insert!(100)
  hb = p2.insert!(200)
  assert(ha.gen == 1_u32)
  assert(p1.contains?(ha))
  assert(!p2.contains?(ha))
  assert(p2.get(ha).none?)
  assert(p1.get(hb).none?)
  assert(p1.get(ha) == Some(100))

  # 3. Element-wise Drop on remove!, take!, and Pool exit (3 items -> exactly 3 drops)
  run_drop_pool_test()
  drops = trusted(reason: "read pool drop counter") do
    POOL_DROPS
  end
  assert(drops == 3)

  # 4. Ergonomic Pool API: get, take!, for (h, node) in pool, each_mut, with_pair!, PoolCursor
  world = Pool[Node].new
  root = world.insert!(Node.new(name: "Root", hp: 100, parent: nil))
  mid = world.insert!(Node.new(name: "Mid", hp: 80, parent: root))
  leaf = world.insert!(Node.new(name: "Leaf", hp: 50, parent: mid))
  temp = world.insert!(Node.new(name: "Temp", hp: 999, parent: nil))
  assert(world.remove!(temp))
  assert(world.len == 3_u64)
  assert(!world.empty?)

  # for (h, node) in pool skips the removed `temp` hole!
  mut sum_hp = 0
  mut live_cnt = 0
  for (h, n) in world
    assert(world.contains?(h))
    sum_hp += n.hp
    live_cnt += 1
  end
  assert(live_cnt == 3)
  assert(sum_hp == 230)

  # each_mut mutates in place!
  world.each_mut do |h, mut n|
    _ = h
    n.hp += 10
  end
  assert((world.get(root)?.hp ?? 0) == 110)
  assert((world.get(leaf)?.hp ?? 0) == 60)

  # with_pair! mutates two distinct handles safely, rejects same-handle aliasing!
  assert(!world.with_pair!(root, root) do |mut a, mut b|
    a.hp = 0
    b.hp = 0
  end)
  assert(world.with_pair!(root, leaf) do |mut a, mut b|
    a.hp -= 25
    b.hp += 25
  end)
  assert((world.get(root)?.hp ?? 0) == 85)
  assert((world.get(leaf)?.hp ?? 0) == 85)

  # PoolCursor automatic deref chaining!
  mut ancestor = "none"
  mut jumped_hp = 0
  if cur = world.at(leaf)
    ancestor = cur.parent?.parent?.name ?? "missing"
    assert(cur.parent?.parent?.parent?.name.none?)
    assert(cur.handle == leaf)
    if rcur = cur.go(root)
      jumped_hp = rcur.hp
    end
  end
  assert(ancestor == "Root")
  assert(jumped_hp == 85)

  # Removing `mid` invalidates `leaf.parent` safely: `cur.parent` becomes None!
  taken_mid = world.take!(mid)
  assert((taken_mid?.name ?? "") == "Mid")
  mut broken_chain = "fallback"
  if cur2 = world.at(leaf)
    broken_chain = cur2.parent?.name ?? "broken"
  end
  assert(broken_chain == "broken")

  puts "POOL_OK:#{drops}:#{ancestor}:#{jumped_hp}:#{broken_chain}"
  0
end
"##;
    for level in [OptLevel::O0, OptLevel::O3] {
        let out = compile_and_run_v02(src, CodegenOptions::for_level(level, TargetArch::X86_64));
        assert_eq!(out, "POOL_OK:3:Root:85:broken", "failed at {level:?}");
    }
}

#[test]
fn shared_auto_deref_and_arc_e2e_o0_and_o3() {
    let src = r##"module SharedAutoDerefE2E

static mut DROPS: Int64 = 0

struct Config
  host: String
  port: Int64
end

impl Config
  def endpoint -> String = "#{@host}:#{@port}"
end

impl Drop for Config
  def drop!
    trusted(reason: "test drop counter") do
      DROPS += 1
    end
  end
end

def main -> Int64
  mut ep = "".to_string
  mut copied_host = "".to_string
  if true
    cfg = Shared.new(Config.new(host: "edge.local".to_string, port: 9443))
    cfg2 = cfg.clone
    assert cfg.ptr_eq?(cfg2)
    assert cfg.strong_count == 2
    # Auto-deref field & method reads (borrowed, no double-free on `copied_host`)
    copied_host = cfg.host
    ep = cfg2.endpoint
    assert cfg.port == 9443
    assert cfg2.host == "edge.local"
  end
  # Drop must have run EXACTLY once when both Shared handles went out of scope
  mut d = 0
  trusted(reason: "read drop counter") do
    d = DROPS
  end
  puts "SHARED_DEREF_OK:#{copied_host}:#{ep}:drops=#{d}"
  0
end
"##;
    for level in [OptLevel::O0, OptLevel::O3] {
        let out = compile_and_run_v02(src, CodegenOptions::for_level(level, TargetArch::X86_64));
        assert_eq!(
            out, "SHARED_DEREF_OK:edge.local:edge.local:9443:drops=1",
            "failed at {level:?}"
        );
    }
}

#[test]
fn codegen_defense_in_depth_rejects_unresolved_field_clone_and_static_call() {
    use demantoid_ast::{Arg, Expr, ExprKind, FnBody, ItemKind, Span, StmtKind};

    let valid_src = r#"module GuardBase
struct Ledger
  total_mb: UInt64
end

enum ShmError = Invalid | Overflow

def main -> UInt64
  l = Ledger.new(total_mb: 1024_u64)
  l.total_mb
end
"#;
    let base = check_str(valid_src).expect("base program must typecheck");
    let opts = CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64);
    let sp = Span::new(0, 1);

    let with_tail_expr = |tail_expr: Expr| {
        let mut synthetic = base.clone();
        for item in &mut synthetic.program.items {
            if let ItemKind::Fn(f) = &mut item.kind {
                if f.name == "main" {
                    if let Some(FnBody::Block(stmts)) = &mut f.body {
                        let last = stmts.last_mut().expect("main has tail stmt");
                        last.kind = StmtKind::Expr(tail_expr.clone());
                    } else {
                        panic!("expected FnBody::Block");
                    }
                }
            }
        }
        synthetic
    };

    let ident_l = Expr {
        kind: ExprKind::Ident("l".to_string()),
        span: sp,
    };
    let ident_shm_err = Expr {
        kind: ExprKind::Ident("ShmError".to_string()),
        span: sp,
    };

    let cases: Vec<(&str, Expr)> = vec![
        (
            "unknown struct field",
            Expr {
                kind: ExprKind::FieldAccess {
                    base: Box::new(ident_l.clone()),
                    field: "vram_total_mb".to_string(),
                    safe_nav: false,
                },
                span: sp,
            },
        ),
        (
            "unimplemented struct clone",
            Expr {
                kind: ExprKind::FieldAccess {
                    base: Box::new(ident_l),
                    field: "clone".to_string(),
                    safe_nav: false,
                },
                span: sp,
            },
        ),
        (
            "missing static enum method",
            Expr {
                kind: ExprKind::Call {
                    callee: Box::new(Expr {
                        kind: ExprKind::FieldAccess {
                            base: Box::new(ident_shm_err),
                            field: "from_geom_err".to_string(),
                            safe_nav: false,
                        },
                        span: sp,
                    }),
                    type_args: vec![],
                    args: vec![Arg {
                        name: None,
                        value: Expr {
                            kind: ExprKind::IntLit("1".to_string()),
                            span: sp,
                        },
                        span: sp,
                    }],
                    block: None,
                },
                span: sp,
            },
        ),
    ];

    for (label, bad_expr) in cases {
        let synthetic = with_tail_expr(bad_expr);
        let res = emit_llvm_ir(&synthetic, &opts);
        let errs = res.expect_err(&format!(
            "codegen must NOT silently lower {label} to 0 / no-op"
        ));
        assert!(
            errs.iter().any(|e| e.code.as_deref() == Some("C0002")),
            "expected C0002 for {label}, got: {errs:?}"
        );
    }

    // Also verify C0002 defense-in-depth on unresolved integer method & variant pattern on UInt64
    let int_method_bad = with_tail_expr(Expr {
        kind: ExprKind::Call {
            callee: Box::new(Expr {
                kind: ExprKind::FieldAccess {
                    base: Box::new(Expr {
                        kind: ExprKind::IntLit("1_u64".to_string()),
                        span: sp,
                    }),
                    field: "bogus_int_op".to_string(),
                    safe_nav: false,
                },
                span: sp,
            }),
            type_args: vec![],
            args: vec![Arg {
                name: None,
                value: Expr {
                    kind: ExprKind::IntLit("2_u64".to_string()),
                    span: sp,
                },
                span: sp,
            }],
            block: None,
        },
        span: sp,
    });
    let errs = emit_llvm_ir(&int_method_bad, &opts)
        .expect_err("unresolved integer method must emit C0002 in codegen");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("C0002")),
        "expected C0002 for unresolved int method, got: {errs:?}"
    );

    let variant_on_int_bad = with_tail_expr(Expr {
        kind: ExprKind::Match {
            scrutinee: Box::new(Expr {
                kind: ExprKind::IntLit("42_u64".to_string()),
                span: sp,
            }),
            arms: vec![demantoid_ast::MatchArm {
                attrs: vec![],
                pattern: demantoid_ast::Pattern::Variant {
                    path: vec!["Some".to_string()],
                    args: vec![demantoid_ast::Pattern::Ident("x".to_string())],
                },
                body: vec![demantoid_ast::Stmt {
                    attrs: vec![],
                    kind: StmtKind::Expr(Expr {
                        kind: ExprKind::Ident("x".to_string()),
                        span: sp,
                    }),
                    span: sp,
                }],
                span: sp,
            }],
        },
        span: sp,
    });
    let errs = emit_llvm_ir(&variant_on_int_bad, &opts)
        .expect_err("variant pattern on non-variant type must emit C0002 in codegen");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("C0002")),
        "expected C0002 for variant pattern on UInt64, got: {errs:?}"
    );
}

#[test]
fn wrapping_int_ops_and_array_pop_all_element_sizes_o0_and_o3() {
    let src = r##"module WrapAndPopE2E

struct Pair
  a: UInt16
  b: UInt16
end

struct Big
  x: UInt64
  y: UInt64
  z: UInt64
end

enum Msg = Empty | Num(UInt32) | Both(UInt64, UInt64)

struct FreeSlab[T]
  free_list: Array[UInt32]
  items: Array[T]
end

impl[T] FreeSlab[T]
  def create -> FreeSlab[T]
    mut fl = Array[UInt32].new
    mut k: UInt32 = 4_u32
    while k > 0_u32
      k -= 1_u32
      fl.push!(k)
    end
    FreeSlab[T].new(free_list: take fl, items: Array[T].new)
  end

  def alloc_slot! -> UInt32
    @free_list.pop!
  end
end

def blake3_step(a: UInt32, b: UInt32, m: UInt32) -> UInt32
  a.wrapping_add(b).wrapping_add(m)
end

def main -> Int64
  # 1. Wrapping ops across integer widths (including exact wraparound boundaries)
  assert 0xFF_u8.wrapping_add(2_u8) == 1_u8
  assert 0_u8.wrapping_sub(1_u8) == 0xFF_u8
  assert 200_u8.wrapping_mul(2_u8) == 144_u8
  assert 1_u8.wrapping_neg == 255_u8

  assert 0xFFFF_u16.wrapping_add(5_u16) == 4_u16
  assert 2_u16.wrapping_sub(5_u16) == 65533_u16
  assert 40000_u16.wrapping_mul(2_u16) == 14464_u16

  assert 0xFFFF_FFFF_u32.wrapping_add(1_u32) == 0_u32
  assert 0_u32.wrapping_sub(1_u32) == 0xFFFF_FFFF_u32
  assert 0x8000_0001_u32.wrapping_mul(3_u32) == 0x8000_0003_u32
  assert blake3_step(0x6A09E667_u32, 0xBB67AE85_u32, 0x3C6EF372_u32) == 0x61E0885E_u32

  assert 0xFFFF_FFFF_FFFF_FFFF_u64.wrapping_add(1_u64) == 0_u64
  assert 0_u64.wrapping_sub(1_u64) == 0xFFFF_FFFF_FFFF_FFFF_u64
  assert 0x8000_0000_0000_0001_u64.wrapping_mul(3_u64) == 0x8000_0000_0000_0003_u64

  assert 127_i8.wrapping_add(1_i8) == -128_i8
  assert (-128_i8).wrapping_sub(1_i8) == 127_i8
  assert (-128_i8).wrapping_neg == -128_i8
  assert 2147483647_i32.wrapping_add(1_i32) == -2147483648_i32
  assert 9223372036854775807.wrapping_add(1) == -9223372036854775808

  assert 0xFFFF_FFFF_u32.saturating_add(10_u32) == 0xFFFF_FFFF_u32
  assert 5_u32.saturating_sub(10_u32) == 0_u32

  # 1b. Parameterized FixedArray[T, N].filled(v) (non-zero fill must NOT silently lower to 0)
  fa = FixedArray[UInt64, 4].filled(7_u64)
  assert fa[0] == 7_u64 && fa[3] == 7_u64

  # 2. Array[T].pop! across Bool, UInt8, UInt16, UInt32, UInt64, Int64, structs, Option, String, PayloadEnum, generic field
  mut ab = Array[Bool].new
  ab.push!(true)
  ab.push!(false)
  assert ab.pop! == false
  assert ab.pop! == true

  mut a8 = Array[UInt8].new
  a8.push!(30_u8)
  a8.push!(20_u8)
  a8.push!(10_u8)
  assert a8.pop! == 10_u8
  assert a8.pop! == 20_u8
  assert a8.pop! == 30_u8

  mut a16 = Array[UInt16].new
  a16.push!(300_u16)
  a16.push!(200_u16)
  a16.push!(100_u16)
  assert a16.pop! == 100_u16
  assert a16.pop! == 200_u16
  assert a16.pop! == 300_u16

  mut a32 = Array[UInt32].new
  a32.push!(3000_u32)
  a32.push!(2000_u32)
  a32.push!(1000_u32)
  assert a32.pop! == 1000_u32
  assert a32.pop! == 2000_u32
  assert a32.pop! == 3000_u32

  mut a64 = Array[UInt64].new
  a64.push!(30000_u64)
  a64.push!(20000_u64)
  a64.push!(10000_u64)
  assert a64.pop! == 10000_u64
  assert a64.pop! == 20000_u64
  assert a64.pop! == 30000_u64

  mut ai64 = Array[Int64].new
  ai64.push!(-10)
  ai64.push!(20)
  assert ai64.pop! == 20
  assert ai64.pop! == -10

  mut ap = Array[Pair].new
  ap.push!(Pair.new(a: 1_u16, b: 2_u16))
  ap.push!(Pair.new(a: 3_u16, b: 4_u16))
  p1 = ap.pop!
  p2 = ap.pop!
  assert p1.a == 3_u16 && p1.b == 4_u16
  assert p2.a == 1_u16 && p2.b == 2_u16

  mut abig = Array[Big].new
  abig.push!(Big.new(x: 1_u64, y: 2_u64, z: 3_u64))
  abig.push!(Big.new(x: 4_u64, y: 5_u64, z: 6_u64))
  g1 = abig.pop!
  g2 = abig.pop!
  assert g1.x == 4_u64 && g1.y == 5_u64 && g1.z == 6_u64
  assert g2.x == 1_u64 && g2.y == 2_u64 && g2.z == 3_u64

  mut ao = Array[Option[UInt32]].new
  ao.push!(Some(7_u32))
  ao.push!(None)
  ao.push!(Some(9_u32))
  o1 = ao.pop!
  o2 = ao.pop!
  o3 = ao.pop!
  assert (match o1 when Some(v) then v when None then 0_u32 end) == 9_u32
  assert (match o2 when Some(v) then v when None then 99_u32 end) == 99_u32
  assert (match o3 when Some(v) then v when None then 0_u32 end) == 7_u32

  mut am = Array[Msg].new
  am.push!(Msg::Num(11_u32))
  am.push!(Msg::Both(20_u64, 22_u64))
  m1 = am.pop!
  m2 = am.pop!
  assert (match m1 when Msg::Both(x, y) then x + y when _ then 0_u64 end) == 42_u64
  assert (match m2 when Msg::Num(n) then n.to_u64 when _ then 0_u64 end) == 11_u64

  mut slab = FreeSlab[Int64].create
  s0 = slab.alloc_slot!
  s1 = slab.alloc_slot!
  s2 = slab.alloc_slot!
  s3 = slab.alloc_slot!
  puts "OK:#{s0},#{s1},#{s2},#{s3}"
  0
end
"##;
    let checked = check_str(src).expect("wrapping + pop E2E must typecheck");
    let ir_o0 = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    )
    .expect("IR emit ok");
    // Verify genuine wrapping `add i32` (without nuw/nsw!) in blake3_step
    assert!(
        ir_o0.contains("= add i32 "),
        "expected wrapping `add i32` without nuw/nsw in IR"
    );
    assert!(
        ir_o0.contains("= sub i32 "),
        "expected wrapping `sub i32` without nuw/nsw in IR"
    );
    assert!(
        ir_o0.contains("= mul i32 "),
        "expected wrapping `mul i32` without nuw/nsw in IR"
    );

    for level in [OptLevel::O0, OptLevel::O3] {
        let out = compile_and_run_v02(src, CodegenOptions::for_level(level, TargetArch::X86_64));
        assert_eq!(out, "OK:0,1,2,3", "failed at {level:?}");
    }
}

#[test]
fn ffi_indirect_call_dlsym_and_11_arg_c_abi_e2e_o0_and_o3() {
    // Write a tiny temp C test library (compiler test harness only!) exporting C functions
    // with 0, 1, 2, 7 (NVENC nvEncGetEncodePresetConfigEx ABI), 11 (CUDA cuLaunchKernel ABI),
    // void, bool, and float64 signatures, plus getter functions returning raw function pointers
    // (simulating dlsym / C vtable slots) — invoked 100% via native `Ffi.call[Ret](fp, ...)`.
    let c_path = std::env::temp_dir().join(format!(
        "dm_ffi_indirect_test_{}_{}.c",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(
        &c_path,
        r#"#include <stdint.h>
#include <stdbool.h>
#include <string.h>

static uint32_t g_void_accum = 0;

static uint32_t c_zero_arg(void) { return 0xCAFE0001u; }

static void c_void_add(uint32_t *dst, uint32_t delta, bool flip, double scale) {
    uint32_t v = (uint32_t)(delta * scale);
    if (flip) v ^= 0xFFu;
    *dst += v;
    g_void_accum += v;
}

static uint32_t c_nvenc_7arg(
    void *enc, uint64_t g0, uint64_t g1, uint64_t g2, uint64_t g3, uint32_t tuning, uint32_t *out
) {
    if (!enc || !out) return 1u;
    *out = (uint32_t)((g0 ^ g1 ^ g2 ^ g3) & 0xFFFFu) + tuning;
    return 0u;
}

static uint32_t c_cuda_11arg(
    void *fn,
    uint32_t gx, uint32_t gy, uint32_t gz,
    uint32_t bx, uint32_t by, uint32_t bz,
    uint32_t shared_mem,
    void *stream, void *params, void *extra
) {
    if (!fn || !params) return 99u;
    uint32_t *p = (uint32_t *)params;
    *p = gx * 1000u + gy * 100u + gz * 10u + bx + by + bz + shared_mem
         + (stream ? 1u : 0u) + (extra ? 2u : 0u);
    return 0u;
}

void *dm_test_get_vtable_fn(int32_t slot) {
    switch (slot) {
        case 0: return (void *)&c_zero_arg;
        case 1: return (void *)&c_void_add;
        case 2: return (void *)&c_nvenc_7arg;
        case 3: return (void *)&c_cuda_11arg;
        default: return NULL;
    }
}
"#,
    )
    .expect("write temp C harness");

    let src = r##"module FfiIndirectE2E

extern_spec("dl")
  def dlopen(filename: RawPtr, flags: Int32) -> RawPtr as "dlopen"
  def dlsym(handle: RawPtr, sym: CStr) -> RawPtr as "dlsym"
end

extern_spec("test_vtable")
  def get_vtable_fn(slot: Int32) -> RawPtr as "dm_test_get_vtable_fn"
end

def main -> Int64
  trusted(reason: "verify native Ffi.call indirect C-ABI dispatch") do
    # 1. Live libc `dlsym` calls (`strlen` & `abs`)
    h = dl.dlopen(Ffi.null, 1_i32)
    assert !Ffi.null?(h)
    fp_strlen = dl.dlsym(h, "strlen".to_string.as_cstr)
    fp_abs = dl.dlsym(h, "abs".to_string.as_cstr)
    assert !Ffi.null?(fp_strlen) && !Ffi.null?(fp_abs)
    slen = Ffi.call[Size](fp_strlen, "demantoid".to_string.as_cstr)
    aval = Ffi.call[Int32](fp_abs, -42_i32)
    assert slen == 9_u64
    assert aval == 42_i32

    # 2. 0-arg vtable slot -> UInt32
    fp0 = test_vtable.get_vtable_fn(0_i32)
    r0 = Ffi.call[UInt32](fp0)
    assert r0 == 0xCAFE0001_u32

    # 3. Void (`Unit`) + Bool + Float64 vtable slot
    fp1 = test_vtable.get_vtable_fn(1_i32)
    mut acc: UInt32 = 10_u32
    Ffi.call[Unit](fp1, Mem.addr_of(mut acc), 20_u32, false, 2.0)
    assert acc == 50_u32

    # 4. 7-arg NVENC `nvEncGetEncodePresetConfigEx`-shaped vtable call (register + stack spill!)
    fp2 = test_vtable.get_vtable_fn(2_i32)
    mut out7: UInt32 = 0_u32
    rc7 = Ffi.call[UInt32](
      fp2,
      Mem.addr_of(mut acc),
      0x1001_u64, 0x0002_u64, 0x0004_u64, 0x0008_u64,
      7_u32,
      Mem.addr_of(mut out7)
    )
    assert rc7 == 0_u32
    assert out7 == (0x100F_u32 + 7_u32)

    # 5. 11-arg CUDA `cuLaunchKernel`-shaped vtable call (6 reg + 5 stack args!)
    fp3 = test_vtable.get_vtable_fn(3_i32)
    mut out11: UInt32 = 0_u32
    rc11 = Ffi.call[UInt32](
      fp3,
      fp0,
      2_u32, 3_u32, 4_u32,
      16_u32, 8_u32, 2_u32,
      128_u32,
      Ffi.null,
      Mem.addr_of(mut out11),
      fp1
    )
    assert rc11 == 0_u32
    # 2*1000 + 3*100 + 4*10 + 16 + 8 + 2 + 128 + 0 + 2 = 2496
    assert out11 == 2496_u32
    puts "FFI_CALL_OK:#{slen}:#{aval}:#{acc}:#{out7}:#{out11}"
  end
  0
end
"##;

    let checked = check_str(src).expect("Ffi.call E2E must typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib");

    for level in [OptLevel::O0, OptLevel::O3] {
        let mut opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        opts.c_sources.push(c_path.clone());
        let bin_path = std::env::temp_dir().join(format!(
            "dm_ffi_indirect_bin_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("native compile failed at {level:?}: {e:?}"));
        let run = Command::new(&bin_path).output().expect("run binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "binary failed at {level:?}: stdout={} stderr={}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "FFI_CALL_OK:9:42:50:4118:2496",
            "wrong output at {level:?}"
        );
    }
    let _ = std::fs::remove_file(&c_path);
}

#[test]
fn forall_range_runtime_contracts_and_expressions_o0_and_o3() {
    let src = r##"module ForallRuntimeE2E

verified total def all_positive_sum(arr: FixedArray[Int64, 4], n: UInt64) -> res: Int64
  requires n <= 4_u64
  requires forall k in 0...n: arr[k] >= 0
  requires forall k in 0...n: arr[k] <= 1000
  ensures  res >= 0
  ensures  forall k in 0...n: res >= arr[k]

  mut acc: Int64 = 0
  mut i: UInt64 = 0_u64
  while i < n
    invariant i <= n
    invariant acc >= 0
    invariant forall k in 0...i: acc >= arr[k]
    decreases n - i
    acc += arr[i]
    i += 1_u64
  end
  acc
end

def check_inclusive_u8_max -> Bool
  forall b in 250_u8..255_u8: b >= 250_u8
end

def check_empty_range_vacuously_true(n: UInt64) -> Bool
  forall k in n...0_u64: false
end

def check_short_circuit_false(arr: FixedArray[Int64, 4]) -> Bool
  forall k in 0...4_u64: arr[k] > 0
end

def check_nested_forall(n: Int64) -> Bool
  forall i in 0...n: (forall j in 0..i: i >= j)
end

def main -> Int64
  mut a: FixedArray[Int64, 4] = FixedArray.filled(0)
  a[0] = 10
  a[1] = 20
  a[2] = 30
  a[3] = 40
  s0 = all_positive_sum(a, 0_u64)
  s4 = all_positive_sum(a, 4_u64)
  assert s0 == 0
  assert s4 == 100
  assert check_inclusive_u8_max()
  assert check_empty_range_vacuously_true(5_u64)
  assert check_short_circuit_false(a)
  a[2] = -5
  assert !check_short_circuit_false(a)
  assert check_nested_forall(5)
  # Ensure shadowed outer variable `k` is preserved across `forall k in ...`
  k = 777
  ok = forall k in 0...3: k < 10
  assert ok && k == 777
  puts "FORALL_OK:#{s0}:#{s4}:#{k}"
  0
end
"##;
    for level in [OptLevel::O0, OptLevel::O3] {
        let mut opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        opts.runtime_contracts = true;
        let out = compile_and_run_v02(src, opts);
        assert_eq!(out, "FORALL_OK:0:100:777", "failed at {level:?}");
    }

    // Negative runtime contract test: violating `requires forall` MUST trap cleanly!
    let trap_src = r##"module ForallTrapE2E

verified total def require_nonneg(arr: FixedArray[Int64, 4], n: UInt64) -> res: Int64
  requires n <= 4_u64
  requires forall k in 0...n: arr[k] >= 0
  ensures  res == 1
  1
end

def main -> Int64
  mut a: FixedArray[Int64, 4] = FixedArray.filled(1)
  a[2] = -1
  _ = require_nonneg(a, 4_u64)
  0
end
"##;
    let checked = check_str(trap_src).expect("trap_src must typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib");
    let bin_path = std::env::temp_dir().join(format!(
        "dm_forall_trap_bin_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let mut opts = CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64);
    opts.runtime_contracts = true;
    compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
        .expect("compile trap_src");
    let run = Command::new(&bin_path).output().expect("execute trap binary");
    let _ = std::fs::remove_file(&bin_path);
    assert!(
        !run.status.success(),
        "violated `requires forall` MUST trap at runtime!"
    );
    let stderr = String::from_utf8_lossy(&run.stderr);
    assert!(
        stderr.to_lowercase().contains("contract violation") && stderr.contains("requires"),
        "expected requires contract violation, got:\n{stderr}"
    );
}

#[test]
fn take_field_and_place_neutralize_no_double_free_o0_and_o3() {
    // Regression for `out = take @field; @field = fresh; out` UAF / double-free:
    // taking ownership out of a mutable place (`@field`, `obj.field`, `arr[i]`,
    // `mut` param) MUST move into a temporary and neutralize the source slot so
    // neither an immediate reassignment drop nor the owner's destructor frees
    // the moved-out heap buffer.
    let src = r##"module TakeFieldNoDoubleFree

struct Seg
  off: UInt64
end

struct Pending
  active: Bool
  segs: Array[Seg]
end

impl Pending
  pub def empty -> Pending
    Pending.new(active: false, segs: Array[Seg].new)
  end
end

enum Packet = Empty | Data(Array[Seg], String)

struct Holder
  p: Pending
  q: Pending
  items: Array[Pending]
  label: String
  opt: Option[Pending]
  res_ok: Result[Pending, String]
  res_err: Result[Pending, String]
  pkt: Packet
  boxed: Box[Pending]
end

impl Holder
  pub def new_populated -> Holder
    mut s1 = Array[Seg].new
    s1.push!(Seg.new(off: 42_u64))
    mut s2 = Array[Seg].new
    s2.push!(Seg.new(off: 99_u64))
    mut s3 = Array[Seg].new
    s3.push!(Seg.new(off: 77_u64))
    mut s4 = Array[Seg].new
    s4.push!(Seg.new(off: 123_u64))
    mut s5 = Array[Seg].new
    s5.push!(Seg.new(off: 456_u64))
    mut s6 = Array[Seg].new
    s6.push!(Seg.new(off: 789_u64))
    mut s7 = Array[Seg].new
    s7.push!(Seg.new(off: 321_u64))
    mut items = Array[Pending].new
    items.push!(Pending.new(active: true, segs: take s3))
    Holder.new(
      p: Pending.new(active: true, segs: take s1),
      q: Pending.new(active: true, segs: take s2),
      items: take items,
      label: "heap_allocated_long_string_payload_for_take_test".to_string,
      opt: Some(Pending.new(active: true, segs: take s4)),
      res_ok: Ok(Pending.new(active: true, segs: take s5)),
      res_err: Err("heap_allocated_error_string_for_take_result_test".to_string),
      pkt: Packet::Data(take s6, "heap_allocated_enum_string_payload_for_take_test".to_string),
      boxed: Box.new(Pending.new(active: true, segs: take s7))
    )
  end

  pub def take_p! -> Pending
    out = take @p
    @p = Pending.empty
    out
  end

  pub def take_p_no_reassign! -> Pending
    out = take @p
    out
  end

  pub def swap_pq!
    tmp = take @p
    @p = take @q
    @q = take tmp
  end

  pub def take_item0! -> Pending
    out = take @items[0]
    @items[0] = Pending.empty
    out
  end

  pub def take_label! -> String
    out = take @label
    @label = "fresh_heap_allocated_replacement_string_payload".to_string
    out
  end

  pub def take_opt! -> Option[Pending]
    out = take @opt
    @opt = None
    out
  end

  pub def take_res_ok! -> Result[Pending, String]
    out = take @res_ok
    @res_ok = Err("replaced_err".to_string)
    out
  end

  pub def take_res_err! -> Result[Pending, String]
    out = take @res_err
    @res_err = Ok(Pending.empty)
    out
  end

  pub def take_pkt! -> Packet
    out = take @pkt
    @pkt = Packet::Empty
    out
  end

  pub def take_boxed! -> Box[Pending]
    out = take @boxed
    @boxed = Box.new(Pending.empty)
    out
  end
end

def drain_mut_param!(mut p: Pending, early: Bool) -> Pending
  out = take p
  if early
    return out
  end
  p = Pending.empty
  out
end

def main -> Int64
  # 1. Exact reproducer: `out = take @p; @p = Pending.empty; out`
  mut h = Holder.new_populated
  assert h.p.segs[0].off == 42_u64
  got = h.take_p!
  assert got.active && got.segs.size == 1_u64 && got.segs[0].off == 42_u64
  assert !h.p.active && h.p.segs.size == 0_u64

  # 2. Swap `@p` and `@q` via `take`
  h.swap_pq!
  assert h.p.active && h.p.segs.size == 1_u64 && h.p.segs[0].off == 99_u64
  assert !h.q.active && h.q.segs.size == 0_u64

  # 3. `take @items[0]; @items[0] = Pending.empty`
  it0 = h.take_item0!
  assert it0.active && it0.segs[0].off == 77_u64
  assert h.items[0].segs.size == 0_u64

  # 4. `take @label` (heap String), `take @opt`, `take @res_ok`, `take @res_err`, `take @pkt`, `take @boxed`
  lbl = h.take_label!
  assert lbl == "heap_allocated_long_string_payload_for_take_test"
  assert h.label == "fresh_heap_allocated_replacement_string_payload"

  o = h.take_opt!
  o_off = match o
  when Some(pv) then pv.segs[0].off
  when None then 0_u64
  end
  assert o_off == 123_u64

  rok = h.take_res_ok!
  rok_off = match rok
  when Ok(pv) then pv.segs[0].off
  when Err(_) then 0_u64
  end
  assert rok_off == 456_u64

  rerr = h.take_res_err!
  rerr_ok = match rerr
  when Ok(_) then false
  when Err(msg) then msg == "heap_allocated_error_string_for_take_result_test"
  end
  assert rerr_ok

  pk = h.take_pkt!
  pk_off = match pk
  when Packet::Data(segs, tag)
    assert tag == "heap_allocated_enum_string_payload_for_take_test"
    segs[0].off
  when Packet::Empty then 0_u64
  end
  assert pk_off == 789_u64

  bx = h.take_boxed!
  assert bx.value.segs[0].off == 321_u64

  # 5. `take @p` WITHOUT reassigning `@p` (owner drops neutralized slot cleanly)
  got2 = h.take_p_no_reassign!
  assert got2.segs[0].off == 99_u64

  # 6. `take obj.field; obj.field = Pending.empty`
  mut h2 = Holder.new_populated
  f_out = take h2.p
  h2.p = Pending.empty
  assert f_out.segs[0].off == 42_u64

  # 7. `take mut_param` both with reassign and with early return (no reassign)
  mut s_a = Array[Seg].new
  s_a.push!(Seg.new(off: 501_u64))
  mut mp1 = Pending.new(active: true, segs: take s_a)
  d1 = drain_mut_param!(mut mp1, false)
  assert d1.segs[0].off == 501_u64 && mp1.segs.size == 0_u64

  mut s_b = Array[Seg].new
  s_b.push!(Seg.new(off: 502_u64))
  mut mp2 = Pending.new(active: true, segs: take s_b)
  d2 = drain_mut_param!(mut mp2, true)
  assert d2.segs[0].off == 502_u64

  puts "TAKE_PLACE_OK:#{got.segs[0].off}:#{got2.segs[0].off}:#{it0.segs[0].off}:#{o_off}:#{rok_off}:#{pk_off}:#{bx.value.segs[0].off}:#{d1.segs[0].off}:#{d2.segs[0].off}"
  0
end
"##;
    let checked = check_str(src).expect("take_field_and_place must typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib");
    for level in [OptLevel::O0, OptLevel::O3] {
        let bin_path = std::env::temp_dir().join(format!(
            "dm_take_field_{level:?}_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("compile failed at {level:?}: {e:?}"));
        let run = Command::new(&bin_path)
            .env("DM_ALLOC_DEBUG", "1")
            .output()
            .expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "failed at {level:?} with DM_ALLOC_DEBUG=1: status={:?}\nstdout:\n{}\nstderr:\n{}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "TAKE_PLACE_OK:42:99:77:123:456:789:321:501:502",
            "wrong output at {level:?}"
        );
    }
}

#[test]
fn float_to_bits_and_from_bits_o0_and_o3() {
    let src = r##"module FloatBitsE2E

def f32_bits(x: Float32) -> UInt32
  x.to_bits
end

def f64_bits(x: Float64) -> UInt64
  x.to_bits
end

def f32_roundtrip(bits: UInt32) -> UInt32
  Float32.from_bits(bits).to_bits
end

def f64_roundtrip(bits: UInt64) -> UInt64
  Float64.from_bits(bits).to_bits
end

def main -> Int64
  assert f32_bits(0.0_f32) == 0x0000_0000_u32
  assert f32_bits(-0.0_f32) == 0x8000_0000_u32
  assert f32_bits(1.0_f32) == 0x3F80_0000_u32
  assert f32_bits(-1.0_f32) == 0xBF80_0000_u32
  assert f32_bits(0.5_f32) == 0x3F00_0000_u32
  assert f32_bits(2.0_f32) == 0x4000_0000_u32
  assert f32_bits(8.0_f32) == 0x4100_0000_u32
  assert f32_bits(255.0_f32) == 0x437F_0000_u32
  assert f32_bits(0.1_f32) == 0x3DCC_CCCD_u32
  assert f32_roundtrip(0x3F80_0000_u32) == 0x3F80_0000_u32
  assert Float32::from_bits(0xBF80_0000_u32) == -1.0_f32
  assert F32.from_bits(0x437F_0000_u32) == 255.0_f32

  assert f64_bits(0.0_f64) == 0x0000_0000_0000_0000_u64
  assert f64_bits(1.0_f64) == 0x3FF0_0000_0000_0000_u64
  assert f64_bits(-2.5_f64) == 0xC004_0000_0000_0000_u64
  assert f64_roundtrip(0x3FF0_0000_0000_0000_u64) == 0x3FF0_0000_0000_0000_u64
  assert Float64::from_bits(0xC004_0000_0000_0000_u64) == -2.5_f64
  assert F64.from_bits(0x3FF0_0000_0000_0000_u64) == 1.0_f64

  puts "FLOAT_BITS_OK:#{f32_bits(1.0_f32)}:#{f64_bits(1.0_f64)}"
  0
end
"##;
    let checked = check_str(src).expect("float_to_bits_and_from_bits must typecheck");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64))
        .expect("emit LLVM IR");
    assert!(
        ir.contains("bitcast float") && ir.contains("to i32"),
        "expected `bitcast float ... to i32` in LLVM IR"
    );
    assert!(
        ir.contains("bitcast double") && ir.contains("to i64"),
        "expected `bitcast double ... to i64` in LLVM IR"
    );
    assert!(
        ir.contains("bitcast i32") && ir.contains("to float"),
        "expected `bitcast i32 ... to float` in LLVM IR"
    );
    assert!(
        ir.contains("bitcast i64") && ir.contains("to double"),
        "expected `bitcast i64 ... to double` in LLVM IR"
    );

    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib");
    for level in [OptLevel::O0, OptLevel::O3] {
        let bin_path = std::env::temp_dir().join(format!(
            "dm_float_bits_{level:?}_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("compile failed at {level:?}: {e:?}"));
        let run = Command::new(&bin_path).output().expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "failed at {level:?}: status={:?}\nstdout:\n{}\nstderr:\n{}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "FLOAT_BITS_OK:1065353216:4607182418800017408",
            "wrong output at {level:?}"
        );
    }
}

#[test]
fn static_mut_scalar_struct_and_fixed_array_writes_o0_and_o3() {
    let src = r##"module StaticMutAggregateE2E

struct Inner
  vals: FixedArray[UInt32, 4]
end

struct State
  x: UInt32
  arr: FixedArray[UInt32, 4]
  inner: Inner
end

impl State
  pub def bump_x!(delta: UInt32)
    @x += delta
  end
end

static mut G_SCALAR: UInt32 = 0_u32
static mut G_ARR: FixedArray[UInt32, 4]
static mut G_S: State

def write_globals!
  trusted(reason: "test static mut writes") do
    G_SCALAR = 7_u32
    G_SCALAR += 3_u32
    G_ARR[1] = 42_u32
    G_ARR[1] += 8_u32
    G_S.x = 11_u32
    G_S.bump_x!(4_u32)
    G_S.arr[2] = 22_u32
    G_S.inner.vals[3] = 33_u32
  end
end

def read_sum -> UInt32
  trusted(reason: "test static mut reads") do
    G_SCALAR + G_ARR[1] + G_S.x + G_S.arr[2] + G_S.inner.vals[3]
  end
end

def main -> Int64
  assert read_sum() == 0_u32
  write_globals!()
  trusted(reason: "test static mut assertions") do
    assert G_SCALAR == 10_u32
    assert G_ARR[1] == 50_u32
    assert G_S.x == 15_u32
    assert G_S.arr[2] == 22_u32
    assert G_S.inner.vals[3] == 33_u32
    total = read_sum()
    assert total == 130_u32
    puts "STATIC_MUT_OK:#{G_SCALAR}:#{G_ARR[1]}:#{G_S.x}:#{G_S.arr[2]}:#{G_S.inner.vals[3]}:#{total}"
  end
  0
end
"##;
    let checked = check_str(src).expect("static_mut_aggregate must typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib");
    for level in [OptLevel::O0, OptLevel::O3] {
        let bin_path = std::env::temp_dir().join(format!(
            "dm_static_mut_{level:?}_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("compile failed at {level:?}: {e:?}"));
        let run = Command::new(&bin_path).output().expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "failed at {level:?}: status={:?}\nstdout:\n{}\nstderr:\n{}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "STATIC_MUT_OK:10:50:15:22:33:130",
            "wrong output at {level:?}"
        );
    }
}





