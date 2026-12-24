/* Benchmark: In-Memory CSV Parsing (500,000 synthetic rows)
 * Generates 500,000 rows of "id,price_cents,qty,cat_code,flag\n" in memory,
 * then parses the byte buffer without regex into integer totals and checksums.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static inline void push_u64_ascii(uint8_t *buf, int64_t *pos, uint64_t v) {
    uint8_t tmp[24];
    int n = 0;
    if (v == 0) {
        buf[(*pos)++] = (uint8_t)'0';
        return;
    }
    while (v > 0) {
        tmp[n++] = (uint8_t)('0' + (v % 10ULL));
        v /= 10ULL;
    }
    while (n > 0) {
        buf[(*pos)++] = tmp[--n];
    }
}

int main(void) {
    const int64_t num_rows = 500000;
    const int64_t cap = num_rows * 32;
    uint8_t *buf = (uint8_t *)malloc((size_t)cap);
    if (!buf) return 1;

    int64_t len = 0;
    uint64_t state = 0x9E3779B97F4A7C15ULL;
    for (int64_t i = 0; i < num_rows; i++) {
        state = state * 6364136223846793005ULL + 1442695040888963407ULL;
        uint64_t id = (uint64_t)(i + 1);
        uint64_t price = ((state >> 16) % 100000ULL) + 1ULL;
        uint64_t qty = ((state >> 33) % 50ULL) + 1ULL;
        uint64_t cat = (state >> 40) % 20ULL;
        uint64_t flag = (state >> 48) & 1ULL;

        push_u64_ascii(buf, &len, id);
        buf[len++] = (uint8_t)',';
        push_u64_ascii(buf, &len, price);
        buf[len++] = (uint8_t)',';
        push_u64_ascii(buf, &len, qty);
        buf[len++] = (uint8_t)',';
        push_u64_ascii(buf, &len, cat);
        buf[len++] = (uint8_t)',';
        push_u64_ascii(buf, &len, flag);
        buf[len++] = (uint8_t)'\n';
    }

    int64_t total_rows = 0;
    int64_t revenue = 0;
    uint64_t checksum = 0;
    int64_t cat_totals[20];
    for (int c = 0; c < 20; c++) cat_totals[c] = 0;

    for (int rep = 0; rep < 3; rep++) {
        int64_t p = 0;
        while (p < len) {
            int64_t id = 0;
            while (p < len && buf[p] != (uint8_t)',') {
                id = id * 10 + (int64_t)(buf[p] - 48);
                p++;
            }
            p++; /* skip ',' */

            int64_t price = 0;
            while (p < len && buf[p] != (uint8_t)',') {
                price = price * 10 + (int64_t)(buf[p] - 48);
                p++;
            }
            p++;

            int64_t qty = 0;
            while (p < len && buf[p] != (uint8_t)',') {
                qty = qty * 10 + (int64_t)(buf[p] - 48);
                p++;
            }
            p++;

            int64_t cat = 0;
            while (p < len && buf[p] != (uint8_t)',') {
                cat = cat * 10 + (int64_t)(buf[p] - 48);
                p++;
            }
            p++;

            int64_t flag = 0;
            while (p < len && buf[p] != (uint8_t)'\n') {
                flag = flag * 10 + (int64_t)(buf[p] - 48);
                p++;
            }
            p++; /* skip '\n' */

            total_rows++;
            if (flag == 1) {
                revenue += price * qty;
            }
            cat_totals[cat] += qty;
            checksum = checksum * 131ULL + (uint64_t)(id + price * 3 + qty * 7 + cat * 11 + flag);
        }
    }

    int64_t cat_weighted = 0;
    for (int c = 0; c < 20; c++) {
        cat_weighted += cat_totals[c] * (int64_t)(c + 1);
    }

    printf("%lld %lld %lld %llu\n",
           (long long)total_rows,
           (long long)revenue,
           (long long)cat_weighted,
           (unsigned long long)checksum);
    free(buf);
    return 0;
}
