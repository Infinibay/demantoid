/* Computer Language Benchmarks Game: fannkuch-redux
 * Prefix-reversal permutation benchmark, N = 10.
 */
#include <stdio.h>

static void fannkuch(int n, int *out_checksum, int *out_max_flips) {
    int perm[16];
    int perm1[16];
    int count[16];

    for (int i = 0; i < n; i++) {
        perm1[i] = i;
    }

    int max_flips = 0;
    int checksum = 0;
    int perm_count = 0;
    int r = n;

    for (;;) {
        while (r != 1) {
            count[r - 1] = r;
            r--;
        }

        for (int i = 0; i < n; i++) {
            perm[i] = perm1[i];
        }

        int flips = 0;
        int k;
        while ((k = perm[0]) != 0) {
            int k2 = (k + 1) >> 1;
            for (int i = 0; i < k2; i++) {
                int tmp = perm[i];
                perm[i] = perm[k - i];
                perm[k - i] = tmp;
            }
            flips++;
        }

        if (flips > max_flips) {
            max_flips = flips;
        }
        checksum += (perm_count % 2 == 0) ? flips : -flips;

        for (;;) {
            if (r == n) {
                *out_checksum = checksum;
                *out_max_flips = max_flips;
                return;
            }
            int p0 = perm1[0];
            for (int i = 0; i < r; i++) {
                perm1[i] = perm1[i + 1];
            }
            perm1[r] = p0;
            count[r]--;
            if (count[r] > 0) {
                break;
            }
            r++;
        }
        perm_count++;
    }
}

int main(void) {
    int checksum = 0, max_flips = 0;
    fannkuch(10, &checksum, &max_flips);
    printf("%d\nPfannkuchen(10) = %d\n", checksum, max_flips);
    return 0;
}
