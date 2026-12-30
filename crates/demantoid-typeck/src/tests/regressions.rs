use crate::*;
use std::path::{Path, PathBuf};

#[test]
fn typechecks_all_stdlib_files() {
    let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("std");
    let mut files = Vec::new();
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).expect("read std dir").flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|e| e == "dm") {
                out.push(p);
            }
        }
    }
    walk(&std_root, &mut files);
    files.sort();
    assert!(!files.is_empty());
    for path in files {
        if let Err(errs) = load_and_check(&path, Some(&std_root)) {
            let src = std::fs::read_to_string(&path).unwrap_or_default();
            let name = path.display().to_string();
            let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
            panic!("Typecheck failed for stdlib file {name}:\n{}", rendered.join("\n\n"));
        }
    }
}

#[test]
fn rejects_views_hidden_in_nested_containers_and_refined_types() {
    let refined_view = r#"
module BadRefinedView
type NonEmptyStr = StrView where s.size > 0
struct Holder
  s: NonEmptyStr
end
"#;
    let errs = check_str(refined_view).expect_err("refined StrView inside persistent struct must fail");
    assert!(errs[0].message.contains("second-class view"));

    let fixed_arr_view = r#"
module BadFixedView
struct Holder
  parts: FixedArray[StrView, 4]
end
"#;
    let errs2 = check_str(fixed_arr_view).expect_err("FixedArray[StrView, 4] in persistent struct must fail");
    assert!(errs2[0].message.contains("second-class view"));

    let map_view = r#"
module BadMapView
struct Holder
  m: Map[String, StrView]
end
"#;
    let errs3 = check_str(map_view).expect_err("Map[String, StrView] in persistent struct must fail");
    assert!(errs3[0].message.contains("second-class view"));

    let nested_arr_view = r#"
module BadNestedArrView
struct Holder
  xs: Option[Array[StrView]]
end
"#;
    let errs4 = check_str(nested_arr_view).expect_err("Option[Array[StrView]] in persistent struct must fail");
    assert!(errs4[0].message.contains("second-class view"));
}

#[test]
fn view_escape_in_elsif_rejected_and_param_view_match_allowed() {
    let bad_elsif = r#"
module BadElsifEscape
def leak(x: Int64, s: StrView) -> StrView
  if x == 1
s
  elsif x == 2
local_s = "tmp #{x}"
local_s.as_str
  else
s
  end
end
"#;
    let errs = check_str(bad_elsif).expect_err("leaking local view in elsif must fail");
    assert!(errs[0].message.contains("view escape"));

    let good_match = r#"
module GoodMatchView
def pick(a: StrView, b: StrView, flag: Bool) -> StrView
  match flag
  when true then a
  when false then b
  end
end
"#;
    check_str(good_match).expect("returning param view from match must pass");
}

#[test]
fn checks_return_types_branch_types_and_missing_return_values() {
    let bad_tail = r#"
module BadTail
def foo -> Int64
  "not an int"
end
"#;
    let errs = check_str(bad_tail).expect_err("returning String from Int64 fn must fail");
    assert!(errs[0].message.contains("return type mismatch"));

    let bad_ret = r#"
module BadRet
def foo(c: Bool) -> Bool
  return "nope" if c
  true
end
"#;
    let errs2 = check_str(bad_ret).expect_err("guarded return of String from Bool fn must fail");
    assert!(errs2[0].message.contains("return type mismatch"));

    let bare_ret = r#"
module BareRet
def foo -> Int64
  return
end
"#;
    let errs3 = check_str(bare_ret).expect_err("bare return in Int64 fn must fail");
    assert!(errs3[0].message.contains("missing return value"));

    let bad_branch = r#"
module BadBranch
def foo(c: Bool) -> Int64
  if c
1
  else
"oops"
  end
end
"#;
    let errs4 = check_str(bad_branch).expect_err("mismatched if/else branch types must fail");
    assert!(errs4[0].message.contains("type mismatch"));
}

#[test]
fn mvs_aliasing_receiver_fieldref_take_and_move_propagation() {
    let field_alias = r#"
module FieldAlias
struct Acc
  bal: Int64
end
struct Bank
  a: Acc
end
def swap!(mut x: Acc, mut y: Acc)
  x.bal += y.bal
end
impl Bank
  def bad
swap!(mut @a, mut @a)
  end
end
"#;
    let errs = check_str(field_alias).expect_err("mut @a aliased twice must fail");
    assert!(errs[0].message.contains("mutable aliasing"));

    let recv_alias = r#"
module RecvAlias
struct Acc
  bal: Int64
end
impl Acc
  def merge!(mut other: Acc)
@bal += other.bal
  end
end
def bad
  a = Acc.new(bal: 10)
  a.merge!(mut a)
end
"#;
    let errs2 = check_str(recv_alias).expect_err("receiver aliasing mut arg must fail");
    assert!(errs2[0].message.contains("MVS rule"));

    let take_borrow = r#"
module TakeBorrow
struct Boxed
  val: Int64
end
def both(a: Boxed, take b: Boxed) -> Int64 = a.val + b.val
def bad -> Int64
  x = Boxed.new(val: 1)
  both(x, take x)
end
"#;
    let errs3 = check_str(take_borrow).expect_err("borrowing and taking same var in call must fail");
    assert!(errs3[0].message.contains("MVS rule"));

    let moved_in_if = r#"
module MoveInIf
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def bad(c: Bool) -> Int64
  x = Boxed.new(val: 1)
  if c
_ = consume(take x)
  end
  x.val
end
"#;
    let errs4 = check_str(moved_in_if).expect_err("use after conditional move in if must fail");
    assert!(errs4[0].message.contains("use of moved value"));

    let moved_in_loop = r#"
module MoveInLoop
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def bad(n: Int64)
  x = Boxed.new(val: 1)
  i = 0
  while i < n
_ = consume(take x)
i += 1
  end
end
"#;
    let errs5 = check_str(moved_in_loop).expect_err("moving outer var inside loop must fail");
    assert!(errs5[0].message.contains("use of moved value"));

    // Moving inside a diverging `if` branch is safe after the `if`!
    let safe_diverging_move = r#"
module SafeDivMove
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def ok(c: Bool) -> Int64
  x = Boxed.new(val: 1)
  if c
return consume(take x)
  end
  x.val
end
"#;
    check_str(safe_diverging_move).expect("move in diverging if branch is safe on fallthrough");
}

#[test]
fn option_narrowing_invalidated_across_if_and_uses_read_only_enforced() {
    let bad_narrow = r#"
module BadNarrowIf
def f(opt: Option[Int64], c: Bool) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  if c
x = None
  end
  y: Int64 = x
  y
end
"#;
    let errs = check_str(bad_narrow).expect_err("unnarrowing inside if must propagate");
    assert!(errs[0].message.contains("type mismatch"));

    let bad_uses_mut = r#"
module BadUsesMut
struct State
  count: Int64
end
def bump!(mut x: Int64)
  x += 1
end
impl State
  def bad(uses(@count))
bump!(mut @count)
  end
end
"#;
    let errs2 = check_str(bad_uses_mut).expect_err("passing mut @count violates read-only uses(@count)");
    assert!(errs2[0].message.contains("cannot mutate `@count`"));
}

#[test]
fn no_alloc_nested_module_and_allocating_methods_rejected() {
    let nested_no_alloc = r#"
module Outer
module Inner
  no_alloc
  def bad
_m = Map[String, Int64].new
  end
end
"#;
    let errs = check_str(nested_no_alloc).expect_err("Map.new in nested no_alloc module must fail");
    assert!(errs[0].message.contains("no_alloc"));

    let array_map = r#"
module NoAllocArrMap
  no_alloc
def bad(xs: Array[Int64]) -> Array[Int64]
  xs.select { it > 0 }
end
"#;
    let errs2 = check_str(array_map).expect_err("Array.select in no_alloc must fail");
    assert!(errs2[0].message.contains("no_alloc"));

    let str_upcase = r#"
module NoAllocUpcase
  no_alloc
def bad(s: StrView) -> String
  s.upcase
end
"#;
    let errs3 = check_str(str_upcase).expect_err("StrView.upcase in no_alloc must fail");
    assert!(errs3[0].message.contains("no_alloc"));
}

#[test]
fn generic_substitution_unification_and_trait_bounds() {
    let bad_generic_ret = r#"
module BadGenRet
def identity[T](x: T) -> T
  x
end
def main
  b: Bool = identity(42)
end
"#;
    let errs = check_str(bad_generic_ret).expect_err("identity(42) returns Int64, not Bool");
    assert!(errs[0].message.contains("type mismatch"));

    let bad_unify = r#"
module BadUnify
def same[T](a: T, b: T) -> T
  a
end
def main
  _ = same(1, "hello")
end
"#;
    let errs2 = check_str(bad_unify).expect_err("same(1, \"hello\") must fail generic unification");
    assert!(errs2[0].message.contains("type mismatch"));

    let bad_bound = r#"
module BadBound
trait Show
  def show -> String
end
struct Plain
  x: Int64
end
def display[T: Show](v: T) -> String
  v.show
end
def main -> String
  p = Plain.new(x: 1)
  display(p)
end
"#;
    let errs3 = check_str(bad_bound).expect_err("Plain does not implement Show");
    assert!(errs3[0].message.contains("does not satisfy trait bound `Show`"));
}

#[test]
fn match_exhaustiveness_variant_validation_and_pattern_option_binding() {
    let non_exhaustive_enum = r#"
module NonExEnum
enum Color = Red | Green | Blue
def code(c: Color) -> Int64
  match c
  when Red then 1
  when Green then 2
  end
end
"#;
    let errs = check_str(non_exhaustive_enum).expect_err("missing Blue variant must fail");
    assert!(errs[0].message.contains("non-exhaustive"));
    assert!(errs[0].message.contains("Blue"));

    let refutable_opt = r#"
module RefutableOpt
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(1) then 10
  when None then 0
  end
end
"#;
    let errs2 = check_str(refutable_opt).expect_err("Some(1) does not cover all Some(_) values");
    assert!(errs2[0].message.contains("non-exhaustive"));

    let unknown_variant = r#"
module BadVar
enum Color = Red | Green
def f -> Color
  Color::Purple
end
"#;
    let errs3 = check_str(unknown_variant).expect_err("unknown variant Purple must fail");
    assert!(errs3[0].message.contains("unknown variant `Purple`"));

    let for_opt_not_unwrapped = r#"
module ForOpt
def f(xs: Array[Option[Int64]])
  for x in xs
n: Int64 = x
  end
end
"#;
    let errs4 = check_str(for_opt_not_unwrapped)
        .expect_err("for loop over Array[Option[Int64]] must bind Option[Int64], not Int64");
    assert!(errs4[0].message.contains("type mismatch"));
}

#[test]
fn const_typechecking_duplicate_named_arg_and_coalesce_fallback() {
    let bad_const = r#"
module BadConst
const PORT: Int64 = "not a number"
"#;
    let errs = check_str(bad_const).expect_err("const initializer type mismatch must fail");
    assert!(errs[0].message.contains("type mismatch in const `PORT`"));

    let dup_arg = r#"
module DupArg
def add(a: Int64, b: Int64) -> Int64 = a + b
def main -> Int64
  add(a: 1, a: 2)
end
"#;
    let errs2 = check_str(dup_arg).expect_err("duplicate named argument must fail");
    assert!(errs2[0].message.contains("duplicate argument `a`"));

    let bad_coalesce = r#"
module BadCoalesceFallback
def f(opt: Option[Int64]) -> Int64
  opt ?? "wrong"
end
"#;
    let errs3 = check_str(bad_coalesce).expect_err("mismatched ?? fallback type must fail");
    assert!(errs3[0].message.contains("type mismatch in `??`"));

    let nil_coalesce = r#"
module NilCoalesce
def f -> Bool
  x: Int64 = nil ?? 42
  x == 42
end
"#;
    check_str(nil_coalesce).expect("nil ?? 42 must infer Int64");

    let suffixed_lit = r#"
module SuffixedLit
def f
  xs = [1_u8, 2_u8]
  b: Array[Bool] = xs
end
"#;
    let errs4 = check_str(suffixed_lit).expect_err("Array[UInt8] must not coerce to Array[Bool]");
    assert!(errs4[0].message.contains("type mismatch"));
}

