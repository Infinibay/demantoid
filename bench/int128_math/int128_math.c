// 128-bit Integer Arithmetic Benchmark: LCG + modular multiply-add + shifts (10M iterations)

#include <stdint.h>
#include <stdio.h>

static inline unsigned __int128 u128_make(uint64_t hi, uint64_t lo) {
    return (((unsigned __int128)hi) << 64) | (unsigned __int128)lo;
}

int main(void) {
    const int64_t n = 10000000;
    unsigned __int128 state = u128_make(0x0123456789ABCDEFULL, 0xFEDCBA9876543210ULL);
    unsigned __int128 acc   = u128_make(0xCAFEBABE12345678ULL, 0x9ABCDEF013579BDFULL);
    const unsigned __int128 mult    = u128_make(0x2360ED051FC65DA4ULL, 0x4385DF649FCCF645ULL);
    const unsigned __int128 inc     = u128_make(0x5851F42D4C957F2DULL, 0x14057B7EF767814FULL);
    const unsigned __int128 mix_k   = u128_make(0x9E3779B97F4A7C15ULL, 0xBF58476D1CE4E5B9ULL);
    const unsigned __int128 modulus = u128_make(0x0000000000000001ULL, 0x000000000000005BULL);

    for (int64_t i = 0; i < n; i++) {
        state = state * mult + inc;
        unsigned __int128 mixed = (state >> 17) ^ (state << 29);
        unsigned __int128 prod = state * mix_k + mixed;
        acc += prod % modulus;
        acc ^= acc >> 33;
    }

    uint64_t hi = (uint64_t)(acc >> 64);
    uint64_t lo = (uint64_t)acc;
    printf("%llu %llu\n", (unsigned long long)hi, (unsigned long long)lo);
    return 0;
}
