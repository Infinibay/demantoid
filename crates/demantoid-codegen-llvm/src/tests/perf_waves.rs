use super::*;
use demantoid_typeck::check_str;

#[test]
fn perf_p0_to_p4_array_inline_gep_push_lit_and_shl_no_double_eval() {
    let src = r##"
module PerfP0P4

def next_idx(mut counter: Int64) -> Int64
  v = counter
  counter += 1
  v
end

def main -> Int64
  arr = [10, 20, 30, 40]
  arr.push!(50)
  arr.push!(60)
  # Ensure `<<` on non-String indexed expressions does not double-evaluate `next_idx`
  mut c = 0
  shifted = arr[next_idx(mut c)] << 2
  assert(c == 1)
  assert(shifted == 40)
  # Self-aliasing push (triggers grow when cap is reached)
  arr.push!(arr[0])
  assert(arr.len == 7)
  assert(arr[6] == 10)
  puts "#{c}|#{shifted}|#{arr.len}|#{arr[6]}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir ok");
    // P0: inline bounds-checked GEP + dm_rt_array_oob_abort + !prof
    assert!(ir.contains("call void @dm_rt_array_oob_abort("));
    assert!(ir.contains("!\"branch_weights\", i32 2000, i32 1"));
    // P1: captures(none) on DmArray runtime decls + TBAA metadata
    assert!(ir.contains("declare void @dm_rt_array_with_capacity(ptr captures(none), i64, i64) #10"));
    assert!(ir.contains("declare void @dm_array_push(ptr captures(none), ptr readonly captures(none)) #12"));
    assert!(ir.contains("!\"dm_array_hdr\""));
    assert!(ir.contains("!\"dm_scalar\""));
    // P3: inline push! fast/slow path
    assert!(ir.contains("arr_push_fast"));
    assert!(ir.contains("arr_push_slow"));

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, "1|40|7|10");
    assert_eq!(out_o3, "1|40|7|10");
}

#[test]
fn perf_wave2_array_with_capacity_assumes_bounds_elim_and_oob_abort() {
    let src = r##"
module PerfWave2ArrayAssumes

struct Pair
  a: Int32
  b: Int32
end

def sum_masked(tbl: Array[UInt8], n: Int64) -> Int64
  mut acc = 0
  mut i = 0
  while i < n
acc += tbl[i & 63].to_i64
i += 1
  end
  acc
end

def main -> Int64
  # 1. Pre-sized table: with_capacity(64) + 64 push! -> constant len 64 -> 0 bounds checks in sum_masked!
  mut tbl = Array[UInt8].with_capacity(64_u64)
  mut i = 0
  while i < 64
tbl.push!(i.to_u8)
i += 1
  end
  s = sum_masked(tbl, 128)

  # 2. Array.new + Array.with_capacity(0) edge cases still grow cleanly
  mut empty_new = Array[Int64].new
  empty_new.push!(42)
  mut zero_cap = Array[Int64].with_capacity(0_u64)
  zero_cap.push!(99)

  # 3. Small struct (8B) direct-store push! fast path
  mut pairs = Array[Pair].with_capacity(4_u64)
  pairs.push!(Pair.new(a: 3_i32, b: 7_i32))
  pairs.push!(Pair.new(a: 11_i32, b: 19_i32))
  p_sum = pairs[0].a.to_i64 + pairs[0].b.to_i64 + pairs[1].a.to_i64 + pairs[1].b.to_i64

  puts "#{s}|#{empty_new[0]}|#{zero_cap[0]}|#{p_sum}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir ok");
    // Postcondition assumes emitted for with_capacity & new at O3
    assert!(ir.contains("call void @llvm.assume(i1 "));
    assert!(ir.contains("icmp uge i64 "));
    // Non-negative range metadata on DmArray.len loads
    assert!(ir.contains("!{i64 0, i64 -9223372036854775808}"));
    // Small struct direct-store fast path (load/store %struct.Pair instead of memcpy)
    assert!(ir.contains("load %struct.Pair, ptr "));
    assert!(ir.contains("store %struct.Pair "));

    // Verify LLVM -O3 eliminates all bounds checks in main/sum_masked for `tbl[i & 63]`
    let pid = std::process::id();
    let ll_in = std::env::temp_dir().join(format!("dm_wave2_in_{pid}.ll"));
    let ll_opt = std::env::temp_dir().join(format!("dm_wave2_opt_{pid}.ll"));
    std::fs::write(&ll_in, &ir).expect("write ll_in");
    let opt_status = std::process::Command::new("opt")
        .args(["-O3", "-S", ll_in.to_str().unwrap(), "-o", ll_opt.to_str().unwrap()])
        .status()
        .expect("run opt");
    assert!(opt_status.success(), "opt -O3 failed");
    let opt_ir = std::fs::read_to_string(&ll_opt).expect("read opt_ir");
    let _ = std::fs::remove_file(&ll_in);
    let _ = std::fs::remove_file(&ll_opt);
    let main_ir = opt_ir
        .split("define ")
        .find(|s| s.contains("@main("))
        .expect("main define in opt_ir");
    assert!(
        !main_ir.contains("call void @dm_rt_array_oob_abort("),
        "O3 should eliminate all bounds checks in main for pre-sized arrays:\n{main_ir}"
    );

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    // sum(0..64) * 2 = 2016 * 2 = 4032; 3+7+11+19 = 40
    assert_eq!(out_o0, "4032|42|99|40");
    assert_eq!(out_o3, "4032|42|99|40");

    // Real OOB on pre-sized array MUST still abort at -O3!
    let oob_src = r##"
module PerfWave2Oob
def main -> Int64
  mut arr = Array[Int64].with_capacity(64_u64)
  mut i = 0
  while i < 10
arr.push!(i)
i += 1
  end
  # len is 10, cap is 64: index 10 MUST abort even though cap == 64!
  v = arr[10]
  puts "#{v}"
  0
end
"##;
    let checked_oob = check_str(oob_src).expect("typecheck oob ok");
    let oob_bin = std::env::temp_dir().join(format!("dm_wave2_oob_{pid}"));
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    let oob_opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    compile_to_native(&checked_oob, &oob_opts, &rt_path, &oob_bin, None, None)
        .expect("compile oob ok");
    let oob_run = std::process::Command::new(&oob_bin)
        .output()
        .expect("run oob bin");
    let _ = std::fs::remove_file(&oob_bin);
    assert!(
        !oob_run.status.success(),
        "Real OOB access (idx=10, len=10, cap=64) MUST abort at -O3!"
    );
}

#[test]
fn perf_wave3_inline_str_index_array_enum_and_pop() {
    let src = r##"
module PerfWave3Inline

enum Color = Red | Green | Blue

enum ExprNode = Lit(Int64) | Add(Int32, Int32)

struct Entry
  dist: Int64
  node: Int64
end

def sum_str_bytes(s: StrView) -> Int64
  mut acc = 0
  mut i = 0
  while i < s.bytesize
acc += s[i].to_i64
i += 1
  end
  acc
end

def eval_node(arena: Array[ExprNode], idx: Int32) -> Int64
  match arena[idx.to_i64]
when ExprNode::Lit(v) then v
when ExprNode::Add(l, r) then eval_node(arena, l) + eval_node(arena, r)
  end
end

def main -> Int64
  # 1. Inline StrView[i]
  sv_sum = sum_str_bytes("ABCD")

  # 2. Inline Array[Enum] + Array[PayloadEnum] checked GEP
  mut colors = Array[Color].with_capacity(3_u64)
  colors.push!(Color::Red)
  colors.push!(Color::Green)
  colors.push!(Color::Blue)
  c_val = match colors[2]
when Color::Red then 1
when Color::Green then 2
when Color::Blue then 3
  end

  mut arena = Array[ExprNode].with_capacity(4_u64)
  arena.push!(ExprNode::Lit(10))
  arena.push!(ExprNode::Lit(32))
  arena.push!(ExprNode::Add(0_i32, 1_i32))
  e_val = eval_node(arena, 2_i32)

  # 3. Inline Array.pop! on both scalar and aggregate (with immediate push! after pop!)
  mut nums = Array[Int64].with_capacity(4_u64)
  nums.push!(7)
  nums.push!(13)
  p1 = nums.pop!
  nums.push!(99)
  p2 = nums.pop!

  mut heap = Array[Entry].with_capacity(4_u64)
  heap.push!(Entry.new(dist: 5, node: 1))
  heap.push!(Entry.new(dist: 20, node: 2))
  top = heap.pop!
  heap.push!(Entry.new(dist: 100, node: 9))
  # `top` must still hold (20, 2) even after `heap.push!` overwrote slot 1!
  h_sum = top.dist + top.node + heap[1].dist

  puts "#{sv_sum}|#{c_val}|#{e_val}|#{p1}|#{p2}|#{h_sum}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave3 ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave3 ok");

    // 1. Inline StrView[i]: no call to @dm_rt_str_byte_at
    assert!(
        !ir.contains("call i8 @dm_rt_str_byte_at("),
        "StrView[i] should be inlined instead of calling @dm_rt_str_byte_at"
    );
    assert!(ir.contains("str_ok") && ir.contains("str_oob"));

    // 2. Inline Array[Enum] & Array[PayloadEnum]: no call to @dm_array_get_ptr
    assert!(
        !ir.contains("call ptr @dm_array_get_ptr("),
        "Array[Enum]/Array[PayloadEnum] should use inline checked GEP"
    );
    assert!(ir.contains("getelementptr inbounds nuw %enum.ExprNode, ptr "));

    // 3. Inline Array.pop!: no call to @dm_array_pop
    assert!(
        !ir.contains("call i1 @dm_array_pop("),
        "Array.pop! should be inlined for direct-GEP element types"
    );
    assert!(ir.contains("pop_ok") && ir.contains("pop_empty"));

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    // "ABCD" = 65+66+67+68 = 266; c_val=3; e_val=42; p1=13; p2=99; h_sum=20+2+100=122
    assert_eq!(out_o0, "266|3|42|13|99|122");
    assert_eq!(out_o3, "266|3|42|13|99|122");

    // 4. Empty Array.pop! MUST still trap at -O3!
    let empty_pop_src = r##"
