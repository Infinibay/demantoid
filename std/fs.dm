# Demantoid Standard Library — Filesystem, Streaming RAII Files, Buffered I/O & Temp Resources
# Architecture:
#   - Tier A: Lean-4 verified permission-mode, open-flag, buffer-capacity & walk-depth kernels
#   - Tier B: Audited `extern_spec("dm_rt")` POSIX shims isolated in minimal `trusted(...)` blocks
#   - Tier C: Zero-leak RAII handles (`File`, `BufReader`, `BufWriter`, `TempFile`, `TempDir`) with `impl Drop`

module StdFs

import std.path

# ---------------------------------------------------------------------------
# 1. Lean-4 Verified Mode, Flag, Buffer & Walk-Depth Kernels (Tier A)
# ---------------------------------------------------------------------------

pub verified total def fs_mode_valid?(mode: Int64) -> res: Bool
  ensures res == (mode >= 0 && mode <= 4095)

  mode >= 0 && mode <= 4095
end

pub verified total def fs_clamp_mode(mode: Int64) -> res: Int64
  ensures res >= 0 && res <= 4095

  if mode < 0
    0
  else
    if mode > 4095 then 4095 else mode end
  end
end

pub verified total def fs_open_flags_valid?(flags: Int64) -> res: Bool
  ensures res == (flags >= 1 && flags <= 63)

  flags >= 1 && flags <= 63
end

pub verified total def fs_buf_cap_clamp(cap: Int64) -> res: Int64
  ensures res >= 64 && res <= 1048576

  if cap < 64
    64
  else
    if cap > 1048576 then 1048576 else cap end
  end
end

pub verified total def fs_walk_depth_allowed?(depth: Int64, max_depth: Int64) -> res: Bool
  requires depth >= 0
  ensures  res == (max_depth < 0 || depth <= max_depth)

  if max_depth < 0
    true
  else
    depth <= max_depth
  end
end

# ---------------------------------------------------------------------------
# 2. Runtime C ABI Shims (Tier B — Audited TCB Boundary)
# ---------------------------------------------------------------------------

extern_spec("dm_rt")
  def fs_rt_open(path: Str, flags: Int32, mode: Int32) -> Int32 as "dm_fs_open"
  def fs_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def fs_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def fs_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
  def fs_rt_seek(fd: Int32, offset: Int64, whence: Int32) -> Int64 as "dm_fs_seek"
  def fs_rt_flush(fd: Int32) -> Int32 as "dm_fs_flush"
  def fs_rt_truncate(fd: Int32, size: Int64) -> Int32 as "dm_fs_truncate"
  def fs_rt_flock(fd: Int32, op: Int32) -> Int32 as "dm_fs_flock"
  def fs_rt_stat(path: Str, follow_links: Int32, mut out_i64: Array[Int64]) -> Int32 as "dm_fs_stat"
  def fs_rt_mkdir(path: Str, mode: Int32) -> Int32 as "dm_fs_mkdir"
  def fs_rt_rmdir(path: Str) -> Int32 as "dm_fs_rmdir"
  def fs_rt_rename(src: Str, dst: Str) -> Int32 as "dm_fs_rename"
  def fs_rt_symlink(target: Str, linkpath: Str) -> Int32 as "dm_fs_symlink"
  def fs_rt_readlink(mut out: String, path: Str) -> Int32 as "dm_fs_readlink"
  def fs_rt_chmod(path: Str, mode: Int32) -> Int32 as "dm_fs_chmod"
  def fs_rt_realpath(mut out: String, path: Str) -> Int32 as "dm_fs_realpath"
  def fs_rt_read_dir(mut out: Array[String], path: Str) -> Int32 as "dm_fs_read_dir"
  def fs_rt_mkstemp(mut out_path: String, prefix: Str) -> Int32 as "dm_fs_mkstemp"
  def fs_rt_mkdtemp(mut out_path: String, prefix: Str) -> Int32 as "dm_fs_mkdtemp"
  def fs_rt_read_bytes(mut out_u8: Array[UInt8], path: Str) -> Int32 as "dm_fs_read_bytes"
  def fs_rt_write_bytes(path: Str, bytes: Bytes) -> Int32 as "dm_fs_write_bytes"
  def fs_rt_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
end

# ---------------------------------------------------------------------------
# 3. Error Types (`IoErrorKind` & `IoError`)
# ---------------------------------------------------------------------------

pub enum IoErrorKind = NotFound | PermissionDenied | AlreadyExists | WouldBlock | Interrupted | BrokenPipe | TimedOut | InvalidInput | IsADirectory | NotADirectory | DirectoryNotEmpty | UnexpectedEof | Unsupported | Other

pub struct IoError
  kind: IoErrorKind
  os_code: Int32
  message: String
end

