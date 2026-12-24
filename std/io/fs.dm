# Demantoid Standard Library — Filesystem, Streaming RAII Files & Temporary Resources
# Architecture:
#   - Uses unified `IoError` / `IoErrorKind` from `std.error` (zero hardcoded Linux errno tables)
#   - `File` implements `Reader`, `Writer`, `Seeker` (from `std.io`) and deterministic RAII `Drop`
#   - `OpenOptions`, `FileType`, `Metadata`, `DirEntry`, `WalkEntry`, RAII `TempFile` & `TempDir`
#   - Clean one-shot helpers returning `Result[T, IoError]`

module StdIoFs

import std.prelude
import std.error
import std.io
import std.io.path

# ============================================================
# 1. Formally Verified Permission Mode Kernel
# ============================================================

pub verified total def clamp_mode(mode: Int64) -> res: Int64
  ensures res >= 0 && res <= 4095

  if mode < 0
    0
  elsif mode > 4095
    4095
  else
    mode
  end
end

# ============================================================
# 2. Runtime C ABI Shims (Audited TCB Boundary)
# ============================================================

extern_spec("dm_rt")
  def fs_rt_open(path: StrView, flags: Int32, mode: Int32) -> Int32 as "dm_fs_open"
  def fs_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def fs_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> res: Int64 as "dm_fs_read"
    ensures res >= -1
  end
  def fs_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> res: Int64 as "dm_fs_write"
    ensures res >= -1
  end
  def fs_rt_seek(fd: Int32, offset: Int64, whence: Int32) -> res: Int64 as "dm_fs_seek"
    ensures res >= -1
  end
  def fs_rt_flush(fd: Int32) -> Int32 as "dm_fs_flush"
  def fs_rt_truncate(fd: Int32, size: Int64) -> Int32 as "dm_fs_truncate"
  def fs_rt_flock(fd: Int32, op: Int32) -> Int32 as "dm_fs_flock"
  def fs_rt_stat(path: StrView, follow_links: Int32, mut out_i64: Array[Int64]) -> Int32 as "dm_fs_stat"
  def fs_rt_fstat(fd: Int32, mut out_i64: Array[Int64]) -> Int32 as "dm_fs_fstat"
  def fs_rt_mkdir(path: StrView, mode: Int32) -> Int32 as "dm_fs_mkdir"
  def fs_rt_rmdir(path: StrView) -> Int32 as "dm_fs_rmdir"
  def fs_rt_remove(path: StrView) -> Int32 as "dm_rt_file_remove"
  def fs_rt_errno -> Int32 as "dm_sys_errno"
  def fs_rt_rename(src: StrView, dst: StrView) -> Int32 as "dm_fs_rename"
  def fs_rt_symlink(target: StrView, linkpath: StrView) -> Int32 as "dm_fs_symlink"
  def fs_rt_readlink(mut out: String, path: StrView) -> Int32 as "dm_fs_readlink"
  def fs_rt_chmod(path: StrView, mode: Int32) -> Int32 as "dm_fs_chmod"
  def fs_rt_realpath(mut out: String, path: StrView) -> Int32 as "dm_fs_realpath"
  def fs_rt_read_dir(mut out: Array[String], path: StrView) -> Int32 as "dm_fs_read_dir"
  def fs_rt_mkstemp(mut out_path: String, prefix: StrView) -> Int32 as "dm_fs_mkstemp"
  def fs_rt_mkdtemp(mut out_path: String, prefix: StrView) -> Int32 as "dm_fs_mkdtemp"
  def fs_rt_read_bytes(mut out_u8: Array[UInt8], path: StrView) -> Int32 as "dm_fs_read_bytes"
  def fs_rt_write_bytes(path: StrView, bytes: Bytes) -> Int32 as "dm_fs_write_bytes"
  def fs_rt_getpid -> res: Int64 as "dm_os_pid"
    ensures res > 0
  end
  def fs_rt_mono_ns -> Int64 as "dm_rt_time_monotonic_ns"
end

