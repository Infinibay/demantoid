/* Classic Algorithm Benchmark: Iterative Bottom-Up Mergesort (2,000,000 Int64s)
 * Ping-pong merge passes between primary array and auxiliary buffer.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void merge_pass(const int64_t *src, int64_t *dst, int64_t n, int64_t width) {
    int64_t left = 0;
    while (left < n) {
        int64_t mid = left + width;
        if (mid > n) mid = n;
        int64_t right = left + width * 2;
        if (right > n) right = n;

        int64_t i = left;
        int64_t j = mid;
        int64_t k = left;
        while (i < mid && j < right) {
            if (src[i] <= src[j]) {
                dst[k++] = src[i++];
            } else {
                dst[k++] = src[j++];
            }
        }
        while (i < mid) {
            dst[k++] = src[i++];
        }
        while (j < right) {
            dst[k++] = src[j++];
        }
        left += width * 2;
    }
}

int main(void) {
    const int64_t n = 2000000;
    int64_t *arr = (int64_t *)malloc((size_t)n * sizeof(int64_t));
    int64_t *aux = (int64_t *)malloc((size_t)n * sizeof(int64_t));
    if (!arr || !aux) return 1;

    uint64_t state = 0x123456789ABCDEF0ULL;
    for (int64_t i = 0; i < n; i++) {
        state = state * 6364136223846793005ULL + 1442695040888963407ULL;
        arr[i] = (int64_t)(state >> 1);
    }

    int from_arr = 1;
    int64_t width = 1;
    while (width < n) {
        if (from_arr) {
            merge_pass(arr, aux, n, width);
        } else {
            merge_pass(aux, arr, n, width);
        }
        from_arr = !from_arr;
        width *= 2;
    }
    if (!from_arr) {
        for (int64_t i = 0; i < n; i++) {
            arr[i] = aux[i];
        }
    }

    int ok = 1;
    for (int64_t i = 1; i < n; i++) {
        if (arr[i - 1] > arr[i]) {
            ok = 0;
            break;
        }
    }

    printf("%d %lld %lld %lld\n", ok, (long long)arr[0], (long long)arr[n / 2], (long long)arr[n - 1]);
    free(arr);
    free(aux);
    return 0;
}
