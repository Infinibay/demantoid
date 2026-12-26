//! Segment & page metadata, self-contained OS-VM vectors & spinlocks, `pthread_atfork` safety,
//! intrusive local/remote lock-free MPSC free-lists, abandoned segment registry, debug double-free
//! bitmaps, and huge (> 1984 KiB) direct-VM allocations.

use core::cell::UnsafeCell;
use core::mem::{align_of, size_of};
use core::ops::{Deref, DerefMut};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};

use super::os_vm::{
    os_alloc_aligned_rw, os_hint_hugepage, os_page_size, os_release, round_up_to,
};
use super::profile::dme_check_enabled;
use super::registry::{
    register_huge_segment, unregister_huge_segment, unregister_normal_segment, PTR_KIND_HUGE_HEAD,
};
use super::size_class::{
    SEGMENT_MASK, SEGMENT_SIZE, SLICES_PER_SEGMENT, SLICE_SHIFT, STAT_HUGE_ALLOC,
    STAT_HUGE_RELEASE, STAT_REMOTE_FREES, STAT_SEG_RELEASE, USABLE_SLICES_PER_SEGMENT,
};

pub(crate) const DME_SEG_MAGIC: u64 = 0x444D_455F_5345_4731; // "DME_SEG1"
pub(crate) const SEG_KIND_NORMAL: u8 = 1;
pub(crate) const SEG_KIND_HUGE: u8 = 2;
pub(crate) const CLASS_LARGE: u8 = 255;
pub(crate) const ABANDONED_TID: u64 = u64::MAX;

const MAX_RECYCLED_SEGMENTS: usize = 8; // Up to 16 MiB cached globally (0 in LowFootprint)

// ==================== Self-Contained SpinLock & OsVec (Zero libc::malloc) ====================

/// Lightweight spinlock with raw lock/unlock hooks for POSIX `pthread_atfork`.
pub(crate) struct SpinLock<T> {
    locked: AtomicBool,
    data: UnsafeCell<T>,
}

// SAFETY: `SpinLock` serializes all access to `T` via atomic acquire/release operations.
unsafe impl<T: Send> Sync for SpinLock<T> {}
// SAFETY: `SpinLock` transfers ownership of `T` safely across threads.
unsafe impl<T: Send> Send for SpinLock<T> {}

pub(crate) struct SpinGuard<'a, T> {
    lock: &'a SpinLock<T>,
}

impl<T> SpinLock<T> {
    pub const fn new(val: T) -> Self {
        Self {
            locked: AtomicBool::new(false),
            data: UnsafeCell::new(val),
        }
    }

    #[inline]
    pub fn lock(&self) -> SpinGuard<'_, T> {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
        SpinGuard { lock: self }
    }

    #[inline]
    pub fn try_lock(&self) -> Option<SpinGuard<'_, T>> {
        if self
            .locked
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            Some(SpinGuard { lock: self })
        } else {
            None
        }
    }

    #[cfg(unix)]
    unsafe fn lock_raw(&self) {
        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            while self.locked.load(Ordering::Relaxed) {
                core::hint::spin_loop();
            }
        }
    }

    #[cfg(unix)]
    unsafe fn unlock_raw(&self) {
        self.locked.store(false, Ordering::Release);
    }
}

impl<T> Deref for SpinGuard<'_, T> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        // SAFETY: Holding `SpinGuard` guarantees exclusive access to `data`.
        unsafe { &*self.lock.data.get() }
    }
}

impl<T> DerefMut for SpinGuard<'_, T> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        // SAFETY: Holding `SpinGuard` guarantees exclusive access to `data`.
        unsafe { &mut *self.lock.data.get() }
    }
}

impl<T> Drop for SpinGuard<'_, T> {
    #[inline]
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
    }
}

/// Self-contained dynamic array backed directly by `os_vm` (zero `libc::malloc` / Rust `GlobalAlloc`).
pub(crate) struct OsVec<T: Copy> {
    ptr: *mut T,
    len: usize,
    cap: usize,
    alloc_bytes: usize,
}

// SAFETY: `OsVec<T>` exclusively owns its OS-VM backing buffer.
unsafe impl<T: Copy + Send> Send for OsVec<T> {}

