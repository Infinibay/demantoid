//! Standard I/O (stdout/stderr/stdin) and Design-by-Contract / panic handlers.

use core::ffi::{c_char, c_int, c_void, CStr};
use std::io::{self, BufRead, Read, Write};

use crate::math::format_f64_g6;
use crate::string::{
    dm_rt_string_push_str, dm_string_from_rust_bytes, dm_string_from_static, DmStr, DmString,
};

extern "C" {
    #[cfg(unix)]
    fn write(fd: c_int, buf: *const c_void, count: usize) -> isize;
    #[cfg(windows)]
    #[link_name = "_write"]
    fn write(fd: c_int, buf: *const c_void, count: core::ffi::c_uint) -> c_int;
    fn abort() -> !;
    #[cfg(unix)]
    fn _exit(status: c_int) -> !;
    #[cfg(windows)]
    fn exit(status: c_int) -> !;
}

#[inline]
pub(crate) fn raw_write_fd(fd: c_int, bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    let mut off = 0usize;
    while off < bytes.len() {
        let rem = bytes.len() - off;
        let ptr = unsafe { bytes.as_ptr().add(off) as *const c_void };
        #[cfg(unix)]
        let n = unsafe { write(fd, ptr, rem) };
        #[cfg(windows)]
        let n = unsafe { write(fd, ptr, rem.min(u32::MAX as usize) as core::ffi::c_uint) as isize };
        if n <= 0 {
            break;
        }
        off += n as usize;
    }
}

#[inline]
pub(crate) fn raw_write_stdout(bytes: &[u8]) {
    raw_write_fd(1, bytes);
}

#[inline]
pub(crate) fn raw_write_stderr(bytes: &[u8]) {
    raw_write_fd(2, bytes);
}

#[inline]
pub(crate) fn raw_write_stderr_str(s: &str) {
    raw_write_stderr(s.as_bytes());
}

pub(crate) fn raw_write_u64(fd: c_int, mut v: u64) {
    let mut buf = [0u8; 24];
    let mut pos = buf.len();
    if v == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while v > 0 {
            pos -= 1;
            buf[pos] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    raw_write_fd(fd, &buf[pos..]);
}

pub(crate) fn raw_write_i64(fd: c_int, v: i64) {
    if v < 0 {
        raw_write_fd(fd, b"-");
        raw_write_u64(fd, v.unsigned_abs());
    } else {
        raw_write_u64(fd, v as u64);
    }
}

pub(crate) fn raw_write_u128(fd: c_int, mut v: u128) {
    let mut buf = [0u8; 44];
    let mut pos = buf.len();
    if v == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while v > 0 {
            pos -= 1;
            buf[pos] = b'0' + (v % 10) as u8;
            v /= 10;
        }
    }
    raw_write_fd(fd, &buf[pos..]);
}

pub(crate) fn raw_write_i128(fd: c_int, v: i128) {
    if v < 0 {
        raw_write_fd(fd, b"-");
        raw_write_u128(fd, v.unsigned_abs());
    } else {
        raw_write_u128(fd, v as u128);
    }
}

pub(crate) fn raw_write_stderr_hex(mut v: usize) {
    let mut buf = [0u8; 20];
    buf[0] = b'0';
    buf[1] = b'x';
    let mut tmp = [0u8; 16];
    let mut n = 0usize;
    if v == 0 {
        tmp[0] = b'0';
        n = 1;
    } else {
        while v > 0 {
            let d = (v & 0xf) as u8;
            tmp[n] = if d < 10 { b'0' + d } else { b'a' + (d - 10) };
            n += 1;
            v >>= 4;
        }
    }
    for i in 0..n {
        buf[2 + i] = tmp[n - 1 - i];
    }
    raw_write_stderr(&buf[..(2 + n)]);
}

#[inline(never)]
#[cold]
pub(crate) fn raw_abort() -> ! {
    unsafe { abort() }
}

