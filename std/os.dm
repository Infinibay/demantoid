# Demantoid Standard Library — Operating System Info, Environment & Process Control
# Consolidates OS introspection, process arguments, and environment management
# with unified `Result[T, IoError]` error handling.

module StdOs

import std.prelude
import std.error
import std.col.map

extern_spec("dm_rt")
  def os_rt_pid -> res: Int64 as "dm_os_pid"
    ensures res > 0
  end
  def os_rt_ppid -> res: Int64 as "dm_os_ppid"
    ensures res >= 0
  end
  def os_rt_uid -> res: Int64 as "dm_os_uid"
    ensures res >= 0
  end
  def os_rt_gid -> res: Int64 as "dm_os_gid"
    ensures res >= 0
  end
  def os_rt_page_size -> res: Int64 as "dm_os_page_size"
    ensures res > 0
  end
  def os_rt_cpu_count -> res: Int64 as "dm_os_cpu_count"
    ensures res >= 1
  end
  def os_rt_hostname(mut out: String) as "dm_os_hostname"
  def os_rt_cwd(mut out: String) as "dm_os_cwd"
  def os_rt_chdir(path: StrView) -> Int32 as "dm_os_chdir"
  def os_rt_temp_dir(mut out: String) as "dm_os_temp_dir"
  def os_rt_home_dir(mut out: String) as "dm_os_home_dir"
  def os_rt_env_set(k: StrView, v: StrView) -> Int32 as "dm_os_env_set"
  def os_rt_env_remove(k: StrView) -> Int32 as "dm_os_env_remove"
  def os_rt_env_all(mut out_keys: Array[String], mut out_vals: Array[String]) -> Int32 as "dm_os_env_all"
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

def key_invalid?(key: StrView) -> Bool
  len = key.size
  return true if len == 0
  i = 0
  while i < len
    b = key.byte_at(i)
    return true if b == 0_u8 || b == 61_u8
    i += 1
  end
  false
end

pub def env_has?(key: StrView) -> Bool
  return false if key.empty?
  Env.has?(key)
end

pub def env(key: StrView) -> Option[String]
  if !key.empty? && Env.has?(key)
    Some(Env.get(key))
  else
    None
  end
end

pub def env_or(key: StrView, fallback: StrView) -> String
  if !key.empty? && Env.has?(key)
    Env.get(key)
  else
    fallback.to_string
  end
end

pub def env_required(key: StrView) -> Result[String, IoError]
  if key.empty?
    return Err(IoError.invalid("environment variable name must not be empty"))
  end
  if Env.has?(key)
    Ok(Env.get(key))
  else
    Err(IoError.new_kind(IoErrorKind::NotFound, "missing required environment variable: #{key}"))
  end
end

def env_is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

def env_trim(s: StrView) -> StrView
  len = s.size
  lo = 0
  while lo < len && env_is_ws?(s.byte_at(lo))
    lo += 1
  end
  hi = len
  while hi > lo && env_is_ws?(s.byte_at(hi - 1))
    hi -= 1
  end
  s.slice(lo, hi)
end

pub def env_i64(key: StrView) -> Option[Int64]
  return None if key.empty? || !Env.has?(key)
  raw = Env.get(key)
  s = env_trim(raw)
  len = s.size
  return None if len == 0

  pos = 0
  neg = false
  b0 = s.byte_at(0)
  if b0 == 45_u8
    neg = true
    pos = 1
  elsif b0 == 43_u8
    pos = 1
  end
  return None if pos >= len

  limit: UInt64 = if neg then 9223372036854775808_u64 else 9223372036854775807_u64 end
  acc: UInt64 = 0_u64
  while pos < len
    b = s.byte_at(pos)
    return None if b < 48_u8 || b > 57_u8
    digit = (b - 48_u8).to_u64
    return None if acc > (limit - digit) / 10_u64
    acc = acc * 10_u64 + digit
    pos += 1
  end

  if neg
    if acc == 9223372036854775808_u64
      Some(-9223372036854775807 - 1)
    else
      Some(0 - acc.to_i64)
    end
  else
    Some(acc.to_i64)
  end
end

pub def env_bool(key: StrView) -> Option[Bool]
  return None if key.empty? || !Env.has?(key)
  raw = Env.get(key)
  s = env_trim(raw)
  return None if s.empty?
  if s == "1" || s.casecmp?("true") || s.casecmp?("yes") || s.casecmp?("on") || s.casecmp?("y") || s.casecmp?("t")
    Some(true)
  elsif s == "0" || s.casecmp?("false") || s.casecmp?("no") || s.casecmp?("off") || s.casecmp?("n") || s.casecmp?("f")
    Some(false)
  else
    None
  end
end

pub def set_env!(key: StrView, val: StrView) -> Result[Unit, IoError]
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

pub def remove_env!(key: StrView) -> Result[Unit, IoError]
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

# Returns a snapshot of all environment variables as a `Map[String, String]` across Linux/macOS/Windows.
pub def env_all -> Map[String, String]
  keys = Array[String].new
  vals = Array[String].new
  _ = trusted(reason: "dm_os_env_all snapshots process environment variables into owned String arrays") do
    dm_rt.os_rt_env_all(mut keys, mut vals)
  end
  n = keys.size.to_int
  out = Map[String, String].with_capacity(if n > 0 then n else 16 end)
  i = 0
  while i < n
    out.set!(keys[i].clone, vals[i].clone)
    i += 1
  end
  out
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

