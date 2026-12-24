# Demantoid Standard Library — C FFI Ergonomics, Allocator-Typed RAII & Sandbox Wrappers
#
# Idiomatic Demantoid C-Binding Pattern:
#   1. Declare C ABI structs with `#[repr(C)]` and external C functions with `extern_spec`
#      (specifying `allocator: :libc | :dme | :custom(free: "...") | :none` and ownership).
#   2. Wrap opaque C handles (`RawPtr`) in move-only RAII structs (`CAllocBuf`, `DmeRawBuf`,
#      `ForeignHandle`), isolating raw C calls inside audited `trusted(reason: "...") do ... end`.

module StdOsFfi

import std.prelude

extern_spec("libc", allocator: :libc)
  def ffi_c_strlen(borrows s: CStr) -> Size as "strlen"
  def ffi_c_atoi(borrows s: CStr) -> Int32 as "atoi"
  safe def ffi_c_abs(x: Int32) -> Int32 as "abs"
  #[cfg(unix)]
  safe def ffi_c_getpid -> res: Int32 as "getpid"
    ensures res > 0_i32
  end
  def ffi_c_memcmp(borrows a: RawPtr, borrows b: RawPtr, n: Size) -> Int32 as "memcmp"
  def ffi_c_memmove(borrows_mut dst: RawPtr, borrows src: RawPtr, n: Size) -> RawPtr as "memmove"
  def ffi_c_memset(borrows_mut dst: RawPtr, ch: Int32, n: Size) -> RawPtr as "memset"
  def ffi_c_realloc(ptr: RawPtr, new_size: Size) -> returns_owned(allocator: :libc, nullable: true) RawPtr as "realloc"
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
extern_spec("kernel32", link: "kernel32", allocator: :none)
  safe def ffi_win_get_current_process_id -> UInt32 as "GetCurrentProcessId"
end

extern_spec("dm_rt", allocator: :dme)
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
  # DME Radix Segment Registry O(1) ownership checks
  def ffi_rt_dme_owns_ptr(p: RawPtr) -> UInt8 as "dm_rt_dme_owns_ptr"
  def ffi_rt_dme_ptr_kind(p: RawPtr) -> UInt8 as "dm_rt_dme_ptr_kind"
  # DME C-ABI Allocator Hooks (for C libraries accepting custom allocators)
  def ffi_rt_dme_malloc(size: Size) -> returns_owned(allocator: :dme, nullable: true) RawPtr as "dm_rt_dme_malloc"
  def ffi_rt_dme_calloc(nmemb: Size, size: Size) -> returns_owned(allocator: :dme, nullable: true) RawPtr as "dm_rt_dme_calloc"
  def ffi_rt_dme_realloc(ptr: RawPtr, new_size: Size) -> returns_owned(allocator: :dme, nullable: true) RawPtr as "dm_rt_dme_realloc"
  def ffi_rt_dme_free(consumes(allocator: :dme) ptr: RawPtr) as "dm_rt_dme_free"
  def ffi_rt_dme_usable_size(p: RawPtr) -> Size as "dm_rt_dme_usable_size"
  def ffi_rt_dme_aligned_alloc(align: Size, size: Size) -> returns_owned(allocator: :dme, nullable: true) RawPtr as "dm_rt_dme_aligned_alloc"
  def ffi_rt_dme_zalloc(opaque: RawPtr, items: UInt32, size: UInt32) -> RawPtr as "dm_rt_dme_zalloc"
  def ffi_rt_dme_zfree(opaque: RawPtr, address: RawPtr) as "dm_rt_dme_zfree"
  # DME Scoped C Allocation Tracker
  safe def ffi_rt_dme_tracker_begin as "dm_rt_dme_tracker_begin"
  safe def ffi_rt_dme_tracker_end -> Int64 as "dm_rt_dme_tracker_end"
  safe def ffi_rt_dme_tracker_live_count -> Int64 as "dm_rt_dme_tracker_live_count"
  safe def ffi_rt_dme_tracker_live_bytes -> Int64 as "dm_rt_dme_tracker_live_bytes"
  # Process-level isolation runtime (`sandbox: :process`)
  def ffi_rt_sandbox_run_process_raw(
    worker_ptr: RawPtr,
    borrows in_ptr: RawPtr,
    in_len: Size,
    borrows_mut out_buf: RawPtr,
    out_cap: Size,
    mut out_len: Size,
    timeout_ms: UInt32,
    mem_limit_mb: UInt32,
    cpu_limit_secs: UInt32,
    mut worker_rc_out: Int32
  ) -> Int32 as "dm_rt_sandbox_run_process_raw"
