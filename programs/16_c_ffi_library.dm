# Program 16: Real C11 Library Wrapped in Ruby-Idiomatic Demantoid via `std.os.ffi`
#
# Showcases Demantoid C FFI:
#   - `as "c_symbol"` aliasing for Ruby-idiomatic `?`/`!` method names
#   - `extern_spec("libm", link: "m")` auto-linking without manual `-lm`
#   - `#[repr(C)]` struct ABI interop and opaque handle wrapping
#
# Compile & run:
#   ./target/debug/dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm
# Audit TCB & aliases:
#   ./target/debug/dm audit programs/16_c_ffi_library.dm

module CFfiLibraryDemo

import std.os.ffi

# 1. C ABI Struct (`#[repr(C)]`) matching `DmDemoVec2` in `counter_c.c`
#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

# 2. External C API declarations with Ruby-idiomatic `as "c_symbol"` aliasing
extern_spec("counter_c")
  def create(label: ffi.CStr, initial: Int64, step: Int64) -> RawPtr as "dm_demo_counter_create"
  def inc!(handle: RawPtr) -> Int64 as "dm_demo_counter_inc"
  def add!(handle: RawPtr, delta: Int64) -> Int64 as "dm_demo_counter_add"
  def get(handle: RawPtr) -> Int64 as "dm_demo_counter_get"
  def label(handle: RawPtr) -> ffi.CStr as "dm_demo_counter_label"
  def free!(handle: RawPtr) as "dm_demo_counter_free"

  def dot(a: Vec2C, b: Vec2C) -> Float64 as "vec2_dot"
  def scale!(mut v: Vec2C, factor: Float64) as "vec2_scale"
  def add_vec(a: Vec2C, b: Vec2C) -> Vec2C as "vec2_add"
end

# Auto-linked system math library (`-lm`) with symbol aliasing
extern_spec("libm", link: "m")
  def c_hypot(x: Float64, y: Float64) -> Float64 as "hypot"
end

# 3. Ruby-idiomatic safe wrapper around the opaque `DmDemoCounter*` handle
struct Counter
  raw: RawPtr
end

impl Counter
  def open(label: StrView, initial: Int64, step: Int64) -> Counter
    owned_label = label.to_string
    ptr = trusted(reason: "dm_demo_counter_create allocates a DmDemoCounter with a copied C string label") do
      counter_c.create(owned_label.as_cstr, initial, step)
    end
    Counter.new(raw: ptr)
  end

  def open? -> Bool = !ffi.null?(@raw)

  def inc! -> Int64
    return 0 if ffi.null?(@raw)
    trusted(reason: "@raw is checked non-null before calling dm_demo_counter_inc") do
      counter_c.inc!(@raw)
    end
  end

  def add!(delta: Int64) -> Int64
    return 0 if ffi.null?(@raw)
    trusted(reason: "@raw is checked non-null before calling dm_demo_counter_add") do
      counter_c.add!(@raw, delta)
    end
  end

  def value -> Int64
    return 0 if ffi.null?(@raw)
    trusted(reason: "@raw is checked non-null before calling dm_demo_counter_get") do
      counter_c.get(@raw)
    end
  end

  def label -> String
    return "" if ffi.null?(@raw)
    trusted(reason: "dm_demo_counter_label returns an owned NUL-terminated buffer inside DmDemoCounter") do
      ffi.from_cstr(counter_c.label(@raw))
    end
  end

  def close!
    if !ffi.null?(@raw)
      trusted(reason: "dm_demo_counter_free releases the opaque C handle exactly once") do
        counter_c.free!(@raw)
      end
      @raw = ffi.null
    end
  end
end

# 4. Ruby-idiomatic wrapper around `#[repr(C)] struct Vec2C`
struct Vec2
  inner: Vec2C
end

