# Demantoid Standard Library — Kernel CSPRNG, Seedable PRNGs (SplitMix64 & Xoshiro256++), Distributions & Generic Shuffle

module StdCryptoRand

import std.prelude
import std.error

extern_spec("libc")
  def rand_c_abort as "abort"
  #[cfg(os = "linux")]
  def os_getrandom(buf: RawPtr, buflen: Size, flags: UInt32) -> Int64 as "getrandom"
  #[cfg(any(os = "macos", os = "freebsd"))]
  def os_arc4random_buf(buf: RawPtr, nbytes: Size) as "arc4random_buf"
end

#[cfg(windows)]
extern_spec("bcrypt", link: "bcrypt")
  def win_bcrypt_gen_random(alg: RawPtr, buf: RawPtr, len: UInt32, flags: UInt32) -> Int32 as "BCryptGenRandom"
end

extern_spec("dm_rt")
  def rt_csprng_fill(buf: RawPtr, len: Int64) -> Int32 as "dm_sys_csprng_fill"
  def rand_rt_errno -> Int32 as "dm_sys_errno"
  def rand_rt_ptr_add(base: RawPtr, offset: UInt64) -> RawPtr as "dm_rt_ffi_ptr_add"
end

# ============================================================================
# Formally Verified Range & Bounds Kernels
# ============================================================================

