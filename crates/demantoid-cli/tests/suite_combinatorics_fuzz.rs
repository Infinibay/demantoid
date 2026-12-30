use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use demantoid_codegen_llvm::{emit_llvm_ir, CodegenOptions, OptLevel, TargetSpec};
use demantoid_parser::parse_str;
use demantoid_typeck::check_str;
use demantoid_verify::{verify_program, VerifyOptions};

static FUZZ_SEQ: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn dm_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dm"))
}

struct TempWorkDir {
    dir: PathBuf,
}

impl TempWorkDir {
    fn new(name: &str) -> Self {
        let seq = FUZZ_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("dm_combo_fuzz_{name}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { dir }
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    fn write(&self, rel: &str, content: &str) -> PathBuf {
        let p = self.path(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent).expect("create parent dirs");
        }
        fs::write(&p, content).expect("write temp file");
        p
    }
}

impl Drop for TempWorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn run_dm_ok(name: &str, src: &str) -> String {
    let td = TempWorkDir::new(name);
    let main_dm = td.write("main.dm", src);
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["run", main_dm.to_str().unwrap()])
        .output()
        .expect("run dm run");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "dm run failed for `{name}`:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stdout
}

fn run_dm_files_ok(name: &str, files: &[(&str, &str)], entry: &str, extra_args: &[&str]) -> String {
    let td = TempWorkDir::new(name);
    for (rel, content) in files {
        td.write(rel, content);
    }
    let entry_path = td.path(entry);
    let mut cmd = Command::new(dm_bin());
    cmd.current_dir(repo_root()).arg("run");
    for a in extra_args {
        cmd.arg(a);
    }
    cmd.arg(entry_path.to_str().unwrap());
    let out = cmd.output().expect("run multi-file dm run");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        out.status.success(),
        "dm run multi-file failed for `{name}`:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stdout
}

fn verify_and_run_ok(name: &str, src: &str, opt_flag: &str) -> String {
    let td = TempWorkDir::new(name);
    let main_dm = td.write("main.dm", src);
    let bin = td.path("app_bin");

    let ver = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["verify", main_dm.to_str().unwrap()])
        .output()
        .expect("run dm verify");
    let v_out = String::from_utf8_lossy(&ver.stdout);
    let v_err = String::from_utf8_lossy(&ver.stderr);
    assert!(
        ver.status.success() && v_out.contains("verifier=PASS"),
        "dm verify failed for `{name}`:\nstdout:\n{v_out}\nstderr:\n{v_err}"
    );

    let bld = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            opt_flag,
            "--verified",
            main_dm.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("run dm build --verified");
    assert!(
        bld.status.success(),
        "dm build --verified failed for `{name}`:\n{}",
        String::from_utf8_lossy(&bld.stderr)
    );

    let run = Command::new(&bin).output().expect("run verified binary");
    let stdout = String::from_utf8_lossy(&run.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&run.stderr).into_owned();
    assert!(
        run.status.success(),
        "verified binary failed for `{name}`:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    stdout
}

/// Deterministic Xorshift64 PRNG (zero external crates, 100% reproducible).
struct Rng64(u64);

impl Rng64 {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 { 0x9E37_79B9_7F4A_7C15 } else { seed })
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn gen_range(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }

    fn pick<'a, T>(&mut self, slice: &'a [T]) -> &'a T {
        &slice[self.gen_range(slice.len())]
    }
}

/// Runs `parse_str` and (if parsed) `check_str` without panicking.
fn fuzz_frontend_no_panic(src: &str) {
    let _ = parse_str(src);
    let _ = check_str(src);
}

/// Runs `parse_str` -> `check_str` -> `verify_program` without panicking.
fn fuzz_full_pipeline_no_panic(src: &str) {
    let _ = parse_str(src);
    if let Ok(checked) = check_str(src) {
        let _ = verify_program(
            &checked,
            &VerifyOptions {
                emit_cert_dir: None,
                run_verifier: true,
                suggest: false,
                audit_specs: false,
                all_modules: false,
                cache_dir: None,
            },
        );
    }
}

fn assert_cli_no_crash(cmd_sub: &str, path: &std::path::Path) {
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([cmd_sub, path.to_str().unwrap()])
        .output()
        .expect("spawn dm subprocess");
    let stderr = String::from_utf8_lossy(&out.stderr);
    // Must exit cleanly with a normal status code (never killed by signal / Rust panic / ICE)
    assert!(
        out.status.code().is_some(),
        "dm {cmd_sub} crashed via signal on {}:\nstderr:\n{stderr}",
        path.display()
    );
    assert!(
        !stderr.contains("panicked at") && !stderr.contains("RUST_BACKTRACE"),
        "dm {cmd_sub} PANICKED on {}:\nstderr:\n{stderr}",
        path.display()
    );
}

// ============================================================================
// PART A: DEEP MULTI-FEATURE COMBINATORIAL E2E TESTS (38 TESTS)
// ============================================================================

#[test]
fn combo_01_generic_drop_defer_try_nested_loops_normal_and_err() {
    let out = run_dm_ok(
        "combo_01",
        r#"module Combo01
trait Labeled
  def tag -> Int64
end

struct Tracked[T]
  id: Int64
  payload: T
end

impl[T] Drop for Tracked[T]
  def drop!
    puts "drop:#{@id}"
  end
end

impl[T] Labeled for Tracked[T]
  def tag -> Int64 = @id
end

def check_step(x: Int64, fail_at: Int64) -> Result[Int64, StrView]
  return Err("boom") if x == fail_at
  Ok(x * 10)
end

def workflow(fail_at: Int64) -> Result[Int64, StrView]
  g_outer = Tracked[Int64].new(id: 1, payload: 100)
  defer { puts "defer:outer" }
  acc = g_outer.tag
  for i in 1..3
    _g_row = Tracked[String].new(id: i * 10, payload: "row")
    for j in 1..4
      next if j == 2
      break if j == 4
      v = try check_step(i * 10 + j, fail_at)
      acc += v
    end
  end
  defer { puts "defer:end" }
  Ok(acc)
end

def main -> Int64
  puts "=== NORMAL ==="
  r1 = workflow(-1)
  assert r1.ok?
  # g_outer.tag(1) + 10*(11+13 + 21+23 + 31+33) = 1 + 10*(24+44+64) = 1 + 1320 = 1321
  assert r1.unwrap_or(0) == 1321
  puts "=== ERROR ==="
  r2 = workflow(23)
  assert r2.err?
  puts "COMBO01_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "=== NORMAL ===",
            "drop:10",
            "drop:20",
            "drop:30",
            "defer:end",
            "defer:outer",
            "drop:1",
            "=== ERROR ===",
            "drop:10",
            "defer:outer",
            "drop:20",
            "drop:1",
            "COMBO01_OK",
        ]
    );
}

#[test]
fn combo_02_generic_drop_defer_or_return_and_take_move() {
    let out = run_dm_ok(
        "combo_02",
        r#"module Combo02
struct Guard[T]
  id: Int64
  val: T
end

impl[T] Drop for Guard[T]
  def drop!
    puts "drop:#{@id}"
  end
end

def consume[T](take g: Guard[T]) -> Int64
  puts "consume:#{g.id}"
  g.id
end

def maybe_num(ok: Bool) -> Option[Int64]
  ok ? Some(7) : None
end

def run_case(ok: Bool) -> Int64
  g1 = Guard[Int64].new(id: 1, val: 10)
  defer { puts "defer:1" }
  g2 = Guard[String].new(id: 2, val: "moved_payload_long_string")
  cid = consume(take g2)
  assert cid == 2
  v = maybe_num(ok) or return -1
  defer { puts "defer:2" }
  g1.val + v
end

def main -> Int64
  assert run_case(false) == -1
  puts "---"
  assert run_case(true) == 17
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "consume:2",
            "drop:2",
            "defer:1",
            "drop:1",
            "---",
            "consume:2",
            "drop:2",
            "defer:2",
            "defer:1",
            "drop:1",
        ]
    );
}

#[test]
fn combo_03_nested_match_payload_adt_ranges_or_patterns_and_guards() {
    let out = run_dm_ok(
        "combo_03",
        r#"module Combo03
struct Metric
  code: Int64
  level: Int64
end

enum Event = Ping(Int64) | Pair(Int64, Int64) | Sample(Metric) | Idle

def score_event(ev: Event) -> Int64
  match ev
  when Event::Idle then 0
  when Event::Ping(n)
    case n
    when -10..-1 then -1
    when 0, 2, 4, 6 then 10
    when 1..9 then 20
    when 10..=19 then 30
    when 20...30 then 40
    when v
      return v * 2 if v >= 100
      99
    end
  when Event::Pair(a, b)
    match (a, b)
    when (0, 0) then 1000
    when (1..5, 10..=20) then a * 100 + b
    when (x, y) then x + y
    end
  when Event::Sample(m)
    return 777 if m.code == 42 && m.level > 5
    m.code + m.level
  end
end

def main -> Int64
  assert score_event(Event::Idle) == 0
  assert score_event(Event::Ping(-5)) == -1
  assert score_event(Event::Ping(4)) == 10
  assert score_event(Event::Ping(7)) == 20
  assert score_event(Event::Ping(19)) == 30
  assert score_event(Event::Ping(29)) == 40
  assert score_event(Event::Ping(30)) == 99
  assert score_event(Event::Ping(150)) == 300
  assert score_event(Event::Pair(0, 0)) == 1000
  assert score_event(Event::Pair(3, 20)) == 320
  assert score_event(Event::Pair(9, 8)) == 17
  assert score_event(Event::Sample(Metric.new(code: 42, level: 9))) == 777
  assert score_event(Event::Sample(Metric.new(code: 42, level: 2))) == 44
  puts "COMBO03_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO03_OK");
}

#[test]
fn combo_04_match_adt_destructuring_with_update_and_mut_methods() {
    let out = run_dm_ok(
        "combo_04",
        r#"module Combo04
struct Svc
  host: String
  port: Int64
  retries: Int64
end

impl Svc
  def bump_retries!(delta: Int64)
    @retries += delta
  end
end

enum Action = Deploy(Svc) | Scale(Svc, Int64) | Noop

def process_action(act: Action) -> Int64
  match act
  when Action::Deploy(s)
    { host, port } = s
    upgraded = s with { port: port + 100 }
    upgraded.bump_retries!(3)
    # Original `s` unaffected by copy/with/mut
    assert s.port == port && s.retries == 1
    assert upgraded.host == host
    upgraded.port + upgraded.retries
  when Action::Scale(s, factor)
    copy = s
    copy.bump_retries!(factor)
    copy.retries * 10 + s.retries
  when Action::Noop then 0
  end
end

def main -> Int64
  s = Svc.new(host: "api.cluster.internal.example", port: 8080, retries: 1)
  assert process_action(Action::Deploy(s)) == 8184
  assert process_action(Action::Scale(s, 4)) == 51
  assert process_action(Action::Noop) == 0
  # Caller's `s` completely untouched
  assert s.port == 8080 && s.retries == 1
  puts "COMBO04_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO04_OK");
}

#[test]
fn combo_05_overaligned_repr_c_in_generic_fixed_array_array_option_result() {
    let out = run_dm_ok(
        "combo_05",
        r#"module Combo05
#[repr(C, align(64))]
struct CacheCell
  val: UInt64
end

struct GenericHolder[T]
  tag: UInt8
  item: T
end

def main -> Int64
  assert Mem.size_of[CacheCell]() == 64_u64
  assert Mem.align_of[CacheCell]() == 64_u64

  # Generic struct wrapping an align(64) struct
  assert Mem.size_of[GenericHolder[CacheCell]]() == 128_u64
  assert Mem.align_of[GenericHolder[CacheCell]]() == 64_u64

  gh = GenericHolder[CacheCell].new(tag: 0xAA_u8, item: CacheCell.new(val: 0x0102030405060708_u64))
  raw_gh = Ffi.bytes_from_ptr(Mem.addr_of(mut gh), 128_u64)
  # Non-repr(C) GenericHolder[CacheCell] reorders `item` (align 64) to offset 0 and `tag` (align 1) to offset 64
  assert raw_gh[0] == 0x08_u8 && raw_gh[7] == 0x01_u8
  assert raw_gh[64] == 0xAA_u8

  # FixedArray of 4 align(64) structs -> 256B, stride 64
  fa: FixedArray[CacheCell, 4] = FixedArray.filled(CacheCell.new(val: 0_u64))
  for i in 0...4
    fa[i] = CacheCell.new(val: (i + 1).to_u64 * 0x11_u64)
  end
  raw_fa = Ffi.bytes_from_ptr(fa.as_ptr, 256_u64)
  assert raw_fa[0] == 0x11_u8 && raw_fa[64] == 0x22_u8 && raw_fa[128] == 0x33_u8 && raw_fa[192] == 0x44_u8

  # Dynamic Array of CacheCell
  arr = Array[CacheCell].new
  arr.push!(CacheCell.new(val: 100_u64))
  arr.push!(CacheCell.new(val: 200_u64))
  assert arr[0].val == 100_u64 && arr[1].val == 200_u64

  # Option & Result holding CacheCell
  opt: Option[CacheCell] = Some(CacheCell.new(val: 333_u64))
  res: Result[CacheCell, UInt8] = Ok(CacheCell.new(val: 444_u64))
  opt_v = opt or return 1
  res_v = res or return 1
  assert opt_v.val == 333_u64
  assert res_v.val == 444_u64
  puts "COMBO05_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO05_OK");
}

