//! Process-level isolation runtime (`sandbox: :process`) for untrusted C libraries.
//!
//! Executes a C worker callback in a forked child process with resource limits
//! (`RLIMIT_AS`, `RLIMIT_CPU`), wall-clock timeout (`poll` + `SIGKILL`), and copy-on-verify
//! output transfer over an OS pipe (no DME pointers cross back from the child).

use core::ffi::c_void;

pub const DM_SANDBOX_OK: i32 = 0;
pub const DM_SANDBOX_CRASHED: i32 = 1;
pub const DM_SANDBOX_TIMEOUT: i32 = 2;
pub const DM_SANDBOX_SPAWN_ERR: i32 = 3;

/// Worker callback signature invoked inside the isolated child process.
///
/// The worker reads `in_ptr[..in_len]`, writes up to `out_cap` bytes to `out_ptr`,
/// stores the written byte count into `*out_len`, and returns a worker status code.
pub type DmSandboxWorkerFn = unsafe extern "C" fn(
    in_ptr: *const u8,
    in_len: usize,
    out_ptr: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
) -> i32;

/// Executes `worker` inside an isolated child process on Unix/Linux.
///
/// Returns:
/// - `DM_SANDBOX_OK (0)`: child exited cleanly; output copied into `out_buf[..*out_len]`
///   and worker return code written to `*worker_rc_out`.
/// - `DM_SANDBOX_CRASHED (1)`: child crashed (e.g. `SIGSEGV`, `SIGABRT`, `SIGILL`) or exited abnormally.
/// - `DM_SANDBOX_TIMEOUT (2)`: child exceeded `timeout_ms` and was terminated with `SIGKILL`.
/// - `DM_SANDBOX_SPAWN_ERR (3)`: pipe/fork failed or unsupported platform.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_sandbox_run_process(
    worker: DmSandboxWorkerFn,
    in_ptr: *const u8,
    in_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
    timeout_ms: u32,
    mem_limit_mb: u32,
    cpu_limit_secs: u32,
    worker_rc_out: *mut i32,
) -> i32 {
    if !out_len.is_null() {
        *out_len = 0;
    }
    if !worker_rc_out.is_null() {
        *worker_rc_out = 0;
    }
    #[cfg(unix)]
    {
        unix_imp::run_process(
            worker,
            in_ptr,
            in_len,
            out_buf,
            out_cap,
            out_len,
            timeout_ms,
            mem_limit_mb,
            cpu_limit_secs,
            worker_rc_out,
        )
    }
    #[cfg(not(unix))]
    {
        let _ = (
            worker,
            in_ptr,
            in_len,
            out_buf,
            out_cap,
            timeout_ms,
            mem_limit_mb,
            cpu_limit_secs,
        );
        DM_SANDBOX_SPAWN_ERR
    }
}

/// Convenience helper for C/Demantoid callers passing a raw function pointer (`*const c_void`).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_sandbox_run_process_raw(
    worker_ptr: *const c_void,
    in_ptr: *const u8,
    in_len: usize,
    out_buf: *mut u8,
    out_cap: usize,
    out_len: *mut usize,
    timeout_ms: u32,
    mem_limit_mb: u32,
    cpu_limit_secs: u32,
    worker_rc_out: *mut i32,
) -> i32 {
    if worker_ptr.is_null() {
        return DM_SANDBOX_SPAWN_ERR;
    }
    // SAFETY: Caller guarantees `worker_ptr` has the exact `DmSandboxWorkerFn` C-ABI signature.
    let worker: DmSandboxWorkerFn = core::mem::transmute(worker_ptr);
    dm_rt_sandbox_run_process(
        worker,
        in_ptr,
        in_len,
        out_buf,
        out_cap,
        out_len,
        timeout_ms,
        mem_limit_mb,
        cpu_limit_secs,
        worker_rc_out,
    )
}

#[cfg(unix)]
mod unix_imp {
    use core::ffi::{c_int, c_short, c_void};
    use core::mem::size_of;
    use core::ptr;
    use std::time::{Duration, Instant};

    use super::{
        DmSandboxWorkerFn, DM_SANDBOX_CRASHED, DM_SANDBOX_OK, DM_SANDBOX_SPAWN_ERR,
        DM_SANDBOX_TIMEOUT,
    };

