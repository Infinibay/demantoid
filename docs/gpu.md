# Vendor-Neutral GPU Compute, FP8/FP4 & ML Guide (`std.gpu` · `std.ml`)

Demantoid treats **GPU acceleration as a first-class, strictly vendor-neutral language feature**. A single `.dm` source file compiles natively through **LLVM 23** into device binaries for **NVIDIA (PTX)**, **AMD (AMDGCN)**, **Intel (SPIR-V / Level Zero)**, plus a **host CPU fallback** — with **zero compile-time vendor SDK dependencies** (`nvcc`, `hipcc`, or `icpx` are never required).

At runtime, `demantoid-rt` dynamically discovers the host GPU via `dlopen` (`libcuda.so.1`, `libamdhip64.so`, or `libze_loader.so.1`) and transparently executes the embedded kernel on hardware, falling back seamlessly to the compiled host CPU loop when no GPU is present (or when `DEMANTOID_GPU_BACKEND=cpu` is set for CI/testing).

---

## 1. Core Design Principles

1. **100% Vendor-Neutral Syntax**: User code never writes `cuda`, `rocm`, `hip`, `intel`, or `sycl`. Branching on hardware features uses **capability-based `dispatch gpu`** (e.g. `matrix_bf16`, `fp8`, `fp4`, `subgroup_shuffle`). Vendor names inside `dispatch gpu` are rejected at compile time.
2. **Zero Compile-Time GPU Toolkits**: LLVM 23 compiles each `gpu kernel def` directly to `nvptx64-nvidia-cuda` (PTX), `amdgcn-amd-amdhsa` (AMDGCN), and `spirv64-unknown-unknown` (SPIR-V) and embeds them in the native binary alongside a CPU fallback thunk.
3. **MVS + RAII Safety Without GC**:
   - Inside `gpu kernel def` / `gpu def`, `no_alloc` is **implicitly enforced** (host heap allocations are compile-time errors).
   - `GpuSlice[T]` is a second-class view (`(ptr, len)`); immutable `GpuSlice[T]` lowers to `readonly` and `mut GpuSlice[T]` lowers to `noalias` in LLVM GPU IR.
   - Host VRAM buffers (`GpuBufF32`, `GpuBufI32`) implement `impl Drop` (`def drop!`) for deterministic VRAM cleanup with zero leaks.
4. **Formally Verified GPU Memory Bounds (`dm verify`)**: Mark a kernel `verified gpu kernel def` and the native pure-Rust verifier proves `0 <= idx < slice.len` on every VRAM read and write before the binary is ever built — catching missing `return if i >= n` guards or off-by-one bugs with concrete counterexamples.
5. **Simple, Obvious High-Level API**: If you want an activation, normalization, matmul, or optimizer step, `std.ml` exposes it directly (`ml.swiglu`, `ml.gelu`, `ml.relu2`, `ml.matmul`, `ml.rms_norm`, `ml.softmax`, `ml.rope_apply!`, `ml.adamw_step!`).

---

## 2. Writing Custom GPU Kernels (`gpu kernel def`)

A launchable GPU entry point is declared with `gpu kernel def` (or `gpu def` returning `Unit`), optionally prefixed with `verified` and `pub`:

```ruby
import std.gpu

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
```

### Launching from Host Code

Pass `GpuBufF32` / `GpuBufI32` (or `GpuSlice[T]`) directly to `Gpu.launch` (auto-sizes 1D grid at 256 threads/block) or `Gpu.launch_grid(kernel, grid_x, block_x, ...)`:

```ruby
def main -> Int64
  a = [1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32]
  b = [10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32]

  d_a = GpuBufF32.from_array(a)
  d_b = GpuBufF32.from_array(b)
  d_out = GpuBufF32.zeros(4)

  Gpu.launch(vec_saxpy, 4, 2.0_f32, d_a, d_b, d_out, 4)
  res = d_out.to_array
  puts "res = [#{res[0]}, #{res[1]}, #{res[2]}, #{res[3]}]"
  0
end # d_a, d_b, d_out automatically free VRAM via impl Drop
```

### Built-In Device Intrinsics (`gpu.*`)

