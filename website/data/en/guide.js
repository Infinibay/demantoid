// Demantoid Language Tutorial & Reference Guide Data (English Modular Loader)
// Combines Blocks 0-7 (block0.js .. block7.js, 34 chapters) into window.DEMANTOID_I18N.en.guide.
// Compatible with ./serve.sh and direct file:// loading without any build step.

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.en = window.DEMANTOID_I18N.en || {};
window.DEMANTOID_I18N.en.guide = {
  meta: {
    version: "0.2.0",
    title: "Demantoid",
    tagline:
      "Deterministic 5-layer MVS memory safety without GC or <'a>, native LLVM 23 compilation, built-in formal verification, and vendor-neutral GPU compute.",
    stats: [
      { value: "34", label: "Deep Chapters (8 Blocks)" },
      { value: "65", label: "std/ Modules" },
      { value: "350+", label: "Native Theorems" },
      { value: "LLVM 23", label: "CPU + GPU (PTX/AMDGCN/SPIR-V)" }
    ]
  },

  cliCommands: [
    {
      cmd: "dm init",
      usage: "dm init <dir> [--force]",
      example: "dm init my_app && cd my_app && dm run src/main.dm",
      summary:
        "Scaffolds a new project with `demantoid.toml`, `src/main.dm`, `tests/main_test.dm`, and `specs/`.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm parse",
      usage: "dm parse <file.dm>...",
      example: "dm parse src/main.dm",
      summary:
        "Runs the lexer and parser and prints a concise AST summary (module, `no_alloc`, types, traits, and contract counts).",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm check",
      usage: "dm check <file.dm>... [--test] [--bench[=<name>]] [--target <triple|arch>] [--os <os>]",
      example: "dm check src/main.dm --target arm64",
      summary:
        "Resolves imports and validates types, MVS exclusivity (`mut`/`take`/`uses`), second-class views, exhaustive `match`, traits, `#[cfg]`, and `no_alloc` rules.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm verify",
      usage: "dm verify <file.dm> [--emit-cert <dir>] [--lock-specs <f>] [--check-lock <f>]",
      example: "dm verify src/ledger.dm --check-lock specs/specs.lock",
      summary:
        "Mathematically proves all `verified`/`total` contracts with the native pure-Rust verifier (0 external deps), emitting VIR certificates and SHA-256 `specs.lock` checks.",
      chapterSlug: "formal-verification-1"
    },
    {
      cmd: "dm build",
      usage: "dm build <file.dm> [-o <out>] [--target <arch>] [-O0..-O3|-Os|-Oz|-Ofast] [--verified] [--lto thin|full] [--alloc-profile <p>] [--opt-report] [--c-src <f.c>] [-L <dir>] [-l <lib>]",
      example: "dm build --verified -O3 --lto full --opt-report src/main.dm -o bin/app",
      summary:
        "Compiles natively via LLVM 23 (default `-O2`, 6 targets). With `--verified`, blocks codegen on failed proofs and injects `@llvm.assume`, `range(...)`, and `willreturn`.",
      chapterSlug: "llvm-proof-optimization"
    },
    {
      cmd: "dm run",
      usage: "dm run <file.dm> [-O0..-O3|-Ofast] [--verified] [--c-src <f.c>] [-L <dir>] [-l <lib>] [-- <args>...]",
      example: "dm run --verified src/main.dm -- --verbose",
      summary:
        "Compiles natively (default `-O1` for fast iteration) and immediately runs the binary, forwarding CLI arguments after `--`.",
      chapterSlug: "install-and-tour"
    },
    {
      cmd: "dm bench",
      usage: "dm bench <file.dm> [--name <bench> | --filter <bench>] [--levels O0,O1,O2,O3,Ofast] [--runs <k>] [--verified] [--opt-report]",
      example: "dm bench --name sort --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm",
      summary:
        "Enables `#[cfg(bench)]` (and optionally `#[cfg(bench = \"name\")]`), compiles optimization tiers in parallel, averages `--runs k` executions, and prints speedup, binary size, and IR line counts.",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm audit",
      usage: "dm audit <file.dm> [--strict-ffi] [--json]",
      example: "dm audit --strict-ffi std/os/ffi.dm --json",
      summary:
        "Audits the Trusted Computing Base (TCB): classifies `extern_spec` symbols (in-process vs sandboxed, with allocator metadata), `trusted` functions/blocks, and SHA-256 `specs.lock` hashes (`--strict-ffi` rejects public non-`trusted` functions exposing `RawPtr`).",
      chapterSlug: "c-ffi-and-audit"
    },
    {
      cmd: "dm test",
      usage: "dm test [path] [--filter <pattern>] [-O0..-O3] [--opt-report]",
      example: "dm test tests/ --filter math -O2",
      summary:
        "Recursively discovers and natively runs all `*_test.dm` and `*_spec.dm` suites (RSpec BDD, factories, zero-overhead mocks) with `#[cfg(test)]` enabled.",
      chapterSlug: "testing-bdd-factories-mocks"
    },
    {
      cmd: "dm fmt",
      usage: "dm fmt <file.dm>... [--check]",
      example: "dm fmt --check src/main.dm",
      summary:
        "Formats `.dm` sources into canonical 2-space Ruby style while preserving comments and strings (`--check` fails CI on diffs).",
      chapterSlug: "tooling-bench-fmt-lsp"
    },
    {
      cmd: "dm lsp",
      usage: "dm lsp",
      example: "dm lsp",
      summary:
        "Starts the zero-dependency JSON-RPC 2.0 Language Server for Antigravity IDE and VS Code (live MVS diagnostics, contract hover, completions, go-to-definition).",
      chapterSlug: "tooling-bench-fmt-lsp"
    }
  ],

  parts: [
    {
      id: "bloque-0",
      title: "Block 0 · Getting Started & Tour",
      subtitle: "Philosophy, setup, a 15-minute tour, and mental-model bridges from Rust, Go, Ruby, TypeScript, and C++."
    },
    {
      id: "bloque-1",
      title: "Block 1 · Language Fundamentals",
      subtitle: "Syntax, numeric types, Ruby ranges, exhaustive matching, zero-GC blocks, and your first CLI project."
    },
    {
      id: "bloque-2",
      title: "Block 2 · Data, Errors & Abstraction",
      subtitle: "Structs, ADTs, Option/Result/try, COW+SSO Strings vs StrView, generics, traits, extend, #[derive], and #[cfg]."
    },
    {
      id: "bloque-3",
      title: "Block 3 · 5-Layer MVS Memory Safety",
      subtitle: "Zero-GC, zero-<'a> memory: mut/take/uses, second-class views, lexical regions, Pool[T]/Handle[T], RAII, and no_alloc."
    },
    {
      id: "bloque-4",
      title: "Block 4 · Concurrency, Systems, SIMD & FFI",
      subtitle: "Structured task_scope, std.sync.*, low-level bits/MMIO, native SIMD + dispatch cpu, C FFI + dm audit, and cross-compilation."
    },
    {
      id: "bloque-5",
      title: "Block 5 · Verification, LLVM 23 & GPU/ML",
      subtitle: "Native formal verification (LIA/arrays/loops/proofs/specs.lock), proof-guided LLVM 23 optimization, and vendor-neutral GPU + FP8/FP4."
    },
    {
      id: "bloque-6",
      title: "Block 6 · Mastering the Standard Library",
      subtitle: "Domain-by-domain narrative guides showing how Demantoid's 65 std/ modules compose in real software."
    },
    {
      id: "bloque-7",
      title: "Block 7 · Testing, Tooling & Cookbook",
      subtitle: "RSpec BDD + factories + zero-overhead mocks, dm bench/fmt/lsp/CI, and practical cookbook recipes."
    }
  ],

  chapters: [].concat(
    window.DEMANTOID_BLOCK0_EN || [],
    window.DEMANTOID_BLOCK1_EN || [],
    window.DEMANTOID_BLOCK2_EN || [],
    window.DEMANTOID_BLOCK3_EN || [],
    window.DEMANTOID_BLOCK4_EN || [],
    window.DEMANTOID_BLOCK5_EN || [],
    window.DEMANTOID_BLOCK6_EN || [],
    window.DEMANTOID_BLOCK7_EN || []
  )
};
