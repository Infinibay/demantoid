//! Zero-`std` minimal core C-ABI runtime for Demantoid (`demantoid-rt-core`).
//!
//! Selected automatically by `demantoid-codegen-llvm` whenever a program only uses core
//! stdout/stderr I/O, `String`/`StrView`, `Array`, formatting, or contract/OOB aborts —
//! completely eliminating Rust `std` (`.init_array`, `gimli`, `addr2line`, `miniz_oxide`)
//! so binaries stay C-sized (~4–25 KB).

#![cfg_attr(not(any(test, panic = "unwind")), no_std)]
#![allow(clippy::missing_safety_doc)]

use core::ffi::{c_char, c_int, c_void, CStr};
use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicUsize, Ordering};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmStr {
    pub ptr: *const u8,
    pub len: usize,
}

impl DmStr {
    #[inline]
    unsafe fn as_slice(&self) -> &[u8] {
        if self.ptr.is_null() || self.len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts(self.ptr, self.len)
        }
    }
}

const DM_STRING_BYTES: usize = 3 * size_of::<usize>();
const DM_SSO_MAX: usize = DM_STRING_BYTES - 1;
const DM_TAG_STATIC: u8 = 0x80;
const DM_TAG_HEAP: u8 = 0xC0;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmString {
    pub raw: [u8; DM_STRING_BYTES],
}

#[repr(C)]
struct DmHeapStrHeader {
    rc: AtomicUsize,
    cap: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DmArray {
    pub data: *mut u8,
    pub len: usize,
    pub cap: usize,
    pub elem_size: usize,
}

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
    fn snprintf(s: *mut c_char, n: usize, format: *const c_char, ...) -> c_int;
    fn malloc(size: usize) -> *mut c_void;
    fn calloc(nmemb: usize, size: usize) -> *mut c_void;
    fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
    fn free(ptr: *mut c_void);
}

#[cfg(not(any(test, panic = "unwind")))]
#[panic_handler]
fn dm_core_panic(_: &core::panic::PanicInfo) -> ! {
    raw_abort()
}

#[cfg(not(any(test, panic = "unwind")))]
#[no_mangle]
pub extern "C" fn rust_eh_personality() {}

#[inline]
fn raw_write_fd(fd: c_int, bytes: &[u8]) {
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
        let n = unsafe {
            write(fd, ptr, rem.min(u32::MAX as usize) as core::ffi::c_uint) as isize
        };
        if n <= 0 {
            break;
        }
        off += n as usize;
    }
}

#[inline]
fn fmt_u64(mut v: u64, buf: &mut [u8; 24]) -> &[u8] {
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
    &buf[pos..]
}

#[inline]
fn fmt_i64(v: i64, buf: &mut [u8; 24]) -> &[u8] {
    let mut u = v.unsigned_abs();
    let mut pos = buf.len();
    if u == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while u > 0 {
            pos -= 1;
            buf[pos] = b'0' + (u % 10) as u8;
            u /= 10;
        }
    }
    if v < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    &buf[pos..]
}

#[inline]
fn fmt_u128(mut v: u128, buf: &mut [u8; 44]) -> &[u8] {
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
    &buf[pos..]
}

#[inline]
fn fmt_i128(v: i128, buf: &mut [u8; 44]) -> &[u8] {
    let mut u = v.unsigned_abs();
    let mut pos = buf.len();
    if u == 0 {
        pos -= 1;
        buf[pos] = b'0';
    } else {
        while u > 0 {
            pos -= 1;
            buf[pos] = b'0' + (u % 10) as u8;
            u /= 10;
        }
    }
    if v < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    &buf[pos..]
}

#[inline(never)]
#[cold]
fn raw_abort() -> ! {
    unsafe { abort() }
}

#[inline(never)]
#[cold]
fn raw_exit(code: c_int) -> ! {
    #[cfg(unix)]
    unsafe {
        _exit(code)
    }
    #[cfg(windows)]
    unsafe {
        exit(code)
    }
}

unsafe fn cstr_bytes(p: *const c_char, fallback: &[u8]) -> &[u8] {
    if p.is_null() {
        fallback
    } else {
        CStr::from_ptr(p).to_bytes()
    }
}

// ==================== Standard Output / Error ====================

#[no_mangle]
pub unsafe extern "C" fn dm_puts_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_fd(1, s.as_slice());
    }
    raw_write_fd(1, b"\n");
}

