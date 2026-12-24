//! Lock-free O(1) Radix Segment Registry for safe pointer ownership queries (`dme_owns_ptr`,
//! `dme_ptr_kind`) without ever dereferencing unmapped memory.
//!
//! Stores 2 bits per 2 MiB virtual address slot:
//! - `0` (`PTR_KIND_FOREIGN`): not owned by DME
//! - `1` (`PTR_KIND_NORMAL`): 2 MiB normal slab/large segment
//! - `2` (`PTR_KIND_HUGE_HEAD`): first 2 MiB slot of a `HugeSegment`
//! - `3` (`PTR_KIND_HUGE_CONT`): continuation 2 MiB slot of a `HugeSegment` (interior pointer!)
//!
//! Supports:
//! - ARM64 TBI / MTE tag stripping (`addr & 0x00FF_FFFF_FFFF_FFFF`)
//! - 48-bit VA fast path (2 atomic loads via static `L1_LOW`)
//! - 57-bit VA (Linux x86_64 LA57) via lazy `L0_HIGH` with explicit bounds checks
//! - 100% self-contained node allocation via `os_vm` (zero `Box::new` / `libc::malloc`).

use core::mem::size_of;
use core::ptr;
use core::sync::atomic::{AtomicPtr, AtomicU64, Ordering};

use super::os_vm::{os_alloc_aligned_rw, os_release};
use super::size_class::{SEGMENT_SHIFT, SEGMENT_SIZE};

pub const PTR_KIND_FOREIGN: u8 = 0;
pub const PTR_KIND_NORMAL: u8 = 1;
pub const PTR_KIND_HUGE_HEAD: u8 = 2;
pub const PTR_KIND_HUGE_CONT: u8 = 3;

const L2_WORDS: usize = 1024; // 1024 * 32 entries = 32,768 segments = 64 GiB per L2Node (8 KiB)
const L1_SLOTS: usize = 4096; // 4096 * 64 GiB = 256 TiB (full 48-bit VA)
const L0_SLOTS: usize = 512; // 512 * 256 TiB = 128 PiB (full 57-bit VA / LA57)

#[repr(C, align(64))]
struct L2Node {
    bits: [AtomicU64; L2_WORDS],
}

#[repr(C, align(64))]
struct L1Node {
    slots: [AtomicPtr<L2Node>; L1_SLOTS],
}

#[allow(clippy::declare_interior_mutable_const)]
const NULL_L2: AtomicPtr<L2Node> = AtomicPtr::new(ptr::null_mut());
#[allow(clippy::declare_interior_mutable_const)]
const NULL_L1: AtomicPtr<L1Node> = AtomicPtr::new(ptr::null_mut());

/// Static L1 table for the low 48-bit virtual address space (`l0_idx == 0`).
static L1_LOW: L1Node = L1Node {
    slots: [NULL_L2; L1_SLOTS],
};

/// Lazy L0 table for 57-bit VA (`l0_idx in 1..512`, e.g., x86_64 LA57).
static L0_HIGH: [AtomicPtr<L1Node>; L0_SLOTS] = [NULL_L1; L0_SLOTS];

#[inline(always)]
fn normalize_addr(ptr: *const u8) -> usize {
    let raw = ptr as usize;
    #[cfg(target_arch = "aarch64")]
    {
        // Strip Top Byte Ignore (TBI) / ARM MTE tag bits [63:56].
        raw & 0x00FF_FFFF_FFFF_FFFF
    }
    #[cfg(not(target_arch = "aarch64"))]
    {
        raw
    }
}

#[inline(always)]
fn decompose_seg_idx(seg_idx: usize) -> (usize, usize, usize, u32) {
    let l0_idx = seg_idx >> 27;
    let l1_idx = (seg_idx >> 15) & (L1_SLOTS - 1);
    let word_idx = (seg_idx & 0x7FFF) >> 5;
    let shift = ((seg_idx & 31) * 2) as u32;
    (l0_idx, l1_idx, word_idx, shift)
}

unsafe fn alloc_zeroed_node<T>() -> *mut T {
    let raw = os_alloc_aligned_rw(size_of::<T>(), 4096);
    raw as *mut T
}

unsafe fn get_or_alloc_l1(l0_idx: usize) -> *const L1Node {
    if l0_idx == 0 {
        return &L1_LOW as *const L1Node;
    }
    if l0_idx >= L0_SLOTS {
        return ptr::null();
    }
    let slot = &L0_HIGH[l0_idx];
    let existing = slot.load(Ordering::Acquire);
    if !existing.is_null() {
        return existing;
    }
    let fresh = alloc_zeroed_node::<L1Node>();
    if fresh.is_null() {
        return ptr::null();
    }
    match slot.compare_exchange(ptr::null_mut(), fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fresh,
        Err(cur) => {
            os_release(fresh as *mut u8, size_of::<L1Node>());
            cur
        }
    }
}

unsafe fn get_or_alloc_l2(l1: *const L1Node, l1_idx: usize) -> *const L2Node {
    let slot = &(*l1).slots[l1_idx];
    let existing = slot.load(Ordering::Acquire);
    if !existing.is_null() {
        return existing;
    }
    let fresh = alloc_zeroed_node::<L2Node>();
    if fresh.is_null() {
        return ptr::null();
    }
    match slot.compare_exchange(ptr::null_mut(), fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fresh,
        Err(cur) => {
            os_release(fresh as *mut u8, size_of::<L2Node>());
            cur
        }
    }
}

