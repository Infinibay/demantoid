# Demantoid Standard Library — Low-Level POSIX Syscalls, RAII OwnedFd, Pipe & Mmap

module StdSys

# Memory protection flags (POSIX PROT_*)
pub const SYS_PROT_NONE: Int64 = 0
pub const SYS_PROT_READ: Int64 = 1
pub const SYS_PROT_WRITE: Int64 = 2
pub const SYS_PROT_EXEC: Int64 = 4

# Memory mapping flags (portable Demantoid ABI for dm_sys_mmap)
pub const SYS_MAP_SHARED: Int64 = 1
pub const SYS_MAP_PRIVATE: Int64 = 2
pub const SYS_MAP_ANONYMOUS: Int64 = 4

# Poll event masks (portable Demantoid ABI for dm_sys_poll_fd)
pub const SYS_POLLIN: Int64 = 1
pub const SYS_POLLOUT: Int64 = 2
pub const SYS_POLLERR: Int64 = 4
pub const SYS_POLLHUP: Int64 = 8

extern_spec("dm_rt")
  def sys_rt_errno -> Int32 as "dm_sys_errno"
  def sys_rt_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
  def sys_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def sys_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def sys_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
  def sys_rt_pipe(mut out_r: Int32, mut out_w: Int32) -> Int32 as "dm_sys_pipe"
  def sys_rt_fcntl_nonblock(fd: Int32, enable: Int32) -> Int32 as "dm_sys_fcntl_nonblock"
  def sys_rt_mmap(len: Int64, prot: Int32, flags: Int32, fd: Int32, offset: Int64) -> RawPtr as "dm_sys_mmap"
  def sys_rt_munmap(ptr: RawPtr, len: Int64) -> Int32 as "dm_sys_munmap"
  def sys_rt_mprotect(ptr: RawPtr, len: Int64, prot: Int32) -> Int32 as "dm_sys_mprotect"
  def sys_rt_poll_fd(fd: Int32, events: Int32, timeout_ms: Int32) -> Int32 as "dm_sys_poll_fd"
end

extern_spec("libc")
  def sys_c_memcpy(dst: RawPtr, src: RawPtr, n: Size) -> RawPtr as "memcpy"
  def sys_c_memset(dst: RawPtr, ch: Int32, n: Size) -> RawPtr as "memset"
  def sys_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as "memcmp"
end

# ============================================================
# Verified Page Alignment & Protection Bitflag Math (Lean 4)
# ============================================================

pub verified total def sys_page_align_down(addr: UInt64, page_size: UInt64) -> res: UInt64
  requires page_size > 0
  ensures  res == addr - (addr % page_size)

  addr - (addr % page_size)
end

pub verified total def sys_page_align_up(size: UInt64, page_size: UInt64) -> res: UInt64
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

pub verified total def sys_page4k_align_up(size: UInt64) -> res: UInt64
  requires size <= UInt64::MAX - 4096
  ensures  res >= size && res < size + 4096 && (res % 4096) == 0

  rem = size % 4096
  if rem == 0
    size
  else
    size + (4096 - rem)
  end
end

pub verified total def sys_page_count(size: UInt64, page_size: UInt64) -> res: UInt64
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

pub verified total def sys_prot_valid?(prot: Int64) -> res: Bool
  ensures res == (prot >= 0 && prot <= 7)

  prot >= 0 && prot <= 7
end

# Composes POSIX PROT_READ(1) + PROT_WRITE(2) + PROT_EXEC(4) bitmask without bitwise ops
pub verified total def sys_prot_flags(read: Bool, write: Bool, exec: Bool) -> res: Int64
  ensures res >= 0 && res <= 7

  r = if read then 1 else 0 end
  w = if write then 2 else 0 end
  x = if exec then 4 else 0 end
  r + w + x
end

# W^X policy check: returns true if both PROT_WRITE (2) and PROT_EXEC (4) bits are set
pub verified total def sys_prot_is_wx?(prot: Int64) -> res: Bool
  requires prot >= 0 && prot <= 7
  ensures  res == (prot == 6 || prot == 7)

  prot == 6 || prot == 7
