# Demantoid Standard Library — Low-Level POSIX Syscalls, RAII OwnedFd, Pipe, Mmap & Signals
# Consolidates POSIX descriptor/mmap/poll primitives and async-signal-safe signal traps
# with unified `Result[T, IoError]` error reporting.

module StdOsSys

import std.prelude
import std.error
import std.io
import std.os.ffi

# Memory protection flags (POSIX PROT_*)
pub const PROT_NONE: Int32 = 0_i32
pub const PROT_READ: Int32 = 1_i32
pub const PROT_WRITE: Int32 = 2_i32
pub const PROT_EXEC: Int32 = 4_i32

# Memory mapping flags (portable Demantoid ABI for dm_sys_mmap)
pub const MAP_SHARED: Int32 = 1_i32
pub const MAP_PRIVATE: Int32 = 2_i32
pub const MAP_ANONYMOUS: Int32 = 4_i32

# Poll event masks (portable Demantoid ABI for dm_sys_poll_fd)
pub const POLLIN: Int32 = 1_i32
pub const POLLOUT: Int32 = 2_i32
pub const POLLERR: Int32 = 4_i32
pub const POLLHUP: Int32 = 8_i32

# Standard signal numbers (OS-specific via #[cfg])
pub const SIGHUP: Int32 = 1_i32
pub const SIGINT: Int32 = 2_i32
pub const SIGKILL: Int32 = 9_i32
pub const SIGSEGV: Int32 = 11_i32
pub const SIGPIPE: Int32 = 13_i32
pub const SIGALRM: Int32 = 14_i32
pub const SIGTERM: Int32 = 15_i32

#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGABRT: Int32 = 6_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGBUS: Int32 = 10_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGSYS: Int32 = 12_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGSTOP: Int32 = 17_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGTSTP: Int32 = 18_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGCONT: Int32 = 19_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGCHLD: Int32 = 20_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGUSR1: Int32 = 30_i32
#[cfg(any(os = "macos", os = "freebsd"))]
pub const SIGUSR2: Int32 = 31_i32
#[cfg(any(os = "macos", os = "freebsd"))]
const MAX_SIGNAL: Int32 = 32_i32

#[cfg(windows)]
pub const SIGBUS: Int32 = 7_i32
#[cfg(windows)]
pub const SIGCHLD: Int32 = 17_i32
#[cfg(windows)]
pub const SIGCONT: Int32 = 18_i32
#[cfg(windows)]
pub const SIGSTOP: Int32 = 19_i32
#[cfg(windows)]
pub const SIGTSTP: Int32 = 20_i32
#[cfg(windows)]
pub const SIGABRT: Int32 = 22_i32
#[cfg(windows)]
pub const SIGSYS: Int32 = 29_i32
#[cfg(windows)]
pub const SIGUSR1: Int32 = 30_i32
#[cfg(windows)]
pub const SIGUSR2: Int32 = 31_i32
#[cfg(windows)]
const MAX_SIGNAL: Int32 = 32_i32

#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGABRT: Int32 = 6_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGBUS: Int32 = 7_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGUSR1: Int32 = 10_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGUSR2: Int32 = 12_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGCHLD: Int32 = 17_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGCONT: Int32 = 18_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGSTOP: Int32 = 19_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGTSTP: Int32 = 20_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
pub const SIGSYS: Int32 = 31_i32
#[cfg(not(any(os = "macos", os = "freebsd", windows)))]
const MAX_SIGNAL: Int32 = 64_i32

# Linux eventfd flags (portable Demantoid ABI for dm_sys_eventfd)
pub const EFD_CLOEXEC: Int32 = 1_i32
pub const EFD_NONBLOCK: Int32 = 2_i32
pub const EFD_SEMAPHORE: Int32 = 4_i32