/// Sets the 2-bit kind for a single 2 MiB segment slot and returns the previous kind (`0..=3`).
unsafe fn set_slot_kind(seg_idx: usize, kind: u8) -> u8 {
    let (l0_idx, l1_idx, word_idx, shift) = decompose_seg_idx(seg_idx);
    let l1 = get_or_alloc_l1(l0_idx);
    if l1.is_null() {
        return PTR_KIND_FOREIGN;
    }
    let l2 = get_or_alloc_l2(l1, l1_idx);
    if l2.is_null() {
        return PTR_KIND_FOREIGN;
    }
    let word = &(*l2).bits[word_idx];
    let mask = 3u64 << shift;
    let val = ((kind & 3) as u64) << shift;
    let mut cur = word.load(Ordering::Relaxed);
    loop {
        let next = (cur & !mask) | val;
        match word.compare_exchange_weak(cur, next, Ordering::Release, Ordering::Relaxed) {
            Ok(_) => return ((cur >> shift) & 3) as u8,
            Err(actual) => cur = actual,
        }
    }
}

/// Clears the 2-bit kind for a single 2 MiB segment slot and returns the previous kind (`0..=3`).
unsafe fn clear_slot_kind(seg_idx: usize) -> u8 {
    let (l0_idx, l1_idx, word_idx, shift) = decompose_seg_idx(seg_idx);
    let l1 = if l0_idx == 0 {
        &L1_LOW as *const L1Node
    } else if l0_idx < L0_SLOTS {
        L0_HIGH[l0_idx].load(Ordering::Acquire) as *const L1Node
    } else {
        return PTR_KIND_FOREIGN;
    };
    if l1.is_null() {
        return PTR_KIND_FOREIGN;
    }
    let l2 = (*l1).slots[l1_idx].load(Ordering::Acquire);
    if l2.is_null() {
        return PTR_KIND_FOREIGN;
    }
    let word = &(*l2).bits[word_idx];
    let mask = 3u64 << shift;
    let prev = word.fetch_and(!mask, Ordering::AcqRel);
    ((prev >> shift) & 3) as u8
}

/// Queries the 2-bit DME ownership kind for any arbitrary pointer in O(1) without dereferencing it.
#[inline]
pub fn dme_ptr_kind(ptr: *const u8) -> u8 {
    if ptr.is_null() {
        return PTR_KIND_FOREIGN;
    }
    let addr = normalize_addr(ptr);
    let seg_idx = addr >> SEGMENT_SHIFT;
    let (l0_idx, l1_idx, word_idx, shift) = decompose_seg_idx(seg_idx);

    let l1: *const L1Node = if l0_idx == 0 {
        &L1_LOW as *const L1Node
    } else if l0_idx < L0_SLOTS {
        let p = L0_HIGH[l0_idx].load(Ordering::Acquire);
        if p.is_null() {
            return PTR_KIND_FOREIGN;
        }
        p
    } else {
        return PTR_KIND_FOREIGN;
    };

    // SAFETY: `l1` is either static `L1_LOW` or an OS-mapped `L1Node` that is never unmapped;
    // `l1_idx < L1_SLOTS` by bitmask.
    let l2 = unsafe { (*l1).slots[l1_idx].load(Ordering::Acquire) };
    if l2.is_null() {
        return PTR_KIND_FOREIGN;
    }
    // SAFETY: `l2` is an OS-mapped `L2Node` that is never unmapped; `word_idx < L2_WORDS` by mask.
    let word = unsafe { (*l2).bits[word_idx].load(Ordering::Acquire) };
    ((word >> shift) & 3) as u8
}

/// Returns `true` if `ptr` lies inside any DME-owned segment (Normal, Huge head, or Huge interior).
#[inline]
pub fn dme_owns_ptr(ptr: *const u8) -> bool {
    dme_ptr_kind(ptr) != PTR_KIND_FOREIGN
}

pub(crate) unsafe fn register_normal_segment(base: *const u8) {
    let seg_idx = normalize_addr(base) >> SEGMENT_SHIFT;
    let _ = set_slot_kind(seg_idx, PTR_KIND_NORMAL);
}

pub(crate) unsafe fn unregister_normal_segment(base: *const u8) -> u8 {
    let seg_idx = normalize_addr(base) >> SEGMENT_SHIFT;
    clear_slot_kind(seg_idx)
}

#[inline]
fn huge_segment_span(total_size: usize) -> usize {
    total_size.saturating_add(SEGMENT_SIZE - 1) >> SEGMENT_SHIFT
}

pub(crate) unsafe fn register_huge_segment(base: *const u8, total_size: usize) {
    let start_idx = normalize_addr(base) >> SEGMENT_SHIFT;
    let span = huge_segment_span(total_size).max(1);
    let _ = set_slot_kind(start_idx, PTR_KIND_HUGE_HEAD);
    for i in 1..span {
        let _ = set_slot_kind(start_idx + i, PTR_KIND_HUGE_CONT);
    }
}

pub(crate) unsafe fn unregister_huge_segment(base: *const u8, total_size: usize) -> u8 {
    let start_idx = normalize_addr(base) >> SEGMENT_SHIFT;
    let span = huge_segment_span(total_size).max(1);
    for i in (1..span).rev() {
        let _ = clear_slot_kind(start_idx + i);
    }
    clear_slot_kind(start_idx)
}