impl IoError
  pub def is_not_found? -> Bool
    match @kind
      when IoErrorKind::NotFound then true
      when _ then false
    end
  end

  pub def is_permission_denied? -> Bool
    match @kind
      when IoErrorKind::PermissionDenied then true
      when _ then false
    end
  end

  pub def is_already_exists? -> Bool
    match @kind
      when IoErrorKind::AlreadyExists then true
      when _ then false
    end
  end

  pub def is_would_block? -> Bool
    match @kind
      when IoErrorKind::WouldBlock then true
      when _ then false
    end
  end

  pub def is_unexpected_eof? -> Bool
    match @kind
      when IoErrorKind::UnexpectedEof then true
      when _ then false
    end
  end
end

pub def fs_errno_to_kind(code: Int32) -> IoErrorKind
  e = if code < 0_i32 then 0_i32 - code else code end
  if e == 2_i32
    IoErrorKind::NotFound
  elsif e == 13_i32 || e == 1_i32
    IoErrorKind::PermissionDenied
  elsif e == 17_i32
    IoErrorKind::AlreadyExists
  elsif e == 11_i32
    IoErrorKind::WouldBlock
  elsif e == 4_i32
    IoErrorKind::Interrupted
  elsif e == 32_i32
    IoErrorKind::BrokenPipe
  elsif e == 110_i32
    IoErrorKind::TimedOut
  elsif e == 22_i32
    IoErrorKind::InvalidInput
  elsif e == 21_i32
    IoErrorKind::IsADirectory
  elsif e == 20_i32
    IoErrorKind::NotADirectory
  elsif e == 39_i32
    IoErrorKind::DirectoryNotEmpty
  elsif e == 38_i32
    IoErrorKind::Unsupported
  else
    IoErrorKind::Other
  end
end

pub def fs_error_from_errno(err: Int32) -> IoError
  pos_err = if err < 0_i32 then 0_i32 - err else err end
  msg = ""
  trusted(reason: "dm_sys_strerror formats errno using thread-safe strerror_r into out String") do
    dm_rt.fs_rt_strerror(mut msg, pos_err)
  end
  IoError.new(kind: fs_errno_to_kind(pos_err), os_code: pos_err, message: msg)
end

def fs_error_from_i64(err: Int64) -> IoError
  code: Int32 = err
  fs_error_from_errno(code)
end

pub def fs_error_msg(kind: IoErrorKind, msg: Str) -> IoError
  IoError.new(kind: kind, os_code: 0_i32, message: msg.to_string)
end

# ---------------------------------------------------------------------------
# 4. Metadata, FileType, DirEntry, WalkEntry & SeekFrom
# ---------------------------------------------------------------------------

pub enum FileType = Regular | Dir | Symlink | Other | Missing

pub enum SeekFrom = Start(Int64) | Current(Int64) | End(Int64)

pub struct Metadata
  file_type: FileType
  size: Int64
  mode: Int64
  modified_ms: Int64
  accessed_ms: Int64
  uid: Int64
  gid: Int64
  inode: Int64
end

impl Metadata
  pub def is_file? -> Bool
    match @file_type
      when FileType::Regular then true
      when _ then false
    end
  end

  pub def is_dir? -> Bool
    match @file_type
      when FileType::Dir then true
      when _ then false
    end
  end

  pub def is_symlink? -> Bool
    match @file_type
      when FileType::Symlink then true
      when _ then false
    end
  end

  pub def permissions -> Int64
    @mode & 4095
  end

  pub def readonly? -> Bool
    # No write bits set (0222 octal == 146 decimal)
    (@mode & 146) == 0
  end
end

pub struct DirEntry
  name: String
  path: String
  file_type: FileType
end

impl DirEntry
  pub def is_file? -> Bool
    match @file_type
      when FileType::Regular then true
      when _ then false
    end
  end

  pub def is_dir? -> Bool
    match @file_type
      when FileType::Dir then true
      when _ then false
    end
  end

  pub def is_symlink? -> Bool
    match @file_type
      when FileType::Symlink then true
      when _ then false
    end
  end
end

pub struct WalkEntry
  path: String
  name: String
  depth: Int64
  file_type: FileType
end

impl WalkEntry
  pub def is_file? -> Bool
    match @file_type
      when FileType::Regular then true
      when _ then false
    end
  end

  pub def is_dir? -> Bool
    match @file_type
      when FileType::Dir then true
      when _ then false
    end
  end

  pub def is_symlink? -> Bool
    match @file_type
      when FileType::Symlink then true
      when _ then false
    end
  end
end

def fs_code_to_filetype(code: Int64) -> FileType
  if code == 1
    FileType::Regular
  elsif code == 2
    FileType::Dir
  elsif code == 3
    FileType::Symlink
  elsif code == 4
    FileType::Other
  else
    FileType::Missing
  end
end

# ---------------------------------------------------------------------------
# 5. OpenOptions Builder
# ---------------------------------------------------------------------------

