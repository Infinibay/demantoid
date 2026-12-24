# Demantoid Standard Library — Vendor-Neutral GPU Compute (`std.gpu`)
#
# Single portable API across NVIDIA (PTX / CUDA Driver), AMD (AMDGCN / ROCm),
# Intel (SPIR-V / Level Zero), and automatic host CPU SIMD fallback.
# Zero vendor names in user code; RAII Drop prevents VRAM leaks.

module StdGpu

import std.prelude

# ============================================================
# Verified Grid Sizing Kernel (Formally Verified)
# ============================================================

pub verified total def grid_1d_for_256(total_threads: Int64) -> res: Int64
  requires total_threads >= 0
  requires total_threads <= Int64::MAX - 256
  ensures  res >= 1
  ensures  res * 256 >= total_threads

  if total_threads == 0
    1
  else
    (total_threads + 255) / 256
  end
end

pub def grid_1d(total_threads: Int64, block_size: Int64) -> Int64
  bs = block_size > 0 ? block_size : 256
  if total_threads <= 0
    1
  else
    (total_threads + bs - 1) / bs
  end
end

# ============================================================
# Vendor-Neutral Device & Capability Queries
# ============================================================

pub def available? -> Bool = Gpu.available?
pub def device_count -> Int64 = Gpu.device_count
pub def device_name -> String = Gpu.device_name
pub def backend_name -> String = Gpu.backend_name
pub def vram_bytes -> UInt64 = Gpu.vram_bytes
pub def subgroup_size -> Int64 = Gpu.subgroup_size
pub def capability_mask -> UInt64 = Gpu.capability_mask
pub def has_capability?(cap: StrView) -> Bool = Gpu.has_capability?(cap)
pub def sync! = Gpu.sync!

# ============================================================
# RAII VRAM Buffers (Drop-safe, Passable Directly to Gpu.launch)
# ============================================================

pub struct GpuBufF32
  ptr: RawPtr
  len: Int64
end

impl Drop for GpuBufF32
  def drop!
    if !@ptr.null?
      Gpu.free!(@ptr)
    end
  end
end

impl GpuBufF32
  pub def zeros(n: Int64) -> GpuBufF32
    count = n > 0 ? n : 0
    p = Gpu.alloc_bytes(count * 4)
    GpuBufF32.new(ptr: p, len: count)
  end

  pub def from_array(data: Array[Float32]) -> GpuBufF32
    n = data.len.to_i64
    p = Gpu.alloc_bytes(n * 4)
    if n > 0
      Gpu.copy_h2d!(p, data.as_ptr, n * 4)
    end
    GpuBufF32.new(ptr: p, len: n)
  end

  pub def to_array -> Array[Float32]
    out: Array[Float32] = []
    i: Int64 = 0
    while i < @len
      out.push!(0.0_f32)
      i += 1
    end
    if @len > 0
      Gpu.copy_d2h!(out.as_mut_ptr, @ptr, @len * 4)
    end
    out
  end

  pub def zero!
    if @len > 0 && !@ptr.null?
      Gpu.memset_zero!(@ptr, @len * 4)
    end
  end

  pub def size -> Int64 = @len
  pub def byte_len -> Int64 = @len * 4
end

pub struct GpuBufI32
  ptr: RawPtr
  len: Int64
end

impl Drop for GpuBufI32
  def drop!
    if !@ptr.null?
      Gpu.free!(@ptr)
    end
  end
end

impl GpuBufI32
  pub def zeros(n: Int64) -> GpuBufI32
    count = n > 0 ? n : 0
    p = Gpu.alloc_bytes(count * 4)
    GpuBufI32.new(ptr: p, len: count)
  end

  pub def from_array(data: Array[Int32]) -> GpuBufI32
    n = data.len.to_i64
    p = Gpu.alloc_bytes(n * 4)
    if n > 0
      Gpu.copy_h2d!(p, data.as_ptr, n * 4)
    end
    GpuBufI32.new(ptr: p, len: n)
  end

  pub def to_array -> Array[Int32]
    out: Array[Int32] = []
    i: Int64 = 0
    while i < @len
      out.push!(0_i32)
      i += 1
    end
    if @len > 0
      Gpu.copy_d2h!(out.as_mut_ptr, @ptr, @len * 4)
    end
    out
  end

  pub def size -> Int64 = @len
end

# ============================================================
# OCP FP8 (E4M3FN, E5M2) & FP4 (E2M1 / FP4x2) Helpers
# ============================================================

pub def to_fp8_e4m3(x: Float32) -> Float8E4M3 = x.to_f8e4m3
pub def from_fp8_e4m3(x: Float8E4M3) -> Float32 = x.to_f32
pub def to_fp8_e5m2(x: Float32) -> Float8E5M2 = x.to_f8e5m2
pub def from_fp8_e5m2(x: Float8E5M2) -> Float32 = x.to_f32
pub def to_fp4(x: Float32) -> Float4E2M1 = x.to_f4
pub def from_fp4(x: Float4E2M1) -> Float32 = x.to_f32
pub def pack_fp4x2(lo: Float32, hi: Float32) -> Float4x2 = Float4x2.pack(lo.to_f4, hi.to_f4)
pub def unpack_fp4x2_lo(p: Float4x2) -> Float32 = p.lo.to_f32
pub def unpack_fp4x2_hi(p: Float4x2) -> Float32 = p.hi.to_f32
