# Demantoid Standard Library — Composable I/O Traits, Buffered Adapters, Cursor & Console Handles
# Architecture:
#   - Core composable I/O traits: `Reader`, `Writer`, `Seeker` + `SeekFrom`
#   - Generic I/O algorithms: `read_all!`, `read_exact!`, `read_to_string!`, `write_all!`, `copy!`
#   - Generic buffered adapters: `BufReader[R: Reader]`, `BufWriter[W: Writer]` (RAII `Drop`)
#   - In-memory `Cursor` implementing `Reader`, `Writer`, `Seeker`
#   - Standard console handles: `Stdin`, `Stdout`, `Stderr` + flush/stderr helpers

module StdIo

import std.prelude
import std.error

# ============================================================
# 1. Runtime C ABI Shims (Audited TCB Boundary)
# ============================================================

extern_spec("dm_rt")
  def io_rt_stdin_read_line(mut out: String) -> Int32 as "dm_rt_stdin_read_line"
  def io_rt_stdin_read_all(mut out: String) as "dm_rt_stdin_read_all"
  def io_rt_eprint_str(s: Str) as "dm_rt_eprint_str"
  def io_rt_stdout_flush as "dm_rt_stdout_flush"
  def io_rt_stderr_flush as "dm_rt_stderr_flush"
  def io_rt_fd_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def io_rt_fd_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
end

# ============================================================
# 2. Verified Buffer Capacity & Seek Target Kernels (Lean 4)
# ============================================================

pub verified total def buf_cap_clamp(cap: Int64) -> res: Int64
  ensures res >= 64 && res <= 1048576

  if cap < 64
    64
  else
    if cap > 1048576 then 1048576 else cap end
  end
end

# origin: 0 = Start, 1 = Current, 2 = End. Returns new offset in [0, len], or -1 if out of bounds.
pub verified total def seek_target(origin: Int64, pos: Int64, len: Int64, offset: Int64) -> res: Int64
  requires pos >= 0 && len >= 0 && pos <= len && origin >= 0 && origin <= 2
  ensures  res == -1 || (res >= 0 && res <= len)

  if origin == 0
    if offset >= 0 && offset <= len
      offset
    else
      -1
    end
  else
    if origin == 1
      if offset >= 0
        if offset <= len - pos then pos + offset else -1 end
      else
        if pos + offset >= 0 then pos + offset else -1 end
      end
    else
      if offset <= 0
        if len + offset >= 0 then len + offset else -1 end
      else
        -1
      end
    end
  end
end

# ============================================================
# 3. Core Composable I/O Traits & SeekFrom
# ============================================================

pub enum SeekFrom = Start(Int64) | Current(Int64) | End(Int64)

pub trait Reader
  def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
end

pub trait Writer
  def write!(data: Bytes) -> Result[Int64, IoError]
  def flush! -> Result[Unit, IoError]
end

pub trait Seeker
  def seek!(pos: SeekFrom) -> Result[Int64, IoError]
end

# ============================================================
# 4. Generic I/O Helpers
# ============================================================

pub def read_all![R: Reader](mut r: R) -> Result[Array[UInt8], IoError]
  out = Array[UInt8].new
  chunk = Array[UInt8].new
  while true
    n = try r.read!(mut chunk, 8192)
    break if n == 0
    i = 0
    while i < n
      out.push!(chunk[i])
      i += 1
    end
  end
  Ok(out)
end

pub def read_exact![R: Reader](mut r: R, count: Int64) -> Result[Array[UInt8], IoError]
  return Err(IoError.invalid("negative read_exact count")) if count < 0
  out = Array[UInt8].with_capacity(count.to_size)
  return Ok(out) if count == 0
  chunk = Array[UInt8].new
  rem = count
  while rem > 0
    want = if rem > 8192 then 8192 else rem end
    n = try r.read!(mut chunk, want)
    if n == 0
      return Err(IoError.unexpected_eof("unexpected EOF in read_exact!"))
    end
    i = 0
    while i < n
      out.push!(chunk[i])
      i += 1
    end
    rem -= n
  end
  Ok(out)
end

pub def read_to_string![R: Reader](mut r: R) -> Result[String, IoError]
  raw = try read_all!(mut r)
  n = raw.size.to_i64
  return Ok("") if n == 0
  sb = StringBuf.with_capacity(raw.size)
  i = 0
  while i < n
    sb.push_byte!(raw[i])
    i += 1
  end
  Ok(sb.freeze)
end

pub def write_all![W: Writer](mut w: W, data: Bytes) -> Result[Unit, IoError]
  total = data.size.to_i64
  return Ok(Unit) if total == 0
  written = 0
  while written < total
    slice = data.slice(written.to_size, data.size)
    n = try w.write!(slice)
    if n <= 0
      return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "write returned 0 bytes"))
    end
    written += n
  end
  Ok(Unit)
end

pub def copy![R: Reader, W: Writer](mut src: R, mut dst: W) -> Result[Int64, IoError]
  buf = Array[UInt8].with_capacity(8192_u64)
  total = 0
  while true
    n = try src.read!(mut buf, 8192)
    break if n == 0
    try write_all!(mut dst, buf.as_bytes)
    total += n
  end
  Ok(total)