pub struct OpenOptions
  opt_read: Bool
  opt_write: Bool
  opt_append: Bool
  opt_create: Bool
  opt_create_new: Bool
  opt_truncate: Bool
  opt_mode: Int32
end

impl OpenOptions
  pub def new -> OpenOptions
    OpenOptions.new(
      opt_read: false,
      opt_write: false,
      opt_append: false,
      opt_create: false,
      opt_create_new: false,
      opt_truncate: false,
      opt_mode: 420_i32
    )
  end

  pub def read(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: v,
      opt_write: @opt_write,
      opt_append: @opt_append,
      opt_create: @opt_create,
      opt_create_new: @opt_create_new,
      opt_truncate: @opt_truncate,
      opt_mode: @opt_mode
    )
  end

  pub def write(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: v,
      opt_append: @opt_append,
      opt_create: @opt_create,
      opt_create_new: @opt_create_new,
      opt_truncate: @opt_truncate,
      opt_mode: @opt_mode
    )
  end

  pub def append(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: @opt_write,
      opt_append: v,
      opt_create: @opt_create,
      opt_create_new: @opt_create_new,
      opt_truncate: @opt_truncate,
      opt_mode: @opt_mode
    )
  end

  pub def create(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: @opt_write,
      opt_append: @opt_append,
      opt_create: v,
      opt_create_new: @opt_create_new,
      opt_truncate: @opt_truncate,
      opt_mode: @opt_mode
    )
  end

  pub def create_new(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: @opt_write,
      opt_append: @opt_append,
      opt_create: if v then true else @opt_create end,
      opt_create_new: v,
      opt_truncate: @opt_truncate,
      opt_mode: @opt_mode
    )
  end

  pub def truncate(v: Bool) -> OpenOptions
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: @opt_write,
      opt_append: @opt_append,
      opt_create: @opt_create,
      opt_create_new: @opt_create_new,
      opt_truncate: v,
      opt_mode: @opt_mode
    )
  end

  pub def mode(m: Int32) -> OpenOptions
    clamped: Int32 = fs_clamp_mode(m.to_i64)
    OpenOptions.new(
      opt_read: @opt_read,
      opt_write: @opt_write,
      opt_append: @opt_append,
      opt_create: @opt_create,
      opt_create_new: @opt_create_new,
      opt_truncate: @opt_truncate,
      opt_mode: clamped
    )
  end

  pub def to_flags -> Int64
    flags = 0
    if @opt_read
      flags = flags | 1
    end
    if @opt_write
      flags = flags | 2
    end
    if @opt_append
      flags = flags | 4
    end
    if @opt_create || @opt_create_new
      flags = flags | 8
    end
    if @opt_truncate
      flags = flags | 16
    end
    if @opt_create_new
      flags = flags | 32
    end
    flags
  end

  pub def open(path: Str) -> Result[File, IoError]
    flags = to_flags
    if !fs_open_flags_valid?(flags)
      return Err(fs_error_msg(IoErrorKind::InvalidInput, "OpenOptions requires at least one access mode"))
    end
    flags32: Int32 = flags
    fd = trusted(reason: "dm_fs_open validates path and opens fd with O_CLOEXEC") do
      dm_rt.fs_rt_open(path, flags32, @opt_mode)
    end
    if fd < 0_i32
      Err(fs_error_from_errno(fd))
    else
      Ok(File.new(fd: fd, path: path.to_string))
    end
  end
end

# ---------------------------------------------------------------------------
# 6. Streaming RAII File Handle (`impl Drop`)
# ---------------------------------------------------------------------------

pub struct File
  fd: Int32
  path: String
end

impl Drop for File
  def drop!
    if @fd >= 0_i32
      trusted(reason: "RAII Drop closes owned POSIX file descriptor once and invalidates fd") do
        dm_rt.fs_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

def fs_write_raw_all(fd: Int32, data: Bytes) -> Result[Int64, IoError]
  total = data.size.to_i64
  return Ok(0) if total == 0
  written = 0
  while written < total
    slice = data.slice(written.to_size, data.size)
    rem = total - written
    n = trusted(reason: "slice.as_ptr points to rem valid bytes of data during synchronous write") do
      dm_rt.fs_rt_write(fd, slice.as_ptr, rem)
    end
    if n < 0
      return Err(fs_error_from_i64(n))
    end
    if n == 0
      return Err(fs_error_msg(IoErrorKind::BrokenPipe, "write returned 0 bytes"))
    end
    written += n
  end
  Ok(written)
end

def fs_write_array_all(fd: Int32, data: Array[UInt8]) -> Result[Int64, IoError]
  total = data.size.to_i64
  return Ok(0) if total == 0
  # Obtain a zero-copy Bytes view over data's backing buffer for loop-safe offset slicing
  view = trusted(reason: "data.as_mut_ptr points to data.size initialized bytes for this synchronous call") do
    Ffi.bytes_from_ptr(data.as_mut_ptr, data.size)
  end
  fs_write_raw_all(fd, view)
