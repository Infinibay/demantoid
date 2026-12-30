use super::*;
use demantoid_typeck::check_str;

#[test]
fn int_range_bound_llvm_range_and_overflow_soundness() {
    // PositiveU64: UInt64 where self > 0 -> [1, u64::MAX] -> modular [1, 0)
    let mut pos_u64 = IntRangeBound::full(64, true);
    pos_u64.apply_cmp(BinOp::Gt, 0);
    assert_eq!(pos_u64.to_llvm_range(), Some((64, 1, 0)));
    assert_eq!(pos_u64.eval_cmp_const(BinOp::Eq, 0), Some(false));
    assert_eq!(pos_u64.eval_cmp_const(BinOp::Gt, 0), Some(true));
    assert_eq!(pos_u64.eval_cmp_const(BinOp::Gt, 1), None);

    // BasisPoints: UInt64 where self <= 10_000 -> [0, 10000] -> [0, 10001)
    let mut bps = IntRangeBound::full(64, true);
    bps.apply_cmp(BinOp::Le, 10_000);
    assert_eq!(bps.to_llvm_range(), Some((64, 0, 10_001)));
    assert_eq!(bps.eval_cmp_const(BinOp::Gt, 10_000), Some(false));
    assert_eq!(bps.eval_cmp_const(BinOp::Le, 10_000), Some(true));
    assert_eq!(bps.eval_cmp_const(BinOp::Gt, 5_000), None);
    // bps + 1 and bps * 2 cannot overflow unsigned!
    let one_u64 = IntRangeBound::exact(64, true, 1);
    let two_u64 = IntRangeBound::exact(64, true, 2);
    assert_eq!(bps.add_no_overflow(&one_u64), (false, true));
    assert_eq!(bps.mul_no_overflow(&two_u64), (false, true));

    // NonZeroI64: Int64 where self != 0 -> modular [1, 0)
    let mut nz_i64 = IntRangeBound::full(64, false);
    nz_i64.apply_cmp(BinOp::Ne, 0);
    assert_eq!(nz_i64.to_llvm_range(), Some((64, 1, 0)));
    assert_eq!(nz_i64.eval_cmp_const(BinOp::Eq, 0), Some(false));
    assert_eq!(nz_i64.eval_cmp_const(BinOp::Ne, 0), Some(true));
    assert_eq!(nz_i64.eval_cmp_const(BinOp::Gt, 0), None);

    // Positive signed Int64: self >= 1 -> [1, i64::MIN)
    let mut pos_i64 = IntRangeBound::full(64, false);
    pos_i64.apply_cmp(BinOp::Ge, 1);
    assert_eq!(pos_i64.to_llvm_range(), Some((64, 1, i64::MIN)));

    // Full set or empty set MUST NEVER emit a range (lo == hi is illegal in LLVM!)
    let full_i64 = IntRangeBound::full(64, false);
    assert_eq!(full_i64.to_llvm_range(), None);
    let mut empty = IntRangeBound::full(64, false);
    empty.apply_cmp(BinOp::Gt, 10);
    empty.apply_cmp(BinOp::Lt, 5);
    assert!(empty.is_empty());
    assert_eq!(empty.to_llvm_range(), None);
    assert_eq!(empty.eval_cmp_const(BinOp::Eq, 0), None);

    // Unbounded Int64 + Int64 MUST NOT claim nsw/nuw!
    assert_eq!(full_i64.add_no_overflow(&full_i64), (false, false));
    assert_eq!(full_i64.mul_no_overflow(&full_i64), (false, false));
}

