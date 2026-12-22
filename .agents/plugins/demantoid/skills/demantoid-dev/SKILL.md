---
name: demantoid-dev
description: >-
  Develop, verify, debug, and build programs in the Demantoid language (.dm).
  Use when writing Demantoid syntax, using any of the 38 std/ modules, proving
  verified total def contracts in Lean 4, wrapping C libraries with extern_spec
  and std.ffi, building no_alloc/MVS/task_scope code, or running dm CLI commands.
---

# Demantoid Development Guide

Demantoid is a native LLVM-compiled systems & application language (**x86, x86-64, ARM32, ARM64**) combining Ruby-like ergonomics, Mutable Value Semantics (MVS) without GC or `<'a>` lifetimes, first-class C FFI, and Rattle-style Lean 4 formal verification.

For exhaustive API signatures and copy-paste patterns, load the progressive-disclosure references only when needed:
- **All 38 `std/` module APIs**: [references/stdlib.md](./references/stdlib.md)
- **Lean 4 proof recipes & C FFI wrapper guide**: [references/verification-and-ffi.md](./references/verification-and-ffi.md)

---

## 1. Core Language Syntax & Semantics

### Ruby-Style Blocks, Fields, Methods & Sigils
- Functions & short forms: `def name(x: Int64) -> Int64 ... end` or `def double(x: Int64) -> Int64 = x * 2`.
- Predicates end with `?` (`empty?`, `valid?`, `has?`); in-place mutators end with `!` (`push!`, `close!`, `sort_i64!`).
- Instance fields inside `impl` / `invariant`: `@field` (implicit `self`).
- String interpolation: `"user=#{name}, total=#{a + b}"` (escapes: `\n`, `\r`, `\t`, `\\`, `\"`, `\#`, `\0`, `\xNN`).
- Inline blocks (zero-heap, non-escaping, support `break`/`next`/`return`/`try`): `items.select { |x| x > 0 }`, `10.times do |i| ... end`.
- Suffix control flow: `return 0 if n == 0`, `next unless valid?`.
- Numeric literals & suffixes: `10_000`, `0xFF_u8`, `0b1010_u64`, `42_i32`, `3.14`.
- **No unary bitwise NOT `~`**: use XOR masks (`x ^ 0xFFFFFFFF_u32`, `x ^ 255_u8`, `x ^ 0xFFFFFFFFFFFFFFFF_u64`). Binary `&`, `|`, `^`, `<<`, `>>` work on all integer widths.

### Option, Result, Payload Enums & Error Operators
- `?` is strictly a predicate identifier suffix — **never** postfix error propagation.
- **`Option[T]` / `T?`**:
  - Constructors: `Some(val)` and `None` / `nil`.
  - Methods: `.some?`, `.none?`, `.unwrap`, `.unwrap_or(fallback)`.
  - Operators & flow: `opt ?? fallback` (lazy), `opt?.field` / `opt&.method`, `if v = opt ... else ... end`, `opt or return ...`, `match opt when Some(v) ... when None ... end`.
- **`Result[T, E]`**:
  - Constructors: `Ok(val)` and `Err(err)`.
  - Methods: `.ok?`, `.err?`, `.unwrap`, `.unwrap_or(fallback)`.
  - Prefix propagation: `val = try parse_config(raw)` (early-returns `Err(e)` running `defer` & RAII drops).
  - Fallback control: `res or return Err(e)`, `res or next`, `res or break`, `res or fallback`, or `match res when Ok(v) ... when Err(e) ... end`.
- **Enums with payloads**:
  ```ruby
  enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty
  match s
    when Shape::Circle(r)   then 3.14159 * r * r
    when Shape::Rect(w, h)  then w * h
    when Shape::Empty       then 0.0
  end
  ```

### Generics & Pure Composition (No Inheritance)
- Generic structs, functions, and impls monomorphize on demand:
  ```ruby
  struct Pair[A, B]
    first: A
    second: B
  end
  def swap[T](mut a: T, mut b: T) ... end
  impl[T] Box[T] ... end
  ```
