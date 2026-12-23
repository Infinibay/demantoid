# Demantoid Standard Library — Safe Subprocess Execution, RAII Child & Shell Quoting
# Consolidates direct `execvp` process management (`Command`, `ProcessOutput`, `Child`)
# with strict POSIX shell quoting, command joining, shlex splitting, and PATH lookup.

module StdOsProcess

import std.prelude
import std.error
import std.os
import std.io.path
import std.io.fs

extern_spec("dm_rt")
  def proc_rt_run(
    prog: Str,
    args: Array[String],
    cwd: Str,
    env_kv: Array[String],
    stdin_data: Str,
    timeout_ms: Int32,
    mut out_stdout: String,
    mut out_stderr: String,
    mut out_exit_code: Int32
  ) -> Int32 as "dm_proc_run"
  def proc_rt_spawn_env(
    prog: Str,
    args: Array[String],
    cwd: Str,
    env_kv: Array[String],
    pipe_stdin: Int32,
    pipe_stdout: Int32,
    pipe_stderr: Int32,
    mut out_pid: Int64,
    mut out_stdin_fd: Int32,
    mut out_stdout_fd: Int32,
    mut out_stderr_fd: Int32
  ) -> Int32 as "dm_proc_spawn_env"
  def proc_rt_wait(pid: Int64, nonblock: Int32, mut out_exit_code: Int32) -> Int32 as "dm_proc_wait"
  def proc_rt_kill(pid: Int64, sig: Int32) -> Int32 as "dm_proc_kill"
  def proc_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def proc_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def proc_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
end

# ============================================================
# Verified Process Timeout Kernel (Formally Verified)
# ============================================================

pub verified total def clamp_timeout_ms(ms: Int64) -> res: Int64
  ensures res >= 0 && res <= 2147483647

  if ms <= 0
    0
  elsif ms > 2147483647
    2147483647
  else
    ms
  end
end

# ============================================================
# Internal Helpers
# ============================================================

def has_nul?(s: Str) -> Bool
  len = s.size.to_int
  i = 0
  while i < len
    return true if s.byte_at(i) == 0_u8
    i += 1
  end
  false
end

def i64_to_i32(v: Int64) -> Int32
  out: Int32 = v
  out
end

def close_fd!(mut fd: Int32)
  if fd >= 0_i32
    trusted(reason: "closing owned child pipe fd once and invalidating descriptor") do
      _ = dm_rt.proc_rt_close(fd)
    end
    fd = -1_i32
  end
end

def read_fd_all!(mut fd: Int32, label: Str) -> Result[String, IoError]
  if fd < 0_i32
    return Err(IoError.invalid("child #{label} pipe is closed or not piped"))
  end
  buf_cap: Int64 = 4096
  chunk = Array[UInt8].with_capacity(buf_cap.to_size)
  out = StringBuf.with_capacity(256_u64)
  while true
    chunk.resize!(buf_cap.to_size)
    n = trusted(reason: "chunk resized to buf_cap guarantees valid buffer for dm_fs_read") do
      dm_rt.proc_rt_read(fd, chunk.as_mut_ptr, buf_cap)
    end
    if n < 0
      return Err(IoError.from_errno_ctx(i64_to_i32(n), label))
    end
    break if n == 0
    i = 0
    while i < n
      out.push_byte!(chunk[i])
      i += 1
    end
  end
  close_fd!(mut fd)
  Ok(out.freeze)
end

def kill_pid(pid: Int64, reaped: Bool, sig: Int32) -> Result[Unit, IoError]
  if sig < 1_i32 || sig >= 64_i32
    return Err(IoError.invalid("invalid signal number: #{sig}"))
  end
  return Ok(Unit) if reaped || pid <= 0
  rc = trusted(reason: "sending validated POSIX signal to owned child pid via dm_proc_kill") do
    dm_rt.proc_rt_kill(pid, sig)
  end
  if rc < 0_i32
    Err(IoError.from_errno(rc))
  else
    Ok(Unit)
  end
