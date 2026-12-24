// Demantoid Documentation — Part I: Fundamentos (Chapters 1, 2, 3)
// Loaded before website/data/guide.js

window.DEMANTOID_CHAPTERS_P1_ES = [
  // ===========================================================================
  // CAPÍTULO 1: INTRODUCCIÓN, INSTALACIÓN, MÓDULOS Y CLI `dm`
  // ===========================================================================
  {
    slug: "introduccion",
    part: "fundamentos",
    number: 1,
    title: "Introducción, Instalación, Módulos y CLI `dm`",
    shortTitle: "Introducción y CLI",
    level: "Básico",
    readMinutes: 14,
    cardSummary:
      "Pilares de diseño, instalación del compilador, estructura de proyectos, módulos y los 11 comandos del CLI dm.",
    summary:
      "Filosofía y los cinco pilares de Demantoid, compilación e instalación del compilador `dm`, anatomía de un proyecto, sistema de módulos (`module`, `import`, `as`, `pub`), y referencia exhaustiva de los 11 comandos del CLI con salidas reales.",
    badges: ["LLVM 23", "MVS", "Módulos", "CLI dm"],
    sections: [
      {
        id: "filosofia-pilares",
        title: "Filosofía y los Cinco Pilares de Demantoid",
        blocks: [
          {
            type: "p",
            text: "**Demantoid** es un lenguaje de programación compilado a código máquina nativo (**x86, x86-64, ARM32, ARM64, RISC-V 64 y Wasm32** mediante **LLVM 23**) concebido para eliminar el falso dilema entre escribir código legible y construir sistemas de alto rendimiento matemáticamente confiables."
          },
          {
            type: "p",
            text: "Mientras los lenguajes de scripting sacrifican latencia predecible por ergonomía, y los lenguajes de sistemas tradicionales imponen anotaciones de *lifetimes* (`<'a>`) o dejan la corrección de invariantes a pruebas manuales, Demantoid integra **cinco pilares ortogonales** en un único binario:"
          },
          {
            type: "table",
            caption: "Los cinco pilares arquitectónicos de Demantoid",
            headers: ["Pilar", "Qué ofrece en la práctica", "Dónde profundizar"],
            rows: [
              [
                "**1. Ergonomía Ruby + TypeScript**",
                "Bloques limpios `def ... end`, forma corta `=`, campos `@campo`, interpolación `\"#{expr}\"`, predicados `?`, mutadores `!`, rangos estilo Ruby (`..` / `...`), `case`/`match`, `|>`, `with`, destructuring `{ a, b } = s`, bloques inlined zero-GC (`do |x|`, `it`, `&:metodo`) y *narrowing* automático de `Option[T]`.",
                "[Cap. 2](#guide/sintaxis-ergonomia) y [Cap. 3](#guide/tipos-option-result)"
              ],
              [
                "**2. Memoria determinista MVS en 5 capas**",
                "Cero Garbage Collector y cero lifetimes `<'a>`. Propiedad por valor y `mut` exclusivo (Capa 1), vistas de 2ª clase `StrView`/`Bytes`/`view struct` (Capa 2), regiones léxicas `region do |arena|` (Capa 3), `Pool[T]` + `Handle[T]` generacionales sin ciclos (Capa 4), concurrencia estructurada `task_scope` (Capa 5), RAII LIFO (`impl Drop` / `defer`) y modo *bare-metal* `no_alloc`.",
                "[Cap. 5](#guide/memoria-mvs-no-alloc)"
              ],
              [
                "**3. Verificador formal nativo (0 deps)**",
                "Motor matemático escrito en Rust puro dentro de `demantoid-verify` (sin Z3 ni solvers externos): LIA exacto + cortes Gomory (GMI), bitwise `&`/`|`/`^`/`<<`/`>>`, arrays McCarthy ROW, ADTs, `while` con `invariant`/`decreases`/`forall`, contraejemplos concretos y bloqueo SHA-256 `specs.lock` contra *spec gaming*. Verifica **319+ teoremas** en 44 módulos de `std/`.",
                "[Cap. 6](#guide/verificacion-formal)"
              ],
              [
                "**4. Optimización LLVM 23 guiada por pruebas**",
                "Cada contrato demostrado (`requires`, `where`, `ensures`, `invariant`, `total`), cada garantía MVS (`mut` disjunto) y `no_alloc` se bajan de forma 100% sana a `@llvm.assume`, `range(iN lo, hi)`, `willreturn`, `noalias`, `nofree`, `nsw`/`nuw`, SIMD y auto-paralelización en 6 arquitecturas.",
                "[Cap. 7](#guide/optimizacion-llvm)"
              ],
              [
                "**5. C FFI de primera clase y TCB auditable**",
                "Layouts exactos `#[repr(C)]`, `extern_spec(\"lib\", link: \"...\")` con alias idiomáticos `as \"c_sym\"`, `String` terminado en `\\0` gratis (`String.as_cstr -> ffi.CStr`), aislamiento obligatorio en `trusted(reason: \"...\")` y auditoría completa en JSON con `dm audit`.",
                "[Cap. 8](#guide/c-ffi-auditoria)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Por qué «Demantoid»?",
            text: "El demantoide es la variedad verde esmeralda más rara y brillante del granate andradita, célebre por poseer una dispersión óptica superior incluso a la del diamante. El lenguaje toma esa metáfora: claridad cristalina al leerlo y rigor matemático inflexible bajo la superficie."
          }
        ]
      },
      {
        id: "instalacion-requisitos",
        title: "Instalación, Prerrequisitos y Configuración del Entorno",
        blocks: [
          {
            type: "p",
            text: "El compilador `dm`, su verificador formal y el runtime `crates/demantoid-rt` están escritos íntegramente en Rust; para generar código máquina nativo invoca la cadena de herramientas de **LLVM 23** (`clang`, `opt`, `llc`) y enlaza contra la biblioteca estática `libdemantoid_rt.a`."
          },
          {
            type: "table",
            caption: "Prerrequisitos del sistema",
            headers: ["Componente", "Requisito", "Para qué se usa"],
            rows: [
              ["**Rust Toolchain**", "`rustc` y `cargo` (stable reciente)", "Compilar el workspace del compilador `dm` y ejecutar `cargo test --workspace`."],
              ["**LLVM 23 / Clang**", "`clang`, `opt`, `llc` en el `PATH`", "Optimización IR, compilación nativa (`dm build`, `dm run`, `dm bench`, `dm test`) y cross-compilation."],
              ["**Bibliotecas C opcionales**", "`libm` (estándar), `libssl`/`libcrypto` (OpenSSL), `libsqlite3`", "Auto-enlazadas **solo** si tu programa importa módulos como `std.net.tls` o `std.data.sqlite`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilación en release, validación y añadido al PATH",
            code: "# 1. Compilar el binario optimizado `dm` y el runtime en Rust puro\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# 2. (Recomendado) Ejecutar toda la suite del workspace\n#    Incluye unitarios, LSP, 63 módulos std/, 319+ teoremas nativos y E2E\ncargo test --workspace\n\n# 3. Comprobar la versión y subcomandos disponibles\n./target/release/dm --version\n./target/release/dm --help\n\n# 4. Instalar en ~/.local/bin (o crear enlace simbólico para desarrollo)\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\n\n# 5. Verificar que `dm` responde desde cualquier directorio\nwhich dm && dm --version"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Detección automática de `std/` y `libdemantoid_rt.a`",
            text: "No necesitas variables de entorno para ejecutar `dm`: el compilador busca automáticamente `std/` y el runtime en Rust puro `libdemantoid_rt.a` (`crates/demantoid-rt`) ascendiendo desde el directorio de trabajo actual y, si no los encuentra ahí, ascendiendo desde la ruta del propio ejecutable `dm` (resuelto incluso tras un enlace simbólico)."
          }
        ]
      },
      {
        id: "anatomia-proyecto-modulos",
        title: "Anatomía de un Proyecto, Módulos, `import`, Alias `as` y Visibilidad `pub`",
        blocks: [
          {
            type: "p",
            text: "El comando `dm init <dir>` genera una estructura lista para compilar, probar y verificar formalmente desde el primer minuto:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Crear un proyecto con `dm init`",
            code: "$ dm init hola_demantoid\nCREATED hola_demantoid/demantoid.toml\nCREATED hola_demantoid/src/main.dm\nCREATED hola_demantoid/tests/main_test.dm\nCREATED hola_demantoid/specs/.keep\nInitialized Demantoid project `hola_demantoid` in hola_demantoid"
          },
          {
            type: "table",
            caption: "Estructura estándar de un proyecto Demantoid",
            headers: ["Ruta", "Responsabilidad"],
            rows: [
              ["`demantoid.toml`", "Manifiesto del paquete (`[package]` con `name`, `version`, `edition = \"2026\"`) y política de verificación (`[verify]` con `verify_gate = true` y `specs_lock = \"specs/specs.lock\"`)."],
              ["`src/main.dm`", "Punto de entrada ejecutable (`def main` o `def main -> Int64`) y módulos propios del proyecto."],
              ["`tests/*_test.dm`", "Suites de pruebas descubiertas automáticamente por `dm test` usando aserciones de `std.test`."],
              ["`specs/`", "Directorio destinado a `specs.lock` (huella SHA-256 de contratos) y certificados VIR opcionales (`--emit-cert`)."]
            ]
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml generado por `dm init`",
            code: "[package]\nname = \"hola_demantoid\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\""
          },
          {
            type: "h3",
            text: "Sistema de módulos, directivas, `import ... as` y visibilidad `pub`"
          },
          {
            type: "p",
            text: "Cada archivo `.dm` constituye una unidad de compilación organizada en tres zonas claras en su cabecera:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Encabezado opcional `module NombreModulo`:** identifica el módulo en PascalCase (por ejemplo `module Facturacion`). También puedes agrupar código internamente con bloques `module Interno ... end`.",
              "**Directivas de archivo:** `no_alloc` (prohíbe heap en todo el módulo), `import <ruta> [as <alias>]` (carga módulos de `std.*` o archivos locales relativos al archivo actual) y `using <ModuloExt>` (activa extensiones léxicas `extend`).",
              "**Declaraciones con visibilidad explícita:** por defecto, toda función, `struct`, `enum`, `trait`, `type` y `const` es **privada al módulo**. Añade `pub` delante (`pub def`, `pub struct`, `pub enum`, `pub const`, `pub type`, `pub trait`) para exponerla a importadores externos."
            ]
          },
          {
            type: "p",
            text: "Al importar un módulo como `import std.data.json`, su alias por defecto es el último segmento de la ruta (`json`), permitiéndote invocar sus funciones públicas con **llamadas cualificadas** (`json.parse(...)`). Si dos módulos comparten el mismo último segmento o prefieres un prefijo más corto, renómbralo con `as` (`import std.data.json as js` → `js.parse(...)`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "src/main.dm — Módulos, `import`, alias `as`, `pub` y verificación",
            code: "module HolaDemantoid\nimport std.os.time\nimport std.data.json as js\n\n# Constante privada al módulo (sin `pub`)\nconst LIMITE_DIARIO: Int64 = 1_000_000\n\n# Función pública y verificada formalmente\npub verified total def suma_segura(a: Int64, b: Int64) -> res: Int64\n  requires 0 <= a <= LIMITE_DIARIO\n  requires 0 <= b <= LIMITE_DIARIO\n  ensures  res == a + b && res >= a\n\n  a + b\nend\n\n# Helper privado con parámetro por defecto\ndef saludar(nombre: StrView, veces: Int64 = 1)\n  veces.times do |i|\n    puts \"[#{i + 1}] ¡Hola, #{nombre}!\"\n  end\nend\n\ndef main -> Int64\n  saludar(\"Demantoid\", veces: 2)\n  total = suma_segura(1_500, 2_700)\n\n  # Uso de extensión `extend Int64` importada de `std.os.time`\n  pausa = 250.ms\n\n  # Llamada cualificada usando el alias `js` de `std.data.json`\n  valido = js.valid?(\"{\\\"ok\\\":true}\")\n  puts \"total=#{total} pausa=#{pausa.humanize} json_ok=#{valido}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Prefiere siempre llamadas cualificadas (`json.parse`, `math.gcd`, `iter.range_iter`)",
            text: "Las llamadas cualificadas hacen explícito el módulo de procedencia de cada función, evitan colisiones entre `std.*` y permiten que el compilador y el servidor `dm lsp` resuelvan símbolos con total precisión."
          }
        ]
      },
      {
        id: "referencia-cli-dm",
        title: "Referencia Exhaustiva de los 11 Comandos de `dm`",
        blocks: [
          {
            type: "p",
            text: "Todo el ciclo de desarrollo —scaffolding, análisis sintáctico, chequeo de tipos/MVS, verificación formal, compilación cruzada, ejecución, benchmarking, auditoría TCB, pruebas, formateo y LSP— vive en un único binario `dm`:"
          },
          {
            type: "table",
            caption: "Los 11 comandos de `dm` y sus flags clave (fuente: `crates/demantoid-cli/src/main.rs`)",
            headers: ["Comando", "Flags y opciones principales", "Nivel por defecto / Propósito"],
            rows: [
              ["`dm init <dir>`", "*(sin flags; recibe exactamente un directorio)*", "Genera `demantoid.toml`, `src/main.dm`, `tests/main_test.dm` y `specs/.keep`."],
              ["`dm parse <f.dm>...`", "Acepta múltiples archivos `.dm`", "Tokeniza y parsea imprimiendo resumen AST y conteo de funciones `verified`/`total`/`trusted` y contratos."],
              ["`dm check <f.dm>...`", "Acepta múltiples archivos `.dm`", "Resuelve `import`s y verifica tipos, MVS, vistas de 2ª clase, traits, `match` exhaustivo y `no_alloc`."],
              ["`dm verify <f.dm>`", "`--emit-cert <dir>`, `--lock-specs <f>`, `--check-lock <f>`", "Demuestra contratos con el verificador nativo en Rust puro y valida `specs.lock` antes de correr el solver."],
              ["`dm build <f.dm>`", "`-o <out>`, `--target x86_64|x86|arm64|arm32|riscv64|wasm32`, `-O0..-O3|-Os|-Oz|-Ofast`, `--opt-level <lvl>`, `--verified`, `--cpu <cpu>`, `--features <+f1,+f2>`, `--lto none|thin|full`, `--fast-math`, `--auto-parallel`/`--no-auto-parallel`, `--par-threshold <n>`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`, `--emit-llvm <f.ll>`, `--emit-llvm-unopt <f.ll>`, `--emit-bc <f.bc>`, `--emit-asm <f.s>`, `-l <lib>`, `-L <dir>`, `--c-src <f.c>`", "Por defecto **`-O2`**. Compila a binario nativo (o `.o`/`.s`/`.ll`/`.bc`) vía LLVM 23."],
              ["`dm run <f.dm>`", "Mismos flags de optimización, emisión y enlace C que `dm build`, más `--verified` y `-- <args>...`", "Por defecto **`-O1`**. Compila a un binario temporal, ejecuta pasando `<args>...` y limpia al terminar."],
              ["`dm bench <f.dm>`", "`--name <bench>` / `--filter <bench>` / `--bench=<name>`, `--levels <O0,O1,O2,O3,Ofast>`, `--runs <k>`, `--cpu <cpu>`, `--features <+f1,...>`, `--verified`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`, `-l`/`-L`/`--c-src`, `-- <args>...`", "Activa `#[cfg(bench)]` (y opcionalmente `#[cfg(bench = \"nombre\")]`), compila todos los niveles en paralelo y cronometra su ejecución secuencial promediada en `k` corridas."],
              ["`dm audit <f.dm>`", "`--json`", "Lista toda la TCB (`trusted`, `extern_spec`, bibliotecas enlazadas) y el hash SHA-256 de especificaciones."],
              ["`dm test [ruta]`", "Flags de optimización (`-O0..-O3|-Os|-Oz|-Ofast`, `--opt-level`, `--cpu`, `--features`, `--lto`, `--fast-math`, `--auto-parallel`/`--no-auto-parallel`, `--par-threshold`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`)", "Por defecto **`-O1`**. Descubre recursivamente `*_test.dm` y los ejecuta nativamente."],
              ["`dm fmt <f.dm>...`", "`--check`", "Formateador canónico de 2 espacios estilo Ruby. Con `--check` falla con código distinto de 0 si hay diferencias."],
              ["`dm lsp`", "*(servidor stdio JSON-RPC 2.0)*", "Provee diagnósticos en vivo, hover con contratos, completado y go-to-definition a editores."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Salidas reales de `dm parse`, `dm check`, `dm verify` y flujo diario",
            code: "# 1. Inspeccionar AST y conteo de contratos\n$ dm parse src/main.dm\nOK  src/main.dm\n    module=HolaDemantoid | structs=0 view_structs=0 enums=0 traits=0 impls=0 | fns=3 (verified=1 total=1 trusted=0) contracts=3\n\n# 2. Verificar tipos, imports, MVS y vistas\n$ dm check src/main.dm\nOK  src/main.dm (module=HolaDemantoid, imports=6, structs=23, traits=10, fns=86)\n\n# 3. Demostrar matemáticamente los contratos y fijar specs.lock\n$ dm verify src/main.dm --lock-specs specs/specs.lock\nLOCKED specs.lock -> specs/specs.lock (sha256:...)\nVERIFIED src/main.dm (module=HolaDemantoid, theorems=1/1, verifier=PASS, tcb_entries=0)\n\n# 4. Flujo diario recomendado antes de commit / release\ndm fmt --check src/main.dm\ndm check src/main.dm\ndm verify src/main.dm --check-lock specs/specs.lock\ndm audit src/main.dm --json\ndm test\ndm build --verified -O3 --opt-report src/main.dm -o bin/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Regla de hierro de `--verified` y eliminación automática de contratos en runtime",
            text: "Cuando ejecutas `dm build --verified` o `dm run --verified`, el compilador **rechaza emitir el binario** si cualquier teorema falla (`BUILD ABORTED`). Además, en niveles `-O2`, `-O3`, `-Ofast`, `-Os` y `-Oz`, pasar `--verified` desactiva automáticamente los chequeos redundantes en runtime y activa la inyección completa de `@llvm.assume` y `range(...)`, a menos que pidas mantenerlos explícitamente con `--runtime-contracts`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué comando impide generar un binario nativo si falla cualquier prueba matemática del módulo?",
        options: [
          "`dm parse --strict src/main.dm`",
          "`dm build --verified src/main.dm -o app`",
          "`dm fmt --check src/main.dm`",
          "`dm audit --json src/main.dm`"
        ],
        answerIndex: 1,
        explanation:
          "`dm build --verified` (y `dm run --verified`) ejecuta primero `demantoid-verify` y aborta la compilación si alguna obligación contractual no se demuestra."
      },
      {
        question: "¿Qué dependencias externas requiere `dm verify` para probar contratos formales?",
        options: [
          "Z3 y CVC5 instalados en el sistema",
          "Un contenedor Docker con Coq o Lean",
          "Ninguna: el verificador formal está implementado en Rust puro con 0 dependencias externas",
          "Conexión a un servicio remoto de demostración"
        ],
        answerIndex: 2,
        explanation:
          "`demantoid-verify` es un verificador formal nativo en Rust puro sin dependencias externas: combina LIA exacto con cortes GMI, bitwise, arrays ROW, ADTs y generación de contraejemplos."
      },
      {
        question: "En un módulo de Demantoid, ¿qué visibilidad tiene `def helper(x: Int64) -> Int64` y cómo puedes importar `std.data.json` bajo un alias corto?",
        options: [
          "Es pública por defecto; los alias usan `from std.data.json import js`",
          "Es privada al módulo salvo que lleven `pub`; los alias usan `import std.data.json as js`",
          "Es privada solo dentro de `no_alloc`; los alias no existen",
          "Requiere escribir `export helper` al final del archivo"
        ],
        answerIndex: 1,
        explanation:
          "En Demantoid todas las declaraciones son privadas por defecto y requieren `pub` para exportarse. Los imports soportan renombrado con `as`, p. ej. `import std.data.json as js`."
      },
      {
        question: "¿Qué niveles de optimización por defecto usan `dm build` y `dm run` respectivamente?",
        options: [
          "`-O0` ambos",
          "`dm build` usa `-O3` y `dm run` usa `-O0`",
          "`dm build` usa `-O2` y `dm run` usa `-O1`",
          "Ambos requieren especificar `-O` obligatoriamente"
        ],
        answerIndex: 2,
        explanation:
          "`dm build` compila con `-O2` por defecto para producir binarios optimizados, mientras que `dm run` (y `dm test`) usan `-O1` por defecto para priorizar ciclos rápidos de compilación y ejecución."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2: SINTAXIS COMPLETA, OPERADORES, RANGOS, CONTROL DE FLUJO Y BLOQUES
  // ===========================================================================
  {
    slug: "sintaxis-ergonomia",
    part: "fundamentos",
    number: 2,
    title: "Sintaxis Completa, Operadores, Rangos, Control de Flujo y Bloques",
    shortTitle: "Sintaxis y Bloques",
    level: "Básico",
    readMinutes: 18,
    cardSummary:
      "Variables, literales, precedencia de operadores, rangos estilo Ruby, control de flujo y bloques zero-GC inline.",
    summary:
      "Referencia completa de variables, `const`, todos los literales (decimales, hex, binario, octal, científica, raw strings, interpolación, caracteres, símbolos, tuplas, arrays y mapas), tabla completa de precedencia de operadores, rangos estilo Ruby (`..`/`..=`/`...`), control de flujo, azúcar Ruby+TS y bloques zero-GC inline.",
    badges: ["Ruby + TS", "Operadores", "Rangos", "Bloques"],
    sections: [
      {
        id: "variables-constantes-literales",
        title: "Variables, Mutabilidad, Constantes `const` y Todos los Literales",
        blocks: [
          {
            type: "p",
            text: "Las variables locales se declaran directamente por asignación (`x = 10`, con inferencia de tipos) o con anotación explícita (`x: UInt32 = 10_u32`). Las variables locales pueden reasignarse libremente dentro de su ámbito, mientras que los parámetros de función son **préstamos inmutables por defecto** salvo que se anoten con `mut`. Las constantes de compilación usan `const NOMBRE: Tipo = expr` (y pueden referenciarse en tamaños de `FixedArray[T, N]` y en contratos formales)."
          },
          {
            type: "table",
            caption: "Catálogo completo de literales del lenguaje (`crates/demantoid-lexer/src/lib.rs`)",
            headers: ["Categoría", "Ejemplos válidos", "Tipo por defecto / Reglas léxicas"],
            rows: [
              ["**Enteros decimales**", "`0`, `42`, `10_000`, `1_000_000_i64`", "Infiere `Int64`. Se permiten guiones bajos `_` como separadores de legibilidad."],
              ["**Enteros hexadecimales**", "`0xFF_u8`, `0xDEAD_BEEF_u32`, `0X1A2B`", "Prefijo `0x` / `0X`. Requiere al menos un dígito hexadecimal tras el prefijo."],
              ["**Enteros binarios**", "`0b1010_1100_u8`, `0B1111_0000_u64`", "Prefijo `0b` / `0B`. Solo dígitos `0` y `1` (otros dígitos producen error léxico)."],
              ["**Enteros octales**", "`0o755_u32`, `0o644`, `0O12`", "Prefijo `0o` / `0O`. Solo dígitos `0..7` (dígitos `8`/`9` producen error léxico)."],
              ["**Sufijos numéricos**", "`_i8`, `_i16`, `_i32`, `_i64`, `_i128`, `_u8`, `_u16`, `_u32`, `_u64`, `_u128`, `_f16`, `_bf16`, `_f32`, `_f64`", "Fijan el ancho y signo exacto del literal (incluidos enteros de 128 bits y media precisión `Float16`/`BFloat16`) sin ambigüedad."],
              ["**Flotantes y notación científica**", "`3.14`, `1.5_f16`, `2.0_bf16`, `1.0_f32`, `1e10`, `1.5e-3_f64`, `2E+4_f64`", "Infiere `Float64`. Soporta `half` (`_f16`), `bfloat` (`_bf16`), `float` (`_f32`) y `double` (`_f64`)."],
              ["**Caracteres (`Char`)**", "`'a'`, `'é'`, `'\\n'`, `'\\r'`, `'\\t'`, `'\\0'`, `'\\\\'`, `'\\''`, `'\\\"'`, `'\\x41'`", "Escalar Unicode de 4 bytes. `\\xNN` exige exactamente dos dígitos hexadecimales; `''` es error."],
              ["**Strings interpolados**", "`\"Hola, #{nombre}! total=#{a + b}\"`", "Interpolación `#{expr}` arbitraria (incluso anidada). Escapes: `\\n`, `\\r`, `\\t`, `\\0`, `\\\\`, `\\\"`, `\\#`, `\\xNN`."],
              ["**Raw strings**", "`r\"^\\d{4}-\\d{2}-\\d{2}$\"`, `r#\"dijo \"#{no_interp}\"\"#`, `r##\"contiene \"#\"##`", "Sin escapes ni interpolación. Añade `#` exteriores para contener `\"` o `\"#` dentro sin escapar."],
              ["**Booleanos y ausencia**", "`true`, `false`, `nil`", "`Bool` y literal de `None` para cualquier `Option[T]` / `T?`."],
              ["**Símbolos léxicos**", "`:ok`, `:info`, `:clear!`, `&:size`", "Usados en `delegate :info, :warn to: @logger` y *symbol-to-proc* `&:metodo`."],
              ["**Compuestos**", "Tupla `(1, \"ok\", true)`, Array `[1, 2, 3]`, Mapa `{ \"k\" => 1 }`", "Los literales de mapa usan `=>`; las tuplas se desestructuran con `a, b = expr` o `(a, b) = expr`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "literales_completos.dm",
            code: "module LiteralesCompletos\n\nconst MAX_CONEXIONES: Int64 = 4_096\nconst MASCARA_BAJA: UInt8   = 0x0F_u8\n\ndef demo_literales\n  # Enteros en las 4 bases con sufijos explícitos\n  usuarios: Int64  = 10_000\n  mascara: UInt8   = 0xFF_u8\n  flags: UInt64    = 0b1010_1100_0001_u64\n  permisos: UInt32 = 0o755_u32\n\n  # Flotantes y notación científica\n  pi: Float64      = 3.1415926535_f64\n  epsilon: Float64 = 1.5e-6_f64\n  escala: Float32  = 2.5_f32\n\n  # Caracteres y escapes\n  letra: Char   = 'A'\n  hex_a: Char   = '\\x41'       # Equivalente a 'A'\n  salto: Char   = '\\n'\n\n  # Strings interpolados y raw strings\n  nombre  = \"Ada\"\n  resumen = \"Usuario=#{nombre}, total=#{usuarios + 1}, literal=\\#{no_eval}\"\n  regex   = r\"^\\d{4}-\\d{2}-\\d{2}$\"\n  cita    = r#\"Ella dijo: \"#{tampoco_se_interpola}\"\"#\n\n  # Tuplas, arrays y mapas\n  punto: (Int64, Int64, StrView) = (10, 20, \"origen\")\n  x, y, etiqueta = punto\n  numeros = [1, 2, 3, 5, 8]\n  codigos = { \"ok\" => 200, \"creado\" => 201, \"no_encontrado\" => 404 }\n\n  puts \"#{resumen} | #{regex} | #{cita} | #{etiqueta}=(#{x},#{y})\"\n  puts \"mask=#{mascara & MASCARA_BAJA} flags=#{flags} perm=#{permisos} eps=#{epsilon} pi=#{pi} f32=#{escala} ch=#{letra}/#{hex_a}#{salto}n=#{numeros.size} ok=#{codigos.size}\"\nend"
          }
        ]
      },
      {
        id: "operadores-precedencia",
        title: "Tabla Completa de Precedencia y Asociatividad de Operadores",
        blocks: [
          {
            type: "p",
            text: "El parser de expresiones de Demantoid utiliza un analizador **Pratt** (`crates/demantoid-parser/src/lib.rs`) con precedencia clara y sin ambigüedades. La siguiente tabla enumera **todos los operadores del lenguaje** ordenados de **mayor a menor precedencia** (Nivel 1 se evalúa primero; Nivel 18 es el más externo):"
          },
          {
            type: "table",
            caption: "Precedencia y asociatividad exacta de todos los operadores de Demantoid",
            headers: ["Nivel", "Operadores / Formas", "Asociatividad", "Notas y semántica"],
            rows: [
              ["**1 (Mayor)**", "`.campo`, `.m()`, `?.`, `&.m`, `[i]`, `(args)`, `::Item`, `with { ... }`, `do |x| ... end`, `{ ... }`", "Izquierda", "Acceso, navegación segura sobre `Option`, llamadas, slicing, actualización funcional y bloques inline."],
              ["**2**", "`!`, `-` (unario), `try`, `take`, `mut`, rangos prefijo `..b` / `..=b` / `...b`", "Derecha (prefijo)", "`try` propaga `Err(e)` con RAII/`defer`; `take` transfiere propiedad; **NO existe `~`**."],
              ["**3**", "`*`, `/`, `%`", "Izquierda", "Multiplicación, división y resto (en `verified`, `/` y `%` generan obligación `DivSafe`)."],
              ["**4**", "`+`, `-`", "Izquierda", "Suma y resta aritmética."],
              ["**5**", "`<<`, `>>`", "Izquierda", "Desplazamiento de bits; `<<` también añade texto in-place a `mut String` (`s << \"txt\"`)."],
              ["**6**", "`&`", "Izquierda", "AND bit a bit (verificado nativamente en todos los anchos enteros)."],
              ["**7**", "`^`", "Izquierda", "XOR bit a bit (también es la forma canónica de invertir bits con máscara)."],
              ["**8**", "`|`", "Izquierda", "OR bit a bit."],
              ["**9**", "`..`, `..=`, `...` (y abierto postfijo `a..`)", "No asociativo", "Rangos inclusivos (`..`, `..=`) y exclusivos (`...`). Mayor precedencia que `in` y `==`."],
              ["**10**", "`==`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`, `!in`", "Encadenable / Izquierda", "Comparaciones encadenadas: `0 <= x <= 8` se desazucara en `(0 <= x) && (x <= 8)`. `x not in s` y `x !in s` equivalen a `!(x in s)`."],
              ["**11**", "`&&`", "Izquierda", "AND lógico con cortocircuito (y propagación de *narrowing* sobre `Option` hacia la derecha)."],
              ["**12**", "`||`", "Izquierda", "OR lógico con cortocircuito."],
              ["**13**", "`??`", "Derecha", "Coalescencia perezosa sobre `Option[T]` (`a ?? b ?? defecto` evalúa la derecha solo si es `None`)."],
              ["**14**", "`cond ? entonces : sino`", "Derecha", "Operador ternario (se compila como expresión `if ... else ... end`)."],
              ["**15**", "`|>`", "Izquierda", "Pipeline: `x |> f(1) |> g` se desazucara en `g(f(x, 1))`. Admite salto de línea antes de `|>`."],
              ["**16**", "`==>`", "Derecha", "Implicación lógica (`P ==> Q`, equivalente a `!P || Q`) para contratos `requires`/`ensures`/`invariant`."],
              ["**17**", "`or return`, `or next`, `or break`, `or do ... end`, `or expr`", "Izquierda", "Fallback de control sobre `Option[T]` y `Result[T, E]`."],
              ["**18 (Menor)**", "`=`, `+=`, `-=`, `*=`, `/=`, `??=`", "Derecha", "Asignación simple, compuesta y asignación perezosa por coalescencia (`cache ??= calc()`)."]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "No existe el operador unario `~` — usa máscaras XOR explícitas por ancho",
            text: "Demantoid **no tiene** operador unario `~` para NOT bit a bit (evita bugs silenciosos de promoción entera al invertir constantes). Invierte bits siempre con XOR (`^`) y una máscara explícita del ancho del tipo: **`UInt8`:** `x ^ 0xFF_u8` · **`UInt16`:** `x ^ 0xFFFF_u16` · **`UInt32`:** `x ^ 0xFFFFFFFF_u32` · **`UInt64`:** `x ^ 0xFFFFFFFFFFFFFFFF_u64`. Todos los operadores `&`, `|`, `^`, `<<` y `>>` son soportados y demostrados nativamente por `dm verify`."
          },
          {
            type: "code",
            lang: "dm",
            title: "operadores_en_accion.dm",
            code: "module OperadoresEnAccion\n\ndef doble(x: Int64) -> Int64 = x * 2\ndef sumar(x: Int64, k: Int64) -> Int64 = x + k\n\n# Aritmética bitwise + implicación `==>` demostradas nativamente por `dm verify`\nverified total def invertir_y_enmascarar(x: UInt32, bits: UInt32) -> res: UInt32\n  requires 0_u32 <= x <= 255_u32\n  ensures  res <= 255_u32\n  ensures  (bits == 0_u32 ==> res == (x ^ 0xFF_u32))\n\n  # Inversión de bits sin `~`: XOR con máscara explícita del ancho\n  invertido: UInt32 = (x ^ 0xFF_u32) & 0xFF_u32\n  (invertido | (bits & 0xFF_u32)) & 0xFF_u32\nend\n\ndef demo_operadores(mut cache: Int64?, puerto: Int64)\n  # Comparaciones encadenadas y pertenencia (`in`, `not in`, `!in`)\n  puerto_valido = 1024 <= puerto <= 65_535\n  no_reservado  = puerto not in (3306, 5432, 6379) && puerto !in (8080, 8443)\n  en_texto      = \"llvm\" in \"demantoid-llvm-23\"\n\n  # Coalescencia `??` y asignación perezosa `??=`\n  cache ??= 40\n  base = cache ?? 0\n\n  # Pipeline multilínea `|>` (inserta la izquierda como 1er argumento)\n  resultado = base\n    |> doble\n    |> sumar(2)    # sumar(doble(40), 2) => 82\n\n  puts \"valido=#{puerto_valido} libre=#{no_reservado} txt=#{en_texto} res=#{resultado}\"\nend"
          }
        ]
      },
      {
        id: "rangos-estilo-ruby",
        title: "Guía Exhaustiva de Rangos Estilo Ruby (`..`, `..=`, `...`)",
        blocks: [
          {
            type: "p",
            text: "Demantoid adopta de forma **100% consistente** la semántica de rangos de Ruby en todo el lenguaje: bucles `for ... in`, operador de pertenencia `in`, brazos `when` de `case`/`match`, slicing de strings/arrays y cuantificadores formales `forall`."
          },
          {
            type: "table",
            caption: "Todas las formas de rango en Demantoid",
            headers: ["Sintaxis", "Intervalo matemático", "Semántica", "Ejemplos de uso"],
            rows: [
              ["`a..b`", "`[a, b]`", "**Inclusivo** (incluye ambos extremos `a` y `b`)", "`for i in 1..10`, `x in 0..100`, `when 3..5`"],
              ["`a..=b`", "`[a, b]`", "**Inclusivo explícito** (sinónimo más explícito de `a..b`)", "`when 6..=8`, `x in 1..=12`, `s[0..=3]`"],
              ["`a...b`", "`[a, b)`", "**Exclusivo / semiabierto** (incluye `a`, **excluye `b`**)", "`for i in 0...arr.size`, `when 9...12`, `forall k in 0...i:`"],
              ["`a..`", "`[a, ∞)`", "**Abierto por la derecha** (desde `a` hasta el final)", "Slicing `texto[4..]` o sub-rango final de una colección"],
              ["`..b` / `..=b`", "`(-∞, b]`", "**Abierto por la izquierda, inclusivo en `b`**", "Slicing desde el inicio incluyendo índice `b`: `arr[..2]`"],
              ["`...b`", "`(-∞, b)`", "**Abierto por la izquierda, exclusivo en `b`**", "Slicing de los primeros `b` elementos: `arr[...4]`"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "rangos_usos.dm — `for`, `in`, `match`, slicing y `forall`",
            code: "module RangosUsos\n\ndef clasificar_nota(n: Int64) -> StrView\n  case n\n  when 0...50  then \"reprobado\"   # 0..49\n  when 50..69  then \"suficiente\"  # 50..69\n  when 70..=89 then \"notable\"     # 70..89\n  when 90..100 then \"sobresaliente\"\n  when _       then \"fuera de rango\"\n  end\nend\n\ndef demo_rangos\n  # 1. `for` inclusivo vs exclusivo\n  suma_inc = 0\n  for i in 1..5      # 1, 2, 3, 4, 5\n    suma_inc += i\n  end\n\n  datos = [10, 20, 30, 40]\n  suma_exc = 0\n  for idx in 0...datos.size   # 0, 1, 2, 3 (jamás toca datos[4])\n    suma_exc += datos[idx]\n  end\n\n  # 2. Pertenencia y slicing abierto/cerrado\n  dentro = 75 in 0..100\n  palabra = \"Demantoid\"\n  prefijo = palabra[...3]     # primeros 3 bytes\n  sufijo  = palabra[3..]      # desde índice 3 hasta el final\n\n  puts \"inc=#{suma_inc} exc=#{suma_exc} dentro=#{dentro} #{prefijo}|#{sufijo} #{clasificar_nota(95)}\"\nend\n\n# 3. En verificación formal: `0...i` (exclusivo) es el patrón correcto para prefijos ya escaneados\nverified total def todos_activos?(arr: FixedArray[Bool, 4]) -> Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0...i: arr[k]\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend"
          },
          {
            type: "p",
            text: "**¿Por qué un solo punto de menos (`0..i` en lugar de `0...i`) rompe un invariante?** Al entrar al bucle con `i = 0`, el rango exclusivo `0...0` está vacío (verdadero por vacuidad: aún no se ha inspeccionado ningún elemento). En cambio, el rango inclusivo `0..0` contiene el índice `0` y exige que `arr[0]` ya sea `true` antes siquiera de leerlo:"
          },
          {
            type: "compare",
            leftTitle: "off_by_one_forall.dm (bug: `0..i` inclusivo)",
            leftLang: "dm",
            leftCode: "verified total def scan_all(arr: FixedArray[Bool, 4]) -> Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    # BUG: `0..i` incluye `i` -> con i=0 exige `arr[0]`!\n    invariant forall k in 0..i: arr[k]\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend",
            rightTitle: "Salida real de `dm verify`",
            rightLang: "text",
            rightCode: "$ dm verify off_by_one_forall.dm\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `scan_all`, obligation `scan_all_loop_inv_init_1`\n  [loop invariant initiation]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (forall __q_k_5 in 0..(0 + 1): select(arr, __q_k_5))\n  --> off_by_one_forall.dm:6:5\n   |\n  6|     invariant forall k in 0..i: arr[k]\n   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nerror: formal verification failed ... [loop invariant preservation]\n  counterexample: __while_i_6 = 0\n# Solución: cambiar `0..i` por `0...i` (semiabierto [0, i))."
          }
        ]
      },
      {
        id: "funciones-control-flujo",
        title: "Funciones, Control de Flujo y Azúcar Sintáctico Ruby + TypeScript",
        blocks: [
          {
            type: "p",
            text: "Demantoid combina firmas claras con retorno implícito de la última expresión, sufijos semánticos `?`/`!`, valores por defecto, argumentos nombrados, *field punning* y patrones ricos en `case`/`match`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Funciones (`def ... end` y forma corta `=`):** `def par?(n: Int64) -> Bool = (n % 2) == 0`. El sufijo `?` identifica predicados booleanos (y **nunca** propaga errores; para `Result` existe `try`); el sufijo `!` señala mutación *in-place* o efectos con estado.",
              "**Valores por defecto, argumentos nombrados y *punning*:** `def connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3)` puede llamarse como `connect(\"localhost\")`, `connect(\"api\", retries: 5)` o `connect(host: \"db\", port: 5432)`. En constructores, `User.new(id:, name:)` es equivalente a `User.new(id: id, name: name)`.",
              "**Condicionales y guardas postfijas:** `if` / `elsif` / `else` / `end`, `unless`, ternario `a < b ? a : b`, y guardas postfijas legibles en cualquier sentencia de control (`return \"inválido\" unless 1 <= m <= 12`, `next if x == 0`, `break if total > 100`).",
              "**`case` y `match` con patrones compuestos:** ambas palabras clave aceptan multi-patrones (`when 12, 1, 2`), rangos (`when 3..5`, `when 9...12`), literales negativos (`when -1`), tuplas (`when (0, y)`), constructores de enum/Option/Result y comodín `when _`.",
              "**Bucles `while` y `for ... in`:** `for` itera sobre rangos, `Array`, `FixedArray`, `StrView`/`Bytes` (bytes `UInt8`), `Map` (`for (k, v) in mapa`) y cualquier tipo que implemente `Iterator[T]` o `Enumerable[T]`.",
              "**Azúcar ergonómico sobre datos:** swap paralelo sin variable temporal (`a, b = b, a`), actualización funcional inmutable (`prod = cfg with { port: 443, tls: true }`), destructuring de campos (`{ host, port } = prod` o renombrado `{ host: h, port: p } = prod`) y spread de arrays (`[...izq, 3, ...der]`)."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "funciones_control_y_sugar.dm",
            code: "module FuncionesControlSugar\n\nstruct ServerCfg\n  host: String\n  port: Int64\n  tls: Bool\nend\n\n# Forma corta con `=` y sufijo predicado `?`\ndef par?(n: Int64) -> Bool = (n % 2) == 0\n\n# Parámetros con valores por defecto\ndef connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3) -> String\n  \"#{host}:#{port} (retries=#{retries})\"\nend\n\n# Mutación explícita `!` con `mut`\ndef clamp_in_place!(mut val: Int64, lo: Int64, hi: Int64)\n  val = val < lo ? lo : (val > hi ? hi : val)\nend\n\n# `case` / `match` con multi-patrones, rangos, negativos y tuplas\ndef describir_coordenada(coord: (Int64, Int64)) -> String\n  match coord\n  when (0, 0)  then \"origen\"\n  when (0, _)  then \"eje Y\"\n  when (-1, _) then \"borde izquierdo\"\n  when (x, y)  then \"punto (#{x}, #{y})\"\n  end\nend\n\ndef clasificar_mes(m: Int64) -> StrView\n  return \"inválido\" unless 1 <= m <= 12\n  case m\n  when 12, 1, 2 then \"invierno\"\n  when 3..5     then \"primavera\"\n  when 6..=8    then \"verano\"\n  when 9...12   then \"otoño\"\n  when _        then \"inválido\"\n  end\nend\n\ndef demo_completo\n  # Llamadas posicionales y nombradas\n  c1 = connect(\"localhost\")\n  c2 = connect(\"api.local\", retries: 5)\n  c3 = connect(host: \"db.local\", port: 5432)\n\n  # Swap paralelo sin variable temporal\n  a, b = 10, 20\n  a, b = b, a\n  clamp_in_place!(mut a, 0, 15)    # a pasa a 15\n\n  # Field punning, `with` y destructuring de campos\n  host = \"0.0.0.0\"\n  port = 8080\n  cfg  = ServerCfg.new(host:, port:, tls: false)\n  prod = cfg with { port: 443, tls: true }\n  { host: h, port: p } = prod\n\n  # Spread de arrays y literales de mapa\n  izq = [1, 2]\n  der = [4, 5]\n  todos = [...izq, 3, ...der]\n  precios = { \"café\" => 3, \"té\" => 2 }\n  precios[\"agua\"] = 1\n\n  # `for` con guardas `next` / `break`\n  acum = 0\n  for n in todos\n    next if !par?(n)\n    break if acum > 10\n    acum += n\n  end\n\n  puts \"#{c1} | #{c2} | #{c3} | #{h}:#{p} a=#{a} b=#{b} acum=#{acum} #{clasificar_mes(4)} #{describir_coordenada((0, 0))}\"\nend"
          }
        ]
      },
      {
        id: "bloques-zero-gc",
        title: "Bloques Zero-GC Inline: `do |x|`, `{ |x| ... }`, `it`, `&:metodo` y `yield`",
        blocks: [
          {
            type: "p",
            text: "A diferencia de los *closures* en lenguajes con GC (que alocan su entorno en el heap), los bloques de Demantoid se **expanden inline en compilación**: no generan ninguna asignación dinámica, pueden leer y mutar variables locales del entorno directamente y soportan flujo de control real (`return`, `break`, `next`, `try`) respetando los destructores RAII y `defer`."
          },
          {
            type: "table",
            caption: "Las cuatro formas de invocar bloques y cómo escribir iteradores con `yield`",
            headers: ["Forma", "Ejemplo", "Cuándo usarla"],
            rows: [
              ["**Bloque multilínea `do |x| ... end`**", "`items.each do |x| ... end`", "Lógica de varias líneas, mutación de locales o `return`/`break`/`next`."],
              ["**Bloque en llaves `{ |x| ... }`**", "`nums.select { |x| x % 2 == 0 }`", "Expresiones concisas de una sola línea."],
              ["**Parámetro implícito `it`**", "`nums.map { it * 2 }` / `rows.map { [...it, 0] }`", "Cuando el bloque recibe un solo elemento y no quieres repetir `|x|`."],
              ["**Symbol-to-proc `&:metodo`**", "`palabras.map(&:size)` / `users.select(&:active?).each(&:clear!)`", "Delegar directamente a un método sin argumentos (incluso con `?` o `!`)."],
              ["**Definir iteradores con `yield`**", "`def each_step(n: Int64, step: Int64) ... yield i ... end`", "Construir tus propios bucles y tipos `Enumerable[T]` con costo cero."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "bloques_y_yield.dm",
            code: "module BloquesYield\n\n# Función de orden superior zero-GC: cada `yield` se expande inline en el llamador\ndef each_step(limit: Int64, step: Int64)\n  i = 0\n  while i < limit\n    yield i\n    i += step\n  end\nend\n\ndef buscar_primer_multiplo(limit: Int64, divisor: Int64) -> Int64?\n  each_step(limit, 3) do |n|\n    next if n == 0\n    # `return` dentro de un bloque retorna de `buscar_primer_multiplo` limpiamente!\n    return Some(n) if (n % divisor) == 0\n  end\n  None\nend\n\ndef demo_bloques\n  nums = [1, 2, 3, 4, 5, 6]\n\n  # 1. Llaves con parámetro explícito\n  pares = nums.select { |x| x % 2 == 0 }\n\n  # 2. Parámetro implícito `it`\n  dobles = pares.map { it * 2 }\n\n  # 3. Symbol-to-proc `&:metodo` (soporta métodos normales, `?` y `!`)\n  palabras = [\"ruby\", \"llvm\", \"demantoid\"]\n  largos   = palabras.map(&:size)\n\n  # 4. Mutación de variables locales desde un bloque `do ... end` (0 heap)\n  suma = 0\n  each_step(15, 3) do |k|\n    break if k > 9\n    suma += k\n  end\n\n  encontrado = buscar_primer_multiplo(30, 5) ?? -1\n  puts \"dobles=#{dobles.size} largos=#{largos.size} suma=#{suma} encontrado=#{encontrado}\"\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Regla rápida: bloque inline vs closure escapante",
            text: "Usa bloques `do |x| ... end` / `{ ... }` para iteración, transformación y *callbacks* inmediatos (0 heap, mutan locales, admiten `return`/`break`/`next`). Si necesitas pasar lógica a un hilo (`s.spawn { ... }` en `task_scope`, ver [Cap. 5](#guide/memoria-mvs-no-alloc)), el compilador verifica estáticamente la seguridad de las capturas."
          }
        ]
      },
      {
        id: "errores-comunes-sintaxis",
        title: "¿Qué Pasa Si Falla? Errores Reales de `dm parse` y `dm check`",
        blocks: [
          {
            type: "p",
            text: "Los diagnósticos del lexer, parser y type checker de Demantoid señalan la línea y columna exacta con mensajes accionables. Observa tres errores habituales (usar `~`, repetir un argumento nombrado y dejar un `match` incompleto) junto con la salida real del compilador:"
          },
          {
            type: "compare",
            leftTitle: "errores_sintaxis.dm (3 errores comunes)",
            leftLang: "dm",
            leftCode: "# Error 1: intentar usar `~` (no existe en Demantoid)\ndef invert(x: UInt32) -> UInt32\n  ~x\nend\n\n# Error 2: argumento nombrado duplicado\ndef connect(host: StrView, port: Int64 = 8080) -> Int64 = port\ndef mala_llamada -> Int64\n  connect(host: \"localhost\", host: \"127.0.0.1\")\nend\n\n# Error 3: `match` no exhaustivo sobre enum\nenum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend",
            rightTitle: "Salidas reales de `dm parse` y `dm check`",
            rightLang: "text",
            rightCode: "$ dm parse invert.dm\nerror: unexpected character `~`\n  --> invert.dm:2:3\n   |\n  2|   ~x\n   |   ^\n# Solución: `x ^ 0xFFFFFFFF_u32`\n\n$ dm check dup_arg.dm\nerror: duplicate argument `host` in call to `connect`\n  --> dup_arg.dm:5:30\n   |\n  5|   connect(host: \"localhost\", host: \"127.0.0.1\")\n   |                              ^^^^^^^^^^^^^^^^^\n\n$ dm check match_incompleto.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> match_incompleto.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuál es la diferencia entre `0..5`, `0..=5` y `0...5` en Demantoid?",
        options: [
          "Los tres son equivalentes; `...` es solo estilo visual",
          "`0..5` y `0..=5` incluyen el 5 (`[0, 5]`), mientras que `0...5` excluye el 5 (`[0, 5)`)",
          "`0..5` excluye el 5 y `0...5` incluye el 5",
          "`0...5` solo funciona en slicing de strings"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid sigue la semántica de rangos de Ruby en todo el lenguaje: `..` y `..=` son inclusivos (`[a, b]`) y `...` es semiabierto/exclusivo (`[a, b)`)."
      },
      {
        question: "¿Cómo se invierten todos los bits de una variable `mask: UInt32` en Demantoid?",
        options: [
          "`~mask`",
          "`!mask`",
          "`mask ^ 0xFFFFFFFF_u32`",
          "`not mask`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid no posee operador unario `~` (`error: unexpected character '~'`). La inversión bit a bit se expresa siempre con XOR y la máscara del ancho exacto: `mask ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "¿Qué produce `[...a, 99, ...b]` cuando `a = [1, 2]` y `b = [3, 4]`?",
        options: [
          "Un error de sintaxis",
          "Un array anidado `[[1, 2], 99, [3, 4]]`",
          "Un array plano `[1, 2, 99, 3, 4]`",
          "Una tupla de 3 elementos"
        ],
        answerIndex: 2,
        explanation:
          "El operador *spread* `...` expande los elementos de cada array directamente dentro del nuevo literal plano `[1, 2, 99, 3, 4]`."
      },
      {
        question: "¿Cuál de estas afirmaciones sobre los bloques `{ it * 2 }` y `&:size` es correcta?",
        options: [
          "Alocan un closure en el heap que el GC recoge después",
          "No pueden leer variables locales del entorno",
          "Se expanden inline en compilación con 0 asignaciones en heap, y `do |x| ... end` soporta `return`, `break` y `next` reales",
          "Solo pueden usarse en funciones `trusted`"
        ],
        answerIndex: 2,
        explanation:
          "Los bloques de Demantoid son inlined zero-GC: no alocan closures en heap, pueden mutar variables locales y ejecutan `return`/`break`/`next`/`try` respetando RAII y `defer`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 3: SISTEMA DE TIPOS COMPLETO, STRUCTS, ENUMS, OPTION, RESULT Y WHERE
  // ===========================================================================
  {
    slug: "tipos-option-result",
    part: "fundamentos",
    number: 3,
    title: "Sistema de Tipos Completo, Structs, Enums, `Option`, `Result` y Refinamientos `where`",
    shortTitle: "Tipos, Option y Result",
    level: "Básico",
    readMinutes: 20,
    cardSummary:
      "Tipos primitivos y compuestos, structs con invariantes, narrowing de Option, Result con try, enums exhaustivos y refinamientos where.",
    summary:
      "Enciclopedia completa de TODOS los tipos de Demantoid (tamaño, rango y semántica), ejemplo práctico con todos los tipos y conversiones exactas, `struct` con `@campo`/`invariant`/`with`, `Option[T]`/`T?` con narrowing y widening, `Result[T, E]` con `try`/RAII, Payload Enums con `match` exhaustivo y refinamientos `where`.",
    badges: ["Tipos", "Option", "Result", "Refinamientos"],
    sections: [
      {
        id: "catalogo-completo-tipos",
        title: "Catálogo Enciclopédico de Todos los Tipos de Demantoid",
        blocks: [
          {
            type: "p",
            text: "El sistema de tipos de Demantoid (`crates/demantoid-typeck/src/lib.rs`) distingue de forma explícita entre **anchos numéricos**, **valores `Copy` en stack**, **recursos propios (*Owned* con RAII determinista)** y **vistas de 2ª clase (*Views* zero-copy)**. Esta tabla reúne **todos los tipos integrados y contenedores fundamentales** del lenguaje:"
          },
          {
            type: "table",
            caption: "Referencia maestra de todos los tipos de Demantoid (tamaño ABI en 64-bit / 32-bit, rango y semántica)",
            headers: ["Tipo (y alias)", "Tamaño", "Rango / Layout", "Semántica", "Cuándo usarlo"],
            rows: [
              ["`Int8` (`I8`)", "1 B", "`-128 .. 127`", "`Copy`", "Deltas compactos, registros y protocolos con signo de 8 bits."],
              ["`Int16` (`I16`)", "2 B", "`-32_768 .. 32_767`", "`Copy`", "Audio PCM, coordenadas compactas y campos binarios de 16 bits."],
              ["`Int32` (`I32`)", "4 B", "`-2_147_483_648 .. 2_147_483_647`", "`Copy`", "Interoperabilidad C (`int32_t`), descriptores de archivo POSIX (`fd`)."],
              ["`Int64` (`Int`, `I64`)", "8 B", "`-9_223_372_036_854_775_808 .. 9_223_372_036_854_775_807`", "`Copy`", "Tipo entero por defecto para literales, aritmética general y contadores."],
              ["`Int128`", "16 B", "`-2^127 .. 2^127 - 1` (`_i128`)", "`Copy`", "Finanzas de alta precisión, contadores sin overflow, timestamps y verificación formal."],
              ["`UInt8` (`U8`, `Byte`)", "1 B", "`0 .. 255`", "`Copy`", "Bytes crudos, buffers de red, criptografía, UTF-8 y `Bytes`."],
              ["`UInt16` (`U16`)", "2 B", "`0 .. 65_535`", "`Copy`", "Puertos TCP/UDP, cabeceras Ethernet/IPv4/DNS y checksums CRC-16."],
              ["`UInt32` (`U32`)", "4 B", "`0 .. 4_294_967_295`", "`Copy`", "Registros MMIO de 32 bits, direcciones IPv4, CRC-32 y máscaras."],
              ["`UInt64` (`UInt`, `U64`)", "8 B", "`0 .. 18_446_744_073_709_551_615`", "`Copy`", "Identificadores, saldos no negativos, hashes (`hash64`), timestamps ns."],
              ["`UInt128`", "16 B", "`0 .. 2^128 - 1` (`_u128`)", "`Copy`", "Aritmética de doble ancho (`widening_mul`, `clmul`), UUIDs, IPv6 y `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize`", "8 B (64b) / 4 B (32b)", "`0 .. 2^64 - 1` (64-bit)", "`Copy`", "Índices, longitudes (`.size`), capacidades de `FixedArray` y `size_t` en C."],
              ["`Float16` (`F16`)", "2 B", "IEEE 754 `half` (`_f16`)", "`Copy`", "Inferencia IA/ML, gráficos HDR, compresión de pesos y vectores `f16x8`."],
              ["`BFloat16` (`BF16`)", "2 B", "Brain Float 16 `bfloat` (`_bf16`)", "`Copy`", "Entrenamiento/inferencia ML con el mismo rango dinámico que `Float32` y `bf16x8`."],
              ["`Float32` (`F32`)", "4 B", "IEEE 754 binary32 (`±3.40e38`, ~7 dígitos)", "`Copy`", "Gráficos, audio DSP, ML y SIMD `f32x4` / `f32x8`."],
              ["`Float64` (`Float`, `F64`)", "8 B", "IEEE 754 binary64 (`±1.79e308`, ~15 dígitos)", "`Copy`", "Cálculo científico por defecto, estadística, matrices y `f64x2` / `f64x4`."],
              ["`Vec[T, N]` (`u8x16`..`f64x4`)", "16 B / 32 B", "Vector SIMD nativo LLVM (`<N x T>`)", "`Copy`", "Aceleración SSE/AVX2/NEON: broadcast escalar, `.bitmask`, `.shuffle`, `.fma`, `.dot_i8x16`, `saturating do`."],
              ["`Bool`", "1 B", "`true` o `false`", "`Copy`", "Predicados (`?`), condiciones, banderas y lógica proposicional."],
              ["`Char`", "4 B", "Escalar Unicode `U+0000 .. U+10FFFF`", "`Copy`", "Caracteres individuales (`'a'`, `'é'`, `'\\x41'`), procesamiento Unicode."],
              ["`Unit` (`Void`)", "0 B", "Valor único `Unit`", "`Copy`", "Funciones de procedimiento sin valor de retorno útil o `Result[Unit, E]`."],
              ["`String`", "24 B (64b) / 12 B (32b)", "4 estados etiquetados: SSO inline 23B/11B + `.rodata` Static + ARC Heap + Region + `\\0` gratis", "Owned (RAII, mutable con `mut`)", "Texto dueño para `struct`, `Array`, `Map`; mutadores COW+SSO (`String.new`, `<<`, `push!`), `.clone` ARC O(1)."],
              ["`StrView`", "16 B (64b) / 8 B (32b)", "`(ptr, len)` UTF-8 zero-copy", "View 2ª clase (`Copy`)", "Parámetros de texto de solo lectura (`String` y literales coaccionan; métodos `extend StrView` unificados)."],
              ["`Bytes`", "16 B (64b) / 8 B (32b)", "`(ptr, len)` de `UInt8` zero-copy", "View 2ª clase (`Copy`)", "Lectura sin copias de tramas de red, archivos binarios y hashes."],
              ["`FixedArray[T, N]`", "`N * sizeof(T)`", "Contiguo en stack, tamaño constante `N`", "Owned (`Copy` si `T: Copy`)", "Buffers *bare-metal* `no_alloc`, claves criptográficas (32B), ring buffers."],
              ["`Array[T]`", "24 B + heap", "Vector dinámico contiguo `(ptr, len, cap)`", "Owned (RAII)", "Colección secuencial de tamaño dinámico de propósito general."],
              ["`Map[K, V]`", "Estructura + heap", "Hash map genérico *open-addressing* (`std.col.map`)", "Owned (RAII)", "Diccionarios clave-valor (`K: Hashable + Equatable`), literales `{ \"k\" => v }`."],
              ["`Set[T]`", "Estructura + heap", "Conjunto hash genérico (`std.col.set`)", "Owned (RAII)", "Pertenencia O(1) y álgebra de conjuntos (`T: Hashable + Equatable`)."],
              ["`Pool[T]` / `Handle[T]`", "`Pool`: heap · `Handle`: 8 B", "`Handle` = índice + generación (anti-ABA)", "`Pool`: Owned · `Handle`: `Copy`", "Grafos, árboles padre-hijo y escenas UI sin ciclos ni `<'a>`."],
              ["`Tuple` `(A, B, ...)`", "Suma alineada", "Producto anónimo de campos posicionales", "`Copy` si todos son `Copy`", "Retornos múltiples rápidos y pares clave-valor en `for (k, v) in mapa`."],
              ["`Option[T]` (`T?`)", "Unboxed `{ i8, T }`", "`Some(v)` o `None` (`nil`)", "`Copy` si `T: Copy`", "Ausencia explícita de valor con 0 *boxing* y 0 punteros nulos implícitos."],
              ["`Result[T, E]`", "Unboxed `{ i8, T, E }`", "`Ok(v)` o `Err(e)`", "`Copy` si `T, E: Copy`", "Errores recuperables tipados y propagación determinista con `try`."],
              ["`RawPtr` (`Ptr`)", "8 B (64b) / 4 B (32b)", "`void *` opaco", "`Copy`", "Handles C en `extern_spec` y bloques `trusted(reason: ...)`."],
              ["`ffi.CStr`", "8 B (64b) / 4 B (32b)", "`const char *` terminado en `\\0` (`std.os.ffi`)", "`Copy`", "Paso zero-alloc de `String` dueño a funciones C mediante `String.as_cstr -> ffi.CStr`."]
            ]
          },
          {
            type: "p",
            text: "Para convertir entre anchos numéricos de forma explícita y segura, Demantoid provee métodos integrados `.to_i8`, `.to_i16`, `.to_i32`, `.to_i64` (`.to_int`), `.to_i128`, `.to_u8`, `.to_u16`, `.to_u32`, `.to_u64` (`.to_size`), `.to_u128`, `.to_f16`, `.to_bf16`, `.to_f32` y `.to_f64`. Además, sobre `UInt64`/`UInt128` dispones de aritmética de doble ancho sin overflow (`.widening_mul`, `.carrying_add`, `.borrowing_sub`, `.div_rem_u64`), y en código verificado dispones de casts exactos verificados `.to_u64_exact`/`.to_i64_exact` y operaciones `.checked_add` / `.checked_sub`."
          },
          {
            type: "code",
            lang: "dm",
            title: "showcase_todos_los_tipos.dm — Todos los tipos en un programa real",
            code: "module ShowcaseTipos\nimport std.prelude\nimport std.col.map\nimport std.col.set\n\nstruct Node\n  id: Int64\n  label: String\nend\n\ntype BasisPoints = UInt64 where self <= 10_000\n\n# Aritmética intermedia en 128 bits + cast exacto verificado `.to_u64_exact`\nverified total def calcular_comision(monto: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= monto\n\n  wide = (monto.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Suma segura contra overflow con `.checked_add` y `or return`\nverified total def sumar_saldo(saldo: UInt64, delta: UInt64) -> Result[UInt64, StrView]\n  nuevo = saldo.checked_add(delta) or return Err(\"desbordamiento de saldo\")\n  Ok(nuevo)\nend\n\ndef demo_todos_los_tipos -> Unit\n  # 1. Enteros con signo y sin signo de todos los anchos\n  i8: Int8    = -128_i8\n  i16: Int16  = 32_000_i16\n  i32: Int32  = -1_000_000_i32\n  i64: Int64  = 9_000_000_000_i64\n  u8: UInt8   = 255_u8\n  u16: UInt16 = 65_535_u16\n  u32: UInt32 = 4_000_000_000_u32\n  u64: UInt64 = 10_000_u64\n  sz: Size    = 64_u64\n\n  # 2. Flotantes, Bool y Char\n  f32: Float32 = 1.5_f32\n  f64: Float64 = 3.1415926535_f64\n  activo: Bool = true\n  inicial: Char = 'D'\n\n  # 3. Texto y vistas zero-copy (`String`, `StrView`, `Bytes`)\n  propio: String = \"Demantoid\"\n  vista: StrView = propio                 # 0 copias (coerción automática)\n  crudo: Bytes   = vista.as_bytes         # 0 copias\n  mut armado = String.with_capacity(32)   # String mutable con COW + SSO inline\n  armado << \"v0.2-\" << vista\n\n  # 4. Colecciones (`FixedArray`, `Array`, `Map`, `Set`) y `Pool`/`Handle`\n  cabecera: FixedArray[UInt8, 4] = FixedArray.filled(0_u8)\n  cabecera[0] = 0xDE_u8\n  cabecera[1] = 0xAD_u8\n  lista: Array[Int64] = [10, 20, 30]\n  dicc: Map[String, Int64] = { \"ok\" => 200, \"not_found\" => 404 }\n  unicos = Set.with_capacity(8)\n  unicos.insert!(10)\n  unicos.insert!(20)\n\n  pool = Pool[Node].new\n  h: Handle[Node] = pool.insert!(Node.new(id: 1, label: \"raíz\"))\n\n  # 5. Tupla y conversiones explícitas `.to_i64` / `.to_f64`\n  suma_enteros = i8.to_i64 + i16.to_i64 + i32.to_i64 + i64\n  par: (Int64, StrView, Bool) = (suma_enteros, vista, activo)\n  total_i, tag, flag = par\n  fee = calcular_comision(u64, 250_u64)\n\n  puts \"#{armado} (#{inicial}) u=#{u8}/#{u16}/#{u32}/#{sz} f=#{f32.to_f64 + f64} bytes=#{crudo.size}\"\n  puts \"hdr=#{cabecera[0]} list=#{lista.size} map=#{dicc.size} set=#{unicos.size} pool=#{pool.contains?(h)} par=#{total_i}/#{tag}/#{flag} fee=#{fee}\"\nend"
          }
        ]
      },
      {
        id: "structs-impl-invariantes",
        title: "`struct`, Bloques `impl`, `@campo`, `with`, Destructuring e `invariant`",
        blocks: [
          {
            type: "p",
            text: "Un `struct` persistente en Demantoid es **dueño exclusivo de todos sus campos** (Regla 1 de MVS): almacena tipos propios (`String`, `Array[T]`, `Int64`, otros structs), pero nunca vistas de 2ª clase (`StrView`, `Bytes`, `view struct`), eliminando referencias colgantes sin necesitar lifetimes `<'a>`. Dentro de `impl NombreStruct` accedes a los campos de instancia con `@campo`, defines constructores asociados, predicados `?` y mutadores `!`."
          },
          {
            type: "p",
            text: "Además, un `struct` puede declarar cláusulas **`invariant`** directamente en su definición: el verificador formal las asume automáticamente al entrar a cada método `verified` y exige demostrar que siguen cumpliéndose al retornar."
          },
          {
            type: "code",
            lang: "dm",
            title: "cuenta_con_invariante.dm",
            code: "module CuentaInvariante\n\npub struct Account\n  id: UInt64\n  owner: String\n  balance: UInt64\n  limit: UInt64\n\n  # Invariante estructural: verificado en cada método `verified`\n  invariant @balance <= @limit\nend\n\nimpl Account\n  pub def open(id: UInt64, owner: StrView, limit: UInt64) -> Account\n    # `owner.to_string` promueve la vista `StrView` a `String` dueño\n    Account.new(id:, owner: owner.to_string, balance: 0_u64, limit:)\n  end\n\n  pub def empty? -> Bool = @balance == 0_u64\n\n  pub verified total def deposit!(amount: UInt64) -> Bool\n    requires amount <= @limit - @balance\n    ensures  @balance == old(@balance) + amount\n\n    @balance += amount\n    true\n  end\nend\n\ndef demo_struct\n  acc = Account.open(1_u64, \"Ada\", 10_000_u64)\n  acc.deposit!(2_500_u64)\n\n  # Actualización funcional inmutable con `with { ... }`\n  premium = acc with { limit: 50_000_u64 }\n\n  # Destructuring de campos `{ campo }` o renombrado `{ campo: alias }`\n  { owner, balance: saldo, limit: tope } = premium\n  puts \"#{owner}: saldo=#{saldo} / tope=#{tope} (vacía=#{premium.empty?})\"\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Los `struct` normales no pueden almacenar vistas (`StrView` / `Bytes`)",
            text: "Si declaras `nombre: StrView` en un `struct` normal, `dm check` lo rechaza de inmediato: *«persistent struct `Usuario` cannot store second-class view field `nombre`»*. Usa `String` para propiedad o marca la estructura como `view struct` si solo existirá en el stack (ver [Cap. 5](#guide/memoria-mvs-no-alloc))."
          }
        ]
      },
      {
        id: "option-narrowing-widening",
        title: "`Option[T]` / `T?`: Métodos, Operadores, Narrowing y Widening",
        blocks: [
          {
            type: "p",
            text: "Demantoid erradica los punteros nulos implícitos (*billion-dollar mistake*). Cualquier valor que pueda estar ausente se tipa como `Option[T]` o su abreviatura `T?`, representado en memoria **sin boxing** como `{ i8, T }`."
          },
          {
            type: "table",
            caption: "Todos los constructores, métodos y operadores de `Option[T]` / `T?`",
            headers: ["Forma", "Tipo / Comportamiento", "Ejemplo"],
            rows: [
              ["`Some(v)` / `None` / `nil`", "Constructores de `Option[T]` (`nil` es sinónimo ergonómico de `None`)", "`edad: Int64? = Some(30)` · `vacio: Int64? = nil`"],
              ["`.some?` (`.is_some?`)", "`Bool` — `true` si contiene valor (activa narrowing en `if`)", "`if opt.some? then ... end`"],
              ["`.none?` (`.is_none?`)", "`Bool` — `true` si es `None`/`nil`", "`return 0 if opt.none?`"],
              ["`.unwrap`", "`T` — extrae el valor (aborta en runtime si es `None`)", "`val = opt.unwrap`"],
              ["`.unwrap_or(fallback)`", "`T` — devuelve el valor o `fallback` (evaluado ansiosamente)", "`n = opt.unwrap_or(0)`"],
              ["`opt ?? fallback`", "`T` — coalescencia **perezosa** (solo evalúa `fallback` si `opt` es `None`)", "`ciudad = perfil.ciudad ?? calcular_defecto()`"],
              ["`opt ??= init`", "Asigna `init` a `opt` **solo** si actualmente es `None`/`nil`", "`cache ??= cargar_valor()`"],
              ["`opt?.campo` / `opt&.metodo`", "Navegación segura: devuelve `None` si `opt` es `None`", "`largo = perfil?.ciudad?.size`"],
              ["`if v = opt ... else ... end`", "Desempaqueta `opt` en una nueva variable `v: T` solo en la rama `then`", "`if c = perfil.ciudad then puts c end`"],
              ["`opt or return ...` / `or do ... end`", "Extrae `T` o ejecuta retorno temprano, `next`, `break` o bloque fallback", "`p = buscar(id) or return Err(\"no existe\")`"]
            ]
          },
          {
            type: "h3",
            text: "Control-Flow Narrowing y Ampliación (*Widening*) al Reasignar"
          },
          {
            type: "p",
            text: "Al estilo TypeScript, el type checker (`crates/demantoid-typeck/src/lib.rs`) **estrecha automáticamente** el tipo de una variable `x: T?` a `T` sin copias ni `.unwrap` tras comprobar `x != nil`, `x.some?`, `!x.none?`, condiciones compuestas `x != nil && x.size > 0`, bucles `while x != nil` o guardas divergentes (`return ... if x == nil`, `next unless x.some?`)."
          },
          {
            type: "p",
            text: "Igualmente importante es el **widening automático**: si dentro de un ámbito donde `x` fue estrechada a `T` vuelves a asignarle `nil` (o un `Option[T]`), el compilador **amplía inmediatamente su tipo de vuelta a `Option[T]`**, impidiendo usarla como `T` sin volver a comprobarla."
          },
          {
            type: "code",
            lang: "dm",
            title: "option_narrowing_completo.dm",
            code: "module OptionNarrowing\n\nstruct Perfil\n  apodo: String\n  ciudad: String?\nend\n\ndef etiqueta_usuario(perfil: Perfil?) -> String\n  # 1. Guarda divergente: estrecha `perfil` de `Perfil?` a `Perfil` en el resto de la función\n  return \"Anónimo\" if perfil == nil\n\n  # 2. Coalescencia perezosa `??` y navegación segura `?.`\n  ciudad_defecto = perfil.ciudad ?? \"Sin ciudad\"\n\n  # 3. `if c = opt` desempaqueta limpiamente\n  if c = perfil.ciudad\n    \"#{perfil.apodo} (#{c})\"\n  else\n    \"#{perfil.apodo} — #{ciudad_defecto}\"\n  end\nend\n\ndef buscar_o_abortar(opt: Int64?) -> Int64\n  # 4. `or return` y `or do ... end`\n  v = opt or do\n    puts \"usando valor por defecto\"\n    0\n  end\n  v + 1\nend\n\ndef cache_lazy(mut cache: Int64?) -> Int64\n  # 5. `??=` solo evalúa el lado derecho si `cache` es `None`/`nil`\n  cache ??= 42\n  cache ?? 0\nend"
          },
          {
            type: "compare",
            leftTitle: "widening_error.dm (reasignar `nil` revierte el narrowing)",
            leftLang: "dm",
            leftCode: "def sumar_uno(mut x: Int64?) -> Int64\n  return 0 if x == nil\n  # Aquí `x` está estrechada a `Int64`...\n  x = nil\n  # ...pero al asignar `nil`, el type checker\n  # amplía (widens) `x` de nuevo a `Option[Int64]`!\n  x + 1\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check widening_error.dm\nerror: return type mismatch: expected `Int64`, found `Option(Int64)`\n  --> widening_error.dm:7:3\n   |\n  7|   x + 1\n   |   ^^^^^\n# Seguridad total: jamás puedes desreferenciar una\n# variable que volvió a convertirse en `nil`."
          }
        ]
      },
      {
        id: "result-payload-enums",
        title: "`Result[T, E]`, `try` con RAII/`defer` y Payload Enums Exhaustivos",
        blocks: [
          {
            type: "p",
            text: "Demantoid **no tiene excepciones ocultas**. Todos los errores recuperables son valores explícitos de tipo `Result[T, E]` (layout unboxed `{ i8, T, E }`) con variantes `Ok(v)` y `Err(e)`."
          },
          {
            type: "table",
            caption: "Constructores, métodos y operadores de `Result[T, E]`",
            headers: ["Forma", "Semántica"],
            rows: [
              ["`Ok(val)` / `Err(err)`", "Construyen un resultado exitoso o de error."],
              ["`.ok?` (`.is_ok?`) / `.err?` (`.is_err?`)", "Predicados booleanos para inspeccionar el estado del resultado."],
              ["`.unwrap` / `.unwrap_or(fallback)` / `.unwrap_err`", "Extraen `T` (con fallback o aborto) o extraen `E` en pruebas."],
              ["`try expr`", "Extrae `T` si `Ok(v)`; si es `Err(e)`, retorna `Err(e)` inmediatamente **ejecutando todos los `defer` y `impl Drop` en orden LIFO**."],
              ["`expr or return ...` / `or do ... end` / `or next` / `or break`", "Manejo inline de errores sin anidar `match` (ideal para transformar el error o aplicar un fallback)."]
            ]
          },
          {
            type: "p",
            text: "Los `enum` pueden ser **unitarios** (`enum Role = Admin | Editor | Viewer`) o **Payload Enums** con datos arbitrarios por variante (`enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`). El compilador verifica **exhaustividad** en todo `match` sobre `enum`, `Option`, `Result` y `Bool`."
          },
          {
            type: "code",
            lang: "dm",
            title: "result_try_defer_y_enums.dm",
            code: "module ResultEnums\n\n# Enum unitario y Payload Enum con datos tipados\nenum Role = Admin | Editor | Viewer\n\nenum Shape =\n  Circle(Float64) |\n  Rect(Float64, Float64) |\n  Empty\n\nenum ConfigError = MissingPort | InvalidPort(Int64)\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159265 * r * r\n  when Shape::Rect(w, h) then w * h\n  when Shape::Empty      then 0.0\n  end\nend\n\ndef validar_puerto(p: Int64) -> Result[Int64, ConfigError]\n  return Err(ConfigError::MissingPort) if p == 0\n  return Err(ConfigError::InvalidPort(p)) unless 1 <= p <= 65_535\n  Ok(p)\nend\n\ndef cargar_puerto(raw: Int64) -> Result[Int64, ConfigError]\n  # `defer` (y cualquier `impl Drop`) se ejecuta SIEMPRE, incluso si `try` retorna `Err`!\n  defer { puts \"liberando contexto de configuración\" }\n  puerto = try validar_puerto(raw)\n  Ok(puerto)\nend\n\ndef puerto_con_fallback(raw: Int64) -> Int64\n  validar_puerto(raw) or do\n    puts \"Puerto inválido (#{raw}), usando 8080\"\n    8080\n  end\nend"
          },
          {
            type: "p",
            text: "**¿Qué pasa si olvidas cubrir una variante en `match` o mezclas un `struct` persistente con una vista `StrView`?** `dm check` detiene la compilación con el listado exacto de variantes faltantes o la violación MVS:"
          },
          {
            type: "compare",
            leftTitle: "errores_tipos_enum.dm (inválido)",
            leftLang: "dm",
            leftCode: "# 1) `match` incompleto: falta la variante `Empty`\nenum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend\n\n# 2) `struct` persistente intentando guardar vista `StrView`\nstruct Usuario\n  nombre: StrView\nend",
            rightTitle: "Salidas reales de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check shape_incompleto.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> shape_incompleto.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^\n\n$ dm check usuario_vista.dm\nerror: persistent struct `Usuario` cannot store second-class view field `nombre` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `Usuario` as `view struct`\n  --> usuario_vista.dm:2:3\n   |\n  2|   nombre: StrView\n   |   ^^^^^^^^^^^^^^^"
          }
        ]
      },
      {
        id: "refinamientos-where",
        title: "Tipos de Refinamiento (`where`) y el Patrón «Parse, Don't Validate»",
        blocks: [
          {
            type: "p",
            text: "En Demantoid puedes codificar invariantes de dominio directamente en el tipo usando cláusulas **`where`**, tanto en alias reutilizables (`type Nombre = Base where predicado`) como inline en parámetros y valores de retorno nombrados. A diferencia de validaciones dispersas en comentarios, el verificador formal nativo (`dm verify`) demuestra estos predicados estáticamente en cada llamada y el optimizador LLVM 23 los transforma en atributos `range(...)` y `@llvm.assume`."
          },
          {
            type: "code",
            lang: "dm",
            title: "refinamientos_y_frontera.dm",
            code: "module RefinamientosFrontera\n\n# 1. Alias de tipos de refinamiento reutilizables\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\n# 2. Refinamientos `where` inline en parámetros y valor de retorno\nverified total def porcentaje_seguro(\n  n: Int64 where 0 <= n <= 10_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 3. División segura usando `NonZeroI64` + guarda contra `Int64::MIN / -1`\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  a / b\nend\n\n# 4. Patrón «Parse, Don't Validate»: promueve entrada sin validar en la frontera\n#    usando un `if` normal (cero `trusted`!). Todo el núcleo recibe `PositiveU64`.\nverified def parse_positive_amount(raw_text: StrView) -> Result[PositiveU64, StrView]\n  val = try raw_text.trim.parse_u64.map_err(|_| \"no es un entero válido\")\n  if val > 0\n    Ok(PositiveU64.from(val))\n  else\n    Err(\"el monto debe ser mayor a cero\")\n  end\nend"
          },
          {
            type: "p",
            text: "**¿Qué pasa si no se respeta un refinamiento?** Hay dos líneas de defensa complementarias: en verificación estática (`dm verify` o `dm build --verified`), el compilador **rechaza el código antes de emitir binario** y construye un **contraejemplo concreto**; si el código se ejecuta sin `--verified` (por ejemplo con `dm run`), el contrato en runtime intercepta la violación y aborta inmediatamente con código `101`:"
          },
          {
            type: "compare",
            leftTitle: "refinamiento_violado.dm (inválido)",
            leftLang: "dm",
            leftCode: "verified total def porcentaje_seguro(\n  n: Int64 where 0 <= n <= 10_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 1) Llamar sin garantizar 0 <= x <= 10_000\nverified total def llamada_insegura(x: Int64) -> Int64\n  porcentaje_seguro(x)\nend\n\n# 2) Violar el `where` de retorno (0 <= res <= 100)\nverified total def porcentaje_roto(\n  n: Int64 where 0 <= n <= 20_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 3) Llamada desde código no verificado (`dm run`)\ndef main -> Int64\n  puts \"#{porcentaje_seguro(-1)}\"\n  0\nend",
            rightTitle: "Salidas reales de `dm verify` y `dm run`",
            rightLang: "text",
            rightCode: "$ dm verify refinamiento_violado.dm\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `llamada_insegura`,\n  obligation `llamada_insegura_call_req_porcentaje_seguro_0`\n  [call precondition for `porcentaje_seguro`]):\n  goal: ((0 <= x) && (x <= 10000))\n  counterexample: x = -1\n  --> refinamiento_violado.dm:9:3\n   |\n  9|   porcentaje_seguro(x)\n   |   ^^^^^^^^^^^^^^^^^^^^\n\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `porcentaje_roto`,\n  obligation `porcentaje_roto_ensures_0` [postcondition (`ensures`)]):\n  goal: ((0 <= (n / 100)) && ((n / 100) <= 100))\n  counterexample: n = 10100\n  --> refinamiento_violado.dm:15:17\n   |\n 15| ) -> res: Int64 where 0 <= res <= 100\n   |                 ^^^^^^^^^^^^^^^^^^^^^\n# exit code 1 (bloquea `dm build --verified`)\n\n$ dm run refinamiento_violado.dm\nCONTRACT VIOLATION [requires] in `porcentaje_seguro`:\n  contract condition evaluated to false\n# exit code 101"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Doble defensa: verificación estática (0 costo) + protección en runtime",
            text: "Con `dm build --verified -O2` o `-O3`, cualquier violación como `x = -1` o `n = 10100` detiene la compilación y jamás llega a producción; una vez probado el módulo, los chequeos redundantes en runtime se eliminan y los rangos se pasan a LLVM 23 como `@llvm.assume` y `range(...)` (ver [Cap. 7](#guide/optimizacion-llvm)). Sin `--verified`, los contratos siguen activos en runtime y abortan con código `101`."
          },
          {
            type: "callout",
            kind: "verified",
            title: "«Parse, Don't Validate» sin abusar de `trusted`",
            text: "Valida los datos externos una sola vez en la frontera (CLI, HTTP, JSON) con un `if` estándar y promuévelos a un tipo refinado (`PositiveU64.from(val)`). A partir de esa frontera, el resto de tu lógica recibe la garantía matemática en el propio tipo sin volver a comprobar ni introducir código inseguro `trusted` (ver [Cap. 6](#guide/verificacion-formal))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué tipo infiere por defecto un literal entero sin sufijo como `42` y cuál es la diferencia entre `String` y `StrView`?",
        options: [
          "`Int32`; `String` y `StrView` son alias idénticos",
          "`Int64`; `String` es dueño de su memoria (24B/12B con SSO, mutabilidad COW y `\\0`) para guardar en structs, mientras `StrView` es una vista de 2ª clase zero-copy `(ptr, len)`",
          "`UInt64`; `StrView` siempre aloca en el heap",
          "`Size`; `String` no puede convertirse a `StrView`"
        ],
        answerIndex: 1,
        explanation:
          "Los literales enteros sin sufijo infieren `Int64`. `String` es un valor propio (RAII, 24B en 64-bit con SSO inline de 23B, mutabilidad COW bajo `mut`, `.clone` ARC O(1) y `\\0` gratis), mientras `StrView` es una vista `Copy` de 2ª clase (16B) ideal para parámetros de lectura."
      },
      {
        question: "¿Cómo se propaga un `Err(e)` de un `Result[T, E]` ejecutando `defer` y destructores RAII en Demantoid?",
        options: [
          "Con el operador sufijo `expr?`",
          "Con el prefijo `try expr`",
          "Con `throw expr`",
          "Con `unwrap! expr`"
        ],
        answerIndex: 1,
        explanation:
          "`?` se reserva exclusivamente para sufijos de predicados (`empty?`, `ok?`) y el tipo `T?`. La propagación temprana de `Result[T, E]` usa siempre el prefijo `try expr`, ejecutando `defer` y `impl Drop` en orden LIFO."
      },
      {
        question: "Si `mut x: Int64?` fue estrechada a `Int64` tras `return 0 if x == nil`, ¿qué sucede si luego escribes `x = nil` y después `x + 1`?",
        options: [
          "Compila y produce un `NullPointerException` en runtime",
          "El type checker aplica *widening* automático devolviendo `x` a `Option[Int64]` y rechaza `x + 1` en compilación",
          "Demantoid impide reasignar `nil` a cualquier variable `mut`",
          "`x + 1` devuelve `1` silenciosamente"
        ],
        answerIndex: 1,
        explanation:
          "El type checker rastrea el tipo original `Option[T]` y, ante cualquier reasignación a `nil` o a un valor opcional, revierte el narrowing (*widening*) para evitar errores de tipo."
      },
      {
        question: "¿Qué ocurre al compilar con `dm build --verified -O3` una función cuyo parámetro usa `n: Int64 where 0 <= n <= 10_000` si un llamador pasa un `x: Int64` sin restringir?",
        options: [
          "Se compila normalmente y solo falla si `x` es negativo en ejecución",
          "El verificador nativo rechaza la compilación mostrando un contraejemplo concreto (como `x = -1`) y aborta la generación del binario",
          "El compilador recorta silenciosamente `x` al intervalo `[0, 10_000]`",
          "El refinamiento `where` solo funciona como comentario documental"
        ],
        answerIndex: 1,
        explanation:
          "`dm verify` y `dm build --verified` prueban estáticamente cada precondición `where` en el sitio de llamada y rechazan la compilación con un contraejemplo concreto si no está demostrada."
      }
    ]
  }
];