- Traits & static monomorphization: `trait Printable; def to_s -> String; end` + `impl Printable for User ... end`.
- Dynamic dispatch when needed: `any Printable`.
- Zero-boilerplate delegation: `impl Auditable for Invoice via @audit` or `delegate :audit_tag, :bump_rev! to: @audit`.
- Lexical extensions: `extend Type ... end` with `using`.

### 5-Layer MVS Memory Safety (Zero GC, Zero `<'a>`)
1. **Owned structs & exclusive mutability**:
   - Normal `struct` owns all fields (cannot store borrowed views).
   - Parameters: `x: T` (immutable borrow), `mut x: T` (exclusive mutable borrow, no aliasing), `take x: T` (ownership move), `uses(@field)` / `uses(mut @field)` (partial borrows).
   - **Deterministic RAII (`Drop`)**: owned `String`, `StringBuf`, `Array`, `Pool`, and structs implementing `impl Drop for MyType` (`def drop!`) are deterministically dropped on scope exit unless moved via `take`/`return`. Use `defer { cleanup! }` for ad-hoc LIFO scope exit actions.
2. **Second-class views (`Str`, `Bytes`, `view struct`, `view def`)**:
   - Live on stack/registers only; lexically bounded to their source borrow without lifetime annotations.
   - `String` (24B 64-bit / 12B 32-bit, SSO + `.rodata` + free `\0`) coerces to `Str` (16B/8B copy view) automatically. `StringBuf` builds strings and `.freeze`s O(1) zero-copy.
3. **Lexical regions (`region do |arena| ... end`)**:
   - Phase-scoped bump arena (`arena.alloc_string(...)`, `arena.used`); freed deterministically at `end`.
4. **Generational pools (`Pool[T]` + `Handle[T]`)**:
   - Safe graphs/trees/parent pointers with zero cycles and zero `<'a>`: `h = pool.insert!(node)`, `pool[h]`, `pool.remove!(h)`, `pool.contains?(h)`. Stale handles are invalidated by generation increment.
5. **Structured concurrency (`task_scope`)**:
   - Spawns real OS threads (`pthreads`) that cannot outlive the lexical scope:
     ```ruby
     task_scope do |s|
       h1 = s.spawn { compute_a(x) }
       h2 = s.spawn { compute_b(y) }
       total = h1.join + h2.join
     end
     ```
   - Unjoined handles are auto-joined before exiting `task_scope`.
- **Bare-metal `no_alloc`**: Declare `no_alloc` right under `module Name` to statically forbid all heap allocations.

---

## 2. Standard Library Quick Index (`std/` — 38 Modules, 152 Lean 4 Theorems)

Import with `import std.<module>`. Always prefer `std/` over hand-rolling. See [references/stdlib.md](./references/stdlib.md) for exact signatures.

### Low-Level (`no_alloc`), Binary, Memory & C FFI (9 modules · 62 Lean 4 theorems)
| Module | Profile / Lean 4 | Key APIs |
| :--- | :---: | :--- |
| `std.prelude` | `no_alloc`-clean · 12 | Traits (`Printable`, `Describable`, `Resettable`, `Equatable`, `Comparable`, `Hashable`, `Default`); verified `even?`, `odd?`, `between?`, `in_range?`, `nonzero?`, `divisible_by?` |
| `std.bits` | `no_alloc` · 15 | `bit_popcount`/`clz`/`ctz`, rotations, `BitSet64`, `BitSet256`, verified `bits_align_up`/`down`, `bits_div_ceil_u64`, `bits_saturating_*` |
| `std.endian` | `no_alloc` · 8 | Verified `endian_pack_be/le_u16/u32`, `endian_bswap16/32/64`, `endian_read_*`, `view struct ByteReader` |
| `std.checksum` | `no_alloc` · 4 | `crc32_ieee`, `crc16_ccitt`, `adler32`, `fletcher16`, `xor_checksum` + verified step invariants |
| `std.ringbuf` | `no_alloc` · 4 | Stack `RingBuf64`, `RingBuf256`, `RingBufI64` + verified circular index math |
| `std.bytes` | zero-copy · 2 | `bytes_eq?`, `bytes_starts_with?`, `bytes_index_of`, `bytes_count`, `bytes_compare`, `bytes_hexdump` |
| `std.region` | arenas · 14 | Verified `region_align_up`/`down`/`pad_bytes`, `region_kb`/`mb`, `region_format_bytes`, `region_report` |
| `std.pool` | pools · 3 | `GraphNode`, `PoolStats`, verified `pool_slot_valid?`, `pool_next_gen`, `pool_next_cap` |
| `std.ffi` | C FFI | `ffi_null`/`null?`, `ffi_from_cstr`, `ffi_cstr_len`, `ffi_alloc`/`free`, safe `libc` wrappers (`ffi_c_strlen`/`atoi`/`abs`/`getpid`/`memcmp`) |

