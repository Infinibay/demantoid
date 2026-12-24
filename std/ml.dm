# Demantoid Standard Library — ML & LLM Building Blocks (`std.ml`)
#
# Direct, obvious, vendor-neutral API ("if you want X, call X"):
# GPU-accelerated across NVIDIA, AMD, Intel, and automatic CPU fallback.

module StdMl

import std.gpu

# ============================================================
# Formally Verified LLM Indexing Helpers
# ============================================================

pub verified total def gqa_kv_head(q_head: Int64, kv_heads: Int64, group_size: Int64) -> res: Int64
  requires kv_heads > 0
  requires group_size == 1 || group_size == 2 || group_size == 4 || group_size == 8
  requires q_head >= 0 && q_head < kv_heads * group_size
  ensures  res >= 0 && res < kv_heads

  q_head / group_size
end

# ============================================================
# Verified Vendor-Neutral GPU Kernels (PTX + AMDGCN + SPIR-V + CPU)
# ============================================================

pub verified gpu kernel def silu_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    v = x[i]
    out[i] = v / (1.0_f32 + (-v).exp)
  end
end

pub verified gpu kernel def gelu_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    v = x[i]
    inner = 0.7978845608_f32 * (v + 0.044715_f32 * v * v * v)
    out[i] = 0.5_f32 * v * (1.0_f32 + inner.tanh)
  end
end

pub verified gpu kernel def relu_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  v = x[i]
  out[i] = v > 0.0_f32 ? v : 0.0_f32
end

pub verified gpu kernel def relu2_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  v = x[i]
  r = v > 0.0_f32 ? v : 0.0_f32
  out[i] = r * r
end

pub verified gpu kernel def quick_gelu_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    v = x[i]
    out[i] = v / (1.0_f32 + (-1.702_f32 * v).exp)
  end
end

