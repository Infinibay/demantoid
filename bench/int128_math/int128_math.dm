# 128-bit Integer Arithmetic Benchmark: LCG + modular multiply-add + shifts (10M iterations)

module BenchInt128Math

def main
  n = 10_000_000
  state = 0x0123456789ABCDEF_FEDCBA9876543210_u128
  acc   = 0xCAFEBABE12345678_9ABCDEF013579BDF_u128
  mult    = 0x2360ED051FC65DA4_4385DF649FCCF645_u128
  inc     = 0x5851F42D4C957F2D_14057B7EF767814F_u128
  mix_k   = 0x9E3779B97F4A7C15_BF58476D1CE4E5B9_u128
  modulus = 0x0000000000000001_000000000000005B_u128

  i = 0
  while i < n
    state = state * mult + inc
    mixed = (state >> 17_u128) ^ (state << 29_u128)
    prod = state * mix_k + mixed
    acc = acc + (prod % modulus)
    acc = acc ^ (acc >> 33_u128)
    i += 1
  end

  hi = (acc >> 64_u128).to_u64
  lo = (acc & 0xFFFFFFFFFFFFFFFF_u128).to_u64
  puts "#{hi} #{lo}"
end
