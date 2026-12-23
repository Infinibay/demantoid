//! Standard I/O (stdout/stderr/stdin) and Design-by-Contract / panic handlers.

use core::ffi::{c_char, c_int, CStr};
use std::io::{self, BufRead, Read, Write};

use crate::math::format_f64_g6;
use crate::string::{
    dm_rt_strbuf_push_byte, dm_strbuf_drop, dm_strbuf_freeze, dm_strbuf_new, dm_strbuf_push_str,
    dm_strbuf_with_capacity, dm_string_from_static, DmStr, DmString,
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
    let mut buf = dm_strbuf_new();
    for &b in &line {
        dm_rt_strbuf_push_byte(&mut buf, b);
    }
    let res_len = buf.len;
    if !out.is_null() {
        *out = dm_strbuf_freeze(&mut buf);
    } else {
        dm_strbuf_drop(&mut buf);
    }
    if res_len > i32::MAX as usize {
        i32::MAX
    } else {
        res_len as i32
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_stdin_read_all(out: *mut DmString) {
    let mut buf = dm_strbuf_with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut stdin = io::stdin().lock();
    loop {
        match stdin.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                dm_strbuf_push_str(
                    &mut buf,
                    DmStr {
                        ptr: chunk.as_ptr(),
                        len: n,
                    },
                );
            }
            Err(ref e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    if !out.is_null() {
        *out = dm_strbuf_freeze(&mut buf);
    } else {
        dm_strbuf_drop(&mut buf);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_contract_fail(
    kind: *const c_char,
    fn_name: *const c_char,
    expr: *const c_char,
) -> ! {
    let k = if kind.is_null() {
        ""
    } else {
        CStr::from_ptr(kind).to_str().unwrap_or("")
    };
    let f = if fn_name.is_null() {
        ""
    } else {
        CStr::from_ptr(fn_name).to_str().unwrap_or("")
    };
    let e = if expr.is_null() {
        ""
    } else {
        CStr::from_ptr(expr).to_str().unwrap_or("")
    };
    eprintln!("CONTRACT VIOLATION [{k}] in `{f}`: {e}");
    std::process::exit(101);
}

#[no_mangle]
pub unsafe extern "C" fn dm_panic(msg: *const c_char) -> ! {
    let m = if msg.is_null() {
        "panic"
    } else {
        CStr::from_ptr(msg).to_str().unwrap_or("panic")
    };
    eprintln!("demantoid panic: {m}");
    std::process::abort();
}

#[no_mangle]
pub extern "C" fn dm_abort() -> ! {
    std::process::abort();
}
