use super::*;
use std::process::Command;
use std::sync::atomic::Ordering;
use demantoid_typeck::check_str;

#[test]
fn opt_ir_emits_datalayout_intrinsics_purity_mvs_assume_tail_loop_md_and_dedup() {
    let dm_src = r#"
module OptIrAudit

struct Vec2
  x: Float64
  y: Float64
end

verified total def clamp_pos(x: Int64, hi: Int64) -> res: Int64
  requires x >= 0 && hi > 0
  ensures res >= 0 && res <= hi
  if x > hi
hi
  else
x
  end
end

def norm2_vec(v: Vec2) -> Float64
  v.x * v.x + v.y * v.y
end

def bump_both(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end

def make_vec(x: Float64, y: Float64) -> Vec2
  Vec2.new(x: x, y: y)
end

def fact_acc(n: Int64, acc: Int64) -> Int64
  if n <= 1
acc
  else
fact_acc(n - 1, n * acc)
  end
end

def hw_ops(x: UInt64, y: UInt32, f: Float64) -> Float64
  b = Bits.popcount(x) + Bits.clz(x) + Bits.ctz(x) + Bits.bswap64(x) + Bits.bswap32(y).to_u64
  m = Math.sqrt(f) + Math.abs(f) + Math.floor(f) + Math.ceil(f) + Math.round(f)
  if Math.nan?(f) || !Math.finite?(f) || (f != f)
0.0
  else
m + b.to_f64
  end
end

def sum_loops(arr: Array[Int64], n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
acc += i * 3
i += 1
  end
  n.times do |k|
acc += k
  end
  acc + arr.sum
end

def main -> Int64
  a = 1
  b = 2
  bump_both(mut a, mut b)
  v = make_vec(3.0, 4.0)
  _n2 = norm2_vec(v)
  _c = clamp_pos(5, 10)
  _f = fact_acc(5, 1)
  _h = hw_ops(255_u64, 16_u32, 9.0)
  arr = [1, 2, 3, 4]
  _s = sum_loops(arr, 10)
  puts "DUPLICATE_STR_LITERAL"
  puts "DUPLICATE_STR_LITERAL"
  0
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

    // 1. Target datalayout + attribute groups #0..#11
    assert!(ir.contains("target datalayout = \""));
    assert!(ir.contains("attributes #0 = { nounwind \"no-trapping-math\"=\"true\" }"));
    assert!(ir.contains("attributes #1 = { nounwind nofree nosync willreturn memory(none) }"));
    assert!(ir.contains("attributes #10 = { nounwind nofree }"));
    assert!(ir.contains("attributes #11 = { cold noreturn nounwind }"));
    // OOB/trapping array get must stay #10 (never willreturn), with captures(none)
    assert!(ir.contains("declare ptr @dm_array_get_ptr(ptr captures(none), i64) #10"));
    assert!(ir.contains("declare void @dm_rt_array_oob_abort(i64, i64) #11"));

    // 2. Internalization, fastcc, purity, willreturn, nofree, nosync, MVS pointer & range attributes
    assert!(ir.contains("define internal fastcc noundef ") && ir.contains("@dm_fn_clamp_pos("));
    assert!(ir.contains("memory(none)"));
    assert!(ir.contains("willreturn"));
    assert!(ir.contains("nofree"));
    assert!(ir.contains("nosync"));
    assert!(ir.contains(
        "define internal fastcc noundef double @dm_fn_norm2_vec(%struct.Vec2 %arg_v)"
    ));
    assert!(ir.contains("define internal fastcc void @dm_fn_bump_both(ptr noalias writable captures(none) noundef nonnull dereferenceable(8) align 8 %arg_a, ptr noalias writable captures(none) noundef nonnull dereferenceable(8) align 8 %arg_b)"));
    assert!(ir.contains(
        "define internal fastcc %struct.Vec2 @dm_fn_make_vec("
    ));
    // C main stays external
    assert!(ir.contains("define i32 @main(i32 %argc, ptr %argv) #0 {"));

    // 3. Hardware intrinsics & float `une`
    assert!(ir.contains("@llvm.ctpop.i64("));
    assert!(ir.contains("@llvm.ctlz.i64("));
    assert!(ir.contains("@llvm.cttz.i64("));
    assert!(ir.contains("@llvm.bswap.i64("));
    assert!(ir.contains("@llvm.bswap.i32("));
    assert!(ir.contains("@llvm.sqrt.f64("));
    assert!(ir.contains("@llvm.fabs.f64("));
    assert!(ir.contains("@llvm.floor.f64("));
    assert!(ir.contains("@llvm.ceil.f64("));
    assert!(ir.contains("@llvm.round.f64("));
    assert!(ir.contains("fcmp uno double"));
    assert!(ir.contains("fcmp une double"));
    assert!(stats.intrinsics_lowered >= 12);

    // 4. `llvm.assume` from formally verified requires
    assert!(ir.contains("call void @llvm.assume(i1 "));
    assert!(stats.assumes_emitted >= 1);

    // 5. Tail-call marking
    assert!(ir.contains("tail call fastcc i64 @dm_fn_fact_acc("));

    // 6. Loop vectorization metadata
    assert!(ir.contains("!llvm.loop !"));
    assert!(ir.contains("!\"llvm.loop.vectorize.enable\", i1 true"));
    assert!(stats.vector_loops_annotated >= 3);

    // 7. String literal deduplication
    assert_eq!(ir.matches("DUPLICATE_STR_LITERAL").count(), 1);

    // 8. Check -O3 contract & -Ofast fast flags, plus -Oz minsize optsize
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let ir_o3 = emit_llvm_ir(&checked, &opts_o3).expect("O3 ir ok");
    assert!(ir_o3.contains("fmul contract double"));
    assert!(ir_o3.contains("!\"llvm.loop.vectorize.enable\", i1 true"));
    assert!(!ir_o3.contains("llvm.loop.interleave.count"));

    let opts_ofast = CodegenOptions::for_level(OptLevel::Ofast, TargetArch::X86_64);
    let ir_ofast = emit_llvm_ir(&checked, &opts_ofast).expect("Ofast ir ok");
    assert!(ir_ofast.contains("fmul fast double"));

    let opts_oz = CodegenOptions::for_level(OptLevel::Oz, TargetArch::X86_64);
    let ir_oz = emit_llvm_ir(&checked, &opts_oz).expect("Oz ir ok");
    assert!(ir_oz.contains("attributes #0 = { nounwind minsize optsize"));
}

#[test]
fn opt_auto_parallel_reduction_i64_and_f64_executes_natively_at_o3() {
    let dm_src = r##"
module AutoParReductionDemo

def sum_squares(n: Int64, base: Int64) -> Int64
  acc = base
  i = 0
  while i < n
acc += i * i
i += 1
  end
  acc
end

def dot_f64(a: Array[Float64], b: Array[Float64], n: Int64) -> Float64
  acc = 0.0
  i = 0
  while i < n
term = a[i] * b[i]
acc += term
i += 1
  end
  acc
end

def main -> Int64
  # Below threshold (sequential fallback): sum_{i=0..9} i^2 = 285, + base 100 = 385
  s_small = sum_squares(10, 100)
  assert(s_small == 385)

  # Above threshold (parallel pthreads reduction): sum_{i=0..19999} i^2 = 19999*20000*39999 / 6
  n = 20000
  s_big = sum_squares(n, 7)
  expected_i64 = ((n - 1) * n * (2 * n - 1)) / 6 + 7
  assert(s_big == expected_i64)

  # Parallel Float64 dot product over captured Array[Float64] slices
  a = Array[Float64].with_capacity(n)
  b = Array[Float64].with_capacity(n)
  k = 0
  while k < n
a.push!(2.0)
b.push!(1.5)
k += 1
  end
  # Small dot (sequential): 10 * 3.0 = 30.0
  assert(dot_f64(a, b, 10) == 30.0)
  # Large dot (parallel): 20000 * 3.0 = 60000.0
  d_big = dot_f64(a, b, n)
  assert(d_big == 60000.0)

  puts "PAR_REDUCE_OK:#{s_big}"
  0
end
"##;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts.emit_opt_report = true;
    opts.parallel_threshold = 4096;

    let (raw_ir, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("O3 ir ok");
    assert!(raw_ir.contains("@dm_par_reduce_i64("), "missing i64 parallel reduce call");
    assert!(raw_ir.contains("@dm_par_reduce_f64("), "missing f64 parallel reduce call");
    assert!(raw_ir.contains("@dm_par_chunk_"), "missing outlined chunk fn");
    assert!(raw_ir.contains("@dm_combine_add_i64"), "missing i64 combiner");
    assert!(raw_ir.contains("@dm_combine_add_f64"), "missing f64 combiner");

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin_path = std::env::temp_dir().join(format!("dm_par_bin_{}_{}", std::process::id(), seq));
    let ll_path = std::env::temp_dir().join(format!("dm_par_opt_{}_{}.ll", std::process::id(), seq));
    let bc_path = std::env::temp_dir().join(format!("dm_par_opt_{}_{}.bc", std::process::id(), seq));

    let emit = EmitTargets {
        output_path: &bin_path,
        emit_llvm: Some(&ll_path),
        emit_llvm_unopt: None,
        emit_bc: Some(&bc_path),
        emit_asm: None,
    };
    let stats = compile_to_native_full(&checked, &opts, &rt_path, &emit)
        .expect("O3 full LTO parallel build should succeed");
    assert!(stats.parallel_loops_detected >= 2);
    assert!(stats.ir_lines_before > 0);
    assert!(stats.ir_lines_after > 0);
    assert!(ll_path.is_file());
    assert!(bc_path.is_file());
    let report = stats.format_report(&opts.to_opt_config());
    assert!(report.contains("Demantoid Optimization Report"));

    let run = Command::new(&bin_path).output().expect("execute parallel binary");
    let _ = std::fs::remove_file(&bin_path);
    let _ = std::fs::remove_file(&ll_path);
    let _ = std::fs::remove_file(&bc_path);
    assert!(
        run.status.success(),
        "parallel binary failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let expected_sum: i64 = (19999_i64 * 20000_i64 * 39999_i64) / 6 + 7;
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        format!("PAR_REDUCE_OK:{expected_sum}")
    );
}

#[test]
fn opt_array_direct_gep_short_circuit_and_nan_ne_run_natively() {
    let dm_src = r#"
module FastArrayAndFloatTest

def main -> Int64
  arr = [10, 20, 30, 40, 50]
  assert(arr.size == 5_u64)
  assert(!arr.empty?)
  assert(arr.sum == 150)

  doubled = arr.map { |x| x * 2 }
  assert(doubled.sum == 300)

  big = arr.select { |x| x > 25 }
  assert(big.size == 3_u64)
  assert(big.sum == 120)

  c = arr.count { |x| x >= 20 }
  assert(c == 4)

  # Short-circuiting any? / all?
  visits = 0
  has_20 = arr.any? do |x|
visits += 1
x == 20
  end
  assert(has_20)
  assert(visits == 2)

  visits2 = 0
  all_small = arr.all? do |x|
visits2 += 1
x < 25
  end
  assert(!all_small)
  assert(visits2 == 3)

  # IEEE 754 NaN != NaN must be true (fcmp une!)
  nan = 0.0 / 0.0
  assert(nan != nan)
  assert(nan.nan?)
  assert(!nan.finite?)

  puts "FAST_ARR_FLOAT_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "FAST_ARR_FLOAT_OK");
}

#[test]
fn phase0_recursive_raii_drop_glue_zero_double_free() {
    let dm_src = r##"
module Phase0RecursiveRaiiTest

struct OwnedHandle
  id: Int64
end

impl Drop for OwnedHandle
  def drop!
puts "drop:#{@id}"
  end
end

struct Wrapper
  handle: OwnedHandle
  name: String
end

def make_wrapper(id: Int64, label: StrView) -> Wrapper
  h = OwnedHandle.new(id: id)
  s = "#{label}_long_heap_allocated_string_payload_exceeding_sso_24b"
  Wrapper.new(handle: h, name: s)
end

def make_opt_some(id: Int64) -> Option[OwnedHandle]
  h = OwnedHandle.new(id: id)
  Some(h)
end

def make_res_ok(id: Int64) -> Result[OwnedHandle, Int64]
  h = OwnedHandle.new(id: id)
  Ok(h)
end

def make_res_err_handle(id: Int64) -> Result[Int64, OwnedHandle]
  h = OwnedHandle.new(id: id)
  Err(h)
end

def make_handle_array -> Array[OwnedHandle]
  arr = Array[OwnedHandle].new
  h1 = OwnedHandle.new(id: 30)
  arr.push!(h1)
  arr.push!(OwnedHandle.new(id: 31))
  arr.push!(OwnedHandle.new(id: 32))
  arr
end

def test_nested_struct
  w = make_wrapper(1, "nested")
  assert(w.handle.id == 1)
  assert(w.name.size > 24_u64)
  puts "before_wrapper_drop"
end

def test_option_drop_and_unwrap
  opt_some = make_opt_some(10)
  assert(opt_some.some?)

  opt_none: Option[OwnedHandle] = None
  assert(opt_none.none?)

  opt_unwrap = make_opt_some(11)
  unwrapped = opt_unwrap or return
  assert(unwrapped.id == 11)
  puts "before_option_drop"
end

def test_result_drop
  r_ok = make_res_ok(20)
  assert(r_ok.ok?)

  r_err_i: Result[OwnedHandle, Int64] = Err(404)
  assert(r_err_i.err?)

  r_err_h = make_res_err_handle(21)
  assert(r_err_h.err?)
  puts "before_result_drop"
end

def test_array_and_tuple_drop
  arr = make_handle_array()
  assert(arr.size == 3_u64)

  pair = (OwnedHandle.new(id: 40), OwnedHandle.new(id: 41))
  puts "before_array_tuple_drop"
end

extern_spec("libc")
  def c_strlen(s: CStr) -> Size as "strlen"
end

def test_str_as_cstr_temp_drop -> Size
  # Owned String > 23 bytes converted via `.to_string` must drop cleanly each iteration
  long = "  abcdefghijklmnopqrstuvwxyz0123456789  "
  sub = long.trim
  total = 0_u64
  i = 0
  while i < 3
    owned = sub.to_string
    total += trusted(reason: "owned is NUL-terminated for strlen") do
      libc.c_strlen(owned.as_cstr)
    end
    i += 1
  end
  total
end

def main -> Int64
  test_nested_struct()
  test_option_drop_and_unwrap()
  test_result_drop()
  test_array_and_tuple_drop()
  assert(test_str_as_cstr_temp_drop() == 108_u64)
  puts "RECURSIVE_RAII_OK"
  0
end
"##;
    // Verify IR contains recursive drop glue and owned String drop
    let checked = check_str(dm_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(ir.contains("opt_drop_some"), "missing Option recursive drop glue");
    assert!(ir.contains("res_drop_ok"), "missing Result recursive drop glue");
    assert!(ir.contains("arr_drop_b"), "missing Array element recursive drop loop");
    assert!(
        ir.contains("@dm_string_as_cstr") && ir.contains("@dm_rt_string_drop"),
        "missing String.as_cstr and drop"
    );

    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            "before_wrapper_drop",
            "drop:1",
            "before_option_drop",
            "drop:11",
            "drop:10",
            "before_result_drop",
            "drop:21",
            "drop:20",
            "before_array_tuple_drop",
            "drop:41",
            "drop:40",
            "drop:30",
            "drop:31",
            "drop:32",
            "RECURSIVE_RAII_OK",
        ]
    );
}

#[test]
fn phase0_builtins_and_dm_rt_extern_spec_abi() {
    let dm_src = r##"
module Phase0BuiltinsAndDmRt

extern_spec("dm_rt")
  def os_cwd(mut out: String) as "dm_os_cwd"
  def os_pid -> Int64 as "dm_os_pid"
  def fs_read_dir(mut out: Array[String], path: StrView) -> Int32 as "dm_fs_read_dir"
  def fs_open(path: StrView, flags: Int32, mode: Int32) -> Int32 as "dm_fs_open"
  def fs_close(fd: Int32) -> Int32 as "dm_fs_close"
  def proc_wait(pid: Int64, nonblock: Int32, mut code: Int32) -> Int32 as "dm_proc_wait"
  def rt_sleep_ns(ns: Int64) as "dm_rt_sleep_ns"
end

struct File
  fd: Int32
end

impl File
  trusted(reason: "test dm_rt fs_open")
  def open_readonly(path: StrView) -> File
    fd = dm_rt.fs_open(path, 0_i32, 0_i32)
    File.new(fd: fd)
  end

  trusted(reason: "test dm_rt fs_close")
  def close_now!
    if @fd >= 0_i32
      _rc = dm_rt.fs_close(@fd)
      @fd = -1_i32
    end
  end
end

impl Drop for File
  trusted(reason: "test dm_rt fs_close on drop")
  def drop!
    if @fd >= 0_i32
      _rc = dm_rt.fs_close(@fd)
      @fd = -1_i32
    end
  end
end

trusted(reason: "test dm_rt extern_spec ABI")
def main -> Int64
  # 1. Array[UInt8].resize! + .as_mut_ptr + Ffi.bytes_from_ptr + Ffi.string_from_ptr
  buf = Array[UInt8].new
  buf.resize!(8_u64)
  assert(buf.size == 8_u64)
  buf[0] = 68_u8  # 'D'
  buf[1] = 101_u8 # 'e'
  buf[2] = 109_u8 # 'm'
  buf[3] = 97_u8  # 'a'
  p: RawPtr = buf.as_mut_ptr
  assert(!Ffi.null?(p))
  b: Bytes = Ffi.bytes_from_ptr(p, 4_u64)
  assert(b.size == 4_u64)
  assert(b.byte_at(0_u64) == 68_u8)
  assert(b.byte_at(3_u64) == 97_u8)
  s: String = Ffi.string_from_ptr(p, 4_u64)
  assert(s == "Dema")

  # 2. Clock.sleep_ms & Clock.sleep_ns
  t0 = Clock.monotonic_ns
  Clock.sleep_ms(1)
  Clock.sleep_ns(1000)
  dm_rt.rt_sleep_ns(1000)
  t1 = Clock.monotonic_ns
  assert(t1 >= t0)

  # 3. eprint builtin
  eprint("")

  # 4. extern_spec("dm_rt") with mut String, Str, String->Str coercion, mut Array[String], mut Int32
  cwd = ""
  dm_rt.os_cwd(mut cwd)
  assert(cwd.size > 0_u64)
  assert(dm_rt.os_pid > 0)

  entries = Array[String].new
  rc_dir = dm_rt.fs_read_dir(mut entries, cwd)
  assert(rc_dir == 0_i32)
  assert(entries.size > 0_u64)

  # mut Int32 out-param (waiting on invalid pid returns error, tests pointer ABI cleanly)
  exit_code: Int32 = 99_i32
  _w = dm_rt.proc_wait(-999999, 1_i32, mut exit_code)

  # 5. Legacy File.exists? coexists with struct File (`File.new`, `File.open_readonly`, Drop)
  assert(File.exists?("/dev/null"))
  f = File.open_readonly("/dev/null")
  assert(f.fd >= 0_i32)

  puts "PHASE0_BUILTINS_OK"
  0
end
"##;
    let checked = check_str(dm_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(ir.contains("call void @dm_rt_array_resize_u8("));
    assert!(ir.contains("call void @dm_rt_ffi_bytes_from_ptr("));
    assert!(ir.contains("call void @dm_rt_ffi_string_from_ptr("));
    assert!(ir.contains("call void @dm_rt_sleep_ns("));
    assert!(ir.contains("call void @dm_rt_eprint_str("));
    // Duplicate runtime decl dedup check: dm_rt_sleep_ns must only be declared ONCE
    assert_eq!(
        ir.matches("declare void @dm_rt_sleep_ns(").count(),
        1,
        "duplicate declare for @dm_rt_sleep_ns!"
    );

    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "PHASE0_BUILTINS_OK");
}

#[test]
fn stdlib_redesign_phase0_primitives_generics_as_bytes_and_simd() {
    let dm_src = r#"
module Phase0RedesignTest

trait Hashable
  def hash64 -> UInt64
end

trait Equatable
  def equals?(other: Self) -> Bool
end

impl Hashable for Int64
  def hash64 -> UInt64
(self.to_u64 * 0x9e3779b97f4a7c15_u64) ^ (self.to_u64 >> 32_u64)
  end
end

impl Equatable for Int64
  def equals?(other: Self) -> Bool
self == other
  end
end

impl Hashable for String
  def hash64 -> UInt64
h = 0xcbf29ce484222325_u64
n = self.size.to_int
i = 0
while i < n
  h = (h ^ self.byte_at(i).to_u64) * 0x100000001b3_u64
  i += 1
end
h
  end
end

impl Equatable for String
  def equals?(other: Self) -> Bool
self == other
  end
end

struct MiniEntry[K: Hashable + Equatable, V]
  key: K
  val: V
end

impl[K, V] MiniEntry[K, V]
  def matches?(probe: K) -> Bool
@key.equals?(probe)
  end

  def key_hash -> UInt64
@key.hash64
  end
end

def main -> Int64
  # 1. Primitive & builtin trait impls + generic bounds monomorphization
  ei = MiniEntry[Int64, String].new(key: 42, val: "answer")
  assert(ei.matches?(42))
  assert(!ei.matches?(99))
  assert(ei.key_hash != 0_u64)

  es = MiniEntry[String, Int64].new(key: "demantoid", val: 7)
  assert(es.matches?("demantoid"))
  assert(!es.matches?("other"))
  assert(es.key_hash != 0_u64)

  # 2. Array[UInt8].as_bytes (zero-copy) & Bytes.to_array round-trip
  arr = Array[UInt8].new
  arr.push!(65_u8)
  arr.push!(66_u8)
  arr.push!(67_u8)
  bv: Bytes = arr.as_bytes
  assert(bv.size == 3_u64)
  assert(bv.byte_at(0) == 65_u8)
  assert(bv.byte_at(2) == 67_u8)
  arr2 = bv.to_array
  assert(arr2.size == 3_u64)
  assert(arr2[1] == 66_u8)

  # 3. Real LLVM SIMD vector intrinsics
  va = FixedArray.filled(0.0)
  vb = FixedArray.filled(0.0)
  va[0] = 1.0
  va[1] = 2.0
  va[2] = 3.0
  va[3] = 4.0
  vb[0] = 10.0
  vb[1] = 20.0
  vb[2] = 30.0
  vb[3] = 40.0
  vsum = Simd.add_f64x4(va, vb)
  assert(vsum[0] == 11.0 && vsum[3] == 44.0)
  dot = Simd.dot_f64x4(va, vb)
  assert(dot == 300.0)

  puts "PHASE0_REDESIGN_OK"
  0
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(ir.contains("<4 x double>"), "expected real LLVM <4 x double> SIMD IR");
    assert!(ir.contains("@llvm.vector.reduce.fadd.v4f64"), "expected LLVM vector reduce");
    assert!(ir.contains("@dm_Int64__hash64"), "expected primitive Int64 trait impl");
    assert!(ir.contains("@dm_String__equals_q"), "expected builtin String trait impl");

    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "PHASE0_REDESIGN_OK");
}

#[test]
fn sugar_extend_builtins_and_structs_native() {
    let dm_src = r#"
module SugarExtendTest

struct Duration
  nanos: Int64
end

extend Int64
  def ms -> Duration
Duration.new(nanos: self * 1_000_000)
  end

  def seconds -> Duration
Duration.new(nanos: self * 1_000_000_000)
  end

  def kb -> Int64
self * 1024
  end

  def mb -> Int64
self * 1024 * 1024
  end
end

extend UInt64
  def kb -> UInt64
self * 1024_u64
  end
end

extend Duration
  def to_ms -> Int64
@nanos / 1_000_000
  end
end

def main -> Int64
  d1 = 5.seconds
  d2 = 200.ms
  assert(d1.to_ms == 5000)
  assert(d2.to_ms == 200)
  assert(64.kb == 65536)
  assert(16.mb == 16777216)
  assert(4_u64.kb == 4096_u64)
  puts "EXTEND_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "EXTEND_OK");
}

#[test]
fn sugar_for_in_ranges_arrays_strings_iterators_and_yield_native() {
    let dm_src = r#"
module SugarForAndYieldTest

struct CountUp
  cur: Int64
  stop: Int64
end

impl CountUp
  def next! -> Option[Int64]
if @cur < @stop
  v = @cur
  @cur = @cur + 1
  Some(v)
else
  None
end
  end
end

struct SpanRange
  lo: Int64
  hi: Int64
end

impl SpanRange
  def each
i = @lo
while i <= @hi
  yield i
  i += 1
end
  end

  def select_vals -> Array[Int64]
out = Array[Int64].new
each do |x|
  if yield(x)
    out.push!(x)
  end
end
out
  end

  def find_val -> Option[Int64]
each do |x|
  if yield(x)
    return Some(x)
  end
end
None
  end
end

def repeat(n: Int64)
  i = 0
  while i < n
yield i
i += 1
  end
end

def main -> Int64
  # 1. for .. in inclusive (.., ..=) and exclusive (...) ranges with break/next
  s_incl = 0
  for i in 1..5
s_incl += i
  end
  assert(s_incl == 15)

  s_incl2 = 0
  for i in 1..=5
next if i == 3
s_incl2 += i
  end
  assert(s_incl2 == 12)

  s_excl = 0
  for i in 0...10
break if i == 5
s_excl += i
  end
  assert(s_excl == 10)

  # 2. for in Array[Int64], Array[String], tuple destructuring
  nums = [10, 20, 30, 40]
  sum_arr = 0
  for x in nums
sum_arr += x
  end
  assert(sum_arr == 100)

  pairs = [(1, 10), (2, 20), (3, 30)]
  psum = 0
  for (a, b) in pairs
psum += a * b
  end
  assert(psum == 140)

  # 3. for in FixedArray
  fa: FixedArray[Int64, 3] = FixedArray.filled(0)
  fa[0] = 10
  fa[1] = 20
  fa[2] = 30
  fa_sum = 0
  for v in fa
fa_sum += v
  end
  assert(fa_sum == 60)

  # 4. for in String (yields UInt8 bytes)
  bsum = 0
  for ch in "ABC"
bsum += ch.to_int
  end
  assert(bsum == 65 + 66 + 67)

  # 5. for in Iterator struct (`next! -> Option[T]`)
  it = CountUp.new(cur: 1, stop: 6)
  it_sum = 0
  for n in it
it_sum += n
  end
  assert(it_sum == 15)

  # 6. Zero-GC inline `yield` (direct, nested `select_vals` -> `each`, early `return` in `find_val`, `for` via `each`, free `repeat`)
  sr = SpanRange.new(lo: 1, hi: 6)
  evens = sr.select_vals { it % 2 == 0 }
  assert(evens.size == 3_u64)
  assert(evens[0] == 2 && evens[1] == 4 && evens[2] == 6)

  found = sr.find_val { |x| x > 3 }
  assert(found.some? && found == 4)
  missing = sr.find_val { |x| x > 100 }
  assert(missing.none?)

  sr_sum = 0
  for x in sr
next if x == 2
break if x == 5
sr_sum += x
  end
  assert(sr_sum == 1 + 3 + 4)

  rep_sum = 0
  repeat(5) do |k|
rep_sum += k
  end
  assert(rep_sum == 10)

  puts "FOR_AND_YIELD_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "FOR_AND_YIELD_OK");
}

#[test]
fn sugar_array_builtins_it_and_sym_to_proc_native() {
    let dm_src = r#"
module SugarArrayBuiltinsTest

def main -> Int64
  nums = [1, 2, 3, 4, 5, 6]

  # map changing element type (Int64 -> Int64, String -> UInt64 via &:size)
  doubled = nums.map { it * 2 }
  assert(doubled.size == 6_u64 && doubled[5] == 12)

  words = ["a", "bb", "ccc"]
  lens = words.map(&:size)
  assert(lens.size == 3_u64 && lens[0] == 1_u64 && lens[2] == 3_u64)

  # select & reject
  evens = nums.select { it % 2 == 0 }
  odds = nums.reject { it % 2 == 0 }
  assert(evens.size == 3_u64 && evens[0] == 2 && evens[2] == 6)
  assert(odds.size == 3_u64 && odds[0] == 1 && odds[2] == 5)

  # reduce & inject
  total = nums.reduce(0) { |acc, x| acc + x }
  prod = nums.inject(1) { |acc, x| acc * x }
  assert(total == 21)
  assert(prod == 720)

  # find
  f1 = nums.find { it > 4 }
  f2 = nums.find { it > 99 }
  assert(f1.some? && f1 == 5)
  assert(f2.none?)

  # any?, all?, none?, count
  assert(nums.any? { it == 4 })
  assert(nums.all? { it > 0 })
  assert(nums.none? { it < 0 })
  assert(!nums.none? { it == 3 })
  assert(nums.count { it > 3 } == 3)

  # flat_map
  fm = [1, 2, 3].flat_map { |x| [x, x * 10] }
  assert(fm.size == 6_u64 && fm[0] == 1 && fm[1] == 10 && fm[5] == 30)

  # take, drop, to_a, contains?
  t3 = nums.take(3)
  d4 = nums.drop(4)
  cp = nums.to_a
  assert(t3.size == 3_u64 && t3[2] == 3)
  assert(d4.size == 2_u64 && d4[0] == 5 && d4[1] == 6)
  assert(cp.size == 6_u64 && cp[0] == 1)
  assert(nums.contains?(4))
  assert(!nums.contains?(42))

  puts "ARRAY_BUILTINS_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "ARRAY_BUILTINS_OK");
}

#[test]
fn wave3_scoped_lambda_captures_contract_modes_and_debug_hooks() {
    // 1. Native execution of scoped read-only lambda captures (`filter`, `map`, `reduce`)
    let dm_src = r#"
module Wave3ScopedLambdaTest

def run_pipeline(threshold: Int64, bias: Int64, scale: Int64) -> Int64
  nums = [1, 2, 3, 4, 5, 6]
  filtered = nums.filter(|x| x > threshold)
  shifted = filtered.map(|x| x + bias)
  shifted.reduce(0, |acc, x| acc + x * scale)
end

def main -> Int64
  # threshold=3 -> [4, 5, 6]; bias=10 -> [14, 15, 16]; scale=2 -> (14+15+16)*2 = 90
  res = run_pipeline(3, 10, 2)
  assert(res == 90)
  puts "SCOPED_LAMBDA_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "SCOPED_LAMBDA_OK");

    // 2. ContractMode::Always vs Debug vs Off on non-verified def, and elision on verified def at O2
    let contract_src = r#"
module Wave3ContractModeTest

def plain_pos(x: Int64) -> Int64
  requires x > 0
  x + 1
end

verified total def verified_pos(x: Int64) -> res: Int64
  requires x > 0 && x < 1000
  ensures  res > 1
  x + 1
end

def main -> Int64
  plain_pos(5) + verified_pos(5)
end
"#;
    let checked = demantoid_typeck::check_str(contract_src).expect("typecheck ok");

    // Always (default) at O2 with `--verified` (`runtime_contracts: false`):
    // non-verified def STILL checks at runtime, while verified def elides checks!
    let opts_always = CodegenOptions {
        runtime_contracts: false,
        contract_mode: ContractMode::Always,
        ..Default::default()
    };
    let ir_always = emit_llvm_ir(&checked, &opts_always).expect("emit ir always");
    let unv_sec = ir_always.split("plain_pos(").nth(1).unwrap().split("define ").next().unwrap();
    let ver_sec = ir_always.split("verified_pos(").nth(1).unwrap().split("define ").next().unwrap();
    assert!(unv_sec.contains("@dm_contract_fail"), "Always must check non-verified requires:\n{unv_sec}");
    assert!(!ver_sec.contains("@dm_contract_fail"), "verified def must elide checks at O2:\n{ver_sec}");

    // Debug at O2: elides non-verified checks; Debug at O0: emits @dm_rt_contract_fail_at!
    let opts_debug_o2 = CodegenOptions {
        contract_mode: ContractMode::Debug,
        ..Default::default()
    };
    let ir_debug_o2 = emit_llvm_ir(&checked, &opts_debug_o2).expect("emit ir debug o2");
    let unv_dbg_o2 = ir_debug_o2.split("plain_pos(").nth(1).unwrap().split("define ").next().unwrap();
    assert!(!unv_dbg_o2.contains("@dm_contract_fail"), "Debug at O2 must elide non-verified checks:\n{unv_dbg_o2}");

    // Off at O2: non-verified also elides!
    let opts_off = CodegenOptions {
        contract_mode: ContractMode::Off,
        ..Default::default()
    };
    let ir_off = emit_llvm_ir(&checked, &opts_off).expect("emit ir off");
    let unv_off = ir_off.split("plain_pos(").nth(1).unwrap().split("define ").next().unwrap();
    assert!(!unv_off.contains("@dm_contract_fail"), "Off must elide non-verified checks:\n{unv_off}");

    // O0 (debug_info == true): uses dm_rt_contract_fail_at
    let opts_o0 = CodegenOptions::for_level(OptLevel::O0, TargetArch::host());
    let ir_o0 = emit_llvm_ir(&checked, &opts_o0).expect("emit ir o0");
    assert!(ir_o0.contains("@dm_rt_contract_fail_at"), "O0 debug build must use dm_rt_contract_fail_at");

    // `--retain-guards` quarantine at O3: MUST suppress `@llvm.assume` and retain runtime guards
    // even on `verified def` with `runtime_contracts: false`!
    let opts_quarantine = CodegenOptions {
        opt_level: OptLevel::O3,
        runtime_contracts: false,
        retain_guards: true,
        contract_mode: ContractMode::Always,
        ..Default::default()
    };
    let ir_q = emit_llvm_ir(&checked, &opts_quarantine).expect("emit ir quarantine");
    let ver_q = ir_q.split("verified_pos(").nth(1).unwrap().split("define ").next().unwrap();
    assert!(
        ver_q.contains("@dm_contract_fail"),
        "--retain-guards must preserve runtime contract checks on verified def:\n{ver_q}"
    );
    assert!(
        !ver_q.contains("@llvm.assume"),
        "--retain-guards must quarantine and suppress @llvm.assume:\n{ver_q}"
    );
}

#[test]
fn sugar_match_in_coalesce_or_block_swap_with_spread_destructure_native() {
    let dm_src = r##"
module SugarAllCoreTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

struct LazyBox
  val: Option[Int64]
  calls: Int64
end

impl LazyBox
  def compute! -> Int64
@calls = @calls + 1
77
  end

  def get_or_init! -> Int64
@val ??= self.compute!
@val ?? -1
  end
end

def days_in_month(m: Int64) -> Int64
  case m
  when 2
28
  when 4, 6, 9, 11
30
  when 1..12
31
  when -5..-1
-1
  when _
0
  end
end

def classify_char(c: Int64) -> Int64
  match c
  when 0...10
1
  when 10..=20
2
  when -1
-1
  when _
99
  end
end

def try_or_block_diverge(o: Option[Int64]) -> Int64
  v = o or do
x = 100
return x + 1
  end
  v * 2
end

def try_or_block_value(o: Option[Int64]) -> Int64
  v = o or do
base = 40
base + 2
  end
  v
end

def double_it(x: Int64) -> Int64
  x * 2
end

def add_ten(x: Int64) -> Int64
  x + 10
end

def main -> Int64
  # 1. case/match with Or, Range (.., ..=, ...), negative literals
  assert(days_in_month(2) == 28)
  assert(days_in_month(4) == 30)
  assert(days_in_month(11) == 30)
  assert(days_in_month(7) == 31)
  assert(days_in_month(-3) == -1)
  assert(days_in_month(99) == 0)
  assert(classify_char(9) == 1)
  assert(classify_char(10) == 2)
  assert(classify_char(20) == 2)
  assert(classify_char(-1) == -1)

  # 2. `in` / `not in` / `!in` (Range, Tuple, Array, String)
  assert(5 in 1..10)
  assert(10 in 1..=10)
  assert(!(10 in 1...10))
  assert(99 not in 1..10)
  assert(5 in (2, 3, 5, 7))
  assert(4 not in (2, 3, 5, 7))
  arr = [10, 20, 30]
  assert(20 in arr)
  assert(25 not in arr)
  assert("bar" in "foobar")
  assert("baz" not in "foobar")

  # 3. Lazy `??=` on local & @field
  opt: Option[Int64] = None
  opt ??= 42
  opt ??= 99
  assert((opt ?? -1) == 42)
  lb = LazyBox.new(val: None, calls: 0)
  assert(lb.get_or_init! == 77)
  assert(lb.get_or_init! == 77)
  assert(lb.calls == 1)

  # 4. `or do ... end` (both diverging and value-returning)
  assert(try_or_block_diverge(Some(5)) == 10)
  assert(try_or_block_diverge(None) == 101)
  assert(try_or_block_value(Some(7)) == 7)
  assert(try_or_block_value(None) == 42)

  # 5. Parallel multi-assign / swap (locals, strings, loop fib, array elements)
  a = 1
  b = 2
  a, b = b, a
  assert(a == 2 && b == 1)

  s1 = "hello"
  s2 = "world"
  s1, s2 = s2, s1
  assert(s1 == "world" && s2 == "hello")

  f0 = 0
  f1 = 1
  k = 0
  while k < 10
f0, f1 = f1, f0 + f1
k += 1
  end
  assert(f0 == 55)

  sw = [10, 20, 30]
  sw[0], sw[2] = sw[2], sw[0]
  assert(sw[0] == 30 && sw[2] == 10)

  # 6. Struct update `with { ... }` (clones non-updated String safely!)
  cfg = Config.new(host: "localhost", port: 8080, tls: false)
  port = 9090
  cfg2 = cfg with { port:, tls: true }
  assert(cfg.port == 8080 && !cfg.tls && cfg.host == "localhost")
  assert(cfg2.port == 9090 && cfg2.tls && cfg2.host == "localhost")

  # 7. Struct field destructuring (`{ host, port } = cfg`, `{ host: h, port: p } = cfg2`)
  { host, port: p1 } = cfg
  assert(host == "localhost" && p1 == 8080)
  { host: h2, tls } = cfg2
  assert(h2 == "localhost" && tls)

  # 8. Array spread `[...a, x, ...b]` (Int64 and String)
  left = [1, 2]
  right = [4, 5]
  merged = [...left, 3, ...right]
  assert(merged.size == 5_u64 && merged[0] == 1 && merged[2] == 3 && merged[4] == 5)

  sl = ["a", "b"]
  sr = ["d"]
  smerged = [...sl, "c", ...sr]
  assert(smerged.size == 4_u64 && smerged[0] == "a" && smerged[2] == "c" && smerged[3] == "d")

  # 9. Ternary, chained comparisons, pipeline |>, raw strings
  x = 5
  tval = (0 <= x < 10) ? 100 : 200
  assert(tval == 100)
  pval = 5 |> double_it |> add_ten
  assert(pval == 20)
  raw1 = r"a\nb"
  raw2 = r#"say "hi""#
  assert(raw1.size == 4_u64)
  assert(raw2.size == 8_u64)

  puts "SUGAR_ALL_CORE_OK"
  0
end
"##;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "SUGAR_ALL_CORE_OK");
}

#[test]
fn sugar_default_traits_enumerable_and_map_lit_native() {
    let dm_src = r#"
module SugarDefaultTraitsAndMapTest

trait Enumerable[T]
  def each

  def to_a -> Array[T]
out = Array[T].new
each do |x|
  out.push!(x)
end
out
  end

  def select -> Array[T]
out = Array[T].new
each do |x|
  if yield(x)
    out.push!(x)
  end
end
out
  end

  def reject -> Array[T]
out = Array[T].new
each do |x|
  if !yield(x)
    out.push!(x)
  end
end
out
  end

  def map[U] -> Array[U]
out = Array[U].new
each do |x|
  out.push!(yield(x))
end
out
  end

  def reduce[A](init: A) -> A
acc = init
each do |x|
  acc = yield(acc, x)
end
acc
  end

  def find -> Option[T]
each do |x|
  if yield(x)
    return Some(x)
  end
end
None
  end

  def any? -> Bool
each do |x|
  if yield(x)
    return true
  end
end
false
  end

  def all? -> Bool
each do |x|
  if !yield(x)
    return false
  end
end
true
  end

  def none? -> Bool
!any? { |x| yield(x) }
  end

  def count -> Int64
n = 0
each do |x|
  if yield(x)
    n += 1
  end
end
n
  end

  def each_with_index
i = 0
each do |x|
  yield(x, i)
  i += 1
end
  end

  def take(n: Int64) -> Array[T]
out = Array[T].new
i = 0
each do |x|
  break if i >= n
  out.push!(x)
  i += 1
end
out
  end

  def drop(n: Int64) -> Array[T]
out = Array[T].new
i = 0
each do |x|
  if i >= n
    out.push!(x)
  end
  i += 1
end
out
  end
end

struct NumSpan
  lo: Int64
  hi: Int64
end

impl Enumerable[Int64] for NumSpan
  def each
i = @lo
while i <= @hi
  yield i
  i += 1
end
  end
end

struct MiniBag[T]
  items: Array[T]
end

impl[T] Enumerable[T] for MiniBag[T]
  def each
i = 0
n = @items.size.to_int
while i < n
  yield @items[i]
  i += 1
end
  end
end

# Minimal generic Map[K, V] for testing MapLit `{ k => v }` + `m[k]` + `m[k] = v` + `k in m`
struct Map[K, V]
  keys: Array[K]
  vals: Array[V]
end

impl[K, V] Map[K, V]
  def with_capacity(n: Int64) -> Map[K, V]
Map[K, V].new(keys: Array[K].new, vals: Array[V].new)
  end

  def set!(k: K, v: V)
i = 0
n = @keys.size.to_int
while i < n
  if @keys[i] == k
    @vals[i] = v
    return
  end
  i += 1
end
@keys.push!(k)
@vals.push!(v)
  end

  def get(k: K) -> Option[V]
i = 0
n = @keys.size.to_int
while i < n
  if @keys[i] == k
    return Some(@vals[i])
  end
  i += 1
end
None
  end

  def has_key?(k: K) -> Bool
i = 0
n = @keys.size.to_int
while i < n
  if @keys[i] == k
    return true
  end
  i += 1
end
false
  end

  def size -> Int64
@keys.size.to_int
  end
end

def main -> Int64
  # 1. Non-generic struct inheriting ALL Enumerable[Int64] default methods!
  sp = NumSpan.new(lo: 1, hi: 6)
  a = sp.to_a
  assert(a.size == 6_u64 && a[0] == 1 && a[5] == 6)

  evens = sp.select { it % 2 == 0 }
  odds = sp.reject { it % 2 == 0 }
  assert(evens.size == 3_u64 && evens[2] == 6)
  assert(odds.size == 3_u64 && odds[0] == 1)

  sq = sp.map { |x| x * x }
  assert(sq.size == 6_u64 && sq[5] == 36)

  sum = sp.reduce(0) { |acc, x| acc + x }
  assert(sum == 21)

  f = sp.find { it > 4 }
  assert(f.some? && f == 5)
  assert(sp.any? { it == 3 })
  assert(sp.all? { it > 0 })
  assert(sp.none? { it < 0 })
  assert(sp.count { it > 3 } == 3)

  weighted = 0
  sp.each_with_index do |x, idx|
weighted += x * idx
  end
  # 1*0 + 2*1 + 3*2 + 4*3 + 5*4 + 6*5 = 0+2+6+12+20+30 = 70
  assert(weighted == 70)

  t3 = sp.take(3)
  d4 = sp.drop(4)
  assert(t3.size == 3_u64 && t3[2] == 3)
  assert(d4.size == 2_u64 && d4[0] == 5 && d4[1] == 6)

  # 2. Generic struct MiniBag[Int64] inheriting Enumerable[T] default methods!
  bag = MiniBag[Int64].new(items: [10, 20, 30, 40])
  bag_a = bag.to_a
  assert(bag_a.size == 4_u64 && bag_a[3] == 40)
  big = bag.select { it >= 25 }
  assert(big.size == 2_u64 && big[0] == 30 && big[1] == 40)
  bag_sum = bag.reduce(0) { |acc, x| acc + x }
  assert(bag_sum == 100)

  # 3. Map literal `{ k => v }` + `m[k]` + `m[k] = v` + `k in m`
  m = { "a" => 10, "b" => 20 }
  assert(m.size == 2)
  assert("a" in m)
  assert("z" not in m)
  assert((m["b"] ?? -1) == 20)
  m["c"] = 30
  assert(m.size == 3 && (m["c"] ?? -1) == 30)

  puts "DEFAULT_TRAITS_AND_MAP_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "DEFAULT_TRAITS_AND_MAP_OK");
}

#[test]
fn sugar_ts_default_params_and_option_narrowing_native() {
    let dm_src = r#"
module SugarTsErgonomicsTest

def connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3) -> Int64
  port + retries + host.size.to_int
end

def add_default[T](a: T, b: Int64 = 10) -> Int64
  b
end

def unwrap_early_nil(x: Option[Int64]) -> Int64
  return -1 if x == nil
  x + 10
end

def unwrap_early_none_method(x: Option[Int64]) -> Int64
  return -2 if x.none?
  x * 2
end

def unwrap_if_ne_nil(x: Option[Int64]) -> Int64
  if x != nil
x + 5
  else
0
  end
end

def unwrap_if_eq_nil_else(x: Option[Int64]) -> Int64
  if x == nil
-9
  else
x + 1
  end
end

def unwrap_if_block_return(x: Option[Int64]) -> Int64
  if x == nil
return -3
  end
  x + 100
end

def reassign_after_narrow(opt: Option[Int64]) -> Int64
  x = opt
  return -1 if x == nil
  v = x + 1
  x = None
  if x.none?
v
  else
-999
  end
end

def main -> Int64
  # 1. Default parameters (all omitted, partial omitted, named override, all provided)
  assert(connect("abc") == 8080 + 3 + 3)
  assert(connect("abc", 9000) == 9000 + 3 + 3)
  assert(connect("abc", retries: 7) == 8080 + 7 + 3)
  assert(connect("abc", 443, 1) == 443 + 1 + 3)
  assert(add_default(1) == 10)
  assert(add_default(1, 25) == 25)

  # 2. Control-flow Option[T] narrowing (zero-copy GEP + safe reassignment!)
  assert(unwrap_early_nil(None) == -1)
  assert(unwrap_early_nil(Some(5)) == 15)
  assert(unwrap_early_none_method(None) == -2)
  assert(unwrap_early_none_method(Some(7)) == 14)
  assert(unwrap_if_ne_nil(None) == 0)
  assert(unwrap_if_ne_nil(Some(8)) == 13)
  assert(unwrap_if_eq_nil_else(None) == -9)
  assert(unwrap_if_eq_nil_else(Some(9)) == 10)
  assert(unwrap_if_block_return(None) == -3)
  assert(unwrap_if_block_return(Some(4)) == 104)
  assert(reassign_after_narrow(None) == -1)
  assert(reassign_after_narrow(Some(41)) == 42)

  puts "TS_ERGONOMICS_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "TS_ERGONOMICS_OK");
}

