---
name: demantoid-dev
description: >-
  Expert engineering guide for writing, verifying, optimizing, auditing, and
  debugging Demantoid (.dm) programs. Use whenever creating or refactoring
  Demantoid code, choosing MVS ownership patterns (value structs, Box/indirect,
  Shared ARC, Pool/Handle/PoolCursor, region arenas, linear view structs,
  task_scope/io_scope, Locked.lock!), writing panic-free Option/Result code,
  proving contracts with dm verify (requires, ensures, invariant, decreases,
  forall, --suggest, --audit-specs, specs.lock), tuning LLVM 23 performance
  (BCE-friendly loops, SIMD Vec[T, N], dispatch cpu, --opt-report, PGO/LTO,
  GPU kernels), wrapping C libraries with extern_spec and std.os.ffi, running
  dm audit (--strict-ffi, --check-caps), building no_alloc/freestanding code,
  using any of the 68 std/ modules, or running dm CLI commands.
---

# Demantoid Engineering & Verification Skill

Demantoid is a natively compiled systems & application language (**x86, x86-64, ARM32, ARM64, RISC-V 64, Wasm32**, plus **NVIDIA PTX / AMD AMDGCN / Intel SPIR-V** GPU kernels) combining **Ruby + TypeScript ergonomics**, **5-layer Mutable Value Semantics (zero GC, zero `<'a>`)**, **panic-free error handling**, **auditable C FFI**, **LLVM 23 codegen**, and a **native pure-Rust formal contract verifier** (zero external SMT dependencies).

## Reference Map (Progressive Disclosure)

Load only the reference file(s) needed for your current task rather than guessing syntax, signatures, or compiler behavior:

| Task / Topic | Reference File |
| :--- | :--- |
| Idiomatic design, MVS ownership decision tree (`Box`/`Shared`/`Pool`/`PoolCursor`/`region`/`linear`), panic-free errors, traits/delegation, `task_scope` vs `io_scope`, `Locked.lock!`, RSpec/factories/mocks, migration pitfalls | [references/best-practices-and-mvs.md](./references/best-practices-and-mvs.md) |
| Mastering `dm verify`, writing strong `requires`/`ensures`/`invariant`/`decreases`, `--audit-specs` (vacuity/tautology/witnesses), proof recipes, `V0001`–`V0015` debugging, `--retain-guards`, `specs.lock` | [references/verification-guide.md](./references/verification-guide.md) |
| High-performance Demantoid: AOT bounds-check elimination (BCE) loop rules, avoiding hidden `Array` clones, `String` SSO+COW, DME `--alloc-profile`, SIMD `Vec[T, N]`, `dispatch cpu`/`#[multiversion]`, `--opt-report`, PGO/LTO, GPU compute | [references/performance-and-codegen.md](./references/performance-and-codegen.md) |
| Auditable C FFI (`extern_spec`, DME↔`libc` RAII wrappers in `std.os.ffi`, `DM_ALLOC_DEBUG=1`), supply-chain capability auditing (`dm audit --strict-ffi --check-caps`), bare-metal `no_alloc` & `freestanding` OS kernels | [references/ffi-freestanding-and-audit.md](./references/ffi-freestanding-and-audit.md) |
| All **68 hierarchical `std/` modules** (including `std.core.sync`, native TLS 1.3 `std.crypto.tls`/`x509`, `std.io.compress`, `std.os.ffi`, `std.test`, `std.gpu`, `std.ml`) | [references/stdlib.md](./references/stdlib.md) |
| All **16 `dm` CLI subcommands**, `demantoid.toml`/`demantoid.lock`, full diagnostic code matrix (`L`/`P`/`D`/`T`/`M`/`W`/`N`/`F`/`V`/`G`/`C`), runtime debug env vars, CI pipelines | [references/cli-diagnostics-and-workflow.md](./references/cli-diagnostics-and-workflow.md) |

---

## 0. Zero-Error Coding & 3-Tier Lookup Protocol

Follow these non-negotiable Demantoid rules to avoid inventing Ruby, Rust, or TypeScript syntax:

