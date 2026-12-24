// DSP Benchmark: In-place iterative Cooley-Tukey Radix-2 Float64 FFT
// N = 65536, repeated 10 times with bit-reversal permutation and precomputed twiddles.

const PI: f64 = 3.14159265358979323846;

fn main() {
    let n: usize = 65536;
    let log_n: usize = 16;
    let half_n: usize = n / 2;
    let reps: usize = 10;

    let mut re = vec![0.0f64; n];
    let mut im = vec![0.0f64; n];
    let mut tw_re = vec![0.0f64; half_n];
    let mut tw_im = vec![0.0f64; half_n];
    let mut bitrev = vec![0usize; n];

    for k in 0..half_n {
        let angle = -2.0 * PI * (k as f64) / (n as f64);
        tw_re[k] = angle.cos();
        tw_im[k] = angle.sin();
    }

    for i in 0..n {
        let mut x = i;
        let mut r = 0usize;
        for _ in 0..log_n {
            r = (r << 1) | (x & 1);
            x >>= 1;
        }
        bitrev[i] = r;
    }

    let mut total_avg_mag: f64 = 0.0;

    for rep in 0..reps {
        let r_f = rep as f64;
        for i in 0..n {
            let fi = i as f64;
            re[i] = (fi * 0.01 + r_f * 0.1).sin() + 0.5 * (fi * 0.03).cos();
            im[i] = (fi * 0.02 - r_f * 0.05).cos();
        }

        for i in 0..n {
            let j = bitrev[i];
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }

        let mut len = 2usize;
        while len <= n {
            let half = len >> 1;
            let step = n / len;
            let mut i = 0usize;
            while i < n {
                for j in 0..half {
                    let tw_idx = j * step;
                    let wr = tw_re[tw_idx];
                    let wi = tw_im[tw_idx];
                    let u_re = re[i + j];
                    let u_im = im[i + j];
                    let v_re = re[i + j + half];
                    let v_im = im[i + j + half];
                    let t_re = wr * v_re - wi * v_im;
                    let t_im = wr * v_im + wi * v_re;
                    re[i + j] = u_re + t_re;
                    im[i + j] = u_im + t_im;
                    re[i + j + half] = u_re - t_re;
                    im[i + j + half] = u_im - t_im;
                }
                i += len;
            }
            len <<= 1;
        }

        let mut mag_sum: f64 = 0.0;
        for i in 0..n {
            mag_sum += (re[i] * re[i] + im[i] * im[i]).sqrt();
        }
        total_avg_mag += mag_sum / (n as f64);
    }

    println!("{:.4}", total_avg_mag);
}