# Linux memfd_create flags (portable Demantoid ABI for dm_sys_memfd_create)
pub const MFD_CLOEXEC: UInt32 = 1_u32
pub const MFD_ALLOW_SEALING: UInt32 = 2_u32

extern_spec("dm_rt")
  def sys_rt_errno -> Int32 as "dm_sys_errno"
  def sys_rt_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
  def sys_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def sys_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> res: Int64 as "dm_fs_read"
    ensures res >= -1
  end
  def sys_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> res: Int64 as "dm_fs_write"
    ensures res >= -1
  end
  def sys_rt_pipe(mut out_r: Int32, mut out_w: Int32) -> Int32 as "dm_sys_pipe"
  def sys_rt_fcntl_nonblock(fd: Int32, enable: Int32) -> Int32 as "dm_sys_fcntl_nonblock"
  def sys_rt_mmap(len: Int64, prot: Int32, flags: Int32, fd: Int32, offset: Int64) -> RawPtr as "dm_sys_mmap"
  def sys_rt_munmap(ptr: RawPtr, len: Int64) -> Int32 as "dm_sys_munmap"
  def sys_rt_mprotect(ptr: RawPtr, len: Int64, prot: Int32) -> Int32 as "dm_sys_mprotect"
  def sys_rt_poll_fd(fd: Int32, events: Int32, timeout_ms: Int32) -> Int32 as "dm_sys_poll_fd"
  def sys_rt_ioctl_ptr(fd: Int32, request: UInt64, arg: RawPtr) -> Int32 as "dm_sys_ioctl_ptr"
  def sys_rt_ioctl_val(fd: Int32, request: UInt64, arg: UInt64) -> Int32 as "dm_sys_ioctl_val"
  def sys_rt_eventfd(initval: UInt32, flags: Int32) -> Int32 as "dm_sys_eventfd"
  def sys_rt_memfd_create(name: ffi.CStr, flags: UInt32) -> Int32 as "dm_sys_memfd_create"
  def sys_rt_madvise_dontneed(ptr: RawPtr, len: Int64) -> Int32 as "dm_sys_madvise_dontneed"
  def sys_rt_sig_install_flag(sig: Int32) -> Int32 as "dm_sig_install_flag"
  def sys_rt_sig_check_flag(sig: Int32) -> Bool as "dm_sig_check_flag"
  def sys_rt_sig_clear_flag(sig: Int32) as "dm_sig_clear_flag"
  def sys_rt_sig_take_flag(sig: Int32) -> Bool as "dm_sig_take_flag"
  def sys_rt_sig_ignore(sig: Int32) -> Int32 as "dm_sig_ignore"
  def sys_rt_sig_send(pid: Int64, sig: Int32) -> Int32 as "dm_sig_send"
  def sys_rt_pid -> res: Int64 as "dm_os_pid"
    ensures res > 0
  end
end

extern_spec("libc")
  def sys_c_memcpy(dst: RawPtr, src: RawPtr, n: Size) -> RawPtr as "memcpy"
  def sys_c_memset(dst: RawPtr, ch: Int32, n: Size) -> RawPtr as "memset"
  def sys_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as "memcmp"
end

# ============================================================
# Verified Page Alignment & Protection Bitflag Kernels (Formally Verified)
# ============================================================

pub verified total def page_align_up(size: UInt64, page_size: UInt64) -> res: UInt64
  requires page_size > 0
  requires size <= UInt64::MAX - page_size
  ensures  ((size % page_size) == 0 ==> res == size)
  ensures  ((size % page_size) != 0 ==> res == size + (page_size - (size % page_size)))

  rem = size % page_size
  if rem == 0
    size
  else
    size + (page_size - rem)
  end
end

pub verified total def page4k_align_up(size: UInt64) -> res: UInt64
  requires size <= UInt64::MAX - 4096
  ensures  res >= size && res < size + 4096 && (res % 4096) == 0

  rem = size % 4096
  if rem == 0
    size
  else
    size + (4096 - rem)
  end