#[no_mangle]
pub unsafe extern "C" fn dm_print_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_fd(1, s.as_slice());
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_eputs_str(s: DmStr) {
    if s.len > 0 && !s.ptr.is_null() {
        raw_write_fd(2, s.as_slice());
    }
    raw_write_fd(2, b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_i64(v: i64) {
    let mut buf = [0u8; 24];
    raw_write_fd(1, fmt_i64(v, &mut buf));
    raw_write_fd(1, b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_u64(v: u64) {
    let mut buf = [0u8; 24];
    raw_write_fd(1, fmt_u64(v, &mut buf));
    raw_write_fd(1, b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_i128(lo: u64, hi: i64) {
    let val = ((lo as u128) | ((hi as u64 as u128) << 64)) as i128;
    let mut buf = [0u8; 44];
    raw_write_fd(1, fmt_i128(val, &mut buf));
    raw_write_fd(1, b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_u128(lo: u64, hi: u64) {
    let val = (lo as u128) | ((hi as u128) << 64);
    let mut buf = [0u8; 44];
    raw_write_fd(1, fmt_u128(val, &mut buf));
    raw_write_fd(1, b"\n");
}

#[no_mangle]
pub extern "C" fn dm_puts_f64(v: f64) {
    let mut buf = [0u8; 64];
    let n = unsafe {
        snprintf(
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            c"%.6g\n".as_ptr(),
            v,
        )
    };
    if n > 0 {
        let len = (n as usize).min(buf.len() - 1);
        raw_write_fd(1, &buf[..len]);
    }
}

#[no_mangle]
pub extern "C" fn dm_puts_bool(v: c_int) {
    raw_write_fd(1, if v != 0 { b"true\n" } else { b"false\n" });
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
        raw_write_fd(2, (*s).as_slice());
    }
}

#[no_mangle]
pub extern "C" fn dm_rt_stdout_flush() {}

#[no_mangle]
pub extern "C" fn dm_rt_stderr_flush() {}

// ==================== Contract / OOB / Panic Aborts (Release) ====================

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_contract_fail(
    kind: *const c_char,
    fn_name: *const c_char,
    expr: *const c_char,
) -> ! {
    raw_write_fd(2, b"CONTRACT VIOLATION [");
    raw_write_fd(2, cstr_bytes(kind, b""));
    raw_write_fd(2, b"] in `");
    raw_write_fd(2, cstr_bytes(fn_name, b""));
    raw_write_fd(2, b"`: ");
    raw_write_fd(2, cstr_bytes(expr, b""));
    raw_write_fd(2, b"\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_panic(msg: *const c_char) -> ! {
    raw_write_fd(2, b"demantoid panic: ");
    raw_write_fd(2, cstr_bytes(msg, b"panic"));
    raw_write_fd(2, b"\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub unsafe extern "C" fn dm_rt_panic(msg: *const DmStr) -> ! {
    raw_write_fd(2, b"panic: ");
    if msg.is_null() || (*msg).ptr.is_null() || (*msg).len == 0 {
        raw_write_fd(2, b"panic");
    } else {
        raw_write_fd(2, (*msg).as_slice());
    }
    raw_write_fd(2, b"\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub extern "C" fn dm_rt_oob_abort(index: i64, len: i64) -> ! {
    let mut b1 = [0u8; 24];
    let mut b2 = [0u8; 24];
    raw_write_fd(2, b"index out of bounds: index ");
    raw_write_fd(2, fmt_i64(index, &mut b1));
    raw_write_fd(2, b" is outside 0...");
    raw_write_fd(2, fmt_i64(len, &mut b2));
    raw_write_fd(2, b"\n");
    raw_exit(101);
}

#[no_mangle]
#[cold]
pub extern "C" fn dm_rt_array_oob_abort(idx: usize, len: usize) -> ! {
    let mut b1 = [0u8; 24];
    let mut b2 = [0u8; 24];
    raw_write_fd(2, b"index out of bounds: array index ");
    raw_write_fd(2, fmt_u64(idx as u64, &mut b1));
    raw_write_fd(2, b" is outside 0...");
    raw_write_fd(2, fmt_u64(len as u64, &mut b2));
    raw_write_fd(2, b"\n");
    raw_exit(101);
}

#[no_mangle]
pub extern "C" fn dm_abort() -> ! {
    raw_abort();
}

// ==================== Minimal #![no_std] DmString / DmStr ====================

#[inline]
unsafe fn str_write_ptr_len(s: &mut DmString, ptr_val: *const u8, len: usize, tag: u8) {
    let words = s.raw.as_mut_ptr() as *mut usize;
    ptr::write(words, ptr_val as usize);
    ptr::write(words.add(1), len);
    ptr::write(words.add(2), 0);
    s.raw[DM_SSO_MAX] = tag;
}

#[inline]
unsafe fn str_read_ptr_len(s: &DmString) -> (*const u8, usize) {
    let words = s.raw.as_ptr() as *const usize;
    (ptr::read(words) as *const u8, ptr::read(words.add(1)))
}

#[inline]
unsafe fn str_as_view(s: &DmString) -> DmStr {
    let tag = s.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        DmStr {
            ptr: s.raw.as_ptr(),
            len: DM_SSO_MAX - (tag as usize),
        }
    } else {
        let (p, l) = str_read_ptr_len(s);
        DmStr { ptr: p, len: l }
    }
}

unsafe fn str_from_bytes(bytes: &[u8]) -> DmString {
    let mut s = DmString {
        raw: [0u8; DM_STRING_BYTES],
    };
    let len = bytes.len();
    if len <= DM_SSO_MAX {
        if len > 0 {
            ptr::copy_nonoverlapping(bytes.as_ptr(), s.raw.as_mut_ptr(), len);
        }
        s.raw[len] = 0;
        s.raw[DM_SSO_MAX] = (DM_SSO_MAX - len) as u8;
        return s;
    }
    let total = size_of::<DmHeapStrHeader>()
        .checked_add(len)
        .and_then(|v| v.checked_add(1))
        .unwrap_or_else(|| raw_abort());
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        raw_abort();
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: len,
        },
    );
    let data = hdr.add(1) as *mut u8;
    ptr::copy_nonoverlapping(bytes.as_ptr(), data, len);
    *data.add(len) = 0;
    str_write_ptr_len(&mut s, data, len, DM_TAG_HEAP);
    s
}

unsafe fn str_push_bytes(s: &mut DmString, add: &[u8]) {
    if add.is_empty() {
        return;
    }
    let tag = s.raw[DM_SSO_MAX];
    let cur_len = if (tag as usize) <= DM_SSO_MAX {
        DM_SSO_MAX - (tag as usize)
    } else {
        str_read_ptr_len(s).1
    };
    let new_len = cur_len.checked_add(add.len()).unwrap_or_else(|| raw_abort());

    // Fast path 1: stays inside inline SSO
    if (tag as usize) <= DM_SSO_MAX && new_len <= DM_SSO_MAX {
        // Handle self-aliasing safely via ptr::copy
        ptr::copy(add.as_ptr(), s.raw.as_mut_ptr().add(cur_len), add.len());
        s.raw[new_len] = 0;
        s.raw[DM_SSO_MAX] = (DM_SSO_MAX - new_len) as u8;
        return;
    }

    // Fast path 2: unique heap buffer with enough capacity (and no self-alias)
    if tag == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(s);
        let hdr = (p as *mut DmHeapStrHeader).sub(1);
        let self_alias = (add.as_ptr() as usize) >= (p as usize)
            && (add.as_ptr() as usize) < (p as usize + cur_len);
        if (*hdr).rc.load(Ordering::Acquire) == 1 && !self_alias {
            if new_len <= (*hdr).cap {
                let dst = p as *mut u8;
                ptr::copy_nonoverlapping(add.as_ptr(), dst.add(cur_len), add.len());
                *dst.add(new_len) = 0;
                str_write_ptr_len(s, dst, new_len, DM_TAG_HEAP);
                return;
            }
            let new_cap = new_len.max((*hdr).cap.saturating_mul(2)).max(32);
            let total = size_of::<DmHeapStrHeader>()
                .checked_add(new_cap)
                .and_then(|v| v.checked_add(1))
                .unwrap_or_else(|| raw_abort());
            let new_hdr = realloc(hdr as *mut c_void, total) as *mut DmHeapStrHeader;
            if new_hdr.is_null() {
                raw_abort();
            }
            (*new_hdr).cap = new_cap;
            let dst = new_hdr.add(1) as *mut u8;
            ptr::copy_nonoverlapping(add.as_ptr(), dst.add(cur_len), add.len());
            *dst.add(new_len) = 0;
            str_write_ptr_len(s, dst, new_len, DM_TAG_HEAP);
            return;
        }
    }

    // Slow path: allocate fresh heap buffer, copy old + new, drop old
    let new_cap = new_len.max(32);
    let total = size_of::<DmHeapStrHeader>()
        .checked_add(new_cap)
        .and_then(|v| v.checked_add(1))
        .unwrap_or_else(|| raw_abort());
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        raw_abort();
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: new_cap,
        },
    );
    let dst = hdr.add(1) as *mut u8;
    let cur_view = str_as_view(s);
    if cur_view.len > 0 && !cur_view.ptr.is_null() {
        ptr::copy_nonoverlapping(cur_view.ptr, dst, cur_view.len);
    }
    ptr::copy_nonoverlapping(add.as_ptr(), dst.add(cur_view.len), add.len());
    *dst.add(new_len) = 0;
    dm_rt_string_drop(s);
    str_write_ptr_len(s, dst, new_len, DM_TAG_HEAP);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_new(out: *mut DmString) {
    if !out.is_null() {
        *out = DmString {
            raw: [0u8; DM_STRING_BYTES],
        };
        (*out).raw[DM_SSO_MAX] = DM_SSO_MAX as u8;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_with_capacity(out: *mut DmString, cap: i64) {
    if out.is_null() {
        return;
    }
    if cap <= (DM_SSO_MAX as i64) {
        dm_rt_string_new(out);
        return;
    }
    let c = cap as usize;
    let total = size_of::<DmHeapStrHeader>()
        .checked_add(c)
        .and_then(|v| v.checked_add(1))
        .unwrap_or_else(|| raw_abort());
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        raw_abort();
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: c,
        },
    );
    let data = hdr.add(1) as *mut u8;
    *data = 0;
    let mut s = DmString {
        raw: [0u8; DM_STRING_BYTES],
    };
    str_write_ptr_len(&mut s, data, 0, DM_TAG_HEAP);
    *out = s;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_from_static(
    out: *mut DmString,
    ptr_val: *const c_char,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    let mut s = DmString {
        raw: [0u8; DM_STRING_BYTES],
    };
    str_write_ptr_len(&mut s, ptr_val as *const u8, len, DM_TAG_STATIC);
    *out = s;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_from_bytes(
    out: *mut DmString,
    ptr_val: *const c_char,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    let slice = if ptr_val.is_null() || len == 0 {
        &[]
    } else {
        core::slice::from_raw_parts(ptr_val as *const u8, len)
    };
    *out = str_from_bytes(slice);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_as_str(out: *mut DmStr, s: *const DmString) {
    if !out.is_null() {
        *out = if s.is_null() {
            DmStr {
                ptr: ptr::null(),
                len: 0,
            }
        } else {
            str_as_view(&*s)
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_clone(out: *mut DmString, s: *const DmString) {
    if out.is_null() || s.is_null() {
        return;
    }
    let sr = &*s;
    if sr.raw[DM_SSO_MAX] == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(sr);
        let hdr = (p as *mut DmHeapStrHeader).sub(1);
        (*hdr).rc.fetch_add(1, Ordering::Relaxed);
    }
    *out = *sr;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_drop(s: *mut DmString) {
    if s.is_null() {
        return;
    }
    let sr = &mut *s;
    if sr.raw[DM_SSO_MAX] == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(sr);
        if !p.is_null() {
            let hdr = (p as *mut DmHeapStrHeader).sub(1);
            if (*hdr).rc.fetch_sub(1, Ordering::AcqRel) == 1 {
                free(hdr as *mut c_void);
            }
        }
    }
    sr.raw = [0u8; DM_STRING_BYTES];
    sr.raw[DM_SSO_MAX] = DM_SSO_MAX as u8;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_str(s: *mut DmString, add: *const DmStr) {
    if !s.is_null() && !add.is_null() {
        str_push_bytes(&mut *s, (*add).as_slice());
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_bytes(
    s: *mut DmString,
    ptr_val: *const u8,
    len: usize,
) {
    if !s.is_null() && !ptr_val.is_null() && len > 0 {
        str_push_bytes(&mut *s, core::slice::from_raw_parts(ptr_val, len));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_byte(s: *mut DmString, b: u8) {
    if !s.is_null() {
        str_push_bytes(&mut *s, &[b]);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_i64(s: *mut DmString, v: i64) {
    if !s.is_null() {
        let mut buf = [0u8; 24];
        str_push_bytes(&mut *s, fmt_i64(v, &mut buf));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_u64(s: *mut DmString, v: u64) {
    if !s.is_null() {
        let mut buf = [0u8; 24];
        str_push_bytes(&mut *s, fmt_u64(v, &mut buf));
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_f64(s: *mut DmString, v: f64) {
    if !s.is_null() {
        let mut buf = [0u8; 64];
        let n = snprintf(
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            c"%.6g".as_ptr(),
            v,
        );
        if n > 0 {
            let len = (n as usize).min(buf.len() - 1);
            str_push_bytes(&mut *s, &buf[..len]);
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_bool(s: *mut DmString, v: c_int) {
    if !s.is_null() {
        str_push_bytes(&mut *s, if v != 0 { b"true" } else { b"false" });
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_f64_format(out: *mut DmString, v: f64, decimals: c_int) {
    if out.is_null() {
        return;
    }
    let mut buf = [0u8; 128];
    let prec = decimals.clamp(0, 30);
    let n = snprintf(
        buf.as_mut_ptr() as *mut c_char,
        buf.len(),
        c"%.*f".as_ptr(),
        prec,
        v,
    );
    if n > 0 {
        let len = (n as usize).min(buf.len() - 1);
        *out = str_from_bytes(&buf[..len]);
    } else {
        dm_rt_string_new(out);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_len(s: *const DmStr) -> usize {
    if s.is_null() { 0 } else { (*s).len }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_is_empty(s: *const DmStr) -> bool {
    s.is_null() || (*s).len == 0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_eq(a: *const DmStr, b: *const DmStr) -> bool {
    if a.is_null() || b.is_null() {
        return a == b;
    }
    (*a).as_slice() == (*b).as_slice()
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_starts_with(s: *const DmStr, pre: *const DmStr) -> bool {
    if s.is_null() || pre.is_null() {
        return false;
    }
    (*s).as_slice().starts_with((*pre).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_ends_with(s: *const DmStr, suf: *const DmStr) -> bool {
    if s.is_null() || suf.is_null() {
        return false;
    }
    (*s).as_slice().ends_with((*suf).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_slice(
    out: *mut DmStr,
    s: *const DmStr,
    start: usize,
    end: usize,
) {
    if out.is_null() {
        return;
    }
    if s.is_null() || (*s).ptr.is_null() {
        *out = DmStr {
            ptr: ptr::null(),
            len: 0,
        };
        return;
    }
    let len = (*s).len;
    let st = start.min(len);
    let en = end.min(len);
    if st >= en {
        *out = DmStr {
            ptr: (*s).ptr.add(st),
            len: 0,
        };
    } else {
        *out = DmStr {
            ptr: (*s).ptr.add(st),
            len: en - st,
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_byte_at(s: *const DmStr, idx: usize) -> u8 {
    if s.is_null() || idx >= (*s).len {
        dm_rt_oob_abort(idx as i64, if s.is_null() { 0 } else { (*s).len as i64 });
    }
    *(*s).ptr.add(idx)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_to_string(out: *mut DmString, s: *const DmStr) {
    if !out.is_null() {
        *out = if s.is_null() {
            str_from_bytes(&[])
        } else {
            str_from_bytes((*s).as_slice())
        };
    }
}

// ==================== Minimal #![no_std] DmArray ====================

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_new(out: *mut DmArray, elem_size: usize) {
    if !out.is_null() {
        *out = DmArray {
            data: ptr::null_mut(),
            len: 0,
            cap: 0,
            elem_size: elem_size.max(1),
        };
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_with_capacity(
    out: *mut DmArray,
    elem_size: usize,
    cap: usize,
) {
    if out.is_null() {
        return;
    }
    let es = elem_size.max(1);
    let data = if cap > 0 {
        let bytes = cap.checked_mul(es).unwrap_or_else(|| raw_abort());
        let p = malloc(bytes) as *mut u8;
        if p.is_null() {
            raw_abort();
        }
        p
    } else {
        ptr::null_mut()
    };
    *out = DmArray {
        data,
        len: 0,
        cap,
        elem_size: es,
    };
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_filled_zero(
    out: *mut DmArray,
    elem_size: usize,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    let es = elem_size.max(1);
    let data = if len > 0 {
        let p = calloc(len, es) as *mut u8;
        if p.is_null() {
            raw_abort();
        }
        p
    } else {
        ptr::null_mut()
    };
    *out = DmArray {
        data,
        len,
        cap: len,
        elem_size: es,
    };
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_grow_one(arr: *mut DmArray) {
    if arr.is_null() {
        return;
    }
    let a = &mut *arr;
    let es = a.elem_size.max(1);
    let new_cap = if a.cap == 0 {
        8
    } else {
        a.cap.checked_mul(2).unwrap_or_else(|| raw_abort())
    };
    let bytes = new_cap.checked_mul(es).unwrap_or_else(|| raw_abort());
    let p = if a.data.is_null() {
        malloc(bytes) as *mut u8
    } else {
        realloc(a.data as *mut c_void, bytes) as *mut u8
    };
    if p.is_null() {
        raw_abort();
    }
    a.data = p;
    a.cap = new_cap;
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_push(arr: *mut DmArray, elem: *const c_void) {
    if arr.is_null() || elem.is_null() {
        return;
    }
    let a = &mut *arr;
    let es = a.elem_size.max(1);
    a.elem_size = es;
    let mut src = elem as *const u8;
    if a.len >= a.cap {
        let self_offset = if !a.data.is_null() && a.cap > 0 {
            let start = a.data as usize;
            let end = start.saturating_add(a.cap.saturating_mul(es));
            let s = src as usize;
            if s >= start && s < end {
                Some(s - start)
            } else {
                None
            }
        } else {
            None
        };
        dm_rt_array_grow_one(a);
        if let Some(off) = self_offset {
            src = a.data.add(off);
        }
    }
    ptr::copy_nonoverlapping(src, a.data.add(a.len * es), es);
    a.len += 1;
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_pop(arr: *mut DmArray, out_elem: *mut c_void) -> bool {
    if arr.is_null() {
        return false;
    }
    let a = &mut *arr;
    if a.len == 0 {
        return false;
    }
    a.len -= 1;
    if !out_elem.is_null() {
        let es = a.elem_size.max(1);
        ptr::copy_nonoverlapping(a.data.add(a.len * es), out_elem as *mut u8, es);
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_get_ptr(arr: *const DmArray, idx: usize) -> *mut c_void {
    if arr.is_null() {
        dm_rt_oob_abort(idx as i64, 0);
    }
    let a = &*arr;
    if idx >= a.len {
        dm_rt_oob_abort(idx as i64, a.len as i64);
    }
    a.data.add(idx * a.elem_size.max(1)) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_len(arr: *const DmArray) -> usize {
    if arr.is_null() { 0 } else { (*arr).len }
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_clear(arr: *mut DmArray) {
    if !arr.is_null() {
        (*arr).len = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_reverse(arr: *mut DmArray) {
    if arr.is_null() {
        return;
    }
    let a = &mut *arr;
    if a.len <= 1 || a.data.is_null() {
        return;
    }
    let es = a.elem_size.max(1);
    let half = a.len / 2;
    if es <= 64 {
        let mut tmp = [0u8; 64];
        for i in 0..half {
            let pi = a.data.add(i * es);
            let pj = a.data.add((a.len - 1 - i) * es);
            ptr::copy_nonoverlapping(pi, tmp.as_mut_ptr(), es);
            ptr::copy_nonoverlapping(pj, pi, es);
            ptr::copy_nonoverlapping(tmp.as_ptr(), pj, es);
        }
    } else {
        let tmp = malloc(es) as *mut u8;
        if tmp.is_null() {
            raw_abort();
        }
        for i in 0..half {
            let pi = a.data.add(i * es);
            let pj = a.data.add((a.len - 1 - i) * es);
            ptr::copy_nonoverlapping(pi, tmp, es);
            ptr::copy_nonoverlapping(pj, pi, es);
            ptr::copy_nonoverlapping(tmp, pj, es);
        }
        free(tmp as *mut c_void);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_resize_u8(arr: *mut DmArray, new_len: usize) {
    if arr.is_null() {
        return;
    }
    let a = &mut *arr;
    if new_len > a.cap {
        let new_cap = new_len.max(a.cap.saturating_mul(2)).max(16);
        let p = if a.data.is_null() {
            malloc(new_cap) as *mut u8
        } else {
            realloc(a.data as *mut c_void, new_cap) as *mut u8
        };
        if p.is_null() {
            raw_abort();
        }
        a.data = p;
        a.cap = new_cap;
    }
    if new_len > a.len {
        ptr::write_bytes(a.data.add(a.len), 0, new_len - a.len);
    }
    a.len = new_len;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_extend_bytes(
    arr: *mut DmArray,
    src: *const u8,
    n: usize,
) {
    if arr.is_null() || src.is_null() || n == 0 {
        return;
    }
    let a = &mut *arr;
    let new_len = a.len.checked_add(n).unwrap_or_else(|| raw_abort());
    if new_len > a.cap {
        let new_cap = new_len.max(a.cap.saturating_mul(2)).max(32);
        let p = if a.data.is_null() {
            malloc(new_cap) as *mut u8
        } else {
            realloc(a.data as *mut c_void, new_cap) as *mut u8
        };
        if p.is_null() {
            raw_abort();
        }
        a.data = p;
        a.cap = new_cap;
    }
    ptr::copy_nonoverlapping(src, a.data.add(a.len), n);
    a.len = new_len;
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_free(arr: *mut DmArray) {
    if arr.is_null() {
        return;
    }
    let a = &mut *arr;
    if !a.data.is_null() {
        free(a.data as *mut c_void);
        a.data = ptr::null_mut();
    }
    a.len = 0;
    a.cap = 0;
}

// ==================== Extended #![no_std] String/Str Helpers ====================

fn encode_utf8_char(ch: i32, out: &mut [u8; 4]) -> usize {
    let Ok(c) = u32::try_from(ch) else {
        return 0;
    };
    let Some(ch) = char::from_u32(c) else {
        return 0;
    };
    ch.encode_utf8(out).len()
}

fn find_sub(hay: &[u8], needle: &[u8]) -> i64 {
    if needle.is_empty() {
        return 0;
    }
    if needle.len() > hay.len() {
        return -1;
    }
    for i in 0..=(hay.len() - needle.len()) {
        if &hay[i..i + needle.len()] == needle {
            return i as i64;
        }
    }
    -1
}

fn rfind_sub(hay: &[u8], needle: &[u8]) -> i64 {
    if needle.is_empty() {
        return hay.len() as i64;
    }
    if needle.len() > hay.len() {
        return -1;
    }
    for i in (0..=(hay.len() - needle.len())).rev() {
        if &hay[i..i + needle.len()] == needle {
            return i as i64;
        }
    }
    -1
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_char(s: *mut DmString, ch: i32) {
    if s.is_null() {
        return;
    }
    let mut buf = [0u8; 4];
    let n = encode_utf8_char(ch, &mut buf);
    if n > 0 {
        str_push_bytes(&mut *s, &buf[..n]);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_i128(s: *mut DmString, lo: u64, hi: i64) {
    if s.is_null() {
        return;
    }
    let v = ((hi as i128) << 64) | (lo as u128 as i128);
    let mut buf = [0u8; 44];
    str_push_bytes(&mut *s, fmt_i128(v, &mut buf));
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_push_u128(s: *mut DmString, lo: u64, hi: u64) {
    if s.is_null() {
        return;
    }
    let v = ((hi as u128) << 64) | (lo as u128);
    let mut buf = [0u8; 44];
    str_push_bytes(&mut *s, fmt_u128(v, &mut buf));
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_clear(s: *mut DmString) {
    if s.is_null() {
        return;
    }
    let sr = &mut *s;
    let tag = sr.raw[DM_SSO_MAX];
    if tag == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(sr);
        if !p.is_null() {
            let hdr = (p as *mut DmHeapStrHeader).sub(1);
            if (*hdr).rc.load(Ordering::Acquire) == 1 {
                *(p as *mut u8) = 0;
                str_write_ptr_len(sr, p, 0, DM_TAG_HEAP);
                return;
            }
        }
        dm_rt_string_drop(sr);
    } else {
        sr.raw = [0u8; DM_STRING_BYTES];
        sr.raw[DM_SSO_MAX] = DM_SSO_MAX as u8;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_reserve(s: *mut DmString, extra: i64) {
    if s.is_null() || extra <= 0 {
        return;
    }
    let sr = &mut *s;
    let cur_view = str_as_view(sr);
    let cur = cur_view.as_slice();
    let cur_len = cur.len();
    let needed = cur_len.saturating_add(extra as usize);
    if needed <= DM_SSO_MAX {
        return;
    }
    let tag = sr.raw[DM_SSO_MAX];
    if tag == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(sr);
        if !p.is_null() {
            let hdr = (p as *mut DmHeapStrHeader).sub(1);
            if (*hdr).rc.load(Ordering::Acquire) == 1 && (*hdr).cap >= needed {
                return;
            }
        }
    }
    let new_cap = needed.next_power_of_two().max(32);
    let total = core::mem::size_of::<DmHeapStrHeader>()
        .checked_add(new_cap)
        .and_then(|v| v.checked_add(1))
        .unwrap_or_else(|| raw_abort());
    let hdr = malloc(total) as *mut DmHeapStrHeader;
    if hdr.is_null() {
        raw_abort();
    }
    ptr::write(
        hdr,
        DmHeapStrHeader {
            rc: AtomicUsize::new(1),
            cap: new_cap,
        },
    );
    let data = hdr.add(1) as *mut u8;
    if cur_len > 0 {
        ptr::copy_nonoverlapping(cur.as_ptr(), data, cur_len);
    }
    *data.add(cur_len) = 0;
    if tag == DM_TAG_HEAP {
        dm_rt_string_drop(sr);
    }
    str_write_ptr_len(sr, data, cur_len, DM_TAG_HEAP);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_string_truncate(s: *mut DmString, new_len: i64) {
    if s.is_null() || new_len < 0 {
        return;
    }
    let sr = &mut *s;
    let cur_len = str_as_view(sr).len;
    let nl = new_len as usize;
    if nl >= cur_len {
        return;
    }
    let tag = sr.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        sr.raw[nl] = 0;
        sr.raw[DM_SSO_MAX] = (DM_SSO_MAX - nl) as u8;
    } else if tag == DM_TAG_HEAP {
        let (p, _) = str_read_ptr_len(sr);
        if !p.is_null() {
            let hdr = (p as *mut DmHeapStrHeader).sub(1);
            if (*hdr).rc.load(Ordering::Acquire) == 1 {
                *(p as *mut u8).add(nl) = 0;
                str_write_ptr_len(sr, p, nl, DM_TAG_HEAP);
                return;
            }
        }
        let cloned = str_from_bytes(&str_as_view(sr).as_slice()[..nl]);
        dm_rt_string_drop(sr);
        *sr = cloned;
    } else {
        let cloned = str_from_bytes(&str_as_view(sr).as_slice()[..nl]);
        *sr = cloned;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_is_blank(s: *const DmStr) -> bool {
    if s.is_null() {
        return true;
    }
    (*s).as_slice()
        .iter()
        .all(|&b| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c))
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_trim(out: *mut DmStr, s: *const DmStr) {
    if out.is_null() {
        return;
    }
    if s.is_null() || (*s).ptr.is_null() {
        *out = DmStr {
            ptr: ptr::null(),
            len: 0,
        };
        return;
    }
    let bytes = (*s).as_slice();
    let is_ws = |b: u8| matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c);
    let mut start = 0;
    while start < bytes.len() && is_ws(bytes[start]) {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && is_ws(bytes[end - 1]) {
        end -= 1;
    }
    *out = DmStr {
        ptr: (*s).ptr.add(start),
        len: end - start,
    };
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_contains(s: *const DmStr, needle: *const DmStr) -> bool {
    if s.is_null() || needle.is_null() {
        return false;
    }
    find_sub((*s).as_slice(), (*needle).as_slice()) >= 0
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_index_of_char(s: *const DmStr, ch: i32) -> i64 {
    if s.is_null() {
        return -1;
    }
    let bytes = (*s).as_slice();
    if (ch as u32) <= 0x7F {
        return match bytes.iter().position(|&b| b == ch as u8) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let mut utf8 = [0u8; 4];
    let n = encode_utf8_char(ch, &mut utf8);
    if n == 0 {
        return -1;
    }
    find_sub(bytes, &utf8[..n])
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_index_of_str(
    haystack: *const DmStr,
    needle: *const DmStr,
) -> i64 {
    if haystack.is_null() || needle.is_null() {
        return -1;
    }
    find_sub((*haystack).as_slice(), (*needle).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_rindex_of_char(s: *const DmStr, ch: i32) -> i64 {
    if s.is_null() {
        return -1;
    }
    let bytes = (*s).as_slice();
    if (ch as u32) <= 0x7F {
        return match bytes.iter().rposition(|&b| b == ch as u8) {
            Some(i) => i as i64,
            None => -1,
        };
    }
    let mut utf8 = [0u8; 4];
    let n = encode_utf8_char(ch, &mut utf8);
    if n == 0 {
        return -1;
    }
    rfind_sub(bytes, &utf8[..n])
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_rindex_of_str(
    haystack: *const DmStr,
    needle: *const DmStr,
) -> i64 {
    if haystack.is_null() || needle.is_null() {
        return -1;
    }
    rfind_sub((*haystack).as_slice(), (*needle).as_slice())
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_strip_prefix(
    out: *mut DmStr,
    s: *const DmStr,
    prefix: *const DmStr,
) {
    if out.is_null() || s.is_null() {
        return;
    }
    if !prefix.is_null() && dm_rt_str_starts_with(s, prefix) {
        let plen = (*prefix).len;
        (*out).ptr = if plen == 0 || (*s).ptr.is_null() {
            (*s).ptr
        } else {
            (*s).ptr.add(plen)
        };
        (*out).len = (*s).len - plen;
    } else {
        *out = *s;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_strip_suffix(
    out: *mut DmStr,
    s: *const DmStr,
    suffix: *const DmStr,
) {
    if out.is_null() || s.is_null() {
        return;
    }
    if !suffix.is_null() && dm_rt_str_ends_with(s, suffix) {
        (*out).ptr = (*s).ptr;
        (*out).len = (*s).len - (*suffix).len;
    } else {
        *out = *s;
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_take_chars(out: *mut DmStr, s: *const DmStr, max_chars: usize) {
    if out.is_null() {
        return;
    }
    if s.is_null() || (*s).ptr.is_null() {
        *out = DmStr {
            ptr: ptr::null(),
            len: 0,
        };
        return;
    }
    let bytes = (*s).as_slice();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < bytes.len() && count < max_chars {
        let c = bytes[i];
        let step = if (c & 0x80) == 0x00 {
            1
        } else if (c & 0xE0) == 0xC0 {
            2
        } else if (c & 0xF0) == 0xE0 {
            3
        } else if (c & 0xF8) == 0xF0 {
            4
        } else {
            1
        };
        if i + step > bytes.len() {
            break;
        }
        i += step;
        count += 1;
    }
    *out = DmStr {
        ptr: (*s).ptr,
        len: i,
    };
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_upcase(out: *mut DmString, s: *const DmStr) {
    if out.is_null() {
        return;
    }
    let mut res = if s.is_null() {
        str_from_bytes(&[])
    } else {
        str_from_bytes((*s).as_slice())
    };
    let tag = res.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        for b in &mut res.raw[..len] {
            if b.is_ascii_lowercase() {
                *b -= 32;
            }
        }
    } else if tag == DM_TAG_HEAP {
        let (p, len) = str_read_ptr_len(&res);
        let mp = p as *mut u8;
        for i in 0..len {
            let c = *mp.add(i);
            if c.is_ascii_lowercase() {
                *mp.add(i) = c - 32;
            }
        }
    }
    *out = res;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_downcase(out: *mut DmString, s: *const DmStr) {
    if out.is_null() {
        return;
    }
    let mut res = if s.is_null() {
        str_from_bytes(&[])
    } else {
        str_from_bytes((*s).as_slice())
    };
    let tag = res.raw[DM_SSO_MAX];
    if (tag as usize) <= DM_SSO_MAX {
        let len = DM_SSO_MAX - (tag as usize);
        for b in &mut res.raw[..len] {
            if b.is_ascii_uppercase() {
                *b += 32;
            }
        }
    } else if tag == DM_TAG_HEAP {
        let (p, len) = str_read_ptr_len(&res);
        let mp = p as *mut u8;
        for i in 0..len {
            let c = *mp.add(i);
            if c.is_ascii_uppercase() {
                *mp.add(i) = c + 32;
            }
        }
    }
    *out = res;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_parse_i64(s: *const DmStr) -> i64 {
    if s.is_null() {
        return 0;
    }
    let mut trimmed = DmStr {
        ptr: ptr::null(),
        len: 0,
    };
    dm_rt_str_trim(&mut trimmed, s);
    let bytes = trimmed.as_slice();
    if bytes.is_empty() {
        return 0;
    }
    let mut neg = false;
    let mut i = 0usize;
    if bytes[0] == b'-' {
        neg = true;
        i = 1;
    } else if bytes[0] == b'+' {
        i = 1;
    }
    let mut acc: u64 = 0;
    while i < bytes.len() {
        let c = bytes[i];
        i += 1;
        if c == b'_' {
            continue;
        }
        if !c.is_ascii_digit() {
            break;
        }
        acc = acc.wrapping_mul(10).wrapping_add((c - b'0') as u64);
    }
    if neg {
        0u64.wrapping_sub(acc) as i64
    } else {
        acc as i64
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_concat(out: *mut DmString, a: *const DmStr, b: *const DmStr) {
    if out.is_null() {
        return;
    }
    let mut res = if a.is_null() {
        str_from_bytes(&[])
    } else {
        str_from_bytes((*a).as_slice())
    };
    if !b.is_null() {
        str_push_bytes(&mut res, (*b).as_slice());
    }
    *out = res;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_eq_ci(a: *const DmStr, b: *const DmStr) -> bool {
    if a.is_null() || b.is_null() {
        return a == b;
    }
    let sa = (*a).as_slice();
    let sb = (*b).as_slice();
    if sa.len() != sb.len() {
        return false;
    }
    sa.iter()
        .zip(sb.iter())
        .all(|(&ca, &cb)| ca.eq_ignore_ascii_case(&cb))
}

// ==================== Minimal #![no_std] CPU & Monotonic Time ====================

const CPU_FEAT_X86_SSE2: u64 = 1 << 0;
const CPU_FEAT_X86_SSSE3: u64 = 1 << 1;
const CPU_FEAT_X86_SSE41: u64 = 1 << 2;
const CPU_FEAT_X86_SSE42: u64 = 1 << 3;
const CPU_FEAT_X86_POPCNT: u64 = 1 << 4;
const CPU_FEAT_X86_AVX: u64 = 1 << 5;
const CPU_FEAT_X86_AVX2: u64 = 1 << 6;
const CPU_FEAT_X86_FMA: u64 = 1 << 7;
const CPU_FEAT_X86_BMI1: u64 = 1 << 8;
const CPU_FEAT_X86_BMI2: u64 = 1 << 9;
const CPU_FEAT_X86_ADX: u64 = 1 << 10;
const CPU_FEAT_X86_AES: u64 = 1 << 11;
const CPU_FEAT_X86_PCLMULQDQ: u64 = 1 << 12;
const CPU_FEAT_X86_SHA: u64 = 1 << 13;
const CPU_FEAT_X86_CX16: u64 = 1 << 14;
const CPU_FEAT_X86_F16C: u64 = 1 << 15;
const CPU_FEAT_X86_AVX512F: u64 = 1 << 16;
const CPU_FEAT_X86_AVX512BW: u64 = 1 << 17;
const CPU_FEAT_X86_AVX512VL: u64 = 1 << 18;
const CPU_FEAT_X86_AVX512VNNI: u64 = 1 << 19;
const CPU_FEAT_X86_AVX512BF16: u64 = 1 << 20;
#[cfg(target_arch = "aarch64")]
const CPU_FEAT_ARM_NEON: u64 = 1 << 32;
const CPU_FEAT_INITIALIZED: u64 = 1 << 63;

static CACHED_CPU_MASK: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

fn detect_cpu_features() -> u64 {
    #[allow(unused_mut)]
    let mut mask: u64 = CPU_FEAT_INITIALIZED;
    #[cfg(target_arch = "x86_64")]
    unsafe {
        use core::arch::x86_64::{__cpuid, __cpuid_count};
        mask |= CPU_FEAT_X86_SSE2;
        let max_leaf = __cpuid(0).eax;
        if max_leaf >= 1 {
            let l1 = __cpuid(1);
            if (l1.ecx & (1 << 9)) != 0 {
                mask |= CPU_FEAT_X86_SSSE3;
            }
            if (l1.ecx & (1 << 19)) != 0 {
                mask |= CPU_FEAT_X86_SSE41;
            }
            if (l1.ecx & (1 << 20)) != 0 {
                mask |= CPU_FEAT_X86_SSE42;
            }
            if (l1.ecx & (1 << 23)) != 0 {
                mask |= CPU_FEAT_X86_POPCNT;
            }
            if (l1.ecx & (1 << 25)) != 0 {
                mask |= CPU_FEAT_X86_AES;
            }
            if (l1.ecx & (1 << 1)) != 0 {
                mask |= CPU_FEAT_X86_PCLMULQDQ;
            }
            if (l1.ecx & (1 << 13)) != 0 {
                mask |= CPU_FEAT_X86_CX16;
            }
            let osxsave = (l1.ecx & (1 << 27)) != 0;
            let xcr0: u64 = if osxsave {
                let lo: u32;
                let hi: u32;
                core::arch::asm!(
                    "xgetbv",
                    in("ecx") 0u32,
                    out("eax") lo,
                    out("edx") hi,
                    options(nomem, nostack, preserves_flags)
                );
                ((hi as u64) << 32) | (lo as u64)
            } else {
                0
            };
            let avx_os = (xcr0 & 0b110) == 0b110;
            let avx512_os = (xcr0 & 0b1110_0110) == 0b1110_0110;
            if avx_os && (l1.ecx & (1 << 28)) != 0 {
                mask |= CPU_FEAT_X86_AVX;
                if (l1.ecx & (1 << 12)) != 0 {
                    mask |= CPU_FEAT_X86_FMA;
                }
                if (l1.ecx & (1 << 29)) != 0 {
                    mask |= CPU_FEAT_X86_F16C;
                }
            }
            if max_leaf >= 7 {
                let l7 = __cpuid_count(7, 0);
                if (l7.ebx & (1 << 3)) != 0 {
                    mask |= CPU_FEAT_X86_BMI1;
                }
                if (l7.ebx & (1 << 8)) != 0 {
                    mask |= CPU_FEAT_X86_BMI2;
                }
                if (l7.ebx & (1 << 19)) != 0 {
                    mask |= CPU_FEAT_X86_ADX;
                }
                if (l7.ebx & (1 << 29)) != 0 {
                    mask |= CPU_FEAT_X86_SHA;
                }
                if avx_os && (l7.ebx & (1 << 5)) != 0 {
                    mask |= CPU_FEAT_X86_AVX2;
                }
                if avx512_os {
                    if (l7.ebx & (1 << 16)) != 0 {
                        mask |= CPU_FEAT_X86_AVX512F;
                    }
                    if (l7.ebx & (1 << 30)) != 0 {
                        mask |= CPU_FEAT_X86_AVX512BW;
                    }
                    if (l7.ebx & (1 << 31)) != 0 {
                        mask |= CPU_FEAT_X86_AVX512VL;
                    }
                    if (l7.ecx & (1 << 11)) != 0 {
                        mask |= CPU_FEAT_X86_AVX512VNNI;
                    }
                    let l7_1 = __cpuid_count(7, 1);
                    if (l7_1.eax & (1 << 5)) != 0 {
                        mask |= CPU_FEAT_X86_AVX512BF16;
                    }
                }
            }
        }
    }
    #[cfg(target_arch = "aarch64")]
    {
        mask |= CPU_FEAT_ARM_NEON;
    }
    mask
}

#[no_mangle]
pub extern "C" fn dm_cpu_feature_mask() -> u64 {
    let cached = CACHED_CPU_MASK.load(Ordering::Relaxed);
    if (cached & CPU_FEAT_INITIALIZED) != 0 {
        return cached & !CPU_FEAT_INITIALIZED;
    }
    let detected = detect_cpu_features();
    CACHED_CPU_MASK.store(detected, Ordering::Relaxed);
    detected & !CPU_FEAT_INITIALIZED
}

#[no_mangle]
pub extern "C" fn dm_cpu_mask_matches(required: u64) -> bool {
    (dm_cpu_feature_mask() & required) == required
}

#[no_mangle]
pub extern "C" fn dm_cpu_spin_hint() {
    core::hint::spin_loop();
}

#[no_mangle]
pub extern "C" fn dm_cpu_cycles() -> u64 {
    #[cfg(target_arch = "x86_64")]
    unsafe {
        core::arch::x86_64::_rdtsc()
    }
    #[cfg(target_arch = "aarch64")]
    unsafe {
        let cnt: u64;
        core::arch::asm!("mrs {}, cntvct_el0", out(reg) cnt, options(nomem, nostack, preserves_flags));
        cnt
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        dm_rt_time_monotonic_ns() as u64
    }
}

#[cfg(unix)]
#[repr(C)]
struct Timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[cfg(unix)]
extern "C" {
    fn clock_gettime(clk_id: c_int, tp: *mut Timespec) -> c_int;
}

#[cfg(target_os = "linux")]
const CLOCK_MONOTONIC: c_int = 1;
#[cfg(target_os = "macos")]
const CLOCK_MONOTONIC: c_int = 6;
#[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
const CLOCK_MONOTONIC: c_int = 4;

#[no_mangle]
pub extern "C" fn dm_rt_time_monotonic_ns() -> i64 {
    #[cfg(unix)]
    unsafe {
        let mut ts = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        if clock_gettime(CLOCK_MONOTONIC, &mut ts) == 0 {
            let ns = (ts.tv_sec as i128)
                .saturating_mul(1_000_000_000)
                .saturating_add(ts.tv_nsec as i128);
            return ns.clamp(1, i64::MAX as i128) as i64;
        }
        1
    }
    #[cfg(not(unix))]
    {
        1
    }
}