end

# ============================================================
# Null-Safe Pointer Checks & DME Ownership Introspection
# ============================================================

pub trusted(reason: "null pointer sentinel without dereferencing") def null -> RawPtr = Ffi.null

pub trusted(reason: "null pointer predicate without dereferencing") def null?(ptr: RawPtr) -> Bool = Ffi.null?(ptr)

# Returns true if `p` belongs to a live Demantoid DME segment (O(1) lock-free radix lookup).
pub trusted(reason: "O(1) lock-free DME segment registry lookup without dereferencing") def dme_owns_ptr?(p: RawPtr) -> Bool
  dm_rt.ffi_rt_dme_owns_ptr(p) != 0_u8
end

# Returns the DME segment kind: 0=FOREIGN, 1=NORMAL, 2=HUGE_HEAD, 3=HUGE_CONT.
pub trusted(reason: "O(1) lock-free DME segment kind lookup without dereferencing") def dme_ptr_kind(p: RawPtr) -> UInt8
  dm_rt.ffi_rt_dme_ptr_kind(p)
end

# Converts an opaque `RawPtr` to its integer address representation without dereferencing.
pub trusted(reason: "dm_rt_ffi_ptr_to_u64 casts RawPtr to UInt64 via uintptr_t without dereferencing") def ptr_to_u64(p: RawPtr) -> UInt64
  dm_rt.ffi_rt_ptr_to_u64(p)
end

# ============================================================
# Low-Level Raw Pointer & Libc Allocation Primitives (Trusted)
# ============================================================

pub trusted def from_cstr(ptr: CStr) -> String
  Ffi.from_cstr(ptr)
end

pub trusted def bytes_from_ptr(ptr: RawPtr, len: Size) -> Bytes
  if Ffi.null?(ptr) || len == 0_u64
    "".as_bytes
  else
    Ffi.bytes_from_ptr(ptr, len)
  end
end

pub trusted def string_from_ptr(ptr: RawPtr, len: Size) -> String
  if Ffi.null?(ptr) || len == 0_u64
    ""
  else
    Ffi.string_from_ptr(ptr, len)
  end
end

pub trusted def cstr_len(ptr: CStr) -> Size
  Ffi.cstr_len(ptr)
end

# Allocates `bytes` zero-initialized bytes from the C `libc` heap (`calloc`).
# Must be freed with `ffi.free` (or wrapped in `CAllocBuf`), NEVER with `dm_rt_dme_free`.
pub trusted def alloc(bytes: Size) -> RawPtr
  Ffi.alloc(bytes)
end

# Frees a `libc`-allocated pointer (`dm_rt_ffi_free` traps if `ptr` belongs to DME).
pub trusted def free(ptr: RawPtr)
  if !Ffi.null?(ptr)
    Ffi.free(ptr)
  end
end

# Reconstructs an opaque `RawPtr` from an integer address.
pub trusted def u64_to_ptr(addr: UInt64) -> RawPtr
  dm_rt.ffi_rt_u64_to_ptr(addr)
end

# Computes `base + offset` in bytes using wrap-safe pointer-integer arithmetic.
pub trusted def ptr_add(base: RawPtr, offset: UInt64) -> RawPtr
  dm_rt.ffi_rt_ptr_add(base, offset)
end

# Reads an unaligned UInt8 at `base + offset` (returns 0 if `base` is null).
pub trusted def read_u8(base: RawPtr, offset: UInt64) -> UInt8
  return 0_u8 if Ffi.null?(base)
  dm_rt.ffi_rt_read_u8(base, offset)
end

# Reads an unaligned host-endian UInt16 at `base + offset` (returns 0 if `base` is null).
pub trusted def read_u16(base: RawPtr, offset: UInt64) -> UInt16
  return 0_u16 if Ffi.null?(base)
  dm_rt.ffi_rt_read_u16(base, offset)
end

# Reads an unaligned host-endian UInt32 at `base + offset` (returns 0 if `base` is null).
pub trusted def read_u32(base: RawPtr, offset: UInt64) -> UInt32
  return 0_u32 if Ffi.null?(base)
  dm_rt.ffi_rt_read_u32(base, offset)
end

# Reads an unaligned host-endian UInt64 at `base + offset` (returns 0 if `base` is null).
pub trusted def read_u64(base: RawPtr, offset: UInt64) -> UInt64
  return 0_u64 if Ffi.null?(base)
  dm_rt.ffi_rt_read_u64(base, offset)
end

# Writes a UInt8 at `base + offset` (no-op if `base` is null).
pub trusted def write_u8!(base: RawPtr, offset: UInt64, val: UInt8)
  return if Ffi.null?(base)
  dm_rt.ffi_rt_write_u8(base, offset, val)
