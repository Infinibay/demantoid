//! `DmArray` generic dynamic array and pointer-ABI shims.

use core::ffi::c_void;
use core::ptr;

use crate::alloc::{dme_alloc, dme_alloc_zeroed, dme_free, dme_realloc, AllocHint};
use crate::mem::{
    dm_array_oob_abort, dm_checked_add_size, dm_checked_mul_size, dm_grow_cap, dm_oom_abort,
};
use crate::string::DmStr;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct DmArray {
    pub data: *mut u8,
    pub len: usize,
    pub cap: usize,
    pub elem_size: usize,
}

#[no_mangle]
pub extern "C" fn dm_array_new(elem_size: usize) -> DmArray {
    DmArray {
        data: ptr::null_mut(),
        len: 0,
        cap: 0,
        elem_size: if elem_size != 0 { elem_size } else { 1 },
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_with_capacity(elem_size: usize, cap: usize) -> DmArray {
    let es = if elem_size != 0 { elem_size } else { 1 };
    let bytes = dm_checked_mul_size(cap, es, "dm_array_with_capacity");
    let data = if cap != 0 {
        let p = dme_alloc(bytes, AllocHint::Growable);
        if p.is_null() {
            dm_oom_abort("dm_array_with_capacity");
        }
        p
    } else {
        ptr::null_mut()
    };
    DmArray {
        data,
        len: 0,
        cap,
        elem_size: es,
    }
}

#[inline(never)]
#[cold]
unsafe fn dm_array_grow(arr: &mut DmArray) {
    let min_cap = dm_checked_add_size(arr.cap, 1, "dm_array_grow");
    let new_cap = dm_grow_cap(arr.cap, min_cap, 8, "dm_array_grow");
    let bytes = dm_checked_mul_size(new_cap, arr.elem_size, "dm_array_grow");
    let nd = dme_realloc(arr.data, bytes, AllocHint::Growable);
    if nd.is_null() {
        dm_oom_abort("dm_array_grow");
    }
    arr.data = nd;
    arr.cap = new_cap;
}

/// Cold out-of-line growth helper for inline `Array.push!` fast paths.
/// Ensures `arr.cap > arr.len` without touching `arr.len` or staging the element via stack.
#[no_mangle]
#[inline(never)]
#[cold]
pub unsafe extern "C" fn dm_rt_array_grow_one(a: *mut DmArray) {
    if a.is_null() {
        return;
    }
    let arr = &mut *a;
    if arr.elem_size == 0 {
        arr.elem_size = 1;
    }
    if arr.len >= arr.cap {
        dm_array_grow(arr);
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_push(a: *mut DmArray, elem: *const c_void) {
    if a.is_null() || elem.is_null() {
        return;
    }
    let arr = &mut *a;
    let len = arr.len;
    let es = if arr.elem_size != 0 { arr.elem_size } else { 1 };
    arr.elem_size = es;
    let mut src = elem as *const u8;
    if len == arr.cap {
        // Guard against self-aliasing (pushing an element that lives inside `arr.data`).
        let self_offset = if !arr.data.is_null() && arr.cap > 0 {
            let start = arr.data as usize;
            let end = start.saturating_add(arr.cap.saturating_mul(es));
            let s = src as usize;
            if s >= start && s < end {
                Some(s - start)
            } else {
                None
            }
        } else {
            None
        };
        dm_array_grow(arr);
        if let Some(off) = self_offset {
            src = arr.data.add(off);
        }
    }
    let dst = arr.data.add(len * es);
    ptr::copy_nonoverlapping(src, dst, es);
    arr.len = len + 1;
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_pop(a: *mut DmArray, out_elem: *mut c_void) -> bool {
    let arr = &mut *a;
    if arr.len == 0 {
        return false;
    }
    let len = arr.len - 1;
    arr.len = len;
    if !out_elem.is_null() {
        let es = arr.elem_size;
        let src = arr.data.add(len * es);
        ptr::copy_nonoverlapping(src, out_elem as *mut u8, es);
    }
    true
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_get_ptr(a: *const DmArray, idx: usize) -> *mut c_void {
    let arr = &*a;
    if idx >= arr.len {
        dm_array_oob_abort(idx, arr.len);
    }
    arr.data.add(idx * arr.elem_size) as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_len(a: *const DmArray) -> usize {
    (*a).len
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_clear(a: *mut DmArray) {
    (*a).len = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_reverse(a: *mut DmArray) {
    let arr = &mut *a;
    let len = arr.len;
    if len <= 1 {
        return;
    }
    let es = arr.elem_size;
    let half = len / 2;
    let data = arr.data;
    if es <= 64 {
        let mut tmp = [0u8; 64];
        for i in 0..half {
            let pi = data.add(i * es);
            let pj = data.add((len - 1 - i) * es);
            ptr::copy_nonoverlapping(pi, tmp.as_mut_ptr(), es);
            ptr::copy_nonoverlapping(pj, pi, es);
            ptr::copy_nonoverlapping(tmp.as_ptr(), pj, es);
        }
        return;
    }
    let tmp = dme_alloc(es, AllocHint::Scratch);
    if tmp.is_null() {
        crate::io::raw_abort();
    }
    for i in 0..half {
        let pi = data.add(i * es);
        let pj = data.add((len - 1 - i) * es);
        ptr::copy_nonoverlapping(pi, tmp, es);
        ptr::copy_nonoverlapping(pj, pi, es);
        ptr::copy_nonoverlapping(tmp, pj, es);
    }
    dme_free(tmp);
}

#[no_mangle]
pub unsafe extern "C" fn dm_array_free(a: *mut DmArray) {
    let arr = &mut *a;
    dme_free(arr.data);
    arr.data = ptr::null_mut();
    arr.len = 0;
    arr.cap = 0;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_new(out: *mut DmArray, elem_size: usize) {
    *out = dm_array_new(elem_size);
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_with_capacity(
    out: *mut DmArray,
    elem_size: usize,
    cap: usize,
) {
    *out = dm_array_with_capacity(elem_size, cap);
}

#[repr(C, align(64))]
struct EmptyArraySentinel([u8; 64]);

/// 64-byte aligned `.bss` sentinel returned by `dm_rt_array_c_ptr` for empty arrays (`len == 0`)
/// so C APIs (`memcpy`/`memcmp`/`sqlite3_bind_blob`) never receive `NULL` (avoiding C UB / SQL NULL).
static mut DM_ARRAY_EMPTY_SENTINEL: EmptyArraySentinel = EmptyArraySentinel([0u8; 64]);

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_data_ptr(a: *mut DmArray) -> *mut c_void {
    if a.is_null() {
        ptr::null_mut()
    } else {
        (*a).data as *mut c_void
    }
}

/// C-FFI-safe data pointer: returns a non-null 64-byte aligned `.bss` sentinel when the array
/// is empty or unallocated, preventing C undefined behavior on zero-length borrows.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_c_ptr(a: *mut DmArray) -> *mut c_void {
    if a.is_null() || (*a).data.is_null() || (*a).len == 0 {
        ptr::addr_of_mut!(DM_ARRAY_EMPTY_SENTINEL) as *mut c_void
    } else {
        (*a).data as *mut c_void
    }
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_resize_u8(a: *mut DmArray, new_len: usize) {
    if a.is_null() {
        return;
    }
    let arr = &mut *a;
    if arr.elem_size == 0 {
        arr.elem_size = 1;
    }
    if new_len > arr.cap {
        let new_cap = dm_grow_cap(arr.cap, new_len, 16, "dm_rt_array_resize_u8");
        let bytes = dm_checked_mul_size(new_cap, arr.elem_size, "dm_rt_array_resize_u8");
        let nd = dme_realloc(arr.data, bytes, AllocHint::Growable);
        if nd.is_null() {
            dm_oom_abort("dm_rt_array_resize_u8");
        }
        arr.data = nd;
        arr.cap = new_cap;
    }
    if new_len > arr.len && !arr.data.is_null() {
        ptr::write_bytes(
            arr.data.add(arr.len * arr.elem_size),
            0,
            (new_len - arr.len) * arr.elem_size,
        );
    }
    arr.len = new_len;
}

#[no_mangle]
pub unsafe extern "C" fn dm_rt_bytes_to_array(out: *mut DmArray, b: *const DmStr) {
    if out.is_null() {
        return;
    }
    let len = if !b.is_null() && !(*b).ptr.is_null() {
        (*b).len
    } else {
        0
    };
    *out = dm_array_with_capacity(1, len);
    if len > 0 && !(*out).data.is_null() {
        ptr::copy_nonoverlapping((*b).ptr, (*out).data, len);
        (*out).len = len;
    }
}

/// Allocate a zero-initialized `DmArray` of `len` elements of size `elem_size` using `calloc`
/// (OS zero-pages for large buffers). Aborts on size overflow or OOM.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_filled_zero(
    out: *mut DmArray,
    elem_size: usize,
    len: usize,
) {
    if out.is_null() {
        return;
    }
    let es = if elem_size != 0 { elem_size } else { 1 };
    let bytes = dm_checked_mul_size(len, es, "dm_rt_array_filled_zero");
    if len == 0 {
        *out = DmArray {
            data: ptr::null_mut(),
            len: 0,
            cap: 0,
            elem_size: es,
        };
        return;
    }
    let p = dme_alloc_zeroed(bytes, AllocHint::Growable);
    if p.is_null() {
        dm_oom_abort("dm_rt_array_filled_zero");
    }
    *out = DmArray {
        data: p,
        len,
        cap: len,
        elem_size: es,
    };
}

/// Append `src_len` bytes from `src_ptr` onto an `Array[UInt8]` using a single capacity growth
/// and bulk `memcpy`, safely handling self-aliasing (e.g. `arr.extend_bytes!(arr.as_bytes)`).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_array_extend_bytes(
    arr: *mut DmArray,
    src_ptr: *const u8,
    src_len: usize,
) {
    if arr.is_null() || src_len == 0 || src_ptr.is_null() {
        return;
    }
    let a = &mut *arr;
    if a.elem_size == 0 {
        a.elem_size = 1;
    }
    let old_len = a.len;
    let new_len = dm_checked_add_size(old_len, src_len, "dm_rt_array_extend_bytes");
    let mut src = src_ptr;
    let self_offset = if !a.data.is_null() && a.cap > 0 {
        let start = a.data as usize;
        let end = start.saturating_add(a.cap);
        let s = src as usize;
        if s >= start && s < end {
            Some(s - start)
        } else {
            None
        }
    } else {
        None
    };
    if new_len > a.cap {
        let new_cap = dm_grow_cap(a.cap, new_len, 16, "dm_rt_array_extend_bytes");
        let nd = dme_realloc(a.data, new_cap, AllocHint::Growable);
        if nd.is_null() {
            dm_oom_abort("dm_rt_array_extend_bytes");
        }
        a.data = nd;
        a.cap = new_cap;
        if let Some(off) = self_offset {
            src = a.data.add(off);
        }
    }
    let dst = a.data.add(old_len);
    if self_offset.is_some() {
        ptr::copy(src, dst, src_len);
    } else {
        ptr::copy_nonoverlapping(src, dst, src_len);
    }
    a.len = new_len;
}