end

impl File
  # Opens an existing file in read-only mode.
  pub def open(path: Str) -> Result[File, IoError]
    OpenOptions.new.read(true).open(path)
  end

  # Creates or truncates a file in write-only mode (0644).
  pub def create(path: Str) -> Result[File, IoError]
    OpenOptions.new.write(true).create(true).truncate(true).open(path)
  end

  # Opens a file with custom `OpenOptions`.
  pub def open_with(path: Str, opts: OpenOptions) -> Result[File, IoError]
    opts.open(path)
  end

  pub def fd -> Int32 = @fd
  pub def closed? -> Bool = @fd < 0_i32
  pub def file_path -> Str = @path

  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    buf.resize!(max_len.to_size)
    n = trusted(reason: "buf resized to max_len guarantees buf.as_mut_ptr has capacity for max_len bytes") do
      dm_rt.fs_rt_read(@fd, buf.as_mut_ptr, max_len)
    end
    if n < 0
      buf.resize!(0_u64)
      return Err(fs_error_from_i64(n))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end

  pub def read_exact!(count: Int64) -> Result[Array[UInt8], IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "negative read count")) if count < 0
    out = Array[UInt8].with_capacity(count.to_size)
    return Ok(out) if count == 0

    chunk = Array[UInt8].new
    remaining = count
    while remaining > 0
      want = if remaining > 8192 then 8192 else remaining end
      n = try read!(mut chunk, want)
      if n == 0
        return Err(fs_error_msg(IoErrorKind::UnexpectedEof, "unexpected EOF in read_exact!"))
      end
      i = 0
      while i < n
        out.push!(chunk[i])
        i += 1
      end
      remaining -= n
    end
    Ok(out)
  end

  pub def read_to_end! -> Result[Array[UInt8], IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    out = Array[UInt8].new
    chunk = Array[UInt8].new
    while true
      n = try read!(mut chunk, 8192)
      break if n == 0
      i = 0
      while i < n
        out.push!(chunk[i])
        i += 1
      end
    end
    Ok(out)
  end

  pub def read_to_string! -> Result[String, IoError]
    bytes = try read_to_end!
    n = bytes.size.to_i64
    return Ok("") if n == 0
    s = trusted(reason: "bytes.as_mut_ptr points to bytes.size initialized bytes copied into owned String") do
      Ffi.string_from_ptr(bytes.as_mut_ptr, bytes.size)
    end
    Ok(s)
  end

  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for synchronous write") do
      dm_rt.fs_rt_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(fs_error_from_i64(n))
    else
      Ok(n)
    end
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write!(s.bytes)
  end

  pub def write_all!(data: Bytes) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    fs_write_raw_all(@fd, data)
  end

  pub def write_all_str!(s: Str) -> Result[Int64, IoError]
    write_all!(s.bytes)
  end

  pub def write_array!(data: Array[UInt8]) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    fs_write_array_all(@fd, data)
  end

  pub def seek!(pos: SeekFrom) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    res = match pos
      when SeekFrom::Start(off)
        trusted(reason: "lseek with valid owned fd and SEEK_SET(0)") do
          dm_rt.fs_rt_seek(@fd, off, 0_i32)
        end
      when SeekFrom::Current(off)
        trusted(reason: "lseek with valid owned fd and SEEK_CUR(1)") do
          dm_rt.fs_rt_seek(@fd, off, 1_i32)
        end
      when SeekFrom::End(off)
        trusted(reason: "lseek with valid owned fd and SEEK_END(2)") do
          dm_rt.fs_rt_seek(@fd, off, 2_i32)
        end
    end
    if res < 0
      Err(fs_error_from_i64(res))
    else
      Ok(res)
    end
  end

  pub def tell! -> Result[Int64, IoError]
    seek!(SeekFrom::Current(0))
  end

  pub def flush! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "fsync on valid owned fd") do
      dm_rt.fs_rt_flush(@fd)
    end
    if rc < 0_i32
      Err(fs_error_from_errno(rc))
    else
      Ok(true)
    end
  end

  pub def truncate!(new_size: Int64) -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "negative truncate size")) if new_size < 0
    rc = trusted(reason: "ftruncate on valid owned fd with non-negative size") do
      dm_rt.fs_rt_truncate(@fd, new_size)
    end
    if rc < 0_i32
      Err(fs_error_from_errno(rc))
    else
      Ok(true)
    end
  end

  pub def lock_shared! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_SH=1) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 1_i32)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def try_lock_shared! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_SH|LOCK_NB=5) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 5_i32)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def lock_exclusive! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_EX=2) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 2_i32)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def try_lock_exclusive! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_EX|LOCK_NB=6) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 6_i32)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def unlock! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_UN=8) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 8_i32)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def metadata -> Result[Metadata, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "file has no path")) if @path.empty?
    fs_stat(@path)
  end

  pub def close! -> Result[Bool, IoError]
    return Ok(true) if @fd < 0_i32
    fd_to_close = @fd
    @fd = -1_i32
    rc = trusted(reason: "explicit close on owned POSIX fd; fd invalidated before call") do
      dm_rt.fs_rt_close(fd_to_close)
    end
    if rc < 0_i32
      Err(fs_error_from_errno(rc))
    else
      Ok(true)
    end
  end