#[test]
fn verification_fact_extraction_and_refinement_dead_branch_soundness() {
    let src = r#"
module VerifyFactsTest
  no_alloc

type PositiveU64 = UInt64 where self > 0
type BasisPoints = UInt64 where self <= 10_000

struct Counter
  val: Int64
  limit: Int64
  invariant @val >= 0 && @val <= @limit
  invariant forall i in 0..10: i >= 0
end

impl Counter
  def make(limit: Int64) -> Counter
Counter.new(val: 0, limit: limit)
  end

  verified total def current -> res: Int64
ensures res >= 0
@val
  end
end

verified total def check_refined(x: PositiveU64, bps: BasisPoints, y: Int64 where 10 <= y <= 20) -> res: UInt64
  ensures res >= 1
  if x == 0
return 999_u64
  end
  if bps > 10_000_u64
return 888_u64
  end
  if y < 10
return 777_u64
  end
  x
end

verified def mutated_param_stays_sound(x: PositiveU64) -> UInt64
  x = 0_u64
  if x == 0_u64
1_u64
  else
2_u64
  end
end

def unverified_keeps_checks(x: PositiveU64) -> UInt64
  requires x > 0_u64
  if x == 0_u64
return 999_u64
  end
  x
end

verified total def verified_sum(n: Int64) -> res: Int64
  requires n >= 0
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

def main -> Int64
  c = Counter.make(100)
  _v = c.current
  _r = check_refined(5_u64, 250_u64, 15)
  _m = mutated_param_stays_sound(5_u64)
  _u = unverified_keeps_checks(5_u64)
  _s = verified_sum(10)
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let mut cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    cfg.runtime_contracts = false;
    let (opt, analysis, stats) = optimize_program(&checked, &cfg);

    // 1. no_alloc / nofree / nosync propagation
    let cr_info = &analysis.fn_info["check_refined"];
    assert!(cr_info.is_verified);
    assert!(cr_info.is_no_alloc);
    assert!(cr_info.is_nofree);
    assert!(cr_info.is_nosync);
    assert!(cr_info.will_return);
    assert!(stats.nofree_fns_detected >= 4);

    // 2. Refined parameter & return bounds extracted
    assert_eq!(cr_info.param_bounds["x"].to_llvm_range(), Some((64, 1, 0)));
    assert_eq!(
        cr_info.param_bounds["bps"].to_llvm_range(),
        Some((64, 0, 10_001))
    );
    assert_eq!(cr_info.param_bounds["y"].to_llvm_range(), Some((64, 10, 21)));
    assert_eq!(
        cr_info.ret_bound.as_ref().and_then(|b| b.to_llvm_range()),
        Some((64, 1, 0))
    );

    // 3. Struct invariants filtered (safe invariant kept, `forall` dropped!)
    let invs = &analysis.struct_invariants["Counter"];
    assert_eq!(invs.len(), 2); // `@val >= 0` and `@val <= @limit` (split from `&&`, forall excluded)

    // 4. `self_nonnull` true for instance method `Counter::current`, false for static `Counter::make`!
    assert!(analysis.fn_info["Counter::current"].self_nonnull);
    assert!(!analysis.fn_info["Counter::make"].self_nonnull);

    // 5. Verified `while` loop with `invariant`/`decreases` recognized!
    assert!(stats.verified_while_loops >= 1);
    assert!(!analysis.verified_bounded_while_loops.is_empty());
    assert!(!analysis.non_wrapping_inc_spans.is_empty());

    // 6. Dead branches elided in `check_refined`!
    assert!(stats.verified_elided_checks >= 3);
    let cr_fn = find_fn(&opt.program, "check_refined").unwrap();
    let cr_stmts = fn_body_stmts(cr_fn);
    assert_eq!(cr_stmts.len(), 1, "all 3 dead branches should be eliminated");

    // 7. Negative soundness: `mutated_param_stays_sound` MUST NOT use entry bound on mutated `x`!
    //    (x is assigned 0_u64, so constant propagation folds `0 == 0` -> `true` -> `1_u64`, NOT `2_u64`!)
    let mut_fn = find_fn(&opt.program, "mutated_param_stays_sound").unwrap();
    let mut_debug = format!("{:?}", fn_body_stmts(mut_fn));
    assert!(
        mut_debug.contains("\"1_u64\""),
        "mutated param must fold to 1_u64, got {mut_debug}"
    );

    // 8. Negative soundness: unverified function MUST NOT have its check elided!
    let unv_fn = find_fn(&opt.program, "unverified_keeps_checks").unwrap();
    assert!(
        fn_body_stmts(unv_fn).len() >= 2,
        "unverified function must keep its `if x == 0` branch"
    );
    assert!(analysis.fn_info["unverified_keeps_checks"]
        .param_bounds
        .is_empty());

    // 9. Negative soundness: with `runtime_contracts = true`, `check_refined` MUST NOT elide checks!
    let cfg_rt = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (opt_rt, _, stats_rt) = optimize_program(&checked, &cfg_rt);
    assert_eq!(stats_rt.verified_elided_checks, 0);
    let cr_fn_rt = find_fn(&opt_rt.program, "check_refined").unwrap();
    assert!(fn_body_stmts(cr_fn_rt).len() >= 4);
}

