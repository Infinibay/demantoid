// Demantoid Documentation — Block 6: Mastering the Standard Library (67 Modules)
// Chapters 6.1, 6.2, 6.3, 6.4 (English)
// Loaded before website/data/en/guide.js

window.DEMANTOID_BLOCK6_EN = [
  // ===========================================================================
  // CHAPTER 6.1: COLLECTIONS, LAZY ITERATORS, TEXT, UNICODE & REGEX
  // ===========================================================================
  {
    slug: "std-collections-and-text",
    part: "bloque-6",
    number: "6.1",
    title: "Collections, Lazy Iterators (`Enumerable[T]`), Text, Unicode & Regex",
    shortTitle: "Collections & Text",
    level: "Intermediate",
    readMinutes: 16,
    cardSummary:
      "Monomorphized generics in std.col.* (Enumerable[T], lazy adapters, Map, Set, Deque, Heap, LRU, BitVec, UnionFind) and std.text.* (Unicode NFC/NFD/graphemes, formatting, ReDoS-free Thompson NFA regex, glob).",
    summary:
      "How Demantoid's collection and text modules combine Ruby-level ergonomics with zero-GC monomorphized performance: `Iterator[T]`, `Enumerable[T]` zero-GC default methods, lazy iterator combinators, generic data structures and introsort, `extend StrView` helpers, full Unicode normalization and grapheme segmentation, linear-time Thompson NFA regex, and glob matching.",
    badges: ["std.col.*", "Enumerable[T]", "std.text.*", "Unicode", "Thompson NFA"],
    sections: [
      {
        id: "col-overview-and-enumerable",
        title: "Zero-GC Generics, `Iterator[T]` & `Enumerable[T]`",
        blocks: [
          {
            type: "p",
            text: "Demantoid's collection layer ([std.col.iter](#stdlib/std.col.iter), [std.col.map](#stdlib/std.col.map), [std.col.set](#stdlib/std.col.set), [std.col.deque](#stdlib/std.col.deque), [std.col.array](#stdlib/std.col.array), [std.col.algo](#stdlib/std.col.algo), [std.col.range](#stdlib/std.col.range)) is **100% monomorphized** at compile time. There is no boxed `Object` hierarchy, no hidden heap closure allocation when you pass a block, and no garbage collector scanning your maps or queues."
          },
          {
            type: "p",
            text: "Two complementary traits in [std.col.iter](#stdlib/std.col.iter) unify iteration across the entire standard library:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`Enumerable[T]` (push-based, Ruby ergonomics):** implement a single `def each` method that yields elements, and your type automatically inherits zero-GC inlined default methods (`map`, `select`, `reject`, `each_with_index`, `first`, `to_a`, `any?`, `all?`, `count`, `reduce`). Because blocks inline at the call site, a `select` or `map` loop compiles down to the same machine code as a hand-written `while` loop.",
              "**`Iterator[T]` (pull-based, lazy pipelines):** implement `def next! -> Option[T]`, and compose zero-allocation lazy adapters — `TakeIter[I, T]`, `DropIter[I, T]`, `StepByIter[I, T]`, `ZipIter[A, B, IA, IB]`, and `EnumerateIter[I, T]` — via `iter.take_iter`, `iter.drop_iter`, `iter.step_by_iter`, `iter.zip_iter`, and `iter.enumerate_iter`. Nothing allocates an intermediate `Array` until you consume the pipeline."
            ]
          },
          {
            type: "concept",
            why: "In GC languages, chaining `.drop(2).take(10).zip(other)` either allocates temporary arrays or heap-allocated iterator closures. In Demantoid, lazy iterator structs live on the stack and monomorphize into a single fused loop.",
            when: "Use `Enumerable[T]` (`each`, `map`, `select`) for ergonomic single-pass collection transforms, and `Iterator[T]` lazy adapters (`RangeIter`, `ArrayIter[T]`, `TakeIter`, `ZipIter`) when streaming large sequences or bounding work with early termination.",
            how: "Both traits rely on compile-time specialization: `Enumerable[T]` inlines `yield` blocks with zero closure heap frames, while `Iterator[T]` wraps state in stack structs whose `next!` calls LLVM devirtualizes and unrolls."
          },
          {
            type: "p",
            text: "What happens if you keep calling `next!` on an exhausted `Iterator[T]`? It safely continues returning `None` without panicking. When you need to materialize a lazy iterator into an `Array`, consume it with `for x in iter` (or call `.to_array!` on `RangeIter` / `.to_a` on `Enumerable[T]` types)."
          },
          {
            type: "table",
            caption: "The 7 `std.col.*` modules at a glance",
            headers: ["Module", "Key types & algorithms", "When to reach for it"],
            rows: [
              [
                "[std.col.iter](#stdlib/std.col.iter)",
                "`Iterator[T]`, `Enumerable[T]`, `RangeIter`, `ArrayIter[T]`, `TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`",
                "Lazy pipelines, custom iterable types, stepped ranges without materializing arrays."
              ],
              [
                "[std.col.map](#stdlib/std.col.map)",
                "`Map[K, V]` (`for (k, v) in map`), `map.tally`, `map.group_by`",
                "O(1) hash maps, frequency histograms, grouping records by key."
              ],
              [
                "[std.col.set](#stdlib/std.col.set)",
                "`Set[T]` (`union`, `intersection`, `difference`, `subset?`, `disjoint?`)",
                "Deduplication, membership testing, and set algebra over any `Hashable + Equatable` type."
              ],
              [
                "[std.col.deque](#stdlib/std.col.deque)",
                "`Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, `UnionFind`",
                "Ring-buffer queues, priority queues (min-heap), bounded caches, compact bitsets, connected components."
              ],
              [
                "[std.col.array](#stdlib/std.col.array)",
                "`chunks`, `windows`, `flatten`, `uniq`, `zip`, `join`, `min`, `max`, `sum_i64`",
                "Sliding windows, batching, deduplication, and formatting array elements."
              ],
              [
                "[std.col.algo](#stdlib/std.col.algo)",
                "`sort![T]` (introsort), `binary_search`, `lower_bound`, `upper_bound`, `dedup!`, `levenshtein`",
                "In-place O(N log N) sorting, O(log N) lookups, and edit distance."
              ],
              [
                "[std.col.range](#stdlib/std.col.range)",
                "`IntRange` (implements `Enumerable[Int64]`), `range.intersect`",
                "Half-open/inclusive integer intervals, stepping, and interval overlap math."
              ]
            ]
          }
        ]
      },
      {
        id: "col-structures-and-algo",
        title: "Choosing Structures in `std.col.*` (`Map`, `Set`, `Deque`, `Heap`, `LRU`, `algo`)",
        blocks: [
          {
            type: "p",
            text: "Every container in `std.col.*` follows Demantoid's **MVS naming discipline**: read-only queries (`size`, `has?`, `get`, `peek`, `empty?`) never mutate, while mutators carry the `!` suffix (`set!`, `delete!`, `push_front!`, `pop_back!`, `put!`, `union!`). `Map[K, V]` supports ergonomic tuple iteration (`for (k, v) in m`) plus high-level aggregation helpers like `map.tally(words)` and `map.group_by`."
          },
          {
            type: "p",
            text: "For systems algorithms, [std.col.deque](#stdlib/std.col.deque) bundles five battle-tested structures in one module: a double-ended ring buffer (`Deque[T]`), a generic min-heap (`BinaryHeap[T]`), an O(1) bounded eviction cache (`LruCache[K, V].with_capacity(n)`), a dynamically growing `BitVec`, and a path-compressed disjoint-set union (`UnionFind`). Meanwhile, [std.col.algo](#stdlib/std.col.algo) provides generic introsort (`algo.sort!(mut xs)`) that works on both `Int64` and `String` (or any `Comparable` type), paired with `binary_search`, `lower_bound`, `upper_bound`, `dedup!`, and `levenshtein`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Composing `Map`, `LruCache`, `BinaryHeap`, `UnionFind`, and generic `algo.sort!`",
            code: "import std.col.map\nimport std.col.deque\nimport std.col.algo\nimport std.col.array\n\ndef collection_tour\n  # 1. Frequency counting with map.tally + tuple iteration\n  words = Array[String].new\n  words.push!(\"ruby\")\n  words.push!(\"rust\")\n  words.push!(\"ruby\")\n  counts = map.tally(words)\n  for (word, freq) in counts\n    puts \"#{word}: #{freq}\"\n  end\n\n  # 2. Bounded O(1) LRU cache\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"a\".to_string, 1)\n  cache.put!(\"b\".to_string, 2)\n  _ = cache.get!(\"a\".to_string)   # promotes \"a\" to most-recently-used\n  cache.put!(\"c\".to_string, 3)    # evicts \"b\"\n  assert !cache.has?(\"b\".to_string) && cache.has?(\"a\".to_string)\n\n  # 3. Generic in-place introsort + binary search + deduplication\n  nums = [42, -5, 19, 7, 7, 0]\n  algo.sort!(mut nums)\n  assert (algo.binary_search(nums, 19) ?? -1) == 4\n  algo.dedup!(mut nums)\n  assert array.join(nums, \",\") == \"-5,0,7,19,42\"\n\n  # 4. Disjoint-set connected components\n  dsu = UnionFind.new(5)\n  _ = dsu.union!(0, 1)\n  _ = dsu.union!(1, 2)\n  assert dsu.connected!(0, 2) && dsu.component_size!(0) == 3\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Common `std.col.*` edge cases: missing keys, empty pops, sorting preconditions & owned keys",
            text: "**Missing keys & empty containers:** `Map.get(k)` returns `Option[V]` (`None` when absent — hence `?? 0`), and `Deque.pop_front!`/`pop_back!` as well as `BinaryHeap.pop!` return `Option[T]` (`None` when empty, never panicking). Any custom struct implementing `Hashable + Equatable` works as a `Map`/`Set` key. **Sorted preconditions & max-heaps:** both `algo.binary_search` and `algo.dedup!` require a sorted array first (`algo.sort!(mut nums)`), otherwise results are meaningless; `BinaryHeap[T]` is a min-heap by default — for a max-heap, negate numeric keys or wrap elements in a struct with reversed `Comparable`. **Why `\"a\".to_string`:** string literals are borrowed `StrView` slices (2nd-class non-storable views under MVS), so owning containers like `Map[String, V]` or `LruCache[String, V]` store owned `String` keys."
          }
        ]
      },
      {
        id: "text-unicode-regex-glob",
        title: "Strings, Full Unicode, Width-Aware Formatting, Thompson NFA Regex & Glob",
        blocks: [
          {
            type: "p",
            text: "Text processing in Demantoid spans five focused modules under `std.text.*`, all designed to accept zero-copy `StrView` slices (and auto-dispatch on owned `String` values without cloning):"
          },
          {
            type: "table",
            caption: "The 5 `std.text.*` modules",
            headers: ["Module", "Highlights", "Key guarantees"],
            rows: [
              [
                "[std.text.string](#stdlib/std.text.string)",
                "29 `extend StrView` methods: `dedent`, `snake_case`, `pascal_case`, `title_case`, `replace`, `count_substr`, `repeat`, trimming & splitting.",
                "Auto-dispatches on both `StrView` and owned `String`."
              ],
              [
                "[std.text.unicode](#stdlib/std.text.unicode)",
                "UTF-8 validation (`valid?`), `codepoints`, `char_count`, NFC/NFD normalization (`normalize_nfc`, `normalize_nfd`), `case_fold_eq?`, UAX #29 `graphemes` / `grapheme_count`, CJK/emoji `display_width`, safe `truncate` & `reverse`.",
                "Rejects overlong UTF-8 sequences and UTF-16 surrogates; never splits inside a multi-byte sequence or combining mark."
              ],
              [
                "[std.text.fmt](#stdlib/std.text.fmt)",
                "`hex_u64`, `bin_u64`, `oct_u64`, `int_grouped`, `bytes_human`, `sci_f64`, Unicode-width-aware `pad_left` / `pad_right`, ASCII `table`.",
                "Uses `unicode.display_width` so CJK and emoji columns align cleanly."
              ],
              [
                "[std.text.regex](#stdlib/std.text.regex)",
                "`Regex.compile` returning `Result[Regex, ParseError]`, `is_match?`, `find`, `find_all`, `replace`, `replace_all`, `split`.",
                "**Thompson NFA** engine: guaranteed `O(N · M)` linear time — 100% immune to ReDoS catastrophic backtracking."
              ],
              [
                "[std.text.glob](#stdlib/std.text.glob)",
                "`glob.match?` (supports `*`, `?`, and recursive `**`), `glob.filter`.",
                "Fast path filtering for build tools, linters, and file walkers."
              ]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Why Thompson NFA matters in production (`std.text.regex`)",
            text: "Backtracking regex engines (PCRE, Python `re`, JavaScript `RegExp`) take exponential `O(2^N)` time on adversarial inputs like matching `(a+)+b` against 60 `'a'` characters followed by `'c'`, enabling Regular Expression Denial-of-Service (ReDoS). Demantoid's [std.text.regex](#stdlib/std.text.regex) simulates all active NFA states in lockstep in strict `O(N · M)` time — the exact same pathological test in `programs/26_std_collections_regex_unicode.dm` finishes in under a millisecond."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if a regex uses backreferences/lookarounds or receives invalid UTF-8?",
            text: "**Intentional regex limits:** to guarantee ReDoS-free linear time, `Regex.compile` intentionally rejects backreferences (`\\1`), lookarounds (`(?=...)`), and malformed syntax with `Err(ParseError)`. **Untrusted UTF-8 & length units:** validate external input first with `unicode.valid?`, and pick the right unit: `.size` measures UTF-8 **bytes**, `unicode.char_count` counts **Unicode scalar values** (code points), `unicode.grapheme_count` counts **user-perceived characters** (UAX #29 grapheme clusters such as combining accents or ZWJ emoji), and `unicode.display_width` measures **terminal columns** (2 cells for CJK and wide emoji)."
          }
        ]
      },
      {
        id: "col-text-pipeline-example",
        title: "Putting It Together: Unicode-Safe Log & Path Analyzer",
        blocks: [
          {
            type: "p",
            text: "The standalone program below combines [std.col.iter](#stdlib/std.col.iter), [std.col.map](#stdlib/std.col.map), [std.col.algo](#stdlib/std.col.algo), [std.text.unicode](#stdlib/std.text.unicode), [std.text.regex](#stdlib/std.text.regex), [std.text.glob](#stdlib/std.text.glob), and [std.text.fmt](#stdlib/std.text.fmt) into a compact, zero-GC pipeline:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Complete pipeline: lazy iterators, `Map`, `algo.sort!`, Unicode NFC, Thompson NFA regex & glob",
            code: "module StdColTextPipeline\n\nimport std.col.iter\nimport std.col.map\nimport std.col.algo\nimport std.text.unicode\nimport std.text.regex\nimport std.text.glob\nimport std.text.fmt\n\ndef main -> Int64\n  # 1. Lazy iterator pipeline: sum even numbers in [0, 10) without allocating an Array\n  even_sum = iter.range_iter_step(0, 10, 2).sum!\n  assert even_sum == 20\n\n  # 2. Extract status codes with linear-time Thompson NFA regex and tally them\n  re_status = Regex.compile(\"status=[0-9]+\") or return 1\n  log_blob = \"GET /api status=200; POST /auth status=401; GET /health status=200\"\n  matches = re_status.find_all(log_blob)\n  tags = Array[String].new\n  i = 0\n  while i < matches.size.to_int\n    tags.push!(matches[i].as_str.to_string)\n    i += 1\n  end\n  counts = map.tally(tags)\n  assert (counts.get(\"status=200\") ?? 0) == 2\n  assert (counts.get(\"status=401\") ?? 0) == 1\n\n  # 3. Unicode NFC normalization & case-folding equivalence\n  accent = unicode.encode_char(0x0301) or return 1\n  decomposed = \"cafe\" + accent\n  assert unicode.normalize_nfc(decomposed) == \"café\"\n  assert unicode.case_fold_eq?(\"CAFÉ\", decomposed)\n  assert unicode.display_width(\"日本語\") == 6\n\n  # 4. Glob filtering + generic introsort + human-readable formatting\n  paths = Array[String].new\n  paths.push!(\"src/net/http.dm\")\n  paths.push!(\"src/col/map.dm\")\n  paths.push!(\"README.md\")\n  dm_files = glob.filter(\"src/**/*.dm\", paths)\n  algo.sort!(mut dm_files)\n  assert dm_files.size == 2_u64 && dm_files[0] == \"src/col/map.dm\"\n  assert fmt.bytes_human(2048_u64) == \"2.00 KiB\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What is the key architectural difference between `Enumerable[T]` and `Iterator[T]` in `std.col.iter`?",
        options: [
          "`Enumerable[T]` requires a garbage collector while `Iterator[T]` is `no_alloc`",
          "`Enumerable[T]` is push-based with zero-GC inlined default methods (`map`, `select`), while `Iterator[T]` is pull-based (`next!`) for lazy zero-alloc combinators (`TakeIter`, `ZipIter`)",
          "`Iterator[T]` only works on `Int64`, whereas `Enumerable[T]` works on any type",
          "They are identical aliases for the same trait"
        ],
        answerIndex: 1,
        explanation:
          "`Enumerable[T]` derives Ruby-style inlined default methods from a single `each`, whereas `Iterator[T]` exposes pull-based `next! -> Option[T]` so lazy adapters (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`) can compose on the stack without intermediate arrays."
      },
      {
        question: "Why is `std.text.regex` immune to Regular Expression Denial-of-Service (ReDoS) attacks?",
        options: [
          "It caps input strings at 1 KiB",
          "It compiles patterns to a Thompson NFA that executes in guaranteed `O(N · M)` linear time without exponential backtracking",
          "It spawns a watchdog thread that kills slow matches after 100 ms",
          "It forbids quantifiers like `+` and `*`"
        ],
        answerIndex: 1,
        explanation:
          "Because `std.text.regex` simulates NFA states in lockstep (Thompson NFA), even pathological patterns like `(a+)+b` run in strict `O(N · M)` time."
      },
      {
        question: "Which function in `std.text.unicode` compares `\"CAFÉ\"` (precomposed `U+00E9`) and `\"cafe\\u0301\"` (decomposed `'e' + U+0301`) as equal?",
        options: [
          "`unicode.valid?`",
          "`unicode.display_width`",
          "`unicode.case_fold_eq?`",
          "`unicode.grapheme_count`"
        ],
        answerIndex: 2,
        explanation:
          "`unicode.case_fold_eq?` is NFD-aware and handles non-ASCII Latin/Greek case folding, recognizing precomposed and decomposed accented characters as equivalent."
      },
      {
        question: "Which module in `std.col.*` provides `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, and `UnionFind`?",
        options: [
          "`std.col.array`",
          "`std.col.algo`",
          "`std.col.deque`",
          "`std.col.set`"
        ],
        answerIndex: 2,
        explanation:
          "`std.col.deque` bundles `Deque[T]`, `BinaryHeap[T]` (min-heap), `LruCache[K, V]`, `BitVec`, and `UnionFind`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 6.2: STREAMING I/O, FILESYSTEM, PURE COMPRESSION & OS/CLI/TIME
  // ===========================================================================
  {
    slug: "std-io-fs-and-os",
    part: "bloque-6",
    number: "6.2",
    title: "Streaming I/O, Filesystem, Pure Compression & OS/CLI/Time",
    shortTitle: "I/O, FS, Compress & OS",
    level: "Intermediate",
    readMinutes: 17,
    cardSummary:
      "Composable Reader/Writer/Seeker traits, RAII File/TempDir, verified path-traversal guards, pure-Demantoid DEFLATE/Gzip/LZ4/TAR, and std.os.* (sys, Command, Duration/TZif, CLI, Term, Log).",
    summary:
      "Building reliable systems utilities with Demantoid's I/O and OS domains: generic `Reader`/`Writer`/`Seeker` adapters (`BufReader`, `BufWriter`, `Cursor`), deterministic RAII filesystem handles and atomic writes, verified zip-slip and path-traversal guards, 100% pure-Demantoid compression/archives, shell-injection-free `Command`, RFC 8536 TZif timezones, CLI parsing, and structured logging.",
    badges: ["std.io.*", "RAII", "Pure Gzip/TAR", "std.os.*", "TZif"],
    sections: [
      {
        id: "io-traits-and-adapters",
        title: "Composable `Reader`, `Writer`, `Seeker` & Buffered Adapters",
        blocks: [
          {
            type: "p",
            text: "At the heart of [std.io](#stdlib/std.io) sit three minimal, composable traits — `Reader`, `Writer`, and `Seeker` (with `SeekFrom::Start`, `Current`, `End`) — all returning typed `Result[T, IoError]` from [std.error](#stdlib/std.error). Because files (`File`), network sockets (`TcpStream`, `UnixStream`), TLS streams (`TlsStream`), and in-memory buffers (`Cursor`) all implement these traits, any generic algorithm works seamlessly across all of them:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Generic streaming algorithms:** `io.read_all![R: Reader]`, `io.read_exact!`, `io.read_to_string!`, `io.write_all![W: Writer]`, and `io.copy![R: Reader, W: Writer]` transfer data without hardcoding a concrete transport.",
              "**Zero-overhead buffered adapters:** `BufReader[R: Reader]` and `BufWriter[W: Writer]` coalesce tiny reads and writes into syscall-sized chunks (with formally verified `buf_cap_clamp` bounds). `BufWriter` implements `impl Drop`, flushing buffered bytes automatically when it leaves scope.",
              "**In-memory `Cursor` & [std.io.bytes](#stdlib/std.io.bytes):** `Cursor` implements `Reader`, `Writer`, and `Seeker` over a growable byte buffer — ideal for unit-testing protocol codecs, CSV writers (`csv.write_row!(mut cur, row)`), WebSocket frames, and structured loggers (`log.write_entry!(mut cur, ...)`) without touching disk or sockets."
            ]
          },
          {
            type: "concept",
            why: "Coupling parsers, loggers, or serializers directly to `File` or `TcpStream` makes them hard to compose and painful to test.",
            when: "Write your I/O functions against `[R: Reader]` or `[W: Writer]` whenever you only need sequential byte streams; wrap hot loops in `BufReader`/`BufWriter`.",
            how: "Generic trait bounds in Demantoid are monomorphized at compile time, so `io.copy!(mut reader, mut writer)` incurs zero dynamic dispatch overhead."
          },
          {
            type: "code",
            lang: "dm",
            title: "Buffered `BufWriter[Cursor]` and generic `io.copy!` (`std.io`)",
            code: "import std.io\nimport std.error\n\ndef buffered_copy_demo -> Result[String, IoError]\n  mut src = Cursor.from_str(\"line 1\\nline 2\\n\")\n  mut dst = Cursor.new\n  mut bw  = BufWriter[Cursor].with_capacity(take dst, 256)\n  _ = try io.copy!(mut src, mut bw)\n  try bw.flush!\n  inner = bw.into_inner!\n  Ok(inner.to_string)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Why call `try bw.flush!` if `BufWriter` already flushes in `Drop`? (plus `read_exact!` vs `read_all!`)",
            text: "Because `def drop!` cannot return a `Result`, any I/O error (disk full, broken pipe, or socket reset) during an implicit drop flush is silently discarded. Whenever durability matters, always call `try bw.flush!` explicitly before dropping. On the read side, distinguish `io.read_exact!` (returns `Err(IoError)` on premature EOF before filling the requested byte count) from `io.read_all!` (reads cleanly until EOF and returns `Ok(bytes)`)."
          }
        ]
      },
      {
        id: "fs-path-and-compress",
        title: "RAII Filesystem, Verified Path-Traversal Guards & Pure-Demantoid Compression",
        blocks: [
          {
            type: "p",
            text: "The remaining modules under `std.io.*` pair deterministic RAII cleanup with formal security invariants:"
          },
          {
            type: "table",
            caption: "Filesystem, path, and compression modules under `std.io.*`",
            headers: ["Module", "Core types & helpers", "Safety & design highlights"],
            rows: [
              [
                "[std.io.fs](#stdlib/std.io.fs)",
                "`File`, `OpenOptions`, `TempFile`, `TempDir`, `fs.write_atomic`, `fs.write_str_atomic`, `fs.walk`, `fs.stat`/`lstat`, `fs.realpath`",
                "`File`, `TempFile`, and `TempDir` implement `Drop` so descriptors and scratch directories never leak on early `try`/`return`. Atomic writes write to a sibling temp file and `rename`."
              ],
              [
                "[std.io.path](#stdlib/std.io.path)",
                "`FilePath`, `path.join`, `path.normalize`, `path.dirname`/`basename`/`stem`/`extname`, `path.is_within_root?`, `path.relative_to`",
                "`path.is_within_root?(root, target)` neutralizes `..` directory traversal before opening user-supplied paths."
              ],
              [
                "[std.io.compress](#stdlib/std.io.compress)",
                "DEFLATE (Dynamic Huffman + LZ77), Gzip (RFC 1952), Zlib (RFC 1950), LZ4, RLE, PKZIP (`ZipEntry`, `zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), Zstd (`zstd_*`/`tarzst_*`), `xxh64`, ustar TAR (`TarEntry`, `tar_pack`, `targz_pack`)",
                "100% pure Demantoid (zero `libz`/`liblz4`/`libzstd`/`libbz2` C dependencies!). Verifies CRC32, Adler32, and xxHash64 on decode, enforces output size caps against zip bombs, and rejects zip-slip paths via `compress.tar_safe_path?`."
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Pure-Demantoid ZIP, Zstd & Gzip roundtrip (`std.io.compress`)",
            code: "import std.io.compress\nimport std.error\n\ndef compress_formats_demo -> Result[Unit, IoError]\n  zip_bytes = try compress.zip_pack([ZipEntry.text_file(\"app.cfg\", \"mode=fast\\n\")])\n  entry = try compress.zip_extract_entry(zip_bytes, \"app.cfg\", 65_536)\n  assert entry.data_as_string == \"mode=fast\\n\"\n\n  raw = \"high-throughput telemetry payload\".as_bytes.to_array\n  zst = compress.zstd_compress(raw)\n  gz  = compress.gzip_compress(raw)\n  out_zst = try compress.zstd_decompress(zst, 65_536)\n  out_gz  = try compress.gzip_decompress(gz, 65_536)\n  assert compress.xxh64(out_zst, 0_u64) == compress.xxh64(out_gz, 0_u64)\n  Ok(Unit)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Symlinks, zip-slip, zip-bombs & I/O errors in `std.io.{fs,path,compress}`",
            text: "**Symlinks inside `root`:** `path.is_within_root?(root, target)` is purely lexical — on untrusted filesystems where a symlink inside `root` might point to `/etc/passwd`, canonicalize on disk with `fs.realpath` **before** calling `is_within_root?`. **Zip-bombs, corrupt streams & missing files:** every decompression function (`gzip_decompress`, `zlib_decompress`, `lz4_decompress`, `deflate_decompress`, `targz_unpack`) requires `max_out_bytes`, and `tar_pack`/`targz_unpack` reject parent escapes (`../`) and absolute paths via `compress.tar_safe_path?`. Corrupt checksums, truncated streams, payloads exceeding `max_out_bytes`, missing archive entries or files, and cross-filesystem renames all return typed `Err(IoError)` cleanly (zero panics)."
          }
        ]
      },
      {
        id: "os-sys-process-time-cli",
        title: "OS Primitives, Safe Subprocesses, Calendar/TZif Time, CLI, Terminal & Logging",
        blocks: [
          {
            type: "p",
            text: "The `std.os.*` domain covers everything a native CLI tool, daemon, or systems service needs from the operating system — without shelling out or leaking OS handles:"
          },
          {
            type: "table",
            caption: "The 8 `std.os.*` modules",
            headers: ["Module", "Key abstractions", "Why it stands out"],
            rows: [
              [
                "[std.os](#stdlib/std.os)",
                "`os.args`, `os.env`, `os.set_env!`, `os.cwd`, `os.exit!`",
                "Cross-platform process environment and working directory."
              ],
              [
                "[std.os.sys](#stdlib/std.os.sys)",
                "`OwnedFd`, `Pipe`, `Mmap` (`mmap_anon_rw`), `eventfd`, `memfd_create`, `poll_fd`, signal flags (`install_flag!`, `take_flag!`)",
                "RAII wrappers for raw POSIX descriptors and memory mappings plus verified `mmap_span_valid?` and `prot_is_wx?` guards."
              ],
              [
                "[std.os.process](#stdlib/std.os.process)",
                "`Command.new(prog)`, `.arg!`, `.env!`, `.cwd!`, `.output!`, `.spawn!`",
                "Passes an explicit `argv` array directly to `execvp` — **zero shell injection** because `/bin/sh -c` is never invoked."
              ],
              [
                "[std.os.time](#stdlib/std.os.time)",
                "`Duration` (`extend Int64`: `.ns`, `.us`, `.ms`, `.seconds`, `.minutes`, `.hours`, `.days`), `Instant`, `DateTime` (ISO-8601/RFC 3339/RFC 2822), `TimeZone` (pure-Demantoid RFC 8536 TZif parser)",
                "Verified Gregorian calendar kernels (`is_leap_year?`, `days_in_month`), monotonic benchmarking via `Instant`, and IANA timezone transitions without C `tzset` global-state races."
              ],
              [
                "[std.os.cli](#stdlib/std.os.cli)",
                "`CliSpec`, `CliArgs`, `cli.parse`",
                "Declarative flags, options, subcommands, and automatic `--help` generation with typed `ParseError`."
              ],
              [
                "[std.os.term](#stdlib/std.os.term)",
                "`isatty_stdout?`, `no_color?`, ANSI styles (`bold`, `green`, `red`, `cyan`), `TableBuilder`, cursor/alt-screen helpers",
                "Automatically respects the `NO_COLOR` convention and terminal TTY detection."
              ],
              [
                "[std.os.log](#stdlib/std.os.log)",
                "`LogLevel`, `LogRecord`, `Logger`, `log.info!` / `log.info_kv!`, generic `log.write_entry![W: Writer]`",
                "Structured text and JSON logging with zero-ceremony module-level helpers (`log.info!`, `log.info_kv!`) and generic `Writer` sinks."
              ],
              [
                "[std.os.ffi](#stdlib/std.os.ffi)",
                "`CStr`, `ffi.null?`, `ffi.from_cstr`, `ffi.c_memcmp`",
                "Auditable C FFI helpers covered in detail in [Ch. 4.4](#guide/c-ffi-and-audit)."
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Declarative CLI flags & `Duration` / `DateTime` (`std.os.cli` + `std.os.time`)",
            code: "import std.os.cli\nimport std.os.time\nimport std.error\n\ndef parse_cli_and_time(argv: Array[String]) -> Result[Int64, ParseError]\n  spec = CliSpec.new(\"worker\", \"Background job runner\")\n  spec.flag!(\"verbose\", \"v\", \"Enable debug logs\")\n  spec.option!(\"timeout-s\", \"t\", \"Job timeout in seconds\", \"30\")\n  args = try cli.parse(spec, argv)\n  secs = args.get_i64(\"timeout-s\") ?? 30\n  budget = secs.seconds.add(250.ms)\n  dt = DateTime.from_unix(1_735_689_600)\n  puts \"start=#{dt.to_iso8601} budget_ms=#{budget.as_ms}\"\n  Ok(budget.as_ms)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Subprocess exit codes, invalid CLI flags & `Instant` vs `DateTime`",
            text: "**`Command`:** a missing binary or spawn failure returns `Err(IoError)`, whereas a process that launches and exits with a non-zero exit code returns `Ok(Output)` — always inspect `out.status == 0`. **`std.os.cli`:** unknown flags or invalid integer values (such as `--timeout-s abc` parsed via `get_opt_i64`) return `Err(ParseError)` cleanly instead of silently falling back; `--help` is handled structurally via `help_requested?` and `help_text`. **`Instant` vs `DateTime`:** use monotonic `Instant` for elapsed durations and timeouts (immune to NTP jumps and DST transitions), and `DateTime` + TZif `TimeZone` for wall-clock timestamps and calendar display."
          }
        ]
      },
      {
        id: "io-os-pipeline-example",
        title: "Putting It Together: Safe Archive Packing, `Cursor` I/O & `Duration` Timing",
        blocks: [
          {
            type: "p",
            text: "Notice how naturally [std.io](#stdlib/std.io), [std.io.path](#stdlib/std.io.path), [std.io.compress](#stdlib/std.io.compress), and [std.os.time](#stdlib/std.os.time) compose in a single self-contained program:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Safe path guard, pure-Demantoid `.tar.gz` roundtrip, `Cursor` `Writer`, and `Duration` units",
            code: "module StdIoOsPipeline\n\nimport std.io\nimport std.io.path\nimport std.io.compress\nimport std.os.time\n\ndef main -> Int64\n  # 1. Verified path-traversal guard before touching any archive or filesystem entry\n  assert path.is_within_root?(\"/srv/app\", \"/srv/app/releases/v1.tar.gz\")\n  assert !path.is_within_root?(\"/srv/app\", \"/srv/app/../../etc/passwd\")\n\n  # 2. Pure-Demantoid ustar TAR + Gzip roundtrip (with zip-slip & zip-bomb caps)\n  entries = Array[TarEntry].new\n  entries.push!(TarEntry.dir(\"pkg\"))\n  entries.push!(TarEntry.text_file(\"pkg/config.toml\", \"port = 8080\\n\"))\n  tgz = compress.targz_pack(entries) or return 1\n  unpacked = compress.targz_unpack(tgz, 65536) or return 1\n  assert unpacked.size == 2_u64\n  assert unpacked[1].data_as_string == \"port = 8080\\n\"\n\n  # 3. Generic Writer via in-memory Cursor\n  cur = Cursor.new\n  _ = io.write_all!(mut cur, unpacked[1].data_as_string.as_bytes) or return 1\n  assert cur.to_string == \"port = 8080\\n\"\n\n  # 4. Ergonomic Duration units (extend Int64) + verified calendar helpers\n  timeout = 2.seconds.add(500.ms)\n  assert timeout.as_ms == 2500\n  assert time.is_leap_year?(2024) && !time.is_leap_year?(2100)\n  assert time.days_in_month(2024, 2) == 29\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `std.io.compress.gzip_decompress(data, max_out_bytes)` require an explicit `max_out_bytes` argument?",
        options: [
          "Because Demantoid arrays cannot grow dynamically",
          "To prevent zip-bomb attacks where a small compressed payload expands into unbounded memory",
          "Because RFC 1952 Gzip headers do not contain a checksum",
          "To match the C `zlib` ABI"
        ],
        answerIndex: 1,
        explanation:
          "Enforcing an explicit decompression ceiling guarantees that untrusted compressed payloads cannot exhaust RAM."
      },
      {
        question: "Why is `std.os.process.Command` immune to shell injection by construction?",
        options: [
          "It escapes every semicolon with a backslash before calling `/bin/sh`",
          "It passes each `.arg!(...)` directly in an `argv` array to `execvp` without invoking a shell",
          "It forbids spaces inside arguments",
          "It only executes binaries inside `/usr/bin`"
        ],
        answerIndex: 1,
        explanation:
          "`Command` builds an explicit `argv` vector and executes the binary directly, so metacharacters like `;`, `|`, or `$(...)` are never interpreted by a shell."
      },
      {
        question: "What happens if a function using `BufWriter[File]` or `TempDir` returns early via `try`?",
        options: [
          "The buffered bytes are lost and the temporary directory remains on disk",
          "Demantoid runs `impl Drop` deterministically on scope exit, flushing `BufWriter` and removing `TempDir`",
          "A background garbage collector cleans it up eventually",
          "The compiler rejects `try` inside functions that use `TempDir`"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid provides deterministic LIFO RAII (`impl Drop`), so `BufWriter`, `File`, `TempFile`, `TempDir`, `OwnedFd`, and `Mmap` clean up reliably on every exit path."
      },
      {
        question: "Which function in `std.io.path` guards against directory-traversal attacks like `../../etc/passwd`?",
        options: [
          "`path.extname`",
          "`path.is_within_root?`",
          "`path.to_posix`",
          "`path.list_sep`"
        ],
        answerIndex: 1,
        explanation:
          "`path.is_within_root?(root, target)` normalizes paths and checks that `target` stays strictly inside `root`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 6.3: NETWORKING, HTTPS/TLS 1.3, CRYPTOGRAPHY, VALUEARENA & SQLITE
  // ===========================================================================
  {
    slug: "std-net-crypto-and-data",
    part: "bloque-6",
    number: "6.3",
    title: "Networking, HTTPS/TLS 1.3, Cryptography, `ValueArena` & SQLite",
    shortTitle: "Net, Crypto & Data",
    level: "Intermediate",
    readMinutes: 19,
    cardSummary:
      "RAII sockets, DNS, OpenSSL TLS 1.3, HTTP/HTTPS & WebSockets; modern AEAD/X25519/Ed25519 crypto with volatile zeroize!; unified O(1) ValueArena for JSON/TOML/YAML; and typed SQLite.",
    summary:
      "Building full-stack networked services with zero GC: IPv4/IPv6/TCP/UDP/Unix sockets implementing `Reader`/`Writer`, TLS 1.3 via `std.net.tls`, `HttpClient`/`HttpRouter`/`HttpServer`/`HttpsServer` with automatic gzip and RFC 6455 WebSockets, authenticated cryptography with constant-time comparisons and volatile secret scrubbing, the unified `ValueArena` shared by JSON/TOML/YAML, and typed SQLite with `SqlValue::Null`, `Blob`, and transactions.",
    badges: ["std.net.*", "TLS 1.3", "std.crypto.*", "ValueArena", "SQLite"],
    sections: [
      {
        id: "net-tls-http-ws",
        title: "RAII Sockets, DNS, Native TLS 1.3 vs OpenSSL TLS, HTTP/HTTPS & WebSockets",
        blocks: [
          {
            type: "p",
            text: "Demantoid's networking stack (`std.net.*`) builds directly on `std.io`'s `Reader`/`Writer` traits and MVS RAII (`impl Drop`), so every socket and TLS session closes deterministically when it leaves scope — even under `task_scope` concurrency:"
          },
          {
            type: "table",
            caption: "The 6 `std.net.*` modules",
            headers: ["Module", "Key types & capabilities", "Production details"],
            rows: [
              [
                "[std.net](#stdlib/std.net)",
                "`Ipv4Addr`, `Ipv6Addr` (RFC 5952 `::` compression), `IpAddr`, `SocketAddr`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`",
                "Verified CIDR mask helpers (`valid_port?`, `cidr_prefix_mask`); all stream sockets implement `Reader`/`Writer` and RAII `Drop`."
              ],
              [
                "[std.net.dns](#stdlib/std.net.dns)",
                "`dns.lookup(host)` + RFC 1035 wire query codec",
                "Resolves hostnames to typed `IpAddr` values."
              ],
              [
                "[std.net.tls](#stdlib/std.net.tls)",
                "`TlsConfig` (SNI, `with_ca_file!`, `with_min_version!(0x0304_u16)`), `TlsStream` (`connect`, `accept_stream`, `protocol_version`)",
                "OpenSSL FFI TLS 1.2/1.3 (auto-linked only when imported) for legacy TLS 1.2 compatibility; for zero-C-dependency pure-Demantoid TLS 1.3, use [std.crypto.tls](#stdlib/std.crypto.tls) + [std.crypto.x509](#stdlib/std.crypto.x509)."
              ],
              [
                "[std.net.url](#stdlib/std.net.url)",
                "Zero-copy `UrlParts`, `url.parse_strict`, `QueryBuilder`, strict RFC 3986 percent-encoding",
                "Safe scheme guards and normalized paths without redundant allocations."
              ],
              [
                "[std.net.http](#stdlib/std.net.http)",
                "`HttpClient`, `http.get_json`, `HttpRouter`, `StatefulRouter[S]`, `HttpServer`, `HttpsServer`, `HttpRequest`, `HttpResponse`, `HttpHeaders`",
                "O(1) case-insensitive headers, typed stateful routing (`StatefulRouter[S]`), one-shot JSON fetches (`http.get_json`), CRLF/request-smuggling guards, chunked transfer encoding, **automatic Gzip decompression** via `std.io.compress`, multipart, and Server-Sent Events (SSE)."
              ],
              [
                "[std.net.ws](#stdlib/std.net.ws)",
                "`ws.accept_key`, `WsFrame`, generic `ws.write_frame!`/`ws.read_frame!`",
                "Full RFC 6455 framing over any `Reader`/`Writer` (including `TcpStream`, `TlsStream`, or `Cursor` for tests)."
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Invalid TLS certificates & HTTP 4xx/5xx responses",
            text: "**Default TLS verification:** `TlsConfig` verifies certificates against the system CA bundle (or a custom CA pinned via `with_ca_file!`), returning `Err(TlsError)` on expiry, untrusted issuers, or hostname/SAN mismatches (note in the loopback example below that `TlsConfig.default(\"localhost\")` matches the server certificate's `localhost` SAN even when dialing `127.0.0.1`). **HTTP 404/500 & redirects:** HTTP `4xx`/`5xx` server responses return `Ok(resp)` (always check `resp.status`), whereas DNS, socket, timeout, or TLS failures return `Err(...)`; automatic gzip decompression also enforces size caps against zip bombs."
          }
        ]
      },
      {
        id: "crypto-rand-encoding-uuid",
        title: "Modern Authenticated Cryptography, Constant-Time Safety & Encodings",
        blocks: [
          {
            type: "p",
            text: "Rather than exposing footgun raw block ciphers without authentication, [std.crypto](#stdlib/std.crypto) centers on modern, misuse-resistant primitives alongside [std.crypto.tls](#stdlib/std.crypto.tls), [std.crypto.x509](#stdlib/std.crypto.x509), [std.crypto.rand](#stdlib/std.crypto.rand), [std.crypto.encoding](#stdlib/std.crypto.encoding), and [std.crypto.uuid](#stdlib/std.crypto.uuid):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Hashing & KDFs ([std.crypto](#stdlib/std.crypto)):** SHA-256, SHA-384, SHA-512, SHA-3, BLAKE2s, HMAC-SHA256/384, HKDF-SHA256/384 (`crypto.hkdf_sha256`, `crypto.hkdf_sha384`), and PBKDF2.",
              "**Authenticated Encryption (AEAD):** ChaCha20-Poly1305, AES-128-GCM, and AES-256-GCM (`crypto.aes128_gcm_*`, `crypto.aes256_gcm_*`) with Associated Authenticated Data (AAD) and 16-byte authentication tags.",
              "**Asymmetric Key Agreement & Signatures:** X25519 Diffie-Hellman, Ed25519 signatures, NIST P-256 ECDH & ECDSA (`p256_ecdh`, `p256_sign`, `p256_verify`), plus RSA PKCS#1 v1.5 and RSA-PSS (`rsa_pss_sign_sha256`, `rsa_pss_verify_sha256`).",
              "**Pure-Demantoid Native TLS 1.3 & X.509 ([std.crypto.tls](#stdlib/std.crypto.tls), [std.crypto.x509](#stdlib/std.crypto.x509)):** Full RFC 8446 client/server handshakes (`NativeTlsStream`), ASN.1 DER/PEM codecs, X.509 v3 chain & hostname verification, and Ed25519 self-signed cert minting with **zero OpenSSL dependency**.",
              "**CSPRNG, Encodings & UUIDs:** OS-backed cryptographic randomness (`rand.csprng_bytes` in [std.crypto.rand](#stdlib/std.crypto.rand)), Hex/Base32/Base64/Base64URL in [std.crypto.encoding](#stdlib/std.crypto.encoding), and UUIDv4/v5/time-ordered v7 in [std.crypto.uuid](#stdlib/std.crypto.uuid)."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Pure-Demantoid Native TLS 1.3 + X.509 & NIST P-256 signing (`std.crypto.{tls,x509}` + `std.crypto`)",
            code: "import std.crypto\nimport std.crypto.x509\nimport std.crypto.tls\nimport std.error\n\ndef native_pki_and_p256_demo -> Result[Unit, CryptoError]\n  # 1. NIST P-256 ECDSA sign & verify (RFC 6979 deterministic)\n  mut priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  priv[31] = 19_u8\n  pub_k = try crypto.p256_public_key(priv)\n  sig = try crypto.p256_sign(priv, \"release-v0.2\".as_bytes)\n  assert crypto.p256_verify(pub_k.as_bytes, \"release-v0.2\".as_bytes, sig.as_bytes)\n  crypto.zeroize_fixed32!(mut priv)\n\n  # 2. Pure-Demantoid X.509 v3 cert minting + chain/hostname check (zero OpenSSL)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(7_u8)\n  der = x509.generate_self_signed_ed25519_der(seed, \"edge.demantoid.dev\")\n  cert = try x509.parse_cert_der(der.as_bytes)\n  try x509.verify_cert_chain([cert], [cert], \"edge.demantoid.dev\")\n  assert tls.tls13_record_ciphertext_len(1024) == 1041\n  Ok(Unit)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Side-channel hygiene: `ct_eq?` and volatile `zeroize!`",
            text: "Never compare MACs, HMACs, or shared secrets with `==` (which short-circuits on the first differing byte and leaks timing information). Always use `crypto.ct_eq?` or `crypto.ct_eq_fixed32?`. Likewise, scrub ephemeral private keys and session keys before returning with `crypto.zeroize!` or `crypto.zeroize_fixed32!`, which use a volatile write barrier so LLVM `-O3` dead-store elimination cannot optimize the wipe away."
          }
        ]
      },
      {
        id: "data-value-arena-and-sqlite",
        title: "Unified O(1) `ValueArena` (JSON/TOML/YAML), CSV/EnvFile & Typed SQLite",
        blocks: [
          {
            type: "concept",
            why: "Traditional JSON/YAML DOMs allocate one heap node per value and form recursive pointer trees that pressure allocators and complicate ownership without a GC.",
            when: "Use `ValueArena` whenever you parse configuration files, REST payloads, or convert between JSON, TOML, and YAML.",
            how: "`std.data.json`, `std.data.toml`, and `std.data.yaml` all parse into the exact same flat, indexed `ValueArena` from `std.data.value` — zero GC, zero pointer cycles, O(1) node indexing, typed object helpers (`obj_set_*`/`obj_get_*`), `#[derive(Serialize, Deserialize)]` integration, structured `ParseError(line, col)`, and instant cross-format serialization (`json.stringify(toml_arena)`)."
          },
          {
            type: "p",
            text: "Alongside the unified `ValueArena` trio ([std.data.value](#stdlib/std.data.value), [std.data.json](#stdlib/std.data.json), [std.data.toml](#stdlib/std.data.toml), [std.data.yaml](#stdlib/std.data.yaml)), the `std.data.*` domain includes:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**[std.data.csv](#stdlib/std.data.csv):** UTF-8 BOM handling, custom delimiters (e.g., `;` or `\\t`), header-based lookup (`get_by_header_with`), and streaming output to any `Writer` (`csv.write_row!(mut writer, row)`).",
              "**[std.data.envfile](#stdlib/std.data.envfile):** `.env` parsing (`dotenv_parse`, `dotenv_get_i64`, `dotenv_get_bool?`) and INI files with escape decoding and `${VAR}` interpolation.",
              "**[std.data.sqlite](#stdlib/std.data.sqlite):** RAII `SqliteDb` (`open`, `open_memory`), parameterized `PreparedStmt` (`bind_null!`, `bind_int!`, `bind_real!`, `bind_text!`, `bind_blob!`) that prevents SQL injection, explicit `begin!`/`commit!`/`rollback!` transactions (and auto-rollback `Transaction` guards), and strongly-typed `SqlValue` where `SqlValue::Null` is never confused with the literal text `\"NULL\"` and `SqlValue::Blob` preserves embedded `0x00` bytes intact."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Parameterized `PreparedStmt` & typed `SqlValue` (`std.data.sqlite`)",
            code: "import std.data.sqlite\nimport std.error\n\ndef sqlite_demo -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.exec!(\"CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, note TEXT)\")\n  stmt = try db.prepare(\"INSERT INTO items (id, name, note) VALUES (?1, ?2, ?3)\")\n  try stmt.bind_int!(1, 1)\n  try stmt.bind_text!(2, \"gem\")\n  try stmt.bind_null!(3)\n  try stmt.execute!\n\n  q = try db.prepare(\"SELECT name, note FROM items WHERE id = ?1\")\n  try q.bind_int!(1, 1)\n  rows = try q.query_all!\n  Ok(rows.size.to_i64)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Malformed `ValueArena` input, `SqlValue` matching & SQLite auto-rollback",
            text: "**JSON/TOML/YAML & type mismatches:** syntax errors return `Err(ParseError)` with exact `line` and `col`, and `arena.as_int(id)` returns `None` (no implicit string-to-int coercion) if a field contains `\"8443\"` instead of `8443`. **SQLite `SqlValue` & `Transaction`:** match columns exhaustively across `SqlValue::Null | SqlValue::Int(n) | SqlValue::Real(f) | SqlValue::Text(s) | SqlValue::Blob(b)`; an uncommitted `Transaction` automatically rolls back in `Drop` on any early `try` exit, and constraint violations or busy locks return typed `Err(DbError)`."
          }
        ]
      },
      {
        id: "net-crypto-data-example",
        title: "Putting It Together: `ValueArena`, Authenticated Crypto & Loopback HTTPS TLS 1.3",
        blocks: [
          {
            type: "p",
            text: "First, here is a standalone, checkable example combining cross-format `ValueArena` (TOML → JSON), X25519 + HKDF-SHA256 + AES-256-GCM authenticated encryption, and volatile key scrubbing:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Unified `ValueArena` (TOML → JSON) + X25519 / HKDF-SHA256 / AES-256-GCM + `zeroize!`",
            code: "module StdNetCryptoDataDemo\n\nimport std.data.value\nimport std.data.toml\nimport std.data.json\nimport std.crypto\nimport std.crypto.rand\n\ndef random32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef main -> Int64\n  # 1. Parse TOML into ValueArena, query O(1), and re-emit as JSON!\n  cfg_toml = \"[service]\\nname = \\\"ledger\\\"\\nport = 8443\\n\"\n  arena = toml.parse(cfg_toml) or return 1\n  port_id = arena.path(arena.root, \"service.port\") or return 1\n  assert (arena.as_int(port_id) ?? 0) == 8443\n  payload_json = json.stringify(arena)\n  assert payload_json.contains?(\"\\\"ledger\\\"\")\n\n  # 2. X25519 key agreement + HKDF-SHA256 + AES-256-GCM AEAD\n  alice_priv = random32\n  bob_priv = random32\n  shared_a = crypto.x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  shared_b = crypto.x25519(bob_priv, crypto.x25519_public_key(alice_priv))\n  assert crypto.ct_eq_fixed32?(shared_a, shared_b)\n\n  key_vec = crypto.hkdf_sha256(\"salt\".as_bytes, crypto.fixed32_to_hex(shared_a).as_bytes, \"cfg-aead\".as_bytes, 32)\n  aes_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    aes_key[i] = key_vec[i]\n    i += 1\n  end\n  nonce: FixedArray[UInt8, 12] = FixedArray.filled(7_u8)\n  sealed = crypto.aes256_gcm_encrypt(aes_key, nonce, \"config-v1\".as_bytes, payload_json.as_bytes)\n  opened = crypto.aes256_gcm_decrypt(aes_key, nonce, \"config-v1\".as_bytes, sealed.ciphertext.as_bytes, sealed.tag) or return 1\n  assert opened.size == payload_json.size.to_u64\n\n  # 3. Scrub secrets with volatile barrier before exit\n  crypto.zeroize_fixed32!(mut alice_priv)\n  crypto.zeroize_fixed32!(mut bob_priv)\n  crypto.zeroize_fixed32!(mut aes_key)\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "NEVER reuse an AEAD `(key, nonce)` pair in production",
            text: "The `nonce = FixedArray.filled(7_u8)` in the snippet above is **ONLY for deterministic doctests**. In production, **NEVER reuse a `(key, nonce)` pair** in AES-256-GCM or ChaCha20-Poly1305: nonce reuse catastrophically breaks both confidentiality and authentication. Always generate a fresh 12-byte nonce via `rand.csprng_bytes(12)` / `rand.csprng_fill!` (or a strictly unique counter per key). Moreover, any tampered ciphertext, AAD, or 16-byte tag causes `aes256_gcm_decrypt` / `chacha20_poly1305_decrypt` to return `Err(CryptoError)` with zero plaintext leaked."
          },
          {
            type: "p",
            text: "And here is how `programs/29_std_https_tls_gzip.dm` composes `task_scope`, `TcpListener`, `TlsStream`, `compress.gzip_compress`, and `HttpClient` to serve and consume a **TLS 1.3 + auto-gzip** endpoint with custom CA pinning:"
          },
          {
            type: "code",
            lang: "dm",
            title: "End-to-end TLS 1.3 + automatic Gzip (`programs/29_std_https_tls_gzip.dm`)",
            code: "import std.net\nimport std.net.tls\nimport std.net.http\nimport std.io.compress\n\ndef serve_and_fetch(cert_path: StrView, key_path: StrView) -> Result[String, String]\n  mut listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(\"bind failed\")\n  port = listener.local_port or return Err(\"port failed\")\n  payload = \"{\\\"service\\\":\\\"demantoid-https\\\",\\\"tls\\\":\\\"1.3\\\"}\"\n\n  task_scope do |s|\n    srv = s.spawn {\n      if Ok((stream, _peer)) = listener.accept!\n        if Ok(mut tstream) = TlsStream.accept_stream(take stream, cert_path, key_path)\n          if Ok(_req) = http.read_request_from!(mut tstream)\n            gz = compress.gzip_compress(payload.as_bytes.to_array)\n            resp = HttpResponse.bytes(200, \"application/json\", gz)\n            resp.set_header!(\"Content-Encoding\", \"gzip\")\n            _ = http.write_response_to!(mut tstream, resp)\n          end\n          tstream.close!\n        end\n      end\n    }\n\n    tls_cfg = TlsConfig.default(\"localhost\")\n    tls_cfg.with_ca_file!(cert_path)\n    tls_cfg.with_min_version!(0x0304_u16) # Require TLS 1.3\n\n    client = HttpClient.new\n    client.with_timeout!(5000)\n    client.with_tls_config!(tls_cfg)\n\n    resp = client.get(\"https://127.0.0.1:#{port}/api\") or return Err(\"get failed\")\n    assert resp.status == 200 && resp.body_str == payload.to_string\n    srv.join\n    Ok(resp.body_str)\n  end\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why do `std.data.json`, `std.data.toml`, and `std.data.yaml` all parse into `std.data.value.ValueArena`?",
        options: [
          "Because Demantoid does not support `enum` types",
          "To store parsed trees in a flat O(1) indexed arena with zero GC, zero pointer cycles, and instant cross-format serialization (e.g., TOML → JSON)",
          "Because SQLite requires `ValueArena` to store JSON columns",
          "To compress strings automatically with Gzip"
        ],
        answerIndex: 1,
        explanation:
          "Sharing a flat indexed `ValueArena` eliminates recursive heap pointer graphs, avoids reference cycles without a GC, and lets you parse TOML/YAML and emit JSON (or vice versa) directly."
      },
      {
        question: "What is the purpose of `crypto.zeroize_fixed32!(mut key)` in `std.crypto`?",
        options: [
          "It generates 32 cryptographically random zero bytes",
          "It wipes secret key bytes using a volatile write barrier so LLVM `-O3` dead-store elimination cannot remove the wipe",
          "It hashes the key with SHA-256",
          "It frees the key back to the global heap allocator"
        ],
        answerIndex: 1,
        explanation:
          "Without a volatile barrier, an optimizing compiler can legally delete a memset right before a stack variable goes out of scope. `zeroize!` guarantees the memory is actually cleared."
      },
      {
        question: "How does `std.data.sqlite` prevent confusion between a SQL `NULL` value and the literal string `\"NULL\"`?",
        options: [
          "It forbids inserting the string `\"NULL\"` into text columns",
          "It represents column values as a typed `SqlValue` ADT with distinct `SqlValue::Null` and `SqlValue::Text(String)` variants (plus `SqlValue::Blob` for raw binary)",
          "It encodes `NULL` as `0`",
          "It converts all `NULL` values to empty strings"
        ],
        answerIndex: 1,
        explanation:
          "`SqlValue` is a true sum type (`Null`, `Int`, `Real`, `Text`, `Blob`), so `SqlValue::Null` never collides with `SqlValue::Text(\"NULL\")` and binary blobs preserve embedded NUL bytes."
      },
      {
        question: "What happens when `HttpClient` receives an HTTP response with `Content-Encoding: gzip`?",
        options: [
          "It returns an error unless you link `libz` manually",
          "It automatically decompresses the body using Demantoid's pure `std.io.compress` Gzip decoder",
          "It strips the header and leaves the raw compressed bytes untouched",
          "It only works over plain HTTP, not HTTPS/TLS 1.3"
        ],
        answerIndex: 1,
        explanation:
          "`std.net.http.HttpClient` integrates directly with pure-Demantoid `std.io.compress` to transparently decompress `Content-Encoding: gzip` responses over both HTTP and HTTPS/TLS 1.3."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 6.4: NUMERICS, NO_ALLOC EXACT DECIMAL, BIGINT, STATS & SIMD LINALG
  // ===========================================================================
  {
    slug: "std-math-decimal-linalg",
    part: "bloque-6",
    number: "6.4",
    title: "Numerics, `no_alloc` Exact `Decimal`, `BigInt`, Stats & SIMD LinAlg",
    shortTitle: "Math, Decimal & LinAlg",
    level: "Intermediate",
    readMinutes: 15,
    cardSummary:
      "Verified integer math and Complex, 100% no_alloc exact base-10 Decimal (14+ verified theorems), arbitrary-precision BigInt, streaming Welford/Welch statistics, and SIMD Matrix/QR/Cholesky/FFT.",
    summary:
      "Scientific, financial, and signal-processing computation in Demantoid's `std.math*` domain: formally verified integer arithmetic and `Complex`, zero-heap exact `Decimal` with zero IEEE-754 drift, multi-limb `BigInt`, numerically stable streaming statistics (`WelfordStats`, `Summary5`, `LinearFit`, `WelchTTest`), and SIMD-accelerated linear algebra (`Matrix`, LU, QR, Cholesky) plus Radix-2 FFT.",
    badges: ["std.math.*", "no_alloc Decimal", "BigInt", "Stats", "SIMD LinAlg + FFT"],
    sections: [
      {
        id: "math-and-complex",
        title: "Extended Math, Verified Integer Kernels & `Complex`",
        blocks: [
          {
            type: "p",
            text: "Demantoid's numeric suite is split into five clean modules so embedded and financial programs only import what they need:"
          },
          {
            type: "table",
            caption: "The 5 `std.math*` modules",
            headers: ["Module", "Key types & functions", "Special properties"],
            rows: [
              [
                "[std.math](#stdlib/std.math)",
                "Verified `safe_div`, `midpoint`, `div_ceil`, `mod_euclid`, `clamp_i64`, `saturating_add`/`sub`; `mod_pow`, `ext_gcd`; `asin`/`acos`/`atan`/`sinh`/`cosh`/`tanh`/`hypot`/`expm1`/`ln1p`/`fma`; `Complex`",
                "Integer kernels carry `verified total def` proofs against overflow and division-by-zero; `Complex` supports rectangular and polar (`from_polar`, `exp`, `norm`, `arg`) arithmetic."
              ],
              [
                "[std.math.decimal](#stdlib/std.math.decimal)",
                "`Decimal` (`parse`, `from_cents`, `from_int`, `add`, `sub`, `mul`, `div`, `round`, `compare`, `format`)",
                "**100% `no_alloc`** (zero heap allocations!) with **14 formally verified theorems** inside the module — ideal for billing, accounting, and embedded/HFT ledgers."
              ],
              [
                "[std.math.bigint](#stdlib/std.math.bigint)",
                "`BigInt` (`from_i64`, `parse`, `add`, `sub`, `mul`, `pow`, `div_rem`, `gcd`, `mod_pow`, `to_s`)",
                "Arbitrary-precision signed multi-limb integers (e.g., `2^128`, `50!`, RSA-scale modular exponentiation)."
              ],
              [
                "[std.math.stats](#stdlib/std.math.stats)",
                "`WelfordStats`, `Summary5`, `LinearFit`, `WelchTTest`, `weighted_mean`, `skewness`, `kurtosis`, `spearman_corr`, `normal_pdf`/`cdf`, `t_test_welch`",
                "Single-pass Welford algorithm avoids catastrophic cancellation when computing variance over large or shifted streams."
              ],
              [
                "[std.math.linalg](#stdlib/std.math.linalg)",
                "`linalg.dot`, `Matrix`, `matmul`, `transpose`, `det`, `lu_solve`, `inverse`, `QrDecomp` (`qr_decomp`), `cholesky`, Radix-2 `fft`/`ifft`",
                "Uses hardware SIMD (`Vec4f64`) and `#[multiversion]` dispatch for dense vector/matrix kernels and complex FFT."
              ]
            ]
          }
        ]
      },
      {
        id: "decimal-and-bigint",
        title: "Zero-Drift `no_alloc` `Decimal` & Arbitrary-Precision `BigInt`",
        blocks: [
          {
            type: "concept",
            why: "Binary IEEE-754 floating-point cannot represent `0.1` or `0.2` exactly (`0.1 + 0.2 == 0.30000000000000004`), causing silent penny drift in invoices, tax calculations, and ledgers.",
            when: "Always use `std.math.decimal.Decimal` for currency, interest rates, and tax rules; use `std.math.bigint.BigInt` when exact integers exceed `Int128` (combinatorics, cryptography, exact rationals).",
            how: "`Decimal` packs its scaled base-10 value directly into stack fields under `no_alloc`, and formats into a stack buffer (`.format.eq_str?(...)`) without a single heap allocation."
          },
          {
            type: "compare",
            leftTitle: "Float64 binary drift (avoid for money)",
            leftLang: "dm",
            leftCode: "# Binary float cannot represent 0.10 or 0.20 exactly:\nsum = 0.10 + 0.20\n# sum == 0.30000000000000004 (NOT 0.30!)\n\n# Tax rounding accumulates silent errors across invoices:\nsubtotal = 19.99 * 3.0\ntax = subtotal * 0.0825\n# Requires ad-hoc epsilon hacks everywhere",
            rightTitle: "std.math.decimal (100% no_alloc & exact)",
            rightLang: "dm",
            rightCode: "import std.math.decimal\n\ndef invoice_total -> Result[Decimal, DecimalError]\n  d1 = try Decimal.parse(\"0.10\")\n  d2 = try Decimal.parse(\"0.20\")\n  d3 = try Decimal.parse(\"0.30\")\n  assert d1.add(d2).equals?(d3)\n\n  price = Decimal.from_cents(1999)          # 19.99\n  subtotal = price.mul(Decimal.from_int(3)) # 59.97\n  rate = try Decimal.parse(\"0.0825\")\n  tax = subtotal.mul(rate).round(2)\n  total = subtotal.add(tax)\n  assert total.format.eq_str?(\"64.92\")\n  Ok(total)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Division, banker's rounding & edge cases in `Decimal`, `math.safe_div`, and `BigInt`",
            text: "**`Decimal.div` & rounding modes:** `Decimal.div(other, target_scale) -> Result[Decimal, DecimalError]` requires an explicit `target_scale` (preventing infinite repeating expansions like `1 / 3`) and returns `Err(DecimalError)` on division by zero or overflow. Use `.round(places)` for round-half-away-from-zero or `.round_half_even(places)` for IEEE 754 banker's rounding. **`math.safe_div` & `BigInt`:** `math.safe_div(a, b)` statically enforces `b: NonZeroI64` and `!(a == Int64::MIN && b == -1)`; `BigInt.parse` returns `Result[BigInt, ParseError]` on malformed strings, and `BigInt.div_rem` rejects divisor `0` with `Err(ParseError)`."
          }
        ]
      },
      {
        id: "stats-and-simd-linalg",
        title: "Streaming Statistics (`WelfordStats`, `WelchTTest`) & SIMD LinAlg + Radix-2 FFT",
        blocks: [
          {
            type: "p",
            text: "For telemetry, A/B testing, and numerical modeling, [std.math.stats](#stdlib/std.math.stats) and [std.math.linalg](#stdlib/std.math.linalg) compose cleanly with zero external BLAS/LAPACK setup:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Streaming & hypothesis testing ([std.math.stats](#stdlib/std.math.stats)):** Feed unbounded metrics into `WelfordStats.empty` (`push!`, `mean`, `variance`, `stddev`) in O(1) memory, summarize arrays with `stats.summary(xs) -> Summary5`, fit trend lines with `stats.linear_regression(xs, ys) -> LinearFit`, and compare two A/B cohorts with unequal variances using `stats.t_test_welch(a, b) -> WelchTTest`.",
              "**SIMD Linear Algebra & Spectral Analysis ([std.math.linalg](#stdlib/std.math.linalg)):** `Matrix` supports SIMD-accelerated `matmul`, partial-pivoting `lu_solve`, `det`, `inverse`, Householder `qr_decomp` (`QrDecomp` where `Q * R == A` and `Q^T * Q == I`), symmetric positive-definite `cholesky`, and power-of-two Radix-2 `fft`/`ifft` over `Array[Complex]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Streaming `WelfordStats` & SIMD `Matrix` LU solve (`std.math.stats` + `std.math.linalg`)",
            code: "import std.math.stats\nimport std.math.linalg\n\ndef stats_and_linalg_demo -> Option[Float64]\n  mut w = WelfordStats.empty\n  for x in [10.0, 12.0, 14.0, 16.0]\n    w.push!(x)\n  end\n  fit = stats.linear_regression([1.0, 2.0, 3.0], [3.0, 5.0, 7.0])\n  a = Matrix.from_data(2, 2, [2.0, 1.0, 1.0, 3.0])\n  sol = linalg.lu_solve(a, [5.0, 10.0]) or return None\n  Some(w.mean + fit.slope + sol[0])\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Need raw SIMD lanes or GPU kernels?",
            text: "`std.math.linalg` builds on `std.core.simd` (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`) and `#[multiversion]`. When you want to write custom SIMD kernels or offload large matrix workloads to GPUs, see [Ch. 4.3 · Native SIMD & CPU Dispatch](#guide/simd-and-cpu-dispatch) and [Ch. 5.4 · Vendor-Neutral GPU Compute & ML](#guide/gpu-compute-and-ml)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Safe edge cases in `WelfordStats` and `std.math.linalg`",
            text: "**`WelfordStats` with 0 or 1 sample:** returns `0.0` cleanly — never `NaN` or division by zero (`variance` and `stddev` return `0.0` when `count == 0`; `sample_variance` and `sample_stddev` return `0.0` when `count < 2`). **Singular matrices, dimensions & FFT:** singular matrices in `lu_solve`/`inverse`, non-SPD matrices in `cholesky`, and dimension mismatches in `matmul` all return `Err(ParseError)` cleanly instead of panicking or producing silent garbage; for `linalg.fft`/`ifft`, power-of-two lengths run the `O(N log N)` Radix-2 FFT while non-power-of-two lengths fall back cleanly to an exact `O(N²)` DFT (and empty inputs return `[]`)."
          }
        ]
      },
      {
        id: "math-pipeline-example",
        title: "Putting It Together: Exact Invoice, `BigInt`, Streaming Stats & QR/FFT",
        blocks: [
          {
            type: "p",
            text: "The standalone program below exercises all five `std.math*` modules together:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "End-to-end `std.math*`: verified kernels, `Decimal`, `BigInt`, `WelfordStats`, `QrDecomp` & FFT",
            code: "module StdMathSuiteDemo\n\nimport std.math\nimport std.math.decimal\nimport std.math.bigint\nimport std.math.stats\nimport std.math.linalg\n\ndef main -> Int64\n  # 1. Verified overflow-safe integer math + Complex Euler identity\n  assert math.midpoint(10, 20) == 15\n  assert math.div_ceil(10, 3) == 4\n  euler = Complex.new(re: 0.0, im: math.PI).exp.add(Complex.one)\n  assert euler.approx_eq?(Complex.zero, 0.000001)\n\n  # 2. 100% no_alloc exact Decimal financial calculation\n  unit_price = Decimal.from_cents(1999)\n  subtotal = unit_price.mul(Decimal.from_int(3))\n  rate = Decimal.parse(\"0.0825\") or return 1\n  tax = subtotal.mul(rate).round(2)\n  assert subtotal.add(tax).format.eq_str?(\"64.92\")\n\n  # 3. Arbitrary-precision BigInt (2^128)\n  p128 = BigInt.from_i64(2).pow(128)\n  assert p128.to_s == \"340282366920938463463374607431768211456\"\n\n  # 4. Streaming WelfordStats + Welch t-test\n  w = WelfordStats.empty\n  w.push!(2.0)\n  w.push!(4.0)\n  w.push!(4.0)\n  w.push!(4.0)\n  w.push!(5.0)\n  w.push!(5.0)\n  w.push!(7.0)\n  w.push!(9.0)\n  assert math.approx_eq?(w.stddev, 2.0, 0.000001)\n  wt = stats.t_test_welch([10.0, 11.0, 12.0, 13.0, 14.0], [2.0, 3.0, 4.0, 5.0, 6.0])\n  assert math.approx_eq?(wt.mean_diff, 8.0, 0.000001)\n\n  # 5. SIMD Linear Algebra (LU + QR) & Radix-2 FFT/IFFT roundtrip\n  a = Matrix.from_data(3, 3, [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0])\n  sol = linalg.lu_solve(a, [3.0, 0.0, -1.0]) or return 1\n  assert math.approx_eq?(sol[0], 1.0, 0.000001) && math.approx_eq?(sol[1], 2.0, 0.000001)\n  qr = linalg.qr_decomp(a) or return 1\n  recon = linalg.matmul(qr.q, qr.r) or return 1\n  assert math.approx_eq?(recon.get(0, 1), 2.0, 0.000001)\n\n  sig = Array[Complex].with_capacity(4_u64)\n  sig.push!(Complex.new(re: 1.0, im: 0.0))\n  sig.push!(Complex.new(re: 2.0, im: 0.0))\n  sig.push!(Complex.new(re: 3.0, im: 0.0))\n  sig.push!(Complex.new(re: 4.0, im: 0.0))\n  recovered = linalg.ifft(linalg.fft(sig))\n  assert recovered[2].approx_eq?(sig[2], 0.000001)\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why can `std.math.decimal.Decimal` be used inside `no_alloc` embedded or high-frequency trading modules?",
        options: [
          "It delegates arithmetic to an external Python interpreter",
          "It is 100% `no_alloc` (stack-allocated base-10 representation and stack formatting) with formally verified invariants",
          "It silently falls back to `Float64` when `no_alloc` is enabled",
          "It only supports integer cents with no decimal point"
        ],
        answerIndex: 1,
        explanation:
          "`std.math.decimal` declares `no_alloc`, performs exact base-10 math purely on stack values, and proves its core invariants with the native Demantoid verifier."
      },
      {
        question: "What problem does `WelfordStats` in `std.math.stats` solve compared to the naive `E[X^2] - E[X]^2` variance formula?",
        options: [
          "It avoids catastrophic floating-point cancellation and computes mean/variance in a single O(1)-memory pass",
          "It sorts the input array in O(N) time",
          "It replaces `Float64` with `BigInt`",
          "It only works on integer histograms"
        ],
        answerIndex: 0,
        explanation:
          "Welford's online algorithm updates running mean and sum-of-squared-deviations in one pass with O(1) memory, staying numerically accurate even when values have large offsets."
      },
      {
        question: "Which decomposition in `std.math.linalg` factors a symmetric positive-definite (SPD) matrix into `L * L^T`?",
        options: [
          "`linalg.qr_decomp`",
          "`linalg.cholesky`",
          "`linalg.fft`",
          "`linalg.transpose`"
        ],
        answerIndex: 1,
        explanation:
          "`linalg.cholesky` computes the lower-triangular Cholesky factor `L` of an SPD matrix (returning `Err` if the matrix is not positive-definite)."
      },
      {
        question: "What input type does `linalg.fft` accept and return?",
        options: [
          "`Array[Int64]`",
          "`Array[Complex]` (from `std.math`)",
          "`Matrix`",
          "`Array[Decimal]`"
        ],
        answerIndex: 1,
        explanation:
          "`linalg.fft` and `linalg.ifft` operate on power-of-two `Array[Complex]` signals using a Radix-2 Cooley-Tukey FFT."
      }
    ]
  }
];
