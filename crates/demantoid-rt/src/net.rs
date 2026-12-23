//! Cross-platform networking & DNS using `std::net` (and `std::os::unix::net` on Unix).

use core::ffi::{c_char, c_int, c_void};
use core::mem::size_of;
#[cfg(unix)]
use core::mem::ManuallyDrop;
use std::io;
#[cfg(windows)]
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

use crate::array::{dm_array_push, DmArray};
use crate::os::{errnos, io_err_to_neg_errno};
use crate::string::{
    dm_str_eq, dm_str_to_rust_string, dm_string_as_str, dm_string_from_bytes,
    dm_string_from_rust_str, dm_string_from_static, DmStr, DmString,
};

#[cfg(unix)]
use std::os::unix::fs::FileTypeExt;
#[cfg(unix)]
use std::os::unix::io::{AsRawFd, FromRawFd, IntoRawFd, RawFd};
#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};

#[cfg(windows)]
use crate::fd_table::win::{self, WinHandle};
#[cfg(windows)]
use std::os::windows::io::AsRawSocket;

#[cfg(unix)]
mod unix_sock {
    use core::ffi::{c_int, c_void};

    #[cfg(target_os = "linux")]
    pub const SOL_SOCKET: c_int = 1;
    #[cfg(target_os = "linux")]
    pub const SO_KEEPALIVE: c_int = 9;
    #[cfg(target_os = "linux")]
    pub const MSG_NOSIGNAL: c_int = 0x4000;
    #[cfg(any(target_os = "freebsd", target_os = "dragonfly"))]
    pub const MSG_NOSIGNAL: c_int = 0x20000;
    #[cfg(target_os = "openbsd")]
    pub const MSG_NOSIGNAL: c_int = 0x0400;
    #[cfg(target_os = "netbsd")]
    pub const MSG_NOSIGNAL: c_int = 0x0400;

    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const SOL_SOCKET: c_int = 0xffff;
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    pub const SO_KEEPALIVE: c_int = 0x0008;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    pub const SO_NOSIGPIPE: c_int = 0x1022;

    extern "C" {
        pub fn setsockopt(
            socket: c_int,
            level: c_int,
            name: c_int,
            value: *const c_void,
            option_len: u32,
        ) -> c_int;
        #[cfg(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))]
        pub fn send(socket: c_int, buf: *const c_void, len: usize, flags: c_int) -> isize;
        #[cfg(target_os = "linux")]
        pub fn recv(socket: c_int, buf: *mut c_void, len: usize, flags: c_int) -> isize;
    }
}

#[cfg(windows)]
mod win_sock {
    use core::ffi::{c_char, c_int};

    pub const SOL_SOCKET: c_int = 0xffff;
    pub const SO_KEEPALIVE: c_int = 0x0008;

    #[link(name = "ws2_32")]
    extern "system" {
        pub fn setsockopt(
            s: usize,
            level: c_int,
            optname: c_int,
            optval: *const c_char,
            optlen: c_int,
        ) -> c_int;
    }
}

#[cfg(unix)]
fn apply_nosigpipe(fd: RawFd) {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    unsafe {
        let yes: c_int = 1;
        let _ = unix_sock::setsockopt(
            fd,
            unix_sock::SOL_SOCKET,
            unix_sock::SO_NOSIGPIPE,
            &yes as *const c_int as *const c_void,
            size_of::<c_int>() as u32,
        );
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = fd;
    }
}

unsafe fn write_peer_addr(addr: SocketAddr, out_ip: *mut DmString, out_port: *mut i32) {
    if !out_ip.is_null() {
        let ip_s = addr.ip().to_string();
        *out_ip = dm_string_from_rust_str(&ip_s);
    }
    if !out_port.is_null() {
        *out_port = addr.port() as i32;
    }
}

// ==================== TCP ====================

