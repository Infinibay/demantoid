//! Cross-platform filesystem and file-descriptor operations using `std::fs` and `std::io`.

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
use core::ptr;
use std::fs::{self, Metadata, OpenOptions};
use std::io::{self, Write};
#[cfg(unix)]
use std::fs::File;
#[cfg(windows)]
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::UNIX_EPOCH;

use crate::array::{dm_array_clear, dm_array_push, DmArray};
use crate::alloc::{dme_realloc, AllocHint};
use crate::mem::{dm_checked_add_size, dm_grow_cap, dm_oom_abort};
use crate::os::{errnos, io_err_to_neg_errno};
use crate::string::{
    dm_str_to_rust_string, dm_string_from_bytes, dm_string_from_rust_str, dm_string_from_static,
    DmStr, DmString,
};
use crate::sys::dm_sys_csprng_fill;

#[cfg(unix)]
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
#[cfg(unix)]
use std::os::unix::io::{FromRawFd, IntoRawFd, RawFd};

#[cfg(windows)]
use crate::fd_table::win::{self, WinHandle};

#[cfg(unix)]
mod unix_fs {
    use core::ffi::{c_int, c_void};

    pub const LOCK_SH: c_int = 1;
    pub const LOCK_EX: c_int = 2;
    pub const LOCK_NB: c_int = 4;
    pub const LOCK_UN: c_int = 8;

    #[cfg(all(target_os = "linux", target_pointer_width = "32", target_env = "gnu"))]
    extern "C" {
        pub fn close(fd: c_int) -> c_int;
        pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        #[link_name = "lseek64"]
        pub fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
        pub fn fsync(fd: c_int) -> c_int;
        #[link_name = "ftruncate64"]
        pub fn ftruncate(fd: c_int, length: i64) -> c_int;
        pub fn flock(fd: c_int, operation: c_int) -> c_int;
    }

    #[cfg(not(all(target_os = "linux", target_pointer_width = "32", target_env = "gnu")))]
    extern "C" {
        pub fn close(fd: c_int) -> c_int;
        pub fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
        pub fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
        pub fn lseek(fd: c_int, offset: i64, whence: c_int) -> i64;
        pub fn fsync(fd: c_int) -> c_int;
        pub fn ftruncate(fd: c_int, length: i64) -> c_int;
        pub fn flock(fd: c_int, operation: c_int) -> c_int;
    }
}

#[cfg(windows)]
mod win_flock {
    use core::ffi::c_void;

    pub const LOCKFILE_FAIL_IMMEDIATELY: u32 = 0x0000_0001;
    pub const LOCKFILE_EXCLUSIVE_LOCK: u32 = 0x0000_0002;

    #[repr(C)]
    pub struct Overlapped {
        pub internal: usize,
        pub internal_high: usize,
        pub offset: u32,
        pub offset_high: u32,
        pub h_event: *mut c_void,
    }

    extern "system" {
        pub fn LockFileEx(
            h_file: *mut c_void,
            dw_flags: u32,
            dw_reserved: u32,
            n_number_of_bytes_to_lock_low: u32,
            n_number_of_bytes_to_lock_high: u32,
            lp_overlapped: *mut Overlapped,
        ) -> i32;
        pub fn UnlockFileEx(
            h_file: *mut c_void,
            dw_reserved: u32,
            n_number_of_bytes_to_unlock_low: u32,
            n_number_of_bytes_to_unlock_high: u32,
            lp_overlapped: *mut Overlapped,
        ) -> i32;
    }
}

// ==================== High-level File Helpers ====================

