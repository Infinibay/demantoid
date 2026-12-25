//! Per-thread heap (`ThreadHeap`): 100% self-contained (OS-VM backed, zero `libc::malloc`),
//! lock-free local allocation/deallocation, scratch vs. general lifetime segregation,
//! hot-slice cache with OS decommit, debug FIFO quarantine, and safe thread-exit abandonment.

use core::cell::Cell;
use core::mem::{align_of, size_of};
use core::ptr;
use core::sync::atomic::{AtomicU64, Ordering};

use super::os_vm::{
    os_alloc_aligned_rw, os_commit, os_decommit_immediate, os_decommit_lazy, os_hint_hugepage,
    os_populate_write, os_release,
};
use super::profile::dme_get_profile;
use super::registry::register_normal_segment;
use super::segment::{
    drain_remote_free, ensure_atfork_registered, pop_local_free, pop_recycled_segment,
    purge_recycled_segments, push_local_free, recycle_or_release_segment, release_normal_segment,
    OsVec, PageMeta, SegmentHeader, ABANDONED_SEGMENTS, ABANDONED_TID, CLASS_LARGE, DME_SEG_MAGIC,
    SEG_KIND_NORMAL,
};
use super::size_class::{
    size_to_class, NUM_SIZE_CLASSES, SEGMENT_SIZE, SIZE_CLASSES, SLICES_PER_SEGMENT, SLICE_SHIFT,
    SLICE_SIZE, STAT_INPLACE_SLICE_GROWS, STAT_PAGES_DECOMMIT, STAT_SEG_ALLOC,
    USABLE_SLICES_PER_SEGMENT,
};

pub(crate) const POISON_ALLOC: u8 = 0xCD;
pub(crate) const POISON_FREE: u8 = 0xDD;
const QUARANTINE_CAP: usize = 256;

static NEXT_TID: AtomicU64 = AtomicU64::new(1);

#[inline(always)]
unsafe fn alloc_from_page(page: &mut PageMeta, block_size: usize) -> Option<*mut u8> {
    let p = pop_local_free(page);
    if !p.is_null() {
        page.used += 1;
        return Some(p);
    }
    let off = page.bump_offset as usize;
    if off + block_size <= SLICE_SIZE {
        page.bump_offset = (off + block_size) as u32;
        page.used += 1;
        return Some(page.slice_base.add(off));
    }
    None
}

pub(crate) struct ThreadHeap {
    pub tid: u64,
    active_general: [*mut PageMeta; NUM_SIZE_CLASSES],
    active_scratch: [*mut PageMeta; NUM_SIZE_CLASSES],
    segments: OsVec<*mut SegmentHeader>,
    hot_free_slices: usize,
    quarantine: [*mut u8; QUARANTINE_CAP],
    q_head: usize,
    q_len: usize,
}

impl ThreadHeap {
    fn new() -> Self {
        let tid = NEXT_TID.fetch_add(1, Ordering::Relaxed);
        Self {
            tid,
            active_general: [ptr::null_mut(); NUM_SIZE_CLASSES],
            active_scratch: [ptr::null_mut(); NUM_SIZE_CLASSES],
            segments: OsVec::new(),
            hot_free_slices: 0,
            quarantine: [ptr::null_mut(); QUARANTINE_CAP],
            q_head: 0,
            q_len: 0,
        }
    }

    #[inline(always)]
    fn active_table(&mut self, is_scratch: bool) -> &mut [*mut PageMeta; NUM_SIZE_CLASSES] {
        if is_scratch {
            &mut self.active_scratch
        } else {
            &mut self.active_general
        }
    }

    /// Enqueues a poisoned block into the per-thread FIFO quarantine (`DmeProfile::Debug`).
    /// When full, evicts the oldest entry, verifies its `0xDD` poison bytes, and frees it.
    pub unsafe fn push_quarantine(&mut self, ptr: *mut u8) {
        if self.q_len == QUARANTINE_CAP {
            self.evict_one_quarantine();
        }
        let tail = (self.q_head + self.q_len) % QUARANTINE_CAP;
        self.quarantine[tail] = ptr;
        self.q_len += 1;
    }