#[test]
fn regression_opt_review_soundness() {
    let src = r#"
module OptSoundnessReg

struct Guard
  fd: Int64
end

impl Drop for Guard
  def drop!
puts("drop")
  end
end

struct Boxed
  val: Int64
end

impl Boxed
  def bump_both(mut a: Boxed, mut b: Int64)
a.val += 1
b += 1
  end

  def alias_self_field!
bump_both(mut self, mut @val)
  end
end

def take_guard(take g: Guard) -> Int64
  g.fd
end

def mutate_via_shl(mut sb: String)
  sb << "hi"
end

def mutate_paren_free(arr: Array[Int64])
  arr.clear!
end

def addr_of_not_const_prop -> Int64
  x = 42
  p = Mem.addr_of(x)
  Mem.volatile_write_u64(p, 99_u64)
  x
end

trusted(reason: "might loop") total def trusted_inf -> Int64
  while true
0
  end
  0
end

def main -> Int64
  g = Guard.new(fd: 7)
  _a = take_guard(take g)
  mut sb = String.new
  mutate_via_shl(mut sb)
  arr: Array[Int64] = [1, 2]
  mutate_paren_free(arr)
  _b = addr_of_not_const_prop
  _c = trusted_inf
  mut bx = Boxed.new(val: 1)
  bx.alias_self_field!
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (opt, analysis, _) = optimize_program(&checked, &cfg);

    // C1: `sb << "hi"` and `arr.clear!` MUST disqualify Borrow param from `readonly_params`!
    assert!(!analysis.fn_info["mutate_via_shl"].readonly_params.contains("sb"));
    assert!(!analysis.fn_info["mutate_paren_free"].readonly_params.contains("arr"));

    // C2: `take_guard` taking a droppable `impl Drop` struct MUST NOT be `nofree` or `nosync` or `Pure`!
    let tg = &analysis.fn_info["take_guard"];
    assert!(!tg.is_nofree, "Take droppable param must NOT be nofree");
    assert!(!tg.is_nosync, "Take Drop param must NOT be nosync");
    assert_eq!(tg.purity, Purity::Impure);

    // H8: `Mem.addr_of(x)` must NOT constant-propagate `x` into `42`!
    let addr_fn = find_fn(&opt.program, "addr_of_not_const_prop").unwrap();
    let addr_dbg = format!("{:?}", fn_body_stmts(addr_fn));
    assert!(
        addr_dbg.contains("Ident(\"x\")"),
        "Mem.addr_of(x) must preserve local `x`, got: {addr_dbg}"
    );

    // H10: `trusted total def` MUST NOT be marked `will_return`!
    assert!(!analysis.fn_info["trusted_inf"].will_return);

    // C7: `bump_both(mut self, mut @val)` aliases `self` and `@val` -> `a` and `b` MUST NOT be `noalias`!
    assert!(
        !analysis.fn_info["Boxed::bump_both"]
            .noalias_mut_params
            .contains("a")
    );
    assert!(
        !analysis.fn_info["Boxed::bump_both"]
            .noalias_mut_params
            .contains("b")
    );

    // H11: Narrow-width `255_u8 << 4` must NOT fold to 4080!
    let narrow_expr = demantoid_parser::parse_str("module M\ndef f -> UInt8 = 255_u8 << 4\n")
        .unwrap();
    if let ItemKind::Fn(f) = &narrow_expr.items[0].kind {
        if let Some(FnBody::Expr(e)) = &f.body {
            assert_eq!(
                crate::analysis::eval_const_i128(e, &std::collections::HashMap::new()),
                None,
                "255_u8 << 4 overflows u8 and must not fold to 4080"
            );
        }
    }
}

#[test]
fn interprocedural_readonly_params_and_match_pattern_purity() {
    let src = r#"
module Wave4Opt
enum Expr = Lit(Int64) | Add(Int32, Int32)

def eval_expr(arena: Array[Expr], idx: Int32) -> Int64
  match arena[idx.to_i64]
when Expr::Lit(v)
  v
when Expr::Add(a, b)
  eval_expr(arena, a) + eval_expr(arena, b)
  end
end

def mutate_inner(a: Array[Int64])
  a.clear!
end

def forward_to_mutator(a: Array[Int64])
  mutate_inner(a)
end

def main -> Int64
  mut arena = Array[Expr].with_capacity(4_u64)
  arena.push!(Expr::Lit(10))
  arena.push!(Expr::Lit(32))
  arena.push!(Expr::Add(0_i32, 1_i32))
  r = eval_expr(arena, 2_i32)
  arr: Array[Int64] = [1, 2]
  forward_to_mutator(arr)
  r
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_, analysis, _) = optimize_program(&checked, &cfg);

    // Recursive `eval_expr` only reads `arena` and binds pattern locals `v`, `a`, `b`:
    // MUST preserve `readonly_params`, `Purity::ReadOnly`, `is_nofree`, and `is_nosync`!
    let ev = &analysis.fn_info["eval_expr"];
    assert!(ev.readonly_params.contains("arena"));
    assert_eq!(ev.purity, Purity::ReadOnly);
    assert!(ev.is_nofree);
    assert!(ev.is_nosync);

    // Forwarding a borrowed param to a callee that mutates it MUST disqualify `readonly_params`!
    assert!(!analysis.fn_info["mutate_inner"].readonly_params.contains("a"));
    assert!(!analysis.fn_info["forward_to_mutator"].readonly_params.contains("a"));
}

fn count_nsw_incs_in_fn(prog: &Program, fn_name: &str, spans: &std::collections::HashSet<Span>) -> usize {
    fn count_stmts(stmts: &[Stmt], spans: &std::collections::HashSet<Span>) -> usize {
        let mut n = 0usize;
        for s in stmts {
            if spans.contains(&s.span) {
                n += 1;
            }
            match &s.kind {
                StmtKind::While { body, .. } | StmtKind::For { body, .. } | StmtKind::Defer(body) => {
                    n += count_stmts(body, spans);
                }
                StmtKind::Expr(e) => n += count_expr(e, spans),
                _ => {}
            }
        }
        n
    }
    fn count_expr(e: &Expr, spans: &std::collections::HashSet<Span>) -> usize {
        match &e.kind {
            ExprKind::If {
                then_branch,
                elsifs,
                else_branch,
                ..
            } => {
                let mut n = count_stmts(then_branch, spans);
                for (_, b) in elsifs {
                    n += count_stmts(b, spans);
                }
                if let Some(eb) = else_branch {
                    n += count_stmts(eb, spans);
                }
                n
            }
            ExprKind::Match { arms, .. } => {
                arms.iter().map(|a| count_stmts(&a.body, spans)).sum()
            }
            _ => 0,
        }
    }
    let f = find_fn(prog, fn_name).unwrap_or_else(|| panic!("missing fn {fn_name}"));
    count_stmts(fn_body_stmts(f), spans)
}

