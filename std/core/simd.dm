# Demantoid Standard Library — Hardware-Accelerated Portable SIMD Vectors (Zero-Heap)
# 100% `no_alloc`: emits native LLVM vector IR (<4 x double>, <4 x float>, <4 x i32>, <16 x i8>)
# via `Simd.*` compiler intrinsics across x86_64 (SSE/AVX/FMA), ARM64 (NEON), and WASM SIMD.

module StdCoreSimd
no_alloc

# ============================================================
# Verified Lane & Vectorization Chunk Theorems (Formally Verified)
# ============================================================

pub verified total def lane_clamp(lane: UInt64, width: UInt64) -> res: UInt64
  requires width > 0
  ensures  res < width
  ensures  (lane < width ==> res == lane)
  ensures  (lane >= width ==> res == width - 1)

  if lane >= width
    width - 1
  else
    lane
  end
end

pub verified total def align4_down(len: UInt64) -> res: UInt64
  ensures res <= len && len - res < 4 && (res % 4) == 0

  len - (len % 4)
end

pub verified total def align16_down(len: UInt64) -> res: UInt64
  ensures res <= len && len - res < 16 && (res % 16) == 0

  len - (len % 16)
end

pub verified total def chunks4(len: UInt64) -> res: UInt64
  ensures res * 4 <= len && len - res * 4 < 4

  len / 4
end

pub verified total def chunks16(len: UInt64) -> res: UInt64
  ensures res * 16 <= len && len - res * 16 < 16

  len / 16
end

# ============================================================
# Vec4f64 (256-bit / <4 x double> via LLVM `Simd.*_f64x4`)
# ============================================================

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
    @lanes[lane_clamp(i, 4_u64)]
  end

  pub def set!(i: Size, v: Float64)
    if i < 4_u64
      @lanes[i] = v
    end
  end

  pub def add(other: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.add_f64x4(@lanes, other.lanes))
  end

  pub def sub(other: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.sub_f64x4(@lanes, other.lanes))
  end

  pub def mul(other: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.mul_f64x4(@lanes, other.lanes))
  end

  pub def fma(b: Vec4f64, c: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.fma_f64x4(@lanes, b.lanes, c.lanes))
  end

  pub def min(other: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.min_f64x4(@lanes, other.lanes))
  end

  pub def max(other: Vec4f64) -> Vec4f64
    Vec4f64.new(lanes: Simd.max_f64x4(@lanes, other.lanes))
  end

  pub def dot(other: Vec4f64) -> Float64
    Simd.dot_f64x4(@lanes, other.lanes)
  end

  pub def hsum -> Float64
    Simd.hsum_f64x4(@lanes)
  end

  pub def scale(s: Float64) -> Vec4f64
    sv = Vec4f64.splat(s)
    Vec4f64.new(lanes: Simd.mul_f64x4(@lanes, sv.lanes))
  end

  pub def clamp(lo: Float64, hi: Float64) -> Vec4f64
    vlo = Vec4f64.splat(lo)
    vhi = Vec4f64.splat(hi)
    clamped_lo = Simd.max_f64x4(@lanes, vlo.lanes)
    Vec4f64.new(lanes: Simd.min_f64x4(clamped_lo, vhi.lanes))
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
end

# ============================================================
# Vec4f32 (128-bit / <4 x float> via LLVM `Simd.*_f32x4`)
# ============================================================

pub struct Vec4f32
  lanes: FixedArray[Float32, 4]
end

impl Vec4f32
  pub def zero -> Vec4f32
    Vec4f32.new
  end

  pub def splat(v: Float32) -> Vec4f32
    out = Vec4f32.new
    out.lanes[0] = v
    out.lanes[1] = v
    out.lanes[2] = v
    out.lanes[3] = v
    out
  end

  pub def from4(a: Float32, b: Float32, c: Float32, d: Float32) -> Vec4f32
    out = Vec4f32.new
    out.lanes[0] = a
    out.lanes[1] = b
    out.lanes[2] = c
    out.lanes[3] = d
    out
  end

  pub def get(i: Size) -> Float32
    @lanes[lane_clamp(i, 4_u64)]
  end

  pub def set!(i: Size, v: Float32)
    if i < 4_u64
      @lanes[i] = v
    end
  end

  pub def add(other: Vec4f32) -> Vec4f32
    Vec4f32.new(lanes: Simd.add_f32x4(@lanes, other.lanes))
  end

  pub def sub(other: Vec4f32) -> Vec4f32
    Vec4f32.new(lanes: Simd.sub_f32x4(@lanes, other.lanes))
  end

  pub def mul(other: Vec4f32) -> Vec4f32
    Vec4f32.new(lanes: Simd.mul_f32x4(@lanes, other.lanes))
  end

  pub def fma(b: Vec4f32, c: Vec4f32) -> Vec4f32
    Vec4f32.new(lanes: Simd.fma_f32x4(@lanes, b.lanes, c.lanes))
  end

  pub def dot(other: Vec4f32) -> Float32
    Simd.dot_f32x4(@lanes, other.lanes)
  end

  pub def hsum -> Float32
    Simd.hsum_f32x4(@lanes)
  end

  pub def scale(s: Float32) -> Vec4f32
    sv = Vec4f32.splat(s)
    Vec4f32.new(lanes: Simd.mul_f32x4(@lanes, sv.lanes))
  end