module PerfWave3EmptyPop
def main -> Int64
  mut a = Array[Int64].with_capacity(4_u64)
  v = a.pop!
  puts "#{v}"
  0
end
"##;
    let checked_ep = check_str(empty_pop_src).expect("typecheck empty pop ok");
    let pid = std::process::id();
    let ep_bin = std::env::temp_dir().join(format!("dm_wave3_empty_pop_{pid}"));
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    compile_to_native(
        &checked_ep,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
        &rt_path,
        &ep_bin,
        None,
        None,
    )
    .expect("compile empty pop ok");
    let ep_run = std::process::Command::new(&ep_bin)
        .output()
        .expect("run empty pop bin");
    let _ = std::fs::remove_file(&ep_bin);
    assert!(
        !ep_run.status.success(),
        "pop! on empty array MUST trap at -O3!"
    );
}

#[test]
fn perf_wave4_inline_string_to_str_aligned_enum_and_noalias_readonly() {
    let src = r##"
module PerfWave4

enum Expr = Lit(Int64) | Triple(Int32, Int32, Int32)

def eval_expr(arena: Array[Expr], idx: Int32) -> Int64
  match arena[idx.to_i64]
when Expr::Lit(v)
  v
when Expr::Triple(a, b, c)
  eval_expr(arena, a) + eval_expr(arena, b) + eval_expr(arena, c)
  end
end

def main -> Int64
  # 1. Static literal String indexing + byte_len (inline string_from_static + string_to_str)
  stat = "DemantoidStaticStringLongerThan23Bytes!"
  mut s_sum = 0
  i = 0
  while i < stat.byte_len
s_sum += stat[i].to_i64
i += 1
  end

  # 2. SSO (short mutable) String + Heap (long mutable) String indexing
  mut sso = String.new
  sso << "hi!"
  mut heap = String.new
  heap << "0123456789abcdefghijklmnopqrstuvwxyz"
  sso_b = sso[0].to_i64 + sso[2].to_i64
  heap_b = heap[0].to_i64 + heap[35].to_i64

  # 3. Naturally-aligned PayloadEnum (16B total, align 8, Int64 at +8, Triple at +4)
  mut arena = Array[Expr].with_capacity(4_u64)
  arena.push!(Expr::Lit(1000000000000))
  arena.push!(Expr::Lit(234567))
  arena.push!(Expr::Lit(89))
  arena.push!(Expr::Triple(0_i32, 1_i32, 2_i32))
  ev = eval_expr(arena, 3_i32)

  puts "#{s_sum}|#{sso_b}|#{heap_b}|#{ev}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave4 ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave4 ok");

    // 1. Inline DmString -> DmStr & static literal init: zero runtime calls!
    assert!(
        !ir.contains("call void @dm_rt_string_as_str("),
        "string_to_str should be inlined instead of calling @dm_rt_string_as_str"
    );
    assert!(
        !ir.contains("call void @dm_rt_string_from_static("),
        "StringLit should be inlined instead of calling @dm_rt_string_from_static"
    );
    assert!(ir.contains("str_sso") && ir.contains("str_ext"));

    // 2. Recursive readonly function gets `fastcc` + `noalias readonly captures(none)` on borrowed Array param
    assert!(
        ir.contains("define internal fastcc noundef i64 @dm_fn_eval_expr(ptr noalias readonly captures(none) noundef nonnull dereferenceable(32) align 8 %arg_arena,"),
        "recursive readonly fn should get `fastcc` + `noalias readonly captures(none)` on borrowed Array param"
    );

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    // "hi!" -> 'h'(104)+'!'(33)=137; heap -> '0'(48)+'z'(122)=170; ev = 1000000234656
    assert_eq!(out_o0, out_o3);
    assert!(out_o3.ends_with("|137|170|1000000234656"), "got: {out_o3}");
}

#[test]
fn perf_wave5_native_switch_for_match_and_elsif_chains() {
    let src = r##"
module Wave5SwitchTest

enum Color = Red | Green | Blue | Yellow

enum Op = Add(Int64, Int64) | Sub(Int64, Int64) | Mul(Int64, Int64) | Neg(Int64)

def match_int(x: Int64) -> Int64
  match x
  when -1 then 100
  when 0, 1 then 10
  when 2 then 20
  when 3 then 30
  when _ then 999
  end
end

def match_color(c: Color) -> Int64
  match c
  when Color::Red then 1
  when Color::Green then 2
  when Color::Blue then 3
  when Color::Yellow then 4
  end
end

def eval_op(op: Op) -> Int64
  match op
  when Op::Add(a, b) then a + b
  when Op::Sub(a, b) then a - b
  when Op::Mul(a, b) then a * b
  when Op::Neg(a) then 0 - a
  end
end

def dispatch_bf(c: UInt8) -> Int64
  if c == 62_u8
1
  elsif c == 60_u8
2
  elsif c == 43_u8 || c == 45_u8
3
  elsif c == 91_u8
4
  else
0
  end
end

def main -> Int64
  a = match_int(-1) + match_int(0) + match_int(1) + match_int(2) + match_int(9)
  b = match_color(Color::Red) + match_color(Color::Blue) + match_color(Color::Yellow)
  c = eval_op(Op::Add(3, 4)) + eval_op(Op::Sub(10, 3)) + eval_op(Op::Mul(2, 5)) + eval_op(Op::Neg(4))
  d = dispatch_bf(62_u8) + dispatch_bf(60_u8) + dispatch_bf(43_u8) + dispatch_bf(45_u8) + dispatch_bf(91_u8) + dispatch_bf(0_u8)
  puts "#{a}|#{b}|#{c}|#{d}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave5 switch ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave5 switch ok");

    assert!(ir.contains("switch i64 "), "expected switch i64 for match_int");
    assert!(ir.contains("switch i32 "), "expected switch i32 for enums");
    assert!(ir.contains("switch i8 "), "expected switch i8 for dense if/elsif");

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, "1139|8|20|13");
    assert_eq!(out_o3, "1139|8|20|13");
}

#[test]
fn perf_wave5_llvm23_attrs_poison_flags_and_or_disjoint() {
    let src = r##"
module Wave5AttrsFlagsTest

struct Pair
  a: Int64
  b: Int64
end

impl Pair
  def sum -> Int64
self.a + self.b
  end
end

def make_pair(x: Int64, y: Int64) -> Pair
  Pair.new(a: x, b: y)
end

def bump_pair!(mut p: Pair)
  p.a = p.a + 1
  p.b = p.b + 2
end

def pack_hi_lo(hi: Int64, lo: Int64) -> Int64
  (hi << 16) | (lo & 65535)
end

def main -> Int64
  mut p = make_pair(10, 20)
  bump_pair!(mut p)
  s = p.sum
  packed = pack_hi_lo(5, 42)
  mut arr = Array[Int64].with_capacity(4_u64)
  arr.push!(p.a)
  arr.push!(p.b)
  n = arr.len
  puts "#{arr[0]}|#{arr[1]}|#{s}|#{packed}|#{n}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave5 attrs ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave5 attrs ok");

    assert!(ir.contains("define internal fastcc %struct.Pair @dm_fn_make_pair("));
    assert!(ir.contains("ptr noalias readonly captures(none) noundef nonnull dereferenceable(16) align 8 %self"));
    assert!(ir.contains("ptr noalias writable captures(none) noundef nonnull dereferenceable(16) align 8 %arg_p"));
    assert!(ir.contains("attributes #12 = { nounwind memory(argmem: readwrite, inaccessiblemem: readwrite) }"));
    assert!(ir.contains("declare void @dm_array_push(ptr captures(none), ptr readonly captures(none)) #12"));
    assert!(ir.contains("getelementptr inbounds nuw %struct.Pair,"));
    assert!(ir.contains("getelementptr inbounds nuw i64,"));
    assert!(ir.contains("or disjoint i64 "));

    // Verify `zext nneg` on 32-bit target size widening
    let ir_arm32 = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::Arm32),
    )
    .expect("ir arm32 ok");
    assert!(ir_arm32.contains("zext nneg i32 "));

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, "11|22|33|327722|2");
    assert_eq!(out_o3, "11|22|33|327722|2");
}