#[test]
fn generalized_non_wrapping_inc_spans_positive_and_negative_soundness() {
    let src = r#"
module Wave5NswTest

# --- POSITIVE CASES ---

# 1. `<=` loop with constant local bound (sieve main pattern)
def le_const_bound -> Int64
  limit = 10_000
  acc = 0
  i = 0
  while i <= limit
acc += i
i += 1
  end
  acc
end

# 2. `<=` loop with verified contract bound
verified def le_verified_bound(limit: Int64) -> Int64
  requires limit >= 0 && limit < 1_000_000
  acc = 0
  i = 0
  while i <= limit
acc += i
i += 1
  end
  acc
end

# 3. `<=` loop with arbitrary limit, proven safe by unconditional `arr[i]` before `i += 1` (sieve pattern)
def le_array_indexed(limit: Int64, mut arr: Array[UInt8]) -> Int64
  i = 0
  while i <= limit
arr[i] = 1_u8
i += 1
  end
  i
end

# 4. Constant non-unit stride `i += 8` with constant local bound (crc32_bitops pattern)
def stride8_const_bound(buf: Array[UInt8]) -> Int64
  buf_len = 1024
  acc = 0
  i = 0
  while i < buf_len
acc += buf[i].to_i64
i += 8
  end
  acc
end

# 5. Base64 pattern: `while i + 3 <= len` with `i += 3` and `o += 4` proven by `src[i..i+2]` & `dst[o..o+3]`
def base64_strides(src: Array[UInt8], mut dst: Array[UInt8]) -> Int64
  len = src.len
  i = 0
  o = 0
  while i + 3 <= len
v = src[i].to_i64 + src[i + 1].to_i64 + src[i + 2].to_i64
dst[o] = (v & 255).to_u8
dst[o + 1] = 0_u8
dst[o + 2] = 0_u8
dst[o + 3] = 0_u8
i += 3
o += 4
  end
  o
end

# 6. `while i + 4 <= limit` with bounded constant limit (no array indexing needed)
def plus_const_le_bounded -> Int64
  limit = 4096
  acc = 0
  i = 0
  while i + 4 <= limit
acc += i
i += 4
  end
  acc
end

# 7. Multi-latch / conditional increments (mergesort + state_machine patterns)
def mergesort_multi_latch(src: Array[Int64], mut dst: Array[Int64], mid: Int64, right: Int64) -> Int64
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
  k
end

def state_machine_multi_latch(buf: Array[UInt8]) -> Int64
  total_len = 1024
  count = 0
  i = 0
  while i < total_len
c = buf[i]
if c == 32_u8
  i += 1
  next
end
if c == 92_u8 && i + 1 < total_len
  i += 2
elsif c == 47_u8
  i += 1
  while i < total_len && buf[i] != 10_u8
    i += 1
  end
else
  i += 1
end
count += 1
  end
  count
end

# --- NEGATIVE SOUNDNESS CASES (MUST NOT BE MARKED `nsw`!) ---

# N1. Unbounded `while i <= limit` with NO array index: if `limit == Int64::MAX`, `i += 1` wraps!
def neg_le_unbounded(limit: Int64) -> Int64
  acc = 0
  i = 0
  while i <= limit
acc += i
i += 1
  end
  acc
end

# N2. Unbounded `while i < n` with stride 8 and NO array index: if `n == Int64::MAX`, `i += 8` wraps!
def neg_stride8_unbounded(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
acc += i
i += 8
  end
  acc
end

# N3. Double increment in unbounded `while i < n`: 1st `i += 1` is safe, 2nd `i += 1` can wrap!
def neg_double_inc_unbounded(n: Int64) -> Int64
  i = 0
  while i < n
i += 1
i += 1
  end
  i
end

# N4. Arbitrary reassignment before `i += 1`: `i` may be `Int64::MAX`!
def neg_reassigned_before_inc(n: Int64, other: Int64) -> Int64
  i = 0
  while i < n
i = other
i += 1
  end
  i
end

# N5. Runtime variable step: `i += step` can overflow!
def neg_runtime_step(n: Int64, step: Int64) -> Int64
  i = 0
  while i < n
i += step
  end
  i
end

# N6. Unbounded `while i + 3 <= n` with NO array index: if `n == Int64::MAX`, `i + 3` wraps!
def neg_plus_const_unbounded(n: Int64) -> Int64
  acc = 0
  i = 0
  while i + 3 <= n
acc += i
i += 3
  end
  acc
end
"#;
    let checked = check_str(src).expect("typecheck");
    let mut cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    cfg.runtime_contracts = false;
    let (opt, analysis, _) = optimize_program(&checked, &cfg);
    let spans = &analysis.non_wrapping_inc_spans;

    // Positive assertions
    assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_const_bound", spans), 1);
    assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_verified_bound", spans), 1);
    assert_eq!(count_nsw_incs_in_fn(&opt.program, "le_array_indexed", spans), 1);
    assert_eq!(count_nsw_incs_in_fn(&opt.program, "stride8_const_bound", spans), 1);
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "base64_strides", spans),
        2,
        "both `i += 3` and `o += 4` should be proven non-wrapping"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "plus_const_le_bounded", spans),
        1
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "mergesort_multi_latch", spans),
        3,
        "all 3 increments (`i += 1`, `j += 1`, `k += 1`) should be proven non-wrapping"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "state_machine_multi_latch", spans),
        5,
        "all 5 `i` increments (including nested `while` and `i += 2`) should be proven non-wrapping"
    );

    // Negative soundness assertions
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_le_unbounded", spans),
        0,
        "unbounded `while i <= limit` MUST NOT mark `i += 1` nsw"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_stride8_unbounded", spans),
        0,
        "unbounded `while i < n` with `i += 8` MUST NOT mark nsw"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_double_inc_unbounded", spans),
        1,
        "only the 1st `i += 1` is safe; the 2nd `i += 1` MUST NOT be marked nsw"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_reassigned_before_inc", spans),
        0,
        "reassigned `i = other; i += 1` MUST NOT be marked nsw"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_runtime_step", spans),
        0,
        "runtime `i += step` MUST NOT be marked nsw"
    );
    assert_eq!(
        count_nsw_incs_in_fn(&opt.program, "neg_plus_const_unbounded", spans),
        0,
        "unbounded `while i + 3 <= n` without array index MUST NOT mark `i += 3` nsw"
    );
}

