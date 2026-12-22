# Demantoid Standard Library — Operating System Info & Process Control

module StdOs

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
  def os_rt_exit(code: Int32) as "dm_os_exit"
  def os_rt_errno -> Int32 as "dm_sys_errno"
end

# ============================================================
# Verified OS Boundary Helpers (Lean 4)
# ============================================================

pub verified total def os_clamp_exit_code(code: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  if code < 0
    0
  else
    if code > 255 then 255 else code end
  end
end

pub verified total def os_clamp_workers(cpus: Int64, max_workers: Int64) -> res: Int64
  requires max_workers >= 1
  ensures  res >= 1 && res <= max_workers

  if cpus <= 1
    1
  else
    if cpus > max_workers then max_workers else cpus end
  end
end

# ============================================================
# Process Identity & System Introspection
# ============================================================

pub def os_pid -> Int64
  trusted(reason: "dm_os_pid invokes read-only POSIX getpid()") do
    dm_rt.os_rt_pid
  end
end

pub def os_ppid -> Int64
  trusted(reason: "dm_os_ppid invokes read-only POSIX getppid()") do
    dm_rt.os_rt_ppid
  end
end

pub def os_uid -> Int64
  trusted(reason: "dm_os_uid invokes read-only POSIX getuid()") do
    dm_rt.os_rt_uid
  end
end

pub def os_gid -> Int64
  trusted(reason: "dm_os_gid invokes read-only POSIX getgid()") do
    dm_rt.os_rt_gid
  end
end

pub def os_page_size -> Int64
  trusted(reason: "dm_os_page_size queries sysconf(_SC_PAGESIZE) with safe fallback") do
    dm_rt.os_rt_page_size
  end
end

pub def os_cpu_count -> Int64
  trusted(reason: "dm_os_cpu_count queries sysconf(_SC_NPROCESSORS_ONLN) with >=1 fallback") do
    dm_rt.os_rt_cpu_count
  end
end

pub def os_hostname -> String
  out = "".to_string
  trusted(reason: "dm_os_hostname writes NUL-safe hostname into owned out String") do
    dm_rt.os_rt_hostname(mut out)
  end
  out
end

pub def os_cwd -> String
  out = "".to_string
  trusted(reason: "dm_os_cwd writes current working directory into owned out String") do
    dm_rt.os_rt_cwd(mut out)
  end
  out
end

pub def os_chdir(path: Str) -> Result[Bool, Int32]
  rc = trusted(reason: "dm_os_chdir invokes POSIX chdir with bounds-checked DmStr path") do
    dm_rt.os_rt_chdir(path)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after failed chdir") do
      dm_rt.os_rt_errno
    end
    Err(err)
  end
end

pub def os_temp_dir -> String
  out = "".to_string
  trusted(reason: "dm_os_temp_dir writes temporary directory path into owned out String") do
    dm_rt.os_rt_temp_dir(mut out)
  end
  out
end

pub def os_home_dir -> String
  out = "".to_string
  trusted(reason: "dm_os_home_dir writes user home directory path into owned out String") do
    dm_rt.os_rt_home_dir(mut out)
  end
  out
end

pub def os_exit(code: Int32)
  trusted(reason: "dm_os_exit terminates the current process with the provided status code") do
    dm_rt.os_rt_exit(code)
  end
end
