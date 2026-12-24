# Computer Language Benchmarks Game: mandelbrot
# Generates a 4000x4000 Mandelbrot bitmap (max_iter = 50) and prints a checksum
# of the packed PBM bytes to verify identical output across languages.

module BenchMandelbrot

def main
  n = 4000
  inv_n = 2.0 / n.to_f64
  checksum: UInt64 = 0_u64

  y = 0
  while y < n
    ci = y.to_f64 * inv_n - 1.0
    byte_acc: UInt64 = 0_u64
    bit_num = 0

    x = 0
    while x < n
      cr = x.to_f64 * inv_n - 1.5
      zr = 0.0
      zi = 0.0
      tr = 0.0
      ti = 0.0
      iter = 0

      while iter < 50 && (tr + ti) <= 4.0
        zi = 2.0 * zr * zi + ci
        zr = tr - ti + cr
        tr = zr * zr
        ti = zi * zi
        iter += 1
      end

      byte_acc = byte_acc << 1_u64
      if tr + ti <= 4.0
        byte_acc = byte_acc | 1_u64
      end
      bit_num += 1

      if bit_num == 8
        checksum = checksum * 131_u64 + byte_acc
        byte_acc = 0_u64
        bit_num = 0
      elsif x == n - 1
        shift = (8 - (n & 7)).to_u64
        byte_acc = byte_acc << shift
        checksum = checksum * 131_u64 + byte_acc
        byte_acc = 0_u64
        bit_num = 0
      end
      x += 1
    end
    y += 1
  end

  puts "#{checksum}"
end