def err_from_i64(err: Int64) -> IoError
  code: Int32 = err
  IoError.from_errno(code)
end

# ============================================================
# 3. Metadata, FileType, DirEntry & WalkEntry
# ============================================================

pub enum FileType = Regular | Dir | Symlink | Other | Missing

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

def code_to_filetype(code: Int64) -> FileType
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

# ============================================================
# 4. OpenOptions Builder
# ============================================================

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
    clamped: Int32 = clamp_mode(m.to_i64)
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

  pub def open(p: StrView) -> Result[File, IoError]
    flags = to_flags
    if flags < 1 || flags > 63
      return Err(IoError.invalid("OpenOptions requires at least one access mode"))
    end
    flags32: Int32 = flags
    fd = trusted(reason: "dm_fs_open validates path and opens fd with O_CLOEXEC") do
      dm_rt.fs_rt_open(p, flags32, @opt_mode)
    end
    if fd < 0_i32
      Err(IoError.from_errno_ctx(fd, p))
    else
      Ok(File.new(fd: fd, path: p.to_string))
    end
  end
end

# ============================================================
# 5. Streaming RAII `File` Handle (Reader + Writer + Seeker + Drop)
# ============================================================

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

def write_fd_all(fd: Int32, data: Bytes) -> Result[Int64, IoError]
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
      return Err(err_from_i64(n))
    end
    if n == 0
      return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "write returned 0 bytes"))
    end
    written += n
  end
  Ok(written)
end

impl Reader for File
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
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
      return Err(err_from_i64(n))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end
end

impl Writer for File
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for synchronous write") do
      dm_rt.fs_rt_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(err_from_i64(n))
    else
      Ok(n)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    sync!
  end
end

