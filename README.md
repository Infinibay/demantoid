# **Demantoid** (Pre-v1.0 · Jerarquía `std/` · Sugar Ruby+TS · `Enumerable[T]` · MVS/RAII · OpenSSL TLS · Verificador Formal Nativo · LSP)

Lenguaje de programación compilado nativo (**x86, x86-64, ARM32, ARM64, RISC-V 64, Wasm32** vía **LLVM 23**) que combina:
- **Ergonomía Ruby + TypeScript**: `def ... end`, `@campo`, interpolación `"#{x}"`, raw strings `r"..."`/`r#"..."#`, ternario `a < b ? a : b`, comparaciones encadenadas `0 <= x <= 8`, `case`/`match` con multi-patrones (`when 4, 6, 9, 11`) y rangos (`when 0..9`), `in`/`not in`, `??=`, `if`/`unless` postfijo, `or do ... end`, swap paralelo `a, b = b, a`, struct update `cfg with { port: 443 }`, desestructuración de campos `{ host, port } = cfg`, parámetros con valores por defecto `def connect(host: Str, port: Int64 = 8080)`, spread de arrays `[...a, 99, ...b]`, narrowing por flujo de control de `Option[T]`, literales de mapa `{ "a" => 1 }`, pipeline `|>`, bloques inlined `do |x| ... end` / `{ it * 2 }` / `&:size`, `for ... in`, y `extend` con unidades (`5.seconds`, `64.kb`).
- **Memoria determinista sin GC y sin `<'a>`** (*Mutable Value Semantics* en 5 capas + **RAII automático por alcance léxico** con `impl Drop` en orden LIFO: `struct` dueño de sus campos, vistas de 2ª clase `Str` / `Bytes` / `Array[UInt8].as_bytes` zero-copy / `view struct`, regiones léxicas `region do |arena|`, `Pool[T]` + `Handle[T]` generacionales y `no_alloc` para bare-metal).
- **Sistema de tipos con genéricos y traits sobre primitivos**: **genéricos monomorfizados** con bounds compuestos (`Map[K: Hashable + Equatable, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T: Comparable]`, `Channel[T]`, `BufReader[R: Reader]`, `sort![T: Comparable]`), traits implementados en tipos primitivos/builtins (`Int64`, `Float64`, `String`, `Str`, `Bytes`), **`Option[T]` / `T?`** y **`Result[T, E]`** estructurados (`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError`), y **payload enums** con `match` exhaustivo.
- **Concurrencia estructurada paralela (`task_scope`)**: hilos reales del sistema operativo (`pthreads`) con `task_scope do |s| ... s.spawn { ... } ... h.join ... end`, `Channel[T]`, `Locked[T]`, `OnceCell[T]` y `PollSet` multi-fd + `TimerQueue` O(log N).
- **Strings y buffers unificados de alto rendimiento**: `String` (ABI de 24B en 64-bit / 12B en 32-bit con `.rodata`, SSO 23B/11B, terminador `\0` gratis para C FFI) + `Str` / `Bytes` zero-copy + `Array[UInt8].as_bytes` O(1) + `StringBuf` con *freeze* zero-copy O(1).
- **Composición pura sin herencia**: `trait` + `impl`, monomorfización estática por defecto, `impl Trait via @campo`, `delegate :m to: @campo`, `enum ... via variants` y `extend` léxico.
- **FFI C nativo de primera clase**: `extern_spec("ssl", link: "ssl")`, alias idiomáticos `def c_hypot(...) -> Float64 as "hypot"`, `#[repr(C)]`, bloques auditables `trusted(reason: ...)`, `defer` determinista y auto-link aislado por módulo importado.
- **Verificación formal matemática nativa en Rust puro (0 dependencias externas)**: contratos `requires`/`ensures`/`invariant` y `where` inline, `verified total def`, VIR funcional puro probado por el **verificador formal nativo de Demantoid** (aritmética lineal exacta LIA + cortes GMI + bitwise `&`/`|`/`^`/`<<`/`>>` + `requires` en call-sites + `match` Or/Range + `elsif` + retornos con guarda + `in` + `with` + `{ a, b } = s` + contraejemplos concretos; **319+ teoremas no triviales en 44 módulos de `std/`**), bloqueo `specs.lock` contra *spec gaming* y auditoría TCB `dm audit`.
- **Ecosistema IDE y Tooling integrado**: Language Server zero-dependency (`dm lsp`), formateador canónico (`dm fmt`), scaffolder (`dm init`), test runner nativo (`dm test` + `std.test`), extensión VSIX para Antigravity IDE / VS Code y Antigravity Agent Plugin.

