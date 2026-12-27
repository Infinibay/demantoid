// Documentación de Demantoid — Bloque 1: Fundamentos del Lenguaje (Capítulos 1.1 – 1.5)
// Cargado antes de website/data/es/guide.js

window.DEMANTOID_BLOCK1_ES = [
  // ===========================================================================
  // CAPÍTULO 1.1: SINTAXIS, VARIABLES, CONSTANTES Y TIPOS PRIMITIVOS
  // ===========================================================================
  {
    slug: "syntax-and-primitives",
    part: "bloque-1",
    number: "1.1",
    title: "Sintaxis, Variables, Constantes y Tipos Primitivos",
    shortTitle: "Sintaxis y Primitivos",
    level: "Principiante",
    readMinutes: 14,
    cardSummary:
      "Reglas léxicas, enlaces inmutables vs mut, const en tiempo de compilación, catálogo completo de primitivos (Int8..Int128, FP8/FP4), sufijos literales, máscaras XOR y precedencia.",
    summary:
      "Estructura léxica de Demantoid, `const` frente a variables locales y parámetros `mut` exclusivos, catálogo completo de tipos primitivos incluyendo enteros de 128 bits y formatos OCP FP8/FP4, conversiones numéricas explícitas, operadores bit a bit sin `~` unario y la tabla completa de 18 niveles de precedencia.",
    badges: ["Primitivos", "FP8 / FP4", "Bit a bit", "Precedencia"],
    sections: [
      {
        id: "lexical-bindings-const",
        title: "Reglas Léxicas, Variables, `mut` y `const` en Tiempo de Compilación",
        blocks: [
          {
            type: "p",
            text: "Demantoid utiliza **saltos de línea como terminadores de sentencia** y delimitadores estilo Ruby (`def ... end`, `if ... end`), sin llaves para bloques de sentencias ni puntos y comas obligatorios (aunque `;` permite separar varias sentencias en una misma línea). Los comentarios de línea comienzan con `#` hasta el final de la línea."
          },
          {
            type: "p",
            text: "Los enlaces siguen **Semántica de Valores Mutables (MVS)**: **las variables locales son mutables por defecto** (`x = 1; x += 1`, o con tipo explícito `mask: UInt32 = 0xFF_u32`). Escribir `mut` en una declaración local es opcional y `dm fix` lo limpia automáticamente. Los parámetros de función, en cambio, son **préstamos inmutables por defecto**: mutar el valor del llamador exige anotar `mut` tanto en la firma como en el sitio de llamada para garantizar exclusividad y emitir `noalias` en LLVM (ver [Cap. 3.1](#guide/mvs-ownership-raii))."
          },
          {
            type: "p",
            text: "Las constantes de módulo en tiempo de compilación usan `const NOMBRE: Tipo = expr` (privadas por defecto; antepón `pub const` para exportarlas). Al evaluarse en compilación, pueden utilizarse como longitudes de `FixedArray[T, N]`, patrones de `match` y cotas en contratos formales."
          },
          {
            type: "concept",
            why: "Separar la mutabilidad local de `mut` en la frontera de funciones elimina el aliasing accidental y permite a LLVM emitir atributos `noalias` y `readonly` sin anotaciones de lifetimes `<'a>`.",
            when: "Usa `const` para límites de protocolo o dominio, `x = expr` para estado local y `mut x: T` en parámetros siempre que una función modifique datos del llamador in-place.",
            how: "El parser trata los saltos de línea como fin de sentencia salvo cuando la expresión queda claramente abierta (operador binario al final, `(`, `[`, `{` abiertos o un pipeline `|>` al inicio de la línea siguiente)."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si reasigno una variable dentro de `if`/`for`, cambio su tipo o me paso de rango?",
            text: "(1) **Reasignación frente a shadowing:** escribir `x = 10` dentro de un `if` o `for` **reasigna** la variable `x` externa si ya existe en un ámbito envolvente (solo crea una variable nueva si `x` no existía antes). (2) **Tipo estático fijo:** una vez inferido o declarado, el tipo nunca cambia — asignar un `String` a una variable `Int64` falla en `dm check`. (3) **`const` y literales fuera de rango:** `const` exige expresiones constantes evaluables en compilación, y los literales fuera de rango como `x: UInt8 = 300` son rechazados por `dm check`."
          }
        ]
      },
      {
        id: "primitive-type-catalog",
        title: "Catálogo Completo de Tipos Primitivos",
        blocks: [
          {
            type: "p",
            text: "Cada primitivo de Demantoid tiene un **ancho de bits exacto** y es `Copy` (se pasa en registros o pila con cero asignaciones en el heap). La gran mayoría del código de aplicaciones solo necesita cinco **tipos cotidianos**, mientras que el código de sistemas, protocolos binarios e IA/ML/GPU dispone de enteros de ancho exacto, aritmética de 128 bits y formatos OCP FP8/FP4 ([Cap. 5.4](#guide/gpu-compute-and-ml))."
          },
          {
            type: "table",
            caption: "Tipos cotidianos que usarás en el 95% de tu código Demantoid",
            headers: ["Tipo (alias)", "Ancho", "Formato / Semántica", "Uso principal"],
            rows: [
              ["`Int64` (`Int`, `I64`)", "8 B", "Entero con signo en complemento a dos (`-2^63 .. 2^63 - 1`)", "Tipo por defecto para literales enteros (`count = 42`)."],
              ["`Float64` (`Float`, `F64`)", "8 B", "IEEE 754 binary64", "Tipo por defecto para literales flotantes (`pi = 3.14`)."],
              ["`Bool`", "1 B", "`true` o `false`", "Predicados (`?`), condiciones de rama y contratos lógicos."],
              ["`Char`", "4 B", "Escalar Unicode (`U+0000 .. U+10FFFF`)", "Caracteres individuales (`'A'`, `'é'`, `'\\n'`)."],
              ["`String` / `StrView`", "24 B / 16 B", "UTF-8 propietario (SSO 23B + ARC COW) / vista de 2ª clase", "Todo texto almacenado (`String`) y parámetros de solo lectura (`StrView`, [Cap. 2.4](#guide/strings-and-views))."],
              ["`Unit` (`Void`)", "0 B", "Valor único `Unit`", "Procedimientos sin dato de retorno y `Result[Unit, E]`."]
            ]
          },
          {
            type: "table",
            caption: "Tipos primitivos de sistemas, ancho exacto y ML/GPU",
            headers: ["Tipo (alias)", "Ancho", "Rango / Formato", "Uso principal"],
            rows: [
              ["`Int8` (`I8`), `Int16` (`I16`), `Int32` (`I32`)", "1, 2, 4 B", "Enteros con signo de ancho fijo (`_i8`, `_i16`, `_i32`)", "Protocolos binarios, structs compactos e interoperabilidad C ABI."],
              ["`Int128` (`I128`)", "16 B", "`-2^127 .. 2^127 - 1` (`_i128`)", "Finanzas sin desbordamiento, acumuladores amplios y verificación formal."],
              ["`UInt8` (`U8`, `Byte`) .. `UInt64` (`UInt`, `U64`)", "1, 2, 4, 8 B", "Sin signo (`0 .. 2^n - 1`)", "Bytes (`UInt8`), puertos (`UInt16`), MMIO/CRC (`UInt32`), hashes/IDs (`UInt64`)."],
              ["`UInt128` (`U128`)", "16 B", "`0 .. 2^128 - 1` (`_u128`)", "Aritmética de doble ancho `widening_mul`, UUIDs, IPv6, `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize` / `ISize`", "Ancho de puntero (8 B en 64-bit)", "Entero sin signo (`Size`/`USize`) o con signo (`ISize`) del ancho de dirección", "Longitudes de colecciones, índices, cotas de `FixedArray` y `size_t` / `ptrdiff_t` de C."],
              ["`Float32` (`F32`)", "4 B", "IEEE 754 binary32 (`_f32`)", "DSP, gráficos, SIMD `f32x4`/`f32x8` y kernels GPU."],
              ["`Float16` (`F16`), `BFloat16` (`BF16`)", "2 B / 2 B", "LLVM `half` (`_f16`) y `bfloat` (`_bf16`)", "Pesos de inferencia/entrenamiento ML, gráficos HDR y SIMD `f16x8`/`bf16x8`."],
              ["`Float8E4M3` (`FP8`), `Float8E5M2`", "1 B / 1 B", "OCP FP8 (E4M3 para pesos/activaciones, E5M2 para gradientes)", "Cómputo tensorial de baja precisión y cuantización con `.to_f8e4m3` / `.to_f8e5m2` / `.to_f32`."],
              ["`Float4E2M1` (`FP4`), `Float4x2` (`FP4x2`)", "4 bits / 1 B empaquetado", "OCP FP4; `Float4x2.pack(lo, hi)` empaqueta dos FP4 en 1 byte (`.lo`, `.hi`)", "Empaquetado sub-byte de pesos LLM y kernels GPU cuantizados."],
              ["`RawPtr` (`Ptr`)", "Ancho de puntero", "Puntero opaco de C (`void *`)", "Handles de C dentro de `extern_spec` y `trusted(reason: ...)` ([Cap. 4.4](#guide/c-ffi-and-audit))."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Cero conversiones implícitas con pérdida (narrowing)",
            text: "Demantoid **nunca** trunca ni cambia el signo silenciosamente (`u8: UInt8 = un_i64` es un error de compilación). Convierte siempre de forma explícita con `.to_i8`..`.to_i128`, `.to_u8`..`.to_u128`, `.to_f16`, `.to_bf16`, `.to_f32`, `.to_f64`, `.to_f8e4m3`, `.to_f8e5m2` o `.to_f4`. En funciones `verified`, usa `.to_u64_exact` / `.to_i64_exact` para demostrar estáticamente que no hay truncamiento."
          }
        ]
      },
      {
        id: "literals-bitwise-precedence",
        title: "Literales, Operadores Bit a Bit (Sin `~`) y Precedencia",
        blocks: [
          {
            type: "p",
            text: "Los literales numéricos admiten separadores visuales `_`, cuatro bases enteras (`10_000`, `0xFF_u8`, `0b1010_u64`, `0o755`), notación científica (`1.5e-6_f64`) y sufijos de ancho explícito (`_i8`..`_i128`, `_u8`..`_u128`, `_f16`, `_bf16`, `_f32`, `_f64`). Los literales sin sufijo utilizan **inferencia bidireccional**: adoptan el tipo esperado en declaraciones (`energia: UInt64 = 100`), comparaciones (`energia > 0`), aritmética (`energia -= 10`) y argumentos sin necesidad de sufijos repetitivos; sin contexto esperado, los enteros toman `Int64` y los flotantes `Float64`. Entre variables ya tipadas, las conversiones `Float <-> Int` son siempre explícitas."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Por qué Demantoid no tiene operador unario `~`",
            text: "En C y C++, el `~` unario dispara promociones implícitas a `int`, provocando errores sutiles de extensión de signo en máscaras de 8 o 16 bits. Demantoid omite `~` por completo: invierte bits explícitamente con XOR (`^`) y una máscara del ancho exacto — **`UInt8`:** `x ^ 0xFF_u8`, **`UInt16`:** `x ^ 0xFFFF_u16`, **`UInt32`:** `x ^ 0xFFFFFFFF_u32`, **`UInt64`:** `x ^ 0xFFFFFFFFFFFFFFFF_u64`. Todos los operadores binarios (`&`, `|`, `^`, `<<`, `>>`) funcionan en todos los anchos (8..128 bits) y los entiende nativamente `dm verify`."
          },
          {
            type: "table",
            caption: "Tabla completa de precedencia de operadores (Nivel 1 liga más fuerte, Nivel 18 más externo)",
            headers: ["Nivel", "Operadores / Formas", "Asoc.", "Notas"],
            rows: [
              ["**1**", "`.f`, `.m()`, `?.`, `[i]`, `(args)`, `::`, `with { ... }`, `do ... end`, `{ ... }`", "Izq.", "Acceso a miembros, encadenamiento opcional `?.` sobre `Option`, llamadas, indexado/slicing, actualización funcional y bloques."],
              ["**2**", "`!`, `-` unario, `try`, `take`, `mut`, prefijos `..b` / `..=b` / `...b`", "Der.", "`try` propaga `Err`; `take` transfiere propiedad; **no existe `~` unario**."],
              ["**3**", "`*`, `/`, `%`", "Izq.", "Multiplicativos (`/` y `%` generan obligaciones `DivSafe` en código `verified`)."],
              ["**4**", "`+`, `-`", "Izq.", "Aditivos (compilan a aritmética saturante dentro de `saturating do ... end`)."],
              ["**5**", "`<<`, `>>`", "Izq.", "Desplazamientos de bits; `<<` también concatena in-place sobre `mut String`."],
              ["**6 – 8**", "`&` (6), `^` (7), `|` (8)", "Izq.", "AND, XOR y OR bit a bit (mayor precedencia que comparaciones, a diferencia de C)."],
              ["**9**", "`..`, `..=`, `...` (y postfijo `a..`)", "No asoc.", "Rangos estilo Ruby: `..` y `..=` son inclusivos `[a, b]`; `...` es exclusivo `[a, b)`."],
              ["**10**", "`==`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`, `!in`", "Encadenable", "Comparaciones encadenadas (`0 <= x <= 8`) y pruebas de pertenencia."],
              ["**11 – 12**", "`&&` (11), `||` (12)", "Izq.", "Lógica booleana en cortocircuito (propaga narrowing de `Option` al lado derecho)."],
              ["**13**", "`??`", "Der.", "Coalescencia perezosa en `Option[T]` (`a ?? b ?? default`)."],
              ["**14**", "`cond ? a : b`", "Der.", "Expresión condicional ternaria."],
              ["**15**", "`|>`", "Izq.", "Operador pipeline (`x |> f(1)` → `f(x, 1)`)."],
              ["**16**", "`==>`", "Der.", "Implicación lógica (`P ==> Q`) para contratos formales."],
              ["**17**", "`or return`, `or next`, `or break`, `or do ... end`, `or expr`", "Izq.", "Respaldo de control de flujo sobre `Option` y `Result`."],
              ["**18**", "`=`, `+=`, `-=`, `*=`, `/=`, `??=`", "Der.", "Asignación simple, compuesta y asignación coalescente perezosa."]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "¿Qué pasa en runtime si hay overflow, división por cero o casts fuera de rango?",
            text: "(1) **Aritmética entera:** los operadores `+`, `-`, `*` por defecto compilan a aritmética nativa en complemento a dos (y `/` o `%` por cero producen trap en hardware); cuando necesites protección explícita usa métodos `checked_*` (que devuelven `Option`), bloques `saturating do ... end` (aritmética saturante), o funciones `verified` donde `dm verify` exige pruebas `DivSafe` y de no-overflow. (2) **Casts explícitos:** conversiones como `300.to_u8` o `(-5).to_u8` truncan/envuelven en complemento a dos salvo que acotes antes (como `clamp_u8` abajo) o uses `.to_u64_exact` en código `verified`. (3) **Desplazamientos y flotantes:** `>>` es aritmético (conserva el signo) en enteros con signo y lógico (rellena con ceros) en sin signo; los flotantes siguen IEEE-754 (`NaN != NaN`, `1.0 / 0.0 == Inf`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "primitives_and_bits.dm — Literales, FP8/FP4x2, conversiones y máscaras XOR",
            doctest: true,
            code: "module PrimitivesAndBits\n\nconst MAX_PORTS: Int64 = 65_535\nconst BYTE_MASK: UInt32 = 0xFF_u32\n\ndef clamp_u8(val: Int64) -> UInt8\n  if val < 0\n    0_u8\n  elsif val > 255\n    255_u8\n  else\n    val.to_u8\n  end\nend\n\ndef invert_low_byte(flags: UInt32) -> UInt32\n  # Sin `~` unario en Demantoid: invierte con una máscara XOR del ancho exacto\n  (flags ^ 0xFFFFFFFF_u32) & BYTE_MASK\nend\n\ndef main -> Int64\n  # Anchos explícitos y las 4 bases enteras\n  dec_count: Int64 = 10_000\n  hex_byte: UInt8 = 0xAF_u8\n  bin_flags: UInt64 = 0b1010_0101_u64\n  oct_mode: UInt32 = 0o755_u32\n  wide: UInt128 = 0x1_0000_0000_0000_0000_u128\n\n  # Flotantes + media precisión + OCP FP8/FP4\n  pi: Float64 = 3.1415926535_f64\n  half_val: Float16 = 1.5_f16\n  bf_val: BFloat16 = 2.0_bf16\n  fp8: Float8E4M3 = 1.5_f32.to_f8e4m3\n  packed: Float4x2 = Float4x2.pack(1.0_f32.to_f4, 2.0_f32.to_f4)\n\n  # Conversiones explícitas (sin truncamiento silencioso)\n  clamped = clamp_u8(300)\n  inverted = invert_low_byte(0x0F_u32)\n  total_f64 = pi + half_val.to_f64 + bf_val.to_f64 + fp8.to_f64 + packed.lo.to_f64\n\n  puts \"max=#{MAX_PORTS} dec=#{dec_count} hex=#{hex_byte} bin=#{bin_flags} oct=#{oct_mode}\"\n  puts \"wide=#{wide} clamped=#{clamped} inv=#{inverted} sum=#{total_f64}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cómo inviertes los 32 bits de `flags: UInt32` en Demantoid?",
        options: [
          "`~flags`",
          "`!flags`",
          "`flags ^ 0xFFFFFFFF_u32`",
          "`flags.not()`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid omite intencionalmente `~` unario para evitar errores silenciosos de promoción entera. Invierte bits siempre con XOR (`^`) y una máscara del ancho exacto como `0xFFFFFFFF_u32`."
      },
      {
        question: "¿Qué ocurre si asignas una variable `Int64` directamente a una `UInt8` (`b: UInt8 = n`)?",
        options: [
          "Trunca silenciosamente a los 8 bits bajos",
          "Compila a un pánico en tiempo de ejecución si `n > 255`",
          "Falla en tiempo de compilación porque Demantoid prohíbe el narrowing silencioso",
          "Ensancha automáticamente `b` a `Int64`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid prohíbe conversiones implícitas con pérdida o cambio de signo. Debes convertir explícitamente (p. ej., `n.to_u8` tras acotar, o `.to_u64_exact` en código verificado)."
      },
      {
        question: "¿Cuál es el tipo inferido por defecto de `n = 10_000` y `x = 3.14`?",
        options: [
          "`Int32` y `Float32`",
          "`Int64` y `Float64`",
          "`USize` y `Float64`",
          "Los sufijos explícitos son obligatorios en todo literal"
        ],
        answerIndex: 1,
        explanation:
          "Los literales enteros sin sufijo infieren `Int64` y los flotantes sin sufijo infieren `Float64`."
      },
      {
        question: "¿Cómo almacena `Float4x2` los valores flotantes OCP de 4 bits?",
        options: [
          "Como dos objetos `Float32` en el heap",
          "Como dos `Float4E2M1` empaquetados en un único byte, creados con `Float4x2.pack(lo, hi)` y leídos con `.lo` / `.hi`",
          "Como un vector SIMD de 16 bytes",
          "Solo es válido dentro de bloques `unsafe` de FFI"
        ],
        answerIndex: 1,
        explanation:
          "`Float4x2` empaqueta dos escalares OCP `Float4E2M1` de 4 bits en 1 byte (`Float4x2.pack(lo, hi)`), exponiendo `.lo` y `.hi` para pesos ML sub-byte."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 1.2: CONTROL DE FLUJO, RANGOS RUBY Y PATTERN MATCHING
  // ===========================================================================
  {
    slug: "control-flow-and-matching",
    part: "bloque-1",
    number: "1.2",
    title: "Control de Flujo, Rangos Ruby y Pattern Matching",
    shortTitle: "Flujo y Match",
    level: "Principiante",
    readMinutes: 16,
    cardSummary:
      "if/elsif/unless orientados a expresiones, guardias postfijas, if v = opt, comparaciones encadenadas, rangos Ruby .. vs ..., bucles for-in / mask.ones y match/case exhaustivo.",
    summary:
      "Ramificación orientada a expresiones (`if`/`elsif`/`else`, `unless`, ternario, guardias postfijas, `if v = opt`), comparaciones encadenadas (`0 <= x <= 8`), `in`/`not in`/`!in`, rangos estilo Ruby (`..` inclusivo vs `...` exclusivo) en todo el lenguaje, `while`/`for`/`mask.ones` y `match`/`case` exhaustivo con diagnósticos reales.",
    badges: ["Rangos Ruby", "Pattern Match", "Encadenadas", "mask.ones"],
    sections: [
      {
        id: "conditionals-and-guards",
        title: "Condicionales, Guardias Postfijas, `if v = opt` y Comparaciones",
        blocks: [
          {
            type: "p",
            text: "En Demantoid, `if ... elsif ... else ... end` y `match`/`case` son **expresiones** que devuelven el valor de su última expresión, eliminando variables mutables temporales solo para inicializar un dato. Para guardias de una sola línea, `if` y `unless` postfijos se acoplan a `return`, `break`, `next` o cualquier sentencia (`return 0 if n == 0`, `next unless ok`)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Condiciones de enlace `if v = opt` / `if Some(x) = opt` / `if Ok(v) = res`:** desenvuelven un `Option[T]` o `Result[T, E]` directamente dentro de la rama `if` sin escribir un `match` completo.",
              "**Operador ternario:** `cond ? expr_si : expr_no` para expresiones concisas en línea.",
              "**Comparaciones encadenadas:** `0 <= x <= 8` y `100 <= code <= 599` se desazucaran a `(lo <= x) && (x <= hi)` sin evaluar `x` dos veces.",
              "**Operadores de pertenencia:** `x in 0..9`, `port not in (3306, 5432)`, `port !in 0..1023`, `\"bar\" in \"foobar\"` y `clave in map`."
            ]
          },
          {
            type: "concept",
            why: "Las guardias postfijas (`return ... if`, `next unless`) y las comparaciones encadenadas mantienen el camino principal pegado al margen izquierdo y hacen que las cotas se lean como matemáticas.",
            when: "Usa guardias postfijas para precondiciones y filtrado en bucles; usa `if v = opt` cuando necesites enlazar el valor interno de un `Option[T]` y manejar además la rama `else`.",
            how: "Tanto `if` como `match` exigen que todas sus ramas produzcan tipos compatibles cuando se usan como expresión de valor; `unless` es la negación exacta de `if` (no admite `elsif`)."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si pongo un número o `String` en un `if`, o escribo `if` sin `else`?",
            text: "Demantoid **no tiene truthiness implícito** (a diferencia de Ruby o JS): `if` y `unless` exigen un `Bool` estricto (`if count` o `if name` fallan `dm check`; escribe `if count != 0` o `if !name.empty?`). La única excepción es `if v = opt`, que desenvuelve `Option[T]` con `v` acotado estrictamente a la rama `if`. Un `if` sin `else` evalúa a `Unit` (solo usable como sentencia), y `unless` no admite `elsif`."
          }
        ]
      },
      {
        id: "ruby-style-ranges",
        title: "Rangos Estilo Ruby en Todo el Lenguaje (`..`, `..=`, `...`)",
        blocks: [
          {
            type: "p",
            text: "A diferencia de Rust (donde `..` es exclusivo), Demantoid sigue **la convención de rangos de Ruby de forma uniforme en todo el lenguaje**: bucles `for`, operador `in`, brazos de `match`/`case`, slicing de strings/arrays y cuantificadores formales `forall`:"
          },
          {
            type: "table",
            caption: "Todas las formas de rango en Demantoid",
            headers: ["Sintaxis", "Intervalo", "Semántica", "Ejemplos canónicos"],
            rows: [
              ["`a..b`", "`[a, b]`", "**Inclusivo** — incluye tanto `a` como `b`", "`for i in 1..5`, `x in 0..100`, `when 400..499`"],
              ["`a..=b`", "`[a, b]`", "**Explícitamente inclusivo** (sinónimo de `a..b`)", "`when 500..=599`, `s[0..=3]`"],
              ["`a...b`", "`[a, b)`", "**Exclusivo / semiabierto** — incluye `a`, excluye `b`", "`for i in 0...arr.size`, `when 300...400`, `forall k in 0...i:`"],
              ["`a..`", "`[a, ∞)`", "Abierto a la derecha desde `a` hasta el final", "`text[4..]`, `arr[1..]`"],
              ["`..b` / `..=b`", "`(-∞, b]`", "Abierto a la izquierda incluyendo `b`", "`arr[..2]`"],
              ["`...b`", "`(-∞, b)`", "Abierto a la izquierda: los primeros `b` elementos", "`word[...3]`"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Hábito crítico si vienes de Rust/Python/C++: usa `0...n` para rangos semiabiertos",
            text: "Como `0..n` **incluye `n`**, indexar `arr[i]` dentro de `for i in 0..arr.size` produce un acceso fuera de rango en la última iteración. Escribe siempre `for i in 0...arr.size` en bucles por índice, `s[a...b]` en slices semiabiertos y `forall k in 0...i:` en invariantes de prefijo para `dm verify` ([Cap. 5.1](#guide/formal-verification-1))."
          }
        ]
      },
      {
        id: "loops-and-iteration",
        title: "`while`, `for pat in iter`, `mask.ones`, `break` y `next`",
        blocks: [
          {
            type: "p",
            text: "Demantoid ofrece `while cond ... end` (incluyendo enlaces por patrón `while Some(x) = iter.next! ... end`) y `for pat in iterable ... end` para iteración sin overhead sobre rangos, `Array[T]`, `FixedArray[T, N]`, `StrView`/`Bytes`, `Map[K, V]` (`for (k, v) in map`) y cualquier tipo que implemente `Iterator[T]` o `Enumerable[T]` ([Cap. 2.5](#guide/generics-traits-extend)). Dentro de cualquier bucle, `break` sale del bucle y `next` pasa a la siguiente iteración."
          },
          {
            type: "p",
            text: "Para algoritmos con bitboards y máscaras de bits, `for bit in mask.ones ... end` recorre el índice base 0 de cada bit encendido en un `UInt64` (o `UInt32`), compilando directamente a un bucle de hardware **`TZCNT` + `BLSR`** (`mask &= mask - 1`) sin asignaciones."
          },
          {
            type: "callout",
            kind: "info",
            title: "Casos borde en rangos, indexado y bucles",
            text: "(1) **Rangos vacíos o invertidos:** `for i in 5..1` y `for i in 0...0` ejecutan **0 iteraciones** sin error. (2) **Indexado fuera de rango:** `arr[99]` produce un **trap en runtime**; usa `arr.get(idx)` para obtener un `Option[T]` seguro. (3) **Slicing de cadenas:** `s[a...b]` indexa **bytes (`UInt8`)**, no caracteres Unicode — ver [Cap. 2.4](#guide/strings-and-views) para manejo UTF-8 seguro. (4) **Bucles infinitos y anidados:** `while true ... end` expresa bucles abiertos, y `break`/`next` afectan siempre al bucle más interno."
          }
        ]
      },
      {
        id: "exhaustive-matching",
        title: "`match` / `case` Exhaustivo y Pattern Matching",
        blocks: [
          {
            type: "p",
            text: "`match` y `case` son palabras clave sinónimas que introducen pattern matching con brazos `when <patrón> then <expr>` (o cuerpos multilínea). El comprobador de tipos exige **exhaustividad en tiempo de compilación** sobre enums, `Option`, `Result` y `Bool`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Literales y negativos:** `when 0`, `when -1`, `when \"-i\"`, `when true`.",
              "**Patrones Or:** `when 4, 6, 9, 11 then 30` o `when \"-i\", \"--ignore-case\"`.",
              "**Patrones de rango:** `when 0..9`, `when 10...20`, `when 500..=599`.",
              "**Tuplas y ADTs:** `when (0, y)`, `when Some(v)`, `when Ok(val)`, `when HttpStatus::Redirect(loc)`.",
              "**Comodín:** `when _` cubre cualquier caso restante."
            ]
          },
          {
            type: "compare",
            leftTitle: "incomplete_match.dm (variante omitida)",
            leftLang: "dm",
            leftCode: "enum HttpStatus = Ok(Int64) | Redirect(StrView) | ServerErr\n\ndef summary(st: HttpStatus) -> StrView\n  match st\n  when HttpStatus::Ok(_)       then \"ok\"\n  when HttpStatus::Redirect(_) then \"redirect\"\n  end\nend",
            rightTitle: "Error real de exhaustividad en `dm check`",
            rightLang: "text",
            rightCode: "$ dm check incomplete_match.dm\nerror: non-exhaustive `match` on enum `HttpStatus`: missing variant(s) ServerErr\n  --> incomplete_match.dm:4:3\n   |\n  4|   match st\n   |   ^^^^^^^"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si dos brazos se solapan, llevan guardias o hago `match` sobre `Int64`/`String`?",
            text: "(1) **Orden y cero fallthrough:** los brazos se prueban de arriba abajo y **gana la primera coincidencia** sin fallthrough. (2) **Guardias:** un brazo con guardia (`when x if x > 0`) no cuenta como exhaustivo sin un brazo de respaldo posterior. (3) **Constructores calificados:** `Some`, `None`, `Ok` y `Err` viven en el preludio global (sin prefijo), mientras que los enums propios usan `Tipo::Variante`. (4) **Tipos abiertos:** sobre `Int64` o `String`, un comodín `when _` es obligatorio."
          },
          {
            type: "p",
            text: "El siguiente programa integra estas construcciones (nota: `Int64?` en `first_positive` es abreviatura de `Option[Int64]`, detallado en el [Cap. 2.3](#guide/error-handling)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "control_flow_tour.dm — Guardias, rangos y slicing, while Some, match de tuplas y mask.ones",
            doctest: true,
            code: "module ControlFlowTour\n\nimport std.prelude\nimport std.col.map\n\nenum HttpStatus = Ok(Int64) | Redirect(StrView) | ClientErr(Int64) | ServerErr\n\ndef classify_code(code: Int64) -> StrView\n  return \"invalid\" unless 100 <= code <= 599\n  case code\n  when 200, 201, 204 then \"success\"\n  when 300...400     then \"redirect\"\n  when 400..499      then \"client_error\"\n  when 500..=599     then \"server_error\"\n  when _             then \"other\"\n  end\nend\n\n# Patrones de tupla + brazos `when` multilínea\ndef quadrant(pt: (Int64, Int64)) -> StrView\n  match pt\n  when (0, 0)\n    \"origin\"\n  when (0, _)\n    \"y-axis\"\n  when (_, 0)\n    \"x-axis\"\n  when (x, y)\n    (x > 0 && y > 0) ? \"Q1\" : \"other\"\n  end\nend\n\ndef describe_status(st: HttpStatus) -> String\n  match st\n  when HttpStatus::Ok(bytes)       then \"200 OK (#{bytes}B)\"\n  when HttpStatus::Redirect(loc)   then \"302 -> #{loc}\"\n  when HttpStatus::ClientErr(code) then \"4xx (#{code})\"\n  when HttpStatus::ServerErr       then \"500 Internal Error\"\n  end\nend\n\ndef first_positive(nums: Array[Int64]) -> Int64?\n  for n in nums\n    next if n <= 0\n    return Some(n)\n  end\n  None\nend\n\ndef main -> Int64\n  # 1. Condición de enlace `if v = opt` y comparaciones encadenadas\n  opt = first_positive([-3, 0, 7, 12])\n  found = if v = opt\n    v * 10\n  else\n    -1\n  end\n\n  # 2. Rangos estilo Ruby y slicing semiabierto (`0...3`, `text[4..]`)\n  inc_sum = 0\n  for i in 1..5\n    inc_sum += i\n  end\n\n  items = [10, 20, 30, 40]\n  exc_sum = 0\n  for idx in 0...items.size\n    exc_sum += items[idx]\n  end\n  text = \"GET /health\"\n  verb = text[0...3]\n  path = text[4..]\n\n  # 3. Bucle con enlace de patrón `while Some(x) =`\n  stack = [10, 20, 30]\n  popped_sum = 0\n  while Some(x) = stack.pop!\n    popped_sum += x\n  end\n\n  # 4. Pertenencia `in` / `not in` / `!in`\n  port = 8080\n  safe = (port in 1024..65_535) && (port not in (3306, 5432)) && (port !in 0..1023)\n\n  # 5. `for (k, v) in map` y `for bit in mask.ones` (TZCNT + BLSR)\n  scores = { \"ada\" => 95, \"linus\" => 90 }\n  map_total = 0\n  for (name, pts) in scores\n    map_total += pts if name != \"\"\n  end\n\n  mask: UInt64 = 0b10110_u64\n  bit_sum: UInt64 = 0_u64\n  for bit in mask.ones\n    bit_sum += bit\n  end\n\n  puts \"found=#{found} inc=#{inc_sum} exc=#{exc_sum} slice=#{verb}:#{path} popped=#{popped_sum}\"\n  puts \"safe=#{safe} quad=#{quadrant((3, 4))} map=#{map_total} bits=#{bit_sum} cls=#{classify_code(302)} #{describe_status(HttpStatus::Ok(512))}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué bucle recorre de forma segura cada índice válido de `items: Array[Int64]`?",
        options: [
          "`for i in 0..items.size`",
          "`for i in 0..=items.size`",
          "`for i in 0...items.size`",
          "`for i in 1...items.size`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid usa rangos estilo Ruby: `0...items.size` es semiabierto `[0, items.size)`, mientras que `0..items.size` incluye `items.size`."
      },
      {
        question: "¿A qué compila `for bit in mask.ones` en CPUs x86_64/ARM64 modernas?",
        options: [
          "A un `Array[UInt64]` en el heap con las posiciones",
          "A un bucle de 64 iteraciones comprobando cada bit uno por uno",
          "A un bucle `TZCNT` + `BLSR` sin asignaciones que visita solo los bits en 1",
          "A una llamada de reflexión en runtime"
        ],
        answerIndex: 2,
        explanation:
          "`mask.ones` compila directamente a un bucle de conteo de ceros finales (`TZCNT`) y limpieza del bit encendido más bajo (`BLSR`) sin asignaciones."
      },
      {
        question: "¿Qué hace `if v = opt` cuando `opt` tiene tipo `Int64?`?",
        options: [
          "Asigna `opt` a `v` incluso si `opt` es `None`",
          "Entra en la rama `if` solo cuando `opt` es `Some(x)`, enlazando `v: Int64` con `x`",
          "Falla al compilar porque no se permiten asignaciones en `if`",
          "Compara `v` con `opt` por igualdad"
        ],
        answerIndex: 1,
        explanation:
          "`if v = opt` es una condición de enlace sobre `Option[T]` que desenvuelve `Some(x)` en `v: T` dentro de la rama `if`."
      },
      {
        question: "¿Qué ocurre si un `match` sobre un `enum` omite una de sus variantes y no tiene brazo `when _`?",
        options: [
          "Devuelve `nil` en tiempo de ejecución",
          "Entra en pánico solo si aparece esa variante",
          "`dm check` lo rechaza en compilación con un error de `match` no exhaustivo indicando las variantes faltantes",
          "Cae silenciosamente al último brazo"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid exige exhaustividad estática en `match` sobre `enum`, `Option`, `Result` y `Bool` durante `dm check`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 1.3: FUNCIONES, PARÁMETROS Y ERGONOMÍA RUBY+TS
  // ===========================================================================
  {
    slug: "functions-and-ergonomics",
    part: "bloque-1",
    number: "1.3",
    title: "Funciones, Parámetros y Ergonomía Ruby+TS",
    shortTitle: "Funciones y Ergonomía",
    level: "Principiante",
    readMinutes: 14,
    cardSummary:
      "def...end y forma corta =, llamadas sin paréntesis, valores por defecto, argumentos nombrados y punning, desestructuración, swap paralelo, spread, mapas, |> y convenciones ?/!.",
    summary:
      "Declaración de funciones (`def ... end` y forma corta `=`), llamadas generales sin paréntesis, parámetros por defecto y argumentos nombrados con punning, desestructuración de tuplas y structs, asignación múltiple paralela y swap, array spread (`[...a, x, ...b]`), literales de mapa, operador pipeline `|>` y convenciones `?`/`!`.",
    badges: ["Ruby + TS", "Desestructuración", "Pipelines |>", "Nombrados"],
    sections: [
      {
        id: "definitions-and-calls",
        title: "Definiciones, Forma Corta `=`, Llamadas sin Paréntesis y Convenciones",
        blocks: [
          {
            type: "p",
            text: "Las funciones se escriben con `def nombre(param: Tipo, ...) -> RetTipo ... end` y devuelven implícitamente su última expresión (omite `-> RetTipo` para `Unit`). Los helpers de una sola expresión admiten la forma corta con `=`: `def double(x: Int64) -> Int64 = x * 2`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Llamadas sin paréntesis:** sentencias como `puts \"hola\"` o `log_metric \"latencia\", 42` omiten paréntesis limpiamente manteniendo la claridad en llamadas anidadas.",
              "**Parámetros por defecto y argumentos nombrados:** `def format_addr(host: StrView, port: Int64 = 8080, tls: Bool = false)` puede invocarse posicionalmente, parcialmente (`format_addr(\"api\", tls: true)`) o todo nombrado (`format_addr(host: \"db\", port: 5432)`).",
              "**Punning de argumentos y campos:** cuando una variable local comparte el nombre del parámetro o campo, escribe `Endpoint.new(host:, port:, tls: false)` en lugar de `host: host, port: port`.",
              "**Sufijos semánticos `?` y `!`:** `?` se reserva estrictamente para predicados booleanos (`empty?`, `valid_port?`, `contains?`) — **nunca** para propagar errores (`Result` usa el prefijo `try`, ver [Cap. 2.3](#guide/error-handling)). `!` marca mutadores in-place (`push!`, `sort!`, `push_clamped!`) acompañados de `mut`."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si omito `-> RetTipo`, defino sobrecargas o llamo antes de declarar?",
            text: "(1) **Retorno por defecto `Unit`:** omitir `-> RetTipo` equivale a `-> Unit`; devolver un valor no-`Unit` falla `dm check`. (2) **Sin sobrecarga ad-hoc:** no puede haber dos `def` con el mismo nombre en un módulo (usa nombres claros, valores por defecto o traits en el [Cap. 2.5](#guide/generics-traits-extend)). (3) **Referencias adelantadas y recursión:** funcionan libremente en cualquier orden dentro del módulo. (4) **Defaults frescos:** cada valor por defecto se evalúa de nuevo en cada llamada (nunca hay mutación compartida como en Python). (5) **Paréntesis:** las llamadas sin paréntesis funcionan en sentencias y getters sin argumentos (`xs.size`); usa paréntesis dentro de expresiones anidadas."
          }
        ]
      },
      {
        id: "destructuring-spread-maps",
        title: "Desestructuración, Asignación Paralela, Spread y Literales de Mapa",
        blocks: [
          {
            type: "p",
            text: "Demantoid combina la ergonomía estructural de TypeScript con los literales de colección de Ruby, todo tipado estáticamente y compilado a movimientos directos en registros o pila:"
          },
          {
            type: "table",
            caption: "Ergonomía cotidiana de datos en Demantoid",
            headers: ["Característica", "Sintaxis", "Semántica"],
            rows: [
              ["**Desestructuración de tuplas**", "`lo, hi = min_max(42, 7)` o `(lo, hi) = min_max(42, 7)`", "Extrae campos posicionales de tuplas en variables locales."],
              ["**Desestructuración de structs**", "`{ host, port } = ep` o `{ host: h, port: p } = ep`", "Extrae campos nombrados (con renombrado opcional) sin boilerplate."],
              ["**Actualización funcional**", "`prod = ep with { tls: true }`", "Produce un nuevo struct copiando/clonando los campos intactos con seguridad."],
              ["**Asignación paralela y swap**", "`a, b = b, a` · `f0, f1 = f1, f0 + f1`", "Evalúa todo el lado derecho antes de escribir el izquierdo: swap sin variable temporal."],
              ["**Array spread**", "`merged = [...left, 3, ...right]`", "Expande los elementos de cada array de forma plana en un nuevo literal `Array[T]`."],
              ["**Literales de mapa**", "`codes = { \"ok\" => 200, \"not_found\" => 404 }`", "Construye un `Map[K, V]` tipado (`std.col.map`) con pares `=>`."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Detalles clave al desestructurar y construir colecciones",
            text: "(1) **Desestructuración parcial e ignorar valores:** en tuplas usa `_` para descartar elementos (`lo, _ = min_max(42, 7)`), y en structs basta listar solo los campos que necesitas (`{ host } = ep`). (2) **Array vacío `[]`:** sin contexto de tipo, un literal vacío exige anotación (`xs: Array[Int64] = []`). (3) **Literales de mapa:** `{ \"k\" => v }` requiere `import std.col.map` en el módulo."
          }
        ]
      },
      {
        id: "pipelines-and-composition",
        title: "Pipelines con `|>` y Composición Idiomática",
        blocks: [
          {
            type: "p",
            text: "El operador pipeline `|>` (asociativo a la izquierda) inyecta el valor izquierdo como **primer argumento** de la llamada derecha (`x |> f |> g(10)` se desazucara en `g(f(x), 10)`). Admite saltos de línea antes de `|>`, haciendo que transformaciones en cadena se lean de arriba abajo."
          },
          {
            type: "tabs",
            title: "Tres formas de expresar la misma transformación de datos",
            tabs: [
              {
                label: "Pipeline |> (Idiomático)",
                lang: "dm",
                intro: "Se lee de izquierda a derecha / arriba abajo sin nombres intermedios.",
                code: "result = raw_value\n  |> double\n  |> add_offset(12)"
              },
              {
                label: "Llamadas Anidadas",
                lang: "dm",
                intro: "Se lee de dentro hacia fuera; más difícil de seguir al crecer las etapas.",
                code: "result = add_offset(double(raw_value), 12)"
              },
              {
                label: "Variables por Paso",
                lang: "dm",
                intro: "Útil cuando necesitas inspeccionar o registrar valores intermedios.",
                code: "doubled = double(raw_value)\nresult = add_offset(doubled, 12)"
              }
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si necesito pasar el valor a otro argumento o combinar `|>` con `try`?",
            text: "`|>` inserta siempre el resultado izquierdo como **primer argumento** de la llamada siguiente. Cuando una función espera el dato en otra posición, o cuando una etapa devuelve `Result` y necesita `try`, enlaza una variable intermedia o crea un pequeño helper `def ... =`."
          },
          {
            type: "code",
            lang: "dm",
            title: "functions_ergonomics.dm — Recorrido completo de ergonomía",
            doctest: true,
            code: "module FunctionsErgonomics\n\nimport std.prelude\nimport std.col.map\n\nstruct Endpoint\n  host: String\n  port: Int64\n  tls: Bool\nend\n\n# Forma corta con `=` y convención de predicado `?`\ndef double(x: Int64) -> Int64 = x * 2\ndef add_offset(x: Int64, offset: Int64) -> Int64 = x + offset\ndef valid_port?(p: Int64) -> Bool = 1 <= p <= 65_535\n\n# Parámetros por defecto y argumentos nombrados\ndef format_addr(host: StrView, port: Int64 = 8080, tls: Bool = false) -> String\n  scheme = tls ? \"https\" : \"http\"\n  \"#{scheme}://#{host}:#{port}\"\nend\n\n# Convención de mutador `!` con `mut` exclusivo\ndef push_clamped!(mut out: Array[Int64], val: Int64, lo: Int64, hi: Int64)\n  clamped = val < lo ? lo : (val > hi ? hi : val)\n  out.push!(clamped)\nend\n\ndef min_max(a: Int64, b: Int64) -> (Int64, Int64)\n  a <= b ? (a, b) : (b, a)\nend\n\ndef main -> Int64\n  # Llamadas sin paréntesis, valores por defecto y argumentos nombrados\n  puts format_addr(\"localhost\")\n  puts format_addr(\"api.local\", tls: true)\n\n  # Punning de argumentos, actualización funcional `with` y desestructuración\n  host = \"db.internal\"\n  port = 5432\n  ep = Endpoint.new(host:, port:, tls: false)\n  prod = ep with { tls: true }\n  { host: h, port: p, tls: secure } = prod\n\n  # Desestructuración de tuplas y swap paralelo\n  lo, hi = min_max(42, 7)\n  a, b = 10, 20\n  a, b = b, a\n\n  # Array spread y literal de mapa\n  left = [1, 2]\n  right = [4, 5]\n  mut merged = [...left, 3, ...right]\n  push_clamped!(mut merged, 99, 0, 10)\n  status_codes = { \"ok\" => 200, \"not_found\" => 404 }\n\n  # Operador pipeline `|>`\n  piped = 15 |> double |> add_offset(12)\n\n  puts \"#{h}:#{p} tls=#{secure} valid=#{valid_port?(p)} range=#{lo}..#{hi} swap=#{a},#{b}\"\n  puts \"merged=#{merged.size} codes=#{status_codes.size} piped=#{piped}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿En qué se desazucara `15 |> double |> add_offset(12)`?",
        options: [
          "`add_offset(12, double(15))`",
          "`add_offset(double(15), 12)`",
          "`double(add_offset(15, 12))`",
          "Error de sintaxis porque `add_offset` recibe dos argumentos"
        ],
        answerIndex: 1,
        explanation:
          "El operador pipeline `|>` siempre inserta la expresión izquierda como **primer** argumento de la llamada derecha."
      },
      {
        question: "¿Cuál es el rol exacto del sufijo `?` en un identificador de Demantoid como `valid_port?`?",
        options: [
          "Propagación postfija de errores en `Result`",
          "Indica una función que devuelve `Option`",
          "Convención de nombres para predicados booleanos (la propagación de errores usa el prefijo `try`)",
          "Marca una función como `no_alloc`"
        ],
        answerIndex: 2,
        explanation:
          "En Demantoid, `?` es exclusivamente un sufijo de predicado booleano (como en Ruby). La propagación de errores usa el prefijo `try`."
      },
      {
        question: "¿Qué significa `Endpoint.new(host:, port:, tls: false)`?",
        options: [
          "Pasa `None` para `host` y `port`",
          "Abreviatura (punning) equivalente a `Endpoint.new(host: host, port: port, tls: false)`",
          "Declara dos nuevas variables sin inicializar",
          "Solo funciona dentro de brazos `match`"
        ],
        answerIndex: 1,
        explanation:
          "El punning de argumentos nombrados (`host:`) enlaza el parámetro `host` con la variable local del mismo nombre en ámbito."
      },
      {
        question: "¿Cómo se comporta `a, b = b, a` en Demantoid?",
        options: [
          "Asigna a ambos el valor original de `b`",
          "Evalúa todo el lado derecho primero e intercambia `a` y `b` limpiamente sin variable temporal",
          "Requiere `mut` en ambos lados",
          "Solo funciona con variables `Int64`"
        ],
        answerIndex: 1,
        explanation:
          "La asignación múltiple paralela evalúa todas las expresiones del lado derecho antes de escribir en el izquierdo, logrando un swap limpio."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 1.4: BLOQUES ZERO-GC, YIELD, IT Y LAMBDAS
  // ===========================================================================
  {
    slug: "blocks-and-lambdas",
    part: "bloque-1",
    number: "1.4",
    title: "Bloques Zero-GC, `yield`, `it` y Lambdas",
    shortTitle: "Bloques y Lambdas",
    level: "Intermedio",
    readMinutes: 15,
    cardSummary:
      "Bloques inline no escapables (do |x|, { |x| }, it, &:method), yield, compilación zero-GC frente a closures, break/next/return/try no locales y lambdas de primera clase Fn(A, B) -> R.",
    summary:
      "Cómo los bloques expandidos inline en compilación (`do |x| ... end`, `{ |x| ... }`, `it`, `&:method`) y `yield` ofrecen la ergonomía de Ruby con cero asignaciones en el heap, `break`/`next`/`return`/`try` reales, y cuándo usar valores de función no capturantes `Fn(A, B) -> R`.",
    badges: ["Bloques Zero-GC", "yield", "it y &:sym", "Fn(...)"],
    sections: [
      {
        id: "inline-blocks-and-yield",
        title: "Bloques Inline (`do |x|`, `{ |x| }`, `it`, `&:method`) y `yield`",
        blocks: [
          {
            type: "p",
            text: "Demantoid distingue dos mecanismos que la mayoría de lenguajes mezclan: **bloques inline no escapables** (para iteración, transformaciones y helpers de ámbito) y **valores de función de primera clase `Fn(...)`** (para almacenar callbacks en structs o tablas)."
          },
          {
            type: "table",
            caption: "Las cuatro formas de bloques inline e iteradores propios con `yield`",
            headers: ["Forma", "Ejemplo", "Cuándo usarla"],
            rows: [
              ["**`do |x| ... end`**", "`each_multiple(30, 4) do |m| ... end`", "Cuerpos multilínea, mutación de locales o `break`/`next`/`return`/`try`."],
              ["**`{ |x| ... }`**", "`nums.select { |x| x % 2 == 0 }`", "Filtros, mapeos y predicados concisos en una línea."],
              ["**Parámetro implícito `it`**", "`evens.map { it * 3 }`", "Bloques de un solo parámetro donde nombrar `|x|` añade ruido."],
              ["**Symbol-to-proc `&:method`**", "`words.map(&:size)` · `users.select(&:active?)`", "Delegar directamente a un método sin argumentos (incluidos `?` o `!`)."],
              ["**`yield` personalizado**", "`def each_multiple(limit, step) ... yield i ... end`", "Escribir iteradores de orden superior y métodos `Enumerable[T]` de costo cero."]
            ]
          },
          {
            type: "concept",
            why: "En Ruby, JS o Go, pasar un closure a `.map` o `.each` suele reservar un entorno en el heap (salvo que el análisis de escape tenga suerte) y rompe `return`/`break` al cruzar la frontera.",
            when: "Usa bloques inline (`do |x|`, `{ ... }`, `it`, `&:method`) en el 95% del código de orden superior: pipelines sobre colecciones, iteradores propios y helpers RAII.",
            how: "Cada llamada con `yield` se **monomorfiza y expande inline en tiempo de compilación**. El bloque se ejecuta directamente en el frame de pila del llamador, muta sus locales sin copia y funciona dentro de módulos `no_alloc`."
          }
        ]
      },
      {
        id: "zero-gc-control-flow",
        title: "Semántica Zero-GC y Control de Flujo Natural (`break`, `next`, `return`, `try`)",
        blocks: [
          {
            type: "p",
            text: "Como un bloque inline nunca escapa del frame de pila de su llamador, las palabras clave de control de flujo dentro del bloque se comportan **exactamente como dicta tu intuición**, ejecutando deterministamente todos los destructores RAII `Drop` y bloques `defer` en cada salida:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`next`:** omite el resto de la invocación actual del bloque y continúa el bucle que hace `yield`.",
              "**`break`:** termina inmediatamente el bucle que hace `yield` y continúa tras la llamada al bloque.",
              "**`return val`:** realiza un **retorno no local** real desde la función contenedora (ejecutando todos los `defer` y `Drop` pendientes).",
              "**`try expr`:** propaga `Err(e)` directamente fuera de la función contenedora que devuelve `Result` sin boxing ni reenvolturas."
            ]
          },
          {
            type: "table",
            caption: "Bloques inline frente a lambdas capturantes de ámbito y valores `Fn(...)` de primera clase",
            headers: ["Propiedad", "Bloque Inline (`do |x|`, `{ ... }`, `yield`)", "Lambda Capturante de Solo Lectura (`nums.filter(|x| x > t)`)", "Función de Primera Clase `Fn(A, B) -> R`"],
            rows: [
              ["**Asignación en heap**", "0 bytes (expandido inline en compilación)", "0 bytes (expandido inline en la pila del llamador)", "0 bytes (puntero a función plano)"],
              ["**¿Captura variables locales?**", "Sí — lee y muta directamente en la pila del llamador", "Sí — captura de **solo lectura** en métodos iteradores no-escapantes", "No — estrictamente no capturante (error `T0012` si captura)"],
              ["**¿Almacenable en `struct` o `Array`?**", "No (no escapa)", "No (no escapa)", "Sí (`handler: Fn(Int64) -> Int64`)"],
              ["**`break` / `next` / `return` no local / `try`**", "Soportados nativamente", "Solo cuerpo de expresión", "N/A (cuerpo de función independiente)"],
              ["**¿Compatible con `no_alloc`?**", "Sí", "Sí", "Sí"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si llamo a un `def` con `yield` sin bloque, anido `it` o uso `break` en bucles anidados?",
            text: "(1) **Bloque obligatorio y sin recursión:** llamar a una función que hace `yield` sin pasar bloque es error de compilación; como `yield` se expande inline estáticamente, no puede ser recursiva. (2) **Valor de `yield`:** puedes capturar el resultado del bloque con `res = yield x`. (3) **`it` anidado:** el `it` interno oculta al `it` externo — usa parámetros explícitos `do |x|` al anidar. (4) **Alcance de `break`/`next`:** dentro de un bloque inline, `break` y `next` salen o continúan solo esa llamada con `yield` más interna (no un `for` exterior)."
          }
        ]
      },
      {
        id: "typed-lambdas-and-fn",
        title: "Lambdas Tipadas `|x: T| expr` y `Fn(A, B) -> R` de Primera Clase",
        blocks: [
          {
            type: "p",
            text: "Cuando realmente necesitas un **valor de función almacenable** — para tablas de despacho, structs enrutadores (`handler: Fn(Int64) -> Int64`) o comparadores — utiliza el tipo `Fn(Arg1, Arg2) -> Ret`. Puedes pasar un `def` nombrado (`combine(6, 7, multiply)`), una lambda con tipos explícitos (`|x: Int64, y: Int64| x + y`) o una lambda inferida por contexto (`|x, y| x - y`)."
          },
          {
            type: "p",
            text: "Al no existir GC en Demantoid, las lambdas que **escapan** de su ámbito (almacenadas en structs o pasadas como `Fn(...)`) son punteros a función no capturantes. En cambio, las lambdas pasadas directamente a métodos iteradores no-escapantes (`map`, `filter`, `select`, `reject`, `each`, `find`, `any?`, `all?`, `reduce`, `sort_by`) admiten **capturas de solo lectura ligadas al ámbito** (`nums.filter(|x| x > threshold)`), sin asignar en el heap. Si intentas capturar una variable local en una lambda `Fn(...)` escapante, `dm check` lo rechaza con `T0012`:"
          },
          {
            type: "compare",
            leftTitle: "capturing_fn.dm (captura ilegal en Fn)",
            leftLang: "dm",
            leftCode: "def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\n\ndef main -> Int64\n  offset = 10\n  apply(|x| x + offset, 5)\nend",
            rightTitle: "Diagnóstico real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check capturing_fn.dm\nerror: cannot capture local variable `offset` in non-capturing `Fn` lambda\n  --> capturing_fn.dm:5:17\n   |\n  5|   apply(|x| x + offset, 5)\n   |                 ^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "¿Y si SÍ necesito un callback con estado en un `struct` o `Array`?",
            text: "Tienes dos patrones limpios con cero GC: (1) guarda los campos de contexto en un `struct` junto a un puntero no capturante `Fn(Ctx, Arg) -> Ret` (p. ej. un `struct Scaler` con campos `factor: Int64` y `apply: Fn(Int64, Int64) -> Int64`), o (2) define un `trait` e impleméntalo en un `struct` que posea el estado ([Cap. 2.5](#guide/generics-traits-extend)). Además, recuerda la diferencia en iteradores: un **bloque inline** `{ |x| sum += x }` permite **captura mutable**, mientras que una **lambda entre paréntesis** `(|x| x > threshold)` permite solo **captura de lectura**."
          },
          {
            type: "code",
            lang: "dm",
            title: "blocks_and_lambdas.dm — yield, it, &:method, return no local y valores Fn",
            doctest: true,
            code: "module BlocksAndLambdas\n\n# 1. Función de orden superior zero-GC usando `yield`\ndef each_multiple(limit: Int64, step: Int64)\n  i = step\n  while i <= limit\n    yield i\n    i += step\n  end\nend\n\n# `return` no local dentro de un bloque inline sale limpiamente de `find_first_above`\ndef find_first_above(limit: Int64, step: Int64, threshold: Int64) -> Int64?\n  each_multiple(limit, step) do |n|\n    return Some(n) if n > threshold\n  end\n  None\nend\n\n# 2. Tipo de función no capturante de primera clase `Fn(A, B) -> R`\nstruct BinOp\n  name: String\n  apply: Fn(Int64, Int64) -> Int64\nend\n\ndef combine(a: Int64, b: Int64, op: Fn(Int64, Int64) -> Int64) -> Int64 = op(a, b)\n\ndef multiply(a: Int64, b: Int64) -> Int64 = a * b\n\ndef main -> Int64\n  # Bloques inline: `|x|` explícito, `it` implícito y `&:method`\n  nums = [1, 2, 3, 4, 5, 6]\n  evens = nums.select { |x| x % 2 == 0 }\n  tripled = evens.map { it * 3 }\n  words = [\"zero\", \"gc\", \"blocks\"]\n  lengths = words.map(&:size)\n\n  # Lambda capturante de solo lectura en método iterador no-escapante (0 heap)\n  threshold = 3\n  above = nums.filter(|x| x > threshold)\n\n  # Mutación de variable local + `break` dentro de `do |x| ... end` (0 heap)\n  sum = 0\n  each_multiple(30, 4) do |m|\n    break if m > 16\n    sum += m\n  end\n\n  first_hit = find_first_above(50, 7, 25) ?? -1\n\n  # Valores `Fn` de primera clase: lambda tipada, inferida y función nombrada\n  adder = BinOp.new(name: \"add\", apply: |x: Int64, y: Int64| x + y)\n  r1 = adder.apply(10, 32)\n  r2 = combine(6, 7, multiply)\n  r3 = combine(20, 5, |x, y| x - y)\n\n  puts \"tripled=#{tripled.size} above=#{above.size} lens=#{lengths.size} sum=#{sum} hit=#{first_hit}\"\n  puts \"fn_results=#{r1},#{r2},#{r3}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué los bloques `do |x| ... end` y `{ |x| ... }` de Demantoid tienen cero overhead de GC y heap?",
        options: [
          "Se reservan en un recolector local por hilo",
          "No escapan de su ámbito y se expanden inline en cada sitio `yield` durante la compilación",
          "No pueden acceder a variables locales del ámbito externo",
          "Solo funcionan en `-O3`"
        ],
        answerIndex: 1,
        explanation:
          "Los bloques inline nunca escapan de su llamador; el compilador los expande inline en cada `yield` directamente sobre la pila del llamador."
      },
      {
        question: "¿Qué sucede cuando `return Some(n)` se ejecuta dentro de un bloque inline `do |n| ... end`?",
        options: [
          "Sale solo del bloque y continúa el bucle",
          "Es un error de compilación",
          "Retorna limpiamente de la función contenedora, ejecutando todos los `defer` y destructores RAII `Drop`",
          "Entra en pánico si el bucle no ha terminado"
        ],
        answerIndex: 2,
        explanation:
          "Como los bloques inline se ejecutan en el frame de la función contenedora, `return`, `break`, `next` y `try` funcionan de forma natural respetando RAII y `defer`."
      },
      {
        question: "¿Cuándo conviene usar `Fn(A, B) -> R` en lugar de un bloque inline con `yield`?",
        options: [
          "Siempre que quieras mutar una variable local dentro de un bucle",
          "Cuando necesites guardar un callback en un campo de `struct`, un `Array` o pasar un puntero a función de primera clase",
          "Siempre que necesites `return` o `break`",
          "Siempre, porque `yield` reserva memoria en el heap"
        ],
        answerIndex: 1,
        explanation:
          "Usa `Fn(...)` para valores de función almacenables y no capturantes (tablas de despacho, enrutadores); usa bloques inline + `yield` para bucles y captura de estado local."
      },
      {
        question: "¿Qué significa `words.map(&:size)`?",
        options: [
          "Toma la dirección de memoria de `size`",
          "Abreviatura symbol-to-proc equivalente a `words.map { |w| w.size }`",
          "Calcula el AND bit a bit de cada palabra con `size`",
          "Crea un puntero `Fn` a una variable global"
        ],
        answerIndex: 1,
        explanation:
          "`&:method` es azúcar estilo Ruby (symbol-to-proc) que invoca un método sin argumentos sobre cada elemento (incluidos métodos `?` y `!`)."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 1.5: PROYECTO GUIADO I — CONSTRUYENDO `dmgrep`
  // ===========================================================================
  {
    slug: "project-dmgrep",
    part: "bloque-1",
    number: "1.5",
    title: "Proyecto Guiado I: Construyendo `dmgrep` (Buscador CLI Rápido)",
    shortTitle: "Proyecto: dmgrep",
    level: "Intermedio",
    readMinutes: 16,
    cardSummary:
      "Integra todo el Bloque 1 construyendo un buscador CLI nativo con std.os, std.io.fs y std.text.string, flags, búsqueda insensible a mayúsculas y códigos de salida POSIX.",
    summary:
      "Proyecto práctico paso a paso que une todo el Bloque 1: parseo de argumentos CLI (`-i`/`--ignore-case`, `-n`/`--line-number`) con `std.os`, lectura de archivos con `std.io.fs`, división y coincidencia de líneas con `std.text.string`, códigos de salida POSIX (`0` coincidencia, `1` sin resultados, `2` error) y compilación nativa con `dm check`, `dm run` y `dm build`.",
    badges: ["Proyecto Guiado", "std.os", "std.io.fs", "CLI"],
    sections: [
      {
        id: "project-architecture",
        title: "Arquitectura del Proyecto y Contrato CLI",
        blocks: [
          {
            type: "p",
            text: "Pongamos en práctica todas las piezas del Bloque 1 — structs, `Result`, `case`/`match`, rangos Ruby (`0...n`), guardias postfijas (`next unless`), predicados `?`, punning e imports de `std/` — construyendo **`dmgrep`**, un buscador de texto CLI nativo inspirado en `grep`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Interfaz CLI:** `dmgrep [-i|--ignore-case] [-n|--line-number] <patrón> <archivo>`.",
              "**Códigos de salida estándar:** `0` si al menos una línea coincide, `1` si el archivo se leyó bien sin coincidencias, `2` ante argumentos inválidos o errores de E/S.",
              "**Módulos utilizados:** `std.os` (`os.args`), `std.io.fs` (`fs.read_string`) y `std.text.string` (`.lines`, `string.ascii_to_lower`)."
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Crear la estructura del proyecto con `dm init`",
            code: "dm init dmgrep && cd dmgrep"
          }
        ]
      },
      {
        id: "step-by-step-implementation",
        title: "Desglose de la Implementación Paso a Paso",
        blocks: [
          {
            type: "h3",
            text: "Paso 1 — Parseo de Argumentos en `SearchConfig`"
          },
          {
            type: "p",
            text: "`os.args` devuelve `Array[String]` donde `argv[0]` es la ruta del ejecutable y `argv[1...argv.size]` son los argumentos del usuario. Observa cómo `for i in 1...argv.size` usa el rango Ruby **exclusivo** `...`, y `case arg` maneja flags cortos y largos con patrones Or (`when \"-i\", \"--ignore-case\"`). Como `argv` es un parámetro prestado y `positional[0]` vive dentro del array local, `arg.clone` y `positional[0].clone` obtienen un `String` propio para `SearchConfig` en **O(1)** vía COW+SSO (ver [Cap. 2.4](#guide/strings-and-views) y [Cap. 3.1](#guide/mvs-ownership-raii))."
          },
          {
            type: "h3",
            text: "Paso 2 — Lectura del Archivo y Manejo de `IoError`"
          },
          {
            type: "p",
            text: "`fs.read_string(cfg.path)` devuelve `Result[String, IoError]`. Hacer `match` sobre `Ok(text)` / `Err(e)` convierte errores del sistema operativo en mensajes claros para el usuario sin pánicos ni fugas de descriptores (el `File` interno se cierra deterministamente vía RAII)."
          },
          {
            type: "h3",
            text: "Paso 3 — División en Líneas, Búsqueda Insensible a Mayúsculas y Salida"
          },
          {
            type: "p",
            text: "`content.lines` (de `std.text.string`, despachado automáticamente sobre `String`) divide el texto en líneas. Para coincidencia exacta, el operador integrado de pertenencia `pattern in line` comprueba subcadenas en una sola expresión; con `-i`, `ascii_downcase` normaliza cada byte mediante el kernel formalmente verificado `string.ascii_to_lower`."
          }
        ]
      },
      {
        id: "complete-dmgrep",
        title: "Programa Completo `dmgrep` y Ejecución Nativa",
        blocks: [
          {
            type: "code",
            lang: "dm",
            title: "src/main.dm — CLI `dmgrep` completo y autónomo",
            doctest: true,
            code: "module DmGrep\n\nimport std.os\nimport std.io.fs\nimport std.text.string\n\nstruct SearchConfig\n  pattern: String\n  path: String\n  ignore_case: Bool\n  line_numbers: Bool\nend\n\ndef ascii_downcase(s: StrView) -> String\n  mut out = String.with_capacity(s.size)\n  for i in 0...s.size\n    out.push_byte!(string.ascii_to_lower(s[i]))\n  end\n  out\nend\n\ndef line_matches?(line: StrView, pattern: StrView, ignore_case: Bool) -> Bool\n  if ignore_case\n    low_line = ascii_downcase(line)\n    low_pat = ascii_downcase(pattern)\n    low_pat in low_line\n  else\n    pattern in line\n  end\nend\n\ndef parse_config(argv: Array[String]) -> Result[SearchConfig, String]\n  ignore_case = false\n  line_numbers = false\n  positional: Array[String] = []\n\n  # argv[0] es la ruta del ejecutable; iteramos desde el índice 1\n  for i in 1...argv.size\n    arg = argv[i]\n    case arg\n    when \"-i\", \"--ignore-case\" then ignore_case = true\n    when \"-n\", \"--line-number\" then line_numbers = true\n    when _                     then positional.push!(arg.clone)\n    end\n  end\n\n  if positional.size < 2\n    return Err(\"usage: dmgrep [-i|--ignore-case] [-n|--line-number] <pattern> <file>\")\n  end\n\n  Ok(SearchConfig.new(\n    pattern: positional[0].clone,\n    path: positional[1].clone,\n    ignore_case:,\n    line_numbers:\n  ))\nend\n\ndef search_file(cfg: SearchConfig) -> Result[Int64, String]\n  content = match fs.read_string(cfg.path)\n  when Ok(text) then text\n  when Err(e)   then return Err(\"cannot read '#{cfg.path}': #{e.message}\")\n  end\n\n  lines = content.lines\n  matches = 0\n\n  for i in 0...lines.size\n    line = lines[i]\n    next unless line_matches?(line, cfg.pattern, cfg.ignore_case)\n    matches += 1\n    if cfg.line_numbers\n      puts \"#{i + 1}:#{line}\"\n    else\n      puts line\n    end\n  end\n\n  Ok(matches)\nend\n\ndef main -> Int64\n  cfg = match parse_config(os.args)\n  when Ok(c)    then c\n  when Err(msg) then\n    puts msg\n    return 2\n  end\n\n  match search_file(cfg)\n  when Ok(count) then count > 0 ? 0 : 1\n  when Err(msg)  then\n    puts \"dmgrep: #{msg}\"\n    2\n  end\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Comprobar tipos, ejecutar con flags y compilar un binario nativo optimizado",
            code: "# 1. Comprobar tipos y propiedad MVS\ndm check src/main.dm\n\n# 2. Ejecutar directamente reenviando flags después de `--`\ndm run src/main.dm -- -n -i \"searchconfig\" src/main.dm\n# 7:struct SearchConfig\n# 32:def parse_config(argv: Array[String]) -> Result[SearchConfig, String]\n# 51:  Ok(SearchConfig.new(\n# 59:def search_file(cfg: SearchConfig) -> Result[Int64, String]\n\n# 3. Compilar un binario nativo optimizado independiente\ndm build -O2 src/main.dm -o dmgrep\n./dmgrep -n \"module\" src/main.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si busco texto UTF-8 no ASCII, paso un flag desconocido o uso pipes?",
            text: "(1) **Texto UTF-8 como `\"café\"` o `\"Árbol\"`:** `ascii_downcase` solo transforma bytes ASCII (`A`–`Z`) y deja intactos los bytes `>= 0x80`, sin corromper secuencias UTF-8 multibyte; para case folding Unicode completo usa `std.text.unicode` ([Cap. 2.4](#guide/strings-and-views) y [Cap. 6.1](#guide/std-collections-and-text)). (2) **Flags desconocidos como `--typo`:** esta versión mínima los recoge en `when _` como argumentos posicionales — excelente ejercicio rechazar cualquier argumento que empiece por `\"-\"` no reconocido. (3) **Errores en pipelines:** en una CLI de producción imprime errores con `eputs` (a `stderr`) en lugar de `puts` para no mezclarlos con resultados enviados por `stdout`."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Cómo evolucionar `dmgrep` en el Bloque 2 y el Bloque 6",
            text: "Con tu primer CLI nativo funcionando, el Bloque 2 profundiza en [structs e invariantes](#guide/structs-and-invariants), [propagación de errores con `Result` y `try`](#guide/error-handling) y [`String` COW+SSO frente a `StrView` zero-copy](#guide/strings-and-views). En el [Cap. 6.2](#guide/std-io-fs-and-os) podrás escalar `dmgrep` para leer archivos de varios gigabytes en streaming con `BufReader` y parsear flags estructurados con `std.os.cli`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `parse_config` itera con `for i in 1...argv.size` en vez de `0..argv.size`?",
        options: [
          "Los arrays en Demantoid comienzan en índice 1",
          "`argv[0]` es la ruta del ejecutable y `...` es exclusivo, evitando acceder fuera de rango a `argv.size`",
          "`os.args` omite el último argumento si usas `..`",
          "`for` solo acepta rangos `...`"
        ],
        answerIndex: 1,
        explanation:
          "El índice `0` de `os.args` contiene el nombre del programa y `1...argv.size` es semiabierto `[1, argv.size)`, recorriendo todos los argumentos del usuario sin desbordar."
      },
      {
        question: "¿Cómo pasas argumentos CLI a tu programa al ejecutarlo con `dm run`?",
        options: [
          "Colocándolos antes del archivo `.dm`",
          "Pasándolos después de `--`, p. ej. `dm run src/main.dm -- -n -i patron archivo.txt`",
          "Definiendo la variable de entorno `DM_ARGS`",
          "`dm run` no admite argumentos CLI"
        ],
        answerIndex: 1,
        explanation:
          "`dm run` reenvía todo lo que aparece después de `--` directamente como argumentos en `os.args` del programa compilado."
      },
      {
        question: "¿Por qué `ascii_downcase` recibe `s: StrView` incluso cuando se llama con `line: String`?",
        options: [
          "Porque reserva una copia de `line` en cada llamada",
          "`String` coacciona automáticamente a `StrView` con cero copias, permitiendo que una sola función acepte strings con propiedad y vistas",
          "`StrView` y `String` son alias del mismo tipo",
          "Solo funciona porque `std.text.string` está importado"
        ],
        answerIndex: 1,
        explanation:
          "Los `String` con propiedad y literales coaccionan automáticamente a parámetros `StrView` sin copiar, por lo que toda función de solo lectura sobre texto debe recibir `StrView`."
      }
    ]
  }
];