#[test]
fn combo_06_repr_c_align16_in_pool_handles_and_view_struct() {
    let out = run_dm_ok(
        "combo_06",
        r#"module Combo06
#[repr(C, align(16))]
struct AlignedNode
  weight: UInt64
  next_idx: Int64
end

view struct FrameSlice
  kind: UInt8
  payload: Bytes
end

def parse_frame(raw: Bytes) -> FrameSlice
  FrameSlice.new(kind: raw[0], payload: raw[1...raw.size])
end

def main -> Int64
  assert Mem.size_of[AlignedNode]() == 16_u64
  assert Mem.align_of[AlignedNode]() == 16_u64

  pool = Pool[AlignedNode].new
  h1 = pool.insert!(AlignedNode.new(weight: 10_u64, next_idx: 1))
  h2 = pool.insert!(AlignedNode.new(weight: 25_u64, next_idx: 2))
  h3 = pool.insert!(AlignedNode.new(weight: 65_u64, next_idx: -1))
  assert pool[h1].weight + pool[h2].weight + pool[h3].weight == 100_u64

  pool.remove!(h2)
  assert !pool.contains?(h2) && pool.contains?(h1) && pool.contains?(h3)

  raw = "\x05DEMANTOID"
  fr = parse_frame(raw.bytes)
  assert fr.kind == 5_u8 && fr.payload == "DEMANTOID"
  puts "COMBO06_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO06_OK");
}

#[test]
fn combo_07_repr_c_simd_int128_half_floats_in_generic_pair() {
    let out = run_dm_ok(
        "combo_07",
        r#"module Combo07
no_alloc

#[repr(C)]
struct SimdPack
  lanes: f32x4
  bytes: u8x16
end

#[repr(C)]
struct WideNum
  h: Float16
  bf: BFloat16
  big: UInt128
end

struct Pair[A, B]
  first: A
  second: B
end

def main -> Int64
  b1 = u8x16.splat(200_u8)
  b2 = u8x16.splat(100_u8)
  sat = saturating do
    b1 + b2
  end
  sp = SimdPack.new(lanes: f32x4.splat(1.5_f32), bytes: sat)
  wn = WideNum.new(h: 2.5_f16, bf: 3.0_bf16, big: (1_u128 << 80) + 42_u128)
  p = Pair[SimdPack, WideNum].new(first: sp, second: wn)

  assert p.first.lanes.sum == 6.0_f32
  assert p.first.bytes[0] == 255_u8 && p.first.bytes[15] == 255_u8
  assert p.second.h.to_f32 == 2.5_f32
  assert p.second.bf.to_f32 == 3.0_f32
  assert (p.second.big & 0xFF_u128).to_u64 == 42_u64
  puts "COMBO07_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO07_OK");
}

#[test]
fn combo_08_closures_capturing_mut_outer_in_custom_enumerable_yield() {
    let out = run_dm_ok(
        "combo_08",
        r#"module Combo08
import std.col.iter

struct WindowSeq
  lo: Int64
  hi: Int64
end

impl Enumerable[Int64] for WindowSeq
  def each
    cur = @lo
    while cur <= @hi
      yield cur
      cur += 1
    end
  end
end

def main -> Int64
  seq = WindowSeq.new(lo: 1, hi: 8)
  factor = 10
  mut_sum = 0
  skipped = 0

  seq.each do |x|
    if x % 2 == 0
      skipped += 1
      next
    end
    break if x > 6
    mut_sum += x * factor
  end
  # Odd numbers <= 6: 1, 3, 5 => (1+3+5)*10 = 90; even skipped before 7: 2, 4, 6 => 3
  assert mut_sum == 90 && skipped == 3

  # Combine outer capture in Enumerable default methods
  offset = 100
  mapped = seq.select { it > 4 }.map { it + offset }
  assert mapped.size == 4_u64 && mapped[0] == 105 && mapped[3] == 108

  words = ["alpha", "be", "gamma"]
  lens = words.map(&:size)
  assert lens[0] == 5_u64 && lens[1] == 2_u64 && lens[2] == 5_u64
  puts "COMBO08_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO08_OK");
}

#[test]
fn combo_09_lazy_iterator_pipeline_zip_enumerate_take_drop_mut_state() {
    let out = run_dm_ok(
        "combo_09",
        r#"module Combo09
import std.col.iter
import std.col.map

struct IndexedPair
  idx: Int64
  a: Int64
  b: Int64
end

def with_indexed_pairs(limit: Int64)
  # Regression #70: DropIter/TakeIter wrapping ZipIter -> .enumerate preserves inner tuple payload
  z = iter.zip_iter(
    iter.range_iter(0, 40).step_by(2),
    iter.range_iter(100, 140).step_by(3),
  )
  d = iter.drop_iter(take z, 2)
  t = iter.take_iter(take d, limit)
  for (idx, pair) in t.enumerate
    (a, b) = pair
    yield IndexedPair.new(idx:, a:, b:)
  end
end

def main -> Int64
  # step_by(2) dropped 2: 4, 6, 8, 10
  # step_by(3) dropped 2: 106, 109, 112, 115
  out_arr = Array[Int64].new
  totals = Map[String, Int64].new
  totals.set!("sum_a", 0)
  totals.set!("sum_b", 0)

  with_indexed_pairs(4) do |item|
    out_arr.push!(item.idx * 1000 + item.a + item.b)
    totals.set!("sum_a", (totals.get("sum_a") ?? 0) + item.a)
    totals.set!("sum_b", (totals.get("sum_b") ?? 0) + item.b)
  end

  assert out_arr.size == 4_u64
  assert out_arr[0] == 110 && out_arr[1] == 1115 && out_arr[2] == 2120 && out_arr[3] == 3125
  assert (totals.get("sum_a") ?? 0) == 28
  assert (totals.get("sum_b") ?? 0) == 442
  puts "COMBO09_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO09_OK");
}

#[test]
fn combo_10_fn_pointers_in_generic_struct_and_adt_dispatch() {
    let out = run_dm_ok(
        "combo_10",
        r#"module Combo10
struct Stage[T]
  transform: Fn(T) -> T
  repeat_n: Int64
end

impl[T] Stage[T]
  def run(init: T) -> T
    cur = init
    for _ in 0...@repeat_n
      cur = @transform(cur)
    end
    cur
  end
end

enum StepOp = Apply(Fn(Int64) -> Int64) | AddConst(Int64) | Reset

def exec_op(op: StepOp, v: Int64) -> Int64
  match op
  when StepOp::Apply(f) then f(v)
  when StepOp::AddConst(k) then v + k
  when StepOp::Reset then 0
  end
end

def main -> Int64
  st = Stage[Int64].new(transform: |x| x * 2 + 1, repeat_n: 3)
  # 1 -> 3 -> 7 -> 15
  assert st.run(1) == 15

  ops = Array[StepOp].new
  ops.push!(StepOp::AddConst(5))
  ops.push!(StepOp::Apply(|x| x * 3))
  ops.push!(StepOp::Apply(|x| x - 2))
  ops.push!(StepOp::AddConst(10))

  acc = 4
  for op in ops
    acc = exec_op(op, acc)
  end
  # ((4 + 5) * 3 - 2) + 10 = 35
  assert acc == 35
  assert exec_op(StepOp::Reset, acc) == 0
  puts "COMBO10_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO10_OK");
}

#[test]
fn combo_11_diamond_imports_shared_types_and_generics() {
    let base_dm = r#"module BaseMod
pub const BASE_SEED: Int64 = 100

pub struct SharedBox[T]
  val: T
end

impl[T] SharedBox[T]
  pub def unwrap_v -> T = @val
end

pub enum Mode = Fast | Safe(Int64)
"#;
    let left_dm = r#"module LeftMod
import base

# Regression #61.2: module-qualified enum variant patterns (`when base.Mode::Fast` / `Safe(k)`)
pub def left_val(m: base.Mode) -> Int64
  b = base.SharedBox[Int64].new(val: base.BASE_SEED)
  match m
  when base.Mode::Fast then b.unwrap_v + 1
  when base.Mode::Safe(k) then b.unwrap_v + k
  end
end
"#;
    let right_dm = r#"module RightMod
import base

pub def right_box(s: String) -> base.SharedBox[String]
  base.SharedBox[String].new(val: s)
end

pub def right_bonus -> Int64 = base.BASE_SEED * 2
"#;
    let main_dm = r#"module MainDiamond
import left
import right
import base

def main -> Int64
  a = left.left_val(base.Mode::Fast)
  b = left.left_val(base.Mode::Safe(23))
  rb = right.right_box("diamond_ok")
  assert a == 101 && b == 123
  assert rb.unwrap_v == "diamond_ok"
  assert right.right_bonus == 200
  puts "COMBO11_OK"
  0
end
"#;
    let out = run_dm_files_ok(
        "combo_11",
        &[
            ("base.dm", base_dm),
            ("left.dm", left_dm),
            ("right.dm", right_dm),
            ("main.dm", main_dm),
        ],
        "main.dm",
        &[],
    );
    assert_eq!(out.trim(), "COMBO11_OK");
}

#[test]
fn combo_12_module_qualified_generics_enums_and_traits() {
    let types_dm = r#"module ModTypes
pub struct Entry
  id: Int64
  name: String
end

pub enum State = Ready | Running(Int64) | Done

pub struct Pair[A, B]
  first: A
  second: B
end

pub trait Measurable
  def measure -> Int64
end

impl Measurable for Entry
  pub def measure -> Int64 = @id + @name.size.to_i64
end
"#;
    let main_dm = r#"module MainQual
import mod_types

def main -> Int64
  arr = Array[mod_types.Entry].new
  arr.push!(mod_types.Entry.new(id: 10, name: "alpha"))
  arr.push!(mod_types.Entry.new(id: 20, name: "beta"))
  assert arr[0].measure == 15 && arr[1].measure == 24

  # Regression #61.2 & #61.3: module-qualified multi-arg generic ctor + module-qualified enum patterns
  p = mod_types.Pair[mod_types.Entry, mod_types.State].new(
    first: arr[0],
    second: mod_types.State::Running(7),
  )
  bonus = match p.second
  when mod_types.State::Ready then 0
  when mod_types.State::Running(n) then n * 10
  when mod_types.State::Done then 1
  end
  assert p.first.id + bonus == 80
  puts "COMBO12_OK"
  0
end
"#;
    let out = run_dm_files_ok(
        "combo_12",
        &[("mod_types.dm", types_dm), ("main.dm", main_dm)],
        "main.dm",
        &[],
    );
    assert_eq!(out.trim(), "COMBO12_OK");
}

#[test]
fn combo_13_extend_methods_across_modules_with_std_units() {
    let ext_dm = r#"module NumExt
extend Int64
  pub def doubled -> Int64 = self * 2
  pub def plus_ten -> Int64 = self + 10
end
"#;
    let main_dm = r#"module MainExt
import num_ext
import std.core.mem
import std.os.time

def sum_doubled(n: Int64) -> Int64
  acc = 0
  for i in 1..n
    acc += i.doubled
  end
  acc
end

def main -> Int64
  assert 5.doubled.plus_ten == 20
  assert sum_doubled(5) == 30
  assert 2.kb == 2048
  assert 3.seconds.as_ms == 3000
  puts "COMBO13_OK"
  0
end
"#;
    let out = run_dm_files_ok(
        "combo_13",
        &[("num_ext.dm", ext_dm), ("main.dm", main_dm)],
        "main.dm",
        &[],
    );
    assert_eq!(out.trim(), "COMBO13_OK");
}

