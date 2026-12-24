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
  #[cfg(unix)]
  def ffi_c_getpid -> res: Int32 as "getpid"
    ensures res > 0_i32
  end
  def ffi_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as "memcmp"
  def ffi_c_memmove(dst: RawPtr, src: RawPtr, n: Size) -> RawPtr as "memmove"
  def ffi_c_memset(dst: RawPtr, ch: Int32, n: Size) -> RawPtr as "memset"
end

# ============================================================
# Formally Verified C Buffer Alignment & Offset Kernels
# ============================================================

pub verified total def ffi_align_size(len: UInt64, align: UInt64) -> res: UInt64
  requires align > 0 && len <= UInt64::MAX - align
  ensures  res >= len && res - len < align
  ensures  (len % align) == 0 ==> res == len
  ensures  (len % align) != 0 ==> res == len + (align - (len % align))

  rem = len % align
  if rem == 0
    len
  else
    len + (align - rem)
  end
end

pub verified total def ffi_offset_in_bounds?(offset: UInt64, elem_size: UInt64, total_len: UInt64) -> res: Bool
  requires offset <= total_len
  ensures  res == (elem_size <= total_len - offset)

  elem_size <= total_len - offset
end

#[cfg(windows)]
extern_spec("kernel32", link: "kernel32")
  def ffi_win_get_current_process_id -> UInt32 as "GetCurrentProcessId"
end

extern_spec("dm_rt")
  def ffi_rt_ptr_to_u64(p: RawPtr) -> UInt64 as "dm_rt_ffi_ptr_to_u64"
  def ffi_rt_u64_to_ptr(addr: UInt64) -> RawPtr as "dm_rt_ffi_u64_to_ptr"
  def ffi_rt_ptr_add(base: RawPtr, offset: UInt64) -> RawPtr as "dm_rt_ffi_ptr_add"
  def ffi_rt_read_u8(base: RawPtr, offset: UInt64) -> UInt8 as "dm_rt_ffi_read_u8"
  def ffi_rt_read_u16(base: RawPtr, offset: UInt64) -> UInt16 as "dm_rt_ffi_read_u16"
  def ffi_rt_read_u32(base: RawPtr, offset: UInt64) -> UInt32 as "dm_rt_ffi_read_u32"
  def ffi_rt_read_u64(base: RawPtr, offset: UInt64) -> UInt64 as "dm_rt_ffi_read_u64"
  def ffi_rt_write_u8(base: RawPtr, offset: UInt64, val: UInt8) as "dm_rt_ffi_write_u8"
  def ffi_rt_write_u16(base: RawPtr, offset: UInt64, val: UInt16) as "dm_rt_ffi_write_u16"
  def ffi_rt_write_u32(base: RawPtr, offset: UInt64, val: UInt32) as "dm_rt_ffi_write_u32"
  def ffi_rt_write_u64(base: RawPtr, offset: UInt64, val: UInt64) as "dm_rt_ffi_write_u64"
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
    ""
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

pub def c_strlen(s: StrView) -> Size
  owned = s.to_string
  trusted(reason: "owned.as_cstr guarantees a NUL-terminated buffer valid for this call") do
    libc.ffi_c_strlen(owned.as_cstr)
  end
end

pub def c_atoi(s: StrView) -> Int32
  owned = s.to_string
  trusted(reason: "owned.as_cstr guarantees a NUL-terminated buffer valid for libc atoi") do
    libc.ffi_c_atoi(owned.as_cstr)
  end
end

pub def c_abs(x: Int32) -> Int32
  trusted(reason: "pure libc integer abs") do
    libc.ffi_c_abs(x)
  end
end

#[cfg(unix)]
pub def c_getpid -> Int32
  trusted(reason: "POSIX getpid is read-only and always succeeds") do
    libc.ffi_c_getpid
  end
end

#[cfg(windows)]
pub def c_getpid -> Int32
  trusted(reason: "Win32 GetCurrentProcessId is read-only and always succeeds") do
    kernel32.ffi_win_get_current_process_id.to_i32
  end
end

#[cfg(not(any(unix, windows)))]
pub def c_getpid -> Int32
  0_i32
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

# ============================================================
# Raw Pointer Arithmetic, Typed Memory Access & Bulk Operations
# ============================================================