end

# ---------------------------------------------------------------------------
# 7. Buffered Reader & Buffered Writer (`BufReader` / `BufWriter`)
# ---------------------------------------------------------------------------

pub struct BufReader
  file: File
  buf: Array[UInt8]
  pos: Int64
  filled: Int64
  cap: Int64
end

impl BufReader
  pub def from_file(take file: File) -> BufReader
    BufReader.with_capacity(take file, 8192)
  end

  pub def with_capacity(take file: File, cap: Int64) -> BufReader
    c = fs_buf_cap_clamp(cap)
    BufReader.new(
      file: take file,
      buf: Array[UInt8].with_capacity(c.to_size),
      pos: 0,
      filled: 0,
      cap: c
    )
  end

  pub def open(path: Str) -> Result[BufReader, IoError]
    f = try File.open(path)
    Ok(BufReader.from_file(take f))
  end

  pub def buffered -> Int64 = @filled - @pos

  def refill! -> Result[Int64, IoError]
    @pos = 0
    @filled = 0
    n = try @file.read!(mut @buf, @cap)
    @filled = n
    Ok(n)
  end

  pub def read_byte! -> Result[Option[UInt8], IoError]
    if @pos >= @filled
      n = try refill!
      return Ok(None) if n == 0
    end
    b = @buf[@pos]
    @pos += 1
    Ok(Some(b))
  end

  # Reads bytes until `delim` (inclusive) or EOF. Returns `Ok(None)` if already at EOF.
  pub def read_until!(delim: UInt8) -> Result[Option[Array[UInt8]], IoError]
    out = Array[UInt8].new
    got_any = false
    while true
      if @pos >= @filled
        n = try refill!
        break if n == 0
      end
      found = false
      while @pos < @filled
        b = @buf[@pos]
        @pos += 1
        out.push!(b)
        got_any = true
        if b == delim
          found = true
          break
        end
      end
      break if found
    end
    if !got_any
      Ok(None)
    else
      Ok(Some(out))
    end
  end

  # Reads a line stripping trailing `\n` or `\r\n`. Returns `Ok(None)` at EOF.
  pub def read_line! -> Result[Option[String], IoError]
    raw_opt = try read_until!(10_u8)
    if raw_opt.none?
      return Ok(None)
    end
    raw = raw_opt.unwrap
    end_idx = raw.size.to_i64
    if end_idx > 0 && raw[end_idx - 1] == 10_u8
      end_idx -= 1
    end
    if end_idx > 0 && raw[end_idx - 1] == 13_u8
      end_idx -= 1
    end
    return Ok(Some("")) if end_idx == 0
    s = trusted(reason: "end_idx <= raw.size so raw.as_mut_ptr has end_idx valid bytes") do
      Ffi.string_from_ptr(raw.as_mut_ptr, end_idx.to_size)
    end
    Ok(Some(s))
  end

  pub def read_all_lines! -> Result[Array[String], IoError]
    lines = Array[String].new
    while true
      line_opt = try read_line!
      if line = line_opt
        lines.push!(line)
      else
        break
      end
    end
    Ok(lines)
  end

  pub def read_to_string! -> Result[String, IoError]
    sb = StringBuf.new
    while true
      if @pos >= @filled
        n = try refill!
        break if n == 0
      end
      while @pos < @filled
        sb.push_byte!(@buf[@pos])
        @pos += 1
      end
    end
    Ok(sb.freeze)
  end

  pub def close! -> Result[Bool, IoError]
    @file.close!
  end
end

pub struct BufWriter
  file: File
  buf: Array[UInt8]
  cap: Int64
end

impl Drop for BufWriter
  def drop!
    if !@buf.empty? && !@file.closed?
      _ = @file.write_array!(@buf)
      @buf.clear!
    end
    _ = @file.close!
  end
end

