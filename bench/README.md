# Demantoid vs Rust vs C Benchmark Suite

A collection of 27 industry-standard systems-language benchmarks implemented with identical algorithms, input sizes, and verified outputs in **C**, **Rust**, and **Demantoid**.

## Benchmarks Included

### Computer Language Benchmarks Game (CLBG)
| Benchmark | Workload | Primary Stress |
| :--- | :--- | :--- |
| `nbody` | 5-body solar system symplectic Euler (`5,000,000` steps) | Double-precision FP arithmetic, `sqrt`, struct arrays |
| `spectral_norm` | Eigenvalue power method (`N = 2000`, 10 iterations) | Dense FP nested loops, division, array access |
| `fannkuch` | Fannkuch-redux prefix reversals (`N = 10`) | Integer loops, small array indexing, branch prediction |
| `mandelbrot` | `4000 × 4000` Mandelbrot set (`max_iter = 50`) + checksum | FP escape-time loop, bit packing |
| `fasta` | `10,000,000` DNA bases via LCG PRNG + cumulative tables | PRNG, FP probability scan, FNV-1a hashing |
| `binary_trees` | Arena-backed binary trees up to depth `16` | Recursive tree construction, traversal, arena allocation |

### Kostya & Classic Systems Benchmarks
| Benchmark | Workload | Primary Stress |
| :--- | :--- | :--- |
| `sieve` | Sieve of Eratosthenes up to `10,000,000` (×5) | Byte-array memory bandwidth, strided writes |
| `matmul` | Dense `512 × 512` `Float64` matrix multiply (`i-k-j`) | Cache locality, FMA, LLVM auto-vectorization |
| `base64` | Base64 encode + decode of `3 MiB` buffer (×15) | Bit shifts/masks, table lookups, byte throughput |
| `brainfuck` | Brainfuck interpreter (~150M instructions) | Dispatch loop, jump table, byte-tape updates |
| `quicksort` | In-place Hoare Quicksort on `2,000,000` `Int64`s | Recursion, partitioning, branch prediction |
| `sha256` | Pure FIPS 180-4 SHA-256 over `32 MiB` | 32-bit rotations, bitwise ops, 64-round compression |

### Extended Systems, Language & Numeric Benchmarks
| Benchmark | Workload | Primary Stress |
| :--- | :--- | :--- |
| `raytrace_vec3` | `400 × 400` 3D ray-sphere tracer (8 spheres, 3 bounces) | `Vec3` struct methods, FP dot/reflect/sqrt, recursion |
| `ast_eval` | 7-variant payload enum AST evaluator (`5,000,000` evals) | Enum `match` jump table, arena indexing, recursion |
| `ackermann_fib` | `tak(24, 16, 8)` (×5) + `fib(38)` | Deep recursion, call/ret overhead, tail-call elim |
| `particle_soa_aos` | `100,000` 10-field `Particle` structs × `200` ticks | Struct-array traversal, mutating `impl` methods, FP |
| `state_machine` | Deterministic lexer/tokenizer FSM over `20 MiB` ASCII | Byte scanning, multi-state branching, FNV-1a hash |
| `str_search` | Boyer-Moore-Horspool substring search + word count (`10 MiB`) | Byte/string indexing, skip tables, ASCII scanning |
| `csv_parse` | In-memory parser for `500,000` synthetic CSV rows | Byte scanning, integer parsing, category accumulation |
| `hashmap_open` | Open-addressing hash table (`500k` insert, `2M` lookup, `250k` del) | Linear probing, hashing, tombstones, DRAM latency |
| `dijkstra` | Sparse directed graph shortest paths (`20k` nodes, `~120k` edges) | Binary min-heap (`Array[HeapEntry]`), CSR traversal |
| `mergesort` | Iterative bottom-up Mergesort on `2,000,000` `Int64`s | Auxiliary buffer merging, `cmov`/branch prediction |
| `crc32_bitops` | IEEE CRC32 + 64-bit bit-mixing over `32 MiB` | Table lookup, rotations, `popcnt`, load coalescing |
| `int128_math` | `10,000,000` iterations of 128-bit LCG + mul-add + shifts | `UInt128` arithmetic, BMI2 `mulx`, register allocation |
| `rle_lz_compress` | LZ77/LZ4-style hash-table compress + decompress (`8 MiB` ×4) | Hash-table match finding, byte copying, round-trip |
| `fft_radix2` | In-place Cooley-Tukey Radix-2 `Float64` FFT (`N = 65536`, ×10) | Bit-reversal, complex butterfly FMA, twiddle tables |
| `conv2d_blur` | `Float32` 5×5 Gaussian convolution on `1024 × 1024` (×5) | 2D stencil, `noalias` auto-vectorization, AVX2 FMA |

## Running the Suite

```bash
# Run all 27 benchmarks (3 timed runs + 1 warmup, median time)
./bench/run.sh

# Run specific benchmarks
./bench/run.sh nbody matmul sha256

# Customize compiler or run count
CC=gcc RUNS=5 ./bench/run.sh
```

Every run compiles C (`-O3`), Rust (`-C opt-level=3`), and Demantoid (`-O3`), verifies that all three binaries produce **byte-for-byte identical output**, and prints a comparison table with ratios and geometric mean.
