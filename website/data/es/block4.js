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
    readMinutes: 22,
    cardSummary:
      "Escribe sistemas concurrentes sin carreras de datos con ejecutores duales (`task_scope` en hilos del SO e `io_scope` cooperativo), `async def` / `Task[T]`, `s.spawn(take buf)` MVS, `Locked[T].lock!` zero-copy, atómicos de hardware (`AtomicU128`, `InlineAtomic*`), `Channel[T]`, `std.sync.par`, `PollSet` + `TimerQueue` y autoparalelización.",
    summary:
      "La Capa 5 del modelo de memoria MVS de Demantoid combina ejecutores estructurados duales (`task_scope` sobre POSIX pthreads e `io_scope` cooperativo en un solo hilo) con `async def`/`Task[T]`, prevención de carreras de datos en compilación (`M0010`/`M0001`/`W0001`), la suite completa `std.sync.*` (`atomic`, `mutex`, `channel`, `par`, `reactor`) y autoparalelización de bucles respaldada por LLVM.",
    badges: ["Capa 5", "task_scope e io_scope", "async def", "Locked[T]", "Channel[T]", "std.sync.par"],
    sections: [
      {
        id: "structured-task-scope",
        title: "Ejecutores Duales (`task_scope` vs `io_scope`) y `async def` / `Task[T]`",
        blocks: [
          {
            type: "concept",
            why: "Los hilos sin estructura (`pthread_create` o goroutines sueltas) sobreviven a sus marcos de pila, filtran manejadores en retornos tempranos y obligan a usar un GC o envoltorios pesados `Arc<Mutex<T>>` solo para compartir contexto de solo lectura entre workers.",
            when: "Usa `task_scope do |s| ... end` para trabajo paralelo intensivo en CPU o bloqueante sobre hilos reales del SO. Usa `io_scope do |io| ... end` para orquestación cooperativa ligera en un solo hilo con cero sobrecoste de `pthread_create`. Marca funciones o métodos de struct como `async def` cuando necesites handles `Task[T]` componibles.",
            how: "`task_scope` lanza POSIX pthreads (`dm_task_spawn`), mientras que `io_scope` ejecuta tanto `io.spawn` como `async def` en línea sobre el hilo del SO llamador. Ambos ámbitos garantizan auto-join de todos los handles antes de salir — incluso dentro de bucles. Demantoid usa este modelo de ejecutores duales (hilos del SO + `io_scope` cooperativo + pool persistente `dm_par_*`), **no** un runtime de hilos verdes M:N."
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
            caption: "Los enlaces inmutables externos (`salt`, `tag`) se leen con seguridad desde todos los workers sin envoltorios `Arc` manuales porque `task_scope` nunca retorna mientras un worker siga ejecutándose."
          },
          {
            type: "h3",
            text: "`async def`, `Task[T]` y Ejecutores Duales (`task_scope` vs `io_scope`)"
          },
          {
            type: "p",
            text: "Tanto funciones libres como métodos de `struct` pueden declararse `async def`, devolviendo un `Task[T]` resuelto con `.await`, `.wait` o `.join` (los tres esperan la finalización y mueven el resultado al llamador; `.join` también recoge resultados de handles de hilos del SO creados con `scope.spawn`). Dentro de `task_scope` o `io_scope`, las tareas no esperadas hacen auto-join al salir del bloque; a nivel superior, resuelve cada `Task[T]` explícitamente con `.await`/`.wait`. Dentro de `io_scope do |io| ... end`, tanto `io.spawn` como `async def` corren de forma cooperativa en el hilo del SO llamador con cero sobrecoste de `pthread_create`. Hoy, `task_scope` (hilos estructurados del SO) e `io_scope` (cooperativo monohilo) son los ejecutores en producción; `spawn_detached` para tareas fire-and-forget que sobreviven al ámbito está en la hoja de ruta del runtime."
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo ejecutable: `async def` (función libre + método de struct) con `task_scope` e `io_scope`",
            doctest: true,
            code: "module AsyncDualExecutorDemo\n\nstruct WorkerPool\n  factor: Int64\nend\n\nimpl WorkerPool\n  async def scale(x: Int64) -> Int64\n    x * @factor\n  end\nend\n\nasync def square(n: Int64) -> Int64\n  n * n\nend\n\ndef main -> Int64\n  pool = WorkerPool.new(factor: 3)\n\n  # A nivel superior, `async def` devuelve `Task[T]`, resuelto con `.await`, `.wait` o `.join`\n  t1 = square(7)\n  t2 = pool.scale(10)\n  assert t1.await == 49\n  assert t2.wait == 30\n\n  # Hilos paralelos del SO (`task_scope`) para fan-out de CPU\n  cpu_sum = task_scope do |s|\n    a = s.spawn { square(6).await }\n    b = s.spawn { pool.scale(8).await }\n    a.join + b.join\n  end\n  assert cpu_sum == 60\n\n  # Ejecutor cooperativo en un solo hilo (`io_scope`): cero sobrecoste de pthread_create\n  io_sum = io_scope do |io|\n    a = io.spawn { 10 + 5 }\n    b = io.spawn { pool.scale(4).await }\n    a.await + b.await\n  end\n  assert io_sum == 27\n  0\nend",
            caption: "Verificado con `dm check`. Combina funciones y métodos `async def` con ambos ejecutores de producción (`task_scope` e `io_scope`)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Seguro dentro de bucles y sin sobrecoste de runtime M:N",
            text: "Como `task_scope` e `io_scope` rastrean y hacen auto-join de todos los handles creados en su cuerpo antes de salir en cada iteración, colocar cualquiera de los dos dentro de un bucle `while` o `for` libera recursos limpiamente sin fugas ni planificador de hilos verdes M:N."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Errores, salidas tempranas (`return`/`try`), trampas `assert` y bloqueo en `io_scope`",
            text: "Si una tarea lanzada devuelve `Err(...)`, el error regresa limpiamente al padre a través de `.join` (`Result[T, E]`). Si el padre ejecuta un `return` temprano o propaga un error con `try` dentro de `task_scope`, el ámbito hace auto-join de los handles restantes antes de salir; en cambio, una trampa fatal `assert` dentro de un worker aborta el proceso. Por último, como `io_scope` es cooperativo sobre el hilo llamador, cualquier syscall bloqueante o bucle intensivo de CPU dejará sin turno a las tareas hermanas: delega el trabajo de CPU o bloqueante a `task_scope`."
          }
        ]
      },
      {
        id: "mvs-memory-and-data-race-prevention",
        title: "Prevención de Carreras de Datos MVS (`M0010`/`M0001`/`W0001`) y Memoria bajo Concurrencia",
        blocks: [
          {
            type: "concept",
            why: "Las carreras de datos ocurren cuando dos hilos mutan —o leen y mutan— la misma memoria sin sincronización. Además, capturar a ciegas un `Array[T]` grande dentro de un closure puede provocar clones ocultos costosos si no conoces cómo mueve o comparte el runtime cada tipo.",
            when: "Transfiere propiedad mutable exclusiva a un worker con `s.spawn(take buf) do |mut b| ... end`, comparte estado mutable sincronizado con `Locked[T]`/`Channel[T]`/`Atomic*`, y usa `std.sync.par` para arrays grandes en paralelo.",
            how: "`dm check` rechaza mutar una variable externa no-sync desde una tarea lanzada (`M0010`), rechaza reusar un valor movido con `take` (`M0001`) y advierte ante sombreado o valores sin usar (`W0001`). Los handles sincronizados (`Locked[T]`, `Channel[T]`, `Atomic*`, `Mutex`, `RwLock`, `OnceCell`, `CancelToken`, `PollSet`, sockets) pertenecen a la lista blanca Sync del compilador y están exentos de `M0010`."
          },
          {
            type: "table",
            caption: "Memoria bajo Concurrencia: comportamiento exacto de captura y transferencia en `task_scope`",
            headers: ["Patrón de captura / transferencia", "Comportamiento en memoria", "Comprobación del compilador y guía"],
            rows: [
              ["Locales `Copy` (`Int64`, `Float64`, `Bool`, `UInt64`)", "Copiados por valor al entorno de la tarea.", "Cero sobrecoste en el heap; seguro en cualquier número de workers."],
              ["`String` capturado de solo lectura", "**Incremento O(1) de refcount ARC** (o copia SSO/Static de 24B), COW detach seguro al mutar, liberado al salir el worker.", "Rápido y seguro para compartir en solo lectura sin `Arc` manual."],
              ["`Array[T]` / structs planos capturados de solo lectura", "**¡Clonado profundo O(N)!** Copia el buffer completo al entorno de la tarea.", "Evita capturar arrays grandes por valor: usa `std.sync.par`, `s.spawn(take arr)` o `Locked[Array[T]]`."],
              ["`s.spawn(take x) do |mut y| ... end`", "**Transferencia de propiedad 0-copy** al worker.", "Error `M0001` (use-after-move) si el padre intenta reusar `x` tras `take`."],
              ["Handles Sync (`Locked[T]`, `Channel[T]`, `Atomic*`, `Mutex`, `RwLock`, `OnceCell`, `CancelToken`, `PollSet`, sockets)", "Exentos de `M0010`; copia superficial del handle al worker, el padre libera determinísticamente tras el auto-join de `task_scope`.", "Úsalos para estado mutable compartido y sincronizado entre hilos."],
              ["Vistas (`StrView`, `Bytes`, `view struct`)", "Préstamo 0-copy dentro de `task_scope` (el auto-join garantiza el tiempo de vida).", "Las vistas de 2.ª clase nunca pueden almacenarse en `Locked[T]` ni enviarse por `Channel[T]`."]
            ]
          },
          {
            type: "compare",
            leftTitle: "Rechazado en compilación (`M0010` / `M0001`)",
            leftLang: "dm",
            leftCode: "buf = [1, 2, 3]\ntask_scope do |s|\n  # ERROR M0010: no se puede mutar el local externo\n  # no-sync `buf` dentro de una tarea lanzada\n  _t = s.spawn { buf.push!(4); 0 }\nend\n\ntask_scope do |s|\n  _t = s.spawn(take buf) do |mut b|\n    b.push!(4); 0\n  end\n  # ERROR M0001: uso del valor movido `buf`\n  _n = buf.size\nend",
            rightTitle: "Patrones MVS seguros (`take` y `Locked[T].lock!`)",
            rightLang: "dm",
            rightCode: "# 1. Movimiento 0-copy para propiedad exclusiva del worker\nbuf = [1, 2, 3]\nsum = task_scope do |s|\n  h = s.spawn(take buf) do |mut b|\n    b.push!(4)\n    b.size.to_int\n  end\n  h.join\nend\n\n# 2. Mutación sincronizada 0-copy mediante Locked[T]\nshared = Locked[Array[Int64]].new(take [1, 2])\ntask_scope do |s|\n  _a = s.spawn { shared.lock! { |mut v| v.push!(3) }; 0 }\n  _b = s.spawn { shared.lock! { |mut v| v.push!(4) }; 0 }\nend"
          },
          {
            type: "code",
            lang: "dm",
            title: "Concurrencia MVS ejecutable: `s.spawn(take buf)` y `Locked[T].lock!` zero-copy",
            doctest: true,
            code: "module MvsConcurrencyDemo\n\nimport std.sync.mutex\n\ndef main -> Int64\n  # 1. Transferencia de propiedad 0-copy a un worker vía `s.spawn(take buf)`\n  buf = [10, 20, 30, 40]\n  moved_sum = task_scope do |s|\n    h = s.spawn(take buf) do |mut b|\n      b.push!(50)\n      acc = 0\n      for x in b\n        acc += x\n      end\n      acc\n    end\n    h.join\n  end\n  assert moved_sum == 150\n\n  # 2. Estado mutable compartido con `Locked[T]` (0-copy, sin `Clone`, unlock determinista `defer`)\n  log = Locked[Array[Int64]].new(take Array[Int64].new)\n  task_scope do |s|\n    _a = s.spawn do\n      log.lock! do |mut items|\n        items.push!(1)\n      end\n      0\n    end\n    _b = s.spawn do\n      log.lock! do |mut items|\n        items.push!(2)\n      end\n      0\n    end\n  end\n\n  total_items = 0\n  log.lock! do |mut items|\n    total_items = items.size.to_int\n  end\n  assert total_items == 2\n  0\nend",
            caption: "Verificado con `dm check`. `Locked[T].lock! do |mut v| ... end` cede acceso mutable directo in-place sin exigir `Clone` y libera el lock determinísticamente con `defer`."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Deadlocks y doble `take`: qué previene MVS y qué depende del diseño",
            text: "`Locked[T]` elimina las **carreras de datos**, no los **deadlocks**: su mutex no es reentrante (llamar a `shared.lock!` anidado desde el mismo hilo produce un deadlock inmediato) y, si adquieres dos locks, debes tomarlos siempre en el mismo orden global. En cambio, intentar pasar `take buf` a dos llamadas hermanas `s.spawn` sí se bloquea en compilación con error `M0001` (use-after-move)."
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
            when: "Usa `AtomicI64`, `AtomicU64`, `AtomicI32` y `AtomicBool` para handles atómicos RAII entre hilos; `InlineAtomicI64`/`InlineAtomicU64` para atómicos embebidos en structs sin heap; `AtomicU128` para estructuras lock-free libres de ABA; `Locked[T]` para valores protegidos por mutex zero-copy; `OnceCell[T]` para singletons perezosos; y `RwLock`/`Barrier`/`Semaphore` para coordinación multifase.",
            how: "Los atómicos en heap envuelven celdas C11/LLVM con ordenamientos explícitos `ORDER_RELAXED`/`ACQUIRE`/`RELEASE`/`ACQ_REL`/`SEQ_CST` e `impl Drop`. `InlineAtomicI64`/`InlineAtomicU64` usan atómicos LLVM inline con 0 `malloc` y 0 FFI C. `AtomicU128` es `#[repr(C, align(16))]`, bajando directo a `LOCK CMPXCHG16B` en x86_64 y `CASP` en ARM64."
          },
          {
            type: "table",
            caption: "Primitivas principales en `std.sync.atomic` y `std.sync.mutex`",
            headers: ["Tipo / Módulo", "Mecanismo subyacente", "Operaciones clave", "Caso de uso principal"],
            rows: [
              ["`AtomicI64` (`std.sync.atomic`)", "C11 `_Atomic int64_t` (RAII `Drop`)", "`load`, `store!`, `fetch_add!`, `compare_exchange!`, `*_ord`", "Métricas lock-free, números de secuencia, work stealing."],
              ["`AtomicU64` / `AtomicI32` (`std.sync.atomic`)", "Celda atómica nativa LLVM (RAII `Drop`)", "`load`/`load_acquire`, `store!`/`store_release!`, `fetch_add!`, `compare_exchange!`", "Máscaras/contadores sin signo (`AtomicU64`) y estados compactos de 32 bits (`AtomicI32`)."],
              ["`InlineAtomicI64` / `InlineAtomicU64` (`std.sync.atomic`)", "Atómicos LLVM inline zero-alloc (0 `malloc`, 0 FFI C)", "`new`, `load*`, `store*!`, `swap!`, `compare_exchange!`, `fetch_add!`", "Atómicos embebidos en structs, anillos lock-free y búferes compartidos."],
              ["`AtomicBool` (`std.sync.atomic`)", "C11 `_Atomic bool` / inline 32-bit", "`load`, `store!`, `swap!`, `compare_exchange!`", "Banderas de apagado, spinlocks, señales one-shot."],
              ["`AtomicU128` (`std.sync.atomic`)", "`#[repr(C, align(16))]` (`CMPXCHG16B`/`CASP`)", "`pack(lo, hi)`, `unpack_lo`, `unpack_hi`, `load`, `compare_exchange!`", "Pilas/colas lock-free sin ABA (`ptr` + `gen`)."],
              ["`Mutex` / `MutexI64` (`std.sync.mutex`)", "POSIX `pthread_mutex_t`", "`lock!`, `try_lock!`, `unlock!`; `MutexI64.add!`", "Exclusión mutua de bajo nivel y enteros protegidos."],
              ["`Locked[T]` (`std.sync.mutex`)", "Celda genérica protegida por mutex (0-copy, sin `Clone`)", "`Locked[T].new(take val)`, `lock! do |mut v| ... end` (unlock `defer`)", "Estado compartido tipado imposible de leer o mutar sin lock."],
              ["`OnceCell[T]` (`std.sync.mutex`)", "Celda de asignación única thread-safe (`T: Clone`)", "`set!`, `get`, `get_or_init!`, `is_init?`", "Inicialización perezosa libre de carreras entre hilos."],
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
            when: "Usa `Channel[T]` para pipelines MPMC tipados (con `or break`, `recv_timeout!` y `select_first`), `SpscRingI64` para rutas calientes SPSC sin asignaciones, `std.sync.par` para reducciones paralelas explícitas (`PAR_MIN_CHUNK = 2048`) y `std.sync.reactor` (`PollSet`, `TimerQueue`, `CancelToken`) para servicios guiados por eventos.",
            how: "`Channel[T].bounded(cap)` aplica contrapresión en `send!` y devuelve `None` en `recv!` al cerrarse y vaciarse — manejado limpiamente con `item = ch.recv! or break`. `PollSet` multiplexa descriptores POSIX reales, `TimerQueue` agenda plazos en un heap binario `O(log N)` con poda automática de cancelados y `CancelToken` + `Deadline` propagan cancelación cooperativa."
          },
          {
            type: "code",
            lang: "dm",
            title: "Canales sin pánicos (`or break`, `recv_timeout!`, `select_first`), `SpscRingI64`, `CancelToken` y `AtomicU128`",
            doctest: true,
            code: "module ChannelAndCancelDemo\n\nimport std.sync.atomic\nimport std.sync.channel\nimport std.sync.mutex\nimport std.sync.reactor\nimport std.sync.thread\n\ndef main -> Int64\n  processed = AtomicI64.new(0)\n  ch = Channel[Int64].bounded(16)\n  config = OnceCell[String].new\n  cancel = CancelToken.new\n  deadline = Deadline.after_ms(500)\n\n  total = task_scope do |s|\n    producer = s.spawn do\n      _ = config.set!(\"worker-v1\".to_string)\n      i = 1\n      while i <= 100 && !cancel.cancelled? && !deadline.expired?\n        _ = ch.send!(i)\n        i += 1\n      end\n      ch.close!\n      0\n    end\n\n    worker = s.spawn do\n      acc = 0\n      while true\n        # Recepción sin pánicos: sale limpiamente cuando el canal cierra y vacía\n        item = ch.recv! or break\n        processed.fetch_add!(1)\n        acc += item\n      end\n      acc\n    end\n\n    _ = producer.join\n    worker.join\n  end\n\n  assert total == 5050\n  assert processed.load == 100\n  assert config.is_init?\n\n  # Recepción con timeout y `select_first` multicanal\n  ch_a = Channel[Int64].bounded(4)\n  ch_b = Channel[Int64].bounded(4)\n  assert ch_a.recv_timeout!(1).none?\n  _ = ch_b.send!(42)\n  if chosen = channel.select_first(mut ch_a, mut ch_b, 50)\n    assert chosen == 42\n  else\n    return 1\n  end\n\n  # Anillo SPSC lock-free sin heap (`SpscRingI64`)\n  ring = SpscRingI64.new\n  assert ring.push!(99)\n  if popped = ring.pop!\n    assert popped == 99\n  else\n    return 1\n  end\n\n  # CAS atómico lock-free de 128 bits (puntero etiquetado + generación)\n  v0 = AtomicU128.pack(0x1000_u64, 1_u64)\n  v1 = AtomicU128.pack(0x2000_u64, 2_u64)\n  head = AtomicU128.new(v0)\n  assert head.compare_exchange!(v0, v1)\n  assert AtomicU128.unpack_hi(head.load) == 2_u64\n  0\nend",
            caption: "Verificado con `dm check` (sin pánicos). Combina `Channel[Int64]` con `or break`, `recv_timeout!`, `select_first`, `SpscRingI64`, `CancelToken`, `Deadline`, `OnceCell[String]` y `AtomicU128`."
          },
          {
            type: "p",
            text: "Para arrays numéricos paralelos y servidores guiados por eventos, `std.sync.par` (con respaldo secuencial automático por debajo de `PAR_MIN_CHUNK = 2048` elementos) y `std.sync.reactor` (`PollSet`, `TimerQueue` y `effective_timeout_ms` verificado formalmente) se componen de forma directa:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo ejecutable: reducciones/transformaciones `std.sync.par` y `std.sync.reactor` (`PollSet` + `TimerQueue`)",
            doctest: true,
            code: "module ParAndReactorDemo\n\nimport std.sync.par\nimport std.sync.reactor\n\ndef main -> Int64\n  # 1. Reducciones multinúcleo y transformación in-place (`PAR_MIN_CHUNK = 2048`)\n  nums = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]\n  assert par.sum_i64(nums) == 55\n\n  xs = [1.0, 2.0, 3.0, 4.0]\n  ys = [10.0, 20.0, 30.0, 40.0]\n  assert par.dot_f64(xs, ys) == 300.0\n  par.scale_f64!(mut xs, 2.0)\n  assert xs[0] == 2.0 && xs[3] == 8.0\n\n  # 2. `PollSet` multi-FD + `TimerQueue` O(log N) + `effective_timeout_ms` verificado\n  ps = PollSet.new\n  tq = TimerQueue.new\n  t_cancel = tq.schedule_after_ms!(100)\n  t_live = tq.schedule_after_ms!(1)\n  assert tq.cancel!(t_cancel)\n\n  wait_ms = reactor.effective_timeout_ms(50, tq.next_deadline_ms)\n  assert wait_ms >= 0 && wait_ms <= 50\n  match ps.poll!(wait_ms)\n    when Ok(events) then assert events.size == 0_u64\n    when Err(_) then return 1\n  end\n  if fired = tq.wait_next!\n    assert fired == t_live\n  else\n    return 1\n  end\n  0\nend",
            caption: "Verificado con `dm check`. `par.sum_i64`, `par.dot_f64` y `par.scale_f64!` dividen arrays grandes entre hilos del SO (`PAR_MIN_CHUNK = 2048`) mientras `PollSet` + `TimerQueue` impulsan bucles de eventos no bloqueantes."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`std.sync.par`:** ofrece `par.sum_i64`, `par.sum_f64`, `par.dot_f64`, `par.min_i64`, `par.max_i64` y `par.scale_f64!` in-place con respaldo secuencial automático bajo `PAR_MIN_CHUNK = 2048`.",
              "**`PollSet`:** registra múltiples descriptores POSIX (`POLL_IN` / `POLL_OUT`), espera mediante `poll!(timeout_ms)` y devuelve `Ok([])` al expirar el timeout, `Ok(events)` con descriptores listos o colgados (`ev.fd`, `ev.readable?`, `ev.writable?`, `ev.hangup?`, `ev.error?`), o `Err(IoError)` ante errores del SO.",
              "**`TimerQueue`:** programa temporizadores con `schedule_after_ms!(ms)`, soporta cancelación lógica `O(1)` (`cancel!(tid)`) con poda automática del heap para no filtrar memoria y calcula `next_deadline_ms` para `reactor.effective_timeout_ms`.",
              "**`CancelToken`:** bandera atómica de cancelación cooperativa (`cancel!`, `cancelled?`) compartida limpiamente entre workers de `task_scope` junto con `Deadline.after_ms(ms)` de `std.sync.thread`."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Contrapresión en `Channel[T]`, olvido de `ch.close!` y regla SPSC de `SpscRingI64`",
            text: "En un `Channel[T]` acotado, `send!` bloquea mientras el buffer está lleno (contrapresión) y devuelve `false` si el canal ya se cerró. **Olvidar `ch.close!` —por ejemplo tras un `return` temprano por error— bloquea indefinidamente** a los consumidores en `ch.recv! or break` y congela la salida de `task_scope`: empareja siempre el productor con `defer { ch.close! }`. Por su parte, `SpscRingI64` es estrictamente **un solo productor y un solo consumidor** (`push!` devuelve `false` sin bloquear cuando está lleno)."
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
            kind: "warning",
            title: "Elegibilidad de bucles y redondeo IEEE-754 en reducciones `Float64`",
            text: "`--auto-parallel` paraleliza reducciones puras de `Int64` y `Float64` (`+=` / `*=`, paso `+1`) y descarta automáticamente bucles con `break`, efectos laterales o escrituras con aliasing. Como la suma en coma flotante IEEE-754 no es estrictamente asociativa, las reducciones paralelas de `Float64` pueden variar en el último ULP frente al orden secuencial; usa `--no-auto-parallel` cuando necesites reproducibilidad bit a bit."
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
        question: "¿Qué ocurre en memoria al capturar un `Array[T]` grande en solo lectura dentro de `s.spawn { ... }` frente a moverlo con `s.spawn(take arr)` o envolverlo en `Locked[Array[T]]`?",
        options: [
          "Capturar un `Array[T]` en solo lectura incrementa un refcount ARC O(1) igual que `String`",
          "Capturar un `Array[T]` en solo lectura hace un clonado profundo O(N) al entorno de la tarea; usa `s.spawn(take arr)` (movimiento 0-copy), `Locked[Array[T]]` o `std.sync.par` para arrays grandes",
          "Los arrays no pueden usarse dentro de `task_scope`",
          "`s.spawn(take arr)` clona el array dos veces"
        ],
        answerIndex: 1,
        explanation: "Mientras que `String` usa conteo de referencias ARC O(1) en capturas de solo lectura, `Array[T]` y structs planos se clonan profundamente. Usa `s.spawn(take arr)` para transferencia 0-copy (`M0001` impide reusar en el padre), `Locked[Array[T]]` para compartir con sincronización o `std.sync.par` para reducciones paralelas."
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
          },
          {
            type: "callout",
            kind: "warning",
            title: "Protocolos empaquetados, potencias de dos en `align(N)` y tipos C-ABI",
            text: "`align(N)` exige estrictamente una potencia de dos (`1, 2, 4, 8, 16, 32, 64...`); cualquier otro valor se rechaza en compilación. Para formatos binarios de red sin relleno (packed/desalineados), lee y escribe bytes explícitamente con `std.core.endian` en lugar de hacer casts crudos de structs empaquetados. Además, en structs `#[repr(C)]` compartidos con C usa únicamente tipos C-ABI de tamaño fijo, nunca contenedores gestionados por Demantoid como `String` o `Array[T]`."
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
            text: "Recuerda que Demantoid omite intencionadamente el operador unario `~` para inversión de bits: usa máscaras XOR explícitas como `x ^ 0xFFFFFFFF_u32` o `x ^ 0xFFFFFFFFFFFFFFFF_u64` para que el ancho de bits sea siempre inequívoco. Respecto a casos límite: `bits.rotl64` y `bits.rotr64` envuelven el desplazamiento módulo 64 limpiamente, mientras que `bits.div_rem_u128_u64(n, divisor)` exige `divisor > 0` y que el cociente quepa en `UInt64` (es decir, `hi < divisor`, donde `hi = (n >> 64).to_u64`) — valida ambas precondiciones antes de llamar para evitar una trampa de hardware `#DE`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Múltiples usos de `std.core.bits`: curva Z de Morton 2D (`pdep64`/`pext64`) y producto exacto de 128 bits",
            code: "# 1. Empaquetar y desempaquetar coordenadas 2D (x, y) en clave Z de Morton de 64 bits (BMI2 PDEP/PEXT)\nEVEN_BITS: UInt64 = 0x5555555555555555_u64\nODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\nmorton = bits.pdep64(x, EVEN_BITS) | bits.pdep64(y, ODD_BITS)\norig_x = bits.pext64(morton, EVEN_BITS)\norig_y = bits.pext64(morton, ODD_BITS)\n\n# 2. Producto exacto 64x64 -> 128 bits sin overflow (MULX / MUL+UMULH)\n(lo, hi) = bits.widening_mul64(a, b)\n# 3. Multiplicación sin acarreo en GF(2) para GHASH / CRC (PCLMULQDQ / PMULL)\ngf_prod: UInt128 = bits.clmul64(a, b)"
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
            type: "p",
            text: "Para parsear y serializar protocolos binarios sin copias ni fallos de alineación, `std.core.endian` ofrece lectores con comprobación de límites sobre `Bytes` —por ejemplo, `endian.try_read_be_u32(buf, off)` comprueba `off <= buf.size && buf.size - off >= 4` y devuelve `Option[UInt32]` (`None` en tramas truncadas), mientras `endian.read_be_u32(buf, off)` asume límites ya validados y `endian.write_be_u32(val)` devuelve un `FixedArray[UInt8, 4]` sin heap."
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
          },
          {
            type: "callout",
            kind: "warning",
            title: "MMIO simulado vs. hardware real y barreras tras escrituras no temporales",
            text: "`MmioReg32`/`MmioReg64` son modelos simulados seguros en memoria para tests en el host y pruebas formales; para lecturas/escrituras volátiles reales sobre direcciones físicas usa `HwMmioReg32`/`HwMmioReg64` dentro de una frontera `trusted`. Además, como `mem.stream_store_*` y `stream_copy!` omiten la ruta normal de caché, emite siempre una barrera de memoria explícita (p. ej. fence atómico `ORDER_RELEASE`/`SFENCE`) antes de que lecturas normales posteriores esperen observar los datos escritos."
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
            text: "Combinar `.load`, la comparación por carril `(v == needle).bitmask` y `for bit in mask.ones` te da escaneo estructural estilo `simdjson` en Demantoid limpio y legible, sin un solo intrínseco crudo:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Patrón de escaneo SIMD de bytes: `.bitmask` + `for bit in mask.ones` zero-alloc",
            code: "# Escanea 16 bytes a la vez buscando delimitadores estructurales JSON (',' = 44, ':' = 58)\nv = u8x16.load(ptr, offset)\nmask = ((v == 44_u8) | (v == 58_u8)).bitmask\nfor bit in mask.ones\n  pos = offset + bit.to_i64\n  record_token_pos!(pos)\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Colas no múltiplos de 16/32 y vectores de 256 bits en CPUs sin AVX2",
            text: "Cuando la longitud del buffer no es múltiplo de 16 o 32, protege siempre el bucle SIMD con `offset + lanes <= buf.size` (nunca cargues más allá de `buf.size`) y procesa los bytes sobrantes con un **bucle escalar de cola** (`while i < n`). Si utilizas vectores de 256 bits (`u8x32` o `f64x4`) en una CPU sin AVX2, LLVM legaliza y divide automáticamente cada operación en instrucciones de 128 bits sin provocar ningún fallo `SIGILL`."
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
            title: "Saturación de píxeles sin ramas y SAD de 16 carriles con `saturating do`",
            code: "# 1. Aumentar brillo acotado a 255 en 16 píxeles UInt8 en 1 instrucción (PADDUSB / UQADD)\nbrightened = saturating do\n  pixels + u8x16.splat(32_u8)\nend\n\n# 2. Calcula |a - b| en 16 carriles UInt8 en 3 instrucciones (PSUBUSB + PSUBUSB + POR)\ndiff = saturating do\n  (a - b) | (b - a)\nend"
          },
          {
            type: "p",
            text: "Ten en cuenta que `saturating do ... end` tiene alcance estrictamente **léxico** y aplica solo a operaciones enteras o vectoriales `+` y `-` escritas dentro del bloque: `*`, `/`, la aritmética en coma flotante y las funciones auxiliares invocadas desde dentro conservan su semántica normal."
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
          },
          {
            type: "callout",
            kind: "warning",
            title: "Rama `else` obligatoria y peligro de llamar a `#[target_feature]` sin guardia",
            text: "En `dispatch cpu`, la rama de respaldo `else` es **obligatoria** para garantizar portabilidad cuando la CPU carece de extensiones SIMD opcionales. Nunca llames directamente a una función marcada `#[target_feature(\"avx2\")]` fuera de una guardia `dispatch cpu` correspondiente: ejecutar instrucciones AVX2 sin comprobar CPUID aborta con `SIGILL` en CPUs antiguas."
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
      "Llama a bibliotecas C11 sin sobrecoste con `extern_spec(\"lib\", allocator: ...)` y anotaciones de ownership (`safe def`, `borrows`, `consumes`, `returns_owned`), aislamiento `trusted(reason: \"...\")`, wrappers RAII (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`), callbacks `#[extern_c(no_unwind)]`, `sandbox: :process` y `dm audit --strict-ffi`.",
    summary:
      "Demantoid separa de forma explícita su allocator nativo (DME) de `libc` y de los allocators propios de cada biblioteca C mediante `extern_spec` con metadatos de ownership, aislamiento obligatorio en `trusted(reason: \"...\")`, wrappers RAII tipados por allocator en `std.os.ffi`, trampas deterministas en runtime, aislamiento opcional `sandbox: :process` y auditoría TCB con `dm audit --strict-ffi`.",
    badges: ["extern_spec", "trusted", "std.os.ffi", "DME vs libc", "sandbox: :process", "dm audit --strict-ffi"],
    sections: [
      {
        id: "extern-spec-and-trusted-tcb",
        title: "La Frontera TCB: `extern_spec`, Allocators (DME vs `libc`) y `trusted`",
        blocks: [
          {
            type: "concept",
            why: "Los objetos de Demantoid viven en **DME** (el allocator propio del runtime), mientras que las bibliotecas C reservan en `libc` (`malloc`/`free`) o en sus propios allocators (`sqlite3_free`, `OPENSSL_free`). Mezclar punteros entre allocators corrompe el heap, y dispersar llamadas crudas a C impide auditar la seguridad.",
            when: "Declara cada función C dentro de `extern_spec(\"lib\", link: \"...\", allocator: :libc | :dme | :custom(free: \"...\") | :none)` especificando el ownership de parámetros y retornos. Envuelve toda llamada FFI no-`safe` dentro de `trusted(reason: \"...\") do ... end` y marca con `pub trusted def` cualquier API pública que exponga `RawPtr`.",
            how: "`dm check` exige estar dentro de `trusted` para llamar a símbolos de `extern_spec`, salvo en funciones puras sin punteros marcadas `safe def` o en bloques `sandbox: :process` / `:wasm`. Los parámetros `consumes` aplican semántica de movimiento (`take`) y bloquean el double-free en tiempo de compilación."
          },
          {
            type: "table",
            caption: "Anotaciones de allocator, sandbox y ownership en `extern_spec`",
            headers: ["Anotación en `extern_spec`", "Significado de ownership / ABI", "Ejemplo real"],
            rows: [
              ["`allocator: :libc | :dme | :custom(free: \"...\") | :none`", "Declara qué allocator gestiona los recursos de la biblioteca (sellado en `specs.lock`).", "`extern_spec(\"sqlite3\", link: \"sqlite3\", allocator: :custom(free: \"sqlite3_free\"))`"],
              ["`safe def`", "Función C pura sin `RawPtr` ni `CStr`; invocable directamente sin bloque `trusted`.", "`safe def c_abs(x: Int32) -> Int32 as \"abs\"`"],
              ["`borrows` / `borrows_mut`", "C lee o escribe el búfer durante la llamada sin tomar ownership del puntero.", "`def memmove(borrows_mut dst: RawPtr, borrows src: RawPtr, n: Size)`"],
              ["`consumes`", "Transfiere ownership a C (semántica *move*): reusar el argumento tras la llamada es error de compilación.", "`def c_free(consumes(allocator: :libc) ptr: RawPtr) as \"free\"`"],
              ["`out_owned` / `returns_owned`", "C reserva y transfiere ownership al llamador (vía parámetro de salida `T**` o retorno).", "`def c_strdup(borrows s: CStr) -> returns_owned(allocator: :libc, nullable: true) RawPtr`"],
              ["`borrows_from(p)` / `borrows_static`", "Puntero prestado ligado al tiempo de vida de `p` o estático inmortal (nunca liberar).", "`def c_errmsg(db: RawPtr) -> borrows_from(db) CStr as \"sqlite3_errmsg\"`"],
              ["`#[extern_c(no_unwind)]`", "Atributo para callbacks Demantoid invocados desde C (`qsort`, OpenSSL ALPN, Expat); garantiza `nounwind` en LLVM.", "`#[extern_c(no_unwind)] def cmp_i32(a: RawPtr, b: RawPtr) -> Int32`"]
            ]
          },
          {
            type: "compare",
            leftTitle: "Cabecera C11 (`libc` + `libm`)",
            leftLang: "c",
            leftCode: "int    abs(int x);\nsize_t strlen(const char *s);\nchar  *strdup(const char *s);\nvoid   free(void *ptr);\ndouble hypot(double x, double y);",
            rightTitle: "`extern_spec` en Demantoid con allocators, `safe def` y ownership",
            rightLang: "dm",
            rightCode: "extern_spec(\"libc\", allocator: :libc)\n  safe def c_abs(x: Int32) -> Int32 as \"abs\"\n  def c_strlen(borrows s: CStr) -> Size as \"strlen\"\n  def c_strdup(borrows s: CStr)\n    -> returns_owned(allocator: :libc, nullable: true) RawPtr as \"strdup\"\n  def c_free(consumes(allocator: :libc) ptr: RawPtr) as \"free\"\nend\n\nextern_spec(\"libm\", link: \"m\", allocator: :none)\n  safe def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend"
          },
          {
            type: "p",
            text: "De forma crucial, `trusted` **nunca desactiva el comprobador de tipos ni la exclusividad MVS**. Incluso dentro de un bloque `trusted`, `dm check` rechaza pasar un `String` donde se espera `ffi.CStr`, rechaza el aliasing mutable (`mut v` pasado dos veces) y rechaza volver a usar un puntero tras una llamada `consumes`. Cuando una función C anotada con `nullable: true` puede devolver `NULL`, comprueba siempre `ffi.null?(ptr)` antes de desreferenciar (y envuelve el puntero válido de inmediato en `Option`/`Result`, `CAllocBuf` o `ForeignHandle`); si la biblioteca informa fallos mediante `errno`, inspecciónalo con helpers de `std.os.ffi`/libc y tradúcelo a `IoError` o `Result`."
          }
        ]
      },
      {
        id: "std-os-ffi-and-raii-handles",
        title: "`std.os.ffi`: Wrappers RAII por Allocator (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`, `CString`)",
        blocks: [
          {
            type: "concept",
            why: "Usar `RawPtr` directamente en código de aplicación provoca fugas en caminos de error, double-free y mezcla accidental de punteros DME con `libc::free`. Además, pasar vistas sin terminador NUL a C causa lecturas fuera de límites.",
            when: "Usa `CAllocBuf` para búferes del heap `libc`, `DmeRawBuf` para búferes crudos en DME, `CString` para cadenas validadas sin NUL interno, `ForeignHandle` para handles opacos con destructor propio (`X509_free`, `sqlite3_close_v2`) y `OutSlot` para parámetros de salida `T**`.",
            how: "`CAllocBuf` y `DmeRawBuf` son tipos disjuntos con `impl Drop` que nulifican `@ptr` al liberar o en `into_raw!` (consulta [No-Alloc y DME](#guide/no-alloc-and-dme) para la arquitectura de slabs/páginas de DME). `ForeignHandle.transfer_if!(ok)` soporta transferencias condicionales de ownership a C (como `SSL_CTX_add_extra_chain_cert`), desarmando `Drop` solo si C aceptó la propiedad."
          },
          {
            type: "table",
            caption: "Wrappers RAII tipados por allocator en `std.os.ffi`",
            headers: ["Tipo en `std.os.ffi`", "Allocator / Rol", "Operaciones principales"],
            rows: [
              ["`CAllocBuf`", "Heap `:libc` (RAII `Drop` → `ffi.free`)", "`alloc`, `from_raw` (rechaza punteros DME), `realloc!`, `as_ptr`, `into_raw!`, `free!`"],
              ["`DmeRawBuf`", "Heap `:dme` (RAII `Drop` → `dm_rt_dme_free`)", "`alloc`, `from_raw` (exige `dme_owns_ptr?`), `realloc!`, `usable_size`, `as_ptr`, `into_raw!`"],
              ["`CString`", "Cadena C validada (0 bytes `\\0` internos)", "`try_new(s)` → `Result[CString, String]`, `as_cstr`, `as_str`, `len`"],
              ["`ForeignHandle`", "Handle C con destructor `Fn(RawPtr)`", "`from_raw(ptr, dtor)`, `as_ptr`, `into_raw!`, `transfer_if!(ok)`, `close!`"],
              ["`OutSlot`", "Contenedor inicializado en `NULL` para `T**`", "`empty`, `null?`, `get`, `set!`, `take_raw!`"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Ejemplo FFI seguro con `safe def`, `CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle` y `OutSlot`",
            doctest: true,
            code: "module SafeFfiRaiiDemo\n\nimport std.os.ffi\n\nextern_spec(\"libm\", link: \"m\", allocator: :none)\n  safe def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\ndef noop_dtor(p: RawPtr)\n  _ = p\nend\n\ndef main -> Int64\n  # 1. `safe def` sin punteros se invoca directamente sin `trusted`\n  assert libm.c_hypot(3.0, 4.0) == 5.0\n\n  # 2. Búferes RAII disjuntos por allocator (`libc` vs DME)\n  match CAllocBuf.alloc(64_u64)\n    when Some(cbuf)\n      assert !ffi.dme_owns_ptr?(cbuf.as_ptr)\n      assert cbuf.realloc!(128_u64)\n      trusted(reason: \"write within 128-byte CAllocBuf\") do\n        ffi.write_u64!(cbuf.as_ptr, 0_u64, 0x1234_5678_u64)\n        assert ffi.read_u64(cbuf.as_ptr, 0_u64) == 0x1234_5678_u64\n      end\n    when None then return 1\n  end\n\n  match DmeRawBuf.alloc(32_u64)\n    when Some(dbuf)\n      assert ffi.dme_owns_ptr?(dbuf.as_ptr)\n      assert dbuf.usable_size >= 32_u64\n    when None then return 1\n  end\n\n  # 3. CString validado sin NUL interno y OutSlot / ForeignHandle (sin pánicos)\n  assert CString.try_new(\"bad\\0str\").err?\n  cs = CString.try_new(\"Demantoid\") or return 1\n  assert ffi.c_strlen(cs.as_str) == 9_u64\n\n  slot = OutSlot.empty\n  assert slot.null?\n\n  match CAllocBuf.alloc(16_u64)\n    when Some(tmp)\n      raw = trusted(reason: \"hand off CAllocBuf pointer to ForeignHandle\") { tmp.into_raw! }\n      fh_opt = trusted(reason: \"wrap non-null raw handle\") { ForeignHandle.from_raw(raw, noop_dtor) }\n      match fh_opt\n        when Some(fh)\n          assert fh.valid?\n          # Transferencia condicional (p. ej. SSL_CTX_add_extra_chain_cert): desarma Drop al triunfar\n          assert fh.transfer_if!(true)\n          trusted(reason: \"release manually after transfer_if! disarmed Drop\") { ffi.free(raw) }\n        when None\n          trusted(reason: \"release raw pointer if handle creation failed\") { ffi.free(raw) }\n          return 1\n      end\n    when None then return 1\n  end\n  0\nend",
            caption: "Verificado con `dm check` (sin pánicos). `CAllocBuf`, `DmeRawBuf`, `CString`, `OutSlot` y `ForeignHandle` se liberan automáticamente en cada salida sin `free` manual."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Nunca llames a `.as_cstr` sobre un `StrView` prestado",
            text: "Un `StrView` puede ser una sub-vista que termina a mitad de un buffer sin byte `\\0`. `dm check` rechaza `view.as_cstr` en tiempo de compilación: materializa siempre una cadena propia con `view.to_string.as_cstr` o `CString.try_new(view)` (ver [Strings y Vistas](#guide/strings-and-views)). Usa `cs.as_str` (`StrView`) para wrappers seguros de `std.os.ffi` como `ffi.c_strlen(cs.as_str)` y `cs.as_cstr` / `owned.as_cstr` (`CStr` terminado en NUL) al pasar directamente a símbolos crudos de `extern_spec`."
          },
          {
            type: "callout",
            kind: "info",
            title: "Fugas con `returns_owned` crudo y seguridad de `CAllocBuf.realloc!` ante fallos",
            text: "Un `RawPtr` devuelto por `returns_owned` **no se libera solo** al salir del ámbito: emparéjalo al instante con `defer { ... }` o transfiérelo a `CAllocBuf.from_raw` / `ForeignHandle.from_raw` (`impl Drop`). Además, a diferencia del clásico bug en C `p = realloc(p, n)` que pierde `p` si falla la reserva, si `CAllocBuf.realloc!` devuelve `false` conserva intacto el búfer original válido sin fugas de memoria."
          }
        ]
      },
      {
        id: "callbacks-dme-hooks-and-sandbox",
        title: "Callbacks `#[extern_c(no_unwind)]`, Hooks DME, Trampas de Runtime y `sandbox: :process`",
        blocks: [
          {
            type: "concept",
            why: "Las bibliotecas C reales invocan callbacks de vuelta a Demantoid (`qsort`, OpenSSL, Expat), aceptan hooks de allocator personalizados (`zlib`, `expat`, `sqlite3`) y, cuando procesan datos no confiables, pueden sufrir crashes (`SIGSEGV`) o bucles infinitos que no deben derribar el proceso host.",
            when: "Anota todo callback C → Demantoid con `#[extern_c(no_unwind)]`; inyecta `dm_rt_dme_malloc`/`zalloc`/`free` dentro de `DmeScopedCTracker` para verificar cero fugas en librerías C; activa `DM_ALLOC_DEBUG=1` en pruebas; y usa `extern_spec(..., sandbox: :process)` o `ffi.run_process_sandbox` para código C no confiable.",
            how: "El registro radix O(1) de DME (`dme_owns_ptr?`) atrapa inmediatamente cualquier `libc::free(dme_ptr)` con `[DME FFI TRAP]`, y `DM_ALLOC_DEBUG=1` activa detección de double-free, poisoning (`0xCD`/`0xDD`) y quarantine por hilo. `run_process_sandbox` aísla el worker C en un subproceso (`fork` + `pipe` + `RLIMIT_AS`/`RLIMIT_CPU` + `poll`/`SIGKILL`) y devuelve los bytes en `TaintedBytes` (copy-on-verify)."
          },
          {
            type: "code",
            lang: "dm",
            title: "Callback `#[extern_c(no_unwind)]`, `DmeScopedCTracker` y aislamiento con `run_process_sandbox`",
            doctest: true,
            code: "module CallbacksTrackerSandboxDemo\n\nimport std.os.ffi\n\n#[extern_c(no_unwind)]\ndef compare_i32(a: RawPtr, b: RawPtr) -> Int32\n  va = trusted(reason: \"qsort passes valid aligned Int32 pointers\") do\n    ffi.read_u32(a, 0_u64).to_i32\n  end\n  vb = trusted(reason: \"qsort passes valid aligned Int32 pointers\") do\n    ffi.read_u32(b, 0_u64).to_i32\n  end\n  if va < vb then -1_i32 elsif va > vb then 1_i32 else 0_i32 end\nend\n\ndef run_untrusted_parser(worker_fn: RawPtr, payload: Bytes) -> Result[Array[UInt8], String]\n  res = trusted(reason: \"worker_fn follows DmSandboxWorkerFn C ABI and executes in isolated child process\") do\n    ffi.run_process_sandbox(worker_fn, payload, 65536_u64, 500_u32, 64_u32, 1_u32)\n  end\n  match res\n    when SandboxResult::Ok(tainted, rc) then\n      return Err(\"worker returned error #{rc}\") if rc != 0_i32\n      tainted.verify_non_empty(65536)\n    when SandboxResult::Crashed    then Err(\"el worker C falló (SIGSEGV/SIGABRT); proceso padre intacto\")\n    when SandboxResult::Timeout    then Err(\"el worker C excedió el límite de tiempo y fue terminado\")\n    when SandboxResult::SpawnError then Err(\"no se pudo crear el subproceso sandbox\")\n  end\nend\n\ndef main -> Int64\n  tracker = DmeScopedCTracker.begin\n  match DmeRawBuf.alloc(256_u64)\n    when Some(buf)\n      assert tracker.live_count >= 1\n      buf.free!\n    when None then return 1\n  end\n  assert tracker.finish! == 0\n  0\nend",
            caption: "Verificado con `dm check` (sin pánicos). `DmeScopedCTracker` contabiliza asignaciones DME reales (incluyendo hooks `dm_rt_dme_zalloc`/`malloc`/`free` usados por `zlib` o `expat`), y `run_process_sandbox` aísla fallos de memoria o timeouts de C sin comprometer el proceso padre."
          },
          {
            type: "table",
            caption: "Guardias de seguridad de memoria en runtime entre DME y C",
            headers: ["Mecanismo", "Activación", "Qué detecta"],
            rows: [
              ["`[DME FFI TRAP]` (`dme_owns_ptr`)", "Siempre activo (incluido `--release`)", "Llamar a `libc::free` / `ffi.free` sobre un puntero de DME (incluidos punteros interiores en `HugeSegment`) aborta de forma determinista antes de corromper `libc`."],
              ["`DM_ALLOC_DEBUG=1` (`DmeProfile::Debug`)", "Opcional vía variable de entorno o perfil", "`[DME DEBUG TRAP] double-free` determinista, poisoning `0xCD`/`0xDD` y cuarentena FIFO por hilo que detecta write-after-free desde C."],
              ["`DmeScopedCTracker` + hooks `dm_rt_dme_*`", "Por ámbito en `std.os.ffi`", "Dirige librerías C con hooks de allocator (`zlib`, `libexpat`, `sqlite3`) hacia DME y verifica exactamente `0` bloques / `0` bytes vivos al cerrar."],
              ["`run_process_sandbox` (`sandbox: :process`)", "Por llamada para C no confiable", "Aislamiento de proceso del SO (`fork` + `RLIMIT_AS`/`RLIMIT_CPU` + timeout `poll` + `SIGKILL`) con `TaintedBytes` (copy-on-verify)."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Semántica de `#[extern_c(no_unwind)]`, `DmeScopedCTracker.finish!` y parámetros de `run_process_sandbox`",
            text: "`#[extern_c(no_unwind)]` garantiza que cualquier trampa fatal dentro de un callback aborte de forma determinista en lugar de desenrollar la pila a través de marcos C (evitando UB). `DmeScopedCTracker.finish!` devuelve el número exacto de bloques DME fugados (`0` si está limpio), listo para aserciones en tests/CI. En `ffi.run_process_sandbox(worker_fn, payload, max_out_bytes, timeout_ms, mem_limit_mb, cpu_limit_secs)`, los 4 argumentos numéricos fijan: tamaño máximo de salida en bytes, timeout en milisegundos, límite de RAM en MB (`RLIMIT_AS`) y límite de CPU en segundos (`RLIMIT_CPU`); los datos devueltos llegan envueltos en `TaintedBytes` (bytes externos no confiables que debes validar con `verify_non_empty`/`verify_max_len` antes de usar)."
          }
        ]
      },
      {
        id: "linking-c-and-dm-audit",
        title: "Enlazado de Código C (`--c-src`, `-L`, `-l`) y Auditoría TCB (`dm audit --strict-ffi`)",
        blocks: [
          {
            type: "concept",
            why: "Los equipos críticos en seguridad necesitan compilar fuentes C junto con módulos Demantoid y verificar en CI que la superficie TCB esté controlada, sin fugas de `RawPtr` en APIs públicas y sellada frente a cambios no revisados.",
            when: "Pasa `--c-src <archivo.c>` para compilar y enlazar C11 directamente con `dm build`/`dm run`, `-L <dir>` y `-l <lib>` para bibliotecas precompiladas, y ejecuta `dm audit --strict-ffi [--json]` junto con `dm verify --check-lock specs.lock` en CI.",
            how: "`dm audit --strict-ffi` desglosa los bloques `extern_spec` (`in_process` vs `sandboxed`, con su `allocator`), las funciones `trusted def` y los bloques `trusted(...)`, falla si algún `pub def` no-`trusted` expone `RawPtr` en su firma pública, y `specs.lock` incluye un hash SHA-256 determinista sobre todos los contratos y metadatos FFI."
          },
          {
            type: "code",
            lang: "bash",
            title: "Enlazado C11, modo debug DME y auditoría estricta en CI",
            code: "# Compilar y ejecutar Demantoid junto con código C11\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n\n# Ejecutar con trampas de debug DME (double-free + poisoning + quarantine)\nDM_ALLOC_DEBUG=1 dm run src/main.dm\n\n# Enlazar contra una biblioteca precompilada en /opt/vendor/lib\ndm build -O2 -L /opt/vendor/lib -l mycodec src/main.dm -o bin/app\n\n# Auditoría estricta FFI (falla si algún `pub def` no-`trusted` expone `RawPtr`)\ndm audit --strict-ffi std/os/ffi.dm\n\n# Reporte JSON para CI + verificación del sello `specs.lock`\ndm audit --strict-ffi --json src/main.dm > artifacts/tcb.json\ndm verify src/main.dm --check-lock specs/specs.lock"
          },
          {
            type: "code",
            lang: "text",
            title: "Salida de ejemplo de `dm audit --strict-ffi std/os/ffi.dm`",
            code: "TCB Audit Report for std/os/ffi.dm (module=StdOsFfi)\n  verified functions: 2\n  total functions:    2\n  specs.lock hash:    dbaf50a5f8e370fd7d6b67114e200daff38c4747264cf8f7d8ead64ba8b4ee62\n  trusted/extern TCB: 80 entries\n  FFI breakdown:      in_process=34 sandboxed=0 trusted_fn=36 trusted_block=10\n    - [extern_spec] libc::ffi_c_abs: external C/FFI contract from `libc` (alias `abs`), allocator: :libc, safe\n    - [extern_spec] libc::ffi_c_strlen: external C/FFI contract from `libc` (alias `strlen`), allocator: :libc\n    - [extern_spec] dm_rt::ffi_rt_dme_free: external C/FFI contract from `dm_rt` (alias `dm_rt_dme_free`), allocator: :dme\n    - [trusted_block] CAllocBuf.free!: CAllocBuf::free! releases owned libc pointer exactly once"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `CAllocBuf` y `DmeRawBuf` son tipos disjuntos en `std.os.ffi`, y qué ocurre si se pasa un puntero DME a `ffi.free` en runtime?",
        options: [
          "Son alias del mismo tipo `RawPtr` sin comprobaciones en runtime",
          "`CAllocBuf` es dueño de memoria `libc` y `DmeRawBuf` de memoria DME, impidiendo mezclas en compilación; en runtime `dm_rt_ffi_free` ejecuta `dme_owns_ptr` en O(1) y aborta con `[DME FFI TRAP]`",
          "`DmeRawBuf` solo funciona en módulos `no_alloc`",
          "`CAllocBuf` es recolectado automáticamente por un GC"
        ],
        answerIndex: 1,
        explanation: "La separación a nivel de tipos impide liberaciones entre allocators al compilar, y la guardia O(1) `dme_owns_ptr` siempre activa en `dm_rt_ffi_free` atrapa cualquier puntero DME pasado a `libc::free` antes de corromper el heap."
      },
      {
        question: "¿Cuándo puede llamarse una función de `extern_spec` sin abrir un bloque `trusted(reason: \"...\")`?",
        options: [
          "Siempre que reciba menos de tres argumentos",
          "Únicamente cuando se declara `safe def` (verificada sin `RawPtr`/`CStr` en su firma) o pertenece a un `extern_spec(..., sandbox: :process | :wasm)` aislado",
          "Nunca — incluso funciones C puras de enteros exigen `trusted`",
          "Siempre que esté presente `import std.os.ffi`"
        ],
        answerIndex: 1,
        explanation: "`dm check` exige `trusted` en toda llamada `extern_spec` en proceso salvo en funciones `safe def` sin punteros y declaraciones `extern_spec` en sandbox."
      },
      {
        question: "¿Cómo previene los errores double-free la anotación `consumes` en un parámetro de `extern_spec`?",
        options: [
          "Copia el búfer apuntado antes de llamar a C",
          "Aplica semántica de movimiento al argumento (incluso para `RawPtr`), de modo que cualquier uso posterior o segunda liberación es rechazada por `dm check` como use-after-move",
          "Envuelve la llamada en un mutex",
          "Pone a cero todo el heap tras la llamada"
        ],
        answerIndex: 1,
        explanation: "Marcar un parámetro con `consumes` transfiere la propiedad a C y marca el enlace como movido en `demantoid-typeck`, convirtiendo el double-free en error de compilación."
      },
      {
        question: "¿Qué verifica `dm audit --strict-ffi` además de listar entradas TCB y calcular `specs.lock`?",
        options: [
          "Ejecuta todos los tests unitarios de C con `gcc`",
          "Clasifica entradas FFI `in_process` vs `sandboxed` con sus allocators y falla con código de salida distinto de cero si alguna función pública no-`trusted` expone `RawPtr` en su firma",
          "Elimina símbolos de depuración del binario compilado",
          "Desactiva `#[extern_c(no_unwind)]`"
        ],
        answerIndex: 1,
        explanation: "`dm audit --strict-ffi` garantiza que ningún puntero crudo se filtre por APIs públicas seguras sin estar marcado como `pub trusted def` o envuelto en un struct RAII propietario."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.5: LIBRERÍAS DINÁMICAS NATIVAS DE DEMANTOID (DLLD)
  // ===========================================================================
  {
    slug: "dlld-dynamic-libraries",
    part: "bloque-4",
    number: "4.5",
    title: "Librerías Dinámicas Nativas de Demantoid (DLLD)",
    shortTitle: "Librerías Dinámicas (DLLD)",
    level: "Avanzado",
    readMinutes: 18,
    cardSummary:
      "Distribuye librerías `.so`, `.dylib` y `.dll` de código cerrado preservando propiedad MVS (`take`/`mut`/`borrow`), `linear view struct`, `no_alloc`, contratos `verified`, capacidades y `specs_hash` mediante `DMMETA v1`, encabezados `.dmh`, `dm inspect` y `std.os.dynlib`.",
    summary:
      "Las librerías compartidas C tradicionales aplanan el sistema de tipos a símbolos sin semántica. Las Librerías Dinámicas Nativas de Demantoid (DLLD) incrustan una sección binaria `DMMETA v1` en librerías nativas del SO (ELF, Mach-O, PE), generan encabezados `.dmh` sin cuerpo para compilar y verificar formalmente sin distribuir código fuente, y proveen `dm inspect` junto a `std.os.dynlib` para carga dinámica con políticas estrictas.",
    badges: ["DLLD", "DMMETA v1", "Headers .dmh", "dm inspect", "std.os.dynlib", "Linux/macOS/Windows"],
    sections: [
      {
        id: "dlld-what-and-why",
        title: "¿Por qué DLLD? Preservar la semántica de Demantoid en binarios dinámicos",
        blocks: [
          {
            type: "concept",
            why: "Una librería compartida C normal (`--shared` con `#[export]`) sirve para ser llamada desde C, Python o Rust, pero pierde todo lo que hace seguro a Demantoid: modos de propiedad MVS (`borrow`, `mut`, `take`), linealidad de `linear view struct`, garantía `no_alloc`, contratos formales `requires`/`ensures`, bitmask de capacidades y hashes `specs.lock`.",
            when: "Usa DLLD (`dm build --shared --dm-abi`) cuando necesites distribuir librerías Demantoid de código cerrado, cargar plugins nativos en caliente bajo políticas de seguridad, o permitir que los consumidores ejecuten `dm verify` y chequeos MVS/lineales contra un binario sin entregar el archivo `.dm` original.",
            how: "Al compilar con `--dm-abi` (o `#[export_dm]`), LLVM incrusta un bloque binario `DMMETA v1` en una sección nativa del SO (`.demantoid.meta` en Linux/ELF, `__DATA,__dm_meta` en macOS/Mach-O, `.dmmeta` en Windows/PE), lo protege con `@llvm.used`, exporta el punto de entrada C-ABI portable `ptr @__dm_abi_descriptor(ptr %out_len)`, aísla los símbolos internos y genera un encabezado `.dmh` sellado con `abi_hash`, `specs_hash` y `binary_sha256`."
          },
          {
            type: "table",
            caption: "Librería compartida C (`--shared`) vs. Librería Dinámica Demantoid (`--shared --dm-abi`)",
            headers: ["Capacidad", "C plana (`--shared`)", "DLLD (`--shared --dm-abi`)"],
            rows: [
              ["Invocable desde C / Python / Rust", "Sí (`#[export(\"nombre\")]`)", "Sí (C-ABI canónico `__dm_abi_*` o `#[export_dm(\"nombre\")]`)"],
              ["Modos MVS (`borrow`/`mut`/`take`/`view`)", "Se pierden en el binario", "Incrustados en `DMMETA v1` + aplicados vía `.dmh` y `std.os.dynlib`"],
              ["Linealidad (`linear view struct`)", "Imposible de validar", "Exigida en compilación vía `.dmh` + introspeccionable en runtime"],
              ["`requires` / `ensures` y `dm verify`", "Requiere código fuente", "Verificado contra `.dmh` sin cuerpo ni fuente `.dm`"],
              ["Política `no_alloc` y capacidades", "No se registra", "Auditada estáticamente (`dm inspect`) y al cargar (`DynLibPolicy`)"],
              ["Detección de manipulación", "Ninguna", "`abi_hash` autoverificado + `specs_hash` + `binary_sha256`"]
            ]
          }
        ]
      },
      {
        id: "dlld-basic-example",
        title: "Nivel 1 (Básico): Compilar e inspeccionar tu primera DLLD",
        blocks: [
          {
            type: "p",
            text: "Empecemos con una librería `no_alloc` sencilla de precios. Al compilar con `--shared --dm-abi`, toda función `pub` concreta del módulo raíz se exporta automáticamente con un símbolo C-ABI estable (o podés elegir un nombre explícito con `#[export_dm(\"nombre\")]`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pricing.dm — Librería DLLD `no_alloc` verificada",
            doctest: true,
            code: "module Pricing\nno_alloc\n\npub verified total def apply_discount(cents: UInt64, pct: UInt64) -> res: UInt64\n  requires cents <= 1_000_000_000 && pct <= 100\n  ensures res <= cents\n  cents - (cents * pct) / 100\nend\n\n#[export_dm(\"pricing_tax_bps\")]\npub verified total def add_tax_bps(cents: UInt64, bps: UInt64) -> res: UInt64\n  requires cents <= 1_000_000_000 && bps <= 5_000\n  ensures res >= cents\n  cents + (cents * bps) / 10_000\nend",
            caption: "Ambas funciones se demuestran matemáticamente al compilar (`--verified`) y sus contratos quedan registrados en `DMMETA v1`."
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilar a `.so` + `.dmh` y auditar estáticamente con `dm inspect`",
            code: "# 1. Compilar la DLLD verificada + encabezado de interfaz .dmh\ndm build --shared --dm-abi --verified \\\n  --emit-dmh pricing.dmh -o libpricing.so pricing.dm\n\n# 2. Inspeccionar el binario estáticamente (sin ejecutar código) y validar el .dmh\ndm inspect libpricing.so --check-header pricing.dmh\n\n# 3. Salida JSON para pipelines de CI\ndm inspect libpricing.so --json",
            caption: "`dm inspect` lee el binario de forma estática sin llamar a `dlopen` ni ejecutar constructores de la librería, por lo que es seguro incluso sobre binarios no confiables o compilados de forma cruzada."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Emisión automática de `.dmh`",
            text: "Si pasás `--dm-abi` sin `--emit-dmh`, `dm build` genera automáticamente `<directorio_salida>/<nombre>.dmh` junto al `.so`, `.dylib` o `.dll`."
          }
        ]
      },
      {
        id: "dlld-closed-source-dmh",
        title: "Nivel 2 (Intermedio): Consumo de código cerrado mediante encabezados `.dmh`",
        blocks: [
          {
            type: "p",
            text: "Veamos ahora un ejemplo que aprovecha garantías **imposibles de expresar en headers de C o C++**: un módulo `no_alloc` que exporta un `linear view struct` (`VaultToken`) que el consumidor *debe* consumir obligatoriamente mediante `take`, combinado con contratos formales `requires`/`ensures`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "vault.dm — Librería de código cerrado con `linear view struct`, `take` y `verified total`",
            doctest: true,
            code: "module Vault\nno_alloc\n\n#[repr(C)]\npub linear view struct VaultToken\n  amount: UInt64\n  nonce: UInt64\nend\n\npub verified total def mint_token(amount: UInt64, nonce: UInt64) -> res: VaultToken\n  requires amount > 0 && amount <= 1_000_000\n  ensures res.amount == amount\n  VaultToken.new(amount: amount, nonce: nonce)\nend\n\npub verified total def redeem_token(take tok: VaultToken) -> res: UInt64\n  ensures res == tok.amount\n  { amount, nonce } = tok\n  amount\nend\n\npub verified total def safe_add_fee(base: UInt64, bps: UInt64) -> res: UInt64\n  requires base <= 1_000_000_000 && bps <= 10_000\n  ensures res >= base\n  base + (base * bps) / 10_000\nend",
            caption: "Compilado con `dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.so vault.dm`."
          },
          {
            type: "code",
            lang: "dm",
            title: "`vault.dmh` generado (se distribuye junto a `libvault.so`, sin código fuente `.dm`)",
            code: "#!dmh abi=1 lib=libvault.so no_alloc=true verified_all=true target=x86_64-unknown-linux-gnu\n#!dmh abi_hash=<64-hex> specs_hash=<64-hex> binary_sha256=<64-hex>\nmodule Vault\nno_alloc\n\n#[repr(C)]\npub linear view struct VaultToken\n  amount: UInt64\n  nonce: UInt64\nend\n\n#[dm_sym(\"__dm_abi_Vault__mint_token\")]\npub verified total def mint_token(amount: UInt64, nonce: UInt64) -> res: VaultToken\n  requires ((amount > 0) && (amount <= 1_000_000))\n  ensures (res.amount == amount)\nend\n\n#[dm_sym(\"__dm_abi_Vault__redeem_token\")]\npub verified total def redeem_token(take tok: VaultToken) -> res: UInt64\n  ensures (res == tok.amount)\nend\n\n#[dm_sym(\"__dm_abi_Vault__safe_add_fee\")]\npub verified total def safe_add_fee(base: UInt64, bps: UInt64) -> res: UInt64\n  requires ((base <= 1_000_000_000) && (bps <= 10_000))\n  ensures (res >= base)\nend",
            caption: "Las declaraciones `#[dm_sym(\"...\")]` no tienen cuerpo: solo exponen tipos, modos MVS, linealidad y contratos formales."
          },
          {
            type: "p",
            text: "Borrá `vault.dm` por completo y entregá únicamente `libvault.so` + `vault.dmh`. Cuando un cliente escribe `import vault`, `demantoid-typeck` resuelve automáticamente `vault.dmh`, `demantoid-verify` demuestra las postcondiciones del cliente usando los contratos del `.dmh`, y `dm build` / `dm run` enlazan `libvault.so` automáticamente con `-Wl,-rpath`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "client.dm — Verificado y compilado usando SOLO `vault.dmh` + `libvault.so`",
            code: "module Client\nimport vault\n\npub verified total def verified_fee(amount: UInt64) -> res: UInt64\n  requires amount >= 100 && amount <= 10_000\n  ensures res >= amount\n  vault.safe_add_fee(amount, 250)\nend\n\ndef main\n  tok = vault.mint_token(1000, 42)\n  raw = vault.redeem_token(take tok) # Obligado a consumir el VaultToken lineal\n  total = verified_fee(raw)\n  puts(\"total=#{total}\")             # Imprime: total=1025\nend",
            caption: "Si `client.dm` llama `vault.mint_token(0, 1)`, `dm verify` lo rechaza (`V0005`). Si olvida consumir `tok`, `dm check` lo rechaza (`M0042`) — todo sin tener el código fuente de la librería."
          }
        ]
      },
      {
        id: "dlld-runtime-dynlib",
        title: "Nivel 3 (Avanzado): Carga dinámica de plugins con políticas (`std.os.dynlib`)",
        blocks: [
          {
            type: "p",
            text: "Cuando el `.so`/`.dylib`/`.dll` a cargar se decide recién en tiempo de ejecución (plugins DSP, reglas de riesgo, extensiones por cliente), usá `std.os.dynlib`. A diferencia de un `dlopen` crudo, `DynLib.open` **rechaza** cualquier librería sin `__dm_abi_descriptor` o sin un `DMMETA v1` válido, y `DynLib.open_with_policy` verifica `no_alloc`, `--verified`, límites de capacidades y el `specs_hash`/`abi_hash` exacto antes de devolver el handle:"
          },
          {
            type: "code",
            lang: "dm",
            title: "plugin_host.dm — Carga con política estricta, introspección MVS y `Ffi.call`",
            code: "module PluginHost\nimport std.os.dynlib\nimport std.os.ffi\n\ndef run_verified_plugin(lib_path: StrView, pinned_specs_hash: StrView)\n  # 1. Exigir: no_alloc + --verified + 0 capacidades (CAP_NONE) + specs_hash exacto\n  policy = dynlib.DynLibPolicy.strict_pure(pinned_specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(lib_path, policy)\n  when Ok(l)\n    l\n  when Err(msg)\n    puts(\"Plugin rechazado por política: #{msg}\")\n    return\n  end\n\n  puts(\"Cargado #{lib.module_name} (no_alloc=#{lib.no_alloc?}, caps=#{lib.capabilities})\")\n\n  # 2. Introspeccionar propiedad MVS y linealidad desde DMMETA v1 embebido\n  ridx = lib.find_symbol(\"redeem_token\") ?? -1\n  if ridx >= 0\n    mode = lib.symbol_param_mode(ridx.to_size, 0_u64)\n    is_lin = lib.symbol_param_linear?(ridx.to_size, 0_u64)\n    is_take = match mode\n    when dynlib.ParamMode::Take\n      true\n    when _\n      false\n    end\n    puts(\"redeem_token param[0]: take=#{is_take}, linear=#{is_lin}\")\n  end\n\n  # 3. Resolver el puntero del símbolo verificado e invocar con Ffi.call\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n  when Ok(p)\n    p\n  when Err(e)\n    puts(\"Error de símbolo: #{e}\")\n    return\n  end\n  total = trusted(reason: \"símbolo safe_add_fee validado por DMMETA con UInt64 en rango\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\n  puts(\"Resultado dinámico: #{total}\") # 1025\n  # `lib` se cierra automáticamente vía `impl Drop` al salir del ámbito\nend",
            caption: "`DynLib` envuelve `dlopen`/`LoadLibraryA` con `impl Drop` RAII y rechaza `.so` C sin `DMMETA v1`, `specs_hash` adulterados o plugins con capacidades prohibidas."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Políticas de capacidades personalizadas",
            text: "Usá `DynLibPolicy.new(require_no_alloc: false, require_verified: true, allowed_caps: dynlib.CAP_FS | dynlib.CAP_NET, expected_specs_hash: \"\", expected_abi_hash: \"\")` cuando un plugin necesite legítimamente acceso a disco o red."
          }
        ]
      },
      {
        id: "dlld-binary-format-and-cross-os",
        title: "Formato Binario (`DMMETA v1`) y Portabilidad (Linux, macOS y Windows)",
        blocks: [
          {
            type: "p",
            text: "DLLD funciona de manera idéntica en Linux (ELF), macOS (Mach-O) y Windows (PE/COFF). El punto de entrada usa `ptr @__dm_abi_descriptor(ptr %out_len)` en lugar de devolver un struct de 16 bytes por valor, evitando diferencias de convención `sret` entre System V AMD64 y Windows x64:"
          },
          {
            type: "table",
            caption: "Secciones LLVM, visibilidad de símbolos y cargadores del SO por plataforma",
            headers: ["Plataforma", "Formato", "Sección LLVM", "Exportación de símbolos", "Cargador en runtime"],
            rows: [
              ["Linux / FreeBSD", "ELF (`.so`)", "`.demantoid.meta`", "`--version-script` + `-Wl,--exclude-libs,ALL`", "`dlopen` / `dlsym` / `dlclose`"],
              ["macOS", "Mach-O (`.dylib`)", "`__DATA,__dm_meta`", "`-exported_symbols_list`", "`dlopen` / `dlsym` / `dlclose`"],
              ["Windows", "PE/COFF (`.dll`)", "`.dmmeta`", "`dllexport` en descriptor y funciones exportadas", "`LoadLibraryA` / `GetProcAddress` / `FreeLibrary`"]
            ]
          },
          {
            type: "tabs",
            title: "Comandos de compilación e inspección por sistema operativo",
            tabs: [
              {
                label: "Linux (.so)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.so vault.dm\ndm inspect libvault.so --check-header vault.dmh\nreadelf -S libvault.so | grep demantoid.meta"
              },
              {
                label: "macOS (.dylib)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.dylib vault.dm\ndm inspect libvault.dylib --check-header vault.dmh\notool -l libvault.dylib | grep __dm_meta"
              },
              {
                label: "Windows (.dll)",
                lang: "bash",
                code: "dm build --shared --dm-abi --verified --target x86_64 --os windows --emit-dmh vault.dmh -o vault.dll vault.dm\ndm inspect vault.dll --check-header vault.dmh"
              }
            ]
          }
        ]
      },
      {
        id: "dlld-security-and-ci",
        title: "Integridad de cadena de suministro, CI y buenas prácticas",
        blocks: [
          {
            type: "p",
            text: "Tratá cada par `.dmh` + `.so`/`.dylib`/`.dll` como artefactos acoplados criptográficamente en tus pipelines de CI:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Flujo recomendado de publicación y verificación en CI",
            code: "# CI del publicador: verificar contratos, auditar TCB, compilar DLLD y validar header\ndm verify --audit-specs src/vault.dm\ndm audit --strict-ffi --check-caps src/vault.dm\ndm build --shared --dm-abi --verified -O3 --emit-dmh dist/vault.dmh -o dist/libvault.so src/vault.dm\ndm inspect dist/libvault.so --check-header dist/vault.dmh\n\n# CI del consumidor: rechazar binarios adulterados antes de compilar\ndm inspect vendor/libvault.so --check-header vendor/vault.dmh\ndm verify src/app.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Cuándo usar `#[export]` vs. `#[export_dm]`?",
            text: "Usá `#[export(\"nombre_c\")]` para exponer una API C pura a Python, Go, Node.js o C/C++. Usá `--dm-abi` / `#[export_dm]` cuando los consumidores o hosts en Demantoid necesiten preservar MVS, `linear view struct`, `no_alloc`, capacidades y contratos verificados."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `@__dm_abi_descriptor` recibe `ptr %out_len` y retorna `ptr` en vez de devolver un struct `{ ptr, i64 }` por valor?",
        options: [
          "LLVM 23 no soporta structs como retorno",
          "Porque Windows x64 devuelve structs >8 bytes vía `sret` oculto en `RCX` mientras System V AMD64 usa `RAX:RDX`; pasar `ptr %out_len` garantiza una ABI 100% idéntica en Linux, macOS y Windows",
          "Para forzar la reserva del bloque en el heap",
          "Porque `dlsym` no admite funciones con parámetros"
        ],
        answerIndex: 1,
        explanation: "La firma `ptr @__dm_abi_descriptor(ptr %out_len)` asegura una convención C idéntica en System V AMD64, ARM64 AAPCS y Windows x64 sin desajustes de `sret`."
      },
      {
        question: "¿Cómo audita `dm inspect libvault.so --check-header vault.dmh` una librería no confiable de forma segura?",
        options: [
          "Ejecuta `dlopen` y llama a todas las funciones exportadas",
          "Escanea el archivo binario de forma estática buscando `DMMETA v1`, valida el autohash (`abi_hash`) y coteja `abi_hash`, `specs_hash`, `no_alloc`, `target` y `binary_sha256` contra `vault.dmh` sin ejecutar código",
          "Descompila el binario nuevamente a `.dm`",
          "Solo revisa la extensión del archivo"
        ],
        answerIndex: 1,
        explanation: "`dm inspect` realiza una inspección binaria puramente estática: nunca ejecuta constructores de la librería ni `DllMain`."
      },
      {
        question: "¿Qué ocurre si un host Demantoid invoca `DynLib.open_with_policy` sobre un `.so` C normal (sin `--dm-abi`) o una DLLD cuyo `specs_hash` no coincide?",
        options: [
          "Cae silenciosamente en modo C sin verificar",
          "Provoca un panic y aborta el proceso",
          "Cierra el handle del SO inmediatamente y devuelve `Err(...)` explicando la falta de `__dm_abi_descriptor` o la violación de `specs_hash`",
          "Recompila el `.so` desde cero"
        ],
        answerIndex: 2,
        explanation: "`std.os.dynlib` falla de forma segura (fail-closed): ante ausencia de `DMMETA v1` o violación de política, libera el handle y retorna `Err(String)`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 4.6: COMPILACIÓN CRUZADA (6 ARQUITECTURAS, WASM/WASI Y BARE-METAL)
  // ===========================================================================
  {
    slug: "cross-compilation",
    part: "bloque-4",
    number: "4.6",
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
          },
          {
            type: "p",
            text: "Ten presente qué módulos de la biblioteca estándar están disponibles en entornos restringidos: en bare-metal `--os none` solo operan `no_alloc` y `std.core.*` (no hay sistema de archivos `std.os.fs`, sockets `std.net.*` ni pthreads `task_scope`), mientras que `wasm32-wasi` soporta I/O, archivos y relojes WASI pero no `pthreads` nativos ni sockets POSIX crudos."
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
          },
          {
            type: "p",
            text: "`#[cfg(...)]` aplica a declaraciones de nivel superior (`def`, `struct`, `enum`, `const`, `impl`). Si dos definiciones con `#[cfg]` coinciden a la vez para un mismo objetivo, `dm check` informa error de definición duplicada; si ninguna coincide, cualquier llamador falla con símbolo no definido — por ello conviene incluir siempre una rama de respaldo `#[cfg(not(...))]`."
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
            title: "Comprobación cruzada y objetos `.o` en CI sin enlazador ni sysroot de destino",
            text: "En un runner x86_64 sin enlazadores ni sysroots ARM64 o RISC-V instalados, ejecutar `dm check --target <arch> --os <os>`, `dm verify --target <arch> --os <os>` o emitir archivos objeto/ensamblador (`-o dist/app.o`, `--emit-asm`, `--emit-llvm`) **no requiere ningún cross-linker ni sysroot**, y detecta incompatibilidades de `Size` (32 vs 64 bits), ramas `#[cfg]` rotas y regresiones `no_alloc` en milisegundos. Solo al enlazar un ejecutable final extranjero necesitas el enlazador/sysroot del destino (y sus bibliotecas C si usas OpenSSL o SQLite)."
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
