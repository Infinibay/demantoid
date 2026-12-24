// Compression Benchmark: Fast LZ77/LZ4-style hash-table compressor + decompressor
// 8 MiB structured repetitive byte buffer, repeated 4 times with round-trip verification.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static int64_t lz_compress(const uint8_t *src, int64_t src_len, uint8_t *dst, int32_t *ht) {
    for (int i = 0; i < 4096; i++) {
        ht[i] = -1;
    }

    int64_t anchor = 0;
    int64_t pos = 0;
    int64_t limit = src_len - 12;
    int64_t out_pos = 0;

    while (pos < limit) {
        uint32_t v = (uint32_t)src[pos]
                   | ((uint32_t)src[pos + 1] << 8)
                   | ((uint32_t)src[pos + 2] << 16)
                   | ((uint32_t)src[pos + 3] << 24);
        uint32_t h = ((v * 2654435761u) >> 20) & 4095u;
        int64_t cand = (int64_t)ht[h];
        ht[h] = (int32_t)pos;

        if (cand >= 0 && (pos - cand) <= 65535 && (pos - cand) > 0 &&
            src[cand] == src[pos] && src[cand + 1] == src[pos + 1] &&
            src[cand + 2] == src[pos + 2] && src[cand + 3] == src[pos + 3]) {
            int64_t mlen = 4;
            while (pos + mlen < limit && src[cand + mlen] == src[pos + mlen]) {
                mlen++;
            }

            int64_t lit_len = pos - anchor;
            int64_t m_code = mlen - 4;
            uint32_t tok_lit = (uint32_t)(lit_len < 15 ? lit_len : 15);
            uint32_t tok_mat = (uint32_t)(m_code < 15 ? m_code : 15);
            dst[out_pos++] = (uint8_t)((tok_lit << 4) | tok_mat);

            if (lit_len >= 15) {
                int64_t rem = lit_len - 15;
                while (rem >= 255) {
                    dst[out_pos++] = 255;
                    rem -= 255;
                }
                dst[out_pos++] = (uint8_t)rem;
            }

            for (int64_t k = 0; k < lit_len; k++) {
                dst[out_pos++] = src[anchor + k];
            }

            int64_t offset = pos - cand;
            dst[out_pos++] = (uint8_t)(offset & 255);
            dst[out_pos++] = (uint8_t)((offset >> 8) & 255);

            if (m_code >= 15) {
                int64_t rem = m_code - 15;
                while (rem >= 255) {
                    dst[out_pos++] = 255;
                    rem -= 255;
                }
                dst[out_pos++] = (uint8_t)rem;
            }

            pos += mlen;
            anchor = pos;
        } else {
            pos++;
        }
    }

    int64_t lit_len = src_len - anchor;
    uint32_t tok_lit = (uint32_t)(lit_len < 15 ? lit_len : 15);
    dst[out_pos++] = (uint8_t)(tok_lit << 4);
    if (lit_len >= 15) {
        int64_t rem = lit_len - 15;
        while (rem >= 255) {
            dst[out_pos++] = 255;
            rem -= 255;
        }
        dst[out_pos++] = (uint8_t)rem;
    }
    for (int64_t k = 0; k < lit_len; k++) {
        dst[out_pos++] = src[anchor + k];
    }

    return out_pos;
}

static int64_t lz_decompress(const uint8_t *comp, int64_t comp_len, uint8_t *dst) {
    int64_t ip = 0;
    int64_t op = 0;

    while (ip < comp_len) {
        uint32_t tok = comp[ip++];
        int64_t lit_len = (int64_t)(tok >> 4);
        if (lit_len == 15) {
            for (;;) {
                uint32_t b = comp[ip++];
                lit_len += (int64_t)b;
                if (b != 255) break;
            }
        }
        for (int64_t k = 0; k < lit_len; k++) {
            dst[op++] = comp[ip++];
        }
        if (ip >= comp_len) break;

        int64_t offset = (int64_t)comp[ip] | ((int64_t)comp[ip + 1] << 8);
        ip += 2;

        int64_t m_code = (int64_t)(tok & 15u);
        int64_t mlen = m_code + 4;
        if (m_code == 15) {
            for (;;) {
                uint32_t b = comp[ip++];
                mlen += (int64_t)b;
                if (b != 255) break;
            }
        }

        int64_t mpos = op - offset;
        for (int64_t k = 0; k < mlen; k++) {
            dst[op++] = dst[mpos++];
        }
    }

    return op;
}

int main(void) {
    const int64_t buf_len = 8 * 1024 * 1024;
    const int64_t comp_cap = buf_len + buf_len / 16 + 64;

    uint8_t *src = (uint8_t *)malloc((size_t)buf_len);
    uint8_t *comp = (uint8_t *)malloc((size_t)comp_cap);
    uint8_t *decomp = (uint8_t *)malloc((size_t)buf_len);
    int32_t *ht = (int32_t *)malloc(4096 * sizeof(int32_t));
    if (!src || !comp || !decomp || !ht) return 1;

    uint32_t state = 0x12345678u;
    for (int64_t i = 0; i < buf_len; i++) {
        if ((i & 63) < 40) {
            src[i] = (uint8_t)(((i & 31) + ((i >> 10) & 15) * 3) & 255);
        } else {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            src[i] = (uint8_t)(state & 255u);
        }
    }

    int64_t last_comp_len = 0;
    int64_t mismatches = 0;
    for (int rep = 0; rep < 4; rep++) {
        last_comp_len = lz_compress(src, buf_len, comp, ht);
        int64_t dec_len = lz_decompress(comp, last_comp_len, decomp);
        if (dec_len != buf_len) {
            mismatches += 1;
        }
        for (int64_t i = 0; i < buf_len; i++) {
            if (decomp[i] != src[i]) {
                mismatches += 1;
            }
        }
    }

    uint64_t checksum = 14695981039346656037ULL;
    for (int64_t i = 0; i < last_comp_len; i++) {
        checksum ^= (uint64_t)comp[i];
        checksum *= 1099511628211ULL;
    }

    printf("%lld %lld %llu\n", (long long)last_comp_len, (long long)mismatches, (unsigned long long)checksum);

    free(src);
    free(comp);
    free(decomp);
    free(ht);
    return 0;
}