### Systems, CLI, IO, Configs, Encoding, Crypto, PRNG & Time (13 modules · 24 Lean 4 theorems)
| Module | Lean 4 | Key APIs |
| :--- | :---: | :--- |
| `std.io` | — | `read_text`, `write_text`, `append_text`, `remove_file`, `file_exists?`, `file_size`, `read_lines`, `write_lines`, `print_kv`, `print_divider` |
| `std.path` | — | `path_join`/`join3`, `path_dirname`, `path_basename`, `path_extname`, `path_stem`, `path_with_ext`, `path_normalize`, `path_absolute?` |
| `std.cli` | — | `cli_env_get`/`get_or`/`has?`, `cli_raw_args`, `CliArgs` + `cli_parse` (`--flag`, `-f`, `--k=v`, `--k v`, `--`, positionals) |
| `std.conf` | — | `.conf`/`.ini`/`.env` (`export K=V`), `conf_get*`/`sections`/`keys`, `env_get*`, `ConfBuilder` |
| `std.toml` | — | `toml_get_str`/`i64`/`f64`/`bool?`/`array`, `toml_tables`/`keys`, `TomlBuilder` |
| `std.yaml` | — | `yaml_get*`/`list`/`flow_list`, `YamlBuilder` |
| `std.encoding` | 6 | `hex_encode`/`encode_lower`/`decode`/`valid?`, `base64_encode`/`decode`, `base64url_encode`/`decode` |
| `std.crypto` | 2 | `fnv1a_64`/`32`, `djb2_64`, `sha256_hex`, `hmac_sha256_hex`, constant-time `ct_eq?` |
| `std.rand` | 3 | SplitMix64 `Rng` (`.seeded`, `.from_clock`, `.next_u64!`, `.next_i64_range!`, `.next_f64!`), `rand_shuffle_i64!`, `uuid_v4!` |
| `std.time` | 9 | `Duration`, monotonic `Stopwatch`, UTC `DateTime` (`utc_from_unix`/`to_unix`/`format_iso8601`), `time_now_ms`/`monotonic_ns` |
| `std.log` | 1 | `LogLevel`, structured plain/JSON `Logger`, verified `log_should_emit?` |
| `std.semver` | 3 | `SemVer`, `semver_parse`/`format`/`compare`/`satisfies?` (`^`, `~`, `>=`, `<=`, `>`, `<`, `=`) |
| `std.glob` | — | ReDoS-free iterative `glob_match?` (`*`, `?`, `[a-z]`, `[!a-z]`, `**`), `glob_filter` |

### Web, Ruby-Core, HashMap/Set, HTML/Markdown, JSON/URL/HTTP & TUI (10 modules · 29 Lean 4 theorems)
| Module | Lean 4 | Key APIs |
| :--- | :---: | :--- |
| `std.string` | 8 | Verified `ascii_*`; `str_split`/`lines`/`words`/`replace`/`ljust`/`rjust`/`center`/`chomp`/`truncate`/`snake_case`/`kebab_case`/`camel_case` |
| `std.map` | 3 | Open-addressing `StrMap`, `IntMap` (with `.inc!` tally) |
| `std.set` | — | `StrSet`, `IntSet` + `*_union`, `*_intersection`, `*_difference`, `*_subset?` |
| `std.range` | 6 | `IntRange.inclusive`/`.exclusive` (`.contains?`, `.clamp`, `.overlap?`, `.to_array`, O(1) `.sum`) |
| `std.json` | — | Strict RFC 8259 `json_valid?`, `json_type`, `json_get_*`, `json_path_raw`, `json_keys`, `JsonBuilder`, `JsonArrayBuilder` |
| `std.url` | 1 | Zero-copy `view struct UrlParts` (`url_parse`), `url_encode`/`decode`, `url_join`, `query_get*`, `QueryBuilder` |
| `std.http` | 7 | Verified `http_status_*`, `http_status_text`, `mime_from_ext`, `view struct HttpReqLine`, `HttpHeaders`, `http_cookie_get`/`set_cookie` |
| `std.html` | — | XSS-safe `html_write_escaped!`, `html_escape`/`unescape`, `HtmlBuilder` |
| `std.md` | — | XSS-safe `md_to_html`, `md_inline_to_html`, `md_headings`, `MdBuilder` |
| `std.ansi` | 4 | `ansi_bold`/`red`/`green`/..., `ansi_strip`, verified `progress_bar`, `TableBuilder` |