#[test]
fn noalias_self_copy_mono_and_non_capturing_params_soundness() {
    let src = r#"
module Wave5AliasCaptureTest

extern_spec("c_ext")
  def c_sink(p: Array[Int64]) -> Int64
end

struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  def make(x: Int64, y: Int64) -> Vec2
Vec2.new(x: x, y: y)
  end

  def norm2 -> Int64
@x * @x + @y * @y
  end

  def scale!(k: Int64)
@x *= k
@y *= k
  end

  def add_disjoint!(other: Vec2)
@x += other.x
@y += other.y
  end

  def add_aliased!(other: Vec2)
@x += other.x
@y += other.y
  end

  def outer_aliased!(other: Vec2)
self.inner_aliased!(other)
  end

  def inner_aliased!(other: Vec2)
@x += other.x
  end

  def leak_self_addr -> RawPtr
Mem.addr_of(self)
  end

  def call_clean_helper -> Int64
self.norm2
  end

  def call_leaking_helper -> RawPtr
self.leak_self_addr
  end
end

def sum_arr(a: Array[Int64]) -> Int64
  acc = 0
  i = 0
  while i < a.len
acc += a[i]
i += 1
  end
  acc
end

def push_val!(mut a: Array[Int64], v: Int64)
  a.push!(v)
end

def forward_clean(a: Array[Int64]) -> Int64
  sum_arr(a)
end

def capture_via_addr_of(mut x: Int64) -> RawPtr
  Mem.addr_of(mut x)
end

def capture_via_as_ptr(a: Array[Int64]) -> RawPtr
  a.as_ptr
end

def capture_via_ffi(a: Array[Int64]) -> Int64
  trusted(reason: "test extern_spec capture analysis") do
    c_ext.c_sink(a)
  end
end

def forward_to_ffi(a: Array[Int64]) -> Int64
  capture_via_ffi(a)
end

def raw_ptr_param(p: RawPtr) -> RawPtr
  p
end

trusted(reason: "unsafe") def trusted_fn(mut a: Array[Int64]) -> Int64
  a.len
end

def generic_swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def main -> Int64
  mut v1 = Vec2.make(1, 2)
  mut v2 = Vec2.make(3, 4)
  _n = v1.norm2
  v1.scale!(2)
  v1.add_disjoint!(v2)
  v1.add_aliased!(v1)
  v1.outer_aliased!(v1)
  _c = v1.call_clean_helper
  _l = v1.call_leaking_helper

  mut arr = [1, 2, 3]
  _s = forward_clean(arr)
  push_val!(mut arr, 4)
  _p1 = capture_via_as_ptr(arr)
  _f = forward_to_ffi(arr)
  _t = trusted_fn(mut arr)

  mut x = 10
  mut y = 20
  generic_swap(mut x, mut y)
  _p2 = capture_via_addr_of(mut x)
  _p3 = raw_ptr_param(_p2)
  0
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_, analysis, _) = optimize_program(&checked, &cfg);

    // 1. Static constructor: `self_nonnull`, `self_noalias`, `self_non_capturing` all false!
    let make_info = &analysis.fn_info["Vec2::make"];
    assert!(!make_info.self_nonnull);
    assert!(!make_info.self_noalias);
    assert!(!make_info.self_non_capturing);

    // 2. Clean instance methods: `self_noalias` and `self_non_capturing` true!
    let norm2 = &analysis.fn_info["Vec2::norm2"];
    assert!(norm2.self_nonnull);
    assert!(norm2.self_noalias);
    assert!(norm2.self_non_capturing);

    let scale = &analysis.fn_info["Vec2::scale!"];
    assert!(scale.self_noalias);
    assert!(scale.self_non_capturing);

    let add_disjoint = &analysis.fn_info["Vec2::add_disjoint!"];
    assert!(add_disjoint.self_noalias);
    assert!(add_disjoint.self_non_capturing);
    assert!(add_disjoint.is_param_non_capturing("other"));

    let clean_helper = &analysis.fn_info["Vec2::call_clean_helper"];
    assert!(clean_helper.self_noalias);
    assert!(clean_helper.self_non_capturing);

    // 3. Aliased mutating methods (direct + transitive): `self_noalias` MUST be false!
    assert!(!analysis.fn_info["Vec2::add_aliased!"].self_noalias);
    assert!(!analysis.fn_info["Vec2::outer_aliased!"].self_noalias);
    assert!(!analysis.fn_info["Vec2::inner_aliased!"].self_noalias);

    // 4. `Mem.addr_of(self)` (direct + interprocedural): `self_non_capturing` & `self_noalias` MUST be false!
    let leak_self = &analysis.fn_info["Vec2::leak_self_addr"];
    assert!(!leak_self.self_non_capturing);
    assert!(!leak_self.self_noalias);
    assert!(!analysis.fn_info["Vec2::call_leaking_helper"].self_non_capturing);

    // 5. Non-capturing params (positive): Borrow, Mut (with safe container `push!`), interprocedural clean forward.
    assert!(analysis.fn_info["sum_arr"].is_param_non_capturing("a"));
    assert!(analysis.fn_info["forward_clean"].is_param_non_capturing("a"));
    assert!(analysis.fn_info["push_val!"].is_param_non_capturing("a"));
    assert!(analysis.fn_info["push_val!"].is_mut_param_noalias("a"));

    // 6. Capturing params (negative): `Mem.addr_of`, `as_ptr`, `extern_spec`/FFI (direct + forwarded), `RawPtr`, `trusted`.
    assert!(!analysis.fn_info["capture_via_addr_of"].is_param_non_capturing("x"));
    assert!(!analysis.fn_info["capture_via_as_ptr"].is_param_non_capturing("a"));
    assert!(!analysis.fn_info["capture_via_ffi"].is_param_non_capturing("a"));
    assert!(!analysis.fn_info["forward_to_ffi"].is_param_non_capturing("a"));
    assert!(!analysis.fn_info["raw_ptr_param"].is_param_non_capturing("p"));
    assert!(!analysis.fn_info["trusted_fn"].is_param_non_capturing("a"));

    // 7. Generic `Copy`-monomorphized function: preserves `noalias_mut_params` and `non_capturing_params`!
    let swap_cm = analysis
        .copy_mono_fn_info
        .get("generic_swap")
        .expect("generic_swap copy_mono_fn_info");
    assert!(swap_cm.is_mut_param_noalias("a"));
    assert!(swap_cm.is_mut_param_noalias("b"));
    assert!(swap_cm.is_param_non_capturing("a"));
    assert!(swap_cm.is_param_non_capturing("b"));

    // 8. Defense-in-depth: aliased generic call strips `noalias_mut_params` in BOTH `fn_info` and `copy_mono_fn_info`!
    let mut aliased = checked.clone();
    aliased.program = demantoid_parser::parse_str(
        r#"
module GenericAlias
def generic_swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end
def bad -> Unit
  mut x = 1
  generic_swap(mut x, mut x)
end
"#,
    )
    .expect("parse generic aliased");
    let (_, aliased_an, _) = optimize_program(&aliased, &cfg);
    assert!(aliased_an.fn_info["generic_swap"].noalias_mut_params.is_empty());
    assert!(aliased_an.copy_mono_fn_info["generic_swap"]
        .noalias_mut_params
        .is_empty());
}