#[test]
fn cfg_filtering_in_typeck_ignores_inactive_invalid_code_and_catches_active() {
    let src = r#"
module CfgTypeckTest

#[cfg(os = "windows")]
def platform_val -> Int64
  # Deliberately invalid type error — must only fail on Windows!
  x: Int64 = "not_an_int_on_windows"
  x
end

#[cfg(os = "linux")]
def platform_val -> Int64
  42
end

struct Sock
  #[cfg(unix)]
  fd: Int32
  #[cfg(windows)]
  handle: Int64
end

impl Sock
  #[cfg(unix)]
  def raw -> Int64
@fd.to_i64
  end

  #[cfg(windows)]
  def raw -> Int64
@handle
  end
end

def stmt_level -> Int64
  #[cfg(os = "windows")]
  return "bad_stmt_type"
  #[cfg(os = "linux")]
  return 7
end

def main -> Int64
  os_name: StrView = Target.os
  arch_name: StrView = Target.arch
  fam_name: StrView = Target.family
  _u: Bool = Target.is_unix?
  _w: Bool = Target.is_windows?
  _wa: Bool = Target.is_wasm?
  platform_val + stmt_level + os_name.len + arch_name.len + fam_name.len
end
"#;
    let linux_ctx = CfgContext::new(TargetOs::Linux, "x86_64", false);
    let win_ctx = CfgContext::new(TargetOs::Windows, "x86_64", false);

    check_str_with_cfg(src, &linux_ctx).expect("should typecheck cleanly on Linux");
    let win_errs =
        check_str_with_cfg(src, &win_ctx).expect_err("must fail on Windows due to active errors");
    assert!(
        win_errs.iter().any(|e| e.message.contains("type mismatch")),
        "expected type mismatch on Windows, got: {win_errs:?}"
    );
}

#[test]
fn fn_types_lambdas_mem_and_atomic_typecheck_and_reject_captures() {
    let valid = r#"
module LangExtTypeck
no_alloc

#[repr(C)]
struct Pair
  a: UInt8
  b: UInt64
end

struct Route
  handler: Fn(Int64) -> Int64
end

def double(x: Int64) -> Int64 = x * 2

def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64
  f(x)
end

def main -> Int64
  r = Route.new(handler: |n| n + 1)
  a = apply(double, 10)
  b = apply(|x| x + 5, 10)
  c = r.handler(a + b)
  sz = Mem.size_of[Pair]()
  al = Mem.align_of[Pair]()
  Mem.compiler_fence()
  Mem.memory_fence()
  Atomic.fence_acquire()
  Atomic.fence_release()
  Atomic.fence_seq_cst()
  x: Int64 = 0
  p: RawPtr = Mem.addr_of(mut x)
  Atomic.store_i64(p, 42)
  v = Atomic.load_i64(p)
  _ok: Bool = Atomic.cas_i64(p, 42, 43)
  c + v + sz.to_i64 + al.to_i64
end
"#;
    check_str(valid).expect("valid Fn/Mem/Atomic/no_alloc program should typecheck");

    let capturing = r#"
module BadCapture
def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)
def main -> Int64
  offset = 10
  apply(|x| x + offset, 5)
end
"#;
    let errs = check_str(capturing).expect_err("capturing local var in Fn lambda must fail");
    assert!(
        errs.iter().any(|e| e.message.contains("cannot capture local variable `offset`")),
        "expected capture diagnostic, got: {errs:?}"
    );
}

#[test]
fn typeck_review_soundness_regressions() {
    // 1. Omitted `mut` at call site still catches MVS aliasing
    let alias_no_mut = r#"
struct Acc
  bal: Int64
end
def swap!(mut a: Acc, mut b: Acc)
  a.bal = b.bal
end
def main
  acc = Acc.new(bal: 10)
  swap!(acc, acc)
end
"#;
    assert!(check_str(alias_no_mut).is_err(), "omitted mut aliasing must be rejected");

    // 2. Omitted `take` at call site still catches use-after-move
    let move_no_take = r#"
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main -> Int64
  x = Boxed.new(val: 1)
  y = consume(x)
  y + x.val
end
"#;
    assert!(check_str(move_no_take).is_err(), "omitted take use-after-move must be rejected");

    // 3. Direct String -> StrView local view escape rejected
    let str_escape = r#"
def leak -> StrView
  local_s = "a #{1}"
  local_s
end
"#;
    assert!(check_str(str_escape).is_err(), "direct String->StrView local escape must be rejected");

    // 4. `??` and `??=` propagate LocalOwned origin
    let coalesce_escape = r#"
def leak(opt: StrView?) -> StrView
  local_s = "a #{1}"
  opt ?? local_s.as_str
end
"#;
    assert!(check_str(coalesce_escape).is_err(), "?? local view escape must be rejected");

    let coalesce_assign_escape = r#"
def leak(opt: StrView?) -> StrView?
  local_s = "a #{1}"
  x = opt
  x ??= local_s.as_str
  x
end
"#;
    assert!(check_str(coalesce_assign_escape).is_err(), "??= local view escape must be rejected");

    // 5. `no_alloc` rejects string `+` concatenation
    let no_alloc_concat = r#"
no_alloc
def bad(a: StrView, b: StrView) -> String
  a + b
end
"#;
    assert!(check_str(no_alloc_concat).is_err(), "no_alloc must reject StrView + StrView");

    // 6. Struct literal constructor rejects unknown field & type mismatch
    let bad_ctor = r#"
struct Config
  port: Int64
end
def main
  _c = Config.new(port: "not_an_int", bogus: 1)
end
"#;
    let cerrs = check_str(bad_ctor).expect_err("bad struct ctor must fail");
    assert!(cerrs.iter().any(|e| e.message.contains("unknown field `bogus`")));
    assert!(cerrs.iter().any(|e| e.message.contains("type mismatch for field `port`")));

    // 7. Loop ending in `next` still catches use-after-move
    let loop_next_uam = r#"
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main(n: Int64)
  x = Boxed.new(val: 1)
  i = 0
  while i < n
_y = consume(take x)
i += 1
next
  end
end
"#;
    assert!(check_str(loop_next_uam).is_err(), "loop with `next` must catch use-after-move");

    // 8. Branchless `if` returns Unit (rejected as Int64 return)
    let branchless_if = r#"
def bad(c: Bool) -> Int64
  if c
42
  end
end
"#;
    assert!(check_str(branchless_if).is_err(), "branchless if must not satisfy Int64 return");

    // 9. Wrong enum prefix in pattern rejected
    let wrong_enum_pat = r#"
enum Color = Red | Blue
enum Fruit = Red | Green
def bad(c: Color) -> Int64
  match c
  when Fruit::Red
1
  when _
0
  end
end
"#;
    assert!(check_str(wrong_enum_pat).is_err(), "wrong enum prefix must be rejected");
}