impl<T: Copy> OsVec<T> {
    pub const fn new() -> Self {
        Self {
            ptr: ptr::null_mut(),
            len: 0,
            cap: 0,
            alloc_bytes: 0,
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn as_slice(&self) -> &[T] {
        if self.len == 0 || self.ptr.is_null() {
            &[]
        } else {
            // SAFETY: `self.ptr` points to `self.len` initialized elements.
            unsafe { core::slice::from_raw_parts(self.ptr, self.len) }
        }
    }

    #[inline]
    pub fn get(&self, idx: usize) -> Option<T> {
        if idx < self.len {
            // SAFETY: `idx < self.len` guarantees in-bounds initialized element.
            Some(unsafe { *self.ptr.add(idx) })
        } else {
            None
        }
    }

    pub unsafe fn push(&mut self, val: T) -> bool {
        if self.len == self.cap && !self.grow() {
            return false;
        }
        *self.ptr.add(self.len) = val;
        self.len += 1;
        true
    }

    #[inline]
    pub unsafe fn pop(&mut self) -> Option<T> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        Some(*self.ptr.add(self.len))
    }

    #[inline]
    pub unsafe fn swap_remove(&mut self, idx: usize) -> T {
        debug_assert!(idx < self.len);
        let last_idx = self.len - 1;
        let removed = *self.ptr.add(idx);
        if idx != last_idx {
            *self.ptr.add(idx) = *self.ptr.add(last_idx);
        }
        self.len = last_idx;
        removed
    }

    pub unsafe fn clear_and_release(&mut self) {
        if !self.ptr.is_null() && self.alloc_bytes > 0 {
            os_release(self.ptr as *mut u8, self.alloc_bytes);
        }
        self.ptr = ptr::null_mut();
        self.len = 0;
        self.cap = 0;
        self.alloc_bytes = 0;
    }

    #[cold]
    #[inline(never)]
    unsafe fn grow(&mut self) -> bool {
        let elem_sz = size_of::<T>().max(1);
        let ps = os_page_size();
        let new_bytes = if self.alloc_bytes == 0 {
            ps
        } else {
            match self.alloc_bytes.checked_mul(2) {
                Some(b) => b,
                None => return false,
            }
        };
        let align = align_of::<T>().max(ps);
        let raw = os_alloc_aligned_rw(new_bytes, align);
        if raw.is_null() {
            return false;
        }
        let new_ptr = raw as *mut T;
        if self.len > 0 && !self.ptr.is_null() {
            ptr::copy_nonoverlapping(self.ptr, new_ptr, self.len);
        }
        if !self.ptr.is_null() && self.alloc_bytes > 0 {
            os_release(self.ptr as *mut u8, self.alloc_bytes);
        }
        self.ptr = new_ptr;
        self.cap = new_bytes / elem_sz;
        self.alloc_bytes = new_bytes;
        true
    }
}

impl<T: Copy> Drop for OsVec<T> {
    fn drop(&mut self) {
        // SAFETY: Exclusively owned OS-VM buffer.
        unsafe {
            self.clear_and_release();
        }
    }
}

// ==================== Global Segment Registries & POSIX pthread_atfork ====================

/// Strict lock ordering invariant (for `pthread_atfork` and all callers):
/// NEVER nest locks in reverse order; always acquire `ABANDONED_SEGMENTS` before `RECYCLED_SEGMENTS`.
pub(crate) static ABANDONED_SEGMENTS: SpinLock<OsVec<usize>> = SpinLock::new(OsVec::new());
/// Global recycled empty 2 MiB segments (eliminates `mmap`/`munmap` on transient threads & bursts).
pub(crate) static RECYCLED_SEGMENTS: SpinLock<OsVec<usize>> = SpinLock::new(OsVec::new());

#[cfg(unix)]
static ATFORK_REGISTERED: AtomicBool = AtomicBool::new(false);

#[cfg(unix)]
extern "C" fn dme_atfork_prepare() {
    // SAFETY: Strict global lock order `ABANDONED_SEGMENTS -> RECYCLED_SEGMENTS`.
    unsafe {
        ABANDONED_SEGMENTS.lock_raw();
        RECYCLED_SEGMENTS.lock_raw();
    }
}

#[cfg(unix)]
extern "C" fn dme_atfork_parent() {
    // SAFETY: Unlocks in reverse order of `dme_atfork_prepare`.
    unsafe {
        RECYCLED_SEGMENTS.unlock_raw();
        ABANDONED_SEGMENTS.unlock_raw();
    }
}

#[cfg(unix)]
extern "C" fn dme_atfork_child() {
    // SAFETY: Unlocks in reverse order of `dme_atfork_prepare` in the forked child.
    unsafe {
        RECYCLED_SEGMENTS.unlock_raw();
        ABANDONED_SEGMENTS.unlock_raw();
    }
}

/// Registers DME's POSIX `pthread_atfork` handlers once (idempotent).
#[inline]
pub(crate) fn ensure_atfork_registered() {
    #[cfg(unix)]
    {
        if !ATFORK_REGISTERED.load(Ordering::Relaxed)
            && !ATFORK_REGISTERED.swap(true, Ordering::AcqRel)
        {
            extern "C" {
                fn pthread_atfork(
                    prepare: Option<extern "C" fn()>,
                    parent: Option<extern "C" fn()>,
                    child: Option<extern "C" fn()>,
                ) -> core::ffi::c_int;
            }
            // SAFETY: Valid `extern "C"` handlers with strict lock ordering.
            unsafe {
                let _ = pthread_atfork(
                    Some(dme_atfork_prepare),
                    Some(dme_atfork_parent),
                    Some(dme_atfork_child),
                );
            }
        }
    }
}

// ==================== Debug Double-Free Bitmap ====================

/// Per-segment debug allocation bitmap (allocated lazily via `os_vm` ONLY in `DmeProfile::Debug`).
/// Each 64 KiB slice holds at most `65536 / 16 = 4096` blocks -> 64 `AtomicU64` words per slice.
#[repr(C, align(64))]
pub(crate) struct SegmentDebugMeta {
    pub alloc_bits: [[AtomicU64; 64]; SLICES_PER_SEGMENT],
}

// ==================== PageMeta & SegmentHeader ====================

/// Cache-line aligned (64B) page metadata: indexing `pages[slice_idx]` is a single `shl 6`,
/// and adjacent pages never false-share during cross-thread remote frees.
#[repr(C, align(64))]
pub(crate) struct PageMeta {
    pub local_free: *mut u8,
    pub slice_base: *mut u8,
    pub remote_free: AtomicPtr<u8>,
    pub block_size: u32,
    pub bump_offset: u32,
    pub used: u32,
    pub class_idx: u8,
    pub span_slices: u8,
    pub is_scratch: bool,
    pub is_active: bool,
}

/// Unregisters a normal 2 MiB segment, releases any debug metadata, and unmaps it back to the OS.
#[inline]
pub(crate) unsafe fn release_normal_segment(seg: *mut SegmentHeader) {
    let _ = unregister_normal_segment(seg as *const u8);
    (*seg).release_debug_meta();
    os_release(seg as *mut u8, SEGMENT_SIZE);
    STAT_SEG_RELEASE.fetch_add(1, Ordering::Relaxed);
}

/// Returns an empty 2 MiB segment to the global recycled cache, or unmaps it if cache is full.
pub(crate) unsafe fn recycle_or_release_segment(seg: *mut SegmentHeader, allow_recycle: bool) {
    if allow_recycle {
        if let Some(mut guard) = RECYCLED_SEGMENTS.try_lock() {
            if guard.len() < MAX_RECYCLED_SEGMENTS && guard.push(seg as usize) {
                (*seg).owner_tid.store(0, Ordering::Relaxed);
                return;
            }
        }
    }
    release_normal_segment(seg);
}

/// Pops a pre-mapped empty 2 MiB segment from the global recycled cache if available.
pub(crate) fn pop_recycled_segment() -> Option<*mut SegmentHeader> {
    let mut guard = RECYCLED_SEGMENTS.try_lock()?;
    // SAFETY: Protected by `RECYCLED_SEGMENTS` spinlock.
    unsafe { guard.pop().map(|addr| addr as *mut SegmentHeader) }
}

/// Releases all globally recycled empty segments back to the OS (called by `dme_purge_thread`).
pub(crate) unsafe fn purge_recycled_segments() {
    let mut guard = RECYCLED_SEGMENTS.lock();
    while let Some(addr) = guard.pop() {
        release_normal_segment(addr as *mut SegmentHeader);
    }
}

#[repr(C, align(64))]
pub(crate) struct SegmentHeader {
    pub magic: u64,
    pub kind: u8,
    pub _pad: [u8; 7],
    pub owner_tid: AtomicU64,
    pub used_slices: u32,
    pub slice_bitmap: u32,
    pub decommitted_bitmap: u32,
    pub _pad2: u32,
    pub huge_total_size: usize,
    pub huge_data_offset: usize,
    pub huge_usable_size: usize,
    pub debug_meta: AtomicPtr<SegmentDebugMeta>,
    pub pages: [PageMeta; SLICES_PER_SEGMENT],
}

impl SegmentHeader {
    #[inline]
    pub unsafe fn from_ptr(ptr: *const u8) -> *mut Self {
        ((ptr as usize) & SEGMENT_MASK) as *mut Self
    }