end

def validate_command(prog: Str, args: Array[String], cwd: Str, env_kv: Array[String]) -> Result[Unit, IoError]
  if prog.empty?
    return Err(IoError.invalid("command program must not be empty"))
  end
  if has_nul?(prog)
    return Err(IoError.invalid("command program contains NUL byte"))
  end
  if has_nul?(cwd)
    return Err(IoError.invalid("command cwd contains NUL byte"))
  end
  n = args.size.to_int
  i = 0
  while i < n
    if has_nul?(args[i])
      return Err(IoError.invalid("command argument contains NUL byte"))
    end
    i += 1
  end
  ne = env_kv.size.to_int
  i = 0
  while i < ne
    if has_nul?(env_kv[i])
      return Err(IoError.invalid("command env entry contains NUL byte"))
    end
    i += 1
  end
  Ok(Unit)
end

def exec_command_impl(
    prog: Str,
    args: Array[String],
    cwd: Str,
    env_kv: Array[String],
    stdin_data: Str,
    timeout_val: Int64
  ) -> Result[ProcessOutput, IoError]
  try validate_command(prog, args, cwd, env_kv)
  out_stdout = ""
  out_stderr = ""
  out_code: Int32 = -1_i32
  t_ms = i64_to_i32(clamp_timeout_ms(timeout_val))
  rc = trusted(reason: "all strings validated NUL-free before invoking dm_proc_run direct execvp shim") do
    dm_rt.proc_rt_run(
      prog,
      args,
      cwd,
      env_kv,
      stdin_data,
      t_ms,
      mut out_stdout,
      mut out_stderr,
      mut out_code
    )
  end
  if rc < 0_i32
    return Err(IoError.from_errno_ctx(rc, prog))
  end
  Ok(ProcessOutput.new(
    exit_code: out_code,
    stdout: out_stdout,
    stderr: out_stderr
  ))
end

# ============================================================
# ProcessOutput & RAII Spawned Child (`impl Drop`)
# ============================================================

pub struct ProcessOutput
  exit_code: Int32
  stdout: String
  stderr: String
end

impl ProcessOutput
  pub def success? -> Bool = @exit_code == 0_i32
  pub def ok? -> Bool = @exit_code == 0_i32
end

pub struct Child
  pid: Int64
  stdin_fd: Int32
  stdout_fd: Int32
  stderr_fd: Int32
  reaped: Bool
  exit_code: Int32
end

impl Drop for Child
  def drop!
    close_fd!(mut @stdin_fd)
    close_fd!(mut @stdout_fd)
    close_fd!(mut @stderr_fd)
    if !@reaped && @pid > 0
      code: Int32 = 0_i32
      wr = trusted(reason: "nonblocking waitpid check in Child.drop! prevents zombie processes") do
        dm_rt.proc_rt_wait(@pid, 1_i32, mut code)
      end
      if wr == 0_i32
        trusted(reason: "terminating and reaping abandoned child in Child.drop! prevents leaks/zombies") do
          _ = dm_rt.proc_rt_kill(@pid, 9_i32)
          _ = dm_rt.proc_rt_wait(@pid, 0_i32, mut code)
        end
      end
      @reaped = true
      @exit_code = code
    end
  end
end

