# Demantoid Standard Library Reference (`std/` — 68 Hierarchical Modules)

Import modules via `import std.<domain>.<name>` (or `import std.<domain>.<name> as alias`). Prefer module-qualified calls (e.g., `json.parse(...)`, `array.chunks(...)`, `iter.range_iter(...)`).

**Builtins available without import**: `String` (owned, 24B/12B COW+SSO, mutable under `mut` via `String.new`/`String.with_capacity(n)`/`<<`/`push!`/`push_str!`/`push_byte!`/`push_char!`/`clear!`/`reserve!`/`truncate!`), `StrView` (16B/8B `Copy` 2nd-class borrowed view), `Bytes`, `Array[T]`, `FixedArray[T, N]`, `Box[T]`, `Shared[T]`, `Pool[T]`, `Handle[T]`, `PoolCursor[T]`, `Vec[T, N]` (`u8x16`..`f64x4`), `Int128`/`UInt128`, `Float16`/`BFloat16`/`Float8E4M3`/`Float8E5M2`/`Float4E2M1`/`Float4x2`, `Option[T]`, `Result[T, E]`, `File.*`, `Env.*`, `Clock.*`, `Math.*`, `Bits.*`, `Cpu.*`, `Mem.*`, `Atomic.*`, `CryptoHw.*`, `Ffi.*`, `Gpu.*`, `puts`, and `assert`.

**68 hierarchical modules** across 12 domains — proving **350+ non-trivial native theorems** in `dm verify`.

---

## 1. Root Modules (3)
- **`std.prelude`** (`no_alloc`-clean, formally verified):
  - Core traits: `Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error` + primitive impls (`Int64`, `Float64`, `String`, `StrView`, `Bytes`, `Bool`). `String.clone` is O(1) ARC.
  - Verified predicates: `even?`, `odd?`, `positive?`, `negative?`, `zero?`, `nonzero?`, `between?`, `in_range?`, `divisible_by?`.
- **`std.error`**: Portable structured errors (`IoError`, `ParseError` with line/column, `CryptoError`, `TlsError`, `DbError`).
- **`std.test`**: Native assertions (`eq!`, `ne!`, `approx!`, `ok!`, `err!`), RSpec BDD DSL (`describe`, `context`, `it`, `xit`, `pending`, `before_each`/`after_each`/`before_all`/`after_all`, `expect(...)` fluent matchers, `expect_snapshot!(name, actual)`), typed `factory` builders (`Factory.build`, `build_list`, `build_pair`), zero-overhead `#[cfg(test)]` mocks/stubs/spies/trait doubles (`allow`, `expect_call`, `mock(Trait)`), and `BenchTimer`.

---

## 2. `std.core.*` — Bare-Metal `no_alloc`, CPU, SIMD & Kernel Sync (8 modules)
- **`std.core.bits`** (`no_alloc`, verified): `popcount`/`clz`/`ctz`, `rotl`/`rotr` (`fshl`/`fshr`), `reverse64` (`RBIT`), BMI2 `pext64`/`pdep64` (`dispatch cpu`), `clmul64` (`PCLMULQDQ`/`PMULL`), `widening_mul64`, `carrying_add64`, `borrowing_sub64`, `div_rem_u128_u64`, `BitSet64`/`BitSet256`, verified alignment & saturating arithmetic.
- **`std.core.cpu`** (`no_alloc`, verified): `has_feature?`, `feature_mask` (`CPUID`/`AT_HWCAP`/`sysctl`), `spin_hint` (`pause`/`yield`), `spin_loop`, `cycles` (`rdtsc`/`CNTVCT_EL0`), verified exponential `backoff_next`.
- **`std.core.endian`** (`no_alloc`, verified): Verified BE/LE pack/unpack, byte-swaps, zero-copy `view struct ByteReader`.
- **`std.core.checksum`** (`no_alloc`, verified): `crc32_ieee` (4× unrolled), hardware-accelerated `crc32c` (SSE4.2 / ARMv8-CRC via `dispatch cpu`), `crc16_ccitt`, `adler32`, `fletcher16`, `xor_checksum`, `xxhash64`, `siphash24`.
- **`std.core.mem`** (`no_alloc`, verified): Verified alignment/budget kernels, `RingBuf`, `FixedPool64`, `PoolStats`, **`extend Int64` / `extend UInt64` byte-size units (`.kb`, `.mb`, `.gb`)**, plus `prefetch_read`/`prefetch_write`, `stream_store_u64!`/`stream_store_u128!` (`movnti`), and `stream_copy!`.
- **`std.core.mmio`** (`no_alloc`, verified): Volatile `MmioReg32`/`MmioReg64`, `compiler_fence`, `memory_barrier`, verified bitfield masks.
- **`std.core.simd`** (`no_alloc`, verified): Native LLVM SIMD (`Vec[T, N]` / `u8x16`..`f64x4`, `Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`) with `saturating do`, `.bitmask`, `.shuffle` (`PSHUFB`/`TBL`), `eq_byte_mask16`, `find_byte`, and `dot_i8x16`.
- **`std.core.sync`** (`no_alloc`, verified): Zero-OS-dependency bare-metal `SpinLock` (`#[repr(C)]`, embeddable in `static`), RAII `SpinGuard` (`impl Drop`), `OnceFlag`, and verified exponential spin backoff `next_spin_budget`.

