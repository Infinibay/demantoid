use super::*;
use demantoid_typeck::check_str;

#[test]
fn purity_willreturn_inline_noalias_and_parallel_analysis() {
    let src = r#"
module PurityTest

struct Vec2
  x: Int64
  y: Int64
end

impl Vec2
  def norm2 -> Int64
@x * @x + @y * @y
  end
end

verified total def sq(x: Int64) -> Int64
  x * x
end

def sum_sq(a: Int64, b: Int64) -> Int64
  sq(a) + sq(b)
end

def read_arr(arr: Array[Int64]) -> Int64
  arr[0]
end

def logs_stuff(x: Int64) -> Int64
  puts("hi")
  x
end

def calls_impure(x: Int64) -> Int64
  logs_stuff(x)
end

def bump(mut x: Int64, mut y: Int64) -> Unit
  x += 1
  y += 2
end

def caller -> Unit
  a = 1
  b = 2
  bump(mut a, mut b)
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (_, analysis, stats) = optimize_program(&checked, &cfg);

    let sq_info = &analysis.fn_info["sq"];
    assert_eq!(sq_info.purity, Purity::Pure);
    assert!(sq_info.will_return);
    assert_eq!(sq_info.inline_hint, InlineHint::AlwaysInline);
    assert!(sq_info.readonly_params.contains("x"));
    assert!(sq_info.can_internalize);

    assert_eq!(analysis.fn_info["sum_sq"].purity, Purity::Pure);
    assert!(analysis.fn_info["sum_sq"].will_return);

    assert_eq!(analysis.fn_info["Vec2::norm2"].purity, Purity::ReadOnly);
    assert_eq!(analysis.fn_info["read_arr"].purity, Purity::ReadOnly);
    assert_eq!(analysis.fn_info["logs_stuff"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["calls_impure"].purity, Purity::Impure);

    let bump_info = &analysis.fn_info["bump"];
    assert_eq!(bump_info.purity, Purity::Impure);
    assert!(bump_info.noalias_mut_params.contains("x"));
    assert!(bump_info.noalias_mut_params.contains("y"));
    assert!(stats.noalias_params_verified >= 2);
}

#[test]
fn parallel_thread_scope_analysis_for_many_functions() {
    let mut src = String::from("module ManyFns\n");
    for i in 0..20 {
        src.push_str(&format!(
            "def f{i}(x: Int64) -> Int64\n  x + {i}\nend\n"
        ));
    }
    let checked = check_str(&src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (_, analysis, stats) = optimize_program(&checked, &cfg);
    assert_eq!(analysis.fn_info.len(), 20);
    assert_eq!(stats.pure_fns_detected, 20);
}

#[test]
fn tail_recursion_detection_strict_guards() {
    let src = r#"
module TailRecTest

def fact_acc(n: Int64, acc: Int64) -> Int64
  if n <= 1
acc
  else
fact_acc(n - 1, n * acc)
  end
end

def fib(n: Int64) -> Int64
  if n <= 1
n
  else
fib(n - 1) + fib(n - 2)
  end
end

def with_defer(n: Int64) -> Int64
  defer do
puts("bye")
  end
  if n <= 0
0
  else
with_defer(n - 1)
  end
end

def with_ensures(n: Int64) -> res: Int64
  ensures res >= 0
  if n <= 0
0
  else
with_ensures(n - 1)
  end
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (_, analysis, stats) = optimize_program(&checked, &cfg);

    assert!(analysis.fn_info["fact_acc"].tail_recursive);
    assert!(!analysis.fn_info["fib"].tail_recursive);
    assert!(!analysis.fn_info["with_defer"].tail_recursive);
    assert!(!analysis.fn_info["with_ensures"].tail_recursive);
    assert_eq!(stats.tail_calls_detected, 1);

    // When runtime_contracts is disabled, `with_ensures` becomes eligible for TCO!
    let mut cfg_no_c = cfg.clone();
    cfg_no_c.runtime_contracts = false;
    let (_, analysis2, _) = optimize_program(&checked, &cfg_no_c);
    assert!(analysis2.fn_info["with_ensures"].tail_recursive);
}

#[test]
fn vectorizable_and_parallel_reduction_loop_detection() {
    let src = r#"
module LoopTest

def sum_i64(n: Int64) -> Int64
  acc = 0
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

def impure_helper(x: Int64) -> Int64
  puts("side effect")
  x
end

def not_parallel_impure(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
acc += impure_helper(i)
i += 1
  end
  acc
end
"#;
    let checked = check_str(src).expect("typecheck");

    // At O3 on x86_64, auto_parallel is enabled by default!
    let cfg_o3 = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_, analysis, stats) = optimize_program(&checked, &cfg_o3);

    assert_eq!(stats.vector_loops_annotated, 2);
    assert_eq!(stats.parallel_loops_detected, 2);
    assert_eq!(analysis.parallel_loops.len(), 2);

    let ops: Vec<ReductionOp> = analysis
        .parallel_loops
        .values()
        .map(|p| p.reduction_op)
        .collect();
    assert!(ops.contains(&ReductionOp::AddI64));
    assert!(ops.contains(&ReductionOp::AddF64));

    // Verify `dot_f64` substituted `term` into `rhs_expr`
    let f64_loop = analysis
        .parallel_loops
        .values()
        .find(|p| p.reduction_op == ReductionOp::AddF64)
        .expect("f64 parallel loop");
    assert_eq!(f64_loop.induction_var, "i");
    assert_eq!(f64_loop.reduction_var, "acc");
    assert!(matches!(
        f64_loop.rhs_expr.kind,
        ExprKind::Binary { op: BinOp::Mul, .. }
    ));

    // At O2, auto_parallel is disabled, so vectorizable loops are still found, parallel_loops is empty.
    let cfg_o2 = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (_, analysis_o2, _) = optimize_program(&checked, &cfg_o2);
    assert_eq!(analysis_o2.vectorizable_loops.len(), 2);
    assert!(analysis_o2.parallel_loops.is_empty());
}

#[test]
fn edge_cases_i64_min_raii_proof_trusted_and_mul_reduction() {
    let src = r#"
module EdgeTest

def proof_and_raii(x: Int64) -> Int64
  proof do
y = x + 1
  end
  if true
local_val = x + 10
puts("hi")
  end
  x
end

def trusted_fn(x: Int64) -> Int64
  trusted(reason: "test") do
x + 1
  end
end

def mul_reduce(n: Int64) -> Int64
  prod = 1
  i = 1
  while i < n
prod *= i
i += 1
  end
  prod
end

def mul_reduce_f64(n: Int64) -> Float64
  prod = 1.0
  i = 1
  while i < n
prod = prod * i.to_f64
i += 1
  end
  prod
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (opt, analysis, stats) = optimize_program(&checked, &cfg);

    // `proof do ... end` stripped!
    let pr_fn = find_fn(&opt.program, "proof_and_raii").unwrap();
    let stmts = fn_body_stmts(pr_fn);
    assert!(!stmts.iter().any(|s| matches!(s.kind, StmtKind::Proof(_))));
    // `if true` with local binding `local_val = ...` MUST NOT be unsafely spliced!
    assert!(stmts
        .iter()
        .any(|s| matches!(s.kind, StmtKind::Expr(Expr { kind: ExprKind::If { .. }, .. }))));

    // TrustedBlock forces Impure + Normal inline hint
    assert_eq!(analysis.fn_info["trusted_fn"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["trusted_fn"].inline_hint, InlineHint::Normal);

    // MulI64 and MulF64 parallel reductions detected!
    let ops: Vec<ReductionOp> = analysis
        .parallel_loops
        .values()
        .map(|p| p.reduction_op)
        .collect();
    assert!(ops.contains(&ReductionOp::MulI64));
    assert!(ops.contains(&ReductionOp::MulF64));
    assert_eq!(stats.parallel_loops_detected, 2);

    // Ensure -i64::MIN is never folded into a negative IntLit
    let big_src = r#"
module BigLit
def min_safe -> Int64
  0 - 9223372036854775807 - 1
end
"#;
    let big_checked = check_str(big_src).expect("typecheck");
    let (big_opt, _, _) = optimize_program(&big_checked, &cfg);
    let mf = find_fn(&big_opt.program, "min_safe").unwrap();
    for s in fn_body_stmts(mf) {
        assert_no_negative_int_lit_in_stmt(s);
    }
}

#[test]
fn opt_handles_new_syntax_folding_prop_and_mutation_safety() {
    let src = r#"
module NewSyntaxOpt

struct Pair
  a: Int64
  b: Int64
end

def with_default(x: Int64 = 10 + 20) -> Int64
  x
end

def fold_new_exprs(p: Pair, opt: Option[Int64]) -> Int64
  p2 = p with { a: 2 + 3 }
  _m = { "k" => 4 * 5 }
  arr = [1 + 2]
  _sp = [...arr, 3 + 4]
  _in_b = true && (p2.a in 0..10)
  v = opt or do
6 + 7
  end
  v
end

def for_shadowing_safe -> Int64
  i = 100
  sum = 0
  for i in 0..5
sum += i
  end
  sum + i
end

def mutation_blocks_const_prop(p: Pair, opt: Option[Int64]) -> Int64
  a = 1
  b = 2
  a, b = b, a

  c = 10
  { a: c } = p

  d = 5
  _x = opt or do
d = 99
0
  end

  e: Option[Int64] = None
  e ??= 7

  a + b + c + d
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (opt, _, stats) = optimize_program(&checked, &cfg);

    assert!(stats.constants_folded >= 5);
    assert!(stats.algebraic_simplifications >= 1);

    // Default param `10 + 20` folded to `30`
    let wd = find_fn(&opt.program, "with_default").unwrap();
    if let Param::Regular {
        default: Some(def_e),
        ..
    } = &wd.params[0]
    {
        assert!(matches!(&def_e.kind, ExprKind::IntLit(s) if s == "30"));
    } else {
        panic!("expected folded default param");
    }

    // In `for_shadowing_safe`, loop body `sum += i` must NOT have `i` replaced by `100`!
    let fs = find_fn(&opt.program, "for_shadowing_safe").unwrap();
    let for_stmt = fn_body_stmts(fs)
        .iter()
        .find(|s| matches!(s.kind, StmtKind::For { .. }))
        .expect("for stmt");
    if let StmtKind::For { body, .. } = &for_stmt.kind {
        if let StmtKind::Assign { value, .. } = &body[0].kind {
            assert!(
                matches!(&value.kind, ExprKind::Ident(n) if n == "i"),
                "loop var `i` must NOT be replaced by outer const `100`, got {value:?}"
            );
        } else {
            panic!("expected assign in for body");
        }
    }

    // In `mutation_blocks_const_prop`, `a`, `b`, `c`, `d` were mutated via swap / destructure / or-block,
    // so the final `a + b + c + d` must NOT be folded to a constant!
    let mb = find_fn(&opt.program, "mutation_blocks_const_prop").unwrap();
    let last = fn_body_stmts(mb).last().unwrap();
    assert!(
        matches!(last.kind, StmtKind::Expr(Expr { kind: ExprKind::Binary { .. }, .. })),
        "mutated variables must not be wrongly const-propagated, got {last:?}"
    );
}

#[test]
fn opt_dfe_and_analysis_for_new_syntax() {
    let src = r#"
module NewSyntaxDfeAndAnalysis

struct Cfg
  val: Int64
end

struct NamedCfg
  name: String
  val: Int64
end

def default_helper -> Int64
  42
end

def or_block_helper -> Int64
  7
end

def update_helper -> Int64
  9
end

def map_helper -> Int64
  11
end

def spread_helper -> Array[Int64]
  [1, 2]
end

def truly_dead -> Int64
  999
end

def uses_default(x: Int64 = default_helper()) -> Int64
  x
end

def pure_update(c: Cfg) -> Cfg
  c with { val: 10 }
end

def cloning_update(c: NamedCfg) -> NamedCfg
  c with { val: 10 }
end

def builds_map -> Map[String, Int64]
  { "a" => map_helper() }
end

def non_tail_in_or_block(n: Int64, opt: Option[Int64]) -> Int64
  if n <= 0
return 0
  end
  v = opt or do
non_tail_in_or_block(n - 1, None)
  end
  v + 1
end

def main -> Int64
  c = Cfg.new(val: 1)
  c2 = c with { val: update_helper() }
  _nc = cloning_update(NamedCfg.new(name: "x", val: 1))
  _m = builds_map()
  _sp = [...spread_helper(), 3]
  opt: Option[Int64] = None
  v = opt or do
or_block_helper()
  end
  _pu = pure_update(c2)
  _nt = non_tail_in_or_block(1, None)
  uses_default() + v
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (opt, analysis, stats) = optimize_program(&checked, &cfg);

    // DFE keeps every helper referenced by new syntax, and eliminates `truly_dead`!
    assert_eq!(stats.dead_fns_eliminated, 1);
    assert!(find_fn(&opt.program, "default_helper").is_some());
    assert!(find_fn(&opt.program, "or_block_helper").is_some());
    assert!(find_fn(&opt.program, "update_helper").is_some());
    assert!(find_fn(&opt.program, "map_helper").is_some());
    assert!(find_fn(&opt.program, "spread_helper").is_some());
    assert!(find_fn(&opt.program, "truly_dead").is_none());

    // Analysis checks:
    assert_eq!(analysis.fn_info["pure_update"].purity, Purity::ReadOnly);
    assert_eq!(analysis.fn_info["cloning_update"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["builds_map"].purity, Purity::Impure);
    assert!(!analysis.fn_info["non_tail_in_or_block"].tail_recursive);
}

#[test]
fn regression_const_shadowing_elsif_true_and_unit_dead_branch() {
    let src = r#"
module ShadowOptTest

const VAL: Int64 = 999

def if_let_shadows_const(opt: Option[Int64]) -> Int64
  if VAL = opt
VAL
  else
0
  end
end

def elsif_true_promotes_to_else(c: Bool) -> Int64
  if c
1
  elsif true
2
  else
3
  end
end

def unit_trailing_dead_if -> Unit
  if false
puts("never")
  end
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O2, TargetArch::X86_64);
    let (opt, _, stats) = optimize_program(&checked, &cfg);

    // `if Some(VAL) = opt` MUST NOT fold `VAL` inside `then_branch` to `999`!
    let f_let = find_fn(&opt.program, "if_let_shadows_const").unwrap();
    let stmts = fn_body_stmts(f_let);
    match &stmts[0].kind {
        StmtKind::Expr(Expr {
            kind: ExprKind::If { then_branch, .. },
            ..
        }) => {
            assert!(
                matches!(
                    &then_branch[0].kind,
                    StmtKind::Expr(Expr { kind: ExprKind::Ident(n), .. }) if n == "VAL"
                ),
                "expected shadowed Ident(\"VAL\"), got {:?}",
                then_branch[0]
            );
        }
        other => panic!("expected If expr, got {other:?}"),
    }

    // `if c { 1 } elsif true { 2 } else { 3 }` promotes `elsif true` into `else_branch = Some([2])`!
    let f_el = find_fn(&opt.program, "elsif_true_promotes_to_else").unwrap();
    match &fn_body_stmts(f_el)[0].kind {
        StmtKind::Expr(Expr {
            kind:
                ExprKind::If {
                    elsifs,
                    else_branch,
                    ..
                },
            ..
        }) => {
            assert!(elsifs.is_empty(), "elsif true should be promoted to else");
            assert!(else_branch.is_some(), "else_branch must be preserved");
        }
        other => panic!("expected If expr, got {other:?}"),
    }

    // Trailing `if false` in `-> Unit` function is removed because `Unit` resolves to `Ty::Unit`.
    let f_u = find_fn(&opt.program, "unit_trailing_dead_if").unwrap();
    assert!(fn_body_stmts(f_u).is_empty());
    assert!(stats.dead_branches_removed >= 2);
}

#[test]
fn regression_purity_user_overrides_contracts_noalias_and_parallel_guards() {
    let src = r#"
module SoundnessAudit

struct Logger
  count: Int64
end

impl Logger
  def len -> Int64
puts("side effect in len")
@count
  end
end

def log(x: Int64) -> Int64
  puts("logging")
  x
end

def calls_user_log(x: Int64) -> Int64
  log(x)
end

def calls_logger_len(l: Logger) -> Int64
  l.len
end

def with_rt_contract(x: Int64) -> Int64
  requires x > 0
  x * 2
end

def calls_contracted(x: Int64) -> Int64
  with_rt_contract(x)
end

def asserts_opt(o: Option[Int64]) -> Int64
  assert o.some?
  o.unwrap_or(0)
end

def div_fn(a: Int64, b: Int64) -> Int64
  a / b
end

def inner_bump(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end

def outer_bump(mut x: Int64, mut y: Int64) -> Unit
  inner_bump(mut x, mut y)
end

def named_bump(mut p: Int64, mut q: Int64) -> Unit
  p += 1
  q += 1
end

def alias_caller -> Unit
  a = 10
  b = 20
  outer_bump(mut a, mut b)
  named_bump(q: mut a, p: mut b)
end

def outer_mut_in_nested_while(cond: Bool, n: Int64) -> Int64
  escaped = 0
  acc = 0
  if cond
i = 0
while i < n
  escaped = i * 2
  acc += escaped
  i += 1
end
  end
  acc + escaped
end

def impure_in_if_rhs(n: Int64) -> Int64
  outer = 0
  acc = 0
  i = 0
  while i < n
acc += if i > 5
  outer = i
  1
else
  0
end
i += 1
  end
  acc + outer
end

def pure_if_rhs_parallel(n: Int64) -> Int64
  acc = 0
  i = 0
  while i < n
t = i * 2
acc += if t > 10
  t
else
  1
end
i += 1
  end
  acc
end
"#;
    let checked = check_str(src).expect("typecheck");
    let cfg = OptConfig::for_level(OptLevel::O3, TargetArch::X86_64);
    let (_, analysis, _) = optimize_program(&checked, &cfg);

    // User-defined `log` and `Logger::len` must NOT be falsely shadowed by pure/readonly builtins!
    assert_eq!(analysis.fn_info["log"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["calls_user_log"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["calls_logger_len"].purity, Purity::Impure);

    // Runtime-contracted function & its caller must be Impure (contracts print & abort).
    assert_eq!(analysis.fn_info["with_rt_contract"].purity, Purity::Impure);
    assert_eq!(analysis.fn_info["calls_contracted"].purity, Purity::Impure);

    // `assert` traps and is Impure / not will_return; integer division is not will_return.
    assert_eq!(analysis.fn_info["asserts_opt"].purity, Purity::Impure);
    assert!(!analysis.fn_info["asserts_opt"].will_return);
    assert!(!analysis.fn_info["div_fn"].will_return);

    // Disjoint calls preserve `noalias` (including named args), while aliased calls
    // (tested directly on AST below as defense-in-depth) strip `noalias` interprocedurally.
    assert_eq!(analysis.fn_info["outer_bump"].noalias_mut_params.len(), 2);
    assert_eq!(analysis.fn_info["inner_bump"].noalias_mut_params.len(), 2);
    assert_eq!(analysis.fn_info["named_bump"].noalias_mut_params.len(), 2);

    // Defense-in-depth: construct an AST where `alias_caller` aliases `mut v` across
    // both positional forwarding (`outer_bump` -> `inner_bump`) and swapped named args (`named_bump`).
    let mut aliased = checked.clone();
    let aliased_prog = demantoid_parser::parse_str(
        r#"
module AliasTest
def inner_bump(mut a: Int64, mut b: Int64) -> Unit
  a += 1
  b += 2
end
def outer_bump(mut x: Int64, mut y: Int64) -> Unit
  inner_bump(mut x, mut y)
end
def named_bump(mut p: Int64, mut q: Int64) -> Unit
  p += 1
  q += 1
end
def alias_caller -> Unit
  v = 10
  outer_bump(mut v, mut v)
  named_bump(q: mut v, p: mut v)
end
"#,
    )
    .expect("parse aliased");
    aliased.program = aliased_prog;
    let (_, aliased_analysis, _) = optimize_program(&aliased, &cfg);
    assert!(aliased_analysis.fn_info["outer_bump"].noalias_mut_params.is_empty());
    assert!(aliased_analysis.fn_info["inner_bump"].noalias_mut_params.is_empty());
    assert!(aliased_analysis.fn_info["named_bump"].noalias_mut_params.is_empty());

    // Loops that mutate outer variables (`escaped` or `outer` inside `if`) must NOT be parallelized,
    // while `pure_if_rhs_parallel` IS safely parallelized with `t` substituted inside `If`!
    assert_eq!(analysis.parallel_loops.len(), 1);
    let par = analysis.parallel_loops.values().next().unwrap();
    assert_eq!(par.reduction_var, "acc");
    assert!(matches!(par.rhs_expr.kind, ExprKind::If { .. }));
    // Verify `t` was substituted inside the `If` expr (no dangling `t` ident)!
    let debug_str = format!("{:?}", par.rhs_expr);
    assert!(
        !debug_str.contains("Ident(\"t\")"),
        "loop-local `t` must be substituted inside If rhs_expr: {debug_str}"
    );
}