#[test]
fn perf_wave5_consecutive_bounds_check_coalescing_and_oob_soundness() {
    let src = r##"
module Wave5CoalesceTest

def load_u32_le(src: Array[UInt8], pos: Int64) -> UInt32
  src[pos].to_u32 |
(src[pos + 1].to_u32 << 8_u32) |
(src[pos + 2].to_u32 << 16_u32) |
(src[pos + 3].to_u32 << 24_u32)
end

def main -> Int64
  mut buf = Array[UInt8].with_capacity(8_u64)
  buf.push!(0x78_u8)
  buf.push!(0x56_u8)
  buf.push!(0x34_u8)
  buf.push!(0x12_u8)
  buf.push!(0xEF_u8)
  buf.push!(0xCD_u8)
  buf.push!(0xAB_u8)
  buf.push!(0x90_u8)
  v0 = load_u32_le(buf, 0)
  v1 = load_u32_le(buf, 4)
  puts "#{v0}|#{v1}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave5 coalesce ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave5 coalesce ok");

    // Extract `dm_fn_load_u32_le` body and verify 4 accesses coalesced into 1 OOB check
    let fn_start = ir
        .find("@dm_fn_load_u32_le(")
        .expect("dm_fn_load_u32_le present");
    let fn_end = ir[fn_start..].find("\n}\n").expect("fn end") + fn_start;
    let fn_ir = &ir[fn_start..fn_end];
    assert_eq!(
        fn_ir.matches("@dm_rt_array_oob_abort(").count(),
        1,
        "expected 4 consecutive array accesses to coalesce into 1 bounds check:\n{fn_ir}"
    );
    assert!(fn_ir.contains("arr_coal_ok"));
    assert!(fn_ir.contains("or disjoint i32 "));

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, "305419896|2427178479");
    assert_eq!(out_o3, "305419896|2427178479");

    // Soundness: real OOB on `arr[len - 1]` + `arr[len - 1 + 1]` MUST still abort at -O3!
    let oob_src = r##"
module Wave5CoalesceOobTest

def main -> Int64
  mut buf = Array[UInt8].with_capacity(4_u64)
  buf.push!(1_u8)
  buf.push!(2_u8)
  buf.push!(3_u8)
  buf.push!(4_u8)
  pos = 3
  v = buf[pos].to_u32 | (buf[pos + 1].to_u32 << 8_u32)
  puts "#{v}"
  0
end
"##;
    let checked_oob = check_str(oob_src).expect("typecheck oob ok");
    let oob_bin =
        std::env::temp_dir().join(format!("dm_wave5_oob_{}", std::process::id()));
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    let oob_opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    compile_to_native(&checked_oob, &oob_opts, &rt_path, &oob_bin, None, None)
        .expect("compile oob ok");
    let status = std::process::Command::new(&oob_bin)
        .output()
        .expect("run oob bin");
    let _ = std::fs::remove_file(&oob_bin);
    assert!(
        !status.status.success(),
        "coalesced OOB access at buf[len - 1 + 1] MUST abort!"
    );
}

#[test]
fn wave6_array_filled_and_extend_bytes() {
    let src = r##"
module Wave6ArrayFilledExtendTest

struct Pt
  x: Int64
  y: Int64
end

def main -> Int64
  # 1. Zero-initialized via calloc fast path
  z = Array[Int64].filled(8, 0)
  zf = Array[Float64].filled(4, 0.0)
  zb = Array[Bool].filled(4, false)

  # 2. 1-byte non-zero fill via llvm.memset
  ones = Array[UInt8].filled(5, 7_u8)

  # 3. General float + POD struct fill loops
  fs = Array[Float64].filled(3, 2.5)
  pts = Array[Pt].filled(3, Pt.new(x: 10, y: 20))

  # 4. extend_bytes! with StrView, String, empty, growth, and self-aliasing
  mut buf = Array[UInt8].with_capacity(2_u64)
  buf.extend_bytes!("")
  buf.extend_bytes!("AB")
  mut owned = String.new
  owned.push_str!("CD")
  buf.extend_bytes!(owned)
  buf.extend_bytes!(buf.as_bytes)

  z_sum = z[0] + z[7] + (if zb[3] then 1 else 0 end) + zf[0].to_i64
  b_sum = ones[0].to_i64 + ones[4].to_i64
  f_sum = (fs[0] + fs[2]).to_i64
  p_sum = pts[0].x + pts[2].y
  e_sum = buf.len.to_i64 * 1000 + buf[0].to_i64 + buf[3].to_i64 + buf[4].to_i64 + buf[7].to_i64
  puts "#{z_sum}|#{b_sum}|#{f_sum}|#{p_sum}|#{e_sum}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave6 filled/extend ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave6 filled/extend ok");

    assert!(
        ir.contains("declare void @dm_rt_array_filled_zero(ptr captures(none), i64, i64) #12"),
        "dm_rt_array_filled_zero decl with captures(none) and #12 missing"
    );
    assert!(
        ir.contains("declare void @dm_rt_array_extend_bytes(ptr captures(none), ptr readonly captures(none), i64) #12"),
        "dm_rt_array_extend_bytes decl with captures(none) and #12 missing"
    );
    assert!(ir.contains("call void @dm_rt_array_filled_zero("));
    assert!(ir.contains("call void @llvm.memset.p0.i64("));
    assert!(ir.contains("call void @dm_rt_array_extend_bytes("));
    assert!(ir.contains("call void @llvm.assume("));

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    // buf = "ABCDABCD" (len=8): buf[0]='A'(65), buf[3]='D'(68), buf[4]='A'(65), buf[7]='D'(68) -> 8000 + 266 = 8266
    assert_eq!(out_o0, "0|14|5|30|8266");
    assert_eq!(out_o3, "0|14|5|30|8266");
}

#[test]
fn wave6_preloop_bce_versioning_and_cmov() {
    let src = r##"
module Wave6PreloopBceTest

def mark_stride!(mut arr: Array[UInt8], start: Int64, limit: Int64, step: Int64)
  m = start
  while m <= limit
arr[m] = 0_u8
m += step
  end
end

def merge_two!(src: Array[Int64], mut dst: Array[Int64], mid: Int64, right: Int64)
  i = 0
  j = mid
  k = 0
  while i < mid && j < right
if src[i] <= src[j]
  dst[k] = src[i]
  i += 1
else
  dst[k] = src[j]
  j += 1
end
k += 1
  end
  while i < mid
dst[k] = src[i]
i += 1
k += 1
  end
  while j < right
dst[k] = src[j]
j += 1
k += 1
  end
end

def main -> Int64
  mut sieve = Array[UInt8].filled(20, 1_u8)
  mark_stride!(mut sieve, 4, 19, 2)
  mut cnt = 0
  i = 0
  while i < 20
cnt += sieve[i].to_i64
i += 1
  end

  mut src = Array[Int64].with_capacity(6_u64)
  src.push!(1)
  src.push!(4)
  src.push!(9)
  src.push!(2)
  src.push!(3)
  src.push!(8)
  mut dst = Array[Int64].filled(6, 0)
  merge_two!(src, mut dst, 3, 6)

  puts "#{cnt}|#{dst[0]},#{dst[1]},#{dst[2]},#{dst[3]},#{dst[4]},#{dst[5]}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave6 bce ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir wave6 bce ok");

    // Verify `mark_stride!` fast path has 0 OOB abort calls between `while_fast` and `while_slow`
    let ms_start = ir.find("@dm_fn_mark_stride_bang(").expect("mark_stride present");
    let ms_end = ir[ms_start..].find("\n}\n").expect("fn end") + ms_start;
    let ms_ir = &ir[ms_start..ms_end];
    let fast_pos = ms_ir
        .find("\nwhile_fast")
        .expect("mark_stride versioned fast path");
    let slow_pos = ms_ir
        .find("\nwhile_slow")
        .expect("mark_stride versioned slow path");
    let fast_section = &ms_ir[fast_pos..slow_pos];
    assert!(
        !fast_section.contains("@dm_rt_array_oob_abort("),
        "versioned fast loop in mark_stride! must have 0 OOB abort calls:\n{fast_section}"
    );

    // Verify `merge_two!` fast path has 0 OOB abort calls and emits !alias.scope / !noalias
    let mg_start = ir.find("@dm_fn_merge_two_bang(").expect("merge_two present");
    let mg_end = ir[mg_start..].find("\n}\n").expect("fn end") + mg_start;
    let mg_ir = &ir[mg_start..mg_end];
    let mg_fast = mg_ir
        .find("\nwhile_fast")
        .expect("merge_two versioned fast path");
    let mg_slow = mg_ir
        .find("\nwhile_slow")
        .expect("merge_two versioned slow path");
    let mg_fast_section = &mg_ir[mg_fast..mg_slow];
    assert!(
        !mg_fast_section.contains("@dm_rt_array_oob_abort("),
        "versioned fast merge loop must have 0 OOB abort calls:\n{mg_fast_section}"
    );
    assert!(
        mg_fast_section.contains("!alias.scope") && mg_fast_section.contains("!noalias"),
        "versioned fast merge loop should emit !alias.scope / !noalias:\n{mg_fast_section}"
    );

    // O0 == O3 correctness
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, "12|1,2,3,4,8,9");
    assert_eq!(out_o3, "12|1,2,3,4,8,9");

    // Soundness: real OOB triggers slow fallback and STILL ABORTS at -O3!
    let oob_src = r##"
