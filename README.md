# **Demantoid v0.2** (Stdlib v1.0 · Generics · RAII · `task_scope` · LSP · IDE)

Lenguaje de programación compilado nativo (**x86, x86-64, ARM32, ARM64** vía **LLVM 23**) que combina:
- **Ergonomía y claridad de Ruby** (`def ... end`, `@campo`, interpolación `"#{x}"`, predicados `?`, mutación `!`, bloques inlined `do |x| ... end` / `{ |x| ... }`).
- **Memoria determinista sin GC y sin `<'a>`** (*Mutable Value Semantics* en 5 capas + **RAII automático por alcance léxico** con `impl Drop` en orden LIFO: `struct` dueño de sus campos, vistas de 2ª clase `Str` / `Bytes` / `view struct`, regiones léxicas `region do |arena|`, `Pool[T]` + `Handle[T]` generacionales y `no_alloc` para bare-metal).
- **Sistema de tipos v0.2**: **genéricos monomorfizados** (`Box[T]`, `Pair[A, B]`, `impl[T]`, `identity[T]`, `swap![T]`), **`Option[T]` / `T?`** y **`Result[T, E]`** reales en LLVM (`Some`/`None`/`nil`/`Ok`/`Err`, `try`, `or return|next|break|fallback`, `??` perezoso, navegación segura `?.`/`&.`) y **payload enums** (`enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`) con `match` exhaustivo.
- **Concurrencia estructurada paralela (`task_scope`)**: hilos reales del sistema operativo (`pthreads`) con `task_scope do |s| ... s.spawn { ... } ... h.join ... end` y *auto-join* determinista al salir del bloque.
- **Strings unificados de alto rendimiento**: `String` (ABI de 24B en 64-bit / 12B en 32-bit con `.rodata`, SSO 23B/11B, terminador `\0` gratis para C FFI y cero *subslice pinning leaks*) + `Str` (vista prestada con coerción automática) + `StringBuf` con *freeze* zero-copy O(1).
- **Composición pura sin herencia**: `trait` + `impl`, monomorfización estática por defecto, `impl Trait via @campo`, `delegate :m to: @campo`, `enum ... via variants` y `extend` léxico.
- **FFI C nativo de primera clase**: `extern_spec("lib", link: "m")`, alias idiomáticos `def c_hypot(...) -> Float64 as "hypot"`, `#[repr(C)]`, bloques auditables `trusted(reason: ...)`, `defer` determinista y `std.ffi`.
- **Verificación formal matemática estilo Rattle + Lean 4**: contratos `requires`/`ensures`/`invariant`, `verified total def`, VIR funcional puro probado por el **kernel real de Lean 4** (**152 teoremas en 24 módulos de `std/`, 0 `sorry`**), bloqueo `specs.lock` contra *spec gaming* y auditoría TCB `dm audit`.
- **Ecosistema IDE y Tooling integrado**: Language Server zero-dependency (`dm lsp`), formateador canónico (`dm fmt`), scaffolder (`dm init`), test runner nativo (`dm test`), extensión VSIX para Antigravity IDE / VS Code y Antigravity Agent Plugin.

---

## Compilador (`dm`) — 10 Comandos

