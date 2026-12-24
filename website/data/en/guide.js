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
      "Ruby + TypeScript ergonomics, deterministic MVS memory safety without GC or <'a>, native LLVM 23 compilation, and a built-in pure-Rust mathematical contract verifier.",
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
      summary:
        "Scaffolds a complete project with `demantoid.toml`, `src/main.dm`, `tests/main_test.dm`, and `specs/.keep`. Example: `dm init my_app && cd my_app && dm run src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <file.dm>...",
      summary:
        "Runs the lexer and parser over one or more `.dm` files and prints an AST summary (`module`, `no_alloc`, structs, view structs, enums, traits, impls, `verified`/`total`/`trusted` functions, and contract counts). Example: `dm parse src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm check",
      usage: "dm check <file.dm>... [--test] [--target <arch>] [--os <os>]",
      summary:
        "Resolves `import`s, evaluates `#[cfg(...)]`, and validates types, MVS exclusivity rules (`mut`/`take`/`uses`), second-class views, `match` exhaustiveness, traits, `Option` narrowing/widening, and `no_alloc` boundaries. `--test` enables `#[cfg(test)]`. Example: `dm check src/main.dm`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <file.dm> [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>]",
      summary:
        "Mathematically proves all `verified`/`total` contracts with the native pure-Rust formal verifier (0 external dependencies). Emits VIR certificates with `--emit-cert`, writes anti-*spec-gaming* SHA-256 fingerprints with `--lock-specs`, and enforces them in CI with `--check-lock`. Example: `dm verify src/ledger.dm --check-lock specs/specs.lock`.",
      chapterSlug: "verificacion-formal"
    },
    {
      cmd: "dm build",
      usage:
        "dm build <file.dm> [-o <out>] [--target x86_64|x86|arm64|arm32|riscv64|wasm32] [-O0|-O1|-O2|-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified] [--cpu <cpu>] [--features <+f1,+f2>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>] [--emit-bc <f.bc>] [--emit-asm <f.s>] [-l <lib>] [-L <dir>] [--c-src <file.c>]",
      summary:
        "Compiles to a native binary, object file `.o`, LLVM IR (`.ll`), bitcode (`.bc`), or assembly (`.s`) via LLVM 23 (defaults to `-O2`). With `--verified`, blocks code generation if any proof fails and, from `-O2` upward, elides redundant runtime checks while injecting `@llvm.assume`, `range(...)`, and `willreturn`. Example: `dm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm run",
      usage:
        "dm run <file.dm> [-O0..-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--verified] [--cpu <cpu>] [--features <+f1,...>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [--emit-llvm <f.ll>] [--emit-llvm-unopt <f.ll>] [--emit-bc <f.bc>] [--emit-asm <f.s>] [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]",
      summary:
        "Compiles natively via LLVM 23 (defaults to `-O1` for fast iteration) and runs the temporary binary immediately, forwarding arguments after `--`. Accepts C sources (`--c-src`), libraries (`-L`/`-l`), and the `--verified` gate. Example: `dm run --verified src/main.dm -- --verbose`.",
      chapterSlug: "introduccion"
    },
    {
      cmd: "dm bench",
      usage:
        "dm bench <file.dm> [--levels <O0,O1,O2,O3,Ofast>] [--runs <k>] [--cpu <cpu>] [--features <+f1,...>] [--verified] [--runtime-contracts|--no-runtime-contracts] [--opt-report] [-l <lib>] [-L <dir>] [--c-src <file.c>] [-- <args>...]",
      summary:
        "Compiles requested optimization tiers in parallel (default `O0,O1,O2,O3,Ofast`) and benchmarks sequential execution averaged over `--runs k`, printing a speedup table, binary sizes, and IR line counts. Example: `dm bench --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm`.",
      chapterSlug: "optimizacion-llvm"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <file.dm> [--json]",
      summary:
        "Produces a TCB (*Trusted Computing Base*) audit report: `verified`/`total` functions, `trusted(reason: ...)` blocks, `extern_spec` symbols, linked libraries, and specification SHA-256 hashes (`--json` for CI). Example: `dm audit examples/06_slab_allocator_and_ffi.dm --json`.",
      chapterSlug: "c-ffi-auditoria"
    },
    {
      cmd: "dm test",
      usage:
        "dm test [path] [--filter <pattern>] [-O0..-O3|-Os|-Oz|-Ofast] [--opt-level <lvl>] [--cpu <cpu>] [--features <+f1,...>] [--lto none|thin|full] [--fast-math] [--auto-parallel|--no-auto-parallel] [--par-threshold <n>] [--runtime-contracts|--no-runtime-contracts] [--opt-report]",
      summary:
        "Recursively discovers all `*_test.dm` files under `[path]` (or `.` / `tests/` by default), enables `#[cfg(test)]`, supports `--filter <pattern>` (exposes `DM_TEST_FILTER`), compiles them natively (`-O1` default), and reports timings and failures per file. Example: `dm test tests/ --filter math -O2`.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <file.dm>... [--check]",
      summary:
        "Formats `.dm` files into canonical 2-space Ruby style while preserving comments, interpolated strings, and raw strings. With `--check`, leaves files untouched and exits non-zero if differences (`DIFF`) are found. Example: `dm fmt --check src/main.dm`.",
      chapterSlug: "tooling-testing-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      summary:
        "Starts the zero-dependency stdio JSON-RPC 2.0 Language Server for Antigravity IDE and VS Code (live MVS/type diagnostics, hover with formal contracts, `@field` and `std.*` completion, and go-to-definition). Automatically invoked by the `demantoid-lang` extension.",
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
