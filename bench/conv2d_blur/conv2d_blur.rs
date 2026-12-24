// Image Processing Benchmark: 2D Float32 5x5 Direct Gaussian Convolution
// 1024 x 1024 image, repeated 5 times.

fn conv5x5(src: &[f32], dst: &mut [f32], w: usize, h: usize) {
    const KW: [f32; 25] = [
        0.00390625, 0.015625, 0.0234375, 0.015625, 0.00390625,
        0.015625,   0.0625,   0.09375,   0.0625,   0.015625,
        0.0234375,  0.09375,  0.140625,  0.09375,  0.0234375,
        0.015625,   0.0625,   0.09375,   0.0625,   0.015625,
        0.00390625, 0.015625, 0.0234375, 0.015625, 0.00390625,
    ];

    for y in 0..h {
        let row = y * w;
        if y < 2 || y >= h - 2 {
            for x in 0..w {
                dst[row + x] = src[row + x];
            }
        } else {
            dst[row] = src[row];
            dst[row + 1] = src[row + 1];
            dst[row + w - 2] = src[row + w - 2];
            dst[row + w - 1] = src[row + w - 1];

            let r0 = (y - 2) * w;
            let r1 = (y - 1) * w;
            let r2 = row;
            let r3 = (y + 1) * w;
            let r4 = (y + 2) * w;

            for x in 2..(w - 2) {
                let acc =
                    src[r0 + x - 2] * KW[0]  + src[r0 + x - 1] * KW[1]  + src[r0 + x] * KW[2]  + src[r0 + x + 1] * KW[3]  + src[r0 + x + 2] * KW[4] +
                    src[r1 + x - 2] * KW[5]  + src[r1 + x - 1] * KW[6]  + src[r1 + x] * KW[7]  + src[r1 + x + 1] * KW[8]  + src[r1 + x + 2] * KW[9] +
                    src[r2 + x - 2] * KW[10] + src[r2 + x - 1] * KW[11] + src[r2 + x] * KW[12] + src[r2 + x + 1] * KW[13] + src[r2 + x + 2] * KW[14] +
                    src[r3 + x - 2] * KW[15] + src[r3 + x - 1] * KW[16] + src[r3 + x] * KW[17] + src[r3 + x + 1] * KW[18] + src[r3 + x + 2] * KW[19] +
                    src[r4 + x - 2] * KW[20] + src[r4 + x - 1] * KW[21] + src[r4 + x] * KW[22] + src[r4 + x + 1] * KW[23] + src[r4 + x + 2] * KW[24];
                dst[r2 + x] = acc;
            }
        }
    }
}

fn main() {
    let w: usize = 1024;
    let h: usize = 1024;
    let n: usize = w * h;

    let mut buf_a = vec![0.0f32; n];
    let mut buf_b = vec![0.0f32; n];

    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            buf_a[row + x] = (((x * 37 + y * 73) & 255) as f32) * 0.00390625f32;
        }
    }

    for rep in 0..5 {
        if (rep & 1) == 0 {
            conv5x5(&buf_a, &mut buf_b, w, h);
        } else {
            conv5x5(&buf_b, &mut buf_a, w, h);
        }
    }

    let mut sum: f64 = 0.0;
    for i in 0..n {
        sum += buf_b[i] as f64;
    }

    println!("{:.3}", sum / 1000.0);
}
