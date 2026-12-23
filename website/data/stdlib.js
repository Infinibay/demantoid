// Demantoid Standard Library Catalog (62 Hierarchical Modules · 11 Domains)
// Auto-loaded via <script src="data/stdlib.js"></script> (compatible with file:// and serve.sh)

window.DEMANTOID_STDLIB = {
  domains: [
    {
      id: "root",
      label: "Root",
      prefix: "std",
      description:
        "Traits fundamentales con implementaciones sobre primitivos, jerarquía portable de errores estructurados y framework nativo de pruebas y micro-benchmarks."
    },
    {
      id: "core",
      label: "std.core.*",
      prefix: "std.core",
      description:
        "6 módulos 100% `no_alloc` (cero heap) para programación de sistemas, bare-metal, compilación cruzada y vectores SIMD nativos LLVM.",
      noAlloc: true
    },
    {
      id: "col",
      label: "std.col.*",
      prefix: "std.col",
      description:
        "Colecciones genéricas monomorfizadas, `Iterator[T]`, `Enumerable[T]` con métodos por defecto zero-GC, iteradores lazy, algoritmos de ordenación y rangos."
    },
    {
      id: "text",
      label: "std.text.*",
      prefix: "std.text",
      description:
        "Utilidades de strings estilo Ruby, Unicode RFC 3629 con case folding/NFC/NFD/grafemas, formateo consciente del ancho Unicode, regex Thompson NFA y glob sin ReDoS."
    },
    {
      id: "io",
      label: "std.io.*",
      prefix: "std.io",
      description:
        "Traits componibles `Reader`/`Writer`/`Seeker`, buffers, bytes zero-copy, sistema de archivos RAII, rutas seguras y compresión DEFLATE/Gzip/Zlib/LZ4/TAR en Demantoid puro."
    },
    {
      id: "os",
      label: "std.os.*",
      prefix: "std.os",
      description:
        "Entorno y argumentos del SO, syscalls POSIX (`OwnedFd`/`Pipe`/`Mmap`), subprocesos RAII, `Duration`/TZif, CLI declarativo, terminal ANSI, logging y C FFI."
    },
    {
      id: "sync",
      label: "std.sync.*",
      prefix: "std.sync",
      description:
        "Atómicos C11, mutexes/locks/semáforos/guardas, canales genéricos `Channel[T]` sobre `task_scope`, paralelismo de datos y reactor multi-fd (`PollSet` + `TimerQueue`)."
    },
    {
      id: "crypto",
      label: "std.crypto.*",
      prefix: "std.crypto",
      description:
        "Criptografía moderna pura con `zeroize!` volátil y `ct_eq?` constant-time (SHA-2/3, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-256-GCM, X25519, Ed25519), CSPRNG, codecs y UUID."
    },
    {
      id: "net",
      label: "std.net.*",
      prefix: "std.net",
      description:
        "Redes IPv4/IPv6/TCP/UDP/Unix RAII, DNS RFC 1035, TLS 1.2/1.3 real vía OpenSSL con auto-link aislado, URL zero-copy, HTTP/HTTPS cliente+servidor y WebSockets RFC 6455."
    },
    {
      id: "data",
      label: "std.data.*",
      prefix: "std.data",
      description:
        "DOM único `ValueArena` O(1) compartido entre JSON, TOML y YAML, CSV RFC 4180 streaming, `.env`/`.ini` y driver SQLite3 tipado con `PreparedStmt` RAII."
    },
    {
      id: "math",
      label: "std.math.*",
      prefix: "std.math",
      description:
        "Kernels enteros verificados, teoría de números, `Complex`, `Decimal` financiero `no_alloc`, `BigInt`, estadística Welford/OLS/Welch y álgebra lineal SIMD con FFT."
    }
  ],

  modules: [
    // =========================================================================
    // 1. ROOT (3)
    // =========================================================================
    {
      name: "std.prelude",
      domain: "root",
      sourceFile: "std/prelude.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Traits fundamentales (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`) implementados sobre tipos primitivos y predicados enteros verificados.",
      types: ["Equatable", "Comparable", "Hashable", "Printable", "Default", "Clone", "Error"],
      functions: [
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
      snippet:
        "import std.prelude\n\ndef demo_prelude\n  puts prelude.even?(42)              # => true\n  puts prelude.between?(7, 1, 10)     # => true\n  puts prelude.divisible_by?(24, 6)   # => true\n  prelude.print_printable(\"Demantoid\")\nend"
    },
    {
      name: "std.error",
      domain: "root",
      sourceFile: "std/error.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Jerarquía portable de errores estructurados con mapeo multiplataforma de `errno` a `IoErrorKind` más `ParseError` con línea/columna, `CryptoError`, `TlsError` y `DbError`.",
      types: ["IoErrorKind", "IoError", "ParseError", "CryptoError", "TlsError", "DbError"],
      functions: [
        "IoError.new_kind",
        "IoError.from_errno",
        "IoError.not_found?",
        "ParseError.at_src",
        "CryptoError.of",
        "TlsError.with_code",
        "DbError.of"
      ],
      snippet:
        "import std.error\n\ndef parse_positivo(src: Str, v: Int64) -> Result[Int64, ParseError]\n  return Err(ParseError.at_src(src, 0, \"se esperaba entero > 0\")) if v <= 0\n  Ok(v)\nend"
    },
    {
      name: "std.test",
      domain: "root",
      sourceFile: "std/test.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Harness nativo de pruebas y micro-benchmarks para suites `*_test.dm` ejecutadas con `dm test`, con aserciones genéricas y `BenchTimer` de nanosegundos.",
      types: ["BenchTimer"],
      functions: [
        "eq!",
        "ne!",
        "approx!",
        "true!",
        "false!",
        "ok!",
        "err!",
        "some!",
        "none!",
        "BenchTimer.start"
      ],
      snippet:
        "import std.test\n\ndef main\n  test.eq!(2 + 2, 4)\n  test.approx!(3.14159, 3.1416, 0.001)\n  t = BenchTimer.start(\"loop_10k\", 10_000)\n  10_000.times { |i| i * 2 }\n  t.report\nend"
    },

    // =========================================================================
    // 2. std.core.* (6 · 100% no_alloc)
    // =========================================================================
    {
      name: "std.core.bits",
      domain: "core",
      sourceFile: "std/core/bits.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Operaciones de bits por hardware (`popcount`, `clz`, `ctz`, rotaciones, `bswap`), bitsets en stack `BitSet64`/`BitSet256` y kernels verificados de alineación y aritmética saturada (`no_alloc`).",
      types: ["BitSet64", "BitSet256"],
      functions: [
        "popcount",
        "clz",
        "ctz",
        "rotl32",
        "rotr64",
        "is_pow2?",
        "next_pow2",
        "align_up",
        "align_down",
        "div_ceil",
        "saturating_add",
        "clamp"
      ],
      snippet:
        "import std.core.bits\n\ndef demo_bits\n  bs = BitSet64.new\n  bs.set!(3_u64)\n  bs.set!(17_u64)\n  aligned = bits.align_up(4097_u64, 4096_u64) # => 8192\n  puts \"bits=#{bs.count}, aligned=#{aligned}, pop=#{bits.popcount(0xFF_u64)}\"\nend"
    },
    {
      name: "std.core.endian",
      domain: "core",
      sourceFile: "std/core/endian.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Empaquetado/desempaquetado big-endian y little-endian verificado, byte-swaps y `view struct ByteReader` zero-copy sin heap ni `<'a>` (`no_alloc`).",
      types: ["ByteReader"],
      functions: [
        "pack_be_u16",
        "pack_le_u16",
        "pack_be_u32",
        "bswap16",
        "bswap32",
        "bswap64",
        "read_be_u16",
        "read_le_u32",
        "ByteReader.from_bytes"
      ],
      snippet:
        "import std.core.endian\n\ndef parse_header(raw: Bytes) -> UInt16\n  rd = ByteReader.from_bytes(raw)\n  magic = rd.read_be_u16!\n  _len  = rd.read_le_u32!\n  magic\nend"
    },
    {
      name: "std.core.checksum",
      domain: "core",
      sourceFile: "std/core/checksum.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Checksums embebidos y hashes no criptográficos sin heap: CRC-32 IEEE (4× unrolled) y streaming `Crc32`, CRC-32C, CRC-16/CCITT, CRC-64/ECMA, Adler-32, Fletcher-16, xxHash64 y SipHash-2-4.",
      types: ["Crc32"],
      functions: [
        "crc32_ieee",
        "crc32c",
        "crc16_ccitt",
        "crc64_ecma",
        "adler32",
        "fletcher16",
        "xor8",
        "xxhash64",
        "siphash24"
      ],
      snippet:
        "import std.core.checksum\n\ndef demo_crc(payload: Bytes)\n  crc = checksum.crc32_ieee(payload)\n  h64 = checksum.xxhash64(payload, 0_u64)\n  puts \"crc32=#{crc} xxh64=#{h64}\"\nend"
    },
    {
      name: "std.core.mem",
      domain: "core",
      sourceFile: "std/core/mem.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Matemática verificada de alineación y presupuestos, buffers circulares en stack (`RingBuf64`/`256`/`I64`), `FixedPool64`, `BumpArena256`, `PoolStats` y `extend Int64`/`UInt64` (`.kb`, `.mb`, `.gb`).",
      types: [
        "RingBuf64",
        "RingBuf256",
        "RingBufI64",
        "FixedPool64",
        "BumpArena256",
        "PoolStats",
        "GraphNode"
      ],
      functions: [
        "align_up",
        "align_page_up",
        "pad_bytes",
        "slab_slots",
        "kb",
        "mb",
        "gb",
        "zero_secure_64!",
        "ct_eq_64?"
      ],
      snippet:
        "import std.core.mem\n\ndef demo_mem\n  limite = 64.kb\n  rb = RingBuf256.new\n  rb.push!(0x41_u8)\n  b = rb.pop_or_zero!\n  puts \"limite=#{limite}B, byte=#{b}\"\nend"
    },
    {
      name: "std.core.mmio",
      domain: "core",
      sourceFile: "std/core/mmio.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Envoltorios tipados de registros MMIO de 32 y 64 bits (`MmioReg32`/`MmioReg64`) y manipulación de campos de bits con teoremas verificados de alineación y desplazamientos (`no_alloc`).",
      types: ["MmioReg32", "MmioReg64"],
      functions: [
        "align_reg32_up",
        "reg32_offset",
        "field_high_bit",
        "mask32",
        "extract32",
        "insert32",
        "set_bits32",
        "clear_bits32",
        "MmioReg32.at"
      ],
      snippet:
        "import std.core.mmio\n\ndef demo_mmio\n  ctrl = MmioReg32.at(0x4000_0000_u64, 0_u32)\n  ctrl.write_field!(4_u32, 3_u32, 5_u32)\n  modo = ctrl.read_field(4_u32, 3_u32)\n  puts \"aligned=#{ctrl.aligned?}, modo=#{modo}\"\nend"
    },
    {
      name: "std.core.simd",
      domain: "core",
      sourceFile: "std/core/simd.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Vectores SIMD portables acelerados por hardware que emiten IR vectorial nativo de LLVM (`<4 x double>`, `<4 x float>`, `<4 x i32>`, `<16 x i8>`) con kernels verificados de particionado (`no_alloc`).",
      types: ["Vec4f64", "Vec4f32", "Vec4i32", "Vec16u8"],
      functions: [
        "align4_down",
        "align16_down",
        "chunks4",
        "chunks16",
        "Vec4f64.from4",
        "Vec4f64.fma",
        "Vec4f64.dot",
        "Vec16u8.from_bytes"
      ],
      snippet:
        "import std.core.simd\n\ndef demo_simd\n  a = Vec4f64.from4(1.0, 2.0, 3.0, 4.0)\n  b = Vec4f64.from4(5.0, 6.0, 7.0, 8.0)\n  c = a.fma(b, Vec4f64.splat(1.0))\n  puts \"dot=#{a.dot(b)}, hsum=#{c.hsum}\"\nend"
    },

    // =========================================================================
    // 3. std.col.* (7 · genéricos)
    // =========================================================================
    {
      name: "std.col.iter",
      domain: "col",
      sourceFile: "std/col/iter.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Traits `Iterator[T]` y `Enumerable[T]` (con ~20 métodos por defecto zero-GC sobre `yield`), iteradores concretos (`RangeIter`, `ArrayIter[T]`) y adaptadores lazy (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`).",
      types: [
        "Iterator[T]",
        "Enumerable[T]",
        "RangeIter",
        "ArrayIter[T]",
        "TakeIter[I, T]",
        "DropIter[I, T]",
        "StepByIter[I, T]",
        "ZipIter[A, B, IA, IB]",
        "EnumerateIter[I, T]"
      ],
      functions: [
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
      snippet:
        "import std.col.iter\n\ndef demo_iter\n  r = iter.range_iter(0, 50)\n  pares = r.step_by(2).drop_iter(3).take_iter(5).to_a\n  puts \"Elementos: #{pares.size}\"\nend"
    },
    {
      name: "std.col.map",
      domain: "col",
      sourceFile: "std/col/map.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Tabla hash genérica de direccionamiento abierto `Map[K: Hashable + Equatable, V]` con *tombstones*, kernels de probing verificados, iteración `for (k, v) in map`, `tally` y `group_by`.",
      types: ["Map[K: Hashable + Equatable, V]", "MapIter[K, V]"],
      functions: [
        "Map.new",
        "Map.with_capacity",
        "map_probe_slot",
        "map_max_load",
        "tally",
        "group_by"
      ],
      snippet:
        "import std.col.map\n\ndef demo_map\n  conteo = map.tally([\"rojo\", \"verde\", \"rojo\", \"azul\"])\n  for (color, n) in conteo\n    puts \"#{color} => #{n}\"\n  end\nend"
    },
    {
      name: "std.col.set",
      domain: "col",
      sourceFile: "std/col/set.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Conjunto hash genérico `Set[T: Hashable + Equatable]` con `Enumerable[T]` y álgebra completa de conjuntos (`union`, `intersection`, `difference`, `subset?`, `disjoint?`).",
      types: ["Set[T: Hashable + Equatable]", "SetIter[T]"],
      functions: [
        "Set.new",
        "add!",
        "remove!",
        "has?",
        "union",
        "intersection",
        "difference",
        "subset?",
        "disjoint?"
      ],
      snippet:
        "import std.col.set\n\ndef demo_set\n  a = Set[Int64].new\n  a.add!(1); a.add!(2); a.add!(3)\n  b = Set[Int64].new\n  b.add!(2); b.add!(3); b.add!(4)\n  comun = a.intersection(b)\n  puts \"Intersección: #{comun.size}\"\nend"
    },
    {
      name: "std.col.deque",
      domain: "col",
      sourceFile: "std/col/deque.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Estructuras de datos genéricas con índices verificados: cola doble `Deque[T]`, cola de prioridad `BinaryHeap[T: Comparable]`, caché `LruCache[K, V]`, `BitVec` y `UnionFind`.",
      types: [
        "Deque[T]",
        "DequeIter[T]",
        "BinaryHeap[T: Comparable]",
        "LruCache[K: Hashable + Equatable, V]",
        "BitVec",
        "UnionFind"
      ],
      functions: [
        "ring_next",
        "ring_prev",
        "heap_parent",
        "heap_left",
        "heap_right",
        "Deque.new",
        "BinaryHeap.new",
        "LruCache.with_capacity",
        "UnionFind.new"
      ],
      snippet:
        "import std.col.deque\n\ndef demo_deque\n  cache = LruCache[String, Int64].with_capacity(64)\n  cache.put!(\"user:1\", 100)\n  uf = UnionFind.new(5)\n  uf.union!(0, 1)\n  puts \"hit=#{cache.get!(\"user:1\") ?? 0}, comps=#{uf.components}\"\nend"
    },
    {
      name: "std.col.array",
      domain: "col",
      sourceFile: "std/col/array.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Utilidades genéricas sobre `Array[T]`: partición `chunks`/`windows`, `flatten`, `uniq`, `zip`, `slice`, `concat`, `join`, `fill`, `sum_i64`/`sum_f64` y `linspace`.",
      types: [],
      functions: [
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
        "chunks",
        "windows",
        "flatten",
        "join",
        "linspace"
      ],
      snippet:
        "import std.col.array\n\ndef demo_array\n  datos = [1, 2, 2, 3, 4, 5]\n  unicos = array.uniq(datos)\n  lotes  = array.chunks(unicos, 2)\n  puts \"lotes=#{lotes.size}, texto=#{array.join(unicos, \", \")}\"\nend"
    },
    {
      name: "std.col.algo",
      domain: "col",
      sourceFile: "std/col/algo.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Algoritmos genéricos con kernels verificados: ordenación `sort![T: Comparable]`, `binary_search`, `lower_bound`/`upper_bound`, `dedup!`, `reverse!`, `kadane_f64` y distancia de `levenshtein`.",
      types: [],
      functions: [
        "bsearch_midpoint",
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
      snippet:
        "import std.col.algo\n\ndef demo_algo\n  nums = [42, 7, 19, 3, 25]\n  algo.sort!(mut nums)\n  pos = algo.binary_search(nums, 19) ?? -1\n  dist = algo.levenshtein(\"demantoid\", \"diamond\")\n  puts \"pos=#{pos}, dist=#{dist}\"\nend"
    },
    {
      name: "std.col.range",
      domain: "col",
      sourceFile: "std/col/range.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Representación de intervalos enteros `IntRange` (inclusivos o exclusivos) con suma de Gauss en O(1), `clamp`, intersección, `overlap?` e implementación de `Enumerable[Int64]`.",
      types: ["IntRange"],
      functions: [
        "IntRange.inclusive",
        "IntRange.exclusive",
        "range_len_excl",
        "range_len_incl",
        "range_sum_incl",
        "range_clamp_bound",
        "intersect"
      ],
      snippet:
        "import std.col.range\n\ndef demo_range\n  r = IntRange.inclusive(1, 100)\n  puts \"size=#{r.size}, sum_O1=#{r.sum}, clamp=#{r.clamp(150)}\"\nend"
    },

    // =========================================================================
    // 4. std.text.* (5)
    // =========================================================================
    {
      name: "std.text.string",
      domain: "text",
      sourceFile: "std/text/string.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Utilidades de cadenas estilo Ruby sin prefijos C: predicados y conversión ASCII verificados, `split`, `lines`, `words`, `replace`, `ljust`/`rjust`/`center`, `truncate`, `snake_case`, `kebab_case`, `camel_case` y `dedent`.",
      types: [],
      functions: [
        "ascii_to_lower",
        "ascii_to_upper",
        "index_of",
        "chomp",
        "split",
        "lines",
        "words",
        "replace",
        "ljust",
        "rjust",
        "center",
        "truncate",
        "snake_case",
        "kebab_case",
        "camel_case",
        "dedent"
      ],
      snippet:
        "import std.text.string\n\ndef demo_string\n  slug = string.kebab_case(\"Hola Mundo Demantoid\")\n  corto = string.truncate(slug, 14, \"...\")\n  puts \"#{slug} -> #{corto}\"\nend"
    },
    {
      name: "std.text.unicode",
      domain: "text",
      sourceFile: "std/text/unicode.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Códec UTF-8 estricto RFC 3629, ancho visual de columnas (`display_width`), case folding real (Latín/Griego/Cirílico), normalización NFC/NFD y segmentación de *grapheme clusters*.",
      types: [],
      functions: [
        "utf8_lead_len",
        "encoded_len",
        "valid?",
        "codepoints",
        "char_count",
        "display_width",
        "to_lower",
        "to_upper",
        "case_fold_eq?",
        "normalize_nfc",
        "normalize_nfd",
        "graphemes",
        "grapheme_count"
      ],
      snippet:
        "import std.text.unicode\n\ndef demo_unicode\n  txt = \"Café 💎\"\n  puts \"valid=#{unicode.valid?(txt)}, grafemas=#{unicode.grapheme_count(txt)}, ancho=#{unicode.display_width(txt)}\"\nend"
    },
    {
      name: "std.text.fmt",
      domain: "text",
      sourceFile: "std/text/fmt.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Formateo de texto de alta precisión: bases (`hex_u64`, `bin_u64`, `oct_u64`, `int_radix`), flotantes fijos/científicos, agrupación de miles, tamaños IEC (`bytes_human`), padding consciente de Unicode y tablas.",
      types: [],
      functions: [
        "pad_needed",
        "group_sep_count",
        "int_radix",
        "hex_u64",
        "bin_u64",
        "float_fixed",
        "int_grouped",
        "bytes_human",
        "sci_f64",
        "pad_left",
        "pad_right",
        "pad_center",
        "table"
      ],
      snippet:
        "import std.text.fmt\n\ndef demo_fmt\n  puts fmt.int_grouped(12_345_678, \",\")   # => 12,345,678\n  puts fmt.bytes_human(5_242_880_u64)     # => 5.0 MiB\n  puts fmt.float_fixed(3.1415926, 3)      # => 3.142\nend"
    },
    {
      name: "std.text.regex",
      domain: "text",
      sourceFile: "std/text/regex.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Motor de expresiones regulares Thompson NFA de tiempo lineal O(N·M), 100% inmune a ReDoS, con compilación validada (`ParseError`), búsqueda, reemplazo y `split`.",
      types: ["Regex", "RegexMatch"],
      functions: [
        "Regex.compile",
        "compile",
        "is_match?",
        "find",
        "find_all",
        "replace_all",
        "next_search_pos"
      ],
      snippet:
        "import std.text.regex\n\ndef demo_regex -> Result[Unit, ParseError]\n  re = try Regex.compile(r\"[a-z]+-[0-9]+\")\n  if m = re.find(\"ticket: dev-402 listo\")\n    puts \"Encontrado: #{m.as_str}\"\n  end\n  Ok(Unit)\nend"
    },
    {
      name: "std.text.glob",
      domain: "text",
      sourceFile: "std/text/glob.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Emparejador iterativo de patrones *glob* libre de backtracking/ReDoS O(P·T) con soporte para `*`, `?`, clases `[a-z]`/`[!a-z]` y rutas recursivas `**`.",
      types: [],
      functions: ["match?", "filter"],
      snippet:
        "import std.text.glob\n\ndef demo_glob\n  archivos = [\"src/main.dm\", \"src/core/bits.dm\", \"README.md\"]\n  solo_dm = glob.filter(\"src/**/*.dm\", archivos)\n  puts \"Coincidencias: #{solo_dm.size}\"\nend"
    },

    // =========================================================================
    // 5. std.io & std.io.* (5)
    // =========================================================================
    {
      name: "std.io",
      domain: "io",
      sourceFile: "std/io.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Traits componibles `Reader`, `Writer` y `Seeker`, adaptadores con buffer `BufReader[R]` y `BufWriter[W]`, `Cursor` en memoria y handles de consola (`Stdin`, `Stdout`, `Stderr`).",
      types: [
        "Reader",
        "Writer",
        "Seeker",
        "SeekFrom",
        "BufReader[R: Reader]",
        "BufWriter[W: Writer]",
        "Cursor",
        "Stdin",
        "Stdout",
        "Stderr"
      ],
      functions: [
        "buf_cap_clamp",
        "seek_target",
        "read_all!",
        "read_exact!",
        "read_to_string!",
        "write_all!",
        "copy!",
        "stdin",
        "stdout",
        "stderr"
      ],
      snippet:
        "import std.io\n\ndef demo_io -> Result[String, IoError]\n  cur = Cursor.from_str(\"línea 1\\nlínea 2\\n\")\n  br  = BufReader.new(take cur)\n  primera = try br.read_line!\n  Ok(primera ?? \"\")\nend"
    },
    {
      name: "std.io.bytes",
      domain: "io",
      sourceFile: "std/io/bytes.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Utilidades zero-copy sobre `Bytes` (comparación, búsqueda, `hexdump`), `ByteBuf` binario extensible con `.as_bytes` O(1) y codificación LEB128/ZigZag verificada.",
      types: ["ByteBuf"],
      functions: [
        "slice_len",
        "varint_len_u64",
        "eq?",
        "starts_with?",
        "ends_with?",
        "index_of",
        "hexdump",
        "zigzag_encode_i64",
        "zigzag_decode_i64",
        "ByteBuf.new"
      ],
      snippet:
        "import std.io.bytes\n\ndef demo_bytes -> Result[UInt32, IoError]\n  buf = ByteBuf.new\n  buf.push_be_u32!(0xCAFE_BABE_u32)\n  buf.push_varint!(300_u64)\n  hdr = try buf.read_be_u32!\n  Ok(hdr)\nend"
    },
    {
      name: "std.io.fs",
      domain: "io",
      sourceFile: "std/io/fs.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Sistema de archivos completo con `File` RAII (`Reader + Writer + Seeker + Drop`), `OpenOptions`, `TempFile`/`TempDir` con limpieza automática, recorrido `walk`, metadatos y `IoError` portable.",
      types: ["File", "OpenOptions", "Metadata", "FileType", "DirEntry", "WalkEntry", "TempFile", "TempDir"],
      functions: [
        "clamp_mode",
        "read_string",
        "write_string",
        "read_bytes",
        "write_bytes",
        "exists?",
        "stat",
        "mkdir_all",
        "read_dir",
        "walk"
      ],
      snippet:
        "import std.io.fs\n\ndef demo_fs -> Result[String, IoError]\n  tmp = try TempFile.create(\"dm_demo\")\n  try tmp.write_str!(\"hola disco\")\n  try tmp.rewind!\n  try tmp.read_to_string!\nend"
    },
    {
      name: "std.io.path",
      domain: "io",
      sourceFile: "std/io/path.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Manipulación zero-copy de rutas sobre `Str` (`dirname`, `basename`, `extname`, `stem`, `normalize`), `FilePath` y guardas verificados contra *path traversal* (`is_within_root?`).",
      types: ["FilePath"],
      functions: [
        "depth_step",
        "prefix_within?",
        "join",
        "join_all",
        "dirname",
        "basename",
        "extname",
        "stem",
        "normalize",
        "is_within_root?",
        "relative_to"
      ],
      snippet:
        "import std.io.path\n\ndef demo_path\n  p = path.join(\"/srv/static\", \"assets/../img/logo.svg\")\n  norm = path.normalize(p)\n  seguro = path.is_within_root?(\"/srv/static\", norm)\n  puts \"#{norm} (seguro=#{seguro}, ext=#{path.extname(norm)})\"\nend"
    },
    {
      name: "std.io.compress",
      domain: "io",
      sourceFile: "std/io/compress.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Compresión 100% Demantoid puro sin dependencias C: DEFLATE con Dynamic Huffman, Gzip (interoperable con `gzip -9`), Zlib, LZ4, RLE y archivos POSIX TAR/TAR.GZ protegidos contra *zip-slip*.",
      types: ["TarEntry"],
      functions: [
        "lz4_compress_bound",
        "tar_aligned_size",
        "deflate_compress",
        "deflate_decompress",
        "gzip_compress",
        "gzip_decompress",
        "zlib_compress",
        "lz4_compress",
        "tar_safe_path?",
        "targz_pack",
        "targz_unpack"
      ],
      snippet:
        "import std.io.compress\n\ndef demo_compress -> Result[Int64, IoError]\n  entrada = [TarEntry.text_file(\"hola.txt\", \"Demantoid puro\")]\n  tgz = try compress.targz_pack(entrada)\n  extraidos = try compress.targz_unpack(tgz, 1_048_576)\n  Ok(extraidos.size.to_i64)\nend"
    },

    // =========================================================================
    // 6. std.os & std.os.* (8)
    // =========================================================================
    {
      name: "std.os",
      domain: "os",
      sourceFile: "std/os.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Introspección del sistema operativo, variables de entorno (`env`, `env_or`, `set_env!`), argumentos del proceso (`args`), directorio de trabajo, PID/UID, `cpu_count` y `exit!`.",
      types: [],
      functions: [
        "clamp_exit_code",
        "clamp_workers",
        "env",
        "env_or",
        "env_has?",
        "set_env!",
        "args",
        "pid",
        "cpu_count",
        "cwd",
        "hostname",
        "home_dir",
        "exit!"
      ],
      snippet:
        "import std.os\n\ndef demo_os\n  entorno = os.env_or(\"APP_ENV\", \"development\")\n  puts \"env=#{entorno} pid=#{os.pid} cpus=#{os.cpu_count}\"\nend"
    },
    {
      name: "std.os.sys",
      domain: "os",
      sourceFile: "std/os/sys.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Syscalls POSIX de bajo nivel con RAII: `OwnedFd`, `Pipe`, `Mmap` anónimo, señales seguras (`install_flag!`/`take_flag!`) y teoremas verificados de alineación de páginas y flags W^X.",
      types: ["OwnedFd", "Pipe", "Mmap"],
      functions: [
        "page_align_up",
        "page4k_align_up",
        "page_count",
        "prot_flags",
        "prot_is_wx?",
        "pipe",
        "mmap_anon_rw",
        "poll_fd",
        "install_flag!",
        "take_flag!"
      ],
      snippet:
        "import std.os.sys\n\ndef demo_sys -> Result[String, IoError]\n  p = try Pipe.create\n  try p.write_str!(\"ping\")\n  msg = try p.read_string!(64)\n  Ok(msg)\nend"
    },
    {
      name: "std.os.process",
      domain: "os",
      sourceFile: "std/os/process.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Ejecución segura de subprocesos por `execvp` directo (`Command`, `Child` RAII, `ProcessOutput`), timeouts verificados, `which` y escape seguro de shell (`quote_arg`, `split_shell`).",
      types: ["Command", "Child", "ProcessOutput"],
      functions: [
        "clamp_timeout_ms",
        "Command.new",
        "run",
        "which",
        "safe_arg?",
        "quote_arg",
        "join_command",
        "split_shell"
      ],
      snippet:
        "import std.os.process\n\ndef demo_process -> Result[String, IoError]\n  out = try process.run(\"uname\", [\"-s\"])\n  Ok(out.stdout.trim.to_string)\nend"
    },
    {
      name: "std.os.time",
      domain: "os",
      sourceFile: "std/os/time.dm",
      noAlloc: false,
      verified: true,
      summary:
        "`Duration` de nanosegundos + `extend Int64` (`.ms`, `.seconds`, `.minutes`, `.hours`, `.days`), `Instant` monotónico, `DateTime` UTC/local (ISO-8601/RFC 2822) y parser binario `TimeZone` TZif v2/v3.",
      types: ["Duration", "Instant", "DateTime", "TimeZone"],
      functions: [
        "is_leap_year?",
        "days_in_month",
        "secs_to_ns",
        "now_ms",
        "monotonic_ns",
        "sleep",
        "Instant.now",
        "DateTime.now_utc",
        "TimeZone.load"
      ],
      snippet:
        "import std.os.time\n\ndef demo_time\n  t0 = Instant.now\n  timeout = 5.seconds.add(250.ms)\n  ahora = DateTime.now_utc.to_iso8601\n  puts \"ahora=#{ahora} timeout=#{timeout.humanize} dt=#{t0.elapsed.as_us}us\"\nend"
    },
    {
      name: "std.os.cli",
      domain: "os",
      sourceFile: "std/os/cli.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Parser declarativo `CliSpec` y ad-hoc `CliArgs` con flags, contadores, opciones tipadas, variables de entorno de respaldo, subcomandos, generación automática de `--help` y sugerencias de typos.",
      types: ["CliSpec", "CliArgs"],
      functions: ["min3", "suggest_threshold", "CliSpec.new", "CliArgs.parse", "parse", "process_args"],
      snippet:
        "import std.os.cli\n\ndef demo_cli -> Result[Int64, ParseError]\n  spec = CliSpec.new(\"miapp\", \"0.1.0\", \"Demo CLI\")\n  spec.opt!(\"port\", \"p\", \"8080\", \"PORT\", \"Puerto HTTP\")\n  args = try spec.parse([\"--port\", \"9000\"])\n  args.get_opt_i64(\"port\")\nend"
    },
    {
      name: "std.os.term",
      domain: "os",
      sourceFile: "std/os/term.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Detección TTY y `NO_COLOR`, secuencias de cursor, estilos ANSI 16/256/RGB, `progress_bar` verificado y `TableBuilder` con cálculo correcto del ancho visible UTF-8.",
      types: ["TableBuilder"],
      functions: [
        "progress_percent",
        "progress_filled_cols",
        "isatty_stdout?",
        "no_color?",
        "size",
        "bold",
        "green",
        "rgb",
        "strip",
        "visible_width",
        "progress_bar",
        "TableBuilder.new"
      ],
      snippet:
        "import std.os.term\n\ndef demo_term\n  puts term.bold(term.green(\"Compilación exitosa\")) + \" \" + term.progress_bar(8, 10, 20)\n  tb = TableBuilder.new\n  tb.header!([\"Módulo\", \"Estado\"])\n  tb.row!([\"std.core.bits\", \"VERIFIED\"])\n  puts tb.render\nend"
    },
    {
      name: "std.os.log",
      domain: "os",
      sourceFile: "std/os/log.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Logger estructurado por niveles (`Debug`, `Info`, `Warn`, `Error`) con salida texto o JSON, campos clave-valor (`LogField`) y escritura directa sobre cualquier `std.io.Writer`.",
      types: ["LogLevel", "LogField", "Logger"],
      functions: [
        "Logger.new",
        "Logger.json",
        "field",
        "level_name",
        "should_emit?",
        "write_entry!",
        "write_entry_fields!"
      ],
      snippet:
        "import std.os.log\n\ndef demo_log\n  logger = Logger.json(\"api\", LogLevel::Info)\n  logger.log_fields!(LogLevel::Info, \"request_ok\", [log.field(\"status\", \"200\")])\nend"
    },
    {
      name: "std.os.ffi",
      domain: "os",
      sourceFile: "std/os/ffi.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Helpers ergonómicos para C FFI: punteros nulos (`null`, `null?`), conversión segura `CStr`/`RawPtr` (`from_cstr`, `bytes_from_ptr`, `cstr_len`), `alloc`/`free` y envoltorios básicos de `libc`.",
      types: [],
      functions: [
        "null",
        "null?",
        "from_cstr",
        "bytes_from_ptr",
        "string_from_ptr",
        "cstr_len",
        "alloc",
        "free",
        "c_strlen",
        "c_getpid"
      ],
      snippet:
        "import std.os.ffi\n\ndef demo_ffi\n  ptr = ffi.null\n  puts \"nulo=#{ffi.null?(ptr)}, len=#{ffi.c_strlen(\"demantoid\")}\"\nend"
    },

    // =========================================================================
    // 7. std.sync.* (6)
    // =========================================================================
    {
      name: "std.sync.atomic",
      domain: "sync",
      sourceFile: "std/sync/atomic.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Atómicos hardware C11 (`<stdatomic.h>`) con `AtomicI64`, `AtomicBool`, operaciones `fetch_add!`/`compare_exchange!` y barreras de memoria `fence!` seguras entre hilos de `task_scope`.",
      types: ["AtomicI64", "AtomicBool"],
      functions: ["clamp_order", "fence!", "AtomicI64.new", "AtomicBool.new"],
      snippet:
        "import std.sync.atomic\n\ndef demo_atomic\n  hits = AtomicI64.new(0)\n  hits.fetch_add!(1)\n  ok = hits.compare_exchange!(1, 10)\n  puts \"hits=#{hits.load}, swapped=#{ok}\"\nend"
    },
    {
      name: "std.sync.mutex",
      domain: "sync",
      sourceFile: "std/sync/mutex.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Primitivas RAII de sincronización: `Mutex`, `MutexI64`, `RwLock`, `Condvar`, `Barrier`, `OnceFlag`, `Semaphore`, más contenedores protegidos genéricos `Locked[T: Clone]` y `OnceCell[T: Clone]`.",
      types: [
        "Mutex",
        "MutexI64",
        "RwLock",
        "Condvar",
        "Barrier",
        "OnceFlag",
        "Semaphore",
        "Locked[T: Clone]",
        "OnceCell[T: Clone]"
      ],
      functions: ["barrier_next_gen", "semaphore_add_permits", "Locked.new", "OnceCell.new"],
      snippet:
        "import std.sync.mutex\n\ndef demo_mutex\n  estado = Locked[Int64].new(take 10)\n  estado.set!(take 42)\n  celda = OnceCell[String].new\n  cfg = celda.get_or_init!(take \"prod\".to_string)\n  puts \"estado=#{estado.get_copy}, cfg=#{cfg}\"\nend"
    },
    {
      name: "std.sync.channel",
      domain: "sync",
      sourceFile: "std/sync/channel.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Canales thread-safe MPMC genéricos `Channel[T]` (acotados o no acotados) sobre `Mutex + Condvar + Deque[T]`, canales nativos `ChannelI64`/`ChannelStr` y ring `SpscRingI64` con índices verificados.",
      types: ["Channel[T]", "ChannelI64", "ChannelStr", "SpscRingI64"],
      functions: ["spsc_next", "spsc_len", "Channel.bounded", "Channel.unbounded"],
      snippet:
        "import std.sync.channel\n\ndef demo_channel\n  ch = Channel[Int64].bounded(4)\n  ch.send!(take 99)\n  val = ch.recv! ?? 0\n  puts \"Recibido: #{val}\"\nend"
    },
    {
      name: "std.sync.thread",
      domain: "sync",
      sourceFile: "std/sync/thread.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Control de hilos del sistema operativo: `sleep_ms`, `sleep_ns`, `yield_now!`, `current_id`, `available_parallelism` y `Deadline` monotónico con aritmética verificada.",
      types: ["Deadline"],
      functions: [
        "ms_to_ns_safe",
        "remaining_ns",
        "sleep_ns",
        "sleep_ms",
        "yield_now!",
        "current_id",
        "available_parallelism",
        "Deadline.after_ms"
      ],
      snippet:
        "import std.sync.thread\n\ndef demo_thread\n  dl = Deadline.after_ms(500)\n  puts \"tid=#{thread.current_id}, cores=#{thread.available_parallelism}, rem=#{dl.remaining_ms}ms\"\nend"
    },
    {
      name: "std.sync.par",
      domain: "sync",
      sourceFile: "std/sync/par.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Reducciones y transformaciones paralelas sobre `task_scope` con fallback secuencial automático y particionado verificado de chunks (`sum_i64`, `sum_f64`, `dot_f64`, `min_i64`, `max_i64`, `scale_f64!`).",
      types: [],
      functions: [
        "chunk_bounds",
        "clamp_threads",
        "num_threads",
        "chunk_range",
        "sum_i64",
        "sum_f64",
        "dot_f64",
        "min_i64",
        "max_i64",
        "scale_f64!"
      ],
      snippet:
        "import std.sync.par\n\ndef demo_par\n  xs = [1.0, 2.0, 3.0, 4.0]\n  ys = [10.0, 20.0, 30.0, 40.0]\n  puts \"dot=#{par.dot_f64(xs, ys)}, sum=#{par.sum_f64(xs)}\"\nend"
    },
    {
      name: "std.sync.reactor",
      domain: "sync",
      sourceFile: "std/sync/reactor.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Reactor de eventos multi-fd sobre POSIX `poll(2)` (`PollSet`, `PollEvent`), cola de temporizadores `TimerQueue` O(log N) sobre min-heap sin leaks y `CancelToken` atómico.",
      types: ["PollSet", "PollEvent", "TimerQueue", "TimerEntry", "CancelToken"],
      functions: [
        "clamp_timeout_ms",
        "min_timeout_ms",
        "effective_timeout_ms",
        "PollSet.new",
        "TimerQueue.new",
        "CancelToken.new"
      ],
      snippet:
        "import std.sync.reactor\n\ndef demo_reactor\n  tq = TimerQueue.new\n  id = tq.schedule_after_ms!(10)\n  tok = CancelToken.new\n  puts \"timer=#{id}, next=#{tq.next_deadline_ms}ms, cancelled=#{tok.cancelled?}\"\nend"
    },

    // =========================================================================
    // 8. std.crypto & std.crypto.* (4)
    // =========================================================================
    {
      name: "std.crypto",
      domain: "crypto",
      sourceFile: "std/crypto.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Suite criptográfica de producción en Demantoid puro + primitivas endurecidas `ct_eq?` y `zeroize!` volátil: SHA-256/512, SHA3-256, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, AES-256-GCM constant-time, X25519 y Ed25519.",
      types: [
        "Sha256Hasher",
        "Sha512Hasher",
        "Sha3_256Hasher",
        "Blake2sHasher",
        "AeadCiphertext"
      ],
      functions: [
        "ct_eq?",
        "zeroize!",
        "sha256_hex",
        "sha512_hex",
        "sha3_256_hex",
        "blake2s_hex",
        "hmac_sha256_hex",
        "hkdf_sha256",
        "pbkdf2_sha256",
        "chacha20_poly1305_encrypt",
        "aes256_gcm_encrypt",
        "x25519_public_key",
        "ed25519_sign",
        "ed25519_verify"
      ],
      snippet:
        "import std.crypto\n\ndef demo_crypto\n  digest = crypto.sha256_hex(\"demantoid\".as_bytes)\n  mac    = crypto.hmac_sha256_hex(\"clave\".as_bytes, \"mensaje\".as_bytes)\n  puts \"sha256=#{digest}\\nhmac=#{mac}\"\nend"
    },
    {
      name: "std.crypto.rand",
      domain: "crypto",
      sourceFile: "std/crypto/rand.dm",
      noAlloc: false,
      verified: true,
      summary:
        "CSPRNG del kernel (`csprng_u64`, `csprng_bytes`, `csprng_range`), generadores con semilla `Rng` (SplitMix64) y `Xoshiro256`, distribuciones normal/exponencial y `shuffle![T]` genérico.",
      types: ["Rng", "Xoshiro256"],
      functions: [
        "range_span",
        "map_index",
        "csprng_u64",
        "csprng_bytes",
        "csprng_range",
        "Rng.from_csprng",
        "Xoshiro256.seeded",
        "shuffle!"
      ],
      snippet:
        "import std.crypto.rand\n\ndef demo_rand\n  dado = rand.csprng_range(1, 7)\n  rng = Rng.seeded(42_u64)\n  cartas = [1, 2, 3, 4, 5]\n  rand.shuffle!(mut rng, mut cartas)\n  puts \"dado=#{dado}, primera=#{cartas[0]}\"\nend"
    },
    {
      name: "std.crypto.encoding",
      domain: "crypto",
      sourceFile: "std/crypto/encoding.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Codecs RFC 4648 (Hex, Base64, Base64URL y Base32) con validación estricta (`ParseError`) y fórmulas de longitud verificadas nativamente.",
      types: [],
      functions: [
        "base64_encoded_len",
        "base32_encoded_len",
        "hex_encode",
        "hex_decode",
        "base64_encode",
        "base64_decode",
        "base64url_encode",
        "base64url_decode",
        "base32_encode",
        "base32_decode"
      ],
      snippet:
        "import std.crypto.encoding\n\ndef demo_encoding -> Result[Int64, ParseError]\n  b64 = encoding.base64url_encode(\"hola demantoid\".as_bytes)\n  raw = try encoding.base64url_decode(b64)\n  puts \"b64url=#{b64}\"\n  Ok(raw.size.to_i64)\nend"
    },
    {
      name: "std.crypto.uuid",
      domain: "crypto",
      sourceFile: "std/crypto/uuid.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Generación, parseo y formateo RFC 9562 de identificadores `Uuid` v4 (CSPRNG), v5 (SHA-1 por namespace) y v7 (ordenable por timestamp), implementando `Equatable`, `Comparable`, `Hashable` y `Printable`.",
      types: ["Uuid"],
      functions: [
        "Uuid.v4",
        "Uuid.v5",
        "Uuid.v7",
        "Uuid.parse",
        "Uuid.namespace_dns",
        "Uuid.namespace_url"
      ],
      snippet:
        "import std.crypto.uuid\n\ndef demo_uuid\n  id4 = Uuid.v4\n  id7 = Uuid.v7\n  id5 = Uuid.v5(Uuid.namespace_dns, \"demantoid.dev\")\n  puts \"v4=#{id4.to_s}\\nv7=#{id7.to_s}\\nv5=#{id5.to_urn}\"\nend"
    },

    // =========================================================================
    // 9. std.net & std.net.* (6)
    // =========================================================================
    {
      name: "std.net",
      domain: "net",
      sourceFile: "std/net.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Direcciones `Ipv4Addr`/`Ipv6Addr`/`IpAddr`/`SocketAddr`, máscaras CIDR verificadas y sockets RAII (`TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`) integrados con `Reader`/`Writer`.",
      types: [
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
      functions: [
        "valid_port?",
        "valid_cidr_prefix?",
        "cidr_prefix_mask",
        "parse_ip",
        "TcpStream.connect",
        "TcpListener.bind",
        "UdpSocket.bind"
      ],
      snippet:
        "import std.net\n\ndef demo_net -> Result[Bool, ParseError]\n  ip = try Ipv4Addr.parse(\"10.0.1.42\")\n  red = try Ipv4Addr.parse(\"10.0.0.0\")\n  Ok(ip.in_cidr?(red, 16))\nend"
    },
    {
      name: "std.net.dns",
      domain: "net",
      sourceFile: "std/net/dns.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Resolución DNS del sistema (`lookup`, `lookup_first`) y códec wire-format RFC 1035 (`build_query`, `encode_name`, `decode_name`, `parse_header`).",
      types: ["DnsHeader"],
      functions: [
        "lookup",
        "lookup_first",
        "encode_name",
        "decode_name",
        "build_query",
        "parse_header"
      ],
      snippet:
        "import std.net.dns\n\ndef demo_dns -> Result[Int64, ParseError]\n  pkt = try dns.build_query(0x1234_u16, \"example.com\", 1_u16)\n  hdr = try dns.parse_header(pkt)\n  puts \"rd=#{hdr.recursion_desired?}, bytes=#{pkt.size}\"\n  Ok(pkt.size.to_i64)\nend"
    },
    {
      name: "std.net.tls",
      domain: "net",
      sourceFile: "std/net/tls.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Transporte TLS 1.2/1.3 real cliente y servidor sobre OpenSSL (`TlsConfig`, `TlsStream: Reader + Writer + Drop`) con auto-link aislado más códec RFC 8446 de registros y extensión SNI.",
      types: ["TlsConfig", "TlsStream", "TlsRecordHeader"],
      functions: [
        "record_total_size",
        "TlsConfig.default",
        "TlsStream.connect",
        "TlsStream.connect_default",
        "parse_record_header",
        "encode_record_header",
        "encode_sni_extension"
      ],
      snippet:
        "import std.net.tls\n\ndef demo_tls_cfg -> TlsConfig\n  cfg = TlsConfig.default(\"example.com\")\n  cfg.with_alpn!(\"http/1.1\")\n  cfg.with_timeout!(5_000)\n  cfg\nend"
    },
    {
      name: "std.net.url",
      domain: "net",
      sourceFile: "std/net/url.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parser RFC 3986 con `view struct UrlParts` zero-copy, validación estricta (`parse_strict`, `safe_scheme?`), normalización de rutas, percent-encoding y `QueryBuilder`.",
      types: ["UrlParts", "QueryBuilder"],
      functions: [
        "parse",
        "parse_strict",
        "normalize_path",
        "safe_scheme?",
        "join",
        "encode",
        "decode",
        "query_get",
        "QueryBuilder.new"
      ],
      snippet:
        "import std.net.url\n\ndef demo_url -> Result[Unit, ParseError]\n  u = try url.parse_strict(\"https://api.example.com:8443/v1/items?page=2\")\n  page = url.query_get(u.query, \"page\") ?? \"1\"\n  puts \"host=#{u.hostname} path=#{u.path} page=#{page}\"\n  Ok(Unit)\nend"
    },
    {
      name: "std.net.http",
      domain: "net",
      sourceFile: "std/net/http.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Cliente HTTP/1.1 y HTTPS (redirects, chunked y gzip automático), `HttpServer` RAII, `HttpRouter` con parámetros de ruta, `HttpHeaders` anti-CRLF, multipart y clasificadores de estado verificados.",
      types: [
        "HttpReqLine",
        "HttpHeaders",
        "HttpRequest",
        "HttpResponse",
        "HttpClient",
        "HttpRouteMatch",
        "HttpRouter",
        "HttpServer"
      ],
      functions: [
        "status_class",
        "clamp_redirects",
        "status_ok?",
        "status_text",
        "mime_from_ext",
        "HttpClient.new",
        "HttpRouter.new",
        "HttpServer.bind",
        "parse_request",
        "parse_response"
      ],
      snippet:
        "import std.net.http\n\ndef demo_router -> HttpResponse\n  router = HttpRouter.new\n  router.route_json!(\"GET\", \"/users/:id\", 200, r#\"{\"id\":\":id\",\"ok\":true}\"#)\n  req = HttpRequest.of(\"GET\", \"/users/42\", \"\")\n  router.dispatch(req)\nend"
    },
    {
      name: "std.net.ws",
      domain: "net",
      sourceFile: "std/net/ws.dm",
      noAlloc: false,
      verified: true,
      summary:
        "WebSockets RFC 6455 completo: handshake (`accept_key`, `handshake_request`/`response`), framing (`text_frame`, `binary_frame`, `ping_frame`, `close_frame`) y lectura/escritura sobre `Reader`/`Writer`.",
      types: ["WsMaskKey", "WsFrame"],
      functions: [
        "header_len",
        "accept_key",
        "handshake_request",
        "handshake_response",
        "mask_key",
        "text_frame",
        "binary_frame",
        "encode_frame",
        "decode_frame",
        "write_frame!",
        "read_frame!"
      ],
      snippet:
        "import std.net.ws\n\ndef demo_ws -> Result[String, IoError]\n  frame = ws.text_frame(\"hola ws\", false, WsMaskKey.none)\n  wire  = try ws.encode_frame(frame)\n  dec, _used = try ws.decode_frame(wire, 0)\n  Ok(dec.payload_str)\nend"
    },

    // =========================================================================
    // 10. std.data.* (7)
    // =========================================================================
    {
      name: "std.data.value",
      domain: "data",
      sourceFile: "std/data/value.dm",
      noAlloc: false,
      verified: false,
      summary:
        "DOM estructurado unificado `ValueArena` con indexación O(1) compartido entre JSON, TOML y YAML, con nodos tipados `ValueKind` y consultas por ruta `.path(root, \"a.b.0\")`.",
      types: ["ValueKind", "ValueNode", "ValueArena"],
      functions: [
        "ValueArena.new",
        "add_object!",
        "add_array!",
        "add_str!",
        "add_int!",
        "object_set!",
        "path"
      ],
      snippet:
        "import std.data.value\n\ndef demo_value\n  arena = ValueArena.new\n  obj = arena.add_object!\n  arena.object_set!(obj, \"lang\", arena.add_str!(\"Demantoid\"))\n  arena.set_root!(obj)\n  id = arena.path(obj, \"lang\") ?? -1\n  puts arena.as_str(id) ?? \"\"\nend"
    },
    {
      name: "std.data.json",
      domain: "data",
      sourceFile: "std/data/json.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parser JSON estricto RFC 8259 hacia `ValueArena` con `ParseError` de línea/columna, serializador compacto y pretty-print, RFC 6901 JSON Pointer, consultas rápidas y `JsonBuilder`.",
      types: ["JsonBuilder", "JsonArrayBuilder"],
      functions: [
        "parse",
        "validate",
        "valid?",
        "stringify",
        "stringify_pretty",
        "get_str",
        "get_i64",
        "path_raw",
        "pointer",
        "minify",
        "pretty",
        "JsonBuilder.object"
      ],
      snippet:
        "import std.data.json\n\ndef demo_json -> Result[String, ParseError]\n  jb = JsonBuilder.object\n  jb.kv_str!(\"lang\", \"Demantoid\")\n  jb.kv_i64!(\"modules\", 62)\n  raw = jb.finish_object!\n  arena = try json.parse(raw)\n  Ok(json.stringify_pretty(arena, 2))\nend"
    },
    {
      name: "std.data.toml",
      domain: "data",
      sourceFile: "std/data/toml.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parser TOML hacia `ValueArena` y serializador `stringify`, consultas directas por tabla/clave (`get_str`, `get_i64`, `array_table_get_str`) y `TomlBuilder`.",
      types: ["TomlBuilder"],
      functions: [
        "parse",
        "stringify",
        "has?",
        "get_str",
        "get_i64",
        "get_bool",
        "get_array",
        "tables",
        "TomlBuilder.new"
      ],
      snippet:
        "import std.data.toml\n\ndef demo_toml -> String\n  tb = TomlBuilder.new\n  tb.table!(\"package\")\n  tb.set_str!(\"name\", \"mi_app\")\n  tb.set_i64!(\"edition\", 2026)\n  tb.build!\nend"
    },
    {
      name: "std.data.yaml",
      domain: "data",
      sourceFile: "std/data/yaml.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parser YAML hacia `ValueArena` (con soporte de bloques escalares, secuencias y mappings anidados), `stringify`, consultas `get_path` y `YamlBuilder`.",
      types: ["YamlBuilder"],
      functions: [
        "parse",
        "stringify",
        "get_str",
        "get_i64",
        "get_bool",
        "get_list",
        "get_path",
        "quote_safe",
        "YamlBuilder.new"
      ],
      snippet:
        "import std.data.yaml\n\ndef demo_yaml\n  doc = \"server:\\n  host: 0.0.0.0\\n  port: 8080\\n\"\n  puerto = yaml.get_i64(doc, \"server\", \"port\") ?? 80\n  puts \"Puerto YAML: #{puerto}\"\nend"
    },
    {
      name: "std.data.csv",
      domain: "data",
      sourceFile: "std/data/csv.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parser CSV RFC 4180 con soporte de campos multilínea entrecomillados, columnas tipadas (`column_i64`, `column_f64`), lookup por encabezado, escritura streaming sobre `Writer` y `CsvBuilder`.",
      types: ["CsvBuilder"],
      functions: [
        "parse_rows",
        "parse_row",
        "headers",
        "cell",
        "get_by_header",
        "column_str",
        "column_i64",
        "column_f64",
        "write_row!",
        "CsvBuilder.new"
      ],
      snippet:
        "import std.data.csv\n\ndef demo_csv\n  tabla = \"item,precio\\ncafe,3.5\\nte,2.0\\n\"\n  precios = csv.column_f64(tabla, \"precio\")\n  puts \"Filas=#{precios.size}, primero=#{csv.get_by_header(tabla, 0, \"item\") ?? \"\"}\"\nend"
    },
    {
      name: "std.data.envfile",
      domain: "data",
      sourceFile: "std/data/envfile.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Parsers y constructor para archivos `.env` (`dotenv_*`) e `.ini`/`.conf` (`ini_*`) con interpolación de variables, comentarios y cero colisiones con `std.os`.",
      types: ["IniBuilder"],
      functions: [
        "dotenv_parse",
        "dotenv_get",
        "dotenv_get_i64",
        "dotenv_get_bool?",
        "ini_get",
        "ini_get_interpolated",
        "ini_sections",
        "IniBuilder.new"
      ],
      snippet:
        "import std.data.envfile\n\ndef demo_envfile\n  src = \"PORT=8080\\nDEBUG=true\\n\"\n  port = envfile.dotenv_get_i64(src, \"PORT\") ?? 3000\n  dbg  = envfile.dotenv_get_bool?(src, \"DEBUG\")\n  puts \"port=#{port} debug=#{dbg}\"\nend"
    },
    {
      name: "std.data.sqlite",
      domain: "data",
      sourceFile: "std/data/sqlite.dm",
      noAlloc: false,
      verified: false,
      summary:
        "Driver SQLite3 de producción con `SqlValue` tipado (`Null`/`Int`/`Real`/`Text`/`Blob`), `PreparedStmt` y `SqliteDb` RAII con auto-link aislado, consultas parametrizadas y transacciones.",
      types: ["SqlValue", "SqlQuery", "SqliteRow", "PreparedStmt", "SqliteDb"],
      functions: [
        "SqliteDb.open",
        "SqliteDb.open_memory",
        "SqlQuery.of",
        "ident_safe?",
        "validate_query",
        "libversion"
      ],
      snippet:
        "import std.data.sqlite\n\ndef demo_sqlite -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.exec!(\"CREATE TABLE kv (k TEXT, v INTEGER)\")\n  q = SqlQuery.of(\"INSERT INTO kv VALUES (?, ?)\")\n  q.bind_text!(\"dm\"); q.bind_int!(62)\n  try db.exec_query!(q)\nend"
    },

    // =========================================================================
    // 11. std.math & std.math.* (5)
    // =========================================================================
    {
      name: "std.math",
      domain: "math",
      sourceFile: "std/math.dm",
      noAlloc: false,
      verified: true,
      summary:
        "9 kernels enteros verificados (`abs_i64`, `clamp_i64`, `safe_div`, `div_ceil`, `mod_euclid`, `midpoint`, `saturating_*`, `sum_range`), teoría de números (`gcd`, `is_prime?`, `mod_pow`), matemática `Float64` y `Complex`.",
      types: ["ExtGcdResult", "Complex"],
      functions: [
        "abs_i64",
        "clamp_i64",
        "safe_div",
        "div_ceil",
        "mod_euclid",
        "midpoint",
        "saturating_add",
        "sum_range",
        "gcd",
        "lcm",
        "is_prime?",
        "mod_pow",
        "sqrt",
        "sin",
        "cos",
        "fma",
        "Complex.from_polar"
      ],
      snippet:
        "import std.math\n\ndef demo_math\n  m = math.midpoint(10, 20)\n  g = math.gcd(1071, 462)\n  z = Complex.from_polar(2.0, math.PI / 4.0)\n  puts \"mid=#{m} gcd=#{g} |z|=#{z.norm}\"\nend"
    },
    {
      name: "std.math.decimal",
      domain: "math",
      sourceFile: "std/math/decimal.dm",
      noAlloc: true,
      verified: true,
      summary:
        "Aritmética decimal financiera exacta en base 10 100% `no_alloc` (hasta 9 decimales), con pruebas verificadas de redondeo *half-up* y conservación en transferencias.",
      types: ["Decimal", "DecimalBuf", "DecimalError"],
      functions: [
        "clamp_scale",
        "pow10",
        "round_half_up_pos",
        "transfer_conserved?",
        "Decimal.from_cents",
        "Decimal.parse",
        "parse"
      ],
      snippet:
        "import std.math.decimal\n\ndef demo_decimal -> Result[Bool, DecimalError]\n  a = try decimal.parse(\"125.40\")\n  b = Decimal.from_cents(460)\n  total = a.add(b)\n  Ok(total.format.eq_str?(\"130.00\"))\nend"
    },
    {
      name: "std.math.bigint",
      domain: "math",
      sourceFile: "std/math/bigint.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Enteros con signo de precisión arbitraria `BigInt` en *limbs* base `10^9` con kernels verificados de acarreo y préstamo, `div_rem`, `pow`, `gcd` y exponenciación modular `mod_pow`.",
      types: ["BigInt", "BigIntDivRem"],
      functions: [
        "limb_add_digit",
        "limb_add_carry",
        "limb_sub_digit",
        "limb_sub_borrow",
        "BigInt.from_i64",
        "BigInt.parse",
        "parse"
      ],
      snippet:
        "import std.math.bigint\n\ndef demo_bigint -> Result[String, ParseError]\n  base = try bigint.parse(\"98765432109876543210\")\n  cuad = base.mul(base)\n  Ok(cuad.to_s)\nend"
    },
    {
      name: "std.math.stats",
      domain: "math",
      sourceFile: "std/math/stats.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Estadística numérica: `WelfordStats` en streaming, resumen de 5 números `Summary5`, regresión lineal OLS (`LinearFit`), test t de Welch, cuantiles, Spearman, histogramas y medias móviles.",
      types: ["WelfordStats", "Summary5", "LinearFit", "WelchTTest"],
      functions: [
        "histogram_bucket",
        "moving_avg_len",
        "percentile_rank",
        "mean",
        "stddev",
        "median",
        "quantile",
        "summary",
        "pearson_corr",
        "linear_regression",
        "t_test_welch"
      ],
      snippet:
        "import std.math.stats\n\ndef demo_stats\n  xs = [1.0, 2.0, 3.0, 4.0, 5.0]\n  ys = [2.1, 3.9, 6.2, 8.0, 10.1]\n  fit = stats.linear_regression(xs, ys)\n  puts \"r=#{stats.pearson_corr(xs, ys)}, pred(6)=#{fit.predict(6.0)}\"\nend"
    },
    {
      name: "std.math.linalg",
      domain: "math",
      sourceFile: "std/math/linalg.dm",
      noAlloc: false,
      verified: true,
      summary:
        "Álgebra lineal y primitivas ML con indexado verificado y `dot`/`matmul` acelerados por SIMD LLVM (`Vec4f64`): `Matrix`, LU, QR (`QrDecomp`), Cholesky, inversa, determinante, `softmax` y FFT/IFFT.",
      types: ["Matrix", "QrDecomp"],
      functions: [
        "mat_index",
        "simd4_limit",
        "dot",
        "l2_norm",
        "cosine_sim",
        "softmax",
        "Matrix.identity",
        "Matrix.from_rows",
        "matmul",
        "lu_solve",
        "qr_decomp",
        "cholesky",
        "fft",
        "ifft"
      ],
      snippet:
        "import std.math.linalg\n\ndef demo_linalg -> Result[Float64, ParseError]\n  a = try Matrix.from_rows([[4.0, 1.0], [1.0, 3.0]])\n  b = Matrix.identity(2)\n  c = try a.matmul(b)\n  Ok(c.trace)\nend"
    }
  ]
};