module Wave6VersionedOobTest

def mark_stride!(mut arr: Array[UInt8], start: Int64, limit: Int64, step: Int64)
  m = start
  while m <= limit
arr[m] = 0_u8
m += step
  end
end

def main -> Int64
  mut a = Array[UInt8].filled(10, 1_u8)
  # limit == 10 is out of bounds for len == 10!
  mark_stride!(mut a, 2, 10, 2)
  puts "#{a[0]}"
  0
end
"##;
    let checked_oob = check_str(oob_src).expect("typecheck versioned oob ok");
    let oob_bin =
        std::env::temp_dir().join(format!("dm_wave6_ver_oob_{}", std::process::id()));
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    let oob_opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    compile_to_native(&checked_oob, &oob_opts, &rt_path, &oob_bin, None, None)
        .expect("compile versioned oob ok");
    let status = std::process::Command::new(&oob_bin)
        .output()
        .expect("run versioned oob bin");
    let _ = std::fs::remove_file(&oob_bin);
    assert!(
        !status.status.success(),
        "versioned loop OOB at limit == len MUST take slow path and abort!"
    );
}

#[test]
fn wave7_fastcc_rvo_and_small_pod_register_passing() {
    let src = r##"
module Wave7FastccRvoTest

struct Vec3
  x: Float64
  y: Float64
  z: Float64
end

struct Node
  left: Int32
  right: Int32
end

struct BigBody
  x: Float64
  y: Float64
  z: Float64
  vx: Float64
  vy: Float64
  vz: Float64
end

def add_vec3(a: Vec3, b: Vec3) -> Vec3
  Vec3.new(x: a.x + b.x, y: a.y + b.y, z: a.z + b.z)
end

def make_node(l: Int32, r: Int32) -> Node
  Node.new(left: l, right: r)
end

def make_big(v: Float64) -> BigBody
  BigBody.new(x: v, y: v + 1.0, z: v + 2.0, vx: v + 3.0, vy: v + 4.0, vz: v + 5.0)
end

def callback_add(a: Int64, b: Int64) -> Int64
  a + b
end

def apply_cb(f: Fn(Int64, Int64) -> Int64, x: Int64, y: Int64) -> Int64
  f(x, y)
end

def main -> Int64
  v = add_vec3(Vec3.new(x: 1.0, y: 2.0, z: 3.0), Vec3.new(x: 4.0, y: 5.0, z: 6.0))
  n = make_node(7_i32, 8_i32)
  b = make_big(1.0)
  cb_res = apply_cb(callback_add, 10, 20)
  total = (v.x + v.y + v.z + b.x + b.vz).to_i64 + n.left.to_i64 + n.right.to_i64 + cb_res
  puts "#{total}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave7 fastcc/rvo ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir ok");

    // 1. Small POD structs (Vec3 24B HFA, Node 8B) pass & return directly by value under fastcc
    assert!(
        ir.contains("define internal fastcc %struct.Vec3 @dm_fn_add_vec3(%struct.Vec3 %arg_a, %struct.Vec3 %arg_b)"),
        "Vec3 should pass & return by value in registers under fastcc:\n{ir}"
    );
    assert!(
        ir.contains("call fastcc %struct.Vec3 @dm_fn_add_vec3("),
        "call site should emit call fastcc %struct.Vec3"
    );
    assert!(
        ir.contains("define internal fastcc %struct.Node @dm_fn_make_node("),
        "Node should return by value under fastcc"
    );

    // 2. Large struct (BigBody 48B) uses direct RVO into %_ret with ZERO llvm.memcpy!
    let big_ir = ir
        .split("define ")
        .find(|s| s.contains("@dm_fn_make_big("))
        .expect("make_big define");
    assert!(
        big_ir.starts_with("internal fastcc void @dm_fn_make_big("),
        "make_big should be internal fastcc sret:\n{big_ir}"
    );
    assert!(
        !big_ir.contains("llvm.memcpy"),
        "direct RVO into %_ret MUST eliminate llvm.memcpy in make_big:\n{big_ir}"
    );

    // 3. Negative checks: main and address-taken callback_add MUST stay ccc (NO fastcc)!
    assert!(ir.contains("define i32 @main(i32 %argc, ptr %argv) #0 {"));
    assert!(
        !ir.contains("fastcc noundef i64 @dm_fn_main("),
        "dm_fn_main must NOT be fastcc"
    );
    let cb_def = ir
        .lines()
        .find(|l| l.starts_with("define ") && l.contains("@dm_fn_callback_add("))
        .expect("callback_add define");
    assert!(
        !cb_def.contains("fastcc"),
        "address-taken callback_add MUST stay ccc:\n{cb_def}"
    );

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "73");
}

#[test]
fn wave7_mvs_stack_promotion_positive_and_negative() {
    let src = r##"
module Wave7StackPromoTest

struct Body
  x: Float64
  y: Float64
  m: Float64
end

def advance!(mut bodies: Array[Body], dt: Float64)
  i = 0
  while i < bodies.len
bodies[i].x += dt * bodies[i].m
i += 1
  end
end

def counted_push(n: Int64) -> Int64
  mut perm = Array[Int64].with_capacity(n.to_u64)
  i = 0
  while i < n
perm.push!(i * 2)
i += 1
  end
  perm[0] + perm[n - 1]
end

def promoted_only -> Int64
  mut bodies = Array[Body].with_capacity(3_u64)
  bodies.push!(Body.new(x: 1.0, y: 2.0, m: 3.0))
  bodies.push!(Body.new(x: 4.0, y: 5.0, m: 6.0))
  bodies.push!(Body.new(x: 7.0, y: 8.0, m: 9.0))
  advance!(mut bodies, 2.0)
  lit = [10, 20, 30]
  (bodies[0].x + bodies[2].x).to_i64 + lit[1]
end

def escaping_heap -> Array[Int64]
  mut a = Array[Int64].with_capacity(3_u64)
  a.push!(7)
  a.push!(8)
  a
end

def unbounded_heap -> Int64
  mut a = Array[Int64].with_capacity(2_u64)
  a.push!(1)
  a.push!(2)
  a.push!(3)
  a[2]
end

def main -> Int64
  r1 = promoted_only()
  r2 = counted_push(6)
  esc = escaping_heap()
  r3 = unbounded_heap()
  puts "#{r1}|#{r2}|#{esc[0]}|#{r3}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave7 stack promo ok");
    let ir = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    )
    .expect("ir ok");

    let extract_fn = |sym: &str| -> &str {
        ir.split("define ")
            .find(|s| s.contains(sym))
            .unwrap_or_else(|| panic!("missing define {sym}"))
    };

    // Positive: promoted_only & counted_push use stack allocas with ZERO heap alloc/free/push!
    let promo_ir = extract_fn("@dm_fn_promoted_only(");
    assert!(promo_ir.contains("alloca [3 x %struct.Body]"), "bodies not stack-promoted:\n{promo_ir}");
    assert!(promo_ir.contains("alloca [3 x i64]"), "lit not stack-promoted:\n{promo_ir}");
    assert!(
        !promo_ir.contains("@dm_rt_array_with_capacity")
            && !promo_ir.contains("@dm_array_free")
            && !promo_ir.contains("@dm_array_push"),
        "promoted_only MUST have 0 heap alloc/free/push calls:\n{promo_ir}"
    );

    let counted_ir = extract_fn("@dm_fn_counted_push(");
    assert!(counted_ir.contains("alloca [6 x i64]"), "perm not stack-promoted:\n{counted_ir}");
    assert!(
        !counted_ir.contains("@dm_rt_array_with_capacity")
            && !counted_ir.contains("@dm_array_free")
            && !counted_ir.contains("@dm_array_push"),
        "counted_push MUST have 0 heap alloc/free/push calls:\n{counted_ir}"
    );

    // Negative: escaping_heap & unbounded_heap MUST stay heap-allocated!
    let esc_ir = extract_fn("@dm_fn_escaping_heap(");
    assert!(
        esc_ir.contains("@dm_rt_array_with_capacity"),
        "escaping_heap MUST stay heap-allocated:\n{esc_ir}"
    );
    let unb_ir = extract_fn("@dm_fn_unbounded_heap(");
    assert!(
        unb_ir.contains("@dm_rt_array_with_capacity") && unb_ir.contains("@dm_array_free"),
        "unbounded_heap MUST stay heap-allocated and freed:\n{unb_ir}"
    );

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "52|10|7|3");
}