impl Seeker for File
  pub def seek!(pos: SeekFrom) -> Result[Int64, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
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
      Err(err_from_i64(res))
    else
      Ok(res)
    end
  end
end

impl File
  pub def open(p: StrView) -> Result[File, IoError]
    OpenOptions.new.read(true).open(p)
  end

  pub def create(p: StrView) -> Result[File, IoError]
    OpenOptions.new.write(true).create(true).truncate(true).open(p)
  end

  pub def open_options(p: StrView, opts: OpenOptions) -> Result[File, IoError]
    opts.open(p)
  end

  pub def fd -> Int32 = @fd
  pub def closed? -> Bool = @fd < 0_i32
  pub def file_path -> StrView = @path

  pub def tell! -> Result[Int64, IoError]
    seek!(SeekFrom::Current(0))
  end

  pub def sync! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "fsync on valid owned fd") do
      dm_rt.fs_rt_flush(@fd)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Unit)
    end
  end

  pub def truncate!(new_size: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    return Err(IoError.invalid("negative truncate size")) if new_size < 0
    rc = trusted(reason: "ftruncate on valid owned fd with non-negative size") do
      dm_rt.fs_rt_truncate(@fd, new_size)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Unit)
    end
  end

  pub def lock_shared! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_SH=1) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 1_i32)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def try_lock_shared! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_SH|LOCK_NB=5) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 5_i32)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def lock_exclusive! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_EX=2) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 2_i32)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def try_lock_exclusive! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_EX|LOCK_NB=6) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 6_i32)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def unlock! -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    rc = trusted(reason: "flock(LOCK_UN=8) on valid owned fd") do
      dm_rt.fs_rt_flock(@fd, 8_i32)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def metadata -> Result[Metadata, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    vals = Array[Int64].with_capacity(8_u64)
    rc = trusted(reason: "dm_fs_fstat queries open fd directly (TOCTOU-free) into owned Array[Int64]") do
      dm_rt.fs_rt_fstat(@fd, mut vals)
    end
    if rc < 0_i32
      return Err(IoError.from_errno(rc))
    end
    if vals.size.to_i64 < 8
      return Err(IoError.other("incomplete fstat result"))
    end
    Ok(Metadata.new(
      file_type: code_to_filetype(vals[0]),
      size: vals[1],
      mode: vals[2],
      modified_ms: vals[3],
      accessed_ms: vals[4],
      uid: vals[5],
      gid: vals[6],
      inode: vals[7]
    ))
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    _ = try write_fd_all(@fd, data)
    Ok(Unit)
  end

  pub def write_str!(s: StrView) -> Result[Int64, IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
    write_fd_all(@fd, s.as_bytes)
  end

  pub def read_to_end! -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("file is closed")) if @fd < 0_i32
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
    raw = try read_to_end!
    n = raw.size.to_i64
    return Ok("") if n == 0
    sb = String.with_capacity(n)
    i = 0
    while i < n
      sb.push_byte!(raw[i])
      i += 1
    end
    Ok(sb)
  end

  pub def close! -> Result[Unit, IoError]
    return Ok(Unit) if @fd < 0_i32
    fd_to_close = @fd
    @fd = -1_i32
    rc = trusted(reason: "explicit close on owned POSIX fd; fd invalidated before call") do
      dm_rt.fs_rt_close(fd_to_close)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(Unit)
    end
  end
end

# ============================================================
# 6. One-Shot Filesystem Operations (Result[T, IoError])
# ============================================================

pub def read_bytes(p: StrView) -> Result[Array[UInt8], IoError]
  out = Array[UInt8].new
  rc = trusted(reason: "dm_fs_read_bytes reads full file into owned Array[UInt8]") do
    dm_rt.fs_rt_read_bytes(mut out, p)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(out)
  end
end

pub def read_string(p: StrView) -> Result[String, IoError]
  raw = try read_bytes(p)
  n = raw.size.to_i64
  return Ok("") if n == 0
  sb = String.with_capacity(n)
  i = 0
  while i < n
    sb.push_byte!(raw[i])
    i += 1
  end
  Ok(sb)
end

pub def write_bytes(p: StrView, data: Bytes) -> Result[Unit, IoError]
  rc = trusted(reason: "dm_fs_write_bytes writes valid Bytes slice to path") do
    dm_rt.fs_rt_write_bytes(p, data)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(Unit)
  end
end

pub def write_string(p: StrView, content: StrView) -> Result[Unit, IoError]
  write_bytes(p, content.as_bytes)
end

# Crash-safe atomic write: creates a unique temporary file in the same directory
# with `O_CREAT | O_EXCL`, writes all bytes, fsyncs, closes, and atomically renames
# over `p`. On any failure prior to rename, the temporary file is removed.
pub def write_atomic(p: StrView, data: Bytes) -> Result[Unit, IoError]
  return Err(IoError.invalid("write_atomic: empty path")) if p.empty?
  base = path.basename(p)
  if base.empty? || base == "." || base == ".." || base == "/" || base == "\\"
    return Err(IoError.invalid("write_atomic: invalid target filename"))
  end
  dir = path.dirname(p)
  pid = trusted(reason: "dm_os_pid reads current process ID for unique atomic temp filename") do
    dm_rt.fs_rt_getpid()
  end
  stamp = trusted(reason: "dm_rt_time_monotonic_ns reads monotonic timestamp for unique atomic temp filename") do
    dm_rt.fs_rt_mono_ns()
  end

  attempt = 0
  while attempt < 256
    tmp_name = ".#{base}.dm_atomic_#{pid}_#{stamp}_#{attempt}.tmp"
    tmp_path = path.join(dir, tmp_name)
    opened = OpenOptions.new.write(true).create_new(true).mode(420_i32).open(tmp_path)
    match opened
      when Ok(f)
        w_res = f.write_all!(data)
        if w_res.err?
          _ = f.close!
          _ = remove_file(tmp_path)
          return w_res
        end
        s_res = f.sync!
        if s_res.err?
          _ = f.close!
          _ = remove_file(tmp_path)
          return s_res
        end
        c_res = f.close!
        if c_res.err?
          _ = remove_file(tmp_path)
          return c_res
        end
        r_res = rename(tmp_path, p)
        if r_res.err?
          _ = remove_file(tmp_path)
          return r_res
        end
        return Ok(Unit)
      when Err(e)
        if e.already_exists?
          attempt += 1
        else
          return Err(e)
        end
    end
  end
  Err(IoError.new_kind(IoErrorKind::AlreadyExists, "write_atomic: exhausted temporary file attempts"))
end

pub def write_str_atomic(p: StrView, text: StrView) -> Result[Unit, IoError]
  write_atomic(p, text.as_bytes)
end

pub def append_string(p: StrView, content: StrView) -> Result[Unit, IoError]
  f = try OpenOptions.new.write(true).append(true).create(true).open(p)
  try f.write_all!(content.as_bytes)
  f.close!
end

pub def copy_file(src: StrView, dst: StrView) -> Result[Int64, IoError]
  reader = try File.open(src)
  writer = try File.create(dst)
  total = try io.copy!(mut reader, mut writer)
  try writer.close!
  try reader.close!
  Ok(total)
end

pub def remove_file(p: StrView) -> Result[Unit, IoError]
  ok = trusted(reason: "dm_rt_file_remove unlinks path via libc remove") do
    dm_rt.fs_rt_remove(p)
  end
  if ok != 0_i32
    Ok(Unit)
  else
    e = trusted(reason: "dm_sys_errno reads thread-local errno after failed remove") do
      dm_rt.fs_rt_errno
    end
    if e != 0_i32
      Err(IoError.from_errno_ctx(e, p))
    else
      Err(IoError.other("failed to remove file: #{p}"))
    end
  end
end

pub def rename(src: StrView, dst: StrView) -> Result[Unit, IoError]
  rc = trusted(reason: "dm_fs_rename performs atomic POSIX rename") do
    dm_rt.fs_rt_rename(src, dst)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, src))
  else
    Ok(Unit)
  end
