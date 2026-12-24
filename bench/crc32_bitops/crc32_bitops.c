// Bitwise & Checksum Benchmark: Table-driven IEEE CRC32 + 64-bit bit-mixing (32 MiB)

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static inline uint64_t rotl64(uint64_t x, uint32_t r) {
    return (x << r) | (x >> (64 - r));
}

static inline uint64_t rotr64(uint64_t x, uint32_t r) {
    return (x >> r) | (x << (64 - r));
}

int main(void) {
    const size_t buf_len = 32 * 1024 * 1024;
    uint8_t *buf = (uint8_t *)malloc(buf_len);
    if (!buf) return 1;

    for (size_t i = 0; i < buf_len; i++) {
        buf[i] = (uint8_t)((i * 131 + 17) & 255);
    }

    uint32_t table[256];
    for (uint32_t i = 0; i < 256; i++) {
        uint32_t c = i;
        for (int k = 0; k < 8; k++) {
            if (c & 1u) {
                c = (c >> 1) ^ 0xEDB88320u;
            } else {
                c >>= 1;
            }
        }
        table[i] = c;
    }

    uint32_t crc = 0xFFFFFFFFu;
    for (size_t i = 0; i < buf_len; i++) {
        crc = table[(crc ^ buf[i]) & 0xFFu] ^ (crc >> 8);
    }
    crc ^= 0xFFFFFFFFu;

    uint64_t mix = 0x9E3779B97F4A7C15ULL;
    uint64_t pop_acc = 0;
    for (size_t i = 0; i < buf_len; i += 8) {
        uint64_t w = (uint64_t)buf[i]
                   | ((uint64_t)buf[i + 1] << 8)
                   | ((uint64_t)buf[i + 2] << 16)
                   | ((uint64_t)buf[i + 3] << 24)
                   | ((uint64_t)buf[i + 4] << 32)
                   | ((uint64_t)buf[i + 5] << 40)
                   | ((uint64_t)buf[i + 6] << 48)
                   | ((uint64_t)buf[i + 7] << 56);
        mix ^= w;
        mix = rotl64(mix, 13) ^ rotr64(mix, 7);
        mix *= 0xBF58476D1CE4E5B9ULL;
        pop_acc += (uint64_t)__builtin_popcountll(mix);
        mix ^= mix >> 31;
    }
    mix ^= pop_acc;

    printf("%u %llu\n", crc, (unsigned long long)mix);
    free(buf);
    return 0;
}
