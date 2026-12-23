//! Cross-platform subprocess execution (`dm_proc_run`, `dm_proc_spawn`, `dm_proc_wait`,
//! `dm_proc_kill`) using `std::process::Command` with full `env_kv`, pipe, and timeout support.

use core::ffi::c_char;
use core::mem::size_of;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use crate::array::DmArray;
use crate::os::{errnos, io_err_to_neg_errno};
use crate::string::{
    dm_str_to_rust_string, dm_string_as_str, dm_string_from_bytes, dm_string_from_static, DmStr,
    DmString,
};

#[cfg(unix)]
use std::os::unix::io::IntoRawFd;
#[cfg(unix)]
use std::os::unix::process::{CommandExt, ExitStatusExt};

#[cfg(windows)]
use crate::fd_table::win::{self, WinHandle};
#[cfg(windows)]
use std::fs::File;
#[cfg(windows)]
use std::os::windows::io::{FromRawHandle, IntoRawHandle};

#[cfg(unix)]
mod unix_proc {
    use core::ffi::{c_int, c_void};

    pub const SIGPIPE: c_int = 13;
    #[cfg(target_os = "linux")]
    pub const SIG_BLOCK: c_int = 0;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const SIG_BLOCK: c_int = 1;

    extern "C" {
        pub fn kill(pid: i32, sig: c_int) -> c_int;
        pub fn setpgid(pid: i32, pgid: i32) -> c_int;
        pub fn waitpid(pid: i32, status: *mut c_int, options: c_int) -> i32;
        pub fn sigemptyset(set: *mut c_void) -> c_int;
        pub fn sigaddset(set: *mut c_void, signum: c_int) -> c_int;
        pub fn pthread_sigmask(how: c_int, set: *const c_void, oldset: *mut c_void) -> c_int;
    }

    /// Block SIGPIPE on the current helper thread so writing to an already-closed child pipe
    /// returns `EPIPE` cleanly instead of terminating a process whose `main` is Demantoid IR.
    pub fn block_sigpipe_current_thread() {
        unsafe {
            let mut set = [0u64; 16]; // 128 bytes covers Linux/macOS/BSD sigset_t
            let set_ptr = set.as_mut_ptr() as *mut c_void;
            if sigemptyset(set_ptr) == 0 && sigaddset(set_ptr, SIGPIPE) == 0 {
                let _ = pthread_sigmask(SIG_BLOCK, set_ptr, core::ptr::null_mut());
            }
        }
    }
}

static CHILD_TABLE: OnceLock<Mutex<HashMap<i64, Child>>> = OnceLock::new();

fn child_table() -> &'static Mutex<HashMap<i64, Child>> {
    CHILD_TABLE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn exit_status_to_code(st: ExitStatus) -> i32 {
    if let Some(code) = st.code() {
        return code;
    }
    #[cfg(unix)]
    {
        if let Some(sig) = st.signal() {
            return 128 + sig;
        }
    }
    -1
}

unsafe fn extract_string_array(arr: *const DmArray) -> Vec<String> {
    if arr.is_null() || (*arr).data.is_null() || (*arr).len == 0 {
        return Vec::new();
    }
    let a = &*arr;
    let expected = size_of::<DmString>();
    let es = if a.elem_size == 0 {
        expected
    } else if a.elem_size == expected {
        a.elem_size
    } else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if out.try_reserve_exact(a.len).is_err() {
        return Vec::new();
    }
    for i in 0..a.len {
        let s_ptr = a.data.add(i * es) as *const DmString;
        let view = dm_string_as_str(s_ptr);
        out.push(String::from_utf8_lossy(view.as_slice()).into_owned());
    }
    out
}

