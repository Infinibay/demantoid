use crate::*;
use demantoid_typeck::check_str;

#[test]
fn native_verifier_proves_bitwise_masks_shifts_and_rejects_unsound_signed_mask() {
    let ok_src = r#"
module BitwiseVerify

verified total def low_byte(x: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  x & 255
end

verified total def page_aligned_via_mask(addr: UInt64) -> res: Bool
  ensures res == ((addr % 4096) == 0)

  (addr & 4095) == 0
end

verified total def div8_via_shr(x: UInt64) -> res: UInt64
  ensures res == x / 8 && res * 8 <= x

  x >> 3
end

verified total def mul4_via_shl(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000000
  ensures  res == x * 4 && (res % 4) == 0

  x << 2
end
"#;
    let checked = check_str(ok_src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove bitwise mask/shift identities");
    assert!(outcome.is_verified());
    // 4 ensures + 2 shift-width bounds checks (`x >> 3`, `x << 2`)
    assert_eq!(outcome.theorems_proved, 6);
    assert!(outcome.certificate().contains("[PROVED]"));

    // Negative test: for signed `x` that may be negative, `(x & 255) == (x % 256)` is FALSE (`-1 & 255 = 255 != -1`)!
    let bad_signed_mask = r#"
module BadSignedMask

verified total def bad_mask_mod(x: Int64) -> res: Int64
  ensures res == x % 256

  x & 255
end
"#;
    let bad_checked = check_str(bad_signed_mask).expect("typecheck ok");
    verify_program(&bad_checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject signed `(x & 255) == (x % 256)` when x can be negative!");

    // Negative test: `x & 255` is NOT `<= 254`!
    let bad_bound = r#"
module BadMaskBound

verified total def bad_low_byte(x: Int64) -> res: Int64
  ensures res <= 254

  x & 255
end
"#;
    let bad_checked2 = check_str(bad_bound).expect("typecheck ok");
    verify_program(&bad_checked2, &VerifyOptions::default())
        .expect_err("native verifier MUST reject `x & 255 <= 254`!");
}

#[test]
fn native_verifier_checks_call_site_requires_and_unfolds_verified_helpers() {
    let ok_src = r#"
module HelperVerify

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500 && res * 2 <= x

  x / 2
end

verified total def caller_ok(n: Int64) -> res: Int64
  requires n >= 0 && n <= 500
  ensures  res >= 0 && res <= 500

  checked_half(n * 2)
end
"#;
    let checked = check_str(ok_src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("valid helper call satisfies call-site requires and postcondition");
    assert!(outcome.is_verified());
    // checked_half: 1 div_safe + 1 ensures; caller_ok: 1 call_req + 1 ensures = 4
    assert_eq!(outcome.theorems_proved, 5); // includes arithmetic overflow check

    let bad_caller = r#"
module BadHelperCall

verified total def checked_half(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000
  ensures  res >= 0 && res <= 500

  x / 2
end

verified total def caller_bad(n: Int64) -> res: Int64
  requires n >= 0 && n <= 600
  ensures  res >= 0

  checked_half(n * 2)
end
"#;
    let bad_checked = check_str(bad_caller).expect("typecheck ok");
    let err = verify_program(&bad_checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject violated call-site requires!");
    assert!(err[0].message.contains("call precondition"));
    assert!(err[0].message.contains("checked_half"));
}

#[test]
fn native_verifier_soundness_for_negative_tmod_divisibility_and_nonlinear_bounds() {
    // 1. Proves nonlinear percentile bound WITHOUT clamping!
    let ok_src = r#"
module NonlinearAndNegMod

verified total def unclamped_percentile(p: Int64, n: Int64) -> res: Int64
  requires p >= 0 && p <= 100 && n > 0 && n <= 1000000
  ensures  res >= 0 && res < n

  (p * (n - 1)) / 100
end

verified total def neg_mod_sign(x: Int64) -> res: Int64
  requires x <= 0
  ensures  res <= 0 && res > -4

  x % 4
end

verified total def div400_implies_div4(y: Int64) -> res: Int64
  requires y >= 0 && (y % 400) == 0
  ensures  res == 0

  y % 4
end
"#;
    let checked = check_str(ok_src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove unclamped percentile, negative tmod sign, and divisibility");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 8); // includes arithmetic overflow checks // 3 div_safe + 3 ensures

    // 2. Rejects false `x % 4 >= 0` when x can be negative!
    let bad_neg_mod = r#"
module BadNegMod

verified total def bad_mod(x: Int64) -> res: Int64
  ensures res >= 0

  x % 4
end
"#;
    let bad1 = check_str(bad_neg_mod).expect("typecheck ok");
    verify_program(&bad1, &VerifyOptions::default())
        .expect_err("native verifier MUST reject `x % 4 >= 0` when x can be negative!");

    // 3. Rejects false divisibility implication `(y % 4) == 0 ==> (y % 8) == 0`!
    let bad_divis = r#"
module BadDivisibility

verified total def bad_div4_div8(y: Int64) -> res: Int64
  requires y >= 0 && (y % 4) == 0
  ensures  res == 0

  y % 8
end
"#;
    let bad2 = check_str(bad_divis).expect("typecheck ok");
    verify_program(&bad2, &VerifyOptions::default())
        .expect_err("native verifier MUST reject `(y % 4) == 0 ==> (y % 8) == 0`!");

    // 4. Rejects false nonlinear sign claim `x * y >= 0` when signs can differ!
    let bad_mul = r#"
module BadMulSign

verified total def bad_prod(x: Int64, y: Int64) -> res: Int64
  requires x >= -10 && x <= 10 && y >= -10 && y <= 10
  ensures  res >= 0

  x * y
end
"#;
    let bad3 = check_str(bad_mul).expect("typecheck ok");
    verify_program(&bad3, &VerifyOptions::default())
        .expect_err("native verifier MUST reject `x * y >= 0` when signs can differ!");
}

#[test]
fn vir_substitute_avoids_variable_capture_in_let_and_inlining() {
    use crate::vir::VirExpr;
    use std::collections::HashMap;

    // Direct test: (let x = 10; x + y)[y := x] must alpha-rename `x` so `y` is NOT captured!
    let expr = VirExpr::Let {
        name: "x".to_string(),
        val: Box::new(VirExpr::int(10)),
        body: Box::new(VirExpr::add(
            VirExpr::Var("x".to_string()),
            VirExpr::Var("y".to_string()),
        )),
    };
    let mut subst = HashMap::new();
    subst.insert("y".to_string(), VirExpr::Var("x".to_string()));
    let res = expr.substitute(&subst);
    match res {
        VirExpr::Let { name, body, .. } => {
            assert_ne!(name, "x", "bound var must be alpha-renamed to avoid capture");
            assert_eq!(
                *body,
                VirExpr::add(VirExpr::Var(name), VirExpr::Var("x".to_string()))
            );
        }
        other => panic!("expected Let, got {other:?}"),
    }

    // End-to-end: helper binds local `x = 10`, caller passes its own parameter `x`!
    let ok_src = r#"
module CaptureAvoidOk

verified total def add_ten(y: Int64) -> res: Int64
  requires y <= Int64::MAX - 10
  x = 10
  x + y
end

verified total def caller_ok(x: Int64) -> res: Int64
  requires x <= Int64::MAX - 10
  ensures res == x + 10
  add_ten(x)
end
"#;
    let ok_checked = check_str(ok_src).expect("typecheck ok");
    let outcome = verify_program(&ok_checked, &VerifyOptions::default())
        .expect("capture-avoiding inlining should prove caller_ok");
    assert!(outcome.is_verified());

    let bad_src = r#"
module CaptureAvoidBad

verified total def add_ten(y: Int64) -> res: Int64
  x = 10
  x + y
end

verified total def caller_bad(x: Int64) -> res: Int64
  ensures res == 20
  add_ten(x)
end
"#;
    let bad_checked = check_str(bad_src).expect("typecheck ok");
    verify_program(&bad_checked, &VerifyOptions::default())
        .expect_err("add_ten(x) MUST NOT capture x and falsely prove res == 20!");
}

#[test]
fn verifier_handles_early_return_and_mutations_in_if_and_match() {
    // Negative: early return inside non-last `if` MUST NOT be skipped!
    let bad_early_ret = r#"
module BadEarlyRetIf

verified total def sneaky_ret(x: Int64) -> res: Int64
  ensures res == 1

  if x == 0
return 999
  end
  1
end
"#;
    verify_program(&check_str(bad_early_ret).unwrap(), &VerifyOptions::default())
        .expect_err("early return inside non-last `if` MUST be modeled!");

    // Positive: early return inside `if` guards subsequent division and proves ensures!
    let ok_early_ret = r#"
module OkEarlyRetIf

verified total def guarded_by_if_ret(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures (b == 0 ==> res == 0)
  ensures (b != 0 ==> res == a / b)

  if b == 0
return 0
  end
  a / b
end
"#;
    let outcome = verify_program(&check_str(ok_early_ret).unwrap(), &VerifyOptions::default())
        .expect("early return in if should guard division and prove ensures");
    assert!(outcome.is_verified());

    // Negative: mutation of `mut` param inside `if` MUST NOT be dropped!
    let bad_if_mut = r#"
module BadIfMut

struct Wallet
  balance: UInt64
end

verified total def sneaky_mut!(mut w: Wallet, flag: Bool)
  ensures w.balance == old(w.balance)

  if flag
w.balance += 100
  end
end
"#;
    verify_program(&check_str(bad_if_mut).unwrap(), &VerifyOptions::default())
        .expect_err("mutation of mut param inside `if` MUST NOT be ignored!");

    // Positive: mutation of `mut` param inside `if` + return value binding!
    let ok_if_mut = r#"
module OkIfMut

struct Wallet
  balance: UInt64
end

verified total def maybe_credit!(mut w: Wallet, flag: Bool) -> res: UInt64
  requires w.balance <= UInt64::MAX - 10
  ensures (flag ==> w.balance == old(w.balance) + 10)
  ensures (!flag ==> w.balance == old(w.balance))
  ensures res == w.balance

  if flag
w.balance += 10
  end
  w.balance
end
"#;
    let outcome = verify_program(&check_str(ok_if_mut).unwrap(), &VerifyOptions::default())
        .expect("conditional mut update + return binding should prove");
    assert!(outcome.is_verified());

    // Negative: mutation inside `if` setting divisor to 0 MUST fail div_safe!
    let bad_if_div = r#"
module BadIfDiv

verified total def div_after_if_mut(x: Int64, flag: Bool) -> res: Int64
  d = 1
  if flag
d = 0
  end
  x / d
end
"#;
    verify_program(&check_str(bad_if_div).unwrap(), &VerifyOptions::default())
        .expect_err("divisor mutated to 0 inside `if` MUST fail div_safe!");

    // Positive: divisor set to safe nonzero values in both branches passes!
    let ok_if_div = r#"
module OkIfDiv

verified total def div_after_safe_if(x: Int64, flag: Bool) -> res: Int64
  d = 1
  if flag
d = 2
  else
d = 3
  end
  x / d
end
"#;
    verify_program(&check_str(ok_if_div).unwrap(), &VerifyOptions::default())
        .expect("divisor set to 2 or 3 across branches should pass div_safe");

    // Negative: mutation inside `match` setting divisor to 0 MUST fail div_safe!
    let bad_match_mut_div = r#"
module BadMatchMutDiv

verified total def div_after_match_mut(x: Int64, mode: Int64) -> res: Int64
  d = 1
  match mode
  when 0
d = 0
  when _
d = 2
  end
  x / d
end
"#;
    verify_program(&check_str(bad_match_mut_div).unwrap(), &VerifyOptions::default())
        .expect_err("divisor mutated to 0 inside `match` MUST fail div_safe!");
}

#[test]
fn verifier_handles_while_and_for_loops_soundly() {
    // Negative: while loop modifying local MUST NOT be skipped!
    let bad_while_ensures = r#"
module BadWhileEnsures

verified total def loop_modifies_y() -> res: Int64
  ensures res == 0

  y = 0
  while y < 10
y += 1
  end
  y
end
"#;
    verify_program(&check_str(bad_while_ensures).unwrap(), &VerifyOptions::default())
        .expect_err("while loop modifying y MUST NOT falsely prove res == 0!");

    // Negative: division by zero inside while loop MUST be checked!
    let bad_while_div = r#"
module BadWhileDiv

verified total def div_in_while(x: Int64) -> res: Int64
  y = x
  while y > 0
_z = 1 / 0
y -= 1
  end
  0
end
"#;
    verify_program(&check_str(bad_while_div).unwrap(), &VerifyOptions::default())
        .expect_err("division by zero inside while loop MUST fail verification!");

    // Negative: `for` shadowing outer `i = 1` with `0..10` MUST fail div_safe!
    let bad_for_shadow = r#"
module BadForShadow

verified total def div_by_for_var(x: Int64) -> res: Int64
  requires x >= 0
  i = 1
  for i in 0..10
_z = x / i
  end
  0
end
"#;
    verify_program(&check_str(bad_for_shadow).unwrap(), &VerifyOptions::default())
        .expect_err("for loop var `0..10` shadowing `i = 1` MUST fail div_safe at i = 0!");

    // Positive: `for i in 1..10` excludes 0 and -1 so `x / i` is safe!
    let ok_for_range = r#"
module OkForRange

verified total def safe_for_div(x: Int64) -> res: Int64
  for i in 1..10
_z = x / i
  end
  0
end
"#;
    verify_program(&check_str(ok_for_range).unwrap(), &VerifyOptions::default())
        .expect("for i in 1..10 excludes 0 and -1 so x / i should prove safe");

    // Negative: loop-carried mutation inside `for` MUST fail div_safe!
    let bad_for_carried = r#"
module BadForCarried

verified total def div_loop_carried(x: Int64) -> res: Int64
  d = 1
  for i in 1..10
_z = x / d
d = 0
  end
  0
end
"#;
    verify_program(&check_str(bad_for_carried).unwrap(), &VerifyOptions::default())
        .expect_err("loop-carried mutation `d = 0` inside `for` MUST fail div_safe!");

    // Negative: post-loop mutation inside `for` MUST fail div_safe!
    let bad_for_post = r#"
module BadForPost

verified total def div_post_for(x: Int64) -> res: Int64
  d = 1
  for i in 1..10
d = 0
  end
  x / d
end
"#;
    verify_program(&check_str(bad_for_post).unwrap(), &VerifyOptions::default())
        .expect_err("mutation `d = 0` inside `for` MUST fail subsequent `x / d`!");
}

#[test]
fn verifier_handles_mut_params_locals_ret_binding_and_mut_calls() {
    // Positive: local binding before mut update + return value binding!
    let ok_src = r#"
module OkMutLocals

struct Account
  balance: UInt64
end

verified total def add_twice!(mut a: Account, x: UInt64) -> res: UInt64
  requires a.balance <= UInt64::MAX - x - x
  requires x <= 1000000
  ensures a.balance == old(a.balance) + 2 * x
  ensures res == a.balance

  d = x + x
  a.balance += d
  a.balance
end
"#;
    let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
        .expect("local binding before mut update + ret binding should prove");
    assert!(outcome.is_verified());

    // Negative: reassigning non-mut param `x = 999` before `a.balance += x` MUST NOT prove `old + x`!
    let bad_shadow = r#"
module BadMutShadow

struct Account
  balance: Int64
end

verified total def shadow_bug!(mut a: Account, x: Int64)
  ensures a.balance == old(a.balance) + x

  x = 999
  a.balance += x
end
"#;
    verify_program(&check_str(bad_shadow).unwrap(), &VerifyOptions::default())
        .expect_err("reassigning local param `x = 999` MUST NOT satisfy `old(a.balance) + x`!");

    // Negative: mut function returning wrong value MUST fail `ensures res == ...`!
    let bad_ret = r#"
module BadMutRet

struct Account
  balance: UInt64
end

verified total def bad_ret!(mut a: Account) -> res: UInt64
  ensures res == 42

  a.balance = 42
  0
end
"#;
    verify_program(&check_str(bad_ret).unwrap(), &VerifyOptions::default())
        .expect_err("mut function returning 0 MUST fail `ensures res == 42`!");

    // Negative: calling a mut helper MUST havoc `w` and MUST NOT inject contradictory ensures!
    let bad_mut_call = r#"
module BadMutCall

struct Wallet
  balance: UInt64
end

verified total def debit!(mut w: Wallet, amt: UInt64) -> res: UInt64
  requires w.balance >= amt
  ensures  w.balance == old(w.balance) - amt
  ensures  res == w.balance

  w.balance -= amt
  w.balance
end

verified total def bogus_after_mut_call!(mut w: Wallet, amt: UInt64) -> res: Int64
  requires w.balance >= amt
  ensures  res == 999999

  _r = debit!(mut w, amt)
  0
end
"#;
    verify_program(&check_str(bad_mut_call).unwrap(), &VerifyOptions::default())
        .expect_err("calling a mut-param verified fn MUST NOT inject contradictory ensures!");

    // Negative: calling debit! twice with only `w.balance >= amt` MUST fail second call requires!
    let bad_double_debit = r#"
module BadDoubleDebit

struct Wallet
  balance: UInt64
end

verified total def debit!(mut w: Wallet, amt: UInt64)
  requires w.balance >= amt
  ensures  w.balance == old(w.balance) - amt

  w.balance -= amt
end

verified total def double_debit!(mut w: Wallet, amt: UInt64)
  requires w.balance >= amt

  debit!(mut w, amt)
  debit!(mut w, amt)
end
"#;
    verify_program(&check_str(bad_double_debit).unwrap(), &VerifyOptions::default())
        .expect_err("second debit!(mut w, amt) after havocing w MUST fail requires!");
}

#[test]
fn verifier_checks_short_circuit_nested_exprs_and_fallbacks() {
    // Positive: short-circuit `&&` and `||` guard division on RHS!
    let ok_sc = r#"
module OkShortCircuit

verified total def guarded_and(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)

  b != 0 && (a / b) > 0
end

verified total def guarded_or(a: Int64, b: Int64) -> res: Bool
  requires !(a == Int64::MIN && b == -1)

  b == 0 || (a / b) > 0
end
"#;
    let outcome = verify_program(&check_str(ok_sc).unwrap(), &VerifyOptions::default())
        .expect("short-circuit && and || should guard RHS division");
    assert!(outcome.is_verified());

    // Negative: division by zero inside Index, OrControl, and Defer MUST fail!
    let bad_index_div = r#"
module BadIndexDiv

verified total def idx_div(arr: Array[Int64], b: Int64) -> res: Int64
  arr[10 / b]
end
"#;
    verify_program(&check_str(bad_index_div).unwrap(), &VerifyOptions::default())
        .expect_err("unguarded division inside index expression MUST fail!");

    let bad_or_ret = r#"
module BadOrRet

verified total def or_ret_sneaky(opt: Int64?) -> res: Int64
  ensures res == 1

  _x = opt or return 999
  1
end
"#;
    verify_program(&check_str(bad_or_ret).unwrap(), &VerifyOptions::default())
        .expect_err("`opt or return 999` MUST NOT falsely prove `ensures res == 1`!");

    let bad_tuple_assign = r#"
module BadTupleAssign

verified total def tuple_zero_div(x: Int64) -> res: Int64
  a = 1
  b = 1
  a, b = (0, 2)
  x / a
end
"#;
    verify_program(&check_str(bad_tuple_assign).unwrap(), &VerifyOptions::default())
        .expect_err("tuple assignment setting divisor to 0 MUST fail div_safe!");

    // Negative: `x in arr` fallback MUST NOT be `Bool(false)`!
    let bad_in_arr = r#"
module BadInArr

verified total def fake_not_in(x: Int64, arr: Array[Int64]) -> res: Bool
  ensures !res

  x in arr
end
"#;
    verify_program(&check_str(bad_in_arr).unwrap(), &VerifyOptions::default())
        .expect_err("`x in arr` MUST NOT lower to Bool(false) and prove `!(x in arr)`!");

    let bad_in_div = r#"
module BadInDiv

verified total def div_under_in(x: Int64, arr: Array[Int64]) -> res: Int64
  if x in arr
1 / 0
  else
0
  end
end
"#;
    verify_program(&check_str(bad_in_div).unwrap(), &VerifyOptions::default())
        .expect_err("`if x in arr { 1 / 0 }` MUST NOT be proved vacuously safe!");

    // Negative: enum match MUST NOT take first arm unconditionally!
    let bad_enum_match = r#"
module BadEnumMatch

enum Color = Red | Blue

verified total def color_code(c: Color) -> res: Int64
  ensures res == 1

  match c
  when Color::Red
1
  when Color::Blue
2
  end
end
"#;
    verify_program(&check_str(bad_enum_match).unwrap(), &VerifyOptions::default())
        .expect_err("enum match MUST NOT take first arm unconditionally!");

    // Negative: `if x = opt` (IfCond::Binding) MUST NOT alias outer `x = 1`!
    let bad_if_bind = r#"
module BadIfBind

verified total def if_bind_shadow(opt: Int64?) -> res: Int64
  x = 1
  if x = opt
10 / x
  else
0
  end
end
"#;
    verify_program(&check_str(bad_if_bind).unwrap(), &VerifyOptions::default())
        .expect_err("`if x = opt` MUST havoc `x` and fail `10 / x`!");
}

#[test]
fn verifier_checks_recursion_named_args_methods_and_return_refinements() {
    // Negative: recursive call violating `requires` MUST fail!
    let bad_rec_req = r#"
module BadRecReq

verified total def bad_rec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res >= 0

  if n == 0
0
  else
bad_rec(n - 10)
  end
end
"#;
    verify_program(&check_str(bad_rec_req).unwrap(), &VerifyOptions::default())
        .expect_err("recursive call violating `requires n >= 0` MUST fail!");

    // Negative: recursive fn without `decreases` MUST fail (prevents circular `ensures false`)!
    let bad_rec_no_dec = r#"
module BadRecNoDec

verified total def circular_proof(n: Int64) -> res: Int64
  requires n >= 0
  ensures res == 42

  circular_proof(n)
end
"#;
    verify_program(&check_str(bad_rec_no_dec).unwrap(), &VerifyOptions::default())
        .expect_err("recursive verified fn without `decreases` MUST fail!");

    // Positive: well-founded recursive fn WITH `decreases n` passes!
    let ok_rec = r#"
module OkRec

verified total def count_down(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res == 0

  if n == 0
0
  else
count_down(n - 1)
  end
end
"#;
    let outcome = verify_program(&check_str(ok_rec).unwrap(), &VerifyOptions::default())
        .expect("well-founded recursive fn with decreases should verify");
    assert!(outcome.is_verified());

    // Negative: non-decreasing `decreases n` MUST fail!
    let bad_rec_dec = r#"
module BadRecDec

verified total def bad_dec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  ensures res == 0

  if n == 0
0
  else
bad_dec(n)
  end
end
"#;
    verify_program(&check_str(bad_rec_dec).unwrap(), &VerifyOptions::default())
        .expect_err("non-decreasing recursive call MUST fail `decreases` check!");

    // Negative: named arguments swapped MUST check the right parameter!
    let bad_named_args = r#"
module BadNamedArgs

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  a / b
end

verified total def call_bad() -> res: Int64
  div_req(b: 0, a: 10)
end
"#;
    verify_program(&check_str(bad_named_args).unwrap(), &VerifyOptions::default())
        .expect_err("swapped named args `div_req(b: 0, a: 10)` MUST fail `requires b != 0`!");

    // Positive: valid swapped named args passes!
    let ok_named_args = r#"
module OkNamedArgs

verified total def div_req(a: Int64, b: Int64) -> res: Int64
  requires b != 0 && !(a == Int64::MIN && b == -1)
  ensures res == a / b
  a / b
end

verified total def call_ok() -> res: Int64
  ensures res == 5
  div_req(b: 2, a: 10)
end
"#;
    verify_program(&check_str(ok_named_args).unwrap(), &VerifyOptions::default())
        .expect("valid swapped named args should prove");

    // Negative: refined return type MUST be proved!
    let bad_ret_ref = r#"
module BadRetRef

type NonZeroI64 = Int64 where self != 0

verified total def bad_mk_nz(x: Int64) -> res: NonZeroI64
  0
end
"#;
    verify_program(&check_str(bad_ret_ref).unwrap(), &VerifyOptions::default())
        .expect_err("returning 0 for NonZeroI64 MUST fail return refinement check!");

    // Positive: valid refined return type passes!
    let ok_ret_ref = r#"
module OkRetRef

type NonZeroI64 = Int64 where self != 0

verified total def ok_mk_nz(x: Int64) -> res: NonZeroI64
  requires x > 0
  x
end
"#;
    verify_program(&check_str(ok_ret_ref).unwrap(), &VerifyOptions::default())
        .expect("returning positive x for NonZeroI64 should prove");

    // Negative: method call `obj.helper(x)` MUST NOT mis-resolve to free fn `helper(x)`!
    let bad_method_collision = r#"
module BadMethodCollision

struct Boxed
  val: Int64
end

impl Boxed
  def helper(x: Int64) -> Int64
@val + x
  end
end

verified total def helper(x: Int64) -> res: Int64
  ensures res == 42
  42
end

verified total def use_boxed(b: Boxed, x: Int64) -> res: Int64
  ensures res == 42
  b.helper(x)
end
"#;
    verify_program(
        &check_str(bad_method_collision).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("b.helper(x) MUST NOT mis-resolve to free fn helper(x) and prove res == 42!");
}

#[test]
fn verifier_checks_narrow_int_div_overflow_consts_exact_casts_and_impls() {
    // Negative: Int32::MIN / -1 and Int8::MIN / -1 MUST fail without overflow guard!
    let bad_i32_div = r#"
module BadI32Div

verified total def bad_div32(a: Int32, b: Int32) -> res: Int32
  requires b != 0
  a / b
end
"#;
    let err32 = verify_program(&check_str(bad_i32_div).unwrap(), &VerifyOptions::default())
        .expect_err("Int32::MIN / -1 MUST fail division safety!");
    assert!(
        err32[0].render("bad_i32_div.dm", bad_i32_div).contains("-2147483648"),
        "{}",
        err32[0].render("bad_i32_div.dm", bad_i32_div)
    );

    let bad_i8_div = r#"
module BadI8Div

verified total def bad_div8(a: Int8, b: Int8) -> res: Int8
  requires b != 0
  a / b
end
"#;
    let err8 = verify_program(&check_str(bad_i8_div).unwrap(), &VerifyOptions::default())
        .expect_err("Int8::MIN / -1 MUST fail division safety!");
    assert!(
        err8[0].render("bad_i8_div.dm", bad_i8_div).contains("-128"),
        "{}",
        err8[0].render("bad_i8_div.dm", bad_i8_div)
    );

    // Positive: guarded Int32 division + refined UInt8 bounds + module const!
    let ok_narrow_const = r#"
module OkNarrowConst

const MIN_HEADER: Int64 = 14

type PosU8 = UInt8 where self > 0

verified total def safe_div32(a: Int32, b: Int32) -> res: Int32
  requires b != 0 && !(a == Int32::MIN && b == -1)
  a / b
end

verified total def pos_u8_bounds(b: PosU8) -> res: Int64
  ensures res >= 1 && res <= 255
  b.to_int
end

verified total def check_header(n: Int64) -> res: Int64
  ensures res >= 0

  return 0 if n < MIN_HEADER
  n - 14
end
"#;
    let outcome = verify_program(
        &check_str(ok_narrow_const).unwrap(),
        &VerifyOptions::default(),
    )
    .expect("guarded Int32 div, refined UInt8 bounds, and module const should prove");
    assert!(outcome.is_verified());

    // Negative: verified method inside `impl` with false postcondition MUST fail!
    let bad_impl = r#"
module BadImplVerify

struct Counter
  val: Int64
end

impl Counter
  verified total def bad_inc!(delta: Int64)
requires delta > 0
ensures @val == old(@val) + delta

@val -= delta
  end
end
"#;
    verify_program(&check_str(bad_impl).unwrap(), &VerifyOptions::default())
        .expect_err("false postcondition on verified `impl` method MUST fail!");

    // Positive: verified method inside `impl` with valid postcondition passes!
    let ok_impl = r#"
module OkImplVerify

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(delta: Int64)
requires delta >= 0
ensures @val == old(@val) + delta

@val += delta
  end
end
"#;
    let outcome = verify_program(&check_str(ok_impl).unwrap(), &VerifyOptions::default())
        .expect("valid verified `impl` method should prove");
    assert!(outcome.is_verified());

    // Negative: `.to_u64_exact` on potentially negative Int64 MUST fail bounds check!
    let bad_exact_cast = r#"
module BadExactCast

verified total def bad_cast(x: Int64) -> res: UInt64
  x.to_u64_exact
end
"#;
    verify_program(
        &check_str(bad_exact_cast).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("`.to_u64_exact` on unguarded signed Int64 MUST fail!");
}

