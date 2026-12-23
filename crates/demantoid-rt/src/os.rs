//! OS environment, CLI args, process identity, terminal info, and portable errno mapping.

use core::ffi::{c_char, c_int, CStr};
use std::io;
use std::sync::{Mutex, RwLock, RwLockReadGuard};

static ENV_LOCK: RwLock<()> = RwLock::new(());

pub(crate) fn env_read_lock() -> RwLockReadGuard<'static, ()> {
    ENV_LOCK.read().unwrap_or_else(|e| e.into_inner())
}

use crate::string::{
    dm_str_to_rust_string, dm_string_from_bytes, dm_string_from_rust_bytes,
    dm_string_from_rust_str, dm_string_from_static, DmStr, DmString,
};

// ==================== Portable Errno Constants ====================

#[allow(dead_code)]
#[cfg(target_os = "linux")]
pub(crate) mod errnos {
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EINTR: i32 = 4;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const EAGAIN: i32 = 11;
    pub const ENOMEM: i32 = 12;
    pub const EACCES: i32 = 13;
    pub const EEXIST: i32 = 17;
    pub const ENOTDIR: i32 = 20;
    pub const EISDIR: i32 = 21;
    pub const EINVAL: i32 = 22;
    pub const EPIPE: i32 = 32;
    pub const ENAMETOOLONG: i32 = 36;
    pub const ENOSYS: i32 = 38;
    pub const ENOTEMPTY: i32 = 39;
    pub const EAFNOSUPPORT: i32 = 97;
    pub const EADDRINUSE: i32 = 98;
    pub const EADDRNOTAVAIL: i32 = 99;
    pub const ECONNRESET: i32 = 104;
    pub const ETIMEDOUT: i32 = 110;
    pub const ECONNREFUSED: i32 = 111;
    pub const EHOSTUNREACH: i32 = 113;
    pub const ENOTSUP: i32 = 95;
}

#[allow(dead_code)]
#[cfg(any(
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly",
    target_os = "ios"
))]
pub(crate) mod errnos {
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EINTR: i32 = 4;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const EAGAIN: i32 = 35;
    pub const ENOMEM: i32 = 12;
    pub const EACCES: i32 = 13;
    pub const EEXIST: i32 = 17;
    pub const ENOTDIR: i32 = 20;
    pub const EISDIR: i32 = 21;
    pub const EINVAL: i32 = 22;
    pub const EPIPE: i32 = 32;
    pub const ENOTSUP: i32 = 45;
    pub const EAFNOSUPPORT: i32 = 47;
    pub const EADDRINUSE: i32 = 48;
    pub const EADDRNOTAVAIL: i32 = 49;
    pub const ECONNRESET: i32 = 54;
    pub const ETIMEDOUT: i32 = 60;
    pub const ECONNREFUSED: i32 = 61;
    pub const ENAMETOOLONG: i32 = 63;
    pub const EHOSTUNREACH: i32 = 65;
    pub const ENOTEMPTY: i32 = 66;
    pub const ENOSYS: i32 = 78;
}

#[allow(dead_code)]
#[cfg(not(any(
    target_os = "linux",
    target_os = "macos",
    target_os = "freebsd",
    target_os = "openbsd",
    target_os = "netbsd",
    target_os = "dragonfly",
    target_os = "ios"
)))]
pub(crate) mod errnos {
    pub const EPERM: i32 = 1;
    pub const ENOENT: i32 = 2;
    pub const EINTR: i32 = 4;
    pub const EIO: i32 = 5;
    pub const EBADF: i32 = 9;
    pub const EAGAIN: i32 = 11;
    pub const ENOMEM: i32 = 12;
    pub const EACCES: i32 = 13;
    pub const EEXIST: i32 = 17;
    pub const ENOTDIR: i32 = 20;
    pub const EISDIR: i32 = 21;
    pub const EINVAL: i32 = 22;
    pub const EPIPE: i32 = 32;
    pub const ENAMETOOLONG: i32 = 36;
    pub const ENOSYS: i32 = 38;
    pub const ENOTEMPTY: i32 = 39;
    pub const ENOTSUP: i32 = 95;
    pub const EAFNOSUPPORT: i32 = 97;
    pub const EADDRINUSE: i32 = 98;
    pub const EADDRNOTAVAIL: i32 = 99;
    pub const ECONNRESET: i32 = 104;
    pub const ETIMEDOUT: i32 = 110;
    pub const ECONNREFUSED: i32 = 111;
    pub const EHOSTUNREACH: i32 = 113;
}

