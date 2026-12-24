//! Cross-platform OS Virtual Memory PAL (`os_vm`) and runtime kernel capability probing (`OsVmCaps`).

use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as imp;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
use macos as imp;

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
use windows as imp;

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
mod posix;
#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
use posix as imp;

/// Default OS virtual page size for the compilation target.
/// Apple Silicon (`aarch64-apple-darwin`) uses 16 KiB pages; x86_64 Linux/macOS/Windows use 4 KiB.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
pub const TARGET_PAGE_SIZE: usize = 16 * 1024;

#[cfg(not(all(target_os = "macos", target_arch = "aarch64")))]
pub const TARGET_PAGE_SIZE: usize = 4 * 1024;

// Runtime kernel capability bitflags
pub const CAP_MREMAP: u32 = 1 << 0;
pub const CAP_MADV_FREE: u32 = 1 << 1;
pub const CAP_MADV_DONTNEED: u32 = 1 << 2;
pub const CAP_MADV_FREE_REUSABLE: u32 = 1 << 3;
pub const CAP_MADV_HUGEPAGE: u32 = 1 << 4;
pub const CAP_MADV_COLLAPSE: u32 = 1 << 5;
pub const CAP_MADV_POPULATE_WRITE: u32 = 1 << 6;
pub const CAP_VIRTUAL_ALLOC2: u32 = 1 << 7;
pub const CAP_DISCARD_VIRTUAL_MEM: u32 = 1 << 8;

const CAPS_UNINIT: u32 = u32::MAX;
static CACHED_CAPS: AtomicU32 = AtomicU32::new(CAPS_UNINIT);
static CACHED_PAGE_SIZE: AtomicUsize = AtomicUsize::new(0);

/// Returns the runtime OS page size (cached after first query).
#[inline]
pub fn os_page_size() -> usize {
    let cached = CACHED_PAGE_SIZE.load(Ordering::Relaxed);
    if cached != 0 {
        return cached;
    }
    let detected = imp::detect_page_size().max(TARGET_PAGE_SIZE);
    CACHED_PAGE_SIZE.store(detected, Ordering::Relaxed);
    detected
}

/// Returns the cached runtime kernel virtual-memory capability bitmask (`CAP_*`).
#[inline]
pub fn os_vm_caps() -> u32 {
    let cached = CACHED_CAPS.load(Ordering::Relaxed);
    if cached != CAPS_UNINIT {
        return cached;
    }
    let probed = imp::probe_os_vm_caps();
    CACHED_CAPS.store(probed, Ordering::Relaxed);
    probed
}

#[inline]
pub fn round_up_to(val: usize, align: usize) -> usize {
    debug_assert!(align.is_power_of_two());
    let mask = align - 1;
    val.saturating_add(mask) & !mask
}

/// Allocates `size` bytes aligned to `align` directly from the OS VM subsystem (zero-filled).
#[inline]
pub unsafe fn os_alloc_aligned_rw(size: usize, align: usize) -> *mut u8 {
    imp::alloc_aligned_rw(size, align)
}

/// Commits / marks a previously decommitted range as active again.
#[inline]
pub unsafe fn os_commit(ptr: *mut u8, size: usize) -> bool {
    imp::commit(ptr, size)
}

/// Pre-faults pages for write to eliminate minor page-fault latency spikes.
#[inline]
#[allow(dead_code)]
pub unsafe fn os_populate_write(ptr: *mut u8, size: usize) {
    imp::populate_write(ptr, size);
}

/// Lazily advises the OS that physical pages can be reclaimed under memory pressure.
#[inline]
pub unsafe fn os_decommit_lazy(ptr: *mut u8, size: usize) {
    imp::decommit_lazy(ptr, size);
}

/// Immediately returns physical backing pages to the OS to drop process RSS.
#[inline]
pub unsafe fn os_decommit_immediate(ptr: *mut u8, size: usize) {
    imp::decommit_immediate(ptr, size);
}

/// Completely unmaps / releases a virtual address range back to the OS.
#[inline]
pub unsafe fn os_release(ptr: *mut u8, size: usize) {
    imp::release(ptr, size);
}

/// Advises the OS to back a large (>= 2 MiB) mapping with Huge Pages / THP.
#[inline]
pub unsafe fn os_hint_hugepage(ptr: *mut u8, size: usize) {
    imp::hint_hugepage(ptr, size);
}

/// Attempts zero-copy kernel remapping to grow a mapping while preserving `req_align`.
/// Returns null if unsupported or if growing failed before modifying `ptr`.
#[inline]
pub unsafe fn os_remap_grow(
    ptr: *mut u8,
    old_size: usize,
    new_size: usize,
    req_align: usize,
) -> *mut u8 {
    imp::remap_grow(ptr, old_size, new_size, req_align)
}
