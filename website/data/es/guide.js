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
      "Ergonomía Ruby + TypeScript, memoria determinista MVS sin GC ni <'a>, compilación nativa LLVM 23 y verificador formal matemático integrado en Rust puro.",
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
      summary:
        "Crea un proyecto completo con `demantoid.toml`, `src/main.dm`, `tests/main_test.dm` y `specs/.keep`. Ejemplo: `dm init mi_app && cd mi_app && dm run src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <archivo.dm>...",
      summary:
        "Ejecuta el lexer y parser sobre uno o más archivos `.dm` e imprime el resumen del AST (`module`, `no_alloc`, structs, view structs, enums, traits, impls, funciones `verified`/`total`/`trusted` y conteo de contratos). Ejemplo: `dm parse src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm check",
      usage: "dm check <archivo.dm>... [--test] [--target <arch>] [--os <os>]",
      summary:
        "Resuelve `import`s, evalúa `#[cfg(...)]` y valida tipos, reglas MVS de exclusividad `mut`/`take`/`uses`, vistas de 2ª clase, exhaustividad de `match`, traits, `Option` narrowing/widening y restricciones `no_alloc`. Con `--test` activa `#[cfg(test)]`. Ejemplo: `dm check src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <archivo.dm> [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>]",
      summary:
        "Demuestra matemáticamente todos los contratos `verified`/`total` con el verificador formal nativo en Rust puro (0 dependencias externas). Emite certificados VIR con `--emit-cert`, crea la huella SHA-256 anti-*spec-gaming* con `--lock-specs` y la valida en CI con `--check-lock`. Ejemplo: `dm verify src/ledger.dm --check-lock specs/specs.lock`.",
      chapterSlug: "verificacion-formal"
    },
    {
      cmd: "dm build",
      usage:
        "dm build <archivo.dm> [-o <out>] [--target x86_64|x86|arm64|arm32|riscv64|wasm32] [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified] [--cpu <cpu>] [--features <+f1,+f2>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>] [--emit-bc <f.bc>] [--emit-asm <f.s>] [-l <lib>] [-L <dir>] [--c-src <file.c>]",
      summary:
        "Compila a binario nativo, objeto `.o`, LLVM IR (`.ll`), bitcode (`.bc`) o ensamblador (`.s`) vía LLVM 23 (por defecto `-O2`). Con `--verified` bloquea la compilación si falla alguna prueba y, desde `-O2`, elimina chequeos redundantes en runtime inyectando `@llvm.assume`, `range(...)` y `willreturn`. Ejemplo: `dm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm run",
      usage:
        "dm run <archivo.dm> [-O0..-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified] [--cpu <cpu>] [--features <+f1,...>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>] [--emit-bc <f.bc>] [--emit-asm <f.s>] [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]",
      summary:
        "Compila nativamente vía LLVM 23 (por defecto `-O1` para iteración rápida) y ejecuta el binario temporal inmediatamente pasando argumentos tras `--`. Acepta fuentes C (`--c-src`), bibliotecas (`-L`/`-l`) y el gate `--verified`. Ejemplo: `dm run --verified src/main.dm -- --verbose`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm bench",
      usage:
        "dm bench <archivo.dm> [--levels <O0,O1,O2,O3,Ofast>] [--runs <k>] [--cpu <cpu>] [--features <+f1,...>] [--verified] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]",
      summary:
        "Compila en paralelo los niveles solicitados (por defecto `O0,O1,O2,O3,Ofast`) y mide el tiempo de ejecución secuencial promediado en `--runs k`, imprimiendo tabla de speedup, tamaño de binario y líneas de IR. Ejemplo: `dm bench --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <archivo.dm> [--json]",
      summary:
        "Genera el reporte de auditoría TCB (*Trusted Computing Base*): funciones `verified`/`total`, bloques `trusted(reason: ...)`, símbolos `extern_spec`, bibliotecas enlazadas y hash SHA-256 de especificaciones (`--json` para CI). Ejemplo: `dm audit examples/06_slab_allocator_and_ffi.dm --json`.",
      chapterSlug: "c-ffi-auditoria"
    },
    {
      cmd: "dm test",
      usage:
        "dm test [ruta] [--filter <patron>] [-O0..-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--cpu <cpu>] [--features <+f1,...>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report]",
      summary:
        "Descubre recursivamente todos los archivos `*_test.dm` en `[ruta]` (o `.` / `tests/` por defecto), activa `#[cfg(test)]`, permite filtrar por `--filter <patron>` (expone `DM_TEST_FILTER`), los compila nativamente (por defecto `-O1`) y reporta tiempos y fallos por archivo. Ejemplo: `dm test tests/ --filter math -O2`.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <archivo.dm>... [--check]",
      summary:
        "Formatea archivos `.dm` al estilo canónico de 2 espacios estilo Ruby preservando comentarios, strings interpolados y raw strings. Con `--check` no modifica archivos y devuelve código de salida distinto de 0 si detecta diferencias (`DIFF`). Ejemplo: `dm fmt --check src/main.dm`.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      summary:
        "Inicia el Language Server stdio JSON-RPC 2.0 sin dependencias externas para Antigravity IDE y VS Code (diagnósticos MVS/tipos en vivo, hover con contratos, completado de `@campos` y `std.*`, y go-to-definition). Ejemplo: invocado automáticamente por la extensión `demantoid-lang`.",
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
