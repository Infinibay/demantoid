# High-Performance Demantoid, LLVM 23 Optimization, BCE, SIMD & Hardware

Demantoid combines an AST/mid-level optimizer (`demantoid-opt`) with an **LLVM 23** codegen pipeline (`demantoid-codegen-llvm`) and the **Demantoid Memory Engine (DME)** runtime. Knowing what the compiler proves and optimizes lets you write clean Ruby-style code that matches hand-tuned C.

---

## 1. Bounds-Check Elimination (BCE) & Pre-Loop Versioning Rules

Demantoid emits safe inline bounds-checked GEP instructions with branch weights (`2000:1`) and cold `dm_rt_array_oob_abort` traps — and then eliminates those bounds checks in hot loops using **AOT Pre-Loop Bounds-Check Versioning** (`loop_opt.rs`), **offset-aware `@llvm.assume`**, and **nested leaf BCE**.

### How to Write Zero-Overhead BCE-Friendly Loops
1. **Keep inner hot loop bodies concise (<= 40 statements)**:
   - Pre-loop versioning triggers on leaf loops whose body is `<= 40` statements and contains **no** inner `while`/`for`, `next`, `defer`, `trusted`, `dispatch cpu/gpu`, `saturating`/`fast_math` block, lambda, or block-taking call inside that leaf.
   - When you have nested loops (e.g., matrix multiply `i -> j -> k`), keep the **innermost leaf loop** clean so nested leaf BCE versions the inner loop once per outer iteration!
2. **Avoid mutating array length or passing the array to opaque calls inside the leaf**:
   - Calling `.len` / `.size` / `.empty?` on the array inside the loop is safe and keeps it versionable.
   - Calling mutating methods or passing the array as an opaque argument inside the read loop disqualifies that array from hoistable BCE.
3. **Pre-allocate with `Array[T].with_capacity(n)` before push loops**:
   - `Array[T].with_capacity(n)` emits `@llvm.assume(cap >= n)` and unlocks **pre-loop `push!` versioning** plus an inline `arr_push_fast` direct-store path (no `memcpy` for small POD structs!).
   - Zero-trip BCE skip avoids overhead when loops run 0 times.
4. **Use bitmask indexing (`tbl[i & 63]`) or `verified` `requires` bounds**:
   - Power-of-2 masks against a pre-sized table (`with_capacity(64)` + 64 pushes) eliminate 100% of bounds checks at `-O3`.
   - In `verified total def`, proven `requires n <= arr.len` emits **offset-aware `@llvm.assume`** so LLVM drops redundant checks even across helper boundaries.
5. **Inspect what LLVM actually did**:
   ```bash
   dm build -O3 --opt-report app.dm -o /tmp/app
   dm build -O3 --emit-llvm /tmp/app.ll --emit-asm /tmp/app.s app.dm -o /tmp/app
   ```

---

## 2. Proof-Guided LLVM 23 Optimizations

Compiling verified code with `dm build --verified -O3` feeds statically proved facts directly into LLVM without introducing UB:
- Verified `requires` & `where` refinements → `@llvm.assume(i1 ...)` and `range(iN lo, hi)` metadata.
- `verified total def` + purity analysis → `willreturn`, `nounwind`, `memory(none)` / `memory(read)`.
- MVS exclusive `mut` & immutable borrows → `noalias`, `nonnull`, `dereferenceable(N)`, `readonly`.
- `no_alloc` modules → `nofree`.
- Small POD structs & compact `PayloadEnum`s use direct register/load-store layout instead of heap boxing.

> **Security trade-off**: If a binary parses adversarial memory via FFI or you want defense-in-depth runtime contract assertions even on verified code, pass **`--retain-guards`** (`--no-assume`).

---

## 3. Memory, Allocation & Layout Performance

| Pattern | Cost | Best Practice |
| :--- | :--- | :--- |
| **`String` clone / <= 23B interpolation** | **O(1) COW / 0 heap SSO** | `String` <= 23B stays inline on the stack (0 alloc). Longer strings clone in O(1) via atomic ARC. Mutating a uniquely owned `mut s: String` mutates in-place (COW). Pre-size builders with `String.with_capacity(n)`. |
| **`StrView` & `Bytes`** | **0 heap (`Copy`, 16B)** | Accept `StrView` in read-only APIs (`String` and literals auto-coerce). `Map[String, V]` supports zero-alloc `StrView` lookups (`m[view]`, `view in m`). |
| **`Array[T]` assignment (`b = a`)** | **O(N) deep copy (NOT COW!)** | **Biggest silent perf trap!** Pass large arrays as `a: Array[T]` (immutable borrow), `mut a: Array[T]`, or `take a: Array[T]` (0-copy move). |
| **Niche Optionals** | **8 bytes (0 tag byte)** | `indirect Node?` and `Handle[T]?` fit in a single 64-bit register via null/gen=0 niche optimization. |
| **Phase-scoped scratch strings** | **O(1) bump + O(1) bulk free** | Use `region do \|arena\| arena.alloc_string(...) end` for parsers/request handlers generating many short-lived strings. |
| **Struct-of-Arrays (SoA) & Cache Alignment** | **High SIMD / cache throughput** | Use `#[repr(C, align(64))]` on hot concurrent counters/atomics to prevent false sharing; store hot numeric fields in contiguous `Array[Float64]` / `Array[Float32]` rather than arrays of fat structs. |
| **DME Allocator Profiles** | **Workload-tuned slabs** | Pass `--alloc-profile balanced\|low-footprint\|throughput\|realtime` (or env `DM_ALLOC_PROFILE=...`). |