end

pub verified total def sys_mmap_span_valid?(offset: UInt64, len: UInt64, total_len: UInt64) -> res: Bool
  ensures res == (offset <= total_len && len <= total_len - offset)

  offset <= total_len && len <= total_len - offset
end

# ============================================================
# Errno, Strerror, Fcntl & Poll Wrappers
# ============================================================

pub def sys_errno -> Int32
  trusted(reason: "dm_sys_errno reads thread-local C errno") do
    dm_rt.sys_rt_errno
  end
end

pub def sys_strerror(err: Int32) -> String
  out = "".to_string
  trusted(reason: "dm_sys_strerror formats errno into owned out String") do
    dm_rt.sys_rt_strerror(mut out, err)
  end
  out
end

pub def sys_fcntl_nonblock(fd: Int32, enable: Bool) -> Result[Bool, Int32]
  return Err(9_i32) if fd < 0_i32
  flag: Int32 = if enable then 1_i32 else 0_i32 end
  rc = trusted(reason: "dm_sys_fcntl_nonblock toggles O_NONBLOCK on a valid fd") do
    dm_rt.sys_rt_fcntl_nonblock(fd, flag)
  end
  if rc == 0_i32
    Ok(true)
  else
    Err(0_i32 - rc)
  end
end

pub def sys_poll_fd(fd: Int32, events: Int32, timeout_ms: Int32) -> Result[Int32, Int32]
  return Err(9_i32) if fd < 0_i32
  rc = trusted(reason: "dm_sys_poll_fd invokes POSIX poll(2) on a single validated fd") do
    dm_rt.sys_rt_poll_fd(fd, events, timeout_ms)
  end
  if rc >= 0_i32
    Ok(rc)
  else
    Err(0_i32 - rc)
  end
end

# ============================================================
# OwnedFd — RAII POSIX File Descriptor (`impl Drop`)
# ============================================================

pub struct OwnedFd
  fd: Int32
end

impl Drop for OwnedFd
  def drop!
    if @fd >= 0_i32
      trusted(reason: "RAII Drop closes the owned file descriptor exactly once") do
        dm_rt.sys_rt_close(@fd)
      end
      @fd = -1_i32
    end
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

  pub def close! -> Result[Bool, Int32]
    return Ok(false) if @fd < 0_i32
    cur = @fd
    @fd = -1_i32
    rc = trusted(reason: "close! closes the owned fd and invalidates @fd to prevent double-close") do
      dm_rt.sys_rt_close(cur)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err(sys_errno)
    end
  end

  pub def set_nonblocking!(enable: Bool) -> Result[Bool, Int32]
    sys_fcntl_nonblock(@fd, enable)
  end

  pub def poll(events: Int32, timeout_ms: Int32) -> Result[Int32, Int32]
    sys_poll_fd(@fd, events, timeout_ms)
  end

  pub def read_raw!(buf: RawPtr, len: Int64) -> Result[Int64, Int32]
    return Err(9_i32) if @fd < 0_i32
    return Err(22_i32) if len < 0 || (len > 0 && Ffi.null?(buf))
    return Ok(0) if len == 0
    n = trusted(reason: "dm_fs_read reads up to len bytes into caller-provided non-null buffer") do
      dm_rt.sys_rt_read(@fd, buf, len)
    end
    if n >= 0
      Ok(n)
    else
      Err(sys_errno)
    end
  end

  pub def write_raw!(buf: RawPtr, len: Int64) -> Result[Int64, Int32]
    return Err(9_i32) if @fd < 0_i32
    return Err(22_i32) if len < 0 || (len > 0 && Ffi.null?(buf))
    return Ok(0) if len == 0
    n = trusted(reason: "dm_fs_write writes up to len bytes from caller-provided non-null buffer") do
      dm_rt.sys_rt_write(@fd, buf, len)
    end
    if n >= 0
      Ok(n)
    else
      Err(sys_errno)
    end
  end

  pub def write_str!(data: Str) -> Result[Int64, Int32]
    return Err(9_i32) if @fd < 0_i32
    n = data.size.to_int
    return Ok(0) if n == 0
    written = trusted(reason: "data.as_ptr points to data.size valid readable bytes") do
      dm_rt.sys_rt_write(@fd, data.as_ptr, n)
    end
    if written >= 0
      Ok(written)
    else
      Err(sys_errno)
    end
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, Int32]
    return Err(9_i32) if @fd < 0_i32
    n = data.size.to_int
    return Ok(0) if n == 0
    written = trusted(reason: "data.as_ptr points to data.size valid readable bytes") do
      dm_rt.sys_rt_write(@fd, data.as_ptr, n)
    end
    if written >= 0
      Ok(written)
    else
      Err(sys_errno)
    end
  end

  # Reads up to `max_bytes` UTF-8/ASCII text bytes into an owned String.
  pub def read_string!(max_bytes: Int64) -> Result[String, Int32]
    return Err(9_i32) if @fd < 0_i32
    return Err(22_i32) if max_bytes < 0
    return Ok("".to_string) if max_bytes == 0
    buf = Ffi.alloc((max_bytes + 1).to_size)
    return Err(12_i32) if Ffi.null?(buf)
    n = trusted(reason: "buf was zero-allocated with max_bytes+1 bytes via calloc") do
      dm_rt.sys_rt_read(@fd, buf, max_bytes)
    end
    if n < 0
      err = sys_errno
      Ffi.free(buf)
      return Err(err)
    end
    if n == 0
      Ffi.free(buf)
      return Ok("".to_string)
    end
    # buf is calloc'd with max_bytes+1 so byte at index n is guaranteed NUL for text streams
    s = Ffi.from_cstr(buf)
    Ffi.free(buf)
    Ok(s)
  end