end

pub verified total def page_count(size: UInt64, page_size: UInt64) -> res: UInt64
  requires page_size > 0
  requires size <= UInt64::MAX - page_size
  ensures  (size == 0 ==> res == 0)
  ensures  (size > 0 ==> res == ((size - 1) / page_size) + 1)

  if size == 0
    0
  else
    ((size - 1) / page_size) + 1
  end
end

# Composes POSIX PROT_READ(1) + PROT_WRITE(2) + PROT_EXEC(4) bitmask without bitwise ops
pub verified total def prot_flags(read: Bool, write: Bool, exec: Bool) -> res: Int64
  ensures res >= 0 && res <= 7

  r = if read then 1 else 0 end
  w = if write then 2 else 0 end
  x = if exec then 4 else 0 end
  r + w + x
end

pub def page_align_down(addr: UInt64, page_size: UInt64) -> UInt64
  return addr if page_size == 0_u64
  addr - (addr % page_size)
end

pub def prot_valid?(prot: Int32) -> Bool
  prot >= 0_i32 && prot <= 7_i32
end

pub def prot_is_wx?(prot: Int32) -> Bool
  (prot & 6_i32) == 6_i32
end

pub def mmap_span_valid?(offset: UInt64, len: UInt64, total_len: UInt64) -> Bool
  offset <= total_len && len <= total_len - offset
end

# ============================================================
# Errno, Strerror, Fcntl & Poll Helpers
# ============================================================

def i64_to_io_err(n: Int64) -> IoError
  code: Int32 = n
  IoError.from_errno(code)
end

pub def errno -> Int32
  trusted(reason: "dm_sys_errno reads thread-local C errno") do
    dm_rt.sys_rt_errno
  end
end

pub def strerror(err: Int32) -> String
  out = ""
  trusted(reason: "dm_sys_strerror formats errno into owned out String") do
    dm_rt.sys_rt_strerror(mut out, err)
  end
  out
end

def fcntl_nonblock_impl(fd: Int32, enable: Bool) -> Result[Unit, IoError]
  return Err(IoError.invalid("invalid file descriptor")) if fd < 0_i32
  flag: Int32 = if enable then 1_i32 else 0_i32 end
  rc = trusted(reason: "dm_sys_fcntl_nonblock toggles O_NONBLOCK on a valid fd") do
    dm_rt.sys_rt_fcntl_nonblock(fd, flag)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

pub def fcntl_nonblock(fd: Int32, enable: Bool) -> Result[Unit, IoError]
  fcntl_nonblock_impl(fd, enable)
end

def poll_fd_impl(fd: Int32, events: Int32, timeout_ms: Int32) -> Result[Int32, IoError]
  return Err(IoError.invalid("invalid file descriptor")) if fd < 0_i32
  rc = trusted(reason: "dm_sys_poll_fd invokes POSIX poll(2) on a single validated fd") do
    dm_rt.sys_rt_poll_fd(fd, events, timeout_ms)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(rc)
  end
end

pub def poll_fd(fd: Int32, events: Int32, timeout_ms: Int32) -> Result[Int32, IoError]
  poll_fd_impl(fd, events, timeout_ms)
end

# Invokes POSIX ioctl(2) with a pointer argument (`arg` may be null for no-arg requests).
pub def ioctl_ptr(fd: Int32, request: UInt64, arg: RawPtr) -> Result[Int32, IoError]
  return Err(IoError.invalid("invalid file descriptor")) if fd < 0_i32
  rc = trusted(reason: "dm_sys_ioctl_ptr invokes non-variadic ioctl(fd, request, ptr) on a validated fd") do
    dm_rt.sys_rt_ioctl_ptr(fd, request, arg)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(rc)
  end
end