#[test]
fn combo_14_cfg_dispatch_cpu_multiversion_and_verified_total_def() {
    let out = verify_and_run_ok(
        "combo_14",
        r#"module Combo14

#[cfg(not(test))]
const PROD_FACTOR: Int64 = 3

#[cfg(target_arch = "x86_64")]
def arch_tag -> Int64 = 64

#[cfg(not(target_arch = "x86_64"))]
def arch_tag -> Int64 = 32

verified total def safe_scale(x: Int64) -> res: Int64
  requires 0 <= x <= 1000
  ensures  res == x * 3 && 0 <= res <= 3000
  x * PROD_FACTOR
end

#[multiversion("x86_64:avx2", "x86_64:sse4.2")]
def mix_u8(a: UInt8, b: UInt8) -> UInt8
  saturating do
    a + b
  end
end

def dispatch_sum(a: Int64, b: Int64) -> Int64
  dispatch cpu
    when x86_64("sse4.2")
      a + b + 1
    when aarch64("neon")
      a + b + 2
    else
      a + b + 1
  end
end

def main -> Int64
  assert arch_tag == 64
  assert safe_scale(200) == 600
  assert mix_u8(200_u8, 100_u8) == 255_u8
  assert dispatch_sum(10, 20) == 31
  puts "COMBO14_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(out.trim(), "COMBO14_OK");
}

#[test]
fn combo_15_traits_via_delegation_drop_and_generic_monomorph() {
    let out = run_dm_ok(
        "combo_15",
        r##"module Combo15
trait Stampable
  def stamp -> String
  def tick!
end

struct Stamp
  owner: String
  rev: Int64
end

impl Stampable for Stamp
  def stamp -> String = "#{@owner}:#{@rev}"
  def tick!
    @rev += 1
  end
end

struct Job
  id: Int64
  meta: Stamp
end

impl Stampable for Job via @meta

impl Drop for Job
  def drop!
    puts "drop_job:#{@id}:#{@meta.rev}"
  end
end

def touch_twice![T](mut item: T) -> Int64
  0
end

def run_jobs
  j1 = Job.new(id: 1, meta: Stamp.new(owner: "ops", rev: 0))
  j1.tick!
  j1.tick!
  assert j1.stamp == "ops:2"
  _ = touch_twice!(mut j1)
  puts "job_done:#{j1.stamp}"
end

def main -> Int64
  run_jobs
  puts "COMBO15_OK"
  0
end
"##,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines, vec!["job_done:ops:2", "drop_job:1:2", "COMBO15_OK"]);
}

#[test]
fn combo_16_recursive_pool_ast_with_drop_defer_and_result() {
    let out = run_dm_ok(
        "combo_16",
        r#"module Combo16
enum EvalErr = DivZero

enum Expr = Num(Int64) | Add(Handle[Expr], Handle[Expr]) | Div(Handle[Expr], Handle[Expr])

struct TraceGuard
  name: String
end

impl Drop for TraceGuard
  def drop!
    puts "drop:#{@name}"
  end
end

def eval_expr(pool: Pool[Expr], h: Handle[Expr]) -> Result[Int64, EvalErr]
  match pool[h]
  when Expr::Num(n) then Ok(n)
  when Expr::Add(a, b)
    va = try eval_expr(pool, a)
    vb = try eval_expr(pool, b)
    Ok(va + vb)
  when Expr::Div(a, b)
    va = try eval_expr(pool, a)
    vb = try eval_expr(pool, b)
    return Err(EvalErr::DivZero) if vb == 0
    Ok(va / vb)
  end
end

def run_eval(denom: Int64) -> Result[Int64, EvalErr]
  _tg = TraceGuard.new(name: "eval")
  defer { puts "defer:eval" }
  pool = Pool[Expr].new
  n20 = pool.insert!(Expr::Num(20))
  n10 = pool.insert!(Expr::Num(10))
  sum = pool.insert!(Expr::Add(n20, n10))
  nd = pool.insert!(Expr::Num(denom))
  root = pool.insert!(Expr::Div(sum, nd))
  v = try eval_expr(pool, root)
  Ok(v)
end

def main -> Int64
  r1 = run_eval(5)
  assert r1.ok? && r1.unwrap_or(0) == 6
  r2 = run_eval(0)
  assert r2.err?
  puts "COMBO16_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "defer:eval",
            "drop:eval",
            "defer:eval",
            "drop:eval",
            "COMBO16_OK",
        ]
    );
}

#[test]
fn combo_17_region_arena_view_struct_and_for_loop_parser() {
    let out = run_dm_ok(
        "combo_17",
        r#"module Combo17
view struct SliceFrame
  tag: UInt8
  body: Bytes
end

def try_frame(raw: Bytes) -> Option[SliceFrame]
  return None if raw.size < 2_u64
  Some(SliceFrame.new(tag: raw[0], body: raw[1...raw.size]))
end

def main -> Int64
  total_len: UInt64 = 0_u64
  region do |arena|
    inputs = ["\x01alpha", "", "\x02beta", "\x03gamma"]
    for s in inputs
      fr = try_frame(s.bytes) or next
      copied = arena.alloc_string(fr.body)
      total_len += copied.size
    end
    assert arena.used > 0_u64
  end
  # len("alpha")=5 + len("beta")=4 + len("gamma")=5 = 14
  assert total_len == 14_u64
  puts "COMBO17_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO17_OK");
}

#[test]
fn combo_18_option_narrowing_coalesce_with_drop_and_early_return() {
    let out = run_dm_ok(
        "combo_18",
        r#"module Combo18
struct Token
  id: Int64
  label: String
end

impl Drop for Token
  def drop!
    puts "drop:#{@id}"
  end
end

def inspect_opt(opt: Option[Token]) -> Int64
  return -1 if opt == nil
  opt.id * 10 + opt.label.size.to_i64
end

def branch_opt(opt: Option[Token]) -> Int64
  if opt != nil
    opt.id + 100
  else
    0
  end
end

def main -> Int64
  t1: Option[Token] = Some(Token.new(id: 5, label: "long_heap_label_exceeding_sso"))
  t2: Option[Token] = None
  assert inspect_opt(t1) == 79
  assert inspect_opt(t2) == -1
  assert branch_opt(t1) == 105
  assert branch_opt(t2) == 0

  fallback_id = t2?.id ?? 42
  assert fallback_id == 42
  puts "COMBO18_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    // t1 drops ONCE at end of main after COMBO18_OK
    assert_eq!(lines, vec!["COMBO18_OK", "drop:5"]);
}

#[test]
fn combo_19_parallel_swap_array_spread_map_struct_destructure_pipeline() {
    let out = run_dm_ok(
        "combo_19",
        r#"module Combo19
import std.col.map

struct Endpoint
  host: String
  port: Int64
end

def inc(x: Int64) -> Int64 = x + 1
def dbl(x: Int64) -> Int64 = x * 2

def main -> Int64
  left = [1, 2]
  right = [4, 5]
  merged = [...left, 3, ...right]
  merged[0], merged[4] = merged[4], merged[0]
  assert merged[0] == 5 && merged[2] == 3 && merged[4] == 1

  m = { "a" => 10, "b" => 20, "c" => 30 }
  msum = 0
  for (k, v) in m
    assert k.size == 1_u64
    msum += v |> inc |> dbl
  end
  # (11*2) + (21*2) + (31*2) = 22 + 42 + 62 = 126
  assert msum == 126

  ep = Endpoint.new(host: "svc.local", port: 9000)
  { host, port } = ep
  assert host == "svc.local" && (port |> inc) == 9001
  puts "COMBO19_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO19_OK");
}

#[test]
fn combo_20_generic_impl_returning_result_option_with_try_and_defer() {
    let out = run_dm_ok(
        "combo_20",
        r#"module Combo20
struct Store[T]
  has_item: Bool
  item: T
  locked: Bool
end

impl[T] Store[T]
  def fetch -> Result[Option[T], StrView]
    return Err("locked") if @locked
    if @has_item
      Ok(Some(@item))
    else
      Ok(None)
    end
  end
end

def read_or_default(st: Store[Int64]) -> Result[Int64, StrView]
  defer { puts "defer:read" }
  opt = try st.fetch
  val = opt or do
    999
  end
  Ok(val)
end

def main -> Int64
  s1 = Store[Int64].new(has_item: true, item: 42, locked: false)
  s2 = Store[Int64].new(has_item: false, item: 0, locked: false)
  s3 = Store[Int64].new(has_item: true, item: 7, locked: true)

  assert read_or_default(s1).unwrap_or(0) == 42
  assert read_or_default(s2).unwrap_or(0) == 999
  assert read_or_default(s3).err?
  puts "COMBO20_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec!["defer:read", "defer:read", "defer:read", "COMBO20_OK"]
    );
}

#[test]
fn combo_21_task_scope_parallel_with_generics_drop_and_loops() {
    let out = run_dm_ok(
        "combo_21",
        r#"module Combo21
struct Pair[A, B]
  first: A
  second: B
end

struct WorkerGuard
  id: Int64
end

impl Drop for WorkerGuard
  def drop!
    # deterministic cleanup inside worker thread
    _ = @id
  end
end

def compute_chunk(base: Int64, len: Int64) -> Int64
  _g = WorkerGuard.new(id: base)
  p = Pair[Int64, Int64].new(first: base, second: len)
  sum = 0
  for i in p.first...(p.first + p.second)
    sum += i
  end
  sum
end

def main -> Int64
  total = 0
  task_scope do |s|
    handles = Array[TaskHandle[Int64]].new
    for k in 0...4
      base = k * 10
      handles.push!(s.spawn { compute_chunk(base, 10) })
    end
    for h in handles
      total += h.join
    end
  end
  # Sum of 0..39 = 39 * 40 / 2 = 780
  assert total == 780
  puts "COMBO21_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO21_OK");
}

#[test]
fn combo_22_mvs_partial_borrows_uses_with_struct_invariant_and_verify() {
    let out = verify_and_run_ok(
        "combo_22",
        r#"module Combo22
struct BoundedMeter
  val: Int64
  cap: Int64
  invariant 0 <= @val && @val <= @cap && @cap <= 10_000
end

impl BoundedMeter
  verified total def add!(uses(mut @val, @cap), delta: Int64)
    requires 0 <= delta && @val + delta <= @cap
    ensures  @val == old(@val) + delta
    @val += delta
  end

  verified total def remaining(uses(@val, @cap)) -> res: Int64
    ensures res == @cap - @val && 0 <= res <= @cap
    @cap - @val
  end
end

def main -> Int64
  m = BoundedMeter.new(val: 10, cap: 100)
  m.add!(25)
  m.add!(15)
  assert m.val == 50 && m.remaining == 50
  puts "COMBO22_OK"
  0
end
"#,
        "-O2",
    );
    assert_eq!(out.trim(), "COMBO22_OK");
}

#[test]
fn combo_23_no_alloc_full_stack_repr_c_simd_fixed_array_view_struct() {
    let out = run_dm_ok(
        "combo_23",
        r#"module Combo23
no_alloc

#[repr(C, align(16))]
struct SimdState
  vec: u8x16
  tags: FixedArray[UInt8, 4]
end

view struct Pkt
  hdr: UInt8
  data: Bytes
end

enum OpKind = Add(UInt8) | Sub(UInt8) | Zero

def apply_op(v: u8x16, op: OpKind) -> u8x16
  match op
  when OpKind::Add(k)
    saturating do
      v + u8x16.splat(k)
    end
  when OpKind::Sub(k)
    saturating do
      v - u8x16.splat(k)
    end
  when OpKind::Zero then u8x16.splat(0_u8)
  end
end

def main -> Int64
  assert Mem.align_of[SimdState]() == 16_u64
  st = SimdState.new(vec: u8x16.splat(240_u8), tags: FixedArray.filled(1_u8))
  v2 = apply_op(st.vec, OpKind::Add(50_u8))
  assert v2[0] == 255_u8 && v2[15] == 255_u8

  v3 = apply_op(v2, OpKind::Sub(250_u8))
  assert v3[0] == 5_u8

  # mask.ones over SIMD match bitmask
  mask = (v3 == 5_u8).bitmask.to_u64
  bit_cnt = 0
  for _b in mask.ones
    bit_cnt += 1
  end
  assert bit_cnt == 16

  raw = "\x09ABCD"
  p = Pkt.new(hdr: raw.bytes[0], data: raw.bytes[1...5])
  assert p.hdr == 9_u8 && p.data == "ABCD"
  puts "COMBO23_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO23_OK");
}

#[test]
fn combo_24_nested_loops_match_or_control_drop_and_reassign() {
    let out = run_dm_ok(
        "combo_24",
        r#"module Combo24
struct D
  id: Int64
end

impl Drop for D
  def drop!
    puts "drop:#{@id}"
  end
end

def run_loop -> Int64
  cur = D.new(id: 0)
  sum = 0
  for i in 1..4
    cur = D.new(id: i * 10)
    match i
    when 2 then next
    when 4 then break
    when k then sum += k + cur.id
    end
  end
  sum
end

def main -> Int64
  s = run_loop
  # i=1: 1+10=11; i=2: next; i=3: 3+30=33; i=4: break => 44
  assert s == 44
  puts "COMBO24_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines,
        vec![
            "drop:0",
            "drop:10",
            "drop:20",
            "drop:30",
            "drop:40",
            "COMBO24_OK",
        ]
    );
}

#[test]
fn combo_25_mutual_recursion_with_payload_adt_and_memo_array() {
    let out = run_dm_ok(
        "combo_25",
        r#"module Combo25
enum Step = GoA(Int64) | GoB(Int64) | Halt(Int64)

def eval_a(s: Step, mut trace: Array[Int64]) -> Int64
  defer { trace.push!(-1) }
  match s
  when Step::Halt(v) then v
  when Step::GoA(n)
    trace.push!(n)
    return 0 if n <= 0
    eval_b(Step::GoB(n - 1), mut trace) + n
  when Step::GoB(n) then eval_b(Step::GoB(n), mut trace)
  end
end

def eval_b(s: Step, mut trace: Array[Int64]) -> Int64
  match s
  when Step::Halt(v) then v
  when Step::GoB(n)
    trace.push!(n * 10)
    return 1 if n <= 0
    eval_a(Step::GoA(n - 1), mut trace) + n * 2
  when Step::GoA(n) then eval_a(Step::GoA(n), mut trace)
  end
end

def main -> Int64
  tr = Array[Int64].new
  # GoA(4) -> +4 + GoB(3) -> +6 + GoA(2) -> +2 + GoB(1) -> +2 + GoA(0) -> 0 => 14
  res = eval_a(Step::GoA(4), mut tr)
  assert res == 14
  # 3 calls to eval_a each push -1 on defer, plus 5 trace entries = 8 entries
  assert tr.size == 8_u64
  puts "COMBO25_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO25_OK");
}

#[test]
fn combo_26_tco_accumulator_with_generics_and_match_ranges() {
    let td = TempWorkDir::new("combo_26");
    let src = r#"module Combo26
def identity[T](x: T) -> T = x

#[target_feature("sse2")]
pub def range_fold(n: Int64, acc: Int64) -> Int64
  if n <= 0
    acc
  else
    delta = match n % 10
    when 0..3 then 1
    when 4..=6 then 2
    when 7...10 then 3
    when _ then 0
    end
    range_fold(n - 1, acc + delta)
  end
end

def main -> Int64
  # Each block of 10 numbers contributes: 0->1, 1->1, 2->1, 3->1, 4->2, 5->2, 6->2, 7->3, 8->3, 9->3 = 19
  # For n=100_000 (10_000 blocks of 10): 190_000
  r = identity(range_fold(100_000, 0))
  assert r == 190_000
  assert range_fold(10, 0) == 19
  puts "COMBO26_OK"
  0
end
"#;
    let main_dm = td.write("main.dm", src);
    let unopt_ll = td.path("unopt.ll");
    let bin = td.path("app_bin");
    let bld = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "build",
            "-O2",
            main_dm.to_str().unwrap(),
            "--emit-llvm-unopt",
            unopt_ll.to_str().unwrap(),
            "-o",
            bin.to_str().unwrap(),
        ])
        .output()
        .expect("dm build combo_26");
    assert!(
        bld.status.success(),
        "combo_26 build failed:\n{}",
        String::from_utf8_lossy(&bld.stderr)
    );
    let ir = fs::read_to_string(&unopt_ll).unwrap();
    assert!(
        ir.contains("tail call fastcc i64 @dm_fn_range_fold("),
        "expected tail call fastcc in combo_26 unopt IR"
    );
    let run = Command::new(&bin).output().expect("run combo_26");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "COMBO26_OK");
}

