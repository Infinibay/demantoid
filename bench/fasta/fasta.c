/* Computer Language Benchmarks Game: fasta
 * Generates 10,000,000 random DNA bases using the classic CLBG LCG PRNG
 * and Homo sapiens cumulative probability table, printing a checksum.
 */
#include <stdint.h>
#include <stdio.h>

#define IM 139968
#define IA 3877
#define IC 29573

static uint64_t gen_fasta(int n, int *seed, const double *probs, const uint8_t *chars, int len) {
    uint64_t hash = 14695981039346656037ULL;
    const double inv_im = 1.0 / (double)IM;
    int s = *seed;

    for (int i = 0; i < n; i++) {
        s = (s * IA + IC) % IM;
        double r = (double)s * inv_im;
        uint8_t c = chars[len - 1];
        for (int j = 0; j < len; j++) {
            if (r < probs[j]) {
                c = chars[j];
                break;
            }
        }
        hash ^= (uint64_t)c;
        hash *= 1099511628211ULL;
    }

    *seed = s;
    return hash;
}

int main(void) {
    const double iub_p[15] = {
        0.27, 0.39, 0.51, 0.78, 0.80, 0.82, 0.84, 0.86,
        0.88, 0.90, 0.92, 0.94, 0.96, 0.98, 1.00
    };
    const uint8_t iub_c[15] = {
        'a', 'c', 'g', 't', 'B', 'D', 'H', 'K',
        'M', 'N', 'R', 'S', 'V', 'W', 'Y'
    };
    const double hs_p[4] = {
        0.3029549426680,
        0.5009432431601,
        0.6984905497412,
        1.0000000000000
    };
    const uint8_t hs_c[4] = { 'a', 'c', 'g', 't' };

    int seed = 42;
    uint64_t h1 = gen_fasta(5000000, &seed, iub_p, iub_c, 15);
    uint64_t h2 = gen_fasta(5000000, &seed, hs_p, hs_c, 4);
    printf("%llu %llu\n", (unsigned long long)h1, (unsigned long long)h2);
    return 0;
}