# Invokes POSIX ioctl(2) with an integer/value argument.
pub def ioctl_val(fd: Int32, request: UInt64, arg: UInt64) -> Result[Int32, IoError]
  return Err(IoError.invalid("invalid file descriptor")) if fd < 0_i32
  rc = trusted(reason: "dm_sys_ioctl_val invokes non-variadic ioctl(fd, request, ulong) on a validated fd") do
    dm_rt.sys_rt_ioctl_val(fd, request, arg)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(rc)
  end
end

# Creates a Linux eventfd(2) wrapped in an RAII `OwnedFd` (defaults to `EFD_CLOEXEC`).
#[cfg(os = "linux")]
pub def eventfd(initval: UInt32, flags: Int32 = 1_i32) -> Result[OwnedFd, IoError]
  fd = trusted(reason: "dm_sys_eventfd creates an eventfd and wraps the returned fd in OwnedFd") do
    dm_rt.sys_rt_eventfd(initval, flags)
  end
  if fd < 0_i32
    Err(IoError.from_errno(fd))
  else
    Ok(OwnedFd.from_raw(fd))
  end
end

#[cfg(not(os = "linux"))]
pub def eventfd(initval: UInt32, flags: Int32 = 1_i32) -> Result[OwnedFd, IoError]
  _ = initval
  _ = flags
  Err(IoError.unsupported("eventfd is only supported on Linux"))
end

# Creates a Linux anonymous memory-backed file via memfd_create(2) wrapped in an RAII `OwnedFd`.
#[cfg(os = "linux")]
pub def memfd_create(name: StrView, flags: UInt32 = 1_u32) -> Result[OwnedFd, IoError]
  owned = name.to_string
  fd = trusted(reason: "owned.as_cstr guarantees a NUL-terminated buffer for memfd_create(2)") do
    dm_rt.sys_rt_memfd_create(owned.as_cstr, flags)
  end
  if fd < 0_i32
    Err(IoError.from_errno(fd))
  else
    Ok(OwnedFd.from_raw(fd))
  end
end

#[cfg(not(os = "linux"))]
pub def memfd_create(name: StrView, flags: UInt32 = 1_u32) -> Result[OwnedFd, IoError]
  _ = name
  _ = flags
  Err(IoError.unsupported("memfd_create is only supported on Linux"))
end

# Advises the kernel via madvise(2) `MADV_DONTNEED` to discard pages in `[ptr, ptr + len)`.
pub def madvise_dontneed(ptr: RawPtr, len: Int64) -> Result[Unit, IoError]
  if Ffi.null?(ptr) || len <= 0
    return Err(IoError.invalid("invalid madvise pointer or length"))
  end
  rc = trusted(reason: "dm_sys_madvise_dontneed invokes madvise(ptr, len, MADV_DONTNEED) on a non-null span") do
    dm_rt.sys_rt_madvise_dontneed(ptr, len)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

# ============================================================
# OwnedFd — RAII POSIX File Descriptor (`impl Drop`, `Reader`, `Writer`)
# ============================================================

pub struct OwnedFd
  fd: Int32
end

impl Drop for OwnedFd
  def drop!
    if @fd >= 0_i32
      trusted(reason: "RAII Drop closes the owned file descriptor exactly once") do
        _ = dm_rt.sys_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl Reader for OwnedFd
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    buf.resize!(max_len.to_size)
    n = trusted(reason: "buf resized to max_len guarantees buf.as_mut_ptr has capacity for max_len bytes") do
      dm_rt.sys_rt_read(@fd, buf.as_mut_ptr, max_len)
    end
    if n < 0
      buf.resize!(0_u64)
      return Err(i64_to_io_err(n))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end
end

impl Writer for OwnedFd
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    n = data.size.to_int
    return Ok(0) if n == 0
    written = trusted(reason: "data.as_ptr points to data.size valid readable bytes") do
      dm_rt.sys_rt_write(@fd, data.as_ptr, n)
    end
    if written < 0
      Err(i64_to_io_err(written))
    else
      Ok(written)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    Ok(Unit)
  end
