// Demantoid Interactive Documentation — Part III: Verificación Formal y Rendimiento LLVM 23
// Chapters 6 (`verificacion-formal`) & 7 (`optimizacion-llvm`)
// Loaded before `data/guide.js` via <script src="data/es/chapters-part3.js"></script>

window.DEMANTOID_CHAPTERS_P3_ES = [
  // ===========================================================================
  // CAPÍTULO 6: VERIFICACIÓN FORMAL NATIVA (`dm verify`)
  // ===========================================================================
  {
    slug: "verificacion-formal",
    part: "verificacion-rendimiento",
    number: 6,
    title: "Verificación Formal Nativa (dm verify)",
    shortTitle: "Verificación Formal",
    level: "Avanzado",
    readMinutes: 24,
    cardSummary:
      "Demuestra matemáticamente que tus funciones críticas nunca dividen por cero, desbordan ni rompen invariantes con el verificador nativo sin dependencias. Aprende requires, ensures, refinamientos where, invariantes, bucles verificados y specs.lock paso a paso.",
    summary:
      "Guía práctica y progresiva del verificador nativo en Rust puro (0 dependencias externas): desde tu primer contrato verificado y contraejemplos concretos hasta refinamientos where, seguridad de división, pruebas bitwise, invariantes de struct, arrays McCarthy ROW, bucles while verificados, bloques fantasma spec def + proof y bloqueo anti-spec-gaming specs.lock.",
    badges: ["dm verify", "Rust puro (0 deps)", "LIA + GMI", "McCarthy ROW", "specs.lock"],
    sections: [
      // -----------------------------------------------------------------------
      // 6.1 ¿POR QUÉ VERIFICACIÓN FORMAL?
      // -----------------------------------------------------------------------
      {
        id: "por-que-verificar",
        title: "¿Por Qué Verificación Formal? (Tests Unitarios vs. Pruebas Matemáticas)",
        blocks: [
          {
            type: "concept",
            why: "Los tests unitarios solo prueban el puñado de entradas que se te ocurren (5 o 50 casos). Un único `Int64` tiene más de 18 trillones (`2^64`) de valores posibles, dejando casos límite como `Int64::MIN / -1`, cortes off-by-one o cotas mal escritas ocultos hasta producción.",
            when: "Marca como `verified total def` la lógica de alto impacto: cálculos financieros, índices y límites, parsers binarios, ring buffers, planificadores y chequeos de acceso. Deja el I/O, el formateo JSON y el pegamento de UI en funciones `def` normales.",
            how: "Declara lo que tu función garantiza mediante `ensures` y ejecuta `dm verify`. El solver integrado en Rust puro demuestra el contrato para **todas las entradas y rutas alcanzables simultáneamente** —y si existe un error, te entrega un valor concreto que lo rompe (contraejemplo)."
          },
          {
            type: "p",
            text: "Empecemos con una función de 10 líneas que acota cualquier entero de 64 bits con signo al rango `[0, 100]`. En lugar de adivinar unos cuantos casos de prueba, escribimos una sola cláusula `ensures` y pedimos a `dm verify` que la demuestre para los `2^64` valores posibles:"
          },
          {
            type: "code",
            lang: "dm",
            title: "clamp_ok.dm — Tu primera función verificada matemáticamente",
            code: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  if v < 0\n    0\n  elsif v > 100\n    100\n  else\n    v\n  end\nend\n# $ dm verify clamp_ok.dm\n# VERIFIED clamp_ok.dm (module=Main, theorems=1/1, verifier=PASS, tcb_entries=0)",
            caption: "`verified` demuestra la postcondición para los 2^64 valores de `v`; `total` garantiza además que la función siempre termina sin traps."
          },
          {
            type: "h3",
            text: "¿Qué pasa cuando se cuela un bug sutil?"
          },
          {
            type: "p",
            text: "Imagina un pequeño error tipográfico: `elsif v > 1000` en lugar de `elsif v > 100`. Una suite de tests unitarios que probara `-5`, `0`, `50`, `100` y `5000` pasaría en verde —pero `dm verify` detecta el fallo al instante y te señala el contraejemplo exacto `v = 101`:"
          },
          {
            type: "compare",
            leftTitle: "clamp_bug.dm (error tipográfico: `v > 1000`)",
            leftLang: "dm",
            leftCode: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  if v < 0\n    0\n  elsif v > 1000   # BUG: debería ser 100\n    100\n  else\n    v\n  end\nend",
            rightTitle: "Salida real de `dm verify clamp_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `clamp_percentage`,\n   obligation `clamp_percentage_ensures_0`\n   [postcondition (`ensures`)]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (if (v < 0) then ((0 >= 0) && (0 <= 100))\n         else (if (v > 1000) then ((100 >= 0) && (100 <= 100))\n               else ((v >= 0) && (v <= 100))))\n  counterexample: v = 101\n  --> clamp_bug.dm:2:3\n   |\n 2 |   ensures res >= 0 && res <= 100\n   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Reserva contratos formales para invariantes reales, no tautologías",
            text: "Cada función `verified` debe demostrar algo genuinamente valioso: límites, seguridad de división/overflow, alineación, conservación o encuadre de protocolos. Evita wrappers triviales de 1 línea cuyo `ensures` solo repita el cuerpo."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.2 PRECONDICIONES (`requires`), POSTCONDICIONES (`ensures`) Y `old(...)`
      // -----------------------------------------------------------------------
      {
        id: "contratos-requires-ensures",
        title: "Precondiciones (`requires`), Postcondiciones (`ensures`) y `old(...)`",
        blocks: [
          {
            type: "concept",
            why: "Toda función tiene reglas implícitas («el descuento no supera el 100%», «el saldo no desaparece si hay error»). Los comentarios envejecen y los asserts en runtime fallan demasiado tarde: en producción. Los contratos hacen que el compilador exija ambas partes del acuerdo.",
            when: "Usa `requires` cuando el **llamador** debe garantizar una condición previa; usa `ensures` para prometer lo que la función devuelve o modifica; usa `old(...)` siempre que cambie un parámetro `mut` o un campo `@campo`.",
            how: "Nombra el retorno (`-> res: T`) para referenciarlo en `ensures`. Dentro de `ensures`, `old(expr)` congela el valor previo a ejecutar el cuerpo, permitiendo demostrar transiciones exactas de estado (e incluso diferenciar variantes con `ensures match res`)."
          },
          {
            type: "h3",
            text: "1. Contrato sobre función pura con retorno nombrado (`-> res: T`)"
          },
          {
            type: "p",
            text: "En `apply_discount`, `requires` declara lo que todo llamador debe probar (porcentaje `<= 100` y precio sin overflow al multiplicar), y `ensures res <= price` demuestra que el precio final nunca supera al original:"
          },
          {
            type: "code",
            lang: "dm",
            title: "apply_discount.dm — Obligación del llamador (`requires`) + promesa del cuerpo (`ensures`)",
            code: "verified total def apply_discount(price: UInt64, pct: UInt64) -> res: UInt64\n  requires pct <= 100\n  requires price <= 1_000_000_000\n  ensures  res <= price\n\n  discount = (price * pct) / 100\n  price - discount\nend\n# $ dm verify apply_discount.dm\n# VERIFIED apply_discount.dm (module=Main, theorems=4/4, verifier=PASS, tcb_entries=0)"
          },
          {
            type: "h3",
            text: "2. Mutaciones de estado con `mut` (MVS), `old(...)` y `ensures match`"
          },
          {
            type: "p",
            text: "Cuando una función muta argumentos, `old(...)` te permite comparar el estado *antes* y *después*. Observa la sinergia con **MVS** ([Cap. 5](#guide/memoria-mvs-no-alloc)): como el compilador prohíbe pasar el mismo valor a dos parámetros `mut` (`transfer!(mut a, mut a, 10)` falla en `dm check`), jamás necesitas escribir `requires from != to`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto real de `examples/02_verified_ledger.dm` — `mut` MVS + `old(...)` + `ensures match`",
            code: "type PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\n# MVS garantiza disjunción entre `mut from` y `mut to` -> sin `requires from != to`\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend",
            caption: "En `Ok(_)`, la conservación exacta de dinero queda demostrada matemáticamente; en `Err(_)`, ambas cuentas quedan intactas."
          },
          {
            type: "h3",
            text: "Referencia rápida: todas las cláusulas y modificadores de verificación"
          },
          {
            type: "p",
            text: "Todas las primitivas de especificación son sintaxis nativa del lenguaje (sin macros externos ni comentarios mágicos). Aquí tienes el mapa completo de herramientas que recorreremos paso a paso:"
          },
          {
            type: "table",
            caption: "Resumen de modificadores y cláusulas contractuales en Demantoid",
            headers: ["Cláusula / Modificador", "Dónde se usa", "Qué garantiza", "Ejemplo rápido"],
            rows: [
              ["`verified def`", "Función o método `impl`", "Prueba `DivSafe`, `ExactCast`, `CallRequires`, `Ensures` y `StructInvariant`.", "`verified def parse_port(s: StrView) -> Result[Port, StrView]`"],
              ["`total def`", "Función o método `impl`", "Prueba terminación garantizada (bucles/recursión acotados, sin traps).", "`total def fib_step(a: UInt64, b: UInt64) -> UInt64`"],
              ["`verified total def`", "Función o método `impl`", "Corrección funcional completa + terminación finita; habilita `willreturn` en LLVM.", "`verified total def transfer!(mut from: Account, mut to: Account, ...)`"],
              ["`requires <pred>`", "Cabecera de función", "Se asume dentro del cuerpo; se prueba obligatoriamente en cada llamada.", "`requires from.balance >= amount`"],
              ["`ensures <pred>`", "Cabecera de función", "Se prueba en cada salida; se importa como hecho en los llamadores.", "`ensures res >= 0 && res <= price`"],
              ["`old(<expr>)`", "Dentro de `ensures`", "Captura el valor previo de un parámetro `mut` o campo `@campo`.", "`ensures @free_count == old(@free_count) - 1`"],
              ["`-> res: T`", "Firma de retorno", "Nombra el valor de retorno para restringirlo en `ensures` o `where`.", "`-> fee: UInt64`"],
              ["`where`", "Alias `type` o firma", "Tipo refinado inyectado como `requires` en entradas y `ensures` en salidas.", "`type PositiveU64 = UInt64 where self > 0`"],
              ["`invariant <pred>`", "`struct` o `while`", "Invariante de datos preservado por métodos, o invariante inductivo de bucle.", "`invariant @head < N` / `invariant i <= CAPACITY`"],
              ["`decreases <expr>`", "`while` o `def` recursiva", "Medida no negativa que decrece estrictamente (`0 <= m' < m`).", "`decreases CAPACITY - i` / `decreases n`"],
              ["`forall k in a...b: <p>`", "Invariantes y `ensures`", "Cuantificador universal sobre rango acotado (`a...b` = `[a, b)`).", "`invariant forall k in 0...i: @used[k]`"],
              ["`spec def`", "Top-level o `impl`", "Función fantasma matemática pura sobre `Int`; 100% borrada al compilar.", "`spec def total_supply -> Int`"],
              ["`proof { ... }`", "Cuerpo verificado", "Invoca lemas inductivos verificados (`ProofLemma`); borrado en runtime.", "`proof { Seq.lemma_sum_two_updates(...) }`"],
              ["`extern_spec`", "Declaración C FFI", "Contratos en la frontera C (auditados en `dm audit` como TCB).", "`ensures result >= -1`"]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.3 TIPOS REFINADOS (`where`) Y «PARSE, DON'T VALIDATE»
      // -----------------------------------------------------------------------
      {
        id: "tipos-refinados-where",
        title: "Tipos Refinados (`where`) y «Parse, Don't Validate»",
        blocks: [
          {
            type: "concept",
            why: "Repetir `requires amount > 0` o `if port == 0` en diez funciones distintas ensucia el código y facilita olvidar una comprobación. Los tipos refinados incrustan el invariante directamente en el tipo.",
            when: "Usa `type Nombre = Base where <pred>` para valores de dominio con reglas universales (`Port`, `BasisPoints`, `PositiveU64`), y `where` inline para límites puntuales (como `m: Int64 where 1 <= m <= 12`).",
            how: "Valida los datos externos **una sola vez** en la frontera de I/O (CLI, HTTP, JSON) dentro de una función `verified def` —sin bloques `trusted`. Aguas abajo, `dm verify` inyecta el `where` automáticamente como `requires` en parámetros y `ensures` en retornos, eliminando chequeos repetidos."
          },
          {
            type: "p",
            text: "Observa cómo `parse_port` valida el texto crudo una sola vez bajo una guarda `if val >= 1`. Como `dm verify` ve esa guarda, `Port.from(val)` se aprueba con **cero código `trusted`**, y todas las funciones posteriores que reciben `Port`, `PositiveU64` o `BasisPoints` confían en sus cotas sin volver a validar:"
          },
          {
            type: "code",
            lang: "dm",
            title: "refinamientos_frontera.dm — Valida una vez en la frontera, confía matemáticamente en el resto",
            code: "type Port        = UInt16 where self >= 1\ntype BasisPoints = UInt64 where self <= 10_000\ntype PositiveU64 = UInt64 where self > 0\n\n# 1. Valida UNA SOLA VEZ en la frontera de I/O (cero `trusted`)\nverified def parse_port(raw: StrView) -> Result[Port, StrView]\n  val = try raw.trim.parse_u16.map_err(|_| \"no es un u16 válido\")\n  if val >= 1\n    Ok(Port.from(val)) # ¡El verificador ve la guarda `val >= 1`!\n  else\n    Err(\"el puerto debe ser >= 1\")\n  end\nend\n\n# 2. Las funciones internas confían en `PositiveU64` y `BasisPoints`\n#    sin repetir `if amount == 0` ni `if bps > 10_000`\nverified total def calculate_fee(\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> fee: UInt64\n  ensures fee <= amount\n\n  ((amount.to_u128 * bps.to_u128) / 10_000_u128).to_u64_exact\nend\n# $ dm verify refinamientos_frontera.dm\n# VERIFIED refinamientos_frontera.dm (module=Main, theorems=4/4, verifier=PASS, tcb_entries=0)",
            caption: "Al compilar con `dm build --verified -O3`, esos mismos predicados `where` pasan a LLVM 23 como atributos `range(iN lo, hi)` (Cap. 7)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.4 SEGURIDAD AUTOMÁTICA DE DIVISIÓN Y CASTS EXACTOS
      // -----------------------------------------------------------------------
      {
        id: "division-anchos-casts",
        title: "Seguridad Automática de División y Casts Enteros Exactos",
        blocks: [
          {
            type: "concept",
            why: "La división entera esconde dos trampas instantáneas de CPU (`x / 0` y `Int64::MIN / -1` en signo, que desborda complemento a dos y dispara un `SIGFPE`), mientras que los casts estrechos sin control truncan bits altos en cálculos financieros o de tamaño.",
            when: "La seguridad de división (`DivSafe`) se activa automáticamente en **todo `/` y `%`** dentro de código verificado. Ensancha con `.to_u128`/`.to_i128` y reduce con `.to_u64_exact`/`.to_i64_exact` cuando un producto intermedio pueda desbordar 64 bits.",
            how: "En enteros sin signo, `/` y `%` exigen probar `rhs != 0`. En enteros con signo (`Int8`..`Int128`), exigen `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Llamar `.to_u64_exact` emite una obligación `ExactCast` probando `0 <= expr <= UInt64::MAX`."
          },
          {
            type: "h3",
            text: "1. Seguridad en división con signo y la trampa `Int64::MIN / -1`"
          },
          {
            type: "p",
            text: "Incluso cuando `b: NonZeroI64` descarta la división por cero, `-Int64::MIN` (`+9223372036854775808`) no cabe en un entero con signo de 64 bits (`Int64::MAX = 9223372036854775807`). Compara la versión verificada frente a lo que ocurre si olvidas esa única guarda:"
          },
          {
            type: "code",
            lang: "dm",
            title: "safe_div.dm — Descartando tanto `b == 0` como `Int64::MIN / -1`",
            code: "type NonZeroI64 = Int64 where self != 0\n\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  res.to_int == a.to_int.trunc_div(b.to_int)\n\n  a / b\nend"
          },
          {
            type: "compare",
            leftTitle: "safe_div_bug.dm (falta guarda `MIN / -1`)",
            leftLang: "dm",
            leftCode: "type NonZeroI64 = Int64 where self != 0\n\nverified total def safe_div_bug(\n  a: Int64,\n  b: NonZeroI64\n) -> res: Int64\n  ensures res.to_int == a.to_int.trunc_div(b.to_int)\n  a / b\nend",
            rightTitle: "Salida real de `dm verify safe_div_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `safe_div_bug`,\n   obligation `safe_div_bug_div_safe_0` [division safety]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: ((b != 0) && !(((a == -9223372036854775808) && (b == -1))))\n  counterexample: a = -9223372036854775808, b = -1\n  --> safe_div_bug.dm:8:3\n   |\n 8 |   a / b\n   |   ^^^^^"
          },
          {
            type: "h3",
            text: "2. Ensanchar a `UInt128` + reducir con `.to_u64_exact`"
          },
          {
            type: "p",
            text: "Al calcular comisiones como `amount * bps / 10_000`, multiplicar dos `UInt64` puede desbordar 64 bits aunque el cociente final siempre quepa en `UInt64`. Ensancha con `.to_u128`, divide seguro y deja que `.to_u64_exact` pruebe matemáticamente cero truncamiento:"
          },
          {
            type: "code",
            lang: "dm",
            title: "compute_fee.dm (`examples/02_verified_ledger.dm`) — Reducción exacta de 128 a 64 bits",
            code: "type BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact # `ExactCast`: bps <= 10_000 ==> wide <= amount <= UInt64::MAX\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.5 PRUEBAS BITWISE, `match` EXHAUSTIVO Y `requires` EN CALL-SITES
      // -----------------------------------------------------------------------
      {
        id: "bitwise-match-callsites",
        title: "Pruebas Bitwise, `match` Exhaustivo y `requires` en Sitios de Llamada",
        blocks: [
          {
            type: "concept",
            why: "El código de sistemas mezcla máscaras de bits para alineación y cabeceras de red, pattern matching sobre ADTs/rangos y cadenas de funciones auxiliares. Si el verificador no razonara sobre ellas, tendrías que abandonar la verificación justo donde los bugs cuestan más.",
            when: "Usa pruebas bitwise en alineación de páginas, bitfields y cabeceras; usa `case`/`match` para despacho total de dominio; y estructura parsers en helpers verificados cuyos `requires` se propaguen automáticamente a los llamadores.",
            how: "El solver modela nativamente `&`, `|`, `^`, `<<`, `>>` (incluyendo `(addr & (2^k - 1)) == addr % 2^k` y `(x & mask) <= mask`), propaga hechos por cada rama de `case`/`match` (patrones Or, rangos, `Option`/`Result`/enums) y emite `CallRequires` en cada llamada."
          },
          {
            type: "h3",
            text: "1. Equivalencia bitwise ↔ módulo y cotas de máscaras"
          },
          {
            type: "p",
            text: "En bajo nivel se sustituye `% 4096` por `& 4095` y se extraen campos con máscaras y desplazamientos. `dm verify` demuestra estas identidades de bits directamente (recuerda: Demantoid usa XOR `^`, nunca `~`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pruebas_bitwise.dm — Alineación de páginas, máscaras, XOR y tamaño de cabecera IPv4",
            code: "# Equivalencia bitwise <-> módulo para alineación de páginas de 4 KiB\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\n# Cotas de máscaras y shifts: IPv4 IHL (4 bits) * 4 bytes <= 60 bytes\nverified total def ipv4_header_bytes(ver_ihl: UInt64) -> res: UInt64\n  ensures res <= 60_u64\n  (ver_ihl & 15_u64) << 2\nend\n\n# Identidad auto-XOR (Demantoid usa `^`, NO `~`)\nverified total def clear_self_xor(x: UInt32) -> res: UInt32\n  ensures res == 0_u32\n  x ^ x\nend"
          },
          {
            type: "h3",
            text: "2. `case`/`match` exhaustivo sobre rangos, patrones Or y ADTs"
          },
          {
            type: "p",
            text: "Cada rama de `case` o `match` inyecta la condición del patrón en el contexto del solver, soportando multi-patrones Or (`4, 6, 9, 11`), pertenencia `in`, refinamientos `where` inline y ADTs (`Option`/`Result`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pruebas_match.dm — `where` inline + patrones Or + matching sobre `Option[T]`",
            code: "verified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend\n\nverified total def unwrap_or_zero(opt: Option[Int64]) -> res: Int64\n  ensures match opt\n    when Some(v) then res == v\n    when None    then res == 0\n  end\n\n  match opt\n  when Some(v) then v\n  when None    then 0\n  end\nend"
          },
          {
            type: "h3",
            text: "3. Parsing zero-copy de paquetes y propagación de `requires` en llamadas"
          },
          {
            type: "p",
            text: "Cuando `parse_port` invoca `read_be_u16(pkt, 2)`, el verificador comprueba la precondición `offset + 2 <= buf.size` apoyándose en la guarda previa `return nil if pkt.size < 4`. Si olvidas esa guarda, `dm verify` rechaza el sitio de llamada antes de compilar:"
          },
          {
            type: "code",
            lang: "dm",
            title: "paquete_callsite.dm — Demostrando límites de slice entre funciones auxiliares",
            code: "verified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16\n  requires offset + 2 <= buf.size\n\n  hi = buf[offset].to_u16 << 8\n  lo = buf[offset + 1].to_u16\n  hi | lo\nend\n\nverified total def parse_port(pkt: Bytes) -> Option[UInt16]\n  return nil if pkt.size < 4\n  # La guarda `pkt.size >= 4` prueba automáticamente `2 + 2 <= pkt.size` (`CallRequires`)!\n  Some(read_be_u16(pkt, 2))\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Escalando a parsers completos de protocolos",
            text: "En `examples/05_zero_copy_packet_parser.dm`, encadenar guardas simples (`return Err(...) if pkt.size < 20` y `if total_len < ihl || total_len > pkt.size`) permite a `dm verify` probar **7/7 teoremas** a través de `parse_ethernet` → `parse_ipv4` → `parse_udp` → `inspect_dns_query`, descartando de raíz lecturas fuera de rango estilo *Heartbleed*."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.6 INVARIANTES DE STRUCT Y TEORÍA DE ARRAYS (MCCARTHY ROW)
      // -----------------------------------------------------------------------
      {
        id: "invariantes-struct-arrays",
        title: "Invariantes de `struct` y Teoría de Arrays (McCarthy ROW)",
        blocks: [
          {
            type: "concept",
            why: "Estructuras con estado como ring buffers, contadores acotados y slabs solo permanecen seguras si las relaciones entre sus campos (`@head < N`, `@len <= N`) se mantienen tras cada mutación, y escribir en `arr[i]` no sobrescribe en silencio `arr[j]`.",
            when: "Declara `invariant` dentro de cualquier `struct` cuyos campos deban obedecer cotas persistentes (incluso structs anidados en drivers). Usa contratos de arrays cuando una escritura indexada deba dejar intactas otras posiciones.",
            how: "Al entrar a todo método verificado, `dm verify` **asume** los invariantes del struct (y sus structs anidados); en cada retorno, **prueba** `StructInvariant`. Las lecturas y escrituras de arrays aplican el axioma McCarthy ROW (*Read-Over-Write*): `select(store(arr, i, v), j)` vale `v` si `i == j` y `select(arr, j)` si `i != j`."
          },
          {
            type: "h3",
            text: "1. Invariantes de `struct` en acción: `FixedRingBuf[T, const N]`"
          },
          {
            type: "p",
            text: "En `FixedRingBuf` (extraído de `examples/04_baremetal_uart_ringbuf.dm`), las tres cláusulas `invariant` se asumen verdaderas al entrar en `push!` y se prueban al salir. Observa cómo la aritmética lineal (`if @len < dist`) evita `%` y hace la prueba instantánea —y si un `UartDriver` contiene dos `FixedRingBuf`, `dm verify` asume y preserva automáticamente esos invariantes anidados:"
          },
          {
            type: "code",
            lang: "dm",
            title: "ringbuf_invariante.dm — `FixedRingBuf[T, const N]` verificado (`examples/04_baremetal_uart_ringbuf.dm`)",
            code: "struct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  verified total def push!(byte: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n\n    # Aritmética lineal (sin `%`): el solver prueba `0 <= tail < N` y `@len + 1 <= N`\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n\n    @data[tail] = byte\n    @len += 1\n    true\n  end\nend"
          },
          {
            type: "h3",
            text: "2. Teoría de Arrays (McCarthy ROW): por qué hace falta `i != j`"
          },
          {
            type: "p",
            text: "MVS garantiza que dos parámetros `mut` distintos nunca hacen aliasing, **pero dos índices enteros `i` y `j` sobre el mismo array sí pueden ser iguales**. Por el axioma McCarthy Read-Over-Write, leer `arr[j]` tras escribir `arr[i] = v` solo devuelve `old(arr[j])` si pruebas explícitamente `i != j`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "row_disjunto.dm — Probando que escribir en `arr[i]` no altera `arr[j]`",
            code: "# Axioma McCarthy ROW: select(store(arr, i, v), j) == ite(i == j, v, select(arr, j))\nverified total def write_preserves_other(\n  mut arr: FixedArray[Int64, 4],\n  i: Size,\n  j: Size,\n  v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 && i != j\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend"
          },
          {
            type: "h3",
            text: "Contraejemplos: invariante violado e índice potencialmente aliado"
          },
          {
            type: "p",
            text: "Si olvidas comprobar el límite antes de incrementar un contador, u omites `i != j` al escribir en un array, `dm verify` detecta ambos fallos al instante con contraejemplos concretos:"
          },
          {
            type: "compare",
            leftTitle: "struct_y_array_rotos.dm (2 violaciones)",
            leftLang: "dm",
            leftCode: "struct BoundedCounter\n  val: UInt64\n  limit: UInt64\n\n  invariant @limit > 0\n  invariant @val <= @limit\nend\n\nimpl BoundedCounter\n  verified total def inc_unsafe!\n    @val += 1 # Falta `requires @val < @limit`\n  end\nend\n\nverified total def write_then_read_aliased(\n  mut arr: FixedArray[Int64, 4],\n  i: Size, j: Size, v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 # ¡Falta `i != j`!\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend",
            rightTitle: "Salida real de `dm verify struct_y_array_rotos.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (fn `BoundedCounter.inc_unsafe!`,\n   obligation `BoundedCounter.inc_unsafe!_struct_inv_1`\n   [struct invariant for `BoundedCounter`]):\n  goal: ((self with { val: (self.val + 1) }).val\n         <= (self with { val: (self.val + 1) }).limit)\n  counterexample: self.limit = 1, self.val = 1\n  --> struct_y_array_rotos.dm:6:13\n\nerror: formal verification failed in Demantoid native verifier\n  (fn `write_then_read_aliased`,\n   obligation `write_then_read_aliased_ensures_0` [postcondition]):\n  goal: (select(store(arr, i, v), j) == select(arr, j))\n  counterexample: i = 0, j = 0, v = -1\n  --> struct_y_array_rotos.dm:20:3"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.7 BUCLES `while` VERIFICADOS Y RECURSIÓN ACOTADA
      // -----------------------------------------------------------------------
      {
        id: "bucles-while-recursion",
        title: "Bucles `while` Verificados (`invariant`, `decreases`, `forall`) y Recursión",
        blocks: [
          {
            type: "concept",
            why: "Los bucles y la recursión pueden ejecutarse millones de veces —o quedarse colgados para siempre. Probar 10 iteraciones no demuestra que un bucle sea seguro a 10 millones ni que termine siempre.",
            when: "Obligatorio siempre que una función `verified total def` contenga un bucle `while` o una llamada recursiva. (Los bucles que solo hacen I/O o logs deben vivir en funciones `def` normales fuera de `verified`.)",
            how: "En lugar de desenrollar bucles, `dm verify` aplica **inducción matemática** mediante 3 obligaciones: Inicialización (se cumple antes de empezar), Preservación (se mantiene tras una iteración) y Terminación (`decreases` sigue `>= 0` y decrece estrictamente). Toda recursión verificada también exige `decreases`."
          },
          {
            type: "p",
            text: "Cada bucle `while` verificado se demuestra para **cualquier número de iteraciones** mediante exactamente tres obligaciones:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Inicialización (`LoopInvariantInit`):** el estado previo al `while` debe implicar cada `invariant` antes de la primera vuelta.",
              "**Preservación (`LoopInvariantPreserve`):** partiendo de un estado arbitrario que cumple `invariant && cond`, una iteración (y cualquier `next`) debe restablecer `invariant`. Un `return` temprano dentro del bucle demuestra directamente `ensures` e invariantes de struct; un `break` conserva sus hechos al salir al código posterior.",
              "**Terminación (`LoopDecreases`):** la medida entera `decreases m` debe cumplir `0 <= m_after < m_before` en cada vuelta que continúa iterando, garantizando que el bucle jamás se cuelga. Toda función recursiva `verified`/`total` exige igualmente `decreases` en su cabecera."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Regla crítica de rangos en `forall`: `0...i` (exclusivo) vs `0..i` (inclusivo)",
            text: "En Demantoid, `a...b` es semiabierto `[a, b)` y `a..b` es inclusivo `[a, b]` ([Cap. 2](#guide/sintaxis-ergonomia)). En un bucle que recorre `i = 0, 1, ..., CAPACITY - 1`, antes de inspeccionar la posición `i` solo has revisado `0, 1, ..., i - 1` —así que escribe **`invariant forall k in 0...i: @used[k]`**. Al entrar (`i = 0`), `0...0` está vacío (verdadero por vacuidad). Si escribes `0..i`, `0..0` incluye a `k = 0` y exige probar `@used[0]` antes de comprobarlo, fallando al instante en `LoopInvariantInit`."
          },
          {
            type: "h3",
            text: "1. Bucle `while` verificado con `forall k in 0...i`: `FixedSlab.alloc!`"
          },
          {
            type: "p",
            text: "En este slab allocator real de `examples/06_slab_allocator_and_ffi.dm`, observa cómo `forall k in 0...i: @used[k]` demuestra que el `nil` final tras el bucle es matemáticamente inalcanzable siempre que `@free_count > 0`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "slab_alloc_loop.dm (`examples/06_slab_allocator_and_ffi.dm`) — Bucle `while` inductivo",
            code: "struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE >= 8 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nimpl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]\n  verified total def alloc! -> res: BlockToken?\n    ensures match res\n      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n\n    return nil if @free_count == 0\n\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return BlockToken.new(index: i)\n      end\n      i += 1\n    end\n    nil # Inalcanzable: `@free_count > 0` y `forall k in 0...CAPACITY: @used[k]` se contradicen!\n  end\nend"
          },
          {
            type: "h3",
            text: "2. Recursión verificada con `decreases`"
          },
          {
            type: "p",
            text: "En funciones recursivas verificadas, añade `decreases` en la cabecera para que `dm verify` pruebe que cada llamada recursiva se acerca estrictamente a cero:"
          },
          {
            type: "code",
            lang: "dm",
            title: "sum_up_to.dm — Recursión con terminación probada mediante `decreases n`",
            code: "# `decreases n` obligatorio demuestra 0 <= n - 1 < n en cada llamada recursiva\nverified total def sum_up_to(n: UInt64) -> res: UInt64\n  requires n <= 1_000\n  ensures  res >= n\n  decreases n\n\n  if n == 0 then 0 else n + sum_up_to(n - 1) end\nend"
          },
          {
            type: "h3",
            text: "Contraejemplos: los 3 errores clásicos en bucles y recursión"
          },
          {
            type: "p",
            text: "Aquí tienes las salidas reales de `dm verify` para (1) escribir `0..i` inclusivo en lugar de `0...i`, (2) escribir un invariante no inductivo (`acc += 2` con `invariant acc == i`), y (3) olvidar `decreases` en una función recursiva:"
          },
          {
            type: "compare",
            leftTitle: "bucles_y_rec_rotos.dm (3 errores clásicos)",
            leftLang: "dm",
            leftCode: "# 1) Rango inclusivo `0..i` -> falso al entrar (i = 0)\nverified total def bad_forall_inclusive(\n  arr: FixedArray[Bool, 4]\n) -> res: Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0..i: arr[k] # BUG: debe ser 0...i\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend\n\n# 2) Paso no inductivo: `acc += 2` rompe `acc == i`\nverified total def non_inductive_loop(n: UInt64) -> res: UInt64\n  requires n <= 100\n  i: UInt64 = 0\n  acc: UInt64 = 0\n  while i < n\n    invariant i <= n\n    invariant acc == i\n    decreases n - i\n    acc += 2\n    i += 1\n  end\n  acc\nend\n\n# 3) Recursión sin `decreases`\nverified total def rec_no_decreases(n: UInt64) -> res: UInt64\n  ensures res >= 0\n  if n == 0 then 0 else rec_no_decreases(n - 1) + 1 end\nend",
            rightTitle: "Salidas reales de `dm verify`",
            rightLang: "text",
            rightCode: "# Error 1 — Fallo en inicialización (`0..0` = `0..(0 + 1)`):\nerror: formal verification failed (fn `bad_forall_inclusive`,\n  obligation `bad_forall_inclusive_loop_inv_init_1`\n  [loop invariant initiation]):\n  goal: (forall __q_k_7 in 0..(0 + 1): select(arr, __q_k_7))\n\n# Error 2 — Fallo en preservación inductiva:\nerror: formal verification failed (fn `non_inductive_loop`,\n  obligation `non_inductive_loop_loop_inv_preserve_3`\n  [loop invariant preservation]):\n  goal: (let __let_20 = (__while_acc_16 + 2);\n         (let __let_21 = (__while_i_17 + 1); (__let_20 == __let_21)))\n  counterexample: n = 1, __while_acc_16 = 0, __while_i_17 = 0\n\n# Error 3 — Recursión sin medida de terminación:\nerror: recursive verified/total function `rec_no_decreases`\n  requires a `decreases` termination measure\n  --> bucles_y_rec_rotos.dm:33:25"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.8 MODELOS FANTASMA (`spec def`) Y BLOQUES INDUCTIVOS `proof { ... }`
      // -----------------------------------------------------------------------
      {
        id: "spec-def-y-proof",
        title: "Modelos Fantasma (`spec def`) y Bloques Inductivos `proof { ... }`",
        blocks: [
          {
            type: "concept",
            why: "Algunas propiedades críticas abarcan una colección completa —como «la suma de todos los saldos de un libro contable jamás cambia al transferir»—. Recalcular esa suma en runtime en cada operación costaría O(n) ciclos.",
            when: "Escribe un `spec def` para definir un modelo matemático sobre una colección (`.sum`, `.count`), y usa `proof { ... }` cuando el solver necesite un lema inductivo explícito que conecte las mutaciones de dos índices con el total global.",
            how: "Tanto `spec def` (sobre enteros matemáticos `Int` sin límite) como `proof { ... }` son **código fantasma**: se borran al 100% antes de generar LLVM IR (0 bytes, 0 ciclos). Lo crucial: `proof { ... }` siempre es verificado, jamás es un atajo `trusted`."
          },
          {
            type: "callout",
            kind: "verified",
            title: "`proof { ... }` NO es un `trusted` disfrazado",
            text: "Un bloque `proof` **nunca** introduce axiomas sin comprobar. Al traducir `Seq.lemma_sum_two_updates(seq, i, d1, j, d2)` a VIR, `demantoid-verify` emite una obligación `ProofLemma` que exige probar: (1) `0 <= i < seq.size`, (2) `0 <= j < seq.size`, (3) `i != j`, y (4) que las mutaciones reales sobre ambas posiciones coinciden exactamente con `d1` y `d2`. Solo tras probar los cuatro puntos entrega al solver el hecho `sum(seq_after) == sum(seq_before) + d1 + d2`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Conservación global verificada (`examples/02_verified_ledger.dm`)",
            code: "struct Ledger\n  accounts: Array[Account]\nend\n\nimpl Ledger\n  # Modelo matemático fantasma: 0 bytes y 0 instrucciones en runtime\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(\n    i: Size,\n    j: Size,\n    amount: PositiveU64\n  ) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      # Genera `ProofLemma` verificando límites, `i != j` y deltas exactos (-amount, +amount)\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n\n    Ok(Unit)\n  end\nend"
          },
          {
            type: "h3",
            text: "Comprobando que `proof { ... }` es imposible de engañar"
          },
          {
            type: "p",
            text: "Si eliminas `requires i != j` o sumas `+amount` en ambas cuentas por error rompiendo la conservación del dinero, `dm verify` rechaza ambos casos con contraejemplos exactos:"
          },
          {
            type: "compare",
            leftTitle: "proof_invalido.dm (sin `i != j` y suma rota)",
            leftLang: "dm",
            leftCode: "# Caso A: falta `requires i != j` -> falla `ProofLemma`\nverified total def transfer_missing_neq!(\n  i: Size, j: Size, amount: PositiveU64\n)\n  requires i < @accounts.size && j < @accounts.size\n  requires @accounts[i].balance >= amount\n  requires @accounts[j].balance + amount <= UInt64::MAX\n  ensures  total_supply == old(total_supply)\n\n  @accounts[i].balance -= amount\n  @accounts[j].balance += amount\n  proof {\n    Seq.lemma_sum_two_updates(\n      @accounts.view, i, -amount.to_int, j, amount.to_int\n    )\n  }\nend\n\n# Caso B: suma `+amount` en ambas cuentas -> rompe conservación\nverified total def transfer_broken_sum!(\n  i: Size, j: Size, amount: PositiveU64\n)\n  requires i < @accounts.size && j < @accounts.size\n  requires i != j\n  requires @accounts[i].balance + amount <= UInt64::MAX\n  requires @accounts[j].balance + amount <= UInt64::MAX\n  ensures  total_supply == old(total_supply)\n\n  @accounts[i].balance += amount\n  @accounts[j].balance += amount\n  proof {\n    Seq.lemma_sum_two_updates(\n      @accounts.view, i, amount.to_int, j, amount.to_int\n    )\n  }\nend",
            rightTitle: "Salida real de `dm verify proof_invalido.dm`",
            rightLang: "text",
            rightCode: "# Caso A — `ProofLemma` rechazado al poder coincidir i == j:\nerror: formal verification failed in Demantoid native verifier\n  (fn `Ledger.transfer_missing_neq!`,\n   obligation `Ledger.transfer_missing_neq!_proof_lemma_0`\n   [proof lemma `Seq.lemma_sum_two_updates`]):\n  counterexample: i = 0, j = 0, amount = 1, self.accounts.size = 1\n\n# Caso B — `ensures` rechazado porque total_supply aumenta en 2*amount:\nerror: formal verification failed in Demantoid native verifier\n  (fn `Ledger.transfer_broken_sum!`,\n   obligation `Ledger.transfer_broken_sum!_ensures_0`\n   [postcondition (`ensures`)]):\n  goal: (Ledger.total_supply(...) == Ledger.total_supply(self))\n  counterexample: i = 0, j = 1, amount = 1, self.accounts.size = 2"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.9 BAJO EL CAPÓ: SOLVER EN RUST PURO, `--emit-cert`, `specs.lock` Y FRONTERAS
      // -----------------------------------------------------------------------
      {
        id: "arquitectura-certificados-fronteras",
        title: "Bajo el Capó: Solver en Rust Puro, `--emit-cert`, `specs.lock` y Fronteras Honestas",
        blocks: [
          {
            type: "concept",
            why: "Los solvers SMT externos (como Z3 o CVC5) añaden dependencias C++ pesadas y derivas entre versiones, mientras que en equipos grandes —o con agentes de código— existe el riesgo de ***spec gaming***: «arreglar» una prueba debilitando un `ensures` o envolviendo la función en `trusted`.",
            when: "Genera certificados `.vir.txt` (`--emit-cert`) para auditorías y compliance, y ejecuta `--check-lock specs.lock` en CI en cada pull request que toque módulos verificados.",
            how: "`demantoid-verify` compila AST → VIR funcional puro y resuelve las 10 clases de `ObligationKind` en Rust puro (0 deps externas) con Simplex racional exacto + cortes GMI + bitwise + ROW + ADTs. `specs.lock` verifica el SHA-256 canónico de todos los contratos y fronteras TCB antes incluso de arrancar el solver."
          },
          {
            type: "h3",
            text: "1. El pipeline determinista en Rust puro (0 dependencias externas)"
          },
          {
            type: "p",
            text: "Al ejecutar `dm verify` (o `dm build --verified`), el código ya validado por `demantoid-typeck` (tipos, MVS, vistas y `no_alloc`) atraviesa cuatro etapas deterministas dentro de `crates/demantoid-verify`:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**AST → VIR funcional puro (`vir.rs`):** gracias a que **MVS** garantiza en compilación que dos parámetros `mut` nunca se solapan, las mutaciones imperativas (`from.balance -= amount`, `@data[tail] = byte`) se traducen sin *separation logic* ni *heap frames* a términos `VirExpr` puros (`Let`, `Ite`, `StructUpdate`, `Ctor`/`IsVariant`/`CtorArg`, `Select`/`Store`, `ForallRange`, `CountBool`, `SeqSum`).",
              "**Generación de obligaciones (`VirObligation`):** cada función verificada emite teoremas explícitos (`assumptions ⊢ goal`) en las 10 clases de `ObligationKind`.",
              "**Solver nativo multi-teoría (`solver.rs` + `simplex.rs` + `bigint.rs`):** busca insatisfacibilidad de `assumptions ∧ ¬goal` combinando *case splitting* simbólico, **LIA exacto** (Simplex racional Dutertre–de Moura con `BigInt`/`BigRat` + ajuste MCD + **cortes Gomory Mixed-Integer (GMI)** + *Branch-and-Bound*), **bitwise**, **ADTs**, **arrays McCarthy ROW**, **congruencia EUF** y `forall` acotado.",
              "**Contraejemplos y certificados:** si todas las ramas son `UNSAT`, la obligación queda `[PROVED]`; si alguna es `SAT`, el solver evalúa el modelo entero en un contraejemplo concreto con posición exacta en el código."
            ]
          },
          {
            type: "table",
            caption: "Las 10 clases de obligaciones (`ObligationKind`) comprobadas por `demantoid-verify`",
            headers: ["ObligationKind", "Etiqueta en diagnóstico", "Qué demuestra matemáticamente"],
            rows: [
              ["`DivSafe`", "`division safety`", "Que todo `/` y `%` evita divisores cero y el desbordamiento con signo `IntN::MIN / -1`."],
              ["`CallRequires`", "`call precondition for <fn>`", "Que cada sitio de llamada cumple todos los `requires` y refinamientos `where` del llamado."],
              ["`Decreases`", "`termination (decreases) for <fn>`", "Que toda llamada recursiva reduce estrictamente la medida de terminación (`0 <= m_rec < m_caller`)."],
              ["`ExactCast`", "`exact integer cast bounds`", "Que los casts estrechos (`.to_u64_exact` / `.to_i64_exact`) caben sin truncamiento en el tipo destino."],
              ["`Ensures`", "`postcondition (ensures)`", "Que toda ruta de retorno cumple cada `ensures` y los refinamientos `where` del retorno."],
              ["`StructInvariant`", "`struct invariant for <S>`", "Que los métodos verificados preservan cada `invariant` propio y de structs anidados."],
              ["`LoopInvariantInit`", "`loop invariant initiation`", "Que cada `invariant` de un `while` vale al entrar por primera vez al bucle."],
              ["`LoopInvariantPreserve`", "`loop invariant preservation`", "Que asumiendo `invariant && cond`, una iteración (y cada `next`) preserva `invariant`."],
              ["`LoopDecreases`", "`loop termination (decreases)`", "Que la medida `decreases` del bucle decrece estrictamente y sigue `>= 0`."],
              ["`ProofLemma`", "`proof lemma <nombre>`", "Que los argumentos de un lema dentro de `proof { ... }` satisfacen todas sus hipótesis."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Probado a escala: 319+ teoremas en `std/` y 49 en `examples/`",
            text: "El verificador nativo en Rust puro prueba actualmente más de **319 teoremas** en **44 módulos de `std/`** y verifica de punta a punta los ejemplos emblemáticos del repositorio: `examples/02_verified_ledger.dm` (**9/9** en ~26 ms), `examples/04_baremetal_uart_ringbuf.dm` (**16/16**), `examples/05_zero_copy_packet_parser.dm` (**7/7**) y `examples/06_slab_allocator_and_ffi.dm` (**17/17**)."
          },
          {
            type: "h3",
            text: "2. Certificados de auditoría (`--emit-cert`) y bloqueo anti-*spec-gaming* (`specs.lock`)"
          },
          {
            type: "p",
            text: "Usa `--emit-cert <dir>` para archivar informes legibles `<Modulo>.vir.txt`, y `--lock-specs` / `--check-lock` para congelar el hash SHA-256 de cada contrato, invariante y frontera `trusted`/`extern_spec` en CI:"
          },
          {
            type: "compare",
            leftTitle: "Certificado real (`--emit-cert`) de `02_verified_ledger.dm`",
            leftLang: "text",
            leftCode: "$ dm verify examples/02_verified_ledger.dm --emit-cert /tmp/certs\nVERIFIED examples/02_verified_ledger.dm\n  (module=VerifiedLedger, theorems=9/9, verifier=PASS, tcb_entries=0)\n\n# /tmp/certs/VerifiedLedger.vir.txt (extracto real):\n# Demantoid Native Formal Verification Certificate (module `VerifiedLedger`)\n# Engine: demantoid-verify pure-Rust exact LIA + GMI + Bitwise + MVS\n# Obligations: 9\n\n[PROVED] safe_div_div_safe_0 (division safety, 4 branches):\n  ((b != 0) && !(((a == -9223372036854775808) && (b == -1))))\n[PROVED] compute_fee_exact_cast_0 (exact integer cast bounds, 2 branches):\n  ((0 <= ((amount * bps) / 10000)) && (((amount * bps) / 10000) <= 18446744073709551615))\n[PROVED] compute_fee_ensures_0 (postcondition (`ensures`), 1 branch):\n  (let __let_11 = ((amount * bps) / 10000); (__let_11 <= amount))\n[PROVED] Ledger.transfer_by_index!_proof_lemma_0\n  (proof lemma `Seq.lemma_sum_two_updates`, 4 branches): ...\n[PROVED] Ledger.transfer_by_index!_ensures_0\n  (postcondition (`ensures`), 6 branches): ...\n\n# Summary: 9/9 proved in 26.34 ms",
            rightTitle: "Bloqueo anti-spec-gaming real (`--lock-specs` / `--check-lock`)",
            rightLang: "bash",
            rightCode: "# 1. Generar specs.lock tras revisión humana de contratos:\n$ dm verify clamp.dm --lock-specs specs/clamp.lock\nLOCKED specs.lock -> specs/clamp.lock\n  (972f56bb387f9ffec9c00866ec552e0e4fd40fcd81edab809970592bcd336567)\nVERIFIED clamp.dm (module=Main, theorems=1/1, verifier=PASS, tcb_entries=0)\n\n# 2. Alguien debilita `ensures res >= 0 && res <= 100` a `ensures res >= 0`\n# 3. En CI, `--check-lock` aborta antes de compilar:\n$ dm verify clamp.dm --check-lock specs/clamp.lock\nerror: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: 972f56bb387f9ffec9c00866ec552e0e4fd40fcd81edab809970592bcd336567\n  actual:   98143cd56c5404c0c90b5cfae6794c103f5582ae086f3d76772b40ff422f97ef"
          },
          {
            type: "h3",
            text: "3. Fronteras honestas: qué va en `verified` y qué conviene dejar fuera"
          },
          {
            type: "table",
            caption: "Qué demuestra `demantoid-verify` nativamente vs. qué conviene mantener fuera de `verified`",
            headers: ["Dominio / Construcción", "Soporte en `dm verify`", "Recomendación de diseño"],
            rows: [
              ["Aritmética entera exacta (`Int8..64`, `UInt8..64`, `Size`, `Int` en `spec`), LIA, GMI, `/` y `%`", "**Nativo completo**", "Núcleo ideal para contabilidad, índices, protocolos, calendarios y límites."],
              ["Bitwise (`&`, `|`, `^`, `<<`, `>>`), alineación potencia de 2, máscaras", "**Nativo completo**", "Perfecto para drivers MMIO, parsers binarios y bitfields."],
              ["Structs MVS, invariantes directos/anidados, `FixedArray`/`Array`/`Bytes` (McCarthy ROW)", "**Nativo completo**", "Usa índices disjuntos (`i != j`) y aritmética lineal en ring buffers."],
              ["ADTs (`Option`/`Result`/enums), `match` Or/Range, `while` con `invariant`/`decreases`/`forall`, recursión con `decreases`", "**Nativo completo**", "Usa `0...i` (exclusivo) en `forall` y acota siempre `decreases`."],
              ["`spec def` (`.sum`, `.count`) y `proof { Seq.lemma_sum_two_updates }`", "**Nativo completo**", "Conservación global y conteo de slots libres sin costo en runtime."],
              ["Punto flotante IEEE 754 (`Float32`/`Float64`)", "**Fuera del núcleo SMT**", "Mantén cálculos flotantes en funciones normales; verifica índices/tamaños en helpers `verified total def` (como `std.core.simd`)."],
              ["Operaciones heap de `String`/`StrView` (regex, formateo, JSON) e I/O / sockets", "**Opaco (fuera de `verified`)**", "Separa la capa de I/O y texto de la lógica matemática; valida una vez en la frontera con «Parse, Don't Validate»."],
              ["Bucles `while` sin `invariant`/`decreases` o recursión no acotada", "**Rechazado en `verified total`**", "Añade invariante y medida `decreases`, o mantén el bucle en una función normal fuera de `verified`."],
              ["Llamadas C FFI directas", "**Mediante `extern_spec`**", "Aísla en wrappers RAII con `trusted(reason: ...)` y audita con `dm audit` ([Cap. 8](#guide/c-ffi-auditoria))."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `dm verify` rechaza `a / b` cuando `a: Int64` y `b: NonZeroI64` si falta `requires !(a == Int64::MIN && b == -1)`?",
        options: [
          "Porque `NonZeroI64` solo funciona en enteros sin signo",
          "Porque en complemento a dos de 64 bits `Int64::MIN / -1` desborda y provoca una trampa de hardware (`#DE` / `SIGFPE`), por lo que `DivSafe` exige descartar ese par",
          "Porque `/` no está soportado en funciones `verified total def`",
          "Porque `b` debe ser una potencia de 2"
        ],
        answerIndex: 1,
        explanation:
          "La obligación `DivSafe` en enteros con signo verifica `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Sin esa guarda, `dm verify` entrega el contraejemplo exacto `a = -9223372036854775808, b = -1`."
      },
      {
        question: "En un bucle `while i < CAPACITY` que empieza en `i = 0`, ¿por qué `invariant forall k in 0..i: @used[k]` falla en `LoopInvariantInit` mientras que `0...i` funciona?",
        options: [
          "Porque `..` no es válido dentro de `forall`",
          "Porque `0..0` es inclusivo (`[0, 0]`) y exige probar `@used[0]` antes de inspeccionarlo, mientras que `0...0` es el rango vacío `[0, 0)` (verdadero por vacuidad)",
          "Porque `0...i` desactiva la comprobación de inicialización",
          "Porque `0..i` solo admite literales constantes"
        ],
        answerIndex: 1,
        explanation:
          "En Demantoid `a...b` es semiabierto `[a, b)` y `a..b` es inclusivo `[a, b]`. Al entrar con `i = 0`, los índices ya inspeccionados son `0...0` (ninguno); `0..0` incluye a `k = 0`."
      },
      {
        question: "Tras ejecutar `arr[i] = v` en un `FixedArray[Int64, 4]`, ¿qué precondición necesita `dm verify` (por los axiomas McCarthy ROW) para probar `ensures arr[j] == old(arr[j])`?",
        options: [
          "Ninguna, porque MVS siempre garantiza que `i` y `j` son distintos",
          "`requires i != j` (además de que ambos índices estén en rango), ya que `select(store(arr, i, v), j)` vale `v` cuando `i == j`",
          "`requires v == 0`",
          "Envolver `arr[j]` en un bloque `trusted`"
        ],
        answerIndex: 1,
        explanation:
          "MVS garantiza disjunción entre parámetros `mut` distintos, pero dos índices enteros `i` y `j` sobre el mismo array sí pueden coincidir (`i = 0, j = 0`). El axioma ROW exige `i != j`."
      },
      {
        question: "¿Qué ocurre si escribes un bloque `proof { Seq.lemma_sum_two_updates(...) }` dentro de una función que olvidó `requires i != j` o que viola la conservación del total?",
        options: [
          "`proof` actúa como `trusted` y fuerza a que la prueba pase",
          "`dm verify` rechaza el programa: comprueba primero todas las hipótesis del lema (`ProofLemma`: límites, `i != j` y deltas exactos) y luego verifica `ensures`",
          "El código compila pero lanza una excepción en runtime",
          "Solo se verifica si se pasa `--emit-cert`"
        ],
        answerIndex: 1,
        explanation:
          "`proof { ... }` jamás es un `trusted` disfrazado: emite una obligación `ProofLemma` verificada por el solver y se borra completamente al compilar."
      },
      {
        question: "¿Cuál es el propósito de `dm verify app.dm --check-lock specs/app.lock` en un pipeline de CI?",
        options: [
          "Verificar que el binario resultante no supere 1 MB",
          "Prevenir *spec gaming* comprobando que el hash SHA-256 canónico de todos los contratos, invariantes y fronteras TCB coincide exactamente con el lock aprobado",
          "Bloquear la versión de LLVM usada para compilar",
          "Generar automáticamente invariantes para bucles `while`"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` congela la huella SHA-256 de todos los contratos y entradas `trusted`/`extern_spec`; si alguien debilita un `ensures`, `--check-lock` falla inmediatamente antes incluso de correr el solver."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 7: OPTIMIZACIONES GUIADAS POR VERIFICACIÓN Y LLVM 23
  // ===========================================================================
  {
    slug: "optimizacion-llvm",
    part: "verificacion-rendimiento",
    number: 7,
    title: "Optimizaciones Guiadas por Verificación y Rendimiento Máximo en LLVM 23",
    shortTitle: "Optimización LLVM 23",
    level: "Avanzado",
    readMinutes: 19,
    cardSummary:
      "Descubre cómo las pruebas formales, los refinamientos where, la exclusividad MVS y no_alloc se traducen en código máquina LLVM 23 más rápido mediante @llvm.assume, atributos range, nsw/nuw, SIMD portátil, dispatch cpu y dm bench.",
    summary:
      "Cómo cada contrato probado por demantoid-verify, cada refinamiento where, las reglas MVS y no_alloc se traducen en demantoid-opt y LLVM 23 en @llvm.assume, range(iN lo, hi), nsw/nuw, noalias, willreturn, nofree, nosync, SIMD portátil (std.core.simd y Vec[T, N]), dispatch cpu, paralelismo automático y benchmarking multi-nivel con dm bench.",
    badges: ["LLVM 23", "@llvm.assume", "range(iN)", "SIMD", "dm bench"],
    sections: [
      // -----------------------------------------------------------------------
      // 7.1 PIPELINE INTERACTIVO
      // -----------------------------------------------------------------------
      {
        id: "pipeline-verificacion-llvm",
        title: "Del Verificador Formal al Optimizador LLVM 23",
        blocks: [
          {
            type: "concept",
            why: "En la mayoría de los lenguajes, añadir contratos, comprobaciones de dominio o invariantes penaliza la velocidad. En Demantoid la relación se invierte: **cuanto más demuestras estáticamente, más información matemática recibe LLVM 23 y más pequeño y rápido queda tu binario**.",
            when: "Usa `dm run` (`-O1`, con contratos activos en runtime) mientras desarrollas, y compila releases con `dm build --verified -O2` o `-O3` para eliminar chequeos redundantes y desbloquear toda la optimización IR.",
            how: "`demantoid-opt` pliega comparaciones ya probadas y calcula pureza en el grafo de llamadas (`memory(none)`, `willreturn`, `nofree`, `nosync`); luego `demantoid-codegen-llvm` emite hechos 100% sound (`@llvm.assume`, `range(iN lo, hi)`, `noalias`, `nsw`/`nuw`) hacia LLVM 23 + LTO."
          },
          {
            type: "pipeline",
            title: "Pipeline interactivo: De contratos `.dm` a binario nativo LLVM 23"
          },
          {
            type: "p",
            text: "Cuando compilas con `dm build --verified -O2` (o `-O3` / `-Ofast`), el compilador encadena tres motores en secuencia:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**`demantoid-opt` (`passes.rs` + `analysis.rs`):** ejecuta hasta 3 rondas de punto fijo en AST (plegado de constantes, propagación intra-bloque, simplificación algebraica, eliminación de comparaciones muertas probadas por refinamientos `where` mediante `simplify_verified_bounds_fn`, eliminación de funciones muertas) seguidas de un análisis interprocedural paralelo (en hilos cuando hay `>= 16` funciones) que calcula pureza, `willreturn`, `nofree`, `nosync`, `noalias`, `IntRangeBound`, bucles vectorizables y reducciones paralelas.",
              "**`demantoid-codegen-llvm` (`lib.rs`):** elide los chequeos redundantes en runtime de los contratos ya demostrados e inyecta hechos 100% *sound* en LLVM 23 IR (`@llvm.assume`, `noundef range(iN lo, hi)`, `noalias`, `readonly`, `nonnull dereferenceable(N) align A`, `nsw`/`nuw`, `getelementptr inbounds`, metadatos `!llvm.loop.vectorize.enable`).",
              "**Backend LLVM 23 (`opt` + LTO + `clang`/`lld`):** explota cada atributo e intrínseco para eliminar ramas muertas, promover valores a registros, vectorizar en AVX2/NEON/WASM SIMD y fusionar módulos con LTO `thin` o `full`."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.2 MATRIZ COMPLETA DE OPTIMIZACIONES DESBLOQUEADAS
      // -----------------------------------------------------------------------
      {
        id: "matriz-optimizaciones-llvm",
        title: "Matriz Completa de Optimizaciones Desbloqueadas por Verificación y Validación",
        blocks: [
          {
            type: "p",
            text: "Cada optimización emitida por `demantoid-opt` y `demantoid-codegen-llvm` está respaldada por una condición estricta de ***soundness*** para que jamás pueda introducir *Undefined Behavior* (UB). La siguiente tabla maestra mapea las **11 fuentes de garantías** del lenguaje a su representación exacta en LLVM 23:"
          },
          {
            type: "table",
            caption: "Mapa completo de garantías Demantoid → emisión LLVM 23 IR → pases desbloqueados",
            headers: ["#", "Garantía en Demantoid", "Emisión en `demantoid-opt` / LLVM 23 IR", "Condición de *soundness*", "Pases LLVM desbloqueados"],
            rows: [
              ["1", "`requires` verificado (top-level e `impl`)", "`call void @llvm.assume(i1 ...)` al inicio de la función/método.", "`--verified` (o `--no-runtime-contracts`) en `-O2`+, función no `trusted` y expresión `is_safe_assume_expr` (sin efectos, `old`, `forall` ni `spec`).", "Eliminación de ramas muertas, *Correlated Value Propagation* (CVP) y propagación de rangos."],
              ["2", "Refinamientos `where` en parámetros y retornos (`PositiveU64`, `BasisPoints`, `NonZeroI64`, inline)", "`@llvm.assume` + `noundef range(iN lo, hi)` + plegado AST en `simplify_verified_bounds_fn`.", "Parámetro no mutado, intervalo modular no vacío/no lleno (`lo != hi`) y contrato probado.", "`InstCombine`, `IPSCCP`, `CVP` y borrado de validaciones redundantes en AST e IR."],
              ["3", "Invariantes de `struct` (en `self` y parámetros struct de métodos verificados)", "`@llvm.assume` al entrar al método para cada cláusula segura del `invariant`.", "Método verificado no `trusted`, `self_nonnull` garantizado y campos reales del struct (`AssumeBaseTy::Struct`).", "Eliminación de *bounds checks* sobre `@head < N` y `@len <= N`."],
              ["4", "Invariantes de bucles `while` verificados (`invariant` + `decreases`)", "`@llvm.assume` en cabecera + `!llvm.loop.vectorize.enable` / `!llvm.loop.interleave.count`.", "Bucle en función `verified` acotado con `invariant`/`decreases` y cuerpo puro vectorizable.", "Vectorización SIMD automática, *loop unrolling* e *interleaving* específico por arquitectura."],
              ["5", "`ensures` de callees verificados y `extern_spec`", "`@llvm.assume` en el sitio de llamada + `range(iN lo, hi)` en `declare @c_sym` (preservando `tail call`).", "Callee `verified` o `extern_spec` con postcondición segura; en `extern_spec`, todos los `declare` del símbolo coinciden en rango.", "Propagación de rangos a través de fronteras de función y llamadas C FFI sin romper *tail calls*."],
              ["6", "Seguridad de división verificada (`DivSafe`)", "`@llvm.assume(rhs != 0)` y `!(lhs == MIN && rhs == -1)` antes de `sdiv`/`udiv`/`srem`.", "Función `verified` con `!runtime_contracts` en `-O2`+.", "LICM (*Loop-Invariant Code Motion*) y especulación segura de divisiones."],
              ["7", "`total def` (terminación probada)", "Atributos de función `willreturn nounwind` (y `mustprogress` en LLVM).", "Sin bucles no acotados ni contratos abortivos en runtime (`!has_rt_contracts`).", "DCE de llamadas sin uso, LICM y fusión de bucles."],
              ["8", "`pure` / análisis interprocedural de pureza (punto fijo en grafo de llamadas)", "`memory(none)`, `memory(read)`, `memory(argmem: write)` o `memory(read, argmem: readwrite)`.", "Ninguna escritura global, I/O ni llamada impura en todo el subgrafo transitivo de callees.", "CSE, GVN, *hoisting* fuera de bucles y memorización en registros."],
              ["9", "`no_alloc` y análisis `nofree` / `nosync`", "`nofree` y `nosync` propagados por el grafo de llamadas.", "Sin liberaciones heap (`free`/drops que liberen) ni primitivas de sincronización/hilos/atómicos en el subgrafo.", "Mantiene campos y punteros en registros a través de llamadas sin recargar memoria."],
              ["10", "MVS (`mut` disjunto, `Borrow`, `%self`, `%_ret`)", "`noalias`, `readonly`, `nonnull dereferenceable(N) align A`.", "Exclusividad `mut` comprobada por MVS + análisis interprocedural de aliasing en llamadas.", "SROA, eliminación de recargas y vectorización SIMD sin chequeos de aliasing en runtime."],
              ["11", "Inducción y rangos probados sin overflow (`IntRangeBound`)", "`add`/`sub`/`mul nsw`/`nuw` y `getelementptr inbounds`.", "`add_no_overflow`/`sub_no_overflow`/`mul_no_overflow` probados exactos en `i128` sobre los límites del tipo.", "*Scalar Evolution* (SCEV), reducción de fuerza y direccionamiento indexado óptimo."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Soundness estricto: cero UB en código no verificado o `trusted`",
            text: "`demantoid-codegen-llvm` **jamás** emite `@llvm.assume`, `range(...)` ni `nsw`/`nuw` contractual sobre funciones sin `verified`, sobre funciones `trusted`, ni cuando `runtime_contracts = true`. Además, `is_safe_assume_expr` filtra cualquier expresión que invoque métodos con efectos secundarios (incluso getters sin paréntesis como `opt.unwrap`), `old(...)`, `forall` o `spec def`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.3 COMPARATIVA REAL .DM -> LLVM 23 IR
      // -----------------------------------------------------------------------
      {
        id: "comparativa-dm-llvm-ir",
        title: "Comparativa Real: Código `.dm` Verificado → LLVM 23 IR Emitido",
        blocks: [
          {
            type: "p",
            text: "A continuación se muestra un módulo `no_alloc` real con refinamientos (`PositiveU64`, `BasisPoints`, inline `where`), `requires`, `mut` MVS y `verified total def`, comparado lado a lado con el **LLVM 23 IR real** producido por `dm build --verified -O3 --emit-llvm`:"
          },
          {
            type: "compare",
            leftTitle: "fast_finance.dm (`no_alloc` + `verified total`)",
            leftLang: "dm",
            leftCode: "module FastFinance\n  no_alloc\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Wallet\n  balance: UInt64\n  fees_paid: UInt64\nend\n\npub verified total def charge_fee!(\n  mut w: Wallet,\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> res: UInt64\n  requires amount <= 1_000_000_000\n  requires w.balance >= amount\n  requires w.fees_paid <= 1_000_000_000\n  ensures  res <= amount\n\n  fee = (amount * bps) / 10_000\n  w.balance   -= fee\n  w.fees_paid += fee\n  fee\nend\n\npub verified total def add_bounded(\n  a: UInt64 where a <= 1_000_000,\n  b: UInt64 where b <= 1_000_000\n) -> res: UInt64 where res <= 2_000_000\n  a + b\nend",
            rightTitle: "LLVM 23 IR real (`dm build --verified -O3 --emit-llvm`)",
            rightLang: "llvm",
            rightCode: "define noundef range(i64 0, 1000000001) i64 @dm_fn_charge_fee_bang(\n  ptr noalias nofree noundef nonnull align 8\n      captures(none) dereferenceable(16) %arg_w,\n  i64 noundef range(i64 1, 1000000001) %arg_amount,\n  i64 noundef range(i64 0, 10001) %arg_bps\n) local_unnamed_addr #0 {\nentry:\n  %t5 = load i64, ptr %arg_w, align 8\n  %t7 = icmp uge i64 %t5, %arg_amount\n  tail call void @llvm.assume(i1 %t7)\n  %t8 = getelementptr inbounds nuw i8, ptr %arg_w, i64 8\n  %t9 = load i64, ptr %t8, align 8\n  %t10 = icmp ult i64 %t9, 1000000001\n  tail call void @llvm.assume(i1 %t10)\n  %t17 = mul nuw nsw i64 %arg_bps, %arg_amount\n  %t18 = udiv i64 %t17, 10000\n  %t23 = sub i64 %t5, %t18\n  store i64 %t23, ptr %arg_w, align 8\n  %t27 = add nuw nsw i64 %t9, %t18\n  store i64 %t27, ptr %t8, align 8\n  ret i64 %t18\n}\n\n; Attrs: alwaysinline mustprogress nofree norecurse\n;        nosync nounwind willreturn memory(none)\ndefine noundef range(i64 0, 2000001) i64 @dm_fn_add_bounded(\n  i64 noundef range(i64 0, 1000001) %arg_a,\n  i64 noundef range(i64 0, 1000001) %arg_b\n) local_unnamed_addr #2 {\nentry:\n  %t37 = add nuw nsw i64 %arg_b, %arg_a\n  ret i64 %t37\n}"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`ptr noalias nofree noundef nonnull align 8 dereferenceable(16) %arg_w`:** proviene directamente de MVS (`mut w: Wallet`, tamaño 16 bytes, alineación 8) más `no_alloc` (`nofree`).",
              "**`range(i64 1, 1000000001) %arg_amount` y `range(i64 0, 10001) %arg_bps`:** combinan los refinamientos `PositiveU64` (`> 0`), `BasisPoints` (`<= 10_000`) y `requires amount <= 1_000_000_000` en intervalos semiabiertos LLVM 23; LLVM deduce además el rango del retorno `range(i64 0, 1000000001)`.",
              "**`tail call void @llvm.assume(i1 %t7)` y `%t10`:** inyectan `w.balance >= amount` y `w.fees_paid <= 1_000_000_000` sin emitir ninguna rama ni llamada a `@dm_contract_fail`.",
              "**`mul nuw nsw` y `add nuw nsw`:** al saber que `amount <= 10^9` y `bps <= 10^4`, el producto `<= 10^13` nunca desborda en 64 bits; en `add_bounded`, la función entera se reduce a **una única instrucción `add nuw nsw`** con `memory(none)` y `willreturn`."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.4 NIVELES DE OPTIMIZACIÓN, FLAGS CLI Y --OPT-REPORT
      // -----------------------------------------------------------------------
      {
        id: "niveles-flags-opt-report",
        title: "Niveles de Optimización, Flags CLI y Lectura de `--opt-report`",
        blocks: [
          {
            type: "concept",
            why: "Optimizar a ciegas no funciona: sin ver qué contratos se convirtieron en `@llvm.assume`, qué bucles se vectorizaron o si los chequeos de runtime se eliminaron de verdad, ajustar el rendimiento es pura adivinanza.",
            when: "Usa `-O1` (por defecto en `dm run`) para iteración rápida, `-O2` para builds de producción ágiles, `-O3 --verified` para máximo rendimiento, `-Os`/`-Oz` para firmware/Wasm, y `--opt-report` cada vez que audites rutas críticas.",
            how: "`--verified` ejecuta `demantoid-verify` primero y desactiva automáticamente los chequeos redundantes (`contracts=false`) a partir de `-O2`. Añadir `--opt-report` imprime el desglose exacto de pases, assumes/rangos emitidos y reducción de líneas IR."
          },
          {
            type: "table",
            caption: "Los 7 niveles de optimización de `dm build` y sus valores por defecto",
            headers: ["Nivel", "LLVM", "LTO por defecto", "Auto-parallel", "Fast-math", "Cuándo usarlo"],
            rows: [
              ["`-O0`", "0", "`none`", "`false`", "`false`", "Depuración rápida; desactiva `demantoid-opt` y conserva el flujo literal."],
              ["`-O1`", "1", "`none`", "`false`", "`false`", "Nivel por defecto de `dm run`: 1 ronda rápida de plegado AST + optimización ligera."],
              ["`-O2`", "2", "`thin`", "`false`", "`false`", "Nivel por defecto de `dm build`: 3 rondas AST + análisis completo + verificación→LLVM."],
              ["`-O3`", "3", "`full`", "`true`* (POSIX)", "`false`", "Máximo rendimiento: LTO completo, vectorización agresiva y auto-paralelización."],
              ["`-Os`", "2 (size)", "`thin`", "`false`", "`false`", "Binarios compactos manteniendo las optimizaciones de velocidad de `-O2`."],
              ["`-Oz`", "2 (minsize)", "`thin`", "`false`", "`false`", "Tamaño mínimo absoluto (firmware embebido, Wasm32, contenedores mínimos)."],
              ["`-Ofast`", "3", "`full`", "`true`* (POSIX)", "`true`", "Como `-O3` más reasociación/FMA flotante (`--fast-math`) para cálculo numérico."]
            ]
          },
          {
            type: "table",
            caption: "Flags clave de optimización e inspección en `dm build` (`crates/demantoid-cli/src/main.rs`)",
            headers: ["Flag CLI", "Comportamiento exacto"],
            rows: [
              ["`--verified`", "Ejecuta `demantoid-verify` antes de compilar (falla si algún teorema no pasa). En `-O2`/`-O3`/`-Os`/`-Oz`/`-Ofast` **desactiva automáticamente los chequeos redundantes en runtime** y desbloquea `@llvm.assume`, `range`, `willreturn`, `nofree` y `nsw`/`nuw`."],
              ["`--runtime-contracts` / `--no-runtime-contracts`", "Fuerza explícitamente mantener o eliminar las comprobaciones de contratos en runtime (anula el comportamiento automático de `--verified`)."],
              ["`--lto none|thin|full`", "Sobrescribe el modo LTO (*Link-Time Optimization*) por defecto del nivel elegido."],
              ["`--cpu <arch>` / `--features <f1,f2>`", "Ajusta el microprocesador objetivo (p. ej. `native`, `x86-64-v3`, `apple-m2`) y extensiones ISA (p. ej. `+avx2,+fma`)."],
              ["`--auto-parallel` / `--no-auto-parallel`", "Activa o desactiva la paralelización automática de bucles de reducción puros con pthreads."],
              ["`--par-threshold <n>`", "Umbral mínimo de iteraciones para lanzar hilos en un bucle paralelo (por defecto `262144`)."],
              ["`--fast-math`", "Permite transformaciones algebraicas flotantes agresivas fuera de IEEE estricto."],
              ["`--opt-report`", "Imprime el reporte completo `Demantoid Optimization Report` con conteo exacto de cada pase y reducción de líneas IR."],
              ["`--emit-llvm <f.ll>` / `--emit-llvm-unopt <f.ll>`", "Guarda el LLVM IR optimizado (tras `opt`) o el IR previo a `opt` emitido por `demantoid-codegen-llvm`."],
              ["`--emit-bc <f.bc>` / `--emit-asm <f.s>`", "Emite bitcode LLVM o ensamblador nativo del target seleccionado."]
            ]
          },
          {
            type: "h3",
            text: "Lectura de un `--opt-report` real"
          },
          {
            type: "p",
            text: "Esta es la salida **100% real** al compilar `programs/02_verified_bank_and_math.dm` con `--verified -O3 --opt-report` (produciendo un binario nativo final de apenas **12 KB**):"
          },
          {
            type: "code",
            lang: "text",
            title: "Salida real de `dm build programs/02_verified_bank_and_math.dm --verified -O3 --opt-report`",
            code: "VERIFIED programs/02_verified_bank_and_math.dm (4/4 theorems proved by native Demantoid verifier)\nBUILT programs/02_verified_bank_and_math.dm -> bin/bank (target=x86_64-pc-linux-gnu, opt=-O3, lto=full)\n=== Demantoid Optimization Report ===\n  Target:                      x86_64 (x86_64-pc-linux-gnu)\n  Opt Level:                   -O3 (LLVM -O3, LTO: full)\n  CPU:                         native\n  Features:                    (cpu default)\n  Flags:                       fast-math=false, auto-parallel=true (threshold=262144), contracts=false\n--- AST & Interprocedural Passes ---\n  Constants folded:            0\n  Constants propagated:        0\n  Algebraic simplifications:   0\n  Dead branches removed:       0\n  Dead stmts removed:          0\n  Dead fns eliminated:         62\n--- Semantic & Loop Analyses ---\n  Pure fns (memory(none)):     12\n  ReadOnly fns (memory(read)): 52\n  WillReturn fns:              59\n  NoFree fns (no_alloc/pure):  72\n  NoSync fns:                  77\n  Inline hints applied:        83\n  NoAlias params verified:     2\n  NonNull/Deref params:        97\n  Tail-recursive fns:          0\n  Vectorizable loops:          3\n  Verified bounded while loops: 0\n  Parallel reduction loops:    0\n--- Verification-Driven Optimizations ---\n  Assumes emitted:             29\n    Refinements assumed:       2\n    Struct invariants assumed: 0\n    Callee ensures assumed:    18\n  Range attrs emitted:         7\n  Proven nsw/nuw ops:          5\n  Verified elided checks:      0\n--- Backend & IR ---\n  Intrinsics lowered:          4\n  LLVM IR lines:               2461 -> 1190 (-51.6%)\n  Timing:                      ast=6ms, llvm=58ms (total=64ms)"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`Flags: ... contracts=false`:** confirma que `--verified` en `-O3` eliminó automáticamente los chequeos de contrato en runtime.",
              "**`Assumes emitted: 29` (`Refinements assumed: 2`, `Callee ensures assumed: 18`):** los contratos propios de `transfer!` y `apply_discount` más los `ensures` de `std.math` (`safe_div`, `clamp_i64`, `abs_i64`, `gcd`, `lcm`, `isqrt`) se convirtieron en 29 `@llvm.assume`.",
              "**`Range attrs emitted: 7` y `Proven nsw/nuw ops: 5`:** parámetros y retornos anotados con `range(i64 ...)` y aritmética sin desbordamiento (`sub nsw`, etc.).",
              "**`Pure: 12`, `ReadOnly: 52`, `WillReturn: 59`, `NoFree: 72`, `NoSync: 77`, `NoAlias: 2`, `NonNull/Deref: 97`:** análisis interprocedural sobre todo el módulo y las funciones usadas de `std.math` tras eliminar **62 funciones muertas**.",
              "**`LLVM IR lines: 2461 -> 1190 (-51.6%)`:** más de la mitad del IR desapareció en 58 ms de LLVM, generando un ejecutable nativo de **12 KB**."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.5 SIMD PORTÁTIL, PARALELISMO AUTOMÁTICO Y DM BENCH
      // -----------------------------------------------------------------------
      {
        id: "simd-paralelismo-bench",
        title: "SIMD Portátil (`std.core.simd`), Paralelismo Automático y `dm bench`",
        blocks: [
          {
            type: "concept",
            why: "Los bucles escalares desaprovechan entre 4× y 16× del ancho vectorial de tu CPU —y todos tus núcleos adicionales—, mientras que escribir ensamblador manual rompe la portabilidad entre x86-64, ARM64 y Wasm.",
            when: "Usa `std.core.simd` en kernels vectoriales portátiles (productos punto, matrices, filtros de imagen), `--auto-parallel` en reducciones numéricas puras grandes (`>= 262k` iteraciones) y `dm bench` para medir cada mejora empíricamente.",
            how: "`Vec4f64`/`Vec4f32`/`Vec4i32`/`Vec16u8` bajan directo a IR vectorial LLVM junto a helpers de alineación verificados formalmente (`simd.align4_down`); `--auto-parallel` divide reducciones `while` puras entre pthreads; `dm bench` compila y cronometra varios niveles `-O` a la vez."
          },
          {
            type: "h3",
            text: "1. Producto punto SIMD portátil con alineación verificada (`std.core.simd`)"
          },
          {
            type: "p",
            text: "`std.core.simd` es 100% `no_alloc` y combina tipos vectoriales portátiles (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`) con 5 helpers de índices verificados formalmente (`lane_clamp`, `align4_down`, `align16_down`, `chunks4`, `chunks16`) para que ni el bucle vectorial ni la cola escalar salgan nunca de rango:"
          },
          {
            type: "code",
            lang: "dm",
            title: "dot_simd.dm — Producto punto FMA en AVX2/NEON + cola escalar verificada",
            code: "module SimdDemo\nimport std.core.simd\n\ndef dot_f64_simd(xs: Array[Float64], ys: Array[Float64]) -> Float64\n  n = if xs.size < ys.size then xs.size else ys.size end\n  limit = simd.align4_down(n) # Helper verificado: limit <= n && (limit % 4) == 0\n  acc = Vec4f64.zero\n  i: Size = 0\n  while i < limit\n    vx = Vec4f64.from4(xs[i], xs[i + 1], xs[i + 2], xs[i + 3])\n    vy = Vec4f64.from4(ys[i], ys[i + 1], ys[i + 2], ys[i + 3])\n    acc = vx.fma(vy, acc)     # Emite FMA vectorial nativo\n    i += 4\n  end\n  total = acc.hsum\n  while i < n\n    total += xs[i] * ys[i]\n    i += 1\n  end\n  total\nend"
          },
          {
            type: "h3",
            text: "2. Reducciones auto-paralelas (`--auto-parallel`) y `dm bench`"
          },
          {
            type: "p",
            text: "En `-O3`/`-Ofast`, `demantoid-opt` detecta automáticamente bucles `Int64` paso `+1` con reducciones puras (`+=` o `*=`) y los paraleliza con pthreads siempre que `n >= --par-threshold` (por defecto `262144`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "reduccion_paralela.dm — Detectado como `Parallel reduction loops: 1`",
            code: "def sum_squares_par(n: Int64) -> Int64\n  acc: Int64 = 0\n  i: Int64 = 0\n  while i < n\n    acc += i * i\n    i += 1\n  end\n  acc\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilación con auto-paralelismo y benchmark multi-nivel con `dm bench`",
            code: "# Compilar con SIMD + paralelización automática (umbral 100k iteraciones) e inspeccionar reporte:\ndm build -O3 --auto-parallel --par-threshold 100000 --opt-report reduccion_paralela.dm -o bin/simd_par\n# => Parallel reduction loops: 1\n\n# Benchmark multi-nivel comparando O0, O2, O3 y Ofast (5 corridas por nivel):\ndm bench --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm"
          },
          {
            type: "table",
            caption: "Resultados reales de la suite `programs/17_stdlib_benchmarks.dm` (`-O2` vs `-O3`)",
            headers: ["Benchmark", "Baseline (`-O2`)", "Optimizado (`-O3`)", "Aceleración"],
            rows: [
              ["`matmul` 64×64 `Float64` (`Vec4f64` SIMD)", "1.055 ms", "0.676 ms", "**1.56×**"],
              ["`sha256_hex` (640 KB)", "4.775 ms", "2.707 ms (231 MB/s)", "**1.76×**"],
              ["`json_valid?` + `json_path_raw` (5k)", "8.481 ms", "4.598 ms", "**1.84×**"],
              ["`csv_get_by_header` (2k lookups)", "3.390 ms", "1.147 ms", "**2.96×**"],
              ["`RingBuf256` (200k push/pop, `no_alloc`)", "0.299 ms", "0.263 ms", "**1.14×**"],
              ["**Suite completa**", "**28.990 ms**", "**16.892 ms**", "**1.72× (-41.7%)**"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Regla de oro para perfiles de producción",
            text: "Durante el desarrollo usa `dm run` (`-O1`, compilación instantánea y contratos activos en runtime). Para producción o *releases* críticos, pasa siempre por `dm build --verified -O3 --opt-report` (verificado en CI con `specs.lock` y `dm audit`, ver [Cap. 10](#guide/tooling-testing-lsp)) para unir pruebas matemáticas y velocidad máxima."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.6 SIMD NATIVO `Vec[T, N]`, `dispatch cpu`, `saturating do` Y 128-BIT
      // -----------------------------------------------------------------------
      {
        id: "hardware-x86-arm64-simd-cpu",
        title: "Instrucciones Complejas x86_64 y ARM64: SIMD `Vec[T, N]`, `dispatch cpu`, `saturating do` y 128-bit",
        blocks: [
          {
            type: "concept",
            why: "La auto-vectorización no puede expresar instrucciones especializadas —como permutaciones `pshufb`/`tbl`, búsqueda `pmovmskb`, suma saturada de píxeles (`paddusb`/`uqadd`), CRC32C/AES-NI por hardware o `cmpxchg16b` de 128 bits—, y compilar con `-C target-cpu=native` provoca `SIGILL` en CPUs más antiguas.",
            when: "Usa `Vec[T, N]` nativo (`u8x16`..`f64x4`), `saturating do`, `Int128`/`UInt128`, `Float16`/`BFloat16` y `dispatch cpu` / `#[multiversion]` al escribir parsers ultrarrápidos, códecs, pipelines de audio/imagen, criptografía o estructuras lock-free.",
            how: "Demantoid ofrece sintaxis segura y portable que baja directo a instrucciones reales de x86_64 y ARM64. Cada rama `dispatch cpu` y cada variante `#[multiversion]` se aísla en un helper `noinline` con su `target-features` exacto, despachado una sola vez con `CPUID`/`AT_HWCAP` para que un mismo binario corra seguro en cualquier máquina."
          },
          {
            type: "table",
            caption: "Mapa de características del lenguaje a instrucciones reales de hardware x86_64 y ARM64 (verificadas contra `llc -O2`)",
            headers: ["Característica / Sintaxis", "x86_64 emitido", "ARM64 (AArch64) emitido", "Uso principal"],
            rows: [
              ["`Int128` / `UInt128` + `.widening_mul` / `.carrying_add` / `.borrowing_sub` / `.div_rem_u64`", "`mulq` / `mulx` / `adcq` / `sbbq` / `divq`", "`mul` + `umulh` / `adds`+`adcs` / `subs`+`sbcs`", "Finanzas exactas, timers TSC/HPET, criptografía y bigints sin overflow."],
              ["`Float16` (`_f16`) / `BFloat16` (`_bf16`)", "Conversión `f16c` / `avx512bf16` / soft-FP", "FP16 / BF16 nativo ARMv8.2+", "Inferencia IA/ML, gráficos HDR y compresión de tensores."],
              ["`Vec[T, N]` (`u8x16`..`f64x4`), `.shuffle`, `.bitmask`, `.fma`, `.dot_i8x16`", "`pshufb`/`vpshufb`, `pmovmskb`, `vfmadd*`, SSE/AVX2", "`tbl`, extracción NEON, `fmla`, `sdot`", "Parsers ultrarrápidos (JSON/UTF-8), swizzle BGRA↔RGBA, IA cuantizada."],
              ["`saturating do ... end` (escalares y SIMD)", "`paddusb`/`psubusb` (`@llvm.uadd.sat.*`)", "`uqadd`/`uqsub`/`sqadd`/`sqsub`", "Procesamiento de píxeles, audio PCM y contadores sin wrap-around."],
              ["`for bit in mask.ones`", "`tzcnt` + `blsr` (`mask & (mask - 1)`)", "`rbit`+`clz` + despeje de bit", "Recorrido de bitmaps de páginas sucias, IRQ masks y resultados de `.bitmask`."],
              ["`dispatch cpu` / `#[target_feature]` / `#[multiversion]`", "Detección única `CPUID` + helper `noinline` con `+avx2,+sse4.2,+crc32,+aes,+bmi2`", "Detección `AT_HWCAP`/`sysctl` + helper con `+neon,+crc,+aes,+pmull`", "Binarios portables que activan AVX2/AES-NI/CRC32C/NEON en runtime sin SIGILL."],
              ["`#[repr(C, align(N))]` / `AtomicU128` (`Atomic.*_u128`)", "`lock cmpxchg16b` (`+cx16`)", "`casp` (`+lse`) / `ldaxp`+`stlxp`", "Colas lock-free sin ABA (puntero + generación), aislamiento de cache-lines (`align(64)`)."],
              ["`x.rotl`/`rotr`, `x.bit_reverse`, `x.pext`/`pdep`, `a.clmul(b)`", "`rol`/`ror`, `pext`/`pdep` (BMI2), `pclmulqdq`", "`ror`, `rbit`, fallback BMI2, `pmull`", "Page tables, curvas/GHASH/GCM, CRC y compresión de bits."],
              ["`Cpu.spin_hint`, `Cpu.cycles`, `Mem.prefetch_*`, `Mem.stream_store_*` / `stream_copy!`", "`pause`, `rdtsc`, `prefetcht0`, `movnti`", "`yield`, `mrs ..., CNTVCT_EL0`, `prfm`, stores streaming", "Spinlocks eficientes, telemetría ns, prefetch y copias framebuffer sin ensuciar L1/L2/L3."],
              ["`CryptoHw.*` (`std.core.checksum.crc32c`, `std.crypto.aes256_encrypt_block`)", "`crc32q`/`crc32b`, `aesenc`/`aesenclast`/`aesdec`", "`crc32cx`/`crc32cb`, `aese`+`aesmc`", "Checksums de almacenamiento/red y cifrado AES-256-GCM acelerados por hardware."]
            ]
          },
          {
            type: "h3",
            text: "1. Despacho por CPU en runtime: `#[multiversion]`, `saturating do` y `dispatch cpu`"
          },
          {
            type: "code",
            lang: "dm",
            title: "cpu_dispatch_simd.dm — SIMD saturado portable y CRC32C acelerado por hardware",
            code: "# Multiversioning automático: clona variantes y despacha por CPU en runtime\n#[multiversion(\"x86_64:avx2,fma\", \"x86_64:sse4.2\", \"aarch64:neon\")]\ndef contar_saturados(a: u8x16, b: u8x16) -> UInt64\n  c = saturating do\n    a + b                      # PADDUSB en x86_64 / UQADD en ARM64\n  end\n  (c == 255_u8).bitmask.popcount\nend\n\n# Despacho explícito por CPU con aislamiento de target-features\ndef crc32c_word(seed: UInt32, x: UInt64) -> UInt32\n  dispatch cpu\n    when x86_64(\"sse4.2\")\n      CryptoHw.crc32c_u64(seed, x)     # Emite `crc32q` aislado con +sse4.2,+crc32\n    when aarch64(\"crc\")\n      CryptoHw.crc32c_u64(seed, x)     # Emite `crc32cx` aislado con +crc\n    else\n      CryptoHw.crc32c_u64(seed, x)     # Fallback portable\n  end\nend"
          },
          {
            type: "h3",
            text: "2. Aritmética 128-bit, `Float16`/`BFloat16`, `.bitmask` + `mask.ones` y `AtomicU128`"
          },
          {
            type: "code",
            lang: "dm",
            title: "primitivas_hardware.dm — Doble ancho, búsqueda SIMD de bytes y atómicos de 128 bits",
            code: "import std.core.cpu\nimport std.core.mem\nimport std.sync.atomic\n\n#[repr(C, align(16))]\nstruct TaggedHead\n  ptr_addr: UInt64\n  gen: UInt64\nend\n\ndef demo_hardware -> Int64\n  # Aritmética 128-bit y doble ancho con destructuring `(lo, hi)`\n  (lo, hi) = 0xFFFF_FFFF_FFFF_FFFF_u64.widening_mul(2_u64)\n  (q, r)   = (100_000_000_000_000_000_000_u128).div_rem_u64(1_000_000_000_u64)\n\n  # Media precisión Float16 / BFloat16\n  h: Float16   = 1.5_f16 + 2.5_f16\n  bf: BFloat16 = 3.0_bf16 * 4.0_bf16\n\n  # Búsqueda SIMD de comillas + bucle `mask.ones` (TZCNT + BLSR, 0 heap)\n  buf: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)\n  buf[2] = 34_u8; buf[11] = 34_u8\n  mask = (u8x16.from_array(buf) == 34_u8).bitmask\n  pos_sum: UInt64 = 0_u64\n  for bit in mask.ones\n    pos_sum += bit\n  end\n\n  # Atómico 128-bit (LOCK CMPXCHG16B / ARM64 CASP) + telemetría de ciclos\n  atom = AtomicU128.new(1_u128)\n  _ = atom.compare_exchange!(1_u128, 2_u128)\n  t0 = Cpu.cycles\n  Cpu.spin_hint\n  t1 = Cpu.cycles\n\n  puts \"lo=#{lo} hi=#{hi} q=#{q} r=#{r} h=#{h.to_f64} bf=#{bf.to_f32} pos=#{pos_sum} dt=#{t1 - t0} align=#{Mem.align_of[TaggedHead]()}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Seguridad contra SIGILL en `dispatch cpu` y `#[multiversion]`",
            text: "Cada rama `when arch(\"feat\")` de `dispatch cpu` y cada variante de `#[multiversion]` se extrae a una función auxiliar `noinline` con el atributo LLVM `\"target-features\"` exacto. Así LLVM nunca filtra instrucciones AVX2/SSE4.2/AES-NI/CRC al cuerpo base de la función, garantizando que el mismo binario ejecute seguro en cualquier CPU y active la ruta rápida cuando el hardware lo soporte."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cómo garantiza `dispatch cpu` que una instrucción AVX2 o AES-NI no provoque `SIGILL` en una CPU que no la soporta?",
        options: [
          "Capturando la señal `SIGILL` con un manejador POSIX",
          "Detectando las capacidades reales en runtime (`CPUID`/`AT_HWCAP` con caché atómico) y aislando cada rama `when` en un helper `noinline` con su propio atributo LLVM `target-features`",
          "Recompilando el binario con JIT en tiempo de ejecución",
          "Forzando `-C target-cpu=native` en todos los targets"
        ],
        answerIndex: 1,
        explanation:
          "El aislamiento en helpers `noinline` con `target-features` impide que LLVM hoistee instrucciones avanzadas fuera del branch de detección de CPU."
      },
      {
        question: "¿Qué sucede automáticamente con los chequeos de contratos en runtime cuando ejecutas `dm build --verified -O3 app.dm` (sin pasar `--runtime-contracts`)?",
        options: [
          "Se mantienen activos en runtime y duplican el tiempo de ejecución",
          "Tras pasar `demantoid-verify`, los chequeos redundantes en runtime se eliminan (`contracts=false`) y los contratos probados se inyectan como `@llvm.assume`, `range(...)` y `nsw`/`nuw`",
          "Solo se eliminan si el archivo usa `no_alloc`",
          "Se convierten en advertencias impresas por `stderr`"
        ],
        answerIndex: 1,
        explanation:
          "En `-O2`/`-O3`/`-Os`/`-Oz`/`-Ofast`, `--verified` demuestra primero las obligaciones y luego desactiva automáticamente los chequeos redundantes en runtime para desbloquear todas las optimizaciones guiadas por pruebas (a menos que pidas explícitamente `--runtime-contracts`)."
      },
      {
        question: "¿Qué combinación de atributos LLVM emite `demantoid-codegen-llvm` para un parámetro `mut w: Wallet` (struct de 16 bytes) en un módulo `no_alloc`?",
        options: [
          "`ptr %arg_w` sin atributos",
          "`ptr noalias nofree noundef nonnull align 8 dereferenceable(16) %arg_w`",
          "`ptr volatile readnone %arg_w`",
          "`ptr byval %arg_w` con copia en heap"
        ],
        answerIndex: 1,
        explanation:
          "La exclusividad `mut` de MVS aporta `noalias` y `nonnull dereferenceable(16) align 8`, y `no_alloc` (junto al análisis `nofree`) añade `nofree`, permitiendo a LLVM mantener campos en registros sin alias checks."
      },
      {
        question: "¿Por qué `verified total def` permite a LLVM 23 añadir el atributo `willreturn` (junto con `nounwind`)?",
        options: [
          "Porque `total` prohíbe devolver `Unit`",
          "Porque `total` garantiza terminación finita (bucles y recursión con `decreases`) y la verificación descarta traps, asegurando que la llamada siempre retorna",
          "Porque `total` fuerza `alwaysinline` en toda función",
          "Porque `total` activa `--fast-math`"
        ],
        answerIndex: 1,
        explanation:
          "En LLVM, una llamada sin `willreturn` podría entrar en un bucle infinito y por tanto no puede eliminarse aunque su resultado no se use ni moverse fuera de un bucle (LICM). `total` prueba la terminación."
      },
      {
        question: "¿Qué flag de `dm build` ajusta el número mínimo de iteraciones para que un bucle de reducción puro se ejecute en paralelo con `--auto-parallel`?",
        options: [
          "`--parallel-threshold <n>`",
          "`--par-threshold <n>` (valor por defecto `262144`)",
          "`--threads <n>`",
          "`--simd-width <n>`"
        ],
        answerIndex: 1,
        explanation:
          "El flag exacto en `crates/demantoid-cli/src/main.rs` es `--par-threshold <n>` (con valor por defecto `262144` iteraciones) junto a `--auto-parallel`."
      }
    ]
  }
];