#[test]
fn option_a_string_and_strview_typeck() {
    // 1. StrView in params, returns, view struct, if/match, extend StrView callable on String
    let ok_strview = r#"
module OptionAStrViewOk

view struct SpanView
  text: StrView
  offset: Int64
end

extend StrView
  def doubled_len -> Int64
self.byte_len * 2
  end
end

def pick(flag: Bool, a: StrView, b: String) -> StrView
  if flag then a else b end
end

def pick_match(n: Int64, a: StrView, b: String) -> StrView
  match n
  when 0 then a
  when _ then b
  end
end

def inspect_view(v: StrView) -> Int64
  sv = SpanView.new(text: v, offset: 0)
  sv.text.size + sv.text.len + sv.text.byte_len + sv.text.doubled_len
end

def main -> Int64
  s = "hello world"
  sv = SpanView.new(text: s, offset: 1)
  n1 = inspect_view(s)
  n2 = s.doubled_len
  n3 = pick(true, sv.text, s).byte_len
  n4 = pick_match(1, sv.text, s).byte_len
  b: UInt8 = s[0]
  sub: StrView = s[0...5]
  sub2: StrView = s.slice_bytes(0, 5)
  o1: Option[Int64] = s.find("world")
  o2: Option[Int64] = s.rfind("l")
  o3: Option[Int64] = s.find_char('o')
  o4: Option[Int64] = s.rfind_char('l')
  _ = (b, sub, sub2, o1, o2, o3, o4)
  n1 + n2 + n3 + n4
end
"#;
    check_str(ok_strview).expect("StrView positive test must pass");

    // 2. StrView rejected in regular struct (non-view)
    let bad_struct = r#"
struct BadHolder
  v: StrView
end
"#;
    assert!(
        check_str(bad_struct).is_err(),
        "regular struct containing StrView must be rejected"
    );

    // 3. StrView escaping local String (direct, slice_bytes, and s[a...b]) rejected
    let bad_escape_direct = r#"
def leak -> StrView
  s = String.new
  s.push!("local")
  s
end
"#;
    assert!(
        check_str(bad_escape_direct).is_err(),
        "returning StrView from local String must be rejected"
    );

    let bad_escape_index = r#"
def leak -> StrView
  s = "hello #{123}"
  s[0...4]
end
"#;
    assert!(
        check_str(bad_escape_index).is_err(),
        "returning local String range index s[0...4] as StrView must be rejected"
    );

    let bad_escape_slice_bytes = r#"
def leak -> StrView
  s = "hello #{123}"
  s.slice_bytes(0, 4)
end
"#;
    assert!(
        check_str(bad_escape_slice_bytes).is_err(),
        "returning local String.slice_bytes as StrView must be rejected"
    );

    // 4. MVS mutability: mutable locals & mut/take params allowed; immutable String param & StrView rejected
    let ok_mut_string = r#"
def append_all(mut dst: String, suffix: StrView)
  dst << "a" << 42 << true
  dst.push!("b")
  dst.push_str!(suffix)
  dst.push_byte!(65_u8)
  dst.push_char!('!')
  dst.reserve!(32)
  dst.truncate!(4)
  dst.clear!()
end

def consume_mut(take s: String) -> String
  s.push!("_ok")
  s
end

def main -> String
  mut s = String.new
  s2 = String.with_capacity(64)
  append_all(mut s, s2)
  consume_mut(take s)
end
"#;
    check_str(ok_mut_string).expect("mutable String operations must pass");

    // Explicitly verify each immutable String param mutation fails with MVS error
    for (label, body) in [
        ("push!", "s.push!(\"x\")"),
        ("push_str!", "s.push_str!(\"x\")"),
        ("push_byte!", "s.push_byte!(65_u8)"),
        ("push_char!", "s.push_char!('x')"),
        ("clear!", "s.clear!()"),
        ("reserve!", "s.reserve!(16)"),
        ("truncate!", "s.truncate!(1)"),
        ("shl", "s << \"x\""),
    ] {
        let src = format!("def bad(s: String)\n  {body}\nend\n");
        let errs = check_str(&src).expect_err(&format!(
            "immutable String param must reject `{label}`"
        ));
        assert!(
            errs.iter().any(|e| e.message.contains("cannot mutate immutable parameter")),
            "expected immutable param diagnostic for `{label}`, got: {errs:?}"
        );
    }

    // Passing immutable String param as `mut` to another function must fail
    let bad_pass_mut = r#"
def mutator(mut x: String)
  x.push!("!")
end
def bad(s: String)
  mutator(mut s)
end
"#;
    assert!(
        check_str(bad_pass_mut).is_err(),
        "passing immutable String param as mut must be rejected"
    );

    // Passing `String` field of an immutable struct param (`mut h.name` or implicit `h.name`) must fail
    let bad_struct_field_mut_explicit = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def bad(h: Holder)
  mutator(mut h.name)
end
"#;
    assert!(
        check_str(bad_struct_field_mut_explicit).is_err(),
        "passing `mut h.name` on immutable struct param must be rejected"
    );

    let bad_struct_field_mut_implicit = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def bad(h: Holder)
  mutator(h.name)
end
"#;
    assert!(
        check_str(bad_struct_field_mut_implicit).is_err(),
        "passing `h.name` implicitly to mut String param on immutable struct param must be rejected"
    );

    let ok_struct_field_mut = r#"
struct Holder
  name: String
end
def mutator(mut x: String)
  x.push!("!")
end
def good(mut h: Holder)
  mutator(mut h.name)
end
"#;
    check_str(ok_struct_field_mut)
        .expect("passing `mut h.name` on mutable struct param must pass");

    // Mutating StrView must fail
    let bad_strview_push = r#"
def bad(v: StrView)
  v.push!("x")
end
"#;
    assert!(
        check_str(bad_strview_push).is_err(),
        "StrView.push! must be rejected"
    );

    // 5. no_alloc rejects String constructors, mutators, and clone, while allowing StrView
    let ok_no_alloc_strview = r#"
no_alloc
def scan(v: StrView) -> Int64
  sub: StrView = v[0...2]
  b: UInt8 = v[0]
  o = v.find("ab")
  o2 = v.rfind("ab")
  o3 = v.find_char('a')
  o4 = v.rfind_char('a')
  _ = (sub, b, o, o2, o3, o4)
  v.byte_len + v.slice_bytes(0, 1).size
end
"#;
    check_str(ok_no_alloc_strview).expect("no_alloc must allow StrView read-only operations");

    for (label, stmt) in [
        ("String.new", "_s = String.new"),
        ("String.with_capacity", "_s = String.with_capacity(32)"),
        ("push!", "s.push!(\"a\")"),
        ("push_str!", "s.push_str!(\"a\")"),
        ("push_byte!", "s.push_byte!(65_u8)"),
        ("push_char!", "s.push_char!('a')"),
        ("clear!", "s.clear!()"),
        ("reserve!", "s.reserve!(16)"),
        ("truncate!", "s.truncate!(0)"),
        ("shl", "s << \"a\""),
        ("clone", "_c = s.clone"),
    ] {
        let src = format!("no_alloc\ndef bad(mut s: String)\n  {stmt}\nend\n");
        assert!(
            check_str(&src).is_err(),
            "no_alloc must reject `{label}`"
        );
    }

    // 6. Indexing type precision: s[i] is UInt8 (not Unknown!), s[a...b] is StrView (not Int64!)
    let bad_idx_ty = r#"
def bad(s: String) -> String
  s[0]
end
"#;
    assert!(
        check_str(bad_idx_ty).is_err(),
        "s[0] is UInt8 and must not coerce to String"
    );
    let bad_slice_ty = r#"
def bad(s: String) -> Int64
  s[0...2]
end
"#;
    assert!(
        check_str(bad_slice_ty).is_err(),
        "s[0...2] is StrView and must not coerce to Int64"
    );

    // 7. find/rfind/find_char/rfind_char type checking
    let bad_find_arg = r#"
def bad(s: StrView) -> Option[Int64]
  s.find(123)
end
"#;
    assert!(
        check_str(bad_find_arg).is_err(),
        "find(123) must fail type check"
    );
    let bad_find_ret = r#"
def bad(s: StrView) -> Int64
  s.find("x")
end
"#;
    assert!(
        check_str(bad_find_ret).is_err(),
        "find returns Option[Int64], not Int64"
    );

    // 8. Heterogeneous Map[String, V] lookup with StrView
    let ok_map_lookup = r#"
def lookup(m: Map[String, Int64], k: StrView) -> Bool
  a: Option[Int64] = m.get(k)
  b: Option[Int64] = m[k]
  c: Bool = m.has?(k)
  d: Bool = m.contains?(k)
  e: Option[Int64] = m.remove!(k)
  f: Bool = k in m
  _ = (a, b, e)
  c && d && f
end
"#;
    check_str(ok_map_lookup).expect("Map[String, V] lookup with StrView must pass");

    let bad_map_lookup = r#"
def bad(m: Map[String, Int64]) -> Option[Int64]
  m.get(42)
end
"#;
    assert!(
        check_str(bad_map_lookup).is_err(),
        "Map[String, Int64].get(42) must fail type check"
    );

    // 9. ffi.CStr hygiene alongside bare CStr
    let ok_ffi_cstr = r#"
extern_spec("libc")
  def c_strlen(s: ffi.CStr) -> Size as "strlen"
end
def helper(p: ffi.CStr, q: CStr) -> ffi.CStr
  _ = q
  p
end
"#;
    check_str(ok_ffi_cstr).expect("ffi.CStr and bare CStr must typecheck cleanly");

    // 10. Stage 3b removals: clear diagnostics for removed `Str`, `StringBuf`, `StrView.as_cstr`, `take_graphemes`
    let removed_str = "def bad(s: Str) -> Int64 = s.size\n";
    let errs_str = check_str(removed_str).expect_err("bare Str must be rejected");
    assert!(
        errs_str.iter().any(|e| e.message.contains("use `StrView` instead of `Str`")),
        "expected StrView migration diagnostic, got: {errs_str:?}"
    );

    let removed_strbuf_type = "def bad(b: StringBuf) -> Int64 = 0\n";
    let errs_sb1 = check_str(removed_strbuf_type).expect_err("StringBuf type must be rejected");
    assert!(
        errs_sb1.iter().any(|e| e.message.contains("StringBuf has been removed")),
        "expected StringBuf removal diagnostic, got: {errs_sb1:?}"
    );

    let removed_strbuf_ctor = "def bad -> String\n  b = StringBuf.new\n  b\nend\n";
    let errs_sb2 = check_str(removed_strbuf_ctor).expect_err("StringBuf.new must be rejected");
    assert!(
        errs_sb2.iter().any(|e| e.message.contains("StringBuf has been removed")),
        "expected StringBuf.new removal diagnostic, got: {errs_sb2:?}"
    );

    let removed_view_cstr = "def bad(v: StrView) -> ffi.CStr = v.as_cstr\n";
    let errs_cstr = check_str(removed_view_cstr).expect_err("StrView.as_cstr must be rejected");
    assert!(
        errs_cstr.iter().any(|e| e.message.contains("cannot call `.as_cstr` on a `StrView`")),
        "expected StrView.as_cstr diagnostic, got: {errs_cstr:?}"
    );

    let removed_take_g = "def bad(s: String) -> StrView = s.take_graphemes(2)\n";
    let errs_tg = check_str(removed_take_g).expect_err("take_graphemes must be rejected");
    assert!(
        errs_tg.iter().any(|e| e.message.contains("take_graphemes")),
        "expected take_graphemes removal diagnostic, got: {errs_tg:?}"
    );
}

#[test]
fn option_result_methods_rejected_on_non_option_result_types() {
    // Negative: .unwrap / .unwrap_or on Int64 and Array[Int64].pop!
    let bad_int_unwrap = r#"
def bad(x: Int64) -> Int64
  x.unwrap
end
"#;
    let errs = check_str(bad_int_unwrap).expect_err("Int64.unwrap must fail typecheck");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
        "expected non-Option/Result diagnostic for Int64.unwrap, got: {errs:?}"
    );

    let bad_int_unwrap_or = r#"
def bad(x: Int64) -> Int64
  x.unwrap_or(0)
end
"#;
    let errs = check_str(bad_int_unwrap_or).expect_err("Int64.unwrap_or must fail typecheck");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `.unwrap_or` on non-Option/Result type")),
        "expected non-Option/Result diagnostic for Int64.unwrap_or, got: {errs:?}"
    );

    let bad_pop_unwrap = r#"
def bad(mut stack: Array[Int64]) -> Int64
  stack.pop!.unwrap
end
"#;
    let errs =
        check_str(bad_pop_unwrap).expect_err("Array[Int64].pop!.unwrap must fail typecheck");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
        "expected non-Option/Result diagnostic for stack.pop!.unwrap, got: {errs:?}"
    );

    // Negative: Option-only predicates on Int64 and Result
    for (label, code, expected_method) in [
        (
            "Int64.some?",
            "def bad(x: Int64) -> Bool = x.some?\n",
            ".some?",
        ),
        (
            "Int64.is_some?",
            "def bad(x: Int64) -> Bool = x.is_some?\n",
            ".is_some?",
        ),
        (
            "Int64.none?",
            "def bad(x: Int64) -> Bool = x.none?\n",
            ".none?",
        ),
        (
            "Int64.is_none?",
            "def bad(x: Int64) -> Bool = x.is_none?\n",
            ".is_none?",
        ),
        (
            "Result.some?",
            "def bad(r: Result[Int64, String]) -> Bool = r.some?\n",
            ".some?",
        ),
        (
            "Result.none?",
            "def bad(r: Result[Int64, String]) -> Bool = r.none?\n",
            ".none?",
        ),
    ] {
        let errs = check_str(code).expect_err(&format!("{label} must fail typecheck"));
        assert!(
            errs.iter().any(|e| e.message.contains(expected_method)
                && e.message.contains("non-Option type")),
            "expected non-Option diagnostic for {label}, got: {errs:?}"
        );
    }

    // Negative: Result-only methods on Int64 and Option
    for (label, code, expected_method) in [
        ("Int64.ok?", "def bad(x: Int64) -> Bool = x.ok?\n", ".ok?"),
        (
            "Int64.is_ok?",
            "def bad(x: Int64) -> Bool = x.is_ok?\n",
            ".is_ok?",
        ),
        (
            "Int64.err?",
            "def bad(x: Int64) -> Bool = x.err?\n",
            ".err?",
        ),
        (
            "Int64.is_err?",
            "def bad(x: Int64) -> Bool = x.is_err?\n",
            ".is_err?",
        ),
        (
            "Int64.unwrap_err",
            "def bad(x: Int64) -> Int64 = x.unwrap_err\n",
            ".unwrap_err",
        ),
        (
            "Option.ok?",
            "def bad(o: Option[Int64]) -> Bool = o.ok?\n",
            ".ok?",
        ),
        (
            "Option.err?",
            "def bad(o: Option[Int64]) -> Bool = o.err?\n",
            ".err?",
        ),
        (
            "Option.unwrap_err",
            "def bad(o: Option[Int64]) -> Int64 = o.unwrap_err\n",
            ".unwrap_err",
        ),
    ] {
        let errs = check_str(code).expect_err(&format!("{label} must fail typecheck"));
        assert!(
            errs.iter().any(|e| e.message.contains(expected_method)
                && e.message.contains("non-Result type")),
            "expected non-Result diagnostic for {label}, got: {errs:?}"
        );
    }

    // Negative: safe navigation unwrapping Option[Int64] then calling .unwrap on Int64
    let bad_safe_nav_unwrap = r#"
def bad(o: Option[Int64]) -> Option[Int64]
  o&.unwrap
end
"#;
    let errs =
        check_str(bad_safe_nav_unwrap).expect_err("Option[Int64]&.unwrap must fail typecheck");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `.unwrap` on non-Option/Result type")),
        "expected non-Option/Result diagnostic for o&.unwrap, got: {errs:?}"
    );

    // Positive: Option[T], narrowed Option[T], Result[T, E], Array[T].pop!, Array[T].none?
    let ok_code = r#"
def ok_option(o: Option[Int64]) -> Int64
  a: Bool = o.some?
  b: Bool = o.is_some?
  c: Bool = o.none?
  d: Bool = o.is_none?
  v1: Int64 = o.unwrap_or(0)
  v2: Int64 = if Some(v) = o then v else 0 end
  _ = (a, b, c, d)
  v1 + v2
end

def ok_option_guard(o: Option[Int64]) -> Int64
  return 0 if o.none?
  o
end

def ok_result(r: Result[Int64, String]) -> Int64
  a: Bool = r.ok?
  b: Bool = r.is_ok?
  c: Bool = r.err?
  d: Bool = r.is_err?
  _ = (a, b, c, d)
  match r
    when Ok(v) then v
    when Err(_e) then r.unwrap_or(0)
  end
end

def ok_array_pop_and_none(mut xs: Array[Int64]) -> Int64
  no_neg: Bool = xs.none? { |x| x < 0 }
  top: Int64 = xs.pop!
  if no_neg then top else 0 end
end
"#;
    check_str(ok_code).expect("valid Option, Result, and Array.pop!/none? usage must pass");
}