end

impl OwnedFd
  pub def from_raw(fd: Int32) -> OwnedFd
    OwnedFd.new(fd: fd)
  end

  pub def invalid -> OwnedFd
    OwnedFd.new(fd: -1_i32)
  end

  pub def valid? -> Bool = @fd >= 0_i32
  pub def raw_fd -> Int32 = @fd

  # Relinquishes ownership and returns the raw fd without closing it.
  pub def into_raw! -> Int32
    raw = @fd
    @fd = -1_i32
    raw
  end

  pub def close! -> Result[Unit, IoError]
    return Ok(Unit) if @fd < 0_i32
    cur = @fd
    @fd = -1_i32
    rc = trusted(reason: "close! closes the owned fd and invalidates @fd to prevent double-close") do
      dm_rt.sys_rt_close(cur)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Unit)
    end
  end

  pub def set_nonblocking!(enable: Bool) -> Result[Unit, IoError]
    fcntl_nonblock_impl(@fd, enable)
  end

  pub def poll(events: Int32, timeout_ms: Int32) -> Result[Int32, IoError]
    poll_fd_impl(@fd, events, timeout_ms)
  end

  pub def read_raw!(buf: RawPtr, len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    return Err(IoError.invalid("invalid read buffer or length")) if len < 0 || (len > 0 && Ffi.null?(buf))
    return Ok(0) if len == 0
    n = trusted(reason: "dm_fs_read reads up to len bytes into caller-provided non-null buffer") do
      dm_rt.sys_rt_read(@fd, buf, len)
    end
    if n < 0
      Err(i64_to_io_err(n))
    else
      Ok(n)
    end
  end

  pub def write_raw!(buf: RawPtr, len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    return Err(IoError.invalid("invalid write buffer or length")) if len < 0 || (len > 0 && Ffi.null?(buf))
    return Ok(0) if len == 0
    n = trusted(reason: "dm_fs_write writes up to len bytes from caller-provided non-null buffer") do
      dm_rt.sys_rt_write(@fd, buf, len)
    end
    if n < 0
      Err(i64_to_io_err(n))
    else
      Ok(n)
    end
  end

  pub def write_str!(data: StrView) -> Result[Int64, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    n = data.size
    return Ok(0) if n == 0
    written = trusted(reason: "data.as_ptr points to data.size valid readable bytes") do
      dm_rt.sys_rt_write(@fd, data.as_ptr, n)
    end
    if written < 0
      Err(i64_to_io_err(written))
    else
      Ok(written)
    end
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, IoError]
    write!(data)
  end

  pub def read_string!(max_bytes: Int64) -> Result[String, IoError]
    return Err(IoError.invalid("file descriptor is closed")) if @fd < 0_i32
    return Err(IoError.invalid("negative max_bytes")) if max_bytes < 0
    return Ok("") if max_bytes == 0
    buf = Array[UInt8].new
    n = try read!(mut buf, max_bytes)
    return Ok("") if n == 0
    sb = String.with_capacity(n)
    i = 0
    while i < n
      sb.push_byte!(buf[i])
      i += 1
    end
    Ok(sb)
  end
end

# ============================================================
# Pipe — POSIX Anonymous Pipe Pair (`reader: OwnedFd`, `writer: OwnedFd`)
# ============================================================

pub struct Pipe
  reader: OwnedFd
  writer: OwnedFd
end

pub def pipe -> Result[Pipe, IoError]
  Pipe.create
end

impl Pipe
  pub def create -> Result[Pipe, IoError]
    r_fd: Int32 = -1_i32
    w_fd: Int32 = -1_i32
    rc = trusted(reason: "dm_sys_pipe creates an OS pipe with O_CLOEXEC and writes both fds") do
      dm_rt.sys_rt_pipe(mut r_fd, mut w_fd)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Pipe.new(reader: OwnedFd.from_raw(r_fd), writer: OwnedFd.from_raw(w_fd)))
    end
  end

  pub def read_fd -> Int32 = @reader.raw_fd
  pub def write_fd -> Int32 = @writer.raw_fd
  pub def read_open? -> Bool = @reader.valid?
  pub def write_open? -> Bool = @writer.valid?

  pub def write_str!(data: StrView) -> Result[Int64, IoError]
    @writer.write_str!(data)
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, IoError]
    @writer.write_bytes!(data)
  end

  pub def read_string!(max_bytes: Int64) -> Result[String, IoError]
    @reader.read_string!(max_bytes)
  end

  pub def set_nonblocking!(enable: Bool) -> Result[Unit, IoError]
    try @reader.set_nonblocking!(enable)
    @writer.set_nonblocking!(enable)
  end

  pub def poll_readable(timeout_ms: Int32) -> Result[Bool, IoError]
    revents = try @reader.poll(POLLIN, timeout_ms)
    Ok((revents & POLLIN) != 0_i32)
  end

  pub def poll_writable(timeout_ms: Int32) -> Result[Bool, IoError]
    revents = try @writer.poll(POLLOUT, timeout_ms)
    Ok((revents & POLLOUT) != 0_i32)
  end

  pub def close_read! -> Result[Unit, IoError]
    @reader.close!
  end

  pub def close_write! -> Result[Unit, IoError]
    @writer.close!
  end

  pub def close!
    _ = @reader.close!
    _ = @writer.close!
  end