| Intrinsic | Type | Description |
| :--- | :--- | :--- |
| `gpu.id` / `gpu.global_id` / `gpu.global_id_x` | `Int64` | Global 1D thread index (`block_id.x * block_dim.x + thread_id.x`) |
| `gpu.global_id_y`, `gpu.global_id_z` | `Int64` | Global Y / Z thread coordinates |
| `gpu.block_id`, `gpu.block_id_x/y/z` | `Int64` | Workgroup / block coordinate |
| `gpu.thread_id`, `gpu.thread_id_x/y/z` | `Int64` | Local thread coordinate within workgroup |
| `gpu.block_dim`, `gpu.block_dim_x/y/z` | `Int64` | Workgroup / block dimensions |
| `gpu.grid_dim`, `gpu.grid_dim_x/y/z` | `Int64` | Grid dimensions (number of workgroups) |
| `gpu.subgroup_size`, `gpu.lane_id` | `Int64` | Hardware warp / wavefront / subgroup width and lane ID |
| `gpu.barrier!` | `Unit` | Workgroup synchronization barrier (`barrier0` / `s_barrier` / `OpControlBarrier`) |

### `fast_math do ... end` and Device Math Methods

Inside both GPU kernels and host code, `Float32` and `Float64` expose `.abs`, `.sqrt`, `.rsqrt`, `.exp`, `.ln`, `.log2`, `.sin`, `.cos`, `.tanh`, `.floor`, `.ceil`, `.round`, `.min(b)`, `.max(b)`, `.fma(b, c)`, and `.powf(e)`. Inside GPU kernels, `exp` and `tanh` lower to self-contained range-reduced IEEE-754 LLVM IR with **zero dependency on vendor `libdevice`/OCML bitcode**. Wrapping expressions in `fast_math do ... end` enables LLVM `fast` floating-point flags explicitly.

---

## 3. Capability-Based Dispatch (`dispatch gpu`)

Analogous to `dispatch cpu`, `dispatch gpu` selects code paths at runtime using a single cached hardware capability bitmask (`dm_gpu_capability_mask`) — **never vendor names**:

```ruby
tier = dispatch gpu
  when cap("matrix_fp4") then "FP4 Matrix Engine"
  when cap("matrix_fp8") then "FP8 Matrix Engine"
  when cap("matrix_bf16", "subgroup_shuffle") then "BF16 Matrix + Subgroup Engine"
  when cap("hardware_gpu") then "Portable Hardware GPU"
  else "Host CPU SIMD Fallback"
end
```

### Supported Capability Names

| Capability | Alias(es) | Meaning |
| :--- | :--- | :--- |
| `f16` | `fp16`, `float16` | Native 16-bit IEEE float compute |
| `bf16` | `bfloat16` | Native BFloat16 compute |
| `fp8` | `f8`, `f8e4m3`, `f8e5m2` | Native 8-bit float compute |
| `fp4` | `f4`, `f4e2m1` | Native 4-bit float compute |
| `f64` | `fp64`, `float64` | Native 64-bit double compute |
| `matrix_f16` | `matrix_fp16` | Hardware FP16 matrix/tensor cores |
| `matrix_bf16` | — | Hardware BF16 matrix/tensor cores |
| `matrix_fp8` | — | Hardware FP8 matrix/tensor cores |
| `matrix_fp4` | — | Hardware FP4 matrix/tensor cores |
| `subgroup_shuffle` | `subgroup`, `subgroup_reduce` | Warp / wavefront / subgroup shuffle & reduce |
| `async_copy` | — | Asynchronous global-to-shared memory copy |
| `graph_capture` | `graph` | Command graph capture & replay |
| `hardware_gpu` | `gpu` | Real hardware GPU active (false on CPU fallback) |
| `shared_mem` | `shared` | On-chip workgroup shared memory (Shared / LDS / SLM) |
| `atomics_f32` | `atomic_f32` | Hardware atomic `Float32` add |

---

## 4. Sub-Byte Floats: OCP FP8 & FP4 (`Float8E4M3`, `Float8E5M2`, `Float4E2M1`, `Float4x2`)

Alongside existing `Float16` (`_f16`) and `BFloat16` (`_bf16`), Demantoid provides first-class **OCP Microscaling FP8 and FP4 types** that work uniformly on every GPU and CPU (using hardware capabilities where available and exact bit-level codecs everywhere else):

| Type | Aliases | Literal Suffix | Size | Format & Range |
| :--- | :--- | :--- | ---: | :--- |
| `Float8E4M3` | `F8E4M3`, `FP8` | `_f8`, `_f8e4m3` | 1 byte | OCP E4M3FN (1s · 4e bias=7 · 3m), max ±448.0, NaN=`0x7F`/`0xFF` |
| `Float8E5M2` | `F8E5M2` | `_f8e5m2` | 1 byte | OCP E5M2 (1s · 5e bias=15 · 2m), max ±57344.0, IEEE Inf/NaN |
| `Float4E2M1` | `F4E2M1`, `FP4` | `_f4`, `_f4e2m1` | 1 byte (low 4b) | OCP MXFP4 E2M1: exact values `±{0, 0.5, 1, 1.5, 2, 3, 4, 6}` |
| `Float4x2` | `FP4x2` | `Float4x2.pack(lo, hi)` | 1 byte | Two packed `Float4E2M1` values (`.lo`, `.hi`, `.to_u8`) — 8× smaller than `Float32` |

