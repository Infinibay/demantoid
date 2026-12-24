//! Demantoid Memory Engine (DME): cross-platform, compiler-hintable, lock-free slab & VM allocator.
//!
//! Replaces `libc` `malloc`/`calloc`/`realloc`/`free` for all Demantoid runtime objects
//! (`DmString`, `DmArray`, `DmRegion`, `DmPool`), while keeping C FFI allocations isolated
//! in `crate::ffi` and providing O(1) cross-allocator ownership checks (`dme_owns_ptr`)
//! and C-ABI allocator hooks (`dm_rt_dme_*`).

pub mod c_hooks;
pub mod engine;
mod heap;
pub mod os_vm;
pub mod profile;
pub mod registry;
mod segment;
pub mod size_class;

#[cfg(test)]
mod tests;

use core::ffi::c_void;

pub use c_hooks::{
    dm_rt_dme_aligned_alloc, dm_rt_dme_calloc, dm_rt_dme_free, dm_rt_dme_malloc, dm_rt_dme_realloc,
    dm_rt_dme_tracker_begin, dm_rt_dme_tracker_end, dm_rt_dme_tracker_live_bytes,
    dm_rt_dme_tracker_live_count, dm_rt_dme_usable_size, dm_rt_dme_zalloc, dm_rt_dme_zfree,
};
pub use engine::{
    dme_alloc, dme_alloc_zeroed, dme_free, dme_purge_thread, dme_realloc, dme_usable_size,
};
pub use os_vm::{os_page_size, os_vm_caps};
pub use profile::{dme_check_enabled, dme_get_profile, dme_is_debug, dme_set_profile, DmeProfile};
pub use registry::{
    dme_owns_ptr, dme_ptr_kind, PTR_KIND_FOREIGN, PTR_KIND_HUGE_CONT, PTR_KIND_HUGE_HEAD,
    PTR_KIND_NORMAL,
};
pub use size_class::{
    dme_stats, size_to_class, AllocHint, DmeStats, MAX_LARGE_SIZE, MAX_SMALL_SIZE,
    NUM_SIZE_CLASSES, SEGMENT_SIZE, SIZE_CLASSES, SLICE_SIZE,
};

/// C-ABI export: returns `1` if `p` lies inside any DME-owned segment, `0` otherwise.
/// Safe to call on any arbitrary or unmapped pointer (O(1) lock-free radix lookup).
#[no_mangle]
pub extern "C" fn dm_rt_dme_owns_ptr(p: *const c_void) -> u8 {
    u8::from(dme_owns_ptr(p as *const u8))
}

/// C-ABI export: returns the 2-bit DME ownership kind (`0=FOREIGN`, `1=NORMAL`, `2=HUGE_HEAD`, `3=HUGE_CONT`).
#[no_mangle]
pub extern "C" fn dm_rt_dme_ptr_kind(p: *const c_void) -> u8 {
    dme_ptr_kind(p as *const u8)
}

/// C-ABI export: returns the cached OS virtual-memory capability bitmask (`CAP_*`).
#[no_mangle]
pub extern "C" fn dm_rt_alloc_caps() -> u32 {
    os_vm_caps()
}

/// C-ABI export: purges empty cached pages and releases idle segments on the current thread.
#[no_mangle]
pub extern "C" fn dm_rt_alloc_purge() {
    dme_purge_thread();
}

/// C-ABI export: writes a snapshot of global DME allocator statistics into `out`.
#[no_mangle]
pub unsafe extern "C" fn dm_rt_alloc_stats(out: *mut DmeStats) {
    if !out.is_null() {
        *out = dme_stats();
    }
}

/// C-ABI export: sets the active DME runtime allocation profile (0..=4).
#[no_mangle]
pub extern "C" fn dm_rt_alloc_set_profile(profile: u8) {
    dme_set_profile(DmeProfile::from_u8(profile));
}

/// C-ABI export: returns the active DME runtime allocation profile (0..=4).
#[no_mangle]
pub extern "C" fn dm_rt_alloc_get_profile() -> u8 {
    dme_get_profile() as u8
}