end

# Writes a host-endian UInt16 at `base + offset` (no-op if `base` is null).
pub trusted def write_u16!(base: RawPtr, offset: UInt64, val: UInt16)
  return if Ffi.null?(base)
  dm_rt.ffi_rt_write_u16(base, offset, val)
end

# Writes a host-endian UInt32 at `base + offset` (no-op if `base` is null).
pub trusted def write_u32!(base: RawPtr, offset: UInt64, val: UInt32)
  return if Ffi.null?(base)
  dm_rt.ffi_rt_write_u32(base, offset, val)
end

# Writes a host-endian UInt64 at `base + offset` (no-op if `base` is null).
pub trusted def write_u64!(base: RawPtr, offset: UInt64, val: UInt64)
  return if Ffi.null?(base)
  dm_rt.ffi_rt_write_u64(base, offset, val)
end

# Copies `len` bytes from `src` to `dst` safely even when the regions overlap.
pub trusted def memmove!(dst: RawPtr, src: RawPtr, len: UInt64)
  return if len == 0_u64 || Ffi.null?(dst) || Ffi.null?(src)
  _ = libc.ffi_c_memmove(dst, src, len)
end

# Fills `len` bytes starting at `dst` with `byte`.
pub trusted def memset!(dst: RawPtr, byte: UInt8, len: UInt64)
  return if len == 0_u64 || Ffi.null?(dst)
  _ = libc.ffi_c_memset(dst, byte.to_int, len)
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
  libc.ffi_c_abs(x)
end

#[cfg(unix)]
pub def c_getpid -> Int32
  libc.ffi_c_getpid
end

#[cfg(windows)]
pub def c_getpid -> Int32
  kernel32.ffi_win_get_current_process_id.to_i32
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
# First-Class Allocator-Typed RAII FFI Wrappers
# ============================================================

# Move-only RAII buffer allocated on the C `libc` heap (`malloc`/`calloc`/`realloc`/`free`).
# Disjoint at the type level from `DmeRawBuf` to prevent allocator mismatches.
pub struct CAllocBuf
  ptr: RawPtr
  len: Size
end

impl Drop for CAllocBuf
  def drop!
    free!
  end
end

impl CAllocBuf
  pub def alloc(bytes: Size) -> Option[CAllocBuf]
    n = if bytes == 0_u64 then 1_u64 else bytes end
    p = trusted(reason: "Ffi.alloc allocates n zeroed bytes on the libc heap") do
      Ffi.alloc(n)
    end
    if Ffi.null?(p)
      None
    else
      Some(CAllocBuf.new(ptr: p, len: bytes))
    end
  end

  # Takes ownership of a `libc`-allocated pointer (e.g. from `strdup`/`realpath`).
  # Rejects null pointers and any pointer owned by Demantoid's DME allocator.
  pub trusted def from_raw(ptr: RawPtr, len: Size) -> Option[CAllocBuf]
    return None if Ffi.null?(ptr) || dme_owns_ptr?(ptr)
    Some(CAllocBuf.new(ptr: ptr, len: len))
  end

  # Resizes the `libc` allocation in place; preserves the original pointer on OOM.
  pub def realloc!(new_len: Size) -> Bool
    n = if new_len == 0_u64 then 1_u64 else new_len end
    new_p = trusted(reason: "libc realloc resizes owned CAllocBuf pointer and preserves old block on OOM") do
      libc.ffi_c_realloc(@ptr, n)
    end
    if Ffi.null?(new_p)
      false
    else
      @ptr = new_p
      @len = new_len
      true
    end
  end

  pub trusted(reason: "non-dereferencing borrowed pointer accessor for live CAllocBuf") def as_ptr -> RawPtr
    @ptr
  end

  pub def len -> Size
    @len
  end

  pub def empty? -> Bool
    @len == 0_u64
  end

  pub def valid? -> Bool
    !Ffi.null?(@ptr)
  end

  # Releases ownership without freeing (e.g. when transferring to C via `consumes`).
  pub trusted def into_raw! -> RawPtr
    p = @ptr
    @ptr = Ffi.null
    @len = 0_u64
    p
  end

  pub def free!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      @len = 0_u64
      trusted(reason: "CAllocBuf::free! releases owned libc pointer exactly once") do
        Ffi.free(p)
      end
    end
  end
end

# Move-only RAII buffer allocated on Demantoid's DME allocator (`dm_rt_dme_*`).
# Disjoint at the type level from `CAllocBuf`: cannot be accidentally freed with `libc::free`.
pub struct DmeRawBuf
  ptr: RawPtr
  len: Size