pub verified gpu kernel def swiglu_kernel(
  gate: GpuSlice[Float32],
  up: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && gate.len == n && up.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    g = gate[i]
    s = g / (1.0_f32 + (-g).exp)
    out[i] = s * up[i]
  end
end

pub verified gpu kernel def geglu_kernel(
  gate: GpuSlice[Float32],
  up: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && gate.len == n && up.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    g = gate[i]
    inner = 0.7978845608_f32 * (g + 0.044715_f32 * g * g * g)
    act = 0.5_f32 * g * (1.0_f32 + inner.tanh)
    out[i] = act * up[i]
  end
end

pub verified gpu kernel def softcap_kernel(
  x: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  cap: Float32,
  n: Int64
)
  requires n >= 0 && x.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    out[i] = cap * (x[i] / cap).tanh
  end
end

pub gpu kernel def matmul_f32_kernel(
  a: GpuSlice[Float32],
  b: GpuSlice[Float32],
  mut c: GpuSlice[Float32],
  m: Int64,
  n: Int64,
  k: Int64
)
  idx = gpu.id
  total = m * n
  return if idx >= total
  row = idx / n
  col = idx % n
  acc: Float32 = 0.0_f32
  fast_math do
    for kk in 0...k
      acc = a[row * k + kk].fma(b[kk * n + col], acc)
    end
  end
  c[idx] = acc
end

pub verified gpu kernel def adamw_kernel(
  mut param: GpuSlice[Float32],
  grad: GpuSlice[Float32],
  mut m_buf: GpuSlice[Float32],
  mut v_buf: GpuSlice[Float32],
  lr: Float32,
  beta1: Float32,
  beta2: Float32,
  wd: Float32,
  eps: Float32,
  bc1: Float32,
  bc2: Float32,
  n: Int64
)
  requires n >= 0 && param.len == n && grad.len == n && m_buf.len == n && v_buf.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    g = grad[i]
    m_new = beta1 * m_buf[i] + (1.0_f32 - beta1) * g
    v_new = beta2 * v_buf[i] + (1.0_f32 - beta2) * g * g
    m_buf[i] = m_new
    v_buf[i] = v_new
    p = param[i] * (1.0_f32 - lr * wd)
    step = (m_new / bc1) / ((v_new / bc2).sqrt + eps)
    param[i] = p - lr * step
  end
end

# ============================================================
# High-Level Obvious Activations API (Runs on GPU Automatically)
# ============================================================

pub def silu(xs: Array[Float32]) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(silu_kernel, n, d_x, d_out, n)
  d_out.to_array
end

pub def gelu(xs: Array[Float32]) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(gelu_kernel, n, d_x, d_out, n)
  d_out.to_array
end

pub def relu(xs: Array[Float32]) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(relu_kernel, n, d_x, d_out, n)
  d_out.to_array
end

pub def relu2(xs: Array[Float32]) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(relu2_kernel, n, d_x, d_out, n)
  d_out.to_array
end

pub def quick_gelu(xs: Array[Float32]) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(quick_gelu_kernel, n, d_x, d_out, n)
  d_out.to_array
end

pub def swiglu(gate: Array[Float32], up: Array[Float32]) -> Array[Float32]
  n = gate.len.to_i64
  d_g = GpuBufF32.from_array(gate)
  d_u = GpuBufF32.from_array(up)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(swiglu_kernel, n, d_g, d_u, d_out, n)
  d_out.to_array
end

pub def geglu(gate: Array[Float32], up: Array[Float32]) -> Array[Float32]
  n = gate.len.to_i64
  d_g = GpuBufF32.from_array(gate)
  d_u = GpuBufF32.from_array(up)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(geglu_kernel, n, d_g, d_u, d_out, n)
  d_out.to_array
end

pub def softcap(xs: Array[Float32], cap: Float32) -> Array[Float32]
  n = xs.len.to_i64
  d_x = GpuBufF32.from_array(xs)
  d_out = GpuBufF32.zeros(n)
  Gpu.launch(softcap_kernel, n, d_x, d_out, cap, n)
  d_out.to_array
end

# ============================================================
# Core LLM Blocks: MatMul, RMSNorm, LayerNorm, Softmax, RoPE, AdamW
# ============================================================

pub def matmul(a: Array[Float32], b: Array[Float32], m: Int64, n: Int64, k: Int64) -> Array[Float32]
  total = m * n
  d_a = GpuBufF32.from_array(a)
  d_b = GpuBufF32.from_array(b)
  d_c = GpuBufF32.zeros(total)
  Gpu.launch(matmul_f32_kernel, total, d_a, d_b, d_c, m, n, k)
  d_c.to_array
end

pub def rms_norm(x: Array[Float32], weight: Array[Float32], eps: Float32 = 1e-5_f32) -> Array[Float32]
  n = x.len.to_i64
  sum_sq: Float32 = 0.0_f32
  for i in 0...n
    v = x[i]
    sum_sq += v * v
  end
  inv_rms = (sum_sq / n.to_f32 + eps).rsqrt
  out: Array[Float32] = []
  for i in 0...n
    out.push!(x[i] * inv_rms * weight[i])
  end
  out
end

pub def layer_norm(
  x: Array[Float32],
  weight: Array[Float32],
  bias: Array[Float32],
  eps: Float32 = 1e-5_f32
) -> Array[Float32]
  n = x.len.to_i64
  sum: Float32 = 0.0_f32
  for i in 0...n
    sum += x[i]
  end
  mean = sum / n.to_f32
  var_sum: Float32 = 0.0_f32
  for i in 0...n
    d = x[i] - mean
    var_sum += d * d
  end
  inv_std = (var_sum / n.to_f32 + eps).rsqrt
  out: Array[Float32] = []
  for i in 0...n
    out.push!((x[i] - mean) * inv_std * weight[i] + bias[i])
  end
  out
end

pub def softmax(logits: Array[Float32]) -> Array[Float32]
  n = logits.len.to_i64
  max_v = logits[0]
  for i in 1...n
    max_v = max_v.max(logits[i])
  end
  exps: Array[Float32] = []
  total: Float32 = 0.0_f32
  for i in 0...n
    e = (logits[i] - max_v).exp
    exps.push!(e)
    total += e
  end
  out: Array[Float32] = []
  for i in 0...n
    out.push!(exps[i] / total)
  end
  out
end

pub def rope_apply!(mut qk: Array[Float32], pos: Int64, head_dim: Int64, theta: Float32 = 10000.0_f32)
  half = head_dim / 2
  p = pos.to_f32
  for i in 0...half
    exp_arg = (2 * i).to_f32 / head_dim.to_f32
    freq = 1.0_f32 / theta.powf(exp_arg)
    angle = p * freq
    c = angle.cos
    s = angle.sin
    x0 = qk[i]
    x1 = qk[i + half]
    qk[i] = x0 * c - x1 * s
    qk[i + half] = x0 * s + x1 * c
  end
end

pub def argmax(logits: Array[Float32]) -> Int64
  n = logits.len.to_i64
  best_idx: Int64 = 0
  best_val = logits[0]
  for i in 1...n
    if logits[i] > best_val
      best_val = logits[i]
      best_idx = i
    end
  end
  best_idx
end

pub def adamw_step!(
  mut param: GpuBufF32,
  grad: GpuBufF32,
  mut m_buf: GpuBufF32,
  mut v_buf: GpuBufF32,
  lr: Float32,
  beta1: Float32 = 0.9_f32,
  beta2: Float32 = 0.999_f32,
  wd: Float32 = 0.01_f32,
  eps: Float32 = 1e-8_f32,
  step: Int64 = 1
)
  n = param.len
  bc1 = 1.0_f32 - beta1.powf(step.to_f32)
  bc2 = 1.0_f32 - beta2.powf(step.to_f32)
  Gpu.launch(adamw_kernel, n, param, grad, m_buf, v_buf, lr, beta1, beta2, wd, eps, bc1, bc2, n)
end

# ============================================================
# FP8 (E4M3) & Packed FP4 (FP4x2) Quantization Utilities
# ============================================================

pub def quantize_fp8_e4m3(xs: Array[Float32]) -> Array[Float8E4M3]
  out: Array[Float8E4M3] = []
  for i in 0...xs.len.to_i64
    out.push!(xs[i].to_f8e4m3)
  end
  out
end

pub def dequantize_fp8_e4m3(xs: Array[Float8E4M3]) -> Array[Float32]
  out: Array[Float32] = []
  for i in 0...xs.len.to_i64
    out.push!(xs[i].to_f32)
  end
  out
end

pub def quantize_fp4x2(xs: Array[Float32]) -> Array[Float4x2]
  n = xs.len.to_i64
  out: Array[Float4x2] = []
  i: Int64 = 0
  while i < n
    lo = xs[i].to_f4
    hi = (i + 1 < n) ? xs[i + 1].to_f4 : 0.0_f4
    out.push!(Float4x2.pack(lo, hi))
    i += 2
  end
  out
end

pub def dequantize_fp4x2(xs: Array[Float4x2], count: Int64) -> Array[Float32]
  out: Array[Float32] = []
  emitted: Int64 = 0
  for i in 0...xs.len.to_i64
    p = xs[i]
    if emitted < count
      out.push!(p.lo.to_f32)
      emitted += 1
    end
    if emitted < count
      out.push!(p.hi.to_f32)
      emitted += 1
    end
  end
  out
end