1. **Exact Core Rules (never violate)**:
   - **No `.unwrap` / `.unwrap_err` (`T0020`)**: Statically banned at compile time. Always handle `Option[T]` / `Result[T, E]` explicitly via prefix `try`, `??`, `??=`, `or return` / `or next` / `or break` / `or do ... end`, `.unwrap_or(fallback)`, `if Some(v) = opt` / `if Ok(v) = res` / `if v = opt`, or exhaustive `match`.
   - **Two string types only**:
     - `String`: owned, storable in `struct`s, 24B (64-bit) / 12B (32-bit), 4-state tagged (23B/11B inline SSO + `.rodata` Static + ARC Heap + Region + free `\0`); O(1) ARC `.clone`; mutable under `mut` via COW+SSO (`String.new`, `String.with_capacity(n)`, `<<`, `push!`, `push_str!`, `push_byte!`, `push_char!`, `clear!`, `reserve!`, `truncate!`).
     - `StrView`: 16B/8B `Copy` 2nd-class borrowed view (stack/params/returns/`view struct` ONLY — never stored in regular `struct`s, `M0005`). `String` and literals auto-coerce to `StrView`; `extend StrView` methods auto-dispatch on `String`.
     - Never use removed `StringBuf`/`.freeze` or bare `Str`. For C FFI, call `.as_cstr -> ffi.CStr` **only on owned `String`** (convert `StrView` via `owned = v.to_string; owned.as_cstr`).
   - **String metrics & slicing**: `.byte_len`/`.len`/`.size` return `Int64`; `s[i]` returns `UInt8`; `s[a...b]` / `.slice_bytes(a, b)` return `StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char` return `Option[Int64]`.
   - **Ruby-style range inclusivity everywhere** (`for`, `in`, `match`, `forall`, slicing): `a..b` and `a..=b` are **inclusive** `[a, b]`; `a...b` is **exclusive / half-open** `[a, b)`. Always use `0...i` (not `0..i`) for half-open slices and loop `forall` invariants.
   - **Operators**: Prefix `try expr` propagates errors (`?` is strictly a boolean predicate suffix like `empty?`, never postfix propagation). No unary `~` (use XOR masks like `x ^ 0xFFFFFFFF_u32`).
   - **Local vs Parameter mutability**: Local variables are mutable by default (`mut` on locals is optional and stripped by `dm fix`). Function parameters are immutable borrows by default (`x: T`); exclusive mutation requires `mut x: T` at **both** declaration and call site; ownership transfer uses `take x: T`.
2. **3-Tier Documentation Lookup Fallback** (never guess an API):
   - **Tier 1 — Skill references**: Open the matching file in `./references/` above.
   - **Tier 2 — Current workspace**: Inspect local `docs/spec.md`, `docs/gpu.md`, `std/<domain>/<module>.dm`, `examples/`, `programs/`.
   - **Tier 3 — Official online docs & repo**: Consult **`https://infinibay.github.io/demantoid/`** (EN/ES interactive guide & stdlib explorer) or **`https://github.com/Infinibay/demantoid`**.
3. **Mandatory Compiler Gate**: Always run `dm check` (plus `dm verify --suggest --audit-specs` on contracted code, `dm audit --strict-ffi --check-caps` on FFI/supply-chain code, and `dm test` / `dm run` when executable) before finishing.

---

## 1. Core Language Syntax & Ergonomics

