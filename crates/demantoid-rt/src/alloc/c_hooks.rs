//! C-ABI allocator hooks backed by DME (`dm_rt_dme_malloc`, `calloc`, `realloc`, `free`,
//! `usable_size`, `aligned_alloc`, `zalloc`/`zfree`) and thread-local `DmeScopedCTracker`
//! for verifying zero leaks across C library scopes (SQLite, OpenSSL, zlib, libpng, etc.).

use core::cell::Cell;
use core::ffi::c_void;
use core::ptr;

use super::engine::{dme_alloc, dme_alloc_zeroed, dme_free, dme_realloc, dme_usable_size};
use super::size_class::{AllocHint, MAX_SMALL_SIZE, SLICE_SIZE};

thread_local! {
    static TL_TRACKER_ACTIVE: Cell<bool> = const { Cell::new(false) };
    static TL_TRACKER_LIVE_COUNT: Cell<i64> = const { Cell::new(0) };
    static TL_TRACKER_LIVE_BYTES: Cell<i64> = const { Cell::new(0) };
}

#[inline]
fn tracker_record_alloc(usable: usize) {
    let _ = TL_TRACKER_ACTIVE.try_with(|active| {
        if active.get() {
            let _ = TL_TRACKER_LIVE_COUNT.try_with(|c| c.set(c.get() + 1));
            let _ = TL_TRACKER_LIVE_BYTES.try_with(|b| b.set(b.get() + usable as i64));
        }
    });
}

#[inline]
fn tracker_record_free(usable: usize) {
    let _ = TL_TRACKER_ACTIVE.try_with(|active| {
        if active.get() {
            let _ = TL_TRACKER_LIVE_COUNT.try_with(|c| c.set(c.get() - 1));
            let _ = TL_TRACKER_LIVE_BYTES.try_with(|b| b.set(b.get() - usable as i64));
        }
    });
}

#[inline]
fn tracker_record_realloc(old_usable: usize, new_usable: usize) {
    let _ = TL_TRACKER_ACTIVE.try_with(|active| {
        if active.get() {
            let delta = (new_usable as i64) - (old_usable as i64);
            let _ = TL_TRACKER_LIVE_BYTES.try_with(|b| b.set(b.get() + delta));
        }
    });
}

/// Begins a thread-local C allocator leak-tracking scope (resets counters to 0).
#[no_mangle]
pub extern "C" fn dm_rt_dme_tracker_begin() {
    let _ = TL_TRACKER_LIVE_COUNT.try_with(|c| c.set(0));
    let _ = TL_TRACKER_LIVE_BYTES.try_with(|b| b.set(0));
    let _ = TL_TRACKER_ACTIVE.try_with(|a| a.set(true));
}

/// Ends the active thread-local C allocator leak-tracking scope and returns live allocation count.
#[no_mangle]
pub extern "C" fn dm_rt_dme_tracker_end() -> i64 {
    let _ = TL_TRACKER_ACTIVE.try_with(|a| a.set(false));
    TL_TRACKER_LIVE_COUNT.try_with(Cell::get).unwrap_or(0)
}

/// Returns the current number of live C-hook allocations in the active tracking scope.
#[no_mangle]
pub extern "C" fn dm_rt_dme_tracker_live_count() -> i64 {
    TL_TRACKER_LIVE_COUNT.try_with(Cell::get).unwrap_or(0)
}

/// Returns the current usable bytes of live C-hook allocations in the active tracking scope.
#[no_mangle]
pub extern "C" fn dm_rt_dme_tracker_live_bytes() -> i64 {
    TL_TRACKER_LIVE_BYTES.try_with(Cell::get).unwrap_or(0)
}

/// C-ABI `malloc` backed by DME (>= 16-byte aligned, returns NULL on OOM, never aborts).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_malloc(size: usize) -> *mut c_void {
    let p = dme_alloc(size, AllocHint::General);
    if !p.is_null() {
        tracker_record_alloc(dme_usable_size(p));
    }
    p as *mut c_void
}

/// C-ABI `calloc` backed by DME (overflow-safe `checked_mul`, returns NULL on overflow/OOM).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_calloc(nmemb: usize, size: usize) -> *mut c_void {
    let Some(total) = nmemb.checked_mul(size) else {
        return ptr::null_mut();
    };
    let p = dme_alloc_zeroed(total, AllocHint::General);
    if !p.is_null() {
        tracker_record_alloc(dme_usable_size(p));
    }
    p as *mut c_void
}

/// C-ABI `realloc` backed by DME (preserves original block on OOM and returns NULL).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_realloc(ptr: *mut c_void, new_size: usize) -> *mut c_void {
    if ptr.is_null() {
        return dm_rt_dme_malloc(new_size);
    }
    if new_size == 0 {
        dm_rt_dme_free(ptr);
        return ptr::null_mut();
    }
    let old_usable = dme_usable_size(ptr as *const u8);
    let new_p = dme_realloc(ptr as *mut u8, new_size, AllocHint::General);
    if !new_p.is_null() {
        tracker_record_realloc(old_usable, dme_usable_size(new_p));
    }
    new_p as *mut c_void
}

/// C-ABI `free` backed by DME (NULL-safe).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_free(ptr: *mut c_void) {
    if ptr.is_null() {
        return;
    }
    let usable = dme_usable_size(ptr as *const u8);
    dme_free(ptr as *mut u8);
    tracker_record_free(usable);
}

/// C-ABI usable size query (matches `sqlite3_mem_methods::xSize` / `malloc_usable_size`).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_usable_size(ptr: *const c_void) -> usize {
    dme_usable_size(ptr as *const u8)
}

/// C-ABI `aligned_alloc(align, size)` backed by DME (power-of-two alignments up to 64 KiB).
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_aligned_alloc(align: usize, size: usize) -> *mut c_void {
    if align == 0 || !align.is_power_of_two() || align > SLICE_SIZE {
        return ptr::null_mut();
    }
    let req = if align <= 16 {
        size
    } else {
        let min_req = size.max(align);
        if min_req <= MAX_SMALL_SIZE {
            // Power-of-two small size classes (32..=32768) in 64 KiB slices are naturally aligned
            // to their class size, guaranteeing alignment >= `align`.
            min_req.checked_next_power_of_two().unwrap_or(MAX_SMALL_SIZE + 1)
        } else {
            // Large allocations (`> MAX_SMALL_SIZE`) start at 64 KiB slice boundaries (`SLICE_SIZE`).
            min_req
        }
    };
    let p = dme_alloc(req, AllocHint::General);
    if !p.is_null() {
        tracker_record_alloc(dme_usable_size(p));
    }
    p as *mut c_void
}

/// `zlib`-compatible `alloc_func`: `voidpf zalloc(voidpf opaque, uInt items, uInt size)`.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_zalloc(
    _opaque: *mut c_void,
    items: u32,
    size: u32,
) -> *mut c_void {
    dm_rt_dme_calloc(items as usize, size as usize)
}

/// `zlib`-compatible `free_func`: `void zfree(voidpf opaque, voidpf address)`.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_dme_zfree(_opaque: *mut c_void, address: *mut c_void) {
    dm_rt_dme_free(address);
}
