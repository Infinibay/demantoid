use crate::*;
use std::path::PathBuf;

mod regressions;

#[test]
fn rejects_view_field_inside_persistent_struct() {
    let src = r#"
module BadStruct
struct User
  name: StrView
end
"#;
    let errs = check_str(src).expect_err("persistent struct storing StrView must fail MVS check");
    assert!(errs[0].message.contains("second-class view"));
}

#[test]
fn allows_view_field_inside_view_struct() {
    let src = r#"
module GoodView
view struct Packet
  header: StrView
  payload: Bytes
end
"#;
    check_str(src).expect("view struct holding StrView/Bytes must pass");
}

#[test]
fn rejects_returning_view_derived_from_local() {
    let src = r#"
module BadEscape
def leaked -> StrView
  local_s = "hello #{1 + 2}"
  local_s.trim
end
"#;
    let errs = check_str(src).expect_err("returning view of local owned variable must fail");
    assert!(errs[0].message.contains("view escape"));
}

#[test]
fn rejects_mutable_aliasing_in_same_call() {
    let src = r#"
module BadAlias
struct Account
  balance: UInt64
end
def transfer!(mut a: Account, mut b: Account)
  a.balance += 1
  b.balance -= 1
end
def main
  acc = Account.new(balance: 100)
  transfer!(mut acc, mut acc)
end
"#;
    let errs = check_str(src).expect_err("double mut alias must be rejected");
    assert!(errs[0].message.contains("mutable aliasing"));
}

#[test]
fn rejects_use_after_move() {
    let src = r#"
module BadMove
struct Boxed
  val: Int64
end
def consume(take b: Boxed) -> Int64 = b.val
def main -> Int64
  x = Boxed.new(val: 10)
  y = consume(take x)
  y + x.val
end
"#;
    let errs = check_str(src).expect_err("use after take must be rejected");
    assert!(errs[0].message.contains("use of moved value"));
}

#[test]
fn rejects_heap_allocation_in_no_alloc_module() {
    let src = r#"
module Embedded
  no_alloc
def bad -> String
  mut buf = String.new
  buf.push!("x")
  buf
end
"#;
    let errs = check_str(src).expect_err("String.new in no_alloc must fail");
    assert!(errs[0].message.contains("no_alloc"));
}

#[test]
fn allows_no_alloc_safe_builtins_and_rejects_allocating_ones() {
    let good = r#"
module EmbeddedOk
  no_alloc
def compute(s: StrView, x: Float64, bits: UInt64) -> Float64
  v = Math.sqrt(x) + s.to_f64
  _c = Bits.popcount(bits) + Bits.clz(bits) + Bits.ctz(bits)
  _t = Clock.monotonic_ns
  _n = Env.args_count
  _has = Env.has?("PATH")
  _eq = s.casecmp?("3.14")
  _idx = s.rindex_of('.')
  v.abs
end
"#;
    check_str(good).expect("no_alloc-safe builtins must pass");

    let bad_fmt = r#"
module EmbeddedBadFmt
  no_alloc
def bad(x: Float64) -> String
  Math.fmt_f64(x, 2)
end
"#;
    let errs = check_str(bad_fmt).expect_err("Math.fmt_f64 in no_alloc must fail");
    assert!(errs[0].message.contains("no_alloc"));

    let bad_env = r#"
module EmbeddedBadEnv
  no_alloc
def bad -> String
  Env.get("HOME")
end
"#;
    let errs2 = check_str(bad_env).expect_err("Env.get in no_alloc must fail");
    assert!(errs2[0].message.contains("no_alloc"));
}

#[test]
fn rejects_missing_trait_method() {
    let src = r#"
module BadTrait
trait Greeter
  def greet -> String
end
struct Bot
  id: Int64
end
impl Greeter for Bot
end
"#;
    let errs = check_str(src).expect_err("missing trait method must fail");
    assert!(errs[0].message.contains("missing required method `greet`"));
}