### Ruby + TypeScript Sugar
- **Functions**: `def name(x: Int64) -> Int64 ... end`, single-expression `def double(x: Int64) -> Int64 = x * 2`, default parameters (`def connect(host: StrView, port: Int64 = 8080)`), named overrides (`connect("localhost", port: 443)`), field punning (`User.new(id:, name:)`), and `#[alias("len")]` zero-cost method aliases.
- **Conventions**: Predicates end with `?` (`empty?`, `valid?`); mutators end with `!` (`push!`, `sort!`, `close!`); instance fields inside `impl` / `invariant` use `@field`.
- **Strings**: `"user=#{name}, sum=#{a + b}"` (escapes `\n \r \t \\ \" \# \0 \xNN`); raw strings `r"a\nb#{x}"`, `r#"say "hi""#`.
- **Zero-GC blocks & scoped lambdas**: Non-escaping, stack-inlined (0 heap), supporting `break`/`next`/`return`/`try` and scoped read-only captures of outer locals: `arr.filter(|x| x > threshold)`, `nums.select { it > 0 }.map { it * 2 }`, `words.map(&:size)`, `10.times do |i| ... end`.
- **Control flow & operators**:
  - Ternary `a < b ? a : b`, chained comparisons `0 <= x <= 8`, pipeline `x |> f |> g`.
  - `case`/`match` with multi-patterns (`when 4, 6, 9, 11`), ranges (`when 0..9`, `when 20...30`), negative literals (`when -1`), payloads (`when Shape::Circle(r)`), wildcard (`when _`).
  - Membership: `x in 0..9`, `m in (4, 6, 9, 11)`, `v in arr`, `"sub" in s`, `key_view in map`, `x not in ...` / `x !in ...`.
  - Suffix guards: `return 0 if n == 0`, `next unless valid?`, `count += 1 if ready`.
  - Fallbacks & narrowing: `opt ?? fallback`, `opt ??= init`, `opt?.field` / `opt&.method`, `val = opt or do ... end`, `if Some(v) = opt ... end`, `while Some(v) = it.next! ... end`, plus automatic control-flow narrowing after `return ... if opt == nil` / inside `if opt != nil`.
- **Structs, tuples & collections**:
  - Parallel swap/multi-assign: `a, b = b, a`, `arr[i], arr[j] = arr[j], arr[i]`, `(lo, hi) = a.widening_mul(b)` (parenthesized or bare).
  - Functional update & destructuring: `cfg with { port: 443, tls: true }`, `{ host, port } = cfg`, `{ host: h, port: p } = cfg`.
  - Array spread `[...left, 99, ...right]`; map literals `{ "a" => 10 }` with heterogeneous `StrView` lookup on `Map[String, V]`.
  - Bidirectional numeric literals: unsuffixed `0`, `100`, `3.14` adopt expected types automatically; explicit suffixes when disambiguating: `_i8.._i128`, `_u8.._u128`, `_f16`, `_bf16`, `_f32`, `_f64`, `_f8`/`_f8e4m3`, `_f8e5m2`, `_f4`.
- **Derives, delegation & refinements**:
  - `#[derive(Eq, Ord, Hash, Show, Default, Clone, Serialize, Deserialize)]` (`Serialize`/`Deserialize` generate `to_value`, `from_value`, `to_json`, `from_json`).
  - Composition: `impl Trait for Foo via @inner`, `delegate :m1, :m2 to: @inner`, closed sum `impl Trait for Enum via variants`, dynamic `any Trait`, lexical `extend T` + `using ExtMod`.
  - Refined type aliases automatically generate fallible runtime constructors: `type PositiveU64 = UInt64 where self > 0` → `PositiveU64.try_new(val) -> Result[PositiveU64, String]`.

---

## 2. 5-Layer MVS Ownership & Concurrency Decision Matrix

Choose the simplest memory & concurrency primitive that fits your data shape (see [references/best-practices-and-mvs.md](./references/best-practices-and-mvs.md) for full patterns):

