// Kostya / Classic Benchmark: Sieve of Eratosthenes
// Finds all primes up to 10,000,000, repeated 5 times.

fn run_sieve(limit: usize, is_prime: &mut [u8]) -> i64 {
    for b in is_prime.iter_mut() {
        *b = 1;
    }
    is_prime[0] = 0;
    is_prime[1] = 0;

    let mut p = 2usize;
    while p * p <= limit {
        if is_prime[p] != 0 {
            let mut m = p * p;
            while m <= limit {
                is_prime[m] = 0;
                m += p;
            }
        }
        p += 1;
    }

    let mut count: i64 = 0;
    for i in 2..=limit {
        if is_prime[i] != 0 {
            count += 1;
        }
    }
    count
}

fn main() {
    let limit = 10_000_000usize;
    let mut is_prime = vec![1u8; limit + 1];
    let mut total: i64 = 0;
    for _ in 0..5 {
        total += run_sieve(limit, &mut is_prime);
    }
    println!("{}", total);
}