#[test]
fn typechecks_all_six_example_files() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("examples");
    let mut entries: Vec<_> = std::fs::read_dir(&dir)
        .expect("examples dir")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "dm"))
        .collect();
    entries.sort();
    assert!(entries.len() >= 6);
    let std_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("std");
    for path in entries {
        let src = std::fs::read_to_string(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy();
        if let Err(errs) = load_and_check(&path, Some(&std_root)) {
            let rendered: Vec<_> = errs.iter().map(|e| e.render(&name, &src)).collect();
            panic!("Typecheck failed for {name}:\n{}", rendered.join("\n\n"));
        }
    }
}

#[test]
fn typechecks_phase0_builtins_and_generic_array_preservation() {
    let ok_src = r#"
module Phase0Builtins

def slice_from_param(ptr: RawPtr, len: Size) -> Bytes
  Ffi.bytes_from_ptr(ptr, len)
end

def main
  u1: Unit = Clock.sleep_ms(5)
  u2: Unit = Clock.sleep_ns(1000)
  u3: Unit = eprint("diagnostic")

  buf = Array[UInt8].with_capacity(32)
  u4: Unit = buf.resize!(16)
  p: RawPtr = buf.as_mut_ptr
  b: Bytes = Ffi.bytes_from_ptr(p, 16)
  s: String = Ffi.string_from_ptr(p, 16)
  n: Size = b.size
  m: Size = s.size

  nums = Array[Int64].new
  p2: RawPtr = nums.as_mut_ptr
  _done = (u1, u2, u3, u4, n, m, p2)
end
"#;
    check_str(ok_src).expect("Phase 0 builtins must typecheck cleanly");

    let bad_bytes = r#"
module BadBytes
def bad(p: RawPtr)
  x: Int64 = Ffi.bytes_from_ptr(p, 4)
end
"#;
    let errs = check_str(bad_bytes).expect_err("Bytes must not coerce to Int64");
    assert!(errs[0].message.contains("type mismatch"));

    let bad_eprint = r#"
module BadEprint
def bad
  x: Int64 = eprint("err")
end
"#;
    let errs2 = check_str(bad_eprint).expect_err("eprint returns Unit, not Int64");
    assert!(errs2[0].message.contains("type mismatch"));

    let bad_sleep = r#"
module BadSleep
def bad
  x: Int64 = Clock.sleep_ms(10)
end
"#;
    let errs3 = check_str(bad_sleep).expect_err("Clock.sleep_ms returns Unit, not Int64");
    assert!(errs3[0].message.contains("type mismatch"));
}

#[test]
fn no_alloc_allows_phase0_safe_builtins_and_rejects_allocating_ones() {
    let good = r#"
module EmbeddedPhase0Ok
  no_alloc

def poll(buf: Array[UInt8], n: Size) -> Bytes
  Clock.sleep_ms(1)
  Clock.sleep_ns(500)
  eprint("tick")
  p: RawPtr = buf.as_mut_ptr
  Ffi.bytes_from_ptr(p, n)
end
"#;
    check_str(good).expect("no_alloc-safe Phase 0 builtins must pass");

    let bad_str_ptr = r#"
module EmbeddedBadStringFromPtr
  no_alloc
def bad(p: RawPtr, n: Size) -> String
  Ffi.string_from_ptr(p, n)
end
"#;
    let errs = check_str(bad_str_ptr).expect_err("Ffi.string_from_ptr in no_alloc must fail");
    assert!(errs[0].message.contains("no_alloc"));

    let bad_resize = r#"
module EmbeddedBadResize
  no_alloc
def bad(mut buf: Array[UInt8])
  buf.resize!(64)
end
"#;
    let errs2 = check_str(bad_resize).expect_err("Array.resize! in no_alloc must fail");
    assert!(errs2[0].message.contains("no_alloc"));
}