end

def stat_impl(p: StrView, follow_links: Int32) -> Result[Metadata, IoError]
  vals = Array[Int64].with_capacity(8_u64)
  rc = trusted(reason: "dm_fs_stat populates owned Array[Int64] with 8 stat metadata fields") do
    dm_rt.fs_rt_stat(p, follow_links, mut vals)
  end
  if rc < 0_i32
    return Err(IoError.from_errno_ctx(rc, p))
  end
  if vals.size.to_i64 < 8
    return Err(IoError.other("incomplete stat result"))
  end
  Ok(Metadata.new(
    file_type: code_to_filetype(vals[0]),
    size: vals[1],
    mode: vals[2],
    modified_ms: vals[3],
    accessed_ms: vals[4],
    uid: vals[5],
    gid: vals[6],
    inode: vals[7]
  ))
end

pub def stat(p: StrView) -> Result[Metadata, IoError]
  stat_impl(p, 1_i32)
end

pub def lstat(p: StrView) -> Result[Metadata, IoError]
  stat_impl(p, 0_i32)
end

pub def exists?(p: StrView) -> Bool
  lstat(p).ok?
end

pub def is_file?(p: StrView) -> Bool
  match stat(p)
    when Ok(m) then m.is_file?
    when Err(_) then false
  end
end

pub def is_dir?(p: StrView) -> Bool
  match stat(p)
    when Ok(m) then m.is_dir?
    when Err(_) then false
  end
end

pub def is_symlink?(p: StrView) -> Bool
  match lstat(p)
    when Ok(m) then m.is_symlink?
    when Err(_) then false
  end
end

pub def mkdir(p: StrView, mode: Int32) -> Result[Unit, IoError]
  clamped: Int32 = clamp_mode(mode.to_i64)
  rc = trusted(reason: "dm_fs_mkdir creates directory with clamped POSIX mode") do
    dm_rt.fs_rt_mkdir(p, clamped)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(Unit)
  end
end