end

# ============================================================
# Pipe — POSIX Anonymous Pipe Pair (`reader: OwnedFd`, `writer: OwnedFd`)
# ============================================================

pub struct Pipe
  reader: OwnedFd
  writer: OwnedFd
end

pub def sys_pipe -> Result[Pipe, Int32]
  r_fd: Int32 = -1_i32
  w_fd: Int32 = -1_i32
  rc = trusted(reason: "dm_sys_pipe creates an OS pipe and writes both fds into stack locals") do
    dm_rt.sys_rt_pipe(mut r_fd, mut w_fd)
  end
  if rc == 0_i32
    Ok(Pipe.new(reader: OwnedFd.from_raw(r_fd), writer: OwnedFd.from_raw(w_fd)))
  else
    Err(sys_errno)
  end
end

impl Pipe
  pub def read_fd -> Int32 = @reader.raw_fd
  pub def write_fd -> Int32 = @writer.raw_fd
  pub def read_open? -> Bool = @reader.valid?
  pub def write_open? -> Bool = @writer.valid?

  pub def write_str!(data: Str) -> Result[Int64, Int32]
    @writer.write_str!(data)
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, Int32]
    @writer.write_bytes!(data)
  end

  pub def read_string!(max_bytes: Int64) -> Result[String, Int32]
    @reader.read_string!(max_bytes)
  end

  pub def set_nonblocking!(enable: Bool) -> Result[Bool, Int32]
    try @reader.set_nonblocking!(enable)
    @writer.set_nonblocking!(enable)
  end

  pub def poll_readable(timeout_ms: Int32) -> Result[Bool, Int32]
    revents = try @reader.poll(SYS_POLLIN, timeout_ms)
    Ok((revents & 1_i32) != 0_i32)
  end

  pub def poll_writable(timeout_ms: Int32) -> Result[Bool, Int32]
    revents = try @writer.poll(SYS_POLLOUT, timeout_ms)
    Ok((revents & 2_i32) != 0_i32)
  end

  pub def close_read! -> Result[Bool, Int32]
    @reader.close!
  end

  pub def close_write! -> Result[Bool, Int32]
    @writer.close!
  end

  pub def close!
    _r = @reader.close!
    _w = @writer.close!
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
        dm_rt.sys_rt_munmap(@ptr, @len)
      end
      @ptr = Ffi.null
      @len = 0
      @prot = 0_i32
    end
  end