#[test]
fn sugar_edge_cases_o0_o3_tuple_yield_override_and_aggregate_narrowing() {
    let dm_src = r#"
module SugarEdgeCasesTest

trait Enumerable[T]
  def each

  def map[U] -> Array[U]
out = Array[U].new
each do |x|
  out.push!(yield(x))
end
out
  end

  def flat_map[U] -> Array[U]
out = Array[U].new
each do |x|
  sub = yield(x)
  for y in sub
    out.push!(y)
  end
end
out
  end

  def min_by[K] -> Option[T]
best: Option[T] = None
best_key: Option[K] = None
each do |x|
  k = yield(x)
  if bk = best_key
    if k < bk
      best = Some(x)
      best_key = Some(k)
    end
  else
    best = Some(x)
    best_key = Some(k)
  end
end
best
  end

  def max_by[K] -> Option[T]
best: Option[T] = None
best_key: Option[K] = None
each do |x|
  k = yield(x)
  if bk = best_key
    if k > bk
      best = Some(x)
      best_key = Some(k)
    end
  else
    best = Some(x)
    best_key = Some(k)
  end
end
best
  end

  def size_hint -> Int64
n = 0
each do |_x|
  n += 1
end
n
  end
end

struct PairList[K, V]
  ks: Array[K]
  vs: Array[V]
end

impl[K, V] Enumerable[(K, V)] for PairList[K, V]
  def each
i = 0
n = @ks.size.to_int
while i < n
  yield((@ks[i], @vs[i]))
  i += 1
end
  end
end

struct OverriddenSpan
  lo: Int64
  hi: Int64
end

impl Enumerable[Int64] for OverriddenSpan
  def each
i = @lo
while i <= @hi
  yield i
  i += 1
end
  end

  # Override default trait method: must win over Enumerable#size_hint!
  def size_hint -> Int64
999
  end
end

struct Greeter
  prefix: String
end

impl Greeter
  def score(mult: Int64 = 10, bonus: Int64 = 5) -> Int64
@prefix.size.to_int * mult + bonus
  end
end

def early_return_from_caller_block(sp: OverriddenSpan) -> Int64
  sp.each do |x|
return x * 10 if x == 4
  end
  -1
end

def narrow_agg_string(s: Option[String]) -> Int64
  return -1 if s == nil
  s.size.to_int
end

def narrow_agg_if(s: Option[String]) -> Int64
  if s.some?
s.size.to_int + 100
  else
0
  end
end

def main -> Int64
  # 1. Enumerable[(K, V)] auto-destructuring in `for (k, v) in pl` and `pl.each { |k, v| ... }`
  pl = PairList[Int64, Int64].new(ks: [1, 2, 3], vs: [10, 20, 30])
  s1 = 0
  for (k, v) in pl
s1 += k * v
  end
  assert(s1 == 140)

  s2 = 0
  pl.each do |k, v|
s2 += k + v
  end
  assert(s2 == 66)

  # 2. Enumerable#map[U] changing element type (Int64 -> String), flat_map, min_by, max_by
  sp = OverriddenSpan.new(lo: 1, hi: 5)
  strs = sp.map { |x| "n#{x}" }
  assert(strs.size == 5_u64 && strs[0] == "n1" && strs[4] == "n5")

  fm = sp.flat_map { |x| [x, x * 10] }
  assert(fm.size == 10_u64 && fm[0] == 1 && fm[1] == 10 && fm[9] == 50)

  mn = sp.min_by { |x| (x - 3) * (x - 3) }
  mx = sp.max_by { |x| x * 2 }
  assert(mn.some? && mn == 3)
  assert(mx.some? && mx == 5)

  # 3. Override wins over default trait method
  assert(sp.size_hint == 999)

  # 4. Early `return` inside caller block passed to `each`
  assert(early_return_from_caller_block(sp) == 40)

  # 5. Aggregate Option[String] control-flow narrowing
  assert(narrow_agg_string(None) == -1)
  assert(narrow_agg_string(Some("hello")) == 5)
  assert(narrow_agg_if(None) == 0)
  assert(narrow_agg_if(Some("abc")) == 103)

  # 6. Default params on struct method
  g = Greeter.new(prefix: "hi")
  assert(g.score == 25)
  assert(g.score(3) == 11)
  assert(g.score(bonus: 1) == 21)

  # 7. `for` loop inside `task_scope` / `s.spawn`
  par_res = task_scope do |s|
h = s.spawn do
  acc = 0
  for i in 1..10
    acc += i
  end
  acc
end
h.join
  end
  assert(par_res == 55)

  puts "EDGE_CASES_OK"
  0
end
"#;
    let stdout_o0 = compile_and_run_v02(
        dm_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    assert_eq!(stdout_o0, "EDGE_CASES_OK");
    let stdout_o3 = compile_and_run_v02(
        dm_src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(stdout_o3, "EDGE_CASES_OK");
}

