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
    readMinutes: 16,
    cardSummary:
      "Empieza desde la intuición de valores independientes y avanza paso a paso por `x: T`, `mut`, `take`, `uses(@campo)`, las 3 categorías de tipos, errores reales de `dm check` y limpieza determinista LIFO (`Drop` y `defer`).",
    summary:
      "Guía paso a paso para entender el modelo de memoria de Demantoid sin GC ni lifetimes `<'a>`: el modelo mental de valores independientes (MVS), cómo pasar datos a funciones uno por uno (`x: T`, `mut`, `take`, `uses`), cuándo un tipo copia, clona o mueve, cómo el compilador rechaza bugs de memoria y cómo funciona la limpieza automática LIFO con `impl Drop` y `defer`.",
    badges: ["Capa 1 MVS", "mut / take / uses", "Cero <'a>", "RAII LIFO", "LLVM noalias"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.1.1 La Idea Central: ¿Qué es MVS? (Modelo Mental en 2 Minutos)
      // -----------------------------------------------------------------------
      {
        id: "mvs-mental-model",
        title: "La Idea Central: ¿Qué es MVS? (Modelo Mental en 2 Minutos)",
        blocks: [
          {
            type: "p",
            text: "Antes de ver reglas del compilador o capas de memoria, quédate con una sola idea sencilla. Cuando escribes `a = 5; b = a; b = 10`, nadie se sorprende de que `a` siga valiendo `5`: los números son **valores independientes**."
          },
          {
            type: "p",
            text: "En muchos lenguajes (Java, Python, JavaScript o punteros en Go/C++), los objetos y listas rompen esa intuición: `b = a` hace que dos variables apunten al mismo bloque en memoria. Cambiar `b` puede modificar `a` en silencio desde otra parte del programa. A eso se le llama **aliasing mutable**, y es el origen clásico de bugs sutiles, carreras de datos y punteros colgantes."
          },
          {
            type: "p",
            text: "**Mutable Value Semantics (MVS)** lleva la intuición de los números a *todos* tus datos (`struct`s, `String`, `Array[T]`, `Map`): cada variable es dueña de un valor independiente. Si modificas `b`, `a` jamás cambia por sorpresa:"
          },
          {
            type: "code",
            lang: "dm",
            title: "value_independence.dm — Cada variable posee su propio valor",
            doctest: true,
            code: "module ValueIndependence\n\ndef main -> Int64\n  a = [1, 2, 3]\n  b = a          # `b` recibe su propia copia independiente\n  b.push!(4)\n\n  # Modificar `b` jamás altera `a`\n  assert a.size == 3\n  assert b.size == 4\n  puts \"a=#{a.size} elementos, b=#{b.size} elementos\"\n  0\nend",
            caption: "Salida: `a=3 elementos, b=4 elementos`. Sin referencias compartidas ocultas ni sorpresas a distancia."
          },
          {
            type: "callout",
            kind: "tip",
            title: "¿Entonces Demantoid copia el array cada vez que lo paso a una función? ¡No!",
            text: "No tienes que escribir `&`, `ref` ni `const`: **pasar una variable a una función (`sumar(nums)`) es una referencia de solo lectura por defecto (O(1), 0 copias)**, equivalente a `&T` en Rust o `const T&` en C++. La copia solo ocurre cuando realmente creas un **segundo dueño independiente** (como `b = a` o guardarlo en un `struct` sin `take`)."
          },
          {
            type: "p",
            text: "A partir de esta idea, toda la **Capa 1** de Demantoid se reduce a **3 reglas claras**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Un solo dueño**: cada valor pertenece exactamente a una variable. Cuando esa variable sale de su bloque, su memoria (o archivo/socket) se libera al instante — sin Garbage Collector.",
              "**Préstamos explícitos y exclusivos**: por defecto las funciones solo *leen* sus argumentos (`x: T`). Si una función va a modificar tu variable, debe decir `mut` tanto en la firma como en la llamada, y el compilador impide pasar la misma variable dos veces como `mut`.",
              "**Sin referencias guardadas en structs**: un `struct` normal siempre es dueño de sus campos. Por eso nunca tendrás que escribir anotaciones de lifetime `<'a>` como en Rust."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.2 El Mapa Completo: Las 5 Capas de Memoria (+ no_alloc)
      // -----------------------------------------------------------------------
      {
        id: "five-layer-architecture",
        title: "El Mapa Completo: Las 5 Capas de Memoria (+ `no_alloc`)",
        blocks: [
          {
            type: "p",
            text: "No necesitas memorizar las 5 capas hoy: **el 80 % de tu código diario vive en la Capa 1** (este capítulo). Demantoid te ofrece capas adicionales solo para los casos concretos que las requieren, y cada una se explica con calma en los siguientes capítulos:"
          },
          {
            type: "table",
            caption: "Mapa de las 5 capas de memoria MVS (y dónde se estudia cada una)",
            headers: ["Capa", "Cuándo la necesitas", "Primitivas principales", "Dónde se estudia"],
            rows: [
              [
                "**Capa 1 · Propiedad + RAII**",
                "Código diario: structs, colecciones, árboles recursivos propios (ASTs), archivos y sockets.",
                "`x: T`, `mut`, `take`, `uses(@f)`, `Box[T]`/`indirect`, `Drop`, `defer`",
                "**Este capítulo (3.1)**"
              ],
              [
                "**Capa 2 · Vistas de 2ª Clase**",
                "Leer subcadenas, slices de bytes o recorrer nodos de un `Pool` sin copiar memoria.",
                "`StrView`, `Bytes`, `Slice[T]`, `view struct`, `PoolCursor[T]`",
                "[Cap. 3.2](#guide/second-class-views)"
              ],
              [
                "**Capa 3 · Regiones Léxicas**",
                "Crear muchos objetos temporales por petición o frame y liberarlos de golpe.",
                "`region do |arena| ... end`",
                "[Cap. 3.3](#guide/regions-and-pools)"
              ],
              [
                "**Capa 4 · Pools Generacionales**",
                "Grafos cíclicos, objetivos compartidos o árboles con puntero al padre.",
                "`Pool[T]` + `Handle[T]?` *(8 B niche)* + `pool.at(h)`",
                "[Cap. 3.3](#guide/regions-and-pools)"
              ],
              [
                "**Capa 5 · Concurrencia Estructurada**",
                "Trabajo en paralelo en múltiples núcleos sin data races.",
                "`task_scope`, `Channel[T]`, `Locked[T]`, `Atomic*`",
                "[Cap. 4.1](#guide/concurrency-task-scope)"
              ],
              [
                "**Modo Bare-Metal (`no_alloc`)**",
                "Firmware, kernels, drivers o Wasm donde está prohibido el heap.",
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*`",
                "[Cap. 3.4](#guide/no-alloc-and-dme)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Bonus: por qué esto también ayuda al verificador y a LLVM 23",
            text: "Como dos parámetros `mut` nunca pueden apuntar al mismo dato, el verificador formal ([Cap. 5.1](#guide/formal-verification-1)) demuestra contratos sin preocuparse por aliasing, y LLVM 23 ([Cap. 5.3](#guide/llvm-proof-optimization)) recibe automáticamente `noalias` y `readonly` para generar código máquina más rápido."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 Cómo Pasan los Datos a una Función (Paso a Paso)
      // -----------------------------------------------------------------------
      {
        id: "parameter-passing-modes",
        title: "Cómo Pasan los Datos a una Función (Paso a Paso)",
        blocks: [
          {
            type: "p",
            text: "Cuando llamas a una función en Demantoid, el compilador te exige dejar claro **qué va a hacer la función con cada argumento**: solo leerlo, modificarlo en el sitio o quedarse con su propiedad. Vamos a ver cada modo por separado, del más común al más específico."
          },
          {
            type: "h3",
            text: "Paso 1 · Referencia de solo lectura (`x: T`, por defecto) vs Mutación (`mut x: T`)"
          },
          {
            type: "p",
            text: "¿Cómo pasas un `Array[Int64]`, un `Map` o un `struct` grande como **referencia de solo lectura sin hacer copias**? **Simplemente lo pasas tal cual**, sin ninguna palabra clave extra. En Demantoid, todo parámetro normal `x: T` es automáticamente un préstamo de solo lectura (`readonly` en LLVM: **0 copias, 0 allocaciones**)."
          },
          {
            type: "p",
            text: "En cambio, si quieres que la función modifique tu variable original en el sitio (también con **0 copias**), escribes `mut` **tanto en la firma como en la llamada** — así cualquiera que lea la llamada sabe al instante qué variables pueden cambiar:"
          },
          {
            type: "code",
            lang: "dm",
            title: "step1_read_and_mut.dm — Referencia de solo lectura (`x: T`, 0 copias) y mutación explícita (`mut x: T`)",
            doctest: true,
            code: "module Step1ReadAndMut\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\n# Parámetro normal `xs: Array[Int64]` = referencia de solo lectura (0 copias, como `&Vec<i64>`)\ndef sum_all(xs: Array[Int64]) -> Int64\n  total = 0\n  for x in xs\n    total += x\n  end\n  total\nend\n\n# Igual para cualquier struct: `acc: Account` se presta solo para lectura (0 copias)\ndef summary(acc: Account) -> String\n  \"#{acc.owner}: $#{acc.balance}\"\nend\n\n# Para modificar in-place (también 0 copias), escribe `mut` en la firma Y en la llamada\ndef deposit!(mut acc: Account, amount: Int64)\n  acc.balance += amount\nend\n\n# Dos parámetros `mut` son siempre disjuntos (LLVM `noalias`)\ndef transfer!(mut src: Account, mut dst: Account, amount: Int64) -> Bool\n  return false if amount <= 0 || src.balance < amount\n  src.balance -= amount\n  dst.balance += amount\n  true\nend\n\ndef main -> Int64\n  nums = [10, 20, 30, 40]\n  # `nums` NO se copia ni se mueve: se pasa por referencia de solo lectura\n  assert sum_all(nums) == 100 && nums.size == 4\n\n  # Las variables locales son mutables por defecto\n  alice = Account.new(owner: \"Alice\".to_string, balance: 500)\n  bob   = Account.new(owner: \"Bob\".to_string,   balance: 200)\n\n  deposit!(mut alice, 50)\n  ok = transfer!(mut alice, mut bob, 150)\n  assert ok && alice.balance == 400 && bob.balance == 350\n\n  puts summary(alice)\n  puts summary(bob)\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Regla fácil de recordar: locales vs parámetros",
            text: "Las **variables locales** (`alice = Account.new(...)`) son mutables por defecto: no hace falta escribir `mut` al crearlas. En cambio, los **parámetros** son inmutables por defecto: si una función va a modificar un argumento, exige `mut` en la definición (`def deposit!(mut acc: Account, ...)`) y en el punto de llamada (`deposit!(mut alice, 50)`)."
          },
          {
            type: "h3",
            text: "Paso 2 · Entregar la propiedad sin copiar (`take x: T`)"
          },
          {
            type: "p",
            text: "A veces no quieres «prestar» un valor y recuperarlo después: quieres **entregarlo definitivamente** (por ejemplo, cerrar una cuenta o meter un `Array[T]` grande dentro de un struct sin copiarlo). Para eso existe `take`: mueve la propiedad en O(1) sin copias, y el compilador prohíbe volver a usar la variable original:"
          },
          {
            type: "code",
            lang: "dm",
            title: "step2_take_move.dm — Transferencia explícita de propiedad con `take`",
            doctest: true,
            code: "module Step2TakeMove\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\n# `take` transfiere la propiedad en O(1) sin copiar; `close_account` se vuelve dueño de `acc`\ndef close_account(take acc: Account) -> Int64\n  acc.balance\nend\n\ndef main -> Int64\n  alice = Account.new(owner: \"Alice\".to_string, balance: 350)\n\n  final_bal = close_account(take alice)\n  # A partir de aquí, `alice` ya fue movida: volver a usarla da error M0001\n  assert final_bal == 350\n  puts \"Cuenta cerrada con saldo final: #{final_bal}\"\n  0\nend"
          },
          {
            type: "h3",
            text: "Paso 3 · Control fino en métodos: lista blanca de campos (`uses(@campo)`)"
          },
          {
            type: "p",
            text: "**El problema:** en un `struct` con varios campos (como `Ledger` con `@fee_bps`, `@balances` y `@frozen`), un método normal dentro de `impl` puede leer o modificar **cualquier `@campo`** en silencio. Al leer solo la firma `def apply_fee!(mut target: Array[Int64])`, nadie sabe qué campos internos de `self` va a tocar — y si un dev modifica `@fee_bps` o lee `@frozen` por error, el compilador no te avisa."
          },
          {
            type: "p",
            text: "**La solución:** escribir `uses(...)` al inicio del método convierte la firma en una **lista blanca verificada por `dm check`**. Solo puedes acceder a los campos que declaras, y únicamente puedes escribir en los que llevan `mut`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`uses(@fee_bps)`**: el método **solo puede leer `@fee_bps`**. Intentar modificar `@fee_bps = 0` o tocar otro campo no listado (como `@frozen`) falla en compilación con `error[M0002]`.",
              "**`uses(mut @frozen)`**: permite modificar únicamente `@frozen` y bloquea el acceso a `@fee_bps` y `@balances`.",
              "**`uses(@fee_bps, mut @balances)`**: declara de un vistazo que el método lee `@fee_bps`, modifica `@balances` y no toca `@frozen`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "step3_uses_partial.dm — Restringir qué campos de `self` puede leer o mutar cada método",
            doctest: true,
            code: "module Step3UsesPartial\n\nstruct Ledger\n  fee_bps: Int64\n  balances: Array[Int64]\n  frozen: Bool\nend\n\nimpl Ledger\n  # Lista blanca: SOLO puede leer `@fee_bps`.\n  # Escribir `@fee_bps = 0` o leer `@frozen` aquí da error M0002 en `dm check`.\n  pub def apply_fee!(uses(@fee_bps), mut target: Array[Int64])\n    n = target.size.to_i64\n    for i in 0...n\n      amt = target[i]\n      target[i] = amt - (amt * @fee_bps) / 10_000\n    end\n  end\n\n  # Lista blanca con permiso de escritura SOLO en `@frozen`\n  pub def freeze!(uses(mut @frozen))\n    @frozen = true\n  end\n\n  # Declara ambos permisos: lee `@fee_bps`, muta `@balances` (no toca `@frozen`)\n  pub def settle_all!(uses(@fee_bps, mut @balances))\n    apply_fee!(mut @balances)\n  end\nend\n\ndef main -> Int64\n  ledger = Ledger.new(fee_bps: 100, balances: [10_000, 20_000], frozen: false)\n  ledger.settle_all!\n  assert ledger.balances[0] == 9_900 && ledger.balances[1] == 19_800\n  ledger.freeze!\n  assert ledger.frozen\n  0\nend"
          },
          {
            type: "table",
            caption: "Resumen de los 4 modos de paso de parámetros",
            headers: ["Modo", "Firma y llamada", "Qué hace", "Qué garantiza `dm check`"],
            rows: [
              [
                "**Solo lectura** *(por defecto)*",
                "`def f(x: T)` → `f(val)`",
                "Presta `val` sin copiar ni mover (`readonly` en LLVM).",
                "No puedes mutar `x`, ni pasar `mut x.campo`, ni moverlo con `take`."
              ],
              [
                "**Mutación exclusiva**",
                "`def f!(mut x: T)` → `f!(mut val)`",
                "Modifica `val` en el sitio (`noalias` en LLVM).",
                "Impide pasar `mut a` dos veces o mezclar `mut a` con otra lectura de `a`."
              ],
              [
                "**Transferencia (move)**",
                "`def f(take x: T)` → `f(take val)`",
                "Mueve la propiedad en O(1); `f` destruye el valor al terminar.",
                "Prohíbe reutilizar `val` después (`M0001`) y ejecuta `drop!` una sola vez."
              ],
              [
                "**Lista blanca de campos**",
                "`def m(uses(@a, mut @b))`",
                "Restringe el método a leer solo `@a` y mutar solo `@b`.",
                "Rechaza escribir en `@a` o acceder a cualquier campo no listado (`M0002`)."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.4 ¿Copia, Clona o Mueve? Las 3 Categorías de Tipos
      // -----------------------------------------------------------------------
      {
        id: "value-taxonomy-cheat-sheet",
        title: "¿Copia, Clona o Mueve? Las 3 Categorías de Tipos",
        blocks: [
          {
            type: "p",
            text: "Ya sabes pasar valores a funciones. La siguiente pregunta natural es: **¿qué pasa cuando asigno `b = a` o guardo una variable en un struct (`User.new(tags: tags)`)?** Todo tipo en Demantoid cae en exactamente una de **3 categorías**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Tipos `Copy` (pequeños y planos)**: números (`Int64`, `Float64`), `Bool`, `Char`, `Handle[T]` y vistas como `StrView`. Asignar copia unos pocos bytes en registros (0 heap); ambas variables siguen válidas.",
              "**Tipos propietarios clonables**: `String`, `Array[T]`, `Map[K, V]`, `Set[T]`, `Box[T]`/`indirect` y structs que los contienen. Asignar sin `take` **clona** para mantener independencia (`a` sigue siendo válida). Escribir **`take a`** evita la clonación y mueve en O(1).",
              "**Recursos solo-movimiento**: `File`, `Pool[T]`, handles de C o cualquier `struct` con `impl Drop`. No tendría sentido duplicar un archivo abierto en silencio, así que **siempre se mueven** y nunca se clonan implícitamente."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "three_categories_demo.dm — Copy vs clonado implícito vs `take` O(1)",
            doctest: true,
            code: "module ThreeCategoriesDemo\n\nstruct User\n  name: String\n  tags: Array[Int64]\nend\n\ndef main -> Int64\n  # 1. Copy (stack): copia trivial bit a bit\n  x = 42\n  y = x\n  assert x == 42 && y == 42\n\n  # 2a. String (COW O(1) + SSO 23B): clonar es casi gratis\n  label = \"admin\".to_string\n  label_copy = label\n\n  # 2b. Array[T] (NO es COW): sin `take` hace copia profunda O(N); con `take` mueve en O(1)\n  tags = [10, 20, 30]\n  u1 = User.new(name: label_copy, tags: tags)        # copia profunda O(N); `tags` sigue válido\n  u2 = User.new(name: take label, tags: take tags)   # movimiento O(1) sin copias; `tags` movido\n\n  assert u1.tags.size == 3 && u2.tags.size == 3\n  0\nend"
          },
          {
            type: "table",
            caption: "Resumen directo: ¿cuándo hay copia y cuándo NO hay copia? (ejemplo con `nums: Array[Int64]`)",
            headers: ["Qué escribes", "Qué pasa en memoria", "Costo"],
            rows: [
              ["`sum_all(nums)` *(parámetro normal `x: T`)*", "**Referencia de solo lectura** (`readonly` en LLVM, como `&T` o `const T&`). `nums` sigue válido.", "**O(1) · 0 copias**"],
              ["`sort!(mut nums)` *(parámetro `mut x: T`)*", "**Referencia mutable exclusiva** (`noalias` en LLVM, como `&mut T`).", "**O(1) · 0 copias**"],
              ["`User.new(tags: take nums)` / `f(take nums)`", "**Movimiento de propiedad** (`nums` ya no se puede volver a usar: `M0001`).", "**O(1) · 0 copias**"],
              ["`b = nums` o `User.new(tags: nums)` *(sin `take`)*", "**Clon** para que el destino sea un dueño independiente (`String` = COW O(1); `Array`/`Map` = copia profunda O(N)).", "**O(N) en `Array`**"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Trampa de rendimiento #1: `String` es COW O(1), `Array[T]` es copia profunda O(N) al guardarlo",
            text: "Recuerda la tabla de arriba: **pasar** un `Array[T]` a `def sum_all(xs: Array[Int64])` hace **0 copias**. La copia profunda O(N) solo ocurre al **asignarlo (`b = tags`) o guardarlo dentro de un struct/colección sin `take` (`User.new(tags: tags)`)**, porque `Array[T]` NO es COW (a diferencia de `String`, que usa COW O(1) + SSO de 23 bytes). Cuando ya no necesites el array local al guardarlo, escribe `take tags` para moverlo en **O(1) sin copiar nada**."
          },
          {
            type: "table",
            caption: "Hoja de referencia rápida: las 3 categorías de valores",
            headers: ["Categoría", "Ejemplos", "Al asignar / guardar (`b = a`, `S.new(f: a)`)", "Con `take a` o `return local`"],
            rows: [
              [
                "**1. `Copy`**",
                "Números, `Bool`, `Char`, `Handle[T]`, `StrView`, `Bytes`, structs POD",
                "Copia bit a bit (0 heap); `a` sigue válido.",
                "Siempre copia bit a bit trivial (0 heap)."
              ],
              [
                "**2. Propietario Clonable**",
                "`String` *(COW O(1))*, `Array[T]` *(copia profunda O(N))*, `Box[T]`/`indirect`, `Map`, `Set`, structs normales",
                "Clona `a` automáticamente (`a` sigue válido).",
                "`take a` y `return local` mueven en **O(1) sin copiar** (`M0001` si reutilizas `a`)."
              ],
              [
                "**3. Solo-Movimiento**",
                "`struct` con `impl Drop`, `Pool[T]`, `File`, handles FFI",
                "**Siempre mueve**, nunca clona en silencio (`M0001` si reutilizas, `M0006` si intentas sacarlo de un préstamo).",
                "Un único dueño; `drop!` corre exactamente una vez."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.5 ¿Qué Pasa Cuando Rompes una Regla MVS? (Sin Lifetimes <'a>)
      // -----------------------------------------------------------------------
      {
        id: "why-mvs-needs-no-lifetimes",
        title: "¿Qué Pasa Cuando Rompes una Regla MVS? (Sin Lifetimes `<'a>`)",
        blocks: [
          {
            type: "p",
            text: "Si vienes de Rust, quizá te preguntes: *¿cómo evita Demantoid punteros colgantes, invalidación de iteradores y aliasing sin genéricos `<'a>`?* El truco es que **ningún `struct` regular puede guardar referencias prestadas** y **todo préstamo dura solo una llamada**. Por eso el compilador (`dm check`) no necesita resolver grafos globales de lifetimes: le basta comprobar 4 reglas locales en cada llamada."
          },
          {
            type: "p",
            text: "Revisa una por una las 4 equivocaciones más frecuentes de la Capa 1 y el mensaje literal con el que `dm check` las detiene antes de compilar:"
          },
          {
            type: "contract_guard",
            eyebrow: "Reglas MVS · Rechazo en `dm check`",
            title: "4 errores reales de MVS bloqueados en compilación",
            subtitle: "En lugar de descubrir corrupción de memoria o use-after-free en producción, `dm check` rechaza cada violación con el código exacto (`M0001`–`M0004`) y cómo arreglarla. Explora cada caso:",
            cases: [
              {
                label: "1. Aliasing",
                errorCode: "M0004",
                intro: "Intentar pasar la misma variable `v1` **dos veces como `mut`** en la misma llamada (`transfer!(mut v1, mut v1)`). Esto rompería la exclusividad de mutación y el atributo LLVM `noalias`.",
                codeTitle: "m0004_alias.dm — Dos préstamos `mut` al mismo valor",
                stage: "Regla MVS 3",
                statusLabel: "✕ Aliasing MVS",
                bugLines: [13],
                code: "struct Vault\n  balance: Int64\nend\n\ndef transfer!(mut a: Vault, mut b: Vault)\n  a.balance -= 10\n  b.balance += 10\nend\n\ndef main\n  v1 = Vault.new(balance: 100)\n  # Bug: pasar `v1` dos veces como `mut` en la misma llamada\n  transfer!(mut v1, mut v1)\nend",
                command: "dm check m0004_alias.dm",
                output: "error[M0004]: cannot pass `mut v1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> m0004_alias.dm:13:21\n   |\n13 |   transfer!(mut v1, mut v1)\n   |                     ^^^^^^ second mutable access to `v1` in this call\n   |\n   = help: MVS requires exclusive mutable access: copy/clone one value or split into two separate calls",
                whyTitle: "Cómo corregirlo",
                explanation: "Pasa dos valores distintos (`transfer!(mut v1, mut v2)`), divide la operación en dos sentencias separadas o haz `.clone` si realmente necesitas dos copias independientes. Incluso pasar dos campos disjuntos del mismo struct (`swap!(mut p.x, mut p.y)`) dispara `M0004` porque la exclusividad se comprueba sobre el enlace raíz `p`: cópialos a locales o usa `uses(@x)` dentro de un método `impl`."
              },
              {
                label: "2. Usar tras take",
                errorCode: "M0001",
                intro: "Entregar la propiedad de `v1` a `consume(take v1)` y luego intentar leer `v1.name` en la línea siguiente, cuando `v1` ya no nos pertenece.",
                codeTitle: "m0001_use_after_take.dm — Uso después de mover",
                stage: "Propiedad movida",
                statusLabel: "✕ Use-after-move",
                bugLines: [12],
                code: "struct Vault\n  name: String\n  balance: Int64\nend\n\ndef consume(take v: Vault) -> Int64 = v.balance\n\ndef main\n  v1 = Vault.new(name: \"A\".to_string, balance: 100)\n  _ = consume(take v1)\n  # Bug: `v1` ya fue movida arriba con `take`\n  puts v1.name\nend",
                command: "dm check m0001_use_after_take.dm",
                output: "error[M0001]: use of moved value `v1` (ownership was already transferred via `take`)\n  --> m0001_use_after_take.dm:12:8\n   |\n12 |   puts v1.name\n   |        ^^ `v1` used here after move\n...\n10 |   _ = consume(take v1)\n   |               ------- `v1` was moved here\n   |\n   = help: ownership of this value was already transferred (via `take` or `consumes`); pass by borrow or `.clone` first if you need to reuse it",
                whyTitle: "Cómo corregirlo",
                explanation: "Si aún necesitas usar `v1` después, lee `v1.name` antes del `take`, cambia `consume` para que reciba un préstamo (`v: Vault`) en vez de `take`, o clona explícitamente."
              },
              {
                label: "3. Mut proyectado",
                errorCode: "M0003",
                intro: "Recibir un parámetro inmutable `v: Vault` e intentar colar un campo suyo (`mut v.name`) a una función que sí muta.",
                codeTitle: "m0003_projected_mut.dm — Mutar un campo de un parámetro inmutable",
                stage: "Mutabilidad proyectada",
                statusLabel: "✕ Parámetro inmutable",
                bugLines: [12],
                code: "struct Vault\n  name: String\nend\n\ndef rename!(mut s: String)\n  s << \"!\"\nend\n\n# `v: Vault` es un préstamo inmutable por defecto\ndef bad_project(v: Vault)\n  # Bug: no puedes prestar `mut v.name` si `v` no es `mut`\n  rename!(mut v.name)\nend",
                command: "dm check m0003_projected_mut.dm",
                output: "error[M0003]: cannot pass immutable parameter `v` as `mut` (MVS rule: declare parameter as `mut v`)\n  --> m0003_projected_mut.dm:12:11\n   |\n12 |   rename!(mut v.name)\n   |           ^^^^^^^^^^ `v` is immutable\n   |\n   = help: change the parameter declaration to `mut v`",
                whyTitle: "Cómo corregirlo",
                explanation: "La mutabilidad siempre se hereda desde el contenedor: si `bad_project` va a modificar `v.name`, debe declararse como `def bad_project!(mut v: Vault)` para que el llamador también lo sepa."
              },
              {
                label: "4. uses lectura",
                errorCode: "M0002",
                intro: "En un método con préstamo parcial `uses(@balance)`, intentar escribir en `@balance` cuando solo se pidió permiso de lectura.",
                codeTitle: "m0002_readonly_uses.dm — Escribir en un campo `uses` de solo lectura",
                stage: "Préstamo parcial",
                statusLabel: "✕ Campo solo lectura",
                bugLines: [9],
                code: "struct Vault\n  balance: Int64\nend\n\nimpl Vault\n  # `@balance` se declaró en `uses(...)` solo para lectura\n  def inspect(uses(@balance))\n    # Bug: intentar escribir en un campo de solo lectura\n    @balance = 99\n  end\nend",
                command: "dm check m0002_readonly_uses.dm",
                output: "error[M0002]: cannot mutate `@balance`: declared read-only in `uses(...)`; use `uses(mut @balance)`\n  --> m0002_readonly_uses.dm:9:5\n   |\n 9 |     @balance = 99\n   |     ^^^^^^^^ `@balance` is read-only in `uses(...)`\n   |\n   = help: change `@balance` to `mut @balance` in `uses(...)`",
                whyTitle: "Cómo corregirlo",
                explanation: "Cambia la firma a `def inspect!(uses(mut @balance))` si el método realmente necesita modificar `@balance`, o elimina la asignación si debía ser solo lectura."
              }
            ]
          },
          {
            type: "table",
            caption: "Referencia completa de códigos MVS (`M0001`–`M0006` y `M0010`)",
            headers: ["Código", "Qué ocurrió", "Cómo corregirlo"],
            rows: [
              ["`M0001`", "Uso de un valor ya movido (tras `take`, mover un recurso `Drop` o `s.spawn(take x)`).", "No reutilices la variable tras moverla, o haz `.clone` antes si necesitas una copia."],
              ["`M0002`", "Mutar un parámetro inmutable o un campo `uses(@campo)` de solo lectura.", "Declara `mut x: T` o cambia `uses(@f)` a `uses(mut @f)`."],
              ["`M0003`", "Pasar un parámetro inmutable (o un campo `mut v.name`) como `mut`.", "Declara el parámetro contenedor como `mut v: T`."],
              ["`M0004`", "Aliasing mutable en la misma llamada (`mut a, mut a`, o `mut a` + lectura/`take` de `a`), o usar un `PoolCursor` tras mutar su `Pool`.", "Usa dos valores distintos, separa en dos sentencias o re-adquiere `pool.at(h)` tras mutar."],
              ["`M0005`", "Escape de vista de 2ª clase: guardar `StrView`/`Bytes`/`PoolCursor[T]` en un `struct` normal o devolver vista de una local.", "Guarda `String`/offsets/`Handle[T]` o usa `view struct` ([Cap. 3.2](#guide/second-class-views))."],
              ["`M0006`", "Mover un recurso `Drop` solo-movimiento fuera de un parámetro prestado o de `@campo`.", "Recíbelo con `take x: T`, préstalo o extráelo vía `Option`."],
              ["`M0010`", "Violación MVS concurrente en `task_scope` (mutar una local compartida sin sincronización).", "Mueve con `s.spawn(take x)` o usa `Locked[T]` / `Atomic*` / `Channel[T]` ([Cap. 4.1](#guide/concurrency-task-scope))."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.6 Limpieza Automática al Salir del Bloque: impl Drop y defer
      // -----------------------------------------------------------------------
      {
        id: "deterministic-lifo-raii",
        title: "Limpieza Automática al Salir del Bloque: `impl Drop` y `defer`",
        blocks: [
          {
            type: "p",
            text: "Como no hay Garbage Collector, ¿cuándo se cierra un archivo, un socket o un lock? **Exactamente en el `end` del bloque donde se creó**, en orden **LIFO** (*Last-In, First-Out*, como una pila de platos: el último recurso que abres es el primero que se cierra). Esto ocurre siempre — tanto si la función termina normalmente como si sale temprano por `return`, `break` o `try`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`impl Drop for MiTipo`** (`def drop!`): úsalo cuando diseñes un **tipo de recurso reutilizable** (`File`, `TcpStream`, un handle de C o `Lease`). Quien use tu struct nunca podrá olvidar cerrarlo.",
              "**`defer { ... }`**: úsalo para una **acción puntual de limpieza** ligada al bloque actual (por ejemplo, soltar un lock o imprimir un log de cierre). A diferencia de Go, el `defer` de Demantoid se ejecuta al salir del **bloque** (no al final de toda la función), así que usarlo dentro de un bucle jamás acumula memoria."
            ]
          },
          {
            type: "p",
            text: "Sigue el rastro de este ejemplo: `run_tx` crea `outer` (`#1`), registra un `defer`, abre dos recursos dentro de un bloque `if` (`#2` y `#3`) y luego aborta con error en `try charge(50, 100)`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "raii_defer_demo.dm — Orden LIFO estricto incluso ante salida temprana con `try`",
            doctest: true,
            code: "module RaiiDeferDemo\n\nenum TxError = InsufficientFunds\n\nstruct Lease\n  id: Int64\n  label: String\nend\n\nimpl Drop for Lease\n  def drop!\n    puts \"  [drop!] lease ##{@id} (#{@label})\"\n  end\nend\n\ndef charge(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  return Err(TxError::InsufficientFunds) if cost > balance\n  Ok(balance - cost)\nend\n\ndef run_tx(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  outer = Lease.new(id: 1, label: \"outer\".to_string)\n  defer { puts \"  [defer] releasing lock before outer drops (id=#{outer.id})\" }\n\n  if true\n    _inner_a = Lease.new(id: 2, label: \"inner_a\".to_string)\n    _inner_b = Lease.new(id: 3, label: \"inner_b\".to_string)\n    # Al llegar a este `end`: primero cae #3, luego #2 (LIFO estricto)\n  end\n\n  # `charge(50, 100)` devuelve Err -> `try` sale temprano, pero ejecuta `defer` y luego `outer.drop!`\n  remaining = try charge(balance, cost)\n  Ok(remaining)\nend\n\ndef main -> Int64\n  match run_tx(50, 100)\n  when Ok(rem) then puts \"Remaining: #{rem}\"\n  when Err(_)  then puts \"Transaction aborted cleanly with LIFO cleanup\"\n  end\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Salida real de `dm run raii_defer_demo.dm`",
            code: "$ dm run raii_defer_demo.dm\n  [drop!] lease #3 (inner_b)                              # 1) sale el último del `if`\n  [drop!] lease #2 (inner_a)                              # 2) sale el primero del `if`\n  [defer] releasing lock before outer drops (id=1)        # 3) `try` falla -> corre `defer`\n  [drop!] lease #1 (outer)                                # 4) por último cae `outer`\nTransaction aborted cleanly with LIFO cleanup",
            caption: "Cada recurso se limpia en orden inverso exacto al de su creación — cero fugas incluso en rutas de error."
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
          "Para restringir el método con una lista blanca: solo puede leer `@fee_bps` y `dm check` rechaza escribir en él o tocar campos no listados (`M0002`)",
          "Para volver `@fee_bps` mutable globalmente entre hilos",
          "Para alojar `@fee_bps` dentro de una `region` léxica",
          "Para desactivar `Drop` en el struct"
        ],
        answerIndex: 0,
        explanation:
          "`uses(@campo)` / `uses(mut @campo)` convierte la firma del método en una lista blanca verificada en compilación: cualquier escritura sobre un campo de solo lectura o acceso a un campo no listado dispara `error[M0002]`."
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
        title: "¿Qué es una Vista y qué significa «Segunda Clase»?",
        blocks: [
          {
            type: "p",
            text: "Imagina que recibes una petición HTTP de 10 KB dentro de un `String` (`raw = \"GET /users/42 HTTP/1.1\\r\\n...\"`) y solo quieres leer el método (`\"GET\"`) y la ruta (`\"/users/42\"`). Si creas un `String` nuevo para cada trozo, desperdicias tiempo y memoria copiando texto que **ya está en memoria**."
          },
          {
            type: "p",
            text: "Una **vista** (`StrView`, `Bytes`, `Slice[T]`) es simplemente una **ventana de solo lectura** sobre un texto o buffer que pertenece a otro: internamente son solo dos números (*dónde empieza* y *cuánto mide*, **0 copias y 0 heap**)."
          },
          {
            type: "p",
            text: "Pero como una vista **no es dueña** de la memoria a la que apunta, existe un único peligro: **que el dueño se destruya mientras la vista sigue apuntando allí** (un puntero colgante). Rust resuelve eso pidiéndote anotaciones de lifetime `<'a>`. Demantoid elige un camino mucho más sencillo: las vistas son **temporales («de segunda clase»)** — puedes usarlas *ahora mismo*, pero **no puedes guardarlas para después**. Eso se traduce en solo **2 reglas fáciles de entender**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**No guardes una vista dentro de un `struct` normal (Regla MVS 1):** si un `struct` normal (por ejemplo un caché) guardara un `StrView`, ese caché podría seguir vivo mucho después de que el texto original se haya borrado. Si necesitas guardar el texto a largo plazo, guarda un `String` (o si solo quieres agrupar vistas temporalmente mientras parseas, usa `view struct`).",
              "**No devuelvas una vista de una variable creada dentro de la propia función (Regla MVS 2):** si creas `local = \"temporal\".to_string` dentro de una función, `local` se destruye al llegar al `end`; devolver `local.as_str` apuntaría a memoria ya liberada. En cambio, **sí** puedes devolver una vista sacada de un **parámetro** que te pasó el llamador, porque ese buffer sigue vivo fuera de la función."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "good_views.dm — ✅ Lo que SÍ está permitido: devolver una vista de un parámetro",
            doctest: true,
            code: "module GoodViews\n\n# ✅ Permitido: la vista devuelta viene del parámetro `line`,\n# que sigue vivo en el llamador después de terminar `extract_path`.\ndef extract_path(line: StrView) -> StrView\n  line.trim\nend\n\ndef main -> Int64\n  raw = \"   /api/v1/users   \".to_string\n  path = extract_path(raw)   # `raw` sigue vivo; `path` es una ventana sin copias\n  assert path == \"/api/v1/users\"\n  0\nend",
            caption: "`path` apunta directamente a los bytes dentro de `raw` con 0 copias. Como `raw` sigue vivo en `main`, es 100 % seguro."
          },
          {
            type: "p",
            text: "Ahora mira **lo que NO está permitido**: si violas cualquiera de las 2 reglas, `dm check` bloquea la compilación al instante con `M0005`:"
          },
          {
            type: "contract_guard",
            eyebrow: "Vistas de 2ª Clase · Rechazo en `dm check`",
            title: "2 escapes de vista bloqueados por `M0005`",
            subtitle: "Sin ninguna anotación de lifetime `<'a>`, `dm check` impide almacenar vistas en structs persistentes y escapar vistas de variables locales. Explora cada caso:",
            cases: [
              {
                label: "1. Struct persistente",
                errorCode: "M0005",
                intro: "Intentar guardar un campo `StrView` dentro de un `struct` persistente normal (`BadCache`), lo que permitiría que la vista sobreviva a su buffer origen.",
                codeTitle: "m0005_store_in_struct.dm — Campo de vista en struct persistente",
                stage: "Regla MVS 1",
                statusLabel: "✕ Escape en struct",
                bugLines: [5],
                code: "module ErrStore\n\n# Struct persistente guardando una vista de 2ª clase\nstruct BadCache\n  key: StrView\n  hits: Int64\nend",
                command: "dm check m0005_store_in_struct.dm",
                output: "error[M0005]: persistent struct `BadCache` cannot store second-class view field `key` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `BadCache` as `view struct`\n  --> m0005_store_in_struct.dm:5:3\n   |\n 5 |   key: StrView\n   |   ^^^^^^^^^^^^ second-class view field `key` in persistent struct\n   |\n   = help: store an owned type (`String`, `Array[UInt8]`, `Handle[T]`) or declare `view struct BadCache`",
                whyTitle: "Cómo corregirlo",
                explanation: "Guarda un `String` propietario (o offsets `Range[Size]` / `Handle[T]`) si el struct debe sobrevivir en heap o colecciones; o decláralo `view struct BadCache` si solo vive en el stack."
              },
              {
                label: "2. Retornar local",
                errorCode: "M0005",
                intro: "Construir un `String` local dentro de `dangle` y retornar una vista (`local.as_str`) que apuntaría a memoria liberada al salir de la función.",
                codeTitle: "m0005_return_local.dm — Vista retornada de una local destruida",
                stage: "Regla MVS 2",
                statusLabel: "✕ Vista colgante",
                bugLines: [6],
                code: "module ErrReturn\n\n# Retornar una vista derivada de un String local\ndef dangle -> StrView\n  local = \"temporary\".to_string\n  local.as_str\nend",
                command: "dm check m0005_return_local.dm",
                output: "error[M0005]: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> m0005_return_local.dm:6:3\n   |\n 6 |   local.as_str\n   |   ^^^^^^^^^^^^ view derived from local variable cannot escape this function\n   |\n   = help: return an owned `String` (`.to_string`) or return a view borrowed from a function parameter",
                whyTitle: "Cómo corregirlo",
                explanation: "Retorna el `String` propietario directamente (`-> String`, movido en O(1) sin copias), o deriva la vista de un parámetro cuyo propietario sobreviva a la llamada."
              }
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Reglas clave: mutar el propietario, `Option`/`Result` y `task_scope`",
            text: "Nunca mutes ni vacíes (`<<`, `push!`, `clear!`, `truncate!`) un `String` o `Array` mientras siga en uso un `StrView` o `view struct` derivado de él: termina de leer la vista o materializa `.to_string` primero. Los envoltorios en stack como `Option[StrView]` y `Result[HttpRequest, ParseError]` (así como slices/arrays locales de literales que no escapan) heredan el estatus de 2ª clase — funcionan en retornos y en el stack, pero tampoco pueden guardarse en structs persistentes ni capturarse/moverse hacia hilos de `task_scope`."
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
                "`PoolCursor[T]`",
                "**16 B / 8 B** `(pool_ptr, Handle[T])`",
                "`Copy`, 2ª clase *(no escapable)*",
                "Cursor efímero creado con `pool.at(h)` para navegar grafos/árboles con `cur.parent?.parent?.name` sin repetir `pool[...]` ([Cap. 3.3](#guide/regions-and-pools))."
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
            text: "Dos garantías del compilador hacen que retornar vistas sea trivial y sin ninguna reserva: (1) retornar `StrView` directamente desde `@campo` (`def host_view -> StrView = @host`) presta directamente del campo del receptor sin copiar a un slot SSO local (sin punteros colgantes incluso en `-O0`), y (2) las expresiones `if`/`match` que mezclan ramas de `String` propietario y `StrView` amplían automáticamente el tipo a `StrView` con **0 reservas en heap** (pero si *cualquier* rama devuelve una vista de un `String` local destruido al salir, `dm check` rechaza toda la expresión con `M0005`):"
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
    title: "Capas 1, 3 y 4: Árboles `indirect`/`Box[T]`, Regiones `region` y `Pool[T]`/`Handle[T]?`",
    shortTitle: "Árboles, Regiones y Pools",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Cuándo usar árboles propios (`indirect` / `Box[T]`) frente a grafos y objetivos compartidos (`Pool[T]` + `Handle[T]?` de 8 B + cursor `pool.at(h)`), además de arenas bump O(1) (`region do |arena|`) y `Shared[T]`.",
    summary:
      "Guía completa para estructuras dinámicas y enlazadas sin GC ni `<'a>`: árboles recursivos y ASTs propios con `indirect` / `Box[T]` (Capa 1), arenas por fase con `region do |arena|` (Capa 3), grafos/punteros al padre/objetivos compartidos con `Pool[T]`, `Handle[T]?` (8 B niche) y `PoolCursor[T]` (`pool.at(h)`, Capa 4), más `Shared[T]` y la matriz de decisión.",
    badges: ["indirect / Box[T]", "Arena region", "Pool[T] / Handle[T]?", "PoolCursor[T]", "Shared[T]"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.3.1 Árboles Recursivos Propios: indirect y Box[T] (Sin Pool!)
      // -----------------------------------------------------------------------
      {
        id: "owned-recursive-trees",
        title: "Primero: ¿Es un Árbol Propio? Usa `indirect` / `Box[T]` (Cero `Pool`)",
        blocks: [
          {
            type: "p",
            text: "Antes de saltar a `Pool[T]`, hazte una pregunta clave: **¿cada nodo hijo pertenece a un único padre** (un AST, un árbol binario, una lista simplemente enlazada), **o varios objetos apuntan al mismo nodo / existen ciclos y punteros al padre**?"
          },
          {
            type: "p",
            text: "**El problema:** si intentas escribir un AST recursivo normal como `enum Expr = Lit(Int64) | Add(Expr, Expr)`, los enums y structs en Demantoid se almacenan **inline sin boxing**, así que `Expr` contendría a otro `Expr` dentro de sí hasta el infinito. `dm check` lo rechaza de inmediato con **`error[T0025]`**. Pero obligarte a montar un `Pool[Expr]` y pasar un `pool` a cada función recursiva sería ruido innecesario si tu árbol no tiene ciclos ni objetivos compartidos."
          },
          {
            type: "p",
            text: "**La solución (Capa 1 · `indirect` y `Box[T]`):** añade una sola palabra clave — **`indirect`** — para introducir un puntero propietario único (`Box[T]`, 8 bytes en 64-bit) en el heap:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`indirect enum Expr = ...`**: empaqueta automáticamente en `Box[Expr]` las cargas recursivas de cada variante. Al construir (`Expr::Add(Expr::Lit(2), ...)`) y al hacer `match` (`when Expr::Add(a, b)`), el boxing y unboxing son **100 % transparentes**.",
              "**`tail: indirect ListNode?`**: equivale a `Option[Box[ListNode]]`, que usa **optimización niche de 8 bytes** (`null` = `None`, puntero no nulo = `Some(Box[ListNode])`, **0 bytes extra de tag**) y funciona directamente con navegación segura `node.tail?.tail?.head`.",
              "**`Box[T]` explícito (`Box.new(val)`)**: dueño único en heap con auto-deref en campos/métodos (`b.head = 99`), `.value` / `.unbox`, clon profundo en copias, movimiento O(1) con `take`, `Drop` recursivo automático al salir de alcance y soporte nativo en `dm verify`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "recursive_ast_box_demo.dm — AST y lista recursiva propios con `indirect` y `Box[T]` (cero `Pool`)",
            doctest: true,
            code: "module RecursiveAstBoxDemo\n\n# 1) AST propio: `indirect enum` evita tamaño infinito (T0025) sin necesitar Pool\nindirect enum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)\n  | Mul(Expr, Expr)\n\ndef eval(e: Expr) -> Int64\n  match e\n  when Expr::Lit(n)    then n\n  when Expr::Add(a, b) then eval(a) + eval(b)\n  when Expr::Mul(a, b) then eval(a) * eval(b)\n  end\nend\n\n# 2) Struct recursivo: `indirect ListNode?` compila a un puntero niche de 8 bytes (null = None)\nstruct ListNode\n  head: Int64\n  tail: indirect ListNode?\nend\n\ndef main -> Int64\n  ast = Expr::Add(Expr::Lit(2), Expr::Mul(Expr::Lit(3), Expr::Lit(4)))\n  assert eval(ast) == 14\n\n  n3 = ListNode.new(head: 30, tail: nil)\n  n2 = ListNode.new(head: 20, tail: n3)\n  n1 = ListNode.new(head: 10, tail: n2)\n  assert (n1.tail?.tail?.head ?? -1) == 30\n\n  # 3) `Box[T]` explícito: acceso y mutación de campos por auto-deref\n  b = Box.new(ListNode.new(head: 7, tail: nil))\n  b.head = 99\n  assert b.head == 99\n  puts \"eval=#{eval(ast)}, third=#{n1.tail?.tail?.head ?? -1}, box=#{b.head}\"\n  0\nend",
            caption: "Salida: `eval=14, third=30, box=99`. Al llegar al `end` de `main`, cada nodo se libera recursivamente por RAII (0 GC, 0 `<'a>`). Consulta el ejemplo completo verificado en `examples/08_recursive_ast_box.dm`."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Regla de oro en 1 frase: ¿`indirect`/`Box[T]` o `Pool[T]`?",
            text: "Si **cada nodo tiene un único dueño** (ASTs, árboles de expresión, listas simples, árboles binarios sin puntero al padre), usa **`indirect` / `Box[T]`**. Si **dos objetos apuntan al mismo nodo**, hay **punteros al padre** (`child.parent`) o **ciclos** (grafos, escenas UI, entidades de juego), usa **`Pool[T]` + `Handle[T]?`** abajo."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.2 Capa 3: Regiones Léxicas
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
              "**Reserva bump O(1) con encadenado de slabs:** `arena.alloc_string(s)` escribe secuencialmente en el bloque de la región sin contención de locks, y si una fase grande llena el slab inicial, `region` encadena slabs adicionales automáticamente (para grafos de structs arbitrarios estilo arena, usa `Pool[T]`).",
              "**Mutación segura (detach COW):** si mutas un string de región (`route << \"/x\"`), se desacopla automáticamente a un buffer propietario en heap sin corromper la arena ni leer cabeceras de heap.",
              "**Telemetría en vivo:** `arena.used` devuelve el total exacto de bytes consumidos en la fase activa (`UInt64`), combinable con utilidades de `std.core.mem` como `mem.align16_up`.",
              "**Liberación masiva determinista O(1):** Al llegar a `end`, toda la arena se libera en un solo paso—cero bucles de `free()` individuales y cero pausas de GC."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Nunca escapes un string `DM_TAG_REGION` fuera de su bloque `region`",
            text: "Como `region` libera todo su slab en O(1) al llegar a `end`, escapar un string `DM_TAG_REGION` sin copiarlo provoca un riesgo de **use-after-free**. Si un valor calculado dentro de la arena debe retornarse o guardarse en un struct/colección exterior, promuévelo siempre a un `String` propietario en heap con `.to_string` antes de salir del bloque `region`."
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
      // 3.3.3 Capa 4: Pool[T], Handle[T]? (8 B Niche) y PoolCursor[T]
      // -----------------------------------------------------------------------
      {
        id: "generational-pools",
        title: "Capa 4: `Pool[T]`, `Handle[T]?` Generacional y `PoolCursor[T]` (`pool.at(h)`)",
        blocks: [
          {
            type: "p",
            text: "Ahora supón que `indirect` / `Box[T]` ya **no** alcanza porque **dos torres** (`tower_a` y `tower_b`) apuntan **al mismo enemigo** (`Orc`), o en un árbol UI cada botón apunta a su panel padre (`parent: Handle[Node]?`) mientras el panel guarda la lista de sus hijos."
          },
          {
            type: "h3",
            text: "El problema: ¿por qué fallan los 3 intentos obvios?"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Intento 1 — Guardar `target: Entity` (o `Box[Entity]`) dentro de `Tower`:** en Capa 1 cada valor tiene un único dueño, así que `Tower.new(target: orc)` **copiaría** al Orco. Si `tower_a` le resta 15 de vida a su copia, el Orco real ni se entera — y si un padre y un hijo fueran dueños mutuos, habría un ciclo imposible.",
              "**Intento 2 — Guardar una referencia / vista dentro de `Tower`:** los `struct`s normales no pueden almacenar vistas prestadas (Regla MVS 1: la regla que elimina `<'a>`).",
              "**Intento 3 — Meter todo en un `Array[Entity]` y guardar `target_idx: Int64 = 1`:** si el **Orco** del hueco `1` muere y luego nace un **Aldeano** en ese mismo hueco `1`, `tower_a` conserva `target_idx = 1` y **¡le dispara al Aldeano pensando que seguía siendo el Orco!**"
            ]
          },
          {
            type: "h3",
            text: "La solución: `Pool[T]` (dueño único) + `Handle[T]?` (ticket de 8 bytes con generación y `pool_id`)"
          },
          {
            type: "p",
            text: "**`Pool[Entity]`** es el **único dueño** de todas las entidades (contiguas en memoria, amigables con caché y con `Drop` automático por cada elemento al eliminar o al salir de alcance). Al insertar entrega un **`Handle[Entity]`**: un ticket `Copy` de **8 bytes** empaquetando `(idx: 32 bits, pool_id: 12 bits, gen: 20 bits)`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Cero bugs ABA:** al borrar al Orco (`remove!` o `take!`), su casillero sube `gen`. Cuando el Aldeano reutiliza el hueco, recibe una `gen` nueva, invalidando al instante todo ticket viejo.",
              "**Cero mezcla entre pools distintos:** los 12 bits de `pool_id` rechazan automáticamente cualquier handle que provenga de otro `Pool` (`world.get(other_handle) == nil`).",
              "**`Handle[T]?` de 8 bytes (niche `gen == 0`):** expresar «sin objetivo» o «sin padre» es simplemente `target: Handle[Entity]? = nil` — **0 bytes extra**, sin centinelas `Handle.new` ni banderas `has_parent: Bool`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_targets_demo.dm — Objetivos compartidos, `Handle[Entity]?`, `get`, `take!`, `with_pair!` y `each_mut`",
            doctest: true,
            code: "module PoolTargetsDemo\n\nstruct Entity\n  name: String\n  hp: Int64\nend\n\nstruct Tower\n  target: Handle[Entity]?  # 8 bytes niche (`nil` = sin objetivo; `Copy`)\nend\n\ndef main -> Int64\n  world = Pool[Entity].new\n\n  hero = world.insert!(Entity.new(name: \"Hero\".to_string, hp: 100))\n  orc  = world.insert!(Entity.new(name: \"Orc\".to_string,  hp: 30))\n\n  # Dos torres apuntan AL MISMO Orco real (sin copiarlo y sin `<'a>`)\n  tower_a = Tower.new(target: orc)\n  tower_b = Tower.new(target: orc)\n\n  # Mutación segura de 2 nodos disjuntos a la vez con `with_pair!` (rechaza mismo handle)\n  swapped = world.with_pair!(hero, orc) do |mut h, mut o|\n    h.hp += 10\n    o.hp -= 15\n  end\n  assert swapped && world[hero].hp == 110 && world[orc].hp == 15\n\n  # `take!` extrae el Orco propietario y sube la generación del hueco en un paso\n  if fallen = world.take!(orc)\n    assert fallen.name == \"Orc\"\n  end\n\n  # Nace un Aldeano en el MISMO casillero, pero con `gen` nueva\n  villager = world.insert!(Entity.new(name: \"Villager\".to_string, hp: 50))\n  assert villager.idx == orc.idx && villager.gen != orc.gen\n\n  # `world.get(h) -> Entity?` jamás aborta: el ticket viejo de tower_a devuelve `nil`\n  if t = tower_a.target\n    assert world.get(t) == nil\n  end\n  if t = tower_b.target\n    assert !world.contains?(t)\n  end\n\n  # Recorrer todos los elementos vivos con `for (h, e) in world` y `each_mut`\n  world.each_mut do |_h, mut e|\n    e.hp += 1\n  end\n  total_hp = 0\n  for (_h, e) in world\n    total_hp += e.hp\n  end\n  assert total_hp == 162\n  puts \"Villager safe (hp=#{world[villager].hp}), total_hp=#{total_hp}\"\n  0\nend",
            caption: "Salida: `Villager safe (hp=51), total_hp=162`. `Handle[T]?`, `get`, `take!`, `for (h, e) in pool`, `each_mut` y `with_pair!` eliminan por completo los centinelas manuales y los abortos accidentales."
          },
          {
            type: "h3",
            text: "Navegación ergonómica de varios saltos: `PoolCursor[T]` (`pool.at(h)`)"
          },
          {
            type: "p",
            text: "**El problema:** al subir varios niveles en un árbol o grafo con handles, escribir `tree[tree[tree[leaf].parent].parent].name` resulta ruidoso y obliga a comprobar cada paso por si algún enlace es `nil` o apunta a un nodo borrado."
          },
          {
            type: "p",
            text: "**La solución:** **`tree.at(leaf)`** devuelve un **`PoolCursor[Node]?`** (una vista de **2ª clase** de 16 bytes `{ pool_ptr, Handle[Node] }`, niche `null = None`). Dentro de un cursor, cualquier campo `Handle[Node]` o `Handle[Node]?` del mismo tipo se **auto-desreferencia automáticamente** a `PoolCursor[Node]?`, permitiendo encadenar saltos limpios con `?.` — y `dm check` garantiza que jamás uses un cursor tras mutar el pool (`M0004`) ni lo guardes en un `struct` persistente (`M0005`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_cursor_tree_demo.dm — Encadenar `cur.parent?.parent?.name` sin repetir `tree[...]`",
            doctest: true,
            code: "module PoolCursorTreeDemo\n\nstruct UiNode\n  name: String\n  parent: Handle[UiNode]?   # 8 B niche (`nil` en la raíz)\nend\n\ndef main -> Int64\n  tree = Pool[UiNode].new\n  root = tree.insert!(UiNode.new(name: \"Window\".to_string, parent: nil))\n  bar  = tree.insert!(UiNode.new(name: \"Toolbar\".to_string, parent: root))\n  btn  = tree.insert!(UiNode.new(name: \"SaveBtn\".to_string, parent: bar))\n\n  # `tree.at(btn)` devuelve `PoolCursor[UiNode]?`: navega múltiples saltos con `?.`\n  if cur = tree.at(btn)\n    parent_name = cur.parent?.name ?? \"none\"\n    grand_name  = cur.parent?.parent?.name ?? \"none\"\n    assert cur.name == \"SaveBtn\" && cur.handle == btn\n    assert parent_name == \"Toolbar\" && grand_name == \"Window\"\n    puts \"#{cur.name} -> #{parent_name} -> #{grand_name}\"\n  end\n\n  # Si se borra el padre, el salto devuelve `nil` de forma segura (sin abortar)\n  assert tree.remove!(bar)\n  if cur = tree.at(btn)\n    assert cur.parent == nil\n  end\n  0\nend",
            caption: "Salida: `SaveBtn -> Toolbar -> Window`. Para saltos hacia un handle que viene de fuera del nodo (p. ej. un array de hijos), usa `cur.go(child_h) -> PoolCursor[T]?`."
          },
          {
            type: "table",
            caption: "Operaciones completas de `Pool[T]`, `Handle[T]?` y `PoolCursor[T]`",
            headers: ["Operación", "Complejidad", "Semántica"],
            rows: [
              ["`pool = Pool[T].new`", "O(1)", "Crea un pool generacional contiguo vacío con `pool_id` único (ejecuta `Drop` sobre cada elemento vivo al salir)."],
              ["`h = pool.insert!(val)`", "O(1) amortizado", "Guarda `val` (reutilizando ranuras libres) y devuelve un `Handle[T]` `Copy` de 8 bytes."],
              ["`pool.get(h) -> T?`", "O(1)", "**Lectura segura (nunca aborta):** devuelve `Some(val)` si `h` pertenece a este pool y está vivo, o `nil` si es obsoleto o de otro pool."],
              ["`pool[h]` / `pool[h].campo = ...`", "O(1)", "Lectura o mutación directa in-place verificada por generación y `pool_id` (**aborta si `h` es obsoleto**)."],
              ["`pool.remove!(h) -> Bool` / `pool.take!(h) -> T?`", "O(1)", "`remove!` ejecuta `Drop` sobre el elemento y sube la generación; `take!` devuelve la propiedad del valor `T?` en lugar de destruirlo."],
              ["`for (h, node) in pool` / `pool.each_mut do |h, mut node|`", "O(N)", "Itera todas las ranuras vivas saltando huecos borrados (en lectura o mutación in-place)."],
              ["`pool.with_pair!(h1, h2) do |mut a, mut b|`", "O(1)", "Presta dos nodos distintos simultáneamente como `mut` (devuelve `false` si `h1 == h2` o alguno es inválido)."],
              ["`pool.at(h) -> PoolCursor[T]?`", "O(1)", "Crea una vista efímera de 2ª clase con auto-deref `cur.parent?.parent?.name`, `cur.handle` y `cur.go(h2)`."],
              ["`pool.contains?(h)`, `pool.size`, `pool.empty?`, `h.idx`, `h.gen`", "O(1)", "Comprobación sin abortar, conteo de nodos activos, índice de 32 bits y generación de 20 bits."]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "Seguridad en compilación · T0025, M0004 y M0005",
            title: "3 errores comunes en árboles y pools bloqueados por `dm check`",
            subtitle: "Ni la recursión infinita, ni invalidar un cursor al mutar un `Pool`, ni escapar un `PoolCursor` en un `struct` pueden llegar a ejecutarse. Haz clic en cada caso:",
            cases: [
              {
                label: "1. Sin indirect",
                errorCode: "T0025",
                intro: "Definir un enum recursivo sin `indirect` ni `Box[T]`: como los enums se alojan inline sin boxing, tendría tamaño infinito.",
                codeTitle: "t0025_recursive.dm — Enum recursivo sin indirección",
                stage: "Layout de tipos",
                statusLabel: "✕ Tamaño infinito",
                bugLines: [3],
                code: "module BadRecursive\n\nenum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)",
                command: "dm check t0025_recursive.dm",
                output: "error[T0025]: recursive type `Expr` has infinite size (Expr -> Expr)\n  --> t0025_recursive.dm:3:1\n   |\n 3 | enum Expr =\n   | ^^^^^^^^^^^ recursive without indirection (`Expr -> Expr`)\n   |\n   = help: add indirection with `indirect` (e.g. `indirect enum ...` or `next: indirect Node?`) or `Box[T]` for owned trees, or use `Pool[T]` + `Handle[T]` for graphs",
                whyTitle: "Cómo corregirlo",
                explanation: "Si cada nodo tiene un único dueño (AST/árbol), cambia la línea 3 a `indirect enum Expr =` (o envuelve los hijos en `Box[Expr]`). Si el grafo tiene ciclos o nodos compartidos, usa `Pool[Expr]` + `Handle[Expr]`."
              },
              {
                label: "2. Cursor tras mutar",
                errorCode: "M0004",
                intro: "Mantener un `PoolCursor` (`cur = tree.at(r)`), mutar el `Pool` (`tree.remove!(r)` o `tree.insert!(...)`) y volver a leer `cur.name` después.",
                codeTitle: "m0004_cursor_mut.dm — Usar un `PoolCursor` tras mutar su `Pool`",
                stage: "Exclusividad MVS",
                statusLabel: "✕ Cursor invalidado",
                bugLines: [12, 13],
                code: "module CursorMut\n\nstruct Node\n  name: String\n  parent: Handle[Node]?\nend\n\ndef main\n  tree = Pool[Node].new\n  r = tree.insert!(Node.new(name: \"Root\".to_string, parent: nil))\n  if cur = tree.at(r)\n    tree.remove!(r)\n    puts cur.name\n  end\nend",
                command: "dm check m0004_cursor_mut.dm",
                output: "error[M0004]: cannot use `PoolCursor` `cur` after mutating backing `Pool` `tree` (MVS exclusive mutability)\n  --> m0004_cursor_mut.dm:13:10\n   |\n13 |     puts cur.name\n   |          ^^^ `cur` used here after `tree` was mutated\n...\n12 |     tree.remove!(r)\n   |     --------------- `tree` was mutated here\n   |\n   = help: re-acquire a fresh cursor via `tree.at(h)` after mutating `tree`, or extract `cur.handle` beforehand",
                whyTitle: "Cómo corregirlo",
                explanation: "Mutar `tree` puede realojar su buffer interno o destruir el nodo. Lee los datos o guarda `h = cur.handle` **antes** de mutar `tree`, y vuelve a abrir un cursor fresco con `tree.at(h)` después."
              },
              {
                label: "3. Escapar cursor",
                errorCode: "M0005",
                intro: "Intentar guardar un `PoolCursor[Node]` dentro de un `struct` persistente (`BadCache`) en lugar de guardar un `Handle[Node]`.",
                codeTitle: "m0005_cursor_struct.dm — PoolCursor en struct",
                stage: "2ª clase",
                statusLabel: "✕ Escape de vista",
                bugLines: [8],
                code: "module CursorStruct\n\nstruct Node\n  name: String\nend\n\nstruct BadCache\n  saved: PoolCursor[Node]\nend",
                command: "dm check m0005_cursor_struct.dm",
                output: "error[M0005]: persistent struct `BadCache` cannot store second-class view field `saved` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `BadCache` as `view struct`\n  --> m0005_cursor_struct.dm:8:3\n   |\n 8 |   saved: PoolCursor[Node]\n   |   ^^^^^^^^^^^^^^^^^^^^^^^ second-class view field `saved` in persistent struct\n   |\n   = help: store an owned type (`String`, `Array[UInt8]`, `Handle[T]`) or declare `view struct BadCache`",
                whyTitle: "Cómo corregirlo",
                explanation: "`PoolCursor[T]` contiene un puntero prestado al `Pool` (vista de 2ª clase). Para guardar una referencia a largo plazo en un `struct`, almacena **`Handle[Node]`** (o `Handle[Node]?`, 8 bytes `Copy`) y crea el cursor con `pool.at(cache.saved)` al navegar."
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Crecimiento del pool, doble borrado y seguridad entre pools",
            text: "Si `Pool[T]` crece durante un `insert!`, todos los `Handle[T]` existentes siguen 100 % válidos porque guardan índices `(idx, pool_id, gen)` y nunca punteros crudos. Llamar `remove!(h)` o `take!(h)` dos veces es seguro e idempotente (`false` / `nil`). Y gracias al `pool_id` de 12 bits embebido en cada handle, pasar un handle de `pool_a` a `pool_b.get(h)` o `pool_b.contains?(h)` devuelve `nil` / `false` en lugar de leer el nodo equivocado."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.4 Compartición Inmutable Acíclica con Shared[T] (ARC O(1))
      // -----------------------------------------------------------------------
      {
        id: "shared-acyclic-rc",
        title: "Compartición Inmutable Acíclica con `Shared[T]`",
        blocks: [
          {
            type: "p",
            text: "**El problema:** imagina que cargas una configuración grande, una tabla de rutas o un modelo de solo lectura y necesitas que **varios structs o varios workers de `task_scope`** lo lean a la vez. En Capa 1, copiar un `struct` con arrays dentro cuesta **O(N)**; y envolverlo en `Locked[T]` (un mutex) añade contención de locks innecesaria cuando nadie va a modificarlo."
          },
          {
            type: "p",
            text: "**La solución (`Shared[T]`):** envuelve el valor una sola vez con `Shared.new(val)` en un bloque con **conteo de referencias atómico (ARC)**. Hacer `cfg.clone` solo incrementa un contador atómico en **O(1) sin copiar el contenido**, leer campos (`cfg.host`, `cfg.port`) y métodos de solo lectura (`cfg.endpoint`) funciona por **auto-deref directo sin clonar el struct**, y `Drop` corre **una sola vez** cuando cae el último handle."
          },
          {
            type: "concept",
            why: "Permite compartir datos inmutables grandes entre múltiples dueños o hilos de `task_scope` en O(1) sin copiar el payload ni pagar contención de `Mutex`.",
            when: "Úsalo para snapshots de configuración, tablas de rutas, diccionarios o eventos inmutables leídos desde múltiples sitios o tareas en paralelo.",
            how: "`Shared[T]` es **estrictamente inmutable**: `dm check` rechaza con `M0002` cualquier intento de modificar un campo o llamar un método mutador a través de `Shared[T]`. Sin mutabilidad interior, **es matemáticamente imposible crear ciclos de referencias** — cero fugas de memoria y cero GC."
          },
          {
            type: "code",
            lang: "dm",
            title: "shared_arc_demo.dm — Compartir configuración inmutable en O(1) entre hilos de `task_scope`",
            doctest: true,
            code: "module SharedArcDemo\n\nstruct ServerConfig\n  host: String\n  port: Int64\n  max_conns: Int64\nend\n\nimpl ServerConfig\n  pub def endpoint -> String = \"#{@host}:#{@port}\"\nend\n\ndef read_budget(cfg: Shared[ServerConfig]) -> Int64\n  # Auto-deref de solo lectura: accede a campos directo sin clonar `ServerConfig`\n  cfg.port + cfg.max_conns\nend\n\ndef main -> Int64\n  cfg = Shared.new(ServerConfig.new(\n    host: \"api.demantoid.dev\".to_string,\n    port: 8443,\n    max_conns: 512\n  ))\n  assert cfg.strong_count == 1\n\n  # `.clone` solo incrementa el contador atómico en O(1) (apunta al mismo bloque)\n  cfg2 = cfg.clone\n  assert cfg.ptr_eq?(cfg2) && cfg.strong_count == 2\n  assert cfg.endpoint == \"api.demantoid.dev:8443\"\n\n  # Compartición segura y sin copias entre workers paralelos de `task_scope`\n  total = task_scope do |scope|\n    w1 = scope.spawn { read_budget(cfg) }\n    w2 = scope.spawn { cfg.port + cfg.host.size }\n    w3 = scope.spawn { read_budget(cfg2) }\n    w1.join + w2.join + w3.join\n  end\n\n  assert cfg.strong_count == 2\n  puts \"endpoint=#{cfg.endpoint}, parallel_total=#{total}\"\n  0\nend",
            caption: "Salida: `endpoint=api.demantoid.dev:8443, parallel_total=26370`. Al salir de `main`, `cfg2` y `cfg` decrementan el contador atómico y liberan `ServerConfig` una única vez. Consulta el ejemplo completo con `Drop` personalizado en `examples/09_shared_acyclic_arc.dm`."
          },
          {
            type: "table",
            caption: "Operaciones de `Shared[T]`",
            headers: ["Operación", "Complejidad", "Semántica"],
            rows: [
              ["`s = Shared.new(val)`", "O(1)", "Mueve `val` a un bloque ARC en heap (`strong_count = 1`); prohibido en `no_alloc` (`N0001`) y rechaza vistas de 2ª clase (`M0005`)."],
              ["`s.campo` / `s.metodo_lectura`", "O(1)", "**Auto-deref de solo lectura** directo al valor interno (sin clonar el struct contenedor; rechaza escrituras y mutadores con `M0002`)."],
              ["`s2 = s.clone`", "O(1)", "Incrementa el contador atómico y devuelve otro handle al **mismo** bloque en heap."],
              ["`s.get -> T`", "O(1) / O(N)", "Extrae una copia propietaria independiente de `T` si necesitas una versión mutable local."],
              ["`s.strong_count -> Int64` / `s.ptr_eq?(s2) -> Bool`", "O(1)", "Consulta cuántos handles vivos comparten el bloque y si dos handles apuntan exactamente a la misma asignación."]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "Garantías de Shared[T] · M0002, M0005 y N0001",
            title: "3 errores con `Shared[T]` bloqueados en compilación",
            subtitle: "`Shared[T]` impide ciclos prohibiendo la mutación interior (`M0002`), evita punteros colgantes bloqueando vistas de 2ª clase (`M0005`) y respeta `no_alloc` (`N0001`). Haz clic en cada caso:",
            cases: [
              {
                label: "1. Mutar Shared",
                errorCode: "M0002",
                intro: "Intentar modificar un campo dentro de `Shared[Config]` (`cfg.port = 9000`): permitirlo habilitaría data races entre hilos y ciclos de referencias.",
                codeTitle: "m0002_shared_mut.dm — Mutar un campo de Shared[T]",
                stage: "ARC inmutable",
                statusLabel: "✕ Solo lectura",
                bugLines: [9],
                code: "module SharedMut\n\nstruct Config\n  port: Int64\nend\n\ndef main\n  cfg = Shared.new(Config.new(port: 8443))\n  cfg.port = 9000\nend",
                command: "dm check m0002_shared_mut.dm",
                output: "error[M0002]: cannot mutate through immutable `Shared` binding `cfg` (acyclic ARC is strictly read-only to prevent reference cycles)\n  --> m0002_shared_mut.dm:9:3\n   |\n 9 |   cfg.port = 9000\n   |   ^^^^^^^^ `cfg` is an immutable `Shared[T]`\n   |\n   = help: extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state",
                whyTitle: "Cómo corregirlo",
                explanation: "Si necesitas una copia modificada local, extráela con `local = cfg.get` (o `cfg.get with { port: 9000 }`). Si múltiples hilos necesitan **mutar** el mismo estado compartido, usa `Locked[T]` (`std.sync.mutex`, [Cap. 4.1](#guide/concurrency-task-scope))."
              },
              {
                label: "2. Vista en Shared",
                errorCode: "M0005",
                intro: "Intentar envolver una vista de 2ª clase (`StrView`) dentro de `Shared.new(v)` para subirla al heap.",
                codeTitle: "m0005_shared_view.dm — StrView dentro de Shared",
                stage: "2ª clase",
                statusLabel: "✕ Escape de vista",
                bugLines: [4],
                code: "module SharedView\n\ndef wrap(v: StrView) -> Int64\n  s = Shared.new(v)\n  s.strong_count\nend",
                command: "dm check m0005_shared_view.dm",
                output: "error[M0005]: `Shared.new` cannot store borrowed view type `StrView` on the heap\n  --> m0005_shared_view.dm:4:7\n   |\n 4 |   s = Shared.new(v)\n   |       ^^^^^^^^^^^^^ view type cannot escape into `Shared[T]`\n   |\n   = help: convert views to owned values (e.g., `.to_string`) before wrapping in `Shared.new`",
                whyTitle: "Cómo corregirlo",
                explanation: "Convierte la vista en un valor propietario primero (`Shared.new(v.to_string)`) para que el bloque ARC posea sus datos con total independencia del stack."
              },
              {
                label: "3. En no_alloc",
                errorCode: "N0001",
                intro: "Llamar a `Shared.new(42)` dentro de un módulo `no_alloc`, donde cualquier reserva dinámica en heap está prohibida.",
                codeTitle: "n0001_shared_no_alloc.dm — Shared en no_alloc",
                stage: "Frontera no_alloc",
                statusLabel: "✕ Heap prohibido",
                bugLines: [5],
                code: "module SharedNoAlloc\n  no_alloc\n\ndef make_shared -> Int64\n  s = Shared.new(42)\n  s.get\nend",
                command: "dm check n0001_shared_no_alloc.dm",
                output: "error[N0001]: `Shared.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> n0001_shared_no_alloc.dm:5:7\n   |\n 5 |   s = Shared.new(42)\n   |       ^^^^^^^^^^ heap allocation forbidden in `no_alloc`\n   |\n   = help: use stack/fixed-capacity types (`FixedArray[T, N]`, `StrView`, `Bytes`, `std.core.*`) or remove `no_alloc`",
                whyTitle: "Cómo corregirlo",
                explanation: "En módulos `no_alloc` usa valores en stack, `const`/`static` o buffers de capacidad fija (`FixedArray[T, N]`)."
              }
            ]
          },
          {
            type: "table",
            caption: "Matriz de decisión arquitectónica: eligiendo la estrategia de memoria adecuada",
            headers: ["Patrón / Requisito", "Usa Esta Primitiva", "Por qué"],
            rows: [
              ["Structs por defecto, archivos, sockets, colecciones locales", "**Capa 1 (MVS Normal):** `T`, `mut T`, `take T`, `impl Drop`", "Costo cero, LLVM `noalias`, RAII LIFO determinista."],
              ["Árboles recursivos propios, ASTs, listas simples (dueño único)", "**Capa 1 (`indirect` / `Box[T]`):** `indirect enum`, `indirect Node?`, `Box[T]`", "Cero boilerplate de Pool, niche de 8 B en `Box[T]?`, `Drop` recursivo y verificable con `dm verify`."],
              ["Parsing zero-copy, slicing, navegación efímera en pools", "**Capa 2 (Vistas):** `StrView`, `Bytes`, `view struct`, `PoolCursor[T]`", "0 reservas en heap, 0 copias, 0 lifetimes `<'a>`."],
              ["Muchos strings efímeros en una petición/frame/pasada", "**Capa 3 (`region`):** `region do |arena|`", "Bump O(1) + liberación masiva O(1), cero fragmentación."],
              ["Grafos, objetivos compartidos, punteros al padre, entidades ECS", "**Capa 4 (`Pool[T]`):** `Pool[T]` + `Handle[T]?` + `pool.at(h)`", "Contiguo en caché, cero ciclos, `Handle[T]?` de 8 B, checks de `gen` + `pool_id` y `Drop` por elemento."],
              ["Snapshots inmutables compartidos entre múltiples dueños o hilos", "**Capa 4 (`Shared[T]`):** `Shared.new(val)` + `.clone` + auto-deref", "ARC atómico O(1), lectura sin copias ni locks, ciclos imposibles (`M0002`) y `Drop` único."],
              ["Árboles dinámicos JSON/TOML/YAML sin churn por nodo", "**Arena (`std.data.value`):** `ValueArena`", "Arena plana indexada en O(1) para documentos heterogéneos; se libera de una sola vez."],
              ["Estado mutable compartido entre hilos de `task_scope`", "**Capa 5 (`std.sync`):** `s.spawn(take x)`, `Locked[T].lock!`, `Channel[T]`, `Atomic*`", "Concurrencia multinúcleo libre de data races (`M0010`) con sincronización explícita."],
              ["Tiempo real estricto, IRQs, kernels, Wasm32", "**Bare-Metal (`no_alloc`):** `no_alloc` + `FixedArray`", "Prueba en compilación de 0 reservas en heap."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Necesitas representar un AST recursivo de expresiones aritméticas (`Lit`, `Add`, `Mul`) donde cada padre es el único dueño de sus subárboles (sin ciclos ni punteros al padre). ¿Cuál es la solución más limpia?",
        options: [
          "Crear un `Pool[Expr]` y pasar el pool a cada función recursiva",
          "Declarar `indirect enum Expr = | Lit(Int64) | Add(Expr, Expr) | Mul(Expr, Expr)` (o `Box[Expr]`) en Capa 1",
          "Usar un `enum Expr` normal sin `indirect`",
          "Guardar `PoolCursor[Expr]` dentro del enum"
        ],
        answerIndex: 1,
        explanation:
          "`indirect enum` / `Box[T]` resuelve árboles recursivos de dueño único en Capa 1 con cero boilerplate de Pool, `Drop` recursivo determinista y compatibilidad directa con `dm verify`."
      },
      {
        question: "¿Por qué `dm check` rechaza con `M0004` usar un `PoolCursor` (`cur = tree.at(h)`) después de llamar a `tree.remove!(h)` o `tree.insert!(...)`?",
        options: [
          "Porque `PoolCursor[T]` no puede leer campos `String`",
          "Porque `PoolCursor[T]` es una vista de 2ª clase sobre el `Pool` y mutar el pool puede realojar el buffer o invalidar el nodo al que apuntaba",
          "Porque `Pool[T]` es inmutable después de crearse",
          "Porque `PoolCursor[T]` solo funciona en módulos `no_alloc`"
        ],
        answerIndex: 1,
        explanation:
          "Igual que las vistas de Capa 2, `PoolCursor[T]` obedece la exclusividad MVS: debes terminar de leerlo (o extraer `cur.handle`) antes de mutar el `Pool` y luego abrir un cursor fresco con `tree.at(h)`."
      },
      {
        question: "¿Cómo evita `Pool[T]` + `Handle[T]?` tanto el bug ABA como mezclar handles de dos pools distintos?",
        options: [
          "Nunca reutiliza ranuras liberadas",
          "Cada `Handle[T]` empaqueta `(idx, pool_id, gen)` en 8 bytes: `remove!`/`take!` sube `gen` al liberar y `pool_id` identifica el pool propietario (con `gen == 0` codificando `None` en `Handle[T]?`)",
          "Pausa todos los hilos para escanear la pila buscando handles viejos",
          "Envuelve cada nodo en `Shared[T]`"
        ],
        answerIndex: 1,
        explanation:
          "El paquete de 8 bytes `(idx: 32b, pool_id: 12b, gen: 20b)` rechaza en O(1) tanto handles obsoletos tras reutilizar una ranura como handles emitidos por otro `Pool`, y `Handle[T]?` usa `gen == 0` como niche sin bytes extra."
      },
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
                "`Box[T]` / `indirect`, `Pool[T]`, `Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `Shared[T]`"
              ],
              [
                "Los **9 módulos stdlib `no_alloc`**: `std.core.bits`, `std.core.checksum`, `std.core.cpu`, `std.core.endian`, `std.core.mem`, `std.core.mmio`, `std.core.simd`, `std.math.decimal`, `std.sync.thread`",
                "`region do |arena|`, `Env.get`, `Math.fmt_f64` o cualquier función inferida como asignadora en heap"
              ]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "Frontera `no_alloc` · Rechazo en `dm check`",
            title: "2 reservas en heap bloqueadas por `N0001`",
            subtitle: "En un módulo `no_alloc`, cualquier literal dinámico o interpolación se detiene en compilación con `N0001` y la alternativa exacta sin heap. Explora ambos casos:",
            cases: [
              {
                label: "1. Array dinámico",
                errorCode: "N0001",
                intro: "Usar un literal de array dinámico `[1, 2, 3]` dentro de un módulo `no_alloc` dispara una asignación en heap prohibida.",
                codeTitle: "n0001_no_alloc_vec.dm — Literal `Array` en módulo `no_alloc`",
                stage: "Comprobación no_alloc",
                statusLabel: "✕ Heap prohibido",
                bugLines: [5],
                code: "module BareDriver\n  no_alloc\n\ndef make_samples -> Int64\n  xs = [1, 2, 3]\n  xs.size.to_i64\nend",
                command: "dm check n0001_no_alloc_vec.dm",
                output: "error[N0001]: dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`\n  --> n0001_no_alloc_vec.dm:5:8\n   |\n 5 |   xs = [1, 2, 3]\n   |        ^^^^^^^^^ heap allocation forbidden in `no_alloc`\n   |\n   = help: use `FixedArray[T, N]` (stack-allocated) instead of a dynamic `[...]` literal",
                whyTitle: "Cómo corregirlo",
                explanation: "Sustituye el array dinámico por un `FixedArray[Int64, 3]` en stack (o `FixedArray.filled(0)`), dimensionándolo de forma conservadora si compilas para un stack embebido pequeño (p. ej. 8 KiB) o manteniendo buffers grandes como estáticos/globales."
              },
              {
                label: "2. Interpolación #{...}",
                errorCode: "N0001",
                intro: "Escribir una interpolación corta como `\"count=#{n}\"` dentro de un módulo `no_alloc`, incluso cuando cabría en los 23 bytes SSO.",
                codeTitle: "n0001_no_alloc_interp.dm — Interpolación de string en `no_alloc`",
                stage: "Comprobación no_alloc",
                statusLabel: "✕ Interpolación prohibida",
                bugLines: [5],
                code: "module BareDriver\n  no_alloc\n\ndef format_count(n: Int64) -> Int64\n  msg = \"count=#{n}\"\n  msg.byte_len\nend",
                command: "dm check n0001_no_alloc_interp.dm",
                output: "error[N0001]: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> n0001_no_alloc_interp.dm:5:9\n   |\n 5 |   msg = \"count=#{n}\"\n   |         ^^^^^^^^^^^^ `#{...}` allocates a heap `String`\n   |\n   = help: use static `StrView` literals or write directly into a fixed `Bytes` buffer",
                whyTitle: "Cómo corregirlo",
                explanation: "`no_alloc` prohíbe estáticamente toda interpolación de forma conservadora porque no puede garantizarse en compilación que el resultado mida siempre `<= 23` bytes SSO. Usa literales `StrView` estáticos o formatea bytes manualmente sobre un `FixedArray[UInt8, N]`."
              }
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Frontera entre módulos `no_alloc` y módulos normales (y tests)",
            text: "Los módulos normales (como tus suites de `dm test`) pueden importar y llamar libremente a funciones de módulos `no_alloc`. En sentido contrario, una función dentro de un módulo `no_alloc` no puede invocar funciones que asignen en heap (`N0001`). Además, en microcontroladores con stacks reducidos (p. ej. 8 KiB), dimensiona cada `FixedArray` con margen o coloca los buffers grandes en memoria estática/global."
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
            text: "Combinar `no_alloc` con `FixedArray` y `verified total def` (como en `examples/04_baremetal_uart_ringbuf.dm` y `examples/05_zero_copy_packet_parser.dm`) ofrece una doble garantía en tiempo de compilación: **cero reservas en heap** Y **seguridad de límites demostrada matemáticamente**. Observa que dentro de la fábrica `pub def new` sin argumentos, `FixedRing64.new(data:, head:, len:)` invoca el constructor nombrado incorporado del struct. Como el verificador nativo demuestra `tail < 64` y `@head < 64`, LLVM elimina por completo los checks de límites:"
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
            title: "Aislamiento de Asignadores, OOM, `--os none` y `[DME FFI TRAP]`",
            text: "La memoria de DME es completamente disjunta de `malloc`/`free` de `libc` y de heaps C de terceros (`sqlite3_free`, `OPENSSL_free`). Ante agotamiento de memoria (OOM), DME aborta limpiamente en lugar de devolver punteros nulos o provocar UB; `DM_ALLOC_PROFILE` permite cambiar el perfil en ejecución sin recompilar; y los objetos bare-metal `no_alloc` compilados con `--os none` omiten DME por completo. Activar `DM_ALLOC_DEBUG=1` (o ejecutar `dm test --ffi-debug`) habilita cuarentena con envenenamiento de bloques liberados y validación O(1) con `dme_owns_ptr`—abortando de inmediato con `[DME FFI TRAP]` si memoria C externa se pasa a DME o viceversa. Consulta [Cap. 4.3 — C FFI y Auditoría](#guide/c-ffi-and-audit) para los envoltorios RAII (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)."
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