# Converts an opaque `RawPtr` to its integer address representation.
pub def ptr_to_u64(p: RawPtr) -> UInt64
  trusted(reason: "dm_rt_ffi_ptr_to_u64 casts RawPtr to UInt64 via uintptr_t without dereferencing") do
    dm_rt.ffi_rt_ptr_to_u64(p)
  end
end

# Reconstructs an opaque `RawPtr` from an integer address.
pub def u64_to_ptr(addr: UInt64) -> RawPtr
  trusted(reason: "dm_rt_ffi_u64_to_ptr converts UInt64 address to RawPtr via uintptr_t without dereferencing") do
    dm_rt.ffi_rt_u64_to_ptr(addr)
  end
end

# Computes `base + offset` in bytes using wrap-safe pointer-integer arithmetic.
pub def ptr_add(base: RawPtr, offset: UInt64) -> RawPtr
  trusted(reason: "dm_rt_ffi_ptr_add computes byte-offset pointer via uintptr_t arithmetic without dereferencing") do
    dm_rt.ffi_rt_ptr_add(base, offset)
  end
end

# Reads an unaligned UInt8 at `base + offset` (returns 0 if `base` is null).
pub def read_u8(base: RawPtr, offset: UInt64) -> UInt8
  return 0_u8 if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is readable for 1 byte; C helper uses memcpy") do
    dm_rt.ffi_rt_read_u8(base, offset)
  end
end

# Reads an unaligned host-endian UInt16 at `base + offset` (returns 0 if `base` is null).
pub def read_u16(base: RawPtr, offset: UInt64) -> UInt16
  return 0_u16 if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is readable for 2 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_read_u16(base, offset)
  end
end

# Reads an unaligned host-endian UInt32 at `base + offset` (returns 0 if `base` is null).
pub def read_u32(base: RawPtr, offset: UInt64) -> UInt32
  return 0_u32 if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is readable for 4 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_read_u32(base, offset)
  end
end

# Reads an unaligned host-endian UInt64 at `base + offset` (returns 0 if `base` is null).
pub def read_u64(base: RawPtr, offset: UInt64) -> UInt64
  return 0_u64 if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is readable for 8 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_read_u64(base, offset)
  end
end

# Writes a UInt8 at `base + offset` (no-op if `base` is null).
pub def write_u8!(base: RawPtr, offset: UInt64, val: UInt8)
  return if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is writable for 1 byte; C helper uses memcpy") do
    dm_rt.ffi_rt_write_u8(base, offset, val)
  end
end

# Writes a host-endian UInt16 at `base + offset` (no-op if `base` is null).
pub def write_u16!(base: RawPtr, offset: UInt64, val: UInt16)
  return if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is writable for 2 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_write_u16(base, offset, val)
  end
end

# Writes a host-endian UInt32 at `base + offset` (no-op if `base` is null).
pub def write_u32!(base: RawPtr, offset: UInt64, val: UInt32)
  return if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is writable for 4 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_write_u32(base, offset, val)
  end
end

# Writes a host-endian UInt64 at `base + offset` (no-op if `base` is null).
pub def write_u64!(base: RawPtr, offset: UInt64, val: UInt64)
  return if Ffi.null?(base)
  trusted(reason: "caller guarantees base + offset is writable for 8 bytes; C helper uses memcpy") do
    dm_rt.ffi_rt_write_u64(base, offset, val)
  end
end

# Copies `len` bytes from `src` to `dst` safely even when the regions overlap.
pub def memmove!(dst: RawPtr, src: RawPtr, len: UInt64)
  return if len == 0_u64 || Ffi.null?(dst) || Ffi.null?(src)
  trusted(reason: "caller guarantees dst and src are valid for len bytes; libc memmove handles overlap") do
    _ = libc.ffi_c_memmove(dst, src, len)
  end
end

# Fills `len` bytes starting at `dst` with `byte`.
pub def memset!(dst: RawPtr, byte: UInt8, len: UInt64)
  return if len == 0_u64 || Ffi.null?(dst)
  trusted(reason: "caller guarantees dst is writable for len bytes before calling libc memset") do
    _ = libc.ffi_c_memset(dst, byte.to_int, len)
  end
end