#[test]
fn test_wave6_array_filled_and_extend_bytes() {
    let ok = r#"
struct Pair
  a: Int64
  b: Int64
end

def ok_filled_and_extend(mut buf: Array[UInt8], sv: StrView, own: String) -> Int64
  z = Array[Int64].filled(16, 0)
  b = Array[UInt8].filled(8_u64, 1_u8)
  f = Array[Float64].filled(4, 0.0)
  p = Array[Pair].filled(3, Pair.new(a: 1, b: 2))
  buf.extend_bytes!(sv)
  buf.extend_bytes!(own)
  buf.extend_bytes!(buf.as_bytes)
  z.len.to_i64 + b.len.to_i64 + f.len.to_i64 + p.len.to_i64
end
"#;
    check_str(ok).expect("valid Array.filled and extend_bytes! must pass");

    // Wrong arg count
    let bad_argc = "def f\n  _a = Array[Int64].filled(10)\nend\n";
    assert!(check_str(bad_argc).is_err(), "filled with 1 arg must fail");

    // Non-integer length
    let bad_len = "def f\n  _a = Array[Int64].filled(\"bad\", 0)\nend\n";
    assert!(check_str(bad_len).is_err(), "filled with Str length must fail");

    // Value type mismatch
    let bad_val = "def f\n  _a = Array[Int64].filled(4, \"nope\")\nend\n";
    assert!(check_str(bad_val).is_err(), "filled with mismatched value must fail");

    // Droppable element type rejected
    let bad_drop = "def f\n  _a = Array[String].filled(4, String.new)\nend\n";
    assert!(check_str(bad_drop).is_err(), "filled with droppable String must fail");

    // extend_bytes! on non-UInt8 array
    let bad_elem = "def f(mut xs: Array[Int64])\n  xs.extend_bytes!(\"hi\")\nend\n";
    assert!(check_str(bad_elem).is_err(), "extend_bytes! on Array[Int64] must fail");

    // extend_bytes! on immutable param
    let bad_mut = "def f(xs: Array[UInt8])\n  xs.extend_bytes!(\"hi\")\nend\n";
    assert!(check_str(bad_mut).is_err(), "extend_bytes! on immutable Array[UInt8] must fail");

    // extend_bytes! with wrong argument type
    let bad_src = "def f(mut xs: Array[UInt8])\n  xs.extend_bytes!(123)\nend\n";
    assert!(check_str(bad_src).is_err(), "extend_bytes! with Int64 arg must fail");

    // extend_bytes! in no_alloc module
    let bad_noalloc = "no_alloc\ndef f(mut xs: Array[UInt8])\n  xs.extend_bytes!(\"hi\")\nend\n";
    assert!(check_str(bad_noalloc).is_err(), "extend_bytes! in no_alloc must fail");
}

#[test]
fn derive_and_operator_overloading_positive_and_negative() {
    // Positive: #[derive(...)] + comparison + arithmetic + bitwise + index + interpolation
    let ok_src = r#"
#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]
struct Point
  x: Int64
  y: Int64
end

impl Point
  pub def add(other: Self) -> Self
    Point(x: @x + other.x, y: @y + other.y)
  end
  pub def neg -> Self
    Point(x: -@x, y: -@y)
  end
  pub def to_s -> String
    "(#{@x}, #{@y})"
  end
end

def use_point(mut p: Point) -> String
  q = Point.default
  _eq = p == q
  _ne = p != q
  _lt = p < q
  _ge = p >= q
  _h = p.hash64
  _d = p.inspect
  _c = p.clone
  p += q
  _neg = -p
  "pt=#{p}"
end
"#;
    assert!(
        check_str(ok_src).is_ok(),
        "valid derive + operators must pass typeck: {:?}",
        check_str(ok_src).err()
    );

    // Negative: == on struct without Equatable
    let no_eq = "struct Plain\n  x: Int64\nend\ndef f(a: Plain, b: Plain) -> Bool\n  a == b\nend\n";
    assert!(check_str(no_eq).is_err(), "== without Equatable must fail");

    // Negative: < on struct without Comparable
    let no_ord = "#[derive(Equatable)]\nstruct EqOnly\n  x: Int64\nend\ndef f(a: EqOnly, b: EqOnly) -> Bool\n  a < b\nend\n";
    assert!(check_str(no_ord).is_err(), "< without Comparable must fail");

    // Negative: interpolation on struct without Printable
    let no_print = "struct Silent\n  x: Int64\nend\ndef f(a: Silent) -> String\n  \"#{a}\"\nend\n";
    assert!(check_str(no_print).is_err(), "interpolation without Printable must fail");

    // Negative: #[derive(Debug)] in no_alloc module
    let no_alloc_dbg = "no_alloc\n#[derive(Debug)]\nstruct NA\n  x: Int64\nend\n";
    assert!(check_str(no_alloc_dbg).is_err(), "derive(Debug) in no_alloc must fail");

    // Negative: #[derive(Default)] on enum without #[default]
    let bad_enum_def = "#[derive(Default)]\nenum Color = Red | Blue\n";
    assert!(check_str(bad_enum_def).is_err(), "derive(Default) on enum without #[default] must fail");

    // Negative: IndexMut-only struct with wrong value type
    let bad_idx_mut = "struct WriteOnly\n  v: Int64\nend\nimpl WriteOnly\n  pub def index_set!(i: Int64, val: Int64)\n    @v = val + i\n  end\nend\ndef f(mut w: WriteOnly)\n  w[0] = \"nope\"\nend\n";
    assert!(check_str(bad_idx_mut).is_err(), "IndexMut with wrong value type must fail");
}

#[test]
fn operator_traits_exhaustive_negative_and_no_alloc_matrix() {
    // 1. Positive: #[derive(Equatable, Comparable, Hashable, Default, Clone)] is 100% no_alloc safe!
    let no_alloc_ok = r#"
no_alloc
#[derive(Equatable, Comparable, Hashable, Default, Clone)]
struct Packet
  id: UInt64
  flags: UInt32
end
def check_pkt(a: Packet, b: Packet) -> Bool
  z = Packet.default
  _h = a.hash64
  _c = a.clone
  a == z || a < b
end
"#;
    assert!(
        check_str(no_alloc_ok).is_ok(),
        "no_alloc non-Debug derives must pass: {:?}",
        check_str(no_alloc_ok).err()
    );

    // 2. Negative: every arithmetic, unary, and bitwise operator without trait must fail
    let base = "struct Bare\n  x: Int64\nend\n";
    for (label, expr) in [
        ("+", "a + b"),
        ("-", "a - b"),
        ("*", "a * b"),
        ("/", "a / b"),
        ("%", "a % b"),
        ("unary -", "-a"),
        ("&", "a & b"),
        ("|", "a | b"),
        ("^", "a ^ b"),
        ("<<", "a << b"),
        (">>", "a >> b"),
        ("<", "a < b"),
        ("<=", "a <= b"),
        (">", "a > b"),
        (">=", "a >= b"),
        ("==", "a == b"),
        ("!=", "a != b"),
    ] {
        let src = format!("{base}def f(a: Bare, b: Bare)\n  _r = {expr}\nend\n");
        assert!(
            check_str(&src).is_err(),
            "operator `{label}` on struct without trait MUST fail typeck"
        );
    }

    // 3. Negative: ordering `<` on unit enum without Comparable must fail
    let enum_no_ord = "enum Dir = North | South\ndef f(a: Dir, b: Dir) -> Bool\n  a < b\nend\n";
    assert!(
        check_str(enum_no_ord).is_err(),
        "< on enum without Comparable must fail"
    );

    // 4. Positive: `==` on unit enum WITHOUT Equatable still works natively
    let enum_eq_ok = "enum Dir = North | South\ndef f(a: Dir, b: Dir) -> Bool\n  a == b && a != b\nend\n";
    assert!(
        check_str(enum_eq_ok).is_ok(),
        "== / != on unit enum must keep working: {:?}",
        check_str(enum_eq_ok).err()
    );

    // 5. Negative: operator argument type mismatch
    let bad_add_arg = r#"
struct Num
  v: Int64
end
impl Num
  pub def add(other: Self) -> Self
    Num(v: @v + other.v)
  end
end
def f(a: Num) -> Num
  a + 42
end
"#;
    assert!(
        check_str(bad_add_arg).is_err(),
        "Num + Int64 when add expects Self must fail"
    );

    // 6. Negative: IndexMut `g[0] = 1` on immutable param must fail (MVS!)
    let bad_immut_idx_mut = r#"
struct GridImmut
  a: Int64
end
impl GridImmut
  pub def index_set!(i: Int64, v: Int64)
    @a = v + i
  end
end
def f(g: GridImmut)
  g[0] = 1
end
"#;
    assert!(
        check_str(bad_immut_idx_mut).is_err(),
        "index assignment on immutable param must fail"
    );

    // 7. Negative: Index read with wrong key type & IndexMut write with wrong key type
    let bad_idx_key = r#"
struct Grid
  a: Int64
end
impl Grid
  pub def index(i: Int64) -> Int64
    @a + i
  end
  pub def index_set!(i: Int64, v: Int64)
    @a = v + i
  end
end
def bad_read(g: Grid) -> Int64
  g["wrong"]
end
"#;
    assert!(
        check_str(bad_idx_key).is_err(),
        "Index read with wrong key type must fail"
    );

    let bad_idx_write_key = r#"
struct Grid
  a: Int64
end
impl Grid
  pub def index_set!(i: Int64, v: Int64)
    @a = v + i
  end
end
def bad_write(mut g: Grid)
  g["wrong"] = 1
end
"#;
    assert!(
        check_str(bad_idx_write_key).is_err(),
        "IndexMut write with wrong key type must fail"
    );
}

#[test]
fn ffi_trusted_enforcement_safe_def_sandbox_and_consumes_move() {
    // 1. Calling extern_spec outside trusted must fail
    let bad_untrusted_extern = r#"
extern_spec("libc", allocator: :libc)
  def c_strlen(borrows s: CStr) -> Size as "strlen"
end
def bad(s: String) -> Size
  libc.c_strlen(s.as_cstr)
end
"#;
    let errs = check_str(bad_untrusted_extern)
        .expect_err("extern_spec call outside trusted must be rejected");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `extern_spec` function `c_strlen` outside")),
        "unexpected diagnostics: {errs:?}"
    );

    // 2. safe def with RawPtr/CStr must fail
    let bad_safe_ptr = r#"
extern_spec("libc", allocator: :libc)
  safe def c_strlen(borrows s: CStr) -> Size as "strlen"
end
"#;
    let errs = check_str(bad_safe_ptr).expect_err("safe def taking CStr must be rejected");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot accept or return `RawPtr` or `CStr`")),
        "unexpected diagnostics: {errs:?}"
    );

    // 3. safe def (scalar only) and sandboxed extern_spec work outside trusted
    let ok_safe_and_sandbox = r#"
extern_spec("libc", allocator: :libc)
  safe def c_abs(x: Int32) -> Int32 as "abs"
end
extern_spec("webp", sandbox: :process)
  def probe(x: Int32) -> Int32
end
def ok -> Int32
  libc.c_abs(-5_i32) + webp.probe(1_i32)
end
"#;
    check_str(ok_safe_and_sandbox)
        .expect("safe def and sandboxed extern_spec must typecheck outside trusted");

    // 4. `trusted def` (without reason:) requires caller to be inside `trusted`
    let bad_trusted_def_call = r#"
pub trusted def raw_op(p: RawPtr) -> Bool
  Ffi.null?(p)
end
def caller(p: RawPtr) -> Bool
  raw_op(p)
end
"#;
    let errs = check_str(bad_trusted_def_call)
        .expect_err("calling `trusted def` outside trusted must fail");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("cannot call `trusted def` function `raw_op` outside")),
        "unexpected diagnostics: {errs:?}"
    );

    // 5. `consumes` parameter moves even RawPtr -> double-free is a compile-time error!
    let bad_double_free = r#"
extern_spec("libc", allocator: :libc)
  def c_free(consumes(allocator: :libc) p: RawPtr) as "free"
end
def bad_df(p: RawPtr)
  trusted(reason: "test consumes move") do
    libc.c_free(p)
    libc.c_free(p)
  end
end
"#;
    let errs = check_str(bad_double_free)
        .expect_err("second use of consumed RawPtr must be rejected as use-after-move");
    assert!(
        errs.iter()
            .any(|e| e.message.contains("use of moved value `p`")),
        "unexpected diagnostics: {errs:?}"
    );
}