---

## Compilador (`dm`) — 10 Comandos

```bash
# Compilar y ejecutar toda la suite (unitarios + LSP + 62 std checks + 319+ teoremas nativos + 29 programas + sugar/Enumerable/verifier + fmt/init/test/lsp E2E + cross-compile)
cargo test --workspace
cargo build --release --bin dm

# Comandos principales de `dm`
dm parse  <archivo.dm>...                                       # Lexing + Parsing + resumen AST
dm check  <archivo.dm>...                                       # Tipos + MVS + View + Traits + no_alloc
dm verify <archivo.dm> [--emit-cert dir] [--lock-specs f] [--check-lock f]
                                                                # Pruebas matemáticas con verificador formal nativo (Rust puro)
dm build  <archivo.dm> [-o out] [--target x86_64|x86|arm64|arm32] [--verified] [-O0..-O3]
                       [--emit-llvm f.ll] [--emit-asm f.s] [-l <lib>] [-L <dir>] [--c-src <file.c>]
                                                                # Compila binario/objeto nativo vía LLVM 23
dm run    <archivo.dm> [--verified] [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]
                                                                # Compila nativo (LLVM) y ejecuta
dm audit  <archivo.dm> [--json]                                 # Reporte TCB (trusted / extern_spec / alias / link / SHA-256)
dm fmt    <archivo.dm>... [--check]                             # Formateador canónico 2 espacios estilo Ruby
dm init   <dir>                                                 # Crea proyecto (`demantoid.toml`, `src/`, `tests/`, `specs/`)
dm test   [ruta]                                                # Descubre y ejecuta nativamente `*_test.dm`
dm lsp                                                          # Language Server stdio JSON-RPC 2.0 (zero-dependency)
```

---

## Novedades de Lenguaje en v0.2

- **Genéricos monomorfizados (costo cero en runtime)**: structs genéricos (`Box[T]`, `Pair[A, B]`), `impl[T]` y funciones genéricas (`identity[T]`, `swap![T]`) monomorfizados bajo demanda en LLVM IR.
- **`Option[T]` / `T?`, `Result[T, E]` y operadores de error**: representación unboxed `{ i8, T }` y `{ i8, T, E }` con `Some`/`None`/`nil`/`Ok`/`Err`, `.some?`/`.none?`/`.ok?`/`.err?`/`.unwrap`/`.unwrap_or`/`.unwrap_err`, `??` perezoso, `?.`/`&.`, `try` (con ejecución de `defer` y RAII drops en retorno temprano), `or return|next|break|fallback`, `if val = opt` y `match`.
- **Payload Enums**: `enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty` con construcción `Shape::Circle(2.0)` y desestructuración en `match`.
- **RAII determinista por alcance léxico (`Drop`)**: liberación automática LIFO al salir de bloque para `String`, `StringBuf`, `Array`, `Pool` y structs propios con `impl Drop` (`def drop!`), rastreando transferencias `take` y escapes sin *double-free* ni UAF.
- **Concurrencia estructurada (`task_scope`)**: `task_scope do |s| h = s.spawn { ... }; h.join end` sobre POSIX `pthreads` con captura segura de variables externas y *auto-join* garantizado.
- **FFI C con alias y auto-link**: `extern_spec("libm", link: "m")` y `def c_hypot(x: Float64, y: Float64) -> Float64 as "hypot"` enlazan `-lm` automáticamente y permiten nombres idiomáticos con `?`/`!` sobre símbolos C reales.

---

## Extensión IDE (Antigravity / VS Code) y Agent Plugin

- **Extensión de Lenguaje (`editors/demantoid-vscode/`)**: paquete VSIX zero-dependency listo para instalar ([demantoid-lang-0.1.0.vsix](editors/demantoid-vscode/demantoid-lang-0.1.0.vsix)) con gramática TextMate completa, 12 snippets, comandos integrados (`dm run`/`verify`/`audit`) y cliente LSP nativo conectado a `dm lsp` (diagnósticos MVS/tipos en vivo, hover con contratos `verified`/`requires`/`ensures`, autocompletado de `@campos` y los 38 módulos `std.*`, y go-to-definition a símbolos locales y `std/<mod>.dm`).
  ```bash
  # Instalar en Antigravity IDE / VS Code (o regenerar con ./editors/demantoid-vscode/package_vsix.sh)
  code --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix
  ```
