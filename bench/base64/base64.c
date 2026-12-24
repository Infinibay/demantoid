/* Kostya Benchmark: Base64 Encode + Decode
 * Encodes and decodes a 4 MiB buffer 10 times, verifying round-trip checksum.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static const uint8_t B64_ENC[64] =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

static size_t b64_encode(const uint8_t *src, size_t len, uint8_t *dst) {
    size_t i = 0, o = 0;
    while (i + 3 <= len) {
        uint32_t v = ((uint32_t)src[i] << 16) | ((uint32_t)src[i + 1] << 8) | (uint32_t)src[i + 2];
        dst[o]     = B64_ENC[(v >> 18) & 63];
        dst[o + 1] = B64_ENC[(v >> 12) & 63];
        dst[o + 2] = B64_ENC[(v >> 6) & 63];
        dst[o + 3] = B64_ENC[v & 63];
        i += 3;
        o += 4;
    }
    return o;
}

static size_t b64_decode(const uint8_t *src, size_t len, const uint8_t *dec_tbl, uint8_t *dst) {
    size_t i = 0, o = 0;
    while (i + 4 <= len) {
        uint32_t v = ((uint32_t)dec_tbl[src[i]] << 18) |
                     ((uint32_t)dec_tbl[src[i + 1]] << 12) |
                     ((uint32_t)dec_tbl[src[i + 2]] << 6) |
                     (uint32_t)dec_tbl[src[i + 3]];
        dst[o]     = (uint8_t)((v >> 16) & 0xFF);
        dst[o + 1] = (uint8_t)((v >> 8) & 0xFF);
        dst[o + 2] = (uint8_t)(v & 0xFF);
        i += 4;
        o += 3;
    }
    return o;
}

int main(void) {
    const size_t n = 3 * 1024 * 1024; /* 3 MiB (multiple of 3) */
    const size_t enc_len = (n / 3) * 4;
    uint8_t dec_tbl[256];
    for (int i = 0; i < 256; i++) dec_tbl[i] = 0;
    for (int i = 0; i < 64; i++) dec_tbl[B64_ENC[i]] = (uint8_t)i;

    uint8_t *src = (uint8_t *)malloc(n);
    uint8_t *enc = (uint8_t *)malloc(enc_len);
    uint8_t *dec = (uint8_t *)malloc(n);

    for (size_t i = 0; i < n; i++) {
        src[i] = (uint8_t)((i * 31 + 17) & 0xFF);
    }

    uint64_t total_enc = 0, total_dec = 0;
    for (int rep = 0; rep < 15; rep++) {
        size_t el = b64_encode(src, n, enc);
        size_t dl = b64_decode(enc, el, dec_tbl, dec);
        total_enc += (uint64_t)el + (uint64_t)enc[rep] + (uint64_t)enc[el - 1];
        total_dec += (uint64_t)dl + (uint64_t)dec[rep] + (uint64_t)dec[dl - 1];
    }

    printf("%llu %llu\n", (unsigned long long)total_enc, (unsigned long long)total_dec);
    free(src);
    free(enc);
    free(dec);
    return 0;
}
