# `dm` CLI Reference, Project Manifest (`demantoid.toml`), Diagnostics & Troubleshooting

---

## 1. All 16 `dm` Subcommands

Global flag: `--color=auto|always|never` (respects `NO_COLOR`). Inside a project directory with `demantoid.toml`, `dm check`, `dm verify`, `dm run`, `dm build`, and `dm test` resolve `entry` (`src/main.dm`), link settings, and dependencies automatically; standalone `.dm` files work without a manifest.

| Command | Key Flags & Usage | Purpose |
| :--- | :--- | :--- |
| **`dm init`** | `dm init <dir> [--force]` | Scaffold project (`demantoid.toml`, `src/main.dm`, `tests/`, `specs/`). |
| **`dm add`** | `dm add <name> --path <dir> \| --git <url> [--tag/--version/--branch/--rev]` | Add a path or Git/SemVer dependency to `demantoid.toml` & lock in `demantoid.lock`. |
| **`dm update`** | `dm update [name]` | Refresh Git/SemVer dependencies and update `demantoid.lock` (`.dm-cache/deps/`). |
| **`dm parse`** | `dm parse <file.dm>...` | Lex + parse and print AST summary. |
| **`dm check`** | `dm check [file.dm...] [--target <t>] [--os <os>] [--test] [--bench[=<name>]]` | Typecheck + MVS + views + traits + linear types + lock-deadlock + `#[cfg]` + `no_alloc`. |
| **`dm verify`** | `dm verify [file.dm] [--suggest] [--audit-specs] [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>] [--target <t>] [--test]` | Prove `verified`/`total` contracts natively (0 SMT deps), suggest fixes, audit for vacuity/tautologies/witnesses, and lock/verify `specs.lock`. |
| **`dm audit`** | `dm audit <file.dm> [--strict-ffi] [--check-caps] [--allow-caps Fs,Net,...] [--json] [--target <t>]` | Report TCB (`trusted`, `extern_spec`, `specs_hash`), strict FFI violations, and per-module capability audit (`Fs`/`Net`/`Process`/`Env`/`Ffi`/`Unsafe`/`Gpu`). |
| **`dm build`** | `dm build [file.dm] [-o <out>] [--target <arch\|triple>] [--os <os>] [-O0..-O3\|-Os\|-Oz\|-Ofast] [-g] [--verified] [--retain-guards] [--contracts=always\|debug\|off] [--cpu <cpu>] [--features <+f,...>] [--lto none\|thin\|full] [--rt-lto] [--pgo-gen \| --pgo-use <f>] [--alloc-profile <p>] [--fast-math] [--auto-parallel\|--no-auto-parallel] [--par-threshold <n>] [--opt-report] [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>] [--emit-bc <f.bc>] [--emit-asm <f.s>] [--emit-relocs] [-l lib] [-L dir] [--c-src f.c]` | Compile native or cross-compiled binary/object/IR/asm via LLVM 23 (default `-O2`). |
| **`dm run`** | `dm run [file.dm] [--verified] [--contracts=always\|debug\|off] [-O0..-O3] [-g] [--cpu <cpu>] [--opt-report] [-l lib] [-L dir] [--c-src f.c] [-- <args>...]` | Compile incrementally (`.dm-cache/`) and execute natively (default `-O1`). |
| **`dm bench`** | `dm bench [file.dm] [--name\|--filter <name>] [--levels O0,O1,O2,O3,Ofast] [--runs <k>] [--cpu <cpu>] [--verified] [--opt-report]` | Parallel multi-tier compile & sequential benchmark with `#[cfg(bench)]`. |
| **`dm test`** | `dm test [path] [--filter <substr>] [--verified] [--ffi-debug] [--update-snapshots] [-O0..-O3] [-l lib] [-L dir] [--c-src f.c]` | Discover & run `*_test.dm`/`*_spec.dm` suites in parallel under `#[cfg(test)]` with `DM_BACKTRACE=1`. |
| **`dm fmt`** | `dm fmt [--check] <file.dm>...` | Format `.dm` files to canonical 2-space style (`--check` fails CI on diff). |
| **`dm fix`** | `dm fix [--dry-run] <file.dm>...` | Apply safe mechanical `FixIt` suggestions automatically. |
| **`dm doc`** | `dm doc <file.dm\|dir> [--out <dir>]` | Generate Markdown docs from `#` comments, public signatures, and contracts. |
| **`dm repl`** | `dm repl` | Interactive Demantoid REPL (`:help`, `:clear`, `:defs`, `:quit`). |
| **`dm lsp`** | `dm lsp` | Start stdio JSON-RPC 2.0 semantic Language Server (`didSave` verify, hover, inlay hints, quick fixes, formatting, rename, references, completion, go-to-definition). |

