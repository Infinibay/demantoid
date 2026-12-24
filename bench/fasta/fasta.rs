// Computer Language Benchmarks Game: fasta
// Generates 10,000,000 random DNA bases using the classic CLBG LCG PRNG
// and Homo sapiens cumulative probability table, printing a checksum.

const IM: i64 = 139968;
const IA: i64 = 3877;
const IC: i64 = 29573;

fn gen_fasta(n: usize, seed: &mut i64, probs: &[f64], chars: &[u8]) -> u64 {
    let mut hash: u64 = 14695981039346656037;
    let inv_im: f64 = 1.0 / (IM as f64);
    let len = probs.len();
    let mut s = *seed;

    for _ in 0..n {
        s = (s * IA + IC) % IM;
        let r = (s as f64) * inv_im;
        let mut c = chars[len - 1];
        for j in 0..len {
            if r < probs[j] {
                c = chars[j];
                break;
            }
        }
        hash ^= c as u64;
        hash = hash.wrapping_mul(1099511628211);
    }

    *seed = s;
    hash
}

fn main() {
    let iub_p = [
        0.27, 0.39, 0.51, 0.78, 0.80, 0.82, 0.84, 0.86,
        0.88, 0.90, 0.92, 0.94, 0.96, 0.98, 1.00,
    ];
    let iub_c: [u8; 15] = [
        b'a', b'c', b'g', b't', b'B', b'D', b'H', b'K',
        b'M', b'N', b'R', b'S', b'V', b'W', b'Y',
    ];
    let hs_p = [
        0.3029549426680,
        0.5009432431601,
        0.6984905497412,
        1.0000000000000,
    ];
    let hs_c: [u8; 4] = [b'a', b'c', b'g', b't'];

    let mut seed: i64 = 42;
    let h1 = gen_fasta(5_000_000, &mut seed, &iub_p, &iub_c);
    let h2 = gen_fasta(5_000_000, &mut seed, &hs_p, &hs_c);
    println!("{} {}", h1, h2);
}