pub def mkdir_all(p: StrView, mode: Int32) -> Result[Unit, IoError]
  return Err(IoError.invalid("empty path")) if p.empty?
  norm = path.normalize(p)
  return Ok(Unit) if norm == "/" || norm == "."
  return Ok(Unit) if is_dir?(norm)

  comps = path.split_components(norm)
  n = comps.size.to_i64
  acc = ""
  i = 0
  while i < n
    c = comps[i]
    if i == 0 && c == "/"
      acc = "/"
    else
      acc = if acc.empty? then c.to_string else path.join(acc, c) end
      if !is_dir?(acc)
        res = mkdir(acc, mode)
        if res.err?
          if !is_dir?(acc)
            return res
          end
        end
      end
    end
    i += 1
  end
  Ok(Unit)
end

pub def rmdir(p: StrView) -> Result[Unit, IoError]
  rc = trusted(reason: "dm_fs_rmdir removes empty POSIX directory") do
    dm_rt.fs_rt_rmdir(p)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(Unit)
  end
end

pub def read_dir(p: StrView) -> Result[Array[DirEntry], IoError]
  names = Array[String].new
  rc = trusted(reason: "dm_fs_read_dir populates owned Array[String] with directory entry names") do
    dm_rt.fs_rt_read_dir(mut names, p)
  end
  if rc < 0_i32
    return Err(IoError.from_errno_ctx(rc, p))
  end

  entries = Array[DirEntry].with_capacity(names.size)
  n = names.size.to_i64
  i = 0
  while i < n
    name = names[i].to_string
    full = path.join(p, name)
    ftype = match lstat(full)
      when Ok(m) then m.file_type
      when Err(_) then FileType::Other
    end
    entries.push!(DirEntry.new(name: name, path: full, file_type: ftype))
    i += 1
  end
  Ok(entries)
end

pub def remove_dir_all(p: StrView) -> Result[Unit, IoError]
  meta = try lstat(p)
  if !meta.is_dir?
    return remove_file(p)
  end
  entries = try read_dir(p)
  n = entries.size.to_i64
  i = 0
  while i < n
    if entries[i].is_dir?
      try remove_dir_all(entries[i].path)
    else
      try remove_file(entries[i].path)
    end
    i += 1
  end
  rmdir(p)
end

def walk_rec(dir_path: StrView, depth: Int64, max_depth: Int64, mut out: Array[WalkEntry]) -> Result[Unit, IoError]
  return Ok(Unit) if max_depth >= 0 && depth > max_depth
  entries = try read_dir(dir_path)
  n = entries.size.to_i64
  i = 0
  while i < n
    out.push!(WalkEntry.new(
      path: entries[i].path.to_string,
      name: entries[i].name.to_string,
      depth: depth,
      file_type: entries[i].file_type
    ))
    if entries[i].is_dir? && (max_depth < 0 || depth + 1 <= max_depth)
      try walk_rec(entries[i].path, depth + 1, max_depth, mut out)
    end
    i += 1
  end
  Ok(Unit)
end

pub def walk(root: StrView, max_depth: Int64) -> Result[Array[WalkEntry], IoError]
  out = Array[WalkEntry].new
  try walk_rec(root, 0, max_depth, mut out)
  Ok(out)
end

pub def symlink(target: StrView, linkpath: StrView) -> Result[Unit, IoError]
  rc = trusted(reason: "dm_fs_symlink creates POSIX symbolic link") do
    dm_rt.fs_rt_symlink(target, linkpath)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, linkpath))
  else
    Ok(Unit)
  end
end

pub def read_link(p: StrView) -> Result[String, IoError]
  out = ""
  rc = trusted(reason: "dm_fs_readlink reads symlink target into owned out String") do
    dm_rt.fs_rt_readlink(mut out, p)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(out)
  end
end

pub def realpath(p: StrView) -> Result[String, IoError]
  out = ""
  rc = trusted(reason: "dm_fs_realpath resolves canonical absolute path via POSIX realpath") do
    dm_rt.fs_rt_realpath(mut out, p)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(out)
  end
end

pub def chmod(p: StrView, mode: Int32) -> Result[Unit, IoError]
  clamped: Int32 = clamp_mode(mode.to_i64)
  rc = trusted(reason: "dm_fs_chmod applies clamped POSIX permission bits") do
    dm_rt.fs_rt_chmod(p, clamped)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, p))
  else
    Ok(Unit)
  end