impl Child
  pub def close_stdin!
    close_fd!(mut @stdin_fd)
  end

  pub def close_stdout!
    close_fd!(mut @stdout_fd)
  end

  pub def close_stderr!
    close_fd!(mut @stderr_fd)
  end

  pub def write_stdin!(data: Str) -> Result[Int64, IoError]
    if @stdin_fd < 0_i32
      return Err(IoError.invalid("child stdin pipe is closed or not piped"))
    end
    total = data.size.to_int
    written = 0
    while written < total
      chunk = data.slice(written, total)
      n = trusted(reason: "chunk.as_ptr is valid for chunk.size bytes while calling dm_fs_write on @stdin_fd") do
        dm_rt.proc_rt_write(@stdin_fd, chunk.as_ptr, chunk.size.to_int)
      end
      if n < 0
        return Err(IoError.from_errno_ctx(i64_to_i32(n), "stdin"))
      end
      break if n == 0
      written += n
    end
    Ok(written)
  end

  pub def read_stdout_all! -> Result[String, IoError]
    read_fd_all!(mut @stdout_fd, "stdout")
  end

  pub def read_stderr_all! -> Result[String, IoError]
    read_fd_all!(mut @stderr_fd, "stderr")
  end

  pub def wait! -> Result[Int32, IoError]
    return Ok(@exit_code) if @reaped
    return Err(IoError.invalid("invalid child pid")) if @pid <= 0
    code: Int32 = 0_i32
    rc = trusted(reason: "blocking waitpid on owned child pid via dm_proc_wait") do
      dm_rt.proc_rt_wait(@pid, 0_i32, mut code)
    end
    if rc < 0_i32
      return Err(IoError.from_errno(rc))
    end
    @reaped = true
    @exit_code = code
    Ok(@exit_code)
  end

  pub def try_wait! -> Result[Option[Int32], IoError]
    return Ok(Some(@exit_code)) if @reaped
    return Err(IoError.invalid("invalid child pid")) if @pid <= 0
    code: Int32 = 0_i32
    rc = trusted(reason: "nonblocking waitpid on owned child pid via dm_proc_wait") do
      dm_rt.proc_rt_wait(@pid, 1_i32, mut code)
    end
    if rc < 0_i32
      Err(IoError.from_errno(rc))
    elsif rc == 0_i32
      Ok(None)
    else
      @reaped = true
      @exit_code = code
      Ok(Some(@exit_code))
    end
  end

  pub def kill_sig!(sig: Int32) -> Result[Unit, IoError]
    kill_pid(@pid, @reaped, sig)
  end

  pub def kill! -> Result[Unit, IoError]
    kill_pid(@pid, @reaped, 9_i32)
  end
end

# ============================================================
# Command Builder (Direct `execvp`, Zero Shell)
# ============================================================

pub struct Command
  prog: String
  args: Array[String]
  cwd: String
  env_kv: Array[String]
  stdin_data: String
  timeout_val: Int64
  pipe_in: Bool
  pipe_out: Bool
  pipe_err: Bool
end

impl Command
  pub def new(program: Str) -> Command
    Command.new(
      prog: program.to_string,
      args: Array[String].new,
      cwd: "",
      env_kv: Array[String].new,
      stdin_data: "",
      timeout_val: 0,
      pipe_in: true,
      pipe_out: true,
      pipe_err: true
    )
  end

  pub def arg!(a: Str)
    @args.push!(a.to_string)
  end

  pub def args!(arr: Array[String])
    n = arr.size.to_int
    i = 0
    while i < n
      @args.push!(arr[i].to_string)
      i += 1
    end
  end

  pub def cwd!(dir: Str)
    @cwd = dir.to_string
  end

  pub def env!(k: Str, v: Str)
    buf = StringBuf.with_capacity(k.size + v.size + 1_u64)
    buf << k
    buf.push_byte!(61_u8)
    buf << v
    @env_kv.push!(buf.freeze)
  end

  pub def stdin_str!(s: Str)
    @stdin_data = s.to_string
  end

  pub def timeout_ms!(ms: Int64)
    @timeout_val = clamp_timeout_ms(ms)
  end

  pub def pipe_stdio!(pin: Bool, pout: Bool, perr: Bool)
    @pipe_in = pin
    @pipe_out = pout
    @pipe_err = perr
  end

  pub def output! -> Result[ProcessOutput, IoError]
    exec_command_impl(@prog, @args, @cwd, @env_kv, @stdin_data, @timeout_val)
  end

  pub def status! -> Result[Int32, IoError]
    res = try exec_command_impl(@prog, @args, @cwd, @env_kv, @stdin_data, @timeout_val)
    Ok(res.exit_code)
  end

  pub def spawn! -> Result[Child, IoError]
    try validate_command(@prog, @args, @cwd, @env_kv)
    out_pid: Int64 = -1
    in_fd: Int32 = -1_i32
    out_fd: Int32 = -1_i32
    err_fd: Int32 = -1_i32
    p_in: Int32 = if @pipe_in then 1_i32 else 0_i32 end
    p_out: Int32 = if @pipe_out then 1_i32 else 0_i32 end
    p_err: Int32 = if @pipe_err then 1_i32 else 0_i32 end
    rc = trusted(reason: "all strings validated NUL-free before invoking dm_proc_spawn_env with custom env_kv") do
      dm_rt.proc_rt_spawn_env(
        @prog,
        @args,
        @cwd,
        @env_kv,
        p_in,
        p_out,
        p_err,
        mut out_pid,
        mut in_fd,
        mut out_fd,
        mut err_fd
      )
    end
    if rc < 0_i32
      return Err(IoError.from_errno_ctx(rc, @prog))
    end
    Ok(Child.new(
      pid: out_pid,
      stdin_fd: in_fd,
      stdout_fd: out_fd,
      stderr_fd: err_fd,
      reaped: false,
      exit_code: -1_i32
    ))
  end
