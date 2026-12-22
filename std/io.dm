# Demantoid Standard Library — IO & Files (Ruby-style clean API)
# Backwards-compatible v0.1/v0.2 API + v1.0 upgrades (`stdin_read_line`, `stdin_read_all`,
# `eprint_str`, `stdout_flush!`, `stderr_flush!`, `read_bytes`, `write_bytes`).

module StdIo

extern_spec("dm_rt")
  def io_rt_stdin_read_line(mut out: String) -> Int32 as "dm_rt_stdin_read_line"
  def io_rt_stdin_read_all(mut out: String) as "dm_rt_stdin_read_all"
  def io_rt_eprint_str(s: Str) as "dm_rt_eprint_str"
  def io_rt_stdout_flush as "dm_rt_stdout_flush"
  def io_rt_stderr_flush as "dm_rt_stderr_flush"
  def io_rt_read_bytes(mut out_u8: Array[UInt8], path: Str) -> Int32 as "dm_fs_read_bytes"
  def io_rt_write_bytes(path: Str, bytes: Bytes) -> Int32 as "dm_fs_write_bytes"
  def io_rt_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
end

def io_strerror(code: Int32) -> String
  msg = ""
  trusted(reason: "dm_sys_strerror initializes out String with thread-safe strerror_r text") do
    dm_rt.io_rt_strerror(mut msg, code)
  end
  msg
end

# ---------------------------------------------------------------------------
# 1. Existing v0.1/v0.2 File & Console API (100% Backwards-Compatible)
# ---------------------------------------------------------------------------

pub def read_text(path: Str) -> String
  File.read(path)
end

pub def write_text(path: Str, content: Str) -> Bool
  File.write(path, content)
end

pub def append_text(path: Str, content: Str) -> Bool
  File.append(path, content)
end

pub def remove_file(path: Str) -> Bool
  File.remove(path)
end

pub def file_exists?(path: Str) -> Bool
  File.exists?(path)
end

pub def file_size(path: Str) -> Int64
  File.size(path)
end

pub def read_lines(path: Str) -> Array[String]
  out = Array[String].new
  content = File.read(path)
  len = content.size.to_int
  return out if len == 0

  pos = 0
  while pos < len
    rest = content.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    out.push!(raw_line.strip_suffix("\r").to_string)
    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

pub def write_lines(path: Str, lines: Array[String]) -> Bool
  n = lines.size.to_int
  return File.write(path, "") if n == 0

  total = 0
  i = 0
  while i < n
    total += lines[i].size.to_int + 1
    i += 1
  end

  buf = StringBuf.with_capacity(total.to_size)
  i = 0
  while i < n
    buf << lines[i]
    buf.push_byte!(10_u8)
    i += 1
  end
  File.write(path, buf.freeze)
end

pub def print_kv(label: Str, value: Str)
  puts "  #{label}: #{value}"
end

pub def warn_msg(msg: Str)
  eputs "[WARN] #{msg}"
end

pub def error_msg(msg: Str)
  eputs "[ERROR] #{msg}"
end

pub def print_divider(width: Int64)
  if width <= 0
    puts ""
    return
  end
  chunk = "----------------------------------------------------------------"
  rem = width
  while rem >= 64
    print chunk
    rem -= 64
  end
  if rem > 0
    print chunk.slice(0, rem)
  end
  puts ""
end

# ---------------------------------------------------------------------------
# 2. v1.0 Stdin, Stderr, Flush & One-Shot Binary File I/O
# ---------------------------------------------------------------------------

# Reads one line from stdin (stripping trailing `\n` / `\r\n`), returning `None` on EOF.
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

# Reads all remaining bytes from stdin until EOF into a String.
pub def stdin_read_all -> String
  out = ""
  trusted(reason: "dm_rt_stdin_read_all drains libc stdin safely into owned String out-param") do
    dm_rt.io_rt_stdin_read_all(mut out)
  end
  out
end

# Writes a string directly to stderr without a trailing newline.
pub def eprint_str(s: Str)
  trusted(reason: "dm_rt_eprint_str writes s.len bytes from valid DmStr view to libc stderr") do
    dm_rt.io_rt_eprint_str(s)
  end
end

# Flushes stdout immediately.
pub def stdout_flush!
  trusted(reason: "dm_rt_stdout_flush calls libc fflush(stdout)") do
    dm_rt.io_rt_stdout_flush
  end
end

# Flushes stderr immediately.
pub def stderr_flush!
  trusted(reason: "dm_rt_stderr_flush calls libc fflush(stderr)") do
    dm_rt.io_rt_stderr_flush
  end
end

# Reads the entire contents of a file as raw bytes (supports binary data and non-seekable streams).
pub def read_bytes(path: Str) -> Result[Array[UInt8], String]
  out = Array[UInt8].new
  rc = trusted(reason: "dm_fs_read_bytes opens path and populates owned Array[UInt8] with exact byte count") do
    dm_rt.io_rt_read_bytes(mut out, path)
  end
  if rc < 0_i32
    Err(io_strerror(rc))
  else
    Ok(out)
  end
end

# Writes raw bytes atomically-open/truncate to `path`, returning `Ok(true)` or `Err(message)`.
pub def write_bytes(path: Str, data: Bytes) -> Result[Bool, String]
  rc = trusted(reason: "dm_fs_write_bytes opens path and writes data.len bytes from valid Bytes slice") do
    dm_rt.io_rt_write_bytes(path, data)
  end
  if rc < 0_i32
    Err(io_strerror(rc))
  else
    Ok(true)
  end
end