#[no_mangle]
pub unsafe extern "C" fn dm_file_read(path: DmStr) -> DmString {
    let Some(p) = dm_str_to_rust_string(&path) else {
        return dm_string_from_static(c"".as_ptr(), 0);
    };
    match fs::read(&p) {
        Ok(bytes) => dm_string_from_bytes(bytes.as_ptr() as *const c_char, bytes.len()),
        Err(_) => dm_string_from_static(c"".as_ptr(), 0),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_file_write(path: DmStr, content: DmStr) -> c_int {
    let Some(p) = dm_str_to_rust_string(&path) else {
        return 0;
    };
    match fs::write(&p, content.as_slice()) {
        Ok(()) => 1,
        Err(_) => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_file_exists(path: DmStr) -> c_int {
    let Some(p) = dm_str_to_rust_string(&path) else {
        return 0;
    };
    if Path::new(&p).exists() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_read(out: *mut DmString, path: *const DmStr) {
    if !out.is_null() && !path.is_null() {
        *out = dm_file_read(*path);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_write(path: *const DmStr, content: *const DmStr) -> c_int {
    if path.is_null() || content.is_null() {
        return 0;
    }
    dm_file_write(*path, *content)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_exists(path: *const DmStr) -> c_int {
    if path.is_null() {
        return 0;
    }
    dm_file_exists(*path)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_append(path: *const DmStr, content: *const DmStr) -> c_int {
    let Some(p) = dm_str_to_rust_string(path) else {
        return 0;
    };
    let slice = if content.is_null() {
        &[]
    } else {
        (*content).as_slice()
    };
    let res = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&p)
        .and_then(|mut f| {
            if !slice.is_empty() {
                f.write_all(slice)?;
            }
            f.flush()
        });
    if res.is_ok() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_remove(path: *const DmStr) -> c_int {
    let Some(p) = dm_str_to_rust_string(path) else {
        return 0;
    };
    let path_obj = Path::new(&p);
    let is_real_dir = fs::symlink_metadata(path_obj).is_ok_and(|m| m.is_dir());
    let res = if is_real_dir {
        fs::remove_dir(path_obj)
    } else {
        #[cfg(windows)]
        {
            fs::remove_file(path_obj).or_else(|e| {
                // On Windows, directory symlinks must be removed via `remove_dir`.
                if fs::symlink_metadata(path_obj).is_ok_and(|m| m.file_type().is_symlink()) {
                    return fs::remove_dir(path_obj);
                }
                Err(e)
            })
        }
        #[cfg(not(windows))]
        {
            fs::remove_file(path_obj)
        }
    };
    if res.is_ok() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_file_size(path: *const DmStr) -> i64 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -1;
    };
    match fs::metadata(&p) {
        Ok(m) => m.len() as i64,
        Err(_) => -1,
    }
}

// ==================== Low-level FD Operations ====================

#[no_mangle]
pub unsafe extern "C" fn dm_fs_open(path: *const DmStr, flags: i32, mode: i32) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    let rd = (flags & 1) != 0;
    let wr = (flags & 2) != 0;
    let ap = (flags & 4) != 0;
    let creat = (flags & 8) != 0;
    let trunc = (flags & 16) != 0;
    let excl = (flags & 32) != 0;

    let mut opts = OpenOptions::new();
    if rd && (wr || ap) {
        opts.read(true).write(true);
    } else if wr || ap {
        opts.write(true);
    } else {
        opts.read(true);
    }
    if ap {
        opts.append(true);
    }
    if excl && creat {
        opts.create_new(true);
    } else {
        if creat {
            opts.create(true);
        }
        if trunc {
            opts.truncate(true);
        }
    }
    #[cfg(unix)]
    {
        let m = if mode > 0 { mode as u32 } else { 0o644 };
        opts.mode(m);
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
    }

    match opts.open(&p) {
        Ok(file) => {
            #[cfg(unix)]
            {
                file.into_raw_fd()
            }
            #[cfg(windows)]
            {
                win::insert(WinHandle::File(file))
            }
        }
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub extern "C" fn dm_fs_close(fd: i32) -> i32 {
    if fd < 0 {
        return 0;
    }
    #[cfg(unix)]
    unsafe {
        if unix_fs::close(fd as c_int) == 0 {
            0
        } else {
            crate::os::neg_last_errno()
        }
    }
    #[cfg(windows)]
    {
        if fd < win::FIRST_VIRTUAL_FD {
            return 0;
        }
        match win::remove(fd) {
            Some(_handle) => 0, // Dropping File/Socket closes OS handle cleanly
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_read(fd: i32, buf: *mut c_void, len: i64) -> i64 {
    if len <= 0 {
        return 0;
    }
    if buf.is_null() {
        return -(errnos::EINVAL as i64);
    }
    #[cfg(unix)]
    {
        loop {
            let n = unix_fs::read(fd as c_int, buf, len as usize);
            if n < 0 {
                let err = crate::os::last_os_errno();
                if err == errnos::EINTR {
                    continue;
                }
                return -(err.max(1) as i64);
            }
            return n as i64;
        }
    }
    #[cfg(windows)]
    {
        let Ok(want) = usize::try_from(len) else {
            return -(errnos::EINVAL as i64);
        };
        let chunk_len = want.min(65536);
        let mut tmp = [0u8; 4096];
        let mut heap_tmp = if chunk_len > tmp.len() {
            vec![0u8; chunk_len]
        } else {
            Vec::new()
        };
        let dst_slice: &mut [u8] = if chunk_len <= tmp.len() {
            &mut tmp[..chunk_len]
        } else {
            &mut heap_tmp[..chunk_len]
        };
        let res = if fd == 0 {
            Some(io::stdin().read(dst_slice))
        } else {
            win::with_handle(fd, |h| match h {
                WinHandle::File(f) => (&*f).read(dst_slice),
                WinHandle::TcpStream(s) => (&*s).read(dst_slice),
                WinHandle::UdpSocket(u) => u.recv(dst_slice),
                WinHandle::TcpListener(_) => Err(io::Error::from(io::ErrorKind::InvalidInput)),
            })
        };
        match res {
            Some(Ok(n)) => {
                if n > 0 {
                    ptr::copy_nonoverlapping(dst_slice.as_ptr(), buf as *mut u8, n);
                }
                n as i64
            }
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_write(fd: i32, buf: *const c_void, len: i64) -> i64 {
    if len <= 0 {
        return 0;
    }
    if buf.is_null() {
        return -(errnos::EINVAL as i64);
    }
    let Ok(count) = usize::try_from(len) else {
        return -(errnos::EINVAL as i64);
    };
    #[cfg(unix)]
    {
        loop {
            let n = unix_fs::write(fd as c_int, buf, count);
            if n < 0 {
                let err = crate::os::last_os_errno();
                if err == errnos::EINTR {
                    continue;
                }
                return -(err.max(1) as i64);
            }
            return n as i64;
        }
    }
    #[cfg(windows)]
    {
        if count > isize::MAX as usize {
            return -(errnos::EINVAL as i64);
        }
        let slice = core::slice::from_raw_parts(buf as *const u8, count);
        if fd == 1 {
            return match io::stdout().write(slice) {
                Ok(n) => n as i64,
                Err(e) => io_err_to_neg_errno(&e) as i64,
            };
        }
        if fd == 2 {
            return match io::stderr().write(slice) {
                Ok(n) => n as i64,
                Err(e) => io_err_to_neg_errno(&e) as i64,
            };
        }
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => (&*f).write(slice),
            WinHandle::TcpStream(s) => (&*s).write(slice),
            WinHandle::UdpSocket(u) => u.send(slice),
            WinHandle::TcpListener(_) => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(n)) => n as i64,
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_fs_seek(fd: i32, offset: i64, whence: i32) -> i64 {
    #[cfg(unix)]
    unsafe {
        if !(0..=2).contains(&whence) {
            return -(errnos::EINVAL as i64);
        }
        let pos = unix_fs::lseek(fd as c_int, offset, whence as c_int);
        if pos == -1 {
            crate::os::neg_last_errno() as i64
        } else {
            pos
        }
    }
    #[cfg(windows)]
    {
        let seek_from = match whence {
            0 => {
                if offset < 0 {
                    return -(errnos::EINVAL as i64);
                }
                SeekFrom::Start(offset as u64)
            }
            1 => SeekFrom::Current(offset),
            2 => SeekFrom::End(offset),
            _ => return -(errnos::EINVAL as i64),
        };
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => (&*f).seek(seek_from),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(pos)) => pos as i64,
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_fs_flush(fd: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        loop {
            if unix_fs::fsync(fd as c_int) == 0 {
                return 0;
            }
            let err = crate::os::last_os_errno();
            if err == errnos::EINTR {
                continue;
            }
            return -err.max(1);
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => f.sync_all(),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_fs_truncate(fd: i32, size: i64) -> i32 {
    if size < 0 {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    unsafe {
        loop {
            let rc = unix_fs::ftruncate(fd as c_int, size);
            if rc == 0 {
                return 0;
            }
            let err = crate::os::last_os_errno();
            if err == errnos::EINTR {
                continue;
            }
            return -err.max(1);
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => f.set_len(size as u64),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_fs_flock(fd: i32, op: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        let mut lop: c_int = 0;
        if (op & 1) != 0 {
            lop |= unix_fs::LOCK_SH;
        }
        if (op & 2) != 0 {
            lop |= unix_fs::LOCK_EX;
        }
        if (op & 4) != 0 {
            lop |= unix_fs::LOCK_NB;
        }
        if (op & 8) != 0 {
            lop |= unix_fs::LOCK_UN;
        }
        loop {
            let rc = unix_fs::flock(fd as c_int, lop);
            if rc == 0 {
                return 0;
            }
            let err = crate::os::last_os_errno();
            if err == errnos::EINTR {
                continue;
            }
            return -err.max(1);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => {
                let raw = f.as_raw_handle() as *mut c_void;
                let mut ov: win_flock::Overlapped = unsafe { core::mem::zeroed() };
                let ok = if (op & 8) != 0 {
                    unsafe { win_flock::UnlockFileEx(raw, 0, u32::MAX, u32::MAX, &mut ov) }
                } else {
                    let mut flags = 0u32;
                    if (op & 2) != 0 {
                        flags |= win_flock::LOCKFILE_EXCLUSIVE_LOCK;
                    }
                    if (op & 4) != 0 {
                        flags |= win_flock::LOCKFILE_FAIL_IMMEDIATELY;
                    }
                    unsafe { win_flock::LockFileEx(raw, flags, 0, u32::MAX, u32::MAX, &mut ov) }
                };
                if ok != 0 {
                    Ok(())
                } else {
                    Err(io::Error::last_os_error())
                }
            }
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

// ==================== Metadata (stat / fstat) ====================

unsafe fn push_metadata_fields(meta: &Metadata, out_i64: *mut DmArray) {
    if out_i64.is_null() {
        return;
    }
    let ft = meta.file_type();
    let ftype: i64 = if ft.is_file() {
        1
    } else if ft.is_dir() {
        2
    } else if ft.is_symlink() {
        3
    } else {
        4
    };

    let sys_time_ms = |t: io::Result<std::time::SystemTime>| -> i64 {
        match t {
            Ok(st) => match st.duration_since(UNIX_EPOCH) {
                Ok(d) => (d.as_secs() as i64)
                    .saturating_mul(1000)
                    .saturating_add(d.subsec_millis() as i64),
                Err(e) => {
                    let d = e.duration();
                    -((d.as_secs() as i64)
                        .saturating_mul(1000)
                        .saturating_add(d.subsec_millis() as i64))
                }
            },
            Err(_) => 0,
        }
    };

    #[cfg(unix)]
    let (size, mode, mtime_ms, atime_ms, uid, gid, ino) = (
        meta.size() as i64,
        meta.mode() as i64,
        meta.mtime()
            .saturating_mul(1000)
            .saturating_add(meta.mtime_nsec() / 1_000_000),
        meta.atime()
            .saturating_mul(1000)
            .saturating_add(meta.atime_nsec() / 1_000_000),
        meta.uid() as i64,
        meta.gid() as i64,
        meta.ino() as i64,
    );

    #[cfg(not(unix))]
    let (size, mode, mtime_ms, atime_ms, uid, gid, ino) = {
        let ro = meta.permissions().readonly();
        let perm_bits: i64 = if ro { 0o444 } else { 0o666 };
        let type_bits: i64 = match ftype {
            1 => 0o100000,
            2 => 0o040000,
            3 => 0o120000,
            _ => 0,
        };
        (
            meta.len() as i64,
            type_bits | perm_bits,
            sys_time_ms(meta.modified()),
            sys_time_ms(meta.accessed()),
            0i64,
            0i64,
            0i64,
        )
    };
    let _ = sys_time_ms;

    let vals: [i64; 8] = [ftype, size, mode, mtime_ms, atime_ms, uid, gid, ino];
    for v in &vals {
        dm_array_push(out_i64, v as *const i64 as *const c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_stat(
    path: *const DmStr,
    follow_links: i32,
    out_i64: *mut DmArray,
) -> i32 {
    if !out_i64.is_null() {
        if (*out_i64).elem_size == 0 {
            (*out_i64).elem_size = size_of::<i64>();
        } else if (*out_i64).elem_size != size_of::<i64>() {
            return -errnos::EINVAL;
        }
        dm_array_clear(out_i64);
    }
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    let res = if follow_links != 0 {
        fs::metadata(&p)
    } else {
        fs::symlink_metadata(&p)
    };
    match res {
        Ok(meta) => {
            push_metadata_fields(&meta, out_i64);
            0
        }
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_fstat(fd: i32, out_i64: *mut DmArray) -> i32 {
    if !out_i64.is_null() {
        if (*out_i64).elem_size == 0 {
            (*out_i64).elem_size = size_of::<i64>();
        } else if (*out_i64).elem_size != size_of::<i64>() {
            return -errnos::EINVAL;
        }
        dm_array_clear(out_i64);
    }
    if fd < 0 {
        return -errnos::EBADF;
    }
    #[cfg(unix)]
    {
        let file = core::mem::ManuallyDrop::new(File::from_raw_fd(fd as RawFd));
        match file.metadata() {
            Ok(meta) => {
                push_metadata_fields(&meta, out_i64);
                0
            }
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::File(f) => f.metadata(),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(meta)) => {
                push_metadata_fields(&meta, out_i64);
                0
            }
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

// ==================== Directory, Link & Path Operations ====================

#[no_mangle]
pub unsafe extern "C" fn dm_fs_mkdir(path: *const DmStr, mode: i32) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    {
        let mut builder = fs::DirBuilder::new();
        if mode > 0 {
            builder.mode(mode as u32);
        }
        if let Err(e) = builder.create(&p) {
            return io_err_to_neg_errno(&e);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        if let Err(e) = fs::create_dir(&p) {
            return io_err_to_neg_errno(&e);
        }
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_rmdir(path: *const DmStr) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    match fs::remove_dir(&p) {
        Ok(()) => 0,
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_rename(src: *const DmStr, dst: *const DmStr) -> i32 {
    let Some(s) = dm_str_to_rust_string(src) else {
        return -errnos::EINVAL;
    };
    let Some(d) = dm_str_to_rust_string(dst) else {
        return -errnos::EINVAL;
    };
    if s.is_empty() || d.is_empty() {
        return -errnos::EINVAL;
    }
    match fs::rename(&s, &d) {
        Ok(()) => 0,
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_symlink(target: *const DmStr, linkpath: *const DmStr) -> i32 {
    let Some(t) = dm_str_to_rust_string(target) else {
        return -errnos::EINVAL;
    };
    let Some(l) = dm_str_to_rust_string(linkpath) else {
        return -errnos::EINVAL;
    };
    if t.is_empty() || l.is_empty() {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    {
        match std::os::unix::fs::symlink(&t, &l) {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        let res = if Path::new(&t).is_dir() {
            std::os::windows::fs::symlink_dir(&t, &l)
        } else {
            std::os::windows::fs::symlink_file(&t, &l)
        };
        match res {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_readlink(out: *mut DmString, path: *const DmStr) -> i32 {
    if !out.is_null() {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    }
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    match fs::read_link(&p) {
        Ok(target) => {
            if !out.is_null() {
                let s = target.to_string_lossy();
                *out = dm_string_from_rust_str(&s);
            }
            0
        }
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_chmod(path: *const DmStr, mode: i32) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    #[cfg(unix)]
    {
        match fs::set_permissions(&p, fs::Permissions::from_mode(mode as u32)) {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(not(unix))]
    {
        match fs::metadata(&p) {
            Ok(meta) => {
                let mut perms = meta.permissions();
                perms.set_readonly((mode & 0o222) == 0);
                match fs::set_permissions(&p, perms) {
                    Ok(()) => 0,
                    Err(e) => io_err_to_neg_errno(&e),
                }
            }
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_realpath(out: *mut DmString, path: *const DmStr) -> i32 {
    if !out.is_null() {
        *out = dm_string_from_static(c"".as_ptr(), 0);
    }
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    match fs::canonicalize(&p) {
        Ok(resolved) => {
            if !out.is_null() {
                let s = resolved.to_string_lossy();
                *out = dm_string_from_rust_str(&s);
            }
            0
        }
        Err(e) => io_err_to_neg_errno(&e),
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_read_dir(out_strings: *mut DmArray, path: *const DmStr) -> i32 {
    if out_strings.is_null() {
        return -errnos::EINVAL;
    }
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    if (*out_strings).elem_size == 0 {
        (*out_strings).elem_size = size_of::<DmString>();
    } else if (*out_strings).elem_size != size_of::<DmString>() {
        return -errnos::EINVAL;
    }
    let entries = match fs::read_dir(&p) {
        Ok(rd) => rd,
        Err(e) => return io_err_to_neg_errno(&e),
    };
    for ent_res in entries {
        match ent_res {
            Ok(ent) => {
                let name_os = ent.file_name();
                let name_str = name_os.to_string_lossy();
                let dm_s = dm_string_from_rust_str(&name_str);
                dm_array_push(out_strings, &dm_s as *const DmString as *const c_void);
            }
            Err(e) => return io_err_to_neg_errno(&e),
        }
    }
    0
}

// ==================== Portable Temp Files & Dirs ====================

fn random_temp_suffix() -> Result<[u8; 12], i32> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut raw = [0u8; 6];
    let rc = unsafe { dm_sys_csprng_fill(raw.as_mut_ptr() as *mut c_void, raw.len() as i64) };
    if rc != 0 {
        return Err(rc);
    }
    let mut out = [0u8; 12];
    for (i, &b) in raw.iter().enumerate() {
        out[i * 2] = HEX[(b >> 4) as usize];
        out[i * 2 + 1] = HEX[(b & 0x0F) as usize];
    }
    Ok(out)
}

fn temp_prefix_safe(pref: &str) -> bool {
    !pref.contains('/') && !pref.contains('\\') && !pref.contains('\0') && !pref.contains("..")
}

fn temp_dir_path() -> std::path::PathBuf {
    for var in ["TMPDIR", "TEMP", "TMP"] {
        if let Ok(v) = std::env::var(var) {
            if !v.is_empty() {
                return std::path::PathBuf::from(v);
            }
        }
    }
    std::env::temp_dir()
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_mkstemp(out_path: *mut DmString, prefix: *const DmStr) -> i32 {
    if !out_path.is_null() {
        *out_path = dm_string_from_static(c"".as_ptr(), 0);
    }
    let dir = temp_dir_path();
    let pref = dm_str_to_rust_string(prefix).unwrap_or_default();
    if !temp_prefix_safe(&pref) {
        return -errnos::EINVAL;
    }

    for _ in 0..64 {
        let suf = match random_temp_suffix() {
            Ok(s) => s,
            Err(rc) => return rc,
        };
        let suf_str = core::str::from_utf8(&suf).unwrap_or("000000000000");
        let candidate = dir.join(format!("{pref}{suf_str}"));
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        opts.mode(0o600);
        match opts.open(&candidate) {
            Ok(file) => {
                if !out_path.is_null() {
                    let s = candidate.to_string_lossy();
                    *out_path = dm_string_from_rust_str(&s);
                }
                #[cfg(unix)]
                return file.into_raw_fd();
                #[cfg(windows)]
                return win::insert(WinHandle::File(file));
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return io_err_to_neg_errno(&e),
        }
    }
    -errnos::EEXIST
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_mkdtemp(out_path: *mut DmString, prefix: *const DmStr) -> i32 {
    if !out_path.is_null() {
        *out_path = dm_string_from_static(c"".as_ptr(), 0);
    }
    let dir = temp_dir_path();
    let pref = dm_str_to_rust_string(prefix).unwrap_or_default();
    if !temp_prefix_safe(&pref) {
        return -errnos::EINVAL;
    }

    for _ in 0..64 {
        let suf = match random_temp_suffix() {
            Ok(s) => s,
            Err(rc) => return rc,
        };
        let suf_str = core::str::from_utf8(&suf).unwrap_or("000000000000");
        let candidate = dir.join(format!("{pref}{suf_str}"));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        builder.mode(0o700);
        match builder.create(&candidate) {
            Ok(()) => {
                if !out_path.is_null() {
                    let s = candidate.to_string_lossy();
                    *out_path = dm_string_from_rust_str(&s);
                }
                return 0;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return io_err_to_neg_errno(&e),
        }
    }
    -errnos::EEXIST
}

// ==================== Whole-File Byte Array I/O ====================

#[no_mangle]
pub unsafe extern "C" fn dm_fs_read_bytes(out_u8: *mut DmArray, path: *const DmStr) -> i32 {
    if out_u8.is_null() {
        return -errnos::EINVAL;
    }
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    let arr = &mut *out_u8;
    arr.elem_size = 1;
    arr.len = 0;

    let data = match fs::read(&p) {
        Ok(d) => d,
        Err(e) => return io_err_to_neg_errno(&e),
    };
    if !data.is_empty() {
        if data.len() > arr.cap {
            let min_cap = dm_checked_add_size(data.len(), 0, "dm_fs_read_bytes");
            let new_cap = dm_grow_cap(arr.cap, min_cap, data.len(), "dm_fs_read_bytes");
            let nd = dme_realloc(arr.data, new_cap, AllocHint::Growable);
            if nd.is_null() {
                dm_oom_abort("dm_fs_read_bytes");
            }
            arr.data = nd;
            arr.cap = new_cap;
        }
        ptr::copy_nonoverlapping(data.as_ptr(), arr.data, data.len());
        arr.len = data.len();
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn dm_fs_write_bytes(path: *const DmStr, bytes: *const DmStr) -> i32 {
    let Some(p) = dm_str_to_rust_string(path) else {
        return -errnos::EINVAL;
    };
    if p.is_empty() {
        return -errnos::EINVAL;
    }
    let slice = if bytes.is_null() {
        &[]
    } else {
        (*bytes).as_slice()
    };
    match fs::write(&p, slice) {
        Ok(()) => 0,
        Err(e) => io_err_to_neg_errno(&e),
    }
}