    #[inline]
    pub unsafe fn slice_base(seg: *mut Self, slice_idx: usize) -> *mut u8 {
        (seg as *mut u8).add(slice_idx << SLICE_SHIFT)
    }

    #[inline]
    pub fn find_free_slices(&self, count: usize) -> Option<usize> {
        if count == 0 || count > USABLE_SLICES_PER_SEGMENT {
            return None;
        }
        let mask = if count == 32 {
            u32::MAX
        } else {
            (1u32 << count) - 1
        };
        let mut idx = 1usize;
        while idx + count <= SLICES_PER_SEGMENT {
            if (self.slice_bitmap & (mask << idx)) == 0 {
                return Some(idx);
            }
            idx += 1;
        }
        None
    }

    #[inline]
    pub fn mark_slices_used(&mut self, start: usize, count: usize) {
        let mask = ((1u32 << count) - 1) << start;
        self.slice_bitmap |= mask;
        self.used_slices += count as u32;
    }

    #[inline]
    pub fn mark_slices_free(&mut self, start: usize, count: usize) {
        let mask = ((1u32 << count) - 1) << start;
        self.slice_bitmap &= !mask;
        self.used_slices -= count as u32;
    }

    unsafe fn get_or_alloc_debug_meta(&self) -> *const SegmentDebugMeta {
        let cur = self.debug_meta.load(Ordering::Acquire);
        if !cur.is_null() {
            return cur;
        }
        let raw = os_alloc_aligned_rw(size_of::<SegmentDebugMeta>(), 4096) as *mut SegmentDebugMeta;
        if raw.is_null() {
            return ptr::null();
        }
        match self.debug_meta.compare_exchange(
            ptr::null_mut(),
            raw,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => raw,
            Err(existing) => {
                os_release(raw as *mut u8, size_of::<SegmentDebugMeta>());
                existing
            }
        }
    }