#[cfg(windows)]
pub def path_list_sep -> StrView = ";"

#[cfg(not(windows))]
pub def path_list_sep -> StrView = ":"

#[cfg(windows)]
def path_sep_byte -> UInt8 = 59_u8

#[cfg(not(windows))]
def path_sep_byte -> UInt8 = 58_u8

# Splits a platform PATH-like string (`;` on Windows, `:` on Unix) into non-empty entries.
pub def split_paths(val: StrView) -> Array[String]
  out = Array[String].new
  len = val.size
  return out if len == 0

  sep_b = path_sep_byte
  start = 0
  i = 0
  while i <= len
    is_sep = if i == len then true else val.byte_at(i) == sep_b end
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
    split_paths(Env.get("PATH"))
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
  out = ""
  trusted(reason: "dm_os_hostname writes NUL-safe hostname into owned out String") do
    dm_rt.os_rt_hostname(mut out)
  end
  out
end

pub def cwd -> Result[String, IoError]
  out = ""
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

pub def chdir!(dir: StrView) -> Result[Unit, IoError]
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

def env_non_empty(key: StrView) -> Option[String]
  if Env.has?(key)
    v = Env.get(key)
    if !v.empty?
      return Some(v)
    end
  end
  None
end

#[cfg(windows)]
pub def temp_dir -> String
  if Env.has?("TMP")
    v = Env.get("TMP")
    return v if !v.empty?
  end
  if Env.has?("TEMP")
    v = Env.get("TEMP")
    return v if !v.empty?
  end
  if Env.has?("USERPROFILE")
    v = Env.get("USERPROFILE")
    return "#{v}\\AppData\\Local\\Temp" if !v.empty?
  end
  "C:\\Windows\\Temp"
end

#[cfg(not(windows))]
pub def temp_dir -> String
  if Env.has?("TMPDIR")
    v = Env.get("TMPDIR")
    return v if !v.empty?
  end
  out = ""
  trusted(reason: "dm_os_temp_dir writes temporary directory path into owned out String") do
    dm_rt.os_rt_temp_dir(mut out)
  end
  if out.empty?
    "/tmp"
  else
    out
  end
end

#[cfg(windows)]
pub def home_dir -> Option[String]
  u = env_non_empty("USERPROFILE")
  return u if u.some?
  h = env_non_empty("HOME")
  return h if h.some?
  if Env.has?("HOMEDRIVE") && Env.has?("HOMEPATH")
    hd = Env.get("HOMEDRIVE")
    hp = Env.get("HOMEPATH")
    if !hd.empty? && !hp.empty?
      return Some("#{hd}#{hp}")
    end
  end
  None
end

#[cfg(not(windows))]
pub def home_dir -> Option[String]
  out = ""
  trusted(reason: "dm_os_home_dir writes user home directory path into owned out String") do
    dm_rt.os_rt_home_dir(mut out)
  end
  if out.empty?
    None
  else
    Some(out)
  end
end

# User configuration directory:
# - Linux/Unix: `$XDG_CONFIG_HOME` or `$HOME/.config`
# - macOS: `$HOME/Library/Application Support`
# - Windows: `%APPDATA%` or `%USERPROFILE%\AppData\Roaming`
#[cfg(os = "macos")]
pub def config_dir -> Option[String]
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/Library/Application Support")
  else
    None
  end
end

#[cfg(windows)]
pub def config_dir -> Option[String]
  v = env_non_empty("APPDATA")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}\\AppData\\Roaming")
  else
    None
  end
end

#[cfg(not(any(os = "macos", windows)))]
pub def config_dir -> Option[String]
  v = env_non_empty("XDG_CONFIG_HOME")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/.config")
  else
    None
  end
end

# User cache directory:
# - Linux/Unix: `$XDG_CACHE_HOME` or `$HOME/.cache`
# - macOS: `$HOME/Library/Caches`
# - Windows: `%LOCALAPPDATA%` or `%USERPROFILE%\AppData\Local`
#[cfg(os = "macos")]
pub def cache_dir -> Option[String]
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/Library/Caches")
  else
    None
  end
end

#[cfg(windows)]
pub def cache_dir -> Option[String]
  v = env_non_empty("LOCALAPPDATA")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}\\AppData\\Local")
  else
    None
  end
end

#[cfg(not(any(os = "macos", windows)))]
pub def cache_dir -> Option[String]
  v = env_non_empty("XDG_CACHE_HOME")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/.cache")
  else
    None
  end
end

# User application data directory:
# - Linux/Unix: `$XDG_DATA_HOME` or `$HOME/.local/share`
# - macOS: `$HOME/Library/Application Support`
# - Windows: `%APPDATA%` or `%USERPROFILE%\AppData\Roaming`
#[cfg(os = "macos")]
pub def data_dir -> Option[String]
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/Library/Application Support")
  else
    None
  end
end

#[cfg(windows)]
pub def data_dir -> Option[String]
  v = env_non_empty("APPDATA")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}\\AppData\\Roaming")
  else
    None
  end
end

#[cfg(not(any(os = "macos", windows)))]
pub def data_dir -> Option[String]
  v = env_non_empty("XDG_DATA_HOME")
  return v if v.some?
  h = home_dir
  if h.some?
    Some("#{h.unwrap}/.local/share")
  else
    None
  end
end

pub def exit!(code: Int32)
  trusted(reason: "dm_os_exit terminates the current process with the provided status code") do
    dm_rt.os_rt_exit(code)
  end
end
