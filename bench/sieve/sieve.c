/* Kostya / Classic Benchmark: Sieve of Eratosthenes
 * Finds all primes up to 10,000,000, repeated 5 times.
 */
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int64_t run_sieve(int64_t limit, uint8_t *is_prime) {
    memset(is_prime, 1, (size_t)(limit + 1));
    is_prime[0] = 0;
    is_prime[1] = 0;

    for (int64_t p = 2; p * p <= limit; p++) {
        if (is_prime[p]) {
            for (int64_t m = p * p; m <= limit; m += p) {
                is_prime[m] = 0;
            }
        }
    }

    int64_t count = 0;
    for (int64_t i = 2; i <= limit; i++) {
        if (is_prime[i]) {
            count++;
        }
    }
    return count;
}

int main(void) {
    const int64_t limit = 10000000;
    uint8_t *is_prime = (uint8_t *)malloc((size_t)(limit + 1));
    int64_t total = 0;
    for (int rep = 0; rep < 5; rep++) {
        total += run_sieve(limit, is_prime);
    }
    printf("%lld\n", (long long)total);
    free(is_prime);
    return 0;
}
