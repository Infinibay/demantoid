# Demantoid Standard Library — C FFI Ergonomics & Safe Libc Bindings
#
# Idiomatic Demantoid C-Binding Pattern (Ruby-clean, zero hidden glue):
#
#   1. Declare C ABI structs with `#[repr(C)]` and external C functions with
#      `extern_spec("lib", link: "name")` + Ruby-idiomatic `as "c_symbol"` aliases:
#
#        #[repr(C)]
#        struct Vec2C
#          x: Float64
#          y: Float64
#        end
#
#        extern_spec("mylib", link: "mylib")
#          def open!(seed: Int64) -> RawPtr as "mylib_open"
#          def close!(handle: RawPtr) as "mylib_close"
#          def dot(a: Vec2C, b: Vec2C) -> Float64 as "mylib_vec_dot"
#        end
#
#   2. Wrap opaque C handles (`RawPtr`) in a safe Demantoid struct, isolating raw C calls
#      inside audited `trusted(reason: "...") { ... }` blocks and pairing resources with
#      `impl Drop` or `defer`:
#
#        handle = MyHandle.open(42)
#        defer { handle.close! }
#
#   3. Compile & link directly with C sources or auto-linked system libraries:
#        dm run --c-src path/to/lib.c app.dm
#        dm build -L /usr/local/lib app.dm -o app

module StdFfi

extern_spec("libc")
  def c_strlen(s: CStr) -> Size as "strlen"
  def c_atoi(s: CStr) -> Int32 as "atoi"
  def c_abs(x: Int32) -> Int32 as "abs"
  def c_getpid -> Int32 as "getpid"
  def c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as "memcmp"
end

# Null-pointer & C-string conversion helpers (wrapping `Ffi.*` builtins)
pub def ffi_null -> RawPtr = Ffi.null
pub def ffi_null?(ptr: RawPtr) -> Bool = Ffi.null?(ptr)
pub def ffi_from_cstr(ptr: CStr) -> String = Ffi.from_cstr(ptr)
pub def ffi_cstr_len(ptr: CStr) -> Size = Ffi.cstr_len(ptr)
pub def ffi_alloc(bytes: Size) -> RawPtr = Ffi.alloc(bytes)

pub def ffi_free(ptr: RawPtr)
  if !Ffi.null?(ptr)
    Ffi.free(ptr)
  end
end

# Safe, Ruby-clean wrappers over standard `libc` C functions
pub def ffi_c_strlen(s: Str) -> Size
  trusted(reason: "s.as_cstr guarantees a NUL-terminated buffer valid for this call") do
    libc.c_strlen(s.as_cstr)
  end
end

pub def ffi_c_atoi(s: Str) -> Int32
  trusted(reason: "s.as_cstr guarantees a NUL-terminated buffer valid for libc atoi") do
    libc.c_atoi(s.as_cstr)
  end
end

pub def ffi_c_abs(x: Int32) -> Int32
  trusted(reason: "pure libc integer abs") do
    libc.c_abs(x)
  end
end

pub def ffi_c_getpid -> Int32
  trusted(reason: "POSIX getpid is read-only and always succeeds") do
    libc.c_getpid
  end
end

pub def ffi_c_memcmp(a: Bytes, b: Bytes, n: Size) -> Int32
  max_a = a.size
  max_b = b.size
  limit = if max_a < max_b then max_a else max_b end
  cmp_n = if n < limit then n else limit end
  return 0_i32 if cmp_n == 0_u64
  trusted(reason: "cmp_n is bounded by min(a.size, b.size) before calling libc memcmp") do
    libc.c_memcmp(a.as_ptr, b.as_ptr, cmp_n)
  end
end
