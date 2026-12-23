# Demantoid Standard Library — Operating System Info, Environment & Process Control
# Consolidates OS introspection, process arguments, and environment management
# with unified `Result[T, IoError]` error handling.

module StdOs

import std.prelude
import std.error

extern_spec("dm_rt")
  def os_rt_pid -> Int64 as "dm_os_pid"
  def os_rt_ppid -> Int64 as "dm_os_ppid"
  def os_rt_uid -> Int64 as "dm_os_uid"
  def os_rt_gid -> Int64 as "dm_os_gid"
  def os_rt_page_size -> Int64 as "dm_os_page_size"
  def os_rt_cpu_count -> Int64 as "dm_os_cpu_count"
  def os_rt_hostname(mut out: String) as "dm_os_hostname"
  def os_rt_cwd(mut out: String) as "dm_os_cwd"
  def os_rt_chdir(path: Str) -> Int32 as "dm_os_chdir"
  def os_rt_temp_dir(mut out: String) as "dm_os_temp_dir"
  def os_rt_home_dir(mut out: String) as "dm_os_home_dir"
  def os_rt_env_set(k: Str, v: Str) -> Int32 as "dm_os_env_set"
  def os_rt_env_remove(k: Str) -> Int32 as "dm_os_env_remove"
  def os_rt_exit(code: Int32) as "dm_os_exit"
  def os_rt_errno -> Int32 as "dm_sys_errno"
end

# ============================================================
# Verified OS Boundary Kernels (Formally Verified)
# ============================================================

pub verified total def clamp_exit_code(code: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  if code < 0
    0
  elsif code > 255
    255
  else
    code
  end
end

pub verified total def clamp_workers(cpus: Int64, max_workers: Int64) -> res: Int64
  requires max_workers >= 1
  ensures  res >= 1 && res <= max_workers

  if cpus <= 1
    1
  elsif cpus > max_workers
    max_workers
  else
    cpus
  end
end

# ============================================================
# Environment Variables & Process Arguments
# ============================================================

def key_invalid?(key: Str) -> Bool
  len = key.size.to_int
  return true if len == 0
  i = 0
  while i < len
    b = key.byte_at(i)
    return true if b == 0_u8 || b == 61_u8
    i += 1
  end
  false
end

pub def env_has?(key: Str) -> Bool
  return false if key.empty?
  Env.has?(key)
end

pub def env(key: Str) -> Option[String]
  if !key.empty? && Env.has?(key)
    Some(Env.get(key))
  else
    None
  end
end

pub def env_or(key: Str, fallback: Str) -> String
  if !key.empty? && Env.has?(key)
    Env.get(key)
  else
    fallback.to_string
  end
end

pub def set_env!(key: Str, val: Str) -> Result[Unit, IoError]
  if key_invalid?(key)
    return Err(IoError.invalid("environment variable name must be non-empty and free of '=' or NUL"))
  end
  rc = trusted(reason: "dm_os_env_set invokes setenv(k, v, 1) with bounds-checked DmStr slices") do
    dm_rt.os_rt_env_set(key, val)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, key))
  else
    Ok(Unit)
  end
end

pub def remove_env!(key: Str) -> Result[Unit, IoError]
  if key_invalid?(key)
    return Err(IoError.invalid("environment variable name must be non-empty and free of '=' or NUL"))
  end
  rc = trusted(reason: "dm_os_env_remove invokes unsetenv(k) with bounds-checked DmStr slice") do
    dm_rt.os_rt_env_remove(key)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, key))
  else
    Ok(Unit)
  end
end

# Returns all process arguments including argv[0].
pub def args -> Array[String]
  n = Env.args_count
  out = Array[String].with_capacity(if n > 0 then n.to_u64 else 0_u64 end)
  i = 0
  while i < n
    out.push!(Env.arg(i))
    i += 1
  end
  out
end

# Returns argv[0] if present.
pub def arg0 -> Option[String]
  if Env.args_count > 0
    Some(Env.arg(0))
  else
    None
  end
end

# Splits a colon-separated PATH-like string into non-empty entries.
pub def split_paths(val: Str) -> Array[String]
  out = Array[String].new
  len = val.size.to_int
  return out if len == 0

  start = 0
  i = 0
  while i <= len
    is_sep = if i == len then true else val.byte_at(i) == 58_u8 end
    if is_sep
      if i > start
        out.push!(val.slice(start, i).to_string)
      end
      start = i + 1
    end
    i += 1
  end
  out
end

pub def path_entries -> Array[String]
  if Env.has?("PATH")
    split_paths(Env.get("PATH").as_str)
  else
    Array[String].new
  end
end

# ============================================================
# Process & Host Introspection
# ============================================================

pub def pid -> Int64
  trusted(reason: "dm_os_pid invokes read-only POSIX getpid()") do
    dm_rt.os_rt_pid
  end
end

pub def ppid -> Int64
  trusted(reason: "dm_os_ppid invokes read-only POSIX getppid()") do
    dm_rt.os_rt_ppid
  end
end

pub def uid -> Int64
  trusted(reason: "dm_os_uid invokes read-only POSIX getuid()") do
    dm_rt.os_rt_uid
  end
end

pub def gid -> Int64
  trusted(reason: "dm_os_gid invokes read-only POSIX getgid()") do
    dm_rt.os_rt_gid
  end
end

pub def page_size -> Int64
  trusted(reason: "dm_os_page_size queries sysconf(_SC_PAGESIZE) with safe fallback") do
    dm_rt.os_rt_page_size
  end
end

pub def cpu_count -> Int64
  trusted(reason: "dm_os_cpu_count queries sysconf(_SC_NPROCESSORS_ONLN) with >=1 fallback") do
    dm_rt.os_rt_cpu_count
  end
end

pub def hostname -> String
  out = "".to_string
  trusted(reason: "dm_os_hostname writes NUL-safe hostname into owned out String") do
    dm_rt.os_rt_hostname(mut out)
  end
  out
end

pub def cwd -> Result[String, IoError]
  out = "".to_string
  trusted(reason: "dm_os_cwd writes current working directory into owned out String") do
    dm_rt.os_rt_cwd(mut out)
  end
  if out.empty?
    err = trusted(reason: "dm_sys_errno reads thread-local errno after failed getcwd") do
      dm_rt.os_rt_errno
    end
    if err != 0_i32
      Err(IoError.from_errno(err))
    else
      Err(IoError.other("failed to determine current working directory"))
    end
  else
    Ok(out)
  end
end

pub def chdir!(dir: Str) -> Result[Unit, IoError]
  return Err(IoError.invalid("chdir directory must not be empty")) if dir.empty?
  rc = trusted(reason: "dm_os_chdir invokes POSIX chdir with bounds-checked DmStr path") do
    dm_rt.os_rt_chdir(dir)
  end
  if rc < 0_i32
    Err(IoError.from_errno_ctx(rc, dir))
  else
    Ok(Unit)
  end
end

pub def temp_dir -> String
  out = "".to_string
  trusted(reason: "dm_os_temp_dir writes temporary directory path into owned out String") do
    dm_rt.os_rt_temp_dir(mut out)
  end
  out
end

pub def home_dir -> Option[String]
  out = "".to_string
  trusted(reason: "dm_os_home_dir writes user home directory path into owned out String") do
    dm_rt.os_rt_home_dir(mut out)
  end
  if out.empty?
    None
  else
    Some(out)
  end
end

pub def exit!(code: Int32)
  trusted(reason: "dm_os_exit terminates the current process with the provided status code") do
    dm_rt.os_rt_exit(code)
  end
end