end

# ============================================================
# Top-Level Runners, PATH Lookup & Safe POSIX Shell Quoting
# ============================================================

pub def run(program: Str, args: Array[String]) -> Result[ProcessOutput, IoError]
  cmd = Command.new(program)
  cmd.args!(args)
  cmd.output!
end

#[cfg(windows)]
def win_pathext -> Array[String]
  raw = os.env("PATHEXT")
  if raw.some?
    parts = os.split_paths(raw.unwrap.as_str)
    return parts if !parts.empty?
  end
  exts = Array[String].with_capacity(4_u64)
  exts.push!(".exe")
  exts.push!(".cmd")
  exts.push!(".bat")
  exts.push!(".com")
  exts
end

#[cfg(windows)]
def win_probe_executable(base: Str, exts: Array[String]) -> Option[String]
  if fs.is_file?(base)
    return Some(base.to_string)
  end
  n = exts.size.to_int
  i = 0
  while i < n
    cand = "#{base}#{exts[i]}"
    if fs.is_file?(cand)
      return Some(cand)
    end
    i += 1
  end
  None
end

#[cfg(windows)]
pub def which(name: Str) -> Option[String]
  return None if name.empty? || has_nul?(name)
  exts = win_pathext
  if name.index_of('/') >= 0 || name.index_of('\\') >= 0 || path.has_windows_drive?(name)
    return win_probe_executable(name, exts)
  end
  dirs = os.path_entries()
  n = dirs.size.to_int
  i = 0
  while i < n
    candidate = path.join(dirs[i], name)
    found = win_probe_executable(candidate, exts)
    return found if found.some?
    i += 1
  end
  None
end

#[cfg(not(windows))]
def is_executable_file?(p: Str) -> Bool
  match fs.stat(p)
    when Ok(m)
      m.is_file? && (m.mode & 73) != 0
    when Err(_)
      false
  end
end

#[cfg(not(windows))]
pub def which(name: Str) -> Option[String]
  return None if name.empty? || has_nul?(name)
  if name.index_of('/') >= 0
    if is_executable_file?(name)
      return Some(name.to_string)
    end
    return None
  end
  dirs = os.path_entries()
  n = dirs.size.to_int
  i = 0
  while i < n
    candidate = path.join(dirs[i], name)
    if is_executable_file?(candidate)
      return Some(candidate)
    end
    i += 1
  end
  None
end

pub def find_in_path(name: Str) -> Option[String]
  which(name)
end

