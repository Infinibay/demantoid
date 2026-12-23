//! Runtime CPU feature detection (`x86_64` CPUID & `aarch64` HWCAP/sysctl),
//! cycle counter, spin-wait hint, and non-temporal streaming memory copy.
//!
//! Feature bit assignments are shared between `demantoid-rt`, `demantoid-ast`,
//! and `demantoid-codegen-llvm` so `dispatch cpu` and `#[multiversion]` compile
//! down to a single cached atomic load + bitmask test.

use core::sync::atomic::{AtomicU64, Ordering};

use crate::string::DmStr;

// Canonical CPU feature bit positions (must match `demantoid_ast::cpu_feature_bit`).
// x86_64 features (bits 0..=31)
pub const CPU_FEAT_X86_SSE2: u64 = 1 << 0;
pub const CPU_FEAT_X86_SSSE3: u64 = 1 << 1;
pub const CPU_FEAT_X86_SSE41: u64 = 1 << 2;
pub const CPU_FEAT_X86_SSE42: u64 = 1 << 3;
pub const CPU_FEAT_X86_POPCNT: u64 = 1 << 4;
pub const CPU_FEAT_X86_AVX: u64 = 1 << 5;
pub const CPU_FEAT_X86_AVX2: u64 = 1 << 6;
pub const CPU_FEAT_X86_FMA: u64 = 1 << 7;
pub const CPU_FEAT_X86_BMI1: u64 = 1 << 8;
pub const CPU_FEAT_X86_BMI2: u64 = 1 << 9;
pub const CPU_FEAT_X86_ADX: u64 = 1 << 10;
pub const CPU_FEAT_X86_AES: u64 = 1 << 11;
pub const CPU_FEAT_X86_PCLMULQDQ: u64 = 1 << 12;
pub const CPU_FEAT_X86_SHA: u64 = 1 << 13;
pub const CPU_FEAT_X86_CX16: u64 = 1 << 14;
pub const CPU_FEAT_X86_F16C: u64 = 1 << 15;
pub const CPU_FEAT_X86_AVX512F: u64 = 1 << 16;
pub const CPU_FEAT_X86_AVX512BW: u64 = 1 << 17;
pub const CPU_FEAT_X86_AVX512VL: u64 = 1 << 18;
pub const CPU_FEAT_X86_AVX512VNNI: u64 = 1 << 19;
pub const CPU_FEAT_X86_AVX512BF16: u64 = 1 << 20;

// aarch64 features (bits 32..=62)
pub const CPU_FEAT_ARM_NEON: u64 = 1 << 32;
pub const CPU_FEAT_ARM_CRC: u64 = 1 << 33;
pub const CPU_FEAT_ARM_AES: u64 = 1 << 34;
pub const CPU_FEAT_ARM_PMULL: u64 = 1 << 35;
pub const CPU_FEAT_ARM_SHA2: u64 = 1 << 36;
pub const CPU_FEAT_ARM_SHA3: u64 = 1 << 37;
pub const CPU_FEAT_ARM_LSE: u64 = 1 << 38;
pub const CPU_FEAT_ARM_DOTPROD: u64 = 1 << 39;
pub const CPU_FEAT_ARM_FP16: u64 = 1 << 40;
pub const CPU_FEAT_ARM_BF16: u64 = 1 << 41;
pub const CPU_FEAT_ARM_SVE: u64 = 1 << 42;
pub const CPU_FEAT_ARM_SVE2: u64 = 1 << 43;

// Sentinel bit 63 marks cache initialized.
const CPU_FEAT_INITIALIZED: u64 = 1 << 63;

static CACHED_CPU_MASK: AtomicU64 = AtomicU64::new(0);

