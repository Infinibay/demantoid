use super::*;
use std::process::Command;
use std::sync::atomic::Ordering;
use demantoid_typeck::check_str;

#[test]
fn compiles_and_runs_native_x86_64_binary_with_contracts_and_strings() {
    let src = r#"
module NativeTest

verified total def add_positive(a: Int64, b: Int64) -> res: Int64
  requires a > 0 && b > 0
  ensures  res == a + b
  a + b
end

def main -> Int64
  name = "  Demantoid  "
  clean = name.trim
  total = add_positive(20, 22)
  puts "Hello #{clean}! total=#{total}"
  0
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin_path = std::env::temp_dir().join(format!("dm_test_bin_{}", std::process::id()));
    compile_to_native(&checked, &CodegenOptions::default(), &rt_path, &bin_path, None, None)
        .expect("native x86-64 compilation should succeed");

    let run = Command::new(&bin_path).output().expect("execute binary");
    let _ = std::fs::remove_file(&bin_path);
    assert!(run.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "Hello Demantoid! total=42"
    );
}

#[test]
fn cross_compiles_llvm_ir_to_x86_arm32_and_arm64_assembly() {
    let src = r#"
module CrossTarget
  no_alloc

verified total def clamp(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi
  if x < lo
lo
  else
if x > hi then hi else x end
  end
end
"#;
    let checked = check_str(src).expect("typecheck ok");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");

    for arch in [
        TargetArch::X86_64,
        TargetArch::X86,
        TargetArch::Arm64,
        TargetArch::Arm32,
        TargetArch::Riscv64,
        TargetArch::Wasm32,
    ] {
        let asm_path = std::env::temp_dir()
            .join(format!("dm_cross_{:?}_{}.s", arch, std::process::id()));
        let opts = CodegenOptions {
            runtime_contracts: false,
            ..CodegenOptions::for_level(OptLevel::O2, arch)
        };
        compile_to_native(&checked, &opts, &rt_path, &asm_path, None, Some(&asm_path))
            .unwrap_or_else(|e| panic!("cross-compile failed for {arch:?}: {e:?}"));
        let asm = std::fs::read_to_string(&asm_path).unwrap();
        let _ = std::fs::remove_file(&asm_path);
        assert!(
            asm.contains("dm_fn_clamp"),
            "assembly for {arch:?} missing function symbol"
        );
    }
}

#[test]
fn parses_high_bit_hex_bin_and_decimal_literals() {
    assert_eq!(
        parse_int_literal("0xcbf29ce484222325_u64").map(|v| v as u64),
        Some(0xcbf29ce484222325_u64)
    );
    assert_eq!(
        parse_int_literal("0x9e3779b97f4a7c15_u64").map(|v| v as u64),
        Some(0x9e3779b97f4a7c15_u64)
    );
    assert_eq!(
        parse_int_literal("0x8000_0000_0000_0000_u64").map(|v| v as u64),
        Some(0x8000_0000_0000_0000_u64)
    );
    assert_eq!(
        parse_int_literal("0xFFFFFFFFFFFFFFFF_u64").map(|v| v as u64),
        Some(u64::MAX)
    );
    assert_eq!(
        parse_int_literal(
            "0b1000000000000000000000000000000000000000000000000000000000000001_u64"
        )
        .map(|v| v as u64),
        Some(0x8000_0000_0000_0001_u64)
    );
    assert_eq!(
        parse_int_literal("18446744073709551615_u64").map(|v| v as u64),
        Some(u64::MAX)
    );
}

#[test]
fn compiles_and_runs_all_section2_builtins_and_bugfixes() {
    let tmp_file = std::env::temp_dir().join(format!(
        "dm_sec2_io_{}_{}.txt",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let tmp_file_str = tmp_file.to_string_lossy().replace('\\', "/");

    let src = format!(
        r#"
module Section2BuiltinsTest

def main -> Int64
  # 1. High-bit hex literals (FNV-1a & SplitMix64 constants)
  fnv: UInt64 = 0xcbf29ce484222325_u64
  sm64: UInt64 = 0x9e3779b97f4a7c15_u64
  assert(fnv != 0_u64)
  assert(sm64 != 0_u64)
  assert((fnv >> 63_u64) == 1_u64)
  assert((sm64 >> 63_u64) == 1_u64)

  # 2. Math.* Float64 ops + Float64 instance methods + fmt_f64
  assert(Math.sqrt(9.0) == 3.0)
  assert(Math.abs(Math.cbrt(27.0) - 3.0) < 0.000001)
  assert(Math.cbrt(8.0) == 2.0)
  assert(Math.pow(2.0, 10.0) == 1024.0)
  assert(Math.floor(3.9) == 3.0)
  assert(Math.ceil(3.1) == 4.0)
  assert(Math.round(3.6) == 4.0)
  assert(Math.abs(-5.5) == 5.5)
  assert(Math.fmod(7.5, 2.0) == 1.5)
  assert(Math.exp(0.0) == 1.0)
  assert(Math.ln(1.0) == 0.0)
  assert(Math.log2(8.0) == 3.0)
  assert(Math.log10(1000.0) == 3.0)
  assert(Math.sin(0.0) == 0.0)
  assert(Math.cos(0.0) == 1.0)
  assert(Math.tan(0.0) == 0.0)
  assert(Math.atan2(0.0, 1.0) == 0.0)
  assert(!Math.nan?(1.5))
  assert(Math.finite?(1.5))
  assert(Math.fmt_f64(3.14159, 2) == "3.14")

  neg_f: Float64 = -4.25
  assert(neg_f.abs == 4.25)
  assert(neg_f.floor == -5.0)
  assert(neg_f.ceil == -4.0)
  assert((3.6).round == 4.0)
  assert((16.0).sqrt == 4.0)
  assert((42.9).to_i64 == 42)

  # 3. Bits.* hardware ops (including 0-safe clz/ctz)
  assert(Bits.popcount(0xF0F0_u64) == 8_u64)
  assert(Bits.popcount(0_u64) == 0_u64)
  assert(Bits.clz(0_u64) == 64_u64)
  assert(Bits.ctz(0_u64) == 64_u64)
  assert(Bits.clz(0x8000000000000000_u64) == 0_u64)
  assert(Bits.ctz(8_u64) == 3_u64)
  assert(Bits.bswap32(0x12345678_u32) == 0x78563412_u32)
  assert(Bits.bswap64(0x0102030405060708_u64) == 0x0807060504030201_u64)

  # 4. Clock.*
  now_ms = Clock.now_ms
  t1 = Clock.monotonic_ns
  t2 = Clock.monotonic_ns
  assert(now_ms > 0)
  assert(t1 > 0)
  assert(t2 >= t1)

  # 5. Env.* (argc/argv + env vars)
  assert(Env.args_count == 3)
  assert(Env.arg(1) == "--mode")
  assert(Env.arg(2) == "turbo")
  assert(Env.has?("DM_SEC2_TEST_VAR"))
  assert(!Env.has?("DM_SEC2_NONEXISTENT_VAR_XYZ"))
  assert(Env.get("DM_SEC2_TEST_VAR") == "emerald42")

  # 6. File.write / File.append / File.size / File.remove
  p = "{tmp_file_str}"
  assert(File.write(p, "hello"))
  assert(File.size(p) == 5)
  assert(File.append(p, "_world"))
  assert(File.size(p) == 11)
  assert(File.read(p) == "hello_world")
  assert(File.remove(p))
  assert(!File.exists?(p))
  assert(File.size(p) == -1)

  # 7. Str/String (.to_f64, .parse_f64, .casecmp?, .rindex_of) & Bytes
  assert("  -12.5 ".to_f64 == -12.5)
  assert("1_000.25".parse_f64 == 1000.25)
  assert("Hello".casecmp?("hElLo"))
  assert(!"Hello".casecmp?("world"))
  assert("a/b/c.dm".rindex_of('/') == 3)
  assert("a/b/c.dm".rindex_of('z') == -1)
  assert("one::two::three".rindex_of("::") == 8)
  bs = "ABC".bytes
  assert(bs.size == 3_u64)
  assert(!bs.empty?)
  assert(bs.byte_at(0) == 65_u8)
  assert(bs.byte_at(2) == 67_u8)

  # 8. String.size / .len & Array.clear!
  mut buf = String.new
  assert(buf.size == 0)
  assert(buf.empty?)
  buf.push!("abc")
  assert(buf.size == 3)
  assert(buf.len == 3)
  buf.clear!
  assert(buf.size == 0)

  arr = Array[Int64].with_capacity(8)
  arr.push!(10)
  arr.push!(20)
  assert(arr.size == 2_u64)
  arr.clear!
  assert(arr.size == 0_u64)
  assert(arr.empty?)
  arr.push!(99)
  assert(arr[0] == 99)

  puts "SEC2_OK"
  0
end
"#
    );

    let checked = check_str(&src).expect("section2 program should typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin_path = std::env::temp_dir().join(format!(
        "dm_sec2_bin_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    compile_to_native(&checked, &CodegenOptions::default(), &rt_path, &bin_path, None, None)
        .expect("native x86-64 build for section2 should succeed");

    let run = Command::new(&bin_path)
        .args(["--mode", "turbo"])
        .env("DM_SEC2_TEST_VAR", "emerald42")
        .output()
        .expect("execute section2 binary");
    let _ = std::fs::remove_file(&bin_path);
    let _ = std::fs::remove_file(&tmp_file);
    assert!(
        run.status.success(),
        "section2 binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "SEC2_OK");
}

#[test]
fn cross_compiles_section2_noalloc_builtins_to_all_four_targets() {
    let src = r#"
module CrossSection2
  no_alloc

def kernel(s: StrView, x: Float64) -> UInt64
  seed: UInt64 = 0xcbf29ce484222325_u64
  h = Bits.bswap64(seed) ^ Bits.popcount(seed) ^ Bits.clz(seed) ^ Bits.ctz(seed)
  b32 = Bits.bswap32(0x12345678_u32).to_u64
  f = Math.sqrt(x).abs + s.to_f64
  t = Clock.monotonic_ns
  ac = Env.args_count
  eq = s.casecmp?("ok")
  ri = s.rindex_of('/')
  if eq && ri >= 0 && t > 0 && ac >= 0
h + b32 + f.to_u64
  else
h ^ b32
  end
end
"#;
    let checked = check_str(src).expect("cross section2 no_alloc should typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");

    for arch in [TargetArch::X86_64, TargetArch::X86, TargetArch::Arm64, TargetArch::Arm32] {
        let asm_path = std::env::temp_dir().join(format!(
            "dm_cross_sec2_{:?}_{}.s",
            arch,
            std::process::id()
        ));
        let opts = CodegenOptions {
            runtime_contracts: false,
            ..CodegenOptions::for_level(OptLevel::O2, arch)
        };
        compile_to_native(&checked, &opts, &rt_path, &asm_path, None, Some(&asm_path))
            .unwrap_or_else(|e| panic!("cross-compile section2 failed for {arch:?}: {e:?}"));
        let asm = std::fs::read_to_string(&asm_path).unwrap();
        let _ = std::fs::remove_file(&asm_path);
        assert!(
            asm.contains("dm_fn_kernel"),
            "assembly for {arch:?} missing kernel symbol"
        );
    }
}

#[test]
fn compiles_and_runs_c_ffi_libc_and_custom_c_library() {
    let c_lib_src = r#"
#include <stdint.h>
#include <stdlib.h>

typedef struct {
int64_t value;
int64_t step;
} DmTestCounter;

typedef struct {
double x;
double y;
} DmTestVec2;

void *test_counter_new(int64_t init, int64_t step) {
DmTestCounter *c = (DmTestCounter *)malloc(sizeof(DmTestCounter));
if (!c) return NULL;
c->value = init;
c->step = step;
return (void *)c;
}

int64_t test_counter_inc(void *handle) {
DmTestCounter *c = (DmTestCounter *)handle;
if (!c) return -1;
c->value += c->step;
return c->value;
}

void test_counter_free(void *handle) {
free(handle);
}

void test_vec2_scale(DmTestVec2 *v, double factor) {
v->x *= factor;
v->y *= factor;
}

double test_vec2_dot(const DmTestVec2 *a, const DmTestVec2 *b) {
return a->x * b->x + a->y * b->y;
}

DmTestVec2 test_vec2_make(double x, double y) {
DmTestVec2 v = { x, y };
return v;
}

const char *test_greeting(void) {
return "Hello from C11!";
}

int64_t test_sum_bytes(const uint8_t *buf, size_t len) {
int64_t sum = 0;
for (size_t i = 0; i < len; i++) {
    sum += (int64_t)buf[i];
}
return sum;
}
"#;
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let c_path = std::env::temp_dir().join(format!("dm_ffi_lib_{}_{}.c", std::process::id(), seq));
    std::fs::write(&c_path, c_lib_src).expect("write temp C library");

    let dm_src = r#"
module CffiEndToEnd

#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

struct SafeCounter
  raw: RawPtr
end

extern_spec("libc")
  def strlen(s: CStr) -> Size
  def abs(x: Int32) -> Int32
end

extern_spec("mylib")
  def test_counter_new(init: Int64, step: Int64) -> RawPtr
  def test_counter_inc(handle: RawPtr) -> Int64
  def test_counter_free(handle: RawPtr)
  def test_vec2_scale(mut v: Vec2C, factor: Float64)
  def test_vec2_dot(a: Vec2C, b: Vec2C) -> Float64
  def test_vec2_make(x: Float64, y: Float64) -> Vec2C
  def test_greeting -> CStr
  def test_sum_bytes(buf: RawPtr, len: Size) -> Int64
end

impl SafeCounter
  trusted(reason: "test C FFI counter open")
  def open(init: Int64, step: Int64) -> SafeCounter
    SafeCounter.new(raw: mylib.test_counter_new(init, step))
  end

  trusted(reason: "test C FFI counter inc")
  def tick! -> Int64
    mylib.test_counter_inc(@raw)
  end

  trusted(reason: "test C FFI counter free")
  def close!
    if !Ffi.null?(@raw)
      mylib.test_counter_free(@raw)
      @raw = Ffi.null
    end
  end
end

trusted(reason: "C FFI integration test")
def main -> Int64
  # 1. Direct libc calls (`strlen`, `abs`) with 0-alloc `String.as_cstr`
  s = "Demantoid"
  assert(libc.strlen(s.as_cstr) == 9_u64)
  sub = "  hello  ".trim.to_string
  assert(libc.strlen(sub.as_cstr) == 5_u64)
  assert(libc.abs(-42_i32) == 42_i32)

  # 2. Opaque C handle wrapped in safe Demantoid struct
  ctr = SafeCounter.open(10, 5)
  assert(!Ffi.null?(ctr.raw))
  assert(ctr.tick! == 15)
  assert(ctr.tick! == 20)
  ctr.close!
  assert(Ffi.null?(ctr.raw))
  assert(ctr.raw == Ffi.null)

  # 3. #[repr(C)] struct passed by mut pointer, const pointer, and returned by value
  v1 = mylib.test_vec2_make(2.0, 3.0)
  assert(v1.x == 2.0)
  assert(v1.y == 3.0)
  mylib.test_vec2_scale(mut v1, 2.0)
  assert(v1.x == 4.0)
  assert(v1.y == 6.0)
  v2 = Vec2C.new(x: 10.0, y: -1.0)
  assert(mylib.test_vec2_dot(v1, v2) == 34.0)

  # 4. C string return -> Ffi.cstr_len & Ffi.from_cstr (plus NULL-safety!)
  g_ptr = mylib.test_greeting
  assert(Ffi.cstr_len(g_ptr) == 15_u64)
  assert(Ffi.from_cstr(g_ptr) == "Hello from C11!")
  assert(Ffi.from_cstr(Ffi.null) == "")
  assert(Ffi.cstr_len(Ffi.null) == 0_u64)

  # 5. Bytes.as_ptr and direct Bytes -> RawPtr coercion + Ffi.alloc/free
  bs = "ABC".bytes
  assert(mylib.test_sum_bytes(bs.as_ptr, bs.size) == 198)
  assert(mylib.test_sum_bytes(bs, bs.size) == 198)
  mem = Ffi.alloc(64_u64)
  assert(!Ffi.null?(mem))
  Ffi.free(mem)

  puts "CFFI_OK"
  0
end
"#;

    let checked = check_str(dm_src).expect("C FFI program should typecheck");
    let rt_path = resolve_rust_runtime_lib(Some(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
    ))
    .expect("demantoid-rt staticlib must be resolvable or buildable");
    let bin_path = std::env::temp_dir().join(format!(
        "dm_cffi_bin_{}_{}",
        std::process::id(),
        TMP_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let opts = CodegenOptions {
        c_sources: vec![c_path.clone()],
        ..CodegenOptions::default()
    };
    compile_to_native(&checked, &opts, &rt_path, &bin_path, None, None)
        .expect("C FFI native compilation should succeed");

    let run = Command::new(&bin_path).output().expect("execute C FFI binary");
    let _ = std::fs::remove_file(&bin_path);
    let _ = std::fs::remove_file(&c_path);
    assert!(
        run.status.success(),
        "C FFI binary failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "CFFI_OK");
}


#[test]
fn v02_ffi_symbol_aliasing_and_auto_link() {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let lib_dir = std::env::temp_dir().join(format!("dm_autolink_dir_{}_{}", std::process::id(), seq));
    std::fs::create_dir_all(&lib_dir).unwrap();
    let c_src = lib_dir.join("autolink_demo.c");
    let obj_path = lib_dir.join("autolink_demo.o");
    let lib_path = lib_dir.join("libdm_autolink_v02.a");
    std::fs::write(
        &c_src,
        r#"
#include <stdint.h>
#include <stdbool.h>
int64_t custom_c_open(int64_t seed) { return seed * 3 + 7; }
bool custom_c_is_pos(int64_t v) { return v > 0; }
"#,
    )
    .unwrap();
    assert!(Command::new("clang")
        .args(["-O2", "-c"])
        .arg(&c_src)
        .arg("-o")
        .arg(&obj_path)
        .status()
        .unwrap()
        .success());
    assert!(Command::new("ar")
        .args(["rcs"])
        .arg(&lib_path)
        .arg(&obj_path)
        .status()
        .unwrap()
        .success());

    let dm_src = r##"
module FfiAliasAutoLink

extern_spec("clib", link: "dm_autolink_v02")
  def open!(seed: Int64) -> Int64 as "custom_c_open"
  def positive?(v: Int64) -> Bool as "custom_c_is_pos"
end

extern_spec("libm", link: "m")
  safe def root(x: Float64) -> Float64 as "sqrt"
end

def main -> Int64
  v = trusted(reason: "test clib auto-link") do
    r = clib.open!(10)
    assert(r == 37)
    assert(clib.positive?(r))
    assert(!clib.positive?(-5))
    r
  end
  assert(libm.root(25.0) == 5.0)
  puts "FFI_ALIAS_OK:#{v}"
  0
end
"##;
    let checked = check_str(dm_src).expect("typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(ir.contains("declare i64 @custom_c_open(i64)"));
    assert!(ir.contains("declare zeroext i1 @custom_c_is_pos(i64)"));
    assert!(ir.contains("declare double @sqrt(double)"));

    // Note: NO link_libs passed manually — `link: "dm_autolink_v02"` auto-links!
    let opts = CodegenOptions {
        link_dirs: vec![lib_dir.to_string_lossy().to_string()],
        ..CodegenOptions::default()
    };
    let stdout = compile_and_run_v02(dm_src, opts);
    let _ = std::fs::remove_dir_all(&lib_dir);
    assert_eq!(stdout, "FFI_ALIAS_OK:37");
}

#[test]
fn v02_generics_monomorphization_structs_impls_and_fns() {
    let dm_src = r#"
module GenericsDemo

struct Box[T]
  val: T
end

impl[T] Box[T]
  def get -> T
@val
  end

  def set!(v: T)
@val = v
  end
end

struct Pair[A, B]
  first: A
  second: B
end

def identity[T](x: T) -> T
  x
end

def swap[T](mut a: T, mut b: T)
  tmp = a
  a = b
  b = tmp
end

def max_val[T](a: T, b: T) -> T
  if a > b
a
  else
b
  end
end

def main -> Int64
  bi = Box[Int64].new(val: 10)
  assert(bi.get == 10)
  bi.set!(42)
  assert(bi.get == 42)

  bs = Box[String].new(val: "emerald")
  assert(bs.get == "emerald")
  bs.set!("demantoid")
  assert(bs.get == "demantoid")

  inferred = Box.new(val: 77)
  assert(inferred.get == 77)

  p: Pair[Int64, String] = Pair[Int64, String].new(first: 99, second: "pair_ok")
  assert(p.first == 99)
  assert(p.second == "pair_ok")

  assert(identity[Int64](123) == 123)
  assert(identity("hi") == "hi")

  x = 1
  y = 2
  swap(mut x, mut y)
  assert(x == 2 && y == 1)

  s1 = "alpha"
  s2 = "omega"
  swap(mut s1, mut s2)
  assert(s1 == "omega" && s2 == "alpha")

  assert(max_val(15, 29) == 29)
  assert(max_val(3.5, 2.1) == 3.5)

  puts "GENERICS_OK"
  0
end
"#;
    let checked = check_str(dm_src).expect("generics typecheck ok");
    let ir = emit_llvm_ir(&checked, &CodegenOptions::default()).expect("ir ok");
    assert!(ir.contains("%struct.Pair__i64_DmString"), "missing mangled Pair struct in IR");
    assert!(ir.contains("%struct.Box__i64"), "missing mangled Box__i64 in IR");
    assert!(ir.contains("%struct.Box__DmString"), "missing mangled Box__DmString in IR");
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "GENERICS_OK");
}

#[test]
fn v02_option_real_runtime_and_error_operators() {
    let dm_src = r#"
module OptionDemo

struct User
  score: Int64
end

def find_even(x: Int64) -> Int64?
  if x % 2 == 0
Some(x * 10)
  else
None
  end
end

def find_user(ok: Bool) -> User?
  if ok
Some(User.new(score: 88))
  else
nil
  end
end

def double_if_present(x: Int64) -> Int64
  v = find_even(x) or return -1
  v * 2
end

def bump(mut c: Int64) -> Int64
  c += 1
  999
end

def main -> Int64
  a = find_even(4)
  b = find_even(3)
  assert(a.some?)
  assert(!a.none?)
  assert((a ?? -1) == 40)
  assert(b.none?)
  assert(!b.some?)
  assert(b.unwrap_or(55) == 55)

  # Lazy `??` must NOT evaluate RHS when LHS is Some!
  side = 0
  r1 = a ?? bump(mut side)
  assert(r1 == 40)
  assert(side == 0)
  r2 = b ?? bump(mut side)
  assert(r2 == 999)
  assert(side == 1)

  # `if v = opt`
  res_if = if v = a
v + 2
  else
0
  end
  assert(res_if == 42)
  res_else = if v = b
v + 2
  else
-7
  end
  assert(res_else == -7)

  # `match opt`
  m1 = match a
when Some(v) then v + 1
when None then -1
  end
  m2 = match b
when Some(v) then v + 1
when None then -9
  end
  assert(m1 == 41)
  assert(m2 == -9)

  # `or return`, `or next`, `or break`, `or fallback`
  assert(double_if_present(4) == 80)
  assert(double_if_present(5) == -1)
  assert((b or 123) == 123)

  sum = 0
  i = 0
  while i < 6
i += 1
ev = find_even(i) or next
sum += ev
  end
  # evens in 1..6 are 2, 4, 6 -> 20 + 40 + 60 = 120
  assert(sum == 120)

  count = 0
  j = 2
  while j < 10
_ = find_even(j) or break
count += 1
j += 1
  end
  assert(count == 1)

  # Safe navigation `?.`
  u1 = find_user(true)
  u2 = find_user(false)
  assert((u1?.score ?? 0) == 88)
  assert((u2?.score ?? -1) == -1)

  puts "OPTION_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "OPTION_OK");
}

#[test]
fn v02_result_real_runtime_try_or_and_match() {
    let dm_src = r#"
module ResultDemo

enum MathErr = DivZero | Negative

struct Guard
  tag: Int64
end

impl Drop for Guard
  def drop!
puts "guard:#{@tag}"
  end
end

def safe_div(a: Int64, b: Int64) -> Result[Int64, MathErr]
  if b == 0
Err(MathErr::DivZero)
  elsif a < 0
Err(MathErr::Negative)
  else
Ok(a / b)
  end
end

def pipeline(a: Int64, b: Int64, c: Int64) -> Result[Int64, MathErr]
  _g = Guard.new(tag: 1)
  defer { puts "defer:1" }
  x = try safe_div(a, b)
  y = try safe_div(x, c)
  Ok(y + 1)
end

def main -> Int64
  ok_r = safe_div(20, 4)
  err_r = safe_div(20, 0)
  assert(ok_r.ok?)
  assert(!ok_r.err?)
  assert(ok_r.unwrap_or(-1) == 5)
  assert(err_r.err?)
  assert(!err_r.ok?)
  assert(err_r.unwrap_or(99) == 99)

  p_ok = pipeline(100, 5, 2)
  assert(p_ok.ok?)
  assert(p_ok.unwrap_or(-1) == 11)

  p_err = pipeline(100, 0, 2)
  assert(p_err.err?)

  code = match p_err
when Ok(v) then v
when Err(e)
  match e
    when MathErr::DivZero then -10
    when MathErr::Negative then -20
  end
  end
  assert(code == -10)

  # `or fallback` on Result
  fb = safe_div(-5, 2) or 777
  assert(fb == 777)

  puts "RESULT_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    let lines: Vec<&str> = stdout.lines().collect();
    // Both pipeline calls run defer THEN guard drop (including early `try` return!)
    assert_eq!(
        lines,
        vec!["defer:1", "guard:1", "defer:1", "guard:1", "RESULT_OK"]
    );
}

#[test]
fn v02_payload_enums_construction_and_match() {
    let dm_src = r#"
module PayloadEnumDemo

enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty

enum Msg = Text(String) | Pair(Int64, Int64) | Ping

def area(s: Shape) -> Float64
  match s
when Shape::Circle(r) then 3.0 * r * r
when Shape::Rect(w, h) then w * h
when Shape::Empty then 0.0
  end
end

def describe(m: Msg) -> Int64
  match m
when Msg::Text(s) then s.size.to_i64
when Msg::Pair(a, b) then a + b
when Msg::Ping then 1
  end
end

def main -> Int64
  c = Shape::Circle(2.0)
  r = Shape::Rect(3.0, 4.0)
  e = Shape::Empty
  assert(area(c) == 12.0)
  assert(area(r) == 12.0)
  assert(area(e) == 0.0)

  m1 = Msg::Text("hello")
  m2 = Msg::Pair(20, 22)
  m3 = Msg::Ping
  assert(describe(m1) == 5)
  assert(describe(m2) == 42)
  assert(describe(m3) == 1)

  puts "PAYLOAD_ENUM_OK"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "PAYLOAD_ENUM_OK");
}

#[test]
fn v02_deterministic_scope_raii_drop_order_and_moves() {
    let dm_src = r#"
module RaiiDropDemo

struct Res
  id: Int64
end

impl Drop for Res
  def drop!
puts "drop:#{@id}"
  end
end

def make_res(id: Int64) -> Res
  r = Res.new(id: id)
  r
end

def consume(take r: Res) -> Int64
  puts "consume:#{r.id}"
  r.id
end

def run_scope
  r1 = Res.new(id: 1)
  r2 = make_res(2)
  if true
_r3 = Res.new(id: 3)
  end
  puts "after_if"
  _id = consume(take r2)
  puts "after_consume:#{r1.id}"

  # Exercise built-in RAII locals: String (SSO & heap), Array, Pool
  mut buf1 = String.new
  buf1.push!("hello ")
  buf1.push!("raii_world_longer_than_sso_24_bytes")
  assert(buf1.size > 24)

  mut buf2 = String.new
  buf2.push!("heap_string_gets_dropped_cleanly_on_exit")

  arr = Array[Int64].new
  arr.push!(10)
  arr.push!(20)
  assert(arr.size == 2_u64)

  pool = Pool[Int64].new
  h = pool.insert!(42)
  assert(pool[h] == 42)
end

def main -> Int64
  run_scope()
  puts "RAII_DONE"
  0
end
"#;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    let lines: Vec<&str> = stdout.lines().collect();
    // Exact LIFO + move semantics:
    // 1. _r3 drops at end of `if` block (before "after_if")
    // 2. r2 was moved via `take r2` into `consume` -> drops at exit of `consume` (NOT double-dropped in run_scope!)
    // 3. r1 drops at exit of `run_scope`
    assert_eq!(
        lines,
        vec![
            "drop:3",
            "after_if",
            "consume:2",
            "drop:2",
            "after_consume:1",
            "drop:1",
            "RAII_DONE"
        ]
    );
}

#[test]
fn v02_real_parallel_task_scope_on_pthreads() {
    let dm_src = r##"
module TaskScopeDemo

def fib(n: Int64) -> Int64
  if n <= 1
n
  else
fib(n - 1) + fib(n - 2)
  end
end

def main -> Int64
  base = 100
  tag = "worker"

  total = task_scope do |s|
h1 = s.spawn { fib(20) + base }
h2 = s.spawn { fib(21) + base }
h3 = s.spawn do
  "#{tag}:#{fib(10)}"
end
_bg = s.spawn { fib(15) }

r1 = h1.join
r2 = h2.join
r3 = h3.join
assert(r3 == "worker:55")
r1 + r2
  end

  # fib(20)=6765, fib(21)=10946 -> 6865 + 11046 = 17911
  assert(total == 17911)
  puts "TASK_SCOPE_OK:#{total}"
  0
end
"##;
    let stdout = compile_and_run_v02(dm_src, CodegenOptions::default());
    assert_eq!(stdout, "TASK_SCOPE_OK:17911");
}

