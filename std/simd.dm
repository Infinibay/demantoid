# Demantoid Standard Library — Portable SIMD Vectors (Zero-Heap)
# 100% `no_alloc`: fixed-width vector types backed by `FixedArray` that
# auto-vectorize cleanly under Demantoid `-O3` LLVM SLP/LoopVectorize (AVX2/NEON).

module StdSimd
no_alloc

# === Verified Lane & Vectorization Kernels (Lean 4 Proved) ===

pub verified total def simd_lane_valid?(lane: UInt64, width: UInt64) -> res: Bool
  requires width > 0
  ensures  res == (lane < width)

  lane < width
end

pub verified total def simd_lane_clamp(lane: UInt64, width: UInt64) -> res: UInt64
  requires width > 0
  ensures  res < width

  if lane >= width
    width - 1
  else
    lane
  end
end

pub verified total def simd_vec_chunks(len: UInt64, width: UInt64) -> res: UInt64
  requires width > 0
  ensures  res == len / width

  len / width
end

pub verified total def simd_vec_tail(len: UInt64, width: UInt64) -> res: UInt64
  requires width > 0
  ensures  res == len % width

  len % width
end

pub verified total def simd_aligned_len(len: UInt64, width: UInt64) -> res: UInt64
  requires width > 0
  ensures  res == len - (len % width)

  len - (len % width)
end

pub verified total def simd_align4_down(len: UInt64) -> res: UInt64
  ensures res <= len && (res % 4) == 0

  len - (len % 4)
end

pub verified total def simd_align16_down(len: UInt64) -> res: UInt64
  ensures res <= len && (res % 16) == 0

  len - (len % 16)
end

# === Vec4f64 (256-bit / 4x Float64) ===

pub struct Vec4f64
  lanes: FixedArray[Float64, 4]
end

