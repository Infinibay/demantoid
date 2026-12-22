# Demantoid Standard Library — C FFI Ergonomics & NULL-Safe Libc Wrappers
#
# Idiomatic Demantoid C-Binding Pattern:
#   1. Declare C ABI structs with `#[repr(C)]` and external C functions with `extern_spec`.
#   2. Wrap opaque C handles (`RawPtr`) in safe structs, isolating raw C calls inside
#      audited `trusted(reason: "...") do ... end` blocks and pairing with `impl Drop` or `defer`.

module StdOsFfi

import std.prelude

extern_spec("libc")
  def ffi_c_strlen(s: CStr) -> Size as "strlen"
  def ffi_c_atoi(s: CStr) -> Int32 as "atoi"
  def ffi_c_abs(x: Int32) -> Int32 as "abs"
  def ffi_c_getpid -> Int32 as "getpid"
  def ffi_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as "memcmp"
end

# ============================================================
# Null-Safe Pointer & C-String Helpers
# ============================================================

pub def null -> RawPtr = Ffi.null

pub def null?(ptr: RawPtr) -> Bool = Ffi.null?(ptr)

pub def from_cstr(ptr: CStr) -> String
  Ffi.from_cstr(ptr)
end

pub def bytes_from_ptr(ptr: RawPtr, len: Size) -> Bytes
  if Ffi.null?(ptr) || len == 0_u64
    "".as_bytes
  else
    Ffi.bytes_from_ptr(ptr, len)
  end
end

pub def string_from_ptr(ptr: RawPtr, len: Size) -> String
  if Ffi.null?(ptr) || len == 0_u64
    "".to_string
  else
    Ffi.string_from_ptr(ptr, len)
  end
end

pub def cstr_len(ptr: CStr) -> Size
  Ffi.cstr_len(ptr)
end

pub def alloc(bytes: Size) -> RawPtr
  Ffi.alloc(bytes)
end

pub def free(ptr: RawPtr)
  if !Ffi.null?(ptr)
    Ffi.free(ptr)
  end
end

# ============================================================
# Safe Wrappers Over Standard `libc` Functions
# ============================================================

pub def c_strlen(s: Str) -> Size
  trusted(reason: "s.as_cstr guarantees a NUL-terminated buffer valid for this call") do
    libc.ffi_c_strlen(s.as_cstr)
  end
end

pub def c_atoi(s: Str) -> Int32
  trusted(reason: "s.as_cstr guarantees a NUL-terminated buffer valid for libc atoi") do
    libc.ffi_c_atoi(s.as_cstr)
  end
end

pub def c_abs(x: Int32) -> Int32
  trusted(reason: "pure libc integer abs") do
    libc.ffi_c_abs(x)
  end
end

pub def c_getpid -> Int32
  trusted(reason: "POSIX getpid is read-only and always succeeds") do
    libc.ffi_c_getpid
  end
end

pub def c_memcmp(a: Bytes, b: Bytes, n: Size) -> Int32
  max_a = a.size
  max_b = b.size
  limit = if max_a < max_b then max_a else max_b end
  cmp_n = if n < limit then n else limit end
  return 0_i32 if cmp_n == 0_u64
  trusted(reason: "cmp_n is bounded by min(a.size, b.size) before calling libc memcmp") do
    libc.ffi_c_memcmp(a.as_ptr, b.as_ptr, cmp_n)
  end
end