#[test]
fn extern_spec_accepts_mut_args_for_ffi_types() {
    let src = r#"
module ExternMutArgs

extern_spec("sys")
  def fill_all(
mut a: Int32,
mut b: Int64,
mut s: String,
mut arr: Array[UInt8],
mut view: StrView,
mut ptr: RawPtr
  ) -> Int32 as "sys_fill_all"
end

def run -> Int32
  a: Int32 = 1
  b: Int64 = 2
  s: String = "hello"
  arr = Array[UInt8].new
  view: StrView = "world"
  ptr: RawPtr = Ffi.null
  rc: Int32 = trusted(reason: "test extern_spec mut args") do
sys.fill_all(mut a, mut b, mut s, mut arr, mut view, mut ptr)
  end
  rc
end
"#;
    check_str(src).expect("extern_spec with mut args must typecheck cleanly");
}

#[test]
fn file_struct_coexists_with_legacy_file_builtins() {
    let src = r#"
module FsCoexist

struct File
  fd: Int32
end

impl File
  pub def open(path: StrView) -> Result[File, StrView]
Ok(File.new(fd: 3))
  end

  pub def create(path: StrView) -> Result[File, StrView]
Ok(File.new(fd: 4))
  end

  pub def open_with(path: StrView, flags: Int32) -> Result[File, StrView]
Ok(File.new(fd: 5))
  end

  pub def read!(mut buf: Array[UInt8]) -> Int64
@fd.to_i64
  end

  pub def write!(data: StrView) -> Int64
data.size
  end
end

def main
  # Legacy 6 File.* builtins continue to work
  s: String = File.read("a.txt")
  ok: Bool = File.exists?("a.txt")
  sz: Int64 = File.size("a.txt")

  # Struct File constructors, static methods, and instance methods work without conflict
  f0: File = File.new(fd: 1)
  r1: Result[File, StrView] = File.open("a.txt")
  r2: Result[File, StrView] = File.create("b.txt")
  r3: Result[File, StrView] = File.open_with("c.txt", 0)
  f1: File = r1 or return
  buf = Array[UInt8].new
  n1: Int64 = f1.read!(mut buf)
  n2: Int64 = f0.write!("hi")
  _all = (s, ok, sz, r2, r3, n1, n2)
end
"#;
    check_str(src).expect("struct File and legacy File.* builtins must coexist cleanly");
}

