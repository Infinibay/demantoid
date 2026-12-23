//! Unified handle table for Windows (mapping virtual i32 fds >= 3 to `File`, `TcpListener`,
//! `TcpStream`, and `UdpSocket`) so `dm_fs_read`/`write`/`close` and `dm_net_*` interoperate
//! seamlessly on Windows just like POSIX fds on Unix.

#[cfg(windows)]
pub(crate) mod win {
    use std::fs::File;
    use std::net::{TcpListener, TcpStream, UdpSocket};
    use std::sync::{Mutex, OnceLock};

    pub const FIRST_VIRTUAL_FD: i32 = 3;

    pub enum WinHandle {
        File(File),
        TcpListener(TcpListener),
        TcpStream(TcpStream),
        UdpSocket(UdpSocket),
    }

    static TABLE: OnceLock<Mutex<Vec<Option<WinHandle>>>> = OnceLock::new();

    fn table() -> &'static Mutex<Vec<Option<WinHandle>>> {
        TABLE.get_or_init(|| Mutex::new(Vec::new()))
    }

    pub fn insert(h: WinHandle) -> i32 {
        let mut guard = table().lock().unwrap_or_else(|e| e.into_inner());
        for (i, slot) in guard.iter_mut().enumerate() {
            if slot.is_none() {
                *slot = Some(h);
                return FIRST_VIRTUAL_FD + (i as i32);
            }
        }
        let idx = guard.len();
        guard.push(Some(h));
        FIRST_VIRTUAL_FD + (idx as i32)
    }

    pub fn remove(fd: i32) -> Option<WinHandle> {
        if fd < FIRST_VIRTUAL_FD {
            return None;
        }
        let idx = (fd - FIRST_VIRTUAL_FD) as usize;
        let mut guard = table().lock().unwrap_or_else(|e| e.into_inner());
        if idx < guard.len() {
            guard[idx].take()
        } else {
            None
        }
    }

    pub fn with_handle<R>(fd: i32, f: impl FnOnce(&WinHandle) -> R) -> Option<R> {
        if fd < FIRST_VIRTUAL_FD {
            return None;
        }
        let idx = (fd - FIRST_VIRTUAL_FD) as usize;
        let guard = table().lock().unwrap_or_else(|e| e.into_inner());
        guard.get(idx).and_then(|s| s.as_ref()).map(f)
    }

    pub fn with_handle_mut<R>(fd: i32, f: impl FnOnce(&mut WinHandle) -> R) -> Option<R> {
        if fd < FIRST_VIRTUAL_FD {
            return None;
        }
        let idx = (fd - FIRST_VIRTUAL_FD) as usize;
        let mut guard = table().lock().unwrap_or_else(|e| e.into_inner());
        guard.get_mut(idx).and_then(|s| s.as_mut()).map(f)
    }
}