#[test]
fn typeck_diagnostics_provide_actionable_helps_and_did_you_mean() {
    // 1. Option[Int64] -> Int64 mismatch suggests `match` / `unwrap_or`
    let bad_opt = "def f(v: Option[Int64]) -> Int64\n  x: Int64 = v\n  x\nend\n";
    let errs = check_str(bad_opt).expect_err("Option[Int64] -> Int64 must fail");
    assert_eq!(errs[0].code.as_deref(), Some("T0001"));
    assert!(errs[0].helps.iter().any(|h| h.contains("unwrap_or")), "{errs:?}");

    // 2. StrView -> String mismatch suggests `.to_string`
    let bad_str = "def f(s: StrView) -> String\n  s\nend\n";
    let errs = check_str(bad_str).expect_err("StrView -> String must fail");
    assert!(errs[0].helps.iter().any(|h| h.contains(".to_string")), "{errs:?}");

    // 3. Unknown struct field suggests closest match ("did you mean `energy`?")
    let bad_field = "struct Ship\n  energy: UInt64\nend\ndef f -> Ship\n  Ship.new(enrgy: 10_u64)\nend\n";
    let errs = check_str(bad_field).expect_err("typo in field name must fail");
    assert!(
        errs.iter().any(|e| e.helps.iter().any(|h| h.contains("did you mean `energy`"))),
        "{errs:?}"
    );

    // 4. extern_spec outside trusted includes code F0001 and `trusted(...)` help
    let bad_ffi = "extern_spec(\"libc\")\n  def c_strlen(s: CStr) -> Size as \"strlen\"\nend\ndef f(s: String) -> Size\n  libc.c_strlen(s.as_cstr)\nend\n";
    let errs = check_str(bad_ffi).expect_err("untrusted extern_spec must fail");
    assert_eq!(errs[0].code.as_deref(), Some("F0001"));
    assert!(errs[0].helps.iter().any(|h| h.contains("trusted(reason:")), "{errs:?}");
}

#[test]
fn ola2_undefined_ident_t0002_did_you_mean_and_fixit() {
    let src = r#"
def compute(energia: UInt64) -> UInt64
  enrgia + 1
end
"#;
    let errs = check_str(src).expect_err("undefined ident must emit T0002");
    let diag = errs
        .iter()
        .find(|e| e.code.as_deref() == Some("T0002"))
        .unwrap_or_else(|| panic!("expected T0002, got: {errs:?}"));
    assert!(
        diag.helps.iter().any(|h| h.contains("did you mean `energia`")),
        "expected did-you-mean help, got: {diag:?}"
    );
    assert!(
        diag.fix_its.iter().any(|f| f.replacement == "energia"),
        "expected FixIt replacing with `energia`, got: {diag:?}"
    );
}

#[test]
fn ola2_payload_enum_non_copy_move_with_secondary_label() {
    // 1. Unit-only enum is Copy -> reuse after `take` is allowed
    let unit_enum_ok = r#"
enum Direction = North | South
def consume_dir(take d: Direction) -> Int64
  0
end
def ok -> Int64
  d = Direction::North
  consume_dir(take d)
  consume_dir(take d)
end
"#;
    check_str(unit_enum_ok).expect("unit-only enum must be Copy");

    // 2. Payload enum holding String is NOT Copy -> reuse after `take` emits M0001 with secondary_labels
    let payload_enum_err = r#"
enum Packet = Ping | Text(String)
def consume_pkt(take p: Packet) -> Int64
  0
end
def bad -> Int64
  p = Packet::Text("hola")
  consume_pkt(take p)
  consume_pkt(take p)
end
"#;
    let errs = check_str(payload_enum_err)
        .expect_err("non-Copy payload enum reuse after `take` must fail with M0001");
    let m0001 = errs
        .iter()
        .find(|e| e.code.as_deref() == Some("M0001"))
        .unwrap_or_else(|| panic!("expected M0001, got: {errs:?}"));
    assert!(
        !m0001.secondary_labels.is_empty(),
        "M0001 must attach secondary label pointing to move site, got: {m0001:?}"
    );
}

#[test]
fn ola2_bidirectional_literals_empty_collections_and_float_int_rejection() {
    // 1. Unsuffixed int/float literals adopt expected numeric types cleanly
    let numeric_ok = r#"
def mission -> UInt64
  energia: UInt64 = 100
  while energia > 0
    energia -= 10
  end
  f: Float32 = 0.5
  g: Float32 = f + 1.5
  _ = g
  energia
end
"#;
    check_str(numeric_ok).expect("unsuffixed int/float literals must adopt expected numeric types");

    // 2. Empty [] and {} infer types from expected annotations and first .push!/.set!
    let empty_col_ok = r#"
def cols -> Array[String]
  xs: Array[String] = []
  xs.push!("hola")
  ys = []
  ys.push!(42)
  m = {}
  m.set!("k", 10)
  xs
end
"#;
    check_str(empty_col_ok).expect("empty [] and {} must infer element/entry types");

    // 3. Silent Float64 -> Int64 coercion between typed variables is rejected
    let float_to_int_bad = r#"
def bad(x: Float64) -> Int64
  y: Int64 = x
  y
end
"#;
    let errs = check_str(float_to_int_bad)
        .expect_err("silent Float64 -> Int64 coercion must be rejected");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0001")),
        "expected T0001, got: {errs:?}"
    );
}

#[test]
fn ola2_scoped_lambda_captures_and_while_some_typecheck() {
    // 1. Read-only outer capture in non-escaping iterator methods is allowed,
    //    and `while Some(v) = expr` typechecks on real `Option[T]` producers.
    let scoped_ok = r#"
def filter_above(xs: Array[Int64], threshold: Int64) -> Array[Int64]
  xs.filter(|x| x > threshold)
end

def next_opt!(mut xs: Array[Int64]) -> Option[Int64]
  if xs.empty?
    None
  else
    Some(xs.pop!)
  end
end

def drain(mut xs: Array[Int64]) -> Int64
  mut total = 0
  while Some(v) = next_opt!(xs)
    total += v
  end
  total
end
"#;
    check_str(scoped_ok)
        .expect("scoped read-only lambda capture and `while Some(v) = ...` must typecheck");

    // 2. Escaping lambda capturing outer variable is STILL rejected
    let escaping_bad = r#"
def make_adder(offset: Int64) -> Fn(Int64) -> Int64
  |x: Int64| x + offset
end
"#;
    let errs = check_str(escaping_bad)
        .expect_err("escaping lambda capturing outer variable must still be rejected");
    assert!(
        errs.iter().any(|e| e.message.contains("cannot capture")),
        "expected capture rejection, got: {errs:?}"
    );
}

#[test]
fn ola2_derive_serialize_deserialize_typechecks_with_std_data() {
    let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("std");
    let src = r#"
module SerdeDeriveTest

import std.data.value
import std.data.json

#[derive(Serialize, Deserialize)]
struct User
  name: String
  age: Int64
  active: Bool
end

def roundtrip -> Result[User, String]
  u = User.new(name: "Ada", age: 36, active: true)
  raw = u.to_json
  User.from_json(raw.as_str)
end
"#;
    let tmp = std::env::temp_dir().join("demantoid_ola2_serde_derive_test.dm");
    std::fs::write(&tmp, src).expect("write temp .dm");
    let res = load_and_check(&tmp, Some(&std_root));
    let _ = std::fs::remove_file(&tmp);
    if let Err(errs) = res {
        let rendered: Vec<_> = errs.iter().map(|e| e.render("serde_test.dm", src)).collect();
        panic!(
            "#[derive(Serialize, Deserialize)] roundtrip must typecheck:\n{}",
            rendered.join("\n\n")
        );
    }
}

#[test]
fn ola3_refinement_type_auto_synthesizes_try_new() {
    let src = r#"
module RefinedTryNewTest

pub type PositiveU64 = UInt64 where self > 0
pub type BoundedPct = Int64 where self >= 0 && self <= 100

def check_refined -> Result[PositiveU64, String]
  p = try PositiveU64.try_new(10)
  _ = BoundedPct.try_new(50)
  Ok(p)
end
"#;
    check_str(src).expect("auto-synthesized `PositiveU64.try_new` and `BoundedPct.try_new` must typecheck");
}

#[test]
fn task_scope_mvs_data_race_rejection_and_unused_handle_warning() {
    // 1. Mutating an outer non-sync local inside `s.spawn` is rejected with M0010
    let race_in_spawn = r#"
def bad_spawn_mut -> Int64
  buf = "hello".to_string
  task_scope do |s|
    t = s.spawn do
      buf << "!"
      0
    end
    t.join
  end
end
"#;
    let errs = check_str(race_in_spawn).expect_err("mutating captured local in spawn must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0010")),
        "expected M0010, got: {errs:?}"
    );

    // 2. Mutating a local in parent while borrowed by an active spawn is rejected with M0010
    let race_in_parent = r#"
def bad_parent_mut -> Int64
  buf = "hello".to_string
  task_scope do |s|
    t = s.spawn { buf.size }
    buf << "!"
    t.join
  end
end
"#;
    let errs = check_str(race_in_parent).expect_err("mutating local borrowed by spawn must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0010")),
        "expected M0010, got: {errs:?}"
    );

    // 3. Explicit `take` move into `s.spawn(take buf)` is allowed, and parent use-after-move is rejected (M0001)
    let take_uam = r#"
def bad_take_uam -> Int64
  buf = "hello".to_string
  task_scope do |s|
    t = s.spawn(take buf) do |mut b|
      b << "!"
      b.size
    end
    _ = buf.size
    t.join
  end
end
"#;
    let errs = check_str(take_uam).expect_err("use after take-move into spawn must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0001")),
        "expected M0001, got: {errs:?}"
    );

    // 4. Unused task handle emits W0001 warning, while `_bg` does not
    let unused_warn = r#"
def warn_unused -> Int64
  task_scope do |s|
    t = s.spawn { 42 }
    _bg = s.spawn { 99 }
    0
  end
end
"#;
    let checked = check_str(unused_warn).expect("unused handle should warn, not error");
    assert_eq!(checked.warnings.len(), 1, "expected 1 W0001 warning, got: {:?}", checked.warnings);
    assert_eq!(checked.warnings[0].code.as_deref(), Some("W0001"));
}

#[test]
fn no_panic_forbids_unwrap_and_unwrap_err() {
    let opt_unwrap = r#"
def bad_opt(o: Option[Int64]) -> Int64
  o.unwrap
end
"#;
    let errs = check_str(opt_unwrap).expect_err("Option.unwrap must be rejected");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0020")),
        "expected T0020, got: {errs:?}"
    );

    let res_unwrap = r#"
def bad_res(r: Result[Int64, String]) -> Int64
  r.unwrap
end
"#;
    let errs = check_str(res_unwrap).expect_err("Result.unwrap must be rejected");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0020")),
        "expected T0020, got: {errs:?}"
    );

    let res_unwrap_err = r#"
def bad_res_err(r: Result[Int64, String]) -> String
  r.unwrap_err
end
"#;
    let errs = check_str(res_unwrap_err).expect_err("Result.unwrap_err must be rejected");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0020")),
        "expected T0020, got: {errs:?}"
    );
}

#[test]
fn track1_box_and_indirect_positive_and_negative() {
    // Positive: indirect enum, indirect struct, explicit Box[T], auto-box & auto-deref
    let ok = r#"
module Track1BoxOk

indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)
  | Neg(Expr)

struct Node
  val: Int64
  tail: indirect Node?
end

def eval(e: Expr) -> Int64
  match e
  when Expr::Lit(n) then n
  when Expr::Add(l, r) then eval(l) + eval(r)
  when Expr::Neg(x) then -eval(x)
  end
end

def main -> Int64
  e = Expr::Add(Expr::Lit(1), Expr::Neg(Expr::Lit(2)))
  n = Node.new(val: 10, tail: Node.new(val: 20, tail: nil))
  b = Box.new(42)
  eval(e) + (n.tail?.val ?? 0) + b.value
end
"#;
    check_str(ok).expect("valid Box[T] and indirect code must typecheck");

    // Negative 1: direct recursive enum without `indirect` or `Box[T]` -> T0025
    let bad_rec_enum = r#"
enum BadExpr = Lit(Int64) | Add(BadExpr, BadExpr)
"#;
    let errs = check_str(bad_rec_enum).expect_err("unboxed recursive enum must fail with T0025");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0025")),
        "expected T0025, got: {errs:?}"
    );

    // Negative 2: direct recursive struct without `indirect` or `Box[T]` -> T0025
    let bad_rec_struct = r#"
