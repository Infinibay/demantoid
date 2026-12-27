// Demantoid Language Guide — Bloque 5: Verificación, LLVM 23 y GPU/ML (Español)
// Capítulos 5.1 (`formal-verification-1`), 5.2 (`formal-verification-2`),
//           5.3 (`llvm-proof-optimization`), 5.4 (`gpu-compute-and-ml`)
// Cargado antes de `data/es/guide.js` vía <script src="data/es/block5.js"></script>

window.DEMANTOID_BLOCK5_ES = [
  // ===========================================================================
  // CAPÍTULO 5.1: VERIFICACIÓN FORMAL NATIVA I
  // ===========================================================================
  {
    slug: "formal-verification-1",
    part: "bloque-5",
    number: "5.1",
    title: "Verificación Formal Nativa I: Contratos, `where`, `old` e Invariantes de Struct",
    shortTitle: "Verificación I: Contratos",
    level: "Avanzado",
    readMinutes: 20,
    cardSummary:
      "Demuestra matemáticamente límites, ausencia de overflow/división por cero, máscaras bitwise e invariantes de struct con el verificador nativo en Rust puro sin dependencias externas.",
    summary:
      "Cómo el verificador integrado en Rust puro de Demantoid (0 dependencias SMT externas) demuestra contratos `verified total def` sobre todas las entradas posibles mediante LIA exacta + cortes Gomory Mixed-Integer, razonamiento bitwise, congruencia EUF, refinamientos `where`, `DivSafe` dependiente del ancho y casts exactos, transformaciones MVS con `old(...)` e `invariant` directos y anidados.",
    badges: ["dm verify", "Rust puro (0 deps)", "LIA + GMI", "where", "old(...)"],
    sections: [
      {
        id: "pure-rust-verifier-model",
        title: "Verificación en Rust Puro sin Dependencias (Todas las Entradas vs. Tests)",
        blocks: [
          {
            type: "concept",
            why: "Los tests unitarios solo prueban los pocos casos que recuerdas escribir. Un solo `Int64` tiene `2^64` valores, dejando trampas de hardware como `Int64::MIN / -1`, errores off-by-one o cotas superiores sin cubrir hasta producción.",
            when: "Marca con `verified total def` los invariantes críticos: aritmética financiera/comisiones, límites de buffers y tramas binarias, máscaras de alineamiento, ring buffers y transiciones de estado. Deja I/O, formateo y pegamento en `def` normales.",
            how: "`demantoid-verify` compila el AST a Verification IR (VIR) puramente funcional y resuelve `assumptions ∧ ¬goal` en Rust puro con **cero dependencias SMT externas**, combinando Simplex racional de precisión arbitraria, cortes Gomory Mixed-Integer (GMI), bitwise, congruencia EUF y contraejemplos concretos."
          },
          {
            type: "p",
            text: "A diferencia de lenguajes que invocan procesos externos como Z3 o CVC5, Demantoid integra todo su solver dentro de `dm`. Cada función `verified` se demuestra sobre **todos los caminos alcanzables y todas las entradas posibles** a la vez. Si se cuela un error —como un typo `elsif v > 1000` al acotar a `[0, 100]`—, el verificador falla al instante y entrega una entrada concreta que rompe el contrato:"
          },
          {
            type: "compare",
            leftTitle: "clamp_bug.dm (typo: `v > 1000`)",
            leftLang: "dm",
            leftCode: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures 0 <= res <= 100\n\n  if v < 0\n    0\n  elsif v > 1000   # BUG: debería ser 100\n    100\n  else\n    v\n  end\nend",
            rightTitle: "Salida real de `dm verify clamp_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `clamp_percentage`,\n   obligation `clamp_percentage_ensures_0` [postcondition (`ensures`)]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (if (v < 0) then ((0 >= 0) && (0 <= 100))\n         else (if (v > 1000) then ((100 >= 0) && (100 <= 100))\n               else ((v >= 0) && (v <= 100))))\n  counterexample: v = 101\n  --> clamp_bug.dm:2:3"
          },
          {
            type: "p",
            text: "Distingue los tres modificadores de verificación: `verified def` demuestra contratos y obligaciones de seguridad (pero permite bucles sin prueba de terminación); `total def` exige terminación finita garantizada; y `verified total def` demuestra **ambos**, desbloqueando el atributo `willreturn` en LLVM. Si una función `verified` llama a una `def` normal no verificada, el valor devuelto se trata como **opaco/sin restricciones** salvo que tenga cláusulas `ensures` verificadas (o sea un `extern_spec` axiomático)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Cuándo escribir contratos `verified` (nunca tautologías triviales)",
            text: "Reserva `verified total def` para **invariantes reales**: límites de slices/índices, seguridad de overflow y división, alineamiento potencia de 2, rangos de máscaras bitwise, conservación monetaria o framing de protocolos. Evita wrappers tautológicos de 1 línea cuyo `ensures` solo repita el cuerpo."
          }
        ]
      },
      {
        id: "contracts-where-divsafe-bitwise",
        title: "Contratos, Refinamientos `where`, `DivSafe`, Casts Exactos, Bitwise y `match`",
        blocks: [
          {
            type: "concept",
            why: "Repetir `if bps > 10_000` o `if b == 0` en diez funciones ensucia la lógica y facilita olvidar un chequeo, mientras que `Int64::MIN / -1` dispara una trampa de hardware `SIGFPE` aunque `b != 0`.",
            when: "Define alias de dominio con `type Nombre = Base where <pred>` para reglas universales (`PositiveU64`, `BasisPoints`, `NonZeroI64`), usa `where` inline para rangos puntuales y ensancha productos intermedios a `UInt128` antes de reducir con `.to_u64_exact`.",
            how: "Los `where` en parámetros inyectan `requires` en los sitios de llamada; los de retorno inyectan `ensures`. Cada `/` y `%` genera automáticamente `DivSafe` dependiente del ancho, y `.to_u64_exact` genera `ExactCast` demostrando cero truncamiento."
          },
          {
            type: "p",
            text: "El siguiente módulo autónomo ejercita los seis mecanismos clave en un solo archivo verificado (`14/14` teoremas demostrados en milisegundos): cotas `ensures`, `DivSafe` con signo (`Int64::MIN / -1`), ensanchamiento a 128 bits con `.to_u64_exact`, `where` inline + `case` con patrones Or y pruebas bitwise (recuerda: Demantoid usa XOR `^` para invertir bits, nunca `~`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_contracts.dm — Refinamientos, DivSafe, ExactCast, match y bitwise",
            doctest: true,
            verify: true,
            code: "module Ch51Contracts\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\nverified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures 0 <= res <= 100\n\n  if v < 0\n    0\n  elsif v > 100\n    100\n  else\n    v\n  end\nend\n\n# DivSafe con signo exige descartar tanto `b == 0` (vía NonZeroI64) como `Int64::MIN / -1`\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  res.to_int == a.to_int.trunc_div(b.to_int)\n\n  a / b\nend\n\n# Ensanchar a UInt128 evita overflow intermedio; `.to_u64_exact` demuestra 0 truncamiento\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Refinamientos `where` inline + `case` con patrones Or + pertenencia `in`\nverified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend\n\n# Equivalencia bitwise <-> módulo y cota superior de máscara + desplazamiento\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\nverified total def ipv4_header_bytes(ver_ihl: UInt64) -> res: UInt64\n  ensures res <= 60_u64\n  (ver_ihl & 15_u64) << 2\nend",
            caption: "Verificado con `dm verify` (`theorems=14/14, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "p",
            text: "Dentro de funciones `verified`, el desbordamiento entero en `+`, `-` y `*` se comprueba **automáticamente** como obligación formal (`V0002` con contraejemplo concreto si una operación puede desbordar su ancho). En fronteras de entrada no confiables (CLI, sockets, JSON), aplica **Parse, Don't Validate**: todo refinement type (`type PositiveU64 = UInt64 where self > 0`) sintetiza automáticamente un constructor fallible **`PositiveU64.try_new(val) -> Result[PositiveU64, String]`** utilizable en código cotidiano sin pruebas formales, mientras que dentro de `verified def` las guardas de rama permiten `PositiveU64.from(val)` con **cero código `trusted`**. Si código no verificado llama a una función `verified` violando su `requires`, los chequeos de contratos en runtime protegen la frontera por defecto (abortando con salida `101`) salvo que se desactiven; tanto en `def` normales como en compilaciones de producción, `--runtime-contracts` y `--no-runtime-contracts` son alias directos de `--contracts=always` y `--contracts=off` (junto con `--contracts=debug`, ver [Capítulo 5.3](#guide/llvm-proof-optimization)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_try_new.dm — Parseo de entradas no confiables con `Type.try_new` hacia `verified total def`",
            doctest: true,
            verify: true,
            code: "module Ch51TryNewDemo\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: PositiveU64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Parser en frontera: valida la entrada externa una sola vez mediante `try_new`\ndef quote_fee(raw_amount: UInt64, raw_bps: UInt64) -> Result[UInt64, String]\n  amount = try PositiveU64.try_new(raw_amount)\n  bps    = try BasisPoints.try_new(raw_bps)\n  Ok(compute_fee(amount, bps))\nend\n\ndef main -> Int64\n  assert quote_fee(0_u64, 250_u64).err?\n  assert quote_fee(1000_u64, 15_000_u64).err?\n  match quote_fee(10_000_u64, 250_u64)\n    when Ok(fee) then assert fee == 250_u64\n    when Err(_)  then return 1\n  end\n  0\nend",
            caption: "Verificado con `dm verify` (`theorems=4/4, verifier=PASS, tcb_entries=0`). Las entradas no confiables se parsean una vez en la frontera vía `try_new` antes de entrar al núcleo verificado."
          }
        ]
      },
      {
        id: "mvs-old-and-struct-invariants",
        title: "Transformaciones MVS `mut` (`old(...)`) e Invariantes de Struct Directos y Anidados",
        blocks: [
          {
            type: "concept",
            why: "En lenguajes con aliasing mutable, demostrar que transferir saldo de `from` a `to` conserva el dinero total requiere lógica de separación o precondiciones `from != to`. Además, los structs con estado pierden seguridad si algún método rompe una regla como `@val <= @limit`.",
            when: "Usa `old(...)` dentro de `ensures` cada vez que cambie un parámetro `mut` o un `@campo`, y declara `invariant` dentro de cualquier `struct` con reglas persistentes (ver también [Structs e Invariantes](#guide/structs-and-invariants) y [Propiedad MVS](#guide/mvs-ownership-raii)).",
            how: "MVS prohíbe estáticamente el aliasing entre `mut from` y `mut to`, permitiendo a `demantoid-verify` modelar mutaciones como actualizaciones funcionales puras. Para todo `struct` con `invariant` (directo o anidado dentro de otro struct), los métodos verificados **asumen** los invariantes al entrar y deben **redemostrar** `StructInvariant` en cada salida."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_mvs_invariants.dm — Conservación MVS (`old`) + invariantes en `BoundedCounter`",
            doctest: true,
            verify: true,
            code: "module Ch51MvsInvariants\n\ntype PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\n# MVS prohíbe `transfer!(mut a, mut a, 10)` al compilar -> ¡no hace falta `requires from != to`!\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend\n\nstruct BoundedCounter\n  val: UInt64\n  limit: UInt64\n\n  invariant @limit > 0\n  invariant @val <= @limit\nend\n\nimpl BoundedCounter\n  verified total def try_inc! -> ok: Bool\n    ensures ok  ==> (@val == old(@val) + 1)\n    ensures !ok ==> (@val == old(@val))\n\n    return false if @val == @limit\n    @val += 1\n    true\n  end\nend",
            caption: "Verificado con `dm verify` (`theorems=5/5, verifier=PASS`). Los structs anidados (ej. un `UartDriver` con dos campos `FixedRingBuf`) heredan y redemuestran automáticamente sus `invariant` internos."
          },
          {
            type: "p",
            text: "¿Qué ocurre si alguien construye `BoundedCounter.new(val: 10, limit: 5)`? Dentro de código `verified`, `dm verify` lo rechaza estáticamente con contraejemplo `StructInvariant`; en código no verificado, el chequeo de invariante en runtime aborta al instante (código de salida `101`). Para mutaciones posteriores, evita modificar campos con invariante directamente desde fuera (`c.val = 999`) y encapsula las transiciones de estado en métodos validados dentro de `impl`."
          },
          {
            type: "table",
            caption: "Cláusulas de contrato principales cubiertas en el Capítulo 5.1",
            headers: ["Construcción", "Ámbito", "Semántica de verificación"],
            rows: [
              ["`verified total def`", "Función / método `impl`", "Demuestra todas las obligaciones funcionales/seguridad + terminación finita garantizada (sin trampas ni bucles infinitos)."],
              ["`requires <pred>`", "Cabecera de función", "Asumida en el cuerpo; demostrada en cada sitio de llamada verificado (`CallRequires`)."],
              ["`ensures <pred>`", "Cabecera de función", "Demostrada en cada camino de retorno (`Ensures`), incluyendo `ensures match res` sobre ADTs."],
              ["`old(<expr>)`", "Dentro de `ensures`", "Captura el valor previo a la llamada de un argumento `mut` o `@campo`."],
              ["`where <pred>`", "Alias `type` / param / retorno", "Predicado de refinamiento bajado a `requires` en entradas y `ensures` en salidas."],
              ["`invariant <pred>`", "Cuerpo de `struct`", "Asumido al entrar y redemostrado al salir (`StructInvariant`), de forma recursiva en structs anidados."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Continúa a la Parte II: bucles, arrays, `spec def`, `proof` y `specs.lock`",
            text: "En el [Capítulo 5.2](#guide/formal-verification-2) extendemos estas bases a bucles `while` inductivos (`forall k in 0...i`), arrays McCarthy ROW, modelos fantasma borrados (`spec def` + `proof`) y bloqueo SHA-256 de contratos."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `dm verify` rechaza `a / b` con `a: Int64, b: NonZeroI64` si falta `requires !(a == Int64::MIN && b == -1)`?",
        options: [
          "`NonZeroI64` solo aplica a enteros sin signo",
          "En complemento a dos de 64 bits, `Int64::MIN / -1` produce overflow y una trampa de hardware (`SIGFPE`), por lo que `DivSafe` con signo exige descartarlo",
          "La división entera está prohibida en `verified total def`",
          "El divisor debe ser potencia de 2"
        ],
        answerIndex: 1,
        explanation:
          "`DivSafe` con signo exige `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Omitir esa guarda produce el contraejemplo concreto `a = -9223372036854775808, b = -1`."
      },
      {
        question: "¿Por qué `transfer!(mut from: Account, mut to: Account, amount: PositiveU64)` demuestra conservación de saldo sin escribir `requires from != to`?",
        options: [
          "Porque `dm verify` ignora errores de aliasing",
          "Porque MVS prohíbe estáticamente pasar la misma variable a dos parámetros `mut`, garantizando disjunción en tiempo de compilación",
          "Porque `Account` vive en un heap con GC",
          "Porque `old(...)` desactiva chequeos de aliasing"
        ],
        answerIndex: 1,
        explanation:
          "La exclusividad mutable de MVS rechaza `transfer!(mut a, mut a, 10)` en `dm check`, permitiendo al verificador modelar las mutaciones como actualizaciones funcionales puras sin lógica de separación."
      },
      {
        question: "¿Qué obligación de prueba genera `.to_u64_exact` sobre una expresión `UInt128` dentro de `verified total def`?",
        options: [
          "Ninguna; `.to_u64_exact` trunca silenciosamente",
          "`ExactCast`, demostrando `0 <= expr <= UInt64::MAX` en toda rama alcanzable antes de reducir el ancho",
          "Inserta un pánico en tiempo de ejecución",
          "Exige envolverla en `trusted`"
        ],
        answerIndex: 1,
        explanation:
          "`.to_u64_exact` emite `ExactCast`; en `compute_fee`, `bps <= 10_000` demuestra que `(amount * bps) / 10_000 <= amount <= UInt64::MAX`."
      },
      {
        question: "¿Cómo trata `dm verify` las cláusulas `invariant` declaradas dentro de un `struct` (incluidos structs anidados)?",
        options: [
          "Como comentarios de documentación ignorados por el compilador",
          "Las asume verdaderas al entrar a métodos verificados y exige redemostrarlas (`StructInvariant`) en cada salida",
          "Solo se comprueban al pasar `--emit-cert`",
          "Solo aplican a structs de nivel superior, nunca a campos anidados"
        ],
        answerIndex: 1,
        explanation:
          "Tanto los invariantes directos como los anidados se asumen al entrar en métodos verificados y deben preservarse en cada camino de retorno."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 5.2: VERIFICACIÓN FORMAL NATIVA II
  // ===========================================================================
  {
    slug: "formal-verification-2",
    part: "bloque-5",
    number: "5.2",
    title: "Verificación Formal Nativa II: Bucles, Arrays, `spec def`, `proof` y `specs.lock`",
    shortTitle: "Verificación II: Bucles y Proofs",
    level: "Avanzado",
    readMinutes: 22,
    cardSummary:
      "Verifica bucles `while` con `invariant`/`decreases`/`forall k in 0...i`, arrays McCarthy ROW, recursión con `decreases`, lemas borrados `spec def`/`proof` y `specs.lock` SHA-256.",
    summary:
      "Verificación inductiva para bucles y colecciones: invariantes de `while`, medidas de terminación (`decreases`) en bucles y recursión, por qué `0...i` semiabierto es obligatorio en `forall`, teoría de arrays McCarthy Read-Over-Write (`Select`/`Store`), chequeo de `requires` en sitios de llamada, modelos fantasma de costo cero (`spec def` + `proof { ... }`), certificados (`--emit-cert`), `specs.lock` y fronteras honestas del solver.",
    badges: ["while + forall", "McCarthy ROW", "spec def", "proof", "specs.lock"],
    sections: [
      {
        id: "loops-arrays-recursion-callsites",
        title: "Bucles `while` Verificados, Arrays McCarthy ROW, Recursión y `requires` en Llamadas",
        blocks: [
          {
            type: "concept",
            why: "Los bucles y la recursión pueden ejecutarse millones de veces —o colgarse para siempre—, mientras que escribir `arr[i] = v` debe demostrarse sin pisar `arr[j]` cuando los índices difieren.",
            when: "Anota todo bucle `while` dentro de `verified total def` con `invariant` y `decreases`, añade `decreases` a funciones recursivas verificadas y exige `i != j` al probar no interferencia sobre un mismo array.",
            how: "`dm verify` prueba los bucles por **inducción matemática** (`LoopInvariantInit`, `LoopInvariantPreserve`, `LoopDecreases`), infiere automáticamente `decreases` e invariantes obvios en bucles contador simples (`while i < n` con `i += 1`, preservación de variables no modificadas), modela arrays con McCarthy ROW y verifica cada `requires` en llamadas (`CallRequires`). Si un constructo cae en un nodo opaco (`Opaque`), emite una nota explícita explicando qué expresión fue tratada como desconocida."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Usa siempre `0...i` semiabierto (nunca `0..i` inclusivo) en `forall` de bucles",
            text: "Demantoid usa rangos estilo Ruby en todo el lenguaje ([Sintaxis y Primitivos](#guide/syntax-and-primitives)): `a...b` es **exclusivo / semiabierto** `[a, b)`, mientras que `a..b` y `a..=b` son **inclusivos** `[a, b]`. Al entrar al bucle (`i = 0`), `forall k in 0...0:` es vacuamente cierto porque aún no has inspeccionado elementos. Escribir `0..i` evalúa `0..0` = `[0, 0]`, exigiendo demostrar `arr[0]` antes de leerlo y fallando `LoopInvariantInit`."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch52_loops_arrays.dm — McCarthy ROW, `while` + `forall 0...i`, `decreases` recursivo y `CallRequires`",
            doctest: true,
            verify: true,
            code: "module Ch52LoopsArrays\n\n# 1. McCarthy Read-Over-Write: requiere `i != j` explícito sobre índices del mismo array\nverified total def write_preserves_other(\n  mut arr: FixedArray[Int64, 4],\n  i: Size,\n  j: Size,\n  v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 && i != j\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend\n\n# 2. Bucle `while` inductivo con `forall k in 0...i` semiabierto y `decreases`\nverified total def all_positive?(arr: FixedArray[Int64, 4]) -> ok: Bool\n  ensures ok ==> (forall k in 0...4: arr[k] > 0)\n\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0...i: arr[k] > 0\n    decreases 4 - i\n\n    return false if arr[i] <= 0\n    i += 1\n  end\n  true\nend\n\n# 3. Recursión verificada: `decreases n` prueba 0 <= n - 1 < n; la cota superior evita overflow\nverified total def sum_up_to(n: UInt64) -> res: UInt64\n  requires n <= 1_000\n  ensures  res >= n && res <= n * 1_000\n  decreases n\n\n  if n == 0 then 0 else n + sum_up_to(n - 1) end\nend\n\n# 4. Verificación de `requires` en el sitio de llamada (`CallRequires`)\nverified total def checked_half(x: Int64) -> res: Int64\n  requires 0 <= x <= 1_000\n  ensures  0 <= res <= 500 && res * 2 <= x\n\n  x / 2\nend\n\nverified total def half_of_double(n: Int64) -> res: Int64\n  requires 0 <= n <= 500\n  ensures  0 <= res <= 500\n\n  checked_half(n * 2)\nend",
            caption: "Verificado con `dm verify` (`theorems=17/17, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "p",
            text: "Observa cómo MVS y McCarthy ROW se complementan: MVS garantiza que dos parámetros `mut` distintos nunca hacen aliasing, pero dos índices enteros `i` y `j` sobre el *mismo* array sí pueden coincidir (`i = 0, j = 0`). Si omites `i != j`, escribes `0..i` en lugar de `0...i` o quitas `decreases` en recursión, `dm verify` rechaza el programa al instante con un contraejemplo concreto."
          },
          {
            type: "callout",
            kind: "info",
            title: "La regla del corte inductivo: por qué un bucle con invariante verdadero aún puede fallar tras `end`",
            text: "Tras cerrar un `while`, el verificador **olvida el cuerpo del bucle** y conoce únicamente `invariants && !(condición_del_bucle)`. Por eso tu `invariant` debe ser lo bastante fuerte para implicar `ensures` al terminar (en `all_positive?`, `i <= 4` junto con `!(i < 4)` deduce `i == 4` y convierte `0...i` en `0...4`). Además, toda medida `decreases` debe mantenerse `>= 0` y decrecer estrictamente en cada iteración o llamada recursiva —si puede volverse negativa o estancarse, `dm verify` falla. Los bucles verificados también admiten `break`, `next` y rangos contados `for i in 0...n`."
          }
        ]
      },
      {
        id: "spec-def-and-proof-lemmas",
        title: "Modelos Fantasma (`spec def`) y Lemas Inductivos Comprobados (`proof { ... }`)",
        blocks: [
          {
            type: "concept",
            why: "Los invariantes globales —como «la suma de todos los saldos de un libro mayor nunca cambia durante una transferencia»— abarcan un `Array` entero. Recalcular `.sum` en tiempo de ejecución en cada transacción costaría O(n) CPU.",
            when: "Escribe un `spec def` que devuelva `Int` matemático sin acotar para expresar modelos sobre colecciones (`.sum`, `.count`), e invoca lemas de secuencias dentro de `proof { ... }` para conectar escrituras puntuales con el total global.",
            how: "Tanto `spec def` como `proof { ... }` son **100% código fantasma** borrado antes de generar LLVM IR (0 bytes, 0 ciclos). Crucialmente, `proof { ... }` **nunca** es un atajo `trusted` sin verificar: cada lema genera una obligación `ProofLemma` comprobada por el solver."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch52_spec_proof.dm — Conservación global en ledger (`examples/02_verified_ledger.dm`)",
            doctest: true,
            verify: true,
            code: "module Ch52SpecProof\n\ntype PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\nstruct Ledger\n  accounts: Array[Account]\nend\n\nimpl Ledger\n  # Modelo matemático fantasma sobre `Int` ilimitado (borrado al compilar)\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(\n    i: Size,\n    j: Size,\n    amount: PositiveU64\n  ) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      # `ProofLemma` verificado: prueba límites, `i != j` y deltas exactos (-amount, +amount)\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n\n    Ok(Unit)\n  end\nend",
            caption: "Verificado con `dm verify` (`theorems=3/3, verifier=PASS, tcb_entries=0`). Quitar `requires i != j` o sumar `+amount` a ambas cuentas falla inmediatamente en `ProofLemma` o `Ensures`."
          },
          {
            type: "p",
            text: "Llamar a un `spec def` desde código ejecutable en runtime es un **error de compilación**, ya que el código fantasma se borra por completo antes de generar código máquina. Los lemas `Seq.lemma_*` (como `Seq.lemma_sum_two_updates`) son axiomas de secuencias verificados integrados en el solver, y puedes escribir tus propios helpers `spec def` y bloques `proof { ... }` para guiar invariantes complejos."
          }
        ]
      },
      {
        id: "certificates-specslock-boundaries",
        title: "Certificados (`--emit-cert`), `specs.lock` y Fronteras Honestas del Solver",
        blocks: [
          {
            type: "concept",
            why: "En equipos grandes y flujos asistidos por IA existe el riesgo de *spec gaming*: «arreglar» una prueba fallida debilitando un `ensures` o escondiendo código bajo `trusted`.",
            when: "Emite certificados `.vir.txt` (`--emit-cert`) para auditorías, usa `dm verify --suggest` para recibir cláusulas copiables (`requires`/`decreases`/`invariant`) ante fallos agrupados por causa raíz con `secondary_labels`, y bloquea CI con `dm verify --check-lock specs.lock`.",
            how: "`--lock-specs` calcula el hash SHA-256 canónico de cada contrato, invariante de struct y frontera `trusted`/`extern_spec`. `--check-lock` verifica esa huella **antes** de ejecutar el solver."
          },
          {
            type: "compare",
            leftTitle: "Certificado de verificación (`--emit-cert`)",
            leftLang: "text",
            leftCode: "$ dm verify examples/02_verified_ledger.dm --emit-cert /tmp/certs\nVERIFIED examples/02_verified_ledger.dm\n  (module=VerifiedLedger, theorems=9/9, verifier=PASS, tcb_entries=0)\n\n# /tmp/certs/VerifiedLedger.vir.txt (extracto):\n[PROVED] safe_div_div_safe_0 (division safety, 4 branches)\n[PROVED] compute_fee_exact_cast_0 (exact integer cast bounds, 2 branches)\n[PROVED] Ledger.transfer_by_index!_proof_lemma_0 (4 branches)\n[PROVED] Ledger.transfer_by_index!_ensures_0 (6 branches)\n# Summary: 9/9 proved in 26.34 ms",
            rightTitle: "Compuerta anti-spec-gaming en CI (`specs.lock`)",
            rightLang: "bash",
            rightCode: "# 1. Congelar contratos revisados en specs.lock:\n$ dm verify src/ledger.dm --lock-specs specs/ledger.lock\nLOCKED specs.lock -> specs/ledger.lock (972f56bb...336567)\n\n# 2. Exigir en CI (falla al instante si cambió algún contrato o TCB):\n$ dm verify src/ledger.dm --check-lock specs/ledger.lock\nerror: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: 972f56bb387f9ffec9c00866ec552e0e...\n  actual:   98143cd56c5404c0c90b5cfae6794c10..."
          },
          {
            type: "code",
            lang: "bash",
            title: "Flujo práctico de CLI y CI: `dm verify --suggest` y `--check-lock specs.lock`",
            code: "# Iteración local: imprime cláusulas copiables `requires`/`invariant`/`decreases` para obligaciones fallidas\ndm verify --suggest src/ledger.dm\n\n# Compuerta CI: exige que contratos y TCB coincidan con el lockfile revisado antes de probar todos los teoremas\ndm verify --check-lock specs.lock src/ledger.dm"
          },
          {
            type: "p",
            text: "Cuando una refactorización cambia solo el **cuerpo** de una función verificada sin tocar sus contratos ni sus bloques `trusted`, el hash SHA-256 de `specs.lock` permanece intacto. Si un cambio de especificación es legítimo y aprobado en revisión de código, regenera el lockfile explícitamente con `dm verify src/ledger.dm --lock-specs specs/ledger.lock` y sube el diff del lockfile en el mismo PR."
          },
          {
            type: "h3",
            text: "Fronteras Honestas del Solver: Qué Queda Fuera de `verified total def`"
          },
          {
            type: "p",
            text: "El verificador de Demantoid está diseñado para ser rápido y predecible, no un demostrador interactivo imprevisible. Conocer sus límites exactos te permite estructurar núcleos verificados limpios:"
          },
          {
            type: "table",
            caption: "Qué demuestra `demantoid-verify` de forma nativa vs. qué debe permanecer en `def` normal",
            headers: ["Construcción / Dominio", "Soporte en verificador", "Patrón recomendado"],
            rows: [
              ["Enteros exactos (`Int8..128`, `UInt8..128`, `Size`, `Int` fantasma), LIA + GMI, `/` y `%`, `.to_u64_exact`", "**Nativo completo**", "Núcleo ideal para finanzas, tamaños, framing, calendarios e índices."],
              ["Bitwise (`&`, `|`, `^`, `<<`, `>>`), máscaras y alineamiento potencia de 2", "**Nativo completo**", "Ideal para registros MMIO, cabeceras de paquetes y bitfields."],
              ["Structs MVS, `invariant` directos/anidados, `FixedArray`/`Array`/`Bytes` (McCarthy ROW), `GpuSlice` (`GpuBoundsSafe`)", "**Nativo completo**", "Usa `i != j` en índices del mismo array y `return if i >= n` en kernels GPU."],
              ["`if`/`elsif`, `match`/`case` (Or, Range, ADTs), `while` (`invariant`/`decreases`/`forall 0...i`), `decreases` recursivo, `spec def` + `proof`", "**Nativo completo**", "Usa siempre `0...i` semiabierto en `forall` y acota resultados recursivos contra overflow."],
              ["Multiplicación entera no lineal (`x * y` con dos variables libres) y timeout / respaldo `Opaque`", "**Parcial / Respaldo `Opaque`**", "Combinaciones lineales (`k * x`) y divisores constantes se prueban nativamente; si una expresión no lineal o demasiado compleja cae en `Opaque` (con nota diagnóstica explícita), acota rangos o factoriza con helpers/lemas."],
              ["Flotantes IEEE-754 (`Float16`/`BFloat16`/`Float32`/`Float64`)", "**Cómputo permitido; redondeo fuera del SMT**", "El cálculo flotante está permitido dentro de `verified` y `verified gpu kernel def` ([Capítulo 5.4](#guide/gpu-compute-and-ml)) siempre que los predicados de contrato restrinjan enteros, tamaños y límites."],
              ["Operaciones de `String`/`StrView` en heap (regex, JSON, formato) e I/O", "**Opaco (fuera de `verified`)**", "Parsea texto externo una vez en la frontera hacia tipos refinados y pásalos a `verified total def`."],
              ["Bucles `while` sin anotaciones o recursión sin cota", "**Rechazado en `verified total`**", "Añade `invariant` + `decreases`, o deja bucles de eventos/I/O en `def` normal."],
              ["FFI en C (`extern_spec`) y bloques `trusted`", "**Frontera axiomática (TCB)**", "Encapsula en structs RAII mínimos y audita con `dm audit` ([FFI en C y Auditoría](#guide/c-ffi-and-audit))."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `invariant forall k in 0..i: arr[k] > 0` falla `LoopInvariantInit` en `i = 0`, mientras que `0...i` pasa?",
        options: [
          "`..` está prohibido dentro de bucles `while`",
          "`0..0` es inclusivo (`[0, 0]`) y exige demostrar `arr[0] > 0` antes de inspeccionarlo, mientras que `0...0` es el rango semiabierto vacío `[0, 0)`",
          "`0...i` omite la comprobación de iniciación",
          "`0..i` solo funciona en arrays de `UInt64`"
        ],
        answerIndex: 1,
        explanation:
          "En los rangos estilo Ruby de Demantoid, `0...i` es semiabierto `[0, i)` y `0..i` es inclusivo `[0, i]`. En `i = 0`, `0...0` está vacío (vacuamente cierto)."
      },
      {
        question: "Según el axioma Read-Over-Write de McCarthy, ¿por qué `write_preserves_other(mut arr, i, j, v)` necesita `i != j` para probar `ensures res == old(arr[j])`?",
        options: [
          "Porque `FixedArray` vive en el heap",
          "Porque dos índices enteros sobre el mismo array pueden ser iguales (`i == j`), caso en el que `select(store(arr, i, v), j)` devuelve `v` y no `old(arr[j])`",
          "Porque MVS no aplica a arrays",
          "Porque `j` siempre debe ser mayor que `i`"
        ],
        answerIndex: 1,
        explanation:
          "MVS impide el aliasing entre parámetros `mut` distintos, no entre índices enteros iguales sobre el mismo array. Sin `i != j`, el solver entrega `i = 0, j = 0`."
      },
      {
        question: "¿Qué ocurre si se invoca `proof { Seq.lemma_sum_two_updates(...) }` en un método que omitió `requires i != j`?",
        options: [
          "Confía silenciosamente en el lema como si fuera `trusted`",
          "`dm verify` rechaza el método con un fallo `ProofLemma` y un contraejemplo concreto (`i = 0, j = 0`)",
          "Compila y verifica `i != j` en tiempo de ejecución",
          "Solo falla si se pasa `--emit-cert`"
        ],
        answerIndex: 1,
        explanation:
          "`proof { ... }` nunca es un `trusted` disfrazado: el solver comprueba todas las hipótesis del lema (`ProofLemma`) antes de otorgar su conclusión, y borra el bloque al compilar."
      },
      {
        question: "¿Contra qué protege `dm verify src/ledger.dm --check-lock specs/ledger.lock` en CI?",
        options: [
          "Contra tiempos de compilación lentos",
          "Contra *spec gaming* o deriva accidental, verificando el hash SHA-256 canónico de todos los contratos, invariantes y fronteras TCB antes de probar",
          "Contra pases faltantes de LLVM 23",
          "Contra errores de redondeo flotante"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` fija la huella SHA-256 de cada contrato y entrada `trusted`/`extern_spec` para que ni un desarrollador ni un agente de IA pueda debilitar especificaciones silenciosamente."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 5.3: OPTIMIZACIÓN GUIADA POR PRUEBAS EN LLVM 23
  // ===========================================================================
  {
    slug: "llvm-proof-optimization",
    part: "bloque-5",
    number: "5.3",
    title: "Optimización Guiada por Pruebas en LLVM 23, LTO, PGO y `--opt-report`",
    shortTitle: "Optimización LLVM 23",
    level: "Avanzado",
    readMinutes: 18,
    cardSummary:
      "Descubre cómo contratos demostrados, MVS `mut` y `no_alloc` se traducen de forma segura a `@llvm.assume`, `range(...)`, `nsw`/`nuw`, `noalias`, `willreturn`, LTO y PGO en LLVM 23.",
    summary:
      "Cómo Demantoid convierte pruebas formales en código máquina más rápido: el pipeline interactivo del compilador, la matriz de optimizaciones en LLVM 23 con guardas de solidez (`@llvm.assume`, `range`, `nsw`/`nuw`, `noalias`, `willreturn`, `nounwind`, `memory(none|read)`, `nofree`, `captures(none)`), comparativa real `.dm` → LLVM IR y todos los flags incluyendo `--lto`, `--rt-lto`, `--pgo-gen`/`--pgo-use`, `--auto-parallel` y `--opt-report`.",
    badges: ["LLVM 23", "@llvm.assume", "LTO / --rt-lto", "PGO", "--opt-report"],
    sections: [
      {
        id: "proof-to-llvm-pipeline",
        title: "El Pipeline Guiado por Pruebas hacia LLVM 23",
        blocks: [
          {
            type: "concept",
            why: "En lenguajes convencionales, añadir contratos y validaciones frena el programa. En Demantoid la relación se invierte: **cada hecho demostrado por `dm verify`, MVS y `no_alloc` se entrega con solidez a LLVM 23, eliminando chequeos y generando código máquina más compacto y rápido**.",
            when: "Itera localmente con `dm run` (`-O1`, contratos en runtime activos); compila releases con `dm build --verified -O3` para elidir automáticamente chequeos ya demostrados y emitir metadatos IR completos.",
            how: "`demantoid-opt` ejecuta plegado de constantes/rangos y análisis interprocedural de pureza, `demantoid-codegen-llvm` emite `@llvm.assume`, `range(...)`, `nsw`/`nuw` y atributos de puntero seguros, y LLVM 23 + LTO/PGO baja todo a código nativo."
          },
          {
            type: "pipeline",
            title: "Pipeline interactivo: De contratos `.dm` verificados a binario nativo LLVM 23"
          },
          {
            type: "p",
            text: "Al compilar con `dm build --verified -O2` (o `-O3` / `-Ofast`), tres motores se encadenan en secuencia: (1) `demantoid-verify` demuestra cada obligación y activa `contracts=false` para eliminar chequeos redundantes; (2) `demantoid-opt` ejecuta hasta 3 rondas de punto fijo en AST más análisis paralelo del grafo de llamadas (`memory(none|read)`, `willreturn`, `nofree`, `nosync`, `IntRangeBound`); y (3) `demantoid-codegen-llvm` genera LLVM 23 IR para `opt`, LTO y `lld`."
          }
        ]
      },
      {
        id: "llvm-optimization-matrix",
        title: "Matriz de Optimizaciones LLVM 23 con Guardas de Solidez",
        blocks: [
          {
            type: "p",
            text: "Cada atributo e intrínseco emitido por `demantoid-codegen-llvm` está protegido por una condición estricta de solidez (*soundness*) para que el código no verificado o `trusted` jamás introduzca Undefined Behavior (UB):"
          },
          {
            type: "table",
            caption: "Cómo bajan las garantías de Demantoid a LLVM 23 IR y qué pases desbloquean",
            headers: ["Garantía en Demantoid", "Emisión en LLVM 23 IR", "Condición de solidez", "Pases desbloqueados"],
            rows: [
              ["`requires` verificados e `invariant` de struct", "`call void @llvm.assume(i1 ...)` al entrar", "`--verified` (o `--no-runtime-contracts`) en `-O2`+, no `trusted`, `is_safe_assume_expr` sin efectos", "Eliminación de ramas muertas, CVP y elisión de *bounds checks*."],
              ["Refinamientos `where` y `ensures` de callees/`extern_spec`", "`noundef range(iN lo, hi)` + `@llvm.assume` + plegado AST", "Contrato demostrado, parámetro sin mutar, intervalo no vacío/lleno (`lo != hi`)", "`InstCombine`, `IPSCCP`, propagación de rangos entre funciones."],
              ["Rangos sin overflow demostrados (`IntRangeBound`)", "`add`/`sub`/`mul nsw`/`nuw` y `getelementptr inbounds`", "Verificación exacta en `i128` contra cotas del tipo destino", "SCEV, *strength reduction* y direccionamiento óptimo."],
              ["MVS `mut`, `Borrow`, `%self`", "`noalias`, `readonly`, `nonnull dereferenceable(N) align A`, `captures(none)`", "Exclusividad mutable MVS + análisis interprocedural de escape/aliasing", "SROA, promoción a registros y vectorización SIMD sin chequeos de alias."],
              ["`verified total def`", "`willreturn nounwind` (y `mustprogress`)", "Bucles/recursión acotados (`decreases`) y sin contratos abortivos en runtime", "Eliminación de llamadas muertas, LICM y fusión de bucles."],
              ["Pureza interprocedural + `no_alloc`", "`memory(none)`, `memory(read)`, `nofree`, `nosync`", "Punto fijo transitivo en el grafo de llamadas (sin escrituras globales, frees ni atómicos/ARC)", "CSE, GVN, *hoisting* fuera de bucles y caché en registros."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Cero UB en código no verificado o `trusted`",
            text: "`demantoid-codegen-llvm` nunca emite `@llvm.assume`, `range(...)` ni `nsw`/`nuw` derivados de contratos en funciones sin `verified`, en funciones `trusted` o cuando `--runtime-contracts` está activo. Además, los mutadores ARC integrados (`<<`, `push!*`, `clone`) desactivan `nosync` para que `-O3` jamás rompa atómicos entre hilos."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Solidez en fronteras no verificadas, C FFI y contratos `trusted`/`extern_spec`",
            text: "Bajo `--verified -O3`, los chequeos en runtime se eliden y los `requires` pasan a `@llvm.assume`: si código no verificado o un llamador en C viola un `requires`, entregar una suposición falsa a LLVM provoca **Undefined Behavior (UB)**. Valida siempre las entradas externas en la frontera pública (p. ej. `Type.try_new`) o conserva `--runtime-contracts` (`--contracts=always`) cuando llamadores no confiables invoquen funciones verificadas directamente. De igual modo, un `ensures` falso dentro de `trusted` o `extern_spec` puede inyectar hechos inválidos (`@llvm.assume` / `range(...)`) — motivo por el cual `dm audit --strict-ffi` y `specs.lock` aíslan cada entrada TCB para revisión obligatoria."
          }
        ]
      },
      {
        id: "real-dm-to-llvm-ir",
        title: "Comparativa Real: Código `.dm` → LLVM 23 IR",
        blocks: [
          {
            type: "p",
            text: "Compila el siguiente módulo autónomo `no_alloc` con `dm build --verified -O3 --emit-llvm` e inspecciona el LLVM 23 IR exacto emitido para `charge_fee!` y `add_bounded`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch53_fast_finance.dm — Módulo autónomo `no_alloc` + `verified total`",
            doctest: true,
            verify: true,
            code: "module FastFinance\n  no_alloc\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Wallet\n  balance: UInt64\n  fees_paid: UInt64\nend\n\npub verified total def charge_fee!(\n  mut w: Wallet,\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> res: UInt64\n  requires amount <= 1_000_000_000\n  requires w.balance >= amount\n  requires w.fees_paid <= 1_000_000_000\n  ensures  res <= amount\n\n  fee = (amount * bps) / 10_000\n  w.balance   -= fee\n  w.fees_paid += fee\n  fee\nend\n\npub verified total def add_bounded(\n  a: UInt64 where a <= 1_000_000,\n  b: UInt64 where b <= 1_000_000\n) -> res: UInt64 where res <= 2_000_000\n  a + b\nend",
            caption: "Verificado con `dm verify` (`theorems=5/5, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "compare",
            leftTitle: "Garantías `.dm` clave en `FastFinance`",
            leftLang: "dm",
            leftCode: "# MVS `mut w: Wallet` + `no_alloc`\n#   -> ptr noalias nofree noundef nonnull\n#      align 8 captures(none) dereferenceable(16)\n#\n# `amount: PositiveU64` + `requires amount <= 1_000_000_000`\n#   -> i64 noundef range(i64 1, 1000000001)\n#\n# `bps: BasisPoints` (<= 10_000)\n#   -> i64 noundef range(i64 0, 10001)\n#\n# `requires w.balance >= amount`\n#   -> tail call void @llvm.assume(i1 %t7)\n#\n# `add_bounded` pura + total + acotada\n#   -> memory(none) willreturn nounwind\n#      una sola instrucción `add nuw nsw`",
            rightTitle: "LLVM 23 IR real (`dm build --verified -O3 --emit-llvm`)",
            rightLang: "llvm",
            rightCode: "define noundef range(i64 0, 1000000001) i64 @dm_fn_charge_fee_bang(\n  ptr noalias nofree noundef nonnull align 8\n      captures(none) dereferenceable(16) %arg_w,\n  i64 noundef range(i64 1, 1000000001) %arg_amount,\n  i64 noundef range(i64 0, 10001) %arg_bps\n) local_unnamed_addr #0 {\nentry:\n  %t5 = load i64, ptr %arg_w, align 8\n  %t7 = icmp uge i64 %t5, %arg_amount\n  tail call void @llvm.assume(i1 %t7)\n  %t8 = getelementptr inbounds nuw i8, ptr %arg_w, i64 8\n  %t9 = load i64, ptr %t8, align 8\n  %t10 = icmp ult i64 %t9, 1000000001\n  tail call void @llvm.assume(i1 %t10)\n  %t17 = mul nuw nsw i64 %arg_bps, %arg_amount\n  %t18 = udiv i64 %t17, 10000\n  %t23 = sub i64 %t5, %t18\n  store i64 %t23, ptr %arg_w, align 8\n  %t27 = add nuw nsw i64 %t9, %t18\n  store i64 %t27, ptr %t8, align 8\n  ret i64 %t18\n}\n\n; Attrs: alwaysinline mustprogress nofree norecurse\n;        nosync nounwind willreturn memory(none)\ndefine noundef range(i64 0, 2000001) i64 @dm_fn_add_bounded(\n  i64 noundef range(i64 0, 1000001) %arg_a,\n  i64 noundef range(i64 0, 1000001) %arg_b\n) local_unnamed_addr #2 {\nentry:\n  %t37 = add nuw nsw i64 %arg_b, %arg_a\n  ret i64 %t37\n}"
          }
        ]
      },
      {
        id: "build-flags-lto-pgo-opt-report",
        title: "Niveles de Optimización, LTO/`--rt-lto`, PGO, `--auto-parallel` y `--opt-report`",
        blocks: [
          {
            type: "table",
            caption: "Flags completos de optimización, LTO, PGO e inspección en `dm build`",
            headers: ["Flag", "Comportamiento exacto"],
            rows: [
              ["`-O0`, `-O1`, `-O2`, `-O3`, `-Os`, `-Oz`, `-Ofast`", "`-O1` es el valor por defecto de `dm run`; `-O2` (thin LTO) de `dm build`; `-O3` activa full LTO + auto-parallel POSIX; `-Os`/`-Oz` optimizan tamaño; `-Ofast` añade `--fast-math` (permite reasociación FP y asume ausencia de `NaN`/`Inf`, así que nunca lo uses donde se requiera reproducibilidad estricta IEEE-754 o propagación de `NaN`)."],
              ["`--verified`", "Ejecuta `demantoid-verify` antes de generar código (aborta si falla algún teorema) y elide automáticamente chequeos de contratos en runtime a partir de `-O2`."],
              ["`--runtime-contracts` / `--no-runtime-contracts`", "Alias abreviados de `--contracts=always` y `--contracts=off` (junto con `--contracts=debug`): fuerzan conservar o eliminar los chequeos en runtime anulando el valor por defecto de `--verified`."],
              ["`--lto none|thin|full`", "Selecciona *Link-Time Optimization* entre módulos Demantoid compilados."],
              ["`--rt-lto`", "Habilita LTO multi-lenguaje con el bitcode de `demantoid-rt` para inline directo de helpers calientes del runtime en código de usuario."],
              ["`--pgo-gen` / `--pgo-use <profile>`", "Optimización Guiada por Perfil en dos fases: instrumenta un binario de entrenamiento (`--pgo-gen`), fusiona con `llvm-profdata` y recompila (`--pgo-use`) con pesos reales de ramas."],
              ["`--auto-parallel` / `--no-auto-parallel` / `--par-threshold <n>`", "Paraleliza bucles puros de reducción `Int64` y `Float64` (`+=`/`*=`, paso `+1`) sobre pthreads cuando las iteraciones son `>= n` (por defecto `262144`)."],
              ["`--opt-report`", "Imprime conteos exactos de plegado AST, pureza/aliasing, `@llvm.assume`/`range`/`nsw`/`nuw` emitidos y reducción de líneas de IR."],
              ["`--emit-llvm <f.ll>` / `--emit-llvm-unopt <f.ll>` / `--emit-asm <f.s>` / `--emit-bc <f.bc>`", "Guarda el IR optimizado, el IR previo a `opt`, ensamblador nativo o bitcode LLVM para inspección."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Flujo de producción con PGO + `--rt-lto` + `--opt-report`",
            code: "# 1. Inspeccionar optimizaciones guiadas por pruebas directamente:\ndm build --verified -O3 --lto full --rt-lto --opt-report src/main.dm -o bin/app\n\n# 2. Compilación PGO en dos etapas para rendimiento máximo:\ndm build --verified -O3 --pgo-gen src/main.dm -o bin/app_pgo\nLLVM_PROFILE_FILE=default.profraw ./bin/app_pgo --workload train\nllvm-profdata merge -o app.profdata default.profraw\ndm build --verified -O3 --lto full --rt-lto --pgo-use app.profdata src/main.dm -o bin/app"
          },
          {
            type: "code",
            lang: "text",
            title: "Extracto real de `--opt-report` (`dm build programs/02_verified_bank_and_math.dm --verified -O3 --opt-report`)",
            code: "VERIFIED programs/02_verified_bank_and_math.dm (4/4 theorems proved by native Demantoid verifier)\nBUILT programs/02_verified_bank_and_math.dm -> bin/bank (target=x86_64-pc-linux-gnu, opt=-O3, lto=full)\n=== Demantoid Optimization Report ===\n  Flags:                       fast-math=false, auto-parallel=true (threshold=262144), contracts=false\n  Dead fns eliminated:         62\n  Pure fns (memory(none)):     12  |  ReadOnly (memory(read)): 52  |  WillReturn: 59\n  NoFree fns:                  72  |  NoSync fns:              77  |  NoAlias params: 2\n  Assumes emitted:             29 (Refinements: 2, Callee ensures: 18)\n  Range attrs emitted:         7   |  Proven nsw/nuw ops:      5\n  LLVM IR lines:               2461 -> 1190 (-51.6%)   |   Timing: total=64ms"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Combínalo con SIMD portable y `dm bench`",
            text: "Para vectorización explícita en CPU (`Vec[T, N]`, `dispatch cpu`, `#[multiversion]`), consulta [SIMD y Dispatch CPU](#guide/simd-and-cpu-dispatch). Para medir `-O0`, `-O2`, `-O3` y `-Ofast` empíricamente, usa `dm bench` ([Tooling, Bench y LSP](#guide/tooling-bench-fmt-lsp))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué sucede con los chequeos de contratos en runtime al compilar con `dm build --verified -O3 app.dm` (sin `--runtime-contracts`)?",
        options: [
          "Permanecen activos en tiempo de ejecución por seguridad",
          "Tras pasar `demantoid-verify`, los chequeos redundantes se eliden (`contracts=false`) y los hechos demostrados bajan a `@llvm.assume`, `range(...)` y `nsw`/`nuw`",
          "Solo se eliminan dentro de módulos `no_alloc`",
          "Se convierten en advertencias por stderr"
        ],
        answerIndex: 1,
        explanation:
          "Desde `-O2` en adelante, `--verified` ejecuta primero el verificador y activa automáticamente `contracts=false` para desbloquear todas las optimizaciones guiadas por pruebas."
      },
      {
        question: "¿Qué atributos LLVM 23 se emiten para `mut w: Wallet` (16 bytes, alineamiento 8) dentro de una función verificada `no_alloc`?",
        options: [
          "`ptr %arg_w` sin atributos",
          "`ptr noalias nofree noundef nonnull align 8 captures(none) dereferenceable(16) %arg_w`",
          "`ptr volatile readnone %arg_w`",
          "`ptr byval %arg_w`"
        ],
        answerIndex: 1,
        explanation:
          "La exclusividad mutable MVS aporta `noalias`, `nonnull`, `dereferenceable(16)` y `align 8`; el análisis de escape aporta `captures(none)`; y `no_alloc` añade `nofree`."
      },
      {
        question: "¿Cuál es la diferencia entre `--lto full` y `--rt-lto` en `dm build`?",
        options: [
          "`--rt-lto` desactiva la optimización en tiempo de enlace",
          "`--lto full` enlaza con LTO los módulos Demantoid, mientras que `--rt-lto` además aplica LTO multi-lenguaje sobre el bitcode del runtime `demantoid-rt`",
          "`--rt-lto` solo funciona en ARM64",
          "Son alias idénticos"
        ],
        answerIndex: 1,
        explanation:
          "`--rt-lto` integra el bitcode de `demantoid-rt` en la unidad LTO para que los helpers críticos del runtime puedan hacerse inline directamente en funciones Demantoid."
      },
      {
        question: "¿Por qué `demantoid-codegen-llvm` se niega a emitir `@llvm.assume` en funciones `trusted` o no verificadas?",
        options: [
          "Porque LLVM 23 no soporta `@llvm.assume` con punteros",
          "Para preservar solidez estricta: entregar una suposición no demostrada a LLVM puede introducir Undefined Behavior (UB)",
          "Porque las funciones `trusted` no aceptan enteros",
          "Porque `@llvm.assume` solo existe en `-O0`"
        ],
        answerIndex: 1,
        explanation:
          "Un `@llvm.assume` falso es UB inmediato en LLVM. Demantoid solo emite assumes cuando el predicado está demostrado matemáticamente por `demantoid-verify` y pasa `is_safe_assume_expr`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 5.4: CÓMPUTO GPU AGNÓSTICO, OCP FP8/FP4 Y std.ml
  // ===========================================================================
  {
    slug: "gpu-compute-and-ml",
    part: "bloque-5",
    number: "5.4",
    title: "Cómputo GPU Agnóstico, OCP FP8/FP4 y `std.ml`",
    shortTitle: "GPU y ML",
    level: "Avanzado",
    readMinutes: 18,
    cardSummary:
      "Compila un único `verified gpu kernel def` vía LLVM 23 a NVIDIA PTX, AMD AMDGCN, Intel SPIR-V y fallback CPU sin SDKs propietarios, con pruebas de VRAM, OCP FP8/FP4 y `std.ml`.",
    summary:
      "El stack GPU agnóstico de Demantoid: compilación LLVM 23 sin SDKs propietarios (PTX, AMDGCN, SPIR-V y fallback CPU vía `dlopen`), `verified gpu kernel def` con pruebas automáticas `GpuBoundsSafe`, `GpuSlice[T]`, `Gpu.launch`/`Gpu.launch_grid`, `fast_math do`, buffers RAII `GpuBufF32`/`GpuBufI32`, `dispatch gpu` solo por capacidades, flotantes sub-byte OCP (`Float8E4M3`, `Float8E5M2`, `Float4E2M1`, `Float4x2`) y primitivas LLM en `std.ml`.",
    badges: ["LLVM 23 GPU", "Cero SDKs", "GpuBoundsSafe", "FP8 / FP4", "std.ml"],
    sections: [
      {
        id: "single-source-zero-sdk-gpu",
        title: "Compilación GPU de Fuente Única en LLVM 23 con Cero SDKs Propietarios",
        blocks: [
          {
            type: "concept",
            why: "La programación GPU tradicional ata el código a un dialecto propietario (CUDA, HIP, SYCL), exige gigabytes de toolkits al compilar (`nvcc`, `hipcc`, `icpx`) y corrompe VRAM en silencio ante lecturas fuera de rango.",
            when: "Escribe `verified gpu kernel def` para kernels paralelos a medida, o llama directamente a `std.ml` para activaciones de transformers, normas, matmul, RoPE, AdamW y cuantización FP8/FP4.",
            how: "LLVM 23 compila cada kernel `.dm` directamente a `nvptx64-nvidia-cuda` (PTX), `amdgcn-amd-amdhsa` (AMDGCN), `spirv64-unknown-unknown` (SPIR-V) y un thunk de CPU. En runtime, `demantoid-rt` detecta el driver instalado vía `dlopen` (`libcuda.so.1`, `libamdhip64.so`, `libze_loader.so.1`) o cae limpiamente a CPU (`DEMANTOID_GPU_BACKEND=cpu` en CI)."
          },
          {
            type: "table",
            caption: "Backends emitidos automáticamente desde un solo archivo `.dm` (cero SDKs al compilar)",
            headers: ["Destino", "Triple LLVM 23", "Detección en runtime (`dlopen`)", "SDK en compilación"],
            rows: [
              ["GPUs NVIDIA", "`nvptx64-nvidia-cuda` (PTX)", "`libcuda.so.1`", "**Ninguno** (sin `nvcc` / CUDA Toolkit)"],
              ["GPUs AMD", "`amdgcn-amd-amdhsa` (AMDGCN)", "`libamdhip64.so`", "**Ninguno** (sin `hipcc` / ROCm SDK)"],
              ["GPUs Intel", "`spirv64-unknown-unknown` (SPIR-V)", "`libze_loader.so.1`", "**Ninguno** (sin `icpx` / oneAPI)"],
              ["Fallback CPU / CI", "Host nativo (`x86_64` / `arm64`)", "`demantoid-rt` integrado", "**Ninguno** (`DEMANTOID_GPU_BACKEND=cpu`)"]
            ]
          },
          {
            type: "p",
            text: "Si hay varios drivers o dispositivos en el sistema, `demantoid-rt` selecciona automáticamente por prioridad —NVIDIA CUDA (`libcuda.so.1`) → AMD ROCm (`libamdhip64.so`) → Intel Level Zero / SPIR-V (`libze_loader.so.1`) → fallback CPU— y `DEMANTOID_GPU_BACKEND=cpu` permite forzar el ejecutor CPU determinista en cualquier momento. Dentro de `gpu kernel def`, las asignaciones en heap y la E/S del host (`puts`, archivos, sockets) están prohibidas, y las características exclusivas de GPU como `shared_mem` o `subgroup_shuffle` se protegen mediante `dispatch gpu` (cayendo limpiamente a la rama `else` en CPU)."
          },
          {
            type: "callout",
            kind: "info",
            title: "Matemática de dispositivo autocontenida (cero `libdevice` ni OCML)",
            text: "Dentro de `gpu kernel def`, `no_alloc` se impone implícitamente y las funciones trascendentes como `.exp` y `.tanh` bajan a IR LLVM IEEE-754 autocontenido, sin depender de bitcodes propietarios de ningún fabricante."
          }
        ]
      },
      {
        id: "verified-gpu-kernels-and-dispatch",
        title: "`verified gpu kernel def`, `GpuBoundsSafe`, RAII `GpuBuf` y `dispatch gpu` por Capacidades",
        blocks: [
          {
            type: "concept",
            why: "Olvidar un solo `return if i >= n` en un kernel GPU corrompe tensores vecinos o tumba el driver, mientras que `#ifdef CUDA` encierra tu arquitectura a un único fabricante.",
            when: "Marca los kernels como `verified gpu kernel def`, pasa `GpuSlice[T]` (`readonly` / `mut` → `noalias`), gestiona VRAM con buffers RAII `GpuBufF32`/`GpuBufI32` y ramifica según capacidades reales mediante `dispatch gpu`.",
            how: "`dm verify` inyecta axiomas simbólicos de hilos GPU (`gpu.id >= 0`, `0 <= thread_id < block_dim`, `0 <= lane_id < subgroup_size`) y demuestra `GpuBoundsSafe` (`0 <= idx < slice.len`) en cada acceso a `GpuSlice`, incluso dentro de `fast_math do`. `Gpu.launch` calcula la rejilla 1D (256 hilos/bloque), mientras `Gpu.launch_grid(kernel, grid_x, block_x, ...)` ofrece control explícito."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_gpu_saxpy.dm — Kernel SAXPY verificado, `dispatch gpu` por capacidades y `GpuBufF32` RAII",
            doctest: true,
            verify: true,
            code: "module Ch54GpuSaxpy\n\nimport std.gpu\n\nverified gpu kernel def vec_saxpy(\n  alpha: Float32,\n  x: GpuSlice[Float32],\n  y: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    out[i] = alpha * x[i] + y[i]\n  end\nend\n\ndef main -> Int64\n  # Dispatch solo por capacidades: ¡los nombres de fabricante (`cuda`, `rocm`, `intel`) son error de compilación!\n  tier = dispatch gpu\n    when cap(\"matrix_fp4\") then \"FP4 Matrix Engine\"\n    when cap(\"matrix_fp8\") then \"FP8 Matrix Engine\"\n    when cap(\"matrix_bf16\", \"subgroup_shuffle\") then \"BF16 Matrix + Subgroup\"\n    when cap(\"hardware_gpu\") then \"Portable Hardware GPU\"\n    else \"Host CPU SIMD Fallback\"\n  end\n\n  d_x   = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y   = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  d_out = GpuBufF32.zeros(4)\n\n  Gpu.launch(vec_saxpy, 4, 2.0_f32, d_x, d_y, d_out, 4)\n  res = d_out.to_array\n  puts \"tier=#{tier} backend=#{gpu.backend_name} res[0]=#{res[0]}\"\n  0\nend  # d_x, d_y, d_out liberan VRAM determinísticamente vía impl Drop",
            caption: "Verificado con `dm verify` (`GpuBoundsSafe` demostrado estáticamente). Quitar `return if i >= n` falla al instante con contraejemplo `n = 0, i = 0`."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Por qué los nombres de fabricante se rechazan estáticamente en `dispatch gpu`",
            text: "Escribir `when cap(\"cuda\")`, `when cap(\"rocm\")`, `when cap(\"nvidia\")`, `when cap(\"amd\")` o `when cap(\"intel\")` es un **error de compilación en `dm check`**. Despachar únicamente por capacidades canónicas (`f16`, `bf16`, `fp8`, `fp4`, `matrix_f16`, `matrix_bf16`, `matrix_fp8`, `matrix_fp4`, `subgroup_shuffle`, `shared_mem`, `async_copy`, `atomics_f32`, `hardware_gpu`) garantiza que tu código se acelere en cualquier GPU actual o futura que implemente la característica."
          },
          {
            type: "callout",
            kind: "info",
            title: "Semántica de `fast_math do`, límites del host, VRAM OOM y carreras entre hilos GPU",
            text: "`fast_math do ... end` emite banderas LLVM fast-math (`nnan ninf reassoc contract` / fusión FMA): omítelo si las entradas pueden contener `NaN`/`Inf` o exigen reproducibilidad estricta IEEE-754. En el lanzamiento, `Gpu.launch` valida los límites de buffers del host y errores de VRAM OOM y sincroniza antes de `to_array`; pasa siempre buffers distintos para entradas y `mut out` (nunca hagas aliasing entre `d_x` y `d_out`). Recuerda también que `GpuBoundsSafe` demuestra seguridad de **límites de memoria**, mientras que evitar carreras de escritura entre hilos GPU (asegurando que cada hilo escriba en un índice único como `out[gid]`) sigue siendo responsabilidad del autor del kernel."
          }
        ]
      },
      {
        id: "ocp-fp8-fp4-and-std-ml",
        title: "Tipos Nativos OCP FP8/FP4 y Primitivas LLM Verificadas en `std.ml`",
        blocks: [
          {
            type: "p",
            text: "Junto a `Float16` (`_f16`) y `BFloat16` (`_bf16`), Demantoid incluye tipos primitivos **OCP Microscaling FP8 y FP4** que funcionan igual en cualquier GPU y CPU, reduciendo el ancho de banda de pesos LLM entre 4× y 8× respecto a `Float32`:"
          },
          {
            type: "table",
            caption: "Tipos flotantes sub-byte OCP nativos en Demantoid",
            headers: ["Tipo (Alias)", "Literal / Constructor", "Tamaño", "Formato y rango dinámico"],
            rows: [
              ["`Float8E4M3` (`F8E4M3`, `FP8`)", "`1.5_f8`, `_f8e4m3`", "1 byte", "OCP E4M3FN (1s · 4e bias=7 · 3m), máx ±448.0, NaN=`0x7F`/`0xFF`."],
              ["`Float8E5M2` (`F8E5M2`)", "`2.5_f8e5m2`", "1 byte", "OCP E5M2 (1s · 5e bias=15 · 2m), máx ±57,344.0, IEEE Inf/NaN."],
              ["`Float4E2M1` (`F4E2M1`, `FP4`)", "`1.5_f4`, `_f4e2m1`", "1 byte (4b bajos)", "OCP MXFP4 E2M1: 16 valores exactos `±{0, 0.5, 1, 1.5, 2, 3, 4, 6}`."],
              ["`Float4x2` (`FP4x2`)", "`Float4x2.pack(lo, hi)`", "1 byte (2 pesos)", "Dos nibbles `Float4E2M1` empaquetados (`.lo`, `.hi`, `.to_u8`): 8× menor que `Float32`."]
            ]
          },
          {
            type: "p",
            text: "Sobre `std.gpu`, `std.ml` ofrece **27 teoremas verificados formalmente** con primitivas LLM listas para producción: activaciones (`silu`, `gelu`, `relu`, `relu2`, `quick_gelu`, `swiglu`, `geglu`, `softcap`), bloques transformer (`matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax`, `gqa_kv_head`), `adamw_step!` y cuantización FP8/FP4 (`quantize_fp8_e4m3`, `quantize_fp4x2`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_ml_fp8.dm — Bloques LLM verificados en `std.ml` + OCP FP8/FP4 (basado en `examples/gpu_llm_demo.dm`)",
            doctest: true,
            code: "module Ch54MlFp8\n\nimport std.gpu\nimport std.ml\n\ndef main -> Int64\n  gate = [1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32]\n  up   = [2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32]\n  ffn  = ml.swiglu(gate, up)\n  normed = ml.rms_norm([3.0_f32, 4.0_f32], [1.0_f32, 1.0_f32])\n  mm     = ml.matmul([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32], [5.0_f32, 6.0_f32, 7.0_f32, 8.0_f32], 2, 2, 2)\n  probs  = ml.softmax([1.0_f32, 2.0_f32, 3.0_f32])\n  kv     = ml.gqa_kv_head(5, 8, 2)\n\n  f8: Float8E4M3    = 1.5_f8\n  f8_e5: Float8E5M2 = 2.5_f8e5m2\n  p4: Float4x2      = Float4x2.pack(1.5_f4, -4.0_f4)\n\n  puts \"ffn[0]=#{ffn[0]} rms[0]=#{normed[0]} mm[0]=#{mm[0]} top=#{ml.argmax(probs)} kv=#{kv} fp8=#{f8} e5=#{f8_e5} fp4=(#{p4.lo}, #{p4.hi})\"\n  0\nend"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_quant_dispatch.dm — Respaldo por capacidades `dispatch gpu` + cuantización `Float8E4M3` / `Float4x2`",
            doctest: true,
            code: "module Ch54QuantDispatchDemo\n\nimport std.gpu\nimport std.ml\n\ndef select_weight_format -> StrView\n  dispatch gpu\n    when cap(\"matrix_fp4\") then \"fp4x2\"\n    when cap(\"matrix_fp8\") then \"fp8_e4m3\"\n    else \"fp32_fallback\"\n  end\nend\n\ndef main -> Int64\n  weights = [1.5_f32, -2.0_f32, 0.5_f32, 4.0_f32]\n  fmt = select_weight_format\n\n  # Cuantizar pesos FP32 a OCP FP8 (1 byte/peso) y FP4x2 empaquetado (2 pesos/byte)\n  q8 = ml.quantize_fp8_e4m3(weights)\n  r8 = ml.dequantize_fp8_e4m3(q8)\n  q4 = ml.quantize_fp4x2(weights)\n  r4 = ml.dequantize_fp4x2(q4, 4)\n\n  assert q8.size == 4_u64 && r8.size == 4_u64\n  assert q4.size == 2_u64 && r4.size == 4_u64\n  puts \"format=#{fmt} q8_bytes=#{q8.size} q4_bytes=#{q4.size}\"\n  0\nend",
            caption: "Verificado con `dm check`. Selecciona el formato óptimo mediante `dispatch gpu` solo por capacidades y cuantiza pesos FP32 a OCP `Float8E4M3` (4× menor) y `Float4x2` (8× menor)."
          },
          {
            type: "callout",
            kind: "info",
            title: "Saturación FP8/FP4, longitudes impares, dimensiones en `ml.matmul` y ejecución GPU vs. CPU",
            text: "Al convertir valores fuera de rango, los tipos OCP saturan limpiamente al máximo finito (`Float8E4M3` acota en `±448.0`; `Float4E2M1` en `±6.0`). En `ml.quantize_fp4x2`, una longitud impar rellena el nibble alto final con `0.0_f4` (y `dequantize_fp4x2(q4, count)` recorta al `count` original). Antes de llamar a `ml.matmul(a, b, m, n, k)`, asegura que `a.len == m * k` y `b.len == k * n`. Por último, en `std.ml` los kernels sobre `GpuBufF32` y los wrappers respaldados por `Gpu.launch` (`silu`, `gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `adamw_step!`) se ejecutan en el backend GPU activo (con respaldo automático a CPU), mientras que utilidades de host sobre `Array[Float32]` (`rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax` y cuantización) corren directamente en CPU."
          },
          {
            type: "code",
            lang: "bash",
            title: "Verificar y ejecutar `examples/gpu_llm_demo.dm` en GPU real o fallback CPU en CI",
            code: "# 1. Demostrar estáticamente todos los límites GPU y teoremas de std.ml:\ndm verify std/gpu.dm && dm verify std/ml.dm && dm verify examples/gpu_llm_demo.dm\n\n# 2. Ejecutar en la GPU NVIDIA / AMD / Intel detectada:\ndm run --verified examples/gpu_llm_demo.dm\n\n# 3. Fallback determinista en CPU para runners de CI sin GPU:\nDEMANTOID_GPU_BACKEND=cpu dm run --verified examples/gpu_llm_demo.dm"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué SDKs de fabricante deben estar instalados al compilar un `gpu kernel def` de Demantoid para NVIDIA, AMD e Intel?",
        options: [
          "CUDA (`nvcc`), ROCm (`hipcc`) y oneAPI (`icpx`)",
          "Ninguno: LLVM 23 emite PTX, AMDGCN, SPIR-V y un fallback CPU directamente, y `demantoid-rt` carga el driver por `dlopen` en runtime",
          "Solo CUDA (`nvcc`)",
          "Vulkan SDK y glslc"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid compila kernels directamente a `nvptx64`, `amdgcn`, `spirv64` y CPU host mediante LLVM 23 sin requerir SDKs propietarios al compilar."
      },
      {
        question: "¿Qué demuestra automáticamente `dm verify` para cada acceso a `GpuSlice[T]` dentro de un `verified gpu kernel def`?",
        options: [
          "Que el redondeo flotante coincide bit a bit con la CPU",
          "`GpuBoundsSafe` (`0 <= idx < slice.len`), usando axiomas simbólicos de hilos GPU como `gpu.id >= 0`",
          "Que la GPU tiene al menos 8 GB de VRAM",
          "Nada; los kernels GPU omiten la verificación"
        ],
        answerIndex: 1,
        explanation:
          "Cada lectura o escritura en `GpuSlice` genera una obligación `GpuBoundsSafe`; omitir `return if i >= n` falla la verificación con un contraejemplo concreto."
      },
      {
        question: "¿Por qué `dm check` rechaza `dispatch gpu when cap(\"cuda\")`?",
        options: [
          "Porque `dispatch gpu` solo se ejecuta en CPU",
          "Porque `dispatch gpu` exige estrictamente capacidades de hardware neutrales (`matrix_fp4`, `matrix_bf16`, `subgroup_shuffle`, etc.) para evitar dependencia de fabricante",
          "Porque `cuda` debe escribirse en mayúsculas",
          "Porque `dispatch gpu` requiere un bloque `trusted`"
        ],
        answerIndex: 1,
        explanation:
          "Los nombres de fabricante (`cuda`, `rocm`, `nvidia`, `amd`, `intel`) se rechazan estáticamente para mantener la portabilidad entre cualquier GPU."
      },
      {
        question: "¿Cuánta memoria ocupa `Float4x2` por cada par de pesos OCP FP4 (`Float4E2M1`)?",
        options: [
          "8 bytes",
          "4 bytes",
          "1 byte (dos nibbles de 4 bits `.lo` y `.hi`, logrando 8× ahorro de VRAM frente a `Float32`)",
          "2 bytes"
        ],
        answerIndex: 2,
        explanation:
          "`Float4x2` empaqueta dos valores `Float4E2M1` de 4 bits en 1 byte, reduciendo el tamaño de pesos 8× en comparación con `Float32` de 32 bits."
      }
    ]
  }
];