    const POLLIN: c_short = 0x0001;
    const SIGKILL: c_int = 9;

    #[cfg(target_os = "linux")]
    const RLIMIT_CPU: c_int = 0;
    #[cfg(target_os = "linux")]
    const RLIMIT_AS: c_int = 9;

    #[cfg(target_os = "macos")]
    const RLIMIT_CPU: c_int = 0;
    #[cfg(target_os = "macos")]
    const RLIMIT_AS: c_int = 5;

    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    const RLIMIT_CPU: c_int = 0;
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    const RLIMIT_AS: c_int = 9;

    #[repr(C)]
    struct RLimit {
        rlim_cur: u64,
        rlim_max: u64,
    }

    #[repr(C)]
    struct PollFd {
        fd: c_int,
        events: c_short,
        revents: c_short,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PipeHeader {
        worker_rc: i32,
        _pad: u32,
        payload_len: usize,
    }

    #[allow(clashing_extern_declarations)]
    extern "C" {
        fn pipe(fds: *mut c_int) -> c_int;
        fn fork() -> c_int;
        fn close(fd: c_int) -> c_int;
        fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        fn poll(fds: *mut PollFd, nfds: u64, timeout: c_int) -> c_int;
        fn kill(pid: c_int, sig: c_int) -> c_int;
        fn waitpid(pid: c_int, status: *mut c_int, options: c_int) -> c_int;
        fn setrlimit(resource: c_int, rlim: *const RLimit) -> c_int;
        fn _exit(status: c_int) -> !;
    }

    unsafe fn write_all(fd: c_int, mut ptr: *const u8, mut rem: usize) -> bool {
        while rem > 0 {
            let n = write(fd, ptr as *const c_void, rem);
            if n <= 0 {
                return false;
            }
            ptr = ptr.add(n as usize);
            rem -= n as usize;
        }
        true
    }