end

pub def sys_mmap_anon(len: Int64, prot: Int32) -> Result[Mmap, Int32]
  return Err(22_i32) if len <= 0 || !sys_prot_valid?(prot.to_i64)
  # Portable flags: SYS_MAP_PRIVATE (2) | SYS_MAP_ANONYMOUS (4) == 6
  flags: Int32 = 6_i32
  p = trusted(reason: "dm_sys_mmap maps an anonymous private virtual memory region") do
    dm_rt.sys_rt_mmap(len, prot, flags, -1_i32, 0)
  end
  if Ffi.null?(p)
    Err(sys_errno)
  else
    Ok(Mmap.new(ptr: p, len: len, prot: prot))
  end
end

pub def sys_mmap_anon_rw(len: Int64) -> Result[Mmap, Int32]
  sys_mmap_anon(len, 3_i32)
end

impl Mmap
  pub def anon_rw(len: Int64) -> Result[Mmap, Int32]
    sys_mmap_anon_rw(len)
  end

  pub def map_anon(len: Int64, prot: Int32) -> Result[Mmap, Int32]
    sys_mmap_anon(len, prot)
  end

  pub def valid? -> Bool = !Ffi.null?(@ptr) && @len > 0
  pub def size -> Int64 = @len
  pub def prot_flags -> Int32 = @prot
  pub def as_ptr -> RawPtr = @ptr
  pub def readable? -> Bool = (@prot & 1_i32) != 0_i32
  pub def writable? -> Bool = (@prot & 2_i32) != 0_i32

  pub def mprotect!(new_prot: Int32) -> Result[Bool, Int32]
    return Err(22_i32) if !valid? || !sys_prot_valid?(new_prot.to_i64)
    rc = trusted(reason: "dm_sys_mprotect updates page protection on a live mapped region") do
      dm_rt.sys_rt_mprotect(@ptr, @len, new_prot)
    end
    if rc == 0_i32
      @prot = new_prot
      Ok(true)
    else
      Err(sys_errno)
    end
  end

  pub def fill!(byte: UInt8) -> Result[Bool, Int32]
    return Err(13_i32) if !valid? || !writable?
    trusted(reason: "memset fills exactly @len bytes of a live writable mmap region") do
      libc.sys_c_memset(@ptr, byte.to_int, @len.to_size)
    end
    Ok(true)
  end

  # Writes `data` followed by a trailing NUL byte into the start of the mapping.
  pub def write_str!(data: Str) -> Result[Int64, Int32]
    return Err(13_i32) if !valid? || !writable?
    n = data.size.to_int
    return Err(22_i32) if n + 1 > @len
    trusted(reason: "memset clears destination span and memcpy copies n < @len bytes") do
      libc.sys_c_memset(@ptr, 0_i32, (n + 1).to_size)
      if n > 0
        libc.sys_c_memcpy(@ptr, data.as_ptr, n.to_size)
      end
    end
    Ok(n)
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, Int32]
    return Err(13_i32) if !valid? || !writable?
    n = data.size.to_int
    return Err(22_i32) if n > @len
    if n > 0
      trusted(reason: "memcpy copies n <= @len bytes into a live writable mmap region") do
        libc.sys_c_memcpy(@ptr, data.as_ptr, n.to_size)
      end
    end
    Ok(n)
  end

  pub def read_cstr -> Result[String, Int32]
    return Err(13_i32) if !valid? || !readable?
    Ok(Ffi.from_cstr(@ptr))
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

  pub def unmap! -> Result[Bool, Int32]
    return Ok(false) if Ffi.null?(@ptr) || @len <= 0
    p = @ptr
    l = @len
    @ptr = Ffi.null
    @len = 0
    @prot = 0_i32
    rc = trusted(reason: "unmap! releases mapping once and clears @ptr to prevent double-unmap") do
      dm_rt.sys_rt_munmap(p, l)
    end
    if rc == 0_i32
      Ok(true)
    else
      Err(sys_errno)
    end
  end
end
