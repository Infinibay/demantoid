# Image Processing Benchmark: 2D Float32 5x5 Direct Gaussian Convolution
# 1024 x 1024 image, repeated 5 times.

module BenchConv2dBlur

import std.math

def conv5x5!(src: Array[Float32], mut dst: Array[Float32], w: Int64, h: Int64)
  k00 = 0.00390625_f32
  k01 = 0.015625_f32
  k02 = 0.0234375_f32
  k11 = 0.0625_f32
  k12 = 0.09375_f32
  k22 = 0.140625_f32

  y = 0
  while y < h
    row = y * w
    if y < 2 || y >= h - 2
      x = 0
      while x < w
        dst[row + x] = src[row + x]
        x += 1
      end
    else
      dst[row] = src[row]
      dst[row + 1] = src[row + 1]
      dst[row + w - 2] = src[row + w - 2]
      dst[row + w - 1] = src[row + w - 1]

      r0 = (y - 2) * w
      r1 = (y - 1) * w
      r2 = row
      r3 = (y + 1) * w
      r4 = (y + 2) * w

      x = 2
      limit_x = w - 2
      while x < limit_x
        acc =
          src[r0 + x - 2] * k00 + src[r0 + x - 1] * k01 + src[r0 + x] * k02 + src[r0 + x + 1] * k01 + src[r0 + x + 2] * k00 +
          src[r1 + x - 2] * k01 + src[r1 + x - 1] * k11 + src[r1 + x] * k12 + src[r1 + x + 1] * k11 + src[r1 + x + 2] * k01 +
          src[r2 + x - 2] * k02 + src[r2 + x - 1] * k12 + src[r2 + x] * k22 + src[r2 + x + 1] * k12 + src[r2 + x + 2] * k02 +
          src[r3 + x - 2] * k01 + src[r3 + x - 1] * k11 + src[r3 + x] * k12 + src[r3 + x + 1] * k11 + src[r3 + x + 2] * k01 +
          src[r4 + x - 2] * k00 + src[r4 + x - 1] * k01 + src[r4 + x] * k02 + src[r4 + x + 1] * k01 + src[r4 + x + 2] * k00
        dst[r2 + x] = acc
        x += 1
      end
    end
    y += 1
  end
end

def main
  w = 1024
  h = 1024
  n = w * h

  mut buf_a = Array[Float32].with_capacity(n.to_u64)
  mut buf_b = Array[Float32].with_capacity(n.to_u64)

  y = 0
  while y < h
    x = 0
    while x < w
      buf_a.push!(((x * 37 + y * 73) & 255).to_f32 * 0.00390625_f32)
      buf_b.push!(0.0_f32)
      x += 1
    end
    y += 1
  end

  rep = 0
  while rep < 5
    if (rep & 1) == 0
      conv5x5!(buf_a, mut buf_b, w, h)
    else
      conv5x5!(buf_b, mut buf_a, w, h)
    end
    rep += 1
  end

  sum = 0.0
  i = 0
  while i < n
    sum += buf_b[i].to_f64
    i += 1
  end

  puts math.fmt_f64(sum / 1000.0, 3)
end
