//! Low-level cryptographic memory zeroization and constant-time comparison helpers.

use core::ffi::c_void;
use core::ptr;
use core::sync::atomic::{compiler_fence, Ordering};

use crate::array::DmArray;
use crate::mem::dm_checked_mul_size;
use crate::string::DmStr;

#[no_mangle]
pub unsafe extern "C" fn dm_crypto_zeroize(ptr_val: *mut c_void, len: i64) {
    if ptr_val.is_null() || len <= 0 {
        return;
    }
    let Ok(count) = usize::try_from(len) else {
        std::process::abort();
    };
    let p = ptr_val as *mut u8;
    for i in 0..count {
        ptr::write_volatile(p.add(i), 0u8);
    }
    compiler_fence(Ordering::SeqCst);
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_u8_zeroize(a: *mut DmArray) {
    if a.is_null() || (*a).data.is_null() {
        return;
    }
    let arr = &*a;
    let n_elems = if arr.cap > arr.len { arr.cap } else { arr.len };
    if n_elems == 0 {
        return;
    }
    let es = if arr.elem_size != 0 { arr.elem_size } else { 1 };
    let mut total = dm_checked_mul_size(n_elems, es, "dm_array_u8_zeroize");
    if total > i64::MAX as usize {
        total = i64::MAX as usize;
    }
    dm_crypto_zeroize(arr.data as *mut c_void, total as i64);
}

#[no_mangle]
pub unsafe extern "C" fn dm_crypto_ct_eq(a: *const DmStr, b: *const DmStr) -> bool {
    if a.is_null() || b.is_null() {
        return false;
    }
    let sa = &*a;
    let sb = &*b;
    if sa.len != sb.len {
        return false;
    }
    if sa.len == 0 {
        return true;
    }
    if sa.ptr.is_null() || sb.ptr.is_null() {
        return false;
    }
    let mut diff: u8 = 0;
    for i in 0..sa.len {
        let ba = ptr::read_volatile(sa.ptr.add(i));
        let bb = ptr::read_volatile(sb.ptr.add(i));
        diff |= ba ^ bb;
    }
    compiler_fence(Ordering::SeqCst);
    diff == 0
}
