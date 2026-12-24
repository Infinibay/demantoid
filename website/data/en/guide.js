// Demantoid Language Tutorial & Reference Guide Data (English Modular Loader)
// Combines Parts I-IV (chapters-part1.js .. chapters-part4.js) into window.DEMANTOID_I18N.en.guide.
// Compatible with ./serve.sh and direct file:// loading without any build step.

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.en = window.DEMANTOID_I18N.en || {};
window.DEMANTOID_I18N.en.guide = {
  meta: {
    version: "0.2.0",
    title: "Demantoid",
    tagline:
      "Deterministic MVS memory safety without GC or <'a>, native LLVM 23 compilation, and a built-in mathematical contract verifier.",
    stats: [
      { value: "65", label: "std/ Modules" },
      { value: "350+", label: "Native Theorems" },
      { value: "0 GC", label: "MVS + RAII without <'a>" },
      { value: "LLVM 23", label: "CPU + GPU (PTX/AMDGCN/SPIR-V)" }
    ]
  },

  cliCommands: [
    {
      cmd: "dm init",
      usage: "dm init <dir>",
      example: "dm init my_app && cd my_app && dm run src/main.dm",
      summary:
        "Scaffolds a new project with `demantoid.toml`, `src/main.dm`, `tests/main_test.dm`, and `specs/`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <file.dm>...",
      example: "dm parse src/main.dm",
      summary:
        "Runs the lexer and parser and prints a concise AST summary (module, `no_alloc`, types, traits, and contract counts).",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm check",
      usage: "dm check <file.dm>... [--test] [--target <arch>] [--os <os>]",
      example: "dm check src/main.dm --target arm64",
      summary:
        "Resolves imports and validates types, MVS exclusivity (`mut`/`take`/`uses`), second-class views, exhaustive `match`, traits, and `no_alloc` rules.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <file.dm> [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>]",
      example: "dm verify src/ledger.dm --check-lock specs/specs.lock",
      summary:
        "Mathematically proves all `verified`/`total` contracts with the native pure-Rust verifier (0 external deps), emitting VIR certificates and SHA-256 `specs.lock` checks.",
      chapterSlug: "verificacion-formal"
    },
    {
      cmd: "dm build",
      usage: "dm build <file.dm> [-o <out>] [--target <arch>] [-O0..-O3|-Os|-Ofast] [--verified] [--lto thin|full] [--opt-report] [--c-src <f.c>] [-L <dir>] [-l <lib>]",
      example: "dm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app",
      summary:
        "Compiles natively via LLVM 23 (default `-O2`, 6 targets). With `--verified`, blocks codegen on failed proofs and injects `@llvm.assume`, `range(...)`, and `willreturn`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm run",
      usage: "dm run <file.dm> [-O0..-O3|-Ofast] [--verified] [--c-src <f.c>] [-L <dir>] [-l <lib>] [-- <args>...]",
      example: "dm run --verified src/main.dm -- --verbose",
      summary:
        "Compiles natively (default `-O1` for fast iteration) and immediately runs the binary, forwarding CLI arguments after `--`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm bench",
      usage: "dm bench <file.dm> [--name <bench> | --filter <bench>] [--levels O0,O1,O2,O3,Ofast] [--runs <k>] [--verified] [--opt-report]",
      example: "dm bench --name sort --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm",
      summary:
        "Enables `#[cfg(bench)]` (and optionally `#[cfg(bench = \"name\")]`), compiles optimization tiers in parallel, averages `--runs k` executions, and prints speedup, binary size, and IR line counts.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <file.dm> [--json]",
      example: "dm audit examples/06_slab_allocator_and_ffi.dm --json",
      summary:
        "Audits the Trusted Computing Base (TCB): lists every `trusted(reason: ...)`, `extern_spec` symbol, linked library, and SHA-256 spec hash.",
      chapterSlug: "c-ffi-auditoria"
    },
    {
      cmd: "dm test",
      usage: "dm test [path] [--filter <pattern>] [-O0..-O3] [--opt-report]",
      example: "dm test tests/ --filter math -O2",
      summary:
        "Recursively discovers and natively runs all `*_test.dm` suites with `#[cfg(test)]` enabled and per-file timing reports.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <file.dm>... [--check]",
      example: "dm fmt --check src/main.dm",
      summary:
        "Formats `.dm` sources into canonical 2-space Ruby style while preserving comments and strings (`--check` fails CI on diffs).",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      example: "dm lsp",
      summary:
        "Starts the zero-dependency JSON-RPC 2.0 Language Server for Antigravity IDE and VS Code (live MVS diagnostics, contract hover, completions, go-to-definition).",
      chapterSlug: "tooling-testing-lsp"
    }
  ],

  parts: [
    { id: "fundamentos", title: "Part I · Fundamentals" },
    { id: "tipos-memoria", title: "Part II · Types & Memory" },
    { id: "verificacion-rendimiento", title: "Part III · Verification & Performance" },
    { id: "ecosistema", title: "Part IV · FFI, Projects, Tooling & GPU/ML" }
  ],

  chapters: [].concat(
    window.DEMANTOID_CHAPTERS_P1_EN || [],
    window.DEMANTOID_CHAPTERS_P2_EN || [],
    window.DEMANTOID_CHAPTERS_P3_EN || [],
    window.DEMANTOID_CHAPTERS_P4_EN || []
  )
};
