//! Top-level DME allocation API (`dme_alloc`, `dme_alloc_zeroed`, `dme_realloc`, `dme_free`,
//! `dme_usable_size`, `dme_purge_thread`).

use core::ptr;
use core::sync::atomic::Ordering;

use super::heap::with_tl_heap;
use super::os_vm::{os_hint_hugepage, os_page_size, os_remap_grow, round_up_to};
use super::segment::{
    alloc_huge, free_abandoned, free_huge, push_remote_free, SegmentHeader, ABANDONED_TID,
    DME_SEG_MAGIC, SEG_KIND_HUGE,
};
use super::size_class::{
    AllocHint, MAX_LARGE_SIZE, MAX_SMALL_SIZE, SEGMENT_SIZE, SLICE_SHIFT, STAT_MREMAP_GROWS,
};

/// Allocates `size` bytes (minimum 16-byte aligned) using the Demantoid Memory Engine.
#[inline]
pub unsafe fn dme_alloc(size: usize, hint: AllocHint) -> *mut u8 {
    let req = size.max(1);
    if req <= MAX_SMALL_SIZE {
        let is_scratch = matches!(hint, AllocHint::Scratch);
        if let Some(p) = with_tl_heap(|h| h.alloc_small(req, is_scratch)) {
            return p;
        }
        return alloc_huge(req);
    }
    if req <= MAX_LARGE_SIZE {
        let is_growable = matches!(hint, AllocHint::Growable);
        if let Some(p) = with_tl_heap(|h| h.alloc_large(req, is_growable)) {
            return p;
        }
        return alloc_huge(req);
    }
    alloc_huge(req)
}

/// Allocates `size` zero-initialized bytes.
#[inline]
pub unsafe fn dme_alloc_zeroed(size: usize, hint: AllocHint) -> *mut u8 {
    let req = size.max(1);
    if req > MAX_LARGE_SIZE {
        // OS anonymous mappings (`mmap` / `VirtualAlloc`) are already guaranteed zero-filled.
        return alloc_huge(req);
    }
    let p = dme_alloc(req, hint);
    if !p.is_null() {
        ptr::write_bytes(p, 0, req);
    }
    p
}

/// Returns the usable capacity in bytes of a DME-allocated pointer (`0` if null).
#[inline]
pub unsafe fn dme_usable_size(ptr: *const u8) -> usize {
    if ptr.is_null() {
        return 0;
    }
    let seg = SegmentHeader::from_ptr(ptr);
    debug_assert_eq!((*seg).magic, DME_SEG_MAGIC);
    if (*seg).kind == SEG_KIND_HUGE {
        return (*seg).huge_usable_size;
    }
    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    (*seg).pages[slice_idx].block_size as usize
}

/// Frees a pointer previously returned by `dme_alloc` / `dme_alloc_zeroed` / `dme_realloc`.
#[inline(always)]
pub unsafe fn dme_free(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    let seg = SegmentHeader::from_ptr(ptr);
    debug_assert_eq!((*seg).magic, DME_SEG_MAGIC);

    // Single-comparison fast path: `owner_tid == h.tid` simultaneously rules out Huge (0),
    // Abandoned (u64::MAX), and Remote (other_tid != h.tid)!
    let owner = (*seg).owner_tid.load(Ordering::Relaxed);
    let local_done = with_tl_heap(|h| {
        if h.tid == owner {
            h.free_local(seg, ptr);
            true
        } else {
            false
        }
    })
    .unwrap_or(false);
    if local_done {
        return;
    }
    dme_free_slow(seg, ptr, owner);
}

#[cold]
#[inline(never)]
unsafe fn dme_free_slow(seg: *mut SegmentHeader, ptr: *mut u8, owner: u64) {
    if (*seg).kind == SEG_KIND_HUGE {
        free_huge(seg);
        return;
    }
    if owner == ABANDONED_TID {
        free_abandoned(seg, ptr);
        return;
    }
    // Cross-thread remote free: lock-free MPSC push; NEVER touch `seg` after CAS!
    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    push_remote_free(&(*seg).pages[slice_idx], ptr);
}

/// Resizes a DME allocation, avoiding copies when the current size class or OS `mremap` fits.
pub unsafe fn dme_realloc(ptr: *mut u8, new_size: usize, hint: AllocHint) -> *mut u8 {
    if ptr.is_null() {
        return dme_alloc(new_size, hint);
    }
    if new_size == 0 {
        dme_free(ptr);
        return ptr::null_mut();
    }

    let seg = SegmentHeader::from_ptr(ptr);
    debug_assert_eq!((*seg).magic, DME_SEG_MAGIC);

    if (*seg).kind == SEG_KIND_HUGE {
        let old_usable = (*seg).huge_usable_size;
        if new_size <= old_usable && new_size > MAX_LARGE_SIZE / 2 {
            return ptr;
        }
        if new_size > old_usable {
            let ps = os_page_size();
            let data_off = (*seg).huge_data_offset;
            let old_total = (*seg).huge_total_size;
            if let Some(raw_new_total) = data_off.checked_add(new_size) {
                let new_total = round_up_to(raw_new_total, ps);
                let remapped = os_remap_grow(seg as *mut u8, old_total, new_total, SEGMENT_SIZE);
                if !remapped.is_null() {
                    STAT_MREMAP_GROWS.fetch_add(1, Ordering::Relaxed);
                    let new_seg = remapped as *mut SegmentHeader;
                    (*new_seg).huge_total_size = new_total;
                    (*new_seg).huge_usable_size = new_total - data_off;
                    os_hint_hugepage(remapped, new_total);
                    return remapped.add(data_off);
                }
            }
        }
        let new_ptr = dme_alloc(new_size, hint);
        if new_ptr.is_null() {
            return ptr::null_mut();
        }
        ptr::copy_nonoverlapping(ptr, new_ptr, old_usable.min(new_size));
        free_huge(seg);
        return new_ptr;
    }

    let old_usable = dme_usable_size(ptr);
    if new_size <= old_usable && (old_usable <= 4096 || new_size * 4 >= old_usable) {
        return ptr;
    }

    // Zero-copy in-place slice expansion for local Large allocations within the same 2 MiB segment.
    if new_size > old_usable && new_size <= MAX_LARGE_SIZE {
        let owner = (*seg).owner_tid.load(Ordering::Relaxed);
        if owner != ABANDONED_TID {
            let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
            let grew = with_tl_heap(|h| {
                h.tid == owner && h.try_grow_large_in_place(seg, slice_idx, new_size)
            })
            .unwrap_or(false);
            if grew {
                return ptr;
            }
        }
    }

    let new_ptr = dme_alloc(new_size, hint);
    if new_ptr.is_null() {
        return ptr::null_mut();
    }
    ptr::copy_nonoverlapping(ptr, new_ptr, old_usable.min(new_size));
    dme_free(ptr);
    new_ptr
}

/// Immediately purges empty slices and releases empty segments on the calling thread.
pub fn dme_purge_thread() {
    unsafe {
        let _ = with_tl_heap(|h| h.purge());
    }
}