#[test]
fn wave7_stack_promotion_and_struct_field_bounds_analysis() {
    let src = r#"
module Wave7OptTest

type BasisPoints = Int64 where 0 <= self && self <= 10000

struct BoundedBox
  rate: BasisPoints
  count: Int64
  invariant @count >= 0 && @count < 256
end

def bump_elem!(mut arr: Array[Int64])
  arr[0] += 1
end

def sum_arr(arr: Array[Int64]) -> Int64
  arr[0] + arr[1]
end

def fannkuch_like(n: Int64) -> Int64
  mut perm = Array[Int64].with_capacity(n.to_u64)
  i = 0
  while i < n
perm.push!(i)
i += 1
  end
  perm[0] + perm[n - 1]
end

def escaping_arr -> Array[Int64]
  mut out = Array[Int64].with_capacity(4_u64)
  out.push!(1)
  out
end

def unbounded_push(k: Int64) -> Int64
  mut over = Array[Int64].with_capacity(2_u64)
  over.push!(1)
  over.push!(2)
  over.push!(3)
  mut dyn_arr = Array[Int64].with_capacity(4_u64)
  i = 0
  while i < k
dyn_arr.push!(i)
i += 1
  end
  over[0] + dyn_arr.len
end

def main -> Int64
  mut fixed = Array[Int64].with_capacity(3_u64)
  fixed.push!(10)
  fixed.push!(20)
  fixed.push!(30)
  bump_elem!(mut fixed)
  lit = [1, 2, 3, 4]
  s1 = sum_arr(fixed) + sum_arr(lit)
  s2 = fannkuch_like(10)
  esc = escaping_arr()
  s3 = unbounded_push(3) + unbounded_push(7)
  s1 + s2 + esc.len + s3
end
"#;
    let checked = demantoid_typeck::check_str(src).expect("typecheck wave7 opt ok");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_, an, _) = optimize_program(&checked, &cfg);

    // Positive: straight-line with_capacity, array literal, and counted while with const param
    let main_info = &an.fn_info["main"];
    assert_eq!(main_info.stack_promoted_arrays.get("fixed"), Some(&3));
    assert_eq!(main_info.stack_promoted_arrays.get("lit"), Some(&4));
    let fann_info = &an.fn_info["fannkuch_like"];
    assert_eq!(fann_info.stack_promoted_arrays.get("perm"), Some(&10));

    // Negative: escaping array and unbounded/over-pushed arrays MUST NOT be promoted!
    assert!(
        !an.fn_info["escaping_arr"]
            .stack_promoted_arrays
            .contains_key("out"),
        "escaping array must NOT be stack-promoted"
    );
    assert!(
        !an.fn_info["unbounded_push"]
            .stack_promoted_arrays
            .contains_key("over"),
        "array with pushes > capacity must NOT be stack-promoted"
    );
    assert!(
        !an.fn_info["unbounded_push"]
            .stack_promoted_arrays
            .contains_key("dyn_arr"),
        "array pushed inside non-constant loop must NOT be stack-promoted"
    );

    // Struct field bounds from refined field type & struct invariant
    let rate_b = an
        .struct_field_bounds
        .get(&("BoundedBox".to_string(), "rate".to_string()))
        .expect("BoundedBox.rate bound");
    assert_eq!(rate_b.to_llvm_range(), Some((64, 0, 10001)));
    let count_b = an
        .struct_field_bounds
        .get(&("BoundedBox".to_string(), "count".to_string()))
        .expect("BoundedBox.count bound");
    assert_eq!(count_b.to_llvm_range(), Some((64, 0, 256)));
}