struct BadNode
  val: Int64
  tail: BadNode?
end
"#;
    let errs = check_str(bad_rec_struct).expect_err("unboxed recursive struct must fail with T0025");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0025")),
        "expected T0025, got: {errs:?}"
    );

    // Negative 3: mutual direct recursion A -> B -> A -> T0025
    let bad_mutual = r#"
struct A
  b: B
end
struct B
  a: A?
end
"#;
    let errs = check_str(bad_mutual).expect_err("mutual direct recursion must fail with T0025");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0025")),
        "expected T0025, got: {errs:?}"
    );

    // Negative 4: `no_alloc` rejects Box.new, indirect enum ctor, and indirect struct field
    let bad_no_alloc_box = r#"
no_alloc
def f -> Box[Int64]
  Box.new(1)
end
"#;
    let errs = check_str(bad_no_alloc_box).expect_err("Box.new in no_alloc must fail with N0001");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("N0001")),
        "expected N0001, got: {errs:?}"
    );

    let bad_no_alloc_indirect = r#"
no_alloc
indirect enum E = Lit(Int64) | Neg(E)
def f -> E
  E::Neg(E::Lit(1))
end
"#;
    let errs = check_str(bad_no_alloc_indirect).expect_err("indirect enum ctor in no_alloc must fail with N0001");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("N0001")),
        "expected N0001, got: {errs:?}"
    );

    // Negative 5: view cannot be boxed into `Box[StrView]` -> M0005
    let bad_view_box = r#"
def bad(v: StrView) -> Box[StrView]
  Box.new(v)
end
"#;
    let errs = check_str(bad_view_box).expect_err("Box.new(StrView) must fail with M0005");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0005")),
        "expected M0005, got: {errs:?}"
    );

    // Negative 6: use-after-move (`take`) on Box[T] -> M0001
    let bad_move_box = r#"
def consume(take b: Box[Int64]) -> Int64
  b.value
end
def bad -> Int64
  b = Box.new(7)
  a = consume(take b)
  a + b.value
end
"#;
    let errs = check_str(bad_move_box).expect_err("use after take on Box[T] must fail with M0001");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0001")),
        "expected M0001, got: {errs:?}"
    );
}

#[test]
fn track2_pool_ergonomics_and_pool_cursor_positive_and_negative() {
    // Positive: get, take!, for (h, n) in pool, each_mut, with_pair!, pool.at(h) chaining
    let ok = r#"
module Track2PoolOk

struct Node
  name: String
  hp: Int64
  parent: Handle[Node]?
end

def main -> Int64
  pool = Pool[Node].new
  root = pool.insert!(Node.new(name: "root", hp: 100, parent: nil))
  mid = pool.insert!(Node.new(name: "mid", hp: 80, parent: root))
  leaf = pool.insert!(Node.new(name: "leaf", hp: 50, parent: mid))

  if got = pool.get(leaf)
    _ = got.hp
  end

  total = 0
  for (h, n) in pool
    _ = h.idx
    total += n.hp
  end

  pool.each_mut do |h, mut n|
    _ = h.gen
    n.hp += 1
  end

  ok = pool.with_pair!(root, leaf) do |mut a, mut b|
    a.hp -= 10
    b.hp += 10
  end
  _ = ok

  if cur = pool.at(leaf)
    gname = cur.parent?.parent?.name ?? "none"
    _ = gname
    raw_h: Handle[Node] = cur.handle
    if jumped = cur.go(root)
      _ = jumped.name
    end
    _ = raw_h
  end

  # Mutating pool AFTER last use of `cur` is allowed (NLL-style!)
  taken = pool.take!(leaf)
  _ = taken
  total
end
"#;
    check_str(ok).expect("valid Track 2 Pool & PoolCursor code must typecheck");

    // Negative 1: mutating pool while PoolCursor is still used afterward -> M0004
    let bad_cursor_mut = r#"
struct Node
  name: String
end

def bad
  pool = Pool[Node].new
  h = pool.insert!(Node.new(name: "a"))
  if cur = pool.at(h)
    _ = pool.insert!(Node.new(name: "b"))
    _ = cur.name
  end
end
"#;
    let errs = check_str(bad_cursor_mut)
        .expect_err("using PoolCursor after mutating backing Pool must fail with M0004");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0004")),
        "expected M0004, got: {errs:?}"
    );

    // Negative 2: storing PoolCursor in persistent struct -> M0005
    let bad_cursor_struct = r#"
struct Node
  val: Int64
end
struct BadHolder
  cur: PoolCursor[Node]
end
"#;
    let errs = check_str(bad_cursor_struct)
        .expect_err("storing PoolCursor in persistent struct must fail with M0005");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0005")),
        "expected M0005, got: {errs:?}"
    );

    // Negative 3: returning PoolCursor derived from local Pool -> M0005
    let bad_cursor_escape = r#"
struct Node
  val: Int64
end
def bad -> PoolCursor[Node]?
  pool = Pool[Node].new
  h = pool.insert!(Node.new(val: 1))
  pool.at(h)
end
"#;
    let errs = check_str(bad_cursor_escape)
        .expect_err("returning PoolCursor from local Pool must fail with M0005");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0005")),
        "expected M0005, got: {errs:?}"
    );
}

#[test]
fn shared_auto_deref_and_immutability_positive_and_negative() {
    let ok_src = r##"
struct Config
  host: String
  port: Int64
end
impl Config
  def endpoint -> String = "#{@host}:#{@port}"
  def set_port!(p: Int64)
    @port = p
  end
end
def read_opt(c: Shared[Config]?) -> Int64
  c?.port ?? 80
end
def main -> Int64
  cfg = Shared.new(Config.new(host: "api.local".to_string, port: 8443))
  cfg2 = cfg.clone
  assert cfg.ptr_eq?(cfg2)
  assert cfg.strong_count == 2
  h = cfg.host
  p = cfg.port
  ep = cfg.endpoint
  puts "#{h}:#{p} (#{ep})"
  read_opt(cfg)
end
"##;
    check_str(ok_src).expect("Shared[T] auto-deref positive case should typecheck");

    // Negative 1: mutating field through Shared[T] -> M0002
    let bad_field_mut = r#"
struct Config
  port: Int64
end
def main
  cfg = Shared.new(Config.new(port: 8443))
  cfg.port = 9000
end
"#;
    let errs = check_str(bad_field_mut).expect_err("mutating Shared field must fail with M0002");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0002")),
        "expected M0002, got: {errs:?}"
    );

    // Negative 2: calling mutating method (`!` or writing `@field`) on Shared[T] -> M0002
    let bad_method_mut = r#"
struct Config
  port: Int64
end
impl Config
  def silent_bump
    @port += 1
  end
end
def main
  cfg = Shared.new(Config.new(port: 8443))
  cfg.silent_bump
end
"#;
    let errs = check_str(bad_method_mut)
        .expect_err("calling mutating method on Shared must fail with M0002");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0002")),
        "expected M0002, got: {errs:?}"
    );

    // Negative 3: passing `mut cfg.port` -> M0002
    let bad_mut_arg = r#"
struct Config
  port: Int64
end
def inc!(mut n: Int64)
  n += 1
end
def main
  cfg = Shared.new(Config.new(port: 8443))
  inc!(mut cfg.port)
end
"#;
    let errs = check_str(bad_mut_arg).expect_err("passing mut cfg.port must fail with M0002");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0002")),
        "expected M0002, got: {errs:?}"
    );
}

#[test]
fn lock_held_rejects_nested_locks_and_await_while_locked() {
    // Positive: sequential (non-nested) lock! blocks are allowed
    let good_seq = r#"
struct Locked[T]
  slot: Array[T]
end
impl[T] Locked[T]
  def lock!
    yield @slot[0]
  end
end

def main
  a = Locked[Int64].new(slot: [1])
  b = Locked[Int64].new(slot: [2])
  v = a.lock! do |mut x|
    x += 1
    x
  end
  b.lock! do |mut y|
    y += v
  end
end
"#;
    check_str(good_seq).expect("sequential non-nested Locked.lock! blocks must pass");

    // Negative 1: nested Locked.lock! -> M0040 (AB-BA deadlock risk)
    let bad_nested = r#"
struct Locked[T]
  slot: Array[T]
end
impl[T] Locked[T]
  def lock!
    yield @slot[0]
  end
end

def main
  a = Locked[Int64].new(slot: [1])
  b = Locked[Int64].new(slot: [2])
  a.lock! do |mut x|
    b.lock! do |mut y|
      x += y
    end
  end
end
"#;
    let errs = check_str(bad_nested).expect_err("nested Locked.lock! MUST fail with M0040");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0040")),
        "expected M0040, got: {errs:?}"
    );

    // Negative 2: `.await` while holding Locked.lock! -> M0041 (executor deadlock risk)
    let bad_await = r#"
struct Locked[T]
  slot: Array[T]
end
impl[T] Locked[T]
  def lock!
    yield @slot[0]
  end
end

async def fetch_one -> Int64
  1
end

async def main
  a = Locked[Int64].new(slot: [1])
  a.lock! do |mut x|
    t = fetch_one
    x += t.await
  end
end
"#;
    let errs = check_str(bad_await).expect_err(".await inside Locked.lock! MUST fail with M0041");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0041")),
        "expected M0041, got: {errs:?}"
    );
}

#[test]
fn linear_view_struct_must_be_consumed_on_all_paths() {
    // Positive: consumed via `take` function, transferred to another var, or consumed in both branches
    let good = r#"
linear view struct TxGuard
  id: Int64
end

def commit!(take tx: TxGuard) -> Int64
  { id } = tx
  id
end

def rollback!(take tx: TxGuard) -> Int64
  { id } = tx
  -id
end

def ok_both_branches(flag: Bool) -> Int64
  tx = TxGuard.new(id: 42)
  tx2 = tx
  if flag
    commit!(take tx2)
  else
    rollback!(take tx2)
  end
end

def ok_early_return(flag: Bool) -> Int64
  tx = TxGuard.new(id: 7)
  if flag
    return rollback!(take tx)
  end
  commit!(take tx)
end
"#;
    check_str(good).expect("properly consumed linear view struct must pass");

    // Negative 1: forgotten / silently dropped at end of scope -> M0042
    let bad_drop = r#"
linear view struct TxGuard
  id: Int64
end

def leak_tx
  tx = TxGuard.new(id: 1)
  _ = tx.id
end
"#;
    let errs = check_str(bad_drop).expect_err("unconsumed linear view struct MUST fail with M0042");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0042")),
        "expected M0042, got: {errs:?}"
    );

    // Negative 2: consumed only in `if` branch, not `else` -> M0043
    let bad_branch = r#"
linear view struct TxGuard
  id: Int64
end

def commit!(take tx: TxGuard)
  { id } = tx
  _ = id
end

def half_consumed(flag: Bool)
  tx = TxGuard.new(id: 1)
  if flag
    commit!(take tx)
  end
end
"#;
    let errs = check_str(bad_branch).expect_err("half-consumed linear view MUST fail with M0043");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0043")),
        "expected M0043, got: {errs:?}"
    );

    // Negative 3: early return while linear view is still unconsumed -> M0042
    let bad_early_ret = r#"
linear view struct TxGuard
  id: Int64
end

def commit!(take tx: TxGuard)
  { id } = tx
  _ = id
end

def leak_on_return(flag: Bool) -> Int64
  tx = TxGuard.new(id: 9)
  return 0 if flag
  commit!(take tx)
  1
end
"#;
    let errs = check_str(bad_early_ret)
        .expect_err("early return with unconsumed linear view MUST fail with M0042");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0042")),
        "expected M0042, got: {errs:?}"
    );

    // Negative 4: storing linear view struct inside a regular struct -> M0001 (inherited 2nd-class view rule!)
    let bad_store = r#"
linear view struct TxGuard
  id: Int64
end

struct Holder
  tx: TxGuard
end
"#;
    let errs = check_str(bad_store)
        .expect_err("storing linear view struct inside regular struct MUST fail with M0005");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("M0005")),
        "expected M0005, got: {errs:?}"
    );
}