end

impl Drop for DmeRawBuf
  def drop!
    free!
  end
end

impl DmeRawBuf
  pub def alloc(bytes: Size) -> Option[DmeRawBuf]
    n = if bytes == 0_u64 then 1_u64 else bytes end
    p = trusted(reason: "dm_rt_dme_calloc allocates n zeroed bytes in DME") do
      dm_rt.ffi_rt_dme_calloc(1_u64, n)
    end
    if Ffi.null?(p)
      None
    else
      Some(DmeRawBuf.new(ptr: p, len: bytes))
    end
  end

  # Takes ownership of a DME-allocated raw pointer; rejects null or foreign pointers.
  pub trusted def from_raw(ptr: RawPtr, len: Size) -> Option[DmeRawBuf]
    return None if Ffi.null?(ptr) || !dme_owns_ptr?(ptr)
    Some(DmeRawBuf.new(ptr: ptr, len: len))
  end

  # Resizes the DME allocation; preserves the original pointer on OOM.
  pub def realloc!(new_len: Size) -> Bool
    n = if new_len == 0_u64 then 1_u64 else new_len end
    new_p = trusted(reason: "dm_rt_dme_realloc resizes owned DmeRawBuf and preserves old block on OOM") do
      dm_rt.ffi_rt_dme_realloc(@ptr, n)
    end
    if Ffi.null?(new_p)
      false
    else
      @ptr = new_p
      @len = new_len
      true
    end
  end

  pub def usable_size -> Size
    return 0_u64 if Ffi.null?(@ptr)
    trusted(reason: "dm_rt_dme_usable_size queries DME allocation size for live DmeRawBuf") do
      dm_rt.ffi_rt_dme_usable_size(@ptr)
    end
  end

  pub trusted(reason: "non-dereferencing borrowed pointer accessor for live DmeRawBuf") def as_ptr -> RawPtr
    @ptr
  end

  pub def len -> Size
    @len
  end

  pub def empty? -> Bool
    @len == 0_u64
  end

  pub def valid? -> Bool
    !Ffi.null?(@ptr)
  end

  # Releases ownership without freeing (e.g. when passing to C with a DME free callback).
  pub trusted def into_raw! -> RawPtr
    p = @ptr
    @ptr = Ffi.null
    @len = 0_u64
    p
  end

  pub def free!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      @len = 0_u64
      trusted(reason: "DmeRawBuf::free! releases owned DME pointer exactly once") do
        dm_rt.ffi_rt_dme_free(p)
      end
    end
  end
end

# Validated NUL-terminated C string guaranteed to contain no interior NUL (`\0`) bytes.
pub struct CString
  inner: String
end

impl CString
  pub def try_new(s: StrView) -> Result[CString, String]
    n = s.size
    i = 0
    while i < n
      if s.byte_at(i) == 0_u8
        return Err("CString: interior NUL byte at offset #{i}")
      end
      i += 1
    end
    Ok(CString.new(inner: s.to_string))
  end

  pub def as_cstr -> CStr
    @inner.as_cstr
  end

  pub def as_str -> StrView
    @inner.as_str
  end

  pub def len -> Size
    @inner.size.to_size
  end

  pub def empty? -> Bool
    @inner.empty?
  end
end

# Move-only RAII wrapper for opaque C handles freed by a custom destructor (e.g. `X509_free`,
# `SSL_CTX_free`, `sqlite3_close_v2`, `fclose`).
pub struct ForeignHandle
  ptr: RawPtr
  dtor: Fn(RawPtr)
end

impl Drop for ForeignHandle
  def drop!
    close!
  end
end

impl ForeignHandle
  pub trusted def from_raw(ptr: RawPtr, dtor: Fn(RawPtr)) -> Option[ForeignHandle]
    return None if Ffi.null?(ptr)
    Some(ForeignHandle.new(ptr: ptr, dtor: dtor))
  end

  pub trusted(reason: "non-dereferencing borrowed pointer accessor for live ForeignHandle") def as_ptr -> RawPtr
    @ptr
  end

  pub def valid? -> Bool
    !Ffi.null?(@ptr)
  end

  # Releases ownership without invoking the destructor.
  pub trusted def into_raw! -> RawPtr
    p = @ptr
    @ptr = Ffi.null
    p
  end

  # Supports conditional ownership transfer to C (e.g. `SSL_CTX_add_extra_chain_cert`):
  # if `transferred` is true, disarms Drop; otherwise retains ownership so Drop frees it.
  pub def transfer_if!(transferred: Bool) -> Bool
    if transferred
      @ptr = Ffi.null
      true
    else
      false
    end
  end

  pub def close!
    if !Ffi.null?(@ptr)
      p = @ptr
      @ptr = Ffi.null
      f = @dtor
      f.call(p)
    end
  end