#[test]
fn wave7_contract_driven_llvm23_bundles_field_range_and_verified_bce() {
    let src = r##"
module Wave7ContractOptsTest

type BasisPoints = Int64 where 0 <= self && self <= 10000

struct Config
  rate: BasisPoints
  limit: Int64
  invariant @limit >= 1 && @limit <= 500
end

verified def read_verified_at(arr: Array[Int64], idx: Int64) -> Int64
  requires arr.len > 0
  requires 0 <= idx && idx < arr.len
  arr[idx]
end

verified def read_config_verified(c: Config) -> Int64
  c.rate + c.limit
end

def read_unverified_at(arr: Array[Int64], idx: Int64) -> Int64
  arr[idx]
end

def read_config_unverified(c: Config) -> Int64
  c.rate + c.limit
end

def main -> Int64
  arr = [11, 22, 33, 44]
  cfg = Config.new(rate: 250, limit: 100)
  a = read_verified_at(arr, 2)
  b = read_config_verified(cfg)
  c = read_unverified_at(arr, 1)
  d = read_config_unverified(cfg)
  puts "#{a}|#{b}|#{c}|#{d}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave7 contracts ok");
    let mut opts = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    opts.runtime_contracts = false;
    let (ir, stats) = emit_llvm_ir_with_stats(&checked, &opts).expect("ir ok");

    let extract_fn = |sym: &str| -> &str {
        ir.split("define ")
            .find(|s| s.contains(sym))
            .unwrap_or_else(|| panic!("missing define {sym}"))
    };

    // 1. Assume operand bundles + direct bounds-check elision in verified function!
    let ver_at = extract_fn("@dm_fn_read_verified_at(");
    assert!(
        ver_at.contains("call void @llvm.assume(i1 true) [\"align\"(")
            && ver_at.contains("\"nonnull\"(")
            && ver_at.contains("\"dereferenceable\"("),
        "verified arr.len > 0 must emit assume operand bundles:\n{ver_at}"
    );
    assert!(
        !ver_at.contains("@dm_rt_array_oob_abort"),
        "verified requires 0 <= idx < arr.len must elide bounds check directly:\n{ver_at}"
    );
    assert!(stats.verified_elided_checks >= 1);

    // 2. `!range` metadata on verified struct field loads (refined type & struct invariant)
    let ver_cfg = extract_fn("@dm_fn_read_config_verified(");
    assert!(
        ver_cfg.matches(", !range !").count() >= 2,
        "verified struct field loads must emit !range metadata:\n{ver_cfg}"
    );
    assert!(ir.contains("!{i64 0, i64 10001}"));
    assert!(ir.contains("!{i64 1, i64 501}"));

    // 3. Negative: unverified functions keep bounds check & emit NO !range on struct field loads
    let unv_at = extract_fn("@dm_fn_read_unverified_at(");
    assert!(
        unv_at.contains("@dm_rt_array_oob_abort"),
        "unverified function MUST keep bounds check:\n{unv_at}"
    );
    let unv_cfg = extract_fn("@dm_fn_read_config_unverified(");
    assert!(
        !unv_cfg.contains("!range !"),
        "unverified struct field load MUST NOT emit !range:\n{unv_cfg}"
    );

    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "33|350|22|350");
}

#[test]
fn wave8_aligned_payload_enum_and_direct_array_gep() {
    let src = r##"module Wave8AlignedEnum
enum Expr = Lit(Int64) | Pair(Int64, Float64) | Small(UInt8) | Empty

def eval_at(arr: Array[Expr], i: Int64) -> Int64
  match arr[i]
  when Expr::Lit(v) then v
  when Expr::Pair(a, b) then a + b.to_i64
  when Expr::Small(b) then b.to_i64
  when Expr::Empty then 0
  end
end

def main -> Int64
  assert Mem.align_of[Expr]() == 8_u64
  assert Mem.size_of[Expr]() == 24_u64
  arr = Array[Expr].with_capacity(4)
  arr.push!(Expr::Lit(100))
  arr.push!(Expr::Pair(20, 3.5))
  arr.push!(Expr::Small(7_u8))
  arr.push!(Expr::Empty)
  total = eval_at(arr, 0) + eval_at(arr, 1) + eval_at(arr, 2) + eval_at(arr, 3)
  puts "#{total}|#{Mem.size_of[Expr]()}|#{Mem.align_of[Expr]()}"
  0
end
"##;
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let checked = check_str(src).expect("typecheck wave8 ok");
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");
    assert!(
        ir.contains("%enum.Expr = type { [3 x i64] }"),
        "expected compact aligned PayloadEnum `%enum.Expr = type {{ [3 x i64] }}` in IR"
    );
    assert!(
        ir.contains("getelementptr inbounds nuw %enum.Expr, ptr "),
        "expected Array[Expr] to still use direct checked GEP on aligned PayloadEnum"
    );
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "130|24|8");
}

#[test]
fn wave8_compact_payload_enum_16b_ast_eval_layout() {
    let src = r##"module Wave8CompactEnum16B
enum Expr = Lit(Int64) | Neg(Int32) | Add(Int32, Int32) | IfZero(Int32, Int32, Int32)

def eval_expr(arena: Array[Expr], idx: Int32) -> Int64
  match arena[idx.to_i64]
  when Expr::Lit(v) then v
  when Expr::Neg(a) then -eval_expr(arena, a)
  when Expr::Add(a, b) then eval_expr(arena, a) + eval_expr(arena, b)
  when Expr::IfZero(a, b, c)
    if eval_expr(arena, a) == 0
      eval_expr(arena, b)
    else
      eval_expr(arena, c)
    end
  end
end

def main -> Int64
  assert Mem.align_of[Expr]() == 8_u64
  assert Mem.size_of[Expr]() == 16_u64
  mut arena = Array[Expr].with_capacity(6_u64)
  arena.push!(Expr::Lit(0))
  arena.push!(Expr::Lit(40))
  arena.push!(Expr::Lit(2))
  arena.push!(Expr::Add(1_i32, 2_i32))
  arena.push!(Expr::Neg(1_i32))
  arena.push!(Expr::IfZero(0_i32, 3_i32, 4_i32))
  res = eval_expr(arena, 5_i32)
  puts "#{res}|#{Mem.size_of[Expr]()}|#{Mem.align_of[Expr]()}"
  0
end
"##;
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let checked = check_str(src).expect("typecheck compact 16B enum ok");
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");
    assert!(
        ir.contains("%enum.Expr = type { [2 x i64] }"),
        "expected 16B compact aligned PayloadEnum `%enum.Expr = type {{ [2 x i64] }}` in IR"
    );
    assert!(
        ir.contains("getelementptr inbounds nuw %enum.Expr, ptr "),
        "expected Array[Expr] to use direct checked GEP on 16B compact PayloadEnum"
    );
    assert!(
        ir.contains("getelementptr inbounds nuw i8, ptr "),
        "expected direct byte-offset GEP for compact PayloadEnum fields"
    );
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "42|16|8");
}

#[test]
fn wave8_result_overlapping_union_layout_try_and_drop() {
    let src = r##"module Wave8ResultUnion
struct BigOk
  a: Int64
  b: Int64
  c: Int64
  d: Int64
end

struct BigErr
  x: Int64
  y: Int64
  z: Int64
  w: Int64
end

def parse_pair(n: Int64) -> Result[String, String]
  if n >= 0
Ok("ok_#{n}_owned_heap_string_value")
  else
Err("err_#{n}_owned_heap_string_value")
  end
end

def chain_try(n: Int64) -> Result[Int64, String]
  s = try parse_pair(n)
  Ok(s.size.to_i64)
end

def main -> Int64
  # Overlapping union: BigOk (32B) and BigErr (32B) overlap => 8 + 32 = 40B (< 64B)!
  assert Mem.size_of[Result[BigOk, BigErr]]() == 40_u64
  assert Mem.align_of[Result[BigOk, BigErr]]() == 8_u64
  assert Mem.size_of[Result[Int64, UInt8]]() == 16_u64
  assert Mem.align_of[Result[Int64, UInt8]]() == 8_u64

  r_ok = chain_try(42)
  r_err = chain_try(-7)
  assert r_ok.ok? && !r_ok.err?
  assert !r_err.ok? && r_err.err?
  v1 = r_ok.unwrap_or(-1)
  v2 = r_err.unwrap_or(99)
  e_msg = match r_err
  when Ok(_) then "".to_string
  when Err(e) then e
  end

  m_ok = match parse_pair(5)
  when Ok(s) then s.size.to_i64
  when Err(_) then -1
  end
  m_err = match parse_pair(-3)
  when Ok(_) then -1
  when Err(e) then e.size.to_i64
  end

  puts "#{v1}|#{v2}|#{e_msg.size}|#{m_ok}|#{m_err}|#{Mem.size_of[Result[BigOk, BigErr]]()}"
  0
end
"##;
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let checked = check_str(src).expect("typecheck wave8 ok");
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");
    assert!(
        ir.contains("%res.BigOk__BigErr = type { i8, [4 x i64] }"),
        "expected overlapping union `%res.BigOk__BigErr = type {{ i8, [4 x i64] }}` in IR"
    );
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "29|99|30|28|30|40");
}