---

## 2. Complete `demantoid.toml` Manifest Schema

```toml
[package]
name = "my_service"
version = "0.1.0"
entry = "src/main.dm"

[link]
libs = ["sqlite3"]
dirs = ["/usr/local/lib"]
c_sources = ["native/helper.c"]

[verify]
verify_gate = true
specs_lock = "specs/specs.lock"

[capabilities]
enforce_pure_deps = true
http_kit = ["Net"]

[dependencies]
utils = { path = "../utils" }
http_kit = { git = "https://github.com/org/http_kit.git", tag = "v0.2.0" }
json_ext = { git = "https://github.com/org/json_ext.git", version = "^1.0.0" }
```

---

## 3. Diagnostic Code Troubleshooting Matrix

| Code | Phase | Meaning & Exact Fix |
| :--- | :--- | :--- |
| **`L0001`–`L0011`** | Lexer | Unterminated string/interpolation, invalid escape or numeric suffix. Check `\#` escaping or raw string `r#"..."#`. |
| **`P*`** | Parser | Missing `end`, unexpected token, or unsupported syntax (e.g. unary `~` → use XOR mask; postfix `?` → use prefix `try`). |
| **`D0001`–`D0006`** | Derive | Unsupported `#[derive(...)]` target or field missing required trait impl (`Eq`/`Ord`/`Hash`/`Show`/`Default`/`Clone`/`Serialize`/`Deserialize`). |
| **`T0002`** | Typeck | Undefined symbol/method. Check `import std.<domain>.<module>` or module qualification (`json.parse`). |
| **`T0020`** | Typeck | **Banned `.unwrap` / `.unwrap_err`**. Replace with `try`, `??`, `or return`, `if Some(v) = ...`, `.unwrap_or(default)`, or `match`. |
| **`T0025`** | Typeck | Infinite-size recursive `struct`/`enum`. Mark the recursive type or field with `indirect` or wrap in `Box[T]`. |
| **`M0001`** | MVS | **Use-after-move**. Value was moved via `take` (or move-only resource moved). Borrow instead, clone (if clonable), or reorder uses. |
| **`M0002` / `M0003`** | MVS | **Mutation of immutable borrow or `Shared[T]`** (including projected `mut h.field`). Pass `mut` param or mutate owned value before wrapping in `Shared.new`. |
| **`M0004`** | MVS | **Mutable aliasing** (e.g. passing same var twice as `mut`, or mutating `Pool` while holding `PoolCursor`). Use `uses(@field)` for disjoint fields or `pool.with_pair!(h1, h2)` for dual pool nodes. |
| **`M0005`** | MVS | **2nd-class view escape** (`StrView`, `Bytes`, `PoolCursor[T]`, `view struct`, `linear view struct` stored in regular `struct` or escaping scope). Convert to owned (`String` via `.to_string`) or mark container `view struct`. |
| **`M0006`** | MVS | **Moving out of `impl Drop` / borrowed field**. Use `take` on an owned binding or swap out with a replacement value. |
| **`M0010`** | Concurrency | **Data race in `task_scope`**. Outer non-sync local mutated inside `spawn` or mutated in parent while borrowed by active spawn. Move with `s.spawn(take x)`, share read-only via `Shared[T]`, or guard with `Locked[T].lock!`. |
| **`M0040`** | Concurrency | **Nested `Locked[T].lock!` (AB-BA deadlock risk)**. Unlock first lock before acquiring second, or combine coupled state into one `Locked[State]`. |
| **`M0041`** | Concurrency | **`.await` while holding `Locked[T].lock!` (executor deadlock)**. Copy/extract needed data, exit `lock!`, then `.await`. |
| **`M0042`** | Linear | **`linear view struct` silently dropped** (at scope end or early `return`). Consume via a `take` function or `{ field } = val` on every exit path. |
| **`M0043`** | Linear | **Branch-inconsistent consumption** of `linear view struct`. Consume it in both `if` and `else` (or all `match` arms), or after the branch. |
| **`W0001`** | Warning | **Unjoined `task_scope` / `async` task handle**. Call `.join` / `.await` / `.wait` (or bind to `_` only if intentional). |
| **`N0001`** | `no_alloc` | **Heap allocation inside `no_alloc` / `gpu kernel`**. Replace `String`/`Array`/`Box`/`Pool` with `StrView`/`Bytes`/`FixedArray`/`view struct`. |
| **`F*`** | FFI | Calling `extern_spec` outside `trusted(reason: "...")` (unless `safe def`), invalid C ABI layout, or missing ownership annotation under `--strict-ffi`. |
| **`V0001`–`V0015`** | Verifier | Formal proof obligation failed (`DivSafe`, overflow/`ExactCast`, loop init/preserve/`decreases`, `CallRequires`, `Ensures`, `StructInvariant`, `ProofLemma`, GPU bounds/barrier/race). Run `dm verify --suggest` & `--emit-cert`. |
| **`G*`** | GPU | Vendor-specific `dispatch gpu` (use `cap(...)` only), invalid kernel signature, or non-kernel passed to `Gpu.launch`. |
| **`C*`** | Codegen/CLI | Unknown CLI option, missing linker library (`-l`/`-L`), or unsupported target triple/feature. |