- **Antigravity Agent Plugin**: instalado en `.agents/plugins/demantoid/`, con `plugin.json`, skill `demantoid-dev` (guía de sintaxis Ruby+TS, `Enumerable[T]`, índice de los 62 módulos `std/` y recetas del verificador formal nativo / C FFI) y reglas siempre activas (`rules/AGENTS.md`).

---

## C FFI de Primera Clase (`extern_spec`, `as`, `link:`, `#[repr(C)]`, `trusted`, `defer`, `std.ffi`)

Demantoid enlaza directamente contra bibliotecas C (`.c`, `-L <dir>`, `-l <lib>` o auto-link `link: "..."`) usando el ABI nativo de C sin sobrecosto, aislando cada llamada insegura en fronteras auditables con `dm audit`:

```ruby
import std.ffi

#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

extern_spec("counter_c")
  def create(label: CStr, initial: Int64, step: Int64) -> RawPtr as "dm_demo_counter_create"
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
  def open(label: Str, initial: Int64, step: Int64) -> Counter
    ptr = trusted(reason: "C constructor returns owned opaque handle") do
      counter_c.create(label.as_cstr, initial, step)
    end
    Counter.new(raw: ptr)
  end

  def close!
    if !ffi_null?(@raw)
      trusted(reason: "Releases opaque C handle exactly once") do
        counter_c.free!(@raw)
      end
      @raw = ffi_null
    end
  end
end

# Uso determinista con `defer`:
ctr = Counter.open("requests_total", 100, 5)
defer { ctr.close! }
```

```bash
# Compilar y ejecutar junto a fuentes C o bibliotecas compartidas/estáticas (`-lm` se auto-enlaza)
dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm
dm audit programs/16_c_ffi_library.dm
```

---

## Librería Estándar Jerárquica (`std/` — 62 módulos en 10 dominios + raíz · 319+ teoremas verificados nativamente)