impl Vec2
  def of(x: Float64, y: Float64) -> Vec2
    Vec2.new(inner: Vec2C.new(x: x, y: y))
  end

  def x -> Float64 = @inner.x
  def y -> Float64 = @inner.y

  def scale!(factor: Float64)
    trusted(reason: "vec2_scale mutates a valid #[repr(C)] Vec2C by pointer") do
      counter_c.scale!(mut @inner, factor)
    end
  end

  def dot(other: Vec2) -> Float64
    trusted(reason: "vec2_dot reads two valid #[repr(C)] Vec2C structs by const pointer") do
      counter_c.dot(@inner, other.inner)
    end
  end

  def add(other: Vec2) -> Vec2
    sum = trusted(reason: "vec2_add returns a 16-byte #[repr(C)] Vec2C by value") do
      counter_c.add_vec(@inner, other.inner)
    end
    Vec2.new(inner: sum)
  end

  def length -> Float64
    trusted(reason: "pure libm hypot on finite IEEE-754 Float64 coordinates") do
      libm.c_hypot(@inner.x, @inner.y)
    end
  end
end

def test_std_ffi
  assert ffi.c_strlen("Demantoid") == 9_u64
  assert ffi.c_strlen("  hello  ".trim) == 5_u64
  assert ffi.c_atoi("12345") == 12345_i32
  assert ffi.c_atoi("-98") == -98_i32
  assert ffi.c_abs(-42_i32) == 42_i32
  assert ffi.c_abs(17_i32) == 17_i32
  pid = ffi.c_getpid
  assert pid > 0_i32

  assert ffi.c_memcmp("ABCD".bytes, "ABCD".bytes, 4_u64) == 0_i32
  assert ffi.c_memcmp("ABCA".bytes, "ABCD".bytes, 4_u64) < 0_i32
  assert ffi.c_memcmp("ABCE".bytes, "ABCD".bytes, 4_u64) > 0_i32

  # NULL-safe helpers + manual FFI allocation/free
  assert ffi.null?(ffi.null)
  trusted(reason: "exercising null-safe FFI CStr helpers and paired libc alloc/free") do
    assert ffi.from_cstr(ffi.null) == ""
    assert ffi.cstr_len(ffi.null) == 0_u64
    buf = ffi.alloc(64_u64)
    assert !ffi.null?(buf)
    ffi.free(buf)
  end
  puts "  [OK] std.os.ffi aliased libc & memory helpers (pid=#{pid})"
end

def test_counter_wrapper
  ctr = Counter.open("requests_total", 100, 5)
  defer {
    ctr.close!
    puts "  [defer] Counter deterministically freed (open?=#{ctr.open?})"
  }

  assert ctr.open?
  assert ctr.label == "requests_total"
  assert ctr.value == 100
  assert ctr.inc! == 105
  assert ctr.inc! == 110
  assert ctr.add!(40) == 150
  assert ctr.value == 150
  puts "  [OK] Counter C handle wrapper (aliased symbols): #{ctr.label} = #{ctr.value}"
end

def test_vec2_and_libm_autolink
  v1 = Vec2.of(3.0, 4.0)
  v2 = Vec2.of(2.0, -1.0)
  assert v1.length == 5.0
  assert v1.dot(v2) == 2.0

  v1.scale!(2.5)
  assert v1.x == 7.5
  assert v1.y == 10.0

  v3 = v1.add(v2)
  assert v3.x == 9.5
  assert v3.y == 9.0

  h = trusted(reason: "pure libm hypot(5.0, 12.0)") do
    libm.c_hypot(5.0, 12.0)
  end
  assert h == 13.0
  puts "  [OK] Vec2 #[repr(C)] + libm auto-link (-lm): hypot(3,4)=5.0, hypot(5,12)=#{h}, v3=(#{v3.x}, #{v3.y})"
end

def main -> Int64
  puts "=== Program 16: Real C11 Library + std.os.ffi Aliasing & Auto-Link Demo ==="
  test_std_ffi
  test_counter_wrapper
  test_vec2_and_libm_autolink
  puts "ALL C FFI LIBRARY TESTS PASSED!"
  0
end