#[no_mangle]
pub unsafe extern "C" fn dm_proc_run(
    prog: *const DmStr,
    args_strings: *const DmArray,
    cwd: *const DmStr,
    env_kv: *const DmArray,
    stdin_data: *const DmStr,
    timeout_ms: i32,
    out_stdout: *mut DmString,
    out_stderr: *mut DmString,
    out_exit_code: *mut i32,
) -> i32 {
    if !out_stdout.is_null() {
        *out_stdout = dm_string_from_static(c"".as_ptr(), 0);
    }
    if !out_stderr.is_null() {
        *out_stderr = dm_string_from_static(c"".as_ptr(), 0);
    }
    if !out_exit_code.is_null() {
        *out_exit_code = -1;
    }

    let Some(prog_str) = dm_str_to_rust_string(prog) else {
        return -errnos::EINVAL;
    };
    if prog_str.is_empty() {
        return -errnos::EINVAL;
    }

    let args = extract_string_array(args_strings);
    let env_list = extract_string_array(env_kv);
    let cwd_str = dm_str_to_rust_string(cwd).unwrap_or_default();
    let stdin_bytes: Vec<u8> = if !stdin_data.is_null() && (*stdin_data).len > 0 {
        (*stdin_data).as_slice().to_vec()
    } else {
        Vec::new()
    };

    let mut cmd = Command::new(&prog_str);
    cmd.args(&args);
    if !cwd_str.is_empty() {
        cmd.current_dir(&cwd_str);
    }
    for kv in &env_list {
        if let Some((k, v)) = kv.split_once('=') {
            if !k.is_empty() {
                cmd.env(k, v);
            }
        }
    }
    cmd.stdin(if stdin_bytes.is_empty() {
        Stdio::null()
    } else {
        Stdio::piped()
    });
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    // Place the child in its own process group when a timeout is set so timeout kill
    // terminates any grandchild processes holding stdout/stderr open.
    #[cfg(unix)]
    if timeout_ms > 0 {
        cmd.pre_exec(|| {
            let _ = unix_proc::setpgid(0, 0);
            Ok(())
        });
    }

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return io_err_to_neg_errno(&e),
    };

    let stdin_handle = child.stdin.take().map(|mut sin| {
        thread::spawn(move || {
            #[cfg(unix)]
            unix_proc::block_sigpipe_current_thread();
            let _ = sin.write_all(&stdin_bytes);
            drop(sin);
        })
    });

    let stdout_handle = child.stdout.take().map(|mut sout| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = sout.read_to_end(&mut buf);
            buf
        })
    });

    let stderr_handle = child.stderr.take().map(|mut serr| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = serr.read_to_end(&mut buf);
            buf
        })
    });

    let (ret, status_opt) = if timeout_ms > 0 {
        let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
        loop {
            match child.try_wait() {
                Ok(Some(st)) => break (0, Some(st)),
                Ok(None) => {
                    let now = Instant::now();
                    if now >= deadline {
                        #[cfg(unix)]
                        if let Ok(pgid) = i32::try_from(child.id()) {
                            if pgid > 0 {
                                let _ = unix_proc::kill(-pgid, 9);
                            }
                        }
                        let _ = child.kill();
                        let st = child.wait().ok();
                        break (-errnos::ETIMEDOUT, st);
                    }
                    let rem = deadline - now;
                    thread::sleep(rem.min(Duration::from_millis(2)));
                }
                Err(e) => break (io_err_to_neg_errno(&e), None),
            }
        }
    } else {
        match child.wait() {
            Ok(st) => (0, Some(st)),
            Err(e) => (io_err_to_neg_errno(&e), None),
        }
    };

    if let Some(h) = stdin_handle {
        let _ = h.join();
    }
    if let Some(h) = stdout_handle {
        if let Ok(bytes) = h.join() {
            if !out_stdout.is_null() {
                *out_stdout = dm_string_from_bytes(bytes.as_ptr() as *const c_char, bytes.len());
            }
        }
    }
    if let Some(h) = stderr_handle {
        if let Ok(bytes) = h.join() {
            if !out_stderr.is_null() {
                *out_stderr = dm_string_from_bytes(bytes.as_ptr() as *const c_char, bytes.len());
            }
        }
    }
    if let Some(st) = status_opt {
        if !out_exit_code.is_null() {
            *out_exit_code = exit_status_to_code(st);
        }
    }
    ret
}