end

# ============================================================
# Mmap — RAII Anonymous Virtual Memory Region (`impl Drop`)
# ============================================================

pub struct Mmap
  ptr: RawPtr
  len: Int64
  prot: Int32
end

impl Drop for Mmap
  def drop!
    if !Ffi.null?(@ptr) && @len > 0
      trusted(reason: "RAII Drop unmaps the virtual memory region exactly once") do
        _ = dm_rt.sys_rt_munmap(@ptr, @len)
      end
      @ptr = Ffi.null
      @len = 0
      @prot = 0_i32
    end
  end
end

def mmap_anon_impl(len: Int64, prot: Int32) -> Result[Mmap, IoError]
  if len <= 0 || !prot_valid?(prot)
    return Err(IoError.invalid("invalid mmap length or protection flags"))
  end
  # Portable flags: MAP_PRIVATE (2) | MAP_ANONYMOUS (4) == 6
  flags: Int32 = 6_i32
  p = trusted(reason: "dm_sys_mmap maps an anonymous private virtual memory region") do
    dm_rt.sys_rt_mmap(len, prot, flags, -1_i32, 0)
  end
  if Ffi.null?(p)
    e = errno
    if e != 0_i32
      Err(IoError.from_errno(e))
    else
      Err(IoError.other("mmap failed"))
    end
  else
    Ok(Mmap.new(ptr: p, len: len, prot: prot))
  end
end

pub def mmap_anon(len: Int64, prot: Int32) -> Result[Mmap, IoError]
  mmap_anon_impl(len, prot)
end

pub def mmap_anon_rw(len: Int64) -> Result[Mmap, IoError]
  mmap_anon_impl(len, 3_i32)
end

