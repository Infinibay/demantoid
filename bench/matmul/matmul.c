/* Kostya Benchmark: Dense Matrix Multiplication (512x512 Float64)
 * Uses cache-friendly i-k-j loop order with flat row-major arrays.
 */
#include <stdio.h>
#include <stdlib.h>

static void mat_gen(int n, double *m) {
    double tmp = 1.0 / (double)n / (double)n;
    for (int i = 0; i < n; i++) {
        for (int j = 0; j < n; j++) {
            m[(size_t)i * (size_t)n + (size_t)j] = tmp * (double)(i - j) * (double)(i + j);
        }
    }
}

static void mat_mul(int n, const double *a, const double *b, double *c) {
    size_t nn = (size_t)n * (size_t)n;
    for (size_t i = 0; i < nn; i++) {
        c[i] = 0.0;
    }
    for (int i = 0; i < n; i++) {
        double *ci = &c[(size_t)i * (size_t)n];
        for (int k = 0; k < n; k++) {
            double aik = a[(size_t)i * (size_t)n + (size_t)k];
            const double *bk = &b[(size_t)k * (size_t)n];
            for (int j = 0; j < n; j++) {
                ci[j] += aik * bk[j];
            }
        }
    }
}

int main(void) {
    const int n = 512;
    size_t nn = (size_t)n * (size_t)n;
    double *a = (double *)malloc(nn * sizeof(double));
    double *b = (double *)malloc(nn * sizeof(double));
    double *c = (double *)malloc(nn * sizeof(double));

    mat_gen(n, a);
    mat_gen(n, b);
    mat_mul(n, a, b, c);

    printf("%.6f\n", c[(size_t)(n / 2) * (size_t)n + (size_t)(n / 2)]);
    free(a);
    free(b);
    free(c);
    return 0;
}