#[no_mangle]
pub unsafe extern "C" fn dm_proc_spawn_env(
    prog: *const DmStr,
    args_strings: *const DmArray,
    cwd: *const DmStr,
    env_kv: *const DmArray,
    pipe_stdin: i32,
    pipe_stdout: i32,
    pipe_stderr: i32,
    out_pid: *mut i64,
    out_stdin_fd: *mut i32,
    out_stdout_fd: *mut i32,
    out_stderr_fd: *mut i32,
) -> i32 {
    if !out_pid.is_null() {
        *out_pid = -1;
    }
    if !out_stdin_fd.is_null() {
        *out_stdin_fd = -1;
    }
    if !out_stdout_fd.is_null() {
        *out_stdout_fd = -1;
    }
    if !out_stderr_fd.is_null() {
        *out_stderr_fd = -1;
    }

    let Some(prog_str) = dm_str_to_rust_string(prog) else {
        return -errnos::EINVAL;
    };
    if prog_str.is_empty() {
        return -errnos::EINVAL;
    }

    let args = extract_string_array(args_strings);
    let env_list = extract_string_array(env_kv);
    let cwd_str = dm_str_to_rust_string(cwd).unwrap_or_default();

    let mut cmd = Command::new(&prog_str);
    cmd.args(&args);
    if !cwd_str.is_empty() {
        cmd.current_dir(&cwd_str);
    }
    for kv in &env_list {
        if let Some((k, v)) = kv.split_once('=') {
            if !k.is_empty() {
                cmd.env(k, v);
            }
        }
    }
    cmd.stdin(if pipe_stdin != 0 {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });
    cmd.stdout(if pipe_stdout != 0 {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });
    cmd.stderr(if pipe_stderr != 0 {
        Stdio::piped()
    } else {
        Stdio::inherit()
    });

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return io_err_to_neg_errno(&e),
    };

    let pid = child.id() as i64;
    if !out_pid.is_null() {
        *out_pid = pid;
    }

    if let Some(sin) = child.stdin.take() {
        if !out_stdin_fd.is_null() {
            #[cfg(unix)]
            {
                *out_stdin_fd = sin.into_raw_fd();
            }
            #[cfg(windows)]
            {
                let f = File::from_raw_handle(sin.into_raw_handle());
                *out_stdin_fd = win::insert(WinHandle::File(f));
            }
        }
    }
    if let Some(sout) = child.stdout.take() {
        if !out_stdout_fd.is_null() {
            #[cfg(unix)]
            {
                *out_stdout_fd = sout.into_raw_fd();
            }
            #[cfg(windows)]
            {
                let f = File::from_raw_handle(sout.into_raw_handle());
                *out_stdout_fd = win::insert(WinHandle::File(f));
            }
        }
    }
    if let Some(serr) = child.stderr.take() {
        if !out_stderr_fd.is_null() {
            #[cfg(unix)]
            {
                *out_stderr_fd = serr.into_raw_fd();
            }
            #[cfg(windows)]
            {
                let f = File::from_raw_handle(serr.into_raw_handle());
                *out_stderr_fd = win::insert(WinHandle::File(f));
            }
        }
    }

    let mut guard = child_table().lock().unwrap_or_else(|e| e.into_inner());
    guard.insert(pid, child);
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_proc_spawn(
    prog: *const DmStr,
    args_strings: *const DmArray,
    cwd: *const DmStr,
    pipe_stdin: i32,
    pipe_stdout: i32,
    pipe_stderr: i32,
    out_pid: *mut i64,
    out_stdin_fd: *mut i32,
    out_stdout_fd: *mut i32,
    out_stderr_fd: *mut i32,
) -> i32 {
    dm_proc_spawn_env(
        prog,
        args_strings,
        cwd,
        core::ptr::null(),
        pipe_stdin,
        pipe_stdout,
        pipe_stderr,
        out_pid,
        out_stdin_fd,
        out_stdout_fd,
        out_stderr_fd,
    )
}

#[no_mangle]
pub unsafe extern "C" fn dm_proc_wait(
    pid: i64,
    nonblock: i32,
    out_exit_code: *mut i32,
) -> i32 {
    if nonblock != 0 {
        let mut guard = child_table().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.get_mut(&pid) {
            return match child.try_wait() {
                Ok(Some(st)) => {
                    guard.remove(&pid);
                    if !out_exit_code.is_null() {
                        *out_exit_code = exit_status_to_code(st);
                    }
                    1
                }
                Ok(None) => 0,
                Err(e) => io_err_to_neg_errno(&e),
            };
        }
    } else {
        let removed = {
            let mut guard = child_table().lock().unwrap_or_else(|e| e.into_inner());
            guard.remove(&pid)
        };
        if let Some(mut child) = removed {
            return match child.wait() {
                Ok(st) => {
                    if !out_exit_code.is_null() {
                        *out_exit_code = exit_status_to_code(st);
                    }
                    1
                }
                Err(e) => io_err_to_neg_errno(&e),
            };
        }
    }

    // Fallback for PIDs not spawned via `dm_proc_spawn` on Unix.
    #[cfg(unix)]
    {
        let Ok(pid32) = i32::try_from(pid) else {
            return -errnos::EINVAL;
        };
        const WNOHANG: core::ffi::c_int = 1;
        let mut status: core::ffi::c_int = 0;
        let opts = if nonblock != 0 { WNOHANG } else { 0 };
        loop {
            let r = unix_proc::waitpid(pid32, &mut status, opts);
            if r < 0 {
                let err = crate::os::last_os_errno();
                if err == errnos::EINTR {
                    continue;
                }
                return -err.max(1);
            }
            if r == 0 {
                return 0;
            }
            if !out_exit_code.is_null() {
                let low = status & 0x7f;
                if low == 0 {
                    *out_exit_code = (status >> 8) & 0xff;
                } else if low != 0x7f {
                    *out_exit_code = 128 + low;
                } else {
                    *out_exit_code = -1;
                }
            }
            return 1;
        }
    }
    #[cfg(not(unix))]
    {
        -errnos::EINVAL
    }
}

#[no_mangle]
pub extern "C" fn dm_proc_kill(pid: i64, sig: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        let Ok(pid32) = i32::try_from(pid) else {
            return -errnos::EINVAL;
        };
        if unix_proc::kill(pid32, sig as core::ffi::c_int) == 0 {
            0
        } else {
            crate::os::neg_last_errno()
        }
    }
    #[cfg(windows)]
    {
        let _ = sig;
        let mut guard = child_table().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.get_mut(&pid) {
            match child.kill() {
                Ok(()) => 0,
                Err(e) => io_err_to_neg_errno(&e),
            }
        } else {
            -win_extra::ESRCH_OR_EINVAL
        }
    }
}

#[cfg(windows)]
mod win_extra {
    pub const ESRCH_OR_EINVAL: i32 = 3;
}
