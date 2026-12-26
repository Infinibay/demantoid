# Demantoid Standard Library Master Plan (`std/`)

> [!NOTE]
> **Historical Design Blueprint (Archived):** This document captures the early Phase 1 architecture plan when the runtime was implemented in C11 (`runtime/demantoid_rt.c`) and before monomorphized generics, Option A strings (`String` + `StrView` + `ffi.CStr`), and the hierarchical `std/` layout landed. Today, Demantoid ships a **100% pure-Rust runtime (`crates/demantoid-rt`)**, full monomorphized generics, 2 core string types (`String` with COW+SSO mutability and `StrView`), `async def` + `io_scope`/`task_scope` dual executors, `Locked[T].lock!`, `#[alias]`, the `T0020` `.unwrap` ban, and **67 hierarchical `std/` modules (67/67 formally verified, 350+ proved theorems)** including pure-Demantoid native TLS 1.3 (`std.crypto.tls` + `std.crypto.x509`), expanded `std.crypto` (SHA-384, AES-128-GCM, P-256, RSA PKCS#1 v1.5 & RSA-PSS), and expanded `std.io.compress` (ZIP, Bzip2, Zstd, `xxh64`), validated across **32 runnable programs**. See [README.md](../README.md) and [docs/spec.md](spec.md) for current ground truth.

> **Status:** Historical Phase 1 Blueprint (Superseded by `crates/demantoid-rt` + hierarchical `std/`)
> **Scope:** Compiler/Runtime Primitives + Standard Library Modules + Native Pure-Rust Formal Verification + Phase 3 Optimization  
> **Compiler Reality Baseline:** `demantoid-typeck`, `demantoid-verify` (native pure-Rust exact LIA + GMI + Bitwise + MVS), `demantoid-codegen-llvm` (LLVM 23, `x86_64`/`x86`/`arm64`/`arm32`/`riscv64`/`wasm32`), `runtime/demantoid_rt.c` (C11)

---

## 0. Compiler & Verifier Ground Truth (Mandatory Author Constraints)

Every Phase 2 author MUST follow these exact facts verified directly against the compiler source:

1. **Concrete Types Only in Codegen:** Generic structs (`struct Foo[T]`) and generic free functions (`def f[T](...)`) are skipped by `demantoid-codegen-llvm`; only **trait-polymorphic** free functions (`def f(x: Printable)`) monomorphize. `extend` blocks are typechecked only (not emitted). Use concrete structs (`Matrix`, `StrMap`, `RingBuf256`, `Rng`, `Duration`) and concrete free functions.
2. **Enums & Error Returns:** `enum` lowers to C-style `i32` tags (no tagged-union payloads yet); `Some`/`Ok`/`Err` constructors are not emitted yet. Return concrete structs (`SemVer`, `UrlParts`), tuples `(Bool, Int64)`, `*_or(fallback)` helpers, `Bool` success flags, or sentinel values (`-1` / `""`).
3. **Global Symbol Namespace:** All top-level `def` (both `pub` and private!) across imported modules flatten into `@dm_fn_<name>`. **Every new top-level `def` (public AND private) MUST be module-prefixed** (e.g., `bits_*`, `endian_*`, `path_*`, `stat_*`, `vec_*`, `mat_*`) to guarantee zero symbol collisions. All existing `pub def` signatures from the original 14 `std/*.dm` files MUST remain 100% backwards-compatible with `programs/01..10`.
4. **No Unary Bitwise NOT (`~`):** `UnaryOp` has `!`, `-`, `try`, `take`, `mut` — NOT `~`. Use XOR masks (`x ^ 0xFFFFFFFF_u32`, `x ^ 255_u8`, `x ^ 0xFFFFFFFFFFFFFFFF_u64`). Binary `&`, `|`, `^`, `<<`, `>>` work natively on all integer widths.
5. **Array Block Semantics:** `arr.map { |x| ... }` preserves `elem_ty` (same output element type as input). `arr[i] = v` mutates in place; `Array[T].with_capacity(n)` pre-allocates; `FixedArray[T, N]` fields in a struct are automatically zero-initialized by `Struct.new(...)` even if omitted.
6. **Native Formal Verifier (`demantoid-verify`) Exact Rules:**
   - Only **top-level `verified total def`** (not `impl` methods) are verified by the native pure-Rust contract prover.
   - Supported types: `Int`/`Int64`/`Int32`/`Int16`/`Int8`, `UInt`/`UInt64`/`UInt32`/`UInt16`/`UInt8`/`Size`/`USize`, `Bool`, `Unit`, refined `type Alias = Int64/UInt64 where ...`, inline `where` refinements, and non-generic scalar-only `struct`s.
   - Machine bounds are auto-emitted for `Int`/`Int64` and `UInt`/`UInt64`/`Size`/`USize`. Narrower types (`UInt8`, `UInt16`, `UInt32`) need explicit `requires` bounds if arithmetic depends on them.
   - Supported body constructs: pure expressions, `let`, local/field assignments (`=`, `+=`, `-=`, `*=`, `/=`) including MVS `mut` struct transforms with `old(...)`, guarded & unguarded `return`, arithmetic (`+`, `-`, `*`, `/`, `%`), **bitwise ops (`&`, `|`, `^`, `<<`, `>>`)**, comparisons, chained comparisons, boolean ops (`&&`, `||`, `!`, `==>`), ternary, `in`/`not in`, `cfg with { ... }`, `{ a, b } = pair`, `if ... elsif ... else ... end`, and `match`/`case` (including Or & Range patterns).
   - **Outside `verified total def`:** `while`/`for` loops, `Float64`, `StrView`/`String`/`Array`.
   - Every `/` or `%` automatically generates a division-safety obligation (`rhs != 0 && !(lhs == I64_MIN && rhs == -1)`).
   - Every `ensures` and call-site `requires` obligation is discharged natively in pure Rust (exact LIA + GMI + bitwise reasoning) with concrete counterexamples on failure.

---

## Section 1: Developer Pain Points & Solutions Matrix

### 1.1 Cross-Domain Pain Points & Solutions

| Domain | Concrete Developer Pain Points | Demantoid Stdlib Solution | Memory / Safety Profile |
| :--- | :--- | :--- | :--- |
| **Low-Level / Embedded / OS / Binary Protocols** | No bit manipulation (`popcount`, `clz`/`ctz`, rotations, power-of-2, bitsets); no endianness pack/unpack or zero-copy binary cursors; no CRC/checksums; `RingBuf` copy-pasted in user code; no `Bytes` search/hexdump; no alignment/saturating math; `pool.dm`/`region.dm` are minimal stubs. | `std/bits.dm`, `std/endian.dm`, `std/checksum.dm`, `std/ringbuf.dm`, `std/bytes.dm`, upgraded `std/prelude.dm`, `std/region.dm`, `std/pool.dm`. | **`no_alloc` first**, stack `FixedArray`, 2nd-class `view struct ByteReader` (0 heap, 0 `<'a>`), formally verified bounds/alignment/pack/ring-index math. |
| **Mid-Level / Backend / CLI / Security / DevOps** | Manual `'/'` path string slicing; no CLI flag/arg/env parsing; no leveled structured logger; no Hex/Base64 encoding (hex duplicated inside `url.dm`); no FNV-1a/SHA-256/HMAC-SHA256/constant-time compare; no seedable PRNG or UUID v4; no wall/monotonic clock, `Duration`, `Stopwatch`, or UTC ISO-8601 date math; no `SemVer` or ReDoS-free `glob`; missing `File.append`/`remove`/`size`; config parser bugs (`.env export`, TOML escaping, YAML/CONF `.downcase` allocs). | `std/path.dm`, `std/encoding.dm`, `std/crypto.dm`, `std/rand.dm`, `std/time.dm`, `std/cli.dm`, `std/log.dm`, `std/semver.dm`, `std/glob.dm`, upgraded `std/io.dm`, `std/conf.dm`, `std/toml.dm`, `std/yaml.dm`. | Zero-copy `StrView` path/config views, constant-time `ct_eq?`, iterative ReDoS-free `glob_match?`, O(1) Howard Hinnant civil calendar, formally verified duration/hex/base64/semver math. |
| **High-Level / Web / Desktop / Ruby-Core** | **#1 Ruby gap:** no `HashMap` or `Set`; missing Ruby `String` staples (`split`, `lines`, `words`, `replace`, `ljust`/`rjust`/`center`, `chomp`, `truncate`, `snake_case`/`camel_case`, `rindex_of`, `casecmp?`); no `Range` type; no HTTP status/headers/cookies/MIME; no XSS-safe HTML escaping/builder; no ANSI terminal colors/tables/progress bars; `json_valid?` accepts garbage; `md.dm` XSS bugs; `url_host` `#` bug. | `std/map.dm`, `std/set.dm`, `std/range.dm`, `std/http.dm`, `std/html.dm`, `std/ansi.dm`, upgraded `std/string.dm`, `std/json.dm`, `std/md.dm`, `std/url.dm`. | Pure-Demantoid open-addressing `StrMap`/`IntMap`/`StrSet`/`IntSet`, zero-copy `view struct UrlParts` & `HttpReqLine`, XSS-safe `HtmlBuilder`/`md_to_html`, formally verified HTTP/Range/ASCII/Progress math. |
| **Data Science / Numeric / ML / Algorithms** | Zero `Float64` math (`sqrt`, `sin`/`cos`, `exp`/`ln`, `pow`, `floor`/`ceil`/`round`, `str.to_f64`); `sum_range` is O(N) loop; no sorting or binary search; no descriptive/streaming stats (Welford variance/stddev, quantiles, correlation, linear regression, moving averages, histograms); no `Vec`/`Matrix` linear algebra (dot, norms, cosine similarity, softmax/sigmoid/relu, matmul, transpose, det); `csv_cell`/`csv_get_by_header` allocate every row of the entire file and break on quoted newlines. | `std/algo.dm`, `std/stats.dm`, `std/linalg.dm`, upgraded `std/math.dm`, `std/array.dm`, `std/csv.dm`. | Single-pass Welford stats, flat contiguous row-major `Matrix` (`Array[Float64]`), zero-copy CSV row scanning + typed column extraction, formally verified indexing/midpoint/bucket bounds. |

### 1.2 Audit & Remediation Plan for Existing 14 `std/*.dm` Modules

| Module | Owner | Critical Bugs / Perf Flaws Fixed | Key Ergonomic Upgrades |
| :--- | :--- | :--- | :--- |
| `std/prelude.dm` | `std-lowlevel` | Predicates lack `ensures` theorems for formal verification. | Add `Comparable`, `Hashable`, `Default` traits; verified `in_range?`, `nonzero?`, `divisible_by?` + `ensures` on existing predicates. |
| `std/region.dm` | `std-lowlevel` | 1-function stub. | Verified `region_align_up`, `region_align_down`, `region_pad_bytes`, `kb_bytes`, `mb_bytes`, `region_format_bytes`. |
| `std/pool.dm` | `std-lowlevel` | Minimal stub (`GraphNode` only). | Keep `GraphNode` intact; add verified `pool_slot_valid?`, `pool_next_gen`, `pool_next_cap`, `PoolStats`. |
| `std/io.dm` | `std-systems` | `print_divider(width <= 0)` underflows `size_t` and heap-allocates; missing basic FS ops. | Guard `width <= 0` & print fixed 64-byte static dash chunks (0 heap allocs); add `append_text`, `remove_file`, `file_size`, `read_lines`, `write_lines`, `warn_msg`, `error_msg`. |
| `std/conf.dm` | `std-systems` | `conf_get_bool?` heap-allocates via `.downcase`; `.env` `export K=V` unsupported; `conf_has?` false on `k=""`. | Zero-alloc `.casecmp?` bool check; strip optional `export ` in `.env`; key-presence scan for `conf_has?`; add `conf_sections`, `conf_keys`, `env_get_i64`, `env_get_bool?`, `ConfBuilder.set_bool!`. |
| `std/toml.dm` | `std-systems` | `TomlBuilder.set_str!` doesn't escape `"`/`\`; `toml_get_array` breaks on `\"` inside quotes. | Proper escaping in `TomlBuilder.set_str!` & `\"` handling in `toml_get_array`; add `toml_get_f64`, `toml_get_str_or`, `toml_tables`, `toml_keys`, `TomlBuilder.set_f64!`/`comment!`. |
| `std/yaml.dm` | `std-systems` | `yaml_get_bool?` heap-allocates via `.downcase`; `yaml_unquote` skips escapes. | Zero-alloc `.casecmp?`; proper unescape; add `yaml_get_f64`, `yaml_get_or`, `yaml_get_flow_list`, `YamlBuilder.set_i64!`/`set_bool!`. |
| `std/string.dm` | `std-web` | `pad_left_str` mis-sizes capacity when `pad.size > 1`; `section_banner` does 2 heap allocs. | Fix `pad_left_str` capacity (`text.size + missing * pad.size`); single mutable `String` in `section_banner`; add full Ruby string suite + verified ASCII predicates/conversions. |
| `std/json.dm` | `std-web` | `json_valid?` accepts garbage (`"garbage"`, `"{123}"`); `json_escape` misses control chars `< 0x20`; `JsonBuilder` allocates 2 temp Strings per KV. | Real recursive/iterative strict JSON syntax validator; control-char `\u00XX` escape; zero-temp-alloc `json_write_escaped!`; add `json_get_f64`, `json_get_str_or`, `json_get_i64_or`, `json_is_null?`, `json_type`, `json_keys`, `JsonBuilder.kv_f64!`, `JsonArrayBuilder`. |
| `std/md.dm` | `std-web` | **XSS bug:** inline `**`/`*`/`` ` ``/`[]()` and fenced code blocks don't HTML-escape `<`, `>`, `&`, `"`; `md_to_html` allocates per line. | Use `std/html.dm`'s `html_write_escaped!` everywhere; zero-temp-alloc `md_write_inline_html!`; add H4–H6, ordered lists, `~~strike~~`, code `class="language-..."`, `md_headings`, `MdBuilder.h3!`/`quote!`/`hr!`. |
| `std/url.dm` | `std-web` | `url_host("https://x.com#f")` leaks `#f`; 5 separate scans to parse URL. | Stop `url_host` at `#` too; add single-pass zero-copy `view struct UrlParts` + `url_parse`; add `url_hostname`, `url_port`, `query_get_decoded`, `QueryBuilder`, `url_join`; verify `url_is_unreserved?`. |
| `std/math.dm` | `std-datasci` | `sum_range` is O(N) loop; zero `Float64` math. | O(1) `sum_range` + verified `div_ceil_i64`, `mod_euclid`, `midpoint_i64`, `saturating_add_i64`, `saturating_sub_i64`, `sum_range_fast`; add `factorial`, `binomial`, `is_prime?` + full `Float64` math suite. |
| `std/array.dm` | `std-datasci` | `array_min_i64`/`max` return `0` on empty; `range_array` doesn't pre-size; `join_strings` guesses capacity. | Pre-size `range_array`; exact 2-pass `join_strings`; add `*_or`, `array_min_f64`/`max_f64`/`sum_f64`, `include?`, `index`, `take`, `drop`, `slice`, `uniq`, `concat`, `zip`, `fill_f64`, `linspace`, `join_f64`. |
| `std/csv.dm` | `std-datasci` | `csv_rows` splits inside `"quoted\nfields"`; `csv_cell`/`csv_get_by_header` allocate every row; `csv_quote` does 4 passes; `csv_join_row` allocates per field. | Quote-aware RFC 4180 row scanning; zero-copy line scan in `csv_cell`/`csv_get_by_header`; single-pass `csv_quote` + `csv_write_quoted!`; add `csv_headers`, `csv_row_count`, `csv_column_str`, `csv_column_f64`, `csv_column_i64`, `csv_join_row_with`, `CsvBuilder`. |

---

## Section 2: Minimal Compiler & Runtime Primitives Needed

> **Design Principle:** Keep compiler/runtime changes **tiny, surgical, C11-portable across `x86_64`/`x86`/`arm64`/`arm32`, and zero-ABI-risk**. This single prerequisite patch (~200 lines C11 + ~220 lines LLVM codegen + ~50 lines typeck) lands BEFORE the 4 stdlib workers start.

### 2.1 Critical Compiler Bugfixes (Must Land First!)

1. **`crates/demantoid-codegen-llvm/src/lib.rs` — `parse_int_literal` high-bit hex fix (3 lines):**
   - Currently `i64::from_str_radix(hex, 16).ok()` fails for `>= 0x8000000000000000` (e.g., FNV-1a basis `0xcbf29ce484222325_u64`, SplitMix64 `0x9e3779b97f4a7c15_u64`, SHA-256/CRC64 masks) and silently emits `0`!
   - Fix: fall back to `u64::from_str_radix(hex, 16).map(|u| u as i64)` (and same for `0b` binary literals).
2. **`crates/demantoid-codegen-llvm/src/lib.rs` — Link `-lm` on x86-64 `clang` command (1 line):**
   - Add `.arg("-lm")` in `compile_to_native` so C11 `<math.h>` functions link cleanly.
3. **`crates/demantoid-codegen-llvm/src/lib.rs` — Pass `(argc, argv)` in C `@main` wrapper (4 lines):**
   - Emit `define i32 @main(i32 %argc, ptr %argv)` calling `call void @dm_rt_init_args(i32 %argc, ptr %argv)` before `@dm_fn_main()`.
4. **`crates/demantoid-codegen-llvm/src/lib.rs` — `String.size`/`.len` & `Array.clear!` (15 lines):**
   - Expose `s.size` / `s.len` (returning `Int64`) and mutable `String` builders (`String.with_capacity`).
   - Expose `arr.clear!` via `dm_array_clear` (resets `a->len = 0` keeping capacity!).

### 2.2 New C11 Runtime Functions (`runtime/demantoid_rt.c`)

All aggregate-passing functions follow the existing portable pointer-ABI (`dm_rt_*`) so 32-bit (`x86`, `arm32`) and 64-bit (`x86_64`, `arm64`) stay ABI-identical.

| Category | C11 Runtime Symbol(s) | Exposed Demantoid Builtin Syntax | Return Type | `no_alloc` Safe? |
| :--- | :--- | :--- | :--- | :---: |
| **Float64 Math (`<math.h>`)** | `dm_f64_sqrt`, `dm_f64_sin`, `dm_f64_cos`, `dm_f64_tan`, `dm_f64_atan2`, `dm_f64_exp`, `dm_f64_ln`, `dm_f64_log2`, `dm_f64_log10`, `dm_f64_pow`, `dm_f64_floor`, `dm_f64_ceil`, `dm_f64_round`, `dm_f64_abs`, `dm_f64_fmod`, `dm_f64_is_nan`, `dm_f64_is_finite` | `Math.sqrt(x)`, `Math.sin(x)`, `Math.cos(x)`, `Math.tan(x)`, `Math.atan2(y, x)`, `Math.exp(x)`, `Math.ln(x)`, `Math.log2(x)`, `Math.log10(x)`, `Math.pow(a, b)`, `Math.floor(x)`, `Math.ceil(x)`, `Math.round(x)`, `Math.abs(x)`, `Math.fmod(a, b)`, `Math.nan?(x)`, `Math.finite?(x)` + `x.abs`/`.floor`/`.ceil`/`.round`/`.sqrt` on `Float64` | `Float64` (or `Bool` for `nan?`/`finite?`) | Yes |
| **Float64 Parse & Format** | `dm_rt_str_parse_f64(const DmStr *) -> double`<br>`dm_rt_f64_format(DmString *out, double v, int32_t prec)` | `s.to_f64` / `s.parse_f64`<br>`Math.fmt_f64(v, prec)` | `Float64`<br>`String` | `to_f64`: Yes (stack buf up to 64B)<br>`fmt_f64`: No |
| **Bitwise Hardware Ops** | `dm_u64_popcount(uint64_t) -> uint64_t`<br>`dm_u64_clz(uint64_t) -> uint64_t`<br>`dm_u64_ctz(uint64_t) -> uint64_t`<br>`dm_u64_bswap(uint64_t) -> uint64_t`<br>`dm_u32_bswap(uint32_t) -> uint32_t` | `Bits.popcount(x)`, `Bits.clz(x)`, `Bits.ctz(x)`, `Bits.bswap64(x)`, `Bits.bswap32(x)` | `UInt64` (`UInt32` for `bswap32`) | Yes |
| **Clock (`<time.h>`)** | `dm_rt_time_now_ms(void) -> int64_t`<br>`dm_rt_time_monotonic_ns(void) -> int64_t` | `Clock.now_ms`, `Clock.monotonic_ns` | `Int64` | Yes |
| **CLI Args & Env** | `dm_rt_init_args(int, char**)`<br>`dm_rt_args_count(void) -> int64_t`<br>`dm_rt_args_get(DmString *out, int64_t idx)`<br>`dm_rt_env_get(DmString *out, const DmStr *name)`<br>`dm_rt_env_has(const DmStr *name) -> bool` | `Env.args_count`, `Env.arg(i)`, `Env.get(name)`, `Env.has?(name)` | `Int64`, `String`, `String`, `Bool` | `args_count`/`has?`: Yes<br>`arg`/`get`: No |
| **File IO Extensions** | `dm_rt_file_append(const DmStr *, const DmStr *) -> int`<br>`dm_rt_file_remove(const DmStr *) -> int`<br>`dm_rt_file_size(const DmStr *) -> int64_t` | `File.append(path, content)`, `File.remove(path)`, `File.size(path)` | `Bool`, `Bool`, `Int64` | No |
| **Zero-Alloc `StrView` / `String` / `Array`** | `dm_rt_str_eq_ci(const DmStr *, const DmStr *) -> bool`<br>`dm_rt_str_rindex_of_char(const DmStr *, int32_t) -> int64_t`<br>`dm_rt_string_clear(DmString *)`<br>`dm_array_clear(DmArray *)` | `s.casecmp?(other)`, `s.rfind_char(ch)`, `s.size`/`s.len`, `arr.clear!` | `Bool`, `Option[Int64]`, `Int64`, `Unit` | `casecmp?`/`rfind_char`: Yes |

### 2.3 Why `HashMap` and `Set` Stay Pure Demantoid (No Runtime ABI Bloat)

Because `Array[T]` already supports `Array[T].with_capacity(n)`, O(1) indexed reads `arr[i]`, O(1) indexed writes `arr[i] = v`, and `arr.clear!`, implementing `StrMap`, `IntMap`, `StrSet`, and `IntSet` in pure Demantoid (`std/map.dm`, `std/set.dm`) with open-addressing linear probing + FNV-1a hashing:
- Requires **zero** new `CgTy` variants or runtime memory-management hacks,
- Is 100% MVS-safe, cross-target clean (`x86_64`/`x86`/`arm64`/`arm32`), and directly inspectable/optimizable,
- Delivers O(1) amortized `set!`/`get`/`has?`/`delete!` with automatic 2x growth at 70% load factor.

---

## Section 3: Complete Module Manifest & Disjoint File Ownership Plan

> **ZERO-OVERLAP GUARANTEE:** Every existing (14) and new (23) `std/*.dm` file and every test program `programs/11..15_*.dm` is owned by **strictly one** worker.  
> **PARALLEL INDEPENDENCE RULE:** Workers only import modules they own themselves (plus Section 2 builtins), never files owned by another Phase 2 worker.

### Ownership Summary Matrix

| Worker | Domain | Upgraded `std/*.dm` | New `std/*.dm` | Total `std/` | Test Program(s) |
| :--- | :--- | :--- | :--- | :---: | :--- |
| **`std-lowlevel`** | Low-Level / `no_alloc` / Memory | `prelude.dm`, `region.dm`, `pool.dm` (3) | `bits.dm`, `endian.dm`, `checksum.dm`, `ringbuf.dm`, `bytes.dm` (5) | **8** | `programs/11_std_lowlevel_noalloc.dm`<br>`programs/12_std_lowlevel_mem.dm` |
| **`std-systems`** | Systems / CLI / Config / Crypto / Time | `io.dm`, `conf.dm`, `toml.dm`, `yaml.dm` (4) | `path.dm`, `encoding.dm`, `crypto.dm`, `rand.dm`, `time.dm`, `cli.dm`, `log.dm`, `semver.dm`, `glob.dm` (9) | **13** | `programs/13_std_systems_devops.dm` |
| **`std-web`** | Web / Ruby-Core / Collections / TUI | `string.dm`, `json.dm`, `md.dm`, `url.dm` (4) | `map.dm`, `set.dm`, `range.dm`, `http.dm`, `html.dm`, `ansi.dm` (6) | **10** | `programs/14_std_web_ruby_core.dm` |
| **`std-datasci`** | Data Science / Math / Stats / LinAlg / Algo | `math.dm`, `array.dm`, `csv.dm` (3) | `algo.dm`, `stats.dm`, `linalg.dm` (3) | **6** | `programs/15_std_datasci_algo.dm` |
| **TOTAL** | **All 4 Domains** | **14 existing** | **23 new** | **37** | **5 new suites** (+ 10 existing regression suites) |

---

### Worker 1: `std-lowlevel` — Low-Level, `no_alloc`, Binary & Memory Primitives

1. **`std/prelude.dm`** *(upgrade; `no_alloc`-clean)*
   - Preserve: `Printable`, `Describable`, `Resettable`, `Equatable`, `even?`, `odd?`, `positive?`, `negative?`, `zero?`, `between?`, `print_printable`.
   - Add traits: `Comparable` (`def compare(other: Self) -> Int64`), `Hashable` (`def hash64 -> UInt64`), `Default` (`def default -> Self`).
   - Add verified predicates: `in_range?(x, lo, hi)` (`lo <= x && x < hi`), `nonzero?(n)`, `divisible_by?(n, d)` + `ensures` theorems on predicates.
2. **`std/bits.dm`** *(new; module has `no_alloc`)*
   - Wrapping `Bits.*` builtins & pure bitwise ops: `bit_popcount(x: UInt64) -> UInt64`, `bit_clz(x: UInt64) -> UInt64`, `bit_ctz(x: UInt64) -> UInt64`, `bit_rotl32(x: UInt32, r: UInt32) -> UInt32`, `bit_rotr32(x: UInt32, r: UInt32) -> UInt32`, `bit_rotl64(x: UInt64, r: UInt64) -> UInt64`, `bit_rotr64(x: UInt64, r: UInt64) -> UInt64`, `bit_get?(x: UInt64, pos: UInt64) -> Bool`, `bit_set(x: UInt64, pos: UInt64) -> UInt64`, `bit_clear(x: UInt64, pos: UInt64) -> UInt64`, `bit_toggle(x: UInt64, pos: UInt64) -> UInt64`, `bit_is_pow2?(x: UInt64) -> Bool`, `bit_next_pow2(x: UInt64) -> UInt64`.
   - Stack bitsets (0 heap!): `struct BitSet64` (`bits: UInt64`; `.new`, `.set!`, `.clear!`, `.toggle!`, `.has?`, `.count`, `.empty?`, `.clear_all!`, `.union`, `.intersect`) and `struct BitSet256` (`words: FixedArray[UInt64, 4]`; `.new`, `.set!`, `.clear!`, `.has?`, `.count`, `.empty?`).
   - Verified arithmetic kernels: `bits_align_up`, `bits_align_down`, `bits_div_ceil_u64`, `bits_saturating_add_u64`, `bits_saturating_sub_u64`, `bits_clamp_u64`.
3. **`std/endian.dm`** *(new; module has `no_alloc`)*
   - Verified byte-packing arithmetic: `endian_pack_be_u16`, `endian_pack_le_u16`, `endian_unpack_u16_hi`, `endian_unpack_u16_lo`, `endian_pack_be_u32`, `endian_pack_le_u32`.
   - Byte-swap & slice readers: `endian_bswap16`, `endian_bswap32`, `endian_bswap64`, `endian_read_be_u16(b: Bytes, off: Size) -> UInt16`, `endian_read_le_u16`, `endian_read_be_u32`, `endian_read_le_u32`, `endian_read_be_u64`, `endian_read_le_u64`.
   - Zero-copy binary protocol cursor: `view struct ByteReader` (`data: Bytes`, `pos: Size`) with `.from_bytes(b)`, `.remaining -> Size`, `.eof? -> Bool`, `.skip!(n)`, `.read_u8! -> UInt8`, `.read_be_u16! -> UInt16`, `.read_le_u16! -> UInt16`, `.read_be_u32! -> UInt32`, `.read_le_u32! -> UInt32`, `.read_be_u64! -> UInt64`, `.read_bytes!(n) -> Bytes`.
4. **`std/checksum.dm`** *(new; module has `no_alloc`)*
   - Checksums over `Bytes` (0 heap): `crc32_ieee(data: Bytes) -> UInt32`, `crc16_ccitt(data: Bytes) -> UInt16`, `adler32(data: Bytes) -> UInt32`, `fletcher16(data: Bytes) -> UInt16`, `xor_checksum(data: Bytes) -> UInt8`.
   - Verified step invariants: `checksum_adler_step(acc: UInt64, byte: UInt64) -> UInt64`, `checksum_fletcher_step(acc: UInt64, byte: UInt64) -> UInt64`.
5. **`std/ringbuf.dm`** *(new; module has `no_alloc`)*
   - Verified circular index math: `ringbuf_next_idx`, `ringbuf_tail_idx`, `ringbuf_free_space`, `ringbuf_can_push?`.
   - Reusable stack ring buffers (0 heap): `struct RingBuf256` (`FixedArray[UInt8, 256]`), `struct RingBuf64` (`FixedArray[UInt8, 64]`), `struct RingBufI64` (`FixedArray[Int64, 64]`) with `.new`, `.empty?`, `.full?`, `.size`, `.remaining`, `.push!`, `.pop_or_zero!`, `.peek_or_zero`, `.clear!`.
6. **`std/bytes.dm`** *(new)*
   - Zero-copy `Bytes` operations: `bytes_eq?(a: Bytes, b: Bytes) -> Bool`, `bytes_starts_with?`, `bytes_ends_with?`, `bytes_index_of(hay: Bytes, needle: UInt8) -> Int64`, `bytes_count(hay: Bytes, needle: UInt8) -> Int64`, `bytes_compare(a: Bytes, b: Bytes) -> Int64`, `bytes_hexdump(data: Bytes, width: Int64) -> String`.
   - Verified bounds: `bytes_slice_len(len, start, end_pos)`, `bytes_in_bounds?(len, idx)`.
7. **`std/region.dm`** *(upgrade)*
   - Preserve: `region_report`.
   - Add verified alignment/budget kernels: `region_align_up`, `region_align_down`, `region_pad_bytes`, `region_kb`, `region_mb`, plus `region_format_bytes(bytes: Size) -> String`.
8. **`std/pool.dm`** *(upgrade)*
   - Preserve: `GraphNode`, `GraphNode.root`, `GraphNode.child`.
   - Add verified generational-pool helpers: `pool_slot_valid?(idx, cap)`, `pool_next_gen(gen)`, `pool_next_cap(cap)`, plus `struct PoolStats` (`.utilization_pct`).
- **Test Programs:**
  - `programs/11_std_lowlevel_noalloc.dm` (declared `no_alloc`; tests `std.bits`, `std.endian`, `std.checksum`, `std.ringbuf`, `std.prelude` + cross-compilable!)
  - `programs/12_std_lowlevel_mem.dm` (tests `std.bytes`, `std.region`, `std.pool`)

---

### Worker 2: `std-systems` — Systems, CLI, IO, Configs, Encoding, Crypto, PRNG, Time & DevOps

1. **`std/io.dm`** *(upgrade)*
   - Preserve: `read_text`, `write_text`, `file_exists?`, `print_kv`, `print_divider` (fixed `<= 0` & zero-alloc chunk loop).
   - Add: `append_text(path: StrView, content: StrView) -> Bool`, `remove_file(path: StrView) -> Bool`, `file_size(path: StrView) -> Int64`, `read_lines(path: StrView) -> Array[String]`, `write_lines(path: StrView, lines: Array[String]) -> Bool`, `warn_msg(msg: StrView)`, `error_msg(msg: StrView)`.
2. **`std/conf.dm`** *(upgrade)*
   - Preserve all existing `conf_*`, `env_*`, `ConfBuilder` APIs.
   - Fix `.env` `export KEY=VAL`, zero-alloc `conf_get_bool?` using `.casecmp?`, accurate `conf_has?` even on empty string values; add `conf_sections(text: StrView) -> Array[String]`, `conf_keys(text: StrView, section: StrView) -> Array[String]`, `env_get_i64`, `env_get_bool?`, `ConfBuilder.set_bool!`.
3. **`std/toml.dm`** *(upgrade)*
   - Preserve all existing `toml_*`, `TomlBuilder` APIs.
   - Fix `TomlBuilder.set_str!` escaping and `toml_get_array` `\"` escape handling; add `toml_get_f64(text, table, key, fallback)`, `toml_get_str_or(text, table, key, fallback)`, `toml_tables(text)`, `toml_keys(text, table)`, `TomlBuilder.set_f64!`, `TomlBuilder.comment!`.
4. **`std/yaml.dm`** *(upgrade)*
   - Preserve all existing `yaml_*`, `YamlBuilder` APIs.
   - Fix `yaml_get_bool?` (zero-alloc `.casecmp?`) and `yaml_unquote` (`\"`, `\n`, `\t`); add `yaml_get_or`, `yaml_get_f64`, `yaml_get_flow_list(text, section, key) -> Array[String]`, `YamlBuilder.set_i64!`, `YamlBuilder.set_bool!`.
5. **`std/path.dm`** *(new)*
   - Ruby `Pathname`/`File` ergonomics (zero-copy `StrView` where possible!): `path_join(a: StrView, b: StrView) -> String`, `path_join3(a, b, c) -> String`, `path_dirname(p: StrView) -> StrView`, `path_basename(p: StrView) -> StrView`, `path_extname(p: StrView) -> StrView`, `path_stem(p: StrView) -> StrView`, `path_with_ext(p: StrView, ext: StrView) -> String`, `path_normalize(p: StrView) -> String`, `path_absolute?(p: StrView) -> Bool`, `path_relative?(p: StrView) -> Bool`, `path_has_ext?(p: StrView, ext: StrView) -> Bool`.
6. **`std/encoding.dm`** *(new)*
   - Verified kernels: `hex_nibble_to_ascii`, `ascii_to_hex_nibble`, `base64_encoded_len`, `base64_decoded_max_len`.
   - Hex: `hex_encode(data: Bytes) -> String`, `hex_encode_lower(data: Bytes) -> String`, `hex_decode(hex: StrView) -> String`, `hex_valid?(hex: StrView) -> Bool`.
   - Base64 (RFC 4648 std & URL-safe no-pad): `base64_encode(data: Bytes) -> String`, `base64_decode(s: StrView) -> String`, `base64url_encode(data: Bytes) -> String`, `base64url_decode(s: StrView) -> String`.
7. **`std/crypto.dm`** *(new)*
   - Non-cryptographic fast hashes: `fnv1a_64(data: Bytes) -> UInt64`, `fnv1a_32(data: Bytes) -> UInt32`, `djb2_64(data: Bytes) -> UInt64`.
   - Cryptographic hashes & MAC: `sha256_hex(data: Bytes) -> String`, `hmac_sha256_hex(key: Bytes, msg: Bytes) -> String`, `ct_eq?(a: Bytes, b: Bytes) -> Bool` (constant-time equality — never short-circuits on byte mismatch!).
   - Verified helper: `crypto_sha256_padded_len(msg_len: UInt64) -> UInt64`.
8. **`std/rand.dm`** *(new)*
   - Deterministic seedable PRNG (`struct Rng { state: UInt64 }` using SplitMix64): `Rng.seeded(seed: UInt64)`, `Rng.from_clock`, `.next_u64! -> UInt64`, `.next_i64_range!(lo: Int64, hi: Int64) -> Int64`, `.next_f64! -> Float64` (`[0.0, 1.0)`), `.next_bool! -> Bool`, `.coin_flip!(prob: Float64) -> Bool`.
   - Helpers: `rand_shuffle_i64!(mut rng: Rng, mut arr: Array[Int64])`, `uuid_v4!(mut rng: Rng) -> String` (RFC 4122 v4 `xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`).
   - Verified kernel: `rand_range_span(lo, hi)`, `rand_map_index(raw, span)`.
9. **`std/time.dm`** *(new)*
   - Verified unit conversions & calendar bounds: `time_secs_to_ms`, `time_mins_to_secs`, `time_hours_to_secs`, `time_ms_to_ns`, `time_is_leap_year?`, `time_days_in_month`.
   - `struct Duration { ms: Int64 }` (`.from_ms`, `.from_secs`, `.from_mins`, `.from_hours`, `.as_ms`, `.as_secs`, `.add`, `.sub`, `.humanize -> String`).
   - `struct Stopwatch { start_ns: Int64 }` (`.start`, `.elapsed_ns`, `.elapsed_us`, `.elapsed_ms`, `.reset!`).
   - `struct DateTime { year: Int64, month: Int64, day: Int64, hour: Int64, min: Int64, sec: Int64 }` with O(1) Howard Hinnant `utc_from_unix(secs: Int64) -> DateTime`, `utc_to_unix(dt: DateTime) -> Int64`, `utc_format_iso8601(dt: DateTime) -> String`, `time_now_ms() -> Int64`, `time_now_secs() -> Int64`, `time_monotonic_ns() -> Int64`.
10. **`std/cli.dm`** *(new)*
    - `cli_env_get(name: StrView) -> String`, `cli_env_get_or(name: StrView, fallback: StrView) -> String`, `cli_env_has?(name: StrView) -> Bool`, `cli_raw_args() -> Array[String]`.
    - `struct CliArgs { flags: Array[String], opt_keys: Array[String], opt_vals: Array[String], positionals: Array[String] }` with `cli_parse(raw: Array[String]) -> CliArgs` (handles `--flag`, `-f`, `--key=val`, `--key val`, `--` separator!), `.has_flag?(name)`, `.get_opt(name) -> String`, `.get_opt_or(name, fallback)`, `.get_opt_i64(name, fallback)`, `.positional_count`, `.positional(idx)`.
11. **`std/log.dm`** *(new)*
    - `pub enum LogLevel = Debug | Info | Warn | Error`
    - `struct Logger { name: String, min_level: Int64, json_mode: Bool }` (`Logger.new(name)`, `Logger.with_level(name, level)`, `Logger.json(name, level)`, `.format_line(level, msg) -> String`, `.format_kv(level, msg, k, v) -> String`, `.debug!(msg)`, `.info!(msg)`, `.warn!(msg)`, `.error!(msg)`).
    - Verified filter predicate: `log_should_emit?(msg_level: Int64, min_level: Int64) -> Bool`.
12. **`std/semver.dm`** *(new)*
    - `struct SemVer { major: Int64, minor: Int64, patch: Int64, valid: Bool }`
    - `semver_parse(s: StrView) -> SemVer` (supports optional `v` prefix & prerelease strip), `semver_format(v: SemVer) -> String`, `semver_compare(a: SemVer, b: SemVer) -> Int64`, `semver_satisfies?(v: SemVer, req: StrView) -> Bool` (`^`, `~`, `>=`, `<=`, `>`, `<`, `=`).
    - Verified kernel: `semver_compare_triples(a1, a2, a3, b1, b2, b3) -> Int64`, `semver_caret_compatible?(v_maj, v_min, v_pat, r_maj, r_min, r_pat) -> Bool`.
13. **`std/glob.dm`** *(new)*
    - ReDoS-free iterative matcher (O(N*M) worst case, 0 backtracking explosion!): `glob_match?(pattern: StrView, text: StrView) -> Bool` (supports `*`, `?`, `[abc]`, `[a-z]`, `[!a-z]`, `**` path globs), `glob_filter(pattern: StrView, items: Array[String]) -> Array[String]`.
- **Test Program:** `programs/13_std_systems_devops.dm`

---

### Worker 3: `std-web` — High-Level, Ruby-Core Ergonomics, HashMap/Set, Web, HTML, Markdown & TUI

1. **`std/string.dm`** *(upgrade)*
   - Preserve: `first_word`, `after_char`, `before_char`, `repeat_str`, `pad_left_str` (fixed capacity), `section_banner` (single mutable `String`), `count_char`.
   - Add verified ASCII helpers: `ascii_digit?`, `ascii_alpha?`, `ascii_alnum?`, `ascii_upper?`, `ascii_lower?`, `ascii_space?`, `ascii_to_lower`, `ascii_to_upper`.
   - Add Ruby String core: `str_split(text: StrView, sep: StrView) -> Array[String]`, `str_split_char(text: StrView, sep: Char) -> Array[String]`, `str_lines(text: StrView) -> Array[String]`, `str_words(text: StrView) -> Array[String]`, `str_replace(text: StrView, from: StrView, to: StrView) -> String`, `str_replace_first(text: StrView, from: StrView, to: StrView) -> String`, `str_ljust(text: StrView, width: Int64, pad: StrView) -> String`, `str_rjust`, `str_center`, `str_chomp(text: StrView) -> StrView`, `str_lstrip(text: StrView) -> StrView`, `str_rstrip(text: StrView) -> StrView`, `str_truncate(text: StrView, max_len: Int64, ellipsis: StrView) -> String`, `str_before_last(text: StrView, sep: Char) -> StrView`, `str_after_last(text: StrView, sep: Char) -> StrView`, `str_reverse(text: StrView) -> String`, `str_snake_case(text: StrView) -> String`, `str_kebab_case(text: StrView) -> String`, `str_camel_case(text: StrView) -> String`, `str_indent(text: StrView, spaces: Int64) -> String`.
2. **`std/map.dm`** *(new — #1 Ruby ergonomics unlock!)*
   - Pure-Demantoid open-addressing hash tables (private `map_fnv1a_64`, states: `0=empty`, `1=occupied`, `2=tombstone`, auto-grow 2x at `used * 10 >= cap * 7`):
     - `struct StrMap` (`keys: Array[String]`, `vals: Array[String]`, `states: Array[UInt8]`, `len: Int64`, `tombstones: Int64`, `cap: Int64`) — `StrMap.new`, `StrMap.with_capacity(n)`, `.set!(k: StrView, v: StrView)`, `.get(k: StrView) -> String`, `.get_or(k: StrView, fallback: StrView) -> String`, `.has?(k: StrView) -> Bool`, `.delete!(k: StrView) -> Bool`, `.size -> Int64`, `.empty? -> Bool`, `.keys -> Array[String]`, `.values -> Array[String]`, `.clear!`.
     - `struct IntMap` (`StrView -> Int64`, same Ruby API plus `.inc!(k: StrView, delta: Int64) -> Int64` for instant Ruby `tally` / word-count!).
   - Verified kernels: `map_next_cap(cap)`, `map_probe_slot(hash_mod, step, cap)`, `map_needs_grow?(used, cap)`.
3. **`std/set.dm`** *(new)*
   - Pure-Demantoid open-addressing hash sets:
     - `struct StrSet` — `StrSet.new`, `.add!(v: StrView) -> Bool`, `.has?(v: StrView) -> Bool`, `.remove!(v: StrView) -> Bool`, `.size -> Int64`, `.empty? -> Bool`, `.to_array -> Array[String]`, `.clear!`.
     - `struct IntSet` — `IntSet.new`, `.add!(v: Int64) -> Bool`, `.has?(v: Int64) -> Bool`, `.remove!(v: Int64) -> Bool`, `.size -> Int64`, `.empty? -> Bool`, `.to_array -> Array[Int64]`, `.clear!`.
     - Set algebra free functions: `strset_union`, `strset_intersection`, `strset_difference`, `strset_subset?`, `intset_union`, `intset_intersection`, `intset_difference`.
4. **`std/range.dm`** *(new)*
   - `struct IntRange { lo: Int64, hi: Int64, inclusive: Bool }` — `IntRange.inclusive(lo, hi)`, `IntRange.exclusive(lo, hi)`, `.size -> Int64`, `.empty? -> Bool`, `.contains?(x) -> Bool`, `.clamp(x) -> Int64`, `.overlap?(other: IntRange) -> Bool`, `.to_array -> Array[Int64]`, `.sum -> Int64` (O(1)!).
   - Verified kernels: `range_len_excl(lo, hi)`, `range_len_incl(lo, hi)`, `range_contains_excl?(x, lo, hi)`, `range_overlap_excl?(a_lo, a_hi, b_lo, b_hi)`, `range_sum_incl(lo, hi)`.
5. **`std/html.dm`** *(new)*
   - XSS-safe escaping: `html_write_escaped!(mut buf: String, text: StrView)` (escapes `&`, `<`, `>`, `"`, `'`), `html_escape(text: StrView) -> String`, `html_unescape(text: StrView) -> String`.
   - `struct HtmlBuilder { buf: String }` — `HtmlBuilder.new`, `.open!(tag: StrView)`, `.open_attr!(tag: StrView, attr: StrView, val: StrView)`, `.close!(tag: StrView)`, `.tag!(tag: StrView, text: StrView)`, `.tag_class!(tag: StrView, cls: StrView, text: StrView)`, `.void_tag!(tag: StrView, attrs: StrView)`, `.text!(text: StrView)`, `.raw!(html: StrView)`, `.build! -> String`.
6. **`std/md.dm`** *(upgrade; imports `std.html`)*
   - Preserve all existing `md_*` and `MdBuilder` APIs.
   - Fix XSS escaping in `md_inline_to_html` and fenced `<pre><code>` blocks via `html_write_escaped!`; refactor `md_to_html` to use zero-temp-alloc `md_write_inline_html!`; add H4–H6, ordered lists (`1. `), `~~strikethrough~~`, fenced code `class="language-..."`, `md_headings(md: StrView) -> Array[String]`, `MdBuilder.h3!`, `.quote!`, `.hr!`.
7. **`std/json.dm`** *(upgrade)*
   - Preserve all existing `json_*` and `JsonBuilder` APIs.
   - Fix `json_valid?` with strict token validation (numbers, `true`/`false`/`null`, string escapes, object `key:val` structure, array comma rules, nesting depth limit); fix `json_escape` control chars `< 0x20`; add zero-temp-alloc `json_write_escaped!(mut buf: String, val: StrView)`; add `json_get_f64(json, key, fallback)`, `json_get_str_or`, `json_get_i64_or`, `json_is_null?(json, key)`, `json_type(raw: StrView) -> StrView` (`"object"`/`"array"`/`"string"`/`"number"`/`"bool"`/`"null"`/`"invalid"`), `json_keys(json: StrView) -> Array[String]`, `JsonBuilder.kv_f64!`, and `struct JsonArrayBuilder` (`.new`, `.push_str!`, `.push_i64!`, `.push_f64!`, `.push_bool!`, `.push_null!`, `.push_raw!`, `.finish!`).
8. **`std/url.dm`** *(upgrade)*
   - Preserve all existing `url_*` and `query_*` APIs (rename private `hex_digit`/`from_hex` to `url_hex_digit`/`url_from_hex` to avoid collision with `std/encoding.dm`).
   - Fix `url_host` `#` bug; add single-pass zero-copy `view struct UrlParts { scheme: StrView, host: StrView, path: StrView, query: StrView, fragment: StrView }` + `url_parse(u: StrView) -> UrlParts`, `url_hostname(u: StrView) -> StrView`, `url_port(u: StrView) -> Int64`, `query_get_decoded(qs: StrView, key: StrView) -> String`, `url_join(base: StrView, rel: StrView) -> String`, `struct QueryBuilder` (`.new`, `.add!`, `.add_i64!`, `.build!`).
   - Verify `url_is_unreserved?(b: UInt8) -> Bool` via the native verifier!
9. **`std/http.dm`** *(new)*
   - Verified status classifiers: `http_status_class(code: Int64) -> Int64`, `http_status_info?`, `http_status_ok?`, `http_status_redirect?`, `http_status_client_error?`, `http_status_server_error?`.
   - Status & MIME tables: `http_status_text(code: Int64) -> StrView`, `mime_from_ext(ext: StrView) -> StrView`.
   - Zero-copy request/response lines: `view struct HttpReqLine { method: StrView, target: StrView, version: StrView }` + `http_parse_req_line(line: StrView) -> HttpReqLine`.
   - Case-insensitive headers: `http_header_get(raw_headers: StrView, name: StrView) -> StrView` (uses zero-alloc `.casecmp?`), `struct HttpHeaders` (`.new`, `.set!`, `.get`, `.has?`, `.format -> String`).
   - Cookies: `http_cookie_get(cookie_hdr: StrView, name: StrView) -> StrView`, `http_set_cookie(name: StrView, val: StrView, path: StrView, max_age: Int64, http_only: Bool, secure: Bool) -> String`.
10. **`std/ansi.dm`** *(new)*
    - Verified progress math: `progress_percent(done, total)`, `progress_filled_cols(done, total, width)`.
    - ANSI styling: `ansi_wrap(code: StrView, text: StrView) -> String`, `ansi_bold`, `ansi_dim`, `ansi_red`, `ansi_green`, `ansi_yellow`, `ansi_blue`, `ansi_cyan`, `ansi_magenta`, `ansi_strip(text: StrView) -> String`.
    - Progress bar: `progress_bar(done: Int64, total: Int64, width: Int64) -> String`.
    - Terminal table: `struct TableBuilder` (`.new`, `.header!(cols: Array[String])`, `.row!(cols: Array[String])`, `.render -> String` with auto-computed column widths!).
- **Test Program:** `programs/14_std_web_ruby_core.dm`

---

### Worker 4: `std-datasci` — Data Science, Float Math, Statistics, Linear Algebra, Algorithms & Tabular CSV

1. **`std/math.dm`** *(upgrade)*
   - Preserve all existing types & functions (`NonZeroI64`, `NonNegI64`, `abs_i64`, `min_i64`, `max_i64`, `clamp_i64`, `safe_div`, `sign_i64`, `gcd`, `lcm`, `pow_i64`, `isqrt`, `sum_range` — upgraded to O(1) Gauss!).
   - Add verified integer kernels: `div_ceil_i64`, `mod_euclid`, `midpoint_i64`, `saturating_add_i64`, `saturating_sub_i64`, `sum_range_fast`.
   - Add integer number theory: `math_factorial(n: Int64) -> Int64`, `math_binomial(n: Int64, k: Int64) -> Int64`, `math_is_prime?(n: Int64) -> Bool`.
   - Add `Float64` math suite (wrapping Section 2 `Math.*` builtins): `math_pi -> Float64`, `math_e -> Float64`, `math_tau -> Float64`, `sqrt_f64`, `cbrt_f64`, `sin_f64`, `cos_f64`, `tan_f64`, `atan2_f64`, `exp_f64`, `ln_f64`, `log2_f64`, `log10_f64`, `pow_f64`, `floor_f64`, `ceil_f64`, `round_f64`, `abs_f64`, `min_f64`, `max_f64`, `clamp_f64`, `lerp_f64`, `approx_eq?(a, b, eps)`, `deg_to_rad`, `rad_to_deg`, `is_nan?`, `is_finite?`, `fmt_f64(v, prec)`.
2. **`std/array.dm`** *(upgrade)*
   - Preserve: `array_min_i64`, `array_max_i64`, `array_avg_f64`, `join_i64`, `join_strings` (2-pass exact capacity), `range_array` (`with_capacity`).
   - Add Ruby collection ergonomics: `array_min_i64_or`, `array_max_i64_or`, `array_min_f64`, `array_max_f64`, `array_sum_f64`, `array_product_i64`, `array_include_i64?`, `array_include_str?`, `array_index_i64`, `array_index_str`, `array_take_i64`, `array_drop_i64`, `array_slice_i64`, `array_uniq_i64`, `array_uniq_str`, `array_concat_i64`, `array_reverse_copy_i64`, `array_fill_f64(n, val)`, `array_linspace(lo, hi, n)`, `join_f64(items, sep, prec)`.
3. **`std/csv.dm`** *(upgrade)*
   - Preserve: `csv_rows` (fixed quote-aware multiline RFC 4180!), `csv_parse_row_with`, `csv_parse_row`, `csv_cell` (zero-copy row scan!), `csv_get_by_header` (zero-copy row scan!), `csv_quote` (single-pass!), `csv_join_row` (uses `csv_write_quoted!`).
   - Add Data Science / tabular helpers: `csv_write_quoted!(mut buf: String, val: StrView)`, `csv_headers(text: StrView) -> Array[String]`, `csv_row_count(text: StrView) -> Int64`, `csv_column_str(text: StrView, col_name: StrView) -> Array[String]`, `csv_column_f64(text: StrView, col_name: StrView) -> Array[Float64]`, `csv_column_i64(text: StrView, col_name: StrView) -> Array[Int64]`, `csv_join_row_with(fields: Array[String], sep: StrView) -> String`, `struct CsvBuilder` (`.new`, `.row!(fields)`, `.build!`).
4. **`std/algo.dm`** *(new)*
   - Verified kernels: `bsearch_midpoint(lo, hi)`, `bsearch_window_len(lo, hi)`, `algo_swap_sum_preserved`.
   - Sorting (in-place iterative quicksort with median-of-3 + insertion sort cutoff for small partitions — O(N log N) average, 0 recursion stack overflow!): `sort_i64!(mut arr: Array[Int64])`, `sort_f64!(mut arr: Array[Float64])`, `sort_str!(mut arr: Array[String])`, `sorted_i64?(arr) -> Bool`, `sorted_f64?(arr) -> Bool`.
   - Searching & sequence algorithms: `bsearch_i64(arr, target) -> Int64`, `lower_bound_i64(arr, target) -> Int64`, `upper_bound_i64(arr, target) -> Int64`, `dedup_sorted_i64!(mut arr)`, `prefix_sum_i64(arr) -> Array[Int64]`, `prefix_sum_f64(arr) -> Array[Float64]`, `kth_smallest_f64(arr, k) -> Float64`, `kadane_max_subarray(arr: Array[Int64]) -> Int64`, `levenshtein_dist(a: StrView, b: StrView) -> Int64`.
5. **`std/stats.dm`** *(new; imports `std.math`, `std.algo`)*
   - Verified kernels: `stat_histogram_bucket(val, lo, hi, num_buckets)` (integer scaled), `stat_moving_avg_len(n, window)`, `stat_percentile_rank(p, n)`.
   - Single-pass Welford streaming stats: `struct WelfordStats { count: Int64, mean: Float64, m2: Float64 }` (`.new`, `.push!(x)`, `.variance`, `.sample_variance`, `.stddev`, `.sample_stddev`).
   - Descriptive statistics: `stat_mean(xs: Array[Float64]) -> Float64`, `stat_variance(xs)`, `stat_sample_variance(xs)`, `stat_stddev(xs)`, `stat_sample_stddev(xs)`, `stat_median(xs)`, `stat_quantile(xs, q: Float64)`, `stat_iqr(xs)`.
   - Summary & Regression: `struct Summary5 { count: Int64, min: Float64, q1: Float64, median: Float64, q3: Float64, max: Float64, mean: Float64, stddev: Float64 }` + `stat_summary(xs) -> Summary5`; `struct LinearFit { slope: Float64, intercept: Float64, r2: Float64 }` + `stat_linear_regression(xs, ys) -> LinearFit`; `stat_covariance(xs, ys)`, `stat_pearson_corr(xs, ys)`.
   - Feature engineering & time series: `stat_z_scores(xs) -> Array[Float64]`, `stat_min_max_scale(xs) -> Array[Float64]`, `stat_moving_avg(xs, window: Int64) -> Array[Float64]`, `stat_ema(xs, alpha: Float64) -> Array[Float64]`, `stat_histogram(xs, num_buckets: Int64) -> Array[Int64]`.
6. **`std/linalg.dm`** *(new; imports `std.math`)*
   - Verified index/shape kernels: `mat_index(r, c, rows, cols)`, `mat_total_elems(rows, cols)`, `mat_transpose_index(r, c, rows, cols)`, `mat_can_mul?(a_cols, b_rows)`.
   - Vector ops (`Array[Float64]`): `vec_zeros(n)`, `vec_dot(a, b) -> Float64`, `vec_norm_l1(a)`, `vec_norm_l2(a)`, `vec_normalize(a) -> Array[Float64]`, `vec_add(a, b)`, `vec_sub(a, b)`, `vec_scale(a, s)`, `vec_cosine_sim(a, b)`, `vec_euclidean_dist(a, b)`, `vec_argmax(a) -> Int64`, `vec_argmin(a) -> Int64`.
   - ML Activations: `ml_sigmoid(x) -> Float64`, `ml_relu(x) -> Float64`, `vec_softmax(xs: Array[Float64]) -> Array[Float64]`.
   - Dense Row-Major Matrix: `struct Matrix { rows: Int64, cols: Int64, data: Array[Float64] }` — `Matrix.zeros(rows, cols)`, `Matrix.identity(n)`, `Matrix.from_data(rows, cols, data)`, `.at(r, c) -> Float64`, `.set!(r, c, v)`, `.transpose -> Matrix`, `.trace -> Float64`, `.frobenius_norm -> Float64`, `mat_add(a, b) -> Matrix`, `mat_scale(a, s) -> Matrix`, `mat_vec_mul(m: Matrix, v: Array[Float64]) -> Array[Float64]`, `matmul(a: Matrix, b: Matrix) -> Matrix`, `mat_det_2x2(m: Matrix) -> Float64`, `mat_det_3x3(m: Matrix) -> Float64`.
- **Test Program:** `programs/15_std_datasci_algo.dm`

---

## Section 4: Native Formal Verification Plan (`dm verify`)

Every function below **MUST** carry `pub verified total def` + `requires`/`ensures` and pass `dm verify std/<file>.dm` with **`verifier=PASS`**.  
*(Reminder: keep `while` loops, `Float64`, and `StrView`/`String`/`Array` outside `verified total def` bodies; bitwise ops, `match`, `elsif`, guarded returns, `in`, `with`, and destructuring are supported natively!)*

### 4.1 `std-lowlevel` Verified Functions (~26 functions, ~40+ theorems)

| Module | `verified total def` | Formal Contract (`requires` / `ensures`) |
| :--- | :--- | :--- |
| `std/prelude.dm` | `even?(n)` | `ensures res == ((n % 2) == 0)` (auto div-safe on `% 2`) |
| `std/prelude.dm` | `odd?(n)` | `ensures res == ((n % 2) != 0)` |
| `std/prelude.dm` | `positive?(n)`, `negative?(n)`, `zero?(n)` | `ensures` exact boolean equivalence |
| `std/prelude.dm` | `between?(x, lo, hi)` | `requires lo <= hi`; `ensures res == (x >= lo && x <= hi)` |
| `std/prelude.dm` | `in_range?(x, lo, hi)` | `requires lo <= hi`; `ensures res == (x >= lo && x < hi)` |
| `std/prelude.dm` | `nonzero?(n)` | `ensures res == (n != 0)` |
| `std/prelude.dm` | `divisible_by?(n, d: NonZeroI64)` | `requires !(n == Int64::MIN && d == -1)`; `ensures res == ((n % d) == 0)` |
| `std/bits.dm` | `bits_align_down(addr, align)` | `requires align > 0 && addr <= UInt64::MAX`; `ensures res <= addr && (res % align) == 0` |
| `std/bits.dm` | `bits_align_up(addr, align)` | `requires align > 0 && addr <= UInt64::MAX - align`; `ensures res >= addr && res < addr + align && (res % align) == 0` |
| `std/bits.dm` | `bits_div_ceil_u64(a, b)` | `requires b > 0 && a <= UInt64::MAX - b`; `ensures res * b >= a && (res == 0 || (res - 1) * b < a)` |
| `std/bits.dm` | `bits_saturating_add_u64(a, b)` | `ensures res >= a && res >= b && res <= UInt64::MAX` |
| `std/bits.dm` | `bits_saturating_sub_u64(a, b)` | `ensures res <= a && (a >= b ==> res == a - b) && (a < b ==> res == 0)` |
| `std/bits.dm` | `bits_clamp_u64(x, lo, hi)` | `requires lo <= hi`; `ensures res >= lo && res <= hi` |
| `std/endian.dm` | `endian_pack_be_u16(b0, b1)` | `requires b0 <= 255 && b1 <= 255`; `ensures res <= 65535 && (res / 256) == b0 && (res % 256) == b1` |
| `std/endian.dm` | `endian_pack_le_u16(b0, b1)` | `requires b0 <= 255 && b1 <= 255`; `ensures res <= 65535 && (res % 256) == b0 && (res / 256) == b1` |
| `std/endian.dm` | `endian_unpack_u16_hi(v)` | `requires v <= 65535`; `ensures res <= 255` |
| `std/endian.dm` | `endian_unpack_u16_lo(v)` | `requires v <= 65535`; `ensures res <= 255` |
| `std/endian.dm` | `endian_pack_be_u32(b0, b1, b2, b3)` | `requires b0 <= 255 && b1 <= 255 && b2 <= 255 && b3 <= 255`; `ensures res <= 4294967295` |
| `std/endian.dm` | `endian_pack_le_u32(b0, b1, b2, b3)` | `requires b0 <= 255 && b1 <= 255 && b2 <= 255 && b3 <= 255`; `ensures res <= 4294967295` |
| `std/checksum.dm` | `checksum_adler_step(acc, byte)` | `requires acc < 65521 && byte <= 255`; `ensures res < 65521` |
| `std/checksum.dm` | `checksum_fletcher_step(acc, byte)` | `requires acc < 255 && byte <= 255`; `ensures res < 255` |
| `std/ringbuf.dm` | `ringbuf_next_idx(idx, cap)` | `requires cap > 0 && idx < cap`; `ensures res < cap` |
| `std/ringbuf.dm` | `ringbuf_tail_idx(head, len, cap)` | `requires cap > 0 && head < cap && len < cap`; `ensures res < cap` |
| `std/ringbuf.dm` | `ringbuf_free_space(len, cap)` | `requires len <= cap`; `ensures res + len == cap` |
| `std/ringbuf.dm` | `ringbuf_can_push?(len, cap)` | `requires len <= cap`; `ensures res == (len < cap)` |
| `std/bytes.dm` | `bytes_slice_len(len, start, end_pos)` | `ensures res <= len` |
| `std/bytes.dm` | `bytes_in_bounds?(len, idx)` | `ensures res == (idx < len)` |
| `std/region.dm` | `region_align_up(used, align)` | `requires align > 0 && used <= UInt64::MAX - align`; `ensures res >= used && (res % align) == 0` |
| `std/region.dm` | `region_pad_bytes(used, align)` | `requires align > 0 && used <= UInt64::MAX - align`; `ensures res < align && ((used + res) % align) == 0` |
| `std/region.dm` | `region_kb(n)`, `region_mb(n)` | `requires` overflow guard; `ensures res == n * 1024` / `n * 1048576` |
| `std/pool.dm` | `pool_slot_valid?(idx, cap)` | `ensures res == (idx < cap)` |
| `std/pool.dm` | `pool_next_gen(gen)` | `requires gen <= 4294967295`; `ensures res >= 1 && res <= 4294967295` |
| `std/pool.dm` | `pool_next_cap(cap)` | `requires cap <= 1073741824`; `ensures res >= 16 && res > cap` |

### 4.2 `std-systems` Verified Functions (~16 functions, ~25+ theorems)

| Module | `verified total def` | Formal Contract (`requires` / `ensures`) |
| :--- | :--- | :--- |
| `std/encoding.dm` | `hex_nibble_to_ascii(n)` | `requires n >= 0 && n <= 15`; `ensures (res >= 48 && res <= 57) || (res >= 65 && res <= 70)` |
| `std/encoding.dm` | `ascii_to_hex_nibble(b)` | `ensures res >= -1 && res <= 15` |
| `std/encoding.dm` | `base64_encoded_len(n)` | `requires n >= 0 && n <= 1000000000`; `ensures res >= 0 && (res % 4) == 0 && res >= n` |
| `std/encoding.dm` | `base64_decoded_max_len(n)` | `requires n >= 0 && n <= 1000000000`; `ensures res >= 0 && res <= n` |
| `std/crypto.dm` | `crypto_sha256_padded_len(msg_len)` | `requires msg_len >= 0 && msg_len <= 1000000000`; `ensures res >= msg_len + 9 && (res % 64) == 0` |
| `std/rand.dm` | `rand_range_span(lo, hi)` | `requires lo <= hi && lo >= -1000000000000 && hi <= 1000000000000`; `ensures res >= 1 && res == hi - lo + 1` |
| `std/rand.dm` | `rand_map_index(raw, span)` | `requires raw >= 0 && span > 0`; `ensures res >= 0 && res < span` |
| `std/time.dm` | `time_secs_to_ms(s)` | `requires s >= 0 && s <= 1000000000000`; `ensures res == s * 1000 && res >= s` |
| `std/time.dm` | `time_mins_to_secs(m)` | `requires m >= 0 && m <= 1000000000000`; `ensures res == m * 60` |
| `std/time.dm` | `time_hours_to_secs(h)` | `requires h >= 0 && h <= 100000000000`; `ensures res == h * 3600` |
| `std/time.dm` | `time_ms_to_ns(ms)` | `requires ms >= 0 && ms <= 1000000000000`; `ensures res == ms * 1000000` |
| `std/time.dm` | `time_is_leap_year?(y)` | `requires y >= 1 && y <= 9999`; `ensures` exact Gregorian leap-year equivalence |
| `std/time.dm` | `time_days_in_month(y, m)` | `requires y >= 1 && y <= 9999 && m >= 1 && m <= 12`; `ensures res >= 28 && res <= 31` |
| `std/log.dm` | `log_should_emit?(lvl, min_lvl)` | `ensures res == (lvl >= min_lvl)` |
| `std/semver.dm` | `semver_compare_triples(a1, a2, a3, b1, b2, b3)` | `ensures res == -1 || res == 0 || res == 1` and `(a1 == b1 && a2 == b2 && a3 == b3) ==> res == 0` |
| `std/semver.dm` | `semver_caret_compatible?(vmaj, vmin, vpat, rmaj, rmin, rpat)` | `requires vmaj >= 0 && vmin >= 0 && vpat >= 0 && rmaj >= 0 && rmin >= 0 && rpat >= 0`; `ensures (rmaj > 0 && vmaj != rmaj) ==> !res` |

### 4.3 `std-web` Verified Functions (~24 functions, ~35+ theorems)

| Module | `verified total def` | Formal Contract (`requires` / `ensures`) |
| :--- | :--- | :--- |
| `std/string.dm` | `ascii_digit?(b)`, `ascii_upper?(b)`, `ascii_lower?(b)`, `ascii_alpha?(b)`, `ascii_alnum?(b)`, `ascii_space?(b)` | Exact ASCII range postconditions |
| `std/string.dm` | `ascii_to_lower(b)` | `requires b >= 0 && b <= 255`; `ensures res >= 0 && res <= 255 && ((b >= 65 && b <= 90) ==> (res == b + 32))` |
| `std/string.dm` | `ascii_to_upper(b)` | `requires b >= 0 && b <= 255`; `ensures res >= 0 && res <= 255 && ((b >= 97 && b <= 122) ==> (res == b - 32))` |
| `std/map.dm` | `map_next_cap(cap)` | `requires cap >= 0 && cap <= 1073741824`; `ensures res >= 16 && res > cap` |
| `std/map.dm` | `map_probe_slot(base, step, cap)` | `requires cap > 0 && base >= 0 && base < cap && step >= 0 && step < cap`; `ensures res >= 0 && res < cap` |
| `std/map.dm` | `map_needs_grow?(used, cap)` | `requires cap > 0 && used >= 0 && used <= 1000000000 && cap <= 1000000000`; `ensures res == (used * 10 >= cap * 7)` |
| `std/range.dm` | `range_len_excl(lo, hi)` | `requires lo >= -1000000000000 && hi <= 1000000000000`; `ensures res >= 0 && (lo < hi ==> res == hi - lo)` |
| `std/range.dm` | `range_len_incl(lo, hi)` | `requires lo >= -1000000000000 && hi <= 1000000000000`; `ensures res >= 0 && (lo <= hi ==> res == hi - lo + 1)` |
| `std/range.dm` | `range_contains_excl?(x, lo, hi)` | `ensures res == (x >= lo && x < hi)` |
| `std/range.dm` | `range_overlap_excl?(a_lo, a_hi, b_lo, b_hi)` | `requires a_lo <= a_hi && b_lo <= b_hi`; `ensures res == (a_lo < b_hi && b_lo < a_hi)` |
| `std/range.dm` | `range_sum_incl(lo, hi)` | `requires lo >= 0 && hi >= 0 && hi <= 1000000000`; `ensures res >= 0 && (lo > hi ==> res == 0)` |
| `std/url.dm` | `url_is_unreserved?(b)` | `ensures` exact RFC 3986 unreserved byte equivalence |
| `std/http.dm` | `http_status_class(code)` | `requires code >= 100 && code <= 599`; `ensures res >= 1 && res <= 5` |
| `std/http.dm` | `http_status_info?`, `http_status_ok?`, `http_status_redirect?`, `http_status_client_error?`, `http_status_server_error?` | Exact range equivalence (`100..199`, `200..299`, `300..399`, `400..499`, `500..599`) |
| `std/ansi.dm` | `progress_percent(done, total)` | `requires done >= 0 && total > 0 && done <= 1000000000000`; `ensures res >= 0 && res <= 100` |
| `std/ansi.dm` | `progress_filled_cols(done, total, width)` | `requires done >= 0 && total > 0 && width >= 0 && done <= 1000000000 && width <= 10000`; `ensures res >= 0 && res <= width` |

### 4.4 `std-datasci` Verified Functions (~18 functions, ~30+ theorems)

| Module | `verified total def` | Formal Contract (`requires` / `ensures`) |
| :--- | :--- | :--- |
| `std/math.dm` | `abs_i64`, `min_i64`, `max_i64`, `clamp_i64`, `safe_div`, `sign_i64` | *(Preserved existing 6 verified functions!)* |
| `std/math.dm` | `div_ceil_i64(a, b)` | `requires a >= 0 && b > 0 && a <= Int64::MAX - b`; `ensures res >= 0 && res * b >= a && (res == 0 || (res - 1) * b < a)` |
| `std/math.dm` | `mod_euclid(a, b)` | `requires b > 0 && a > Int64::MIN`; `ensures res >= 0 && res < b` |
| `std/math.dm` | `midpoint_i64(a, b)` | `requires a <= b && a >= -1000000000000 && b <= 1000000000000`; `ensures res >= a && res <= b` |
| `std/math.dm` | `saturating_add_i64(a, b)` | `ensures res >= Int64::MIN && res <= Int64::MAX` |
| `std/math.dm` | `saturating_sub_i64(a, b)` | `ensures res >= Int64::MIN && res <= Int64::MAX` |
| `std/math.dm` | `sum_range_fast(lo, hi)` | `requires lo >= 0 && hi >= 0 && hi <= 1000000000`; `ensures res >= 0 && (lo > hi ==> res == 0)` |
| `std/algo.dm` | `bsearch_midpoint(lo, hi)` | `requires lo >= 0 && lo <= hi`; `ensures res >= lo && res <= hi` |
| `std/algo.dm` | `bsearch_window_len(lo, hi)` | `requires lo >= 0 && lo <= hi`; `ensures res == hi - lo && res >= 0` |
| `std/stats.dm` | `stat_histogram_bucket(scaled_pos, span, num_buckets)` | `requires scaled_pos >= 0 && span > 0 && num_buckets > 0 && scaled_pos <= 1000000000 && num_buckets <= 10000`; `ensures res >= 0 && res < num_buckets` |
| `std/stats.dm` | `stat_moving_avg_len(n, window)` | `requires n >= 0 && window > 0`; `ensures res >= 0 && res <= n && (n >= window ==> res == n - window + 1)` |
| `std/stats.dm` | `stat_percentile_rank(p, n)` | `requires p >= 0 && p <= 100 && n > 0 && n <= 1000000000`; `ensures res >= 0 && res < n` |
| `std/linalg.dm` | `mat_index(r, c, rows, cols)` | `requires rows > 0 && cols > 0 && r >= 0 && r < rows && c >= 0 && c < cols`; `ensures res >= 0 && res < rows * cols` |
| `std/linalg.dm` | `mat_transpose_index(r, c, rows, cols)` | `requires rows > 0 && cols > 0 && r >= 0 && r < rows && c >= 0 && c < cols`; `ensures res >= 0 && res < rows * cols` |
| `std/linalg.dm` | `mat_total_elems(rows, cols)` | `requires rows >= 0 && cols >= 0`; `ensures res >= 0 && res == rows * cols` |
| `std/linalg.dm` | `mat_can_mul?(a_cols, b_rows)` | `ensures res == (a_cols == b_rows && a_cols > 0)` |

**Target Total:** **~80+ `verified total def` functions** and **~130+ natively proved theorems** across the entire Demantoid Standard Library!

---

## Section 5: Phase 3 Optimization & Benchmark Checklist

Once all 37 modules pass `dm check`, `dm verify`, and `dm run` on `programs/01..15`, Phase 3 audits and optimizes hot paths:

1. **Zero-Copy `StrView` & `Bytes` Enforcement:**
   - Audit `std/path.dm`, `std/url.dm`, `std/http.dm`, `std/csv.dm`, `std/conf.dm`, `std/toml.dm`, `std/yaml.dm`, `std/json.dm`: eliminate any remaining `.to_string` or `.downcase` allocations inside read-only lookups (`conf_get_bool?`, `yaml_get_bool?`, `http_header_get`, `csv_cell`, `csv_get_by_header`).
   - Verify single-pass `url_parse(s: StrView) -> UrlParts` and `http_parse_req_line(s: StrView) -> HttpReqLine` perform 0 heap allocations.
2. **Zero-Temp-Alloc Builders & Mutable `String` Pre-Sizing:**
   - Verify `JsonBuilder`, `MdBuilder`/`md_to_html`, `CsvBuilder`/`csv_join_row`, `HtmlBuilder`, `TableBuilder` stream directly into `@buf` via `*_write_escaped!(mut buf, s)` (no intermediate `String` per field/line).
   - Verify exact or tight `String.with_capacity(...)` and `Array[T].with_capacity(...)` in `join_strings`, `range_array`, `hex_encode`, `base64_encode`, `str_replace`, `array_linspace`, `Matrix.zeros`, `matmul`.
3. **Single-Pass & Cache-Friendly Algorithms:**
   - Welford single-pass variance/stddev in `std/stats.dm` (no catastrophic cancellation, 1 pass).
   - Cache-friendly `i-k-j` loop order in `matmul` (`std/linalg.dm`) for contiguous row writes.
   - Iterative quicksort + insertion-sort cutoff (`len <= 16`) in `std/algo.dm` (no recursion overhead, O(N log N) guaranteed with median-of-3 pivot).
   - Pre-computed / fast bitwise CRC-32 IEEE and SHA-256 round loops without heap allocations per block.
4. **`no_alloc` & Multi-Target Cross-Compilation Gate:**
   - `dm check std/bits.dm std/endian.dm std/checksum.dm std/ringbuf.dm programs/11_std_lowlevel_noalloc.dm`
   - `dm build --target arm64`, `--target arm32`, `--target x86` on `programs/11_std_lowlevel_noalloc.dm` (proves embedded readiness across all 4 LLVM targets!).
   - `dm verify` on every single module listed in Section 4 (`0 sorry`).
5. **Micro-Benchmark Suite (`programs/16_stdlib_benchmarks.dm`):**
   - Measure wall/monotonic ns using `Stopwatch` (`std/time.dm`) at `-O2`/`-O3`:
     - `StrMap` 10,000 insert + 10,000 lookup ops
     - `sort_f64!` on 10,000 floats + `bsearch_i64`
     - `matmul` 64×64 dense `Matrix` multiply
     - `sha256_hex` & `crc32_ieee` throughput (MB/s)
     - `json_valid?` + `json_path_raw` & `csv_get_by_header` zero-copy throughput
     - `RingBuf256` 100,000 push/pop cycles (`no_alloc`)