#[test]
fn wave8_option_niche_bool_and_enum_roundtrip_o0_o3() {
    let src = r##"module Wave8OptionNiche
enum Color = Red | Green | Blue

struct NicheHolder
  flag: Option[Bool]
  color: Option[Color]
  id: Int64
end

def bool_code(o: Option[Bool]) -> Int64
  match o
  when Some(b) then if b then 10 else 20 end
  when None then 30
  end
end

def color_code(o: Option[Color]) -> Int64
  match o
  when Some(c)
match c
when Color::Red then 1
when Color::Green then 2
when Color::Blue then 3
end
  when None then 0
  end
end

def try_bool(o: Option[Bool]) -> Option[Bool]
  b = try o
  Some(!b)
end

def main -> Int64
  assert Mem.size_of[Option[Bool]]() == 1_u64
  assert Mem.align_of[Option[Bool]]() == 1_u64
  assert Mem.size_of[Option[Color]]() == 4_u64
  assert Mem.align_of[Option[Color]]() == 4_u64
  # NicheHolder: id(8B@0), color(4B@8), flag(1B@12), pad(3) => 16B!
  assert Mem.size_of[NicheHolder]() == 16_u64

  b_t: Option[Bool] = Some(true)
  b_f: Option[Bool] = Some(false)
  b_n: Option[Bool] = None
  assert b_t.some? && !b_t.none? && b_t == true
  assert b_f.some? && !b_f.none? && b_f == false
  assert !b_n.some? && b_n.none? && b_n.unwrap_or(true) == true
  assert b_t == Some(true) && b_f == Some(false) && b_t != b_f && b_f != b_n && b_n == None
  assert bool_code(b_t) == 10 && bool_code(b_f) == 20 && bool_code(b_n) == 30
  assert (try_bool(b_f) ?? false) == true
  assert try_bool(b_n).none?

  ca: Option[Bool] = None
  ca ??= false
  assert ca.some? && ca == false
  ca ??= true
  assert (ca ?? true) == false

  c_r: Option[Color] = Some(Color::Red)
  c_b: Option[Color] = Some(Color::Blue)
  c_n: Option[Color] = None
  assert c_r.some? && !c_r.none? && c_r == Color::Red
  assert c_b.some? && c_b == Color::Blue
  assert c_n.none? && c_n.unwrap_or(Color::Green) == Color::Green
  assert c_r == Some(Color::Red) && c_r != c_b && c_r != c_n && c_n == None
  assert color_code(c_r) == 1 && color_code(c_b) == 3 && color_code(c_n) == 0

  h = NicheHolder.new(flag: Some(false), color: Some(Color::Blue), id: 99)
  sum = if f = h.flag
if f then 1 else 2 end
  else
0
  end
  puts "#{sum}|#{color_code(h.color)}|#{h.id}|#{Mem.size_of[Option[Bool]]()}|#{Mem.size_of[Option[Color]]()}|#{Mem.size_of[NicheHolder]()}"
  0
end
"##;
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let checked = check_str(src).expect("typecheck wave8 ok");
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");
    assert!(
        ir.contains("@dm_fn_bool_code(i8 "),
        "expected Option[Bool] passed directly as scalar i8"
    );
    assert!(
        ir.contains("@dm_fn_color_code(i32 "),
        "expected Option[Color] passed directly as scalar i32"
    );
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "2|3|99|1|4|16");
}

#[test]
fn wave8_struct_field_reordering_vs_repr_c_o0_o3() {
    let src = r##"module Wave8StructReorder
struct PackedAuto
  flag: Bool
  id: Int64
  tag: UInt8
end

#[repr(C)]
struct PaddedC
  flag: Bool
  id: Int64
  tag: UInt8
end

struct OwnedMixed
  active: Bool
  label: String
  code: UInt8
  count: Int64
end

def main -> Int64
  # Non-repr(C) reorders to { i64, i1, i8 } => 16B, align 8!
  assert Mem.size_of[PackedAuto]() == 16_u64
  assert Mem.align_of[PackedAuto]() == 8_u64
  # #[repr(C)] preserves declaration order { i1, i64, i8 } => 24B, align 8!
  assert Mem.size_of[PaddedC]() == 24_u64
  assert Mem.align_of[PaddedC]() == 8_u64
  # OwnedMixed: %DmString(24B,a8), i64(8B,a8), i1(1B,a1), i8(1B,a1), pad(6) => 40B (vs 48B unordered)
  assert Mem.size_of[OwnedMixed]() == 40_u64

  mut p = PackedAuto.new(flag: true, id: 123456789, tag: 42_u8)
  assert p.flag && p.id == 123456789 && p.tag == 42_u8
  p.tag = 77_u8
  p.id = p.id + 1
  p2 = p with { flag: false }
  assert !p2.flag && p2.id == 123456790 && p2.tag == 77_u8
  { flag, id, tag } = p2
  assert !flag && id == 123456790 && tag == 77_u8

  c = PaddedC.new(flag: true, id: 987654321, tag: 9_u8)
  assert c.flag && c.id == 987654321 && c.tag == 9_u8

  om = OwnedMixed.new(
active: true,
label: "reordered_owned_heap_string_value",
code: 13_u8,
count: 500,
  )
  om2 = om with { count: 501 }
  assert om.active && om.code == 13_u8 && om.count == 500
  assert om2.active && om2.code == 13_u8 && om2.count == 501 && om2.label.size == 33_u64

  puts "#{Mem.size_of[PackedAuto]()}|#{Mem.size_of[PaddedC]()}|#{Mem.size_of[OwnedMixed]()}|#{id}|#{tag}|#{om2.count}"
  0
end
"##;
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let checked = check_str(src).expect("typecheck wave8 ok");
    let (ir, _) = emit_llvm_ir_with_stats(&checked, &opts_o3).expect("ir ok");
    assert!(
        ir.contains("%struct.PackedAuto = type { i64, i1, i8 }"),
        "expected auto-reordered `%struct.PackedAuto = type {{ i64, i1, i8 }}` in IR"
    );
    assert!(
        ir.contains("%struct.PaddedC = type { i1, i64, i8 }"),
        "expected #[repr(C)] `%struct.PaddedC = type {{ i1, i64, i8 }}` to preserve declaration order"
    );
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3);
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "16|24|40|123456790|77|501");
}