#[test]
fn combo_27_c_ffi_repr_c_and_raii_drop_wrapper() {
    let c_src = r#"
#include <stdint.h>

typedef struct {
    int64_t total;
    int64_t ops;
} CAcc;

void c_acc_add(CAcc *a, int64_t v) {
    a->total += v;
    a->ops += 1;
}

int64_t c_acc_apply_cb(CAcc *a, int64_t (*cb)(int64_t), int64_t x) {
    int64_t y = cb(x);
    a->total += y;
    a->ops += 1;
    return y;
}
"#;
    let dm_src = r#"module Combo27

#[repr(C)]
struct CAcc
  total: Int64
  ops: Int64
end

extern_spec("c_acc")
  def c_acc_add(mut a: CAcc, v: Int64) as "c_acc_add"
  def c_acc_apply_cb(mut a: CAcc, cb: RawPtr, x: Int64) -> Int64 as "c_acc_apply_cb"
end

struct AccGuard
  acc: CAcc
end

impl Drop for AccGuard
  def drop!
    puts "drop_acc:#{@acc.total}:#{@acc.ops}"
  end
end

def triple(x: Int64) -> Int64 = x * 3

def run_ffi
  g = AccGuard.new(acc: CAcc.new(total: 0, ops: 0))
  defer { puts "defer_ffi" }
  trusted(reason: "C FFI struct + callback roundtrip") do
    c_acc.c_acc_add(mut g.acc, 10)
    y = c_acc.c_acc_apply_cb(mut g.acc, triple, 7)
    assert y == 21
  end
  assert g.acc.total == 31 && g.acc.ops == 2
end

def main -> Int64
  run_ffi
  puts "COMBO27_OK"
  0
end
"#;
    let td = TempWorkDir::new("combo_27");
    let c_path = td.write("c_acc.c", c_src);
    let dm_path = td.write("main.dm", dm_src);
    let out = Command::new(dm_bin())
        .current_dir(repo_root())
        .args([
            "run",
            "--c-src",
            c_path.to_str().unwrap(),
            dm_path.to_str().unwrap(),
        ])
        .output()
        .expect("run combo_27");
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "combo_27 failed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines, vec!["defer_ffi", "drop_acc:31:2", "COMBO27_OK"]);
}

#[test]
fn combo_28_multi_module_verified_contracts_call_requires() {
    let math_dm = r#"module MathCore
pub verified total def clamp_pct(x: Int64) -> res: Int64
  requires 0 <= x <= 100
  ensures  0 <= res <= 100 && res == x
  x
end

pub verified total def half_bounded(x: Int64) -> res: Int64
  requires 0 <= x <= 200
  ensures  0 <= res <= 100 && res * 2 <= x
  x / 2
end
"#;
    let main_dm = r#"module MainVerifiedMulti
import math_core

verified total def normalize_score(raw: Int64) -> res: Int64
  requires 0 <= raw <= 200
  ensures  0 <= res <= 100
  h = math_core.half_bounded(raw)
  math_core.clamp_pct(h)
end

def main -> Int64
  assert normalize_score(0) == 0
  assert normalize_score(150) == 75
  assert normalize_score(200) == 100
  puts "COMBO28_OK"
  0
end
"#;
    let td = TempWorkDir::new("combo_28");
    td.write("math_core.dm", math_dm);
    let main_path = td.write("main.dm", main_dm);

    let ver = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["verify", main_path.to_str().unwrap()])
        .output()
        .expect("dm verify combo_28");
    let v_out = String::from_utf8_lossy(&ver.stdout);
    assert!(
        ver.status.success() && v_out.contains("verifier=PASS"),
        "dm verify failed:\n{v_out}\n{}",
        String::from_utf8_lossy(&ver.stderr)
    );

    let run = Command::new(dm_bin())
        .current_dir(repo_root())
        .args(["run", "--verified", main_path.to_str().unwrap()])
        .output()
        .expect("dm run --verified combo_28");
    assert!(
        run.status.success(),
        "dm run --verified failed:\n{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "COMBO28_OK");
}

#[test]
fn combo_29_collections_deque_set_map_algo_array_chunks_windows() {
    let out = run_dm_ok(
        "combo_29",
        r#"module Combo29
import std.col.deque
import std.col.set
import std.col.map
import std.col.array
import std.col.algo

def main -> Int64
  dq = Deque[Int64].new
  dq.push_back!(30)
  dq.push_front!(10)
  dq.push_back!(20)
  dq.push_back!(40)

  nums = Array[Int64].new
  for x in dq
    nums.push!(x)
  end
  algo.sort!(mut nums)
  assert nums[0] == 10 && nums[1] == 20 && nums[2] == 30 && nums[3] == 40

  chunks = array.chunks(nums, 2)
  flat = array.flatten(chunks)
  assert flat.size == 4_u64 && flat[3] == 40

  wins = array.windows(flat, 2)
  s = Set[Int64].new
  for w in wins
    s.add!(w[0] + w[1])
  end
  # 30, 50, 70 => sum = 150
  set_sum = 0
  for v in s
    set_sum += v
  end
  assert set_sum == 150

  tallied = map.tally([1, 2, 1, 3, 1, 2])
  assert (tallied.get(1) ?? 0) == 3 && (tallied.get(2) ?? 0) == 2 && (tallied.get(3) ?? 0) == 1
  puts "COMBO29_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO29_OK");
}

#[test]
fn combo_30_interpolation_raw_strings_utf8_char_match_and_stringbuf() {
    let out = run_dm_ok(
        "combo_30",
        r##"module Combo30
def classify_char(c: Char) -> StrView
  match c
  when 'é' then "accent"
  when '😀' then "emoji"
  when 'A'..'Z' then "upper"
  when _ then "other"
  end
end

def main -> Int64
  big: Int128 = 123456789012345678901234_i128
  flag = true
  interp = "v=#{flag ? 10 : 20},big=#{big},raw=#{r"a\nb#{x}"}"
  assert interp == "v=10,big=123456789012345678901234,raw=a\\nb\#{x}"

  raw2 = r#"quote="ok""#
  assert raw2.size == 10_u64

  assert classify_char('é') == "accent"
  assert classify_char('😀') == "emoji"
  assert classify_char('M') == "upper"

  mut sb = String.new
  sb.push!("café-")
  sb.push!(raw2)
  assert sb.index_of('é') == 3
  puts "COMBO30_OK"
  0
end
"##,
    );
    assert_eq!(out.trim(), "COMBO30_OK");
}

#[test]
fn combo_31_default_params_named_punning_and_with_update_chain() {
    let out = run_dm_ok(
        "combo_31",
        r#"module Combo31
struct ReqCfg
  host: String
  port: Int64
  timeout_ms: Int64
  tls: Bool
end

def build_cfg(host: StrView, port: Int64 = 80, timeout_ms: Int64 = 1000, tls: Bool = false) -> ReqCfg
  h = host.to_string
  ReqCfg.new(host: h, port:, timeout_ms:, tls:)
end

def main -> Int64
  c1 = build_cfg("a.local")
  c2 = build_cfg("b.local", tls: true, port: 443)
  c3 = c1 with { port: 8080 } with { timeout_ms: 5000, tls: true }

  assert c1.port == 80 && c1.timeout_ms == 1000 && !c1.tls
  assert c2.host == "b.local" && c2.port == 443 && c2.timeout_ms == 1000 && c2.tls
  assert c3.host == "a.local" && c3.port == 8080 && c3.timeout_ms == 5000 && c3.tls
  puts "COMBO31_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO31_OK");
}

