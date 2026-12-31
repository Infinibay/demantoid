// Demantoid Language Tutorial & Reference Guide Data (Spanish Modular Loader)
// Combina los Bloques 0-7 (block0.js .. block7.js, 34 capítulos) en window.DEMANTOID_I18N.es.guide.
// Compatible con ./serve.sh y apertura directa vía file:// sin paso de compilación.

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.es = window.DEMANTOID_I18N.es || {};
window.DEMANTOID_I18N.es.guide = {
  meta: {
    version: "0.3.2",
    title: "Demantoid",
    tagline:
      "Seguridad de memoria MVS en 5 capas sin GC ni <'a>, compilación nativa LLVM 23, verificación formal integrada, librerías dinámicas DLLD y cómputo GPU agnóstico.",
    stats: [
      { value: "35", label: "Capítulos (8 Bloques)" },
      { value: "69", label: "Módulos std/" },
      { value: "350+", label: "Teoremas nativos" },
      { value: "LLVM 23", label: "CPU + GPU (PTX/AMDGCN/SPIR-V)" }
    ]
  },

  cliCommands: [
    {
      cmd: "dm init",
      usage: "dm init <dir> [--force]",
      example: "dm init mi_app && cd mi_app && dm run",
      summary:
        "Crea un proyecto nuevo con `demantoid.toml`, `src/main.dm`, `tests/main_test.dm` y `specs/`.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <archivo.dm>...",
      example: "dm parse src/main.dm",
      summary:
        "Ejecuta lexer y parser e imprime un resumen limpio del AST (módulo, `no_alloc`, tipos, traits y conteo de contratos).",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm check",
      usage: "dm check <archivo.dm>... [--test] [--bench[=<nombre>]] [--target <triple|arch>] [--os <os>]",
      example: "dm check src/main.dm --target arm64",
      summary:
        "Resuelve imports y valida tipos, exclusividad MVS (`mut`/`take`/`uses`), vistas de 2ª clase, exhaustividad de `match`, traits, `#[cfg]` y `no_alloc`.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <archivo.dm> [--suggest] [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>] [--color=auto|always|never]",
      example: "dm verify src/ledger.dm --suggest --check-lock specs/specs.lock",
      summary:
        "Demuestra matemáticamente los contratos `verified`/`total` con el verificador nativo en Rust puro (0 deps externas), agrupa fallos por causa raíz, propone cláusulas con `--suggest`, emite certificados VIR y sella `specs.lock`.",
      chapterSlug: "formal-verification-1"
    },
    {
      cmd: "dm build",
      usage: "dm build [archivo.dm] [-o <out>] [--target <arch>] [-O0..-O3|-Os|-Oz|-Ofast] [--verified] [--shared] [--dm-abi] [--emit-dmh <f.dmh>] [--contracts=always|debug|off] [--lto thin|full] [--alloc-profile <p>] [--opt-report] [--c-src <f.c>] [-L <dir>] [-l <lib>] [--color=auto|always|never]",
      example: "dm build --shared --dm-abi --verified --emit-dmh vault.dmh -o libvault.so src/vault.dm",
      summary:
        "Compila nativamente vía LLVM 23 (`-O2` por defecto, caché incremental `.dm-cache/`). Soporta `--shared --dm-abi --emit-dmh` para librerías dinámicas nativas DLLD y `--verified` para bloquear compilación si falla alguna prueba.",
      chapterSlug: "llvm-proof-optimization"
    },
    {
      cmd: "dm run",
      usage: "dm run [archivo.dm] [-O0..-O3|-Ofast] [--verified] [--contracts=always|debug|off] [--c-src <f.c>] [-L <dir>] [-l <lib>] [-- <args>...]",
      example: "dm run --verified src/main.dm -- --verbose",
      summary:
        "Compila nativamente (`-O1` por defecto con caché `.dm-cache/`, leyendo `demantoid.toml` opcional cuando no se pasa archivo) y ejecuta el binario inmediatamente reenviando argumentos tras `--`.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm bench",
      usage: "dm bench <archivo.dm> [--name <bench> | --filter <bench>] [--levels O0,O1,O2,O3,Ofast] [--runs <k>] [--verified] [--opt-report]",
      example: "dm bench --name sort --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm",
      summary:
        "Activa `#[cfg(bench)]` (y opcionalmente `#[cfg(bench = \"nombre\")]`), compila los niveles de optimización en paralelo, promedia `--runs k` ejecuciones e imprime speedup, tamaño y líneas de IR.",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <archivo.dm> [--strict-ffi] [--json]",
      example: "dm audit std/os/ffi.dm --strict-ffi --json",
      summary:
        "Audita la Trusted Computing Base (TCB): enumera cada `extern_spec` (`in_process` vs `sandboxed`, `allocator`), funciones `trusted def` y bloques `trusted(reason: ...)`, rechaza `pub def` no-`trusted` con `RawPtr` bajo `--strict-ffi` y sella `specs.lock` con SHA-256.",
      chapterSlug: "c-ffi-and-audit"
    },
    {
      cmd: "dm inspect",
      usage: "dm inspect <lib.so|dylib|dll> [--check-header <archivo.dmh>] [--json]",
      example: "dm inspect libvault.so --check-header vault.dmh",
      summary:
        "Inspecciona estáticamente una Librería Dinámica Nativa de Demantoid (DLLD) sin ejecutar código: decodifica `DMMETA v1`, valida `abi_hash`/`specs_hash`/`no_alloc`/capacidades/modos MVS y coteja encabezados `.dmh`.",
      chapterSlug: "dlld-dynamic-libraries"
    },
    {
      cmd: "dm test",
      usage: "dm test [ruta] [--filter <patron>] [-O0..-O3] [--verified] [--contracts=always|debug|off] [--ffi-debug] [--update-snapshots] [-L <dir>] [-l <lib>] [--c-src <f.c>]",
      example: "dm test tests/ --filter math --ffi-debug -O2",
      summary:
        "Descubre y ejecuta en paralelo las suites `*_test.dm` y `*_spec.dm` (RSpec BDD, factories, snapshots, mocks de costo cero) con `#[cfg(test)]` y `DM_BACKTRACE=1` habilitados.",
      chapterSlug: "testing-bdd-factories-mocks"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <archivo.dm>... [--check]",
      example: "dm fmt --check src/main.dm",
      summary:
        "Formatea archivos `.dm` al estilo canónico de 2 espacios preservando comentarios y strings (`--check` falla en CI si hay diffs).",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm fix",
      usage: "dm fix <archivo.dm> [--dry-run]",
      example: "dm fix src/main.dm",
      summary:
        "Aplica automáticamente los arreglos seguros (`FixIt`) reportados por el parser y el comprobador de tipos sobre un archivo `.dm`.",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm repl",
      usage: "dm repl",
      example: "dm repl",
      summary:
        "Inicia una sesión interactiva para evaluar expresiones y definiciones Demantoid compiladas de forma nativa (`:help`, `:clear`, `:quit`).",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm doc",
      usage: "dm doc <archivo.dm|dir> [--out <dir>]",
      example: "dm doc std/os/ffi.dm --out docs/api",
      summary:
        "Extrae comentarios `#`, firmas públicas (`pub def`, `pub struct`, `pub enum`, `pub trait`) y contratos `requires`/`ensures` en documentación Markdown.",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      example: "dm lsp",
      summary:
        "Inicia el Language Server JSON-RPC 2.0 sin dependencias externas para Antigravity IDE y VS Code (diagnósticos con códigos y Quick Fixes `codeAction`, `inlayHint`, `formatting`, verificación en `didSave`, `documentSymbol`, `signatureHelp`, `references` y `rename`).",
      chapterSlug: "tooling-bench-fmt-lsp"
    }
  ],

  parts: [
    {
      id: "bloque-0",
      title: "Bloque 0 · Puerta de Entrada y Tour",
      subtitle: "Filosofía, instalación, tour de 15 minutos y guías puente desde Rust, Go, Ruby, TypeScript y C++."
    },
    {
      id: "bloque-1",
      title: "Bloque 1 · Fundamentos del Lenguaje",
      subtitle: "Sintaxis, tipos numéricos, rangos estilo Ruby, pattern matching exhaustivo, bloques zero-GC y tu primer proyecto CLI."
    },
    {
      id: "bloque-2",
      title: "Bloque 2 · Datos, Errores y Abstracción",
      subtitle: "Structs, ADTs, Option/Result/try, Strings COW+SSO vs StrView, genéricos, traits, extend, #[derive] y #[cfg]."
    },
    {
      id: "bloque-3",
      title: "Bloque 3 · Memoria MVS de 5 Capas",
      subtitle: "Seguridad sin GC ni <'a>: mut/take/uses, vistas de 2ª clase, regiones léxicas, Pool[T]/Handle[T], RAII y no_alloc."
    },
    {
      id: "bloque-4",
      title: "Bloque 4 · Concurrencia, Sistemas, SIMD y FFI",
      subtitle: "Concurrencia estructurada task_scope, std.sync.*, bits/MMIO, SIMD nativo + dispatch cpu, C FFI + dm audit y cross-compilation."
    },
    {
      id: "bloque-5",
      title: "Bloque 5 · Verificación, LLVM 23 y GPU/ML",
      subtitle: "Verificación formal nativa (LIA/arrays/loops/proofs/specs.lock), optimización guiada por pruebas en LLVM 23 y GPU agnóstico + FP8/FP4."
    },
    {
      id: "bloque-6",
      title: "Bloque 6 · Dominando la Biblioteca Estándar",
      subtitle: "Guías narrativas por dominio que muestran cómo combinar los 67 módulos de std/ en software real."
    },
    {
      id: "bloque-7",
      title: "Bloque 7 · Testing, Tooling y Cookbook",
      subtitle: "RSpec BDD + factories + mocks de costo cero, dm bench/fmt/lsp/CI y recetas prácticas + proyectos de referencia."
    }
  ],

  chapters: [].concat(
    window.DEMANTOID_BLOCK0_ES || [],
    window.DEMANTOID_BLOCK1_ES || [],
    window.DEMANTOID_BLOCK2_ES || [],
    window.DEMANTOID_BLOCK3_ES || [],
    window.DEMANTOID_BLOCK4_ES || [],
    window.DEMANTOID_BLOCK5_ES || [],
    window.DEMANTOID_BLOCK6_ES || [],
    window.DEMANTOID_BLOCK7_ES || []
  )
};