#[test]
fn dmstring_sso_static_fast_paths_and_cow_soundness() {
    let src = r##"
module DmStringFastPathTest

def make_empty -> String
  String.new
end

def clone_any(s: String) -> String
  s.clone
end

def interp_short(n: Int64) -> String
  "v=#{n}"
end

def interp_long(n: Int64) -> String
  "prefix_exceeding_sso_23_bytes_value=#{n}_end"
end

def test_region -> Int64
  region do |arena|
    r1 = arena.alloc_string("region_allocated_string_longer_than_23_bytes")
    mut r2 = r1.clone
    r2.push!("_mut")
    assert r1 == "region_allocated_string_longer_than_23_bytes"
    assert r2 == "region_allocated_string_longer_than_23_bytes_mut"
    (r1.len + r2.len).to_i64
  end
end

def main -> Int64
  # 1. Inline String.new (empty SSO: len=0, tag=23)
  mut e = make_empty()
  assert e.len == 0_u64
  assert e == ""
  e.push!("abc")
  assert e == "abc" && e.len == 3_u64

  # 2. Static literal clone + drop + COW mutation
  st = "static_literal_value"
  mut st_c = clone_any(st)
  st_c.push!("_x")
  assert st == "static_literal_value"
  assert st_c == "static_literal_value_x"

  # 3. SSO boundary (23B -> 24B heap promotion) + clone + drop
  mut sso = String.new
  sso.push!("12345678901234567890123")
  assert sso.len == 23_u64
  sso_c = sso.clone
  assert sso_c == "12345678901234567890123"
  sso.push!("4")
  assert sso.len == 24_u64
  assert sso == "123456789012345678901234"
  assert sso_c == "12345678901234567890123"

  # 4. ARC shared Heap clone + mutate COW (both sides remain valid)
  mut h1 = String.new
  h1.push!("heap_shared_payload_0123456789abcdef")
  mut h2 = h1.clone
  h3 = h1.clone
  h2.push!("_diverged")
  assert h1 == "heap_shared_payload_0123456789abcdef"
  assert h3 == "heap_shared_payload_0123456789abcdef"
  assert h2 == "heap_shared_payload_0123456789abcdef_diverged"

  # 5. Self-aliasing push (SSO and Heap)
  mut self_sso = String.new
  self_sso.push!("ab")
  self_sso.push!(self_sso)
  assert self_sso == "abab"
  mut self_heap = String.new
  self_heap.push!("01234567890123456789012345")
  self_heap.push!(self_heap)
  assert self_heap == "0123456789012345678901234501234567890123456789012345"

  # 6. Short (<=23B) and Long (>23B) string interpolation
  s_short = interp_short(42)
  s_long = interp_long(99)
  assert s_short == "v=42"
  assert s_long == "prefix_exceeding_sso_23_bytes_value=99_end"

  # 7. Region string clone, COW mutation, and no-op drop
  reg_sum = test_region()
  assert reg_sum == 92

  puts "#{e}|#{st_c.len}|#{sso.len}|#{h2.len}|#{self_heap.len}|#{s_short}|#{s_long.len}|#{reg_sum}"
  0
end
"##;

    let checked = check_str(src).expect("typecheck dmstring fast path ok");
    let ir_o0 = emit_llvm_ir(
        &checked,
        &CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    )
    .expect("ir o0 ok");

    // 1. String.new emits inline zeroinitializer + tag byte 23, with 0 calls to @dm_rt_string_new
    assert!(
        !ir_o0.contains("call void @dm_rt_string_new("),
        "must not emit any call to @dm_rt_string_new"
    );
    let make_empty_ir = ir_o0
        .split("define ")
        .find(|s| s.contains("make_empty("))
        .expect("make_empty define");
    assert!(
        make_empty_ir.contains("store %DmString zeroinitializer,")
            && make_empty_ir.contains("store i8 23,"),
        "String.new must inline zeroinitializer + SSO empty tag 23, got:\n{make_empty_ir}"
    );

    // 2. Inline tag check (DM_TAG_HEAP == 129) for clone (memcpy fast path) and drop
    let clone_any_ir = ir_o0
        .split("define ")
        .find(|s| s.contains("clone_any("))
        .expect("clone_any define");
    assert!(
        clone_any_ir.contains("icmp eq i8")
            && clone_any_ir.contains(", 129")
            && clone_any_ir.contains("call void @llvm.memcpy.p0.p0.i64(")
            && clone_any_ir.contains("call void @dm_rt_string_clone("),
        "String.clone must inline DM_TAG_HEAP (129) check with memcpy fast path, got:\n{clone_any_ir}"
    );
    assert!(
        ir_o0.contains("str_drop_heap") && ir_o0.contains("str_drop_done"),
        "DmString drop must emit inline DM_TAG_HEAP fast-path branch"
    );

    // 3. Short vs long interpolation capacity selection
    let short_ir = ir_o0
        .split("define ")
        .find(|s| s.contains("interp_short("))
        .expect("interp_short define");
    assert!(
        short_ir.contains("store %DmString zeroinitializer,")
            && !short_ir.contains("@dm_rt_string_with_capacity("),
        "short interpolation must use inline empty SSO init, got:\n{short_ir}"
    );
    let long_ir = ir_o0
        .split("define ")
        .find(|s| s.contains("interp_long("))
        .expect("interp_long define");
    assert!(
        long_ir.contains("call void @dm_rt_string_with_capacity("),
        "long interpolation (>23B static literals) must pre-allocate via @dm_rt_string_with_capacity, got:\n{long_ir}"
    );

    // 4. LLVM 23 captures(none) + #12 memory attributes on dm_rt_string_* decls
    assert!(ir_o0.contains(
        "declare void @dm_rt_string_with_capacity(ptr captures(none), i64) #12"
    ));
    assert!(ir_o0.contains(
        "declare void @dm_rt_string_push_str(ptr captures(none), ptr readonly captures(none)) #0"
    ));
    assert!(ir_o0.contains(
        "declare void @dm_rt_string_clone(ptr captures(none), ptr readonly captures(none)) #12"
    ));
    assert!(ir_o0.contains("declare void @dm_rt_string_drop(ptr captures(none)) #12"));

    // 5. Identical native execution at -O0 and -O3
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64),
    );
    assert_eq!(out_o0, out_o3);
    assert_eq!(out_o3, "abc|22|24|45|52|v=42|42|92");
}

#[test]
fn dme_compiler_prereserve_and_alloc_profile_codegen_e2e() {
    let src = r##"
def build_loop_containers(n: Int64) -> Int64
  mut arr = Array[Int64].new()
  for i in 0...250
    arr.push!(i)
  end
  mut s = String.new()
  for i in 0...60
    s << "xy"
  end
  mut dyn_arr = Array[Int64].new()
  for i in 0...n
    dyn_arr.push!(i)
  end
  arr.len + s.len + dyn_arr.len
end

def main() -> Int64
  puts "#{build_loop_containers(10)}"
  0
end
"##;
    let mut opts = CodegenOptions::for_level(OptLevel::O2, TargetArch::X86_64);
    opts.alloc_profile = AllocProfile::LowFootprint;
    let checked = demantoid_typeck::check_str(src).expect("typecheck dme e2e ok");
    let ir = emit_llvm_ir(&checked, &opts).expect("emit_llvm_ir dme e2e ok");

    assert!(
        ir.contains("call void @dm_rt_array_with_capacity(") && ir.contains(", i64 250)"),
        "expected loop-inferred array pre-reserve of 250 in IR:\n{ir}"
    );
    assert!(
        ir.contains("call void @dm_rt_string_with_capacity(") && ir.contains(", i64 120)"),
        "expected loop-inferred string pre-reserve of 120 in IR:\n{ir}"
    );
    assert!(
        ir.contains("call void @dm_rt_alloc_set_profile(i8 1)"),
        "expected LowFootprint profile init call in main:\n{ir}"
    );

    let out = compile_and_run_v02(src, opts);
    assert_eq!(out, "380");
}

#[test]
fn wave8_nested_assume_leaf_bce_and_bounded_cond_soundness() {
    // 1. Nested outer `while` (assume-guarded) + inner merge/copy leaf loops (BCE-versioned)
    // 2. Outer `while` touching both IV-indexed `src` and hash-indexed small `ht` (must NOT guard `limit <= ht.len`)
    // 3. Bounded-condition scan loop `while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]`
    let src = r##"
module Wave8NestedLeafBceTest

def merge_pass!(src: Array[Int64], mut dst: Array[Int64], n: Int64, width: Int64)
  mut left = 0
  while left < n
    mid = left + width
    mid = if mid > n then n else mid end
    right = left + width * 2
    right = if right > n then n else right end
    mut i = left
    mut j = mid
    mut k = left
    while i < mid && j < right
      if src[i] <= src[j]
        dst[k] = src[i]
        i += 1
      else
        dst[k] = src[j]
        j += 1
      end
      k += 1
    end
    while i < mid
      dst[k] = src[i]
      i += 1
      k += 1
    end
    while j < right
      dst[k] = src[j]
      j += 1
      k += 1
    end
    left += width * 2
  end
end

def scan_matches(src: Array[UInt8], n: Int64) -> Int64
  # Small hash table (len=16 << n) indexed by hash, NOT by outer IV `pos`.
  mut ht = Array[Int64].filled(16, -1)
  limit = n
  mut pos = 0
  mut total = 0
  while pos < limit
    h = src[pos].to_i64 & 15
    cand = ht[h]
    ht[h] = pos
    if cand >= 0 && cand < pos
      mut mlen = 0
      while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]
        mlen += 1
      end
      total += mlen
    end
    pos += 1
  end
  total
end