#[test]
fn combo_32_composite_drop_across_fixed_array_option_enum_and_generic_box() {
    let out = run_dm_ok(
        "combo_32",
        r#"module Combo32
struct Tag
  id: Int64
end

impl Drop for Tag
  def drop!
    puts "tag:#{@id}"
  end
end

struct BoxDrop[T]
  val: T
end

impl[T] Drop for BoxDrop[T]
  def drop!
    puts "box_drop"
  end
end

enum WrapEnum = Held(Tag) | Empty

struct SuperBundle
  opt: Option[Tag]
  en: WrapEnum
  boxed: BoxDrop[Tag]
end

def run_bundle
  _b = SuperBundle.new(
    opt: Some(Tag.new(id: 1)),
    en: WrapEnum::Held(Tag.new(id: 2)),
    boxed: BoxDrop[Tag].new(val: Tag.new(id: 3)),
  )
  puts "live"
end

def main -> Int64
  run_bundle
  puts "COMBO32_OK"
  0
end
"#,
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "live");
    assert!(lines.contains(&"tag:1"), "missing opt drop: {lines:?}");
    assert!(lines.contains(&"tag:2"), "missing enum drop: {lines:?}");
    assert!(lines.contains(&"box_drop"), "missing generic box drop: {lines:?}");
    assert_eq!(*lines.last().unwrap(), "COMBO32_OK");
}

#[test]
fn combo_33_simd_bitmask_ones_dispatch_cpu_and_crc32c_pipeline() {
    let out = run_dm_ok(
        "combo_33",
        r#"module Combo33
import std.core.checksum

def count_matches_simd(data: Bytes, needle: UInt8) -> Int64
  target = u8x16.splat(needle)
  total = 0
  i: UInt64 = 0_u64
  while i + 16_u64 <= data.size
    chunk = u8x16.load(data[i...(i + 16_u64)].as_ptr)
    mask = (chunk == target).bitmask.to_u64
    for _bit in mask.ones
      total += 1
    end
    i += 16_u64
  end
  total
end

def main -> Int64
  sample = "a,b,c,d,e,f,g,h,1,2,3,4,5,6,7,8,"
  # 16 commas across 32 bytes
  assert count_matches_simd(sample.bytes, 44_u8) == 16
  # Castagnoli CRC32C standard test vector "123456789" == 0xE3069283
  c = checksum.crc32c("123456789".bytes)
  assert c == 0xE3069283_u32
  puts "COMBO33_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO33_OK");
}

#[test]
fn combo_34_qualified_result_option_match_try_and_std_test() {
    let out = run_dm_ok(
        "combo_34",
        r#"module Combo34
import std.test

struct Holder[T]
  inner: T
end

def step(x: Int64) -> Result[Int64, StrView]
  return Result::Err("neg") if x < 0
  Result::Ok(x * 2)
end

def chain(x: Int64) -> Result[Option[Int64], StrView]
  v = try step(x)
  if v == 0
    Result::Ok(Option::None)
  else
    Result::Ok(Option::Some(v + 1))
  end
end

def main -> Int64
  r1 = chain(5)
  opt1 = test.ok!(r1)
  test.eq!(test.some!(opt1), 11)

  r2 = chain(0)
  test.none!(test.ok!(r2))

  r3 = chain(-3)
  test.err!(r3)

  h = Holder[Result[Int64, StrView]].new(inner: Result::Ok(99))
  test.eq!(h.inner.unwrap_or(0), 99)
  puts "COMBO34_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO34_OK");
}

#[test]
fn combo_35_nested_yield_blocks_with_outer_mut_and_fn_table() {
    let out = run_dm_ok(
        "combo_35",
        r#"module Combo35
def each_row(rows: Int64)
  r = 0
  while r < rows
    yield r
    r += 1
  end
end

def each_col(cols: Int64)
  c = 0
  while c < cols
    yield c
    c += 1
  end
end

def main -> Int64
  ops: Array[Fn(Int64, Int64) -> Int64] = [
    |a, b| a + b,
    |a, b| a * b,
  ]
  total = 0
  each_row(4) do |r|
    next if r == 1
    each_col(4) do |c|
      break if c == 3
      op = ops[(r + c) % 2]
      total += op(r + 1, c + 1)
    end
  end
  # r in {0, 2, 3}, c in {0, 1, 2}:
  # r=0: (0+0)%2=0 -> 1+1=2; (0+1)%2=1 -> 1*2=2; (0+2)%2=0 -> 1+3=4 => 8
  # r=2: (2+0)%2=0 -> 3+1=4; (2+1)%2=1 -> 3*2=6; (2+2)%2=0 -> 3+3=6 => 16
  # r=3: (3+0)%2=1 -> 4*1=4; (3+1)%2=0 -> 4+2=6; (3+2)%2=1 -> 4*3=12 => 22
  # Total = 46
  assert total == 46
  puts "COMBO35_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO35_OK");
}

#[test]
fn combo_36_diamond_import_private_symbol_isolation() {
    let base_dm = r#"module DBase
pub def base_val -> Int64 = 10
"#;
    let b_dm = r#"module ModB
import d_base
def secret_helper(x: Int64) -> Int64 = x + 100
pub def run_b -> Int64 = secret_helper(d_base.base_val)
"#;
    let c_dm = r#"module ModC
import d_base
def secret_helper(x: Int64) -> Int64 = x + 200
pub def run_c -> Int64 = secret_helper(d_base.base_val)
"#;
    let main_dm = r#"module MainIso
import mod_b
import mod_c

def secret_helper(x: Int64) -> Int64 = x + 300

def main -> Int64
  assert mod_b.run_b == 110
  assert mod_c.run_c == 210
  assert secret_helper(10) == 310
  puts "COMBO36_OK"
  0
end
"#;
    let out = run_dm_files_ok(
        "combo_36",
        &[
            ("d_base.dm", base_dm),
            ("mod_b.dm", b_dm),
            ("mod_c.dm", c_dm),
            ("main.dm", main_dm),
        ],
        "main.dm",
        &[],
    );
    assert_eq!(out.trim(), "COMBO36_OK");
}

#[test]
fn combo_37_verified_struct_invariant_while_forall_checked_arith_and_old_match() {
    let src = r#"module Combo37
struct SlotPool
  used: FixedArray[Bool, 4]
  free_count: Int64
  invariant 0 <= @free_count && @free_count <= 4
end

impl SlotPool
  verified total def alloc_first! -> res: Option[Int64]
    ensures match res
            when Some(idx) then 0 <= idx && idx < 4 && @free_count == old(@free_count) - 1
            when None then @free_count == old(@free_count)
            end
    if @free_count == 0
      return None
    end
    i = 0
    while i < 4
      invariant 0 <= i && i <= 4
      invariant @free_count == old(@free_count)
      decreases 4 - i
      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return Some(i)
      end
      i += 1
    end
    None
  end
end

verified total def safe_add_u64(a: UInt64, b: UInt64) -> res: Option[UInt64]
  a.checked_add(b)
end

def main -> Int64
  p = SlotPool.new(used: FixedArray.filled(false), free_count: 4)
  s0 = p.alloc_first!
  s1 = p.alloc_first!
  assert (s0 ?? -1) == 0 && (s1 ?? -1) == 1 && p.free_count == 2
  assert (safe_add_u64(10_u64, 20_u64) ?? 0_u64) == 30_u64
  assert safe_add_u64(UInt64::MAX, 1_u64).none?
  puts "COMBO37_OK"
  0
end
"#;
    let out_o1 = verify_and_run_ok("combo_37_o1", src, "-O1");
    assert_eq!(out_o1.trim(), "COMBO37_OK");
    let out_o2 = verify_and_run_ok("combo_37_o2", src, "-O2");
    assert_eq!(out_o2.trim(), "COMBO37_OK");
}

#[test]
fn combo_38_json_gzip_crypto_end_to_end_pipeline() {
    let out = run_dm_ok(
        "combo_38",
        r#"module Combo38
import std.data.value
import std.data.json
import std.io.compress
import std.crypto

def main -> Int64
  raw_json = "{\"service\":\"demantoid\",\"version\":2,\"ok\":true}"
  # 1. Parse JSON into ValueArena
  arena = json.parse(raw_json) or return 1
  root = arena.root
  svc_node = arena.object_get(root, "service") or return 1
  assert (arena.as_str(svc_node) ?? "") == "demantoid"
  ver_node = arena.object_get(root, "version") or return 1
  assert (arena.as_int(ver_node) ?? 0) == 2

  # 2. Compress with Gzip + authenticate with HMAC-SHA256 & BLAKE2s
  raw_arr = Array[UInt8].new
  for b in raw_json.bytes
    raw_arr.push!(b)
  end
  gz = compress.gzip_compress(raw_arr)
  assert gz.size > 0_u64
  gz_view = Ffi.bytes_from_ptr(gz.as_ptr, gz.size)
  key = "super_secret_hmac_key"
  mac1 = crypto.hmac_sha256_hex(key.bytes, gz_view)
  b2 = crypto.blake2s_hex("abc".bytes)
  assert b2 == "508c5e8c327c14e2e1a72ba34eeb452f37458b209ed63a294d999b4c86675982"

  # 3. Decompress and verify MAC + JSON roundtrip
  mac2 = crypto.hmac_sha256_hex(key.bytes, gz_view)
  assert crypto.ct_eq?(mac1.bytes, mac2.bytes)
  dec_arr = compress.gzip_decompress(gz, 65536) or return 1
  dec_str = Ffi.string_from_ptr(dec_arr.as_ptr, dec_arr.size)
  assert dec_str == raw_json

  arena2 = json.parse(dec_str) or return 1
  ok_node = arena2.object_get(arena2.root, "ok") or return 1
  assert (arena2.as_bool(ok_node) ?? false)
  puts "COMBO38_OK"
  0
end
"#,
    );
    assert_eq!(out.trim(), "COMBO38_OK");
}

// ============================================================================
// PART B: DETERMINISTIC ADVERSARIAL FUZZ / CRASH-RESISTANCE / NO-ICE (38 TESTS)
// ============================================================================

#[test]
fn fuzz_39_prefix_truncations_of_real_programs() {
    let root = repo_root();
    let files = [
        "programs/01_hello_ruby_style.dm",
        "programs/02_verified_bank_and_math.dm",
        "programs/03_traits_and_delegation.dm",
        "programs/06_lowlevel_ringbuf_packet.dm",
        "programs/18_generics_option_result.dm",
    ];
    let mut tested = 0usize;
    for rel in files {
        let src = fs::read_to_string(root.join(rel)).expect("read sample program");
        let char_offsets: Vec<usize> = src.char_indices().map(|(i, _)| i).collect();
        let step = (char_offsets.len() / 120).max(1);
        for &byte_idx in char_offsets.iter().step_by(step) {
            fuzz_frontend_no_panic(&src[..byte_idx]);
            tested += 1;
        }
        fuzz_frontend_no_panic(&src);
    }
    assert!(tested >= 300, "expected >= 300 prefix truncations tested, got {tested}");
}

#[test]
fn fuzz_40_prefix_truncations_of_std_modules() {
    let root = repo_root();
    let files = [
        "std/prelude.dm",
        "std/core/bits.dm",
        "std/col/iter.dm",
        "std/core/simd.dm",
    ];
    let mut tested = 0usize;
    for rel in files {
        let src = fs::read_to_string(root.join(rel)).expect("read std module");
        let char_offsets: Vec<usize> = src.char_indices().map(|(i, _)| i).collect();
        let step = (char_offsets.len() / 100).max(1);
        for &byte_idx in char_offsets.iter().step_by(step) {
            fuzz_frontend_no_panic(&src[..byte_idx]);
            tested += 1;
        }
    }
    assert!(tested >= 250, "expected >= 250 std prefix truncations tested, got {tested}");
}

#[test]
fn fuzz_41_random_span_deletions_of_valid_programs() {
    let root = repo_root();
    let src = fs::read_to_string(root.join("programs/18_generics_option_result.dm"))
        .expect("read program 18");
    let chars: Vec<char> = src.chars().collect();
    let mut rng = Rng64::new(0xDEADBEEF_CAFE0041);
    for _ in 0..200 {
        let start = rng.gen_range(chars.len());
        let del_len = 1 + rng.gen_range(60);
        let end = (start + del_len).min(chars.len());
        let mut mutated = String::with_capacity(src.len());
        for &c in &chars[..start] {
            mutated.push(c);
        }
        for &c in &chars[end..] {
            mutated.push(c);
        }
        fuzz_frontend_no_panic(&mutated);
    }
}

