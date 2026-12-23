// Demantoid Language Tutorial & Reference Guide Data
// Auto-loaded via <script src="data/guide.js"></script> (compatible with file:// and serve.sh)

window.DEMANTOID_GUIDE = {
  meta: {
    version: "0.2.0",
    title: "Demantoid",
    tagline:
      "Ergonomía Ruby + TypeScript, memoria determinista MVS sin GC ni <'a>, compilación nativa LLVM 23 y verificador formal matemático integrado en Rust puro.",
    stats: [
      { value: "62", label: "Módulos std/" },
      { value: "319+", label: "Teoremas nativos" },
      { value: "0 GC", label: "MVS + RAII sin <'a>" },
      { value: "LLVM 23", label: "6 arquitecturas" }
    ]
  },

  cliCommands: [
    {
      cmd: "dm init",
      usage: "dm init <dir>",
      summary: "Crea la estructura inicial de un proyecto (`demantoid.toml`, `src/`, `tests/`, `specs/`).",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <archivo.dm>...",
      summary: "Ejecuta el lexer y parser e imprime un resumen del AST y sus contratos.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm check",
      usage: "dm check <archivo.dm>...",
      summary: "Valida tipos, reglas MVS, vistas de 2ª clase, traits y restricciones `no_alloc`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <archivo.dm> [--emit-cert dir] [--lock-specs f] [--check-lock f]",
      summary: "Demuestra matemáticamente contratos `verified`/`total` con el verificador nativo en Rust puro.",
      chapterSlug: "verificacion"
    },
    {
      cmd: "dm build",
      usage: "dm build <archivo.dm> [-o out] [--target arch] [--verified] [-O0..-O3|-Ofast] [--lto thin|full] [--opt-report]",
      summary: "Compila a binario nativo, objeto, LLVM IR o ensamblador para 6 arquitecturas vía LLVM 23.",
      chapterSlug: "optimizacion-rendimiento"
    },
    {
      cmd: "dm run",
      usage: "dm run <archivo.dm> [--verified] [-O0..-O3] [--c-src f.c] [-l lib] [-- <args>...]",
      summary: "Compila nativamente vía LLVM 23 (por defecto `-O1`) y ejecuta el programa de inmediato.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm bench",
      usage: "dm bench <archivo.dm> [--levels O0,O1,O2,O3,Ofast] [--runs k] [--verified]",
      summary: "Compila en paralelo múltiples niveles de optimización y mide el rendimiento secuencial.",
      chapterSlug: "optimizacion-rendimiento"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <archivo.dm> [--json]",
      summary: "Genera el reporte de auditoría TCB (`trusted`, `extern_spec`, auto-link y huella SHA-256).",
      chapterSlug: "c-ffi-auditoria"
    },
    {
      cmd: "dm test",
      usage: "dm test [ruta] [-O0..-O3]",
      summary: "Descubre y ejecuta nativamente todas las suites `*_test.dm` usando `std.test`.",
      chapterSlug: "tooling-buenas-practicas"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <archivo.dm>... [--check]",
      summary: "Formatea código Demantoid al estilo canónico de 2 espacios (o verifica formato en CI).",
      chapterSlug: "tooling-buenas-practicas"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      summary: "Inicia el Language Server stdio JSON-RPC 2.0 zero-dependency para Antigravity IDE y VS Code.",
      chapterSlug: "tooling-buenas-practicas"
    }
  ],

  parts: [
    { id: "fundamentos", title: "Parte I · Fundamentos" },
    { id: "tipos-memoria", title: "Parte II · Tipos y Memoria" },
    { id: "verificacion-rendimiento", title: "Parte III · Verificación y Rendimiento" },
    { id: "ecosistema", title: "Parte IV · FFI, Proyectos y Tooling" }
  ],

  chapters: [
    // =========================================================================
    // CAPÍTULO 1: INTRODUCCIÓN E INSTALACIÓN
    // =========================================================================
    {
      slug: "introduccion",
      part: "fundamentos",
      number: 1,
      title: "Introducción e Instalación",
      shortTitle: "Introducción",
      level: "Básico",
      readMinutes: 6,
      summary:
        "Qué es Demantoid, cómo compilar el compilador `dm`, crear tu primer proyecto y dominar los 11 comandos del flujo de trabajo diario.",
      badges: ["LLVM 23", "CLI", "Rust puro"],
      sections: [
        {
          id: "filosofia",
          title: "Filosofía de Demantoid",
          blocks: [
            {
              type: "p",
              text: "**Demantoid** es un lenguaje de programación compilado nativo (**x86, x86-64, ARM32, ARM64, RISC-V 64 y Wasm32** vía **LLVM 23**) diseñado para unir cuatro mundos que normalmente se excluyen entre sí:"
            },
            {
              type: "list",
              ordered: false,
              items: [
                "**Ergonomía Ruby + TypeScript:** bloques limpios `def ... end`, acceso a campos `@campo`, interpolación `\"#{expr}\"`, predicados `nombre?`, mutación explícita `nombre!`, `Enumerable[T]` con bloques zero-GC, valores por defecto, desestructuración `{ a, b } = cfg` y *narrowing* automático de `Option[T]`.",
                "**Memoria determinista sin GC ni `<'a>`:** *Mutable Value Semantics* (MVS) en 5 capas más RAII determinista (`impl Drop` LIFO) y modo `no_alloc` para bare-metal.",
                "**Verificación formal nativa en Rust puro (0 dependencias externas):** contratos `requires`, `ensures`, `invariant` y `decreases` probados matemáticamente por `demantoid-verify` con contraejemplos concretos y bloqueo anti-*spec-gaming* `specs.lock`.",
                "**Rendimiento máximo guiado por pruebas:** cada contrato probado y cada garantía MVS alimenta directamente al optimizador LLVM 23 (`@llvm.assume`, `willreturn`, `noalias`, `nofree`, `range`, SIMD y auto-paralelización)."
              ]
            },
            {
              type: "callout",
              kind: "info",
              title: "¿Por qué «Demantoid»?",
              text: "El demantoide es la variedad verde esmeralda más rara y brillante del granate andradita, famosa por su altísima dispersión óptica. El lenguaje toma esa metáfora: sintaxis cristalina y expresiva por fuera, estructura matemática rígida y veloz por dentro."
            }
          ]
        },
        {
          id: "instalacion",
          title: "Compilación e Instalación",
          blocks: [
            {
              type: "p",
              text: "El compilador `dm` está escrito en Rust y utiliza LLVM 23 (vía `clang` / `opt` / `llc`) para emitir binarios nativos. Para compilar el binario en modo *release* y validar toda la suite del repositorio:"
            },
            {
              type: "code",
              lang: "bash",
              title: "Compilar el binario `dm` desde el repositorio",
              code: "# 1. Compilar el compilador `dm` optimizado\ncargo build --release --bin dm\n\n# 2. (Opcional) Verificar toda la suite del workspace\ncargo test --workspace\n\n# 3. Comprobar que el binario funciona\n./target/release/dm --help"
            },
            {
              type: "callout",
              kind: "tip",
              title: "Añade `dm` a tu PATH",
              text: "Copia o enlaza `./target/release/dm` en `~/.local/bin/dm` para ejecutar `dm run`, `dm verify` o `dm test` desde cualquier carpeta. El compilador detecta automáticamente `std/` y `runtime/demantoid_rt.c` respecto al proyecto o al binario."
            }
          ]
        },
        {
          id: "hola-mundo",
          title: "Tu Primer Proyecto y «Hola Mundo»",
          blocks: [
            {
              type: "p",
              text: "Usa `dm init` para generar un proyecto listo para compilar, probar y verificar:"
            },
            {
              type: "code",
              lang: "bash",
              title: "Crear y ejecutar un proyecto Demantoid",
              code: "dm init hola_demantoid\ncd hola_demantoid\ndm run src/main.dm"
            },
            {
              type: "p",
              text: "Un archivo `.dm` típico comienza opcionalmente con `module Nombre`, importa módulos de `std/` cuando los necesita y define `def main` como punto de entrada:"
            },
            {
              type: "code",
              lang: "dm",
              title: "src/main.dm",
              code: "module HolaDemantoid\nimport std.os.time\n\nverified total def suma_segura(a: Int64, b: Int64) -> res: Int64\n  requires 0 <= a <= 1_000_000\n  requires 0 <= b <= 1_000_000\n  ensures  res == a + b && res >= a\n\n  a + b\nend\n\ndef saludar(nombre: Str, veces: Int64 = 1)\n  veces.times do |i|\n    puts \"[#{i + 1}] ¡Hola, #{nombre}!\"\n  end\nend\n\ndef main\n  saludar(\"Demantoid\", veces: 2)\n  total = suma_segura(1_500, 2_700)\n  pausa = 250.ms\n  puts \"Resultado verificado: #{total} (pausa=#{pausa.humanize})\"\nend"
            },
            {
              type: "code",
              lang: "bash",
              title: "Flujo estándar de desarrollo",
              code: "dm check src/main.dm              # Tipos + MVS + vistas\ndm verify src/main.dm             # Demostración formal nativa\ndm run --verified src/main.dm     # Compila nativo y ejecuta solo si pasa verify"
            }
          ]
        },
        {
          id: "comandos-cli",
          title: "Los 11 Comandos del Compilador (`dm`)",
          blocks: [
            {
              type: "p",
              text: "Todo el ciclo de vida —análisis, verificación matemática, compilación cruzada, benchmarking, auditoría TCB, formateo, pruebas y LSP— está unificado en un único ejecutable:"
            },
            {
              type: "table",
              caption: "Referencia rápida de subcomandos de `dm`",
              headers: ["Comando", "Uso principal", "Qué hace"],
              rows: [
                ["`dm init`", "`dm init <dir>`", "Crea `demantoid.toml`, `src/main.dm`, `tests/` y `specs/`."],
                ["`dm parse`", "`dm parse <archivo.dm>...`", "Tokeniza y parsea imprimiendo resumen AST y conteo de contratos."],
                ["`dm check`", "`dm check <archivo.dm>...`", "Comprueba tipos, MVS, vistas, traits y restricciones `no_alloc`."],
                ["`dm verify`", "`dm verify <f.dm> [--emit-cert d] [--lock-specs s]`", "Ejecuta el verificador formal nativo (`verifier=PASS`) y gestiona `specs.lock`."],
                ["`dm build`", "`dm build <f.dm> [-o out] [--target arch] [-O2]`", "Compila binario/objeto/IR/asm vía LLVM 23 (por defecto `-O2`)."],
                ["`dm run`", "`dm run <f.dm> [--verified] [-- <args>...]`", "Compila nativamente (por defecto `-O1`) y ejecuta."],
                ["`dm bench`", "`dm bench <f.dm> [--levels O0,O2,O3] [--runs 5]`", "Benchmark multi-nivel paralelo de compilación y tiempo de ejecución."],
                ["`dm audit`", "`dm audit <f.dm> [--json]`", "Audita la TCB: bloques `trusted`, `extern_spec`, enlaces C y SHA-256."],
                ["`dm test`", "`dm test [ruta]`", "Descubre y ejecuta nativamente todos los archivos `*_test.dm`."],
                ["`dm fmt`", "`dm fmt <archivo.dm>... [--check]`", "Formateador canónico de 2 espacios estilo Ruby."],
                ["`dm lsp`", "`dm lsp`", "Servidor LSP stdio JSON-RPC 2.0 para diagnóstico, hover y completado."]
              ]
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Qué comando debes ejecutar para impedir que se genere un binario nativo si alguna prueba matemática falla?",
          options: [
            "dm parse --strict src/main.dm",
            "dm build --verified src/main.dm -o app",
            "dm fmt --check src/main.dm",
            "dm audit --json src/main.dm"
          ],
          answerIndex: 1,
          explanation:
            "`dm build --verified` (y `dm run --verified`) ejecuta primero `demantoid-verify` y rechaza emitir el binario si cualquier obligación contractual falla."
        },
        {
          question: "¿Qué dependencias externas necesita `dm verify` para demostrar contratos formales?",
          options: [
            "Requiere instalar Z3 y CVC5 en el sistema",
            "Requiere Docker con Coq o Lean",
            "Ninguna: el verificador formal está implementado en Rust puro con 0 dependencias externas",
            "Requiere conexión a un servidor remoto de pruebas"
          ],
          answerIndex: 2,
          explanation:
            "`demantoid-verify` es un verificador formal nativo en Rust puro (0 dependencias externas) con solver LIA exacto, cortes GMI, semántica bitwise, ADTs y contraejemplos concretos."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 2: SINTAXIS BASE Y ERGONOMÍA RUBY + TYPESCRIPT
    // =========================================================================
    {
      slug: "sintaxis-base",
      part: "fundamentos",
      number: 2,
      title: "Sintaxis Base y Ergonomía Ruby + TypeScript",
      shortTitle: "Sintaxis y Sugar",
      level: "Básico",
      readMinutes: 10,
      summary:
        "Variables, literales numéricos, strings interpolados y raw, funciones `?`/`!`, rangos estilo Ruby (`..` vs `...`), `case`/`match`, `|>`, `with`, destructuring, bloques zero-GC y operadores bitwise.",
      badges: ["Ruby + TS", "Rangos", "Bloques"],
      sections: [
        {
          id: "variables-literales",
          title: "Variables, Literales Numéricos y Strings",
          blocks: [
            {
              type: "p",
              text: "Las variables locales se declaran por asignación con inferencia de tipos o con anotación explícita `nombre: Tipo = valor`. Las constantes usan `const NOMBRE: Tipo = valor`."
            },
            {
              type: "code",
              lang: "dm",
              title: "literales.dm",
              code: "# Literales numéricos con separadores `_` y sufijos explícitos\nmax_users = 10_000\nmascara: UInt8 = 0xFF_u8\nflags: UInt64 = 0b1010_1100_u64\npermisos: Int32 = 0o755_i32\ntolerancia = 1.5e-3_f64\n\n# Strings interpolados (escapes: \\n, \\r, \\t, \\\\, \\\", \\#, \\0, \\xNN)\nusuario = \"Ada\"\nresumen = \"Usuario=#{usuario}, total=#{max_users + 1}\"\n\n# Raw strings: sin escapes ni interpolación (ideales para regex y rutas)\npatron = r\"^\\d{4}-\\d{2}-\\d{2}$\"\ncita   = r#\"Ella dijo: \"#{no_se_interpola}\"\"#"
            },
            {
              type: "callout",
              kind: "warning",
              title: "Importante: no existe el operador unario `~`",
              text: "Demantoid **no tiene** operador unario `~` para NOT bit a bit. Usa máscaras XOR explícitas del ancho correspondiente: `x ^ 0xFF_u8`, `x ^ 0xFFFFFFFF_u32` o `x ^ 0xFFFFFFFFFFFFFFFF_u64`. Los operadores binarios `&`, `|`, `^`, `<<` y `>>` funcionan en todos los anchos enteros y son verificados nativamente."
            }
          ]
        },
        {
          id: "funciones-sufijos",
          title: "Funciones, Sufijos `?`/`!` y Parámetros por Defecto",
          blocks: [
            {
              type: "p",
              text: "Las funciones se escriben con `def ... end` o en forma corta con `=`. Por convención idiomática heredada de Ruby, los predicados booleanos terminan en `?` y los mutadores *in-place* terminan en `!`. Al estilo TypeScript, puedes declarar parámetros con valores por defecto e invocarlos por posición o por nombre."
            },
            {
              type: "code",
              lang: "dm",
              title: "funciones.dm",
              code: "# Forma corta con `=` y sufijo predicado `?`\ndef par?(n: Int64) -> Bool = (n % 2) == 0\n\n# Parámetros con valores por defecto y llamadas nombradas\ndef connect(host: Str, port: Int64 = 8080, retries: Int64 = 3) -> String\n  \"#{host}:#{port} (retries=#{retries})\"\nend\n\n# Mutación explícita `!` con parámetro `mut`\ndef clamp_in_place!(mut val: Int64, lo: Int64, hi: Int64)\n  val = val < lo ? lo : (val > hi ? hi : val)\nend\n\ndef demo_llamadas\n  a = connect(\"localhost\")\n  b = connect(\"api.local\", retries: 5)\n  c = connect(host: \"db.local\", port: 5432)\n  puts \"#{a} | #{b} | #{c}\"\nend"
            },
            {
              type: "callout",
              kind: "tip",
              title: "Regla de no-colisión para `?`",
              text: "El carácter `?` al final de un identificador **siempre** forma parte del nombre del predicado (`empty?`, `valid?`, `has?`) — nunca propaga errores. Para propagar `Result[T, E]` usa el prefijo `try` (ver [Cap. 3](#guide/tipos-option-result))."
            }
          ]
        },
        {
          id: "rangos-y-control",
          title: "Rangos Estilo Ruby (`..` vs `...`) y Control de Flujo",
          blocks: [
            {
              type: "p",
              text: "Demantoid adopta la convención de rangos de Ruby en **todo** el lenguaje (`for ... in`, operador `in`, `case`/`match`, slicing y cuantificadores `forall`):"
            },
            {
              type: "table",
              caption: "Semántica de rangos en Demantoid",
              headers: ["Sintaxis", "Intervalo matemático", "Significado", "Uso típico"],
              rows: [
                ["`a..b`", "`[a, b]`", "**Inclusivo** (incluye `b`)", "`for i in 1..10`, `when 0..9`, `x in 1..12`"],
                ["`a..=b`", "`[a, b]`", "**Inclusivo** explícito", "Claridad explícita en `case` y `in`"],
                ["`a...b`", "`[a, b)`", "**Exclusivo / semiabierto** (excluye `b`)", "`for i in 0...arr.size`, `forall k in 0...i:`"]
              ]
            },
            {
              type: "callout",
              kind: "warning",
              title: "Cuidado con `0...i` frente a `0..i`",
              text: "En bucles con índice `0` hasta `n - 1` y en invariantes formales como `invariant forall k in 0...i: @used[k]`, usa **siempre tres puntos (`0...i`)**. Escribir `0..i` incluye `i` y produciría un acceso fuera de rango o un invariante falso."
            },
            {
              type: "code",
              lang: "dm",
              title: "control_flujo.dm",
              code: "def clasificar_mes(m: Int64) -> Str\n  # Guardas postfijas `if` / `unless` y comparaciones encadenadas\n  return \"inválido\" unless 1 <= m <= 12\n\n  # `case` / `match` con multi-patrones y rangos\n  case m\n  when 12, 1, 2 then \"invierno\"\n  when 3..5     then \"primavera\"\n  when 6..=8    then \"verano\"\n  when 9...12   then \"otoño\"\n  when _        then \"inválido\"\n  end\nend\n\ndef demo_membresia(x: Int64, nums: Array[Int64]) -> Bool\n  en_rango  = x in 0..100\n  excluido  = x not in (13, 42, 99)\n  en_array  = x in nums\n  en_texto  = \"dem\" in \"demantoid\"\n  en_rango && excluido && (en_array || en_texto)\nend"
            }
          ]
        },
        {
          id: "ergonomia-datos-bloques",
          title: "Pipeline `|>`, Swap, `with`, Destructuring, Spread y Bloques Zero-GC",
          blocks: [
            {
              type: "p",
              text: "Demantoid combina transformaciones funcionales limpias con bloques *inlined* sin asignaciones en heap (`do |x| ... end`, parámetro implícito `it` y *symbol-to-proc* `&:metodo`)."
            },
            {
              type: "code",
              lang: "dm",
              title: "ergonomia_ruby_ts.dm",
              code: "struct ServerCfg\n  host: String\n  port: Int64\n  tls: Bool\nend\n\ndef doble(x: Int64) -> Int64 = x * 2\ndef mas_diez(x: Int64) -> Int64 = x + 10\n\ndef demo_sugar\n  # 1. Pipeline `|>`\n  valor = 5 |> doble |> mas_diez   # => 20\n\n  # 2. Swap paralelo sin variable temporal\n  a, b = 10, 20\n  a, b = b, a                      # a == 20, b == 10\n\n  # 3. Actualización funcional `with`, field punning y destructuring `{ ... }`\n  host = \"0.0.0.0\"\n  port = 8080\n  cfg  = ServerCfg.new(host:, port:, tls: false)\n  prod = cfg with { port: 443, tls: true }\n  { host: h, port: p } = prod\n\n  # 4. Spread de arrays y literales de mapa\n  izq = [1, 2]\n  der = [4, 5]\n  todos = [...izq, 3, ...der]\n  precios = { \"café\" => 3, \"té\" => 2 }\n  precios[\"agua\"] = 1\n\n  # 5. Bloques inlined zero-GC: `do |x|`, `{ it * 2 }`, `&:size`\n  pares = todos.select { |x| x % 2 == 0 }\n  dobles = todos.map { it * 2 }\n  palabras = [\"ruby\", \"llvm\", \"mvs\"]\n  largos = palabras.map(&:size)\n\n  puts \"#{h}:#{p} valor=#{valor} dobles=#{dobles.size} largos=#{largos.size}\"\nend"
            },
            {
              type: "callout",
              kind: "tip",
              title: "Bloques inlined = 0 heap y control de flujo real",
              text: "Los bloques `do |x| ... end` y `{ it * 2 }` se expanden *inline* en compilación: no capturan cierres en el heap, pueden mutar variables locales y soportan `break`, `next`, `return` y `try` respetando RAII y `defer`."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Cuál es la diferencia entre `0..5` y `0...5` en Demantoid?",
          options: [
            "Son idénticos; `...` es solo un alias estilístico",
            "`0..5` incluye el 5 (`[0, 5]`), mientras que `0...5` excluye el 5 (`[0, 5)`)",
            "`0..5` excluye el 5 y `0...5` incluye el 5",
            "`0...5` solo existe dentro de `match`"
          ],
          answerIndex: 1,
          explanation:
            "Demantoid sigue la semántica de rangos de Ruby: `..` y `..=` son inclusivos (`[a, b]`) y `...` es exclusivo / semiabierto (`[a, b)`)."
        },
        {
          question: "¿Cómo se invierten todos los bits de un `UInt32` llamado `mask` en Demantoid?",
          options: [
            "`~mask`",
            "`!mask`",
            "`mask ^ 0xFFFFFFFF_u32`",
            "`not(mask)`"
          ],
          answerIndex: 2,
          explanation:
            "Demantoid no tiene operador unario `~`. La inversión bit a bit se expresa con una máscara XOR explícita: `mask ^ 0xFFFFFFFF_u32`."
        },
        {
          question: "¿Qué produce `[...a, 99, ...b]` cuando `a = [1, 2]` y `b = [3, 4]`?",
          options: [
            "Error de sintaxis",
            "Un `Array` anidado `[[1, 2], 99, [3, 4]]`",
            "Un `Array` plano `[1, 2, 99, 3, 4]`",
            "Una tupla de 3 elementos"
          ],
          answerIndex: 2,
          explanation:
            "El operador *spread* `...` expande los elementos de cada array dentro del nuevo literal `[1, 2, 99, 3, 4]`."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 3: TIPOS, STRUCTS, ENUMS, OPTION Y RESULT
    // =========================================================================
    {
      slug: "tipos-option-result",
      part: "tipos-memoria",
      number: 3,
      title: "Tipos, Structs, Enums, Option y Result",
      shortTitle: "Tipos y Errores",
      level: "Básico",
      readMinutes: 9,
      summary:
        "Sistema de tipos primitivos, `Option[T]`/`T?` con narrowing por flujo de control, `Result[T, E]` con `try`/`or`, enums con payload y tipos de refinamiento `where`.",
      badges: ["Option", "Result", "Refinamientos"],
      sections: [
        {
          id: "tipos-primitivos",
          title: "Tipos Primitivos y Structs Propios",
          blocks: [
            {
              type: "p",
              text: "Todos los tipos numéricos tienen ancho y signo explícitos, sin conversiones implícitas que puedan truncar silenciosamente:"
            },
            {
              type: "table",
              caption: "Tipos primitivos integrados",
              headers: ["Categoría", "Tipos", "Notas"],
              rows: [
                ["Enteros con signo", "`Int8`, `Int16`, `Int32`, `Int64`, `Size`", "Por defecto los literales enteros infieren `Int64`."],
                ["Enteros sin signo", "`UInt8`, `UInt16`, `UInt32`, `UInt64`, `USize`", "Usa sufijos `_u8`, `_u16`, `_u32`, `_u64`."],
                ["Punto flotante", "`Float32`, `Float64`", "IEEE 754 nativo (`3.14`, `1.0_f32`)."],
                ["Lógicos y texto", "`Bool`, `Char`, `Unit`", "`Unit` representa ausencia de valor de retorno."],
                ["Builtins de texto/colección", "`String`, `Str`, `StringBuf`, `Bytes`, `Array[T]`, `FixedArray[T, N]`", "Disponibles sin `import`."]
              ]
            },
            {
              type: "p",
              text: "Un `struct` normal es dueño exclusivo de sus campos. Dentro de un bloque `impl`, accede a los campos directamente con `@campo`:"
            },
            {
              type: "code",
              lang: "dm",
              title: "structs.dm",
              code: "struct Account\n  id: UInt64\n  owner: String\n  balance: UInt64\nend\n\nimpl Account\n  pub def new(id: UInt64, owner: Str, balance: UInt64) -> Account\n    Account.new(id: id, owner: owner.to_string, balance: balance)\n  end\n\n  pub def empty? -> Bool = @balance == 0_u64\n\n  pub def deposit!(amount: UInt64)\n    @balance += amount\n  end\nend"
            }
          ]
        },
        {
          id: "option-narrowing",
          title: "`Option[T]` / `T?` y Narrowing por Flujo de Control",
          blocks: [
            {
              type: "p",
              text: "No existen punteros nulos implícitos. Un valor opcional se escribe `Option[T]` o su abreviatura `T?`, y se representa sin boxing como `{ i8, T }` en LLVM."
            },
            {
              type: "code",
              lang: "dm",
              title: "option_narrowing.dm",
              code: "struct Perfil\n  apodo: String\n  ciudad: String?\nend\n\ndef etiqueta_usuario(perfil: Perfil?) -> String\n  # 1. Control-flow narrowing (estilo TypeScript, zero-copy)\n  return \"Anónimo\" if perfil == nil\n  # Aquí `perfil` se estrecha automáticamente de `Perfil?` a `Perfil`!\n\n  # 2. Coalescencia perezosa `??` y navegación segura `?.`\n  ciudad = perfil.ciudad ?? \"Sin ciudad\"\n\n  # 3. `if v = opt` para desempaquetar con claridad\n  if c = perfil.ciudad\n    \"#{perfil.apodo} (#{c})\"\n  else\n    \"#{perfil.apodo} — #{ciudad}\"\n  end\nend\n\ndef cache_lazy(mut cache: Int64?) -> Int64\n  # `??=` evalúa la derecha SOLO si `cache` es `None`/`nil`\n  cache ??= 42\n  cache ?? 0\nend"
            },
            {
              type: "list",
              ordered: false,
              items: [
                "Constructores: `Some(val)` y `None` / `nil`.",
                "Métodos integrados: `.some?`, `.none?`, `.unwrap`, `.unwrap_or(fallback)`.",
                "Operadores de flujo: `opt ?? fallback`, `opt ??= init`, `opt?.campo`, `opt&.metodo`, `opt or return ...`, `opt or do ... end`."
              ]
            }
          ]
        },
        {
          id: "result-y-enums",
          title: "`Result[T, E]` y Payload Enums con `match` Exhaustivo",
          blocks: [
            {
              type: "p",
              text: "Los errores recuperables se modelan con `Result[T, E]` (unboxed `{ i8, T, E }`) y se propagan con el prefijo `try` —que ejecuta `defer` y drops RAII al retornar temprano— o con bloques `or do ... end`. Los enums pueden portar datos arbitrarios y se desestructuran de forma exhaustiva en `match`:"
            },
            {
              type: "code",
              lang: "dm",
              title: "result_y_enums.dm",
              code: "enum Shape =\n  Circle(Float64) |\n  Rect(Float64, Float64) |\n  Empty\n\nenum ConfigError = MissingPort | InvalidPort(Int64)\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159265 * r * r\n  when Shape::Rect(w, h) then w * h\n  when Shape::Empty      then 0.0\n  end\nend\n\ndef validar_puerto(p: Int64) -> Result[Int64, ConfigError]\n  return Err(ConfigError::InvalidPort(p)) unless 1 <= p <= 65_535\n  Ok(p)\nend\n\ndef cargar_puerto(raw: Int64) -> Result[Int64, ConfigError]\n  # `try` propaga `Err(e)` inmediatamente ejecutando RAII y `defer`\n  puerto = try validar_puerto(raw)\n  Ok(puerto)\nend\n\ndef puerto_con_fallback(raw: Int64) -> Int64\n  validar_puerto(raw) or do\n    puts \"Puerto inválido (#{raw}), usando 8080\"\n    8080\n  end\nend"
            }
          ]
        },
        {
          id: "refinamientos",
          title: "Tipos de Refinamiento (`where`)",
          blocks: [
            {
              type: "p",
              text: "Demantoid permite expresar invariantes de dominio directamente en el tipo mediante cláusulas `where`, tanto en alias reutilizables como inline en firmas de función. El verificador nativo (`dm verify`) los demuestra estáticamente y el optimizador LLVM los aprovecha para eliminar ramas muertas:"
            },
            {
              type: "code",
              lang: "dm",
              title: "refinamientos.dm",
              code: "type PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\n# Refinamiento inline en parámetros y valor de retorno\nverified total def porcentaje_seguro(\n  n: Int64 where 0 <= n <= 10_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend"
            },
            {
              type: "p",
              text: "**¿Qué pasa si no se respeta un refinamiento?** Hay dos líneas de defensa según cómo compiles: en verificación estática (`dm verify` o `dm build --verified`), el compilador **rechaza el código antes de emitir binario** y entrega un contraejemplo concreto; si se invoca desde código no verificado en `dm run`, el contrato en runtime aborta inmediatamente:"
            },
            {
              type: "compare",
              leftTitle: "refinamiento_violado.dm (inválido)",
              leftLang: "dm",
              leftCode: "# 1) Llamar sin garantizar 0 <= x <= 10_000\nverified total def llamada_insegura(x: Int64) -> Int64\n  porcentaje_seguro(x)\nend\n\n# 2) Violar el `where` de retorno (0 <= res <= 100)\nverified total def porcentaje_roto(\n  n: Int64 where 0 <= n <= 20_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 3) Llamada desde código no verificado (`dm run`)\ndef main -> Int64\n  puts \"#{porcentaje_seguro(-1)}\"\n  0\nend",
              rightTitle: "Salida real de `dm verify` y `dm run`",
              rightLang: "text",
              rightCode: "$ dm verify refinamiento_violado.dm\nerror: formal verification failed (fn `llamada_insegura`,\n  call precondition for `porcentaje_seguro`)\n  goal: ((0 <= x) && (x <= 10000))\n  counterexample: x = -1\n  --> refinamiento_violado.dm:3:3\n   |\n 3 |   porcentaje_seguro(x)\n   |   ^^^^^^^^^^^^^^^^^^^^\n\nerror: formal verification failed (fn `porcentaje_roto`,\n  postcondition `ensures`)\n  goal: ((0 <= (n / 100)) && ((n / 100) <= 100))\n  counterexample: n = 10100\n  --> refinamiento_violado.dm:9:17\n   |\n 9 | ) -> res: Int64 where 0 <= res <= 100\n   |                 ^^^^^^^^^^^^^^^^^^^^^\n# exit code 1 (bloquea `dm build --verified`)\n\n$ dm run refinamiento_violado.dm\nCONTRACT VIOLATION [requires] in `porcentaje_seguro`:\n  contract condition evaluated to false\n# exit code 101"
            },
            {
              type: "callout",
              kind: "warning",
              title: "Doble defensa: estática (0 costo) + runtime",
              text: "Con `dm build --verified`, cualquier violación como `x = -1` o `n = 10100` detiene la compilación y nunca llega a producción; además, en `-O2`/`-O3`, una vez probado, el chequeo en runtime se elimina y pasa a LLVM como `@llvm.assume` y `range(...)`. Si ejecutas sin `--verified` (p. ej. `dm run`), los contratos siguen activos en runtime y abortan con código `101` en vez de propagar datos corruptos."
            },
            {
              type: "callout",
              kind: "verified",
              title: "«Parse, Don't Validate»",
              text: "Construye valores refinados en la frontera de entrada (CLI, red, JSON) usando un `if` normal (`if val > 0 then Ok(PositiveU64.from(val)) ...`). A partir de ese punto, todo el núcleo de tu programa recibe la garantía estática sin volver a validar ni usar `trusted`."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Cómo se propaga un `Err(e)` de un `Result[T, E]` en Demantoid?",
          options: [
            "Con el operador sufijo `expr?`",
            "Con el prefijo `try expr`",
            "Con `throw expr`",
            "Con `unwrap! expr`"
          ],
          answerIndex: 1,
          explanation:
            "`?` se reserva exclusivamente para sufijos de predicados (`empty?`, `ok?`). La propagación temprana de `Result` siempre usa el prefijo `try`."
        },
        {
          question: "Tras ejecutar `return 0 if opt == nil`, ¿de qué tipo es `opt` en las líneas siguientes de la función?",
          options: [
            "Sigue siendo `Option[T]` y requiere `.unwrap`",
            "Se estrecha automáticamente a `T` gracias al control-flow narrowing",
            "Se convierte en `RawPtr`",
            "Produce un error de tipo"
          ],
          answerIndex: 1,
          explanation:
            "El type checker realiza *control-flow narrowing* zero-copy sobre `Option[T]` tras guardas `== nil`, `!= nil`, `.none?` o `.some?`."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 4: GENÉRICOS, TRAITS, ENUMERABLE[T] Y EXTEND
    // =========================================================================
    {
      slug: "genericos-traits",
      part: "tipos-memoria",
      number: 4,
      title: "Genéricos, Traits, Enumerable[T] y extend",
      shortTitle: "Genéricos y Traits",
      level: "Intermedio",
      readMinutes: 10,
      summary:
        "Monomorfización estática a costo cero, const generics, composición pura sin herencia (`via`, `delegate`, `any Trait`), `Enumerable[T]` con `yield` y extensiones léxicas de unidades.",
      badges: ["Genéricos", "Traits", "Enumerable[T]"],
      sections: [
        {
          id: "genericos-monomorfizados",
          title: "Genéricos Monomorfizados y `const` Generics",
          blocks: [
            {
              type: "p",
              text: "Structs, funciones, traits e `impl` genéricos se monomorfizan bajo demanda en LLVM IR con **costo cero en runtime**. Puedes combinar múltiples restricciones de trait con `+` (`K: Hashable + Equatable`) y parametrizar tamaños en compilación con `const` generics:"
            },
            {
              type: "code",
              lang: "dm",
              title: "genericos.dm",
              code: "import std.prelude\n\nstruct Pair[A, B]\n  first: A\n  second: B\nend\n\nimpl[A, B] Pair[A, B]\n  pub def of(a: A, b: B) -> Pair[A, B]\n    Pair.new(first: a, second: b)\n  end\nend\n\n# Bounds compuestos (como `Map[K: Hashable + Equatable, V]` en `std.col.map`)\ndef iguales_y_hash[T: Equatable + Hashable](a: T, b: T) -> Bool\n  a.equals?(b) && a.hash64 == b.hash64\nend\n\n# Const generics en memoria estática sin heap\nstruct BufferFijo[T, const N: Size]\n  datos: FixedArray[T, N]\n  usados: Size\nend"
            },
            {
              type: "callout",
              kind: "info",
              title: "Traits sobre primitivos en `std.prelude`",
              text: "Al importar `std.prelude`, los tipos primitivos y builtins (`Int64`, `Int32`, `UInt64`, `UInt32`, `UInt8`, `Float64`, `Bool`, `String`, `Str`, `Bytes`) ya implementan `Equatable`, `Comparable`, `Hashable`, `Printable`, `Default` y `Clone`."
            }
          ]
        },
        {
          id: "composicion-sin-herencia",
          title: "Composición Pura sin Herencia (`trait`, `via`, `delegate`, `any`)",
          blocks: [
            {
              type: "p",
              text: "Demantoid **no tiene herencia de clases**. En su lugar ofrece composición explícita sin código repetitivo: traits con despacho estático por defecto, delegación de un trait completo a un campo con `via @campo`, delegación selectiva de métodos con `delegate`, suma cerrada con `via variants` y despacho dinámico explícito con `any Trait`."
            },
            {
              type: "code",
              lang: "dm",
              title: "composicion_traits.dm",
              code: "trait Auditable\n  def audit_tag -> Str\n  def bump_rev!\nend\n\nstruct AuditMeta\n  tag: String\n  rev: Int64\nend\n\nimpl Auditable for AuditMeta\n  def audit_tag -> Str = @tag\n  def bump_rev! = (@rev += 1)\nend\n\nstruct Invoice\n  total_cents: Int64\n  audit: AuditMeta\nend\n\n# Delega el trait completo en 1 línea (sin herencia)\nimpl Auditable for Invoice via @audit\n\nimpl Invoice\n  # O delega métodos puntuales hacia un campo interno\n  delegate :bump_rev! to: @audit\nend\n\n# Polimorfismo estático (monomorfizado, sin vtable)\ndef imprimir_etiqueta(item: Auditable)\n  puts item.audit_tag\nend\n\n# Polimorfismo dinámico explícito para colecciones heterogéneas\ndef listar_auditorias(items: Array[any Auditable])\n  items.each { |it| puts it.audit_tag }\nend"
            },
            {
              type: "table",
              caption: "Mecanismos de polimorfismo y reutilización",
              headers: ["Forma", "Coste runtime", "Cuándo usarla"],
              rows: [
                ["`x: Drawable` / `[T: Drawable]`", "0 (monomorfizado)", "Caso por defecto: máxima velocidad e inlining."],
                ["`impl Trait for S via @campo`", "0 (estático)", "Reutilizar comportamiento componiendo structs."],
                ["`enum E = A | B` + `impl T for E via variants`", "0 heap, sin vtable", "Conjunto cerrado y conocido de variantes (AST, UI)."],
                ["`Array[any Drawable]`", "Despacho dinámico", "Colecciones abiertas / plugins heterogéneos."]
              ]
            }
          ]
        },
        {
          id: "enumerable-yield",
          title: "`Enumerable[T]`, Métodos por Defecto e Iteradores Lazy",
          blocks: [
            {
              type: "p",
              text: "Inspirado directamente en el módulo `Enumerable` de Ruby, `std.col.iter` define `trait Enumerable[T]`. Cualquier tipo que implemente un único método `def each` usando `yield` hereda gratis casi 20 métodos de alto nivel **sin GC**: `map`, `select`, `reject`, `reduce`, `inject`, `find`, `any?`, `all?`, `none?`, `count`, `count_if`, `take`, `drop`, `flat_map`, `min_by`, `max_by`, `first`, `to_a` y `each_with_index`."
            },
            {
              type: "code",
              lang: "dm",
              title: "enumerable_lazy.dm",
              code: "import std.col.iter\nimport std.col.map\n\ndef demo_iteradores\n  # Iteradores lazy zero-alloc: combinan sin crear arrays intermedios\n  r = iter.range_iter(1, 100)\n  muestra = r.drop_iter(10).step_by(3).take_iter(5)\n  cuadrados = muestra.map { it * it }\n  suma = muestra.reduce(0) { |acc, x| acc + x }\n\n  # `for ... in` funciona sobre rangos, arrays, iteradores y `Map`\n  conteo = map.tally([\"dm\", \"rust\", \"dm\", \"ruby\", \"dm\"])\n  for (lang, n) in conteo\n    puts \"#{lang}: #{n}\"\n  end\n  puts \"cuadrados=#{cuadrados.size} suma=#{suma}\"\nend"
            }
          ]
        },
        {
          id: "extend-unidades",
          title: "Extensiones Léxicas (`extend`) y Unidades Expresivas",
          blocks: [
            {
              type: "p",
              text: "`extend Tipo` permite añadir métodos sin *monkey-patching* global: las extensiones solo son visibles en el ámbito donde se importan o se activan con `using`. La librería estándar usa este mecanismo para ofrecer unidades legibles a costo cero:"
            },
            {
              type: "code",
              lang: "dm",
              title: "extend_unidades.dm",
              code: "import std.os.time\nimport std.core.mem\n\n# Extensión propia sobre `Str`\nmodule TextoExt\n  extend Str\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\nusing TextoExt\n\ndef demo_extend\n  # De `std.os.time`: `extend Int64` -> `Duration`\n  timeout = 5.seconds\n  espera  = 250.ms\n  ventana = 2.hours\n\n  # De `std.core.mem` (100% `no_alloc`): `extend Int64` / `UInt64`\n  buf_size = 64.kb\n  limite   = 16.mb\n\n  puts \"timeout=#{timeout.humanize}, espera=#{espera.as_ms}ms, ventana=#{ventana.as_secs}s\"\n  puts \"buf=#{buf_size}B, limite=#{limite}B, blank=#{(\"   \").blank?}\"\nend"
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Qué método mínimo debe implementar un struct para obtener los ~20 métodos por defecto de `Enumerable[T]`?",
          options: [
            "`def next! -> Option[T]` y `def clone -> Self`",
            "Un único método `def each` que emita elementos con `yield`",
            "`def map` y `def select` por separado",
            "Heredar de la clase `BaseCollection`"
          ],
          answerIndex: 1,
          explanation:
            "`Enumerable[T]` construye todos sus métodos por defecto (`map`, `select`, `reduce`, `find`, `any?`, etc.) sobre un solo `def each` con `yield` inlined zero-GC."
        },
        {
          question: "¿Qué módulo debes importar para usar `64.kb` y `16.mb` en modo `no_alloc`?",
          options: [
            "`std.io.bytes`",
            "`std.os.time`",
            "`std.core.mem`",
            "`std.text.fmt`"
          ],
          answerIndex: 2,
          explanation:
            "`std.core.mem` es 100% `no_alloc` y define `extend Int64` y `extend UInt64` con `.kb`, `.mb` y `.gb`."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 5: SEGURIDAD DE MEMORIA EN 5 CAPAS (MVS + RAII)
    // =========================================================================
    {
      slug: "memoria-mvs",
      part: "tipos-memoria",
      number: 5,
      title: "Seguridad de Memoria en 5 Capas (MVS + RAII)",
      shortTitle: "Memoria MVS",
      level: "Intermedio",
      readMinutes: 12,
      summary:
        "Cómo Demantoid garantiza seguridad total de memoria sin recolector de basura y sin anotaciones de lifetime `<'a>`: propiedad exclusiva, vistas de 2ª clase, regiones, pools generacionales, concurrencia estructurada y `no_alloc`.",
      badges: ["MVS", "RAII", "no_alloc", "task_scope"],
      sections: [
        {
          id: "capa1-propiedad-raii",
          title: "Capa 1: Propiedad por Valor, `mut` Exclusivo, `uses` y RAII",
          blocks: [
            {
              type: "p",
              text: "La base de Demantoid es *Mutable Value Semantics* (MVS): un `struct` normal es dueño exclusivo de sus campos y los parámetros siguen tres reglas simples sin anotaciones de lifetime:"
            },
            {
              type: "table",
              caption: "Modos de paso de parámetros en MVS",
              headers: ["Modo", "Sintaxis", "Semántica y garantía"],
              rows: [
                ["Préstamo inmutable (defecto)", "`x: T`", "Solo lectura durante la llamada; 0 copias, 0 *moves*."],
                ["Préstamo mutable exclusivo", "`mut x: T`", "Modifica *in-place*; prohibido el aliasing con otro `mut` o lectura del mismo valor."],
                ["Transferencia de propiedad", "`take x: T`", "Mueve `x` al llamado; el compilador impide volver a usarlo (0 *use-after-move*)."],
                ["Préstamo parcial de campos", "`uses(@campo)`", "Declara qué campos lee/muta un método para evitar conflictos al iterar otro campo."]
              ]
            },
            {
              type: "p",
              text: "Al salir de cualquier ámbito léxico, los recursos (`String`, `StringBuf`, `Array`, `Pool`, `File`, `TcpStream` y tus propios structs con `impl Drop`) se liberan automáticamente en orden **LIFO**. Para acciones puntuales de limpieza, usa `defer { ... }`:"
            },
            {
              type: "code",
              lang: "dm",
              title: "capa1_raii_mvs.dm",
              code: "struct Recurso\n  id: Int64\n  activo: Bool\nend\n\nimpl Drop for Recurso\n  def drop!\n    if @activo\n      puts \"Liberando recurso ##{@id} (RAII automático)\"\n      @activo = false\n    end\n  end\nend\n\ndef consumir(take r: Recurso)\n  puts \"Consumiendo recurso ##{r.id}\"\n  # `r.drop!` se ejecuta automáticamente al terminar `consumir`\nend\n\ndef demo_raii\n  r = Recurso.new(id: 7, activo: true)\n  defer { puts \"defer ejecutado al salir del bloque\" }\n  consumir(take r)\n  # Usar `r` aquí sería error en compilación (propiedad transferida)\nend"
            }
          ]
        },
        {
          id: "capa2-vistas",
          title: "Capa 2: Vistas de Segunda Clase (`Str`, `Bytes`, `view struct`)",
          blocks: [
            {
              type: "p",
              text: "Para lograr rendimiento *zero-copy* sin lifetimes `<'a>`, las vistas (`Str`, `Bytes`, `view struct`, `view def`) son **de segunda clase**: viven exclusivamente en el stack o en registros y nunca pueden almacenarse en un `struct` normal ni en un `Array` que sobreviva a su fuente."
            },
            {
              type: "code",
              lang: "dm",
              title: "capa2_vistas.dm",
              code: "# `view struct`: puede guardar `Str` y `Bytes` SIN `<'a>`, con 0 copias\nview struct LineaLog\n  nivel: Str\n  mensaje: Str\nend\n\ndef parsear_linea(raw: Str) -> LineaLog?\n  nivel, msg = raw.split_once(':') or return nil\n  Some(LineaLog.new(nivel: nivel.trim, mensaje: msg.trim))\nend\n\n# `String` (ABI 24B en 64-bit con SSO de 23B + `.rodata` + `\\0` gratis)\n# coacciona a `Str` automáticamente, y `StringBuf.freeze` convierte en O(1) zero-copy\ndef construir_saludo(nombre: Str) -> String\n  buf = StringBuf.with_capacity(64)\n  buf << \"Hola, #{nombre}!\"\n  buf.freeze\nend"
            },
            {
              type: "callout",
              kind: "info",
              title: "Layout ABI de `String` y `Str`",
              text: "`String` ocupa 24 bytes en 64-bit (12 bytes en 32-bit) con *Small String Optimization* inline (hasta 23B/11B), literales estáticos en `.rodata` sin alloc y byte `\\0` gratis para C FFI. `Str` es una vista `Copy` de 16B/8B `(ptr, len)`."
            }
          ]
        },
        {
          id: "capa3-y-capa4",
          title: "Capas 3 y 4: Regiones Léxicas (`region`) y Pools Generacionales (`Pool[T]`)",
          blocks: [
            {
              type: "p",
              text: "**Capa 3 (`region do |arena|`)** agrupa asignaciones temporales de una fase (por ejemplo, parseo de un request HTTP o compilación de un AST) en una arena *bump* que se libera de golpe al cerrar `end`."
            },
            {
              type: "p",
              text: "**Capa 4 (`Pool[T]` + `Handle[T]`)** resuelve árboles con puntero al padre, grafos y escenas UI sin ciclos de referencia ni `Rc<RefCell<T>>`. Cada `Handle[T]` ocupa 8 bytes (`índice + generación`): si un nodo se elimina, los handles antiguos quedan invalidados al instante de forma segura."
            },
            {
              type: "code",
              lang: "dm",
              title: "capas3_4_region_pool.dm",
              code: "struct Nodo\n  nombre: String\n  padre: Handle[Nodo]?\n  hijos: Array[Handle[Nodo]]\nend\n\ndef demo_region_y_pool\n  # Capa 3: memoria de fase en arena léxica\n  region do |arena|\n    etiqueta = arena.alloc_string(\"fase-render-01\")\n    puts \"Arena usada: #{arena.used} bytes (#{etiqueta})\"\n  end # liberación determinista al salir de `region`\n\n  # Capa 4: grafo/árbol con handles generacionales (0 ciclos, 0 `<'a>`)\n  nodos = Pool[Nodo].new\n  raiz = nodos.insert!(Nodo.new(nombre: \"root\", padre: nil, hijos: []))\n  hijo = nodos.insert!(Nodo.new(nombre: \"child\", padre: raiz, hijos: []))\n  nodos[raiz].hijos.push!(hijo)\n\n  nodos.remove!(hijo)\n  puts \"¿Handle antiguo válido? #{nodos.contains?(hijo)}\" # => false\nend"
            }
          ]
        },
        {
          id: "capa5-concurrencia-y-noalloc",
          title: "Capa 5: Concurrencia Estructurada (`task_scope`) y Modo `no_alloc`",
          blocks: [
            {
              type: "p",
              text: "**Capa 5 (`task_scope`)** lanza hilos reales del sistema operativo (`pthreads`) acotados al bloque léxico: cualquier handle sin `.join` explícito se une automáticamente al salir, garantizando que ningún hilo escape con datos prestados. Para sincronización entre hilos usa `std.sync.channel` (`Channel[T]`), `std.sync.mutex` (`Mutex`, `Locked[T]`, `OnceCell[T]`) y `std.sync.atomic` (`AtomicI64`)."
            },
            {
              type: "code",
              lang: "dm",
              title: "capa5_task_scope.dm",
              code: "import std.sync.channel\nimport std.sync.atomic\n\ndef demo_concurrencia\n  ch = Channel[Int64].bounded(8)\n  contador = AtomicI64.new(0)\n\n  res = task_scope do |s|\n    t1 = s.spawn {\n      contador.fetch_add!(1)\n      ch.send!(take 21)\n      21\n    }\n    t2 = s.spawn {\n      contador.fetch_add!(1)\n      21\n    }\n    t1.join + t2.join\n  end\n\n  recibido = ch.recv! ?? 0\n  puts \"Suma=#{res}, canal=#{recibido}, hilos=#{contador.load}\"\nend"
            },
            {
              type: "callout",
              kind: "no_alloc",
              title: "Modo bare-metal `no_alloc` y compilación cruzada",
              text: "Escribe `no_alloc` justo debajo de `module MiDriver` para que `dm check` rechace estáticamente cualquier asignación en heap. Todos los 6 módulos de `std.core.*` más `std.math.decimal` son 100% `no_alloc` y compilan de forma cruzada con `dm build --target x86_64|x86|arm64|arm32|riscv64|wasm32`."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Por qué un `struct` normal no puede contener un campo de tipo `Str` o `view struct`?",
          options: [
            "Porque `Str` es más grande que `String`",
            "Porque `Str` es una vista de segunda clase acotada al stack; prohibirlo en structs normales elimina la necesidad de anotaciones `<'a>`",
            "Porque `Str` requiere recolector de basura",
            "Solo está prohibido en modo `no_alloc`"
          ],
          answerIndex: 1,
          explanation:
            "Mantener las vistas (`Str`, `Bytes`, `view struct`) en el stack/registros y exigir que los `struct` normales sean dueños de sus campos (`String`) elimina el *dangling reference* sin lifetimes `<'a>`."
        },
        {
          question: "¿Qué estructura de Demantoid resuelve árboles con punteros al padre y grafos sin ciclos de memoria?",
          options: [
            "`Pool[T]` + `Handle[T]` generacionales",
            "Punteros `RawPtr` sin comprobar",
            "Herencia múltiple de clases",
            "Variables globales mutables"
          ],
          answerIndex: 0,
          explanation:
            "`Pool[T]` almacena nodos contiguos en memoria y entrega `Handle[T]` de 8 bytes con generación, evitando ciclos y detectando accesos a nodos eliminados."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 6: VERIFICACIÓN FORMAL NATIVA (`dm verify`)
    // =========================================================================
    {
      slug: "verificacion",
      part: "verificacion-rendimiento",
      number: 6,
      title: "Verificación Formal Nativa (`dm verify`)",
      shortTitle: "Verificación Formal",
      level: "Avanzado",
      readMinutes: 14,
      summary:
        "Guía completa del verificador matemático nativo en Rust puro (0 dependencias): `verified total def`, `requires`/`ensures`/`old`, invariantes de struct y bucle (`forall k in 0...i`), arrays, ADTs, `spec def`, `proof`, contraejemplos y `specs.lock`.",
      badges: ["dm verify", "LIA + GMI", "Bitwise", "specs.lock"],
      sections: [
        {
          id: "motor-nativo",
          title: "El Verificador Nativo en Rust Puro (0 Dependencias)",
          blocks: [
            {
              type: "p",
              text: "`demantoid-verify` traduce tus funciones `verified total def` a **VIR** (*Verified Intermediate Representation*, funcional puro) y demuestra cada obligación matemática directamente en Rust puro —sin Z3 ni solvers externos— combinando **aritmética lineal entera exacta (Simplex + cortes Gomory Mixed-Integer)**, **semántica bitwise**, **ADTs (`Option`/`Result`/enums)**, **Teoría de Arrays (`Select`/`Store`)**, **EUF** y generación de **contraejemplos concretos**."
            },
            {
              type: "callout",
              kind: "verified",
              title: "44 módulos de `std/` verificados · 319+ teoremas reales",
              text: "El propio compilador verifica más de 319 teoremas no triviales en 44 módulos de la librería estándar (`std.core.*`, `std.col.*`, `std.math.*`, `std.io.*`, `std.os.*`, `std.sync.*`, `std.crypto.*`, `std.net.*`)."
            }
          ]
        },
        {
          id: "contratos-mvs-old",
          title: "`verified total def`, `requires`, `ensures` y `old(...)` con MVS",
          blocks: [
            {
              type: "p",
              text: "Porque MVS garantiza en compilación que dos parámetros `mut` jamás se solapan, `dm verify` modela mutaciones de structs como transformaciones funcionales puras sin necesidad de *separation logic* ni `requires from != to`:"
            },
            {
              type: "code",
              lang: "dm",
              title: "transferencia_verificada.dm",
              code: "type PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\nend\n\nverified total def transfer!(mut from: Account, mut to: Account, amount: PositiveU64)\n  requires from.balance >= amount\n  requires to.balance + amount <= UInt64::MAX\n  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)\n  ensures  from.balance == old(from.balance) - amount\n  ensures  to.balance   == old(to.balance) + amount\n\n  from.balance -= amount\n  to.balance   += amount\nend"
            },
            {
              type: "p",
              text: "Además de contratos en funciones de primer nivel, el verificador demuestra métodos dentro de `impl`/`extend`, llamadas encadenadas (probando automáticamente el `requires` del llamado en cada *call-site*), operaciones bitwise (`&`, `|`, `^`, `<<`, `>>`), `case`/`match` con patrones Or y rangos, y división/casts exactos:"
            },
            {
              type: "code",
              lang: "dm",
              title: "bitwise_division_match.dm",
              code: "# 1. Identidades bitwise probadas nativamente\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\n# 2. Seguridad automática de división: exige descartar `b == 0` y `MIN / -1`\nverified total def safe_ratio(a: Int64, b: Int64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  (b == 0 ==> res == 0)\n  ensures  (b != 0 ==> res == a / b)\n\n  return 0 if b == 0\n  a / b\nend\n\n# 3. `case` con multi-patrones, `in` y refinamientos inline\nverified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend"
            }
          ]
        },
        {
          id: "invariantes-while-arrays-spec",
          title: "Invariantes de Struct, Bucles `while` con `forall`, Arrays y `spec def`/`proof`",
          blocks: [
            {
              type: "p",
              text: "Los `struct` pueden declarar `invariant`s (directos o anidados) que el verificador asume a la entrada de cada método y demuestra a la salida. Los bucles `while` dentro de `verified total def` usan `invariant`, una medida de terminación `decreases` (`0 <= m_next < m`) y cuantificadores acotados `forall k in 0...i:`."
            },
            {
              type: "code",
              lang: "dm",
              title: "slab_y_bucles.dm",
              code: "struct FixedSlab[const CAPACITY: Size]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nimpl[const CAPACITY: Size] FixedSlab[CAPACITY]\n  verified total def alloc! -> res: Size?\n    ensures match res\n      when Some(idx) then idx < CAPACITY && @used[idx] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n\n    return nil if @free_count == 0\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return i\n      end\n      i += 1\n    end\n    nil\n  end\nend"
            },
            {
              type: "callout",
              kind: "warning",
              title: "Usa siempre `0...i` (exclusivo) en `forall` de bucles",
              text: "Antes de examinar `@used[i]`, los índices ya inspeccionados son `0, 1, ..., i - 1`, es decir `0...i`. Usar `0..i` afirmaría que `@used[i]` ya es `true`, lo cual es falso al entrar a la iteración."
            },
            {
              type: "p",
              text: "Para propiedades globales sobre secuencias (como conservación de saldo total en un libro contable), declara funciones matemáticas `spec def` (borradas en runtime) y cierra lemas inductivos en bloques `proof { ... }`:"
            },
            {
              type: "code",
              lang: "dm",
              title: "spec_y_proof.dm",
              code: "spec def total_supply -> Int\n  @accounts.view.map(|a| a.balance.to_int).sum\nend\n\n# Dentro de `transfer_by_index!` (tras actualizar `@accounts[i]` y `@accounts[j]`):\nproof {\n  # Verificado para límites, `i != j` y deltas exactos; 0 código emitido en runtime\n  Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n}"
            },
            {
              type: "p",
              text: "Cuando una conversión de ancho necesita evitar truncamiento (por ejemplo, de `UInt128` a `UInt64`), usa `.to_u64_exact` o `.to_i64_exact`: el verificador genera automáticamente la obligación de que el valor cabe en el tipo destino."
            }
          ]
        },
        {
          id: "contraejemplos-y-specslock",
          title: "Contraejemplos, Certificados y Bloqueo Anti-*Spec-Gaming* (`specs.lock`)",
          blocks: [
            {
              type: "p",
              text: "Si una precondición falta o un contrato es falso, `dm verify` muestra un **contraejemplo concreto** (por ejemplo `counterexample: a = -9223372036854775808, b = -1`) para que sepas de inmediato qué entrada rompe la propiedad. Además, puedes emitir certificados `.vir.txt` y bloquear el hash SHA-256 de todas tus especificaciones en CI:"
            },
            {
              type: "code",
              lang: "bash",
              title: "Verificación, certificados y `specs.lock` en CI",
              code: "# 1. Verificar e inspeccionar certificados VIR ([PROVED] / [FAILED])\ndm verify src/ledger.dm --emit-cert /tmp/certs\n\n# 2. Guardar huella SHA-256 de contratos y frontera TCB\ndm verify src/ledger.dm --lock-specs specs/ledger.lock\n\n# 3. En CI: falla al instante si alguien debilita un `requires`/`ensures` o añade `trusted`\ndm verify src/ledger.dm --check-lock specs/ledger.lock\n\n# 4. Compilar solo si todas las pruebas matemáticas pasan\ndm build --verified -O3 src/ledger.dm -o bin/ledger"
            },
            {
              type: "callout",
              kind: "tip",
              title: "¿Qué mantener fuera de `verified total def`?",
              text: "Mantén aritmética `Float64`/`Float32`, I/O de red/archivo, operaciones dinámicas sobre `String` y bucles sin `invariant`/`decreases` en funciones normales, extrayendo los núcleos de índices, límites, máscaras y contabilidad a helpers `verified total def`."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Por qué `dm verify` exige `requires !(a == Int64::MIN && b == -1)` al dividir `a / b` incluso si `b: NonZeroI64`?",
          options: [
            "Por una limitación del parser",
            "Porque en complemento a dos de 64 bits `Int64::MIN / -1` desborda y provoca una trampa de hardware (`SIGFPE` / `#DE`)",
            "Porque `b` no puede ser negativo nunca",
            "Solo es necesario en ARM32"
          ],
          answerIndex: 1,
          explanation:
            "Cada `/` o `%` genera automáticamente una obligación de seguridad de división sensible al ancho (`rhs != 0 && !(lhs == MIN && rhs == -1)`), previniendo traps de hardware."
        },
        {
          question: "¿Qué previene `dm verify app.dm --check-lock specs.lock` en un pipeline de CI?",
          options: [
            "Evita que el código tenga errores de formato",
            "Impide el *spec gaming*: detecta si alguien modificó, debilitó o eliminó contratos o bloques `trusted` respecto al hash SHA-256 aprobado",
            "Congela la versión de LLVM instalada",
            "Desactiva la optimización `-O3`"
          ],
          answerIndex: 1,
          explanation:
            "`specs.lock` registra la huella criptográfica SHA-256 de todos los contratos y fronteras TCB del módulo para detectar cambios silenciosos en revisión o CI."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 7: OPTIMIZACIONES GUIADAS POR VERIFICACIÓN Y RENDIMIENTO
    // =========================================================================
    {
      slug: "optimizacion-rendimiento",
      part: "verificacion-rendimiento",
      number: 7,
      title: "Optimizaciones Guiadas por Verificación y Rendimiento",
      shortTitle: "Optimización LLVM 23",
      level: "Avanzado",
      readMinutes: 11,
      summary:
        "Cómo las pruebas matemáticas de `demantoid-verify`, los refinamientos `where`, MVS y `no_alloc` se traducen en atributos e intrínsecos LLVM 23 (`@llvm.assume`, `willreturn`, `noalias`, `nofree`, `range`, `nsw`/`nuw`, SIMD y auto-paralelización).",
      badges: ["LLVM 23", "@llvm.assume", "SIMD", "dm bench"],
      sections: [
        {
          id: "pipeline-visual",
          title: "Del Verificador Formal al Optimizador LLVM 23",
          blocks: [
            {
              type: "p",
              text: "En la mayoría de lenguajes, los contratos y aserciones solo añaden coste en runtime. En Demantoid ocurre lo contrario: **cuanto más demuestras, más rápido compila tu código**. Cuando compilas con `--verified` en `-O2`/`-O3`/`-Ofast`, las comprobaciones redundantes en runtime desaparecen y cada hecho probado se inyecta de forma 100% sana (*sound*) en el IR de LLVM 23:"
            },
            {
              type: "pipeline",
              title: "Pipeline: Verificador Formal Nativo → Optimizador LLVM 23"
            }
          ]
        },
        {
          id: "mapa-garantias-llvm",
          title: "Qué Garantías Demantoid Inyecta en LLVM 23",
          blocks: [
            {
              type: "table",
              caption: "Traducción de garantías estáticas a atributos e intrínsecos LLVM 23",
              headers: ["Fuente en Demantoid", "Emisión en LLVM 23 IR", "Optimización habilitada"],
              rows: [
                ["`requires`, `where`, `invariant`, `ensures` verificados", "`call void @llvm.assume(i1 ...)` + `range(iN lo, hi)`", "Elimina ramas muertas, *bounds checks* y divisiones redundantes."],
                ["`verified total def`", "`nounwind willreturn`", "Permite eliminar llamadas muertas y mover código fuera de bucles (LICM)."],
                ["Pureza (`pure` / análisis interprocedural)", "`memory(none)` / `memory(read)`", "CSE, memorización en registros y *hoisting* agresivo."],
                ["MVS (`mut` exclusivo, `self`, préstamos)", "`noalias`, `readonly`, `nonnull`, `dereferenceable(N)`, `align(A)`", "Vectorización automática SIMD y eliminación de recargas de memoria."],
                ["Módulo `no_alloc`", "`nofree` (y `nosync` si no hay hilos/atómicos)", "Demuestra que los punteros permanecen válidos tras llamadas."],
                ["Bucles `for` / `while` acotados y rangos probados", "`nsw` / `nuw`, `getelementptr inbounds`, `!llvm.loop.vectorize.enable`", "Inducción SCEV limpia, vectorización AVX2/NEON y paralelización automática."]
              ]
            },
            {
              type: "compare",
              leftTitle: "Código Demantoid verificado (.dm)",
              leftLang: "dm",
              leftCode: "type PositiveU64 = UInt64 where self > 0\n\nverified total def scale_div(\n  a: UInt64 where a <= 1_000_000,\n  d: PositiveU64\n) -> res: UInt64\n  ensures res <= a\n  a / d\nend",
              rightTitle: "LLVM 23 IR optimizado (--verified -O3)",
              rightLang: "llvm",
              rightCode: "define noundef i64 @scale_div(\n  i64 noundef range(i64 0, 1000001) %a,\n  i64 noundef range(i64 1, 0) %d\n) local_unnamed_addr #0 {\nentry:\n  ; `d != 0` probado -> sin rama de trap ni panic\n  ; `willreturn` + `memory(none)` -> especulable y CSE\n  %div = udiv i64 %a, %d\n  ret i64 %div\n}\nattributes #0 = { mustprogress nofree norecurse\n                  nosync nounwind willreturn memory(none) }"
            },
            {
              type: "callout",
              kind: "verified",
              title: "100% Soundness: cero UB en código no verificado",
              text: "El compilador **jamás** emite `@llvm.assume` ni elimina chequeos sobre contratos sin verificar, ni sobre expresiones con efectos secundarios, `old(...)` o `forall`. La eliminación de contratos en runtime solo se activa cuando `--verified` confirma que el módulo pasó `demantoid-verify` (o mediante `--no-runtime-contracts`)."
            }
          ]
        },
        {
          id: "flags-reporte-bench",
          title: "Niveles de Optimización, `--opt-report` y `dm bench`",
          blocks: [
            {
              type: "p",
              text: "Demantoid expone control granular sobre LLVM 23 (niveles `-O0`..`-O3`/`-Os`/`-Oz`/`-Ofast`, `--lto thin|full`, `--cpu`, `--features`, `--auto-parallel`, `--par-threshold`) más un reporte detallado de optimizaciones (`--opt-report`) y un runner de benchmarks multi-nivel (`dm bench`):"
            },
            {
              type: "code",
              lang: "bash",
              title: "Compilación de máximo rendimiento y benchmarking",
              code: "# Compilar con pruebas formales, LTO completo y reporte de optimizaciones\ndm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app\n\n# Inspeccionar el IR optimizado y el ensamblador final\ndm build --verified -O3 --emit-llvm out.ll --emit-asm out.s src/main.dm -o bin/app\n\n# Benchmark multi-nivel comparando O0, O1, O2, O3 y Ofast (5 corridas cada uno)\ndm bench --verified --levels O0,O1,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm"
            },
            {
              type: "table",
              caption: "Resultados reales de la suite `programs/17_stdlib_benchmarks.dm`",
              headers: ["Benchmark", "Baseline (`-O2`)", "Optimizado (`-O3`)", "Mejora"],
              rows: [
                ["`matmul` 64×64 `Float64` (`Vec4f64` SIMD)", "1.055 ms", "0.676 ms", "**1.56×**"],
                ["`sha256_hex` (640 KB)", "4.775 ms", "2.707 ms (231 MB/s)", "**1.76×**"],
                ["`json_valid?` + `json_path_raw` (5k)", "8.481 ms", "4.598 ms", "**1.84×**"],
                ["`csv_get_by_header` (2k lookups)", "3.390 ms", "1.147 ms", "**2.96×**"],
                ["`RingBuf256` (200k push/pop, `no_alloc`)", "0.299 ms", "0.263 ms", "**1.14×**"],
                ["**Suite completa**", "**28.990 ms**", "**16.892 ms**", "**1.72× (-41.7%)**"]
              ]
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Qué atributo LLVM habilita directamente la palabra clave `total` en una función verificada?",
          options: [
            "`optnone`",
            "`willreturn` (junto con `nounwind` al no poder divergir ni entrar en bucles infinitos)",
            "`cold`",
            "`sanitize_address`"
          ],
          answerIndex: 1,
          explanation:
            "`total` garantiza terminación finita, lo que permite emitir `willreturn` para que LLVM pueda eliminar llamadas sin uso o moverlas fuera de bucles."
        },
        {
          question: "¿Qué flag permite ver cuántas constantes, funciones puras, parámetros `noalias` y `@llvm.assume` aplicó el compilador?",
          options: [
            "`--emit-cert`",
            "`--opt-report`",
            "`--check-lock`",
            "`--json`"
          ],
          answerIndex: 1,
          explanation:
            "`--opt-report` imprime el `Demantoid Optimization Report` con métricas de pases AST, análisis semánticos, loops vectorizables/paralelos y `@llvm.assume` emitidos."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 8: C FFI SEGURO Y AUDITORÍA TCB (`dm audit`)
    // =========================================================================
    {
      slug: "c-ffi-auditoria",
      part: "ecosistema",
      number: 8,
      title: "C FFI Seguro y Auditoría TCB (`dm audit`)",
      shortTitle: "C FFI y Auditoría",
      level: "Intermedio",
      readMinutes: 9,
      summary:
        "Interoperabilidad nativa con bibliotecas C11 sin sobrecosto usando `#[repr(C)]`, `extern_spec`, alias `as`, `CStr` zero-alloc, bloques `trusted`, RAII `Drop`/`defer` y auditoría TCB con `dm audit --json`.",
      badges: ["C FFI", "trusted", "dm audit"],
      sections: [
        {
          id: "patron-ffi",
          title: "Patrón Seguro de Envoltorio C en 4 Pasos",
          blocks: [
            {
              type: "p",
              text: "Demantoid enlaza directamente con código fuente C (`--c-src`), bibliotecas estáticas/dinámicas (`-L`, `-l`) o auto-enlace aislado por módulo (`link: \"...\"`). Cada llamada a C queda confinada en bloques `trusted(reason: \"...\")` auditables:"
            },
            {
              type: "list",
              ordered: true,
              items: [
                "**Alinea el ABI C** con `#[repr(C)]` para structs compartidos.",
                "**Declara los símbolos C** dentro de `extern_spec(\"nombre\", link: \"lib\")`, usando alias `as \"c_symbol\"` para conservar nombres idiomáticos con `?`/`!` y contratos `ensures` opcionales.",
                "**Encapsula `RawPtr`/`CStr` en un struct RAII** con `impl Drop` (o `defer`), validando `!ffi.null?(@raw)` y aislando lo mínimo imprescindible dentro de `trusted(reason: \"...\")`.",
                "**Compila y audita la TCB** con `dm audit`."
              ]
            },
            {
              type: "code",
              lang: "dm",
              title: "counter_wrapper.dm",
              code: "module CounterWrapper\nimport std.os.ffi\n\n# 1. Layout exacto de C\n#[repr(C)]\nstruct Vec2C\n  x: Float64\n  y: Float64\nend\n\n# 2. Declaraciones externas con alias idiomáticos y auto-link\nextern_spec(\"counter_c\")\n  def create(label: CStr, initial: Int64, step: Int64) -> RawPtr as \"dm_demo_counter_create\"\n  def inc!(handle: RawPtr) -> Int64                              as \"dm_demo_counter_inc\"\n  def free!(handle: RawPtr)                                      as \"dm_demo_counter_free\"\n  def scale!(mut v: Vec2C, factor: Float64)                      as \"vec2_scale\"\nend\n\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\n# 3. Envoltorio RAII seguro sobre el handle opaco\npub struct Counter\n  raw: RawPtr\nend\n\nimpl Drop for Counter\n  def drop!\n    close!\n  end\nend\n\nimpl Counter\n  pub def open(label: Str, initial: Int64, step: Int64) -> Counter\n    ptr = trusted(reason: \"C constructor copies NUL-terminated label and returns owned handle\") do\n      # `label.as_cstr` aprovecha el `\\0` nativo de `String` (0 mallocs extra)\n      counter_c.create(label.as_cstr, initial, step)\n    end\n    Counter.new(raw: ptr)\n  end\n\n  pub def inc! -> Int64\n    return 0 if ffi.null?(@raw)\n    trusted(reason: \"@raw checked non-null before calling dm_demo_counter_inc\") do\n      counter_c.inc!(@raw)\n    end\n  end\n\n  pub def close!\n    if !ffi.null?(@raw)\n      trusted(reason: \"Releases opaque C handle at most once and zeroes @raw\") do\n        counter_c.free!(@raw)\n      end\n      @raw = ffi.null\n    end\n  end\nend"
            }
          ]
        },
        {
          id: "compilacion-y-auditoria",
          title: "Enlace con C y Auditoría TCB (`dm audit`)",
          blocks: [
            {
              type: "p",
              text: "Toda superficie no probada por el compilador —cada `extern_spec` y cada bloque `trusted`— forma parte de tu **TCB** (*Trusted Computing Base*). `dm audit` enumera exactamente qué archivo, línea, símbolo C, biblioteca enlazada y justificación `reason:` existen en el árbol de dependencias:"
            },
            {
              type: "code",
              lang: "bash",
              title: "Compilar con fuentes C y auditar la TCB",
              code: "# Compilar y ejecutar enlazando una fuente C11 directamente (`-lm` se auto-enlaza)\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n\n# Enlazar contra una librería del sistema o local\ndm build -L /usr/local/lib -l mylib src/app.dm -o bin/app\n\n# Reporte legible para humanos y salida JSON para políticas de seguridad en CI\ndm audit programs/16_c_ffi_library.dm\ndm audit programs/16_c_ffi_library.dm --json"
            },
            {
              type: "callout",
              kind: "tip",
              title: "Auto-link aislado por módulo",
              text: "Cuando un módulo declara `extern_spec(\"ssl\", link: \"ssl\")` (como `std.net.tls` con OpenSSL o `std.data.sqlite` con SQLite3), el enlazador solo añade `-lssl` o `-lsqlite3` si tu programa realmente importa ese módulo."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Por qué todo bloque `trusted` exige un argumento `reason: \"...\"`?",
          options: [
            "Se imprime en `stdout` cada vez que se ejecuta el bloque",
            "Documenta el invariante humano que justifica la frontera insegura y aparece explícitamente en `dm audit` y `dm audit --json`",
            "Lo requiere LLVM para generar símbolos de depuración",
            "Es opcional y el compilador lo ignora"
          ],
          answerIndex: 1,
          explanation:
            "Demantoid trata cada `trusted` como una frontera auditable de la TCB: el `reason:` documenta por qué es seguro y `dm audit` lo reporta junto con la huella SHA-256."
        },
        {
          question: "¿Qué garantiza implementar `impl Drop` (poniendo `@raw = ffi.null` en `close!`) alrededor de un handle C?",
          options: [
            "Evita fugas de memoria y *double-free* incluso ante retornos tempranos o `try`",
            "Permite compartir el puntero sin sincronización entre hilos",
            "Elimina la necesidad de `extern_spec`",
            "Convierte la biblioteca C en código `no_alloc`"
          ],
          answerIndex: 0,
          explanation:
            "Al salir del ámbito léxico (incluidos retornos tempranos y `try`), RAII invoca `drop!`, y poner `@raw = ffi.null` hace idempotente a `close!`."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 9: PROYECTOS REALES PASO A PASO (`examples/`)
    // =========================================================================
    {
      slug: "proyectos-reales",
      part: "ecosistema",
      number: 9,
      title: "Proyectos Reales Paso a Paso (`examples/`)",
      shortTitle: "Proyectos Reales",
      level: "Intermedio",
      readMinutes: 12,
      summary:
        "Recorrido guiado por los 6 ejemplos arquitectónicos oficiales de `examples/`: servidor HTTP zero-copy, ledger financiero verificado, UI + grafo con `Pool`, driver UART bare-metal, parser Ethernet/IPv4/UDP y slab allocator + C FFI.",
      badges: ["6 Ejemplos", "Alto y Bajo Nivel"],
      sections: [
        {
          id: "mapa-ejemplos",
          title: "Mapa de los 6 Ejemplos Oficiales",
          blocks: [
            {
              type: "p",
              text: "La carpeta `examples/` demuestra cómo se combinan todas las piezas de Demantoid desde servidores web hasta firmware *bare-metal*:"
            },
            {
              type: "table",
              caption: "Los 6 diseños oficiales en `examples/`",
              headers: ["Archivo", "Dominio", "Características clave"],
              rows: [
                ["`01_http_mini_server.dm`", "Backend Web", "`view struct HttpRequest`, `StringBuf <<`, `region`, `task_scope`, `spawn_detached`."],
                ["`02_verified_ledger.dm`", "Finanzas / Formal", "`PositiveU64`, `BasisPoints`, `transfer!` MVS, `spec def total_supply`, `proof { Seq.lemma_sum_two_updates }`."],
                ["`03_graph_and_ui_traits.dm`", "UI / Grafos", "`trait`/`via @audit`/`delegate`, `Array[any Drawable]`, `enum via variants`, `Pool[SceneNode]` + `uses(@config)`."],
                ["`04_baremetal_uart_ringbuf.dm`", "Embebido `no_alloc`", "`no_alloc`, `FixedRingBuf[T, N]` verificado, `#[repr(C)] Pl011Regs`, `on_rx_irq!` acotado."],
                ["`05_zero_copy_packet_parser.dm`", "Red / Kernel", "`no_alloc`, `view struct` encadenados (Ethernet → IPv4 → UDP), 0 *buffer over-reads* probados."],
                ["`06_slab_allocator_and_ffi.dm`", "Sistemas / Allocator", "`FixedSlab[BLOCK_SIZE, CAPACITY]` con `forall k in 0...i`, `BlockToken` lineal (`take`), `Path.with_cstr` + `defer`."]
              ]
            }
          ]
        },
        {
          id: "ejemplo-01-02-03",
          title: "Alto Nivel: Servidor HTTP, Ledger Verificado y Escena UI con `Pool`",
          blocks: [
            {
              type: "p",
              text: "**1. `01_http_mini_server.dm`** combina `view struct HttpRequest` (parsea peticiones de varios MB con 0 copias y 0 `<'a>`), `StringBuf << \"<li>...\"` (fusión de interpolación directa al buffer sin strings temporales y `.freeze` O(1)), una arena `region do |arena|` por request y paralelismo estructurado con `task_scope`."
            },
            {
              type: "p",
              text: "**2. `02_verified_ledger.dm`** demuestra la sinergia entre MVS y verificación formal: en `transfer!(mut from, mut to, amount)` no hace falta escribir `requires from != to` porque MVS ya prohíbe el aliasing; en `transfer_by_index!(i, j, amount)` (donde los índices sí podrían coincidir) el contrato exige `i != j` y cierra la conservación global con `spec def total_supply` + `proof { Seq.lemma_sum_two_updates(...) }`."
            },
            {
              type: "p",
              text: "**3. `03_graph_and_ui_traits.dm`** muestra cómo modelar un árbol de escena UI con punteros al padre sin `Rc<RefCell>` usando `Pool[SceneNode]` + `Handle[SceneNode]`, y cómo `uses(@config)` permite mutar nodos mientras se lee el tema global:"
            },
            {
              type: "code",
              lang: "dm",
              title: "Extracto de `examples/03_graph_and_ui_traits.dm`",
              code: "# Préstamo parcial `uses(@config)`: disjunto de `mut @nodes`!\npub def apply_theme_to(uses(@config), mut node: SceneNode)\n  if @config.dark_mode\n    # ajusta contraste según @config.scale\n  end\nend\n\npub def refresh_all!\n  @nodes.each_mut do |node|\n    apply_theme_to(mut node) # Compila limpio sin pelear con el borrow checker\n  end\nend"
            }
          ]
        },
        {
          id: "ejemplo-04-05-06",
          title: "Muy Bajo Nivel: UART Bare-Metal, Parser Zero-Copy y Slab Allocator",
          blocks: [
            {
              type: "p",
              text: "**4. `04_baremetal_uart_ringbuf.dm`** está marcado con `no_alloc`. Su `FixedRingBuf[UInt8, 256]` usa aritmética lineal en `push!` para que el verificador pruebe `tail < N`, y aísla los registros físicos `Pl011Regs` en 3 métodos `trusted` diminutos mientras la rutina de interrupción `on_rx_irq!` es `verified total` (latencia acotada a 32 lecturas)."
            },
            {
              type: "p",
              text: "**5. `05_zero_copy_packet_parser.dm`** encadena tres vistas de 2ª clase (`EthFrame` → `Ipv4Packet` → `UdpDatagram`) sobre un buffer crudo `Bytes` de la NIC. Las guardas verificadas (`total_len < ihl || total_len > pkt.size`) eliminan vulnerabilidades de lectura fuera de límites estilo *Heartbleed*."
            },
            {
              type: "p",
              text: "**6. `06_slab_allocator_and_ffi.dm`** implementa un *slab allocator* O(1) sin heap del SO donde cada bloque alocado devuelve un `BlockToken` no copiable: `free!(take tok)` consume el token en el sistema de tipos, haciendo imposibles el *double-free* y el *use-after-free*."
            },
            {
              type: "code",
              lang: "dm",
              title: "Extracto de `examples/05_zero_copy_packet_parser.dm`",
              code: "verified total def inspect_dns_query(nic_frame: Bytes) -> Result[UdpDatagram, NetError]\n  eth = try parse_ethernet(nic_frame)\n  return Err(NetError::UnsupportedEthertype) unless eth.ethertype == ETHERTYPE_IPV4\n\n  ip = try parse_ipv4(eth.payload)\n  return Err(NetError::NotUdp) unless ip.protocol == IP_PROTO_UDP\n\n  udp = try parse_udp(ip.payload)\n  Ok(udp)\nend"
            },
            {
              type: "callout",
              kind: "tip",
              title: "Prueba los 29 programas ejecutables en `programs/`",
              text: "Además de los 6 diseños de `examples/`, el repositorio incluye 29 programas ejecutables en `programs/` (desde `01_hello_ruby_style.dm` hasta `29_std_https_tls_gzip.dm`) que puedes ejecutar ya mismo con `dm run programs/02_verified_bank_and_math.dm`."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "En `06_slab_allocator_and_ffi.dm`, ¿cómo impide el compilador liberar el mismo bloque del slab dos veces?",
          options: [
            "Con un recolector de basura en segundo plano",
            "`BlockToken` no implementa `Copy` y `free!(take tok)` consume su propiedad por valor",
            "Mediante un `HashSet` global en tiempo de ejecución",
            "Usando un bloque `trusted` en el llamador"
          ],
          answerIndex: 1,
          explanation:
            "Al pasar `take tok: BlockToken`, el llamador pierde la propiedad del token; intentar volver a pasarlo a `free!` o a `bytes_mut!` es un error en tiempo de compilación."
        },
        {
          question: "¿Qué problema resuelve `uses(@config)` en `03_graph_and_ui_traits.dm`?",
          options: [
            "Importa un módulo de configuración externo",
            "Declara un préstamo parcial solo sobre `@config`, permitiendo llamar al método mientras se itera mutablemente `@nodes`",
            "Activa el modo `no_alloc` para ese método",
            "Convierte el método en una función C FFI"
          ],
          answerIndex: 1,
          explanation:
            "`uses(@config)` informa al verificador MVS que el método solo lee `@config`, por lo que es disjunto del préstamo mutable sobre `@nodes`."
        }
      ]
    },

    // =========================================================================
    // CAPÍTULO 10: TOOLING, TESTING, LSP Y BUENAS PRÁCTICAS
    // =========================================================================
    {
      slug: "tooling-buenas-practicas",
      part: "ecosistema",
      number: 10,
      title: "Tooling, Testing, LSP y Buenas Prácticas",
      shortTitle: "Tooling y Prácticas",
      level: "Básico",
      readMinutes: 8,
      summary:
        "Pruebas nativas con `dm test` y `std.test`, formateo canónico `dm fmt`, Language Server `dm lsp`, extensión VS Code / Antigravity y checklist de buenas prácticas.",
      badges: ["dm test", "dm fmt", "dm lsp", "VSIX"],
      sections: [
        {
          id: "testing-std-test",
          title: "Testing Nativo (`dm test` + `std.test`)",
          blocks: [
            {
              type: "p",
              text: "`dm test` descubre automáticamente todos los archivos `*_test.dm` en tu proyecto (o en la ruta que indiques), los compila nativamente vía LLVM y ejecuta sus aserciones. `std.test` proporciona aserciones genéricas (`eq!`, `ne!`, `approx!`, `true!`, `false!`, `ok!`, `err!`, `some!`, `none!`) y `BenchTimer` para micro-benchmarks:"
            },
            {
              type: "code",
              lang: "dm",
              title: "tests/math_test.dm",
              code: "module MathTest\nimport std.test\nimport std.math\nimport std.math.decimal\n\ndef main\n  test.eq!(math.gcd(48, 18), 6)\n  test.ne!(math.clamp_i64(150, 0, 100), 150)\n  test.approx!(math.sqrt(2.0), 1.41421356, 1.0e-6)\n  test.true!(math.is_prime?(97), \"97 debe ser primo\")\n\n  precio = test.ok!(decimal.parse(\"19.95\"))\n  doble  = precio.add(precio)\n  test.true!(doble.format.eq_str?(\"39.90\"), \"suma decimal exacta\")\n\n  timer = BenchTimer.start(\"gcd_10k\", 10_000)\n  10_000.times { |i| math.gcd(i + 48, 18) }\n  timer.report\nend"
            },
            {
              type: "code",
              lang: "bash",
              title: "Ejecutar pruebas y verificar formato",
              code: "dm test                       # Descubre y corre todos los `*_test.dm`\ndm test tests/math_test.dm    # Ejecuta una suite puntual\ndm fmt src/main.dm            # Formatea in-place (2 espacios estilo Ruby)\ndm fmt --check src/ tests/    # Falla en CI si algún archivo no está formateado"
            }
          ]
        },
        {
          id: "lsp-y-ide",
          title: "Language Server (`dm lsp`) y Extensión IDE",
          blocks: [
            {
              type: "p",
              text: "El compilador incluye un **Language Server JSON-RPC 2.0 zero-dependency** (`dm lsp`) y un paquete VSIX listo para instalar en Antigravity IDE y VS Code:"
            },
            {
              type: "list",
              ordered: false,
              items: [
                "**Diagnósticos en vivo:** errores de lexer, parser, tipos, MVS, vistas y `no_alloc` al escribir.",
                "**Hover enriquecido:** muestra firmas, tipos inferidos y contratos `verified`/`requires`/`ensures`.",
                "**Autocompletado inteligente:** `@campos`, métodos de structs y los módulos `std.*`.",
                "**Go-to-definition:** salta a símbolos locales y directamente al código fuente en `std/<modulo>.dm`."
              ]
            },
            {
              type: "code",
              lang: "bash",
              title: "Instalar la extensión VSIX en Antigravity IDE / VS Code",
              code: "code --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix"
            }
          ]
        },
        {
          id: "checklist-buenas-practicas",
          title: "Checklist de Buenas Prácticas en Demantoid",
          blocks: [
            {
              type: "list",
              ordered: true,
              items: [
                "**Prefiere vistas `Str` y `Bytes` en parámetros de lectura:** evita clonar `String` innecesariamente; usa `String` solo cuando el struct sea dueño del dato.",
                "**Usa llamadas calificadas al importar `std/`:** `json.parse(...)`, `array.chunks(...)`, `iter.range_iter(...)`, `decimal.parse(...)` hacen obvio el origen de cada símbolo.",
                "**Separa el núcleo verificable del I/O:** pon aritmética, índices, máscaras y reglas de negocio en `verified total def` y deja red/archivos fuera.",
                "**Recuerda los rangos estilo Ruby:** `0...n` para semiabiertos (`[0, n)`) y `1..n` para inclusivos (`[1, n]`), especialmente en `forall` y bucles `while`.",
                "**Invierte bits con XOR, nunca con `~`:** escribe `x ^ 0xFFFFFFFF_u32` o usa los helpers de `std.core.bits` / `std.core.mmio`.",
                "**Mantén tu TCB mínima y auditada:** confina cada llamada C en wrappers RAII con `impl Drop`, justifica cada `trusted(reason: ...)` y verifica `dm audit --json` + `dm verify --check-lock specs.lock` en CI.",
                "**Sigue el bucle de verificación completo:** `dm check` → `dm verify` → `dm audit` → `dm test` → `dm build --verified -O3 --opt-report`."
              ]
            },
            {
              type: "callout",
              kind: "tip",
              title: "Explora los 62 módulos de la Librería Estándar",
              text: "Ahora que dominas el lenguaje completo, abre el explorador de la **Librería Estándar** en la barra lateral para consultar los 62 módulos reales organizados en 11 dominios con ejemplos listos para copiar."
            }
          ]
        }
      ],
      quiz: [
        {
          question: "¿Qué patrón de nombres de archivo descubre automáticamente `dm test`?",
          options: [
            "`test_*.dm`",
            "`*_test.dm`",
            "`*.spec.dm`",
            "Cualquier `.dm` dentro de `src/`"
          ],
          answerIndex: 1,
          explanation:
            "`dm test` busca y ejecuta nativamente todos los archivos terminados en `_test.dm`."
        },
        {
          question: "¿Cuál es la secuencia recomendada de comandos antes de hacer *release* de un módulo crítico con C FFI y contratos?",
          options: [
            "Solo `dm run`",
            "`dm check` → `dm verify --check-lock specs.lock` → `dm audit --json` → `dm test` → `dm build --verified -O3`",
            "Solo `dm fmt` y `dm parse`",
            "`dm build -O0` sin verificar"
          ],
          answerIndex: 1,
          explanation:
            "Ese flujo valida tipos/MVS, comprueba las pruebas matemáticas y la integridad de `specs.lock`, audita la frontera TCB, corre los tests nativos y compila con optimizaciones guiadas por verificación."
        }
      ]
    }
  ]
};
