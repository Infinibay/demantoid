// Kostya Benchmark: Dense Matrix Multiplication (512x512 Float64)
// Uses cache-friendly i-k-j loop order with flat row-major arrays.

fn mat_gen(n: usize) -> Vec<f64> {
    let mut m = vec![0.0_f64; n * n];
    let tmp = 1.0 / (n as f64) / (n as f64);
    for i in 0..n {
        for j in 0..n {
            let di = i as f64;
            let dj = j as f64;
            m[i * n + j] = tmp * (di - dj) * (di + dj);
        }
    }
    m
}

fn mat_mul(n: usize, a: &[f64], b: &[f64], c: &mut [f64]) {
    for x in c.iter_mut() {
        *x = 0.0;
    }
    for i in 0..n {
        let i_off = i * n;
        for k in 0..n {
            let aik = a[i_off + k];
            let k_off = k * n;
            for j in 0..n {
                c[i_off + j] += aik * b[k_off + j];
            }
        }
    }
}

fn main() {
    let n = 512usize;
    let a = mat_gen(n);
    let b = mat_gen(n);
    let mut c = vec![0.0_f64; n * n];

    mat_mul(n, &a, &b, &mut c);
    println!("{:.6}", c[(n / 2) * n + (n / 2)]);
}
