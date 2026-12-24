/* Deep Recursion Benchmark: tak(24, 16, 8) x 5 + fib(38) */
#include <stdint.h>
#include <stdio.h>

static int64_t tak(int64_t x, int64_t y, int64_t z) {
    if (y < x) {
        return tak(tak(x - 1, y, z), tak(y - 1, z, x), tak(z - 1, x, y));
    }
    return z;
}

static int64_t fib(int64_t n) {
    if (n < 2) {
        return n;
    }
    return fib(n - 1) + fib(n - 2);
}

int main(void) {
    int64_t sum = 0;
    int64_t prev = 9; /* tak(24, 16, 8) == 9, keeps loop from hoisting tak */
    for (int i = 0; i < 5; i++) {
        int64_t t = tak(24 + (prev - 9), 16, 8);
        sum += t;
        prev = t;
    }
    int64_t f = fib(38 + (prev - 9));
    int64_t total = sum + f;
    printf("%lld\n", (long long)total);
    return 0;
}
