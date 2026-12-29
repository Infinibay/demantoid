use crate::*;
use demantoid_typeck::check_str;

#[test]
fn specs_hash_is_span_independent_covers_impl_and_const_and_escapes_json() {
    let v1 = r#"
module HashTest

const LIMIT: Int64 = 10

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(d: Int64)
requires d >= 0 && d <= LIMIT
ensures @val == old(@val) + d
@val += d
  end
end
"#;
    // Same specs, added comments + whitespace + different body formatting
    let v1_commented = r#"
# Extra comment shifting all byte spans!

module HashTest

const LIMIT: Int64 = 10

struct Counter
  val: Int64
end

impl Counter
  verified total def inc!(d: Int64)
requires d >= 0 && d <= LIMIT
ensures @val == old(@val) + d
# body comment
@val += d
  end
end
"#;
    // Tamper with `const LIMIT`
    let v2_const = v1.replace("const LIMIT: Int64 = 10", "const LIMIT: Int64 = 999");
    // Tamper with `impl` method contract
    let v3_impl = v1.replace("ensures @val == old(@val) + d", "ensures true");

    let h1 = audit_program(&check_str(v1).unwrap()).specs_hash;
    let h1_c = audit_program(&check_str(v1_commented).unwrap()).specs_hash;
    let h2 = audit_program(&check_str(&v2_const).unwrap()).specs_hash;
    let h3 = audit_program(&check_str(&v3_impl).unwrap()).specs_hash;

    assert_eq!(h1, h1_c, "comments/span shifts must not cause specs.lock drift");
    assert_ne!(h1, h2, "const change must invalidate specs.lock");
    assert_ne!(h1, h3, "impl method contract tampering must invalidate specs.lock");

    // Verify JSON escaping handles newlines and tabs
    let report = AuditReport {
        module: "M".to_string(),
        verified_fns: 0,
        total_fns: 0,
        specs_hash: "abc".to_string(),
        strict_ffi_violations: Vec::new(),
        module_capabilities: Vec::new(),
        entries: vec![AuditEntry {
            kind: "trusted_block".to_string(),
            name: "f".to_string(),
            reason: "line1\n\t\"quoted\"".to_string(),
            span: Span::default(),
        }],
    };
    let json = report.to_json();
    assert!(json.contains("line1\\n\\t\\\"quoted\\\""));
}