```ruby
w8: Float8E4M3 = 1.5_f8
g8: Float8E5M2 = 2.5_f8e5m2
packed: Float4x2 = Float4x2.pack(1.5_f4, -4.0_f4)

puts "w8=#{w8}, g8=#{g8}, lo=#{packed.lo}, hi=#{packed.hi}"
sum_f32 = w8.to_f32 + packed.lo.to_f32
```

---

## 5. Formal Verification of GPU Kernels (`dm verify`)

In `verified gpu kernel def`, `demantoid-verify` injects symbolic domain axioms for GPU thread coordinates (`gpu.id >= 0`, `0 <= thread_id < block_dim`, `0 <= block_id < grid_dim`, `0 <= lane_id < subgroup_size`) and automatically generates a **`GpuBoundsSafe` (`0 <= idx < buf.len`)** proof obligation for every `GpuSlice` read and write.

- If `return if i >= n` is omitted or an index is off-by-one (`out[i + 1] = ...`), `dm verify` **rejects the program with a concrete counterexample** showing exact `gpu.id`, `n`, and `out.size`.
- Combine with `dm run --verified` or `dm build --verified` to make formal GPU bounds proofs a mandatory build gate.

---

## 6. Standard Library Reference: `std.gpu` and `std.ml`

### `std.gpu` (`import std.gpu`)
- **Device & Capability Queries**: `gpu.available?`, `gpu.device_count`, `gpu.device_name -> String`, `gpu.backend_name -> String`, `gpu.vram_bytes -> UInt64`, `gpu.subgroup_size -> Int64`, `gpu.capability_mask -> UInt64`, `gpu.has_capability?(cap: StrView) -> Bool`, `gpu.sync!`.
- **RAII Buffers**: `GpuBufF32` and `GpuBufI32` (`.zeros(n)`, `.from_array(arr)`, `.to_array`, `.zero!`, `.size`, `.byte_len`, automatic `impl Drop`).
- **Verified Grid Sizing**: `gpu.grid_1d_for_256(total_threads)` (formally proven `res >= 1 && res * 256 >= total_threads`), `gpu.grid_1d(total_threads, block_size)`.
- **FP8 / FP4 Helpers**: `to_fp8_e4m3`, `from_fp8_e4m3`, `to_fp8_e5m2`, `from_fp8_e5m2`, `to_fp4`, `from_fp4`, `pack_fp4x2`, `unpack_fp4x2_lo`, `unpack_fp4x2_hi`.

### `std.ml` (`import std.ml`)
All GPU-backed activations and compute kernels are formally verified (`27/27` theorems) and automatically execute on hardware GPU or CPU fallback:
- **Activations**: `ml.silu`, `ml.gelu`, `ml.relu`, `ml.relu2`, `ml.quick_gelu`, `ml.swiglu`, `ml.geglu`, `ml.softcap`.
- **LLM & Transformer Blocks**: `ml.matmul(a, b, m, n, k)`, `ml.rms_norm(x, weight, eps = 1e-5_f32)`, `ml.layer_norm(x, weight, bias, eps = 1e-5_f32)`, `ml.softmax(logits)`, `ml.rope_apply!(mut qk, pos, head_dim, theta = 10000.0_f32)`, `ml.argmax(logits)`, `ml.adamw_step!(mut param, grad, mut m_buf, mut v_buf, lr, ...)`, and verified `ml.gqa_kv_head(q_head, kv_heads, group_size)`.
- **Quantization**: `ml.quantize_fp8_e4m3`, `ml.dequantize_fp8_e4m3`, `ml.quantize_fp4x2`, `ml.dequantize_fp4x2`.

### Running & Testing Locally

```bash
# Verify GPU bounds and LLM kernels formally
dm verify std/gpu.dm
dm verify std/ml.dm
dm verify examples/gpu_llm_demo.dm

# Execute live on detected NVIDIA / AMD / Intel GPU
dm run --verified examples/gpu_llm_demo.dm

# Force host CPU fallback (ideal for CI without a physical GPU)
DEMANTOID_GPU_BACKEND=cpu dm run --verified examples/gpu_llm_demo.dm
```
