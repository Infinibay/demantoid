---
name: demantoid-dev
description: >-
  Develop, verify, debug, and build programs in the Demantoid language (.dm).
  Use when writing Demantoid syntax (Ruby + TypeScript ergonomics, Enumerable[T],
  lazy iterators, for-in, extend units, Int128/UInt128, Float16/BFloat16, native
  Vec[T, N] SIMD, dispatch cpu, #[multiversion], saturating do, #[repr(C, align(N))],
  #[cfg]), using any of the 65 hierarchical std/ modules, proving verified total
  def contracts with the native pure-Rust verifier, wrapping C libraries with
  extern_spec and std.ffi, building no_alloc/MVS/task_scope code, or running dm
  CLI commands.
---

# Demantoid Development Guide

Demantoid is a native LLVM-compiled systems & application language (**x86, x86-64, ARM32, ARM64, RISC-V 64, Wasm32**) combining Ruby + TypeScript ergonomics, Mutable Value Semantics (MVS) without GC or `<'a>` lifetimes, `Enumerable[T]` zero-GC iterators, first-class C FFI, and a **native pure-Rust formal contract verifier** (zero external dependencies).

For exhaustive API signatures and copy-paste patterns, load the progressive-disclosure references only when needed:
- **Standard library reference (`std/`)**: [references/stdlib.md](./references/stdlib.md)
- **Native verifier proof recipes & C FFI wrapper guide**: [references/verification-and-ffi.md](./references/verification-and-ffi.md)

---

## 0. Zero-Error Coding & Documentation Lookup Protocol

Follow this strict order whenever writing, editing, or debugging `.dm` programs so every file compiles cleanly with exact Demantoid types and idioms:

1. **Use exact Demantoid types (never invent syntax from Ruby/Rust/TS)**:
   - **Strings**: 2 core types only — `String` (owned, storable in `struct`s, mutable under `mut` via COW+SSO: `String.new`, `String.with_capacity`, `<<`, `push!`, `push_byte!`, `clear!`, `reserve!`, `truncate!`) and `StrView` (2nd-class `Copy` view, stack/params/`view struct` ONLY, never in regular `struct`s). Never use removed `StringBuf`/`.freeze` or bare `Str`. For C FFI, use `std.os.ffi`'s `ffi.CStr` via `String.as_cstr` only (convert `StrView` with `.to_string.as_cstr`).
   - **String metrics & search**: `.byte_len`/`.len`/`.size` return `Int64`; `s[i]` returns `UInt8`; `s[a...b]`/`.slice_bytes(a, b)` return `StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char` return `Option[Int64]`.
   - **Ranges & operators**: `a..b` / `a..=b` are **inclusive** `[a, b]`; `a...b` is **exclusive** `[a, b)`. Error propagation uses prefix `try` (never postfix `?`, which is strictly for boolean predicates like `empty?`). No unary `~` (use XOR masks).
2. **3-Tier Documentation Lookup Fallback** (never guess an API or signature):
   - **Tier 1 — Skill references**: Read [references/stdlib.md](./references/stdlib.md) or [references/verification-and-ffi.md](./references/verification-and-ffi.md).
   - **Tier 2 — Current workspace documentation**: If a detail is missing, inspect local docs and source files in the current directory (`docs/spec.md`, `docs/gpu.md`, `docs/stdlib_design.md`, `README.md`, `std/<domain>/<module>.dm`, `examples/`, `programs/`).
   - **Tier 3 — Official online docs & repository**: If local docs are absent (e.g. working in an external Demantoid project) or incomplete, consult the official interactive documentation site at **`https://infinibay.github.io/demantoid/`** (EN/ES guide & stdlib reference) or the official repository at **`https://github.com/Infinibay/demantoid`** (`docs/spec.md`, `docs/gpu.md`, `std/`).
3. **Mandatory compiler verification**: Always run `dm check <file.dm>` (plus `dm verify <file.dm>` when contracts/invariants exist, and `dm test` or `dm run` when executable) and fix every diagnostic before finishing.

---

## 1. Core Language Syntax & Semantics

### Ruby-Style Ergonomics & Sugar
- Functions & short forms: `def name(x: Int64) -> Int64 ... end` or `def double(x: Int64) -> Int64 = x * 2`.
- Predicates end with `?` (`empty?`, `valid?`, `has?`); in-place mutators end with `!` (`push!`, `close!`, `sort!`).
- Instance fields inside `impl` / `invariant`: `@field` (implicit `self`).
- String interpolation & raw strings:
  - Interpolated: `"user=#{name}, total=#{a + b}"` (escapes: `\n`, `\r`, `\t`, `\\`, `\"`, `\#`, `\0`, `\xNN`).
  - Raw strings (no escape processing, no interpolation): `r"a\nb#{x}"`, `r#"say "hi""#`.
- Inline zero-GC blocks & scoped lambdas (non-escaping, support `break`/`next`/`return`/`try` and read-only captures of outer locals on the stack with zero heap allocation):
  - `items.filter(|x| x > threshold)`, `items.select { |x| x > 0 }`, `10.times do |i| ... end`, implicit `it` parameter (`nums.map { it * 2 }`), and symbol-to-proc (`words.map(&:size)`).
- Control flow & branching sugar:
  - Ternary: `a < b ? a : b`
  - Chained comparisons: `0 <= x <= 8`, `1 <= m <= 12`
  - `case` / `match` with multi-patterns (`when 4, 6, 9, 11`), range patterns (`when 0..9`, `when 10..=19`, `when 20...30`), negative literals (`when -1`), and wildcard (`when _`).
  - Membership operators: `x in 0..9`, `m in (4, 6, 9, 11)`, `20 in arr`, `"bar" in "foobar"`, `x not in 0..9`, `x !in ...`.
  - Suffix `if` / `unless` on general statements and early returns: `return 0 if n == 0`, `next unless valid?`, `count += 1 if ready`.
  - Lazy coalescing assignment: `opt ??= compute_default`.
  - Multi-line fallback block: `val = opt or do ... end`.
  - Pipeline operator: `5 |> double_it |> add_ten`.
- Struct, collection & assignment ergonomics:
  - Parallel multi-assignment & swap: `a, b = b, a`, `arr[i], arr[j] = arr[j], arr[i]`, `f0, f1 = f1, f0 + f1`.
  - Functional struct update: `cfg with { port: 443, tls: true }` (clones non-updated owned fields safely).
  - Named argument & field punning shorthand: `User.new(id:, name:)`, `cfg with { port:, tls: true }`.
  - Map literals & indexing: `m = { "a" => 10, "b" => 20 }`, `m["a"]`, `m["c"] = 30`, `"a" in m` (heterogeneous `Map[String, V]` lookup accepts `StrView` keys directly: `m[key_view]`, `m.get(key_view)`, `key_view in m`).
  - `for ... in` loops over ranges (`for i in 1..10`, `for i in 0...n`), arrays, strings, `Iterator[T]`, and `Enumerable[T]` (including tuple destructuring `for (k, v) in map`).
  - **Ruby-style range inclusivity** (applies everywhere — `for`, `in`, `forall`, slicing): `a..b` and `a..=b` are **inclusive** (`[a, b]`); `a...b` is **exclusive / half-open** (`[a, b)`). Always use `0...i` (not `0..i`) for half-open loop/quantifier invariants and slices.
- Numeric literals & bidirectional inference: unsuffixed integer and float literals (`0`, `10`, `100`, `3.14`) adopt the expected numeric type in typed bindings, comparisons, arithmetic, and arguments (`energy: UInt64 = 100; while energy > 0; energy -= 10` requires no `_u64` suffix). Explicit suffixes remain available when disambiguating: `10_000`, `0xFF_u8`, `0b1010_u64`, `42_i32`, `100_i128`, `0x1_0000_0000_0000_0000_u128`, `1.5_f16`, `2.0_bf16`.
- **Parenthesized & bare tuple destructuring**: both `lo, hi = a.widening_mul(b)` and `(lo, hi) = a.widening_mul(b)` work uniformly.
- **No unary bitwise NOT `~`**: use XOR masks (`x ^ 0xFFFFFFFF_u32`, `x ^ 255_u8`, `x ^ 0xFFFFFFFFFFFFFFFF_u64`). Binary `&`, `|`, `^`, `<<`, `>>` work on all integer widths (8..128 bits).

### x86_64 & ARM64 Complex Types, SIMD, CPU Dispatch & Hardware Intrinsics
- **128-bit integers & double-width ops**: `Int128` (`_i128`) and `UInt128` (`_u128`) with `MIN`/`MAX`, `#{x}` interpolation, `dm verify` support, plus `(lo, hi) = a.widening_mul(b)`, `(sum, carry) = a.carrying_add(b, cin)`, `(diff, borrow) = a.borrowing_sub(b, bin)`, and `(q, r) = x128.div_rem_u64(d)`.
- **Half-precision & OCP sub-byte floats**: `Float16` (`_f16`, LLVM `half`), `BFloat16` (`_bf16`, LLVM `bfloat`), `Float8E4M3` (`_f8`/`_f8e4m3`), `Float8E5M2` (`_f8e5m2`), `Float4E2M1` (`_f4`), and packed `Float4x2` (`Float4x2.pack(lo, hi)`, `.lo`, `.hi`) with full arithmetic and `.to_f32`/`.to_f64`/`.to_f8e4m3`/`.to_f8e5m2`/`.to_f4` conversions.
- **First-class vendor-neutral GPU compute (`docs/gpu.md`)**: `verified gpu kernel def` / `gpu def` (implicit `no_alloc`), `GpuSlice[T]` (2nd-class view), `gpu.*` device coordinates & `gpu.barrier!`, `fast_math do ... end`, capability-only `dispatch gpu when cap("matrix_bf16", "subgroup_shuffle") ... else ... end` (never vendor names), `Gpu.launch(kernel, n, ...)`, and LLVM 23 multi-target codegen (NVIDIA PTX + AMD AMDGCN + Intel SPIR-V + host CPU fallback via `dlopen`, zero `nvcc`/`hipcc`/`icpx`). Set `DEMANTOID_GPU_BACKEND=cpu` to force CPU fallback in CI.
- **Native SIMD (`Vec[T, N]` & aliases)**: `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4` with operators (`+ - * / & | ^ == != < <= > >=` + scalar broadcast), `.splat`, `.from_array`/`.to_array`, `.load`/`.load_aligned`/`.store`/`.store_aligned`/`.stream_store`, `.shuffle` (`PSHUFB`/`TBL`), `.bitmask` (`PMOVMSKB`), `.fma`, `.sum`, `.dot`, `.dot_i8x16`, `.min`/`.max`, `.sat_add`/`.sat_sub`, and `v[i]`.
- **Saturating arithmetic block**: `saturating do ... end` compiles `+`/`-` on integer scalars & SIMD vectors to `@llvm.uadd.sat.*`/`@llvm.sadd.sat.*`/`@llvm.usub.sat.*`/`@llvm.ssub.sat.*`.
- **Fast set-bit iteration**: `for bit in mask.ones ... end` lowers to a zero-alloc `TZCNT` + `BLSR` loop.
- **Dynamic CPU dispatch & multiversioning**: `dispatch cpu when x86_64("avx2", "fma") ... when aarch64("neon") ... else ... end`, `#[target_feature("...")]`, and `#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]` (runtime `CPUID`/`AT_HWCAP` detection + `noinline` feature-isolated LLVM helpers).
- **Explicit alignment & conditional compilation**: `#[repr(C, align(N))]`, `#[align(N)]`, `Mem.align_of[T]()` / `Mem.size_of[T]()`, and `#[cfg(target_os = "...")]` / `#[cfg(target_arch = "...")]` / `#[cfg(test)]` / `all(...)` / `any(...)` / `not(...)`.
- **Hardware intrinsics**: `x.rotl(n)`/`x.rotr(n)`, `x.bit_reverse` (`RBIT`), `x.pext(m)`/`x.pdep(m)` (BMI2), `a.clmul(b)` (`PCLMULQDQ`/`PMULL`), `Atomic.load_u128`/`store_u128`/`cas_u128` + `std.sync.atomic.AtomicU128` (`CMPXCHG16B`/`CASP`), `Cpu.has_feature?`/`feature_mask`/`spin_hint`/`cycles`, `Mem.prefetch_read`/`prefetch_write`/`stream_store_u64`/`stream_store_u128`/`stream_copy!`, and `CryptoHw.*` (CRC32C, CLMUL, AES-NI/ARMv8-AES, SHA-NI/ARMv8-SHA2).

### TypeScript-Style Ergonomics
- **Default parameter values** (with positional or named overrides):
  ```ruby
  def connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3) -> Int64
    ...
  end
  connect("localhost")
  connect("localhost", retries: 5)
  ```
- **Struct field destructuring** (shorthand and renamed):
  ```ruby
  { host, port } = cfg
  { host: h, port: p } = cfg
  ```
- **Array spread**: `merged = [...left, 99, ...right]`.
- **Control-flow `Option[T]` narrowing**: after `return 0 if opt == nil` / `return 0 if opt.none?` or inside `if opt != nil` / `if opt.some?`, `opt` narrows automatically to `T` (zero-copy, safely widens on reassignment).

### Option, Result, Payload Enums & Error Operators
- `?` is strictly a predicate identifier suffix — **never** postfix error propagation.
- **`Option[T]` / `T?`**:
  - Constructors: `Some(val)` and `None` / `nil`.
  - Methods: `.some?`, `.none?`, `.unwrap`, `.unwrap_or(fallback)`.
  - Operators & flow: `opt ?? fallback` (lazy), `opt ??= init`, `opt?.field` / `opt&.method`, `try opt` (inside `Option`-returning functions), `if Some(v) = opt ... end`, `while Some(v) = iter.next! ... end`, `if v = opt ... else ... end`, `opt or return ...`, `opt or do ... end`, `match opt when Some(v) ... when None ... end`.
- **`Result[T, E]`**:
  - Constructors: `Ok(val)` and `Err(err)`.
  - Methods: `.ok?`, `.err?`, `.unwrap`, `.unwrap_or(fallback)`.
  - Prefix propagation & binding: `val = try parse_config(raw)` (early-returns `Err(e)` running `defer` & RAII drops), `if Ok(v) = res ... end`.
  - Fallback control: `res or return Err(e)`, `res or next`, `res or break`, `res or fallback`, `res or do ... end`, or `match res when Ok(v) ... when Err(e) ... end`.
- **Enums with payloads**:
  ```ruby
  enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty
  match s
    when Shape::Circle(r)   then 3.14159 * r * r
    when Shape::Rect(w, h)  then w * h
    when Shape::Empty       then 0.0
  end
  ```

### Generics, Default Trait Methods, `Enumerable[T]` & `extend`
- Generic structs, functions, traits, and impls monomorphize on demand:
  ```ruby
  struct Pair[A, B]
    first: A
    second: B
  end
  def swap[T](mut a: T, mut b: T) ... end
  impl[T] Box[T] ... end
  ```
- **Default trait methods + `yield`**: Traits like `Enumerable[T]` define default methods (`to_a`, `first`, `map`, `select`, `reject`, `reduce`, `inject`, `find`, `any?`, `all?`, `none?`, `count`, `count_if`, `take`, `drop`, `flat_map`, `min_by`, `max_by`, `each_with_index`) built on a single `def each` using zero-GC inline `yield`.
- **Unit extensions via `extend`**:
  - `import std.os.time` enables `500.ms`, `5.seconds`, `2.minutes`, `1.hour`, `7.days` (returning `Duration`).
  - `import std.core.mem` enables `64.kb`, `16.mb`, `2.gb` on `Int64` and `UInt64` (`no_alloc`).
- **Derives (`#[derive(...)]`)**: supports `Eq`, `Ord`, `Hash`, `Show`, `Default`, `Clone`, and **`Serialize`, `Deserialize`** (generates `to_value`, `from_value`, `to_json`, `from_json` over `std.data.value.ValueArena` and `std.data.json`).
- **Refinement type constructors**: every refined type alias (`type PositiveU64 = UInt64 where self > 0`) automatically provides `PositiveU64.try_new(val) -> Result[PositiveU64, String]` for fallible runtime validation in regular code.
- Zero-boilerplate delegation: `impl Auditable for Invoice via @audit` or `delegate :audit_tag, :bump_rev! to: @audit`.
- Dynamic dispatch when needed: `any Printable`.

### 5-Layer MVS Memory Safety (Zero GC, Zero `<'a>`)
1. **Owned structs & exclusive mutability**:
   - Normal `struct` owns all fields (cannot store borrowed views).
   - Parameters: `x: T` (immutable borrow), `mut x: T` (exclusive mutable borrow, no aliasing), `take x: T` (ownership move), `uses(@field)` / `uses(mut @field)` (partial borrows).
   - **Deterministic RAII (`Drop`)**: owned `String`, `Array`, `Pool`, and structs implementing `impl Drop for MyType` (`def drop!`) are deterministically dropped on scope exit unless moved via `take`/`return`. Use `defer { cleanup! }` for ad-hoc LIFO scope exit actions.
2. **Second-class views (`StrView`, `Bytes`, `view struct`, `view def`)**:
   - Live on stack/registers only; lexically bounded to their source borrow without lifetime annotations (cannot live in regular `struct`s).
   - **2 core string types**: **`String`** (owned, 24B 64-bit / 12B 32-bit, 4-state tagged: 23B/11B inline SSO + `.rodata` Static + ARC Heap + Region + free `\0` terminator; mutable under `mut` via COW + inline SSO with `String.new`, `String.with_capacity(n)`, `<<`, `push!`, `push_str!`, `push_byte!`, `push_char!`, `clear!`, `reserve!`, `truncate!`; O(1) ARC `.clone`; zero-alloc SSO for strings & interpolations `<= 23B`) and **`StrView`** (16B/8B `Copy` borrowed view; `String` and literals auto-coerce to `StrView`).
   - **String ergonomics**: `.byte_len`/`.len`/`.size` return `Int64`; `s[i]` returns `UInt8`; `s[a...b]`/`s[a..b]` and `.slice_bytes(a, b)` return `StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char` return `Option[Int64]`; `extend StrView` methods (`std.text.string` + `std.text.unicode`) auto-dispatch on `String` too; use `take_chars` for UTF-8 scalars or `std.text.unicode`'s `.graphemes` for UAX #29 graphemes.
   - **FFI `ffi.CStr` (`std.os.ffi`)**: only `String.as_cstr -> ffi.CStr` exists (O(1), zero-alloc, guaranteed `\0`). Convert `StrView` via `.to_string.as_cstr` (or bind an owned `String` first).
3. **Lexical regions (`region do |arena| ... end`)**:
   - Phase-scoped bump arena (`arena.alloc_string(...)`, `arena.used`); freed deterministically at `end`.
4. **Generational pools (`Pool[T]` + `Handle[T]`)**:
   - Safe graphs/trees/parent pointers with zero cycles and zero `<'a>`: `h = pool.insert!(node)`, `pool[h]`, `pool.remove!(h)`, `pool.contains?(h)`.
5. **Structured concurrency (`task_scope`)**:
   - Spawns real OS threads (`pthreads`) that cannot outlive the lexical scope; unjoined handles auto-join on exit.
- **Bare-metal `no_alloc`**: Declare `no_alloc` right under `module Name` to statically forbid all heap allocations (`StrView` and `Bytes` remain 100% `no_alloc`; `String` constructors/mutators/`clone`/concat/interpolation are statically forbidden).

---

## 2. Hierarchical Standard Library Index (`std/` — 65 Modules, 47 Verified Modules, 350+ Native Theorems)

Import with `import std.<domain>.<module>` (or `import std.<domain>.<module> as alias`). Prefer module-qualified calls (`json.parse(...)`, `array.chunks(...)`, `iter.range_iter(...)`). See [references/stdlib.md](./references/stdlib.md) for details.

| Domain | Modules | Highlights |
| :--- | :--- | :--- |
| **Root (3)** | `std.prelude`, `std.error`, `std.test` | Core traits (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`) + primitive impls; `IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError`; `std.test` BDD assertions, `expect_snapshot!(name, actual)` (`--update-snapshots`), and `BenchTimer`. |
| **`std.core.*` (7 · `no_alloc`)** | `bits`, `cpu`, `endian`, `checksum`, `mem`, `mmio`, `simd` | 100% `no_alloc`; `bits` (`rotl`/`rotr`, `bit_reverse`, BMI2 `pext`/`pdep`, `clmul64`, `widening_mul64`/`carrying_add64`/`borrowing_sub64`/`div_rem_u128_u64`), `cpu` (`Cpu.has_feature?`/`spin_hint`/`cycles`, `backoff_next`), `ByteReader`, hardware CRC32C (`dispatch cpu`), `mem` (`.kb`/`.mb`/`.gb`, `prefetch_*`, `stream_store_*`, `stream_copy!`), `MmioReg32/64`, native SIMD `Vec[T, N]` (`saturating do`, `.bitmask`, `.shuffle`, `.dot_i8x16`). |
| **`std.col.*` (7 · generic)** | `iter`, `map`, `set`, `deque`, `array`, `algo`, `range` | `Iterator[T]`, `Enumerable[T]` zero-GC default methods, lazy adapters (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`), `RangeIter`, `ArrayIter[T]`, `Map[K, V]` (`for (k, v) in map`, `tally`, `group_by`), `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `array.chunks`/`windows`/`flatten`, `algo.sort![T]`, `IntRange`. |
| **`std.text.*` (5)** | `string`, `unicode`, `fmt`, `regex`, `glob` | Ruby string helpers (29 `extend StrView` methods auto-dispatched on `String`), UTF-8/case folding/NFC/NFD/UAX #29 graphemes (8 `extend StrView` methods), Unicode-aware `fmt`, Thompson NFA `regex`, iterative ReDoS-free `glob`. |
| **`std.io` / `std.io.*` (5)** | `std.io`, `bytes`, `fs`, `path`, `compress` | `Reader`/`Writer`/`Seeker`, `BufReader[R]`/`BufWriter[W]`/`Cursor`, `ByteBuf`, `File` RAII, path traversal guards, DEFLATE (Dynamic Huffman)/Gzip/Zlib/LZ4/TAR. |
| **`std.os` / `std.os.*` (8)** | `std.os`, `sys`, `process`, `time`, `cli`, `term`, `log`, `ffi` | Env/args/cwd/pid, `OwnedFd`/`Pipe`/`Mmap`, `Command`/`Child`, `Duration` + `extend Int64` (`.ns`/`.us`/`.ms`/`.seconds`/`.minutes`/`.hours`/`.days`), `Instant`, `DateTime` + TZif, `CliSpec`, `TableBuilder`, `log.info!`/`warn!`/`error!`/`debug!`/`info_kv!` (`DM_LOG`, `DM_LOG_FORMAT=json`), `std.os.ffi` RAII wrappers (`CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle`, `OutSlot`, `DmeScopedCTracker`, `TaintedBytes`, `run_process_sandbox`). |
| **`std.sync.*` (6)** | `atomic`, `mutex`, `channel`, `thread`, `par`, `reactor` | `AtomicI64/Bool`, `AtomicU128` (`CMPXCHG16B`/`CASP`), `Mutex`/`RwLock`/`Locked[T]`/`OnceCell[T]`, `Channel[T]` (`recv_timeout!`, `select_first`), `par.try_map`, `PollSet` + `TimerQueue` + `CancelToken`. |
| **`std.crypto` / `std.crypto.*` (4)** | `std.crypto`, `rand`, `encoding`, `uuid` | SHA-2/3, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-256-GCM (hardware AES-NI/ARMv8-AES via `dispatch cpu` + constant-time fallback), X25519, Ed25519, volatile `zeroize!`, `ct_eq?`, CSPRNG, Hex/Base64/Base32, UUID v4/v5/v7. |
| **`std.net` / `std.net.*` (6)** | `std.net`, `dns`, `tls`, `url`, `http`, `ws` | IPv4/IPv6/TCP/UDP/Unix, DNS, OpenSSL TLS 1.2/1.3 `TlsStream`, `UrlParts`, HTTP/HTTPS client & server (`StatefulRouter[S]`, `HttpResponse.json`, `http.get_json`), WebSocket RFC 6455. |
| **`std.data.*` (7)** | `value`, `json`, `toml`, `yaml`, `csv`, `envfile`, `sqlite` | Unified `ValueArena` DOM (`obj_set_*`/`obj_get_*`, `null?`) for JSON/TOML/YAML, streaming CSV, `.env`/`.ini`, SQLite3 (`SqlValue`, `PreparedStmt`, refcounted `Transaction`). |
| **`std.math` / `std.math.*` (5)** | `std.math`, `decimal`, `bigint`, `stats`, `linalg` | Verified integer kernels + `Float64` math + `Complex`, `no_alloc` `Decimal`, `BigInt`, `WelfordStats`/OLS, SIMD `Matrix`/LU/QR/Cholesky/FFT. |
| **`std.gpu` / `std.ml` (2 · verified)** | `std.gpu`, `std.ml` | Vendor-neutral GPU HAL (`dlopen` CUDA/ROCm/Level Zero + CPU fallback), RAII `GpuBufF32`/`GpuBufI32`, verified grid sizing, OCP FP8/FP4x2 helpers, and verified GPU LLM primitives (`silu`, `gelu`, `relu`, `relu2`, `quick_gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax`, `adamw_step!`, `gqa_kv_head`). |

---

## 3. Native Pure-Rust Formal Contract Verifier (`dm verify`)

`demantoid-verify` compiles `verified total def` functions to pure functional VIR and proves every contract directly inside the **native pure-Rust Demantoid Formal Contract Verifier** — **zero external dependencies**, exact arbitrary-precision LIA + Gomory Mixed-Integer (GMI) cuts + bitwise semantics + MVS state transforms, emitting concrete counterexamples when a contract fails.

### What Proves Cleanly
- **Placement**: Top-level `verified` / `total` `def`, `verified gpu kernel def` (with automatic `GpuBoundsSafe` proofs on every `GpuSlice` access), `impl` / `extend` methods (with implicit `self`, `@field`, and `const` generics), and nested `module` items.
- **Supported types**: `Int`/`Int64`/`Int32`/`Int16`/`Int8`/`Int128`, `UInt`/`UInt64`/`UInt32`/`UInt16`/`UInt8`/`UInt128`/`Size`/`USize`, `Bool`, `Unit`, `Option[T]` / `T?`, `Result[T, E]`, unit/payload enums, refined aliases (`type NonZeroI64 = Int64 where self != 0`), inline `where` refinements (`x: Int64 where 0 <= x <= 8 -> res: Int64 where res >= 0`), structs (including generic `const` structs with `invariant`s), `FixedArray`, and `Array`.
- **Supported body & contract forms**:
  - Arithmetic (`+`, `-`, `*`, `/`, `%`), width-aware exact casts (`.to_u128`, `.to_i128`, `.to_u64_exact`, `.to_i64_exact`), and **bitwise operations (`&`, `|`, `^`, `<<`, `>>`)** including power-of-2 mask/shift identities.
  - Comparisons, chained comparisons (`0 <= x <= 8`), boolean ops (`&&`, `||`, `!`, `==>`), ternary (`a < b ? a : b`).
  - `if ... elsif ... else ... end`, `match`/`case` (literals, negative literals, identifiers, wildcards, Or patterns `when 4, 6, 9, 11`, Range patterns `when 0..9` / `10..=19` / `20...30`, and ADT variant patterns `when Some(v)` / `None` / `Ok(_)` / `Err(_)`), and `Option`/`nil` comparisons (`res == nil` / `res != nil`).
  - Guarded & unguarded returns (`return 0 if b == 0`, `return 0 unless b != 0`) and `or return` (`checked_add` / `checked_sub`).
  - Membership predicates (`x in 0..9`, `b not in (0, -1)`).
  - MVS `mut` struct transforms with `old(field)`, functional struct update (`cfg with { port: 443 }`), struct field destructuring (`{ a, b } = pair`), and **direct + nested `struct` `invariant`s** (assumed on entry, verified on exit).
  - **Field-granular array indexing & updates** (`@data[tail] = byte`, `@accounts[i].balance = ...`) modeled with McCarthy Read-Over-Write (`Select`/`Store`) axioms and EUF congruence.
  - **`while` loops with automatic & manual invariants/decreases**: simple monotonic counter loops (`i = 0; while i < n; i += 1` or `while x > 0; x -= k`) automatically infer `decreases` and basic counter/frame invariants; complex loops use explicit `invariant`, `decreases`, and bounded `forall k in lo...hi` (remember: `0...i` is half-open `[0, i)`, while `0..i` is inclusive `[0, i]`).
  - **Recursive `verified`/`total` functions** with mandatory `decreases` termination measures (`0 <= m_call < m`).
  - **`spec def` pure models & `proof` lemmas**: `.view.count(|u| !u)` / `.view.map(|a| a.field.to_int).sum` and `proof { Seq.lemma_sum_two_updates(...) }` (verified for bounds, `i != j`, and exact deltas).
  - **Call-site `requires` verification**: calling another `verified` function or `impl`/`extend` method automatically proves its `requires` at the call site.
- **Runtime contracts on regular `def`s**: `requires`/`ensures` clauses on non-`verified` functions execute as runtime checks controlled by `--contracts=always|debug|off` (default `always`; `debug` checks only at `-O0`; `off` elides them). In `-O0` debug builds, failures report exact `file:line` via `dm_rt_contract_fail_at`.
- **Division & cast safety**: Every `/` or `%` automatically generates a width-aware division-safety obligation (`rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`), and `.to_u64_exact`/`.to_i64_exact` check target range bounds.
- **Concrete counterexamples & suggestions**: Failed obligations report concrete variable assignments, `secondary_labels` pointing to offending loop-body lines, explicit notes when an expression was treated as `Opaque`, and copyable contract suggestions via `dm verify --suggest`.

### Outside `verified total def`
- Keep `Float64`/`Float32`, `StrView`/`String` heap operations, and non-trivial unannotated loops outside verified proofs.

### Contract-Driven LLVM Optimizations
- Building verified code with `dm build --verified -O2` (or `-O3`/`-Ofast`) elides proved runtime contract checks and emits `@llvm.assume(i1 ...)` for verified `requires` clauses (without `forall`), alongside `willreturn` for `total` functions, `memory(none)`/`memory(read)` from purity analysis, and `noalias`/`readonly` from MVS.

### Anti-Spec-Gaming (`specs.lock`) & Verified Build Gate
```bash
dm verify app.dm --suggest                        # Proves natively & prints copyable fix clauses on failure
dm verify app.dm --lock-specs specs.lock          # Proves natively & writes SHA-256 contract hash
dm verify app.dm --check-lock specs.lock          # Fails immediately if any contract/TCB changed
dm verify app.dm --emit-cert /tmp/certs           # Inspect generated .vir.txt verification certificate
dm build --verified app.dm -o app                 # Refuses to emit binary unless native verifier passes
```

---

## 4. First-Class C FFI & DME↔`libc` Safety Boundary

Follow this 4-step pattern (see [references/verification-and-ffi.md](./references/verification-and-ffi.md) for a full template):
1. **Match C ABI structs** with `#[repr(C)]`.
2. **Declare C symbols** with `extern_spec("lib", link: "libname", allocator: :libc | :dme | :custom(free: "sym") | :none, sandbox: :none | :wasm | :process)`:
   - Mark pure scalar/POD C functions as `safe def` (callable without `trusted`).
   - Annotate parameter and return ownership: `borrows`, `borrows_mut`, `consumes`, `out_owned`, `returns_owned`, `borrows_from(param)`, `borrows_static`.
   - Annotate Demantoid callbacks passed to C with `#[extern_c(no_unwind)]`.
3. **Wrap `RawPtr`/`ffi.CStr` in safe RAII types from `std.os.ffi`**:
   - Isolate raw calls inside `trusted(reason: "...") do ... end` blocks; mark raw-pointer public APIs as `pub trusted def`.
   - Use disjoint allocator wrappers so `libc` and DME pointers cannot mix: **`CAllocBuf`** (`:libc`), **`DmeRawBuf`** (`:dme`), **`CString`**, **`ForeignHandle`** (with `transfer_if!`), **`OutSlot`**, **`DmeScopedCTracker`** (leak verification on DME C hooks), and **`TaintedBytes` / `SandboxResult` / `run_process_sandbox`** for process-isolated C libraries.
   - At runtime, `ffi.free(dme_ptr)` triggers a deterministic `[DME FFI TRAP]` abort via O(1) `dme_owns_ptr`; running with `DM_ALLOC_DEBUG=1` (or `dm test --ffi-debug`) enables double-free bitmap checks, poisoning, and quarantine (`[DME DEBUG TRAP]`).
4. **Build & audit**:
   ```bash
   dm run --c-src path/to/lib.c app.dm
   dm build -L /usr/local/lib -l mylib app.dm -o app
   dm audit --strict-ffi app.dm --json
   ```

---

## 5. Full `dm` CLI, Manifest & Semantic LSP Workflow

Demantoid projects use an **optional `demantoid.toml`** manifest (`[package]` `name`/`entry`, `[link]` `libs`/`dirs`/`c_sources`, `[verify]` `verify_gate`/`specs_lock`, `[dependencies]` `path`). Inside a project directory, `dm run`, `dm build`, `dm check`, `dm verify`, and `dm test` resolve `src/main.dm` and link/verify settings automatically (`dm init app && cd app && dm run && dm test`); standalone `.dm` files run directly without a manifest. Incremental native binaries are cached in `.dm-cache/`.

Diagnostics carry structured error codes (`L` lexer, `P` parser, `D` derive, `T` typeck, `M` MVS, `N` `no_alloc`, `F` FFI, `V` verifier, `G` codegen/linker, `C` CLI), `secondary_labels`, `FixIt` suggestions, and ANSI colors (`--color=auto|always|never`, respecting `NO_COLOR`).

| Command | Purpose |
| :--- | :--- |
| `dm init <dir> [--force]` | Scaffold a Demantoid project (`demantoid.toml`, `src/main.dm`, `tests/`, `specs/`). |
| `dm parse <file.dm>...` | Lex + parse and print AST summary. |
| `dm check [file.dm...]` | Type check + MVS + view + trait + `no_alloc` verification. |
| `dm verify [file.dm] [--suggest] [--emit-cert dir] [--lock-specs f] [--check-lock f]` | Run native pure-Rust formal verifier (`verifier=PASS`) and check/write `specs.lock`. |
| `dm run [file.dm] [--verified] [--contracts=always\|debug\|off] [-O0..-O3] [-l lib] [-L dir] [--c-src f.c] [-- <args>...]` | Compile native binary via LLVM (using `.dm-cache/`) and execute. |
| `dm build [file.dm] [-o out] [--target ...] [--verified] [--contracts=always\|debug\|off] [-O0..-O3\|-Os\|-Oz\|-Ofast] [-l lib] [-L dir] [--c-src f.c]` | Build native or cross-compiled binary/object/IR/asm (`-O0` emits DWARF `-g` and `file:line` runtime hooks). |
| `dm bench <file.dm> [--levels O0,O1,O2,O3,Ofast] [--runs k] [--verified]` | Parallel multi-tier compile & sequential runtime benchmark. |
| `dm audit <file.dm> [--strict-ffi] [--json]` | Emit TCB report (`trusted` blocks, `extern_spec` in-process vs sandboxed, `specs.lock` SHA-256) and enforce `--strict-ffi`. |
| `dm test [path] [--filter s] [--verified] [--ffi-debug] [--update-snapshots] [-l lib] [-L dir] [--c-src f.c]` | Discover and run `*_test.dm`/`*_spec.dm` suites in parallel with `DM_BACKTRACE=1`. |
| `dm fmt [--check] <file.dm>...` | Format `.dm` files canonically (or verify formatting in CI). |
| `dm fix [--dry-run] <file.dm>...` | Automatically apply non-overlapping `FixIt` suggestions from parser & typeck. |
| `dm doc <file.dm\|dir> [--out dir]` | Generate Markdown documentation from `#` comments, public signatures, and `requires`/`ensures` contracts. |
| `dm repl` | Start interactive Demantoid REPL (`:help`, `:clear`, `:defs`, `:quit`). |
| `dm lsp` | Start stdio JSON-RPC 2.0 Language Server (coded diagnostics, `didSave` verification, hover with inferred types, `inlayHint`, `codeAction` quick-fixes, `formatting`, `documentSymbol`, `signatureHelp`, `references`, `rename`, completion, go-to-definition). |

### Standard Verification Loop
1. Write or edit `.dm` code using `std/` modules, Ruby/TS sugar, and MVS idioms.
2. Run `dm check <file.dm>` (or `dm fix <file.dm>` to auto-apply mechanical `FixIt`s).
3. If contracts exist, run `dm verify <file.dm> --suggest` (confirm `verifier=PASS`).
4. If `extern_spec` or `trusted` exists, run `dm audit --strict-ffi <file.dm>` to verify TCB hygiene.
5. Run `dm run [file.dm]` (or `dm run --verified` / `dm test --ffi-debug`).