fn detect_cpu_features() -> u64 {
    #[allow(unused_mut)]
    let mut mask: u64 = CPU_FEAT_INITIALIZED;

    #[cfg(target_arch = "x86_64")]
    {
        mask |= CPU_FEAT_X86_SSE2;
        if std::arch::is_x86_feature_detected!("ssse3") {
            mask |= CPU_FEAT_X86_SSSE3;
        }
        if std::arch::is_x86_feature_detected!("sse4.1") {
            mask |= CPU_FEAT_X86_SSE41;
        }
        if std::arch::is_x86_feature_detected!("sse4.2") {
            mask |= CPU_FEAT_X86_SSE42;
        }
        if std::arch::is_x86_feature_detected!("popcnt") {
            mask |= CPU_FEAT_X86_POPCNT;
        }
        if std::arch::is_x86_feature_detected!("avx") {
            mask |= CPU_FEAT_X86_AVX;
        }
        if std::arch::is_x86_feature_detected!("avx2") {
            mask |= CPU_FEAT_X86_AVX2;
        }
        if std::arch::is_x86_feature_detected!("fma") {
            mask |= CPU_FEAT_X86_FMA;
        }
        if std::arch::is_x86_feature_detected!("bmi1") {
            mask |= CPU_FEAT_X86_BMI1;
        }
        if std::arch::is_x86_feature_detected!("bmi2") {
            mask |= CPU_FEAT_X86_BMI2;
        }
        if std::arch::is_x86_feature_detected!("adx") {
            mask |= CPU_FEAT_X86_ADX;
        }
        if std::arch::is_x86_feature_detected!("aes") {
            mask |= CPU_FEAT_X86_AES;
        }
        if std::arch::is_x86_feature_detected!("pclmulqdq") {
            mask |= CPU_FEAT_X86_PCLMULQDQ;
        }
        if std::arch::is_x86_feature_detected!("sha") {
            mask |= CPU_FEAT_X86_SHA;
        }
        if std::arch::is_x86_feature_detected!("cmpxchg16b") {
            mask |= CPU_FEAT_X86_CX16;
        }
        if std::arch::is_x86_feature_detected!("f16c") {
            mask |= CPU_FEAT_X86_F16C;
        }
        if std::arch::is_x86_feature_detected!("avx512f") {
            mask |= CPU_FEAT_X86_AVX512F;
        }
        if std::arch::is_x86_feature_detected!("avx512bw") {
            mask |= CPU_FEAT_X86_AVX512BW;
        }
        if std::arch::is_x86_feature_detected!("avx512vl") {
            mask |= CPU_FEAT_X86_AVX512VL;
        }
        if std::arch::is_x86_feature_detected!("avx512vnni") {
            mask |= CPU_FEAT_X86_AVX512VNNI;
        }
        if std::arch::is_x86_feature_detected!("avx512bf16") {
            mask |= CPU_FEAT_X86_AVX512BF16;
        }
    }

    #[cfg(target_arch = "aarch64")]
    {
        mask |= CPU_FEAT_ARM_NEON;
        if std::arch::is_aarch64_feature_detected!("crc") {
            mask |= CPU_FEAT_ARM_CRC;
        }
        if std::arch::is_aarch64_feature_detected!("aes") {
            mask |= CPU_FEAT_ARM_AES;
        }
        if std::arch::is_aarch64_feature_detected!("pmull") {
            mask |= CPU_FEAT_ARM_PMULL;
        }
        if std::arch::is_aarch64_feature_detected!("sha2") {
            mask |= CPU_FEAT_ARM_SHA2;
        }
        if std::arch::is_aarch64_feature_detected!("sha3") {
            mask |= CPU_FEAT_ARM_SHA3;
        }
        if std::arch::is_aarch64_feature_detected!("lse") {
            mask |= CPU_FEAT_ARM_LSE;
        }
        if std::arch::is_aarch64_feature_detected!("dotprod") {
            mask |= CPU_FEAT_ARM_DOTPROD;
        }
        if std::arch::is_aarch64_feature_detected!("fp16") {
            mask |= CPU_FEAT_ARM_FP16;
        }
        if std::arch::is_aarch64_feature_detected!("bf16") {
            mask |= CPU_FEAT_ARM_BF16;
        }
        if std::arch::is_aarch64_feature_detected!("sve") {
            mask |= CPU_FEAT_ARM_SVE;
        }
        if std::arch::is_aarch64_feature_detected!("sve2") {
            mask |= CPU_FEAT_ARM_SVE2;
        }
    }

    mask
}