---

## 4. Native SIMD, CPU Dispatch & Hardware Intrinsics

### Native SIMD (`Vec[T, N]` & Aliases)
Aliases: `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4`.
- Operators: `+`, `-`, `*`, `/`, `&`, `|`, `^`, `==`, `!=`, `<`, `<=`, `>`, `>=` (including scalar broadcast).
- Methods: `.splat`, `.from_array`/`.to_array`, `.load`/`.load_aligned`/`.store`/`.store_aligned`/`.stream_store`, `.shuffle` (`PSHUFB`/`TBL`), `.bitmask` (`PMOVMSKB`), `.fma`, `.sum`, `.dot`, `.dot_i8x16`, `.min`/`.max`, `.sat_add`/`.sat_sub`, `v[i]`.

### Hardware & Arithmetic Blocks
- **`saturating do ... end`**: Lowers integer & SIMD `+`/`-` directly to `@llvm.uadd.sat.*` / `@llvm.sadd.sat.*` / `@llvm.usub.sat.*` / `@llvm.ssub.sat.*`.
- **`fast_math do ... end`**: Scoped LLVM fast-math flags (`nnan`, `ninf`, `nsz`, `arcp`, `contract`, `reassoc`) — keep isolated to numerical kernels where IEEE NaN/Inf exactness is not required (prefer over global `--fast-math`).
- **Fast set-bit iteration**: `for bit in mask.ones ... end` compiles to a zero-alloc `TZCNT` + `BLSR` loop.
- **128-bit & bit-manipulation intrinsics**: `Int128`/`UInt128`, `a.widening_mul(b)`, `a.carrying_add(b, cin)`, `a.borrowing_sub(b, bin)`, `x128.div_rem_u64(d)`, `x.rotl(n)`/`rotr(n)`, `x.bit_reverse` (`RBIT`), BMI2 `x.pext(m)`/`pdep(m)`, `a.clmul(b)` (`PCLMULQDQ`/`PMULL`).
- **Cache & memory streaming (`std.core.mem`)**: `Mem.prefetch_read`, `Mem.prefetch_write`, `Mem.stream_store_u64`, `Mem.stream_store_u128` (`movnti`), `Mem.stream_copy!`, `Cpu.spin_hint`, `Cpu.cycles`.

### Runtime CPU Dispatch & Multiversioning
Use `dispatch cpu` or `#[multiversion(...)]` to emit portable binaries that automatically pick AVX2/FMA/NEON/SSE4.2 at runtime via `CPUID`/`AT_HWCAP` with `noinline` feature-isolated LLVM helpers:
```ruby
#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]
def dot_kernel(a: Array[Float32], b: Array[Float32]) -> Float32
  ...
end

dispatch cpu
when x86_64("avx2", "fma") then fast_avx2(data)
when aarch64("neon")       then fast_neon(data)
else                            scalar_fallback(data)
end
```

---

## 5. Vendor-Neutral GPU Compute & Quantized ML (`std.gpu`, `std.ml`)

A single `verified gpu kernel def` compiles via LLVM 23 directly to **NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and host CPU fallback** (`dlopen` driver HAL — zero `nvcc`/`hipcc`/`icpx` required):
- **Never branch on GPU vendor names**: Use capability-only `dispatch gpu when cap("matrix_bf16", "subgroup_shuffle") ... else ... end` (vendor checks trigger `G*` errors).
- **RAII VRAM buffers**: `GpuBufF32` / `GpuBufI32` (`.zeros`, `.from_array`, `.to_array`, `.zero!`).
- **OCP sub-byte floats**: `Float16` (`_f16`), `BFloat16` (`_bf16`), `Float8E4M3` (`_f8`/`_f8e4m3`), `Float8E5M2` (`_f8e5m2`), `Float4E2M1` (`_f4`), packed `Float4x2` (`Float4x2.pack(lo, hi)`, `.lo`, `.hi`).
- **CI testing without a GPU**: Set `DEMANTOID_GPU_BACKEND=cpu` to run GPU kernels deterministically on the host CPU fallback.

---

## 6. Benchmarking, PGO, LTO & Binary Size Tuning

### Benchmarking Across Optimization Tiers
```bash
dm bench bench.dm --levels O0,O1,O2,O3,Ofast --runs 5 --verified --cpu native
dm bench bench.dm --filter matmul --opt-report
```
Gate benchmark-only code with `#[cfg(bench)]` or `#[cfg(bench = "matmul")]`.

### Maximum Performance Build Recipe (PGO + Thin/Full LTO + Native CPU)
```bash
# Step 1: Build instrumented binary
dm build --verified -O3 --cpu native --pgo-gen src/main.dm -o bin/app_prof
# Step 2: Run representative workload to produce default.profraw, merge with llvm-profdata
./bin/app_prof && llvm-profdata merge -o app.profdata default.profraw
# Step 3: Rebuild with profile-guided optimization + LTO + runtime LTO
dm build --verified -O3 --cpu native --lto full --rt-lto --pgo-use app.profdata src/main.dm -o bin/app
```

### Auto-Parallelization & Binary Size
- **Auto-parallel loops**: `--auto-parallel --par-threshold 4096` (or disable via `--no-auto-parallel`).
- **Ultra-small binaries (down to ~4 KB)**: Demantoid uses **3-tier runtime linking** (`no_std` `demantoid-rt-core`) and smart dead-stripping. For minimal size (embedded/Wasm/CLI), build with `-Os` or `-Oz --lto full`.