pub verified total def range_span(lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi && lo >= -1000000000000 && hi <= 1000000000000
  ensures  res >= 1 && res == hi - lo + 1

  hi - lo + 1
end

pub verified total def map_index(raw: Int64, span: Int64) -> res: Int64
  requires raw >= 0 && span > 0
  ensures  res >= 0 && res < span

  r = raw % span
  if r >= 0 && r < span
    r
  else
    0
  end
end

pub verified total def clamp_count(n: Int64) -> res: Int64
  ensures res >= 0 && (n >= 0 ==> res == n) && (n < 0 ==> res == 0)

  if n < 0
    0
  else
    n
  end
end

# ============================================================================
# Internal Mixing & Bitwise Helpers
# ============================================================================

def splitmix_mix(s: UInt64) -> UInt64
  z = (s ^ (s >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
  z = (z ^ (z >> 27_u64)) * 0x94d049bb133111eb_u64
  z ^ (z >> 31_u64)
end

def rotl64(x: UInt64, k: UInt64) -> UInt64
  (x << k) | (x >> (64_u64 - k))
end

# ============================================================================
# Kernel CSPRNG (Direct OS Entropy — Fail-Closed, Zero Silent Zero Fallback)
#   - Linux: getrandom(2) with safe /dev/urandom fallback on ENOSYS
#   - macOS / FreeBSD: arc4random_buf(3)
#   - Windows: BCryptGenRandom (BCRYPT_USE_SYSTEM_PREFERRED_RNG)
# ============================================================================

def csprng_fatal_abort(err: CryptoError)
  _ = err
  trusted(reason: "fail-closed abort on OS CSPRNG entropy failure prevents silent zero output (CWE-338)") do
    libc.rand_c_abort
  end
end

#[cfg(os = "linux")]
def os_csprng_fill_raw(ptr: RawPtr, len: Int64) -> Result[Int64, CryptoError]
  return Ok(0) if len <= 0
  return Err(CryptoError.of("CSPRNG destination buffer is null")) if Ffi.null?(ptr)
  filled: Int64 = 0
  while filled < len
    cur = trusted(reason: "filled < len; advancing pointer within caller-validated buffer") do
      dm_rt.rand_rt_ptr_add(ptr, filled.to_u64)
    end
    rem = (len - filled).to_u64
    n = trusted(reason: "getrandom(2) writes at most rem bytes into live buffer [cur, cur + rem)") do
      libc.os_getrandom(cur, rem, 0_u32)
    end
    if n > 0
      filled += n
    else
      err = trusted(reason: "dm_sys_errno reads thread-local errno after failed getrandom(2)") do
        dm_rt.rand_rt_errno
      end
      if err == 4_i32
        # EINTR: retry interrupted syscall
      elsif err == 38_i32
        # ENOSYS: kernel lacks getrandom(2), fall back safely to /dev/urandom
        rc = trusted(reason: "dm_sys_csprng_fill reads remaining bytes from /dev/urandom and fails closed on error") do
          dm_rt.rt_csprng_fill(cur, len - filled)
        end
        if rc == 0_i32
          return Ok(len)
        else
          return Err(CryptoError.of("OS CSPRNG (/dev/urandom) failed with errno #{0_i32 - rc}"))
        end
      else
        return Err(CryptoError.of("Linux getrandom(2) failed with errno #{err}"))
      end
    end
  end
  Ok(filled)
end

#[cfg(any(os = "macos", os = "freebsd"))]
def os_csprng_fill_raw(ptr: RawPtr, len: Int64) -> Result[Int64, CryptoError]
  return Ok(0) if len <= 0
  return Err(CryptoError.of("CSPRNG destination buffer is null")) if Ffi.null?(ptr)
  trusted(reason: "arc4random_buf fills exactly len bytes from kernel CSPRNG into live buffer") do
    libc.os_arc4random_buf(ptr, len.to_u64)
  end
  Ok(len)
end

#[cfg(windows)]
def os_csprng_fill_raw(ptr: RawPtr, len: Int64) -> Result[Int64, CryptoError]
  return Ok(0) if len <= 0
  return Err(CryptoError.of("CSPRNG destination buffer is null")) if Ffi.null?(ptr)
  # BCRYPT_USE_SYSTEM_PREFERRED_RNG = 0x00000002
  filled: Int64 = 0
  max_chunk: Int64 = 1073741824
  while filled < len
    rem = len - filled
    chunk = if rem > max_chunk then max_chunk else rem end
    cur = trusted(reason: "filled < len; advancing pointer within caller-validated buffer") do
      dm_rt.rand_rt_ptr_add(ptr, filled.to_u64)
    end
    status = trusted(reason: "BCryptGenRandom with BCRYPT_USE_SYSTEM_PREFERRED_RNG fills chunk bytes into live buffer") do
      bcrypt.win_bcrypt_gen_random(Ffi.null, cur, chunk.to_u32, 2_u32)
    end
    if status < 0_i32
      return Err(CryptoError.of("Windows BCryptGenRandom failed with NTSTATUS #{status}"))
    end
    filled += chunk
  end
  Ok(filled)
end

#[cfg(not(any(os = "linux", os = "macos", os = "freebsd", windows)))]
def os_csprng_fill_raw(ptr: RawPtr, len: Int64) -> Result[Int64, CryptoError]
  return Ok(0) if len <= 0
  return Err(CryptoError.of("CSPRNG destination buffer is null")) if Ffi.null?(ptr)
  rc = trusted(reason: "dm_sys_csprng_fill fills len bytes from OS CSPRNG or returns negative errno") do
    dm_rt.rt_csprng_fill(ptr, len)
  end
  if rc == 0_i32
    Ok(len)
  else
    Err(CryptoError.of("OS CSPRNG unavailable on target #{Target.os} (rc=#{rc})"))
  end
end

# Fallible OS CSPRNG buffer fill: returns `Ok(bytes_written)` or `Err(CryptoError)`. Never silently fills zeros.
pub def try_fill!(mut buf: Array[UInt8]) -> Result[Int64, CryptoError]
  n = buf.size.to_int
  return Ok(0) if n <= 0
  os_csprng_fill_raw(buf.as_mut_ptr, n)
end

# Fallible OS CSPRNG byte generator: returns `Ok(bytes)` of length `n` or `Err(CryptoError)`.
pub def try_bytes(n: Int64) -> Result[Array[UInt8], CryptoError]
  if n < 0
    return Err(CryptoError.of("CSPRNG byte count must be non-negative (got #{n})"))
  end
  out = Array[UInt8].with_capacity(if n > 0 then n.to_u64 else 1_u64 end)
  return Ok(out) if n == 0
  out.resize!(n.to_u64, 0_u8)
  _ = try try_fill!(mut out)
  Ok(out)
end

# Fallible OS CSPRNG 64-bit word generator.
pub def try_u64 -> Result[UInt64, CryptoError]
  buf = Array[UInt8].with_capacity(8_u64)
  buf.resize!(8_u64, 0_u8)
  _ = try try_fill!(mut buf)
  val: UInt64 = 0_u64
  i = 0
  while i < 8
    val = val | (buf[i].to_u64 << (i * 8).to_u64)
    i += 1
  end
  Ok(val)
end

# Infallible OS CSPRNG 64-bit word (aborts fail-closed if OS entropy fails; never returns silent zeros).
pub def csprng_u64 -> UInt64
  res = try_u64
  if res.ok?
    res.unwrap
  else
    csprng_fatal_abort(res.unwrap_err)
    0_u64
  end
end

# Infallible OS CSPRNG buffer fill (aborts fail-closed if OS entropy fails; never leaves silent zeros).
pub def csprng_fill!(mut buf: Array[UInt8])
  res = try_fill!(mut buf)
  if res.err?
    csprng_fatal_abort(res.unwrap_err)
  end
end

# Infallible OS CSPRNG byte array generator (aborts fail-closed if OS entropy fails).
pub def csprng_bytes(n: Int64) -> Array[UInt8]
  count = clamp_count(n)
  return Array[UInt8].new if count == 0
  res = try_bytes(count)
  if res.ok?
    res.unwrap
  else
    csprng_fatal_abort(res.unwrap_err)
    Array[UInt8].new
  end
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
# Rng (SplitMix64 — Fast 64-bit Seedable PRNG)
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
    mixed = splitmix_mix(t1 ^ (t2 << 13_u64) ^ 0x9e3779b97f4a7c15_u64)
    Rng.new(state: mixed)
  end

  pub def from_csprng -> Rng
    Rng.new(state: csprng_u64)
  end

  pub def next_u64! -> UInt64
    @state = @state + 0x9e3779b97f4a7c15_u64
    splitmix_mix(@state)
  end

  # Unbiased rejection-sampled integer in [lo, hi]
  pub def next_i64_range!(lo: Int64, hi: Int64) -> Int64
    return lo if hi <= lo
    diff: UInt64 = (hi - lo).to_u64
    span: UInt64 = diff + 1_u64
    if span == 0_u64
      @state = @state + 0x9e3779b97f4a7c15_u64
      return splitmix_mix(@state).to_i64
    end
    threshold: UInt64 = (0_u64 - span) % span
    while true
      @state = @state + 0x9e3779b97f4a7c15_u64
      r = splitmix_mix(@state)
      if r >= threshold
        return lo + (r % span).to_i64
      end
    end
    lo
  end

  pub def next_f64! -> Float64
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = splitmix_mix(@state)
    (raw >> 11_u64).to_f64 / 9007199254740992.0
  end

  pub def next_bool! -> Bool
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = splitmix_mix(@state)
    (raw >> 63_u64) == 1_u64
  end

  pub def coin_flip!(prob: Float64) -> Bool
    @state = @state + 0x9e3779b97f4a7c15_u64
    raw = splitmix_mix(@state)
    f = (raw >> 11_u64).to_f64 / 9007199254740992.0
    f < prob
  end

  pub def next_bytes!(n: Int64) -> Array[UInt8]
    count = clamp_count(n)
    out = Array[UInt8].with_capacity(if count > 0 then count.to_u64 else 1_u64 end)
    i = 0
    while i < count
      @state = @state + 0x9e3779b97f4a7c15_u64
      w = splitmix_mix(@state)
      b = 0
      while b < 8 && i < count
        out.push!(((w >> (b * 8).to_u64) & 255_u64).to_u8)
        b += 1
        i += 1
      end
    end
    out
  end

  # Box-Muller transform for Normal(mean, stddev)
  pub def normal_f64!(mean: Float64, stddev: Float64) -> Float64
    u1 = next_f64!
    while u1 <= 0.000000000000001
      u1 = next_f64!
    end
    u2 = next_f64!
    z = Math.sqrt(-2.0 * Math.ln(u1)) * Math.cos(6.283185307179586 * u2)
    mean + stddev * z
  end

  # Exponential distribution with rate parameter lambda > 0
  pub def exp_f64!(lambda: Float64) -> Float64
    return 0.0 if lambda <= 0.0
    u = 1.0 - next_f64!
    while u <= 0.000000000000001
      u = 1.0 - next_f64!
    end
    -Math.ln(u) / lambda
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
      arr[i] = splitmix_mix(st)
      i += 1
    end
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
    result = rotl64(@s[0] + @s[3], 23_u64) + @s[0]
    t = @s[1] << 17_u64
    @s[2] = @s[2] ^ @s[0]
    @s[3] = @s[3] ^ @s[1]
    @s[1] = @s[1] ^ @s[2]
    @s[0] = @s[0] ^ @s[3]
    @s[2] = @s[2] ^ t
    @s[3] = rotl64(@s[3], 45_u64)
    result
  end

  # Unbiased rejection-sampled integer in [lo, hi]
  pub def next_i64_range!(lo: Int64, hi: Int64) -> Int64
    return lo if hi <= lo
    diff: UInt64 = (hi - lo).to_u64
    span: UInt64 = diff + 1_u64
    if span == 0_u64
      return next_u64!.to_i64
    end
    threshold: UInt64 = (0_u64 - span) % span
    while true
      r = next_u64!
      if r >= threshold
        return lo + (r % span).to_i64
      end
    end
    lo
  end

  pub def next_f64! -> Float64
    (next_u64! >> 11_u64).to_f64 / 9007199254740992.0
  end

  pub def next_bool! -> Bool
    (next_u64! >> 63_u64) == 1_u64
  end

  pub def coin_flip!(prob: Float64) -> Bool
    next_f64! < prob
  end

  pub def next_bytes!(n: Int64) -> Array[UInt8]
    count = clamp_count(n)
    out = Array[UInt8].with_capacity(if count > 0 then count.to_u64 else 1_u64 end)
    i = 0
    while i < count
      w = next_u64!
      b = 0
      while b < 8 && i < count
        out.push!(((w >> (b * 8).to_u64) & 255_u64).to_u8)
        b += 1
        i += 1
      end
    end
    out
  end

  pub def normal_f64!(mean: Float64, stddev: Float64) -> Float64
    u1 = next_f64!
    while u1 <= 0.000000000000001
      u1 = next_f64!
    end
    u2 = next_f64!
    z = Math.sqrt(-2.0 * Math.ln(u1)) * Math.cos(6.283185307179586 * u2)
    mean + stddev * z
  end

  pub def exp_f64!(lambda: Float64) -> Float64
    return 0.0 if lambda <= 0.0
    u = 1.0 - next_f64!
    while u <= 0.000000000000001
      u = 1.0 - next_f64!
    end
    -Math.ln(u) / lambda
  end
end

# ============================================================================
# Continuous Distributions & Generic Fisher-Yates Shuffle
# ============================================================================

pub def normal_f64!(mut rng: Rng, mean: Float64, stddev: Float64) -> Float64
  rng.normal_f64!(mean, stddev)
end

pub def exp_f64!(mut rng: Rng, lambda: Float64) -> Float64
  rng.exp_f64!(lambda)
end

pub def shuffle![T](mut rng: Rng, mut arr: Array[T])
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

pub def shuffle_xoshiro![T](mut rng: Xoshiro256, mut arr: Array[T])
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