end

# ============================================================
# 7. RAII Temporary File & Temporary Directory (`TempFile` / `TempDir`)
# ============================================================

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
      _ = remove_file(@path)
    end
  end
end

impl TempFile
  pub def create(prefix: StrView) -> Result[TempFile, IoError]
    p = ""
    fd = trusted(reason: "dm_fs_mkstemp atomically creates unique temp file with O_CLOEXEC") do
      dm_rt.fs_rt_mkstemp(mut p, prefix)
    end
    if fd < 0_i32
      Err(IoError.from_errno(fd))
    else
      Ok(TempFile.new(fd: fd, path: p, keep: false))
    end
  end

  pub def new -> Result[TempFile, IoError]
    TempFile.create("dm_tmp_")
  end

  pub def file_path -> StrView = @path
  pub def fd -> Int32 = @fd

  pub def keep!
    @keep = true
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    return Err(IoError.invalid("temp file is closed")) if @fd < 0_i32
    _ = try write_fd_all(@fd, data)
    Ok(Unit)
  end

  pub def write_str!(s: StrView) -> Result[Unit, IoError]
    write_all!(s.as_bytes)
  end

  pub def rewind! -> Result[Int64, IoError]
    return Err(IoError.invalid("temp file is closed")) if @fd < 0_i32
    pos = trusted(reason: "lseek(SEEK_SET, 0) on owned temp fd") do
      dm_rt.fs_rt_seek(@fd, 0, 0_i32)
    end
    if pos < 0 then Err(err_from_i64(pos)) else Ok(pos) end
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("temp file is closed")) if @fd < 0_i32
    rc = trusted(reason: "fsync on owned temp fd") do
      dm_rt.fs_rt_flush(@fd)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end

  pub def read_to_string! -> Result[String, IoError]
    return Err(IoError.invalid("temp file is closed")) if @fd < 0_i32
    sb = String.new
    chunk = Array[UInt8].new
    while true
      chunk.resize!(4096_u64)
      n = trusted(reason: "chunk resized to 4096 bytes for synchronous read on owned temp fd") do
        dm_rt.fs_rt_read(@fd, chunk.as_mut_ptr, 4096)
      end
      if n < 0
        chunk.resize!(0_u64)
        return Err(err_from_i64(n))
      end
      break if n == 0
      i = 0
      while i < n
        sb.push_byte!(chunk[i])
        i += 1
      end
    end
    Ok(sb)
  end

  pub def close! -> Result[Unit, IoError]
    return Ok(Unit) if @fd < 0_i32
    fd_to_close = @fd
    @fd = -1_i32
    rc = trusted(reason: "close owned temp file descriptor") do
      dm_rt.fs_rt_close(fd_to_close)
    end
    if rc < 0_i32 then Err(IoError.from_errno(rc)) else Ok(Unit) end
  end
end

pub struct TempDir
  path: String
  keep: Bool
end

impl Drop for TempDir
  def drop!
    if !@keep && !@path.empty?
      _ = remove_dir_all(@path)
    end
  end
end

impl TempDir
  pub def create(prefix: StrView) -> Result[TempDir, IoError]
    p = ""
    rc = trusted(reason: "dm_fs_mkdtemp atomically creates unique temporary directory") do
      dm_rt.fs_rt_mkdtemp(mut p, prefix)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    else
      Ok(TempDir.new(path: p, keep: false))
    end
  end

  pub def new -> Result[TempDir, IoError]
    TempDir.create("dm_dir_")
  end

  pub def dir_path -> StrView = @path

  pub def child_path(rel: StrView) -> String
    path.join(@path, rel)
  end

  pub def keep!
    @keep = true
  end

  pub def cleanup! -> Result[Unit, IoError]
    return Ok(Unit) if @path.empty?
    p = @path.to_string
    @path = ""
    remove_dir_all(p)
  end
end