/// Returns the cached 64-bit hardware feature bitmask (bit 63 stripped).
#[no_mangle]
pub extern "C" fn dm_cpu_feature_mask() -> u64 {
    let cached = CACHED_CPU_MASK.load(Ordering::Relaxed);
    if (cached & CPU_FEAT_INITIALIZED) != 0 {
        return cached & !CPU_FEAT_INITIALIZED;
    }
    let detected = detect_cpu_features();
    CACHED_CPU_MASK.store(detected, Ordering::Relaxed);
    detected & !CPU_FEAT_INITIALIZED
}

/// Fast bitmask check used by `dispatch cpu` and `#[multiversion]`.
#[no_mangle]
pub extern "C" fn dm_cpu_mask_matches(required: u64) -> bool {
    (dm_cpu_feature_mask() & required) == required
}

fn feature_name_to_bit(name: &str) -> u64 {
    match name {
        // Architecture-qualified or canonical x86_64 names
        "sse2" | "x86_64:sse2" => CPU_FEAT_X86_SSE2,
        "ssse3" | "x86_64:ssse3" => CPU_FEAT_X86_SSSE3,
        "sse4.1" | "sse41" | "x86_64:sse4.1" => CPU_FEAT_X86_SSE41,
        "sse4.2" | "sse42" | "x86_64:sse4.2" => CPU_FEAT_X86_SSE42,
        "popcnt" | "x86_64:popcnt" => CPU_FEAT_X86_POPCNT,
        "avx" | "x86_64:avx" => CPU_FEAT_X86_AVX,
        "avx2" | "x86_64:avx2" => CPU_FEAT_X86_AVX2,
        "fma" | "x86_64:fma" => CPU_FEAT_X86_FMA,
        "bmi1" | "bmi" | "x86_64:bmi1" => CPU_FEAT_X86_BMI1,
        "bmi2" | "x86_64:bmi2" => CPU_FEAT_X86_BMI2,
        "adx" | "x86_64:adx" => CPU_FEAT_X86_ADX,
        "pclmulqdq" | "pclmul" | "x86_64:pclmulqdq" | "x86_64:pclmul" => CPU_FEAT_X86_PCLMULQDQ,
        "sha" | "sha-ni" | "x86_64:sha" => CPU_FEAT_X86_SHA,
        "cx16" | "cmpxchg16b" | "x86_64:cx16" => CPU_FEAT_X86_CX16,
        "f16c" | "x86_64:f16c" => CPU_FEAT_X86_F16C,
        "avx512f" | "x86_64:avx512f" => CPU_FEAT_X86_AVX512F,
        "avx512bw" | "x86_64:avx512bw" => CPU_FEAT_X86_AVX512BW,
        "avx512vl" | "x86_64:avx512vl" => CPU_FEAT_X86_AVX512VL,
        "avx512vnni" | "x86_64:avx512vnni" => CPU_FEAT_X86_AVX512VNNI,
        "avx512bf16" | "x86_64:avx512bf16" => CPU_FEAT_X86_AVX512BF16,
        "x86_64:aes" => CPU_FEAT_X86_AES,
        // Architecture-qualified or canonical aarch64 names
        "neon" | "aarch64:neon" | "arm64:neon" => CPU_FEAT_ARM_NEON,
        "crc" | "crc32" | "aarch64:crc" | "arm64:crc" => CPU_FEAT_ARM_CRC,
        "aarch64:aes" | "arm64:aes" => CPU_FEAT_ARM_AES,
        "pmull" | "aarch64:pmull" | "arm64:pmull" => CPU_FEAT_ARM_PMULL,
        "sha2" | "aarch64:sha2" | "arm64:sha2" => CPU_FEAT_ARM_SHA2,
        "sha3" | "aarch64:sha3" | "arm64:sha3" => CPU_FEAT_ARM_SHA3,
        "lse" | "aarch64:lse" | "arm64:lse" => CPU_FEAT_ARM_LSE,
        "dotprod" | "aarch64:dotprod" | "arm64:dotprod" => CPU_FEAT_ARM_DOTPROD,
        "fp16" | "aarch64:fp16" | "arm64:fp16" => CPU_FEAT_ARM_FP16,
        "bf16" | "aarch64:bf16" | "arm64:bf16" => CPU_FEAT_ARM_BF16,
        "sve" | "aarch64:sve" | "arm64:sve" => CPU_FEAT_ARM_SVE,
        "sve2" | "aarch64:sve2" | "arm64:sve2" => CPU_FEAT_ARM_SVE2,
        // Cross-arch ambiguous name `aes`: resolves to host arch's AES bit.
        "aes" => {
            #[cfg(target_arch = "aarch64")]
            {
                CPU_FEAT_ARM_AES
            }
            #[cfg(not(target_arch = "aarch64"))]
            {
                CPU_FEAT_X86_AES
            }
        }
        _ => 0,
    }
}

