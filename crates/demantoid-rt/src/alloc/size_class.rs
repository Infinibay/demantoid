//! Segment geometry, segregated size classes (<= 12.5% internal waste), allocation hints,
//! and atomic telemetry counters.

use core::sync::atomic::{AtomicUsize, Ordering};

pub const SEGMENT_SHIFT: usize = 21;
pub const SEGMENT_SIZE: usize = 1 << SEGMENT_SHIFT; // 2 MiB
pub const SEGMENT_MASK: usize = !(SEGMENT_SIZE - 1);

pub const SLICE_SHIFT: usize = 16;
pub const SLICE_SIZE: usize = 1 << SLICE_SHIFT; // 64 KiB
pub const SLICES_PER_SEGMENT: usize = SEGMENT_SIZE / SLICE_SIZE; // 32
pub const USABLE_SLICES_PER_SEGMENT: usize = SLICES_PER_SEGMENT - 1; // 31 (slice 0 = header)

pub const MAX_SMALL_SIZE: usize = 32 * 1024; // 32 KiB
pub const MAX_LARGE_SIZE: usize = USABLE_SLICES_PER_SEGMENT * SLICE_SIZE; // 1984 KiB

/// Number of segregated small/medium size classes (16 B .. 32 KiB, <= 12.5% internal waste).
pub const NUM_SIZE_CLASSES: usize = 41;

pub const SIZE_CLASSES: [usize; NUM_SIZE_CLASSES] = [
    16, 24, 32, 48, 64, 80, 96, 112, 128, // 0..=8
    160, 192, 224, 256, 320, 384, 448, 512, // 9..=16
    640, 768, 896, 1024, 1280, 1536, 1792, 2048, // 17..=24
    2560, 3072, 3584, 4096, 5120, 6144, 7168, 8192, // 25..=32
    10240, 12288, 14336, 16384, 20480, 24576, 28672, 32768, // 33..=40
];

/// Allocation hint emitted by the runtime or compiler (Phase 2+ supplies static hints).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocHint {
    General = 0,
    Immutable = 1,
    Growable = 2,
    Scratch = 3,
    Pool = 4,
}

/// Global telemetry snapshot (lock-free atomic counters).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct DmeStats {
    pub segments_allocated: usize,
    pub segments_released: usize,
    pub huge_allocated: usize,
    pub huge_released: usize,
    pub pages_decommitted: usize,
    pub remote_frees: usize,
    pub mremap_grows: usize,
    pub inplace_slice_grows: usize,
}

pub(crate) static STAT_SEG_ALLOC: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_SEG_RELEASE: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_HUGE_ALLOC: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_HUGE_RELEASE: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_PAGES_DECOMMIT: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_REMOTE_FREES: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_MREMAP_GROWS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static STAT_INPLACE_SLICE_GROWS: AtomicUsize = AtomicUsize::new(0);

/// Branchless O(1) lookup table for sizes 0..=256 (indexed by `(size + 7) >> 3`).
static SMALL_CLASS_LUT: [u8; 33] = [
    0, // 0
    0, 0, // 1..=16 -> class 0 (16)
    1, // 17..=24 -> class 1 (24)
    2, // 25..=32 -> class 2 (32)
    3, 3, // 33..=48 -> class 3 (48)
    4, 4, // 49..=64 -> class 4 (64)
    5, 5, // 65..=80 -> class 5 (80)
    6, 6, // 81..=96 -> class 6 (96)
    7, 7, // 97..=112 -> class 7 (112)
    8, 8, // 113..=128 -> class 8 (128)
    9, 9, 9, 9, // 129..=160 -> class 9 (160)
    10, 10, 10, 10, // 161..=192 -> class 10 (192)
    11, 11, 11, 11, // 193..=224 -> class 11 (224)
    12, 12, 12, 12, // 225..=256 -> class 12 (256)
];

/// Returns an $O(1)$ size class index in `0..NUM_SIZE_CLASSES` for `size <= MAX_SMALL_SIZE`.
#[inline(always)]
pub fn size_to_class(size: usize) -> usize {
    if size <= 256 {
        return SMALL_CLASS_LUT[(size + 7) >> 3] as usize;
    }
    let w = size - 1;
    let msb = (usize::BITS - 1 - w.leading_zeros()) as usize;
    let bin = (w >> (msb - 2)) & 3;
    9 + (msb - 7) * 4 + bin
}

/// Returns a snapshot of global DME telemetry counters.
pub fn dme_stats() -> DmeStats {
    DmeStats {
        segments_allocated: STAT_SEG_ALLOC.load(Ordering::Relaxed),
        segments_released: STAT_SEG_RELEASE.load(Ordering::Relaxed),
        huge_allocated: STAT_HUGE_ALLOC.load(Ordering::Relaxed),
        huge_released: STAT_HUGE_RELEASE.load(Ordering::Relaxed),
        pages_decommitted: STAT_PAGES_DECOMMIT.load(Ordering::Relaxed),
        remote_frees: STAT_REMOTE_FREES.load(Ordering::Relaxed),
        mremap_grows: STAT_MREMAP_GROWS.load(Ordering::Relaxed),
        inplace_slice_grows: STAT_INPLACE_SLICE_GROWS.load(Ordering::Relaxed),
    }
}
