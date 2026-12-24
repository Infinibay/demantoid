# Demantoid Standard Library — Runtime CPU Feature Detection, Cycle Counter & Spin-Wait Hints
# 100% `no_alloc`: zero heap allocations, safe across x86_64 and ARM64 (AArch64).

module StdCoreCpu
no_alloc

# ============================================================
# Verified Spin-Wait & Backoff Kernels (Formally Verified)
# ============================================================

pub verified total def backoff_next(spins: UInt64, max_spins: UInt64) -> res: UInt64
  requires max_spins >= 1 && max_spins <= 65536
  ensures  res >= 1 && res <= max_spins

  if spins == 0
    1
  elsif spins >= max_spins
    max_spins
  elsif spins * 2 > max_spins
    max_spins
  else
    spins * 2
  end
end

# ============================================================
# Hardware Feature Queries, Cycle Counter & Spin-Wait Primitives
# ============================================================

# Returns the cached 64-bit hardware CPU feature bitmask (CPUID / AT_HWCAP).
pub def feature_mask -> UInt64
  Cpu.feature_mask
end

# Checks whether the host CPU supports the given feature (or comma-separated list),
# e.g. `cpu.has_feature?("avx2,fma")`, `cpu.has_feature?("aes")`, `cpu.has_feature?("crc")`.
pub def has_feature?(name: StrView) -> Bool
  Cpu.has_feature?(name)
end

# Fast bitmask check against the cached hardware feature mask.
pub def mask_matches?(required_mask: UInt64) -> Bool
  Cpu.mask_matches?(required_mask)
end

# Emits a single inline CPU spin-wait hint (`PAUSE` on x86_64, `YIELD` on ARM64).
pub def spin_hint
  Cpu.spin_hint
end

# Reads the hardware timestamp / cycle counter (`RDTSC` on x86_64, `CNTVCT_EL0` on ARM64).
pub def cycles -> UInt64
  Cpu.cycles
end

# Emits `count` consecutive CPU spin-wait hints (useful for bounded exponential backoff).
pub def spin_pause(count: UInt64)
  i: UInt64 = 0_u64
  while i < count
    Cpu.spin_hint
    i += 1_u64
  end
end
