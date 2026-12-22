# Demantoid Workspace Rules

Apply these rules whenever editing or creating `.dm` files or working in a Demantoid project:

1. **Always check before finishing**: Run `dm check <file.dm>` on every modified `.dm` file. If the file contains `verified total def`, `requires`, `ensures`, or `invariant` clauses, also run `dm verify <file.dm>` and confirm Lean 4 proves all theorems with `0 sorry`. Avoid trivial tautological 1-line `verified total def`s; reserve formal contracts for real invariants (bounds, overflow/division safety, alignment, conservation, protocol framing).
2. **Preserve `no_alloc` boundaries**: In any module declaring `no_alloc`, never introduce heap allocations (`StringBuf`, `Array`, `Pool`, `String` concatenation/interpolation, or heap-allocating `std/` calls). Prefer `FixedArray`, `Str`, `Bytes`, `view struct`, and `no_alloc` stdlib modules (`std.core.bits`, `std.core.endian`, `std.core.checksum`, `std.core.mem`, `std.core.mmio`, `std.core.simd`, `std.math.decimal`), and cross-check with `dm build --target arm64` when targeting embedded/low-level code.
3. **Audit every C FFI & unsafe boundary**: Keep raw C calls inside `extern_spec("lib", ...)` and minimal `trusted(reason: "...") do ... end` blocks with concrete safety justifications. Pair every acquired C handle with `defer` or `impl Drop` (`def drop!`), wrap `RawPtr`/`CStr` in safe Demantoid structs, and run `dm audit <file.dm>` to review the TCB surface.
4. **Prefer hierarchical `std/` modules over hand-rolling**: Demantoid's standard library provides **62 hierarchical modules** across 10 domains + 3 root modules:
   - **Root**: `std.prelude` (core traits `Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error` + primitive impls), `std.error` (`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError`), `std.test` (`eq!`, `ne!`, `approx!`, `ok!`, `err!`, `BenchTimer`).
   - **`std.core.*` (`no_alloc`)**: `bits`, `endian`, `checksum`, `mem`, `mmio`, `simd` (real LLVM vector intrinsics).
   - **`std.col.*` (generic)**: `iter`, `map` (`Map[K, V]`), `set` (`Set[T]`), `deque` (`Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, `UnionFind`), `array`, `algo` (`sort![T]`, `binary_search[T]`), `range`.
   - **`std.text.*`**: `string`, `unicode` (UTF-8, case folding, NFC/NFD, graphemes), `fmt`, `regex` (Thompson NFA), `glob`.
   - **`std.io` / `std.io.*`**: `std.io` (`Reader`, `Writer`, `Seeker`, `BufReader[R]`, `BufWriter[W]`, `Cursor`), `bytes`, `fs`, `path`, `compress` (DEFLATE w/ Dynamic Huffman, Gzip, Zlib, LZ4, TAR).
   - **`std.os` / `std.os.*`**: `std.os`, `sys`, `process`, `time` (`Duration`, `Instant`, `DateTime`, TZif `TimeZone`), `cli`, `term`, `log`, `ffi`.
   - **`std.sync.*`**: `atomic`, `mutex` (`Mutex`, `RwLock`, `Locked[T]`, `OnceCell[T]`), `channel` (`Channel[T]`), `thread`, `par`, `reactor` (`PollSet`, `TimerQueue`, `CancelToken`).
   - **`std.crypto` / `std.crypto.*`**: `std.crypto` (SHA-2/3, BLAKE2s, HMAC, HKDF, PBKDF2, ChaCha20-Poly1305, AES-256-GCM, X25519, Ed25519, volatile `zeroize!`, `ct_eq?`), `rand`, `encoding`, `uuid`.
   - **`std.net` / `std.net.*`**: `std.net` (IPv4/IPv6/TCP/UDP/Unix), `dns`, `tls` (OpenSSL TLS 1.2/1.3 `TlsStream`), `url`, `http` (HTTP/HTTPS + chunked + gzip), `ws`.
   - **`std.data.*`**: `value` (`ValueArena` O(1)), `json`, `toml`, `yaml`, `csv`, `envfile`, `sqlite` (`SqlValue` w/ `Null`/`Blob`, `PreparedStmt`).
   - **`std.math` / `std.math.*`**: `std.math` (+ `Complex`), `decimal` (`no_alloc`), `bigint`, `stats`, `linalg` (SIMD-accelerated).
5. **Respect Demantoid compiler & Lean 4 invariants**:
   - Inside `verified total def`: never use `elsif` (use nested `if ... else if ... end end`), bitwise ops (`&`, `|`, `^`, `<<`, `>>`), `while`, `Float64`, or `Str`/`String`/`Array`.
   - Unary bitwise NOT `~` does not exist; use XOR masks (`x ^ 0xFFFFFFFF_u32`, `x ^ 255_u8`).
   - Use module-qualified calls (`import std.data.json` → `json.parse(...)`, or `import std.data.json as j` → `j.parse(...)`) to keep code clean and collision-free.
6. **Guard formal specifications against drift**: When a project maintains a `specs.lock` file, verify with `dm verify --check-lock specs.lock` and never weaken `requires`/`ensures` contracts without explicit user approval.
