// 128-bit Integer Arithmetic Benchmark: LCG + modular multiply-add + shifts (10M iterations)

fn main() {
    let n: i64 = 10_000_000;
    let mut state: u128 = 0x0123456789ABCDEF_FEDCBA9876543210u128;
    let mut acc: u128   = 0xCAFEBABE12345678_9ABCDEF013579BDFu128;
    let mult: u128      = 0x2360ED051FC65DA4_4385DF649FCCF645u128;
    let inc: u128       = 0x5851F42D4C957F2D_14057B7EF767814Fu128;
    let mix_k: u128     = 0x9E3779B97F4A7C15_BF58476D1CE4E5B9u128;
    let modulus: u128   = 0x0000000000000001_000000000000005Bu128;

    for _ in 0..n {
        state = state.wrapping_mul(mult).wrapping_add(inc);
        let mixed = (state >> 17) ^ (state << 29);
        let prod = state.wrapping_mul(mix_k).wrapping_add(mixed);
        acc = acc.wrapping_add(prod % modulus);
        acc ^= acc >> 33;
    }

    let hi = (acc >> 64) as u64;
    let lo = acc as u64;
    println!("{} {}", hi, lo);
}
