//! Demantoid Memory Engine (DME): cross-platform, compiler-hintable, lock-free slab & VM allocator.
//!
//! Replaces `libc` `malloc`/`calloc`/`realloc`/`free` for all Demantoid runtime objects
//! (`DmString`, `DmArray`, `DmRegion`, `DmPool`), while keeping C FFI allocations isolated
//! in `crate::ffi`.

pub mod engine;
mod heap;
pub mod os_vm;
pub mod profile;
mod segment;
pub mod size_class;

#[cfg(test)]
mod tests;

pub use engine::{
    dme_alloc, dme_alloc_zeroed, dme_free, dme_purge_thread, dme_realloc, dme_usable_size,
};
pub use os_vm::{os_page_size, os_vm_caps};
pub use profile::{dme_get_profile, dme_set_profile, DmeProfile};
pub use size_class::{
    dme_stats, size_to_class, AllocHint, DmeStats, MAX_LARGE_SIZE, MAX_SMALL_SIZE,
    NUM_SIZE_CLASSES, SEGMENT_SIZE, SIZE_CLASSES, SLICE_SIZE,
};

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

/// C-ABI export: sets the active DME runtime allocation profile (0..=3).
#[no_mangle]
pub extern "C" fn dm_rt_alloc_set_profile(profile: u8) {
    dme_set_profile(DmeProfile::from_u8(profile));
}

/// C-ABI export: returns the active DME runtime allocation profile (0..=3).
#[no_mangle]
pub extern "C" fn dm_rt_alloc_get_profile() -> u8 {
    dme_get_profile() as u8
}