#[test]
fn dme_phase2_container_loop_capacity_inference() {
    let src = r#"
def build_const(n: Int64) -> Int64
  mut arr = Array[Int64].new()
  for i in 0...500
    arr.push!(i)
  end
  mut s = String.new()
  for i in 0...100
    s << "abcd"
  end
  mut dyn_arr = Array[Int64].new()
  for i in 0...n
    dyn_arr.push!(i)
  end
  arr.len + s.len + dyn_arr.len
end
"#;
    let checked = demantoid_typeck::check_str(src).expect("typecheck dme phase2 ok");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (_prog, an, _stats) = optimize_program(&checked, &cfg);
    let info = &an.fn_info["build_const"];
    assert_eq!(
        info.container_alloc_hints.get("arr"),
        Some(&crate::ContainerAllocHint::ArrayPreReserve(500))
    );
    assert_eq!(
        info.container_alloc_hints.get("s"),
        Some(&crate::ContainerAllocHint::StringPreReserve(400))
    );
    assert_eq!(
        info.container_alloc_hints.get("dyn_arr"),
        Some(&crate::ContainerAllocHint::ArrayPreReserve(64))
    );
}

#[test]
fn overloaded_operators_preserve_nosync_and_purity_soundness() {
    let src = r#"
module OpOptSoundness

#[derive(Equatable, Comparable)]
struct PurePt
  x: Int64
  y: Int64
end

impl PurePt
  pub def add(other: Self) -> Self
    PurePt(x: @x + other.x, y: @y + other.y)
  end
  pub def neg -> Self
    PurePt(x: -@x, y: -@y)
  end
end

struct ArcBox
  s: String
end

impl ArcBox
  pub def add(other: Self) -> Self
    ArcBox(s: @s + other.s)
  end
  pub def index_set!(i: Int64, v: StrView)
    if i >= 0
      @s << v
    end
  end
end

def pure_op(a: PurePt, b: PurePt) -> Bool
  c = -(a + b)
  c == a || c < b
end

def impure_add(a: ArcBox, b: ArcBox) -> ArcBox
  a + b
end

def impure_idx_mut(mut box: ArcBox)
  box[0] = "hello_world_long_enough_to_alloc_heap_1234567890"
end
"#;
    let checked = demantoid_typeck::check_str(src).expect("typecheck ok");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_prog, an, _stats) = optimize_program(&checked, &cfg);

    let pure_info = &an.fn_info["pure_op"];
    assert!(
        pure_info.is_nosync,
        "pure overloaded operators on Copy struct should remain nosync"
    );

    let add_info = &an.fn_info["impure_add"];
    assert!(
        !add_info.is_nosync,
        "overloaded `+` touching String/ARC MUST NOT be nosync"
    );
    assert_eq!(
        add_info.purity,
        Purity::Impure,
        "overloaded `+` allocating String MUST be Impure"
    );

    let idx_info = &an.fn_info["impure_idx_mut"];
    assert!(
        !idx_info.is_nosync,
        "overloaded `index_set!` mutating String/ARC MUST NOT be nosync"
    );
    assert_eq!(idx_info.purity, Purity::Impure);
}

