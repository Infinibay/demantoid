// Documentación de Demantoid — Bloque 6: Dominando la Biblioteca Estándar (67 Módulos)
// Capítulos 6.1, 6.2, 6.3, 6.4 (Español)
// Cargado antes de website/data/es/guide.js

window.DEMANTOID_BLOCK6_ES = [
  // ===========================================================================
  // CAPÍTULO 6.1: COLECCIONES, ITERADORES PEREZOSOS, TEXTO, UNICODE Y REGEX
  // ===========================================================================
  {
    slug: "std-collections-and-text",
    part: "bloque-6",
    number: "6.1",
    title: "Colecciones, iteradores perezosos (`Enumerable[T]`), texto, Unicode y Regex",
    shortTitle: "Colecciones y Texto",
    level: "Intermedio",
    readMinutes: 16,
    cardSummary:
      "Genéricos monomorfizados en std.col.* (Enumerable[T], adaptadores perezosos, Map, Set, Deque, Heap, LRU, BitVec, UnionFind) y std.text.* (Unicode NFC/NFD/grafemas, formato, regex Thompson NFA sin ReDoS, glob).",
    summary:
      "Cómo los módulos de colecciones y texto de Demantoid combinan ergonomía estilo Ruby con rendimiento monomorfizado sin GC: `Iterator[T]`, métodos por defecto sin GC de `Enumerable[T]`, combinadores perezosos, estructuras genéricas e introsort, helpers `extend StrView`, normalización Unicode y segmentación de grafemas, regex Thompson NFA en tiempo lineal y glob.",
    badges: ["std.col.*", "Enumerable[T]", "std.text.*", "Unicode", "Thompson NFA"],
    sections: [
      {
        id: "col-overview-and-enumerable",
        title: "Genéricos sin GC, `Iterator[T]` y `Enumerable[T]`",
        blocks: [
          {
            type: "p",
            text: "La capa de colecciones de Demantoid ([std.col.iter](#stdlib/std.col.iter), [std.col.map](#stdlib/std.col.map), [std.col.set](#stdlib/std.col.set), [std.col.deque](#stdlib/std.col.deque), [std.col.array](#stdlib/std.col.array), [std.col.algo](#stdlib/std.col.algo), [std.col.range](#stdlib/std.col.range)) es **100% monomorfizada** en tiempo de compilación. No existe ninguna jerarquía `Object` empaquetada, ni reservas ocultas de closures en el heap al pasar un bloque, ni un recolector de basura escaneando tus mapas o colas."
          },
          {
            type: "p",
            text: "Dos traits complementarios en [std.col.iter](#stdlib/std.col.iter) unifican la iteración en toda la biblioteca estándar:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`Enumerable[T]` (basado en push, ergonomía Ruby):** implementa un único método `def each` que haga `yield` de cada elemento, y tu tipo hereda automáticamente métodos por defecto en línea y sin GC (`map`, `select`, `reject`, `each_with_index`, `first`, `to_a`, `any?`, `all?`, `count`, `reduce`). Como los bloques se expanden en el punto de llamada, un `select` o `map` compila al mismo código máquina que un bucle `while` escrito a mano.",
              "**`Iterator[T]` (basado en pull, pipelines perezosos):** implementa `def next! -> Option[T]` y compone adaptadores perezosos sin asignaciones — `TakeIter[I, T]`, `DropIter[I, T]`, `StepByIter[I, T]`, `ZipIter[A, B, IA, IB]` y `EnumerateIter[I, T]` — mediante `iter.take_iter`, `iter.drop_iter`, `iter.step_by_iter`, `iter.zip_iter` y `iter.enumerate_iter`. Nada reserva un `Array` intermedio hasta que consumes el pipeline."
            ]
          },
          {
            type: "concept",
            why: "En lenguajes con GC, encadenar `.drop(2).take(10).zip(otro)` reserva arrays temporales o closures en el heap. En Demantoid, los structs de iteradores perezosos viven en el stack y se monomorfizan en un único bucle fusionado.",
            when: "Usa `Enumerable[T]` (`each`, `map`, `select`) para transformaciones ergonómicas en una pasada, y adaptadores perezosos de `Iterator[T]` (`RangeIter`, `ArrayIter[T]`, `TakeIter`, `ZipIter`) al recorrer secuencias grandes o acotar trabajo con terminación temprana.",
            how: "Ambos traits se apoyan en especialización en compilación: `Enumerable[T]` expande en línea los bloques `yield` sin marcos de closure en heap, mientras que `Iterator[T]` encapsula el estado en structs de stack cuyas llamadas a `next!` LLVM desvirtualiza y desenrolla."
          },
          {
            type: "p",
            text: "¿Qué ocurre si sigues llamando a `next!` sobre un `Iterator[T]` ya agotado? Sigue devolviendo `None` de forma segura sin entrar en pánico. Cuando necesites materializar un iterador perezoso en un `Array`, recórrelo con `for x in iter` (o llama a `.to_array!` en `RangeIter` / `.to_a` en tipos `Enumerable[T]`)."
          },
          {
            type: "table",
            caption: "Los 7 módulos de `std.col.*` de un vistazo",
            headers: ["Módulo", "Tipos y algoritmos clave", "Cuándo usarlo"],
            rows: [
              [
                "[std.col.iter](#stdlib/std.col.iter)",
                "`Iterator[T]`, `Enumerable[T]`, `RangeIter`, `ArrayIter[T]`, `TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`",
                "Pipelines perezosos, tipos iterables propios y rangos con paso sin materializar arrays."
              ],
              [
                "[std.col.map](#stdlib/std.col.map)",
                "`Map[K, V]` (`for (k, v) in map`), `map.tally`, `map.group_by`",
                "Mapas hash O(1), histogramas de frecuencia y agrupación de registros por clave."
              ],
              [
                "[std.col.set](#stdlib/std.col.set)",
                "`Set[T]` (`union`, `intersection`, `difference`, `subset?`, `disjoint?`)",
                "Deduplicación, comprobación de pertenencia y álgebra de conjuntos sobre cualquier tipo `Hashable + Equatable`."
              ],
              [
                "[std.col.deque](#stdlib/std.col.deque)",
                "`Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec`, `UnionFind`",
                "Colas en buffer circular, colas de prioridad (min-heap), cachés acotadas, bitsets compactos y componentes conexas."
              ],
              [
                "[std.col.array](#stdlib/std.col.array)",
                "`chunks`, `windows`, `flatten`, `uniq`, `zip`, `join`, `min`, `max`, `sum_i64`",
                "Ventanas deslizantes, lotes, deduplicación y formateo de elementos de arrays."
              ],
              [
                "[std.col.algo](#stdlib/std.col.algo)",
                "`sort![T]` (introsort), `binary_search`, `lower_bound`, `upper_bound`, `dedup!`, `levenshtein`",
                "Ordenamiento in-place O(N log N), búsquedas O(log N) y distancia de edición."
              ],
              [
                "[std.col.range](#stdlib/std.col.range)",
                "`IntRange` (implementa `Enumerable[Int64]`), `range.intersect`",
                "Intervalos enteros inclusivos/exclusivos, pasos y cálculo de solapamiento."
              ]
            ]
          }
        ]
      },
      {
        id: "col-structures-and-algo",
        title: "Elegir estructuras en `std.col.*` (`Map`, `Set`, `Deque`, `Heap`, `LRU`, `algo`)",
        blocks: [
          {
            type: "p",
            text: "Cada contenedor en `std.col.*` sigue la **disciplina de nombres MVS** de Demantoid: las consultas de solo lectura (`size`, `has?`, `get`, `peek`, `empty?`) nunca mutan, mientras que los mutadores llevan el sufijo `!` (`set!`, `delete!`, `push_front!`, `pop_back!`, `put!`, `union!`). `Map[K, V]` soporta iteración ergonómica por tuplas (`for (k, v) in m`) además de helpers de agregación de alto nivel como `map.tally(words)` y `map.group_by`."
          },
          {
            type: "p",
            text: "Para algoritmos de sistemas, [std.col.deque](#stdlib/std.col.deque) agrupa cinco estructuras probadas en un solo módulo: un buffer circular de doble extremo (`Deque[T]`), un min-heap genérico (`BinaryHeap[T]`), una caché O(1) con desalojo acotado (`LruCache[K, V].with_capacity(n)`), un `BitVec` dinámico y un conjunto disjunto con compresión de caminos (`UnionFind`). Por su parte, [std.col.algo](#stdlib/std.col.algo) ofrece introsort genérico (`algo.sort!(mut xs)`) que funciona tanto sobre `Int64` como sobre `String` (o cualquier tipo `Comparable`), junto con `binary_search`, `lower_bound`, `upper_bound`, `dedup!` y `levenshtein`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Componiendo `Map`, `LruCache`, `BinaryHeap`, `UnionFind` y `algo.sort!` genérico",
            code: "import std.col.map\nimport std.col.deque\nimport std.col.algo\nimport std.col.array\n\ndef collection_tour\n  # 1. Conteo de frecuencias con map.tally + iteración por tuplas\n  words = Array[String].new\n  words.push!(\"ruby\")\n  words.push!(\"rust\")\n  words.push!(\"ruby\")\n  counts = map.tally(words)\n  for (word, freq) in counts\n    puts \"#{word}: #{freq}\"\n  end\n\n  # 2. Caché LRU acotada en O(1)\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"a\".to_string, 1)\n  cache.put!(\"b\".to_string, 2)\n  _ = cache.get!(\"a\".to_string)   # promueve \"a\" a más reciente\n  cache.put!(\"c\".to_string, 3)    # desaloja \"b\"\n  assert !cache.has?(\"b\".to_string) && cache.has?(\"a\".to_string)\n\n  # 3. Introsort genérico in-place + búsqueda binaria + deduplicación\n  nums = [42, -5, 19, 7, 7, 0]\n  algo.sort!(mut nums)\n  assert (algo.binary_search(nums, 19) ?? -1) == 4\n  algo.dedup!(mut nums)\n  assert array.join(nums, \",\") == \"-5,0,7,19,42\"\n\n  # 4. Componentes conexas con Union-Find\n  dsu = UnionFind.new(5)\n  _ = dsu.union!(0, 1)\n  _ = dsu.union!(1, 2)\n  assert dsu.connected!(0, 2) && dsu.component_size!(0) == 3\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Casos borde comunes en `std.col.*`: claves ausentes, pops vacíos, orden previo y claves propias",
            text: "**Claves ausentes y estructuras vacías:** `Map.get(k)` devuelve `Option[V]` (`None` si la clave no existe — de ahí el uso seguro de `?? 0`), y `Deque.pop_front!`/`pop_back!` así como `BinaryHeap.pop!` devuelven `Option[T]` (`None` cuando están vacías, nunca entran en pánico). Cualquier struct propio que implemente `Hashable + Equatable` sirve como clave de `Map`/`Set`. **Orden previo y max-heap:** tanto `algo.binary_search` como `algo.dedup!` requieren que el array esté ordenado antes (`algo.sort!(mut nums)`), o devolverán resultados sin sentido; además, `BinaryHeap[T]` es un min-heap — para un max-heap, niega claves numéricas o envuélvelas en un struct con `Comparable` invertido. **Por qué `\"a\".to_string`:** los literales de texto son vistas prestadas `StrView` (de 2ª clase, no almacenables en structs), por lo que contenedores propietarios como `Map[String, V]` o `LruCache[String, V]` requieren claves `String` propias."
          }
        ]
      },
      {
        id: "text-unicode-regex-glob",
        title: "Cadenas, Unicode completo, formato sensible al ancho, Regex Thompson NFA y Glob",
        blocks: [
          {
            type: "p",
            text: "El procesamiento de texto en Demantoid abarca cinco módulos especializados bajo `std.text.*`, todos diseñados para aceptar vistas `StrView` sin copia (y despachar automáticamente sobre `String` propios sin clonar):"
          },
          {
            type: "table",
            caption: "Los 5 módulos de `std.text.*`",
            headers: ["Módulo", "Destacados", "Garantías clave"],
            rows: [
              [
                "[std.text.string](#stdlib/std.text.string)",
                "29 métodos `extend StrView`: `dedent`, `snake_case`, `pascal_case`, `title_case`, `replace`, `count_substr`, `repeat`, recorte y partición.",
                "Despacho automático tanto en `StrView` como en `String` propios."
              ],
              [
                "[std.text.unicode](#stdlib/std.text.unicode)",
                "Validación UTF-8 (`valid?`), `codepoints`, `char_count`, normalización NFC/NFD (`normalize_nfc`, `normalize_nfd`), `case_fold_eq?`, `graphemes` / `grapheme_count` UAX #29, `display_width` CJK/emoji, `truncate` y `reverse` seguros.",
                "Rechaza secuencias UTF-8 sobrelargas y surrogates UTF-16; jamás corta en mitad de una secuencia multibyte ni de una marca combinante."
              ],
              [
                "[std.text.fmt](#stdlib/std.text.fmt)",
                "`hex_u64`, `bin_u64`, `oct_u64`, `int_grouped`, `bytes_human`, `sci_f64`, `pad_left` / `pad_right` conscientes del ancho Unicode y `table` ASCII.",
                "Usa `unicode.display_width` para que las columnas con CJK y emojis se alineen con precisión."
              ],
              [
                "[std.text.regex](#stdlib/std.text.regex)",
                "`Regex.compile` que devuelve `Result[Regex, ParseError]`, `is_match?`, `find`, `find_all`, `replace`, `replace_all`, `split`.",
                "Motor **Thompson NFA**: tiempo lineal garantizado `O(N · M)` — 100% inmune a backtracking catastrófico (ReDoS)."
              ],
              [
                "[std.text.glob](#stdlib/std.text.glob)",
                "`glob.match?` (soporta `*`, `?` y `**` recursivo), `glob.filter`.",
                "Filtrado rápido de rutas para herramientas de build, linters y recorridos de directorios."
              ]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Por qué importa Thompson NFA en producción (`std.text.regex`)",
            text: "Los motores regex con backtracking (PCRE, `re` de Python, `RegExp` de JavaScript) tardan tiempo exponencial `O(2^N)` ante entradas adversarias como evaluar `(a+)+b` contra 60 `'a'` seguidas de `'c'`, habilitando ataques ReDoS. [std.text.regex](#stdlib/std.text.regex) simula todos los estados NFA activos en paralelo en estricto tiempo `O(N · M)` — la misma prueba patológica en `programs/26_std_collections_regex_unicode.dm` termina en menos de un milisegundo."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si una regex usa backreferences/lookarounds o llega UTF-8 inválido?",
            text: "**Límites intencionales de Regex:** para garantizar tiempo lineal sin ReDoS, `Regex.compile` rechaza backreferences (`\\1`), lookarounds (`(?=...)`) y sintaxis inválida devolviendo `Err(ParseError)`. **UTF-8 no confiable y unidades de longitud:** valida primero entradas externas con `unicode.valid?` y elige la métrica adecuada: `.size` mide **bytes** UTF-8, `unicode.char_count` cuenta **valores escalares Unicode** (code points), `unicode.grapheme_count` cuenta **caracteres percibidos por el usuario** (grafemas UAX #29 como letras con acentos combinantes o emojis ZWJ) y `unicode.display_width` mide **columnas de terminal** (2 celdas para CJK y emojis anchos)."
          }
        ]
      },
      {
        id: "col-text-pipeline-example",
        title: "Todo junto: analizador de logs y rutas seguro con Unicode",
        blocks: [
          {
            type: "p",
            text: "El programa autónomo siguiente combina [std.col.iter](#stdlib/std.col.iter), [std.col.map](#stdlib/std.col.map), [std.col.algo](#stdlib/std.col.algo), [std.text.unicode](#stdlib/std.text.unicode), [std.text.regex](#stdlib/std.text.regex), [std.text.glob](#stdlib/std.text.glob) y [std.text.fmt](#stdlib/std.text.fmt) en un pipeline compacto y sin GC:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Pipeline completo: iteradores perezosos, `Map`, `algo.sort!`, Unicode NFC, regex Thompson NFA y glob",
            code: "module StdColTextPipeline\n\nimport std.col.iter\nimport std.col.map\nimport std.col.algo\nimport std.text.unicode\nimport std.text.regex\nimport std.text.glob\nimport std.text.fmt\n\ndef main -> Int64\n  # 1. Pipeline perezoso: suma pares en [0, 10) sin reservar ningún Array\n  even_sum = iter.range_iter_step(0, 10, 2).sum!\n  assert even_sum == 20\n\n  # 2. Extrae códigos de estado con regex Thompson NFA en tiempo lineal y los cuenta\n  re_status = Regex.compile(\"status=[0-9]+\") or return 1\n  log_blob = \"GET /api status=200; POST /auth status=401; GET /health status=200\"\n  matches = re_status.find_all(log_blob)\n  tags = Array[String].new\n  i = 0\n  while i < matches.size.to_int\n    tags.push!(matches[i].as_str.to_string)\n    i += 1\n  end\n  counts = map.tally(tags)\n  assert (counts.get(\"status=200\") ?? 0) == 2\n  assert (counts.get(\"status=401\") ?? 0) == 1\n\n  # 3. Normalización Unicode NFC y equivalencia de case-folding\n  accent = unicode.encode_char(0x0301) or return 1\n  decomposed = \"cafe\" + accent\n  assert unicode.normalize_nfc(decomposed) == \"café\"\n  assert unicode.case_fold_eq?(\"CAFÉ\", decomposed)\n  assert unicode.display_width(\"日本語\") == 6\n\n  # 4. Filtrado glob + introsort genérico + formato legible\n  paths = Array[String].new\n  paths.push!(\"src/net/http.dm\")\n  paths.push!(\"src/col/map.dm\")\n  paths.push!(\"README.md\")\n  dm_files = glob.filter(\"src/**/*.dm\", paths)\n  algo.sort!(mut dm_files)\n  assert dm_files.size == 2_u64 && dm_files[0] == \"src/col/map.dm\"\n  assert fmt.bytes_human(2048_u64) == \"2.00 KiB\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuál es la diferencia arquitectónica clave entre `Enumerable[T]` e `Iterator[T]` en `std.col.iter`?",
        options: [
          "`Enumerable[T]` requiere un recolector de basura mientras que `Iterator[T]` es `no_alloc`",
          "`Enumerable[T]` es basado en push con métodos por defecto en línea sin GC (`map`, `select`), mientras que `Iterator[T]` es basado en pull (`next!`) para combinadores perezosos sin asignaciones (`TakeIter`, `ZipIter`)",
          "`Iterator[T]` solo funciona sobre `Int64`, mientras que `Enumerable[T]` funciona sobre cualquier tipo",
          "Son alias idénticos del mismo trait"
        ],
        answerIndex: 1,
        explanation:
          "`Enumerable[T]` deriva métodos en línea estilo Ruby a partir de un único `each`, mientras que `Iterator[T]` expone `next! -> Option[T]` para componer adaptadores perezosos (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`) en el stack sin arrays intermedios."
      },
      {
        question: "¿Por qué `std.text.regex` es inmune a ataques ReDoS (Regular Expression Denial-of-Service)?",
        options: [
          "Limita las cadenas de entrada a 1 KiB",
          "Compila los patrones a un Thompson NFA que ejecuta en tiempo lineal garantizado `O(N · M)` sin backtracking exponencial",
          "Lanza un hilo watchdog que mata coincidencias lentas tras 100 ms",
          "Prohíbe cuantificadores como `+` y `*`"
        ],
        answerIndex: 1,
        explanation:
          "Al simular los estados NFA en paralelo (Thompson NFA), incluso patrones patológicos como `(a+)+b` se ejecutan en estricto tiempo `O(N · M)`."
      },
      {
        question: "¿Qué función de `std.text.unicode` considera equivalentes `\"CAFÉ\"` (`U+00E9` precompuesto) y `\"cafe\\u0301\"` (`'e' + U+0301` descompuesto)?",
        options: [
          "`unicode.valid?`",
          "`unicode.display_width`",
          "`unicode.case_fold_eq?`",
          "`unicode.grapheme_count`"
        ],
        answerIndex: 2,
        explanation:
          "`unicode.case_fold_eq?` es consciente de NFD y realiza case folding latino/griego no ASCII, reconociendo como equivalentes las formas precompuestas y descompuestas."
      },
      {
        question: "¿Qué módulo de `std.col.*` provee `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `BitVec` y `UnionFind`?",
        options: [
          "`std.col.array`",
          "`std.col.algo`",
          "`std.col.deque`",
          "`std.col.set`"
        ],
        answerIndex: 2,
        explanation:
          "`std.col.deque` agrupa `Deque[T]`, `BinaryHeap[T]` (min-heap), `LruCache[K, V]`, `BitVec` y `UnionFind`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 6.2: I/O EN STREAMING, SISTEMA DE ARCHIVOS, COMPRESIÓN PURA Y OS
  // ===========================================================================
  {
    slug: "std-io-fs-and-os",
    part: "bloque-6",
    number: "6.2",
    title: "I/O en streaming, sistema de archivos, compresión pura y OS/CLI/Tiempo",
    shortTitle: "I/O, FS, Compresión y OS",
    level: "Intermedio",
    readMinutes: 17,
    cardSummary:
      "Traits componibles Reader/Writer/Seeker, File/TempDir RAII, guardas verificadas contra path traversal, DEFLATE/Gzip/LZ4/TAR en Demantoid puro y std.os.* (sys, Command, Duration/TZif, CLI, Term, Log).",
    summary:
      "Cómo construir herramientas de sistemas fiables con los dominios I/O y OS de Demantoid: adaptadores genéricos `Reader`/`Writer`/`Seeker` (`BufReader`, `BufWriter`, `Cursor`), handles RAII deterministas y escrituras atómicas, guardas verificadas contra zip-slip y path traversal, compresión y archivos 100% en Demantoid puro, `Command` sin inyección de shell, zonas horarias RFC 8536 TZif, CLI y logging estructurado.",
    badges: ["std.io.*", "RAII", "Gzip/TAR puro", "std.os.*", "TZif"],
    sections: [
      {
        id: "io-traits-and-adapters",
        title: "Traits componibles `Reader`, `Writer`, `Seeker` y adaptadores con buffer",
        blocks: [
          {
            type: "p",
            text: "En el núcleo de [std.io](#stdlib/std.io) viven tres traits mínimos y componibles — `Reader`, `Writer` y `Seeker` (con `SeekFrom::Start`, `Current`, `End`) — todos devolviendo `Result[T, IoError]` tipado de [std.error](#stdlib/std.error). Como archivos (`File`), sockets de red (`TcpStream`, `UnixStream`), flujos TLS (`TlsStream`) y buffers en memoria (`Cursor`) implementan estos traits, cualquier algoritmo genérico funciona sobre todos ellos sin cambios:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Algoritmos genéricos en streaming:** `io.read_all![R: Reader]`, `io.read_exact!`, `io.read_to_string!`, `io.write_all![W: Writer]` e `io.copy![R: Reader, W: Writer]` transfieren bytes sin acoplarse a un transporte concreto.",
              "**Adaptadores con buffer sin sobrecoste:** `BufReader[R: Reader]` y `BufWriter[W: Writer]` agrupan lecturas y escrituras pequeñas en bloques del tamaño de una llamada al sistema (con límites verificados formalmente por `buf_cap_clamp`). `BufWriter` implementa `impl Drop`, vaciando automáticamente el buffer al salir de ámbito.",
              "**`Cursor` en memoria y [std.io.bytes](#stdlib/std.io.bytes):** `Cursor` implementa `Reader`, `Writer` y `Seeker` sobre un buffer de bytes en memoria — ideal para probar códecs de protocolo, escritores CSV (`csv.write_row!(mut cur, row)`), tramas WebSocket y loggers estructurados (`log.write_entry!(mut cur, ...)`) sin tocar disco ni sockets."
            ]
          },
          {
            type: "concept",
            why: "Acoplar parsers, loggers o serializadores directamente a `File` o `TcpStream` dificulta componerlos y complica sus pruebas unitarias.",
            when: "Escribe tus funciones de I/O contra `[R: Reader]` o `[W: Writer]` siempre que solo necesites flujos secuenciales de bytes; envuelve bucles calientes en `BufReader`/`BufWriter`.",
            how: "Las restricciones de traits genéricos se monomorfizan en compilación, de modo que `io.copy!(mut reader, mut writer)` no introduce ningún despacho dinámico."
          },
          {
            type: "code",
            lang: "dm",
            title: "`BufWriter[Cursor]` con buffer e `io.copy!` genérico (`std.io`)",
            code: "import std.io\nimport std.error\n\ndef buffered_copy_demo -> Result[String, IoError]\n  mut src = Cursor.from_str(\"línea 1\\nlínea 2\\n\")\n  mut dst = Cursor.new\n  mut bw  = BufWriter[Cursor].with_capacity(take dst, 256)\n  _ = try io.copy!(mut src, mut bw)\n  try bw.flush!\n  inner = bw.into_inner!\n  Ok(inner.to_string)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "¿Por qué llamar `try bw.flush!` si `BufWriter` ya vacía el buffer en `Drop`? (y `read_exact!` vs `read_all!`)",
            text: "Como `def drop!` no puede devolver un `Result`, cualquier error de I/O (disco lleno, pipe roto o desconexión de socket) durante el vaciado implícito al destruir `BufWriter` se descarta silenciosamente. Cuando la durabilidad importe, llama siempre explícitamente a `try bw.flush!` antes de salir de ámbito. En lecturas, distingue `io.read_exact!` (devuelve `Err(IoError)` si encuentra EOF prematuro antes de completar los bytes pedidos) de `io.read_all!` (lee limpiamente hasta EOF y devuelve `Ok(bytes)`)."
          }
        ]
      },
      {
        id: "fs-path-and-compress",
        title: "Sistema de archivos RAII, guardas verificadas de rutas y compresión pura",
        blocks: [
          {
            type: "p",
            text: "El resto de módulos bajo `std.io.*` combinan limpieza RAII determinista con invariantes de seguridad formales:"
          },
          {
            type: "table",
            caption: "Módulos de sistema de archivos, rutas y compresión en `std.io.*`",
            headers: ["Módulo", "Tipos y helpers principales", "Seguridad y diseño"],
            rows: [
              [
                "[std.io.fs](#stdlib/std.io.fs)",
                "`File`, `OpenOptions`, `TempFile`, `TempDir`, `fs.write_atomic`, `fs.write_str_atomic`, `fs.walk`, `fs.stat`/`lstat`, `fs.realpath`",
                "`File`, `TempFile` y `TempDir` implementan `Drop` para que descriptores y directorios temporales nunca fuguen ante un `try`/`return` temprano. Las escrituras atómicas escriben a un temporal hermano y renombran."
              ],
              [
                "[std.io.path](#stdlib/std.io.path)",
                "`FilePath`, `path.join`, `path.normalize`, `path.dirname`/`basename`/`stem`/`extname`, `path.is_within_root?`, `path.relative_to`",
                "`path.is_within_root?(root, target)` neutraliza ataques de traversal `..` antes de abrir rutas provistas por el usuario."
              ],
              [
                "[std.io.compress](#stdlib/std.io.compress)",
                "DEFLATE (Huffman dinámico + LZ77), Gzip (RFC 1952), Zlib (RFC 1950), LZ4, RLE, PKZIP (`ZipEntry`, `zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), Zstd (`zstd_*`/`tarzst_*`), `xxh64`, ustar TAR (`TarEntry`, `tar_pack`, `targz_pack`)",
                "100% Demantoid puro (¡cero dependencias C de `libz`/`liblz4`/`libzstd`/`libbz2`!). Verifica CRC32, Adler32 y xxHash64 al decodificar, impone topes contra zip-bombs y rechaza rutas zip-slip mediante `compress.tar_safe_path?`."
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Ida y vuelta ZIP, Zstd y Gzip en Demantoid puro (`std.io.compress`)",
            code: "import std.io.compress\nimport std.error\n\ndef compress_formats_demo -> Result[Unit, IoError]\n  zip_bytes = try compress.zip_pack([ZipEntry.text_file(\"app.cfg\", \"mode=fast\\n\")])\n  entry = try compress.zip_extract_entry(zip_bytes, \"app.cfg\", 65_536)\n  assert entry.data_as_string == \"mode=fast\\n\"\n\n  raw = \"telemetría de alto rendimiento\".as_bytes.to_array\n  zst = compress.zstd_compress(raw)\n  gz  = compress.gzip_compress(raw)\n  out_zst = try compress.zstd_decompress(zst, 65_536)\n  out_gz  = try compress.gzip_decompress(gz, 65_536)\n  assert compress.xxh64(out_zst, 0_u64) == compress.xxh64(out_gz, 0_u64)\n  Ok(Unit)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Symlinks, zip-slip, zip-bombs y fallos de E/S en `std.io.{fs,path,compress}`",
            text: "**Symlinks dentro de `root`:** `path.is_within_root?(root, target)` es puramente léxico — si un sistema de archivos no confiable puede contener un enlace simbólico dentro de `root` apuntando a `/etc/passwd`, resuelve primero la ruta canónica en disco con `fs.realpath` antes de comprobar `is_within_root?`. **Zip-bombs, streams corruptos y archivos ausentes:** toda función de descompresión (`gzip_decompress`, `zlib_decompress`, `lz4_decompress`, `deflate_decompress`, `targz_unpack`) exige `max_out_bytes`, y `tar_pack`/`targz_unpack` rechazan escapes (`../`) y rutas absolutas con `compress.tar_safe_path?`. Checksums corruptos, streams truncados, payloads que exceden `max_out_bytes`, entradas o archivos inexistentes y renombrados entre sistemas de archivos devuelven todos `Err(IoError)` limpiamente (cero pánicos)."
          }
        ]
      },
      {
        id: "os-sys-process-time-cli",
        title: "Primitivas del SO, subprocesos seguros, calendario/TZif, CLI, terminal y logging",
        blocks: [
          {
            type: "p",
            text: "El dominio `std.os.*` cubre todo lo que necesita una herramienta CLI, un demonio o un servicio de sistemas del sistema operativo — sin invocar shells ni fugar descriptores:"
          },
          {
            type: "table",
            caption: "Los 8 módulos de `std.os.*`",
            headers: ["Módulo", "Abstracciones clave", "Por qué destaca"],
            rows: [
              [
                "[std.os](#stdlib/std.os)",
                "`os.args`, `os.env`, `os.set_env!`, `os.cwd`, `os.exit!`",
                "Entorno de proceso y directorio de trabajo multiplataforma."
              ],
              [
                "[std.os.sys](#stdlib/std.os.sys)",
                "`OwnedFd`, `Pipe`, `Mmap` (`mmap_anon_rw`), `eventfd`, `memfd_create`, `poll_fd`, banderas de señal (`install_flag!`, `take_flag!`)",
                "Wrappers RAII para descriptores POSIX y mapeos de memoria junto con guardas verificadas `mmap_span_valid?` y `prot_is_wx?`."
              ],
              [
                "[std.os.process](#stdlib/std.os.process)",
                "`Command.new(prog)`, `.arg!`, `.env!`, `.cwd!`, `.output!`, `.spawn!`",
                "Pasa un vector `argv` explícito directamente a `execvp` — **cero inyección de shell** porque nunca se invoca `/bin/sh -c`."
              ],
              [
                "[std.os.time](#stdlib/std.os.time)",
                "`Duration` (`extend Int64`: `.ns`, `.us`, `.ms`, `.seconds`, `.minutes`, `.hours`, `.days`), `Instant`, `DateTime` (ISO-8601/RFC 3339/RFC 2822), `TimeZone` (parser RFC 8536 TZif en Demantoid puro)",
                "Núcleos gregorianos verificados (`is_leap_year?`, `days_in_month`), cronometraje monotónico con `Instant` y transiciones IANA sin carreras globales de `tzset`."
              ],
              [
                "[std.os.cli](#stdlib/std.os.cli)",
                "`CliSpec`, `CliArgs`, `cli.parse`",
                "Flags declarativos, opciones, subcomandos y generación automática de `--help` con `ParseError` tipado."
              ],
              [
                "[std.os.term](#stdlib/std.os.term)",
                "`isatty_stdout?`, `no_color?`, estilos ANSI (`bold`, `green`, `red`, `cyan`), `TableBuilder`, helpers de cursor y pantalla alterna",
                "Respeta automáticamente la convención `NO_COLOR` y la detección de TTY."
              ],
              [
                "[std.os.log](#stdlib/std.os.log)",
                "`LogLevel`, `LogRecord`, `Logger`, genérico `log.write_entry![W: Writer]`",
                "Logging estructurado en texto o JSON hacia stderr, archivos o un `Cursor` en memoria."
              ],
              [
                "[std.os.ffi](#stdlib/std.os.ffi)",
                "`CStr`, `ffi.null?`, `ffi.from_cstr`, `ffi.c_memcmp`",
                "Utilidades auditables de FFI en C explicadas en detalle en el [Cap. 4.4](#guide/c-ffi-and-audit)."
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Flags CLI declarativos y `Duration` / `DateTime` (`std.os.cli` + `std.os.time`)",
            code: "import std.os.cli\nimport std.os.time\nimport std.error\n\ndef parse_cli_and_time(argv: Array[String]) -> Result[Int64, ParseError]\n  spec = CliSpec.new(\"worker\", \"Ejecutor de trabajos en segundo plano\")\n  spec.flag!(\"verbose\", \"v\", \"Activar logs de depuración\")\n  spec.option!(\"timeout-s\", \"t\", \"Timeout en segundos\", \"30\")\n  args = try cli.parse(spec, argv)\n  secs = args.get_i64(\"timeout-s\") ?? 30\n  budget = secs.seconds.add(250.ms)\n  dt = DateTime.from_unix(1_735_689_600)\n  puts \"inicio=#{dt.to_iso8601} presupuesto_ms=#{budget.as_ms}\"\n  Ok(budget.as_ms)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Errores de subprocesos, flags CLI inválidos y `Instant` vs `DateTime`",
            text: "**`Command`:** un binario inexistente o un fallo al lanzar el proceso devuelve `Err(IoError)`, mientras que un subproceso que arranca y termina con código distinto de cero devuelve `Ok(Output)` — comprueba siempre `out.status == 0`. **`std.os.cli`:** flags desconocidos o valores enteros malformados (como `--timeout-s abc` leído con `get_opt_i64`) devuelven `Err(ParseError)` limpiamente en lugar de hacer fallback silencioso; `--help` se maneja de forma estructurada mediante `help_requested?` y `help_text`. **`Instant` vs `DateTime`:** usa `Instant` monotónico para medir duraciones y timeouts (inmune a saltos NTP y cambios DST), y reserva `DateTime` + `TimeZone` TZif para marcas de reloj de pared y calendario."
          }
        ]
      },
      {
        id: "io-os-pipeline-example",
        title: "Todo junto: empaquetado seguro, `Cursor` I/O y unidades `Duration`",
        blocks: [
          {
            type: "p",
            text: "Observa con qué naturalidad se componen [std.io](#stdlib/std.io), [std.io.path](#stdlib/std.io.path), [std.io.compress](#stdlib/std.io.compress) y [std.os.time](#stdlib/std.os.time) en un único programa autónomo:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Guarda de rutas segura, ida y vuelta `.tar.gz` en Demantoid puro, `Cursor` `Writer` y `Duration`",
            code: "module StdIoOsPipeline\n\nimport std.io\nimport std.io.path\nimport std.io.compress\nimport std.os.time\n\ndef main -> Int64\n  # 1. Guarda verificada contra traversal antes de tocar cualquier archivo\n  assert path.is_within_root?(\"/srv/app\", \"/srv/app/releases/v1.tar.gz\")\n  assert !path.is_within_root?(\"/srv/app\", \"/srv/app/../../etc/passwd\")\n\n  # 2. Ida y vuelta ustar TAR + Gzip en Demantoid puro (con topes zip-slip y zip-bomb)\n  entries = Array[TarEntry].new\n  entries.push!(TarEntry.dir(\"pkg\"))\n  entries.push!(TarEntry.text_file(\"pkg/config.toml\", \"port = 8080\\n\"))\n  tgz = compress.targz_pack(entries) or return 1\n  unpacked = compress.targz_unpack(tgz, 65536) or return 1\n  assert unpacked.size == 2_u64\n  assert unpacked[1].data_as_string == \"port = 8080\\n\"\n\n  # 3. Writer genérico mediante Cursor en memoria\n  cur = Cursor.new\n  _ = io.write_all!(mut cur, unpacked[1].data_as_string.as_bytes) or return 1\n  assert cur.to_string == \"port = 8080\\n\"\n\n  # 4. Unidades ergonómicas Duration (extend Int64) + helpers verificados de calendario\n  timeout = 2.seconds.add(500.ms)\n  assert timeout.as_ms == 2500\n  assert time.is_leap_year?(2024) && !time.is_leap_year?(2100)\n  assert time.days_in_month(2024, 2) == 29\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `std.io.compress.gzip_decompress(data, max_out_bytes)` exige un argumento explícito `max_out_bytes`?",
        options: [
          "Porque los arrays de Demantoid no pueden crecer dinámicamente",
          "Para prevenir ataques zip-bomb en los que un payload comprimido pequeño se expande a memoria ilimitada",
          "Porque las cabeceras Gzip RFC 1952 no incluyen checksum",
          "Para coincidir con la ABI de `zlib` en C"
        ],
        answerIndex: 1,
        explanation:
          "Imponer un techo explícito de descompresión garantiza que los payloads comprimidos no confiables no puedan agotar la memoria RAM."
      },
      {
        question: "¿Por qué `std.os.process.Command` es inmune por construcción a la inyección de shell?",
        options: [
          "Escapa cada punto y coma con barra invertida antes de llamar a `/bin/sh`",
          "Pasa cada `.arg!(...)` directamente en un vector `argv` a `execvp` sin invocar ningún shell",
          "Prohíbe espacios dentro de los argumentos",
          "Solo ejecuta binarios ubicados en `/usr/bin`"
        ],
        answerIndex: 1,
        explanation:
          "`Command` construye un vector `argv` explícito y ejecuta el binario directamente, por lo que metacaracteres como `;`, `|` o `$(...)` jamás son interpretados por un shell."
      },
      {
        question: "¿Qué ocurre si una función que usa `BufWriter[File]` o `TempDir` retorna antes de tiempo mediante `try`?",
        options: [
          "Los bytes en buffer se pierden y el directorio temporal queda en disco",
          "Demantoid ejecuta `impl Drop` deterministamente al salir de ámbito, vaciando `BufWriter` y eliminando `TempDir`",
          "Un recolector de basura en segundo plano lo limpia eventualmente",
          "El compilador rechaza `try` dentro de funciones que usan `TempDir`"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid garantiza RAII LIFO determinista (`impl Drop`), de modo que `BufWriter`, `File`, `TempFile`, `TempDir`, `OwnedFd` y `Mmap` se liberan de forma fiable en toda ruta de salida."
      },
      {
        question: "¿Qué función de `std.io.path` protege contra ataques de directory traversal como `../../etc/passwd`?",
        options: [
          "`path.extname`",
          "`path.is_within_root?`",
          "`path.to_posix`",
          "`path.list_sep`"
        ],
        answerIndex: 1,
        explanation:
          "`path.is_within_root?(root, target)` normaliza las rutas y verifica que `target` permanezca estrictamente dentro de `root`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 6.3: REDES, HTTPS/TLS 1.3, CRIPTOGRAFÍA, VALUEARENA Y SQLITE
  // ===========================================================================
  {
    slug: "std-net-crypto-and-data",
    part: "bloque-6",
    number: "6.3",
    title: "Redes, HTTPS/TLS 1.3, criptografía, `ValueArena` y SQLite",
    shortTitle: "Redes, Crypto y Datos",
    level: "Intermedio",
    readMinutes: 19,
    cardSummary:
      "Sockets RAII, DNS, OpenSSL TLS 1.3, HTTP/HTTPS y WebSockets; criptografía moderna AEAD/X25519/Ed25519 con zeroize! volátil; ValueArena O(1) unificado para JSON/TOML/YAML; y SQLite tipado.",
    summary:
      "Cómo construir servicios de red completos sin GC: sockets IPv4/IPv6/TCP/UDP/Unix que implementan `Reader`/`Writer`, TLS 1.3 con `std.net.tls`, `HttpClient`/`HttpRouter`/`HttpServer`/`HttpsServer` con gzip automático y WebSockets RFC 6455, criptografía autenticada con comparaciones en tiempo constante y borrado volátil de secretos, el `ValueArena` unificado para JSON/TOML/YAML y SQLite tipado con `SqlValue::Null`, `Blob` y transacciones.",
    badges: ["std.net.*", "TLS 1.3", "std.crypto.*", "ValueArena", "SQLite"],
    sections: [
      {
        id: "net-tls-http-ws",
        title: "Sockets RAII, DNS, TLS 1.3 nativo vs OpenSSL TLS, HTTP/HTTPS y WebSockets",
        blocks: [
          {
            type: "p",
            text: "La pila de red de Demantoid (`std.net.*`) se construye directamente sobre los traits `Reader`/`Writer` de `std.io` y el RAII MVS (`impl Drop`), de modo que cada socket y sesión TLS se cierra deterministamente al salir de ámbito — incluso bajo concurrencia estructurada con `task_scope`:"
          },
          {
            type: "table",
            caption: "Los 6 módulos de `std.net.*`",
            headers: ["Módulo", "Tipos y capacidades clave", "Detalles de producción"],
            rows: [
              [
                "[std.net](#stdlib/std.net)",
                "`Ipv4Addr`, `Ipv6Addr` (compresión `::` RFC 5952), `IpAddr`, `SocketAddr`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`",
                "Helpers verificados de máscaras CIDR (`valid_port?`, `cidr_prefix_mask`); todos los sockets de flujo implementan `Reader`/`Writer` y `Drop` RAII."
              ],
              [
                "[std.net.dns](#stdlib/std.net.dns)",
                "`dns.lookup(host)` + códec wire RFC 1035",
                "Resuelve nombres de host a valores `IpAddr` tipados."
              ],
              [
                "[std.net.tls](#stdlib/std.net.tls)",
                "`TlsConfig` (SNI, `with_ca_file!`, `with_min_version!(0x0304_u16)`), `TlsStream` (`connect`, `accept_stream`, `protocol_version`)",
                "TLS 1.2/1.3 vía FFI con OpenSSL (enlazado automáticamente solo si se importa) para compatibilidad heredada con TLS 1.2; para TLS 1.3 en Demantoid puro sin dependencias C, usa [std.crypto.tls](#stdlib/std.crypto.tls) + [std.crypto.x509](#stdlib/std.crypto.x509)."
              ],
              [
                "[std.net.url](#stdlib/std.net.url)",
                "`UrlParts` sin copia, `url.parse_strict`, `QueryBuilder`, percent-encoding estricto RFC 3986",
                "Guardas de esquema seguro y normalización de rutas sin reservas redundantes."
              ],
              [
                "[std.net.http](#stdlib/std.net.http)",
                "`HttpClient`, `HttpRouter`, `StatefulRouter[S]`, `http.get_json`, `HttpServer`, `HttpsServer`, `HttpRequest`, `HttpResponse`, `HttpHeaders`",
                "Cabeceras case-insensitive O(1) (`get_opt`), rutas con estado `StatefulRouter[S]` (`Fn(HttpRequest, S) -> HttpResponse`) y parámetros `:id` (`req.param_opt`), guardas contra CRLF/request-smuggling, transferencia chunked, **descompresión Gzip automática**, multipart y SSE."
              ],
              [
                "[std.net.ws](#stdlib/std.net.ws)",
                "`ws.accept_key`, `WsFrame`, genéricos `ws.write_frame!`/`ws.read_frame!`",
                "Framing completo RFC 6455 sobre cualquier `Reader`/`Writer` (incluyendo `TcpStream`, `TlsStream` o `Cursor` en tests)."
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Certificados TLS inválidos y respuestas HTTP 4xx/5xx",
            text: "**Verificación TLS por defecto:** `TlsConfig` valida la cadena contra el almacén CA del sistema (o un CA fijado con `with_ca_file!`), devolviendo `Err(TlsError)` ante certificados expirados, emisores no confiables o discrepancias de hostname/SAN (en el ejemplo de loopback inferior, `TlsConfig.default(\"localhost\")` verifica el SAN `localhost` del certificado aunque el socket marque `127.0.0.1`). **HTTP 404/500 y redirecciones:** las respuestas del servidor `4xx`/`5xx` devuelven `Ok(resp)` (inspecciona siempre `resp.status`), mientras que fallos de DNS, red, timeout o TLS devuelven `Err(...)`; además, la descompresión automática Gzip respeta límites de tamaño contra zip-bombs."
          }
        ]
      },
      {
        id: "crypto-rand-encoding-uuid",
        title: "Criptografía autenticada moderna, tiempo constante y codificaciones",
        blocks: [
          {
            type: "p",
            text: "En lugar de exponer cifrados de bloque crudos sin autenticación propensos a errores, [std.crypto](#stdlib/std.crypto) se centra en primitivas modernas resistentes al mal uso junto con [std.crypto.tls](#stdlib/std.crypto.tls), [std.crypto.x509](#stdlib/std.crypto.x509), [std.crypto.rand](#stdlib/std.crypto.rand), [std.crypto.encoding](#stdlib/std.crypto.encoding) y [std.crypto.uuid](#stdlib/std.crypto.uuid):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Hashing y KDFs ([std.crypto](#stdlib/std.crypto)):** SHA-256, SHA-384, SHA-512, SHA-3, BLAKE2s, HMAC-SHA256/384, HKDF-SHA256/384 (`crypto.hkdf_sha256`, `crypto.hkdf_sha384`) y PBKDF2.",
              "**Cifrado autenticado (AEAD):** ChaCha20-Poly1305, AES-128-GCM y AES-256-GCM (`crypto.aes128_gcm_*`, `crypto.aes256_gcm_*`) con datos asociados autenticados (AAD) y etiquetas de 16 bytes.",
              "**Acuerdo de claves y firmas asimétricas:** Diffie-Hellman X25519, firmas Ed25519, ECDH y ECDSA NIST P-256 (`p256_ecdh`, `p256_sign`, `p256_verify`), además de RSA PKCS#1 v1.5 y RSA-PSS (`rsa_pss_sign_sha256`, `rsa_pss_verify_sha256`).",
              "**TLS 1.3 nativo y X.509 en Demantoid puro ([std.crypto.tls](#stdlib/std.crypto.tls), [std.crypto.x509](#stdlib/std.crypto.x509)):** handshakes cliente/servidor RFC 8446 completos (`NativeTlsStream`), códecs ASN.1 DER/PEM, verificación de cadena/hostname X.509 v3 y emisión de certificados Ed25519 autofirmados con **cero dependencia de OpenSSL**.",
              "**CSPRNG, codificaciones y UUIDs:** aleatoriedad criptográfica del SO (`rand.csprng_bytes` en [std.crypto.rand](#stdlib/std.crypto.rand)), Hex/Base32/Base64/Base64URL en [std.crypto.encoding](#stdlib/std.crypto.encoding) y UUIDv4/v5/v7 ordenables por tiempo en [std.crypto.uuid](#stdlib/std.crypto.uuid)."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "TLS 1.3 nativo + X.509 en Demantoid puro y firma NIST P-256 (`std.crypto.{tls,x509}` + `std.crypto`)",
            code: "import std.crypto\nimport std.crypto.x509\nimport std.crypto.tls\nimport std.error\n\ndef native_pki_and_p256_demo -> Result[Unit, CryptoError]\n  # 1. Firma y verificación ECDSA NIST P-256 (determinista RFC 6979)\n  mut priv: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  priv[31] = 19_u8\n  pub_k = try crypto.p256_public_key(priv)\n  sig = try crypto.p256_sign(priv, \"release-v0.2\".as_bytes)\n  assert crypto.p256_verify(pub_k.as_bytes, \"release-v0.2\".as_bytes, sig.as_bytes)\n  crypto.zeroize_fixed32!(mut priv)\n\n  # 2. Certificado X.509 v3 en Demantoid puro + verificación de cadena/hostname (cero OpenSSL)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(7_u8)\n  der = x509.generate_self_signed_ed25519_der(seed, \"edge.demantoid.dev\")\n  cert = try x509.parse_cert_der(der.as_bytes)\n  try x509.verify_cert_chain([cert], [cert], \"edge.demantoid.dev\")\n  assert tls.tls13_record_ciphertext_len(1024) == 1041\n  Ok(Unit)\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Higiene frente a canales laterales: `ct_eq?` y `zeroize!` volátil",
            text: "Nunca compares MACs, HMACs ni secretos compartidos con `==` (que cortocircuita en el primer byte distinto y filtra información de tiempo). Usa siempre `crypto.ct_eq?` o `crypto.ct_eq_fixed32?`. Asimismo, borra las claves privadas efímeras y claves de sesión antes de retornar con `crypto.zeroize!` o `crypto.zeroize_fixed32!`, que emplean una barrera de escritura volátil para que la eliminación de escrituras muertas de LLVM `-O3` no elimine el borrado."
          }
        ]
      },
      {
        id: "data-value-arena-and-sqlite",
        title: "`ValueArena` O(1) unificado (JSON/TOML/YAML), CSV/EnvFile y SQLite tipado",
        blocks: [
          {
            type: "concept",
            why: "Los DOM tradicionales de JSON/YAML reservan un nodo en heap por valor y forman árboles recursivos de punteros que presionan al asignador y complican la propiedad sin GC.",
            when: "Usa `ValueArena` siempre que parsees archivos de configuración, payloads REST o conviertas entre JSON, TOML y YAML.",
            how: "`std.data.json`, `std.data.toml` y `std.data.yaml` parsean todos en el mismo `ValueArena` plano e indexado de `std.data.value` (con helpers `obj_set_*!`/`obj_get_*` usados también por `#[derive(Serialize, Deserialize)]`) — cero GC, cero ciclos de punteros, indexación O(1), `ParseError(line, col)` estructurado y serialización cruzada instantánea (`json.stringify(toml_arena)`)."
          },
          {
            type: "p",
            text: "Junto al trío unificado sobre `ValueArena` ([std.data.value](#stdlib/std.data.value), [std.data.json](#stdlib/std.data.json), [std.data.toml](#stdlib/std.data.toml), [std.data.yaml](#stdlib/std.data.yaml)), el dominio `std.data.*` incluye:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**[std.data.csv](#stdlib/std.data.csv):** soporte de BOM UTF-8, delimitadores personalizados (p. ej. `;` o `\\t`), consulta por cabecera (`get_by_header_with`) y escritura en streaming sobre cualquier `Writer` (`csv.write_row!(mut writer, row)`).",
              "**[std.data.envfile](#stdlib/std.data.envfile):** parseo de `.env` (`dotenv_parse`, `dotenv_get_i64`, `dotenv_get_bool?`) y archivos INI con secuencias de escape e interpolación `${VAR}`.",
              "**[std.data.sqlite](#stdlib/std.data.sqlite):** `SqliteDb` RAII (`open`, `open_memory`), `PreparedStmt` parametrizados (`bind_null!`, `bind_int!`, `bind_real!`, `bind_text!`, `bind_blob!`) que evitan la inyección SQL, transacciones explícitas `begin!`/`commit!`/`rollback!` (y guardas `Transaction` con rollback automático), y `SqlValue` fuertemente tipado donde `SqlValue::Null` jamás se confunde con el texto literal `\"NULL\"` y `SqlValue::Blob` preserva bytes `0x00` incrustados intactos."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "`PreparedStmt` parametrizado y `SqlValue` tipado (`std.data.sqlite`)",
            code: "import std.data.sqlite\nimport std.error\n\ndef sqlite_demo -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.exec!(\"CREATE TABLE items (id INTEGER PRIMARY KEY, name TEXT, note TEXT)\")\n  stmt = try db.prepare(\"INSERT INTO items (id, name, note) VALUES (?1, ?2, ?3)\")\n  try stmt.bind_int!(1, 1)\n  try stmt.bind_text!(2, \"gem\")\n  try stmt.bind_null!(3)\n  try stmt.execute!\n\n  q = try db.prepare(\"SELECT name, note FROM items WHERE id = ?1\")\n  try q.bind_int!(1, 1)\n  rows = try q.query_all!\n  Ok(rows.size.to_i64)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Entradas malformadas en `ValueArena`, coincidencia `SqlValue` y rollback automático en SQLite",
            text: "**JSON/TOML/YAML y desajustes de tipo:** cualquier error de sintaxis devuelve `Err(ParseError)` con `line` y `col` exactos, y `arena.as_int(id)` devuelve `None` (sin coerción implícita de cadena a entero) si el campo contiene `\"8443\"` en vez de `8443`. **SQLite `SqlValue` y `Transaction`:** inspecciona cada columna de forma exhaustiva con `match` sobre `SqlValue::Null | SqlValue::Int(n) | SqlValue::Real(f) | SqlValue::Text(s) | SqlValue::Blob(b)`; una `Transaction` sin `commit!` ejecuta rollback automáticamente en su `Drop` ante cualquier `try` temprano, y las violaciones de restricción o bloqueos (`SQLITE_BUSY`) devuelven `Err(DbError)`."
          }
        ]
      },
      {
        id: "net-crypto-data-example",
        title: "Todo junto: `ValueArena`, criptografía autenticada y HTTPS TLS 1.3 en loopback",
        blocks: [
          {
            type: "p",
            text: "Primero, un ejemplo autónomo verificable que combina `ValueArena` entre formatos (TOML → JSON), cifrado autenticado X25519 + HKDF-SHA256 + AES-256-GCM y borrado volátil de claves:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "`ValueArena` unificado (TOML → JSON) + X25519 / HKDF-SHA256 / AES-256-GCM + `zeroize!`",
            code: "module StdNetCryptoDataDemo\n\nimport std.data.value\nimport std.data.toml\nimport std.data.json\nimport std.crypto\nimport std.crypto.rand\n\ndef random32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef main -> Int64\n  # 1. Parsea TOML en ValueArena, consulta en O(1) y re-emite como JSON\n  cfg_toml = \"[service]\\nname = \\\"ledger\\\"\\nport = 8443\\n\"\n  arena = toml.parse(cfg_toml) or return 1\n  port_id = arena.path(arena.root, \"service.port\") or return 1\n  assert (arena.as_int(port_id) ?? 0) == 8443\n  payload_json = json.stringify(arena)\n  assert payload_json.contains?(\"\\\"ledger\\\"\")\n\n  # 2. Acuerdo de claves X25519 + HKDF-SHA256 + AEAD AES-256-GCM\n  alice_priv = random32\n  bob_priv = random32\n  shared_a = crypto.x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  shared_b = crypto.x25519(bob_priv, crypto.x25519_public_key(alice_priv))\n  assert crypto.ct_eq_fixed32?(shared_a, shared_b)\n\n  key_vec = crypto.hkdf_sha256(\"salt\".as_bytes, crypto.fixed32_to_hex(shared_a).as_bytes, \"cfg-aead\".as_bytes, 32)\n  aes_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    aes_key[i] = key_vec[i]\n    i += 1\n  end\n  nonce: FixedArray[UInt8, 12] = FixedArray.filled(7_u8)\n  sealed = crypto.aes256_gcm_encrypt(aes_key, nonce, \"config-v1\".as_bytes, payload_json.as_bytes)\n  opened = crypto.aes256_gcm_decrypt(aes_key, nonce, \"config-v1\".as_bytes, sealed.ciphertext.as_bytes, sealed.tag) or return 1\n  assert opened.size == payload_json.size.to_u64\n\n  # 3. Borra secretos con barrera volátil antes de salir\n  crypto.zeroize_fixed32!(mut alice_priv)\n  crypto.zeroize_fixed32!(mut bob_priv)\n  crypto.zeroize_fixed32!(mut aes_key)\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "NUNCA reutilices un par `(clave, nonce)` AEAD en producción",
            text: "El `nonce = FixedArray.filled(7_u8)` del ejemplo anterior existe **solo para doctests deterministas**. En producción **JAMÁS reutilices un par `(key, nonce)`** en AES-256-GCM ni en ChaCha20-Poly1305: reutilizar un nonce rompe catastróficamente tanto la confidencialidad como la autenticidad. Genera siempre un nonce fresco de 12 bytes con `rand.csprng_bytes(12)` / `rand.csprng_fill!` (o un contador estrictamente único por clave). Además, si el texto cifrado, el AAD o la etiqueta de 16 bytes fueron manipulados, `aes256_gcm_decrypt` y `chacha20_poly1305_decrypt` devuelven `Err(CryptoError)` sin filtrar ningún byte de texto plano."
          },
          {
            type: "p",
            text: "Y así es como `programs/29_std_https_tls_gzip.dm` compone `task_scope`, `TcpListener`, `TlsStream`, `compress.gzip_compress` y `HttpClient` para servir y consumir un endpoint **TLS 1.3 + auto-gzip** con fijación de CA propia:"
          },
          {
            type: "code",
            lang: "dm",
            title: "HTTPS TLS 1.3 + Gzip automático de extremo a extremo (`programs/29_std_https_tls_gzip.dm`)",
            code: "import std.net\nimport std.net.tls\nimport std.net.http\nimport std.io.compress\n\ndef serve_and_fetch(cert_path: StrView, key_path: StrView) -> Result[String, String]\n  mut listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(\"falló bind\")\n  port = listener.local_port or return Err(\"falló port\")\n  payload = \"{\\\"service\\\":\\\"demantoid-https\\\",\\\"tls\\\":\\\"1.3\\\"}\"\n\n  task_scope do |s|\n    srv = s.spawn {\n      if Ok((stream, _peer)) = listener.accept!\n        if Ok(mut tstream) = TlsStream.accept_stream(take stream, cert_path, key_path)\n          if Ok(_req) = http.read_request_from!(mut tstream)\n            gz = compress.gzip_compress(payload.as_bytes.to_array)\n            resp = HttpResponse.bytes(200, \"application/json\", gz)\n            resp.set_header!(\"Content-Encoding\", \"gzip\")\n            _ = http.write_response_to!(mut tstream, resp)\n          end\n          tstream.close!\n        end\n      end\n    }\n\n    tls_cfg = TlsConfig.default(\"localhost\")\n    tls_cfg.with_ca_file!(cert_path)\n    tls_cfg.with_min_version!(0x0304_u16) # Exige TLS 1.3\n\n    client = HttpClient.new\n    client.with_timeout!(5000)\n    client.with_tls_config!(tls_cfg)\n\n    resp = client.get(\"https://127.0.0.1:#{port}/api\") or return Err(\"falló get\")\n    assert resp.status == 200 && resp.body_str == payload.to_string\n    srv.join\n    Ok(resp.body_str)\n  end\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `std.data.json`, `std.data.toml` y `std.data.yaml` parsean todos en `std.data.value.ValueArena`?",
        options: [
          "Porque Demantoid no soporta tipos `enum`",
          "Para almacenar los árboles parseados en una arena plana indexada O(1) sin GC, sin ciclos de punteros y con serialización cruzada instantánea (p. ej. TOML → JSON)",
          "Porque SQLite exige `ValueArena` para guardar columnas JSON",
          "Para comprimir cadenas automáticamente con Gzip"
        ],
        answerIndex: 1,
        explanation:
          "Compartir una `ValueArena` plana e indexada elimina grafos recursivos de punteros en heap, evita ciclos de referencias sin GC y permite parsear TOML/YAML y emitir JSON (o viceversa) directamente."
      },
      {
        question: "¿Cuál es el propósito de `crypto.zeroize_fixed32!(mut key)` en `std.crypto`?",
        options: [
          "Genera 32 bytes criptográficamente aleatorios iguales a cero",
          "Limpia los bytes de una clave secreta mediante una barrera de escritura volátil para que LLVM `-O3` no elimine el borrado como escritura muerta",
          "Calcula el hash SHA-256 de la clave",
          "Libera la clave devolviéndola al asignador global del heap"
        ],
        answerIndex: 1,
        explanation:
          "Sin una barrera volátil, un compilador optimizador puede eliminar legalmente un borrado justo antes de que una variable de stack salga de ámbito. `zeroize!` garantiza que la memoria se sobrescriba realmente."
      },
      {
        question: "¿Cómo evita `std.data.sqlite` confundir un `NULL` de SQL con la cadena literal `\"NULL\"`?",
        options: [
          "Prohíbe insertar el texto `\"NULL\"` en columnas TEXT",
          "Representa los valores de columna como un ADT `SqlValue` tipado con variantes distintas `SqlValue::Null` y `SqlValue::Text(String)` (además de `SqlValue::Blob` para binario)",
          "Codifica `NULL` como `0`",
          "Convierte todos los `NULL` en cadenas vacías"
        ],
        answerIndex: 1,
        explanation:
          "`SqlValue` es un tipo suma real (`Null`, `Int`, `Real`, `Text`, `Blob`), por lo que `SqlValue::Null` nunca colisiona con `SqlValue::Text(\"NULL\")` y los blobs binarios preservan bytes NUL incrustados."
      },
      {
        question: "¿Qué ocurre cuando `HttpClient` recibe una respuesta HTTP con `Content-Encoding: gzip`?",
        options: [
          "Devuelve error salvo que enlaces `libz` manualmente",
          "Descomprime el cuerpo automáticamente usando el decodificador Gzip puro de `std.io.compress`",
          "Elimina la cabecera y deja los bytes comprimidos sin tocar",
          "Solo funciona sobre HTTP plano, no sobre HTTPS/TLS 1.3"
        ],
        answerIndex: 1,
        explanation:
          "`std.net.http.HttpClient` se integra directamente con `std.io.compress` en Demantoid puro para descomprimir de forma transparente respuestas `Content-Encoding: gzip` tanto en HTTP como en HTTPS/TLS 1.3."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 6.4: CÁLCULO NUMÉRICO, DECIMAL EXACTO NO_ALLOC, BIGINT, STATS Y LINALG
  // ===========================================================================
  {
    slug: "std-math-decimal-linalg",
    part: "bloque-6",
    number: "6.4",
    title: "Cálculo numérico, `Decimal` exacto `no_alloc`, `BigInt`, estadística y álgebra SIMD",
    shortTitle: "Math, Decimal y LinAlg",
    level: "Intermedio",
    readMinutes: 15,
    cardSummary:
      "Matemática entera verificada y Complex, Decimal base-10 100% no_alloc (14+ teoremas verificados), BigInt de precisión arbitraria, estadística en streaming Welford/Welch y Matrix/QR/Cholesky/FFT con SIMD.",
    summary:
      "Computación científica, financiera y de procesamiento de señales en el dominio `std.math*` de Demantoid: aritmética entera verificada formalmente y `Complex`, `Decimal` exacto sin heap y sin deriva IEEE-754, `BigInt` multi-limb, estadística en streaming numéricamente estable (`WelfordStats`, `Summary5`, `LinearFit`, `WelchTTest`) y álgebra lineal acelerada con SIMD (`Matrix`, LU, QR, Cholesky) más FFT Radix-2.",
    badges: ["std.math.*", "Decimal no_alloc", "BigInt", "Estadística", "LinAlg SIMD + FFT"],
    sections: [
      {
        id: "math-and-complex",
        title: "Matemática extendida, núcleos enteros verificados y `Complex`",
        blocks: [
          {
            type: "p",
            text: "La suite numérica de Demantoid se divide en cinco módulos limpios para que los programas embebidos o financieros importen únicamente lo que necesitan:"
          },
          {
            type: "table",
            caption: "Los 5 módulos de `std.math*`",
            headers: ["Módulo", "Tipos y funciones clave", "Propiedades destacadas"],
            rows: [
              [
                "[std.math](#stdlib/std.math)",
                "Verificados `safe_div`, `midpoint`, `div_ceil`, `mod_euclid`, `clamp_i64`, `saturating_add`/`sub`; `mod_pow`, `ext_gcd`; `asin`/`acos`/`atan`/`sinh`/`cosh`/`tanh`/`hypot`/`expm1`/`ln1p`/`fma`; `Complex`",
                "Los núcleos enteros llevan pruebas `verified total def` contra desbordamiento y división por cero; `Complex` soporta aritmética rectangular y polar (`from_polar`, `exp`, `norm`, `arg`)."
              ],
              [
                "[std.math.decimal](#stdlib/std.math.decimal)",
                "`Decimal` (`parse`, `from_cents`, `from_int`, `add`, `sub`, `mul`, `div`, `round`, `compare`, `format`)",
                "**100% `no_alloc`** (¡cero reservas en heap!) con **14 teoremas verificados formalmente** dentro del módulo — ideal para facturación, contabilidad y libros contables embebidos/HFT."
              ],
              [
                "[std.math.bigint](#stdlib/std.math.bigint)",
                "`BigInt` (`from_i64`, `parse`, `add`, `sub`, `mul`, `pow`, `div_rem`, `gcd`, `mod_pow`, `to_s`)",
                "Enteros con signo de precisión arbitraria multi-limb (p. ej. `2^128`, `50!`, exponenciación modular de escala RSA)."
              ],
              [
                "[std.math.stats](#stdlib/std.math.stats)",
                "`WelfordStats`, `Summary5`, `LinearFit`, `WelchTTest`, `weighted_mean`, `skewness`, `kurtosis`, `spearman_corr`, `normal_pdf`/`cdf`, `t_test_welch`",
                "El algoritmo de Welford en una pasada evita cancelación catastrófica al calcular varianza sobre flujos grandes o desplazados."
              ],
              [
                "[std.math.linalg](#stdlib/std.math.linalg)",
                "`linalg.dot`, `Matrix`, `matmul`, `transpose`, `det`, `lu_solve`, `inverse`, `QrDecomp` (`qr_decomp`), `cholesky`, FFT/IFFT Radix-2",
                "Usa SIMD hardware (`Vec4f64`) y despacho `#[multiversion]` para núcleos densos de vectores/matrices y FFT compleja."
              ]
            ]
          }
        ]
      },
      {
        id: "decimal-and-bigint",
        title: "`Decimal` `no_alloc` sin deriva y `BigInt` de precisión arbitraria",
        blocks: [
          {
            type: "concept",
            why: "El punto flotante binario IEEE-754 no puede representar exactamente `0.1` ni `0.2` (`0.1 + 0.2 == 0.30000000000000004`), provocando derivas silenciosas de centavos en facturas, impuestos y libros contables.",
            when: "Usa siempre `std.math.decimal.Decimal` para moneda, tasas de interés y reglas fiscales; usa `std.math.bigint.BigInt` cuando los enteros exactos superen `Int128` (combinatoria, criptografía, racionales exactos).",
            how: "`Decimal` empaqueta su valor escalado en base 10 directamente en campos de stack bajo `no_alloc`, y formatea en un buffer de stack (`.format.eq_str?(...)`) sin una sola asignación en el heap."
          },
          {
            type: "compare",
            leftTitle: "Deriva binaria de Float64 (evitar para dinero)",
            leftLang: "dm",
            leftCode: "# El flotante binario no representa 0.10 ni 0.20 exactamente:\nsum = 0.10 + 0.20\n# sum == 0.30000000000000004 (NO 0.30!)\n\n# El redondeo fiscal acumula errores silenciosos en facturas:\nsubtotal = 19.99 * 3.0\ntax = subtotal * 0.0825\n# Obliga a parches con épsilon por todas partes",
            rightTitle: "std.math.decimal (100% no_alloc y exacto)",
            rightLang: "dm",
            rightCode: "import std.math.decimal\n\ndef invoice_total -> Result[Decimal, DecimalError]\n  d1 = try Decimal.parse(\"0.10\")\n  d2 = try Decimal.parse(\"0.20\")\n  d3 = try Decimal.parse(\"0.30\")\n  assert d1.add(d2).equals?(d3)\n\n  price = Decimal.from_cents(1999)          # 19.99\n  subtotal = price.mul(Decimal.from_int(3)) # 59.97\n  rate = try Decimal.parse(\"0.0825\")\n  tax = subtotal.mul(rate).round(2)\n  total = subtotal.add(tax)\n  assert total.format.eq_str?(\"64.92\")\n  Ok(total)\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "División, redondeo bancario y casos límite en `Decimal`, `math.safe_div` y `BigInt`",
            text: "**`Decimal.div` y redondeo:** `Decimal.div(other, target_scale) -> Result[Decimal, DecimalError]` exige una escala destino `target_scale` explícita (evitando decimales periódicos infinitos como `1 / 3`) y devuelve `Err(DecimalError)` ante división por cero o desbordamiento. Usa `.round(places)` para redondeo mitad-lejos-de-cero o `.round_half_even(places)` para redondeo bancario IEEE 754 (mitad al par). **`math.safe_div` y `BigInt`:** `math.safe_div(a, b)` impone `b: NonZeroI64` y `!(a == Int64::MIN && b == -1)` estáticamente; `BigInt.parse` devuelve `Result[BigInt, ParseError]` ante cadenas inválidas y `BigInt.div_rem` rechaza divisor `0` devolviendo `Err(ParseError)`."
          }
        ]
      },
      {
        id: "stats-and-simd-linalg",
        title: "Estadística en streaming (`WelfordStats`, `WelchTTest`) y LinAlg SIMD + FFT Radix-2",
        blocks: [
          {
            type: "p",
            text: "Para telemetría, pruebas A/B y modelado numérico, [std.math.stats](#stdlib/std.math.stats) y [std.math.linalg](#stdlib/std.math.linalg) se componen sin necesidad de instalar BLAS/LAPACK externos:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Streaming y contraste de hipótesis ([std.math.stats](#stdlib/std.math.stats)):** alimenta métricas ilimitadas en `WelfordStats.empty` (`push!`, `mean`, `variance`, `stddev`) en memoria O(1), resume arrays con `stats.summary(xs) -> Summary5`, ajusta rectas con `stats.linear_regression(xs, ys) -> LinearFit` y compara cohortes A/B con varianzas distintas mediante `stats.t_test_welch(a, b) -> WelchTTest`.",
              "**Álgebra lineal SIMD y análisis espectral ([std.math.linalg](#stdlib/std.math.linalg)):** `Matrix` soporta `matmul` acelerado con SIMD, `lu_solve` con pivoteo parcial, `det`, `inverse`, `qr_decomp` de Householder (`QrDecomp` donde `Q * R == A` y `Q^T * Q == I`), `cholesky` para matrices simétricas definidas positivas y `fft`/`ifft` Radix-2 en potencias de dos sobre `Array[Complex]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "`WelfordStats` en streaming y resolución LU en `Matrix` SIMD (`std.math.stats` + `std.math.linalg`)",
            code: "import std.math.stats\nimport std.math.linalg\n\ndef stats_and_linalg_demo -> Option[Float64]\n  mut w = WelfordStats.empty\n  for x in [10.0, 12.0, 14.0, 16.0]\n    w.push!(x)\n  end\n  fit = stats.linear_regression([1.0, 2.0, 3.0], [3.0, 5.0, 7.0])\n  a = Matrix.from_data(2, 2, [2.0, 1.0, 1.0, 3.0])\n  sol = linalg.lu_solve(a, [5.0, 10.0]) or return None\n  Some(w.mean + fit.slope + sol[0])\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Necesitas carriles SIMD crudos o kernels en GPU?",
            text: "`std.math.linalg` se apoya en `std.core.simd` (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`) y `#[multiversion]`. Cuando quieras escribir kernels SIMD propios o descargar matrices grandes a GPUs, consulta el [Cap. 4.3 · SIMD nativo y despacho por CPU](#guide/simd-and-cpu-dispatch) y el [Cap. 5.4 · Cómputo GPU agnóstico y ML](#guide/gpu-compute-and-ml)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Casos borde seguros en `WelfordStats` y `std.math.linalg`",
            text: "**`WelfordStats` con 0 o 1 muestra:** devuelve `0.0` limpiamente — jamás produce `NaN` ni división por cero (`variance` y `stddev` retornan `0.0` cuando `count == 0`; `sample_variance` y `sample_stddev` retornan `0.0` cuando `count < 2`). **Matrices singulares, dimensiones y FFT:** matrices singulares en `lu_solve`/`inverse`, matrices no simétricas definidas positivas en `cholesky` y desajustes dimensionales en `matmul` devuelven todos `Err(ParseError)` sin entrar en pánico ni arrojar basura silenciosa; en `linalg.fft`/`ifft`, las longitudes potencia de dos usan FFT Radix-2 `O(N log N)` y cualquier otra longitud cae limpiamente a una DFT exacta `O(N²)` (o `[]` si está vacía)."
          }
        ]
      },
      {
        id: "math-pipeline-example",
        title: "Todo junto: factura exacta, `BigInt`, estadística en streaming y QR/FFT",
        blocks: [
          {
            type: "p",
            text: "El programa autónomo siguiente ejercita los cinco módulos de `std.math*` en conjunto:"
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "De extremo a extremo con `std.math*`: núcleos verificados, `Decimal`, `BigInt`, `WelfordStats`, `QrDecomp` y FFT",
            code: "module StdMathSuiteDemo\n\nimport std.math\nimport std.math.decimal\nimport std.math.bigint\nimport std.math.stats\nimport std.math.linalg\n\ndef main -> Int64\n  # 1. Aritmética entera verificada sin overflow + identidad de Euler en Complex\n  assert math.midpoint(10, 20) == 15\n  assert math.div_ceil(10, 3) == 4\n  euler = Complex.new(re: 0.0, im: math.PI).exp.add(Complex.one)\n  assert euler.approx_eq?(Complex.zero, 0.000001)\n\n  # 2. Cálculo financiero exacto Decimal 100% no_alloc\n  unit_price = Decimal.from_cents(1999)\n  subtotal = unit_price.mul(Decimal.from_int(3))\n  rate = Decimal.parse(\"0.0825\") or return 1\n  tax = subtotal.mul(rate).round(2)\n  assert subtotal.add(tax).format.eq_str?(\"64.92\")\n\n  # 3. BigInt de precisión arbitraria (2^128)\n  p128 = BigInt.from_i64(2).pow(128)\n  assert p128.to_s == \"340282366920938463463374607431768211456\"\n\n  # 4. WelfordStats en streaming + prueba t de Welch\n  w = WelfordStats.empty\n  w.push!(2.0)\n  w.push!(4.0)\n  w.push!(4.0)\n  w.push!(4.0)\n  w.push!(5.0)\n  w.push!(5.0)\n  w.push!(7.0)\n  w.push!(9.0)\n  assert math.approx_eq?(w.stddev, 2.0, 0.000001)\n  wt = stats.t_test_welch([10.0, 11.0, 12.0, 13.0, 14.0], [2.0, 3.0, 4.0, 5.0, 6.0])\n  assert math.approx_eq?(wt.mean_diff, 8.0, 0.000001)\n\n  # 5. Álgebra lineal SIMD (LU + QR) y ida y vuelta FFT/IFFT Radix-2\n  a = Matrix.from_data(3, 3, [0.0, 2.0, 1.0, 1.0, -2.0, -3.0, -1.0, 1.0, 2.0])\n  sol = linalg.lu_solve(a, [3.0, 0.0, -1.0]) or return 1\n  assert math.approx_eq?(sol[0], 1.0, 0.000001) && math.approx_eq?(sol[1], 2.0, 0.000001)\n  qr = linalg.qr_decomp(a) or return 1\n  recon = linalg.matmul(qr.q, qr.r) or return 1\n  assert math.approx_eq?(recon.get(0, 1), 2.0, 0.000001)\n\n  sig = Array[Complex].with_capacity(4_u64)\n  sig.push!(Complex.new(re: 1.0, im: 0.0))\n  sig.push!(Complex.new(re: 2.0, im: 0.0))\n  sig.push!(Complex.new(re: 3.0, im: 0.0))\n  sig.push!(Complex.new(re: 4.0, im: 0.0))\n  recovered = linalg.ifft(linalg.fft(sig))\n  assert recovered[2].approx_eq?(sig[2], 0.000001)\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué puede usarse `std.math.decimal.Decimal` dentro de módulos `no_alloc` embebidos o de trading de alta frecuencia?",
        options: [
          "Delega la aritmética a un intérprete externo de Python",
          "Es 100% `no_alloc` (representación base 10 y formateo en el stack) con invariantes verificados formalmente",
          "Cae silenciosamente a `Float64` cuando `no_alloc` está activo",
          "Solo soporta centavos enteros sin punto decimal"
        ],
        answerIndex: 1,
        explanation:
          "`std.math.decimal` declara `no_alloc`, realiza matemática exacta en base 10 puramente sobre valores de stack y demuestra sus invariantes centrales con el verificador nativo de Demantoid."
      },
      {
        question: "¿Qué problema resuelve `WelfordStats` en `std.math.stats` frente a la fórmula ingenua de varianza `E[X^2] - E[X]^2`?",
        options: [
          "Evita la cancelación catastrófica en punto flotante y calcula media/varianza en una sola pasada con memoria O(1)",
          "Ordena el array de entrada en tiempo O(N)",
          "Reemplaza `Float64` por `BigInt`",
          "Solo funciona sobre histogramas de enteros"
        ],
        answerIndex: 0,
        explanation:
          "El algoritmo en línea de Welford actualiza la media y la suma de desviaciones cuadráticas en una sola pasada con memoria O(1), manteniendo precisión numérica incluso con grandes desplazamientos."
      },
      {
        question: "¿Qué descomposición de `std.math.linalg` factoriza una matriz simétrica definida positiva (SPD) en `L * L^T`?",
        options: [
          "`linalg.qr_decomp`",
          "`linalg.cholesky`",
          "`linalg.fft`",
          "`linalg.transpose`"
        ],
        answerIndex: 1,
        explanation:
          "`linalg.cholesky` calcula el factor triangular inferior `L` de una matriz SPD (devolviendo `Err` si la matriz no es definida positiva)."
      },
      {
        question: "¿Qué tipo de entrada acepta y devuelve `linalg.fft`?",
        options: [
          "`Array[Int64]`",
          "`Array[Complex]` (de `std.math`)",
          "`Matrix`",
          "`Array[Decimal]`"
        ],
        answerIndex: 1,
        explanation:
          "`linalg.fft` e `linalg.ifft` operan sobre señales `Array[Complex]` de longitud potencia de dos mediante una FFT Radix-2 Cooley-Tukey."
      }
    ]
  }
];
