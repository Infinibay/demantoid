//! Kernel IPC (`pipe`, `fcntl`), `mmap`/`munmap`/`mprotect`/`madvise`, multiplatform `poll`
//! (`poll(2)` on Unix without swallowing `EINTR` on pending signal; `WSAPoll` on Windows),
//! Linux `ioctl`/`eventfd`/`memfd_create` with `-ENOSYS` stubs elsewhere, portable signals
//! (no `SA_RESTART`, atomic flags), and **fail-closed** OS CSPRNG (CWE-338 fix).

use core::ffi::{c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
#[cfg(unix)]
use std::time::{Duration, Instant};

use crate::os::errnos;
use crate::time::dm_rt_sleep_ns;

#[cfg(unix)]
use crate::os::{last_os_errno, neg_last_errno};

#[cfg(windows)]
use crate::fd_table::win::{self, WinHandle};
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;

// ==================== Signal Flags (Atomic, TOCTOU-free) ====================

static SIG_FLAGS: [AtomicBool; 64] = [const { AtomicBool::new(false) }; 64];

#[cfg(unix)]
fn any_signal_flag_pending() -> bool {
    for flag in &SIG_FLAGS {
        if flag.load(Ordering::Acquire) {
            return true;
        }
    }
    false
}

extern "C" fn dm_sig_flag_handler(sig: c_int) {
    if (0..64).contains(&sig) {
        SIG_FLAGS[sig as usize].store(true, Ordering::Release);
    }
    // MSVCRT resets signal disposition to SIG_DFL on delivery; re-arm immediately on Windows.
    #[cfg(windows)]
    unsafe {
        let _ = win_sys::signal(sig, dm_sig_flag_handler as *const () as usize);
    }
}

#[cfg(unix)]
mod unix_sys {
    use core::ffi::{c_int, c_long, c_ulong, c_void};

    pub const F_GETFD: c_int = 1;
    pub const F_SETFD: c_int = 2;
    pub const F_GETFL: c_int = 3;
    pub const F_SETFL: c_int = 4;
    pub const FD_CLOEXEC: c_int = 1;

    #[cfg(target_os = "linux")]
    pub const O_NONBLOCK: c_int = 2048;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const O_NONBLOCK: c_int = 4;

    pub const PROT_NONE: c_int = 0;
    pub const PROT_READ: c_int = 1;
    pub const PROT_WRITE: c_int = 2;
    pub const PROT_EXEC: c_int = 4;

    pub const MAP_SHARED: c_int = 1;
    pub const MAP_PRIVATE: c_int = 2;
    #[cfg(target_os = "linux")]
    pub const MAP_ANONYMOUS: c_int = 32;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const MAP_ANONYMOUS: c_int = 0x1000;

    pub const MADV_DONTNEED: c_int = 4;

    pub const POLLIN: i16 = 1;
    pub const POLLOUT: i16 = 4;
    pub const POLLERR: i16 = 8;
    pub const POLLHUP: i16 = 16;
    pub const POLLNVAL: i16 = 32;

    pub const SIG_IGN_PTR: usize = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct PollFd {
        pub fd: c_int,
        pub events: i16,
        pub revents: i16,
    }

    #[cfg(target_os = "linux")]
    #[repr(C)]
    pub struct SigAction {
        pub sa_handler: usize,
        pub sa_mask: [c_ulong; 128 / core::mem::size_of::<c_ulong>()],
        pub sa_flags: c_int,
        pub sa_restorer: usize,
    }

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    #[repr(C)]
    pub struct SigAction {
        pub sa_handler: usize,
        pub sa_mask: u32,
        pub sa_flags: c_int,
    }

    #[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
    #[repr(C)]
    pub struct SigAction {
        pub sa_handler: usize,
        pub sa_flags: c_int,
        pub sa_mask: [u32; 4],
    }

    #[cfg(target_os = "openbsd")]
    #[repr(C)]
    pub struct SigAction {
        pub sa_handler: usize,
        pub sa_mask: u32,
        pub sa_flags: c_int,
    }

    #[cfg(target_os = "netbsd")]
    #[repr(C)]
    pub struct SigAction {
        pub sa_handler: usize,
        pub sa_mask: [u32; 4],
        pub sa_flags: c_int,
    }

    #[cfg(target_os = "linux")]
    pub const O_CLOEXEC: c_int = 0x80000;
    #[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
    pub const O_CLOEXEC: c_int = 0x100000;
    #[cfg(target_os = "openbsd")]
    pub const O_CLOEXEC: c_int = 0x10000;
    #[cfg(target_os = "netbsd")]
    pub const O_CLOEXEC: c_int = 0x0040_0000;

    #[cfg(target_os = "linux")]
    pub type NfdsT = c_ulong;
    #[cfg(not(target_os = "linux"))]
    pub type NfdsT = core::ffi::c_uint;

    #[cfg(target_os = "linux")]
    pub const EFD_SEMAPHORE: c_int = 0x1;
    #[cfg(target_os = "linux")]
    pub const EFD_NONBLOCK: c_int = 0x800;
    #[cfg(target_os = "linux")]
    pub const EFD_CLOEXEC: c_int = 0x80000;

    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    pub const SYS_MEMFD_CREATE: c_long = 319;
    #[cfg(all(target_os = "linux", any(target_arch = "aarch64", target_arch = "riscv64")))]
    pub const SYS_MEMFD_CREATE: c_long = 279;
    #[cfg(all(target_os = "linux", target_arch = "x86"))]
    pub const SYS_MEMFD_CREATE: c_long = 356;

    extern "C" {
        pub fn pipe(fds: *mut c_int) -> c_int;
        #[cfg(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        pub fn pipe2(fds: *mut c_int, flags: c_int) -> c_int;
        pub fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
        #[cfg(all(target_os = "linux", target_pointer_width = "32", target_env = "gnu"))]
        #[link_name = "mmap64"]
        pub fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        #[cfg(not(all(target_os = "linux", target_pointer_width = "32", target_env = "gnu")))]
        pub fn mmap(
            addr: *mut c_void,
            len: usize,
            prot: c_int,
            flags: c_int,
            fd: c_int,
            offset: i64,
        ) -> *mut c_void;
        pub fn munmap(addr: *mut c_void, len: usize) -> c_int;
        pub fn mprotect(addr: *mut c_void, len: usize, prot: c_int) -> c_int;
        pub fn madvise(addr: *mut c_void, len: usize, advice: c_int) -> c_int;
        pub fn poll(fds: *mut PollFd, nfds: NfdsT, timeout: c_int) -> c_int;
        pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        pub fn sigaction(
            signum: c_int,
            act: *const SigAction,
            oldact: *mut SigAction,
        ) -> c_int;
        pub fn kill(pid: i32, sig: c_int) -> c_int;

        #[cfg(target_os = "linux")]
        pub fn eventfd(initval: u32, flags: c_int) -> c_int;
        #[cfg(target_os = "linux")]
        pub fn syscall(num: c_long, ...) -> c_long;
        #[cfg(target_os = "linux")]
        pub fn getrandom(buf: *mut c_void, buflen: usize, flags: u32) -> isize;

        #[cfg(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        pub fn arc4random_buf(buf: *mut c_void, nbytes: usize);
    }

    pub unsafe fn set_cloexec(fd: c_int) {
        let flags = fcntl(fd, F_GETFD, 0);
        if flags >= 0 {
            let _ = fcntl(fd, F_SETFD, flags | FD_CLOEXEC);
        }
    }
}

#[cfg(windows)]
mod win_sys {
    use core::ffi::{c_int, c_void};

    pub const POLLRDNORM: i16 = 0x0100;
    pub const POLLRDBAND: i16 = 0x0200;
    pub const POLLWRNORM: i16 = 0x0010;
    pub const POLLERR: i16 = 0x0001;
    pub const POLLHUP: i16 = 0x0002;
    pub const POLLNVAL: i16 = 0x0004;

    pub const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    pub const CTRL_C_EVENT: u32 = 0;
    pub const CTRL_BREAK_EVENT: u32 = 1;
    pub const CTRL_CLOSE_EVENT: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct WsaPollFd {
        pub fd: usize,
        pub events: i16,
        pub revents: i16,
    }

    #[link(name = "ws2_32")]
    extern "system" {
        pub fn WSAPoll(fdarray: *mut WsaPollFd, fds: u32, timeout: c_int) -> c_int;
    }

    #[link(name = "bcrypt")]
    extern "system" {
        pub fn BCryptGenRandom(
            h_algorithm: *mut c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }

    extern "system" {
        pub fn CreatePipe(
            h_read_pipe: *mut *mut c_void,
            h_write_pipe: *mut *mut c_void,
            lp_pipe_attributes: *mut c_void,
            n_size: u32,
        ) -> i32;
        pub fn SetConsoleCtrlHandler(
            handler_routine: Option<extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }

    extern "C" {
        pub fn signal(sig: c_int, func: usize) -> usize;
        pub fn raise(sig: c_int) -> c_int;
    }

    pub const SIG_IGN_PTR: usize = 1;
    pub const SIG_ERR_PTR: usize = usize::MAX;
}

// ==================== Pipe & Nonblock ====================

#[no_mangle]
pub unsafe extern "C" fn dm_sys_pipe(out_r: *mut i32, out_w: *mut i32) -> i32 {
    #[cfg(unix)]
    {
        let mut fds = [-1 as c_int; 2];
        #[cfg(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        {
            if unix_sys::pipe2(fds.as_mut_ptr(), unix_sys::O_CLOEXEC) != 0 {
                if last_os_errno() == errnos::ENOSYS {
                    if unix_sys::pipe(fds.as_mut_ptr()) != 0 {
                        return neg_last_errno();
                    }
                    unix_sys::set_cloexec(fds[0]);
                    unix_sys::set_cloexec(fds[1]);
                } else {
                    return neg_last_errno();
                }
            }
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        )))]
        {
            if unix_sys::pipe(fds.as_mut_ptr()) != 0 {
                return neg_last_errno();
            }
            unix_sys::set_cloexec(fds[0]);
            unix_sys::set_cloexec(fds[1]);
        }
        if !out_r.is_null() {
            *out_r = fds[0];
        }
        if !out_w.is_null() {
            *out_w = fds[1];
        }
        0
    }
    #[cfg(windows)]
    {
        use std::fs::File;
        use std::os::windows::io::FromRawHandle;
        let mut hr: *mut c_void = ptr::null_mut();
        let mut hw: *mut c_void = ptr::null_mut();
        if win_sys::CreatePipe(&mut hr, &mut hw, ptr::null_mut(), 0) == 0 {
            if !out_r.is_null() {
                *out_r = -1;
            }
            if !out_w.is_null() {
                *out_w = -1;
            }
            return crate::os::io_err_to_neg_errno(&std::io::Error::last_os_error());
        }
        let fr = File::from_raw_handle(hr);
        let fw = File::from_raw_handle(hw);
        let rfd = win::insert(WinHandle::File(fr));
        let wfd = win::insert(WinHandle::File(fw));
        if !out_r.is_null() {
            *out_r = rfd;
        }
        if !out_w.is_null() {
            *out_w = wfd;
        }
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_sys_fcntl_nonblock(fd: i32, enable: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        let flags = unix_sys::fcntl(fd as c_int, unix_sys::F_GETFL, 0);
        if flags < 0 {
            return neg_last_errno();
        }
        let new_flags = if enable != 0 {
            flags | unix_sys::O_NONBLOCK
        } else {
            flags & !unix_sys::O_NONBLOCK
        };
        if unix_sys::fcntl(fd as c_int, unix_sys::F_SETFL, new_flags) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(windows)]
    {
        crate::net::dm_net_set_nonblocking(fd, enable)
    }
}