#[test]
fn default_trait_methods_enumerable_yield_and_array_methods() {
    let src = r#"
module EnumTest

trait Iterator[T]
  def next! -> Option[T]
end

trait Enumerable[T]
  def each

  def select -> Array[T]
out = Array[T].new
each do |x|
  if yield x
    out.push!(x)
  end
end
out
  end

  def find -> Option[T]
each do |x|
  return Some(x) if yield x
end
None
  end

  def any? -> Bool
each do |x|
  return true if yield x
end
false
  end

  def count -> Int64
n = 0
each do |_x|
  n += 1
end
n
  end

  def sum -> T
acc = 0
each do |x|
  acc += x
end
acc
  end
end

struct RangeIter
  cur: Int64
  stop: Int64
end

impl RangeIter
  pub def next! -> Option[Int64]
return None if @cur >= @stop
v = @cur
@cur += 1
Some(v)
  end

  pub def sum -> Int64
@stop - @cur
  end
end

impl Iterator[Int64] for RangeIter
end

impl Enumerable[Int64] for RangeIter
  def each
while true
  if v = next!
    yield v
  else
    break
  end
end
  end
end

def main
  r = RangeIter.new(cur: 0, stop: 5)
  evens: Array[Int64] = r.select { |x| x % 2 == 0 }
  found: Option[Int64] = r.find { |x| x > 2 }
  has_any: Bool = r.any? { |x| x == 3 }
  cnt: Int64 = r.count
  total: Int64 = r.sum

  nums = [1, 2, 3, 4]
  f: Int64 = nums.first
  l: Int64 = nums.last
  s: Int64 = nums.sum
  c: Int64 = nums.count
  a: Bool = nums.any? { |x| x > 2 }
  al: Bool = nums.all? { |x| x > 0 }
  no: Bool = nums.none? { |x| x < 0 }
  ct: Bool = nums.contains?(2)
  fd: Option[Int64] = nums.find { |x| x == 2 }
  sel: Array[Int64] = nums.select { |x| x > 1 }
  rej: Array[Int64] = nums.reject { |x| x > 2 }
  tk: Array[Int64] = nums.take(2)
  dr: Array[Int64] = nums.drop(1)
  ta: Array[Int64] = nums.to_a
  u1: Unit = nums.each { |x| puts(x) }
  u2: Unit = nums.each_with_index { |x, i| puts(x + i) }
  red: Int64 = nums.reduce(0) { |acc, x| acc + x }
  inj: Int64 = nums.inject(1) { |acc, x| acc * x }
  _keep = (evens, found, has_any, cnt, total, f, l, s, c, a, al, no, ct, fd, sel, rej, tk, dr, ta, u1, u2, red, inj)
end
"#;
    let checked = check_str(src).expect("default trait methods & array methods must pass");
    assert_eq!(
        checked.methods[&("RangeIter".to_string(), "select".to_string())].ret,
        Ty::Array(Box::new(Ty::Int64))
    );
    assert_eq!(
        checked.methods[&("RangeIter".to_string(), "find".to_string())].ret,
        Ty::Option(Box::new(Ty::Int64))
    );
    assert_eq!(
        checked.methods[&("RangeIter".to_string(), "any?".to_string())].ret,
        Ty::Bool
    );
    assert_eq!(
        checked.methods[&("RangeIter".to_string(), "sum".to_string())].ret,
        Ty::Int64
    );

    let missing_req = r#"
module MissingReq
trait Enumerable[T]
  def each
  def count -> Int64
0
  end
end
struct Empty
  x: Int64
end
impl Enumerable[Int64] for Empty
end
"#;
    let errs = check_str(missing_req).expect_err("missing required `each` must fail");
    assert!(errs[0].message.contains("missing required method `each`"));
}

#[test]
fn for_loops_element_inference_and_break_next_scope() {
    let src = r#"
module ForTest

trait Iterator[T]
  def next! -> Option[T]
end

struct Counter
  n: Int64
end

impl Iterator[Int64] for Counter
  def next! -> Option[Int64]
Some(@n)
  end
end

def main
  sum = 0
  for i in 0..10
next if i == 2
break if i == 8
v: Int64 = i
sum += v
  end

  arr = [10, 20, 30]
  for x in arr
n: Int64 = x
sum += n
  end

  s: StrView = "hi"
  for b in s
byte: UInt8 = b
sum += byte.to_i64
  end

  c = Counter.new(n: 1)
  for cv in c
n: Int64 = cv
sum += n
break
  end

  m = { "a" => 1, "b" => 2 }
  for (k, v) in m
ks: String = k
vi: Int64 = v
sum += vi + ks.size.to_i64
  end
end
"#;
    check_str(src).expect("for loops with element inference and break/next must pass");

    let bad_elem = r#"
module BadForElem
def main
  for x in [1, 2, 3]
s: Bool = x
  end
end
"#;
    let errs = check_str(bad_elem).expect_err("wrong element type in `for` must fail");
    assert!(errs[0].message.contains("type mismatch"));

    let bad_break = r#"
module BadBreak
def main
  break
end
"#;
    let errs2 = check_str(bad_break).expect_err("`break` outside loop must fail");
    assert!(errs2[0].message.contains("outside of a loop"));
}

