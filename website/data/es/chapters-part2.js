// Demantoid Interactive Documentation — Part II: Tipos, Traits, Genéricos y Memoria MVS
// Chapters 4 & 5:
//   - Cap. 4 (`genericos-traits-extend`): Genéricos, los 14 Traits, Enumerable[T], Composición y extend
//   - Cap. 5 (`memoria-mvs-no-alloc`): Seguridad de Memoria en 5 Capas (MVS + RAII + Concurrencia + no_alloc)
// Auto-loaded via <script src="data/chapters-part2.js"></script>

window.DEMANTOID_CHAPTERS_P2_ES = [
  // ===========================================================================
  // CAPÍTULO 4: GENÉRICOS, TODOS LOS TRAITS, ENUMERABLE[T], COMPOSICIÓN Y EXTEND
  // ===========================================================================
  {
    slug: "genericos-traits-extend",
    part: "tipos-memoria",
    number: 4,
    title: "Genéricos, Todos los Traits, Enumerable[T], Composición y extend",
    shortTitle: "Genéricos y Traits",
    level: "Intermedio",
    readMinutes: 18,
    summary:
      "Enciclopedia completa del sistema de traits y polimorfismo en Demantoid: los 14 traits del lenguaje y `std/`, matriz exacta de implementaciones por tipo, genéricos monomorfizados y `const` generics, `Iterator[T]`/`Enumerable[T]` con `yield` zero-GC, composición sin herencia (`via`, `delegate`, `any`) y extensiones léxicas `extend`.",
    badges: ["14 Traits", "Genéricos", "const Generics", "Enumerable[T]", "extend"],
    sections: [
      {
        id: "catalogo-todos-los-traits",
        title: "Catálogo Exhaustivo de los 14 Traits del Lenguaje y `std/`",
        blocks: [
          {
            type: "p",
            text: "A diferencia de los lenguajes orientados a objetos tradicionales con herencia de clases, en Demantoid **todo comportamiento polimórfico se expresa mediante traits**. Además de poder definir tus propios traits, el compilador y la librería estándar proveen **14 traits fundamentales** repartidos en cuatro familias: **7 traits de núcleo en `std.prelude`**, **2 traits intrínsecos del compilador (`Copy` y `Drop`)**, **2 traits de iteración en `std.col.iter`** y **3 traits de I/O componible en `std.io`**."
          },
          {
            type: "table",
            caption: "Catálogo maestro de todos los traits integrados y de la librería estándar",
            headers: ["Trait", "Módulo", "Métodos / Firmas exactas", "Tipos integrados / `std/` que lo implementan", "Para qué se requiere"],
            rows: [
              [
                "`Equatable`",
                "`std.prelude`",
                "`def equals?(other: Self) -> Bool` (junto a `==`, `!=` nativos en escalares y texto)",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Bytes`, `Uuid`, `BigInt`, `Duration`, `Instant`, `DateTime`, `FilePath`, `ByteBuf`, `Complex`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `ValueKind`, `RegexMatch`",
                "Igualdad estructural genérica; requerido junto con `Hashable` por `Map[K, V]`, `Set[T]` y `LruCache[K, V]`."
              ],
              [
                "`Comparable`",
                "`std.prelude`",
                "`def compare(other: Self) -> Int64` (`< 0`, `0`, `> 0`; junto a `<`, `<=`, `>`, `>=` en escalares)",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Uuid`, `BigInt`, `Duration`, `Instant`, `DateTime`, `TimerEntry`",
                "Orden total: requerido por `algo.sort![T]`, `algo.binary_search[T]`, `BinaryHeap[T]`, `Enumerable.min_by[K]` y `Enumerable.max_by[K]`."
              ],
              [
                "`Hashable`",
                "`std.prelude`",
                "`def hash64 -> UInt64`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Bool`, `String`, `StrView`, `Bytes`, `Uuid`, `FilePath` *(no `Float64`)*",
                "Hashing determinista de 64 bits (SplitMix64 / FNV-1a): requerido junto con `Equatable` por `Map[K, V]`, `Set[T]` y `LruCache[K, V]`."
              ],
              [
                "`Printable`",
                "`std.prelude`",
                "`def to_s -> String`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `StrView`, `Uuid`, `BigInt`, `Duration`, `DateTime`, `FilePath`, `Complex`, `Ipv4Addr`, `Ipv6Addr`, `SocketAddr`, `ValueKind`, `RegexMatch` y los 5 tipos de `std.error`",
                "Representación legible para `print_printable(item: Printable)`, logs, depuración e interpolación explícita `\"#{x.to_s}\"`."
              ],
              [
                "`Default`",
                "`std.prelude`",
                "`def default -> Self`",
                "`Int64` (`0`), `Int32` (`0_i32`), `UInt64` (`0_u64`), `UInt32` (`0_u32`), `UInt8` (`0_u8`), `Float64` (`0.0`), `Bool` (`false`), `String` (`\"\"`), `Uuid`, `BigInt`",
                "Construcción de valores iniciales neutros en algoritmos y estructuras genéricas."
              ],
              [
                "`Clone`",
                "`std.prelude`",
                "`def clone -> Self`",
                "`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `Uuid`, `BigInt`",
                "Copia profunda explícita de valores con propiedad; requerido por `Locked[T: Clone]` y `OnceCell[T: Clone]` en `std.sync.mutex`."
              ],
              [
                "`Copy`",
                "Compilador *(marker)*",
                "*(sin métodos; verificado por `Ty::is_copy()`)*",
                "`Int8..64`, `UInt8..64`, `Size`, `USize`, `Float32`, `Float64`, `Bool`, `Char`, `Unit`, `StrView`, `Bytes`, `ffi.CStr`, `RawPtr`, `Handle[T]`, `Enum`, tipos refinados, `Option[T]` si `T: Copy`, tuplas de campos `Copy`",
                "Copia bit a bit trivial sin heap ni destructor: evita *moves* tras `take` y habilita buffers estáticos como `FixedRingBuf[T: Copy, const N: Size]`."
              ],
              [
                "`Drop`",
                "Compilador *(RAII)*",
                "`def drop!`",
                "`File`, `TempFile`, `TempDir`, `BufWriter[W]`, `TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`, `HttpServer`, `TlsStream`, `SqliteDb`, `PreparedStmt`, `Child`, `OwnedFd`, `Mmap`, `Mutex`, `RwLock`, `Condvar`, `Barrier`, `Semaphore`, `Locked[T]`, `OnceCell[T]`, `AtomicI64`, `AtomicBool`, `Channel[T]`, `CancelToken`",
                "Destructor determinista en orden LIFO al salir de cualquier ámbito léxico (incluyendo `return` temprano y `try`)."
              ],
              [
                "`Error`",
                "`std.prelude`",
                "`def message -> StrView` y `def code -> Int64`",
                "`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError` (en `std.error`)",
                "Jerarquía uniforme de errores tipados en `Result[T, E]` con mensaje zero-copy y código numérico de diagnóstico."
              ],
              [
                "`Iterator[T]`",
                "`std.col.iter`",
                "`def next! -> Option[T]`",
                "`RangeIter`, `ArrayIter[T]`, `DequeIter[T]`, `MapIter[K, V]`, `SetIter[T]`, `TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`",
                "Iteración *pull* paso a paso y composición de adaptadores perezosos sin asignaciones intermedias."
              ],
              [
                "`Enumerable[T]`",
                "`std.col.iter`",
                "`def each` *(con `yield`)* + **19 métodos por defecto** (`map`, `select`, `reduce`, `min_by`, etc.)",
                "`IntRange`, `RangeIter`, `ArrayIter[T]`, `Deque[T]`, `DequeIter[T]`, `Map[K, V]`, `MapIter[K, V]`, `Set[T]`, `SetIter[T]` y todos los adaptadores perezosos",
                "API funcional completa estilo Ruby sobre cualquier secuencia con bloques *inlined* 0-GC."
              ],
              [
                "`Reader`",
                "`std.io`",
                "`def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]`",
                "`File`, `Cursor`, `Stdin`, `BufReader[R]`, `TcpStream`, `UnixStream`, `TlsStream`, `OwnedFd`",
                "Lectura polimórfica de bytes: requerido por `BufReader[R: Reader]`, `io.read_all!`, `io.read_exact!`, `io.read_to_string!` e `io.copy!`."
              ],
              [
                "`Writer`",
                "`std.io`",
                "`def write!(data: Bytes) -> Result[Int64, IoError]` y `def flush! -> Result[Unit, IoError]`",
                "`File`, `Cursor`, `Stdout`, `Stderr`, `BufWriter[W]`, `TcpStream`, `UnixStream`, `TlsStream`, `OwnedFd`",
                "Escritura polimórfica de bytes: requerido por `BufWriter[W: Writer]` (con flush RAII en `Drop`), `io.write_all!` e `io.copy!`."
              ],
              [
                "`Seeker`",
                "`std.io`",
                "`def seek!(pos: SeekFrom) -> Result[Int64, IoError]` (`SeekFrom = Start | Current | End`)",
                "`File`, `Cursor`",
                "Posicionamiento aleatorio en flujos buscables (archivos y buffers en memoria)."
              ]
            ]
          },
          {
            type: "p",
            text: "La siguiente matriz detalla exactamente qué traits de `std.prelude` y del compilador implementa cada tipo primitivo y builtin:"
          },
          {
            type: "table",
            caption: "Matriz de traits por tipo primitivo y builtin (al importar `std.prelude`)",
            headers: ["Tipo", "`Copy`", "`Equatable`", "`Comparable`", "`Hashable`", "`Printable`", "`Default`", "`Clone`"],
            rows: [
              ["`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`", "Sí", "Sí", "Sí", "Sí", "Sí", "Sí (`0`)", "Sí"],
              ["`Bool`", "Sí", "Sí", "Sí (`false < true`)", "Sí", "Sí", "Sí (`false`)", "Sí"],
              ["`Float64`", "Sí", "Sí", "Sí", "No *(IEEE NaN)*", "Sí", "Sí (`0.0`)", "Sí"],
              ["`Int8`, `Int16`, `UInt16`, `Float32`, `Char`, `Size`, `USize`", "Sí", "Op. `==`/`!=` *", "Op. `<`/`>` *", "*(via `.to_i64`/`.to_u64`)*", "Interpolación `#{x}`", "—", "Copy trivial"],
              ["`String` *(owned)*", "No *(RAII)*", "Sí", "Sí *(lexicográfico)*", "Sí *(FNV-1a)*", "Sí", "Sí (`\"\"`)", "Sí *(deep copy)*"],
              ["`StrView` *(vista 2ª clase)*", "Sí", "Sí", "Sí *(lexicográfico)*", "Sí *(FNV-1a)*", "Sí", "No *(vista)*", "No *(vista)*"],
              ["`Bytes` *(vista 2ª clase)*", "Sí", "Sí", "—", "Sí *(FNV-1a)*", "—", "No *(vista)*", "No *(vista)*"],
              ["`Handle[T]`, `RawPtr`, `ffi.CStr`, `Unit`", "Sí", "Op. `==`/`!=`", "—", "—", "—", "—", "Copy trivial"],
              ["`Array[T]`, `FixedArray[T, N]`, `Pool[T]`", "No", "—", "—", "—", "—", "—", "—"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Por qué `Float64` no implementa `Hashable` ni `StrView`/`Bytes` implementan `Default`/`Clone`?",
            text: "Son decisiones deliberadas de corrección: en IEEE 754, `NaN != NaN` y `+0.0 == -0.0` tienen patrones de bits distintos, lo que rompería la invariante `a.equals?(b) ==> a.hash64 == b.hash64` en `Map`/`Set`. Por su parte, `StrView` y `Bytes` son vistas de segunda clase (no son dueños de memoria), por lo que no necesitan `Clone` ni pueden fabricar un buffer owned en `Default`. Para anchos como `Int8`, `Int16`, `UInt16` o `Char`, todos los operadores nativos (`==`, `<`, `<=`, `>`, `>=`) funcionan directamente y puedes escribir tu propio `impl` o convertir a `Int64`/`UInt64` si los usas como claves de `Map`."
          }
        ]
      },
      {
        id: "implementar-multiples-traits",
        title: "Implementando Múltiples Traits en Structs Propios (`Equatable`..`Drop`, `Error`, `std.io`)",
        blocks: [
          {
            type: "p",
            text: "En Demantoid, añadir soporte completo para colecciones genéricas (`Map`, `Set`, `algo.sort!`, `BinaryHeap`), valores por defecto, clonación explícita, formato e incluso limpieza RAII a tus propios tipos consiste en declarar bloques `impl Trait for MiTipo` claros y explícitos:"
          },
          {
            type: "code",
            lang: "dm",
            title: "punto_todos_los_traits.dm",
            code: "module PuntoTraitsDemo\nimport std.prelude\nimport std.col.map\nimport std.col.set\nimport std.col.algo\nimport std.col.deque\n\nstruct Punto\n  x: Int64\n  y: Int64\n  etiqueta: String\nend\n\nimpl Equatable for Punto\n  pub def equals?(other: Self) -> Bool\n    @x == other.x && @y == other.y\n  end\nend\n\nimpl Comparable for Punto\n  pub def compare(other: Self) -> Int64\n    if @x < other.x\n      -1\n    elsif @x > other.x\n      1\n    elsif @y < other.y\n      -1\n    elsif @y > other.y\n      1\n    else\n      0\n    end\n  end\nend\n\nimpl Hashable for Punto\n  pub def hash64 -> UInt64\n    # Invariante obligatoria: usa solo los mismos campos que `equals?` (`@x`, `@y`)\n    h1 = @x.hash64\n    h2 = @y.hash64\n    h1 ^ (h2 * 0x9e3779b97f4a7c15_u64)\n  end\nend\n\nimpl Printable for Punto\n  pub def to_s -> String\n    \"#{@etiqueta}(#{@x}, #{@y})\"\n  end\nend\n\nimpl Default for Punto\n  pub def default -> Self\n    Punto.new(x: 0, y: 0, etiqueta: \"origen\".to_string)\n  end\nend\n\nimpl Clone for Punto\n  pub def clone -> Self\n    Punto.new(x: @x, y: @y, etiqueta: @etiqueta.clone)\n  end\nend\n\nimpl Drop for Punto\n  def drop!\n    # Destructor RAII determinista al salir del alcance léxico\n  end\nend\n\ndef main\n  p1 = Punto.new(x: 3, y: 4, etiqueta: \"A\".to_string)\n  p2 = Punto.new(x: 1, y: 2, etiqueta: \"B\".to_string)\n  p0 = p1.default\n\n  # 1. `Map[K: Hashable + Equatable, V]` y `Set[T: Hashable + Equatable]`\n  sensores = Map[Punto, String].new\n  sensores.set!(p1.clone, \"sensor-norte\".to_string)\n  sensores.set!(p2.clone, \"sensor-sur\".to_string)\n\n  unicos = Set[Punto].new\n  unicos.add!(p1.clone)\n  unicos.add!(p2.clone)\n\n  # 2. `algo.sort![T: Comparable]` y `BinaryHeap[T: Comparable]`\n  lista = [p1.clone, p2.clone, p0.clone]\n  algo.sort!(mut lista)\n\n  heap = BinaryHeap[Punto].new\n  heap.push!(p1.clone)\n  heap.push!(p2.clone)\n\n  # 3. `Printable` con `to_s` y `print_printable`\n  puts \"Menor=#{lista[0].to_s}, unicos=#{unicos.size}, heap=#{heap.size}\"\nend"
          },
          {
            type: "p",
            text: "Exactamente el mismo principio aplica a los traits de I/O de `std.io` (`Reader`, `Writer`, `Seeker`) y al trait `Error` de `std.prelude`/`std.error`. Cualquier flujo —sea un `File` en disco, un `TcpStream`, un `TlsStream` cifrado o un `Cursor` en memoria— funciona sin cambios con `BufReader[R: Reader]`, `BufWriter[W: Writer]` e `io.copy![R: Reader, W: Writer]`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "io_traits_y_error.dm",
            code: "module IoTraitsDemo\nimport std.prelude\nimport std.io\nimport std.error\n\n# Error de dominio propio implementando `Error` + `Printable`\nstruct ProtocolError\n  codigo: Int64\n  detalle: String\nend\n\nimpl Error for ProtocolError\n  pub def message -> StrView = @detalle\n  pub def code -> Int64 = @codigo\nend\n\nimpl Printable for ProtocolError\n  pub def to_s -> String = \"ProtocolError(#{@codigo}): #{@detalle}\"\nend\n\ndef copiar_y_leer -> Result[String, IoError]\n  origen = Cursor.from_str(\"linea 1\\nlinea 2\\nlinea 3\\n\")\n  destino = Cursor.new\n\n  # Algoritmo genérico `io.copy![R: Reader, W: Writer]` (monomorfizado, 0 vtable)\n  _ = try io.copy!(mut origen, mut destino)\n\n  # Trait `Seeker`: rebobinar el cursor al byte 0\n  _ = try destino.seek!(SeekFrom::Start(0))\n\n  # Adaptador genérico `BufReader[Cursor]` (exige `R: Reader`)\n  lector = BufReader[Cursor].new(take destino)\n  primera = try lector.read_line!\n  Ok(primera ?? \"<vacío>\".to_string)\nend\n\ndef main\n  match copiar_y_leer\n  when Ok(linea) then puts \"Primera línea: #{linea}\"\n  when Err(err)  then puts \"Fallo [#{err.code}]: #{err.message} (#{err.to_s})\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Vaciado automático RAII en `BufWriter[W: Writer]`",
            text: "`BufWriter[W]` implementa tanto `Writer` como `impl[W: Writer] Drop for BufWriter[W]`: si sales de una función temprano por `return` o `try`, su destructor `drop!` escribe y vacía los bytes pendientes antes de liberar el buffer."
          }
        ]
      },
      {
        id: "genericos-monomorfizados",
        title: "Genéricos en Profundidad, Bounds Compuestos y `const` Generics",
        blocks: [
          {
            type: "p",
            text: "Funciones, structs, enums, traits y bloques `impl` aceptan parámetros de tipo entre corchetes (`[T]`, `[A, B]`). Al compilar a LLVM IR, Demantoid **monomorfiza** cada instanciación concreta bajo demanda: el código generado es idéntico a escribir una versión especializada a mano, con **cero indirección y cero boxing**, permitiendo inlining completo y vectorización."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Bounds simples y compuestos:** restringe un parámetro de tipo con uno o varios traits separados por `+`, como `[T: Comparable]` o `[K: Hashable + Equatable + Printable]`.",
              "**Inferencia e instanciación explícita:** normalmente los tipos se infieren a partir de los argumentos (`clamp_val(10, 0, 5)`), pero cuando deseas fijar el tipo explícitamente (o el tipo solo aparece en el retorno) usa la sintaxis `identidad[Int64](42)` o `m.id[UInt8](x)`.",
              "**Bloques `impl[...]` genéricos:** los parámetros y sus bounds se declaran tras `impl`, por ejemplo `impl[K: Hashable + Equatable, V] Cache[K, V]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "genericos_profundo.dm",
            code: "import std.prelude\nimport std.col.map\n\n# 1. Función genérica sin bounds (inferida o instanciada explícitamente)\ndef identidad[T](x: T) -> T = x\n\n# 2. Función genérica con bound `Comparable`\ndef clamp_val[T: Comparable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    lo\n  elsif val.compare(hi) > 0\n    hi\n  else\n    val\n  end\nend\n\n# 3. Intercambio genérico in-place respetando exclusividad MVS `mut`\ndef swap![T](mut a: T, mut b: T)\n  a, b = b, a\nend\n\n# 4. Struct genérico con bounds compuestos y bloque `impl[...]`\nstruct Pair[A, B]\n  first: A\n  second: B\nend\n\nimpl[A, B] Pair[A, B]\n  pub def of(take a: A, take b: B) -> Pair[A, B]\n    Pair[A, B].new(first: take a, second: take b)\n  end\nend\n\nstruct Cache[K: Hashable + Equatable, V]\n  datos: Map[K, V]\n  max_items: Int64\nend\n\nimpl[K: Hashable + Equatable, V] Cache[K, V]\n  pub def with_limit(limit: Int64) -> Cache[K, V]\n    Cache[K, V].new(datos: Map[K, V].with_capacity(limit), max_items: limit)\n  end\n\n  pub def put!(k: K, v: V) -> Bool\n    return false if @datos.size >= @max_items && !@datos.has?(k)\n    @datos.set!(k, v)\n    true\n  end\nend\n\ndef demo_genericos\n  # Instanciación explícita con `[Tipo]`\n  n = identidad[Int64](42)\n  b = identidad[UInt8](7_u8)\n  c = clamp_val(150, 0, 100)\n\n  x = 10\n  y = 20\n  swap!(mut x, mut y)  # x == 20, y == 10\n\n  par = Pair[String, Int64].of(take \"puerto\".to_string, take 8080)\n  cache = Cache[String, Int64].with_limit(64)\n  _ = cache.put!(par.first.clone, par.second)\n  puts \"n=#{n} b=#{b} c=#{c} x=#{x} y=#{y}\"\nend"
          },
          {
            type: "p",
            text: "Además de tipos, Demantoid soporta **`const` generics** (`const N: Size`) para parametrizar tamaños directamente en el tipo, realizar aritmética constante en tipos (`FixedArray[UInt8, BLOCK_SIZE * CAPACITY]`) y combinar esos parámetros con cláusulas `invariant` verificadas por `dm verify` (ver [Cap. 6](#guide/verificacion-formal)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "const_generics_ringbuf.dm",
            code: "# Buffer circular estático en stack/BSS: 0 heap, `T: Copy` + `const N: Size`\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  # El verificador formal usa `N` como constante simbólica en cada método\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\n# Aritmética sobre `const` generics en el propio layout de memoria\nstruct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  storage: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE > 0 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`const` generics + `invariant` = cero bounds-checks en bare-metal",
            text: "En `examples/04_baremetal_uart_ringbuf.dm`, `FixedRingBuf[UInt8, 256]` demuestra 16/16 teoremas formalmente (`@head < N`, `tail < N`, `@len <= N`), permitiendo que LLVM elimine las comprobaciones de límites en el acceso `@data[tail]` con cero heap (`no_alloc`)."
          }
        ]
      },
      {
        id: "errores-traits-genericos",
        title: "¿Qué Pasa Si Falta un Trait Bound, un Método o Hay Conflicto de Tipos?",
        blocks: [
          {
            type: "p",
            text: "Todas las restricciones genéricas y obligaciones de traits se comprueban estáticamente en `dm check` **antes** de generar LLVM IR. Si pasas argumentos incompatibles para el mismo parámetro `T`, si un struct no implementa el trait exigido (`Comparable`, `Hashable`, `Equatable`) o si olvidas definir un método obligatorio de un trait, el compilador señala la línea y columna exactas:"
          },
          {
            type: "compare",
            leftTitle: "errores_genericos_traits.dm (inválido)",
            leftLang: "dm",
            leftCode: "import std.prelude\n\nstruct SinTraits\n  x: Int64\nend\n\n# 1) Falta implementar método obligatorio `compare`\nimpl Comparable for SinTraits\nend\n\ndef mismo[T](a: T, b: T) -> T = a\n\ndef insertar[K: Hashable + Equatable](k: K) -> UInt64\n  k.hash64\nend\n\ndef main\n  s = SinTraits.new(x: 7)\n  # 2) Conflicto de tipos para el mismo parámetro `T`\n  _ = mismo(1, \"hola\")\n  # 3) `SinTraits` no implementa `Hashable` ni `Equatable`\n  _ = insertar(s)\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check errores_genericos_traits.dm\nerror: `impl Comparable for SinTraits` is missing required method `compare`\n  --> errores_genericos_traits.dm:8:1\n   |\n  8| impl Comparable for SinTraits\n   | ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nerror: type mismatch for generic parameter `T` in call to `mismo`: inferred `Int64` and `String`\n  --> errores_genericos_traits.dm:20:16\n   |\n 20|   _ = mismo(1, \"hola\")\n   |                ^^^^^^\nerror: type mismatch for argument `b` in call to `mismo`: expected `Int64`, found `String`\n  --> errores_genericos_traits.dm:20:16\n   |\n 20|   _ = mismo(1, \"hola\")\n   |                ^^^^^^\nerror: type `SinTraits` does not satisfy trait bound `Hashable` for generic parameter `K` in call to `insertar`\n  --> errores_genericos_traits.dm:22:7\n   |\n 22|   _ = insertar(s)\n   |       ^^^^^^^^^^^\nerror: type `SinTraits` does not satisfy trait bound `Equatable` for generic parameter `K` in call to `insertar`\n  --> errores_genericos_traits.dm:22:7\n   |\n 22|   _ = insertar(s)\n   |       ^^^^^^^^^^^"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Contrato semántico entre `Equatable`, `Hashable` y `Comparable`",
            text: "El compilador exige que existan las implementaciones de los traits, pero tú eres responsable de la consistencia matemática: si `a.equals?(b)` es `true`, entonces `a.hash64 == b.hash64` **debe** cumplirse (si usas campos distintos en `hash64` y `equals?`, `Map`/`Set` perderán claves). Asimismo, `compare` debe ser antisimétrico y transitivo para `algo.sort!` y `BinaryHeap`."
          }
        ]
      },
      {
        id: "iterator-y-enumerable",
        title: "`Iterator[T]` y `Enumerable[T]`: `yield` Inlined Zero-GC y Adaptadores Perezosos",
        blocks: [
          {
            type: "p",
            text: "Inspirado directamente en Ruby pero diseñado para compilación nativa sin GC, `std.col.iter` separa la iteración en dos traits complementarios: **`Iterator[T]`** (modelo *pull* mediante `def next! -> Option[T]`) y **`Enumerable[T]`** (modelo *push* mediante `def each` con `yield`). El compilador expande `yield` **inline en tiempo de compilación**: no existen closures en el heap, puedes mutar variables locales externas y `break`, `next`, `return` y `try` dentro del bloque funcionan respetando `defer` y `Drop`."
          },
          {
            type: "p",
            text: "Con solo implementar `def each`, tu tipo hereda automáticamente los **19 métodos por defecto** de `Enumerable[T]`:"
          },
          {
            type: "table",
            caption: "Los 19 métodos por defecto de `Enumerable[T]` en `std/col/iter.dm`",
            headers: ["Método", "Firma exacta", "Qué hace"],
            rows: [
              ["`each_with_index`", "`def each_with_index` (`yield(x, i)`)", "Itera entregando cada elemento junto con su índice `Int64` base 0."],
              ["`to_a`", "`def to_a -> Array[T]`", "Materializa toda la secuencia en un `Array[T]`."],
              ["`first`", "`def first -> Option[T]`", "Devuelve `Some(x)` del primer elemento (cortocircuita en el paso 1) o `None`."],
              ["`map[U]`", "`def map[U] -> Array[U]`", "Transforma cada elemento con `yield(x)` en un nuevo `Array[U]`."],
              ["`select`", "`def select -> Array[T]`", "Filtra conservando los elementos donde `yield(x)` es `true`."],
              ["`reject`", "`def reject -> Array[T]`", "Inverso de `select`: descarta los elementos donde `yield(x)` es `true`."],
              ["`reduce[A]`", "`def reduce[A](init: A) -> A`", "Pliega la secuencia acumulando `acc = yield(acc, x)` desde `init`."],
              ["`inject[A]`", "`def inject[A](init: A) -> A`", "Alias idiomático estilo Ruby de `reduce[A](init)`."],
              ["`find`", "`def find -> Option[T]`", "Devuelve el primer elemento cuyo `yield(x)` es `true`, con salida temprana."],
              ["`any?`", "`def any? -> Bool`", "Devuelve `true` en cuanto algún elemento cumple `yield(x)` (cortocircuito)."],
              ["`all?`", "`def all? -> Bool`", "Devuelve `true` solo si todos los elementos cumplen `yield(x)`."],
              ["`none?`", "`def none? -> Bool`", "Devuelve `true` si ningún elemento cumple `yield(x)`."],
              ["`count`", "`def count -> Int64`", "Cuenta el número total de elementos recorridos."],
              ["`count_if`", "`def count_if -> Int64`", "Cuenta cuántos elementos cumplen el predicado `yield(x)`."],
              ["`take`", "`def take(n: Int64) -> Array[T]`", "Recoge como máximo los primeros `n` elementos (corta con `break`)."],
              ["`drop`", "`def drop(n: Int64) -> Array[T]`", "Omite los primeros `n` elementos y devuelve el resto."],
              ["`flat_map[U]`", "`def flat_map[U] -> Array[U]`", "Aplica `yield(x)` (secuencia) y aplana todos los resultados en `Array[U]`."],
              ["`min_by[K: Comparable]`", "`def min_by[K: Comparable] -> Option[T]`", "Devuelve el elemento con menor clave `k = yield(x)` según `Comparable`."],
              ["`max_by[K: Comparable]`", "`def max_by[K: Comparable] -> Option[T]`", "Devuelve el elemento con mayor clave `k = yield(x)` según `Comparable`."]
            ]
          },
          {
            type: "p",
            text: "Cuando quieres encadenar pasos **sin crear `Array` intermedios**, `std.col.iter` incluye adaptadores perezosos (*lazy*, 0 alocaciones en heap) que a su vez implementan tanto `Iterator` como `Enumerable`:"
          },
          {
            type: "table",
            caption: "Iteradores base y adaptadores perezosos zero-alloc en `std.col.iter`",
            headers: ["Tipo", "Constructor / Método", "Descripción"],
            rows: [
              ["`RangeIter`", "`iter.range_iter(a, b)` / `range_iter_step(a, b, s)`", "Rango entero semiabierto `[a, b)` con paso positivo o negativo."],
              ["`ArrayIter[T]`", "`iter.array_iter(arr)`", "Iterador con `next!`, `peek`, `remaining`, `reset!`."],
              ["`TakeIter[I, T]`", "`it.take_iter(n)` / `iter.take_iter(it, n)`", "Emite como máximo `n` elementos sin copiar el resto."],
              ["`DropIter[I, T]`", "`it.drop_iter(n)` / `iter.drop_iter(it, n)`", "Salta los primeros `n` elementos perezosamente."],
              ["`StepByIter[I, T]`", "`it.step_by(s)` / `iter.step_by_iter(it, s)`", "Toma 1 de cada `s` elementos."],
              ["`ZipIter[A, B, IA, IB]`", "`iter.zip_iter(ia, ib)`", "Empareja dos iteradores en tuplas `(A, B)` hasta que uno se agote."],
              ["`EnumerateIter[I, T]`", "`it.enumerate` / `iter.enumerate_iter(it)`", "Emite pares `(índice, valor)` de tipo `(Int64, T)`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "fibonacci_enumerable.dm",
            code: "module CustomIterDemo\nimport std.prelude\nimport std.col.iter\n\nstruct FibonacciIter\n  a: Int64\n  b: Int64\n  restantes: Int64\nend\n\nimpl FibonacciIter\n  pub def take_n(n: Int64) -> FibonacciIter\n    FibonacciIter.new(a: 0, b: 1, restantes: n)\n  end\n\n  pub def next! -> Option[Int64]\n    return None if @restantes <= 0\n    val = @a\n    nxt = @a + @b\n    @a = @b\n    @b = nxt\n    @restantes -= 1\n    Some(val)\n  end\nend\n\nimpl Iterator[Int64] for FibonacciIter\nend\n\nimpl Enumerable[Int64] for FibonacciIter\n  pub def each\n    while true\n      if v = next!\n        yield v\n      else\n        break\n      end\n    end\n  end\nend\n\ndef main\n  # 1. Nuestro iterador hereda los 19 métodos de `Enumerable[Int64]`\n  pares = FibonacciIter.take_n(12).select { |x| x % 2 == 0 }\n  suma  = FibonacciIter.take_n(10).reduce(0) { |acc, x| acc + x }\n  mayor = FibonacciIter.take_n(8).max_by { |x| x }\n\n  # 2. Encadenamiento lazy zero-alloc con adaptadores de `std.col.iter`\n  r = iter.range_iter(1, 100)\n  muestra = r.drop_iter(10).step_by(3).take_iter(5)\n  cuadrados = muestra.map { it * it }\n\n  puts \"pares=#{pares.size} suma=#{suma} mayor=#{mayor ?? 0} cuadrados=#{cuadrados.size}\"\nend"
          }
        ]
      },
      {
        id: "composicion-sin-herencia",
        title: "Composición Pura (Cero Herencia) y Despacho Dinámico (`via`, `delegate`, `any`)",
        blocks: [
          {
            type: "p",
            text: "Demantoid **prohíbe la herencia de clases** para evitar jerarquías frágiles, el problema del diamante y el coste oculto de tablas virtuales en todas las llamadas. En su lugar, ofrece cuatro mecanismos ortogonales de composición —tres con **costo cero** y uno dinámico explícito (`any Trait`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "composicion_y_dispatch.dm",
            code: "trait Drawable\n  def draw(mut canvas: Canvas)\n  # Un método que retorna `Self` es solo-estático, pero NO bloquea usar `any Drawable` para `draw`!\n  def clone_self -> Self\nend\n\ntrait Clickable\n  def hit_test?(x: Int32, y: Int32) -> Bool\n  def on_click!\nend\n\n# Alias de trait compuesto\ntrait InteractiveWidget = Drawable + Clickable\n\ntrait Timestamped\n  def created_at -> Timestamp\n  def touch!\nend\n\nstruct AuditInfo\n  created_at: Timestamp\n  updated_at: Timestamp\nend\n\nimpl Timestamped for AuditInfo\n  def created_at -> Timestamp = @created_at\n  def touch! = (@updated_at = Clock.now)\nend\n\nstruct Button\n  label: String\n  x: Int32\n  y: Int32\n  audit: AuditInfo\n  logger: Logger\nend\n\n# 1. Delega un trait entero a un campo interno en 1 línea (sin herencia)\nimpl Timestamped for Button via @audit\n\nimpl Button\n  # 2. Delega métodos concretos al campo `@logger`\n  delegate :info, :warn to: @logger\nend\n\n# 3. Suma cerrada sin vtable ni heap: el compilador genera el `match` estático\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants\n\n# 4. Polimorfismo estático por defecto (monomorfizado)\ndef render_one(item: Drawable, mut canvas: Canvas)\n  item.draw(mut canvas)\nend\n\n# 5. Polimorfismo dinámico explícito (`any Trait`) para colecciones abiertas heterogéneas\ndef build_plugins(btn: Button, lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend"
          },
          {
            type: "table",
            caption: "Guía de decisión: ¿qué forma de polimorfismo elegir?",
            headers: ["Mecanismo", "Coste runtime", "Ventaja principal", "Cuándo elegirlo"],
            rows: [
              ["`def f[T: Trait](x: T)` / `x: Trait`", "**0** (monomorfizado + inline)", "Máxima velocidad y optimización LLVM.", "Caso por defecto en el 90% del código."],
              ["`impl Trait for S via @campo`", "**0** (reenvío estático)", "Reutiliza estado e implementación sin herencia.", "Componer auditoría, métricas, lectores/escritores."],
              ["`delegate :m1, :m2 to: @campo`", "**0** (reenvío estático)", "Expone métodos puntuales de un componente interno.", "Fachadas, wrappers de logging o configuración."],
              ["`enum E = A | B` + `impl T for E via variants`", "**0 heap, 0 vtable**", "Tamaño conocido en stack, `match` exhaustivo, optimizable.", "Conjunto cerrado de variantes (AST, nodos UI, paquetes)."],
              ["`any Trait` / `Array[any Trait]`", "Despacho dinámico", "Colecciones abiertas e independientes de compilación.", "Plugins externos o registros extensibles en runtime."]
            ]
          }
        ]
      },
      {
        id: "extend-lexico",
        title: "Extensiones Léxicas con `extend` y `using` (Unidades Expresivas a Costo Cero)",
        blocks: [
          {
            type: "p",
            text: "A diferencia del *monkey-patching* global de Ruby (que contamina todo el programa y genera colisiones impredecibles), `extend Tipo` en Demantoid es **100% estático y léxico**: los métodos extendidos solo existen en el módulo que los define o donde se activan explícitamente mediante `import` o `using`. La librería estándar lo utiliza para expresar duraciones y tamaños de memoria de forma cristalina:"
          },
          {
            type: "table",
            caption: "Extensiones léxicas incluidas en la librería estándar",
            headers: ["Módulo", "Tipo extendido", "Métodos disponibles", "Tipo de retorno", "`no_alloc`"],
            rows: [
              [
                "`std.os.time`",
                "`Int64`",
                "`.ns`, `.us`, `.ms`, `.sec`, `.seconds`, `.min`, `.minutes`, `.hour`, `.hours`, `.day`, `.days`",
                "`Duration`",
                "No *(usa reloj/formato)*"
              ],
              [
                "`std.core.mem`",
                "`Int64` y `UInt64`",
                "`.kb`, `.mb`, `.gb`",
                "`Int64` / `UInt64` *(bytes)*",
                "**Sí (100% `no_alloc`)**"
              ]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "extend_propio.dm",
            code: "module ExtendDemo\nimport std.os.time\nimport std.core.mem\n\n# Define tus propias extensiones seguras y aisladas en un módulo\nmodule UnidadesExtra\n  extend Int64\n    pub def porciento_de(total: Int64) -> Int64 = (total * self) / 100\n    pub def clamped(lo: Int64, hi: Int64) -> Int64\n      if self < lo then lo elsif self > hi then hi else self end\n    end\n  end\n\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\n# Activa las extensiones únicamente en este ámbito léxico\nusing UnidadesExtra\n\ndef main\n  # De `std.os.time` (`extend Int64 -> Duration`)\n  latencia = 500.ns\n  jitter   = 25.us\n  backoff  = 250.ms\n  timeout  = 5.seconds\n  ventana  = 10.minutes\n  sesion   = 2.hours\n  reten    = 7.days\n\n  # De `std.core.mem` (100% `no_alloc`)\n  stack_buf = 64.kb\n  max_body  = 16.mb\n  quota     = 2_u64.gb\n\n  # Extensiones propias de `UnidadesExtra`\n  iva   = 21.porciento_de(1_000)   # => 210\n  nivel = 150.clamped(0, 100)      # => 100\n  vacio = (\"   \").blank?           # => true\n\n  puts \"timeout=#{timeout.humanize} (#{latencia.as_ns}ns/#{jitter.as_us}us/#{backoff.as_ms}ms)\"\n  puts \"ventana=#{ventana.as_secs}s sesion=#{sesion.as_secs}s reten=#{reten.as_secs}s\"\n  puts \"mem=#{stack_buf}/#{max_body}/#{quota} iva=#{iva} nivel=#{nivel} vacio=#{vacio}\"\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué par de traits debe implementar una clave `K` para usarse en `Map[K, V]`, `Set[K]` o `LruCache[K, V]`, y por qué `Float64` no puede ser clave?",
        options: [
          "`Comparable + Printable`; `Float64` no implementa `Printable`",
          "`Hashable + Equatable`; `Float64` omite `Hashable` a propósito por la semántica IEEE 754 de `NaN` y `-0.0`",
          "`Copy + Default`; `Float64` no es `Copy`",
          "`Clone + Drop`; `Float64` no tiene destructor"
        ],
        answerIndex: 1,
        explanation:
          "`Map`, `Set` y `LruCache` exigen `K: Hashable + Equatable` (`hash64 -> UInt64` y `equals?(other: Self) -> Bool`). `Float64` omite `Hashable` porque `NaN != NaN` rompería la invariante fundamental de las tablas hash."
      },
      {
        question: "¿Cuál es el único método que debes implementar en `impl Enumerable[T]` para heredar los 19 métodos por defecto (`map`, `select`, `reduce`, `min_by`, etc.) sin asignaciones de closures en el heap?",
        options: [
          "`def next! -> Option[T]`",
          "`def each` emitiendo elementos con `yield` (inlined por el compilador)",
          "`def to_a -> Array[T]`",
          "`def clone -> Self`"
        ],
        answerIndex: 1,
        explanation:
          "`Enumerable[T]` construye sus 19 métodos por defecto sobre `def each` usando `yield`, que el compilador expande inline sin asignar closures en el heap."
      },
      {
        question: "Si tienes un conjunto CERRADO de tipos de nodos (`enum UiElement = Button | Label`) y quieres polimorfismo sin vtable ni heap, ¿qué sintaxis debes usar?",
        options: [
          "`Array[any Drawable]`",
          "`class UiElement < Drawable`",
          "`impl Drawable for UiElement via variants`",
          "`extend Drawable`"
        ],
        answerIndex: 2,
        explanation:
          "`impl Drawable for UiElement via variants` genera un despacho estático exhaustivo sobre las variantes del `enum` con 0 heap y 0 vtable. Reserva `any Trait` para colecciones abiertas o plugins."
      },
      {
        question: "¿Cuál de estas afirmaciones sobre `extend` en Demantoid es correcta?",
        options: [
          "Modifica globalmente el tipo en toda la aplicación como el monkey-patching de Ruby",
          "Solo se puede usar sobre structs propios, nunca sobre `Int64` o `StrView`",
          "Es 100% estático y léxico (requiere `import` o `using`), y `std.core.mem` provee `.kb`/`.mb`/`.gb` compatibles con `no_alloc`",
          "Crea una tabla virtual en runtime para cada llamada a `.seconds` o `.kb`"
        ],
        answerIndex: 2,
        explanation:
          "`extend` añade métodos resueltos estáticamente a costo cero únicamente dentro del ámbito que importa el módulo o ejecuta `using`. Tanto `std.os.time` (`.ms`, `.seconds`, `.hours`) como `std.core.mem` (`.kb`, `.mb`, `.gb` en `no_alloc`) usan este mecanismo."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 5: SEGURIDAD DE MEMORIA EN 5 CAPAS (MVS + RAII + CONCURRENCIA + NO_ALLOC)
  // ===========================================================================
  {
    slug: "memoria-mvs-no-alloc",
    part: "tipos-memoria",
    number: 5,
    title: "Seguridad de Memoria en 5 Capas: MVS, RAII, Vistas, Regiones, Pools, Concurrencia y no_alloc",
    shortTitle: "Memoria MVS y no_alloc",
    level: "Intermedio",
    readMinutes: 20,
    summary:
      "Cómo Demantoid garantiza seguridad total de memoria y ausencia de data races sin Garbage Collector y sin anotaciones de lifetime `<'a>`: las 5 capas de Mutable Value Semantics (propiedad/RAII, vistas de 2ª clase, regiones léxicas, pools generacionales y concurrencia estructurada), más modo bare-metal `no_alloc` y las 6 arquitecturas soportadas.",
    badges: ["MVS 5 Capas", "RAII Drop", "Vistas 2ª Clase", "task_scope", "no_alloc"],
    sections: [
      {
        id: "por-que-mvs",
        title: "Por Qué Demantoid Evita Tanto el GC como los Lifetimes `<'a>`",
        blocks: [
          {
            type: "p",
            text: "Históricamente, los lenguajes de sistemas obligaban a elegir entre tres compromisos incómodos: gestión manual propensa a *use-after-free* (C/C++), un Garbage Collector con pausas y sobrecarga de RAM (Go/Java/Ruby), o un sistema de préstamos con anotaciones de lifetime `<'a>` que se propagan por structs, traits y firmas genéricas (Rust). Demantoid adopta una cuarta vía probada en teoría de tipos moderna: ***Mutable Value Semantics* (MVS) en 5 capas**."
          },
          {
            type: "p",
            text: "La idea central es radicalmente simple: **los valores persistentes (`struct`, `Array`, `Map`, `Pool`) siempre son dueños de sus datos**, **las mutaciones son exclusivas (`mut`) sin aliasing** y **las vistas prestadas (`StrView`, `Bytes`, `view struct`) son de segunda clase** (nunca pueden guardarse dentro de un `struct` persistente ni escapar del alcance donde vive su fuente). Con esas tres reglas locales desaparece por completo la necesidad de escribir `<'a>` y, al mismo tiempo, cada recurso se libera de forma determinista al salir de su bloque."
          },
          {
            type: "table",
            caption: "Arquitectura de seguridad de memoria en 5 capas + `no_alloc`",
            headers: ["Capa", "Primitivas", "Qué problema resuelve", "Coste runtime", "Qué elimina"],
            rows: [
              [
                "**Capa 1 · Propiedad + RAII**",
                "`x: T`, `mut x: T`, `take x: T`, `uses(@f)`, `impl Drop`, `defer`",
                "Ciclo de vida determinista de memoria, archivos, sockets y locks.",
                "**0** *(destrucción LIFO directa)*",
                "Fugas, *double-free*, *use-after-move* y aliasing mutable."
              ],
              [
                "**Capa 2 · Vistas de 2ª Clase**",
                "`StrView`, `Bytes`, `view struct`, `view def`",
                "Parseo y slicing *zero-copy* sobre buffers y textos sin clonar.",
                "**0** *(16B/8B en registros)*",
                "*Dangling pointers* y anotaciones `<'a>` en structs/firmas."
              ],
              [
                "**Capa 3 · Regiones Léxicas**",
                "`region do |arena| ... end`",
                "Alocaciones temporales de una fase (request HTTP, render, AST).",
                "Bump O(1) + liberación O(1)",
                "Fragmentación del heap y miles de `free()` individuales."
              ],
              [
                "**Capa 4 · Pools Generacionales**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*",
                "Grafos cíclicos, árboles con puntero al padre y escenas UI.",
                "Contiguo en caché + chequeo de generación",
                "`Rc<RefCell<T>>`, ciclos de referencias y fallos ABA."
              ],
              [
                "**Capa 5 · Concurrencia Estructurada**",
                "`task_scope`, `Channel[T]`, `Mutex`, `Locked[T]`, `OnceCell[T]`, `AtomicI64`, `PollSet`",
                "Paralelismo real en hilos OS (`pthreads`) y reactores de eventos.",
                "Hilos OS nativos + atómicos C11",
                "Hilos huérfanos y *data races* sobre variables locales."
              ],
              [
                "**Modo Bare-Metal**",
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*`",
                "Kernels, drivers MMIO, firmware embebido, IRQs y Wasm32.",
                "**0 heap** *(100% stack/estático)*",
                "Cualquier llamada oculta a `malloc`/`free` en compilación."
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Efecto multiplicador sobre verificación formal y LLVM 23",
            text: "Porque MVS garantiza en compilación que dos parámetros `mut` nunca apuntan a la misma memoria, el verificador formal ([Cap. 6](#guide/verificacion-formal)) traduce mutaciones a lógica funcional pura sin *separation logic*, y el compilador ([Cap. 7](#guide/optimizacion-llvm)) emite `noalias`, `readonly` y `nonnull dereferenceable` directo a LLVM 23 para desbloquear vectorización SIMD automática."
          }
        ]
      },
      {
        id: "capa1-propiedad-raii",
        title: "Capa 1: Propiedad por Valor, Exclusividad `mut`, `take`, `uses` y RAII",
        blocks: [
          {
            type: "p",
            text: "Cada valor no-`Copy` (`String`, `Array[T]`, `Map[K, V]`, `Pool[T]`, `File` o tu propio `struct`) tiene exactamente un dueño. Cuando lo pasas a una función o método, el modo de parámetro deja explícita la intención en la firma y en el sitio de llamada:"
          },
          {
            type: "table",
            caption: "Los 4 modos de paso de parámetros en MVS",
            headers: ["Modo", "Sintaxis", "Semántica", "Garantía del compilador (`dm check`)"],
            rows: [
              ["**Préstamo inmutable** *(defecto)*", "`def leer(x: T)`", "Acceso solo lectura durante la llamada; **0 copias, 0 moves**.", "No puedes mutar `x` ni transferirlo con `take`."],
              ["**Préstamo mutable exclusivo**", "`def editar!(mut x: T)`", "Modifica `x` *in-place*; exige escribir `mut` también al llamar.", "**Regla 3 MVS:** prohíbe pasar `mut a` dos veces o mezclar `mut a` con otra referencia a `a`."],
              ["**Transferencia de propiedad**", "`def consumir(take x: T)`", "Transfiere el dueño al llamado; exige `take` explícito al llamar.", "Impide usar `x` después en el llamador (*0 use-after-move*) y garantiza 1 solo `drop!`."],
              ["**Préstamo parcial de campos**", "`def aplicar(uses(@cfg, mut @out))`", "Declara qué campos del receptor lee o muta un método.", "Permite llamar al método mientras iteras mutablemente otro campo disjunto (`@nodes.each_mut`)."]
            ]
          },
          {
            type: "p",
            text: "Al cerrarse cualquier bloque (`if`, `while`, función), todos los recursos owned —tanto builtins (`String`, `Array`, `Pool`) como structs con `impl Drop`— ejecutan su destructor en **orden inverso de declaración (LIFO)**. Si necesitas una acción puntual de limpieza sin crear un tipo envoltorio, usa `defer { ... }`: también corre en orden LIFO incluso ante un `return` temprano o una propagación `try`."
          },
          {
            type: "code",
            lang: "dm",
            title: "capa1_raii_mvs_uses.dm",
            code: "struct Recurso\n  id: Int64\n  nombre: String\nend\n\nimpl Drop for Recurso\n  def drop!\n    puts \"  [drop!] liberando ##{@id} (#{@nombre})\"\n  end\nend\n\ndef consumir(take r: Recurso) -> Int64\n  puts \"  [consume] dueño exclusivo de ##{r.id}\"\n  r.id\n  # `r.drop!` se ejecuta aquí exactamente una vez (cero double-drop)\nend\n\n# Préstamo parcial de campos (`uses(@escala)`): evita conflictos al iterar otro campo\nstruct Escena\n  escala: Float64\n  valores: Array[Float64]\nend\n\nimpl Escena\n  pub def escalar_uno(uses(@escala), mut v: Float64)\n    v = v * @escala\n  end\n\n  pub def escalar_todos!\n    i = 0\n    while i < @valores.size.to_i64\n      val = @valores[i]\n      escalar_uno(mut val) # disjunto de `@escala`\n      @valores[i] = val\n      i += 1\n    end\n  end\nend\n\ndef demo_capa1\n  r1 = Recurso.new(id: 1, nombre: \"externo\".to_string)\n  r2 = Recurso.new(id: 2, nombre: \"movido\".to_string)\n  defer { puts \"  [defer] limpieza final LIFO\" }\n\n  if true\n    _a = Recurso.new(id: 3, nombre: \"interno_a\".to_string)\n    _b = Recurso.new(id: 4, nombre: \"interno_b\".to_string)\n    # Al salir del `if`: primero `drop!` #4, luego `drop!` #3\n  end\n\n  _ = consumir(take r2) # #2 ya fue destruido dentro de `consumir`\n  puts \"r1 sigue vivo: ##{r1.id}\"\n  # Al salir de `demo_capa1`: corre `defer` y luego `drop!` de `r1`\nend"
          },
          {
            type: "p",
            text: "**¿Qué ocurre si violas la exclusividad `mut`, usas un valor tras `take` o intentas mutar un campo declarado solo-lectura en `uses(...)`?** `dm check` lo rechaza de inmediato:"
          },
          {
            type: "compare",
            leftTitle: "mvs_errores_capa1.dm (inválido)",
            leftLang: "dm",
            leftCode: "struct Caja\n  nombre: String\n  saldo: Int64\nend\n\nimpl Caja\n  # 1) `@saldo` declarado solo lectura en `uses(@saldo)`\n  def inspeccionar(uses(@saldo))\n    @saldo = 99\n  end\nend\n\ndef transferir!(mut a: Caja, mut b: Caja)\n  a.saldo -= 10\n  b.saldo += 10\nend\n\ndef consumir(take c: Caja) -> Int64 = c.saldo\n\ndef main\n  c1 = Caja.new(nombre: \"A\", saldo: 100)\n  # 2) Regla 3 MVS: aliasing mutable sobre `c1`\n  transferir!(mut c1, mut c1)\n  # 3) Uso después de transferir con `take`\n  _ = consumir(take c1)\n  puts c1.nombre\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check mvs_errores_capa1.dm\nerror: cannot mutate `@saldo`: declared read-only in `uses(...)`; use `uses(mut @saldo)`\n  --> mvs_errores_capa1.dm:9:5\n   |\n  9|     @saldo = 99\n   |     ^^^^^^\nerror: cannot pass `mut c1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> mvs_errores_capa1.dm:23:23\n   |\n 23|   transferir!(mut c1, mut c1)\n   |                       ^^^^^^\nerror: use of moved value `c1` (ownership was already transferred via `take`)\n  --> mvs_errores_capa1.dm:25:8\n   |\n 25|   puts c1.nombre\n   |        ^^"
          }
        ]
      },
      {
        id: "capa2-vistas-segunda-clase",
        title: "Capa 2: Vistas de Segunda Clase (`StrView`, `Bytes`, `view struct`, `view def`) y ABI de Texto",
        blocks: [
          {
            type: "p",
            text: "Demantoid usa **2 tipos principales de cadena**: **`String`** dueño (mutable bajo `mut` mediante COW + SSO inline) y **`StrView`** prestado de segunda clase (junto a **`Bytes`** y **`ffi.CStr`** exclusivo para FFI). Entender su layout ABI explica cómo el lenguaje logra ergonomía de alto nivel y rendimiento *zero-copy* incluso para C FFI:"
          },
          {
            type: "table",
            caption: "Layout ABI exacto de los tipos de texto y vistas de bytes",
            headers: ["Tipo", "Tamaño (64-bit / 32-bit)", "Propiedad / `Copy`", "Detalles internos y optimizaciones"],
            rows: [
              [
                "`String`",
                "**24 B / 12 B**",
                "Dueño exclusivo (RAII `Drop`, mutable con `mut`)",
                "4 estados etiquetados: **SSO inline** hasta **23 B** (64-bit) / **11 B** (32-bit) con 0 `malloc` (incluso para interpolaciones `<= 23B`); `.rodata` Static; ARC Heap (`.clone` O(1)); Region; mutadores COW+SSO (`String.new`, `String.with_capacity`, `<<`, `push!`, `push_str!`, `push_byte!`, `push_char!`, `clear!`, `reserve!`, `truncate!`); terminador `\\0` gratuito (`String.as_cstr -> ffi.CStr`); coacciona automáticamente a `StrView`."
              ],
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "Vista 2ª clase (`Copy`)",
                "Slice UTF-8 inmutable con 0 asignaciones; `.byte_len`/`.len`/`.size -> Int64`; `s[i] -> UInt8`; `s[a...b]`/`.slice_bytes(a, b) -> StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char -> Option[Int64]`; los métodos `extend StrView` se despachan también en `String`; búsqueda heterogénea en `Map[String, V]`."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "Vista 2ª clase (`Copy`)",
                "Slice inmutable de bytes crudos (`UInt8`); ideal para parsers de red, criptografía y protocolos binarios `no_alloc`."
              ],
              [
                "`ffi.CStr`",
                "**8 B / 4 B** `const char *`",
                "Puntero FFI (`Copy`)",
                "Estrictamente para C FFI (`std.os.ffi`). Solo existe `String.as_cstr -> ffi.CStr` (O(1), zero-alloc, `\\0` garantizado); convierte `StrView` con `.to_string.as_cstr`."
              ]
            ]
          },
          {
            type: "p",
            text: "Para eliminar por completo las anotaciones `<'a>`, el compilador aplica dos reglas estrictas sobre todas las vistas (`StrView`, `Bytes`, `view struct`):"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Regla 1 de MVS (sin vistas persistentes):** un `struct` normal (persistente) **nunca** puede tener un campo de tipo `StrView`, `Bytes` o `view struct`, ni contener un `Array[StrView]` o `Pool[Vista]`. Si necesitas almacenar datos con vistas efímeras en el stack (como un resultado de parseo), decláralo como **`view struct`**; si debe persistir, almacena `String`, índices `Range[Size]` o `Handle[T]`.",
              "**Regla 2 de MVS (prohibición de escape de vistas locales):** una función o `view def` **puede** devolver una vista derivada de uno de sus parámetros (ej. `raw.trim`), pero **nunca** puede devolver una vista que apunte a una variable local que se destruirá al terminar la función."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa2_vistas_zero_copy.dm",
            code: "# `view struct`: vive solo en stack/registros; puede contener `StrView` y `Bytes` SIN `<'a>`\nview struct LineaLog\n  nivel: StrView\n  mensaje: StrView\nend\n\n# Válido (Regla 2): la vista retornada se deriva del parámetro `raw`, no de un local\ndef parsear_linea(raw: StrView) -> LineaLog?\n  nivel, msg = raw.split_once(':') or return nil\n  Some(LineaLog.new(nivel: nivel.trim, mensaje: msg.trim))\nend\n\n# `String` mutable: construye in-place con SSO inline / COW y se devuelve directo (sin builder separado)\ndef formatear_evento(nivel: StrView, detalle: StrView) -> String\n  mut out = String.with_capacity(64)\n  out << \"[\" << nivel << \"] \" << detalle\n  out\nend\n\ndef demo_vistas\n  linea_owned = \"WARN: latencia elevada en nodo-3\".to_string\n  # Coerción automática `String -> StrView` (0 copias)\n  if parsed = parsear_linea(linea_owned)\n    out = formatear_evento(parsed.nivel, parsed.mensaje)\n    puts out\n  end\nend"
          },
          {
            type: "compare",
            leftTitle: "vistas_violadas.dm (inválido)",
            leftLang: "dm",
            leftCode: "# Violación Regla 1: `struct` persistente guardando `StrView`\nstruct UsuarioInvalido\n  nombre: StrView\n  edad: Int64\nend\n\n# Violación Regla 2: escapar vista de una variable local\ndef escapar_vista -> StrView\n  mut local = String.new\n  local.push!(\"temporal\")\n  local[0...4]  # `local` se libera aquí al salir -> dangling view!\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check vistas_violadas.dm\nerror: persistent struct `UsuarioInvalido` cannot store second-class view field `nombre` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `UsuarioInvalido` as `view struct`\n  --> vistas_violadas.dm:3:3\n   |\n  3|   nombre: StrView\n   |   ^^^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> vistas_violadas.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },
      {
        id: "capa3-regiones",
        title: "Capa 3: Regiones Léxicas (`region do |arena| ... end`)",
        blocks: [
          {
            type: "p",
            text: "Muchos programas trabajan por **fases bien delimitadas**: atender un request HTTP, renderizar un fotograma, compilar un módulo o parsear un lote de mensajes. Asignar y liberar cientos de objetos pequeños uno por uno en el allocator general del sistema fragmenta la memoria y desperdicia ciclos. La **Capa 3** ofrece arenas *bump* léxicas con `region do |arena| ... end`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Alocación en O(1):** `arena.alloc_string(...)` avanza un puntero lineal contiguo (excelente localidad de caché L1/L2).",
              "**Telemetría inmediata:** `arena.used` informa en todo momento cuántos bytes lleva consumidos la región.",
              "**Liberación masiva en O(1):** al llegar al `end` del bloque `region` (o al salir por `return`/`try`), toda la arena se reclama de un solo golpe sin recorrer nodos individuales ni pausar ningún hilo."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa3_region_fase.dm",
            code: "def procesar_peticion(id: Int64, ruta: StrView) -> Int64\n  bytes_fase: UInt64 = 0_u64\n\n  region do |arena|\n    # Memoria de trabajo agrupada para toda la duración del request\n    tag = arena.alloc_string(\"req-#{id}:#{ruta}\")\n    cabecera = arena.alloc_string(\"X-Trace: #{tag}\")\n    bytes_fase = arena.used\n    puts \"[region] #{cabecera} (arena.used=#{bytes_fase}B)\"\n  end # <- Toda la arena se libera deterministamente aquí en O(1)\n\n  bytes_fase.to_i64\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "¿Necesitas una arena *bump* sin heap en modo `no_alloc`?",
            text: "Para código bare-metal donde incluso `region` está prohibido, `std.core.mem` provee `BumpArena256` (respaldada por `FixedArray[UInt8, 256]` en el stack) con alineación verificada `alloc_aligned!` y borrado criptográfico `reset_secure!`."
          }
        ]
      },
      {
        id: "capa4-pools-generacionales",
        title: "Capa 4: Pools Generacionales (`Pool[T]` + `Handle[T]`) para Grafos y Árboles",
        blocks: [
          {
            type: "p",
            text: "La propiedad en árbol de la Capa 1 cubre la gran mayoría de las estructuras de datos, pero **no** sirve por sí sola para grafos dirigidos con ciclos, listas doblemente enlazadas o árboles de interfaz gráfica donde cada hijo necesita conocer a su padre. En vez de introducir `Rc<RefCell<T>>` (lento y propenso a fugas por ciclos) o un GC, Demantoid integra **`Pool[T]` y `Handle[T]`** en el propio lenguaje:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Almacenamiento contiguo:** `Pool[T]` guarda todos los nodos en un arreglo contiguo con lista libre de huecos y destrucción RAII automática al salir del alcance.",
              "**Handles generacionales de 8 bytes (`Copy`):** cada `Handle[T]` empaqueta `(índice: UInt32, generación: UInt32)`. Al eliminar un nodo con `pool.remove!(h)`, la generación del slot se incrementa.",
              "**Detección segura de handles obsoletos (cero ABA):** si algún otro nodo conserva un `Handle[T]` antiguo a un nodo borrado, `pool.contains?(h)` devuelve `false` al instante incluso aunque ese slot ya haya sido reutilizado por un nuevo nodo."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa4_grafo_pool.dm",
            code: "struct NodoGrafo\n  etiqueta: String\n  vecinos: Array[Handle[NodoGrafo]]\nend\n\ndef demo_grafo_con_ciclos\n  grafo = Pool[NodoGrafo].new\n\n  # Inserta nodos en O(1) y recibe handles `Copy` de 8 bytes\n  api  = grafo.insert!(NodoGrafo.new(etiqueta: \"API\".to_string, vecinos: []))\n  auth = grafo.insert!(NodoGrafo.new(etiqueta: \"Auth\".to_string, vecinos: []))\n  db   = grafo.insert!(NodoGrafo.new(etiqueta: \"DB\".to_string, vecinos: []))\n\n  # Grafo cíclico: API -> Auth -> DB -> API (0 ciclos de memoria, 0 `<'a>`)\n  grafo[api].vecinos.push!(auth)\n  grafo[auth].vecinos.push!(db)\n  grafo[db].vecinos.push!(api)\n\n  # Borrado O(1) de `auth`: su generación se invalida inmediatamente\n  grafo.remove!(auth)\n\n  # Recorrer aristas salientes de `api` filtrando handles obsoletos con total seguridad\n  for h in grafo[api].vecinos\n    if grafo.contains?(h)\n      puts \"Vecino vivo: #{grafo[h].etiqueta}\"\n    else\n      puts \"Arista obsoleta detectada con seguridad (handle invalidado)\"\n    end\n  end\n  # Al salir de `demo_grafo_con_ciclos`, `grafo` libera todos los nodos y sus Strings en RAII\nend"
          }
        ]
      },
      {
        id: "capa5-concurrencia-sincronizacion",
        title: "Capa 5: Concurrencia Estructurada (`task_scope`) y Primitivas `std.sync.*`",
        blocks: [
          {
            type: "p",
            text: "La **Capa 5** lleva la seguridad léxica de Demantoid a múltiples núcleos reales del procesador mediante **`task_scope do |s| ... end`** (respaldado por hilos OS `pthreads`). Cada tarea lanzada con `s.spawn { ... }` queda ligada al alcance léxico del bloque: puedes recolectar su resultado tipado con `h.join`, y cualquier tarea que no hayas unido explícitamente se espera de forma automática antes de abandonar `task_scope`. Así ningún hilo puede escapar ni sobrevivir a las variables locales de solo lectura que captura."
          },
          {
            type: "table",
            caption: "Primitivas de concurrencia y sincronización en `std.sync.*`",
            headers: ["Primitiva", "Módulo", "Qué ofrece y cuándo usarla"],
            rows: [
              ["`task_scope` + `s.spawn` / `.join`", "Lenguaje *(pthreads)*", "Paralelismo estructurado fork-join con auto-join garantizado al salir del bloque."],
              ["`Channel[T]` / `ChannelI64` / `ChannelStr`", "`std.sync.channel`", "Colas MPMC thread-safe acotadas (`bounded`) o no acotadas (`unbounded`) con `send!`, `try_send!`, `recv!`, `close!` y RAII `Drop`."],
              ["`Mutex` / `MutexI64` / `RwLock`", "`std.sync.mutex`", "Exclusión mutua POSIX (`lock!`, `try_lock!`, `unlock!`) y múltiples lectores / escritor único (`read_lock!`, `write_lock!`)."],
              ["`Locked[T: Clone]`", "`std.sync.mutex`", "Valor genérico protegido por `Mutex` seguro a través de `task_scope` (`get_copy`, `set!`, `swap!`)."],
              ["`OnceCell[T: Clone]`", "`std.sync.mutex`", "Inicialización perezosa única thread-safe (`set!`, `get`, `get_or_init!`, `take_value!`)."],
              ["`Condvar` / `Barrier` / `Semaphore`", "`std.sync.mutex`", "Sincronización avanzada entre hilos (espera con timeout, barreras generacionales y permisos acotados)."],
              ["`AtomicI64` / `AtomicBool` / `fence!`", "`std.sync.atomic`", "Atómicos hardware C11 con órdenes `ORDER_RELAXED`, `ACQUIRE`, `RELEASE`, `ACQ_REL`, `SEQ_CST` (`load`, `store!`, `fetch_add!`, `compare_exchange!`)."],
              ["`PollSet` + `TimerQueue` + `CancelToken`", "`std.sync.reactor`", "Reactor de eventos multi-FD (`poll(2)`), cola de temporizadores min-heap O(log N) con poda automática y cancelación cooperativa atómica."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa5_productor_consumidor.dm",
            code: "module ConcurrenciaDemo\nimport std.prelude\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.atomic\nimport std.sync.reactor\n\ndef demo_productor_consumidor\n  ch = Channel[Int64].bounded(8)\n  procesados = AtomicI64.new(0)\n  ultimo = Locked[String].new(take \"ninguno\".to_string)\n  config = OnceCell[String].new\n  cancel = CancelToken.new\n\n  suma_total = task_scope do |s|\n    prod = s.spawn do\n      _ = config.get_or_init!(take \"v1-prod\".to_string)\n      i = 1\n      while i <= 5\n        break if cancel.cancelled?\n        _ = ch.send!(take i)\n        i += 1\n      end\n      ch.close!\n      5\n    end\n\n    cons = s.spawn do\n      acc = 0\n      while true\n        if v = ch.recv!\n          acc += v\n          procesados.fetch_add!(1)\n          ultimo.set!(take \"item-#{v}\")\n        else\n          break\n        end\n      end\n      acc\n    end\n\n    _ = prod.join\n    cons.join\n  end # Todos los recursos (`ch`, `procesados`, `ultimo`, `config`, `cancel`) se liberan vía `Drop`\n\n  cfg_val = config.get ?? \"n/a\".to_string\n  puts \"suma=#{suma_total}, procesados=#{procesados.load}, ultimo=#{ultimo.get_copy}, cfg=#{cfg_val}\"\nend"
          },
          {
            type: "p",
            text: "Para servidores I/O orientados a eventos que multiplexan múltiples descriptores junto con temporizadores y cancelación, `std.sync.reactor` combina `PollSet`, `TimerQueue` (construido sobre `BinaryHeap[TimerEntry]`) y `CancelToken`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "capa5_reactor_timers.dm",
            code: "import std.sync.reactor\n\ndef ciclo_reactor(fd_socket: Int32, cancel: CancelToken)\n  poller = PollSet.new\n  poller.register!(fd_socket, POLL_IN)\n\n  timers = TimerQueue.new\n  _ = timers.schedule_after_ms!(250)\n\n  while !cancel.cancelled?\n    wait_ms = reactor.effective_timeout_ms(1_000, timers.next_deadline_ms)\n    if eventos = poller.poll!(wait_ms)\n      for ev in eventos\n        puts \"FD #{ev.fd} listo para lectura\" if ev.readable?\n      end\n    end\n    for tid in timers.pop_expired!\n      puts \"Timer ##{tid} vencido\"\n    end\n  end\nend"
          }
        ]
      },
      {
        id: "modo-no-alloc-y-targets",
        title: "Modo Bare-Metal `no_alloc` y Compilación Cruzada (6 Arquitecturas)",
        blocks: [
          {
            type: "p",
            text: "Cuando desarrollas kernels, drivers MMIO, firmware embebido, rutinas de interrupción (IRQ), audio en tiempo real o módulos WebAssembly sin allocator, necesitas una **garantía estática** de que ni tú ni una operación implícita (como interpolar un string) invocará `malloc`. En Demantoid basta añadir `no_alloc` debajo de la declaración `module`:"
          },
          {
            type: "table",
            caption: "Qué está permitido y qué está prohibido en un módulo `no_alloc`",
            headers: ["Permitido en `no_alloc` (0 heap)", "Prohibido en `no_alloc` (rechazado por `dm check`)"],
            rows: [
              ["Todos los escalares (`Int8..64`, `UInt8..64`, `Size`, `USize`, `Float32/64`, `Bool`, `Char`)", "`Array[T].new`, `.push!`, `.resize!`, `.map`, `.select`"],
              ["`FixedArray[T, N]`, `struct`, `enum`, `Option[T]`, `Result[T, E]`, tuplas", "`String.new`/mutadores/`clone`, concatenación dinámica e interpolación `\"#{expr}\"`"],
              ["Vistas de 2ª clase: `StrView`, `Bytes`, `ffi.CStr`, `view struct`, `view def` y literales en `.rodata`", "`Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `Pool[T]`, literales `{ k => v }`"],
              ["Los 6 módulos de `std.core.*` (`bits`, `checksum`, `endian`, `mem`, `mmio`, `simd`) y `std.math.decimal`", "`region do |arena|`, `Math.fmt_f64`, `Env.get`, `Ffi.string_from_ptr`"],
              ["Estructuras estáticas de `std.core.mem`: `RingBuf64/256/I64`, `FixedPool64`, `BumpArena256` y `64.kb`", "Cualquier función o método marcado o inferido con alocación en heap"]
            ]
          },
          {
            type: "compare",
            leftTitle: "alocacion_en_no_alloc.dm (inválido)",
            leftLang: "dm",
            leftCode: "module DriverProhibido\n  no_alloc\n\ndef alocar_en_baremetal(n: Int64) -> Int64\n  mut buf = String.new\n  buf.push!(\"boom\")\n  arr = Array[Int64].new\n  arr.push!(n)\n  msg = \"valor=#{n}\"\n  msg.size\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check alocacion_en_no_alloc.dm\nerror: `String.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> alocacion_en_no_alloc.dm:5:13\n   |\n  5|   mut buf = String.new\n   |             ^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> alocacion_en_no_alloc.dm:6:3\n   |\n  6|   buf.push!(\"boom\")\n   |   ^^^^^^^^^\nerror: `Array.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> alocacion_en_no_alloc.dm:7:9\n   |\n  7|   arr = Array[Int64].new\n   |         ^^^^^^^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> alocacion_en_no_alloc.dm:8:3\n   |\n  8|   arr.push!(n)\n   |   ^^^^^^^^^\nerror: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> alocacion_en_no_alloc.dm:9:9\n   |\n  9|   msg = \"valor=#{n}\"\n   |         ^^^^^^^^^^^^"
          },
          {
            type: "p",
            text: "Además de proteger contra alocaciones accidentales, el atributo `no_alloc` se propaga al backend LLVM 23 como `nofree` y `nosync` (ver [Cap. 7](#guide/optimizacion-llvm)) y compila directamente para **6 arquitecturas objetivo** mediante `dm build --target <arch>`:"
          },
          {
            type: "table",
            caption: "Los 6 targets de compilación cruzada en LLVM 23 (`crates/demantoid-opt/src/arch.rs`)",
            headers: ["`--target`", "Triple LLVM", "Puntero / `Size`", "`String` / `StrView`", "CPU y SIMD por defecto (`-O2`)", "`pthreads`"],
            rows: [
              ["`x86_64` *(alias: `amd64`)*", "`x86_64-pc-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`x86-64-v2` (`+sse4.2`, `+popcnt`; `native` en `-O3`)", "Sí"],
              ["`x86` *(alias: `i686`, `i386`)*", "`i686-unknown-linux-gnu`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`prescott` (`+sse2`, `+sse3`)", "Sí"],
              ["`arm64` *(alias: `aarch64`)*", "`aarch64-unknown-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`cortex-a76` (`+neon`, `+lse`, `+crc`, `+dotprod`; `+sve` en `-O3`)", "Sí"],
              ["`arm32` *(alias: `arm`, `armv7`)*", "`armv7-unknown-linux-gnueabihf`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`cortex-a15` (`+neon`, `+vfp4`)", "Sí"],
              ["`riscv64` *(alias: `rv64`)*", "`riscv64-unknown-linux-gnu`", "64-bit (`i64`, 8B)", "24 B / 16 B", "`generic-rv64` (`+m`, `+a`, `+f`, `+d`, `+c`, `+v`)", "Sí"],
              ["`wasm32` *(alias: `wasm`)*", "`wasm32-unknown-unknown`", "32-bit (`i32`, 4B)", "12 B / 8 B", "`generic` (`+simd128`, `+bulk-memory`)", "No"]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilación cruzada bare-metal con verificación formal",
            code: "# Verificar contratos y compilar driver UART `no_alloc` para ARM32 y RISC-V 64\ndm verify examples/04_baremetal_uart_ringbuf.dm\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm32  -O2 --emit-obj -o uart_arm32.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target riscv64 -O2 --emit-obj -o uart_rv64.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target wasm32  -O2 --emit-obj -o uart.wasm.o"
          },
          {
            type: "callout",
            kind: "no_alloc",
            title: "Explora drivers reales `no_alloc` en el Cap. 9",
            text: "Consulta el recorrido completo del driver UART PL011 (`examples/04_baremetal_uart_ringbuf.dm`) y del parser de paquetes Ethernet/IPv4/UDP zero-copy (`examples/05_zero_copy_packet_parser.dm`) en [Cap. 9 · Proyectos Reales](#guide/proyectos-reales)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué la Regla 1 de MVS prohíbe guardar un campo de tipo `StrView`, `Bytes` o `view struct` dentro de un `struct` persistente?",
        options: [
          "Porque `StrView` ocupa más memoria que `String`",
          "Porque mantener las vistas como valores de segunda clase acotados al stack evita referencias colgantes sin necesitar anotaciones `<'a>`",
          "Porque `StrView` requiere recolector de basura",
          "Solo aplica dentro de bloques `task_scope`"
        ],
        answerIndex: 1,
        explanation:
          "Al exigir que los structs persistentes sean dueños de sus campos (`String`, `Handle[T]`, índices) y confinar las vistas (`StrView`, `Bytes`, `view struct`) al stack/registros, Demantoid elimina el *dangling reference* sin lifetimes `<'a>`."
      },
      {
        question: "¿Qué sucede cuando ejecutas `dm check` sobre `transferir!(mut c1, mut c1)` o intentas mutar `@saldo` dentro de un método declarado con `uses(@saldo)`?",
        options: [
          "Compila con una advertencia y bloquea un mutex en runtime",
          "`dm check` rechaza ambos errores en compilación: violación de exclusividad mutable (Regla 3 MVS) y mutación de campo declarado solo-lectura en `uses(...)`",
          "Solo falla si activas `dm verify`",
          "Demantoid clona `c1` automáticamente en segundo plano"
        ],
        answerIndex: 1,
        explanation:
          "La Regla 3 de MVS prohíbe el aliasing mutable (`mut c1, mut c1`) y `uses(@saldo)` es solo-lectura; para mutar `@saldo` debes declarar explícitamente `uses(mut @saldo)`."
      },
      {
        question: "En un grafo construido con `Pool[Nodo]`, ¿qué ocurre si eliminas un nodo con `pool.remove!(h)` y otro nodo todavía guarda el `Handle[Nodo]` antiguo `h`?",
        options: [
          "Provoca *use-after-free* en el siguiente acceso",
          "Impide borrar el nodo hasta que el contador de referencias llegue a 0",
          "La generación del slot se incrementa, de modo que `pool.contains?(h)` devuelve `false` al instante incluso si el slot se reutiliza",
          "El programa dispara un ciclo de Garbage Collection"
        ],
        answerIndex: 2,
        explanation:
          "Cada `Handle[T]` almacena `(índice, generación)`. Al borrar un nodo, el pool incrementa la generación del slot, detectando handles obsoletos en O(1) sin fugas por ciclos ni problemas ABA."
      },
      {
        question: "¿Cuál de las siguientes operaciones SÍ está permitida dentro de un módulo marcado con `no_alloc`?",
        options: [
          "`msg = \"valor=#{n}\"` (interpolación de strings)",
          "`mut buf = String.new` y `arr = Array[Int64].new`",
          "`FixedArray[UInt8, 256]`, `StrView`, `Bytes`, `view struct` y los módulos `std.core.*` (como `64.kb` o `BumpArena256`)",
          "`m = Map[String, Int64].new`"
        ],
        answerIndex: 2,
        explanation:
          "En `no_alloc`, cualquier construcción o operación que aloque en heap (`String.new`/mutadores/`clone`, `Array`, `Map`, interpolación dinámica) es rechazada por `dm check`. En cambio, `FixedArray`, vistas `StrView`/`Bytes`, `view struct`, `std.core.*` y `std.math.decimal` son 100% libres de heap."
      }
    ]
  }
];
