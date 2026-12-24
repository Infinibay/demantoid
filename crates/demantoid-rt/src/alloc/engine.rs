//! Top-level DME allocation API (`dme_alloc`, `dme_alloc_zeroed`, `dme_realloc`, `dme_free`,
//! `dme_usable_size`, `dme_purge_thread`).

use core::ptr;
use core::sync::atomic::Ordering;

use super::heap::{with_tl_heap, POISON_ALLOC, POISON_FREE};
use super::os_vm::{os_hint_hugepage, os_page_size, os_remap_grow, round_up_to};
use super::profile::{dme_check_enabled, dme_is_debug};
use super::registry::{
    dme_ptr_kind, register_huge_segment, unregister_huge_segment, PTR_KIND_FOREIGN,
    PTR_KIND_HUGE_CONT, PTR_KIND_HUGE_HEAD, PTR_KIND_NORMAL,
};
use super::segment::{
    alloc_huge, free_abandoned, free_huge, push_remote_free, SegmentHeader, ABANDONED_TID,
    CLASS_LARGE, DME_SEG_MAGIC, SEG_KIND_HUGE,
};
use super::size_class::{
    AllocHint, MAX_LARGE_SIZE, MAX_SMALL_SIZE, SEGMENT_SIZE, SLICE_SHIFT, STAT_MREMAP_GROWS,
};

#[cold]
#[inline(never)]
unsafe fn debug_record_alloc(ptr: *mut u8, req: usize, poison: bool) {
    if ptr.is_null() {
        return;
    }
    let seg = SegmentHeader::from_ptr(ptr);
    if (*seg).kind != SEG_KIND_HUGE {
        let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
        let page = &(*seg).pages[slice_idx];
        let blk_idx = if page.class_idx == CLASS_LARGE {
            0
        } else {
            let bs = page.block_size as usize;
            ((ptr as usize) - (page.slice_base as usize))
                .checked_div(bs)
                .unwrap_or(0)
        };
        (*seg).debug_mark_alloc(slice_idx, blk_idx);
    }
    if poison {
        ptr::write_bytes(ptr, POISON_ALLOC, req);
    }
}

/// Allocates `size` bytes (minimum 16-byte aligned) using the Demantoid Memory Engine.
#[inline]
pub unsafe fn dme_alloc(size: usize, hint: AllocHint) -> *mut u8 {
    let req = size.max(1);
    let p = if req <= MAX_SMALL_SIZE {
        let is_scratch = matches!(hint, AllocHint::Scratch);
        if let Some(p) = with_tl_heap(|h| h.alloc_small(req, is_scratch)) {
            p
        } else {
            alloc_huge(req)
        }
    } else if req <= MAX_LARGE_SIZE {
        let is_growable = matches!(hint, AllocHint::Growable);
        if let Some(p) = with_tl_heap(|h| h.alloc_large(req, is_growable)) {
            p
        } else {
            alloc_huge(req)
        }
    } else {
        alloc_huge(req)
    };
    if dme_is_debug() && !p.is_null() {
        debug_record_alloc(p, req, true);
    }
    p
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
    if dme_check_enabled() {
        let kind = dme_ptr_kind(ptr);
        if kind != PTR_KIND_NORMAL && kind != PTR_KIND_HUGE_HEAD {
            return 0;
        }
    }
    let seg = SegmentHeader::from_ptr(ptr);
    debug_assert_eq!((*seg).magic, DME_SEG_MAGIC);
    if (*seg).kind == SEG_KIND_HUGE {
        return (*seg).huge_usable_size;
    }
    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    (*seg).pages[slice_idx].block_size as usize
}