    pub unsafe fn debug_mark_alloc(&self, slice_idx: usize, blk_idx: usize) {
        if slice_idx >= SLICES_PER_SEGMENT || blk_idx >= 4096 {
            return;
        }
        let meta = self.get_or_alloc_debug_meta();
        if meta.is_null() {
            return;
        }
        let word = &(*meta).alloc_bits[slice_idx][blk_idx >> 6];
        word.fetch_or(1u64 << (blk_idx & 63), Ordering::Release);
    }

    /// Clears the debug allocation bit and returns `true` if the block was live (or untracked),
    /// or `false` if a double-free was detected.
    pub unsafe fn debug_check_and_clear_alloc(&self, slice_idx: usize, blk_idx: usize) -> bool {
        if slice_idx >= SLICES_PER_SEGMENT || blk_idx >= 4096 {
            return false;
        }
        let meta = self.debug_meta.load(Ordering::Acquire);
        if meta.is_null() {
            return true;
        }
        let word = &(*meta).alloc_bits[slice_idx][blk_idx >> 6];
        let bit = 1u64 << (blk_idx & 63);
        let prev = word.fetch_and(!bit, Ordering::AcqRel);
        (prev & bit) != 0
    }

    pub unsafe fn release_debug_meta(&self) {
        let meta = self.debug_meta.swap(ptr::null_mut(), Ordering::AcqRel);
        if !meta.is_null() {
            os_release(meta as *mut u8, size_of::<SegmentDebugMeta>());
        }
    }
}

#[inline]
pub(crate) unsafe fn push_local_free(page: &mut PageMeta, ptr: *mut u8) {
    ptr::write(ptr as *mut *mut u8, page.local_free);
    page.local_free = ptr;
}

#[inline]
pub(crate) unsafe fn pop_local_free(page: &mut PageMeta) -> *mut u8 {
    let head = page.local_free;
    if !head.is_null() {
        page.local_free = ptr::read(head as *const *mut u8);
    }
    head
}

/// Lock-free MPSC push onto a page's `remote_free` stack.
#[inline]
pub(crate) unsafe fn push_remote_free(page: &PageMeta, ptr: *mut u8) {
    let mut head = page.remote_free.load(Ordering::Relaxed);
    loop {
        ptr::write(ptr as *mut *mut u8, head);
        match page.remote_free.compare_exchange_weak(
            head,
            ptr,
            Ordering::Release,
            Ordering::Relaxed,
        ) {
            Ok(_) => {
                STAT_REMOTE_FREES.fetch_add(1, Ordering::Relaxed);
                return;
            }
            Err(cur) => head = cur,
        }
    }
}

/// Drains all remotely-freed blocks into `page.local_free` and updates `page.used`.
#[inline]
pub(crate) unsafe fn drain_remote_free(page: &mut PageMeta) -> u32 {
    let list = page.remote_free.swap(ptr::null_mut(), Ordering::Acquire);
    if list.is_null() {
        return 0;
    }
    let mut cur = list;
    let mut count = 0u32;
    let mut tail = list;
    while !cur.is_null() {
        tail = cur;
        cur = ptr::read(cur as *const *mut u8);
        count += 1;
    }
    ptr::write(tail as *mut *mut u8, page.local_free);
    page.local_free = list;
    page.used = page.used.saturating_sub(count);
    count
}

/// Allocates a dedicated 2 MiB-aligned `HugeSegment` for allocations > `MAX_LARGE_SIZE`.
pub(crate) unsafe fn alloc_huge(size: usize) -> *mut u8 {
    ensure_atfork_registered();
    let ps = os_page_size();
    let data_off = round_up_to(size_of::<SegmentHeader>(), ps);
    let Some(raw_total) = data_off.checked_add(size) else {
        return ptr::null_mut();
    };
    let total = round_up_to(raw_total, ps);
    if total < raw_total {
        return ptr::null_mut();
    }
    let raw = os_alloc_aligned_rw(total, SEGMENT_SIZE);
    if raw.is_null() {
        return ptr::null_mut();
    }
    os_hint_hugepage(raw, total);
    STAT_HUGE_ALLOC.fetch_add(1, Ordering::Relaxed);

    let seg = raw as *mut SegmentHeader;
    (*seg).magic = DME_SEG_MAGIC;
    (*seg).kind = SEG_KIND_HUGE;
    (*seg).owner_tid.store(0, Ordering::Relaxed);
    (*seg).huge_total_size = total;
    (*seg).huge_data_offset = data_off;
    (*seg).huge_usable_size = total - data_off;
    register_huge_segment(raw, total);
    raw.add(data_off)
}

pub(crate) unsafe fn free_huge(seg: *mut SegmentHeader) {
    let total = (*seg).huge_total_size;
    let prev_kind = unregister_huge_segment(seg as *const u8, total);
    if dme_check_enabled() && prev_kind != PTR_KIND_HUGE_HEAD {
        crate::io::raw_write_stderr_str("[DME DEBUG TRAP] double-free or invalid huge segment release at ");
        crate::io::raw_write_stderr_hex(seg as usize);
        crate::io::raw_write_stderr_str("\n");
        crate::io::raw_abort();
    }
    os_release(seg as *mut u8, total);
    STAT_HUGE_RELEASE.fetch_add(1, Ordering::Relaxed);
}

#[cold]
#[inline(never)]
pub(crate) unsafe fn free_abandoned(seg: *mut SegmentHeader, ptr: *mut u8) {
    let mut guard = ABANDONED_SEGMENTS.lock();
    let owner = (*seg).owner_tid.load(Ordering::Acquire);
    if owner != ABANDONED_TID {
        drop(guard);
        let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
        push_remote_free(&(*seg).pages[slice_idx], ptr);
        return;
    }

    let slice_idx = ((ptr as usize) - (seg as usize)) >> SLICE_SHIFT;
    let page = &mut (*seg).pages[slice_idx];
    if page.class_idx == CLASS_LARGE {
        let span = page.span_slices as usize;
        page.used = 0;
        page.span_slices = 0;
        page.block_size = 0;
        (*seg).mark_slices_free(slice_idx, span);
    } else {
        drain_remote_free(page);
        push_local_free(page, ptr);
        page.used = page.used.saturating_sub(1);
        if page.used == 0 {
            page.local_free = ptr::null_mut();
            page.bump_offset = 0;
            page.block_size = 0;
            page.span_slices = 0;
            (*seg).mark_slices_free(slice_idx, 1);
        }
    }

    if (*seg).used_slices == 0 {
        let addr = seg as usize;
        if let Some(pos) = guard.as_slice().iter().position(|&a| a == addr) {
            guard.swap_remove(pos);
        }
        release_normal_segment(seg);
    }
}