```bash
# Compilar y ejecutar toda la suite (unitarios + LSP + 38 std checks + 152 teoremas Lean 4 + 19 programas + fmt/init/test/lsp E2E + cross-compile)
cargo test
cargo build --release --bin dm

# Comandos principales de `dm`
dm parse  <archivo.dm>...                                       # Lexing + Parsing + resumen AST
dm check  <archivo.dm>...                                       # Tipos + MVS + View + Traits + no_alloc
dm verify <archivo.dm> [--emit-lean dir] [--lock-specs f] [--check-lock f]
                                                                # Pruebas matemáticas reales en Lean 4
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
- **Antigravity Agent Plugin**: instalado y sincronizado tanto a nivel de workspace (`.agents/plugins/demantoid/`) como global (`~/.gemini/config/plugins/demantoid/`), con `plugin.json`, skill `demantoid-dev` (guía de sintaxis v0.2, índice de los 38 módulos `std/` y recetas Lean 4 / C FFI) y reglas siempre activas (`rules/AGENTS.md`).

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

## Librería Estándar Ruby-Style (`std/` — 38 módulos · 152 teoremas Lean 4 · 0 `sorry`)

### 1. Bajo Nivel (`no_alloc`), Binarios, Memoria y C FFI (9 módulos · 62 teoremas)

| Módulo | Perfil | Lean 4 | Resumen |
| :--- | :---: | :---: | :--- |
| `std/prelude.dm` | `no_alloc`-clean | **12** | Traits base (`Printable`, `Describable`, `Resettable`, `Equatable`, `Comparable`, `Hashable`, `Default`) + predicados verificados (`even?`, `odd?`, `between?`, `in_range?`, `nonzero?`, `divisible_by?`) |
| `std/bits.dm` | **`no_alloc`** | **15** | `Bits.*` hardware (`popcount`, `clz`, `ctz`), rotaciones, `BitSet64`/`BitSet256` en stack, alineamiento y aritmética saturada |
| `std/endian.dm` | **`no_alloc`** | **8** | Pack/unpack BE/LE, `bswap16/32/64` y cursor binario zero-copy `view struct ByteReader` |
| `std/checksum.dm` | **`no_alloc`** | **4** | `crc32_ieee` (tablas nibble/byte 4× unrolled), `crc16_ccitt`, `adler32`, `fletcher16`, `xor_checksum` |
| `std/ringbuf.dm` | **`no_alloc`** | **4** | `RingBuf64`, `RingBuf256`, `RingBufI64` en stack con wrap bitmask branchless e índices circulares verificados |
| `std/bytes.dm` | zero-copy | **2** | Comparación, búsqueda, conteo, `bytes_hexdump` y cotas verificadas de slices |
| `std/region.dm` | arenas | **14** | Helpers verificados de alineamiento/padding/tamaños para `region do \|arena\|` y `region_format_bytes` |
| `std/pool.dm` | pools | **3** | `GraphNode`, `PoolStats` y kernels generacionales verificados (`pool_slot_valid?`, `pool_next_gen`, `pool_next_cap`) |
| `std/ffi.dm` | C FFI | — | Wrappers NULL-safe de `libc` (`strlen`, `atoi`, `abs`, `getpid`, `memcmp`) y memoria (`ffi_null`, `ffi_from_cstr`, `ffi_alloc`/`ffi_free`) |

### 2. Sistemas, CLI, IO, Configs, Encoding, Criptografía, PRNG y Tiempo (13 módulos · 24 teoremas)

| Módulo | Lean 4 | Resumen |
| :--- | :---: | :--- |
| `std/io.dm` | — | `read_text`, `write_text`, `append_text`, `remove_file`, `file_size`, `file_exists?`, `read_lines`/`write_lines`, `print_kv`, `print_divider` (0 alloc) |
| `std/path.dm` | — | Ergonomía `Pathname` zero-copy (`path_join`, `path_dirname`, `path_basename`, `path_extname`, `path_stem`, `path_normalize`) |
| `std/cli.dm` | — | `Env` (`cli_env_get`/`has?`, `cli_raw_args`) y parser `CliArgs` (`--flag`, `-f`, `--k=v`, `--k v`, `--`, posicionales) |
| `std/conf.dm` | — | `.conf` / `.ini` / `.env` (con `export K=V`), `.casecmp?` sin allocs, `conf_sections`/`conf_keys` y `ConfBuilder` |
| `std/toml.dm` | — | Tablas `[a.b]`, strings escapados, `Float64`, arrays inline, `toml_tables`/`toml_keys` y `TomlBuilder` |
| `std/yaml.dm` | — | Secciones anidadas, listas `- item` y flow `[a, b]`, escapes, `Float64` y `YamlBuilder` |
| `std/encoding.dm` | **6** | Hex (`hex_encode`/`decode`/`valid?`) y Base64 / Base64url RFC 4648 con longitudes verificadas |
| `std/crypto.dm` | **2** | FNV-1a (32/64), DJB2, SHA-256 (FIPS 180-4, 8× unrolled), HMAC-SHA256 (RFC 4231) y comparación tiempo-constante `ct_eq?` |
| `std/rand.dm` | **3** | PRNG determinista SplitMix64 (`Rng`), rangos/floats/barajado y `uuid_v4!` (RFC 4122) |
| `std/time.dm` | **9** | `Duration`, `Stopwatch` monotónico, calendario civil UTC O(1) Howard Hinnant (`DateTime`, ISO-8601) y conversiones verificadas |
| `std/log.dm` | **1** | `LogLevel` + `Logger` estructurado en texto plano o JSON con filtro verificado |
| `std/semver.dm` | **3** | `SemVer` parser/formatter/comparator y rangos (`^`, `~`, `>=`, `<=`, `>`, `<`, `=`) con compatibilidad verificada |
| `std/glob.dm` | — | `glob_match?` y `glob_filter` iterativos libres de ReDoS (`*`, `?`, `[a-z]`, `[!a-z]`, `**`) |

### 3. Web, Ruby-Core, HashMap/Set, HTML/Markdown, JSON/URL/HTTP y ANSI TUI (10 módulos · 29 teoremas)

| Módulo | Lean 4 | Resumen |
| :--- | :---: | :--- |
| `std/string.dm` | **8** | Suite Ruby (`str_split`, `str_lines`, `str_words`, `str_replace`, `ljust`/`rjust`/`center`, `chomp`, `truncate`, `snake`/`kebab`/`camel_case`) + ASCII verificado |
| `std/map.dm` | **3** | `StrMap` y `IntMap` (con `.inc!` estilo Ruby `tally`) en Demantoid puro con open addressing + FNV-1a |
| `std/set.dm` | — | `StrSet` y `IntSet` con álgebra de conjuntos (`union`, `intersection`, `difference`, `subset?`) |
| `std/range.dm` | **6** | `IntRange` inclusivo/exclusivo con `contains?`, `clamp`, `overlap?`, `to_array` y `.sum` en O(1) |
| `std/json.dm` | — | Validador estricto RFC 8259 (`json_valid?`), rutas anidadas, tipos, `JsonBuilder` y `JsonArrayBuilder` |
| `std/url.dm` | **1** | `view struct UrlParts` zero-copy single-pass (`url_parse`), `url_encode`/`decode`, `url_join` y `QueryBuilder` |
| `std/http.dm` | **7** | Clasificadores HTTP verificados, tabla de status/MIME, `view struct HttpReqLine`, headers case-insensitive y cookies |
| `std/html.dm` | — | Escape seguro contra XSS (`html_write_escaped!`, `html_escape`/`unescape`) y `HtmlBuilder` |
| `std/md.dm` | — | Markdown → HTML seguro contra XSS (bloquea `javascript:`/`data:`/`vbscript:`, H1–H6, listas ordenadas, `~~del~~`, `MdBuilder`) |
| `std/ansi.dm` | **4** | Colores ANSI, `ansi_strip`, `progress_bar` (aritmética verificada) y `TableBuilder` con ancho automático |

### 4. Data Science, Matemáticas, Estadística, Álgebra Lineal, Algoritmos y CSV (6 módulos · 37 teoremas)

| Módulo | Lean 4 | Resumen |
| :--- | :---: | :--- |
| `std/math.dm` | **21** | Kernels enteros verificados (`abs`, `clamp`, `safe_div`, `div_ceil`, `mod_euclid`, `midpoint`, `saturating_*`, `sum_range` O(1)), teoría de números y suite `Float64` completa |
| `std/array.dm` | — | Ergonomía Ruby (`min`/`max`/`sum`/`product`, `include?`, `index`, `take`/`drop`/`slice`, `uniq`, `concat`, `linspace`, `join_strings`/`join_f64`) |
| `std/csv.dm` | — | CSV RFC 4180 quote-aware multilínea, escaneo SIMD zero-copy (`csv_cell`, `csv_get_by_header`), columnas tipadas (`str`/`f64`/`i64`) y `CsvBuilder` |
| `std/algo.dm` | **4** | Quicksort iterativo Hoare + median-of-3 (stack fijo, 0 heap allocs), `bsearch`/`lower_bound`/`upper_bound`, `kth_smallest_f64`, Kadane, Levenshtein |
| `std/stats.dm` | **5** | `WelfordStats` streaming, media/varianza/mediana/cuantiles/IQR, `Summary5`, regresión lineal OLS (`LinearFit`), Pearson, z-scores, EMA e histogramas |
| `std/linalg.dm` | **7** | Vectores `Float64` (`dot`, normas, coseno, `ml_sigmoid`/`ml_relu`/`vec_softmax`) y `Matrix` densa row-major (`matmul` transpuesta 4× unrolled, `transpose`, `trace`, `det_2x2`/`3x3`) |

---

## Programas Ejecutables (`programs/` — 19 programas)

| Archivo | Qué demuestra | Comando sugerido |
| :--- | :--- | :--- |
| [01_hello_ruby_style.dm](programs/01_hello_ruby_style.dm) | Ergonomía Ruby: `String`/`Str`, interpolación, UTF-8 `take_chars`, `10.times`, `defer` | `dm run programs/01_hello_ruby_style.dm` |
| [02_verified_bank_and_math.dm](programs/02_verified_bank_and_math.dm) | Conservación bancaria MVS y `std.math` **probados en Lean 4** + ejecución nativa | `dm run --verified programs/02_verified_bank_and_math.dm` |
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
├── std/                             # Librería estándar Ruby-style (38 módulos · 24 verificados en Lean 4)
├── crates/
│   ├── demantoid-ast/               # AST, Spans y diagnósticos con línea/columna
│   ├── demantoid-lexer/             # Lexer con interpolación `#{...}`, `?`/`!`, `@campo`, `\xNN`
│   ├── demantoid-parser/            # Parser descendiente recursivo + Pratt
│   ├── demantoid-typeck/            # Type checker + MVS/View/Aliasing/Move/Trait/no_alloc checker
│   ├── demantoid-verify/            # VIR funcional puro -> Lean 4 + specs.lock (SHA-256) + audit TCB
│   ├── demantoid-codegen-llvm/      # Emisor LLVM 23 IR (genéricos, Option/Result, RAII drop, task_scope, C FFI, cross-compile)
│   ├── demantoid-lsp/               # Language Server stdio JSON-RPC 2.0 (zero-dependency, hover/completion/definition/diagnostics)
│   └── demantoid-cli/               # Binario `dm` (10 subcomandos) + tests E2E completos
├── editors/demantoid-vscode/        # Extensión Antigravity IDE / VS Code (TextMate, snippets, cliente `dm lsp`, `.vsix`)
├── .agents/plugins/demantoid/       # Antigravity Agent Plugin (skill `demantoid-dev` + `rules/AGENTS.md`, synced con `~/.gemini/config/plugins/demantoid/`)
├── programs/                        # 19 programas ejecutables (incl. c_lib_demo/counter_c.c y benchmarks)
└── examples/                        # 6 especificaciones de diseño de alto y bajo nivel
```
