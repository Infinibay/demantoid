/* Benchmark: Substring Search (Boyer-Moore-Horspool) + ASCII Lowercase & Word Count
 * Generates a 10 MiB deterministic ASCII text buffer, lowercases it in place while
 * counting words and computing a checksum, then runs BMH search for 4 patterns.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int64_t bmh_count(const uint8_t *text, int64_t n, const uint8_t *pat, int64_t m) {
    if (m <= 0 || m > n) return 0;
    int64_t skip[256];
    for (int i = 0; i < 256; i++) skip[i] = m;
    for (int64_t i = 0; i < m - 1; i++) {
        skip[pat[i]] = m - 1 - i;
    }

    int64_t count = 0;
    int64_t i = 0;
    int64_t last = m - 1;
    while (i <= n - m) {
        int64_t j = last;
        while (j >= 0 && text[i + j] == pat[j]) {
            j--;
        }
        if (j < 0) {
            count++;
            i += 1;
        } else {
            i += skip[text[i + last]];
        }
    }
    return count;
}

int main(void) {
    const int64_t n = 10 * 1024 * 1024;
    uint8_t *buf = (uint8_t *)malloc((size_t)n);
    if (!buf) return 1;

    const char *vocab =
        "TheQuickBrownFoxJumpsOverLazyDogDemantoidCompilerFastNativeLLVMNeedleHaystackBench";
    const int64_t offsets[16] = {0, 3, 8, 13, 16, 21, 25, 29, 32, 41, 49, 53, 59, 63, 69, 77};
    const int64_t lengths[16] = {3, 5, 5,  3,  5,  4,  4,  3,  9,  8,  4,  6,  4,  6,  8,  5};

    uint64_t state = 0x123456789ABCDEF0ULL;
    int64_t pos = 0;
    int64_t widx = 0;
    while (pos < n) {
        state = state * 6364136223846793005ULL + 1442695040888963407ULL;
        int64_t w = (int64_t)((state >> 32) & 15ULL);
        int64_t off = offsets[w];
        int64_t wlen = lengths[w];
        int64_t k = 0;
        while (k < wlen && pos < n) {
            buf[pos] = (uint8_t)vocab[off + k];
            pos++;
            k++;
        }
        if (pos < n) {
            buf[pos] = ((widx & 7) == 7) ? (uint8_t)'\n' : (uint8_t)' ';
            pos++;
        }
        widx++;
    }

    int64_t word_count = 0;
    int64_t in_word = 0;
    uint64_t checksum = 0;
    for (int64_t i = 0; i < n; i++) {
        uint8_t b = buf[i];
        if (b >= 65 && b <= 90) {
            b = (uint8_t)(b + 32);
            buf[i] = b;
        }
        if (b > 32) {
            if (in_word == 0) {
                word_count++;
                in_word = 1;
            }
        } else {
            in_word = 0;
        }
        checksum = checksum * 31ULL + (uint64_t)b;
    }

    const uint8_t *p1 = (const uint8_t *)"demantoid";
    const uint8_t *p2 = (const uint8_t *)"needle";
    const uint8_t *p3 = (const uint8_t *)"quick brown";
    const uint8_t *p4 = (const uint8_t *)"fox jumps";

    int64_t matches = 0;
    for (int rep = 0; rep < 3; rep++) {
        matches += bmh_count(buf, n, p1, 9);
        matches += bmh_count(buf, n, p2, 6);
        matches += bmh_count(buf, n, p3, 11);
        matches += bmh_count(buf, n, p4, 9);
    }

    printf("%lld %lld %llu\n", (long long)matches, (long long)word_count, (unsigned long long)checksum);
    free(buf);
    return 0;
}
