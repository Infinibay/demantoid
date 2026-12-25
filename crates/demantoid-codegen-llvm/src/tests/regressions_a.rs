use super::*;
use std::process::Command;
use std::sync::atomic::Ordering;
use demantoid_typeck::check_str;

#[test]
fn regression_codegen_layouts_drops_floats_shifts_consts_if_match_and_ranges() {
    let dm_src = r#"
module CodegenAuditRegressions

# 1. Forward-referenced nested struct + struct containing large PayloadEnum + generic Drop field
struct OuterWrap
  big: BigPayload
  inner: InnerStruct
  boxed: BoxDrop[Int64]
  tail: Int64
end

struct InnerStruct
  a: Int64
  b: Int64
  c: Int64
end

enum BigPayload = Quad(Int64, Int64, Int64, Int64) | Held(DropTag) | Empty

struct DropTag
  id: Int64
end

impl Drop for DropTag
  def drop!
puts "DROP_TAG:#{@id}"
  end
end

struct BoxDrop[T]
  v: T
end

impl[T] Drop for BoxDrop[T]
  def drop!
puts "DROP_BOX"
  end
end

# 2. Typed & non-Int64 constants (including negative const, Float64, Bool, Str, UInt8)
const NEG_CONST: Int64 = -7
const PI_CONST: Float64 = 3.25
const FLAG_CONST: Bool = true
const MSG_CONST: StrView = "hi"
const MASK_U8: UInt8 = 0x0F_u8

# 3. `if` expression where `then` branch terminates (`return`) and `else` produces a value
def if_then_returns(c: Bool) -> Int64
  x = if c
return 99
  else
42
  end
  x + 1
end

# 4. Nested tuple & variant patterns in `match` + untyped `None` in first arm
def classify_pair(a: Int64, b: Int64) -> Int64
  match (a, b)
when (0, 0) then 10
when (x, 0) then 100 + x
when (0, y) then 200 + y
when _ then a + b
  end
end

def classify_opt(o: Option[Int64]) -> Int64
  match o
when Some(0) then 777
when Some(v) then v
when None then -1
  end
end

def match_none_first(k: Int64) -> Option[Int64]
  r = match k
when 0 then None
when _ then Some(k * 10)
  end
  r
end

def payload_enum_scope -> Unit
  p = BigPayload::Held(DropTag.new(id: 55))
  match p
when BigPayload::Held(t) then assert(t.id == 55)
when _ then assert(false)
  end
end

def nested_struct_copy(w: OuterWrap) -> Int64
  w.inner.a + w.inner.b + w.inner.c + w.tail
end

def main -> Int64
  # Check forward-referenced nested struct + PayloadEnum layout (no memcpy truncation!)
  let_scope_res = if true
w = OuterWrap.new(
  big: BigPayload::Quad(10, 20, 30, 40),
  inner: InnerStruct.new(a: 1, b: 2, c: 3),
  boxed: BoxDrop[Int64].new(v: 8),
  tail: 100
)
nested_struct_copy(w)
  else
0
  end
  assert(let_scope_res == 106)

  # Check PayloadEnum RAII Drop!
  payload_enum_scope()

  # Check FloatLit suffixes (`_f32` / `_f64`), Float `Rem` (`%`), and `Float32` arithmetic
  f32_a: Float32 = 1.5_f32
  f32_b: Float32 = 2.5_f32
  f32_sum = f32_a + f32_b
  assert(f32_sum.to_f64 == 4.0)
  f64_rem = 7.5_f64 % 2.0_f64
  assert(f64_rem == 1.5)

  # Check integer shift width (`UInt8 << Int64` stays `UInt8`, truncating overflow)
  sh_u8: UInt8 = 0x80_u8 << 1
  assert(sh_u8 == 0_u8)
  sh_u8_ok: UInt8 = 1_u8 << 4
  assert(sh_u8_ok == 16_u8)

  # Check unsigned comparison (`0 < UInt64::MAX` must use unsigned `ult`, not signed `slt`)
  assert(0 < UInt64::MAX)

  # Check unsigned `.abs` preserves high-bit unsigned values
  assert(UInt64::MAX.abs == UInt64::MAX)
  neg_i32: Int32 = -12_i32
  assert(neg_i32.abs == 12_i32)

  # Check typed & non-Int64 constants
  assert(NEG_CONST == -7)
  assert(PI_CONST == 3.25)
  assert(FLAG_CONST)
  assert(MSG_CONST == "hi")
  assert((0xFF_u8 & MASK_U8) == 0x0F_u8)

  # Check `if` when `then` branch terminates
  assert(if_then_returns(true) == 99)
  assert(if_then_returns(false) == 43)

  # Check nested tuple & variant patterns + untyped None in first match arm
  assert(classify_pair(0, 0) == 10)
  assert(classify_pair(5, 0) == 105)
  assert(classify_pair(0, 7) == 207)
  assert(classify_pair(3, 4) == 7)
  assert(classify_opt(Some(0)) == 777)
  assert(classify_opt(Some(12)) == 12)
  assert(classify_opt(None) == -1)
  assert(match_none_first(0).none?)
  assert((match_none_first(4) ?? -1) == 40)

  # Check inclusive string/str slicing `..=` and `String` indexing
  s_owned: String = "abcdef".to_string
  assert(s_owned[0] == 97_u8)
  assert(s_owned[1..=3] == "bcd")
  assert("abcdef".as_str[0..=2] == "abc")

  # Check String << Char, s.push!(Char), string interpolation with Char, and puts(Char)
  mut sb = String.new
  sb << 'A'
  sb << 'B'
  sb.push!('C')
  ch_var: Char = 'D'
  sb << ch_var
  assert(sb == "ABCD")
  interp_ch = "ch=#{ch_var}!"
  assert(interp_ch == "ch=D!")
  puts('Q')

  # Check inclusive Range loop up to `UInt8::MAX` (255) without wraparound infinite loop!
  u8_count = 0
  for b in 250_u8..=255_u8
u8_count += 1
  end
  assert(u8_count == 6)

  puts "AUDIT_REGRESSIONS_OK"
  0
end
"#;
    let expected = "DROP_BOX\nDROP_TAG:55\nQ\nAUDIT_REGRESSIONS_OK";
    let stdout_o0 = compile_and_run_v02(
        dm_src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    assert_eq!(stdout_o0, expected);
    let stdout_o3 = compile_and_run_v02(
        dm_src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(stdout_o3, expected);
}

#[test]
fn regression_module_qualified_struct_static_methods_and_constructors() {
    let helper_src = r#"
module ModHelper

pub struct Widget
  val: Int64
end

impl Widget
  pub def zero -> Widget
Widget.new(val: 0)
  end

  pub def from_val(v: Int64) -> Widget
Widget.new(val: v * 2)
  end

  pub def list_two -> Array[Widget]
out = Array[Widget].new
out.push!(Widget.new(val: 10))
out.push!(Widget.new(val: 20))
out
  end

  pub def value -> Int64
@val
  end
end

pub def add_one(x: Int64) -> Int64
  x + 1
end
"#;
    let main_src = r#"
module MainMod

import ModHelper as helper

def main -> Int64
  w0 = helper.Widget.zero
  w1 = helper.Widget.from_val(21)
  w2 = helper.Widget.new(val: 5)
  arr = helper.Widget.list_two
  assert(w0.value == 0)
  assert(w1.value == 42)
  assert(w2.value == 5)
  assert(arr[0].value == 10)
  assert(arr[1].value == 20)
  assert(helper.add_one(41) == 42)
  puts "MOD_QUAL_STATIC_OK"
  0
end
"#;
    let helper_prog = check_str(helper_src).expect("parse helper").program;
    let main_prog = check_str(main_src).expect("parse main").program;
    let mut aliases = HashMap::new();
    aliases.insert("helper".to_string(), "ModHelper".to_string());
    let checked = demantoid_typeck::check_with_imports_and_aliases(
        main_prog,
        vec![helper_prog],
        aliases,
    )
    .unwrap_or_else(|errs| panic!("typecheck failed: {errs:?}"));

    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    for level in [OptLevel::O0, OptLevel::O3] {
        let opts = CodegenOptions::for_level(level, TargetArch::X86_64);
        let bin_path = std::env::temp_dir().join(format!(
            "dm_modqual_bin_{}_{}",
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
            .unwrap_or_else(|e| panic!("native compile ({level:?}) failed: {e:?}"));
        let run = Command::new(&bin_path).output().expect("execute binary");
        let _ = std::fs::remove_file(&bin_path);
        assert!(
            run.status.success(),
            "binary ({level:?}) exited with {:?}\nstdout:\n{}\nstderr:\n{}",
            run.status.code(),
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            "MOD_QUAL_STATIC_OK"
        );
    }
}

#[test]
fn verification_driven_llvm23_ir_soundness_and_o0_vs_o3_equivalence() {
    let dm_src = r##"
module VerifyOptShowcase
  no_alloc

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000
type NonZeroI64  = Int64  where self != 0

struct BoundedCounter
  val: Int64
  limit: Int64
  invariant @val >= 0 && @val <= @limit
  invariant forall k in 0..4: k >= 0
end

impl BoundedCounter
  def make(limit: Int64) -> BoundedCounter
BoundedCounter.new(val: 0, limit: limit)
  end

  verified total def get_val -> res: Int64
ensures res >= 0
@val
  end

  verified total def check_invariant_branch -> Int64
if @val < 0
  return 999_999
end
@val
  end
end

verified total def inspect_counter(c: BoundedCounter) -> Int64
  if c.val < 0
return 888_888
  end
  c.val + 1
end

verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  a / b
end

verified total def fee_plus_one(bps: BasisPoints) -> res: UInt64
  ensures res >= 1_u64 && res <= 10_001_u64
  bps + 1_u64
end

verified total def call_verified_ensures(bps: BasisPoints) -> UInt64
  r = fee_plus_one(bps)
  if r == 0_u64
return 777_777_u64
  end
  r
end

verified total def sum_verified_while(n: Int64 where 0 <= n <= 1000) -> res: Int64
  ensures res >= 0
  acc = 0
  i = 0
  while i < n
invariant i >= 0 && i <= n
decreases n - i
acc += i
i += 1
  end
  acc
end

def unverified_div_and_add(a: Int64, b: Int64) -> Int64
  requires b != 0
  if b == 0
return 123_456
  end
  (a + b) / b
end

def main -> Int64
  c = BoundedCounter.make(50)
  v1 = c.get_val
  v2 = c.check_invariant_branch
  v3 = inspect_counter(c)
  d = safe_div(100, 4)
  f = call_verified_ensures(250_u64)
  s = sum_verified_while(100)
  u = unverified_div_and_add(20, 5)
  puts v1
  puts v2
  puts v3
  puts d
  puts f
  puts s
  puts u
  0
end
"##;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts_o3.runtime_contracts = false;
    opts_o3.emit_opt_report = true;
    let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");

    // 1. Positive IR assertions for all verification-driven optimizations
    assert!(ir.contains("range(i64 1, 0)"), "NonZeroI64/Positive range missing:\n{ir}");
    assert!(ir.contains("range(i64 0, 10001)"), "BasisPoints range missing:\n{ir}");
    assert!(ir.contains("range(i64 1, 10002)"), "fee_plus_one return range missing:\n{ir}");
    assert!(ir.contains("range(i64 0, 1001)"), "inline where 0<=n<=1000 range missing:\n{ir}");
    assert!(ir.contains("noundef"), "noundef missing");
    assert!(ir.contains("nonnull dereferenceable("), "nonnull dereferenceable missing");
    assert!(ir.contains("nofree"), "nofree missing");
    assert!(ir.contains("nosync"), "nosync missing");
    assert!(ir.contains("willreturn"), "willreturn missing");
    assert!(ir.contains("call void @llvm.assume(i1 "), "llvm.assume missing");
    assert!(ir.contains("add nuw i64"), "proven nuw on BasisPoints + 1 missing");
    assert!(ir.contains("add nsw i64"), "proven nsw on verified while step missing");
    assert!(ir.contains("!\"llvm.loop.vectorize.enable\", i1 true"), "verified while loop vectorize md missing");

    assert!(stats.assumes_emitted >= 6);
    assert!(stats.range_attrs_emitted >= 4);
    assert!(stats.deref_nonnull_params >= 2);
    assert!(stats.nofree_fns_detected >= 5);
    assert!(stats.nsw_nuw_ops >= 2);
    assert!(stats.struct_invariants_assumed >= 2);
    assert!(stats.callee_ensures_assumed >= 1);
    assert!(stats.refinements_assumed >= 2);
    assert!(stats.verified_while_loops >= 1);

    // 2. Negative soundness assertions:
    //    - Static method `BoundedCounter::make` MUST NOT get `nonnull` on `%self`!
    let make_line = ir
        .lines()
        .find(|l| l.contains("@dm_BoundedCounter__make("))
        .expect("make fn line");
    assert!(
        !make_line.contains("nonnull %self") && !make_line.contains("dereferenceable(16) align 8 %self"),
        "static method `make` must NOT mark %self nonnull/dereferenceable: {make_line}"
    );
    //    - Instance method `BoundedCounter::get_val` MUST get `nonnull dereferenceable(16) align 8 %self`!
    let get_val_line = ir
        .lines()
        .find(|l| l.contains("@dm_BoundedCounter__get_val("))
        .expect("get_val fn line");
    assert!(
        get_val_line.contains("nonnull dereferenceable(16) align 8 %self"),
        "instance method `get_val` should have nonnull dereferenceable(16) align 8 %self: {get_val_line}"
    );
    //    - Unverified `unverified_div_and_add` MUST NOT emit `@llvm.assume` or `range(` or `add nsw`!
    let unv_start = ir.find("@dm_fn_unverified_div_and_add(").expect("unv fn");
    let unv_end = ir[unv_start..].find("\n}\n").map(|o| unv_start + o).unwrap();
    let unv_ir = &ir[unv_start..unv_end];
    assert!(!unv_ir.contains("@llvm.assume"), "unverified fn must NOT emit assume:\n{unv_ir}");
    assert!(!unv_ir.contains("range("), "unverified fn must NOT emit range:\n{unv_ir}");
    assert!(!unv_ir.contains("add nsw") && !unv_ir.contains("add nuw"), "arbitrary user add must NOT emit nsw/nuw:\n{unv_ir}");

    // 3. Real LLVM 23 `opt` + `llc` native compilation & O0 vs O3 semantic equivalence!
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let bin_o0 = std::env::temp_dir().join(format!("dm_vopt_o0_{pid}_{seq}"));
    let bin_o3 = std::env::temp_dir().join(format!("dm_vopt_o3_{pid}_{seq}"));
    let opt_ll = std::env::temp_dir().join(format!("dm_vopt_o3_{pid}_{seq}.ll"));

    let opts_o0 = CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64);
    compile_to_native(&checked, &opts_o0, &rt_path, &bin_o0, None, None)
        .expect("O0 native compile ok");
    let o3_stats = compile_to_native_full(
        &checked,
        &opts_o3,
        &rt_path,
        &EmitTargets {
            output_path: &bin_o3,
            emit_llvm: Some(&opt_ll),
            emit_llvm_unopt: None,
            emit_bc: None,
            emit_asm: None,
        },
    )
    .expect("O3 verified native compile ok");

    let out_o0 = Command::new(&bin_o0).output().expect("run O0");
    let out_o3 = Command::new(&bin_o3).output().expect("run O3");
    let post_opt_ir = std::fs::read_to_string(&opt_ll).expect("read post-opt ll");
    let _ = std::fs::remove_file(&bin_o0);
    let _ = std::fs::remove_file(&bin_o3);
    let _ = std::fs::remove_file(&opt_ll);

    assert!(out_o0.status.success());
    assert!(out_o3.status.success());
    assert_eq!(out_o0.stdout, out_o3.stdout, "O0 and O3 verified outputs MUST match!");
    assert_eq!(
        String::from_utf8_lossy(&out_o3.stdout).trim(),
        "0\n0\n1\n25\n251\n4950\n5"
    );

    // 4. Proof of real LLVM 23 dead-branch elimination from struct invariants & callee ensures!
    assert!(
        !post_opt_ir.contains("999999"),
        "struct invariant on self should eliminate `return 999_999` in post-opt IR!"
    );
    assert!(
        !post_opt_ir.contains("888888"),
        "struct invariant on param should eliminate `return 888_888` in post-opt IR!"
    );
    assert!(
        !post_opt_ir.contains("777777"),
        "callee ensures / range attr should eliminate `return 777_777` in post-opt IR!"
    );
    assert!(
        o3_stats.ir_lines_after < o3_stats.ir_lines_before,
        "O3 LLVM optimization should reduce IR lines ({} -> {})",
        o3_stats.ir_lines_before,
        o3_stats.ir_lines_after
    );
}

#[test]
fn extern_spec_ensures_emits_range_and_callsite_assume_and_passes_llvm23_opt() {
    let dm_src = r#"
module ExternSpecOptTest

extern_spec("libc")
  def c_abs(x: Int32) -> res: Int32 as "abs"
ensures res >= 0_i32
  end
  def c_fd_op(fd: Int32) -> res: Int64 as "dm_fake_fd_op"
ensures res >= -1
  end
end

verified def use_abs(x: Int32) -> Int32
  r = trusted(reason: "pure libc abs") do
libc.c_abs(x)
  end
  if r < 0_i32
return 654_321_i32
  end
  r
end

def use_fd(fd: Int32) -> Int64
  r = trusted(reason: "extern fd op") do
libc.c_fd_op(fd)
  end
  if r < -1
return 543_210
  end
  r
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

    assert!(
        ir.contains("declare range(i32 0, -2147483648) i32 @abs(i32)"),
        "extern_spec `abs` should get return range attribute:\n{ir}"
    );
    assert!(
        ir.contains("declare range(i64 -1, -9223372036854775808) i64 @dm_fake_fd_op(i32)"),
        "extern_spec `dm_fake_fd_op` should get return range attribute:\n{ir}"
    );
    assert!(ir.contains("call void @llvm.assume(i1 "));
    assert!(stats.callee_ensures_assumed >= 2);
    assert!(stats.range_attrs_emitted >= 2);

    // Pipe through real LLVM 23 `opt -passes=default<O3>` to confirm 100% IR validity
    // AND prove both dead branches (`654321` and `543210`) are eliminated!
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let raw_ll = std::env::temp_dir().join(format!("dm_ext_opt_{pid}_{seq}.ll"));
    std::fs::write(&raw_ll, &ir).unwrap();
    let opt_out = Command::new("opt")
        .args(["-passes=default<O3>", "-S", raw_ll.to_str().unwrap(), "-o", "-"])
        .output()
        .expect("run llvm 23 opt");
    let _ = std::fs::remove_file(&raw_ll);
    assert!(
        opt_out.status.success(),
        "LLVM 23 opt failed:\n{}",
        String::from_utf8_lossy(&opt_out.stderr)
    );
    let opt_ir = String::from_utf8_lossy(&opt_out.stdout);
    assert!(!opt_ir.contains("654321"), "dead branch from extern_spec abs ensures must be eliminated:\n{opt_ir}");
    assert!(!opt_ir.contains("543210"), "dead branch from extern_spec fd ensures must be eliminated:\n{opt_ir}");
}

#[test]
fn regression_soundness_all_five_ub_guards_and_shared_extern_symbol() {
    let dm_src = r#"
module SoundnessRegressionAll5

type BasisPoints = UInt64 where self <= 10_000

struct Boxed
  x: Int64
end

impl Boxed
  def panic_now -> Int64
assert(false)
0
  end
end

enum Color = Red | Green | Blue

impl Color
  def is_red? -> Bool
self == Color::Red
  end
end

extern_spec("libA")
  def shared_bounded(x: Int64) -> res: Int64 as "dm_shared_c_sym"
ensures res >= 0
  end
end

extern_spec("libB")
  def shared_unbounded(x: Int64) -> Int64 as "dm_shared_c_sym"
end

# UB #1: paren-free 0-arg method calls (`o.unwrap`, `s.panic_now`) MUST NOT enter `@llvm.assume`!
verified def ub1_opt_unwrap(o: Option[Int64]) -> Int64
  requires o.unwrap > 0
  1
end

verified def ub1_method_call(s: Boxed) -> Int64
  requires s.panic_now > 0
  s.x
end

# Positive control for UB #1: real struct field `s.x` & array `arr.len` STILL emit `@llvm.assume`!
verified def ub1_safe_field_and_len(s: Boxed, arr: Array[Int64]) -> Int64
  requires s.x > 0 && arr.len > 0
  s.x
end

# UB #2: `while idx < end` with width mismatch, signedness mismatch, or float end MUST NOT emit `nsw`/`nuw`!
def ub2_width_mismatch(n: Int64) -> UInt8
  i: UInt8 = 0_u8
  while i < n
i += 1_u8
break
  end
  i
end

def ub2_signedness_mismatch(e: UInt64) -> Int64
  i: Int64 = 9223372036854775807
  while i < e
i += 1
break
  end
  i
end

def ub2_float_end -> Int64
  i: Int64 = 9223372036854775807
  while i.to_f64 < 1.0e20
i += 1
break
  end
  i
end

# UB #3: parameter swap, pattern shadow, and TypedLet shadow MUST NOT inherit `BasisPoints` `nuw`!
verified total def ub3_multi_swap(bps: BasisPoints, big: UInt64) -> UInt64
  bps, big = big, bps
  bps + 1_u64
end

verified def ub3_match_shadow(bps: BasisPoints, o: Option[UInt64]) -> UInt64
  match o
when Some(bps)
  bps + 1_u64
when None
  0_u64
  end
end

verified def ub3_typed_let_shadow(bps: BasisPoints, big: UInt64) -> UInt64
  bps: UInt64 = big
  bps + 1_u64
end

# UB #5: generic `take x: T` instantiated with droppable `String` MUST NOT get `nofree` / `memory(none)`!
def ub5_drop_it[T](take x: T) -> Int64
  42
end

def ub5_caller -> Int64
  s = "hello_heap_string_long_enough_to_alloc_on_heap_1234567890".to_string
  ub5_drop_it(take s)
end

def main -> Int64
  c = Color::Red
  assert(c.is_red?)
  b = Boxed.new(x: 7)
  assert(ub1_opt_unwrap(None) == 1)
  assert(ub1_method_call(b) == 7)
  arr = [10, 20]
  assert(ub1_safe_field_and_len(b, arr) == 7)
  assert(ub2_width_mismatch(256) == 1_u8)
  _s = ub2_signedness_mismatch(10_000_000_000_000_000_000_u64)
  _f = ub2_float_end
  assert(ub3_multi_swap(10_u64, 18446744073709551615_u64) == 0_u64)
  assert(ub3_match_shadow(10_u64, Some(18446744073709551615_u64)) == 0_u64)
  assert(ub3_typed_let_shadow(10_u64, 18446744073709551615_u64) == 0_u64)
  assert(ub5_caller == 42)
  puts "ALL_5_UB_REGRESSIONS_OK"
  0
end
"#;
    let checked = check_str(dm_src).expect("typecheck ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

    let extract_fn = |sym: &str| -> String {
        let start = ir
            .find(&format!("@{sym}("))
            .unwrap_or_else(|| panic!("missing function @{sym} in IR"));
        let line_start = ir[..start].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let end = ir[start..]
            .find("\n}\n")
            .map(|o| start + o + 3)
            .unwrap_or(ir.len());
        ir[line_start..end].to_string()
    };

    // UB #1 checks
    let f_opt = extract_fn("dm_fn_ub1_opt_unwrap");
    assert!(!f_opt.contains("@llvm.assume"), "o.unwrap MUST NOT emit assume:\n{f_opt}");
    assert!(!f_opt.contains("contract_fail"), "o.unwrap MUST NOT trap in entry:\n{f_opt}");

    let f_meth = extract_fn("dm_fn_ub1_method_call");
    assert!(!f_meth.contains("@llvm.assume"), "s.panic_now MUST NOT emit assume:\n{f_meth}");
    assert!(!f_meth.contains("dm_Boxed__panic_now"), "s.panic_now MUST NOT be called in entry:\n{f_meth}");

    let f_safe = extract_fn("dm_fn_ub1_safe_field_and_len");
    assert!(
        f_safe.matches("call void @llvm.assume(i1 ").count() >= 2,
        "safe s.x > 0 && arr.len > 0 MUST emit >= 2 assumes:\n{f_safe}"
    );
    assert!(
        f_safe.contains("call void @llvm.assume(i1 true) [\"align\"("),
        "verified arr.len > 0 should emit assume operand bundles:\n{f_safe}"
    );

    // UB #2 checks
    for sym in ["dm_fn_ub2_width_mismatch", "dm_fn_ub2_signedness_mismatch", "dm_fn_ub2_float_end"] {
        let fn_ir = extract_fn(sym);
        assert!(
            !fn_ir.contains("add nsw") && !fn_ir.contains("add nuw"),
            "mismatched while loop `{sym}` MUST NOT emit nsw/nuw:\n{fn_ir}"
        );
    }

    // UB #3 checks
    for sym in ["dm_fn_ub3_multi_swap", "dm_fn_ub3_match_shadow", "dm_fn_ub3_typed_let_shadow"] {
        let fn_ir = extract_fn(sym);
        assert!(
            !fn_ir.contains("add nsw") && !fn_ir.contains("add nuw"),
            "mutated/shadowed BasisPoints `{sym}` MUST NOT emit nsw/nuw:\n{fn_ir}"
        );
    }

    // UB #4 check: 4-byte Enum `Color` must NOT get `dereferenceable(8) align 1`!
    let f_color = extract_fn("dm_Color__is_red_q");
    let color_sig = f_color.lines().next().unwrap();
    assert!(
        color_sig.contains("dereferenceable(4) align 4 %self"),
        "4-byte Enum Color::is_red? must have dereferenceable(4) align 4 %self, got:\n{color_sig}"
    );
    assert!(
        !color_sig.contains("dereferenceable(8)"),
        "4-byte Enum must NEVER get dereferenceable(8):\n{color_sig}"
    );

    // UB #5 check: monomorphized `ub5_drop_it[String]` drops String -> MUST NOT get `nofree`/`memory(none)`!
    let mono_sym = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("@dm_fn_ub5_drop_it"))
        .expect("monomorphized ub5_drop_it");
    assert!(
        !mono_sym.contains("nofree")
            && !mono_sym.contains("memory(none)")
            && !mono_sym.contains("nosync"),
        "monomorphized generic dropping String MUST NOT have nofree/memory(none)/nosync:\n{mono_sym}"
    );
    let caller_sig = extract_fn("dm_fn_ub5_caller");
    let caller_line = caller_sig.lines().next().unwrap();
    assert!(
        !caller_line.contains("nofree") && !caller_line.contains("memory(none)"),
        "caller of generic drop_it MUST NOT have nofree/memory(none):\n{caller_line}"
    );

    // Safeguard #6 check: shared `dm_shared_c_sym` must NOT get `range(...)` on `declare`!
    let ext_decl = ir
        .lines()
        .find(|l| l.starts_with("declare ") && l.contains("@dm_shared_c_sym("))
        .expect("shared extern decl");
    assert!(
        !ext_decl.contains("range("),
        "conflicting extern_spec aliases on same C symbol must NOT emit range on declare:\n{ext_decl}"
    );

    // Execute natively at -O3 with full LLVM 23 optimization (including `ub1_opt_unwrap(None)`,
    // `ub1_method_call`, wrapping `UInt64::MAX + 1 == 0`, `Color::Red.is_red?`, and String drop)!
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let bin = std::env::temp_dir().join(format!("dm_ub5_reg_{pid}_{seq}"));
    compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
        .expect("O3 native compile of all-5-UB regression test must succeed");
    let out = Command::new(&bin).output().expect("run binary");
    let _ = std::fs::remove_file(&bin);
    assert!(
        out.status.success(),
        "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "ALL_5_UB_REGRESSIONS_OK"
    );
}

#[test]
fn regression_mod_const_shortcircuit_option_narrowing_and_const_match_native() {
    use demantoid_typeck::load_and_check;

    let mod_src = r#"
module TestConstsMod

pub const POLLIN: Int32 = 1_i32
pub const POLLOUT: Int32 = 2_i32
pub const POLLERR: Int32 = 4_i32
pub const POLLHUP: Int32 = 8_i32
pub const BIG_U64: UInt64 = 0xCAFEBABE_12345678_u64
pub const ENABLED: Bool = true
pub const MAGIC_I64: Int64 = 777
"#;
    let main_src = r#"
module MainBugRegressions

import tc

const COMBINED_POLL: Int32 = tc.POLLIN | tc.POLLOUT
const EXIT_IO: UInt32 = 2_u32
const EXIT_HLT: UInt32 = 5_u32
const EXIT_MMIO: UInt32 = 6_u32
const low_first: Int64 = 11
const low_second: Int64 = 22

def test_or_narrow_u64(opt: Option[UInt64], x: UInt64) -> Int64
  if opt == nil || x - opt > 5_u64
1
  else
# In else branch, opt is narrowed to UInt64
(x - opt).to_int
  end
end

def test_or_none_pred(opt: Option[Int64]) -> Int64
  if opt.none? || opt > 5
100
  else
opt + 1
  end
end

def test_and_narrow_i64(opt: Option[Int64]) -> Int64
  if opt != nil && opt > 5
opt * 2
  else
-1
  end
end

def test_chained_narrow(a: Option[UInt64], b: Option[UInt64]) -> UInt64
  if a == nil || b == nil || a + b > 20_u64
0_u64
  else
a + b
  end
end

def test_chained_and(a: Option[Int64], b: Option[Int64]) -> Int64
  if a != nil && b != nil && a + b > 10
a + b
  else
-1
  end
end

def test_postfix_guards(a: Option[Int64], b: Option[Int64]) -> Int64
  return -1 if a == nil || b == nil
  a + b
end

def test_taken_guard(opt: Option[Int64]) -> Int64
  return opt + 10 if opt != nil
  0
end

def dispatch_exit(code: UInt32) -> Int64
  match code
  when EXIT_IO
101
  when EXIT_HLT, EXIT_MMIO
202
  when _
999
  end
end

def dispatch_low(v: Int64) -> Int64
  match v
  when low_first
1
  when low_second
2
  when _
3
  end
end

def dispatch_mod(ev: Int32) -> Int64
  match ev
  when tc.POLLIN
10
  when tc.POLLOUT, tc.POLLERR
20
  when tc.POLLHUP
30
  when _
40
  end
end

def dispatch_nested_opt(o: Option[UInt32]) -> Int64
  match o
  when Some(EXIT_IO)
1
  when Some(EXIT_HLT)
2
  when Some(v)
v.to_u64.to_int
  when None
0
  end
end

def main
  # Bug 1: module-qualified pub consts must emit exact values (not 0)
  assert tc.POLLIN == 1_i32
  assert tc.POLLOUT == 2_i32
  assert tc.POLLERR == 4_i32
  assert tc.POLLHUP == 8_i32
  assert tc.BIG_U64 == 0xCAFEBABE_12345678_u64
  assert tc.ENABLED == true
  assert tc.MAGIC_I64 == 777
  assert COMBINED_POLL == 3_i32

  # Bug 2: Option[T] short-circuit narrowing in || and &&
  assert test_or_narrow_u64(None, 10_u64) == 1
  assert test_or_narrow_u64(Some(2_u64), 10_u64) == 1
  assert test_or_narrow_u64(Some(7_u64), 10_u64) == 3

  assert test_or_none_pred(None) == 100
  assert test_or_none_pred(Some(9)) == 100
  assert test_or_none_pred(Some(4)) == 5

  assert test_and_narrow_i64(None) == -1
  assert test_and_narrow_i64(Some(3)) == -1
  assert test_and_narrow_i64(Some(8)) == 16

  assert test_chained_narrow(None, Some(5_u64)) == 0_u64
  assert test_chained_narrow(Some(5_u64), None) == 0_u64
  assert test_chained_narrow(Some(15_u64), Some(10_u64)) == 0_u64
  assert test_chained_narrow(Some(7_u64), Some(8_u64)) == 15_u64

  assert test_chained_and(None, Some(9)) == -1
  assert test_chained_and(Some(3), Some(4)) == -1
  assert test_chained_and(Some(6), Some(7)) == 13

  assert test_postfix_guards(None, Some(5)) == -1
  assert test_postfix_guards(Some(5), None) == -1
  assert test_postfix_guards(Some(5), Some(6)) == 11

  assert test_taken_guard(None) == 0
  assert test_taken_guard(Some(5)) == 15

  # Bug 3: match when CONST_NAME (uppercase, lowercase, Or-pattern, mod.CONST, nested Some(CONST))
  assert dispatch_exit(2_u32) == 101
  assert dispatch_exit(5_u32) == 202
  assert dispatch_exit(6_u32) == 202
  assert dispatch_exit(0_u32) == 999
  assert dispatch_exit(99_u32) == 999

  assert dispatch_low(11) == 1
  assert dispatch_low(22) == 2
  assert dispatch_low(33) == 3

  assert dispatch_mod(1_i32) == 10
  assert dispatch_mod(2_i32) == 20
  assert dispatch_mod(4_i32) == 20
  assert dispatch_mod(8_i32) == 30
  assert dispatch_mod(16_i32) == 40

  assert dispatch_nested_opt(Some(2_u32)) == 1
  assert dispatch_nested_opt(Some(5_u32)) == 2
  assert dispatch_nested_opt(Some(42_u32)) == 42
  assert dispatch_nested_opt(None) == 0

  puts("BUGS_1_2_3_ALL_PASS")
end
"#;
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("dm_bugs123_dir_{pid}_{seq}"));
    std::fs::create_dir_all(&dir).expect("mkdir");
    let mod_file = dir.join("tc.dm");
    let main_file = dir.join("main.dm");
    std::fs::write(&mod_file, mod_src).expect("write mod_src");
    std::fs::write(&main_file, main_src).expect("write main_src");
    let checked = load_and_check(&main_file, None).expect("load_and_check should succeed");

    let opts = CodegenOptions {
        opt_level: OptLevel::O2,
        ..CodegenOptions::default()
    };
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin = dir.join("bugs123_bin");
    compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
        .expect("native compile of Bugs 1-3 regression test must succeed");
    let out = Command::new(&bin).output().expect("run binary");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        out.status.success(),
        "binary exited with {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "BUGS_1_2_3_ALL_PASS"
    );
}

#[test]
fn regression_mvs_borrowed_indexed_field_and_unwrap_zero_double_free() {
    let dm_src = r##"
module MvsBorrowedDropRegression

struct DropToken
  id: Int64
end

impl Drop for DropToken
  def drop!
puts "tok_drop:#{@id}"
  end
end

struct InnerQueue
  vector: UInt16
  tok: DropToken
end

struct Transport
  queues: Array[InnerQueue]
  label: String
end

struct Device
  transport: Transport
  extra: Option[Transport]
end

struct Vmm
  devices: Array[Device]
  opt_dev: Option[Device]
end

impl Vmm
  def create -> Vmm
q0 = Array[InnerQueue].new
q0.push!(InnerQueue.new(vector: 7_u16, tok: DropToken.new(id: 1)))
q0.push!(InnerQueue.new(vector: 9_u16, tok: DropToken.new(id: 2)))
t0 = Transport.new(
  queues: q0,
  label: "heap_allocated_transport_label_exceeding_sso_24_bytes_0"
)
qe = Array[InnerQueue].new
qe.push!(InnerQueue.new(vector: 13_u16, tok: DropToken.new(id: 3)))
te = Transport.new(
  queues: qe,
  label: "heap_allocated_extra_transport_label_exceeding_sso_24_bytes"
)
devs = Array[Device].new
devs.push!(Device.new(transport: t0, extra: Some(te)))

qo = Array[InnerQueue].new
qo.push!(InnerQueue.new(vector: 21_u16, tok: DropToken.new(id: 4)))
to = Transport.new(
  queues: qo,
  label: "heap_allocated_opt_dev_transport_label_exceeding_sso_24b"
)
od = Device.new(transport: to, extra: None)
Vmm.new(devices: devs, opt_dev: Some(od))
  end

  # Exact #37/#38 pattern: binding `@devices[didx].transport.queues` into a local!
  def read_queue_vector(didx: Size, qi: Size) -> UInt16
qs = @devices[didx].transport.queues
assert(qs.size == 2_u64)
qs[qi].vector
  end

  # Binding `@devices[didx]` (struct owning Arrays & heap Strings) into a local!
  def read_device_label_size(didx: Size) -> Size
dev = @devices[didx]
lbl = dev.transport.label
lbl.size
  end

  # Binding `or return` on a borrowed `@opt_dev` and nested `@devices[didx].extra`!
  def read_opt_vectors(didx: Size) -> UInt16
d = @opt_dev or return 0_u16
q1 = d.transport.queues
q2 = (@devices[didx].extra or return 0_u16).queues
q3 = (@opt_dev or return 0_u16).transport.queues
q4 = @devices.first.transport.queues
q1[0].vector + q2[0].vector + q3[0].vector + q4[0].vector
  end
end

def run_test
  v = Vmm.create
  # Call each helper multiple times: if any local binding double-freed the container's
  # heap buffers, subsequent reads or scope-exit Drop would UAF / crash with tcache double free!
  i = 0
  while i < 5
assert(v.read_queue_vector(0_u64, 0_u64) == 7_u16)
assert(v.read_queue_vector(0_u64, 1_u64) == 9_u16)
assert(v.read_device_label_size(0_u64) > 24_u64)
assert(v.read_opt_vectors(0_u64) == 62_u16)
i += 1
  end
  # Also verify owned Option `or return` STILL drops exactly once!
  owned_opt: Option[DropToken] = Some(DropToken.new(id: 99))
  u = owned_opt or return
  assert(u.id == 99)
  puts "before_vmm_drop"
end

def main
  run_test
  puts "AFTER_VMM_DROP_OK"
end
"##;
    let checked = check_str(dm_src).expect("typecheck MVS borrowed drop regression");
    let opts = CodegenOptions {
        opt_level: OptLevel::O2,
        ..CodegenOptions::default()
    };
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let pid = std::process::id();
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let bin = std::env::temp_dir().join(format!("dm_mvs_borrow_drop_{pid}_{seq}"));
    compile_to_native(&checked, &opts, &rt_path, &bin, None, None)
        .expect("compile MVS borrowed drop regression");
    let out = Command::new(&bin).output().expect("run MVS borrowed drop binary");
    let _ = std::fs::remove_file(&bin);
    assert!(
        out.status.success(),
        "binary crashed/failed with {:?}\nstdout:\n{}\nstderr:\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    // Token 99 drops once on scope exit, tokens 1..4 drop EXACTLY ONCE (never during helper calls!)
    assert_eq!(
        lines.iter().filter(|&&l| l == "tok_drop:1").count(),
        1,
        "tok 1 must drop exactly once:\n{stdout}"
    );
    assert_eq!(
        lines.iter().filter(|&&l| l == "tok_drop:2").count(),
        1,
        "tok 2 must drop exactly once:\n{stdout}"
    );
    assert_eq!(
        lines.iter().filter(|&&l| l == "tok_drop:3").count(),
        1,
        "tok 3 must drop exactly once:\n{stdout}"
    );
    assert_eq!(
        lines.iter().filter(|&&l| l == "tok_drop:4").count(),
        1,
        "tok 4 must drop exactly once:\n{stdout}"
    );
    assert_eq!(
        lines.iter().filter(|&&l| l == "tok_drop:99").count(),
        1,
        "owned unwrapped tok 99 must drop exactly once:\n{stdout}"
    );
    assert_eq!(
        lines.first().copied(),
        Some("before_vmm_drop"),
        "no token should drop before run_test exits:\n{stdout}"
    );
    assert_eq!(
        lines.last().copied(),
        Some("AFTER_VMM_DROP_OK"),
        "clean exit expected:\n{stdout}"
    );
}

