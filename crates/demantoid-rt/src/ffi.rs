//! C FFI interop primitives: C-string conversions, raw allocation, pointer arithmetic,
//! and unaligned typed memory loads/stores.

use core::ffi::{c_char, c_void};
use core::ptr;

use crate::mem::{calloc, free};
use crate::string::{
    dm_string_as_cstr, dm_string_from_bytes, dm_string_from_static, DmStr, DmString,
};

#[inline]
unsafe fn cstr_len(p: *const c_char) -> usize {
    if p.is_null() {
        return 0;
    }
    let mut n = 0usize;
    while *p.add(n) != 0 {
        n += 1;
    }
    n
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_to_cstr(
    backing: *mut DmString,
    s: *const DmStr,
) -> *const c_char {
    *backing = dm_string_from_bytes((*s).ptr as *const c_char, (*s).len);
    dm_string_as_cstr(backing)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_str_as_ptr(s: *const DmStr) -> *const c_void {
    (*s).ptr as *const c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_from_cstr(out: *mut DmString, p: *const c_char) {
    if p.is_null() {
        *out = dm_string_from_static(b"\0".as_ptr() as *const c_char, 0);
        return;
    }
    *out = dm_string_from_bytes(p, cstr_len(p));
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_bytes_from_ptr(
    out: *mut DmStr,
    ptr_val: *const c_void,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    if ptr_val.is_null() || len == 0 {
        (*out).ptr = b"\0".as_ptr();
        (*out).len = 0;
        return;
    }
    (*out).ptr = ptr_val as *const u8;
    (*out).len = len;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_string_from_ptr(
    out: *mut DmString,
    ptr_val: *const c_void,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    if ptr_val.is_null() || len == 0 {
        *out = dm_string_from_static(b"\0".as_ptr() as *const c_char, 0);
        return;
    }
    *out = dm_string_from_bytes(ptr_val as *const c_char, len);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_cstr_len(p: *const c_char) -> usize {
    cstr_len(p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_alloc(bytes: usize) -> *mut c_void {
    let n = if bytes == 0 { 1 } else { bytes };
    calloc(1, n)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_free(p: *mut c_void) {
    free(p);
}

#[no_mangle]
pub extern "C" fn dm_rt_ffi_ptr_to_u64(p: *const c_void) -> u64 {
    p as usize as u64
}

#[no_mangle]
pub extern "C" fn dm_rt_ffi_u64_to_ptr(addr: u64) -> *mut c_void {
    addr as usize as *mut c_void
}

#[no_mangle]
pub extern "C" fn dm_rt_ffi_ptr_add(base: *mut c_void, offset: u64) -> *mut c_void {
    (base as usize).wrapping_add(offset as usize) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_read_u8(base: *const c_void, offset: u64) -> u8 {
    if base.is_null() {
        return 0;
    }
    let p = (base as *const u8).add(offset as usize);
    ptr::read_unaligned(p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_read_u16(base: *const c_void, offset: u64) -> u16 {
    if base.is_null() {
        return 0;
    }
    let p = (base as *const u8).add(offset as usize) as *const u16;
    ptr::read_unaligned(p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_read_u32(base: *const c_void, offset: u64) -> u32 {
    if base.is_null() {
        return 0;
    }
    let p = (base as *const u8).add(offset as usize) as *const u32;
    ptr::read_unaligned(p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_read_u64(base: *const c_void, offset: u64) -> u64 {
    if base.is_null() {
        return 0;
    }
    let p = (base as *const u8).add(offset as usize) as *const u64;
    ptr::read_unaligned(p)
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_write_u8(base: *mut c_void, offset: u64, val: u8) {
    if base.is_null() {
        return;
    }
    let p = (base as *mut u8).add(offset as usize);
    ptr::write_unaligned(p, val);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_write_u16(base: *mut c_void, offset: u64, val: u16) {
    if base.is_null() {
        return;
    }
    let p = (base as *mut u8).add(offset as usize) as *mut u16;
    ptr::write_unaligned(p, val);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_write_u32(base: *mut c_void, offset: u64, val: u32) {
    if base.is_null() {
        return;
    }
    let p = (base as *mut u8).add(offset as usize) as *mut u32;
    ptr::write_unaligned(p, val);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_ffi_write_u64(base: *mut c_void, offset: u64, val: u64) {
    if base.is_null() {
        return;
    }
    let p = (base as *mut u8).add(offset as usize) as *mut u64;
    ptr::write_unaligned(p, val);
}
