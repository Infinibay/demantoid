<div align="center">

<a href="https://infinibay.github.io/demantoid/">
  <img src="./docs/assets/banner.png" alt="Demantoid — Fast as C. Safe as Rust. Clear as Ruby." width="100%" />
</a>

# Demantoid

**Fast as C. Safe as Rust. Clear as Ruby.**

A natively compiled systems & application programming language combining **Ruby + TypeScript ergonomics**, **deterministic 5-layer Mutable Value Semantics (zero GC, zero `<'a>`)**, **first-class auditable C FFI**, **LLVM 23 code generation**, and a **native pure-Rust formal contract verifier** with zero external solver dependencies.

[![CI](https://github.com/Infinibay/demantoid/actions/workflows/ci.yml/badge.svg)](https://github.com/Infinibay/demantoid/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-10b981.svg)](LICENSE)
[![Backend: LLVM 19–23](https://img.shields.io/badge/Backend-LLVM%2019%E2%80%9323-3b82f6.svg)](#proof-guided-llvm-23-compilation--benchmarks)
[![Targets](https://img.shields.io/badge/Targets-x86__64%20%7C%20ARM64%20%7C%20RISC--V%20%7C%20Wasm32%20%7C%20PTX%2FAMDGCN%2FSPIR--V-6366f1.svg)](#the-dm-toolchain)
[![Verifier](https://img.shields.io/badge/Formal%20Verifier-Pure%20Rust%20%280%20SMT%20deps%29-059669.svg)](#native-formal-verification-dm-verify)
[![Stdlib](https://img.shields.io/badge/std%2F-67%20Modules%20%C2%B7%20350%2B%20Theorems-0ea5e9.svg)](#hierarchical-standard-library-std)

[Interactive Docs (EN / ES)](https://infinibay.github.io/demantoid/) · [Local Docs Guide](website/README.md) · [Language Specification](docs/spec.md) · [GPU & ML Guide](docs/gpu.md) · [VS Code / Antigravity Extension](editors/demantoid-vscode/README.md)

</div>

---

## Why Demantoid?

Most languages force a trade-off between **expressive ergonomics**, **predictable memory safety**, **bare-metal performance**, and **mathematical correctness**. Demantoid is designed from the ground up so these properties reinforce each other:

- **Ruby + TypeScript Ergonomics** — Clean `def ... end` blocks, `@field` access, `"#{expr}"` interpolation, raw strings `r#"..."#`, bidirectional numeric literal inference (no `_u64`/`_i32` suffixes when context specifies the type), chained comparisons (`0 <= x <= 8`), `if Some(x) = expr` / `while Some(x) = expr` pattern binding, multi-pattern & range `match`/`case`, `in`/`not in`, `??=`, postfix `if`/`unless`, `or do ... end`, parallel swap (`a, b = b, a`), functional struct updates (`cfg with { port: 443 }`), field destructuring (`{ host, port } = cfg`), default parameters, array spread (`[...a, 99, ...b]`), control-flow `Option[T]` narrowing, pipelines `|>`, zero-GC inline blocks (`{ it * 2 }`, `&:size`), scoped read-only lambda captures (`arr.filter(|x| x > threshold)`), `#[alias]` method aliases, `#[derive(Serialize, Deserialize)]`, `for ... in`, and lexical `extend` units (`5.seconds`, `64.kb`).
- **Deterministic Memory Safety Without GC or `<'a>`** — 5-layer **Mutable Value Semantics (MVS)** + lexical **RAII (`impl Drop`)** in LIFO order:
  1. Owned structs & exclusive `mut` / `take` / `uses(@field)` borrows (zero mutable aliasing by construction).
  2. Second-class zero-copy views (`StrView`, `Bytes`, `view struct`, `view def`) statically confined to the stack/registers.
  3. Lexical bump arenas (`region do |arena| ... end`) with deterministic phase-end reclamation.
  4. Generational pools (`Pool[T]` + `Handle[T]`) for safe graphs, trees, and parent pointers with zero reference cycles.
  5. Structured concurrency via dual executors: **`task_scope`** for CPU-bound OS threads (`pthreads`) and **`async def` + `io_scope`** for non-blocking I/O, plus `Locked[T].lock! do |mut v| ... end` scoped locks with guaranteed auto-join and zero deadlock leaks.
  - Plus module-level **`no_alloc`** statically forbidding all heap allocations for kernels, firmware, and embedded targets, and the **`T0020` `.unwrap` ban** requiring panic-free `try`, `or return`, `??`, `if Some(v) = ...`, or `match` error handling.
- **Native Pure-Rust Formal Verification (`dm verify`)** — Write `verified total def`, `requires`, `ensures`, `invariant`, `decreases`, `forall`, `where` refinements (with automatic `Type.try_new(val) -> Result[Type, String]` constructors), `spec def`, and `proof` blocks. The built-in verifier (exact arbitrary-precision LIA + Gomory Mixed-Integer cuts + bitwise reasoning + McCarthy ROW arrays + automatic `decreases`/invariant inference for simple loops + concrete counterexamples + `--suggest` contract fix proposals) proves **350+ non-trivial theorems across 67/67 verified `std/` modules** with **zero external SMT solvers**, guards against spec drift via `specs.lock`, enforces runtime contracts on regular `def` functions (`--contracts=always|debug|off`), and feeds proved facts directly to LLVM 23.
- **Modern CPU & Vendor-Neutral GPU Hardware as First-Class Citizens** — Native `Int128`/`UInt128`, `Float16`/`BFloat16`, **OCP `Float8E4M3`/`Float8E5M2` & `Float4E2M1`/`Float4x2`**, native SIMD `Vec[T, N]` (`u8x16`..`f64x4`), `saturating do` / `fast_math do`, dynamic `dispatch cpu` / `#[multiversion]`, and **first-class vendor-neutral GPU kernels (`verified gpu kernel def` + `GpuSlice[T]` + capability-based `dispatch gpu`)** compiled via LLVM 23 directly to **NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and host CPU fallback** with zero `nvcc`/`hipcc`/`icpx` compile-time dependencies (`dlopen` driver HAL + RAII VRAM buffers in `std.gpu` and ready-to-use LLM kernels in `std.ml`). See [docs/gpu.md](docs/gpu.md).
- **Composition Over Inheritance & Zero-Cost Generics** — Monomorphized generics with compound trait bounds (`Map[K: Hashable + Equatable, V]`, `BinaryHeap[T: Comparable]`, `BufReader[R: Reader]`), traits on primitives, `impl Trait via @field`, `delegate :m to: @field`, payload `enum`s with exhaustive `match`, `Option[T]`/`T?`, and `Result[T, E]`.
- **First-Class Auditable C FFI & DME↔`libc` Allocator Boundary** — `extern_spec("lib", link: "...", allocator: ..., sandbox: ...)` with `safe def`, ownership annotations (`borrows`/`borrows_mut`/`consumes`/`out_owned`/`returns_owned`), `#[extern_c(no_unwind)]`, idiomatic symbol aliasing (`as "c_symbol"`), `#[repr(C)]`, scoped `trusted(reason: "...")` blocks and `pub trusted def`, RAII wrappers in `std.os.ffi` (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`, `DmeScopedCTracker`, `TaintedBytes`, `run_process_sandbox`), deterministic `defer` / `Drop`, `DM_ALLOC_DEBUG=1` cross-allocator trap detection, and machine-readable TCB auditing via `dm audit --strict-ffi --json`.
- **Structured Diagnostics & Runtime Traces** — Compiler diagnostics carry stable phase error codes (`L` lexer, `P` parser, `D` derive, `T` typeck, `M` MVS, `N` `no_alloc`, `F` FFI, `V` verifier, `G` GPU, `C` codegen), ANSI color rendering (`--color`), secondary source labels, root-cause loop grouping, and `DM_BACKTRACE=1` runtime traces on panic, OOB, and contract failures.

---

## A Taste of Demantoid

### Hello, World!

```ruby
def greet(name: StrView = "Demantoid") -> String = "Hello, #{name}!"

def main
  puts greet
end
```

### 1. Formally Verified MVS Transfer (Zero Aliasing, Zero Runtime Checks)

Because MVS statically guarantees `mut from` and `mut to` never alias, `dm verify` proves balance conservation without a single `requires from != to` clause — and `dm build --verified -O3` injects `noalias`, `willreturn`, and `@llvm.assume` into LLVM 23:

```ruby
type PositiveU64 = UInt64 where self > 0

enum TransferError = InsufficientFunds | Overflow

struct Account
  balance: UInt64
end

verified total def transfer!(
  mut from: Account,
  mut to: Account,
  amount: PositiveU64
) -> res: Result[Unit, TransferError]
  ensures match res
    when Ok(_)
      from.balance + to.balance == old(from.balance) + old(to.balance)
    when Err(_)
      from == old(from) && to == old(to)
  end

  return Err(TransferError::InsufficientFunds) if from.balance < amount
  return Err(TransferError::Overflow)          if to.balance > UInt64::MAX - amount

  from.balance -= amount
  to.balance   += amount
  Ok(Unit)
end
```

### 2. Ruby + TypeScript Ergonomics & Structured Concurrency

```ruby
import std.os.time
import std.core.mem

struct ServerConfig
  host: String
  port: Int64
  tls:  Bool
end

def format_endpoint(host: StrView, port: Int64 = 8080, timeout: Duration = 5.seconds) -> String
  "#{host}:#{port} (timeout=#{timeout.as_ms}ms, buf=#{64.kb}B)"
end

def main
  base = ServerConfig.new(host: "0.0.0.0", port: 8080, tls: false)
  prod = base with { port: 443, tls: true }
  { host, port } = prod

  scores = [92, 65, 88, 100, 74]
  top = scores.select { it >= 80 }.map { it + 5 }
  puts "#{format_endpoint(host, port)} | top=#{top.size}"

  task_scope do |scope|
    a = scope.spawn { top.sum }
    b = scope.spawn { scores.count { |s| s >= 70 } }
    puts "sum=#{a.join}, passing=#{b.join}"
  end
end
```

### 3. First-Class Auditable C FFI (`extern_spec`, `#[repr(C)]`, `trusted`, `defer`)

```ruby
import std.os.ffi

#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

extern_spec("counter_c")
  def create(label: ffi.CStr, initial: Int64, step: Int64) -> RawPtr as "dm_demo_counter_create"
  def inc!(handle: RawPtr) -> Int64 as "dm_demo_counter_inc"
  def free!(handle: RawPtr) as "dm_demo_counter_free"
  def scale!(mut v: Vec2C, factor: Float64) as "vec2_scale"
end

extern_spec("libm", link: "m")
  def c_hypot(x: Float64, y: Float64) -> Float64 as "hypot"
end

struct Counter
  raw: RawPtr
end

impl Counter
  def open(label: StrView, initial: Int64, step: Int64) -> Counter
    owned_label = label.to_string
    ptr = trusted(reason: "C constructor returns owned opaque handle") do
      counter_c.create(owned_label.as_cstr, initial, step)
    end
    Counter.new(raw: ptr)
  end

  def close!
    if !ffi.null?(@raw)
      trusted(reason: "Releases opaque C handle exactly once") do
        counter_c.free!(@raw)
      end
      @raw = ffi.null
    end
  end
end

def main
  ctr = Counter.open("requests_total", 100, 5)
  defer { ctr.close! }

  dist = trusted(reason: "Pure C math call") { libm.c_hypot(3.0, 4.0) }
  puts "hypot=#{dist}"
end
```

### 4. Vendor-Neutral Verified GPU Kernel & LLM Primitives ([docs/gpu.md](docs/gpu.md))

A single `.dm` kernel compiles to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and host CPU fallback with zero vendor SDKs, while `dm verify` proves every VRAM access is in bounds:

```ruby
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
  d_a = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])
  d_b = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])
  d_out = GpuBufF32.zeros(4)
  Gpu.launch(vec_saxpy, 4, 2.0_f32, d_a, d_b, d_out, 4)

  # Direct ML/LLM ops + OCP FP8/FP4x2 quantization
  act = ml.swiglu([1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32], [2.0_f32, 2.0_f32, 2.0_f32, 2.0_f32])
  p4: Float4x2 = Float4x2.pack(1.5_f4, -4.0_f4)
  puts "gpu=#{gpu.device_name} saxpy[0]=#{d_out.to_array[0]} swiglu[0]=#{act[0]} fp4=(#{p4.lo}, #{p4.hi})"
  0
end
```

```bash
# Compile and execute alongside C11 sources (-lm auto-links from extern_spec)
dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm
dm audit programs/16_c_ffi_library.dm
```

---

## Quick Start

### Prerequisites

- **Rust toolchain** (1.75+ / Cargo, 2021 edition)
- **LLVM / Clang 19+** (`clang`, `opt`, `llc`, `llvm-link` on `PATH` — tested on LLVM 19–23) for native compilation and cross-compilation
- Optional: OpenSSL development libraries (`libssl-dev`) for `std.net.tls` / HTTPS programs, and SQLite3 (`libsqlite3-dev`) for `std.data.sqlite`

### Build & Run the Full Verification Suite

```bash
# Build the pure-Rust runtime and compiler CLI (`dm`)
cargo build --release -p demantoid-cli -p demantoid-rt

# Run the entire workspace test suite (unit tests, LSP, 67/67 verified std modules,
# 350+ native formal theorems, 32 runnable programs, x86_64/ARM64 asm, and 6-target cross-compile)
cargo test --workspace

# Optional: add `dm` to your PATH and check the version
export PATH="$PWD/target/release:$PATH"
dm --version
```

### Create, Verify, and Run Your First Project

Projects use an optional `demantoid.toml` manifest (commands also work directly on standalone `.dm` files) and cache compiled artifacts incrementally in `.dm-cache/`:

```bash
dm init hello_demantoid
cd hello_demantoid
dm run                    # Reads demantoid.toml, compiles & runs with .dm-cache/
dm test                   # Discovers and executes tests/ in parallel

# Verify and execute a formally proved banking & math program
dm verify ../programs/02_verified_bank_and_math.dm
dm run --verified ../programs/02_verified_bank_and_math.dm

# Cross-compile a bare-metal `no_alloc` module to ARM64
dm build --target arm64 -O3 ../programs/06_lowlevel_ringbuf_packet.dm -o /tmp/ringbuf_arm64.o
```

---

## The `dm` Toolchain

`dm` ships as a single self-contained compiler, formal verifier, formatter, test runner, TCB auditor, and Language Server:

| Command | Usage | Description |
| :--- | :--- | :--- |
| **`dm init`** | `dm init <dir>` | Scaffolds a project (`demantoid.toml`, `src/main.dm`, `tests/`, `specs/`). |
| **`dm parse`** | `dm parse <file.dm>...` | Lexes, parses, and prints a structured AST summary. |
| **`dm check`** | `dm check [file.dm...] [--test] [--color auto\|always\|never]` | Type-checks with MVS, second-class views, traits, exhaustiveness, `#[cfg]`, and `no_alloc`, emitting structured `L`/`P`/`D`/`T`/`M`/`N`/`F`/`G` diagnostics. |
| **`dm verify`** | `dm verify [file.dm] [--suggest] [--emit-cert dir] [--lock-specs f] [--check-lock f]` | Proves all `verified`/`total` contracts natively in pure Rust (0 SMT deps) with auto-inferred loop obligations, `--suggest` contract fix hints, and `specs.lock` enforcement. |
| **`dm build`** | `dm build [file.dm] [-o out] [--target arch] [--os os] [--verified] [--contracts always\|debug\|off] [-O0..-O3\|-Os\|-Oz\|-Ofast] [--opt-report]` | Compiles native binaries, `.o`, LLVM IR (`.ll`), bitcode (`.bc`), or assembly (`.s`) across 6 targets (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`) and 5 OSes (`linux`, `macos`, `windows`, `freebsd`, `wasi`). |
| **`dm run`** | `dm run [file.dm] [--verified] [--contracts always\|debug\|off] [-l lib] [-L dir] [--c-src f.c] [-- <args>...]` | Compiles natively via LLVM 23 with incremental `.dm-cache/` caching and executes immediately (reads `demantoid.toml` when no file is passed). |
| **`dm bench`** | `dm bench [file.dm] [--levels O0,O2,O3,Ofast] [--runs k]` | Compiles optimization tiers in parallel and benchmarks sequential runtime speedups. |
| **`dm audit`** | `dm audit <file.dm> [--strict-ffi] [--json]` | Generates a TCB report covering `trusted` blocks, `extern_spec` symbols, allocator/sandbox annotations, linked libraries, and specification SHA-256 hashes (`--strict-ffi` fails CI on unannotated raw FFI boundaries). |
| **`dm test`** | `dm test [path] [--filter pattern] [--ffi-debug] [--update-snapshots]` | Recursively discovers and executes `*_test.dm` / `*_spec.dm` suites in parallel under `#[cfg(test)]` with `expect_snapshot!`, `DM_BACKTRACE=1`, and optional DME debug allocator checks (`--ffi-debug`). |
| **`dm fmt`** | `dm fmt <file.dm>... [--check]` | Formats `.dm` source to canonical 2-space Ruby style (`--check` for CI). |
| **`dm fix`** | `dm fix <file.dm>... [--dry-run]` | Applies safe mechanical source fixes for compiler diagnostics. |
| **`dm repl`** | `dm repl` | Interactive Demantoid REPL for evaluating expressions and inspecting types. |
| **`dm doc`** | `dm doc <file.dm> [-o out.md]` | Extracts public API documentation, contracts, and signatures to Markdown. |
| **`dm lsp`** | `dm lsp` | Starts the zero-dependency stdio JSON-RPC 2.0 semantic Language Server (`inlayHint`, `codeAction`, `formatting`, `didSave` verification, `documentSymbol`, `signatureHelp`, `references`, `rename`, live diagnostics, hover with contracts, completion, go-to-definition). |

---

## Native Testing: RSpec BDD, Typed Factories & Zero-Overhead Mocks (`dm test`)

Demantoid ships a Ruby RSpec-style BDD DSL, FactoryBot-style typed factories, and compile-time checked stubs/mocks/spies/trait doubles directly in `dm test` (`*_test.dm` and `*_spec.dm` under `tests/` and `spec/`):

```ruby
import std.test

factory User do
  sequence(:id) { |n| n }
  sequence(:email) { |n, ctx| "user#{n}@#{ctx.domain}" }
  name "Alice"
  transient do
    domain "example.com"
  end
  trait :admin do name "Admin" end
end

describe "Billing" do
  it "mocks Clock, instance methods (MVS-safe), and trait doubles with automatic cleanup" do
    u = Factory.build(User, :admin, domain: "demantoid.dev")
    allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])
    allow(bus_a.ecam_read).to_return(0x1234_5678_u64)

    store = mock(BlockStore) do |m|
      m.allow(:sector_size).to_return(512_u64)
      m.expect(:read_sector).with(0_u64).once.and_return(Ok(0xAA55))
      m.expect(:flush!).never
    end
    expect(boot_sector(store)).to_be_ok_eq(0xAA55)
  end
end
```

- **Zero production overhead:** mock/stub instrumentation and test-only instance IDs (`__dm_mock_id`) are emitted **strictly** under `dm test` / `#[cfg(test)]` (0 bytes, 0 branches in `dm build`, `#[repr(C)]` layouts untouched, `dm verify` VIR unaffected).
- See [examples/07_rspec_factories_and_mocks_spec.dm](examples/07_rspec_factories_and_mocks_spec.dm) for a complete runnable spec (`dm test examples/07_rspec_factories_and_mocks_spec.dm`).

---

## Native Formal Verification (`dm verify`)

`demantoid-verify` compiles `verified` and `total` functions (top-level, `impl`/`extend` methods, and nested `module` items) into a pure functional Verification IR (VIR) and proves obligations directly in pure Rust:

- **Decidable Arithmetic & Bitvectors**: Arbitrary-precision Linear Integer Arithmetic (LIA), Gomory Mixed-Integer (GMI) cuts, width-aware `Int8..Int128` / `UInt8..UInt128` bounds, automatic division/remainder safety (`rhs != 0 && !(lhs == MIN && rhs == -1)`), exact narrowing casts (`.to_u64_exact` / `.to_i64_exact`), and bitwise operations (`&`, `|`, `^`, `<<`, `>>`).
- **Control Flow, Refinements & Auto-Inference**: `if`/`elsif`/`else`, `match`/`case` (literals, Or patterns, Range patterns, and ADT `Some`/`None`/`Ok`/`Err`/enum payloads), guarded early returns, MVS `mut` transforms with `old(...)`, direct & nested struct `invariant`s, field-granular McCarthy Read-Over-Write (`Select`/`Store`) arrays, `while` loops with automatic `decreases`/invariant inference for simple counter loops (plus explicit `invariant`/`decreases`/`forall`), recursive `decreases`, `where` refinement types with automatic `Type.try_new(val) -> Result[Type, String]` constructors, `spec def` + `proof` lemmas, and call-site `requires` verification.
- **Concrete Counterexamples, `--suggest`, Runtime Contracts & Anti-Spec-Gaming**: Failed proofs group cascading loop obligations by root cause and report concrete variable assignments alongside `dm verify --suggest` contract-fix proposals. Non-`verified` `def` functions enforce `requires`/`ensures` at runtime according to `--contracts=always|debug|off` (default `always`), while `verified def` checks elide under `--verified -O2+`. `dm verify --lock-specs specs.lock` / `--check-lock specs.lock` hashes every contract and TCB boundary so specifications cannot be silently weakened in CI.

---

## Hierarchical Standard Library (`std/`)

**67 hierarchical modules** across 11 domains + root — **67/67 formally verified modules** proving **350+ non-trivial theorems** natively:

| Domain | Modules | Highlights |
| :--- | :--- | :--- |
| **Root (3)** | `std.prelude`, `std.error`, `std.test` | Core traits (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`) + primitive impls; `IoError`, `ParseError` (line/column), `CryptoError`, `TlsError`, `DbError`; `std.test` RSpec BDD DSL (`describe`/`context`/`it`/`expect`, `expect_snapshot!`), typed `factory` builders, `#[cfg(test)]` mocks/stubs/spies/trait doubles, assertions & `BenchTimer`. |
| **`std.core.*` (7 · `no_alloc`)** | `bits`, `cpu`, `endian`, `checksum`, `mem`, `mmio`, `simd` | 100% `no_alloc` across all 6 targets; **85+ proved theorems**; `bits` (`rotl`/`rotr`, `bit_reverse`, BMI2 `pext`/`pdep`, `clmul64`, 128-bit widening/carrying ops), `cpu` (`has_feature?`, `spin_hint`, `cycles`), hardware CRC32C (`dispatch cpu`), `mem` (`.kb`/`.mb`/`.gb`, `prefetch_*`, `stream_store_*`), `MmioReg32/64`, and native SIMD `Vec[T, N]` (`saturating do`, `.bitmask`, `.shuffle`, `.dot_i8x16`). |
| **`std.col.*` (7 · generic)** | `iter`, `map`, `set`, `deque`, `array`, `algo`, `range` | Monomorphized generics: `Iterator[T]`, **`Enumerable[T]`** (zero-GC default methods + lazy `TakeIter`/`DropIter`/`StepByIter`/`ZipIter`/`EnumerateIter`), `Map[K, V]` (`for (k, v) in map`, `tally`, `group_by`), `Set[T]`, `Deque[T]`, `BinaryHeap[T: Comparable]`, `LruCache[K, V]`, `BitVec`, `UnionFind`, `algo.sort![T]`, `binary_search[T]`, `IntRange`. |
| **`std.text.*` (5)** | `string`, `unicode`, `fmt`, `regex`, `glob` | Clean Ruby string API (29 methods via `extend StrView`, auto-dispatched on `String` too); UTF-8 RFC 3629 with 8 `extend StrView` methods (case folding, NFC/NFD normalization, UAX #29 grapheme clusters); Unicode-width-aware `fmt`; Thompson NFA O(N·M) `regex`; ReDoS-free iterative `glob`. |
| **`std.io` / `std.io.*` (5)** | `std.io`, `bytes`, `fs`, `path`, `compress` | Composable `Reader`/`Writer`/`Seeker` traits + `BufReader[R]`/`BufWriter[W]`/`Cursor`; RAII `File` with portable `IoError`; zero-copy `ByteBuf.as_bytes`; 100% pure-Demantoid DEFLATE (Dynamic Huffman), Gzip, Zlib, LZ4, ZIP (`zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), Zstd (`zstd_*`/`tarzst_*`), `xxh64`, and TAR. |
| **`std.os` / `std.os.*` (8)** | `std.os`, `sys`, `process`, `time`, `cli`, `term`, `log`, `ffi` | Unified `os.env`/`args`/`cwd`/`pid`; `OwnedFd`/`Pipe`/`Mmap`/signals; RAII `Command`/`Child` + `quote_arg`; `Duration` (`.ns`..`.days`) + `Instant` + `DateTime` UTC/local + binary TZif parser (`/usr/share/zoneinfo`); `CliSpec`; UTF-8 `TableBuilder`; structured `Logger` (`log.info!`/`info_kv!`) over `Writer`; safe FFI RAII wrappers (`CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle`, `OutSlot`, `DmeScopedCTracker`, `TaintedBytes`, `run_process_sandbox`). |
| **`std.sync.*` (6)** | `atomic`, `mutex`, `channel`, `thread`, `par`, `reactor` | `AtomicI64`/`Bool`, `AtomicU128` (`#[repr(C, align(16))]` → `CMPXCHG16B`/`CASP`), `Mutex`/`RwLock`/`Barrier`/`Semaphore`/`Locked[T]` (`locked.lock! do |mut v| ... end`)/`OnceCell[T]`, generic `Channel[T]` (`recv_timeout!`, `select_first`) over `task_scope` & `io_scope`, parallel `par.try_map`, and `PollSet` multi-fd + O(log N) `TimerQueue` + `CancelToken`. |
| **`std.crypto` / `std.crypto.*` (6)** | `std.crypto`, `tls`, `x509`, `rand`, `encoding`, `uuid` | Volatile `zeroize!` + constant-time `ct_eq?`; SHA-256/384/512/SHA-3, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-128/256-GCM (hardware AES-NI / ARMv8-AES via `dispatch cpu` + constant-time fallback), X25519, Ed25519, ECDSA/ECDH P-256, RSA PKCS#1 v1.5 & RSA-PSS; **pure-Demantoid native TLS 1.3 (`std.crypto.tls`) & X.509/ASN.1 DER/PEM (`std.crypto.x509`)**; CSPRNG + `shuffle![T]`; Hex/Base64/Base32; UUID v4/v5/v7. |
| **`std.net` / `std.net.*` (6)** | `std.net`, `dns`, `tls`, `url`, `http`, `ws` | IPv4 + IPv6 (`IpAddr`, `TcpStream`/`UnixStream: Reader + Writer + Drop`); DNS RFC 1035; real OpenSSL TLS 1.2/1.3 (`TlsStream`) with isolated auto-link; HTTP/HTTPS client (`http.get_json`, chunked + gzip) & `StatefulRouter[S]`/server; WebSocket RFC 6455. |
| **`std.data.*` (7)** | `value`, `json`, `toml`, `yaml`, `csv`, `envfile`, `sqlite` | Unified O(1) `ValueArena` DOM (`obj_set_*`/`obj_get_*`) shared across JSON/TOML/YAML with line/column `ParseError`; streaming RFC 4180 CSV; `.env`/`.ini`; SQLite3 with `SqlValue` (`Null`/`Int`/`Real`/`Text`/`Blob`), RAII `PreparedStmt`, and transactions. |
| **`std.math` / `std.math.*` (5)** | `std.math`, `decimal`, `bigint`, `stats`, `linalg` | Verified integer kernels + `Float64` math + `Complex`; `no_alloc` `Decimal`; `BigInt`; `WelfordStats`/OLS/Welch; SIMD-accelerated `Matrix`, LU/QR/Cholesky, and FFT. |
| **`std.gpu` / `std.ml` (2 · verified)** | `std.gpu`, `std.ml` | Vendor-neutral GPU HAL (`dlopen` CUDA/ROCm/Level Zero + CPU fallback), RAII `GpuBufF32`/`GpuBufI32`, verified grid sizing, OCP FP8/FP4x2 helpers, and verified GPU LLM primitives (`silu`, `gelu`, `relu`, `relu2`, `quick_gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `adamw_step!`, `gqa_kv_head`). |

---

## Proof-Guided LLVM 23 Compilation & Benchmarks

When compiling with `dm build --verified -O3`, Demantoid feeds statically proved facts into LLVM 23 without introducing undefined behavior:

- Proved `requires` & `where` refinements → `@llvm.assume(i1 ...)` and `range(iN lo, hi)` metadata
- `verified total` & purity analysis → `willreturn`, `nounwind`, `memory(none)` / `memory(read)`
- MVS exclusive `mut` & immutable borrows → `noalias`, `nonnull`, `dereferenceable(N)`, `readonly`
- `no_alloc` modules → `nofree`

### Standard Library Micro-Benchmarks

Median of 3 runs of [programs/17_stdlib_benchmarks.dm](programs/17_stdlib_benchmarks.dm) comparing baseline vs. optimized `crates/demantoid-rt` (COW + 23B inline SSO mutable `String`, SIMD `memchr`, fast-path `Array`) and 13 `std/` hot paths:

| Benchmark | Baseline (`-O2`) | Optimized (`-O2`) | Optimized (`-O3`) | Speedup (`-O2` / `-O3`) |
| :--- | ---: | ---: | ---: | ---: |
| `StrMap` (5k inserts + 5k `has?`) | 1.403 ms | 1.078 ms | 1.123 ms | **1.30x** / 1.25x |
| `sort_f64!` (10k) + `bsearch_i64` (5k) | 1.329 ms | 1.188 ms | 1.135 ms | **1.12x** / **1.17x** |
| `matmul` (64×64 dense `Float64`) | 1.055 ms | 0.789 ms | 0.676 ms | **1.34x** / **1.56x** |
| `crc32_ieee` (64 KB × 10 = 640 KB) | 1.327 ms | 1.295 ms (483 MB/s) | 1.308 ms | **1.02x** |
| `sha256_hex` (64 KB × 10 = 640 KB) | 4.775 ms | 2.777 ms (225 MB/s) | 2.707 ms (231 MB/s) | **1.72x** / **1.76x** |
| `base64_encode` + `hex_encode` (64 KB) | 0.849 ms | 0.636 ms | 0.592 ms | **1.33x** / **1.43x** |
| `json_valid?` + `json_path_raw` (5k) | 8.481 ms | 4.636 ms | 4.598 ms | **1.83x** / **1.84x** |
| `csv_get_by_header` (2k lookups) | 3.390 ms | 1.113 ms | 1.147 ms | **3.05x** / **2.96x** |
| `md_to_html` (1k renders) | 6.002 ms | 3.213 ms | 3.213 ms | **1.87x** / **1.87x** |
| `RingBuf256` (100k × 2 push/pop, `no_alloc`) | 0.299 ms | 0.266 ms | 0.263 ms | **1.12x** / **1.14x** |
| **TOTAL SUITE TIME** | **28.990 ms** | **16.945 ms** | **16.892 ms** | **1.71x (-41.5%)** / **1.72x (-41.7%)** |

---

## Interactive Documentation (English & Spanish) & IDE Tooling

### Bilingual Interactive Documentation (`website/`)

Demantoid includes a **zero-dependency** interactive documentation portal with full **English (default) and Spanish (`EN` / `ES`)** translation, interactive chapter quizzes, local progress persistence, instant `Ctrl+K` search, a 67-module `std/` explorer, and a live **Verifier → LLVM 23** pipeline visualizer:

```bash
./website/serve.sh          # Serves at http://localhost:8080
./website/serve.sh 3000     # Custom port (or open website/index.html directly via file://)
```

### Editor Extension & Agent Plugin

- **Antigravity IDE / VS Code Extension ([editors/demantoid-vscode/](editors/demantoid-vscode/README.md))**: Zero-dependency VSIX package ([demantoid-lang-0.1.0.vsix](editors/demantoid-vscode/demantoid-lang-0.1.0.vsix)) with full TextMate syntax highlighting, 12 snippets, integrated `dm run`/`verify`/`audit` commands, and a native `dm lsp` client.
  ```bash
  antigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix
  # or for VS Code:
  code --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix
  ```
- **Portable Agent Skill & Plugin ([.agents/plugins/demantoid/](.agents/plugins/demantoid/README.md))**: Bundled `demantoid-dev` skill (with 6 progressive-disclosure reference guides covering MVS best practices, `dm verify` / `--audit-specs`, LLVM 23 performance & BCE/SIMD/GPU, auditable C FFI & freestanding kernels, all 68 `std/` modules, and the `dm` CLI) plus workspace rules — installable in **Antigravity**, **OpenAI Codex**, **Claude Code**, **Cursor**, or via `npx skills add Infinibay/demantoid --skill demantoid-dev`.

---

## Runnable Programs (`programs/` — 32 Programs) & Design Examples (`examples/` — 8 Specs)

All 32 programs in `programs/` compile and execute natively in CI (`cargo test --workspace`):

| Category | Programs | Highlights |
| :--- | :--- | :--- |
| **Core Ergonomics & MVS** | [01_hello_ruby_style.dm](programs/01_hello_ruby_style.dm) – [08_region_arena_demo.dm](programs/08_region_arena_demo.dm) | Ruby ergonomics, formally verified banking (`--verified`), trait delegation (`via`/`delegate`), inline blocks, generational `Pool[T]`/`Handle[T]`, `no_alloc` `RingBuf` + zero-copy `view struct`, CLI log analyzer, lexical `region` arenas. |
| **Data Formats & Low-Level Suites** | [09_data_formats_csv_json.dm](programs/09_data_formats_csv_json.dm) – [15_std_datasci_algo.dm](programs/15_std_datasci_algo.dm) | RFC 4180 CSV, JSON, `.env`/`.ini`/TOML/YAML, unified `ValueArena`, `no_alloc` cross-compile suite, systems/DevOps suite, web/Ruby-core suite, data science & `Matrix` suite. |
| **C FFI, Benchmarks & v0.2 Features** | [16_c_ffi_library.dm](programs/16_c_ffi_library.dm) – [20_optimizer_simd_parallel_bench.dm](programs/20_optimizer_simd_parallel_bench.dm) | Real C11 library wrapping (`programs/c_lib_demo/counter_c.c`), stdlib micro-benchmarks, monomorphized generics + `Option`/`Result` + payload enums, LIFO RAII `Drop` + `task_scope` pthreads, SIMD/auto-parallel optimizer benchmarks. |
| **Full Stdlib Domain Suites** | [21_std_fs_io_buf.dm](programs/21_std_fs_io_buf.dm) – [33_std_native_tls13_test.dm](programs/33_std_native_tls13_test.dm) | Buffered I/O & `fs`, OS/kernel primitives, `process`/`cli`, TCP/HTTP/WebSocket, `sync`/crypto/UUID, generic collections/`regex`/`unicode`, compression (DEFLATE/Gzip/LZ4/ZIP/Bzip2/Zstd/TAR) & SQLite3, numeric/SIMD/hashes, OpenSSL HTTPS + Gzip, full crypto (SHA-384/P-256/RSA-PSS), and pure-Demantoid native TLS 1.3 + X.509. |
| **Design Specifications (`examples/`)** | [01_http_mini_server.dm](examples/01_http_mini_server.dm) – [06_slab_allocator_and_ffi.dm](examples/06_slab_allocator_and_ffi.dm), [gpu_llm_demo.dm](examples/gpu_llm_demo.dm) | Zero-copy HTTP parser, formally verified financial ledger, UI trait composition + scene graph, bare-metal ARM32/x86 UART driver (`no_alloc`), zero-copy Ethernet/IPv4/UDP packet parser, custom slab allocator + C FFI, and verified vendor-neutral GPU + LLM demo. |

---

## Repository Architecture

```text
├── Cargo.toml                       # Rust workspace (10 crates)
├── docs/
│   ├── spec.md                      # Formal language specification (EBNF, MVS rules, ABI, verification)
│   ├── gpu.md                       # Vendor-neutral GPU compute, FP8/FP4, `std.gpu`, and `std.ml` guide
│   ├── stdlib_design.md             # Historical Phase 1 stdlib blueprint (archived design reference)
│   └── stdlib_expansion_plan.md     # Historical stdlib expansion plan (archived design reference)
├── std/                             # Hierarchical standard library (67 modules · 67/67 verified)
├── crates/
│   ├── demantoid-ast/               # AST, spans, attributes (#[cfg], #[repr], #[multiversion]), diagnostics
│   ├── demantoid-lexer/             # Lexer (interpolation `#{...}`, raw strings, 128b/f16/bf16/f8/f4 suffixes, `?`/`!`, `@field`)
│   ├── demantoid-parser/            # Recursive-descent + Pratt parser, `dispatch cpu`/`gpu`, `saturating`/`fast_math do`
│   ├── demantoid-typeck/            # Type checker, MVS/views/aliasing/move/traits/`no_alloc`, Option narrowing, SIMD/GPU/FP8/FP4
│   ├── demantoid-verify/            # Pure-Rust formal contract verifier (VIR + LIA/GMI/Bitwise/128-bit/MVS/GPU bounds) + specs.lock
│   ├── demantoid-opt/               # Purity, range analysis, vectorization, auto-parallelization, `--opt-report`
│   ├── demantoid-codegen-llvm/      # LLVM 23 IR emitter (6 CPU archs + NVPTX/AMDGCN/SPIR-V GPU kernels, SIMD, C FFI)
│   ├── demantoid-rt/                # Portable Rust runtime (DME allocator + radix registry, COW+SSO String, Array, Pool, Region, Task, IO, GPU HAL, FP8/FP4, FFI)
│   ├── demantoid-lsp/               # Zero-dependency stdio JSON-RPC 2.0 semantic Language Server
│   └── demantoid-cli/               # `dm` CLI binary (14 commands) + comprehensive E2E & fuzz suites
├── editors/demantoid-vscode/        # Antigravity IDE / VS Code extension (TextMate, snippets, `dm lsp` client)
├── .agents/plugins/demantoid/       # Antigravity Agent Plugin (`demantoid-dev` skill + workspace rules)
├── website/                         # Bilingual (EN / ES) zero-build interactive docs & 67-module std/ explorer
├── programs/                        # 32 natively runnable programs + C11 FFI demo & benchmarks
└── examples/                        # 8 high-level, testing, GPU/LLM, and bare-metal architecture & verification examples
```

---

## License

Demantoid is licensed under the [MIT License](LICENSE).