end

# ============================================================
# 5. Generic Buffered Adapters (`BufReader[R]` / `BufWriter[W]`)
# ============================================================

pub struct BufReader[R: Reader]
  inner: R
  buf: Array[UInt8]
  pos: Int64
  filled: Int64
  cap: Int64
end

impl[R: Reader] Reader for BufReader[R]
  pub def read!(mut out: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    out.clear!
    return Ok(0) if max_len <= 0
    if @pos >= @filled
      @pos = 0
      @filled = 0
      if max_len >= @cap
        return @inner.read!(mut out, max_len)
      end
      n = try @inner.read!(mut @buf, @cap)
      @filled = n
      return Ok(0) if n == 0
    end
    avail = @filled - @pos
    take_n = if max_len < avail then max_len else avail end
    i = 0
    while i < take_n
      out.push!(@buf[@pos + i])
      i += 1
    end
    @pos += take_n
    Ok(take_n)
  end
end

impl[R: Reader] BufReader[R]
  pub def new(take inner: R) -> BufReader[R]
    BufReader[R].with_capacity(take inner, 8192)
  end

  pub def with_capacity(take inner: R, cap: Int64) -> BufReader[R]
    c = buf_cap_clamp(cap)
    BufReader[R].new(
      inner: take inner,
      buf: Array[UInt8].with_capacity(c.to_size),
      pos: 0,
      filled: 0,
      cap: c
    )
  end

  pub def buffered -> Int64 = @filled - @pos

  def refill! -> Result[Int64, IoError]
    @pos = 0
    @filled = 0
    n = try @inner.read!(mut @buf, @cap)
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
    sb = StringBuf.with_capacity(end_idx.to_size)
    i = 0
    while i < end_idx
      sb.push_byte!(raw[i])
      i += 1
    end
    Ok(Some(sb.freeze))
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
end

pub struct BufWriter[W: Writer]
  inner: W
  buf: Array[UInt8]
  cap: Int64
end

impl[W: Writer] Drop for BufWriter[W]
  def drop!
    if !@buf.empty?
      _ = write_all!(mut @inner, @buf.as_bytes)
      @buf.clear!
    end
    _ = @inner.flush!
  end
end

impl[W: Writer] Writer for BufWriter[W]
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    n = data.size.to_i64
    return Ok(0) if n == 0
    if @buf.size.to_i64 + n > @cap
      try flush_buf!
    end
    if n >= @cap
      try write_all!(mut @inner, data)
      return Ok(n)
    end
    i = 0
    while i < n
      @buf.push!(data.byte_at(i.to_size))
      i += 1
    end
    Ok(n)
  end

  pub def flush! -> Result[Unit, IoError]
    try flush_buf!
    @inner.flush!
  end
end

impl[W: Writer] BufWriter[W]
  pub def new(take inner: W) -> BufWriter[W]
    BufWriter[W].with_capacity(take inner, 8192)
  end

  pub def with_capacity(take inner: W, cap: Int64) -> BufWriter[W]
    c = buf_cap_clamp(cap)
    BufWriter[W].new(
      inner: take inner,
      buf: Array[UInt8].with_capacity(c.to_size),
      cap: c
    )
  end

  pub def buffered -> Int64 = @buf.size.to_i64

  pub def flush_buf! -> Result[Unit, IoError]
    return Ok(Unit) if @buf.empty?
    try write_all!(mut @inner, @buf.as_bytes)
    @buf.clear!
    Ok(Unit)
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write!(s.as_bytes)
  end

  pub def write_line!(s: Str) -> Result[Int64, IoError]
    n = try write_str!(s)
    if @buf.size.to_i64 + 1 > @cap
      try flush_buf!
    end
    @buf.push!(10_u8)
    Ok(n + 1)
  end
end

# ============================================================
# 6. In-Memory `Cursor` (Reader + Writer + Seeker)
# ============================================================

pub struct Cursor
  data: Array[UInt8]
  pos: Int64
end

impl Reader for Cursor
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    buf.clear!
    return Ok(0) if max_len <= 0
    n = @data.size.to_i64
    return Ok(0) if @pos >= n
    avail = n - @pos
    take_n = if max_len < avail then max_len else avail end
    i = 0
    while i < take_n
      buf.push!(@data[@pos + i])
      i += 1
    end
    @pos += take_n
    Ok(take_n)
  end
end

impl Writer for Cursor
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    n = data.size.to_i64
    return Ok(0) if n == 0
    # Zero-fill any gap if cursor was positioned beyond current end
    while @data.size.to_i64 < @pos
      @data.push!(0_u8)
    end
    i = 0
    while i < n
      b = data.byte_at(i.to_size)
      idx = @pos + i
      if idx < @data.size.to_i64
        @data[idx] = b
      else
        @data.push!(b)
      end
      i += 1
    end
    @pos += n
    Ok(n)
  end

  pub def flush! -> Result[Unit, IoError]
    Ok(Unit)
  end
end

impl Seeker for Cursor
  pub def seek!(pos: SeekFrom) -> Result[Int64, IoError]
    n = @data.size.to_i64
    target = match pos
      when SeekFrom::Start(off) then seek_target(0, @pos, n, off)
      when SeekFrom::Current(off) then seek_target(1, @pos, n, off)
      when SeekFrom::End(off) then seek_target(2, @pos, n, off)
    end
    if target < 0
      Err(IoError.invalid("cursor seek position out of bounds"))
    else
      @pos = target
      Ok(target)
    end
  end
end

impl Cursor
  pub def new -> Cursor
    Cursor.new(data: Array[UInt8].new, pos: 0)
  end

  pub def from_bytes(b: Bytes) -> Cursor
    Cursor.new(data: b.to_array, pos: 0)
  end

  pub def from_array(arr: Array[UInt8]) -> Cursor
    n = arr.size.to_i64
    copy = Array[UInt8].with_capacity(arr.size)
    i = 0
    while i < n
      copy.push!(arr[i])
      i += 1
    end
    Cursor.new(data: take copy, pos: 0)
  end

  pub def from_str(s: Str) -> Cursor
    Cursor.from_bytes(s.as_bytes)
  end

  pub def position -> Int64 = @pos
  pub def len -> Int64 = @data.size.to_i64
  pub def remaining -> Int64 = if @pos >= @data.size.to_i64 then 0 else @data.size.to_i64 - @pos end
  pub def eof? -> Bool = @pos >= @data.size.to_i64
  pub def as_bytes -> Bytes = @data.as_bytes

  pub def rewind!
    @pos = 0
  end

  pub def clear!
    @data.clear!
    @pos = 0
  end

  pub def to_array -> Array[UInt8]
    @data.as_bytes.to_array
  end

  pub def to_string -> String
    n = @data.size.to_i64
    return "" if n == 0
    sb = StringBuf.with_capacity(@data.size)
    i = 0
    while i < n
      sb.push_byte!(@data[i])
      i += 1
    end
    sb.freeze
  end
end

# ============================================================
# 7. Standard Console Handles (`Stdin`, `Stdout`, `Stderr`)
# ============================================================

def fd_error_from_i64(err: Int64) -> IoError
  code: Int32 = err
  IoError.from_errno(code)
end

pub struct Stdin
  fd: Int32
end

impl Reader for Stdin
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    buf.resize!(max_len.to_size)
    n = trusted(reason: "buf resized to max_len guarantees buf.as_mut_ptr has capacity for max_len bytes") do
      dm_rt.io_rt_fd_read(@fd, buf.as_mut_ptr, max_len)
    end
    if n < 0
      buf.resize!(0_u64)
      return Err(fd_error_from_i64(n))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end
end

impl Stdin
  pub def new -> Stdin
    Stdin.new(fd: 0_i32)
  end

  pub def read_line -> Option[String]
    stdin_read_line
  end

  pub def read_all -> String
    stdin_read_all
  end
end

pub struct Stdout
  fd: Int32
end

impl Writer for Stdout
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for synchronous stdout write") do
      dm_rt.io_rt_fd_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(fd_error_from_i64(n))
    else
      Ok(n)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    stdout_flush!
    Ok(Unit)
  end
end

impl Stdout
  pub def new -> Stdout
    Stdout.new(fd: 1_i32)
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write!(s.as_bytes)
  end
end

pub struct Stderr
  fd: Int32
end

impl Writer for Stderr
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for synchronous stderr write") do
      dm_rt.io_rt_fd_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(fd_error_from_i64(n))
    else
      Ok(n)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    stderr_flush!
    Ok(Unit)
  end
end

impl Stderr
  pub def new -> Stderr
    Stderr.new(fd: 2_i32)
  end

  pub def write_str!(s: Str) -> Result[Int64, IoError]
    write!(s.as_bytes)
  end
end

pub def stdin -> Stdin = Stdin.new
pub def stdout -> Stdout = Stdout.new
pub def stderr -> Stderr = Stderr.new

pub def stdin_read_line -> Option[String]
  line = ""
  rc = trusted(reason: "dm_rt_stdin_read_line reads safely from libc stdin into owned String out-param") do
    dm_rt.io_rt_stdin_read_line(mut line)
  end
  if rc < 0_i32
    None
  else
    Some(line)
  end
end

pub def stdin_read_all -> String
  out = ""
  trusted(reason: "dm_rt_stdin_read_all drains libc stdin safely into owned String out-param") do
    dm_rt.io_rt_stdin_read_all(mut out)
  end
  out
end

pub def eprint_str(s: Str)
  trusted(reason: "dm_rt_eprint_str writes s.len bytes from valid DmStr view to libc stderr") do
    dm_rt.io_rt_eprint_str(s)
  end
end

pub def stdout_flush!
  trusted(reason: "dm_rt_stdout_flush calls libc fflush(stdout)") do
    dm_rt.io_rt_stdout_flush
  end
end

pub def stderr_flush!
  trusted(reason: "dm_rt_stderr_flush calls libc fflush(stderr)") do
    dm_rt.io_rt_stderr_flush
  end
end