// ==================== Virtual Memory (mmap / munmap / mprotect / madvise) ====================

#[no_mangle]
pub extern "C" fn dm_sys_mmap(
    len: i64,
    prot: i32,
    flags: i32,
    fd: i32,
    offset: i64,
) -> *mut c_void {
    #[cfg(unix)]
    unsafe {
        if len <= 0 {
            return ptr::null_mut();
        }
        let mut p = unix_sys::PROT_NONE;
        if (prot & 1) != 0 {
            p |= unix_sys::PROT_READ;
        }
        if (prot & 2) != 0 {
            p |= unix_sys::PROT_WRITE;
        }
        if (prot & 4) != 0 {
            p |= unix_sys::PROT_EXEC;
        }
        let mut f = 0;
        if (flags & 1) != 0 {
            f |= unix_sys::MAP_SHARED;
        }
        if (flags & 2) != 0 {
            f |= unix_sys::MAP_PRIVATE;
        }
        if (flags & 4) != 0 {
            f |= unix_sys::MAP_ANONYMOUS;
        }
        let Ok(map_len) = usize::try_from(len) else {
            return ptr::null_mut();
        };
        let use_fd = if (flags & 4) != 0 { -1 } else { fd as c_int };
        let res = unix_sys::mmap(ptr::null_mut(), map_len, p, f, use_fd, offset);
        if res == (-1isize as *mut c_void) {
            ptr::null_mut()
        } else {
            res
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (len, prot, flags, fd, offset);
        ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_munmap(ptr_val: *mut c_void, len: i64) -> i32 {
    #[cfg(unix)]
    {
        if ptr_val.is_null() || len <= 0 {
            return -errnos::EINVAL;
        }
        let Ok(map_len) = usize::try_from(len) else {
            return -errnos::EINVAL;
        };
        if unix_sys::munmap(ptr_val, map_len) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (ptr_val, len);
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_mprotect(ptr_val: *mut c_void, len: i64, prot: i32) -> i32 {
    #[cfg(unix)]
    {
        if ptr_val.is_null() || len <= 0 {
            return -errnos::EINVAL;
        }
        let Ok(map_len) = usize::try_from(len) else {
            return -errnos::EINVAL;
        };
        let mut p = unix_sys::PROT_NONE;
        if (prot & 1) != 0 {
            p |= unix_sys::PROT_READ;
        }
        if (prot & 2) != 0 {
            p |= unix_sys::PROT_WRITE;
        }
        if (prot & 4) != 0 {
            p |= unix_sys::PROT_EXEC;
        }
        if unix_sys::mprotect(ptr_val, map_len, p) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (ptr_val, len, prot);
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_madvise_dontneed(ptr_val: *mut c_void, len: i64) -> i32 {
    #[cfg(unix)]
    {
        if ptr_val.is_null() || len <= 0 {
            return -errnos::EINVAL;
        }
        let Ok(map_len) = usize::try_from(len) else {
            return -errnos::EINVAL;
        };
        if unix_sys::madvise(ptr_val, map_len, unix_sys::MADV_DONTNEED) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (ptr_val, len);
        -errnos::ENOSYS
    }
}

// ==================== Poll (Single & Multi-FD, Signal-Aware EINTR) ====================

#[no_mangle]
pub extern "C" fn dm_sys_poll_fd(fd: i32, events: i32, timeout_ms: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        let mut ev: i16 = 0;
        if (events & 1) != 0 {
            ev |= unix_sys::POLLIN;
        }
        if (events & 2) != 0 {
            ev |= unix_sys::POLLOUT;
        }
        let mut pfd = unix_sys::PollFd {
            fd: fd as c_int,
            events: ev,
            revents: 0,
        };
        let deadline = if timeout_ms > 0 {
            Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
        } else {
            None
        };
        let rc = loop {
            let cur_to = if let Some(dl) = deadline {
                let now = Instant::now();
                if now >= dl {
                    break 0;
                }
                (dl - now).as_millis().max(1).min(i32::MAX as u128) as c_int
            } else {
                timeout_ms as c_int
            };
            let r = unix_sys::poll(&mut pfd, 1, cur_to);
            if r < 0 && last_os_errno() == errnos::EINTR {
                // Do NOT swallow EINTR when an installed signal flag is pending.
                if any_signal_flag_pending() {
                    return -errnos::EINTR;
                }
                continue;
            }
            break r;
        };
        if rc < 0 {
            return neg_last_errno();
        }
        if rc == 0 {
            return 0;
        }
        let mut rev: i32 = 0;
        if (pfd.revents & unix_sys::POLLIN) != 0 {
            rev |= 1;
        }
        if (pfd.revents & unix_sys::POLLOUT) != 0 {
            rev |= 2;
        }
        if (pfd.revents & (unix_sys::POLLERR | unix_sys::POLLNVAL)) != 0 {
            rev |= 4;
        }
        if (pfd.revents & unix_sys::POLLHUP) != 0 {
            rev |= 8;
        }
        rev
    }
    #[cfg(windows)]
    {
        // Keep the Arc<WinHandle> alive across WSAPoll to prevent concurrent close UAF/ABA.
        let Some(handle) = win::get(fd) else {
            return -errnos::EBADF;
        };
        let sock = match &*handle {
            WinHandle::TcpListener(l) => l.as_raw_socket() as usize,
            WinHandle::TcpStream(s) => s.as_raw_socket() as usize,
            WinHandle::UdpSocket(u) => u.as_raw_socket() as usize,
            WinHandle::File(_) => return -errnos::EBADF,
        };
        let mut ev: i16 = 0;
        if (events & 1) != 0 {
            ev |= win_sys::POLLRDNORM;
        }
        if (events & 2) != 0 {
            ev |= win_sys::POLLWRNORM;
        }
        let mut pfd = win_sys::WsaPollFd {
            fd: sock,
            events: ev,
            revents: 0,
        };
        let rc = unsafe { win_sys::WSAPoll(&mut pfd, 1, timeout_ms as c_int) };
        drop(handle);
        if rc < 0 {
            return crate::os::io_err_to_neg_errno(&std::io::Error::last_os_error());
        }
        if rc == 0 {
            return 0;
        }
        let mut rev: i32 = 0;
        if (pfd.revents & (win_sys::POLLRDNORM | win_sys::POLLRDBAND)) != 0 {
            rev |= 1;
        }
        if (pfd.revents & win_sys::POLLWRNORM) != 0 {
            rev |= 2;
        }
        if (pfd.revents & (win_sys::POLLERR | win_sys::POLLNVAL)) != 0 {
            rev |= 4;
        }
        if (pfd.revents & win_sys::POLLHUP) != 0 {
            rev |= 8;
        }
        rev
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_poll_many(
    fds: *const i32,
    events: *const i16,
    revents: *mut i16,
    count: i32,
    timeout_ms: i32,
) -> i32 {
    if count < 0 {
        return -errnos::EINVAL;
    }
    if count == 0 {
        if timeout_ms > 0 {
            dm_rt_sleep_ns((timeout_ms as i64) * 1_000_000);
        }
        return 0;
    }
    if fds.is_null() || events.is_null() || revents.is_null() {
        return -errnos::EINVAL;
    }

    #[cfg(unix)]
    {
        let n = count as usize;
        let mut pfds = Vec::new();
        if pfds.try_reserve_exact(n).is_err() {
            return -errnos::ENOMEM;
        }
        for i in 0..n {
            let mut ev: i16 = 0;
            let in_ev = *events.add(i);
            if (in_ev & 1) != 0 {
                ev |= unix_sys::POLLIN;
            }
            if (in_ev & 4) != 0 {
                ev |= unix_sys::POLLOUT;
            }
            pfds.push(unix_sys::PollFd {
                fd: *fds.add(i) as c_int,
                events: ev,
                revents: 0,
            });
        }
        let deadline = if timeout_ms > 0 {
            Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
        } else {
            None
        };
        let rc = loop {
            let cur_to = if let Some(dl) = deadline {
                let now = Instant::now();
                if now >= dl {
                    break 0;
                }
                (dl - now).as_millis().max(1).min(i32::MAX as u128) as c_int
            } else {
                timeout_ms as c_int
            };
            let r = unix_sys::poll(pfds.as_mut_ptr(), n as unix_sys::NfdsT, cur_to);
            if r < 0 && last_os_errno() == errnos::EINTR {
                if any_signal_flag_pending() {
                    return -errnos::EINTR;
                }
                continue;
            }
            break r;
        };
        if rc < 0 {
            return neg_last_errno();
        }
        for (i, pfd) in pfds.iter().enumerate() {
            let mut re: i16 = 0;
            let r = pfd.revents;
            if (r & unix_sys::POLLIN) != 0 {
                re |= 1;
            }
            if (r & unix_sys::POLLOUT) != 0 {
                re |= 4;
            }
            if (r & unix_sys::POLLERR) != 0 {
                re |= 8;
            }
            if (r & unix_sys::POLLHUP) != 0 {
                re |= 16;
            }
            if (r & unix_sys::POLLNVAL) != 0 {
                re |= 32;
            }
            *revents.add(i) = re;
        }
        rc
    }
    #[cfg(windows)]
    {
        let n = count as usize;
        let mut pfds = Vec::new();
        let mut kept_handles = Vec::new();
        if pfds.try_reserve_exact(n).is_err() || kept_handles.try_reserve_exact(n).is_err() {
            return -errnos::ENOMEM;
        }
        for i in 0..n {
            let fd = *fds.add(i);
            let sock = if let Some(h) = win::get(fd) {
                let s = match &*h {
                    WinHandle::TcpListener(l) => Some(l.as_raw_socket() as usize),
                    WinHandle::TcpStream(s) => Some(s.as_raw_socket() as usize),
                    WinHandle::UdpSocket(u) => Some(u.as_raw_socket() as usize),
                    WinHandle::File(_) => None,
                };
                if s.is_some() {
                    kept_handles.push(h);
                }
                s.unwrap_or(usize::MAX)
            } else {
                usize::MAX
            };
            let in_ev = *events.add(i);
            let mut ev: i16 = 0;
            if (in_ev & 1) != 0 {
                ev |= win_sys::POLLRDNORM;
            }
            if (in_ev & 4) != 0 {
                ev |= win_sys::POLLWRNORM;
            }
            pfds.push(win_sys::WsaPollFd {
                fd: sock,
                events: ev,
                revents: 0,
            });
        }
        let rc = win_sys::WSAPoll(pfds.as_mut_ptr(), n as u32, timeout_ms as c_int);
        drop(kept_handles);
        if rc < 0 {
            return crate::os::io_err_to_neg_errno(&std::io::Error::last_os_error());
        }
        for i in 0..n {
            let mut re: i16 = 0;
            let r = pfds[i].revents;
            if (r & (win_sys::POLLRDNORM | win_sys::POLLRDBAND)) != 0 {
                re |= 1;
            }
            if (r & win_sys::POLLWRNORM) != 0 {
                re |= 4;
            }
            if (r & win_sys::POLLERR) != 0 {
                re |= 8;
            }
            if (r & win_sys::POLLHUP) != 0 {
                re |= 16;
            }
            if (r & win_sys::POLLNVAL) != 0 {
                re |= 32;
            }
            *revents.add(i) = re;
        }
        rc as i32
    }
}

// ==================== ioctl, eventfd, memfd_create ====================

#[no_mangle]
pub unsafe extern "C" fn dm_sys_ioctl_ptr(fd: i32, request: u64, arg: *mut c_void) -> i32 {
    #[cfg(unix)]
    {
        if fd < 0 {
            return -errnos::EBADF;
        }
        let rc = unix_sys::ioctl(fd as c_int, request as core::ffi::c_ulong, arg);
        if rc < 0 {
            neg_last_errno()
        } else {
            rc as i32
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (fd, request, arg);
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_ioctl_val(fd: i32, request: u64, arg: u64) -> i32 {
    #[cfg(unix)]
    {
        if fd < 0 {
            return -errnos::EBADF;
        }
        let rc = unix_sys::ioctl(
            fd as c_int,
            request as core::ffi::c_ulong,
            arg as core::ffi::c_ulong,
        );
        if rc < 0 {
            neg_last_errno()
        } else {
            rc as i32
        }
    }
    #[cfg(not(unix))]
    {
        let _ = (fd, request, arg);
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub extern "C" fn dm_sys_eventfd(initval: u32, flags: i32) -> i32 {
    #[cfg(target_os = "linux")]
    unsafe {
        let mut native_flags: c_int = 0;
        if (flags & 1) != 0 {
            native_flags |= unix_sys::EFD_CLOEXEC;
        }
        if (flags & 2) != 0 {
            native_flags |= unix_sys::EFD_NONBLOCK;
        }
        if (flags & 4) != 0 {
            native_flags |= unix_sys::EFD_SEMAPHORE;
        }
        let fd = unix_sys::eventfd(initval, native_flags);
        if fd < 0 {
            neg_last_errno()
        } else {
            fd as i32
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (initval, flags);
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_memfd_create(name: *const c_char, flags: u32) -> i32 {
    #[cfg(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "riscv64",
            target_arch = "x86"
        )
    ))]
    {
        let mut native_flags: u32 = 0;
        if (flags & 1) != 0 {
            native_flags |= 0x0001; // MFD_CLOEXEC
        }
        if (flags & 2) != 0 {
            native_flags |= 0x0002; // MFD_ALLOW_SEALING
        }
        let nm = if name.is_null() {
            c"dm_memfd".as_ptr()
        } else {
            name
        };
        let fd = unix_sys::syscall(unix_sys::SYS_MEMFD_CREATE, nm, native_flags);
        if fd < 0 {
            neg_last_errno()
        } else {
            fd as i32
        }
    }
    #[cfg(not(all(
        target_os = "linux",
        any(
            target_arch = "x86_64",
            target_arch = "aarch64",
            target_arch = "riscv64",
            target_arch = "x86"
        )
    )))]
    {
        let _ = (name, flags);
        -errnos::ENOSYS
    }
}

// ==================== Portable Signals (No SA_RESTART) ====================

#[cfg(windows)]
extern "system" fn win_ctrl_handler(ctrl_type: u32) -> i32 {
    match ctrl_type {
        win_sys::CTRL_C_EVENT | win_sys::CTRL_BREAK_EVENT => {
            SIG_FLAGS[2].store(true, Ordering::Release); // SIGINT
            1
        }
        win_sys::CTRL_CLOSE_EVENT => {
            SIG_FLAGS[15].store(true, Ordering::Release); // SIGTERM
            1
        }
        _ => 0,
    }
}

#[cfg(windows)]
static WIN_CTRL_INSTALLED: AtomicBool = AtomicBool::new(false);

#[no_mangle]
pub extern "C" fn dm_sig_install_flag(sig: i32) -> i32 {
    if sig <= 0 || sig >= 64 {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    unsafe {
        let mut sa: unix_sys::SigAction = core::mem::zeroed();
        sa.sa_handler = dm_sig_flag_handler as *const () as usize;
        // Explicitly sa_flags = 0 (NO SA_RESTART) so blocking syscalls wake cleanly on signal!
        sa.sa_flags = 0;
        if unix_sys::sigaction(sig as c_int, &sa, ptr::null_mut()) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(windows)]
    unsafe {
        if (sig == 2 || sig == 15)
            && !WIN_CTRL_INSTALLED.swap(true, Ordering::AcqRel)
        {
            let _ = win_sys::SetConsoleCtrlHandler(Some(win_ctrl_handler), 1);
        }
        let prev = win_sys::signal(sig as c_int, dm_sig_flag_handler as *const () as usize);
        if prev == win_sys::SIG_ERR_PTR {
            -errnos::EINVAL
        } else {
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_sig_check_flag(sig: i32) -> bool {
    if sig <= 0 || sig >= 64 {
        return false;
    }
    SIG_FLAGS[sig as usize].load(Ordering::Acquire)
}

#[no_mangle]
pub extern "C" fn dm_sig_clear_flag(sig: i32) {
    if sig <= 0 || sig >= 64 {
        return;
    }
    SIG_FLAGS[sig as usize].store(false, Ordering::Release);
}

/// Atomic check-and-clear without TOCTOU window.
#[no_mangle]
pub extern "C" fn dm_sig_take_flag(sig: i32) -> bool {
    if sig <= 0 || sig >= 64 {
        return false;
    }
    SIG_FLAGS[sig as usize].swap(false, Ordering::AcqRel)
}

#[no_mangle]
pub extern "C" fn dm_sig_ignore(sig: i32) -> i32 {
    if sig <= 0 || sig >= 64 {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    unsafe {
        let mut sa: unix_sys::SigAction = core::mem::zeroed();
        sa.sa_handler = unix_sys::SIG_IGN_PTR;
        sa.sa_flags = 0;
        if unix_sys::sigaction(sig as c_int, &sa, ptr::null_mut()) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(windows)]
    unsafe {
        let prev = win_sys::signal(sig as c_int, win_sys::SIG_IGN_PTR);
        if prev == win_sys::SIG_ERR_PTR {
            -errnos::EINVAL
        } else {
            0
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_sig_send(pid: i64, sig: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        let Ok(pid32) = i32::try_from(pid) else {
            return -errnos::EINVAL;
        };
        if unix_sys::kill(pid32, sig as c_int) == 0 {
            0
        } else {
            neg_last_errno()
        }
    }
    #[cfg(windows)]
    unsafe {
        if pid == std::process::id() as i64 {
            if win_sys::raise(sig as c_int) == 0 {
                0
            } else {
                -errnos::EINVAL
            }
        } else {
            crate::proc::dm_proc_kill(pid, sig)
        }
    }
}

// ==================== Fail-Closed OS CSPRNG (CWE-338 Fix) ====================

#[no_mangle]
pub unsafe extern "C" fn dm_sys_csprng_fill(buf: *mut c_void, len: i64) -> i32 {
    if len <= 0 {
        return 0;
    }
    if buf.is_null() {
        return -errnos::EINVAL;
    }
    let Ok(total_len) = usize::try_from(len) else {
        return -errnos::EINVAL;
    };
    if total_len > isize::MAX as usize {
        return -errnos::EINVAL;
    }
    let raw_ptr = buf as *mut u8;

    #[cfg(target_os = "linux")]
    {
        let mut off = 0usize;
        let mut use_urandom = false;
        while off < total_len {
            let n = unix_sys::getrandom(
                raw_ptr.add(off) as *mut c_void,
                total_len - off,
                0,
            );
            if n > 0 {
                off += n as usize;
            } else if n < 0 {
                let err = last_os_errno();
                if err == errnos::EINTR {
                    continue;
                } else if err == errnos::ENOSYS {
                    use_urandom = true;
                    break;
                } else {
                    return -err.max(1);
                }
            } else {
                return -errnos::EIO;
            }
        }
        if !use_urandom {
            return 0;
        }
        // Fallback to /dev/urandom only if getrandom(2) returned ENOSYS on an ancient kernel.
        // Read into an initialized stack bounce buffer so uninitialized caller memory never forms &mut [u8].
        use std::io::Read;
        let mut file = match std::fs::File::open("/dev/urandom") {
            Ok(f) => f,
            Err(e) => return crate::os::io_err_to_neg_errno(&e),
        };
        let mut chunk = [0u8; 4096];
        while off < total_len {
            let want = (total_len - off).min(chunk.len());
            if let Err(e) = file.read_exact(&mut chunk[..want]) {
                return crate::os::io_err_to_neg_errno(&e);
            }
            ptr::copy_nonoverlapping(chunk.as_ptr(), raw_ptr.add(off), want);
            off += want;
        }
        0
    }

    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    {
        unix_sys::arc4random_buf(raw_ptr as *mut c_void, total_len);
        0
    }

    #[cfg(all(
        unix,
        not(any(
            target_os = "linux",
            target_os = "macos",
            target_os = "ios",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))
    ))]
    {
        use std::io::Read;
        let mut file = match std::fs::File::open("/dev/urandom") {
            Ok(f) => f,
            Err(e) => return crate::os::io_err_to_neg_errno(&e),
        };
        let mut chunk = [0u8; 4096];
        let mut off = 0usize;
        while off < total_len {
            let want = (total_len - off).min(chunk.len());
            if let Err(e) = file.read_exact(&mut chunk[..want]) {
                return crate::os::io_err_to_neg_errno(&e);
            }
            ptr::copy_nonoverlapping(chunk.as_ptr(), raw_ptr.add(off), want);
            off += want;
        }
        0
    }

    #[cfg(windows)]
    {
        let mut off = 0usize;
        while off < total_len {
            let chunk = (total_len - off).min(u32::MAX as usize) as u32;
            let status = win_sys::BCryptGenRandom(
                ptr::null_mut(),
                raw_ptr.add(off),
                chunk,
                win_sys::BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            );
            if status < 0 {
                return -errnos::EIO;
            }
            off += chunk as usize;
        }
        0
    }
}

/// Fail-closed 64-bit CSPRNG draw: NEVER silently returns 0 on entropy failure!
#[no_mangle]
pub extern "C" fn dm_sys_csprng_u64() -> u64 {
    let mut val: u64 = 0;
    let rc = unsafe {
        dm_sys_csprng_fill(
            &mut val as *mut u64 as *mut c_void,
            core::mem::size_of::<u64>() as i64,
        )
    };
    if rc != 0 {
        eprintln!("demantoid: fatal OS CSPRNG failure (rc={rc}); aborting fail-closed");
        std::process::abort();
    }
    val
}