#[no_mangle]
pub unsafe extern "C" fn dm_net_tcp_listen(host: *const DmStr, port: i32, _backlog: i32) -> i32 {
    if !(0..=65535).contains(&port) {
        return -errnos::EINVAL;
    }
    let host_str = dm_str_to_rust_string(host).unwrap_or_default();
    let bind_host = if host_str.is_empty() {
        "0.0.0.0"
    } else {
        host_str.as_str()
    };
    let listener = match TcpListener::bind((bind_host, port as u16)) {
        Ok(l) => l,
        Err(e) => return io_err_to_neg_errno(&e),
    };
    #[cfg(unix)]
    {
        let fd = listener.into_raw_fd();
        apply_nosigpipe(fd);
        fd
    }
    #[cfg(windows)]
    {
        win::insert(WinHandle::TcpListener(listener))
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_tcp_accept(
    listen_fd: i32,
    out_peer_ip: *mut DmString,
    out_peer_port: *mut i32,
) -> i32 {
    if !out_peer_ip.is_null() {
        *out_peer_ip = dm_string_from_static(c"".as_ptr(), 0);
    }
    if !out_peer_port.is_null() {
        *out_peer_port = 0;
    }
    if listen_fd < 0 {
        return -errnos::EBADF;
    }

    #[cfg(unix)]
    {
        let listener = ManuallyDrop::new(TcpListener::from_raw_fd(listen_fd as RawFd));
        loop {
            match listener.accept() {
                Ok((stream, peer)) => {
                    let cfd = stream.into_raw_fd();
                    apply_nosigpipe(cfd);
                    write_peer_addr(peer, out_peer_ip, out_peer_port);
                    return cfd;
                }
                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return io_err_to_neg_errno(&e),
            }
        }
    }
    #[cfg(windows)]
    {
        // Clone listener handle temporarily so we do not hold the global table lock while blocking in accept().
        let cloned = match win::with_handle(listen_fd, |h| match h {
            WinHandle::TcpListener(l) => l.try_clone(),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(l)) => l,
            Some(Err(e)) => return io_err_to_neg_errno(&e),
            None => return -errnos::EBADF,
        };
        match cloned.accept() {
            Ok((stream, peer)) => {
                write_peer_addr(peer, out_peer_ip, out_peer_port);
                win::insert(WinHandle::TcpStream(stream))
            }
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_tcp_connect(
    host: *const DmStr,
    port: i32,
    timeout_ms: i32,
) -> i32 {
    let Some(host_str) = dm_str_to_rust_string(host) else {
        return -errnos::EINVAL;
    };
    if host_str.is_empty() || port <= 0 || port > 65535 {
        return -errnos::EINVAL;
    }
    let addrs: Vec<SocketAddr> = match (host_str.as_str(), port as u16).to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(_) => return -errnos::EHOSTUNREACH,
    };
    if addrs.is_empty() {
        return -errnos::EHOSTUNREACH;
    }

    let deadline = if timeout_ms > 0 {
        Some(Instant::now() + Duration::from_millis(timeout_ms as u64))
    } else {
        None
    };

    let mut last_err: i32 = -errnos::ECONNREFUSED;
    for addr in addrs {
        let res = if let Some(dl) = deadline {
            let now = Instant::now();
            if now >= dl {
                last_err = -errnos::ETIMEDOUT;
                break;
            }
            TcpStream::connect_timeout(&addr, dl - now)
        } else {
            TcpStream::connect(addr)
        };
        match res {
            Ok(stream) => {
                #[cfg(unix)]
                {
                    let fd = stream.into_raw_fd();
                    apply_nosigpipe(fd);
                    return fd;
                }
                #[cfg(windows)]
                {
                    return win::insert(WinHandle::TcpStream(stream));
                }
            }
            Err(e) => {
                last_err = io_err_to_neg_errno(&e);
            }
        }
    }
    last_err
}

#[no_mangle]
pub extern "C" fn dm_net_tcp_local_port(fd: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    #[cfg(unix)]
    unsafe {
        // TcpListener::local_addr calls getsockname(2), which works on both TCP and UDP fds.
        let listener = ManuallyDrop::new(TcpListener::from_raw_fd(fd as RawFd));
        match listener.local_addr() {
            Ok(addr) => addr.port() as i32,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpListener(l) => l.local_addr(),
            WinHandle::TcpStream(s) => s.local_addr(),
            WinHandle::UdpSocket(u) => u.local_addr(),
            WinHandle::File(_) => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(addr)) => addr.port() as i32,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_set_nodelay(fd: i32, on: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    let val = on != 0;
    #[cfg(unix)]
    unsafe {
        let stream = ManuallyDrop::new(TcpStream::from_raw_fd(fd as RawFd));
        match stream.set_nodelay(val) {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpStream(s) => s.set_nodelay(val),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_set_timeouts(fd: i32, read_ms: i32, write_ms: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    let rd = if read_ms > 0 {
        Some(Some(Duration::from_millis(read_ms as u64)))
    } else if read_ms == 0 {
        Some(None)
    } else {
        None
    };
    let wr = if write_ms > 0 {
        Some(Some(Duration::from_millis(write_ms as u64)))
    } else if write_ms == 0 {
        Some(None)
    } else {
        None
    };

    #[cfg(unix)]
    unsafe {
        let stream = ManuallyDrop::new(TcpStream::from_raw_fd(fd as RawFd));
        if let Some(d) = rd {
            if let Err(e) = stream.set_read_timeout(d) {
                return io_err_to_neg_errno(&e);
            }
        }
        if let Some(d) = wr {
            if let Err(e) = stream.set_write_timeout(d) {
                return io_err_to_neg_errno(&e);
            }
        }
        0
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpStream(s) => {
                if let Some(d) = rd {
                    s.set_read_timeout(d)?;
                }
                if let Some(d) = wr {
                    s.set_write_timeout(d)?;
                }
                Ok(())
            }
            WinHandle::UdpSocket(u) => {
                if let Some(d) = rd {
                    u.set_read_timeout(d)?;
                }
                if let Some(d) = wr {
                    u.set_write_timeout(d)?;
                }
                Ok(())
            }
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_shutdown(fd: i32, how: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    let mode = match how {
        0 => Shutdown::Read,
        1 => Shutdown::Write,
        2 => Shutdown::Both,
        _ => return -errnos::EINVAL,
    };
    #[cfg(unix)]
    unsafe {
        let stream = ManuallyDrop::new(TcpStream::from_raw_fd(fd as RawFd));
        match stream.shutdown(mode) {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpStream(s) => s.shutdown(mode),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_set_nonblocking(fd: i32, enable: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    let nb = enable != 0;
    #[cfg(unix)]
    unsafe {
        let stream = ManuallyDrop::new(TcpStream::from_raw_fd(fd as RawFd));
        match stream.set_nonblocking(nb) {
            Ok(()) => 0,
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpListener(l) => l.set_nonblocking(nb),
            WinHandle::TcpStream(s) => s.set_nonblocking(nb),
            WinHandle::UdpSocket(u) => u.set_nonblocking(nb),
            WinHandle::File(_) => Err(io::Error::from(io::ErrorKind::Unsupported)),
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_set_keepalive(fd: i32, enable: i32) -> i32 {
    if fd < 0 {
        return -errnos::EBADF;
    }
    let val: c_int = if enable != 0 { 1 } else { 0 };
    #[cfg(unix)]
    unsafe {
        if unix_sock::setsockopt(
            fd as c_int,
            unix_sock::SOL_SOCKET,
            unix_sock::SO_KEEPALIVE,
            &val as *const c_int as *const c_void,
            size_of::<c_int>() as u32,
        ) == 0
        {
            0
        } else {
            crate::os::neg_last_errno()
        }
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| {
            let sock = match h {
                WinHandle::TcpListener(l) => l.as_raw_socket() as usize,
                WinHandle::TcpStream(s) => s.as_raw_socket() as usize,
                WinHandle::UdpSocket(u) => u.as_raw_socket() as usize,
                WinHandle::File(_) => return Err(io::Error::from(io::ErrorKind::InvalidInput)),
            };
            let rc = unsafe {
                win_sock::setsockopt(
                    sock,
                    win_sock::SOL_SOCKET,
                    win_sock::SO_KEEPALIVE,
                    &val as *const c_int as *const c_char,
                    size_of::<c_int>() as c_int,
                )
            };
            if rc == 0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        }) {
            Some(Ok(())) => 0,
            Some(Err(e)) => io_err_to_neg_errno(&e),
            None => -errnos::EBADF,
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_read(fd: i32, buf: *mut c_void, len: i64) -> i64 {
    if len <= 0 {
        return 0;
    }
    if buf.is_null() {
        return -(errnos::EINVAL as i64);
    }
    #[cfg(target_os = "linux")]
    {
        loop {
            let n = unix_sock::recv(fd as c_int, buf, len as usize, 0);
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
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        crate::fs::dm_fs_read(fd, buf, len)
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
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpStream(s) => (&*s).read(dst_slice),
            WinHandle::UdpSocket(u) => u.recv(dst_slice),
            WinHandle::File(f) => (&*f).read(dst_slice),
            WinHandle::TcpListener(_) => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(n)) => {
                if n > 0 {
                    core::ptr::copy_nonoverlapping(dst_slice.as_ptr(), buf as *mut u8, n);
                }
                n as i64
            }
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_write(fd: i32, buf: *const c_void, len: i64) -> i64 {
    if len <= 0 {
        return 0;
    }
    if buf.is_null() {
        return -(errnos::EINVAL as i64);
    }
    let Ok(count) = usize::try_from(len) else {
        return -(errnos::EINVAL as i64);
    };
    #[cfg(any(
        target_os = "linux",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd",
        target_os = "dragonfly"
    ))]
    {
        loop {
            let n = unix_sock::send(fd as c_int, buf, count, unix_sock::MSG_NOSIGNAL);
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
    #[cfg(all(
        unix,
        not(any(
            target_os = "linux",
            target_os = "freebsd",
            target_os = "openbsd",
            target_os = "netbsd",
            target_os = "dragonfly"
        ))
    ))]
    {
        crate::fs::dm_fs_write(fd, buf, len)
    }
    #[cfg(windows)]
    {
        if count > isize::MAX as usize {
            return -(errnos::EINVAL as i64);
        }
        let slice = core::slice::from_raw_parts(buf as *const u8, count);
        match win::with_handle(fd, |h| match h {
            WinHandle::TcpStream(s) => (&*s).write(slice),
            WinHandle::UdpSocket(u) => u.send(slice),
            WinHandle::File(f) => (&*f).write(slice),
            WinHandle::TcpListener(_) => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(n)) => n as i64,
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_net_close(fd: i32) -> i32 {
    crate::fs::dm_fs_close(fd)
}

// ==================== UDP ====================

#[no_mangle]
pub unsafe extern "C" fn dm_net_udp_bind(host: *const DmStr, port: i32) -> i32 {
    if !(0..=65535).contains(&port) {
        return -errnos::EINVAL;
    }
    let host_str = dm_str_to_rust_string(host).unwrap_or_default();
    let bind_host = if host_str.is_empty() {
        "0.0.0.0"
    } else {
        host_str.as_str()
    };
    let sock = match UdpSocket::bind((bind_host, port as u16)) {
        Ok(u) => u,
        Err(e) => return io_err_to_neg_errno(&e),
    };
    #[cfg(unix)]
    {
        let fd = sock.into_raw_fd();
        apply_nosigpipe(fd);
        fd
    }
    #[cfg(windows)]
    {
        win::insert(WinHandle::UdpSocket(sock))
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_udp_send_to(
    fd: i32,
    buf: *const c_void,
    len: i64,
    host: *const DmStr,
    port: i32,
) -> i64 {
    if fd < 0 {
        return -(errnos::EBADF as i64);
    }
    if len < 0 || (len > 0 && buf.is_null()) || port <= 0 || port > 65535 {
        return -(errnos::EINVAL as i64);
    }
    let Ok(len_u) = usize::try_from(len) else {
        return -(errnos::EINVAL as i64);
    };
    if len_u > isize::MAX as usize {
        return -(errnos::EINVAL as i64);
    }
    let Some(host_str) = dm_str_to_rust_string(host) else {
        return -(errnos::EINVAL as i64);
    };
    if host_str.is_empty() {
        return -(errnos::EINVAL as i64);
    }
    let addrs: Vec<SocketAddr> = match (host_str.as_str(), port as u16).to_socket_addrs() {
        Ok(it) => it.collect(),
        Err(_) => return -(errnos::EHOSTUNREACH as i64),
    };
    if addrs.is_empty() {
        return -(errnos::EHOSTUNREACH as i64);
    }
    let payload = if len_u == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(buf as *const u8, len_u)
    };

    #[cfg(unix)]
    {
        let sock = ManuallyDrop::new(UdpSocket::from_raw_fd(fd as RawFd));
        let mut last_err = -(errnos::EHOSTUNREACH as i64);
        for addr in addrs {
            loop {
                match sock.send_to(payload, addr) {
                    Ok(n) => return n as i64,
                    Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                    Err(e) => {
                        last_err = io_err_to_neg_errno(&e) as i64;
                        break;
                    }
                }
            }
        }
        last_err
    }
    #[cfg(windows)]
    {
        match win::with_handle(fd, |h| match h {
            WinHandle::UdpSocket(u) => {
                let mut last = Err(io::Error::from(io::ErrorKind::NotConnected));
                for addr in &addrs {
                    match u.send_to(payload, addr) {
                        Ok(n) => return Ok(n),
                        Err(e) => last = Err(e),
                    }
                }
                last
            }
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        }) {
            Some(Ok(n)) => n as i64,
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_udp_recv_from(
    fd: i32,
    buf: *mut c_void,
    cap: i64,
    out_ip: *mut DmString,
    out_port: *mut i32,
) -> i64 {
    if !out_ip.is_null() {
        *out_ip = dm_string_from_static(c"".as_ptr(), 0);
    }
    if !out_port.is_null() {
        *out_port = 0;
    }
    if fd < 0 {
        return -(errnos::EBADF as i64);
    }
    if cap < 0 || (cap > 0 && buf.is_null()) {
        return -(errnos::EINVAL as i64);
    }
    let Ok(cap_u) = usize::try_from(cap) else {
        return -(errnos::EINVAL as i64);
    };
    // Use an initialized bounce buffer so callers passing uninitialized memory never trigger
    // `slice::from_raw_parts_mut` UB.
    let recv_len = cap_u.min(65536);
    let mut stack_tmp = [0u8; 4096];
    let mut heap_tmp = if recv_len > stack_tmp.len() {
        vec![0u8; recv_len]
    } else {
        Vec::new()
    };
    let slice: &mut [u8] = if recv_len == 0 {
        &mut []
    } else if recv_len <= stack_tmp.len() {
        &mut stack_tmp[..recv_len]
    } else {
        &mut heap_tmp[..recv_len]
    };

    #[cfg(unix)]
    {
        let sock = ManuallyDrop::new(UdpSocket::from_raw_fd(fd as RawFd));
        loop {
            match sock.recv_from(slice) {
                Ok((n, peer)) => {
                    if n > 0 {
                        core::ptr::copy_nonoverlapping(slice.as_ptr(), buf as *mut u8, n);
                    }
                    write_peer_addr(peer, out_ip, out_port);
                    return n as i64;
                }
                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return io_err_to_neg_errno(&e) as i64,
            }
        }
    }
    #[cfg(windows)]
    {
        let res = win::with_handle(fd, |h| match h {
            WinHandle::UdpSocket(u) => u.recv_from(slice),
            _ => Err(io::Error::from(io::ErrorKind::InvalidInput)),
        });
        match res {
            Some(Ok((n, peer))) => {
                if n > 0 {
                    core::ptr::copy_nonoverlapping(slice.as_ptr(), buf as *mut u8, n);
                }
                write_peer_addr(peer, out_ip, out_port);
                n as i64
            }
            Some(Err(e)) => io_err_to_neg_errno(&e) as i64,
            None => -(errnos::EBADF as i64),
        }
    }
}

// ==================== Unix Domain Sockets ====================

#[no_mangle]
pub unsafe extern "C" fn dm_net_unix_listen(path: *const DmStr, _backlog: i32) -> i32 {
    #[cfg(unix)]
    {
        let Some(p) = dm_str_to_rust_string(path) else {
            return -errnos::EINVAL;
        };
        if p.is_empty() {
            return -errnos::EINVAL;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&p) {
            if meta.file_type().is_socket() {
                let _ = std::fs::remove_file(&p);
            }
        }
        match UnixListener::bind(&p) {
            Ok(l) => {
                let fd = l.into_raw_fd();
                apply_nosigpipe(fd);
                fd
            }
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_net_unix_connect(path: *const DmStr) -> i32 {
    #[cfg(unix)]
    {
        let Some(p) = dm_str_to_rust_string(path) else {
            return -errnos::EINVAL;
        };
        if p.is_empty() {
            return -errnos::EINVAL;
        }
        match UnixStream::connect(&p) {
            Ok(s) => {
                let fd = s.into_raw_fd();
                apply_nosigpipe(fd);
                fd
            }
            Err(e) => io_err_to_neg_errno(&e),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        -errnos::ENOSYS
    }
}

#[no_mangle]
pub extern "C" fn dm_net_unix_accept(listen_fd: i32) -> i32 {
    #[cfg(unix)]
    unsafe {
        if listen_fd < 0 {
            return -errnos::EBADF;
        }
        let listener = ManuallyDrop::new(UnixListener::from_raw_fd(listen_fd as RawFd));
        loop {
            match listener.accept() {
                Ok((stream, _)) => {
                    let cfd = stream.into_raw_fd();
                    apply_nosigpipe(cfd);
                    return cfd;
                }
                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return io_err_to_neg_errno(&e),
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = listen_fd;
        -errnos::ENOSYS
    }
}

// ==================== DNS Lookup ====================

#[no_mangle]
pub unsafe extern "C" fn dm_net_dns_lookup(out_ips: *mut DmArray, host: *const DmStr) -> i32 {
    if out_ips.is_null() {
        return -errnos::EINVAL;
    }
    let Some(host_str) = dm_str_to_rust_string(host) else {
        return -errnos::EINVAL;
    };
    if host_str.is_empty() {
        return -errnos::EINVAL;
    }
    if (*out_ips).elem_size == 0 {
        (*out_ips).elem_size = size_of::<DmString>();
    } else if (*out_ips).elem_size != size_of::<DmString>() {
        return -errnos::EINVAL;
    }
    let addrs = match (host_str.as_str(), 0u16).to_socket_addrs() {
        Ok(it) => it,
        Err(e) => return io_err_to_neg_errno(&e),
    };
    for addr in addrs {
        let ip_s = addr.ip().to_string();
        let cand = DmStr {
            ptr: ip_s.as_ptr(),
            len: ip_s.len(),
        };
        let mut dup = false;
        let arr = &*out_ips;
        for i in 0..arr.len {
            let existing = &*(arr.data.add(i * arr.elem_size) as *const DmString);
            if dm_str_eq(dm_string_as_str(existing), cand) {
                dup = true;
                break;
            }
        }
        if !dup {
            let s = dm_string_from_bytes(ip_s.as_ptr() as *const c_char, ip_s.len());
            dm_array_push(out_ips, &s as *const DmString as *const c_void);
        }
    }
    0
}

#[cfg(unix)]
#[allow(dead_code)]
pub(crate) fn _assert_raw_fd_trait(s: &TcpStream) -> RawFd {
    s.as_raw_fd()
}
