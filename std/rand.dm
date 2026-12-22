# Demantoid Standard Library — Seedable PRNG (SplitMix64), Shuffle & UUID v4 (RFC 4122)

module StdRand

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

def rand_splitmix_mix(s: UInt64) -> UInt64
  z = (s ^ (s >> 30_u64)) * 0xbf58476d1ce4e5b9_u64
  z = (z ^ (z >> 27_u64)) * 0x94d049bb133111eb_u64
  z ^ (z >> 31_u64)
end

def rand_hex_lower(n: UInt64) -> UInt8
  v = (n & 15_u64).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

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

pub def uuid_v4!(mut rng: Rng) -> String
  hi = rng.next_u64!
  lo = rng.next_u64!

  # RFC 4122 version 4 (bits 12..15 of time_hi_and_version = 0100)
  hi = (hi & 0xFFFFFFFFFFFF0FFF_u64) | 0x0000000000004000_u64
  # RFC 4122 variant 10xx (top 2 bits of clock_seq_hi_and_reserved)
  lo = (lo & 0x3FFFFFFFFFFFFFFF_u64) | 0x8000000000000000_u64

  buf = StringBuf.with_capacity(36)
  # 8 hex digits (hi bits 63..32)
  shift = 60
  while shift >= 32
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  # 4 hex digits (hi bits 31..16)
  shift = 28
  while shift >= 16
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  # 4 hex digits (hi bits 15..0, starts with '4')
  shift = 12
  while shift >= 0
    buf.push_byte!(rand_hex_lower(hi >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  # 4 hex digits (lo bits 63..48, starts with '8'/'9'/'a'/'b')
  shift = 60
  while shift >= 48
    buf.push_byte!(rand_hex_lower(lo >> shift.to_u64))
    shift -= 4
  end
  buf.push_byte!(45_u8)
  # 12 hex digits (lo bits 47..0)
  shift = 44
  while shift >= 0
    buf.push_byte!(rand_hex_lower(lo >> shift.to_u64))
    shift -= 4
  end
  buf.freeze
end
