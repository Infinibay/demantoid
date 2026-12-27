// Demantoid Documentation — Block 0: Getting Started & Tour (Chapters 0.1, 0.2, 0.3)
// Loaded before website/data/en/guide.js

window.DEMANTOID_BLOCK0_EN = [
  // ===========================================================================
  // CHAPTER 0.1: WHY DEMANTOID? PHILOSOPHY & REAL ADVANTAGES
  // ===========================================================================
  {
    slug: "why-demantoid",
    part: "bloque-0",
    number: "0.1",
    title: "Why Demantoid? Philosophy & Real Advantages",
    shortTitle: "Why Demantoid?",
    level: "Beginner",
    readMinutes: 10,
    cardSummary:
      "Breaking the systems vs ergonomics vs verification trilemma, the 5 architectural pillars, an honest comparison with Rust/Go/Swift/Zig/C++, and a flagship verified ledger.",
    summary:
      "Why Demantoid exists, how its five orthogonal pillars reinforce one another, an honest comparison against Rust, Go, Swift, Zig, and C++, and a formally verified financial transfer proved natively with zero external SMT dependencies.",
    badges: ["Philosophy", "MVS", "Formal Verification", "LLVM 23"],
    sections: [
      {
        id: "the-trilemma-and-five-pillars",
        title: "Breaking the Trilemma: The Five Pillars of Demantoid",
        blocks: [
          {
            type: "p",
            text: "For decades, systems and application engineers have been forced to pick at most two of three properties: **expressive ergonomics** (Ruby, TypeScript, Go), **deterministic bare-metal performance and memory safety** (Rust, C++, Zig), or **mathematical correctness** (SPARK, Dafny, Verus — typically bolted on with heavyweight external SMT solvers). **Demantoid** is designed from the ground up so these three properties reinforce rather than fight each other."
          },
          {
            type: "concept",
            why: "Mutable aliasing is simultaneously the #1 enemy of memory safety, the #1 blocker of LLVM optimizations, and the #1 source of proof blowup in formal verification. Eliminate mutable aliasing by construction via Mutable Value Semantics (MVS), and all three problems simplify at once.",
            when: "Reach for Demantoid when you want native speed, predictable tail latency (zero GC pauses), clean Ruby/TypeScript readability, auditable C FFI, or machine-checked invariants on critical logic.",
            how: "A single `dm` binary combines a strict MVS type checker, a pure-Rust formal verifier (`demantoid-verify`), and an LLVM 23 backend targeting 6 CPU architectures plus vendor-neutral GPU backends (PTX, AMDGCN, SPIR-V)."
          },
          {
            type: "table",
            caption: "The five architectural pillars of Demantoid",
            headers: ["Pillar", "What it delivers in practice", "Deep dive"],
            rows: [
              [
                "**1. Ruby + TypeScript Ergonomics**",
                "Clean `def ... end` blocks, `=` one-liners, `@field` access, `\"#{expr}\"` interpolation, `?` predicates, `!` mutators, Ruby ranges (`..` inclusive / `...` exclusive), `with` struct updates, `{ a, b } = s` destructuring, `|>`, zero-GC inlined blocks (`do |x|`, `it`, `&:sym`), and control-flow `Option[T]` narrowing.",
                "[Ch. 1.1](#guide/syntax-and-primitives), [Ch. 1.3](#guide/functions-and-ergonomics) & [Ch. 1.4](#guide/blocks-and-lambdas)"
              ],
              [
                "**2. 5-Layer Deterministic MVS (Zero GC, Zero `<'a>`)**",
                "Owned values, `Box[T]`/`indirect` for recursive trees, and exclusive `mut`/`take`/`uses(@field)` (Layer 1), stack-confined 2nd-class views `StrView`/`Bytes`/`view struct`/`PoolCursor[T]` (Layer 2), lexical arenas `region do |arena|` (Layer 3), cycle-free generational `Pool[T]`/`Handle[T]?` (Layer 4), structured `task_scope` threads (Layer 5), LIFO RAII (`Drop`/`defer`), plus module-level `no_alloc`.",
                "[Ch. 3.1](#guide/mvs-ownership-raii) – [Ch. 3.4](#guide/no-alloc-and-dme)"
              ],
              [
                "**3. Native Pure-Rust Formal Verifier (0 SMT deps)**",
                "Write `verified total def`, `requires`, `ensures`, `invariant`, `decreases`, `forall`, `where` refinements, `spec def`, and `proof` blocks. Built-in arbitrary-precision LIA + Gomory cuts (GMI) + bitwise + McCarthy ROW arrays + counterexamples proves **350+ theorems** across `std/` with zero Z3 install and SHA-256 `specs.lock` anti-drift.",
                "[Ch. 5.1](#guide/formal-verification-1) & [Ch. 5.2](#guide/formal-verification-2)"
              ],
              [
                "**4. Proof-Guided LLVM 23 Optimization**",
                "Every proved contract (`requires`, `ensures`, `where`, `total`), MVS disjointness, and `no_alloc` lowers soundly to `@llvm.assume`, `range(iN lo, hi)`, `noalias`, `willreturn`, `nofree`, `nsw`/`nuw`, native SIMD `Vec[T, N]`, and `dispatch cpu` / `#[multiversion]` across x86, x86-64, ARM32, ARM64, RISC-V 64, and Wasm32.",
                "[Ch. 5.3](#guide/llvm-proof-optimization) & [Ch. 4.3](#guide/simd-and-cpu-dispatch)"
              ],
              [
                "**5. Auditable C FFI & Vendor-Neutral GPU**",
                "`#[repr(C)]`, `extern_spec(\"lib\", link: \"...\")` with `as \"c_sym\"` aliases, mandatory `trusted(reason: \"...\")` isolation, machine-readable `dm audit --json`, plus first-class `verified gpu kernel def`, `GpuSlice[T]`, OCP FP8/FP4, and capability-based `dispatch gpu` compiling to PTX, AMDGCN, SPIR-V, and CPU fallback.",
                "[Ch. 4.4](#guide/c-ffi-and-audit) & [Ch. 5.4](#guide/gpu-compute-and-ml)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Why the name \"Demantoid\"?",
            text: "Demantoid is the rarest emerald-green variety of andradite garnet, prized for having higher optical dispersion than diamond. The language follows the same principle: crystal clarity on the surface when reading code, and unyielding mathematical rigor underneath."
          }
        ]
      },
      {
        id: "honest-comparison",
        title: "Honest Comparison: Demantoid vs Rust, Go, Swift, Zig, and C++",
        blocks: [
          {
            type: "p",
            text: "No language wins every dimension. Experienced engineers evaluate trade-offs, not marketing slogans. Here is where Demantoid makes deliberate bets compared to established systems and application languages:"
          },
          {
            type: "table",
            caption: "Architectural trade-offs across modern compiled languages",
            headers: ["Language", "Memory model", "Formal verification", "Ergonomics & learning curve", "Honest trade-off vs Demantoid"],
            rows: [
              [
                "**Demantoid**",
                "5-layer MVS + RAII (`mut`/`take`, 2nd-class views, `region`, `Pool[T]`). Zero GC, zero `<'a>`.",
                "**Built-in** pure-Rust verifier (`dm verify`), 0 external deps, proof-guided LLVM 23.",
                "Ruby + TypeScript syntax; low friction for daily app & systems code.",
                "Younger ecosystem and smaller third-party package registry than Rust/Go/C++; relies on first-class C FFI (`extern_spec`) and its 67-module `std/`."
              ],
              [
                "**Rust**",
                "Affine ownership + explicit lifetime parameters (`<'a>`) + borrow checker.",
                "External tools (Kani, Verus, Prusti, Creusot) with separate installs/toolchains.",
                "High expressive power, steep initial friction on lifetimes, self-referential structs, and `Pin`.",
                "Rust has a massive crate ecosystem and battle-tested async tooling; Demantoid trades arbitrary long-lived reference graphs in structs for zero `<'a>`, `indirect`/`Box[T]` for owned trees, and `Pool[T]`/`Handle[T]?` for graphs."
              ],
              [
                "**Go**",
                "Concurrent tracing Garbage Collector + escape analysis.",
                "None built-in (runtime tests and race detector).",
                "Very fast onboarding and compile times; repetitive `if err != nil` boilerplate.",
                "Go excels at network services where sub-millisecond GC pauses are fine; Demantoid eliminates GC pauses entirely, adds `no_alloc`, ADTs, `try`, SIMD, and formal proofs."
              ],
              [
                "**Swift**",
                "Automatic Reference Counting (ARC) + copy-on-write value types; newer noncopyable types.",
                "None built-in.",
                "Polished value-oriented ergonomics, strong Apple platform integration.",
                "Swift's ARC traffic and weak/unowned cycle management add runtime overhead outside Apple's ecosystem; Demantoid is Linux/cross-target native with deterministic MVS and `no_alloc`."
              ],
              [
                "**Zig**",
                "Manual memory management with explicit `Allocator` passing; `comptime` metaprogramming.",
                "Runtime safety checks in Debug/ReleaseSafe; no static memory or contract prover.",
                "Minimalist C replacement; transparent control over every byte.",
                "Zig gives total manual pointer freedom with zero hidden control flow; Demantoid guarantees compile-time memory safety, RAII cleanup, and mathematical contract proofs."
              ],
              [
                "**C++**",
                "Manual / RAII + smart pointers; pervasive Undefined Behavior hazards.",
                "External static analyzers; C++26 contracts are runtime-checked, not statically proved.",
                "Decades of legacy syntax, header/build complexity, and ABI constraints.",
                "C++ owns unmatched legacy codebases and vendor SDKs; Demantoid interoperates cleanly with C ABIs via `extern_spec` + `dm audit` while preventing UB by default."
              ]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "The key architectural trade-off of MVS",
            text: "Demantoid deliberately forbids storing borrowed references (`StrView`, `Bytes`, `view struct`, `PoolCursor[T]`) inside regular heap-storable `struct`s. That single rule eliminates `<'a>` lifetime annotations from the entire language. For owned recursive trees (ASTs, lists), use Layer 1 `indirect` / `Box[T]`; for graphs, shared targets, or parent-linked trees, use Layer 4 (`Pool[T]` + `Handle[T]?` + `pool.at(h)`), which is both cache-friendly and cycle-free — see [Ch. 3.3](#guide/regions-and-pools)."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I pass a large struct, String, or Array to a function?",
            text: "MVS does **not** silently deep-copy values on every call. Default immutable parameters are passed as **zero-copy** read-only borrows; `String` uses **23B SSO + O(1) ARC COW** (`.clone` only bumps an atomic refcount and copies on mutation only when shared); and `take` moves ownership of a large `Array[T]` or struct in **O(1)** by transferring its descriptor without duplicating elements ([Ch. 3.1](#guide/mvs-ownership-raii))."
          }
        ]
      },
      {
        id: "flagship-verified-example",
        title: "A Flagship Example: Verified Financial Ledger (Zero Aliasing, Zero SMT Deps)",
        blocks: [
          {
            type: "p",
            text: "To see how MVS, Ruby/TS ergonomics, and native verification reinforce one another, inspect this standalone extract adapted from `examples/02_verified_ledger.dm`. Notice what is **absent**: no `<'a>` lifetimes, no `requires from != to` anti-aliasing precondition, and no external Z3 solver."
          },
          {
            type: "callout",
            kind: "info",
            title: "How to read contracts at a glance",
            text: "**`where`** refines a type with a rule that every value of that type obeys (`UInt64 where self > 0`). **`requires`** states what a caller must guarantee on entry. **`ensures`** states what the function mathematically proves on return. **`old(expr)`** refers to a mutable parameter's value *before* the function ran. In the example below you'll also see **`.to_int`** (an unbounded mathematical integer used in specs — never overflows), **`.to_u64_exact`** (a proof-checked non-truncating narrowing cast), and **`or return`** (early return when an `Option`/`Result` is `None`/`Err`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "verified_ledger.dm — Refinement types, MVS exclusivity, and native proofs",
            doctest: true,
            verify: true,
            code: "module VerifiedLedger\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend",
            caption: "Verified natively in milliseconds by `dm verify`: 6/6 theorems proved (conservation of money, rollback on error, exact 128-bit widening without truncation, and zero overflow)."
          },
          {
            type: "contract_guard",
            title: "What happens if a bug breaks the contract? The compiler refuses to build",
            subtitle: "Contracts are not comments or runtime-only assertions: if a developer introduces a bug that violates a guarantee, `dm verify` / `dm build --verified` **blocks compilation** (`exit 1`, emitting no binary) and synthesizes a **concrete counterexample**. Click each realistic bug below to see the compiler reject it:",
            cases: [
              {
                label: "1. Broken rollback",
                errorCode: "V0007",
                intro: "A classic production bug: a developer swaps two lines in `transfer!` and debits `from.balance` **before** checking whether `to.balance.checked_add(amount)` overflows. On overflow, `transfer!` returns `Err(BalanceOverflow)` after already deducting the money.",
                codeTitle: "verified_ledger.dm — transfer! (lines 33-37)",
                stage: "Bug in transfer!",
                bugLines: [2],
                code: "# Bug: debit `from` BEFORE checking if `to` overflows\nfrom.balance -= amount\nnew_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\nto.balance = new_to\nOk(Unit)",
                command: "dm verify verified_ledger.dm",
                output: "error[V0007]: postcondition may be violated in `transfer!`\n  --> verified_ledger.dm:19:3\n   |\n19 |   ensures match res\n   |   ^^^^^^^^^^^^^^^^^ return value may not satisfy `ensures`\n   |\n   = note: required: Err(BalanceOverflow) => from with { balance: from.balance - amount } == from\n   = note: counterexample: amount = 1, from.balance = 1, from.frozen = 0,\n                           to.balance = 18446744073709551615, to.frozen = 0\n   = help: strengthen `transfer!`'s `requires` preconditions or fix the returned value",
                explanation: "Without writing a single unit test, the verifier invented the exact edge case (`to.balance = 18446744073709551615`, i.e. `UInt64::MAX`, `from.balance = 1`, `amount = 1`). It proved that returning `Err(BalanceOverflow)` leaves `from.balance` decremented to `0` — violating atomic rollback `from == old(from)` and destroying funds."
              },
              {
                label: "2. Frozen account",
                errorCode: "V0007",
                intro: "During a refactor, a developer checks only `if from.frozen` and forgets `|| to.frozen`, silently allowing funds to be credited into a frozen account.",
                codeTitle: "verified_ledger.dm — transfer! (line 30)",
                stage: "Bug in transfer!",
                bugLines: [2],
                code: "# Bug: missing `|| to.frozen` guard\nreturn Err(TransferError::AccountFrozen) if from.frozen\nreturn Err(TransferError::InsufficientFunds) if from.balance < amount",
                command: "dm verify verified_ledger.dm",
                output: "error[V0007]: postcondition may be violated in `transfer!`\n  --> verified_ledger.dm:19:3\n   |\n19 |   ensures match res\n   |   ^^^^^^^^^^^^^^^^^ return value may not satisfy the function's `ensures` contract\n   |\n   = note: required: ... if Ok(()) is Ok then !from.frozen && !to.frozen && ...\n   = note: counterexample: amount = 1, from.balance = 1, from.frozen = 0, to.balance = 0, to.frozen = 1\n   = help: strengthen `transfer!`'s `requires` preconditions or fix the returned value",
                explanation: "The compiler immediately discovers a valid execution with `from.frozen = 0` and **`to.frozen = 1`** that returns `Ok(Unit)`, violating `!old(to.frozen)`. Compilation stops until the missing guard is restored."
              },
              {
                label: "3. 10× fee typo",
                errorCode: "V0002",
                intro: "One missing zero in `compute_fee`: the developer types `/ 1_000_u128` instead of `/ 10_000_u128`. Beyond charging a 10× fee, `wide` can now exceed `UInt64::MAX` and silently truncate.",
                codeTitle: "verified_ledger.dm — compute_fee (lines 40-46)",
                stage: "Bug in compute_fee",
                bugLines: [6],
                code: "verified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  # Bug: dropped a zero in the divisor (1_000 instead of 10_000)\n  wide = (amount.to_u128 * bps.to_u128) / 1_000_u128\n  wide.to_u64_exact\nend",
                command: "dm verify verified_ledger.dm",
                output: "error[V0002]: possible integer overflow/underflow or exact integer cast out of bounds in `compute_fee`\n  --> verified_ledger.dm:45:3\n   |\n45 |   wide.to_u64_exact\n   |   ^^^^^^^^^^^^^^^^^ result may fall outside the valid integer range\n   |\n   = note: required: amount * bps / 1000 within UInt64 (0..=UInt64::MAX)\n   = note: counterexample: amount = 1844674407370955162, bps = 1001\n   = help: guard the operation before adding/subtracting/casting (e.g. check bounds or use saturating arithmetic)\n\nerror[V0007]: postcondition may be violated in `compute_fee`\n  --> verified_ledger.dm:41:3\n   |\n41 |   ensures fee <= amount\n   |   ^^^^^^^^^^^^^^^^^^^^^ return value may not satisfy the function's `ensures` contract\n   |\n   = note: required: amount * bps / 1000 <= amount\n   = note: counterexample: amount = 1, bps = 1",
                explanation: "The verifier catches **both bugs at once**: `V0002` synthesizes `amount = 1844674407370955162, bps = 1001` proving `wide.to_u64_exact` overflows `UInt64`, while `V0007` refutes both `fee <= amount` and the exact basis-points formula."
              },
              {
                label: "4. Aliasing / 0",
                errorCode: "M0004",
                intro: "**Callers** cannot bypass the guarantees either: passing the same account twice as `mut` is blocked by MVS in `dm check`, and passing `0_u64` for `PositiveU64` is blocked by the verifier in `dm verify`.",
                codeTitle: "verified_ledger.dm — Invalid callers",
                stage: "Caller bug",
                bugLines: [3, 8],
                code: "# Bug A: mutable aliasing (passing `a` as both source and destination)\ndef bad_self_transfer(mut a: Account) -> Result[Unit, TransferError]\n  transfer!(mut a, mut a, 10_u64)\nend\n\n# Bug B: passing 0_u64 where the contract requires `PositiveU64` (self > 0)\nverified total def bad_zero(mut a: Account, mut b: Account) -> Result[Unit, TransferError]\n  transfer!(mut a, mut b, 0_u64)\nend",
                command: "dm build --verified verified_ledger.dm",
                output: "error[M0004]: cannot pass `mut a` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> verified_ledger.dm:49:20\n   |\n49 |   transfer!(mut a, mut a, 10_u64)\n   |                    ^^^^^ second mutable access to `a` in this call\n   |\n   = help: MVS requires exclusive mutable access: copy/clone one value or split into two separate calls\n\nerror[V0006]: call precondition for `transfer!` is not guaranteed in `bad_zero`\n  --> verified_ledger.dm:53:3\n   |\n53 |   transfer!(mut a, mut b, 0_u64)\n   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ cannot prove `0 > 0` at this call\n   |\n   = note: counterexample: a.balance = 0, a.id = 0, b.balance = 0, b.id = 0\n   = help: check `0 > 0` before calling `transfer!`, or add `requires 0 > 0` to `bad_zero`",
                explanation: "Guarantees are enforced in both directions: the function proves its `ensures` on return, and **every call site** must satisfy both MVS exclusivity (`M0004`) and `where` refinements (`V0006`) before the code can compile."
              }
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "How MVS + Verifier + LLVM 23 reinforce each other here",
            text: "1) Because MVS forbids calling `transfer!(mut a, mut a, 10)`, the verifier knows `from` and `to` are disjoint without you writing `requires from != to`. 2) `compute_fee` proves `wide <= amount <= UInt64::MAX`, so `wide.to_u64_exact` is mathematically guaranteed never to truncate. 3) With `dm build --verified -O3`, LLVM 23 receives `noalias` on `from`/`to`, `willreturn` from `total`, and `@llvm.assume` / `range(...)` metadata from the proved contracts."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if a normal `def` calls a `verified` function, or a function uses floats and I/O?",
            text: "Verification is **opt-in per function**. (1) If a normal unverified `def` calls `transfer!` with a runtime `UInt64`, callers stay ergonomic and runtime contract checks guard the boundary unless disabled, whereas `verified` callers prove `PositiveU64` statically. (2) If a function uses IEEE-754 floats, I/O, or complex loops outside the prover's scope, keep it as a normal `def` and isolate pure or critical invariants inside `verified total def` ([Ch. 5.1](#guide/formal-verification-1))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why doesn't `transfer!(mut from: Account, mut to: Account, amount: PositiveU64)` need `requires from != to` to prove balance conservation?",
        options: [
          "Because the verifier assumes all arguments are distinct by default even if they alias",
          "Because MVS statically forbids passing two overlapping `mut` borrows of the same value at any call site",
          "Because `Account` is automatically cloned on every call",
          "Because `verified` functions cannot mutate more than one parameter"
        ],
        answerIndex: 1,
        explanation:
          "Layer 1 MVS enforces exclusive `mut` access at compile time (`transfer!(mut a, mut a, 10)` is rejected by `dm check`). That disjointness guarantee feeds directly into both `dm verify` and LLVM's `noalias`."
      },
      {
        question: "Which single design rule lets Demantoid achieve zero-GC memory safety without Rust-style `<'a>` lifetime annotations?",
        options: [
          "All structs are allocated in a tracing garbage collector",
          "All values are deep-copied on every function call",
          "Borrowed views (`StrView`, `Bytes`, `view struct`) are second-class and cannot be stored in regular structs",
          "Pointers are checked only at runtime in debug builds"
        ],
        answerIndex: 2,
        explanation:
          "Because second-class views are statically confined to stack frames and parameters (never stored in regular structs), the compiler never needs lifetime parameters (`<'a>`) to track escaping references."
      },
      {
        question: "What external solver installation is required to run `dm verify` on `verified total def` functions?",
        options: [
          "Z3 4.12 or newer on `PATH`",
          "CVC5 and Boogie",
          "None — `demantoid-verify` is a pure-Rust formal verifier built directly into `dm`",
          "LLVM's Alive2 plugin"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid ships a native pure-Rust verifier (exact LIA, Gomory cuts, bitwise reasoning, McCarthy ROW arrays, counterexamples) with zero external SMT dependencies."
      },
      {
        question: "In `compute_fee`, why does `wide.to_u64_exact` pass `dm verify` without a runtime bounds check?",
        options: [
          "`to_u64_exact` silently truncates upper bits like a C cast",
          "Because `BasisPoints` refines `bps <= 10_000`, so `(amount * bps) / 10_000 <= amount <= UInt64::MAX` is proved statically",
          "Because `UInt128` division always fits in `UInt64`",
          "Because `total` disables overflow checking"
        ],
        answerIndex: 1,
        explanation:
          "The verifier tracks the refinement `bps <= 10_000` and proves that `wide <= amount <= UInt64::MAX`, discharging the `to_u64_exact` non-truncation obligation."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 0.2: INSTALLATION, FIRST PROJECT & 15-MINUTE TOUR
  // ===========================================================================
  {
    slug: "install-and-tour",
    part: "bloque-0",
    number: "0.2",
    title: "Installation, First Project & 15-Minute Tour",
    shortTitle: "Install & 15-Min Tour",
    level: "Beginner",
    readMinutes: 15,
    cardSummary:
      "Prerequisites, installing `dm` on Linux/macOS/source, scaffolding with `dm init`, the 5 day-one commands, and a complete verified 15-minute language tour.",
    summary:
      "Get the `dm` toolchain running, scaffold your first project with `dm init`, learn `demantoid.toml` and the 5 essential day-one commands, and walk through a complete, verified 15-minute tour of Demantoid's core features.",
    badges: ["CLI dm", "Setup", "15-Min Tour", "Verified"],
    sections: [
      {
        id: "prerequisites-and-install",
        title: "Prerequisites & Installation",
        blocks: [
          {
            type: "p",
            text: "The `dm` compiler, its native formal verifier, and the `demantoid-rt` runtime are implemented in Rust. Native code generation invokes **LLVM 23** (`clang`, `opt`, `llc`) and links statically against `libdemantoid_rt.a`."
          },
          {
            type: "table",
            caption: "System prerequisites for building and running Demantoid programs",
            headers: ["Component", "Requirement", "Role"],
            rows: [
              ["**Rust Toolchain**", "`rustc` & `cargo` (recent stable)", "Builds the `dm` workspace (`demantoid-cli` + `demantoid-rt`)."],
              ["**LLVM 23 / Clang**", "`clang`, `opt`, `llc` on `PATH`", "Optimizes LLVM IR and emits native binaries (`dm build`, `dm run`, `dm test`, `dm bench`)."],
              ["**Optional C Libraries**", "`libssl`/`libcrypto` (OpenSSL), `libsqlite3`", "Auto-linked **only** when a program imports `std.net.tls` / `std.net.http` (HTTPS) or `std.data.sqlite`."]
            ]
          },
          {
            type: "tabs",
            title: "Install the `dm` toolchain",
            tabs: [
              {
                label: "Linux (Debian / Ubuntu / Arch / Fedora)",
                intro: "Install LLVM 23/Clang, Rust, and optional OpenSSL/SQLite headers, then build and symlink `dm` into `~/.local/bin`.",
                lang: "bash",
                title: "Linux setup",
                code: "# Debian / Ubuntu (adjust llvm-23 if using apt.llvm.org)\nsudo apt-get update && sudo apt-get install -y clang lld llvm libssl-dev libsqlite3-dev\n\n# Arch Linux\n# sudo pacman -S clang llvm lld openssl sqlite\n\n# Clone and build release compiler + runtime\ngit clone https://github.com/Infinibay/demantoid.git\ncd demantoid\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# Put `dm` on your PATH\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\ndm --version"
              },
              {
                label: "macOS (Homebrew)",
                intro: "Install LLVM and optional libraries via Homebrew, ensure Homebrew's LLVM bin directory is on `PATH`, and build `dm`.",
                lang: "bash",
                title: "macOS setup",
                code: "# Install LLVM + optional TLS/SQLite libraries\nbrew install llvm openssl@3 sqlite\n\n# Put Homebrew LLVM first on PATH (add to ~/.zshrc)\nexport PATH=\"$(brew --prefix llvm)/bin:$PATH\"\n\n# Clone and build release compiler + runtime\ngit clone https://github.com/Infinibay/demantoid.git\ncd demantoid\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# Symlink `dm` into /usr/local/bin or ~/.local/bin\nmkdir -p ~/.local/bin\nln -sf \"$(pwd)/target/release/dm\" ~/.local/bin/dm\ndm --version"
              },
              {
                label: "Building from Source & Full Verification",
                intro: "If you are hacking on the compiler or want to verify the entire 67-module stdlib and 350+ native theorems locally:",
                lang: "bash",
                title: "Build + full workspace test suite",
                code: "# 1. Build optimized CLI and pure-Rust runtime\ncargo build --release -p demantoid-cli -p demantoid-rt\n\n# 2. Run the full workspace suite (compiler, verifier, LSP, stdlib, E2E)\ncargo test --workspace\n\n# 3. Sanity-check CLI subcommands\n./target/release/dm --help"
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Zero environment variables required",
            text: "`dm` automatically discovers `std/` and `libdemantoid_rt.a` by walking up from the current working directory and, if not found there, walking up from the resolved path of the `dm` binary itself (following symlinks)."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if my distro ships an older LLVM or I'm on Windows?",
            text: "**LLVM 23** (or a recent Clang compatible with the emitted IR) is recommended. On Ubuntu/Debian with older distro repositories, install a modern release from **apt.llvm.org** and ensure `clang`, `opt`, and `llc` are on your `PATH`. On **Windows**, the supported setup is **WSL2** with a Linux distribution following the Linux tab above."
          }
        ]
      },
      {
        id: "first-project-and-commands",
        title: "First Project (`dm init`), `demantoid.toml` & Day-One Commands",
        blocks: [
          {
            type: "p",
            text: "Create a new project with `dm init my_app`. It generates a minimal manifest, an executable entrypoint, a starter test suite, and a `specs/` directory for contract lockfiles:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Scaffolding and running your first project",
            code: "$ dm init my_app\nCREATED my_app/demantoid.toml\nCREATED my_app/src/main.dm\nCREATED my_app/tests/main_test.dm\nCREATED my_app/specs/.keep\nInitialized Demantoid project `my_app` in my_app\n\n$ cd my_app\n$ dm run"
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml — Package manifest & verification gate",
            code: "[package]\nname = \"my_app\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\"",
            caption: "`verify_gate = true` enforces formal verification in release/CI flows; `specs_lock` pins SHA-256 hashes of all `requires`/`ensures` contracts so specs cannot silently weaken."
          },
          {
            type: "p",
            text: "The full CLI has 14 subcommands (covered in detail in [Ch. 7.2](#guide/tooling-bench-fmt-lsp)), but **five commands** cover 95% of your day-one workflow:"
          },
          {
            type: "table",
            caption: "The 5 essential day-one `dm` commands",
            headers: ["Command", "What it does", "Typical invocation"],
            rows: [
              ["`dm check`", "Resolves imports and checks types, MVS exclusivity (`mut`/`take`), 2nd-class views, exhaustive `match`, and `no_alloc`.", "`dm check src/main.dm`"],
              ["`dm verify`", "Runs the native pure-Rust formal verifier on all `verified`/`total` contracts and struct `invariant`s.", "`dm verify src/main.dm`"],
              ["`dm run`", "Compiles natively (default `-O1` for fast iteration) and runs the resulting binary (auto-resolving `demantoid.toml` entry when no file is given).", "`dm run -- --verbose`"],
              ["`dm test`", "Discovers and natively executes all `*_test.dm` and `*_spec.dm` suites with `#[cfg(test)]` enabled.", "`dm test tests/`"],
              ["`dm fmt`", "Formats `.dm` files into canonical 2-space Ruby style (`--check` fails CI on diffs).", "`dm fmt src/main.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Fail-closed builds with `--verified`",
            text: "Passing `--verified` to `dm build` or `dm run` runs `dm verify` first and **aborts code generation** if any theorem fails. At `-O2`/`-O3`, `--verified` also feeds proved invariants into LLVM 23 as `@llvm.assume` and `range(...)` metadata — see [Ch. 5.3](#guide/llvm-proof-optimization)."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if `specs/specs.lock` doesn't exist yet or my file has zero `verified` functions?",
            text: "If your file has no `verified` functions or `invariant`s yet, `dm verify` succeeds cleanly reporting **`0/0` theorems**. `specs/specs.lock` is generated the first time you run `dm verify --write-lock specs/specs.lock` and verified afterward in CI via `dm verify --check-lock specs/specs.lock`."
          }
        ]
      },
      {
        id: "fifteen-minute-tour",
        title: "The 15-Minute Language Tour",
        blocks: [
          {
            type: "p",
            text: "Every Demantoid file starts with a `module` name, defines an entry point `def main`, and prints lines with parenless `puts`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "hello.dm — Minimal Hello, World! (run with `dm run hello.dm`)",
            doctest: true,
            code: "module Hello\n\ndef main\n  puts \"Hello, Demantoid!\"\nend",
            caption: "`module Hello` declares the file's namespace (it does not have to match the `.dm` filename literally), `def main` returns `Unit` (exit code `0`; write `def main -> Int64` when you need an explicit exit code), and `puts` prints a line with a trailing newline."
          },
          {
            type: "p",
            text: "Now let's step up to a single, self-contained Demantoid program that exercises the core building blocks you will use every day: **structs**, **enums**, **`Option`/`Result` + prefix `try`**, **Ruby ranges (`..` vs `...`)**, **zero-GC inlined blocks (`it`)**, **exclusive `mut`**, and a **`verified total def`** contract."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Data modeling (`struct` & `enum`):** `Item` owns its `String` field (no GC, freed deterministically via RAII); `RestockError` is a closed algebraic type checked exhaustively by `match`.",
              "**Exclusive `mut` + `verified total def`:** `restock!(mut item: Item, added: UInt64)` mutates `item` in place (indicated by both the `!` naming convention and the explicit `mut` keyword at declaration and call site) and proves overflow safety plus exact state preservation on error.",
              "**Error propagation (`try`) & fallbacks (`or return`, `??`):** `try restock!(mut item, qty)` propagates `Err` early like Rust's `?` (leaving `?` exclusively for boolean predicates like `empty?`). `find_first_over(...) ?? 0` lazily unwraps `Option[Int64]`.",
              "**Ruby ranges & zero-GC blocks:** `0...shipments.size` is half-open `[0, n)` (ideal for indexing); `1..5` is inclusive `[1, 5]`. `scores.select { it >= 80 }.map { it + 5 }` uses implicit `it` and compiles with zero closure heap allocation."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "inventory_tour.dm — Complete standalone 15-minute tour (checked & verified)",
            doctest: true,
            verify: true,
            code: "module InventoryTour\n\n# 1. Structs & Algebraic Data Types (payload enums)\nstruct Item\n  sku: String\n  stock: UInt64\n  unit_cents: UInt64\nend\n\nenum RestockError = NegativeDelta | Overflow\n\n# 2. Formally verified, total function with MVS exclusive `mut`\nverified total def restock!(mut item: Item, added: UInt64) -> res: Result[UInt64, RestockError]\n  ensures match res\n    when Ok(total)\n      item.stock == total && total == old(item.stock) + added\n    when Err(_)\n      item.stock == old(item.stock)\n  end\n\n  return Err(RestockError::NegativeDelta) if added == 0\n  next_stock = item.stock.checked_add(added) or return Err(RestockError::Overflow)\n  item.stock = next_stock\n  Ok(next_stock)\nend\n\n# 3. Result + prefix `try`, Option fallback with ??, Ruby ranges & zero-GC blocks\ndef batch_restock(mut item: Item, shipments: Array[UInt64]) -> Result[UInt64, RestockError]\n  for i in 0...shipments.size\n    qty = shipments[i]\n    next if qty == 0\n    try restock!(mut item, qty)\n  end\n  Ok(item.stock)\nend\n\ndef find_first_over(values: Array[Int64], threshold: Int64) -> Option[Int64]\n  for v in values\n    return Some(v) if v > threshold\n  end\n  None\nend\n\ndef main\n  mut widget = Item.new(sku: \"DM-01\", stock: 10, unit_cents: 450)\n  shipments: Array[UInt64] = [5, 0, 12]\n\n  match batch_restock(mut widget, shipments)\n    when Ok(total) then puts \"#{widget.sku}: stock=#{total}\"\n    when Err(_)    then puts \"restock failed\"\n  end\n\n  # Ruby ranges: `1..5` is inclusive [1, 5]; `0...5` is exclusive [0, 5)\n  mut sum = 0\n  for n in 1..5\n    sum += n\n  end\n\n  # Zero-GC inlined blocks with implicit `it` and `do |x|`\n  scores = [72, 95, 88, 61, 100]\n  curved = scores.select { it >= 80 }.map { it + 5 }\n  best = find_first_over(curved, 95) ?? 0\n  puts \"sum=#{sum}, curved=#{curved.size}, best=#{best}\"\nend",
            caption: "Save as `inventory_tour.dm` and run `dm verify inventory_tour.dm` (1/1 theorem PASS) followed by `dm run inventory_tour.dm` -> prints `DM-01: stock=27` and `sum=15, curved=3, best=100`."
          },
          {
            type: "callout",
            kind: "info",
            title: "Where to go next",
            text: "If you already know Rust, Go, Ruby, TypeScript, or C++, jump straight to [Ch. 0.3](#guide/coming-from-other-languages) to map your existing mental models. Otherwise, continue into [Block 1 · Syntax & Primitives](#guide/syntax-and-primitives)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What does `dm run --verified src/main.dm` do if a `verified` function fails its `ensures` postcondition?",
        options: [
          "It prints a warning and runs the binary with extra runtime assertions",
          "It aborts compilation before generating or running any binary",
          "It falls back to an interpreter",
          "It silently skips the failing theorem"
        ],
        answerIndex: 1,
        explanation:
          "`--verified` is a fail-closed gate: `dm build --verified` and `dm run --verified` refuse to emit a native binary if any proof obligation fails."
      },
      {
        question: "In `inventory_tour.dm`, why does `batch_restock` loop over `0...shipments.size` instead of `0..shipments.size`?",
        options: [
          "`...` is inclusive and `..` is exclusive",
          "`0...n` is half-open `[0, n)` (excluding `n`), whereas `0..n` is inclusive `[0, n]` and would index out of bounds at `n`",
          "`..` only works with `Int64`, not `Size`",
          "`...` iterates in reverse order"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid uses Ruby-style range semantics everywhere: `a..b` and `a..=b` are inclusive `[a, b]`, while `a...b` is half-open `[a, b)`."
      },
      {
        question: "Which command discovers and runs `*_test.dm` and `*_spec.dm` files natively with `#[cfg(test)]` enabled?",
        options: [
          "`dm check --run-tests`",
          "`dm verify --test`",
          "`dm test`",
          "`dm run tests/`"
        ],
        answerIndex: 2,
        explanation:
          "`dm test` recursively discovers `*_test.dm` and `*_spec.dm` suites, enables `#[cfg(test)]`, compiles natively, and runs them."
      },
      {
        question: "Why does `demantoid.toml` include `specs_lock = \"specs/specs.lock\"` under `[verify]`?",
        options: [
          "To lock third-party dependency versions like `Cargo.lock`",
          "To pin SHA-256 hashes of formal contracts so `requires`/`ensures` cannot be silently weakened",
          "To cache LLVM object files between builds",
          "To configure the LSP port number"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` stores SHA-256 fingerprints of your formal specifications (`dm verify --check-lock specs/specs.lock`), guarding against accidental or unauthorized spec drift."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 0.3: COMING FROM RUST, GO, RUBY, TYPESCRIPT, OR C++
  // ===========================================================================
  {
    slug: "coming-from-other-languages",
    part: "bloque-0",
    number: "0.3",
    title: "Coming from Rust, Go, Ruby, TypeScript, or C++",
    shortTitle: "From Other Languages",
    level: "Intermediate",
    readMinutes: 12,
    cardSummary:
      "Fast mental-model bridges from Rust, Go, Ruby/TypeScript, and C/C++, plus the Top 6 Gotchas that trip up newcomers on day one.",
    summary:
      "Translate your existing instincts cleanly into idiomatic Demantoid. Side-by-side mental-model bridges for Rust, Go, Ruby/TypeScript, and C/C++ engineers, followed by the Top 6 Gotchas for newcomers.",
    badges: ["Rust", "Go", "Ruby / TS", "C / C++"],
    sections: [
      {
        id: "mental-model-bridges",
        title: "Mental-Model Bridges by Background",
        blocks: [
          {
            type: "p",
            text: "Demantoid borrows its best ideas from five ecosystems and strips away their friction points. Pick the tab matching your primary background to see how familiar patterns map directly into Demantoid."
          },
          {
            type: "concept",
            why: "Most early friction when learning a new language comes from carrying over syntactic habits (like `?` for error propagation or `0..n` for exclusive ranges) rather than from the underlying concepts.",
            when: "Read the tab for your main language now, then bookmark the Top 6 Gotchas table at the end of this chapter for your first week.",
            how: "Every Demantoid pattern below compiles to native LLVM 23 machine code with zero GC and deterministic RAII."
          },
          {
            type: "tabs",
            title: "Choose your background",
            tabs: [
              {
                label: "From Rust",
                intro: "Keep zero-cost abstractions, RAII, ADTs, and exclusive mutability — drop `<'a>` lifetimes, `Rc<RefCell<T>>`, and `Pin`. Use `mut`/`take` for ownership, `indirect`/`Box[T]` for owned trees, `Pool[T]`/`Handle[T]?` + `pool.at(h)` for graphs, prefix `try` instead of postfix `?`, and `0...n` for half-open ranges.",
                lang: "dm",
                title: "Rust instincts -> Idiomatic Demantoid",
                code: "# Rust:  fn deposit(acc: &mut Account, amt: u64) -> Result<u64, Err>\n# Demantoid: explicit `mut` at param AND call site; no `&mut`, no `<'a>`\ndef deposit!(mut acc: Account, amt: UInt64) -> Result[UInt64, StrView]\n  next_bal = acc.balance.checked_add(amt) or return Err(\"overflow\")\n  acc.balance = next_bal\n  Ok(next_bal)\nend\n\n# Rust:  let v = parse(s)?;   // postfix ?\n# Demantoid: prefix `try` (`?` is strictly for boolean predicates like `empty?`)\ndef load_total(raw: StrView, mut acc: Account) -> Result[UInt64, StrView]\n  amt = try raw.trim.parse_u64.map_err(|_| \"bad int\")\n  try deposit!(mut acc, amt)\nend\n\n# Rust:  enum Expr { Lit(i64), Add(Box<Expr>, Box<Expr>) }  (owned tree)\n# Demantoid: `indirect enum` (Layer 1, single owner, 0 Pool, recursive RAII)\n#   indirect enum Expr = | Lit(Int64) | Add(Expr, Expr)\n\n# Rust:  Rc<RefCell<Node>> or Arena indices for graphs / parent pointers\n# Demantoid: Layer 4 Pool[T] + Handle[T]? (8 B niche) + `pool.at(h)` cursor\n#   pool = Pool[Node].new\n#   h    = pool.insert!(node)\n#   if cur = pool.at(h) then cur.parent?.name ?? \"root\" end\n\n# Rust:  for i in 0..n   (exclusive)\n# Demantoid: `0...n` is exclusive [0, n); `0..n` is inclusive [0, n]!\ndef sum_prefix(xs: Array[Int64]) -> Int64\n  mut total = 0\n  for i in 0...xs.size\n    total += xs[i]\n  end\n  total\nend"
              },
              {
                label: "From Go",
                intro: "Keep clean, readable imperative code and composition over inheritance — gain zero GC pauses, exhaustive ADTs (`Result`/`Option`), `try` propagation, explicit traits with `impl Trait via @field`, and structured `task_scope` concurrency that never leaks goroutines.",
                lang: "dm",
                title: "Go instincts -> Idiomatic Demantoid",
                code: "# Go:   val, err := parsePort(s); if err != nil { return 0, err }\n# Demantoid: `Result[T, E]` + prefix `try` (zero `if err != nil` ladders)\nenum ConfigError = BadPort | OutOfRange\n\ndef parse_port(raw: StrView) -> Result[UInt16, ConfigError]\n  n = try raw.trim.parse_u64.map_err(|_| ConfigError::BadPort)\n  return Err(ConfigError::OutOfRange) if n == 0 || n > 65_535\n  Ok(n.to_u16)\nend\n\n# Go:   struct embedding for composition\n# Demantoid: explicit trait delegation via `impl Trait via @field`\ntrait Logger\n  def info(msg: StrView)\nend\n\nstruct StdLogger end\nimpl Logger for StdLogger\n  def info(msg: StrView) = puts \"[INFO] #{msg}\"\nend\n\nstruct Service\n  log: StdLogger\nend\nimpl Logger for Service via @log\n\n# Go:   go worker() + sync.WaitGroup (easy to leak or forget Done)\n# Demantoid: structured `task_scope` — auto-joins all threads before scope exit\ndef parallel_sum(a: Array[Int64], b: Array[Int64]) -> Int64\n  mut out = 0\n  task_scope do |scope|\n    t1 = scope.spawn { a.sum }\n    t2 = scope.spawn { b.sum }\n    out = t1.join + t2.join\n  end\n  out\nend"
              },
              {
                label: "From Ruby / TypeScript",
                intro: "Almost all of your favorite expressive idioms carry straight over — `do |x|`, `it`, `&:size`, `with`, `{ host, port } = cfg`, `?.`, `??`, default params, and `\"#{expr}\"` interpolation — except everything is statically typed and compiled to native LLVM 23 machine code with zero GC.",
                lang: "dm",
                title: "Ruby / TypeScript instincts -> Idiomatic Demantoid",
                code: "struct ServerConfig\n  host: String\n  port: Int64\n  tls:  Bool\nend\n\n# Default params + named overrides (TypeScript/Ruby style)\ndef endpoint(host: StrView, port: Int64 = 8080) -> String\n  \"#{host}:#{port}\"\nend\n\ndef demo_ergonomics(override_port: Option[Int64])\n  base = ServerConfig.new(host: \"0.0.0.0\", port: 8080, tls: false)\n\n  # Functional struct update (`with`) + field destructuring (`{ a, b } = s`)\n  prod = base with { port: override_port ?? 443, tls: true }\n  { host, port } = prod\n  puts endpoint(host, port)\n\n  # Zero-GC inlined blocks: `it`, `do |x|`, `&:size`, and pipeline `|>`\n  words = [\"demantoid\", \"mvs\", \"llvm\", \"verified\"]\n  lengths = words.select { it.size >= 4 }.map(&:size)\n  puts \"count=#{lengths.size}\"\nend"
              },
              {
                label: "From C / C++",
                intro: "Keep `no_alloc`, exact `#[repr(C, align(N))]` layouts, native SIMD (`u8x16`..`f64x4`), MMIO, and deterministic RAII (`Drop`/`defer`) — eliminate silent UB, header include hell, and un-audited unsafe casts. Every C symbol lives in `extern_spec` and every unsafe call is isolated in `trusted(reason: \"...\")` and listed by `dm audit`.",
                lang: "dm",
                title: "C / C++ instincts -> Idiomatic Demantoid",
                code: "no_alloc\n\n# Exact C ABI layout + explicit cache-line alignment\n#[repr(C, align(64))]\nstruct PacketHeader\n  magic:   UInt32\n  length:  UInt16\n  flags:   UInt16\nend\n\n# Native SIMD (`Vec[T, N]` aliases) with zero intrinsics boilerplate\ndef add_scaled_f32x4(a: f32x4, b: f32x4, k: Float32) -> f32x4\n  a + b * f32x4.splat(k)\nend\n\n# Explicit, auditable C FFI boundary (tracked by `dm audit --json`)\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\ndef safe_hypot(x: Float64, y: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure and total for IEEE-754 Float64\") do\n    libm.c_hypot(x, y)\n  end\nend"
              }
            ]
          }
        ]
      },
      {
        id: "idiom-translations",
        title: "Quick Idiom Translation Matrix",
        blocks: [
          {
            type: "p",
            text: "Use this cheat sheet to locate the Demantoid equivalent of everyday constructs and jump straight to the chapter that covers it in depth:"
          },
          {
            type: "table",
            caption: "Everyday idioms translated into Demantoid",
            headers: ["Concept", "Rust / Go / TS / C++", "Demantoid", "Chapter"],
            rows: [
              ["Mutable borrow", "`&mut x` (Rust) / `*T` (Go/C++)", "`mut x` (exclusive, non-aliasing)", "[Ch. 3.1](#guide/mvs-ownership-raii)"],
              ["Move / consume", "`move` / by-value (Rust) / `std::move`", "`take x` (explicit ownership transfer)", "[Ch. 3.1](#guide/mvs-ownership-raii)"],
              ["Error propagation", "`expr?` (Rust) / `if err != nil` (Go)", "`try expr` or `expr or return Err(e)`", "[Ch. 2.3](#guide/error-handling)"],
              ["Nullish coalescing", "`a ?? b` (TS) / `.unwrap_or_else` (Rust)", "`opt ?? fallback` and `opt ??= init`", "[Ch. 2.3](#guide/error-handling)"],
              ["String slice vs owned", "`&str` vs `String` (Rust) / `string_view`", "`StrView` (2nd-class) vs `String` (COW+SSO)", "[Ch. 2.4](#guide/strings-and-views)"],
              ["Half-open range", "`0..n` (Rust) / `for (i=0; i<n; i++)`", "`0...n` (`0..n` is **inclusive**!)", "[Ch. 1.2](#guide/control-flow-and-matching)"],
              ["Owned recursive trees / ASTs", "`Box<T>` (Rust) / `unique_ptr<T>` (C++)", "`indirect enum` / `indirect Node?` / `Box[T]`", "[Ch. 3.3](#guide/regions-and-pools)"],
              ["Graphs / parent ptrs", "`Rc<RefCell<T>>` / `shared_ptr`", "`Pool[T]` + `Handle[T]?` + `pool.at(h)`", "[Ch. 3.3](#guide/regions-and-pools)"],
              ["Cleanup on scope exit", "`defer` (Go) / `Drop` (Rust/C++)", "Both `defer ... end` and `impl Drop` (LIFO)", "[Ch. 3.1](#guide/mvs-ownership-raii)"],
              ["Unsafe / FFI isolation", "`unsafe { ... }` / `extern \"C\"`", "`extern_spec` + `trusted(reason: \"...\")` + `dm audit`", "[Ch. 4.4](#guide/c-ffi-and-audit)"]
            ]
          }
        ]
      },
      {
        id: "top-six-gotchas",
        title: "Top 6 Gotchas for Newcomers",
        blocks: [
          {
            type: "p",
            text: "Almost every day-one compiler error experienced developers hit in Demantoid falls into one of these six deliberate design choices:"
          },
          {
            type: "table",
            caption: "Top 6 gotchas and their idiomatic Demantoid fixes",
            headers: ["#", "Gotcha", "Why Demantoid does this", "Idiomatic fix"],
            rows: [
              [
                "**1**",
                "**`0..n` is inclusive `[0, n]`** (Rust/Swift devs expect exclusive)",
                "Matches Ruby uniformly across `for`, `in`, `match`, `forall`, and slicing.",
                "Use `0...n` for half-open `[0, n)` loops, slices, and `forall` bounds."
              ],
              [
                "**2**",
                "**No postfix `?` error propagation** (`parse(s)?` fails to parse)",
                "`?` is reserved exclusively for boolean predicate names (`empty?`, `valid?`, `some?`) and `T?` / `?.`.",
                "Use prefix `try parse(s)` or `parse(s) or return Err(e)`."
              ],
              [
                "**3**",
                "**No unary bitwise NOT `~`** (`~x` is a lex error)",
                "Avoids width-ambiguous negation bugs across signed/unsigned integer widths.",
                "Use an explicit XOR mask: `x ^ 0xFFFFFFFF_u32` or `b ^ 255_u8`."
              ],
              [
                "**4**",
                "**`StrView` cannot be stored in regular `struct` fields**",
                "`StrView` (and `Bytes` / `view struct`) are 2nd-class stack-confined views — the rule that eliminates `<'a>` lifetimes.",
                "Store owned `String` in regular `struct`s, or declare a `view struct` for temporary zero-copy parsers."
              ],
              [
                "**5**",
                "**`mut` is required at the call site too** (and cannot alias)",
                "Makes every mutation visually obvious at the call site and enforces Layer 1 disjointness.",
                "Call `restock!(mut item, 5)` — never pass the same variable to two `mut` parameters."
              ],
              [
                "**6**",
                "**Private by default & `as_cstr` requires owned `String`**",
                "Prevents accidental API leaks; `StrView` slices are not guaranteed `\\0`-terminated, whereas owned `String` is.",
                "Export with `pub def`/`pub struct`, and convert `StrView` with `view.to_string.as_cstr` at C FFI boundaries."
              ]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Three quick follow-up questions raised by these examples",
            text: "(1) **Why is `Result[UInt64, StrView]` legal if `struct { s: StrView }` isn't?** Stack-only wrappers like `Option`/`Result` remain second-class (cannot be stored in heap structs), and returning a view into a *local* `String` is still rejected with `M0005`. (2) **Does `try` throw exceptions, and how does `task_scope` run?** Demantoid has no exceptions: `try` strictly propagates `Result`/`Option`, and `task_scope` runs OS threads with automatic join on scope exit (read-only captures unless explicitly moved with `take`). (3) **Does `pub struct` expose all fields?** `pub struct` makes the type visible across modules, while fields follow visibility rules ([Ch. 2.6](#guide/modules-attributes-projects))."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Ready for Block 1",
            text: "Now that your toolchain is installed and your mental model is calibrated, head into [Block 1 · Syntax, Types & Primitives](#guide/syntax-and-primitives) to master Demantoid's full type system, operators, and ergonomics."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "A Rust developer writes `val = parse_id(raw)?` in Demantoid and gets a syntax error. What is the idiomatic Demantoid equivalent?",
        options: [
          "`val = unwrap parse_id(raw)`",
          "`val = try parse_id(raw)`",
          "`val = parse_id(raw)!`",
          "`val = catch parse_id(raw)`"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid uses prefix `try` for `Result` error propagation (and reserves `?` strictly for boolean predicate suffixes like `empty?` and optional chaining `?.`)."
      },
      {
        question: "You try to store `name: StrView` inside a regular `struct User` and `dm check` rejects it. Why, and what should you use instead?",
        options: [
          "`StrView` is deprecated; use `Str`",
          "`StrView` is a 2nd-class view confined to the stack/params to avoid `<'a>` lifetimes; store owned `String` in `struct User` (or use `view struct` for temporary views)",
          "`StrView` only works in `no_alloc` modules",
          "`StrView` requires `mut` on the struct field"
        ],
        answerIndex: 1,
        explanation:
          "Regular structs own their data (`String`, backed by COW+SSO). `StrView` is a second-class non-storable view, which is how Demantoid achieves zero-GC safety without lifetime annotations."
      },
      {
        question: "How do you compute the bitwise complement of a `UInt32` variable `mask` in Demantoid?",
        options: [
          "`~mask`",
          "`!mask`",
          "`mask ^ 0xFFFFFFFF_u32`",
          "`not(mask)`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid intentionally omits unary `~`; bitwise inversion is written explicitly with XOR masks such as `mask ^ 0xFFFFFFFF_u32`."
      },
      {
        question: "What is Demantoid's idiomatic replacement for Rust's `Rc<RefCell<Node>>` or C++'s `std::shared_ptr<Node>` when building graphs with parent pointers?",
        options: [
          "Raw `RawPtr` inside `trusted` blocks",
          "Layer 4 generational `Pool[Node]` + `Handle[Node]`",
          "Global mutable arrays",
          "Recursive `Option[Node]` fields"
        ],
        answerIndex: 1,
        explanation:
          "`Pool[T]` + `Handle[T]` provides safe, cache-friendly, cycle-free graph and tree ownership without reference counting or `<'a>` lifetimes."
      }
    ]
  }
];