impl Mmap
  pub def anon_rw(len: Int64) -> Result[Mmap, IoError]
    mmap_anon_impl(len, 3_i32)
  end

  pub def map_anon(len: Int64, prot: Int32) -> Result[Mmap, IoError]
    mmap_anon_impl(len, prot)
  end

  pub def valid? -> Bool = !Ffi.null?(@ptr) && @len > 0
  pub def size -> Int64 = @len
  pub def prot_bits -> Int32 = @prot
  pub def as_ptr -> RawPtr = @ptr
  pub def readable? -> Bool = (@prot & 1_i32) != 0_i32
  pub def writable? -> Bool = (@prot & 2_i32) != 0_i32

  pub def mprotect!(new_prot: Int32) -> Result[Unit, IoError]
    if !valid? || !prot_valid?(new_prot)
      return Err(IoError.invalid("invalid mmap handle or protection flags"))
    end
    rc = trusted(reason: "dm_sys_mprotect updates page protection on a live mapped region") do
      dm_rt.sys_rt_mprotect(@ptr, @len, new_prot)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      @prot = new_prot
      Ok(Unit)
    end
  end

  pub def advise_dontneed! -> Result[Unit, IoError]
    if !valid?
      return Err(IoError.invalid("invalid mmap handle"))
    end
    madvise_dontneed(@ptr, @len)
  end

  pub def fill!(byte: UInt8) -> Result[Unit, IoError]
    if !valid? || !writable?
      return Err(IoError.new_kind(IoErrorKind::PermissionDenied, "mmap region is not writable"))
    end
    trusted(reason: "memset fills exactly @len bytes of a live writable mmap region") do
      _ = libc.sys_c_memset(@ptr, byte.to_int, @len.to_size)
    end
    Ok(Unit)
  end

  # Writes `data` followed by a trailing NUL byte into the start of the mapping.
  pub def write_str!(data: StrView) -> Result[Int64, IoError]
    if !valid? || !writable?
      return Err(IoError.new_kind(IoErrorKind::PermissionDenied, "mmap region is not writable"))
    end
    n = data.size
    if n + 1 > @len
      return Err(IoError.invalid("string exceeds mmap region size"))
    end
    trusted(reason: "memset clears destination span and memcpy copies n < @len bytes") do
      _ = libc.sys_c_memset(@ptr, 0_i32, (n + 1).to_size)
      if n > 0
        _ = libc.sys_c_memcpy(@ptr, data.as_ptr, n.to_size)
      end
    end
    Ok(n)
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, IoError]
    if !valid? || !writable?
      return Err(IoError.new_kind(IoErrorKind::PermissionDenied, "mmap region is not writable"))
    end
    n = data.size.to_int
    if n > @len
      return Err(IoError.invalid("bytes exceed mmap region size"))
    end
    if n > 0
      trusted(reason: "memcpy copies n <= @len bytes into a live writable mmap region") do
        _ = libc.sys_c_memcpy(@ptr, data.as_ptr, n.to_size)
      end
    end
    Ok(n)
  end

  pub def read_cstr -> Result[String, IoError]
    if !valid? || !readable?
      return Err(IoError.new_kind(IoErrorKind::PermissionDenied, "mmap region is not readable"))
    end
    view = trusted(reason: "borrowing live readable mmap region of @len bytes as bounded Bytes view") do
      Ffi.bytes_from_ptr(@ptr, @len)
    end
    n = 0
    while n < @len && view.byte_at(n) != 0_u8
      n += 1
    end
    if n == 0
      return Ok("")
    end
    Ok(trusted(reason: "n <= @len bytes up to first NUL within live readable mmap region") do
      Ffi.string_from_ptr(@ptr, n)
    end)
  end

  pub def equals_bytes?(data: Bytes) -> Bool
    return false if !valid? || !readable?
    n = data.size.to_int
    return false if n > @len
    return true if n == 0
    cmp = trusted(reason: "n <= @len and n <= data.size before calling libc memcmp") do
      libc.sys_c_memcmp(@ptr, data.as_ptr, n.to_size)
    end
    cmp == 0_i32
  end

  pub def unmap! -> Result[Unit, IoError]
    return Ok(Unit) if Ffi.null?(@ptr) || @len <= 0
    p = @ptr
    l = @len
    @ptr = Ffi.null
    @len = 0
    @prot = 0_i32
    rc = trusted(reason: "unmap! releases mapping once and clears @ptr to prevent double-unmap") do
      dm_rt.sys_rt_munmap(p, l)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Unit)
    end
  end