#[test]
fn bug1_rejects_unknown_struct_field_access_nested_and_indexed() {
    // Exact repro from Helios/InfiniGPU migration (#36):
    // `state.gpus[ord.to_i64].ledger.vram_total_mb` where GpuVramLedger has `total_mb`.
    let bad_nested_indexed = r#"
module UnknownFieldRepro

struct GpuVramLedger
  total_mb: UInt64
  used_mb: UInt64
end

struct ManagedGpuEntry
  ordinal: UInt32
  ledger: GpuVramLedger
end

struct HostState
  gpus: Array[ManagedGpuEntry]
end

def device_total_bytes(state: HostState, ord: UInt32) -> UInt64
  state.gpus[ord.to_i64].ledger.vram_total_mb * 1_048_576_u64
end
"#;
    let errs = check_str(bad_nested_indexed)
        .expect_err("non-existent nested struct field MUST be rejected at typecheck");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0003")
            && e.message.contains("vram_total_mb")
            && e.message.contains("GpuVramLedger")),
        "expected T0003 naming GpuVramLedger and vram_total_mb, got: {errs:?}"
    );

    // Also reject unknown `@field` inside impl, safe_nav `?.`, Shared/Box auto-deref, and static access to instance field.
    let bad_self_field = r#"
module BadSelfField
struct Foo
  count: Int64
end
impl Foo
  def bad -> Int64 = @counts
end
"#;
    let errs = check_str(bad_self_field).expect_err("unknown @field must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0003") && e.message.contains("@counts")),
        "expected T0003 for @counts, got: {errs:?}"
    );

    let bad_static_field = r#"
module BadStaticField
struct Foo
  count: Int64
end
def bad -> Int64 = Foo.count
"#;
    let errs = check_str(bad_static_field).expect_err("static access to instance field must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0003")),
        "expected T0003, got: {errs:?}"
    );

    // Positive: valid nested indexed field access + trait delegation via @field
    let good = r#"
module GoodFieldAccess

trait Named
  def name -> StrView
end

struct GpuVramLedger
  total_mb: UInt64
end

struct ManagedGpuEntry
  ledger: GpuVramLedger
end

struct HostState
  gpus: Array[ManagedGpuEntry]
end

struct Inner
  label: String
end

impl Named for Inner
  def name -> StrView = @label.as_str
end

struct Wrapper
  inner: Inner
end

impl Named for Wrapper via @inner

def ok(state: HostState, ord: UInt32, w: Wrapper) -> (UInt64, StrView)
  (state.gpus[ord.to_i64].ledger.total_mb * 1_048_576_u64, w.name)
end
"#;
    check_str(good).expect("valid nested field access and via-delegated trait method must pass");
}

#[test]
fn bug2_rejects_clone_without_impl_on_struct_enum_array_and_unbounded_generic() {
    // Repro #45: `.clone` on user struct without `def clone` / `#[derive(Clone)]`
    let bad_struct_clone = r#"
module BadStructClone

struct RegisteredVm
  vm_id: String
  vsock_cid: UInt32
end

struct VmRegistry
  vms: Array[RegisteredVm]
end

impl VmRegistry
  pub def register!(entry: RegisteredVm)
    @vms.push!(entry.clone)
  end
end
"#;
    let errs = check_str(bad_struct_clone)
        .expect_err(".clone on user struct without def clone MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0007")
            && e.message.contains("RegisteredVm")
            && e.message.contains("clone")),
        "expected T0007 naming RegisteredVm and clone, got: {errs:?}"
    );

    // `.clone` on enum without `def clone`
    let bad_enum_clone = r#"
module BadEnumClone
enum Kind = | A(String) | B(Int64)
def bad(k: Kind) -> Kind = k.clone
"#;
    let errs = check_str(bad_enum_clone).expect_err(".clone on enum without def clone must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0007") && e.message.contains("Kind")),
        "expected T0007 for Kind.clone, got: {errs:?}"
    );

    // `.clone` on Array[T]
    let bad_array_clone = r#"
module BadArrayClone
def bad(xs: Array[UInt8]) -> Array[UInt8] = xs.clone
"#;
    let errs = check_str(bad_array_clone).expect_err(".clone on Array[T] must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0007") && e.message.contains("Array")),
        "expected T0007 for Array.clone, got: {errs:?}"
    );

    // `.clone` on generic T without `: Clone` bound
    let bad_generic_clone = r#"
module BadGenericClone
def dup[T](x: T) -> T = x.clone
"#;
    let errs = check_str(bad_generic_clone)
        .expect_err(".clone on unbounded generic T must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0007") && e.message.contains("Clone")),
        "expected T0007 requiring Clone bound, got: {errs:?}"
    );

    // Instantiating generic struct `GenSlab[T: Clone]` with non-Clone struct
    let bad_generic_struct_bound = r#"
module BadGenericStructBound

struct GenSlab[T: Clone]
  items: Array[T]
end

impl[T: Clone] GenSlab[T]
  pub def create -> GenSlab[T]
    GenSlab[T].new(items: Array[T].new)
  end
end

struct NoClone
  s: String
end

def bad -> GenSlab[NoClone]
  GenSlab[NoClone].create
end
"#;
    let errs = check_str(bad_generic_struct_bound)
        .expect_err("instantiating GenSlab[NoClone] without Clone impl MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0007") && e.message.contains("NoClone")),
        "expected T0007 for NoClone not satisfying Clone, got: {errs:?}"
    );

    // Positive: derived Clone, explicit def clone, bounded [T: Clone], String/Shared/Box clone
    let good_clones = r#"
module GoodClones

#[derive(Clone)]
struct DerivedItem
  name: String
  id: Int64
end

struct ManualItem
  name: String
end

impl ManualItem
  pub def clone -> Self
    ManualItem.new(name: @name.clone)
  end
end

struct GenSlab[T: Clone]
  items: Array[T]
end

impl[T: Clone] GenSlab[T]
  pub def create -> GenSlab[T]
    GenSlab[T].new(items: Array[T].new)
  end
end

def dup[T: Clone](x: T) -> T = x.clone

def ok(d: DerivedItem, m: ManualItem, sh: Shared[Int64]) -> (DerivedItem, ManualItem, Shared[Int64])
  _s1 = GenSlab[DerivedItem].create
  _s2 = GenSlab[ManualItem].create
  (dup(d), m.clone, sh.clone)
end
"#;
    check_str(good_clones).expect("valid Clone implementations and bounds must pass");
}

#[test]
fn bug3_rejects_misqualified_associated_call_on_imported_enum_and_struct() {
    use std::collections::HashMap;
    // Exact repro (#18): `reg.ShmError.from_geom_err(e)` where `from_geom_err` is a module fn `reg.from_geom_err`.
    let reg_src = r#"
module HeliosShmRegion

pub enum ShmError =
  | InvalidConfig(Int64)
  | InvalidPacket(Int64)

impl ShmError
  pub def default_err -> ShmError
    ShmError::InvalidConfig(0)
  end
end

pub def from_geom_err(code: Int64) -> ShmError
  ShmError::InvalidConfig(code)
end
"#;
    let bad_caller_src = r#"
module CallerBad
import HeliosShmRegion as reg

def bad -> reg.ShmError
  reg.ShmError.from_geom_err(7)
end
"#;
    let reg_prog = demantoid_parser::parse_str(reg_src).expect("parse reg");
    let bad_prog = demantoid_parser::parse_str(bad_caller_src).expect("parse bad caller");
    let mut aliases = HashMap::new();
    aliases.insert("reg".to_string(), "HeliosShmRegion".to_string());

    let errs = check_with_imports_and_aliases(bad_prog, vec![reg_prog.clone()], aliases.clone())
        .expect_err("misqualified reg.ShmError.from_geom_err MUST be rejected");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0003")
            && e.message.contains("from_geom_err")
            && e.message.contains("ShmError")
            && e.helps.iter().any(|h| h.contains("reg.from_geom_err"))),
        "expected T0003 naming ShmError/from_geom_err with reg.from_geom_err hint, got: {errs:?}"
    );

    // Also reject dot-access of enum variant `reg.ShmError.InvalidConfig(1)`
    let bad_dot_variant = r#"
module CallerDotVariant
import HeliosShmRegion as reg
def bad -> reg.ShmError
  reg.ShmError.InvalidConfig(1)
end
"#;
    let bad_dot_prog = demantoid_parser::parse_str(bad_dot_variant).expect("parse dot variant");
    let errs = check_with_imports_and_aliases(bad_dot_prog, vec![reg_prog.clone()], aliases.clone())
        .expect_err("dot-qualified enum variant must fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0003")
            && e.helps.iter().any(|h| h.contains("ShmError::InvalidConfig"))),
        "expected T0003 suggesting ShmError::InvalidConfig, got: {errs:?}"
    );

    // Positive: `reg.from_geom_err(7)` and `reg.ShmError.default_err` both pass
    let good_caller_src = r#"
module CallerGood
import HeliosShmRegion as reg

def good -> (reg.ShmError, reg.ShmError)
  (reg.from_geom_err(7), reg.ShmError.default_err)
end
"#;
    let good_prog = demantoid_parser::parse_str(good_caller_src).expect("parse good caller");
    check_with_imports_and_aliases(good_prog, vec![reg_prog], aliases)
        .expect("properly qualified module fn and enum static method must pass");
}

#[test]
fn bug4_disambiguates_colliding_structs_across_imported_modules_and_rejects_unqualified_ambiguity() {
    use std::collections::HashMap;
    let mod_a_src = r#"
module ModA

pub struct PacketHeader
  magic: UInt32
  tag: Int64
end

impl PacketHeader
  pub def from_le_bytes(v: Int64) -> PacketHeader
    PacketHeader.new(magic: 0xAAAA_u32, tag: v + 100)
  end

  pub def value -> Int64 = @tag
end

pub def take_a(h: PacketHeader) -> Int64 = h.value
"#;
    let mod_b_src = r#"
module ModB

pub struct PacketHeader
  flags: UInt64
  kind: Int64
end

impl PacketHeader
  pub def from_le_bytes(v: Int64) -> PacketHeader
    PacketHeader.new(flags: 0xBBBB_u64, kind: v * 7)
  end

  pub def value -> Int64 = @kind
end

pub def take_b(h: PacketHeader) -> Int64 = h.value
"#;
    let mod_a = demantoid_parser::parse_str(mod_a_src).expect("parse mod_a");
    let mod_b = demantoid_parser::parse_str(mod_b_src).expect("parse mod_b");
    let mut aliases = HashMap::new();
    aliases.insert("a".to_string(), "ModA".to_string());
    aliases.insert("b".to_string(), "ModB".to_string());

    // Positive: qualified `a.PacketHeader` and `b.PacketHeader` coexist cleanly
    let good_main_src = r#"
module MainGood
import ModA as a
import ModB as b

def run -> Int64
  ha: a.PacketHeader = a.PacketHeader.from_le_bytes(5)
  hb: b.PacketHeader = b.PacketHeader.from_le_bytes(5)
  a.take_a(ha) + b.take_b(hb) + ha.magic.to_i64 + hb.flags.to_i64
end
"#;
    let good_main = demantoid_parser::parse_str(good_main_src).expect("parse good main");
    check_with_imports_and_aliases(good_main, vec![mod_a.clone(), mod_b.clone()], aliases.clone())
        .expect("module-qualified colliding structs must typecheck cleanly without shadowing");

    // Negative 1: passing `a.PacketHeader` where `b.PacketHeader` is expected -> type mismatch T0001
    let bad_cross_src = r#"
module MainCross
import ModA as a
import ModB as b

def bad -> Int64
  ha = a.PacketHeader.from_le_bytes(5)
  b.take_b(ha)
end
"#;
    let bad_cross = demantoid_parser::parse_str(bad_cross_src).expect("parse bad cross");
    let errs = check_with_imports_and_aliases(bad_cross, vec![mod_a.clone(), mod_b.clone()], aliases.clone())
        .expect_err("passing a.PacketHeader to b.take_b MUST fail with type mismatch");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0001")),
        "expected T0001 type mismatch, got: {errs:?}"
    );

    // Negative 2: unqualified `PacketHeader` in consumer importing both -> ambiguity error T0013
    let bad_ambig_src = r#"
module MainAmbig
import ModA as a
import ModB as b

def bad -> Int64
  h = PacketHeader.from_le_bytes(5)
  h.value