def safe_unquoted_byte?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) ||
    (b >= 97_u8 && b <= 122_u8) ||
    (b >= 48_u8 && b <= 57_u8) ||
    b == 95_u8 || b == 46_u8 || b == 47_u8 || b == 45_u8 ||
    b == 43_u8 || b == 58_u8 || b == 61_u8 || b == 64_u8
end

# Returns true iff `arg` is non-empty and safe to emit unquoted in POSIX sh/bash/zsh.
pub def safe_arg?(arg: Str) -> Bool
  len = arg.size.to_int
  return false if len == 0
  i = 0
  while i < len
    return false if !safe_unquoted_byte?(arg.byte_at(i))
    i += 1
  end
  true
end

# Quotes `arg` safely for POSIX sh/bash/zsh (passes through safe_arg? untouched;
# wraps everything else in single quotes escaping `'` as `'\''`).
pub def quote_arg(arg: Str) -> String
  len = arg.size.to_int
  return "''".to_string if len == 0
  return arg.to_string if safe_arg?(arg)

  buf = StringBuf.with_capacity(arg.size + 8_u64)
  buf.push_byte!(39_u8)
  i = 0
  while i < len
    b = arg.byte_at(i)
    if b == 39_u8
      buf << "'\\''"
    elsif b != 0_u8
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.push_byte!(39_u8)
  buf.freeze
end

pub def join_command(argv: Array[String]) -> String
  n = argv.size.to_int
  return "".to_string if n == 0
  buf = StringBuf.with_capacity(64_u64)
  i = 0
  while i < n
    if i > 0
      buf.push_byte!(32_u8)
    end
    buf << quote_arg(argv[i])
    i += 1
  end
  buf.freeze
end

def is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

# Shlex-style POSIX command-line splitter supporting single quotes, double quotes,
# backslash escapes, and `#` comments at token boundaries.
pub def split_shell(line: Str) -> Result[Array[String], ParseError]
  if has_nul?(line)
    return Err(ParseError.simple("shell line contains NUL byte"))
  end
  out = Array[String].new
  len = line.size.to_int
  i = 0

  while i < len
    while i < len && is_ws?(line.byte_at(i))
      i += 1
    end
    break if i >= len
    break if line.byte_at(i) == 35_u8

    tok = StringBuf.with_capacity(32_u64)
    in_single = false
    in_double = false
    has_token = false

    while i < len
      b = line.byte_at(i)
      if in_single
        if b == 39_u8
          in_single = false
        else
          tok.push_byte!(b)
        end
        i += 1
      elsif in_double
        if b == 34_u8
          in_double = false
          i += 1
        elsif b == 92_u8
          if i + 1 >= len
            return Err(ParseError.at_src(line, i, "unterminated escape in double-quoted string"))
          end
          nxt = line.byte_at(i + 1)
          if nxt == 34_u8 || nxt == 92_u8 || nxt == 36_u8 || nxt == 96_u8
            tok.push_byte!(nxt)
            i += 2
          elsif nxt == 10_u8
            i += 2
          else
            tok.push_byte!(92_u8)
            tok.push_byte!(nxt)
            i += 2
          end
        else
          tok.push_byte!(b)
          i += 1
        end
      else
        if is_ws?(b)
          break
        elsif b == 39_u8
          in_single = true
          has_token = true
          i += 1
        elsif b == 34_u8
          in_double = true
          has_token = true
          i += 1
        elsif b == 92_u8
          if i + 1 >= len
            return Err(ParseError.at_src(line, i, "trailing backslash in shell command"))
          end
          nxt = line.byte_at(i + 1)
          if nxt == 10_u8
            i += 2
          else
            tok.push_byte!(nxt)
            has_token = true
            i += 2
          end
        else
          tok.push_byte!(b)
          has_token = true
          i += 1
        end
      end
    end

    if in_single
      return Err(ParseError.at_src(line, i, "unterminated single-quoted string"))
    end
    if in_double
      return Err(ParseError.at_src(line, i, "unterminated double-quoted string"))
    end
    if has_token
      out.push!(tok.freeze)
    end
  end

  Ok(out)
end