#[test]
fn verifier_guard_stack_never_leaks_and_impl_calls_check_requires_and_recursion() {
    // 1. Negative: `OrControl` inside `||` RHS MUST NOT corrupt guard stack and leak `!flag`!
    let bad_guard_leak_or = r#"
module BadGuardLeakOr

verified total def sneaky(flag: Bool, a: UInt64, b: UInt64) -> res: Int64
  _c = flag || ((a.checked_add(b) or return 0) > 0)
  if flag
1 / 0
  else
0
  end
end
"#;
    verify_program(
        &check_str(bad_guard_leak_or).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("guard pushed by OrControl inside `||` RHS MUST NOT leak `!flag`!");

    // 1b. Negative: `if ... return` inside `||` RHS MUST NOT leak `!flag`!
    let bad_guard_leak_if = r#"
module BadGuardLeakIf

verified total def sneaky_if(flag: Bool, b: Int64) -> res: Int64
  _c = flag || ((if b == 0 then return 0 else 1 end) > 0)
  if flag
1 / 0
  else
0
  end
end
"#;
    verify_program(
        &check_str(bad_guard_leak_if).unwrap(),
        &VerifyOptions::default(),
    )
    .expect_err("guard pushed by `if ... return` inside `||` RHS MUST NOT leak `!flag`!");

    // 2. Negative: calling a verified `impl` method with a bad arg MUST fail call-site `requires`!
    let bad_impl_call = r#"
module BadImplCallReq

struct Meter
  limit: Int64
end

impl Meter
  verified total def scale(factor: Int64) -> res: Int64
requires factor > 0
ensures  res == @limit * factor
@limit * factor
  end
end

verified total def call_bad(m: Meter) -> res: Int64
  m.scale(0)
end
"#;
    let err = verify_program(&check_str(bad_impl_call).unwrap(), &VerifyOptions::default())
        .expect_err("calling verified impl method with factor=0 MUST fail call precondition!");
    assert!(err[0].message.contains("Meter.scale"));

    // 2b. Positive: calling a verified `impl` method with valid arg proves both requires and ensures!
    let ok_impl_call = r#"
module OkImplCallReq

struct Meter
  limit: Int64
end

impl Meter
  verified total def scale(factor: Int64) -> res: Int64
requires factor > 0 && factor <= 1000000
requires @limit >= -1000000000 && @limit <= 1000000000
ensures  res == @limit * factor
@limit * factor
  end
end

verified total def call_ok(m: Meter) -> res: Int64
  requires m.limit >= 0 && m.limit <= 1000000000
  ensures  res == m.limit * 2
  m.scale(2)
end
"#;
    let outcome = verify_program(&check_str(ok_impl_call).unwrap(), &VerifyOptions::default())
        .expect("valid call to verified impl method should prove");
    assert!(outcome.is_verified());

    // 2c. Negative: unguarded recursive `impl` method (implicit `self` call) MUST fail!
    let bad_impl_rec = r#"
module BadImplRec

struct Counter
  val: Int64
end

impl Counter
  verified total def loop_forever(n: Int64) -> res: Int64
requires n >= 0
ensures  res == 42
loop_forever(n)
  end
end
"#;
    verify_program(&check_str(bad_impl_rec).unwrap(), &VerifyOptions::default())
        .expect_err("unguarded recursive impl method MUST fail termination check!");

    // 2d. Negative: recursive `impl` method violating `requires` MUST fail!
    let bad_impl_rec_req = r#"
module BadImplRecReq

struct Counter
  val: Int64
end

impl Counter
  verified total def rec_bad_req(n: Int64) -> res: Int64
requires n >= 0
decreases n
ensures  res >= 0
if n == 0
  0
else
  rec_bad_req(n - 5)
end
  end
end
"#;
    verify_program(&check_str(bad_impl_rec_req).unwrap(), &VerifyOptions::default())
        .expect_err("recursive impl method violating `requires n >= 0` MUST fail!");
}

#[test]
fn verifier_sound_adts_options_results_and_match_patterns() {
    // Positive: Result Ok/Err, Option Some/None/nil, implicit T -> T? wrapping, payload projection
    let ok_src = r#"
module AdtOk

enum MyErr = TooSmall | Overflow

struct Token
  index: Size
end

verified total def check_pos(x: Int64) -> res: Result[Int64, MyErr]
  ensures match res
when Ok(v) then v > 0 && v == x
when Err(_) then x <= 0
  end

  return Err(MyErr::TooSmall) if x <= 0
  Ok(x)
end

verified total def maybe_token(i: Size, cap: Size) -> res: Token?
  ensures match res
when Some(tok) then tok.index == i && tok.index < cap
when None then i >= cap
  end

  return nil if i >= cap
  Token.new(index: i)
end

verified total def opt_nil_check(flag: Bool, x: Int64) -> res: Int64?
  ensures flag ==> res != nil
  ensures !flag ==> res == nil

  return nil unless flag
  x
end
"#;
    let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
        .expect("valid ADT Option/Result specs should prove");
    assert!(outcome.is_verified());

    // Negative 1: wrong Ok/Err postcondition MUST fail
    let bad_result = r#"
module BadResult

enum MyErr = Failed

verified total def always_err(x: Int64) -> res: Result[Int64, MyErr]
  ensures match res
when Ok(_) then true
when Err(_) then false
  end

  Err(MyErr::Failed)
end
"#;
    verify_program(&check_str(bad_result).unwrap(), &VerifyOptions::default())
        .expect_err("wrong Ok/Err postcondition MUST fail");

    // Negative 2: Some(v) == nil MUST fail
    let bad_some_nil = r#"
module BadSomeNil

verified total def bad_nil(x: Int64) -> res: Int64?
  ensures res == nil
  x
end
"#;
    verify_program(&check_str(bad_some_nil).unwrap(), &VerifyOptions::default())
        .expect_err("implicit Some(x) == nil MUST fail");

    // Negative 3: wrong payload field in `when Some(tok)` MUST fail
    let bad_payload = r#"
module BadPayload

struct Token
  index: Size
end

verified total def bad_tok(i: Size) -> res: Token?
  ensures match res
when Some(tok) then tok.index == i + 1
when None then false
  end

  Token.new(index: i)
end
"#;
    verify_program(&check_str(bad_payload).unwrap(), &VerifyOptions::default())
        .expect_err("wrong tok.index in `when Some(tok)` MUST fail");
}

#[test]
fn verifier_sound_arrays_and_struct_invariants() {
    // Positive: array store preserves sibling struct fields & ROW with i != j
    let ok_src = r#"
module ArrStructOk

struct Ring[const N: Size]
  data: FixedArray[UInt8, N]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push_ok!(b: UInt8) -> pushed: Bool
ensures pushed ==> @len == old(@len) + 1
ensures !pushed ==> @len == old(@len)

return false if @len == N
@data[@head] = b
@len += 1
true
  end
end

struct PairArr
  vals: Array[UInt64]
end

impl PairArr
  verified total def write_distinct!(i: Size, j: Size, v: UInt64)
requires i < @vals.size && j < @vals.size
requires i != j
ensures  @vals[i] == v
ensures  @vals[j] == old(@vals[j])

@vals[i] = v
  end
end
"#;
    let outcome = verify_program(&check_str(ok_src).unwrap(), &VerifyOptions::default())
        .expect("valid array store and struct invariants should prove");
    assert!(outcome.is_verified());

    // Negative 1: reading a[j] after a[i] = v WITHOUT i != j MUST fail
    let bad_alias = r#"
module BadAlias

struct PairArr
  vals: Array[UInt64]
end

impl PairArr
  verified total def write_maybe_alias!(i: Size, j: Size, v: UInt64)
requires i < @vals.size && j < @vals.size
ensures  @vals[j] == old(@vals[j])

@vals[i] = v
  end
end
"#;
    verify_program(&check_str(bad_alias).unwrap(), &VerifyOptions::default())
        .expect_err("reading a[j] after a[i] = v without i != j MUST fail");

    // Negative 2: `@used[idx] = true` with `ensures !@used[idx]` MUST fail
    let bad_bool_store = r#"
module BadBoolStore

struct Flags[const N: Size]
  used: FixedArray[Bool, N]
end

impl[const N: Size] Flags[N]
  verified total def set_wrong!(idx: Size)
requires idx < N
ensures  !@used[idx]

@used[idx] = true
  end
end
"#;
    verify_program(&check_str(bad_bool_store).unwrap(), &VerifyOptions::default())
        .expect_err("@used[idx] = true with ensures !@used[idx] MUST fail");

    // Negative 3: verified method violating struct invariant (@len += 1 without @len == N guard) MUST fail
    let bad_inv = r#"
module BadStructInv

struct Ring[const N: Size]
  head: Size
  len: Size

  invariant N > 0
  invariant @head < N
  invariant @len <= N
end

impl[const N: Size] Ring[N]
  verified total def push_unchecked!
@len += 1
  end
end
"#;
    verify_program(&check_str(bad_inv).unwrap(), &VerifyOptions::default())
        .expect_err("method violating struct invariant @len <= N MUST fail");
}

#[test]
fn verifier_sound_while_loop_invariants_decreases_and_forall() {
    // Positive: bounded loop with invariant, decreases, and postcondition
    let ok_loop = r#"
module LoopOk

verified total def count_to(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i
i += 1
  end
  i
end
"#;
    let outcome = verify_program(&check_str(ok_loop).unwrap(), &VerifyOptions::default())
        .expect("valid while loop invariant & decreases should prove");
    assert!(outcome.is_verified());

    // Negative 1: loop invariant false at entry MUST fail
    let bad_init = r#"
module BadLoopInit

verified total def bad_init(n: Size) -> res: Size
  requires n >= 1
  ensures  res == n

  i: Size = 5
  while i < n
invariant i <= n
decreases n - i
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bad_init).unwrap(), &VerifyOptions::default())
        .expect_err("loop invariant false at entry MUST fail");

    // Negative 2: non-inductive loop invariant MUST fail
    let bad_preserve = r#"
module BadLoopPreserve

verified total def bad_preserve(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i
i += 2
  end
  i
end
"#;
    verify_program(&check_str(bad_preserve).unwrap(), &VerifyOptions::default())
        .expect_err("non-inductive loop invariant (i += 2 breaks i <= n) MUST fail");

    // Negative 3: non-decreasing `decreases` MUST fail
    let bad_decreases = r#"
module BadLoopDecreases

verified total def bad_dec(n: Size) -> res: Size
  ensures res == n

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i
i += 0
  end
  i
end
"#;
    verify_program(&check_str(bad_decreases).unwrap(), &VerifyOptions::default())
        .expect_err("non-decreasing `decreases` MUST fail");

    // Negative 4: false postcondition after loop MUST fail
    let bad_post = r#"
module BadLoopPost

verified total def bad_post(n: Size) -> res: Size
  ensures res == n + 1

  i: Size = 0
  while i < n
invariant i <= n
decreases n - i
i += 1
  end
  i
end
"#;
    verify_program(&check_str(bad_post).unwrap(), &VerifyOptions::default())
        .expect_err("false postcondition after loop MUST fail");
}

#[test]
fn verifier_sound_seq_sum_proof_lemma_and_count_axioms() {
    // Negative 1: transfer_by_index! WITHOUT `requires i != j` MUST fail!
    let bad_no_neq = r#"
module BadLedgerAlias

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TransferError = InsufficientFunds | BalanceOverflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
@accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def transfer_by_index!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]
requires i < @accounts.size && j < @accounts.size
ensures  total_supply == old(total_supply)

from_acc = @accounts[i]
to_acc   = @accounts[j]
return Err(TransferError::InsufficientFunds) if from_acc.balance < amount
new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

@accounts[i].balance = from_acc.balance - amount
@accounts[j].balance = new_to

proof {
  Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
}

Ok(Unit)
  end
end
"#;
    verify_program(&check_str(bad_no_neq).unwrap(), &VerifyOptions::default())
        .expect_err("transfer_by_index! without `requires i != j` MUST fail!");

    // Negative 2: adding `amount` to BOTH accounts (violating conservation) MUST fail EVEN WITH proof block!
    let bad_inflation = r#"
module BadLedgerInflation

type PositiveU64 = UInt64 where self > 0

struct Account
  balance: UInt64
end

enum TransferError = BalanceOverflow

struct Ledger
  accounts: Array[Account]
end

impl Ledger
  spec def total_supply -> Int
@accounts.view.map(|a| a.balance.to_int).sum
  end

  verified total def inflate!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]
