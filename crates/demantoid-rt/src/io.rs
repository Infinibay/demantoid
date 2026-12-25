//! Standard I/O (stdout/stderr/stdin) and Design-by-Contract / panic handlers.

use core::ffi::{c_char, c_int, CStr};
use std::io::{self, BufRead, Read, Write};

use crate::math::format_f64_g6;
use crate::string::{
    dm_rt_string_push_str, dm_string_from_rust_bytes, dm_string_from_static, DmStr, DmString,
};

#[no_mangle]
pub unsafe extern "C" fn dm_puts_str(s: DmStr) {
    let mut out = io::stdout().lock();
    if s.len > 0 && !s.ptr.is_null() {
        let _ = out.write_all(s.as_slice());
    }
    let _ = out.write_all(b"\n");
}

#[no_mangle]
pub unsafe extern "C" fn dm_print_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        let mut out = io::stdout().lock();
        let _ = out.write_all(s.as_slice());
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_eputs_str(s: DmStr) {
    let mut err = io::stderr().lock();
    if s.len > 0 && !s.ptr.is_null() {
        let _ = err.write_all(s.as_slice());
    }
    let _ = err.write_all(b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_i64(v: i64) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{v}");
}

#[no_mangle]
pub extern "C" fn dm_puts_u64(v: u64) {
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{v}");
}

#[no_mangle]
pub extern "C" fn dm_puts_i128(lo: u64, hi: i64) {
    let val = ((lo as u128) | ((hi as u64 as u128) << 64)) as i128;
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{val}");
}

#[no_mangle]
pub extern "C" fn dm_puts_u128(lo: u64, hi: u64) {
    let val = (lo as u128) | ((hi as u128) << 64);
    let mut out = io::stdout().lock();
    let _ = writeln!(out, "{val}");
}

#[no_mangle]
pub extern "C" fn dm_puts_f64(v: f64) {
    let mut out = io::stdout().lock();
    let s = format_f64_g6(v);
    let _ = writeln!(out, "{s}");
}

#[no_mangle]
pub extern "C" fn dm_puts_bool(v: c_int) {
    let mut out = io::stdout().lock();
    let _ = out.write_all(if v != 0 { b"true\n" } else { b"false\n" });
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
        let mut err = io::stderr().lock();
        let _ = err.write_all((*s).as_slice());
    }
}

#[no_mangle]
pub extern "C" fn dm_rt_stdout_flush() {
    let _ = io::stdout().flush();
}

#[no_mangle]
pub extern "C" fn dm_rt_stderr_flush() {
    let _ = io::stderr().flush();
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
    let k = cstr_to_str(kind, "");
    let f = cstr_to_str(fn_name, "");
    let e = cstr_to_str(expr, "");
    let _ = writeln!(std::io::stderr(), "CONTRACT VIOLATION [{k}] in `{f}`: {e}");
    maybe_print_backtrace();
    std::process::exit(101);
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
    let m = cstr_to_str(msg, "panic");
    let _ = writeln!(std::io::stderr(), "demantoid panic: {m}");
    maybe_print_backtrace();
    std::process::exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_panic(msg: *const DmStr) -> ! {
    let text = if msg.is_null() {
        String::from("panic")
    } else {
        String::from_utf8_lossy((*msg).as_slice()).into_owned()
    };
    let _ = writeln!(std::io::stderr(), "panic: {text}");
    maybe_print_backtrace();
    std::process::exit(101);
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
    let _ = writeln!(
        std::io::stderr(),
        "index out of bounds: index {index} is outside 0...{len}"
    );
    maybe_print_backtrace();
    std::process::exit(101);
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
    std::process::abort();
}