    unsafe fn evict_one_quarantine(&mut self) {
        if self.q_len == 0 {
            return;
        }
        let old_ptr = self.quarantine[self.q_head];
        self.quarantine[self.q_head] = ptr::null_mut();
        self.q_head = (self.q_head + 1) % QUARANTINE_CAP;
        self.q_len -= 1;

        if old_ptr.is_null() {
            return;
        }
        let seg = SegmentHeader::from_ptr(old_ptr);
        let slice_idx = ((old_ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
        let check_len = (*seg).pages[slice_idx].block_size as usize;
        // Verify poison integrity (catches use-after-free writes while in quarantine).
        for i in 0..check_len {
            if *old_ptr.add(i) != POISON_FREE {
                eprintln!(
                    "[DME DEBUG TRAP] use-after-free write detected in quarantined block {old_ptr:p} at byte offset {i} (expected 0x{POISON_FREE:02X}, found 0x{:02X})",
                    *old_ptr.add(i)
                );
                std::process::abort();
            }
        }
        self.free_local(seg, old_ptr);
    }

    pub unsafe fn drain_quarantine(&mut self) {
        while self.q_len > 0 {
            self.evict_one_quarantine();
        }
    }

    /// Acquires a segment: (1) global recycled cache (0 syscalls), (2) abandoned segment, (3) OS VM.
    unsafe fn acquire_segment(&mut self) -> *mut SegmentHeader {
        if let Some(seg) = pop_recycled_segment() {
            (*seg).owner_tid.store(self.tid, Ordering::Release);
            let _ = self.segments.push(seg);
            return seg;
        }
        if let Some(mut guard) = ABANDONED_SEGMENTS.try_lock() {
            if let Some(addr) = guard.pop() {
                let seg = addr as *mut SegmentHeader;
                (*seg).owner_tid.store(self.tid, Ordering::Release);
                drop(guard);
                drain_segment_remote_frees(seg);
                let _ = self.segments.push(seg);
                return seg;
            }
        }

        ensure_atfork_registered();
        let raw = os_alloc_aligned_rw(SEGMENT_SIZE, SEGMENT_SIZE);
        if raw.is_null() {
            return ptr::null_mut();
        }
        let profile = dme_get_profile();
        if profile.hint_hugepage_segments() {
            os_hint_hugepage(raw, SEGMENT_SIZE);
        }
        if profile.prefault_segments() {
            os_populate_write(raw, SEGMENT_SIZE);
        }
        STAT_SEG_ALLOC.fetch_add(1, Ordering::Relaxed);
        let seg = raw as *mut SegmentHeader;
        // OS anonymous memory is already zero-filled; write only the non-zero header fields.
        (*seg).magic = DME_SEG_MAGIC;
        (*seg).kind = SEG_KIND_NORMAL;
        (*seg).owner_tid.store(self.tid, Ordering::Relaxed);
        (*seg).slice_bitmap = 1; // slice 0 reserved for SegmentHeader
        register_normal_segment(raw);
        let _ = self.segments.push(seg);
        seg
    }

    unsafe fn reclaim_remote_large(&mut self) -> bool {
        let mut reclaimed = false;
        for &seg in self.segments.as_slice() {
            let bm = (*seg).slice_bitmap;
            for idx in 1..SLICES_PER_SEGMENT {
                if (bm & (1u32 << idx)) == 0 {
                    continue;
                }
                let page = &mut (*seg).pages[idx];
                if page.class_idx == CLASS_LARGE
                    && page.span_slices > 0
                    && !page
                        .remote_free
                        .swap(ptr::null_mut(), Ordering::Acquire)
                        .is_null()
                {
                    let span = page.span_slices as usize;
                    page.used = 0;
                    page.span_slices = 0;
                    page.block_size = 0;
                    (*seg).mark_slices_free(idx, span);
                    reclaimed = true;
                }
            }
        }
        reclaimed
    }

    unsafe fn alloc_slices(&mut self, count: usize) -> Option<(*mut SegmentHeader, usize)> {
        for pass in 0..2 {
            // Scan newest segments first (O(1) in steady-state) and fast-skip full segments.
            for &seg in self.segments.as_slice().iter().rev() {
                if ((*seg).used_slices as usize) + count > USABLE_SLICES_PER_SEGMENT {
                    continue;
                }
                if let Some(start) = (*seg).find_free_slices(count) {
                    let mask = ((1u32 << count) - 1) << start;
                    let was_decommitted = ((*seg).decommitted_bitmap & mask) != 0;
                    if was_decommitted {
                        let base = SegmentHeader::slice_base(seg, start);
                        if !os_commit(base, count * SLICE_SIZE) {
                            return None;
                        }
                        (*seg).decommitted_bitmap &= !mask;
                    } else {
                        self.hot_free_slices = self.hot_free_slices.saturating_sub(count);
                    }
                    (*seg).mark_slices_used(start, count);
                    return Some((seg, start));
                }
            }
            if pass == 0 && self.reclaim_remote_large() {
                continue;
            }
            break;
        }
        loop {
            let seg = self.acquire_segment();
            if seg.is_null() {
                return None;
            }
            if let Some(start) = (*seg).find_free_slices(count) {
                let mask = ((1u32 << count) - 1) << start;
                if ((*seg).decommitted_bitmap & mask) != 0 {
                    let base = SegmentHeader::slice_base(seg, start);
                    if !os_commit(base, count * SLICE_SIZE) {
                        return None;
                    }
                    (*seg).decommitted_bitmap &= !mask;
                }
                (*seg).mark_slices_used(start, count);
                return Some((seg, start));
            }
            // Acquired an abandoned segment without `count` contiguous free slices;
            // retain it in `self.segments` and try the next segment (or a fresh OS segment).
        }
    }

    #[inline(always)]
    pub unsafe fn alloc_small(&mut self, size: usize, is_scratch: bool) -> *mut u8 {
        let class_idx = size_to_class(size);
        let page_ptr = *self.active_table(is_scratch).get_unchecked(class_idx);
        if !page_ptr.is_null() {
            let page = &mut *page_ptr;
            let p = page.local_free;
            if !p.is_null() {
                page.local_free = ptr::read(p as *const *mut u8);
                page.used += 1;
                return p;
            }
            let off = page.bump_offset as usize;
            let bs = page.block_size as usize;
            if off + bs <= SLICE_SIZE {
                page.bump_offset = (off + bs) as u32;
                page.used += 1;
                return page.slice_base.add(off);
            }
            if drain_remote_free(page) > 0 {
                let p = page.local_free;
                if !p.is_null() {
                    page.local_free = ptr::read(p as *const *mut u8);
                    page.used += 1;
                    return p;
                }
            }
        }
        self.alloc_small_slow(class_idx, SIZE_CLASSES[class_idx], is_scratch)
    }

    #[inline]
    unsafe fn set_active_page(
        &mut self,
        is_scratch: bool,
        class_idx: usize,
        new_page: *mut PageMeta,
    ) {
        let slot = &mut self.active_table(is_scratch)[class_idx];
        let old = *slot;
        if !old.is_null() && old != new_page {
            (*old).is_active = false;
        }
        *slot = new_page;
        if !new_page.is_null() {
            (*new_page).is_active = true;
        }
    }

    #[cold]
    #[inline(never)]
    unsafe fn alloc_small_slow(
        &mut self,
        class_idx: usize,
        block_size: usize,
        is_scratch: bool,
    ) -> *mut u8 {
        // Scan newest segments first and fast-skip completely full pages.
        for &seg in self.segments.as_slice().iter().rev() {
            let bm = (*seg).slice_bitmap;
            for slice_idx in 1..SLICES_PER_SEGMENT {
                if (bm & (1u32 << slice_idx)) == 0 {
                    continue;
                }
                let page_ptr = &mut (*seg).pages[slice_idx] as *mut PageMeta;
                let page = &mut *page_ptr;
                if page.span_slices == 1
                    && page.class_idx as usize == class_idx
                    && page.is_scratch == is_scratch
                {
                    if page.local_free.is_null()
                        && (page.bump_offset as usize + block_size) > SLICE_SIZE
                    {
                        if page.remote_free.load(Ordering::Relaxed).is_null() {
                            continue;
                        }
                        drain_remote_free(page);
                    }
                    if let Some(p) = alloc_from_page(page, block_size) {
                        self.set_active_page(is_scratch, class_idx, page_ptr);
                        return p;
                    }
                }
            }
        }

        let Some((seg, slice_idx)) = self.alloc_slices(1) else {
            return ptr::null_mut();
        };
        let base = SegmentHeader::slice_base(seg, slice_idx);
        let page_ptr = &mut (*seg).pages[slice_idx] as *mut PageMeta;
        let page = &mut *page_ptr;
        page.local_free = ptr::null_mut();
        page.slice_base = base;
        page.remote_free.store(ptr::null_mut(), Ordering::Relaxed);
        page.block_size = block_size as u32;
        page.bump_offset = block_size as u32;
        page.used = 1;
        page.class_idx = class_idx as u8;
        page.span_slices = 1;
        page.is_scratch = is_scratch;
        page.is_active = true;

        self.set_active_page(is_scratch, class_idx, page_ptr);
        base
    }

    /// Reserves `count` contiguous 64 KiB slices, preferring a position with at least
    /// `min_runway` contiguous free slices when `min_runway > count` (for `AllocHint::Growable`).
    unsafe fn alloc_slices_with_runway(
        &mut self,
        count: usize,
        min_runway: usize,
    ) -> Option<(*mut SegmentHeader, usize)> {
        let want = min_runway.clamp(count, USABLE_SLICES_PER_SEGMENT);
        if want > count {
            for &seg in self.segments.as_slice().iter().rev() {
                if ((*seg).used_slices as usize) + want > USABLE_SLICES_PER_SEGMENT {
                    continue;
                }
                if let Some(start) = (*seg).find_free_slices(want) {
                    let mask = ((1u32 << count) - 1) << start;
                    if ((*seg).decommitted_bitmap & mask) != 0 {
                        let base = SegmentHeader::slice_base(seg, start);
                        if !os_commit(base, count * SLICE_SIZE) {
                            return None;
                        }
                        (*seg).decommitted_bitmap &= !mask;
                    } else {
                        self.hot_free_slices = self.hot_free_slices.saturating_sub(count);
                    }
                    (*seg).mark_slices_used(start, count);
                    return Some((seg, start));
                }
            }
            // No existing segment has enough contiguous runway: acquire a fresh/recycled segment!
            let seg = self.acquire_segment();
            if !seg.is_null() {
                if let Some(start) = (*seg).find_free_slices(want) {
                    (*seg).mark_slices_used(start, count);
                    return Some((seg, start));
                }
            }
        }
        self.alloc_slices(count)
    }

    pub unsafe fn alloc_large(&mut self, size: usize, is_growable: bool) -> *mut u8 {
        let slices = (size + SLICE_SIZE - 1) >> SLICE_SHIFT;
        let runway = if is_growable {
            (slices * 4).clamp(16, USABLE_SLICES_PER_SEGMENT)
        } else {
            slices
        };
        let Some((seg, start)) = self.alloc_slices_with_runway(slices, runway) else {
            return ptr::null_mut();
        };
        let head = &mut (*seg).pages[start];
        head.local_free = ptr::null_mut();
        head.remote_free.store(ptr::null_mut(), Ordering::Relaxed);
        head.block_size = (slices * SLICE_SIZE) as u32;
        head.bump_offset = 0;
        head.used = 1;
        head.class_idx = CLASS_LARGE;
        head.span_slices = slices as u8;
        head.is_scratch = false;
        head.is_active = false;

        for s in (start + 1)..(start + slices) {
            let cont = &mut (*seg).pages[s];
            cont.span_slices = 0;
            cont.class_idx = CLASS_LARGE;
            cont.block_size = 0;
            cont.used = 0;
        }
        SegmentHeader::slice_base(seg, start)
    }

    /// Attempts zero-copy in-place growth of a multi-slice `CLASS_LARGE` allocation by claiming
    /// immediately adjacent free slices in the same 2 MiB segment.
    pub unsafe fn try_grow_large_in_place(
        &mut self,
        seg: *mut SegmentHeader,
        slice_idx: usize,
        new_size: usize,
    ) -> bool {
        let head = &(*seg).pages[slice_idx];
        if head.class_idx != CLASS_LARGE || head.span_slices == 0 {
            return false;
        }
        let old_slices = head.span_slices as usize;
        let new_slices = (new_size + SLICE_SIZE - 1) >> SLICE_SHIFT;
        if new_slices <= old_slices {
            return true;
        }
        if new_slices > USABLE_SLICES_PER_SEGMENT || slice_idx + new_slices > SLICES_PER_SEGMENT {
            return false;
        }
        let extra = new_slices - old_slices;
        let extra_start = slice_idx + old_slices;
        let extra_mask = ((1u32 << extra) - 1) << extra_start;
        if ((*seg).slice_bitmap & extra_mask) != 0 {
            return false;
        }
        if ((*seg).decommitted_bitmap & extra_mask) != 0 {
            let base = SegmentHeader::slice_base(seg, extra_start);
            if !os_commit(base, extra * SLICE_SIZE) {
                return false;
            }
            (*seg).decommitted_bitmap &= !extra_mask;
        } else {
            self.hot_free_slices = self.hot_free_slices.saturating_sub(extra);
        }
        (*seg).mark_slices_used(extra_start, extra);
        let head_mut = &mut (*seg).pages[slice_idx];
        head_mut.span_slices = new_slices as u8;
        head_mut.block_size = (new_slices * SLICE_SIZE) as u32;
        for s in extra_start..(slice_idx + new_slices) {
            let cont = &mut (*seg).pages[s];
            cont.span_slices = 0;
            cont.class_idx = CLASS_LARGE;
            cont.block_size = 0;
            cont.used = 0;
        }
        STAT_INPLACE_SLICE_GROWS.fetch_add(1, Ordering::Relaxed);
        true
    }

    #[inline(always)]
    pub unsafe fn free_local(&mut self, seg: *mut SegmentHeader, ptr: *mut u8) {
        let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
        debug_assert!((1..SLICES_PER_SEGMENT).contains(&slice_idx));
        let page = (*seg).pages.get_unchecked_mut(slice_idx);

        // Ultra-fast path: active small/medium page (zero atomics, zero cold calls, ~4 instructions).
        if page.is_active {
            ptr::write(ptr as *mut *mut u8, page.local_free);
            page.local_free = ptr;
            page.used -= 1;
            return;
        }
        self.free_local_slow(seg, slice_idx, ptr);
    }

    #[cold]
    #[inline(never)]
    unsafe fn free_local_slow(&mut self, seg: *mut SegmentHeader, slice_idx: usize, ptr: *mut u8) {
        let page = &mut (*seg).pages[slice_idx];
        if page.class_idx == CLASS_LARGE {
            let span = page.span_slices as usize;
            page.used = 0;
            page.span_slices = 0;
            page.block_size = 0;
            self.reclaim_slices(seg, slice_idx, span);
            return;
        }

        push_local_free(page, ptr);
        let rem = page.used - 1;
        page.used = rem;
        if rem == 0 {
            self.reclaim_empty_small_page(seg, slice_idx);
        }
    }

    #[cold]
    #[inline(never)]
    unsafe fn reclaim_empty_small_page(&mut self, seg: *mut SegmentHeader, slice_idx: usize) {
        let page = &mut (*seg).pages[slice_idx];
        drain_remote_free(page);
        if page.used != 0 {
            return;
        }
        page.local_free = ptr::null_mut();
        page.bump_offset = 0;
        page.block_size = 0;
        page.span_slices = 0;
        page.is_active = false;
        self.reclaim_slices(seg, slice_idx, 1);
    }

    unsafe fn reclaim_slices(&mut self, seg: *mut SegmentHeader, start: usize, count: usize) {
        (*seg).mark_slices_free(start, count);
        let profile = dme_get_profile();

        if (*seg).used_slices == 0
            && (self.segments.len() > profile.max_cached_segments()
                || profile.release_last_empty_segment())
        {
            self.clear_active_refs_for(seg);
            if let Some(pos) = self.segments.as_slice().iter().position(|&s| s == seg) {
                self.segments.swap_remove(pos);
            }
            recycle_or_release_segment(seg, !profile.release_last_empty_segment());
            return;
        }

        // Only count & decommit when slice count exceeds hot budget (skip for Large single-alloc
        // reuse inside cached segments so repeated grow/free loops hit 0 syscalls).
        self.hot_free_slices += count;
        if self.hot_free_slices > profile.hot_free_slice_limit() {
            let base = SegmentHeader::slice_base(seg, start);
            if profile.immediate_decommit() {
                os_decommit_immediate(base, count * SLICE_SIZE);
            } else {
                os_decommit_lazy(base, count * SLICE_SIZE);
            }
            let mask = ((1u32 << count) - 1) << start;
            (*seg).decommitted_bitmap |= mask;
            STAT_PAGES_DECOMMIT.fetch_add(count, Ordering::Relaxed);
            self.hot_free_slices = self.hot_free_slices.saturating_sub(count);
        }
    }

    fn clear_active_refs_for(&mut self, seg: *mut SegmentHeader) {
        let lo = seg as usize;
        let hi = lo + SEGMENT_SIZE;
        for r in &mut self.active_general {
            let p = *r as usize;
            if p >= lo && p < hi {
                *r = ptr::null_mut();
            }
        }
        for r in &mut self.active_scratch {
            let p = *r as usize;
            if p >= lo && p < hi {
                *r = ptr::null_mut();
            }
        }
    }

    pub unsafe fn purge(&mut self) {
        self.drain_quarantine();
        let mut i = 0;
        while i < self.segments.len() {
            let Some(seg) = self.segments.get(i) else {
                break;
            };
            for slice_idx in 1..SLICES_PER_SEGMENT {
                if ((*seg).slice_bitmap & (1u32 << slice_idx)) == 0 {
                    continue;
                }
                let page = &mut (*seg).pages[slice_idx];
                if page.span_slices == 0 {
                    continue;
                }
                if page.class_idx == CLASS_LARGE {
                    if !page
                        .remote_free
                        .swap(ptr::null_mut(), Ordering::Acquire)
                        .is_null()
                    {
                        let span = page.span_slices as usize;
                        page.used = 0;
                        page.span_slices = 0;
                        page.block_size = 0;
                        (*seg).mark_slices_free(slice_idx, span);
                    }
                } else {
                    drain_remote_free(page);
                    if page.used == 0 {
                        let page_ptr = page as *mut PageMeta;
                        let class_idx = page.class_idx as usize;
                        let is_scratch = page.is_scratch;
                        if self.active_table(is_scratch)[class_idx] == page_ptr {
                            self.active_table(is_scratch)[class_idx] = ptr::null_mut();
                        }
                        page.local_free = ptr::null_mut();
                        page.bump_offset = 0;
                        page.block_size = 0;
                        page.span_slices = 0;
                        page.is_active = false;
                        (*seg).mark_slices_free(slice_idx, 1);
                    }
                }
            }

            if (*seg).used_slices == 0 {
                self.clear_active_refs_for(seg);
                self.segments.swap_remove(i);
                release_normal_segment(seg);
            } else {
                for slice_idx in 1..SLICES_PER_SEGMENT {
                    let bit = 1u32 << slice_idx;
                    if ((*seg).slice_bitmap & bit) == 0 && ((*seg).decommitted_bitmap & bit) == 0 {
                        let base = SegmentHeader::slice_base(seg, slice_idx);
                        os_decommit_immediate(base, SLICE_SIZE);
                        (*seg).decommitted_bitmap |= bit;
                        STAT_PAGES_DECOMMIT.fetch_add(1, Ordering::Relaxed);
                    }
                }
                i += 1;
            }
        }
        self.hot_free_slices = 0;
        purge_recycled_segments();
    }
}

unsafe fn drain_segment_remote_frees(seg: *mut SegmentHeader) {
    for slice_idx in 1..SLICES_PER_SEGMENT {
        if ((*seg).slice_bitmap & (1u32 << slice_idx)) == 0 {
            continue;
        }
        let page = &mut (*seg).pages[slice_idx];
        if page.span_slices == 0 {
            continue;
        }
        if page.class_idx == CLASS_LARGE {
            if !page
                .remote_free
                .swap(ptr::null_mut(), Ordering::Acquire)
                .is_null()
            {
                let span = page.span_slices as usize;
                page.used = 0;
                page.span_slices = 0;
                page.block_size = 0;
                (*seg).mark_slices_free(slice_idx, span);
            }
        } else {
            drain_remote_free(page);
            if page.used == 0 {
                page.local_free = ptr::null_mut();
                page.bump_offset = 0;
                page.block_size = 0;
                page.span_slices = 0;
                (*seg).mark_slices_free(slice_idx, 1);
            }
        }
    }
}

impl Drop for ThreadHeap {
    fn drop(&mut self) {
        // SAFETY: Drains per-thread quarantine while `self` still owns its segments.
        unsafe {
            self.drain_quarantine();
        }
        if self.segments.is_empty() {
            return;
        }
        let mut to_release: OsVec<*mut SegmentHeader> = OsVec::new();
        {
            // Hold `ABANDONED_SEGMENTS` BEFORE publishing `ABANDONED_TID` so no concurrent
            // `free_abandoned` can mutate or unmap `seg` while we drain it.
            let mut guard = ABANDONED_SEGMENTS.lock();
            while let Some(seg) = unsafe { self.segments.pop() } {
                unsafe {
                    (*seg).owner_tid.store(ABANDONED_TID, Ordering::SeqCst);
                    drain_segment_remote_frees(seg);
                    // Reclaim empty active pages before checking `used_slices`.
                    for slice_idx in 1..SLICES_PER_SEGMENT {
                        if ((*seg).slice_bitmap & (1u32 << slice_idx)) != 0 {
                            let page = &mut (*seg).pages[slice_idx];
                            if page.span_slices == 1 && page.used == 0 {
                                page.local_free = ptr::null_mut();
                                page.bump_offset = 0;
                                page.block_size = 0;
                                page.span_slices = 0;
                                page.is_active = false;
                                (*seg).mark_slices_free(slice_idx, 1);
                            }
                        }
                    }
                    if (*seg).used_slices == 0 {
                        let _ = to_release.push(seg);
                    } else {
                        let _ = guard.push(seg as usize);
                    }
                }
            }
        }
        // Recycle or release empty segments AFTER dropping `ABANDONED_SEGMENTS` to preserve
        // strict lock ordering (`ABANDONED_SEGMENTS -> RECYCLED_SEGMENTS`).
        let allow_recycle = !dme_get_profile().release_last_empty_segment();
        while let Some(seg) = unsafe { to_release.pop() } {
            unsafe {
                recycle_or_release_segment(seg, allow_recycle);
            }
        }
    }
}

/// Zero-overhead fast-path TLS pointer (no `Drop`, compiles to a single TLS register load).
/// Destruction is handled by `TL_HEAP_GUARD`, initialized once per thread on first allocation.
struct TlHeapGuard(Cell<*mut ThreadHeap>);

impl Drop for TlHeapGuard {
    fn drop(&mut self) {
        let ptr = self.0.replace(ptr::null_mut());
        // Mark fast-path pointer as torn-down (`usize::MAX`) so late frees during TLS teardown
        // fall back safely without re-initializing.
        let _ = TL_HEAP_PTR.try_with(|c| c.set(usize::MAX as *mut ThreadHeap));
        if !ptr.is_null() {
            // SAFETY: `ptr` was allocated via `os_alloc_aligned_rw` on this thread and owned here.
            unsafe {
                ptr::drop_in_place(ptr);
                os_release(ptr as *mut u8, size_of::<ThreadHeap>());
            }
        }
    }
}

thread_local! {
    static TL_HEAP_PTR: Cell<*mut ThreadHeap> = const { Cell::new(ptr::null_mut()) };
    static TL_HEAP_GUARD: TlHeapGuard = const { TlHeapGuard(Cell::new(ptr::null_mut())) };
}

#[cold]
#[inline(never)]
unsafe fn init_tl_heap() -> *mut ThreadHeap {
    ensure_atfork_registered();
    let raw = os_alloc_aligned_rw(size_of::<ThreadHeap>(), align_of::<ThreadHeap>().max(64));
    if raw.is_null() {
        return ptr::null_mut();
    }
    let heap = raw as *mut ThreadHeap;
    ptr::write(heap, ThreadHeap::new());
    let registered = TL_HEAP_GUARD.try_with(|g| g.0.set(heap)).is_ok();
    if !registered {
        ptr::drop_in_place(heap);
        os_release(raw, size_of::<ThreadHeap>());
        return ptr::null_mut();
    }
    TL_HEAP_PTR.with(|c| c.set(heap));
    heap
}

#[inline(always)]
pub(crate) unsafe fn with_tl_heap<R>(f: impl FnOnce(&mut ThreadHeap) -> R) -> Option<R> {
    let p = TL_HEAP_PTR.with(Cell::get);
    if !p.is_null() && p != (usize::MAX as *mut ThreadHeap) {
        return Some(f(&mut *p));
    }
    if p == (usize::MAX as *mut ThreadHeap) {
        return None;
    }
    let fresh = init_tl_heap();
    if fresh.is_null() {
        None
    } else {
        Some(f(&mut *fresh))
    }
}
