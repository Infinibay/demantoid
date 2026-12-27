// Demantoid Documentation — Bloque 0: Puerta de Entrada y Tour (Capítulos 0.1, 0.2, 0.3)
// Cargado antes de website/data/es/guide.js

window.DEMANTOID_BLOCK0_ES = [
  // ===========================================================================
  // CAPÍTULO 0.1: ¿POR QUÉ DEMANTOID? FILOSOFÍA Y VENTAJAS REALES
  // ===========================================================================
  {
    slug: "why-demantoid",
    part: "bloque-0",
    number: "0.1",
    title: "¿Por qué Demantoid? Filosofía y Ventajas Reales",
    shortTitle: "¿Por qué Demantoid?",
    level: "Básico",
    readMinutes: 10,
    cardSummary:
      "Rompiendo el trilema sistemas vs ergonomía vs verificación, los 5 pilares arquitectónicos, comparativa honesta con Rust/Go/Swift/Zig/C++ y un ledger verificado.",
    summary:
      "Por qué existe Demantoid, cómo se refuerzan sus cinco pilares ortogonales, una comparativa honesta frente a Rust, Go, Swift, Zig y C++, y una transferencia financiera demostrada matemáticamente sin dependencias SMT externas.",
    badges: ["Filosofía", "MVS", "Verificación Formal", "LLVM 23"],
    sections: [
      {
        id: "the-trilemma-and-five-pillars",
        title: "Rompiendo el Trilema: Los Cinco Pilares de Demantoid",
        blocks: [
          {
            type: "p",
            text: "Durante décadas, los ingenieros de sistemas y aplicaciones tuvieron que elegir a lo sumo dos de tres propiedades: **ergonomía expresiva** (Ruby, TypeScript, Go), **rendimiento nativo determinista y seguridad de memoria** (Rust, C++, Zig) o **corrección matemática** (SPARK, Dafny, Verus — casi siempre acoplada con solvers SMT externos pesados). **Demantoid** está diseñado desde cero para que estas tres propiedades se refuercen mutuamente en lugar de competir."
          },
          {
            type: "concept",
            why: "El aliasing mutable es simultáneamente el enemigo #1 de la seguridad de memoria, el principal freno a las optimizaciones de LLVM y la causa #1 de explosión combinatoria en verificación formal. Al eliminarlo por construcción mediante Mutable Value Semantics (MVS), los tres problemas se simplifican a la vez.",
            when: "Elige Demantoid cuando necesites velocidad nativa, latencia predecible (cero pausas de GC), legibilidad estilo Ruby/TypeScript, FFI en C auditable o invariantes demostrados matemáticamente en lógica crítica.",
            how: "Un único binario `dm` integra un verificador de tipos MVS estricto, un demostrador formal en Rust puro (`demantoid-verify`) y un backend LLVM 23 para 6 arquitecturas de CPU más cómputo GPU agnóstico de proveedor (PTX, AMDGCN, SPIR-V)."
          },
          {
            type: "table",
            caption: "Los cinco pilares arquitectónicos de Demantoid",
            headers: ["Pilar", "Qué ofrece en la práctica", "Profundizar en"],
            rows: [
              [
                "**1. Ergonomía Ruby + TypeScript**",
                "Bloques limpios `def ... end`, funciones cortas `=`, acceso `@campo`, interpolación `\"#{expr}\"`, predicados `?`, mutadores `!`, rangos estilo Ruby (`..` inclusivo / `...` exclusivo), actualización funcional `with`, destructuring `{ a, b } = s`, `|>`, bloques inline cero-GC (`do |x|`, `it`, `&:sym`) y narrowing automático de `Option[T]`.",
                "[Cap. 1.1](#guide/syntax-and-primitives), [Cap. 1.3](#guide/functions-and-ergonomics) y [Cap. 1.4](#guide/blocks-and-lambdas)"
              ],
              [
                "**2. Memoria MVS Determinista en 5 Capas (Cero GC, Cero `<'a>`)**",
                "Valores propios, `Box[T]`/`indirect` para árboles recursivos y `mut`/`take`/`uses(@campo)` exclusivos (Capa 1), vistas de 2ª clase en stack `StrView`/`Bytes`/`view struct`/`PoolCursor[T]` (Capa 2), arenas léxicas `region do |arena|` (Capa 3), `Pool[T]`/`Handle[T]?` generacionales sin ciclos (Capa 4), hilos estructurados `task_scope` (Capa 5), RAII LIFO (`Drop`/`defer`) y modo `no_alloc`.",
                "[Cap. 3.1](#guide/mvs-ownership-raii) – [Cap. 3.4](#guide/no-alloc-and-dme)"
              ],
              [
                "**3. Verificador Formal Nativo en Rust Puro (0 deps SMT)**",
                "Escribe `verified total def`, `requires`, `ensures`, `invariant`, `decreases`, `forall`, refinamientos `where`, `spec def` y bloques `proof`. Motor propio con LIA de precisión arbitraria + cortes de Gomory (GMI) + bitwise + arrays McCarthy ROW + contraejemplos que demuestra **350+ teoremas** en `std/` sin instalar Z3 y con `specs.lock` SHA-256.",
                "[Cap. 5.1](#guide/formal-verification-1) y [Cap. 5.2](#guide/formal-verification-2)"
              ],
              [
                "**4. Optimización LLVM 23 Guiada por Pruebas**",
                "Cada contrato demostrado (`requires`, `ensures`, `where`, `total`), la disjuntividad MVS y `no_alloc` bajan de forma 100% sana a `@llvm.assume`, `range(iN lo, hi)`, `noalias`, `willreturn`, `nofree`, `nsw`/`nuw`, SIMD nativo `Vec[T, N]` y `dispatch cpu` / `#[multiversion]` en x86, x86-64, ARM32, ARM64, RISC-V 64 y Wasm32.",
                "[Cap. 5.3](#guide/llvm-proof-optimization) y [Cap. 4.3](#guide/simd-and-cpu-dispatch)"
              ],
              [
                "**5. C FFI Auditable y GPU Agnóstica de Proveedor**",
                "`#[repr(C)]`, `extern_spec(\"lib\", link: \"...\")` con alias `as \"c_sym\"`, aislamiento obligatorio `trusted(reason: \"...\")`, auditoría `dm audit --json`, además de `verified gpu kernel def`, `GpuSlice[T]`, FP8/FP4 OCP y `dispatch gpu` por capacidades compilando a PTX, AMDGCN, SPIR-V y fallback en CPU.",
                "[Cap. 4.4](#guide/c-ffi-and-audit) y [Cap. 5.4](#guide/gpu-compute-and-ml)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Por qué el nombre «Demantoid»?",
            text: "El demantoide es la variedad verde esmeralda más rara y brillante del granate andradita, famosa por tener una dispersión óptica superior incluso a la del diamante. El lenguaje adopta esa metáfora: claridad cristalina al leer el código y rigor matemático inflexible bajo la superficie."
          }
        ]
      },
      {
        id: "honest-comparison",
        title: "Comparativa Honesta: Demantoid vs Rust, Go, Swift, Zig y C++",
        blocks: [
          {
            type: "p",
            text: "Ningún lenguaje gana en todas las dimensiones. Los ingenieros con experiencia evalúan compromisos reales, no eslóganes. Aquí se muestran las apuestas concretas de Demantoid frente a los lenguajes compilados establecidos:"
          },
          {
            type: "table",
            caption: "Compromisos arquitectónicos entre lenguajes compilados modernos",
            headers: ["Lenguaje", "Modelo de memoria", "Verificación formal", "Ergonomía y curva", "Compromiso honesto frente a Demantoid"],
            rows: [
              [
                "**Demantoid**",
                "MVS en 5 capas + RAII (`mut`/`take`, vistas de 2ª clase, `region`, `Pool[T]`). Cero GC, cero `<'a>`.",
                "**Integrada** en Rust puro (`dm verify`), 0 deps externas, LLVM 23 guiado por pruebas.",
                "Sintaxis Ruby + TypeScript; baja fricción en código diario de sistemas y apps.",
                "Ecosistema más joven y registro de terceros menor que Rust/Go/C++; se apoya en C FFI de primera clase (`extern_spec`) y sus 67 módulos en `std/`."
              ],
              [
                "**Rust**",
                "Propiedad afín + lifetimes explícitos (`<'a>`) + borrow checker.",
                "Herramientas externas (Kani, Verus, Prusti, Creusot) con toolchains separados.",
                "Alta expresividad, fricción inicial notable con lifetimes, structs auto-referenciales y `Pin`.",
                "Rust cuenta con un ecosistema masivo de crates y tooling async maduro; Demantoid cambia referencias almacenadas en structs por cero `<'a>`, `indirect`/`Box[T]` para árboles propios y `Pool[T]`/`Handle[T]?` para grafos."
              ],
              [
                "**Go**",
                "Garbage Collector concurrente por trazado + escape analysis.",
                "Ninguna integrada (tests en runtime y race detector).",
                "Incorporación y compilación muy rápidas; verbosidad repetitiva de `if err != nil`.",
                "Go brilla en servicios de red donde pausas sub-milisegundo de GC son aceptables; Demantoid elimina el GC por completo y añade `no_alloc`, ADTs, `try`, SIMD y pruebas formales."
              ],
              [
                "**Swift**",
                "Automatic Reference Counting (ARC) + tipos valor copy-on-write; tipos noncopyable recientes.",
                "Ninguna integrada.",
                "Ergonomía orientada a valores muy pulida, fuerte integración en plataformas Apple.",
                "El tráfico ARC y la gestión de ciclos `weak`/`unowned` añaden sobrecosto fuera del ecosistema Apple; Demantoid es nativo Linux/multi-target con MVS determinista y `no_alloc`."
              ],
              [
                "**Zig**",
                "Gestión manual pasando `Allocator` explícitamente; metaprogramación `comptime`.",
                "Chequeos en runtime en Debug/ReleaseSafe; sin demostrador estático de memoria ni contratos.",
                "Reemplazo minimalista de C; control transparente sobre cada byte.",
                "Zig ofrece libertad total con punteros manuales y cero flujo oculto; Demantoid garantiza seguridad de memoria en compilación, limpieza RAII y pruebas matemáticas."
              ],
              [
                "**C++**",
                "Manual / RAII + smart pointers; riesgos generalizados de Undefined Behavior.",
                "Analizadores estáticos externos; los contratos de C++26 se validan en runtime, no se demuestran.",
                "Décadas de sintaxis legada, complejidad de headers/builds y restricciones ABI.",
                "C++ domina bases de código legadas y SDKs de fabricantes; Demantoid interopera limpiamente con ABIs C vía `extern_spec` + `dm audit` evitando UB por defecto."
              ]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "El compromiso arquitectónico clave de MVS",
            text: "Demantoid prohíbe deliberadamente almacenar referencias prestadas (`StrView`, `Bytes`, `view struct`, `PoolCursor[T]`) dentro de `struct`s regulares almacenables en heap. Esa única regla elimina las anotaciones de lifetime `<'a>` de todo el lenguaje. Para árboles recursivos propios (ASTs, listas) usa `indirect` / `Box[T]` en Capa 1; y para grafos, objetivos compartidos o árboles con puntero al padre usa Capa 4 (`Pool[T]` + `Handle[T]?` + `pool.at(h)`), amigable con la caché y libre de ciclos — consulta el [Cap. 3.3](#guide/regions-and-pools)."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si paso un struct, String o Array grande a una función?",
            text: "MVS **no** realiza copias profundas silenciosas en cada llamada. Los parámetros inmutables por defecto se pasan como préstamos de solo lectura **zero-copy**; `String` usa **SSO (23 B) + COW ARC en O(1)** (`.clone` solo incrementa un contador atómico y copia únicamente al mutar si está compartido); y `take` transfiere la propiedad de un `Array[T]` o struct grande en **O(1)** moviendo su descriptor sin duplicar elementos ([Cap. 3.1](#guide/mvs-ownership-raii))."
          }
        ]
      },
      {
        id: "flagship-verified-example",
        title: "Ejemplo Insignia: Ledger Financiero Verificado (Cero Aliasing, Cero Deps SMT)",
        blocks: [
          {
            type: "p",
            text: "Para ver cómo MVS, la ergonomía Ruby/TS y la verificación nativa se refuerzan entre sí, observa este extracto autocontenido adaptado de `examples/02_verified_ledger.dm`. Fíjate en lo que **no hace falta**: ni lifetimes `<'a>`, ni una precondición `requires from != to`, ni instalar Z3."
          },
          {
            type: "callout",
            kind: "info",
            title: "Cómo leer contratos de un vistazo",
            text: "**`where`** refina un tipo con una regla que cumple todo valor de ese tipo (`UInt64 where self > 0`). **`requires`** declara lo que el llamador debe garantizar al entrar. **`ensures`** declara lo que la función demuestra matemáticamente al salir. **`old(expr)`** se refiere al valor de un parámetro mutable *antes* de ejecutarse la función. En el ejemplo verás también **`.to_int`** (entero matemático sin cota exclusivo de especificaciones — nunca desborda), **`.to_u64_exact`** (cast estrecho demostrado sin truncamiento) y **`or return`** (retorno temprano si un `Option`/`Result` es `None`/`Err`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "verified_ledger.dm — Tipos refinados, exclusividad MVS y pruebas nativas",
            doctest: true,
            verify: true,
            code: "module VerifiedLedger\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend",
            caption: "Verificado nativamente en milisegundos por `dm verify`: 6/6 teoremas demostrados (conservación de fondos, rollback ante error, ampliación exacta a 128 bits sin truncamiento y cero overflow)."
          },
          {
            type: "contract_guard",
            title: "¿Qué pasa si un error rompe el contrato? El compilador no deja pasar el código",
            subtitle: "Los contratos no son comentarios ni simples `assert` en producción: si introduces un bug que viole una garantía, `dm verify` / `dm build --verified` **rechaza la compilación** (`exit 1`, sin emitir binario) y sintetiza automáticamente un **contraejemplo exacto**. Haz clic en cada error realista para ver cómo responde el compilador:",
            cases: [
              {
                label: "1. Rollback roto",
                errorCode: "V0007",
                intro: "Un error clásico en producción: el desarrollador intercambia dos líneas en `transfer!` y descuenta `from.balance` **antes** de comprobar si `to.balance.checked_add(amount)` desborda. Si ocurre overflow, se devuelve `Err(BalanceOverflow)` con el dinero ya descontado.",
                codeTitle: "verified_ledger.dm — transfer! (líneas 33-37)",
                stage: "Bug en transfer!",
                bugLines: [2],
                code: "# Bug: debitar `from` ANTES de comprobar si `to` hace overflow\nfrom.balance -= amount\nnew_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\nto.balance = new_to\nOk(Unit)",
                command: "dm verify verified_ledger.dm",
                output: "error[V0007]: postcondition may be violated in `transfer!`\n  --> verified_ledger.dm:19:3\n   |\n19 |   ensures match res\n   |   ^^^^^^^^^^^^^^^^^ return value may not satisfy `ensures`\n   |\n   = note: required: Err(BalanceOverflow) => from with { balance: from.balance - amount } == from\n   = note: counterexample: amount = 1, from.balance = 1, from.frozen = 0,\n                           to.balance = 18446744073709551615, to.frozen = 0\n   = help: strengthen `transfer!`'s `requires` preconditions or fix the returned value",
                explanation: "Sin escribir un solo test unitario, el verificador inventó el caso borde exacto (`to.balance = 18446744073709551615`, es decir `UInt64::MAX`, `from.balance = 1`, `amount = 1`). Demostró que al devolver `Err(BalanceOverflow)`, `from.balance` ya había bajado a `0` — rompiendo la garantía de rollback atómico `from == old(from)` y destruyendo fondos."
              },
              {
                label: "2. Cuenta congelada",
                errorCode: "V0007",
                intro: "Durante una refactorización, el desarrollador comprueba solo `if from.frozen` y olvida `|| to.frozen`, permitiendo acreditar dinero en una cuenta congelada.",
                codeTitle: "verified_ledger.dm — transfer! (línea 30)",
                stage: "Bug en transfer!",
                bugLines: [2],
                code: "# Bug: falta comprobar `|| to.frozen`\nreturn Err(TransferError::AccountFrozen) if from.frozen\nreturn Err(TransferError::InsufficientFunds) if from.balance < amount",
                command: "dm verify verified_ledger.dm",
                output: "error[V0007]: postcondition may be violated in `transfer!`\n  --> verified_ledger.dm:19:3\n   |\n19 |   ensures match res\n   |   ^^^^^^^^^^^^^^^^^ return value may not satisfy the function's `ensures` contract\n   |\n   = note: required: ... if Ok(()) is Ok then !from.frozen && !to.frozen && ...\n   = note: counterexample: amount = 1, from.balance = 1, from.frozen = 0, to.balance = 0, to.frozen = 1\n   = help: strengthen `transfer!`'s `requires` preconditions or fix the returned value",
                explanation: "El compilador detecta al instante que existe una ejecución válida con `from.frozen = 0` y **`to.frozen = 1`** que retorna `Ok(Unit)`, violando `!old(to.frozen)`. Ningún binario se genera hasta restaurar la comprobación."
              },
              {
                label: "3. Comisión 10×",
                errorCode: "V0002",
                intro: "Un cero de menos en `compute_fee`: el dev escribe `/ 1_000_u128` en vez de `/ 10_000_u128`. Además de cobrar una comisión 10 veces mayor, `wide` ahora puede superar `UInt64::MAX` y truncar silenciosamente.",
                codeTitle: "verified_ledger.dm — compute_fee (líneas 40-46)",
                stage: "Bug en compute_fee",
                bugLines: [6],
                code: "verified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  # Bug: falta un cero en el divisor (1_000 en lugar de 10_000)\n  wide = (amount.to_u128 * bps.to_u128) / 1_000_u128\n  wide.to_u64_exact\nend",
                command: "dm verify verified_ledger.dm",
                output: "error[V0002]: possible integer overflow/underflow or exact integer cast out of bounds in `compute_fee`\n  --> verified_ledger.dm:45:3\n   |\n45 |   wide.to_u64_exact\n   |   ^^^^^^^^^^^^^^^^^ result may fall outside the valid integer range\n   |\n   = note: required: amount * bps / 1000 within UInt64 (0..=UInt64::MAX)\n   = note: counterexample: amount = 1844674407370955162, bps = 1001\n   = help: guard the operation before adding/subtracting/casting (e.g. check bounds or use saturating arithmetic)\n\nerror[V0007]: postcondition may be violated in `compute_fee`\n  --> verified_ledger.dm:41:3\n   |\n41 |   ensures fee <= amount\n   |   ^^^^^^^^^^^^^^^^^^^^^ return value may not satisfy the function's `ensures` contract\n   |\n   = note: required: amount * bps / 1000 <= amount\n   = note: counterexample: amount = 1, bps = 1",
                explanation: "El verificador atrapa **ambos bugs a la vez**: primero `V0002` demuestra con `amount = 1844674407370955162, bps = 1001` que `wide.to_u64_exact` se saldría de `UInt64`; y `V0007` refuta tanto `fee <= amount` como la fórmula exacta de puntos básicos."
              },
              {
                label: "4. Aliasing / 0",
                errorCode: "M0004",
                intro: "Tampoco el código **llamador** puede burlar las garantías: pasar la misma cuenta dos veces como `mut` es bloqueado por MVS en `dm check`, y pasar `0_u64` a `PositiveU64` es bloqueado por el verificador en `dm verify`.",
                codeTitle: "verified_ledger.dm — Llamadores inválidos",
                stage: "Bug en el llamador",
                bugLines: [3, 8],
                code: "# Bug A: aliasing mutable (pasar `a` como origen y destino a la vez)\ndef bad_self_transfer(mut a: Account) -> Result[Unit, TransferError]\n  transfer!(mut a, mut a, 10_u64)\nend\n\n# Bug B: pasar 0_u64 donde el contrato exige `PositiveU64` (self > 0)\nverified total def bad_zero(mut a: Account, mut b: Account) -> Result[Unit, TransferError]\n  transfer!(mut a, mut b, 0_u64)\nend",
                command: "dm build --verified verified_ledger.dm",
                output: "error[M0004]: cannot pass `mut a` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> verified_ledger.dm:49:20\n   |\n49 |   transfer!(mut a, mut a, 10_u64)\n   |                    ^^^^^ second mutable access to `a` in this call\n   |\n   = help: MVS requires exclusive mutable access: copy/clone one value or split into two separate calls\n\nerror[V0006]: call precondition for `transfer!` is not guaranteed in `bad_zero`\n  --> verified_ledger.dm:53:3\n   |\n53 |   transfer!(mut a, mut b, 0_u64)\n   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ cannot prove `0 > 0` at this call\n   |\n   = note: counterexample: a.balance = 0, a.id = 0, b.balance = 0, b.id = 0\n   = help: check `0 > 0` before calling `transfer!`, or add `requires 0 > 0` to `bad_zero`",
                explanation: "Las garantías funcionan en dos direcciones: la función demuestra sus `ensures` al salir y **cada llamador** debe cumplir tanto la exclusividad MVS (`M0004`) como los refinamientos `where` (`V0006`) antes de que el código compile."
              }
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Cómo se refuerzan MVS + Verificador + LLVM 23 aquí",
            text: "1) Como MVS prohíbe llamar a `transfer!(mut a, mut a, 10)`, el verificador sabe que `from` y `to` son disjuntos sin escribir `requires from != to`. 2) `compute_fee` demuestra `wide <= amount <= UInt64::MAX`, garantizando matemáticamente que `wide.to_u64_exact` nunca trunca. 3) Con `dm build --verified -O3`, LLVM 23 recibe `noalias` en `from`/`to`, `willreturn` por `total` y metadatos `@llvm.assume` / `range(...)` de los contratos demostrados."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si un `def` normal llama a una función `verified`, o si uso floats e I/O?",
            text: "La verificación es **opt-in función por función**. (1) Si un `def` normal no verificado llama a `transfer!` con un `UInt64` de runtime, el código sigue siendo ergonómico y las comprobaciones de contrato en runtime protegen la frontera salvo que se desactiven, mientras que los llamadores `verified` demuestran `PositiveU64` estáticamente. (2) Si una función usa flotantes IEEE-754, E/S o bucles complejos fuera del alcance del demostrador, déjala como `def` normal y aísla los invariantes puros o críticos en `verified total def` ([Cap. 5.1](#guide/formal-verification-1))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `transfer!(mut from: Account, mut to: Account, amount: PositiveU64)` no necesita `requires from != to` para demostrar la conservación del saldo?",
        options: [
          "Porque el verificador asume por defecto que todos los argumentos son distintos aunque tengan aliasing",
          "Porque MVS prohíbe estáticamente pasar dos préstamos `mut` solapados del mismo valor en cualquier llamada",
          "Porque `Account` se clona automáticamente en cada llamada",
          "Porque las funciones `verified` no pueden mutar más de un parámetro"
        ],
        answerIndex: 1,
        explanation:
          "La Capa 1 de MVS garantiza acceso `mut` exclusivo en compilación (`transfer!(mut a, mut a, 10)` es rechazado por `dm check`). Esa disjuntividad alimenta tanto a `dm verify` como a `noalias` en LLVM."
      },
      {
        question: "¿Qué única regla de diseño permite a Demantoid lograr seguridad de memoria sin GC ni anotaciones de lifetime `<'a>` estilo Rust?",
        options: [
          "Todos los structs se alojan en un recolector de basura por trazado",
          "Todos los valores se copian profundamente en cada llamada a función",
          "Las vistas prestadas (`StrView`, `Bytes`, `view struct`) son de 2ª clase y no pueden almacenarse en structs regulares",
          "Los punteros solo se validan en tiempo de ejecución en compilaciones debug"
        ],
        answerIndex: 2,
        explanation:
          "Como las vistas de 2ª clase están confinadas estáticamente a marcos de pila y parámetros (nunca en structs regulares), el compilador no necesita parámetros de lifetime (`<'a>`) para rastrear referencias que escapan."
      },
      {
        question: "¿Qué solver externo hay que instalar para ejecutar `dm verify` sobre funciones `verified total def`?",
        options: [
          "Z3 4.12 o superior en el `PATH`",
          "CVC5 y Boogie",
          "Ninguno — `demantoid-verify` es un verificador formal en Rust puro integrado directamente en `dm`",
          "El plugin Alive2 de LLVM"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid incluye un verificador nativo en Rust puro (LIA exacto, cortes de Gomory, razonamiento bitwise, arrays McCarthy ROW y contraejemplos) con cero dependencias SMT externas."
      },
      {
        question: "En `compute_fee`, ¿por qué `wide.to_u64_exact` supera `dm verify` sin necesidad de un chequeo de rango en runtime?",
        options: [
          "`to_u64_exact` trunca los bits altos silenciosamente como un cast de C",
          "Porque `BasisPoints` refina `bps <= 10_000`, por lo que `(amount * bps) / 10_000 <= amount <= UInt64::MAX` se demuestra estáticamente",
          "Porque toda división en `UInt128` siempre cabe en `UInt64`",
          "Porque `total` desactiva la comprobación de overflow"
        ],
        answerIndex: 1,
        explanation:
          "El verificador rastrea el refinamiento `bps <= 10_000` y demuestra que `wide <= amount <= UInt64::MAX`, descargando la obligación de no truncamiento de `to_u64_exact`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 0.2: INSTALACIÓN, PRIMER PROYECTO Y TOUR DE 15 MINUTOS
  // ===========================================================================
  {
    slug: "install-and-tour",
    part: "bloque-0",
    number: "0.2",
    title: "Instalación, Primer Proyecto y Tour de 15 Minutos",
    shortTitle: "Instalación y Tour",
    level: "Básico",
    readMinutes: 15,
    cardSummary:
      "Requisitos previos, instalación de `dm` en Linux/macOS/fuente, creación con `dm init`, los 5 comandos del día uno y un tour completo verificado de 15 minutos.",
    summary:
      "Pon en marcha el toolchain `dm`, crea tu primer proyecto con `dm init`, conoce `demantoid.toml` y los 5 comandos esenciales del primer día, y recorre un tour completo y verificado de 15 minutos por las piezas clave de Demantoid.",
    badges: ["CLI dm", "Instalación", "Tour 15 Min", "Verificado"],
    sections: [
      {
        id: "prerequisites-and-install",
        title: "Requisitos Previos e Instalación",
        blocks: [
          {
            type: "p",
            text: "El compilador `dm`, su verificador formal nativo y el runtime `demantoid-rt` están implementados en Rust. La generación de código nativo invoca **LLVM 23** (`clang`, `opt`, `llc`) y enlaza estáticamente contra `libdemantoid_rt.a`."
          },
          {
            type: "table",
            caption: "Requisitos del sistema para compilar y ejecutar programas Demantoid",
            headers: ["Componente", "Requisito", "Función"],
            rows: [
              ["**Toolchain Rust**", "`rustc` y `cargo` (stable reciente)", "Compila el workspace de `dm` (`demantoid-cli` + `demantoid-rt`)."],
              ["**LLVM 23 / Clang**", "`clang`, `opt`, `llc` en el `PATH`", "Optimiza LLVM IR y genera binarios nativos (`dm build`, `dm run`, `dm test`, `dm bench`)."],
              ["**Bibliotecas C opcionales**", "`libssl`/`libcrypto` (OpenSSL), `libsqlite3`", "Se enlazan automáticamente **solo** si tu programa importa `std.net.tls` / `std.net.http` (HTTPS) o `std.data.sqlite`."]
            ]
          },
          {
            type: "tabs",
            title: "Instalar el toolchain `dm`",
            tabs: [
              {
                label: "Linux (Debian / Ubuntu / Arch / Fedora)",
                intro: "Instala LLVM 23/Clang, Rust y las cabeceras opcionales de OpenSSL/SQLite; luego compila y enlaza `dm` en `~/.local/bin`.",
                lang: "bash",
                title: "Configuración en Linux",
                code: "# Debian / Ubuntu (ajusta llvm-23 si usas apt.llvm.org)\nsudo apt-get update && sudo apt-get install -y clang lld llvm libssl-dev libsqlite3-dev\n\n# Arch Linux\n# sudo pacman -S clang llvm lld openssl sqlite\n\n# Clonar y compilar el compilador y runtime en release\ngit clone https://github.com/Infinibay/demantoid.git\ncd demantoid\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# Añadir `dm` al PATH\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\ndm --version"
              },
              {
                label: "macOS (Homebrew)",
                intro: "Instala LLVM y las bibliotecas opcionales con Homebrew, añade el `bin` de LLVM al `PATH` y compila `dm`.",
                lang: "bash",
                title: "Configuración en macOS",
                code: "# Instalar LLVM + bibliotecas opcionales de TLS/SQLite\nbrew install llvm openssl@3 sqlite\n\n# Colocar el LLVM de Homebrew primero en el PATH (añadir a ~/.zshrc)\nexport PATH=\"$(brew --prefix llvm)/bin:$PATH\"\n\n# Clonar y compilar compilador + runtime en release\ngit clone https://github.com/Infinibay/demantoid.git\ncd demantoid\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# Enlazar `dm` en ~/.local/bin\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\ndm --version"
              },
              {
                label: "Compilación desde Fuente y Suite Completa",
                intro: "Si vas a desarrollar sobre el compilador o quieres verificar localmente los 67 módulos de `std/` y los 350+ teoremas nativos:",
                lang: "bash",
                title: "Compilación + suite completa del workspace",
                code: "# 1. Compilar CLI optimizado y runtime en Rust puro\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# 2. Ejecutar la suite completa (compilador, verificador, LSP, stdlib, E2E)\ncargo test --workspace\n\n# 3. Revisar los subcomandos disponibles\n./target/release/dm --help"
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Cero variables de entorno obligatorias",
            text: "`dm` descubre automáticamente `std/` y `libdemantoid_rt.a` subiendo desde el directorio de trabajo actual y, si no están allí, subiendo desde la ruta real del binario `dm` (siguiendo enlaces simbólicos)."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si mi distro trae un LLVM antiguo o uso Windows?",
            text: "Se recomienda **LLVM 23** (o un Clang reciente compatible con la IR emitida). En Ubuntu/Debian con repositorios antiguos, instala una versión moderna desde **apt.llvm.org** y asegúrate de que `clang`, `opt` y `llc` estén en tu `PATH`. En **Windows**, el flujo soportado es **WSL2** con una distribución Linux siguiendo los pasos de la pestaña Linux."
          }
        ]
      },
      {
        id: "first-project-and-commands",
        title: "Primer Proyecto (`dm init`), `demantoid.toml` y Comandos del Día Uno",
        blocks: [
          {
            type: "p",
            text: "Crea un proyecto nuevo con `dm init my_app`. Genera un manifiesto mínimo, un punto de entrada ejecutable, una suite inicial de pruebas y un directorio `specs/` para el bloqueo de contratos:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Creación y ejecución de tu primer proyecto",
            code: "$ dm init my_app\nCREATED my_app/demantoid.toml\nCREATED my_app/src/main.dm\nCREATED my_app/tests/main_test.dm\nCREATED my_app/specs/.keep\nInitialized Demantoid project `my_app` in my_app\n\n$ cd my_app\n$ dm run"
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml — Manifiesto del paquete y compuerta de verificación",
            code: "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\"",
            caption: "`verify_gate = true` exige verificación formal en flujos de release/CI; `specs_lock` fija hashes SHA-256 de todos los contratos `requires`/`ensures` para impedir que se debiliten silenciosamente."
          },
          {
            type: "p",
            text: "El CLI completo tiene 14 subcomandos (detallados en el [Cap. 7.2](#guide/tooling-bench-fmt-lsp)), pero **cinco comandos** cubren el 95% de tu flujo del primer día:"
          },
          {
            type: "table",
            caption: "Los 5 comandos esenciales del día uno",
            headers: ["Comando", "Qué hace", "Uso típico"],
            rows: [
              ["`dm check`", "Resuelve imports y valida tipos, exclusividad MVS (`mut`/`take`), vistas de 2ª clase, `match` exhaustivo y `no_alloc`.", "`dm check src/main.dm`"],
              ["`dm verify`", "Ejecuta el verificador formal nativo en Rust puro sobre contratos `verified`/`total` e `invariant`s de structs.", "`dm verify src/main.dm`"],
              ["`dm run`", "Compila nativamente (`-O1` por defecto para iteración rápida) y ejecuta el binario resultante (resolviendo el punto de entrada de `demantoid.toml` si se omite el archivo).", "`dm run -- --verbose`"],
              ["`dm test`", "Descubre y ejecuta nativamente todas las suites `*_test.dm` y `*_spec.dm` con `#[cfg(test)]` activo.", "`dm test tests/`"],
              ["`dm fmt`", "Formatea archivos `.dm` al estilo canónico Ruby de 2 espacios (`--check` falla en CI si hay diffs).", "`dm fmt src/main.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Compilación fail-closed con `--verified`",
            text: "Pasar `--verified` a `dm build` o `dm run` ejecuta primero `dm verify` y **aborta la generación de código** si falla cualquier teorema. En `-O2`/`-O3`, `--verified` también inyecta los invariantes demostrados en LLVM 23 como `@llvm.assume` y `range(...)` — consulta el [Cap. 5.3](#guide/llvm-proof-optimization)."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si aún no existe `specs/specs.lock` o no tengo funciones `verified`?",
            text: "Si tu archivo aún no declara funciones `verified` ni `invariant`s, `dm verify` termina con éxito limpiamente reportando **`0/0` teoremas**. El archivo `specs/specs.lock` se crea la primera vez que ejecutas `dm verify --write-lock specs/specs.lock` y se valida después en CI con `dm verify --check-lock specs/specs.lock`."
          }
        ]
      },
      {
        id: "fifteen-minute-tour",
        title: "El Tour de 15 Minutos por el Lenguaje",
        blocks: [
          {
            type: "p",
            text: "Todo archivo Demantoid comienza con un nombre de `module`, define un punto de entrada `def main` e imprime líneas con `puts` sin paréntesis:"
          },
          {
            type: "code",
            lang: "dm",
            title: "hello.dm — Hola, Mundo mínimo (ejecútalo con `dm run hello.dm`)",
            doctest: true,
            code: "module Hello\n\ndef main\n  puts \"Hello, Demantoid!\"\nend",
            caption: "`module Hello` declara el espacio de nombres del archivo (no necesita coincidir literalmente con el nombre del archivo `.dm`), `def main` devuelve `Unit` (código de salida `0`; escribe `def main -> Int64` cuando necesites un código de salida explícito) y `puts` imprime una línea con salto de línea final."
          },
          {
            type: "p",
            text: "Ahora pasemos a un programa autocontenido en Demantoid que recorre las piezas fundamentales del día a día: **structs**, **enums**, **`Option`/`Result` + `try` prefijo**, **rangos Ruby (`..` vs `...`)**, **bloques inline cero-GC (`it`)**, **`mut` exclusivo** y un contrato **`verified total def`**."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Modelado de datos (`struct` y `enum`):** `Item` posee su campo `String` (sin GC, liberado deterministamente por RAII); `RestockError` es un tipo algebraico cerrado comprobado exhaustivamente por `match`.",
              "**`mut` exclusivo + `verified total def`:** `restock!(mut item: Item, added: UInt64)` muta `item` in-place (visible tanto por el sufijo `!` como por la palabra clave `mut` en firma y llamada) y demuestra ausencia de overflow más preservación exacta ante error.",
              "**Propagación de errores (`try`) y fallbacks (`or return`, `??`):** `try restock!(mut item, qty)` propaga `Err` como el `?` de Rust (dejando `?` exclusivamente para predicados booleanos como `empty?`). `find_first_over(...) ?? 0` desenvuelve `Option[Int64]` de forma perezosa.",
              "**Rangos Ruby y bloques cero-GC:** `0...shipments.size` es semiabierto `[0, n)` (ideal para indexación); `1..5` es inclusivo `[1, 5]`. `scores.select { it >= 80 }.map { it + 5 }` usa el parámetro implícito `it` y compila sin asignar closures en heap."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "inventory_tour.dm — Tour autocontenido de 15 minutos (comprobado y verificado)",
            doctest: true,
            verify: true,
            code: "module InventoryTour\n\n# 1. Structs & Algebraic Data Types (payload enums)\nstruct Item\n  sku: String\n  stock: UInt64\n  unit_cents: UInt64\nend\n\nenum RestockError = NegativeDelta | Overflow\n\n# 2. Formally verified, total function with MVS exclusive `mut`\nverified total def restock!(mut item: Item, added: UInt64) -> res: Result[UInt64, RestockError]\n  ensures match res\n    when Ok(total)\n      item.stock == total && total == old(item.stock) + added\n    when Err(_)\n      item.stock == old(item.stock)\n  end\n\n  return Err(RestockError::NegativeDelta) if added == 0\n  next_stock = item.stock.checked_add(added) or return Err(RestockError::Overflow)\n  item.stock = next_stock\n  Ok(next_stock)\nend\n\n# 3. Result + prefix `try`, Option fallback con ??, Ruby ranges & zero-GC blocks\ndef batch_restock(mut item: Item, shipments: Array[UInt64]) -> Result[UInt64, RestockError]\n  for i in 0...shipments.size\n    qty = shipments[i]\n    next if qty == 0\n    try restock!(mut item, qty)\n  end\n  Ok(item.stock)\nend\n\ndef find_first_over(values: Array[Int64], threshold: Int64) -> Option[Int64]\n  for v in values\n    return Some(v) if v > threshold\n  end\n  None\nend\n\ndef main\n  mut widget = Item.new(sku: \"DM-01\", stock: 10, unit_cents: 450)\n  shipments: Array[UInt64] = [5, 0, 12]\n\n  match batch_restock(mut widget, shipments)\n    when Ok(total) then puts \"#{widget.sku}: stock=#{total}\"\n    when Err(_)    then puts \"restock failed\"\n  end\n\n  # Ruby ranges: `1..5` is inclusive [1, 5]; `0...5` is exclusive [0, 5)\n  mut sum = 0\n  for n in 1..5\n    sum += n\n  end\n\n  # Zero-GC inlined blocks with implicit `it` and `do |x|`\n  scores = [72, 95, 88, 61, 100]\n  curved = scores.select { it >= 80 }.map { it + 5 }\n  best = find_first_over(curved, 95) ?? 0\n  puts \"sum=#{sum}, curved=#{curved.size}, best=#{best}\"\nend",
            caption: "Guárdalo como `inventory_tour.dm` y ejecuta `dm verify inventory_tour.dm` (1/1 teorema PASS) seguido de `dm run inventory_tour.dm` -> imprime `DM-01: stock=27` y `sum=15, curved=3, best=100`."
          },
          {
            type: "callout",
            kind: "info",
            title: "Siguiente paso recomendado",
            text: "Si ya dominas Rust, Go, Ruby, TypeScript o C++, salta al [Cap. 0.3](#guide/coming-from-other-languages) para mapear tus modelos mentales. Si prefieres ir desde cero en orden, continúa en el [Bloque 1 · Sintaxis y Primitivos](#guide/syntax-and-primitives)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué ocurre al ejecutar `dm run --verified src/main.dm` si una función `verified` falla su postcondición `ensures`?",
        options: [
          "Imprime una advertencia y ejecuta el binario con aserciones extra en runtime",
          "Aborta la compilación antes de generar o ejecutar ningún binario",
          "Cambia automáticamente a un intérprete",
          "Omite silenciosamente el teorema que falló"
        ],
        answerIndex: 1,
        explanation:
          "`--verified` es una compuerta fail-closed: `dm build --verified` y `dm run --verified` se niegan a emitir un binario nativo si falla alguna obligación de prueba."
      },
      {
        question: "En `inventory_tour.dm`, ¿por qué `batch_restock` itera sobre `0...shipments.size` en lugar de `0..shipments.size`?",
        options: [
          "`...` es inclusivo y `..` es exclusivo",
          "`0...n` es semiabierto `[0, n)` (excluye `n`), mientras que `0..n` es inclusivo `[0, n]` y accedería fuera de rango en `n`",
          "`..` solo funciona con `Int64` y no con `Size`",
          "`...` itera en orden inverso"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid aplica la semántica de rangos de Ruby en todo el lenguaje: `a..b` y `a..=b` son inclusivos `[a, b]`, y `a...b` es semiabierto `[a, b)`."
      },
      {
        question: "¿Qué comando descubre y ejecuta nativamente los archivos `*_test.dm` y `*_spec.dm` con `#[cfg(test)]` habilitado?",
        options: [
          "`dm check --run-tests`",
          "`dm verify --test`",
          "`dm test`",
          "`dm run tests/`"
        ],
        answerIndex: 2,
        explanation:
          "`dm test` descubre recursivamente las suites `*_test.dm` y `*_spec.dm`, activa `#[cfg(test)]`, compila nativamente y las ejecuta."
      },
      {
        question: "¿Por qué `demantoid.toml` incluye `specs_lock = \"specs/specs.lock\"` bajo `[verify]`?",
        options: [
          "Para fijar versiones de dependencias externas como `Cargo.lock`",
          "Para fijar hashes SHA-256 de los contratos formales e impedir que `requires`/`ensures` se debiliten en silencio",
          "Para cachear archivos objeto de LLVM entre compilaciones",
          "Para configurar el puerto del servidor LSP"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` guarda huellas SHA-256 de tus especificaciones formales (`dm verify --check-lock specs/specs.lock`), protegiendo contra la deriva accidental o no autorizada de contratos."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 0.3: VINIENDO DESDE RUST, GO, RUBY, TYPESCRIPT O C++
  // ===========================================================================
  {
    slug: "coming-from-other-languages",
    part: "bloque-0",
    number: "0.3",
    title: "Viniendo desde Rust, Go, Ruby, TypeScript o C++",
    shortTitle: "Desde Otros Lenguajes",
    level: "Intermedio",
    readMinutes: 12,
    cardSummary:
      "Puentes rápidos de modelo mental desde Rust, Go, Ruby/TypeScript y C/C++, más los 6 tropiezos más comunes de los recién llegados.",
    summary:
      "Traduce tus instintos actuales a Demantoid idiomático sin fricción. Guías puente lado a lado para ingenieros de Rust, Go, Ruby/TypeScript y C/C++, seguidas de los 6 tropiezos más frecuentes del primer día.",
    badges: ["Rust", "Go", "Ruby / TS", "C / C++"],
    sections: [
      {
        id: "mental-model-bridges",
        title: "Puentes de Modelo Mental según tu Experiencia",
        blocks: [
          {
            type: "p",
            text: "Demantoid reúne las mejores ideas de cinco ecosistemas eliminando sus puntos de mayor fricción. Elige la pestaña de tu lenguaje principal para ver cómo se traducen los patrones cotidianos."
          },
          {
            type: "concept",
            why: "Casi toda la fricción inicial al aprender un lenguaje nuevo viene de arrastrar hábitos sintácticos (como `?` para propagar errores o `0..n` como rango exclusivo) más que de los conceptos subyacentes.",
            when: "Lee ahora la pestaña de tu lenguaje principal y guarda la tabla de los 6 tropiezos del final para tu primera semana.",
            how: "Cada patrón de Demantoid en estas pestañas compila a código máquina nativo LLVM 23 con cero GC y RAII determinista."
          },
          {
            type: "tabs",
            title: "Elige tu lenguaje de origen",
            tabs: [
              {
                label: "Desde Rust",
                intro: "Conservas abstracciones de costo cero, RAII, ADTs y mutabilidad exclusiva — pero eliminas `<'a>`, `Rc<RefCell<T>>` y `Pin`. Usa `mut`/`take` para propiedad, `indirect`/`Box[T]` para árboles propios, `Pool[T]`/`Handle[T]?` + `pool.at(h)` para grafos, `try` prefijo en lugar de `?` posfijo y `0...n` para rangos semiabiertos.",
                lang: "dm",
                title: "Instintos de Rust -> Demantoid idiomático",
                code: "# Rust:  fn deposit(acc: &mut Account, amt: u64) -> Result<u64, Err>\n# Demantoid: `mut` explícito en parámetro Y llamada; sin `&mut` ni `<'a>`\ndef deposit!(mut acc: Account, amt: UInt64) -> Result[UInt64, StrView]\n  next_bal = acc.balance.checked_add(amt) or return Err(\"overflow\")\n  acc.balance = next_bal\n  Ok(next_bal)\nend\n\n# Rust:  let v = parse(s)?;   // ? posfijo\n# Demantoid: `try` prefijo (`?` es estricto para predicados como `empty?`)\ndef load_total(raw: StrView, mut acc: Account) -> Result[UInt64, StrView]\n  amt = try raw.trim.parse_u64.map_err(|_| \"bad int\")\n  try deposit!(mut acc, amt)\nend\n\n# Rust:  enum Expr { Lit(i64), Add(Box<Expr>, Box<Expr>) }  (árbol propio)\n# Demantoid: `indirect enum` (Capa 1, dueño único, 0 Pool, RAII recursivo)\n#   indirect enum Expr = | Lit(Int64) | Add(Expr, Expr)\n\n# Rust:  Rc<RefCell<Node>> o índices en Arena para grafos / punteros al padre\n# Demantoid: Capa 4 Pool[T] + Handle[T]? (8 B niche) + cursor `pool.at(h)`\n#   pool = Pool[Node].new\n#   h    = pool.insert!(node)\n#   if cur = pool.at(h) then cur.parent?.name ?? \"root\" end\n\n# Rust:  for i in 0..n   (exclusivo)\n# Demantoid: `0...n` es exclusivo [0, n); `0..n` es inclusivo [0, n]\ndef sum_prefix(xs: Array[Int64]) -> Int64\n  mut total = 0\n  for i in 0...xs.size\n    total += xs[i]\n  end\n  total\nend"
              },
              {
                label: "Desde Go",
                intro: "Conservas código imperativo legible y composición sobre herencia — ganas cero pausas de GC, ADTs exhaustivos (`Result`/`Option`), propagación con `try`, traits explícitos con `impl Trait via @campo` y concurrencia estructurada `task_scope` que nunca filtra goroutines.",
                lang: "dm",
                title: "Instintos de Go -> Demantoid idiomático",
                code: "# Go:   val, err := parsePort(s); if err != nil { return 0, err }\n# Demantoid: `Result[T, E]` + `try` prefijo (sin escaleras `if err != nil`)\nenum ConfigError = BadPort | OutOfRange\n\ndef parse_port(raw: StrView) -> Result[UInt16, ConfigError]\n  n = try raw.trim.parse_u64.map_err(|_| ConfigError::BadPort)\n  return Err(ConfigError::OutOfRange) if n == 0 || n > 65_535\n  Ok(n.to_u16)\nend\n\n# Go:   embedding de structs para composición\n# Demantoid: delegación explícita de traits con `impl Trait via @campo`\ntrait Logger\n  def info(msg: StrView)\nend\n\nstruct StdLogger end\nimpl Logger for StdLogger\n  def info(msg: StrView) = puts \"[INFO] #{msg}\"\nend\n\nstruct Service\n  log: StdLogger\nend\nimpl Logger for Service via @log\n\n# Go:   go worker() + sync.WaitGroup (fácil olvidar Done o filtrar tareas)\n# Demantoid: `task_scope` estructurado — hace join automático al salir del bloque\ndef parallel_sum(a: Array[Int64], b: Array[Int64]) -> Int64\n  mut out = 0\n  task_scope do |scope|\n    t1 = scope.spawn { a.sum }\n    t2 = scope.spawn { b.sum }\n    out = t1.join + t2.join\n  end\n  out\nend"
              },
              {
                label: "Desde Ruby / TypeScript",
                intro: "Casi todos tus modismos favoritos se mantienen intactos — `do |x|`, `it`, `&:size`, `with`, `{ host, port } = cfg`, `?.`, `??`, parámetros por defecto e interpolación `\"#{expr}\"` — salvo que todo es estáticamente tipado y compila a código máquina nativo LLVM 23 sin GC.",
                lang: "dm",
                title: "Instintos de Ruby / TypeScript -> Demantoid idiomático",
                code: "struct ServerConfig\n  host: String\n  port: Int64\n  tls:  Bool\nend\n\n# Parámetros por defecto + argumentos nombrados (estilo TypeScript/Ruby)\ndef endpoint(host: StrView, port: Int64 = 8080) -> String\n  \"#{host}:#{port}\"\nend\n\ndef demo_ergonomics(override_port: Option[Int64])\n  base = ServerConfig.new(host: \"0.0.0.0\", port: 8080, tls: false)\n\n  # Actualización funcional (`with`) + destructuring (`{ a, b } = s`)\n  prod = base with { port: override_port ?? 443, tls: true }\n  { host, port } = prod\n  puts endpoint(host, port)\n\n  # Bloques inline cero-GC: `it`, `do |x|`, `&:size` y pipeline `|>`\n  words = [\"demantoid\", \"mvs\", \"llvm\", \"verified\"]\n  lengths = words.select { it.size >= 4 }.map(&:size)\n  puts \"count=#{lengths.size}\"\nend"
              },
              {
                label: "Desde C / C++",
                intro: "Conservas `no_alloc`, layouts exactos `#[repr(C, align(N))]`, SIMD nativo (`u8x16`..`f64x4`), MMIO y RAII determinista (`Drop`/`defer`) — eliminas UB silencioso, infierno de headers y casts sin auditar. Cada símbolo C vive en `extern_spec` y cada llamada insegura queda aislada en `trusted(reason: \"...\")` y auditada por `dm audit`.",
                lang: "dm",
                title: "Instintos de C / C++ -> Demantoid idiomático",
                code: "no_alloc\n\n# Layout ABI C exacto + alineación explícita a línea de caché\n#[repr(C, align(64))]\nstruct PacketHeader\n  magic:   UInt32\n  length:  UInt16\n  flags:   UInt16\nend\n\n# SIMD nativo (alias de `Vec[T, N]`) sin boilerplate de intrinsics\ndef add_scaled_f32x4(a: f32x4, b: f32x4, k: Float32) -> f32x4\n  a + b * f32x4.splat(k)\nend\n\n# Frontera C FFI explícita y auditable (rastreada por `dm audit --json`)\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\ndef safe_hypot(x: Float64, y: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure and total for IEEE-754 Float64\") do\n    libm.c_hypot(x, y)\n  end\nend"
              }
            ]
          }
        ]
      },
      {
        id: "idiom-translations",
        title: "Matriz Rápida de Traducción de Modismos",
        blocks: [
          {
            type: "p",
            text: "Usa esta chuleta para ubicar el equivalente en Demantoid de las construcciones cotidianas y saltar al capítulo donde se explica en detalle:"
          },
          {
            type: "table",
            caption: "Modismos cotidianos traducidos a Demantoid",
            headers: ["Concepto", "Rust / Go / TS / C++", "Demantoid", "Capítulo"],
            rows: [
              ["Préstamo mutable", "`&mut x` (Rust) / `*T` (Go/C++)", "`mut x` (exclusivo, sin aliasing)", "[Cap. 3.1](#guide/mvs-ownership-raii)"],
              ["Mover / consumir", "`move` / por valor (Rust) / `std::move`", "`take x` (transferencia explícita)", "[Cap. 3.1](#guide/mvs-ownership-raii)"],
              ["Propagar errores", "`expr?` (Rust) / `if err != nil` (Go)", "`try expr` o `expr or return Err(e)`", "[Cap. 2.3](#guide/error-handling)"],
              ["Coalescencia nula", "`a ?? b` (TS) / `.unwrap_or_else` (Rust)", "`opt ?? fallback` y `opt ??= init`", "[Cap. 2.3](#guide/error-handling)"],
              ["Slice vs String propio", "`&str` vs `String` (Rust) / `string_view`", "`StrView` (2ª clase) vs `String` (COW+SSO)", "[Cap. 2.4](#guide/strings-and-views)"],
              ["Rango semiabierto", "`0..n` (Rust) / `for (i=0; i<n; i++)`", "`0...n` (¡`0..n` es **inclusivo**!)", "[Cap. 1.2](#guide/control-flow-and-matching)"],
              ["Árboles recursivos / ASTs", "`Box<T>` (Rust) / `unique_ptr<T>` (C++)", "`indirect enum` / `indirect Node?` / `Box[T]`", "[Cap. 3.3](#guide/regions-and-pools)"],
              ["Grafos / punteros padre", "`Rc<RefCell<T>>` / `shared_ptr`", "`Pool[T]` + `Handle[T]?` + `pool.at(h)`", "[Cap. 3.3](#guide/regions-and-pools)"],
              ["Limpieza al salir", "`defer` (Go) / `Drop` (Rust/C++)", "Ambos: `defer ... end` e `impl Drop` (LIFO)", "[Cap. 3.1](#guide/mvs-ownership-raii)"],
              ["Aislamiento unsafe / FFI", "`unsafe { ... }` / `extern \"C\"`", "`extern_spec` + `trusted(reason: \"...\")` + `dm audit`", "[Cap. 4.4](#guide/c-ffi-and-audit)"]
            ]
          }
        ]
      },
      {
        id: "top-six-gotchas",
        title: "Los 6 Tropiezos Más Comunes de los Recién Llegados",
        blocks: [
          {
            type: "p",
            text: "Casi cualquier error de compilación del primer día que encuentran desarrolladores con experiencia en Demantoid proviene de una de estas seis decisiones de diseño deliberadas:"
          },
          {
            type: "table",
            caption: "Los 6 tropiezos más frecuentes y su solución idiomática",
            headers: ["#", "Tropiezo", "Por qué Demantoid lo hace así", "Solución idiomática"],
            rows: [
              [
                "**1**",
                "**`0..n` es inclusivo `[0, n]`** (quienes vienen de Rust/Swift esperan exclusivo)",
                "Mantiene coherencia estilo Ruby en `for`, `in`, `match`, `forall` y slicing.",
                "Usa `0...n` para bucles, slices y cotas `forall` semiabiertos `[0, n)`."
              ],
              [
                "**2**",
                "**No existe `?` posfijo para propagar errores** (`parse(s)?` falla al parsear)",
                "`?` se reserva exclusivamente para sufijos de predicados booleanos (`empty?`, `valid?`, `some?`) y `T?` / `?.`.",
                "Usa `try parse(s)` prefijo o `parse(s) or return Err(e)`."
              ],
              [
                "**3**",
                "**No existe NOT bit a bit unario `~`** (`~x` es error léxico)",
                "Evita errores ambiguos de anchura entre enteros con signo y sin signo.",
                "Usa una máscara XOR explícita: `x ^ 0xFFFFFFFF_u32` o `b ^ 255_u8`."
              ],
              [
                "**4**",
                "**`StrView` no puede guardarse en campos de `struct` regulares**",
                "`StrView` (y `Bytes` / `view struct`) son vistas de 2ª clase confinadas al stack — la regla que elimina los lifetimes `<'a>`.",
                "Almacena `String` propio en `struct`s regulares, o declara un `view struct` para parsers temporales zero-copy."
              ],
              [
                "**5**",
                "**`mut` también es obligatorio en el sitio de llamada** (y sin aliasing)",
                "Hace visualmente explícita cada mutación en la llamada y aplica la disjuntividad de Capa 1.",
                "Llama `restock!(mut item, 5)` — nunca pases la misma variable a dos parámetros `mut`."
              ],
              [
                "**6**",
                "**Privado por defecto y `as_cstr` exige `String` propio**",
                "Evita exponer APIs internas por accidente; un `StrView` no garantiza terminador `\\0`, mientras que `String` sí.",
                "Exporta con `pub def`/`pub struct` y convierte vistas con `view.to_string.as_cstr` en fronteras C FFI."
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Tres dudas frecuentes sobre estos ejemplos",
            text: "(1) **¿Por qué `Result[UInt64, StrView]` es legal si `struct { s: StrView }` no lo es?** Los envoltorios en pila como `Option`/`Result` permanecen de 2ª clase (no almacenables en structs de heap), y devolver una vista hacia un `String` *local* sigue siendo rechazado con `M0005`. (2) **¿Lanza excepciones `try` y cómo funciona `task_scope`?** Demantoid no tiene excepciones: `try` solo propaga `Result`/`Option`, y `task_scope` ejecuta hilos del SO con `join` automático al salir del ámbito (capturas de solo lectura salvo transferencia explícita con `take`). (3) **¿`pub struct` expone los campos?** `pub struct` hace visible el tipo entre módulos, mientras que los campos siguen sus propias reglas de visibilidad ([Cap. 2.6](#guide/modules-attributes-projects))."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Listo para el Bloque 1",
            text: "Con el toolchain instalado y tu modelo mental calibrado, avanza al [Bloque 1 · Sintaxis, Tipos y Primitivos](#guide/syntax-and-primitives) para dominar el sistema de tipos, operadores y ergonomía completa de Demantoid."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Un desarrollador de Rust escribe `val = parse_id(raw)?` en Demantoid y obtiene un error de sintaxis. ¿Cuál es el equivalente idiomático?",
        options: [
          "`val = unwrap parse_id(raw)`",
          "`val = try parse_id(raw)`",
          "`val = parse_id(raw)!`",
          "`val = catch parse_id(raw)`"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid usa `try` prefijo para propagar errores de `Result` (y reserva `?` estrictamente para predicados booleanos como `empty?` y encadenamiento opcional `?.`)."
      },
      {
        question: "Intentas guardar `name: StrView` dentro de un `struct User` regular y `dm check` lo rechaza. ¿Por qué y qué debes usar?",
        options: [
          "`StrView` está obsoleto; usa `Str`",
          "`StrView` es una vista de 2ª clase confinada al stack/parámetros para evitar lifetimes `<'a>`; guarda `String` propio en `struct User` (o usa `view struct` para vistas temporales)",
          "`StrView` solo funciona en módulos `no_alloc`",
          "`StrView` requiere `mut` en el campo del struct"
        ],
        answerIndex: 1,
        explanation:
          "Los structs regulares poseen sus datos (`String`, respaldado por COW+SSO). `StrView` es una vista de 2ª clase no almacenable, lo que permite seguridad sin GC ni anotaciones de lifetime."
      },
      {
        question: "¿Cómo calculas el complemento bit a bit de una variable `UInt32` llamada `mask` en Demantoid?",
        options: [
          "`~mask`",
          "`!mask`",
          "`mask ^ 0xFFFFFFFF_u32`",
          "`not(mask)`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid omite intencionalmente el operador unario `~`; la inversión bit a bit se escribe explícitamente con máscaras XOR como `mask ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "¿Cuál es el reemplazo idiomático en Demantoid para `Rc<RefCell<Node>>` de Rust o `std::shared_ptr<Node>` de C++ al construir grafos con punteros al padre?",
        options: [
          "`RawPtr` crudo dentro de bloques `trusted`",
          "`Pool[Node]` + `Handle[Node]` generacionales de Capa 4",
          "Arrays globales mutables",
          "Campos recursivos `Option[Node]`"
        ],
        answerIndex: 1,
        explanation:
          "`Pool[T]` + `Handle[T]` ofrece propiedad segura, amigable con la caché y libre de ciclos para grafos y árboles sin conteo de referencias ni lifetimes `<'a>`."
      }
    ]
  }
];