/// Checks whether the current host CPU supports the named feature (or comma-separated list).
#[no_mangle]
pub unsafe extern "C" fn dm_cpu_has_feature(s: *const DmStr) -> bool {
    if s.is_null() {
        return false;
    }
    let view = &*s;
    if view.ptr.is_null() || view.len == 0 {
        return false;
    }
    let Ok(raw) = core::str::from_utf8(core::slice::from_raw_parts(view.ptr, view.len)) else {
        return false;
    };
    let mask = dm_cpu_feature_mask();
    let mut any = false;
    for part in raw.split(',') {
        let feat = part.trim();
        if feat.is_empty() {
            continue;
        }
        any = true;
        let bit = feature_name_to_bit(feat);
        if bit == 0 || (mask & bit) == 0 {
            return false;
        }
    }
    any
}

/// Emits a CPU spin-wait hint (`PAUSE` on x86_64, `YIELD`/`ISB` on aarch64).
#[no_mangle]
pub extern "C" fn dm_cpu_spin_hint() {
    core::hint::spin_loop();
}

/// Reads the hardware timestamp / cycle counter (`RDTSC` on x86_64, `CNTVCT_EL0` on aarch64).
#[no_mangle]
pub extern "C" fn dm_cpu_cycles() -> u64 {
    #[cfg(target_arch = "x86_64")]
    {
        // SAFETY: RDTSC is baseline on every x86_64 processor.
        unsafe { core::arch::x86_64::_rdtsc() }
    }
    #[cfg(target_arch = "aarch64")]
    {
        let cnt: u64;
        // SAFETY: CNTVCT_EL0 is readable from EL0 on AArch64.
        unsafe {
            core::arch::asm!("mrs {}, cntvct_el0", out(reg) cnt, options(nomem, nostack, preserves_flags));
        }
        cnt
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        crate::time::dm_rt_time_monotonic_ns() as u64
    }
}

/// Non-temporal streaming memory copy (uses `_mm_stream_si128` on aligned 16B blocks on x86_64,
/// bypassing L1/L2 cache pollution for large framebuffers/DMA buffers).
#[no_mangle]
pub unsafe extern "C" fn dm_mem_stream_copy(dst: *mut u8, src: *const u8, len: usize) {
    if dst.is_null() || src.is_null() || len == 0 {
        return;
    }
    #[cfg(target_arch = "x86_64")]
    {
        use core::arch::x86_64::{_mm_loadu_si128, _mm_sfence, _mm_stream_si128, __m128i};
        // Only engage streaming stores for >= 256 bytes to amortize sfence.
        if len >= 256 {
            let mut off = 0usize;
            let align_rem = (dst as usize) & 15;
            if align_rem != 0 {
                let prefix = 16 - align_rem;
                core::ptr::copy_nonoverlapping(src, dst, prefix);
                off = prefix;
            }
            while off + 16 <= len {
                let v = _mm_loadu_si128(src.add(off) as *const __m128i);
                _mm_stream_si128(dst.add(off) as *mut __m128i, v);
                off += 16;
            }
            _mm_sfence();
            if off < len {
                core::ptr::copy_nonoverlapping(src.add(off), dst.add(off), len - off);
            }
            return;
        }
    }
    core::ptr::copy_nonoverlapping(src, dst, len);
}
