// Demantoid Documentation — Part I: Fundamentals (Chapters 1, 2, 3)
// Loaded before website/data/en/guide.js

window.DEMANTOID_CHAPTERS_P1_EN = [
  // ===========================================================================
  // CHAPTER 1: INTRODUCTION, INSTALLATION, MODULES AND `dm` CLI
  // ===========================================================================
  {
    slug: "introduccion",
    part: "fundamentos",
    number: 1,
    title: "Introduction, Installation, Modules, and the `dm` CLI",
    shortTitle: "Introduction & CLI",
    level: "Beginner",
    readMinutes: 14,
    cardSummary:
      "Core design pillars, compiler setup, project layout, module imports, and all 11 dm CLI commands.",
    summary:
      "Philosophy and the five pillars of Demantoid, building and installing the `dm` compiler, project anatomy, the module system (`module`, `import`, `as`, `pub`), and a comprehensive reference of all 11 CLI commands with real outputs.",
    badges: ["LLVM 23", "MVS", "Modules", "CLI dm"],
    sections: [
      {
        id: "filosofia-pilares",
        title: "Philosophy and the Five Pillars of Demantoid",
        blocks: [
          {
            type: "p",
            text: "**Demantoid** is a systems programming language compiled to native machine code (**x86, x86-64, ARM32, ARM64, RISC-V 64, and Wasm32** via **LLVM 23**), designed to eliminate the false dichotomy between writing readable code and building mathematically reliable high-performance systems."
          },
          {
            type: "p",
            text: "While scripting languages trade predictable latency for ergonomics, and traditional systems languages impose lifetime annotations (`<'a>`) or leave invariant correctness to manual testing, Demantoid integrates **five orthogonal pillars** into a single binary:"
          },
          {
            type: "table",
            caption: "The five architectural pillars of Demantoid",
            headers: ["Pillar", "What it delivers in practice", "Where to dive deeper"],
            rows: [
              [
                "**1. Ruby + TypeScript Ergonomics**",
                "Clean `def ... end` blocks, `=` shorthand, `@field` access, `\"#{expr}\"` interpolation, `?` predicates, `!` mutators, Ruby-style ranges (`..` / `...`), `case`/`match`, `|>`, `with`, `{ a, b } = s` destructuring, zero-GC inlined blocks (`do |x|`, `it`, `&:method`), and automatic `Option[T]` narrowing.",
                "[Ch. 2](#guide/sintaxis-ergonomia) & [Ch. 3](#guide/tipos-option-result)"
              ],
              [
                "**2. 5-Layer Deterministic MVS Memory**",
                "Zero Garbage Collector and zero `<'a>` lifetimes. Value ownership and exclusive `mut` (Layer 1), second-class views `StrView`/`Bytes`/`view struct` (Layer 2), lexical regions `region do |arena|` (Layer 3), cycle-free generational `Pool[T]` + `Handle[T]` (Layer 4), structured concurrency `task_scope` (Layer 5), LIFO RAII (`impl Drop` / `defer`), and bare-metal `no_alloc` mode.",
                "[Ch. 5](#guide/memoria-mvs-no-alloc)"
              ],
              [
                "**3. Native Formal Verifier (0 deps)**",
                "Pure-Rust mathematical engine built into `demantoid-verify` (no Z3 or external solvers): exact LIA + Gomory cuts (GMI), bitwise `&`/`|`/`^`/`<<`/`>>`, McCarthy ROW arrays, ADTs, `while` loops with `invariant`/`decreases`/`forall`, concrete counterexamples, and SHA-256 `specs.lock` anti-spec-gaming enforcement. Proves **319+ theorems** across 44 `std/` modules.",
                "[Ch. 6](#guide/verificacion-formal)"
              ],
              [
                "**4. Proof-Guided LLVM 23 Optimization**",
                "Every proven contract (`requires`, `where`, `ensures`, `invariant`, `total`), every MVS guarantee (disjoint `mut`), and `no_alloc` lowers 100% soundly to `@llvm.assume`, `range(iN lo, hi)`, `willreturn`, `noalias`, `nofree`, `nsw`/`nuw`, SIMD, and auto-parallelization across 6 architectures.",
                "[Ch. 7](#guide/optimizacion-llvm)"
              ],
              [
                "**5. First-Class C FFI & Auditable TCB**",
                "Exact `#[repr(C)]` layouts, `extern_spec(\"lib\", link: \"...\")` with idiomatic `as \"c_sym\"` aliases, free `\\0`-terminated `String` (`String.as_cstr -> ffi.CStr`), mandatory isolation inside `trusted(reason: \"...\")`, and full JSON TCB auditing with `dm audit`.",
                "[Ch. 8](#guide/c-ffi-auditoria)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Why \"Demantoid\"?",
            text: "Demantoid is the rarest and most brilliant emerald-green variety of andradite garnet, renowned for having higher optical dispersion than even diamond. The language embraces that metaphor: crystal clarity when reading code and uncompromising mathematical rigor beneath the surface."
          }
        ]
      },
      {
        id: "instalacion-requisitos",
        title: "Installation, Prerequisites, and Environment Setup",
        blocks: [
          {
            type: "p",
            text: "The `dm` compiler, its formal verifier, and the `crates/demantoid-rt` runtime are written entirely in Rust; to emit native machine code, it invokes the **LLVM 23** toolchain (`clang`, `opt`, `llc`) and links against the static library `libdemantoid_rt.a`."
          },
          {
            type: "table",
            caption: "System prerequisites",
            headers: ["Component", "Requirement", "What it is used for"],
            rows: [
              ["**Rust Toolchain**", "`rustc` and `cargo` (recent stable)", "Building the `dm` compiler workspace and running `cargo test --workspace`."],
              ["**LLVM 23 / Clang**", "`clang`, `opt`, `llc` on `PATH`", "IR optimization, native compilation (`dm build`, `dm run`, `dm bench`, `dm test`), and cross-compilation."],
              ["**Optional C Libraries**", "`libm` (standard), `libssl`/`libcrypto` (OpenSSL), `libsqlite3`", "Auto-linked **only** if your program imports modules such as `std.net.tls` or `std.data.sqlite`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Release build, verification, and adding to PATH",
            code: "# 1. Build the optimized `dm` binary and pure-Rust runtime\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# 2. (Recommended) Run the full workspace test suite\n#    Covers unit tests, LSP, 63 std/ modules, 319+ native theorems, and E2E\ncargo test --workspace\n\n# 3. Check version and available subcommands\n./target/release/dm --version\n./target/release/dm --help\n\n# 4. Install into ~/.local/bin (or symlink for development)\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\n\n# 5. Verify `dm` responds from any directory\nwhich dm && dm --version"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Automatic discovery of `std/` and `libdemantoid_rt.a`",
            text: "You do not need environment variables to run `dm`: the compiler automatically locates `std/` and the pure-Rust runtime `libdemantoid_rt.a` (`crates/demantoid-rt`) by walking up from the current working directory and, if not found there, walking up from the path of the `dm` executable itself (even through symlinks)."
          }
        ]
      },
      {
        id: "anatomia-proyecto-modulos",
        title: "Project Anatomy, Modules, `import`, `as` Aliases, and `pub` Visibility",
        blocks: [
          {
            type: "p",
            text: "The `dm init <dir>` command scaffolds a project ready to compile, test, and formally verify from minute one:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Creating a project with `dm init`",
            code: "$ dm init hello_demantoid\nCREATED hello_demantoid/demantoid.toml\nCREATED hello_demantoid/src/main.dm\nCREATED hello_demantoid/tests/main_test.dm\nCREATED hello_demantoid/specs/.keep\nInitialized Demantoid project `hello_demantoid` in hello_demantoid"
          },
          {
            type: "table",
            caption: "Standard Demantoid project layout",
            headers: ["Path", "Responsibility"],
            rows: [
              ["`demantoid.toml`", "Package manifest (`[package]` with `name`, `version`, `edition = \"2026\"`) and verification policy (`[verify]` with `verify_gate = true` and `specs_lock = \"specs/specs.lock\"`)."],
              ["`src/main.dm`", "Executable entry point (`def main` or `def main -> Int64`) and your project's modules."],
              ["`tests/*_test.dm`", "Test suites automatically discovered by `dm test` using assertions from `std.test`."],
              ["`specs/`", "Directory for `specs.lock` (SHA-256 contract fingerprint) and optional VIR certificates (`--emit-cert`)."]
            ]
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml generated by `dm init`",
            code: "[package]\nname = \"hello_demantoid\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\""
          },
          {
            type: "h3",
            text: "Module System, Directives, `import ... as`, and `pub` Visibility"
          },
          {
            type: "p",
            text: "Every `.dm` file is a compilation unit organized into three clean zones at the top:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Optional `module ModuleName` header:** names the module in PascalCase (for example `module Billing`). You can also group code internally with nested `module Internal ... end` blocks.",
              "**File directives:** `no_alloc` (forbids heap allocation across the entire module), `import <path> [as <alias>]` (loads `std.*` modules or local files relative to the current file), and `using <ExtModule>` (activates lexical `extend` extensions).",
              "**Declarations with explicit visibility:** by default, every function, `struct`, `enum`, `trait`, `type`, and `const` is **module-private**. Prefix it with `pub` (`pub def`, `pub struct`, `pub enum`, `pub const`, `pub type`, `pub trait`) to expose it to external importers."
            ]
          },
          {
            type: "p",
            text: "When you import a module such as `import std.data.json`, its default alias is the final path segment (`json`), letting you call its public functions via **qualified calls** (`json.parse(...)`). If two modules share the same final segment or you prefer a shorter prefix, rename it with `as` (`import std.data.json as js` → `js.parse(...)`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "src/main.dm — Modules, `import`, `as` aliases, `pub`, and verification",
            code: "module HelloDemantoid\nimport std.os.time\nimport std.data.json as js\n\n# Module-private constant (no `pub`)\nconst DAILY_LIMIT: Int64 = 1_000_000\n\n# Public, formally verified function\npub verified total def safe_add(a: Int64, b: Int64) -> res: Int64\n  requires 0 <= a <= DAILY_LIMIT\n  requires 0 <= b <= DAILY_LIMIT\n  ensures  res == a + b && res >= a\n\n  a + b\nend\n\n# Private helper with default parameter\ndef greet(name: StrView, times: Int64 = 1)\n  times.times do |i|\n    puts \"[#{i + 1}] Hello, #{name}!\"\n  end\nend\n\ndef main -> Int64\n  greet(\"Demantoid\", times: 2)\n  total = safe_add(1_500, 2_700)\n\n  # Using `extend Int64` imported from `std.os.time`\n  pause = 250.ms\n\n  # Qualified call using the `js` alias for `std.data.json`\n  valid = js.valid?(\"{\\\"ok\\\":true}\")\n  puts \"total=#{total} pause=#{pause.humanize} json_ok=#{valid}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Always prefer qualified calls (`json.parse`, `math.gcd`, `iter.range_iter`)",
            text: "Qualified calls make each function's origin module explicit, prevent name collisions across `std.*`, and allow the compiler and the `dm lsp` server to resolve symbols with complete precision."
          }
        ]
      },
      {
        id: "referencia-cli-dm",
        title: "Comprehensive Reference of All 11 `dm` Commands",
        blocks: [
          {
            type: "p",
            text: "The entire development lifecycle — scaffolding, parsing, type/MVS checking, formal verification, cross-compilation, execution, benchmarking, TCB auditing, testing, formatting, and LSP — lives in a single `dm` binary:"
          },
          {
            type: "table",
            caption: "All 11 `dm` commands and their key flags (source: `crates/demantoid-cli/src/main.rs`)",
            headers: ["Command", "Key flags & options", "Default level / Purpose"],
            rows: [
              ["`dm init <dir>`", "*(no flags; takes a single directory)*", "Creates `demantoid.toml`, `src/main.dm`, `tests/main_test.dm`, and `specs/.keep`."],
              ["`dm parse <f.dm>...`", "Accepts multiple `.dm` files", "Lexes and parses, printing an AST summary and counts of `verified`/`total`/`trusted` functions and contracts."],
              ["`dm check <f.dm>...`", "Accepts multiple `.dm` files", "Resolves `import`s and checks types, MVS, second-class views, traits, exhaustive `match`, and `no_alloc`."],
              ["`dm verify <f.dm>`", "`--emit-cert <dir>`, `--lock-specs <f>`, `--check-lock <f>`", "Proves contracts with the native pure-Rust verifier and checks `specs.lock` before running the solver."],
              ["`dm build <f.dm>`", "`-o <out>`, `--target x86_64|x86|arm64|arm32|riscv64|wasm32`, `-O0..-O3|-Os|-Oz|-Ofast`, `--opt-level <lvl>`, `--verified`, `--cpu <cpu>`, `--features <+f1,+f2>`, `--lto none|thin|full`, `--fast-math`, `--auto-parallel`/`--no-auto-parallel`, `--par-threshold <n>`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`, `--emit-llvm <f.ll>`, `--emit-llvm-unopt <f.ll>`, `--emit-bc <f.bc>`, `--emit-asm <f.s>`, `-l <lib>`, `-L <dir>`, `--c-src <f.c>`", "Default **`-O2`**. Compiles to a native binary (or `.o`/`.s`/`.ll`/`.bc`) via LLVM 23."],
              ["`dm run <f.dm>`", "Same optimization, emission, and C-linking flags as `dm build`, plus `--verified` and `-- <args>...`", "Default **`-O1`**. Compiles to a temporary binary, runs it with `<args>...`, and cleans up afterward."],
              ["`dm bench <f.dm>`", "`--name <bench>` / `--filter <bench>` / `--bench=<name>`, `--levels <O0,O1,O2,O3,Ofast>`, `--runs <k>`, `--cpu <cpu>`, `--features <+f1,...>`, `--verified`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`, `-l`/`-L`/`--c-src`, `-- <args>...`", "Enables `#[cfg(bench)]` (and optionally `#[cfg(bench = \"name\")]`), compiles all requested levels in parallel, and benchmarks their sequential execution averaged over `k` runs."],
              ["`dm audit <f.dm>`", "`--json`", "Lists the entire TCB (`trusted`, `extern_spec`, linked libraries) and the SHA-256 specification hash."],
              ["`dm test [path]`", "Optimization flags (`-O0..-O3|-Os|-Oz|-Ofast`, `--opt-level`, `--cpu`, `--features`, `--lto`, `--fast-math`, `--auto-parallel`/`--no-auto-parallel`, `--par-threshold`, `--runtime-contracts`/`--no-runtime-contracts`, `--opt-report`)", "Default **`-O1`**. Recursively discovers `*_test.dm` files and runs them natively."],
              ["`dm fmt <f.dm>...`", "`--check`", "Canonical 2-space Ruby-style formatter. With `--check`, exits non-zero if any diff is found."],
              ["`dm lsp`", "*(stdio JSON-RPC 2.0 server)*", "Provides live diagnostics, contract hovers, completions, and go-to-definition to editors."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Real outputs from `dm parse`, `dm check`, `dm verify`, and daily workflow",
            code: "# 1. Inspect AST and contract counts\n$ dm parse src/main.dm\nOK  src/main.dm\n    module=HelloDemantoid | structs=0 view_structs=0 enums=0 traits=0 impls=0 | fns=3 (verified=1 total=1 trusted=0) contracts=3\n\n# 2. Check types, imports, MVS, and views\n$ dm check src/main.dm\nOK  src/main.dm (module=HelloDemantoid, imports=6, structs=23, traits=10, fns=86)\n\n# 3. Mathematically prove contracts and pin specs.lock\n$ dm verify src/main.dm --lock-specs specs/specs.lock\nLOCKED specs.lock -> specs/specs.lock (sha256:...)\nVERIFIED src/main.dm (module=HelloDemantoid, theorems=1/1, verifier=PASS, tcb_entries=0)\n\n# 4. Recommended daily workflow before commit / release\ndm fmt --check src/main.dm\ndm check src/main.dm\ndm verify src/main.dm --check-lock specs/specs.lock\ndm audit src/main.dm --json\ndm test\ndm build --verified -O3 --opt-report src/main.dm -o bin/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "The iron rule of `--verified` and automatic runtime contract elision",
            text: "When you run `dm build --verified` or `dm run --verified`, the compiler **refuses to emit a binary** if any theorem fails (`BUILD ABORTED`). Furthermore, at `-O2`, `-O3`, `-Ofast`, `-Os`, and `-Oz`, passing `--verified` automatically strips redundant runtime checks and enables full `@llvm.assume` and `range(...)` injection, unless you explicitly opt to keep them with `--runtime-contracts`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which command prevents generating a native binary if any mathematical proof in the module fails?",
        options: [
          "`dm parse --strict src/main.dm`",
          "`dm build --verified src/main.dm -o app`",
          "`dm fmt --check src/main.dm`",
          "`dm audit --json src/main.dm`"
        ],
        answerIndex: 1,
        explanation:
          "`dm build --verified` (and `dm run --verified`) runs `demantoid-verify` first and aborts compilation if any contract obligation cannot be proven."
      },
      {
        question: "Which external dependencies does `dm verify` require to prove formal contracts?",
        options: [
          "Z3 and CVC5 installed on the system",
          "A Docker container running Coq or Lean",
          "None: the formal verifier is implemented in pure Rust with 0 external dependencies",
          "A network connection to a remote proving service"
        ],
        answerIndex: 2,
        explanation:
          "`demantoid-verify` is a native pure-Rust formal verifier with zero external dependencies: it combines exact LIA with GMI cuts, bitwise reasoning, ROW arrays, ADTs, and counterexample generation."
      },
      {
        question: "In a Demantoid module, what visibility does `def helper(x: Int64) -> Int64` have, and how do you import `std.data.json` under a short alias?",
        options: [
          "Public by default; aliases use `from std.data.json import js`",
          "Module-private unless prefixed with `pub`; aliases use `import std.data.json as js`",
          "Private only inside `no_alloc`; aliases do not exist",
          "Requires writing `export helper` at the bottom of the file"
        ],
        answerIndex: 1,
        explanation:
          "In Demantoid all declarations are private by default and require `pub` to be exported. Imports support renaming via `as`, e.g., `import std.data.json as js`."
      },
      {
        question: "What default optimization levels do `dm build` and `dm run` use, respectively?",
        options: [
          "`-O0` for both",
          "`dm build` uses `-O3` and `dm run` uses `-O0`",
          "`dm build` uses `-O2` and `dm run` uses `-O1`",
          "Both require passing `-O` explicitly"
        ],
        answerIndex: 2,
        explanation:
          "`dm build` compiles at `-O2` by default to produce optimized binaries, while `dm run` (and `dm test`) default to `-O1` to prioritize fast edit-compile-run cycles."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2: COMPLETE SYNTAX, OPERATORS, RANGES, CONTROL FLOW, AND BLOCKS
  // ===========================================================================
  {
    slug: "sintaxis-ergonomia",
    part: "fundamentos",
    number: 2,
    title: "Complete Syntax, Operators, Ranges, Control Flow, and Blocks",
    shortTitle: "Syntax & Blocks",
    level: "Beginner",
    readMinutes: 18,
    cardSummary:
      "Variables, literals, operator precedence, Ruby-style inclusive and exclusive ranges, control flow, and zero-GC blocks.",
    summary:
      "Complete reference for variables, `const`, all literals (decimal, hex, binary, octal, scientific, raw strings, interpolation, chars, symbols, tuples, arrays, and maps), full operator precedence table, Ruby-style ranges (`..`/`..=`/`...`), control flow, Ruby+TS sugar, and zero-GC inlined blocks.",
    badges: ["Ruby + TS", "Operators", "Ranges", "Blocks"],
    sections: [
      {
        id: "variables-constantes-literales",
        title: "Variables, Mutability, `const` Constants, and All Literals",
        blocks: [
          {
            type: "p",
            text: "Local variables are declared directly by assignment (`x = 10`, with type inference) or with an explicit type annotation (`x: UInt32 = 10_u32`). Local variables may be reassigned freely within their scope, whereas function parameters are **immutable borrows by default** unless annotated with `mut`. Compile-time constants use `const NAME: Type = expr` (and can be referenced in `FixedArray[T, N]` lengths and formal contracts)."
          },
          {
            type: "table",
            caption: "Complete catalog of language literals (`crates/demantoid-lexer/src/lib.rs`)",
            headers: ["Category", "Valid examples", "Default type / Lexical rules"],
            rows: [
              ["**Decimal integers**", "`0`, `42`, `10_000`, `1_000_000_i64`", "Infers `Int64`. Underscores `_` are allowed as readability separators."],
              ["**Hexadecimal integers**", "`0xFF_u8`, `0xDEAD_BEEF_u32`, `0X1A2B`", "`0x` / `0X` prefix. Requires at least one hex digit after the prefix."],
              ["**Binary integers**", "`0b1010_1100_u8`, `0B1111_0000_u64`", "`0b` / `0B` prefix. Only digits `0` and `1` (other digits cause a lexer error)."],
              ["**Octal integers**", "`0o755_u32`, `0o644`, `0O12`", "`0o` / `0O` prefix. Only digits `0..7` (`8`/`9` cause a lexer error)."],
              ["**Numeric suffixes**", "`_i8`, `_i16`, `_i32`, `_i64`, `_i128`, `_u8`, `_u16`, `_u32`, `_u64`, `_u128`, `_f16`, `_bf16`, `_f32`, `_f64`", "Fix the exact width and signedness of a literal (including 128-bit integers and half-precision `Float16`/`BFloat16`) unambiguously."],
              ["**Floats & scientific notation**", "`3.14`, `1.5_f16`, `2.0_bf16`, `1.0_f32`, `1e10`, `1.5e-3_f64`, `2E+4_f64`", "Infers `Float64`. Supports `half` (`_f16`), `bfloat` (`_bf16`), `float` (`_f32`), and `double` (`_f64`)."],
              ["**Characters (`Char`)**", "`'a'`, `'é'`, `'\\n'`, `'\\r'`, `'\\t'`, `'\\0'`, `'\\\\'`, `'\\''`, `'\\\"'`, `'\\x41'`", "4-byte Unicode scalar value. `\\xNN` requires exactly two hex digits; `''` is an error."],
              ["**Interpolated strings**", "`\"Hello, #{name}! total=#{a + b}\"`", "Arbitrary `#{expr}` interpolation (even nested). Escapes: `\\n`, `\\r`, `\\t`, `\\0`, `\\\\`, `\\\"`, `\\#`, `\\xNN`."],
              ["**Raw strings**", "`r\"^\\d{4}-\\d{2}-\\d{2}$\"`, `r#\"said \"#{no_interp}\"\"#`, `r##\"contains \"#\"##`", "No escapes or interpolation. Add outer `#` delimiters to embed `\"` or `\"#` without escaping."],
              ["**Booleans & absence**", "`true`, `false`, `nil`", "`Bool` and the `None` literal for any `Option[T]` / `T?`."],
              ["**Lexical symbols**", "`:ok`, `:info`, `:clear!`, `&:size`", "Used in `delegate :info, :warn to: @logger` and symbol-to-proc `&:method`."],
              ["**Compounds**", "Tuple `(1, \"ok\", true)`, Array `[1, 2, 3]`, Map `{ \"k\" => 1 }`", "Map literals use `=>`; tuples destructure with `a, b = expr` or `(a, b) = expr`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "all_literals.dm",
            code: "module AllLiterals\n\nconst MAX_CONNECTIONS: Int64 = 4_096\nconst LOW_MASK: UInt8        = 0x0F_u8\n\ndef demo_literals\n  # Integers in all 4 bases with explicit suffixes\n  users: Int64   = 10_000\n  mask: UInt8    = 0xFF_u8\n  flags: UInt64  = 0b1010_1100_0001_u64\n  perms: UInt32  = 0o755_u32\n\n  # Floating-point and scientific notation\n  pi: Float64      = 3.1415926535_f64\n  epsilon: Float64 = 1.5e-6_f64\n  scale: Float32   = 2.5_f32\n\n  # Characters and escapes\n  letter: Char  = 'A'\n  hex_a: Char   = '\\x41'       # Equivalent to 'A'\n  newline: Char = '\\n'\n\n  # Interpolated strings and raw strings\n  name    = \"Ada\"\n  summary = \"User=#{name}, total=#{users + 1}, literal=\\#{not_eval}\"\n  regex   = r\"^\\d{4}-\\d{2}-\\d{2}$\"\n  quote   = r#\"She said: \"#{also_not_interpolated}\"\"#\n\n  # Tuples, arrays, and maps\n  point: (Int64, Int64, StrView) = (10, 20, \"origin\")\n  x, y, label = point\n  numbers = [1, 2, 3, 5, 8]\n  codes   = { \"ok\" => 200, \"created\" => 201, \"not_found\" => 404 }\n\n  puts \"#{summary} | #{regex} | #{quote} | #{label}=(#{x},#{y})\"\n  puts \"mask=#{mask & LOW_MASK} flags=#{flags} perm=#{perms} eps=#{epsilon} pi=#{pi} f32=#{scale} ch=#{letter}/#{hex_a}#{newline}n=#{numbers.size} ok=#{codes.size}\"\nend"
          }
        ]
      },
      {
        id: "operadores-precedencia",
        title: "Complete Operator Precedence and Associativity Table",
        blocks: [
          {
            type: "p",
            text: "Demantoid's expression parser uses a **Pratt parser** (`crates/demantoid-parser/src/lib.rs`) with clean, unambiguous precedence. The table below lists **every operator in the language** from **highest to lowest precedence** (Level 1 binds tightest; Level 18 is outermost):"
          },
          {
            type: "table",
            caption: "Exact precedence and associativity of all Demantoid operators",
            headers: ["Level", "Operators / Forms", "Associativity", "Notes & semantics"],
            rows: [
              ["**1 (Highest)**", "`.field`, `.m()`, `?.`, `&.m`, `[i]`, `(args)`, `::Item`, `with { ... }`, `do |x| ... end`, `{ ... }`", "Left", "Field/method access, safe navigation on `Option`, calls, slicing, functional update, and inline blocks."],
              ["**2**", "`!`, `-` (unary), `try`, `take`, `mut`, prefix ranges `..b` / `..=b` / `...b`", "Right (prefix)", "`try` propagates `Err(e)` with RAII/`defer`; `take` transfers ownership; **there is NO `~`**."],
              ["**3**", "`*`, `/`, `%`", "Left", "Multiplication, division, and remainder (in `verified`, `/` and `%` emit a `DivSafe` obligation)."],
              ["**4**", "`+`, `-`", "Left", "Arithmetic addition and subtraction."],
              ["**5**", "`<<`, `>>`", "Left", "Bit shifts; `<<` also appends in-place to `mut String` (`s << \"txt\"`)."],
              ["**6**", "`&`", "Left", "Bitwise AND (natively verified across all integer widths)."],
              ["**7**", "`^`", "Left", "Bitwise XOR (also the canonical way to invert bits with a width mask)."],
              ["**8**", "`|`", "Left", "Bitwise OR."],
              ["**9**", "`..`, `..=`, `...` (and postfix open `a..`)", "Non-associative", "Inclusive (`..`, `..=`) and exclusive (`...`) ranges. Higher precedence than `in` and `==`."],
              ["**10**", "`==`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`, `!in`", "Chainable / Left", "Chained comparisons: `0 <= x <= 8` desugars to `(0 <= x) && (x <= 8)`. `x not in s` and `x !in s` equal `!(x in s)`."],
              ["**11**", "`&&`", "Left", "Short-circuit logical AND (propagating `Option` narrowing to the right-hand side)."],
              ["**12**", "`||`", "Left", "Short-circuit logical OR."],
              ["**13**", "`??`", "Right", "Lazy coalescing on `Option[T]` (`a ?? b ?? fallback` evaluates the right-hand side only on `None`)."],
              ["**14**", "`cond ? then_expr : else_expr`", "Right", "Ternary operator (lowers to an `if ... else ... end` expression)."],
              ["**15**", "`|>`", "Left", "Pipeline: `x |> f(1) |> g` desugars to `g(f(x, 1))`. Allows newlines before `|>`."],
              ["**16**", "`==>`", "Right", "Logical implication (`P ==> Q`, equivalent to `!P || Q`) for `requires`/`ensures`/`invariant` contracts."],
              ["**17**", "`or return`, `or next`, `or break`, `or do ... end`, `or expr`", "Left", "Control-flow fallback on `Option[T]` and `Result[T, E]`."],
              ["**18 (Lowest)**", "`=`, `+=`, `-=`, `*=`, `/=`, `??=`", "Right", "Simple assignment, compound assignment, and lazy coalescing assignment (`cache ??= compute()`)."]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "There is no unary `~` operator — use explicit width-matched XOR masks",
            text: "Demantoid **does not have** a unary `~` bitwise-NOT operator (avoiding silent integer-promotion bugs when inverting constants). Always invert bits with XOR (`^`) and an explicit mask matching the type width: **`UInt8`:** `x ^ 0xFF_u8` · **`UInt16`:** `x ^ 0xFFFF_u16` · **`UInt32`:** `x ^ 0xFFFFFFFF_u32` · **`UInt64`:** `x ^ 0xFFFFFFFFFFFFFFFF_u64`. All operators `&`, `|`, `^`, `<<`, and `>>` are natively supported and proven by `dm verify`."
          },
          {
            type: "code",
            lang: "dm",
            title: "operators_in_action.dm",
            code: "module OperatorsInAction\n\ndef double(x: Int64) -> Int64 = x * 2\ndef add_k(x: Int64, k: Int64) -> Int64 = x + k\n\n# Bitwise arithmetic + implication `==>` proven natively by `dm verify`\nverified total def invert_and_mask(x: UInt32, bits: UInt32) -> res: UInt32\n  requires 0_u32 <= x <= 255_u32\n  ensures  res <= 255_u32\n  ensures  (bits == 0_u32 ==> res == (x ^ 0xFF_u32))\n\n  # Bitwise inversion without `~`: XOR with an explicit width mask\n  inverted: UInt32 = (x ^ 0xFF_u32) & 0xFF_u32\n  (inverted | (bits & 0xFF_u32)) & 0xFF_u32\nend\n\ndef demo_operators(mut cache: Int64?, port: Int64)\n  # Chained comparisons and membership (`in`, `not in`, `!in`)\n  valid_port   = 1024 <= port <= 65_535\n  not_reserved = port not in (3306, 5432, 6379) && port !in (8080, 8443)\n  in_text      = \"llvm\" in \"demantoid-llvm-23\"\n\n  # Coalescing `??` and lazy coalescing assignment `??=`\n  cache ??= 40\n  base = cache ?? 0\n\n  # Multi-line pipeline `|>` (inserts LHS as the 1st argument)\n  result = base\n    |> double\n    |> add_k(2)    # add_k(double(40), 2) => 82\n\n  puts \"valid=#{valid_port} free=#{not_reserved} txt=#{in_text} res=#{result}\"\nend"
          }
        ]
      },
      {
        id: "rangos-estilo-ruby",
        title: "Exhaustive Guide to Ruby-Style Ranges (`..`, `..=`, `...`)",
        blocks: [
          {
            type: "p",
            text: "Demantoid adopts Ruby's range semantics **100% consistently** everywhere in the language: `for ... in` loops, the `in` membership operator, `when` arms of `case`/`match`, string/array slicing, and formal `forall` quantifiers."
          },
          {
            type: "table",
            caption: "All range forms in Demantoid",
            headers: ["Syntax", "Mathematical interval", "Semantics", "Usage examples"],
            rows: [
              ["`a..b`", "`[a, b]`", "**Inclusive** (includes both endpoints `a` and `b`)", "`for i in 1..10`, `x in 0..100`, `when 3..5`"],
              ["`a..=b`", "`[a, b]`", "**Explicitly inclusive** (more explicit synonym for `a..b`)", "`when 6..=8`, `x in 1..=12`, `s[0..=3]`"],
              ["`a...b`", "`[a, b)`", "**Exclusive / half-open** (includes `a`, **excludes `b`**)", "`for i in 0...arr.size`, `when 9...12`, `forall k in 0...i:`"],
              ["`a..`", "`[a, ∞)`", "**Right-open** (from `a` to the end)", "Slicing `text[4..]` or trailing sub-range of a collection"],
              ["`..b` / `..=b`", "`(-∞, b]`", "**Left-open, inclusive at `b`**", "Slicing from the start including index `b`: `arr[..2]`"],
              ["`...b`", "`(-∞, b)`", "**Left-open, exclusive at `b`**", "Slicing the first `b` elements: `arr[...4]`"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "ranges_usage.dm — `for`, `in`, `match`, slicing, and `forall`",
            code: "module RangesUsage\n\ndef classify_grade(n: Int64) -> StrView\n  case n\n  when 0...50  then \"failing\"       # 0..49\n  when 50..69  then \"passing\"       # 50..69\n  when 70..=89 then \"good\"          # 70..89\n  when 90..100 then \"excellent\"\n  when _       then \"out of range\"\n  end\nend\n\ndef demo_ranges\n  # 1. Inclusive vs exclusive `for`\n  sum_inc = 0\n  for i in 1..5      # 1, 2, 3, 4, 5\n    sum_inc += i\n  end\n\n  data = [10, 20, 30, 40]\n  sum_exc = 0\n  for idx in 0...data.size   # 0, 1, 2, 3 (never touches data[4])\n    sum_exc += data[idx]\n  end\n\n  # 2. Membership and open/closed slicing\n  inside = 75 in 0..100\n  word   = \"Demantoid\"\n  prefix = word[...3]        # first 3 bytes\n  suffix = word[3..]         # from index 3 to the end\n\n  puts \"inc=#{sum_inc} exc=#{sum_exc} inside=#{inside} #{prefix}|#{suffix} #{classify_grade(95)}\"\nend\n\n# 3. In formal verification: `0...i` (exclusive) is the right pattern for scanned prefixes\nverified total def all_active?(arr: FixedArray[Bool, 4]) -> Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0...i: arr[k]\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend"
          },
          {
            type: "p",
            text: "**Why does a single missing dot (`0..i` instead of `0...i`) break an invariant?** Upon entering the loop with `i = 0`, the exclusive range `0...0` is empty (vacuously true: no element has been inspected yet). By contrast, the inclusive range `0..0` contains index `0` and demands that `arr[0]` already be `true` before the loop has even read it:"
          },
          {
            type: "compare",
            leftTitle: "off_by_one_forall.dm (bug: inclusive `0..i`)",
            leftLang: "dm",
            leftCode: "verified total def scan_all(arr: FixedArray[Bool, 4]) -> Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    # BUG: `0..i` includes `i` -> at i=0 it requires `arr[0]`!\n    invariant forall k in 0..i: arr[k]\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend",
            rightTitle: "Real `dm verify` output",
            rightLang: "text",
            rightCode: "$ dm verify off_by_one_forall.dm\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `scan_all`, obligation `scan_all_loop_inv_init_1`\n  [loop invariant initiation]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (forall __q_k_5 in 0..(0 + 1): select(arr, __q_k_5))\n  --> off_by_one_forall.dm:6:5\n   |\n  6|     invariant forall k in 0..i: arr[k]\n   |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^\nerror: formal verification failed ... [loop invariant preservation]\n  counterexample: __while_i_6 = 0\n# Fix: change `0..i` to `0...i` (half-open [0, i))."
          }
        ]
      },
      {
        id: "funciones-control-flujo",
        title: "Functions, Control Flow, and Ruby + TypeScript Syntactic Sugar",
        blocks: [
          {
            type: "p",
            text: "Demantoid pairs clean signatures with implicit return of the final expression, semantic `?`/`!` suffixes, default values, named arguments, field punning, and rich `case`/`match` patterns:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Functions (`def ... end` and `=` shorthand):** `def even?(n: Int64) -> Bool = (n % 2) == 0`. The `?` suffix marks boolean predicates (and **never** propagates errors; `Result` uses `try`); the `!` suffix signals in-place mutation or stateful effects.",
              "**Default values, named arguments, and punning:** `def connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3)` can be called as `connect(\"localhost\")`, `connect(\"api\", retries: 5)`, or `connect(host: \"db\", port: 5432)`. In constructors, `User.new(id:, name:)` is shorthand for `User.new(id: id, name: name)`.",
              "**Conditionals and postfix guards:** `if` / `elsif` / `else` / `end`, `unless`, ternary `a < b ? a : b`, and readable postfix guards on any control statement (`return \"invalid\" unless 1 <= m <= 12`, `next if x == 0`, `break if total > 100`).",
              "**`case` and `match` with compound patterns:** both keywords accept multi-patterns (`when 12, 1, 2`), ranges (`when 3..5`, `when 9...12`), negative literals (`when -1`), tuples (`when (0, y)`), enum/Option/Result constructors, and wildcard `when _`.",
              "**`while` and `for ... in` loops:** `for` iterates over ranges, `Array`, `FixedArray`, `StrView`/`Bytes` (`UInt8` bytes), `Map` (`for (k, v) in map`), and any type implementing `Iterator[T]` or `Enumerable[T]`.",
              "**Ergonomic data sugar:** parallel swap without a temporary (`a, b = b, a`), immutable functional update (`prod = cfg with { port: 443, tls: true }`), field destructuring (`{ host, port } = prod` or renamed `{ host: h, port: p } = prod`), and array spread (`[...left, 3, ...right]`)."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "functions_control_and_sugar.dm",
            code: "module FunctionsControlSugar\n\nstruct ServerCfg\n  host: String\n  port: Int64\n  tls: Bool\nend\n\n# Short form with `=` and `?` predicate suffix\ndef even?(n: Int64) -> Bool = (n % 2) == 0\n\n# Parameters with default values\ndef connect(host: StrView, port: Int64 = 8080, retries: Int64 = 3) -> String\n  \"#{host}:#{port} (retries=#{retries})\"\nend\n\n# Explicit `!` mutation with `mut`\ndef clamp_in_place!(mut val: Int64, lo: Int64, hi: Int64)\n  val = val < lo ? lo : (val > hi ? hi : val)\nend\n\n# `case` / `match` with multi-patterns, ranges, negatives, and tuples\ndef describe_coord(coord: (Int64, Int64)) -> String\n  match coord\n  when (0, 0)  then \"origin\"\n  when (0, _)  then \"Y axis\"\n  when (-1, _) then \"left edge\"\n  when (x, y)  then \"point (#{x}, #{y})\"\n  end\nend\n\ndef classify_month(m: Int64) -> StrView\n  return \"invalid\" unless 1 <= m <= 12\n  case m\n  when 12, 1, 2 then \"winter\"\n  when 3..5     then \"spring\"\n  when 6..=8    then \"summer\"\n  when 9...12   then \"autumn\"\n  when _        then \"invalid\"\n  end\nend\n\ndef demo_all\n  # Positional and named calls\n  c1 = connect(\"localhost\")\n  c2 = connect(\"api.local\", retries: 5)\n  c3 = connect(host: \"db.local\", port: 5432)\n\n  # Parallel swap without a temporary variable\n  a, b = 10, 20\n  a, b = b, a\n  clamp_in_place!(mut a, 0, 15)    # a becomes 15\n\n  # Field punning, `with`, and field destructuring\n  host = \"0.0.0.0\"\n  port = 8080\n  cfg  = ServerCfg.new(host:, port:, tls: false)\n  prod = cfg with { port: 443, tls: true }\n  { host: h, port: p } = prod\n\n  # Array spread and map literals\n  left  = [1, 2]\n  right = [4, 5]\n  all   = [...left, 3, ...right]\n  prices = { \"coffee\" => 3, \"tea\" => 2 }\n  prices[\"water\"] = 1\n\n  # `for` with `next` / `break` guards\n  acc = 0\n  for n in all\n    next if !even?(n)\n    break if acc > 10\n    acc += n\n  end\n\n  puts \"#{c1} | #{c2} | #{c3} | #{h}:#{p} a=#{a} b=#{b} acc=#{acc} #{classify_month(4)} #{describe_coord((0, 0))}\"\nend"
          }
        ]
      },
      {
        id: "bloques-zero-gc",
        title: "Zero-GC Inlined Blocks: `do |x|`, `{ |x| ... }`, `it`, `&:method`, and `yield`",
        blocks: [
          {
            type: "p",
            text: "Unlike closures in garbage-collected languages (which heap-allocate their captured environment), Demantoid blocks are **expanded inline at compile time**: they perform zero dynamic allocations, can directly read and mutate surrounding local variables, and support real control flow (`return`, `break`, `next`, `try`) while honoring RAII destructors and `defer`."
          },
          {
            type: "table",
            caption: "The four ways to pass blocks and how to write iterators with `yield`",
            headers: ["Form", "Example", "When to use it"],
            rows: [
              ["**Multi-line `do |x| ... end` block**", "`items.each do |x| ... end`", "Multi-line logic, mutating locals, or `return`/`break`/`next`."],
              ["**Brace `{ |x| ... }` block**", "`nums.select { |x| x % 2 == 0 }`", "Concise single-line expressions."],
              ["**Implicit `it` parameter**", "`nums.map { it * 2 }` / `rows.map { [...it, 0] }`", "When the block takes a single element and you want to skip `|x|`."],
              ["**Symbol-to-proc `&:method`**", "`words.map(&:size)` / `users.select(&:active?).each(&:clear!)`", "Forwarding directly to a zero-argument method (including `?` or `!`)."],
              ["**Defining iterators with `yield`**", "`def each_step(n: Int64, step: Int64) ... yield i ... end`", "Building your own zero-cost loops and `Enumerable[T]` types."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "blocks_and_yield.dm",
            code: "module BlocksYield\n\n# Zero-GC higher-order function: every `yield` expands inline at the call site\ndef each_step(limit: Int64, step: Int64)\n  i = 0\n  while i < limit\n    yield i\n    i += step\n  end\nend\n\ndef find_first_multiple(limit: Int64, divisor: Int64) -> Int64?\n  each_step(limit, 3) do |n|\n    next if n == 0\n    # `return` inside a block cleanly returns from `find_first_multiple`!\n    return Some(n) if (n % divisor) == 0\n  end\n  None\nend\n\ndef demo_blocks\n  nums = [1, 2, 3, 4, 5, 6]\n\n  # 1. Braces with explicit parameter\n  evens = nums.select { |x| x % 2 == 0 }\n\n  # 2. Implicit `it` parameter\n  doubled = evens.map { it * 2 }\n\n  # 3. Symbol-to-proc `&:method` (supports regular, `?`, and `!` methods)\n  words   = [\"ruby\", \"llvm\", \"demantoid\"]\n  lengths = words.map(&:size)\n\n  # 4. Mutating local variables from a `do ... end` block (0 heap)\n  total = 0\n  each_step(15, 3) do |k|\n    break if k > 9\n    total += k\n  end\n\n  found = find_first_multiple(30, 5) ?? -1\n  puts \"doubled=#{doubled.size} lengths=#{lengths.size} total=#{total} found=#{found}\"\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Quick rule: inline block vs escaping closure",
            text: "Use `do |x| ... end` / `{ ... }` blocks for iteration, transformations, and immediate callbacks (0 heap, mutate locals, support `return`/`break`/`next`). When passing logic to a thread (`s.spawn { ... }` in `task_scope`, see [Ch. 5](#guide/memoria-mvs-no-alloc)), the compiler statically verifies capture safety."
          }
        ]
      },
      {
        id: "errores-comunes-sintaxis",
        title: "What Happens on Failure? Real `dm parse` and `dm check` Errors",
        blocks: [
          {
            type: "p",
            text: "Demantoid's lexer, parser, and type checker report exact line and column spans with actionable messages. Here are three common mistakes (using `~`, duplicating a named argument, and writing a non-exhaustive `match`) alongside the compiler's real output:"
          },
          {
            type: "compare",
            leftTitle: "syntax_errors.dm (3 common mistakes)",
            leftLang: "dm",
            leftCode: "# Error 1: trying to use `~` (does not exist in Demantoid)\ndef invert(x: UInt32) -> UInt32\n  ~x\nend\n\n# Error 2: duplicate named argument\ndef connect(host: StrView, port: Int64 = 8080) -> Int64 = port\ndef bad_call -> Int64\n  connect(host: \"localhost\", host: \"127.0.0.1\")\nend\n\n# Error 3: non-exhaustive `match` on enum\nenum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend",
            rightTitle: "Real `dm parse` and `dm check` outputs",
            rightLang: "text",
            rightCode: "$ dm parse invert.dm\nerror: unexpected character `~`\n  --> invert.dm:2:3\n   |\n  2|   ~x\n   |   ^\n# Fix: `x ^ 0xFFFFFFFF_u32`\n\n$ dm check dup_arg.dm\nerror: duplicate argument `host` in call to `connect`\n  --> dup_arg.dm:5:30\n   |\n  5|   connect(host: \"localhost\", host: \"127.0.0.1\")\n   |                              ^^^^^^^^^^^^^^^^^\n\n$ dm check incomplete_match.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> incomplete_match.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What is the difference between `0..5`, `0..=5`, and `0...5` in Demantoid?",
        options: [
          "All three are equivalent; `...` is purely stylistic",
          "`0..5` and `0..=5` include 5 (`[0, 5]`), whereas `0...5` excludes 5 (`[0, 5)`)",
          "`0..5` excludes 5 and `0...5` includes 5",
          "`0...5` only works for string slicing"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid follows Ruby's range semantics throughout the language: `..` and `..=` are inclusive (`[a, b]`), and `...` is half-open/exclusive (`[a, b)`)."
      },
      {
        question: "How do you invert all bits of a `mask: UInt32` variable in Demantoid?",
        options: [
          "`~mask`",
          "`!mask`",
          "`mask ^ 0xFFFFFFFF_u32`",
          "`not mask`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid has no unary `~` operator (`error: unexpected character '~'`). Bitwise inversion is always expressed via XOR with an exact width mask: `mask ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "What does `[...a, 99, ...b]` produce when `a = [1, 2]` and `b = [3, 4]`?",
        options: [
          "A syntax error",
          "A nested array `[[1, 2], 99, [3, 4]]`",
          "A flat array `[1, 2, 99, 3, 4]`",
          "A 3-element tuple"
        ],
        answerIndex: 2,
        explanation:
          "The spread operator `...` splices each array's elements directly into the new flat literal `[1, 2, 99, 3, 4]`."
      },
      {
        question: "Which statement about `{ it * 2 }` and `&:size` blocks is correct?",
        options: [
          "They allocate a closure on the heap that the GC collects later",
          "They cannot read local variables from the enclosing scope",
          "They expand inline at compile time with 0 heap allocations, and `do |x| ... end` supports real `return`, `break`, and `next`",
          "They can only be used inside `trusted` functions"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid blocks are zero-GC inlined: they never heap-allocate closures, can mutate surrounding locals, and execute `return`/`break`/`next`/`try` while honoring RAII and `defer`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 3: COMPLETE TYPE SYSTEM, STRUCTS, ENUMS, OPTION, RESULT, AND WHERE
  // ===========================================================================
  {
    slug: "tipos-option-result",
    part: "fundamentos",
    number: 3,
    title: "Complete Type System, Structs, Enums, `Option`, `Result`, and `where` Refinements",
    shortTitle: "Types, Option & Result",
    level: "Beginner",
    readMinutes: 20,
    cardSummary:
      "Every primitive and composite type, structs with invariants, Option narrowing, Result with try, exhaustive enums, and where refinements.",
    summary:
      "Complete encyclopedia of EVERY Demantoid type (size, range, and semantics), practical showcase covering all types and exact conversions, `struct` with `@field`/`invariant`/`with`, `Option[T]`/`T?` with narrowing and widening, `Result[T, E]` with `try`/RAII, Payload Enums with exhaustive `match`, and `where` refinements.",
    badges: ["Types", "Option", "Result", "Refinements"],
    sections: [
      {
        id: "catalogo-completo-tipos",
        title: "Encyclopedic Catalog of All Demantoid Types",
        blocks: [
          {
            type: "p",
            text: "Demantoid's type system (`crates/demantoid-typeck/src/lib.rs`) makes explicit distinctions between **numeric widths**, **stack `Copy` values**, **owned resources (with deterministic RAII)**, and **second-class zero-copy views**. This table covers **every built-in type and core container** in the language:"
          },
          {
            type: "table",
            caption: "Master reference of all Demantoid types (64-bit / 32-bit ABI size, range, and semantics)",
            headers: ["Type (and aliases)", "Size", "Range / Layout", "Semantics", "When to use it"],
            rows: [
              ["`Int8` (`I8`)", "1 B", "`-128 .. 127`", "`Copy`", "Compact deltas, signed 8-bit registers, and protocol fields."],
              ["`Int16` (`I16`)", "2 B", "`-32_768 .. 32_767`", "`Copy`", "PCM audio, compact coordinates, and signed 16-bit binary fields."],
              ["`Int32` (`I32`)", "4 B", "`-2_147_483_648 .. 2_147_483_647`", "`Copy`", "C interop (`int32_t`), POSIX file descriptors (`fd`)."],
              ["`Int64` (`Int`, `I64`)", "8 B", "`-9_223_372_036_854_775_808 .. 9_223_372_036_854_775_807`", "`Copy`", "Default integer type for literals, general arithmetic, and counters."],
              ["`Int128`", "16 B", "`-2^127 .. 2^127 - 1` (`_i128`)", "`Copy`", "High-precision finance, overflow-free counters, timestamps, and formal verification."],
              ["`UInt8` (`U8`, `Byte`)", "1 B", "`0 .. 255`", "`Copy`", "Raw bytes, network buffers, cryptography, UTF-8, and `Bytes`."],
              ["`UInt16` (`U16`)", "2 B", "`0 .. 65_535`", "`Copy`", "TCP/UDP ports, Ethernet/IPv4/DNS headers, and CRC-16 checksums."],
              ["`UInt32` (`U32`)", "4 B", "`0 .. 4_294_967_295`", "`Copy`", "32-bit MMIO registers, IPv4 addresses, CRC-32, and bitmasks."],
              ["`UInt64` (`UInt`, `U64`)", "8 B", "`0 .. 18_446_744_073_709_551_615`", "`Copy`", "Identifiers, non-negative balances, hashes (`hash64`), nanosecond timestamps."],
              ["`UInt128`", "16 B", "`0 .. 2^128 - 1` (`_u128`)", "`Copy`", "Double-width arithmetic (`widening_mul`, `clmul`), UUIDs, IPv6, and `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize`", "8 B (64b) / 4 B (32b)", "`0 .. 2^64 - 1` (64-bit)", "`Copy`", "Indices, lengths (`.size`), `FixedArray` capacities, and C `size_t`."],
              ["`Float16` (`F16`)", "2 B", "IEEE 754 `half` (`_f16`)", "`Copy`", "AI/ML inference, HDR graphics, weight compression, and `f16x8` vectors."],
              ["`BFloat16` (`BF16`)", "2 B", "Brain Float 16 `bfloat` (`_bf16`)", "`Copy`", "ML training/inference matching `Float32` dynamic range and `bf16x8`."],
              ["`Float32` (`F32`)", "4 B", "IEEE 754 binary32 (`±3.40e38`, ~7 digits)", "`Copy`", "Graphics, audio DSP, ML, and `f32x4` / `f32x8` SIMD."],
              ["`Float64` (`Float`, `F64`)", "8 B", "IEEE 754 binary64 (`±1.79e308`, ~15 digits)", "`Copy`", "Default scientific computing, statistics, matrices, and `f64x2` / `f64x4`."],
              ["`Vec[T, N]` (`u8x16`..`f64x4`)", "16 B / 32 B", "Native LLVM SIMD vector (`<N x T>`)", "`Copy`", "SSE/AVX2/NEON acceleration: scalar broadcast, `.bitmask`, `.shuffle`, `.fma`, `.dot_i8x16`, `saturating do`."],
              ["`Bool`", "1 B", "`true` or `false`", "`Copy`", "Predicates (`?`), conditions, flags, and propositional logic."],
              ["`Char`", "4 B", "Unicode scalar `U+0000 .. U+10FFFF`", "`Copy`", "Individual characters (`'a'`, `'é'`, `'\\x41'`), Unicode processing."],
              ["`Unit` (`Void`)", "0 B", "Singleton value `Unit`", "`Copy`", "Procedural functions with no meaningful return value or `Result[Unit, E]`."],
              ["`String`", "24 B (64b) / 12 B (32b)", "4-state tagged: 23B/11B inline SSO + `.rodata` Static + ARC Heap + Region + free `\\0`", "Owned (RAII, mutable via `mut`)", "Owned text for `struct`, `Array`, `Map`; COW+SSO mutators (`String.new`, `<<`, `push!`), O(1) ARC `.clone`."],
              ["`StrView`", "16 B (64b) / 8 B (32b)", "Zero-copy UTF-8 `(ptr, len)`", "2nd-class View (`Copy`)", "Read-only text parameters (`String` & literals auto-coerce; unified `extend StrView` methods)."],
              ["`Bytes`", "16 B (64b) / 8 B (32b)", "Zero-copy `UInt8` `(ptr, len)`", "2nd-class View (`Copy`)", "Zero-copy inspection of network frames, binary files, and hashes."],
              ["`FixedArray[T, N]`", "`N * sizeof(T)`", "Contiguous on stack, constant length `N`", "Owned (`Copy` if `T: Copy`)", "Bare-metal `no_alloc` buffers, 32-byte crypto keys, ring buffers."],
              ["`Array[T]`", "24 B + heap", "Contiguous growable vector `(ptr, len, cap)`", "Owned (RAII)", "General-purpose dynamic sequential collection."],
              ["`Map[K, V]`", "Struct + heap", "Generic open-addressing hash map (`std.col.map`)", "Owned (RAII)", "Key-value dictionaries (`K: Hashable + Equatable`), `{ \"k\" => v }` literals."],
              ["`Set[T]`", "Struct + heap", "Generic hash set (`std.col.set`)", "Owned (RAII)", "O(1) membership and set algebra (`T: Hashable + Equatable`)."],
              ["`Pool[T]` / `Handle[T]`", "`Pool`: heap · `Handle`: 8 B", "`Handle` = index + generation (anti-ABA)", "`Pool`: Owned · `Handle`: `Copy`", "Graphs, parent-child trees, and UI scenes without cycles or `<'a>`."],
              ["`Tuple` `(A, B, ...)`", "Aligned sum", "Anonymous product of positional fields", "`Copy` if all fields are `Copy`", "Quick multiple returns and key-value pairs in `for (k, v) in map`."],
              ["`Option[T]` (`T?`)", "Unboxed `{ i8, T }`", "`Some(v)` or `None` (`nil`)", "`Copy` if `T: Copy`", "Explicit absence of value with 0 boxing and 0 implicit null pointers."],
              ["`Result[T, E]`", "Unboxed `{ i8, T, E }`", "`Ok(v)` or `Err(e)`", "`Copy` if `T, E: Copy`", "Typed recoverable errors and deterministic propagation with `try`."],
              ["`RawPtr` (`Ptr`)", "8 B (64b) / 4 B (32b)", "Opaque `void *`", "`Copy`", "C handles in `extern_spec` and `trusted(reason: ...)` blocks."],
              ["`ffi.CStr`", "8 B (64b) / 4 B (32b)", "`\\0`-terminated `const char *` (`std.os.ffi`)", "`Copy`", "Zero-alloc passing of owned `String` to C functions via `String.as_cstr -> ffi.CStr`."]
            ]
          },
          {
            type: "p",
            text: "To convert explicitly and safely across numeric widths, Demantoid provides built-in methods `.to_i8`, `.to_i16`, `.to_i32`, `.to_i64` (`.to_int`), `.to_i128`, `.to_u8`, `.to_u16`, `.to_u32`, `.to_u64` (`.to_size`), `.to_u128`, `.to_f16`, `.to_bf16`, `.to_f32`, and `.to_f64`. On `UInt64`/`UInt128`, you also get overflow-free double-width arithmetic (`.widening_mul`, `.carrying_add`, `.borrowing_sub`, `.div_rem_u64`), and in verified code you get statically proven exact casts `.to_u64_exact`/`.to_i64_exact` alongside `.checked_add` / `.checked_sub`."
          },
          {
            type: "code",
            lang: "dm",
            title: "all_types_showcase.dm — Every type in a real program",
            code: "module AllTypesShowcase\nimport std.prelude\nimport std.col.map\nimport std.col.set\n\nstruct Node\n  id: Int64\n  label: String\nend\n\ntype BasisPoints = UInt64 where self <= 10_000\n\n# 128-bit intermediate arithmetic + formally proven exact cast `.to_u64_exact`\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Overflow-safe addition with `.checked_add` and `or return`\nverified total def add_balance(balance: UInt64, delta: UInt64) -> Result[UInt64, StrView]\n  next_bal = balance.checked_add(delta) or return Err(\"balance overflow\")\n  Ok(next_bal)\nend\n\ndef demo_all_types -> Unit\n  # 1. Signed and unsigned integers of every width\n  i8: Int8    = -128_i8\n  i16: Int16  = 32_000_i16\n  i32: Int32  = -1_000_000_i32\n  i64: Int64  = 9_000_000_000_i64\n  u8: UInt8   = 255_u8\n  u16: UInt16 = 65_535_u16\n  u32: UInt32 = 4_000_000_000_u32\n  u64: UInt64 = 10_000_u64\n  sz: Size    = 64_u64\n\n  # 2. Floats, Bool, and Char\n  f32: Float32  = 1.5_f32\n  f64: Float64  = 3.1415926535_f64\n  active: Bool  = true\n  initial: Char = 'D'\n\n  # 3. Text and zero-copy views (`String`, `StrView`, `Bytes`)\n  owned: String = \"Demantoid\"\n  view: StrView = owned                   # 0 copies (auto-coercion)\n  raw: Bytes    = view.as_bytes           # 0 copies\n  mut built = String.with_capacity(32)    # COW + inline SSO mutable String\n  built << \"v0.2-\" << view\n\n  # 4. Collections (`FixedArray`, `Array`, `Map`, `Set`) and `Pool`/`Handle`\n  header: FixedArray[UInt8, 4] = FixedArray.filled(0_u8)\n  header[0] = 0xDE_u8\n  header[1] = 0xAD_u8\n  list: Array[Int64] = [10, 20, 30]\n  dict: Map[String, Int64] = { \"ok\" => 200, \"not_found\" => 404 }\n  unique = Set.with_capacity(8)\n  unique.insert!(10)\n  unique.insert!(20)\n\n  pool = Pool[Node].new\n  h: Handle[Node] = pool.insert!(Node.new(id: 1, label: \"root\"))\n\n  # 5. Tuple and explicit conversions `.to_i64` / `.to_f64`\n  int_sum = i8.to_i64 + i16.to_i64 + i32.to_i64 + i64\n  pair: (Int64, StrView, Bool) = (int_sum, view, active)\n  total_i, tag, flag = pair\n  fee = compute_fee(u64, 250_u64)\n\n  puts \"#{built} (#{initial}) u=#{u8}/#{u16}/#{u32}/#{sz} f=#{f32.to_f64 + f64} bytes=#{raw.size}\"\n  puts \"hdr=#{header[0]} list=#{list.size} map=#{dict.size} set=#{unique.size} pool=#{pool.contains?(h)} pair=#{total_i}/#{tag}/#{flag} fee=#{fee}\"\nend"
          }
        ]
      },
      {
        id: "structs-impl-invariantes",
        title: "`struct`, `impl` Blocks, `@field`, `with`, Destructuring, and `invariant`",
        blocks: [
          {
            type: "p",
            text: "A persistent `struct` in Demantoid is the **exclusive owner of all its fields** (MVS Rule 1): it stores owned types (`String`, `Array[T]`, `Int64`, other structs), never second-class views (`StrView`, `Bytes`, `view struct`), eliminating dangling references without `<'a>` lifetimes. Inside `impl StructName`, you access instance fields with `@field` and define associated constructors, `?` predicates, and `!` mutators."
          },
          {
            type: "p",
            text: "Additionally, a `struct` can declare **`invariant`** clauses directly in its definition: the formal verifier automatically assumes them on entry to every `verified` method and requires proving that they still hold on exit."
          },
          {
            type: "code",
            lang: "dm",
            title: "account_with_invariant.dm",
            code: "module AccountInvariant\n\npub struct Account\n  id: UInt64\n  owner: String\n  balance: UInt64\n  limit: UInt64\n\n  # Structural invariant: proven across every `verified` method\n  invariant @balance <= @limit\nend\n\nimpl Account\n  pub def open(id: UInt64, owner: StrView, limit: UInt64) -> Account\n    # `owner.to_string` promotes the `StrView` to an owned `String`\n    Account.new(id:, owner: owner.to_string, balance: 0_u64, limit:)\n  end\n\n  pub def empty? -> Bool = @balance == 0_u64\n\n  pub verified total def deposit!(amount: UInt64) -> Bool\n    requires amount <= @limit - @balance\n    ensures  @balance == old(@balance) + amount\n\n    @balance += amount\n    true\n  end\nend\n\ndef demo_struct\n  acc = Account.open(1_u64, \"Ada\", 10_000_u64)\n  acc.deposit!(2_500_u64)\n\n  # Immutable functional update with `with { ... }`\n  premium = acc with { limit: 50_000_u64 }\n\n  # Field destructuring `{ field }` or renaming `{ field: alias }`\n  { owner, balance: bal, limit: cap } = premium\n  puts \"#{owner}: balance=#{bal} / limit=#{cap} (empty=#{premium.empty?})\"\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Normal `struct`s cannot store views (`StrView` / `Bytes`)",
            text: "If you declare `name: StrView` in a normal `struct`, `dm check` rejects it immediately: *\"persistent struct `User` cannot store second-class view field `name`\"*. Use `String` for ownership, or mark the type as a `view struct` if it will only live on the stack (see [Ch. 5](#guide/memoria-mvs-no-alloc))."
          }
        ]
      },
      {
        id: "option-narrowing-widening",
        title: "`Option[T]` / `T?`: Methods, Operators, Narrowing, and Widening",
        blocks: [
          {
            type: "p",
            text: "Demantoid eradicates implicit null pointers (the *billion-dollar mistake*). Any value that may be absent is typed as `Option[T]` or its shorthand `T?`, represented in memory **unboxed** as `{ i8, T }`."
          },
          {
            type: "table",
            caption: "All constructors, methods, and operators on `Option[T]` / `T?`",
            headers: ["Form", "Type / Behavior", "Example"],
            rows: [
              ["`Some(v)` / `None` / `nil`", "Constructors for `Option[T]` (`nil` is an ergonomic synonym for `None`)", "`age: Int64? = Some(30)` · `empty: Int64? = nil`"],
              ["`.some?` (`.is_some?`)", "`Bool` — `true` if a value is present (triggers narrowing in `if`)", "`if opt.some? then ... end`"],
              ["`.none?` (`.is_none?`)", "`Bool` — `true` if `None`/`nil`", "`return 0 if opt.none?`"],
              ["`.unwrap`", "`T` — extracts the value (aborts at runtime on `None`)", "`val = opt.unwrap`"],
              ["`.unwrap_or(fallback)`", "`T` — returns the value or `fallback` (eagerly evaluated)", "`n = opt.unwrap_or(0)`"],
              ["`opt ?? fallback`", "`T` — **lazy** coalescing (evaluates `fallback` only when `opt` is `None`)", "`city = profile.city ?? compute_default()`"],
              ["`opt ??= init`", "Assigns `init` to `opt` **only** if it is currently `None`/`nil`", "`cache ??= load_value()`"],
              ["`opt?.field` / `opt&.method`", "Safe navigation: returns `None` if `opt` is `None`", "`len = profile?.city?.size`"],
              ["`if v = opt ... else ... end`", "Unwraps `opt` into a new binding `v: T` only inside the `then` branch", "`if c = profile.city then puts c end`"],
              ["`opt or return ...` / `or do ... end`", "Extracts `T` or runs an early return, `next`, `break`, or fallback block", "`p = find(id) or return Err(\"not found\")`"]
            ]
          },
          {
            type: "h3",
            text: "Control-Flow Narrowing and Automatic Widening on Reassignment"
          },
          {
            type: "p",
            text: "In the style of TypeScript, the type checker (`crates/demantoid-typeck/src/lib.rs`) **automatically narrows** a variable `x: T?` to `T` with zero copies and zero `.unwrap` calls after checking `x != nil`, `x.some?`, `!x.none?`, compound conditions `x != nil && x.size > 0`, `while x != nil` loops, or diverging guards (`return ... if x == nil`, `next unless x.some?`)."
          },
          {
            type: "p",
            text: "Equally important is **automatic widening**: if inside a scope where `x` has been narrowed to `T` you reassign `nil` (or an `Option[T]`) to it, the compiler **immediately widens its type back to `Option[T]`**, preventing you from using it as `T` without checking again."
          },
          {
            type: "code",
            lang: "dm",
            title: "option_narrowing_complete.dm",
            code: "module OptionNarrowing\n\nstruct Profile\n  nickname: String\n  city: String?\nend\n\ndef user_label(profile: Profile?) -> String\n  # 1. Diverging guard: narrows `profile` from `Profile?` to `Profile` for the rest of the function\n  return \"Anonymous\" if profile == nil\n\n  # 2. Lazy coalescing `??` and safe navigation `?.`\n  default_city = profile.city ?? \"Unknown city\"\n\n  # 3. `if c = opt` unwraps cleanly\n  if c = profile.city\n    \"#{profile.nickname} (#{c})\"\n  else\n    \"#{profile.nickname} — #{default_city}\"\n  end\nend\n\ndef find_or_fallback(opt: Int64?) -> Int64\n  # 4. `or return` and `or do ... end`\n  v = opt or do\n    puts \"using fallback value\"\n    0\n  end\n  v + 1\nend\n\ndef lazy_cache(mut cache: Int64?) -> Int64\n  # 5. `??=` evaluates the RHS only when `cache` is `None`/`nil`\n  cache ??= 42\n  cache ?? 0\nend"
          },
          {
            type: "compare",
            leftTitle: "widening_error.dm (reassigning `nil` reverts narrowing)",
            leftLang: "dm",
            leftCode: "def add_one(mut x: Int64?) -> Int64\n  return 0 if x == nil\n  # Here `x` is narrowed to `Int64`...\n  x = nil\n  # ...but assigning `nil` makes the type checker\n  # widen `x` back to `Option[Int64]`!\n  x + 1\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check widening_error.dm\nerror: return type mismatch: expected `Int64`, found `Option(Int64)`\n  --> widening_error.dm:7:3\n   |\n  7|   x + 1\n   |   ^^^^^\n# Total safety: you can never dereference a\n# variable that was reset back to `nil`."
          }
        ]
      },
      {
        id: "result-payload-enums",
        title: "`Result[T, E]`, `try` with RAII/`defer`, and Exhaustive Payload Enums",
        blocks: [
          {
            type: "p",
            text: "Demantoid **has no hidden exceptions**. All recoverable errors are explicit values of type `Result[T, E]` (unboxed `{ i8, T, E }` layout) with variants `Ok(v)` and `Err(e)`."
          },
          {
            type: "table",
            caption: "Constructors, methods, and operators on `Result[T, E]`",
            headers: ["Form", "Semantics"],
            rows: [
              ["`Ok(val)` / `Err(err)`", "Construct a success or error result."],
              ["`.ok?` (`.is_ok?`) / `.err?` (`.is_err?`)", "Boolean predicates to inspect the result state."],
              ["`.unwrap` / `.unwrap_or(fallback)` / `.unwrap_err`", "Extract `T` (with fallback or abort) or extract `E` in tests."],
              ["`try expr`", "Extracts `T` on `Ok(v)`; on `Err(e)`, immediately returns `Err(e)` **running all `defer` and `impl Drop` handlers in LIFO order**."],
              ["`expr or return ...` / `or do ... end` / `or next` / `or break`", "Inline error handling without nested `match` (ideal for transforming an error or applying a fallback)."]
            ]
          },
          {
            type: "p",
            text: "`enum` types can be **unit enums** (`enum Role = Admin | Editor | Viewer`) or **Payload Enums** carrying arbitrary typed data per variant (`enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`). The compiler verifies **exhaustiveness** on every `match` over `enum`, `Option`, `Result`, and `Bool`."
          },
          {
            type: "code",
            lang: "dm",
            title: "result_try_defer_and_enums.dm",
            code: "module ResultEnums\n\n# Unit enum and Payload Enum with typed variant data\nenum Role = Admin | Editor | Viewer\n\nenum Shape =\n  Circle(Float64) |\n  Rect(Float64, Float64) |\n  Empty\n\nenum ConfigError = MissingPort | InvalidPort(Int64)\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159265 * r * r\n  when Shape::Rect(w, h) then w * h\n  when Shape::Empty      then 0.0\n  end\nend\n\ndef validate_port(p: Int64) -> Result[Int64, ConfigError]\n  return Err(ConfigError::MissingPort) if p == 0\n  return Err(ConfigError::InvalidPort(p)) unless 1 <= p <= 65_535\n  Ok(p)\nend\n\ndef load_port(raw: Int64) -> Result[Int64, ConfigError]\n  # `defer` (and any `impl Drop`) ALWAYS runs, even when `try` returns `Err`!\n  defer { puts \"releasing configuration context\" }\n  port = try validate_port(raw)\n  Ok(port)\nend\n\ndef port_with_fallback(raw: Int64) -> Int64\n  validate_port(raw) or do\n    puts \"Invalid port (#{raw}), falling back to 8080\"\n    8080\n  end\nend"
          },
          {
            type: "p",
            text: "**What happens if you forget a variant in `match` or place a `StrView` inside a persistent `struct`?** `dm check` halts compilation with the exact list of missing variants or the MVS rule violation:"
          },
          {
            type: "compare",
            leftTitle: "type_enum_errors.dm (invalid)",
            leftLang: "dm",
            leftCode: "# 1) Incomplete `match`: missing the `Empty` variant\nenum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend\n\n# 2) Persistent `struct` attempting to store a `StrView`\nstruct User\n  name: StrView\nend",
            rightTitle: "Real `dm check` outputs",
            rightLang: "text",
            rightCode: "$ dm check shape_incomplete.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> shape_incomplete.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^\n\n$ dm check user_view.dm\nerror: persistent struct `User` cannot store second-class view field `name` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `User` as `view struct`\n  --> user_view.dm:2:3\n   |\n  2|   name: StrView\n   |   ^^^^^^^^^^^^^"
          }
        ]
      },
      {
        id: "refinamientos-where",
        title: "Refinement Types (`where`) and the \"Parse, Don't Validate\" Pattern",
        blocks: [
          {
            type: "p",
            text: "In Demantoid you can encode domain invariants directly into types using **`where`** clauses, both in reusable aliases (`type Name = Base where predicate`) and inline on parameters and named return values. Rather than leaving invariants as comments or scattered runtime checks, the native formal verifier (`dm verify`) proves them statically at every call site, and the LLVM 23 optimizer turns them into `range(...)` attributes and `@llvm.assume` intrinsics."
          },
          {
            type: "code",
            lang: "dm",
            title: "refinements_and_boundary.dm",
            code: "module RefinementsBoundary\n\n# 1. Reusable refinement type aliases\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\n# 2. Inline `where` refinements on parameters and return value\nverified total def safe_percent(\n  n: Int64 where 0 <= n <= 10_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 3. Safe division using `NonZeroI64` + guard against `Int64::MIN / -1`\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  a / b\nend\n\n# 4. \"Parse, Don't Validate\" pattern: promote untrusted input at the boundary\n#    using a regular `if` (zero `trusted`!). The entire core receives `PositiveU64`.\nverified def parse_positive_amount(raw_text: StrView) -> Result[PositiveU64, StrView]\n  val = try raw_text.trim.parse_u64.map_err(|_| \"not a valid integer\")\n  if val > 0\n    Ok(PositiveU64.from(val))\n  else\n    Err(\"amount must be greater than zero\")\n  end\nend"
          },
          {
            type: "p",
            text: "**What happens if a refinement is violated?** Two complementary lines of defense protect you: under static verification (`dm verify` or `dm build --verified`), the compiler **rejects the code before emitting a binary** and synthesizes a **concrete counterexample**; if executed without `--verified` (for instance via `dm run`), the runtime contract catches the violation and aborts immediately with exit code `101`:"
          },
          {
            type: "compare",
            leftTitle: "refinement_violated.dm (invalid)",
            leftLang: "dm",
            leftCode: "verified total def safe_percent(\n  n: Int64 where 0 <= n <= 10_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 1) Calling without guaranteeing 0 <= x <= 10_000\nverified total def unsafe_call(x: Int64) -> Int64\n  safe_percent(x)\nend\n\n# 2) Violating the return `where` (0 <= res <= 100)\nverified total def broken_percent(\n  n: Int64 where 0 <= n <= 20_000\n) -> res: Int64 where 0 <= res <= 100\n  n / 100\nend\n\n# 3) Calling from unverified code (`dm run`)\ndef main -> Int64\n  puts \"#{safe_percent(-1)}\"\n  0\nend",
            rightTitle: "Real `dm verify` and `dm run` outputs",
            rightLang: "text",
            rightCode: "$ dm verify refinement_violated.dm\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `unsafe_call`,\n  obligation `unsafe_call_call_req_safe_percent_0`\n  [call precondition for `safe_percent`]):\n  goal: ((0 <= x) && (x <= 10000))\n  counterexample: x = -1\n  --> refinement_violated.dm:9:3\n   |\n  9|   safe_percent(x)\n   |   ^^^^^^^^^^^^^^^\n\nerror: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `broken_percent`,\n  obligation `broken_percent_ensures_0` [postcondition (`ensures`)]):\n  goal: ((0 <= (n / 100)) && ((n / 100) <= 100))\n  counterexample: n = 10100\n  --> refinement_violated.dm:15:17\n   |\n 15| ) -> res: Int64 where 0 <= res <= 100\n   |                 ^^^^^^^^^^^^^^^^^^^^^\n# exit code 1 (blocks `dm build --verified`)\n\n$ dm run refinement_violated.dm\nCONTRACT VIOLATION [requires] in `safe_percent`:\n  contract condition evaluated to false\n# exit code 101"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Defense in depth: zero-cost static proof + runtime guard",
            text: "With `dm build --verified -O2` or `-O3`, any violation such as `x = -1` or `n = 10100` halts compilation and never reaches production; once the module is proven, redundant runtime checks are stripped and the proven ranges are handed to LLVM 23 as `@llvm.assume` and `range(...)` (see [Ch. 7](#guide/optimizacion-llvm)). Without `--verified`, contracts remain active at runtime and abort with exit code `101`."
          },
          {
            type: "callout",
            kind: "verified",
            title: "\"Parse, Don't Validate\" without abusing `trusted`",
            text: "Validate external input once at the system boundary (CLI, HTTP, JSON) with a plain `if` and promote it into a refined type (`PositiveU64.from(val)`). Beyond that boundary, the rest of your business logic carries the mathematical guarantee in the type itself — with no repeated checks and no unsafe `trusted` blocks (see [Ch. 6](#guide/verificacion-formal))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What type does an unsuffixed integer literal like `42` infer by default, and what is the difference between `String` and `StrView`?",
        options: [
          "`Int32`; `String` and `StrView` are identical aliases",
          "`Int64`; `String` owns its memory (24B/12B with SSO, COW mutability, and `\\0`) for storing in structs, whereas `StrView` is a zero-copy second-class view `(ptr, len)`",
          "`UInt64`; `StrView` always allocates on the heap",
          "`Size`; `String` cannot be converted to `StrView`"
        ],
        answerIndex: 1,
        explanation:
          "Unsuffixed integer literals infer `Int64`. `String` is an owned RAII value (24B on 64-bit with 23B inline SSO, COW mutability under `mut`, O(1) ARC `.clone`, and a free `\\0`), whereas `StrView` is a `Copy` second-class view (16B) ideal for read-only parameters."
      },
      {
        question: "How do you propagate an `Err(e)` from a `Result[T, E]` while running `defer` and RAII destructors in Demantoid?",
        options: [
          "With the postfix operator `expr?`",
          "With the prefix `try expr`",
          "With `throw expr`",
          "With `unwrap! expr`"
        ],
        answerIndex: 1,
        explanation:
          "`?` is reserved exclusively for predicate suffixes (`empty?`, `ok?`) and the `T?` shorthand type. Early propagation of `Result[T, E]` always uses the prefix `try expr`, executing `defer` and `impl Drop` in LIFO order."
      },
      {
        question: "If `mut x: Int64?` was narrowed to `Int64` after `return 0 if x == nil`, what happens if you then write `x = nil` followed by `x + 1`?",
        options: [
          "It compiles and triggers a `NullPointerException` at runtime",
          "The type checker applies automatic widening, reverting `x` back to `Option[Int64]` and rejecting `x + 1` at compile time",
          "Demantoid forbids reassigning `nil` to any `mut` variable",
          "`x + 1` silently returns `1`"
        ],
        answerIndex: 1,
        explanation:
          "The type checker tracks the original `Option[T]` type and immediately widens the binding back on any reassignment to `nil` or an optional value, preventing type errors."
      },
      {
        question: "What happens when you compile with `dm build --verified -O3` a function taking `n: Int64 where 0 <= n <= 10_000` if a caller passes an unconstrained `x: Int64`?",
        options: [
          "It compiles normally and only fails if `x` is negative at runtime",
          "The native verifier rejects compilation with a concrete counterexample (such as `x = -1`) and aborts binary generation",
          "The compiler silently clamps `x` into `[0, 10_000]`",
          "The `where` refinement acts only as a documentation comment"
        ],
        answerIndex: 1,
        explanation:
          "`dm verify` and `dm build --verified` statically verify every `where` precondition at the call site and reject compilation with a concrete counterexample if it cannot be proven."
      }
    ]
  }
];
