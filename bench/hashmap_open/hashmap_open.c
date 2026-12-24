/* Benchmark: Open-Addressing Linear-Probing Hash Table (Int64 -> Int64)
 * Power-of-2 capacity (1,048,576): inserts 500,000 keys, performs 2,000,000
 * lookups (mix of hits and misses, before and after deletion), and deletes
 * 250,000 keys using tombstones.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static inline int64_t hash_key(int64_t key, uint64_t mask) {
    uint64_t h = (uint64_t)key;
    h ^= h >> 30;
    h *= 0xbf58476d1ce4e5b9ULL;
    h ^= h >> 27;
    h *= 0x94d049bb133111ebULL;
    h ^= h >> 31;
    return (int64_t)(h & mask);
}

static void ht_insert(int64_t *keys, int64_t *vals, uint8_t *states, uint64_t mask, int64_t key, int64_t val) {
    int64_t idx = hash_key(key, mask);
    int64_t first_tomb = -1;
    for (;;) {
        uint8_t st = states[idx];
        if (st == 0) {
            int64_t target = (first_tomb >= 0) ? first_tomb : idx;
            keys[target] = key;
            vals[target] = val;
            states[target] = 1;
            return;
        }
        if (st == 1 && keys[idx] == key) {
            vals[idx] = val;
            return;
        }
        if (st == 2 && first_tomb < 0) {
            first_tomb = idx;
        }
        idx = (int64_t)(((uint64_t)(idx + 1)) & mask);
    }
}

static int64_t ht_find(const int64_t *keys, const uint8_t *states, uint64_t mask, int64_t key) {
    int64_t idx = hash_key(key, mask);
    for (;;) {
        uint8_t st = states[idx];
        if (st == 0) return -1;
        if (st == 1 && keys[idx] == key) return idx;
        idx = (int64_t)(((uint64_t)(idx + 1)) & mask);
    }
}

static void ht_delete(const int64_t *keys, uint8_t *states, uint64_t mask, int64_t key) {
    int64_t idx = hash_key(key, mask);
    for (;;) {
        uint8_t st = states[idx];
        if (st == 0) return;
        if (st == 1 && keys[idx] == key) {
            states[idx] = 2;
            return;
        }
        idx = (int64_t)(((uint64_t)(idx + 1)) & mask);
    }
}

int main(void) {
    const int64_t cap = 1048576;
    const uint64_t mask = (uint64_t)(cap - 1);

    int64_t *keys = (int64_t *)calloc((size_t)cap, sizeof(int64_t));
    int64_t *vals = (int64_t *)calloc((size_t)cap, sizeof(int64_t));
    uint8_t *states = (uint8_t *)calloc((size_t)cap, sizeof(uint8_t));
    if (!keys || !vals || !states) return 1;

    for (int64_t i = 0; i < 500000; i++) {
        int64_t k = (int64_t)(((uint64_t)i * 2654435761ULL) & 0x7FFFFFFFULL);
        int64_t v = i * 3 + 7;
        ht_insert(keys, vals, states, mask, k, v);
    }

    int64_t hits = 0;
    int64_t val_sum = 0;

    for (int64_t i = 0; i < 1000000; i++) {
        int64_t k_idx = ((i & 1) == 0) ? ((i >> 1) % 500000) : (500000 + (i >> 1));
        int64_t k = (int64_t)(((uint64_t)k_idx * 2654435761ULL) & 0x7FFFFFFFULL);
        int64_t slot = ht_find(keys, states, mask, k);
        if (slot >= 0) {
            hits++;
            val_sum += vals[slot];
        }
    }

    for (int64_t i = 0; i < 250000; i++) {
        int64_t k_idx = i * 2;
        int64_t k = (int64_t)(((uint64_t)k_idx * 2654435761ULL) & 0x7FFFFFFFULL);
        ht_delete(keys, states, mask, k);
    }

    for (int64_t i = 0; i < 1000000; i++) {
        int64_t k_idx = i % 750000;
        int64_t k = (int64_t)(((uint64_t)k_idx * 2654435761ULL) & 0x7FFFFFFFULL);
        int64_t slot = ht_find(keys, states, mask, k);
        if (slot >= 0) {
            hits++;
            val_sum += vals[slot];
        }
    }

    printf("%lld %lld\n", (long long)hits, (long long)val_sum);
    free(keys);
    free(vals);
    free(states);
    return 0;
}