end

# ============================================================
# POSIX Signals — Async-Signal-Safe Atomic Flag Traps
# ============================================================

pub def valid_signal?(sig: Int32) -> Bool
  sig >= 1_i32 && sig < MAX_SIGNAL
end

pub def catchable_signal?(sig: Int32) -> Bool
  valid_signal?(sig) && sig != SIGKILL && sig != SIGSTOP
end

pub def signal_name(sig: Int32) -> StrView
  if sig == SIGHUP
    "SIGHUP"
  elsif sig == SIGINT
    "SIGINT"
  elsif sig == SIGABRT
    "SIGABRT"
  elsif sig == SIGBUS
    "SIGBUS"
  elsif sig == SIGKILL
    "SIGKILL"
  elsif sig == SIGSEGV
    "SIGSEGV"
  elsif sig == SIGUSR1
    "SIGUSR1"
  elsif sig == SIGUSR2
    "SIGUSR2"
  elsif sig == SIGPIPE
    "SIGPIPE"
  elsif sig == SIGALRM
    "SIGALRM"
  elsif sig == SIGTERM
    "SIGTERM"
  elsif sig == SIGCHLD
    "SIGCHLD"
  elsif sig == SIGCONT
    "SIGCONT"
  elsif sig == SIGSTOP
    "SIGSTOP"
  elsif sig == SIGTSTP
    "SIGTSTP"
  elsif sig == SIGSYS
    "SIGSYS"
  else
    "UNKNOWN"
  end
end

# Installs an async-signal-safe atomic flag handler for `sig`.
pub def install_flag!(sig: Int32) -> Result[Unit, IoError]
  if !catchable_signal?(sig)
    return Err(IoError.invalid("signal #{sig} is not catchable"))
  end
  rc = trusted(reason: "dm_sig_install_flag installs an async-signal-safe sigaction flag setter") do
    dm_rt.sys_rt_sig_install_flag(sig)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

pub def check_flag?(sig: Int32) -> Bool
  return false if !valid_signal?(sig)
  trusted(reason: "dm_sig_check_flag performs an atomic read of the signal flag table") do
    dm_rt.sys_rt_sig_check_flag(sig)
  end
end

pub def clear_flag!(sig: Int32)
  return if !valid_signal?(sig)
  trusted(reason: "dm_sig_clear_flag atomically clears the signal flag entry") do
    dm_rt.sys_rt_sig_clear_flag(sig)
  end
end

# Atomically checks and clears the signal flag without a TOCTOU window.
pub def take_flag!(sig: Int32) -> Bool
  return false if !valid_signal?(sig)
  trusted(reason: "dm_sig_take_flag performs an atomic swap(false) on the signal flag table") do
    dm_rt.sys_rt_sig_take_flag(sig)
  end
end

pub def ignore!(sig: Int32) -> Result[Unit, IoError]
  if !catchable_signal?(sig)
    return Err(IoError.invalid("signal #{sig} cannot be ignored"))
  end
  rc = trusted(reason: "dm_sig_ignore installs SIG_IGN for a validated catchable signal") do
    dm_rt.sys_rt_sig_ignore(sig)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

pub def ignore_pipe! -> Result[Unit, IoError]
  ignore!(SIGPIPE)
end

pub def send_signal!(pid: Int64, sig: Int32) -> Result[Unit, IoError]
  if !valid_signal?(sig)
    return Err(IoError.invalid("invalid signal number #{sig}"))
  end
  rc = trusted(reason: "dm_sig_send invokes POSIX kill(pid, sig) with validated signal number") do
    dm_rt.sys_rt_sig_send(pid, sig)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

pub def raise_signal!(sig: Int32) -> Result[Unit, IoError]
  self_pid = trusted(reason: "dm_os_pid returns current process ID for self-signal") do
    dm_rt.sys_rt_pid
  end
  send_signal!(self_pid, sig)
end