end

# ============================================================
# Vec4i32 (128-bit / <4 x i32> via LLVM `Simd.*_i32x4`)
# ============================================================

pub struct Vec4i32
  lanes: FixedArray[Int32, 4]
end

impl Vec4i32
  pub def zero -> Vec4i32
    Vec4i32.new
  end

  pub def splat(v: Int32) -> Vec4i32
    out = Vec4i32.new
    out.lanes[0] = v
    out.lanes[1] = v
    out.lanes[2] = v
    out.lanes[3] = v
    out
  end

  pub def from4(a: Int32, b: Int32, c: Int32, d: Int32) -> Vec4i32
    out = Vec4i32.new
    out.lanes[0] = a
    out.lanes[1] = b
    out.lanes[2] = c
    out.lanes[3] = d
    out
  end

  pub def get(i: Size) -> Int32
    @lanes[lane_clamp(i, 4_u64)]
  end

  pub def set!(i: Size, v: Int32)
    if i < 4_u64
      @lanes[i] = v
    end
  end

  pub def add(other: Vec4i32) -> Vec4i32
    Vec4i32.new(lanes: Simd.add_i32x4(@lanes, other.lanes))
  end

  pub def sub(other: Vec4i32) -> Vec4i32
    Vec4i32.new(lanes: Simd.sub_i32x4(@lanes, other.lanes))
  end

  pub def mul(other: Vec4i32) -> Vec4i32
    Vec4i32.new(lanes: Simd.mul_i32x4(@lanes, other.lanes))
  end

  pub def hsum -> Int32
    Simd.hsum_i32x4(@lanes)
  end

  pub def dot(other: Vec4i32) -> Int32
    prod = Simd.mul_i32x4(@lanes, other.lanes)
    Simd.hsum_i32x4(prod)
  end
end

# ============================================================
# Vec16u8 (128-bit / <16 x i8> via LLVM `Simd.*_u8x16`)
# ============================================================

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
    @lanes[lane_clamp(i, 16_u64)]
  end

  pub def set!(i: Size, v: UInt8)
    if i < 16_u64
      @lanes[i] = v
    end
  end

  pub def add(other: Vec16u8) -> Vec16u8
    Vec16u8.new(lanes: Simd.add_u8x16(@lanes, other.lanes))
  end

  pub def xor(other: Vec16u8) -> Vec16u8
    Vec16u8.new(lanes: Simd.xor_u8x16(@lanes, other.lanes))
  end

  pub def min(other: Vec16u8) -> Vec16u8
    Vec16u8.new(lanes: Simd.min_u8x16(@lanes, other.lanes))
  end

  pub def max(other: Vec16u8) -> Vec16u8
    Vec16u8.new(lanes: Simd.max_u8x16(@lanes, other.lanes))
  end

  pub def clamp(lo: UInt8, hi: UInt8) -> Vec16u8
    vlo = Vec16u8.splat(lo)
    vhi = Vec16u8.splat(hi)
    clamped_lo = Simd.max_u8x16(@lanes, vlo.lanes)
    Vec16u8.new(lanes: Simd.min_u8x16(clamped_lo, vhi.lanes))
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

  pub def hsum -> UInt64
    acc: UInt64 = 0_u64
    i: Size = 0_u64
    while i < 16_u64
      acc += @lanes[i].to_u64
      i += 1_u64
    end
    acc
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

  pub def sad(other: Vec16u8) -> UInt64
    acc: UInt64 = 0_u64
    i: Size = 0_u64
    while i < 16_u64
      va = @lanes[i].to_u64
      vb = other.lanes[i].to_u64
      acc += if va >= vb then va - vb else vb - va end
      i += 1_u64
    end
    acc
  end
end