| Need | Use This in Demantoid | Key Safety / Performance Property |
| :--- | :--- | :--- |
| Regular data / domain record | `struct` (owned value) | Zero GC, deterministic LIFO `Drop`; pass `x` (borrow), `mut x` (exclusive), `take x` (move), `uses(@field)` (partial borrow) |
| Zero-copy slice / parser view | `StrView`, `Bytes`, `view struct`, `view def` | 2nd-class `Copy`, stack-only, zero `<'a>`, cannot escape or live in regular `struct` (`M0005`) |
| Recursive tree / AST / linked list | `indirect enum` / `Box[T]` / `indirect Node?` | Single owner, recursive RAII `Drop`, 8-byte null-pointer niche for `indirect T?`, transparent in `dm verify` |
| Read-only shared config / snapshot | `Shared[T]` (`Shared.new`, `.clone`) | O(1) atomic ARC, zero-copy auto-deref, strictly immutable (`M0002` prevents cycles & data races) |
| Graph / parent-linked tree / ECS | `Pool[T]` + `Handle[T]?` + `PoolCursor[T]` (`pool.at(h)`) | Contiguous storage, 12-bit `pool_id` + 20-bit generation (no ABA/cross-pool bugs), 8B `Handle[T]?` niche, `with_pair!` disjoint dual mutation |
| Phase-scoped scratch strings | `region do \|arena\| ... end` | O(1) bump alloc (`arena.alloc_string`), O(1) bulk free at `end`; promote with `.to_string` if escaping |
| Must-use protocol / transaction | `linear view struct` | Compiler enforces consumption via `take` on **every** path (`M0042` leak, `M0043` branch mismatch) |
| CPU-bound parallelism | `task_scope do \|s\| s.spawn(take x) { ... } end` | Real OS threads (`pthreads`), auto-join on exit, `M0010` prevents data races, `W0001` catches unjoined tasks |
| I/O-bound concurrency | `io_scope do \|io\| ... end` + `async def` + `.await` | Cooperative single-threaded `poll(2)` fibers, zero extra OS threads |
| Shared mutable state across tasks | `Locked[T].lock! do \|mut v\| ... end` | Scoped RAII lock (no `Clone` needed); `M0040` bans nested locks (no AB-BA deadlock), `M0041` bans `.await` while locked |
| Bare-metal / kernel / firmware | `no_alloc` or `freestanding` | Statically forbids heap allocations (`N0001`); `freestanding` enables `global_asm`, `asm`, `#[entry]`, `bitfield struct` |

---

## 3. Formal Verification (`dm verify`) & Contract Discipline

Use `dm verify` to prove real invariants mathematically in pure Rust (zero external SMT solvers), and use regular `requires`/`ensures` for runtime boundary validation (see [references/verification-guide.md](./references/verification-guide.md)):

- **Reserve `verified total def` for meaningful invariants**: bounds, overflow/underflow safety, division safety (`DivSafe`), alignment, bitwise masks, financial conservation (`old(...)`), protocol framing, struct `invariant`s, `while` loop invariants + `decreases`, `spec def`/`proof` sequence lemmas, and `verified gpu kernel def` (`GpuBoundsSafe`, convergent `gpu.barrier!`, race-free writes). Avoid trivial tautological 1-line proofs.
- **Keep proofs decidable & clean**: Put `Float64`/`Float32`, `StrView`/`String` heap operations, I/O, and FFI in an outer orchestration shell; extract integer/index/mask/state-machine kernels into `verified total def` helpers.
- **Always audit your specs with `--audit-specs`**:
  - Catches **`VACUOUS_REQUIRES`** (contradictory preconditions where any postcondition passes vacuously).
  - Catches **`TAUTOLOGICAL_ENSURES`** (postcondition holds for arbitrary outputs regardless of the body).
  - Emits **adversarial contract witnesses** (extreme inputs/outputs permitted by `requires && ensures` ignoring the body) so you immediately spot under-specified contracts.
- **Understand contract runtime modes**:
  - Regular `def` with `requires`/`ensures`: checked at runtime via `--contracts=always|debug|off` (default `always`).
  - `verified def` with `dm build --verified -O2+`: proved checks elide and emit `@llvm.assume` / `willreturn` / `noalias` for peak speed. Pass **`--retain-guards`** (`--no-assume`) when defense-in-depth runtime guards are preferred over `@llvm.assume` elision.
- **Lock specifications in CI**: `dm verify app.dm --lock-specs specs.lock` / `--check-lock specs.lock` detects any silent contract or TCB weakening.

---

## 4. Performance & Codegen Essentials

Demantoid compiles via `demantoid-opt` + LLVM 23 (see [references/performance-and-codegen.md](./references/performance-and-codegen.md) for full tuning):

