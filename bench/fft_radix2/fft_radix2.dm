# DSP Benchmark: In-place iterative Cooley-Tukey Radix-2 Float64 FFT
# N = 65536, repeated 10 times with bit-reversal permutation and precomputed twiddles.

module BenchFftRadix2

import std.math

const PI: Float64 = 3.14159265358979323846

def main
  n = 65536
  log_n = 16
  half_n = n / 2
  reps = 10

  mut re = Array[Float64].with_capacity(n.to_u64)
  mut im = Array[Float64].with_capacity(n.to_u64)
  mut tw_re = Array[Float64].with_capacity(half_n.to_u64)
  mut tw_im = Array[Float64].with_capacity(half_n.to_u64)
  mut bitrev = Array[Int64].with_capacity(n.to_u64)

  k = 0
  while k < half_n
    angle = -2.0 * PI * k.to_f64 / n.to_f64
    tw_re.push!(Math.cos(angle))
    tw_im.push!(Math.sin(angle))
    k += 1
  end

  i = 0
  while i < n
    x = i
    r = 0
    b = 0
    while b < log_n
      r = (r << 1) | (x & 1)
      x = x >> 1
      b += 1
    end
    bitrev.push!(r)
    re.push!(0.0)
    im.push!(0.0)
    i += 1
  end

  total_avg_mag = 0.0
  rep = 0
  while rep < reps
    r_f = rep.to_f64
    i = 0
    while i < n
      fi = i.to_f64
      re[i] = Math.sin(fi * 0.01 + r_f * 0.1) + 0.5 * Math.cos(fi * 0.03)
      im[i] = Math.cos(fi * 0.02 - r_f * 0.05)
      i += 1
    end

    i = 0
    while i < n
      j = bitrev[i]
      if i < j
        tr = re[i]
        re[i] = re[j]
        re[j] = tr
        ti = im[i]
        im[i] = im[j]
        im[j] = ti
      end
      i += 1
    end

    len = 2
    while len <= n
      half = len >> 1
      step = n / len
      i = 0
      while i < n
        j = 0
        while j < half
          tw_idx = j * step
          wr = tw_re[tw_idx]
          wi = tw_im[tw_idx]
          u_re = re[i + j]
          u_im = im[i + j]
          v_re = re[i + j + half]
          v_im = im[i + j + half]
          t_re = wr * v_re - wi * v_im
          t_im = wr * v_im + wi * v_re
          re[i + j] = u_re + t_re
          im[i + j] = u_im + t_im
          re[i + j + half] = u_re - t_re
          im[i + j + half] = u_im - t_im
          j += 1
        end
        i += len
      end
      len = len << 1
    end

    mag_sum = 0.0
    i = 0
    while i < n
      mag_sum += Math.sqrt(re[i] * re[i] + im[i] * im[i])
      i += 1
    end
    total_avg_mag += mag_sum / n.to_f64
    rep += 1
  end

  puts math.fmt_f64(total_avg_mag, 4)
end
