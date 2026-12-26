//! Immutable acyclic atomic reference-counted smart pointer (`Shared[T]`).
//!
//! Backed by DME (`AllocHint::Immutable`) with lock-free atomic reference counting
//! (`Ordering::Relaxed` on retain, `Ordering::AcqRel` + `Acquire` fence on release).

use core::mem::{align_of, size_of};
use core::ptr;
use core::sync::atomic::{fence, AtomicU64, Ordering};

use crate::alloc::{dme_alloc, dme_free, AllocHint};
use crate::mem::{dm_checked_add_size, dm_oom_abort};

#[repr(C)]
struct DmSharedHeader {
    rc: AtomicU64,
    payload_offset: usize,
    drop_fn: Option<unsafe extern "C" fn(*mut u8)>,
}

/// Allocates a new `Shared[T]` box on DME, initializes `rc = 1`, copies `elem_size` bytes
/// from `data_ptr` into the aligned payload, and returns an opaque pointer to the header.
#[no_mangle]
pub unsafe extern "C" fn dm_shared_new(
    data_ptr: *const u8,
    elem_size: usize,
    elem_align: usize,
    drop_fn: Option<unsafe extern "C" fn(*mut u8)>,
) -> *mut u8 {
    let hdr_size = size_of::<DmSharedHeader>();
    let eff_align = elem_align.max(align_of::<DmSharedHeader>()).max(1);
    let align_mask = eff_align.saturating_sub(1);
    let payload_offset = dm_checked_add_size(hdr_size, align_mask, "Shared.new") & !align_mask;
    let total_size = dm_checked_add_size(payload_offset, elem_size, "Shared.new");

    let raw = dme_alloc(total_size.max(hdr_size), AllocHint::Immutable);
    if raw.is_null() {
        dm_oom_abort("Shared.new");
    }

    ptr::write(
        raw as *mut DmSharedHeader,
        DmSharedHeader {
            rc: AtomicU64::new(1),
            payload_offset,
            drop_fn,
        },
    );

    if elem_size > 0 && !data_ptr.is_null() {
        ptr::copy_nonoverlapping(data_ptr, raw.add(payload_offset), elem_size);
    }

    raw
}

/// Atomically increments the strong reference count in O(1) and returns the same pointer.
#[no_mangle]
pub unsafe extern "C" fn dm_shared_retain(ptr: *mut u8) -> *mut u8 {
    if !ptr.is_null() {
        let hdr = &*(ptr as *const DmSharedHeader);
        let prev = hdr.rc.fetch_add(1, Ordering::Relaxed);
        if prev == 0 || prev >= (u64::MAX / 2) {
            std::process::abort();
        }
    }
    ptr
}

/// Atomically decrements the strong reference count; when it reaches 0, runs `drop_fn`
/// (if present) on the payload and frees the allocation via DME.
#[no_mangle]
pub unsafe extern "C" fn dm_shared_release(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    let hdr = &*(ptr as *const DmSharedHeader);
    if hdr.rc.fetch_sub(1, Ordering::Release) == 1 {
        fence(Ordering::Acquire);
        let payload_offset = hdr.payload_offset;
        let drop_fn = hdr.drop_fn;
        if let Some(df) = drop_fn {
            df(ptr.add(payload_offset));
        }
        dme_free(ptr);
    }
}

/// Returns a pointer to the immutable payload inside a `Shared[T]` box.
#[no_mangle]
pub unsafe extern "C" fn dm_shared_get_ptr(ptr: *mut u8) -> *const u8 {
    if ptr.is_null() {
        return ptr::null();
    }
    let hdr = &*(ptr as *const DmSharedHeader);
    ptr.add(hdr.payload_offset)
}

/// Returns the current strong reference count (`Acquire` load).
#[no_mangle]
pub unsafe extern "C" fn dm_shared_strong_count(ptr: *mut u8) -> i64 {
    if ptr.is_null() {
        return 0;
    }
    let hdr = &*(ptr as *const DmSharedHeader);
    hdr.rc.load(Ordering::Acquire) as i64
}

/// Returns `true` if two `Shared[T]` handles refer to the exact same allocation.
#[no_mangle]
pub unsafe extern "C" fn dm_shared_ptr_eq(a: *mut u8, b: *mut u8) -> bool {
    a == b
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::sync::atomic::AtomicI64;

    static DROP_COUNTER: AtomicI64 = AtomicI64::new(0);

    unsafe extern "C" fn test_drop_i64(p: *mut u8) {
        let v = *(p as *const i64);
        DROP_COUNTER.fetch_add(v, Ordering::SeqCst);
    }

    #[test]
    fn shared_arc_lifecycle_and_drop() {
        DROP_COUNTER.store(0, Ordering::SeqCst);
        let val: i64 = 42;
        unsafe {
            let s1 = dm_shared_new(
                &val as *const i64 as *const u8,
                size_of::<i64>(),
                align_of::<i64>(),
                Some(test_drop_i64),
            );
            assert_eq!(dm_shared_strong_count(s1), 1);
            assert_eq!(*(dm_shared_get_ptr(s1) as *const i64), 42);

            let s2 = dm_shared_retain(s1);
            assert!(dm_shared_ptr_eq(s1, s2));
            assert_eq!(dm_shared_strong_count(s1), 2);

            dm_shared_release(s1);
            assert_eq!(dm_shared_strong_count(s2), 1);
            assert_eq!(DROP_COUNTER.load(Ordering::SeqCst), 0);

            dm_shared_release(s2);
            assert_eq!(DROP_COUNTER.load(Ordering::SeqCst), 42);
        }
    }
}
