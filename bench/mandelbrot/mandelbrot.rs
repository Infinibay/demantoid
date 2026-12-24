// Computer Language Benchmarks Game: mandelbrot
// Generates a 4000x4000 Mandelbrot bitmap (max_iter = 50) and prints a checksum
// of the packed PBM bytes to verify identical output across languages.

fn main() {
    let n: i64 = 4000;
    let inv_n: f64 = 2.0 / (n as f64);
    let mut checksum: u64 = 0;

    for y in 0..n {
        let ci = (y as f64) * inv_n - 1.0;
        let mut byte_acc: u64 = 0;
        let mut bit_num: i64 = 0;

        for x in 0..n {
            let cr = (x as f64) * inv_n - 1.5;
            let (mut zr, mut zi) = (0.0_f64, 0.0_f64);
            let (mut tr, mut ti) = (0.0_f64, 0.0_f64);
            let mut iter = 0;

            while iter < 50 && (tr + ti) <= 4.0 {
                zi = 2.0 * zr * zi + ci;
                zr = tr - ti + cr;
                tr = zr * zr;
                ti = zi * zi;
                iter += 1;
            }

            byte_acc <<= 1;
            if tr + ti <= 4.0 {
                byte_acc |= 1;
            }
            bit_num += 1;

            if bit_num == 8 {
                checksum = checksum.wrapping_mul(131).wrapping_add(byte_acc);
                byte_acc = 0;
                bit_num = 0;
            } else if x == n - 1 {
                byte_acc <<= 8 - (n & 7);
                checksum = checksum.wrapping_mul(131).wrapping_add(byte_acc);
                byte_acc = 0;
                bit_num = 0;
            }
        }
    }

    println!("{}", checksum);
}