#[cold]
#[inline(never)]
unsafe fn dme_free_debug_checked(ptr: *mut u8) {
    let kind = dme_ptr_kind(ptr);
    if kind == PTR_KIND_FOREIGN || kind == PTR_KIND_HUGE_CONT {
        eprintln!(
            "[DME FFI TRAP] attempted dme_free on non-DME or interior huge pointer {ptr:p} (kind={kind})"
        );
        std::process::abort();
    }
    let seg = SegmentHeader::from_ptr(ptr);
    if (*seg).magic != DME_SEG_MAGIC {
        eprintln!("[DME FFI TRAP] corrupted or non-DME segment header at {seg:p} for {ptr:p}");
        std::process::abort();
    }
    if (*seg).kind == SEG_KIND_HUGE {
        let expected = (seg as usize) + (*seg).huge_data_offset;
        if (ptr as usize) != expected {
            eprintln!(
                "[DME DEBUG TRAP] interior pointer free on huge segment: ptr={ptr:p}, base=0x{expected:x}"
            );
            std::process::abort();
        }
        free_huge(seg);
        return;
    }

    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    if slice_idx == 0 || ((*seg).slice_bitmap & (1u32 << slice_idx)) == 0 {
        eprintln!(
            "[DME DEBUG TRAP] invalid or already-freed slice {slice_idx} for ptr {ptr:p}"
        );
        std::process::abort();
    }
    let page = &(*seg).pages[slice_idx];
    let (blk_idx, poison_len) = if page.class_idx == CLASS_LARGE {
        let base = SegmentHeader::slice_base(seg, slice_idx);
        if ptr != base {
            eprintln!(
                "[DME DEBUG TRAP] interior pointer free on large slice: ptr={ptr:p}, base={base:p}"
            );
            std::process::abort();
        }
        (0usize, page.block_size as usize)
    } else {
        let bs = page.block_size as usize;
        let off = (ptr as usize).wrapping_sub(page.slice_base as usize);
        if bs == 0 || !off.is_multiple_of(bs) {
            eprintln!(
                "[DME DEBUG TRAP] misaligned/interior pointer free on small slice: ptr={ptr:p}, block_size={bs}"
            );
            std::process::abort();
        }
        (off / bs, bs)
    };

    if dme_is_debug() && !(*seg).debug_check_and_clear_alloc(slice_idx, blk_idx) {
        eprintln!("[DME DEBUG TRAP] double-free detected at {ptr:p}");
        std::process::abort();
    }

    let is_debug = dme_is_debug();
    if is_debug && poison_len > 0 {
        ptr::write_bytes(ptr, POISON_FREE, poison_len);
    }

    let owner = (*seg).owner_tid.load(Ordering::Acquire);
    let local_done = with_tl_heap(|h| {
        if h.tid == owner {
            if is_debug {
                h.push_quarantine(ptr);
            } else {
                h.free_local(seg, ptr);
            }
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

/// Frees a pointer previously returned by `dme_alloc` / `dme_alloc_zeroed` / `dme_realloc`.
#[inline(always)]
pub unsafe fn dme_free(ptr: *mut u8) {
    if ptr.is_null() {
        return;
    }
    if dme_check_enabled() {
        dme_free_debug_checked(ptr);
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
    // Always verify DME ownership on the cold path (~1-2 ns, 0 cost on fast path).
    let kind = dme_ptr_kind(ptr);
    if kind == PTR_KIND_FOREIGN || kind == PTR_KIND_HUGE_CONT {
        eprintln!(
            "[DME FFI TRAP] attempted dme_free on non-DME or interior huge pointer {ptr:p} (kind={kind})"
        );
        std::process::abort();
    }
    if (*seg).kind == SEG_KIND_HUGE {
        free_huge(seg);
        return;
    }
    // Re-check `owner_tid` with Acquire ordering to close the race where the owner thread
    // transitioned to `ABANDONED_TID` between our initial Relaxed load and entering `dme_free_slow`.
    if owner == ABANDONED_TID || (*seg).owner_tid.load(Ordering::Acquire) == ABANDONED_TID {
        free_abandoned(seg, ptr);
        return;
    }
    // Cross-thread remote free: lock-free MPSC push; NEVER touch `seg` after CAS!
    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    push_remote_free(&(*seg).pages[slice_idx], ptr);
}

/// Resizes a DME allocation, avoiding copies when the current size class or OS `mremap` fits.
///
/// On OOM returns `null_mut()` and preserves the original allocation intact.
pub unsafe fn dme_realloc(ptr: *mut u8, new_size: usize, hint: AllocHint) -> *mut u8 {
    if ptr.is_null() {
        return dme_alloc(new_size, hint);
    }
    if new_size == 0 {
        dme_free(ptr);
        return ptr::null_mut();
    }

    if dme_check_enabled() {
        let kind = dme_ptr_kind(ptr);
        if kind == PTR_KIND_FOREIGN || kind == PTR_KIND_HUGE_CONT {
            eprintln!(
                "[DME FFI TRAP] attempted dme_realloc on non-DME or interior huge pointer {ptr:p} (kind={kind})"
            );
            std::process::abort();
        }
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
                if new_total >= raw_new_total {
                    let old_base = seg as *mut u8;
                    let remapped = os_remap_grow(old_base, old_total, new_total, SEGMENT_SIZE);
                    if !remapped.is_null() {
                        if remapped != old_base {
                            let _ = unregister_huge_segment(old_base, old_total);
                        }
                        register_huge_segment(remapped, new_total);
                        STAT_MREMAP_GROWS.fetch_add(1, Ordering::Relaxed);
                        let new_seg = remapped as *mut SegmentHeader;
                        (*new_seg).huge_total_size = new_total;
                        (*new_seg).huge_usable_size = new_total - data_off;
                        os_hint_hugepage(remapped, new_total);
                        return remapped.add(data_off);
                    }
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
