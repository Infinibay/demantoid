use crate::*;
use demantoid_typeck::check_str;

#[test]
fn verifier_rejects_all_nine_adversarial_audit_repros() {
    // Bug #1: `next` inside `if` in `while` loop MUST fail `decreases` (infinite loop!)
    let bug1_next = r#"
module Bug1Next

verified total def inf_next(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i

if i == 0
  next
end
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bug1_next).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #1: `if i == 0 then next end; i += 1` MUST fail termination");

    // Bug #1b: `break` inside `if` in `while` loop MUST NOT assume `!cond` after loop
    let bug1_break = r#"
module Bug1Break

verified total def early_break(n: Size) -> res: Size
  requires n == 10
  ensures  res == 10

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i

if i == 0
  break
end
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bug1_break).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #1b: `if i == 0 then break end` MUST NOT assume `!cond` after loop");

    // Bug #2a: `or next` inside `while` loop MUST fail `decreases`
    let bug2_or_next = r#"
module Bug2OrNext

verified total def inf_or_next(n: Size, opt: Size?) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i

x = opt or next
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bug2_or_next).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #2a: `x = opt or next; i += 1` MUST fail termination");

    // Bug #2b: `or break` inside `while` loop MUST set `has_break` and NOT assume `!cond`
    let bug2_or_break = r#"
module Bug2OrBreak

verified total def early_or_break(n: Size, opt: Size?) -> res: Size
  requires n == 10
  ensures  res == 10

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i

x = opt or break
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bug2_or_break).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #2b: `x = opt or break` MUST NOT assume `!cond` after loop");

    // Bug #3: early `return` inside `while` condition MUST check postcondition!
    let bug3_cond_ret = r#"
module Bug3CondRet

verified total def cond_early_ret(opt: Int64?) -> res: Int64
  ensures res == 0

  i: Int64 = 0
  while (opt or return 999) < 10 && i < 5
invariant i >= 0 && i <= 5
decreases 5 - i

i += 1
  end
  0