#[test]
fn match_or_range_patterns_in_op_coalesce_assign_or_block_and_swap() {
    let src = r#"
module SugarTest

struct Boxed
  val: Int64
end

def classify(n: Int64, opt: Option[Int64]) -> Int64
  tag = case n
  when 1, 2, 3
10
  when 4..=10
20
  when 11...20
30
  when _
40
  end

  b1: Bool = n in 0..10
  b2: Bool = n in (1, 2, 3)
  b3: Bool = n in [1, 2, 3]
  b4: Bool = "a" in "abc"
  m = { "k" => 1 }
  b5: Bool = "k" in m

  x: Option[Int64] = opt
  x ??= 42
  x ??= Some(7)

  v: Int64 = x or do
puts("missing")
return 0
  end

  v2: Int64 = opt or do
puts("fallback")
99
  end

  # Parallel tuple swap (including non-Copy structs!) and multi-assign swap
  a = Boxed.new(val: 1)
  b = Boxed.new(val: 2)
  a, b = b, a
  arr = [1, 2, 3]
  arr[0], arr[1] = arr[1], arr[0]

  _use = (b1, b2, b3, b4, b5, a.val, b.val)
  tag + v + v2
end
"#;
    check_str(src).expect("new syntax sugar features must typecheck cleanly");

    let bad_in = r#"
module BadIn
def f -> Bool
  1 in 42
end
"#;
    let errs = check_str(bad_in).expect_err("`in` with Int64 RHS must fail");
    assert!(errs[0].message.contains("right-hand side of `in`"));

    let bad_coalesce = r#"
module BadCoalesce
def f
  x: Int64 = 1
  x ??= 2
end
"#;
    let errs2 = check_str(bad_coalesce).expect_err("`??=` on non-Option must fail");
    assert!(errs2[0].message.contains("Option[T]"));

    let bad_or_pat = r#"
module BadOrPat
def f(opt: Option[Int64]) -> Int64
  match opt
  when Some(x), None
1
  when _
0
  end
end
"#;
    let errs3 = check_str(bad_or_pat).expect_err("inconsistent bindings in or-pattern must fail");
    assert!(errs3[0].message.contains("same set of variables"));
}

#[test]
fn struct_update_with_and_map_literals() {
    let src = r#"
module UpdateMapTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

def main
  c1 = Config.new(host: "localhost", port: 8080, tls: false)
  c2: Config = c1 with { port: 9090, tls: true }

  m: Map[String, Int64] = { "a" => 1, "b" => 2 }
  empty: Map[String, Int64] = {}
  v: Option[Int64] = m.get("a")
  has: Bool = m.has?("a")
  _keep = (c2, empty, v, has)
end
"#;
    check_str(src).expect("struct update and map literals must typecheck cleanly");

    let bad_field = r#"
module BadUpdateField
struct Cfg
  port: Int64
end
def f(c: Cfg) -> Cfg
  c with { bogus: 1 }
end
"#;
    let errs = check_str(bad_field).expect_err("unknown field in `with` must fail");
    assert!(errs[0].message.contains("unknown field `bogus`"));

    let bad_field_ty = r#"
module BadUpdateTy
struct Cfg
  port: Int64
end
def f(c: Cfg) -> Cfg
  c with { port: true }
end
"#;
    let errs2 = check_str(bad_field_ty).expect_err("wrong field type in `with` must fail");
    assert!(errs2[0].message.contains("type mismatch"));

    let bad_map_ty = r#"
module BadMapTy
def f
  m: Map[String, Bool] = { "a" => 1 }
end
"#;
    let errs3 = check_str(bad_map_ty).expect_err("Map[String, Int64] != Map[String, Bool]");
    assert!(errs3[0].message.contains("type mismatch"));

    let bad_map_no_alloc = r#"
module NoAllocMap
  no_alloc
def f
  _m = { "a" => 1 }
end
"#;
    let errs4 = check_str(bad_map_no_alloc).expect_err("map literal in no_alloc must fail");
    assert!(errs4[0].message.contains("no_alloc"));
}

