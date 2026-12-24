# Kostya Benchmark: Dense Matrix Multiplication (512x512 Float64)
# Uses cache-friendly i-k-j loop order with flat row-major arrays.

module BenchMatmul

import std.math

def mat_gen(n: Int64) -> Array[Float64]
  nn = n * n
  mut m = Array[Float64].with_capacity(nn.to_u64)
  tmp = 1.0 / n.to_f64 / n.to_f64
  i = 0
  while i < n
    j = 0
    while j < n
      m.push!(tmp * (i - j).to_f64 * (i + j).to_f64)
      j += 1
    end
    i += 1
  end
  m
end

def mat_mul!(n: Int64, a: Array[Float64], b: Array[Float64], mut c: Array[Float64])
  i = 0
  while i < n
    i_off = i * n
    k = 0
    while k < n
      aik = a[i_off + k]
      k_off = k * n
      j = 0
      while j < n
        c[i_off + j] += aik * b[k_off + j]
        j += 1
      end
      k += 1
    end
    i += 1
  end
end

def main
  n = 512
  a = mat_gen(n)
  b = mat_gen(n)
  nn = n * n
  mut c = Array[Float64].with_capacity(nn.to_u64)
  i = 0
  while i < nn
    c.push!(0.0)
    i += 1
  end

  mat_mul!(n, a, b, mut c)
  puts math.fmt_f64(c[(n / 2) * n + (n / 2)], 6)
end
