use crate::*;
use demantoid_typeck::check_str;

#[test]
fn verifier_proves_valid_contracts_and_safe_div() {
    let src = r#"
module VerifiedMath

type NonZeroI64 = Int64 where self != 0

verified total def max_i64(x: Int64, y: Int64) -> res: Int64
  ensures res >= x && res >= y
  ensures res == x || res == y

  if x >= y then x else y end
end

verified total def clamp_i64(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
lo
  elsif x > hi
hi
  else
x
  end
end

verified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  res == a / b

  a / b
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should mathematically prove all theorems");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 5); // 2 ensures max + 1 ensures clamp + 1 div_safe + 1 ensures safe_div
}

#[test]
fn verifier_proves_mvs_financial_conservation() {
    let src = r#"
module BankVerify

struct Account
  balance: UInt64
end

verified total def transfer!(mut from: Account, mut to: Account, amount: UInt64)
  requires from.balance >= amount
  requires to.balance + amount <= UInt64::MAX
  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)
  ensures  from.balance == old(from.balance) - amount
  ensures  to.balance   == old(to.balance) + amount

  from.balance -= amount
  to.balance   += amount
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove financial conservation without Separation Logic!");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 3);
}

#[test]
fn verifier_rejects_unsafe_signed_division_missing_min_overflow_guard() {
    let src = r#"
module UnsafeDiv

type NonZeroI64 = Int64 where self != 0

verified total def bad_div(a: Int64, b: NonZeroI64) -> res: Int64
  a / b
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let err = verify_program(&checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject Int64::MIN / -1 trap!");
    assert_eq!(err[0].code.as_deref(), Some("V0001"));
    assert!(err[0].message.contains("division safety"));
    let rendered = err[0].render("test.dm", src);
    assert!(rendered.contains("-9223372036854775808"), "{rendered}");
}

#[test]
fn verifier_rejects_false_postcondition() {
    let src = r#"
module BadPost

verified total def broken_inc(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures  res > x

  x - 1
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let err = verify_program(&checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject false postcondition!");
    assert!(
        err.iter().any(|d| d.code.as_deref() == Some("V0007") && d.message.contains("broken_inc")),
        "expected V0007 postcondition diagnostic for broken_inc: {err:?}"
    );
}

#[test]
fn audit_reports_extern_alias_and_link_lib() {
    let src = r#"
module AuditAlias

extern_spec("sqlite3", link: "sqlite3")
  def open!(path: CStr) -> Int32 as "sqlite3_open"
  def close!(db: RawPtr) -> Int32 as "sqlite3_close"
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let report = audit_program(&checked);
    assert_eq!(report.entries.len(), 2);
    assert_eq!(report.entries[0].name, "sqlite3::open!");
    assert!(report.entries[0].reason.contains("sqlite3_open"));
    assert!(report.entries[0].reason.contains("-lsqlite3"));
    assert_eq!(report.entries[1].name, "sqlite3::close!");
    assert!(report.entries[1].reason.contains("sqlite3_close"));
}

#[test]
fn audit_is_transitive_across_imported_modules() {
    let imp_src = r#"
module StdSys

extern_spec("libc")
  def sys_getpid -> Int32 as "getpid"
end

trusted(reason: "raw syscall wrapper") def raw_pid -> Int32
  libc.sys_getpid
end

pub def safe_pid -> Int32
  trusted(reason: "delegates to libc getpid") do
libc.sys_getpid
  end
end
"#;
    let main_src = r#"
module App

verified total def inc(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures  res == x + 1
  x + 1
end

def main -> Int32
  safe_pid
end
"#;
    let main_only_src = r#"
module App

verified total def inc(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures  res == x + 1
  x + 1
end

def main -> Int32
  0_i32
end
"#;
    let imp_checked = check_str(imp_src).expect("imp typecheck ok");
    let main_only = check_str(main_only_src).expect("main_only typecheck ok");
    let main_only_hash = audit_program(&main_only).specs_hash;

    let main_prog = demantoid_parser::parse_str(main_src).expect("main parse ok");
    let combined = demantoid_typeck::check_with_imports(
        main_prog,
        vec![imp_checked.program],
    )
    .expect("combined typecheck ok");

    let report = audit_program(&combined);
    // specs_hash hashes imported modules and transitive TCB entries too so
    // `dm verify --check-lock specs.lock` catches changes in imported contracts/TCB!
    assert_ne!(report.specs_hash, main_only_hash);
    // verified/total counts are for the main module
    assert_eq!(report.verified_fns, 1);
    assert_eq!(report.total_fns, 1);
    // TCB entries are transitive: extern_spec + trusted_fn + trusted_block from StdSys
    assert_eq!(report.entries.len(), 3);
    assert!(report.entries.iter().any(|e| e.kind == "extern_spec"
        && e.name == "libc::sys_getpid"
        && e.reason.contains("StdSys")));
    assert!(report.entries.iter().any(|e| e.kind == "trusted_fn"
        && e.name == "StdSys::raw_pid"
        && e.reason.contains("raw syscall wrapper")));
    assert!(report.entries.iter().any(|e| e.kind == "trusted_block"
        && e.name == "StdSys::safe_pid"
        && e.reason.contains("delegates to libc getpid")));
}

#[test]
fn audit_detects_trusted_blocks_in_match_or_defer_block_and_elsif() {
    let src = r#"
module HiddenTrusted

def with_cb(f: Int64) -> Int64 = f

def sneaky(opt: Int64?, flag: Int64) -> Int64
  defer do
trusted(reason: "hidden in defer") do
  0
end
  end

  val = opt or trusted(reason: "hidden in or fallback") do
1
  end

  picked = match flag
  when 0
trusted(reason: "hidden in match arm") do
  2
end
  when _
0
  end

  branch = if flag == 1
10
  elsif flag == 2
trusted(reason: "hidden in elsif") do
  3
end
  else
0
  end

  with_cb(val) do |x|
trusted(reason: "hidden in call block") do
  x + picked + branch
end
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let report = audit_program(&checked);
    let reasons: Vec<&str> = report.entries.iter().map(|e| e.reason.as_str()).collect();
    assert_eq!(report.entries.len(), 5, "all 5 trusted blocks must be audited: {reasons:?}");
    assert!(reasons.contains(&"hidden in defer"));
    assert!(reasons.contains(&"hidden in or fallback"));
    assert!(reasons.contains(&"hidden in match arm"));
    assert!(reasons.contains(&"hidden in elsif"));
    assert!(reasons.contains(&"hidden in call block"));
}

#[test]
fn verifier_proves_elsif_chains_and_guarded_div() {
    let src = r#"
module ElsifVerify

verified total def classify(x: Int64) -> res: Int64
  ensures res >= -1 && res <= 2
  ensures (x < 0 ==> res == -1)
  ensures (x == 0 ==> res == 0)
  ensures (x > 0 && x <= 10 ==> res == 1)
  ensures (x > 10 ==> res == 2)

  if x < 0
-1
  elsif x == 0
0
  elsif x <= 10
1
  else
2
  end
end

verified total def guarded_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b == 1 ==> res == a)

  if b == 0
0
  elsif b == 1
a
  elsif b > 1
a / b
  else
a / b
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove elsif chains and guarded divisions");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 9); // 5 ensures classify + 2 div_safe + 2 ensures guarded_div
}

#[test]
fn verifier_proves_match_literals_wildcard_ident_and_guarded_div() {
    let src = r#"
module MatchVerify

verified total def http_class(code: Int64) -> res: Int64
  ensures res >= 0 && res <= 3
  ensures (code == 200 ==> res == 1)
  ensures (code == 404 ==> res == 2)
  ensures (code == 500 ==> res == 3)
  ensures (code != 200 && code != 404 && code != 500 ==> res == 0)

  match code
  when 200
1
  when 404
2
  when 500
3
  when _
0
  end
end

verified total def match_div_wildcard(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b == 1 ==> res == a)

  match b
  when 0
0
  when 1
a
  when _
a / b
  end
end

verified total def match_div_ident_binding(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  match b
  when 0
0
  when d
a / d
  end
end

verified total def match_compound_scrutinee(x: Int64) -> res: Int64
  requires x < Int64::MAX
  ensures (x == -1 ==> res == 10)
  ensures (x == 0 ==> res == 20)
  ensures (x > 0 ==> res == x + 1)

  match x + 1
  when 0
10
  when 1
20
  when n
n
  end
end

verified total def match_bool_exhaustive(flag: Bool) -> res: Bool
  ensures (flag == true ==> res == false)
  ensures (flag == false ==> res == true)

  match flag
  when true
false
  when false
true
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove match expressions and guarded divisions");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // 5 ensures http_class + 1 div_safe + 2 ensures match_div_wildcard
    // + 1 div_safe + 2 ensures match_div_ident_binding
    // + 3 ensures + 1 add-overflow match_compound_scrutinee + 2 ensures match_bool_exhaustive = 17
    assert_eq!(outcome.theorems_proved, 17);
}

#[test]
fn verifier_proves_match_with_negative_literal_pattern_ast() {
    // Directly construct a `Pattern::Literal(UnaryOp::Neg(1))` arm to verify
    // VIR lowering and division-safety guards for negative literal patterns.
    let src = r#"
module MatchNegLit

verified total def safe_neg_match(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 ==> res == 0)
  ensures (b == -1 ==> res == 1)

  match b
  when 0
0
  when 1
1
  when _
a / b
  end
end
"#;
    let mut checked = check_str(src).expect("typecheck ok");
    // Replace `when 1` with `when -1` in the AST
    if let ItemKind::Fn(f) = &mut checked.program.items[0].kind {
        if let Some(FnBody::Block(stmts)) = &mut f.body {
            if let StmtKind::Expr(Expr {
                kind: ExprKind::Match { arms, .. },
                ..
            }) = &mut stmts[0].kind
            {
                arms[1].pattern = Pattern::Literal(Expr {
                    kind: ExprKind::Unary {
                        op: UnaryOp::Neg,
                        expr: Box::new(Expr {
                            kind: ExprKind::IntLit("1".to_string()),
                            span: Span::default(),
                        }),
                    },
                    span: Span::default(),
                });
            }
        }
    }
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove division safety when `when 0` and `when -1` exclude traps");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 3); // 1 div_safe + 2 ensures
}

#[test]
fn verifier_proves_guarded_returns_if_and_unless_with_div_safety() {
    let src = r#"
module GuardedReturnVerify

verified total def safe_ratio_if(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 if b == 0
  a / b
end

verified total def safe_ratio_unless(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 unless b != 0
  a / b
end

verified total def safe_ratio_unless_in_val(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return a / b unless b == 0
  0
end

verified total def fully_guarded_div(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 ==> res == 0)
  ensures (a == Int64::MIN && b == -1 ==> res == Int64::MAX)

  return 0 if b == 0
  return Int64::MAX if a == Int64::MIN && b == -1
  a / b
end

verified total def branch_guarded_return(a: Int64, b: Int64, flag: Bool) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)

  if flag
return 0 if b == 0
a / b
  else
return 0 unless b != 0
a / b
  end
end

verified total def match_arm_guarded_return(a: Int64, b: Int64, mode: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (mode == 0 ==> res == 0)
  ensures  (b == 0 ==> res == 0)

  match mode
  when 0
0
  when _
return 0 if b == 0
a / b
  end
end

struct Wallet
  balance: UInt64
end

verified total def maybe_debit!(mut w: Wallet, amount: UInt64)
  ensures (old(w.balance) < amount ==> w.balance == old(w.balance))
  ensures (old(w.balance) >= amount ==> w.balance == old(w.balance) - amount)

  return if w.balance < amount
  w.balance -= amount
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove all guarded return contracts and div safety");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // safe_ratio_if: 1 div + 2 ensures = 3
    // safe_ratio_unless: 1 div + 2 ensures = 3
    // safe_ratio_unless_in_val: 1 div + 2 ensures = 3
    // fully_guarded_div: 1 div + 2 ensures = 3
    // branch_guarded_return: 2 div + 1 ensures = 3
    // match_arm_guarded_return: 1 div + 2 ensures = 3
    // maybe_debit!: 2 ensures = 2
    assert_eq!(outcome.theorems_proved, 20);
}

#[test]
fn verifier_proves_bool_not_and_compound_refinement_edge_cases() {
    let src = r#"
module BoolEdgeCases

type Percent = Int64 where self >= 0 && self <= 100

verified total def complement_pct(p: Percent) -> res: Int64
  ensures res >= 0 && res <= 100
  ensures res + p == 100

  100 - p
end

verified total def is_nonzero(x: Int64) -> res: Bool
  ensures (x == 0 ==> res == false)
  ensures (x != 0 ==> res == true)

  !(x == 0)
end

verified total def choose_flag(flag: Bool, a: Int64, b: Int64) -> res: Int64
  ensures (flag ==> res == a)
  ensures (!flag ==> res == b)

  return a if flag
  b
end

verified total def choose_unless_flag(flag: Bool, a: Int64, b: Int64) -> res: Int64
  ensures (!flag ==> res == a)
  ensures (flag ==> res == b)

  return a unless flag
  b
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove Bool, UnaryOp::Not, and compound refinement predicates");
    assert!(outcome.is_verified());
    assert_eq!(outcome.theorems_proved, 9); // includes arithmetic overflow check
}

#[test]
fn verifier_rejects_unguarded_div_after_wrong_return_guard() {
    let src = r#"
module BadGuardDiv

verified total def bad_guard(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  return 0 if b == 1
  a / b
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let err = verify_program(&checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject division when early return only guards b == 1!");
    assert_eq!(err[0].code.as_deref(), Some("V0001"));
    let rendered = err[0].render("test.dm", src);
    assert!(rendered.contains("b = 0"), "{rendered}");
}

#[test]
fn verifier_rejects_unguarded_div_in_match_arm() {
    let src = r#"
module BadMatchDiv

verified total def bad_match_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  match b
  when 1
a
  when _
a / b
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let err = verify_program(&checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject division in wildcard arm when 0 is not excluded!");
    assert_eq!(err[0].code.as_deref(), Some("V0001"));
    let rendered = err[0].render("test.dm", src);
    assert!(rendered.contains("b = 0"), "{rendered}");
}

#[test]
fn verifier_proves_match_or_and_range_patterns_with_div_safety() {
    let src = r#"
module MatchOrRangeVerify

verified total def days_in_month(m: Int64) -> res: Int64
  requires 1 <= m <= 12
  ensures  28 <= res <= 31
  ensures  (m in (4, 6, 9, 11) ==> res == 30)
  ensures  (m == 2 ==> res == 28)

  case m
  when 4, 6, 9, 11
30
  when 2
28
  when _
31
  end
end

verified total def score_bucket(x: Int64) -> res: Int64
  ensures 0 <= res <= 3
  ensures (x in 0..9 ==> res == 1)
  ensures (x in 10..=19 ==> res == 2)
  ensures (x in 20...30 ==> res == 3)

  match x
  when 0..9
1
  when 10..=19
2
  when 20...30
3
  when _
0
  end
end

verified total def div_guarded_by_range_pattern(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)

  match b
  when -1..0
0
  when _
a / b
  end
end

verified total def div_guarded_by_or_pattern(a: Int64, b: Int64) -> res: Int64
  ensures (b == 0 || b == -1 ==> res == 0)

  match b
  when 0, -1
0
  when _
a / b
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove Pattern::Or and Pattern::Range contracts & div safety");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // days_in_month: 3 ensures
    // score_bucket: 4 ensures
    // div_guarded_by_range_pattern: 1 div + 1 ensures = 2
    // div_guarded_by_or_pattern: 1 div + 1 ensures = 2
    assert_eq!(outcome.theorems_proved, 11);
}

#[test]
fn verifier_proves_in_operator_not_in_and_div_guards() {
    let src = r#"
module InOpVerify

verified total def is_digit(x: Int64) -> res: Bool
  ensures (x in 0..9 ==> res == true)
  ensures (x not in 0..9 ==> res == false)

  x in 0..9
end

verified total def is_short_month(m: Int64) -> res: Bool
  ensures (m in (4, 6, 9, 11) ==> res == true)
  ensures (m !in (4, 6, 9, 11) ==> res == false)

  m in (4, 6, 9, 11)
end

verified total def not_trapping_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in (0, -1) ==> res == 0)
  ensures (b not in (0, -1) ==> res == a / b)

  return 0 if b in (0, -1)
  a / b
end

verified total def not_in_range_div(a: Int64, b: Int64) -> res: Int64
  ensures (b in -1..0 ==> res == 0)

  return a / b if b not in -1..0
  0
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove `in` / `not in` / `!in` expressions and div guards");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // is_digit: 2 ensures
    // is_short_month: 2 ensures
    // not_trapping_div: 1 div + 2 ensures = 3
    // not_in_range_div: 1 div + 1 ensures = 2
    assert_eq!(outcome.theorems_proved, 9);
}

#[test]
fn verifier_proves_struct_update_ternary_chained_cmp_and_inline_where() {
    let src = r#"
module SugarVerify

struct ServerCfg
  port: Int64
  retries: Int64
  tls: Bool
end

verified total def enable_https(cfg: ServerCfg) -> res: ServerCfg
  ensures res.port == 443
  ensures res.retries == cfg.retries
  ensures res.tls == true

  cfg with { port: 443, tls: true }
end

verified total def min_ternary(a: Int64, b: Int64) -> res: Int64
  ensures res <= a && res <= b
  ensures res == a || res == b

  a < b ? a : b
end

verified total def byte_bound(bits: Int64) -> res: Int64
  requires 0 <= bits <= 8
  ensures  0 <= res <= 16

  bits * 2
end

verified total def inline_where_fn(x: Int64 where 0 <= x <= 8) -> res: Int64 where res >= 0 && res <= 16
  x + x
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove StructUpdate, ternary, chained comparisons, and inline where");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // enable_https: 3 ensures
    // min_ternary: 2 ensures
    // byte_bound: 1 ensures
    // inline_where_fn: 1 ensures
    assert_eq!(outcome.theorems_proved, 9); // includes arithmetic overflow checks
}

#[test]
fn verifier_rejects_unguarded_div_after_non_covering_range_pattern() {
    let src = r#"
module BadRangeMatchDiv

verified total def bad_range_div(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)

  match b
  when 1..10
a / b
  when _
a / b
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let err = verify_program(&checked, &VerifyOptions::default())
        .expect_err("native verifier MUST reject division in wildcard arm when `when 1..10` does not exclude 0!");
    assert_eq!(err[0].code.as_deref(), Some("V0001"));
    let rendered = err[0].render("test.dm", src);
    assert!(rendered.contains("b = 0"), "{rendered}");
}

#[test]
fn human_verifier_diagnostics_demangle_ssa_and_inline_lets() {
    use crate::bigint::BigInt;
    use crate::human::{demangle_var_name, format_counterexample_human, format_vir_human};
    use crate::vir::VirExpr;

    // 1. Demangling rules
    assert_eq!(demangle_var_name("__while_energia_1").as_deref(), Some("energia"));
    assert_eq!(demangle_var_name("__while_max_val_23").as_deref(), Some("max_val"));
    assert_eq!(demangle_var_name("__old_balance").as_deref(), Some("old(balance)"));
    assert_eq!(demangle_var_name("__param_x").as_deref(), Some("x"));
    assert_eq!(demangle_var_name("__ret").as_deref(), Some("result"));
    assert_eq!(demangle_var_name("__let_2"), None);

    // 2. Inline synthetic lets + demangle
    let let_expr = VirExpr::Let {
        name: "__let_2".to_string(),
        val: Box::new(VirExpr::sub(
            VirExpr::Var("__while_energia_1".to_string()),
            VirExpr::int(10),
        )),
        body: Box::new(VirExpr::gt(VirExpr::Var("__let_2".to_string()), VirExpr::int(0))),
    };
    assert_eq!(format_vir_human(&let_expr), "energia - 10 > 0");

    // 3. Simplify integer range bounds
    let diff = VirExpr::sub(
        VirExpr::Var("__while_energia_1".to_string()),
        VirExpr::int(10),
    );
    let u64_range = VirExpr::and(
        VirExpr::le(VirExpr::int(0), diff.clone()),
        VirExpr::le(diff, VirExpr::Int(BigInt::from_u128(u64::MAX as u128))),
    );
    assert_eq!(
        format_vir_human(&u64_range),
        "energia - 10 within UInt64 (0..=UInt64::MAX)"
    );

    // 4. Counterexample demangling & filtering
    let cex = vec![
        ("__let_2".to_string(), "0".to_string()),
        ("__while_energia_1".to_string(), "10".to_string()),
    ];
    assert_eq!(format_counterexample_human(&cex), "energia = 10");

    // 5. End-to-end failing loop renders without internal SSA names
    let src = r#"
module LoopHumanDiag

verified total def drain(n: UInt64) -> res: UInt64
  requires n >= 10_u64

  energia: UInt64 = n
  while energia > 0_u64
    invariant energia > 0_u64
    decreases energia
    energia = energia - 10_u64
  end
  energia
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let errs = verify_program(&checked, &VerifyOptions::default())
        .expect_err("loop invariant/underflow should fail");
    // Multiple related loop failures (ExactCast + LoopInvariantPreserve + LoopDecreases)
    // must be grouped into a single cohesive root-cause Diagnostic!
    assert_eq!(
        errs.len(),
        1,
        "expected 1 grouped root-cause diagnostic for failing loop, got {}: {errs:?}",
        errs.len()
    );
    let rendered = errs[0].render("loop.dm", src);
    assert!(
        !rendered.contains("__while_") && !rendered.contains("__let_"),
        "rendered diagnostic leaked internal SSA names:\n{rendered}"
    );
    assert!(
        rendered.contains("error[V0004]"),
        "expected V0004 primary loop invariant preservation code:\n{rendered}"
    );
    assert!(
        rendered.contains("related checks"),
        "expected grouped related checks summary:\n{rendered}"
    );
    assert!(
        rendered.contains("= help:"),
        "expected unified actionable help suggestion:\n{rendered}"
    );
    assert!(
        rendered.contains("counterexample:"),
        "expected clean counterexample:\n{rendered}"
    );
    assert!(
        !errs[0].secondary_labels.is_empty(),
        "expected secondary_labels pointing to the failing body line:\n{rendered}"
    );
}

#[test]
fn wave2_auto_loop_inference_opaque_notes_and_suggestions() {
    // 1. Positive: simple counting loop with NO manual invariant/decreases proves automatically!
    let auto_up = r#"
module AutoLoopUp

verified total def count_to(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000
  ensures  res == n
  i = 0
  while i < n
    i += 1
  end
  i
end
"#;
    let outcome_up = verify_program(&check_str(auto_up).unwrap(), &VerifyOptions::default())
        .expect("simple counting while loop should auto-infer invariant + decreases");
    assert!(outcome_up.is_verified());

    // 2. Positive: simple countdown loop with NO manual invariant/decreases proves automatically!
    let auto_down = r#"
module AutoLoopDown

verified total def countdown(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000
  ensures  res == 0
  x = n
  while x > 0
    x -= 1
  end
  x
end
"#;
    let outcome_down = verify_program(&check_str(auto_down).unwrap(), &VerifyOptions::default())
        .expect("simple countdown while loop should auto-infer invariant + decreases");
    assert!(outcome_down.is_verified());

    // 3. Negative + honest Opaque note: non-obvious unannotated loop still fails with clear explanation
    let non_obvious = r#"
module NonObviousLoop

verified total def bad_sum(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10
  ensures  res == n * 2
  x = 0
  while x < n
    x = x + 3
  end
  x
end
"#;
    let errs_non_obvious = verify_program(&check_str(non_obvious).unwrap(), &VerifyOptions::default())
        .expect_err("non-obvious step-3 loop must fail ensures x == n * 2");
    assert_eq!(errs_non_obvious[0].code.as_deref(), Some("V0007"));

    // 3b. Truly unannotated non-monotonic loop triggers explicit Opaque note
    let opaque_loop = r#"
module OpaqueLoop

verified total def weird(n: Int64) -> res: Int64
  requires n >= 0 && n <= 10
  ensures  res == 0
  x = n
  while x > 0
    x = x / 2
  end
  x
end
"#;
    let errs_opaque = verify_program(&check_str(opaque_loop).unwrap(), &VerifyOptions::default())
        .expect_err("unannotated non-linear loop must fail");
    let opaque_rendered = errs_opaque[0].render("opaque.dm", opaque_loop);
    assert!(
        opaque_rendered.contains("opaque/unconstrained"),
        "expected honest opaque explanation:\n{opaque_rendered}"
    );

    // 4. Suggestion generator (`VerifyOptions { suggest: true, .. }`)
    let call_fail = r#"
module SuggestCall

verified total def positive_only(x: Int64) -> res: Int64
  requires x > 0
  ensures  res >= 1
  x
end

verified total def caller(n: Int64) -> res: Int64
  positive_only(n)
end
"#;
    let opts = VerifyOptions {
        suggest: true,
        ..VerifyOptions::default()
    };
    let errs_suggest = verify_program(&check_str(call_fail).unwrap(), &opts)
        .expect_err("missing precondition should fail");
    let suggest_rendered = errs_suggest[0].render("suggest.dm", call_fail);
    assert!(
        suggest_rendered.contains("suggested clause: `requires n > 0`"),
        "expected copyable suggested clause:\n{suggest_rendered}"
    );
}

#[test]
fn audit_detects_trusted_blocks_in_for_or_block_struct_update_map_and_yield() {
    let src = r#"
module HiddenTrustedSugar

struct BoxCfg
  val: Int64
end

def sneaky_sugar(opt: Int64?, cfg: BoxCfg) -> Int64
  v = opt or do
trusted(reason: "hidden in or do block") do
  1
end
  end

  for i in 0..2
trusted(reason: "hidden in for body") do
  i
end
  end

  _updated = cfg with {
val: trusted(reason: "hidden in struct update") do
  2
end
  }

  _m = {
"k" => trusted(reason: "hidden in map lit") do
  3
end
  }

  yield trusted(reason: "hidden in yield") do
v
  end

  0
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let report = audit_program(&checked);
    let reasons: Vec<&str> = report.entries.iter().map(|e| e.reason.as_str()).collect();
    assert_eq!(report.entries.len(), 5, "all 5 trusted blocks must be audited: {reasons:?}");
    assert!(reasons.contains(&"hidden in or do block"));
    assert!(reasons.contains(&"hidden in for body"));
    assert!(reasons.contains(&"hidden in struct update"));
    assert!(reasons.contains(&"hidden in map lit"));
    assert!(reasons.contains(&"hidden in yield"));
}

#[test]
fn verifier_proves_struct_destructuring_and_audits_spread() {
    let src = r#"
module StructDestructVerify

struct IntPair
  a: Int64
  b: Int64
end

verified total def sum_pair(pair: IntPair) -> res: Int64
  ensures res == pair.a + pair.b

  { a, b } = pair
  a + b
end

verified total def safe_pair_div(pair: IntPair, flag: Bool) -> res: Int64
  requires !(pair.a == Int64::MIN && pair.b == -1)
  ensures  (pair.b == 0 ==> res == 0)
  ensures  (pair.b != 0 && flag ==> res == pair.a / pair.b)

  if flag
{ a: num, b: den } = pair
return 0 if den == 0
num / den
  else
{ a, b } = pair with { a: pair.a }
return 0 if b == 0
a / b
  end
end

def spread_audit(xs: Array[Int64]) -> Array[Int64]
  [...trusted(reason: "hidden in array spread") do
xs
  end]
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("native verifier should prove struct field destructuring contracts & div safety");
    assert!(outcome.is_verified());
    assert!(!outcome.certificate().contains("sorry"));
    // sum_pair: 1 ensures
    // safe_pair_div: 2 div_safe + 2 ensures = 4
    assert_eq!(outcome.theorems_proved, 5);
    assert_eq!(outcome.audit.entries.len(), 1);
    assert_eq!(outcome.audit.entries[0].reason, "hidden in array spread");
}

#[test]
fn audit_strict_ffi_specs_hash_and_extern_spec_requires_verification() {
    let base = r#"
module FfiVerifyTest

extern_spec("libc", allocator: :libc)
  safe def c_div_pos(a: Int64, b: Int64) -> res: Int64 as "dm_div_pos"
    requires b > 0
    ensures  res >= 0
  end
end

extern_spec("webp", sandbox: :wasm)
  def probe(x: Int32) -> Int32
end

pub def leaky_raw(p: RawPtr) -> Bool
  Ffi.null?(p)
end

pub trusted def safe_raw(p: RawPtr) -> Bool
  Ffi.null?(p)
end

verified def ok_call(a: Int64) -> res: Int64
  ensures res >= 0
  libc.c_div_pos(a, 2)
end
"#;
    let checked = check_str(base).expect("typecheck ok");
    let report = audit_program(&checked);
    assert!(
        report.entries.iter().any(|e| e.kind == "extern_spec" && e.reason.contains("allocator: :libc")),
        "expected in-process extern_spec with allocator: {:?}",
        report.entries
    );
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.kind == "extern_spec_sandboxed" && e.reason.contains("sandbox: :wasm")),
        "expected sandboxed extern_spec entry: {:?}",
        report.entries
    );
    assert_eq!(report.strict_ffi_violations.len(), 1);
    assert_eq!(report.strict_ffi_violations[0].name, "leaky_raw");

    // Verifier proves valid extern_spec requires + uses ensures
    let outcome = verify_program(&checked, &VerifyOptions::default())
        .expect("verifier must prove valid extern_spec call");
    assert!(outcome.is_verified());

    // Changing allocator changes specs.lock hash!
    let changed_alloc = base.replace("allocator: :libc", "allocator: :dme");
    let h1 = report.specs_hash;
    let h2 = audit_program(&check_str(&changed_alloc).unwrap()).specs_hash;
    assert_ne!(h1, h2, "changing extern_spec allocator must invalidate specs.lock");

    // Violating extern_spec requires must be rejected by verifier!
    let bad_req = r#"
module FfiBadReq

extern_spec("libc", allocator: :libc)
  safe def c_div_pos(a: Int64, b: Int64) -> Int64 as "dm_div_pos"
    requires b > 0
  end
end

verified def bad_call(a: Int64, b: Int64) -> Int64
  libc.c_div_pos(a, b)
end
"#;
    let bad_checked = check_str(bad_req).expect("typecheck ok");
    assert!(
        verify_program(&bad_checked, &VerifyOptions::default()).is_err(),
        "verifier must reject extern_spec call that violates `requires b > 0`"
    );
}

#[test]
fn audit_reports_module_capabilities_and_pure_modules() {
    let pure_src = r#"
module PureMath

verified total def add_one(x: Int64) -> r: Int64
  requires x < Int64::MAX
  ensures  r == x + 1
  x + 1
end
"#;
    let pure_rep = audit_program(&check_str(pure_src).unwrap());
    assert_eq!(pure_rep.module_capabilities.len(), 1);
    assert!(pure_rep.module_capabilities[0].is_pure());
    assert!(pure_rep.to_json().contains("\"pure\": true"));

    let mixed_src = r#"
module MixedCaps

extern_spec("libm")
  safe def c_abs(x: Int64) -> Int64 as "llabs"
end

verified gpu kernel def k(mut out: GpuSlice[Float32], n: Int64)
  requires n >= 0 && out.len == n
  i = gpu.id
  return if i >= n
  out[i] = 1.0_f32
end

def run_unsafe -> Int64
  trusted(reason: "demo") do
    libm.c_abs(-5)
  end
end
"#;
    let mixed_rep = audit_program(&check_str(mixed_src).unwrap());
    let root_caps = &mixed_rep.module_capabilities[0];
    assert!(!root_caps.is_pure());
    assert!(root_caps.capabilities.contains(&crate::Capability::Ffi));
    assert!(root_caps.capabilities.contains(&crate::Capability::Gpu));
    assert!(root_caps.capabilities.contains(&crate::Capability::Unsafe));
    assert!(!root_caps.capabilities.contains(&crate::Capability::Net));
    let json = mixed_rep.to_json();
    assert!(json.contains("\"Ffi\"") && json.contains("\"Gpu\"") && json.contains("\"Unsafe\""));
}

