// Computer Language Benchmarks Game: fannkuch-redux
// Prefix-reversal permutation benchmark, N = 10.

fn fannkuch(n: usize) -> (i64, i64) {
    let mut perm = [0usize; 16];
    let mut perm1 = [0usize; 16];
    let mut count = [0usize; 16];

    for i in 0..n {
        perm1[i] = i;
    }

    let mut max_flips: i64 = 0;
    let mut checksum: i64 = 0;
    let mut perm_count: i64 = 0;
    let mut r = n;

    loop {
        while r != 1 {
            count[r - 1] = r;
            r -= 1;
        }

        for i in 0..n {
            perm[i] = perm1[i];
        }

        let mut flips: i64 = 0;
        loop {
            let k = perm[0];
            if k == 0 {
                break;
            }
            let k2 = (k + 1) >> 1;
            for i in 0..k2 {
                perm.swap(i, k - i);
            }
            flips += 1;
        }

        if flips > max_flips {
            max_flips = flips;
        }
        if perm_count % 2 == 0 {
            checksum += flips;
        } else {
            checksum -= flips;
        }

        loop {
            if r == n {
                return (checksum, max_flips);
            }
            let p0 = perm1[0];
            for i in 0..r {
                perm1[i] = perm1[i + 1];
            }
            perm1[r] = p0;
            count[r] -= 1;
            if count[r] > 0 {
                break;
            }
            r += 1;
        }
        perm_count += 1;
    }
}

fn main() {
    let (checksum, max_flips) = fannkuch(10);
    println!("{}\nPfannkuchen(10) = {}", checksum, max_flips);
}