def main -> Int64
  mut a = Array[Int64].with_capacity(8_u64)
  a.push!(7)
  a.push!(2)
  a.push!(5)
  a.push!(1)
  a.push!(8)
  a.push!(3)
  a.push!(6)
  a.push!(4)
  mut b = Array[Int64].filled(8, 0)
  merge_pass!(a, mut b, 8, 1)
  merge_pass!(b, mut a, 8, 2)
  merge_pass!(a, mut b, 8, 4)

  mut s = Array[UInt8].with_capacity(32_u64)
  mut i = 0
  while i < 32
    s.push!(((i % 8) + 65).to_u8)
    i += 1
  end
  m = scan_matches(s, 32)
  puts "#{b[0]},#{b[3]},#{b[7]}|#{m}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave8 ok");
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let ir = emit_llvm_ir(&checked, &opts_o3).expect("ir wave8 ok");

    // Verify `merge_pass!` emits inner `while_fast` + `!noalias` without being blocked by the outer loop.
    let mp_ir = ir
        .split("define ")
        .find(|s| s.contains("@dm_fn_merge_pass_bang("))
        .expect("merge_pass_bang define");
    assert!(
        mp_ir.contains("while_fast"),
        "inner merge/copy loops inside outer pass loop must emit while_fast"
    );
    assert!(
        mp_ir.contains("!noalias"),
        "inner merge/copy loops should attach disjoint !noalias metadata"
    );

    // Verify `scan_matches` emits BOTH outer `while_bce_fast` (guarding `src`, NOT small `ht`)
    // AND inner `while_fast` on the bounded-condition scan loop (proving `in_assume_guarded_loop`
    // does not block inner leaf BCE versioning!).
    let sm_ir = ir
        .split("define ")
        .find(|s| s.contains("@dm_fn_scan_matches("))
        .expect("scan_matches define");
    assert!(
        sm_ir.contains("while_bce_fast"),
        "outer loop in scan_matches should emit while_bce_fast"
    );
    assert!(
        sm_ir.contains("while_fast"),
        "bounded-condition inner scan loop inside while_bce_fast must still emit while_fast"
    );
    // Ensure `while_bce_fast` only checks `src.len` (1 `icmp ule i64`), not `ht.len` (which is 16 < 32).
    let bce_hdr = sm_ir
        .split("while_bce_fast:")
        .next()
        .expect("preheader before while_bce_fast");
    assert_eq!(
        bce_hdr.matches("icmp ule i64").count(),
        1,
        "outer assume-guard must only check IV-indexed `src`, not hash-indexed `ht`:\n{bce_hdr}"
    );

    // Native execution parity: -O0 == -O3
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3.clone());
    assert_eq!(out_o0, out_o3);
    // b is sorted [1..8] -> 1,4,8; scan_matches on 4 repeats of 8 unique bytes:
    // pos 8..15 match 24..17 (sum 164), pos 16..23 match 16..9 (sum 100), pos 24..31 match 8..1 (sum 36) -> 300
    assert_eq!(out_o3, "1,4,8|300");

    // Negative soundness test 1: OOB in bounded-condition scan loop (`cand > pos`) MUST still abort at -O3!
    let oob_cand_src = r##"
module Wave8OobCandTest
def main -> Int64
  mut src = Array[UInt8].filled(10, 65_u8)
  pos = 2
  cand = 6
  limit = 10
  mut mlen = 0
  # `pos + mlen < 10` allows mlen up to 7, so `cand + mlen` hits 10 (OOB!) and MUST abort!
  while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]
    mlen += 1
  end
  puts "#{mlen}"
  0
end
"##;
    let checked_oob1 = check_str(oob_cand_src).expect("typecheck oob1 ok");
    let pid = std::process::id();
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    let oob1_bin = std::env::temp_dir().join(format!("dm_wave8_oob_cand_{pid}"));
    compile_to_native(&checked_oob1, &opts_o3, &rt_path, &oob1_bin, None, None)
        .expect("compile oob1 ok");
    let oob1_run = std::process::Command::new(&oob1_bin)
        .output()
        .expect("run oob1");
    let _ = std::fs::remove_file(&oob1_bin);
    assert!(
        !oob1_run.status.success(),
        "Real OOB access in `src[cand + mlen]` (cand > pos) MUST abort at -O3!"
    );

    // Negative soundness test 2: signed overflow in `base + mlen` on entry (`mlen` starts huge) MUST still abort at -O3!
    let oob_ovf_src = r##"
module Wave8OobOverflowTest
def main -> Int64
  mut src = Array[UInt8].filled(10, 65_u8)
  pos = 5
  cand = 0
  limit = 10
  mut mlen = 9223372036854775806
  # `pos + mlen` wraps negative (< limit), so loop condition is true and `src[cand + mlen]` MUST abort!
  while pos + mlen < limit && src[cand + mlen] == src[pos + mlen]
    mlen += 1
  end
  puts "#{mlen}"
  0
end
"##;
    let checked_oob2 = check_str(oob_ovf_src).expect("typecheck oob2 ok");
    let oob2_bin = std::env::temp_dir().join(format!("dm_wave8_oob_ovf_{pid}"));
    compile_to_native(&checked_oob2, &opts_o3, &rt_path, &oob2_bin, None, None)
        .expect("compile oob2 ok");
    let oob2_run = std::process::Command::new(&oob2_bin)
        .output()
        .expect("run oob2");
    let _ = std::fs::remove_file(&oob2_bin);
    assert!(
        !oob2_run.status.success(),
        "Signed overflow in `pos + mlen < limit` MUST take slow path and abort on OOB at -O3!"
    );
}

#[test]
fn wave9_push_versioning_zero_trip_skip_and_offset_assume_soundness() {
    let src = r##"
module Wave9PushAndOffsetBceTest

def main -> Int64
  # 1. Pre-allocated dual-array push! with if/else branches -> hits `while_push_fast` with !noalias
  n = 64
  mut a = Array[UInt8].with_capacity(n.to_u64)
  mut b = Array[UInt8].with_capacity(n.to_u64)
  mut i = 0
  while i < n
    if (i & 1) == 0
      a.push!((i & 255).to_u8)
    else
      a.push!(((i * 3) & 255).to_u8)
    end
    b.push!(0_u8)
    i += 1
  end

  # 2. Under-allocated Array.new -> guard fails -> takes `while_push_slow` and grows cleanly
  mut dyn_arr = Array[Int64].new
  mut j = 0
  while j < 20
    dyn_arr.push!(j * 2)
    j += 1
  end

  # 3. Early `break` inside push-versioned loop MUST flush exact length back to header
  mut brk = Array[Int64].with_capacity(32_u64)
  mut k = 0
  while k < 32
    break if k == 7
    brk.push!(k + 10)
    k += 1
  end

  # 4. Self-reading `arr.push!(arr[0])` MUST NOT take `while_push_fast` (stale len would misbehave)
  mut self_a = Array[Int64].with_capacity(10_u64)
  self_a.push!(5)
  mut m = 0
  while m < 4
    self_a.push!(self_a[self_a.len.to_i64 - 1] + 1)
    m += 1
  end

  # 5. Zero-trip counted loop (`p >= end`) must skip cleanly without OOB or mutation
  mut dst = Array[UInt8].filled(8, 9_u8)
  mut p = 10
  mut q = 0
  while p < 4
    dst[q] = a[p]
    p += 1
    q += 1
  end

  puts "#{a.len}|#{a[5]}|#{b.len}|#{b[63]}|#{dyn_arr.len}|#{dyn_arr[19]}|#{brk.len}|#{brk[6]}|#{self_a.len}|#{self_a[4]}|#{q}|#{dst[0]}"
  0
end
"##;
    let checked = check_str(src).expect("typecheck wave9 ok");
    let opts_o3 = CodegenOptions::for_level(OptLevel::O3, TargetArch::X86_64);
    let ir = emit_llvm_ir(&checked, &opts_o3).expect("ir wave9 ok");

    // Verify `while_push_fast`, `!noalias`, and zero-trip skip labels are emitted.
    assert!(
        ir.contains("while_push_fast"),
        "expected capacity-versioned `while_push_fast` in IR"
    );
    assert!(
        ir.contains("while_cnt_skip"),
        "expected zero-trip pre-header skip `while_cnt_skip` in IR"
    );
    assert!(
        ir.contains("!noalias"),
        "expected disjoint MVS `!noalias` metadata in dual-array push loop"
    );

    // Native execution parity: -O0 == -O3
    let out_o0 = compile_and_run_v02(
        src,
        CodegenOptions::for_level(OptLevel::O0, TargetArch::X86_64),
    );
    let out_o3 = compile_and_run_v02(src, opts_o3.clone());
    assert_eq!(out_o0, out_o3);
    // a.len=64, a[5]=15, b.len=64, b[63]=0, dyn_arr.len=20, dyn_arr[19]=38,
    // brk.len=7, brk[6]=16, self_a=[5,6,7,8,9] (len=5, [4]=9), q=0, dst[0]=9
    assert_eq!(out_o3, "64|15|64|0|20|38|7|16|5|9|0|9");

    // Negative soundness test: outer `while pos < limit` with unconditional `src[pos + 3]`
    // when `limit == src.len` MUST fail the `limit + 3 <= src.len` guard, take `while_bce_slow`,
    // and abort cleanly on OOB at -O3!
    let oob_off_src = r##"
module Wave9OuterOffsetOobTest
def main -> Int64
  mut src = Array[UInt8].filled(10, 1_u8)
  limit = 10
  mut pos = 0
  mut acc = 0
  while pos < limit
    v = src[pos].to_i64 + src[pos + 3].to_i64
    mut k = 0
    while k < 2
      acc += v
      k += 1
    end
    pos += 1
  end
  puts "#{acc}"
  0
end
"##;
    let checked_oob = check_str(oob_off_src).expect("typecheck wave9 oob ok");
    let pid = std::process::id();
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("rt lib");
    let oob_bin = std::env::temp_dir().join(format!("dm_wave9_oob_off_{pid}"));
    compile_to_native(&checked_oob, &opts_o3, &rt_path, &oob_bin, None, None)
        .expect("compile wave9 oob ok");
    let oob_run = std::process::Command::new(&oob_bin)
        .output()
        .expect("run wave9 oob");
    let _ = std::fs::remove_file(&oob_bin);
    assert!(
        !oob_run.status.success(),
        "OOB `src[pos + 3]` when `limit == src.len` MUST take slow path and abort at -O3!"
    );
}