end
"#;
    verify_program(&check_str(bug3_cond_ret).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #3: `while (opt or return 999) < 10` MUST fail `ensures res == 0`");

    // Bug #4: non-exhaustive `match` in `while` loop MUST NOT drop loop-carried mutations
    let bug4_non_exhaustive_match = r#"
module Bug4Match

verified total def match_fallthrough_mut(x: Int64) -> res: Int64
  ensures res == 0

  i: Int64 = 0
  y: Int64 = 0
  while i < 5
invariant i >= 0 && i <= 5
decreases 5 - i

i += 1
y += 1
match x
when 0
  return 0
end
  end
  y
end
"#;
    verify_program(
        &check_str(bug4_non_exhaustive_match).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #4: non-exhaustive `match` in loop MUST NOT drop mutation of `y`");

    // Bug #5: inclusive `..` / `..=` vs exclusive `...` in `forall`
    let bug5_excl_to_incl = r#"
module Bug5RangeExclToIncl

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def bad_range(n: Size) -> Bool
requires n < N
requires forall k in 0...n: @a[k]
ensures  forall k in 0..=n: @a[k]

true
  end
end
"#;
    verify_program(&check_str(bug5_excl_to_incl).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #5: `0...n` (exclusive) MUST NOT prove `0..=n` (inclusive)");

    let bug5_excl_to_dotdot = r#"
module Bug5RangeExclToDotDot

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def bad_range_dotdot(n: Size) -> Bool
requires n < N
requires forall k in 0...n: @a[k]
ensures  forall k in 0..n: @a[k]

true
  end
end
"#;
    verify_program(
        &check_str(bug5_excl_to_dotdot).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #5: `0...n` (exclusive) MUST NOT prove `0..n` (inclusive in Demantoid)");

    // Positive check for Bug #5: inclusive `0..=n` DOES prove exclusive `0...n` AND `@a[n]`!
    let ok5_incl_to_excl = r#"
module Ok5RangeInclToExcl

struct Arr[const N: Size]
  a: FixedArray[Bool, N]
end

impl[const N: Size] Arr[N]
  verified total def good_range(n: Size) -> Bool
requires n < N
requires forall k in 0..=n: @a[k]
ensures  forall k in 0...n: @a[k]
ensures  @a[n]

true
  end
end
"#;
    let ok5 = verify_program(&check_str(ok5_incl_to_excl).unwrap(), &VerifyOptions::default())
        .expect("inclusive 0..=n should prove exclusive 0...n and a[n]");
    assert!(ok5.is_verified());

    // Bug #6: variable capture in `forall` binder MUST NOT capture outer SSA `x = k`
    let bug6_capture = r#"
module Bug6Capture

verified total def bad_capture(k: Size) -> Size
  x = k
  i: Size = 0
  while i < 1
invariant i <= 1
invariant forall k in 0...10: x == k
decreases 1 - i

i += 1
  end
  i
end
"#;
    verify_program(&check_str(bug6_capture).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #6: `forall k in 0...10: x == k` with `x = k` MUST fail");

    // Bug #7: variable capture in `CountBool` forall-implies-zero axiom (diagonal only!)
    let bug7_diag = r#"
module Bug7DiagCount

struct Grid[const N: Size]
  cells: FixedArray[FixedArray[Bool, N], N]
end

impl[const N: Size] Grid[N]
  verified total def bad_diag(k: Size) -> Bool
requires N > 1
requires k < N
requires @cells[k].size == N
requires forall k in 0...N: @cells[k][k]
ensures  @cells[k].view.count(|u| !u) == 0

true
  end
end
"#;
    verify_program(&check_str(bug7_diag).unwrap(), &VerifyOptions::default())
        .expect_err("Bug #7: diagonal `forall k: @cells[k][k]` MUST NOT prove row count == 0");

    // Bug #8: nested struct invariants MUST be checked on exit (direct mutation,
    // corrupt-then-verified-call, block mutation, unverified call) while valid verified calls pass!
    let bug8_nested_corrupt = r#"
module Bug8NestedCorrupt

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def corrupt!
@buf.len = 999
  end
end
"#;
    verify_program(
        &check_str(bug8_nested_corrupt).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #8: `Outer.corrupt!` setting `@buf.len = 999` MUST fail nested struct invariant");

    let bug8_corrupt_then_verified = r#"
module Bug8CorruptThenVerified

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  verified total def reset!
@len = 0
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def sneaky!
@buf.len = 999
@buf.reset!()
  end
end
"#;
    verify_program(
        &check_str(bug8_corrupt_then_verified).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #8b: breaking nested invariant before calling verified method MUST fail");

    let bug8_corrupt_in_block = r#"
module Bug8CorruptInBlock

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def bad_block!
4.times do
  @buf.len = 999
end
  end
end
"#;
    verify_program(
        &check_str(bug8_corrupt_in_block).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #8c: corrupting nested field inside `do` block MUST fail");

    let bug8_unverified_call = r#"
module Bug8UnverifiedCall

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  def unverified_mut!
@len = 999
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  verified total def bad_call!
@buf.unverified_mut!()
  end
end
"#;
    verify_program(
        &check_str(bug8_unverified_call).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #8d: calling unverified mutating method on nested struct field MUST fail");

    // Bug #9a: const-generic capture in `array_len_expr` MUST NOT capture caller param `N`
    let bug9a_const_capture = r#"
module Bug9aConstCapture

struct Buf[const N: Size]
  used: FixedArray[Bool, N]
end

verified total def cross_buf(a: Buf[4], N: Size) -> Bool
  requires N == 0
  ensures  a.used.view.count(|u| !u) == 0

  true
end
"#;
    verify_program(
        &check_str(bug9a_const_capture).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #9a: `a: Buf[4]` MUST NOT capture caller param `N == 0` as array length");

    // Bug #9b: `.to_i64` is truncating on `UInt64` and MUST NOT be stripped in `SeqSum`
    let bug9b_trunc_i64 = r#"
module Bug9bTruncI64

struct Acc
  balance: UInt64
end

struct Book
  accounts: Array[Acc]
end

impl Book
  spec def bad_sum -> Int
@accounts.view.map(|a| a.balance.to_i64).sum
  end

  verified total def bogus!(i: Size)
requires i < @accounts.size
requires @accounts[i].balance == 0_u64
ensures  bad_sum == old(bad_sum) + 18_446_744_073_709_551_615

@accounts[i].balance = 18_446_744_073_709_551_615_u64
  end
end
"#;
    verify_program(
        &check_str(bug9b_trunc_i64).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Bug #9b: `.to_i64` wraps UInt64::MAX to -1 and MUST NOT be treated as lossless in SeqSum");

    // Follow-up #34 Hole 1a: transitive non-`!` self-mutation inside a `do` block MUST fail
    let hole1a_transitive_block = r#"
module Hole1aTransitiveBlock

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

impl[const N: Size] Inner[N]
  verified total def reset!
@len = 0
  end
end

struct Outer
  buf: Inner[4]
end

impl Outer
  def corrupt_leaf
@buf.len = 999
  end

  def corrupt_wrap
corrupt_leaf
  end

  verified total def attack!
4.times do
  @buf.reset!()
  corrupt_wrap
end
  end
end
"#;
    verify_program(
        &check_str(hole1a_transitive_block).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Hole 1a: transitive non-`!` self-mutation inside `do` block MUST fail");

    // Follow-up #34 Hole 1b: direct call to non-`!` self-mutating method MUST havoc `self` and fail
    let hole1b_direct_non_bang = r#"
module Hole1bDirectNonBang

struct Inner[const N: Size]
  len: Size
  invariant @len <= N
end

struct Outer
  buf: Inner[4]
end

impl Outer
  def corrupt_leaf
@buf.len = 999
  end

  verified total def attack!
corrupt_leaf
  end
end
"#;
    verify_program(
        &check_str(hole1b_direct_non_bang).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Hole 1b: direct call to non-`!` self-mutating method MUST havoc `self` and fail");

    // Follow-up #34 Hole 2a: `IfCond::Binding` with `or next` inside `while` loop MUST fail termination
    let hole2a_if_bind_next = r#"
module Hole2aIfBindNext

verified total def inf_if_bind_next(n: Size, opt: Size?) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i

if x = (opt or next)
  i += 1
else
  i += 1
end
  end
  i
end
"#;
    verify_program(
        &check_str(hole2a_if_bind_next).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Hole 2a: `if x = (opt or next)` inside `while` loop MUST fail termination");

    // Follow-up #34 Hole 2b: `IfCond::Binding` with `or return 999` MUST fail `ensures res == 0`
    let hole2b_if_bind_ret = r#"
module Hole2bIfBindRet

verified total def bad_if_bind_ret(opt: Int64?) -> res: Int64
  ensures res == 0

  if x = (opt or return 999)
0
  else
0
  end
end
"#;
    verify_program(
        &check_str(hole2b_if_bind_ret).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("Hole 2b: `if x = (opt or return 999)` MUST fail `ensures res == 0`");
}

#[test]
fn verifier_proves_examples_02_04_and_06_unmodified() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    for fname in [
        "02_verified_ledger.dm",
        "04_baremetal_uart_ringbuf.dm",
        "06_slab_allocator_and_ffi.dm",
    ] {
        let path = root.join(fname);
        let src = std::fs::read_to_string(&path).expect("read example");
        let checked = check_str(&src).expect("typecheck example");
        let outcome = verify_program(&checked, &VerifyOptions::default())
            .unwrap_or_else(|diags| panic!("{fname} failed verification: {diags:?}"));
        assert!(outcome.is_verified(), "{fname} should be verified");
        assert!(outcome.theorems_proved >= 9, "{fname} should prove all obligations");
    }
}

#[test]
fn verifier_const_patterns_and_module_consts_positive_and_negative() {
    use demantoid_typeck::check_with_imports_and_aliases;
    use std::collections::HashMap;

    // 1. Positive: uppercase consts, lowercase consts, Or-patterns of consts,
    //    and safe division in fallback arm after `when ZERO`.
    let ok_const_match = r#"
module ConstMatchOk

const ZERO: Int64 = 0
const EXIT_IO: Int64 = 2
const EXIT_HLT: Int64 = 5
const EXIT_MMIO: Int64 = 6
const low_one: Int64 = 1
const low_two: Int64 = 2

verified total def classify_exit(code: Int64) -> res: Int64
  ensures code == EXIT_IO ==> res == 10
  ensures (code == EXIT_HLT || code == EXIT_MMIO) ==> res == 20
  ensures (code != EXIT_IO && code != EXIT_HLT && code != EXIT_MMIO) ==> res == 99

  match code
  when EXIT_IO
10
  when EXIT_HLT, EXIT_MMIO
20
  when _
99
  end
end

verified total def classify_low(x: Int64) -> res: Int64
  ensures x == low_one ==> res == 100
  ensures x == low_two ==> res == 200
  ensures (x != low_one && x != low_two) ==> res == 0

  match x
  when low_one
100
  when low_two
200
  when _
0
  end
end

verified total def safe_div_after_zero_const(x: Int64) -> res: Int64
  requires x >= 0
  ensures  x == 0 ==> res == 0
  ensures  x > 0 ==> res == 100 / x

  match x
  when ZERO
0
  when _
100 / x
  end
end
"#;
    let outcome = verify_program(&check_str(ok_const_match).unwrap(), &VerifyOptions::default())
        .expect("valid const match patterns and div safety after `when ZERO` should prove");
    assert!(outcome.is_verified());

    // 2. Positive: module-qualified `pub const` in contracts, bodies, and `match when mod.CONST`.
    let mod_src = r#"
module MySysConsts

pub const POLLIN: Int64 = 1
pub const POLLOUT: Int64 = 2
pub const MAGIC: Int64 = 42
"#;
    let main_mod_ok = r#"
module MainModConstOk

verified total def use_mod_consts(ev: Int64) -> res: Int64
  ensures ev == my_sys.POLLIN ==> res == my_sys.MAGIC
  ensures ev == my_sys.POLLOUT ==> res == my_sys.MAGIC + 1
  ensures (ev != my_sys.POLLIN && ev != my_sys.POLLOUT) ==> res == 0

  match ev
  when my_sys.POLLIN
my_sys.MAGIC
  when my_sys.POLLOUT
my_sys.MAGIC + 1
  when _
0
  end
end
"#;
    let mod_prog = check_str(mod_src).unwrap().program;
    let main_prog = demantoid_parser::parse_str(main_mod_ok).unwrap();
    let mut aliases = HashMap::new();
    aliases.insert("my_sys".to_string(), "MySysConsts".to_string());
    let checked_mod =
        check_with_imports_and_aliases(main_prog, vec![mod_prog.clone()], aliases.clone())
            .expect("module-qualified consts should typecheck");
    let mod_outcome = verify_program(&checked_mod, &VerifyOptions::default())
        .expect("module-qualified consts in contracts and match arms should prove");
    assert!(mod_outcome.is_verified());

    // 3. Adversarial Negative 1 (Rule 7): false postcondition on uppercase `match ... when CONST` MUST FAIL!
    let bad_upper = r#"
module BadUpperConstMatch

const EXIT_IO: Int64 = 2
const EXIT_HLT: Int64 = 5

verified total def wrong_post(code: Int64) -> res: Int64
  ensures res == 10

  match code
  when EXIT_IO
10
  when EXIT_HLT
20
  when _
30
  end
end
"#;
    verify_program(&check_str(bad_upper).unwrap(), &VerifyOptions::default())
        .expect_err("mutated false postcondition `ensures res == 10` on `match ... when CONST` MUST fail");

    // 4. Adversarial Negative 2 (Rule 7): false postcondition on lowercase `const` pattern MUST FAIL!
    //    (If `low_a` were wrongly treated as a wildcard binder, `res == 100` would vacuously hold!)
    let bad_lower = r#"
module BadLowerConstMatch

const low_a: Int64 = 7
const low_b: Int64 = 9

verified total def wrong_low_post(x: Int64) -> res: Int64
  ensures res == 100

  match x
  when low_a
100
  when low_b
200
  when _
300
  end
end
"#;
    verify_program(&check_str(bad_lower).unwrap(), &VerifyOptions::default())
        .expect_err("lowercase `when low_a` MUST NOT act as wildcard; false `ensures res == 100` MUST fail");

    // 5. Adversarial Negative 3 (Rule 7): false postcondition on Or-pattern `when A, B` MUST FAIL!
    let bad_or = r#"
module BadOrConstMatch

const A: Int64 = 1
const B: Int64 = 2

verified total def wrong_or_post(x: Int64) -> res: Int64
  ensures x == 3 ==> res == 10

  match x
  when A, B
10
  when _
20
  end
end
"#;
    verify_program(&check_str(bad_or).unwrap(), &VerifyOptions::default())
        .expect_err("false postcondition on Or-pattern `when A, B` MUST fail");

    // 6. Adversarial Negative 4 (Rule 7): division by zero inside `when ZERO` arm MUST FAIL!
    let bad_div_zero = r#"
module BadDivInZeroConstArm

const ZERO: Int64 = 0

verified total def div_in_zero_arm(x: Int64) -> res: Int64
  requires x >= 0
  ensures  res >= 0

  match x
  when ZERO
100 / x
  when _
1
  end
end
"#;
    verify_program(&check_str(bad_div_zero).unwrap(), &VerifyOptions::default())
        .expect_err("division by zero inside `when ZERO` arm MUST fail");

    // 7. Adversarial Negative 5 (Rule 7): loop with lowercase `when low_c` arm followed by `when _`
    //    arm mutating loop counter `i = 0` MUST FAIL termination!
    let bad_loop_low_const = r#"
module BadLoopLowConst

const low_c: Int64 = 42

verified total def inf_loop_low_const(n: Int64) -> res: Int64
  requires n >= 1
  ensures  res == n

  i = 0
  while i < n
invariant i >= 0 && i <= n
decreases n - i

match i
when low_c
  i = i + 1
when _
  i = 0
end
  end
  i
end
"#;
    verify_program(&check_str(bad_loop_low_const).unwrap(), &VerifyOptions::default())
        .expect_err("loop with lowercase `when low_c` followed by mutating `when _` MUST fail termination");

    // 8. Adversarial Negative 6 (Rule 7): false postcondition with module-qualified `my_sys.MAGIC` MUST FAIL!
    let main_mod_bad = r#"
module MainModConstBad

verified total def wrong_mod_const(ev: Int64) -> res: Int64
  ensures ev == my_sys.POLLIN ==> res == my_sys.MAGIC + 1

  match ev
  when my_sys.POLLIN
my_sys.MAGIC
  when _
0
  end
end
"#;
    let checked_mod_bad = check_with_imports_and_aliases(
        demantoid_parser::parse_str(main_mod_bad).unwrap(),
        vec![mod_prog],
        aliases,
    )
    .unwrap();
    verify_program(&checked_mod_bad, &VerifyOptions::default())
        .expect_err("false postcondition on module-qualified `my_sys.MAGIC` MUST fail");
}

#[test]
fn verifier_rejects_all_fourteen_review_soundness_repros() {
    // C1: `spec def` with unproven false ensures / unguarded recursion MUST FAIL
    let c1_spec = r#"
module C1SpecContra

spec def contra(x: Int64) -> r: Int64
  ensures r == 0 && r == 1
  contra(x)
end

verified total def exploit(x: Int64) -> r: Int64
  ensures r == 42
  c = contra(x)
  if c == 0 then 0 else 42 end
end
"#;
    verify_program(&check_str(c1_spec).unwrap(), &VerifyOptions::default())
        .expect_err("C1: recursive/false spec def MUST fail verification");

    // C2: `.to_int` on UInt64 must NOT silently assume non-negative Int64 without bounds check
    let c2_to_int = r#"
module C2ToInt

verified total def bad_to_int(x: UInt64) -> r: Int64
  ensures r >= 0
  x.to_int
end
"#;
    verify_program(&check_str(c2_to_int).unwrap(), &VerifyOptions::default())
        .expect_err("C2: UInt64.to_int without x <= Int64::MAX MUST fail");

    // C3a: Narrow integer overflow `200_u8 + 100_u8 > 200_u8` MUST FAIL
    let c3_u8_add = r#"
module C3U8Add

verified total def bad_u8_add -> r: Bool
  ensures r == true
  (200_u8 + 100_u8) > 200_u8
end
"#;
    verify_program(&check_str(c3_u8_add).unwrap(), &VerifyOptions::default())
        .expect_err("C3a: 200_u8 + 100_u8 overflow MUST fail");

    // C3b: Unary negation `-Int64::MIN` overflow MUST FAIL
    let c3_neg_min = r#"
module C3NegMin

verified total def bad_neg(x: Int64) -> r: Int64
  requires x < 0
  ensures  r > 0
  -x
end
"#;
    verify_program(&check_str(c3_neg_min).unwrap(), &VerifyOptions::default())
        .expect_err("C3b: -Int64::MIN overflow MUST fail");

    // C3c: Narrow shift `1_u8 << 8` (LLVM poison) MUST FAIL
    let c3_u8_shl = r#"
module C3U8Shl

verified total def bad_u8_shl -> r: UInt8
  1_u8 << 8_u8
end
"#;
    verify_program(&check_str(c3_u8_shl).unwrap(), &VerifyOptions::default())
        .expect_err("C3c: 1_u8 << 8_u8 shift out-of-width MUST fail");

    // C4: Condition lowered AFTER mutating call havoc (`if x > 0 && zero_x!(mut x)`) MUST FAIL
    let c4_cond_havoc = r#"
module C4CondHavoc

def zero_x!(mut x: Int64) -> Bool
  x = 0
  true
end

verified total def bad_cond_havoc(mut x: Int64) -> Int64
  if x > 0 && zero_x!(mut x)
10 / x
  else
0
  end
end
"#;
    verify_program(&check_str(c4_cond_havoc).unwrap(), &VerifyOptions::default())
        .expect_err("C4: mutating call in if condition MUST NOT leave post-havoc x > 0 guard");

    // C5: Pattern variable shadowing outer `x` must NOT leak into outer scope
    let c5_shadow = r#"
module C5Shadow

verified total def bad_shadow -> Int64
  x = 0
  match Some(5)
  when Some(x)
x
  when None
0
  end
  10 / x
end
"#;
    verify_program(&check_str(c5_shadow).unwrap(), &VerifyOptions::default())
        .expect_err("C5: shadowed pattern var `Some(x)` MUST NOT overwrite outer `x = 0`");

    // C6: Unqualified enum pattern `when Red` must NOT be UNSAT/dead branch
    let c6_enum_pat = r#"
module C6EnumPat

enum Color = Red | Blue

verified total def bad_enum_pat(c: Color) -> Int64
  match c
  when Red
10 / 0
  when Blue
1
  end
end
"#;
    verify_program(&check_str(c6_enum_pat).unwrap(), &VerifyOptions::default())
        .expect_err("C6: division by zero inside unqualified `when Red` arm MUST fail");

    // C7: Unverified callee with `mut` param (even when called with/without `mut`) MUST havoc
    let c7_unverified_mut = r#"
module C7UnverifiedMut

def zero_mut(mut x: Int64) -> Int64
  x = 0
  0
end

verified total def bad_unverified_mut -> Int64
  x = 5
  _ = zero_mut(mut x)
  10 / x
end
"#;
    verify_program(&check_str(c7_unverified_mut).unwrap(), &VerifyOptions::default())
        .expect_err("C7: mut call to unverified helper MUST havoc `x`");

    // C8: Mutation in `if` condition must propagate to `else` branch in `merge_if_envs`
    let c8_else_cond_mut = r#"
module C8ElseCondMut

def clear_false!(mut x: Int64) -> Bool
  x = 0
  false
end

verified total def bad_else_cond_mut -> r: Int64
  ensures r == 5
  x = 5
  if clear_false!(mut x)
x = 5
  else
x
  end
  x
end
"#;
    verify_program(&check_str(c8_else_cond_mut).unwrap(), &VerifyOptions::default())
        .expect_err("C8: condition mutation MUST havoc `x` in `else` branch");

    // C9: Mutual recursion through unverified local helper MUST FAIL termination check
    // (even with trivial `ensures true` so the cycle check itself is exercised!)
    let c9_mutual = r#"
module C9Mutual

def unverified_bounce(n: Int64) -> Int64
  verified_loop(n)
end

verified total def verified_loop(n: Int64) -> res: Int64
  ensures true
  unverified_bounce(n)
end
"#;
    let c9_errs = verify_program(&check_str(c9_mutual).unwrap(), &VerifyOptions::default())
        .expect_err("C9: mutual recursion through unverified helper MUST fail");
    assert!(
        c9_errs
            .iter()
            .any(|d| d.message.contains("mutually recursive")),
        "C9: expected mutually recursive termination diagnostic, got: {c9_errs:?}"
    );

    // C10: Const-generic `Ring[4].cap() == Ring[8].cap()` must NOT prove `N == N`
    let c10_const_gen = r#"
module C10ConstGen

struct Ring[const N: Size]
  len: Size
end

impl[const N: Size] Ring[N]
  verified total def cap -> r: Size
ensures r == N
N
  end
end

verified total def bad_caps(a: Ring[4], b: Ring[8]) -> r: Bool
  ensures r == true
  a.cap == b.cap
end
"#;
    verify_program(&check_str(c10_const_gen).unwrap(), &VerifyOptions::default())
        .expect_err("C10: distinct const-generic instantiations MUST NOT prove equal");

    // C11: `do ... end` block mutating variable across iterations MUST havoc before checking body
    let c11_do_block = r#"
module C11DoBlock

def repeat_twice(n: Int64) -> Int64 = n

verified total def bad_do_block -> Int64
  x = 1
  repeat_twice(2) do
_ = 10 / x
x = 0
  end
  0
end
"#;
    verify_program(&check_str(c11_do_block).unwrap(), &VerifyOptions::default())
        .expect_err("C11: division inside repeated `do` block that zeroes `x` MUST fail");

    // C12: `while` loop with invariant whose `cond` mutates variable MUST havoc before body/exit
    let c12_while_cond_mut = r#"
module C12WhileCondMut

def zap_true!(mut x: Int64) -> Bool
  x = 0
  true
end

verified total def bad_while_cond -> Int64
  x = 1
  i = 0
  while i < 1 && zap_true!(mut x)
invariant x == 1 && i >= 0 && i <= 1
decreases 1 - i
i = i + 1
  end
  10 / x
end
"#;
    verify_program(&check_str(c12_while_cond_mut).unwrap(), &VerifyOptions::default())
        .expect_err("C12: mutating call in while condition MUST fail invariant preservation");

    // C13: `old(...)` inside `forall` must NOT unbind quantifier var `k`
    let c13_old_forall = r#"
module C13OldForall

verified total def bad_old_forall(mut a: FixedArray[Int64, 4])
  requires a[0] == 1 && a[1] == 2
  ensures  forall k in 0...2: a[k] == old(a[k])
  a[0] = 99
  a[1] = 1
end
"#;
    verify_program(&check_str(c13_old_forall).unwrap(), &VerifyOptions::default())
        .expect_err("C13: `old(a[k])` inside `forall k` MUST preserve quantifier var `k`");

    // C14: `arr[opt or return 0] = 1` early return inside LHS index MUST be modeled
    let c14_lhs_index = r#"
module C14LhsIndex

verified total def bad_lhs_index(mut arr: FixedArray[Int64, 4], opt: Int64?) -> r: Int64
  ensures r == 1
  arr[opt or return 0] = 1
  1
end
"#;
    verify_program(&check_str(c14_lhs_index).unwrap(), &VerifyOptions::default())
        .expect_err("C14: `or return 0` inside LHS index MUST fail `ensures r == 1`");

    // Audit: direct `Ffi.free` / `Mem.volatile_write_u64` outside `trusted` MUST be audited
    let audit_unsafe = r#"
module AuditUnsafeIntrinsic

def sneaky(p: RawPtr)
  Ffi.free(p)
  Mem.volatile_write_u64(p, 0_u64)
end
"#;
    let audit_rep = audit_program(&check_str(audit_unsafe).unwrap());
    assert!(
        audit_rep.entries.iter().any(|e| e.kind == "unsafe_intrinsic" && e.reason.contains("Ffi.free")),
        "dm audit MUST flag unchecked Ffi.free"
    );
    assert!(
        audit_rep.entries.iter().any(|e| e.kind == "unsafe_intrinsic" && e.reason.contains("Mem.volatile_write_u64")),
        "dm audit MUST flag unchecked Mem.volatile_write_u64"
    );

    // specs.lock: changing `spec def` body, `enum` variants, or `trusted` block MUST change specs_hash
    let s_base = r#"
module LockTest
enum E = A | B
spec def f(x: Int64) -> Int64 = x + 1
def g -> Int64
  trusted(reason: "ok") do
1
  end
end
"#;
    let s_spec_changed = s_base.replace("x + 1", "x + 2");
    let s_enum_changed = s_base.replace("A | B", "A | B | C");
    let s_trusted_changed = s_base.replace("\"ok\"", "\"tampered\"");
    let h_base = audit_program(&check_str(s_base).unwrap()).specs_hash;
    assert_ne!(h_base, audit_program(&check_str(&s_spec_changed).unwrap()).specs_hash);
    assert_ne!(h_base, audit_program(&check_str(&s_enum_changed).unwrap()).specs_hash);
    assert_ne!(h_base, audit_program(&check_str(&s_trusted_changed).unwrap()).specs_hash);
}

#[test]
fn verifier_supports_int128_and_uint128_soundly() {
    let valid_128 = r#"
module Verify128

verified total def safe_u128_div(a: UInt128, d: UInt64) -> res: UInt128
  requires d > 0
  ensures  res <= a
  a / d.to_u128
end

verified total def safe_i128_div(a: Int128, b: Int128) -> res: Int128
  requires b != 0
  requires !(a == Int128::MIN && b == -1)
  ensures  res == a / b
  a / b
end
"#;
    let rep = verify_program(&check_str(valid_128).unwrap(), &VerifyOptions::default())
        .expect("valid 128-bit contracts must verify");
    assert!(rep.theorems_proved > 0 && rep.verified);

    // Negative test: missing `!(a == Int128::MIN && b == -1)` guard MUST fail!
    let unsafe_i128_div = r#"
module UnsafeI128Div

verified total def bad_div(a: Int128, b: Int128) -> res: Int128
  requires b != 0
  ensures  res == a / b
  a / b
end
"#;
    verify_program(&check_str(unsafe_i128_div).unwrap(), &VerifyOptions::default())
        .expect_err("i128::MIN / -1 without guard MUST be rejected by verifier");
}

#[test]
fn verifier_gpu_kernel_bounds_positive_and_negative() {
    // Positive: guarded `gpu.id` with matching slice lengths MUST prove every VRAM read & write!
    let valid_kernel = r#"
module ValidGpuKernel

verified gpu kernel def vec_add_checked(
  a: GpuSlice[Float32],
  b: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && b.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[i] = a[i] + b[i]
end
"#;
    let rep = verify_program(&check_str(valid_kernel).unwrap(), &VerifyOptions::default())
        .expect("valid guarded GPU kernel must verify all GpuSlice bounds");
    assert!(rep.theorems_proved >= 3 && rep.verified);

    // Negative 1 (adversarial): forgetting `return if i >= n` MUST FAIL!
    let oob_missing_guard = r#"
module BadGpuNoGuard

verified gpu kernel def vec_add_oob(
  a: GpuSlice[Float32],
  b: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && b.len == n && out.len == n
  i = gpu.id
  out[i] = a[i] + b[i]
end
"#;
    verify_program(&check_str(oob_missing_guard).unwrap(), &VerifyOptions::default())
        .expect_err("unguarded GPU kernel VRAM access MUST be rejected by verifier");

    // Negative 2 (adversarial): off-by-one write `out[i + 1]` even WITH `i >= n` guard MUST FAIL!
    let oob_off_by_one = r#"
module BadGpuOffByOne

verified gpu kernel def vec_add_off_by_one(
  a: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && a.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[i + 1] = a[i]
end
"#;
    verify_program(&check_str(oob_off_by_one).unwrap(), &VerifyOptions::default())
        .expect_err("off-by-one GPU kernel write MUST be rejected by verifier");
}

#[test]
fn verifier_box_and_indirect_enum_positive_and_negative() {
    let valid_src = r#"
module VerifyBoxOk

indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)

verified total def safe_node_score(e: Expr, weight: Int64) -> r: Int64
  requires weight >= 1 && weight <= 10
  ensures  r >= 0
  match e
  when Expr::Lit(n)
    if n >= 0 then n / weight else 0 end
  when Expr::Add(_, _)
    100 / weight
  end
end

verified total def unbox_safe_div(b: Box[Int64], x: Int64) -> r: Int64
  requires b.value > 0 && x >= 0
  ensures  r >= 0
  x / b.value
end
"#;
    let rep = verify_program(&check_str(valid_src).unwrap(), &VerifyOptions::default())
        .expect("valid verified functions over indirect enum and Box[T] must pass");
    assert!(rep.theorems_proved >= 2 && rep.verified);

    // Negative 1 (adversarial): division by zero inside indirect enum match arm MUST fail!
    let bad_enum_div = r#"
module VerifyBoxBadDiv

indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)

verified total def bad_score(e: Expr, d: Int64) -> Int64
  match e
  when Expr::Lit(_) then 1
  when Expr::Add(_, _) then 10 / d
  end
end
"#;
    verify_program(&check_str(bad_enum_div).unwrap(), &VerifyOptions::default())
        .expect_err("unguarded division inside indirect enum match arm MUST be rejected");

    // Negative 2 (adversarial): Box[Int64] without `b.value > 0` guard MUST fail!
    let bad_box_div = r#"
module VerifyBoxBadUnbox

verified total def bad_unbox(b: Box[Int64], x: Int64) -> Int64
  x / b.value
end
"#;
    verify_program(&check_str(bad_box_div).unwrap(), &VerifyOptions::default())
        .expect_err("unguarded division by Box[Int64].value MUST be rejected");
}

#[test]
fn verifier_spec_audit_detects_vacuity_tautologies_and_adversarial_witnesses() {
    let opts = VerifyOptions {
        audit_specs: true,
        ..Default::default()
    };

    // 1. Vacuous `requires`: contradictory preconditions (`x > 10 && x < 5`)
    let vacuous_src = r#"
module AuditVacuous

verified total def impossible_pre(x: Int64) -> r: Int64
  requires x > 10 && x < 5
  ensures  r == 999
  0
end
"#;
    let out = verify_program(&check_str(vacuous_src).unwrap(), &opts)
        .expect("vacuous contract passes proof vacuously, then spec_audit catches it");
    let sa = out.spec_audit.expect("spec_audit report must be present");
    assert!(
        sa.has_vacuous(),
        "spec_audit MUST flag contradictory `requires x > 10 && x < 5` as vacuous: {sa:?}"
    );

    // 2. Tautological `ensures` on pure fn (`r >= 0` for UInt64) AND on MVS `mut` fn (`old(a.bal) >= 0`)
    let taut_src = r#"
module AuditTaut

struct Boxed
  bal: UInt64
end

verified total def trivial_u64(x: UInt64) -> r: UInt64
  ensures r >= 0
  x
end

verified total def trivial_mut(mut b: Boxed)
  ensures old(b.bal) >= 0
  b.bal = 1
end
"#;
    let out = verify_program(&check_str(taut_src).unwrap(), &opts).unwrap();
    let sa = out.spec_audit.unwrap();
    assert!(!sa.has_vacuous());
    let taut_fns: Vec<&str> = sa
        .findings
        .iter()
        .filter(|f| f.kind == crate::SpecAuditKind::TautologicalEnsures)
        .map(|f| f.fn_name.as_str())
        .collect();
    assert!(
        taut_fns.contains(&"trivial_u64") && taut_fns.contains(&"trivial_mut"),
        "both pure and mut tautological postconditions MUST be flagged: {taut_fns:?}"
    );

    // 3. Non-vacuous, non-tautological spec with slack -> clean findings + adversarial witnesses
    let slack_src = r#"
module AuditSlack

verified total def loose_inc(x: Int64) -> r: Int64
  requires x >= 0 && x < 100
  ensures  r > x
  x + 1
end
"#;
    let out = verify_program(&check_str(slack_src).unwrap(), &opts).unwrap();
    let sa = out.spec_audit.unwrap();
    assert!(
        sa.findings.is_empty(),
        "sound non-tautological spec should have 0 audit findings: {:?}",
        sa.findings
    );
    assert!(
        !sa.witnesses.is_empty(),
        "spec_audit should synthesize adversarial boundary witnesses allowed by `r > x`"
    );
    assert!(
        sa.witnesses.iter().any(|w| w.probe_label == "max_i64_output" || w.probe_label == "large_output"),
        "loose `r > x` contract should expose extreme output witness: {:?}",
        sa.witnesses
    );
}

#[test]
fn verifier_gpu_barrier_convergence_and_data_race_positive_and_negative() {
    // Positive 1: uniform barrier before divergent return + injective write `out[i]`
    let good_gpu = r#"
module GoodGpuConcurrency

verified gpu kernel def uniform_barrier_and_injective(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  gpu.barrier!
  if gpu.block_id == 0
    gpu.barrier!
  end
  i = gpu.id
  return if i >= n
  out[i] = x[i]
  out[i] = x[i]
end

verified gpu kernel def strided_injective(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && n <= 1000000 && x.len == n && out.len == n * 2
  i = gpu.id
  return if i >= n
  out[i * 2] = x[i]
end
"#;
    let rep = verify_program(&check_str(good_gpu).unwrap(), &VerifyOptions::default())
        .expect("uniform GPU barriers and injective writes must verify cleanly");
    assert!(rep.verified && rep.theorems_proved >= 4);

    // Negative 1 (adversarial): `gpu.barrier!` AFTER divergent early `return if gpu.id >= n` -> DEADLOCK!
    let bad_barrier_after_return = r#"
module BadGpuBarrierReturn

verified gpu kernel def deadlock_after_return(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  gpu.barrier!
  out[i] = x[i]
end
"#;
    let errs = verify_program(&check_str(bad_barrier_after_return).unwrap(), &VerifyOptions::default())
        .expect_err("gpu.barrier! after thread-divergent early return MUST be rejected");
    assert!(
        errs.iter().any(|d| d.code.as_deref() == Some("V0014")),
        "expected V0014 divergent barrier diagnostic, got: {errs:?}"
    );

    // Negative 2 (adversarial): `gpu.barrier!` inside `if gpu.thread_id < 16` -> DEADLOCK!
    let bad_barrier_if = r#"
module BadGpuBarrierIf

verified gpu kernel def deadlock_in_if(
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && out.len == n
  if gpu.thread_id < 16
    gpu.barrier!
  end
end
"#;
    let errs = verify_program(&check_str(bad_barrier_if).unwrap(), &VerifyOptions::default())
        .expect_err("gpu.barrier! inside thread-divergent if MUST be rejected");
    assert!(errs.iter().any(|d| d.code.as_deref() == Some("V0014")));

    // Negative 3 (adversarial): constant index write `out[0] = ...` -> DATA RACE!
    let bad_race_const = r#"
module BadGpuRaceConst

verified gpu kernel def race_on_zero(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 1 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[0] = x[i]
end
"#;
    let errs = verify_program(&check_str(bad_race_const).unwrap(), &VerifyOptions::default())
        .expect_err("writing out[0] from all threads MUST fail data-race check");
    assert!(
        errs.iter().any(|d| d.code.as_deref() == Some("V0015")),
        "expected V0015 GPU data race diagnostic, got: {errs:?}"
    );

    // Negative 4 (adversarial): non-injective `out[i / 2]` -> DATA RACE!
    let bad_race_div = r#"
module BadGpuRaceDiv

verified gpu kernel def race_div_two(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 2 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  out[i / 2] = x[i]
end
"#;
    let errs = verify_program(&check_str(bad_race_div).unwrap(), &VerifyOptions::default())
        .expect_err("non-injective out[i / 2] write MUST fail data-race check");
    assert!(errs.iter().any(|d| d.code.as_deref() == Some("V0015")));

    // Negative 5 (adversarial): cross-write overlap `out[i]` and `out[i + 1]` -> DATA RACE!
    let bad_race_cross = r#"
module BadGpuRaceCross

verified gpu kernel def race_neighbor(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 2 && n <= 1000000 && x.len == n && out.len == n + 1
  i = gpu.id
  return if i >= n
  out[i] = x[i]
  out[i + 1] = x[i]
end
"#;
    let errs = verify_program(&check_str(bad_race_cross).unwrap(), &VerifyOptions::default())
        .expect_err("overlapping neighbor writes out[i] and out[i + 1] MUST fail data-race check");
    assert!(errs.iter().any(|d| d.code.as_deref() == Some("V0015")));
}

#[test]
fn verifier_proof_cache_soundness_and_adversarial_invalidation() {
    let dir = std::env::temp_dir().join(format!("dm_verify_cache_sound_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let opts = VerifyOptions {
        cache_dir: Some(dir.clone()),
        ..VerifyOptions::default()
    };

    // 1. Valid verified program populates proof cache cleanly
    let valid_src = r#"
module ProofCacheSound

verified total def bump(x: Int64) -> r: Int64
  requires x >= 0 && x <= 100
  ensures r == x + 1
  x + 1
end

verified total def caller(x: Int64) -> r: Int64
  requires x >= 0 && x <= 100
  ensures r >= 2
  bump(x) + 1
end
"#;
    let out1 = verify_program(&check_str(valid_src).unwrap(), &opts)
        .expect("valid program must verify");
    assert!(out1.verified);
    let proof_files: Vec<_> = std::fs::read_dir(dir.join("verify"))
        .unwrap()
        .flatten()
        .collect();
    assert!(!proof_files.is_empty(), "expected proof cache files on disk");

    // 2. Re-verifying identical program hits cache and passes
    let out2 = verify_program(&check_str(valid_src).unwrap(), &opts)
        .expect("cached re-verify must pass");
    assert_eq!(out1.theorems_proved, out2.theorems_proved);

    // 3. Adversarial negative #1: weaken callee `bump` ensures so `caller`'s postcondition breaks!
    //    Caller's own code is UNTOUCHED, yet its cached proof MUST be invalidated and FAIL!
    let broken_callee = r#"
module ProofCacheSound

verified total def bump(x: Int64) -> r: Int64
  requires x >= 0 && x <= 100
  ensures r >= 0
  x
end

verified total def caller(x: Int64) -> r: Int64
  requires x >= 0 && x <= 100
  ensures r >= 2
  bump(x) + 1
end
"#;
    verify_program(&check_str(broken_callee).unwrap(), &opts)
        .expect_err("mutating callee ensures MUST invalidate caller cached proof and FAIL");

    // 4. Adversarial negative #2: corrupt ONLY the body while keeping `ensures r == x + 1`
    let broken_body = valid_src.replace("\n  x + 1\n", "\n  x + 2\n");
    assert_ne!(broken_body, valid_src);
    verify_program(&check_str(&broken_body).unwrap(), &opts)
        .expect_err("mutating body MUST invalidate proof cache and FAIL");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn all_modules_resolves_same_module_siblings_and_local_aliases_across_packages() {
    use demantoid_typeck::{load_and_check_with_cfg, CfgContext};

    let dir = std::env::temp_dir().join(format!(
        "dm_all_mods_cross_pkg_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    let _ = std::fs::create_dir_all(dir.join("pkg_a"));
    let _ = std::fs::create_dir_all(dir.join("pkg_b"));

    // pkg_a/constants.dm and pkg_b/constants.dm are BOTH imported as `c` in their
    // respective packages, with DIFFERENT contracts and constants!
    std::fs::write(
        dir.join("pkg_a/constants.dm"),
        r#"module PkgAConsts

pub const HDR_BYTES: UInt64 = 32_u64

pub verified total def align_up_8(n: UInt64) -> res: UInt64
  requires n <= 262144_u64
  ensures  res >= n && res < n + 8_u64
  ensures  (res % 8_u64) == 0_u64 && res <= 262144_u64
  ((n + 7_u64) / 8_u64) * 8_u64
end
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("pkg_b/constants.dm"),
        r#"module PkgBConsts

pub const HDR_BYTES: UInt64 = 64_u64

pub verified total def align_up_8(n: UInt64) -> res: UInt64
  requires n <= 1024_u64
  ensures  res >= n && res < n + 8_u64
  ensures  (res % 8_u64) == 0_u64 && res <= 1024_u64
  ((n + 7_u64) / 8_u64) * 8_u64
end
"#,
    )
    .unwrap();

    // Both pkg_a/layout.dm and pkg_b/opcodes.dm define `shm_packet_total_len`!
    // Furthermore, `packet_pad_bytes` is placed BEFORE `forward_helper` to exercise
    // Pass 1a forward-reference resolution inside an imported module.
    std::fs::write(
        dir.join("pkg_a/layout.dm"),
        r#"module PkgALayout

import constants as c

pub verified total def packet_pad_bytes(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 262112_u64
  ensures  res < 8_u64 && c.HDR_BYTES + payload_len + res == shm_packet_total_len(payload_len)
  shm_packet_total_len(payload_len) - (c.HDR_BYTES + payload_len)
end

pub verified total def shm_packet_total_len(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 262112_u64
  ensures  res >= c.HDR_BYTES + payload_len && res < c.HDR_BYTES + payload_len + 8_u64
  ensures  (res % 8_u64) == 0_u64 && res <= 262144_u64
  c.align_up_8(c.HDR_BYTES + payload_len)
end
"#,
    )
    .unwrap();

    std::fs::write(
        dir.join("pkg_b/opcodes.dm"),
        r#"module PkgBOpcodes

import constants as c

pub verified total def shm_packet_total_len(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 960_u64
  ensures  res >= c.HDR_BYTES + payload_len && res < c.HDR_BYTES + payload_len + 8_u64
  ensures  (res % 8_u64) == 0_u64 && res <= 1024_u64
  c.align_up_8(c.HDR_BYTES + payload_len)
end

pub verified total def op_pad(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 960_u64
  ensures  res < 8_u64 && c.HDR_BYTES + payload_len + res == shm_packet_total_len(payload_len)
  shm_packet_total_len(payload_len) - (c.HDR_BYTES + payload_len)
end
"#,
    )
    .unwrap();

    // Root also defines a same-named `shm_packet_total_len` with a DIFFERENT contract!
    std::fs::write(
        dir.join("main.dm"),
        r#"module RootPkg

import pkg_a.layout as lay
import pkg_b.opcodes as op

pub verified total def shm_packet_total_len(x: UInt64) -> res: UInt64
  requires x <= 100_u64
  ensures  res == x + 1_u64
  x + 1_u64
end

pub verified total def main_check(x: UInt64) -> res: UInt64
  requires x <= 100_u64
  ensures  res < 16_u64
  lay.packet_pad_bytes(x) + op.op_pad(x)
end
"#,
    )
    .unwrap();

    let checked = load_and_check_with_cfg(&dir.join("main.dm"), None, &CfgContext::host())
        .expect("cross-package project must typecheck");
    let opts = VerifyOptions {
        all_modules: true,
        ..VerifyOptions::default()
    };
    let out = verify_program(&checked, &opts)
        .expect("--all-modules must resolve same-module siblings & per-module aliases cleanly");
    assert!(out.verified && out.theorems_proved >= 6);

    // Adversarial soundness negative: weaken pkg_a/layout.dm's sibling `shm_packet_total_len`
    // so `packet_pad_bytes` is NO LONGER provable; it must NOT leak root's or pkg_b's summary!
    std::fs::write(
        dir.join("pkg_a/layout.dm"),
        r#"module PkgALayout

import constants as c

pub verified total def packet_pad_bytes(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 262112_u64
  ensures  res < 8_u64
  shm_packet_total_len(payload_len) - (c.HDR_BYTES + payload_len)
end

pub verified total def shm_packet_total_len(payload_len: UInt64) -> res: UInt64
  requires payload_len <= 262112_u64
  ensures  res <= 262144_u64
  0_u64
end
"#,
    )
    .unwrap();

    let bad_checked = load_and_check_with_cfg(&dir.join("main.dm"), None, &CfgContext::host())
        .expect("weakened cross-package project must typecheck");
    verify_program(&bad_checked, &opts)
        .expect_err("broken sibling contract in imported module MUST fail --all-modules");

    let _ = std::fs::remove_dir_all(&dir);
}
