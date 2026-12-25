//! Comprehensive E2E and negative regression suite for:
//! - Part 1: Typed Factories (`factory`, `sequence`, `transient`, `trait`, `after_build`, `parent:`, `Factory.build`, `build_list`, `build_pair`, `T.factory`, `reset_sequences!`)
//! - Part 2: Zero-overhead `#[cfg(test)]` Stubs, Mocks, Spies & Trait Doubles (all 5 target kinds, matchers, cardinalities, `.ordered`, `in_order`, `with_mocks`, MVS `take` preservation, `#[repr(C)]` ABI preservation)
//! - Part 3: Ambient Ruby RSpec DSL (`describe`, `context`, `it`, `xit`, `pending`, hooks, unified `expect`), `*_spec.dm` discovery, and zero production LLVM IR overhead.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

fn make_temp_dir(tag: &str) -> PathBuf {
    let n = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("dm_fac_mock_{tag}_{pid}_{n}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn e2e_factories_full_lifecycle_and_laziness() {
    let dir = make_temp_dir("factories");
    let spec_path = dir.join("spec").join("user_factory_spec.dm");
    fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
    fs::write(
        &spec_path,
        r#"module UserFactorySpec

import std.test

enum Role = Member | Admin | SuperAdmin

struct Org
  id: Int64
  name: String
end

struct User
  id: Int64
  email: String
  name: String
  role: Role
  active: Bool
  tags: Array[String]
  org: Org
end

impl User
  pub def normalize!
    @name = @name.trim.to_string
  end
end

factory Org do
  sequence(:id) { |n| n * 10 }
  name "Acme"
end

factory User do
  sequence(:id) { |n| n }
  sequence(:email) { |n, ctx| "user#{n}@#{ctx.domain}" }
  name   "  Alice  "
  role   Role::Member
  active true
  tags   []

  transient do
    domain "example.com"
    tag_count 0
  end

  trait :admin do
    role Role::Admin
    name "  Admin  "
  end

  trait :inactive do
    active false
  end

  trait :with_tags do
    after_build do |mut u, ctx|
      i = 0
      while i < ctx.tag_count
        u.tags.push!("tag-#{i}")
        i += 1
      end
    end
  end

  org { Factory.build(Org) }

  after_build { |mut u| u.normalize! }
end

factory :super_admin, User, parent: User do
  role Role::SuperAdmin
  active true
end

describe "Factory DSL" do
  it "builds defaults, sequences, lazy associations, and after_build hooks" do
    Factory.reset_sequences!
    u1 = Factory.build(User)
    expect(u1.id).to_eq(1)
    expect(u1.email).to_eq("user1@example.com")
    expect(u1.name).to_eq("Alice")
    expect(u1.active).to_be_true
    expect(u1.tags).to_be_empty
    expect(u1.org.id).to_eq(10)
    expect(u1.org.name).to_eq("Acme")

    # Overriding `org` must NOT increment Org's sequence (proves lazy evaluation!)
    custom_org = Org.new(id: 999, name: "Custom")
    u2 = Factory.build(User, :admin, :inactive, name: "  Andres  ", domain: "infinibay.io", org: take custom_org)
    expect(u2.id).to_eq(2)
    expect(u2.email).to_eq("user2@infinibay.io")
    expect(u2.name).to_eq("Andres")
    expect(u2.active).to_be_false
    expect(u2.org.id).to_eq(999)

    # Next default Org gets id 20 (NOT 30!) proving lazy org block wasn't evaluated for u2
    o_next = Factory.build(Org)
    expect(o_next.id).to_eq(20)
  end

  it "supports shorthand User.factory, parent alias, build_list, build_pair, and traits with transients" do
    Factory.reset_sequences!
    u3 = User.factory(:admin, name: "  Andres  ")
    expect(u3.name).to_eq("Andres")
    expect(u3.id).to_eq(1)

    sa = Factory.build(:super_admin)
    expect(sa.active).to_be_true

    users = Factory.build_list(User, 4, :with_tags, tag_count: 3)
    expect(users).to_have_len(4)
    expect(users[0].tags).to_have_len(3)
    expect(users[0].tags).to_include("tag-2")
    expect(users[3].tags).to_have_len(3)

    (p1, p2) = Factory.build_pair(User)
    expect(p2.id).to_be_gt(p1.id)
  end
end
"#,
    )
    .unwrap();

    let out = Command::new(dm_bin())
        .args(["test", dir.to_str().unwrap()])
        .output()
        .expect("run dm test");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm test factories failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("1 passed; 0 failed"), "stdout:\n{stdout}");

    // Also verify `-O3` optimization level never optimizes away mocked dispatch!
    let out_o3 = Command::new(dm_bin())
        .args(["test", dir.to_str().unwrap(), "-O3"])
        .output()
        .expect("run dm test -O3");
    assert!(
        out_o3.status.success(),
        "dm test -O3 mocks failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out_o3.stdout),
        String::from_utf8_lossy(&out_o3.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_mocks_all_five_targets_run_natively() {
    let dir = make_temp_dir("mocks_run");
    let spec_path = dir.join("spec").join("vm_lifecycle_spec.dm");
    fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
    fs::write(
        &spec_path,
        r#"module VmLifecycleSpec

import std.test

extern_spec("libc")
  safe def abs(x: Int32) -> Int32
end

struct KvmSystem
  fd: Int32
end

impl KvmSystem
  pub def open -> Result[Int64, String]
    Ok(7)
  end
end

struct VirtioBlk
  queue_id: UInt32
end

impl VirtioBlk
  pub def process_queue! -> UInt32
    @queue_id + 100_u32
  end
end

struct PciBus
  vendor: UInt64
end

impl PciBus
  pub def new_q35 -> PciBus
    PciBus.new(vendor: 0x29C0_8086_u64)
  end

  pub def ecam_read(addr: UInt64, len: UInt32) -> UInt64
    if addr == 0xE000_0000_u64 && len == 4_u32
      @vendor
    else
      0_u64
    end
  end
end

#[repr(C)]
struct CAbiDev
  reg: UInt64
end

impl CAbiDev
  pub def read_reg -> UInt64
    @reg
  end
end

struct AhciController
  writes: Int64
end

impl AhciController
  pub def mmio_write!(addr: UInt64, width: UInt32, val: UInt64)
    _ = addr
    _ = width
    _ = val
    @writes += 1
  end
end

trait BlockStore
  def sector_size -> UInt64
  def read_sector(lba: UInt64) -> Result[Int64, String]
  def flush!
end

def disk_boot[S: BlockStore](store: S) -> Result[Int64, String]
  sz = store.sector_size
  if sz != 512_u64
    return Err("bad sector size")
  end
  store.read_sector(0_u64)
end

def helper_add(a: Int64, b: Int64) -> Int64
  a + b
end

def unused_unlink(path: StrView) -> Int32
  _ = path
  0_i32
end

def consume_bus_and_read(take bus: PciBus) -> UInt64
  bus.ecam_read(0xE000_0000_u64, 4_u32)
end

describe "VmLifecycle" do
  it "stubs global fns, extern_spec, static methods, Clock sequences, instance methods, spies, and matchers" do
    # Case 1a: global fn + predicate matcher with local capture + in_range
    threshold = 10
    allow(helper_add).with(matching { |x| x > threshold }, in_range(1..5)).to_return(999)
    expect(helper_add(20, 3)).to_eq(999)
    expect(helper_add(5, 3)).to_eq(8)

    # Case 1b: extern_spec C FFI stubbed + real fallback
    allow(libc.abs).with(-13_i32).to_return(777_i32)
    expect(libc.abs(-13_i32)).to_eq(777_i32)
    expect(libc.abs(-5_i32)).to_eq(5_i32)

    expect_call(helper_add).at_least(1).at_most(3)
    expect_no_call(unused_unlink)
    _ = helper_add(1, 2)
    _ = helper_add(3, 4)

    # Case 2a: static associated struct method
    allow(KvmSystem.open).to_return(Err("permission denied"))
    expect(KvmSystem.open).to_be_err

    # Case 2b: Clock.monotonic_ns sequence (repeats last element)
    allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])
    expect(Clock.monotonic_ns).to_eq(1000)
    expect(Clock.monotonic_ns).to_eq(2000)
    expect(Clock.monotonic_ns).to_eq(5000)
    expect(Clock.monotonic_ns).to_eq(5000)

    # Case 3a: Type#method (any instance)
    allow(VirtioBlk#process_queue!).to_return(1_u32)
    mut blk = VirtioBlk.new(queue_id: 9_u32)
    expect(blk.process_queue!).to_eq(1_u32)

    # Case 3b: dynamic to_call with self_bus + args
    allow(PciBus#ecam_read).to_call { |self_bus, addr, len|
      if addr == 0xE000_0000_u64 && len == 4_u32
        self_bus.vendor + 1_u64
      else
        0xFFFF_FFFF_u64
      end
    }
    bus = PciBus.new_q35
    expect(bus.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x29C0_8087_u64)
    expect(bus.ecam_read(0x1000_u64, 4_u32)).to_eq(0xFFFF_FFFF_u64)

    # Case 3c: spy executes original implementation AND verifies expectations
    spy(AhciController#mmio_write!)
    expect_call(AhciController#mmio_write!).with(0xC002_0004_u64, 4_u32, any_arg).once
    mut ahci = AhciController.new(writes: 0)
    ahci.mmio_write!(0xC002_0004_u64, 4_u32, 0xDEADBEEF_u64)
    expect(ahci.writes).to_eq(1)
  end

  it "auto-cleans all stubs from previous `it` and supports MVS-safe concrete instance mocking" do
    # Verify previous `it`'s stubs were completely cleaned up!
    expect(helper_add(20, 3)).to_eq(23)
    expect(KvmSystem.open).to_be_ok_eq(7)

    # Case 4: Concrete instance mocking preserves __dm_mock_id even across `take`!
    bus_a = PciBus.new_q35
    bus_b = PciBus.new_q35
    allow(bus_a.ecam_read).to_return(0x1234_5678_u64)

    expect(bus_a.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x1234_5678_u64)
    expect(bus_b.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x29C0_8086_u64)

    # Move `bus_a` via `take` -> mock STILL applies because __dm_mock_id moved with the value!
    expect(consume_bus_and_read(take bus_a)).to_eq(0x1234_5678_u64)

    # #[repr(C)] struct preserves exact 8-byte C ABI size (never gets __dm_mock_id injected!)
    expect(Mem.size_of[CAbiDev]()).to_eq(8_u64)
    dev_a = CAbiDev.new(reg: 11_u64)
    dev_b = CAbiDev.new(reg: 22_u64)
    allow(dev_a.read_reg).to_return(77_u64)
    expect(dev_a.read_reg).to_eq(77_u64)
    expect(dev_b.read_reg).to_eq(22_u64)
  end

  it "supports compile-time trait doubles and in_order / with_mocks scopes" do
    # Case 5: Compile-time trait double
    boot_magic = 0xAA55
    store = mock(BlockStore) do |m|
      m.allow(:sector_size).to_return(512_u64)
      m.expect(:read_sector).with(0_u64).once.and_return(Ok(boot_magic))
      m.expect(:flush!).never
    end
    res = disk_boot(store)
    expect(res).to_be_ok_eq(0xAA55)

    # Scoped `with_mocks` + `in_order`
    with_mocks do
      in_order do
        expect_call(helper_add).with(1, 2).once
        expect_call(helper_add).with(3, 4).once
      end
      _ = helper_add(1, 2)
      _ = helper_add(3, 4)
    end
  end
end
"#,
    )
    .unwrap();

    let out = Command::new(dm_bin())
        .args(["test", dir.to_str().unwrap()])
        .output()
        .expect("run dm test");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm test mocks failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("1 passed; 0 failed"), "stdout:\n{stdout}");

    // Also verify `-O3` optimization level never optimizes away mocked dispatch!
    let out_o3 = Command::new(dm_bin())
        .args(["test", dir.to_str().unwrap(), "-O3"])
        .output()
        .expect("run dm test -O3");
    assert!(
        out_o3.status.success(),
        "dm test -O3 mocks failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out_o3.stdout),
        String::from_utf8_lossy(&out_o3.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn negative_mock_expectations_fail_with_received_calls_diagnostic() {
    let dir = make_temp_dir("mock_fail_diag");
    let spec_path = dir.join("fail_spec.dm");
    fs::write(
        &spec_path,
        r#"module FailDiagSpec

import std.test

def ping(host: StrView, port: Int64) -> Int64
  _ = host
  port
end

describe "MockFailureDiagnostics" do
  it "fails cleanly and lists received calls when expectation mismatches" do
    expect_call(ping).with("prod.local", 443).once
    _ = ping("staging.local", 8080)
  end
end
"#,
    )
    .unwrap();

    let out = Command::new(dm_bin())
        .args(["test", spec_path.to_str().unwrap()])
        .output()
        .expect("run dm test");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        !out.status.success(),
        "expected mock expectation mismatch to fail!\nstdout:\n{stdout}"
    );
    assert!(
        stdout.contains("Mock expectation failed for `ping`"),
        "expected detailed mock error, got:\n{stdout}"
    );
    assert!(
        stdout.contains("received calls:") && stdout.contains("\"staging.local\", 8080"),
        "expected formatted received call list, got:\n{stdout}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn negative_compile_time_errors_for_factories_mocks_and_prod_gating() {
    let dir = make_temp_dir("neg_typeck");

    // 1. Typo in factory override field
    let f1 = dir.join("bad_fac_override.dm");
    fs::write(
        &f1,
        r#"module BadFac1
struct User
  name: String
end
factory User do
  name "Alice"
end
def main -> Int64
  _u = Factory.build(User, naem: "Bob")
  0
end
"#,
    )
    .unwrap();
    let o1 = Command::new(dm_bin())
        .args(["check", "--test", f1.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!o1.status.success(), "typo in factory override must fail typeck");
    let e1 = String::from_utf8_lossy(&o1.stderr);
    assert!(e1.contains("no field or transient parameter `naem`"), "stderr:\n{e1}");

    // 2. Wrong return type in `.to_return(...)`
    let f2 = dir.join("bad_mock_ret.dm");
    fs::write(
        &f2,
        r#"module BadMockRet
def answer -> Int64
  42
end
def main -> Int64
  allow(answer).to_return("not an int")
  0
end
"#,
    )
    .unwrap();
    let o2 = Command::new(dm_bin())
        .args(["check", "--test", f2.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!o2.status.success(), "wrong return type in to_return must fail typeck");

    // 3. Unknown method on `Type#method` and on `mock(Trait)`
    let f3 = dir.join("bad_mock_method.dm");
    fs::write(
        &f3,
        r#"module BadMockMethod
trait Store
  def read -> Int64
end
def main -> Int64
  _s = mock(Store) do |m|
    m.expect(:nonexistent).once
  end
  0
end
"#,
    )
    .unwrap();
    let o3 = Command::new(dm_bin())
        .args(["check", "--test", f3.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!o3.status.success(), "unknown trait method in mock() must fail typeck");
    let e3 = String::from_utf8_lossy(&o3.stderr);
    assert!(e3.contains("has no method `nonexistent`"), "stderr:\n{e3}");

    // 4. `allow(...)` forbidden in production build (`dm check` without `--test`)
    let f4 = dir.join("prod_mock_forbidden.dm");
    fs::write(
        &f4,
        r#"module ProdMockForbidden
def answer -> Int64
  42
end
def main -> Int64
  allow(answer).to_return(1)
  0
end
"#,
    )
    .unwrap();
    let o4 = Command::new(dm_bin())
        .args(["check", f4.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!o4.status.success(), "allow() outside --test must fail typeck");
    let e4 = String::from_utf8_lossy(&o4.stderr);
    assert!(e4.contains("only available in test builds"), "stderr:\n{e4}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn zero_production_overhead_and_verify_invariance() {
    let dir = make_temp_dir("zero_overhead");
    let src_path = dir.join("prod_verified.dm");
    let ll_path = dir.join("prod_verified.ll");
    let bin_path = dir.join("prod_verified");

    fs::write(
        &src_path,
        r#"module ProdVerified

struct Account
  balance: Int64
end

impl Account
  pub verified total def deposit(amount: Int64) -> res: Int64
    requires amount >= 0 && @balance >= 0 && @balance <= 1000000 && amount <= 1000000
    ensures res == @balance + amount

    @balance + amount
  end
end

#[cfg(test)]
factory Account do
  balance 100
end

def main -> Int64
  acc = Account.new(balance: 50)
  acc.deposit(25) - 75
end
"#,
    )
    .unwrap();

    // 1. `dm verify` passes cleanly with zero VIR alteration!
    let ver = Command::new(dm_bin())
        .args(["verify", src_path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        ver.status.success(),
        "dm verify failed:\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&ver.stdout),
        String::from_utf8_lossy(&ver.stderr)
    );

    // 2. Production `dm build` emits ZERO mock/spec/factory symbols and ZERO `__dm_mock_id`!
    let bld = Command::new(dm_bin())
        .args([
            "build",
            src_path.to_str().unwrap(),
            "-o",
            bin_path.to_str().unwrap(),
            "--emit-llvm-unopt",
            ll_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        bld.status.success(),
        "dm build failed:\n{}",
        String::from_utf8_lossy(&bld.stderr)
    );
    let ir = fs::read_to_string(&ll_path).expect("read prod LLVM IR");
    assert!(!ir.contains("dm_mock_"), "prod IR must contain ZERO dm_mock_* symbols!\n{ir}");
    assert!(!ir.contains("dm_spec_"), "prod IR must contain ZERO dm_spec_* symbols!\n{ir}");
    assert!(!ir.contains("dm_factory_"), "prod IR must contain ZERO dm_factory_* symbols!\n{ir}");
    assert!(!ir.contains("__dm_mock_id"), "prod IR must contain ZERO __dm_mock_id fields!\n{ir}");
    assert!(ir.contains("%struct.Account = type { i64 }"), "Account layout must stay exact 1-field i64!\n{ir}");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_general_ruby_parenless_calls_with_and_without_args() {
    let dir = make_temp_dir("parenless_calls");
    let src_path = dir.join("parenless_demo.dm");
    fs::write(
        &src_path,
        r#"module ParenlessDemo

struct Counter
  val: Int64
  label: String
end

impl Counter
  pub def inc!
    @val += 1
  end

  pub def add!(n: Int64)
    @val += n
  end

  pub def configure!(label: String, delta: Int64)
    @label = take label
    @val += delta
  end

  pub def compute(a: Int64, b: Int64) -> Int64
    @val + a * b
  end

  pub def map_with(offset: Int64, f: Fn(Int64) -> Int64) -> Int64
    f(@val + offset)
  end
end

def sum_three(a: Int64, b: Int64, c: Int64) -> Int64
  return a + b + c
end

def double_via_return(x: Int64) -> Int64
  return sum_three x, x, 0
end

def bump!(mut c: Counter, n: Int64)
  c.add! n
end

def main -> Int64
  mut c = Counter.new(val: 0, label: "init")

  # 0-arg method without parens
  c.inc!
  assert c.val == 1

  # 1-arg method without parens
  c.add! 9
  assert c.val == 10

  # Multi-arg + named args without parens
  c.configure! label: "ready", delta: 5
  assert c.label == "ready"
  assert c.val == 15

  # Multi-arg free function with `mut` without parens
  bump! mut c, 5
  assert c.val == 20

  # RHS of assignment and `return` without parens
  total = c.compute 6, 7
  assert total == 62
  s: Int64 = sum_three 1, 2, 3
  assert s == 6
  assert double_via_return(21) == 42

  # Method with arg + trailing `do ... end` block without parens
  mapped = c.map_with 10 do |v|
    v * 2
  end
  assert mapped == 60

  # Ensure arithmetic `a - b` is still subtraction, not parenless call
  diff = total - s
  assert diff == 56

  puts "PARENLESS_OK"
  0
end
"#,
    )
    .unwrap();

    let out = Command::new(dm_bin())
        .args(["run", src_path.to_str().unwrap()])
        .output()
        .expect("run dm run parenless_demo");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm run parenless_demo failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(stdout.contains("PARENLESS_OK"), "stdout:\n{stdout}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn regression_hyperion_four_compiler_bugs_o1() {
    let dir = make_temp_dir("hyperion_4bugs");
    let spec_path = dir.join("spec").join("hyperion_regressions_spec.dm");
    fs::create_dir_all(spec_path.parent().unwrap()).unwrap();
    fs::write(
        &spec_path,
        r#"module HyperionRegressionsSpec

import std.test

struct Big96
  f0: UInt64; f1: UInt64; f2: UInt64; f3: UInt64
  f4: UInt64; f5: UInt64; f6: UInt64; f7: UInt64
  f8: UInt64; f9: UInt64; f10: UInt64; f11: UInt64
end

struct VmTypeA
  vcpus: Int64
end

struct VmTypeB
  name: String
  ram_mb: UInt64
end

# Bug #2: Exhaustive match where every arm returns a 96-byte struct must NOT emit `memcpy(..., ptr 0, ...)`
def build_big_via_match_returns(k: Int64) -> Big96
  match k
    when 1
      return Big96.new(f0: 11_u64, f1: 22_u64, f2: 33_u64, f3: 44_u64, f4: 55_u64, f5: 66_u64, f6: 77_u64, f7: 88_u64, f8: 99_u64, f9: 100_u64, f10: 111_u64, f11: 122_u64)
    when _
      return Big96.new(f0: 999_u64, f1: 0_u64, f2: 0_u64, f3: 0_u64, f4: 0_u64, f5: 0_u64, f6: 0_u64, f7: 0_u64, f8: 0_u64, f9: 0_u64, f10: 0_u64, f11: 888_u64)
  end
end

def make_opt_big -> Option[Big96]
  Some(build_big_via_match_returns(1))
end

def make_res_big -> Result[Big96, String]
  Ok(build_big_via_match_returns(1))
end

# Bug #3: Reusing the same local name `vm` with DIFFERENT struct types in sibling `describe` blocks
describe "Sibling A" do
  it "uses vm as VmTypeA and checks Big96 Option.unwrap + test.ok! + String.bytesize" do
    vm = VmTypeA.new(vcpus: 4)
    expect(vm.vcpus).to_eq(4)

    # Bug #1: Option[Big96] unwrap via test.some! & test.ok! return intact struct fields at -O1
    b1 = test.some!(make_opt_big())
    expect(b1.f0).to_eq(11_u64)
    expect(b1.f11).to_eq(122_u64)

    b2 = test.ok!(make_res_big())
    expect(b2.f0).to_eq(11_u64)
    expect(b2.f11).to_eq(122_u64)

    # Bug #4: String.bytesize and StrView.bytesize return exact UTF-8 byte length
    s = "héllo".to_string
    expect(s.bytesize).to_eq(6)
    expect("hyperion".bytesize).to_eq(8)
  end
end

describe "Sibling B" do
  it "reuses local name `vm` as VmTypeB without LLVM IR type conflict" do
    vm = VmTypeB.new(name: "q35", ram_mb: 2048_u64)
    expect(vm.name).to_eq("q35")
    expect(vm.ram_mb).to_eq(2048_u64)
  end
end
"#,
    )
    .unwrap();

    for opt in ["-O0", "-O1", "-O2", "-O3"] {
        let out = Command::new(dm_bin())
            .args(["test", dir.to_str().unwrap(), opt])
            .output()
            .expect("run dm test hyperion_4bugs");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "dm test {opt} failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn e2e_package_root_import_resolution_from_tests_spec_and_specs_dirs() {
    let dir = make_temp_dir("pkg_root_imports");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::create_dir_all(dir.join("tests")).unwrap();
    fs::create_dir_all(dir.join("spec")).unwrap();
    fs::create_dir_all(dir.join("specs")).unwrap();

    fs::write(
        dir.join("demantoid.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/memory.dm"),
        "module Memory\npub def page_size -> UInt64 = 4096_u64\n",
    )
    .unwrap();
    fs::write(
        dir.join("tests/spec_helpers.dm"),
        "module SpecHelpers\npub def expected_pages -> UInt64 = 4096_u64\n",
    )
    .unwrap();
    // 1. From `tests/`: `import src.memory` + `import tests.spec_helpers`
    fs::write(
        dir.join("tests/mem_test.dm"),
        r#"module MemTest
import std.test
import src.memory
import tests.spec_helpers

describe "tests/ package-root imports" do
  it "resolves src.memory and tests.spec_helpers" do
    expect(memory.page_size()).to_eq(spec_helpers.expected_pages())
  end
end
"#,
    )
    .unwrap();
    // 2. From `spec/`: direct `import memory` (resolves via `<pkg_root>/src/memory.dm`)
    fs::write(
        dir.join("spec/mem_spec.dm"),
        r#"module MemSpec
import std.test
import memory

describe "spec/ src fallback import" do
  it "resolves memory directly from src/" do
    expect(memory.page_size()).to_eq(4096_u64)
  end
end
"#,
    )
    .unwrap();
    // 3. From `specs/` (plural): `import src.memory`
    fs::write(
        dir.join("specs/extra_spec.dm"),
        r#"module ExtraSpec
import std.test
import src.memory

describe "specs/ plural discovery" do
  it "discovers specs/*_spec.dm and resolves src.memory" do
    expect(memory.page_size()).to_eq(4096_u64)
  end
end
"#,
    )
    .unwrap();

    // Run `dm test .` with cwd = project root
    let out = Command::new(dm_bin())
        .current_dir(&dir)
        .args(["test", "."])
        .output()
        .expect("run dm test .");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "dm test . failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    assert!(
        stdout.contains("3 passed; 0 failed"),
        "expected all 3 test files (tests/, spec/, specs/) to run and pass:\n{stdout}"
    );
    let _ = fs::remove_dir_all(&dir);
}


