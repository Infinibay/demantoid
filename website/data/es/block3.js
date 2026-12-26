// Documentación Interactiva de Demantoid — Bloque 3: Seguridad de Memoria MVS en 5 Capas
// Capítulos 3.1 – 3.4:
//   - 3.1 (`mvs-ownership-raii`): Capa 1 — Propiedad MVS, mut/take/uses y RAII LIFO
//   - 3.2 (`second-class-views`): Capa 2 — Vistas de Segunda Clase (StrView, Bytes, view struct)
//   - 3.3 (`regions-and-pools`): Capas 3 y 4 — Regiones Léxicas, Pool[T]/Handle[T] y Shared[T]
//   - 3.4 (`no-alloc-and-dme`): Modo Bare-Metal no_alloc y el Motor de Memoria DME
// Cargado antes de website/data/es/guide.js

window.DEMANTOID_BLOCK3_ES = [
  // ===========================================================================
  // CAPÍTULO 3.1: CAPA 1 — PROPIEDAD MVS, mut/take/uses Y RAII LIFO
  // ===========================================================================
  {
    slug: "mvs-ownership-raii",
    part: "bloque-3",
    number: "3.1",
    title: "Capa 1: Propiedad MVS, `mut`/`take`/`uses` y RAII LIFO",
    shortTitle: "Propiedad MVS y RAII",
    level: "Intermedio",
    readMinutes: 14,
    cardSummary:
      "La Semántica de Valores Mutables (MVS) de Demantoid ofrece seguridad de memoria determinista sin GC ni lifetimes `<'a>`: `mut` exclusivo (-> LLVM `noalias`), `take` explícito, préstamos parciales `uses(@campo)` y RAII LIFO con `Drop` y `defer`.",
    summary:
      "Cómo Demantoid reemplaza el recolector de basura y las anotaciones virales `<'a>` con una arquitectura MVS de 5 capas. Cubre los 4 modos de paso de parámetros (`x: T`, `mut x: T`, `take x: T`, `uses(...)`), errores reales del compilador ante aliasing o mutabilidad proyectada, y limpieza determinista LIFO con `impl Drop` y `defer`.",
    badges: ["Capa 1 MVS", "mut / take / uses", "Cero <'a>", "RAII LIFO", "LLVM noalias"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.1.1 La Arquitectura MVS de 5 Capas (+ no_alloc)
      // -----------------------------------------------------------------------
      {
        id: "five-layer-architecture",
        title: "La Arquitectura MVS de 5 Capas (+ `no_alloc`)",
        blocks: [
          {
            type: "concept",
            why: "Los programadores de sistemas llevan décadas atrapados en un compromiso de tres vías: punteros manuales en C/C++ propensos a use-after-free y UB por aliasing, un Garbage Collector (Go/Java) con pausas de latencia y consumo extra de RAM, o anotaciones virales `<'a>` (Rust) que se propagan por structs, traits y closures.",
            when: "MVS está siempre activo en todo programa Demantoid. Usa la Capa 1 (propiedad por valor + RAII) por defecto y sube a las Capas 2–5 o `no_alloc` solo cuando tu patrón concreto—parsing zero-copy, arenas por petición, grafos cíclicos, concurrencia multinúcleo o bare metal—lo requiera.",
            how: "En lugar de rastrear grafos arbitrarios de referencias en el heap, Demantoid aplica tres reglas locales y decidibles: los structs persistentes siempre son dueños de sus campos, los parámetros `mut` nunca hacen aliasing y las vistas prestadas son valores de segunda clase en stack que jamás pueden escapar."
          },
          {
            type: "table",
            caption: "Arquitectura de seguridad de memoria MVS en 5 capas + modo bare-metal `no_alloc`",
            headers: ["Capa", "Primitivas", "Problema que resuelve", "Costo en runtime", "Qué elimina"],
            rows: [
              [
                "**Capa 1 · Propiedad + RAII**",
                "`x: T`, `mut x: T`, `take x: T`, `uses(@f)`, `impl Drop`, `defer`",
                "Ciclo de vida determinista de memoria, archivos, sockets y locks.",
                "**0** *(destrucción LIFO directa)*",
                "Fugas, double-free, use-after-move y aliasing mutable."
              ],
              [
                "**Capa 2 · Vistas de 2ª Clase**",
                "`StrView`, `Bytes`, `Slice[T]`, `view struct`, `view def`",
                "Parsing y slicing zero-copy sobre buffers y strings ([Cap. 3.2](#guide/second-class-views)).",
                "**0** *(16B/8B en registros)*",
                "Referencias colgantes y anotaciones `<'a>` en structs/firmas."
              ],
              [
                "**Capa 3 · Regiones Léxicas**",
                "`region do |arena| ... end`",
                "Reservas temporales por fase para peticiones, frames o pasadas de compilador ([Cap. 3.3](#guide/regions-and-pools)).",
                "Bump O(1) + liberación O(1)",
                "Fragmentación del heap y miles de llamadas individuales a `free()`."
              ],
              [
                "**Capa 4 · Pools Generacionales**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*, `Shared[T]`",
                "Grafos cíclicos, árboles con puntero al padre, ASTs y configs compartidas ([Cap. 3.3](#guide/regions-and-pools)).",
                "Contiguo en caché + check gen",
                "`Rc<RefCell<T>>`, ciclos de referencias y bugs ABA de handles obsoletos."
              ],
              [
                "**Capa 5 · Concurrencia Estructurada**",
                "`task_scope`, `Channel[T]`, `Locked[T]`, `AtomicI64`, `PollSet`",
                "Paralelismo real multinúcleo (`pthreads`) y reactores de eventos ([Cap. 4.1](#guide/concurrency-task-scope)).",
                "Hilos nativos + atómicos C11",
                "Hilos huérfanos y data races sobre variables locales."
              ],
              [
                "**Modo Bare-Metal**",
                "`no_alloc`, `FixedArray[T, N]`, 9 módulos stdlib `no_alloc`",
                "Kernels, drivers MMIO, IRQs, firmware embebido y Wasm32 ([Cap. 3.4](#guide/no-alloc-and-dme)).",
                "**0 heap** *(100% stack/estático)*",
                "Cualquier llamada oculta a `malloc`/`free` en tiempo de compilación."
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Efecto multiplicador en Verificación Formal y LLVM 23",
            text: "Como MVS garantiza en compilación que dos parámetros `mut` nunca apuntan a la misma memoria, el verificador formal nativo ([Cap. 5.1](#guide/formal-verification-1)) traduce las mutaciones a lógica funcional pura sin lógica de separación, y el backend ([Cap. 5.3](#guide/llvm-proof-optimization)) emite atributos LLVM `noalias`, `readonly` y `nonnull dereferenceable` directamente—desbloqueando promoción agresiva a registros y auto-vectorización."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.2 Modos de Paso de Parámetros
      // -----------------------------------------------------------------------
      {
        id: "parameter-passing-modes",
        title: "Modos de Paso de Parámetros: `x: T`, `mut x: T`, `take x: T` y `uses(...)`",
        blocks: [
          {
            type: "concept",
            why: "En C++, un parámetro `T&` oculta la mutación en el punto de llamada y puede hacer aliasing silencioso con otra referencia. En Go, pasar un puntero comparte estado mutable sin exclusividad. Demantoid hace explícito cada efecto de flujo de datos tanto en la firma como en la llamada.",
            when: "Usa `x: T` por defecto para lectura, `mut x: T` para mutación exclusiva in-place, `take x: T` para transferir propiedad a un contenedor o consumidor, y `uses(@campo)` / `uses(mut @campo)` cuando un método solo accede a un subconjunto de campos de `self`.",
            how: "`dm check` verifica la no-aliasing localmente en cada llamada (Regla MVS 3), rechaza mutaciones proyectadas desde parámetros inmutables y rastrea variables movidas tras `take`."
          },
          {
            type: "table",
            caption: "Los 4 modos de paso de parámetros en la Capa 1",
            headers: ["Modo", "Declaración y Llamada", "Semántica y Codegen", "Garantía en Compilación (`dm check`)"],
            rows: [
              [
                "**Préstamo inmutable** *(por defecto)*",
                "`def read(x: T)`<br>`read(val)`",
                "Solo lectura durante la llamada; **0 copias, 0 movimientos** (`readonly` en LLVM).",
                "Impide mutar `x`, proyectar `mut x.campo` o transferir `x` con `take`."
              ],
              [
                "**Préstamo mutable exclusivo**",
                "`def edit!(mut x: T)`<br>`edit!(mut val)`",
                "Mutación in-place con **LLVM `noalias`**; el punto de llamada también exige `mut`.",
                "**Regla MVS 3:** prohíbe pasar `mut a` dos veces o mezclar `mut a` con otro préstamo de `a`."
              ],
              [
                "**Transferencia de propiedad (move)**",
                "`def consume(take x: T)`<br>`consume(take val)`",
                "Mueve la propiedad a la función destino; esta ejecuta `drop!` al terminar.",
                "Prohíbe usar `val` después (*0 use-after-move*) y garantiza **exactamente 1 `drop!`**."
              ],
              [
                "**Préstamo parcial de campos**",
                "`def apply(uses(@cfg, mut @out))`",
                "Declara exactamente qué campos del receptor lee o muta un método.",
                "Permite invocar el método mientras se mutan campos disjuntos de `self`; rechaza escribir en `uses(@f)` de solo lectura."
              ]
            ]
          },
          {
            type: "p",
            text: "Observa cómo cada llamada se lee como documentación: `transfer!(mut alice, mut bob, 150)` muta visiblemente ambas cuentas, `close_account(take alice)` consume visiblemente `alice`, y `apply_fee!(mut @balances)` toma prestado `@fee_bps` en solo lectura mediante `uses(@fee_bps)` mientras muta el campo disjunto `@balances`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "mvs_modes_demo.dm",
            doctest: true,
            code: "module MvsModesDemo\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\nstruct Ledger\n  fee_bps: Int64\n  balances: Array[Int64]\nend\n\nimpl Ledger\n  # Préstamo parcial de campo: solo lee `@fee_bps`, disjunto de `@balances`\n  pub def apply_fee!(uses(@fee_bps), mut target: Array[Int64])\n    n = target.size.to_i64\n    for i in 0...n\n      amt = target[i]\n      target[i] = amt - (amt * @fee_bps) / 10_000\n    end\n  end\n\n  pub def settle_all!\n    # Presta `@fee_bps` en solo lectura mientras muta el campo disjunto `@balances`\n    apply_fee!(mut @balances)\n  end\nend\n\n# Préstamos mutables exclusivos -> LLVM `noalias`\ndef transfer!(mut src: Account, mut dst: Account, amount: Int64) -> Bool\n  return false if amount <= 0 || src.balance < amount\n  src.balance -= amount\n  dst.balance += amount\n  true\nend\n\n# Transferencia de propiedad (`take`): el llamador ya no puede usar `acc`\ndef close_account(take acc: Account) -> Int64\n  acc.balance\nend\n\ndef main -> Int64\n  # Las variables locales son mutables por defecto; `mut` solo se exige en parámetros y llamadas\n  alice = Account.new(owner: \"Alice\".to_string, balance: 500)\n  bob   = Account.new(owner: \"Bob\".to_string,   balance: 200)\n\n  ok = transfer!(mut alice, mut bob, 150)\n  assert ok && alice.balance == 350 && bob.balance == 350\n\n  ledger = Ledger.new(fee_bps: 100, balances: [10_000, 20_000])\n  ledger.settle_all!\n  assert ledger.balances[0] == 9_900 && ledger.balances[1] == 19_800\n\n  final_bal = close_account(take alice)\n  puts \"Closed Alice (#{final_bal}), Bob=#{bob.balance}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "`mut` en Locales vs `mut` en Parámetros",
            text: "Las variables locales (`alice = Account.new(...)`) son **mutables por defecto**—escribir `mut` en una local es opcional y `dm fix` lo elimina automáticamente. En cambio, **los parámetros de función son préstamos inmutables por defecto** (`M0002` / `M0003`): para mutar un parámetro in-place debes escribir `mut` tanto en la firma (`def edit!(mut x: T)`) como en la llamada (`edit!(mut val)`), garantizando exclusividad (`noalias`)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 Hoja de Referencia Diaria y Taxonomía de Valores en 3 Categorías
      // -----------------------------------------------------------------------
      {
        id: "value-taxonomy-cheat-sheet",
        title: "Hoja de Referencia Diaria y Taxonomía de Valores en 3 Categorías",
        blocks: [
          {
            type: "p",
            text: "Todo valor en Demantoid pertenece exactamente a una de **3 categorías de propiedad**. Saber en qué categoría cae un tipo te dice de inmediato si asignar copia, clona o mueve—y cuándo `take` evita una reserva O(N):"
          },
          {
            type: "table",
            caption: "La taxonomía de valores en 3 categorías de Demantoid",
            headers: ["Categoría", "Tipos", "Asignación / Push / Construcción (`b = a`, `arr.push!(a)`, `S.new(f: a)`)", "Semántica de `take a` / `return`"],
            rows: [
              [
                "**1. `Copy`** *(stack/registros)*",
                "Escalares (`Int8..128`, `UInt8..128`, `Float16/32/64`, `Bool`, `Char`), `Handle[T]`, `StrView`, `Bytes`, `RawPtr`, `struct`s POD",
                "**Copia bit a bit** (0 reservas en heap); `a` sigue siendo válido.",
                "Siempre copia bit a bit trivial (0 heap)."
              ],
              [
                "**2. Propietario Clonable** *(RAII)*",
                "`String` (**COW O(1) + SSO 23B**), `Array[T]` (**copia profunda O(N) — ¡NO es COW!**), `Map[K, V]`, `Set[T]`, `struct`s normales que los contengan",
                "**Clona `a` implícitamente** (`a` sigue siendo válido). Clonar `String` es un incremento atómico O(1); clonar `Array[T]`/`Map`/`Set` reserva y copia todos los elementos.",
                "`take a` realiza un **movimiento 0-copia** (`M0001` si se reutiliza). `return local` es un **movimiento 0-copia**; `return param` / `return @campo` clona."
              ],
              [
                "**3. Recursos Solo-Movimiento**",
                "`struct` con `impl Drop`, `Pool[T]`, `DmRegion`, `File`, handles FFI (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)",
                "**Siempre movidos**, nunca clonados implícitamente (`M0001` al reutilizar, `M0006` si se mueve desde un parámetro prestado o `@campo`).",
                "Un único dueño determinista; `drop!` corre exactamente una vez."
              ]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Trampa de Rendimiento #1: `String` es COW O(1), `Array[T]` es Copia Profunda O(N)",
            text: "`String` usa Copy-on-Write (COW) + SSO de 23 bytes, por lo que clonar un `String` cuesta O(1). **`Array[T]` tiene propietario único y NO es COW**—pasar o guardar un `Array[T]` sin `take` ejecuta una **copia profunda O(N)** de todo el buffer. Usa siempre `take` al transferir un `Array[T]` local a un struct o colección:<br>• `User.new(tags: tags)` → **clonado profundo O(N)** (`tags` sigue válido)<br>• `User.new(tags: take tags)` → **movimiento zero-copy O(1)** (`tags` queda movido; reutilizarlo dispara `M0001`)"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 Por qué MVS no necesita lifetimes <'a>
      // -----------------------------------------------------------------------
      {
        id: "why-mvs-needs-no-lifetimes",
        title: "Por qué MVS da Seguridad de Memoria Sin Lifetimes `<'a>`",
        blocks: [
          {
            type: "p",
            text: "Si vienes de Rust, te preguntarás: *¿cómo puede un lenguaje evitar invalidación de iteradores, data races y punteros colgantes sin genéricos de lifetime `<'a>`?* La respuesta es la **independencia por valor**. En Demantoid, toda variable propietaria es un árbol de valores autocontenido (no hay referencias persistentes guardadas dentro de `struct`s normales). Un préstamo solo vive durante la duración léxica de una llamada o bloque, y la Ley de Exclusividad (Regla MVS 3) garantiza que durante cualquier préstamo `mut` ningún otro camino puede leer ni escribir el mismo valor."
          },
          {
            type: "p",
            text: "Aquí tienes cuatro violaciones reales de MVS—mutar un campo `uses(@balance)` de solo lectura, proyectar un préstamo mutable `mut v.name` desde un parámetro inmutable `v`, hacer aliasing con dos argumentos `mut` (`transfer!(mut v1, mut v1)`) y usar `v1` después de `take`—junto con los **diagnósticos literales de `dm check`**:"
          },
          {
            type: "compare",
            leftTitle: "err_layer1.dm (inválido)",
            leftLang: "dm",
            leftCode: "module ErrLayer1\n\nstruct Vault\n  name: String\n  balance: Int64\nend\n\nimpl Vault\n  def inspect(uses(@balance))\n    @balance = 99\n  end\nend\n\ndef rename!(mut s: String)\n  s << \"!\"\nend\n\ndef bad_project(v: Vault)\n  rename!(mut v.name)\nend\n\ndef transfer!(mut a: Vault, mut b: Vault)\n  a.balance -= 10\n  b.balance += 10\nend\n\ndef consume(take v: Vault) -> Int64 = v.balance\n\ndef main\n  v1 = Vault.new(name: \"A\", balance: 100)\n  transfer!(mut v1, mut v1)\n  _ = consume(take v1)\n  puts v1.name\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check err_layer1.dm\nerror: cannot mutate `@balance`: declared read-only in `uses(...)`; use `uses(mut @balance)`\n  --> err_layer1.dm:10:5\n   |\n 10|     @balance = 99\n   |     ^^^^^^^^\nerror: cannot pass immutable parameter `v` as `mut` (MVS rule: declare parameter as `mut v`)\n  --> err_layer1.dm:19:11\n   |\n 19|   rename!(mut v.name)\n   |           ^^^^^^^^^^\nerror: cannot pass `mut v1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> err_layer1.dm:31:21\n   |\n 31|   transfer!(mut v1, mut v1)\n   |                     ^^^^^^\nerror: use of moved value `v1` (ownership was already transferred via `take`)\n  --> err_layer1.dm:33:8\n   |\n 33|   puts v1.name\n   |        ^^"
          },
          {
            type: "table",
            caption: "Referencia rápida de diagnósticos MVS (`M0001`–`M0006` y `M0010`)",
            headers: ["Código", "Violación", "Cómo Corregirlo"],
            rows: [
              ["`M0001`", "Uso de un valor movido (tras `take`, mover un recurso `Drop` o `s.spawn(take x)`).", "No reutilices la variable tras moverla, o haz `.clone` antes de transferirla si necesitas una copia."],
              ["`M0002`", "Mutar un parámetro inmutable o un campo `uses(@campo)` de solo lectura.", "Declara el parámetro `mut x: T` o cambia `uses(@f)` a `uses(mut @f)`."],
              ["`M0003`", "Pasar un parámetro inmutable (o un campo proyectado `mut v.name`) como `mut`.", "Declara el parámetro contenedor como `mut v: T` (o trabaja sobre una copia local)."],
              ["`M0004`", "Aliasing mutable en la misma llamada (`mut a, mut a`, `mut a` + lectura de `a`, o `mut a` + `take a`).", "Separa en dos sentencias o pasa un valor/clon independiente."],
              ["`M0005`", "Escape de vista de 2ª clase: guardar `StrView`/`Bytes`/`Slice[T]`/`view struct` en un `struct` normal o retornar una vista de una local destruida.", "Guarda `String`/offsets/`Handle[T]`, marca el struct como `view struct` o toma prestado de un parámetro ([Cap. 3.2](#guide/second-class-views))."],
              ["`M0006`", "Mover un recurso `Drop` solo-movimiento fuera de un parámetro prestado o de `@campo`.", "Recibe el parámetro como `take x: T`, préstalo o extráelo mediante `Option`."],
              ["`M0010`", "Violación MVS concurrente en `task_scope`: mutar una local externa no-sync dentro de `s.spawn` o mutar una local en el padre mientras la lee una tarea activa.", "Transfiere propiedad con `s.spawn(take x) do |mut x|`, espera a que termine `task_scope` o sincroniza con `Locked[T]` / `Atomic*` / `Channel[T]` ([Cap. 4.1](#guide/concurrency-task-scope))."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.4 RAII Determinista LIFO: impl Drop y defer
      // -----------------------------------------------------------------------
      {
        id: "deterministic-lifo-raii",
        title: "RAII Determinista LIFO: `impl Drop` y `defer`",
        blocks: [
          {
            type: "concept",
            why: "En C, las llamadas manuales a `free()`/`close()` se fugan con facilidad en retornos tempranos de error; en Go, los finalizers no son deterministas y `defer` tiene alcance de función en vez de bloque.",
            when: "Implementa `impl Drop for T` (`def drop!`) para envoltorios reutilizables de recursos (archivos, sockets, handles C, locks), y usa `defer { ... }` para acciones puntuales de limpieza ligadas al bloque léxico actual.",
            how: "El compilador inserta epílogos de `drop!` y `defer` en **todos** los caminos de salida de un alcance léxico—salida normal, `return`, `break`, `next` y propagación de errores con `try`—en orden estricto LIFO (último en entrar, primero en salir)."
          },
          {
            type: "code",
            lang: "dm",
            title: "raii_defer_demo.dm",
            doctest: true,
            code: "module RaiiDeferDemo\n\nenum TxError = InsufficientFunds\n\nstruct Lease\n  id: Int64\n  label: String\nend\n\nimpl Drop for Lease\n  def drop!\n    puts \"  [drop!] lease ##{@id} (#{@label})\"\n  end\nend\n\ndef charge(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  return Err(TxError::InsufficientFunds) if cost > balance\n  Ok(balance - cost)\nend\n\ndef run_tx(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  outer = Lease.new(id: 1, label: \"outer\".to_string)\n  defer { puts \"  [defer] releasing lock before outer drops (id=#{outer.id})\" }\n\n  if true\n    _inner_a = Lease.new(id: 2, label: \"inner_a\".to_string)\n    _inner_b = Lease.new(id: 3, label: \"inner_b\".to_string)\n    # Al salir del bloque: primero cae #3, luego #2 (LIFO estricto)\n  end\n\n  # Incluso si `try` retorna `Err(...)` aquí, se ejecuta `defer` y luego `outer.drop!`\n  remaining = try charge(balance, cost)\n  Ok(remaining)\nend\n\ndef main -> Int64\n  match run_tx(50, 100)\n  when Ok(rem) then puts \"Remaining: #{rem}\"\n  when Err(_)  then puts \"Transaction aborted cleanly with LIFO cleanup\"\n  end\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "`defer` en Demantoid vs `defer` en Go",
            text: "A diferencia de Go (donde `defer` espera hasta que retorna toda la función y puede acumularse dentro de bucles), el `defer` de Demantoid tiene **alcance léxico de bloque** (como en Zig y Swift) y se intercala en orden LIFO estricto con los destructores `impl Drop`—cero reservas en heap y cero fugas en bucles."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué garantía de optimización en LLVM desbloquea automáticamente `def transfer!(mut src: Account, mut dst: Account)`?",
        options: [
          "Envuelve `src` y `dst` en un `Mutex` en tiempo de ejecución",
          "La Regla MVS 3 garantiza que `src` y `dst` no hacen aliasing, por lo que LLVM recibe atributos `noalias` para promoción a registros y vectorización SIMD",
          "Clona en profundidad `src` y `dst` antes de llamar a `transfer!`",
          "Solo se aplica cuando el módulo declara `no_alloc`"
        ],
        answerIndex: 1,
        explanation:
          "Como `dm check` prohíbe estáticamente pasar préstamos mutables solapados (`transfer!(mut v1, mut v1)`), el codegen emite `noalias` directamente sobre los parámetros `mut`."
      },
      {
        question: "¿Qué ocurre si una función recibe un parámetro inmutable `v: Vault` e intenta llamar `rename!(mut v.name)`?",
        options: [
          "Compila porque solo se muta el campo `name`",
          "`dm check` lo rechaza porque MVS prohíbe proyectar un préstamo `mut` desde un parámetro inmutable",
          "Clona automáticamente `v.name` en el heap",
          "Lanza un pánico en tiempo de ejecución"
        ],
        answerIndex: 1,
        explanation:
          "La mutabilidad proyectada obedece a la mutabilidad del contenedor: para pasar `mut v.name`, el parámetro debe declararse como `mut v: Vault`."
      },
      {
        question: "Cuando `run_tx` crea `outer = Lease.new(...)`, registra un `defer { ... }` y luego sale temprano con `Err` vía `try charge(...)`, ¿en qué orden se ejecuta la limpieza?",
        options: [
          "Primero `outer.drop!` y `defer` se omite en errores de `try`",
          "Ninguno corre hasta que el recolector de basura barre la pila",
          "Primero corre el bloque `defer` e inmediatamente después `outer.drop!` (orden LIFO estricto)",
          "Ambos se ejecutan solo al finalizar el programa"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid ejecuta los bloques `defer` y los destructores `Drop::drop!` en orden LIFO estricto en cualquier salida de alcance léxico, incluidos retornos tempranos de `try`."
      },
      {
        question: "¿Para qué sirve anotar un método con `uses(@fee_bps)`?",
        options: [
          "Para indicar al compilador que el método solo lee `@fee_bps`, permitiendo prestar o mutar campos disjuntos de `self` de forma segura",
          "Para volver `@fee_bps` mutable globalmente entre hilos",
          "Para alojar `@fee_bps` dentro de una `region` léxica",
          "Para desactivar `Drop` en el struct"
        ],
        answerIndex: 0,
        explanation:
          "Los préstamos parciales de campos (`uses(@campo)` / `uses(mut @campo)`) prueban disjunción entre campos de `self` sin necesidad de anotaciones de lifetime."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 3.2: CAPA 2 — VISTAS DE SEGUNDA CLASE (StrView, Bytes, view struct)
  // ===========================================================================
  {
    slug: "second-class-views",
    part: "bloque-3",
    number: "3.2",
    title: "Capa 2: Vistas de Segunda Clase (`StrView`, `Bytes`, `view struct`)",
    shortTitle: "Vistas de 2ª Clase",
    level: "Intermedio",
    readMinutes: 13,
    cardSummary:
      "Parsea peticiones HTTP y tramas de red de varios megabytes con 0 reservas en heap y 0 lifetimes `<'a>` usando vistas de segunda clase ligadas al stack: `StrView`, `Bytes`, `Slice[T]`, `view struct` y `view def`.",
    summary:
      "Inmersión en el modelo zero-copy de Capa 2 de Demantoid: qué significa 'segunda clase', por qué prohibir que las vistas escapen a structs persistentes elimina referencias colgantes sin `<'a>`, layouts ABI exactos y un parser HTTP zero-copy completo.",
    badges: ["Capa 2 MVS", "StrView / Bytes", "view struct", "view def", "Zero-Copy"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.2.1 Qué significa "Segunda Clase"
      // -----------------------------------------------------------------------
      {
        id: "what-second-class-means",
        title: "Qué Significa \"Segunda Clase\" (Cero `<'a>`, Cero Referencias Colgantes)",
        blocks: [
          {
            type: "concept",
            why: "Clonar strings o buffers de bytes solo para parsear una cabecera HTTP o un paquete binario desperdicia CPU y memoria. Pero permitir punteros prestados arbitrarios dentro de structs persistentes obliga a elegir entre el UB de punteros colgantes en C++ o los lifetimes virales `<'a>` de Rust.",
            when: "Usa vistas de Capa 2 (`StrView`, `Bytes`, `Slice[T]`, `view struct`) siempre que inspecciones, cortes, tokenices o enrutes datos prestados de un buffer cuya vida englobe estrictamente la llamada.",
            how: "Las vistas son de **segunda clase** (estilo `~Escapable` en Swift o `ref struct` en C#): viven exclusivamente en marcos de stack y registros de CPU, y `dm check` hace cumplir dos reglas locales de escape."
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Regla MVS 1 (sin campos de vista persistentes):** Un `struct` propietario normal o un `Array[T]` nunca puede almacenar `StrView`, `Bytes`, `Slice[T]` ni un `view struct`. Las estructuras persistentes poseen sus campos (`String`, offsets `Range[Size]` o `Handle[T]` generacionales).",
              "**Regla MVS 2 (sin escape de vistas locales):** Una función puede retornar una vista derivada de alguno de sus parámetros (`raw.trim`, `pkt[14..]`), pero nunca puede retornar una vista que apunte a una variable local destruida al salir de la función."
            ]
          },
          {
            type: "p",
            text: "Ambas reglas se verifican estáticamente en milisegundos sin ninguna anotación de lifetime. Esto es lo que reporta `dm check` al violar cualquiera de las dos:"
          },
          {
            type: "compare",
            leftTitle: "err_views.dm (inválido)",
            leftLang: "dm",
            leftCode: "module ErrViews\n\n# Violación Regla 1: `struct` persistente guardando `StrView`\nstruct InvalidUser\n  name: StrView\n  age: Int64\nend\n\n# Violación Regla 2: escapar una vista de una variable local\ndef escape_view -> StrView\n  mut local = String.new\n  local.push!(\"temporary\")\n  local[0...4]\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check err_views.dm\nerror: persistent struct `InvalidUser` cannot store second-class view field `name` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `InvalidUser` as `view struct`\n  --> err_views.dm:4:3\n   |\n  4|   name: StrView\n   |   ^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> err_views.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.2.2 StrView, Bytes, Slice[T], view struct y view def
      // -----------------------------------------------------------------------
      {
        id: "view-types-and-abi",
        title: "`StrView`, `Bytes`, `Slice[T]`, `view struct` y `view def`",
        blocks: [
          {
            type: "table",
            caption: "Primitivas de vista en Capa 2 frente a `String` propietario (ver también [Cap. 2.4](#guide/strings-and-views))",
            headers: ["Construcción", "Layout ABI (64-bit / 32-bit)", "¿`Copy` / Escapable?", "Caso de Uso Principal"],
            rows: [
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2ª clase *(no escapable)*",
                "Slice UTF-8 inmutable; `String` coacciona automáticamente a `StrView` con 0 copias; soporta métodos `extend StrView` y búsqueda zero-alloc `Map[String, V].get(sv)`."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2ª clase *(no escapable)*",
                "Slice inmutable de `UInt8` crudos para parsers Ethernet/IPv4/UDP, criptografía y protocolos `no_alloc`."
              ],
              [
                "`Slice[T]`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2ª clase *(no escapable)*",
                "Slice tipado de solo lectura sobre `Array[T]` o `FixedArray[T, N]` sin clonar."
              ],
              [
                "`view struct`",
                "Suma de campos *(solo stack/registros)*",
                "2ª clase *(no escapable)*",
                "Agregado de múltiples vistas zero-copy (`HttpRequest`, `EthFrame`, `Ipv4Packet`) sin `<'a>`."
              ],
              [
                "`view def`",
                "Llamada directa *(inlineable)*",
                "Retorna vista ligada al préstamo de entrada",
                "Documenta explícitamente una función o método que devuelve una vista de 2ª clase derivada de sus argumentos."
              ],
              [
                "`String` *(Capa 1)*",
                "**24 B / 12 B** *(COW 4-tag + SSO 23B)*",
                "RAII propietario *(escapable)*",
                "Texto persistente guardado en structs/colecciones; `.to_string` copia solo los bytes finales que deban sobrevivir al buffer de entrada."
              ]
            ]
          },
          {
            type: "p",
            text: "Dado que `String` coacciona automáticamente a `StrView` en los puntos de llamada (y los métodos `extend StrView` también se despachan automáticamente sobre `String`), casi siempre conviene aceptar `StrView` o `Bytes` en funciones de solo lectura. Quien llama puede pasar literales (`.rodata`), `String`s propietarios o slices `raw[a...b]` indistintamente sin ninguna ceremonia."
          },
          {
            type: "callout",
            kind: "info",
            title: "`view def` vs `def` normal retornando `StrView` / `view struct`",
            text: "Un `def` normal que retorna `StrView`, `Bytes`, `Slice[T]` o un `view struct` ya aplica la Regla MVS 2 automáticamente (prohibiendo el escape de vistas locales con `M0005`). Añadir el modificador `view def` es un contrato explícito y autodocumentado en la firma que indica que el valor retornado es un préstamo zero-copy ligado a sus entradas."
          },
          {
            type: "p",
            text: "Dos garantías del compilador hacen que retornar vistas sea trivial y sin ninguna reserva: (1) retornar `StrView` directamente desde `@campo` (`def host_view -> StrView = @host`) presta directamente del campo del receptor sin copiar a un slot SSO local (sin punteros colgantes incluso en `-O0`), y (2) las expresiones `if`/`match` que mezclan ramas de `String` propietario y `StrView` amplían automáticamente el tipo a `StrView` con **0 reservas en heap**:"
          },
          {
            type: "code",
            lang: "dm",
            title: "view_return_and_widen.dm",
            doctest: true,
            code: "module ViewReturnAndWiden\n\nstruct Endpoint\n  host: String\n  fallback: String\nend\n\nimpl Endpoint\n  # Retorna `StrView` directo desde `@host` (presta del campo receptor, 0 copias, sin SSO colgante)\n  pub view def host_view -> StrView = @host\n\n  # Ramas mixtas de `String` propietario (`@host`) y `StrView` (`\"localhost\"`)\n  # se amplían automáticamente a `StrView` con 0 reservas en heap\n  pub def effective_host(use_local: Bool) -> StrView\n    if use_local\n      \"localhost\"\n    else\n      @host\n    end\n  end\nend\n\ndef pick_label(custom: String, use_default: Bool) -> StrView\n  # `match` / `if` con `String` + `StrView` amplía a `StrView` (0 alloc)\n  match use_default\n  when true  then \"default\"\n  when false then custom\n  end\nend\n\ndef main -> Int64\n  ep = Endpoint.new(host: \"api.demantoid.dev\".to_string, fallback: \"127.0.0.1\".to_string)\n  assert ep.host_view == \"api.demantoid.dev\"\n  assert ep.effective_host(true) == \"localhost\"\n  assert ep.effective_host(false) == \"api.demantoid.dev\"\n\n  custom = \"prod-eu-1\".to_string\n  assert pick_label(custom, false) == \"prod-eu-1\"\n  assert pick_label(custom, true) == \"default\"\n  puts \"host=#{ep.host_view} label=#{pick_label(custom, false)}\"\n  0\nend"
          },
          {
            type: "table",
            caption: "`Bytes` vs `Array[UInt8]` vs `FixedArray[UInt8, N]` — elección y conversiones",
            headers: ["Tipo", "Almacenamiento y Propiedad", "¿`no_alloc`?", "Conversiones y Uso Típico"],
            rows: [
              [
                "`Bytes`",
                "Vista de 2ª clase `Copy` de 16 B `(ptr, len)` (solo lectura)",
                "**Sí**",
                "Toma prestado con `arr.as_bytes` o `str.as_bytes`; sub-slice con `b.slice(a, len)`; materializa copia propietaria con `b.to_array`."
              ],
              [
                "`Array[UInt8]`",
                "Buffer dinámico propietario en heap (dueño único, copia profunda O(N) salvo `take`)",
                "No",
                "Construye dinámicamente con `Array[UInt8].with_capacity(n)`, `.push!`, `.extend_bytes!(b)`, `.clear!`; presta zero-copy con `arr.as_bytes`."
              ],
              [
                "`FixedArray[UInt8, N]`",
                "Valor inline de `N` bytes en stack o dentro de un `struct` (0 heap)",
                "**Sí**",
                "Construye con `FixedArray.filled(0_u8)`; puntero crudo vía `.as_ptr` / `.as_mut_ptr`. Ideal para cabeceras de paquetes, ring buffers y claves criptográficas."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.2.3 Recorrido de Parsing Zero-Copy
      // -----------------------------------------------------------------------
      {
        id: "zero-copy-parsing-walkthrough",
        title: "Recorrido de Parsing Zero-Copy (HTTP y Tramas de Red)",
        blocks: [
          {
            type: "p",
            text: "En servicios reales (como `examples/01_http_mini_server.dm` y `examples/05_zero_copy_packet_parser.dm`), un `view struct` permite parsear toda una petición HTTP o un paquete multicapa Ethernet/IPv4/UDP directamente sobre el buffer crudo del socket. Cada campo (`method`, `path`, `auth_token`, `body`) es un slice de 16 bytes `(ptr, len)` apuntando a `raw`—cero llamadas a `malloc`, cero `memcpy` y cero anotaciones `<'a>`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "zero_copy_http_parser.dm",
            doctest: true,
            code: "module ZeroCopyHttpParser\n\n# `view struct` de 2ª clase: vive solo en stack/registros (0 heap, 0 <'a>)\nview struct HttpRequest\n  method: StrView\n  path: StrView\n  auth_token: StrView?\n  body: StrView\nend\n\nenum ParseError = EmptyRequest | MalformedHeader\n\n# Retorna un `view struct` prestando directamente desde `raw` (Regla MVS 2: válido)\ndef parse_request(raw: StrView) -> Result[HttpRequest, ParseError]\n  head, body = raw.split_once(\"\\r\\n\\r\\n\") or return Err(ParseError::MalformedHeader)\n  first_line, headers = head.split_once(\"\\r\\n\") or (head, \"\")\n\n  method, rest = first_line.split_once(' ') or return Err(ParseError::EmptyRequest)\n  path, _proto = rest.split_once(' ') or return Err(ParseError::MalformedHeader)\n\n  token: StrView? = nil\n  headers.split('\\n').each do |line|\n    clean = line.trim\n    if k, v = clean.split_once(':')\n      if k.trim == \"Authorization\"\n        token = v.trim.strip_prefix(\"Bearer \")\n        break\n      end\n    end\n  end\n\n  Ok(HttpRequest.new(method: method, path: path, auth_token: token, body: body))\nend\n\n# `view def` deriva una sub-vista zero-copy desde la vista de entrada\nview def route_prefix(req: HttpRequest) -> StrView\n  seg, _ = req.path.strip_prefix(\"/\").split_once('/') or (req.path, \"\")\n  seg\nend\n\ndef main -> Int64\n  # Un `String` propietario coacciona automáticamente a `StrView` con 0 copias\n  raw = \"POST /api/orders HTTP/1.1\\r\\nAuthorization: Bearer tok_42\\r\\n\\r\\n{\\\"qty\\\":2}\".to_string\n\n  match parse_request(raw)\n  when Ok(req)\n    prefix = route_prefix(req)\n    tok = req.auth_token ?? \"anon\"\n    # Materializa `String` propietario SOLO para los datos que deban sobrevivir a `raw`\n    audit = \"#{req.method} /#{prefix} token=#{tok} bytes=#{req.body.size}\"\n    puts audit\n  when Err(_)\n    puts \"malformed request\"\n  end\n  0\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Cuando los datos parseados DEBEN sobrevivir al buffer de entrada",
            text: "Si necesitas conservar tokens parseados más allá del marco de stack actual—por ejemplo en un AST, una caché de sesiones o una cola de telemetría en segundo plano—elige uno de tres patrones nativos de MVS: (1) materializa solo los pequeños campos necesarios con `.to_string` (liberando de inmediato la trama cruda de quizá 50 MB), (2) guarda offsets `(start, len)` / `Range[Size]` sobre un buffer propietario, o (3) aloja nodos en un `Pool[T]` generacional con `Handle[T]` ([Cap. 3.3](#guide/regions-and-pools))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué Demantoid llama a `StrView`, `Bytes` y `view struct` tipos de 'segunda clase'?",
        options: [
          "Porque son más lentos que `String`",
          "Porque viven solo en stack/registros y tienen prohibido estáticamente guardarse en `struct`s persistentes o retornarse desde variables locales destruidas",
          "Porque requieren un recolector de basura para rastrear su vida",
          "Porque solo pueden usarse dentro de bloques `unsafe` / `trusted`"
        ],
        answerIndex: 1,
        explanation:
          "Confinar las vistas a valores no escapables en stack/registros elimina las referencias colgantes en tiempo de compilación con cero anotaciones `<'a>`."
      },
      {
        question: "¿Qué ocurre al pasar un `String` propietario a `def parse_request(raw: StrView)`?",
        options: [
          "El compilador clona el `String` en un buffer temporal",
          "Falla la compilación salvo que llames a `.as_str()`",
          "`String` coacciona automáticamente a `StrView` con 0 copias y 0 reservas",
          "La propiedad del `String` se mueve dentro de `parse_request`"
        ],
        answerIndex: 2,
        explanation:
          "Un `String` propietario coacciona automáticamente a un `StrView` de 16 bytes `(ptr, len)` sin sobrecosto mientras el llamador conserva la propiedad."
      },
      {
        question: "¿Cuál de las siguientes operaciones ES válida bajo la Regla MVS 2?",
        options: [
          "Retornar `local[0...4]` donde `local` es un `String` creado dentro de la función",
          "Guardar un campo `StrView` dentro de un `struct Session` persistente normal",
          "Retornar `HttpRequest` (un `view struct`) cuyos campos `StrView` cortan el parámetro `raw: StrView` de la función",
          "Insertar un `view struct` dentro de un `Array[HttpRequest]` de larga duración"
        ],
        answerIndex: 2,
        explanation:
          "Retornar una vista o `view struct` derivada de un parámetro de la función es válido porque el buffer origen del llamador sobrevive estrictamente a la llamada."
      },
      {
        question: "¿Cuál es el mejor patrón para guardar un AST parseado o índice de tokens en un struct de larga duración sin clonar cada subcadena?",
        options: [
          "Guardar campos `StrView` crudos dentro del struct persistente",
          "Guardar rangos de offsets de bytes (`Range[Size]` o `(start, len)`) referenciando un buffer propietario, o guardar `String` propietario / `Handle[T]`",
          "Desactivar las comprobaciones MVS con `no_alloc`",
          "Usar `defer` para extender el marco de stack"
        ],
        answerIndex: 1,
        explanation:
          "Guardar `String` propietarios, offsets de bytes (`Range[Size]`) o `Handle[T]` mantiene los structs persistentes autocontenidos con cero lifetimes `<'a>`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 3.3: CAPAS 3 Y 4 — REGIONES LÉXICAS, POOL[T]/HANDLE[T] Y SHARED[T]
  // ===========================================================================
  {
    slug: "regions-and-pools",
    part: "bloque-3",
    number: "3.3",
    title: "Capas 3 y 4: Regiones Léxicas, `Pool[T]`/`Handle[T]` y `Shared[T]`",
    shortTitle: "Regiones, Pools y Shared",
    level: "Intermedio",
    readMinutes: 14,
    cardSummary:
      "Arenas bump O(1) por fase (`region do |arena|`), grafos y árboles contiguos en caché (`Pool[T]` + `Handle[T]` de 8 bytes sin ciclos ni bugs ABA), y compartición inmutable acíclica con `Shared[T]`.",
    summary:
      "Cómo las Capas 3 y 4 resuelven los dos escenarios donde los árboles de propietario único (Capa 1) no bastan: reservas temporales por fase mediante regiones léxicas `region`, grafos cíclicos o con puntero al padre con `Pool[T]` + `Handle[T]`, y compartición inmutable con `Shared[T]`.",
    badges: ["Capa 3 MVS", "Capa 4 MVS", "Arena region", "Pool[T] / Handle[T]", "Shared[T]"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.3.1 Capa 3: Regiones Léxicas
      // -----------------------------------------------------------------------
      {
        id: "lexical-regions",
        title: "Capa 3: Regiones Léxicas (`region do |arena|`)",
        blocks: [
          {
            type: "concept",
            why: "Servidores, motores gráficos y compiladores operan en fases discretas (una petición HTTP, un frame de render, una pasada de análisis) que reservan cientos de strings efímeros y los descartan todos a la vez. Hacer `malloc`/`free` individual fragmenta el heap y quema CPU en metadatos del asignador.",
            when: "Envuelve una fase acotada en `region do |arena| ... end` siempre que muchos strings temporales compartan exactamente el mismo tiempo de vida léxico y puedan liberarse de golpe en O(1).",
            how: "`arena.alloc_string(...)` avanza un puntero lineal contiguo en O(1) con excelente localidad en caché L1/L2. Actualmente `region do |arena| ... end` expone reserva de strings en arena (`arena.alloc_string` y `arena.used`). Los strings de región llevan la etiqueta `DM_TAG_REGION` (sin cabecera ARC por objeto), y al salir del bloque `region`—incluso por `return` o `try`—toda la arena se reclama en O(1)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Reserva bump O(1):** `arena.alloc_string(s)` escribe secuencialmente en el bloque de la región sin contención de locks del asignador general.",
              "**Telemetría en vivo:** `arena.used` devuelve el total exacto de bytes consumidos en la fase activa (`UInt64`), combinable con utilidades de `std.core.mem` como `mem.align16_up`.",
              "**Liberación masiva determinista O(1):** Al llegar a `end`, toda la arena se libera en un solo paso—cero bucles de `free()` individuales y cero pausas de GC."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Nunca escapes un string `DM_TAG_REGION` fuera de su bloque `region`",
            text: "Como `region` libera todo su slab en O(1) al llegar a `end`, un string `DM_TAG_REGION` **nunca** debe sobrevivir a su bloque `region`. Si un valor calculado dentro de la arena necesita retornarse o guardarse en un struct/colección exterior, promuévelo primero a un `String` propietario en heap con `.to_string` (o cópialo/desacóplalo) antes de salir del bloque."
          },
          {
            type: "code",
            lang: "dm",
            title: "region_phase_demo.dm",
            doctest: true,
            code: "module RegionPhaseDemo\nimport std.core.mem\nimport std.text.string\n\ndef main -> Int64\n  total_requests = 0\n\n  3.times do |req_id|\n    region do |arena|\n      # Reservas bump O(1) dentro de la arena léxica de esta petición\n      route  = arena.alloc_string(\"/api/v1/orders/#{req_id + 100}\")\n      header = arena.alloc_string(\"X-Request-Id: req_#{req_id}\")\n      used   = arena.used\n      aligned = mem.align16_up(used)\n\n      key = string.before_char(header, ':')\n      puts \"Req ##{req_id + 1}: #{route} | #{key} | used=#{used}B (aligned16=#{aligned}B)\"\n      assert used > 0_u64 && aligned >= used\n      total_requests += 1\n    end # Toda la arena se reclama en O(1) aquí\n  end\n\n  assert total_requests == 3\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "¿Necesitas una arena bump dentro de un módulo `no_alloc`?",
            text: "Para código bare-metal o IRQs donde `region` sobre heap está prohibido, `std.core.mem` incluye `BumpArena256` (respaldada por un `FixedArray[UInt8, 256]` en stack) con alineación verificada `alloc_aligned!` y borrado seguro `reset_secure!` ([Cap. 3.4](#guide/no-alloc-and-dme))."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.2 Capa 4: Pool[T] + Handle[T] Generacional de 8 Bytes
      // -----------------------------------------------------------------------
      {
        id: "generational-pools",
        title: "Capa 4: `Pool[T]` + `Handle[T]` Generacional de 8 Bytes",
        blocks: [
          {
            type: "concept",
            why: "La propiedad estricta en árbol (Capa 1) no puede expresar directamente grafos dirigidos cíclicos, listas doblemente enlazadas, ASTs con punteros al padre o árboles de escena UI. Por su parte, `Rc<RefCell<T>>` en Rust fuga ciclos, dispersa nodos por el heap y corre riesgo de pánicos en tiempo de ejecución.",
            when: "Usa `Pool[T]` + `Handle[T]` para grafos, árboles con punteros al padre, tablas ECS y representaciones IR donde múltiples nodos se referencian libremente entre sí.",
            how: "`Pool[T]` posee todos los nodos en un único array contiguo en caché y los libera determinísticamente con RAII `Drop`. Cada `Handle[T]` es un par `Copy` de 8 bytes `(idx: UInt32, gen: UInt32)`. Al llamar `pool.remove!(h)`, se incrementa el contador de generación de la ranura, detectando handles obsoletos en O(1) con **cero bugs ABA** incluso si la ranura se reutiliza."
          },
          {
            type: "table",
            caption: "Operaciones principales de `Pool[T]` y `Handle[T]`",
            headers: ["Operación", "Complejidad", "Semántica"],
            rows: [
              ["`pool = Pool[T].new`", "O(1)", "Crea un pool generacional contiguo vacío (se libera automáticamente por RAII `Drop`)."],
              ["`h = pool.insert!(val)`", "O(1) amortizado", "Guarda `val` (reutilizando ranuras libres) y devuelve un `Handle[T]` `Copy` de 8 bytes."],
              ["`pool[h]` / `pool[h].campo = ...`", "O(1)", "Lectura o mutación directa in-place verificada por generación (**aborta inmediatamente si el handle es obsoleto o inválido**)."],
              ["`pool.contains?(h)` / consulta segura `Option` (`pool.get(h)`)", "O(1)", "Comprueba ocupación de `h.idx` Y `slot.gen == h.gen` sin abortar. Protege `pool[h]` con `pool.contains?(h)` cuando el handle pueda estar obsoleto (o usa `FixedPool64.get(idx) -> Option[Int64]` en `std.core.mem`)."],
              ["`pool.remove!(h) -> Bool`", "O(1)", "Destruye el nodo, añade la ranura a la lista libre e incrementa su generación."],
              ["`h.idx`, `h.gen`, `pool.size`", "O(1)", "Inspecciona el índice de 32 bits, la generación de 32 bits y el conteo de nodos activos."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Consulta segura con `Option` vs `pool[h]`",
            text: "Indexar `pool[h]` afirma que `h` sigue vivo y **aborta** ante un handle obsoleto o fuera de rango—ideal cuando tu algoritmo garantiza el invariante del grafo. Si un handle pudo haberse eliminado en otro punto, comprueba antes `pool.contains?(h)` (devolviendo `Option[T]` con `if pool.contains?(h) then Some(pool[h]) else None end`, o `.get(idx)` en `std.core.mem.FixedPool64`) en lugar de indexar a ciegas."
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_graph_demo.dm",
            doctest: true,
            code: "module PoolGraphDemo\n\nstruct Node\n  name: String\n  weight: Int64\n  parent: Handle[Node]\nend\n\ndef main -> Int64\n  pool = Pool[Node].new\n  nil_h = Handle[Node].new\n\n  root  = pool.insert!(Node.new(name: \"Root\".to_string,  weight: 100, parent: nil_h))\n  left  = pool.insert!(Node.new(name: \"Left\".to_string,  weight: 40,  parent: root))\n  right = pool.insert!(Node.new(name: \"Right\".to_string, weight: 60,  parent: root))\n\n  # Mutación in-place O(1) a través de handle generacional\n  pool[left].weight += 15\n  assert pool[left].weight == 55\n  assert pool[pool[right].parent].name == \"Root\"\n\n  # Borrado O(1): incrementa la generación de la ranura e invalida `left`\n  assert pool.remove!(left)\n  assert !pool.contains?(left)\n\n  # Reutilizar la ranura física asigna una generación nueva -> cero bugs ABA\n  reborn = pool.insert!(Node.new(name: \"Reborn\".to_string, weight: 99, parent: root))\n  assert !pool.contains?(left)\n  assert pool.contains?(reborn)\n  puts \"Reused slot idx=#{reborn.idx} gen=#{reborn.gen} (old gen=#{left.gen}, alive?=#{pool.contains?(left)})\"\n  0\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.3 Compartición Inmutable Acíclica con Shared[T] (Roadmap y Patrones Actuales)
      // -----------------------------------------------------------------------
      {
        id: "shared-acyclic-rc",
        title: "Compartición Inmutable Acíclica con `Shared[T]`",
        blocks: [
          {
            type: "concept",
            why: "A veces una instantánea inmutable de configuración, una tabla de rutas o un evento de telemetría debe compartirse entre múltiples lectores o tareas en segundo plano sin clonar el payload completo.",
            when: "`Shared[T]` forma parte del diseño acíclico-RC de Capa 4 de Demantoid para compartición inmutable entre múltiples dueños. Hoy en día, `Shared[T]` es reconocido por el verificador de tipos y figura en el **roadmap de codegen y runtime**.",
            how: "Por diseño, `Shared[T]` expone únicamente acceso **inmutable** con conteo de referencias atómico (ARC), haciendo imposibles los ciclos mutables por construcción. Mientras se completa el soporte de codegen/runtime de `Shared[T]`, Demantoid ya ofrece tres alternativas zero-GC en producción para compartir datos entre workers de `task_scope`."
          },
          {
            type: "callout",
            kind: "info",
            title: "Estado Actual y Qué Usar Hoy Entre Workers de `task_scope`",
            text: "`Shared[T]` está reconocido en el typechecker como parte del diseño de Capa 4 y está en el roadmap de codegen/runtime. Hoy, para compartir datos entre workers de `task_scope` ([Cap. 4.1](#guide/concurrency-task-scope)), utiliza:<br>1. **`String` COW O(1)** para instantáneas de texto inmutables (clonar incrementa un refcount atómico en O(1)),<br>2. **`s.spawn(take x) do |mut x| ... end`** para transferir propiedad de `Array[T]` o structs en O(1) sin copias a un worker, o<br>3. **`Locked[T].lock!`** (`std.sync.mutex`) para estado compartido mutable sincronizado sin exigir restricción `Clone`."
          },
          {
            type: "table",
            caption: "Matriz de decisión arquitectónica: eligiendo la estrategia de memoria adecuada",
            headers: ["Patrón / Requisito", "Usa Esta Primitiva", "Por qué"],
            rows: [
              ["Structs por defecto, archivos, sockets, colecciones locales", "**Capa 1 (MVS Normal):** `T`, `mut T`, `take T`, `impl Drop`", "Costo cero, LLVM `noalias`, RAII LIFO determinista."],
              ["Parsing zero-copy, slicing, parámetros string de solo lectura", "**Capa 2 (Vistas):** `StrView`, `Bytes`, `view struct`", "0 reservas en heap, 0 copias, 0 lifetimes `<'a>`."],
              ["Muchos strings efímeros en una petición/frame/pasada", "**Capa 3 (`region`):** `region do |arena|`", "Bump O(1) + liberación masiva O(1), cero fragmentación."],
              ["Grafos, punteros al padre, ASTs, entidades ECS", "**Capa 4 (`Pool[T]`):** `Pool[T]` + `Handle[T]`", "Contiguo en caché, cero ciclos, checks generacionales O(1)."],
              ["Árboles dinámicos JSON/TOML/YAML sin churn por nodo", "**Arena (`std.data.value`):** `ValueArena`", "Arena plana indexada en O(1) para documentos heterogéneos; se libera de una sola vez."],
              ["Estado compartido entre hilos de `task_scope`", "**Capa 5 (`std.sync`):** `String` COW, `s.spawn(take x)`, `Locked[T].lock!`, `Channel[T]`", "Concurrencia multinúcleo libre de data races (`M0010`) hoy; `Shared[T]` ARC está en roadmap."],
              ["Tiempo real estricto, IRQs, kernels, Wasm32", "**Bare-Metal (`no_alloc`):** `no_alloc` + `FixedArray`", "Prueba en compilación de 0 reservas en heap."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuál es la ventaja principal de `region do |arena|` frente a reservar decenas de `String`s temporales en el heap general?",
        options: [
          "Los strings de región se pueden retornar libremente fuera del bloque `region` sin copiar",
          "Reserva bump contigua en O(1) con alta localidad de caché y una única liberación masiva O(1) al llegar a `end`",
          "Activa un recolector de basura dentro del bloque",
          "Permite mutar parámetros inmutables"
        ],
        answerIndex: 1,
        explanation:
          "Las regiones léxicas convierten las reservas temporales por fase en avances de puntero O(1) y reclaman todo el bloque determinísticamente en `end`."
      },
      {
        question: "¿Cómo evita `Pool[T]` + `Handle[T]` el bug ABA cuando una ranura borrada se reutiliza con un nuevo `insert!`?",
        options: [
          "Nunca reutiliza ranuras liberadas",
          "Pausa todos los hilos para escanear la pila buscando handles viejos",
          "Cada `Handle[T]` guarda `(idx, gen)` y `remove!` incrementa la generación de la ranura, así `pool.contains?(old_h)` retorna `false` incluso tras reutilizarla",
          "Envuelve cada nodo en `Shared[T]`"
        ],
        answerIndex: 2,
        explanation:
          "Como la ranura reutilizada recibe una generación estrictamente nueva, cualquier handle obsoleto falla la comprobación O(1) `slot.gen == h.gen`."
      },
      {
        question: "¿Por qué `Shared[T]` no puede fugar memoria mediante ciclos de referencias?",
        options: [
          "Demantoid ejecuta un GC detector de ciclos en segundo plano",
          "`Shared[T]` solo permite acceso inmutable, por lo que no puedes mutar un `Shared[T]` existente para apuntar de vuelta a sí mismo",
          "`Shared[T]` está limitado a enteros primitivos",
          "`Shared[T]` expira automáticamente tras 1 segundo"
        ],
        answerIndex: 1,
        explanation:
          "Sin mutabilidad interior dentro de `Shared[T]`, los grafos de referencias son acíclicos por construcción; para grafos cíclicos se usa `Pool[T]` + `Handle[T]`."
      },
      {
        question: "¿Cuál es el tamaño y copiabilidad de `Handle[T]`?",
        options: [
          "24 bytes, solo movimiento",
          "8 bytes `(idx: UInt32, gen: UInt32)`, `Copy`",
          "16 bytes, vista de segunda clase no escapable",
          "32 bytes con cabecera de mutex"
        ],
        answerIndex: 1,
        explanation:
          "`Handle[T]` es un valor `Copy` compacto de 8 bytes que puede almacenarse libremente en structs persistentes, arrays y otros nodos del pool."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 3.4: MODO BARE-METAL no_alloc Y EL MOTOR DE MEMORIA DME
  // ===========================================================================
  {
    slug: "no-alloc-and-dme",
    part: "bloque-3",
    number: "3.4",
    title: "Modo Bare-Metal `no_alloc` y el Motor de Memoria DME",
    shortTitle: "no_alloc y DME",
    level: "Avanzado",
    readMinutes: 14,
    cardSummary:
      "Garantiza cero reservas en heap en tiempo de compilación con `no_alloc` por módulo, verifica invariantes bare-metal en ARM64/ARM32/RISC-V/Wasm32 y ajusta el asignador Rust puro DME con `--alloc-profile`.",
    summary:
      "Desde kernels y rutinas IRQ sin asignador (`no_alloc` + los 9 módulos stdlib `no_alloc` + ring buffers `FixedArray` verificados) hasta la sintonización del motor de memoria DME con `--alloc-profile balanced | low-footprint | throughput | realtime`.",
    badges: ["no_alloc", "9 Módulos Core", "ARM64 / ARM32", "Asignador DME", "--alloc-profile"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.4.1 no_alloc a Nivel de Módulo
      // -----------------------------------------------------------------------
      {
        id: "module-no-alloc",
        title: "`no_alloc` a Nivel de Módulo: Garantía de Cero Heap en Compilación",
        blocks: [
          {
            type: "concept",
            why: "En kernels de SO, manejadores de interrupción (IRQs), DSP de audio, microcontroladores y Wasm32 sin asignador, un único `malloc` accidental—como una interpolación de string olvidada—puede provocar un deadlock, un fallo fatal o romper presupuestos de tiempo real.",
            when: "Coloca `no_alloc` inmediatamente debajo de `module MiDriver` siempre que un módulo deba ejecutarse 100% en memoria de stack y estática sin reservas dinámicas en heap.",
            how: "`dm check` rechaza estáticamente todo constructor en heap, contenedor dinámico, interpolación de strings o llamada a funciones que reserven memoria, y propaga hechos `nofree`/`nosync` hacia LLVM 23."
          },
          {
            type: "table",
            caption: "Construcciones permitidas frente a prohibidas en un módulo `no_alloc`",
            headers: ["Permitido en `no_alloc` (0 heap)", "Prohibido en `no_alloc` (rechazado por `dm check`)"],
            rows: [
              [
                "Todos los escalares (`Int8..128`, `UInt8..128`, `Size`, `USize`, `Float16/32/64`, `Bool`, `Char`), tuplas, `struct`, `enum`, `Option[T]`, `Result[T, E]`",
                "`Array[T].new`, literales de array en heap, `.push!`, `.resize!`, `.map`, `.select`"
              ],
              [
                "`FixedArray[T, N]`, buffers en stack (`RingBuf64/256`, `FixedPool64`, `BumpArena256` de `std.core.mem`), `#[repr(C, align(N))]`",
                "`String.new`, `String.with_capacity`, `<<`, `push!`, `clone`, concatenación e interpolación `\"#{expr}\"`"
              ],
              [
                "Vistas de 2ª clase: `StrView`, `Bytes`, `Slice[T]`, `view struct`, `view def`, literales `.rodata`, `ffi.CStr`",
                "`Pool[T]`, `Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `Shared[T]`"
              ],
              [
                "Los **9 módulos stdlib `no_alloc`**: `std.core.bits`, `std.core.checksum`, `std.core.cpu`, `std.core.endian`, `std.core.mem`, `std.core.mmio`, `std.core.simd`, `std.math.decimal`, `std.sync.thread`",
                "`region do |arena|`, `Env.get`, `Math.fmt_f64` o cualquier función inferida como asignadora en heap"
              ]
            ]
          },
          {
            type: "compare",
            leftTitle: "err_noalloc.dm (inválido)",
            leftLang: "dm",
            leftCode: "module ForbiddenDriver\n  no_alloc\n\ndef alloc_on_baremetal(n: Int64) -> Int64\n  mut buf = String.new\n  buf.push!(\"boom\")\n  arr = Array[Int64].new\n  arr.push!(n)\n  msg = \"value=#{n}\"\n  msg.size\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check err_noalloc.dm\nerror: `String.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:5:13\n   |\n  5|   mut buf = String.new\n   |             ^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:6:3\n   |\n  6|   buf.push!(\"boom\")\n   |   ^^^^^^^^^\nerror: `Array.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:7:9\n   |\n  7|   arr = Array[Int64].new\n   |         ^^^^^^^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:8:3\n   |\n  8|   arr.push!(n)\n   |   ^^^^^^^^^\nerror: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:9:9\n   |\n  9|   msg = \"value=#{n}\"\n   |         ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.2 Ejemplo Bare-Metal no_alloc Verificado
      // -----------------------------------------------------------------------
      {
        id: "verified-no-alloc-ringbuf",
        title: "Ejemplo Bare-Metal `no_alloc` Verificado Formalmente",
        blocks: [
          {
            type: "p",
            text: "Combinar `no_alloc` con `FixedArray` y `verified total def` (como en `examples/04_baremetal_uart_ringbuf.dm` y `examples/05_zero_copy_packet_parser.dm`) ofrece una doble garantía en tiempo de compilación: **cero reservas en heap** Y **seguridad de límites demostrada matemáticamente**. Como el verificador nativo demuestra `tail < 64` y `@head < 64`, LLVM elimina por completo los checks de límites:"
          },
          {
            type: "code",
            lang: "dm",
            title: "baremetal_ringbuf_verified.dm",
            doctest: true,
            verify: true,
            code: "module BareMetalRingBuf\n  no_alloc\n\nstruct FixedRing64\n  data: FixedArray[UInt8, 64]\n  head: Int64\n  len: Int64\n\n  invariant @head >= 0 && @head < 64\n  invariant @len >= 0 && @len <= 64\nend\n\nimpl FixedRing64\n  pub def new -> FixedRing64\n    FixedRing64.new(data: FixedArray.filled(0_u8), head: 0, len: 0)\n  end\n\n  pub verified total def push!(byte: UInt8) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == 64\n\n    dist = 64 - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = byte\n    @len += 1\n    true\n  end\n\n  pub verified total def pop! -> res: UInt8?\n    ensures old(@len) == 0 ==> (res == nil && @len == 0)\n    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)\n\n    return nil if @len == 0\n\n    val = @data[@head]\n    @head = if @head + 1 == 64 then 0 else @head + 1 end\n    @len -= 1\n    Some(val)\n  end\nend\n\n# Helper verificado de límites de paquete zero-copy en modo `no_alloc`\npub verified total def payload_span(frame_len: Int64, hdr_len: Int64) -> span: Int64\n  requires frame_len >= 0 && hdr_len >= 0\n  ensures  span >= 0 && span <= frame_len\n  if hdr_len > frame_len\n    0\n  else\n    frame_len - hdr_len\n  end\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.3 Validación Cruzada y Compilación Bare-Metal
      // -----------------------------------------------------------------------
      {
        id: "cross-checking-bare-metal",
        title: "Validación Cruzada y Compilación para Targets Bare-Metal",
        blocks: [
          {
            type: "p",
            text: "Antes de grabar firmware o desplegar en hardware embebido, valida tus módulos `no_alloc` contra el ancho de puntero y ABI del destino con `dm check --target arm64`, o emite archivos objeto bare-metal para `arm32`, `riscv64` y `wasm32` (consulta [Cap. 4.5](#guide/cross-compilation) para la matriz completa de 6 targets):"
          },
          {
            type: "code",
            lang: "bash",
            title: "Validación cruzada y verificación de código bare-metal",
            code: "# 1. Comprueba tipos y `no_alloc` para ARM64 y ARMv7 de 32 bits\ndm check --target arm64 examples/04_baremetal_uart_ringbuf.dm\ndm check --target arm32 examples/04_baremetal_uart_ringbuf.dm\n\n# 2. Verifica formalmente todos los invariantes y contratos totales\ndm verify examples/04_baremetal_uart_ringbuf.dm\n\n# 3. Emite archivos objeto bare-metal verificados (sin heap de libc)\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm32   -O2 --emit-obj -o uart_arm32.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm64   -O2 --emit-obj -o uart_arm64.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target riscv64 -O2 --emit-obj -o uart_rv64.o"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.4 El Motor de Memoria de Demantoid (DME) y --alloc-profile
      // -----------------------------------------------------------------------
      {
        id: "dme-allocator-profiles",
        title: "El Motor de Memoria de Demantoid (DME) y `--alloc-profile`",
        blocks: [
          {
            type: "concept",
            why: "Ningún ajuste único del asignador sirve para toda carga: un CLI efímero o un contenedor con límite de memoria busca el mínimo RSS, un servidor analítico prefiere Transparent Huge Pages y cachés grandes, y un bucle de baja latencia o audio no tolera picos de minor page faults.",
            when: "Mantén el perfil `balanced` por defecto para aplicaciones generales, o pasa `--alloc-profile <perfil>` a `dm build` (o define `DM_ALLOC_PROFILE=<perfil>` en ejecución) según el presupuesto de memoria y latencia de tu despliegue.",
            how: "DME (`crates/demantoid-rt`) es el asignador por slabs y segmentos de Demantoid escrito en Rust puro, basado en **slabs por hilo sin locks (lock-free)**, **`AllocHint`s** de carga de trabajo y un **registro de segmentos radix de 2 bits en O(1) (`dme_owns_ptr`)** que distingue en una sola consulta la memoria de DME frente a los heaps de `libc` o librerías C. El perfil elegido ajusta la caché de slices libres calientes, segmentos en caché, agresividad de decommit al SO, sugerencias de Huge Pages (`MADV_HUGEPAGE`) y pre-faulting de escritura (`MADV_POPULATE_WRITE`)."
          },
          {
            type: "table",
            caption: "Perfiles del asignador DME (`--alloc-profile` / `DM_ALLOC_PROFILE`)",
            headers: ["Perfil", "Caché de Slices Libres", "Segmentos en Caché", "Decommit al SO y Hints VM", "Mejor Carga de Trabajo"],
            rows: [
              [
                "`balanced` *(por defecto)*",
                "**2 MiB** *(32 slices)*",
                "Hasta 2",
                "Decommit perezoso al SO",
                "Servicios de propósito general, apps de escritorio y binarios cotidianos."
              ],
              [
                "`low-footprint`",
                "**64 KiB** *(1 slice)*",
                "0",
                "Decommit inmediato al SO + libera el último segmento vacío",
                "CLIs, funciones serverless y contenedores con límites estrictos de RSS."
              ],
              [
                "`throughput`",
                "**4 MiB** *(64 slices)*",
                "Hasta 4",
                "Decommit perezoso + Transparent Huge Pages (`MADV_HUGEPAGE`)",
                "Servidores intensivos en memoria, compiladores y analítica batch."
              ],
              [
                "`realtime`",
                "**2 MiB** *(32 slices)*",
                "Hasta 4",
                "Pre-faulting de segmentos nuevos (`MADV_POPULATE_WRITE`)",
                "Motores de baja latencia, HFT y bucles en tiempo real sensibles a page faults."
              ]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Selección de perfil DME y activación de trampas de depuración FFI",
            code: "# Fija un perfil al compilar el binario\ndm build -O3 --alloc-profile low-footprint src/cli.dm -o bin/cli\ndm build -O3 --alloc-profile throughput    src/server.dm -o bin/server\ndm build -O3 --alloc-profile realtime      src/engine.dm -o bin/engine\n\n# O sobreescribe el perfil `balanced` en ejecución vía variable de entorno\nDM_ALLOC_PROFILE=low-footprint ./bin/app\n\n# Activa cuarentena DME + comprobaciones `[DME FFI TRAP]` entre asignadores\nDM_ALLOC_DEBUG=1 ./bin/app\ndm test --ffi-debug"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Aislamiento de Asignadores y `[DME FFI TRAP]` (`DM_ALLOC_DEBUG=1` / `--ffi-debug`)",
            text: "La memoria de DME es completamente disjunta de `malloc`/`free` de `libc` y de heaps C de terceros (`sqlite3_free`, `OPENSSL_free`). Activar `DM_ALLOC_DEBUG=1` (o ejecutar `dm test --ffi-debug`) habilita cuarentena con envenenamiento de bloques liberados y validación O(1) con `dme_owns_ptr`—abortando de inmediato con `[DME FFI TRAP]` si memoria C externa se pasa a DME o viceversa. Consulta [Cap. 4.3 — C FFI y Auditoría](#guide/c-ffi-and-audit) para los envoltorios RAII (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.5 Patrones de Bucles Calientes con Cero Reservas
      // -----------------------------------------------------------------------
      {
        id: "zero-alloc-hot-loops",
        title: "Patrones de Bucles Calientes con Cero Reservas",
        blocks: [
          {
            type: "p",
            text: "Incluso fuera de módulos `no_alloc`, combinar las primitivas de Capas 1–3 permite que tus bucles calientes corran con **0 reservas en heap por iteración**. Seis patrones idiomáticos cubren casi todo bucle crítico: (1) pre-reservar con `String.with_capacity(n)` / `Array.with_capacity(n)` fuera del bucle y reiniciar con `.clear!`, (2) consultar `Map[String, V]` con `StrView` (búsqueda heterogénea), (3) mantener acumuladores acotados en stack con `FixedArray`, (4) aislar strings temporales en una `region`, (5) encadenar iteradores perezosos de `std.col.iter` y (6) transferir buffers terminados en O(1) con `take`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "zero_alloc_hot_loops.dm",
            doctest: true,
            code: "module ZeroAllocHotLoops\nimport std.col.map\nimport std.col.iter\n\nstruct Batch\n  items: Array[Int64]\nend\n\ndef main -> Int64\n  # 1. Pre-reserva + `.clear!` para reutilizar capacidad en heap (0 reallocs)\n  line_buf = String.with_capacity(64_u64)\n  scratch  = Array[Int64].with_capacity(16_u64)\n\n  # 2. Búsqueda heterogénea en `Map[String, Int64]` con `StrView` (0 reservas de String)\n  routes = Map[String, Int64].new\n  routes.set!(\"/health\".to_string, 200)\n  routes.set!(\"/metrics\".to_string, 200)\n\n  # 3. `FixedArray` solo en stack para acumuladores acotados\n  counts: FixedArray[Int64, 4] = FixedArray.filled(0)\n\n  for i in 0...3\n    line_buf.clear!\n    line_buf << \"/health\"\n    view: StrView = line_buf\n    status = routes.get(view) ?? 404\n    assert status == 200\n\n    scratch.clear!\n    scratch.push!(i + 1)\n    scratch.push!((i + 1) * 10)\n    counts[i] = scratch[0] + scratch[1]\n\n    # 4. `region` léxica para strings temporales por iteración (bump O(1) + free O(1))\n    region do |arena|\n      tag = arena.alloc_string(\"iter_#{i}\")\n      assert tag.size > 0\n    end\n  end\n\n  # 5. Iterador perezoso (`std.col.iter.TakeIter`): 0 `Array`s intermedios\n  taken = iter.TakeIter[iter.RangeIter, Int64].from_iter(iter.range_iter(1, 10), 5)\n  total = 0\n  while Some(x) = taken.next!\n    total += x\n  end\n  assert total == 15\n\n  # 6. `take` mueve `Array[Int64]` en O(1) en lugar de clonar en profundidad O(N)\n  batch = Batch.new(items: take scratch)\n  assert batch.items.size == 2_u64 && counts[2] == 33\n  puts \"hot_loop ok: total=#{total} batch=#{batch.items.size}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuál de las siguientes opciones SÍ está permitida dentro de un módulo que declara `no_alloc`?",
        options: [
          "`msg = \"id=#{n}\"` (interpolación de string)",
          "`pool = Pool[Node].new`",
          "`FixedArray[UInt8, 64]`, `StrView`, `Bytes`, `view struct` y los 9 módulos stdlib `no_alloc` (`std.core.*`, `std.math.decimal`, `std.sync.thread`)",
          "`region do |arena| ... end`"
        ],
        answerIndex: 2,
        explanation:
          "En `no_alloc` solo se permiten tipos en stack/estáticos, vistas, literales `.rodata` y los 9 módulos stdlib `no_alloc`; cualquier reserva dinámica es rechazada por `dm check`."
      },
      {
        question: "¿Por qué conviene ejecutar `dm check --target arm32` o `dm check --target arm64` al escribir código bare-metal `no_alloc`?",
        options: [
          "Porque `no_alloc` se ignora en `x86_64`",
          "Para validar anchos de puntero/`Size`, layouts ABI y cumplimiento de `no_alloc` del target antes de emitir archivos objeto",
          "Porque `dm verify` solo funciona en ARM",
          "Para activar el recolector de basura en destinos embebidos"
        ],
        answerIndex: 1,
        explanation:
          "La validación cruzada con `--target` comprueba tempranamente diferencias de `Size` entre 32 y 64 bits, layouts de structs y ramas `#[cfg]` específicas del destino."
      },
      {
        question: "¿Qué perfil `--alloc-profile` de DME deberías elegir para un contenedor con poca RAM o un CLI donde minimizar RSS es prioritario?",
        options: [
          "`throughput`",
          "`realtime`",
          "`low-footprint`",
          "`balanced`"
        ],
        answerIndex: 2,
        explanation:
          "`low-footprint` reduce la caché caliente a 64 KiB, mantiene 0 segmentos cacheados y devuelve inmediatamente la memoria liberada al SO."
      },
      {
        question: "¿Qué hace `--alloc-profile realtime` para eliminar picos de latencia por minor page faults?",
        options: [
          "Desactiva la memoria virtual en el kernel del SO",
          "Hace pre-faulting de los segmentos recién asignados con `MADV_POPULATE_WRITE` mientras conserva hasta 4 segmentos en caché",
          "Fuerza a todas las funciones al modo `no_alloc`",
          "Ejecuta un compactador stop-the-world cada milisegundo"
        ],
        answerIndex: 1,
        explanation:
          "El pre-faulting mediante `MADV_POPULATE_WRITE` mapea las páginas físicas por adelantado en lugar de sufrir fallos de página dentro de bucles críticos."
      }
    ]
  }
];