impl BufWriter
  pub def from_file(take file: File) -> BufWriter
    BufWriter.with_capacity(take file, 8192)
  end

  pub def with_capacity(take file: File, cap: Int64) -> BufWriter
    c = fs_buf_cap_clamp(cap)
    BufWriter.new(
      file: take file,
      buf: Array[UInt8].with_capacity(c.to_size),
      cap: c
    )
  end

  pub def create(path: Str) -> Result[BufWriter, IoError]
    f = try File.create(path)
    Ok(BufWriter.from_file(take f))
  end

  pub def buffered -> Int64 = @buf.size.to_i64

  pub def flush_buf! -> Result[Bool, IoError]
    return Ok(true) if @buf.empty?
    _ = try @file.write_array!(@buf)
    @buf.clear!
    Ok(true)
  end

  pub def write!(data: Bytes) -> Result[Int64, IoError]
    n = data.size.to_i64
    return Ok(0) if n == 0
    if @buf.size.to_i64 + n > @cap
      _ = try flush_buf!
    end
    if n >= @cap
      return @file.write_all!(data)
    end
    i = 0
    while i < n
      @buf.push!(data.byte_at(i.to_size))
      i += 1
    end
    Ok(n)
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write!(s.bytes)
  end

  pub def write_line!(s: Str) -> Result[Int64, IoError]
    n = try write_str!(s)
    if @buf.size.to_i64 + 1 > @cap
      _ = try flush_buf!
    end
    @buf.push!(10_u8)
    Ok(n + 1)
  end

  pub def flush! -> Result[Bool, IoError]
    _ = try flush_buf!
    @file.flush!
  end

  pub def close! -> Result[Bool, IoError]
    _ = try flush_buf!
    @file.close!
  end
end

# ---------------------------------------------------------------------------
# 8. Filesystem Metadata, Directory, Symlink, Copy & Walk Operations
# ---------------------------------------------------------------------------

pub def fs_open(path: Str) -> Result[File, IoError]
  File.open(path)
end

pub def fs_create(path: Str) -> Result[File, IoError]
  File.create(path)
end

def fs_stat_impl(path: Str, follow_links: Int32) -> Result[Metadata, IoError]
  vals = Array[Int64].with_capacity(8_u64)
  rc = trusted(reason: "dm_fs_stat populates owned Array[Int64] with 8 stat metadata fields") do
    dm_rt.fs_rt_stat(path, follow_links, mut vals)
  end
  if rc < 0_i32
    return Err(fs_error_from_errno(rc))
  end
  if vals.size.to_i64 < 8
    return Err(fs_error_msg(IoErrorKind::Other, "incomplete stat result"))
  end
  Ok(Metadata.new(
      file_type: fs_code_to_filetype(vals[0]),
      size: vals[1],
      mode: vals[2],
      modified_ms: vals[3],
      accessed_ms: vals[4],
      uid: vals[5],
      gid: vals[6],
      inode: vals[7]
  ))
end

pub def fs_stat(path: Str) -> Result[Metadata, IoError]
  fs_stat_impl(path, 1_i32)
end

pub def fs_lstat(path: Str) -> Result[Metadata, IoError]
  fs_stat_impl(path, 0_i32)
end

pub def fs_exists?(path: Str) -> Bool
  fs_lstat(path).ok?
end

pub def fs_is_file?(path: Str) -> Bool
  match fs_stat(path)
    when Ok(m) then m.is_file?
    when Err(_) then false
  end
end

pub def fs_is_dir?(path: Str) -> Bool
  match fs_stat(path)
    when Ok(m) then m.is_dir?
    when Err(_) then false
  end
end

pub def fs_is_symlink?(path: Str) -> Bool
  match fs_lstat(path)
    when Ok(m) then m.is_symlink?
    when Err(_) then false
  end
end

pub def fs_mkdir(path: Str, mode: Int32) -> Result[Bool, IoError]
  clamped: Int32 = fs_clamp_mode(mode.to_i64)
  rc = trusted(reason: "dm_fs_mkdir creates directory with clamped POSIX mode") do
    dm_rt.fs_rt_mkdir(path, clamped)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

pub def fs_mkdir_all(path: Str, mode: Int32) -> Result[Bool, IoError]
  return Err(fs_error_msg(IoErrorKind::InvalidInput, "empty path")) if path.empty?
  norm = path_normalize(path)
  return Ok(true) if norm == "/" || norm == "."
  return Ok(true) if fs_is_dir?(norm)

  comps = path_split_components(norm)
  n = comps.size.to_i64
  acc = ""
  i = 0
  while i < n
    c = comps[i]
    if i == 0 && c == "/"
      acc = "/"
    else
      acc = if acc.empty? then c.to_string else path_join(acc, c) end
      if !fs_is_dir?(acc)
        res = fs_mkdir(acc, mode)
        if res.err?
          if !fs_is_dir?(acc)
            return res
          end
        end
      end
    end
    i += 1
  end
  Ok(true)
end

pub def fs_rmdir(path: Str) -> Result[Bool, IoError]
  rc = trusted(reason: "dm_fs_rmdir removes empty POSIX directory") do
    dm_rt.fs_rt_rmdir(path)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

