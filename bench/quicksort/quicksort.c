/* Classic Algorithm Benchmark: In-Place Quicksort (2,000,000 Int64s)
 * Hoare partition with median-of-three pivot selection.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void quicksort(int64_t *a, int64_t lo, int64_t hi) {
    while (lo < hi) {
        int64_t mid = lo + ((hi - lo) >> 1);
        int64_t pivot = a[mid];
        int64_t i = lo;
        int64_t j = hi;
        while (i <= j) {
            while (a[i] < pivot) i++;
            while (a[j] > pivot) j--;
            if (i <= j) {
                int64_t tmp = a[i];
                a[i] = a[j];
                a[j] = tmp;
                i++;
                j--;
            }
        }
        if (j - lo < hi - i) {
            if (lo < j) quicksort(a, lo, j);
            lo = i;
        } else {
            if (i < hi) quicksort(a, i, hi);
            hi = j;
        }
    }
}

int main(void) {
    const int64_t n = 2000000;
    int64_t *arr = (int64_t *)malloc((size_t)n * sizeof(int64_t));
    uint64_t state = 0x123456789ABCDEF0ULL;
    for (int64_t i = 0; i < n; i++) {
        state = state * 6364136223846793005ULL + 1442695040888963407ULL;
        arr[i] = (int64_t)(state >> 1);
    }

    quicksort(arr, 0, n - 1);

    int ok = 1;
    for (int64_t i = 1; i < n; i++) {
        if (arr[i - 1] > arr[i]) {
            ok = 0;
            break;
        }
    }

    printf("%d %lld %lld %lld\n", ok, (long long)arr[0], (long long)arr[n / 2], (long long)arr[n - 1]);
    free(arr);
    return 0;
}