---

## 4. Runtime & Debugging Environment Variables

| Env Var | Effect |
| :--- | :--- |
| **`DM_BACKTRACE=1`** | Prints native stack traces with exact `file:line` (in `-O0`/`-g` builds) on panic, array OOB, or contract failure (exit code `101`). |
| **`DM_ALLOC_DEBUG=1`** | Activates DME debug trap checks: double-free bitmaps, quarantine poisoning, and `[DME DEBUG TRAP]` / `[DME FFI TRAP]` aborts (also enabled by `dm test --ffi-debug`). |
| **`DM_ALLOC_PROFILE=...`** | Sets runtime DME allocator profile: `balanced`, `low-footprint`, `throughput`, or `realtime`. |
| **`DM_LOG=...` / `DM_LOG_FORMAT=json`** | Controls `std.os.log` verbosity (`debug`, `info`, `warn`, `error`) and JSON structured log output. |
| **`DEMANTOID_GPU_BACKEND=cpu`** | Forces deterministic host CPU fallback for `std.gpu` / `std.ml` kernels in GPU-less CI environments. |

---

## 5. Production CI Verification Pipeline Template

```bash
# Formatting & static checks
dm fmt --check src/main.dm
dm check src/main.dm

# Formal verification, contract-integrity audit & anti-spec-gaming lock
dm verify src/main.dm --audit-specs --check-lock specs/specs.lock

# Strict FFI + supply-chain capability audit
dm audit src/main.dm --strict-ffi --check-caps --json

# Test suite with DME FFI allocator debugging & CPU GPU fallback
DEMANTOID_GPU_BACKEND=cpu dm test --ffi-debug

# Verified release build
dm build --verified -O3 --lto thin src/main.dm -o dist/app
```