- **Write BCE-friendly hot loops**: Pre-loop Bounds-Check Versioning (AOT BCE) eliminates array bounds checks automatically when leaf loop bodies are concise (<= 40 statements, no nested loops/`next`/`defer`/blocking lambdas inside the leaf). Pre-size collections with `Array[T].with_capacity(n)` and `String.with_capacity(n)`.
- **Watch value copy costs**:
  - `String` is **O(1) COW + 23B inline SSO** (cheap to clone, zero-alloc for <= 23B).
  - `Array[T]` is **unique-owner O(N) deep copy (NOT COW)** — always pass `Array[T]` as immutable borrow (`arr: Array[T]`), `mut arr`, or `take arr`; avoid accidental `b = big_arr` copies in loops!
- **Exploit hardware directly**: Native SIMD `Vec[T, N]` (`u8x16`..`f64x4`), `saturating do`, `fast_math do`, `for bit in mask.ones`, `Int128`/`UInt128` widening ops, `Float16`/`BFloat16`/`Float8*`/`Float4x2`, `dispatch cpu` / `#[multiversion]`, `#[repr(C, align(64))]`, and vendor-neutral `verified gpu kernel def` (`std.gpu`/`std.ml`).
- **Measure, don't guess**: Use `--opt-report`, `dm bench --levels O0,O2,O3,Ofast`, `--cpu native`, `--lto thin|full`, `--pgo-gen` / `--pgo-use`, and `--alloc-profile balanced|low-footprint|throughput|realtime`.

---

## 5. Hierarchical Standard Library Index (`std/` — 68 Modules, 350+ Native Theorems)

Import with `import std.<domain>.<module>` (or `as alias`) and prefer module-qualified calls. See [references/stdlib.md](./references/stdlib.md) for complete APIs.

