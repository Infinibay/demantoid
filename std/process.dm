# Demantoid Standard Library — Safe Subprocess Execution (Zero Shell, RAII `Child`)
#
# Executes programs directly via `execvp` (`dm_proc_run` / `dm_proc_spawn`) WITHOUT
# invoking any command shell, eliminating shell-injection vulnerabilities by construction.
# Every spawned `Child` implements `impl Drop` to close pipe descriptors and reap children.

module StdProcess

import std.sanitize

extern_spec("dm_rt")
  def rt_proc_run(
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
  def rt_proc_spawn(
    prog: Str,
    args: Array[String],
    cwd: Str,
    pipe_stdin: Int32,
    pipe_stdout: Int32,
    pipe_stderr: Int32,
    mut out_pid: Int64,
    mut out_stdin_fd: Int32,
    mut out_stdout_fd: Int32,
    mut out_stderr_fd: Int32
  ) -> Int32 as "dm_proc_spawn"
  def rt_proc_wait(pid: Int64, nonblock: Int32, mut out_exit_code: Int32) -> Int32 as "dm_proc_wait"
  def rt_proc_kill(pid: Int64, sig: Int32) -> Int32 as "dm_proc_kill"
  def rt_proc_close(fd: Int32) -> Int32 as "dm_fs_close"
  def rt_proc_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def rt_proc_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
  def rt_proc_exit(code: Int32) as "dm_os_exit"
  def rt_proc_strerror(mut out: String, err: Int32) as "dm_sys_strerror"
  def rt_proc_str_from_ptr(mut out: String, ptr: RawPtr, len: Size) as "dm_rt_ffi_string_from_ptr"
end

# ============================================================
# Verified Process Bounds & Exit-Code Kernels (Lean 4 Proved)
# ============================================================

pub verified total def proc_exit_ok?(code: Int64) -> res: Bool
  ensures res == (code == 0)

  code == 0
end

pub verified total def proc_clamp_timeout_ms(ms: Int64) -> res: Int64
  ensures res >= 0 && res <= 2147483647

  if ms <= 0
    0
  else
    if ms > 2147483647
      2147483647
    else
      ms
    end
  end
end

pub verified total def proc_valid_signal?(sig: Int64) -> res: Bool
  ensures res == (sig >= 1 && sig <= 64)

  sig >= 1 && sig <= 64
end

pub verified total def proc_clamp_exit_code(code: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  if code < 0
    0
  else
    if code > 255
      255
    else
      code
    end
  end
end

def proc_i64_to_i32(v: Int64) -> Int32
  out: Int32 = v
  out
end

def proc_err_string(rc: Int32) -> String
  err_num = if rc < 0_i32 then 0_i32 - rc else rc end
  msg = ""
  trusted(reason: "dm_sys_strerror safely formats errno into an initialized DmString") do
    dm_rt.rt_proc_strerror(mut msg, err_num)
  end
  msg
end

def proc_close_fd!(mut fd: Int32)
  if fd >= 0_i32
    trusted(reason: "closing owned child pipe fd once and marking invalid") do
      _ = dm_rt.rt_proc_close(fd)
    end
    fd = -1_i32
  end
end

def proc_read_fd_all!(mut fd: Int32, label: Str) -> Result[String, String]
  if fd < 0_i32
    return Err("child #{label} pipe is closed or not piped")
  end
  buf_cap: Int64 = 4096
  raw = Ffi.alloc(buf_cap.to_size)
  if Ffi.null?(raw)
    return Err("out of memory allocating #{label} read buffer")
  end
  out = StringBuf.with_capacity(256)
  while true
    n: Int64 = 0
    trusted(reason: "raw points to buf_cap allocated bytes for dm_fs_read on owned pipe fd") do
      n = dm_rt.rt_proc_read(fd, raw, buf_cap)
    end
    if n < 0
      Ffi.free(raw)
      return Err("read_#{label}_all failed: #{proc_err_string(proc_i64_to_i32(n))}")
    end
    break if n == 0
    piece = ""
    trusted(reason: "n is bounded in [1, buf_cap] and raw holds n valid bytes") do
      dm_rt.rt_proc_str_from_ptr(mut piece, raw, n.to_size)
    end
    out << piece
  end
  Ffi.free(raw)
  proc_close_fd!(mut fd)
  Ok(out.freeze)
end

def proc_kill_pid(pid: Int64, reaped: Bool, sig: Int64) -> Result[Bool, String]
  if !proc_valid_signal?(sig)
    return Err("invalid signal number: #{sig}")
  end
  if reaped || pid <= 0
    return Ok(false)
  end
  rc: Int32 = 0_i32
  sig32 = proc_i64_to_i32(sig)
  trusted(reason: "sending validated POSIX signal to owned child pid via dm_proc_kill") do
    rc = dm_rt.rt_proc_kill(pid, sig32)
  end
  if rc < 0_i32
    return Err("kill failed: #{proc_err_string(rc)}")
  end
  Ok(true)
end

def proc_validate_command(prog: Str, args: Array[String], cwd: Str, env_kv: Array[String]) -> Result[Bool, String]
  if prog.empty?
    return Err("command program must not be empty")
  end
  if sanitize_has_nul?(prog)
    return Err("command program contains NUL byte")
  end
  if sanitize_has_nul?(cwd)
    return Err("command cwd contains NUL byte")
  end
  n = args.size.to_int
  i = 0
  while i < n
    if sanitize_has_nul?(args[i])
      return Err("command argument contains NUL byte")
    end
    i += 1
  end
  ne = env_kv.size.to_int
  i = 0
  while i < ne
    if sanitize_has_nul?(env_kv[i])
      return Err("command env entry contains NUL byte")
    end
    i += 1
  end
  Ok(true)
end

def proc_exec_command(
    prog: Str,
    args: Array[String],
    cwd: Str,
    env_kv: Array[String],
    stdin_data: Str,
    timeout_val: Int64
  ) -> Result[Output, String]
  _ = try proc_validate_command(prog, args, cwd, env_kv)
  out_stdout = ""
  out_stderr = ""
  out_code: Int32 = -1_i32
  t_ms = proc_i64_to_i32(proc_clamp_timeout_ms(timeout_val))
  rc: Int32 = 0_i32
  trusted(reason: "all strings validated NUL-free before invoking dm_proc_run direct execvp shim") do
    rc = dm_rt.rt_proc_run(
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
    # ETIMEDOUT is 110 on Linux, 60 on macOS/BSD
    if rc == -110_i32 || rc == -60_i32
      return Err("process '#{prog}' timed out after #{timeout_val}ms")
    end
    return Err("process '#{prog}' failed: #{proc_err_string(rc)}")
  end
  ec = out_code.to_i64
  Ok(Output.new(
      exit_code: ec,
      stdout: out_stdout,
      stderr: out_stderr,
      ok: proc_exit_ok?(ec),
      err_code: 0
  ))
end

# ============================================================
# Output & Spawned Child (RAII `impl Drop`)
# ============================================================

pub struct Output
  exit_code: Int64
  stdout: String
  stderr: String
  ok: Bool
  err_code: Int64
end

pub struct Child
  pid: Int64
  stdin_fd: Int32
  stdout_fd: Int32
  stderr_fd: Int32
  reaped: Bool
  exit_code: Int64
end

impl Drop for Child
  def drop!
    proc_close_fd!(mut @stdin_fd)
    proc_close_fd!(mut @stdout_fd)
    proc_close_fd!(mut @stderr_fd)
    if !@reaped && @pid > 0
      code: Int32 = 0_i32
      wr: Int32 = 0_i32
      trusted(reason: "nonblocking waitpid check in Child.drop! prevents zombie processes") do
        wr = dm_rt.rt_proc_wait(@pid, 1_i32, mut code)
      end
      if wr == 0_i32
        trusted(reason: "terminating and reaping abandoned child in Child.drop! prevents leaks/zombies") do
          _ = dm_rt.rt_proc_kill(@pid, 9_i32)
          _ = dm_rt.rt_proc_wait(@pid, 0_i32, mut code)
        end
      end
      @reaped = true
      @exit_code = code.to_i64
    end
  end
end

impl Child
  pub def close_stdin!
    proc_close_fd!(mut @stdin_fd)
  end

  pub def close_stdout!
    proc_close_fd!(mut @stdout_fd)
  end

  pub def close_stderr!
    proc_close_fd!(mut @stderr_fd)
  end

  pub def write_stdin!(data: Str) -> Result[Int64, String]
    if @stdin_fd < 0_i32
      return Err("child stdin pipe is closed or not piped")
    end
    total = data.size.to_int
    written = 0
    while written < total
      chunk = data.slice(written, total)
      n: Int64 = 0
      trusted(reason: "chunk.as_ptr is valid for chunk.size bytes while calling dm_fs_write on @stdin_fd") do
        n = dm_rt.rt_proc_write(@stdin_fd, chunk.as_ptr, chunk.size.to_int)
      end
      if n < 0
        return Err("write_stdin failed: #{proc_err_string(proc_i64_to_i32(n))}")
      end
      break if n == 0
      written += n
    end
    Ok(written)
  end

  pub def read_stdout_all! -> Result[String, String]
    proc_read_fd_all!(mut @stdout_fd, "stdout")
  end

  pub def read_stderr_all! -> Result[String, String]
    proc_read_fd_all!(mut @stderr_fd, "stderr")
  end

  pub def wait! -> Result[Int64, String]
    if @reaped
      return Ok(@exit_code)
    end
    if @pid <= 0
      return Err("invalid child pid")
    end
    code: Int32 = 0_i32
    rc: Int32 = 0_i32
    trusted(reason: "blocking waitpid on owned child pid via dm_proc_wait") do
      rc = dm_rt.rt_proc_wait(@pid, 0_i32, mut code)
    end
    if rc < 0_i32
      return Err("wait failed: #{proc_err_string(rc)}")
    end
    @reaped = true
    @exit_code = code.to_i64
    Ok(@exit_code)
  end

  pub def try_wait! -> Result[Option[Int64], String]
    if @reaped
      return Ok(Some(@exit_code))
    end
    if @pid <= 0
      return Err("invalid child pid")
    end
    code: Int32 = 0_i32
    rc: Int32 = 0_i32
    trusted(reason: "nonblocking waitpid on owned child pid via dm_proc_wait") do
      rc = dm_rt.rt_proc_wait(@pid, 1_i32, mut code)
    end
    if rc < 0_i32
      Err("try_wait failed: #{proc_err_string(rc)}")
    elsif rc == 0_i32
      Ok(None)
    else
      @reaped = true
      @exit_code = code.to_i64
      Ok(Some(@exit_code))
    end
  end

  pub def kill_sig!(sig: Int64) -> Result[Bool, String]
    proc_kill_pid(@pid, @reaped, sig)
  end

  pub def kill! -> Result[Bool, String]
    proc_kill_pid(@pid, @reaped, 9)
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
  pub def new(prog: Str) -> Command
    Command.new(
      prog: prog.to_string,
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
    buf = StringBuf.with_capacity(k.size + v.size + 1)
    buf << k
    buf.push_byte!(61_u8)
    buf << v
    @env_kv.push!(buf.freeze)
  end

  pub def stdin_str!(s: Str)
    @stdin_data = s.to_string
  end

  pub def timeout_ms!(ms: Int64)
    @timeout_val = proc_clamp_timeout_ms(ms)
  end

  pub def pipe_stdio!(pin: Bool, pout: Bool, perr: Bool)
    @pipe_in = pin
    @pipe_out = pout
    @pipe_err = perr
  end

  pub def output! -> Result[Output, String]
    proc_exec_command(@prog, @args, @cwd, @env_kv, @stdin_data, @timeout_val)
  end

  pub def status! -> Result[Int64, String]
    res = try proc_exec_command(@prog, @args, @cwd, @env_kv, @stdin_data, @timeout_val)
    Ok(res.exit_code)
  end

  pub def spawn! -> Result[Child, String]
    _ = try proc_validate_command(@prog, @args, @cwd, @env_kv)
    out_pid: Int64 = -1
    in_fd: Int32 = -1_i32
    out_fd: Int32 = -1_i32
    err_fd: Int32 = -1_i32
    p_in: Int32 = if @pipe_in then 1_i32 else 0_i32 end
    p_out: Int32 = if @pipe_out then 1_i32 else 0_i32 end
    p_err: Int32 = if @pipe_err then 1_i32 else 0_i32 end
    rc: Int32 = 0_i32
    trusted(reason: "all strings validated NUL-free before invoking dm_proc_spawn direct execvp shim") do
      rc = dm_rt.rt_proc_spawn(
        @prog,
        @args,
        @cwd,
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
      return Err("spawn '#{@prog}' failed: #{proc_err_string(rc)}")
    end
    Ok(Child.new(
        pid: out_pid,
        stdin_fd: in_fd,
        stdout_fd: out_fd,
        stderr_fd: err_fd,
        reaped: false,
        exit_code: -1
    ))
  end
end

# ============================================================
# Convenience Top-Level Functions
# ============================================================

pub def proc_run(prog: Str, args: Array[String]) -> Result[Output, String]
  cmd = Command.new(prog)
  cmd.args!(args)
  cmd.output!
end

pub def proc_exit(code: Int64)
  clamped = proc_i64_to_i32(proc_clamp_exit_code(code))
  trusted(reason: "terminates the current process cleanly via dm_os_exit") do
    dm_rt.rt_proc_exit(clamped)
  end
end