#[inline(never)]
#[cold]
pub(crate) fn raw_exit(code: c_int) -> ! {
    #[cfg(unix)]
    unsafe {
        _exit(code)
    }
    #[cfg(windows)]
    unsafe {
        exit(code)
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_puts_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_stdout(s.as_slice());
    }
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub unsafe extern "C" fn dm_print_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_stdout(s.as_slice());
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_eputs_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_stderr(s.as_slice());
    }
    raw_write_stderr(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_i64(v: i64) {
    raw_write_i64(1, v);
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_u64(v: u64) {
    raw_write_u64(1, v);
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_i128(lo: u64, hi: i64) {
    let val = ((lo as u128) | ((hi as u64 as u128) << 64)) as i128;
    raw_write_i128(1, val);
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_u128(lo: u64, hi: u64) {
    let val = (lo as u128) | ((hi as u128) << 64);
    raw_write_u128(1, val);
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_f64(v: f64) {
    let s = format_f64_g6(v);
    raw_write_stdout(s.as_bytes());
    raw_write_stdout(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_bool(v: c_int) {
    raw_write_stdout(if v != 0 { b"true\n" } else { b"false\n" });
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_puts_str(s: *const DmStr) {
    if !s.is_null() {
        dm_puts_str(*s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_print_str(s: *const DmStr) {
    if !s.is_null() {
        dm_print_str(*s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_eputs_str(s: *const DmStr) {
    if !s.is_null() {
        dm_eputs_str(*s);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_eprint_str(s: *const DmStr) {
    if !s.is_null() && (*s).len > 0 && !(*s).ptr.is_null() {
        raw_write_stderr((*s).as_slice());
    }
}

#[no_mangle]
pub extern "C" fn dm_rt_stdout_flush() {
    // Unbuffered raw write(1, ...) flushes immediately.
}

#[no_mangle]
pub extern "C" fn dm_rt_stderr_flush() {
    // Unbuffered raw write(2, ...) flushes immediately.
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_stdin_read_line(out: *mut DmString) -> i32 {
    let mut line = Vec::new();
    let mut stdin = io::stdin().lock();
    let n = match stdin.read_until(b'\n', &mut line) {
        Ok(0) => {
            if !out.is_null() {
                *out = dm_string_from_static(c"".as_ptr(), 0);
            }
            return -1;
        }
        Ok(n) => n,
        Err(_) => {
            if !out.is_null() {
                *out = dm_string_from_static(c"".as_ptr(), 0);
            }
            return -1;
        }
    };
    let _ = n;
    if line.last() == Some(&b'\n') {
        line.pop();
    }
    if line.last() == Some(&b'\r') {
        line.pop();
    }
    if !out.is_null() {
        *out = dm_string_from_rust_bytes(&line);
    }
    let res_len = line.len();
    if res_len > i32::MAX as usize {
        i32::MAX
    } else {
        res_len as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_stdin_read_all(out: *mut DmString) {
    let mut s = DmString::empty();
    let mut chunk = [0u8; 4096];
    let mut stdin = io::stdin().lock();
    loop {
        match stdin.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if !out.is_null() {
                    let view = DmStr {
                        ptr: chunk.as_ptr(),
                        len: n,
                    };
                    dm_rt_string_push_str(&mut s, &view);
                }
            }
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if !out.is_null() {
        *out = s;
    }
}

#[inline]
unsafe fn cstr_to_str(p: *const c_char, fallback: &str) -> &str {
    if p.is_null() {
        fallback
    } else {
        CStr::from_ptr(p).to_str().unwrap_or(fallback)
    }
}

#[inline(never)]
#[cold]
pub(crate) fn maybe_print_backtrace() {
    let mut stderr = std::io::stderr();
    let mode = std::env::var("DM_BACKTRACE").unwrap_or_default();
    let trimmed = mode.trim();
    if matches!(
        trimmed,
        "1" | "full" | "FULL" | "true" | "TRUE" | "yes" | "YES"
    ) {
        let bt = std::backtrace::Backtrace::force_capture();
        let _ = writeln!(stderr, "stack backtrace:\n{bt}");
    } else {
        let _ = writeln!(
            stderr,
            "note: run with `DM_BACKTRACE=1` environment variable to display a backtrace"
        );
    }
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_contract_fail(
    kind: *const c_char,
    fn_name: *const c_char,
    expr: *const c_char,
) -> ! {
    raw_write_stderr_str("CONTRACT VIOLATION [");
    raw_write_stderr_str(cstr_to_str(kind, ""));
    raw_write_stderr_str("] in `");
    raw_write_stderr_str(cstr_to_str(fn_name, ""));
    raw_write_stderr_str("`: ");
    raw_write_stderr_str(cstr_to_str(expr, ""));
    raw_write_stderr_str("\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_contract_fail_at(
    kind: *const c_char,
    expr: *const c_char,
    file: *const c_char,
    line: u32,
) -> ! {
    let k = cstr_to_str(kind, "contract");
    let e = cstr_to_str(expr, "");
    let f = cstr_to_str(file, "");
    if !f.is_empty() && line > 0 {
        let _ = writeln!(
            std::io::stderr(),
            "contract violation ({k}) at {f}:{line}: {e}"
        );
    } else {
        let _ = writeln!(std::io::stderr(), "contract violation ({k}): {e}");
    }
    maybe_print_backtrace();
    std::process::exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_panic(msg: *const c_char) -> ! {
    raw_write_stderr_str("demantoid panic: ");
    raw_write_stderr_str(cstr_to_str(msg, "panic"));
    raw_write_stderr_str("\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_panic(msg: *const DmStr) -> ! {
    raw_write_stderr_str("panic: ");
    if msg.is_null() || (*msg).ptr.is_null() || (*msg).len == 0 {
        raw_write_stderr_str("panic");
    } else {
        raw_write_stderr((*msg).as_slice());
    }
    raw_write_stderr_str("\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_panic_at(
    msg: *const DmStr,
    file: *const c_char,
    line: u32,
) -> ! {
    let text = if msg.is_null() {
        String::from("panic")
    } else {
        String::from_utf8_lossy((*msg).as_slice()).into_owned()
    };
    let f = cstr_to_str(file, "");
    if !f.is_empty() && line > 0 {
        let _ = writeln!(std::io::stderr(), "panic at {f}:{line}: {text}");
    } else {
        let _ = writeln!(std::io::stderr(), "panic: {text}");
    }
    maybe_print_backtrace();
    std::process::exit(101);
}

#[no_mangle]
#[cold]
pub extern "C" fn dm_rt_oob_abort(index: i64, len: i64) -> ! {
    raw_write_stderr_str("index out of bounds: index ");
    raw_write_i64(2, index);
    raw_write_stderr_str(" is outside 0...");
    raw_write_i64(2, len);
    raw_write_stderr_str("\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_oob_abort_at(
    index: i64,
    len: i64,
    file: *const c_char,
    line: u32,
) -> ! {
    let f = cstr_to_str(file, "");
    if !f.is_empty() && line > 0 {
        let _ = writeln!(
            std::io::stderr(),
            "index out of bounds at {f}:{line}: index {index} is outside 0...{len}"
        );
    } else {
        let _ = writeln!(
            std::io::stderr(),
            "index out of bounds: index {index} is outside 0...{len}"
        );
    }
    maybe_print_backtrace();
    std::process::exit(101);
}

#[no_mangle]
pub extern "C" fn dm_abort() -> ! {
    raw_abort();
}
