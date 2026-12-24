//! Runtime allocation profiles (`DmeProfile`): adapts hot-cache size, OS decommit
//! aggressiveness, Huge Page hints, and write pre-faulting to workload requirements.

use core::sync::atomic::{AtomicU8, Ordering};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum DmeProfile {
    /// General-purpose default: 512 KiB hot slice cache, lazy OS decommit.
    #[default]
    Balanced = 0,
    /// CLIs, containers, strict RSS limits: minimal hot cache, immediate OS decommit.
    LowFootprint = 1,
    /// Memory-intensive servers/analytics: 2 MiB hot cache, THP huge-page hints.
    Throughput = 2,
    /// Low-latency / real-time loops: pre-faults new segments (`MADV_POPULATE_WRITE`) to avoid
    /// minor page-fault latency spikes.
    Realtime = 3,
    /// Hardened debug mode: double-free bitmap checks, `0xCD`/`0xDD` poisoning, per-thread FIFO
    /// quarantine, and strict cross-allocator validation.
    Debug = 4,
}

impl DmeProfile {
    #[inline]
    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::LowFootprint,
            2 => Self::Throughput,
            3 => Self::Realtime,
            4 => Self::Debug,
            _ => Self::Balanced,
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "balanced" | "default" => Some(Self::Balanced),
            "low-footprint" | "low_footprint" | "low" | "compact" => Some(Self::LowFootprint),
            "throughput" | "high" | "fast" => Some(Self::Throughput),
            "realtime" | "real-time" | "rt" | "low-latency" => Some(Self::Realtime),
            "debug" | "hardened" | "check" => Some(Self::Debug),
            _ => None,
        }
    }

    #[inline]
    pub fn hot_free_slice_limit(self) -> usize {
        match self {
            Self::Balanced => 32,    // 2 MiB (1 full segment hot before lazy decommit)
            Self::LowFootprint => 1, // 64 KiB
            Self::Throughput => 64,  // 4 MiB
            Self::Realtime => 32,    // 2 MiB
            Self::Debug => 16,       // 1 MiB
        }
    }

    #[inline]
    pub fn immediate_decommit(self) -> bool {
        matches!(self, Self::LowFootprint)
    }

    #[inline]
    pub fn release_last_empty_segment(self) -> bool {
        matches!(self, Self::LowFootprint)
    }

    #[inline]
    pub fn max_cached_segments(self) -> usize {
        match self {
            Self::LowFootprint => 0,
            Self::Balanced => 2,
            Self::Throughput => 4,
            Self::Realtime => 4,
            Self::Debug => 2,
        }
    }

    #[inline]
    pub fn hint_hugepage_segments(self) -> bool {
        matches!(self, Self::Throughput)
    }

    #[inline]
    pub fn prefault_segments(self) -> bool {
        matches!(self, Self::Realtime)
    }

    #[inline]
    pub fn is_debug(self) -> bool {
        matches!(self, Self::Debug)
    }
}

const PROFILE_UNINIT: u8 = 255;
static ACTIVE_PROFILE: AtomicU8 = AtomicU8::new(PROFILE_UNINIT);
static CHECK_FLAG: AtomicU8 = AtomicU8::new(PROFILE_UNINIT);

#[inline]
pub fn dme_get_profile() -> DmeProfile {
    let cur = ACTIVE_PROFILE.load(Ordering::Relaxed);
    if cur != PROFILE_UNINIT {
        return DmeProfile::from_u8(cur);
    }
    let resolved = if std::env::var("DM_ALLOC_DEBUG")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes" | "on"))
        .unwrap_or(false)
    {
        DmeProfile::Debug
    } else {
        std::env::var("DM_ALLOC_PROFILE")
            .ok()
            .and_then(|v| DmeProfile::from_str_opt(&v))
            .unwrap_or(DmeProfile::Balanced)
    };
    let _ = ACTIVE_PROFILE.compare_exchange(
        PROFILE_UNINIT,
        resolved as u8,
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
    DmeProfile::from_u8(ACTIVE_PROFILE.load(Ordering::Relaxed))
}

#[inline]
pub fn dme_set_profile(profile: DmeProfile) {
    ACTIVE_PROFILE.store(profile as u8, Ordering::Relaxed);
}

#[inline]
pub fn dme_is_debug() -> bool {
    dme_get_profile().is_debug()
}

/// Returns true when strict pointer ownership checks are enabled on `dme_free`
/// (`DmeProfile::Debug` or `DM_ALLOC_CHECK=1`).
#[inline]
pub fn dme_check_enabled() -> bool {
    if dme_is_debug() {
        return true;
    }
    let cur = CHECK_FLAG.load(Ordering::Relaxed);
    if cur != PROFILE_UNINIT {
        return cur != 0;
    }
    let enabled = std::env::var("DM_ALLOC_CHECK")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes" | "on"))
        .unwrap_or(false);
    let _ = CHECK_FLAG.compare_exchange(
        PROFILE_UNINIT,
        u8::from(enabled),
        Ordering::Relaxed,
        Ordering::Relaxed,
    );
    CHECK_FLAG.load(Ordering::Relaxed) != 0
}