#[test]
fn fuzz_42_deep_parentheses_and_unary_expression_nesting() {
    // Regression #61.1: deep nesting (including 256x beyond MAX_PARSE_DEPTH=64) must return a
    // clean depth-limit diagnostic instead of overflowing the stack!
    for depth in [16usize, 64, 256] {
        // Balanced nested parens
        let mut s = String::from("module DeepParen\ndef f -> Int64\n  ");
        for _ in 0..depth {
            s.push('(');
        }
        s.push('1');
        for _ in 0..depth {
            s.push(')');
        }
        s.push_str("\nend\n");
        let parsed = parse_str(&s);
        if depth >= 256 {
            let errs = parsed.expect_err("256-deep parens must fail cleanly with depth limit");
            assert!(
                errs.iter().any(|e| e.message.contains("nesting depth")),
                "expected nesting depth diagnostic, got: {errs:?}"
            );
        }
        fuzz_frontend_no_panic(&s);

        // Unclosed nested parens
        let mut unclosed = String::from("module DeepUnclosed\ndef f -> Int64\n  ");
        for _ in 0..depth {
            unclosed.push('(');
        }
        unclosed.push_str("1\nend\n");
        fuzz_frontend_no_panic(&unclosed);

        // Chained unary `-` and `!`
        let mut negs = String::from("module DeepUnary\ndef f -> Int64\n  ");
        for _ in 0..depth {
            negs.push('-');
        }
        negs.push_str("1\nend\n");
        fuzz_frontend_no_panic(&negs);

        let mut nots = String::from("module DeepNot\ndef f -> Bool\n  ");
        for _ in 0..depth {
            nots.push('!');
        }
        nots.push_str("true\nend\n");
        fuzz_frontend_no_panic(&nots);
    }
}

#[test]
fn fuzz_43_deep_if_elsif_else_and_while_nesting() {
    // Regression #61.1: 150-level nested `if` must return clean nesting-depth error (no SIGABRT)
    let mut nested_if = String::from("module DeepIf\ndef f(x: Int64) -> Int64\n");
    for _ in 0..150 {
        nested_if.push_str("if x > 0\n");
    }
    nested_if.push_str("1\n");
    for _ in 0..150 {
        nested_if.push_str("else\n0\nend\n");
    }
    nested_if.push_str("end\n");
    let errs = parse_str(&nested_if).expect_err("150-deep if must fail cleanly with depth limit");
    assert!(
        errs.iter().any(|e| e.message.contains("nesting depth")),
        "expected nesting depth diagnostic, got: {errs:?}"
    );
    fuzz_frontend_no_panic(&nested_if);

    // 120-arm flat elsif chain (linear, not deeply nested)
    let mut chain = String::from("module LongElsif\ndef f(x: Int64) -> Int64\nif x == 0\n  0\n");
    for i in 1..120 {
        chain.push_str(&format!("elsif x == {i}\n  {i}\n"));
    }
    chain.push_str("else\n  -1\nend\nend\n");
    fuzz_frontend_no_panic(&chain);

    // 150-level nested `while`
    let mut nested_w = String::from("module DeepWhile\ndef f\n");
    for _ in 0..150 {
        nested_w.push_str("while false\n");
    }
    nested_w.push_str("break\n");
    for _ in 0..150 {
        nested_w.push_str("end\n");
    }
    nested_w.push_str("end\n");
    fuzz_frontend_no_panic(&nested_w);
}

#[test]
fn fuzz_44_deep_match_nesting_and_200_arms() {
    // Regression #61.1: 150-level nested match must return clean depth-limit diagnostic
    let mut nested_m = String::from("module DeepMatch\ndef f(x: Int64) -> Int64\n");
    for _ in 0..150 {
        nested_m.push_str("match x\nwhen 0 then\n");
    }
    nested_m.push_str("42\n");
    for _ in 0..150 {
        nested_m.push_str("when _ then 0\nend\n");
    }
    nested_m.push_str("end\n");
    let errs = parse_str(&nested_m).expect_err("150-deep match must fail cleanly with depth limit");
    assert!(
        errs.iter().any(|e| e.message.contains("nesting depth")),
        "expected nesting depth diagnostic, got: {errs:?}"
    );
    fuzz_frontend_no_panic(&nested_m);

    // 200-arm flat match
    let mut wide = String::from("module WideMatch\ndef f(x: Int64) -> Int64\nmatch x\n");
    for i in 0..200 {
        wide.push_str(&format!("when {i} then {}\n", i * 2));
    }
    wide.push_str("when _ then -1\nend\nend\n");
    fuzz_frontend_no_panic(&wide);
}

#[test]
fn fuzz_45_deep_generic_tuple_array_and_fn_type_nesting() {
    // Regression #61.1: 200-deep nested types and array literals return clean depth-limit error
    let mut opt_ty = String::from("Int64");
    for _ in 0..200 {
        opt_ty = format!("Option[{opt_ty}]");
    }
    fuzz_frontend_no_panic(&format!("module DeepOpt\ndef f(x: {opt_ty}) -> Int64 = 0\n"));

    let mut tup_ty = String::from("Int64");
    for _ in 0..120 {
        tup_ty = format!("({tup_ty}, Bool)");
    }
    fuzz_frontend_no_panic(&format!("module DeepTup\ndef f(x: {tup_ty}) -> Int64 = 0\n"));

    let mut arr_lit = String::from("1");
    for _ in 0..200 {
        arr_lit = format!("[{arr_lit}]");
    }
    let arr_src = format!("module DeepArr\ndef f\n  x = {arr_lit}\nend\n");
    let errs = parse_str(&arr_src).expect_err("200-deep array literal must fail cleanly with depth limit");
    assert!(
        errs.iter().any(|e| e.message.contains("nesting depth")),
        "expected nesting depth diagnostic, got: {errs:?}"
    );
    fuzz_frontend_no_panic(&arr_src);

    let mut fn_ty = String::from("Int64");
    for _ in 0..100 {
        fn_ty = format!("Fn({fn_ty}) -> Int64");
    }
    fuzz_frontend_no_panic(&format!("module DeepFn\ndef f(g: {fn_ty}) -> Int64 = 0\n"));
}

