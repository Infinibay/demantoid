# Computer Language Benchmarks Game: fasta
# Generates 10,000,000 random DNA bases using the classic CLBG LCG PRNG
# and Homo sapiens cumulative probability table, printing a checksum.

module BenchFasta

const IM: Int64 = 139968
const IA: Int64 = 3877
const IC: Int64 = 29573

def gen_fasta(n: Int64, seed_in: Int64, probs: Array[Float64], chars: Array[UInt8]) -> (UInt64, Int64)
  hash: UInt64 = 14695981039346656037_u64
  inv_im = 1.0 / IM.to_f64
  len = probs.len
  s = seed_in

  i = 0
  while i < n
    s = (s * IA + IC) % IM
    r = s.to_f64 * inv_im
    c = chars[len - 1]
    j = 0
    while j < len
      if r < probs[j]
        c = chars[j]
        break
      end
      j += 1
    end
    hash = hash ^ c.to_u64
    hash = hash * 1099511628211_u64
    i += 1
  end

  (hash, s)
end

def main
  iub_p = [
    0.27, 0.39, 0.51, 0.78, 0.80, 0.82, 0.84, 0.86,
    0.88, 0.90, 0.92, 0.94, 0.96, 0.98, 1.00
  ]
  iub_c = [
    97_u8, 99_u8, 103_u8, 116_u8, 66_u8, 68_u8, 72_u8, 75_u8,
    77_u8, 78_u8, 82_u8, 83_u8, 86_u8, 87_u8, 89_u8
  ]
  hs_p = [
    0.3029549426680,
    0.5009432431601,
    0.6984905497412,
    1.0000000000000
  ]
  hs_c = [97_u8, 99_u8, 103_u8, 116_u8]

  (h1, seed1) = gen_fasta(5_000_000, 42, iub_p, iub_c)
  (h2, _seed2) = gen_fasta(5_000_000, seed1, hs_p, hs_c)
  puts "#{h1} #{h2}"
end
