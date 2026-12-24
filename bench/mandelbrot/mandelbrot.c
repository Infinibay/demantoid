/* Computer Language Benchmarks Game: mandelbrot
 * Generates a 4000x4000 Mandelbrot bitmap (max_iter = 50) and prints a checksum
 * of the packed PBM bytes to verify identical output across languages.
 */
#include <stdint.h>
#include <stdio.h>

int main(void) {
    const int n = 4000;
    const double inv_n = 2.0 / (double)n;
    uint64_t checksum = 0;

    for (int y = 0; y < n; y++) {
        double ci = (double)y * inv_n - 1.0;
        uint32_t byte_acc = 0;
        int bit_num = 0;

        for (int x = 0; x < n; x++) {
            double cr = (double)x * inv_n - 1.5;
            double zr = 0.0, zi = 0.0;
            double tr = 0.0, ti = 0.0;
            int iter = 0;

            while (iter < 50 && (tr + ti) <= 4.0) {
                zi = 2.0 * zr * zi + ci;
                zr = tr - ti + cr;
                tr = zr * zr;
                ti = zi * zi;
                iter++;
            }

            byte_acc <<= 1;
            if (tr + ti <= 4.0) {
                byte_acc |= 1;
            }
            bit_num++;

            if (bit_num == 8) {
                checksum = (checksum * 131ULL + (uint64_t)byte_acc) & 0xFFFFFFFFFFFFFFFFULL;
                byte_acc = 0;
                bit_num = 0;
            } else if (x == n - 1) {
                byte_acc <<= (8 - (n & 7));
                checksum = (checksum * 131ULL + (uint64_t)byte_acc) & 0xFFFFFFFFFFFFFFFFULL;
                byte_acc = 0;
                bit_num = 0;
            }
        }
    }

    printf("%llu\n", (unsigned long long)checksum);
    return 0;
}
