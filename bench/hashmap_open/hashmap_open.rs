// Benchmark: Open-Addressing Linear-Probing Hash Table (Int64 -> Int64)
// Power-of-2 capacity (1,048,576): inserts 500,000 keys, performs 2,000,000
// lookups (mix of hits and misses, before and after deletion), and deletes
// 250,000 keys using tombstones.

#[inline(always)]
fn hash_key(key: i64, mask: u64) -> usize {
    let mut h = key as u64;
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58476d1ce4e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d049bb133111eb);
    h ^= h >> 31;
    (h & mask) as usize
}

fn ht_insert(keys: &mut [i64], vals: &mut [i64], states: &mut [u8], mask: u64, key: i64, val: i64) {
    let mut idx = hash_key(key, mask);
    let mut first_tomb: isize = -1;
    loop {
        let st = states[idx];
        if st == 0 {
            let target = if first_tomb >= 0 {
                first_tomb as usize
            } else {
                idx
            };
            keys[target] = key;
            vals[target] = val;
            states[target] = 1;
            return;
        }
        if st == 1 && keys[idx] == key {
            vals[idx] = val;
            return;
        }
        if st == 2 && first_tomb < 0 {
            first_tomb = idx as isize;
        }
        idx = ((idx as u64 + 1) & mask) as usize;
    }
}

fn ht_find(keys: &[i64], states: &[u8], mask: u64, key: i64) -> isize {
    let mut idx = hash_key(key, mask);
    loop {
        let st = states[idx];
        if st == 0 {
            return -1;
        }
        if st == 1 && keys[idx] == key {
            return idx as isize;
        }
        idx = ((idx as u64 + 1) & mask) as usize;
    }
}

fn ht_delete(keys: &[i64], states: &mut [u8], mask: u64, key: i64) {
    let mut idx = hash_key(key, mask);
    loop {
        let st = states[idx];
        if st == 0 {
            return;
        }
        if st == 1 && keys[idx] == key {
            states[idx] = 2;
            return;
        }
        idx = ((idx as u64 + 1) & mask) as usize;
    }
}

fn main() {
    let cap: usize = 1_048_576;
    let mask: u64 = (cap - 1) as u64;

    let mut keys = vec![0i64; cap];
    let mut vals = vec![0i64; cap];
    let mut states = vec![0u8; cap];

    for i in 0i64..500_000 {
        let k = (((i as u64).wrapping_mul(2654435761)) & 0x7FFFFFFF) as i64;
        let v = i * 3 + 7;
        ht_insert(&mut keys, &mut vals, &mut states, mask, k, v);
    }

    let mut hits: i64 = 0;
    let mut val_sum: i64 = 0;

    for i in 0i64..1_000_000 {
        let k_idx = if (i & 1) == 0 {
            (i >> 1) % 500_000
        } else {
            500_000 + (i >> 1)
        };
        let k = (((k_idx as u64).wrapping_mul(2654435761)) & 0x7FFFFFFF) as i64;
        let slot = ht_find(&keys, &states, mask, k);
        if slot >= 0 {
            hits += 1;
            val_sum += vals[slot as usize];
        }
    }

    for i in 0i64..250_000 {
        let k_idx = i * 2;
        let k = (((k_idx as u64).wrapping_mul(2654435761)) & 0x7FFFFFFF) as i64;
        ht_delete(&keys, &mut states, mask, k);
    }

    for i in 0i64..1_000_000 {
        let k_idx = i % 750_000;
        let k = (((k_idx as u64).wrapping_mul(2654435761)) & 0x7FFFFFFF) as i64;
        let slot = ht_find(&keys, &states, mask, k);
        if slot >= 0 {
            hits += 1;
            val_sum += vals[slot as usize];
        }
    }

    println!("{} {}", hits, val_sum);
}