| Dominio | Módulos | Destacados |
| :--- | :--- | :--- |
| **Raíz (3)** | `std.prelude`, `std.error`, `std.test` | Traits base (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`) + impls en primitivos; `IoError` portable, `ParseError` con línea/columna, `CryptoError`, `TlsError`, `DbError`; framework `std.test` + `BenchTimer`. |
| **`std.core.*` (6 · `no_alloc`)** | `bits`, `endian`, `checksum`, `mem`, `mmio`, `simd` | 100% `no_alloc` (cross-compile `arm64`/`x86`/`arm32`/`riscv64`/`wasm32`); **84 teoremas verificados nativamente**; `RingBuf`, `PoolStats`, `MmioReg32/64`, `extend Int64`/`UInt64` (`.kb`/`.mb`/`.gb`), CRC32 4× unrolled, y **vectores SIMD LLVM reales (`<4 x double>`, `<4 x float>`, `<4 x i32>`, `<16 x i8>`)**. |
| **`std.col.*` (7 · genéricos)** | `iter`, `map`, `set`, `deque`, `array`, `algo`, `range` | 100% genéricos monomorfizados: `Iterator[T]`, **`Enumerable[T]`** (métodos por defecto zero-GC + iteradores lazy `TakeIter`/`DropIter`/`StepByIter`/`ZipIter`/`EnumerateIter`), `Map[K, V]` (`for (k, v) in map`, `tally`, `group_by`), `Set[T]`, `Deque[T]`, `BinaryHeap[T: Comparable]`, `LruCache[K, V]`, `algo.sort![T]`, `algo.binary_search[T]`, `array.chunks`/`windows`/`flatten`/`uniq`/`join`/`zip`, `IntRange`. |
| **`std.text.*` (5)** | `string`, `unicode`, `fmt`, `regex`, `glob` | API Ruby limpia sin prefijos C; Unicode RFC 3629 con **case folding real (Latin/Griego/Cirílico), normalización NFC/NFD y grapheme clusters**; `fmt` consciente del ancho Unicode; motor **Regex Thompson NFA O(N·M)** con `ParseError`. |
| **`std.io` / `std.io.*` (5)** | `std.io`, `bytes`, `fs`, `path`, `compress` | Traits componibles `Reader`/`Writer`/`Seeker` + `BufReader[R]`/`BufWriter[W]`/`Cursor`; `File` RAII con `IoError` portable; `ByteBuf.as_bytes` zero-copy; **DEFLATE con Dynamic Huffman (`btype=2`) + Gzip/Zlib/LZ4/TAR.GZ** interoperable byte a byte con `gzip -9`. |
| **`std.os` / `std.os.*` (8)** | `std.os`, `sys`, `process`, `time`, `cli`, `term`, `log`, `ffi` | `os.env`/`args`/`cwd`/`pid` unificados; `OwnedFd`/`Pipe`/`Mmap`/señales; `Command`/`Child` RAII + `quote_arg`; `Duration` ns + `Instant` + **`DateTime` UTC/local + parser binario TZif (`/usr/share/zoneinfo`)**; `CliSpec`; `TableBuilder` UTF-8; `Logger` sobre `Writer`. |
| **`std.sync.*` (6)** | `atomic`, `mutex`, `channel`, `thread`, `par`, `reactor` | `AtomicI64/Bool`, `Mutex`/`RwLock`/`Barrier`/`Semaphore`/`Locked[T]`/`OnceCell[T]`, **`Channel[T]` genérico** sobre `task_scope`, y **`PollSet` multi-fd + `TimerQueue` O(log N) sin leaks + `CancelToken`**. |
| **`std.crypto` / `std.crypto.*` (4)** | `std.crypto`, `rand`, `encoding`, `uuid` | `zeroize!` volátil + `ct_eq?` con barrera C; SHA-256/512, **SHA3-256**, BLAKE2s, HMAC/HKDF/PBKDF2, ChaCha20-Poly1305, **AES-256-GCM constant-time puro**, **X25519** y **Ed25519** puros; CSPRNG + `rand.shuffle![T]`; Hex/Base64/Base32; UUID v4/v5/v7. |
| **`std.net` / `std.net.*` (6)** | `std.net`, `dns`, `tls`, `url`, `http`, `ws` | IPv4 + **IPv6** (`IpAddr`, `TcpStream`/`UnixStream: Reader + Writer + Drop`); DNS RFC 1035; **OpenSSL TLS 1.2/1.3 real (`TlsStream`)** con auto-link aislado; **HTTP/HTTPS client** con chunked + gzip automático + router/server; WebSocket RFC 6455 sin SHA-1 duplicado. |
| **`std.data.*` (7)** | `value`, `json`, `toml`, `yaml`, `csv`, `envfile`, `sqlite` | **DOM único `ValueArena` O(1)** compartido entre JSON/TOML/YAML con `ParseError` línea/columna; CSV streaming sobre `Writer`; `.env`/`.ini` sin colisiones; **SQLite3 con `SqlValue` (`Null`/`Int`/`Real`/`Text`/`Blob`), `PreparedStmt` RAII y transacciones**. |
| **`std.math` / `std.math.*` (5)** | `std.math`, `decimal`, `bigint`, `stats`, `linalg` | Kernels verificados + `Complex`; `Decimal` `no_alloc`; `BigInt`; `WelfordStats`/OLS/Welch; `Matrix` acelerada con **SIMD LLVM (`Vec4f64`)**, LU/QR/Cholesky y FFT. |

---

## Programas Ejecutables (`programs/` — 19 programas)

| Archivo | Qué demuestra | Comando sugerido |
| :--- | :--- | :--- |
| [01_hello_ruby_style.dm](programs/01_hello_ruby_style.dm) | Ergonomía Ruby: `String`/`Str`, interpolación, UTF-8 `take_chars`, `10.times`, `defer` | `dm run programs/01_hello_ruby_style.dm` |
| [02_verified_bank_and_math.dm](programs/02_verified_bank_and_math.dm) | Conservación bancaria MVS y `std.math` **probados por el verificador formal nativo** + ejecución nativa | `dm run --verified programs/02_verified_bank_and_math.dm` |
| [03_traits_and_delegation.dm](programs/03_traits_and_delegation.dm) | `trait`/`impl`, `impl ... via @audit`, `delegate`, monomorfización de `Printable` | `dm run programs/03_traits_and_delegation.dm` |
| [04_collections_and_stats.dm](programs/04_collections_and_stats.dm) | `Array` + bloques inlined (`select`, `map`, `count`, `any?`, `all?`, `sum`) + `StringBuf <<` | `dm run programs/04_collections_and_stats.dm` |
| [05_graph_pool_handles.dm](programs/05_graph_pool_handles.dm) | Árbol/grafo con puntero al padre vía `Pool[T]` + `Handle[T]` generacional (0 `<'a>`, 0 ciclos) | `dm run programs/05_graph_pool_handles.dm` |
| [06_lowlevel_ringbuf_packet.dm](programs/06_lowlevel_ringbuf_packet.dm) | **Bajo nivel `no_alloc`**: `RingBuf256` en stack + `view struct MiniPacket` zero-copy + cross-compile | `dm build programs/06_lowlevel_ringbuf_packet.dm --target arm64` |
| [07_log_analyzer_cli.dm](programs/07_log_analyzer_cli.dm) | Utilidad CLI: `File.write`/`read`/`exists?` + parseo zero-copy de logs | `dm run programs/07_log_analyzer_cli.dm` |
| [08_region_arena_demo.dm](programs/08_region_arena_demo.dm) | `region do \|arena\|` con alocación por fase y liberación determinista | `dm run programs/08_region_arena_demo.dm` |
| [09_data_formats_csv_json.dm](programs/09_data_formats_csv_json.dm) | `std.csv` (RFC 4180), `std.json` (rutas + `JsonBuilder`) y `std.url` | `dm run programs/09_data_formats_csv_json.dm` |
| [10_configs_and_markdown.dm](programs/10_configs_and_markdown.dm) | `std.conf` (`.conf`/`.env`), `std.toml`, `std.yaml` y `std.md` (Markdown → HTML) | `dm run programs/10_configs_and_markdown.dm` |
| [11_std_lowlevel_noalloc.dm](programs/11_std_lowlevel_noalloc.dm) | Suite **`no_alloc`**: `bits`, `endian`, `checksum` (CRC-32/16, Adler-32, Fletcher-16), `ringbuf`, `prelude` + cross-compile (`x86`/`arm64`/`arm32`) | `dm run programs/11_std_lowlevel_noalloc.dm` |
| [12_std_lowlevel_mem.dm](programs/12_std_lowlevel_mem.dm) | Suite de memoria: `std.bytes`, `std.region`, `std.pool` | `dm run programs/12_std_lowlevel_mem.dm` |
| [13_std_systems_devops.dm](programs/13_std_systems_devops.dm) | Suite Sistemas/DevOps (13 módulos): SHA-256 NIST, HMAC RFC 4231, Base64 RFC 4648, UUID v4, UTC ISO-8601, `CliArgs`, `Logger`, `SemVer`, `glob`, configs | `dm run programs/13_std_systems_devops.dm` |
| [14_std_web_ruby_core.dm](programs/14_std_web_ruby_core.dm) | Suite Web/Ruby-Core (10 módulos): `StrMap`/`IntMap`, `StrSet`/`IntSet`, `IntRange`, HTML/MD anti-XSS, JSON estricto, `UrlParts`, HTTP, ANSI `TableBuilder` | `dm run programs/14_std_web_ruby_core.dm` |
| [15_std_datasci_algo.dm](programs/15_std_datasci_algo.dm) | Suite Data Science (6 módulos): CSV multilínea → `WelfordStats` y OLS → `Matrix` `matmul`/softmax → quicksort/bsearch/Levenshtein | `dm run programs/15_std_datasci_algo.dm` |
| [16_c_ffi_library.dm](programs/16_c_ffi_library.dm) | **Biblioteca C11 real** (`programs/c_lib_demo/counter_c.c`) envuelta vía `std.ffi`, `extern_spec` con alias `as "..."`, auto-link `libm` (`-lm`), `#[repr(C)]`, `trusted` y `defer` | `dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm` |
| [17_stdlib_benchmarks.dm](programs/17_stdlib_benchmarks.dm) | Integración cross-domain (16 módulos) + suite de micro-benchmarks con `Stopwatch` | `dm build -O3 programs/17_stdlib_benchmarks.dm -o /tmp/bench && /tmp/bench` |
| [18_generics_option_result.dm](programs/18_generics_option_result.dm) | **Sistema de tipos v0.2**: genéricos (`Box[T]`, `Pair[A, B]`, `identity[T]`, `swap![T]`), `Option[T]`/`T?`, `Result[T, E]`, `try`/`or`/`??`/`?.` y payload enums (`Shape`) | `dm run programs/18_generics_option_result.dm` |
| [19_raii_and_task_scope.dm](programs/19_raii_and_task_scope.dm) | **RAII determinista + Concurrencia paralela**: `impl Drop` en orden LIFO + `take` sin *double-drop* + `task_scope` paralelo sobre POSIX `pthreads` | `dm run programs/19_raii_and_task_scope.dm` |

---

## Rendimiento — Benchmarks de la Librería Estándar (Fase 3)

Mediana de 3 ejecuciones de [programs/17_stdlib_benchmarks.dm](programs/17_stdlib_benchmarks.dm) tras optimizar `runtime/demantoid_rt.c` (*freeze* zero-copy de `StringBuf`, SIMD `memchr`, rutas rápidas de `Array`) y los hot paths de 13 módulos de `std/`:

| Benchmark | Baseline (`-O2`) | Optimizado (`-O2`) | Optimizado (`-O3`) | Aceleración (`-O2` / `-O3`) |
| :--- | ---: | ---: | ---: | ---: |
| `StrMap` (5k inserts + 5k `has?`) | 1.403 ms | 1.078 ms | 1.123 ms | **1.30x** / 1.25x |
| `sort_f64!`(10k) + `bsearch_i64`(5k) | 1.329 ms | 1.188 ms | 1.135 ms | **1.12x** / **1.17x** |
| `matmul` (64×64 densa `Float64`) | 1.055 ms | 0.789 ms | 0.676 ms | **1.34x** / **1.56x** |
| `crc32_ieee` (64 KB × 10 = 640 KB) | 1.327 ms | 1.295 ms (483 MB/s) | 1.308 ms | **1.02x** |
| `sha256_hex` (64 KB × 10 = 640 KB) | 4.775 ms | 2.777 ms (225 MB/s) | 2.707 ms (231 MB/s) | **1.72x** / **1.76x** |
| `base64_encode` + `hex_encode` (64 KB) | 0.849 ms | 0.636 ms | 0.592 ms | **1.33x** / **1.43x** |
| `json_valid?` + `json_path_raw` (5k) | 8.481 ms | 4.636 ms | 4.598 ms | **1.83x** / **1.84x** |
| `csv_get_by_header` (2k lookups) | 3.390 ms | 1.113 ms | 1.147 ms | **3.05x** / **2.96x** |
| `md_to_html` (1k renders) | 6.002 ms | 3.213 ms | 3.213 ms | **1.87x** / **1.87x** |
| `RingBuf256` (100k × 2 push/pop, `no_alloc`) | 0.299 ms | 0.266 ms | 0.263 ms | **1.12x** / **1.14x** |
| **TIEMPO TOTAL DE LA SUITE** | **28.990 ms** | **16.945 ms** | **16.892 ms** | **1.71x (-41.5%)** / **1.72x (-41.7%)** |

---

## Estructura del Proyecto

```text
├── docs/
│   ├── spec.md                      # Especificación formal EBNF, reglas MVS, ABI y verificación
│   └── stdlib_design.md             # Arquitectura y especificación de Stdlib v1.0
├── runtime/demantoid_rt.c           # Runtime C11 portable (String 24B/12B, StringBuf zero-copy, Array, Pool, Region, pthreads Task, IO, Math, FFI)
├── std/                             # Librería estándar Ruby-style (62 módulos · 44 verificados nativamente)
├── crates/
│   ├── demantoid-ast/               # AST, Spans y diagnósticos con línea/columna
│   ├── demantoid-lexer/             # Lexer con interpolación `#{...}`, raw strings, `?`/`!`, `@campo`, `\xNN`
│   ├── demantoid-parser/            # Parser descendiente recursivo + Pratt
│   ├── demantoid-typeck/            # Type checker + MVS/View/Aliasing/Move/Trait/no_alloc + Option narrowing
│   ├── demantoid-verify/            # Verificador formal nativo en Rust puro (VIR + LIA/GMI/Bitwise/MVS) + specs.lock (SHA-256) + audit TCB
│   ├── demantoid-codegen-llvm/      # Emisor LLVM 23 IR (genéricos, Option/Result, RAII drop, task_scope, C FFI, cross-compile)
│   ├── demantoid-lsp/               # Language Server stdio JSON-RPC 2.0 (zero-dependency, hover/completion/definition/diagnostics)
│   └── demantoid-cli/               # Binario `dm` (10 subcomandos) + tests E2E completos
├── editors/demantoid-vscode/        # Extensión Antigravity IDE / VS Code (TextMate, snippets, cliente `dm lsp`, `.vsix`)
├── .agents/plugins/demantoid/       # Antigravity Agent Plugin (skill `demantoid-dev` + `rules/AGENTS.md`, synced con `~/.gemini/config/plugins/demantoid/`)
├── programs/                        # 19 programas ejecutables (incl. c_lib_demo/counter_c.c y benchmarks)
└── examples/                        # 6 especificaciones de diseño de alto y bajo nivel
```