end
"#;
    let bad_ambig = demantoid_parser::parse_str(bad_ambig_src).expect("parse bad ambig");
    let errs = check_with_imports_and_aliases(bad_ambig, vec![mod_a, mod_b], aliases)
        .expect_err("unqualified PacketHeader with two colliding imports MUST fail with ambiguity error");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0013") && e.message.contains("ambiguous")),
        "expected T0013 ambiguity diagnostic, got: {errs:?}"
    );
}

#[test]
fn bug5_wrapping_int_ops_and_unknown_int_method_rejection() {
    // Positive: wrapping_add / wrapping_sub / wrapping_mul / wrapping_neg / saturating_add / saturating_sub
    // across signed and unsigned integer widths
    let ok_src = r#"
module WrappingOk
def check_all(
  a8: UInt8, b8: UInt8,
  a16: UInt16, b16: UInt16,
  a32: UInt32, b32: UInt32,
  a64: UInt64, b64: UInt64,
  i32a: Int32, i32b: Int32,
  i64a: Int64, i64b: Int64,
  u128a: UInt128, u128b: UInt128,
  i128a: Int128, i128b: Int128
) -> UInt32
  _r8: UInt8 = a8.wrapping_add(b8).wrapping_sub(1_u8).wrapping_mul(3_u8).wrapping_neg
  _r16: UInt16 = a16.wrapping_add(b16).saturating_add(1_u16).saturating_sub(2_u16)
  r32: UInt32 = a32.wrapping_add(b32).wrapping_sub(1_u32).wrapping_mul(5_u32)
  _r64: UInt64 = a64.wrapping_add(b64).wrapping_mul(7_u64)
  _ri32: Int32 = i32a.wrapping_add(i32b).wrapping_neg
  _ri64: Int64 = i64a.wrapping_sub(i64b).wrapping_mul(2)
  _ru128: UInt128 = u128a.wrapping_add(u128b)
  _ri128: Int128 = i128a.wrapping_sub(i128b)
  r32
end
"#;
    check_str(ok_src).expect("wrapping and saturating integer methods must typecheck across all widths");

    // Negative: unknown integer method must fail with T0003 (never silently lower to 0!)
    let bad_src = r#"
module BadIntMethod
def bad(x: UInt32) -> UInt32
  x.wrapping_ad(1_u32)
end
"#;
    let errs = check_str(bad_src).expect_err("unknown integer method MUST fail typecheck");
    assert!(
        errs.iter().any(|e| {
            e.code.as_deref() == Some("T0003")
                && e.message.contains("wrapping_ad")
                && e.message.contains("UInt32")
                && e.helps.iter().any(|h| h.contains("wrapping_add"))
        }),
        "expected T0003 with did-you-mean `wrapping_add`, got: {errs:?}"
    );
}

#[test]
fn bug6_rejects_variant_pattern_on_non_option_result_enum_including_array_pop() {
    // Negative 1: matching `Some(s)` / `None` on `Array[UInt32].pop!` (which returns `UInt32`, not `Option[UInt32]`)
    let bad_match_pop = r#"
module BadMatchPop
def bad(mut free_list: Array[UInt32]) -> UInt32
  match free_list.pop!
    when Some(s) then s
    when None then 0_u32
  end
end
"#;
    let errs = check_str(bad_match_pop)
        .expect_err("matching Some/None against Array[UInt32].pop! MUST fail typecheck");
    assert!(
        errs.iter().any(|e| {
            e.code.as_deref() == Some("T0006")
                && e.message.contains("non-Option type `UInt32`")
        }),
        "expected T0006 non-Option diagnostic, got: {errs:?}"
    );

    // Negative 2: `while Some(v) = xs.pop!` on `Array[Int64]`
    let bad_while_pop = r#"
module BadWhilePop
def bad(mut xs: Array[Int64]) -> Int64
  mut total = 0
  while Some(v) = xs.pop!
    total += v
  end
  total
end
"#;
    let errs = check_str(bad_while_pop)
        .expect_err("`while Some(v) = xs.pop!` MUST fail typecheck");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0006")),
        "expected T0006 for while Some on Array.pop!, got: {errs:?}"
    );

    // Negative 3: `if Some(v) = xs.pop!` on `Array[UInt32]`
    let bad_if_pop = r#"
module BadIfPop
def bad(mut xs: Array[UInt32]) -> UInt32
  if Some(v) = xs.pop!
    v
  else
    0_u32
  end
end
"#;
    let errs = check_str(bad_if_pop)
        .expect_err("`if Some(v) = xs.pop!` MUST fail typecheck");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0006")),
        "expected T0006 for if Some on Array.pop!, got: {errs:?}"
    );

    // Negative 4: matching `Ok(v)` / `Err(e)` on `Int64`, and enum variant on `Int64`
    let bad_res_and_enum = r#"
module BadResEnum
enum Color = Red | Blue
def bad_res(x: Int64) -> Int64
  match x
    when Ok(v) then v
    when _ then 0
  end
end
def bad_enum(x: Int64) -> Int64
  match x
    when Color::Red then 1
    when _ then 0
  end
end
"#;
    let errs = check_str(bad_res_and_enum)
        .expect_err("matching Result/Enum variants on Int64 MUST fail typecheck");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0006") && e.message.contains("non-Result")),
        "expected T0006 non-Result diagnostic, got: {errs:?}"
    );
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0006") && e.message.contains("non-enum")),
        "expected T0006 non-enum diagnostic, got: {errs:?}"
    );

    // Positive: direct `xs.pop!`, `if Some(v) = opt`, `if Err(e) = res` all typecheck cleanly
    let good_src = r#"
module GoodPopAndBindings
def ok(mut xs: Array[UInt32], opt: Option[UInt32], res: Result[UInt32, Int64]) -> Int64
  a: UInt32 = xs.pop!
  mut acc: Int64 = a.to_i64
  if Some(v) = opt
    acc += v.to_i64
  end
  if Err(code) = res
    acc += code
  end
  acc
end
"#;
    check_str(good_src).expect("direct pop!, if Some on Option, and if Err on Result must pass");
}

#[test]
fn ffi_indirect_call_typeck_positive_and_negative() {
    // Positive: 0, 1, 2, 7, 11 args + Unit/scalar/RawPtr returns + no_alloc module
    let ok_src = r#"
module FfiIndirectOk
no_alloc

def invoke_all(fp0: RawPtr, fp2: RawPtr, fp7: RawPtr, fp11: RawPtr, fp_void: RawPtr, p: RawPtr) -> UInt32
  trusted(reason: "dynamic dlsym / vtable C-ABI calls") do
    r0: UInt32 = Ffi.call[UInt32](fp0)
    r2: Int32 = Ffi.call[Int32](fp2, p, 42_i32)
    r7: UInt32 = Ffi.call[UInt32](fp7, p, 1_u64, 2_u64, 3_u64, 4_u64, 5_u32, p)
    r11: UInt32 = Ffi.call[UInt32](fp11, p, 1_u32, 1_u32, 1_u32, 64_u32, 1_u32, 1_u32, 0_u32, p, p, p)
    Ffi.call[Unit](fp_void, p, true, 1.5_f32, 2.5_f64)
    r0 + r2.to_u32 + r7 + r11
  end
end
"#;
    check_str(ok_src).expect("Ffi.call[Ret](fp, ...) must typecheck across arities and no_alloc");

    // Negative 1: outside `trusted(...)` -> F0001
    let bad_untrusted = r#"
module FfiUntrusted
def bad(fp: RawPtr) -> UInt32
  Ffi.call[UInt32](fp)
end
"#;
    let errs = check_str(bad_untrusted).expect_err("Ffi.call outside trusted MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("F0001")),
        "expected F0001, got: {errs:?}"
    );

    // Negative 2: missing return type arg `[Ret]` -> T0004
    let bad_no_ret = r#"
module FfiNoRet
def bad(fp: RawPtr) -> Int64
  trusted(reason: "test") do
    _ = Ffi.call(fp, 1_i32)
  end
  0
end
"#;
    let errs = check_str(bad_no_ret).expect_err("Ffi.call without [Ret] MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0004")),
        "expected T0004, got: {errs:?}"
    );

    // Negative 3: non-RawPtr function pointer -> T0001
    let bad_fp_ty = r#"
module FfiBadFp
def bad -> UInt32
  trusted(reason: "test") do
    Ffi.call[UInt32](123_u64)
  end
end
"#;
    let errs = check_str(bad_fp_ty).expect_err("Ffi.call with UInt64 fp MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("T0001")),
        "expected T0001, got: {errs:?}"
    );

    // Negative 4: non-C-ABI return type & non-C-ABI arg -> F0005
    let bad_abi = r#"
module FfiBadAbi
def bad(fp: RawPtr, s: String) -> String
  trusted(reason: "test") do
    Ffi.call[String](fp, s)
  end
end
"#;
    let errs = check_str(bad_abi).expect_err("Ffi.call with String ret/arg MUST fail");
    assert!(
        errs.iter().filter(|e| e.code.as_deref() == Some("F0005")).count() >= 2,
        "expected F0005 for both return type and arg, got: {errs:?}"
    );
}

#[test]
fn m0_dm03_dm05_dm06_typeck_stdcall_offset_of_and_fn_addr() {
    let valid = r#"
module M0TypeckOk
no_alloc

#[repr(C)]
struct Sample
  tag: UInt32
  addr: UInt64
end

extern_spec("winapi", cc: :stdcall)
  def win_tick -> UInt32 as "GetTickCount"
end

#[extern_c(no_unwind, system)]
def zero_cb -> UInt32
  7_u32
end

#[export("AdapterOpen", cc: "stdcall")]
def adapter_open(a: UInt32, b: UInt32) -> UInt32
  a + b
end

def use_all -> UInt64
  o1: UInt64 = Mem.offset_of[Sample, :addr]()
  o2: UInt64 = Mem.offset_of[Sample]("addr")
  o3: UInt64 = Mem.offset_of[Sample, "tag"]()
  o4: UInt64 = Mem.offset_of[Sample](:tag)
  p0: RawPtr = Ffi.fn_addr(zero_cb)
  p1: RawPtr = Ffi.fn_addr(adapter_open)
  r = trusted(reason: "test stdcall/system calls") do
    t = winapi.win_tick()
    a = Ffi.call_system[UInt32](p0)
    b = Ffi.call_stdcall[UInt32](p1, t, a)
    b
  end
  o1 + o2 + o3 + o4 + r.to_u64
end
"#;
    check_str(valid).expect("valid M0 DM-03/DM-05/DM-06 program should typecheck");

    // DM-05 negative: unknown field
    let bad_field = r#"
struct Foo
  x: UInt32
end
def bad -> UInt64
  Mem.offset_of[Foo, :missing]()
end
"#;
    let errs = check_str(bad_field).expect_err("Mem.offset_of with unknown field MUST fail");
    assert!(
        errs.iter().any(|e| e.message.contains("has no field `missing`")),
        "expected unknown field error, got: {errs:?}"
    );

    // DM-05 negative: non-struct type
    let bad_ty = r#"
def bad -> UInt64
  Mem.offset_of[UInt64, :x]()
end
"#;
    let errs = check_str(bad_ty).expect_err("Mem.offset_of on primitive MUST fail");
    assert!(
        errs.iter().any(|e| e.message.contains("requires a concrete struct type")),
        "expected non-struct error, got: {errs:?}"
    );

    // DM-06 negative: unknown function
    let bad_fn = r#"
def bad -> RawPtr
  Ffi.fn_addr(no_such_fn)
end
"#;
    let errs = check_str(bad_fn).expect_err("Ffi.fn_addr on unknown fn MUST fail");
    assert!(
        errs.iter().any(|e| e.message.contains("unknown function `no_such_fn`")),
        "expected unknown function error, got: {errs:?}"
    );

    // DM-03 negative: Ffi.call_stdcall outside trusted
    let untrusted_stdcall = r#"
def bad(fp: RawPtr) -> UInt32
  Ffi.call_stdcall[UInt32](fp, 1_u32)
end
"#;
    let errs = check_str(untrusted_stdcall).expect_err("untrusted Ffi.call_stdcall MUST fail");
    assert!(
        errs.iter().any(|e| e.code.as_deref() == Some("F0001")),
        "expected F0001, got: {errs:?}"
    );
}
