# Demantoid Vendor-Neutral GPU + LLM Demo
# Compiles a single `.dm` program to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and CPU fallback
# with zero vendor lock-in and formally verified GPU memory bounds!

module GpuLlmDemo

import std.gpu
import std.ml

verified gpu kernel def vec_saxpy(
  alpha: Float32,
  x: GpuSlice[Float32],
  y: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && y.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    out[i] = alpha * x[i] + y[i]
  end
end

def main -> Int64
  puts "=== Demantoid Vendor-Neutral GPU Runtime ==="
  puts "GPU available? #{gpu.available?} (devices=#{gpu.device_count})"
  puts "Device: #{gpu.device_name} | Backend: #{gpu.backend_name} | Subgroup: #{gpu.subgroup_size}"

  # Vendor-neutral capability dispatch (never mentions cuda/rocm/intel!)
  tier = dispatch gpu
    when cap("matrix_fp4") then "FP4 Matrix Engine"
    when cap("matrix_fp8") then "FP8 Matrix Engine"
    when cap("matrix_bf16", "subgroup_shuffle") then "BF16 Matrix + Subgroup Engine"
    when cap("hardware_gpu") then "Portable Hardware GPU"
    else "Host CPU SIMD Fallback"
  end
  puts "Active compute tier: #{tier}"

  # 1. Custom formally-verified GPU kernel launched on live hardware!
  a = [1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32]
  b = [10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32]
  d_a = GpuBufF32.from_array(a)
  d_b = GpuBufF32.from_array(b)
  d_out = GpuBufF32.zeros(4)
  Gpu.launch(vec_saxpy, 4, 2.0_f32, d_a, d_b, d_out, 4)
  res = d_out.to_array
  puts "GPU saxpy(2*a + b) = [#{res[0]}, #{res[1]}, #{res[2]}, #{res[3]}]"
  assert (res[0] - 12.0_f32).abs < 0.001_f32
  assert (res[3] - 48.0_f32).abs < 0.001_f32

  # 2. High-level LLM activations & MatMul on GPU ("si quieres X, tienes X")
  sw = ml.swiglu([1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32], [2.0_f32, 2.0_f32, 2.0_f32, 2.0_f32])
  r2 = ml.relu2([-2.0_f32, 0.0_f32, 3.0_f32, 4.0_f32])
  assert (r2[0] - 0.0_f32).abs < 0.001_f32
  assert (r2[2] - 9.0_f32).abs < 0.001_f32
  assert (r2[3] - 16.0_f32).abs < 0.001_f32
  puts "GPU swiglu[0]=#{sw[0]}, relu2=[#{r2[0]}, #{r2[1]}, #{r2[2]}, #{r2[3]}]"

  # 2x2 MatMul on GPU: [[1, 2], [3, 4]] @ [[5, 6], [7, 8]] = [[19, 22], [43, 50]]
  mm = ml.matmul([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32], [5.0_f32, 6.0_f32, 7.0_f32, 8.0_f32], 2, 2, 2)
  puts "GPU matmul = [#{mm[0]}, #{mm[1]}, #{mm[2]}, #{mm[3]}]"
  assert (mm[0] - 19.0_f32).abs < 0.001_f32
  assert (mm[1] - 22.0_f32).abs < 0.001_f32
  assert (mm[2] - 43.0_f32).abs < 0.001_f32
  assert (mm[3] - 50.0_f32).abs < 0.001_f32

  # 3. RMSNorm + Softmax + RoPE + FP8 / FP4x2 quantization
  normed = ml.rms_norm([3.0_f32, 4.0_f32], [1.0_f32, 1.0_f32])
  probs = ml.softmax([1.0_f32, 2.0_f32, 3.0_f32])
  assert ml.argmax(probs) == 2

  f8: Float8E4M3 = 1.5_f8
  f8_e5: Float8E5M2 = 2.5_f8e5m2
  p4: Float4x2 = Float4x2.pack(1.5_f4, -4.0_f4)
  puts "FP8 E4M3=#{f8}, FP8 E5M2=#{f8_e5}, FP4x2=(#{p4.lo}, #{p4.hi})"
  assert (f8.to_f32 - 1.5_f32).abs < 0.001_f32
  assert (f8_e5.to_f32 - 2.5_f32).abs < 0.001_f32
  assert (p4.lo.to_f32 - 1.5_f32).abs < 0.001_f32
  assert (p4.hi.to_f32 - (-4.0_f32)).abs < 0.001_f32

  puts "PASS: GPU LLM Demo verified and executed cleanly! (rms[0]=#{normed[0]}, argmax=#{ml.argmax(probs)})"
  0
end
