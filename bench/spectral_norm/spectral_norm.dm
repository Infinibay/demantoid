# Computer Language Benchmarks Game: spectral-norm
# Eigenvalue approximation via power method, N = 2000.

module BenchSpectralNorm

import std.math

def eval_a(i: Int64, j: Int64) -> Float64
  ij = i + j
  1.0 / (ij * (ij + 1) / 2 + i + 1).to_f64
end

def eval_a_times_u!(n: Int64, u: Array[Float64], mut au: Array[Float64])
  i = 0
  while i < n
    sum = 0.0
    j = 0
    while j < n
      sum += eval_a(i, j) * u[j]
      j += 1
    end
    au[i] = sum
    i += 1
  end
end

def eval_at_times_u!(n: Int64, u: Array[Float64], mut au: Array[Float64])
  i = 0
  while i < n
    sum = 0.0
    j = 0
    while j < n
      sum += eval_a(j, i) * u[j]
      j += 1
    end
    au[i] = sum
    i += 1
  end
end

def eval_ata_times_u!(n: Int64, u: Array[Float64], mut atau: Array[Float64], mut tmp: Array[Float64])
  eval_a_times_u!(n, u, mut tmp)
  eval_at_times_u!(n, tmp, mut atau)
end

def main
  n = 2000
  mut u = Array[Float64].with_capacity(n.to_u64)
  mut v = Array[Float64].with_capacity(n.to_u64)
  mut tmp = Array[Float64].with_capacity(n.to_u64)
  i = 0
  while i < n
    u.push!(1.0)
    v.push!(0.0)
    tmp.push!(0.0)
    i += 1
  end

  iter = 0
  while iter < 10
    eval_ata_times_u!(n, u, mut v, mut tmp)
    eval_ata_times_u!(n, v, mut u, mut tmp)
    iter += 1
  end

  vbv = 0.0
  vv = 0.0
  i = 0
  while i < n
    vbv += u[i] * v[i]
    vv += v[i] * v[i]
    i += 1
  end

  puts math.fmt_f64(Math.sqrt(vbv / vv), 9)
end
