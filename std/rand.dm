# Demantoid Standard Library — Kernel CSPRNG, Seedable PRNGs (SplitMix64 & Xoshiro256++), Distributions & Shuffle
# 100% backwards-compatible with v0.2 APIs (`Rng`, `rand_shuffle_i64!`, `uuid_v4!`).

module StdRand

extern_spec("dm_rt")
  def dm_sys_csprng_u64 -> UInt64 as "dm_sys_csprng_u64"
  def dm_sys_csprng_fill(buf: RawPtr, len: Int64) -> Int32 as "dm_sys_csprng_fill"
end

# ============================================================================
# Lean 4 Verified Range & Bounds Kernels
# ============================================================================

pub verified total def rand_range_span(lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi && lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 1 && res == hi - lo + 1

  hi - lo + 1
end

pub verified total def rand_map_index(raw: Int64, span: Int64) -> res: Int64
  requires raw >= 0 && span > 0
  ensures  res >= 0 && res < span

  r = raw % span
  if r >= 0 && r < span
    r
  else
    0
  end
end

pub verified total def rand_clamp_count(n: Int64) -> res: Int64
  ensures res >= 0

  if n < 0
    0
  else
    n
  end
end

# ============================================================================
# Internal Mixing & Bitwise Helpers
# ============================================================================

def rand_splitmix_mix(s: UInt64) -> UInt64
  z = (s ^ (s >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
  z = (z ^ (z >> 27_u64)) * 0x94d049bb133111eb_u64
  z ^ (z >> 31_u64)
end

def rand_rotl64(x: UInt64, k: UInt64) -> UInt64
  (x << k) | (x >> (64_u64 - k))
end

def rand_hex_lower(n: UInt64) -> UInt8
  v = (n & 15_u64).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

# ============================================================================
# Kernel CSPRNG (getrandom / /dev/urandom via runtime shim)
# ============================================================================

pub def csprng_u64 -> UInt64
  trusted(reason: "dm_sys_csprng_u64 reads 8 bytes from OS CSPRNG (getrandom/urandom) with no pointers") do
    dm_rt.dm_sys_csprng_u64
  end
end

pub def csprng_bytes(n: Int64) -> Array[UInt8]
  count = rand_clamp_count(n)
  out = Array[UInt8].with_capacity(if count > 0 then count.to_u64 else 1_u64 end)
  i = 0
  while i < count
    w = csprng_u64
    b = 0
    while b < 8 && i < count
      out.push!(((w >> (b * 8).to_u64) & 255_u64).to_u8)
      b += 1
      i += 1
    end
  end
  out
end

# Unbiased rejection sampling over [lo, hi] using OS CSPRNG (zero modulo bias)
pub def csprng_range(lo: Int64, hi: Int64) -> Int64
  return lo if hi <= lo
  diff: UInt64 = (hi - lo).to_u64
  span: UInt64 = diff + 1_u64
  return csprng_u64.to_i64 if span == 0_u64
  threshold: UInt64 = (0_u64 - span) % span
  while true
    r = csprng_u64
    if r >= threshold
      return lo + (r % span).to_i64
    end
  end
  lo
end

# ============================================================================
# Rng (SplitMix64 — Preserved v0.2 API + Unbiased & CSPRNG-Seeded Extensions)
# ============================================================================

pub struct Rng
  state: UInt64
end

impl Rng
  pub def seeded(seed: UInt64) -> Rng
    Rng.new(state: seed)
  end

  pub def from_clock -> Rng
    t1 = Clock.now_ms.to_u64
    t2 = Clock.monotonic_ns.to_u64
    mixed = rand_splitmix_mix(t1 ^ (t2 << 13_u64) ^ 0x9e3779b97f4a7c15_u64)
    Rng.new(state: mixed)
  end

  pub def from_csprng -> Rng
    Rng.new(state: csprng_u64)
  end

  pub def next_u64! -> UInt64
    @state = @state + 0x9e3779b97f4a7c15_u64
    rand_splitmix_mix(@state)
  end

  pub def next_i64_range!(lo: Int64, hi: Int64) -> Int64
    return lo if hi <= lo
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = rand_splitmix_mix(@state)
    span = (hi - lo).to_u64 + 1_u64
    lo + (raw % span).to_i64
  end

  # Unbiased rejection-sampled integer in [lo, hi]
  pub def next_i64_unbiased!(lo: Int64, hi: Int64) -> Int64
    return lo if hi <= lo
    diff: UInt64 = (hi - lo).to_u64
    span: UInt64 = diff + 1_u64
    if span == 0_u64
      @state = @state + 0x9e3779b97f4a7c15_u64
      return rand_splitmix_mix(@state).to_i64
    end
    threshold: UInt64 = (0_u64 - span) % span
    while true
      @state = @state + 0x9e3779b97f4a7c15_u64
      r = rand_splitmix_mix(@state)
      if r >= threshold
        return lo + (r % span).to_i64
      end
    end
    lo
  end

  pub def next_f64! -> Float64
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = rand_splitmix_mix(@state)
    (raw >> 11_u64).to_f64 / 9007199254740992.0
  end

  pub def next_bool! -> Bool
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = rand_splitmix_mix(@state)
    (raw >> 63_u64) == 1_u64
  end

  pub def coin_flip!(prob: Float64) -> Bool
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = rand_splitmix_mix(@state)
    f = (raw >> 11_u64).to_f64 / 9007199254740992.0
    f < prob
  end

  pub def next_bytes!(n: Int64) -> Array[UInt8]
    count = rand_clamp_count(n)
    out = Array[UInt8].with_capacity(if count > 0 then count.to_u64 else 1_u64 end)
    i = 0
    while i < count
      @state = @state + 0x9e3779b97f4a7c15_u64
      w = rand_splitmix_mix(@state)
      b = 0
      while b < 8 && i < count
        out.push!(((w >> (b * 8).to_u64) & 255_u64).to_u8)
        b += 1
        i += 1
      end
    end
    out
  end
end

# ============================================================================
# Xoshiro256++ (256-bit High-Quality PRNG — Blackman & Vigna)
# ============================================================================

pub struct Xoshiro256
  s: FixedArray[UInt64, 4]
end

impl Xoshiro256
  pub def seeded(seed: UInt64) -> Xoshiro256
    st = seed
    arr: FixedArray[UInt64, 4] = FixedArray.filled(0_u64)
    i = 0
    while i < 4
      st = st + 0x9e3779b97f4a7c15_u64
      arr[i] = rand_splitmix_mix(st)
      i += 1
    end
    # Ensure non-zero state
    if arr[0] == 0_u64 && arr[1] == 0_u64 && arr[2] == 0_u64 && arr[3] == 0_u64
      arr[0] = 0x9e3779b97f4a7c15_u64
    end
    Xoshiro256.new(s: arr)
  end

  pub def from_csprng -> Xoshiro256
    arr: FixedArray[UInt64, 4] = FixedArray.filled(0_u64)
    arr[0] = csprng_u64
    arr[1] = csprng_u64
    arr[2] = csprng_u64
    arr[3] = csprng_u64
    if arr[0] == 0_u64 && arr[1] == 0_u64 && arr[2] == 0_u64 && arr[3] == 0_u64
      arr[0] = 1_u64
    end
    Xoshiro256.new(s: arr)
  end

  pub def next_u64! -> UInt64
    result = rand_rotl64(@s[0] + @s[3], 23_u64) + @s[0]
    t = @s[1] << 17_u64
    @s[2] = @s[2] ^ @s[0]
    @s[3] = @s[3] ^ @s[1]
    @s[1] = @s[1] ^ @s[2]
    @s[0] = @s[0] ^ @s[3]
    @s[2] = @s[2] ^ t
    @s[3] = rand_rotl64(@s[3], 45_u64)
    result
  end

  pub def next_i64_unbiased!(lo: Int64, hi: Int64) -> Int64
    return lo if hi <= lo
    diff: UInt64 = (hi - lo).to_u64
    span: UInt64 = diff + 1_u64
    if span == 0_u64
      result = rand_rotl64(@s[0] + @s[3], 23_u64) + @s[0]
      t = @s[1] << 17_u64
      @s[2] = @s[2] ^ @s[0]
      @s[3] = @s[3] ^ @s[1]
      @s[1] = @s[1] ^ @s[2]
      @s[0] = @s[0] ^ @s[3]
      @s[2] = @s[2] ^ t
      @s[3] = rand_rotl64(@s[3], 45_u64)
      return result.to_i64
    end
    threshold: UInt64 = (0_u64 - span) % span
    while true
      r = rand_rotl64(@s[0] + @s[3], 23_u64) + @s[0]
      t = @s[1] << 17_u64
      @s[2] = @s[2] ^ @s[0]
      @s[3] = @s[3] ^ @s[1]
      @s[1] = @s[1] ^ @s[2]
      @s[0] = @s[0] ^ @s[3]
      @s[2] = @s[2] ^ t
      @s[3] = rand_rotl64(@s[3], 45_u64)
      if r >= threshold
        return lo + (r % span).to_i64
      end
    end
    lo
  end

  pub def next_f64! -> Float64
    r = rand_rotl64(@s[0] + @s[3], 23_u64) + @s[0]
    t = @s[1] << 17_u64
    @s[2] = @s[2] ^ @s[0]
    @s[3] = @s[3] ^ @s[1]
    @s[1] = @s[1] ^ @s[2]
    @s[0] = @s[0] ^ @s[3]
    @s[2] = @s[2] ^ t
    @s[3] = rand_rotl64(@s[3], 45_u64)
    (r >> 11_u64).to_f64 / 9007199254740992.0
  end

  pub def next_bool! -> Bool
    r = rand_rotl64(@s[0] + @s[3], 23_u64) + @s[0]
    t = @s[1] << 17_u64
    @s[2] = @s[2] ^ @s[0]
    @s[3] = @s[3] ^ @s[1]
    @s[1] = @s[1] ^ @s[2]
    @s[0] = @s[0] ^ @s[3]
    @s[2] = @s[2] ^ t
    @s[3] = rand_rotl64(@s[3], 45_u64)
    (r >> 63_u64) == 1_u64
  end
end

# ============================================================================
# Continuous Distributions & Fisher-Yates Shuffles
# ============================================================================

# Box-Muller transform for Normal(mean, stddev)
pub def rand_normal_f64!(mut rng: Rng, mean: Float64, stddev: Float64) -> Float64
  u1 = rng.next_f64!
  while u1 <= 0.000000000000001
    u1 = rng.next_f64!
  end
  u2 = rng.next_f64!
  z = Math.sqrt(-2.0 * Math.ln(u1)) * Math.cos(6.283185307179586 * u2)
  mean + stddev * z
end

# Exponential distribution with rate parameter lambda > 0
pub def rand_exp_f64!(mut rng: Rng, lambda: Float64) -> Float64
  return 0.0 if lambda <= 0.0
  u = 1.0 - rng.next_f64!
  while u <= 0.000000000000001
    u = 1.0 - rng.next_f64!
  end
  -Math.ln(u) / lambda
end

pub def rand_shuffle_i64!(mut rng: Rng, mut arr: Array[Int64])
  n = arr.size.to_int
  return if n <= 1
  i = n - 1
  while i > 0
    j = rng.next_i64_range!(0, i)
    tmp = arr[i]
    arr[i] = arr[j]
    arr[j] = tmp
    i -= 1
  end
end

pub def rand_shuffle_f64!(mut rng: Rng, mut arr: Array[Float64])
  n = arr.size.to_int
  return if n <= 1
  i = n - 1
  while i > 0
    j = rng.next_i64_unbiased!(0, i)
    tmp = arr[i]
    arr[i] = arr[j]
    arr[j] = tmp
    i -= 1
  end
end

# Preserved v0.2 PRNG UUID v4 generator (for deterministic tests; use std.uuid.uuid_v4_secure for CSPRNG!)
pub def uuid_v4!(mut rng: Rng) -> String
  hi = rng.next_u64!
  lo = rng.next_u64!

  hi = (hi & 0xFFFFFFFFFFFF0FFF_u64) | 0x0000000000004000_u64
  lo = (lo & 0x3FFFFFFFFFFFFFFF_u64) | 0x8000000000000000_u64

  buf = StringBuf.with_capacity(36)
  shift = 60
  while shift >= 32
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  shift = 28
  while shift >= 16
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  shift = 12
  while shift >= 0
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  shift = 60
  while shift >= 48
    buf.push_byte!(rand_hex_lower(lo >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  shift = 44
  while shift >= 0
    buf.push_byte!(rand_hex_lower(lo >> shift.to_u64))
    shift -= 4
  end
  buf.freeze
end