#[test]
fn default_params_struct_destructuring_and_array_spread() {
    let src = r#"
module TsErgonomicsTest

struct Config
  host: String
  port: Int64
  tls: Bool
end

def connect(host: StrView, port: Int64 = 8080, timeout: Int64 = 5000) -> Int64
  port + timeout + host.size
end

def main
  r1: Int64 = connect("localhost")
  r2: Int64 = connect("localhost", 9090)
  r3: Int64 = connect("localhost", timeout: 1000)
  r4: Int64 = connect("localhost", 443, 2500)

  cfg = Config.new(host: "example.com", port: 443, tls: true)
  { host, port } = cfg
  h_chk: String = host
  p_chk: Int64 = port
  { host: h2, tls: is_tls } = cfg
  h2_chk: String = h2
  t_chk: Bool = is_tls

  a = [1, 2]
  b = [4, 5]
  combined: Array[Int64] = [...a, 3, ...b]
  _all = (r1, r2, r3, r4, h_chk, p_chk, h2_chk, t_chk, combined)
end
"#;
    check_str(src).expect("default params, struct destructuring, and spread must pass");

    let missing_req = r#"
module MissingReqArg
def connect(host: StrView, port: Int64 = 8080) -> Int64
  port
end
def main -> Int64
  connect()
end
"#;
    let errs = check_str(missing_req).expect_err("missing required arg must fail");
    assert!(errs[0].message.contains("missing required argument `host`"));

    let bad_default = r#"
module BadDefault
def connect(port: Int64 = true) -> Int64
  port
end
"#;
    let errs2 = check_str(bad_default).expect_err("default expr type mismatch must fail");
    assert!(errs2[0].message.contains("default value for parameter `port`"));

    let bad_destr_field = r#"
module BadDestr
struct Cfg
  port: Int64
end
def f(c: Cfg)
  { nope } = c
end
"#;
    let errs3 = check_str(bad_destr_field).expect_err("unknown destructured field must fail");
    assert!(errs3[0].message.contains("unknown field `nope`"));

    let bad_spread = r#"
module BadSpread
def f
  x = 42
  _a = [...x]
end
"#;
    let errs4 = check_str(bad_spread).expect_err("spreading non-array must fail");
    assert!(errs4[0].message.contains("cannot spread non-array"));
}

#[test]
fn option_control_flow_narrowing() {
    let src = r#"
module NarrowTest

struct User
  age: Int64
end

def guard_eq_nil(x: Option[Int64]) -> Int64
  return 0 if x == nil
  y: Int64 = x + 1
  y
end

def guard_none_q(x: Option[Int64]) -> Int64
  return 0 if x.none?
  y: Int64 = x + 2
  y
end

def guard_unless_ne_nil(x: Option[Int64]) -> Int64
  return 0 unless x != nil
  y: Int64 = x + 3
  y
end

def guard_unless_some_q(x: Option[Int64]) -> Int64
  return 0 unless x.some?
  y: Int64 = x + 4
  y
end

def if_narrowing(x: Option[Int64], u: Option[User]) -> Int64
  a = if x != nil
v: Int64 = x
v
  else
0
  end

  b = if x.some?
v: Int64 = x
v
  else
0
  end

  c = if x == nil
0
  else
v: Int64 = x
v
  end

  d = if x.none?
0
  else
v: Int64 = x
v
  end

  e = if u != nil && u.age > 0
u.age
  else
0
  end

  a + b + c + d + e
end

def reassign_narrowed_to_none(opt: Option[Int64]) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  v: Int64 = x
  x = None
  x ??= 10
  v
end
"#;
    check_str(src).expect("Option control-flow narrowing and reassignment must pass");

    let unnarrowed = r#"
module UnnarrowedBad
def f(x: Option[Int64]) -> Int64
  y: Int64 = x
  y
end
"#;
    let errs = check_str(unnarrowed).expect_err("Option[Int64] must not coerce to Int64");
    assert!(errs[0].message.contains("type mismatch"));

    let reassigned_none_then_used = r#"
module ReassignedNoneBad
def f(opt: Option[Int64]) -> Int64
  x: Option[Int64] = opt
  return 0 if x == nil
  x = None
  y: Int64 = x
  y
end
"#;
    let errs2 = check_str(reassigned_none_then_used)
        .expect_err("using narrowed var as T after `x = None` must fail");
    assert!(errs2[0].message.contains("type mismatch"));
}

