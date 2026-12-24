// Demantoid Language Tutorial & Reference Guide — Bloque 4 (Español)
// Concurrencia, Sistemas, SIMD y FFI (Capítulos 4.1 - 4.5)
// Cargado antes de `data/es/guide.js` vía <script src="data/es/block4.js"></script>

window.DEMANTOID_BLOCK4_ES = [
  // ===========================================================================
  // CAPÍTULO 4.1: CAPA 5 — CONCURRENCIA ESTRUCTURADA (`task_scope`) Y `std.sync.*`
  // ===========================================================================
  {
    slug: "concurrency-task-scope",
    part: "bloque-4",
    number: "4.1",
    title: "Capa 5: Concurrencia Estructurada (`task_scope`) y `std.sync.*`",
    shortTitle: "Concurrencia y std.sync",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Escribe sistemas multihilo sin condiciones de carrera con `task_scope` sobre POSIX pthreads, `spawn_detached`, atómicos de hardware (`AtomicU128` CAS de 128 bits), `Locked[T]`/`Channel[T]`, `PollSet` + `TimerQueue` y autoparalelización del compilador.",
    summary:
      "La Capa 5 del modelo de memoria MVS de Demantoid lleva la concurrencia estructurada directo al lenguaje: bloques léxicos `task_scope` con auto-join garantizado sobre POSIX pthreads, `spawn_detached` para trabajo desacoplado con transferencia de propiedad, la suite completa `std.sync.*` (`atomic`, `mutex`, `channel`, `par`, `reactor`) y autoparalelización de bucles respaldada por LLVM.",
    badges: ["Capa 5", "task_scope", "AtomicU128", "Channel[T]", "PollSet", "--auto-parallel"],
    sections: [
      {
        id: "structured-task-scope",
        title: "Concurrencia Estructurada con `task_scope` y `spawn_detached`",
        blocks: [
          {
            type: "concept",
            why: "Los hilos sin estructura (`pthread_create` o goroutines sueltas) sobreviven a sus marcos de pila, filtran manejadores en retornos tempranos y obligan a usar un GC o envoltorios pesados `Arc<Mutex<T>>` solo para compartir contexto de solo lectura entre workers.",
            when: "Usa `task_scope do |scope| ... end` siempre que distribuyas trabajo en hilos del SO que deban concluir antes de que la función continúe. Usa `spawn_detached(take payload) do |p| ... end` únicamente para tareas en segundo plano realmente independientes (como logging de auditoría asíncrono) que toman propiedad total de sus datos.",
            how: "`task_scope` lanza POSIX pthreads reales, permite leer variables locales inmutables externas de forma segura porque el ámbito garantiza que toda tarea termina antes de salir del bloque léxico, devuelve la última expresión del bloque y hace auto-join de cualquier handle sin unir — incluso dentro de bucles."
          },
          {
            type: "p",
            text: "En la Capa 5 del [Modelo de Memoria MVS de 5 Capas](#guide/mvs-ownership-raii), la vida de cada hilo sigue el ámbito léxico igual que los recursos RAII. Cada `scope.spawn { ... }` devuelve un handle tipado `h` cuyo `.join` espera al hilo del SO y mueve el resultado (`Int64`, `Float64`, `String`, structs) al llamador. Cualquier handle que no unas explícitamente con `.join` se une automáticamente antes de salir de `task_scope`, evitando hilos huérfanos y referencias colgantes:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Fan-out estructurado sobre POSIX pthreads (`programs/19_raii_and_task_scope.dm`)",
            code: "salt: UInt64 = 0xDEADBEEF_u64\ntag = \"pthread-worker\"\n\ncombined = task_scope do |scope|\n  t_fib_a = scope.spawn { fib(28) }\n  t_fib_b = scope.spawn { fib(29) }\n  t_chk_a = scope.spawn { range_checksum(0, 50000, salt) }\n  t_label = scope.spawn do\n    \"#{tag}:fib20=#{fib(20)}\"\n  end\n\n  # Tarea en segundo plano sin join: auto-join garantizado antes de salir de `task_scope`\n  _bg = scope.spawn { range_checksum(50000, 100000, salt) }\n\n  fa = t_fib_a.join\n  fb = t_fib_b.join\n  _ca = t_chk_a.join\n  _lbl = t_label.join\n  fa + fb\nend",
            caption: "Los enlaces inmutables externos (`salt`, `tag`) se leen con seguridad desde todos los workers sin clonar `Arc` porque `task_scope` nunca retorna mientras un worker siga ejecutándose."
          },
          {
            type: "h3",
            text: "Trabajo desacoplado con transferencia de propiedad (`spawn_detached`)"
          },
          {
            type: "p",
            text: "Cuando un handler necesita despachar trabajo en segundo plano que sobreviva al ámbito actual (por ejemplo, enviar un registro de auditoría tras responder a un cliente HTTP), `spawn_detached` exige transferencia explícita de propiedad mediante `take`. Como el hilo desacoplado es dueño exclusivo del valor movido, nunca puede retener un préstamo colgante hacia la pila o hacia una [región léxica](#guide/regions-and-pools):"
          },
          {
            type: "code",
            lang: "dm",
            title: "Trabajo en segundo plano con propiedad explícita `take` (`examples/01_http_mini_server.dm`)",
            code: "log_entry = \"[200 OK] GET /health\".to_string\nspawn_detached(take log_entry) do |msg|\n  # `msg` pertenece en exclusiva a este hilo del SO y se libera al terminar el bloque\n  write_audit_line(msg)\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Seguro dentro de bucles",
            text: "Como `task_scope` rastrea y une todos los handles creados en su cuerpo antes de salir en cada iteración, colocar un `task_scope` dentro de un bucle `while` o `for` (por ejemplo, workers paralelos por lote o por época) libera limpiamente los recursos pthread sin fugas."
          }
        ]
      },
      {
        id: "atomics-and-sync-primitives",
        title: "Atómicos de Hardware (`std.sync.atomic`) y Sincronización (`std.sync.mutex`)",
        blocks: [
          {
            type: "concept",
            why: "Compartir estado mutable entre hilos exige garantías de ordenamiento de memoria de hardware. El código lock-free crudo sufre errores ABA en punteros de 64 bits, mientras que los locks sin tipo invitan a leer datos protegidos sin adquirir el mutex.",
            when: "Usa `AtomicI64` y `AtomicBool` para contadores y banderas, `AtomicU128` para estructuras lock-free libres de ABA (puntero + etiqueta de generación de 64 bits), `Locked[T]` para acoplar datos a su mutex, `OnceCell[T]` para singletons perezosos seguros y `RwLock`/`Barrier`/`Semaphore` para coordinación multifase.",
            how: "`AtomicI64` y `AtomicBool` envuelven celdas C11 `<stdatomic.h>` con ordenamientos explícitos `ORDER_RELAXED`/`ACQUIRE`/`RELEASE`/`ACQ_REL`/`SEQ_CST` e `impl Drop`. `AtomicU128` es una celda inline `#[repr(C, align(16))]` que baja directo a `LOCK CMPXCHG16B` en x86_64 y `CASP` en ARM64."
          },
          {
            type: "table",
            caption: "Primitivas principales en `std.sync.atomic` y `std.sync.mutex`",
            headers: ["Tipo / Módulo", "Mecanismo subyacente", "Operaciones clave", "Caso de uso principal"],
            rows: [
              ["`AtomicI64` (`std.sync.atomic`)", "C11 `_Atomic int64_t` (RAII `Drop`)", "`load`, `store!`, `fetch_add!`, `compare_exchange!`, `*_ord`", "Métricas lock-free, números de secuencia, work stealing."],
              ["`AtomicBool` (`std.sync.atomic`)", "C11 `_Atomic bool` / inline 32-bit", "`load`, `store!`, `swap!`, `compare_exchange!`", "Banderas de apagado, spinlocks, señales one-shot."],
              ["`AtomicU128` (`std.sync.atomic`)", "`#[repr(C, align(16))]` (`CMPXCHG16B`/`CASP`)", "`pack(lo, hi)`, `unpack_lo`, `unpack_hi`, `load`, `compare_exchange!`", "Pilas/colas lock-free sin ABA (`ptr` + `gen`)."],
              ["`Mutex` / `MutexI64` (`std.sync.mutex`)", "POSIX `pthread_mutex_t`", "`lock!`, `try_lock!`, `unlock!`; `MutexI64.add!`", "Exclusión mutua de bajo nivel y enteros protegidos."],
              ["`Locked[T]` (`std.sync.mutex`)", "Valor genérico protegido por mutex", "`get_copy`, `set!`, `swap!`", "Estado compartido tipado imposible de leer sin lock."],
              ["`OnceCell[T]` (`std.sync.mutex`)", "Celda de asignación única thread-safe", "`set!`, `get`, `get_or_init!`, `is_init?`", "Inicialización perezosa libre de carreras entre hilos."],
              ["`RwLock` / `Barrier` / `Semaphore`", "Reader-writer POSIX y condvar", "`read_lock!`, `write_lock!`, `wait!`, `acquire!`, `release!`", "Tablas de lectura intensiva, fases paralelas, concurrencia acotada."]
            ]
          },
          {
            type: "p",
            text: "Observa cómo `AtomicU128.pack(lo, hi)` empaqueta una dirección o índice de 64 bits junto con un contador de generación monotónico de 64 bits para que un ciclo concurrente de pop/push nunca pueda hacerse pasar por el estado original (eliminando el clásico problema ABA)."
          }
        ]
      },
      {
        id: "channels-par-and-reactor",
        title: "Canales (`std.sync.channel`), Reducciones Paralelas (`std.sync.par`) y Reactor (`std.sync.reactor`)",
        blocks: [
          {
            type: "concept",
            why: "Implementar a mano colas productor-consumidor, reducciones paralelas o bucles de eventos no bloqueantes sobre `poll(2)` y temporizadores introduce carreras sutiles de despertar y fugas de memoria en timers cancelados.",
            when: "Usa `Channel[T]` para pipelines MPMC tipados (acotados con contrapresión o sin límite), `SpscRingI64` para rutas calientes SPSC sin asignaciones, `std.sync.par` para reducciones paralelas explícitas y `std.sync.reactor` (`PollSet`, `TimerQueue`, `CancelToken`) para servicios guiados por eventos.",
            how: "`Channel[T].bounded(cap)` aplica contrapresión en `send!` y devuelve `None` en `recv!` al cerrarse y vaciarse. `PollSet` multiplexa descriptores POSIX reales, `TimerQueue` agenda plazos en un heap binario `O(log N)` con poda automática de entradas canceladas y `CancelToken` propaga cancelación cooperativa de forma atómica."
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo ejecutable completo: `task_scope`, `Channel[T]`, `AtomicI64`, `OnceCell[T]` y `AtomicU128`",
            doctest: true,
            code: "module ParallelPipelineDemo\n\nimport std.sync.atomic\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.par\n\ndef main -> Int64\n  processed = AtomicI64.new(0)\n  ch = Channel[Int64].bounded(16)\n  config = OnceCell[String].new\n\n  total = task_scope do |scope|\n    producer = scope.spawn do\n      _ = config.set!(\"worker-v1\".to_string)\n      i = 1\n      while i <= 100\n        _ = ch.send!(i)\n        i += 1\n      end\n      ch.close!\n      0\n    end\n\n    worker = scope.spawn do\n      acc = 0\n      while true\n        item = ch.recv!\n        break if item.none?\n        processed.fetch_add!(1)\n        acc += item.unwrap\n      end\n      acc\n    end\n\n    _ = producer.join\n    worker.join\n  end\n\n  assert total == 5050\n  assert processed.load == 100\n  assert config.is_init?\n\n  # CAS atómico lock-free de 128 bits (puntero etiquetado + generación)\n  v0 = AtomicU128.pack(0x1000_u64, 1_u64)\n  v1 = AtomicU128.pack(0x2000_u64, 2_u64)\n  head = AtomicU128.new(v0)\n  assert head.compare_exchange!(v0, v1)\n  assert AtomicU128.unpack_hi(head.load) == 2_u64\n  0\nend",
            caption: "Verificado con `dm check`. Combina `task_scope` estructurado, `Channel[Int64]` MPMC acotado, `AtomicI64`, `OnceCell[String]` y CAS de 128 bits con `AtomicU128`."
          },
          {
            type: "p",
            text: "Para servidores guiados por eventos y multiplexación de E/S, `std.sync.reactor` ofrece tres bloques componibles (demostrados de extremo a extremo en `programs/25_std_sync_crypto_uuid.dm`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`PollSet`:** registra múltiples descriptores POSIX (`POLL_IN` / `POLL_OUT`), espera mediante `poll!(timeout_ms)` y devuelve los eventos listos (`ev.fd`, `ev.readable?`).",
              "**`TimerQueue`:** programa temporizadores con `schedule_after_ms!(ms)`, soporta cancelación lógica `O(1)` (`cancel!(tid)`) con poda automática del heap para no filtrar memoria y espera al siguiente vencimiento con `wait_next!`.",
              "**`CancelToken`:** bandera atómica de cancelación cooperativa (`cancel!`, `cancelled?`) compartida limpiamente entre workers de `task_scope` junto con `Deadline.after_ms(ms)` de `std.sync.thread`."
            ]
          }
        ]
      },
      {
        id: "compiler-auto-parallelization",
        title: "Autoparalelización del Compilador (`-O3`, `--auto-parallel`, `--opt-report`)",
        blocks: [
          {
            type: "concept",
            why: "Los bucles puros de reducción numérica sobre millones de iteraciones son trivialmente paralelizables, pero trocearlos manualmente en thread pools ensucia los kernels y arriesga errores off-by-one en rangos.",
            when: "Activa `-O3` (que habilita autoparalelización automáticamente) o pasa `--auto-parallel` de forma explícita en bucles contados intensivos en CPU. Usa `--par-threshold <n>` para ajustar el número mínimo de iteraciones antes de lanzar hilos y `--opt-report` para inspeccionar qué bucles se paralelizaron.",
            how: "Gracias a que MVS garantiza ausencia de aliasing y Demantoid rastrea la pureza (`has_sync_or_io_call`), el optimizador demuestra cuándo un bucle de reducción sobre `Int64` o `Float64` carece de efectos laterales entre iteraciones y lo extrae en una llamada de reparto de trabajo multihilo."
          },
          {
            type: "code",
            lang: "dm",
            title: "Reducciones puras contadas elegibles para autoparalelización (`programs/20_optimizer_simd_parallel_bench.dm`)",
            code: "# Autoparalelizado en -O3 / --auto-parallel (sin thread pool manual)\nsum_i = 0\ni = 0\nwhile i < 20_000_000\n  sum_i += (i * 3 + 1) ^ (i >> 2)\n  i += 1\nend\n\nsum_f = 0.0\nj = 0\nwhile j < 8_000_000\n  sum_f += 1.0 / (1.0 + j.to_f64 * 0.0001)\n  j += 1\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Inspeccionando y ajustando la autoparalelización desde la CLI",
            code: "# Compilar con -O3, reporte de optimizaciones y umbral personalizado\ndm build -O3 --auto-parallel --par-threshold 50000 --opt-report programs/20_optimizer_simd_parallel_bench.dm -o bench\n\n# Desactivar autoparalelización explícitamente al medir latencia mono-núcleo\ndm build -O3 --no-auto-parallel programs/20_optimizer_simd_parallel_bench.dm -o bench_1t"
          },
          {
            type: "callout",
            kind: "info",
            title: "Interacción segura con `nosync` de LLVM",
            text: "Cualquier mutador u operador integrado que ejecute atómicos ARC entre hilos marca la función como sincronizante para que LLVM `-O3` nunca emita atributos `nosync` inválidos entre hilos. Consulta [Optimización Guiada por Pruebas en LLVM 23](#guide/llvm-proof-optimization) para ver todo el pipeline."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué ocurre si un hilo lanzado dentro de `task_scope do |scope| ... end` no se une explícitamente con `.join` antes de terminar el bloque?",
        options: [
          "El hilo se filtra y sigue ejecutándose después de que la función retorna",
          "`task_scope` hace auto-join de todos los handles pendientes antes de salir del ámbito léxico",
          "El compilador aborta el proceso con `SIGABRT`",
          "El hilo se convierte automáticamente en `spawn_detached`"
        ],
        answerIndex: 1,
        explanation: "La concurrencia estructurada garantiza que toda tarea lanzada en un `task_scope` termina antes de salir del ámbito, permitiendo leer enlaces de pila externos sin punteros colgantes."
      },
      {
        question: "¿Por qué `std.sync.atomic` ofrece `AtomicU128` con `#[repr(C, align(16))]`?",
        options: [
          "Para almacenar cadenas UTF-8 de 16 bytes dentro de una variable atómica",
          "Para habilitar CAS atómico de hardware de 128 bits (`LOCK CMPXCHG16B` en x86_64 / `CASP` en ARM64) en estructuras lock-free libres de ABA que empaquetan puntero y generación de 64 bits",
          "Porque `AtomicI64` no funciona en CPUs de 64 bits",
          "Para evitar POSIX pthreads al usar `Channel[T]`"
        ],
        answerIndex: 1,
        explanation: "`AtomicU128` garantiza la alineación de 16 bytes exigida por `CMPXCHG16B`/`CASP`, permitiendo actualizar atómicamente `(puntero, generación)` y eliminar carreras ABA."
      },
      {
        question: "¿Cuándo debes usar `spawn_detached` en lugar de `task_scope` y qué regla de propiedad impone?",
        options: [
          "En todos los bucles paralelos; permite prestar referencias de la pila libremente",
          "Para trabajo en segundo plano que sobrevive al ámbito léxico actual; sus entradas deben moverse explícitamente con `take`",
          "Solo dentro de módulos `no_alloc`; se ejecuta en el hilo principal",
          "Siempre que necesites recoger un valor de retorno con `.join`"
        ],
        answerIndex: 1,
        explanation: "Como un hilo desacoplado puede sobrevivir al marco de pila que lo creó, `spawn_detached(take payload)` exige transferir la propiedad completa mediante `take` para impedir referencias colgantes."
      },
      {
        question: "¿Qué banderas de CLI permiten ajustar el umbral mínimo de iteraciones para la autoparalelización y verificar qué bucles se paralelizaron?",
        options: [
          "`--target` y `--os`",
          "`--par-threshold <n>` y `--opt-report`",
          "`--verified` y `--lock-specs`",
          "`--c-src` y `-l`"
        ],
        answerIndex: 1,
        explanation: "`--par-threshold <n>` fija el número mínimo de iteraciones para autoparalelizar (activo en `-O3` o con `--auto-parallel`) y `--opt-report` muestra qué bucles fueron vectorizados o paralelizados."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.2: PROGRAMACIÓN DE SISTEMAS — `#[repr(C)]`, BITS, ENDIANNESS, MMIO Y 128-BIT
  // ===========================================================================
  {
    slug: "systems-low-level",
    part: "bloque-4",
    number: "4.2",
    title: "Programación de Sistemas: `#[repr(C)]`, Bits, Endianness, MMIO y 128-bit",
    shortTitle: "Sistemas de Bajo Nivel",
    level: "Avanzado",
    readMinutes: 17,
    cardSummary:
      "Controla el layout exacto de memoria y alineación a línea de caché con `#[repr(C, align(N))]`, `Mem.size_of[T]()`, manipulación de bits por hardware (`pext`/`pdep`/`clmul64`), aritmética de doble ancho de 128 bits, lectores endian zero-copy, registros MMIO y prefetching.",
    summary:
      "Todo lo necesario para kernels, drivers, asignadores, protocolos binarios y motores de alta frecuencia — 100% `no_alloc`: layout C ABI determinista, `std.core.{bits, endian, mmio, mem, cpu, checksum}`, aritmética 64x64->128, registros MMIO volátiles y escrituras streaming no temporales.",
    badges: ["no_alloc", "#[repr(C, align(N))]", "std.core.*", "MMIO", "128-bit", "No Temporal"],
    sections: [
      {
        id: "layout-alignment-introspection",
        title: "Layout Determinista (`#[repr(C)]`, `#[align(N)]`) e Introspección `Mem`",
        blocks: [
          {
            type: "concept",
            why: "Por defecto, el compilador puede reordenar campos para reducir relleno. Al mapear structs sobre protocolos de red, descriptores DMA, cabeceras C11 o líneas de caché para evitar false sharing, necesitas desplazamientos y alineación exactos.",
            when: "Usa `#[repr(C)]` para structs ABI C y formatos binarios, `#[align(N)]` o `#[repr(C, align(N))]` para aislamiento de línea de caché (`64`), alineación SIMD (`16`/`32`) o atómicos de 128 bits (`16`), e inspecciona el resultado con `Mem.size_of[T]()` y `Mem.align_of[T]()`.",
            how: "`#[repr(C)]` fija el orden y relleno de C11; `align(N)` redondea la alineación y el stride a una potencia de dos `N`. Tanto `Mem.size_of[T]()` como `Mem.align_of[T]()` se pliegan a constantes `UInt64` en tiempo de compilación."
          },
          {
            type: "code",
            lang: "dm",
            title: "Descriptor DMA aislado a línea de caché con aserciones de layout en compilación",
            code: "#[repr(C, align(64))]\nstruct DmaRingSlot\n  phys_addr: UInt64\n  length: UInt32\n  flags: UInt32\n  seq: UInt64\nend\n\n# El tamaño exacto se rellena a 64 bytes para evitar false sharing entre ranuras adyacentes\nassert Mem.size_of[DmaRingSlot]() == 64_u64\nassert Mem.align_of[DmaRingSlot]() == 64_u64"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Garantía cero heap en todo `std.core.*`",
            text: "Todos los módulos bajo `std.core.*` (`bits`, `endian`, `mmio`, `mem`, `cpu`, `checksum`, `simd`) declaran `no_alloc`, por lo que compilan con cero asignaciones en el heap y son aptos para firmware, kernels y [objetivos bare-metal DME](#guide/no-alloc-and-dme)."
          }
        ]
      },
      {
        id: "hardware-bits-and-128bit",
        title: "Manipulación de Bits por Hardware y Aritmética de 128 Bits (`std.core.bits`)",
        blocks: [
          {
            type: "concept",
            why: "Las primitivas criptográficas, bibliotecas bigint, curvas de Morton y motores de bitboards dependen de instrucciones de un solo ciclo (`ROR`/`ROL`, `RBIT`, BMI2 `PEXT`/`PDEP`, `PCLMULQDQ`/`PMULL`, `MULX`, `ADC`/`SBB`, `DIVQ`). Emularlas en bucles escalares desperdicia 10x–50x ciclos.",
            when: "Importa `std.core.bits` siempre que necesites rotaciones, reversión de bits, extracción/depósito paralelo de bits, multiplicación sin acarreo GF(2) o aritmética intermedia exacta de 128 bits sin desbordamiento.",
            how: "`std.core.bits` baja directamente a intrínsecos de LLVM y usa `dispatch cpu` cuando aplican extensiones ISA opcionales (BMI2, PCLMULQDQ, PMULL), con respaldo portable exacto en otras CPUs."
          },
          {
            type: "table",
            caption: "Primitivas de bits por hardware y doble ancho en `std.core.bits`",
            headers: ["Función / Método", "Firma", "Descenso en hardware", "Uso típico"],
            rows: [
              ["`bits.rotl64` / `rotr64`", "`(UInt64, UInt64) -> UInt64`", "`ROL` / `ROR` (`@llvm.fshl`/`fshr`)", "Funciones hash, ChaCha20, SHA-2."],
              ["`bits.bit_reverse64`", "`(UInt64) -> UInt64`", "`RBIT` (ARM64) / `@llvm.bitreverse`", "FFT bit-reversal, CRCs reflejados."],
              ["`bits.pext64` / `pdep64`", "`(UInt64, UInt64) -> UInt64`", "x86_64 BMI2 `PEXT` / `PDEP` (o portable)", "Curvas Z de Morton, bitboards, máscaras compactas."],
              ["`bits.clmul64`", "`(UInt64, UInt64) -> UInt128`", "`PCLMULQDQ` (x86_64) / `PMULL` (ARM64)", "GHASH (AES-GCM), plegado CRC por hardware."],
              ["`bits.widening_mul64`", "`(UInt64, UInt64) -> (UInt64, UInt64)`", "`MULQ`/`MULX` (x86_64) / `MUL`+`UMULH`", "Multiplicación exacta 64x64->128 `(lo, hi)`."],
              ["`bits.carrying_add64`", "`(UInt64, UInt64, Bool) -> (UInt64, Bool)`", "`ADC` (x86_64) / `ADCS` (ARM64)", "Suma multi-palabra de enteros grandes."],
              ["`bits.borrowing_sub64`", "`(UInt64, UInt64, Bool) -> (UInt64, Bool)`", "`SBB` (x86_64) / `SBCS` (ARM64)", "Resta multi-palabra de enteros grandes."],
              ["`bits.div_rem_u128_u64`", "`(UInt128, UInt64) -> (UInt64, UInt64)`", "`DIVQ` (cuando `hi < divisor`)", "Reducción de Barrett, división decimal/bigint."]
            ]
          },
          {
            type: "p",
            text: "Recuerda que Demantoid omite intencionadamente el operador unario `~` para inversión de bits: usa máscaras XOR explícitas como `x ^ 0xFFFFFFFF_u32` o `x ^ 0xFFFFFFFFFFFFFFFF_u64` para que el ancho de bits sea siempre inequívoco."
          }
        ]
      },
      {
        id: "endian-mmio-mem-cpu",
        title: "Endianness Zero-Copy, MMIO Volátil, Prefetch de Caché y Escrituras No Temporales",
        blocks: [
          {
            type: "concept",
            why: "Los drivers bare-metal y motores de alto rendimiento deben leer orden de bytes de red sin fallos de alineación, impedir que el optimizador elimine lecturas/escrituras de registros de hardware y volcar buffers DMA sin contaminar las cachés L1/L2.",
            when: "Usa `std.core.endian` para lectura big/little-endian con comprobación de límites, `std.core.mmio` (`MmioReg32`/`64` para modelos verificados/simulados y `HwMmioReg32`/`64` para direcciones volátiles reales), `std.core.mem` para prefetching y stores no temporales, `std.core.cpu` para `cycles` y `spin_hint`, y `std.core.checksum` para CRC32C acelerado por hardware.",
            how: "`HwMmioReg32`/`64` emiten `Mem.volatile_read_u32/u64` y `Mem.volatile_write_u32/u64` con máscaras de escritura opcionales que preservan bits de solo lectura; `mem.prefetch_read`/`prefetch_write` emiten `PREFETCHT0..NTA`/`PRFM`, y `mem.stream_store_u64!`/`stream_copy!` emiten escrituras `MOVNTI`/`STNP` sin pasar por caché."
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo `no_alloc` completo: layout, bits, aritmética de 128 bits, MMIO y ciclos de CPU",
            doctest: true,
            code: "module LowLevelSystemsDemo\nno_alloc\n\nimport std.core.bits\nimport std.core.endian\nimport std.core.mmio\nimport std.core.cpu\n\n#[repr(C, align(64))]\nstruct CacheLineHeader\n  magic: UInt32\n  flags: UInt32\n  seq: UInt64\nend\n\ndef main -> Int64\n  assert Mem.size_of[CacheLineHeader]() == 64_u64\n  assert Mem.align_of[CacheLineHeader]() == 64_u64\n\n  # Operaciones de bits por hardware y aritmética de doble ancho de 128 bits\n  rot = bits.rotl64(0x8000000000000001_u64, 1_u64)\n  assert rot == 3_u64\n  extracted = bits.pext64(0b10110100_u64, 0b11001100_u64)\n  assert extracted == 0b1001_u64\n  (lo, hi) = bits.widening_mul64(0x1_0000_0000_u64, 0x1_0000_0000_u64)\n  assert lo == 0_u64 && hi == 1_u64\n  (sum, carry) = bits.carrying_add64(UInt64::MAX, 1_u64, false)\n  assert sum == 0_u64 && carry\n\n  # Registro MMIO enmascarado (los 8 bits superiores son de solo lectura)\n  ctrl = MmioReg32.with_mask(0x40020000_u64, 0xA5000000_u32, 0x00FFFFFF_u32)\n  ctrl.write_field!(4_u32, 4_u32, 0x9_u32)\n  assert ctrl.read_field(4_u32, 4_u32) == 0x9_u32\n  assert (ctrl.read & 0xFF000000_u32) == 0xA5000000_u32\n\n  # Contador de ciclos de hardware y sugerencia spin-wait\n  t0 = cpu.cycles\n  cpu.spin_hint\n  assert cpu.cycles >= t0\n  0\nend",
            caption: "100% `no_alloc` y verificado con `dm check`. Ejercita `#[repr(C, align(64))]`, `Mem.size_of`/`align_of`, `std.core.bits`, `MmioReg32` y `std.core.cpu`."
          },
          {
            type: "h3",
            text: "Prefetching de Caché, Escrituras No Temporales y CRC32C por Hardware"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`mem.prefetch_read(ptr, locality)` y `mem.prefetch_write(ptr, locality)`:** avisan al controlador de memoria (`PREFETCHT0..NTA` / `PREFETCHW` en x86_64, `PRFM` en ARM64) antes de acceder al siguiente bucket o ranura del anillo.",
              "**`mem.stream_store_u64!(ptr, val)`, `stream_store_u128!(ptr, val)` y `stream_copy!(dst, src, len)`:** evitan las cachés L1/L2 (`MOVNTI` / `STNP`) al escribir grandes framebuffers, segmentos WAL o cargas DMA que no se releerán de inmediato.",
              "**`cpu.cycles` y `cpu.spin_hint`:** leen contadores de ciclos de hardware (`RDTSC` / `CNTVCT_EL0`) para perfilado de nanosegundos y emiten `PAUSE`/`YIELD` en bucles spin-wait (junto con `cpu.backoff_next` verificado formalmente).",
              "**`std.core.checksum`:** calcula CRC-32 IEEE, CRC-32C acelerado por hardware (SSE4.2 / ARMv8 CRC vía `dispatch cpu`), xxHash64 y SipHash-2-4 sin asignaciones en el heap."
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué garantiza `#[repr(C, align(64))]` sobre un struct en Demantoid?",
        options: [
          "Que el struct se asigna en el heap en bloques de 64 bytes",
          "Que el orden de campos sigue el ABI C11 y su alineación y stride se redondean a 64 bytes (ideal para evitar false sharing de línea de caché)",
          "Que cada campo interno se convierte en un entero de 64 bits",
          "Que el struct solo puede usarse dentro de bloques `trusted`"
        ],
        answerIndex: 1,
        explanation: "`#[repr(C)]` fija el orden y relleno C11, mientras que `align(64)` alinea las instancias a fronteras de línea de caché de 64 bytes — inspeccionable en compilación con `Mem.size_of[T]()` y `Mem.align_of[T]()`."
      },
      {
        question: "¿Cómo se invierten todos los bits de un valor `UInt32` llamado `x` en Demantoid?",
        options: [
          "`~x`",
          "`!x`",
          "`x ^ 0xFFFFFFFF_u32`",
          "`Bits.not(x)`"
        ],
        answerIndex: 2,
        explanation: "Demantoid omite el operador unario `~` para evitar ambigüedades de ancho; la inversión bit a bit se escribe explícitamente con máscaras XOR como `x ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "¿Cuándo conviene preferir `mem.stream_store_u64!` / `mem.stream_copy!` frente a una escritura normal?",
        options: [
          "Para variables pequeñas en la pila leídas en cada iteración del bucle",
          "Al escribir buffers DMA grandes, logs o framebuffers que no se volverán a leer pronto, evitando contaminar las cachés L1/L2",
          "Solo al compilar para Wasm32",
          "Siempre que necesites sincronización atómica entre hilos"
        ],
        answerIndex: 1,
        explanation: "Las escrituras streaming no temporales (`MOVNTI` en x86_64, `STNP` en ARM64) omiten las cachés L1/L2 para que escrituras masivas no expulsen datos calientes."
      },
      {
        question: "¿Qué papel cumple el parámetro `write_mask` en `MmioReg32.with_mask` y `HwMmioReg32.with_mask`?",
        options: [
          "Cifra el valor del registro antes de escribirlo al hardware",
          "Preserva bits de solo lectura o reservados del hardware enmascarando las escrituras únicamente a las posiciones modificables",
          "Desactiva el ordenamiento de memoria volátil",
          "Convierte automáticamente valores little-endian a big-endian"
        ],
        answerIndex: 1,
        explanation: "Los registros de control de hardware suelen mezclar bits de estado de solo lectura con campos configurables; `write_mask` garantiza que las operaciones `write!`, `write_field!` y `set_bits!` nunca alteren bits protegidos."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.3: SIMD NATIVO, `dispatch cpu`, `#[multiversion]` Y `saturating do`
  // ===========================================================================
  {
    slug: "simd-and-cpu-dispatch",
    part: "bloque-4",
    number: "4.3",
    title: "SIMD Nativo, `dispatch cpu`, `#[multiversion]` y `saturating do`",
    shortTitle: "SIMD y Dispatch CPU",
    level: "Avanzado",
    readMinutes: 17,
    cardSummary:
      "Escribe SIMD portable con cero sobrecoste usando `Vec[T, N]` nativo (`u8x16`..`f64x4`), `for bit in mask.ones` (`TZCNT`+`BLSR`), bloques `saturating do` por hardware, `dispatch cpu` en tiempo de ejecución y clonado automático `#[multiversion]`.",
    summary:
      "Demantoid trata SIMD y la especialización de ISA en tiempo de ejecución como características de primera clase: tipos vectoriales nativos de LLVM (`u8x16` a `f64x4`), `.shuffle`, `.bitmask`, `.dot_i8x16`, iteración zero-alloc con `mask.ones`, bloques `saturating do`, `dispatch cpu`, `#[target_feature]` y `#[multiversion]`.",
    badges: ["Vec[T, N]", "saturating do", "dispatch cpu", "#[multiversion]", "TZCNT+BLSR"],
    sections: [
      {
        id: "native-simd-vectors",
        title: "Tipos Nativos `Vec[T, N]` (`u8x16`..`f64x4`) y `for bit in mask.ones`",
        blocks: [
          {
            type: "concept",
            why: "Los autovectorizadores son frágiles en parsers con ramas, escáneres de bytes (JSON/CSV/UTF-8) y productos punto cuantizados, mientras que los intrínsecos de fabricante (`_mm256_movemask_epi8`, `vqtbl1q_u8`) atan tu código a una única arquitectura.",
            when: "Usa los tipos vectoriales nativos de Demantoid (`u8x16`, `u8x32`, `i8x16`, `i32x4`, `f32x4`, `f64x4`, `u64x4`, o el genérico `Vec[T, N]`) cuando quieras generación SIMD determinista en x86_64 (SSE/AVX2/AVX-512), ARM64 (NEON/dotprod) y Wasm SIMD.",
            how: "Los vectores nativos compilan directamente a registros `<N x T>` de LLVM. Las comparaciones producen máscaras cuyo `.bitmask` extrae un entero escalar (`PMOVMSKB` / máscara NEON), y `for bit in mask.ones` compila a un bucle zero-alloc `TZCNT` + `BLSR` (`mask &= mask - 1`)."
          },
          {
            type: "table",
            caption: "Operaciones fundamentales sobre vectores nativos `Vec[T, N]`",
            headers: ["Operación", "Ejemplo", "Descenso en hardware"],
            rows: [
              ["Difusión (`.splat`)", "`u8x16.splat(44_u8)` / `f64x4.splat(0.5)`", "`VPBROADCASTB` / `DUP`"],
              ["Memoria `.load` / `.store`", "`u8x32.load(ptr, off)` / `v.store(ptr, off)`", "Carga/escritura vectorial sin alineación (`VMOVDQU` / `LD1`)"],
              ["Aritmética por carril y FMA", "`a + b`, `a * b`, `a.fma(b, c)`, `a.min(b)`", "`VFMADD213PD` / `FMLA`"],
              ["LUT dinámico `.shuffle`", "`table.shuffle(indices)` (`u8x16`)", "`PSHUFB` (x86_64 SSSE3/AVX2) / `TBL` (ARM64 NEON)"],
              ["Comparación y `.bitmask`", "`mask = (v == needle).bitmask`", "`PCMPEQB` + `PMOVMSKB` / `CMEQ` + máscara NEON"],
              ["Iteración de bits activos", "`for bit in mask.ones ... end`", "`TZCNT` (`@llvm.cttz`) + `BLSR` (`m & (m - 1)`)"],
              ["Producto punto `.dot_i8x16`", "`a.dot_i8x16(b)` -> `Int32`", "`SDOT` (ARM64 dotprod) / `VPMADDUBSW` (x86_64)"]
            ]
          },
          {
            type: "p",
            text: "Combinar `.load`, la comparación por carril `(v == needle).bitmask` y `for bit in mask.ones` te da escaneo estructural estilo `simdjson` en Demantoid limpio y legible, sin un solo intrínseco crudo."
          }
        ]
      },
      {
        id: "saturating-arithmetic-blocks",
        title: "Aritmética Saturante por Hardware (`saturating do ... end`)",
        blocks: [
          {
            type: "concept",
            why: "La mezcla de imágenes, el procesamiento de audio y el cálculo SAD (Sum of Absolute Differences) requieren acotar desbordamientos en `0` o `MAX` en lugar de envolver o lanzar traps. Escribir ramas `if` por carril destruye el rendimiento SIMD.",
            when: "Envuelve sumas y restas de enteros o vectores (con o sin signo) en `saturating do ... end` siempre que necesites semántica de saturación.",
            how: "Dentro de `saturating do`, `+` y `-` bajan directamente a los intrínsecos LLVM `@llvm.uadd.sat`, `@llvm.sadd.sat`, `@llvm.usub.sat` y `@llvm.ssub.sat` — compilando a instrucciones únicas como `PADDUSB` / `PSUBUSB` (x86_64) o `UQADD` / `UQSUB` (ARM64)."
          },
          {
            type: "code",
            lang: "dm",
            title: "Diferencia absoluta de 16 carriles sin ramas con `saturating do` (`std/core/simd.dm`)",
            code: "# Calcula |a - b| en 16 carriles UInt8 en 3 instrucciones (PSUBUSB + PSUBUSB + POR)\ndiff = saturating do\n  (a - b) | (b - a)\nend"
          }
        ]
      },
      {
        id: "runtime-cpu-dispatch-and-multiversion",
        title: "Despacho de CPU en Ejecución (`dispatch cpu`), `#[target_feature]` y `#[multiversion]`",
        blocks: [
          {
            type: "concept",
            why: "Los binarios portables deben ejecutarse en CPUs base x86_64-v1 o ARMv8-A, pero dejar sin usar AVX2, FMA, AES-NI o NEON dotprod desperdicia entre 2x y 8x de rendimiento en servidores y portátiles modernos.",
            when: "Usa `#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]` cuando el *mismo* algoritmo simplemente se beneficia de mejores instrucciones/FMA; usa `dispatch cpu` cuando distintas ISAs ameritan *anchos de bucle distintos* (p. ej., `u8x32` de 32 bytes en AVX2 frente a `u8x16` de 16 bytes en SSE2/NEON); usa `#[target_feature(\"...\")]` en helpers privados protegidos por una guardia de capacidades.",
            how: "Al iniciar, el runtime cachea los bits de hardware CPUID / `AT_HWCAP` en una máscara de 64 bits. `dispatch cpu` consulta esa máscara en ~1 ciclo y salta a la rama compilada con las características LLVM correspondientes. `#[multiversion]` clona automáticamente la función por variante ISA y genera un único stub de despacho cacheado."
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo `no_alloc` SIMD completo: `#[multiversion]`, `dispatch cpu`, `mask.ones`, `saturating do` y `dot_i8x16`",
            doctest: true,
            code: "module SimdDispatchDemo\nno_alloc\n\nimport std.core.simd\n\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\npub def dot_f64x4_pair(a: f64x4, b: f64x4) -> Float64\n  prod = a * b\n  lanes = prod.to_array\n  lanes[0] + lanes[1] + lanes[2] + lanes[3]\nend\n\npub def count_byte_matches(buf: Bytes, needle: UInt8) -> Int64\n  p = buf.as_ptr\n  n = buf.size\n  hits = 0\n  i: Size = 0_u64\n  dispatch cpu\n    when x86_64(\"avx2\")\n      while i + 32_u64 <= n\n        v = u8x32.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 32_u64\n      end\n    when aarch64(\"neon\")\n      while i + 16_u64 <= n\n        v = u8x16.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 16_u64\n      end\n    else\n      while i + 16_u64 <= n\n        v = u8x16.load(p, i.to_i64)\n        mask = (v == needle).bitmask\n        for _bit in mask.ones\n          hits += 1\n        end\n        i += 16_u64\n      end\n  end\n  while i < n\n    hits += 1 if buf.byte_at(i) == needle\n    i += 1_u64\n  end\n  hits\nend\n\ndef main -> Int64\n  # Aritmética vectorial saturante (@llvm.uadd.sat.v16i8 / usub.sat.v16i8)\n  a = u8x16.splat(250_u8)\n  b = u8x16.splat(30_u8)\n  clamped = saturating do\n    a + b\n  end\n  assert clamped.to_array[0] == 255_u8\n\n  # Producto punto int8 cuantizado (SDOT / VPMADDUBSW)\n  assert simd.dot_i8x16(i8x16.splat(2_i8), i8x16.splat(3_i8)) == 96_i32\n\n  # Escaneo SIMD de bytes usando bitmask + mask.ones\n  assert count_byte_matches(\"alpha,beta,gamma,delta\".as_bytes, 44_u8) == 3\n  0\nend",
            caption: "100% `no_alloc` y verificado con `dm check`. Demuestra `#[multiversion]`, `dispatch cpu` en ejecución (AVX2 de 32 bytes vs NEON de 16 bytes), `mask.ones`, `saturating do` y `dot_i8x16`."
          },
          {
            type: "compare",
            leftTitle: "`#[multiversion]` (mismo código, clones multi-ISA)",
            leftLang: "dm",
            leftCode: "# El compilador clona el cuerpo para AVX2+FMA, NEON\n# y base, despachando una vez vía CPUID/HWCAP\n#[multiversion(\"x86_64:avx2,fma\", \"aarch64:neon\")]\npub def axpy(a: Float64, x: Array[Float64], mut y: Array[Float64])\n  i: Size = 0_u64\n  while i < x.size\n    y[i] = a * x[i] + y[i]\n    i += 1_u64\n  end\nend",
            rightTitle: "`#[target_feature]` + `dispatch cpu` explícito",
            rightLang: "dm",
            rightCode: "# Úsalo cuando cada rama emplea un ancho vectorial o algoritmo distinto\n#[target_feature(\"avx2\")]\ndef scan_avx2(p: RawPtr, n: Size, b: UInt8) -> Int64\n  # Bucle u8x32 de 32 bytes\n  0\nend\n\npub def scan(buf: Bytes, b: UInt8) -> Int64\n  dispatch cpu\n    when x86_64(\"avx2\") then scan_avx2(buf.as_ptr, buf.size, b)\n    else simd.find_byte(buf, b)\n  end\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿A qué bucle de LLVM/hardware compila `for bit in mask.ones` al iterar sobre un `.bitmask` SIMD?",
        options: [
          "Reserva un `Array[UInt64]` en el heap con cada índice de bit activo",
          "Un bucle zero-alloc que usa `TZCNT` (`@llvm.cttz`) para leer el bit activo más bajo y `BLSR` (`mask & (mask - 1)`) para limpiarlo",
          "Un bucle fijo de 64 iteraciones que inspecciona cada posición secuencialmente",
          "Una reducción paralela sobre POSIX pthreads"
        ],
        answerIndex: 1,
        explanation: "`mask.ones` es un iterador de bits zero-alloc reconocido por el compilador que solo itera una vez por cada bit en 1 usando `TZCNT`/`CTZ` y `BLSR`."
      },
      {
        question: "¿Qué ocurre con `+` y `-` dentro de un bloque `saturating do ... end`?",
        options: [
          "Envuelven en módulo `2^N` silenciosamente",
          "Lanzan un trap y abortan el programa al desbordar",
          "Compilan a intrínsecos saturantes de hardware (`@llvm.uadd.sat`/`sadd.sat`/`usub.sat`/`ssub.sat`), acotando en `0`/`MIN`/`MAX`",
          "Ensanchan automáticamente los enteros a `UInt128`"
        ],
        answerIndex: 2,
        explanation: "`saturating do` baja `+`/`-` de enteros y vectores SIMD directamente a los intrínsecos saturantes de LLVM (p. ej., `PADDUSB`/`UQADD`), logrando saturación sin ramas."
      },
      {
        question: "¿Cuándo conviene usar `dispatch cpu` en lugar de `#[multiversion(...)]`?",
        options: [
          "Cuando quieres recompilar exactamente el mismo bucle escalar con distintas banderas LLVM",
          "Cuando distintas ISAs deben ejecutar algoritmos o anchos vectoriales estructuralmente distintos (como `u8x32` de 32 bytes en AVX2 frente a `u8x16` de 16 bytes en NEON)",
          "Cuando compilas código `no_alloc` (`#[multiversion]` está prohibido en `no_alloc`)",
          "Al invocar bibliotecas C por FFI"
        ],
        answerIndex: 1,
        explanation: "`#[multiversion]` clona un único cuerpo idéntico por conjunto de características; `dispatch cpu` permite que cada rama `when` elija un ancho vectorial (`u8x32` vs `u8x16`) o algoritmo distinto."
      },
      {
        question: "¿Qué calcula `a.dot_i8x16(b)` y cómo baja en CPUs modernas?",
        options: [
          "Un producto punto en coma flotante de 16 carriles devolviendo `Float64`",
          "Un producto punto cuantizado de 16 carriles `Int8` con signo devolviendo `Int32`, bajando a `SDOT` en ARM64 o `VPMADDUBSW` en x86_64",
          "Una reducción XOR bit a bit sobre 16 bytes",
          "Una comparación de cadenas devolviendo `Bool`"
        ],
        answerIndex: 1,
        explanation: "`dot_i8x16` acelera inferencia cuantizada INT8 y procesamiento de señal mapeando directamente a instrucciones de producto punto de 8 bits en hardware."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.4: FFI CON C DE PRIMERA CLASE (`extern_spec`, `trusted`) Y `dm audit`
  // ===========================================================================
  {
    slug: "c-ffi-and-audit",
    part: "bloque-4",
    number: "4.4",
    title: "FFI con C de Primera Clase (`extern_spec`, `trusted`) y `dm audit`",
    shortTitle: "FFI con C y dm audit",
    level: "Avanzado",
    readMinutes: 16,
    cardSummary:
      "Llama a bibliotecas C11 sin sobrecoste usando `extern_spec(\"lib\", link: \"...\")` con alias `as \"c_symbol\"`, bloques `trusted(reason: \"...\")` justificados, `String.as_cstr` zero-alloc, envoltorios RAII con `impl Drop`/`defer` y `dm audit --json`.",
    summary:
      "Demantoid aísla toda frontera FFI con C detrás de dos mecanismos auditables por máquina —`extern_spec` y `trusted(reason: \"...\")`— manteniendo interoperabilidad C11 a coste cero mediante `#[repr(C)]`, `String.as_cstr` sin asignaciones, `std.os.ffi`, enlazado `--c-src`/`-L`/`-l` y reportes TCB con `dm audit`.",
    badges: ["extern_spec", "trusted", "std.os.ffi", "impl Drop", "dm audit --json"],
    sections: [
      {
        id: "extern-spec-and-trusted-tcb",
        title: "La Frontera TCB Auditable: `extern_spec` y `trusted(reason: \"...\")`",
        blocks: [
          {
            type: "concept",
            why: "Las bibliotecas C externas viven fuera de la seguridad de memoria MVS y del verificador formal de Demantoid. Mezclar llamadas crudas a C por toda la aplicación vuelve imposibles las auditorías de seguridad.",
            when: "Declara cada función C dentro de un bloque `extern_spec(\"namespace\", link: \"...\")` y envuelve solo el punto exacto de llamada dentro de `trusted(reason: \"...\") do ... end` (o `trusted(reason: \"...\") def`) con una justificación concreta de seguridad.",
            how: "`as \"c_symbol\"` mapea nombres idiomáticos `?`/`!` de Demantoid hacia símbolos reales del enlazador C; `link: \"m\"` auto-enlaza `-lm` solo cuando ese módulo se importa; las cláusulas opcionales `ensures` alimentan postcondiciones de C hacia la [verificación formal](#guide/formal-verification-1)."
          },
          {
            type: "p",
            text: "De forma crucial, `trusted` **nunca desactiva el comprobador de tipos ni la exclusividad MVS**. Incluso dentro de un bloque `trusted`, `dm check` rechaza pasar un `String` donde se espera `ffi.CStr` y rechaza pasar `mut v` dos veces a C (`mutable aliasing violates MVS exclusive mutability`). `trusted` marca estrictamente la frontera revisada por humanos donde el código externo entra en la Base de Confianza (TCB):"
          },
          {
            type: "compare",
            leftTitle: "Cabecera C11 (`programs/c_lib_demo/counter_c.c`)",
            leftLang: "c",
            leftCode: "typedef struct DmDemoVec2 {\n  double x;\n  double y;\n} DmDemoVec2;\n\ndouble vec2_dot(const DmDemoVec2 *a, const DmDemoVec2 *b);\nvoid   vec2_scale(DmDemoVec2 *v, double factor);\nDmDemoVec2 vec2_add(const DmDemoVec2 *a, const DmDemoVec2 *b);",
            rightTitle: "`extern_spec` en Demantoid con alias `as` y auto-link",
            rightLang: "dm",
            rightCode: "#[repr(C)]\nstruct Vec2C\n  x: Float64\n  y: Float64\nend\n\nextern_spec(\"counter_c\")\n  def dot(a: Vec2C, b: Vec2C) -> Float64 as \"vec2_dot\"\n  def scale!(mut v: Vec2C, factor: Float64) as \"vec2_scale\"\n  def add_vec(a: Vec2C, b: Vec2C) -> Vec2C as \"vec2_add\"\nend\n\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend"
          }
        ]
      },
      {
        id: "std-os-ffi-and-raii-handles",
        title: "`std.os.ffi`, `String.as_cstr` Zero-Alloc y Envoltorios RAII Seguros",
        blocks: [
          {
            type: "concept",
            why: "Exponer `RawPtr` en APIs públicas provoca desreferencias nulas, fugas de memoria en retornos tempranos o `try`, y errores de doble liberación. Asimismo, pasar vistas sin terminador NUL a C causa lecturas fuera de límites.",
            when: "Usa `String.as_cstr` (O(1), 0 asignaciones) en valores `String` propios, convierte `StrView` prestados mediante `.to_string.as_cstr`, comprueba `ffi.null?(ptr)` antes de cada llamada C, lee cadenas C de forma segura con `ffi.from_cstr` y envuelve todo handle C en un struct con `impl Drop` (o `defer` para handles locales).",
            how: "Todo `String` propio (SSO inline, `.rodata` estático, heap COW o región) mantiene un byte `\\0` final nativo. Encapsular `raw: RawPtr` en un struct con un `close!` idempotente (que asigna `@raw = ffi.null` tras liberar) llamado desde `impl Drop` garantiza cero fugas y cero double-free."
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo FFI seguro completo: `#[repr(C)]`, auto-link `extern_spec`, `trusted`, `impl Drop` y `defer`",
            doctest: true,
            code: "module SafeFfiAuditDemo\n\nimport std.os.ffi\n\n#[repr(C)]\nstruct Vec2C\n  x: Float64\n  y: Float64\nend\n\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\nstruct RawBuffer\n  ptr: RawPtr\n  len: Size\nend\n\nimpl Drop for RawBuffer\n  def drop!\n    close!\n  end\nend\n\nimpl RawBuffer\n  pub def alloc(len: Size) -> RawBuffer\n    RawBuffer.new(ptr: ffi.alloc(len), len: len)\n  end\n\n  pub def valid? -> Bool = !ffi.null?(@ptr)\n\n  pub def close!\n    if !ffi.null?(@ptr)\n      ffi.free(@ptr)\n      @ptr = ffi.null\n      @len = 0_u64\n    end\n  end\nend\n\npub def vec_length(v: Vec2C) -> Float64\n  trusted(reason: \"libm hypot is pure IEEE-754 arithmetic with no pointer dereferences\") do\n    libm.c_hypot(v.x, v.y)\n  end\nend\n\ndef main -> Int64\n  v = Vec2C.new(x: 3.0, y: 4.0)\n  assert vec_length(v) == 5.0\n\n  buf = RawBuffer.alloc(64_u64)\n  defer { buf.close! }\n  assert buf.valid?\n  assert ffi.c_strlen(\"Demantoid\") == 9_u64\n  0\nend",
            caption: "Verificado con `dm check`. Como `close!` asigna `@ptr = ffi.null`, llamar a `close!` vía `defer` seguido de `impl Drop` es 100% idempotente."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Nunca llames a `.as_cstr` sobre un `StrView` prestado",
            text: "Un `StrView` puede ser una sub-vista que termina a mitad de un buffer sin byte `\\0`. `dm check` rechaza `view.as_cstr` en tiempo de compilación: materializa siempre una cadena propia mediante `view.to_string.as_cstr` (ver [Strings y Vistas](#guide/strings-and-views))."
          }
        ]
      },
      {
        id: "linking-c-and-dm-audit",
        title: "Enlazado de Código C (`--c-src`, `-L`, `-l`) y Auditoría TCB (`dm audit`)",
        blocks: [
          {
            type: "concept",
            why: "Los equipos críticos en seguridad necesitan una forma determinista de compilar fuentes C junto con módulos Demantoid y verificar en CI que ningún bloque `trusted` sin revisar ni símbolo C inesperado haya entrado en una versión.",
            when: "Pasa `--c-src <archivo.c>` para compilar y enlazar código C11 directamente con `dm build` o `dm run`, `-L <dir>` y `-l <lib>` para bibliotecas precompiladas, y ejecuta `dm audit <archivo.dm> [--json]` en CI.",
            how: "`dm audit` recorre todo el grafo transitivo de importaciones, enumera cada símbolo `extern_spec`, biblioteca enlazada y bloque `trusted` (marcando los que omiten justificación como `<unspecified>`), y genera una huella SHA-256 determinista `specs_hash`."
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilando fuentes C11 y ejecutando una auditoría TCB",
            code: "# Compilar y ejecutar Demantoid junto con un archivo fuente C11\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n\n# Enlazar contra una biblioteca precompilada en /opt/vendor/lib\ndm build -O2 -L /opt/vendor/lib -l mycodec src/main.dm -o bin/app\n\n# Reporte TCB legible para humanos\ndm audit programs/16_c_ffi_library.dm\n\n# Reporte JSON legible por máquina para compuertas de seguridad en CI\ndm audit programs/16_c_ffi_library.dm --json"
          },
          {
            type: "code",
            lang: "text",
            title: "Salida de ejemplo de `dm audit programs/16_c_ffi_library.dm`",
            code: "TCB Audit Report for programs/16_c_ffi_library.dm (module=CFfiLibraryDemo)\n  trusted/extern TCB: 19 entries\n    - [extern_spec] counter_c::create: external C/FFI contract from `counter_c` (alias `dm_demo_counter_create`)\n    - [extern_spec] libm::c_hypot: external C/FFI contract from `libm` (alias `hypot`), link: -lm\n    - [trusted_block] Counter::open: dm_demo_counter_create allocates a DmDemoCounter with a copied C string label\n    - [trusted_block] Vec2::length: pure libm hypot on finite IEEE-754 Float64 coordinates\n  specs_hash: sha256:..."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `String.as_cstr` se ejecuta en O(1) con cero asignaciones en el heap, mientras que `StrView.as_cstr` es un error de compilación?",
        options: [
          "Porque `String` siempre reside en memoria estática global",
          "Porque todo `String` propio mantiene un byte `\\0` final nativo en su layout, mientras que una sub-vista `StrView` no garantiza terminación NUL",
          "Porque `StrView` usa codificación UTF-16",
          "Porque las funciones C solo aceptan punteros del heap"
        ],
        answerIndex: 1,
        explanation: "Los valores `String` propios siempre terminan en `\\0`, exponiendo `ffi.CStr` en O(1). Un `StrView` prestado puede apuntar a mitad de un buffer y debe materializarse mediante `.to_string.as_cstr`."
      },
      {
        question: "¿Desactiva un bloque `trusted(reason: \"...\")` la comprobación de tipos de `dm check` o las reglas de aliasing mutable MVS?",
        options: [
          "Sí, todo dentro de `trusted` queda sin comprobar como en C crudo",
          "Desactiva las reglas de aliasing MVS pero mantiene los tipos",
          "No: tanto los tipos estrictos como la exclusividad mutable MVS siguen activos; `trusted` solo marca la frontera auditada hacia código externo/de bajo nivel",
          "Solo ejecuta comprobaciones cuando se pasa `--verified`"
        ],
        answerIndex: 2,
        explanation: "Incluso dentro de `trusted`, `dm check` rechaza pasar `String` por `ffi.CStr` y rechaza pasar `mut v` dos veces en una misma llamada a C."
      },
      {
        question: "¿Cómo afecta `extern_spec(\"libm\", link: \"m\")` al enlazado?",
        options: [
          "Enlaza `-lm` incondicionalmente en todos los programas Demantoid",
          "Auto-enlaza `-lm` únicamente cuando el módulo que declara ese `extern_spec` forma parte del grafo de importaciones del programa",
          "Solo funciona cuando también se pasa `--c-src`",
          "Carga dinámicamente `libm.so` con `dlopen` en tiempo de ejecución"
        ],
        answerIndex: 1,
        explanation: "El auto-enlazado aislado por módulo añade `-l<lib>` solo si tu programa importa directa o transitivamente dicho módulo."
      },
      {
        question: "¿Qué produce `dm audit <archivo.dm> --json` para revisiones de seguridad en CI?",
        options: [
          "Una lista de todas las pruebas unitarias y sus tiempos de ejecución",
          "Cada símbolo `extern_spec`, biblioteca enlazada y bloque `trusted` con su `reason:` (marcando los omitidos como `<unspecified>`), más un `specs_hash` SHA-256 determinista",
          "El código máquina x86_64 desensamblado del binario",
          "Solo las funciones `verified total def` sin llamadas `trusted`"
        ],
        answerIndex: 1,
        explanation: "`dm audit --json` entrega a CI un inventario completo y legible por máquina de la Base de Confianza (TCB) para rechazar automáticamente bloques `trusted` sin revisar o sin `reason:`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.5: COMPILACIÓN CRUZADA (6 ARQUITECTURAS, WASM/WASI Y BARE-METAL)
  // ===========================================================================
  {
    slug: "cross-compilation",
    part: "bloque-4",
    number: "4.5",
    title: "Compilación Cruzada (6 Arquitecturas, WASM/WASI y Bare-Metal)",
    shortTitle: "Compilación Cruzada",
    level: "Avanzado",
    readMinutes: 14,
    cardSummary:
      "Compila para 6 arquitecturas de CPU (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`) y 6 entornos de SO (`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`) usando `--target`, `--os`, `--cpu`, `--features`, `#[cfg(...)]` y `no_alloc`.",
    summary:
      "Como Demantoid compila directamente a través de LLVM 23 con una biblioteca núcleo `no_alloc`, compilar de forma cruzada para servidores ARM64, firmware bare-metal Cortex-M, placas RISC-V 64 o sandboxes WebAssembly/WASI solo requiere banderas de destino en la CLI y atributos declarativos `#[cfg(...)]`.",
    badges: ["6 Arquitecturas", "Wasm32-WASI", "Bare-Metal", "RISC-V 64", "#[cfg(...)]"],
    sections: [
      {
        id: "targets-and-triples",
        title: "Arquitecturas Soportadas, Objetivos de SO y Triples Completos",
        blocks: [
          {
            type: "concept",
            why: "La infraestructura moderna abarca instancias x86_64 en la nube, nodos ARM64 Graviton/Apple Silicon, placas RISC-V en el borde, microcontroladores bare-metal y sandboxes de plugins Wasm32-WASI. Mantener toolchains o scripts CMake separados por plataforma frena los lanzamientos y genera divergencias.",
            when: "Pasa `--target <arch|triple>` (y opcionalmente `--os <os>`, `--cpu <cpu>`, `--features <+f1,+f2>`) a `dm check`, `dm verify`, `dm audit` o `dm build` para validar y compilar hacia cualquier plataforma soportada desde un único host.",
            how: "Demantoid resuelve nombres cortos de arquitectura, banderas de SO o triples LLVM completos (`wasm32-wasi`, `aarch64-apple-darwin`, `x86_64-pc-windows-gnu`), ajusta el ancho de puntero (`Size`/`USize` = 64 o 32 bits), evalúa predicados `#[cfg(...)]` antes del typechecking y emite IR LLVM y objetos/binarios para ese objetivo."
          },
          {
            type: "table",
            caption: "Arquitecturas de CPU y entornos de SO soportados en `dm`",
            headers: ["Categoría", "Valores aceptados", "Ejemplos de triples completos", "Notas"],
            rows: [
              ["CPUs de 64 bits", "`x86_64`, `arm64` (`aarch64`), `riscv64`", "`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `riscv64gc-unknown-linux-gnu`", "`Size`/`USize` = 8 bytes; ajuste fino AVX2/NEON/RVV vía `--cpu`/`--features`."],
              ["CPUs de 32 bits", "`x86`, `arm32` (`arm`), `wasm32`", "`i686-unknown-linux-gnu`, `armv7a-none-eabi`, `wasm32-wasi`", "`Size`/`USize` = 4 bytes; ideal para MCUs embebidos y sandboxes Wasm."],
              ["Objetivos de SO (`--os`)", "`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`", "`x86_64-pc-windows-gnu`, `wasm32-wasi`, `thumbv7em-none-eabihf`", "Usa `--os none` junto con `no_alloc` para destinos bare-metal sin SO."]
            ]
          }
        ]
      },
      {
        id: "cfg-and-no-alloc-portability",
        title: "Combinando `--target`, `--os`, `--cpu`, `--features` con `#[cfg(...)]` y `no_alloc`",
        blocks: [
          {
            type: "concept",
            why: "El código específico de plataforma (tamaños de línea de caché, syscalls, separadores de ruta o stubs de interrupción bare-metal) debe seleccionarse limpiamente en compilación sin macros `#ifdef` ni ramas muertas rotas.",
            when: "Anota declaraciones específicas de plataforma con `#[cfg(target_arch = \"...\")]`, `#[cfg(os = \"...\")]`, `#[cfg(unix)]`, `#[cfg(windows)]` o combinadores booleanos (`not(...)`, `any(...)`, `all(...)`), y combina módulos de firmware sin SO con `no_alloc`.",
            how: "`#[cfg(...)]` filtra declaraciones del AST según las banderas activas `--target` y `--os`, de modo que `dm check --target wasm32 --os wasi` y `dm check --target arm64 --os linux` verifican cada uno exactamente el código activo en ese destino."
          },
          {
            type: "code",
            lang: "dm",
            title: "Módulo `no_alloc` adaptable por objetivo usando `#[cfg(...)]`",
            doctest: true,
            code: "module CrossTargetDemo\nno_alloc\n\n#[cfg(target_arch = \"x86_64\")]\npub def cache_line_bytes -> UInt64 = 64_u64\n\n#[cfg(target_arch = \"aarch64\")]\npub def cache_line_bytes -> UInt64 = 128_u64\n\n#[cfg(not(any(target_arch = \"x86_64\", target_arch = \"aarch64\")))]\npub def cache_line_bytes -> UInt64 = 64_u64\n\n#[cfg(os = \"wasi\")]\npub def target_label -> StrView = \"wasm32-wasi\"\n\n#[cfg(not(os = \"wasi\"))]\npub def target_label -> StrView = \"native-host\"\n\ndef main -> Int64\n  assert cache_line_bytes >= 64_u64\n  assert target_label.size > 0_u64\n  0\nend",
            caption: "Verificado con `dm check`. Adapta constantes y enlaces limpiamente entre arquitecturas y sistemas operativos con cero asignaciones en el heap."
          }
        ]
      },
      {
        id: "cross-build-recipes",
        title: "Comandos de Compilación Cruzada por Objetivo",
        blocks: [
          {
            type: "p",
            text: "Usa las pestañas siguientes para comparar las invocaciones exactas de `dm check`, `dm verify` y `dm build` en Linux ARM64, Bare-Metal ARM32, RISC-V 64 y Wasm32-WASI:"
          },
          {
            type: "tabs",
            title: "Recetas de Compilación Cruzada (`dm check` y `dm build`)",
            tabs: [
              {
                label: "Linux ARM64",
                lang: "bash",
                intro: "Comprueba y compila un binario Linux ARM64 optimizado para CPUs Neoverse/Graviton con NEON + CRC32 por hardware y LTO completo:",
                code: "# 1. Comprobar tipos y evaluar #[cfg(target_arch = \"aarch64\")]\ndm check --target arm64 --os linux src/main.dm\n\n# 2. Compilar binario/objeto ARM64 verificado para neoverse-n1\ndm build --target aarch64-unknown-linux-gnu \\\n  --cpu neoverse-n1 --features +neon,+crc,+dotprod \\\n  -O3 --lto full --verified src/main.dm -o dist/app-arm64"
              },
              {
                label: "Bare-Metal ARM32",
                lang: "bash",
                intro: "Compila un módulo de firmware freestanding `no_alloc` para ARM32 (`--os none`) optimizado para tamaño en flash (`-Oz`) e inspecciona el ensamblador:",
                code: "# 1. Verificar límites no_alloc y contratos para ARM de 32 bits bare-metal\ndm check --target arm32 --os none firmware/driver.dm\ndm verify --target arm32 --os none firmware/driver.dm\n\n# 2. Emitir objeto y ensamblador optimizados en tamaño\ndm build --target arm32 --os none --cpu cortex-m4 \\\n  -Oz --lto none --emit-asm dist/driver.s \\\n  firmware/driver.dm -o dist/driver.o"
              },
              {
                label: "RISC-V 64",
                lang: "bash",
                intro: "Compila de forma cruzada un binario/objeto RISC-V de 64 bits para Linux o placas embebidas con extensiones estándar y de manipulación de bits:",
                code: "# 1. Validar tipos y #[cfg(target_arch = \"riscv64\")]\ndm check --target riscv64 --os linux src/main.dm\n\n# 2. Compilar para RV64GC con extensiones bitmanip\ndm build --target riscv64 --os linux \\\n  --features +m,+a,+f,+d,+c,+zba,+zbb \\\n  -O2 src/main.dm -o dist/app-riscv64.o"
              },
              {
                label: "Wasm32-WASI",
                lang: "bash",
                intro: "Construye un módulo portable WebAssembly/WASI (`Size` = 4 bytes) con Wasm SIMD128 habilitado para edge workers o sandboxes de plugins:",
                code: "# 1. Comprobar con #[cfg(os = \"wasi\")] y Size/USize de 32 bits\ndm check --target wasm32-wasi src/plugin.dm\n\n# 2. Compilar módulo WASI optimizado en tamaño con SIMD128\ndm build --target wasm32-wasi --features +simd128 \\\n  -Os --lto none src/plugin.dm -o dist/plugin.wasm"
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Comprobación cruzada en CI sin hardware de destino",
            text: "Incluso en un runner CI x86_64 sin sysroots ni enlazadores ARM64 o RISC-V instalados, ejecutar `dm check --target <arch> --os <os>` y `dm verify --target <arch> --os <os>` detecta incompatibilidades de `Size` entre 32 y 64 bits, ramas `#[cfg]` rotas y regresiones `no_alloc` en milisegundos."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuántas arquitecturas de CPU soporta Demantoid como objetivos de compilación de primera clase?",
        options: [
          "2 (`x86_64` y `arm64`)",
          "4 (`x86_64`, `arm64`, `riscv64`, `wasm32`)",
          "6 (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`)",
          "Solo la arquitectura host donde se compiló `dm`"
        ],
        answerIndex: 2,
        explanation: "Demantoid compila para 6 arquitecturas de CPU (`x86_64`, `x86`, `arm64`, `arm32`, `riscv64`, `wasm32`) en 6 entornos de SO (`linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`)."
      },
      {
        question: "¿Qué combinación de bandera CLI y declaración de módulo se usa para firmware bare-metal freestanding con cero asignaciones en el heap?",
        options: [
          "`--os none` junto con una declaración de módulo `no_alloc`",
          "`--os wasi` junto con `#[multiversion]`",
          "`--auto-parallel` junto con `task_scope`",
          "`--fast-math` junto con `std.net.http`"
        ],
        answerIndex: 0,
        explanation: "Declarar `no_alloc` exige cero asignaciones en el heap en compilación, y `--os none` selecciona un entorno bare-metal freestanding sin sistema operativo."
      },
      {
        question: "¿Qué cambia automáticamente cuando pasas `--target wasm32-wasi` o `--target arm32` a `dm check`?",
        options: [
          "Todas las variables `Int64` se truncan a 32 bits",
          "`Size` y `USize` pasan a medir 4 bytes (32 bits) y los predicados `#[cfg(...)]` se evalúan contra esa arquitectura y SO",
          "Se desactiva la verificación formal (`dm verify`)",
          "Todos los structs `#[repr(C)]` se convierten a JSON"
        ],
        answerIndex: 1,
        explanation: "Los tipos de ancho fijo (`Int64`, `UInt32`) conservan su tamaño exacto, mientras que los tipos de tamaño de puntero (`Size`/`USize`) pasan a 32 bits en `x86`/`arm32`/`wasm32` y `#[cfg(...)]` activa el código correspondiente."
      },
      {
        question: "¿Cómo interactúan `--cpu` y `--features` con `--target` durante `dm build`?",
        options: [
          "Reemplazan a `--target`, por lo que no se pueden pasar juntos",
          "Envían el ajuste de microarquitectura (`--cpu neoverse-n1`) y las extensiones ISA explícitas (`--features +simd128` o `+neon,+dotprod`) al backend LLVM 23 para el objetivo elegido",
          "Solo afectan al formateador `dm fmt`",
          "Desactivan `dispatch cpu` en tiempo de ejecución"
        ],
        answerIndex: 1,
        explanation: "`--target` elige la arquitectura y ABI, mientras que `--cpu` y `--features` afinan la planificación de instrucciones y habilitan extensiones ISA específicas en LLVM 23."
      }
    ]
  }
];
