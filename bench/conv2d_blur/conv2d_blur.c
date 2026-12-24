// Image Processing Benchmark: 2D Float32 5x5 Direct Gaussian Convolution
// 1024 x 1024 image, repeated 5 times.

#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void conv5x5(const float *src, float *dst, int w, int h) {
    static const float kw[25] = {
        0.00390625f, 0.015625f, 0.0234375f, 0.015625f, 0.00390625f,
        0.015625f,   0.0625f,   0.09375f,   0.0625f,   0.015625f,
        0.0234375f,  0.09375f,  0.140625f,  0.09375f,  0.0234375f,
        0.015625f,   0.0625f,   0.09375f,   0.0625f,   0.015625f,
        0.00390625f, 0.015625f, 0.0234375f, 0.015625f, 0.00390625f
    };

    for (int y = 0; y < h; y++) {
        int row = y * w;
        if (y < 2 || y >= h - 2) {
            for (int x = 0; x < w; x++) {
                dst[row + x] = src[row + x];
            }
        } else {
            dst[row] = src[row];
            dst[row + 1] = src[row + 1];
            dst[row + w - 2] = src[row + w - 2];
            dst[row + w - 1] = src[row + w - 1];

            int r0 = (y - 2) * w;
            int r1 = (y - 1) * w;
            int r2 = row;
            int r3 = (y + 1) * w;
            int r4 = (y + 2) * w;

            for (int x = 2; x < w - 2; x++) {
                float acc =
                    src[r0 + x - 2] * kw[0]  + src[r0 + x - 1] * kw[1]  + src[r0 + x] * kw[2]  + src[r0 + x + 1] * kw[3]  + src[r0 + x + 2] * kw[4] +
                    src[r1 + x - 2] * kw[5]  + src[r1 + x - 1] * kw[6]  + src[r1 + x] * kw[7]  + src[r1 + x + 1] * kw[8]  + src[r1 + x + 2] * kw[9] +
                    src[r2 + x - 2] * kw[10] + src[r2 + x - 1] * kw[11] + src[r2 + x] * kw[12] + src[r2 + x + 1] * kw[13] + src[r2 + x + 2] * kw[14] +
                    src[r3 + x - 2] * kw[15] + src[r3 + x - 1] * kw[16] + src[r3 + x] * kw[17] + src[r3 + x + 1] * kw[18] + src[r3 + x + 2] * kw[19] +
                    src[r4 + x - 2] * kw[20] + src[r4 + x - 1] * kw[21] + src[r4 + x] * kw[22] + src[r4 + x + 1] * kw[23] + src[r4 + x + 2] * kw[24];
                dst[r2 + x] = acc;
            }
        }
    }
}

int main(void) {
    const int w = 1024;
    const int h = 1024;
    const int n = w * h;

    float *buf_a = (float *)malloc((size_t)n * sizeof(float));
    float *buf_b = (float *)malloc((size_t)n * sizeof(float));
    if (!buf_a || !buf_b) return 1;

    for (int y = 0; y < h; y++) {
        int row = y * w;
        for (int x = 0; x < w; x++) {
            buf_a[row + x] = (float)((x * 37 + y * 73) & 255) * 0.00390625f;
            buf_b[row + x] = 0.0f;
        }
    }

    for (int rep = 0; rep < 5; rep++) {
        if ((rep & 1) == 0) {
            conv5x5(buf_a, buf_b, w, h);
        } else {
            conv5x5(buf_b, buf_a, w, h);
        }
    }

    double sum = 0.0;
    for (int i = 0; i < n; i++) {
        sum += (double)buf_b[i];
    }

    printf("%.3f\n", sum / 1000.0);
    free(buf_a);
    free(buf_b);
    return 0;
}
