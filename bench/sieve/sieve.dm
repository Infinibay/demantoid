# Kostya / Classic Benchmark: Sieve of Eratosthenes
# Finds all primes up to 10,000,000, repeated 5 times.

module BenchSieve

def run_sieve!(limit: Int64, mut is_prime: Array[UInt8]) -> Int64
  i = 0
  while i <= limit
    is_prime[i] = 1_u8
    i += 1
  end
  is_prime[0] = 0_u8
  is_prime[1] = 0_u8

  p = 2
  while p * p <= limit
    if is_prime[p] != 0_u8
      m = p * p
      while m <= limit
        is_prime[m] = 0_u8
        m += p
      end
    end
    p += 1
  end

  count = 0
  i = 2
  while i <= limit
    if is_prime[i] != 0_u8
      count += 1
    end
    i += 1
  end
  count
end

def main
  limit = 10_000_000
  mut is_prime = Array[UInt8].with_capacity((limit + 1).to_u64)
  i = 0
  while i <= limit
    is_prime.push!(1_u8)
    i += 1
  end

  total = 0
  rep = 0
  while rep < 5
    total += run_sieve!(limit, mut is_prime)
    rep += 1
  end
  puts "#{total}"
end