requires i < @accounts.size && j < @accounts.size
requires i != j
ensures  total_supply == old(total_supply)

from_acc = @accounts[i]
to_acc   = @accounts[j]
new_from = from_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)
new_to   = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)

@accounts[i].balance = new_from
@accounts[j].balance = new_to

proof {
  Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)
}

Ok(Unit)
  end
end
"#;
    verify_program(&check_str(bad_inflation).unwrap(), &VerifyOptions::default())
        .expect_err("adding amount to both accounts MUST fail even with proof block!");

    // Negative 3: Slab free! missing `requires @used[tok.index]` MUST fail count invariant!
    let bad_slab_free = r#"
module BadSlabFree

struct BlockToken
  index: Size
end

struct FixedSlab[const CAPACITY: Size]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant CAPACITY > 0
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAPACITY: Size] FixedSlab[CAPACITY]
  verified total def free!(take tok: BlockToken)
requires tok.index < CAPACITY
ensures  !@used[tok.index]
ensures  @free_count == old(@free_count) + 1

@used[tok.index] = false
@free_count += 1
  end
end
"#;
    verify_program(&check_str(bad_slab_free).unwrap(), &VerifyOptions::default())
        .expect_err("FixedSlab.free! without `requires @used[tok.index]` MUST fail!");

    // Negative 4: Slab alloc! stopping at CAPACITY - 1 makes `nil` reachable when free_count > 0!
    let bad_slab_alloc = r#"
module BadSlabAlloc

struct BlockToken
  index: Size
end

struct FixedSlab[const CAPACITY: Size]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant CAPACITY > 0
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAPACITY: Size] FixedSlab[CAPACITY]
  verified total def alloc! -> res: BlockToken?
ensures match res
  when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1
  when None      then @free_count == 0
end

return nil if @free_count == 0
i: Size = 0
while i < CAPACITY - 1
  invariant i <= CAPACITY - 1
  invariant forall k in 0...i: @used[k]
  decreases (CAPACITY - 1) - i

  if !@used[i]
    @used[i] = true
    @free_count -= 1
    return BlockToken.new(index: i)
  end
  i += 1
end
nil
  end
end
"#;
    verify_program(&check_str(bad_slab_alloc).unwrap(), &VerifyOptions::default())
        .expect_err("FixedSlab.alloc! missing last slot MUST fail!");
}