    /// Reads bytes into `dst[..max_len]` until EOF or `max_len`, honoring optional `deadline`.
    /// Returns `Ok(bytes_read)` or `Err(())` on timeout.
    unsafe fn read_with_deadline(
        fd: c_int,
        dst: *mut u8,
        max_len: usize,
        deadline: Option<Instant>,
    ) -> Result<usize, ()> {
        let mut total = 0usize;
        while total < max_len {
            let timeout_arg: c_int = match deadline {
                None => -1,
                Some(dl) => {
                    let now = Instant::now();
                    if now >= dl {
                        return Err(());
                    }
                    let rem_ms = dl.duration_since(now).as_millis();
                    rem_ms.min(i32::MAX as u128).max(1) as c_int
                }
            };
            let mut pfd = PollFd {
                fd,
                events: POLLIN,
                revents: 0,
            };
            let prc = poll(&mut pfd, 1, timeout_arg);
            if prc == 0 {
                return Err(());
            }
            if prc < 0 {
                // Retry on EINTR
                continue;
            }
            let n = read(fd, dst.add(total) as *mut c_void, max_len - total);
            if n == 0 {
                break;
            }
            if n < 0 {
                continue;
            }
            total += n as usize;
        }
        Ok(total)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn run_process(
        worker: DmSandboxWorkerFn,
        in_ptr: *const u8,
        in_len: usize,
        out_buf: *mut u8,
        out_cap: usize,
        out_len: *mut usize,
        timeout_ms: u32,
        mem_limit_mb: u32,
        cpu_limit_secs: u32,
        worker_rc_out: *mut i32,
    ) -> i32 {
        let mut fds: [c_int; 2] = [-1, -1];
        if pipe(fds.as_mut_ptr()) != 0 {
            return DM_SANDBOX_SPAWN_ERR;
        }
        let read_fd = fds[0];
        let write_fd = fds[1];

        let pid = fork();
        if pid < 0 {
            close(read_fd);
            close(write_fd);
            return DM_SANDBOX_SPAWN_ERR;
        }

        if pid == 0 {
            // ==================== Child Process ====================
            close(read_fd);

            // Allocate child-private output buffer BEFORE enforcing `RLIMIT_AS` so the sandbox
            // transport buffer itself is not starved when parent already has large virtual mappings.
            let mut stack_buf = [0u8; 4096];
            let (child_out, eff_cap) = if out_cap == 0 {
                (ptr::null_mut(), 0usize)
            } else if out_cap <= stack_buf.len() {
                (stack_buf.as_mut_ptr(), out_cap)
            } else {
                let p = crate::alloc::os_vm::os_alloc_aligned_rw(out_cap, 4096);
                if p.is_null() {
                    (ptr::null_mut(), 0usize)
                } else {
                    (p, out_cap)
                }
            };

            if cpu_limit_secs > 0 {
                let lim = RLimit {
                    rlim_cur: cpu_limit_secs as u64,
                    rlim_max: cpu_limit_secs as u64,
                };
                let _ = setrlimit(RLIMIT_CPU, &lim);
            }
            if mem_limit_mb > 0 {
                let bytes = (mem_limit_mb as u64).saturating_mul(1024 * 1024);
                let lim = RLimit {
                    rlim_cur: bytes,
                    rlim_max: bytes,
                };
                let _ = setrlimit(RLIMIT_AS, &lim);
            }

            let mut child_len: usize = 0;

            let rc = worker(in_ptr, in_len, child_out, eff_cap, &mut child_len);
            let final_len = child_len.min(eff_cap);
            let hdr = PipeHeader {
                worker_rc: rc,
                _pad: 0,
                payload_len: final_len,
            };
            let _ = write_all(
                write_fd,
                &hdr as *const PipeHeader as *const u8,
                size_of::<PipeHeader>(),
            );
            if final_len > 0 && !child_out.is_null() {
                let _ = write_all(write_fd, child_out, final_len);
            }
            close(write_fd);
            _exit(0);
        }

        // ==================== Parent Process ====================
        close(write_fd);
        let deadline = if timeout_ms > 0 {
            Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
        } else {
            None
        };

        let mut hdr_bytes = [0u8; size_of::<PipeHeader>()];
        let hdr_read = match read_with_deadline(
            read_fd,
            hdr_bytes.as_mut_ptr(),
            size_of::<PipeHeader>(),
            deadline,
        ) {
            Ok(n) => n,
            Err(()) => {
                let _ = kill(pid, SIGKILL);
                let mut st: c_int = 0;
                let _ = waitpid(pid, &mut st, 0);
                close(read_fd);
                return DM_SANDBOX_TIMEOUT;
            }
        };

        if hdr_read < size_of::<PipeHeader>() {
            close(read_fd);
            let mut st: c_int = 0;
            let _ = waitpid(pid, &mut st, 0);
            return DM_SANDBOX_CRASHED;
        }

        let hdr: PipeHeader = ptr::read_unaligned(hdr_bytes.as_ptr() as *const PipeHeader);
        let copy_len = hdr.payload_len.min(out_cap);

        if copy_len > 0 && !out_buf.is_null() {
            match read_with_deadline(read_fd, out_buf, copy_len, deadline) {
                Ok(n) if n == copy_len => {}
                Ok(_) => {
                    close(read_fd);
                    let mut st: c_int = 0;
                    let _ = waitpid(pid, &mut st, 0);
                    return DM_SANDBOX_CRASHED;
                }
                Err(()) => {
                    let _ = kill(pid, SIGKILL);
                    let mut st: c_int = 0;
                    let _ = waitpid(pid, &mut st, 0);
                    close(read_fd);
                    return DM_SANDBOX_TIMEOUT;
                }
            }
        }

        close(read_fd);
        let mut status: c_int = 0;
        let _ = waitpid(pid, &mut status, 0);

        // POSIX wait status macros: WIFEXITED(s) == ((s & 0x7f) == 0), WEXITSTATUS(s) == ((s >> 8) & 0xff)
        let exited_cleanly = (status & 0x7f) == 0 && ((status >> 8) & 0xff) == 0;
        if !exited_cleanly {
            return DM_SANDBOX_CRASHED;
        }

        if !out_len.is_null() {
            *out_len = copy_len;
        }
        if !worker_rc_out.is_null() {
            *worker_rc_out = hdr.worker_rc;
        }
        DM_SANDBOX_OK
    }
}