pub def fs_remove_file(path: Str) -> Result[Bool, IoError]
  if !fs_exists?(path)
    return Err(fs_error_msg(IoErrorKind::NotFound, "file not found"))
  end
  if File.remove(path)
    Ok(true)
  else
    Err(fs_error_msg(IoErrorKind::Other, "failed to remove file"))
  end
end

pub def fs_rename(src: Str, dst: Str) -> Result[Bool, IoError]
  rc = trusted(reason: "dm_fs_rename performs atomic POSIX rename") do
    dm_rt.fs_rt_rename(src, dst)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

pub def fs_copy(src: Str, dst: Str) -> Result[Int64, IoError]
  reader = try File.open(src)
  writer = try File.create(dst)
  buf = Array[UInt8].with_capacity(16384_u64)
  total = 0
  while true
    n = try reader.read!(mut buf, 16384)
    break if n == 0
    _ = try writer.write_array!(buf)
    total += n
  end
  _ = try writer.close!
  _ = try reader.close!
  Ok(total)
end

pub def fs_symlink(target: Str, linkpath: Str) -> Result[Bool, IoError]
  rc = trusted(reason: "dm_fs_symlink creates POSIX symbolic link") do
    dm_rt.fs_rt_symlink(target, linkpath)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

pub def fs_read_link(path: Str) -> Result[String, IoError]
  out = ""
  rc = trusted(reason: "dm_fs_readlink reads symlink target into owned out String") do
    dm_rt.fs_rt_readlink(mut out, path)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(out)
  end
end

pub def fs_chmod(path: Str, mode: Int32) -> Result[Bool, IoError]
  clamped: Int32 = fs_clamp_mode(mode.to_i64)
  rc = trusted(reason: "dm_fs_chmod applies clamped POSIX permission bits") do
    dm_rt.fs_rt_chmod(path, clamped)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

pub def fs_canonicalize(path: Str) -> Result[String, IoError]
  out = ""
  rc = trusted(reason: "dm_fs_realpath resolves canonical absolute path via POSIX realpath") do
    dm_rt.fs_rt_realpath(mut out, path)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(out)
  end
end

pub def fs_read_dir(path: Str) -> Result[Array[DirEntry], IoError]
  names = Array[String].new
  rc = trusted(reason: "dm_fs_read_dir populates owned Array[String] with directory entry names") do
    dm_rt.fs_rt_read_dir(mut names, path)
  end
  if rc < 0_i32
    return Err(fs_error_from_errno(rc))
  end

  entries = Array[DirEntry].with_capacity(names.size)
  n = names.size.to_i64
  i = 0
  while i < n
    name = names[i].to_string
    full = path_join(path, name)
    ftype = match fs_lstat(full)
      when Ok(m) then m.file_type
      when Err(_) then FileType::Other
    end
    entries.push!(DirEntry.new(name: name, path: full, file_type: ftype))
    i += 1
  end
  Ok(entries)
end

# Recursively removes a directory and all its contents. Does NOT follow symlinks (unlinks symlinks safely).
pub def fs_remove_dir_all(path: Str) -> Result[Bool, IoError]
  meta = try fs_lstat(path)
  if !meta.is_dir?
    return fs_remove_file(path)
  end
  entries = try fs_read_dir(path)
  n = entries.size.to_i64
  i = 0
  while i < n
    if entries[i].is_dir?
      _ = try fs_remove_dir_all(entries[i].path)
    else
      _ = try fs_remove_file(entries[i].path)
    end
    i += 1
  end
  fs_rmdir(path)
end

def fs_walk_dir_rec(dir_path: Str, depth: Int64, max_depth: Int64, mut out: Array[WalkEntry]) -> Result[Bool, IoError]
  return Ok(true) if !fs_walk_depth_allowed?(depth, max_depth)
  entries = try fs_read_dir(dir_path)
  n = entries.size.to_i64
  i = 0
  while i < n
    out.push!(WalkEntry.new(
        path: entries[i].path.to_string,
        name: entries[i].name.to_string,
        depth: depth,
        file_type: entries[i].file_type
    ))
    # Only recurse into real directories (never follow symlinks -> prevents symlink cycles!)
    if entries[i].is_dir? && fs_walk_depth_allowed?(depth + 1, max_depth)
      _ = try fs_walk_dir_rec(entries[i].path, depth + 1, max_depth, mut out)
    end
    i += 1
  end
  Ok(true)
end

# Walks directory tree rooted at `root`. `max_depth < 0` means unlimited depth.
# Uses `lstat`, so symlinks to directories are listed without recursing (cycle-safe).
pub def fs_walk_dir(root: Str, max_depth: Int64) -> Result[Array[WalkEntry], IoError]
  out = Array[WalkEntry].new
  _ = try fs_walk_dir_rec(root, 0, max_depth, mut out)
  Ok(out)
end

