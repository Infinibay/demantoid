# Benchmark: Open-Addressing Linear-Probing Hash Table (Int64 -> Int64)
# Power-of-2 capacity (1,048,576): inserts 500,000 keys, performs 2,000,000
# lookups (mix of hits and misses, before and after deletion), and deletes
# 250,000 keys using tombstones.

module BenchHashmapOpen

def hash_key(key: Int64, mask: UInt64) -> Int64
  h: UInt64 = key.to_u64
  h = h ^ (h >> 30_u64)
  h = h * 0xbf58476d1ce4e5b9_u64
  h = h ^ (h >> 27_u64)
  h = h * 0x94d049bb133111eb_u64
  h = h ^ (h >> 31_u64)
  (h & mask).to_i64
end

def ht_insert!(mut keys: Array[Int64], mut vals: Array[Int64], mut states: Array[UInt8], mask: UInt64, key: Int64, val: Int64)
  idx = hash_key(key, mask)
  first_tomb = -1
  while true
    st = states[idx]
    if st == 0_u8
      target = first_tomb >= 0 ? first_tomb : idx
      keys[target] = key
      vals[target] = val
      states[target] = 1_u8
      return
    end
    if st == 1_u8 && keys[idx] == key
      vals[idx] = val
      return
    end
    if st == 2_u8 && first_tomb < 0
      first_tomb = idx
    end
    idx = ((idx + 1).to_u64 & mask).to_i64
  end
end

def ht_find(keys: Array[Int64], states: Array[UInt8], mask: UInt64, key: Int64) -> Int64
  idx = hash_key(key, mask)
  while true
    st = states[idx]
    if st == 0_u8
      return -1
    end
    if st == 1_u8 && keys[idx] == key
      return idx
    end
    idx = ((idx + 1).to_u64 & mask).to_i64
  end
  -1
end

def ht_delete!(keys: Array[Int64], mut states: Array[UInt8], mask: UInt64, key: Int64)
  idx = hash_key(key, mask)
  while true
    st = states[idx]
    if st == 0_u8
      return
    end
    if st == 1_u8 && keys[idx] == key
      states[idx] = 2_u8
      return
    end
    idx = ((idx + 1).to_u64 & mask).to_i64
  end
end

def main
  cap = 1_048_576
  mask: UInt64 = (cap - 1).to_u64

  mut keys = Array[Int64].with_capacity(cap.to_u64)
  mut vals = Array[Int64].with_capacity(cap.to_u64)
  mut states = Array[UInt8].with_capacity(cap.to_u64)
  i = 0
  while i < cap
    keys.push!(0)
    vals.push!(0)
    states.push!(0_u8)
    i += 1
  end

  i = 0
  while i < 500_000
    k = ((i.to_u64 * 2654435761_u64) & 0x7FFFFFFF_u64).to_i64
    v = i * 3 + 7
    ht_insert!(mut keys, mut vals, mut states, mask, k, v)
    i += 1
  end

  hits = 0
  val_sum = 0

  i = 0
  while i < 1_000_000
    k_idx = (i & 1) == 0 ? ((i >> 1) % 500_000) : (500_000 + (i >> 1))
    k = ((k_idx.to_u64 * 2654435761_u64) & 0x7FFFFFFF_u64).to_i64
    slot = ht_find(keys, states, mask, k)
    if slot >= 0
      hits += 1
      val_sum += vals[slot]
    end
    i += 1
  end

  i = 0
  while i < 250_000
    k_idx = i * 2
    k = ((k_idx.to_u64 * 2654435761_u64) & 0x7FFFFFFF_u64).to_i64
    ht_delete!(keys, mut states, mask, k)
    i += 1
  end

  i = 0
  while i < 1_000_000
    k_idx = i % 750_000
    k = ((k_idx.to_u64 * 2654435761_u64) & 0x7FFFFFFF_u64).to_i64
    slot = ht_find(keys, states, mask, k)
    if slot >= 0
      hits += 1
      val_sum += vals[slot]
    end
    i += 1
  end

  puts "#{hits} #{val_sum}"
end
