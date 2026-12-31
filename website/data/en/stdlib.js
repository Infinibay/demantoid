// Demantoid Standard Library Complete Reference (67 Modules · 12 Domains · EN)
// Auto-loaded via <script src="data/en/stdlib.js"></script>

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.en = window.DEMANTOID_I18N.en || {};
window.DEMANTOID_I18N.en.stdlib = {
  "domains": [
    {
      "id": "root",
      "label": "Root",
      "prefix": "std",
      "description": "Core traits with primitive implementations, a portable structured error hierarchy, and a native unit testing and micro-benchmarking framework."
    },
    {
      "id": "core",
      "label": "std.core.*",
      "prefix": "std.core",
      "description": "7 zero-heap no_alloc modules for systems programming, bare-metal targets, CPU introspection, cache control, hardware CRC32C, and native SIMD.",
      "noAlloc": true
    },
    {
      "id": "col",
      "label": "std.col.*",
      "prefix": "std.col",
      "description": "Monomorphized generic collections, Iterator and Enumerable with zero-GC inlined blocks, lazy adapters, sorting, and ranges."
    },
    {
      "id": "text",
      "label": "std.text.*",
      "prefix": "std.text",
      "description": "Ruby-style string utilities, full Unicode (UTF-8, case folding, NFC/NFD, graphemes), width-aware formatting, Thompson NFA regex, and glob matching."
    },
    {
      "id": "io",
      "label": "std.io.*",
      "prefix": "std.io",
      "description": "Composable Reader/Writer/Seeker traits, buffered I/O, byte buffers, RAII filesystem access, safe path handling, and pure-Demantoid DEFLATE/Gzip/Zlib/LZ4/ZIP/Bzip2/Zstd/TAR."
    },
    {
      "id": "os",
      "label": "std.os.*",
      "prefix": "std.os",
      "description": "Environment and CLI args, POSIX syscalls, RAII subprocesses, Duration and TZif timezones, declarative CLI parsing, ANSI terminal UI, logging, and C FFI."
    },
    {
      "id": "sync",
      "label": "std.sync.*",
      "prefix": "std.sync",
      "description": "C11 hardware atomics, mutexes and locks, generic channels over task_scope, data parallelism, and a multi-fd event reactor."
    },
    {
      "id": "crypto",
      "label": "std.crypto.*",
      "prefix": "std.crypto",
      "description": "Modern pure-Demantoid cryptography with volatile zeroize! and constant-time equality (SHA-2/3, BLAKE2s, HMAC, AEAD, X25519, Ed25519, P-256, RSA-PSS), native TLS 1.3, X.509/ASN.1 DER/PEM, CSPRNG, codecs, and UUIDs."
    },
    {
      "id": "net",
      "label": "std.net.*",
      "prefix": "std.net",
      "description": "RAII IPv4/IPv6/TCP/UDP/Unix sockets, DNS, TLS 1.2/1.3 via OpenSSL, zero-copy URLs, HTTP/HTTPS client and server, and RFC 6455 WebSockets."
    },
    {
      "id": "data",
      "label": "std.data.*",
      "prefix": "std.data",
      "description": "Shared O(1) ValueArena DOM across JSON, TOML, and YAML, streaming CSV, .env/.ini parsers, and a typed SQLite3 driver with RAII PreparedStmt."
    },
    {
      "id": "math",
      "label": "std.math.*",
      "prefix": "std.math",
      "description": "Verified integer kernels, number theory, Complex numbers, no_alloc financial Decimal, BigInt, Welford/OLS statistics, and SIMD linear algebra with FFT."
    },
    {
      "id": "gpu",
      "label": "std.gpu / std.ml",
      "prefix": "std.gpu",
      "description": "Vendor-neutral GPU compute compiled via LLVM 23 to PTX, AMDGCN, SPIR-V, and CPU fallback, RAII VRAM buffers, FP8/FP4 types, and LLM primitives."
    }
  ],
  "modules": [
    {
      "name": "std.prelude",
      "domain": "root",
      "sourceFile": "std/prelude.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Core value traits, primitive implementations, and verified integer predicates.",
      "summary": "Provides Demantoid's seven foundational composition traits (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`) along with built-in implementations for all core primitives (`Int64`, `UInt64`, `Float64`, `Bool`, `String`, `StrView`, `Bytes`) and safe numeric predicates.",
      "why": "Generic containers, sorting algorithms, test assertions, and structured error types all need a single, uniform contract for equality, ordering, hashing, formatting, and cloning without inheritance hierarchies or runtime reflection.",
      "when": "Import `std.prelude` whenever you implement standard traits on your own structs, constrain generic functions (`T: Hashable + Equatable`), or need shared integer predicates such as `divisible_by?` and `between?`. Skip it in strict `no_alloc` bare-metal modules since `Printable#to_s` returns owned `String`.",
      "how": "Trait dispatch is statically monomorphized at compile time with zero virtual tables by default, while `String#clone` shares immutable buffers in O(1) via atomic reference counting (COW). `divisible_by?` is formally verified with `verified total def` to guard against division by zero and `INT64_MIN / -1` overflow.",
      "types": [
        "Equatable",
        "Comparable",
        "Hashable",
        "Printable",
        "Default",
        "Clone",
        "Error"
      ],
      "functions": [
        "even?",
        "odd?",
        "positive?",
        "negative?",
        "zero?",
        "nonzero?",
        "between?",
        "in_range?",
        "divisible_by?",
        "print_printable"
      ],
      "typeDocs": {
        "Equatable": "Defines structural value equality via `equals?(other: Self) -> Bool` for generic collections and assertions.",
        "Comparable": "Defines a total ordering via `compare(other: Self) -> Int64` returning negative, zero, or positive values.",
        "Hashable": "Produces a deterministic 64-bit hash via `hash64 -> UInt64` for open-addressed maps, sets, and caches.",
        "Printable": "Formats a value into an owned human-readable `String` via `to_s -> String`.",
        "Default": "Constructs a canonical zero or neutral initial value for a type via `default -> Self`.",
        "Clone": "Creates an explicit value copy via `clone -> Self`, using O(1) ARC retention for copy-on-write strings.",
        "Error": "Common interface for structured failure types exposing a borrowed `message -> StrView` and numeric `code -> Int64`."
      },
      "fnDocs": {
        "Equatable#equals?": "Returns `true` when `self` and `other` represent equal values.",
        "Comparable#compare": "Compares `self` against `other`, returning `< 0`, `0`, or `> 0` for total ordering.",
        "Hashable#hash64": "Computes a 64-bit hash digest suitable for hash table slot placement.",
        "Printable#to_s": "Renders the receiver into a newly formatted owned `String`.",
        "Default#default": "Returns the type's canonical default instance.",
        "Clone#clone": "Duplicates the receiver according to its value or ARC copy-on-write semantics.",
        "Error#message": "Returns a zero-copy `StrView` describing the error without allocating.",
        "Error#code": "Returns an integer status or OS error code associated with the failure.",
        "even?": "Returns `true` when `n` is evenly divisible by 2.",
        "odd?": "Returns `true` when `n` is not evenly divisible by 2.",
        "positive?": "Returns `true` when `n > 0`.",
        "negative?": "Returns `true` when `n < 0`.",
        "zero?": "Returns `true` when `n == 0`.",
        "nonzero?": "Returns `true` when `n != 0`.",
        "between?": "Returns `true` when `x` lies in the closed interval `[lo, hi]`.",
        "in_range?": "Returns `true` when `x` lies in the half-open interval `[lo, hi)`.",
        "divisible_by?": "Formally verified total predicate checking `n % d == 0`, safely returning `false` on `d == 0` and avoiding `INT64_MIN / -1` overflow.",
        "print_printable": "Prints any value implementing `Printable` to standard output."
      },
      "examples": [
        {
          "title": "Implementing Prelude Traits for Custom Domain Keys",
          "caption": "Implement Equatable, Comparable, Hashable, and Printable on a struct so it works seamlessly with Map, algo.sort!, and formatting.",
          "code": "module CustomKeyExample\n\nimport std.prelude\nimport std.col.map\nimport std.col.algo\n\npub struct TenantId\n  region: Int64\n  account: Int64\nend\n\nimpl Equatable for TenantId\n  pub def equals?(other: TenantId) -> Bool\n    @region == other.region && @account == other.account\n  end\nend\n\nimpl Comparable for TenantId\n  pub def compare(other: TenantId) -> Int64\n    return @region - other.region if @region != other.region\n    @account - other.account\n  end\nend\n\nimpl Hashable for TenantId\n  pub def hash64 -> UInt64\n    (@region.to_u64 * 0x9E3779B97F4A7C15_u64) ^ @account.to_u64\n  end\nend\n\nimpl Printable for TenantId\n  pub def to_s -> String\n    \"r#{@region}:#{@account}\"\n  end\nend\n\ndef main -> Int64\n  quotas = Map[TenantId, Int64].new\n  t1 = TenantId.new(region: 2, account: 104)\n  t2 = TenantId.new(region: 1, account: 88)\n  quotas.set!(t1, 5000)\n  quotas.set!(t2, 12000)\n\n  ids = quotas.keys\n  algo.sort!(mut ids)\n  for id in ids\n    q = quotas.get_or(id, 0)\n    puts \"#{id.to_s} -> #{q} req/min\"\n  end\n  0\nend"
        },
        {
          "title": "Generic Bounds & Overflow-Safe Predicates",
          "caption": "Combine prelude trait bounds with formally verified divisibility and range checks to validate batch scheduling inputs.",
          "code": "module BatchValidation\n\nimport std.prelude\n\ndef clamp_or_warn[T: Comparable + Printable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    puts \"Below floor (#{val.to_s}), clamping to #{lo.to_s}\"\n    return lo\n  elsif val.compare(hi) > 0\n    puts \"Above ceiling (#{val.to_s}), clamping to #{hi.to_s}\"\n    return hi\n  end\n  val\nend\n\ndef valid_shard_batch?(batch_size: Int64, shards: Int64) -> Bool\n  return false if !prelude.between?(batch_size, 1, 10000)\n  return false if !prelude.positive?(shards)\n  prelude.divisible_by?(batch_size, shards)\nend\n\ndef main -> Int64\n  workers = clamp_or_warn(128, 1, 64)\n  puts \"Active workers: #{workers}\"\n  puts \"256 items across 64 shards valid? #{valid_shard_batch?(256, workers)}\"\n  puts \"Zero-shard guard safe? #{prelude.divisible_by?(256, 0)}\"\n  0\nend"
        }
      ],
      "snippet": "module CustomKeyExample\n\nimport std.prelude\nimport std.col.map\nimport std.col.algo\n\npub struct TenantId\n  region: Int64\n  account: Int64\nend\n\nimpl Equatable for TenantId\n  pub def equals?(other: TenantId) -> Bool\n    @region == other.region && @account == other.account\n  end\nend\n\nimpl Comparable for TenantId\n  pub def compare(other: TenantId) -> Int64\n    return @region - other.region if @region != other.region\n    @account - other.account\n  end\nend\n\nimpl Hashable for TenantId\n  pub def hash64 -> UInt64\n    (@region.to_u64 * 0x9E3779B97F4A7C15_u64) ^ @account.to_u64\n  end\nend\n\nimpl Printable for TenantId\n  pub def to_s -> String\n    \"r#{@region}:#{@account}\"\n  end\nend\n\ndef main -> Int64\n  quotas = Map[TenantId, Int64].new\n  t1 = TenantId.new(region: 2, account: 104)\n  t2 = TenantId.new(region: 1, account: 88)\n  quotas.set!(t1, 5000)\n  quotas.set!(t2, 12000)\n\n  ids = quotas.keys\n  algo.sort!(mut ids)\n  for id in ids\n    q = quotas.get_or(id, 0)\n    puts \"#{id.to_s} -> #{q} req/min\"\n  end\n  0\nend"
    },
    {
      "name": "std.error",
      "domain": "root",
      "sourceFile": "std/error.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Unified structured error types for I/O, parsing, networking, crypto, TLS, and SQLite.",
      "summary": "Defines Demantoid's portable, typed error hierarchy (`IoError`, `ParseError`, `NetError`, `CryptoError`, `TlsError`, `DbError`) along with their algebraic kind enums (`IoErrorKind`, `NetErrorKind`, `CryptoErrorKind`). Every error type implements `Error` and `Printable` for ergonomic propagation via `Result[T, E]` and `try`.",
      "why": "Returning raw strings or platform-specific integer `errno` codes makes error handling fragile across Linux, macOS, and BSD. Structured errors let callers match cleanly on semantic failure categories while keeping human-readable context and source coordinates.",
      "when": "Import `std.error` when writing parsers, I/O layers, network protocols, or crypto wrappers that return `Result[T, E]`, or when inspecting structured errors returned by `std.io`, `std.net`, `std.data`, and `std.crypto`. For pure bare-metal `no_alloc` code, prefer small domain enums instead because `detail` stores an owned `String`.",
      "how": "`IoError.from_errno` delegates to `dm_os_errno_to_kind` and thread-safe `strerror_r` inside audited `trusted` FFI blocks so OS error codes map portably without hardcoded Linux constants. `ParseError.at_src` scans the input slice once to compute 1-based line and column coordinates, and `io_error_kind_code` is formally verified to stay within `[0, 16]`.",
      "types": [
        "IoErrorKind",
        "IoError",
        "ParseError",
        "NetErrorKind",
        "NetError",
        "CryptoErrorKind",
        "CryptoError",
        "TlsError",
        "DbError"
      ],
      "functions": [
        "io_error_kind_code"
      ],
      "typeDocs": {
        "IoErrorKind": "Algebraic enum classifying 17 portable OS and stream I/O failure categories such as `NotFound`, `PermissionDenied`, `WouldBlock`, and `UnexpectedEof`.",
        "IoError": "Structured I/O error combining an `IoErrorKind`, raw `os_code: Int32`, and contextual `detail: String`.",
        "ParseError": "Structured parser diagnostic storing byte `offset`, 1-based `line` and `col` coordinates, and a human-readable `detail`.",
        "NetErrorKind": "Algebraic enum classifying 10 networking failures including `ConnectionRefused`, `TimedOut`, `DnsResolution`, and `InvalidAddress`.",
        "NetError": "Structured socket and networking error carrying a `NetErrorKind`, optional `os_code`, and message, convertible from `IoError`.",
        "CryptoErrorKind": "Algebraic enum distinguishing 9 cryptographic failures including `AuthFailed`, `InvalidKey`, `InvalidNonce`, `WeakKey`, and `EntropyUnavailable`.",
        "CryptoError": "Structured cryptographic error pairing a `CryptoErrorKind` with diagnostic text and helper predicates.",
        "TlsError": "Structured TLS handshake or transport error storing an underlying numeric status `os_code` and `detail` message.",
        "DbError": "Structured database error storing a `sqlite_code: Int64` and explanatory `detail` message."
      },
      "fnDocs": {
        "IoError#new_kind": "Constructs an `IoError` with a semantic `IoErrorKind` and custom detail message.",
        "IoError#invalid": "Creates an `IoErrorKind::InvalidInput` error with the given detail text.",
        "IoError#unexpected_eof": "Creates an `IoErrorKind::UnexpectedEof` error for truncated streams or packets.",
        "IoError#from_errno": "Maps a platform `errno` integer into a portable `IoError` using thread-safe `strerror_r`.",
        "IoError#from_errno_ctx": "Maps an `errno` integer into an `IoError` prefixed with caller context such as a file path.",
        "IoError#not_found?": "Returns `true` if the error kind is `IoErrorKind::NotFound`.",
        "IoError#would_block?": "Returns `true` if the operation would block on a non-blocking descriptor.",
        "IoError#timed_out?": "Returns `true` if the error kind is `IoErrorKind::TimedOut`.",
        "ParseError#at": "Creates a `ParseError` anchored at a byte offset without line/column scanning.",
        "ParseError#at_src": "Creates a `ParseError` at a byte offset and automatically computes 1-based `line` and `col` from `src`.",
        "ParseError#simple": "Creates a `ParseError` with only a message when no source offset is available.",
        "NetError#from_io": "Converts an `IoError` into the matching `NetError` kind while preserving `os_code` and detail.",
        "NetError#timed_out?": "Returns `true` when the network failure is `NetErrorKind::TimedOut`.",
        "CryptoError#auth_failed": "Constructs a `CryptoErrorKind::AuthFailed` error for AEAD tag or MAC verification failures.",
        "CryptoError#auth_failed?": "Returns `true` when the error indicates an authentication tag mismatch.",
        "TlsError#with_code": "Constructs a `TlsError` capturing an OpenSSL/TLS error code and message.",
        "DbError#of": "Constructs a `DbError` with a SQLite result code and diagnostic message.",
        "io_error_kind_code": "Formally verified total function clamping an error kind ordinal safely into `0..16`."
      },
      "examples": [
        {
          "title": "Line-and-Column Diagnostics with ParseError.at_src",
          "caption": "Validate a multi-line config snippet and emit precise line:column diagnostics using ParseError.at_src and Result.",
          "code": "module ConfigValidator\n\nimport std.prelude\nimport std.error\n\ndef parse_port_line(src: StrView) -> Result[Int64, ParseError]\n  n = src.len\n  i = 0\n  while i < n\n    ch = src.byte_at(i.to_u64)\n    if ch == 61_u8 # '='\n      val_start = i + 1\n      if val_start >= n\n        return Err(ParseError.at_src(src, val_start, \"missing port number after '='\"))\n      end\n      port = 0\n      j = val_start\n      while j < n && src.byte_at(j.to_u64) != 10_u8\n        d = src.byte_at(j.to_u64)\n        if d < 48_u8 || d > 57_u8\n          return Err(ParseError.at_src(src, j, \"expected ASCII digit in port value\"))\n        end\n        port = port * 10 + (d.to_i64 - 48)\n        j += 1\n      end\n      if port < 1 || port > 65535\n        return Err(ParseError.at_src(src, val_start, \"port out of range 1..65535\"))\n      end\n      return Ok(port)\n    end\n    i += 1\n  end\n  Err(ParseError.simple(\"no '=' key-value assignment found\"))\nend\n\ndef main -> Int64\n  bad_cfg = \"host=localhost\nport=80a0\n\"\n  match parse_port_line(bad_cfg[15...bad_cfg.len])\n    when Ok(p) then puts \"Parsed port #{p}\"\n    when Err(e)\n      puts \"Config failed at line #{e.line}, col #{e.col}: #{e.message}\"\n  end\n  0\nend"
        },
        {
          "title": "Classifying Retryable vs Fatal I/O & Network Errors",
          "caption": "Convert low-level IoError values into NetError and decide whether an operation should retry or fail fast.",
          "code": "module RetryPolicy\n\nimport std.prelude\nimport std.error\n\ndef retryable_net?(err: NetError) -> Bool\n  return true if err.timed_out?\n  match err.kind\n    when NetErrorKind::WouldBlock then true\n    when NetErrorKind::ConnectionReset then true\n    when _ then false\n  end\nend\n\ndef log_failure(err: Error)\n  puts \"[code=#{err.code}] #{err.message}\"\nend\n\ndef main -> Int64\n  io_err = IoError.new_kind(IoErrorKind::TimedOut, \"upstream socket read deadline exceeded\")\n  net_err = NetError.from_io(io_err)\n  log_failure(net_err)\n\n  if retryable_net?(net_err)\n    puts \"Scheduling exponential backoff retry\"\n  else\n    puts \"Fatal network error: #{net_err.to_s}\"\n  end\n\n  auth_err = CryptoError.auth_failed(\"Poly1305 tag mismatch on frame #42\")\n  puts \"Tampered packet? #{auth_err.auth_failed?} -> #{auth_err.to_s}\"\n  0\nend"
        }
      ],
      "snippet": "module ConfigValidator\n\nimport std.prelude\nimport std.error\n\ndef parse_port_line(src: StrView) -> Result[Int64, ParseError]\n  n = src.len\n  i = 0\n  while i < n\n    ch = src.byte_at(i.to_u64)\n    if ch == 61_u8 # '='\n      val_start = i + 1\n      if val_start >= n\n        return Err(ParseError.at_src(src, val_start, \"missing port number after '='\"))\n      end\n      port = 0\n      j = val_start\n      while j < n && src.byte_at(j.to_u64) != 10_u8\n        d = src.byte_at(j.to_u64)\n        if d < 48_u8 || d > 57_u8\n          return Err(ParseError.at_src(src, j, \"expected ASCII digit in port value\"))\n        end\n        port = port * 10 + (d.to_i64 - 48)\n        j += 1\n      end\n      if port < 1 || port > 65535\n        return Err(ParseError.at_src(src, val_start, \"port out of range 1..65535\"))\n      end\n      return Ok(port)\n    end\n    i += 1\n  end\n  Err(ParseError.simple(\"no '=' key-value assignment found\"))\nend\n\ndef main -> Int64\n  bad_cfg = \"host=localhost\nport=80a0\n\"\n  match parse_port_line(bad_cfg[15...bad_cfg.len])\n    when Ok(p) then puts \"Parsed port #{p}\"\n    when Err(e)\n      puts \"Config failed at line #{e.line}, col #{e.col}: #{e.message}\"\n  end\n  0\nend"
    },
    {
      "name": "std.test",
      "domain": "root",
      "sourceFile": "std/test.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Native unit testing assertions, RSpec-style BDD suites, matchers, and micro-benchmarks.",
      "summary": "Provides Demantoid's built-in testing and micro-benchmarking toolkit: classic assertions (`eq!`, `approx!`, `ok!`, `some!`), chainable fluent expectations (`expect`, `expect_str`, `expect_res`), extensible `Matcher[T]` types, an RSpec-style `SpecSuite` DSL (`describe!`, `context!`, `it!`, lifecycle hooks), and nanosecond `BenchTimer`.",
      "why": "Consistent failure diagnostics, scoped setup/teardown hooks, soft-failure collection inside specs, and monotonic nanosecond timing remove boilerplate from `*_test.dm` suites and performance regression checks.",
      "when": "Import `std.test` in `*_test.dm` files executed by `dm test` or in standalone benchmark harnesses. Use classic assertions (`eq!`, `ok!`) for concise fail-fast checks, or `SpecSuite` + `expect_*` when organizing nested behavioral specs with hooks and `DM_TEST_FILTER` filtering.",
      "how": "Inside a `SpecSuite#it!` block, `expect_*` records soft failures so `after_each!`/`after_all!` hooks and remaining examples still execute before `finish!` reports the colored summary and exits non-zero on failure. `BenchTimer` reads `Clock.monotonic_ns`, while `in_closed_range?` and `clamp_bench_iters` carry formal verification proofs.",
      "types": [
        "Matcher",
        "BePositiveMatcher",
        "BeEvenMatcher",
        "InRangeMatcher",
        "Expectation",
        "BoolExpectation",
        "FloatExpectation",
        "StrExpectation",
        "OptionExpectation",
        "ResultExpectation",
        "SpecFailure",
        "SpecSuite",
        "BenchTimer"
      ],
      "functions": [
        "in_closed_range?",
        "clamp_bench_iters",
        "eq!",
        "ne!",
        "approx!",
        "true!",
        "false!",
        "ok!",
        "err!",
        "some!",
        "none!",
        "fail_expectation!",
        "be_positive",
        "be_even",
        "be_in_range",
        "expect_to_match",
        "expect_not_to_match",
        "expect",
        "expect_bool",
        "expect_f64",
        "expect_str",
        "expect_opt",
        "expect_res",
        "expect_snapshot!",
        "run_specs!",
        "describe"
      ],
      "typeDocs": {
        "Matcher": "Extensible generic matcher trait (`matches?`, `failure_message`, `negated_failure_message`) for custom test predicates.",
        "BePositiveMatcher": "Built-in `Matcher[Int64]` asserting that an integer is strictly greater than zero.",
        "BeEvenMatcher": "Built-in `Matcher[Int64]` asserting that an integer is divisible by two.",
        "InRangeMatcher": "Built-in `Matcher[Int64]` asserting that an integer falls within an inclusive `[lo, hi]` interval.",
        "Expectation": "Chainable generic fluent wrapper returned by `expect(val)` supporting equality, ordering, and `to_satisfy`.",
        "BoolExpectation": "Chainable fluent wrapper for `Bool` values (`to_be_true`, `to_be_false`, `to_eq`).",
        "FloatExpectation": "Chainable fluent wrapper for `Float64` values with epsilon tolerances (`to_approx`) and NaN checks.",
        "StrExpectation": "Chainable fluent wrapper for string views supporting substring, prefix, suffix, emptiness, and length assertions.",
        "OptionExpectation": "Chainable fluent wrapper for `Option[T]` asserting `Some`, `None`, or exact inner equality.",
        "ResultExpectation": "Chainable fluent wrapper for `Result[T, E]` asserting `Ok`, `Err`, or exact `Ok` payload equality.",
        "SpecFailure": "Record storing a failing example's full hierarchical name and diagnostic failure detail.",
        "SpecSuite": "RSpec-style test runner supporting nested `describe!`/`context!`, `before_each!`/`after_each!`/`before_all!`/`after_all!` hooks, filtering, and ANSI reporting.",
        "BenchTimer": "Monotonic nanosecond micro-benchmark timer reporting total elapsed time and nanoseconds per operation."
      },
      "fnDocs": {
        "eq!": "Asserts that `actual.equals?(expected)` and prints both values via `Printable` on failure.",
        "ne!": "Asserts that `actual` is not equal to `unexpected`.",
        "approx!": "Asserts that two `Float64` values are non-NaN and within `eps` of each other.",
        "ok!": "Unwraps `Result[T, E]` on `Ok(v)` or aborts with the formatted `Err` payload.",
        "err!": "Unwraps `Result[T, E]` on `Err(e)` or aborts if the result was `Ok`.",
        "some!": "Unwraps `Option[T]` on `Some(v)` or aborts if `None`.",
        "none!": "Asserts that an `Option[T]` is `None`.",
        "expect": "Wraps any value in a chainable `Expectation[T]`.",
        "expect_f64": "Wraps a `Float64` in a `FloatExpectation` for approximate and NaN assertions.",
        "expect_str": "Wraps a `StrView` in a `StrExpectation` for prefix, suffix, substring, and length checks.",
        "expect_opt": "Wraps an `Option[T]` in an `OptionExpectation[T]`.",
        "expect_res": "Wraps a `Result[T, E]` in a `ResultExpectation[T, E]`.",
        "expect_to_match": "Evaluates a custom `Matcher[T]` against `actual` and records a failure if it does not match.",
        "be_in_range": "Constructs an `InRangeMatcher` for inclusive bounds `[lo, hi]`.",
        "run_specs!": "Creates a `SpecSuite`, runs the provided spec block, prints the summary, and fails if any example failed.",
        "SpecSuite#describe!": "Opens a named top-level or nested specification group with its own hook scope.",
        "SpecSuite#it!": "Executes a single specification example with active hooks and soft failure capture.",
        "BenchTimer#start": "Starts a monotonic nanosecond benchmark timer for `iters` iterations.",
        "BenchTimer#report": "Prints formatted milliseconds and nanoseconds per operation for the benchmark."
      },
      "examples": [
        {
          "title": "RSpec-Style SpecSuite with Fluent Expectations & Matchers",
          "caption": "Organize behavioral tests with nested describe!/context!, fluent string/result expectations, and built-in matchers.",
          "code": "module PricingSpec\n\nimport std.prelude\nimport std.test\nimport std.error\n\ndef apply_discount(cents: Int64, pct: Int64) -> Result[Int64, IoError]\n  if pct < 0 || pct > 90\n    return Err(IoError.invalid(\"discount must be 0..90\"))\n  end\n  Ok(cents - (cents * pct) / 100)\nend\n\ndef main -> Int64\n  test.run_specs! do |mut s|\n    s.describe!(\"apply_discount\") do |mut g|\n      g.context!(\"valid percentages\") do |mut c|\n        c.it!(\"reduces price accurately\") do\n          res = apply_discount(2500, 20)\n          _ = test.expect_res(res).to_be_ok.to_be_ok_eq(2000)\n          test.expect_to_match(2000, test.be_in_range(1000, 2500))\n        end\n      end\n\n      g.context!(\"invalid percentages\") do |mut c|\n        c.it!(\"rejects discounts above 90%\") do\n          res = apply_discount(2500, 95)\n          _ = test.expect_res(res).to_be_err\n          err = test.err!(res)\n          _ = test.expect_str(err.message).to_contain(\"0..90\")\n        end\n      end\n    end\n  end\n  0\nend"
        },
        {
          "title": "Micro-Benchmarking with BenchTimer & Classic Assertions",
          "caption": "Verify correctness with eq! and approx!, then time a hot loop in nanoseconds per operation with BenchTimer.",
          "code": "module HashBench\n\nimport std.prelude\nimport std.test\n\ndef fnv1a_u64(data: Bytes) -> UInt64\n  h: UInt64 = 14695981039346656037_u64\n  i: Size = 0_u64\n  while i < data.size\n    h = (h ^ data.byte_at(i).to_u64) * 1099511628211_u64\n    i += 1_u64\n  end\n  h\nend\n\ndef main -> Int64\n  payload = \"demantoid-benchmark-payload\".bytes\n  expected = fnv1a_u64(payload)\n  test.eq!(fnv1a_u64(payload), expected)\n  test.ne!(expected, 0_u64)\n\n  iters = test.clamp_bench_iters(50000)\n  timer = BenchTimer.start(\"fnv1a_u64(27B)\", iters)\n  sink: UInt64 = 0_u64\n  i = 0\n  while i < iters\n    sink = sink ^ fnv1a_u64(payload)\n    i += 1\n  end\n  timer.report\n  test.true!(timer.elapsed_ns >= 0, \"monotonic elapsed time\")\n  test.approx!(timer.ns_per_op, timer.ns_per_op, 0.001)\n  0\nend"
        }
      ],
      "snippet": "module PricingSpec\n\nimport std.prelude\nimport std.test\nimport std.error\n\ndef apply_discount(cents: Int64, pct: Int64) -> Result[Int64, IoError]\n  if pct < 0 || pct > 90\n    return Err(IoError.invalid(\"discount must be 0..90\"))\n  end\n  Ok(cents - (cents * pct) / 100)\nend\n\ndef main -> Int64\n  test.run_specs! do |mut s|\n    s.describe!(\"apply_discount\") do |mut g|\n      g.context!(\"valid percentages\") do |mut c|\n        c.it!(\"reduces price accurately\") do\n          res = apply_discount(2500, 20)\n          _ = test.expect_res(res).to_be_ok.to_be_ok_eq(2000)\n          test.expect_to_match(2000, test.be_in_range(1000, 2500))\n        end\n      end\n\n      g.context!(\"invalid percentages\") do |mut c|\n        c.it!(\"rejects discounts above 90%\") do\n          res = apply_discount(2500, 95)\n          _ = test.expect_res(res).to_be_err\n          err = test.err!(res)\n          _ = test.expect_str(err.message).to_contain(\"0..90\")\n        end\n      end\n    end\n  end\n  0\nend"
    },
    {
      "name": "std.core.bits",
      "domain": "core",
      "sourceFile": "std/core/bits.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Zero-heap hardware bit intrinsics, verified alignment math, and stack bitsets.",
      "summary": "A 100% `no_alloc` bit-manipulation toolkit exposing hardware intrinsics (`popcount`, `clz`, `ctz`, rotations, `bswap`, `bit_reverse`, BMI2 `pext64`/`pdep64`, carry-less multiply `clmul64`, 128-bit widening arithmetic), fixed-size stack bitsets (`BitSet64`, `BitSet256`), and 19 formally verified alignment and saturating-arithmetic kernels.",
      "why": "Allocators, compression codecs, cryptography, Morton Z-order indexing, and bitmap schedulers rely on branchless hardware bit instructions and overflow-free alignment math that are easy to get subtly wrong by hand.",
      "when": "Import `std.core.bits` for fixed-width bitsets (up to 64 or 256 flags), power-of-two alignment, carry-preserving multiprecision limbs, or hardware bit extraction/deposit. Choose `std.col.deque` (`BitVec`) instead when you need a dynamically sized heap bitvector exceeding 256 bits.",
      "how": "Declared `no_alloc` for zero-heap bare-metal and WASM compatibility. Core operations lower directly to LLVM intrinsics (`ctpop`, `ctlz`, `cttz`, `fshl`/`fshr`, `bitreverse`, `PCLMULQDQ`/`PMULL`) and `dispatch cpu` for x86_64 BMI2 (`PEXT`/`PDEP`) with portable software fallbacks, while 19 kernels carry formal proofs via the native verifier.",
      "types": [
        "BitSet64",
        "BitSet256"
      ],
      "functions": [
        "popcount",
        "clz",
        "ctz",
        "bswap64",
        "bswap32",
        "rotl32",
        "rotr32",
        "rotl64",
        "rotr64",
        "get?",
        "set",
        "clear",
        "toggle",
        "is_pow2?",
        "next_pow2",
        "reverse64",
        "extract_u64",
        "deposit_u64",
        "align_down",
        "align_up",
        "align64_down",
        "align64_up",
        "div_ceil",
        "saturating_add",
        "saturating_sub",
        "clamp",
        "bit_reverse64",
        "bit_reverse32",
        "pext64",
        "pdep64",
        "clmul64",
        "widening_mul64",
        "carrying_add64",
        "borrowing_sub64",
        "div_rem_u128_u64"
      ],
      "typeDocs": {
        "BitSet64": "Stack-allocated 64-bit flag set backed by a single `UInt64` with formally verified bounds-safe `set!`, `clear!`, `toggle!`, and `has?`.",
        "BitSet256": "Stack-allocated 256-bit flag set backed by `FixedArray[UInt64, 4]` supporting O(1) bit queries, population counts, and bitwise set algebra."
      },
      "fnDocs": {
        "popcount": "Counts the number of 1-bits in a `UInt64` using the hardware `POPCNT`/`CNT` instruction.",
        "clz": "Counts leading zero bits in a `UInt64` (returns 64 when `x == 0`).",
        "ctz": "Counts trailing zero bits in a `UInt64` (returns 64 when `x == 0`).",
        "rotl64": "Rotates `x` left by `r` bits using LLVM funnel shift (`fshl`).",
        "rotr64": "Rotates `x` right by `r` bits using LLVM funnel shift (`fshr`).",
        "is_pow2?": "Formally verified predicate returning `true` iff `x` is a non-zero power of two.",
        "next_pow2": "Rounds `x` up to the smallest power of two `>= x`.",
        "align_down": "Formally verified alignment helper rounding `addr` down to a multiple of power-of-two `align`.",
        "align_up": "Formally verified alignment helper rounding `addr` up to a multiple of power-of-two `align` without overflow.",
        "div_ceil": "Formally verified ceiling division `ceil(a / b)` safe against `a + b - 1` overflow.",
        "saturating_add": "Formally verified saturating `UInt64` addition clamping at `UInt64::MAX`.",
        "saturating_sub": "Formally verified saturating `UInt64` subtraction clamping at `0_u64`.",
        "pext64": "Parallel bits extract (`PEXT` on BMI2 CPUs with portable fallback) gathering bits selected by `mask`.",
        "pdep64": "Parallel bits deposit (`PDEP` on BMI2 CPUs with portable fallback) scattering low bits into `mask` positions.",
        "clmul64": "Carry-less 64x64->128-bit polynomial multiply over GF(2) (`PCLMULQDQ`/`PMULL` hardware accelerated).",
        "widening_mul64": "Multiplies two `UInt64` values and returns `(lo, hi)` 64-bit limbs of the exact 128-bit product.",
        "carrying_add64": "Adds two `UInt64` limbs plus a carry-in flag, returning `(sum, carry_out)`.",
        "BitSet64#set!": "Formally verified mutator setting bit `pos` when `pos < 64` and leaving bits unchanged otherwise.",
        "BitSet256#union": "Returns a new `BitSet256` containing the bitwise OR of both 256-bit sets."
      },
      "examples": [
        {
          "title": "Morton 2D Z-Order Encoding with BMI2 pdep64 / pext64",
          "caption": "Interleave and deinterleave 2D spatial grid coordinates into a cache-friendly 64-bit Morton code using hardware PDEP/PEXT.",
          "code": "module MortonCodec\nno_alloc\n\nimport std.core.bits\n\nconst EVEN_BITS: UInt64 = 0x5555555555555555_u64\nconst ODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\n\npub def encode_morton2d(x: UInt32, y: UInt32) -> UInt64\n  bits.pdep64(x.to_u64, EVEN_BITS) | bits.pdep64(y.to_u64, ODD_BITS)\nend\n\npub def decode_morton2d(code: UInt64) -> (UInt32, UInt32)\n  x = bits.pext64(code, EVEN_BITS).to_u32\n  y = bits.pext64(code, ODD_BITS).to_u32\n  (x, y)\nend\n\ndef main -> Int64\n  code = encode_morton2d(1024_u32, 777_u32)\n  (rx, ry) = decode_morton2d(code)\n  assert rx == 1024_u32 && ry == 777_u32\n  assert bits.is_pow2?(1024_u64)\n  0\nend"
        },
        {
          "title": "Zero-Heap Slab Scheduler with BitSet64 & Verified Alignment",
          "caption": "Track 64 free worker slots with BitSet64 and compute aligned DMA page counts using formally verified alignment kernels.",
          "code": "module SlabPlanner\nno_alloc\n\nimport std.core.bits\n\npub def pages_needed(payload_bytes: UInt64) -> UInt64\n  aligned = bits.align_up(payload_bytes, 4096_u64)\n  bits.div_ceil(aligned, 4096_u64)\nend\n\npub def first_free_slot(used: BitSet64) -> Option[UInt64]\n  free_mask = used.bits ^ 0xFFFFFFFFFFFFFFFF_u64\n  return None if free_mask == 0_u64\n  Some(bits.ctz(free_mask))\nend\n\ndef main -> Int64\n  slots = BitSet64.new\n  slots.set!(0_u64)\n  slots.set!(1_u64)\n  slots.set!(3_u64)\n\n  if next_id = first_free_slot(slots)\n    assert next_id == 2_u64\n    slots.set!(next_id)\n  end\n\n  assert slots.count == 4_u64\n  assert pages_needed(9000_u64) == 3_u64\n  0\nend"
        }
      ],
      "snippet": "module MortonCodec\nno_alloc\n\nimport std.core.bits\n\nconst EVEN_BITS: UInt64 = 0x5555555555555555_u64\nconst ODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\n\npub def encode_morton2d(x: UInt32, y: UInt32) -> UInt64\n  bits.pdep64(x.to_u64, EVEN_BITS) | bits.pdep64(y.to_u64, ODD_BITS)\nend\n\npub def decode_morton2d(code: UInt64) -> (UInt32, UInt32)\n  x = bits.pext64(code, EVEN_BITS).to_u32\n  y = bits.pext64(code, ODD_BITS).to_u32\n  (x, y)\nend\n\ndef main -> Int64\n  code = encode_morton2d(1024_u32, 777_u32)\n  (rx, ry) = decode_morton2d(code)\n  assert rx == 1024_u32 && ry == 777_u32\n  assert bits.is_pow2?(1024_u64)\n  0\nend"
    },
    {
      "name": "std.core.cpu",
      "domain": "core",
      "sourceFile": "std/core/cpu.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Zero-heap CPU feature detection, hardware cycle counter, and spin-wait backoff.",
      "summary": "A 100% `no_alloc` module for runtime CPU capability introspection (`has_feature?`, `feature_mask`, `mask_matches?`), hardware cycle reading (`cycles`), polite spin-wait hints (`spin_hint`, `spin_pause`), and a formally verified exponential backoff helper (`backoff_next`).",
      "why": "High-performance kernels and lock-free spin loops need portable runtime ISA checks (AVX2, AES, CRC, NEON) and architecture-specific pause/cycle instructions without writing inline assembly or `#ifdef` chains.",
      "when": "Import `std.core.cpu` when logging available SIMD/crypto extensions, measuring tight micro-kernels in CPU cycles, or implementing bounded spin-wait backoff in lock-free structures. For automatic multiversioned codegen, prefer the language's `dispatch cpu` or `#[multiversion]` attributes; for wall-clock timing, use `std.os.time` (`Instant`).",
      "how": "Declared `no_alloc` across x86_64 and ARM64. Feature bits are probed once via `CPUID`, `AT_HWCAP`, or `sysctl` and cached in a 64-bit mask; `spin_hint` emits inline `PAUSE` (x86_64) or `YIELD` (ARM64), `cycles` reads `RDTSC` or `CNTVCT_EL0`, and `backoff_next` is formally proven to stay within `1..max_spins`.",
      "types": [],
      "functions": [
        "backoff_next",
        "feature_mask",
        "has_feature?",
        "mask_matches?",
        "spin_hint",
        "cycles",
        "spin_pause"
      ],
      "typeDocs": {},
      "fnDocs": {
        "backoff_next": "Formally verified exponential backoff step doubling `spins` while guaranteeing the result remains in `[1, max_spins]`.",
        "feature_mask": "Returns the cached 64-bit hardware CPU capability bitmask probed from `CPUID`/`AT_HWCAP`.",
        "has_feature?": "Checks whether the host CPU supports a named feature or comma-separated feature list such as `\"avx2,fma\"` or `\"crc\"`.",
        "mask_matches?": "Performs a fast bitwise check verifying that all bits in `required_mask` are present in the cached CPU mask.",
        "spin_hint": "Emits a single architecture-native spin-wait hint (`PAUSE` on x86_64, `YIELD` on ARM64) to reduce pipeline contention.",
        "cycles": "Reads the low-overhead hardware timestamp counter (`RDTSC` on x86_64, `CNTVCT_EL0` on ARM64).",
        "spin_pause": "Executes `count` consecutive `spin_hint` instructions for bounded backoff pauses."
      },
      "examples": [
        {
          "title": "Bounded Exponential Backoff Spin Loop",
          "caption": "Use backoff_next and spin_pause to wait politely on a shared flag without saturating memory bandwidth or burning power.",
          "code": "module SpinBackoff\nno_alloc\n\nimport std.core.cpu\n\npub def wait_until_ready(max_attempts: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  attempts: UInt64 = 0_u64\n  t0 = cpu.cycles\n\n  while attempts < max_attempts\n    cpu.spin_pause(spins)\n    spins = cpu.backoff_next(spins, 64_u64)\n    attempts += 1_u64\n  end\n\n  cpu.cycles - t0\nend\n\ndef main -> Int64\n  elapsed_cycles = wait_until_ready(6_u64)\n  assert elapsed_cycles >= 0_u64\n  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64\n  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64\n  0\nend"
        },
        {
          "title": "Runtime ISA Capability Report & Cycle Profiling",
          "caption": "Inspect cached hardware features at startup and measure a pure arithmetic kernel in raw CPU cycles.",
          "code": "module CpuProfile\n\nimport std.core.cpu\n\ndef sum_squares(n: UInt64) -> UInt64\n  acc: UInt64 = 0_u64\n  i: UInt64 = 1_u64\n  while i <= n\n    acc += i * i\n    i += 1_u64\n  end\n  acc\nend\n\ndef main -> Int64\n  mask = cpu.feature_mask\n  puts \"CPU feature mask: #{mask}\"\n  puts \"AVX2 + FMA: #{cpu.has_feature?(\"avx2,fma\")}\"\n  puts \"Hardware AES: #{cpu.has_feature?(\"aes\")}\"\n  puts \"Hardware CRC: #{cpu.has_feature?(\"crc\")}\"\n\n  t0 = cpu.cycles\n  total = sum_squares(10000_u64)\n  dt = cpu.cycles - t0\n  puts \"sum_squares(10000)=#{total} in #{dt} cycles\"\n  0\nend"
        }
      ],
      "snippet": "module SpinBackoff\nno_alloc\n\nimport std.core.cpu\n\npub def wait_until_ready(max_attempts: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  attempts: UInt64 = 0_u64\n  t0 = cpu.cycles\n\n  while attempts < max_attempts\n    cpu.spin_pause(spins)\n    spins = cpu.backoff_next(spins, 64_u64)\n    attempts += 1_u64\n  end\n\n  cpu.cycles - t0\nend\n\ndef main -> Int64\n  elapsed_cycles = wait_until_ready(6_u64)\n  assert elapsed_cycles >= 0_u64\n  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64\n  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64\n  0\nend"
    },
    {
      "name": "std.core.endian",
      "domain": "core",
      "sourceFile": "std/core/endian.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Zero-copy big/little-endian codecs, LEB128 varints, and ByteReader cursor.",
      "summary": "A 100% `no_alloc` binary decoding and encoding module offering big-endian and little-endian readers/serializers, strict LEB128 varint codecs, hardware byte-swaps, 6 formally verified packing theorems, and the zero-copy `view struct ByteReader` cursor.",
      "why": "Parsing network headers, file containers, or protobuf-style frames manually with shifts and bounds checks is tedious and error-prone. `std.core.endian` eliminates misaligned-pointer UB, truncation bugs, and unnecessary heap copies.",
      "when": "Import `std.core.endian` whenever decoding or encoding fixed-width wire protocols, binary file headers, or LEB128 varints—especially in `no_alloc` parsers and drivers. Use `std.io.bytes` (`ByteBuf`) when you need a growable heap write buffer rather than stack `FixedArray` writers.",
      "how": "Declared `no_alloc`. `ByteReader` is a second-class `view struct` borrowing a `Bytes` slice in registers/stack without `<'a>` lifetime annotations; its `try_read_*` methods return `Option[T]` and never advance past EOF (including strict 10-byte overflow checks in `try_read_varint!`). Six byte-packing theorems are formally verified.",
      "types": [
        "ByteReader"
      ],
      "functions": [
        "pack_be_u16",
        "pack_le_u16",
        "unpack_u16_hi",
        "unpack_u16_lo",
        "pack_be_u32",
        "pack_le_u32",
        "bswap16",
        "bswap32",
        "bswap64",
        "try_read_be_u16",
        "try_read_le_u16",
        "try_read_be_u32",
        "try_read_le_u32",
        "try_read_be_u64",
        "try_read_le_u64",
        "try_read_le_i32",
        "try_read_be_i32",
        "try_read_le_i64",
        "try_read_be_i64",
        "read_be_u16",
        "read_le_u16",
        "read_be_u32",
        "read_le_u32",
        "read_be_u64",
        "read_le_u64",
        "read_le_i32",
        "read_be_i32",
        "read_le_i64",
        "read_be_i64",
        "write_be_u16",
        "write_le_u16",
        "write_be_u32",
        "write_le_u32",
        "write_be_u64",
        "write_le_u64",
        "write_varint!",
        "try_read_varint!",
        "read_varint!"
      ],
      "typeDocs": {
        "ByteReader": "Zero-copy second-class `view struct` cursor over a `Bytes` slice for sequential big-endian, little-endian, slice, and LEB128 varint decoding."
      },
      "fnDocs": {
        "ByteReader#from_bytes": "Creates a `ByteReader` positioned at offset 0 of `b` with zero allocations.",
        "ByteReader#remaining": "Returns the number of unread bytes left in the underlying slice.",
        "ByteReader#eof?": "Returns `true` when the cursor has reached the end of the slice.",
        "ByteReader#seek!": "Moves the cursor to `new_pos` if within bounds, returning `false` otherwise.",
        "ByteReader#skip!": "Advances the cursor by `n` bytes if enough bytes remain, returning `false` on truncation.",
        "ByteReader#try_read_u8!": "Reads a single `UInt8` and advances, returning `None` at EOF.",
        "ByteReader#try_read_be_u16!": "Reads a big-endian `UInt16` if at least 2 bytes remain, returning `None` otherwise.",
        "ByteReader#try_read_be_u32!": "Reads a big-endian `UInt32` if at least 4 bytes remain, returning `None` otherwise.",
        "ByteReader#try_read_le_u64!": "Reads a little-endian `UInt64` if at least 8 bytes remain, returning `None` otherwise.",
        "ByteReader#read_bytes!": "Slices up to `n` bytes zero-copy from the current position and advances the cursor.",
        "ByteReader#try_read_varint!": "Decodes an unsigned LEB128 `UInt64`, returning `None` without moving `@pos` on EOF or >64-bit overflow.",
        "pack_be_u16": "Formally verified theorem packing two byte values into a big-endian 16-bit integer.",
        "pack_le_u32": "Formally verified theorem packing four byte values into a little-endian 32-bit integer.",
        "bswap32": "Reverses the 4 bytes of a `UInt32` via hardware byte-swap.",
        "bswap64": "Reverses the 8 bytes of a `UInt64` via hardware byte-swap.",
        "try_read_be_u32": "Bounds-checked stateless read of a big-endian `UInt32` at `off` inside `b`.",
        "write_be_u32": "Serializes a `UInt32` into a stack-allocated big-endian `FixedArray[UInt8, 4]`.",
        "write_le_u64": "Serializes a `UInt64` into a stack-allocated little-endian `FixedArray[UInt8, 8]`.",
        "write_varint!": "Encodes `val` as unsigned LEB128 into `out: FixedArray[UInt8, 10]` and returns the byte length written."
      },
      "examples": [
        {
          "title": "Zero-Copy Binary Frame Decoder with ByteReader",
          "caption": "Decode a network packet header (magic, flags, big-endian payload length, and LEB128 stream ID) safely with truncation checks.",
          "code": "module FrameDecoder\nno_alloc\n\nimport std.core.endian\n\npub struct FrameHeader\n  version: UInt8\n  kind: UInt8\n  payload_len: UInt16\n  stream_id: UInt64\nend\n\npub def decode_header(packet: Bytes) -> Option[FrameHeader]\n  rd = ByteReader.from_bytes(packet)\n  ver = rd.try_read_u8! or return None\n  kind = rd.try_read_u8! or return None\n  plen = rd.try_read_be_u16! or return None\n  sid = rd.try_read_varint! or return None\n  return None if rd.remaining < plen.to_u64\n  Some(FrameHeader.new(version: ver, kind: kind, payload_len: plen, stream_id: sid))\nend\n\ndef main -> Int64\n  raw: FixedArray[UInt8, 9] = FixedArray.filled(0_u8)\n  raw[0] = 1_u8; raw[1] = 2_u8       # version=1, kind=2\n  raw[2] = 0_u8; raw[3] = 3_u8       # payload_len=3 (big-endian)\n  raw[4] = 0xAC_u8; raw[5] = 0x02_u8 # stream_id=300 (LEB128)\n  raw[6] = 65_u8; raw[7] = 66_u8; raw[8] = 67_u8\n  if hdr = decode_header(raw.as_bytes)\n    assert hdr.version == 1_u8\n    assert hdr.payload_len == 3_u16\n    assert hdr.stream_id == 300_u64\n  else\n    assert false\n  end\n  0\nend"
        },
        {
          "title": "Stack-Only Endian & LEB128 Varint Serialization",
          "caption": "Encode a big-endian 32-bit record header and a LEB128 varint into fixed stack buffers and verify round-trip decoding.",
          "code": "module VarintRoundTrip\nno_alloc\n\nimport std.core.endian\n\ndef main -> Int64\n  # Serialize a big-endian U32 on the stack (zero heap)\n  hdr_bytes = endian.write_be_u32(0xDEADBEEF_u32)\n  assert hdr_bytes[0] == 0xDE_u8 && hdr_bytes[3] == 0xEF_u8\n\n  # Encode a 64-bit counter as unsigned LEB128\n  var_buf: FixedArray[UInt8, 10] = FixedArray.filled(0_u8)\n  written = endian.write_varint!(123456789_u64, mut var_buf)\n  assert written == 4_u64\n\n  rd = ByteReader.from_bytes(var_buf.as_bytes[0_u64...written])\n  if decoded = rd.try_read_varint!\n    assert decoded == 123456789_u64\n    assert rd.eof?\n  else\n    assert false\n  end\n  0\nend"
        }
      ],
      "snippet": "module FrameDecoder\nno_alloc\n\nimport std.core.endian\n\npub struct FrameHeader\n  version: UInt8\n  kind: UInt8\n  payload_len: UInt16\n  stream_id: UInt64\nend\n\npub def decode_header(packet: Bytes) -> Option[FrameHeader]\n  rd = ByteReader.from_bytes(packet)\n  ver = rd.try_read_u8! or return None\n  kind = rd.try_read_u8! or return None\n  plen = rd.try_read_be_u16! or return None\n  sid = rd.try_read_varint! or return None\n  return None if rd.remaining < plen.to_u64\n  Some(FrameHeader.new(version: ver, kind: kind, payload_len: plen, stream_id: sid))\nend\n\ndef main -> Int64\n  raw: FixedArray[UInt8, 9] = FixedArray.filled(0_u8)\n  raw[0] = 1_u8; raw[1] = 2_u8       # version=1, kind=2\n  raw[2] = 0_u8; raw[3] = 3_u8       # payload_len=3 (big-endian)\n  raw[4] = 0xAC_u8; raw[5] = 0x02_u8 # stream_id=300 (LEB128)\n  raw[6] = 65_u8; raw[7] = 66_u8; raw[8] = 67_u8\n  if hdr = decode_header(raw.as_bytes)\n    assert hdr.version == 1_u8\n    assert hdr.payload_len == 3_u16\n    assert hdr.stream_id == 300_u64\n  else\n    assert false\n  end\n  0\nend"
    },
    {
      "name": "std.core.checksum",
      "domain": "core",
      "sourceFile": "std/core/checksum.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Hardware-accelerated CRC-32C, streaming CRC-32, Adler-32, xxHash64, and SipHash-2-4.",
      "summary": "A 100% `no_alloc` integrity and fast non-cryptographic hashing module over zero-copy `Bytes` slices: incremental `Crc32`, IEEE CRC-32, hardware-accelerated Castagnoli `crc32c`, CRC-16/CCITT-FALSE, CRC-64/ECMA, Adler-32, Fletcher-16, SIMD XOR-8, xxHash64, and keyed SipHash-2-4.",
      "why": "Storage engines, archive formats (Gzip/Zlib/ZIP), telemetry frames, and hash tables require fast, standard-compliant checksums and keyed hashes without pulling in heavy cryptographic primitives or heap buffers.",
      "when": "Import `std.core.checksum` for accidental corruption detection (CRC-32C for WAL/storage blocks, IEEE CRC-32 for Gzip/PNG, Adler-32 for Zlib), fast content hashing (`xxhash64`), or DoS-resistant hash-table keys (`siphash24`). Never use CRCs or xxHash64 for security or tamper resistance—use `std.crypto` (SHA-256, HMAC, BLAKE2s) instead.",
      "how": "Declared `no_alloc`. `crc32c` uses `dispatch cpu` to execute x86_64 SSE4.2 (`crc32q`/`crc32b`) and ARM64 ARMv8-CRC (`crc32cx`/`crc32cb`) hardware instructions with a portable software fallback. `adler32` and `fletcher16` defer modulo across 4x-unrolled blocks using 4 formally verified modular kernels, while `xor8` vectorizes across 16-byte SIMD lanes.",
      "types": [
        "Crc32"
      ],
      "functions": [
        "adler_step",
        "fletcher_step",
        "adler_pack",
        "fletcher_pack",
        "crc32_ieee",
        "crc16_ccitt",
        "adler32",
        "fletcher16",
        "xor8",
        "crc32c",
        "crc64_ecma",
        "xxhash64",
        "siphash24"
      ],
      "typeDocs": {
        "Crc32": "Stack-allocated streaming IEEE 802.3 CRC-32 accumulator supporting incremental `update!`, `finish`, and `reset!` across arbitrary chunk boundaries."
      },
      "fnDocs": {
        "Crc32#new": "Initializes a new streaming IEEE CRC-32 accumulator with its 16-entry nibble table.",
        "Crc32#update!": "Feeds a zero-copy `Bytes` chunk into the running CRC-32 state.",
        "Crc32#finish": "Finalizes and returns the IEEE CRC-32 digest without mutating the accumulator.",
        "Crc32#reset!": "Resets the streaming accumulator back to its initial state for reuse.",
        "crc32_ieee": "Computes a one-shot IEEE 802.3 CRC-32 checksum over `data` (standard check value for `\"123456789\"` is `0xCBF43926`).",
        "crc32c": "Computes hardware-accelerated Castagnoli CRC-32C using SSE4.2 or ARMv8-CRC via `dispatch cpu` with portable fallback.",
        "crc16_ccitt": "Computes CRC-16/CCITT-FALSE (polynomial `0x1021`, init `0xFFFF`) for serial and telemetry frames.",
        "crc64_ecma": "Computes a 64-bit CRC-64/ECMA-182 checksum for large storage archives.",
        "adler32": "Computes a Zlib-compatible Adler-32 checksum with deferred modulo and formally verified packing.",
        "fletcher16": "Computes a fast 16-bit Fletcher checksum over `data` with 4x loop unrolling.",
        "xor8": "Computes an 8-bit XOR parity byte accelerated with `u8x16` SIMD vectors.",
        "xxhash64": "Computes a high-throughput 64-bit xxHash64 digest parameterized by `seed`.",
        "siphash24": "Computes a keyed 64-bit SipHash-2-4 PRF digest using secret 128-bit key `(k0, k1)` to defeat hash-flooding.",
        "adler_step": "Formally verified modular accumulator step proving `res < 65521`.",
        "adler_pack": "Formally verified bit-packing kernel combining `(s1, s2)` into a 32-bit Adler-32 value."
      },
      "examples": [
        {
          "title": "Streaming IEEE CRC-32 Across Chunked Payloads",
          "caption": "Hash a multi-part stream incrementally with Crc32 and confirm it matches one-shot crc32_ieee without allocating.",
          "code": "module StreamingCrc\nno_alloc\n\nimport std.core.checksum\n\ndef main -> Int64\n  # Feed payload across multiple chunks using stack-only Crc32\n  acc = Crc32.new\n  acc.update!(\"1234\".bytes)\n  acc.update!(\"56789\".bytes)\n  streamed = acc.finish\n\n  one_shot = checksum.crc32_ieee(\"123456789\".bytes)\n  assert streamed == one_shot\n  assert streamed == 0xCBF43926_u32\n\n  # Reuse the same accumulator for a second frame\n  acc.reset!\n  acc.update!(\"frame-header\".bytes)\n  assert acc.finish == checksum.crc32_ieee(\"frame-header\".bytes)\n  0\nend"
        },
        {
          "title": "WAL Storage Block Verification with Hardware CRC-32C & Keyed SipHash",
          "caption": "Protect write-ahead log pages with hardware CRC-32C and shard keys safely with SipHash-2-4.",
          "code": "module WalIntegrity\n\nimport std.core.checksum\n\npub struct WalPage\n  crc32c: UInt32\n  shard_hash: UInt64\nend\n\npub def seal_record(key: StrView, body: Bytes, k0: UInt64, k1: UInt64) -> WalPage\n  page_crc = checksum.crc32c(body)\n  shard = checksum.siphash24(key.bytes, k0, k1)\n  WalPage.new(crc32c: page_crc, shard_hash: shard)\nend\n\npub def verify_record?(page: WalPage, body: Bytes) -> Bool\n  checksum.crc32c(body) == page.crc32c\nend\n\ndef main -> Int64\n  body = \"TXN|42|TRANSFER|500\".bytes\n  page = seal_record(\"acct:42\", body, 0x0706050403020100_u64, 0x0F0E0D0C0B0A0908_u64)\n  puts \"CRC-32C=#{page.crc32c} shard=#{page.shard_hash % 16_u64}\"\n  assert verify_record?(page, body)\n  assert checksum.xxhash64(body, 0_u64) != 0_u64\n  0\nend"
        }
      ],
      "snippet": "module StreamingCrc\nno_alloc\n\nimport std.core.checksum\n\ndef main -> Int64\n  # Feed payload across multiple chunks using stack-only Crc32\n  acc = Crc32.new\n  acc.update!(\"1234\".bytes)\n  acc.update!(\"56789\".bytes)\n  streamed = acc.finish\n\n  one_shot = checksum.crc32_ieee(\"123456789\".bytes)\n  assert streamed == one_shot\n  assert streamed == 0xCBF43926_u32\n\n  # Reuse the same accumulator for a second frame\n  acc.reset!\n  acc.update!(\"frame-header\".bytes)\n  assert acc.finish == checksum.crc32_ieee(\"frame-header\".bytes)\n  0\nend"
    },
    {
      "name": "std.core.mem",
      "domain": "core",
      "sourceFile": "std/core/mem.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Deterministic no_alloc ring buffers, fixed pools, bump arenas, cache prefetch, and unit extensions.",
      "summary": "A 100% `no_alloc` memory-primitives module with 46 formally verified contracts: fixed-capacity stack ring buffers (`RingBuf64`, `RingBuf256`, `RingBufI64`), an O(1) bitmask `FixedPool64`, an aligned `BumpArena256`, `PoolStats`, memory-size extensions (`.kb`, `.mb`, `.gb`), cache prefetch and non-temporal streaming stores, and constant-time secure zeroing/comparison.",
      "why": "Embedded firmware, real-time audio/telemetry pipelines, and zero-GC hot loops cannot tolerate dynamic heap allocation, unpredictable latency, dead-store elimination of secret wipes, or L1 cache pollution during bulk writes.",
      "when": "Import `std.core.mem` for deterministic stack queues, fixed-slot slab pools, aligned scratchpad arenas, human-readable byte sizes (`64.kb`, `16.mb`), volatile secret wiping (`zero_secure_64!`), or cache prefetching (`prefetch_read`, `stream_copy!`). Choose `std.col.deque` (`Deque[T]`) when you need an unbounded growable heap queue.",
      "how": "Declared `no_alloc` with 46 formally verified methods and struct invariants (`@head < 64 && @len <= 64`, `@offset <= 256`, `@free_slots <= @capacity`). Secure wipes use volatile memory writes plus a compiler fence so LLVM `-O3` cannot elide them, while `prefetch_*` and `stream_store_*` emit `PREFETCHT0`/`PRFM` and non-temporal `MOVNTI`/`STNP` instructions.",
      "types": [
        "GraphNode",
        "PoolStats",
        "RingBuf64",
        "RingBuf256",
        "RingBufI64",
        "FixedPool64",
        "BumpArena256"
      ],
      "functions": [
        "align_down",
        "align_up",
        "align16_up",
        "align_page_up",
        "pad_bytes",
        "kb",
        "mb",
        "gb",
        "aligned?",
        "slab_slots",
        "bump_can_alloc?",
        "pool_next_gen",
        "pool_next_cap",
        "ring_next_idx",
        "ring_tail_idx",
        "ring_free_space",
        "zero_secure_ptr!",
        "zero_secure_64!",
        "zero_secure_256!",
        "fill_64!",
        "copy_64!",
        "ct_eq_64?",
        "ct_eq_bytes?",
        "prefetch_read",
        "prefetch_write",
        "stream_store_u64!",
        "stream_store_u128!",
        "stream_copy!"
      ],
      "typeDocs": {
        "GraphNode": "Lightweight tree/graph node record holding a label, weight, and integer parent index for arena-backed graphs.",
        "PoolStats": "Verified capacity-utilization snapshot (`invariant @free_slots <= @capacity`) reporting active slots, free ratio, and insert/remove counters.",
        "RingBuf64": "Formally verified 64-byte stack circular buffer (`invariant @head < 64 && @len <= 64`) for zero-heap UART/byte queues.",
        "RingBuf256": "Formally verified 256-byte stack circular buffer (`invariant @head < 256 && @len <= 256`) for fixed-frame buffering.",
        "RingBufI64": "Formally verified 64-element `Int64` stack circular buffer for real-time telemetry and sliding-window samples.",
        "FixedPool64": "O(1) stack slab pool managing 64 `Int64` slots via a single `UInt64` occupancy bitmask with volatile `clear_secure!`.",
        "BumpArena256": "64-byte-aligned 256-byte stack bump allocator (`invariant @offset <= 256`) with formally verified `alloc_aligned!` and `reset_secure!`."
      },
      "fnDocs": {
        "Int64#kb": "Unit extension converting an `Int64` count of kibibytes into bytes (`n * 1024`).",
        "Int64#mb": "Unit extension converting an `Int64` count of mebibytes into bytes (`n * 1024 * 1024`).",
        "Int64#gb": "Unit extension converting an `Int64` count of gibibytes into bytes (`n * 1024^3`).",
        "align_up": "Formally verified alignment kernel rounding `addr` up to a multiple of power-of-two `align`.",
        "align_page_up": "Formally verified kernel rounding `addr` up to the next 4 KiB page boundary.",
        "pad_bytes": "Formally verified kernel returning the exact padding bytes needed to reach the next `align` boundary.",
        "RingBuf64#push!": "Formally verified enqueue appending a byte when space remains, returning `false` if full.",
        "RingBuf64#pop_or_zero!": "Formally verified dequeue popping the oldest byte (or `0_u8` when empty) while preserving ring invariants.",
        "FixedPool64#alloc!": "Allocates the lowest free slot in O(1) via bitmask `ctz` and stores `val`, returning `None` when full.",
        "FixedPool64#free!": "Clears and releases `slot`, returning `false` if out of range or already free.",
        "BumpArena256#alloc_aligned!": "Formally verified bump allocation returning the aligned byte offset `Some(off)` or `None` if capacity would be exceeded.",
        "BumpArena256#reset_secure!": "Resets the arena offset to 0 and wipes all 256 bytes with a volatile barrier.",
        "zero_secure_64!": "Volatiles-zeros a 64-byte stack buffer so optimizing compilers cannot elide secret cleanup.",
        "ct_eq_bytes?": "Constant-time byte-slice equality check avoiding early-exit timing leaks.",
        "prefetch_read": "Prefetches the cache line at `ptr` for reading (`PREFETCHT0/1/2/NTA` on x86_64, `PRFM` on ARM64).",
        "stream_store_u64!": "Performs a non-temporal 64-bit store (`MOVNTI`/`STNP`) bypassing L1/L2 caches.",
        "stream_copy!": "Copies large DMA or framebuffer regions using non-temporal streaming stores to avoid cache pollution."
      },
      "examples": [
        {
          "title": "Zero-Heap Sensor Telemetry Pipeline with RingBufI64 & BumpArena256",
          "caption": "Buffer real-time integer samples in a formally verified stack ring buffer and pack aligned binary headers in BumpArena256.",
          "code": "module SensorPipeline\nno_alloc\n\nimport std.core.mem\n\ndef main -> Int64\n  # 1. Buffer sliding-window sensor samples on the stack\n  samples = RingBufI64.new\n  assert samples.push!(410)\n  assert samples.push!(425)\n  assert samples.push!(418)\n  assert samples.size == 3_u64\n\n  first = samples.pop_or_zero!\n  assert first == 410 && samples.remaining == 62_u64\n\n  # 2. Allocate 16-byte aligned scratch regions inside BumpArena256\n  arena = BumpArena256.new\n  if off1 = arena.alloc_aligned!(12_u64, 8_u64)\n    assert off1 == 0_u64\n    assert arena.write_byte!(off1, 0xA5_u8)\n  end\n  if off2 = arena.alloc_aligned!(32_u64, 16_u64)\n    assert off2 == 16_u64\n  end\n\n  # Securely zero scratch memory before returning\n  _ = arena.reset_secure!\n  assert arena.used == 0_u64\n  0\nend"
        },
        {
          "title": "O(1) FixedPool64 Slab Manager & Memory Budget Units",
          "caption": "Manage connection IDs in a zero-heap bitmask slab pool and compute page-aligned memory budgets with .kb / .mb extensions.",
          "code": "module SlabBudget\n\nimport std.core.mem\n\ndef main -> Int64\n  budget = 64.kb + 2.mb\n  page_aligned = mem.align_page_up(budget.to_u64 + 137_u64)\n  pad = mem.pad_bytes(budget.to_u64 + 137_u64, 4096_u64)\n  puts \"Budget=#{budget} B, aligned=#{page_aligned} B (pad=#{pad} B)\"\n\n  pool = FixedPool64.new\n  s0 = pool.alloc!(1001) or return 1\n  s1 = pool.alloc!(1002) or return 1\n  assert pool.used_count == 2_u64\n  assert pool.free!(s0)\n\n  stats = PoolStats.from_counts(pool.used_count, pool.capacity, 2_u64, 1_u64)\n  puts \"Pool active=#{stats.active}/#{stats.capacity} free=#{stats.free_pct}%\"\n  _ = pool.clear_secure!\n  assert pool.empty?\n  0\nend"
        }
      ],
      "snippet": "module SensorPipeline\nno_alloc\n\nimport std.core.mem\n\ndef main -> Int64\n  # 1. Buffer sliding-window sensor samples on the stack\n  samples = RingBufI64.new\n  assert samples.push!(410)\n  assert samples.push!(425)\n  assert samples.push!(418)\n  assert samples.size == 3_u64\n\n  first = samples.pop_or_zero!\n  assert first == 410 && samples.remaining == 62_u64\n\n  # 2. Allocate 16-byte aligned scratch regions inside BumpArena256\n  arena = BumpArena256.new\n  if off1 = arena.alloc_aligned!(12_u64, 8_u64)\n    assert off1 == 0_u64\n    assert arena.write_byte!(off1, 0xA5_u8)\n  end\n  if off2 = arena.alloc_aligned!(32_u64, 16_u64)\n    assert off2 == 16_u64\n  end\n\n  # Securely zero scratch memory before returning\n  _ = arena.reset_secure!\n  assert arena.used == 0_u64\n  0\nend"
    },
    {
      "name": "std.core.mmio",
      "domain": "core",
      "sourceFile": "std/core/mmio.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Volatile MMIO hardware registers, bitfield helpers, and verified register alignment.",
      "summary": "A 100% `no_alloc` driver and embedded-controller module providing 8/16/32/64-bit native LLVM volatile MMIO registers (`HwMmioReg8`..`HwMmioReg64`), shadow-testable `MmioReg32`/`MmioReg64` wrappers with write masks, UB-free bitfield extract/insert helpers, memory/compiler barriers, and 5 formally verified alignment and offset theorems.",
      "why": "Hardware device registers require exact volatile load/store widths, read-only bit preservation, strict address alignment, and memory barriers so optimizing compilers never coalesce, reorder, or delete peripheral accesses.",
      "when": "Import `std.core.mmio` when writing bare-metal firmware, PCIe/DMA device drivers, or register-level simulators. Use `HwMmioReg8`/`16`/`32`/`64` for live hardware addresses or `mmap`'d BAR pointers, and `MmioReg32`/`MmioReg64` for deterministic host-side unit testing of register state machines.",
      "how": "Declared `no_alloc` with zero C dependencies. `volatile_read_*` and `volatile_write_*` emit native LLVM `load volatile` / `store volatile` IR instructions; write masks preserve read-only bits via XOR masking (no `~` operator), while `align_reg32_up`, `align_reg64_up`, `reg32_offset`, `reg64_offset`, and `field_high_bit` are formally verified.",
      "types": [
        "MmioReg32",
        "MmioReg64",
        "HwMmioReg8",
        "HwMmioReg16",
        "HwMmioReg32",
        "HwMmioReg64"
      ],
      "functions": [
        "align_reg32_up",
        "align_reg64_up",
        "reg32_offset",
        "reg64_offset",
        "field_high_bit",
        "field_valid_u32?",
        "field_valid_u64?",
        "bit_valid_u32?",
        "bit_valid_u64?",
        "aligned_u16?",
        "aligned_u32?",
        "aligned_u64?",
        "reg_offset_valid?",
        "mask32",
        "extract32",
        "insert32",
        "set_bits32",
        "clear_bits32",
        "toggle_bits32",
        "test_bit32?",
        "mask64",
        "extract64",
        "insert64",
        "set_bits64",
        "clear_bits64",
        "toggle_bits64",
        "test_bit64?",
        "volatile_read_u8",
        "volatile_read_u16",
        "volatile_read_u32",
        "volatile_read_u64",
        "volatile_read_u8_ptr",
        "volatile_read_u16_ptr",
        "volatile_read_u32_ptr",
        "volatile_read_u64_ptr",
        "volatile_write_u8",
        "volatile_write_u16",
        "volatile_write_u32",
        "volatile_write_u64",
        "volatile_write_u8_ptr",
        "volatile_write_u16_ptr",
        "volatile_write_u32_ptr",
        "volatile_write_u64_ptr",
        "memory_barrier",
        "compiler_barrier"
      ],
      "typeDocs": {
        "MmioReg32": "32-bit MMIO register abstraction with shadow value, write-mask enforcement, bitfield helpers, and optional `read_hw`/`write_hw!` hardware access.",
        "MmioReg64": "64-bit MMIO register abstraction with shadow value, write-mask enforcement, bitfield helpers, and optional `read_hw`/`write_hw!` hardware access.",
        "HwMmioReg8": "Direct 8-bit native LLVM volatile hardware register accessible by physical address or `RawPtr` with write-mask protection.",
        "HwMmioReg16": "Direct 16-bit native LLVM volatile hardware register accessible by physical address or `RawPtr` with alignment check and write mask.",
        "HwMmioReg32": "Direct 32-bit native LLVM volatile hardware register supporting masked writes, bitfield read/write, and bit toggling.",
        "HwMmioReg64": "Direct 64-bit native LLVM volatile hardware register supporting 64-bit masked writes, bitfield read/write, and bit operations."
      },
      "fnDocs": {
        "align_reg32_up": "Formally verified theorem rounding an address up to a 4-byte 32-bit register boundary.",
        "align_reg64_up": "Formally verified theorem rounding an address up to an 8-byte 64-bit register boundary.",
        "reg32_offset": "Formally verified calculation of `base + index * 4` for a 32-bit register array.",
        "reg64_offset": "Formally verified calculation of `base + index * 8` for a 64-bit register array.",
        "field_high_bit": "Formally verified computation of the inclusive high bit index `lsb + width - 1`.",
        "mask32": "Builds a 32-bit bitfield mask covering `width` bits starting at `lsb` without shift UB.",
        "extract32": "Extracts an unsigned bitfield `(lsb, width)` from a 32-bit register word.",
        "insert32": "Replaces bitfield `(lsb, width)` inside a 32-bit register word with `val` while preserving all other bits.",
        "clear_bits32": "Clears bits selected by `mask` from a 32-bit register word using XOR masking.",
        "volatile_read_u32": "Emits a native LLVM 32-bit volatile load from raw address `addr`.",
        "volatile_write_u32": "Emits a native LLVM 32-bit volatile store of `val` to raw address `addr`.",
        "memory_barrier": "Emits a full hardware memory fence ordering peripheral MMIO reads/writes before and after the barrier.",
        "compiler_barrier": "Prevents compiler instruction reordering across the barrier without emitting a CPU fence instruction.",
        "MmioReg32#with_mask": "Creates a 32-bit register wrapper enforcing `write_mask` so read-only bits stay untouched on writes.",
        "MmioReg32#write_field!": "Modifies only the specified `(lsb, width)` bitfield subject to the register's `write_mask`.",
        "HwMmioReg32#from_ptr": "Binds a direct volatile 32-bit hardware register to a mapped `RawPtr` (such as a PCIe BAR)."
      },
      "examples": [
        {
          "title": "UART Control Register Driver Logic with Write Masks",
          "caption": "Model and unit-test a 32-bit UART control register where status bits are read-only and baud/mode fields are bitfield-encoded.",
          "code": "module UartDriver\nno_alloc\n\nimport std.core.mmio\n\nconst UART_BASE: UInt64 = 0x4000C000_u64\nconst UART_CTRL_WRITABLE: UInt32 = 0x0000FFFF_u32 # upper 16 bits are RO status\n\ndef main -> Int64\n  ctrl_addr = mmio.reg32_offset(UART_BASE, 2_u64)\n  assert mmio.aligned_u32?(ctrl_addr)\n\n  # Reset value has bit 16 (TX_READY) set in read-only upper half\n  ctrl = MmioReg32.with_mask(ctrl_addr, 0x00010000_u32, UART_CTRL_WRITABLE)\n\n  # Set baud divisor (bits 0..7) = 115 and enable RX/TX (bits 8..9)\n  ctrl.write_field!(0_u32, 8_u32, 115_u32)\n  ctrl.set_bits!(0x0300_u32)\n\n  # Attempt to overwrite read-only bit 16 is masked out automatically\n  assert ctrl.test_bit?(16_u32)\n  assert ctrl.read_field(0_u32, 8_u32) == 115_u32\n  assert ctrl.test_bit?(8_u32) && ctrl.test_bit?(9_u32)\n  0\nend"
        },
        {
          "title": "Volatile Register Access over Mapped Memory & Bitfield Packing",
          "caption": "Use HwMmioReg32.from_ptr with a stack-backed register block and memory_barrier to verify live volatile read/modify/write semantics.",
          "code": "module VolatileMmioDemo\nno_alloc\n\nimport std.core.mmio\n\ndef main -> Int64\n  # Backing 32-bit word simulates a memory-mapped hardware register\n  reg_storage: UInt32 = 0x00000000_u32\n  reg = HwMmioReg32.from_ptr_masked(Mem.addr_of(mut reg_storage), 0x00FFFFFF_u32)\n\n  # Write mode=5 into bits [4..6] and enable IRQ bit 0 via volatile RMW\n  reg.write_field!(4_u32, 3_u32, 5_u32)\n  reg.set_bits!(1_u32)\n  mmio.memory_barrier\n\n  assert reg.read_field(4_u32, 3_u32) == 5_u32\n  assert reg.test_bit?(0_u32)\n\n  # Stateless bitfield manipulation on a captured snapshot\n  snap = reg.read\n  updated = mmio.insert32(snap, 8_u32, 4_u32, 9_u32)\n  assert mmio.extract32(updated, 8_u32, 4_u32) == 9_u32\n  0\nend"
        }
      ],
      "snippet": "module UartDriver\nno_alloc\n\nimport std.core.mmio\n\nconst UART_BASE: UInt64 = 0x4000C000_u64\nconst UART_CTRL_WRITABLE: UInt32 = 0x0000FFFF_u32 # upper 16 bits are RO status\n\ndef main -> Int64\n  ctrl_addr = mmio.reg32_offset(UART_BASE, 2_u64)\n  assert mmio.aligned_u32?(ctrl_addr)\n\n  # Reset value has bit 16 (TX_READY) set in read-only upper half\n  ctrl = MmioReg32.with_mask(ctrl_addr, 0x00010000_u32, UART_CTRL_WRITABLE)\n\n  # Set baud divisor (bits 0..7) = 115 and enable RX/TX (bits 8..9)\n  ctrl.write_field!(0_u32, 8_u32, 115_u32)\n  ctrl.set_bits!(0x0300_u32)\n\n  # Attempt to overwrite read-only bit 16 is masked out automatically\n  assert ctrl.test_bit?(16_u32)\n  assert ctrl.read_field(0_u32, 8_u32) == 115_u32\n  assert ctrl.test_bit?(8_u32) && ctrl.test_bit?(9_u32)\n  0\nend"
    },
    {
      "name": "std.core.simd",
      "domain": "core",
      "sourceFile": "std/core/simd.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Portable no_alloc SIMD vectors, AVX2/NEON byte search, and quantized int8 dot products.",
      "summary": "A 100% `no_alloc` portable SIMD toolkit exposing 32-byte/16-byte-aligned vector structs (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`), native vector byte scanning (`find_byte`, `eq_byte_mask16`), quantized `dot_i8x16`, and 5 formally verified chunk/lane-clamping theorems.",
      "why": "Image filters, audio DSP, string parsers, and quantized ML kernels gain 4x-16x speedups from vector instructions, yet hand-writing SSE/AVX2/NEON intrinsics splits codebases per CPU architecture.",
      "when": "Import `std.core.simd` for portable data-parallel vector math, fast `memchr`-style byte scanning (`find_byte`), saturating pixel blending (`Vec16u8#saturating_add`), or int8 quantized dot products (`dot_i8x16`). For full matrix decompositions or FFTs, use `std.math.linalg`; for GPU-scale kernels, use `std.gpu` / `std.ml`.",
      "how": "Declared `no_alloc`. Wrapper structs lower to native LLVM vector IR (`<4 x double>`, `<4 x float>`, `<4 x i32>`, `<16 x i8>`) across x86_64 (SSE/AVX2/FMA/SSSE3), ARM64 (NEON/SDOT), and WASM SIMD; `find_byte` uses `dispatch cpu` to pick 32-byte AVX2 `PCMPEQB`+`PMOVMSKB`+`TZCNT` or 16-byte SSE/NEON, and `lane_clamp`/`chunks4`/`chunks16` are formally verified.",
      "types": [
        "Vec4f64",
        "Vec4f32",
        "Vec4i32",
        "Vec16u8"
      ],
      "functions": [
        "lane_clamp",
        "align4_down",
        "align16_down",
        "chunks4",
        "chunks16",
        "eq_byte_mask16",
        "find_byte",
        "dot_i8x16"
      ],
      "typeDocs": {
        "Vec4f64": "32-byte-aligned 4-lane `Float64` SIMD vector supporting FMA, dot product, horizontal sum, min/max, clamp, and abs.",
        "Vec4f32": "16-byte-aligned 4-lane `Float32` SIMD vector supporting FMA, dot product, horizontal sum, and scaling.",
        "Vec4i32": "16-byte-aligned 4-lane signed `Int32` SIMD vector supporting elementwise add/sub/mul, horizontal sum, and dot product.",
        "Vec16u8": "16-byte-aligned 16-lane `UInt8` SIMD vector supporting saturating add/sub, byte comparison bitmasks, `shuffle`, and sum of absolute differences (`sad`)."
      },
      "fnDocs": {
        "Vec4f64#from4": "Constructs a 4-lane `Float64` SIMD vector from four scalar lanes.",
        "Vec4f64#fma": "Computes fused multiply-add `self * b + c` across all 4 `Float64` lanes in one rounding step.",
        "Vec4f64#dot": "Computes the 4-lane inner product of two `Vec4f64` vectors.",
        "Vec4f64#clamp": "Clamps all 4 `Float64` lanes to `[lo, hi]` using SIMD min/max.",
        "Vec4f32#fma": "Computes fused multiply-add `self * b + c` across 4 `Float32` lanes.",
        "Vec4i32#dot": "Computes the 4-lane signed integer dot product returning `Int32`.",
        "Vec16u8#from_bytes": "Loads 16 bytes from `data` starting at `offset` into a `Vec16u8` (zero-padded if near end).",
        "Vec16u8#saturating_add": "Adds 16 unsigned bytes with saturation at 255 (ideal for pixel brightness/blending).",
        "Vec16u8#saturating_sub": "Subtracts 16 unsigned bytes with saturation at 0.",
        "Vec16u8#eq_mask": "Compares 16 bytes lane-by-lane and returns a 16-bit equality bitmask.",
        "Vec16u8#shuffle": "Permutes 16 byte lanes via `indices` using `PSHUFB` (x86_64) or `TBL` (ARM64).",
        "Vec16u8#sad": "Computes the Sum of Absolute Differences across 16 bytes for video/image block matching.",
        "find_byte": "AVX2 32-byte / SSE-NEON 16-byte SIMD byte search returning the first index of `needle` or `-1`.",
        "eq_byte_mask16": "Compares a native `u8x16` vector against `needle` and returns a 16-bit match mask.",
        "dot_i8x16": "Computes a quantized 16-lane signed `Int8` dot product accumulating into `Int32` (`SDOT`/`VPMADDUBSW`).",
        "chunks16": "Formally verified calculation of how many complete 16-byte SIMD chunks fit in `len`.",
        "align4_down": "Formally verified alignment kernel rounding a loop length down to a multiple of 4."
      },
      "examples": [
        {
          "title": "Vectorized FMA Signal Filter with Vec4f64 & Verified Chunking",
          "caption": "Blend two 4-channel audio/sensor vectors using fused multiply-add, clamping, and dot products with zero heap allocations.",
          "code": "module SimdDsp\nno_alloc\n\nimport std.core.simd\n\npub def mix_and_energy(dry: Vec4f64, wet: Vec4f64, gain: Float64) -> Float64\n  g = Vec4f64.splat(gain)\n  # Fused multiply-add: wet * gain + dry, then clamp to [-1.0, 1.0]\n  mixed = wet.fma(g, dry).clamp(-1.0, 1.0)\n  mixed.dot(mixed)\nend\n\ndef main -> Int64\n  dry = Vec4f64.from4(0.25, -0.5, 0.75, 0.1)\n  wet = Vec4f64.from4(0.5, 0.25, 0.5, 0.4)\n  energy = mix_and_energy(dry, wet, 0.5)\n  assert energy > 1.0 && energy < 2.0\n\n  # Partition a 103-element buffer cleanly into 4-wide SIMD chunks + scalar tail\n  vec_len = simd.align4_down(103_u64)\n  assert vec_len == 100_u64 && simd.chunks4(103_u64) == 25_u64\n  0\nend"
        },
        {
          "title": "SIMD Delimiter Scan, Saturating Pixel Blend & Quantized Int8 Dot",
          "caption": "Locate HTTP header newlines with find_byte, brighten 16 pixels without overflow via Vec16u8, and run dot_i8x16.",
          "code": "module SimdBytesAndMl\nno_alloc\n\nimport std.core.simd\n\ndef main -> Int64\n  # 1. Fast AVX2/NEON byte scan for newline (0x0A)\n  req = \"GET /v1/health HTTP/1.1\nHost: api.local\n\".bytes\n  nl = simd.find_byte(req, 10_u8)\n  assert nl == 23\n\n  # 2. Saturating 16-byte pixel brighten (clamps at 255 instead of wrapping)\n  pixels = Vec16u8.splat(240_u8)\n  boost = Vec16u8.splat(30_u8)\n  bright = pixels.saturating_add(boost)\n  assert bright.get(0_u64) == 255_u8\n  assert pixels.sad(bright) == 240_u64 # 16 lanes * |255 - 240|\n\n  # 3. Quantized int8 dot product (16 lanes -> Int32)\n  weights = i8x16.splat(3_i8)\n  acts = i8x16.splat(4_i8)\n  assert simd.dot_i8x16(weights, acts) == 192_i32\n  0\nend"
        }
      ],
      "snippet": "module SimdDsp\nno_alloc\n\nimport std.core.simd\n\npub def mix_and_energy(dry: Vec4f64, wet: Vec4f64, gain: Float64) -> Float64\n  g = Vec4f64.splat(gain)\n  # Fused multiply-add: wet * gain + dry, then clamp to [-1.0, 1.0]\n  mixed = wet.fma(g, dry).clamp(-1.0, 1.0)\n  mixed.dot(mixed)\nend\n\ndef main -> Int64\n  dry = Vec4f64.from4(0.25, -0.5, 0.75, 0.1)\n  wet = Vec4f64.from4(0.5, 0.25, 0.5, 0.4)\n  energy = mix_and_energy(dry, wet, 0.5)\n  assert energy > 1.0 && energy < 2.0\n\n  # Partition a 103-element buffer cleanly into 4-wide SIMD chunks + scalar tail\n  vec_len = simd.align4_down(103_u64)\n  assert vec_len == 100_u64 && simd.chunks4(103_u64) == 25_u64\n  0\nend"
    },
    {
      "name": "std.col.iter",
      "domain": "col",
      "sourceFile": "std/col/iter.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Iterator and Enumerable traits with zero-GC yield methods and lazy adapters.",
      "summary": "Defines Demantoid's two iteration traits—`Iterator[T]` (`next!`) and `Enumerable[T]` (19 zero-GC default methods built on inline `yield`)—alongside concrete iterators (`RangeIter`, `ArrayIter[T]`) and lazy adapters (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`).",
      "why": "Collection types shouldn't each reimplement `map`, `select`, `reduce`, `find`, `any?`, or `min_by`, nor should composing pagination or zipping pipelines force intermediate array allocations.",
      "when": "Import `std.col.iter` to implement `Enumerable[T]` on your own data structures (only `each` is required!), compose lazy iterator chains without materializing intermediate arrays, or construct `RangeIter` and `ArrayIter[T]` cursors. For one-off array slicing/chunking helpers, `std.col.array` is often more concise.",
      "how": "Every default method on `Enumerable[T]` compiles via monomorphized inline `yield` blocks with zero heap-allocated closures and no GC. Lazy adapters (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`) store only value-typed inner iterators and counters on the stack, backed by 2 formally verified progress kernels (`iter_remaining`, `iter_step_count`).",
      "types": [
        "Iterator",
        "Enumerable",
        "RangeIter",
        "ArrayIter",
        "TakeIter",
        "DropIter",
        "StepByIter",
        "ZipIter",
        "EnumerateIter"
      ],
      "functions": [
        "iter_remaining",
        "iter_step_count",
        "range_iter",
        "range_iter_step",
        "array_iter",
        "take_iter",
        "drop_iter",
        "step_by_iter",
        "zip_iter",
        "enumerate_iter",
        "count_range"
      ],
      "typeDocs": {
        "Iterator": "Pull-based iteration trait advancing one element at a time via `next! -> Option[T]`.",
        "Enumerable": "Ruby-style internal-iteration trait requiring only `each` and providing 19 zero-GC default methods (`map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `min_by`, `max_by`, etc.).",
        "RangeIter": "Lazy stepped integer sequence iterator implementing both `Iterator[Int64]` and `Enumerable[Int64]`.",
        "ArrayIter": "Index-based iterator over `Array[T]` with `peek`, `remaining`, `reset!`, and lazy adapter builders.",
        "TakeIter": "Zero-alloc lazy adapter yielding at most `n` elements from an inner `Iterator[T]`.",
        "DropIter": "Zero-alloc lazy adapter skipping the first `n` elements of an inner `Iterator[T]` before yielding.",
        "StepByIter": "Zero-alloc lazy adapter yielding every `step`-th element from an inner `Iterator[T]`.",
        "ZipIter": "Zero-alloc lazy adapter pairing elements `(A, B)` from two iterators until either stops.",
        "EnumerateIter": "Zero-alloc lazy adapter yielding `(index, item)` tuples starting at index 0."
      },
      "fnDocs": {
        "Iterator#next!": "Advances the iterator and returns `Some(item)`, or `None` once exhausted.",
        "Enumerable#each": "Required internal iteration hook yielding each element to the caller's block.",
        "Enumerable#map": "Transforms every yielded element via a `yield` block and collects results into `Array[U]`.",
        "Enumerable#select": "Collects elements for which the `yield` predicate returns `true`.",
        "Enumerable#reject": "Collects elements for which the `yield` predicate returns `false`.",
        "Enumerable#reduce": "Folds all yielded elements into a single accumulator starting from `init`.",
        "Enumerable#find": "Returns the first element matching the `yield` predicate as `Option[T]`.",
        "Enumerable#any?": "Short-circuits and returns `true` if any element satisfies the `yield` predicate.",
        "Enumerable#all?": "Short-circuits and returns `true` if every element satisfies the `yield` predicate.",
        "Enumerable#min_by": "Returns the element minimizing the `Comparable` key produced by the `yield` block.",
        "Enumerable#max_by": "Returns the element maximizing the `Comparable` key produced by the `yield` block.",
        "range_iter": "Constructs a half-open `RangeIter` from `start` up to `stop` with step 1.",
        "range_iter_step": "Constructs a `RangeIter` with an explicit positive or negative `step`.",
        "array_iter": "Wraps an `Array[T]` in an `ArrayIter[T]` cursor.",
        "take_iter": "Wraps any `Iterator[T]` in a lazy `TakeIter` capped at `n` elements.",
        "drop_iter": "Wraps any `Iterator[T]` in a lazy `DropIter` skipping the first `n` elements.",
        "zip_iter": "Pairs two iterators into a lazy `ZipIter` yielding `(A, B)` tuples.",
        "enumerate_iter": "Wraps an iterator in a lazy `EnumerateIter` yielding `(Int64, T)` pairs.",
        "iter_remaining": "Formally verified total kernel computing remaining elements `max(0, len - pos)`.",
        "iter_step_count": "Formally verified total kernel computing how many items a stepped iterator produces."
      },
      "examples": [
        {
          "title": "Lazy Pagination & Zipping Without Intermediate Arrays",
          "caption": "Chain drop_iter, take_iter, zip_iter, and Enumerable#reduce to process paged metric series lazily.",
          "code": "module LazyPipeline\n\nimport std.prelude\nimport std.col.iter\n\ndef main -> Int64\n  # Lazily inspect page 2 (skip 5, take 4) of even timestamps paired with weights\n  timestamps = iter.range_iter_step(100, 200, 2)\n  page = iter.take_iter(iter.drop_iter(timestamps, 5), 4)\n  weights = iter.array_iter([10, 20, 30, 40, 50])\n\n  paired = iter.zip_iter(page, weights)\n  weighted_sum = paired.reduce(0) do |acc, pair|\n    (ts, w) = pair\n    acc + ts * w\n  end\n\n  puts \"Weighted page sum: #{weighted_sum}\"\n  assert weighted_sum > 0\n  0\nend"
        },
        {
          "title": "Implementing Enumerable[T] on a Custom Struct",
          "caption": "Implement just `each` on a custom Fibonacci sequence struct to unlock map, select, find, and reduce automatically.",
          "code": "module CustomEnumerable\n\nimport std.prelude\nimport std.col.iter\n\npub struct FibLimit\n  limit: Int64\nend\n\nimpl Enumerable[Int64] for FibLimit\n  pub def each\n    a = 0\n    b = 1\n    while a <= @limit\n      yield a\n      nxt = a + b\n      a = b\n      b = nxt\n    end\n  end\nend\n\ndef main -> Int64\n  fibs = FibLimit.new(limit: 100)\n  evens = fibs.select do |x| x % 2 == 0 end\n  sum_evens = fibs.reduce(0) do |acc, x|\n    if x % 2 == 0 then acc + x else acc end\n  end\n  first_big = fibs.find do |x| x > 50 end\n\n  puts \"Even Fibs <= 100 count=#{evens.size}, sum=#{sum_evens}\"\n  assert sum_evens == 44\n  assert (first_big ?? 0) == 55\n  0\nend"
        }
      ],
      "snippet": "module LazyPipeline\n\nimport std.prelude\nimport std.col.iter\n\ndef main -> Int64\n  # Lazily inspect page 2 (skip 5, take 4) of even timestamps paired with weights\n  timestamps = iter.range_iter_step(100, 200, 2)\n  page = iter.take_iter(iter.drop_iter(timestamps, 5), 4)\n  weights = iter.array_iter([10, 20, 30, 40, 50])\n\n  paired = iter.zip_iter(page, weights)\n  weighted_sum = paired.reduce(0) do |acc, pair|\n    (ts, w) = pair\n    acc + ts * w\n  end\n\n  puts \"Weighted page sum: #{weighted_sum}\"\n  assert weighted_sum > 0\n  0\nend"
    },
    {
      "name": "std.col.map",
      "domain": "col",
      "sourceFile": "std/col/map.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Generic open-addressing Map[K, V] with StrView lookups, tally, and group_by.",
      "summary": "Provides Demantoid's monomorphized generic hash table `Map[K: Hashable + Equatable, V]`, its `MapIter[K, V]` cursor, 4 formally verified open-addressing capacity/probing kernels, and ergonomic `tally` and `group_by` aggregation helpers.",
      "why": "Key-value indexing, frequency counting, and bucketed grouping are pervasive in applications and compilers, and need cache-friendly open addressing with zero-GC ownership semantics.",
      "when": "Import `std.col.map` for general-purpose associative maps, frequency histograms (`tally`), or bucketed partitions (`group_by`). Use `std.col.deque` (`LruCache[K, V]`) when you need bounded capacity with automatic least-recently-used eviction, or `std.col.set` when you only track keys.",
      "how": "Backed by power-of-two linear-probing open addressing with tombstone states (`0 = Empty`, `1 = Occupied`, `2 = Tombstone`) and automatic rehashing above 70% load (`map_max_load`). `Map[K, V]` implements `Enumerable[(K, V)]` for `for (k, v) in m` loops and supports heterogeneous zero-alloc `StrView` lookups on `Map[String, V]`. Four capacity and probing kernels are formally verified.",
      "types": [
        "Map",
        "MapIter"
      ],
      "functions": [
        "map_next_cap",
        "map_probe_slot",
        "map_max_load",
        "map_probe_advance",
        "tally",
        "group_by"
      ],
      "typeDocs": {
        "Map": "Monomorphized open-addressing hash map `Map[K: Hashable + Equatable, V]` with amortized O(1) lookup/insert/delete and `Enumerable[(K, V)]` support.",
        "MapIter": "Owned key-value snapshot iterator implementing `Iterator[(K, V)]` and `Enumerable[(K, V)]`."
      },
      "fnDocs": {
        "Map#with_capacity": "Pre-allocates a `Map[K, V]` sized for at least `n` entries before rehashing.",
        "Map#new": "Creates an empty `Map[K, V]` with default initial capacity.",
        "Map#set!": "Inserts or overwrites the value associated with key `k`, rehashing automatically when load exceeds 70%.",
        "Map#get": "Looks up `k` and returns `Some(v)` if present or `None` otherwise.",
        "Map#get_or": "Returns the stored value for `k`, or `fallback` when the key is absent.",
        "Map#has?": "Returns `true` if `k` currently exists in the map.",
        "Map#delete!": "Removes `k` using a tombstone slot and returns the previous value as `Option[V]`.",
        "Map#keys": "Collects all active keys into a new `Array[K]`.",
        "Map#values": "Collects all active values into a new `Array[V]`.",
        "Map#size": "Returns the number of live key-value entries in the map.",
        "Map#clear!": "Removes all entries while retaining the underlying slot buffer.",
        "Map#iter": "Returns a `MapIter[K, V]` over the map's current `(K, V)` pairs.",
        "tally": "Counts element frequencies in `items`, returning `Map[K, Int64]`.",
        "group_by": "Groups elements of `items` into `Map[K, Array[T]]` keyed by the result of a `yield` block.",
        "map_next_cap": "Formally verified capacity growth kernel ensuring even power-of-two growth `> cap`.",
        "map_probe_slot": "Formally verified wrap-around slot calculation avoiding integer overflow."
      },
      "examples": [
        {
          "title": "Frequency Analysis & Bucket Grouping with tally and group_by",
          "caption": "Count HTTP status codes with map.tally and group endpoint paths by status class with map.group_by.",
          "code": "module LogAggregator\n\nimport std.prelude\nimport std.col.map\n\npub struct RequestLog\n  path: String\n  status: Int64\nend\n\ndef main -> Int64\n  codes = [200, 200, 404, 500, 200, 404, 201]\n  counts = map.tally(codes)\n  puts \"200 OK count: #{counts.get_or(200, 0)}\"\n  assert counts.get_or(404, 0) == 2\n\n  logs = [\n    RequestLog.new(path: \"/health\", status: 200),\n    RequestLog.new(path: \"/orders\", status: 201),\n    RequestLog.new(path: \"/missing\", status: 404),\n    RequestLog.new(path: \"/pay\", status: 500)\n  ]\n  by_class = map.group_by(logs) do |r| r.status / 100 end\n\n  for (cls, entries) in by_class\n    puts \"#{cls}xx -> #{entries.size} request(s)\"\n  end\n  if Some(ok_entries) = by_class.get(2) then assert ok_entries.size == 2_u64 else assert false end\n  0\nend"
        },
        {
          "title": "Pre-Sized Symbol Table with Safe Updates & Deletion",
          "caption": "Build a pre-allocated configuration map, look up defaults with get_or, delete stale entries, and iterate pairs.",
          "code": "module EnvConfig\n\nimport std.prelude\nimport std.col.map\n\ndef main -> Int64\n  cfg = Map[String, Int64].with_capacity(32)\n  cfg.set!(\"max_conns\", 256)\n  cfg.set!(\"timeout_ms\", 5000)\n  cfg.set!(\"retries\", 3)\n\n  # Heterogeneous lookup & safe fallback\n  retries = cfg.get_or(\"retries\", 1)\n  workers = cfg.get_or(\"workers\", 8)\n  assert retries == 3 && workers == 8\n\n  if removed = cfg.delete!(\"retries\")\n    puts \"Removed deprecated retries=#{removed}\"\n  end\n  assert !cfg.has?(\"retries\") && cfg.size == 2\n\n  for (k, v) in cfg\n    puts \"  #{k} = #{v}\"\n  end\n  0\nend"
        }
      ],
      "snippet": "module LogAggregator\n\nimport std.prelude\nimport std.col.map\n\npub struct RequestLog\n  path: String\n  status: Int64\nend\n\ndef main -> Int64\n  codes = [200, 200, 404, 500, 200, 404, 201]\n  counts = map.tally(codes)\n  puts \"200 OK count: #{counts.get_or(200, 0)}\"\n  assert counts.get_or(404, 0) == 2\n\n  logs = [\n    RequestLog.new(path: \"/health\", status: 200),\n    RequestLog.new(path: \"/orders\", status: 201),\n    RequestLog.new(path: \"/missing\", status: 404),\n    RequestLog.new(path: \"/pay\", status: 500)\n  ]\n  by_class = map.group_by(logs) do |r| r.status / 100 end\n\n  for (cls, entries) in by_class\n    puts \"#{cls}xx -> #{entries.size} request(s)\"\n  end\n  if Some(ok_entries) = by_class.get(2) then assert ok_entries.size == 2_u64 else assert false end\n  0\nend"
    },
    {
      "name": "std.col.set",
      "domain": "col",
      "sourceFile": "std/col/set.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Generic open-addressing Set[T] with O(1) membership and full set algebra.",
      "summary": "Provides a monomorphized generic hash set `Set[T: Hashable + Equatable]` with amortized O(1) membership, insertion, and removal, complete set algebra (`union`, `intersection`, `difference`, `subset?`, `disjoint?`), `SetIter[T]`, `Enumerable[T]` support, and 3 formally verified probing/capacity kernels.",
      "why": "Deduplicating streams, checking RBAC permissions, tracking visited graph nodes, and computing diffs between tag sets are cleaner and faster with a dedicated set algebra API than with dummy `Map[T, Bool]` boilerplate.",
      "when": "Import `std.col.set` for arbitrary `Hashable + Equatable` keys such as strings, IDs, or structs. For dense non-negative integer domains, prefer `BitSet64`/`BitSet256` (`std.core.bits`) or `BitVec` (`std.col.deque`) for much tighter memory footprint and bitwise speed.",
      "how": "Uses power-of-two linear-probing open addressing with tombstones and automatic rehashing governed by 3 formally verified kernels (`set_next_cap`, `set_max_load`, `set_probe_advance`). Implements `Enumerable[T]` so `for x in set`, `.select`, and `.reduce` compile with zero-GC inline `yield`.",
      "types": [
        "Set",
        "SetIter"
      ],
      "functions": [
        "set_next_cap",
        "set_max_load",
        "set_probe_advance"
      ],
      "typeDocs": {
        "Set": "Generic open-addressing hash set `Set[T: Hashable + Equatable]` offering amortized O(1) lookup, set algebra, and `Enumerable[T]`.",
        "SetIter": "Snapshot iterator over a set's elements implementing `Iterator[T]` and `Enumerable[T]`."
      },
      "fnDocs": {
        "Set#with_capacity": "Pre-allocates a `Set[T]` sized for at least `n` elements before rehashing.",
        "Set#new": "Creates an empty `Set[T]` with default capacity.",
        "Set#add!": "Inserts `v` into the set, returning `true` if it was newly added or `false` if already present.",
        "Set#remove!": "Removes `v` from the set, returning `true` if it existed.",
        "Set#has?": "Returns `true` if `v` is a member of the set in amortized O(1) time.",
        "Set#size": "Returns the number of unique elements currently stored.",
        "Set#empty?": "Returns `true` when the set contains zero elements.",
        "Set#to_array": "Materializes all set elements into a new `Array[T]`.",
        "Set#clear!": "Removes all elements from the set while keeping allocated slot storage.",
        "Set#union": "Returns a new `Set[T]` containing elements present in either `self` or `other`.",
        "Set#intersection": "Returns a new `Set[T]` containing elements present in both `self` and `other`.",
        "Set#difference": "Returns a new `Set[T]` containing elements in `self` that are absent from `other`.",
        "Set#subset?": "Returns `true` when every element of `self` is also in `other`.",
        "Set#disjoint?": "Returns `true` when `self` and `other` share no common elements.",
        "set_next_cap": "Formally verified capacity growth kernel guaranteeing even growth strictly above `cap`.",
        "set_probe_advance": "Formally verified linear-probe wrap step staying strictly within `0...cap`."
      },
      "examples": [
        {
          "title": "RBAC Permission Checks & Role Diffs with Set Algebra",
          "caption": "Verify required endpoint permissions with subset?, detect forbidden scopes with disjoint?, and compute missing grants with difference.",
          "code": "module RbacPolicy\n\nimport std.prelude\nimport std.col.set\n\ndef make_set(items: Array[String]) -> Set[String]\n  s = Set[String].with_capacity(items.size.to_int)\n  for item in items\n    _ = s.add!(item)\n  end\n  s\nend\n\ndef main -> Int64\n  user_perms = make_set([\"read:orders\", \"write:orders\", \"read:profile\"])\n  required   = make_set([\"read:orders\", \"write:orders\"])\n  admin_only = make_set([\"delete:tenant\", \"rotate:keys\"])\n\n  assert required.subset?(user_perms)\n  assert user_perms.disjoint?(admin_only)\n\n  # Compute which permissions an upgrade would add\n  target_role = user_perms.union(make_set([\"export:csv\", \"read:audit\"]))\n  added = target_role.difference(user_perms)\n  puts \"New permissions granted: #{added.size}\"\n  assert added.has?(\"export:csv\") && added.size == 2\n  0\nend"
        },
        {
          "title": "Streaming Deduplication & Cycle Detection",
          "caption": "Use Set#add!'s boolean return value to emit only first-seen event IDs in a single pass.",
          "code": "module EventDedup\n\nimport std.prelude\nimport std.col.set\n\ndef main -> Int64\n  incoming = [101, 204, 101, 309, 204, 412, 309]\n  seen = Set[Int64].with_capacity(incoming.size.to_int)\n  unique = Array[Int64].new\n\n  for id in incoming\n    # add! returns true only the first time an ID is inserted\n    if seen.add!(id)\n      unique.push!(id)\n    end\n  end\n\n  puts \"Accepted #{unique.size} unique events out of #{incoming.size}\"\n  assert unique.size == 4_u64\n  assert seen.has?(412) && !seen.has?(999)\n  0\nend"
        }
      ],
      "snippet": "module RbacPolicy\n\nimport std.prelude\nimport std.col.set\n\ndef make_set(items: Array[String]) -> Set[String]\n  s = Set[String].with_capacity(items.size.to_int)\n  for item in items\n    _ = s.add!(item)\n  end\n  s\nend\n\ndef main -> Int64\n  user_perms = make_set([\"read:orders\", \"write:orders\", \"read:profile\"])\n  required   = make_set([\"read:orders\", \"write:orders\"])\n  admin_only = make_set([\"delete:tenant\", \"rotate:keys\"])\n\n  assert required.subset?(user_perms)\n  assert user_perms.disjoint?(admin_only)\n\n  # Compute which permissions an upgrade would add\n  target_role = user_perms.union(make_set([\"export:csv\", \"read:audit\"]))\n  added = target_role.difference(user_perms)\n  puts \"New permissions granted: #{added.size}\"\n  assert added.has?(\"export:csv\") && added.size == 2\n  0\nend"
    },
    {
      "name": "std.col.deque",
      "domain": "col",
      "sourceFile": "std/col/deque.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Deque, min-heap BinaryHeap, O(1) LruCache, dynamic BitVec, and UnionFind (DSU).",
      "summary": "Bundles five production algorithmic data structures backed by 11 formally verified invariants and index kernels: circular `Deque[T]`, generic min-heap `BinaryHeap[T: Comparable]`, O(1) `LruCache[K, V]`, dynamic `BitVec`, and `UnionFind` (disjoint-set union with path compression and union by rank).",
      "why": "BFS queues, Dijkstra/A* priority schedulers, bounded response caches, dynamic bloom/sieve bitsets, and connected-components clustering appear constantly in systems and algorithms, and each is subtle to implement correctly in O(1)/O(log n).",
      "when": "Import `std.col.deque` whenever you need O(1) front/back queue operations (`Deque`), min-priority extraction (`BinaryHeap`), bounded eviction caching (`LruCache`), arbitrarily large dynamic bitsets (`BitVec`), or equivalence classes (`UnionFind`). For fixed stack-only queues in `no_alloc` code, use `std.core.mem` (`RingBuf*`) or `std.core.bits` (`BitSet64`/`BitSet256`).",
      "how": "`Deque[T]` uses a circular array with verified wrap-around arithmetic (`ring_next`, `ring_prev`, `ring_index`) and implements `Enumerable[T]`. `BinaryHeap[T]` is a min-heap (smallest element at top) backed by verified parent/child kernels. `LruCache[K, V]` pairs an open-addressed table with an intrusive index-based doubly-linked list (zero pointer chasing, zero GC), and `UnionFind` carries verified invariants (`@count <= @n`).",
      "types": [
        "Deque",
        "DequeIter",
        "BinaryHeap",
        "LruCache",
        "BitVec",
        "UnionFind"
      ],
      "functions": [
        "ring_next",
        "ring_prev",
        "ring_index",
        "heap_parent",
        "heap_left",
        "heap_right",
        "bitvec_word",
        "bitvec_offset"
      ],
      "typeDocs": {
        "Deque": "Growable double-ended circular queue `Deque[T]` with O(1) amortized push/pop at both ends and `Enumerable[T]` support.",
        "DequeIter": "Forward snapshot iterator over a `Deque[T]` implementing `Iterator[T]` and `Enumerable[T]`.",
        "BinaryHeap": "Generic min-heap priority queue `BinaryHeap[T: Comparable]` extracting the minimum element in O(log n) time.",
        "LruCache": "Bounded O(1) Least-Recently-Used cache `LruCache[K: Hashable + Equatable, V]` using an arena-indexed doubly-linked list and open-addressed lookup table.",
        "BitVec": "Dynamically sized heap bitvector (`invariant @nbits >= 0`) supporting bit queries, popcount, and `union`/`intersect`/`difference`.",
        "UnionFind": "Disjoint-set union (DSU) structure (`invariant @count <= @n`) with path compression, union by rank, and component-size tracking."
      },
      "fnDocs": {
        "Deque#push_back!": "Appends `val` to the back of the deque in amortized O(1) time.",
        "Deque#push_front!": "Prepends `val` to the front of the deque in amortized O(1) time.",
        "Deque#pop_front!": "Removes and returns the front element as `Option[T]` in O(1) time.",
        "Deque#pop_back!": "Removes and returns the back element as `Option[T]` in O(1) time.",
        "BinaryHeap#push!": "Inserts `val` into the min-heap and sifts up in O(log n) time.",
        "BinaryHeap#pop!": "Removes and returns the smallest element (`Option[T]`) in O(log n) time.",
        "BinaryHeap#peek": "Returns `Some(min_val)` without removing it, or `None` if empty.",
        "LruCache#with_capacity": "Creates a bounded `LruCache[K, V]` holding up to `cap` entries before evicting the least-recently used key.",
        "LruCache#get!": "Looks up `k` in O(1) and promotes it to most-recently-used position.",
        "LruCache#put!": "Inserts or updates `(k, v)` in O(1), evicting the LRU entry if at capacity.",
        "BitVec#with_bits": "Creates a zero-initialized `BitVec` with `n` addressable bits.",
        "BitVec#set!": "Sets bit `idx` to 1 (growing if needed).",
        "BitVec#count": "Counts total 1-bits across all 64-bit words using hardware `popcount`.",
        "UnionFind#new": "Initializes `n` singleton disjoint sets `0...n`.",
        "UnionFind#union!": "Merges the components of `a` and `b` by rank, returning `true` if they were previously separate.",
        "UnionFind#connected!": "Returns `true` if `a` and `b` belong to the same connected component.",
        "UnionFind#components": "Formally verified getter returning the current number of disjoint components."
      },
      "examples": [
        {
          "title": "O(1) Bounded LruCache & Min-Heap Task Scheduler",
          "caption": "Combine LruCache for hot session lookups with BinaryHeap (min-heap) to dispatch the earliest-deadline jobs first.",
          "code": "module CacheAndScheduler\n\nimport std.prelude\nimport std.col.deque\n\npub struct Job\n  deadline_ms: Int64\n  id: Int64\nend\n\nimpl Comparable for Job\n  pub def compare(other: Job) -> Int64\n    @deadline_ms - other.deadline_ms\n  end\nend\n\ndef main -> Int64\n  # 1. Bounded LRU cache of capacity 2\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"alpha\", 10)\n  cache.put!(\"beta\", 20)\n  assert (cache.get!(\"alpha\") ?? 0) == 10 # promotes \"alpha\"\n  cache.put!(\"gamma\", 30)                # evicts \"beta\"\n  assert !cache.has?(\"beta\") && cache.has?(\"alpha\")\n\n  # 2. Min-heap scheduler pops smallest deadline first\n  pq = BinaryHeap[Job].new\n  pq.push!(Job.new(deadline_ms: 500, id: 1))\n  pq.push!(Job.new(deadline_ms: 120, id: 2))\n  pq.push!(Job.new(deadline_ms: 300, id: 3))\n\n  first = pq.pop! or return 1\n  puts \"Next job id=#{first.id} due at #{first.deadline_ms}ms\"\n  assert first.id == 2\n  0\nend"
        },
        {
          "title": "Connected Components with UnionFind & Work-Stealing Deque",
          "caption": "Cluster network hosts with UnionFind and traverse work items FIFO with Deque.",
          "code": "module ClusterTopology\n\nimport std.prelude\nimport std.col.deque\n\ndef main -> Int64\n  # 6 servers: link (0,1), (1,2), and (3,4)\n  uf = UnionFind.new(6)\n  assert uf.union!(0, 1)\n  assert uf.union!(1, 2)\n  assert uf.union!(3, 4)\n\n  assert uf.connected!(0, 2)\n  assert !uf.connected!(0, 3)\n  assert uf.component_size!(0) == 3\n  assert uf.components == 3 # {0,1,2}, {3,4}, {5}\n\n  # FIFO work queue using Deque\n  q = Deque[Int64].new\n  q.push_back!(10)\n  q.push_back!(20)\n  q.push_front!(5)\n  assert (q.pop_front! ?? 0) == 5\n  assert (q.pop_back! ?? 0) == 20\n  puts \"Clusters=#{uf.components}, remaining queue=#{q.size}\"\n  0\nend"
        }
      ],
      "snippet": "module CacheAndScheduler\n\nimport std.prelude\nimport std.col.deque\n\npub struct Job\n  deadline_ms: Int64\n  id: Int64\nend\n\nimpl Comparable for Job\n  pub def compare(other: Job) -> Int64\n    @deadline_ms - other.deadline_ms\n  end\nend\n\ndef main -> Int64\n  # 1. Bounded LRU cache of capacity 2\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"alpha\", 10)\n  cache.put!(\"beta\", 20)\n  assert (cache.get!(\"alpha\") ?? 0) == 10 # promotes \"alpha\"\n  cache.put!(\"gamma\", 30)                # evicts \"beta\"\n  assert !cache.has?(\"beta\") && cache.has?(\"alpha\")\n\n  # 2. Min-heap scheduler pops smallest deadline first\n  pq = BinaryHeap[Job].new\n  pq.push!(Job.new(deadline_ms: 500, id: 1))\n  pq.push!(Job.new(deadline_ms: 120, id: 2))\n  pq.push!(Job.new(deadline_ms: 300, id: 3))\n\n  first = pq.pop! or return 1\n  puts \"Next job id=#{first.id} due at #{first.deadline_ms}ms\"\n  assert first.id == 2\n  0\nend"
    },
    {
      "name": "std.col.array",
      "domain": "col",
      "sourceFile": "std/col/array.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Generic Array[T] slicing, chunking, sliding windows, deduplication, join, and linspace.",
      "summary": "Provides functional, bounds-safe generic helpers over `Array[T]`: safe accessors (`first`, `last`, `min`, `max`, `index_of`), partitioning (`take`, `drop`, `slice`, `chunks`, `windows`), composition (`concat`, `zip`, `flatten`, `uniq`, `fill`, `join`), numeric reducers (`sum_i64`, `sum_f64`, `product_i64`, `linspace`), and 2 formally verified count kernels.",
      "why": "Common array transformations such as batching requests into fixed chunks, computing sliding-window averages, deduplicating while preserving order, or joining printable elements shouldn't require hand-written index loops.",
      "when": "Import `std.col.array` for concise, allocating high-level operations on `Array[T]`. For in-place zero-alloc sorting, reversing, or binary search, use `std.col.algo`; for lazy pipelines without intermediate arrays, use `std.col.iter`.",
      "how": "All generic helpers are statically monomorphized over `Array[T]` using prelude trait bounds (`Equatable`, `Comparable`, `Hashable`, `Printable`) only where required. `chunk_count` and `window_count` are formally verified to compute exact partition counts without division-by-zero or negative underflow.",
      "types": [],
      "functions": [
        "chunk_count",
        "window_count",
        "first",
        "last",
        "min",
        "max",
        "contains?",
        "index_of",
        "take",
        "drop",
        "slice",
        "concat",
        "uniq",
        "zip",
        "fill",
        "chunks",
        "windows",
        "flatten",
        "join",
        "sum_i64",
        "sum_f64",
        "product_i64",
        "linspace"
      ],
      "typeDocs": {},
      "fnDocs": {
        "chunk_count": "Formally verified total kernel computing the exact number of chunks of `chunk_size` covering `n` elements.",
        "window_count": "Formally verified total kernel computing the number of contiguous sliding windows of `win_size` over `n` elements.",
        "first": "Returns `Some(arr[0])` or `None` when the array is empty.",
        "last": "Returns the final element as `Option[T]`, or `None` when empty.",
        "min": "Returns the minimum element of a `Comparable` array, or `None` if empty.",
        "max": "Returns the maximum element of a `Comparable` array, or `None` if empty.",
        "contains?": "Linearly checks whether `target` exists in `arr` using `Equatable`.",
        "index_of": "Returns the first 0-based index of `target` as `Option[Int64]`.",
        "slice": "Returns a new `Array[T]` copying elements in the clamped half-open range `[start, stop)`.",
        "uniq": "Returns a new `Array[T]` preserving first-seen order while removing duplicates via `Set[T]`.",
        "zip": "Combines two arrays into `Array[(A, B)]` truncated to the shorter length.",
        "chunks": "Splits `arr` into non-overlapping sub-arrays of at most `size` elements.",
        "windows": "Produces overlapping contiguous sliding windows of exact length `size`.",
        "flatten": "Flattens an `Array[Array[T]]` one level deep into a single `Array[T]`.",
        "join": "Formats every `Printable` element and concatenates them separated by `sep`.",
        "sum_f64": "Sums all elements of an `Array[Float64]`.",
        "linspace": "Generates `count` evenly spaced `Float64` samples spanning `[start, stop]`."
      },
      "examples": [
        {
          "title": "Batching API Calls with chunks & Moving Averages with windows",
          "caption": "Split IDs into fixed-size batches with array.chunks and compute a 3-point moving average with array.windows and sum_f64.",
          "code": "module BatchAndSmooth\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  # 1. Split 7 job IDs into API batches of size 3\n  ids = [101, 102, 103, 104, 105, 106, 107]\n  batches = array.chunks(ids, 3)\n  assert batches.size.to_int == array.chunk_count(7, 3)\n  for b in batches\n    puts \"Batch: [#{array.join(b, \", \")}]\"\n  end\n\n  # 2. Compute 3-sample moving average over sensor readings\n  readings = [10.0, 14.0, 12.0, 18.0, 20.0]\n  wins = array.windows(readings, 3)\n  assert wins.size.to_int == array.window_count(5, 3)\n  avgs = Array[Float64].new\n  for w in wins\n    avgs.push!(array.sum_f64(w) / 3.0)\n  end\n  puts \"Moving averages: [#{array.join(avgs, \", \")}]\"\n  assert (array.first(avgs) ?? 0.0) == 12.0\n  0\nend"
        },
        {
          "title": "Order-Preserving Deduplication, Flattening & Linspace Sampling",
          "caption": "Flatten nested tag groups, deduplicate while preserving order, and generate evenly spaced evaluation grid points.",
          "code": "module TagsAndGrid\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  groups = [\n    [\"core\", \"simd\", \"no_alloc\"],\n    [\"simd\", \"verified\", \"core\"]\n  ]\n  merged = array.uniq(array.flatten(groups))\n  puts \"Unique tags: #{array.join(merged, \" | \")}\"\n  assert merged.size == 4_u64\n  assert (array.index_of(merged, \"verified\") ?? -1) == 3\n\n  # Generate 5 evenly spaced grid points from 0.0 to 1.0\n  grid = array.linspace(0.0, 1.0, 5)\n  assert grid.size == 5_u64\n  assert (array.first(grid) ?? -1.0) == 0.0 && (array.last(grid) ?? -1.0) == 1.0\n  0\nend"
        }
      ],
      "snippet": "module BatchAndSmooth\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  # 1. Split 7 job IDs into API batches of size 3\n  ids = [101, 102, 103, 104, 105, 106, 107]\n  batches = array.chunks(ids, 3)\n  assert batches.size.to_int == array.chunk_count(7, 3)\n  for b in batches\n    puts \"Batch: [#{array.join(b, \", \")}]\"\n  end\n\n  # 2. Compute 3-sample moving average over sensor readings\n  readings = [10.0, 14.0, 12.0, 18.0, 20.0]\n  wins = array.windows(readings, 3)\n  assert wins.size.to_int == array.window_count(5, 3)\n  avgs = Array[Float64].new\n  for w in wins\n    avgs.push!(array.sum_f64(w) / 3.0)\n  end\n  puts \"Moving averages: [#{array.join(avgs, \", \")}]\"\n  assert (array.first(avgs) ?? 0.0) == 12.0\n  0\nend"
    },
    {
      "name": "std.col.algo",
      "domain": "col",
      "sourceFile": "std/col/algo.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "In-place zero-alloc introsort, binary search, dedup, Kadane, and Levenshtein distance.",
      "summary": "Provides generic in-place sorting and search algorithms over `Array[T]` (`sort!`, `sorted?`, `binary_search`, `lower_bound`, `upper_bound`, `reverse!`, `dedup!`), dynamic-programming kernels (`kadane_f64`, `levenshtein`), and 3 formally verified arithmetic helpers (`bsearch_midpoint`, `merge_end`, `min3_i64`).",
      "why": "Hand-rolled binary searches suffer from `(lo + hi) / 2` overflow and off-by-one loops, while naive quicksort degrades to O(n^2) on adversarial inputs. `std.col.algo` delivers guaranteed O(n log n) worst-case sorting and verified midpoint bounds.",
      "when": "Import `std.col.algo` to sort arrays in place, query sorted tables with exact/range binary search, deduplicate adjacent sorted runs (`dedup!`), find maximum contiguous subarray profit (`kadane_f64`), or score fuzzy string similarity (`levenshtein`). For order-preserving deduplication of unsorted arrays, use `std.col.array` (`uniq`).",
      "how": "`sort![T: Comparable]` implements an iterative in-place introsort (median-of-3 Hoare quicksort, insertion sort for runs <= 16, heapsort fallback at depth `2 * floor(log2(n))`) using a fixed 64-entry stack with zero heap allocations. `bsearch_midpoint` is formally verified to compute `lo + (hi - lo) / 2` without signed overflow.",
      "types": [],
      "functions": [
        "bsearch_midpoint",
        "merge_end",
        "min3_i64",
        "sort!",
        "sorted?",
        "binary_search",
        "lower_bound",
        "upper_bound",
        "reverse!",
        "dedup!",
        "kadane_f64",
        "levenshtein"
      ],
      "typeDocs": {},
      "fnDocs": {
        "bsearch_midpoint": "Formally verified total kernel computing `lo + (hi - lo) / 2` immune to `(lo + hi)` overflow.",
        "merge_end": "Formally verified total kernel clamping a merge slice boundary `min(start + width, n)`.",
        "min3_i64": "Formally verified 3-way minimum helper used in edit-distance dynamic programming.",
        "sort!": "Sorts `arr` in ascending order in place using iterative introsort (O(n log n) worst case, zero heap allocations).",
        "sorted?": "Checks in O(n) time whether `arr` is sorted in non-decreasing order.",
        "binary_search": "Searches a sorted `Array[T]` in O(log n) time, returning `Some(idx)` if found or `None`.",
        "lower_bound": "Returns the first index in a sorted array where `arr[i] >= target` (insertion point).",
        "upper_bound": "Returns the first index in a sorted array where `arr[i] > target`.",
        "reverse!": "Reverses the elements of `arr` in place in O(n) time with zero allocations.",
        "dedup!": "Removes consecutive duplicate elements from `arr` in place (typically called right after `sort!`).",
        "kadane_f64": "Computes the maximum contiguous subarray sum of an `Array[Float64]` in O(n) time via Kadane's algorithm.",
        "levenshtein": "Computes the exact Levenshtein edit distance (insertions, deletions, substitutions) between two `StrView` values."
      },
      "examples": [
        {
          "title": "Sort, Deduplicate & Range-Query Sorted Timestamps",
          "caption": "Sort timestamps in place with zero heap allocations, collapse duplicates with dedup!, and count items in a time window via lower_bound/upper_bound.",
          "code": "module TimeWindowIndex\n\nimport std.prelude\nimport std.col.algo\n\ndef count_in_window(sorted_ts: Array[Int64], lo: Int64, hi: Int64) -> Int64\n  left = algo.lower_bound(sorted_ts, lo)\n  right = algo.upper_bound(sorted_ts, hi)\n  right - left\nend\n\ndef main -> Int64\n  ts = [1700, 1200, 1500, 1200, 1900, 1500, 1350]\n  algo.sort!(mut ts)\n  assert algo.sorted?(ts)\n\n  algo.dedup!(mut ts) # [1200, 1350, 1500, 1700, 1900]\n  assert ts.size == 5_u64\n\n  if idx = algo.binary_search(ts, 1500)\n    puts \"Found 1500 at index #{idx}\"\n    assert idx == 2\n  end\n\n  in_win = count_in_window(ts, 1300, 1750)\n  puts \"Events in [1300..1750]: #{in_win}\"\n  assert in_win == 3\n  0\nend"
        },
        {
          "title": "Fuzzy CLI Command Suggestions & Peak P&L Subarray",
          "caption": "Suggest the closest valid subcommand using algo.levenshtein and find the highest-return trading streak using algo.kadane_f64.",
          "code": "module FuzzyAndKadane\n\nimport std.prelude\nimport std.col.algo\n\ndef closest_command(typed: StrView, commands: Array[String]) -> String\n  best = commands[0]\n  best_dist = algo.levenshtein(typed, best)\n  for cmd in commands\n    d = algo.levenshtein(typed, cmd)\n    if d < best_dist\n      best_dist = d\n      best = cmd\n    end\n  end\n  best\nend\n\ndef main -> Int64\n  cmds = [\"build\", \"check\", \"verify\", \"audit\", \"test\"]\n  suggestion = closest_command(\"verfy\", cmds)\n  puts \"Did you mean '#{suggestion}'?\"\n  assert suggestion == \"verify\"\n\n  daily_pnl = [-2.5, 4.0, -1.0, 6.5, -3.0, 1.5]\n  best_streak = algo.kadane_f64(daily_pnl)\n  puts \"Peak contiguous return: #{best_streak}\"\n  assert best_streak == 9.5\n  0\nend"
        }
      ],
      "snippet": "module TimeWindowIndex\n\nimport std.prelude\nimport std.col.algo\n\ndef count_in_window(sorted_ts: Array[Int64], lo: Int64, hi: Int64) -> Int64\n  left = algo.lower_bound(sorted_ts, lo)\n  right = algo.upper_bound(sorted_ts, hi)\n  right - left\nend\n\ndef main -> Int64\n  ts = [1700, 1200, 1500, 1200, 1900, 1500, 1350]\n  algo.sort!(mut ts)\n  assert algo.sorted?(ts)\n\n  algo.dedup!(mut ts) # [1200, 1350, 1500, 1700, 1900]\n  assert ts.size == 5_u64\n\n  if idx = algo.binary_search(ts, 1500)\n    puts \"Found 1500 at index #{idx}\"\n    assert idx == 2\n  end\n\n  in_win = count_in_window(ts, 1300, 1750)\n  puts \"Events in [1300..1750]: #{in_win}\"\n  assert in_win == 3\n  0\nend"
    },
    {
      "name": "std.col.range",
      "domain": "col",
      "sourceFile": "std/col/range.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "First-class IntRange intervals with O(1) Gauss summation, clamping, and intersection.",
      "summary": "Provides the value type `IntRange` representing inclusive (`lo..hi`) or half-open (`lo...hi`) integer intervals alongside 7 formally verified theorems and methods for membership, clamping, overlap checks, O(1) Gauss summation, exact intersection (`intersect`), and `Enumerable[Int64]` iteration.",
      "why": "Scheduling windows, page offsets, port ranges, and sharding partitions frequently need reusable interval values that can be clamped, intersected, summed in O(1), and iterated without confusing inclusive vs exclusive endpoints.",
      "when": "Import `std.col.range` when passing integer intervals as data, intersecting scheduling/memory windows, computing O(1) arithmetic-series sums, or feeding an interval into `Enumerable[Int64]` methods. For simple loop counters, native Ruby-style range syntax (`0...n` exclusive or `0..n` inclusive) needs no import.",
      "how": "`IntRange` stores `(lo, hi, inclusive)` as a lightweight value struct implementing `Enumerable[Int64]` and converting to a lazy `RangeIter` via `.iter`. Seven contracts—including `empty?`, `inclusive?`, `contains?`, `range_len_excl`, `range_len_incl`, `range_sum_incl`, and `range_clamp_bound`—are formally verified.",
      "types": [
        "IntRange"
      ],
      "functions": [
        "range_len_excl",
        "range_len_incl",
        "range_sum_incl",
        "range_clamp_bound",
        "intersect"
      ],
      "typeDocs": {
        "IntRange": "Value struct representing an inclusive `[lo, hi]` or exclusive `[lo, hi)` `Int64` interval with O(1) `.sum`, `.clamp`, `.overlap?`, and `Enumerable[Int64]`."
      },
      "fnDocs": {
        "IntRange#inclusive": "Constructs a closed `IntRange` spanning `[lo, hi]` (equivalent to `lo..hi`).",
        "IntRange#exclusive": "Constructs a half-open `IntRange` spanning `[lo, hi)` (equivalent to `lo...hi`).",
        "IntRange#size": "Returns the number of integers contained in the interval (0 when empty).",
        "IntRange#empty?": "Formally verified predicate returning `true` when the interval contains no integers.",
        "IntRange#inclusive?": "Formally verified predicate indicating whether `hi` is included.",
        "IntRange#contains?": "Formally verified membership check respecting inclusive vs exclusive upper bounds.",
        "IntRange#clamp": "Clamps `x` into the interval's inclusive endpoints (returning `@lo` if empty).",
        "IntRange#overlap?": "Returns `true` if two non-empty intervals share at least one integer.",
        "IntRange#sum": "Computes the exact sum of all integers in the interval in O(1) time via Gauss's formula.",
        "IntRange#iter": "Converts the interval into a lazy `RangeIter`.",
        "IntRange#step_array": "Materializes every `step`-th integer in the interval into an `Array[Int64]`.",
        "IntRange#reverse_array": "Materializes the interval in descending order into an `Array[Int64]`.",
        "intersect": "Returns the exact overlapping `Option[IntRange]` of `a` and `b`, or `None` if disjoint.",
        "range_len_excl": "Formally verified length of half-open `[lo, hi)`.",
        "range_len_incl": "Formally verified length of closed `[lo, hi]`.",
        "range_sum_incl": "Formally verified O(1) Gauss sum over non-negative `[lo, hi]`.",
        "range_clamp_bound": "Formally verified clamping kernel proving `lo <= res <= hi`."
      },
      "examples": [
        {
          "title": "Maintenance Window Intersection & Clamping",
          "caption": "Find overlapping deployment windows with range.intersect and clamp user-supplied concurrency settings with IntRange#clamp.",
          "code": "module WindowPlanner\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # Maintenance windows in minutes since midnight (exclusive end)\n  db_window  = IntRange.exclusive(120, 300) # 02:00..05:00\n  app_window = IntRange.exclusive(240, 420) # 04:00..07:00\n\n  assert db_window.overlap?(app_window)\n  if shared = range.intersect(db_window, app_window)\n    puts \"Shared deploy window: #{shared.lo}...#{shared.hi} (#{shared.size} min)\"\n    assert shared.size == 60 && shared.contains?(240)\n  end\n\n  # Clamp user-requested pool size to safe inclusive bounds [4, 64]\n  allowed_pool = IntRange.inclusive(4, 64)\n  assert allowed_pool.clamp(2) == 4\n  assert allowed_pool.clamp(128) == 64\n  assert allowed_pool.clamp(16) == 16\n  0\nend"
        },
        {
          "title": "O(1) Gauss Summation & Enumerable Transformations",
          "caption": "Sum large intervals instantly with IntRange#sum, generate stepped buckets, and filter values via Enumerable[Int64].",
          "code": "module SeriesAnalytics\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # O(1) Gauss sum of 1..1000 without looping\n  one_to_k = IntRange.inclusive(1, 1000)\n  assert one_to_k.sum == 500500\n  assert range.range_sum_incl(1, 1000) == 500500\n\n  # Use Enumerable[Int64] methods directly on IntRange\n  ports = IntRange.inclusive(8000, 8010)\n  even_ports = ports.select do |p| p % 2 == 0 end\n  stepped = ports.step_array(3)\n\n  puts \"Even ports: #{even_ports.size}, stepped(3): #{stepped.size}\"\n  assert even_ports.size == 6_u64\n  assert stepped[0] == 8000 && stepped[1] == 8003\n  0\nend"
        }
      ],
      "snippet": "module WindowPlanner\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # Maintenance windows in minutes since midnight (exclusive end)\n  db_window  = IntRange.exclusive(120, 300) # 02:00..05:00\n  app_window = IntRange.exclusive(240, 420) # 04:00..07:00\n\n  assert db_window.overlap?(app_window)\n  if shared = range.intersect(db_window, app_window)\n    puts \"Shared deploy window: #{shared.lo}...#{shared.hi} (#{shared.size} min)\"\n    assert shared.size == 60 && shared.contains?(240)\n  end\n\n  # Clamp user-requested pool size to safe inclusive bounds [4, 64]\n  allowed_pool = IntRange.inclusive(4, 64)\n  assert allowed_pool.clamp(2) == 4\n  assert allowed_pool.clamp(128) == 64\n  assert allowed_pool.clamp(16) == 16\n  0\nend"
    },
    {
      "name": "std.text.string",
      "domain": "text",
      "sourceFile": "std/text/string.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Ruby-style string slicing, splitting, padding, and case conversion via zero-copy StrView extensions.",
      "summary": "Provides 29 ergonomic text methods attached directly via `extend StrView` (auto-dispatched on both `StrView` and owned `String`) plus module-scoped wrappers, ASCII byte predicates, and formally verified `ascii_to_lower`/`ascii_to_upper` conversions.",
      "why": "Low-level byte indexing is tedious and error-prone when parsing config files, log lines, headers, or identifiers. `std.text.string` brings Ruby-style readability—such as `.chomp`, `.before_char`, `.snake_case`, `.dedent`, and `.truncate`—while preserving Demantoid's zero-GC, value-semantics performance.",
      "when": "Import `std.text.string` for everyday ASCII/UTF-8 text manipulation, delimiter splitting, identifier case conversion, and indentation cleanup. Reach for `std.text.unicode` when you need grapheme clusters, NFC/NFD normalization, or terminal display width, and `std.text.regex` for pattern matching.",
      "how": "Non-allocating slicing operations (`chomp`, `lstrip`, `rstrip`, `first_word`, `before_char`, `after_char`, `before_last`, `after_last`) return zero-copy `StrView` slices pointing into the original buffer without heap allocation. Transforming methods (`replace`, `snake_case`, `center`, `dedent`) allocate a single owned `String`, and `ascii_to_lower`/`ascii_to_upper` are formally verified total functions.",
      "types": [],
      "functions": [
        "ascii_digit?",
        "ascii_upper?",
        "ascii_lower?",
        "ascii_alpha?",
        "ascii_alnum?",
        "ascii_space?",
        "ascii_to_lower",
        "ascii_to_upper",
        "index_of",
        "rindex_of",
        "first_word",
        "before_char",
        "after_char",
        "before_last",
        "after_last",
        "chomp",
        "lstrip",
        "rstrip",
        "split",
        "split_char",
        "lines",
        "words",
        "count_char",
        "count_substr",
        "repeat",
        "replace",
        "replace_first",
        "ljust",
        "rjust",
        "center",
        "truncate",
        "reverse",
        "snake_case",
        "kebab_case",
        "camel_case",
        "pascal_case",
        "title_case",
        "indent",
        "dedent"
      ],
      "typeDocs": {},
      "fnDocs": {
        "ascii_digit?": "Returns `true` if byte `b` is an ASCII decimal digit (`'0'`–`'9'`).",
        "ascii_alpha?": "Returns `true` if byte `b` is an ASCII letter (`'A'`–`'Z'` or `'a'`–`'z'`).",
        "ascii_alnum?": "Returns `true` if byte `b` is an ASCII letter or digit.",
        "ascii_space?": "Returns `true` if byte `b` is ASCII whitespace (`' '`, `\\t`, `\\n`, `\\r`, `\\v`, `\\f`).",
        "ascii_to_lower": "Formally verified total conversion mapping ASCII uppercase `'A'`–`'Z'` to lowercase and leaving all other bytes unchanged.",
        "ascii_to_upper": "Formally verified total conversion mapping ASCII lowercase `'a'`–`'z'` to uppercase and leaving all other bytes unchanged.",
        "index_of": "Finds the first byte index of `needle` inside `text`, returning `None` if absent.",
        "rindex_of": "Finds the last byte index of `needle` inside `text`, returning `None` if absent.",
        "chomp": "Returns a zero-copy `StrView` with a single trailing `\\n` or `\\r\\n` line ending removed.",
        "lstrip": "Returns a zero-copy `StrView` with leading ASCII whitespace trimmed.",
        "rstrip": "Returns a zero-copy `StrView` with trailing ASCII whitespace trimmed.",
        "before_char": "Returns the zero-copy `StrView` prefix before the first occurrence of `sep` (or the whole view if absent).",
        "after_char": "Returns the zero-copy `StrView` suffix after the first occurrence of `sep` (or empty if absent).",
        "before_last": "Returns the zero-copy `StrView` prefix before the final occurrence of `sep`.",
        "after_last": "Returns the zero-copy `StrView` suffix after the final occurrence of `sep`.",
        "split": "Splits the text on every occurrence of substring separator `sep` into an `Array[String]`.",
        "split_char": "Splits the text on every occurrence of single character `sep` into an `Array[String]`.",
        "lines": "Splits text into owned lines, handling both LF (`\\n`) and CRLF (`\\r\\n`) endings.",
        "words": "Splits text on contiguous runs of ASCII whitespace into non-empty tokens.",
        "replace": "Returns a new `String` with all non-overlapping occurrences of `from` replaced by `to`.",
        "replace_first": "Returns a new `String` with only the first occurrence of `from` replaced by `to`.",
        "truncate": "Shortens text to at most `max_len` bytes, appending `ellipsis` when truncated.",
        "snake_case": "Converts camelCase, PascalCase, kebab-case, or spaced text into `snake_case`.",
        "kebab_case": "Converts identifiers or phrases into lowercase `kebab-case`.",
        "camel_case": "Converts separated or titled words into `camelCase`.",
        "pascal_case": "Converts separated or camel-cased words into `PascalCase`.",
        "title_case": "Capitalizes the first ASCII letter of each word.",
        "indent": "Prefixes every line with `spaces` ASCII space characters.",
        "dedent": "Strips the minimum common leading indentation across all non-empty lines."
      },
      "examples": [
        {
          "title": "Zero-Copy Header & Key-Value Parsing",
          "caption": "Uses `extend StrView` slicing methods (`chomp`, `lstrip`, `rstrip`, `before_char`, `after_char`) to parse HTTP-style headers without intermediate heap allocations.",
          "code": "import std.text.string\n\ndef parse_header_line(raw: StrView) -> Option[(String, String)]\n  line = raw.chomp.lstrip.rstrip\n  return None if line.empty?\n  key = line.before_char(':').rstrip.kebab_case\n  val = line.after_char(':').lstrip\n  return None if key.empty?\n  Some((key, val.to_string))\nend\n\ndef demo_headers\n  sample = \"  Content_Type: application/json; charset=utf-8\\r\\n\"\n  match parse_header_line(sample)\n    when Some((k, v)) then puts \"#{k} => #{v}\"\n    when None         then puts \"empty header\"\n  end\nend"
        },
        {
          "title": "Identifier Case Normalization & Code Block Dedenting",
          "caption": "Converts API field names across naming conventions and cleans indented multi-line snippets with `dedent`, `indent`, and `truncate`.",
          "code": "import std.text.string\n\ndef normalize_api_fields(raw_names: Array[String]) -> Array[String]\n  out: Array[String] = []\n  for name in raw_names\n    clean = name.lstrip.rstrip\n    snake = clean.snake_case\n    camel = snake.camel_case\n    out.push!(\"#{snake} -> #{camel} (#{clean.pascal_case})\")\n  end\n  out\nend\n\ndef format_snippet(raw_block: StrView) -> String\n  cleaned = raw_block.dedent.replace(\"\\t\", \"  \")\n  preview = cleaned.truncate(64, \"...\")\n  preview.indent(2)\nend\n\ndef demo_normalize\n  fields = normalize_api_fields([\"  user-firstName \", \"HTTPStatusCode\", \"max_retry_count\"])\n  for f in fields\n    puts f\n  end\n  puts format_snippet(\"    def greet\\n      puts \\\"hi\\\"\\n    end\")\nend"
        }
      ],
      "snippet": "import std.text.string\n\ndef parse_header_line(raw: StrView) -> Option[(String, String)]\n  line = raw.chomp.lstrip.rstrip\n  return None if line.empty?\n  key = line.before_char(':').rstrip.kebab_case\n  val = line.after_char(':').lstrip\n  return None if key.empty?\n  Some((key, val.to_string))\nend\n\ndef demo_headers\n  sample = \"  Content_Type: application/json; charset=utf-8\\r\\n\"\n  match parse_header_line(sample)\n    when Some((k, v)) then puts \"#{k} => #{v}\"\n    when None         then puts \"empty header\"\n  end\nend"
    },
    {
      "name": "std.text.unicode",
      "domain": "text",
      "sourceFile": "std/text/unicode.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Strict RFC 3629 UTF-8 validation, display width, case folding, NFC/NFD normalization, and UAX #29 graphemes.",
      "summary": "Pure-Demantoid Unicode and strict RFC 3629 UTF-8 module with formally verified sequence-length kernels (`utf8_lead_len`, `encoded_len`), 8 `extend StrView` methods, terminal column width, multi-script case folding, NFD/NFC normalization, and UAX #29 grapheme segmentation.",
      "why": "Byte length (`.size`) breaks on accented characters, CJK ideographs, combining marks, and emoji—causing corrupted truncation, misaligned terminal tables, and broken internationalized comparisons. `std.text.unicode` handles scalar values, visual columns, canonical equivalence, and user-perceived graphemes safely.",
      "when": "Import `std.text.unicode` whenever validating untrusted UTF-8 input, aligning multilingual text in terminals, normalizing identifiers/filenames (NFC/NFD), comparing strings case-insensitively across Latin/Greek/Cyrillic, or slicing strings without splitting multi-byte sequences or emoji clusters.",
      "how": "UTF-8 decoding rejects overlong encodings, UTF-16 surrogates (`U+D800`–`U+DFFF`), and scalars above `U+10FFFF` per RFC 3629, backed by verified `utf8_lead_len` and `encoded_len` kernels. Terminal display width accounts for zero-width combining marks and double-width East Asian/emoji characters; `extend StrView` exposes the 8 most common operations directly on `StrView` and `String`.",
      "types": [],
      "functions": [
        "utf8_lead_len",
        "encoded_len",
        "valid_codepoint?",
        "decode_at",
        "valid?",
        "codepoints",
        "char_count",
        "encode_char",
        "from_codepoints",
        "is_combining?",
        "is_wide?",
        "char_width",
        "display_width",
        "is_whitespace?",
        "is_digit?",
        "is_letter?",
        "to_lower_cp",
        "to_upper_cp",
        "to_lower",
        "to_upper",
        "normalize_nfd",
        "normalize_nfc",
        "case_fold_eq?",
        "graphemes",
        "grapheme_count",
        "reverse",
        "truncate"
      ],
      "typeDocs": {},
      "fnDocs": {
        "utf8_lead_len": "Formally verified kernel returning the expected UTF-8 byte length (1–4) from a lead byte, or 0 if invalid.",
        "encoded_len": "Formally verified kernel returning the UTF-8 byte length (1–4) needed to encode scalar `cp`, or 0 if invalid.",
        "valid_codepoint?": "Returns `true` if `cp` is a valid Unicode scalar value (excluding surrogates and values above `0x10FFFF`).",
        "decode_at": "Decodes one strict RFC 3629 scalar at byte offset `pos`, returning `Some((codepoint, next_pos))` or `None`.",
        "valid?": "Validates that the entire byte sequence in `s` is strict RFC 3629 UTF-8.",
        "valid_utf8?": "Extension method on `StrView`/`String` verifying strict RFC 3629 UTF-8 validity.",
        "codepoints": "Decodes `s` into an `Array[Int64]` of Unicode scalar values.",
        "char_count": "Counts the number of Unicode scalar values in `s`.",
        "encode_char": "Encodes a single Unicode scalar `cp` to a UTF-8 `String`, or returns `ParseError` if invalid.",
        "from_codepoints": "Encodes an array of Unicode scalars into a single UTF-8 `String`.",
        "char_width": "Returns the monospace terminal column width (0, 1, or 2) of Unicode scalar `cp`.",
        "display_width": "Computes the total terminal column width of `s`, accounting for CJK wide characters and combining marks.",
        "to_lower": "Converts `s` to lowercase across ASCII, Latin-1, Latin Extended-A, Greek, and Cyrillic.",
        "to_upper": "Converts `s` to uppercase across ASCII, Latin-1, Latin Extended-A, Greek, and Cyrillic.",
        "case_fold_eq?": "Compares two strings for full Unicode case-folding equality (e.g., `\"Straße\"` equals `\"STRASSE\"`).",
        "normalize_nfd": "Decomposes accented characters into canonical NFD base + combining mark sequences.",
        "normalize_nfc": "Composes canonical base + combining mark sequences into precomposed NFC form.",
        "graphemes": "Segments `s` into user-perceived UAX #29 extended grapheme clusters.",
        "grapheme_count": "Counts UAX #29 grapheme clusters in `s`.",
        "reverse": "Reverses `s` at Unicode scalar boundaries without corrupting multi-byte UTF-8 sequences.",
        "truncate": "Truncates `s` to at most `max_chars` Unicode scalars without splitting UTF-8 codepoints."
      },
      "examples": [
        {
          "title": "Canonical Filename Deduplication & Case-Folding Search",
          "caption": "Normalizes macOS NFD vs Linux NFC filenames to canonical NFC and performs international case-insensitive matching with `case_fold_eq?`.",
          "code": "import std.text.unicode\n\ndef canonical_match?(stored_name: StrView, query: StrView) -> Bool\n  return false unless stored_name.valid_utf8? && query.valid_utf8?\n  a = stored_name.normalize_nfc\n  b = query.normalize_nfc\n  unicode.case_fold_eq?(a, b)\nend\n\ndef demo_canonical_lookup\n  mac_nfd = \"Cafe\\u0301_Straße.txt\"\n  linux_nfc = \"café_STRASSE.txt\"\n  puts \"match=#{canonical_match?(mac_nfd, linux_nfc)}\"\n  puts \"nfc_chars=#{mac_nfd.normalize_nfc.char_count} nfd_chars=#{mac_nfd.char_count}\"\nend"
        },
        {
          "title": "Unicode-Safe Terminal Truncation & Grapheme Inspection",
          "caption": "Measures real terminal display columns for mixed Latin, CJK, and emoji text and inspects grapheme clusters safely.",
          "code": "import std.text.unicode\n\ndef summarize_label(label: StrView, max_chars: Int64) -> String\n  short = unicode.truncate(label, max_chars)\n  cols = short.display_width\n  clusters = short.grapheme_count\n  \"#{short} [cols=#{cols}, graphemes=#{clusters}]\"\nend\n\ndef demo_graphemes\n  title = \"Café 東京 🚀\"\n  puts summarize_label(title, 9)\n  for g in title.graphemes\n    puts \"  cluster=#{g} width=#{g.display_width}\"\n  end\nend"
        }
      ],
      "snippet": "import std.text.unicode\n\ndef canonical_match?(stored_name: StrView, query: StrView) -> Bool\n  return false unless stored_name.valid_utf8? && query.valid_utf8?\n  a = stored_name.normalize_nfc\n  b = query.normalize_nfc\n  unicode.case_fold_eq?(a, b)\nend\n\ndef demo_canonical_lookup\n  mac_nfd = \"Cafe\\u0301_Straße.txt\"\n  linux_nfc = \"café_STRASSE.txt\"\n  puts \"match=#{canonical_match?(mac_nfd, linux_nfc)}\"\n  puts \"nfc_chars=#{mac_nfd.normalize_nfc.char_count} nfd_chars=#{mac_nfd.char_count}\"\nend"
    },
    {
      "name": "std.text.fmt",
      "domain": "text",
      "sourceFile": "std/text/fmt.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Unicode-width-aware padding, numeric/radix formatters, IEC byte sizes, and ASCII table rendering.",
      "summary": "Formats integers in arbitrary radices, fixed/scientific floats, thousands-grouped numbers, IEC byte sizes, Unicode display-width-aligned columns, `Printable` collections, structured key-value pairs, and ASCII tables, backed by verified `pad_needed` and `group_sep_count` kernels.",
      "why": "String interpolation handles simple values, but CLI tools, diagnostics, and reports consistently need hex/binary dumps, fixed-decimal metrics, human-readable byte counts (`GiB`/`MiB`), and tables that align properly even when cells contain CJK or accented text.",
      "when": "Import `std.text.fmt` for formatting numbers, telemetry tables, log key-value pairs, or plain-text reports. If you also need ANSI colors, progress bars, or TTY size detection, pair it with `std.os.term`.",
      "how": "Padding functions (`pad_left`, `pad_right`, `pad_center`) and `table` measure cell widths via `std.text.unicode.display_width` and compute exact non-negative fill counts using the formally verified `pad_needed` kernel. `group_sep_count` verifies separator allocation bounds for `int_grouped`.",
      "types": [],
      "functions": [
        "pad_needed",
        "group_sep_count",
        "int_radix",
        "hex_u64",
        "bin_u64",
        "oct_u64",
        "float_fixed",
        "int_grouped",
        "bytes_human",
        "sci_f64",
        "pad_left",
        "pad_right",
        "pad_center",
        "join_printable",
        "write_kv!",
        "table"
      ],
      "typeDocs": {},
      "fnDocs": {
        "pad_needed": "Formally verified kernel returning the non-negative number of pad columns required to reach `target_width`.",
        "group_sep_count": "Formally verified kernel returning the exact number of thousands separators needed for `digits` decimal digits.",
        "int_radix": "Formats signed integer `n` in any base from 2 to 36.",
        "hex_u64": "Formats `UInt64` in hexadecimal, using uppercase (`A`–`F`) when `upper` is `true`.",
        "bin_u64": "Formats `UInt64` as a binary bitstring.",
        "oct_u64": "Formats `UInt64` as an octal string.",
        "float_fixed": "Formats `Float64` in fixed-point notation with `prec` digits after the decimal point.",
        "sci_f64": "Formats `Float64` in scientific notation (e.g. `4.20e-04`) with `prec` fractional digits.",
        "int_grouped": "Formats signed `Int64` with thousands grouping separator `sep` (e.g. `\",\"` or `\"_\"`).",
        "bytes_human": "Formats a byte count in human-readable IEC units (`B`, `KiB`, `MiB`, `GiB`, `TiB`).",
        "pad_left": "Right-aligns `s` to `width` terminal columns by prepending `ch`.",
        "pad_right": "Left-aligns `s` to `width` terminal columns by appending `ch`.",
        "pad_center": "Centers `s` within `width` terminal columns using fill string `ch`.",
        "join_printable": "Joins any `Array[T]` implementing `Printable` with separator `sep`.",
        "write_kv!": "Appends a structured `key=value` entry onto mutable string buffer `buf`.",
        "table": "Renders a bordered ASCII table whose column widths respect Unicode display width."
      },
      "examples": [
        {
          "title": "System Telemetry Report as an Aligned ASCII Table",
          "caption": "Combines `bytes_human`, `int_grouped`, `float_fixed`, `sci_f64`, and `table` to build a clean diagnostic summary.",
          "code": "import std.text.fmt\n\ndef build_metrics_report(mem_bytes: UInt64, reqs: Int64, p99_ms: Float64, err_rate: Float64) -> String\n  rows = [\n    [\"Memory RSS\",   fmt.bytes_human(mem_bytes)],\n    [\"Requests\",     fmt.int_grouped(reqs, \",\")],\n    [\"Latency p99\",  \"#{fmt.float_fixed(p99_ms, 2)} ms\"],\n    [\"Error Ratio\",  fmt.sci_f64(err_rate, 2)]\n  ]\n  fmt.table([\"Metric\", \"Value\"], rows)\nend\n\ndef demo_report\n  puts build_metrics_report(2_684_354_560_u64, 14_820_310, 12.438, 0.00017)\nend"
        },
        {
          "title": "Register Dump & Structured Key-Value Log Line",
          "caption": "Uses `hex_u64`, `bin_u64`, `pad_left`, and `write_kv!` to format low-level hardware flags and structured event lines.",
          "code": "import std.text.fmt\n\ndef format_register(name: StrView, reg: UInt64) -> String\n  hex = fmt.pad_left(fmt.hex_u64(reg, true), 8, \"0\")\n  bits = fmt.pad_left(fmt.bin_u64(reg & 0xFF_u64), 8, \"0\")\n  \"#{fmt.pad_right(name, 8, \" \")} 0x#{hex} (low8=#{bits})\"\nend\n\ndef format_event(svc: StrView, status: Int64, bytes: UInt64) -> String\n  mut line = \"\"\n  fmt.write_kv!(mut line, \"service\", svc)\n  fmt.write_kv!(mut line, \"status\", fmt.int_radix(status, 10))\n  fmt.write_kv!(mut line, \"payload\", fmt.bytes_human(bytes))\n  line\nend\n\ndef demo_low_level_fmt\n  puts format_register(\"CR0\", 0x8005_0033_u64)\n  puts format_event(\"ingest\", 200, 49_152_u64)\nend"
        }
      ],
      "snippet": "import std.text.fmt\n\ndef build_metrics_report(mem_bytes: UInt64, reqs: Int64, p99_ms: Float64, err_rate: Float64) -> String\n  rows = [\n    [\"Memory RSS\",   fmt.bytes_human(mem_bytes)],\n    [\"Requests\",     fmt.int_grouped(reqs, \",\")],\n    [\"Latency p99\",  \"#{fmt.float_fixed(p99_ms, 2)} ms\"],\n    [\"Error Ratio\",  fmt.sci_f64(err_rate, 2)]\n  ]\n  fmt.table([\"Metric\", \"Value\"], rows)\nend\n\ndef demo_report\n  puts build_metrics_report(2_684_354_560_u64, 14_820_310, 12.438, 0.00017)\nend"
    },
    {
      "name": "std.text.regex",
      "domain": "text",
      "sourceFile": "std/text/regex.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Pure-Demantoid Thompson NFA regex engine with linear O(N*M) time and zero ReDoS backtracking.",
      "summary": "Compiles regular expressions into a flat Thompson NFA bytecode engine that executes in guaranteed `O(N*M)` time—completely immune to catastrophic backtracking (ReDoS). Supports anchors, quantifiers, alternation, groups, character classes, and escapes, returning `ParseError` on invalid syntax.",
      "why": "Backtracking regex engines can freeze servers for minutes on adversarial inputs like `(a+)+b` against `\"aaaa...c\"`. `std.text.regex` eliminates ReDoS by construction while still giving developers expressive pattern matching, extraction, splitting, and redaction.",
      "when": "Import `std.text.regex` when validating structured tokens (emails, semver tags, log patterns), extracting all matches, splitting on variable delimiters, or redacting sensitive fields. Compile once with `Regex.compile` when matching inside loops; use `std.text.glob` for filesystem wildcards.",
      "how": "Patterns are compiled into flat arrays of NFA opcodes (`Regex`) and simulated by advancing active state sets in lockstep over input bytes—never recursing or backtracking. The formally verified `next_search_pos` kernel guarantees strict forward progress even on zero-length matches, preventing infinite loops during `find_all` and `replace_all`.",
      "types": [
        "RegexMatch",
        "Regex"
      ],
      "functions": [
        "next_search_pos",
        "compile",
        "is_match?",
        "find",
        "find_all",
        "replace_all"
      ],
      "typeDocs": {
        "RegexMatch": "Holds a single regex match with byte offsets (`start`, `finish`), owned matched `text`, and verified `len`/`empty?` methods.",
        "Regex": "Compiled Thompson NFA automaton supporting linear-time `is_match?`, `find`, `find_all`, `replace`, `replace_all`, and `split`."
      },
      "fnDocs": {
        "next_search_pos": "Formally verified kernel advancing the scan cursor safely past empty or non-empty matches so iteration always terminates.",
        "compile": "Compiles pattern `pat` into a `Regex` automaton, returning `Err(ParseError)` if syntax is invalid.",
        "is_match?": "One-shot helper returning `true` if `pat` compiles and matches anywhere in `text`.",
        "find": "One-shot helper returning the first `RegexMatch` of `pat` in `text`, or `None`.",
        "find_all": "One-shot helper returning all non-overlapping matches of `pat` in `text`.",
        "replace_all": "One-shot helper replacing every match of `pat` in `text` with `repl`.",
        "Regex#compile": "Compiles `pat` into a reusable `Regex` NFA or returns `ParseError`.",
        "Regex#is_match?": "Returns `true` if the compiled pattern matches anywhere inside `text`.",
        "Regex#find": "Returns the leftmost `RegexMatch` inside `text`, or `None`.",
        "Regex#find_all": "Returns all non-overlapping matches in `text` in left-to-right order.",
        "Regex#replace": "Replaces only the first match in `text` with `repl`.",
        "Regex#replace_all": "Replaces every non-overlapping match in `text` with `repl`.",
        "Regex#split": "Splits `text` at every match of the compiled pattern.",
        "RegexMatch#len": "Formally verified byte length of the match (`finish - start`).",
        "RegexMatch#empty?": "Formally verified predicate returning `true` when `start == finish`.",
        "RegexMatch#as_str": "Returns a zero-copy `StrView` of the matched substring."
      },
      "examples": [
        {
          "title": "Compiled Pattern Reuse for Log Token Extraction & Redaction",
          "caption": "Compiles patterns once with `Regex.compile`, extracts semver tags with `find_all`, and redacts bearer-like hex tokens safely in linear time.",
          "code": "import std.text.regex\nimport std.error\n\ndef sanitize_audit_log(log_text: StrView) -> Result[(Array[String], String), ParseError]\n  ver_re = try Regex.compile(r\"v\\d+\\.\\d+\\.\\d+\")\n  tok_re = try Regex.compile(r\"tok_[0-9a-fA-F]+\")\n  versions: Array[String] = []\n  for m in ver_re.find_all(log_text)\n    versions.push!(m.as_str.to_string)\n  end\n  redacted = tok_re.replace_all(log_text, \"tok_REDACTED\")\n  Ok((versions, redacted))\nend\n\ndef demo_log_scrub -> Result[Unit, ParseError]\n  sample = \"deploy v1.4.2 auth=tok_9f3a81c0 upgrade v1.5.0\"\n  (vers, clean) = try sanitize_audit_log(sample)\n  puts \"versions=#{vers.size} clean=#{clean}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Validation & Flexible Delimiter Splitting",
          "caption": "Validates strict identifier syntax using `^`/`$` anchors and splits irregularly spaced CSV/TSV rows with `Regex#split`.",
          "code": "import std.text.regex\nimport std.error\n\ndef parse_tag_list(raw: StrView) -> Result[Array[String], ParseError]\n  sep_re = try Regex.compile(r\"[\\s,;]+\")\n  id_re  = try Regex.compile(r\"^[a-z][a-z0-9_-]*$\")\n  valid: Array[String] = []\n  for part in sep_re.split(raw)\n    if id_re.is_match?(part)\n      valid.push!(part)\n    end\n  end\n  Ok(valid)\nend\n\ndef demo_tags -> Result[Unit, ParseError]\n  tags = try parse_tag_list(\"web, api-v2;  BAD_TAG   cache_1\")\n  puts \"valid_tags=#{tags.size}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.text.regex\nimport std.error\n\ndef sanitize_audit_log(log_text: StrView) -> Result[(Array[String], String), ParseError]\n  ver_re = try Regex.compile(r\"v\\d+\\.\\d+\\.\\d+\")\n  tok_re = try Regex.compile(r\"tok_[0-9a-fA-F]+\")\n  versions: Array[String] = []\n  for m in ver_re.find_all(log_text)\n    versions.push!(m.as_str.to_string)\n  end\n  redacted = tok_re.replace_all(log_text, \"tok_REDACTED\")\n  Ok((versions, redacted))\nend\n\ndef demo_log_scrub -> Result[Unit, ParseError]\n  sample = \"deploy v1.4.2 auth=tok_9f3a81c0 upgrade v1.5.0\"\n  (vers, clean) = try sanitize_audit_log(sample)\n  puts \"versions=#{vers.size} clean=#{clean}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.text.glob",
      "domain": "text",
      "sourceFile": "std/text/glob.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Iterative O(P*T) ReDoS-free glob matcher supporting *, ?, character classes, and recursive **.",
      "summary": "Matches file paths and strings against shell-style glob patterns (`*`, `?`, `[abc]`, `[a-z]`, `[!a-z]`, and recursive `**` / `**/`) in bounded `O(P*T)` time with zero recursive backtracking, backed by formally verified range and step kernels.",
      "why": "Build tools, linters, ignore files (`.gitignore`), and test runners need path wildcard matching that handles recursive directories (`**/*.dm`) without the syntax overhead of full regular expressions or the stack-overflow/ReDoS hazards of recursive glob implementations.",
      "when": "Import `std.text.glob` to match or filter file paths, ignore lists, route masks, or build targets. Combine it with `std.io.fs.walk` for recursive directory filtering; choose `std.text.regex` when you need alternation or arbitrary text extraction.",
      "how": "The matcher runs an iterative two-pointer / state-advancing loop over pattern and text bytes in `O(P*T)` worst-case time with zero recursion. Character-class range checks (`glob_in_char_range?`) and cursor advancement (`glob_next_pos`) are formally verified total kernels.",
      "types": [],
      "functions": [
        "glob_in_char_range?",
        "glob_next_pos",
        "match?",
        "filter"
      ],
      "typeDocs": {},
      "fnDocs": {
        "glob_in_char_range?": "Formally verified kernel testing whether byte `ch` falls within an inclusive character class range `[lo, hi]`.",
        "glob_next_pos": "Formally verified kernel advancing cursor `pos` safely within `[0, len]` without overshoot.",
        "match?": "Returns `true` if `text` matches glob `pattern` (supporting `*`, `?`, `[...]`, `[!...]`, and `**`).",
        "filter": "Returns a new `Array[String]` containing only the entries in `items` that match `pattern`."
      },
      "examples": [
        {
          "title": "Filtering Project Source Files & Ignore Rules",
          "caption": "Selects matching source files with `glob.filter` while excluding build artifacts using `glob.match?`.",
          "code": "import std.text.glob\n\ndef select_build_inputs(paths: Array[String]) -> Array[String]\n  candidates = glob.filter(\"src/**/*.dm\", paths)\n  out: Array[String] = []\n  for p in candidates\n    next if glob.match?(\"src/**/generated_*.dm\", p)\n    out.push!(p)\n  end\n  out\nend\n\ndef demo_glob_filter\n  repo = [\n    \"src/main.dm\",\n    \"src/net/http.dm\",\n    \"src/net/generated_routes.dm\",\n    \"tests/http_test.dm\"\n  ]\n  selected = select_build_inputs(repo)\n  puts \"selected=#{selected.size}\"\n  for s in selected\n    puts \"  #{s}\"\n  end\nend"
        },
        {
          "title": "Matching Versioned Shards with Character Classes",
          "caption": "Uses `?`, `[0-9]`, and negated `[!_]` character classes to classify log shard filenames.",
          "code": "import std.text.glob\n\ndef active_shard_files(entries: Array[String]) -> Array[String]\n  out: Array[String] = []\n  for name in entries\n    if glob.match?(\"events-202?-0[1-9].log\", name) && !glob.match?(\"*[!a-z0-9.-]*\", name)\n      out.push!(name)\n    end\n  end\n  out\nend\n\ndef demo_shards\n  files = [\"events-2026-04.log\", \"events-2026-12.log\", \"events-2026-05.tmp\", \"events-2026-07.log\"]\n  matched = active_shard_files(files)\n  puts \"active_shards=#{matched.size}\"\nend"
        }
      ],
      "snippet": "import std.text.glob\n\ndef select_build_inputs(paths: Array[String]) -> Array[String]\n  candidates = glob.filter(\"src/**/*.dm\", paths)\n  out: Array[String] = []\n  for p in candidates\n    next if glob.match?(\"src/**/generated_*.dm\", p)\n    out.push!(p)\n  end\n  out\nend\n\ndef demo_glob_filter\n  repo = [\n    \"src/main.dm\",\n    \"src/net/http.dm\",\n    \"src/net/generated_routes.dm\",\n    \"tests/http_test.dm\"\n  ]\n  selected = select_build_inputs(repo)\n  puts \"selected=#{selected.size}\"\n  for s in selected\n    puts \"  #{s}\"\n  end\nend"
    },
    {
      "name": "std.io",
      "domain": "io",
      "sourceFile": "std/io.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Composable Reader, Writer, and Seeker traits, buffered RAII adapters, Cursor, and console handles.",
      "summary": "Defines Demantoid's composable I/O foundation: `Reader`, `Writer`, and `Seeker` traits (`SeekFrom`), generic transfer algorithms (`read_all!`, `read_exact!`, `read_to_string!`, `write_all!`, `copy!`), buffered adapters (`BufReader[R]`, `BufWriter[W]` with RAII `Drop` flush), in-memory `Cursor`, and `Stdin`/`Stdout`/`Stderr` handles.",
      "why": "Writing separate code paths for files, pipes, sockets, and in-memory buffers duplicates logic and makes unit testing painful. Composable traits let algorithms, parsers, and loggers operate identically over `File`, `OwnedFd`, `TcpStream`, `Cursor`, or `BufWriter`.",
      "when": "Import `std.io` whenever writing generic streaming functions (`[R: Reader]`, `[W: Writer]`), wrapping unbuffered files or sockets in `BufReader`/`BufWriter` for line-oriented or batched I/O, testing I/O pipelines in memory with `Cursor`, or interacting directly with standard streams.",
      "how": "`BufReader[R]` and `BufWriter[W]` take ownership (`take inner`) and clamp buffer sizes with the verified `buf_cap_clamp` kernel (default 8 KiB). `BufWriter[W]` implements `Drop` so buffered bytes are flushed automatically on scope exit, and `Cursor` enforces `@pos >= 0` with the verified `seek_target` kernel.",
      "types": [
        "SeekFrom",
        "Reader",
        "Writer",
        "Seeker",
        "BufReader",
        "BufWriter",
        "Cursor",
        "Stdin",
        "Stdout",
        "Stderr"
      ],
      "functions": [
        "buf_cap_clamp",
        "seek_target",
        "read_all!",
        "read_exact!",
        "read_to_string!",
        "write_all!",
        "copy!",
        "stdin",
        "stdout",
        "stderr",
        "stdin_read_line",
        "stdin_read_all",
        "eprint_str",
        "stdout_flush!",
        "stderr_flush!"
      ],
      "typeDocs": {
        "SeekFrom": "Algebraic seek origin enum: `Start(offset)`, `Current(delta)`, or `End(delta)`.",
        "Reader": "Core byte-source trait requiring `read!(mut buf, max_len) -> Result[Int64, IoError]`.",
        "Writer": "Core byte-sink trait requiring `write!(data: Bytes) -> Result[Int64, IoError]` and `flush!`.",
        "Seeker": "Random-access stream positioning trait requiring `seek!(pos: SeekFrom) -> Result[Int64, IoError]`.",
        "BufReader": "Generic buffered reader wrapping any `R: Reader` with line and delimiter scanning (`read_line!`, `read_until!`, `read_byte!`).",
        "BufWriter": "Generic buffered writer wrapping any `W: Writer` that batches small writes and flushes automatically in `impl Drop`.",
        "Cursor": "In-memory byte buffer implementing `Reader`, `Writer`, and `Seeker` for zero-OS-overhead streaming and testing.",
        "Stdin": "Standard input handle implementing `Reader` plus convenience `read_line` and `read_all` helpers.",
        "Stdout": "Standard output handle implementing `Writer` plus `write_str!`.",
        "Stderr": "Standard error handle implementing `Writer` plus `write_str!`."
      },
      "fnDocs": {
        "buf_cap_clamp": "Formally verified kernel clamping requested buffer capacities into safe bounds.",
        "seek_target": "Formally verified kernel computing bounded seek targets from origin, current position, length, and offset.",
        "read_all!": "Drains any `Reader` until EOF into an `Array[UInt8]`.",
        "read_exact!": "Reads exactly `count` bytes from any `Reader` or returns an unexpected-EOF `IoError`.",
        "read_to_string!": "Drains any `Reader` until EOF and returns the content as an owned `String`.",
        "write_all!": "Loops over `write!` until every byte in `data` is written to `w` or an error occurs.",
        "copy!": "Streams all bytes from any `Reader` into any `Writer`, returning total bytes copied.",
        "BufReader#new": "Wraps `take inner` in a `BufReader` with the default 8 KiB internal buffer.",
        "BufReader#read_line!": "Reads one line stripping trailing `\\n` or `\\r\\n`, returning `Ok(None)` at EOF.",
        "BufReader#read_all_lines!": "Reads all remaining lines from the buffered stream into an `Array[String]`.",
        "BufWriter#new": "Wraps `take inner` in a `BufWriter` with an 8 KiB buffer and automatic `Drop` flush.",
        "BufWriter#write_line!": "Writes `s` followed by a newline (`\\n`) into the buffered writer.",
        "Cursor#from_str": "Creates a readable and seekable in-memory `Cursor` initialized from `StrView` `s`.",
        "Cursor#seek!": "Moves the cursor position according to `SeekFrom` using verified bounds checks.",
        "eprint_str": "Writes a string directly to standard error without appending a newline."
      },
      "examples": [
        {
          "title": "Generic Stream Filter Over Any Reader and Writer",
          "caption": "Demonstrates writing a reusable line-processing pipeline parameterized by `[R: Reader, W: Writer]` and unit-testing it in memory with `Cursor`.",
          "code": "import std.io\nimport std.error\n\ndef copy_non_empty_lines![R: Reader, W: Writer](take src: R, take dst: W) -> Result[Int64, IoError]\n  br = BufReader[R].new(take src)\n  bw = BufWriter[W].new(take dst)\n  mut kept = 0\n  while true\n    match try br.read_line!\n      when Some(line)\n        if !line.empty?\n          try bw.write_line!(line)\n          kept += 1\n        end\n      when None then break\n    end\n  end\n  try bw.flush!\n  Ok(kept)\nend\n\ndef demo_filter -> Result[Int64, IoError]\n  input = Cursor.from_str(\"alpha\\n\\nbeta\\n\\ngamma\\n\")\n  output = Cursor.new\n  copy_non_empty_lines!(take input, take output)\nend"
        },
        {
          "title": "Random-Access Seeking & Exact Header Reads with Cursor",
          "caption": "Uses `Cursor`, `io.write_all!`, `SeekFrom`, `io.read_exact!`, and `io.copy!` to inspect a binary payload in memory.",
          "code": "import std.io\nimport std.error\n\ndef inspect_payload(raw: StrView) -> Result[(Int64, String), IoError]\n  mut cur = Cursor.from_str(raw)\n  hdr = try io.read_exact!(mut cur, 4)\n  _ = try cur.seek!(SeekFrom::Start(4))\n  mut sink = Cursor.new\n  copied = try io.copy!(mut cur, mut sink)\n  puts \"header_bytes=#{hdr.size} copied=#{copied}\"\n  Ok((copied, sink.to_string))\nend\n\ndef demo_seek -> Result[Unit, IoError]\n  (n, body) = try inspect_payload(\"HDR1payload-body\")\n  puts \"n=#{n} body=#{body}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.io\nimport std.error\n\ndef copy_non_empty_lines![R: Reader, W: Writer](take src: R, take dst: W) -> Result[Int64, IoError]\n  br = BufReader[R].new(take src)\n  bw = BufWriter[W].new(take dst)\n  mut kept = 0\n  while true\n    match try br.read_line!\n      when Some(line)\n        if !line.empty?\n          try bw.write_line!(line)\n          kept += 1\n        end\n      when None then break\n    end\n  end\n  try bw.flush!\n  Ok(kept)\nend\n\ndef demo_filter -> Result[Int64, IoError]\n  input = Cursor.from_str(\"alpha\\n\\nbeta\\n\\ngamma\\n\")\n  output = Cursor.new\n  copy_non_empty_lines!(take input, take output)\nend"
    },
    {
      "name": "std.io.bytes",
      "domain": "io",
      "sourceFile": "std/io/bytes.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Zero-copy Bytes slice helpers and dynamic ByteBuf for endian-safe binary framing and LEB128 varints.",
      "summary": "Combines zero-copy `Bytes` utilities (`eq?`, `starts_with?`, `index_of`, `compare`, `hexdump`, ZigZag codecs) with the growable binary buffer `ByteBuf` supporting big/little-endian 16/32/64-bit reads and writes, LEB128 varints, and checked sequential decoding backed by verified `slice_len` and `varint_len_u64` kernels.",
      "why": "Network protocols, file formats, and RPC frames require exact byte-order serialization, compact varints, and bounds-checked decoding without manual offset arithmetic or buffer overruns. `ByteBuf` tracks write storage and read cursor together while `Bytes` utilities inspect raw buffers without copying.",
      "when": "Import `std.io.bytes` whenever serializing or parsing binary wire protocols, packet headers, protobuf-style LEB128 varints, or inspecting raw payloads with `hexdump`. For `no_alloc` embedded byte-order primitives on fixed slices, use `std.core.endian`.",
      "how": "`ByteBuf` wraps a contiguous `Array[UInt8]` plus a sequential read cursor (`rpos`), exposing zero-copy views (`as_bytes`, `unread_bytes`) and returning `Result[T, IoError]` on every `read_*!` call if truncated. `varint_len_u64` is formally verified to return 1–10 bytes for every `UInt64`, and `zigzag_encode_i64`/`zigzag_decode_i64` map small signed integers to compact unsigned varints.",
      "types": [
        "ByteBuf"
      ],
      "functions": [
        "slice_len",
        "varint_len_u64",
        "eq?",
        "starts_with?",
        "ends_with?",
        "index_of",
        "count",
        "compare",
        "to_string",
        "hexdump",
        "zigzag_encode_i64",
        "zigzag_decode_i64"
      ],
      "typeDocs": {
        "ByteBuf": "Growable binary buffer with a sequential read cursor supporting endian-explicit integers, LEB128/ZigZag varints, zero-copy views, and bounds-checked reads."
      },
      "fnDocs": {
        "slice_len": "Formally verified kernel computing safe slice length for `[start, end_pos)` clamped to `len`.",
        "varint_len_u64": "Formally verified kernel returning the exact unsigned LEB128 encoded length (always in `1..=10`) for any `UInt64`.",
        "eq?": "Compares two `Bytes` views for exact byte-for-byte equality.",
        "starts_with?": "Returns `true` if `data` begins with byte sequence `prefix`.",
        "ends_with?": "Returns `true` if `data` ends with byte sequence `suffix`.",
        "index_of": "Finds the first index of byte `needle` inside `hay`, returning `None` if absent.",
        "count": "Counts occurrences of byte `needle` inside `hay`.",
        "compare": "Lexicographically compares two `Bytes` views, returning negative, zero, or positive `Int64`.",
        "hexdump": "Formats raw `Bytes` into a classic hex + ASCII side-by-side dump with `width` bytes per row.",
        "zigzag_encode_i64": "Maps signed `Int64` values near zero to small unsigned `UInt64` values for compact varint encoding.",
        "zigzag_decode_i64": "Inverts `zigzag_encode_i64`, recovering the original signed `Int64`.",
        "ByteBuf#with_capacity": "Allocates an empty `ByteBuf` with pre-reserved capacity `cap` bytes.",
        "ByteBuf#push_be_u32!": "Appends a 32-bit unsigned integer in big-endian (network) byte order.",
        "ByteBuf#push_varint!": "Encodes and appends an unsigned 64-bit integer using LEB128 varint encoding.",
        "ByteBuf#push_varint_i64!": "ZigZag-encodes and appends a signed 64-bit integer as a compact varint.",
        "ByteBuf#read_be_u32!": "Reads a big-endian `UInt32` at the current cursor or returns `IoError` if fewer than 4 bytes remain.",
        "ByteBuf#read_varint!": "Decodes an unsigned LEB128 varint at the current cursor with overflow and EOF checks.",
        "ByteBuf#as_bytes": "Returns a zero-copy `Bytes` view over all written bytes in the buffer.",
        "ByteBuf#unread_bytes": "Returns a zero-copy `Bytes` view over only the bytes not yet consumed by `read_*!`."
      },
      "examples": [
        {
          "title": "Binary Telemetry Frame Codec (Big-Endian + Varints)",
          "caption": "Encodes a framed binary record with magic bytes, sequence varint, signed delta, and length-prefixed string, then decodes it with full bounds checks.",
          "code": "import std.io.bytes\nimport std.error\n\ndef encode_telemetry(seq: UInt64, temp_delta: Int64, sensor: StrView) -> ByteBuf\n  buf = ByteBuf.with_capacity(64)\n  buf.push_be_u16!(0xD001_u16)\n  buf.push_varint!(seq)\n  buf.push_varint_i64!(temp_delta)\n  buf.push_varint!(sensor.size.to_u64)\n  buf.push_str!(sensor)\n  buf\nend\n\ndef decode_telemetry(mut buf: ByteBuf) -> Result[(UInt16, UInt64, Int64, String), IoError]\n  magic = try buf.read_be_u16!\n  seq   = try buf.read_varint!\n  delta = try buf.read_varint_i64!\n  slen  = try buf.read_varint!\n  name  = try buf.read_string!(slen.to_i64)\n  Ok((magic, seq, delta, name))\nend\n\ndef demo_frame -> Result[Unit, IoError]\n  mut pkt = encode_telemetry(4096_u64, -15, \"rack-04\")\n  (magic, seq, delta, name) = try decode_telemetry(mut pkt)\n  puts \"magic=#{magic} seq=#{seq} delta=#{delta} sensor=#{name}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Zero-Copy Protocol Sniffing & Hexdump Diagnostics",
          "caption": "Checks file/packet magic prefixes with `bytes.starts_with?`, locates delimiter bytes with `bytes.index_of`, and renders a diagnostic `hexdump`.",
          "code": "import std.io.bytes\n\ndef inspect_packet(raw: Bytes)\n  is_dm  = bytes.starts_with?(raw, \"DMv1\".as_bytes)\n  sep_at = bytes.index_of(raw, 0_u8)\n  zeros  = bytes.count(raw, 0_u8)\n  puts \"dm_v1=#{is_dm} zeros=#{zeros} first_nul=#{sep_at ?? -1}\"\n  puts bytes.hexdump(raw, 16)\nend\n\ndef demo_sniff\n  buf = ByteBuf.from_str(\"DMv1\")\n  buf.push_u8!(0_u8)\n  buf.push_le_u32!(1024_u32)\n  inspect_packet(buf.as_bytes)\nend"
        }
      ],
      "snippet": "import std.io.bytes\nimport std.error\n\ndef encode_telemetry(seq: UInt64, temp_delta: Int64, sensor: StrView) -> ByteBuf\n  buf = ByteBuf.with_capacity(64)\n  buf.push_be_u16!(0xD001_u16)\n  buf.push_varint!(seq)\n  buf.push_varint_i64!(temp_delta)\n  buf.push_varint!(sensor.size.to_u64)\n  buf.push_str!(sensor)\n  buf\nend\n\ndef decode_telemetry(mut buf: ByteBuf) -> Result[(UInt16, UInt64, Int64, String), IoError]\n  magic = try buf.read_be_u16!\n  seq   = try buf.read_varint!\n  delta = try buf.read_varint_i64!\n  slen  = try buf.read_varint!\n  name  = try buf.read_string!(slen.to_i64)\n  Ok((magic, seq, delta, name))\nend\n\ndef demo_frame -> Result[Unit, IoError]\n  mut pkt = encode_telemetry(4096_u64, -15, \"rack-04\")\n  (magic, seq, delta, name) = try decode_telemetry(mut pkt)\n  puts \"magic=#{magic} seq=#{seq} delta=#{delta} sensor=#{name}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.io.fs",
      "domain": "io",
      "sourceFile": "std/io/fs.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RAII File, OpenOptions, flock locking, atomic writes, directory walking, and self-cleaning TempDir/TempFile.",
      "summary": "Complete filesystem module built around deterministic RAII resources (`File`, `TempFile`, `TempDir`) with portable `IoError` reporting, `Reader`/`Writer`/`Seeker` integration, advisory `flock` locking, crash-safe `write_atomic`, metadata (`stat`/`lstat`), symlinks, and recursive `walk`.",
      "why": "Leaked file descriptors, partial writes on power loss, and orphaned temporary directories are classic reliability bugs in systems software. `std.io.fs` enforces deterministic cleanup via `impl Drop`, atomic write-fsync-rename helpers, and explicit `Result[T, IoError]` handling.",
      "when": "Import `std.io.fs` for reading/writing files, persisting critical config or state atomically (`write_str_atomic`), coordinating multi-process access with `lock_exclusive!`, walking directory trees, or creating self-cleaning scratch spaces (`TempDir`, `TempFile`). Pair with `std.io.path` for path joining and traversal checks.",
      "how": "`File`, `TempFile`, and `TempDir` all implement `Drop`: `File` closes its OS descriptor, `TempFile` closes and unlinks unless `.keep!` was called, and `TempDir` recursively deletes its directory unless `.keep!` was called. `write_atomic` creates a unique sibling temp file (`O_CREAT | O_EXCL`), writes, calls `fsync`, closes, and atomically renames; `clamp_mode` is a formally verified permission-bit kernel.",
      "types": [
        "FileType",
        "Metadata",
        "DirEntry",
        "WalkEntry",
        "OpenOptions",
        "File",
        "TempFile",
        "TempDir"
      ],
      "functions": [
        "clamp_mode",
        "read_bytes",
        "read_string",
        "write_bytes",
        "write_string",
        "write_atomic",
        "write_str_atomic",
        "append_string",
        "copy_file",
        "remove_file",
        "rename",
        "stat",
        "lstat",
        "exists?",
        "is_file?",
        "is_dir?",
        "is_symlink?",
        "mkdir",
        "mkdir_all",
        "rmdir",
        "read_dir",
        "remove_dir_all",
        "walk",
        "symlink",
        "read_link",
        "realpath",
        "chmod"
      ],
      "typeDocs": {
        "FileType": "Algebraic enum classifying filesystem entries: `Regular`, `Dir`, `Symlink`, `Other`, or `Missing`.",
        "Metadata": "File metadata returned by `stat`/`lstat` containing `file_type`, `size`, `mode`, timestamps, `uid`, `gid`, and `inode`.",
        "DirEntry": "Single entry returned by `read_dir` holding `name`, full `path`, and `file_type`.",
        "WalkEntry": "Recursive directory traversal entry returned by `walk` holding `path`, `name`, `depth`, and `file_type`.",
        "OpenOptions": "Fluent builder configuring read, write, append, create, create_new, truncate, and POSIX permission mode flags.",
        "File": "RAII OS file handle (`impl Drop`) implementing `Reader`, `Writer`, and `Seeker` plus `sync!`, `truncate!`, and `flock` locking.",
        "TempFile": "RAII unique temporary file that automatically closes and unlinks on scope exit unless `.keep!` is called.",
        "TempDir": "RAII unique temporary directory that automatically removes itself and its contents on scope exit unless `.keep!` is called."
      },
      "fnDocs": {
        "clamp_mode": "Formally verified kernel masking POSIX permission mode bits into `0..=0o7777`.",
        "read_bytes": "Reads an entire file into an `Array[UInt8]` in one call.",
        "read_string": "Reads an entire file into an owned `String` in one call.",
        "write_bytes": "Creates or truncates `p` and writes all bytes from `data`.",
        "write_string": "Creates or truncates `p` and writes `content`.",
        "write_atomic": "Crash-safe atomic write: writes to a unique temp file in the same directory, fsyncs, closes, and renames over `p`.",
        "write_str_atomic": "Crash-safe atomic string write backed by `write_atomic`.",
        "append_string": "Opens `p` in append mode (creating it if needed) and appends `content`.",
        "stat": "Queries metadata for `p`, following symbolic links.",
        "lstat": "Queries metadata for `p` without following the final symbolic link.",
        "mkdir_all": "Recursively creates directory `p` and any missing parent directories with permissions `mode`.",
        "read_dir": "Lists immediate children of directory `p` as `Array[DirEntry]`.",
        "walk": "Recursively traverses `root` up to `max_depth` levels deep, returning `Array[WalkEntry]`.",
        "File#open": "Opens an existing file for reading with RAII descriptor management.",
        "File#lock_exclusive!": "Acquires a blocking advisory exclusive lock (`flock`) on the open file.",
        "File#sync!": "Flushes OS buffers and file metadata to durable storage (`fsync`).",
        "OpenOptions#open": "Opens or creates `p` using the configured builder flags.",
        "TempDir#create": "Creates a unique self-cleaning temporary directory with the given name prefix."
      },
      "examples": [
        {
          "title": "Crash-Safe Config Persistence Inside a Self-Cleaning TempDir",
          "caption": "Uses `TempDir.create`, `write_str_atomic`, `stat`, and `walk` to persist configuration atomically with automatic cleanup.",
          "code": "import std.io.fs\nimport std.error\n\ndef save_and_inspect_config -> Result[String, IoError]\n  dir = try TempDir.create(\"dm_cfg_\")\n  cfg = dir.child_path(\"settings.toml\")\n  try fs.write_str_atomic(cfg, \"workers = 4\\nlog_level = \\\"info\\\"\\n\")\n  meta = try fs.stat(cfg)\n  tree = try fs.walk(dir.dir_path, 3)\n  puts \"size=#{meta.size} readonly=#{meta.readonly?} entries=#{tree.size}\"\n  fs.read_string(cfg)\nend"
        },
        {
          "title": "Exclusive File Locking & Custom OpenOptions Append Log",
          "caption": "Opens a shared journal file with `OpenOptions`, acquires an exclusive `flock`, appends a record, fsyncs, and releases automatically on drop.",
          "code": "import std.io.fs\nimport std.error\n\ndef append_locked_record(log_path: StrView, record: StrView) -> Result[Int64, IoError]\n  opts = OpenOptions.new.write(true).create(true).append(true).mode(0o640_i32)\n  f = try opts.open(log_path)\n  try f.lock_exclusive!\n  written = try f.write_str!(\"#{record}\\n\")\n  try f.sync!\n  try f.unlock!\n  Ok(written)\nend"
        }
      ],
      "snippet": "import std.io.fs\nimport std.error\n\ndef save_and_inspect_config -> Result[String, IoError]\n  dir = try TempDir.create(\"dm_cfg_\")\n  cfg = dir.child_path(\"settings.toml\")\n  try fs.write_str_atomic(cfg, \"workers = 4\\nlog_level = \\\"info\\\"\\n\")\n  meta = try fs.stat(cfg)\n  tree = try fs.walk(dir.dir_path, 3)\n  puts \"size=#{meta.size} readonly=#{meta.readonly?} entries=#{tree.size}\"\n  fs.read_string(cfg)\nend"
    },
    {
      "name": "std.io.path",
      "domain": "io",
      "sourceFile": "std/io/path.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Zero-copy path slicing, normalization, FilePath value type, and formally verified anti-traversal guards.",
      "summary": "Safe cross-platform path manipulation providing zero-copy `StrView` extractors (`dirname`, `basename`, `extname`, `stem`), lexical normalization, `relative_to`, `expand_tilde`, the owned `FilePath` type (`Printable`, `Equatable`, `Hashable`), and the path-traversal guard `is_within_root?` backed by verified kernels.",
      "why": "String concatenation for filesystem paths breaks on duplicate slashes, Windows vs POSIX separators, and—worst of all—`../../etc/passwd` directory traversal attacks or prefix confusion (`/srv/app2` matching `/srv/app`). `std.io.path` eliminates both ergonomics bugs and traversal vulnerabilities.",
      "when": "Import `std.io.path` whenever building file paths, extracting stems/extensions, normalizing user-supplied routes, or sandboxing static-file servers and archive extractors with `is_within_root?`. Use `std.io.fs.realpath` when you also need OS symlink resolution.",
      "how": "Extractors (`dirname`, `basename`, `extname`, `stem`) slice directly into the input `StrView` without heap allocation. `is_within_root?` relies on two formally verified total kernels: `depth_step` (tracking `..` escapes) and `prefix_within?` (guaranteeing directory-boundary separation so `/srv/app2` is never treated as inside `/srv/app`).",
      "types": [
        "FilePath"
      ],
      "functions": [
        "depth_step",
        "prefix_within?",
        "sep",
        "sep",
        "separator",
        "list_sep",
        "list_sep",
        "is_sep?",
        "is_native_sep?",
        "is_native_sep?",
        "has_windows_drive?",
        "is_unc?",
        "to_posix",
        "absolute?",
        "relative?",
        "join",
        "join3",
        "join_all",
        "dirname",
        "dirname",
        "basename",
        "basename",
        "extname",
        "stem",
        "with_ext",
        "has_ext?",
        "normalize",
        "split_components",
        "is_within_root?",
        "relative_to",
        "expand_tilde"
      ],
      "typeDocs": {
        "FilePath": "Owned path value type implementing `Printable`, `Equatable`, and `Hashable`, with fluent `join`, `parent`, `with_ext`, `normalize`, and zero-copy `stem`/`ext`/`file_name` methods."
      },
      "fnDocs": {
        "depth_step": "Formally verified kernel updating relative directory depth for `.`, normal components, and `..` (returning `-1` on escape).",
        "prefix_within?": "Formally verified boundary guard proving that target matches `root` exactly or is separated by a directory slash.",
        "join": "Joins two path segments cleanly without duplicate separators (returning `b` if `b` is absolute).",
        "join_all": "Joins an array of path components into a single path string.",
        "dirname": "Returns a zero-copy `StrView` of the parent directory portion of `p`.",
        "basename": "Returns a zero-copy `StrView` of the final path component.",
        "extname": "Returns a zero-copy `StrView` of the file extension including the leading dot (or empty).",
        "stem": "Returns a zero-copy `StrView` of the filename without its final extension.",
        "with_ext": "Returns a new path string with its extension replaced by `ext`.",
        "normalize": "Lexically collapses `.`, `..`, and redundant separators into a canonical path.",
        "is_within_root?": "Verified anti-path-traversal guard returning `true` iff `target` stays strictly inside `root`.",
        "relative_to": "Computes the relative path from `base` to `target`, or `None` if incomparable.",
        "expand_tilde": "Replaces a leading `~` or `~/` with the provided `home` directory path.",
        "to_posix": "Converts Windows-style backslashes to POSIX forward slashes.",
        "FilePath#of": "Constructs an owned `FilePath` from a `StrView`.",
        "FilePath#join": "Returns a new `FilePath` with `part` appended.",
        "FilePath#with_ext": "Returns a new `FilePath` with its extension replaced by `new_ext`."
      },
      "examples": [
        {
          "title": "Sandboxed Static Asset Resolver (Anti-Path-Traversal)",
          "caption": "Normalizes untrusted HTTP request paths and rejects `..` escapes and prefix-collision attacks using `is_within_root?`.",
          "code": "import std.io.path\n\ndef resolve_static_file(web_root: StrView, req_path: StrView) -> Option[String]\n  candidate = path.normalize(path.join(web_root, req_path))\n  return None unless path.is_within_root?(web_root, candidate)\n  Some(candidate)\nend\n\ndef demo_sandbox\n  ok_path  = resolve_static_file(\"/srv/www\", \"assets/app.js\")\n  bad_up   = resolve_static_file(\"/srv/www\", \"../../etc/passwd\")\n  bad_sib  = path.is_within_root?(\"/srv/www\", \"/srv/www2/secret.txt\")\n  puts \"ok=#{ok_path ?? \"blocked\"} escape=#{bad_up ?? \"blocked\"} sibling=#{bad_sib}\"\nend"
        },
        {
          "title": "Build Output Path Derivation with FilePath",
          "caption": "Uses `FilePath` methods (`join`, `with_ext`, `stem`, `normalize`) and `relative_to` to map source files to object artifacts.",
          "code": "import std.io.path\n\ndef object_path_for(project_root: StrView, src_file: StrView) -> FilePath\n  rel = path.relative_to(project_root, src_file) ?? src_file.to_string\n  out = FilePath.of(project_root).join(\"build\").join(rel).with_ext(\".o\").normalize\n  puts \"stem=#{out.stem} ext=#{out.ext} parent=#{out.parent}\"\n  out\nend\n\ndef demo_build_paths\n  obj = object_path_for(\"/work/app\", \"/work/app/src/core/parser.dm\")\n  puts \"artifact=#{obj}\"\nend"
        }
      ],
      "snippet": "import std.io.path\n\ndef resolve_static_file(web_root: StrView, req_path: StrView) -> Option[String]\n  candidate = path.normalize(path.join(web_root, req_path))\n  return None unless path.is_within_root?(web_root, candidate)\n  Some(candidate)\nend\n\ndef demo_sandbox\n  ok_path  = resolve_static_file(\"/srv/www\", \"assets/app.js\")\n  bad_up   = resolve_static_file(\"/srv/www\", \"../../etc/passwd\")\n  bad_sib  = path.is_within_root?(\"/srv/www\", \"/srv/www2/secret.txt\")\n  puts \"ok=#{ok_path ?? \"blocked\"} escape=#{bad_up ?? \"blocked\"} sibling=#{bad_sib}\"\nend"
    },
    {
      "name": "std.io.compress",
      "domain": "io",
      "sourceFile": "std/io/compress.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Pure-Demantoid RLE, LZ4, DEFLATE, Gzip, Zlib, ZIP, Bzip2, Zstd, xxHash64, and zip-slip-hardened TAR archives.",
      "summary": "Zero-C-dependency compression and archiving suite implementing PackBits RLE, block LZ4, RFC 1951 DEFLATE (dynamic Huffman), Gzip, Zlib, PKZIP (`zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), RFC 8878 Zstandard (`zstd_*`/`tarzst_*`), `xxh64`, and zip-slip-hardened POSIX ustar TAR archives with 7 formally verified bounds and header kernels.",
      "why": "Linking external C compression libraries (`libz`, `liblz4`, `libarchive`) complicates static builds and cross-compilation, while untrusted archives routinely carry decompression-bomb and zip-slip (`../`) payloads. `std.io.compress` delivers self-contained codecs with explicit `max_out` caps and path validation.",
      "when": "Import `std.io.compress` for HTTP Gzip/Deflate bodies, Zlib streams, fast LZ4 caching/snapshots, or building/unpacking `.tar` and `.tar.gz` release bundles without native C dependencies.",
      "how": "Every decompressor accepts a mandatory `max_out: Int64` cap to defeat zip bombs, returning `IoError` if output exceeds the limit or checksums (CRC-32 for Gzip, Adler-32 for Zlib) fail. TAR packing/unpacking aligns records to 512-byte blocks via verified `tar_pad_size`/`tar_aligned_size` kernels and validates member paths with `tar_safe_path?`.",
      "types": [
        "TarEntry",
        "ZipEntry"
      ],
      "functions": [
        "lz4_compress_bound",
        "deflate_stored_blocks",
        "tar_pad_size",
        "tar_aligned_size",
        "rle_compress",
        "rle_decompress",
        "lz4_compress",
        "lz4_decompress",
        "deflate_compress",
        "deflate_store",
        "deflate_decompress",
        "gzip_compress",
        "gzip_decompress",
        "zlib_compress",
        "zlib_decompress",
        "tar_safe_path?",
        "tar_pack",
        "tar_unpack",
        "tar_list",
        "tar_extract_entry",
        "targz_pack",
        "targz_unpack",
        "zip_local_header_len",
        "bzip2_block_limit",
        "zstd_block_header_size",
        "zip_pack",
        "zip_list",
        "zip_unpack",
        "zip_extract_entry",
        "bzip2_compress",
        "bzip2_decompress",
        "tarbz2_pack",
        "tarbz2_unpack",
        "xxh64",
        "zstd_compress",
        "zstd_decompress",
        "tarzst_pack",
        "tarzst_unpack"
      ],
      "typeDocs": {
        "TarEntry": "Represents a single POSIX ustar archive member with `name`, `size`, `mode`, `mtime`, `typeflag`, and raw `data`, plus `file`, `text_file`, and `dir` constructors.",
        "ZipEntry": "Represents a PKZIP archive entry with `name`, compression method, CRC-32, and `data`, plus `file`, `stored_file`, `text_file`, and `dir` constructors."
      },
      "fnDocs": {
        "lz4_compress_bound": "Formally verified kernel returning the worst-case compressed byte size for an LZ4 block of `n` bytes.",
        "deflate_stored_blocks": "Formally verified kernel returning the exact number of 65535-byte stored DEFLATE blocks needed for `n` bytes.",
        "tar_pad_size": "Formally verified kernel returning the 0..=511 zero-padding bytes needed to align `size` to a 512-byte TAR block.",
        "tar_aligned_size": "Formally verified kernel rounding `size` up to the next multiple of 512 bytes.",
        "rle_compress": "Compresses bytes using PackBits-style run-length encoding.",
        "rle_decompress": "Decompresses PackBits RLE bytes enforcing the `max_out` memory limit.",
        "lz4_compress": "Compresses bytes into a fast LZ4 block.",
        "lz4_decompress": "Decompresses an LZ4 block enforcing `max_out` and validating match offsets.",
        "deflate_compress": "Compresses bytes into RFC 1951 raw DEFLATE using LZ77 + Huffman coding.",
        "deflate_decompress": "Decompresses raw RFC 1951 DEFLATE (stored, fixed, and dynamic Huffman) up to `max_out` bytes.",
        "gzip_compress": "Compresses bytes into RFC 1952 Gzip format with header, CRC-32, and ISIZE trailer.",
        "gzip_decompress": "Decompresses and verifies CRC-32/ISIZE of an RFC 1952 Gzip payload up to `max_out` bytes.",
        "zlib_compress": "Compresses bytes into RFC 1950 Zlib format with Adler-32 integrity trailer.",
        "zlib_decompress": "Decompresses and verifies Adler-32 of an RFC 1950 Zlib stream up to `max_out` bytes.",
        "tar_safe_path?": "Returns `true` iff an archive entry path is relative and free of `..` zip-slip traversal segments.",
        "tar_pack": "Packs an array of `TarEntry` items into a POSIX ustar `.tar` archive.",
        "tar_unpack": "Unpacks a POSIX ustar `.tar` archive, rejecting unsafe paths and corrupt header checksums.",
        "tar_list": "Lists entry names stored in a `.tar` archive without copying file payloads.",
        "tar_extract_entry": "Extracts a single named `TarEntry` from a `.tar` archive.",
        "targz_pack": "Packs `TarEntry` items into a Gzip-compressed `.tar.gz` archive.",
        "targz_unpack": "Decompresses (bounded by `max_out`) and unpacks a `.tar.gz` archive safely.",
        "TarEntry#text_file": "Constructs a regular-file `TarEntry` from UTF-8 text content.",
        "TarEntry#data_as_string": "Converts the entry's raw payload bytes into an owned `String`.",
        "zip_local_header_len": "Formally verified kernel returning the exact PKZIP local file header byte size (`30 + name_len + extra_len`).",
        "bzip2_block_limit": "Formally verified kernel returning the exact Bzip2 block size (`level * 100_000`) for levels `1..=9`.",
        "zstd_block_header_size": "Formally verified kernel confirming the 3-byte RFC 8878 Zstandard block header bound.",
        "zip_pack": "Packs an array of `ZipEntry` items into a standard PKZIP `.zip` archive with CRC-32 and Central Directory.",
        "zip_list": "Lists entry names from a `.zip` archive's Central Directory without decompressing payloads.",
        "zip_unpack": "Unpacks a `.zip` archive enforcing `max_out`, CRC-32 integrity, and zip-slip path rejection.",
        "zip_extract_entry": "Extracts a single named `ZipEntry` from a `.zip` archive bounded by `max_out`.",
        "bzip2_compress": "Compresses bytes using pure-Demantoid Bzip2 (BWT + MTF + Huffman).",
        "bzip2_decompress": "Decompresses and CRC-verifies a Bzip2 stream up to `max_out` bytes.",
        "tarbz2_pack": "Packs `TarEntry` items into a Bzip2-compressed `.tar.bz2` archive.",
        "tarbz2_unpack": "Decompresses (bounded by `max_out`) and unpacks a `.tar.bz2` archive safely.",
        "xxh64": "Computes the 64-bit xxHash64 checksum used for fast hashing and Zstd content checksums.",
        "zstd_compress": "Compresses bytes into an RFC 8878 Zstandard (`.zst`) frame with xxHash64 integrity.",
        "zstd_decompress": "Decompresses and validates an RFC 8878 Zstandard frame up to `max_out` bytes.",
        "tarzst_pack": "Packs `TarEntry` items into a Zstd-compressed `.tar.zst` archive.",
        "tarzst_unpack": "Decompresses (bounded by `max_out`) and unpacks a `.tar.zst` archive safely."
      },
      "examples": [
        {
          "title": "Creating & Safely Inspecting a Release .tar.gz Bundle",
          "caption": "Packages files into a pure-Demantoid `.tar.gz` archive, unpacks it with a strict `max_out` bomb cap, and verifies every entry path.",
          "code": "import std.io.compress\nimport std.error\n\ndef build_and_verify_bundle -> Result[Int64, IoError]\n  entries = [\n    TarEntry.dir(\"release/\"),\n    TarEntry.text_file(\"release/manifest.toml\", \"version = \\\"1.2.0\\\"\\n\"),\n    TarEntry.text_file(\"release/NOTES.md\", \"# Release 1.2.0\\nAll checks passed.\\n\")\n  ]\n  tgz = try compress.targz_pack(entries)\n  extracted = try compress.targz_unpack(tgz, 4_194_304)\n  for e in extracted\n    return Err(IoError.other(\"unsafe path\")) unless compress.tar_safe_path?(e.name)\n    if !e.is_dir?\n      puts \"#{e.name}: #{e.size} bytes\"\n    end\n  end\n  Ok(tgz.size.to_i64)\nend"
        },
        {
          "title": "Comparing Gzip vs LZ4 Compression for Payload Caching",
          "caption": "Compresses repetitive JSON-like telemetry with both Gzip (for wire transfer) and LZ4 (for low-latency cache storage) and verifies round-trip integrity.",
          "code": "import std.io.compress\nimport std.error\n\ndef benchmark_codecs(payload: StrView) -> Result[Unit, IoError]\n  raw = payload.as_bytes.to_array\n  gz  = compress.gzip_compress(raw)\n  lz4 = compress.lz4_compress(raw)\n  restored_gz  = try compress.gzip_decompress(gz, 1_048_576)\n  restored_lz4 = try compress.lz4_decompress(lz4, 1_048_576)\n  puts \"raw=#{raw.size} gzip=#{gz.size} lz4=#{lz4.size} ok=#{restored_gz.size == restored_lz4.size}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Packing a ZIP Archive & Compressing with Zstd + Bzip2",
          "caption": "Builds a pure-Demantoid `.zip` archive, extracts a single entry, and verifies Zstd (`zstd_compress`) and Bzip2 (`bzip2_compress`) roundtrips with zero C libraries.",
          "code": "import std.io.compress\nimport std.error\n\ndef zip_and_zstd_demo -> Result[Unit, IoError]\n  entries = [\n    ZipEntry.text_file(\"docs/README.txt\", \"Demantoid pure-std ZIP\\n\"),\n    ZipEntry.stored_file(\"meta/version.txt\", \"0.2.0\".as_bytes.to_array)\n  ]\n  archive = try compress.zip_pack(entries)\n  readme = try compress.zip_extract_entry(archive, \"docs/README.txt\", 65_536)\n  assert readme.data_as_string == \"Demantoid pure-std ZIP\\n\"\n\n  raw = \"zstd + bzip2 pure-Demantoid compression roundtrip! \".as_bytes.to_array\n  zst = compress.zstd_compress(raw)\n  bz2 = compress.bzip2_compress(raw)\n  out_zst = try compress.zstd_decompress(zst, 65_536)\n  out_bz2 = try compress.bzip2_decompress(bz2, 65_536)\n  assert compress.xxh64(out_zst, 0_u64) == compress.xxh64(out_bz2, 0_u64)\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.io.compress\nimport std.error\n\ndef build_and_verify_bundle -> Result[Int64, IoError]\n  entries = [\n    TarEntry.dir(\"release/\"),\n    TarEntry.text_file(\"release/manifest.toml\", \"version = \\\"1.2.0\\\"\\n\"),\n    TarEntry.text_file(\"release/NOTES.md\", \"# Release 1.2.0\\nAll checks passed.\\n\")\n  ]\n  tgz = try compress.targz_pack(entries)\n  extracted = try compress.targz_unpack(tgz, 4_194_304)\n  for e in extracted\n    return Err(IoError.other(\"unsafe path\")) unless compress.tar_safe_path?(e.name)\n    if !e.is_dir?\n      puts \"#{e.name}: #{e.size} bytes\"\n    end\n  end\n  Ok(tgz.size.to_i64)\nend"
    },
    {
      "name": "std.os",
      "domain": "os",
      "sourceFile": "std/os.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Portable environment variables, CLI argv, standard XDG/OS directories, and host/process introspection.",
      "summary": "Provides cross-platform access to environment variables (`env`, `env_or`, `env_required`, `env_i64`, `env_bool`, `env_all`, `set_env!`), process arguments (`args`, `arg0`), working directory (`cwd`, `chdir!`), standard user directories (`home_dir`, `config_dir`, `cache_dir`, `data_dir`, `temp_dir`), and host info (`pid`, `cpu_count`, `page_size`, `hostname`), plus verified `clamp_exit_code` and `clamp_workers` kernels.",
      "why": "Every production service and CLI reads configuration from environment variables, discovers XDG/macOS/Windows config and cache paths, sizes thread pools to available CPUs, and inspects process IDs. `std.os` provides a single portable API instead of scattered platform `#ifdef`s.",
      "when": "Import `std.os` for runtime configuration, host sizing, standard directories, and environment lookups. For declarative CLI flag parsing use `std.os.cli`; for spawning child processes use `std.os.process`; for POSIX descriptors/mmap/signals use `std.os.sys`.",
      "how": "Platform differences (Unix `:` vs Windows `;` in `PATH`, Linux XDG vs macOS `Library/` vs Windows `%APPDATA%`) are resolved at compile time via `#[cfg]`. Typed helpers (`env_i64`, `env_bool`, `env_required`) eliminate boilerplate parsing, while `clamp_exit_code` and `clamp_workers` are formally verified to keep exit codes in `0..=255` and worker counts in `1..=max_workers`.",
      "types": [],
      "functions": [
        "clamp_exit_code",
        "clamp_workers",
        "env_has?",
        "env",
        "env_or",
        "env_required",
        "env_i64",
        "env_bool",
        "set_env!",
        "remove_env!",
        "env_all",
        "args",
        "arg0",
        "path_list_sep",
        "path_list_sep",
        "split_paths",
        "path_entries",
        "pid",
        "ppid",
        "uid",
        "gid",
        "page_size",
        "cpu_count",
        "hostname",
        "cwd",
        "chdir!",
        "temp_dir",
        "temp_dir",
        "home_dir",
        "home_dir",
        "config_dir",
        "config_dir",
        "config_dir",
        "cache_dir",
        "cache_dir",
        "cache_dir",
        "data_dir",
        "data_dir",
        "data_dir",
        "exit!"
      ],
      "typeDocs": {},
      "fnDocs": {
        "clamp_exit_code": "Formally verified kernel clamping any integer status code into the valid POSIX `0..=255` exit range.",
        "clamp_workers": "Formally verified kernel clamping detected CPU count into `1..=max_workers` for safe pool sizing.",
        "env": "Reads environment variable `key`, returning `None` if unset.",
        "env_or": "Reads environment variable `key` or returns `fallback` when unset.",
        "env_required": "Reads required environment variable `key`, returning `Err(IoError)` if missing.",
        "env_i64": "Reads and parses environment variable `key` as a signed `Int64`, returning `None` if unset or invalid.",
        "env_bool": "Reads environment variable `key` as a boolean (`1`/`true`/`yes`/`on` vs `0`/`false`/`no`/`off`).",
        "set_env!": "Sets environment variable `key` to `val` for the current process.",
        "remove_env!": "Unsets environment variable `key` from the current process.",
        "env_all": "Returns a snapshot of all current environment variables as a `Map[String, String]`.",
        "args": "Returns all command-line arguments including `argv[0]`.",
        "path_entries": "Splits the current `PATH` environment variable into individual directory entries.",
        "cpu_count": "Returns the number of logical CPU cores visible to the process.",
        "cwd": "Returns the current working directory as an owned `String`.",
        "config_dir": "Returns the OS-appropriate user config directory (XDG on Linux, Application Support on macOS, AppData on Windows).",
        "cache_dir": "Returns the OS-appropriate user cache directory.",
        "data_dir": "Returns the OS-appropriate user application data directory.",
        "exit!": "Terminates the process immediately with exit status `code`."
      },
      "examples": [
        {
          "title": "Typed 12-Factor Service Configuration from Environment",
          "caption": "Reads required secrets, typed integers, booleans, and CPU-clamped worker counts cleanly with `env_required`, `env_i64`, `env_bool`, and `clamp_workers`.",
          "code": "import std.os\nimport std.error\n\nstruct RuntimeConfig\n  env_name: String\n  port: Int64\n  debug: Bool\n  workers: Int64\nend\n\ndef load_runtime_config -> Result[RuntimeConfig, IoError]\n  env_name = os.env_or(\"APP_ENV\", \"production\")\n  port     = os.env_i64(\"APP_PORT\") ?? 8080\n  debug    = os.env_bool(\"APP_DEBUG\") ?? false\n  workers  = os.clamp_workers(os.cpu_count, 32)\n  Ok(RuntimeConfig.new(env_name: env_name, port: port, debug: debug, workers: workers))\nend\n\ndef demo_env_config -> Result[Unit, IoError]\n  cfg = try load_runtime_config\n  puts \"host=#{os.hostname} env=#{cfg.env_name} port=#{cfg.port} workers=#{cfg.workers} debug=#{cfg.debug}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Portable Application Config & Cache Paths",
          "caption": "Resolves OS-standard user directories (`config_dir`, `cache_dir`, `temp_dir`) and current working directory without hardcoding `/home` or `/tmp`.",
          "code": "import std.os\nimport std.io.path\nimport std.error\n\ndef resolve_app_dirs(app_name: StrView) -> Result[(String, String), IoError]\n  base_cfg   = os.config_dir ?? (try os.cwd)\n  base_cache = os.cache_dir ?? os.temp_dir\n  cfg_path   = path.join(base_cfg, app_name)\n  cache_path = path.join(base_cache, app_name)\n  Ok((cfg_path, cache_path))\nend\n\ndef demo_dirs -> Result[Unit, IoError]\n  (cfg, cache) = try resolve_app_dirs(\"demantoid-cli\")\n  puts \"pid=#{os.pid} page=#{os.page_size} cfg=#{cfg} cache=#{cache}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os\nimport std.error\n\nstruct RuntimeConfig\n  env_name: String\n  port: Int64\n  debug: Bool\n  workers: Int64\nend\n\ndef load_runtime_config -> Result[RuntimeConfig, IoError]\n  env_name = os.env_or(\"APP_ENV\", \"production\")\n  port     = os.env_i64(\"APP_PORT\") ?? 8080\n  debug    = os.env_bool(\"APP_DEBUG\") ?? false\n  workers  = os.clamp_workers(os.cpu_count, 32)\n  Ok(RuntimeConfig.new(env_name: env_name, port: port, debug: debug, workers: workers))\nend\n\ndef demo_env_config -> Result[Unit, IoError]\n  cfg = try load_runtime_config\n  puts \"host=#{os.hostname} env=#{cfg.env_name} port=#{cfg.port} workers=#{cfg.workers} debug=#{cfg.debug}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.os.sys",
      "domain": "os",
      "sourceFile": "std/os/sys.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Safe RAII POSIX syscalls: OwnedFd, Pipe IPC, anonymous Mmap, poll_fd, eventfd/memfd, and atomic signal flags.",
      "summary": "Wraps low-level POSIX and Linux syscalls in deterministic RAII resources (`OwnedFd`, `Pipe`, `Mmap`) with `IoError` diagnostics, `poll_fd`, `ioctl_ptr`/`ioctl_val`, `eventfd`/`memfd_create`, async-signal-safe atomic signal traps (`install_flag!`, `take_flag!`, `ignore_pipe!`), and 4 verified page-alignment and protection kernels.",
      "why": "Calling raw POSIX `open`/`pipe`/`mmap`/`sigaction` directly invites fd leaks, unmapped-memory bugs, W^X mistakes, and async-signal-unsafe UB inside signal handlers. `std.os.sys` isolates unsafe syscalls behind `impl Drop` handles and atomic signal flags.",
      "when": "Import `std.os.sys` when building IPC pipes, page-aligned anonymous virtual memory buffers, custom event loops (`poll_fd`, `eventfd`), graceful `SIGINT`/`SIGTERM` shutdown loops, or low-level `ioctl` wrappers. For higher-level files use `std.io.fs`; for multi-fd event loops consider `std.sync.reactor`.",
      "how": "`OwnedFd` (implementing `Drop`, `Reader`, and `Writer`) auto-closes valid descriptors on scope exit, `Pipe` owns two `OwnedFd`s, and `Mmap` calls `munmap` in `Drop`. Signal handlers write only to an async-signal-safe atomic flag table read via `take_flag!` (eliminating TOCTOU races), while `page_align_up`, `page4k_align_up`, `page_count`, and `prot_flags` are formally verified.",
      "types": [
        "OwnedFd",
        "Pipe",
        "Mmap"
      ],
      "functions": [
        "page_align_up",
        "page4k_align_up",
        "page_count",
        "prot_flags",
        "page_align_down",
        "prot_valid?",
        "prot_is_wx?",
        "mmap_span_valid?",
        "errno",
        "strerror",
        "fcntl_nonblock",
        "poll_fd",
        "ioctl_ptr",
        "ioctl_val",
        "eventfd",
        "eventfd",
        "memfd_create",
        "memfd_create",
        "madvise_dontneed",
        "pipe",
        "mmap_anon",
        "mmap_anon_rw",
        "valid_signal?",
        "catchable_signal?",
        "signal_name",
        "install_flag!",
        "check_flag?",
        "clear_flag!",
        "take_flag!",
        "ignore!",
        "ignore_pipe!",
        "send_signal!",
        "raise_signal!"
      ],
      "typeDocs": {
        "OwnedFd": "RAII wrapper around a POSIX file descriptor (`impl Drop`, `Reader`, `Writer`) supporting non-blocking mode, `poll`, and raw or string/bytes I/O.",
        "Pipe": "RAII anonymous POSIX pipe pair owning `reader: OwnedFd` and `writer: OwnedFd` with pollable read/write helpers.",
        "Mmap": "RAII anonymous virtual memory mapping (`impl Drop` calls `munmap`) supporting `mprotect!`, `advise_dontneed!`, and safe read/write helpers."
      },
      "fnDocs": {
        "page_align_up": "Formally verified kernel rounding `size` up to a multiple of `page_size` without overflow.",
        "page4k_align_up": "Formally verified kernel rounding `size` up to the next 4 KiB page boundary.",
        "page_count": "Formally verified kernel computing the exact number of pages needed for `size` bytes.",
        "prot_flags": "Formally verified kernel composing POSIX `PROT_READ`/`PROT_WRITE`/`PROT_EXEC` bitmasks.",
        "prot_is_wx?": "Returns `true` if protection flags request both write and execute permissions (W^X violation).",
        "poll_fd": "Polls a single file descriptor for `POLLIN`/`POLLOUT` readiness with a millisecond timeout.",
        "eventfd": "Creates a Linux `eventfd(2)` wrapped in an RAII `OwnedFd` (defaults to `EFD_CLOEXEC`).",
        "memfd_create": "Creates a Linux anonymous memory-backed file via `memfd_create(2)` wrapped in an RAII `OwnedFd`.",
        "install_flag!": "Installs an async-signal-safe atomic flag handler for signal `sig` (e.g. `SIGINT`, `SIGTERM`).",
        "take_flag!": "Atomically checks and clears the signal flag for `sig` without a TOCTOU race.",
        "ignore_pipe!": "Ignores `SIGPIPE` process-wide so broken sockets/pipes return `EPIPE` errors instead of killing the process.",
        "Pipe#create": "Creates a new RAII anonymous POSIX pipe pair.",
        "Pipe#poll_readable": "Polls the read end of the pipe up to `timeout_ms` milliseconds for incoming data.",
        "Mmap#anon_rw": "Maps an anonymous read/write virtual memory region of `len` bytes with automatic `munmap` on drop.",
        "Mmap#mprotect!": "Changes page protection flags on the mapped region (e.g. sealing to `PROT_READ`).",
        "OwnedFd#set_nonblocking!": "Toggles `O_NONBLOCK` on the owned file descriptor via `fcntl`."
      },
      "examples": [
        {
          "title": "Graceful Shutdown Signal Loop with Async-Signal-Safe Flags",
          "caption": "Ignores `SIGPIPE`, installs atomic handlers for `SIGINT` and `SIGTERM`, and drains events cleanly using `take_flag!` and `Pipe#poll_readable`.",
          "code": "import std.os.sys\nimport std.error\n\ndef run_signal_safe_demo -> Result[String, IoError]\n  try sys.ignore_pipe!\n  try sys.install_flag!(sys.SIGINT)\n  try sys.install_flag!(sys.SIGTERM)\n\n  p = try Pipe.create\n  try p.write_str!(\"shutdown-ping\")\n  try sys.raise_signal!(sys.SIGTERM)\n\n  terminated = sys.take_flag!(sys.SIGTERM)\n  ready = try p.poll_readable(50_i32)\n  msg = if ready then try p.read_string!(64) else \"\".to_string end\n  puts \"terminated=#{terminated} sig_name=#{sys.signal_name(sys.SIGTERM)} msg=#{msg}\"\n  Ok(msg)\nend"
        },
        {
          "title": "Page-Aligned Anonymous Mmap Sealed to Read-Only",
          "caption": "Computes a verified 4 KiB-aligned size, populates an RAII `Mmap`, checks W^X safety, and seals the pages read-only with `mprotect!`.",
          "code": "import std.os.sys\nimport std.error\n\ndef create_sealed_buffer(payload: StrView) -> Result[String, IoError]\n  aligned = sys.page4k_align_up(payload.size.to_u64 + 1_u64)\n  region  = try Mmap.anon_rw(aligned.to_i64)\n  try region.write_str!(payload)\n  ro_prot = sys.prot_flags(true, false, false).to_i32\n  try region.mprotect!(ro_prot)\n  puts \"size=#{region.size} readable=#{region.readable?} wx=#{sys.prot_is_wx?(region.prot_bits)}\"\n  region.read_cstr\nend"
        }
      ],
      "snippet": "import std.os.sys\nimport std.error\n\ndef run_signal_safe_demo -> Result[String, IoError]\n  try sys.ignore_pipe!\n  try sys.install_flag!(sys.SIGINT)\n  try sys.install_flag!(sys.SIGTERM)\n\n  p = try Pipe.create\n  try p.write_str!(\"shutdown-ping\")\n  try sys.raise_signal!(sys.SIGTERM)\n\n  terminated = sys.take_flag!(sys.SIGTERM)\n  ready = try p.poll_readable(50_i32)\n  msg = if ready then try p.read_string!(64) else \"\".to_string end\n  puts \"terminated=#{terminated} sig_name=#{sys.signal_name(sys.SIGTERM)} msg=#{msg}\"\n  Ok(msg)\nend"
    },
    {
      "name": "std.os.process",
      "domain": "os",
      "sourceFile": "std/os/process.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Injection-free execvp subprocesses, Command builder, RAII Child pipes, PATH lookup, and shlex quoting.",
      "summary": "Launches external programs safely via direct `execvp` (zero shell injection) using the `Command` builder, captures exit status and output in `ProcessOutput`, supports interactive streaming via RAII `Child` (`Drop` reaps zombies and closes pipes), bounded timeouts (`clamp_timeout_ms`), `which` lookup, and POSIX shell quoting/splitting (`quote_arg`, `join_command`, `split_shell`).",
      "why": "Invoking `system()` or concatenating strings into `/bin/sh -c` creates command-injection vulnerabilities, while manual `fork`/`exec`/`waitpid` risks leaked pipes and zombie processes. `std.os.process` passes argument vectors directly and guarantees cleanup on drop.",
      "when": "Import `std.os.process` to invoke build tools, Git, linters, or interactive worker subprocesses, resolve executables in `PATH`, or safely format/parse POSIX shell command lines.",
      "how": "`Command` builds an argv array, optional working directory, environment overrides, stdin payload, and timeout clamped by the formally verified `clamp_timeout_ms` kernel. `spawn!` returns an RAII `Child` whose `Drop` closes stdio pipes and reaps unwaited children so zombie processes cannot accumulate.",
      "types": [
        "ProcessOutput",
        "Child",
        "Command"
      ],
      "functions": [
        "clamp_timeout_ms",
        "run",
        "which",
        "which",
        "find_in_path",
        "safe_arg?",
        "quote_arg",
        "join_command",
        "split_shell"
      ],
      "typeDocs": {
        "ProcessOutput": "Captured result of a finished subprocess containing `exit_code`, `stdout`, `stderr`, and `success?`/`ok?` predicates.",
        "Child": "RAII handle to a running spawned subprocess (`impl Drop`) with piped stdin/stdout/stderr helpers, `wait!`, `try_wait!`, and `kill!`.",
        "Command": "Mutable subprocess builder configuring program, arguments, working directory, environment, stdin data, stdio piping, and timeout."
      },
      "fnDocs": {
        "clamp_timeout_ms": "Formally verified kernel clamping subprocess timeout milliseconds into a safe non-negative bound.",
        "run": "One-shot convenience runner executing `program` with `args` and capturing `ProcessOutput`.",
        "which": "Searches `PATH` for an executable named `name`, returning its resolved path or `None`.",
        "find_in_path": "Alias for `which` locating an executable across `PATH` directories.",
        "safe_arg?": "Returns `true` iff `arg` is non-empty and safe to emit unquoted in POSIX shells.",
        "quote_arg": "Quotes `arg` safely for POSIX sh/bash/zsh using single quotes with proper escaping.",
        "join_command": "Formats an argument array into a safely quoted POSIX command string for logging or display.",
        "split_shell": "Shlex-style POSIX command-line tokenizer supporting quotes, backslash escapes, and `#` comments.",
        "Command#new": "Creates a new `Command` builder targeting `program` (resolved without a shell).",
        "Command#args!": "Appends multiple arguments to the command's argv list.",
        "Command#cwd!": "Sets the working directory for the child process.",
        "Command#env!": "Adds or overrides an environment variable (`k=v`) for the child process.",
        "Command#timeout_ms!": "Sets an upper execution time limit in milliseconds.",
        "Command#output!": "Runs the command to completion and returns captured `ProcessOutput`.",
        "Command#spawn!": "Starts the child process asynchronously, returning an RAII `Child` handle.",
        "Child#write_stdin!": "Writes data to the spawned child's piped standard input.",
        "Child#read_stdout_all!": "Reads all remaining output from the child's stdout pipe.",
        "Child#wait!": "Blocks until the child exits and returns its exit code."
      },
      "examples": [
        {
          "title": "Running External Tools with Timeout, Env, and Safe Logging",
          "caption": "Resolves `git` via `which`, configures `Command` with working directory, `LC_ALL=C`, and timeout, and logs the safely quoted command.",
          "code": "import std.os.process\nimport std.error\n\ndef git_head_commit(repo_dir: StrView) -> Result[String, IoError]\n  git = process.which(\"git\") ?? \"git\".to_string\n  cmd = Command.new(git)\n  cmd.args!([\"rev-parse\", \"--short\", \"HEAD\"])\n  cmd.cwd!(repo_dir)\n  cmd.env!(\"LC_ALL\", \"C\")\n  cmd.timeout_ms!(3_000)\n  out = try cmd.output!\n  if !out.success?\n    return Err(IoError.other(\"git failed (#{out.exit_code}): #{out.stderr}\"))\n  end\n  puts \"ran: #{process.join_command([\"git\", \"rev-parse\", \"--short\", \"HEAD\"])}\"\n  Ok(out.stdout)\nend"
        },
        {
          "title": "Interactive Streaming Subprocess with RAII Child Pipes",
          "caption": "Spawns a filter subprocess with piped stdio, streams input to stdin, closes stdin to signal EOF, reads stdout, and reaps cleanly.",
          "code": "import std.os.process\nimport std.error\n\ndef sort_lines_external(lines: StrView) -> Result[String, IoError]\n  cmd = Command.new(\"sort\")\n  cmd.pipe_stdio!(true, true, false)\n  child = try cmd.spawn!\n  _ = try child.write_stdin!(lines)\n  child.close_stdin!\n  sorted = try child.read_stdout_all!\n  code = try child.wait!\n  if code != 0_i32\n    return Err(IoError.other(\"sort exited with #{code}\"))\n  end\n  Ok(sorted)\nend"
        }
      ],
      "snippet": "import std.os.process\nimport std.error\n\ndef git_head_commit(repo_dir: StrView) -> Result[String, IoError]\n  git = process.which(\"git\") ?? \"git\".to_string\n  cmd = Command.new(git)\n  cmd.args!([\"rev-parse\", \"--short\", \"HEAD\"])\n  cmd.cwd!(repo_dir)\n  cmd.env!(\"LC_ALL\", \"C\")\n  cmd.timeout_ms!(3_000)\n  out = try cmd.output!\n  if !out.success?\n    return Err(IoError.other(\"git failed (#{out.exit_code}): #{out.stderr}\"))\n  end\n  puts \"ran: #{process.join_command([\"git\", \"rev-parse\", \"--short\", \"HEAD\"])}\"\n  Ok(out.stdout)\nend"
    },
    {
      "name": "std.os.time",
      "domain": "os",
      "sourceFile": "std/os/time.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Monotonic Instant, Duration with Int64 unit extensions (5.seconds), civil DateTime, and pure TZif timezones.",
      "summary": "Provides monotonic benchmarking (`Instant`), typed `Duration` with Ruby-style `extend Int64` unit literals (`250.ms`, `5.seconds`, `2.hours`, `7.days`), Howard Hinnant's O(1) civil calendar (`DateTime` with ISO-8601/RFC 2822 formatting and parsing), and a pure-Demantoid RFC 8536 TZif v1–v4 binary timezone parser (`TimeZone`), backed by 4 verified kernels.",
      "why": "Mixing raw millisecond integers with seconds causes subtle timeout bugs, wall clocks jump backward during NTP adjustments, and DST rules are notoriously hard to implement correctly. `std.os.time` separates monotonic durations from civil timestamps and parses real OS TZif databases directly.",
      "when": "Import `std.os.time` for measuring elapsed latencies (`Instant.now`), expressing readable timeouts (`500.ms`, `30.seconds`), formatting/parsing ISO-8601 timestamps, or converting UTC epochs to IANA regional timezones with DST awareness (`TimeZone.load`).",
      "how": "`Instant` wraps a monotonic nanosecond clock immune to wall-clock jumps. `DateTime` uses Howard Hinnant's branch-free O(1) civil-from-days algorithms, `TimeZone` parses binary RFC 8536 TZif files from the system zoneinfo database in pure Demantoid, and `is_leap_year?`, `days_in_month`, `secs_to_ns`, and `clamp_tz_offset` are formally verified.",
      "types": [
        "Duration",
        "Instant",
        "DateTime",
        "TimeZone"
      ],
      "functions": [
        "is_leap_year?",
        "days_in_month",
        "secs_to_ns",
        "clamp_tz_offset",
        "now_ms",
        "now_secs",
        "monotonic_ns",
        "sleep_ms",
        "sleep",
        "parse",
        "parse_iso8601"
      ],
      "typeDocs": {
        "Duration": "Signed nanosecond span implementing `Equatable`, `Comparable`, and `Printable`, with unit conversions, arithmetic (`add`/`sub`), and `humanize`.",
        "Instant": "Monotonic clock timestamp (`Instant.now`) for measuring elapsed durations safely across wall-clock adjustments.",
        "DateTime": "Civil date-time value with explicit UTC offset and timezone name, supporting ISO-8601, RFC 2822, custom `format`/`parse`, and calendar queries.",
        "TimeZone": "Parsed IANA RFC 8536 TZif timezone database supporting historical/DST offset lookups (`offset_at`, `is_dst_at?`, `to_local`)."
      },
      "fnDocs": {
        "is_leap_year?": "Formally verified Gregorian leap-year predicate.",
        "days_in_month": "Formally verified kernel returning exact days (28–31) for year `y` and month `m`.",
        "secs_to_ns": "Formally verified overflow-safe seconds-to-nanoseconds conversion.",
        "clamp_tz_offset": "Formally verified kernel clamping UTC timezone offsets within valid bounds.",
        "now_ms": "Returns current Unix wall-clock epoch time in milliseconds.",
        "now_secs": "Returns current Unix wall-clock epoch time in seconds.",
        "monotonic_ns": "Returns raw monotonic clock nanoseconds.",
        "sleep": "Suspends the current thread for `Duration` `d`.",
        "sleep_ms": "Suspends the current thread for `ms` milliseconds.",
        "parse_iso8601": "Parses an ISO-8601 / RFC 3339 timestamp string into a `DateTime`.",
        "Int64#ms": "Extension method creating a `Duration` of `self` milliseconds (e.g. `250.ms`).",
        "Int64#seconds": "Extension method creating a `Duration` of `self` seconds (e.g. `5.seconds`).",
        "Int64#hours": "Extension method creating a `Duration` of `self` hours (e.g. `2.hours`).",
        "Instant#elapsed": "Returns the monotonic `Duration` elapsed since this `Instant` was captured.",
        "Duration#humanize": "Formats the duration into a compact human-readable string (e.g. `\"1.25s\"`, `\"42ms\"`).",
        "DateTime#to_iso8601": "Formats the `DateTime` as an ISO-8601 / RFC 3339 string.",
        "DateTime#format": "Formats the `DateTime` with strftime-style specifiers (`%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%z`, `%Z`).",
        "TimeZone#load": "Loads an IANA timezone (e.g. `\"America/New_York\"`) from system TZif files.",
        "TimeZone#to_local": "Converts a Unix UTC timestamp into a localized `DateTime` with accurate DST offset."
      },
      "examples": [
        {
          "title": "Monotonic Deadline & Latency Measurement with Unit Extensions",
          "caption": "Combines `Instant.now` and `extend Int64` duration literals (`250.ms`, `2.seconds`) to measure work and check SLA budgets.",
          "code": "import std.os.time\n\ndef measure_step -> Duration\n  start = Instant.now\n  budget = 1.seconds.add(500.ms)\n  time.sleep(5.ms)\n  elapsed = start.elapsed\n  within_sla = elapsed.as_ns <= budget.as_ns\n  puts \"elapsed=#{elapsed.humanize} budget=#{budget.humanize} ok=#{within_sla}\"\n  elapsed\nend"
        },
        {
          "title": "Parsing ISO-8601 & Converting to Regional IANA TimeZones",
          "caption": "Parses an incoming ISO-8601 timestamp, adds an offset, and renders local time with DST status via `TimeZone.load`.",
          "code": "import std.os.time\nimport std.error\n\ndef format_for_region(iso_ts: StrView, iana_tz: StrView) -> Result[String, ParseError]\n  dt = try DateTime.parse_iso8601(iso_ts)\n  unix_s = dt.to_unix\n  match TimeZone.load(iana_tz)\n    when Ok(tz)\n      local = tz.to_local(unix_s)\n      dst = tz.is_dst_at?(unix_s)\n      Ok(\"#{local.format(\"%Y-%m-%d %H:%M %Z\")} (dst=#{dst})\")\n    when Err(_)\n      Ok(dt.to_rfc2822)\n  end\nend\n\ndef demo_tz -> Result[Unit, ParseError]\n  puts try format_for_region(\"2026-07-15T18:30:00Z\", \"Europe/Madrid\")\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os.time\n\ndef measure_step -> Duration\n  start = Instant.now\n  budget = 1.seconds.add(500.ms)\n  time.sleep(5.ms)\n  elapsed = start.elapsed\n  within_sla = elapsed.as_ns <= budget.as_ns\n  puts \"elapsed=#{elapsed.humanize} budget=#{budget.humanize} ok=#{within_sla}\"\n  elapsed\nend"
    },
    {
      "name": "std.os.cli",
      "domain": "os",
      "sourceFile": "std/os/cli.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Declarative CliSpec and ad-hoc CLI parser with env fallbacks, subcommands, --help, and typo suggestions.",
      "summary": "Provides both a declarative specification builder (`CliSpec`) and an ad-hoc parser (`cli.parse`) supporting boolean/counted flags (`-vvv`), options with defaults and automatic environment variable fallbacks, repeatable options (`multi_opt!`), named positionals, subcommands, auto-generated `--help`/`--version`, and \"did you mean\" typo suggestions backed by verified kernels.",
      "why": "Hand-parsing `os.args` breaks on clustered short flags (`-vv`), `--opt=val`, env-var precedence, missing required arguments, and helpful error messages. `std.os.cli` gives applications polished CLI UX out of the box with zero external dependencies.",
      "when": "Import `std.os.cli` for any command-line binary. Use `CliSpec` for production CLIs needing help text, validation, env fallbacks, and subcommands; use `cli.parse` for quick scripts that just want ad-hoc flag/option extraction.",
      "how": "`CliSpec` validates flags, options, required positionals, and subcommands into a `CliArgs` result (or `ParseError` with Levenshtein typo suggestions using the verified `min3` and `suggest_threshold` kernels). Options check CLI flags first, then `os.env(env_var)`, then `default_val`.",
      "types": [
        "CliArgs",
        "CliSpec"
      ],
      "functions": [
        "min3",
        "suggest_threshold",
        "parse",
        "process_args"
      ],
      "typeDocs": {
        "CliSpec": "Declarative CLI schema builder registering flags, count flags, options (with defaults and env fallbacks), multi-options, positionals, and subcommands.",
        "CliArgs": "Parsed command-line result providing typed accessors (`has_flag?`, `flag_count`, `get_opt`, `get_opt_i64`, `get_all`, `pos_by_name`, `subcommand`, `help_text`)."
      },
      "fnDocs": {
        "min3": "Formally verified kernel returning the minimum of three integers for edit-distance calculation.",
        "suggest_threshold": "Formally verified kernel computing the maximum Levenshtein edit distance for flag typo suggestions.",
        "parse": "Ad-hoc parser extracting flags, options, and positionals from `raw` without declaring a `CliSpec`.",
        "process_args": "Returns process arguments excluding `argv[0]` (`os.args` slice) ready for `spec.parse`.",
        "CliSpec#new": "Creates a new declarative CLI specification with program `name`, `version`, and `about` description.",
        "CliSpec#flag!": "Registers a boolean flag with long name, optional short character, and help description.",
        "CliSpec#count_flag!": "Registers a cumulative counter flag (e.g. `-v`, `-vv`, `-vvv`).",
        "CliSpec#opt!": "Registers a single-value option with default value and optional fallback environment variable.",
        "CliSpec#multi_opt!": "Registers an option that may be repeated multiple times (collected via `get_all`).",
        "CliSpec#pos!": "Registers a named positional argument (required or optional).",
        "CliSpec#subcommand!": "Registers a named subcommand with its help summary.",
        "CliSpec#parse": "Parses `raw` argv entries against the spec, returning `Result[CliArgs, ParseError]`.",
        "CliSpec#parse_env": "Parses the current process's `argv[1..]` directly against the spec.",
        "CliArgs#get_opt_i64": "Parses the named option's string value as a signed `Int64`, returning `ParseError` if invalid.",
        "CliArgs#help_requested?": "Returns `true` if the user passed `-h` or `--help`.",
        "CliArgs#subcommand": "Returns the matched subcommand name, or `None`."
      },
      "examples": [
        {
          "title": "Production Server CLI with Env Fallbacks & Subcommands",
          "caption": "Declares subcommands, counted verbosity flags, repeatable `--header` options, and `DM_PORT` fallback using `CliSpec`.",
          "code": "import std.os.cli\nimport std.error\n\ndef parse_server_cli(argv: Array[String]) -> Result[String, ParseError]\n  spec = CliSpec.new(\"dm-proxy\", \"1.0.0\", \"High-speed reverse proxy\")\n  spec.subcommand!(\"serve\", \"Start the proxy listener\")\n  spec.subcommand!(\"check\", \"Validate configuration file\")\n  spec.count_flag!(\"verbose\", \"v\", \"Increase log verbosity\")\n  spec.opt!(\"port\", \"p\", \"8080\", \"DM_PORT\", \"Listen port\")\n  spec.multi_opt!(\"header\", \"H\", \"Extra response header (repeatable)\")\n  spec.pos!(\"config\", false, \"Path to proxy config file\")\n\n  args = try spec.parse(argv)\n  return Ok(args.help_text) if args.help_requested?\n  return Ok(args.version_text) if args.version_requested?\n\n  port = try args.get_opt_i64(\"port\")\n  sub  = args.subcommand ?? \"serve\".to_string\n  hdrs = args.get_all(\"header\")\n  Ok(\"sub=#{sub} port=#{port} v=#{args.flag_count(\"verbose\")} headers=#{hdrs.size}\")\nend"
        },
        {
          "title": "Zero-Boilerplate Ad-Hoc Argument Parsing for Scripts",
          "caption": "Uses `cli.parse` directly for lightweight utility scripts that need quick flag and positional extraction.",
          "code": "import std.os.cli\nimport std.error\n\ndef run_quick_script(argv: Array[String]) -> Result[Unit, ParseError]\n  args = try cli.parse(argv)\n  dry_run = args.has_flag?(\"dry-run\")\n  out_dir = args.get_opt_or(\"out\", \"./dist\")\n  target  = args.pos(0) ?? \"index.dm\".to_string\n  puts \"target=#{target} out=#{out_dir} dry_run=#{dry_run}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os.cli\nimport std.error\n\ndef parse_server_cli(argv: Array[String]) -> Result[String, ParseError]\n  spec = CliSpec.new(\"dm-proxy\", \"1.0.0\", \"High-speed reverse proxy\")\n  spec.subcommand!(\"serve\", \"Start the proxy listener\")\n  spec.subcommand!(\"check\", \"Validate configuration file\")\n  spec.count_flag!(\"verbose\", \"v\", \"Increase log verbosity\")\n  spec.opt!(\"port\", \"p\", \"8080\", \"DM_PORT\", \"Listen port\")\n  spec.multi_opt!(\"header\", \"H\", \"Extra response header (repeatable)\")\n  spec.pos!(\"config\", false, \"Path to proxy config file\")\n\n  args = try spec.parse(argv)\n  return Ok(args.help_text) if args.help_requested?\n  return Ok(args.version_text) if args.version_requested?\n\n  port = try args.get_opt_i64(\"port\")\n  sub  = args.subcommand ?? \"serve\".to_string\n  hdrs = args.get_all(\"header\")\n  Ok(\"sub=#{sub} port=#{port} v=#{args.flag_count(\"verbose\")} headers=#{hdrs.size}\")\nend"
    },
    {
      "name": "std.os.term",
      "domain": "os",
      "sourceFile": "std/os/term.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "TTY detection, NO_COLOR-aware ANSI/TrueColor styling, cursor escapes, progress bars, and Unicode TableBuilder.",
      "summary": "Provides TTY and terminal-size introspection (`isatty_stdout?`, `size`, `no_color?`), ANSI CSI cursor and alternate-screen control, 16/256/24-bit TrueColor styling respecting `NO_COLOR`, ANSI escape stripping (`strip`, `visible_width`), progress bars, and Unicode-aligned `TableBuilder`, backed by 5 formally verified geometry, color, and progress kernels.",
      "why": "Hardcoding raw ANSI escape codes pollutes redirected logs, breaks under `NO_COLOR=1`, and misaligns tables whenever colored cells contain invisible escape bytes or wide Unicode glyphs. `std.os.term` handles TTY checks, `NO_COLOR`, and ANSI-stripped display width automatically.",
      "when": "Import `std.os.term` for interactive CLI reports, colorized diagnostics, build progress bars, TUI screen updates, and styled tables. For plain colorless ASCII tables or numeric formatting, use `std.text.fmt`.",
      "how": "Styling helpers automatically check `no_color?` (`NO_COLOR` env var or `TERM=dumb`). `visible_width` strips CSI sequences (`ESC [ ...`) before delegating to `std.text.unicode.display_width`, so `TableBuilder` aligns styled and CJK/emoji cells accurately. Five kernels (`clamp_coord`, `effective_dim`, `clamp_u8`, `progress_percent`, `progress_filled_cols`) are formally verified.",
      "types": [
        "TableBuilder"
      ],
      "functions": [
        "clamp_coord",
        "effective_dim",
        "clamp_u8",
        "progress_percent",
        "progress_filled_cols",
        "isatty?",
        "isatty_stdin?",
        "isatty_stdout?",
        "isatty_stderr?",
        "no_color?",
        "cols",
        "rows",
        "size",
        "reset",
        "clear_screen",
        "clear_line",
        "clear_to_eol",
        "cursor_home",
        "cursor_hide",
        "cursor_show",
        "alt_screen_enter",
        "alt_screen_leave",
        "cursor_to",
        "cursor_up",
        "cursor_down",
        "cursor_right",
        "cursor_left",
        "wrap",
        "bold",
        "dim",
        "italic",
        "underline",
        "inverse",
        "strike",
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "magenta",
        "cyan",
        "white",
        "bright_black",
        "bright_red",
        "bright_green",
        "bright_yellow",
        "bright_blue",
        "bright_magenta",
        "bright_cyan",
        "bright_white",
        "fg256",
        "bg256",
        "rgb",
        "bg_rgb",
        "strip",
        "visible_width",
        "progress_bar"
      ],
      "typeDocs": {
        "TableBuilder": "Incremental Unicode- and ANSI-aware table builder (`header!`, `row!`, `render`) that aligns columns by visible display width."
      },
      "fnDocs": {
        "clamp_coord": "Formally verified kernel clamping 1-based ANSI cursor coordinates to safe bounds.",
        "effective_dim": "Formally verified kernel returning a detected terminal dimension or falling back safely when zero/invalid.",
        "clamp_u8": "Formally verified kernel clamping RGB channel values into `0..=255`.",
        "progress_percent": "Formally verified kernel computing integer completion percentage in `0..=100` without division by zero.",
        "progress_filled_cols": "Formally verified kernel computing filled progress bar columns in `0..=width`.",
        "isatty_stdout?": "Returns `true` if standard output is connected to an interactive terminal.",
        "no_color?": "Returns `true` when `NO_COLOR` is set or `TERM=dumb` (per no-color.org).",
        "size": "Returns current terminal dimensions as `(cols, rows)` with safe defaults.",
        "bold": "Wraps `text` in ANSI bold style (or returns plain text when `no_color?`).",
        "green": "Styles `text` in ANSI foreground green.",
        "red": "Styles `text` in ANSI foreground red.",
        "rgb": "Styles `text` with 24-bit TrueColor foreground `(r, g, b)` clamped via `clamp_u8`.",
        "strip": "Strips all ANSI CSI escape sequences from `text`.",
        "visible_width": "Measures real terminal display columns of `s` after stripping ANSI CSI escapes.",
        "progress_bar": "Renders a text progress bar of `width` columns for `done` out of `total`.",
        "cursor_to": "Returns the ANSI CSI escape sequence moving the cursor to 1-based `(row, col)`.",
        "TableBuilder#render": "Renders the accumulated headers and rows as an aligned box table."
      },
      "examples": [
        {
          "title": "Styled CI Build Summary Table with Progress Bar",
          "caption": "Renders a TrueColor banner, verified progress bar, and ANSI-styled `TableBuilder` that gracefully degrades under `NO_COLOR`.",
          "code": "import std.os.term\n\ndef print_ci_summary(passed: Int64, total: Int64)\n  banner = term.bold(term.rgb(80, 220, 150, \"Demantoid CI Pipeline\"))\n  bar = term.progress_bar(passed, total, 24)\n  pct = term.progress_percent(passed, total)\n  tbl = TableBuilder.new\n  tbl.header!([\"Stage\", \"Result\", \"Duration\"])\n  tbl.row!([\"dm check\",  term.green(\"PASS\"), \"14 ms\"])\n  tbl.row!([\"dm verify\", term.cyan(\"319/319\"), \"29 ms\"])\n  tbl.row!([\"LLVM -O3\",  term.yellow(\"native\"), \"61 ms\"])\n  puts banner\n  puts \"Progress: #{bar} #{pct}%\"\n  puts tbl.render\nend"
        },
        {
          "title": "Adaptive Layout & ANSI-Safe Width Measurement",
          "caption": "Inspects TTY status and terminal `(cols, rows)` and verifies visible column widths after stripping ANSI sequences.",
          "code": "import std.os.term\n\ndef print_status_badge(label: StrView, ok: Bool)\n  (w, h) = term.size\n  badge = if ok then term.green(\"[OK]\") else term.red(\"[FAIL]\") end\n  line = \"#{badge} #{term.bold(label)}\"\n  plain = term.strip(line)\n  puts line\n  puts \"tty=#{term.isatty_stdout?} term=#{w}x#{h} visible=#{term.visible_width(line)} plain=#{plain}\"\nend"
        }
      ],
      "snippet": "import std.os.term\n\ndef print_ci_summary(passed: Int64, total: Int64)\n  banner = term.bold(term.rgb(80, 220, 150, \"Demantoid CI Pipeline\"))\n  bar = term.progress_bar(passed, total, 24)\n  pct = term.progress_percent(passed, total)\n  tbl = TableBuilder.new\n  tbl.header!([\"Stage\", \"Result\", \"Duration\"])\n  tbl.row!([\"dm check\",  term.green(\"PASS\"), \"14 ms\"])\n  tbl.row!([\"dm verify\", term.cyan(\"319/319\"), \"29 ms\"])\n  tbl.row!([\"LLVM -O3\",  term.yellow(\"native\"), \"61 ms\"])\n  puts banner\n  puts \"Progress: #{bar} #{pct}%\"\n  puts tbl.render\nend"
    },
    {
      "name": "std.os.log",
      "domain": "os",
      "sourceFile": "std/os/log.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Structured leveled logger emitting human text or escaped JSON to console or any std.io.Writer sink.",
      "summary": "Provides a structured, leveled logger (`LogLevel`: `Debug`, `Info`, `Warn`, `Error`) supporting both human-readable text and properly escaped JSON output with optional ISO-8601 timestamps (`std.os.time`), `LogField` key-value pairs, formally verified level filtering (`level_rank`, `level_enabled?`), and generic `std.io.Writer` sink delivery.",
      "why": "Ad-hoc `puts` debugging breaks down in production services where logs must be filtered by severity, correlated with structured key-value fields, ingested as valid JSON by log aggregators, and directed to files, buffered writers, or test cursors.",
      "when": "Import `std.os.log` in services, daemons, and CLI tools for leveled observability. Use `Logger.new` for local development text logs, `Logger.json` for production structured JSON logs, and `write_entry!`/`write_entry_fields!` when routing logs into `File`, `BufWriter`, or `Cursor`.",
      "how": "`Logger` is an immutable-style value struct configured via fluent `.with_*` methods; level gating uses the formally verified total kernels `level_rank` and `level_enabled?`. JSON mode escapes quotes, backslashes, and control characters so arbitrary field values never produce malformed JSON.",
      "types": [
        "LogLevel",
        "LogField",
        "Logger"
      ],
      "functions": [
        "level_rank",
        "level_enabled?",
        "level_name",
        "should_emit?",
        "field",
        "kv",
        "default_logger",
        "debug!",
        "info!",
        "warn!",
        "error!",
        "debug_kv!",
        "info_kv!",
        "warn_kv!",
        "error_kv!",
        "write_entry!",
        "write_entry_fields!"
      ],
      "typeDocs": {
        "LogLevel": "Severity level enum ordered `Debug < Info < Warn < Error`.",
        "LogField": "Structured key-value metadata pair attached to log entries (constructed via `log.field(k, v)`).",
        "Logger": "Configurable leveled logger supporting text or escaped JSON formatting, ISO-8601 timestamps, console output, and generic `Writer` sinks."
      },
      "fnDocs": {
        "level_rank": "Formally verified total function mapping `LogLevel` variants to monotonically increasing integer ranks (`0..=3`).",
        "level_enabled?": "Formally verified predicate returning `true` iff `msg_level` meets or exceeds `min_level`.",
        "level_name": "Total function returning the canonical uppercase label (`\"DEBUG\"`, `\"INFO\"`, `\"WARN\"`, `\"ERROR\"`).",
        "should_emit?": "Returns `true` if a message at `lvl` should be emitted under threshold `min_lvl`.",
        "field": "Constructs a structured `LogField` key-value pair.",
        "info!": "Emits an `Info`-level log message directly via the default logger.",
        "warn!": "Emits a `Warn`-level log message directly via the default logger.",
        "error!": "Emits an `Error`-level log message directly via the default logger.",
        "debug!": "Emits a `Debug`-level log message directly via the default logger.",
        "info_kv!": "Emits an `Info`-level structured log entry with inline key-value pairs.",
        "warn_kv!": "Emits a `Warn`-level structured log entry with inline key-value pairs.",
        "error_kv!": "Emits an `Error`-level structured log entry with inline key-value pairs.",
        "write_entry!": "Formats and writes a log line (if enabled by `logger.min_level`) to any `W: Writer` sink.",
        "write_entry_fields!": "Formats and writes a structured log line with `LogField` metadata to any `W: Writer` sink.",
        "Logger#new": "Creates a text-mode `Logger` with component `name` and default level `Info`.",
        "Logger#with_level": "Creates a text-mode `Logger` with explicit minimum `LogLevel`.",
        "Logger#json": "Creates a JSON-mode `Logger` with component `name` and minimum `LogLevel`.",
        "Logger#with_timestamps": "Returns a copy of the logger with ISO-8601 timestamps enabled or disabled.",
        "Logger#format_fields": "Formats a message and structured `Array[LogField]` without performing I/O.",
        "Logger#log_fields!": "Emits a structured message with fields directly if enabled by `min_level`.",
        "Logger#info!": "Emits an `Info`-level message if enabled.",
        "Logger#warn!": "Emits a `Warn`-level message if enabled.",
        "Logger#error!": "Emits an `Error`-level message if enabled.",
        "kv": "Alias for `field(key, value)` constructing a structured `LogField` pair.",
        "default_logger": "Returns a default text-mode `Logger` initialized at `LogLevel::Info`.",
        "debug_kv!": "Emits a `Debug`-level structured log entry with inline key-value pairs."
      },
      "examples": [
        {
          "title": "Production JSON Request Logging to a Generic Writer Sink",
          "caption": "Configures a timestamped JSON `Logger` and writes structured request fields into any `std.io.Writer` (shown with `Cursor` for deterministic testing).",
          "code": "import std.os.log\nimport std.io\nimport std.error\n\ndef log_http_request[W: Writer](mut sink: W, method: StrView, path: StrView, status: Int64) -> Result[Unit, IoError]\n  lg = Logger.json(\"http-api\", LogLevel::Info).with_timestamps(true)\n  fields = [\n    log.field(\"method\", method),\n    log.field(\"path\", path),\n    log.field(\"status\", \"#{status}\")\n  ]\n  lvl = if status >= 500 then LogLevel::Error elsif status >= 400 then LogLevel::Warn else LogLevel::Info end\n  log.write_entry_fields!(mut sink, lg, lvl, \"request completed\", fields)\nend\n\ndef demo_json_logs -> Result[String, IoError]\n  mut buf = Cursor.new\n  try log_http_request(mut buf, \"POST\", \"/v1/orders\", 201)\n  try log_http_request(mut buf, \"GET\", \"/v1/missing\", 404)\n  Ok(buf.to_string)\nend"
        },
        {
          "title": "Environment-Driven Text Logger with Level Filtering",
          "caption": "Switches between `Debug` and `Info` verbosity dynamically and emits structured text entries.",
          "code": "import std.os.log\nimport std.os\n\ndef build_app_logger(component: StrView) -> Logger\n  debug_on = os.env_bool(\"APP_DEBUG\") ?? false\n  min_lvl = if debug_on then LogLevel::Debug else LogLevel::Info end\n  Logger.with_level(component, min_lvl).with_timestamps(true)\nend\n\ndef demo_text_logger\n  lg = build_app_logger(\"worker\")\n  lg.debug!(\"initializing cache\")\n  lg.info!(\"worker ready\")\n  lg.log_fields!(LogLevel::Warn, \"retry scheduled\", [log.field(\"attempt\", \"2\"), log.field(\"backoff\", \"250ms\")])\nend"
        }
      ],
      "snippet": "import std.os.log\nimport std.io\nimport std.error\n\ndef log_http_request[W: Writer](mut sink: W, method: StrView, path: StrView, status: Int64) -> Result[Unit, IoError]\n  lg = Logger.json(\"http-api\", LogLevel::Info).with_timestamps(true)\n  fields = [\n    log.field(\"method\", method),\n    log.field(\"path\", path),\n    log.field(\"status\", \"#{status}\")\n  ]\n  lvl = if status >= 500 then LogLevel::Error elsif status >= 400 then LogLevel::Warn else LogLevel::Info end\n  log.write_entry_fields!(mut sink, lg, lvl, \"request completed\", fields)\nend\n\ndef demo_json_logs -> Result[String, IoError]\n  mut buf = Cursor.new\n  try log_http_request(mut buf, \"POST\", \"/v1/orders\", 201)\n  try log_http_request(mut buf, \"GET\", \"/v1/missing\", 404)\n  Ok(buf.to_string)\nend"
    },
    {
      "name": "std.os.ffi",
      "domain": "os",
      "sourceFile": "std/os/ffi.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Allocator-typed RAII FFI wrappers (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`, `CString`), DME leak tracking, process sandboxing, and `trusted` raw memory primitives.",
      "summary": "Provides allocator-typed RAII wrappers (`CAllocBuf` for `libc`, `DmeRawBuf` for DME, `CString`, `ForeignHandle`, `OutSlot`), runtime allocator ownership inspection (`dme_owns_ptr?`, `DmeScopedCTracker`), process-level C sandboxing (`run_process_sandbox`, `TaintedBytes`, `SandboxResult`), safe `libc` helpers (`c_strlen`, `c_atoi`, `c_abs`, `c_getpid`, `c_memcmp`), verified alignment/bounds kernels, and `pub trusted def` raw memory primitives.",
      "why": "Interfacing with C ABI libraries introduces allocator mismatches (`libc::free` on DME pointers or vice versa), double-frees, null-pointer dereferences, interior NUL truncation, and leaks on error paths. `std.os.ffi` separates allocator namespaces at the type level and isolates raw pointer operations behind `pub trusted def` so every boundary stays minimal and auditable with `dm audit --strict-ffi`.",
      "when": "Import `std.os.ffi` when writing Demantoid bindings over C libraries (via `extern_spec` and `#[repr(C)]`), owning `libc` or DME raw buffers (`CAllocBuf` / `DmeRawBuf`), wrapping custom C handles (`ForeignHandle`), tracking C allocations routed through DME hooks (`DmeScopedCTracker`), or isolating untrusted C code (`run_process_sandbox`).",
      "how": "Use `CAllocBuf` for `libc`-owned buffers and `DmeRawBuf` for DME-owned buffers so allocator mismatches are compile-time errors. Validate NUL-free C strings with `CString.try_new` (or `.to_string.as_cstr` on owned `String`), wrap custom C destructors in `ForeignHandle` (using `transfer_if!` for conditional C ownership transfer), and keep any low-level `ffi.read_*`/`write_*`/`alloc`/`free` calls inside `trusted(reason: \"...\") do ... end`.",
      "types": [
        "CAllocBuf",
        "DmeRawBuf",
        "CString",
        "ForeignHandle",
        "OutSlot",
        "DmeScopedCTracker",
        "TaintedBytes",
        "SandboxResult"
      ],
      "functions": [
        "ffi_align_size",
        "ffi_offset_in_bounds?",
        "null",
        "null?",
        "dme_owns_ptr?",
        "dme_ptr_kind",
        "from_cstr",
        "bytes_from_ptr",
        "string_from_ptr",
        "cstr_len",
        "alloc",
        "free",
        "c_strlen",
        "c_atoi",
        "c_abs",
        "c_getpid",
        "c_memcmp",
        "ptr_to_u64",
        "u64_to_ptr",
        "ptr_add",
        "read_u8",
        "read_u16",
        "read_u32",
        "read_u64",
        "write_u8!",
        "write_u16!",
        "write_u32!",
        "write_u64!",
        "memmove!",
        "memset!",
        "run_process_sandbox"
      ],
      "typeDocs": {
        "CAllocBuf": "Move-only RAII buffer backed by `libc` (`calloc`/`realloc`/`free`). Disjoint from `DmeRawBuf` at the type level; `from_raw` rejects null and DME-owned pointers.",
        "DmeRawBuf": "Move-only RAII buffer backed by Demantoid's DME allocator (`dm_rt_dme_*`). Disjoint from `CAllocBuf`; supports `realloc!`, `usable_size`, and `into_raw!`.",
        "CString": "Validated NUL-terminated string guaranteed to contain no interior `\\0` bytes (`CString.try_new`).",
        "ForeignHandle": "Move-only RAII wrapper pairing an opaque C `RawPtr` with a custom destructor `Fn(RawPtr)`; supports `into_raw!` and `transfer_if!` for conditional ownership transfer.",
        "OutSlot": "Null-initialized slot for C out-parameters (`T** out_ptr`) with `null?`, `get`, `set!`, and `take_raw!`.",
        "DmeScopedCTracker": "RAII leak-checking scope (`begin`, `live_count`, `live_bytes`, `finish!`) for C libraries configured with DME allocator hooks.",
        "TaintedBytes": "Untrusted byte buffer copied out of a sandbox (copy-on-verify); requires `verify_max_len` or `verify_non_empty` before consumption.",
        "SandboxResult": "Typed outcome of `run_process_sandbox`: `Ok(TaintedBytes, Int32) | Crashed | Timeout | SpawnError`."
      },
      "fnDocs": {
        "ffi_align_size": "Formally verified kernel rounding buffer size `len` up to a power-of-two alignment `align`.",
        "ffi_offset_in_bounds?": "Formally verified kernel proving `[offset, offset + elem_size)` fits within `total_len` without overflow.",
        "null": "Returns a typed null `RawPtr`.",
        "null?": "Returns `true` if `ptr` is null.",
        "dme_owns_ptr?": "O(1) lock-free query returning `true` when `ptr` belongs to Demantoid's DME allocator.",
        "dme_ptr_kind": "Returns DME segment classification (`0=FOREIGN`, `1=NORMAL`, `2=HUGE_HEAD`, `3=HUGE_CONT`).",
        "alloc": "`trusted def` allocating `bytes` of zeroed `libc` memory (prefer `CAllocBuf.alloc`).",
        "free": "`trusted def` releasing `libc` memory; traps with `[DME FFI TRAP]` if passed a DME pointer.",
        "from_cstr": "`trusted def` copying a NUL-terminated `CStr` into an owned `String` (empty if null).",
        "bytes_from_ptr": "`trusted def` viewing `len` bytes starting at `ptr` (empty if null).",
        "string_from_ptr": "`trusted def` copying `len` bytes starting at `ptr` into an owned `String` (empty if null).",
        "ptr_add": "`trusted def` computing `base + offset` in bytes using wrap-safe pointer-integer arithmetic.",
        "read_u32": "`trusted def` reading an unaligned host-endian `UInt32` at `base + offset` (returns `0` if null).",
        "read_u64": "`trusted def` reading an unaligned host-endian `UInt64` at `base + offset` (returns `0` if null).",
        "write_u32!": "`trusted def` writing a host-endian `UInt32` at `base + offset` (no-op if null).",
        "write_u64!": "`trusted def` writing a host-endian `UInt64` at `base + offset` (no-op if null).",
        "memmove!": "`trusted def` copying `len` bytes from `src` to `dst` safely even when regions overlap.",
        "memset!": "`trusted def` filling `len` bytes starting at `dst` with `byte`.",
        "c_strlen": "Safe wrapper around `libc` `strlen`.",
        "c_memcmp": "Safe wrapper comparing `n` bytes of two `Bytes` views via `memcmp`.",
        "c_getpid": "Returns the current OS process ID as `Int32`.",
        "run_process_sandbox": "`trusted def` executing a C worker in an isolated child process with memory/CPU/timeout limits and copy-on-verify output."
      },
      "examples": [
        {
          "title": "Allocator-Typed `CAllocBuf` with Verified Bounds & `trusted` Access",
          "caption": "Allocates a `libc` buffer with `CAllocBuf.alloc` (automatic `Drop` cleanup), verifies offsets with `ffi_offset_in_bounds?`, and isolates raw pointer writes inside `trusted(reason: \"...\")`.",
          "code": "import std.os.ffi\n\ndef demo_verified_c_buffer -> UInt64\n  total = ffi.ffi_align_size(24_u64, 8_u64)\n  match CAllocBuf.alloc(total)\n    when None then 0_u64\n    when Some(buf)\n      assert !ffi.dme_owns_ptr?(buf.as_ptr)\n      val = trusted(reason: \"offsets 0..4 and 8..16 are verified within total\") do\n        p = buf.as_ptr\n        ffi.memset!(p, 0_u8, total)\n        if ffi.ffi_offset_in_bounds?(0_u64, 4_u64, total) && ffi.ffi_offset_in_bounds?(8_u64, 8_u64, total)\n          ffi.write_u32!(p, 0_u64, 0xCAFE_BABE_u32)\n          ffi.write_u64!(p, 8_u64, 987_654_321_u64)\n        end\n        hdr = ffi.read_u32(p, 0_u64)\n        v = ffi.read_u64(p, 8_u64)\n        puts \"hdr=#{hdr} val=#{v} pid=#{ffi.c_getpid}\"\n        v\n      end\n      val\n  end\nend"
        },
        {
          "title": "Disjoint `DmeRawBuf`, Validated `CString`, and `DmeScopedCTracker`",
          "caption": "Demonstrates separating DME-owned memory (`DmeRawBuf`) from `libc` memory (`CAllocBuf`), validating NUL-free strings with `CString.try_new`, and verifying zero DME leaks with `DmeScopedCTracker`.",
          "code": "import std.os.ffi\n\ndef demo_dme_buf_and_cstring -> Bool\n  tracker = DmeScopedCTracker.begin\n  match DmeRawBuf.alloc(64_u64)\n    when None then false\n    when Some(dbuf)\n      assert ffi.dme_owns_ptr?(dbuf.as_ptr)\n      assert dbuf.realloc!(128_u64)\n      dbuf.free!\n      match CString.try_new(\"demantoid\")\n        when Ok(cs)\n          assert cs.len == 9_u64\n          assert ffi.c_strlen(cs.as_str) == 9_u64\n          tracker.finish! == 0\n        when Err(_) then false\n      end\n  end\nend"
        }
      ],
      "snippet": "import std.os.ffi\n\ndef demo_verified_c_buffer -> UInt64\n  total = ffi.ffi_align_size(24_u64, 8_u64)\n  match CAllocBuf.alloc(total)\n    when None then 0_u64\n    when Some(buf)\n      assert !ffi.dme_owns_ptr?(buf.as_ptr)\n      trusted(reason: \"offsets 0..4 and 8..16 are verified within total\") do\n        p = buf.as_ptr\n        ffi.memset!(p, 0_u8, total)\n        if ffi.ffi_offset_in_bounds?(0_u64, 4_u64, total) && ffi.ffi_offset_in_bounds?(8_u64, 8_u64, total)\n          ffi.write_u32!(p, 0_u64, 0xCAFE_BABE_u32)\n          ffi.write_u64!(p, 8_u64, 987_654_321_u64)\n        end\n        ffi.read_u64(p, 8_u64)\n      end\n  end\nend"
    },
    {
      "name": "std.os.dynlib",
      "domain": "os",
      "sourceFile": "std/os/dynlib.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Policy-enforced runtime loader for Demantoid Native Dynamic Libraries (DLLD) with DMMETA v1 introspection.",
      "summary": "Opens `.so`, `.dylib`, and `.dll` libraries compiled with `--shared --dm-abi`, decodes their embedded `DMMETA v1` section, enforces `DynLibPolicy` (`no_alloc`, `--verified`, capabilities, `specs_hash`, `abi_hash`), introspects MVS parameter modes (`Borrow`/`Mut`/`Take`/`View`) and `linear` flags, and resolves validated symbol pointers for `Ffi.call`.",
      "why": "Calling raw `dlopen`/`LoadLibraryA` bypasses Demantoid's ownership, linearity, `no_alloc`, capability, and formal-verification guarantees. `std.os.dynlib` is fail-closed: it refuses plain C libraries without `DMMETA v1` and validates caller policies before exposing any symbol pointer.",
      "when": "Import `std.os.dynlib` when building native plugin hosts, hot-swappable DSP/risk modules, or closed-source dynamic extensions that must obey strict `no_alloc`, capability, or `specs_hash` policies at load time.",
      "how": "Wraps cross-platform OS dynamic loading (`dlopen`/`dlsym`/`dlclose` on Unix, `LoadLibraryA`/`GetProcAddress`/`FreeLibrary` on Windows) in `demantoid-rt` behind an RAII `DynLib` handle (`impl Drop`). Calls `@__dm_abi_descriptor(ptr %out_len)`, decodes `DMMETA v1` with bounds checks, and exposes `param_mode_from_u8` (`verified total def`) alongside symbol lookup and policy verification.",
      "types": [
        "DynLib",
        "DynLibPolicy",
        "ParamMode"
      ],
      "keySymbols": {
        "DynLib.open": "Opens a DLLD library and decodes `DMMETA v1`; rejects plain C libraries missing `__dm_abi_descriptor`.",
        "DynLib.open_with_policy": "Opens a DLLD library and enforces `DynLibPolicy` (`no_alloc`, `--verified`, `allowed_caps`, `expected_specs_hash`, `expected_abi_hash`).",
        "DynLibPolicy.strict_pure": "Builds a strict policy requiring `no_alloc`, `--verified`, `CAP_NONE`, and an exact `specs_hash`.",
        "DynLib.symbol_param_mode": "Returns `ParamMode::Borrow | Mut | Take | View` for a symbol parameter from `DMMETA v1`.",
        "DynLib.symbol_param_linear?": "Returns `true` if the parameter type is a `linear view struct`.",
        "DynLib.resolve_ptr": "Resolves a validated exported symbol pointer ready for `Ffi.call[Ret](fp, ...)`."
      },
      "examples": [
        {
          "title": "Loading a Verified Pure DLLD Plugin with `DynLibPolicy.strict_pure`",
          "caption": "Validates `no_alloc`, `--verified`, zero capabilities, and exact `specs_hash`, inspects MVS `take` + `linear`, and invokes `safe_add_fee` dynamically.",
          "code": "import std.os.dynlib\nimport std.os.ffi\n\ndef load_and_call(path: StrView, specs_hash: StrView) -> UInt64\n  pol = dynlib.DynLibPolicy.strict_pure(specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(path, pol)\n    when Ok(l) then l\n    when Err(_) then return 0_u64\n  end\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n    when Ok(p) then p\n    when Err(_) then return 0_u64\n  end\n  trusted(reason: \"invoke DMMETA-validated safe_add_fee symbol\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\nend"
        }
      ],
      "snippet": "import std.os.dynlib\nimport std.os.ffi\n\ndef load_and_call(path: StrView, specs_hash: StrView) -> UInt64\n  pol = dynlib.DynLibPolicy.strict_pure(specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(path, pol)\n    when Ok(l) then l\n    when Err(_) then return 0_u64\n  end\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n    when Ok(p) then p\n    when Err(_) then return 0_u64\n  end\n  trusted(reason: \"invoke DMMETA-validated safe_add_fee symbol\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\nend"
    },
    {
      "name": "std.sync.atomic",
      "domain": "sync",
      "sourceFile": "std/sync/atomic.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Hardware atomic cells, 128-bit double-width CAS, memory orderings, and fences for lock-free threads.",
      "summary": "Provides thread-safe hardware atomics (`AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicBool`, zero-heap `InlineAtomic*` cells, and 16-byte aligned `AtomicU128`) together with explicit memory orderings and hardware fences.",
      "why": "Sharing mutable counters, shutdown flags, or lock-free state across OS threads without synchronization causes data races and undefined behavior. Mutexes solve this safely, but locking on every increment or readiness check introduces kernel contention and cache bouncing on hot paths.",
      "when": "Import `std.sync.atomic` for lock-free counters, publication flags, ABA-free versioned pointers (`AtomicU128`), and low-level concurrent structures shared across `task_scope` threads. Reach for `std.sync.mutex` (`Locked[T]`, `RwLock`) when coordinating multi-field invariants, or `std.sync.channel` when passing ownership of messages between workers.",
      "how": "Heap-handle atomics (`AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicBool`) wrap C11 `<stdatomic.h>` cells in `dm_rt` with deterministic `impl Drop` cleanup so shallow copies captured by `task_scope` threads reference the same cell. `InlineAtomic*` types embed the atomic word directly inside a struct without heap allocation, while `AtomicU128` uses `#[repr(C, align(16))]` to emit hardware `LOCK CMPXCHG16B` on x86_64 and `CASP` on ARM64; `clamp_order` is formally verified to keep ordering constants within valid bounds.",
      "types": [
        "AtomicI64",
        "AtomicBool",
        "AtomicU64",
        "AtomicI32",
        "InlineAtomicI64",
        "InlineAtomicU64",
        "InlineAtomicI32",
        "InlineAtomicBool",
        "AtomicU128"
      ],
      "functions": [
        "clamp_order",
        "fence!",
        "fence_acquire",
        "fence_release",
        "fence_seq_cst"
      ],
      "typeDocs": {
        "AtomicI64": "Heap-allocated, RAII-managed 64-bit signed atomic integer safely shareable across `task_scope` OS threads.",
        "AtomicBool": "Heap-allocated, RAII-managed atomic boolean ideal for cross-thread readiness signals and shutdown flags.",
        "AtomicU64": "Heap-allocated, RAII-managed 64-bit unsigned atomic integer supporting bitmask and arithmetic RMW operations.",
        "AtomicI32": "Heap-allocated, RAII-managed 32-bit signed atomic integer for compact lock-free counters and state machines.",
        "InlineAtomicI64": "Zero-heap inline 64-bit signed atomic cell embeddable directly inside structs or shared memory regions.",
        "InlineAtomicU64": "Zero-heap inline 64-bit unsigned atomic cell supporting relaxed, acquire/release, and sequentially consistent operations.",
        "InlineAtomicI32": "Zero-heap inline 32-bit signed atomic cell with direct `RawPtr` access via `as_ptr`.",
        "InlineAtomicBool": "Zero-heap inline atomic boolean stored in a 32-bit word for embedding inside lock-free structs.",
        "AtomicU128": "16-byte aligned (`#[repr(C, align(16))]`) double-width 128-bit atomic supporting lock-free tagged CAS (`CMPXCHG16B` / `CASP`)."
      },
      "fnDocs": {
        "clamp_order": "Formally verified total function clamping any integer ordering into the valid `[ORDER_RELAXED, ORDER_SEQ_CST]` range.",
        "fence!": "Emits a hardware memory fence with the specified C11 memory ordering (`ORDER_ACQUIRE`, `ORDER_RELEASE`, `ORDER_ACQ_REL`, or `ORDER_SEQ_CST`).",
        "fence_acquire": "Emits an acquire memory fence preventing subsequent reads/writes from being reordered before it.",
        "fence_release": "Emits a release memory fence ensuring prior writes become visible before subsequent stores.",
        "fence_seq_cst": "Emits a full sequentially consistent hardware memory barrier across all threads.",
        "AtomicI64#new": "Allocates a new thread-safe `AtomicI64` initialized to `init` with deterministic `Drop` cleanup.",
        "AtomicI64#load": "Atomically loads the current `Int64` value with sequentially consistent ordering.",
        "AtomicI64#load_ord": "Atomically loads the current `Int64` value using an explicit memory ordering constant.",
        "AtomicI64#store!": "Atomically writes `val` with sequentially consistent ordering.",
        "AtomicI64#store_ord!": "Atomically writes `val` using an explicit memory ordering such as `ORDER_RELEASE`.",
        "AtomicI64#fetch_add!": "Atomically adds `delta` to the cell and returns the previous value.",
        "AtomicI64#compare_exchange!": "Atomically replaces `expected` with `desired` if equal, returning `true` on success.",
        "AtomicBool#load_ord": "Loads the boolean flag with explicit ordering (typically `ORDER_ACQUIRE` on the consumer side).",
        "AtomicBool#store_ord!": "Stores the boolean flag with explicit ordering (typically `ORDER_RELEASE` on the publisher side).",
        "AtomicU128#pack": "Packs a 64-bit payload (`lo`) and 64-bit version tag (`hi`) into a single `UInt128` for ABA-free CAS.",
        "AtomicU128#compare_exchange!": "Performs a hardware 128-bit atomic compare-and-swap (`LOCK CMPXCHG16B` / `CASP`), returning `true` if updated."
      },
      "examples": [
        {
          "title": "Lock-Free Multi-Thread Counter & Release/Acquire Signal",
          "caption": "Shares an `AtomicI64` counter and `AtomicBool` readiness flag across real OS threads in a `task_scope` without locking.",
          "code": "import std.sync.atomic\n\ndef parallel_metrics_demo\n  processed = AtomicI64.new(0)\n  done = AtomicBool.new(false)\n\n  task_scope do |s|\n    w1 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    w2 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    _ = w1.join + w2.join\n    # Publish final count with release semantics\n    done.store_ord!(true, atomic.ORDER_RELEASE)\n  end\n\n  if done.load_ord(atomic.ORDER_ACQUIRE)\n    # Claim one final CAS transition from 20_000 -> 0\n    reset_ok = processed.compare_exchange!(20_000, 0)\n    puts \"reset=#{reset_ok} final=#{processed.load}\"\n  end\nend"
        },
        {
          "title": "ABA-Free Versioned State with 128-Bit AtomicU128",
          "caption": "Packs a 64-bit sequence counter and 64-bit generation tag into `AtomicU128` for double-width compare-and-swap.",
          "code": "import std.sync.atomic\n\ndef versioned_cas_update(mut cell: AtomicU128, new_payload: UInt64) -> Bool\n  cur = cell.load_acquire\n  old_payload = AtomicU128.unpack_lo(cur)\n  old_gen = AtomicU128.unpack_hi(cur)\n\n  next_val = AtomicU128.pack(new_payload, old_gen + 1_u64)\n  updated = cell.compare_exchange!(cur, next_val)\n  puts \"payload #{old_payload} -> #{new_payload} (gen #{old_gen} -> #{old_gen + 1_u64}) ok=#{updated}\"\n  updated\nend\n\ndef demo_u128\n  mut head = AtomicU128.new(AtomicU128.pack(100_u64, 1_u64))\n  _ = versioned_cas_update(mut head, 250_u64)\n  atomic.fence_seq_cst\nend"
        }
      ],
      "snippet": "import std.sync.atomic\n\ndef parallel_metrics_demo\n  processed = AtomicI64.new(0)\n  done = AtomicBool.new(false)\n\n  task_scope do |s|\n    w1 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    w2 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    _ = w1.join + w2.join\n    # Publish final count with release semantics\n    done.store_ord!(true, atomic.ORDER_RELEASE)\n  end\n\n  if done.load_ord(atomic.ORDER_ACQUIRE)\n    # Claim one final CAS transition from 20_000 -> 0\n    reset_ok = processed.compare_exchange!(20_000, 0)\n    puts \"reset=#{reset_ok} final=#{processed.load}\"\n  end\nend"
    },
    {
      "name": "std.sync.mutex",
      "domain": "sync",
      "sourceFile": "std/sync/mutex.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "POSIX mutexes, RwLock, Condvar, Barrier, Semaphore, and thread-safe Locked[T] / OnceCell[T] wrappers.",
      "summary": "Provides a complete POSIX synchronization toolkit with deterministic RAII cleanup (`Mutex`, `MutexI64`, `RwLock`, `Condvar`, `Barrier`, `OnceFlag`, `Semaphore`) alongside typed thread-safe containers `Locked[T]` (scoped `lock! do |mut v| ... end`, no `Clone` bound required) and `OnceCell[T: Clone]`.",
      "why": "Coordinating complex shared state, read-heavy caches, concurrency limits, and multi-phase worker pipelines requires blocking OS primitives rather than busy-spinning on atomics. Managing raw pthread handles manually is error-prone and leaks kernel resources on early returns.",
      "when": "Use `Locked[T]` and `OnceCell[T]` for ergonomic, race-free shared state and one-time lazy initialization across `task_scope` threads. Use `RwLock` for read-mostly configurations, `Semaphore` to bound concurrent jobs/connections, `Barrier` for phased parallel algorithms, and `Mutex` + `Condvar` for custom wait conditions; prefer `std.sync.channel` for producer-consumer work queues.",
      "how": "`Mutex`, `RwLock`, and `Condvar` wrap POSIX `pthread_mutex_t`, `pthread_rwlock_t`, and `pthread_cond_t` through `dm_rt` with `impl Drop` destructors. Generic `Locked[T]` and `OnceCell[T]` store values inside a single-slot heap array guarded by a `Mutex` (and an `AtomicBool` fast path in `OnceCell`) so shallow captures in `task_scope` share one synchronized cell; `barrier_next_gen` and `semaphore_add_permits` are formally verified against overflow.",
      "types": [
        "Mutex",
        "MutexI64",
        "RwLock",
        "Condvar",
        "Barrier",
        "OnceFlag",
        "Semaphore",
        "Locked",
        "OnceCell"
      ],
      "functions": [
        "barrier_next_gen",
        "semaphore_add_permits"
      ],
      "typeDocs": {
        "Mutex": "POSIX mutual-exclusion lock (`pthread_mutex_t`) with deterministic RAII `Drop` cleanup.",
        "MutexI64": "Convenience mutex-guarded 64-bit integer providing atomic-like `get`, `set!`, `add!`, and `swap!` methods.",
        "RwLock": "Reader-writer lock (`pthread_rwlock_t`) allowing concurrent readers or a single exclusive writer.",
        "Condvar": "Condition variable (`pthread_cond_t`) for blocking threads until a predicate protected by a `Mutex` becomes true.",
        "Barrier": "Reusable multi-thread rendezvous barrier that releases all `parties` together and elects exactly one leader per generation.",
        "OnceFlag": "Lightweight atomic one-time execution gate ensuring initialization runs at most once across threads.",
        "Semaphore": "Counting semaphore built on `Mutex` + `Condvar` + `AtomicI64` for bounding concurrent resource access.",
        "Locked": "Generic `Locked[T]` wrapper (no `Clone` bound) pairing a heap-backed slot with a `Mutex`; access or mutate `T` exclusively inside `locked.lock! do |mut v| ... end`.",
        "OnceCell": "Generic `OnceCell[T: Clone]` thread-safe container initialized at most once with lock-free read checks after publication."
      },
      "fnDocs": {
        "barrier_next_gen": "Formally verified helper advancing a barrier generation counter without integer overflow.",
        "semaphore_add_permits": "Formally verified helper adding permits to a semaphore safely without signed overflow.",
        "Mutex#lock!": "Blocks the calling thread until exclusive ownership of the mutex is acquired.",
        "Mutex#try_lock!": "Attempts to acquire the mutex without blocking, returning `true` if acquired.",
        "Mutex#unlock!": "Releases exclusive ownership of the mutex so waiting threads can proceed.",
        "RwLock#read_lock!": "Acquires shared read access, allowing multiple concurrent readers while blocking writers.",
        "RwLock#write_lock!": "Acquires exclusive write access, blocking until all active readers and writers finish.",
        "Condvar#wait!": "Atomically releases `mtx`, suspends the thread until notified, and re-acquires `mtx` before returning.",
        "Condvar#wait_timeout_ms!": "Waits up to `timeout_ms` milliseconds for a notification, returning `true` if notified before expiring.",
        "Barrier#wait!": "Blocks until all `parties` arrive; returns `true` for the single elected leader thread and `false` for others.",
        "Semaphore#acquire!": "Decrements an available permit, blocking until another thread calls `release!` if none remain.",
        "Semaphore#release!": "Returns one permit to the semaphore and wakes a waiting thread.",
        "OnceCell#get_or_init!": "Initializes the cell on the first caller with `val` and returns the winning value to all callers.",
        "Locked#new": "Creates a new mutex-protected `Locked[T]` taking ownership of `val` (`Locked[T].new(take val)`).",
        "Locked#lock!": "Acquires the mutex, yields exclusive `mut v: T` to the inline block (`locked.lock! do |mut v| ... end`), and guarantees unlock on exit."
      },
      "examples": [
        {
          "title": "Bounded Worker Concurrency with Semaphore & OnceCell Config",
          "caption": "Initializes shared config once across threads with `OnceCell[String]` and caps concurrent work using `Semaphore` and `defer`.",
          "code": "import std.sync.mutex\nimport std.sync.thread\n\ndef bounded_pool_demo\n  endpoint = OnceCell[String].new\n  permits = Semaphore.new(2)\n  completed = MutexI64.new(0)\n\n  task_scope do |s|\n    i = 0\n    while i < 4\n      id = i\n      _ = s.spawn do\n        url = endpoint.get_or_init!(take \"https://api.example.com\".to_string)\n        permits.acquire!\n        defer { permits.release! }\n\n        thread.sleep_ms(10)\n        n = completed.add!(1)\n        puts \"worker=#{id} url=#{url} done=#{n}\"\n        0\n      end\n      i += 1\n    end\n  end\n\n  puts \"total_completed=#{completed.get} available_permits=#{permits.available}\"\nend"
        },
        {
          "title": "Two-Phase Parallel Computation with Barrier & Locked[T]",
          "caption": "Synchronizes three threads across phases using `Barrier`, elects a single leader to update state inside `Locked[String].lock! do |mut v| ... end`, and reads it safely.",
          "code": "import std.sync.mutex\n\ndef phased_pipeline_demo\n  bar = Barrier.new(3)\n  stage = Locked[String].new(take \"booting\".to_string)\n\n  leaders = task_scope do |s|\n    w1 = s.spawn do\n      is_leader = bar.wait!\n      if is_leader then stage.lock! do |mut st| st = \"phase-2\".to_string end end\n      _ = bar.wait!\n      if is_leader then 1 else 0 end\n    end\n\n    w2 = s.spawn do\n      is_leader = bar.wait!\n      if is_leader then stage.lock! do |mut st| st = \"phase-2\".to_string end end\n      _ = bar.wait!\n      if is_leader then 1 else 0 end\n    end\n\n    main_leader = bar.wait!\n    if main_leader then stage.lock! do |mut st| st = \"phase-2\".to_string end end\n    _ = bar.wait!\n\n    (if main_leader then 1 else 0 end) + w1.join + w2.join\n  end\n\n  stage.lock! do |mut st|\n    puts \"elected_leaders=#{leaders} stage=#{st}\"\n  end\nend"
        }
      ],
      "snippet": "import std.sync.mutex\nimport std.sync.thread\n\ndef bounded_pool_demo\n  endpoint = OnceCell[String].new\n  permits = Semaphore.new(2)\n  completed = MutexI64.new(0)\n\n  task_scope do |s|\n    i = 0\n    while i < 4\n      id = i\n      _ = s.spawn do\n        url = endpoint.get_or_init!(take \"https://api.example.com\".to_string)\n        permits.acquire!\n        defer { permits.release! }\n\n        thread.sleep_ms(10)\n        n = completed.add!(1)\n        puts \"worker=#{id} url=#{url} done=#{n}\"\n        0\n      end\n      i += 1\n    end\n  end\n\n  puts \"total_completed=#{completed.get} available_permits=#{permits.available}\"\nend"
    },
    {
      "name": "std.sync.channel",
      "domain": "sync",
      "sourceFile": "std/sync/channel.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Thread-safe bounded and unbounded MPMC channels plus a cache-aligned zero-heap SPSC ring buffer.",
      "summary": "Provides multi-producer, multi-consumer channels (`Channel[T]`, `ChannelI64`, `ChannelStr`) with backpressure and graceful close semantics for `task_scope` threads, plus the stack-allocated `SpscRingI64` ring buffer.",
      "why": "Passing work items, results, or log messages across threads by manually combining mutexes, condition variables, and queues easily introduces missed wakeups, deadlocks on shutdown, or unbounded memory growth under producer spikes.",
      "when": "Use `Channel[T].bounded(cap)` whenever producers should apply backpressure to consumers across `task_scope` threads, or `Channel[T].unbounded` for bursty fan-in queues. Choose `ChannelI64` / `ChannelStr` for C-runtime pthread queues with zero generic monomorphization overhead, or `SpscRingI64` for ultra-low-latency 256-slot single-producer/single-consumer pipelines.",
      "how": "Generic `Channel[T]` combines a `Mutex`, two `Condvar`s (`not_empty` and `not_full`), and a `Deque[T]` stored inside a shared 1-element heap slot so copies captured across `task_scope` threads share the same queue. `ChannelI64` and `ChannelStr` wrap native pthread queues in `dm_rt` with `impl Drop`. `SpscRingI64` is `#[repr(C, align(64))]` with cache-line padding between `head` and `tail` to prevent false sharing, backed by formally verified `spsc_next` and `spsc_len` index kernels.",
      "types": [
        "Channel",
        "ChannelI64",
        "ChannelStr",
        "SpscRingI64"
      ],
      "functions": [
        "spsc_next",
        "spsc_len",
        "select_first"
      ],
      "typeDocs": {
        "Channel": "Generic thread-safe MPMC channel (`Channel[T]`) supporting bounded backpressure, unbounded queuing, and clean `close!` draining.",
        "ChannelI64": "Native `dm_rt` pthread-backed MPMC channel specialized for `Int64` messages with deterministic `impl Drop`.",
        "ChannelStr": "Native `dm_rt` pthread-backed MPMC channel specialized for string messages (`StrView` in, owned `String` out) with `impl Drop`.",
        "SpscRingI64": "Cache-line aligned (`#[repr(C, align(64))]`) 256-slot stack-allocated SPSC ring buffer with zero heap allocations."
      },
      "fnDocs": {
        "spsc_next": "Formally verified ring index wrap-around kernel guaranteeing the next cursor always stays within `0...cap`.",
        "spsc_len": "Formally verified circular distance kernel computing occupied slots in `0...cap` without underflow.",
        "Channel#bounded": "Creates a bounded MPMC `Channel[T]` that blocks senders once `cap` items are queued until consumers drain slots.",
        "Channel#unbounded": "Creates an unbounded MPMC `Channel[T]` whose `send!` never blocks on capacity.",
        "Channel#send!": "Moves `v` into the channel, blocking if full and returning `Err(IoError)` if the channel has been closed.",
        "Channel#try_send!": "Attempts to enqueue `v` without blocking, returning `Err(IoError)` if full or closed.",
        "Channel#recv!": "Blocks until an item arrives and returns `Some(v)`, or `None` once closed and fully drained.",
        "Channel#try_recv!": "Non-blocking receive returning `Some(v)` if available, or `None` if currently empty.",
        "Channel#recv_timeout!": "Blocks up to `timeout_ms` milliseconds waiting for an item, returning `Some(v)` or `None` on timeout/close.",
        "select_first": "Polls two channels (`a`, `b`) up to `timeout_ms` and returns the first ready message with its channel index.",
        "Channel#close!": "Marks the channel closed and wakes all blocked senders and receivers so consumers drain remaining items cleanly.",
        "ChannelI64#bounded": "Creates a native pthread-backed bounded `Int64` channel with capacity `cap`.",
        "ChannelStr#send!": "Sends a `StrView` into the native string channel, copying it into the queue.",
        "SpscRingI64#push!": "Appends an `Int64` into the 256-slot ring buffer, returning `false` when full.",
        "SpscRingI64#pop!": "Removes and returns the oldest `Int64` from the ring buffer, or `None` when empty."
      },
      "examples": [
        {
          "title": "Bounded MPMC Worker Pool with Graceful Drain",
          "caption": "Fans jobs out across two consumer threads using `Channel[Int64].bounded(16)`, closes cleanly after producers finish, and aggregates results.",
          "code": "import std.sync.channel\n\ndef mpmc_pipeline -> Int64\n  jobs = Channel[Int64].bounded(16)\n\n  total = task_scope do |s|\n    prod = s.spawn do\n      i = 1\n      while i <= 50\n        _ = jobs.send!(take i)\n        i += 1\n      end\n      jobs.close!\n      0\n    end\n\n    c1 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    c2 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    _ = prod.join\n    c1.join + c2.join\n  end\n\n  puts \"sum_of_doubled_jobs=#{total}\"\n  total\nend"
        },
        {
          "title": "Zero-Heap Telemetry Batching with SpscRingI64",
          "caption": "Buffers fixed-size latency samples in a cache-aligned `SpscRingI64` ring without allocating on the heap.",
          "code": "import std.sync.channel\n\ndef flush_latency_batch\n  ring = SpscRingI64.new\n  samples = [120, 145, 98, 210, 134]\n  for us in samples\n    break if !ring.push!(us)\n  end\n\n  puts \"buffered=#{ring.size} capacity=#{ring.capacity}\"\n  total = 0\n  count = 0\n  while !ring.empty?\n    if v = ring.pop!\n      total += v\n      count += 1\n    end\n  end\n  puts \"avg_us=#{if count > 0 then total / count else 0 end}\"\nend"
        }
      ],
      "snippet": "import std.sync.channel\n\ndef mpmc_pipeline -> Int64\n  jobs = Channel[Int64].bounded(16)\n\n  total = task_scope do |s|\n    prod = s.spawn do\n      i = 1\n      while i <= 50\n        _ = jobs.send!(take i)\n        i += 1\n      end\n      jobs.close!\n      0\n    end\n\n    c1 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    c2 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    _ = prod.join\n    c1.join + c2.join\n  end\n\n  puts \"sum_of_doubled_jobs=#{total}\"\n  total\nend"
    },
    {
      "name": "std.sync.thread",
      "domain": "sync",
      "sourceFile": "std/sync/thread.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Zero-alloc OS thread sleep, cooperative yield, thread IDs, CPU count, and monotonic Deadline tracking.",
      "summary": "A `no_alloc` module offering OS thread execution controls (`sleep_ns`, `sleep_ms`, `yield_now!`, `current_id`, `available_parallelism`) and the monotonic `Deadline` budget helper.",
      "why": "Retry loops, backoff schedules, and bounded polling need monotonic deadlines that never jump backwards on NTP clock adjustments, plus portable sleep, scheduler yield, and core-count queries without pulling in heap allocations.",
      "when": "Import `std.sync.thread` to pace retry loops, size worker pools via `available_parallelism`, tag structured logs with `current_id`, or enforce end-to-end timeouts using `Deadline`. For spawning threads, use Demantoid's built-in structured `task_scope do |s|`; for high-level parallel array loops, use `std.sync.par`.",
      "how": "Declared `no_alloc`, the module delegates directly to `dm_rt` wrappers over POSIX `nanosleep`, `sched_yield`, `pthread_self`, `sysconf(_SC_NPROCESSORS_ONLN)`, and `CLOCK_MONOTONIC`. The `ms_to_ns_safe` and `remaining_ns` arithmetic kernels are formally verified to saturate safely without signed overflow or negative drift.",
      "types": [
        "Deadline"
      ],
      "functions": [
        "ms_to_ns_safe",
        "remaining_ns",
        "sleep_ns",
        "sleep_ms",
        "yield_now!",
        "current_id",
        "available_parallelism"
      ],
      "typeDocs": {
        "Deadline": "Monotonic timestamp budget (`deadline_ns: Int64`) tracking whether a timeout has expired and how much time remains."
      },
      "fnDocs": {
        "ms_to_ns_safe": "Formally verified conversion from milliseconds to nanoseconds that clamps negatives to zero and avoids 64-bit overflow.",
        "remaining_ns": "Formally verified calculation returning remaining nanoseconds until `deadline_ns`, clamped at zero once expired.",
        "sleep_ns": "Suspends the calling OS thread for at least `ns` nanoseconds (no-op if non-positive).",
        "sleep_ms": "Suspends the calling OS thread for at least `ms` milliseconds using overflow-safe conversion.",
        "yield_now!": "Hints to the OS scheduler to yield the current time slice to another runnable thread.",
        "current_id": "Returns a platform-unique `UInt64` identifier for the currently executing OS thread.",
        "available_parallelism": "Queries the number of logical CPU cores available to the process (always at least 1).",
        "Deadline#after_ns": "Constructs a `Deadline` expiring `ns` nanoseconds from the current monotonic clock.",
        "Deadline#after_ms": "Constructs a `Deadline` expiring `ms` milliseconds from now.",
        "Deadline#expired?": "Returns `true` once the monotonic clock reaches or passes the deadline.",
        "Deadline#remaining_ns": "Returns remaining nanoseconds before expiration, or `0` if already expired.",
        "Deadline#remaining_ms": "Returns remaining whole milliseconds before expiration, or `0` if already expired."
      },
      "examples": [
        {
          "title": "Bounded Retry Loop with Exponential Backoff & Deadline",
          "caption": "Retries an operation with capped backoff until it succeeds or a monotonic `Deadline` expires.",
          "code": "import std.sync.thread\n\ndef wait_for_service(budget_ms: Int64) -> Bool\n  dl = Deadline.after_ms(budget_ms)\n  delay = 5\n  attempts = 0\n\n  while !dl.expired?\n    attempts += 1\n    # Simulated readiness probe (succeeds on 4th attempt)\n    return true if attempts >= 4\n\n    rem = dl.remaining_ms\n    wait = if delay < rem then delay else rem end\n    thread.sleep_ms(wait) if wait > 0\n    delay = if delay * 2 <= 50 then delay * 2 else 50 end\n  end\n  false\nend\n\ndef demo_deadline\n  ready = wait_for_service(200)\n  puts \"tid=#{thread.current_id} ready=#{ready}\"\nend"
        },
        {
          "title": "Hardware-Aware Pool Sizing & Cooperative Yielding",
          "caption": "Queries `available_parallelism` to choose worker count and yields cleanly during short waits.",
          "code": "import std.sync.thread\n\ndef recommend_workers(max_cap: Int64) -> Int64\n  cores = thread.available_parallelism\n  if cores > max_cap then max_cap else cores end\nend\n\ndef demo_thread_info\n  workers = recommend_workers(8)\n  puts \"logical_cores=#{thread.available_parallelism} chosen_workers=#{workers}\"\n  thread.yield_now!\n  puts \"running_on_thread=#{thread.current_id}\"\nend"
        }
      ],
      "snippet": "import std.sync.thread\n\ndef wait_for_service(budget_ms: Int64) -> Bool\n  dl = Deadline.after_ms(budget_ms)\n  delay = 5\n  attempts = 0\n\n  while !dl.expired?\n    attempts += 1\n    # Simulated readiness probe (succeeds on 4th attempt)\n    return true if attempts >= 4\n\n    rem = dl.remaining_ms\n    wait = if delay < rem then delay else rem end\n    thread.sleep_ms(wait) if wait > 0\n    delay = if delay * 2 <= 50 then delay * 2 else 50 end\n  end\n  false\nend\n\ndef demo_deadline\n  ready = wait_for_service(200)\n  puts \"tid=#{thread.current_id} ready=#{ready}\"\nend"
    },
    {
      "name": "std.sync.par",
      "domain": "sync",
      "sourceFile": "std/sync/par.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Structured data-parallel array reductions, dot products, scaling, and verified range partitioning.",
      "summary": "Accelerates numeric array reductions (`sum_i64`, `sum_f64`, `dot_f64`, `min_i64`, `max_i64`) and in-place transforms (`scale_f64!`) across `task_scope` OS threads with automatic sequential fallback on small inputs.",
      "why": "Hand-writing thread fan-out, index splitting, and boundary guards for every data-parallel loop is verbose and prone to off-by-one bugs or thread-spawn overhead that slows down small arrays.",
      "when": "Import `std.sync.par` for large numeric arrays where multi-core throughput beats thread-launch overhead, or use `chunk_range` and `num_threads` to partition custom parallel loops cleanly. For single-core vectorization on smaller buffers, combine with `std.core.simd` or `std.math.linalg`; for GPU offload, use `std.gpu`.",
      "how": "Each parallel reduction checks the runtime parallel threshold (tunable via `--par-threshold <n>`), falling back to a tight sequential loop for small arrays and fanning out dynamically across `num_threads` OS threads in a structured `task_scope` for large slices. Three formally verified kernels (`chunk_bounds`, `clamp_threads`, `effective_chunks`) guarantee partition ranges stay strictly within `[0, total]` without empty or overlapping slices.",
      "types": [],
      "functions": [
        "chunk_bounds",
        "clamp_threads",
        "effective_chunks",
        "num_threads",
        "chunk_range",
        "sum_i64_with_threads",
        "sum_i64",
        "sum_f64_with_threads",
        "sum_f64",
        "dot_f64_with_threads",
        "dot_f64",
        "min_i64_with_threads",
        "min_i64",
        "max_i64_with_threads",
        "max_i64",
        "scale_f64_with_threads!",
        "scale_f64!",
        "try_map"
      ],
      "typeDocs": {},
      "fnDocs": {
        "chunk_bounds": "Formally verified total kernel clamping `start + chunk_size` within `[start, total]` without overflow.",
        "clamp_threads": "Formally verified kernel clamping requested thread counts to a safe positive bound.",
        "effective_chunks": "Formally verified kernel computing how many chunks to spawn given `total`, `max_threads`, and `min_chunk`.",
        "num_threads": "Returns the active worker thread count for parallel operations based on hardware parallelism.",
        "chunk_range": "Computes the half-open `[start, end)` index range assigned to chunk `idx` out of `num_chunks`.",
        "sum_i64": "Computes the sum of an `Array[Int64]` in parallel using default thread count and threshold.",
        "sum_i64_with_threads": "Computes the sum of an `Array[Int64]` using an explicit thread count `req_threads`.",
        "sum_f64": "Computes the sum of an `Array[Float64]` across parallel chunks.",
        "dot_f64": "Computes the parallel inner (dot) product of two `Array[Float64]` vectors.",
        "min_i64": "Finds the minimum element of an `Array[Int64]` in parallel, returning `None` for an empty array.",
        "max_i64": "Finds the maximum element of an `Array[Int64]` in parallel, returning `None` for an empty array.",
        "scale_f64!": "Multiplies every element of `mut arr` by `factor` in place across parallel workers.",
        "scale_f64_with_threads!": "Scales `mut arr` in place by `factor` using an explicit `req_threads` fan-out.",
        "try_map": "Maps a fallible function `Fn(T) -> Result[U, E]` across `Array[T]` in parallel, returning `Ok(Array[U])` or the first `Err(E)`."
      },
      "examples": [
        {
          "title": "Parallel Numeric Reductions & Vector Normalization",
          "caption": "Computes a parallel dot product and sum, scales a vector in place, and extracts min/max bounds.",
          "code": "import std.sync.par\n\ndef analyze_signals\n  weights = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]\n  readings = [10.0, 12.5, 9.0, 14.0, 11.5, 13.0, 15.0, 16.5]\n\n  weighted_sum = par.dot_f64(weights, readings)\n  par.scale_f64!(mut readings, 0.5)\n  half_total = par.sum_f64(readings)\n\n  latencies = [42, 18, 95, 31, 77, 12, 64]\n  lo = par.min_i64(latencies) ?? 0\n  hi = par.max_i64(latencies) ?? 0\n  puts \"dot=#{weighted_sum} scaled_sum=#{half_total} range=[#{lo}, #{hi}]\"\nend"
        },
        {
          "title": "Custom Data-Parallel Loop with Verified chunk_range",
          "caption": "Uses `par.num_threads` and `par.chunk_range` to split custom work cleanly across `task_scope` workers.",
          "code": "import std.sync.par\n\ndef count_above_threshold(data: Array[Int64], threshold: Int64) -> Int64\n  total = data.size.to_int\n  chunks = par.effective_chunks(total, par.num_threads, 1024)\n  (lo0, hi0) = par.chunk_range(total, chunks, 0)\n\n  # Process chunk 0 on current thread and remaining chunks in parallel\n  puts \"total=#{total} chunks=#{chunks} first_slice=#{lo0}...#{hi0}\"\n  matches = 0\n  i = lo0\n  while i < hi0\n    matches += 1 if data[i] > threshold\n    i += 1\n  end\n  matches\nend"
        }
      ],
      "snippet": "import std.sync.par\n\ndef analyze_signals\n  weights = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]\n  readings = [10.0, 12.5, 9.0, 14.0, 11.5, 13.0, 15.0, 16.5]\n\n  weighted_sum = par.dot_f64(weights, readings)\n  par.scale_f64!(mut readings, 0.5)\n  half_total = par.sum_f64(readings)\n\n  latencies = [42, 18, 95, 31, 77, 12, 64]\n  lo = par.min_i64(latencies) ?? 0\n  hi = par.max_i64(latencies) ?? 0\n  puts \"dot=#{weighted_sum} scaled_sum=#{half_total} range=[#{lo}, #{hi}]\"\nend"
    },
    {
      "name": "std.sync.reactor",
      "domain": "sync",
      "sourceFile": "std/sync/reactor.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Multi-fd POSIX poll(2) event loop, O(log N) TimerQueue, and cooperative atomic CancelToken.",
      "summary": "Combines a multi-descriptor POSIX `poll(2)` multiplexer (`PollSet`, `PollEvent`), an O(log N) min-heap `TimerQueue` with lazy-cancel compaction, and an RAII `CancelToken` for building responsive event loops.",
      "why": "Spawning one OS thread per idle socket or timer wastes kernel stacks and context switches, while naive linear timer arrays degrade to O(N) scans and leak cancelled timer entries over long uptimes.",
      "when": "Import `std.sync.reactor` when multiplexing multiple non-blocking pipes, sockets, and scheduled deadlines on a single event loop thread, or when coordinating graceful shutdown across worker threads via `CancelToken`. For standard HTTP servers, `std.net.http.HttpServer` already manages worker loops and `serve_until!`.",
      "how": "`PollSet` packs registered file descriptors and `POLL_IN`/`POLL_OUT` bitmasks into contiguous arrays passed to `dm_sys_poll_many` (`poll(2)`). `TimerQueue` orders `TimerEntry` items in a `BinaryHeap[TimerEntry]` paired with `cancelled` and `live_ids` `Set[Int64]` indexes that prune stale entries automatically to avoid unbounded growth. `CancelToken` wraps an `AtomicBool` with `impl Drop`, and three formally verified kernels (`clamp_timeout_ms`, `min_timeout_ms`, `effective_timeout_ms`) coalesce poll and timer timeouts safely.",
      "types": [
        "CancelToken",
        "PollEvent",
        "PollSet",
        "TimerEntry",
        "TimerQueue"
      ],
      "functions": [
        "clamp_timeout_ms",
        "min_timeout_ms",
        "effective_timeout_ms"
      ],
      "typeDocs": {
        "CancelToken": "Thread-safe cooperative cancellation flag backed by `AtomicBool` with RAII `impl Drop`.",
        "PollEvent": "Readiness notification returned by `PollSet#poll!` pairing a file descriptor (`fd`) with its `revents` bitmask.",
        "PollSet": "Multi-fd POSIX `poll(2)` interest set supporting dynamic registration, event mask modification, and timed waits.",
        "TimerEntry": "Ordered heap entry pairing a monotonic nanosecond deadline with a unique timer ID (`Comparable`).",
        "TimerQueue": "O(log N) min-heap timer scheduler supporting millisecond/nanosecond scheduling, O(1) cancellation, and automatic stale-entry pruning."
      },
      "fnDocs": {
        "clamp_timeout_ms": "Formally verified kernel clamping poll timeouts to valid non-negative or `-1` (infinite) bounds.",
        "min_timeout_ms": "Formally verified kernel returning the earlier of two timeouts while treating negative values as infinite.",
        "effective_timeout_ms": "Formally verified kernel combining an event-loop max sleep budget with `TimerQueue#next_deadline_ms`.",
        "PollSet#register!": "Adds file descriptor `fd` to the poll set with the requested `POLL_IN`/`POLL_OUT` event mask.",
        "PollSet#modify!": "Updates the monitored event mask for an already-registered `fd`, returning `true` if found.",
        "PollSet#deregister!": "Removes `fd` from the poll set, returning `true` if it was present.",
        "PollSet#poll!": "Blocks in `poll(2)` for up to `timeout_ms` milliseconds and returns all ready `PollEvent`s.",
        "PollEvent#readable?": "Returns `true` if `POLL_IN` is set in `revents`, indicating data can be read without blocking.",
        "PollEvent#writable?": "Returns `true` if `POLL_OUT` is set in `revents`.",
        "PollEvent#hangup?": "Returns `true` if the peer closed the connection or pipe write end (`POLL_HUP`).",
        "TimerQueue#schedule_after_ms!": "Schedules a timer firing `delay_ms` milliseconds from now and returns its unique timer ID.",
        "TimerQueue#cancel!": "Cancels a pending timer by ID in O(1) amortized time, returning `true` if it was still active.",
        "TimerQueue#next_deadline_ms": "Returns milliseconds until the soonest active timer expires, or `-1` when no timers are scheduled.",
        "TimerQueue#pop_expired!": "Pops and returns the IDs of all timers whose deadlines have passed.",
        "CancelToken#cancel!": "Signals cooperative cancellation visible immediately to all threads sharing this token.",
        "CancelToken#cancelled?": "Checks whether `cancel!` has been triggered on this token."
      },
      "examples": [
        {
          "title": "Single-Thread Pipe Multiplexer with Coalesced TimerQueue",
          "caption": "Polls a POSIX `Pipe` alongside a `TimerQueue` using `effective_timeout_ms` so I/O readiness wakes the loop immediately while timers stay accurate.",
          "code": "import std.sync.reactor\nimport std.os.sys\nimport std.error\n\ndef reactor_tick_demo -> Result[Int64, IoError]\n  p = try Pipe.create\n  pset = PollSet.new\n  pset.register!(p.read_fd, reactor.POLL_IN)\n\n  timers = TimerQueue.new\n  heartbeat_id = timers.schedule_after_ms!(50)\n  try p.write_str!(\"ping\")\n\n  wait_ms = reactor.effective_timeout_ms(200, timers.next_deadline_ms)\n  events = try pset.poll!(wait_ms)\n\n  ready_fds = 0\n  for ev in events\n    if ev.readable?\n      ready_fds += 1\n      puts \"fd=#{ev.fd} readable=true hup=#{ev.hangup?}\"\n    end\n  end\n\n  _ = timers.cancel!(heartbeat_id)\n  _ = pset.deregister!(p.read_fd)\n  Ok(ready_fds)\nend"
        },
        {
          "title": "Cooperative Worker Shutdown with CancelToken",
          "caption": "Shares a `CancelToken` across a `task_scope` worker and the coordinator so the worker exits cleanly on signal.",
          "code": "import std.sync.reactor\nimport std.sync.thread\n\ndef cooperative_shutdown_demo\n  token = CancelToken.new\n\n  ticks = task_scope do |s|\n    worker = s.spawn do\n      n = 0\n      while !token.cancelled?\n        thread.sleep_ms(5)\n        n += 1\n      end\n      n\n    end\n\n    thread.sleep_ms(30)\n    token.cancel!\n    worker.join\n  end\n\n  puts \"worker_ticks_before_cancel=#{ticks} cancelled=#{token.cancelled?}\"\nend"
        }
      ],
      "snippet": "import std.sync.reactor\nimport std.os.sys\nimport std.error\n\ndef reactor_tick_demo -> Result[Int64, IoError]\n  p = try Pipe.create\n  pset = PollSet.new\n  pset.register!(p.read_fd, reactor.POLL_IN)\n\n  timers = TimerQueue.new\n  heartbeat_id = timers.schedule_after_ms!(50)\n  try p.write_str!(\"ping\")\n\n  wait_ms = reactor.effective_timeout_ms(200, timers.next_deadline_ms)\n  events = try pset.poll!(wait_ms)\n\n  ready_fds = 0\n  for ev in events\n    if ev.readable?\n      ready_fds += 1\n      puts \"fd=#{ev.fd} readable=true hup=#{ev.hangup?}\"\n    end\n  end\n\n  _ = timers.cancel!(heartbeat_id)\n  _ = pset.deregister!(p.read_fd)\n  Ok(ready_fds)\nend"
    },
    {
      "name": "std.crypto",
      "domain": "crypto",
      "sourceFile": "std/crypto.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Production crypto: SHA-256/384/512/SHA-3, BLAKE2s, HMAC, HKDF, PBKDF2, ChaCha20-Poly1305, AES-128/256-GCM, X25519, Ed25519, P-256, RSA-PSS.",
      "summary": "Pure-Demantoid modern cryptography hardened with `dm_rt` constant-time comparisons (`ct_eq?`), volatile memory scrubbing (`zeroize!`), runtime `dispatch cpu` hardware acceleration, SHA-256/384/512/SHA-3, AES-128/256-GCM, ChaCha20-Poly1305, X25519, Ed25519, ECDSA/ECDH P-256, and RSA PKCS#1 v1.5 / RSA-PSS.",
      "why": "Applications routinely need content hashing, password/key derivation, authenticated encryption, key exchange, and digital signatures without exposing timing side channels, compiler-elided secret wipes, or fragile OpenSSL C boilerplate.",
      "when": "Import `std.crypto` for application-level hashing (`sha256`, `blake2s`, `sha3_256`), webhook/token MACs (`hmac_sha256`), key derivation (`hkdf_sha256`, `pbkdf2_sha256`), AEAD encryption (`aes256_gcm_*`, `chacha20_poly1305_*`), X25519 ECDH, and Ed25519 signatures. Use `std.crypto.rand` to generate keys/nonces and `std.net.tls` for transport-layer TLS connections.",
      "how": "All algorithms are written in pure Demantoid with runtime `dispatch cpu` acceleration for SHA-NI, AES-NI / ARMv8-AES, and PCLMULQDQ / PMULL GHASH, automatically falling back to constant-time algebraic S-Box and GHASH implementations on CPUs without those extensions. `ct_eq?` and `zeroize!` call hardened `dm_rt` primitives that prevent timing leaks and dead-store elimination; four padding/block kernels (`sha256_padded_len`, `sha512_padded_len`, `pad16_len`, `hkdf_blocks`) are formally verified.",
      "types": [
        "Sha256Hasher",
        "Sha384Hasher",
        "Sha512Hasher",
        "Sha1Hasher",
        "Blake2sHasher",
        "Sha3_256Hasher",
        "AeadCiphertext"
      ],
      "functions": [
        "sha256_padded_len",
        "sha512_padded_len",
        "pad16_len",
        "hkdf_blocks",
        "ct_eq?",
        "zeroize!",
        "zeroize_fixed32!",
        "zeroize_fixed64!",
        "ct_eq_fixed16?",
        "ct_eq_fixed32?",
        "fnv1a_64",
        "fnv1a_32",
        "djb2_64",
        "bytes_to_hex",
        "fixed16_to_hex",
        "fixed20_to_hex",
        "fixed32_to_hex",
        "fixed64_to_hex",
        "sha256",
        "sha256_hex",
        "sha512",
        "sha512_hex",
        "sha1",
        "sha1_hex",
        "blake2s",
        "blake2s_hex",
        "sha3_256",
        "sha3_256_hex",
        "hmac_sha256",
        "hmac_sha256_hex",
        "hmac_sha512",
        "hmac_sha512_hex",
        "hkdf_sha256_extract",
        "try_hkdf_sha256_expand",
        "hkdf_sha256_expand",
        "try_hkdf_sha256",
        "hkdf_sha256",
        "hkdf_sha256_hex",
        "try_pbkdf2_sha256",
        "pbkdf2_sha256",
        "pbkdf2_sha256_hex",
        "chacha20_block",
        "chacha20_xor",
        "poly1305_mac",
        "chacha20_poly1305_encrypt",
        "chacha20_poly1305_decrypt",
        "aes256_gcm_encrypt",
        "aes256_gcm_decrypt",
        "x25519",
        "try_x25519",
        "x25519_valid_shared?",
        "x25519_public_key",
        "ed25519_public_key",
        "ed25519_sign",
        "ed25519_verify",
        "sha384",
        "sha384_hex",
        "hmac_sha384",
        "hmac_sha384_hex",
        "hkdf_sha384_extract",
        "hkdf_sha384_expand",
        "hkdf_sha384",
        "aes128_gcm_encrypt",
        "aes128_gcm_decrypt",
        "p256_public_key",
        "p256_ecdh",
        "p256_sign",
        "p256_verify",
        "rsa_pkcs1_v15_sign_sha256",
        "rsa_pkcs1_v15_verify_sha256",
        "rsa_pkcs1_v15_verify_sha384",
        "rsa_pss_sign_sha256",
        "rsa_pss_verify_sha256",
        "rsa_pss_verify_sha384"
      ],
      "typeDocs": {
        "Sha256Hasher": "Incremental streaming FIPS 180-4 SHA-256 hasher producing a 32-byte digest or lowercase hex string.",
        "Sha512Hasher": "Incremental streaming FIPS 180-4 SHA-512 hasher producing a 64-byte digest or hex string.",
        "Sha1Hasher": "Incremental streaming SHA-1 hasher retained for legacy compatibility (RFC 6455 WebSocket handshakes and UUIDv5).",
        "Blake2sHasher": "Incremental streaming RFC 7693 BLAKE2s-256 hasher offering high speed on 32- and 64-bit CPUs.",
        "Sha3_256Hasher": "Incremental streaming FIPS 202 SHA3-256 (Keccak-f[1600]) sponge hasher producing a 32-byte digest.",
        "AeadCiphertext": "Authenticated encryption output struct pairing `ciphertext: Array[UInt8]` with its 16-byte authentication `tag`.",
        "Sha384Hasher": "Incremental streaming FIPS 180-4 SHA-384 hasher producing a 48-byte digest or lowercase hex string."
      },
      "fnDocs": {
        "ct_eq?": "Constant-time byte-slice comparison preventing timing side channels when verifying MACs, tokens, or digests.",
        "zeroize!": "Overwrites every byte of `mut buf` with zeros via a volatile `dm_rt` scrub that the optimizer cannot eliminate.",
        "zeroize_fixed32!": "Volatiles-scrubs a 32-byte stack key or seed (`FixedArray[UInt8, 32]`) to all zeros.",
        "sha256_hex": "Computes the one-shot FIPS 180-4 SHA-256 digest of `data` as a 64-character lowercase hex string.",
        "sha3_256_hex": "Computes the one-shot FIPS 202 SHA3-256 digest of `data` as lowercase hex.",
        "blake2s_hex": "Computes the one-shot RFC 7693 BLAKE2s-256 digest of `data` as lowercase hex.",
        "hmac_sha256": "Computes an RFC 2104 HMAC-SHA256 32-byte authentication tag for `msg` under `key`.",
        "hkdf_sha256": "Runs RFC 5869 HKDF-Extract + HKDF-Expand with SHA-256 to derive `out_len` key bytes.",
        "try_pbkdf2_sha256": "Derives a `dk_len`-byte key from `password` and `salt` via PBKDF2-HMAC-SHA256, returning `CryptoError` on invalid parameters.",
        "chacha20_poly1305_encrypt": "Encrypts `plaintext` and authenticates `aad` using RFC 8439 ChaCha20-Poly1305 with a 32-byte key and 12-byte nonce.",
        "chacha20_poly1305_decrypt": "Verifies the 16-byte Poly1305 tag in constant time and decrypts ciphertext, returning `CryptoError` on tamper.",
        "aes256_gcm_encrypt": "Encrypts and authenticates data using NIST SP 800-38D AES-256-GCM (hardware AES-NI/PCLMULQDQ accelerated when available).",
        "aes256_gcm_decrypt": "Verifies the 16-byte GHASH tag in constant time and decrypts AES-256-GCM ciphertext, rejecting forged tags or AAD.",
        "x25519_public_key": "Derives the 32-byte Curve25519 public key from a 32-byte secret scalar per RFC 7748.",
        "try_x25519": "Computes the 32-byte X25519 shared secret and rejects all-zero low-order points with `CryptoError`.",
        "ed25519_sign": "Produces a deterministic 64-byte RFC 8032 Ed25519 signature over `msg` from a 32-byte private seed.",
        "ed25519_verify": "Verifies a 64-byte Ed25519 signature against `pub_key` and `msg`, returning `true` only if cryptographically valid.",
        "sha384_hex": "Computes the one-shot FIPS 180-4 SHA-384 digest of `data` as a 96-character lowercase hex string.",
        "hmac_sha384": "Computes an RFC 2104 HMAC-SHA384 48-byte authentication tag for `msg` under `key`.",
        "hkdf_sha384": "Runs RFC 5869 HKDF-Extract + HKDF-Expand with SHA-384 (used by `TLS_AES_256_GCM_SHA384`).",
        "aes128_gcm_encrypt": "Encrypts and authenticates data using NIST SP 800-38D AES-128-GCM with a 16-byte key and 12-byte nonce.",
        "aes128_gcm_decrypt": "Verifies the 16-byte GHASH tag in constant time and decrypts AES-128-GCM ciphertext.",
        "p256_public_key": "Derives the 65-byte uncompressed NIST P-256 (`secp256r1`) public key from a 32-byte private scalar.",
        "p256_ecdh": "Computes the 32-byte ECDH shared secret on NIST P-256 (`secp256r1`).",
        "p256_sign": "Signs `msg` with ECDSA P-256 / SHA-256 (RFC 6979 deterministic nonce), returning a 64-byte `(r || s)` signature.",
        "p256_verify": "Verifies a 64-byte ECDSA P-256 / SHA-256 signature against `pub_key` and `msg`.",
        "rsa_pkcs1_v15_sign_sha256": "Produces an RSASSA-PKCS1-v1_5 SHA-256 signature using big-endian RSA modulus `n` and private exponent `d`.",
        "rsa_pkcs1_v15_verify_sha256": "Verifies an RSASSA-PKCS1-v1_5 SHA-256 signature against big-endian `(n, e)`.",
        "rsa_pss_sign_sha256": "Produces an RSASSA-PSS (RFC 8017) SHA-256 signature with caller-supplied salt.",
        "rsa_pss_verify_sha256": "Verifies an RSASSA-PSS (RFC 8017) SHA-256 signature against big-endian `(n, e)`."
      },
      "examples": [
        {
          "title": "X25519 Key Exchange + HKDF + AES-256-GCM Authenticated Envelope",
          "caption": "Performs ephemeral Diffie-Hellman, derives a 256-bit session key via HKDF-SHA256, encrypts with AAD, and scrubs secret material with `zeroize_fixed32!`.",
          "code": "import std.crypto\nimport std.crypto.rand\nimport std.error\n\ndef random_key32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef random_nonce12 -> FixedArray[UInt8, 12]\n  raw = rand.csprng_bytes(12)\n  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 12\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef sealed_envelope_demo -> Result[Bool, CryptoError]\n  mut alice_priv = random_key32\n  mut bob_priv = random_key32\n  defer {\n    crypto.zeroize_fixed32!(mut alice_priv)\n    crypto.zeroize_fixed32!(mut bob_priv)\n  }\n\n  shared = try crypto.try_x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  dk = try crypto.try_hkdf_sha256(\"app-salt\".as_bytes, crypto.fixed32_to_hex(shared).as_bytes, \"session-v1\".as_bytes, 32)\n  sess_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    sess_key[i] = dk[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut sess_key) }\n\n  nonce = random_nonce12\n  aad = \"tenant:42\"\n  pt = \"confidential invoice payload\"\n  sealed = crypto.aes256_gcm_encrypt(sess_key, nonce, aad.as_bytes, pt.as_bytes)\n  opened = try crypto.aes256_gcm_decrypt(sess_key, nonce, aad.as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  Ok(crypto.ct_eq?(opened.as_bytes, pt.as_bytes))\nend"
        },
        {
          "title": "Ed25519 Artifact Signing & Streaming SHA-256 Verification",
          "caption": "Computes a streaming SHA-256 digest over chunks, signs the digest with Ed25519, and verifies authenticity.",
          "code": "import std.crypto\nimport std.crypto.rand\n\ndef sign_and_verify_release -> Bool\n  raw_seed = rand.csprng_bytes(32)\n  seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw_seed[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut seed) }\n\n  hasher = Sha256Hasher.new\n  hasher.update_str!(\"release-v1.0.0\\n\")\n  hasher.update_str!(\"binary-manifest-chunk\")\n  digest_hex = hasher.finalize_hex\n\n  pub_key = crypto.ed25519_public_key(seed)\n  sig = crypto.ed25519_sign(seed, digest_hex.as_bytes)\n\n  valid = crypto.ed25519_verify(pub_key, digest_hex.as_bytes, sig)\n  rejected = !crypto.ed25519_verify(pub_key, \"tampered\".as_bytes, sig)\n  puts \"sha256=#{digest_hex} valid=#{valid} tamper_rejected=#{rejected}\"\n  valid && rejected\nend"
        },
        {
          "title": "NIST P-256 ECDH + ECDSA Signing & AES-128-GCM AEAD",
          "caption": "Performs P-256 key agreement, signs a payload with deterministic ECDSA P-256, and seals it with AES-128-GCM.",
          "code": "import std.crypto\nimport std.error\n\ndef p256_and_aes128_demo -> Result[Unit, CryptoError]\n  mut alice: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  mut bob: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  alice[31] = 11_u8\n  bob[31] = 29_u8\n  alice_pub = try crypto.p256_public_key(alice)\n  bob_pub = try crypto.p256_public_key(bob)\n  sh_a = try crypto.p256_ecdh(alice, bob_pub.as_bytes)\n  sh_b = try crypto.p256_ecdh(bob, alice_pub.as_bytes)\n  assert crypto.ct_eq_fixed32?(sh_a, sh_b)\n\n  msg = \"signed-p256-payload\".as_bytes\n  sig = try crypto.p256_sign(alice, msg)\n  assert crypto.p256_verify(alice_pub.as_bytes, msg, sig.as_bytes)\n\n  mut k128: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 16\n    k128[i] = sh_a[i]\n    i += 1\n  end\n  nonce: FixedArray[UInt8, 12] = FixedArray.filled(3_u8)\n  sealed = crypto.aes128_gcm_encrypt(k128, nonce, \"v1\".as_bytes, msg)\n  opened = try crypto.aes128_gcm_decrypt(k128, nonce, \"v1\".as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  assert opened.size == msg.size.to_u64\n  crypto.zeroize_fixed32!(mut alice)\n  crypto.zeroize_fixed32!(mut bob)\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.crypto\nimport std.crypto.rand\nimport std.error\n\ndef random_key32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef random_nonce12 -> FixedArray[UInt8, 12]\n  raw = rand.csprng_bytes(12)\n  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 12\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef sealed_envelope_demo -> Result[Bool, CryptoError]\n  mut alice_priv = random_key32\n  mut bob_priv = random_key32\n  defer {\n    crypto.zeroize_fixed32!(mut alice_priv)\n    crypto.zeroize_fixed32!(mut bob_priv)\n  }\n\n  shared = try crypto.try_x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  dk = try crypto.try_hkdf_sha256(\"app-salt\".as_bytes, crypto.fixed32_to_hex(shared).as_bytes, \"session-v1\".as_bytes, 32)\n  sess_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    sess_key[i] = dk[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut sess_key) }\n\n  nonce = random_nonce12\n  aad = \"tenant:42\"\n  pt = \"confidential invoice payload\"\n  sealed = crypto.aes256_gcm_encrypt(sess_key, nonce, aad.as_bytes, pt.as_bytes)\n  opened = try crypto.aes256_gcm_decrypt(sess_key, nonce, aad.as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  Ok(crypto.ct_eq?(opened.as_bytes, pt.as_bytes))\nend"
    },
    {
      "name": "std.crypto.tls",
      "domain": "crypto",
      "sourceFile": "std/crypto/tls.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "100% pure-Demantoid native TLS 1.3 (RFC 8446) client and server streams with zero OpenSSL dependency.",
      "summary": "Pure-Demantoid RFC 8446 TLS 1.3 implementation supporting `TLS_AES_128_GCM_SHA256`, `TLS_AES_256_GCM_SHA384`, and `TLS_CHACHA20_POLY1305_SHA256`, X25519 and secp256r1 (P-256) key exchange, Ed25519 / ECDSA P-256 / RSA-PSS / RSA-PKCS#1 v1.5 certificate verification, verified framing contracts (`tls13_record_ciphertext_len`, `tls13_hkdf_label_len`), and RAII `NativeTlsStream` implementing `Reader`, `Writer`, and `Drop`.",
      "why": "Linking OpenSSL or BoringSSL complicates static cross-compilation, bloats binary size, and introduces a large C TCB. `std.crypto.tls` provides an auditable, memory-safe, zero-C-dependency TLS 1.3 stack built directly on `std.crypto` and `std.crypto.x509`.",
      "when": "Import `std.crypto.tls` when you want pure-Demantoid TLS 1.3 client/server transport with zero external C libraries (static binaries, embedded/edge services, self-signed Ed25519 microservices). Use `std.net.tls` when you specifically need legacy TLS 1.2 interoperability via OpenSSL.",
      "how": "Implements the full RFC 8446 key schedule (`tls13_hkdf_extract`, `tls13_hkdf_expand_label`, `tls13_derive_secret`, `tls13_derive_traffic_keys`, `tls13_compute_finished`) and encrypted record framing over `TcpStream`. `NativeTlsClientConfig` verifies X.509 certificate chains and hostnames via `std.crypto.x509`; `NativeTlsServerConfig.self_signed_ed25519` can mint ephemeral Ed25519 identities on the fly. Both record ciphertext sizing and HKDF label length bounds are formally proved with `dm verify`.",
      "types": [
        "Tls13TrafficKeys",
        "NativeTlsClientConfig",
        "NativeTlsServerConfig",
        "NativeTlsStream"
      ],
      "functions": [
        "tls13_record_ciphertext_len",
        "tls13_hkdf_label_len",
        "tls13_hash",
        "tls13_hmac",
        "tls13_hkdf_extract",
        "tls13_hkdf_expand_label",
        "tls13_derive_secret",
        "tls13_derive_secret_from_hash",
        "tls13_derive_traffic_keys",
        "tls13_compute_finished"
      ],
      "typeDocs": {
        "Tls13TrafficKeys": "Derived TLS 1.3 AEAD `key` and 12-byte `iv` pair for a negotiated cipher suite.",
        "NativeTlsClientConfig": "TLS 1.3 client configuration with SNI hostname, CA trust roots (`with_ca_pem!`, `with_ca_file!`), and ALPN (`with_alpn!`).",
        "NativeTlsServerConfig": "TLS 1.3 server identity loaded from PEM memory/files (`from_pem_memory`, `from_pem_files`) or generated via `self_signed_ed25519`.",
        "NativeTlsStream": "RAII TLS 1.3 connection (`connect`, `connect_stream`, `accept`) implementing `Reader`, `Writer`, and `Drop`."
      },
      "fnDocs": {
        "tls13_record_ciphertext_len": "Formally verified total kernel proving exact TLS 1.3 record ciphertext length (`plaintext_len + 17`) stays within RFC 8446 limits.",
        "tls13_hkdf_label_len": "Formally verified total kernel computing the exact byte length of an RFC 8446 `HkdfLabel` structure.",
        "tls13_hash": "Computes transcript hash using SHA-256 or SHA-384 according to the cipher suite.",
        "tls13_hmac": "Computes HMAC-SHA256 or HMAC-SHA384 for TLS 1.3 key schedule steps.",
        "tls13_hkdf_extract": "Runs RFC 8446 `HKDF-Extract(salt, IKM)` using SHA-256 or SHA-384.",
        "tls13_hkdf_expand_label": "Runs RFC 8446 `HKDF-Expand-Label(Secret, Label, Context, Length)` with the `tls13 ` prefix.",
        "tls13_derive_secret": "Derives a TLS 1.3 secret from `secret`, `label`, and raw handshake `transcript`.",
        "tls13_derive_secret_from_hash": "Derives a TLS 1.3 secret from a precomputed transcript hash.",
        "tls13_derive_traffic_keys": "Derives `Tls13TrafficKeys` (`key` + `iv`) from a traffic secret for the negotiated cipher suite.",
        "tls13_compute_finished": "Computes the RFC 8446 `Finished` verify_data MAC over the handshake transcript.",
        "NativeTlsClientConfig#default": "Creates a secure-by-default TLS 1.3 client config verifying certificates for `sni`.",
        "NativeTlsClientConfig#with_ca_pem!": "Adds one or more PEM-encoded CA certificates to the client's trust store.",
        "NativeTlsServerConfig#self_signed_ed25519": "Generates an in-memory self-signed Ed25519 X.509 certificate and private key for `common_name`.",
        "NativeTlsStream#connect": "Opens a TCP connection and completes a pure-Demantoid TLS 1.3 client handshake.",
        "NativeTlsStream#accept": "Completes a pure-Demantoid TLS 1.3 server handshake over an accepted `TcpStream`."
      },
      "examples": [
        {
          "title": "Pure-Demantoid TLS 1.3 Loopback Server & Client (Zero OpenSSL)",
          "caption": "Generates an in-memory Ed25519 server certificate, performs a full TLS 1.3 handshake over `TcpListener`/`TcpStream`, and exchanges encrypted payloads with zero C dependencies.",
          "code": "import std.net\nimport std.crypto.tls\nimport std.error\n\ndef native_tls13_echo -> Result[String, TlsError]\n  srv_cfg = try NativeTlsServerConfig.self_signed_ed25519(\"localhost\")\n  listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(TlsError.handshake(\"bind failed\"))\n  port = listener.local_port or return Err(TlsError.handshake(\"port failed\"))\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((tcp, _peer)) = listener.accept!\n        if Ok(mut tls_srv) = NativeTlsStream.accept(take tcp, srv_cfg)\n          if Ok(msg) = tls_srv.read_all_str!\n            _ = tls_srv.write_all_str!(\"tls13-echo: #{msg}\")\n          end\n          tls_srv.close!\n        end\n      end\n      0\n    end\n\n    mut cli_cfg = NativeTlsClientConfig.default(\"localhost\")\n    cli_cfg.with_ca_pem!(srv_cfg.cert_pem)\n    mut cli = try NativeTlsStream.connect(\"127.0.0.1\", port, cli_cfg)\n    _ = cli.write_all_str!(\"hello native tls 1.3\")\n    got = cli.read_all_str! or return Err(TlsError.handshake(\"read failed\"))\n    cli.close!\n    _ = srv.join\n    got\n  end\n  Ok(reply)\nend"
        }
      ],
      "snippet": "import std.net\nimport std.crypto.tls\nimport std.error\n\ndef native_tls13_echo -> Result[String, TlsError]\n  srv_cfg = try NativeTlsServerConfig.self_signed_ed25519(\"localhost\")\n  listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(TlsError.handshake(\"bind failed\"))\n  port = listener.local_port or return Err(TlsError.handshake(\"port failed\"))\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((tcp, _peer)) = listener.accept!\n        if Ok(mut tls_srv) = NativeTlsStream.accept(take tcp, srv_cfg)\n          if Ok(msg) = tls_srv.read_all_str!\n            _ = tls_srv.write_all_str!(\"tls13-echo: #{msg}\")\n          end\n          tls_srv.close!\n        end\n      end\n      0\n    end\n\n    mut cli_cfg = NativeTlsClientConfig.default(\"localhost\")\n    cli_cfg.with_ca_pem!(srv_cfg.cert_pem)\n    mut cli = try NativeTlsStream.connect(\"127.0.0.1\", port, cli_cfg)\n    _ = cli.write_all_str!(\"hello native tls 1.3\")\n    got = cli.read_all_str! or return Err(TlsError.handshake(\"read failed\"))\n    cli.close!\n    _ = srv.join\n    got\n  end\n  Ok(reply)\nend"
    },
    {
      "name": "std.crypto.x509",
      "domain": "crypto",
      "sourceFile": "std/crypto/x509.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Pure-Demantoid ASN.1 DER, PEM, X.509 v3 certificate parsing, chain/hostname verification, and Ed25519 cert generation.",
      "summary": "Zero-C-dependency PKI foundation implementing strict ASN.1 DER TLV encoding/decoding (with formally verified `der_length_octets` and `der_tlv_total_len` kernels), PEM armor codecs, X.509 v3 certificate and PKCS#8/SEC1/PKCS#1 private key parsing, SAN/CN hostname matching (`dns_pattern_matches?`, `matches_hostname?`), chain verification (`verify_cert_chain`), and self-signed Ed25519 certificate generation.",
      "why": "ASN.1 DER parsers in C have a long history of length-overflow and out-of-bounds CVEs. `std.crypto.x509` parses certificates, keys, and ECDSA DER signatures in bounds-checked Demantoid with formally verified TLV length math.",
      "when": "Import `std.crypto.x509` to inspect PEM/DER X.509 certificates, verify certificate chains and wildcard DNS SANs, parse PKCS#8/EC/RSA private keys, encode/decode ECDSA DER signatures, or mint self-signed Ed25519 certificates for mTLS and testing.",
      "how": "Parses DER TLV elements strictly (`der_read`, `der_read_children`) with overflow-checked bounds proved by `der_length_octets` and `der_tlv_total_len`. Dispatches signature verification (`verify_issued_by?`) across Ed25519, ECDSA P-256, RSA PKCS#1 v1.5, and RSA-PSS using pure-Demantoid `std.crypto` primitives.",
      "types": [
        "DerElem",
        "PemBlock",
        "X509SigAlg",
        "X509PublicKey",
        "X509PrivateKey",
        "X509Cert"
      ],
      "functions": [
        "der_length_octets",
        "der_tlv_total_len",
        "der_read",
        "der_slice",
        "der_value_bytes",
        "der_raw_bytes",
        "der_read_children",
        "der_encode_tlv",
        "der_encode_integer",
        "der_encode_ecdsa_sig",
        "der_decode_ecdsa_sig",
        "pem_decode_all",
        "pem_decode_first",
        "pem_encode",
        "parse_cert_der",
        "parse_certs_pem",
        "parse_private_key_der",
        "parse_private_key_pem",
        "dns_pattern_matches?",
        "verify_cert_chain",
        "generate_self_signed_ed25519_der",
        "encode_ed25519_pkcs8_pem"
      ],
      "typeDocs": {
        "DerElem": "Parsed ASN.1 DER TLV header (`tag`, `start`, `value_start`, `value_len`, `next_off`).",
        "PemBlock": "Decoded PEM armor block pairing `label: String` (e.g. `\"CERTIFICATE\"`) with raw DER `bytes`.",
        "X509SigAlg": "Certificate signature algorithm enum (`Ed25519`, `EcdsaSha256`, `RsaSha256`, `RsaSha384`, `RsaPssSha256`, `RsaPssSha384`, `Unknown`).",
        "X509PublicKey": "Parsed SubjectPublicKeyInfo sum type (`Ed25519`, `EcP256`, `Rsa(n, e)`, `Unknown`).",
        "X509PrivateKey": "Parsed PKCS#8/SEC1/PKCS#1 private key sum type (`Ed25519`, `EcP256`, `Rsa(n, e, d)`).",
        "X509Cert": "Parsed X.509 v3 certificate exposing `subject_cn`, `issuer_cn`, `san_dns`, `is_ca`, `sig_alg`, `pub_key`, `matches_hostname?`, and `verify_issued_by?`."
      },
      "fnDocs": {
        "der_length_octets": "Formally verified total kernel returning the exact DER length-field byte count (`1..=5`) for `content_len`.",
        "der_tlv_total_len": "Formally verified total kernel proving exact total DER TLV byte length (`1 + len_octets + content_len`).",
        "der_read": "Reads one strict ASN.1 DER TLV element at `off`, rejecting truncated or indefinite lengths.",
        "der_encode_tlv": "Encodes a DER tag, definite length, and content payload into a byte array.",
        "der_encode_ecdsa_sig": "Encodes a 64-byte `(r || s)` ECDSA P-256 signature as an ASN.1 DER `SEQUENCE { INTEGER r, INTEGER s }`.",
        "der_decode_ecdsa_sig": "Decodes an ASN.1 DER ECDSA signature into a fixed 64-byte `(r || s)` buffer.",
        "pem_decode_all": "Decodes all PEM-armored blocks in `pem_text` into `Array[PemBlock]`.",
        "pem_encode": "Encodes raw DER bytes into 64-column Base64 PEM armor with `label`.",
        "parse_cert_der": "Parses a DER-encoded X.509 v3 certificate into `X509Cert`.",
        "parse_certs_pem": "Parses a PEM bundle of one or more X.509 certificates.",
        "parse_private_key_pem": "Parses a PKCS#8, SEC1 EC, or PKCS#1 RSA private key from PEM.",
        "dns_pattern_matches?": "Matches a certificate SAN/CN DNS pattern (including single-label `*` wildcards) against `host`.",
        "verify_cert_chain": "Verifies a leaf-to-root X.509 certificate chain against `roots` and checks hostname match for `host`.",
        "generate_self_signed_ed25519_der": "Mints a valid DER-encoded self-signed X.509 v3 certificate with SAN for `common_name` from a 32-byte Ed25519 seed.",
        "encode_ed25519_pkcs8_pem": "Encodes a 32-byte Ed25519 seed as a PKCS#8 `PRIVATE KEY` PEM string.",
        "X509Cert#matches_hostname?": "Returns `true` if `host` matches any DNS SAN entry (or CN fallback) in the certificate.",
        "X509Cert#verify_issued_by?": "Cryptographically verifies this certificate's TBS signature using `issuer`'s public key."
      },
      "examples": [
        {
          "title": "Minting, Parsing & Verifying a Self-Signed Ed25519 X.509 v3 Certificate",
          "caption": "Generates a DER + PEM X.509 v3 certificate from a 32-byte seed, parses it back, and verifies both its signature chain and hostname match.",
          "code": "import std.crypto.x509\nimport std.crypto.rand\nimport std.error\n\ndef demo_x509_roundtrip -> Result[Unit, CryptoError]\n  raw = rand.csprng_bytes(32)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw[i]\n    i += 1\n  end\n\n  der = x509.generate_self_signed_ed25519_der(seed, \"api.internal.local\")\n  pem = x509.pem_encode(\"CERTIFICATE\", der.as_bytes)\n  certs = try x509.parse_certs_pem(pem)\n  try x509.verify_cert_chain(certs, certs, \"api.internal.local\")\n  assert certs[0].matches_hostname?(\"api.internal.local\")\n  assert !certs[0].matches_hostname?(\"evil.example.com\")\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.crypto.x509\nimport std.crypto.rand\nimport std.error\n\ndef demo_x509_roundtrip -> Result[Unit, CryptoError]\n  raw = rand.csprng_bytes(32)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw[i]\n    i += 1\n  end\n\n  der = x509.generate_self_signed_ed25519_der(seed, \"api.internal.local\")\n  pem = x509.pem_encode(\"CERTIFICATE\", der.as_bytes)\n  certs = try x509.parse_certs_pem(pem)\n  try x509.verify_cert_chain(certs, certs, \"api.internal.local\")\n  assert certs[0].matches_hostname?(\"api.internal.local\")\n  assert !certs[0].matches_hostname?(\"evil.example.com\")\n  Ok(Unit)\nend"
    },
    {
      "name": "std.crypto.rand",
      "domain": "crypto",
      "sourceFile": "std/crypto/rand.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "OS kernel CSPRNG, deterministic SplitMix64 & Xoshiro256++ PRNGs, distributions, and Fisher-Yates shuffle.",
      "summary": "Provides cryptographically secure OS entropy (`csprng_bytes`, `try_fill!`, `csprng_range`) alongside fast seedable PRNGs (`Rng`, `Xoshiro256`), normal/exponential distributions, and generic Fisher-Yates `shuffle!`.",
      "why": "Security-sensitive keys, nonces, and session tokens must come directly from the OS kernel CSPRNG, whereas simulations, fuzzing, and procedural generation need deterministic, reproducible, high-speed PRNGs with unbiased range mapping.",
      "when": "Always use `try_bytes`, `try_fill!`, `csprng_bytes`, or `csprng_range` for cryptographic keys, salts, nonces, and auth tokens. Use `Xoshiro256.seeded(seed)` (256-bit state) for Monte Carlo simulations and games, or `Rng.seeded(seed)` (SplitMix64) for lightweight deterministic test fixtures.",
      "how": "The CSPRNG path calls Linux `getrandom(2)` (with `/dev/urandom` fallback on `ENOSYS`) and platform equivalents on macOS/Windows, surfacing entropy failures cleanly via `Result[_, CryptoError]` in `try_*` APIs. `Rng` implements 64-bit SplitMix64 and `Xoshiro256` implements Blackman & Vigna's Xoshiro256++, with Box-Muller normal sampling and three formally verified range/bounds kernels (`range_span`, `map_index`, `clamp_count`).",
      "types": [
        "Rng",
        "Xoshiro256"
      ],
      "functions": [
        "range_span",
        "map_index",
        "clamp_count",
        "try_fill!",
        "try_bytes",
        "try_u64",
        "csprng_u64",
        "csprng_fill!",
        "csprng_bytes",
        "csprng_range",
        "normal_f64!",
        "exp_f64!",
        "shuffle!",
        "shuffle_xoshiro!"
      ],
      "typeDocs": {
        "Rng": "Fast 64-bit SplitMix64 seedable PRNG suitable for lightweight deterministic tests, shuffles, and jitter.",
        "Xoshiro256": "High-quality 256-bit Xoshiro256++ PRNG (Blackman & Vigna) with long period for simulations and Monte Carlo workloads."
      },
      "fnDocs": {
        "range_span": "Formally verified kernel computing safe non-negative span width for an inclusive `[lo, hi]` interval.",
        "map_index": "Formally verified kernel mapping a raw integer into `0...span` without negative remainders.",
        "clamp_count": "Formally verified kernel clamping requested byte counts to non-negative bounds.",
        "try_fill!": "Fills `mut buf` with cryptographically secure OS entropy, returning `Result[Int64, CryptoError]`.",
        "try_bytes": "Allocates and returns `n` cryptographically random bytes from the OS CSPRNG.",
        "try_u64": "Reads a single cryptographically random `UInt64` from the OS CSPRNG.",
        "csprng_bytes": "Convenience wrapper returning `n` OS CSPRNG bytes for keys, salts, or tokens.",
        "csprng_range": "Draws a cryptographically uniform integer in the inclusive range `[lo, hi]` using rejection sampling.",
        "shuffle!": "Generic in-place Fisher-Yates shuffle of `Array[T]` driven by a mutable `Rng`.",
        "shuffle_xoshiro!": "Generic in-place Fisher-Yates shuffle of `Array[T]` driven by a mutable `Xoshiro256`.",
        "Rng#seeded": "Constructs a deterministic SplitMix64 `Rng` from a 64-bit seed.",
        "Rng#from_csprng": "Constructs an `Rng` seeded directly from OS kernel CSPRNG entropy.",
        "Xoshiro256#seeded": "Constructs a deterministic 256-bit `Xoshiro256` generator initialized via SplitMix64 expansion.",
        "Xoshiro256#normal_f64!": "Samples a Gaussian random variate with the given `mean` and `stddev` via Box-Muller."
      },
      "examples": [
        {
          "title": "Generating Cryptographic API Tokens with OS CSPRNG",
          "caption": "Draws 32 bytes of kernel entropy via `try_bytes` and encodes a URL-safe bearer token.",
          "code": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef issue_api_token -> Result[String, CryptoError]\n  secret_bytes = try rand.try_bytes(32)\n  token = encoding.base64url_encode(secret_bytes.as_bytes)\n  otp_pin = rand.csprng_range(100_000, 999_999)\n  puts \"token_prefix=#{token.as_str.slice(0, 12)}... pin=#{otp_pin}\"\n  Ok(\"dm_live_#{token}\")\nend"
        },
        {
          "title": "Reproducible Simulation & Generic Fisher-Yates Shuffle",
          "caption": "Uses `Xoshiro256.seeded` to sample Gaussian latencies and shuffle a typed deck reproducibly.",
          "code": "import std.crypto.rand\n\ndef reproducible_ab_experiment\n  mut rng = Xoshiro256.seeded(2026_u64)\n  mut buckets = [\"control\".to_string, \"variant_a\".to_string, \"variant_b\".to_string, \"variant_c\".to_string]\n  rand.shuffle_xoshiro!(mut rng, mut buckets)\n\n  sample_ms = rng.normal_f64!(45.0, 8.0)\n  arrivals_gap = rng.exp_f64!(0.5)\n  puts \"first_bucket=#{buckets[0]} latency_ms=#{sample_ms} gap=#{arrivals_gap}\"\nend"
        }
      ],
      "snippet": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef issue_api_token -> Result[String, CryptoError]\n  secret_bytes = try rand.try_bytes(32)\n  token = encoding.base64url_encode(secret_bytes.as_bytes)\n  otp_pin = rand.csprng_range(100_000, 999_999)\n  puts \"token_prefix=#{token.as_str.slice(0, 12)}... pin=#{otp_pin}\"\n  Ok(\"dm_live_#{token}\")\nend"
    },
    {
      "name": "std.crypto.encoding",
      "domain": "crypto",
      "sourceFile": "std/crypto/encoding.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RFC 4648 Hex, Base64, Base64URL, and Base32 codecs with strict canonical decoders and verified bounds.",
      "summary": "Implements RFC 4648 binary-to-text encodings (`hex_*`, `base64_*`, `base64url_*`, `base32_*`) with both standard and strict non-malleable decoders backed by formally verified length and nibble kernels.",
      "why": "Protocols such as JWTs, HTTP Basic Auth, TOTP secrets, PEM certificates, and hex digests depend on exact RFC 4648 encoding. Lax decoders that ignore non-zero trailing padding bits or garbage characters can cause signature malleability and token bypasses.",
      "when": "Import `std.crypto.encoding` for hex serialization, Base64 payloads, URL-safe Base64URL JWT/token segments, and Base32 TOTP/human-readable keys. Always prefer `base64_decode_strict`, `base64url_decode_strict`, and `base32_decode_strict` when decoding security-sensitive tokens or signatures.",
      "how": "Pre-computes exact output buffer capacities using six formally verified RFC 4648 kernels (`hex_nibble_to_ascii`, `ascii_to_hex_nibble`, `base64_encoded_len`, `base64_decoded_max_len`, `base32_encoded_len`, `base32_decoded_max_len`) so allocations happen once without resizing. Strict variants enforce canonical trailing zero bits and reject malformed padding with `ParseError`.",
      "types": [],
      "functions": [
        "hex_nibble_to_ascii",
        "ascii_to_hex_nibble",
        "base64_encoded_len",
        "base64_decoded_max_len",
        "base32_encoded_len",
        "base32_decoded_max_len",
        "hex_encode",
        "hex_encode_upper",
        "hex_valid?",
        "hex_decode",
        "base64_encode",
        "base64_decode",
        "base64url_encode",
        "base64url_decode",
        "base64_decode_strict",
        "base64url_decode_strict",
        "base32_encode",
        "base32_decode",
        "base32_decode_strict"
      ],
      "typeDocs": {},
      "fnDocs": {
        "hex_nibble_to_ascii": "Formally verified kernel mapping a 4-bit nibble (`0..15`) to its lowercase ASCII hex byte.",
        "ascii_to_hex_nibble": "Formally verified kernel decoding an ASCII hex character into `0..15` (or `-1` if invalid).",
        "base64_encoded_len": "Formally verified kernel computing the exact padded Base64 output length for `n` input bytes.",
        "base64_decoded_max_len": "Formally verified upper bound on decoded byte length for a Base64 string of length `n`.",
        "base32_encoded_len": "Formally verified kernel computing the exact padded Base32 output length for `n` bytes.",
        "hex_encode": "Encodes `data` into a lowercase RFC 4648 hexadecimal `String`.",
        "hex_encode_upper": "Encodes `data` into an uppercase hexadecimal `String`.",
        "hex_valid?": "Returns `true` if `hex` has even length and consists solely of valid hex digits.",
        "hex_decode": "Decodes a hexadecimal string into raw bytes, returning `ParseError` on odd length or invalid digits.",
        "base64_encode": "Encodes bytes into standard RFC 4648 Base64 (`+`, `/`, `=` padding).",
        "base64_decode": "Decodes standard Base64 into raw bytes, returning `ParseError` on invalid input.",
        "base64_decode_strict": "Decodes Base64 while enforcing canonical padding and zero trailing bits to prevent malleability.",
        "base64url_encode": "Encodes bytes into URL- and filename-safe Base64URL (`-`, `_`, unpadded) for JWTs and URLs.",
        "base64url_decode_strict": "Decodes Base64URL strictly, rejecting non-canonical trailing bits and invalid characters.",
        "base32_encode": "Encodes bytes using the RFC 4648 Base32 alphabet (`A-Z`, `2-7`, `=` padding), ideal for TOTP secrets.",
        "base32_decode_strict": "Decodes Base32 strictly with canonical padding and zero-bit validation."
      },
      "examples": [
        {
          "title": "Strict JWT Payload Encoding & Non-Malleable Verification",
          "caption": "Encodes a JSON header/payload with `base64url_encode`, signs it with HMAC-SHA256, and verifies decoding via `base64url_decode_strict`.",
          "code": "import std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef make_and_decode_token(secret: StrView, payload_json: StrView) -> Result[String, ParseError]\n  hdr_b64 = encoding.base64url_encode(\"{\\\"alg\\\":\\\"HS256\\\",\\\"typ\\\":\\\"JWT\\\"}\".as_bytes)\n  body_b64 = encoding.base64url_encode(payload_json.as_bytes)\n  signing_input = \"#{hdr_b64}.#{body_b64}\"\n\n  mac = crypto.hmac_sha256(secret.as_bytes, signing_input.as_bytes)\n  sig_hex = crypto.fixed32_to_hex(mac)\n  raw_sig = try encoding.hex_decode(sig_hex.as_str)\n  sig_b64 = encoding.base64url_encode(raw_sig.as_bytes)\n\n  # Strict decode rejects non-canonical trailing bits\n  decoded = try encoding.base64url_decode_strict(body_b64.as_str)\n  puts \"jwt_len=#{signing_input.size + 1 + sig_b64.size} decoded_bytes=#{decoded.size}\"\n  Ok(\"#{signing_input}.#{sig_b64}\")\nend"
        },
        {
          "title": "Base32 TOTP Provisioning Secret & Hex Validation",
          "caption": "Generates a 20-byte CSPRNG TOTP seed formatted in RFC 4648 Base32 and validates hex fingerprints.",
          "code": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef create_totp_secret -> Result[String, ParseError]\n  seed = rand.csprng_bytes(20)\n  b32 = encoding.base32_encode(seed.as_bytes)\n  roundtrip = try encoding.base32_decode_strict(b32.as_str)\n\n  hex_id = encoding.hex_encode_upper(roundtrip.as_bytes)\n  puts \"base32_secret=#{b32} valid_hex=#{encoding.hex_valid?(hex_id.as_str)}\"\n  Ok(b32)\nend"
        }
      ],
      "snippet": "import std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef make_and_decode_token(secret: StrView, payload_json: StrView) -> Result[String, ParseError]\n  hdr_b64 = encoding.base64url_encode(\"{\\\"alg\\\":\\\"HS256\\\",\\\"typ\\\":\\\"JWT\\\"}\".as_bytes)\n  body_b64 = encoding.base64url_encode(payload_json.as_bytes)\n  signing_input = \"#{hdr_b64}.#{body_b64}\"\n\n  mac = crypto.hmac_sha256(secret.as_bytes, signing_input.as_bytes)\n  sig_hex = crypto.fixed32_to_hex(mac)\n  raw_sig = try encoding.hex_decode(sig_hex.as_str)\n  sig_b64 = encoding.base64url_encode(raw_sig.as_bytes)\n\n  # Strict decode rejects non-canonical trailing bits\n  decoded = try encoding.base64url_decode_strict(body_b64.as_str)\n  puts \"jwt_len=#{signing_input.size + 1 + sig_b64.size} decoded_bytes=#{decoded.size}\"\n  Ok(\"#{signing_input}.#{sig_b64}\")\nend"
    },
    {
      "name": "std.crypto.uuid",
      "domain": "crypto",
      "sourceFile": "std/crypto/uuid.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RFC 9562 UUID v4, deterministic v5, time-ordered v7, monotonic UuidV7Generator, and strict parser.",
      "summary": "Implements compact 16-byte `Uuid` values (v4 CSPRNG, v5 SHA-1 namespace, and v7 Unix-timestamp sortable) with strict parsing, URN/simple formatting, and the monotonic `UuidV7Generator`.",
      "why": "Distributed databases and event logs require globally unique identifiers that avoid B-tree index fragmentation (UUIDv7), support deterministic idempotency keys (UUIDv5), or remain completely unguessable (UUIDv4).",
      "when": "Use `Uuid.v7` or `UuidV7Generator` for primary keys and audit logs where chronological sort order improves database locality. Use `Uuid.v4` for unpredictable correlation/session IDs, and `Uuid.v5` when mapping external names or URLs deterministically to stable UUIDs.",
      "how": "`Uuid` stores its 128 bits inline in `FixedArray[UInt8, 16]` and implements `Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, and `Clone` so it works directly as a `Map`/`Set` key. `Uuid.v4` and `v7` pull entropy from `std.crypto.rand` CSPRNG, `UuidV7Generator` increments a 12-bit sub-millisecond counter to preserve strict monotonicity within the same millisecond, and `uuid_set_version_byte` / `uuid_set_rfc4122_variant` are formally verified.",
      "types": [
        "Uuid",
        "UuidV7Generator"
      ],
      "functions": [
        "uuid_set_version_byte",
        "uuid_set_rfc4122_variant"
      ],
      "typeDocs": {
        "Uuid": "Compact 16-byte RFC 9562 identifier (`FixedArray[UInt8, 16]`) supporting v4/v5/v7 generation, strict parsing, hashing, and lexicographic ordering.",
        "UuidV7Generator": "Stateful monotonic UUIDv7 generator maintaining a sub-millisecond sequence counter so IDs generated within the same millisecond strictly increase."
      },
      "fnDocs": {
        "uuid_set_version_byte": "Formally verified bitmask kernel writing the 4-bit RFC 9562 version nibble into octet 6.",
        "uuid_set_rfc4122_variant": "Formally verified bitmask kernel setting the `10xxxxxx` RFC 4122/9562 variant bits in octet 8.",
        "Uuid#v4": "Generates a random RFC 9562 UUIDv4 using 122 bits of OS CSPRNG entropy.",
        "Uuid#v7": "Generates a time-ordered RFC 9562 UUIDv7 embedding the current Unix epoch millisecond timestamp.",
        "Uuid#v7_with_ts": "Generates a UUIDv7 for an explicit Unix millisecond timestamp `ts_ms` (useful for testing or backfilling).",
        "Uuid#v5": "Computes a deterministic SHA-1 namespace UUIDv5 from `ns` (e.g., `Uuid.namespace_dns`) and `name`.",
        "Uuid#parse": "Parses hyphenated, 32-char simple, braced, or `urn:uuid:` strings into a `Uuid`, returning `ParseError` on invalid input.",
        "Uuid#v7_timestamp_ms": "Extracts the embedded 48-bit Unix millisecond timestamp if this UUID is version 7, or `None` otherwise.",
        "Uuid#to_s": "Formats the UUID in canonical lowercase hyphenated `8-4-4-4-12` form.",
        "Uuid#to_urn": "Formats the UUID with the `urn:uuid:` prefix per RFC 9562.",
        "Uuid#to_simple": "Formats the UUID as 32 contiguous lowercase hex characters without hyphens.",
        "Uuid#version": "Returns the 4-bit version number (`4`, `5`, `7`, etc.).",
        "UuidV7Generator#new": "Creates a fresh monotonic UUIDv7 generator initialized at sequence 0.",
        "UuidV7Generator#next!": "Emits the next strictly monotonically increasing UUIDv7 using the system clock."
      },
      "examples": [
        {
          "title": "Monotonic Time-Ordered Database Primary Keys with UuidV7Generator",
          "caption": "Generates strictly ordered UUIDv7 records within the same millisecond and extracts their embedded Unix timestamps.",
          "code": "import std.crypto.uuid\n\ndef generate_order_ids\n  mut gen = UuidV7Generator.new\n  id1 = gen.next!\n  id2 = gen.next!\n  id3 = gen.next!\n\n  ordered = id1.compare(id2) < 0 && id2.compare(id3) < 0\n  ts_ms = id1.v7_timestamp_ms ?? 0_u64\n  puts \"ordered=#{ordered} ts_ms=#{ts_ms}\"\n  puts \"first=#{id1.to_s} last=#{id3.to_s}\"\nend"
        },
        {
          "title": "Deterministic UUIDv5 Idempotency Keys & Strict Parsing",
          "caption": "Derives reproducible resource IDs from URLs using `Uuid.v5` and round-trips URN parsing.",
          "code": "import std.crypto.uuid\nimport std.error\n\ndef idempotency_key_demo(resource_url: StrView) -> Result[Uuid, ParseError]\n  stable = Uuid.v5(Uuid.namespace_url, resource_url)\n  urn = stable.to_urn\n  parsed = try Uuid.parse(urn.as_str)\n\n  trace_id = Uuid.v4\n  puts \"v5=#{parsed.to_s} match=#{parsed.equals?(stable)} trace=#{trace_id.to_simple}\"\n  Ok(parsed)\nend"
        }
      ],
      "snippet": "import std.crypto.uuid\n\ndef generate_order_ids\n  mut gen = UuidV7Generator.new\n  id1 = gen.next!\n  id2 = gen.next!\n  id3 = gen.next!\n\n  ordered = id1.compare(id2) < 0 && id2.compare(id3) < 0\n  ts_ms = id1.v7_timestamp_ms ?? 0_u64\n  puts \"ordered=#{ordered} ts_ms=#{ts_ms}\"\n  puts \"first=#{id1.to_s} last=#{id3.to_s}\"\nend"
    },
    {
      "name": "std.net",
      "domain": "net",
      "sourceFile": "std/net.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "IPv4/IPv6 addresses, CIDR matching, and RAII TCP, UDP, and Unix domain sockets implementing Reader/Writer.",
      "summary": "Provides typed IP address parsing and CIDR predicates (`Ipv4Addr`, `Ipv6Addr`, `IpAddr`, `SocketAddr`) plus RAII networking primitives (`TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`) integrated with `std.io`.",
      "why": "Raw POSIX socket programming requires error-prone `sockaddr` casting, manual `close(2)` bookkeeping, partial read/write loops, and non-portable timeout setup.",
      "when": "Import `std.net` to build custom binary TCP/UDP protocols, local Unix IPC daemons, IP allowlists (`in_cidr?`), or low-level network servers. Prefer `std.net.tls` when you need encrypted connections and `std.net.http` / `std.net.ws` for web protocols.",
      "how": "Socket types wrap POSIX file descriptors through `dm_rt` shims with deterministic `impl Drop` closure and typed `Result[T, IoError]` errors. `TcpStream` and `UnixStream` implement `std.io.Reader` and `std.io.Writer`, letting them plug directly into `BufReader`, `std.net.ws`, and `std.net.http`. CIDR prefix masks are computed by formally verified `cidr_octet_mask` and `cidr_prefix_mask` kernels.",
      "types": [
        "Ipv4Addr",
        "Ipv6Addr",
        "IpAddr",
        "SocketAddr",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "UnixListener"
      ],
      "functions": [
        "valid_port?",
        "valid_cidr_prefix?",
        "cidr_octet_mask",
        "cidr_prefix_mask",
        "parse_ip",
        "ip_equals?",
        "ip_to_s",
        "ip_is_v4?",
        "ip_is_v6?",
        "ip_is_loopback?"
      ],
      "typeDocs": {
        "Ipv4Addr": "Four-octet IPv4 address supporting parsing, formatting, private/loopback/link-local predicates, and CIDR subnet matching.",
        "Ipv6Addr": "Eight-segment (`FixedArray[UInt16, 8]`) IPv6 address supporting RFC 5952 compressed parsing/formatting and scope predicates.",
        "IpAddr": "Algebraic enum (`V4(Ipv4Addr) | V6(Ipv6Addr)`) representing either an IPv4 or IPv6 network address.",
        "SocketAddr": "Host-and-port endpoint pair (`host: String`, `port: Int64`) with IPv6 bracket-aware `parse` and `format`.",
        "TcpStream": "Connected RAII TCP socket implementing `Reader`, `Writer`, timeouts, `TCP_NODELAY`, keepalive, and half-close `shutdown!`.",
        "TcpListener": "RAII TCP listening socket bound to a host and port (including ephemeral port `0`) accepting incoming `TcpStream` peers.",
        "UdpSocket": "RAII connectionless UDP datagram socket supporting `send_to!`, `recv_from!`, timeouts, and non-blocking mode.",
        "UnixStream": "Connected RAII Unix domain stream socket (`AF_UNIX`) implementing `Reader` and `Writer` for fast local IPC.",
        "UnixListener": "RAII Unix domain socket listener binding a filesystem path and accepting local `UnixStream` clients."
      },
      "fnDocs": {
        "cidr_octet_mask": "Formally verified kernel computing the 8-bit subnet mask for `0..8` leading prefix bits.",
        "cidr_prefix_mask": "Formally verified kernel computing the 32-bit IPv4 subnet mask for a `0..32` CIDR prefix length.",
        "parse_ip": "Parses either an IPv4 or IPv6 literal into an `IpAddr` enum variant.",
        "Ipv4Addr#parse": "Parses a dotted-quad IPv4 string into an `Ipv4Addr`, rejecting malformed or out-of-range octets.",
        "Ipv4Addr#in_cidr?": "Tests whether this IPv4 address belongs to the `network/prefix` CIDR subnet.",
        "Ipv6Addr#parse": "Parses a full or `::`-compressed IPv6 address string into an `Ipv6Addr`.",
        "TcpListener#bind": "Binds and listens on `host:port` (pass `0` for an OS-assigned ephemeral port).",
        "TcpListener#accept!": "Accepts the next incoming client connection, returning `(TcpStream, peer_addr_string)`.",
        "TcpStream#connect_timeout": "Connects to `host:port` with a bounded connect timeout in milliseconds.",
        "TcpStream#set_timeouts!": "Configures socket read and write timeouts (`SO_RCVTIMEO` / `SO_SNDTIMEO`) in milliseconds.",
        "TcpStream#write_all_str!": "Loops until the entire `StrView` has been written to the TCP socket.",
        "TcpStream#read_all_str!": "Reads until EOF and returns the received payload as an owned `String`.",
        "TcpStream#shutdown!": "Half-closes the read (`SHUTDOWN_READ`), write (`SHUTDOWN_WRITE`), or both halves of the TCP connection.",
        "UdpSocket#send_to!": "Sends a UDP datagram `data` to `host:port` and returns the number of bytes transmitted.",
        "UdpSocket#recv_from!": "Receives a single UDP datagram up to `max_len` bytes, returning `(payload, sender_addr)`.",
        "UnixListener#bind": "Creates and binds a local `AF_UNIX` stream listener at filesystem `path`."
      },
      "examples": [
        {
          "title": "Loopback TCP Echo Exchange Inside task_scope",
          "caption": "Binds an ephemeral `TcpListener`, spawns a client in `task_scope`, exchanges messages with `shutdown!`, and closes cleanly via RAII.",
          "code": "import std.net\nimport std.error\n\ndef tcp_echo_demo -> Result[String, IoError]\n  listener = try TcpListener.bind(\"127.0.0.1\", 0)\n  port = try listener.local_port\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((peer, _addr)) = listener.accept!\n        if Ok(msg) = peer.read_all_str!\n          _ = peer.write_all_str!(\"echo: #{msg}\")\n          _ = peer.shutdown!(net.SHUTDOWN_WRITE)\n        end\n      end\n      0\n    end\n\n    cli = try TcpStream.connect_timeout(\"127.0.0.1\", port, 2000)\n    try cli.set_nodelay!(true)\n    try cli.write_all_str!(\"hello tcp\")\n    try cli.shutdown!(net.SHUTDOWN_WRITE)\n    got = try cli.read_all_str!\n    _ = srv.join\n    got\n  end\n\n  puts \"received=#{reply}\"\n  Ok(reply)\nend"
        },
        {
          "title": "IPv4/IPv6 Validation & CIDR Subnet Allowlist",
          "caption": "Parses dual-stack IP literals via `parse_ip` and checks corporate subnet membership with `Ipv4Addr#in_cidr?`.",
          "code": "import std.net\nimport std.error\n\ndef allowed_client?(raw_ip: StrView) -> Result[Bool, ParseError]\n  corp_net = Ipv4Addr.new(10_u8, 24_u8, 0_u8, 0_u8)\n  ip = try net.parse_ip(raw_ip)\n\n  allowed = match ip\n    when IpAddr::V4(v4) then v4.is_loopback? || v4.in_cidr?(corp_net, 16)\n    when IpAddr::V6(v6) then v6.is_loopback?\n  end\n  puts \"ip=#{net.ip_to_s(ip)} allowed=#{allowed}\"\n  Ok(allowed)\nend"
        }
      ],
      "snippet": "import std.net\nimport std.error\n\ndef tcp_echo_demo -> Result[String, IoError]\n  listener = try TcpListener.bind(\"127.0.0.1\", 0)\n  port = try listener.local_port\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((peer, _addr)) = listener.accept!\n        if Ok(msg) = peer.read_all_str!\n          _ = peer.write_all_str!(\"echo: #{msg}\")\n          _ = peer.shutdown!(net.SHUTDOWN_WRITE)\n        end\n      end\n      0\n    end\n\n    cli = try TcpStream.connect_timeout(\"127.0.0.1\", port, 2000)\n    try cli.set_nodelay!(true)\n    try cli.write_all_str!(\"hello tcp\")\n    try cli.shutdown!(net.SHUTDOWN_WRITE)\n    got = try cli.read_all_str!\n    _ = srv.join\n    got\n  end\n\n  puts \"received=#{reply}\"\n  Ok(reply)\nend"
    },
    {
      "name": "std.net.dns",
      "domain": "net",
      "sourceFile": "std/net/dns.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "OS hostname resolution via getaddrinfo plus a pure-Demantoid RFC 1035 DNS wire-format codec.",
      "summary": "Combines system DNS resolution (`lookup`, `lookup_first`) with a pure-Demantoid RFC 1035 packet builder and parser (`build_query`, `encode_name`, `decode_name`, `parse_header`) guarded by formally verified wire-bounds kernels.",
      "why": "Applications often need simple hostname-to-IP resolution for diagnostics and allowlisting, while resolvers, health probes, and service discovery tools also need safe RFC 1035 wire encoding/decoding immune to compression-pointer loops and label-length overflows.",
      "when": "Import `std.net.dns` to resolve hostnames explicitly before connecting, inspect all returned A/AAAA addresses, or build custom UDP/DoH DNS queries (A, AAAA, MX, TXT, CNAME, NS). Note that `TcpStream.connect` and `HttpClient` already resolve hostnames automatically.",
      "how": "`lookup` and `lookup_first` delegate to the platform resolver (`getaddrinfo` via `dm_rt`). The RFC 1035 codec is written in pure Demantoid with pointer-compression decoding and three formally verified bounds kernels (`dns_label_len_valid?`, `dns_name_len_valid?`, `dns_header_in_bounds?`) enforcing the 63-byte label and 253-byte name limits.",
      "types": [
        "DnsHeader"
      ],
      "functions": [
        "dns_label_len_valid?",
        "dns_name_len_valid?",
        "dns_header_in_bounds?",
        "lookup",
        "lookup_first",
        "encode_name",
        "decode_name",
        "build_query",
        "parse_header"
      ],
      "typeDocs": {
        "DnsHeader": "Parsed 12-byte RFC 1035 DNS packet header exposing transaction `id`, bitfield `flags`, and section counts (`qdcount`, `ancount`, `nscount`, `arcount`)."
      },
      "fnDocs": {
        "dns_label_len_valid?": "Formally verified predicate enforcing RFC 1035 label lengths in `1..63` bytes.",
        "dns_name_len_valid?": "Formally verified predicate enforcing RFC 1035 total domain name lengths in `1..253` bytes.",
        "dns_header_in_bounds?": "Formally verified predicate confirming a packet has at least the 12-byte RFC 1035 header.",
        "lookup": "Resolves `host` via OS `getaddrinfo` and returns all resolved IP address strings.",
        "lookup_first": "Resolves `host` via OS `getaddrinfo` and returns the first resolved IP address string.",
        "encode_name": "Encodes a dotted domain name into RFC 1035 length-prefixed wire labels terminated by a zero octet.",
        "decode_name": "Decodes an RFC 1035 wire domain name starting at `start_offset` (handling compression pointers safely), returning `(name, next_offset)`.",
        "build_query": "Constructs a standard recursive RFC 1035 DNS query packet for `name` and record type `qtype` (`TYPE_A`, `TYPE_AAAA`, `TYPE_MX`, `TYPE_TXT`, etc.).",
        "parse_header": "Parses the 12-byte header of a DNS packet into a `DnsHeader` struct.",
        "DnsHeader#is_response?": "Returns `true` if the QR flag bit indicates a DNS response packet.",
        "DnsHeader#rcode": "Extracts the 4-bit response code (`0` = NOERROR, `3` = NXDOMAIN, etc.).",
        "DnsHeader#recursion_desired?": "Returns `true` if the RD (Recursion Desired) header bit is set."
      },
      "examples": [
        {
          "title": "Resolving Hostnames & Inspecting Returned IPs",
          "caption": "Resolves a hostname with `dns.lookup`, checks every returned IP with `std.net.parse_ip`, and reports IPv4/IPv6 counts.",
          "code": "import std.net.dns\nimport std.net\nimport std.error\n\ndef inspect_host_ips(host: StrView) -> Result[Int64, IoError]\n  ips = try dns.lookup(host)\n  v4_count = 0\n  v6_count = 0\n\n  for raw in ips\n    match net.parse_ip(raw.as_str)\n      when Ok(ip)\n        if net.ip_is_v4?(ip) then v4_count += 1 else v6_count += 1 end\n      when Err(_) then 0\n    end\n  end\n\n  puts \"host=#{host} total=#{ips.size} v4=#{v4_count} v6=#{v6_count}\"\n  Ok(ips.size.to_int)\nend"
        },
        {
          "title": "Building & Parsing an RFC 1035 DNS Wire Query",
          "caption": "Constructs a DNS `TXT` query packet with `build_query`, parses its 12-byte header, and decodes the question name.",
          "code": "import std.net.dns\nimport std.error\n\ndef build_and_inspect_txt_query(domain: StrView) -> Result[String, ParseError]\n  pkt = try dns.build_query(0x42A1_u16, domain, dns.TYPE_TXT)\n  hdr = try dns.parse_header(pkt)\n  (qname, next_off) = try dns.decode_name(pkt, 12)\n\n  puts \"txid=#{hdr.id} rd=#{hdr.recursion_desired?} qd=#{hdr.qdcount} rcode=#{hdr.rcode}\"\n  puts \"question=#{qname} next_offset=#{next_off} total_bytes=#{pkt.size}\"\n  Ok(qname)\nend"
        }
      ],
      "snippet": "import std.net.dns\nimport std.net\nimport std.error\n\ndef inspect_host_ips(host: StrView) -> Result[Int64, IoError]\n  ips = try dns.lookup(host)\n  v4_count = 0\n  v6_count = 0\n\n  for raw in ips\n    match net.parse_ip(raw.as_str)\n      when Ok(ip)\n        if net.ip_is_v4?(ip) then v4_count += 1 else v6_count += 1 end\n      when Err(_) then 0\n    end\n  end\n\n  puts \"host=#{host} total=#{ips.size} v4=#{v4_count} v6=#{v6_count}\"\n  Ok(ips.size.to_int)\nend"
    },
    {
      "name": "std.net.tls",
      "domain": "net",
      "sourceFile": "std/net/tls.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "OpenSSL TLS 1.2/1.3 client and server streams with mTLS, ALPN, SNI, and RFC 8446 record codec.",
      "summary": "Provides production TLS 1.2/1.3 client (`TlsConfig`, `TlsStream`) and server (`TlsServerConfig`, `TlsAcceptor`) transport backed by OpenSSL with isolated auto-linking, plus a pure RFC 8446 record header and SNI encoder.",
      "why": "Securing TCP connections requires strict certificate chain and hostname verification, SNI, ALPN negotiation, mTLS client authentication, and clean OpenSSL `SSL`/`SSL_CTX` lifecycle management without leaking memory or linking `libssl` into binaries that do not use TLS.",
      "when": "Import `std.net.tls` to wrap custom TCP protocols in TLS 1.2/1.3, configure custom CA roots or mTLS client certificates for `HttpClient`/`HttpsServer`, or parse raw TLS record headers. For HTTPS endpoints, pass `TlsConfig` / `TlsServerConfig` directly into `std.net.http`.",
      "how": "Uses `extern_spec(\"ssl\", link: \"ssl\")` and `extern_spec(\"crypto\", link: \"crypto\")` so `libssl` and `libcrypto` are auto-linked only when `std.net.tls` is imported. `TlsStream` implements `std.io.Reader`, `std.io.Writer`, and deterministic `impl Drop`; `TlsAcceptor` compiles a reusable shared `SSL_CTX` (from PEM files or in-memory PEM strings) for concurrent server accepts. `record_total_size` is formally verified against RFC 8446 record bounds.",
      "types": [
        "TlsConfig",
        "TlsStream",
        "TlsServerConfig",
        "TlsAcceptor",
        "TlsRecordHeader"
      ],
      "functions": [
        "record_total_size",
        "is_ip_literal?",
        "parse_record_header",
        "encode_record_header",
        "encode_sni_extension"
      ],
      "typeDocs": {
        "TlsConfig": "Client TLS configuration controlling SNI, peer certificate verification, custom CA file/dir, mTLS client cert/key, ALPN protocols, minimum version, and timeout.",
        "TlsStream": "Encrypted RAII TLS 1.2/1.3 stream implementing `std.io.Reader` and `std.io.Writer` with deterministic OpenSSL cleanup on `Drop`.",
        "TlsServerConfig": "Server TLS configuration supporting PEM files or in-memory PEM bundles, ALPN, session cache, handshake timeouts, and optional mTLS client certificate verification.",
        "TlsAcceptor": "Reusable RAII OpenSSL server context (`SSL_CTX`) that upgrades accepted `TcpStream`s or raw fds into `TlsStream`s without reloading certificates per connection.",
        "TlsRecordHeader": "Parsed 5-byte RFC 8446 TLS record header (`content_type`, `legacy_version`, `length`) with human-readable name helpers."
      },
      "fnDocs": {
        "record_total_size": "Formally verified kernel returning the total TLS wire record length (`5 + payload_len`) within RFC 8446 bounds.",
        "is_ip_literal?": "Returns `true` if `host` is an IPv4 or IPv6 literal (which must not be sent as a DNS SNI hostname).",
        "parse_record_header": "Parses a 5-byte RFC 8446 TLS record header from `data` at `offset`.",
        "encode_record_header": "Encodes a 5-byte TLS record header from content type, protocol version, and payload length.",
        "encode_sni_extension": "Encodes an RFC 6066 Server Name Indication (SNI) ClientHello extension payload for `sni`.",
        "TlsConfig#default": "Creates a secure-by-default client `TlsConfig` for `sni` with peer and hostname verification enabled.",
        "TlsConfig#with_ca_file!": "Configures a custom PEM CA bundle file for verifying private or self-signed server certificates.",
        "TlsConfig#with_cert_key!": "Configures a client PEM certificate and private key for mutual TLS (mTLS) authentication.",
        "TlsConfig#with_min_version!": "Enforces a minimum protocol version (e.g. `tls.VER_1_3.to_u16` for TLS 1.3 only).",
        "TlsStream#connect": "Establishes a TCP connection and completes the TLS handshake using `config`.",
        "TlsStream#connect_default": "Connects to `host:port` over TLS using system trust roots and default secure verification.",
        "TlsStream#protocol_version": "Returns the negotiated TLS version string (e.g. `\"TLSv1.3\"` or `\"TLSv1.2\"`).",
        "TlsServerConfig#from_pem_files": "Creates a `TlsServerConfig` loading the server certificate chain and private key from PEM file paths.",
        "TlsServerConfig#with_client_auth!": "Enables mutual TLS (mTLS) by requiring and verifying client certificates against `ca_file`.",
        "TlsAcceptor#bind": "Builds a reusable OpenSSL `SSL_CTX` acceptor from a validated `TlsServerConfig`.",
        "TlsAcceptor#accept": "Upgrades an incoming `TcpStream` (moved via `take`) into an authenticated `TlsStream`."
      },
      "examples": [
        {
          "title": "TLS 1.3 Client with Custom CA & ALPN Negotiation",
          "caption": "Configures `TlsConfig` for strict TLS 1.3 with a custom CA bundle and sends an encrypted request over `TlsStream`.",
          "code": "import std.net.tls\nimport std.error\n\ndef tls_health_probe(host: StrView, port: Int64, ca_pem: StrView) -> Result[String, TlsError]\n  cfg = TlsConfig.default(host)\n  cfg.with_ca_file!(ca_pem)\n  cfg.with_alpn!(\"http/1.1\")\n  cfg.with_min_version!(tls.VER_1_3.to_u16)\n  cfg.with_timeout!(5_000)\n\n  stream = try TlsStream.connect(host, port, cfg)\n  proto = stream.protocol_version\n  _ = stream.write_all_str!(\"GET /health HTTP/1.1\\r\\nHost: #{host}\\r\\nConnection: close\\r\\n\\r\\n\")\n  puts \"negotiated=#{proto} open=#{stream.open?}\"\n  Ok(proto)\nend"
        },
        {
          "title": "Reusable mTLS Server Acceptor & RFC 8446 Record Inspection",
          "caption": "Configures a `TlsAcceptor` requiring client certificates and demonstrates verified RFC 8446 record header encoding.",
          "code": "import std.net.tls\nimport std.net\nimport std.error\n\ndef build_mtls_acceptor(cert: StrView, key: StrView, client_ca: StrView) -> Result[TlsAcceptor, TlsError]\n  scfg = TlsServerConfig.from_pem_files(cert, key)\n  scfg.with_min_version!(tls.VER_1_3.to_u16)\n  scfg.with_client_auth!(client_ca)\n  scfg.with_handshake_timeout!(3_000)\n\n  # Pure RFC 8446 record header helper (zero OpenSSL calls)\n  hdr_bytes = try tls.encode_record_header(tls.CT_HANDSHAKE.to_u8, tls.VER_1_2.to_u16, 256_u16)\n  puts \"wire_record_len=#{tls.record_total_size(256)} hdr_size=#{hdr_bytes.size}\"\n  TlsAcceptor.bind(scfg)\nend"
        }
      ],
      "snippet": "import std.net.tls\nimport std.error\n\ndef tls_health_probe(host: StrView, port: Int64, ca_pem: StrView) -> Result[String, TlsError]\n  cfg = TlsConfig.default(host)\n  cfg.with_ca_file!(ca_pem)\n  cfg.with_alpn!(\"http/1.1\")\n  cfg.with_min_version!(tls.VER_1_3.to_u16)\n  cfg.with_timeout!(5_000)\n\n  stream = try TlsStream.connect(host, port, cfg)\n  proto = stream.protocol_version\n  _ = stream.write_all_str!(\"GET /health HTTP/1.1\\r\\nHost: #{host}\\r\\nConnection: close\\r\\n\\r\\n\")\n  puts \"negotiated=#{proto} open=#{stream.open?}\"\n  Ok(proto)\nend"
    },
    {
      "name": "std.net.url",
      "domain": "net",
      "sourceFile": "std/net/url.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Zero-copy RFC 3986 URL parsing (view struct UrlParts), relative join, percent-encoding, and QueryBuilder.",
      "summary": "Parses, validates, joins, and constructs RFC 3986 URLs and query strings using the zero-allocation `view struct UrlParts`, strict percent-decoding, safe-scheme checks, and `QueryBuilder`.",
      "why": "Naive string splitting on `:`, `/`, and `?` breaks on IPv6 literals, userinfo, dot-segments, percent-encoded delimiters, and dangerous schemes like `javascript:` or `file:`.",
      "when": "Import `std.net.url` whenever parsing untrusted URLs (`parse_strict`, `safe_scheme?`), resolving pagination or redirect links (`join`), decoding query parameters (`query_get`, `query_get_all`), or assembling properly escaped API URLs (`QueryBuilder`).",
      "how": "`url.parse` and `url.parse_strict` scan the input once and return a second-class `view struct UrlParts` holding zero-copy `StrView` slices into the original buffer without allocating on the heap. Port range checks and percent-hex byte decoding are backed by three formally verified kernels (`url_port_valid?`, `url_hex_digit`, `url_pct_byte`).",
      "types": [
        "UrlParts",
        "QueryBuilder"
      ],
      "functions": [
        "url_port_valid?",
        "url_hex_digit",
        "url_pct_byte",
        "parse",
        "parse_strict",
        "scheme",
        "authority",
        "userinfo",
        "username",
        "password",
        "host",
        "hostname",
        "port",
        "default_port",
        "effective_port",
        "path",
        "query",
        "fragment",
        "normalize_path",
        "safe_scheme?",
        "join",
        "encode",
        "form_encode",
        "decode",
        "form_decode",
        "form_decode_lossy",
        "query_get",
        "query_has?",
        "query_get_all"
      ],
      "typeDocs": {
        "UrlParts": "Zero-copy second-class `view struct` holding borrowed `StrView` slices for `scheme`, `host`, `path`, `query`, and `fragment`.",
        "QueryBuilder": "Incremental URL query string builder that automatically form-encodes keys and values with `&` separators."
      },
      "fnDocs": {
        "url_port_valid?": "Formally verified predicate confirming a port number lies in the valid `1..65535` TCP/UDP range.",
        "url_hex_digit": "Formally verified kernel converting an ASCII hex byte into `0..15` (or `-1` if invalid).",
        "url_pct_byte": "Formally verified kernel combining two hex digits into a decoded `0..255` byte value.",
        "parse": "Single-pass zero-copy URL parser returning a `view struct UrlParts` with zero heap allocation.",
        "parse_strict": "Validates RFC 3986 syntax (scheme, authority, port bounds) and returns `Result[UrlParts, ParseError]`.",
        "effective_port": "Returns the explicit port in `u`, or falls back to the scheme's default port (`80`, `443`, `22`, etc.).",
        "safe_scheme?": "Returns `true` only for safe web schemes (`http`, `https`, `ws`, `wss`), blocking `javascript:`/`data:` injection.",
        "normalize_path": "Resolves `.` and `..` dot-segments in a URL path per RFC 3986 Section 5.2.4.",
        "join": "Resolves a relative reference `rel` against a `base` URL, normalizing dot-segments cleanly.",
        "encode": "Percent-encodes `text` per RFC 3986 unreserved character rules (spaces become `%20`).",
        "decode": "Strictly decodes `%XX` sequences into a `String`, returning `ParseError` on truncated or invalid escapes.",
        "form_encode": "Encodes `text` as `application/x-www-form-urlencoded` (spaces become `+`).",
        "query_get": "Looks up and form-decodes the first value for `key` in query string `qs`, returning `Option[String]`.",
        "query_get_all": "Returns all decoded values associated with repeated parameter `key` in `qs`.",
        "QueryBuilder#add!": "Appends a form-encoded `key=val` parameter to the query builder.",
        "QueryBuilder#build!": "Finalizes and returns the assembled query string."
      },
      "examples": [
        {
          "title": "Validating Untrusted Redirect Targets & Resolving Relative Links",
          "caption": "Uses `parse_strict`, `safe_scheme?`, and `join` to safely sanitize redirect URLs before following them.",
          "code": "import std.net.url\nimport std.error\n\ndef resolve_safe_redirect(base_url: StrView, location: StrView) -> Result[String, ParseError]\n  resolved = url.join(base_url, location)\n  parts = try url.parse_strict(resolved.as_str)\n\n  if !url.safe_scheme?(resolved.as_str)\n    return Err(ParseError.of(\"unsafe redirect scheme: #{parts.scheme}\"))\n  end\n\n  puts \"target_host=#{parts.host} port=#{url.effective_port(resolved.as_str)} path=#{parts.path}\"\n  Ok(resolved)\nend"
        },
        {
          "title": "Parsing Multi-Value Filters & Building Escaped API Queries",
          "caption": "Reads repeated `tag` query parameters with `query_get_all` and constructs a clean next-page URL with `QueryBuilder`.",
          "code": "import std.net.url\n\ndef build_next_page_url(current_url: StrView, next_page: Int64) -> String\n  parts = url.parse(current_url)\n  search = url.query_get(parts.query, \"q\") ?? \"\"\n  tags = url.query_get_all(parts.query, \"tag\")\n\n  qb = QueryBuilder.new\n  qb.add!(\"q\", search.as_str)\n  for t in tags\n    qb.add!(\"tag\", t.as_str)\n  end\n  qb.add_i64!(\"page\", next_page)\n\n  \"https://#{parts.host}#{parts.path}?#{qb.build!}\"\nend"
        }
      ],
      "snippet": "import std.net.url\nimport std.error\n\ndef resolve_safe_redirect(base_url: StrView, location: StrView) -> Result[String, ParseError]\n  resolved = url.join(base_url, location)\n  parts = try url.parse_strict(resolved.as_str)\n\n  if !url.safe_scheme?(resolved.as_str)\n    return Err(ParseError.of(\"unsafe redirect scheme: #{parts.scheme}\"))\n  end\n\n  puts \"target_host=#{parts.host} port=#{url.effective_port(resolved.as_str)} path=#{parts.path}\"\n  Ok(resolved)\nend"
    },
    {
      "name": "std.net.http",
      "domain": "net",
      "sourceFile": "std/net/http.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "HTTP/1.1 and HTTPS client, persistent connections, router with middleware, multipart, SSE, and servers.",
      "summary": "Full-featured HTTP/1.1 and HTTPS client and server stack (`HttpClient`, `HttpConnection`, `HttpRouter`, `HttpServer`, `HttpsServer`) with DoS-hardened parsing, automatic gzip/deflate decompression, multipart uploads, SSE, and static file range serving.",
      "why": "Building resilient web APIs and HTTP clients requires defending against request smuggling, CRLF header injection, oversized headers/bodies, cross-host credential leaks on redirects, and connection leaks—without pulling in sprawling third-party frameworks.",
      "when": "Import `std.net.http` for outbound REST/HTTPS API calls (`HttpClient`, `http.get`, `http.post`), persistent keep-alive client sessions (`HttpConnection`), or backend web services (`HttpRouter` + `HttpServer` / `HttpsServer`). Combine with `std.data.json` for JSON APIs and `std.net.ws` for WebSocket upgrades.",
      "how": "Shares one generic incremental RFC 9112 protocol engine (`serve_connection![S: Reader + Writer]`, `read_request_from!`, `read_response_from!`) across both plaintext `TcpStream` and OpenSSL `TlsStream`. `HttpHeaders` uses an O(1) lowercase `Map` index with RFC 9110 `tchar`/CRLF guards, redirects strip `Authorization`/`Cookie` cross-host or on `https->http` downgrades, `HttpServerConfig` enforces header/body limits (`431`/`413`) and keep-alive caps, and `status_class` / `clamp_redirects` are formally verified.",
      "types": [
        "HttpReqLine",
        "HttpHeader",
        "HttpHeaders",
        "MultipartPart",
        "MultipartBuilder",
        "SseEvent",
        "HttpRequest",
        "HttpResponse",
        "HttpServerConfig",
        "HttpConnection",
        "HttpClient",
        "HttpRouteMatch",
        "HttpRouter",
        "StatefulRouter",
        "HttpServer",
        "HttpsServer"
      ],
      "functions": [
        "status_class",
        "clamp_redirects",
        "status_info?",
        "status_ok?",
        "status_redirect?",
        "status_client_error?",
        "status_server_error?",
        "status_text",
        "mime_from_ext",
        "header_safe?",
        "header_name_safe?",
        "parse_req_line",
        "header_get",
        "cookie_get",
        "set_cookie",
        "chunked_encode_bytes",
        "chunked_encode_sized",
        "chunked_encode",
        "chunked_decode_bytes",
        "chunked_decode",
        "form_encode",
        "form_decode",
        "parse_multipart",
        "multipart_content_type",
        "multipart_build",
        "basic_auth",
        "bearer_auth",
        "write_chunk_head!",
        "write_chunk!",
        "write_chunk_end!",
        "write_sse_headers!",
        "write_sse_event!",
        "request_target_safe?",
        "parse_request_bytes",
        "parse_request",
        "parse_response_bytes",
        "parse_response",
        "read_request_from!",
        "read_response_from!",
        "write_response_to!",
        "strip_redirect_headers!",
        "get",
        "get_json",
        "post",
        "serve_connection!"
      ],
      "typeDocs": {
        "HttpReqLine": "Zero-copy `view struct` holding borrowed `method`, `target`, and `version` slices from an HTTP request line.",
        "HttpHeader": "Owned `(name, value)` pair representing a single HTTP header entry.",
        "HttpHeaders": "Case-insensitive O(1)-indexed HTTP header collection supporting multi-value headers and CRLF-checked mutation (`set_checked!`).",
        "MultipartPart": "Parsed field or uploaded file part from a `multipart/form-data` request body.",
        "MultipartBuilder": "Binary-safe builder for constructing RFC 7578 `multipart/form-data` payloads with fields and files.",
        "SseEvent": "Server-Sent Events (`text/event-stream`) frame with optional `event` type, `id`, `retry_ms`, and `data` payload.",
        "HttpRequest": "Binary-safe HTTP/1.1 request exposing method, path, headers, route `:params`, query/form/multipart helpers, and body bytes.",
        "HttpResponse": "Binary-safe HTTP/1.1 response with constructors (`text`, `json`, `html`, `bytes`, `redirect`, `chunked`, `sse`, `file_for_request`).",
        "HttpServerConfig": "DoS-hardening configuration controlling max header/body bytes, read/write/keep-alive timeouts, max requests per connection, and worker concurrency.",
        "HttpConnection": "Persistent keep-alive HTTP/HTTPS client connection reusing one `TcpStream` or `TlsStream` across multiple requests.",
        "HttpClient": "High-level HTTP/HTTPS client supporting timeouts, safe redirects, default headers, custom `TlsConfig`, automatic gzip/deflate, and multipart uploads.",
        "HttpRouteMatch": "Result of matching a method and path against `HttpRouter`, carrying extracted `:param` and `*wild` values.",
        "HttpRouter": "First-class HTTP router supporting `:param`/`*wild` patterns, closure handlers (`get!`, `post!`, etc.), `use_before!`/`use_after!` middleware, `405 Allow`, and `HEAD` fallback.",
        "StatefulRouter": "Generic `StatefulRouter[S]` passing typed application state `S` into every route handler (`Fn(HttpRequest, S) -> HttpResponse`) and middleware cleanly under MVS.",
        "HttpServer": "RAII HTTP/1.1 server over `TcpListener` supporting single-shot, bounded, concurrent, and `serve_until!` graceful shutdown loops.",
        "HttpsServer": "RAII HTTPS server combining `TcpListener` with a shared `TlsAcceptor` (`SSL_CTX`) and full `HttpServerConfig` hardening."
      },
      "fnDocs": {
        "status_class": "Formally verified total kernel mapping an HTTP status code to its class (`1`..`5`, or `0` if out of range).",
        "clamp_redirects": "Formally verified kernel clamping maximum redirect hops safely to prevent infinite redirect loops.",
        "get": "Convenience one-shot HTTP/HTTPS `GET` request returning `Result[HttpResponse, IoError]`.",
        "get_json": "One-shot HTTP/HTTPS `GET` with `Accept: application/json` that parses the response body directly into a `ValueArena` (`Result[ValueArena, IoError]`).",
        "post": "Convenience one-shot HTTP/HTTPS `POST` request with `content_type` and string `body`.",
        "parse_multipart": "Parses a binary `multipart/form-data` payload using the boundary from `Content-Type`.",
        "bearer_auth": "Formats a `Bearer <token>` HTTP `Authorization` header value.",
        "set_cookie": "Builds a properly formatted `Set-Cookie` header with path, `Max-Age`, `HttpOnly`, and `Secure` attributes.",
        "HttpClient#new": "Creates a configured `HttpClient` with sensible timeouts, redirect cap, and automatic gzip/deflate decompression.",
        "HttpClient#get": "Executes a `GET` request against `target_url` (HTTP or HTTPS) following safe redirects.",
        "HttpClient#post": "Executes a `POST` request with `content_type` and `body`.",
        "HttpClient#post_multipart_builder": "Uploads a `MultipartBuilder` payload to `target_url` with the matching boundary header.",
        "HttpConnection#get!": "Issues a `GET` request over an already-open persistent keep-alive connection.",
        "HttpRouter#get!": "Registers a `GET` route pattern (`:param` / `*wild`) handled by a `Fn(HttpRequest) -> HttpResponse` closure or block.",
        "HttpRouter#use_before!": "Registers pre-dispatch middleware that may short-circuit a request by returning `Some(HttpResponse)`.",
        "HttpRouter#use_after!": "Registers post-dispatch middleware transforming `(req, resp)` before serialization (e.g. CORS or logging headers).",
        "HttpServer#bind_with_config": "Binds an `HttpServer` with explicit `HttpServerConfig` DoS limits and timeouts.",
        "HttpServer#serve_until!": "Serves requests until `stop_flag: AtomicBool` is set, enabling clean graceful shutdown.",
        "HttpsServer#bind_pem": "Binds an HTTPS server directly from PEM certificate and private key paths."
      },
      "examples": [
        {
          "title": "REST API Router with Auth Middleware & Graceful HttpServer",
          "caption": "Wires `HttpRouter` with `use_before!` bearer authentication, `use_after!` security headers, `:id` route parameters, and `HttpServerConfig`.",
          "code": "import std.net.http\nimport std.sync.atomic\nimport std.error\n\ndef build_api_router -> HttpRouter\n  router = HttpRouter.new\n\n  router.use_before! do |req|\n    if req.path.as_str.starts_with?(\"/api/\") && req.header(\"Authorization\").empty?\n      Some(HttpResponse.json(401, \"{\\\"error\\\":\\\"missing token\\\"}\"))\n    else\n      None\n    end\n  end\n\n  router.use_after! do |_req, res|\n    res.with_header(\"X-Content-Type-Options\", \"nosniff\")\n  end\n\n  router.get!(\"/health\") do |_req|\n    HttpResponse.json(200, \"{\\\"status\\\":\\\"ok\\\"}\")\n  end\n\n  router.get!(\"/api/users/:id\") do |req|\n    uid = req.param(\"id\")\n    HttpResponse.json(200, \"{\\\"id\\\":\\\"#{uid}\\\",\\\"role\\\":\\\"member\\\"}\")\n  end\n\n  router\nend\n\ndef run_api_server(stop: AtomicBool) -> Result[Int64, IoError]\n  cfg = HttpServerConfig.default\n  cfg.with_max_body_bytes!(1_048_576)\n  cfg.with_read_timeout!(5_000)\n\n  srv = try HttpServer.bind_with_config(\"127.0.0.1\", 8080, cfg)\n  srv.serve_until!(build_api_router, stop)\nend"
        },
        {
          "title": "HTTPS Client with Bearer Auth & Multipart File Upload",
          "caption": "Configures `HttpClient` with a timeout and bearer token, builds a `MultipartBuilder` upload, and checks response status class.",
          "code": "import std.net.http\nimport std.error\n\ndef upload_report(endpoint: StrView, token: StrView, csv_body: StrView) -> Result[String, IoError]\n  client = HttpClient.new\n  client.with_timeout!(10_000)\n  client.with_max_redirects!(3)\n  client.set_header!(\"Authorization\", http.bearer_auth(token).as_str)\n\n  mb = MultipartBuilder.new\n  mb.field!(\"environment\", \"production\")\n  mb.file!(\"report\", \"metrics.csv\", \"text/csv\", csv_body)\n\n  res = try client.post_multipart_builder(endpoint, mb)\n  cls = http.status_class(res.status)\n  puts \"status=#{res.status} (#{http.status_text(res.status)}) class=#{cls}xx\"\n  Ok(res.body_str)\nend"
        }
      ],
      "snippet": "import std.net.http\nimport std.sync.atomic\nimport std.error\n\ndef build_api_router -> HttpRouter\n  router = HttpRouter.new\n\n  router.use_before! do |req|\n    if req.path.as_str.starts_with?(\"/api/\") && req.header(\"Authorization\").empty?\n      Some(HttpResponse.json(401, \"{\\\"error\\\":\\\"missing token\\\"}\"))\n    else\n      None\n    end\n  end\n\n  router.use_after! do |_req, res|\n    res.with_header(\"X-Content-Type-Options\", \"nosniff\")\n  end\n\n  router.get!(\"/health\") do |_req|\n    HttpResponse.json(200, \"{\\\"status\\\":\\\"ok\\\"}\")\n  end\n\n  router.get!(\"/api/users/:id\") do |req|\n    uid = req.param(\"id\")\n    HttpResponse.json(200, \"{\\\"id\\\":\\\"#{uid}\\\",\\\"role\\\":\\\"member\\\"}\")\n  end\n\n  router\nend\n\ndef run_api_server(stop: AtomicBool) -> Result[Int64, IoError]\n  cfg = HttpServerConfig.default\n  cfg.with_max_body_bytes!(1_048_576)\n  cfg.with_read_timeout!(5_000)\n\n  srv = try HttpServer.bind_with_config(\"127.0.0.1\", 8080, cfg)\n  srv.serve_until!(build_api_router, stop)\nend"
    },
    {
      "name": "std.net.ws",
      "domain": "net",
      "sourceFile": "std/net/ws.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RFC 6455 WebSocket handshake, masking, framing codec, and generic stream I/O for ws:// and wss://.",
      "summary": "Implements RFC 6455 WebSocket HTTP upgrade handshakes, client/server frame constructors (`text_frame`, `binary_frame`, `ping_frame`, `pong_frame`, `close_frame`), wire encoding/decoding, and generic `write_frame!` / `read_frame!` I/O over any `Reader`/`Writer` stream.",
      "why": "Full-duplex real-time messaging requires exact RFC 6455 handshake key derivation, 16/64-bit extended payload framing, client-to-server XOR masking, and ping/pong/close control handling across both plaintext `ws://` and TLS-encrypted `wss://` transports.",
      "when": "Import `std.net.ws` when building real-time dashboards, chat servers, market-data feeds, or bidirectional RPC streams over `TcpStream` (`ws://`), `TlsStream` (`wss://`), or in-memory `Cursor` buffers for protocol testing.",
      "how": "Reuses `std.crypto.sha1` and `std.crypto.encoding.base64_encode` for `accept_key` (zero duplicated SHA-1 code). Generic `write_frame![W: Writer]` and `read_frame![R: Reader]` work identically over `TcpStream`, `TlsStream`, and `Cursor` with unified `Result[_, IoError]` error reporting; `header_len` is formally verified to compute exact 2- to 14-byte RFC 6455 frame header lengths.",
      "types": [
        "WsMaskKey",
        "WsFrame"
      ],
      "functions": [
        "header_len",
        "accept_key",
        "handshake_request",
        "handshake_response",
        "mask_key",
        "text_frame",
        "binary_frame",
        "ping_frame",
        "pong_frame",
        "close_frame",
        "encode_frame",
        "decode_frame",
        "write_frame!",
        "read_frame!"
      ],
      "typeDocs": {
        "WsMaskKey": "4-byte RFC 6455 masking key (`k0`..`k3`) applied to client-to-server frames (or `WsMaskKey.none` for unmasked server frames).",
        "WsFrame": "Decoded or outgoing WebSocket frame containing `fin`, `opcode`, `masked`, `mask_key`, and raw `payload: Array[UInt8]`."
      },
      "fnDocs": {
        "header_len": "Formally verified total kernel computing the exact RFC 6455 wire header size (2–14 bytes) from `payload_len` and `masked`.",
        "accept_key": "Computes the RFC 6455 `Sec-WebSocket-Accept` value from a client's `Sec-WebSocket-Key` using SHA-1 and Base64.",
        "handshake_request": "Formats an HTTP/1.1 `Upgrade: websocket` client handshake request for `host`, `path`, and `client_key`.",
        "handshake_response": "Formats the `101 Switching Protocols` server handshake response for `client_key`.",
        "mask_key": "Constructs a 4-byte `WsMaskKey` from four random bytes (required on all client-sent frames).",
        "text_frame": "Creates a finished `OP_TEXT` WebSocket frame carrying UTF-8 text.",
        "binary_frame": "Creates a finished `OP_BINARY` WebSocket frame carrying raw binary bytes.",
        "ping_frame": "Creates an `OP_PING` heartbeat control frame.",
        "pong_frame": "Creates an `OP_PONG` heartbeat response frame echoing the ping payload.",
        "close_frame": "Creates an `OP_CLOSE` control frame with a 16-bit status code (e.g. `CLOSE_NORMAL`) and UTF-8 reason.",
        "encode_frame": "Serializes a `WsFrame` into its RFC 6455 wire byte representation, applying XOR masking when `masked` is true.",
        "decode_frame": "Decodes a `WsFrame` starting at `offset` in `buf`, returning `(WsFrame, bytes_consumed)`.",
        "write_frame!": "Generic stream writer encoding and writing a `WsFrame` to any `W: Writer` (`TcpStream`, `TlsStream`, `Cursor`).",
        "read_frame!": "Generic stream reader reading and decoding the next `WsFrame` from any `R: Reader`.",
        "WsFrame#payload_str": "Decodes the frame's byte payload as an owned UTF-8 `String`.",
        "WsFrame#close_code": "Extracts the big-endian 16-bit close status code from an `OP_CLOSE` frame payload."
      },
      "examples": [
        {
          "title": "Client WebSocket Handshake & Masked Frame Exchange",
          "caption": "Generates a random 16-byte client key and 4-byte mask from `std.crypto.rand`, builds the RFC 6455 upgrade request, and exchanges masked frames over a generic stream.",
          "code": "import std.net.ws\nimport std.crypto.rand\nimport std.crypto.encoding\nimport std.io\nimport std.error\n\ndef ws_client_roundtrip -> Result[String, IoError]\n  key_raw = rand.csprng_bytes(16)\n  client_key = encoding.base64_encode(key_raw.as_bytes)\n  req_http = ws.handshake_request(\"stream.example.com\", \"/live\", client_key.as_str)\n  expected_accept = ws.accept_key(client_key.as_str)\n\n  m = rand.csprng_bytes(4)\n  mk = ws.mask_key(m[0], m[1], m[2], m[3])\n  out_frame = ws.text_frame(\"{\\\"subscribe\\\":\\\"BTC-USD\\\"}\", true, mk)\n\n  # Same write_frame!/read_frame! API works on TcpStream, TlsStream, or Cursor\n  wire = Cursor.new\n  try ws.write_frame!(mut wire, out_frame)\n  wire.rewind!\n  got = try ws.read_frame!(mut wire)\n\n  puts \"req_bytes=#{req_http.size} accept=#{expected_accept} payload=#{got.payload_str}\"\n  Ok(got.payload_str)\nend"
        },
        {
          "title": "Server Control Frame Dispatcher (Ping/Pong & Close)",
          "caption": "Handles incoming WebSocket opcodes on any `Reader + Writer` stream, replying to pings with unmasked pongs and acknowledging clean closes.",
          "code": "import std.net.ws\nimport std.io\nimport std.error\n\ndef handle_ws_frame![S: Reader + Writer](mut stream: S) -> Result[Bool, IoError]\n  frame = try ws.read_frame!(mut stream)\n\n  if frame.opcode == ws.OP_PING\n    pong = ws.pong_frame(frame.payload_str.as_str, false, WsMaskKey.none)\n    try ws.write_frame!(mut stream, pong)\n    Ok(true)\n  elsif frame.opcode == ws.OP_CLOSE\n    code = frame.close_code\n    ack = ws.close_frame(ws.CLOSE_NORMAL, \"bye\", false, WsMaskKey.none)\n    try ws.write_frame!(mut stream, ack)\n    puts \"peer closed cleanly with code=#{code}\"\n    Ok(false)\n  else\n    puts \"opcode=#{frame.opcode} bytes=#{frame.payload.size} hdr=#{ws.header_len(frame.payload.size.to_int, frame.masked)}\"\n    Ok(true)\n  end\nend"
        }
      ],
      "snippet": "import std.net.ws\nimport std.crypto.rand\nimport std.crypto.encoding\nimport std.io\nimport std.error\n\ndef ws_client_roundtrip -> Result[String, IoError]\n  key_raw = rand.csprng_bytes(16)\n  client_key = encoding.base64_encode(key_raw.as_bytes)\n  req_http = ws.handshake_request(\"stream.example.com\", \"/live\", client_key.as_str)\n  expected_accept = ws.accept_key(client_key.as_str)\n\n  m = rand.csprng_bytes(4)\n  mk = ws.mask_key(m[0], m[1], m[2], m[3])\n  out_frame = ws.text_frame(\"{\\\"subscribe\\\":\\\"BTC-USD\\\"}\", true, mk)\n\n  # Same write_frame!/read_frame! API works on TcpStream, TlsStream, or Cursor\n  wire = Cursor.new\n  try ws.write_frame!(mut wire, out_frame)\n  wire.rewind!\n  got = try ws.read_frame!(mut wire)\n\n  puts \"req_bytes=#{req_http.size} accept=#{expected_accept} payload=#{got.payload_str}\"\n  Ok(got.payload_str)\nend"
    },
    {
      "name": "std.data.value",
      "domain": "data",
      "sourceFile": "std/data/value.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Unified O(1) indexed ValueArena DOM shared by JSON, TOML, and YAML parsers without reference cycles.",
      "summary": "Provides the shared `ValueArena` document object model (`ValueKind`, `ValueNode`, `ValueArena`) used by `std.data.json`, `std.data.toml`, and `std.data.yaml` to build, inspect, and convert structured data trees in contiguous memory.",
      "why": "Recursive pointer-based DOM trees scatter small allocations across the heap, complicate ownership under Mutable Value Semantics, and duplicate data structures across JSON, TOML, and YAML parsers. `ValueArena` replaces heap pointer graphs with a flat array of `Int64`-indexed nodes so every structured format shares one cycle-free representation.",
      "when": "Import `std.data.value` when you need to construct dynamic documents programmatically, traverse or transform parsed JSON/TOML/YAML trees uniformly, or transcode between formats. If you only need one or two fields from a raw JSON, TOML, or YAML string, prefer the zero-DOM query helpers in the corresponding format module.",
      "how": "All nodes live in a single contiguous `Array[ValueNode]` addressed by `Int64` node IDs, with formally verified bounds helpers (`arena_valid_id?`, `arena_next_id`). Each `ValueKind::Object` node maintains both an ordered `obj_keys` list and a hash `Map[String, Int64]` (`obj_map`) for O(1) field lookup, while `path` splits dot-separated segments to traverse nested objects and numeric array indices in one call.",
      "types": [
        "ValueKind",
        "ValueNode",
        "ValueArena"
      ],
      "functions": [
        "arena_valid_id?",
        "arena_next_id"
      ],
      "typeDocs": {
        "ValueKind": "Algebraic discriminant enum classifying each arena node as `Null`, `Bool`, `Int`, `Float`, `Str`, `Array`, or `Object`.",
        "ValueNode": "Contiguous storage cell inside `ValueArena` holding a `ValueKind` tag, scalar payload, array child indices, and O(1) object key map.",
        "ValueArena": "Cycle-free, `Int64`-indexed document arena storing structured data trees shared across JSON, TOML, and YAML."
      },
      "fnDocs": {
        "arena_valid_id?": "Formally verified predicate checking that `id` is within `[0, count)` for safe arena indexing.",
        "arena_next_id": "Formally verified helper returning the next non-negative node ID before overflow.",
        "ValueKind#equals?": "Compares two `ValueKind` tags for equality (`Equatable`).",
        "ValueKind#to_s": "Returns the canonical human-readable name of a `ValueKind` variant (`Printable`).",
        "ValueArena.new": "Creates an empty `ValueArena` with default capacity and no root node set.",
        "ValueArena.with_capacity": "Pre-allocates an empty `ValueArena` sized for `n` nodes to avoid repeated reallocations.",
        "ValueArena#size": "Returns the total number of nodes currently stored in the arena.",
        "ValueArena#empty?": "Returns `true` if the arena contains zero nodes.",
        "ValueArena#set_root!": "Sets the root node ID of the document tree.",
        "ValueArena#add_null!": "Appends a `ValueKind::Null` node and returns its `Int64` node ID.",
        "ValueArena#add_bool!": "Appends a boolean node and returns its `Int64` node ID.",
        "ValueArena#add_int!": "Appends a 64-bit signed integer node and returns its `Int64` node ID.",
        "ValueArena#add_float!": "Appends a 64-bit floating-point node and returns its `Int64` node ID.",
        "ValueArena#add_str!": "Appends a string node copied from a `StrView` and returns its `Int64` node ID.",
        "ValueArena#add_array!": "Appends an empty array container node and returns its `Int64` node ID.",
        "ValueArena#add_object!": "Appends an empty object container node and returns its `Int64` node ID.",
        "ValueArena#array_push!": "Appends `child_id` to the end of the array node identified by `arr_id`.",
        "ValueArena#object_set!": "Inserts or updates `key` with `val_id` on the object node `obj_id` in O(1) average time.",
        "ValueArena#obj_set_str!": "Convenience helper appending a string node and binding `key` on `obj_id` in one call (used by `#[derive(Serialize)]`).",
        "ValueArena#obj_set_int!": "Convenience helper appending an `Int64` node and binding `key` on `obj_id` in one call.",
        "ValueArena#obj_set_float!": "Convenience helper appending a `Float64` node and binding `key` on `obj_id` in one call.",
        "ValueArena#obj_set_bool!": "Convenience helper appending a `Bool` node and binding `key` on `obj_id` in one call.",
        "ValueArena#obj_set_null!": "Convenience helper appending a `Null` node and binding `key` on `obj_id` in one call.",
        "ValueArena#obj_get_str": "Looks up `key` on `obj_id` and returns `Option[String]` (used by `#[derive(Deserialize)]`).",
        "ValueArena#obj_get_int": "Looks up `key` on `obj_id` and returns `Option[Int64]`.",
        "ValueArena#obj_get_float": "Looks up `key` on `obj_id` and returns `Option[Float64]`.",
        "ValueArena#obj_get_bool": "Looks up `key` on `obj_id` and returns `Option[Bool]`.",
        "ValueArena#kind": "Returns the `ValueKind` tag of node `id` (or `ValueKind::Null` if out of bounds).",
        "ValueArena#is_null?": "Returns `true` if node `id` has kind `ValueKind::Null` or is out of bounds.",
        "ValueArena#as_bool": "Extracts `Some(Bool)` if node `id` is a boolean, or `None` otherwise.",
        "ValueArena#as_int": "Extracts `Some(Int64)` if node `id` is an integer, or `None` otherwise.",
        "ValueArena#as_float": "Extracts `Some(Float64)` if node `id` is a float, or `None` otherwise.",
        "ValueArena#as_number": "Extracts `Some(Float64)` from either a `Float` or `Int` node, widening integers automatically.",
        "ValueArena#as_str": "Returns a zero-copy `Option[StrView]` slice referencing the string stored in node `id`.",
        "ValueArena#array_len": "Returns the number of elements in array node `id`, or `0` if not an array.",
        "ValueArena#array_at": "Returns `Some(child_id)` for element `idx` of array node `id`, or `None` if out of bounds.",
        "ValueArena#object_len": "Returns the number of key-value pairs in object node `id`, or `0` if not an object.",
        "ValueArena#object_get": "Performs an O(1) lookup for `key` on object node `id`, returning `Option[Int64]`.",
        "ValueArena#object_has?": "Returns `true` if object node `id` contains `key`.",
        "ValueArena#object_keys": "Returns the ordered list of keys stored in object node `id`.",
        "ValueArena#path": "Traverses a dot-separated path (e.g. `\"db.replicas.0\"`) starting at node `id` and returns the target node ID."
      },
      "examples": [
        {
          "title": "Build and Traverse a Nested Service Configuration",
          "caption": "Constructs an in-memory configuration tree inside a pre-sized ValueArena and queries deeply nested fields and array elements via dot paths.",
          "code": "import std.data.value\n\ndef build_service_config\n  arena = ValueArena.with_capacity(12)\n  root = arena.add_object!\n  db = arena.add_object!\n  replicas = arena.add_array!\n\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.11:5432\"))\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.12:5432\"))\n  arena.object_set!(db, \"primary\", arena.add_str!(\"10.0.1.10:5432\"))\n  arena.object_set!(db, \"pool_max\", arena.add_int!(32))\n  arena.object_set!(db, \"replicas\", replicas)\n  arena.object_set!(root, \"db\", db)\n  arena.set_root!(root)\n\n  if max_id = arena.path(arena.root, \"db.pool_max\")\n    puts \"pool_max=#{arena.as_int(max_id) ?? 0}\"\n  end\n  if rep_id = arena.path(arena.root, \"db.replicas\")\n    n = arena.array_len(rep_id)\n    if first_id = arena.array_at(rep_id, 0)\n      puts \"replicas=#{n} first=#{arena.as_str(first_id) ?? \"\"}\"\n    end\n  end\nend"
        },
        {
          "title": "Format-Agnostic Inspection & Cross-Format Transcoding",
          "caption": "Parses JSON into the shared ValueArena, inspects object keys and ValueKind tags uniformly, and re-serializes the exact same DOM to YAML.",
          "code": "import std.data.value\nimport std.data.json\nimport std.data.yaml\nimport std.error\n\ndef json_to_yaml_with_audit(raw_json: StrView) -> Result[String, ParseError]\n  arena = try json.parse(raw_json)\n  keys = arena.object_keys(arena.root)\n  for k in keys\n    if id = arena.object_get(arena.root, k)\n      k_name = arena.kind(id).to_s\n      puts \"field=#{k} kind=#{k_name}\"\n    end\n  end\n  # Zero intermediate conversion: yaml.stringify reads the same ValueArena directly\n  Ok(yaml.stringify(arena))\nend"
        }
      ],
      "snippet": "import std.data.value\n\ndef build_service_config\n  arena = ValueArena.with_capacity(12)\n  root = arena.add_object!\n  db = arena.add_object!\n  replicas = arena.add_array!\n\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.11:5432\"))\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.12:5432\"))\n  arena.object_set!(db, \"primary\", arena.add_str!(\"10.0.1.10:5432\"))\n  arena.object_set!(db, \"pool_max\", arena.add_int!(32))\n  arena.object_set!(db, \"replicas\", replicas)\n  arena.object_set!(root, \"db\", db)\n  arena.set_root!(root)\n\n  if max_id = arena.path(arena.root, \"db.pool_max\")\n    puts \"pool_max=#{arena.as_int(max_id) ?? 0}\"\n  end\n  if rep_id = arena.path(arena.root, \"db.replicas\")\n    n = arena.array_len(rep_id)\n    if first_id = arena.array_at(rep_id, 0)\n      puts \"replicas=#{n} first=#{arena.as_str(first_id) ?? \"\"}\"\n    end\n  end\nend"
    },
    {
      "name": "std.data.json",
      "domain": "data",
      "sourceFile": "std/data/json.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Strict RFC 8259 JSON parser, ValueArena serializer, RFC 6901 pointer queries, and linear builders.",
      "summary": "Implements a strict RFC 8259 JSON validator, `ValueArena` DOM parser and compact/pretty serializer, zero-DOM query helpers (including RFC 6901 JSON Pointer), and linear-write `JsonBuilder` and `JsonArrayBuilder`.",
      "why": "Network APIs and telemetry pipelines need both strict RFC 8259 validation with precise error locations and low-overhead serialization or field extraction without building intermediate DOMs when only a handful of keys are inspected.",
      "when": "Use `json.parse` when you need full document validation, repeated lookups, or format conversion via `ValueArena`. Use `get_str`/`get_i64`/`pointer` to extract a few fields straight from a raw JSON payload without allocating a DOM, and `JsonBuilder`/`JsonArrayBuilder` to emit escaped JSON responses linearly.",
      "how": "The parser enforces RFC 8259 grammar (rejecting trailing commas, unescaped control bytes, and invalid numbers) and decodes UTF-16 surrogate pairs through formally verified kernels (`json_hex_val`, `json_surrogate_codepoint`). Direct helpers scan `StrView` slices in place with zero DOM allocation, while builders append directly into a single `String` buffer with RFC 8259 string escaping.",
      "types": [
        "JsonBuilder",
        "JsonArrayBuilder"
      ],
      "functions": [
        "json_hex_val",
        "json_surrogate_codepoint",
        "unescape",
        "write_escaped!",
        "escape",
        "valid?",
        "parse",
        "validate",
        "stringify_node",
        "stringify",
        "stringify_node_pretty",
        "stringify_pretty",
        "value_type",
        "get_raw",
        "has?",
        "is_null?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "keys",
        "path_raw",
        "array_len",
        "array_get",
        "minify",
        "pretty",
        "pointer"
      ],
      "typeDocs": {
        "JsonBuilder": "Linear-write JSON object serializer that tracks comma separators and escapes string values automatically into a `String` buffer.",
        "JsonArrayBuilder": "Linear-write JSON array serializer supporting typed primitives, nulls, and pre-formatted raw JSON elements."
      },
      "fnDocs": {
        "json_hex_val": "Formally verified kernel converting an ASCII hex byte into its `0..=15` nibble value (or `-1` if invalid).",
        "json_surrogate_codepoint": "Formally verified kernel combining UTF-16 high and low surrogates into a valid Unicode scalar in `U+10000..=U+10FFFF`.",
        "parse": "Strictly parses an RFC 8259 JSON document into a `ValueArena`, returning `ParseError` with source offset on failure.",
        "validate": "Validates RFC 8259 syntax without retaining a DOM, returning `Ok(Unit)` or a `ParseError`.",
        "valid?": "Boolean shorthand returning `true` if `raw` is strictly valid RFC 8259 JSON.",
        "stringify": "Serializes a `ValueArena` document into compact single-line JSON.",
        "stringify_pretty": "Serializes a `ValueArena` document into indented, human-readable JSON with `indent` spaces per level.",
        "stringify_node": "Serializes a single `ValueArena` subtree rooted at `id` into compact JSON.",
        "escape": "Escapes control characters, quotes, and backslashes in `val` for safe embedding in a JSON string literal.",
        "unescape": "Decodes JSON string escape sequences (including `\\uXXXX` and surrogate pairs) into UTF-8.",
        "get_raw": "Scans a raw JSON object `StrView` for `key` and returns its raw value slice without allocating a DOM.",
        "get_str": "Extracts and unescapes a string property `key` directly from a raw JSON object.",
        "get_i64": "Extracts an `Int64` property `key` directly from a raw JSON object.",
        "get_f64": "Extracts a `Float64` property `key` directly from a raw JSON object.",
        "get_bool": "Extracts a `Bool` property `key` directly from a raw JSON object.",
        "pointer": "Evaluates an RFC 6901 JSON Pointer (such as `\"/items/0/price\"`) against a raw JSON string.",
        "path_raw": "Evaluates a dot-separated path against a raw JSON document and returns the raw `StrView` slice.",
        "minify": "Strips insignificant whitespace outside JSON strings to produce compact JSON.",
        "pretty": "Re-formats raw JSON text with `indent`-space indentation.",
        "JsonBuilder.object": "Starts a new JSON object builder initialized with `{`.",
        "JsonBuilder#kv_str!": "Appends a properly escaped string field `\"key\": \"val\"` to the object.",
        "JsonBuilder#kv_i64!": "Appends a 64-bit integer field to the object.",
        "JsonBuilder#kv_f64!": "Appends a floating-point field to the object.",
        "JsonBuilder#kv_bool!": "Appends a boolean field to the object.",
        "JsonBuilder#kv_null!": "Appends a `null` field to the object.",
        "JsonBuilder#kv_raw!": "Appends a key paired with a pre-serialized raw JSON value (such as a nested object or array).",
        "JsonBuilder#finish_object!": "Closes the object with `}` and returns the finished JSON `String`.",
        "JsonArrayBuilder.new": "Starts a new JSON array builder initialized with `[`.",
        "JsonArrayBuilder#push_str!": "Appends an escaped JSON string element to the array.",
        "JsonArrayBuilder#push_raw!": "Appends a pre-serialized raw JSON object or array element.",
        "JsonArrayBuilder#finish!": "Closes the array with `]` and returns the finished JSON `String`."
      },
      "examples": [
        {
          "title": "Validate & Query a Webhook Payload with JSON Pointer",
          "caption": "Validates incoming JSON, reads nested fields via RFC 6901 JSON Pointer without building a DOM, and formats the parsed ValueArena for logging.",
          "code": "import std.data.json\nimport std.error\n\ndef inspect_webhook(payload: StrView) -> Result[String, ParseError]\n  try json.validate(payload)\n  event_type = json.get_str(payload, \"event\") ?? \"unknown\"\n  amount_raw = json.pointer(payload, \"/data/charge/amount\") ?? \"0\"\n  currency   = json.pointer(payload, \"/data/charge/currency\") ?? \"\\\"USD\\\"\"\n\n  puts \"event=#{event_type} amount=#{amount_raw} currency=#{currency}\"\n  arena = try json.parse(payload)\n  Ok(json.stringify_pretty(arena, 2))\nend"
        },
        {
          "title": "Build a Nested API Response with JsonBuilder",
          "caption": "Assembles a JSON array of tags with JsonArrayBuilder, embeds it via kv_raw! into a JsonBuilder object, and emits compact JSON.",
          "code": "import std.data.json\n\ndef build_status_response(service: StrView, uptime_s: Int64, ok: Bool) -> String\n  tags = JsonArrayBuilder.new\n  tags.push_str!(\"v1\")\n  tags.push_str!(\"eu-west\")\n  tags.push_str!(\"no-gc\")\n  tags_json = tags.finish!\n\n  jb = JsonBuilder.object\n  jb.kv_str!(\"service\", service)\n  jb.kv_bool!(\"healthy\", ok)\n  jb.kv_i64!(\"uptime_sec\", uptime_s)\n  jb.kv_f64!(\"load_avg\", 0.42)\n  jb.kv_raw!(\"tags\", tags_json)\n  jb.finish_object!\nend"
        }
      ],
      "snippet": "import std.data.json\nimport std.error\n\ndef inspect_webhook(payload: StrView) -> Result[String, ParseError]\n  try json.validate(payload)\n  event_type = json.get_str(payload, \"event\") ?? \"unknown\"\n  amount_raw = json.pointer(payload, \"/data/charge/amount\") ?? \"0\"\n  currency   = json.pointer(payload, \"/data/charge/currency\") ?? \"\\\"USD\\\"\"\n\n  puts \"event=#{event_type} amount=#{amount_raw} currency=#{currency}\"\n  arena = try json.parse(payload)\n  Ok(json.stringify_pretty(arena, 2))\nend"
    },
    {
      "name": "std.data.toml",
      "domain": "data",
      "sourceFile": "std/data/toml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "TOML parser into ValueArena, serializer, table and array-of-tables queries, and TomlBuilder.",
      "summary": "Provides a TOML configuration parser targeting `ValueArena`, a `stringify` serializer, fast direct table/key and `[[array_of_tables]]` query helpers, and an ergonomic `TomlBuilder`.",
      "why": "Human-authored manifests such as `demantoid.toml`, build profiles, and service configs favor comments, typed scalars, and section headers over JSON's strict punctuation. `std.data.toml` parses TOML directly into the shared `ValueArena` while also offering one-line queries for quick config reads.",
      "when": "Use `std.data.toml` for project manifests, CLI configuration files, and typed settings with tables or `[[item]]` lists. Choose `std.data.envfile` for flat `.env` or legacy `.ini` files, or `std.data.yaml` when interoperating with Kubernetes/CI YAML manifests.",
      "how": "Verified bare-key classification (`toml_bare_key_byte?`) and nesting-depth bounds (`toml_depth_allowed?`) guard the parser against malformed keys and pathological recursion. Parsed documents populate `ValueArena` nodes directly for cross-format compatibility, while direct helpers (`get_str`, `get_i64`, `array_table_get_str`) scan the `StrView` without constructing a full tree.",
      "types": [
        "TomlBuilder"
      ],
      "functions": [
        "toml_bare_key_byte?",
        "toml_depth_allowed?",
        "parse",
        "stringify",
        "get_raw",
        "has?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "get_array",
        "tables",
        "keys",
        "array_table_count",
        "array_table_get_str",
        "array_table_get_i64"
      ],
      "typeDocs": {
        "TomlBuilder": "Fluent TOML document generator that emits comments, `[table]` headers, and typed key-value entries into a `String`."
      },
      "fnDocs": {
        "toml_bare_key_byte?": "Formally verified predicate checking whether a byte is valid in a TOML bare key (`A-Za-z0-9_-`).",
        "toml_depth_allowed?": "Formally verified guard enforcing maximum inline table/array nesting depth.",
        "parse": "Parses a TOML document into a `ValueArena`, returning `ParseError` on syntax errors.",
        "stringify": "Serializes a `ValueArena` document into TOML text with table headers and typed values.",
        "get_raw": "Looks up the raw `StrView` value of `key` under `[table]` without building a DOM.",
        "has?": "Returns `true` if `key` exists under `[table]` (pass `\"\"` for top-level keys).",
        "get_str": "Reads and unquotes a string `key` from `[table]`.",
        "get_i64": "Reads a 64-bit integer `key` from `[table]`.",
        "get_f64": "Reads a floating-point `key` from `[table]`.",
        "get_bool": "Reads a boolean `key` from `[table]`.",
        "get_array": "Reads a string array `key` from `[table]` as `Array[String]`.",
        "tables": "Lists all `[table]` section names declared in the TOML document.",
        "keys": "Lists all keys defined within a given `[table]`.",
        "array_table_count": "Counts how many `[[table_name]]` array-of-tables entries appear in the document.",
        "array_table_get_str": "Reads string `key` from entry `idx` of a `[[table_name]]` array of tables.",
        "array_table_get_i64": "Reads `Int64` `key` from entry `idx` of a `[[table_name]]` array of tables.",
        "TomlBuilder.new": "Creates an empty `TomlBuilder`.",
        "TomlBuilder#table!": "Emits a `[name]` table header.",
        "TomlBuilder#comment!": "Emits a `# text` comment line.",
        "TomlBuilder#set_str!": "Emits a quoted string `key = \"val\"` entry.",
        "TomlBuilder#set_i64!": "Emits an integer `key = val` entry.",
        "TomlBuilder#set_f64!": "Emits a floating-point `key = val` entry.",
        "TomlBuilder#set_bool!": "Emits a boolean `key = true/false` entry.",
        "TomlBuilder#build!": "Returns the assembled TOML document as a `String`."
      },
      "examples": [
        {
          "title": "Read a Project Manifest and [[target]] Entries",
          "caption": "Extracts typed package settings, feature arrays, and repeated [[target]] array-of-tables entries directly from a TOML manifest.",
          "code": "import std.data.toml\n\ndef read_manifest(raw: StrView)\n  pkg_name = toml.get_str(raw, \"package\", \"name\") ?? \"unnamed\"\n  opt_lvl  = toml.get_i64(raw, \"build\", \"opt_level\") ?? 2\n  lto      = toml.get_bool(raw, \"build\", \"lto\") ?? false\n  features = toml.get_array(raw, \"package\", \"features\")\n\n  puts \"pkg=#{pkg_name} opt=#{opt_lvl} lto=#{lto} features=#{features.size}\"\n  n_targets = toml.array_table_count(raw, \"target\")\n  for i in 0...n_targets\n    arch = toml.array_table_get_str(raw, \"target\", i, \"arch\") ?? \"host\"\n    jobs = toml.array_table_get_i64(raw, \"target\", i, \"jobs\") ?? 4\n    puts \"  target[#{i}]: arch=#{arch} jobs=#{jobs}\"\n  end\nend"
        },
        {
          "title": "Generate and Round-Trip Config via TomlBuilder",
          "caption": "Builds a commented server configuration with TomlBuilder, validates it by parsing into ValueArena, and prints all discovered tables.",
          "code": "import std.data.toml\nimport std.error\n\ndef create_default_config -> Result[String, ParseError]\n  tb = TomlBuilder.new\n  tb.comment!(\"Generated by Demantoid service bootstrap\")\n  tb.table!(\"server\")\n  tb.set_str!(\"bind\", \"0.0.0.0:8080\")\n  tb.set_i64!(\"workers\", 8)\n  tb.set_bool!(\"tls_enabled\", true)\n  tb.table!(\"limits\")\n  tb.set_f64!(\"timeout_sec\", 15.5)\n  raw = tb.build!\n\n  arena = try toml.parse(raw)\n  puts \"tables=#{toml.tables(raw).size} nodes=#{arena.size}\"\n  Ok(toml.stringify(arena))\nend"
        }
      ],
      "snippet": "import std.data.toml\n\ndef read_manifest(raw: StrView)\n  pkg_name = toml.get_str(raw, \"package\", \"name\") ?? \"unnamed\"\n  opt_lvl  = toml.get_i64(raw, \"build\", \"opt_level\") ?? 2\n  lto      = toml.get_bool(raw, \"build\", \"lto\") ?? false\n  features = toml.get_array(raw, \"package\", \"features\")\n\n  puts \"pkg=#{pkg_name} opt=#{opt_lvl} lto=#{lto} features=#{features.size}\"\n  n_targets = toml.array_table_count(raw, \"target\")\n  for i in 0...n_targets\n    arch = toml.array_table_get_str(raw, \"target\", i, \"arch\") ?? \"host\"\n    jobs = toml.array_table_get_i64(raw, \"target\", i, \"jobs\") ?? 4\n    puts \"  target[#{i}]: arch=#{arch} jobs=#{jobs}\"\n  end\nend"
    },
    {
      "name": "std.data.yaml",
      "domain": "data",
      "sourceFile": "std/data/yaml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Block-structured YAML parser into ValueArena, safe quoting serializer, path queries, and YamlBuilder.",
      "summary": "Parses indentation-nested YAML mappings, `- item` sequences, block scalars, and quoted strings into `ValueArena`, and provides safe serialization (`stringify`, `quote_safe`), direct dot-path/section queries, and `YamlBuilder`.",
      "why": "Cloud deployment manifests, CI workflows, and DevOps pipelines overwhelmingly use YAML. `std.data.yaml` handles block YAML safely without unsafe type tags or arbitrary object deserialization, mapping everything cleanly onto the shared `ValueArena` DOM.",
      "when": "Use `std.data.yaml` when reading or emitting Kubernetes, Docker Compose, GitHub Actions, or OpenAPI-style YAML documents, or when converting YAML into JSON/TOML via `ValueArena`. For strict machine-to-machine APIs prefer `std.data.json`, and for local app manifests prefer `std.data.toml`.",
      "how": "Indentation hierarchy is checked by formally verified spacing kernels (`yaml_child_indent_valid?`, `yaml_indent_spaces`) while building contiguous `ValueArena` nodes. When serializing, `quote_safe` detects YAML-ambiguous values (booleans, colons, leading punctuation, numeric strings) and quotes them automatically to prevent silent type coercion on re-parse.",
      "types": [
        "YamlBuilder"
      ],
      "functions": [
        "yaml_child_indent_valid?",
        "yaml_indent_spaces",
        "parse",
        "quote_safe",
        "stringify",
        "get_raw",
        "has?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "get_list",
        "get_path"
      ],
      "typeDocs": {
        "YamlBuilder": "Structured YAML document builder supporting top-level keys, typed scalars, indented sections, nested keys, and `- item` sequences."
      },
      "fnDocs": {
        "yaml_child_indent_valid?": "Formally verified predicate confirming that a child block is strictly more indented than its parent.",
        "yaml_indent_spaces": "Formally verified helper computing the exact 2-space indentation width for nesting `level`.",
        "parse": "Parses a block YAML document into a `ValueArena`, returning `ParseError` on indentation or syntax errors.",
        "stringify": "Serializes a `ValueArena` document into clean 2-space-indented YAML using `quote_safe`.",
        "quote_safe": "Quotes `val` only when necessary to prevent YAML ambiguity (reserved words, colons, spaces, or special characters).",
        "get_raw": "Looks up the raw `StrView` value for `key` under `section` without constructing a DOM.",
        "has?": "Returns `true` if `key` is present under `section` (or top-level when `section` is `\"\"`).",
        "get_str": "Reads and unquotes a string value for `key` under `section`.",
        "get_i64": "Reads an `Int64` value for `key` under `section`.",
        "get_f64": "Reads a `Float64` value for `key` under `section`.",
        "get_bool": "Reads a `Bool` value for `key` under `section`.",
        "get_list": "Extracts all `- item` sequence entries belonging to `list_key` as `Array[String]`.",
        "get_path": "Queries a dot-separated nested path (e.g. `\"spec.tls.min_version\"`) directly from raw YAML text.",
        "YamlBuilder.new": "Creates an empty `YamlBuilder`.",
        "YamlBuilder#kv!": "Appends a top-level `key: val` string entry with safe quoting.",
        "YamlBuilder#set_i64!": "Appends a top-level integer `key: val` entry.",
        "YamlBuilder#set_bool!": "Appends a top-level boolean `key: val` entry.",
        "YamlBuilder#section!": "Opens a new indented `name:` mapping or sequence block.",
        "YamlBuilder#nested_kv!": "Appends a 2-space-indented `key: val` entry inside the current section.",
        "YamlBuilder#list_item!": "Appends a 2-space-indented `- val` sequence item inside the current section.",
        "YamlBuilder#build!": "Returns the finished YAML document as a `String`."
      },
      "examples": [
        {
          "title": "Inspect a Deployment Manifest with Dot-Path & List Queries",
          "caption": "Reads nested scalar fields via yaml.get_path and yaml.get_i64, extracts sequence entries via yaml.get_list, and parses into ValueArena for full validation.",
          "code": "import std.data.yaml\nimport std.error\n\ndef inspect_deploy_yaml(doc: StrView) -> Result[Int64, ParseError]\n  arena = try yaml.parse(doc)\n  service  = yaml.get_str(doc, \"\", \"service\") ?? \"unknown\"\n  replicas = yaml.get_i64(doc, \"\", \"replicas\") ?? 1\n  tls_ver  = yaml.get_path(doc, \"tls.min_version\") ?? \"1.2\"\n  regions  = yaml.get_list(doc, \"regions\")\n\n  puts \"service=#{service} replicas=#{replicas} tls=#{tls_ver}\"\n  puts \"regions=#{regions.size} arena_nodes=#{arena.size}\"\n  Ok(replicas)\nend"
        },
        {
          "title": "Emit a CI Pipeline Configuration with YamlBuilder",
          "caption": "Generates a clean YAML workflow document using YamlBuilder and demonstrates yaml.quote_safe for strings that would otherwise parse as YAML booleans.",
          "code": "import std.data.yaml\n\ndef generate_ci_yaml(branch: StrView) -> String\n  yb = YamlBuilder.new\n  yb.kv!(\"name\", \"demantoid-ci\")\n  yb.set_i64!(\"timeout_minutes\", 20)\n  yb.set_bool!(\"fail_fast\", true)\n  yb.section!(\"trigger\")\n  yb.nested_kv!(\"branch\", branch)\n  yb.nested_kv!(\"country_code\", yaml.quote_safe(\"NO\"))\n  yb.section!(\"steps\")\n  yb.list_item!(\"dm check src/main.dm\")\n  yb.list_item!(\"dm verify src/main.dm\")\n  yb.list_item!(\"dm test\")\n  yb.build!\nend"
        }
      ],
      "snippet": "import std.data.yaml\nimport std.error\n\ndef inspect_deploy_yaml(doc: StrView) -> Result[Int64, ParseError]\n  arena = try yaml.parse(doc)\n  service  = yaml.get_str(doc, \"\", \"service\") ?? \"unknown\"\n  replicas = yaml.get_i64(doc, \"\", \"replicas\") ?? 1\n  tls_ver  = yaml.get_path(doc, \"tls.min_version\") ?? \"1.2\"\n  regions  = yaml.get_list(doc, \"regions\")\n\n  puts \"service=#{service} replicas=#{replicas} tls=#{tls_ver}\"\n  puts \"regions=#{regions.size} arena_nodes=#{arena.size}\"\n  Ok(replicas)\nend"
    },
    {
      "name": "std.data.csv",
      "domain": "data",
      "sourceFile": "std/data/csv.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RFC 4180 CSV and TSV parser with multiline quotes, typed columns, CsvBuilder, and streaming Writer output.",
      "summary": "Implements strict RFC 4180 CSV and custom-delimiter (TSV/semicolon) parsing with multiline quoted fields, UTF-8 BOM stripping, typed column extraction (`column_i64`, `column_f64`), `CsvBuilder`, and streaming row writes to any `std.io.Writer`.",
      "why": "Naive `split(\",\")` loops silently corrupt real-world spreadsheets containing embedded commas, escaped double quotes (`\"\"`), multiline notes, or Excel UTF-8 BOM headers. `std.data.csv` handles full RFC 4180 state-machine parsing and quoting cleanly.",
      "when": "Use `std.data.csv` for tabular exports, financial statements, analytics datasets, and TSV logs. Pass a custom delimiter byte (e.g. `9_u8` for tab or `59_u8` for `;`) to `*_with` functions for European CSV or TSV formats; use `write_row!` with a `BufWriter` when streaming large exports.",
      "how": "Formally verified capacity and bounds kernels (`csv_quoted_max_len`, `csv_col_in_bounds?`) guarantee worst-case quoting buffer sizing and column index safety. `parse_rows` runs a full RFC 4180 finite-state machine supporting CRLF/LF and multiline quoted cells, while `write_row![W: Writer]` formats each row into a single pre-sized buffer before issuing one `write_all!` call.",
      "types": [
        "CsvBuilder"
      ],
      "functions": [
        "csv_quoted_max_len",
        "csv_col_in_bounds?",
        "strip_bom",
        "parse_rows_with",
        "parse_rows",
        "parse_row_with",
        "parse_row",
        "row_count",
        "headers_with",
        "headers",
        "cell_with",
        "cell",
        "get_by_header_with",
        "get_by_header",
        "column_str_with",
        "column_str",
        "column_i64",
        "column_f64",
        "quote",
        "join_row",
        "join_row_with",
        "write_row_with!",
        "write_row!"
      ],
      "typeDocs": {
        "CsvBuilder": "In-memory CSV table builder that quotes every field according to RFC 4180 and tracks emitted row counts."
      },
      "fnDocs": {
        "csv_quoted_max_len": "Formally verified upper bound (`2 * len + 2`) on the byte length of an RFC 4180 quoted field.",
        "csv_col_in_bounds?": "Formally verified column bounds predicate verifying `0 <= col < ncols`.",
        "strip_bom": "Removes a leading UTF-8 BOM (`0xEF 0xBB 0xBF`) from Excel-exported CSV text as a zero-copy `StrView`.",
        "parse_rows": "Parses an entire RFC 4180 comma-separated document (including multiline quoted cells) into rows of strings.",
        "parse_rows_with": "Parses a multiline delimited document using a custom single-byte separator `sep_byte` (e.g. `9_u8` for TSV).",
        "parse_row": "Parses a single CSV line into an `Array[String]` of unescaped field values.",
        "parse_row_with": "Parses a single delimited line using `sep_byte`.",
        "row_count": "Counts logical CSV records without materializing all rows in memory.",
        "headers": "Extracts the column names from the first row of a CSV document.",
        "cell": "Retrieves a single cell at `(row_idx, col_idx)` as `Option[String]`.",
        "get_by_header": "Looks up a cell by 0-based `data_row_idx` (excluding header) and `column_name`.",
        "column_str": "Extracts all values under `column_name` as `Array[String]`.",
        "column_i64": "Extracts and parses all integer values under `col_name` as `Array[Int64]`.",
        "column_f64": "Extracts and parses all floating-point values under `col_name` as `Array[Float64]`.",
        "quote": "Escapes and wraps `val` in double quotes when required by RFC 4180.",
        "join_row": "Formats an `Array[String]` into a single comma-separated RFC 4180 CSV line.",
        "write_row!": "Streams a properly quoted CSV row terminated by `\\n` to any `std.io.Writer`.",
        "write_row_with!": "Streams a delimited row using separator `sep` to any `std.io.Writer`.",
        "CsvBuilder.new": "Creates an empty `CsvBuilder`.",
        "CsvBuilder#row!": "Appends a row of fields with automatic RFC 4180 quoting.",
        "CsvBuilder#build!": "Returns the complete CSV document as a `String`."
      },
      "examples": [
        {
          "title": "Analyze an Excel-Exported CSV Report by Column",
          "caption": "Strips a leading UTF-8 BOM, validates multiline RFC 4180 rows, and computes revenue totals directly from typed Float64 columns.",
          "code": "import std.data.csv\nimport std.error\n\ndef summarize_sales_csv(raw: StrView) -> Result[Float64, ParseError]\n  clean = csv.strip_bom(raw)\n  rows = try csv.parse_rows(clean)\n  cols = csv.headers(clean)\n  revenues = csv.column_f64(clean, \"revenue_usd\")\n  units    = csv.column_i64(clean, \"units\")\n\n  total_rev = 0.0\n  for r in revenues\n    total_rev += r\n  end\n  first_sku = csv.get_by_header(clean, 0, \"sku\") ?? \"n/a\"\n  puts \"rows=#{rows.size} cols=#{cols.size} units=#{units.size} first=#{first_sku}\"\n  Ok(total_rev)\nend"
        },
        {
          "title": "Stream RFC 4180 CSV & TSV Rows to a Writer",
          "caption": "Builds a CSV payload with CsvBuilder (properly quoting embedded commas and quotes) and streams TSV rows into an in-memory std.io.Cursor.",
          "code": "import std.data.csv\nimport std.io\nimport std.error\n\ndef export_catalog -> Result[String, IoError]\n  cb = CsvBuilder.new\n  cb.row!([\"sku\", \"description\", \"price\"])\n  cb.row!([\"DM-01\", \"Widget, \\\"Pro\\\" Edition\", \"49.99\"])\n  csv_doc = cb.build!\n\n  mut cur = Cursor.new\n  try csv.write_row_with!(mut cur, [\"sku\", \"price\"], \"\\t\")\n  try csv.write_row_with!(mut cur, [\"DM-01\", \"49.99\"], \"\\t\")\n  puts \"tsv_bytes=#{cur.position}\"\n  Ok(csv_doc)\nend"
        }
      ],
      "snippet": "import std.data.csv\nimport std.error\n\ndef summarize_sales_csv(raw: StrView) -> Result[Float64, ParseError]\n  clean = csv.strip_bom(raw)\n  rows = try csv.parse_rows(clean)\n  cols = csv.headers(clean)\n  revenues = csv.column_f64(clean, \"revenue_usd\")\n  units    = csv.column_i64(clean, \"units\")\n\n  total_rev = 0.0\n  for r in revenues\n    total_rev += r\n  end\n  first_sku = csv.get_by_header(clean, 0, \"sku\") ?? \"n/a\"\n  puts \"rows=#{rows.size} cols=#{cols.size} units=#{units.size} first=#{first_sku}\"\n  Ok(total_rev)\nend"
    },
    {
      "name": "std.data.envfile",
      "domain": "data",
      "sourceFile": "std/data/envfile.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parsers and loaders for .env files and .ini/.conf configs with interpolation and IniBuilder.",
      "summary": "Provides `.env` parsing and process environment loading (`dotenv_parse`, `dotenv_load!`, `dotenv_load_file!`) alongside `.ini`/`.conf` section queries, `%(key)s` variable interpolation (`ini_get_interpolated`), and `IniBuilder`.",
      "why": "Twelve-factor services rely on `.env` files during local development while system daemons, Git, and legacy tools use `.ini`/`.conf` files. Having both in one lightweight module with explicit `dotenv_*` and `ini_*` prefixes keeps imports concise and collision-free with `std.os`.",
      "when": "Import `std.data.envfile` at application startup to load `.env` files without overwriting CI/container environment variables (`dotenv_load_file!`), or to read and emit `.ini` settings. For richer nested types and arrays, prefer `std.data.toml` or `std.data.yaml`.",
      "how": "Formally verified identifier byte predicates (`env_key_start_byte?`, `env_key_cont_byte?`) enforce valid variable names. The `.env` parser handles `export ` prefixes, single/double quotes, escape sequences, and inline `#` comments; `.ini` lookups support `[section]` blocks, escape decoding (`ini_get_unescaped`), and recursive `%(key)s` substitution with cycle protection.",
      "types": [
        "IniBuilder"
      ],
      "functions": [
        "env_key_start_byte?",
        "env_key_cont_byte?",
        "dotenv_parse",
        "dotenv_load!",
        "dotenv_load_override!",
        "dotenv_load_file!",
        "dotenv_load_file_override!",
        "dotenv_has?",
        "dotenv_get",
        "dotenv_get_i64",
        "dotenv_get_bool?",
        "ini_has?",
        "ini_get",
        "ini_get_unescaped",
        "ini_get_interpolated",
        "ini_get_i64",
        "ini_get_bool?",
        "ini_sections",
        "ini_keys"
      ],
      "typeDocs": {
        "IniBuilder": "Linear `.ini`/`.conf` file builder supporting comments, `[section]` headers, and string, integer, or boolean entries."
      },
      "fnDocs": {
        "env_key_start_byte?": "Formally verified predicate checking that the first byte of an environment variable name is ASCII letter or `_`.",
        "env_key_cont_byte?": "Formally verified predicate checking valid continuation bytes (`A-Za-z0-9_`) in an environment key.",
        "dotenv_parse": "Parses `.env` text (handling `export`, quotes, and escapes) into a `Map[String, String]`.",
        "dotenv_load!": "Loads parsed `.env` pairs into the process environment without overwriting existing OS variables.",
        "dotenv_load_override!": "Loads `.env` pairs into the process environment, overwriting any existing variables.",
        "dotenv_load_file!": "Reads a `.env` file from disk and loads its pairs without overwriting existing variables.",
        "dotenv_load_file_override!": "Reads a `.env` file from disk and loads its pairs, overwriting existing variables.",
        "dotenv_has?": "Returns `true` if `key` is defined in the `.env` text.",
        "dotenv_get": "Returns the unquoted value of `key` from `.env` text as `Option[String]`.",
        "dotenv_get_i64": "Reads and parses `key` from `.env` text as `Option[Int64]`.",
        "dotenv_get_bool?": "Evaluates truthy `.env` flags (`true`, `1`, `yes`, `on`) for `key`.",
        "ini_has?": "Returns `true` if `key` exists inside `[section]` of an `.ini` file.",
        "ini_get": "Reads the raw string value of `key` inside `[section]`.",
        "ini_get_unescaped": "Reads `key` inside `[section]` and decodes backslash escape sequences.",
        "ini_get_interpolated": "Reads `key` inside `[section]` while expanding `%(other_key)s` references from the same section.",
        "ini_get_i64": "Reads and parses an `Int64` value for `key` inside `[section]`.",
        "ini_get_bool?": "Evaluates a boolean `.ini` setting for `key` inside `[section]`.",
        "ini_sections": "Returns all `[section]` names present in an `.ini` document.",
        "ini_keys": "Returns all key names defined inside `[section]`.",
        "IniBuilder.new": "Creates an empty `IniBuilder`.",
        "IniBuilder#section!": "Emits a `[name]` section header.",
        "IniBuilder#set!": "Emits a `key = val` string line.",
        "IniBuilder#set_i64!": "Emits a `key = val` integer line.",
        "IniBuilder#set_bool!": "Emits a `key = true/false` boolean line.",
        "IniBuilder#comment!": "Emits a `# text` comment line.",
        "IniBuilder#build!": "Returns the finished `.ini` document as a `String`."
      },
      "examples": [
        {
          "title": "Bootstrap Service Settings from a .env File",
          "caption": "Parses .env text with export prefixes and quoted strings, reads typed port and debug settings, and loads pairs into the process environment without clobbering existing vars.",
          "code": "import std.data.envfile\nimport std.error\n\ndef bootstrap_env(env_text: StrView) -> Result[Int64, IoError]\n  port  = envfile.dotenv_get_i64(env_text, \"PORT\") ?? 8080\n  debug = envfile.dotenv_get_bool?(env_text, \"DEBUG\")\n  dsn   = envfile.dotenv_get(env_text, \"DATABASE_URL\") ?? \"sqlite://:memory:\"\n\n  # Preserves variables already injected by Docker/Kubernetes\n  loaded = try envfile.dotenv_load!(env_text)\n  puts \"loaded=#{loaded} port=#{port} debug=#{debug} dsn=#{dsn}\"\n  Ok(port)\nend"
        },
        {
          "title": "Generate and Interpolate .ini Daemon Configuration",
          "caption": "Builds an .ini configuration with %(base_dir)s placeholders using IniBuilder and resolves interpolated paths via ini_get_interpolated.",
          "code": "import std.data.envfile\n\ndef build_and_resolve_ini -> String\n  ib = IniBuilder.new\n  ib.comment!(\"Worker daemon configuration\")\n  ib.section!(\"paths\")\n  ib.set!(\"base_dir\", \"/var/lib/demantoid\")\n  ib.set!(\"data_dir\", \"%(base_dir)s/data\")\n  ib.section!(\"runtime\")\n  ib.set_i64!(\"threads\", 4)\n  ib.set_bool!(\"metrics\", true)\n  cfg = ib.build!\n\n  resolved = envfile.ini_get_interpolated(cfg, \"paths\", \"data_dir\") ?? \"\"\n  threads  = envfile.ini_get_i64(cfg, \"runtime\", \"threads\") ?? 1\n  puts \"sections=#{envfile.ini_sections(cfg).size} data=#{resolved} threads=#{threads}\"\n  cfg\nend"
        }
      ],
      "snippet": "import std.data.envfile\nimport std.error\n\ndef bootstrap_env(env_text: StrView) -> Result[Int64, IoError]\n  port  = envfile.dotenv_get_i64(env_text, \"PORT\") ?? 8080\n  debug = envfile.dotenv_get_bool?(env_text, \"DEBUG\")\n  dsn   = envfile.dotenv_get(env_text, \"DATABASE_URL\") ?? \"sqlite://:memory:\"\n\n  # Preserves variables already injected by Docker/Kubernetes\n  loaded = try envfile.dotenv_load!(env_text)\n  puts \"loaded=#{loaded} port=#{port} debug=#{debug} dsn=#{dsn}\"\n  Ok(port)\nend"
    },
    {
      "name": "std.data.sqlite",
      "domain": "data",
      "sourceFile": "std/data/sqlite.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Production SQLite3 driver with typed SqlValue ADT, RAII PreparedStmt, and auto-rollback Transactions.",
      "summary": "Wraps `libsqlite3` in a memory-safe, RAII Demantoid API featuring the typed `SqlValue` enum (`Null | Int | Real | Text | Blob`), reusable `PreparedStmt`, scoped `Transaction` guards with automatic rollback on drop, WAL mode, and SQL placeholder analysis.",
      "why": "Raw C SQLite bindings leak handles on early returns, coerce SQL `NULL` into empty strings or zeros, and risk SQL injection or use-after-close crashes when prepared statements outlive their connection. `std.data.sqlite` closes every safety gap with RAII destructors, typed values, and parameterized binding.",
      "when": "Use `std.data.sqlite` for embedded application state, local caches, analytical stores, CLI metadata databases, and transactional services that do not need a separate database server. Prefer `PreparedStmt` inside loops for zero-reparse batch inserts and `db.transaction!` for atomic multi-statement writes.",
      "how": "Audited `extern_spec(\"sqlite3\")` bindings are isolated inside `trusted` blocks. `SqliteDb`, `PreparedStmt`, and `Transaction` share a refcounted lifetime control block so handles cannot use-after-close; `impl Drop` automatically calls `sqlite3_finalize`, `sqlite3_close`, or `ROLLBACK` for uncommitted transactions. Formally verified kernels (`sqlite_bind_index`, `sqlite_col_in_bounds?`) guard 1-based parameter indices and 0-based column bounds.",
      "types": [
        "SqlValue",
        "SqlQuery",
        "SqliteRow",
        "PreparedStmt",
        "Transaction",
        "SqliteDb"
      ],
      "functions": [
        "sqlite_bind_index",
        "sqlite_col_in_bounds?",
        "ident_safe?",
        "placeholder_count",
        "validate_query",
        "libversion"
      ],
      "typeDocs": {
        "SqlValue": "Typed SQLite value ADT (`Null | Int(Int64) | Real(Float64) | Text(String) | Blob(Array[UInt8])`) that preserves SQL `NULL` distinctly from empty text.",
        "SqlQuery": "Parameterized SQL statement container pairing a SQL template with positional `SqlValue` arguments for safe execution.",
        "SqliteRow": "Materialized result row providing column names, 0-based typed getters (`get_int`, `get_text`, `get_real`, `get_blob`), and lookup by column name.",
        "PreparedStmt": "RAII compiled SQLite prepared statement (`impl Drop` calls `sqlite3_finalize`) supporting positional and named bindings, stepping, and reuse via `reset!`.",
        "Transaction": "RAII database transaction guard that automatically executes `ROLLBACK` on scope exit unless `commit!` is called.",
        "SqliteDb": "RAII SQLite3 database connection (`impl Drop` calls `sqlite3_close`) supporting disk, read-only, custom open flags, `:memory:`, WAL mode, and transactions."
      },
      "fnDocs": {
        "sqlite_bind_index": "Formally verified kernel converting a 0-based parameter offset to SQLite's 1-based bind index.",
        "sqlite_col_in_bounds?": "Formally verified column bounds check ensuring `0 <= col < ncols`.",
        "ident_safe?": "Validates that a dynamic SQL table or column identifier contains only safe ASCII identifier bytes (`[A-Za-z_][A-Za-z0-9_]*`, max 128 bytes).",
        "placeholder_count": "Counts `?`, `?N`, and `$N` bind placeholders while skipping SQL comments (`--`, `/* */`) and quoted strings/identifiers.",
        "validate_query": "Checks that a `SqlQuery` has an exact match between SQL placeholders and bound parameters.",
        "libversion": "Returns the runtime `libsqlite3` version string.",
        "SqliteDb.open": "Opens or creates a read-write SQLite database at `path`.",
        "SqliteDb.open_readonly": "Opens an existing SQLite database in strict read-only mode.",
        "SqliteDb.open_memory": "Opens an isolated in-memory (`:memory:`) SQLite database.",
        "SqliteDb.open_with_flags": "Opens a database with explicit `SQLITE_OPEN_*` bitmask flags.",
        "SqliteDb#enable_wal!": "Switches the database journal mode to Write-Ahead Logging (`PRAGMA journal_mode=WAL`) for concurrent readers.",
        "SqliteDb#set_busy_timeout!": "Configures how many milliseconds SQLite retries when another connection holds a lock.",
        "SqliteDb#exec!": "Executes a single non-query SQL statement and returns the affected row count.",
        "SqliteDb#exec_batch!": "Executes a multi-statement SQL script (such as schema migrations).",
        "SqliteDb#prepare": "Compiles a SQL statement into a reusable RAII `PreparedStmt`.",
        "SqliteDb#transaction!": "Begins a transaction and returns an RAII `Transaction` guard that rolls back automatically if dropped uncommitted.",
        "SqliteDb#query_rows!": "Validates and executes a parameterized `SqlQuery`, returning all result rows.",
        "SqliteDb#exec_query!": "Executes a parameterized `SqlQuery` DML statement and returns the affected row count.",
        "PreparedStmt#bind_named_text!": "Binds a `StrView` to a named SQL parameter (such as `\":email\"`).",
        "PreparedStmt#bind_named_int!": "Binds an `Int64` to a named SQL parameter.",
        "PreparedStmt#exec_step!": "Steps a DML prepared statement to completion and returns affected row changes.",
        "PreparedStmt#step_row!": "Steps a query prepared statement, returning `Ok(Some(SqliteRow))` per row and `Ok(None)` at completion.",
        "PreparedStmt#reset!": "Resets a prepared statement so it can be bound and executed again without recompiling SQL.",
        "Transaction#commit!": "Commits the active transaction and disarms the automatic drop rollback.",
        "Transaction#rollback!": "Explicitly rolls back the active transaction.",
        "SqlQuery.of": "Creates a new `SqlQuery` from a parameterized SQL string.",
        "SqliteRow#get_by_name": "Looks up a column's typed `SqlValue` by column name."
      },
      "examples": [
        {
          "title": "Transactional Batch Insert with RAII Transaction & Named Params",
          "caption": "Opens an in-memory SQLite DB with WAL and busy timeout, runs a schema migration, and inserts rows with a reusable PreparedStmt inside an auto-rollback Transaction.",
          "code": "import std.data.sqlite\nimport std.error\n\ndef seed_accounts -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.set_busy_timeout!(3000_i32)\n  try db.enable_wal!\n  try db.exec_batch!(\"CREATE TABLE accounts (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, cents INTEGER NOT NULL);\")\n\n  # Automatically rolls back if any `try` returns early before `tx.commit!`\n  tx = try db.transaction!\n  stmt = try tx.prepare(\"INSERT INTO accounts (owner, cents) VALUES (:owner, :cents)\")\n  owners = [\"alice\", \"bob\", \"carol\"]\n  for i in 0...owners.size.to_int\n    try stmt.bind_named_text!(\":owner\", owners[i])\n    try stmt.bind_named_int!(\":cents\", (i + 1) * 2500)\n    try stmt.exec_step!\n    try stmt.reset!\n  end\n  try tx.commit!\n  Ok(db.last_insert_rowid)\nend"
        },
        {
          "title": "Parameterized Queries & Explicit SqlValue NULL Matching",
          "caption": "Executes a parameterized SqlQuery and pattern-matches SqlValue variants so SQL NULL is handled explicitly rather than coerced into an empty string.",
          "code": "import std.data.sqlite\nimport std.error\n\ndef lookup_user_notes(db: SqliteDb, min_id: Int64) -> Result[Int64, DbError]\n  q = SqlQuery.of(\"SELECT id, name, note FROM users WHERE id >= ? ORDER BY id\")\n  q.bind_int!(min_id)\n  try sqlite.validate_query(q)\n\n  rows = try db.query_rows!(q)\n  for row in rows\n    name = row.get_text(1) ?? \"<anon>\"\n    if val = row.get_by_name(\"note\")\n      match val\n        when SqlValue::Text(note) then puts \"#{name}: #{note}\"\n        when SqlValue::Null       then puts \"#{name}: <no note>\"\n        when _                    then puts \"#{name}: <non-text>\"\n      end\n    end\n  end\n  Ok(rows.size.to_int)\nend"
        }
      ],
      "snippet": "import std.data.sqlite\nimport std.error\n\ndef seed_accounts -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.set_busy_timeout!(3000_i32)\n  try db.enable_wal!\n  try db.exec_batch!(\"CREATE TABLE accounts (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, cents INTEGER NOT NULL);\")\n\n  # Automatically rolls back if any `try` returns early before `tx.commit!`\n  tx = try db.transaction!\n  stmt = try tx.prepare(\"INSERT INTO accounts (owner, cents) VALUES (:owner, :cents)\")\n  owners = [\"alice\", \"bob\", \"carol\"]\n  for i in 0...owners.size.to_int\n    try stmt.bind_named_text!(\":owner\", owners[i])\n    try stmt.bind_named_int!(\":cents\", (i + 1) * 2500)\n    try stmt.exec_step!\n    try stmt.reset!\n  end\n  try tx.commit!\n  Ok(db.last_insert_rowid)\nend"
    },
    {
      "name": "std.math",
      "domain": "math",
      "sourceFile": "std/math.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Formally verified integer math, refinement types, number theory, IEEE-754 transcendentals, and Complex.",
      "summary": "Core mathematics library combining 9 formally verified overflow-safe integer kernels, refinement types (`NonZeroI64`, `NonNegI64`), integer number theory, a full IEEE-754 `Float64` transcendental suite, and `Complex` number arithmetic.",
      "why": "Signed integer overflow in `midpoint`, negative remainders in `%`, and division by zero are frequent sources of subtle bugs in systems code, while scientific and signal code also needs standard transcendentals (`hypot`, `fma`, `expm1`, `atan2`) and `Complex` arithmetic.",
      "when": "Import `std.math` for verified integer bounds/division helpers, number theory (`gcd`, `ext_gcd`, `is_prime?`, `mod_pow`), floating-point geometry/physics, or `Complex` math (also used by `std.math.linalg.fft`). For exact financial currency use `std.math.decimal`; for integers beyond 64 bits use `std.math.bigint`.",
      "how": "The 9 integer kernels (`abs_i64`, `clamp_i64`, `safe_div`, `div_ceil`, `mod_euclid`, `midpoint`, `saturating_add`, `saturating_sub`, `sum_range`) carry `requires`/`ensures` contracts proved by Demantoid's native verifier (including `INT64_MIN` edge cases). Floating-point transcendentals lower directly to native libm/LLVM intrinsics (`fma`, `hypot`, `sin`, `cos`, `exp`), and `Complex` is a flat 16-byte value struct.",
      "types": [
        "NonZeroI64",
        "NonNegI64",
        "ExtGcdResult",
        "Complex"
      ],
      "functions": [
        "abs_i64",
        "clamp_i64",
        "safe_div",
        "div_ceil",
        "mod_euclid",
        "midpoint",
        "saturating_add",
        "saturating_sub",
        "sum_range",
        "min_i64",
        "max_i64",
        "sign_i64",
        "gcd",
        "lcm",
        "pow_i64",
        "isqrt",
        "factorial",
        "binomial",
        "is_prime?",
        "mod_pow",
        "ext_gcd",
        "PI",
        "E",
        "TAU",
        "sqrt",
        "cbrt",
        "sin",
        "cos",
        "tan",
        "atan2",
        "exp",
        "ln",
        "log2",
        "log10",
        "pow",
        "floor",
        "ceil",
        "round",
        "fmod",
        "abs_f64",
        "min_f64",
        "max_f64",
        "clamp_f64",
        "deg_to_rad",
        "rad_to_deg",
        "lerp",
        "approx_eq?",
        "nan?",
        "finite?",
        "inf?",
        "fmt_f64",
        "atan",
        "asin",
        "acos",
        "expm1",
        "ln1p",
        "sinh",
        "cosh",
        "tanh",
        "hypot",
        "trunc",
        "copysign",
        "fma"
      ],
      "typeDocs": {
        "NonZeroI64": "Refinement type alias for `Int64 where self != 0`, statically excluding zero divisors.",
        "NonNegI64": "Refinement type alias for `Int64 where self >= 0`, representing non-negative integer counts or indices.",
        "ExtGcdResult": "Result record returned by `ext_gcd(a, b)` holding `gcd` and Bézout coefficients `x`, `y` such that `a*x + b*y == gcd`.",
        "Complex": "Double-precision complex number (`re: Float64`, `im: Float64`) supporting Cartesian/polar construction, arithmetic, conjugation, norm, argument, and `exp`."
      },
      "fnDocs": {
        "abs_i64": "Formally verified absolute value of `Int64` (guarded against `Int64::MIN` overflow).",
        "clamp_i64": "Formally verified integer clamping into the closed interval `[lo, hi]`.",
        "safe_div": "Formally verified integer division accepting `NonZeroI64` and guarding against `INT64_MIN / -1`.",
        "div_ceil": "Formally verified ceiling division `ceil(a / b)` for non-negative `a` and positive `b`.",
        "mod_euclid": "Formally verified Euclidean remainder guaranteed to satisfy `0 <= res < b` even for negative `a`.",
        "midpoint": "Formally verified overflow-free midpoint of two integers `a` and `b`.",
        "saturating_add": "Formally verified addition that clamps to `Int64::MAX`/`Int64::MIN` instead of wrapping.",
        "saturating_sub": "Formally verified subtraction that clamps to `Int64::MAX`/`Int64::MIN` instead of wrapping.",
        "sum_range": "Formally verified O(1) Gauss summation of all integers in `[lo, hi]`.",
        "gcd": "Computes the non-negative greatest common divisor of `a` and `b` via Euclid's algorithm.",
        "lcm": "Computes the least common multiple of `a` and `b`.",
        "ext_gcd": "Computes the extended Euclidean algorithm returning `ExtGcdResult { gcd, x, y }`.",
        "is_prime?": "Deterministic 64-bit primality test.",
        "mod_pow": "Computes `(base^exp) mod modulus` via binary exponentiation.",
        "isqrt": "Computes the exact integer floor square root `floor(sqrt(n))`.",
        "binomial": "Computes the binomial coefficient `C(n, k)`.",
        "hypot": "Computes `sqrt(x^2 + y^2)` without intermediate overflow or underflow.",
        "fma": "Computes fused multiply-add `a * b + c` with a single rounding step.",
        "lerp": "Linearly interpolates between `a` and `b` by parameter `t`.",
        "approx_eq?": "Tests whether `|a - b| <= eps` for floating-point tolerance comparison.",
        "Complex.from_polar": "Constructs a `Complex` number `r * (cos(theta) + i*sin(theta))` from polar coordinates.",
        "Complex#mul": "Multiplies two `Complex` numbers.",
        "Complex#div": "Divides `self` by `other` using numerically stable complex division.",
        "Complex#conj": "Returns the complex conjugate `(re, -im)`.",
        "Complex#norm": "Returns the Euclidean magnitude `sqrt(re^2 + im^2)`.",
        "Complex#arg": "Returns the phase angle in radians via `atan2(im, re)`.",
        "Complex#exp": "Computes the complex exponential `e^(re + i*im)`."
      },
      "examples": [
        {
          "title": "Overflow-Safe Scheduling & Number Theory Helpers",
          "caption": "Combines formally verified integer kernels (midpoint, div_ceil, mod_euclid, clamp_i64) with extended GCD and modular exponentiation.",
          "code": "import std.math\n\ndef partition_and_hash(total_items: Int64, page_size: Int64, offset: Int64)\n  pages  = math.div_ceil(total_items, page_size)\n  bucket = math.mod_euclid(offset, 16) # Always in 0...16 even if offset < 0\n  mid    = math.midpoint(1_500_000_000, 2_000_000_000)\n  clamped = math.clamp_i64(pages, 1, 1000)\n\n  eg = math.ext_gcd(240, 46)\n  inv_check = math.mod_pow(7, 12, 13)\n  puts \"pages=#{clamped} bucket=#{bucket} mid=#{mid}\"\n  puts \"gcd=#{eg.gcd} bezout=(#{eg.x}, #{eg.y}) mod_pow=#{inv_check}\"\nend"
        },
        {
          "title": "Phasor Rotation & Distance Geometry with Complex",
          "caption": "Rotates a 2D signal vector using polar Complex multiplication and computes stable Euclidean norms and fused multiply-add blending.",
          "code": "import std.math\n\ndef rotate_signal(amp: Float64, deg: Float64)\n  rad   = math.deg_to_rad(deg)\n  z     = Complex.from_polar(amp, rad)\n  rot90 = Complex.imag_unit\n  z_rot = z.mul(rot90)\n\n  dist   = math.hypot(z_rot.re, z_rot.im)\n  blended = math.fma(amp, 0.75, 0.25)\n  ok     = math.approx_eq?(dist, z.norm, 1e-9)\n  puts \"rotated=#{z_rot.to_s} |z|=#{dist} blended=#{blended} norm_ok=#{ok}\"\nend"
        }
      ],
      "snippet": "import std.math\n\ndef partition_and_hash(total_items: Int64, page_size: Int64, offset: Int64)\n  pages  = math.div_ceil(total_items, page_size)\n  bucket = math.mod_euclid(offset, 16) # Always in 0...16 even if offset < 0\n  mid    = math.midpoint(1_500_000_000, 2_000_000_000)\n  clamped = math.clamp_i64(pages, 1, 1000)\n\n  eg = math.ext_gcd(240, 46)\n  inv_check = math.mod_pow(7, 12, 13)\n  puts \"pages=#{clamped} bucket=#{bucket} mid=#{mid}\"\n  puts \"gcd=#{eg.gcd} bezout=(#{eg.x}, #{eg.y}) mod_pow=#{inv_check}\"\nend"
    },
    {
      "name": "std.math.decimal",
      "domain": "math",
      "sourceFile": "std/math/decimal.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "100% no_alloc exact base-10 financial Decimal arithmetic with banker's rounding and verified kernels.",
      "summary": "Zero-heap (`no_alloc`) fixed-scale base-10 decimal arithmetic (`Decimal`, `DecimalBuf`, `DecimalError`) supporting up to 9 exact fractional digits, checked overflow arithmetic, half-up and banker's half-even rounding, and 14 formally verified functions.",
      "why": "Binary IEEE-754 floats (`Float64`) cannot represent `0.10` or `0.20` exactly, causing penny drift in invoices, tax splits, and double-entry ledgers. `std.math.decimal` performs exact base-10 integer scaling with zero heap allocations so it works equally well in high-throughput payment engines and embedded `no_alloc` targets.",
      "when": "Always use `std.math.decimal` for prices, taxes, interest rates, ledger balances, and any `no_alloc` decimal computation requiring up to 9 decimal places. Use `checked_add`/`checked_sub`/`checked_mul`/`div` in production finance to catch overflow or division by zero via `Result[Decimal, DecimalError]`; use `std.math.bigint` if you need arbitrary integer precision.",
      "how": "Each `Decimal` stores an `Int64` mantissa and a `scale` clamped to `0..=9` (`value = mantissa / 10^scale`). Formatting writes directly into a 32-byte stack `FixedArray[UInt8, 32]` (`DecimalBuf`) with zero heap allocation. Fourteen `verified total def` kernels—including `clamp_scale`, `pow10`, `mul_drop_scale`, `round_half_up_pos`, `round_cents_from_milli`, and `transfer_conserved?`—are proved mathematically by Demantoid's verifier.",
      "types": [
        "DecimalError",
        "Decimal",
        "DecimalBuf"
      ],
      "functions": [
        "clamp_scale",
        "pow10",
        "mul_drop_scale",
        "round_half_up_pos",
        "round_cents_from_milli",
        "transfer_conserved?",
        "parse"
      ],
      "typeDocs": {
        "DecimalError": "Typed error enum (`Empty | MissingDigits | MultipleDots | Overflow | InvalidChar | DivByZero`) with verified numeric `code` and `no_alloc` `message`.",
        "Decimal": "Exact base-10 fixed-scale value (`mantissa: Int64`, `scale: Int64` in `0..=9`) with zero heap allocations.",
        "DecimalBuf": "Stack-allocated 32-byte ASCII buffer (`FixedArray[UInt8, 32]` + `len: Size`) holding a formatted `Decimal` without heap allocation."
      },
      "fnDocs": {
        "clamp_scale": "Formally verified kernel clamping any scale into the valid `0..=9` range.",
        "pow10": "Formally verified exact lookup returning `10^scale` for `scale` in `0..=9`.",
        "mul_drop_scale": "Formally verified kernel computing how many fractional digits to shed when multiplying two decimals so the product stays within scale 9.",
        "round_half_up_pos": "Formally verified positive half-up rounding step by `factor`.",
        "round_cents_from_milli": "Formally verified rounding from thousandths (milli-units) to cents.",
        "transfer_conserved?": "Formally verified ledger invariant confirming that debiting `delta` from `a` and crediting `b` preserves `a + b`.",
        "parse": "Module-level convenience parser converting a decimal `StrView` into `Result[Decimal, DecimalError]`.",
        "Decimal.of": "Formally verified constructor creating a `Decimal` from `mantissa` and clamped `scale`.",
        "Decimal.from_int": "Formally verified constructor creating a scale-0 `Decimal` from an `Int64`.",
        "Decimal.from_cents": "Formally verified constructor creating a scale-2 currency `Decimal` from integer cents.",
        "Decimal.zero": "Formally verified constructor returning exact `0`.",
        "Decimal.parse": "Parses a base-10 decimal string (e.g. `\"-129.95\"`) into `Result[Decimal, DecimalError]`.",
        "Decimal#checked_add": "Adds two `Decimal` values after aligning scales, returning `Err(DecimalError::Overflow)` on overflow.",
        "Decimal#checked_sub": "Subtracts two `Decimal` values after aligning scales, returning `Err(DecimalError::Overflow)` on overflow.",
        "Decimal#checked_mul": "Multiplies two `Decimal` values with overflow detection.",
        "Decimal#div": "Divides `self` by `other` to `target_scale` decimal places, returning `Err(DecimalError::DivByZero)` when `other` is zero.",
        "Decimal#round": "Rounds `self` to `places` decimal digits using half-away-from-zero rounding.",
        "Decimal#round_half_even": "Rounds `self` to `places` decimal digits using banker's (round-half-to-even) rounding.",
        "Decimal#rescale": "Rescales `self` to `new_scale` decimal places.",
        "Decimal#compare": "Compares two `Decimal` values by exact numerical value across different scales (`-1`, `0`, or `1`).",
        "Decimal#format": "Formats `self` into a stack-allocated `DecimalBuf` with zero heap allocations.",
        "Decimal#format_into": "Writes the ASCII decimal representation directly into a caller-supplied `FixedArray[UInt8, 32]`.",
        "DecimalBuf#size": "Formally verified byte length of the formatted decimal in the stack buffer.",
        "DecimalBuf#eq_str?": "Compares the formatted `DecimalBuf` against a `StrView` without allocating a `String`."
      },
      "examples": [
        {
          "title": "Exact no_alloc Invoice Calculation with Banker's Rounding",
          "caption": "Computes line subtotal, VAT with round_half_even, grand total, and per-installment split using overflow-checked arithmetic and stack formatting.",
          "code": "import std.math.decimal\n\ndef compute_invoice(qty: Int64) -> Result[DecimalBuf, DecimalError]\n  unit_price = try Decimal.parse(\"49.95\")\n  tax_rate   = try Decimal.parse(\"0.0825\")\n\n  subtotal = try unit_price.checked_mul(Decimal.from_int(qty))\n  tax_raw  = try subtotal.checked_mul(tax_rate)\n  tax      = tax_raw.round_half_even(2)\n  total    = try subtotal.checked_add(tax)\n  half     = try total.div(Decimal.from_int(2), 2)\n\n  # Stack-allocated DecimalBuf (zero heap allocations)\n  Ok(half.format)\nend"
        },
        {
          "title": "Double-Entry Ledger Transfer with Verified Conservation",
          "caption": "Executes an overflow-checked transfer between two cent-denominated accounts and checks conservation via the formally verified transfer_conserved? kernel.",
          "code": "import std.math.decimal\n\ndef transfer_cents(src_cents: Int64, dst_cents: Int64, delta_cents: Int64) -> Result[Decimal, DecimalError]\n  src   = Decimal.from_cents(src_cents)\n  dst   = Decimal.from_cents(dst_cents)\n  delta = Decimal.from_cents(delta_cents)\n\n  if src.compare(delta) < 0\n    return Err(DecimalError::Overflow)\n  end\n  new_src = try src.checked_sub(delta)\n  new_dst = try dst.checked_add(delta)\n  ok = decimal.transfer_conserved?(src_cents, dst_cents, delta_cents)\n  puts \"conserved=#{ok} dst_len=#{new_dst.format.size}\"\n  Ok(new_src)\nend"
        }
      ],
      "snippet": "import std.math.decimal\n\ndef compute_invoice(qty: Int64) -> Result[DecimalBuf, DecimalError]\n  unit_price = try Decimal.parse(\"49.95\")\n  tax_rate   = try Decimal.parse(\"0.0825\")\n\n  subtotal = try unit_price.checked_mul(Decimal.from_int(qty))\n  tax_raw  = try subtotal.checked_mul(tax_rate)\n  tax      = tax_raw.round_half_even(2)\n  total    = try subtotal.checked_add(tax)\n  half     = try total.div(Decimal.from_int(2), 2)\n\n  # Stack-allocated DecimalBuf (zero heap allocations)\n  Ok(half.format)\nend"
    },
    {
      "name": "std.math.bigint",
      "domain": "math",
      "sourceFile": "std/math/bigint.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Arbitrary-precision signed BigInt using base-10^9 limbs and formally verified carry/borrow kernels.",
      "summary": "Implements arbitrary-precision signed integer arithmetic (`BigInt`, `BigIntDivRem`) backed by base-10^9 limbs and 5 formally verified carry, borrow, and multiply kernels, with `div_rem`, `pow`, `gcd`, and modular exponentiation `mod_pow`.",
      "why": "Fixed-width `Int64` and `Int128` overflow in combinatorics, cryptographic number theory, blockchain token math, and exact big-integer serialization. `std.math.bigint` scales transparently to hundreds or thousands of digits without external C dependencies like GMP.",
      "when": "Use `std.math.bigint` whenever exact integer magnitudes exceed 128 bits, or when you need arbitrary-precision `mod_pow`, `gcd`, or `pow`. For fixed-width 128-bit arithmetic use Demantoid's built-in `Int128`/`UInt128`, and for fixed-scale currency use `no_alloc` `std.math.decimal`.",
      "how": "`BigInt` stores a sign flag and little-endian `Array[UInt32]` limbs in base `10^9` (9 decimal digits per limb), making decimal `parse` and `to_s` linear without expensive radix conversion. Five `verified total def` limb kernels (`limb_add_digit`, `limb_add_carry`, `limb_sub_digit`, `limb_sub_borrow`, `limb_mul_lo`) prove every carry, borrow, and product digit stays strictly within `[0, 10^9)`.",
      "types": [
        "BigInt",
        "BigIntDivRem"
      ],
      "functions": [
        "limb_add_digit",
        "limb_add_carry",
        "limb_sub_digit",
        "limb_sub_borrow",
        "limb_mul_lo",
        "parse"
      ],
      "typeDocs": {
        "BigInt": "Arbitrary-precision signed integer stored as little-endian base-10^9 `UInt32` limbs, implementing `Equatable`, `Comparable`, `Printable`, `Default`, and `Clone`.",
        "BigIntDivRem": "Quotient-and-remainder result struct (`quot: BigInt`, `rem: BigInt`) returned by `BigInt#div_rem`."
      },
      "fnDocs": {
        "limb_add_digit": "Formally verified base-10^9 limb addition returning the low digit in `0...10^9`.",
        "limb_add_carry": "Formally verified base-10^9 limb addition carry bit (`0` or `1`).",
        "limb_sub_digit": "Formally verified base-10^9 limb subtraction returning the resulting digit in `0...10^9`.",
        "limb_sub_borrow": "Formally verified base-10^9 limb subtraction borrow bit (`0` or `1`).",
        "limb_mul_lo": "Formally verified base-10^9 limb multiply-accumulate returning the low limb digit.",
        "parse": "Module-level convenience wrapper parsing a decimal string (optional `+`/`-`) into `Result[BigInt, ParseError]`.",
        "BigInt.zero": "Returns the additive identity `0`.",
        "BigInt.one": "Returns the multiplicative identity `1`.",
        "BigInt.from_i64": "Converts any `Int64` (including `Int64::MIN`) into an exact `BigInt`.",
        "BigInt.parse": "Parses a base-10 integer string into `Result[BigInt, ParseError]`.",
        "BigInt#zero?": "Returns `true` if `self == 0`.",
        "BigInt#neg?": "Returns `true` if `self < 0`.",
        "BigInt#odd?": "Returns `true` if `self` is odd.",
        "BigInt#even?": "Returns `true` if `self` is even.",
        "BigInt#add": "Computes the exact arbitrary-precision sum `self + other`.",
        "BigInt#sub": "Computes the exact arbitrary-precision difference `self - other`.",
        "BigInt#mul": "Computes the exact arbitrary-precision product `self * other`.",
        "BigInt#div_rem": "Divides `self` by `other`, returning `Ok(BigIntDivRem)` or `Err(ParseError)` on division by zero.",
        "BigInt#pow": "Raises `self` to a non-negative `Int64` exponent via exponentiation by squaring.",
        "BigInt#gcd": "Computes the non-negative greatest common divisor of two `BigInt` values.",
        "BigInt#mod_pow": "Computes `(self^exp) mod modulus` via binary modular exponentiation.",
        "BigInt#compare": "Orders two `BigInt` values (`Comparable`: `-1`, `0`, or `1`).",
        "BigInt#to_s": "Formats the `BigInt` into an exact base-10 `String` (`Printable`)."
      },
      "examples": [
        {
          "title": "Large Modular Exponentiation & GCD",
          "caption": "Parses 100-bit+ decimal integers, verifies coprimality with BigInt#gcd, and computes modular exponentiation via mod_pow.",
          "code": "import std.math.bigint\nimport std.error\n\ndef modular_demo -> Result[String, ParseError]\n  msg = try BigInt.parse(\"31415926535897932384626433832795\")\n  exp = BigInt.from_i64(65537)\n  mod_n = try BigInt.parse(\"999999999999999999999999999999997\")\n\n  g = msg.gcd(mod_n)\n  cipher = try msg.mod_pow(exp, mod_n)\n  puts \"gcd=#{g.to_s} even=#{cipher.even?}\"\n  Ok(cipher.to_s)\nend"
        },
        {
          "title": "Exact 256-Bit Powers & Quotient-Remainder Splitting",
          "caption": "Computes 2^256 - 1 exactly and splits it into quotient and remainder modulo 10^18 using div_rem.",
          "code": "import std.math.bigint\nimport std.error\n\ndef split_u256_max -> Result[Unit, ParseError]\n  two = BigInt.from_i64(2)\n  max_u256 = two.pow(256).sub(BigInt.one)\n  chunk = try BigInt.parse(\"1000000000000000000\")\n\n  dr = try max_u256.div_rem(chunk)\n  reconstructed = dr.quot.mul(chunk).add(dr.rem)\n  puts \"2^256-1=#{max_u256.to_s}\"\n  puts \"exact_roundtrip=#{reconstructed.equals?(max_u256)}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.math.bigint\nimport std.error\n\ndef modular_demo -> Result[String, ParseError]\n  msg = try BigInt.parse(\"31415926535897932384626433832795\")\n  exp = BigInt.from_i64(65537)\n  mod_n = try BigInt.parse(\"999999999999999999999999999999997\")\n\n  g = msg.gcd(mod_n)\n  cipher = try msg.mod_pow(exp, mod_n)\n  puts \"gcd=#{g.to_s} even=#{cipher.even?}\"\n  Ok(cipher.to_s)\nend"
    },
    {
      "name": "std.math.stats",
      "domain": "math",
      "sourceFile": "std/math/stats.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Descriptive, streaming Welford, regression, Welch t-test, normal PDF/CDF, and time-series statistics.",
      "summary": "Provides numerically stable streaming statistics (`WelfordStats`), 5-number summaries (`Summary5`), Pearson and Spearman correlations, OLS linear regression (`LinearFit`), Welch's t-test (`WelchTTest`), normal PDF/CDF, feature scaling, moving averages, and histograms.",
      "why": "One-pass naive variance formulas (`E[X^2] - E[X]^2`) suffer catastrophic cancellation on large offsets, and ad-hoc analytics scripts constantly re-implement quantiles, regressions, and rolling averages. `std.math.stats` delivers numerically sound descriptive, inferential, and time-series statistics out of the box.",
      "when": "Import `std.math.stats` for observability metrics, A/B experiment evaluation (`t_test_welch`), feature preprocessing (`z_scores`, `min_max_scale`), or smoothing telemetry (`moving_avg`, `ema`). For matrix decompositions, vector norms, or FFT, use `std.math.linalg`.",
      "how": "`WelfordStats` updates running `count`, `mean`, and `m2` in O(1) memory without catastrophic cancellation. Batch quantiles copy and sort via `std.col.algo.sort!`, `moving_avg` uses an O(N) sliding sum, and 3 formally verified index kernels (`histogram_bucket`, `moving_avg_len`, `percentile_rank`) guarantee safe bucket and window bounds.",
      "types": [
        "WelfordStats",
        "Summary5",
        "LinearFit",
        "WelchTTest"
      ],
      "functions": [
        "histogram_bucket",
        "moving_avg_len",
        "percentile_rank",
        "mean",
        "variance",
        "sample_variance",
        "stddev",
        "sample_stddev",
        "quantile",
        "median",
        "iqr",
        "summary",
        "covariance",
        "pearson_corr",
        "linear_regression",
        "z_scores",
        "min_max_scale",
        "moving_avg",
        "ema",
        "histogram",
        "weighted_mean",
        "skewness",
        "kurtosis",
        "spearman_corr",
        "normal_pdf",
        "normal_cdf",
        "t_test_welch"
      ],
      "typeDocs": {
        "WelfordStats": "Single-pass streaming accumulator (`count`, `mean`, `m2`) implementing Welford's numerically stable online variance algorithm.",
        "Summary5": "Complete distribution summary record (`count`, `min`, `q1`, `median`, `q3`, `max`, `mean`, `stddev`).",
        "LinearFit": "Ordinary least squares regression result (`slope`, `intercept`, `r2`) with a `predict(x)` helper.",
        "WelchTTest": "Two-sample unequal-variance Welch's t-test result holding `t_stat`, Welch-Satterthwaite degrees of freedom `df`, and `mean_diff`."
      },
      "fnDocs": {
        "histogram_bucket": "Formally verified kernel mapping a scaled offset into a valid bucket index in `0...num_buckets`.",
        "moving_avg_len": "Formally verified kernel returning the exact output length of a sliding-window moving average.",
        "percentile_rank": "Formally verified kernel computing the clamped integer rank index for percentile `p` over `n` items.",
        "WelfordStats.empty": "Initializes a fresh `WelfordStats` online accumulator with count `0`.",
        "WelfordStats#push!": "Ingests one new sample `x` in O(1) time and updates `mean` and `m2` stably.",
        "WelfordStats#variance": "Returns the population variance `m2 / count`.",
        "WelfordStats#sample_variance": "Returns Bessel-corrected sample variance `m2 / (count - 1)`.",
        "WelfordStats#stddev": "Returns the population standard deviation.",
        "WelfordStats#sample_stddev": "Returns the unbiased sample standard deviation.",
        "mean": "Computes the arithmetic mean of `xs`.",
        "variance": "Computes the population variance of `xs`.",
        "sample_variance": "Computes the Bessel-corrected sample variance of `xs`.",
        "stddev": "Computes the population standard deviation of `xs`.",
        "sample_stddev": "Computes the sample standard deviation of `xs`.",
        "quantile": "Computes the interpolated quantile `q` in `[0.0, 1.0]` of `xs`.",
        "median": "Computes the 50th percentile (median) of `xs`.",
        "iqr": "Computes the interquartile range `Q3 - Q1` of `xs`.",
        "summary": "Computes the full `Summary5` distribution profile (`min`, `q1`, `median`, `q3`, `max`, `mean`, `stddev`).",
        "pearson_corr": "Computes the Pearson linear correlation coefficient `r` in `[-1, 1]`.",
        "spearman_corr": "Computes the Spearman rank correlation coefficient between `xs` and `ys`.",
        "linear_regression": "Fits an ordinary least squares line `y = slope * x + intercept` and computes `r2`.",
        "LinearFit#predict": "Evaluates the fitted regression line at `x`.",
        "z_scores": "Standardizes `xs` to zero mean and unit standard deviation.",
        "min_max_scale": "Rescales `xs` linearly into `[0.0, 1.0]`.",
        "moving_avg": "Computes an O(N) sliding-window simple moving average of width `window`.",
        "ema": "Computes an exponential moving average with smoothing factor `alpha` in `(0, 1]`.",
        "histogram": "Bins `xs` into `num_buckets` equal-width buckets over `[min(xs), max(xs)]`.",
        "normal_pdf": "Evaluates the Gaussian probability density function `N(mu, sd^2)` at `x`.",
        "normal_cdf": "Evaluates the Gaussian cumulative distribution function `P(X <= x)`.",
        "t_test_welch": "Runs Welch's unequal-variance two-sample t-test returning `WelchTTest`."
      },
      "examples": [
        {
          "title": "Streaming Latency Telemetry & Distribution Profile",
          "caption": "Tracks latency samples online with WelfordStats, computes a 5-number summary and IQR for outlier detection, and bins values into a 4-bucket histogram.",
          "code": "import std.math.stats\n\ndef analyze_latencies(ms_samples: Array[Float64])\n  stream = WelfordStats.empty\n  for x in ms_samples\n    stream.push!(x)\n  end\n\n  s5 = stats.summary(ms_samples)\n  spread = stats.iqr(ms_samples)\n  p95 = stats.quantile(ms_samples, 0.95)\n  bins = stats.histogram(ms_samples, 4)\n\n  puts \"n=#{stream.count} mean=#{stream.mean} sd=#{stream.sample_stddev}\"\n  puts \"med=#{s5.median} p95=#{p95} iqr=#{spread} bins=#{bins.size}\"\nend"
        },
        {
          "title": "A/B Test Significance & Regression Forecast",
          "caption": "Compares control vs treatment cohorts with Welch's t-test, fits an OLS trend line to predict the next period, and smooths the series with EMA.",
          "code": "import std.math.stats\n\ndef evaluate_experiment\n  control   = [12.1, 11.8, 12.5, 11.9, 12.2, 12.0]\n  treatment = [13.4, 13.9, 13.1, 13.6, 13.8, 13.5]\n  tt = stats.t_test_welch(treatment, control)\n\n  days = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]\n  fit  = stats.linear_regression(days, treatment)\n  rho  = stats.spearman_corr(days, treatment)\n  smooth = stats.ema(treatment, 0.4)\n\n  puts \"welch_t=#{tt.t_stat} df=#{tt.df} diff=#{tt.mean_diff}\"\n  puts \"day7_pred=#{fit.predict(7.0)} r2=#{fit.r2} spearman=#{rho} ema_last=#{smooth[5]}\"\nend"
        }
      ],
      "snippet": "import std.math.stats\n\ndef analyze_latencies(ms_samples: Array[Float64])\n  stream = WelfordStats.empty\n  for x in ms_samples\n    stream.push!(x)\n  end\n\n  s5 = stats.summary(ms_samples)\n  spread = stats.iqr(ms_samples)\n  p95 = stats.quantile(ms_samples, 0.95)\n  bins = stats.histogram(ms_samples, 4)\n\n  puts \"n=#{stream.count} mean=#{stream.mean} sd=#{stream.sample_stddev}\"\n  puts \"med=#{s5.median} p95=#{p95} iqr=#{spread} bins=#{bins.size}\"\nend"
    },
    {
      "name": "std.math.linalg",
      "domain": "math",
      "sourceFile": "std/math/linalg.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "SIMD-accelerated linear algebra, dense Matrix decompositions (LU, QR, Cholesky), and Radix-2 FFT.",
      "summary": "Provides `Float64` vector math accelerated with 4-wide LLVM `f64x4` SIMD FMA (`dot`, `matmul`), dense `Matrix` linear solvers and decompositions (`lu_solve`, `det`, `inverse`, `qr_decomp`, `cholesky`), ML activations (`softmax`, `sigmoid`, `relu`), and Radix-2 `fft`/`ifft`.",
      "why": "Scientific computing, robotics, embedding search, and signal processing rely on fast dot products, matrix factorizations, and Fourier transforms without dragging in external BLAS/LAPACK shared libraries. `std.math.linalg` compiles pure Demantoid SIMD kernels natively with verified index bounds.",
      "when": "Use `std.math.linalg` for double-precision (`Float64`) CPU vector/matrix math, solving linear systems `A*x = b`, least-squares QR/Cholesky decompositions, cosine similarity search, or 1D FFT/IFFT. For large `Float32` neural network workloads on GPUs, use `std.ml` and `std.gpu`.",
      "how": "Hot loops in `dot` and `matmul` (which transposes `B` first for contiguous row loads) use native `f64x4.load` + `fma` instructions backed by 4 formally verified indexing and SIMD loop-bound kernels (`mat_index`, `mat_transpose_index`, `simd4_limit`, `tile4_end`). Decompositions implement partial-pivoting Gaussian elimination (`lu_solve`, `det`, `inverse`), Modified Gram-Schmidt (`qr_decomp`), and symmetric positive-definite Cholesky (`cholesky`), while `fft`/`ifft` execute Cooley-Tukey Radix-2 butterflies over `Array[Complex]`.",
      "types": [
        "Matrix",
        "QrDecomp"
      ],
      "functions": [
        "mat_index",
        "mat_transpose_index",
        "simd4_limit",
        "tile4_end",
        "zeros_vec",
        "dot",
        "l1_norm",
        "l2_norm",
        "normalize",
        "vec_add",
        "vec_sub",
        "vec_scale",
        "cosine_sim",
        "euclidean_dist",
        "argmax",
        "argmin",
        "sigmoid",
        "relu",
        "softmax",
        "matmul",
        "matvec",
        "trace",
        "det_2x2",
        "det_3x3",
        "solve_2x2",
        "lu_solve",
        "det",
        "inverse",
        "qr_decomp",
        "cholesky",
        "fft",
        "ifft"
      ],
      "typeDocs": {
        "Matrix": "Row-major dense `Float64` matrix (`rows`, `cols`, flat `data: Array[Float64]`) with arithmetic, transpose, trace, Frobenius norm, and SIMD `matmul`.",
        "QrDecomp": "Thin QR factorization record (`q: Matrix`, `r: Matrix`) returned by `qr_decomp` such that `A = Q * R`."
      },
      "fnDocs": {
        "mat_index": "Formally verified row-major index `r * cols + c` with strict dimension bounds.",
        "mat_transpose_index": "Formally verified transposed index `c * rows + r`.",
        "simd4_limit": "Formally verified largest multiple of 4 `<= n` for safe 4-wide SIMD vector loops.",
        "tile4_end": "Formally verified upper bound for a 4-element SIMD tile within `[0, n)`.",
        "dot": "4-wide `f64x4` SIMD FMA inner product of two `Array[Float64]` vectors.",
        "l2_norm": "Computes the Euclidean L2 norm `sqrt(dot(a, a))`.",
        "normalize": "Returns a unit-length copy of vector `a` (or zeros if norm is 0).",
        "cosine_sim": "Computes cosine similarity `dot(a, b) / (||a|| * ||b||)` for embedding retrieval.",
        "euclidean_dist": "Computes the Euclidean distance `||a - b||_2` between two vectors.",
        "argmax": "Returns the index of the maximum element in `a`.",
        "softmax": "Computes numerically stable max-shifted softmax probabilities over `Array[Float64]`.",
        "Matrix.zeros": "Constructs an `rows x cols` zero-filled `Matrix`.",
        "Matrix.identity": "Constructs an `n x n` identity `Matrix`.",
        "Matrix.from_rows": "Constructs a `Matrix` from nested rows, returning `ParseError` on ragged row lengths.",
        "Matrix#transpose": "Returns the transposed `cols x rows` matrix.",
        "Matrix#matmul": "Multiplies `self * other` using transposed-B 4-wide `f64x4` SIMD FMA.",
        "Matrix#matvec": "Multiplies `self` by column vector `v`, returning `Result[Array[Float64], ParseError]`.",
        "lu_solve": "Solves `A * x = b` via Gaussian elimination with partial pivoting.",
        "det": "Computes the general `N x N` determinant via LU elimination with partial pivoting.",
        "inverse": "Computes the general `N x N` matrix inverse via Gauss-Jordan elimination with partial pivoting.",
        "qr_decomp": "Computes thin QR decomposition (`A = Q * R`) via Modified Gram-Schmidt for `m >= n`.",
        "cholesky": "Computes the lower-triangular Cholesky factor `L` (`A = L * L^T`) for symmetric positive-definite matrices.",
        "fft": "Computes the Radix-2 Fast Fourier Transform over a power-of-two `Array[Complex]`.",
        "ifft": "Computes the inverse Radix-2 Fast Fourier Transform over `Array[Complex]`."
      },
      "examples": [
        {
          "title": "Solve Linear Systems & Compute Matrix Factorizations",
          "caption": "Constructs a symmetric positive-definite matrix, solves A*x = b via LU partial pivoting, verifies the residual with matvec, and computes Cholesky and QR factors.",
          "code": "import std.math.linalg\nimport std.error\n\ndef solve_and_factor -> Result[Unit, ParseError]\n  a = try Matrix.from_rows([\n    [4.0, 2.0, 0.0],\n    [2.0, 5.0, 1.0],\n    [0.0, 1.0, 3.0]\n  ])\n  b = [8.0, 15.0, 11.0]\n\n  x    = try linalg.lu_solve(a, b)\n  chol = try linalg.cholesky(a)\n  qr   = try linalg.qr_decomp(a)\n  ax   = try a.matvec(x)\n\n  err = linalg.euclidean_dist(ax, b)\n  puts \"det=#{linalg.det(a)} residual=#{err}\"\n  puts \"L00=#{chol.get(0, 0)} Q00=#{qr.q.get(0, 0)} R00=#{qr.r.get(0, 0)}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "SIMD Embedding Retrieval & Radix-2 FFT Round-Trip",
          "caption": "Scores query-document embeddings with SIMD cosine_sim and softmax, then transforms a 4-point Complex signal through fft and ifft.",
          "code": "import std.math\nimport std.math.linalg\n\ndef embeddings_and_fft\n  query = linalg.normalize([0.9, 0.2, 0.1, 0.4])\n  doc_a = linalg.normalize([0.85, 0.25, 0.05, 0.45])\n  doc_b = linalg.normalize([0.1, 0.9, 0.3, 0.0])\n\n  scores = [linalg.cosine_sim(query, doc_a), linalg.cosine_sim(query, doc_b)]\n  probs  = linalg.softmax(scores)\n  best   = linalg.argmax(probs)\n\n  sig = [\n    Complex.new(re: 1.0, im: 0.0),\n    Complex.new(re: 0.0, im: 0.0),\n    Complex.new(re: -1.0, im: 0.0),\n    Complex.new(re: 0.0, im: 0.0)\n  ]\n  spec = linalg.fft(sig)\n  back = linalg.ifft(spec)\n  puts \"best_doc=#{best} prob=#{probs[best]} fft_peak=#{spec[1].norm} back0=#{back[0].re}\"\nend"
        }
      ],
      "snippet": "import std.math.linalg\nimport std.error\n\ndef solve_and_factor -> Result[Unit, ParseError]\n  a = try Matrix.from_rows([\n    [4.0, 2.0, 0.0],\n    [2.0, 5.0, 1.0],\n    [0.0, 1.0, 3.0]\n  ])\n  b = [8.0, 15.0, 11.0]\n\n  x    = try linalg.lu_solve(a, b)\n  chol = try linalg.cholesky(a)\n  qr   = try linalg.qr_decomp(a)\n  ax   = try a.matvec(x)\n\n  err = linalg.euclidean_dist(ax, b)\n  puts \"det=#{linalg.det(a)} residual=#{err}\"\n  puts \"L00=#{chol.get(0, 0)} Q00=#{qr.q.get(0, 0)} R00=#{qr.r.get(0, 0)}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.gpu",
      "domain": "gpu",
      "sourceFile": "std/gpu.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Vendor-neutral GPU compute runtime, RAII VRAM buffers, verified grid sizing, and OCP FP8/FP4x2 codecs.",
      "summary": "Exposes Demantoid's vendor-neutral GPU runtime (`available?`, `device_name`, `backend_name`, `has_capability?`, `sync!`), RAII device buffers (`GpuBufF32`, `GpuBufI32` with `impl Drop`), formally verified 1D grid sizing (`grid_1d_for_256`), and OCP FP8 (`Float8E4M3`, `Float8E5M2`) / packed FP4 (`Float4x2`) conversion helpers.",
      "why": "Traditional GPU stacks lock source code to a single vendor (CUDA vs HIP vs SYCL/OneAPI) and leak device memory when host code returns early. `std.gpu` provides one portable, capability-oriented API with RAII VRAM management and automatic host CPU fallback when no GPU driver is present.",
      "when": "Import `std.gpu` whenever you write custom `verified gpu kernel def` kernels, manage persistent device-side buffers across multiple kernel launches (`GpuBufF32`, `GpuBufI32`), query device capabilities, or pack FP8/FP4 weights. If you just want ready-made transformer activations, matmul, or AdamW, import `std.ml` directly.",
      "how": "At compile time LLVM 23 compiles every `gpu kernel def` to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and a host CPU loop. At runtime the Demantoid runtime discovers `libcuda.so.1`, `libamdhip64.so`, or `libze_loader.so.1` via `dlopen` (zero link-time vendor lock-in) and falls back seamlessly to CPU execution if unavailable. `GpuBufF32` and `GpuBufI32` release VRAM deterministically via `impl Drop` calling `Gpu.free!`, and `Gpu.launch` accepts them directly for `GpuSlice[T]` kernel parameters.",
      "types": [
        "GpuBufF32",
        "GpuBufI32"
      ],
      "functions": [
        "grid_1d_for_256",
        "grid_1d",
        "available?",
        "device_count",
        "device_name",
        "backend_name",
        "vram_bytes",
        "subgroup_size",
        "capability_mask",
        "has_capability?",
        "sync!",
        "to_fp8_e4m3",
        "from_fp8_e4m3",
        "to_fp8_e5m2",
        "from_fp8_e5m2",
        "to_fp4",
        "from_fp4",
        "pack_fp4x2",
        "unpack_fp4x2_lo",
        "unpack_fp4x2_hi"
      ],
      "typeDocs": {
        "GpuBufF32": "RAII device-memory buffer of `Float32` elements (`impl Drop` calls `Gpu.free!`) passed directly to `Gpu.launch` for `GpuSlice[Float32]` parameters.",
        "GpuBufI32": "RAII device-memory buffer of `Int32` elements (`impl Drop` calls `Gpu.free!`) passed directly to `Gpu.launch` for `GpuSlice[Int32]` parameters."
      },
      "fnDocs": {
        "grid_1d_for_256": "Formally verified 1D grid calculation guaranteeing `res >= 1` and `res * 256 >= total_threads` without overflow.",
        "grid_1d": "Computes the ceiling number of 1D thread blocks for arbitrary `total_threads` and `block_size`.",
        "available?": "Returns `true` if a hardware GPU backend was discovered at runtime.",
        "device_count": "Returns the number of visible GPU devices (or `0` on CPU fallback).",
        "device_name": "Returns the human-readable name of the active GPU device (or host CPU fallback label).",
        "backend_name": "Returns the active runtime backend identifier (e.g. CUDA, ROCm, Level Zero, or CPU).",
        "vram_bytes": "Returns the total device VRAM capacity in bytes.",
        "subgroup_size": "Returns the hardware warp/wavefront/subgroup lane width (e.g. 32 or 64).",
        "capability_mask": "Returns the bitmask of vendor-neutral hardware capabilities supported by the active device.",
        "has_capability?": "Queries whether the active GPU supports a named capability (such as `\"fp8\"` or `\"bf16\"`) without vendor checks.",
        "sync!": "Blocks the host thread until all previously launched GPU kernels complete.",
        "GpuBufF32.zeros": "Allocates a zero-initialized `Float32` device buffer of `n` elements.",
        "GpuBufF32.from_array": "Allocates a device buffer and copies a host `Array[Float32]` to VRAM (H2D).",
        "GpuBufF32#to_array": "Copies the `Float32` device buffer back to a host `Array[Float32]` (D2H).",
        "GpuBufF32#zero!": "Fills the device buffer with zeros in place via `Gpu.memset_zero!`.",
        "GpuBufF32#size": "Returns the number of `Float32` elements stored in the buffer.",
        "GpuBufF32#byte_len": "Returns the buffer allocation size in bytes (`size * 4`).",
        "GpuBufI32.zeros": "Allocates a zero-initialized `Int32` device buffer of `n` elements.",
        "GpuBufI32.from_array": "Allocates a device buffer and copies a host `Array[Int32]` to VRAM.",
        "GpuBufI32#to_array": "Copies the `Int32` device buffer back to a host `Array[Int32]`.",
        "to_fp8_e4m3": "Quantizes a `Float32` scalar to OCP `Float8E4M3`.",
        "from_fp8_e4m3": "Dequantizes an OCP `Float8E4M3` scalar back to `Float32`.",
        "to_fp8_e5m2": "Quantizes a `Float32` scalar to OCP `Float8E5M2` (wider dynamic range for gradients).",
        "from_fp8_e5m2": "Dequantizes an OCP `Float8E5M2` scalar back to `Float32`.",
        "pack_fp4x2": "Packs two `Float32` values into a single byte `Float4x2` (two OCP E2M1 nibbles).",
        "unpack_fp4x2_lo": "Extracts and dequantizes the low FP4 nibble of a `Float4x2` byte.",
        "unpack_fp4x2_hi": "Extracts and dequantizes the high FP4 nibble of a `Float4x2` byte."
      },
      "examples": [
        {
          "title": "Write & Launch a Verified SAXPY GPU Kernel with RAII VRAM",
          "caption": "Declares a formally verified vendor-neutral SAXPY kernel with fast_math, uploads host arrays into RAII GpuBufF32 buffers, launches on GPU (or CPU fallback), and reads back results.",
          "code": "import std.gpu\n\nverified gpu kernel def saxpy_kernel(\n  a: Float32,\n  x: GpuSlice[Float32],\n  mut y: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    y[i] = a * x[i] + y[i]\n  end\nend\n\ndef run_saxpy -> Array[Float32]\n  d_x = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  Gpu.launch(saxpy_kernel, d_x.size, 2.5_f32, d_x, d_y, d_x.size)\n  gpu.sync!\n  puts \"backend=#{gpu.backend_name} device=#{gpu.device_name} subgroup=#{gpu.subgroup_size}\"\n  d_y.to_array\nend"
        },
        {
          "title": "Capability Introspection, Verified Grid Sizing & FP8/FP4x2 Packing",
          "caption": "Queries runtime GPU capabilities without vendor names, computes a formally verified 256-thread grid count, and tests OCP FP8 and packed FP4x2 scalar codecs.",
          "code": "import std.gpu\n\ndef inspect_gpu_and_quant\n  blocks = gpu.grid_1d_for_256(100_000)\n  has_fp8 = gpu.has_capability?(\"fp8\")\n  puts \"gpu=#{gpu.available?} devices=#{gpu.device_count} vram=#{gpu.vram_bytes}\"\n  puts \"blocks_256=#{blocks} fp8_hw=#{has_fp8}\"\n\n  q8 = gpu.to_fp8_e4m3(1.75_f32)\n  r8 = gpu.from_fp8_e4m3(q8)\n  packed = gpu.pack_fp4x2(1.5_f32, -3.0_f32)\n  lo = gpu.unpack_fp4x2_lo(packed)\n  hi = gpu.unpack_fp4x2_hi(packed)\n  puts \"fp8=#{r8} fp4x2=(#{lo}, #{hi})\"\nend"
        }
      ],
      "snippet": "import std.gpu\n\nverified gpu kernel def saxpy_kernel(\n  a: Float32,\n  x: GpuSlice[Float32],\n  mut y: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    y[i] = a * x[i] + y[i]\n  end\nend\n\ndef run_saxpy -> Array[Float32]\n  d_x = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  Gpu.launch(saxpy_kernel, d_x.size, 2.5_f32, d_x, d_y, d_x.size)\n  gpu.sync!\n  puts \"backend=#{gpu.backend_name} device=#{gpu.device_name} subgroup=#{gpu.subgroup_size}\"\n  d_y.to_array\nend"
    },
    {
      "name": "std.ml",
      "domain": "gpu",
      "sourceFile": "std/ml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Ready-to-use LLM and tensor primitives backed by formally verified vendor-neutral GPU kernels.",
      "summary": "Provides high-level, obvious machine learning and LLM building blocks (`silu`, `gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `adamw_step!`, FP8/FP4x2 quantization) plus their underlying `verified gpu kernel def` kernels and formally verified `gqa_kv_head` indexing.",
      "why": "Implementing modern transformer inference or fine-tuning loops typically forces developers to choose between giant Python/C++ frameworks or hand-writing unverified CUDA kernels. `std.ml` delivers composable, mathematically verified GPU kernels and one-line `Array[Float32]` / `GpuBufF32` operations that run identically on NVIDIA, AMD, Intel, or CPU.",
      "when": "Import `std.ml` when building LLM inference engines, transformer blocks (LLaMA/Gemma/Mistral style with RMSNorm, RoPE, SwiGLU, GQA, logit softcapping), on-device AdamW training loops, or FP8/FP4 weight quantization pipelines. Call the high-level wrappers for quick prototyping, or launch `*_kernel` functions directly on persistent `GpuBufF32` buffers to eliminate H2D/D2H transfers between layers.",
      "how": "Nine elementwise and optimizer kernels (`silu_kernel`, `gelu_kernel`, `relu_kernel`, `relu2_kernel`, `quick_gelu_kernel`, `swiglu_kernel`, `geglu_kernel`, `softcap_kernel`, `adamw_kernel`) plus `gqa_kv_head` are formally verified for memory-bounds safety (`27/27` theorems proved by `dm verify`). High-level wrappers manage temporary RAII `GpuBufF32` staging automatically, while `adamw_step!` updates parameters and momentum moments in place on persistent VRAM buffers.",
      "types": [],
      "functions": [
        "gqa_kv_head",
        "silu_kernel",
        "gelu_kernel",
        "relu_kernel",
        "relu2_kernel",
        "quick_gelu_kernel",
        "swiglu_kernel",
        "geglu_kernel",
        "softcap_kernel",
        "matmul_f32_kernel",
        "adamw_kernel",
        "silu",
        "gelu",
        "relu",
        "relu2",
        "quick_gelu",
        "swiglu",
        "geglu",
        "softcap",
        "matmul",
        "rms_norm",
        "layer_norm",
        "softmax",
        "rope_apply!",
        "argmax",
        "adamw_step!",
        "quantize_fp8_e4m3",
        "dequantize_fp8_e4m3",
        "quantize_fp4x2",
        "dequantize_fp4x2"
      ],
      "typeDocs": {},
      "fnDocs": {
        "gqa_kv_head": "Formally verified Grouped-Query Attention index mapping query head `q_head` to its KV head in `0...kv_heads`.",
        "silu": "Applies GPU-accelerated SiLU / Swish (`x / (1 + exp(-x))`) over `Array[Float32]`.",
        "gelu": "Applies GPU-accelerated tanh-approximated GELU activation over `Array[Float32]`.",
        "relu": "Applies GPU-accelerated ReLU (`max(x, 0)`) over `Array[Float32]`.",
        "relu2": "Applies GPU-accelerated squared ReLU (`max(x, 0)^2`) over `Array[Float32]`.",
        "quick_gelu": "Applies GPU-accelerated QuickGELU (`x / (1 + exp(-1.702 * x))`) over `Array[Float32]`.",
        "swiglu": "Computes fused GPU SwiGLU (`silu(gate) * up`) used in modern LLM feed-forward blocks.",
        "geglu": "Computes fused GPU GeGLU (`gelu(gate) * up`) used in gated transformer MLPs.",
        "softcap": "Applies Gemma-style GPU logit softcapping (`cap * tanh(x / cap)`).",
        "matmul": "Computes GPU-accelerated row-major `Float32` matrix multiplication `(m x k) * (k x n) -> (m x n)`.",
        "rms_norm": "Applies Root Mean Square Layer Normalization (`x * rsqrt(mean(x^2) + eps) * weight`).",
        "layer_norm": "Applies affine Layer Normalization with mean centering, `weight`, and `bias`.",
        "softmax": "Computes numerically stable max-shifted `Float32` softmax probabilities.",
        "rope_apply!": "Applies Rotary Positional Embeddings (RoPE) in place to a query/key head vector at token `pos`.",
        "argmax": "Returns the greedy argmax token index from a `Float32` logits array.",
        "adamw_step!": "Executes a fused, verified GPU decoupled weight-decay AdamW update in place on `GpuBufF32` tensors.",
        "quantize_fp8_e4m3": "Quantizes an `Array[Float32]` tensor into OCP `Array[Float8E4M3]` weights.",
        "dequantize_fp8_e4m3": "Dequantizes `Array[Float8E4M3]` weights back to `Array[Float32]`.",
        "quantize_fp4x2": "Packs pairs of `Float32` weights into 4-bit `Array[Float4x2]` (4x memory reduction over FP16).",
        "dequantize_fp4x2": "Unpacks `count` `Float32` values from a packed `Array[Float4x2]` buffer.",
        "swiglu_kernel": "Verified vendor-neutral GPU kernel for fused SwiGLU over persistent `GpuSlice[Float32]` buffers.",
        "matmul_f32_kernel": "Vendor-neutral GPU kernel computing FMA-accumulated `Float32` matrix multiplication.",
        "adamw_kernel": "Verified vendor-neutral GPU kernel implementing fused bias-corrected AdamW parameter updates."
      },
      "examples": [
        {
          "title": "Modern Transformer Layer Step (RMSNorm, RoPE, GQA, SwiGLU & Softcap)",
          "caption": "Chains verified GQA head mapping, RMSNorm, in-place RoPE rotation, GPU matmul, fused SwiGLU FFN activation, logit softcapping, and greedy argmax decoding.",
          "code": "import std.ml\n\ndef transformer_step(pos: Int64) -> Int64\n  # Map query head 6 in 32Q/8KV Grouped-Query Attention (verified in 0...8)\n  kv_idx = ml.gqa_kv_head(6, 8, 4)\n\n  hidden = ml.rms_norm([1.2_f32, -0.8_f32, 0.5_f32, 2.0_f32], [1.0_f32, 1.0_f32, 1.0_f32, 1.0_f32])\n  mut q_vec = [hidden[0], hidden[1], hidden[2], hidden[3]]\n  ml.rope_apply!(mut q_vec, pos, 4)\n\n  gate = ml.matmul(q_vec, [0.5_f32, -0.2_f32, 0.3_f32, 0.7_f32, 0.1_f32, 0.4_f32, -0.3_f32, 0.6_f32], 1, 2, 4)\n  up   = [1.1_f32, 0.9_f32]\n  ffn  = ml.swiglu(gate, up)\n\n  logits = ml.softcap([ffn[0], ffn[1], 0.4_f32, -0.2_f32], 30.0_f32)\n  probs  = ml.softmax(logits)\n  token  = ml.argmax(probs)\n  puts \"kv_head=#{kv_idx} top_token=#{token} prob=#{probs[token]}\"\n  token\nend"
        },
        {
          "title": "On-Device Fused AdamW Step & FP8/FP4x2 Weight Quantization",
          "caption": "Runs a verified GPU AdamW optimizer step directly on persistent RAII GpuBufF32 parameter/moment buffers, then quantizes the updated weights to FP8 and packed FP4x2.",
          "code": "import std.gpu\nimport std.ml\n\ndef train_step_and_quantize\n  mut param = GpuBufF32.from_array([1.0_f32, -0.5_f32, 2.0_f32, 0.25_f32])\n  grad      = GpuBufF32.from_array([0.1_f32, -0.2_f32, 0.05_f32, 0.3_f32])\n  mut m_buf = GpuBufF32.zeros(4)\n  mut v_buf = GpuBufF32.zeros(4)\n\n  # Updates param, m_buf, and v_buf in place in VRAM via verified adamw_kernel\n  ml.adamw_step!(mut param, grad, mut m_buf, mut v_buf, 0.001_f32, 0.9_f32, 0.999_f32, 0.01_f32, 1e-8_f32, 1)\n  updated = param.to_array\n\n  w_fp8 = ml.quantize_fp8_e4m3(updated)\n  w_fp4 = ml.quantize_fp4x2(updated)\n  restored = ml.dequantize_fp4x2(w_fp4, 4)\n  puts \"w0=#{updated[0]} fp8_len=#{w_fp8.len} fp4_bytes=#{w_fp4.len} restored0=#{restored[0]}\"\nend"
        }
      ],
      "snippet": "import std.ml\n\ndef transformer_step(pos: Int64) -> Int64\n  # Map query head 6 in 32Q/8KV Grouped-Query Attention (verified in 0...8)\n  kv_idx = ml.gqa_kv_head(6, 8, 4)\n\n  hidden = ml.rms_norm([1.2_f32, -0.8_f32, 0.5_f32, 2.0_f32], [1.0_f32, 1.0_f32, 1.0_f32, 1.0_f32])\n  mut q_vec = [hidden[0], hidden[1], hidden[2], hidden[3]]\n  ml.rope_apply!(mut q_vec, pos, 4)\n\n  gate = ml.matmul(q_vec, [0.5_f32, -0.2_f32, 0.3_f32, 0.7_f32, 0.1_f32, 0.4_f32, -0.3_f32, 0.6_f32], 1, 2, 4)\n  up   = [1.1_f32, 0.9_f32]\n  ffn  = ml.swiglu(gate, up)\n\n  logits = ml.softcap([ffn[0], ffn[1], 0.4_f32, -0.2_f32], 30.0_f32)\n  probs  = ml.softmax(logits)\n  token  = ml.argmax(probs)\n  puts \"kv_head=#{kv_idx} top_token=#{token} prob=#{probs[token]}\"\n  token\nend"
    }
  ]
};