impl Vec4f64
  pub def zero -> Vec4f64
    Vec4f64.new
  end

  pub def splat(v: Float64) -> Vec4f64
    out = Vec4f64.new
    out.lanes[0] = v
    out.lanes[1] = v
    out.lanes[2] = v
    out.lanes[3] = v
    out
  end

  pub def from4(a: Float64, b: Float64, c: Float64, d: Float64) -> Vec4f64
    out = Vec4f64.new
    out.lanes[0] = a
    out.lanes[1] = b
    out.lanes[2] = c
    out.lanes[3] = d
    out
  end

  pub def get(i: Size) -> Float64
    idx = simd_lane_clamp(i, 4_u64)
    @lanes[idx]
  end

  pub def set!(i: Size, v: Float64)
    if simd_lane_valid?(i, 4_u64)
      @lanes[i] = v
    end
  end

  pub def add(other: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] + other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def sub(other: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] - other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def mul(other: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] * other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def fma(b: Vec4f64, c: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] * b.lanes[i] + c.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def min(other: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a <= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def max(other: Vec4f64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a >= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def dot(other: Vec4f64) -> Float64
    @lanes[0] * other.lanes[0] + @lanes[1] * other.lanes[1] + @lanes[2] * other.lanes[2] + @lanes[3] * other.lanes[3]
  end

  pub def hsum -> Float64
    (@lanes[0] + @lanes[1]) + (@lanes[2] + @lanes[3])
  end

  pub def clamp(lo: Float64, hi: Float64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      v = @lanes[i]
      out.lanes[i] = if v < lo then lo elsif v > hi then hi else v end
      i += 1_u64
    end
    out
  end

  pub def abs -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      v = @lanes[i]
      out.lanes[i] = if v < 0.0 then -v else v end
      i += 1_u64
    end
    out
  end

  pub def scale(s: Float64) -> Vec4f64
    out = Vec4f64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] * s
      i += 1_u64
    end
    out
  end
end

# === Vec4i64 (256-bit / 4x Int64) ===

pub struct Vec4i64
  lanes: FixedArray[Int64, 4]
end

impl Vec4i64
  pub def zero -> Vec4i64
    Vec4i64.new
  end

  pub def splat(v: Int64) -> Vec4i64
    out = Vec4i64.new
    out.lanes[0] = v
    out.lanes[1] = v
    out.lanes[2] = v
    out.lanes[3] = v
    out
  end

  pub def from4(a: Int64, b: Int64, c: Int64, d: Int64) -> Vec4i64
    out = Vec4i64.new
    out.lanes[0] = a
    out.lanes[1] = b
    out.lanes[2] = c
    out.lanes[3] = d
    out
  end

  pub def get(i: Size) -> Int64
    idx = simd_lane_clamp(i, 4_u64)
    @lanes[idx]
  end

  pub def set!(i: Size, v: Int64)
    if simd_lane_valid?(i, 4_u64)
      @lanes[i] = v
    end
  end

  pub def add(other: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] + other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def sub(other: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] - other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def mul(other: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] * other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def fma(b: Vec4i64, c: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      out.lanes[i] = @lanes[i] * b.lanes[i] + c.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def min(other: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a <= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def max(other: Vec4i64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a >= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def dot(other: Vec4i64) -> Int64
    @lanes[0] * other.lanes[0] + @lanes[1] * other.lanes[1] + @lanes[2] * other.lanes[2] + @lanes[3] * other.lanes[3]
  end

  pub def hsum -> Int64
    (@lanes[0] + @lanes[1]) + (@lanes[2] + @lanes[3])
  end

  pub def clamp(lo: Int64, hi: Int64) -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      v = @lanes[i]
      out.lanes[i] = if v < lo then lo elsif v > hi then hi else v end
      i += 1_u64
    end
    out
  end

  pub def abs -> Vec4i64
    out = Vec4i64.new
    i: Size = 0_u64
    while i < 4_u64
      v = @lanes[i]
      out.lanes[i] = if v < 0 then -v else v end
      i += 1_u64
    end
    out
  end
end

# === Vec8i32 (256-bit / 8x Int32) ===

pub struct Vec8i32
  lanes: FixedArray[Int32, 8]
end

impl Vec8i32
  pub def zero -> Vec8i32
    Vec8i32.new
  end

  pub def splat(v: Int32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      out.lanes[i] = v
      i += 1_u64
    end
    out
  end

  pub def from8(v0: Int32, v1: Int32, v2: Int32, v3: Int32, v4: Int32, v5: Int32, v6: Int32, v7: Int32) -> Vec8i32
    out = Vec8i32.new
    out.lanes[0] = v0
    out.lanes[1] = v1
    out.lanes[2] = v2
    out.lanes[3] = v3
    out.lanes[4] = v4
    out.lanes[5] = v5
    out.lanes[6] = v6
    out.lanes[7] = v7
    out
  end

  pub def get(i: Size) -> Int32
    idx = simd_lane_clamp(i, 8_u64)
    @lanes[idx]
  end

  pub def set!(i: Size, v: Int32)
    if simd_lane_valid?(i, 8_u64)
      @lanes[i] = v
    end
  end

  pub def add(other: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      out.lanes[i] = @lanes[i] + other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def sub(other: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      out.lanes[i] = @lanes[i] - other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def mul(other: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      out.lanes[i] = @lanes[i] * other.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def fma(b: Vec8i32, c: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      out.lanes[i] = @lanes[i] * b.lanes[i] + c.lanes[i]
      i += 1_u64
    end
    out
  end

  pub def min(other: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a <= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def max(other: Vec8i32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a >= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def dot(other: Vec8i32) -> Int64
    acc: Int64 = 0
    i: Size = 0_u64
    while i < 8_u64
      acc += @lanes[i].to_i64 * other.lanes[i].to_i64
      i += 1_u64
    end
    acc
  end

  pub def hsum -> Int64
    acc: Int64 = 0
    i: Size = 0_u64
    while i < 8_u64
      acc += @lanes[i].to_i64
      i += 1_u64
    end
    acc
  end

  pub def clamp(lo: Int32, hi: Int32) -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      v = @lanes[i]
      out.lanes[i] = if v < lo then lo elsif v > hi then hi else v end
      i += 1_u64
    end
    out
  end

  pub def abs -> Vec8i32
    out = Vec8i32.new
    i: Size = 0_u64
    while i < 8_u64
      v = @lanes[i]
      out.lanes[i] = if v < 0_i32 then 0_i32 - v else v end
      i += 1_u64
    end
    out
  end
end

# === Vec16u8 (128-bit / 16x UInt8) ===

pub struct Vec16u8
  lanes: FixedArray[UInt8, 16]
end

impl Vec16u8
  pub def zero -> Vec16u8
    Vec16u8.new
  end

  pub def splat(v: UInt8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = v
      i += 1_u64
    end
    out
  end

  pub def from_bytes(data: Bytes, offset: Size) -> Vec16u8
    out = Vec16u8.new
    n = data.size
    i: Size = 0_u64
    while i < 16_u64
      idx = offset + i
      if idx < n
        out.lanes[i] = data.byte_at(idx)
      end
      i += 1_u64
    end
    out
  end

  pub def get(i: Size) -> UInt8
    idx = simd_lane_clamp(i, 16_u64)
    @lanes[idx]
  end

  pub def set!(i: Size, v: UInt8)
    if simd_lane_valid?(i, 16_u64)
      @lanes[i] = v
    end
  end

  pub def add(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = (@lanes[i].to_u64 + other.lanes[i].to_u64).to_u8
      i += 1_u64
    end
    out
  end

  pub def sub(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = (@lanes[i].to_u64 - other.lanes[i].to_u64).to_u8
      i += 1_u64
    end
    out
  end

  pub def mul(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = (@lanes[i].to_u64 * other.lanes[i].to_u64).to_u8
      i += 1_u64
    end
    out
  end

  pub def fma(b: Vec16u8, c: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = (@lanes[i].to_u64 * b.lanes[i].to_u64 + c.lanes[i].to_u64).to_u8
      i += 1_u64
    end
    out
  end

  pub def saturating_add(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      s = @lanes[i].to_u64 + other.lanes[i].to_u64
      out.lanes[i] = if s > 255_u64 then 255_u8 else s.to_u8 end
      i += 1_u64
    end
    out
  end

  pub def saturating_sub(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a >= b then (a.to_u64 - b.to_u64).to_u8 else 0_u8 end
      i += 1_u64
    end
    out
  end

  pub def min(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a <= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def max(other: Vec16u8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      a = @lanes[i]
      b = other.lanes[i]
      out.lanes[i] = if a >= b then a else b end
      i += 1_u64
    end
    out
  end

  pub def dot(other: Vec16u8) -> UInt64
    acc: UInt64 = 0_u64
    i: Size = 0_u64
    while i < 16_u64
      acc += @lanes[i].to_u64 * other.lanes[i].to_u64
      i += 1_u64
    end
    acc
  end

  pub def hsum -> UInt64
    acc: UInt64 = 0_u64
    i: Size = 0_u64
    while i < 16_u64
      acc += @lanes[i].to_u64
      i += 1_u64
    end
    acc
  end

  pub def clamp(lo: UInt8, hi: UInt8) -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      v = @lanes[i]
      out.lanes[i] = if v < lo then lo elsif v > hi then hi else v end
      i += 1_u64
    end
    out
  end

  pub def abs -> Vec16u8
    out = Vec16u8.new
    i: Size = 0_u64
    while i < 16_u64
      out.lanes[i] = @lanes[i]
      i += 1_u64
    end
    out
  end

  pub def eq_mask(other: Vec16u8) -> UInt16
    mask: UInt64 = 0_u64
    i: Size = 0_u64
    while i < 16_u64
      if @lanes[i] == other.lanes[i]
        mask = mask | (1_u64 << i)
      end
      i += 1_u64
    end
    mask.to_u16
  end
end

# === Module-Prefixed SIMD Convenience Helpers ===

pub def simd_vec4f64_dot(a: Vec4f64, b: Vec4f64) -> Float64
  a.dot(b)
end

pub def simd_vec4i64_dot(a: Vec4i64, b: Vec4i64) -> Int64
  a.dot(b)
end

pub def simd_vec8i32_dot(a: Vec8i32, b: Vec8i32) -> Int64
  a.dot(b)
end

pub def simd_vec16u8_sad(a: Vec16u8, b: Vec16u8) -> UInt64
  acc: UInt64 = 0_u64
  i: Size = 0_u64
  while i < 16_u64
    va = a.lanes[i].to_u64
    vb = b.lanes[i].to_u64
    acc += if va >= vb then va - vb else vb - va end
    i += 1_u64
  end
  acc
end