---

## 3. `std.col.*` — Generic Collections, `Enumerable[T]` & Lazy Iterators (7 modules)
- **`std.col.iter`**:
  - `trait Iterator[T]` (`def next! -> Option[T]`).
  - **`trait Enumerable[T]`** (zero-GC default methods over `def each` + `yield`): `each_with_index`, `to_a`, `first`, `map`, `select`, `reject`, `reduce`, `inject`, `find`, `any?`, `all?`, `none?`, `count`, `count_if`, `take`, `drop`, `flat_map`, `min_by`, `max_by`.
  - Concrete iterators: `RangeIter` (`range_iter`, `range_iter_step`), `ArrayIter[T]` (`array_iter`).
  - Zero-alloc lazy adapters (`Iterator` + `Enumerable`): `TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter` (`take_iter`, `drop_iter`, `step_by_iter`, `zip_iter`, `enumerate_iter`).
- **`std.col.map`** (verified): Generic open-addressing `Map[K: Hashable + Equatable, V]` with heterogeneous `StrView` lookups on `Map[String, V]` (`m[key_view]`, `m.get(key_view)`, `key_view in m`), `.iter -> MapIter[K, V]`, `Enumerable[(K, V)]` (`for (k, v) in map`), `tally`, and `group_by`.
- **`std.col.set`**: Generic `Set[T: Hashable + Equatable]` with `.iter`, `Enumerable[T]`, and set algebra (`union`, `intersection`, `difference`, `subset?`).
- **`std.col.deque`** (verified): Generic `Deque[T]` (`.iter`, `Enumerable[T]`), `BinaryHeap[T: Comparable]`, `LruCache[K, V]`, `BitVec`, `UnionFind`.
- **`std.col.array`**: Generic `chunks[T]`, `windows[T]`, `flatten[T]`, `uniq`, `zip`, `join`, `fill`, `slice`, `concat`, `reverse_copy`.
- **`std.col.algo`** (verified): Generic `sort![T: Comparable]`, `binary_search[T]`, `lower_bound`/`upper_bound`, `prefix_sum`, `kadane_max_subarray`, `levenshtein_dist`.
- **`std.col.range`** (verified): `IntRange` (`.inclusive`, `.exclusive`, `.size`, `.contains?`, `.clamp`, `.overlap?`, O(1) `.sum`, `Enumerable[Int64]`).

---

## 4. `std.text.*` — Strings, Unicode, Formatting, Regex & Glob (5 modules)
- **`std.text.string`** (verified): Verified ASCII predicates/case ops + 29 Ruby string methods via `extend StrView` (auto-dispatched on `String` too): `split`, `split_char`, `lines`, `words`, `replace`, `replace_first`, `repeat`, `chomp`, `lstrip`, `rstrip`, `ljust`, `rjust`, `center`, `truncate`, `reverse`, `snake_case`, `kebab_case`, `camel_case`, `pascal_case`, `title_case`, `indent`, `dedent`, `count_char`, `count_substr`, `before_char`, `after_char`, `before_last`, `after_last`, `first_word`. Builtins: `.byte_len`/`.len`/`.size -> Int64`, `s[i] -> UInt8`, `s[a...b]`/`.slice_bytes(a, b) -> StrView`, `.find`/`.rfind`/`.find_char`/`.rfind_char -> Option[Int64]`, `.take_chars`.
- **`std.text.unicode`** (verified): RFC 3629 UTF-8 decoding, full case folding (Latin/Greek/Cyrillic), + 8 `extend StrView` methods (auto-dispatched on `String`): `valid_utf8?`, `char_count`, `display_width`, `graphemes`, `grapheme_count`, `codepoints`, `normalize_nfc`, `normalize_nfd`.
- **`std.text.fmt`** (verified): Unicode display-width-aware padding, banners, and formatting helpers.
- **`std.text.regex`** (verified): Linear-time Thompson NFA regex engine returning `ParseError` on invalid patterns.
- **`std.text.glob`**: ReDoS-free iterative `glob_match?` (`*`, `?`, `[a-z]`, `[!a-z]`, `**`) and `glob_filter`.