pub def fs_read_bytes(path: Str) -> Result[Array[UInt8], IoError]
  out = Array[UInt8].new
  rc = trusted(reason: "dm_fs_read_bytes reads full file into owned Array[UInt8]") do
    dm_rt.fs_rt_read_bytes(mut out, path)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(out)
  end
end

pub def fs_write_bytes(path: Str, data: Bytes) -> Result[Bool, IoError]
  rc = trusted(reason: "dm_fs_write_bytes writes valid Bytes slice to path") do
    dm_rt.fs_rt_write_bytes(path, data)
  end
  if rc < 0_i32
    Err(fs_error_from_errno(rc))
  else
    Ok(true)
  end
end

# ---------------------------------------------------------------------------
# 9. RAII Temporary File & Temporary Directory (`TempFile` / `TempDir`)
# ---------------------------------------------------------------------------

pub struct TempFile
  fd: Int32
  path: String
  keep: Bool
end

impl Drop for TempFile
  def drop!
    if @fd >= 0_i32
      trusted(reason: "TempFile RAII Drop closes temp file descriptor") do
        dm_rt.fs_rt_close(@fd)
      end
      @fd = -1_i32
    end
    if !@keep && !@path.empty?
      _ = File.remove(@path)
    end
  end
end

impl TempFile
  pub def create(prefix: Str) -> Result[TempFile, IoError]
    p = ""
    fd = trusted(reason: "dm_fs_mkstemp atomically creates unique temp file with O_CLOEXEC") do
      dm_rt.fs_rt_mkstemp(mut p, prefix)
    end
    if fd < 0_i32
      Err(fs_error_from_errno(fd))
    else
      Ok(TempFile.new(fd: fd, path: p, keep: false))
    end
  end

  pub def new -> Result[TempFile, IoError]
    TempFile.create("dm_tmp_")
  end

  pub def file_path -> Str = @path
  pub def fd -> Int32 = @fd

  pub def keep!
    @keep = true
  end

  pub def write_all!(data: Bytes) -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "temp file is closed")) if @fd < 0_i32
    fs_write_raw_all(@fd, data)
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write_all!(s.bytes)
  end

  pub def rewind! -> Result[Int64, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "temp file is closed")) if @fd < 0_i32
    pos = trusted(reason: "lseek(SEEK_SET, 0) on owned temp fd") do
      dm_rt.fs_rt_seek(@fd, 0, 0_i32)
    end
    if pos < 0 then Err(fs_error_from_i64(pos)) else Ok(pos) end
  end

  pub def flush! -> Result[Bool, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "temp file is closed")) if @fd < 0_i32
    rc = trusted(reason: "fsync on owned temp fd") do
      dm_rt.fs_rt_flush(@fd)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end

  pub def read_to_string! -> Result[String, IoError]
    return Err(fs_error_msg(IoErrorKind::InvalidInput, "temp file is closed")) if @fd < 0_i32
    sb = StringBuf.new
    chunk = Array[UInt8].new
    while true
      chunk.resize!(4096_u64)
      n = trusted(reason: "chunk resized to 4096 bytes for synchronous read on owned temp fd") do
        dm_rt.fs_rt_read(@fd, chunk.as_mut_ptr, 4096)
      end
      if n < 0
        chunk.resize!(0_u64)
        return Err(fs_error_from_i64(n))
      end
      break if n == 0
      i = 0
      while i < n
        sb.push_byte!(chunk[i])
        i += 1
      end
    end
    Ok(sb.freeze)
  end

  pub def close! -> Result[Bool, IoError]
    return Ok(true) if @fd < 0_i32
    fd_to_close = @fd
    @fd = -1_i32
    rc = trusted(reason: "close owned temp file descriptor") do
      dm_rt.fs_rt_close(fd_to_close)
    end
    if rc < 0_i32 then Err(fs_error_from_errno(rc)) else Ok(true) end
  end
end

pub struct TempDir
  path: String
  keep: Bool
end

impl Drop for TempDir
  def drop!
    if !@keep && !@path.empty?
      _ = fs_remove_dir_all(@path)
    end
  end
end

impl TempDir
  pub def create(prefix: Str) -> Result[TempDir, IoError]
    p = ""
    rc = trusted(reason: "dm_fs_mkdtemp atomically creates unique temporary directory") do
      dm_rt.fs_rt_mkdtemp(mut p, prefix)
    end
    if rc < 0_i32
      Err(fs_error_from_errno(rc))
    else
      Ok(TempDir.new(path: p, keep: false))
    end
  end

  pub def new -> Result[TempDir, IoError]
    TempDir.create("dm_dir_")
  end

  pub def dir_path -> Str = @path

  pub def child_path(rel: Str) -> String
    path_join(@path, rel)
  end

  pub def keep!
    @keep = true
  end

  pub def cleanup! -> Result[Bool, IoError]
    return Ok(true) if @path.empty?
    p = @path.to_string
    @path = ""
    fs_remove_dir_all(p)
  end
end
