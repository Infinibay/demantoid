# Demantoid Compiler Optimizer, SIMD & Auto-Parallelization Benchmark Suite
# Exercises:
#   1. Constant folding, propagation, algebraic simplification & dead-branch elimination
#   2. Hardware bit intrinsics (POPCNT / LZCNT / TZCNT / BSWAP)
#   3. Dense Float64 SIMD vectorization & FMA contraction (dot product + matmul)
#   4. Auto-parallelized large counted Int64 & Float64 reduction loops
#   5. Lean-4 verified total def kernels (`llvm.assume` contract optimization)
#   6. Tail-call optimized (TCO) deep recursion (1,000,000 depth, zero stack overflow)
#   7. SIMD-accelerated runtime string transforms (`upcase` / `downcase` / int formatting)

module OptimizerSimdParallelBench

import std.time
import std.bits
import std.linalg
import std.math
import std.string
import std.io

const OPT_MAGIC_A: Int64 = 1024
const OPT_MAGIC_B: Int64 = 2048
const OPT_FOLDED_EXPECT: Int64 = 6144

pub verified total def optbench_verified_clamp(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
    lo
  else
    if x > hi
      hi
    else
      x
    end
  end
end

pub verified total def optbench_verified_scale(x: Int64) -> res: Int64
  requires x >= 0 && x <= 1000000
  ensures  res == x * 3 + 7

  x * 3 + 7
end

def optbench_dead_helper_never_called(a: Int64, b: Int64) -> Int64
  a * 17 + b * 31
end

def optbench_tco_sum(n: Int64, acc: Int64) -> Int64
  if n <= 0
    return acc
  end
  optbench_tco_sum(n - 1, acc + n)
end

def optbench_const_and_branches -> Int64
  # Constant folding & dead branch elimination target
  base = (OPT_MAGIC_A + OPT_MAGIC_B) * 2
  acc = 0
  if true && (10 + 20 == 30)
    acc = base
  else
    acc = -999999
  end
  while false
    acc = acc + 1
  end
  acc
end

def optbench_bit_intrinsics -> Int64
  sw = Stopwatch.start
  acc: UInt64 = 0_u64
  i: UInt64 = 1_u64
  while i <= 400000_u64
    v = i * 6364136223846793005_u64 + 1442695040888963407_u64
    p = Bits.popcount(v)
    lz = Bits.clz(v | 1_u64)
    tz = Bits.ctz(v | 1_u64)
    bs = Bits.bswap64(v)
    acc = acc + p + lz + tz + (bs & 255_u64)
    i += 1_u64
  end
  us = sw.elapsed_us
  if acc == 0_u64
    error_msg("bit intrinsics failed")
    return -1
  end
  puts "  Bit Intrinsics (400k x 4 ops)     | #{fmt_f64(us.to_f64 / 1000.0, 3)} ms | acc=#{acc}"
  us
end

def optbench_simd_dot_and_matmul -> Int64
  n = 65536
  a = Array[Float64].with_capacity(n.to_u64)
  b = Array[Float64].with_capacity(n.to_u64)
  i = 0
  while i < n
    a.push!((i % 97).to_f64 * 0.125)
    b.push!(((i * 3) % 89).to_f64 * 0.25)
    i += 1
  end

  sw = Stopwatch.start
  dot = 0.0
  rep = 0
  while rep < 40
    dot += vec_dot(a, b)
    rep += 1
  end
  dot_us = sw.elapsed_us

  # 96x96 dense Float64 matmul (tests LTO Array inlining + SIMD + FMA)
  dim = 96
  m1 = Matrix.zeros(dim, dim)
  m2 = Matrix.zeros(dim, dim)
  r = 0
  while r < dim
    c = 0
    while c < dim
      m1.set!(r, c, ((r + c) % 17).to_f64 * 0.25)
      m2.set!(r, c, ((r * 5 + c) % 13).to_f64 * 0.125)
      c += 1
    end
    r += 1
  end

  sw.reset!
  prod = matmul(m1, m2)
  mm_us = sw.elapsed_us
  tr = prod.trace
  if dot <= 0.0 || tr <= 0.0
    error_msg("simd dot/matmul failed")
    return -1
  end
  puts "  SIMD vec_dot (64k x 40)           | #{fmt_f64(dot_us.to_f64 / 1000.0, 3)} ms | dot=#{fmt_f64(dot, 1)}"
  puts "  SIMD matmul (96x96 dense f64)     | #{fmt_f64(mm_us.to_f64 / 1000.0, 3)} ms | trace=#{fmt_f64(tr, 2)}"
  dot_us + mm_us
end

def optbench_parallel_reductions -> Int64
  # Large pure counted Int64 reduction (auto-parallelized at -O3 / --auto-parallel!)
  n_int = 20000000
  sw = Stopwatch.start
  sum_i = 0
  i = 0
  while i < n_int
    sum_i += (i * 3 + 1) ^ (i >> 2)
    i += 1
  end
  i_us = sw.elapsed_us

  # Large pure counted Float64 reduction (auto-parallelized + SIMD FMA!)
  n_flt = 8000000
  sw.reset!
  sum_f = 0.0
  j = 0
  while j < n_flt
    sum_f += 1.0 / (1.0 + j.to_f64 * 0.0001)
    j += 1
  end
  f_us = sw.elapsed_us

  if sum_i == 0 || sum_f <= 0.0
    error_msg("parallel reduction failed")
    return -1
  end
  puts "  Par-Reduce Int64 (20M iters)      | #{fmt_f64(i_us.to_f64 / 1000.0, 3)} ms | sum=#{sum_i}"
  puts "  Par-Reduce Float64 (8M iters)     | #{fmt_f64(f_us.to_f64 / 1000.0, 3)} ms | sum=#{fmt_f64(sum_f, 4)}"
  i_us + f_us
end

def optbench_verified_and_tco -> Int64
  sw = Stopwatch.start
  acc = 0
  i = 0
  while i < 500000
    c = optbench_verified_clamp(i, 10, 99990)
    acc += optbench_verified_scale(c)
    i += 1
  end
  v_us = sw.elapsed_us

  sw.reset!
  tco_res = optbench_tco_sum(200000, 0)
  tco_us = sw.elapsed_us
  if acc <= 0 || tco_res != 20000100000
    error_msg("verified/tco check failed: tco=#{tco_res}")
    return -1
  end
  puts "  Verified Contracts (500k calls)   | #{fmt_f64(v_us.to_f64 / 1000.0, 3)} ms | acc=#{acc}"
  puts "  Tail-Call Recursion (200k depth)  | #{fmt_f64(tco_us.to_f64 / 1000.0, 3)} ms | sum=#{tco_res}"
  v_us + tco_us
end

def optbench_simd_strings -> Int64
  s = "Demantoid-Compiler-Optimization-Engine-AVX2-NEON-LLVM23-ZeroGC-Verified-Fast-2026!"
  sw = Stopwatch.start
  total = 0
  i = 0
  while i < 50000
    u = s.upcase
    d = u.downcase
    total += d.size.to_int
    i += 1
  end
  us = sw.elapsed_us
  if total != 50000 * s.size.to_int
    error_msg("simd strings failed")
    return -1
  end
  puts "  SIMD Strings (50k up+down)        | #{fmt_f64(us.to_f64 / 1000.0, 3)} ms | bytes=#{total}"
  us
end

def main -> Int64
  puts section_banner("Demantoid Optimizer, SIMD & Parallel Benchmark")
  folded = optbench_const_and_branches
  if folded != OPT_FOLDED_EXPECT
    error_msg("constant folding mismatch: #{folded}")
    return 1
  end
  total = 0
  t1 = optbench_bit_intrinsics
  return 1 if t1 < 0
  total += t1
  t2 = optbench_simd_dot_and_matmul
  return 1 if t2 < 0
  total += t2
  t3 = optbench_parallel_reductions
  return 1 if t3 < 0
  total += t3
  t4 = optbench_verified_and_tco
  return 1 if t4 < 0
  total += t4
  t5 = optbench_simd_strings
  return 1 if t5 < 0
  total += t5
  puts "  TOTAL OPTIMIZER BENCH TIME: #{fmt_f64(total.to_f64 / 1000.0, 3)} ms"
  0
end
