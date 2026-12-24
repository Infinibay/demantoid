// DSP Benchmark: In-place iterative Cooley-Tukey Radix-2 Float64 FFT
// N = 65536, repeated 10 times with bit-reversal permutation and precomputed twiddles.

#include <math.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static const double PI = 3.14159265358979323846;

int main(void) {
    const int n = 65536;
    const int log_n = 16;
    const int half_n = n / 2;
    const int reps = 10;

    double *re = (double *)malloc((size_t)n * sizeof(double));
    double *im = (double *)malloc((size_t)n * sizeof(double));
    double *tw_re = (double *)malloc((size_t)half_n * sizeof(double));
    double *tw_im = (double *)malloc((size_t)half_n * sizeof(double));
    int *bitrev = (int *)malloc((size_t)n * sizeof(int));
    if (!re || !im || !tw_re || !tw_im || !bitrev) return 1;

    for (int k = 0; k < half_n; k++) {
        double angle = -2.0 * PI * (double)k / (double)n;
        tw_re[k] = cos(angle);
        tw_im[k] = sin(angle);
    }

    for (int i = 0; i < n; i++) {
        int x = i;
        int r = 0;
        for (int b = 0; b < log_n; b++) {
            r = (r << 1) | (x & 1);
            x >>= 1;
        }
        bitrev[i] = r;
    }

    double total_avg_mag = 0.0;

    for (int rep = 0; rep < reps; rep++) {
        double r_f = (double)rep;
        for (int i = 0; i < n; i++) {
            double fi = (double)i;
            re[i] = sin(fi * 0.01 + r_f * 0.1) + 0.5 * cos(fi * 0.03);
            im[i] = cos(fi * 0.02 - r_f * 0.05);
        }

        for (int i = 0; i < n; i++) {
            int j = bitrev[i];
            if (i < j) {
                double tr = re[i];
                re[i] = re[j];
                re[j] = tr;
                double ti = im[i];
                im[i] = im[j];
                im[j] = ti;
            }
        }

        for (int len = 2; len <= n; len <<= 1) {
            int half = len >> 1;
            int step = n / len;
            for (int i = 0; i < n; i += len) {
                for (int j = 0; j < half; j++) {
                    int tw_idx = j * step;
                    double wr = tw_re[tw_idx];
                    double wi = tw_im[tw_idx];
                    double u_re = re[i + j];
                    double u_im = im[i + j];
                    double v_re = re[i + j + half];
                    double v_im = im[i + j + half];
                    double t_re = wr * v_re - wi * v_im;
                    double t_im = wr * v_im + wi * v_re;
                    re[i + j] = u_re + t_re;
                    im[i + j] = u_im + t_im;
                    re[i + j + half] = u_re - t_re;
                    im[i + j + half] = u_im - t_im;
                }
            }
        }

        double mag_sum = 0.0;
        for (int i = 0; i < n; i++) {
            mag_sum += sqrt(re[i] * re[i] + im[i] * im[i]);
        }
        total_avg_mag += mag_sum / (double)n;
    }

    printf("%.4f\n", total_avg_mag);

    free(re);
    free(im);
    free(tw_re);
    free(tw_im);
    free(bitrev);
    return 0;
}