### Data Science, Math, Statistics, Linear Algebra, Algorithms & CSV (6 modules · 37 Lean 4 theorems)
| Module | Lean 4 | Key APIs |
| :--- | :---: | :--- |
| `std.math` | 21 | `NonZeroI64`/`NonNegI64`, verified integer kernels (`abs`/`clamp`/`safe_div`/`div_ceil`/`mod_euclid`/`midpoint`/`saturating_*`/`sum_range_fast`), `gcd`/`lcm`/`isqrt`/`is_prime?`, full `Float64` math (`sqrt`/`sin`/`cos`/`exp`/`ln`/`pow`/`lerp`/`fmt_f64`) |
| `std.array` | — | `array_min_*`/`max_*`/`avg_f64`/`sum_f64`/`product_i64`, `include?`, `index`, `take`/`drop`/`slice`, `uniq`, `concat`, `linspace`, `join_*` |
| `std.csv` | — | RFC 4180 quote-aware `csv_rows`/`parse_row`/`cell`/`get_by_header`, `csv_column_str`/`f64`/`i64`, `CsvBuilder` |
| `std.algo` | 4 | In-place `sort_i64!`/`sort_f64!`/`sort_str!`, `bsearch_i64`, `lower_bound_i64`/`upper_bound_i64`, `kth_smallest_f64`, `kadane_max_subarray`, `levenshtein_dist` |
| `std.stats` | 5 | `WelfordStats`, `Summary5`, `LinearFit`, `stat_mean`/`variance`/`stddev`/`median`/`quantile`/`iqr`/`linear_regression`/`pearson_corr`/`z_scores`/`ema`/`histogram` |
| `std.linalg` | 7 | `vec_dot`/`norm_l2`/`normalize`/`cosine_sim`/`softmax`, `ml_sigmoid`/`relu`, row-major `Matrix` (`matmul`, `transpose`, `trace`, `det_2x2`/`3x3`) |

---

## 3. Rattle / Lean 4 Formal Verification (`dm verify`)

`demantoid-verify` compiles `verified total def` functions to pure functional VIR and proves every contract inside the real **Lean 4 kernel** (`0 sorry`).

### What Proves Cleanly in Lean 4
- **Placement**: Top-level `verified total def` (not `impl` methods).
- **Supported types**: `Int`/`Int64`/`Int32`/`Int16`/`Int8`, `UInt`/`UInt64`/`UInt32`/`UInt16`/`UInt8`/`Size`/`USize`, `Bool`, `Unit`, refined aliases (`type NonZeroI64 = Int64 where self != 0`), and non-generic scalar-only `struct`s.
- **Machine bounds**: Auto-emitted for `Int`/`Int64`/`UInt`/`UInt64`/`Size`/`USize`. Narrower widths (`UInt8`/`UInt16`/`UInt32`) need explicit `requires` bounds when arithmetic relies on them.
- **Supported body forms**: Pure expressions, `let`, local/field assignments (`=`, `+=`, `-=`, `*=`, `/=`) including MVS `mut` struct transforms with `old(field)`, unguarded `return`, `+`/`-`/`*`/`/`/`%`, comparisons, `&&`/`||`/`!`/`==>`, and **`if ... else ... end`**.
- **Division safety**: Every `/` or `%` automatically generates a `_div_safe` theorem (`rhs != 0 && !(lhs == Int64::MIN && rhs == -1)`).
- **Calling verified helpers**: Any `verified total def` callee must have at least one `ensures` clause.
- **Tactics**: Discharged automatically via `omega`, `split <;> omega`, `decide`, and `grind`.