#[test]
fn fuzz_46_hostile_lexer_control_bytes_nulls_and_bom() {
    let cases = [
        "\0",
        "\0module A\0def main -> Int64 = 0\0",
        "\u{FEFF}module BomMod\ndef main -> Int64 = 0\n",
        "module Ctrl\r\ndef main -> Int64\r\n  x = 1\x01 + \x02 2\r\n  x\r\nend\r\n",
        "def f\x0b -> \x0c Int64 = \x7f 1",
        "\"string\0with\x01nulls\x1f\"",
        "# comment\0with\x07bell\r\ndef main -> Int64 = 0",
        "\r\r\rdef f -> Int64 = 1\r",
        "   \x08\x1b[31mred\x1b[0m   ",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_47_hostile_unicode_emoji_rtl_combining_and_zwj() {
    let cases = [
        "module 🦀\ndef 🔥(x: Int64) -> Int64 = x\n",
        "def f -> String = \"\u{202E}rtl_override\u{202C}\"",
        "def f -> String = \"e\u{0301}a\u{0300}\u{200D}👨‍👩‍👧‍👦\"",
        "x\u{200B}y = 1",
        "c = '👨‍👩‍👧‍👦'",
        "c = 'e\u{0301}'",
        "# comment with \u{202E}RTL and 🦀🔥\ndef main -> Int64 = 0",
        "struct Псевдоним\n  значение: Int64\nend\n",
        "def f -> Int64\n  α = 1\n  β = 2\n  α + β\nend\n",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_48_unterminated_strings_raw_strings_and_char_literals() {
    let cases = [
        "def f -> String = \"unterminated",
        "def f -> String = \"escaped quote \\\"",
        "def f -> String = \"trailing backslash \\",
        "def f -> String = r\"unterminated raw",
        "def f -> String = r#\"unterminated hash raw\"",
        "def f -> String = r###\"mismatched hashes\"##",
        "def f -> Char = 'a",
        "def f -> Char = '\\",
        "def f -> Char = ''",
        "def f -> Char = '\\x",
        "def f -> Char = '\\xZZ'",
        "def f -> Char = 'abcdef'",
        "r####",
        "\"\"\"",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_49_deeply_nested_and_malformed_string_interpolation() {
    // Nested interpolation depth 20
    let mut nested = String::from("1");
    for _ in 0..20 {
        nested = format!("\"#{{{nested}}}\"");
    }
    fuzz_frontend_no_panic(&format!("module DeepInterp\ndef f -> String = {nested}\n"));

    let malformed = [
        "def f -> String = \"#{",
        "def f -> String = \"#{1 + ",
        "def f -> String = \"#{ }\"",
        "def f -> String = \"#{\"unterminated\"",
        "def f -> String = \"#{{{{{{\"",
        "def f -> String = \"#{def g -> Int64 = 1}\"",
        "def f -> String = \"#{1}}}}\"",
        "def f -> String = \"a#{b}c#{d\"",
    ];
    for c in malformed {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_50_giant_and_malformed_numeric_literals() {
    let giant_dec = "9".repeat(500);
    let giant_hex = format!("0x{}", "F".repeat(500));
    let giant_bin = format!("0b{}", "1".repeat(500));
    let giant_oct = format!("0o{}", "7".repeat(500));
    let cases = [
        format!("def f -> Int64 = {giant_dec}"),
        format!("def f -> UInt128 = {giant_hex}_u128"),
        format!("def f -> UInt64 = {giant_bin}_u64"),
        format!("def f -> UInt64 = {giant_oct}"),
        "def f -> Int64 = 0x".to_string(),
        "def f -> Int64 = 0b".to_string(),
        "def f -> Int64 = 0o".to_string(),
        "def f -> Int64 = 0b2345".to_string(),
        "def f -> Int64 = 0o8999".to_string(),
        "def f -> Int64 = 0xGGGG".to_string(),
        "def f -> Int64 = 1___2___3".to_string(),
        "def f -> Float64 = 1e99999999".to_string(),
        "def f -> Float64 = 1e-99999999".to_string(),
        "def f -> Float64 = 1.2.3.4".to_string(),
        "def f -> Float64 = 1e".to_string(),
        "def f -> Float64 = 1e+".to_string(),
        "def f -> Int64 = 42_u999".to_string(),
        "def f -> Int64 = 42_bogus_suffix".to_string(),
        "def f -> Int64 = 999999999999999999999999999999999999999999_i8".to_string(),
    ];
    for c in &cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_51_malformed_escapes_and_comment_edge_cases() {
    let cases = [
        "def f -> String = \"\\q\\z\\a\\b\\v\"",
        "def f -> String = \"\\x\"",
        "def f -> String = \"\\x1\"",
        "def f -> String = \"\\xGG\"",
        "def f -> String = \"\\u1234\"",
        "def f -> String = \"\\\"",
        "# comment at EOF with no newline",
        "def f -> Int64 = 1 # trailing comment EOF",
        "def f -> String = \"# not a comment\"",
        "def f -> String = r\"# not a comment \\n\"",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_52_deterministic_prng_random_ascii_fuzz() {
    let mut rng = Rng64::new(0x5252_1234_5678_9ABC);
    for _ in 0..400 {
        let len = 1 + rng.gen_range(160);
        let mut s = String::with_capacity(len);
        for _ in 0..len {
            let b = (rng.next_u64() % 128) as u8;
            s.push(b as char);
        }
        fuzz_frontend_no_panic(&s);
    }
}

#[test]
fn fuzz_53_deterministic_prng_token_soup_keywords_and_operators() {
    let tokens = [
        "module", "no_alloc", "import", "using", "def", "pub", "end", "struct", "view", "enum",
        "trait", "impl", "for", "via", "delegate", "to", "extend", "const", "type", "where",
        "mut", "take", "uses", "any", "self", "Self", "if", "elsif", "else", "then", "unless",
        "while", "match", "case", "when", "return", "break", "next", "do", "try", "or", "defer",
        "region", "yield", "with", "as", "not", "in", "verified", "total", "pure", "spec",
        "trusted", "extern_spec", "requires", "ensures", "invariant", "decreases", "proof", "old",
        "forall", "true", "false", "nil", "saturating", "dispatch", "cpu", "task_scope",
        "Int64", "UInt8", "String", "StrView", "Option", "Result", "FixedArray", "Fn",
        "(", ")", "[", "]", "{", "}", ",", ":", ";", ".", "..", "..=", "...", "::", "->", "=>",
        "==>", "|>", "??", "??=", "?.", "&.", "&:", "@x", "+", "-", "*", "/", "%", "&", "|", "^",
        "<<", ">>", "==", "!=", "<=", ">=", "&&", "||", "!", "?", "=", "+=", "#[", "\n", "0",
        "42_u8", "\"hi\"", "x", "Foo",
    ];
    let mut rng = Rng64::new(0x5353_CAFE_BABE_0001);
    for _ in 0..400 {
        let count = 3 + rng.gen_range(40);
        let mut s = String::new();
        for _ in 0..count {
            s.push_str(rng.pick(&tokens));
            s.push(' ');
        }
        fuzz_frontend_no_panic(&s);
    }
}

#[test]
fn fuzz_54_deterministic_prng_statement_soup_inside_fn_body() {
    let frags = [
        "x = x + 1",
        "y = x ?? 0",
        "return x if x > 0",
        "return unless false",
        "break if true",
        "next unless x == 0",
        "defer { x += 1 }",
        "if x > 0\n  x\nelse\n  0\nend",
        "match x\nwhen 0..5 then 1\nwhen _ then 2\nend",
        "for i in 0...3\n  x += i\nend",
        "while false\n  break\nend",
        "a, b = 1, 2",
        "{ a, b } = x",
        "try x",
        "x or return 0",
        "x or break",
        "x or do\n  0\nend",
        "saturating do\n  x + 1\nend",
        "x |> f",
        "x ??= 5",
        "|",
        "when",
        "end",
        "else",
        "??",
        "with { a: 1 }",
    ];
    let mut rng = Rng64::new(0x5454_AAAA_BBBB_CCCC);
    for _ in 0..250 {
        let count = 1 + rng.gen_range(8);
        let mut s = String::from("module StmtSoup\ndef f(x: Int64) -> Int64\n");
        for _ in 0..count {
            s.push_str("  ");
            s.push_str(rng.pick(&frags));
            s.push('\n');
        }
        s.push_str("end\n");
        fuzz_full_pipeline_no_panic(&s);
    }
}

#[test]
fn fuzz_55_deterministic_prng_verified_contract_soup() {
    let clauses = [
        "requires x >= 0",
        "requires x <= 100 && y >= 0",
        "requires",
        "requires x == \"bad\"",
        "ensures res >= 0",
        "ensures res == old(x) + 1",
        "ensures (x > 0 ==> res > 0)",
        "ensures forall k in 0...x, k >= 0",
        "ensures forall",
        "invariant x >= 0",
        "decreases x",
        "decreases",
    ];
    let bodies = [
        "x + y",
        "x / y",
        "x & 255",
        "if x > 0 then x else -x end",
        "match x\nwhen 0 then 0\nwhen _ then x\nend",
        "return 0 if y == 0\nx / y",
        "proof { x >= 0 }\nx",
        "proof {",
    ];
    let mut rng = Rng64::new(0x5555_1111_2222_3333);
    for _ in 0..120 {
        let mut s =
            String::from("module VerSoup\nverified total def g(x: Int64, y: Int64) -> res: Int64\n");
        let n_clauses = 1 + rng.gen_range(4);
        for _ in 0..n_clauses {
            s.push_str("  ");
            s.push_str(rng.pick(&clauses));
            s.push('\n');
        }
        s.push_str("  ");
        s.push_str(rng.pick(&bodies));
        s.push_str("\nend\n");
        fuzz_full_pipeline_no_panic(&s);
    }
}

#[test]
fn fuzz_56_malformed_attributes_and_cfg_predicates() {
    let mut stacked = String::from("module AttrFuzz\n");
    for _ in 0..50 {
        stacked.push_str("#[repr(C)]\n");
    }
    stacked.push_str("struct S\n  x: Int64\nend\n");
    fuzz_frontend_no_panic(&stacked);

    let cases = [
        "#[",
        "#[]\ndef f -> Int64 = 0",
        "#[repr(\nstruct S\nend",
        "#[repr(align(999999999999999999999999))]\nstruct S\n  x: Int64\nend",
        "#[align(0)]\nstruct S\n  x: Int64\nend",
        "#[align(-8)]\nstruct S\n  x: Int64\nend",
        "#[align(3)]\nstruct S\n  x: Int64\nend",
        "#[cfg(all(any(not())))]\ndef f -> Int64 = 0",
        "#[cfg(target_os = )]\ndef f -> Int64 = 0",
        "#[multiversion(123, \"\")]\ndef f -> Int64 = 0",
        "#[target_feature()]\ndef f -> Int64 = 0",
        "#[unknown_attr(a, b, c = 1, 2)]\ndef f -> Int64 = 0",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_57_malformed_contracts_forall_proof_and_spec_def() {
    let cases = [
        "verified total def f(x: Int64) -> Int64\n  requires\n  x\nend",
        "verified total def f(x: Int64) -> Int64\n  ensures\n  x\nend",
        "verified total def f(x: Int64) -> Int64\n  ensures forall x in\n  x\nend",
        "verified total def f(x: Int64) -> Int64\n  ensures old()\n  x\nend",
        "verified total def f(x: Int64) -> Int64\n  ensures old(x, x, x)\n  x\nend",
        "verified total def f(x: Int64) -> Int64\n  proof {\n  x\nend",
        "spec def\nend",
        "spec def bad(x: Int64) -> Int64\n  while true\n    break\n  end\n  x\nend",
        "trusted(\ndef f -> Int64 = 0",
        "extern_spec(\ndef f -> Int64 = 0",
        "struct BadInv\n  x: Int64\n  invariant\nend",
    ];
    for c in cases {
        fuzz_full_pipeline_no_panic(c);
    }
}

#[test]
fn fuzz_58_cyclic_struct_definitions_and_type_aliases() {
    let cases = [
        "module Cyc1\nstruct A\n  a: A\nend\ndef main -> Int64 = 0\n",
        "module Cyc2\nstruct A\n  b: B\nend\nstruct B\n  a: A\nend\ndef main -> Int64 = 0\n",
        "module Cyc3\nstruct A\n  b: B\nend\nstruct B\n  c: C\nend\nstruct C\n  a: A\nend\ndef main -> Int64 = 0\n",
        "module CycAlias1\ntype T = T\ndef f(x: T) -> Int64 = 0\n",
        "module CycAlias2\ntype A = B\ntype B = A\ndef f(x: A) -> Int64 = 0\n",
        "module CycGen\nstruct G[T]\n  x: G[T]\nend\ndef main -> Int64 = 0\n",
        "module CycEnum\nenum E = Wrap(E) | End\ndef main -> Int64 = 0\n",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_59_cyclic_traits_delegation_and_extends() {
    let cases = [
        r#"module CycTrait
trait T
  def m -> Int64
end
struct A
  b: B
end
struct B
  a: A
end
impl T for A via @b
impl T for B via @a
"#,
        r#"module DupImpl
trait T
  def m -> Int64
end
struct S
  x: Int64
end
impl T for S
  def m -> Int64 = 1
end
impl T for S
  def m -> Int64 = 2
end
"#,
        r#"module BadExtend
extend NonExistentType
  def foo -> Int64 = self
end
extend Int64
  def dup -> Int64 = 1
  def dup -> StrView = "two"
end
"#,
        r#"module BadDelegate
struct S
  x: Int64
end
impl S
  delegate :missing_a, :missing_b to: @nonexistent
end
"#,
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_60_cyclic_module_imports_cli_check() {
    // 1. 2-way mutual import cycle: a -> b -> a
    let td1 = TempWorkDir::new("fuzz_60_ab");
    let a = td1.write("a.dm", "module A\nimport b\npub def fa -> Int64 = b.fb\n");
    td1.write("b.dm", "module B\nimport a\npub def fb -> Int64 = a.fa\n");
    assert_cli_no_crash("check", &a);

    // 2. 3-way import cycle: x -> y -> z -> x
    let td2 = TempWorkDir::new("fuzz_60_xyz");
    let x = td2.write("x.dm", "module X\nimport y\npub def fx -> Int64 = 1\n");
    td2.write("y.dm", "module Y\nimport z\npub def fy -> Int64 = 2\n");
    td2.write("z.dm", "module Z\nimport x\npub def fz -> Int64 = 3\n");
    assert_cli_no_crash("check", &x);

    // 3. Self-import: selfmod -> selfmod
    let td3 = TempWorkDir::new("fuzz_60_self");
    let sm = td3.write("selfmod.dm", "module SelfMod\nimport selfmod\ndef main -> Int64 = 0\n");
    assert_cli_no_crash("check", &sm);
}

#[test]
fn fuzz_61_duplicate_and_conflicting_declarations() {
    let cases = [
        "struct S\n  x: Int64\n  x: StrView\nend",
        "struct S\n  x: Int64\nend\nstruct S\n  y: Bool\nend",
        "enum E = A | A | B(Int64) | B(StrView)",
        "def f(x: Int64) -> Int64 = x\ndef f(x: StrView) -> StrView = x",
        "struct G[T, T]\n  a: T\nend",
        "def f(x: Int64, x: StrView) -> Int64 = 0",
        "const K: Int64 = 1\nconst K: StrView = \"a\"",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_62_wrong_generic_arities_and_unknown_types() {
    let cases = [
        "def f(x: Option[]) -> Int64 = 0",
        "def f(x: Option[Int64, StrView, Bool]) -> Int64 = 0",
        "def f(x: Result[Int64]) -> Int64 = 0",
        "def f(x: Result[]) -> Int64 = 0",
        "def f(x: FixedArray[Int64]) -> Int64 = 0",
        "def f(x: FixedArray[Int64, -5]) -> Int64 = 0",
        "def f(x: FixedArray[Int64, \"nope\"]) -> Int64 = 0",
        "def f(x: Vec[Int64, 0]) -> Int64 = 0",
        "def f(x: Vec[Int64, 999999999]) -> Int64 = 0",
        "def f(x: UnknownType[Int64, Bool]) -> Int64 = 0",
        "struct Pair[A, B]\n  a: A\n  b: B\nend\ndef f(p: Pair[Int64]) -> Int64 = 0",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_63_huge_identifiers_strings_arrays_and_param_lists() {
    let big_id = "a".repeat(16_384);
    fuzz_frontend_no_panic(&format!("module BigId\ndef {big_id} -> Int64 = 1\n"));

    let big_str = "x".repeat(16_384);
    fuzz_frontend_no_panic(&format!("module BigStr\ndef f -> String = \"{big_str}\"\n"));

    let mut big_arr = String::from("module BigArr\ndef f -> Int64\n  a = [");
    for i in 0..800 {
        if i > 0 {
            big_arr.push(',');
        }
        big_arr.push_str(&i.to_string());
    }
    big_arr.push_str("]\n  a[0]\nend\n");
    fuzz_frontend_no_panic(&big_arr);

    let mut big_params = String::from("module BigParams\ndef f(");
    for i in 0..300 {
        if i > 0 {
            big_params.push_str(", ");
        }
        big_params.push_str(&format!("p{i}: Int64"));
    }
    big_params.push_str(") -> Int64 = p0\n");
    fuzz_frontend_no_panic(&big_params);
}

#[test]
fn fuzz_64_malformed_match_and_destructuring_patterns() {
    let cases = [
        "def f(x: Int64) -> Int64\n  match\nend",
        "def f(x: Int64) -> Int64\n  match x\nend",
        "def f(x: Int64) -> Int64\n  match x\n  when\nend",
        "def f(x: Int64) -> Int64\n  match x\n  when 1.. then 0\nend",
        "def f(x: Int64) -> Int64\n  match x\n  when ..10 then 0\nend",
        "def f(x: Int64) -> Int64\n  match x\n  when (a, then 0\nend",
        "def f(x: Int64) -> Int64\n  match x\n  when Unknown::Var(1, 2, 3, 4, 5) then 0\n  when _ then 1\n  when _ then 2\nend",
        "def f -> Int64\n  { a:, } = 1\n  0\nend",
        "def f -> Int64\n  a, b, = 1\n  0\nend",
        "def f -> Int64\n  () = 1\n  0\nend",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_65_malformed_lambdas_blocks_and_yield() {
    let cases = [
        "def f -> Int64\n  x = |\n  0\nend",
        "def f -> Int64\n  x = ||\n  0\nend",
        "def f -> Int64\n  x = |a, |\n  0\nend",
        "def f -> Int64\n  x = |a: | -> do\n  0\nend",
        "def f -> Int64\n  foo do |a, b,\n  0\nend",
        "yield 1, 2",
        "def f -> Int64\n  x = &:\n  0\nend",
        "def f -> Int64\n  x = :&\n  0\nend",
        "def f -> Int64\n  x = |a| |b| |c| a\n  0\nend",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_66_malformed_dispatch_cpu_saturating_region_and_task_scope() {
    let cases = [
        "def f -> Int64\n  dispatch cpu\n  end\nend",
        "def f -> Int64\n  dispatch cpu\n  when\n  end\nend",
        "def f -> Int64\n  dispatch cpu\n  when badarch(\"avx999\")\n    1\n  else\n    2\n  end\nend",
        "def f -> Int64\n  saturating\n  1\nend",
        "def f -> Int64\n  saturating do\n  1\nend",
        "def f -> Int64\n  region do\n  0\nend",
        "def f -> Int64\n  task_scope do |s|\n  0\nend",
        "def f -> Int64\n  task_scope do\n    1\n  end\nend",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_67_malformed_or_control_postfix_guards_and_with_updates() {
    let cases = [
        "def f(x: Option[Int64]) -> Int64\n  v = x or\n  0\nend",
        "def f -> Int64\n  or break\n  0\nend",
        "def f -> Int64\n  return if\nend",
        "def f -> Int64\n  break unless\nend",
        "def f -> Int64\n  next if unless true\nend",
        "def f(x: Option[Int64]) -> Int64\n  x ??\nend",
        "def f -> Int64\n  ??= 1\n  0\nend",
        "def f -> Int64\n  5 |>\nend",
        "def f -> Int64\n  true ? 1\nend",
        "def f -> Int64\n  true ? : 2\nend",
        "def f(x: Int64) -> Int64\n  x with {\nend",
        "def f(x: Int64) -> Int64\n  x with {}\nend",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_68_malformed_ffi_extern_spec_and_inline_where() {
    let cases = [
        "extern_spec()\nend",
        "extern_spec(123, link: 456)\n  def foo\nend",
        "extern_spec(\"c\")\n  def foo as\nend",
        "def f(x: Int64 where) -> Int64 = x",
        "type Bad = Int64 where",
        "def f -> Int64\n  trusted(reason: ) do\n    0\n  end\nend",
        "def f -> Int64\n  trusted(123) do\n    0\n  end\nend",
    ];
    for c in cases {
        fuzz_frontend_no_panic(c);
    }
}

#[test]
fn fuzz_69_empty_whitespace_and_comment_only_files_cli() {
    let td = TempWorkDir::new("fuzz_69");
    let samples = [
        ("empty.dm", ""),
        ("ws.dm", "   \n\t\n  \r\n"),
        ("comment.dm", "# just a comment\n# second line\n"),
        ("mod_only.dm", "module EmptyOnly\n"),
        ("noalloc_only.dm", "module EmptyNoAlloc\nno_alloc\n"),
    ];
    for (fname, content) in samples {
        let p = td.write(fname, content);
        assert_cli_no_crash("parse", &p);
        assert_cli_no_crash("check", &p);
        assert_cli_no_crash("verify", &p);
    }
}

#[test]
fn fuzz_70_cli_dm_parse_and_check_on_adversarial_corpus() {
    let td = TempWorkDir::new("fuzz_70");
    let corpus = [
        "module Bad1\nstruct A\n  a: A\nend\n",
        "module Bad2\ndef f(x: Int64) -> Int64\n  ((((((x\nend\n",
        "module Bad3\ndef f -> String = \"unterminated #{1 + \n",
        "module Bad4\nmatch 1\nwhen 1.. then\n",
        "module Bad5\n#[repr(align(99999999999999999999))]\nstruct X\n  a: Int64\nend\n",
        "module Bad6\ndef f -> Int64 = 0 == \"0\"\n",
        "module Bad7\ndef f -> Int64\n  x = 1 + \"two\"\n  x\nend\n",
        "module Bad8\nimport nonexistent_module_xyz_12345\ndef main -> Int64 = 0\n",
        "module Bad9\nverified total def f(x: Int64) -> Int64\n  requires forall\n  x\nend\n",
        "module Bad10\nend end end end end\n",
        "module Bad11\n!@#$%^&*()_+-=[]{}|;':\",./<>?\n",
        "module Bad12\ndef f(x: FixedArray[Int64, -1]) -> Int64 = 0\n",
    ];
    for (idx, content) in corpus.iter().enumerate() {
        let p = td.write(&format!("case_{idx}.dm"), content);
        assert_cli_no_crash("parse", &p);
        assert_cli_no_crash("check", &p);
    }

    // Regression #61.1 via real `dm parse` & `dm check` CLI subprocesses
    let deep_parens = format!("module DeepCli\ndef f -> Int64 = {}1{}\n", "(".repeat(256), ")".repeat(256));
    let p_deep = td.write("deep_parens.dm", &deep_parens);
    assert_cli_no_crash("parse", &p_deep);
    assert_cli_no_crash("check", &p_deep);
    let deep_match = format!(
        "module DeepMatchCli\ndef f(x: Int64) -> Int64\n{}1\n{}end\n",
        "match x\nwhen 0 then\n".repeat(150),
        "when _ then 0\nend\n".repeat(150)
    );
    let p_match = td.write("deep_match.dm", &deep_match);
    assert_cli_no_crash("parse", &p_match);
    assert_cli_no_crash("check", &p_match);
}

#[test]
fn fuzz_71_cli_dm_verify_on_adversarial_verified_contracts() {
    let td = TempWorkDir::new("fuzz_71");
    let corpus = [
        // Contradictory requires (vacuously true)
        r#"module V1
verified total def vacuous(x: Int64) -> res: Int64
  requires x > 10 && x < 5
  ensures  res == 999
  x
end
"#,
        // Division by zero without guard (must reject cleanly)
        r#"module V2
verified total def bad_div(a: Int64, b: Int64) -> res: Int64
  ensures res >= 0
  a / b
end
"#,
        // Nonlinear multiplication
        r#"module V3
verified total def nonlin(x: Int64, y: Int64) -> res: Int64
  requires 0 <= x <= 10 && 0 <= y <= 10
  ensures  res >= 0
  x * y
end
"#,
        // Unannotated while loop
        r#"module V4
verified total def unannotated_loop(n: Int64) -> res: Int64
  requires 0 <= n <= 10
  ensures  res >= 0
  i = 0
  while i < n
    i += 1
  end
  i
end
"#,
        // Bad decreases (never decreases)
        r#"module V5
verified total def bad_dec(n: Int64) -> res: Int64
  requires n >= 0
  decreases n
  return 0 if n == 0
  bad_dec(n)
end
"#,
        // Huge constants & bitwise
        r#"module V6
verified total def huge_const(x: Int64) -> res: Int64
  requires 0 <= x <= 1000000000000
  ensures  0 <= res <= 255
  x & 255
end
"#,
    ];
    for (idx, content) in corpus.iter().enumerate() {
        let p = td.write(&format!("ver_{idx}.dm"), content);
        assert_cli_no_crash("verify", &p);
    }
}

#[test]
fn fuzz_72_mutated_valid_verified_programs_no_panic() {
    let base = r#"module MutVerBase
verified total def clamp_val(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  lo <= res && res <= hi
  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end
"#;
    let replacements = [
        ("<=", ">="),
        ("<", ">"),
        ("lo", "hi"),
        ("ensures", "requires"),
        ("&&", "||"),
        ("if", "while"),
        ("Int64", "UInt8"),
        ("res", "x"),
        ("+", "/"),
        ("end", ""),
    ];
    let mut rng = Rng64::new(0x7272_8888_9999_AAAA);
    for _ in 0..80 {
        let mut s = base.to_string();
        let n_muts = 1 + rng.gen_range(3);
        for _ in 0..n_muts {
            let (from, to) = rng.pick(&replacements);
            s = s.replacen(from, to, 1);
        }
        fuzz_full_pipeline_no_panic(&s);
    }
}

#[test]
fn fuzz_73_codegen_ir_no_panic_on_edge_valid_programs() {
    let cases = [
        // Empty struct + unreachable code after return
        r#"module Edge1
struct Empty
end
def dead_after_ret(x: Int64) -> Int64
  return x + 1
  y = x * 2
  y
end
def main -> Int64 = dead_after_ret(5)
"#,
        // Zero-iteration loop + break on first iter
        r#"module Edge2
def main -> Int64
  s = 0
  for i in 10...5
    s += i
  end
  while true
    break
  end
  s
end
"#,
        // Unused generic definitions + 0-arg lambda
        r#"module Edge3
struct UnusedGen[A, B, C]
  a: A
  b: B
  c: C
end
def run0(f: Fn() -> Int64) -> Int64 = f()
def main -> Int64 = run0(|| 0)
"#,
    ];
    let opts = CodegenOptions::for_target(OptLevel::O0, TargetSpec::host());
    for (idx, src) in cases.iter().enumerate() {
        let checked = check_str(src).unwrap_or_else(|e| panic!("edge case {idx} failed check: {e:?}"));
        let ir = emit_llvm_ir(&checked, &opts)
            .unwrap_or_else(|e| panic!("edge case {idx} failed codegen: {e:?}"));
        assert!(ir.contains("define "), "edge case {idx} emitted empty IR");
    }
}

#[test]
fn fuzz_74_lexer_exhaustive_single_and_double_ascii_punctuation() {
    // Every single ASCII byte 0..=127
    for b in 0u8..=127 {
        let s = String::from(b as char);
        let _ = parse_str(&s);
    }
    // Every 2-character combination of punctuation / operator symbols (32 * 32 = 1024 inputs)
    let punct: &[u8] = b"!#$%&()*+,-./:;<=>?@[\\]^_`{|}~\"'";
    let mut pair = String::with_capacity(2);
    for &a in punct {
        for &b in punct {
            pair.clear();
            pair.push(a as char);
            pair.push(b as char);
            let _ = parse_str(&pair);
        }
    }
}

#[test]
fn fuzz_75_verifier_extreme_integer_boundaries_no_overflow_panic() {
    let src = r#"module ExtremeVer
verified total def i64_bounds(x: Int64) -> res: Int64
  requires x == Int64::MIN || x == Int64::MAX
  ensures  res == x
  x
end

verified total def i128_bounds(x: Int128) -> res: Int128
  requires x >= Int128::MIN && x <= Int128::MAX
  ensures  res == x
  x
end

verified total def u128_mask(x: UInt128) -> res: UInt128
  requires x <= UInt128::MAX
  ensures  res <= 255_u128
  x & 255_u128
end

verified total def shift_edges(x: UInt64) -> res: UInt64
  ensures res <= x
  (x >> 63_u64) & 1_u64
end
"#;
    let checked = check_str(src).expect("extreme boundary verified program should typecheck");
    let res = verify_program(
        &checked,
        &VerifyOptions {
            emit_cert_dir: None,
            run_verifier: true,
            suggest: false,
            audit_specs: false,
            all_modules: false,
            cache_dir: None,
        },
    );
    assert!(
        res.is_ok(),
        "extreme integer boundaries should verify cleanly without overflow panic: {res:?}"
    );
}

#[test]
fn fuzz_76_mvs_borrow_view_no_alloc_and_capture_stress_no_ice() {
    let hostile_mvs = [
        // View escaping via normal struct
        "module M1\nstruct Bad\n  v: StrView\nend\ndef main -> Int64 = 0\n",
        // Double take
        "module M2\nstruct S\n  x: Int64\nend\ndef eat(take s: S) -> Int64 = s.x\ndef main -> Int64\n  s = S.new(x: 1)\n  a = eat(take s)\n  b = eat(take s)\n  a + b\nend\n",
        // Mut alias
        "module M3\nstruct S\n  x: Int64\nend\ndef both!(mut a: S, mut b: S)\n  a.x = b.x\nend\ndef main -> Int64\n  s = S.new(x: 1)\n  both!(mut s, mut s)\n  0\nend\n",
        // Fn capturing local inside task_scope
        "module M4\ndef apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\ndef main -> Int64\n  k = 5\n  task_scope do |s|\n    _ = s.spawn { apply(|x| x + k, 1) }\n  end\n  0\nend\n",
        // Heap allocation inside no_alloc
        "module M5\nno_alloc\ndef main -> Int64\n  a = Array[Int64].new\n  a.push!(1)\n  0\nend\n",
        // Undeclared mut arg
        "module M6\ndef bump!(mut x: Int64)\n  x += 1\nend\ndef main -> Int64\n  bump!(mut ghost_var)\n  0\nend\n",
        // Violating uses(...) clause
        "module M7\nstruct C\n  a: Int64\n  b: Int64\nend\nimpl C\n  def bad!(uses(@a))\n    @b += 1\n  end\nend\ndef main -> Int64 = 0\n",
    ];
    for (idx, src) in hostile_mvs.iter().enumerate() {
        let res = check_str(src);
        assert!(
            res.is_err(),
            "hostile MVS case {idx} MUST be rejected cleanly by check_str"
        );
    }
}
