// Demantoid Interactive Documentation — Part II: Tipos, Traits, Genéricos y Memoria MVS
// Chapters 4 & 5:
//   - Cap. 4 (`genericos-traits-extend`): Genéricos, Traits, Enumerable[T], Composición y extend
//   - Cap. 5 (`memoria-mvs-no-alloc`): Seguridad de Memoria en 5 Capas (MVS + RAII + Concurrencia + no_alloc)
// Loaded before website/data/es/guide.js

window.DEMANTOID_CHAPTERS_P2_ES = [
  // ===========================================================================
  // CAPÍTULO 4: GENÉRICOS, TRAITS, ENUMERABLE[T], COMPOSICIÓN Y EXTEND
  // ===========================================================================
  {
    slug: "genericos-traits-extend",
    part: "tipos-memoria",
    number: 4,
    title: "Genéricos, Traits, Enumerable[T], Composición y `extend`",
    shortTitle: "Genéricos y Traits",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Domina el polimorfismo a costo cero sin herencia de clases: los 14 traits integrados, genéricos monomorfizados y const generics, pipelines Enumerable sin GC, composición por delegación y extensiones léxicas.",
    summary:
      "Guía clara y práctica del polimorfismo y la reutilización en Demantoid: por qué los traits reemplazan a la herencia, recetas enfocadas para los 14 traits core y de std/, genéricos monomorfizados y const generics, pipelines Iterator/Enumerable zero-GC, composición frente a despacho dinámico y extend con alcance léxico.",
    badges: ["14 Traits", "Genéricos", "const Generics", "Enumerable[T]", "extend"],
    sections: [
      // -----------------------------------------------------------------------
      // 4.1 Por Qué Traits en Vez de Herencia
      // -----------------------------------------------------------------------
      {
        id: "catalogo-todos-los-traits",
        title: "¿Por Qué Traits en Vez de Herencia?",
        blocks: [
          {
            type: "concept",
            why: "La herencia de clases acopla el layout de memoria con el comportamiento, crea jerarquías frágiles y obliga silenciosamente a usar tablas virtuales (vtables) e indirección en heap en llamadas ordinarias.",
            when: "Siempre que quieras que tipos distintos (números, cadenas, structs, sockets o archivos) compartan una capacidad común como hashing, ordenamiento, formato, iteración o lectura de bytes.",
            how: "Declaras un `trait` que define solo las firmas requeridas y añades bloques explícitos `impl Trait for MiTipo`. El compilador resuelve las llamadas estáticamente en compilación con cero sobrecoste."
          },
          {
            type: "p",
            text: "En Demantoid, **todo comportamiento polimórfico se expresa mediante traits**. Además de los que definas tú mismo, el compilador y la librería estándar incluyen **14 traits fundamentales** organizados en cuatro familias: **7 traits de núcleo en `std.prelude`**, **2 intrínsecos del compilador (`Copy`, `Drop`)**, **2 traits de iteración en `std.col.iter`** y **3 traits de I/O componible en `std.io`**."
          },
          {
            type: "table",
            caption: "Las 4 familias de traits integrados y de `std/` (14 en total)",
            headers: ["Familia", "Trait", "Método(s) clave", "Qué exige o habilita"],
            rows: [
              [
                "**Núcleo (`std.prelude`)**",
                "`Equatable`",
                "`def equals?(other: Self) -> Bool`",
                "Igualdad estructural; requerido junto a `Hashable` por `Map[K, V]`, `Set[T]` y `LruCache[K, V]`."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Hashable`",
                "`def hash64 -> UInt64`",
                "Hashing determinista de 64 bits; requerido junto a `Equatable` por colecciones hash."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Comparable`",
                "`def compare(other: Self) -> Int64`",
                "Orden total (`< 0`, `0`, `> 0`); requerido por `algo.sort!`, `algo.binary_search`, `BinaryHeap`, `min_by`/`max_by`."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Printable`",
                "`def to_s -> String`",
                "Formato legible para logs, `print_printable` e interpolación explícita `\"#{x.to_s}\"`."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Default`",
                "`def default -> Self`",
                "Valor inicial neutro en contenedores y algoritmos genéricos."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Clone`",
                "`def clone -> Self`",
                "Copia profunda explícita de valores owned; requerido por `Locked[T: Clone]` y `OnceCell[T: Clone]`."
              ],
              [
                "**Núcleo (`std.prelude`)**",
                "`Error`",
                "`def message -> StrView`, `def code -> Int64`",
                "Interfaz uniforme de errores tipados (`IoError`, `ParseError`, `CryptoError`, `TlsError`, `DbError`)."
              ],
              [
                "**Intrínseco del compilador**",
                "`Copy`",
                "*(marcador — comprobado por el compilador)*",
                "Copia bit a bit trivial sin heap ni destructor; evita moves y habilita `FixedRingBuf[T: Copy, const N: Size]`."
              ],
              [
                "**Intrínseco del compilador**",
                "`Drop`",
                "`def drop!`",
                "Destructor determinista LIFO ejecutado al salir de cualquier bloque (incluidos `return` y `try`)."
              ],
              [
                "**Iteración (`std.col.iter`)**",
                "`Iterator[T]`",
                "`def next! -> Option[T]`",
                "Iteración *pull* paso a paso y adaptadores perezosos sin heap (`take_iter`, `drop_iter`, `step_by`, `zip_iter`)."
              ],
              [
                "**Iteración (`std.col.iter`)**",
                "`Enumerable[T]`",
                "`def each` *(con `yield`)*",
                "Desbloquea automáticamente 19 métodos estilo Ruby (`map`, `select`, `reduce`, `min_by`, etc.) con *inlining* zero-GC."
              ],
              [
                "**I/O (`std.io`)**",
                "`Reader`",
                "`def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]`",
                "Lectura polimórfica (`File`, `Cursor`, `TcpStream`, `TlsStream`, `BufReader[R]`, `io.copy!`)."
              ],
              [
                "**I/O (`std.io`)**",
                "`Writer`",
                "`def write!(data: Bytes) -> Result[Int64, IoError]`, `def flush! -> Result[Unit, IoError]`",
                "Escritura polimórfica (`File`, `Cursor`, `Stdout`, `TcpStream`, `TlsStream`, `BufWriter[W]`)."
              ],
              [
                "**I/O (`std.io`)**",
                "`Seeker`",
                "`def seek!(pos: SeekFrom) -> Result[Int64, IoError]`",
                "Posicionamiento aleatorio (`SeekFrom::Start | Current | End`) en `File` y `Cursor`."
              ]
            ]
          },
          {
            type: "table",
            caption: "Qué traits core ya implementan los tipos integrados (al importar `std.prelude`)",
            headers: ["Tipo", "`Copy`", "`Equatable`", "`Comparable`", "`Hashable`", "`Printable`", "`Default`", "`Clone`"],
            rows: [
              ["`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`", "Sí", "Sí", "Sí", "Sí", "Sí", "Sí (`0`)", "Sí"],
              ["`Bool`", "Sí", "Sí", "Sí (`false < true`)", "Sí", "Sí", "Sí (`false`)", "Sí"],
              ["`Float64`", "Sí", "Sí", "Sí", "No *(IEEE NaN)*", "Sí", "Sí (`0.0`)", "Sí"],
              ["`String` *(owned)*", "No *(RAII)*", "Sí", "Sí *(lexicográfico)*", "Sí *(FNV-1a)*", "Sí", "Sí (`\"\"`)", "Sí *(copia profunda)*"],
              ["`StrView` *(vista 2ª clase)*", "Sí", "Sí", "Sí *(lexicográfico)*", "Sí *(FNV-1a)*", "Sí", "No *(vista)*", "No *(vista)*"],
              ["`Bytes` *(vista 2ª clase)*", "Sí", "Sí", "—", "Sí *(FNV-1a)*", "—", "No *(vista)*", "No *(vista)*"],
              ["`Int8/16`, `UInt16`, `Float32`, `Char`, `Size`", "Sí", "Ops `==`/`!=`", "Ops `<`/`>`", "*(cast `.to_i64`)*", "`#{x}`", "—", "Copia trivial"],
              ["`Array[T]`, `FixedArray[T, N]`, `Pool[T]`", "No", "—", "—", "—", "—", "—", "—"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Por qué `Float64` no implementa `Hashable` ni `StrView`/`Bytes` implementan `Default`/`Clone`?",
            text: "En IEEE 754, `NaN != NaN` y `+0.0 == -0.0` tienen patrones de bits distintos, lo que rompería la invariante `a.equals?(b) ==> a.hash64 == b.hash64` de toda tabla hash. Por su parte, `StrView` y `Bytes` son vistas sin propiedad: ya son `Copy` (no necesitan `Clone`) y no pueden fabricar un buffer propio en `Default`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.2 Implementando Traits Core (Recetas Enfocadas)
      // -----------------------------------------------------------------------
      {
        id: "implementar-multiples-traits",
        title: "Implementando Traits Core (`Equatable`..`Drop`, `Error`, `std.io`)",
        blocks: [
          {
            type: "concept",
            why: "Las colecciones genéricas (`Map`, `Set`, `BinaryHeap`), algoritmos de ordenamiento (`algo.sort!`) y adaptadores I/O (`BufReader`, `io.copy!`) solo funcionan con tus structs cuando les enseñas a comparar, hashear, formatear o leer tu tipo.",
            when: "Implementa únicamente los traits que tu struct necesita: `Equatable + Hashable` para claves de mapa/conjunto, `Comparable` para ordenar o priorizar, `Printable` para logs, `Clone`/`Default` para contenedores, `Drop` para limpieza o `Error`/`Reader`/`Writer` para errores y flujos.",
            how: "Añade un bloque enfocado `impl Trait for MiStruct ... end` por cada capacidad. El compilador verifica en compilación que existan todos los métodos con sus firmas exactas."
          },
          {
            type: "h3",
            text: "Receta 1: Hacer que un Struct Sea Clave de `Map` o `Set` (`Equatable` + `Hashable`)"
          },
          {
            type: "p",
            text: "Para usar un struct propio como clave en `Map[K, V]`, `Set[K]` o `LruCache[K, V]`, implementa `Equatable` y `Hashable`. Hashea siempre los **mismos campos exactos** que comparas en `equals?`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "receta_clave_mapa.dm",
            code: "module ClavesGrilla\nimport std.prelude\nimport std.col.map\nimport std.col.set\n\nstruct Celda\n  fila: Int64\n  col: Int64\nend\n\nimpl Equatable for Celda\n  pub def equals?(other: Self) -> Bool\n    @fila == other.fila && @col == other.col\n  end\nend\n\nimpl Hashable for Celda\n  pub def hash64 -> UInt64\n    # Invariante: hashear exactamente los mismos campos que compara `equals?`\n    @fila.hash64 ^ (@col.hash64 * 0x9e3779b97f4a7c15_u64)\n  end\nend\n\ndef main\n  visitadas = Set[Celda].new\n  etiquetas = Map[Celda, String].new\n\n  inicio = Celda.new(fila: 0, col: 0)\n  meta   = Celda.new(fila: 3, col: 5)\n  visitadas.add!(inicio)\n  etiquetas.set!(meta, \"salida\".to_string)\n\n  puts \"visitadas=#{visitadas.size}, meta=#{etiquetas.get(meta) ?? \"ninguna\"}\"\nend"
          },
          {
            type: "h3",
            text: "Receta 2: Ordenamiento, Colas de Prioridad, Formato y Ciclo de Vida (`Comparable`, `Printable`, `Clone`, `Default`, `Drop`)"
          },
          {
            type: "p",
            text: "Añade `Comparable` para ordenar structs con `algo.sort!` o priorizarlos en un `BinaryHeap`. Combínalo con `Printable`, `Default`, `Clone` o `Drop` cuando tu tipo posea recursos o requiera formato legible:"
          },
          {
            type: "code",
            lang: "dm",
            title: "receta_tarea_ordenable.dm",
            code: "module TareasOrdenables\nimport std.prelude\nimport std.col.algo\nimport std.col.deque\n\nstruct Trabajo\n  prioridad: Int64\n  nombre: String\nend\n\nimpl Comparable for Trabajo\n  pub def compare(other: Self) -> Int64\n    if @prioridad < other.prioridad\n      -1\n    elsif @prioridad > other.prioridad\n      1\n    else\n      @nombre.compare(other.nombre)\n    end\n  end\nend\n\nimpl Printable for Trabajo\n  pub def to_s -> String = \"[P#{@prioridad}] #{@nombre}\"\nend\n\nimpl Default for Trabajo\n  pub def default -> Self = Trabajo.new(prioridad: 5, nombre: \"inactivo\".to_string)\nend\n\nimpl Clone for Trabajo\n  pub def clone -> Self = Trabajo.new(prioridad: @prioridad, nombre: @nombre.clone)\nend\n\nimpl Drop for Trabajo\n  def drop!\n    # Corre de forma determinista en orden LIFO al salir cada `Trabajo` del alcance\n  end\nend\n\ndef main\n  t1 = Trabajo.new(prioridad: 3, nombre: \"compactar\".to_string)\n  t2 = Trabajo.new(prioridad: 1, nombre: \"vaciar-wal\".to_string)\n  t0 = t1.default\n\n  cola = [t1.clone, t2.clone, t0]\n  algo.sort!(mut cola)            # Usa `Comparable`\n\n  heap = BinaryHeap[Trabajo].new  # También exige `Comparable`\n  heap.push!(t1)\n  heap.push!(t2)\n\n  puts \"Primero ordenado: #{cola[0].to_s} (heap=#{heap.size})\"\nend"
          },
          {
            type: "h3",
            text: "Receta 3: Errores de Dominio (`Error`) y Flujos Componibles (`Reader`, `Writer`, `Seeker`)"
          },
          {
            type: "p",
            text: "Cualquier flujo que implemente `Reader`/`Writer`/`Seeker` —`File`, `TcpStream`, `TlsStream` o un `Cursor` en memoria— encaja directamente en `io.copy!`, `BufReader[R]` y `BufWriter[W]`. Tus errores de dominio se integran en `Result[T, E]` implementando `Error` + `Printable`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "receta_io_y_error.dm",
            code: "module IoTraitsDemo\nimport std.prelude\nimport std.io\nimport std.error\n\n# Error de dominio propio con mensaje zero-copy y código numérico\nstruct ProtocolError\n  codigo: Int64\n  detalle: String\nend\n\nimpl Error for ProtocolError\n  pub def message -> StrView = @detalle\n  pub def code -> Int64 = @codigo\nend\n\nimpl Printable for ProtocolError\n  pub def to_s -> String = \"ProtocolError(#{@codigo}): #{@detalle}\"\nend\n\ndef copiar_primera_linea -> Result[String, IoError]\n  origen  = Cursor.from_str(\"cabecera\\ncarga\\npie\\n\")\n  destino = Cursor.new\n\n  # `io.copy![R: Reader, W: Writer]` se monomorfiza con 0 vtable\n  _ = try io.copy!(mut origen, mut destino)\n\n  # `Seeker` rebobina `destino` al byte 0\n  _ = try destino.seek!(SeekFrom::Start(0))\n\n  # `BufReader[R: Reader]` envuelve cualquier `Reader`\n  lector = BufReader[Cursor].new(take destino)\n  linea  = try lector.read_line!\n  Ok(linea ?? \"<vacío>\".to_string)\nend\n\ndef main\n  match copiar_primera_linea\n  when Ok(linea) then puts \"Primera línea: #{linea}\"\n  when Err(err)  then puts \"Error [#{err.code}]: #{err.message}\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Vaciado automático RAII en `BufWriter[W: Writer]`",
            text: "`BufWriter[W]` implementa tanto `Writer` como `impl[W: Writer] Drop for BufWriter[W]`: incluso si sales temprano de una función por `return` o `try`, `drop!` vacía todos los bytes pendientes antes de liberar la memoria."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.3 Genéricos Monomorfizados y Bounds Compuestos
      // -----------------------------------------------------------------------
      {
        id: "genericos-monomorfizados",
        title: "Genéricos Monomorfizados y Bounds Compuestos (`[T: Comparable]`, `[K: Hashable + Equatable]`)",
        blocks: [
          {
            type: "concept",
            why: "Escribir versiones separadas de cada algoritmo o estructura para `Int64`, `Float64` y `String` duplica código, mientras que borrar tipos en runtime exige *boxing* en heap e impide el *inlining*.",
            when: "Usa parámetros de tipo `[T]` cuando un algoritmo o contenedor funcione igual para cualquier tipo que cumpla un contrato de traits (por ejemplo `[T: Comparable]` o `[K: Hashable + Equatable]`).",
            how: "Demantoid monomorfiza cada instanciación concreta bajo demanda hacia LLVM IR especializado: idéntico a código escrito a mano, sin boxing, sin vtables y con *inlining* y SIMD completos."
          },
          {
            type: "h3",
            text: "Funciones Genéricas: Inferencia, Bounds e Instanciación Explícita `[Tipo]`"
          },
          {
            type: "p",
            text: "Normalmente los tipos se infieren a partir de los argumentos (`clamp_val(150, 0, 100)`). Cuando quieras fijar el tipo explícitamente (o el parámetro solo aparezca en el retorno), indícalo entre corchetes como `identidad[UInt8](7_u8)`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "funciones_genericas.dm",
            code: "module FuncionesGenericas\nimport std.prelude\n\n# 1. Función genérica sin bounds\ndef identidad[T](x: T) -> T = x\n\n# 2. Bound simple (`Comparable`)\ndef clamp_val[T: Comparable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    lo\n  elsif val.compare(hi) > 0\n    hi\n  else\n    val\n  end\nend\n\n# 3. Intercambio in-place respetando exclusividad `mut` de MVS\ndef swap![T](mut a: T, mut b: T)\n  a, b = b, a\nend\n\ndef main\n  n = identidad[Int64](42)        # Instanciación explícita\n  b = identidad[UInt8](7_u8)\n  c = clamp_val(150, 0, 100)      # Infiere `T = Int64` -> 100\n\n  x = 10\n  y = 20\n  swap!(mut x, mut y)             # x == 20, y == 10\n  puts \"n=#{n} b=#{b} c=#{c} x=#{x} y=#{y}\"\nend"
          },
          {
            type: "h3",
            text: "Structs Genéricos y Bounds Compuestos (`+`)"
          },
          {
            type: "p",
            text: "Combina varios requisitos de trait con `+` (como `K: Hashable + Equatable`) y repite los parámetros de tipo inmediatamente después de `impl[...]` al definir métodos:"
          },
          {
            type: "code",
            lang: "dm",
            title: "cache_acotada.dm",
            code: "module CacheAcotadaDemo\nimport std.prelude\nimport std.col.map\n\nstruct CacheAcotada[K: Hashable + Equatable, V]\n  datos: Map[K, V]\n  max_items: Int64\nend\n\nimpl[K: Hashable + Equatable, V] CacheAcotada[K, V]\n  pub def con_limite(limite: Int64) -> CacheAcotada[K, V]\n    CacheAcotada[K, V].new(\n      datos: Map[K, V].with_capacity(limite),\n      max_items: limite\n    )\n  end\n\n  pub def guardar!(k: K, v: V) -> Bool\n    return false if @datos.size >= @max_items && !@datos.has?(k)\n    @datos.set!(k, v)\n    true\n  end\n\n  pub def size -> Int64 = @datos.size\nend\n\ndef main\n  cache = CacheAcotada[String, Int64].con_limite(2)\n  _ = cache.guardar!(\"http\".to_string, 80)\n  _ = cache.guardar!(\"https\".to_string, 443)\n  aceptado = cache.guardar!(\"ssh\".to_string, 22)  # false (llena)\n  puts \"size=#{cache.size} tercero_aceptado=#{aceptado}\"\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.4 const Generics
      // -----------------------------------------------------------------------
      {
        id: "const-generics",
        title: "`const` Generics (`FixedRingBuf[T: Copy, const N: Size]`)",
        blocks: [
          {
            type: "concept",
            why: "Los arreglos en heap no pueden correr en firmware `no_alloc`, interrupciones ni bucles de tiempo real deterministas — pero duplicar un struct por cada tamaño (64, 256, 1024 bytes) multiplica errores en código crítico.",
            when: "Usa `const N: Size` siempre que un buffer, slab, matriz o tabla de búsqueda tenga capacidad fija conocida en compilación y deba vivir en stack o BSS estático sin heap.",
            how: "Los parámetros `const` participan directamente en el layout (`FixedArray[T, N]`, `FixedArray[UInt8, BLOCK_SIZE * CAPACITY]`) y actúan como constantes simbólicas dentro de las pruebas `invariant` verificadas por `dm verify`."
          },
          {
            type: "p",
            text: "Combinar `T: Copy` con `const N: Size` permite escribir un único buffer circular reutilizable y libre de heap cuya capacidad es garantizada por el sistema de tipos y demostrada matemáticamente para cualquier `N` válido:"
          },
          {
            type: "code",
            lang: "dm",
            title: "const_generics_ringbuf.dm",
            code: "module BuffersFijos\n  no_alloc\n\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  # `N` actúa como constante simbólica en cada método verificado\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  pub def new(zero: T) -> FixedRingBuf[T, N]\n    FixedRingBuf(data: FixedArray.filled(zero), head: 0, len: 0)\n  end\n\n  pub verified total def push!(item: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = item\n    @len += 1\n    true\n  end\n\n  pub verified total def pop! -> res: T?\n    ensures old(@len) == 0 ==> (res == nil && @len == 0)\n    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)\n\n    return nil if @len == 0\n    val = @data[@head]\n    @head = if @head + 1 == N then 0 else @head + 1 end\n    @len -= 1\n    val\n  end\nend\n\n# Aritmética constante sobre `const` generics directamente en el layout\nstruct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  storage: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE > 0 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`const` generics + `invariant` = cero bounds-checks en bare-metal",
            text: "En `examples/04_baremetal_uart_ringbuf.dm`, `FixedRingBuf[UInt8, 256]` demuestra 16/16 teoremas (`@head < N`, `tail < N`, `@len <= N`), permitiendo que LLVM elimine la comprobación de límites en `@data[tail]` con cero heap (`no_alloc`). Consulta [Cap. 6](#guide/verificacion-formal) para ver la verificación paso a paso."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.5 Errores del Compilador en Bounds y Conflictos de Tipo
      // -----------------------------------------------------------------------
      {
        id: "errores-traits-genericos",
        title: "Errores del Compilador en Bounds de Traits y Conflictos de Tipo",
        blocks: [
          {
            type: "p",
            text: "Porque las obligaciones de traits y la unificación genérica se comprueban estáticamente en `dm check` **antes** de monomorfizar, nunca verás trazas crípticas de plantillas. Métodos faltantes, tipos incompatibles para `T` y bounds insatisfechos señalan archivo, línea y columna exactos:"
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
            text: "El compilador verifica que los métodos del trait existan, pero tú garantizas su consistencia matemática: siempre que `a.equals?(b)` sea `true`, **debe** cumplirse `a.hash64 == b.hash64` (de lo contrario `Map`/`Set` perderán claves). Asimismo, `compare` debe definir un orden estricto coherente para `algo.sort!` y `BinaryHeap`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.6 Iteración Zero-GC: Iterator[T], Enumerable[T] y Adaptadores Perezosos
      // -----------------------------------------------------------------------
      {
        id: "iterator-y-enumerable",
        title: "Iteración Zero-GC: `Iterator[T]`, `Enumerable[T]` y Adaptadores Perezosos",
        blocks: [
          {
            type: "concept",
            why: "Los pipelines funcionales (`select`, `map`, `reduce`) son muy legibles en Ruby, pero en lenguajes con GC asignan closures y arreglos temporales en heap a cada paso.",
            when: "Implementa `Enumerable[T]` (`def each`) para dotar a cualquier secuencia propia de 19 métodos funcionales al instante; combínalo con `Iterator[T]` (`def next!`) y adaptadores perezosos cuando quieras encadenar etapas sin arreglos intermedios.",
            how: "El compilador expande los bloques `yield` **inline en compilación**: cero closures en heap, mutación libre de variables locales externas y ejecución exacta de `defer`/`Drop` ante `break`, `next`, `return` y `try`."
          },
          {
            type: "h3",
            text: "Secuencia Propia: Implementa `each` Una Vez y Obtén 19 Métodos Gratis"
          },
          {
            type: "code",
            lang: "dm",
            title: "fibonacci_enumerable.dm",
            code: "module FibIterDemo\nimport std.prelude\nimport std.col.iter\n\nstruct FibonacciIter\n  a: Int64\n  b: Int64\n  restantes: Int64\nend\n\nimpl FibonacciIter\n  pub def take_n(n: Int64) -> FibonacciIter\n    FibonacciIter.new(a: 0, b: 1, restantes: n)\n  end\n\n  pub def next! -> Option[Int64]\n    return None if @restantes <= 0\n    val = @a\n    nxt = @a + @b\n    @a = @b\n    @b = nxt\n    @restantes -= 1\n    Some(val)\n  end\nend\n\nimpl Iterator[Int64] for FibonacciIter\nend\n\nimpl Enumerable[Int64] for FibonacciIter\n  pub def each\n    while true\n      if v = next!\n        yield v\n      else\n        break\n      end\n    end\n  end\nend\n\ndef main\n  # Los 19 métodos de `Enumerable[Int64]` están listos con bloques inline 0-GC\n  pares = FibonacciIter.take_n(12).select { |x| x % 2 == 0 }\n  suma  = FibonacciIter.take_n(10).reduce(0) { |acc, x| acc + x }\n  mayor = FibonacciIter.take_n(8).max_by { |x| x }\n  puts \"pares=#{pares.size} suma=#{suma} mayor=#{mayor ?? 0}\"\nend"
          },
          {
            type: "h3",
            text: "Pipelines Perezosos Sin Alocaciones (`std.col.iter`)"
          },
          {
            type: "p",
            text: "Encadena `drop_iter`, `step_by`, `take_iter`, `zip_iter` y `enumerate` para transformar flujos en memoria constante de stack, alocando solo si decides materializar al final:"
          },
          {
            type: "code",
            lang: "dm",
            title: "pipeline_perezoso.dm",
            code: "module PipelinePerezosoDemo\nimport std.prelude\nimport std.col.iter\n\ndef main\n  # Cero `Array` intermedios entre drop -> step -> take\n  pipeline = iter.range_iter(1, 100)\n    .drop_iter(10)\n    .step_by(3)\n    .take_iter(5)\n\n  # Pliega de forma perezosa en O(1) de memoria\n  suma_cuadrados = pipeline.reduce(0) { |acc, x| acc + x * x }\n  puts \"suma_cuadrados=#{suma_cuadrados}\"\nend"
          },
          {
            type: "table",
            caption: "Los 19 métodos por defecto heredados de `Enumerable[T]` (`std/col/iter.dm`)",
            headers: ["Categoría", "Métodos y firmas", "Comportamiento"],
            rows: [
              [
                "**Transformar y filtrar**",
                "`map[U] -> Array[U]`, `flat_map[U] -> Array[U]`, `select -> Array[T]`, `reject -> Array[T]`",
                "Transforma, aplana, conserva o descarta elementos usando un bloque `yield(x)` inlined."
              ],
              [
                "**Plegar y agregar**",
                "`reduce[A](init: A) -> A`, `inject[A](init: A) -> A`, `count -> Int64`, `count_if -> Int64`",
                "Acumula valores o cuenta elementos totales / coincidentes sin arreglos intermedios."
              ],
              [
                "**Búsqueda y predicados**",
                "`first -> Option[T]`, `find -> Option[T]`, `any? -> Bool`, `all? -> Bool`, `none? -> Bool`",
                "Cortocircuitan en cuanto la respuesta queda determinada."
              ],
              [
                "**Extremos**",
                "`min_by[K: Comparable] -> Option[T]`, `max_by[K: Comparable] -> Option[T]`",
                "Encuentra el elemento con la clave mínima o máxima según `Comparable`."
              ],
              [
                "**Recorte e indexado**",
                "`take(n: Int64) -> Array[T]`, `drop(n: Int64) -> Array[T]`, `each_with_index`, `to_a -> Array[T]`",
                "Toma u omite cantidades, itera con índice `Int64` base 0 o materializa en `Array[T]`."
              ]
            ]
          },
          {
            type: "table",
            caption: "Iteradores base y adaptadores perezosos zero-alloc en `std.col.iter`",
            headers: ["Adaptador", "Constructor / Método encadenable", "Qué emite"],
            rows: [
              ["`RangeIter`", "`iter.range_iter(a, b)` / `range_iter_step(a, b, s)`", "Enteros en rango semiabierto `[a, b)` con paso positivo o negativo."],
              ["`ArrayIter[T]`", "`iter.array_iter(arr)`", "Elementos con `next!`, `peek`, `remaining` y `reset!`."],
              ["`TakeIter` / `DropIter`", "`it.take_iter(n)` / `it.drop_iter(n)`", "Se detiene tras `n` elementos o salta los primeros `n` perezosamente."],
              ["`StepByIter`", "`it.step_by(s)`", "Emite 1 de cada `s` elementos."],
              ["`ZipIter`", "`iter.zip_iter(ia, ib)`", "Empareja `(A, B)` hasta que uno de los iteradores se agote."],
              ["`EnumerateIter`", "`it.enumerate`", "Emite pares `(índice: Int64, valor: T)`."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.7 Composición y Despacho
      // -----------------------------------------------------------------------
      {
        id: "composicion-sin-herencia",
        title: "Composición y Despacho (`via @field`, `delegate`, `enum via variants`, `any Trait`)",
        blocks: [
          {
            type: "concept",
            why: "Heredar de una clase base solo para reutilizar dos campos o guardar elementos mezclados introduce vtables ocultas, boxing en heap y acoplamiento rígido.",
            when: "Elige `via @field` / `delegate` para reutilizar comportamiento de un campo interno; elige `enum ... via variants` para un conjunto cerrado de tipos (AST, nodos UI, paquetes); reserva `any Trait` únicamente para plugins abiertos y extensibles en runtime.",
            how: "Los primeros tres mecanismos generan reenvío estático o un `match` exhaustivo con cero heap y cero vtable; `any Trait` opta explícitamente por despacho dinámico solo donde lo pides."
          },
          {
            type: "h3",
            text: "1. Reutilización Sin Herencia: `via @field` y `delegate`"
          },
          {
            type: "code",
            lang: "dm",
            title: "composicion_via_delegate.dm",
            code: "trait Timestamped\n  def created_at -> Int64\n  def touch!(now: Int64)\nend\n\nstruct AuditInfo\n  created_at: Int64\n  updated_at: Int64\nend\n\nimpl Timestamped for AuditInfo\n  pub def created_at -> Int64 = @created_at\n  pub def touch!(now: Int64) = (@updated_at = now)\nend\n\nstruct Button\n  label: String\n  audit: AuditInfo\n  logger: Logger\nend\n\n# Delega un trait entero a `@audit` en 1 línea (0 herencia, 0 sobrecoste)\nimpl Timestamped for Button via @audit\n\nimpl Button\n  # Delega métodos puntuales a `@logger`\n  delegate :info, :warn to: @logger\nend"
          },
          {
            type: "h3",
            text: "2. Conjuntos Cerrados Heterogéneos: `enum ... via variants` (Cero Heap, Cero Vtable)"
          },
          {
            type: "code",
            lang: "dm",
            title: "suma_cerrada_variants.dm",
            code: "trait Drawable\n  def draw(mut canvas: Canvas)\nend\n\n# Conjunto cerrado de widgets: tamaño conocido en stack y `match` exhaustivo automático\nenum UiElement = Button | Label | Divider\nimpl Drawable for UiElement via variants\n\ndef render_panel(items: Array[UiElement], mut canvas: Canvas)\n  for el in items\n    el.draw(mut canvas)  # Despacho estático por variante: 0 boxing, 0 vtable\n  end\nend"
          },
          {
            type: "h3",
            text: "3. Colecciones Abiertas y Extensibles: `any Trait` Explícito"
          },
          {
            type: "code",
            lang: "dm",
            title: "dinamico_abierto_any.dm",
            code: "trait Plugin\n  def name -> StrView\n  def run!(mut ctx: Context)\n  # Un método estático que devuelve `Self` NO bloquea usar `any Plugin` para `name` y `run!`\n  def clone_self -> Self\nend\n\n# Usa `any Trait` solo cuando módulos externos puedan añadir implementaciones nuevas\ndef ejecutar_plugins(plugins: Array[any Plugin], mut ctx: Context)\n  for p in plugins\n    p.run!(mut ctx)\n  end\nend"
          },
          {
            type: "table",
            caption: "Guía de decisión: ¿qué mecanismo de polimorfismo elegir?",
            headers: ["Mecanismo", "Coste runtime", "Cuándo elegirlo"],
            rows: [
              ["`def f[T: Trait](x: T)` / `x: Trait`", "**0** *(monomorfizado + inline)*", "Opción por defecto (90% del código): máxima velocidad y optimización LLVM."],
              ["`impl Trait for S via @campo`", "**0** *(reenvío estático)*", "Reutilizar un trait ya implementado en un campo interno (auditoría, métricas, flujos)."],
              ["`delegate :m1, :m2 to: @campo`", "**0** *(reenvío estático)*", "Exponer métodos concretos de un componente interno (fachadas, loggers)."],
              ["`enum E = A | B` + `impl T for E via variants`", "**0 heap, 0 vtable**", "Conjunto cerrado conocido en compilación (AST, nodos UI, tramas de protocolo)."],
              ["`any Trait` / `Array[any Trait]`", "Despacho dinámico", "Registros de plugins abiertos o colecciones heterogéneas compiladas por separado."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 4.8 Extensiones Léxicas (extend y using)
      // -----------------------------------------------------------------------
      {
        id: "extend-lexico",
        title: "Extensiones Léxicas (`extend` y `using`)",
        blocks: [
          {
            type: "concept",
            why: "Funciones auxiliares como `duration_from_ms(250)` o `megabytes(16)` recargan la lectura, mientras que el *monkey-patching* global (como en Ruby clásico) provoca colisiones silenciosas entre librerías.",
            when: "Usa `extend Tipo` para unidades de dominio legibles (`.ms`, `.seconds`, `.kb`, `.porciento_de`) o predicados fluidos sobre texto (`extend StrView`, que también se despacha automáticamente en `String`).",
            how: "Las extensiones son **100% estáticas y léxicas**: solo existen dentro de su módulo o donde se activan explícitamente con `import` o `using`, compilándose como llamadas directas sin coste."
          },
          {
            type: "table",
            caption: "Extensiones léxicas incluidas en la librería estándar",
            headers: ["Módulo", "Tipo extendido", "Métodos clave", "`no_alloc`"],
            rows: [
              ["`std.os.time`", "`Int64`", "`.ns`, `.us`, `.ms`, `.sec`/`.seconds`, `.min`/`.minutes`, `.hour`/`.hours`, `.day`/`.days` → `Duration`", "No *(reloj/formato)*"],
              ["`std.core.mem`", "`Int64`, `UInt64`", "`.kb`, `.mb`, `.gb` → bytes (`Int64` / `UInt64`)", "**Sí (100% `no_alloc`)**"],
              ["`std.text.string`", "`StrView` *(+ `String`)*", "29 utilidades de texto (`.trim`, `.starts_with?`, `.split_once`, `.to_i64`, etc.)", "No"],
              ["`std.text.unicode`", "`StrView` *(+ `String`)*", "8 utilidades Unicode (escalares UTF-8, case folding, NFC/NFD, grafemas UAX #29)", "No"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "extend_lexico.dm",
            code: "module ExtendDemo\nimport std.os.time\nimport std.core.mem\n\n# Extensiones aisladas en un módulo: invisibles fuera salvo que se active `using`\nmodule UnidadesDominio\n  extend Int64\n    pub def porciento_de(total: Int64) -> Int64 = (total * self) / 100\n    pub def clamped(lo: Int64, hi: Int64) -> Int64\n      if self < lo then lo elsif self > hi then hi else self end\n    end\n  end\n\n  # Extender `StrView` funciona automáticamente también sobre `String` owned\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\nusing UnidadesDominio\n\ndef main\n  timeout  = 5.seconds             # De `std.os.time`\n  backoff  = 250.ms\n  buf_size = 64.kb                 # De `std.core.mem` (no_alloc)\n  quota    = 2_u64.gb\n\n  iva      = 21.porciento_de(1_000) # => 210 (de `UnidadesDominio`)\n  nivel    = 150.clamped(0, 100)    # => 100\n  vacio    = (\"   \").blank?         # => true\n\n  puts \"timeout=#{timeout.humanize} backoff=#{backoff.as_ms}ms buf=#{buf_size} quota=#{quota}\"\n  puts \"iva=#{iva} nivel=#{nivel} vacio=#{vacio}\"\nend"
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
    title: "Seguridad de Memoria en 5 Capas: MVS, RAII, Vistas, Regiones, Pools, Concurrencia y `no_alloc`",
    shortTitle: "Memoria MVS y no_alloc",
    level: "Intermedio",
    readMinutes: 20,
    cardSummary:
      "Logra seguridad total de memoria y ausencia de data races sin recolector de basura ni anotaciones de lifetime mediante cinco capas componibles: propiedad por valor, vistas de segunda clase, regiones léxicas, pools generacionales, concurrencia estructurada y no_alloc.",
    summary:
      "Cómo Demantoid garantiza seguridad total de memoria y ausencia de data races sin Garbage Collector y sin anotaciones de lifetime `<'a>`: las 5 capas de Mutable Value Semantics (propiedad/RAII, vistas de 2ª clase, regiones léxicas, pools generacionales y concurrencia estructurada), más modo bare-metal `no_alloc` y las 6 arquitecturas soportadas.",
    badges: ["MVS 5 Capas", "RAII Drop", "Vistas 2ª Clase", "task_scope", "no_alloc"],
    sections: [
      // -----------------------------------------------------------------------
      // 5.1 Por Qué MVS
      // -----------------------------------------------------------------------
      {
        id: "por-que-mvs",
        title: "¿Por Qué MVS? Seguridad de Memoria Sin GC ni Lifetimes `<'a>`",
        blocks: [
          {
            type: "concept",
            why: "Los lenguajes de sistemas tradicionalmente obligan a elegir entre tres compromisos: punteros manuales en C/C++ propensos a *use-after-free*, un Garbage Collector con pausas y sobrecarga de RAM, o anotaciones de lifetime `<'a>` que se propagan por structs y traits.",
            when: "MVS está siempre activo en todo programa Demantoid: empieza con la Capa 1 por defecto y sube a las Capas 2–5 o `no_alloc` solo cuando tu patrón concreto (parseo zero-copy, arenas por fase, grafos cíclicos, hilos OS o bare-metal) lo requiera.",
            how: "Tres reglas locales eliminan `<'a>` por completo: los structs persistentes siempre son dueños de sus campos, las mutaciones (`mut`) jamás hacen aliasing y las vistas prestadas (`StrView`, `Bytes`, `view struct`) son de segunda clase y nunca pueden escapar."
          },
          {
            type: "table",
            caption: "Arquitectura de seguridad de memoria en 5 capas + bare-metal `no_alloc`",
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
                "Parseo y slicing *zero-copy* sobre buffers y cadenas.",
                "**0** *(16B/8B en registros)*",
                "*Dangling pointers* y anotaciones `<'a>` en structs/firmas."
              ],
              [
                "**Capa 3 · Regiones Léxicas**",
                "`region do |arena| ... end`",
                "Alocaciones temporales por fase (request HTTP, fotograma, AST).",
                "Bump O(1) + liberación O(1)",
                "Fragmentación del heap y miles de `free()` individuales."
              ],
              [
                "**Capa 4 · Pools Generacionales**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*",
                "Grafos cíclicos, árboles con enlace al padre y escenas UI.",
                "Contiguo en caché + chequeo gen",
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
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*` (7 módulos)",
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

      // -----------------------------------------------------------------------
      // 5.2 Capa 1: Propiedad, mut, take, uses y RAII
      // -----------------------------------------------------------------------
      {
        id: "capa1-propiedad-raii",
        title: "Capa 1: Propiedad por Valor, Exclusividad `mut`, `take`, `uses` y RAII",
        blocks: [
          {
            type: "concept",
            why: "El aliasing oculto entre dos referencias mutables causa invalidación de iteradores, invariantes rotas e impide optimizaciones; liberar recursos manualmente con `free()`/`close()` produce fugas en retornos tempranos.",
            when: "Cada firma de función y recurso local usa la Capa 1: lectura por defecto (`x: T`), mutación exclusiva (`mut x: T`), transferencia de propiedad (`take x: T`), acceso parcial a campos (`uses(...)`) y limpieza determinista con `impl Drop` o `defer`.",
            how: "Cada valor no-`Copy` tiene exactamente un dueño. `dm check` impide el aliasing en argumentos `mut`, rechaza el uso tras `take` e inserta llamadas deterministas `drop!` en orden LIFO al salir de cada bloque — incluidos `return` y `try`."
          },
          {
            type: "table",
            caption: "Los 4 modos de paso de parámetros en MVS",
            headers: ["Modo", "Sintaxis", "Semántica", "Garantía del compilador (`dm check`)"],
            rows: [
              ["**Préstamo inmutable** *(defecto)*", "`def leer(x: T)`", "Acceso solo lectura durante la llamada; **0 copias, 0 moves**.", "No puedes mutar `x` ni transferirlo con `take`."],
              ["**Préstamo mutable exclusivo**", "`def editar!(mut x: T)`", "Modifica `x` *in-place*; exige escribir `mut` también al llamar.", "**Regla 3 MVS:** prohíbe pasar `mut a` dos veces o mezclar `mut a` con otra referencia a `a`."],
              ["**Transferencia de propiedad**", "`def consumir(take x: T)`", "Transfiere el dueño al llamado; exige `take` explícito al llamar.", "Impide usar `x` después (*0 use-after-move*) y garantiza exactamente 1 `drop!`."],
              ["**Préstamo parcial de campos**", "`def aplicar(uses(@cfg, mut @out))`", "Declara qué campos del receptor lee o muta un método.", "Permite llamar al método mientras mutas un campo disjunto de `self`."]
            ]
          },
          {
            type: "h3",
            text: "RAII Determinista (`Drop`), `defer` y `take` Explícito"
          },
          {
            type: "code",
            lang: "dm",
            title: "capa1_raii_take.dm",
            code: "struct Recurso\n  id: Int64\n  nombre: String\nend\n\nimpl Drop for Recurso\n  def drop!\n    puts \"  [drop!] liberando ##{@id} (#{@nombre})\"\n  end\nend\n\ndef consumir(take r: Recurso) -> Int64\n  puts \"  [consumir] dueño exclusivo de ##{r.id}\"\n  r.id\n  # `r.drop!` corre aquí exactamente una vez (cero double-drop)\nend\n\ndef demo_raii\n  r1 = Recurso.new(id: 1, nombre: \"externo\".to_string)\n  r2 = Recurso.new(id: 2, nombre: \"movido\".to_string)\n  defer { puts \"  [defer] corre en orden LIFO antes del drop de r1\" }\n\n  if true\n    _a = Recurso.new(id: 3, nombre: \"interno_a\".to_string)\n    _b = Recurso.new(id: 4, nombre: \"interno_b\".to_string)\n    # Al salir del `if`: primero cae #4 y luego #3\n  end\n\n  _ = consumir(take r2)  # Propiedad movida; #2 ya fue destruido en `consumir`\n  puts \"r1 sigue vivo: ##{r1.id}\"\n  # Al salir de `demo_raii`: corre `defer` y luego `r1.drop!`\nend"
          },
          {
            type: "h3",
            text: "Préstamo Parcial de Campos con `uses(...)`"
          },
          {
            type: "p",
            text: "Cuando un método solo lee `@escala` mientras un bucle actualiza elementos de `@valores`, anotar `uses(@escala)` demuestra al compilador que ambos campos son disjuntos:"
          },
          {
            type: "code",
            lang: "dm",
            title: "capa1_uses_campos.dm",
            code: "struct Escena\n  escala: Float64\n  valores: Array[Float64]\nend\n\nimpl Escena\n  pub def aplicar_escala(uses(@escala), mut v: Float64)\n    v = v * @escala\n  end\n\n  pub def escalar_todos!\n    n = @valores.size.to_i64\n    for i in 0...n\n      val = @valores[i]\n      aplicar_escala(mut val)  # Seguro: `@escala` es disjunto de `@valores`\n      @valores[i] = val\n    end\n  end\nend"
          },
          {
            type: "p",
            text: "Si violas la exclusividad `mut`, usas un valor tras `take` o intentas mutar un campo declarado solo lectura en `uses(...)`, `dm check` lo rechaza de inmediato:"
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

      // -----------------------------------------------------------------------
      // 5.3 Capa 2: Vistas de Segunda Clase y ABI de Texto
      // -----------------------------------------------------------------------
      {
        id: "capa2-vistas-segunda-clase",
        title: "Capa 2: Vistas de Segunda Clase (`StrView`, `Bytes`, `view struct`) y ABI de Texto",
        blocks: [
          {
            type: "concept",
            why: "Clonar cadenas o arreglos de bytes solo para parsear una cabecera o cortar una línea de log desperdicia alocaciones, pero guardar punteros prestados en structs persistentes causa *dangling pointers* salvo que llenes el código de `<'a>`.",
            when: "Recibe `StrView` o `Bytes` en parámetros de solo lectura, agrupa campos parseados *zero-copy* en un `view struct` y usa `mut String` (con SSO inline + COW) para construir o persistir texto.",
            how: "Las vistas son **de segunda clase**: `dm check` prohíbe guardarlas en structs persistentes (Regla 1) y prohíbe devolver una vista que apunte a un local destruido al retornar (Regla 2), ofreciendo *zero-copy* seguro sin `<'a>`."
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
                "4 estados COW + **SSO inline** hasta **23 B** (64-bit) / **11 B** (32-bit) con 0 `malloc`; `.rodata` Static; ARC Heap (`.clone` O(1)); Region; mutadores (`String.new`, `String.with_capacity`, `<<`, `push!`, `clear!`, `reserve!`, `truncate!`); `\\0` gratuito (`String.as_cstr -> ffi.CStr`); coacciona a `StrView`."
              ],
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "Vista 2ª clase (`Copy`)",
                "Slice UTF-8 inmutable (0 alocaciones); `s[a...b]` / `.slice_bytes(a, b)`; `.find`/`.rfind`; `extend StrView` se despacha también sobre `String`; búsqueda heterogénea en `Map[String, V]`."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "Vista 2ª clase (`Copy`)",
                "Slice inmutable de bytes crudos `UInt8`; ideal para parsers de red, criptografía y protocolos binarios `no_alloc`."
              ],
              [
                "`ffi.CStr`",
                "**8 B / 4 B** `const char *`",
                "Puntero FFI (`Copy`)",
                "Estrictamente para C FFI (`std.os.ffi`). Usa `String.as_cstr` (O(1), `\\0` garantizado); convierte `StrView` con `.to_string.as_cstr`."
              ]
            ]
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Regla 1 de MVS (sin vistas persistentes):** un `struct` normal nunca puede contener campos `StrView`, `Bytes` ni `view struct`. Usa `view struct` para resultados de parseo en stack, o guarda `String`, offsets `Range[Size]` o `Handle[T]` en structs persistentes.",
              "**Regla 2 de MVS (prohibición de escape de vistas locales):** una función puede devolver una vista derivada de uno de sus parámetros (`raw.trim`), pero nunca una vista que apunte a una variable local destruida al salir."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa2_vistas_zero_copy.dm",
            code: "# `view struct`: agregado de vistas zero-copy acotado al stack (cero `<'a>`)\nview struct LineaLog\n  nivel: StrView\n  mensaje: StrView\nend\n\n# Válido (Regla 2): las vistas devueltas derivan directamente del parámetro `raw`\ndef parsear_linea(raw: StrView) -> LineaLog?\n  nivel, msg = raw.split_once(':') or return nil\n  Some(LineaLog.new(nivel: nivel.trim, mensaje: msg.trim))\nend\n\n# `mut String` owned: construye in-place con SSO/COW y se devuelve directo\ndef formatear_evento(nivel: StrView, detalle: StrView) -> String\n  mut out = String.with_capacity(64)\n  out << \"[\" << nivel << \"] \" << detalle\n  out\nend\n\ndef demo_vistas\n  linea_owned = \"WARN: latencia elevada en nodo-3\".to_string\n  # Coerción automática `String -> StrView` (0 copias)\n  if parsed = parsear_linea(linea_owned)\n    puts formatear_evento(parsed.nivel, parsed.mensaje)\n  end\nend"
          },
          {
            type: "compare",
            leftTitle: "vistas_violadas.dm (inválido)",
            leftLang: "dm",
            leftCode: "# Violación Regla 1: `struct` persistente guardando `StrView`\nstruct UsuarioInvalido\n  nombre: StrView\n  edad: Int64\nend\n\n# Violación Regla 2: escapar vista de una variable local\ndef escapar_vista -> StrView\n  mut local = String.new\n  local.push!(\"temporal\")\n  local[0...4]  # `local` se libera al salir -> dangling view!\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check vistas_violadas.dm\nerror: persistent struct `UsuarioInvalido` cannot store second-class view field `nombre` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `UsuarioInvalido` as `view struct`\n  --> vistas_violadas.dm:3:3\n   |\n  3|   nombre: StrView\n   |   ^^^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> vistas_violadas.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.4 Capa 3: Regiones Léxicas
      // -----------------------------------------------------------------------
      {
        id: "capa3-regiones",
        title: "Capa 3: Regiones Léxicas (`region do |arena| ... end`)",
        blocks: [
          {
            type: "concept",
            why: "Los programas organizados en fases (atender un request HTTP, renderizar un fotograma, compilar un archivo) desperdician ciclos y fragmentan el heap si reservan y liberan cientos de cadenas efímeras una por una.",
            when: "Envuelve una fase bien delimitada en `region do |arena| ... end` cuando múltiples cadenas temporales compartan exactamente la misma vida útil y puedan descartarse en bloque.",
            how: "`arena.alloc_string(...)` avanza un puntero lineal contiguo en O(1) con excelente localidad de caché L1/L2; al salir del bloque (incluso por `return` o `try`), toda la arena se libera en un único paso O(1)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Alocación *bump* O(1):** `arena.alloc_string(...)` avanza un cursor lineal sin contención del allocator general.",
              "**Telemetría en vivo:** `arena.used` informa los bytes consumidos dentro de la región activa.",
              "**Liberación masiva determinista O(1):** al llegar a `end` toda la memoria temporal se recupera de golpe sin pausas de GC."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "capa3_region_fase.dm",
            code: "def procesar_peticion(id: Int64, ruta: StrView) -> Int64\n  bytes_fase: UInt64 = 0_u64\n\n  region do |arena|\n    # Todas las cadenas temporales comparten la fase léxica del request\n    tag      = arena.alloc_string(\"req-#{id}:#{ruta}\")\n    cabecera = arena.alloc_string(\"X-Trace: #{tag}\")\n    bytes_fase = arena.used\n    puts \"[region] #{cabecera} (used=#{bytes_fase}B)\"\n  end  # Toda la arena se libera deterministamente aquí en O(1)\n\n  bytes_fase.to_i64\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "¿Necesitas una arena *bump* sin heap en modo `no_alloc`?",
            text: "Para código bare-metal donde incluso `region` está prohibido, `std.core.mem` provee `BumpArena256` (respaldada por `FixedArray[UInt8, 256]` en stack) con alineación verificada `alloc_aligned!` y borrado seguro `reset_secure!`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.5 Capa 4: Pools Generacionales
      // -----------------------------------------------------------------------
      {
        id: "capa4-pools-generacionales",
        title: "Capa 4: Pools Generacionales (`Pool[T]` + `Handle[T]`)",
        blocks: [
          {
            type: "concept",
            why: "La propiedad en árbol (Capa 1) no puede expresar grafos dirigidos con ciclos, estructuras doblemente enlazadas ni árboles UI con enlace al padre — mientras que `Rc<RefCell<T>>` fuga ciclos y dispersa nodos por el heap.",
            when: "Usa `Pool[T]` + `Handle[T]` para grafos, ASTs con referencias cruzadas, entidades de juegos o árboles de escena donde varios nodos necesiten referenciarse sin ser dueños entre sí.",
            how: "`Pool[T]` guarda todos los nodos en un arreglo contiguo con limpieza RAII. Cada `Handle[T]` es un par `Copy` de 8 bytes `(índice: UInt32, generación: UInt32)`: borrar un nodo incrementa la generación del slot para que `pool.contains?(h)` detecte handles obsoletos en O(1) sin fallos ABA."
          },
          {
            type: "code",
            lang: "dm",
            title: "capa4_grafo_pool.dm",
            code: "struct NodoGrafo\n  etiqueta: String\n  vecinos: Array[Handle[NodoGrafo]]\nend\n\ndef demo_grafo_con_ciclos\n  grafo = Pool[NodoGrafo].new\n\n  # Inserciones O(1) que devuelven handles generacionales `Copy` de 8 bytes\n  api  = grafo.insert!(NodoGrafo.new(etiqueta: \"API\".to_string, vecinos: []))\n  auth = grafo.insert!(NodoGrafo.new(etiqueta: \"Auth\".to_string, vecinos: []))\n  db   = grafo.insert!(NodoGrafo.new(etiqueta: \"DB\".to_string, vecinos: []))\n\n  # Aristas cíclicas: API -> Auth -> DB -> API (0 ciclos de memoria, 0 `<'a>`)\n  grafo[api].vecinos.push!(auth)\n  grafo[auth].vecinos.push!(db)\n  grafo[db].vecinos.push!(api)\n\n  # Borrado O(1): incrementa de inmediato la generación del slot\n  grafo.remove!(auth)\n\n  for h in grafo[api].vecinos\n    if grafo.contains?(h)\n      puts \"Vecino vivo: #{grafo[h].etiqueta}\"\n    else\n      puts \"Handle obsoleto detectado con seguridad (generación distinta)\"\n    end\n  end\n  # Al salir del alcance, `grafo` libera todos los nodos y sus Strings vía RAII\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.6 Capa 5: Concurrencia Estructurada y std.sync.*
      // -----------------------------------------------------------------------
      {
        id: "capa5-concurrencia-sincronizacion",
        title: "Capa 5: Concurrencia Estructurada (`task_scope`) y `std.sync.*`",
        blocks: [
          {
            type: "concept",
            why: "Los hilos desacoplados en segundo plano pueden sobrevivir a las variables locales que capturan, quedar huérfanos tras retornos tempranos y provocar *data races* silenciosos sobre estado compartido.",
            when: "Usa `task_scope do |s| ... end` para paralelismo CPU fork-join, `Channel[T]` para paso de mensajes, `AtomicI64`/`Locked[T]`/`OnceCell[T]` para estado compartido y `std.sync.reactor` (`PollSet`, `TimerQueue`, `CancelToken`) para bucles de eventos I/O.",
            how: "Cada `s.spawn { ... }` corre en un hilo nativo del SO (`pthreads`) acotado al `task_scope` léxico: cualquier tarea no unida explícitamente se espera de forma automática antes de abandonar el bloque, y todas las primitivas se liberan con RAII `Drop`."
          },
          {
            type: "table",
            caption: "Primitivas de concurrencia y sincronización en `std.sync.*`",
            headers: ["Primitiva", "Módulo", "Cuándo usarla"],
            rows: [
              ["`task_scope` + `s.spawn` / `.join`", "Lenguaje *(pthreads)*", "Paralelismo estructurado fork-join con auto-join garantizado al salir del bloque."],
              ["`Channel[T]` / `ChannelI64` / `ChannelStr`", "`std.sync.channel`", "Colas MPMC thread-safe acotadas o no acotadas con RAII `Drop`."],
              ["`Mutex` / `RwLock` / `Condvar` / `Barrier` / `Semaphore`", "`std.sync.mutex`", "Locks POSIX, múltiples lectores, esperas con timeout, barreras generacionales y permisos."],
              ["`Locked[T: Clone]` / `OnceCell[T: Clone]`", "`std.sync.mutex`", "Valores compartidos bajo mutex (`get_copy`, `set!`, `swap!`) e inicialización única segura."],
              ["`AtomicI64` / `AtomicBool` / `fence!`", "`std.sync.atomic`", "Atómicos hardware C11 sin locks (`RELAXED`, `ACQUIRE`, `RELEASE`, `ACQ_REL`, `SEQ_CST`)."],
              ["`PollSet` + `TimerQueue` + `CancelToken`", "`std.sync.reactor`", "Reactor `poll(2)` multi-FD, temporizadores min-heap O(log N) y cancelación cooperativa atómica."]
            ]
          },
          {
            type: "h3",
            text: "Ejemplo 1: Productor-Consumidor con `task_scope`, `Channel[T]`, `AtomicI64` y `Locked[T]`"
          },
          {
            type: "code",
            lang: "dm",
            title: "capa5_productor_consumidor.dm",
            code: "module ConcurrenciaDemo\nimport std.prelude\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.atomic\nimport std.sync.reactor\n\ndef demo_productor_consumidor\n  ch         = Channel[Int64].bounded(8)\n  procesados = AtomicI64.new(0)\n  ultimo     = Locked[String].new(take \"ninguno\".to_string)\n  config     = OnceCell[String].new\n  cancel     = CancelToken.new\n\n  suma_total = task_scope do |s|\n    prod = s.spawn do\n      _ = config.get_or_init!(take \"v1-prod\".to_string)\n      for i in 1..5\n        break if cancel.cancelled?\n        _ = ch.send!(take i)\n      end\n      ch.close!\n      5\n    end\n\n    cons = s.spawn do\n      acc = 0\n      while true\n        if v = ch.recv!\n          acc += v\n          procesados.fetch_add!(1)\n          ultimo.set!(take \"item-#{v}\")\n        else\n          break\n        end\n      end\n      acc\n    end\n\n    _ = prod.join\n    cons.join\n  end  # Todos los hilos unidos; `ch`, `procesados`, `ultimo`, `config`, `cancel` se liberan vía RAII\n\n  cfg_val = config.get ?? \"n/a\".to_string\n  puts \"suma=#{suma_total} procesados=#{procesados.load} ultimo=#{ultimo.get_copy} cfg=#{cfg_val}\"\nend"
          },
          {
            type: "h3",
            text: "Ejemplo 2: Reactor I/O Orientado a Eventos (`PollSet` + `TimerQueue` + `CancelToken`)"
          },
          {
            type: "code",
            lang: "dm",
            title: "capa5_reactor_timers.dm",
            code: "import std.sync.reactor\n\ndef ciclo_reactor(fd_socket: Int32, cancel: CancelToken)\n  poller = PollSet.new\n  poller.register!(fd_socket, POLL_IN)\n\n  timers = TimerQueue.new\n  _ = timers.schedule_after_ms!(250)\n\n  while !cancel.cancelled?\n    wait_ms = reactor.effective_timeout_ms(1_000, timers.next_deadline_ms)\n    if eventos = poller.poll!(wait_ms)\n      for ev in eventos\n        puts \"FD #{ev.fd} listo para lectura\" if ev.readable?\n      end\n    end\n    for tid in timers.pop_expired!\n      puts \"Timer ##{tid} vencido\"\n    end\n  end\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 5.7 Modo Bare-Metal no_alloc y 6 Arquitecturas
      // -----------------------------------------------------------------------
      {
        id: "modo-no-alloc-y-targets",
        title: "Modo Bare-Metal `no_alloc` y 6 Arquitecturas Objetivo",
        blocks: [
          {
            type: "concept",
            why: "En kernels de SO, rutinas de interrupción (IRQ), audio DSP, microcontroladores y Wasm32 sin allocator, una sola llamada oculta a `malloc` —como una interpolación accidental— puede colgar el sistema o romper la latencia en tiempo real.",
            when: "Añade `no_alloc` justo debajo de `module MiDriver` siempre que un módulo deba ejecutarse 100% en stack o memoria estática con cero alocación dinámica.",
            how: "`dm check` rechaza estáticamente todo constructor, mutador, interpolación o función que aloque en heap, y propaga `nofree`/`nosync` hacia LLVM 23 en las 6 arquitecturas de compilación cruzada."
          },
          {
            type: "table",
            caption: "Qué está permitido y qué está prohibido en un módulo `no_alloc`",
            headers: ["Permitido en `no_alloc` (0 heap)", "Prohibido en `no_alloc` (rechazado por `dm check`)"],
            rows: [
              ["Todos los escalares (`Int8..128`, `UInt8..128`, `Size`, `USize`, `Float16/32/64`, `Bool`, `Char`)", "`Array[T].new`, `.push!`, `.resize!`, `.map`, `.select`"],
              ["`FixedArray[T, N]`, `struct`, `enum`, `Option[T]`, `Result[T, E]`, tuplas", "`String.new`/mutadores/`clone`, concatenación dinámica e interpolación `\"#{expr}\"`"],
              ["Vistas de 2ª clase: `StrView`, `Bytes`, `ffi.CStr`, `view struct`, `view def`, literales `.rodata`", "`Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `Pool[T]`, literales `{ k => v }`"],
              ["Los **7 módulos de `std.core.*`** (`bits`, `checksum`, `cpu`, `endian`, `mem`, `mmio`, `simd`) y `std.math.decimal`", "`region do |arena|`, `Math.fmt_f64`, `Env.get`, `Ffi.string_from_ptr`"],
              ["Estructuras estáticas en `std.core.mem` (`RingBuf64/256`, `FixedPool64`, `BumpArena256`, `64.kb`) y `std.core.cpu` (`spin_hint`, `cycles`, `backoff_next`)", "Cualquier función o método inferido con alocación en heap"]
            ]
          },
          {
            type: "h3",
            text: "Ejemplo Válido `no_alloc` frente a Alocaciones Rechazadas"
          },
          {
            type: "code",
            lang: "dm",
            title: "no_alloc_backoff_crc.dm",
            code: "module SensorDriver\n  no_alloc\n\nimport std.core.cpu\nimport std.core.checksum\nimport std.core.mem\n\npub def esperar_listo(max_spins: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  t0 = cpu.cycles\n  while spins < max_spins\n    cpu.spin_pause(spins)\n    spins = cpu.backoff_next(spins, max_spins)\n  end\n  cpu.cycles - t0\nend\n\npub def crc_trama(trama: Bytes) -> UInt32\n  # Usa CRC32C hardware SSE4.2/ARMv8 vía `dispatch cpu` — 0 heap\n  checksum.crc32c(trama)\nend"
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
            type: "table",
            caption: "Los 6 targets de compilación cruzada en LLVM 23 (`dm build --target <arch>`)",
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
            code: "# Verificar contratos y compilar driver UART `no_alloc` para ARM32, RISC-V 64 y Wasm32\ndm verify examples/04_baremetal_uart_ringbuf.dm\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm32   -O2 --emit-obj -o uart_arm32.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target riscv64 -O2 --emit-obj -o uart_rv64.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target wasm32  -O2 --emit-obj -o uart.wasm.o"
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
          "`FixedArray[UInt8, 256]`, `StrView`, `Bytes`, `view struct` y los 7 módulos `std.core.*` (incluyendo `std.core.cpu` y `std.core.mem`)",
          "`m = Map[String, Int64].new`"
        ],
        answerIndex: 2,
        explanation:
          "En `no_alloc`, cualquier construcción o operación que aloque en heap (`String.new`/mutadores/`clone`, `Array`, `Map`, interpolación dinámica) es rechazada por `dm check`. En cambio, `FixedArray`, vistas `StrView`/`Bytes`, `view struct`, los 7 módulos `std.core.*` y `std.math.decimal` son 100% libres de heap."
      }
    ]
  }
];
