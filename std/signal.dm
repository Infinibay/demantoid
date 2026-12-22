# Demantoid Standard Library — POSIX Signal Flag Traps & Signal Control

module StdSignal

# Standard POSIX signal numbers
pub const SIG_HUP: Int64 = 1
pub const SIG_INT: Int64 = 2
pub const SIG_KILL: Int64 = 9
pub const SIG_USR1: Int64 = 10
pub const SIG_USR2: Int64 = 12
pub const SIG_PIPE: Int64 = 13
pub const SIG_TERM: Int64 = 15

extern_spec("dm_rt")
  def sig_rt_install_flag(sig: Int32) -> Int32 as "dm_sig_install_flag"
  def sig_rt_check_flag(sig: Int32) -> Bool as "dm_sig_check_flag"
  def sig_rt_clear_flag(sig: Int32) as "dm_sig_clear_flag"
  def sig_rt_ignore(sig: Int32) -> Int32 as "dm_sig_ignore"
  def sig_rt_send(pid: Int64, sig: Int32) -> Int32 as "dm_sig_send"
  def sig_rt_errno -> Int32 as "dm_sys_errno"
  def sig_rt_pid -> Int64 as "dm_os_pid"
end

# ============================================================
# Verified Signal Number Invariants (Lean 4)
# ============================================================

pub verified total def sig_valid_num?(sig: Int64) -> res: Bool
  ensures res == (sig >= 1 && sig < 64)

  sig >= 1 && sig < 64
end

pub verified total def sig_catchable?(sig: Int64) -> res: Bool
  ensures res == (sig >= 1 && sig < 64 && sig != 9 && sig != 19)

  sig >= 1 && sig < 64 && sig != 9 && sig != 19
end

# ============================================================
# Signal Helpers & Async-Signal-Safe Flag API
# ============================================================

pub def sig_name(sig: Int32) -> Str
  if sig == 1_i32
    "SIGHUP"
  elsif sig == 2_i32
    "SIGINT"
  elsif sig == 9_i32
    "SIGKILL"
  elsif sig == 10_i32
    "SIGUSR1"
  elsif sig == 12_i32
    "SIGUSR2"
  elsif sig == 13_i32
    "SIGPIPE"
  elsif sig == 15_i32
    "SIGTERM"
  else
    "UNKNOWN"
  end
end

# Installs an async-signal-safe atomic flag handler for `sig`.
pub def sig_install_flag(sig: Int32) -> Result[Bool, Int32]
  if !sig_catchable?(sig.to_i64)
    return Err(22_i32)
  end
  rc = trusted(reason: "dm_sig_install_flag installs an async-signal-safe sigaction flag setter") do
    dm_rt.sig_rt_install_flag(sig)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after sigaction failure") do
      dm_rt.sig_rt_errno
    end
    Err(err)
  end
end

pub def sig_check_flag?(sig: Int32) -> Bool
  return false if !sig_valid_num?(sig.to_i64)
  trusted(reason: "dm_sig_check_flag performs an atomic read of the signal flag table") do
    dm_rt.sig_rt_check_flag(sig)
  end
end

pub def sig_clear_flag!(sig: Int32)
  return if !sig_valid_num?(sig.to_i64)
  trusted(reason: "dm_sig_clear_flag atomically clears the signal flag entry") do
    dm_rt.sig_rt_clear_flag(sig)
  end
end

# Checks if the signal flag was raised and clears it if set.
pub def sig_take_flag!(sig: Int32) -> Bool
  if sig_check_flag?(sig)
    sig_clear_flag!(sig)
    true
  else
    false
  end
end

pub def sig_ignore!(sig: Int32) -> Result[Bool, Int32]
  if !sig_catchable?(sig.to_i64)
    return Err(22_i32)
  end
  rc = trusted(reason: "dm_sig_ignore installs SIG_IGN for a validated catchable signal") do
    dm_rt.sig_rt_ignore(sig)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after sig_ignore failure") do
      dm_rt.sig_rt_errno
    end
    Err(err)
  end
end

pub def sig_ignore_pipe! -> Result[Bool, Int32]
  sig_ignore!(13_i32)
end

pub def sig_send(pid: Int64, sig: Int32) -> Result[Bool, Int32]
  if !sig_valid_num?(sig.to_i64)
    return Err(22_i32)
  end
  rc = trusted(reason: "dm_sig_send invokes POSIX kill(pid, sig) with validated signal number") do
    dm_rt.sig_rt_send(pid, sig)
  end
  if rc == 0_i32
    Ok(true)
  else
    err = trusted(reason: "dm_sys_errno reads thread-local errno after kill() failure") do
      dm_rt.sig_rt_errno
    end
    Err(err)
  end
end

pub def sig_raise(sig: Int32) -> Result[Bool, Int32]
  self_pid = trusted(reason: "dm_os_pid returns current process ID for self-signal") do
    dm_rt.sig_rt_pid
  end
  sig_send(self_pid, sig)
end