#[cfg(unix)]
pub(crate) fn last_os_errno() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[cfg(windows)]
pub(crate) fn last_os_errno() -> i32 {
    io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[cfg(unix)]
pub(crate) fn neg_last_errno() -> i32 {
    let e = last_os_errno();
    if e > 0 {
        -e
    } else {
        -1
    }
}

pub(crate) fn io_err_to_neg_errno(e: &io::Error) -> i32 {
    #[cfg(unix)]
    {
        if let Some(code) = e.raw_os_error() {
            if code > 0 {
                return -code;
            }
        }
    }
    let code = match e.kind() {
        io::ErrorKind::NotFound => errnos::ENOENT,
        io::ErrorKind::PermissionDenied => errnos::EACCES,
        io::ErrorKind::AlreadyExists => errnos::EEXIST,
        io::ErrorKind::WouldBlock => errnos::EAGAIN,
        io::ErrorKind::Interrupted => errnos::EINTR,
        io::ErrorKind::BrokenPipe => errnos::EPIPE,
        io::ErrorKind::TimedOut => errnos::ETIMEDOUT,
        io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData => errnos::EINVAL,
        io::ErrorKind::ConnectionRefused => errnos::ECONNREFUSED,
        io::ErrorKind::ConnectionReset | io::ErrorKind::ConnectionAborted => errnos::ECONNRESET,
        io::ErrorKind::AddrInUse => errnos::EADDRINUSE,
        io::ErrorKind::AddrNotAvailable => errnos::EADDRNOTAVAIL,
        io::ErrorKind::Unsupported => errnos::ENOSYS,
        io::ErrorKind::OutOfMemory => errnos::ENOMEM,
        _ => {
            #[cfg(windows)]
            {
                if let Some(raw) = e.raw_os_error() {
                    match raw {
                        2 | 3 => errnos::ENOENT,
                        5 => errnos::EACCES,
                        6 => errnos::EBADF,
                        80 | 183 => errnos::EEXIST,
                        109 | 232 => errnos::EPIPE,
                        145 => errnos::ENOTEMPTY,
                        267 => errnos::ENOTDIR,
                        10035 => errnos::EAGAIN,
                        10048 => errnos::EADDRINUSE,
                        10049 => errnos::EADDRNOTAVAIL,
                        10054 => errnos::ECONNRESET,
                        10060 => errnos::ETIMEDOUT,
                        10061 => errnos::ECONNREFUSED,
                        10065 => errnos::EHOSTUNREACH,
                        _ => errnos::EIO,
                    }
                } else {
                    errnos::EIO
                }
            }
            #[cfg(not(windows))]
            {
                errnos::EIO
            }
        }
    };
    -code
}

#[no_mangle]
pub extern "C" fn dm_sys_errno() -> i32 {
    last_os_errno()
}

#[no_mangle]
pub unsafe extern "C" fn dm_sys_strerror(out: *mut DmString, err: i32) {
    if out.is_null() {
        return;
    }
    let ue = if err < 0 {
        0u32.wrapping_sub(err as u32)
    } else {
        err as u32
    };
    if ue > i32::MAX as u32 {
        *out = dm_string_from_static(c"unknown error".as_ptr(), 13);
        return;
    }
    let code = ue as i32;
    #[cfg(unix)]
    {
        let msg = io::Error::from_raw_os_error(code).to_string();
        // Strip trailing " (os error N)" appended by Rust's Display for io::Error
        let clean = msg.split(" (os error ").next().unwrap_or(&msg);
        *out = dm_string_from_rust_str(clean);
    }
    #[cfg(not(unix))]
    {
        let msg = match code {
            errnos::EPERM => "Operation not permitted",
            errnos::ENOENT => "No such file or directory",
            errnos::EINTR => "Interrupted system call",
            errnos::EIO => "Input/output error",
            errnos::EBADF => "Bad file descriptor",
            errnos::EAGAIN => "Resource temporarily unavailable",
            errnos::ENOMEM => "Cannot allocate memory",
            errnos::EACCES => "Permission denied",
            errnos::EEXIST => "File exists",
            errnos::ENOTDIR => "Not a directory",
            errnos::EISDIR => "Is a directory",
            errnos::EINVAL => "Invalid argument",
            errnos::EPIPE => "Broken pipe",
            errnos::ENAMETOOLONG => "File name too long",
            errnos::ENOSYS | 40 => "Function not implemented",
            errnos::ENOTEMPTY | 41 => "Directory not empty",
            errnos::ENOTSUP => "Operation not supported",
            errnos::EAFNOSUPPORT => "Address family not supported",
            errnos::EADDRINUSE => "Address already in use",
            errnos::EADDRNOTAVAIL => "Cannot assign requested address",
            errnos::ECONNRESET => "Connection reset by peer",
            errnos::ETIMEDOUT => "Connection timed out",
            errnos::ECONNREFUSED => "Connection refused",
            errnos::EHOSTUNREACH => "No route to host",
            _ => {
                let s = io::Error::from_raw_os_error(code).to_string();
                *out = dm_string_from_rust_str(&s);
                return;
            }
        };
        *out = dm_string_from_rust_str(msg);
    }
}

/// Portable errno -> IoErrorKind tag mapping:
///  0=Other, 1=NotFound, 2=PermissionDenied, 3=AlreadyExists, 4=WouldBlock,
///  5=Interrupted, 6=BrokenPipe, 7=TimedOut, 8=InvalidInput, 9=IsADirectory,
/// 10=NotADirectory, 11=DirectoryNotEmpty, 12=UnexpectedEof, 13=ConnectionRefused,
/// 14=ConnectionReset, 15=AddrInUse, 16=Unsupported
#[no_mangle]
pub extern "C" fn dm_os_errno_to_kind(err: i32) -> i32 {
    let ue = if err < 0 {
        0u32.wrapping_sub(err as u32)
    } else {
        err as u32
    };
    if ue > i32::MAX as u32 {
        return 0;
    }
    let e = ue as i32;
    match e {
        errnos::ENOENT => 1,
        errnos::EACCES | errnos::EPERM => 2,
        errnos::EEXIST => 3,
        errnos::EAGAIN => 4,
        errnos::EINTR => 5,
        errnos::EPIPE => 6,
        errnos::ETIMEDOUT => 7,
        errnos::EINVAL => 8,
        errnos::EISDIR => 9,
        errnos::ENOTDIR => 10,
        errnos::ENOTEMPTY => 11,
        errnos::ECONNREFUSED => 13,
        errnos::ECONNRESET => 14,
        errnos::EADDRINUSE => 15,
        errnos::ENOSYS | errnos::ENOTSUP => 16,
        // Extra Windows/WSA raw codes if passed directly
        #[cfg(windows)]
        10035 => 4,
        #[cfg(windows)]
        10060 => 7,
        #[cfg(windows)]
        10061 => 13,
        #[cfg(windows)]
        10054 => 14,
        #[cfg(windows)]
        10048 => 15,
        #[cfg(windows)]
        40 => 16,
        #[cfg(windows)]
        41 => 11,
        _ => 0,
    }
}

// ==================== CLI Args & Env ====================

static ARGS_STORE: Mutex<Option<Vec<Vec<u8>>>> = Mutex::new(None);

#[no_mangle]
pub unsafe extern "C" fn dm_rt_init_args(argc: c_int, argv: *const *const c_char) {
    let mut list = Vec::new();
    if argc > 0 && !argv.is_null() {
        for i in 0..(argc as usize) {
            let p = *argv.add(i);
            if p.is_null() {
                list.push(Vec::new());
            } else {
                list.push(CStr::from_ptr(p).to_bytes().to_vec());
            }
        }
    }
    if let Ok(mut guard) = ARGS_STORE.lock() {
        *guard = Some(list);
    }
}

#[no_mangle]
pub extern "C" fn dm_rt_args_count() -> i64 {
    if let Ok(guard) = ARGS_STORE.lock() {
        if let Some(ref v) = *guard {
            return v.len() as i64;
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_args_get(out: *mut DmString, idx: i64) {
    if out.is_null() {
        return;
    }
    let Ok(i) = usize::try_from(idx) else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
        return;
    };
    if let Ok(guard) = ARGS_STORE.lock() {
        if let Some(ref v) = *guard {
            if let Some(bytes) = v.get(i) {
                *out = dm_string_from_rust_bytes(bytes);
                return;
            }
        }
    }
    *out = dm_string_from_static(c"".as_ptr(), 0);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_env_get(out: *mut DmString, name: *const DmStr) {
    if out.is_null() {
        return;
    }
    let Some(key) = dm_str_to_rust_string(name) else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
        return;
    };
    if key.is_empty() || key.contains('\0') {
        *out = dm_string_from_static(c"".as_ptr(), 0);
        return;
    }
    let _g = env_read_lock();
    match std::env::var_os(&key) {
        Some(val) => {
            let s = val.to_string_lossy();
            *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
        }
        None => {
            *out = dm_string_from_static(c"".as_ptr(), 0);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_env_has(name: *const DmStr) -> bool {
    let Some(key) = dm_str_to_rust_string(name) else {
        return false;
    };
    if key.is_empty() || key.contains('\0') {
        return false;
    }
    let _g = env_read_lock();
    std::env::var_os(&key).is_some()
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_env_set(k: *const DmStr, v: *const DmStr) -> i32 {
    let Some(key) = dm_str_to_rust_string(k) else {
        return -errnos::EINVAL;
    };
    if key.is_empty() || key.contains('\0') || key.contains('=') {
        return -errnos::EINVAL;
    }
    let val = dm_str_to_rust_string(v).unwrap_or_default();
    if val.contains('\0') {
        return -errnos::EINVAL;
    }
    let _g = ENV_LOCK.write().unwrap_or_else(|e| e.into_inner());
    std::env::set_var(&key, &val);
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_env_remove(k: *const DmStr) -> i32 {
    let Some(key) = dm_str_to_rust_string(k) else {
        return -errnos::EINVAL;
    };
    if key.is_empty() || key.contains('\0') || key.contains('=') {
        return -errnos::EINVAL;
    }
    let _g = ENV_LOCK.write().unwrap_or_else(|e| e.into_inner());
    std::env::remove_var(&key);
    0
}

#[no_mangle]
pub extern "C" fn dm_os_env_count() -> i64 {
    let _g = env_read_lock();
    std::env::vars_os().count() as i64
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_env_key_at(out: *mut DmString, idx: i64) {
    if out.is_null() {
        return;
    }
    let Ok(i) = usize::try_from(idx) else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
        return;
    };
    let _g = env_read_lock();
    if let Some((k, _)) = std::env::vars_os().nth(i) {
        let s = k.to_string_lossy();
        *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
    } else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_env_val_at(out: *mut DmString, idx: i64) {
    if out.is_null() {
        return;
    }
    let Ok(i) = usize::try_from(idx) else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
        return;
    };
    let _g = env_read_lock();
    if let Some((_, v)) = std::env::vars_os().nth(i) {
        let s = v.to_string_lossy();
        *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
    } else {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_env_all(
    out_keys: *mut crate::array::DmArray,
    out_vals: *mut crate::array::DmArray,
) -> i32 {
    if out_keys.is_null() || out_vals.is_null() {
        return -errnos::EINVAL;
    }
    let expected = core::mem::size_of::<DmString>();
    if (*out_keys).elem_size == 0 {
        (*out_keys).elem_size = expected;
    } else if (*out_keys).elem_size != expected {
        return -errnos::EINVAL;
    }
    if (*out_vals).elem_size == 0 {
        (*out_vals).elem_size = expected;
    } else if (*out_vals).elem_size != expected {
        return -errnos::EINVAL;
    }
    let _g = env_read_lock();
    for (k, v) in std::env::vars_os() {
        let ks = k.to_string_lossy();
        let vs = v.to_string_lossy();
        let dk = dm_string_from_bytes(ks.as_ptr() as *const c_char, ks.len());
        let dv = dm_string_from_bytes(vs.as_ptr() as *const c_char, vs.len());
        crate::array::dm_array_push(out_keys, &dk as *const DmString as *const core::ffi::c_void);
        crate::array::dm_array_push(out_vals, &dv as *const DmString as *const core::ffi::c_void);
    }
    0
}

// ==================== OS Identity, Paths & Terminal ====================

#[cfg(unix)]
mod unix_os {
    use core::ffi::{c_char, c_int, c_long, c_uint, c_ulong};

    #[repr(C)]
    pub struct Winsize {
        pub ws_row: u16,
        pub ws_col: u16,
        pub ws_xpixel: u16,
        pub ws_ypixel: u16,
    }

    #[cfg(target_os = "linux")]
    pub const SC_PAGESIZE: c_int = 30;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "dragonfly"))]
    pub const SC_PAGESIZE: c_int = 29;
    #[cfg(target_os = "freebsd")]
    pub const SC_PAGESIZE: c_int = 47;
    #[cfg(any(target_os = "openbsd", target_os = "netbsd"))]
    pub const SC_PAGESIZE: c_int = 28;

    #[cfg(target_os = "linux")]
    pub const TIOCGWINSZ: c_ulong = 0x5413;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const TIOCGWINSZ: c_ulong = 0x4008_7468;

    extern "C" {
        pub fn getppid() -> i32;
        pub fn getuid() -> c_uint;
        pub fn getgid() -> c_uint;
        pub fn sysconf(name: c_int) -> c_long;
        pub fn gethostname(name: *mut c_char, len: usize) -> c_int;
        pub fn isatty(fd: c_int) -> c_int;
        pub fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    }
}

#[cfg(windows)]
mod win_os {
    use core::ffi::{c_int, c_void};

    pub const STD_OUTPUT_HANDLE: u32 = 0xFFFF_FFF5u32;

    #[repr(C)]
    pub struct SystemInfo {
        pub w_processor_architecture: u16,
        pub w_reserved: u16,
        pub dw_page_size: u32,
        pub lp_min_app_addr: *mut c_void,
        pub lp_max_app_addr: *mut c_void,
        pub dw_active_processor_mask: usize,
        pub dw_number_of_processors: u32,
        pub dw_processor_type: u32,
        pub dw_allocation_granularity: u32,
        pub w_processor_level: u16,
        pub w_processor_revision: u16,
    }

    #[repr(C)]
    pub struct Coord {
        pub x: i16,
        pub y: i16,
    }

    #[repr(C)]
    pub struct SmallRect {
        pub left: i16,
        pub top: i16,
        pub right: i16,
        pub bottom: i16,
    }

    #[repr(C)]
    pub struct ConsoleScreenBufferInfo {
        pub dw_size: Coord,
        pub dw_cursor_position: Coord,
        pub w_attributes: u16,
        pub sr_window: SmallRect,
        pub dw_maximum_window_size: Coord,
    }

    extern "system" {
        pub fn GetSystemInfo(lp_system_info: *mut SystemInfo);
        pub fn GetStdHandle(n_std_handle: u32) -> *mut c_void;
        pub fn GetConsoleScreenBufferInfo(
            h_console_output: *mut c_void,
            lp_console_screen_buffer_info: *mut ConsoleScreenBufferInfo,
        ) -> i32;
    }

    extern "C" {
        pub fn _isatty(fd: c_int) -> c_int;
    }
}

#[no_mangle]
pub extern "C" fn dm_os_pid() -> i64 {
    std::process::id() as i64
}

#[no_mangle]
pub extern "C" fn dm_os_ppid() -> i64 {
    #[cfg(unix)]
    unsafe {
        unix_os::getppid() as i64
    }
    #[cfg(not(unix))]
    {
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_os_uid() -> i64 {
    #[cfg(unix)]
    unsafe {
        unix_os::getuid() as i64
    }
    #[cfg(not(unix))]
    {
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_os_gid() -> i64 {
    #[cfg(unix)]
    unsafe {
        unix_os::getgid() as i64
    }
    #[cfg(not(unix))]
    {
        0
    }
}

#[no_mangle]
pub extern "C" fn dm_os_page_size() -> i64 {
    #[cfg(unix)]
    unsafe {
        let p = unix_os::sysconf(unix_os::SC_PAGESIZE);
        if p > 0 {
            p as i64
        } else {
            4096
        }
    }
    #[cfg(windows)]
    unsafe {
        let mut info: win_os::SystemInfo = core::mem::zeroed();
        win_os::GetSystemInfo(&mut info);
        if info.dw_page_size > 0 {
            info.dw_page_size as i64
        } else {
            4096
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        4096
    }
}

#[no_mangle]
pub extern "C" fn dm_os_cpu_count() -> i64 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i64)
        .unwrap_or(1)
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_hostname(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    #[cfg(unix)]
    {
        let mut buf = [0u8; 256];
        if unix_os::gethostname(buf.as_mut_ptr() as *mut c_char, buf.len()) == 0 {
            buf[255] = 0;
            let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            *out = dm_string_from_bytes(buf.as_ptr() as *const c_char, len);
        } else {
            *out = dm_string_from_static(c"".as_ptr(), 0);
        }
    }
    #[cfg(windows)]
    {
        if let Ok(name) = std::env::var("COMPUTERNAME") {
            *out = dm_string_from_rust_str(&name);
        } else {
            *out = dm_string_from_static(c"".as_ptr(), 0);
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_cwd(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    match std::env::current_dir() {
        Ok(p) => {
            let s = p.to_string_lossy();
            *out = dm_string_from_bytes(s.as_ptr() as *const c_char, s.len());
        }
        Err(_) => {
            *out = dm_string_from_static(c"".as_ptr(), 0);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_chdir(path: *const DmStr) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    match std::env::set_current_dir(&p) {
        Ok(()) => 0,
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_temp_dir(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    for var in ["TMPDIR", "TEMP", "TMP"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                *out = dm_string_from_rust_str(&v);
                return;
            }
        }
    }
    let fallback = std::env::temp_dir();
    let s = fallback.to_string_lossy();
    if !s.is_empty() {
        *out = dm_string_from_rust_str(&s);
    } else {
        *out = dm_string_from_static(c"/tmp".as_ptr(), 4);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_home_dir(out: *mut DmString) {
    if out.is_null() {
        return;
    }
    for var in ["HOME", "USERPROFILE"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                *out = dm_string_from_rust_str(&v);
                return;
            }
        }
    }
    *out = dm_string_from_static(c"".as_ptr(), 0);
}

#[no_mangle]
pub extern "C" fn dm_os_exit(code: i32) -> ! {
    std::process::exit(code);
}

#[no_mangle]
pub extern "C" fn dm_os_isatty(fd: i32) -> bool {
    #[cfg(unix)]
    unsafe {
        unix_os::isatty(fd as c_int) != 0
    }
    #[cfg(windows)]
    unsafe {
        if fd < 0 || fd >= crate::fd_table::win::FIRST_VIRTUAL_FD {
            return false;
        }
        win_os::_isatty(fd as c_int) != 0
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = fd;
        false
    }
}

#[no_mangle]
pub extern "C" fn dm_os_term_cols() -> i64 {
    #[cfg(unix)]
    unsafe {
        let mut ws: unix_os::Winsize = core::mem::zeroed();
        if unix_os::ioctl(1, unix_os::TIOCGWINSZ, &mut ws) == 0 && ws.ws_col > 0 {
            return ws.ws_col as i64;
        }
        80
    }
    #[cfg(windows)]
    unsafe {
        let h = win_os::GetStdHandle(win_os::STD_OUTPUT_HANDLE);
        if !h.is_null() && h != (-1isize as *mut core::ffi::c_void) {
            let mut info: win_os::ConsoleScreenBufferInfo = core::mem::zeroed();
            if win_os::GetConsoleScreenBufferInfo(h, &mut info) != 0 {
                let cols = (info.sr_window.right - info.sr_window.left + 1) as i64;
                if cols > 0 {
                    return cols;
                }
            }
        }
        80
    }
    #[cfg(not(any(unix, windows)))]
    {
        80
    }
}

#[no_mangle]
pub extern "C" fn dm_os_term_rows() -> i64 {
    #[cfg(unix)]
    unsafe {
        let mut ws: unix_os::Winsize = core::mem::zeroed();
        if unix_os::ioctl(1, unix_os::TIOCGWINSZ, &mut ws) == 0 && ws.ws_row > 0 {
            return ws.ws_row as i64;
        }
        24
    }
    #[cfg(windows)]
    unsafe {
        let h = win_os::GetStdHandle(win_os::STD_OUTPUT_HANDLE);
        if !h.is_null() && h != (-1isize as *mut core::ffi::c_void) {
            let mut info: win_os::ConsoleScreenBufferInfo = core::mem::zeroed();
            if win_os::GetConsoleScreenBufferInfo(h, &mut info) != 0 {
                let rows = (info.sr_window.bottom - info.sr_window.top + 1) as i64;
                if rows > 0 {
                    return rows;
                }
            }
        }
        24
    }
    #[cfg(not(any(unix, windows)))]
    {
        24
    }
}
