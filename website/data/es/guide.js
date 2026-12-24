// Demantoid Language Tutorial & Reference Guide Data (Modular Loader)
// Combines Parts I–IV (chapters-part1.js .. chapters-part4.js) into window.DEMANTOID_GUIDE.
// Compatible with ./serve.sh and direct file:// loading without any build step.

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.es = window.DEMANTOID_I18N.es || {};
window.DEMANTOID_I18N.es.guide = {
  meta: {
    version: "0.2.0",
    title: "Demantoid",
    tagline:
      "Seguridad de memoria determinista MVS sin GC ni <'a>, compilación nativa LLVM 23 y verificador formal matemático integrado.",
    stats: [
      { value: "65", label: "Módulos std/" },
      { value: "350+", label: "Teoremas nativos" },
      { value: "0 GC", label: "MVS + RAII sin <'a>" },
      { value: "LLVM 23", label: "CPU + GPU (PTX/AMDGCN/SPIR-V)" }
    ]
  },

  cliCommands: [
    {
      cmd: "dm init",
      usage: "dm init <dir>",
      example: "dm init mi_app && cd mi_app && dm run src/main.dm",
      summary:
        "Crea un proyecto nuevo con `demantoid.toml`, `src/main.dm`, `tests/main_test.dm` y `specs/`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <archivo.dm>...",
      example: "dm parse src/main.dm",
      summary:
        "Ejecuta lexer y parser e imprime un resumen limpio del AST (módulo, `no_alloc`, tipos, traits y conteo de contratos).",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm check",
      usage: "dm check <archivo.dm>... [--test] [--target <arch>] [--os <os>]",
      example: "dm check src/main.dm --target arm64",
      summary:
        "Resuelve imports y valida tipos, exclusividad MVS (`mut`/`take`/`uses`), vistas de 2ª clase, exhaustividad de `match`, traits y `no_alloc`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <archivo.dm> [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>]",
      example: "dm verify src/ledger.dm --check-lock specs/specs.lock",
      summary:
        "Demuestra matemáticamente los contratos `verified`/`total` con el verificador nativo en Rust puro (0 deps externas), certificados VIR y bloqueo SHA-256 `specs.lock`.",
      chapterSlug: "verificacion-formal"
    },
    {
      cmd: "dm build",
      usage: "dm build <archivo.dm> [-o <out>] [--target <arch>] [-O0..-O3|-Os|-Ofast] [--verified] [--lto thin|full] [--opt-report] [--c-src <f.c>] [-L <dir>] [-l <lib>]",
      example: "dm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app",
      summary:
        "Compila nativamente vía LLVM 23 (`-O2` por defecto, 6 arquitecturas). Con `--verified` bloquea la compilación si falla alguna prueba e inyecta `@llvm.assume`, `range(...)` y `willreturn`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm run",
      usage: "dm run <archivo.dm> [-O0..-O3|-Ofast] [--verified] [--c-src <f.c>] [-L <dir>] [-l <lib>] [-- <args>...]",
      example: "dm run --verified src/main.dm -- --verbose",
      summary:
        "Compila nativamente (`-O1` por defecto para iteración rápida) y ejecuta el binario inmediatamente reenviando argumentos tras `--`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm bench",
      usage: "dm bench <archivo.dm> [--name <bench> | --filter <bench>] [--levels O0,O1,O2,O3,Ofast] [--runs <k>] [--verified] [--opt-report]",
      example: "dm bench --name sort --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm",
      summary:
        "Activa `#[cfg(bench)]` (y opcionalmente `#[cfg(bench = \"nombre\")]`), compila los niveles de optimización en paralelo, promedia `--runs k` ejecuciones e imprime speedup, tamaño y líneas de IR.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <archivo.dm> [--json]",
      example: "dm audit examples/06_slab_allocator_and_ffi.dm --json",
      summary:
        "Audita la Trusted Computing Base (TCB): enumera cada `trusted(reason: ...)`, símbolo `extern_spec`, biblioteca enlazada y hash SHA-256.",
      chapterSlug: "c-ffi-auditoria"
    },
    {
      cmd: "dm test",
      usage: "dm test [ruta] [--filter <patron>] [-O0..-O3] [--opt-report]",
      example: "dm test tests/ --filter math -O2",
      summary:
        "Descubre y ejecuta nativamente todas las suites `*_test.dm` con `#[cfg(test)]` habilitado y tiempos por archivo.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <archivo.dm>... [--check]",
      example: "dm fmt --check src/main.dm",
      summary:
        "Formatea archivos `.dm` al estilo canónico de 2 espacios preservando comentarios y strings (`--check` falla en CI si hay diffs).",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      example: "dm lsp",
      summary:
        "Inicia el Language Server JSON-RPC 2.0 sin dependencias externas para Antigravity IDE y VS Code (diagnósticos MVS en vivo, hover con contratos y completado).",
      chapterSlug: "tooling-testing-lsp"
    }
  ],

  parts: [
    { id: "fundamentos", title: "Parte I · Fundamentos" },
    { id: "tipos-memoria", title: "Parte II · Tipos y Memoria" },
    { id: "verificacion-rendimiento", title: "Parte III · Verificación y Rendimiento" },
    { id: "ecosistema", title: "Parte IV · FFI, Proyectos, Tooling y GPU/ML" }
  ],

  chapters: [].concat(
    window.DEMANTOID_CHAPTERS_P1_ES || [],
    window.DEMANTOID_CHAPTERS_P2_ES || [],
    window.DEMANTOID_CHAPTERS_P3_ES || [],
    window.DEMANTOID_CHAPTERS_P4_ES || []
  )
};