### Strictly Forbidden Inside `verified total def`
- `elsif` — rewrite as nested `if ... else if ... end end`.
- Bitwise operators (`&`, `|`, `^`, `<<`, `>>`).
- `while` loops (keep loops outside `verified total def` and prove pure step/index kernels).
- `Float64`, `Str`, `String`, `Array`.

### Anti-Spec-Gaming (`specs.lock`) & Verified Build Gate
```bash
dm verify app.dm --lock-specs specs.lock          # Proves in Lean 4 & writes SHA-256 contract hash
dm verify app.dm --check-lock specs.lock          # Fails immediately if any contract/TCB changed
dm verify app.dm --emit-lean /tmp/lean_out        # Inspect generated Lean 4 theorems
dm build --verified app.dm -o app                 # Refuses to emit binary unless Lean 4 passes
```

---

## 4. First-Class C FFI Library Wrapping

Follow this 4-step pattern (see [references/verification-and-ffi.md](./references/verification-and-ffi.md) for a full template):
1. **Match C ABI structs** with `#[repr(C)]`.
2. **Declare C symbols** with `extern_spec("lib", link: "libname")` and optional symbol aliasing `as "c_symbol"`:
   ```ruby
   import std.ffi

   #[repr(C)]
   struct Vec2C
     x: Float64
     y: Float64
   end

   extern_spec("sqlite3", link: "sqlite3")
     def open!(path: CStr, out_db: RawPtr) -> Int32 as "sqlite3_open"
     def close!(db: RawPtr) -> Int32 as "sqlite3_close"
   end
   ```
3. **Wrap `RawPtr`/`CStr` in safe Demantoid structs**: isolate calls inside minimal `trusted(reason: "...") do ... end` blocks, check `!ffi_null?(@raw)`, convert C strings with `label.as_cstr` and `ffi_from_cstr(ptr)`, and guarantee single release via `defer { handle.close! }` or `impl Drop`.
4. **Build & audit**:
   ```bash
   dm run --c-src path/to/lib.c app.dm
   dm build -L /usr/local/lib -l mylib app.dm -o app
   dm audit app.dm --json
   ```

---

## 5. Full `dm` CLI Workflow

| Command | Purpose |
| :--- | :--- |
| `dm init [name]` | Scaffold a new Demantoid project (`dm.toml`, `src/main.dm`, tests). |
| `dm parse <file.dm>...` | Lex + parse and print AST summary. |
| `dm check <file.dm>...` | Type check + MVS + view + trait + `no_alloc` verification. |
| `dm verify <file.dm> [--emit-lean dir] [--lock-specs f] [--check-lock f]` | Run real Lean 4 proofs (`0 sorry`) and check/write `specs.lock`. |
| `dm run <file.dm> [--verified] [-l lib] [-L dir] [--c-src f.c] [-- <args>...]` | Compile native binary via LLVM and execute. |
| `dm build <file.dm> [-o out] [--target x86_64\|x86\|arm64\|arm32] [--verified] [-O0..-O3] [--emit-llvm f.ll] [--emit-asm f.s] [-l lib] [-L dir] [--c-src f.c]` | Build native or cross-compiled binary/object/IR/asm. |
| `dm audit <file.dm> [--json]` | Emit TCB report (`trusted` blocks, `extern_spec` entries, `specs.lock` SHA-256). |
| `dm test [path]` | Discover and run Demantoid test suites. |
| `dm fmt [--check] <file.dm>...` | Format `.dm` files canonically (or verify formatting in CI). |
| `dm lsp` | Start stdio JSON-RPC 2.0 Language Server (diagnostics, hover, completion, go-to-definition). |

### Standard Verification Loop
1. Write or edit `.dm` code using `std/` modules and MVS idioms.
2. Run `dm check <file.dm>` (fix all type/MVS/`no_alloc` diagnostics).
3. If contracts exist, run `dm verify <file.dm>` (confirm `lean_kernel=PASS`, `0 sorry`).
4. If `extern_spec` or `trusted` exists, run `dm audit <file.dm>` to verify TCB hygiene.
5. Run `dm run <file.dm>` (or `dm run --verified <file.dm>` / `dm test`).