end

# Null-initialized slot for C out-parameters (`T** out_ptr`).
pub struct OutSlot
  ptr: RawPtr
end

impl OutSlot
  pub def empty -> OutSlot
    OutSlot.new(ptr: Ffi.null)
  end

  pub def null? -> Bool
    Ffi.null?(@ptr)
  end

  pub trusted(reason: "non-dereferencing accessor for OutSlot raw pointer") def get -> RawPtr
    @ptr
  end

  pub trusted def set!(p: RawPtr)
    @ptr = p
  end

  pub trusted def take_raw! -> RawPtr
    p = @ptr
    @ptr = Ffi.null
    p
  end
end

# RAII leak-checking tracker for C libraries configured with DME allocator hooks (`L9`).
# Tracks live DME allocations made via `dm_rt_dme_malloc`/`calloc`/`realloc`/`free`/`zalloc`/`zfree`.
pub struct DmeScopedCTracker
  active: Bool
end

impl Drop for DmeScopedCTracker
  def drop!
    _ = finish!
  end
end

impl DmeScopedCTracker
  pub def begin -> DmeScopedCTracker
    dm_rt.ffi_rt_dme_tracker_begin
    DmeScopedCTracker.new(active: true)
  end

  pub def live_count -> Int64
    dm_rt.ffi_rt_dme_tracker_live_count
  end

  pub def live_bytes -> Int64
    dm_rt.ffi_rt_dme_tracker_live_bytes
  end

  pub def finish! -> Int64
    return 0 if !@active
    @active = false
    dm_rt.ffi_rt_dme_tracker_end
  end
end

# ============================================================
# Process-Level Sandbox (`sandbox: :process`) & Tainted Output
# ============================================================

# Untrusted bytes copied out of an isolated sandbox (copy-on-verify).
# Callers must validate length/invariants before consuming the payload.
pub struct TaintedBytes
  data: Array[UInt8]
end

impl TaintedBytes
  pub def len -> Int64
    @data.size.to_int
  end

  pub def empty? -> Bool
    @data.size == 0_u64
  end

  pub def verify_max_len(max_bytes: Int64) -> Result[Array[UInt8], String]
    n = @data.size.to_int
    if n < 0 || n > max_bytes
      Err("TaintedBytes: length #{n} exceeds allowed maximum #{max_bytes}")
    else
      Ok(@data.as_bytes.to_array)
    end
  end

  pub def verify_non_empty(max_bytes: Int64) -> Result[Array[UInt8], String]
    n = @data.size.to_int
    if n <= 0 || n > max_bytes
      Err("TaintedBytes: length #{n} outside valid range 1..=#{max_bytes}")
    else
      Ok(@data.as_bytes.to_array)
    end
  end
end

pub enum SandboxResult = Ok(TaintedBytes, Int32) | Crashed | Timeout | SpawnError

# Runs a C worker callback in an isolated child process (`fork` + `pipe` + `RLIMIT_AS`/`RLIMIT_CPU`
# + `poll` timeout + `SIGKILL`), copying output bytes into DME-owned `TaintedBytes`.
pub trusted def run_process_sandbox(
  worker_ptr: RawPtr,
  input: Bytes,
  max_out_bytes: Size,
  timeout_ms: UInt32,
  mem_limit_mb: UInt32,
  cpu_limit_secs: UInt32
) -> SandboxResult
  cap = if max_out_bytes == 0_u64 then 1_u64 else max_out_bytes end
  out_buf = Array[UInt8].with_capacity(cap)
  out_buf.resize!(cap)
  out_len: Size = 0_u64
  worker_rc: Int32 = 0_i32
  in_ptr = if input.size == 0_u64 then Ffi.null else input.as_ptr end
  status = dm_rt.ffi_rt_sandbox_run_process_raw(
    worker_ptr,
    in_ptr,
    input.size,
    out_buf.as_mut_ptr,
    cap,
    mut out_len,
    timeout_ms,
    mem_limit_mb,
    cpu_limit_secs,
    mut worker_rc
  )
  if status == 0_i32
    final_len = if out_len > cap then cap else out_len end
    out_buf.resize!(final_len)
    SandboxResult::Ok(TaintedBytes.new(data: take out_buf), worker_rc)
  elsif status == 1_i32
    SandboxResult::Crashed
  elsif status == 2_i32
    SandboxResult::Timeout
  else
    SandboxResult::SpawnError
  end
end