| Domain | Modules | Highlights |
| :--- | :--- | :--- |
| **Root (3)** | `std.prelude`, `std.error`, `std.test` | Core traits (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`); `IoError`/`ParseError`/`CryptoError`/`TlsError`/`DbError`; RSpec BDD (`describe`/`it`/`expect`/`expect_snapshot!`), typed `factory`, zero-overhead mocks/stubs/spies, `BenchTimer`. |
| **`std.core.*` (8 · `no_alloc`)** | `bits`, `cpu`, `endian`, `checksum`, `mem`, `mmio`, `simd`, `sync` | 100% `no_alloc`; `bits` (`rotl`/`rotr`, `bit_reverse`, BMI2 `pext`/`pdep`, `clmul64`, 128b ops), `cpu`, `ByteReader`, hardware CRC32C, `mem` (`.kb`/`.mb`/`.gb`, prefetch, streaming stores), `MmioReg32/64`, native SIMD `Vec[T, N]`, bare-metal `SpinLock`/`SpinGuard`/`OnceFlag`. |
| **`std.col.*` (7 · generic)** | `iter`, `map`, `set`, `deque`, `array`, `algo`, `range` | `Iterator[T]`, `Enumerable[T]` + lazy adapters (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`), `Map[K, V]` (`StrView` lookup, `tally`, `group_by`), `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, `UnionFind`, `algo.sort![T]`, `IntRange`. |
| **`std.text.*` (5)** | `string`, `unicode`, `fmt`, `regex`, `glob` | 29 `extend StrView` Ruby methods + 8 `unicode` `extend StrView` methods (UTF-8, case folding, NFC/NFD, UAX #29 graphemes), Unicode-width `fmt`, linear Thompson NFA `regex`, ReDoS-free `glob`. |
| **`std.io` / `std.io.*` (5)** | `std.io`, `bytes`, `fs`, `path`, `compress` | `Reader`/`Writer`/`Seeker`, `BufReader[R]`/`BufWriter[W]`/`Cursor`, `ByteBuf`, RAII `File`, traversal-safe `path`, pure-Demantoid DEFLATE/Gzip/Zlib/LZ4/ZIP/Bzip2/Zstd/TAR. |
| **`std.os` / `std.os.*` (8)** | `std.os`, `sys`, `process`, `time`, `cli`, `term`, `log`, `ffi` | `env`/`args`/`cwd`/`pid`, `OwnedFd`/`Pipe`/`Mmap`, `Command`/`Child`, `Duration` (`.ns`..`.days`) + `Instant` + `DateTime` + TZif, `CliSpec`, `TableBuilder`, structured `Logger`, safe FFI RAII (`CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle`, `OutSlot`, `DmeScopedCTracker`, `TaintedBytes`, `run_process_sandbox`). |
| **`std.sync.*` (6)** | `atomic`, `mutex`, `channel`, `thread`, `par`, `reactor` | `AtomicI64`/`Bool`/`AtomicU128`, `Mutex`/`RwLock`/`Barrier`/`Semaphore`/`Locked[T].lock!`/`OnceCell[T]`, `Channel[T]`, `par.try_map`, `PollSet` + `TimerQueue` + `CancelToken`. |
| **`std.crypto` / `std.crypto.*` (6)** | `std.crypto`, `tls`, `x509`, `rand`, `encoding`, `uuid` | SHA-2/3, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-128/256-GCM (HW AES-NI/ARMv8), X25519, Ed25519, P-256, RSA-PSS, **pure-Demantoid native TLS 1.3 (`std.crypto.tls`) & X.509 (`std.crypto.x509`)**, `zeroize!`, `ct_eq?`, CSPRNG, Hex/Base64/Base32, UUID v4/v5/v7. |
| **`std.net` / `std.net.*` (6)** | `std.net`, `dns`, `tls`, `url`, `http`, `ws` | IPv4/IPv6/TCP/UDP/Unix, DNS, TLS streams, zero-copy `UrlParts`, HTTP/HTTPS client & `StatefulRouter[S]` server, WebSocket RFC 6455. |
| **`std.data.*` (7)** | `value`, `json`, `toml`, `yaml`, `csv`, `envfile`, `sqlite` | O(1) `ValueArena` DOM for JSON/TOML/YAML, streaming RFC 4180 CSV, `.env`/`.ini`, SQLite3 (`SqlValue`, RAII `PreparedStmt`, transactions). |
| **`std.math` / `std.math.*` (5)** | `std.math`, `decimal`, `bigint`, `stats`, `linalg` | Verified integer math + `Float64` + `Complex`, `no_alloc` `Decimal`, `BigInt`, `WelfordStats`/OLS/Welch, SIMD `Matrix`/LU/QR/Cholesky/FFT. |
| **`std.gpu` / `std.ml` (2 · verified)** | `std.gpu`, `std.ml` | Vendor-neutral GPU HAL (`dlopen` CUDA/ROCm/Level Zero + CPU fallback), RAII `GpuBufF32`/`GpuBufI32`, FP8/FP4x2 codecs, verified LLM primitives (`silu`, `gelu`, `swiglu`, `matmul`, `rms_norm`, `softmax`, `rope_apply!`, `adamw_step!`, `gqa_kv_head`). |

---

## 6. Standard Engineering & Verification Workflow (`dm` CLI)

Projects use an optional `demantoid.toml` manifest (`[package]`, `[link]`, `[verify]`, `[capabilities]`, `[dependencies]` + `demantoid.lock` via `dm add`/`dm update`) and incremental caching in `.dm-cache/`. Standalone `.dm` files work without a manifest. See [references/cli-diagnostics-and-workflow.md](./references/cli-diagnostics-and-workflow.md) for all flags and error codes.

```bash
# 1. Static type, MVS, view, trait, deadlock, linear-type, and no_alloc check
dm check src/main.dm

# 2. Apply mechanical FixIts & canonical formatting (optional)
dm fix src/main.dm && dm fmt src/main.dm

# 3. Formal verification + contract-integrity audit + spec lock check
dm verify src/main.dm --suggest --audit-specs
dm verify src/main.dm --check-lock specs/specs.lock

# 4. TCB, strict FFI & supply-chain capability audit
dm audit src/main.dm --strict-ffi --check-caps

# 5. Run RSpec/unit tests with DME FFI debug checks & backtraces
dm test --ffi-debug

# 6. Build verified release binary (add --retain-guards if defense-in-depth > @llvm.assume)
dm build --verified -O3 --lto thin src/main.dm -o bin/app
```