---

## 5. `std.io` & `std.io.*` — Streams, Bytes, Filesystem, Path & Compression (5 modules)
- **`std.io`** (verified): Composable `Reader`, `Writer`, `Seeker` traits + `BufReader[R]`, `BufWriter[W]`, `Cursor`.
- **`std.io.bytes`** (verified): Zero-copy `Bytes` search/compare/hexdump + `ByteBuf` (`.as_bytes` zero-copy) + LEB128 varints.
- **`std.io.fs`** (verified): RAII `File`, `read_string`, `write_string`, directory traversal, metadata, `IoError`.
- **`std.io.path`** (verified): Zero-copy `StrView` path ops (`join`, `dirname`, `basename`, `extname`, `stem`, `normalize`) + verified path-traversal guards.
- **`std.io.compress`** (verified): 100% pure-Demantoid DEFLATE (Dynamic Huffman), Gzip, Zlib, LZ4, ZIP (`zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), Zstd (`zstd_*`/`tarzst_*`), `xxh64`, and zip-slip-hardened POSIX TAR/TAR.GZ.

---

## 6. `std.os` & `std.os.*` — OS, Processes, Time, CLI, Terminal, Logging & FFI (8 modules)
- **`std.os`** (verified): Unified `env`, `args`, `cwd`, `pid`.
- **`std.os.sys`** (verified): `OwnedFd`, `Pipe`, `Mmap`, signals, verified page alignment & protection flags.
- **`std.os.process`** (verified): RAII `Command`/`Child`, stdout/stderr capture, safe `quote_arg`.
- **`std.os.time`** (verified): `Duration` + **`extend Int64` duration units (`.ns`, `.us`, `.ms`, `.sec`, `.seconds`, `.min`, `.minutes`, `.hour`, `.hours`, `.day`, `.days`)**, monotonic `Instant`, `DateTime` UTC/local, binary TZif parser (`/usr/share/zoneinfo`).
- **`std.os.cli`** (verified): `CliSpec` declarative flag/option/subcommand parser + typo suggestions.
- **`std.os.term`** (verified): ANSI styling, verified `progress_bar`, UTF-8 `TableBuilder`.
- **`std.os.log`**: Structured plain/JSON `Logger` (`log.info!`, `warn!`, `error!`, `debug!`, `info_kv!`; respects `DM_LOG`, `DM_LOG_FORMAT=json`) over `Writer`.
- **`std.os.ffi`**: Safe C FFI helpers (`ffi.CStr`, `null`, `null?`, `from_cstr`, `cstr_len`, `alloc`, `free`) + disjoint RAII wrappers (`CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle`, `OutSlot`, `DmeScopedCTracker`, `TaintedBytes`, `SandboxResult`, `run_process_sandbox`).

---

## 7. `std.sync.*` — Atomics, Locks, Channels, Threads, Parallelism & Reactor (6 modules)
- **`std.sync.atomic`** (verified): `AtomicI64`, `AtomicBool`, `AtomicU128` (`#[repr(C, align(16))]` → `CMPXCHG16B`/`CASP`), verified memory ordering.
- **`std.sync.mutex`** (verified): `Mutex`, `RwLock`, `Barrier`, `Semaphore`, scoped **`Locked[T]` (`locked.lock! do |mut v| ... end`, no `Clone` bound, `M0040`/`M0041` deadlock-checked)**, `OnceCell[T]`.
- **`std.sync.channel`** (verified): Generic `Channel[T]` (`recv_timeout!`, `select_first`) for `task_scope` & `io_scope`.
- **`std.sync.thread`** (verified): Sleep & deadline helpers.
- **`std.sync.par`** (verified): Verified chunk partitioning + `par.try_map` for parallel workloads.
- **`std.sync.reactor`** (verified): Multi-fd `PollSet`, O(log N) `TimerQueue`, `CancelToken`.

---

## 8. `std.crypto` & `std.crypto.*` — Crypto, Pure-Demantoid TLS 1.3 & X.509 (6 modules)
- **`std.crypto`** (verified): Volatile `zeroize!`, constant-time `ct_eq?`, SHA-256/384/512, SHA3-256, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-128/256-GCM (hardware AES-NI / ARMv8-AES via `dispatch cpu` + constant-time fallback), X25519, Ed25519, ECDSA/ECDH P-256, RSA PKCS#1 v1.5 & RSA-PSS.
- **`std.crypto.tls`** (verified): **OpenSSL-free pure-Demantoid native TLS 1.3** handshake, key schedule, and AEAD record layer.
- **`std.crypto.x509`** (verified): Pure-Demantoid X.509 certificate parser, ASN.1 DER/PEM decoder, and chain/hostname verification.
- **`std.crypto.rand`** (verified): OS CSPRNG + SplitMix64 `Rng` + `shuffle![T]`.
- **`std.crypto.encoding`** (verified): RFC 4648 Hex, Base64, Base64URL, Base32.
- **`std.crypto.uuid`**: UUID v4, v5, v7 generation & formatting.

---

## 9. `std.net` & `std.net.*` — Networking, DNS, TLS, URL, HTTP & WebSocket (6 modules)
- **`std.net`** (verified): IPv4/IPv6 `IpAddr`, `TcpStream`/`TcpListener`, `UdpSocket`, `UnixStream` (`Reader + Writer + Drop`), verified CIDR masks.
- **`std.net.dns`**: RFC 1035 DNS packet encoder/decoder & resolver.
- **`std.net.tls`** (verified): `TlsStream` (native TLS 1.3 / OpenSSL TLS 1.2/1.3) + RFC 8446 record codec.
- **`std.net.url`**: Zero-copy `view struct UrlParts`, URL encoding/decoding, `QueryBuilder`.
- **`std.net.http`** (verified): HTTP/HTTPS client (`http.get_json`, chunked + gzip) + `StatefulRouter[S]`/server + `HttpResponse.json` + verified status classifiers.
- **`std.net.ws`** (verified): RFC 6455 WebSocket framing & handshake.

---

## 10. `std.data.*` — Unified DOM, JSON, TOML, YAML, CSV, Envfile & SQLite3 (7 modules)
- **`std.data.value`**: O(1) `ValueArena` shared DOM (`obj_set_*`/`obj_get_*`, `null?`).
- **`std.data.json`**, **`std.data.toml`**, **`std.data.yaml`**: Strict parsers with line/column `ParseError` + builders (integrates with `#[derive(Serialize, Deserialize)]`).
- **`std.data.csv`**: RFC 4180 quote-aware streaming CSV parser & builder.
- **`std.data.envfile`**: `.env` / `.ini` / `.conf` parser & builder.
- **`std.data.sqlite`**: SQLite3 wrapper (`SqlValue` with `Null`/`Int`/`Real`/`Text`/`Blob`, RAII `PreparedStmt`, refcounted transactions).

---

## 11. `std.math` & `std.math.*` — Math, Decimal, BigInt, Stats & Linear Algebra (5 modules)
- **`std.math`** (verified): Verified integer kernels (`abs_i64`, `clamp_i64`, `safe_div`, `div_ceil_i64`, `mod_euclid`, `midpoint_i64`, `saturating_*`, `sum_range_fast`), number theory, `Float64` math, `Complex`.
- **`std.math.decimal`** (`no_alloc`, verified): Fixed-point financial `Decimal` with conservation proofs.
- **`std.math.bigint`** (verified): Arbitrary-precision `BigInt` with verified limb carry/borrow kernels.
- **`std.math.stats`** (verified): `WelfordStats`, `Summary5`, `LinearFit`, OLS, Welch, quantiles, histograms.
- **`std.math.linalg`** (verified): SIMD-accelerated `Matrix` (`Vec4f64`), LU/QR/Cholesky, FFT, ML activations.

---

## 12. `std.gpu` & `std.ml` — Vendor-Neutral GPU & Verified LLM Primitives (2 modules)
- **`std.gpu`** (verified): Vendor-neutral GPU runtime HAL (`dlopen` CUDA / ROCm / Intel Level Zero + CPU fallback), capability queries (`available?`, `device_count`, `device_name -> String`, `backend_name -> String`, `vram_bytes`, `subgroup_size`, `capability_mask`, `has_capability?(cap: StrView)`, `sync!`), RAII VRAM buffers (`GpuBufF32`, `GpuBufI32` with `.zeros`, `.from_array`, `.to_array`, `.zero!`, `impl Drop`), verified `grid_1d_for_256`, and OCP FP8/FP4x2 codecs (`to_fp8_e4m3`, `from_fp8_e4m3`, `to_fp8_e5m2`, `from_fp8_e5m2`, `to_fp4`, `from_fp4`, `pack_fp4x2`, `unpack_fp4x2_lo`, `unpack_fp4x2_hi`).
- **`std.ml`** (verified — 27 theorems): GPU-accelerated LLM building blocks — activations (`silu`, `gelu`, `relu`, `relu2`, `quick_gelu`, `swiglu`, `geglu`, `softcap`), `matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax`, `adamw_step!`, verified `gqa_kv_head`, and FP8/FP4x2 quantize/dequantize helpers.