#[test]
fn take_on_field_index_or_mut_param_marks_impure_not_readonly() {
    // Regression: `out = take @p; out` neutralizes `@p` in memory at codegen time;
    // `demantoid-opt` MUST NOT classify the method as `Purity::ReadOnly` (which would
    // emit LLVM `readonly` on `%self` and allow `-O3` DSE to delete the neutralization store!).
    let src = r#"
module TakePuritySoundness

struct Pending
  segs: Array[Int64]
end

struct Holder
  p: Pending
  items: Array[Pending]
end

impl Holder
  pub def take_p_no_reassign! -> Pending
    out = take @p
    out
  end

  pub def take_item_no_reassign! -> Pending
    out = take @items[0]
    out
  end
end

def drain_mut!(mut p: Pending) -> Pending
  out = take p
  out
end
"#;
    let checked = demantoid_typeck::check_str(src).expect("typecheck ok");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_prog, an, _stats) = optimize_program(&checked, &cfg);

    let tp = &an.fn_info["Holder::take_p_no_reassign!"];
    assert_eq!(
        tp.purity,
        Purity::Impure,
        "take @p neutralizes self memory and MUST be Impure, not ReadOnly"
    );

    let ti = &an.fn_info["Holder::take_item_no_reassign!"];
    assert_eq!(
        ti.purity,
        Purity::Impure,
        "take @items[0] neutralizes self memory and MUST be Impure"
    );

    let dm = &an.fn_info["drain_mut!"];
    assert_eq!(
        dm.purity,
        Purity::Impure,
        "take mut_param neutralizes caller slot and MUST be Impure"
    );
}

#[test]
fn static_mut_reads_and_writes_purity_soundness() {
    let src = r#"
module StaticPuritySoundness

struct BoxedState
  x: UInt32
  arr: FixedArray[UInt32, 4]
end

static G_IMMUT_SCALAR: UInt32 = 5_u32
static mut G_SCALAR: UInt32 = 0_u32
static mut G_ARR: FixedArray[UInt32, 4]
static mut G_S: BoxedState

def write_scalar!
  trusted(reason: "test") do
    G_SCALAR = 7_u32
  end
end

def write_arr!
  trusted(reason: "test") do
    G_ARR[1] = 42_u32
  end
end

def write_struct!
  trusted(reason: "test") do
    G_S.x = 11_u32
  end
end

def read_scalar -> UInt32
  trusted(reason: "test") do
    G_SCALAR
  end
end

def read_immut_static -> UInt32
  G_IMMUT_SCALAR
end

def read_arr -> UInt32
  trusted(reason: "test") do
    G_ARR[1]
  end
end
"#;
    let checked = demantoid_typeck::check_str(src).expect("typecheck ok");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_prog, an, _stats) = optimize_program(&checked, &cfg);

    assert_eq!(
        an.fn_info["write_scalar!"].purity,
        Purity::Impure,
        "writing static mut scalar MUST be Impure"
    );
    assert_eq!(
        an.fn_info["write_arr!"].purity,
        Purity::Impure,
        "writing static mut FixedArray element MUST be Impure"
    );
    assert_eq!(
        an.fn_info["write_struct!"].purity,
        Purity::Impure,
        "writing static mut struct field MUST be Impure"
    );
    assert_ne!(
        an.fn_info["read_scalar"].purity,
        Purity::Pure,
        "reading static mut scalar MUST NOT be Pure (memory(none))"
    );
    assert_ne!(
        an.fn_info["read_immut_static"].purity,
        Purity::Pure,
        "reading immutable static global MUST NOT be Pure (memory(none))"
    );
    assert_ne!(
        an.fn_info["read_arr"].purity,
        Purity::Pure,
        "reading static mut FixedArray MUST NOT be Pure (memory(none))"
    );
}

