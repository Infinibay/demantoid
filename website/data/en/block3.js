// Demantoid Interactive Documentation — Block 3: 5-Layer MVS Memory Safety
// Chapters 3.1 – 3.4:
//   - 3.1 (`mvs-ownership-raii`): Layer 1 — MVS Ownership, mut/take/uses & LIFO RAII
//   - 3.2 (`second-class-views`): Layer 2 — Second-Class Views (StrView, Bytes, view struct)
//   - 3.3 (`regions-and-pools`): Layers 3 & 4 — Lexical region Arenas, Pool[T]/Handle[T] & Shared[T]
//   - 3.4 (`no-alloc-and-dme`): Bare-Metal no_alloc & the Demantoid Memory Engine (DME)
// Loaded before website/data/en/guide.js

window.DEMANTOID_BLOCK3_EN = [
  // ===========================================================================
  // CHAPTER 3.1: LAYER 1 — MVS OWNERSHIP, mut/take/uses & LIFO RAII
  // ===========================================================================
  {
    slug: "mvs-ownership-raii",
    part: "bloque-3",
    number: "3.1",
    title: "Layer 1: MVS Ownership, `mut`/`take`/`uses` & LIFO RAII",
    shortTitle: "MVS Ownership & RAII",
    level: "Intermediate",
    readMinutes: 14,
    cardSummary:
      "Demantoid's Mutable Value Semantics (MVS) gives you deterministic zero-GC memory safety without `<'a>` lifetimes: exclusive `mut` (-> LLVM `noalias`), explicit `take`, partial `uses(@field)` borrows, and LIFO RAII via `Drop` and `defer`.",
    summary:
      "How Demantoid replaces garbage collection and viral `<'a>` lifetime parameters with a 5-layer Mutable Value Semantics (MVS) architecture. Covers the 4 parameter modes (`x: T`, `mut x: T`, `take x: T`, `uses(...)`), real compiler rejection diagnostics for aliasing and projected mutability, and deterministic LIFO cleanup with `impl Drop` and `defer`.",
    badges: ["MVS Layer 1", "mut / take / uses", "Zero <'a>", "LIFO RAII", "LLVM noalias"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.1.1 The 5-Layer MVS Architecture (+ no_alloc)
      // -----------------------------------------------------------------------
      {
        id: "five-layer-architecture",
        title: "The 5-Layer MVS Architecture (+ `no_alloc`)",
        blocks: [
          {
            type: "concept",
            why: "Systems programmers have long faced a three-way compromise: manual C/C++ pointers prone to use-after-free and aliasing UB, a Garbage Collector (Go/Java) with latency pauses and RAM overhead, or viral `<'a>` lifetime annotations (Rust) propagating through structs, traits, and closures.",
            when: "MVS is always active in every Demantoid program. Reach for Layer 1 (value ownership + RAII) by default, and step up to Layers 2–5 or `no_alloc` only when your specific pattern—zero-copy parsing, request arenas, cyclic graphs, multi-core concurrency, or bare metal—calls for it.",
            how: "Instead of tracking arbitrary reference graphs across the heap, Demantoid enforces three local, decidable rules: persistent structs always own their fields, `mut` parameters are strictly non-aliasing, and borrowed views are second-class stack values that can never escape."
          },
          {
            type: "table",
            caption: "The 5-layer MVS memory safety architecture + bare-metal `no_alloc`",
            headers: ["Layer", "Primitives", "Problem solved", "Runtime cost", "What it eliminates"],
            rows: [
              [
                "**Layer 1 · Ownership + RAII**",
                "`x: T`, `mut x: T`, `take x: T`, `uses(@f)`, `impl Drop`, `defer`",
                "Deterministic lifecycle of memory, files, sockets, and locks.",
                "**0** *(direct LIFO destruction)*",
                "Leaks, double-free, use-after-move, and mutable aliasing."
              ],
              [
                "**Layer 2 · 2nd-Class Views**",
                "`StrView`, `Bytes`, `Slice[T]`, `view struct`, `view def`",
                "Zero-copy parsing and slicing over buffers and strings ([Ch. 3.2](#guide/second-class-views)).",
                "**0** *(16B/8B in registers)*",
                "Dangling references and `<'a>` annotations on structs/signatures."
              ],
              [
                "**Layer 3 · Lexical Regions**",
                "`region do |arena| ... end`",
                "Phase-scoped scratch allocations for requests, frames, or compiler passes ([Ch. 3.3](#guide/regions-and-pools)).",
                "O(1) bump + O(1) bulk free",
                "Heap fragmentation and thousands of individual `free()` calls."
              ],
              [
                "**Layer 4 · Generational Pools**",
                "`Pool[T]` + `Handle[T]` *(8B, `Copy`)*, `Shared[T]`",
                "Cyclic graphs, parent-linked trees, ASTs, and shared read-only configs ([Ch. 3.3](#guide/regions-and-pools)).",
                "Cache-contiguous + gen check",
                "`Rc<RefCell<T>>`, reference cycles, and ABA stale-handle bugs."
              ],
              [
                "**Layer 5 · Structured Concurrency**",
                "`task_scope`, `Channel[T]`, `Locked[T]`, `AtomicI64`, `PollSet`",
                "True multi-core OS-thread parallelism (`pthreads`) and event reactors ([Ch. 4.1](#guide/concurrency-task-scope)).",
                "Native OS threads + C11 atomics",
                "Orphaned threads and data races on local variables."
              ],
              [
                "**Bare-Metal Mode**",
                "`no_alloc`, `FixedArray[T, N]`, 9 `no_alloc` stdlib modules",
                "OS kernels, MMIO drivers, IRQs, embedded firmware, and Wasm32 ([Ch. 3.4](#guide/no-alloc-and-dme)).",
                "**0 heap** *(100% stack/static)*",
                "Any hidden `malloc`/`free` call at compile time."
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Multiplier effect on Formal Verification and LLVM 23",
            text: "Because MVS guarantees at compile time that two `mut` parameters never alias the same memory, the native formal verifier ([Ch. 5.1](#guide/formal-verification-1)) lowers in-place mutations to pure functional logic without separation logic, and the backend ([Ch. 5.3](#guide/llvm-proof-optimization)) emits LLVM `noalias`, `readonly`, and `nonnull dereferenceable` attributes directly—unlocking aggressive register promotion and auto-vectorization."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.2 Parameter Passing Modes
      // -----------------------------------------------------------------------
      {
        id: "parameter-passing-modes",
        title: "Parameter Passing Modes: `x: T`, `mut x: T`, `take x: T`, and `uses(...)`",
        blocks: [
          {
            type: "concept",
            why: "In C++, a `T&` parameter hides mutation at the call site and may silently alias another reference. In Go, passing a pointer shares mutable state without exclusivity. Demantoid makes every data-flow effect explicit at both declaration and call site.",
            when: "Use `x: T` by default for read-only access, `mut x: T` for exclusive in-place mutation, `take x: T` to transfer ownership into a container or sink, and `uses(@field)` / `uses(mut @field)` when a method only touches a subset of `self`'s fields.",
            how: "`dm check` verifies non-aliasing locally at every call site (MVS Rule 3), rejects mutations projected through immutable parameters, and tracks moved bindings after `take`."
          },
          {
            type: "table",
            caption: "The 4 parameter passing modes in Layer 1",
            headers: ["Mode", "Declaration & Call Site", "Semantics & Codegen", "Compile-Time Guarantee (`dm check`)"],
            rows: [
              [
                "**Immutable borrow** *(default)*",
                "`def read(x: T)`<br>`read(val)`",
                "Read-only access for the call duration; **0 copies, 0 moves** (`readonly` in LLVM).",
                "Cannot mutate `x`, project `mut x.field`, or transfer `x` via `take`."
              ],
              [
                "**Exclusive mutable borrow**",
                "`def edit!(mut x: T)`<br>`edit!(mut val)`",
                "In-place mutation with **LLVM `noalias`**; call site must also write `mut`.",
                "**MVS Rule 3:** forbids passing `mut a` twice or mixing `mut a` with any other borrow of `a`."
              ],
              [
                "**Ownership transfer (move)**",
                "`def consume(take x: T)`<br>`consume(take val)`",
                "Moves ownership into callee; callee runs `drop!` when finished.",
                "Forbids any subsequent use of `val` (*0 use-after-move*) and guarantees **exactly 1 `drop!`**."
              ],
              [
                "**Partial field borrow**",
                "`def apply(uses(@cfg, mut @out))`",
                "Declares exact receiver fields read or mutated by a method.",
                "Permits calling the method while mutating disjoint fields of `self`; rejects writing to read-only `uses(@f)` fields."
              ]
            ]
          },
          {
            type: "p",
            text: "Notice how call sites read like documentation: `transfer!(mut alice, mut bob, 150)` visibly mutates both accounts, `close_account(take alice)` visibly consumes `alice`, and `apply_fee!(mut @balances)` borrows `@fee_bps` read-only via `uses(@fee_bps)` while mutating the disjoint `@balances` field:"
          },
          {
            type: "code",
            lang: "dm",
            title: "mvs_modes_demo.dm",
            doctest: true,
            code: "module MvsModesDemo\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\nstruct Ledger\n  fee_bps: Int64\n  balances: Array[Int64]\nend\n\nimpl Ledger\n  # Partial field borrow: reads only `@fee_bps`, disjoint from `@balances`\n  pub def apply_fee!(uses(@fee_bps), mut target: Array[Int64])\n    n = target.size.to_i64\n    for i in 0...n\n      amt = target[i]\n      target[i] = amt - (amt * @fee_bps) / 10_000\n    end\n  end\n\n  pub def settle_all!\n    # Borrows `@fee_bps` read-only while mutating disjoint field `@balances`\n    apply_fee!(mut @balances)\n  end\nend\n\n# Exclusive mutable borrows -> LLVM `noalias`\ndef transfer!(mut src: Account, mut dst: Account, amount: Int64) -> Bool\n  return false if amount <= 0 || src.balance < amount\n  src.balance -= amount\n  dst.balance += amount\n  true\nend\n\n# Ownership transfer (`take`): caller can no longer use `acc`\ndef close_account(take acc: Account) -> Int64\n  acc.balance\nend\n\ndef main -> Int64\n  # Local bindings are mutable by default; `mut` is only required on parameters & call sites\n  alice = Account.new(owner: \"Alice\".to_string, balance: 500)\n  bob   = Account.new(owner: \"Bob\".to_string,   balance: 200)\n\n  ok = transfer!(mut alice, mut bob, 150)\n  assert ok && alice.balance == 350 && bob.balance == 350\n\n  ledger = Ledger.new(fee_bps: 100, balances: [10_000, 20_000])\n  ledger.settle_all!\n  assert ledger.balances[0] == 9_900 && ledger.balances[1] == 19_800\n\n  final_bal = close_account(take alice)\n  puts \"Closed Alice (#{final_bal}), Bob=#{bob.balance}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Local `mut` vs Parameter `mut`",
            text: "Local bindings (`alice = Account.new(...)`) are **mutable by default**—writing `mut` on a local variable is optional and automatically stripped by `dm fix`. By contrast, **function parameters are immutable borrows by default** (`M0002` / `M0003`): to mutate a parameter in place, you must write `mut` at both the parameter declaration (`def edit!(mut x: T)`) and the call site (`edit!(mut val)`), guaranteeing exclusivity (`noalias`)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 Day-to-Day Memory Cheat Sheet & 3-Category Value Taxonomy
      // -----------------------------------------------------------------------
      {
        id: "value-taxonomy-cheat-sheet",
        title: "Day-to-Day Memory Cheat Sheet & 3-Category Value Taxonomy",
        blocks: [
          {
            type: "p",
            text: "Every value in Demantoid falls into exactly one of **3 ownership categories**. Knowing which category a type belongs to immediately tells you whether assignment copies, clones, or moves—and whether `take` saves an O(N) allocation:"
          },
          {
            type: "table",
            caption: "The 3-category value taxonomy in Demantoid",
            headers: ["Category", "Types", "Assignment / Push / Construct (`b = a`, `arr.push!(a)`, `S.new(f: a)`)", "`take a` / `return` Semantics"],
            rows: [
              [
                "**1. `Copy`** *(stack/register)*",
                "Scalars (`Int8..128`, `UInt8..128`, `Float16/32/64`, `Bool`, `Char`), `Handle[T]`, `StrView`, `Bytes`, `RawPtr`, POD `struct`s",
                "**Bitwise copy** (0 heap allocations); `a` stays valid.",
                "Always trivial bitwise copy (0 heap)."
              ],
              [
                "**2. Clonable Owned** *(RAII)*",
                "`String` (**O(1) COW + 23B SSO**), `Array[T]` (**O(N) deep copy — NOT COW!**), `Map[K, V]`, `Set[T]`, plain `struct`s containing them",
                "**Implicitly clones `a`** (`a` stays valid). `String` clone is an O(1) atomic refcount bump; `Array[T]`/`Map`/`Set` clone allocates and copies all elements.",
                "`take a` performs a **0-copy move** (`M0001` on reuse). `return local` is a **0-copy move**; `return param` / `return @field` clones."
              ],
              [
                "**3. Move-Only Resources**",
                "`struct` with `impl Drop`, `Pool[T]`, `DmRegion`, `File`, FFI handles (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)",
                "**Always moved**, never implicitly cloned (`M0001` on reuse, `M0006` if moving out of a borrowed param or `@field`).",
                "Single deterministic owner; `drop!` runs exactly once."
              ]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "#1 Performance Trap: `String` is O(1) COW, `Array[T]` is O(N) Deep-Copy!",
            text: "`String` uses Copy-on-Write (COW) + 23-byte SSO, so cloning a `String` is O(1). **`Array[T]` is unique-owner and NOT COW**—passing or storing an `Array[T]` without `take` performs an **O(N) deep copy** of the entire buffer! Always write `take` when transferring a local `Array[T]` into a struct or collection:<br>• `User.new(tags: tags)` → **O(N) deep clone** (`tags` stays valid)<br>• `User.new(tags: take tags)` → **O(1) zero-copy move** (`tags` is moved; reuse triggers `M0001`)"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 Why MVS Needs No <'a> Lifetimes
      // -----------------------------------------------------------------------
      {
        id: "why-mvs-needs-no-lifetimes",
        title: "Why MVS Gives Memory Safety Without `<'a>` Lifetimes",
        blocks: [
          {
            type: "p",
            text: "If you are coming from Rust, you might wonder: *how can a language prevent iterator invalidation, data races, and dangling pointers without lifetime generics `<'a>`?* The answer is **value independence**. In Demantoid, every owned variable is a self-contained value tree (no persistent interior references stored in regular `struct`s). A borrow only lives for the lexical duration of a call or scope, and the Law of Exclusivity (MVS Rule 3) ensures that during any `mut` borrow, no other path can read or write the same value."
          },
          {
            type: "p",
            text: "Here are four real MVS violations—mutating a read-only `uses(@balance)` field, projecting a mutable borrow `mut v.name` from an immutable parameter `v`, aliasing two `mut` arguments (`transfer!(mut v1, mut v1)`), and using `v1` after `take`—side by side with the **verbatim `dm check` diagnostics**:"
          },
          {
            type: "compare",
            leftTitle: "err_layer1.dm (invalid)",
            leftLang: "dm",
            leftCode: "module ErrLayer1\n\nstruct Vault\n  name: String\n  balance: Int64\nend\n\nimpl Vault\n  def inspect(uses(@balance))\n    @balance = 99\n  end\nend\n\ndef rename!(mut s: String)\n  s << \"!\"\nend\n\ndef bad_project(v: Vault)\n  rename!(mut v.name)\nend\n\ndef transfer!(mut a: Vault, mut b: Vault)\n  a.balance -= 10\n  b.balance += 10\nend\n\ndef consume(take v: Vault) -> Int64 = v.balance\n\ndef main\n  v1 = Vault.new(name: \"A\", balance: 100)\n  transfer!(mut v1, mut v1)\n  _ = consume(take v1)\n  puts v1.name\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check err_layer1.dm\nerror: cannot mutate `@balance`: declared read-only in `uses(...)`; use `uses(mut @balance)`\n  --> err_layer1.dm:10:5\n   |\n 10|     @balance = 99\n   |     ^^^^^^^^\nerror: cannot pass immutable parameter `v` as `mut` (MVS rule: declare parameter as `mut v`)\n  --> err_layer1.dm:19:11\n   |\n 19|   rename!(mut v.name)\n   |           ^^^^^^^^^^\nerror: cannot pass `mut v1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> err_layer1.dm:31:21\n   |\n 31|   transfer!(mut v1, mut v1)\n   |                     ^^^^^^\nerror: use of moved value `v1` (ownership was already transferred via `take`)\n  --> err_layer1.dm:33:8\n   |\n 33|   puts v1.name\n   |        ^^"
          },
          {
            type: "table",
            caption: "MVS diagnostic quick reference (`M0001`–`M0006` & `M0010`)",
            headers: ["Code", "Violation", "How to Fix"],
            rows: [
              ["`M0001`", "Use of a moved value (after `take`, moving a `Drop` resource, or `s.spawn(take x)`).", "Do not reuse the variable after moving it, or `.clone` before transferring if a copy is needed."],
              ["`M0002`", "Mutating an immutable parameter or a read-only `uses(@field)`.", "Declare the parameter `mut x: T` or change `uses(@f)` to `uses(mut @f)`."],
              ["`M0003`", "Passing an immutable parameter (or projected field `mut v.name`) as `mut`.", "Mark the enclosing parameter `mut v: T` (or borrow a local copy)."],
              ["`M0004`", "Mutable aliasing in the same call (`mut a, mut a`, `mut a` + read `a`, or `mut a` + `take a`).", "Split into separate statements or pass a separate value/clone."],
              ["`M0005`", "Second-class view escape: storing `StrView`/`Bytes`/`Slice[T]`/`view struct` in a regular `struct` or returning a view of a dropped local.", "Store owned `String`/offsets/`Handle[T]`, mark the struct `view struct`, or borrow from a parameter ([Ch. 3.2](#guide/second-class-views))."],
              ["`M0006`", "Moving a move-only `Drop` resource out of a borrowed parameter or `@field`.", "Accept the parameter as `take x: T`, borrow it instead, or swap/extract via `Option`."],
              ["`M0010`", "Concurrent MVS violation in `task_scope`: mutating an outer non-sync local inside `s.spawn` or mutating a local in the parent while borrowed by an active spawn.", "Move ownership with `s.spawn(take x) do |mut x|`, wait until `task_scope` exits, or synchronize with `Locked[T]` / `Atomic*` / `Channel[T]` ([Ch. 4.1](#guide/concurrency-task-scope))."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.4 Deterministic LIFO RAII: impl Drop and defer
      // -----------------------------------------------------------------------
      {
        id: "deterministic-lifo-raii",
        title: "Deterministic LIFO RAII: `impl Drop` and `defer`",
        blocks: [
          {
            type: "concept",
            why: "In C, manual `free()`/`close()` calls easily leak on early error returns; in Go, finalizers are non-deterministic and `defer` is function-scoped rather than block-scoped.",
            when: "Implement `impl Drop for T` (`def drop!`) for reusable resource wrappers (files, sockets, C handles, locks), and use `defer { ... }` for one-off cleanup actions bound to the current lexical block.",
            how: "The compiler inserts `drop!` and `defer` epilogues on **every** exit path of a lexical scope—normal fallthrough, `return`, `break`, `next`, and `try` error propagation—strictly in Last-In-First-Out (LIFO) order."
          },
          {
            type: "code",
            lang: "dm",
            title: "raii_defer_demo.dm",
            doctest: true,
            code: "module RaiiDeferDemo\n\nenum TxError = InsufficientFunds\n\nstruct Lease\n  id: Int64\n  label: String\nend\n\nimpl Drop for Lease\n  def drop!\n    puts \"  [drop!] lease ##{@id} (#{@label})\"\n  end\nend\n\ndef charge(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  return Err(TxError::InsufficientFunds) if cost > balance\n  Ok(balance - cost)\nend\n\ndef run_tx(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  outer = Lease.new(id: 1, label: \"outer\".to_string)\n  defer { puts \"  [defer] releasing lock before outer drops (id=#{outer.id})\" }\n\n  if true\n    _inner_a = Lease.new(id: 2, label: \"inner_a\".to_string)\n    _inner_b = Lease.new(id: 3, label: \"inner_b\".to_string)\n    # Scope exit: #3 drops, then #2 drops (strict LIFO)\n  end\n\n  # Even if `try` returns `Err(...)` here, `defer` runs and then `outer.drop!` runs\n  remaining = try charge(balance, cost)\n  Ok(remaining)\nend\n\ndef main -> Int64\n  match run_tx(50, 100)\n  when Ok(rem) then puts \"Remaining: #{rem}\"\n  when Err(_)  then puts \"Transaction aborted cleanly with LIFO cleanup\"\n  end\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Demantoid `defer` vs Go `defer`",
            text: "Unlike Go (where `defer` waits until the entire function returns and can accumulate inside loops), Demantoid's `defer` is **lexically block-scoped** (like Zig and Swift) and interleaves in strict LIFO order with `impl Drop` destructors—zero heap allocation, zero loop leaks."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What LLVM optimization guarantee does `def transfer!(mut src: Account, mut dst: Account)` unlock automatically?",
        options: [
          "It wraps `src` and `dst` in a runtime `Mutex`",
          "MVS Rule 3 guarantees `src` and `dst` cannot alias, so LLVM receives `noalias` attributes for register promotion and SIMD vectorization",
          "It deep-clones `src` and `dst` before calling `transfer!`",
          "It only applies when the module is marked `no_alloc`"
        ],
        answerIndex: 1,
        explanation:
          "Because `dm check` statically forbids passing overlapping mutable borrows (`transfer!(mut v1, mut v1)`), codegen emits `noalias` directly on `mut` parameters."
      },
      {
        question: "What happens if a function takes an immutable parameter `v: Vault` and calls `rename!(mut v.name)`?",
        options: [
          "It compiles because only the field `name` is mutated",
          "`dm check` rejects it because MVS forbids projecting a `mut` borrow from an immutable parameter",
          "It automatically clones `v.name` on the heap",
          "It triggers a runtime panic"
        ],
        answerIndex: 1,
        explanation:
          "Projected mutability obeys the parent binding's mutability: to pass `mut v.name`, the parameter itself must be declared `mut v: Vault`."
      },
      {
        question: "When `run_tx` acquires `outer = Lease.new(...)`, registers a `defer { ... }`, and then hits an early `Err` via `try charge(...)`, in what order does cleanup run?",
        options: [
          "`outer.drop!` runs first, and `defer` is skipped on `try` errors",
          "Neither runs until the garbage collector sweeps the stack",
          "The `defer` block runs first, followed immediately by `outer.drop!` (strict LIFO order)",
          "Both run only at program exit"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid runs `defer` blocks and `Drop::drop!` destructors in strict LIFO order on every lexical scope exit, including early returns from `try`."
      },
      {
        question: "Why would you annotate a method with `uses(@fee_bps)`?",
        options: [
          "To tell the compiler the method only reads `@fee_bps`, allowing callers to borrow or mutate disjoint fields of `self` safely",
          "To make `@fee_bps` globally mutable across threads",
          "To allocate `@fee_bps` inside a lexical `region`",
          "To disable `Drop` on the struct"
        ],
        answerIndex: 0,
        explanation:
          "Partial field borrows (`uses(@field)` / `uses(mut @field)`) prove disjointness between fields of `self` without needing lifetime annotations."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 3.2: LAYER 2 — SECOND-CLASS VIEWS (StrView, Bytes, view struct)
  // ===========================================================================
  {
    slug: "second-class-views",
    part: "bloque-3",
    number: "3.2",
    title: "Layer 2: Second-Class Views (`StrView`, `Bytes`, `view struct`)",
    shortTitle: "Second-Class Views",
    level: "Intermediate",
    readMinutes: 13,
    cardSummary:
      "Parse megabyte HTTP requests and network frames with 0 heap allocations and 0 `<'a>` lifetimes using second-class stack-bound views: `StrView`, `Bytes`, `Slice[T]`, `view struct`, and `view def`.",
    summary:
      "Deep dive into Demantoid's Layer 2 zero-copy model: what 'second-class' means, why forbidding views from escaping into persistent structs eliminates dangling references without `<'a>`, exact ABI layouts, and a complete zero-copy HTTP parser walkthrough.",
    badges: ["MVS Layer 2", "StrView / Bytes", "view struct", "view def", "Zero-Copy"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.2.1 What "Second-Class" Means
      // -----------------------------------------------------------------------
      {
        id: "what-second-class-means",
        title: "What \"Second-Class\" Means (Zero `<'a>`, Zero Dangling References)",
        blocks: [
          {
            type: "concept",
            why: "Cloning strings or byte slices just to parse an HTTP header or binary packet wastes CPU and heap bandwidth. Yet allowing arbitrary borrowed pointers inside persistent structs forces either C++ dangling-pointer UB or Rust's viral `<'a>` lifetime parameters.",
            when: "Use Layer 2 views (`StrView`, `Bytes`, `Slice[T]`, `view struct`) whenever you inspect, slice, tokenize, or route data borrowed from an existing buffer whose lifetime strictly encloses the call.",
            how: "Views are **second-class** (like Swift's `~Escapable` or C#'s `ref struct`): they live exclusively in stack frames and CPU registers, and `dm check` enforces two local escape rules."
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**MVS Rule 1 (no persistent view fields):** A normal owned `struct` or `Array[T]` can never store `StrView`, `Bytes`, `Slice[T]`, or a `view struct`. Persistent data structures own their fields (`String`, `Range[Size]` byte offsets, or generational `Handle[T]`).",
              "**MVS Rule 2 (no escaping local views):** A function may return a view derived from one of its parameters (`raw.trim`, `pkt[14..]`), but can never return a view pointing into a local variable that is dropped when the function exits."
            ]
          },
          {
            type: "p",
            text: "Both rules are checked statically in milliseconds with zero lifetime annotations. Here is what `dm check` reports when either rule is violated:"
          },
          {
            type: "compare",
            leftTitle: "err_views.dm (invalid)",
            leftLang: "dm",
            leftCode: "module ErrViews\n\n# Rule 1 violation: persistent `struct` storing `StrView`\nstruct InvalidUser\n  name: StrView\n  age: Int64\nend\n\n# Rule 2 violation: escaping a view of a local variable\ndef escape_view -> StrView\n  mut local = String.new\n  local.push!(\"temporary\")\n  local[0...4]\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check err_views.dm\nerror: persistent struct `InvalidUser` cannot store second-class view field `name` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `InvalidUser` as `view struct`\n  --> err_views.dm:4:3\n   |\n  4|   name: StrView\n   |   ^^^^^^^^^^^^^\nerror: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> err_views.dm:11:3\n   |\n 11|   local[0...4]\n   |   ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.2.2 StrView, Bytes, Slice[T], view struct & view def
      // -----------------------------------------------------------------------
      {
        id: "view-types-and-abi",
        title: "`StrView`, `Bytes`, `Slice[T]`, `view struct`, and `view def`",
        blocks: [
          {
            type: "table",
            caption: "Layer 2 view primitives vs owned `String` (see also [Ch. 2.4](#guide/strings-and-views))",
            headers: ["Construct", "ABI Layout (64-bit / 32-bit)", "`Copy` / Escapable?", "Primary Use Case"],
            rows: [
              [
                "`StrView`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2nd-class *(non-escapable)*",
                "Immutable UTF-8 slice; `String` auto-coerces to `StrView` with 0 copies; supports `extend StrView` methods and zero-alloc `Map[String, V].get(sv)`."
              ],
              [
                "`Bytes`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2nd-class *(non-escapable)*",
                "Immutable raw `UInt8` slice for Ethernet/IPv4/UDP packet parsers, crypto, and `no_alloc` protocols."
              ],
              [
                "`Slice[T]`",
                "**16 B / 8 B** `(ptr, len)`",
                "`Copy`, 2nd-class *(non-escapable)*",
                "Typed read-only slice over `Array[T]` or `FixedArray[T, N]` without cloning."
              ],
              [
                "`view struct`",
                "Sum of fields *(stack/registers only)*",
                "2nd-class *(non-escapable)*",
                "Aggregate of multiple zero-copy views (`HttpRequest`, `EthFrame`, `Ipv4Packet`) with zero `<'a>`."
              ],
              [
                "`view def`",
                "Direct call *(inlinable)*",
                "Returns view bound to input borrow",
                "Explicitly documents a function or method returning a second-class view derived from its arguments."
              ],
              [
                "`String` *(Layer 1)*",
                "**24 B / 12 B** *(4-tag COW + 23B SSO)*",
                "Owned RAII *(escapable)*",
                "Persistent text stored in structs/collections; `.to_string` copies only the final bytes that must outlive the input buffer."
              ]
            ]
          },
          {
            type: "p",
            text: "Because `String` automatically coerces to `StrView` at call sites (and `extend StrView` methods auto-dispatch on owned `String` as well), you almost always write read-only functions accepting `StrView` or `Bytes`. Callers can pass string literals (`.rodata`), owned `String`s, or slices `raw[a...b]` interchangeably with zero ceremony."
          },
          {
            type: "callout",
            kind: "info",
            title: "`view def` vs plain `def` returning `StrView` / `view struct`",
            text: "A plain `def` returning `StrView`, `Bytes`, `Slice[T]`, or a `view struct` already enforces MVS Rule 2 (forbidding local view escapes with `M0005`). Adding the `view def` modifier is an explicit, self-documenting contract on the function signature signaling that the return value is a zero-copy borrow tied to its inputs."
          },
          {
            type: "p",
            text: "Two compiler guarantees make returning views effortless and completely allocation-free: (1) returning `StrView` directly from `@field` (`def host_view -> StrView = @host`) borrows directly from the receiver's field without copying into a callee-local SSO slot (no dangling pointers even at `-O0`), and (2) `if`/`match` expressions mixing owned `String` and `StrView` branches automatically widen to `StrView` with **0 heap allocations**:"
          },
          {
            type: "code",
            lang: "dm",
            title: "view_return_and_widen.dm",
            doctest: true,
            code: "module ViewReturnAndWiden\n\nstruct Endpoint\n  host: String\n  fallback: String\nend\n\nimpl Endpoint\n  # Returns `StrView` directly from `@host` (borrows receiver field, 0 copies, no SSO dangling)\n  pub view def host_view -> StrView = @host\n\n  # Mixed owned `String` (`@host`) and `StrView` (`\"localhost\"`) branches\n  # widen automatically to `StrView` with 0 heap allocations\n  pub def effective_host(use_local: Bool) -> StrView\n    if use_local\n      \"localhost\"\n    else\n      @host\n    end\n  end\nend\n\ndef pick_label(custom: String, use_default: Bool) -> StrView\n  # `match` / `if` with mixed `String` + `StrView` widens to `StrView` (0 alloc)\n  match use_default\n  when true  then \"default\"\n  when false then custom\n  end\nend\n\ndef main -> Int64\n  ep = Endpoint.new(host: \"api.demantoid.dev\".to_string, fallback: \"127.0.0.1\".to_string)\n  assert ep.host_view == \"api.demantoid.dev\"\n  assert ep.effective_host(true) == \"localhost\"\n  assert ep.effective_host(false) == \"api.demantoid.dev\"\n\n  custom = \"prod-eu-1\".to_string\n  assert pick_label(custom, false) == \"prod-eu-1\"\n  assert pick_label(custom, true) == \"default\"\n  puts \"host=#{ep.host_view} label=#{pick_label(custom, false)}\"\n  0\nend"
          },
          {
            type: "table",
            caption: "`Bytes` vs `Array[UInt8]` vs `FixedArray[UInt8, N]` — choosing and converting byte containers",
            headers: ["Type", "Storage & Ownership", "`no_alloc`?", "Conversions & Typical Use"],
            rows: [
              [
                "`Bytes`",
                "16 B `(ptr, len)` `Copy` 2nd-class view (read-only)",
                "**Yes**",
                "Borrow via `arr.as_bytes` or `str.as_bytes`; sub-slice with `b.slice(a, len)`; materialize owned copy via `b.to_array`."
              ],
              [
                "`Array[UInt8]`",
                "Owned growable heap buffer (unique-owner, O(N) deep-copy unless `take`)",
                "No",
                "Build dynamically with `Array[UInt8].with_capacity(n)`, `.push!`, `.extend_bytes!(b)`, `.clear!`; borrow zero-copy via `arr.as_bytes`."
              ],
              [
                "`FixedArray[UInt8, N]`",
                "Inline `N`-byte value on stack or inside a `struct` (0 heap)",
                "**Yes**",
                "Construct via `FixedArray.filled(0_u8)`; raw pointer via `.as_ptr` / `.as_mut_ptr`. Ideal for packet headers, ring buffers, and crypto keys."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.2.3 Zero-Copy Parsing Walkthrough
      // -----------------------------------------------------------------------
      {
        id: "zero-copy-parsing-walkthrough",
        title: "Zero-Copy Parsing Walkthrough (HTTP & Network Frames)",
        blocks: [
          {
            type: "p",
            text: "In real services (like `examples/01_http_mini_server.dm` and `examples/05_zero_copy_packet_parser.dm`), a `view struct` lets you parse an entire HTTP request or multi-layer Ethernet/IPv4/UDP packet directly in place over the raw socket buffer. Every field (`method`, `path`, `auth_token`, `body`) is a 16-byte `(ptr, len)` slice into `raw`—zero `malloc` calls, zero `memcpy`, and zero `<'a>` annotations:"
          },
          {
            type: "code",
            lang: "dm",
            title: "zero_copy_http_parser.dm",
            doctest: true,
            code: "module ZeroCopyHttpParser\n\n# Second-class view struct: lives only on the stack/registers (0 heap, 0 <'a>)\nview struct HttpRequest\n  method: StrView\n  path: StrView\n  auth_token: StrView?\n  body: StrView\nend\n\nenum ParseError = EmptyRequest | MalformedHeader\n\n# Returns a `view struct` borrowing directly from `raw` (MVS Rule 2: valid)\ndef parse_request(raw: StrView) -> Result[HttpRequest, ParseError]\n  head, body = raw.split_once(\"\\r\\n\\r\\n\") or return Err(ParseError::MalformedHeader)\n  first_line, headers = head.split_once(\"\\r\\n\") or (head, \"\")\n\n  method, rest = first_line.split_once(' ') or return Err(ParseError::EmptyRequest)\n  path, _proto = rest.split_once(' ') or return Err(ParseError::MalformedHeader)\n\n  token: StrView? = nil\n  headers.split('\\n').each do |line|\n    clean = line.trim\n    if k, v = clean.split_once(':')\n      if k.trim == \"Authorization\"\n        token = v.trim.strip_prefix(\"Bearer \")\n        break\n      end\n    end\n  end\n\n  Ok(HttpRequest.new(method: method, path: path, auth_token: token, body: body))\nend\n\n# `view def` derives a zero-copy sub-view from the input view\nview def route_prefix(req: HttpRequest) -> StrView\n  seg, _ = req.path.strip_prefix(\"/\").split_once('/') or (req.path, \"\")\n  seg\nend\n\ndef main -> Int64\n  # Owned `String` auto-coerces to `StrView` with 0 copies\n  raw = \"POST /api/orders HTTP/1.1\\r\\nAuthorization: Bearer tok_42\\r\\n\\r\\n{\\\"qty\\\":2}\".to_string\n\n  match parse_request(raw)\n  when Ok(req)\n    prefix = route_prefix(req)\n    tok = req.auth_token ?? \"anon\"\n    # Materialize owned `String` ONLY for data that needs to outlive `raw`\n    audit = \"#{req.method} /#{prefix} token=#{tok} bytes=#{req.body.size}\"\n    puts audit\n  when Err(_)\n    puts \"malformed request\"\n  end\n  0\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "When parsed data MUST outlive the input buffer",
            text: "If you need to keep parsed tokens beyond the current stack frame—for example, in an AST, a session cache, or a background telemetry queue—choose one of three MVS-native patterns: (1) materialize only the small fields you keep via `.to_string` (releasing the potentially 50 MB raw frame immediately), (2) store `(start, len)` / `Range[Size]` offsets into an owned buffer, or (3) store nodes in a generational `Pool[T]` with `Handle[T]` ([Ch. 3.3](#guide/regions-and-pools))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does Demantoid call `StrView`, `Bytes`, and `view struct` 'second-class' types?",
        options: [
          "Because they are slower than `String`",
          "Because they live only on the stack/registers and are statically forbidden from being stored in persistent `struct`s or returned from dropped locals",
          "Because they require a garbage collector to track their lifetime",
          "Because they can only be used inside `unsafe` / `trusted` blocks"
        ],
        answerIndex: 1,
        explanation:
          "Confining views to non-escapable stack/register values eliminates dangling references at compile time with zero `<'a>` annotations."
      },
      {
        question: "What happens when you pass an owned `String` to `def parse_request(raw: StrView)`?",
        options: [
          "The compiler clones the `String` into a temporary buffer",
          "It fails to compile unless you call `.as_str()`",
          "`String` automatically coerces to `StrView` with 0 copies and 0 allocations",
          "Ownership of the `String` is moved into `parse_request`"
        ],
        answerIndex: 2,
        explanation:
          "Owned `String` auto-coerces to a 16-byte `(ptr, len)` `StrView` with zero overhead while the caller retains ownership."
      },
      {
        question: "Which of the following is VALID under MVS Rule 2?",
        options: [
          "Returning `local[0...4]` where `local` is a `String` created inside the function",
          "Storing a `StrView` field inside a regular persistent `struct Session`",
          "Returning `HttpRequest` (a `view struct`) whose `StrView` fields slice the function's `raw: StrView` parameter",
          "Pushing a `view struct` into a long-lived `Array[HttpRequest]`"
        ],
        answerIndex: 2,
        explanation:
          "Returning a view or `view struct` derived from a function parameter is valid because the caller's source buffer strictly outlives the call."
      },
      {
        question: "What is the best pattern when you want to store a parsed AST or token index in a long-lived struct without cloning every substring?",
        options: [
          "Store raw `StrView` fields inside the persistent struct",
          "Store byte-offset spans (`Range[Size]` or `(start, len)`) referencing an owned source buffer, or store owned `String` / `Handle[T]`",
          "Disable MVS checks with `no_alloc`",
          "Use `defer` to extend the stack frame"
        ],
        answerIndex: 1,
        explanation:
          "Storing owned `String`, byte offsets (`Range[Size]`), or `Handle[T]` keeps persistent structs self-contained with zero `<'a>` lifetimes."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 3.3: LAYERS 3 & 4 — LEXICAL REGIONS, POOL[T]/HANDLE[T] & SHARED[T]
  // ===========================================================================
  {
    slug: "regions-and-pools",
    part: "bloque-3",
    number: "3.3",
    title: "Layers 3 & 4: Lexical `region` Arenas, `Pool[T]`/`Handle[T]` & `Shared[T]`",
    shortTitle: "Regions, Pools & Shared",
    level: "Intermediate",
    readMinutes: 14,
    cardSummary:
      "Phase-scoped O(1) bump arenas (`region do |arena|`), cache-contiguous generational graphs/trees (`Pool[T]` + 8-byte `Handle[T]` with zero cycles and zero ABA bugs), and immutable acyclic `Shared[T]`.",
    summary:
      "How Layers 3 and 4 handle the two workloads where strict single-owner trees (Layer 1) aren't ideal: phase-oriented scratch allocation via lexical `region` arenas, cyclic/parent-linked graphs via `Pool[T]` + `Handle[T]`, and immutable read-only sharing via `Shared[T]`.",
    badges: ["MVS Layer 3", "MVS Layer 4", "region Arena", "Pool[T] / Handle[T]", "Shared[T]"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.3.1 Layer 3: Lexical region Arenas
      // -----------------------------------------------------------------------
      {
        id: "lexical-regions",
        title: "Layer 3: Lexical `region` Arenas (`region do |arena|`)",
        blocks: [
          {
            type: "concept",
            why: "Servers, game engines, and compilers operate in discrete phases (an HTTP request, a render frame, a compilation pass) that allocate hundreds of short-lived strings and discard them all at once. Individual `malloc`/`free` calls fragment the heap and burn CPU on allocator bookkeeping.",
            when: "Wrap a bounded processing phase in `region do |arena| ... end` whenever temporary strings share the exact same lexical lifetime and can be reclaimed in one O(1) sweep.",
            how: "`arena.alloc_string(...)` bumps a contiguous linear cursor in O(1) with tight L1/L2 cache locality. Currently `region do |arena| ... end` exposes string arena allocation (`arena.alloc_string` and `arena.used`). Region strings carry the `DM_TAG_REGION` tag (no per-object ARC header), and exiting the `region` block—even via `return` or `try`—reclaims the entire arena in O(1)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**O(1) bump allocation:** `arena.alloc_string(s)` writes sequentially into the active region slab without general-purpose allocator lock contention.",
              "**Live telemetry:** `arena.used` returns the exact byte count allocated in the current phase (`UInt64`), composable with `std.core.mem` helpers like `mem.align16_up`.",
              "**Deterministic O(1) bulk reclamation:** At `end`, the entire arena resets/frees in one step—zero per-object `free()` loops, zero GC pauses."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Never escape a `DM_TAG_REGION` string outside its `region` block",
            text: "Because `region` frees its entire slab in O(1) at `end`, a `DM_TAG_REGION` string must **never** outlive its enclosing `region` block. If a value computed inside the arena needs to be returned or stored in an outer struct/collection, promote it to a heap-owned `String` via `.to_string` (or detach/copy it) before exiting the block."
          },
          {
            type: "code",
            lang: "dm",
            title: "region_phase_demo.dm",
            doctest: true,
            code: "module RegionPhaseDemo\nimport std.core.mem\nimport std.text.string\n\ndef main -> Int64\n  total_requests = 0\n\n  3.times do |req_id|\n    region do |arena|\n      # O(1) bump allocations inside this request's lexical arena\n      route  = arena.alloc_string(\"/api/v1/orders/#{req_id + 100}\")\n      header = arena.alloc_string(\"X-Request-Id: req_#{req_id}\")\n      used   = arena.used\n      aligned = mem.align16_up(used)\n\n      key = string.before_char(header, ':')\n      puts \"Req ##{req_id + 1}: #{route} | #{key} | used=#{used}B (aligned16=#{aligned}B)\"\n      assert used > 0_u64 && aligned >= used\n      total_requests += 1\n    end # Entire arena reclaimed in O(1) here\n  end\n\n  assert total_requests == 3\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Need a bump arena inside a `no_alloc` module?",
            text: "For bare-metal or IRQ code where heap-backed `region` is forbidden, `std.core.mem` ships `BumpArena256` (backed by a stack `FixedArray[UInt8, 256]`) with verified alignment `alloc_aligned!` and volatile wiping `reset_secure!` ([Ch. 3.4](#guide/no-alloc-and-dme))."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.2 Layer 4: Pool[T] + 8-Byte Generational Handle[T]
      // -----------------------------------------------------------------------
      {
        id: "generational-pools",
        title: "Layer 4: `Pool[T]` + 8-Byte Generational `Handle[T]`",
        blocks: [
          {
            type: "concept",
            why: "Strict tree ownership (Layer 1) cannot directly represent cyclic directed graphs, doubly linked structures, ASTs with parent pointers, or UI scene graphs. Meanwhile, Rust's `Rc<RefCell<T>>` leaks cycles, scatters nodes across the heap, and risks runtime borrow panics.",
            when: "Use `Pool[T]` + `Handle[T]` for graphs, trees with parent pointers, entity-component tables, and compiler IRs where multiple nodes reference each other freely.",
            how: "`Pool[T]` owns all nodes in a single cache-contiguous array and frees everything deterministically via RAII `Drop`. Each `Handle[T]` is an 8-byte `Copy` pair `(idx: UInt32, gen: UInt32)`. Calling `pool.remove!(h)` increments the slot's generation counter, so stale handles are caught in O(1) with **zero ABA bugs** even after the slot is reused."
          },
          {
            type: "table",
            caption: "`Pool[T]` and `Handle[T]` core operations",
            headers: ["Operation", "Complexity", "Semantics"],
            rows: [
              ["`pool = Pool[T].new`", "O(1)", "Creates an empty contiguous generational pool (freed automatically via RAII `Drop`)."],
              ["`h = pool.insert!(val)`", "Amortized O(1)", "Stores `val` (reusing freed slots when available) and returns an 8-byte `Copy` `Handle[T]`."],
              ["`pool[h]` / `pool[h].field = ...`", "O(1)", "Direct generation-checked read or in-place mutation of the live node (**aborts immediately on a stale or invalid handle**)."],
              ["`pool.contains?(h)` / safe `Option` lookup (`pool.get(h)`)", "O(1)", "Checks `h.idx` occupancy AND `slot.gen == h.gen` without aborting. Guard `pool[h]` with `pool.contains?(h)` when a handle may be stale (or use `FixedPool64.get(idx) -> Option[Int64]` in `std.core.mem`)."],
              ["`pool.remove!(h) -> Bool`", "O(1)", "Destroys the node, pushes the slot to the free list, and bumps the slot's generation counter."],
              ["`h.idx`, `h.gen`, `pool.size`", "O(1)", "Inspect the 32-bit slot index, 32-bit generation tag, and active element count."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Safe `Option` lookup vs `pool[h]`",
            text: "Indexing `pool[h]` asserts that `h` is live and **aborts** on a stale or out-of-bounds handle—ideal when your algorithm owns the graph invariant. Whenever a handle might have been removed elsewhere, check `pool.contains?(h)` first (returning `Option[T]` via `if pool.contains?(h) then Some(pool[h]) else None end`, or `.get(idx)` on `std.core.mem.FixedPool64`) instead of indexing blindly."
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_graph_demo.dm",
            doctest: true,
            code: "module PoolGraphDemo\n\nstruct Node\n  name: String\n  weight: Int64\n  parent: Handle[Node]\nend\n\ndef main -> Int64\n  pool = Pool[Node].new\n  nil_h = Handle[Node].new\n\n  root  = pool.insert!(Node.new(name: \"Root\".to_string,  weight: 100, parent: nil_h))\n  left  = pool.insert!(Node.new(name: \"Left\".to_string,  weight: 40,  parent: root))\n  right = pool.insert!(Node.new(name: \"Right\".to_string, weight: 60,  parent: root))\n\n  # O(1) in-place mutation through generational handle\n  pool[left].weight += 15\n  assert pool[left].weight == 55\n  assert pool[pool[right].parent].name == \"Root\"\n\n  # O(1) removal bumps slot generation, invalidating `left`\n  assert pool.remove!(left)\n  assert !pool.contains?(left)\n\n  # Reusing the physical slot assigns a new generation -> zero ABA bugs\n  reborn = pool.insert!(Node.new(name: \"Reborn\".to_string, weight: 99, parent: root))\n  assert !pool.contains?(left)\n  assert pool.contains?(reborn)\n  puts \"Reused slot idx=#{reborn.idx} gen=#{reborn.gen} (old gen=#{left.gen}, alive?=#{pool.contains?(left)})\"\n  0\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.3 Immutable Acyclic Sharing with Shared[T] (Roadmap & Today's Idioms)
      // -----------------------------------------------------------------------
      {
        id: "shared-acyclic-rc",
        title: "Immutable Acyclic Sharing with `Shared[T]`",
        blocks: [
          {
            type: "concept",
            why: "Sometimes an immutable configuration snapshot, routing table, or telemetry message needs to be shared across multiple readers or detached background tasks without deep-cloning the payload.",
            when: "`Shared[T]` is part of Demantoid's Layer-4 acyclic-RC design for read-only multi-owner sharing. Today, `Shared[T]` is recognized by the typechecker and is on the **codegen/runtime roadmap**.",
            how: "By design, `Shared[T]` exposes only **immutable** atomic reference-counted (ARC) access, making mutable reference cycles impossible by construction. While full `Shared[T]` codegen/runtime lowering is on the roadmap, Demantoid already provides three zero-GC production alternatives for sharing data across `task_scope` workers."
          },
          {
            type: "callout",
            kind: "info",
            title: "Current Status & What to Use Today Across `task_scope` Workers",
            text: "`Shared[T]` is typechecked as part of the Layer-4 design and is on the codegen/runtime roadmap. Today, for sharing data across `task_scope` workers ([Ch. 4.1](#guide/concurrency-task-scope)), use:<br>1. **`String` O(1) COW** for immutable text snapshots (cloning bumps an atomic refcount in O(1)),<br>2. **`s.spawn(take x) do |mut x| ... end`** for 0-copy ownership transfer of `Array[T]` or structs into a worker, or<br>3. **`Locked[T].lock!`** (`std.sync.mutex`) for synchronized shared mutable state without requiring a `Clone` bound."
          },
          {
            type: "table",
            caption: "Architectural decision matrix: choosing the right memory strategy",
            headers: ["Pattern / Requirement", "Use This Primitive", "Why"],
            rows: [
              ["Default structs, files, sockets, local collections", "**Layer 1 (Normal MVS):** `T`, `mut T`, `take T`, `impl Drop`", "Zero overhead, LLVM `noalias`, deterministic LIFO RAII."],
              ["Zero-copy parsing, slicing, read-only string params", "**Layer 2 (Views):** `StrView`, `Bytes`, `view struct`", "0 heap allocs, 0 copies, 0 `<'a>` lifetimes."],
              ["Many short-lived strings in a request/frame/pass", "**Layer 3 (`region`):** `region do |arena|`", "O(1) bump alloc + O(1) bulk free, zero fragmentation."],
              ["Graphs, parent pointers, ASTs, ECS entities", "**Layer 4 (`Pool[T]`):** `Pool[T]` + `Handle[T]`", "Cache-contiguous, zero cycles, O(1) generation checks."],
              ["Dynamic JSON/TOML/YAML trees without per-node heap churn", "**Arena (`std.data.value`):** `ValueArena`", "Flat O(1)-indexed arena for heterogeneous document trees; freed in one drop."],
              ["Shared state across `task_scope` threads", "**Layer 5 (`std.sync`):** `String` COW, `s.spawn(take x)`, `Locked[T].lock!`, `Channel[T]`", "Data-race-free multi-core concurrency (`M0010`) today; `Shared[T]` ARC is on the roadmap."],
              ["Hard real-time, IRQs, kernels, Wasm32", "**Bare-Metal (`no_alloc`):** `no_alloc` + `FixedArray`", "Compile-time proof of 0 heap allocations."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What is the main advantage of `region do |arena|` over allocating dozens of temporary `String`s on the general heap?",
        options: [
          "Region strings can be freely returned outside the `region` block without copying",
          "O(1) contiguous bump allocation with tight cache locality and a single O(1) bulk reclamation at `end`",
          "It enables garbage collection inside the block",
          "It allows mutating immutable parameters"
        ],
        answerIndex: 1,
        explanation:
          "Lexical regions turn phase-scoped scratch allocations into O(1) pointer bumps and reclaim the entire slab deterministically at `end`."
      },
      {
        question: "How does `Pool[T]` + `Handle[T]` prevent the ABA bug when a deleted slot is reused by a new `insert!`?",
        options: [
          "It never reuses freed slots",
          "It pauses all threads to scan the stack for old handles",
          "Each `Handle[T]` stores `(idx, gen)` and `remove!` increments the slot's generation, so `pool.contains?(old_h)` returns `false` even after reuse",
          "It wraps every node in `Shared[T]`"
        ],
        answerIndex: 2,
        explanation:
          "Because the reused slot carries a strictly newer generation number, any stale handle fails the O(1) `slot.gen == h.gen` check."
      },
      {
        question: "Why can't `Shared[T]` leak memory through reference cycles?",
        options: [
          "Demantoid runs a background cycle-collecting GC",
          "`Shared[T]` only allows immutable access, so you cannot mutate an existing `Shared[T]` to point back to itself",
          "`Shared[T]` is limited to primitive integers",
          "`Shared[T]` automatically expires after 1 second"
        ],
        answerIndex: 1,
        explanation:
          "Without interior mutability inside `Shared[T]`, reference graphs are acyclic by construction; for cyclic graphs, use `Pool[T]` + `Handle[T]`."
      },
      {
        question: "What is the size and copyability of `Handle[T]`?",
        options: [
          "24 bytes, move-only",
          "8 bytes `(idx: UInt32, gen: UInt32)`, `Copy`",
          "16 bytes, non-escapable second-class view",
          "32 bytes with a mutex header"
        ],
        answerIndex: 1,
        explanation:
          "`Handle[T]` is a compact 8-byte `Copy` value that can be stored freely in persistent structs, arrays, and other pool nodes."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 3.4: BARE-METAL no_alloc & THE DEMANTOID MEMORY ENGINE (DME)
  // ===========================================================================
  {
    slug: "no-alloc-and-dme",
    part: "bloque-3",
    number: "3.4",
    title: "Bare-Metal `no_alloc` & the Demantoid Memory Engine (DME)",
    shortTitle: "no_alloc & DME",
    level: "Advanced",
    readMinutes: 14,
    cardSummary:
      "Enforce compile-time zero-heap guarantees with module-level `no_alloc`, verify bare-metal invariants across ARM64/ARM32/RISC-V/Wasm32, and tune the pure-Rust DME allocator with `--alloc-profile`.",
    summary:
      "From allocator-free kernels and IRQ handlers (`no_alloc` + all 9 `no_alloc` stdlib modules + verified `FixedArray` ring buffers) to tuning Demantoid's pure-Rust slab/segment allocator (DME) with `--alloc-profile balanced | low-footprint | throughput | realtime`.",
    badges: ["no_alloc", "9 Core Modules", "ARM64 / ARM32", "DME Allocator", "--alloc-profile"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.4.1 Module-Level no_alloc
      // -----------------------------------------------------------------------
      {
        id: "module-no-alloc",
        title: "Module-Level `no_alloc`: Compile-Time Zero-Heap Guarantee",
        blocks: [
          {
            type: "concept",
            why: "In OS kernels, hardware interrupt handlers (IRQs), audio DSP, microcontrollers, and allocator-free Wasm32, a single accidental `malloc`—like a forgotten string interpolation—can deadlock, crash, or violate hard real-time budgets.",
            when: "Place `no_alloc` immediately under `module MyDriver` whenever a module must run in 100% stack and static memory with zero dynamic heap allocation.",
            how: "`dm check` statically rejects every heap constructor, dynamic container, string interpolation, or heap-allocating callee, and propagates `nofree`/`nosync` facts to LLVM 23."
          },
          {
            type: "table",
            caption: "Statically allowed vs forbidden constructs in a `no_alloc` module",
            headers: ["Allowed in `no_alloc` (0 heap)", "Forbidden in `no_alloc` (rejected by `dm check`)"],
            rows: [
              [
                "All scalars (`Int8..128`, `UInt8..128`, `Size`, `USize`, `Float16/32/64`, `Bool`, `Char`), tuples, `struct`, `enum`, `Option[T]`, `Result[T, E]`",
                "`Array[T].new`, array literals allocated on heap, `.push!`, `.resize!`, `.map`, `.select`"
              ],
              [
                "`FixedArray[T, N]`, stack buffers (`RingBuf64/256`, `FixedPool64`, `BumpArena256` from `std.core.mem`), `#[repr(C, align(N))]`",
                "`String.new`, `String.with_capacity`, `<<`, `push!`, `clone`, concatenation, and `\"#{expr}\"` interpolation"
              ],
              [
                "Second-class views: `StrView`, `Bytes`, `Slice[T]`, `view struct`, `view def`, `.rodata` string literals, `ffi.CStr`",
                "`Pool[T]`, `Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `Shared[T]`"
              ],
              [
                "All **9 `no_alloc` stdlib modules**: `std.core.bits`, `std.core.checksum`, `std.core.cpu`, `std.core.endian`, `std.core.mem`, `std.core.mmio`, `std.core.simd`, `std.math.decimal`, `std.sync.thread`",
                "`region do |arena|`, `Env.get`, `Math.fmt_f64`, or calling any function inferred to allocate on the heap"
              ]
            ]
          },
          {
            type: "compare",
            leftTitle: "err_noalloc.dm (invalid)",
            leftLang: "dm",
            leftCode: "module ForbiddenDriver\n  no_alloc\n\ndef alloc_on_baremetal(n: Int64) -> Int64\n  mut buf = String.new\n  buf.push!(\"boom\")\n  arr = Array[Int64].new\n  arr.push!(n)\n  msg = \"value=#{n}\"\n  msg.size\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check err_noalloc.dm\nerror: `String.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:5:13\n   |\n  5|   mut buf = String.new\n   |             ^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:6:3\n   |\n  6|   buf.push!(\"boom\")\n   |   ^^^^^^^^^\nerror: `Array.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:7:9\n   |\n  7|   arr = Array[Int64].new\n   |         ^^^^^^^^^^^^^^^^\nerror: method `.push!` may allocate on the heap, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:8:3\n   |\n  8|   arr.push!(n)\n   |   ^^^^^^^^^\nerror: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> err_noalloc.dm:9:9\n   |\n  9|   msg = \"value=#{n}\"\n   |         ^^^^^^^^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.2 Verified no_alloc Bare-Metal Example
      // -----------------------------------------------------------------------
      {
        id: "verified-no-alloc-ringbuf",
        title: "Verified `no_alloc` Bare-Metal Example",
        blocks: [
          {
            type: "p",
            text: "Combining `no_alloc` with `FixedArray` and `verified total def` (as in `examples/04_baremetal_uart_ringbuf.dm` and `examples/05_zero_copy_packet_parser.dm`) gives you a double compile-time guarantee: **zero heap allocations** AND **mathematically proven bounds safety**. Because the native pure-Rust verifier proves `tail < 64` and `@head < 64`, LLVM eliminates bounds checks completely:"
          },
          {
            type: "code",
            lang: "dm",
            title: "baremetal_ringbuf_verified.dm",
            doctest: true,
            verify: true,
            code: "module BareMetalRingBuf\n  no_alloc\n\nstruct FixedRing64\n  data: FixedArray[UInt8, 64]\n  head: Int64\n  len: Int64\n\n  invariant @head >= 0 && @head < 64\n  invariant @len >= 0 && @len <= 64\nend\n\nimpl FixedRing64\n  pub def new -> FixedRing64\n    FixedRing64.new(data: FixedArray.filled(0_u8), head: 0, len: 0)\n  end\n\n  pub verified total def push!(byte: UInt8) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == 64\n\n    dist = 64 - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = byte\n    @len += 1\n    true\n  end\n\n  pub verified total def pop! -> res: UInt8?\n    ensures old(@len) == 0 ==> (res == nil && @len == 0)\n    ensures old(@len) > 0  ==> (res != nil && @len == old(@len) - 1)\n\n    return nil if @len == 0\n\n    val = @data[@head]\n    @head = if @head + 1 == 64 then 0 else @head + 1 end\n    @len -= 1\n    Some(val)\n  end\nend\n\n# Verified zero-copy packet bounds helper in `no_alloc` mode\npub verified total def payload_span(frame_len: Int64, hdr_len: Int64) -> span: Int64\n  requires frame_len >= 0 && hdr_len >= 0\n  ensures  span >= 0 && span <= frame_len\n  if hdr_len > frame_len\n    0\n  else\n    frame_len - hdr_len\n  end\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.3 Cross-Checking Bare-Metal Targets
      // -----------------------------------------------------------------------
      {
        id: "cross-checking-bare-metal",
        title: "Cross-Checking & Building Bare-Metal Targets",
        blocks: [
          {
            type: "p",
            text: "Before flashing firmware or deploying to an embedded board, cross-check your `no_alloc` modules against the target pointer width and ABI with `dm check --target arm64` or emit bare-metal object files for `arm32`, `riscv64`, and `wasm32` (see [Ch. 4.5](#guide/cross-compilation) for the full 6-target matrix):"
          },
          {
            type: "code",
            lang: "bash",
            title: "Cross-checking and verifying bare-metal code",
            code: "# 1. Type-check & enforce `no_alloc` for ARM64 and 32-bit ARMv7\ndm check --target arm64 examples/04_baremetal_uart_ringbuf.dm\ndm check --target arm32 examples/04_baremetal_uart_ringbuf.dm\n\n# 2. Formally verify all invariants & total contracts\ndm verify examples/04_baremetal_uart_ringbuf.dm\n\n# 3. Emit verified bare-metal object files (zero libc heap required)\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm32   -O2 --emit-obj -o uart_arm32.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target arm64   -O2 --emit-obj -o uart_arm64.o\ndm build examples/04_baremetal_uart_ringbuf.dm --verified --target riscv64 -O2 --emit-obj -o uart_rv64.o"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.4 Demantoid Memory Engine (DME) & --alloc-profile
      // -----------------------------------------------------------------------
      {
        id: "dme-allocator-profiles",
        title: "The Demantoid Memory Engine (DME) & `--alloc-profile`",
        blocks: [
          {
            type: "concept",
            why: "No single allocator tuning fits every workload: a short-lived CLI or memory-capped container wants minimal RSS, an analytics server wants Transparent Huge Pages and large hot caches, and a low-latency trading or audio loop cannot tolerate minor page-fault spikes.",
            when: "Keep the default `balanced` profile for general applications, or pass `--alloc-profile <profile>` to `dm build` (or set `DM_ALLOC_PROFILE=<profile>` at runtime) to match your deployment's memory/latency envelope.",
            how: "DME (`crates/demantoid-rt`) is Demantoid's pure-Rust slab/segment allocator built on **lock-free per-thread slabs**, workload **`AllocHint`s** (guiding placement and sizing), and an **O(1) 2-bit radix segment registry (`dme_owns_ptr`)** that distinguishes DME memory from `libc` or C library heaps in a single lookup. The selected profile configures hot free-slice caching, segment cache depth, OS decommit aggressiveness, Transparent Huge Page hints (`MADV_HUGEPAGE`), and write pre-faulting (`MADV_POPULATE_WRITE`)."
          },
          {
            type: "table",
            caption: "DME allocator profiles (`--alloc-profile` / `DM_ALLOC_PROFILE`)",
            headers: ["Profile", "Hot Free-Slice Cache", "Cached Segments", "OS Decommit & VM Hints", "Best Workload"],
            rows: [
              [
                "`balanced` *(default)*",
                "**2 MiB** *(32 slices)*",
                "Up to 2",
                "Lazy OS decommit",
                "General-purpose services, desktop apps, and everyday binaries."
              ],
              [
                "`low-footprint`",
                "**64 KiB** *(1 slice)*",
                "0",
                "Immediate OS decommit + releases last empty segment",
                "CLIs, serverless functions, and containers with strict RSS limits."
              ],
              [
                "`throughput`",
                "**4 MiB** *(64 slices)*",
                "Up to 4",
                "Lazy decommit + Transparent Huge Pages (`MADV_HUGEPAGE`)",
                "Memory-intensive servers, compilers, and batch analytics."
              ],
              [
                "`realtime`",
                "**2 MiB** *(32 slices)*",
                "Up to 4",
                "Pre-faults new segments (`MADV_POPULATE_WRITE`)",
                "Low-latency engines, HFT, and real-time loops sensitive to minor page faults."
              ]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Selecting a DME allocator profile and enabling FFI debug traps",
            code: "# Bake a profile into the compiled binary at startup\ndm build -O3 --alloc-profile low-footprint src/cli.dm -o bin/cli\ndm build -O3 --alloc-profile throughput    src/server.dm -o bin/server\ndm build -O3 --alloc-profile realtime      src/engine.dm -o bin/engine\n\n# Or override the default `balanced` profile via environment variable at runtime\nDM_ALLOC_PROFILE=low-footprint ./bin/app\n\n# Enable DME quarantine poisoning + `[DME FFI TRAP]` cross-allocator checks\nDM_ALLOC_DEBUG=1 ./bin/app\ndm test --ffi-debug"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Allocator Isolation & `[DME FFI TRAP]` (`DM_ALLOC_DEBUG=1` / `--ffi-debug`)",
            text: "DME memory is completely disjoint from `libc` `malloc`/`free` and third-party C heaps (`sqlite3_free`, `OPENSSL_free`). Enabling `DM_ALLOC_DEBUG=1` (or running `dm test --ffi-debug`) activates freed-slot quarantine poisoning and O(1) `dme_owns_ptr` validation—immediately aborting with `[DME FFI TRAP]` if foreign C memory is passed to DME or vice versa. See [Ch. 4.3 — C FFI & Audit](#guide/c-ffi-and-audit) for RAII FFI wrappers (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.4.5 Zero-Allocation Hot Loop Patterns
      // -----------------------------------------------------------------------
      {
        id: "zero-alloc-hot-loops",
        title: "Zero-Allocation Hot Loop Patterns",
        blocks: [
          {
            type: "p",
            text: "Even outside `no_alloc` modules, combining Demantoid's Layer 1–3 primitives lets your hot loops run at **0 heap allocations per iteration**. Six idiomatic patterns cover nearly every performance-critical inner loop: (1) pre-allocate `String.with_capacity(n)` / `Array.with_capacity(n)` outside the loop and reset with `.clear!`, (2) query `Map[String, V]` with a `StrView` (heterogeneous lookup), (3) keep bounded accumulators on the stack in `FixedArray`, (4) isolate temporary formatted strings in a `region`, (5) chain lazy iterators from `std.col.iter`, and (6) transfer finished buffers in O(1) with `take`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "zero_alloc_hot_loops.dm",
            doctest: true,
            code: "module ZeroAllocHotLoops\nimport std.col.map\nimport std.col.iter\n\nstruct Batch\n  items: Array[Int64]\nend\n\ndef main -> Int64\n  # 1. Pre-allocate + `.clear!` to reuse heap capacity across iterations (0 reallocs)\n  line_buf = String.with_capacity(64_u64)\n  scratch  = Array[Int64].with_capacity(16_u64)\n\n  # 2. Heterogeneous `Map[String, Int64]` lookup with `StrView` (0 String allocations)\n  routes = Map[String, Int64].new\n  routes.set!(\"/health\".to_string, 200)\n  routes.set!(\"/metrics\".to_string, 200)\n\n  # 3. Stack-only `FixedArray` for bounded hot-loop accumulators\n  counts: FixedArray[Int64, 4] = FixedArray.filled(0)\n\n  for i in 0...3\n    line_buf.clear!\n    line_buf << \"/health\"\n    view: StrView = line_buf\n    status = routes.get(view) ?? 404\n    assert status == 200\n\n    scratch.clear!\n    scratch.push!(i + 1)\n    scratch.push!((i + 1) * 10)\n    counts[i] = scratch[0] + scratch[1]\n\n    # 4. Lexical `region` for phase-scoped scratch strings (O(1) bump + O(1) bulk free)\n    region do |arena|\n      tag = arena.alloc_string(\"iter_#{i}\")\n      assert tag.size > 0\n    end\n  end\n\n  # 5. Lazy iterator (`std.col.iter.TakeIter`): 0 intermediate `Array` allocations\n  taken = iter.TakeIter[iter.RangeIter, Int64].from_iter(iter.range_iter(1, 10), 5)\n  total = 0\n  while Some(x) = taken.next!\n    total += x\n  end\n  assert total == 15\n\n  # 6. `take` moves `Array[Int64]` in O(1) instead of O(N) deep-cloning\n  batch = Batch.new(items: take scratch)\n  assert batch.items.size == 2_u64 && counts[2] == 33\n  puts \"hot_loop ok: total=#{total} batch=#{batch.items.size}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which of the following is ALLOWED inside a module declaring `no_alloc`?",
        options: [
          "`msg = \"id=#{n}\"` (string interpolation)",
          "`pool = Pool[Node].new`",
          "`FixedArray[UInt8, 64]`, `StrView`, `Bytes`, `view struct`, and all 9 `no_alloc` stdlib modules (`std.core.*`, `std.math.decimal`, `std.sync.thread`)",
          "`region do |arena| ... end`"
        ],
        answerIndex: 2,
        explanation:
          "Inside `no_alloc`, only stack/static types, views, `.rodata` literals, and the 9 `no_alloc` stdlib modules are permitted; any dynamic allocation is rejected by `dm check`."
      },
      {
        question: "Why should you run `dm check --target arm32` or `dm check --target arm64` when writing bare-metal `no_alloc` code?",
        options: [
          "Because `no_alloc` is ignored on `x86_64`",
          "To validate target-specific pointer/Size widths, ABI layouts, and `no_alloc` compliance before emitting object files",
          "Because `dm verify` only runs on ARM",
          "To enable garbage collection on embedded targets"
        ],
        answerIndex: 1,
        explanation:
          "Cross-checking with `--target` validates 32-bit vs 64-bit `Size`, struct layout, and target-specific `#[cfg]` branches early."
      },
      {
        question: "Which DME `--alloc-profile` should you pick for a memory-constrained container or CLI where minimizing RSS matters most?",
        options: [
          "`throughput`",
          "`realtime`",
          "`low-footprint`",
          "`balanced`"
        ],
        answerIndex: 2,
        explanation:
          "`low-footprint` shrinks the hot slice cache to 64 KiB, keeps 0 cached segments, and immediately decommits freed memory back to the OS."
      },
      {
        question: "What does `--alloc-profile realtime` do to eliminate minor page-fault latency spikes?",
        options: [
          "It disables virtual memory in the OS kernel",
          "It pre-faults newly allocated segments with `MADV_POPULATE_WRITE` while keeping up to 4 cached segments",
          "It forces every function into `no_alloc` mode",
          "It runs a stop-the-world compactor every millisecond"
        ],
        answerIndex: 1,
        explanation:
          "Pre-faulting segments via `MADV_POPULATE_WRITE` ensures physical pages are mapped up front rather than faulting inside latency-critical loops."
      }
    ]
  }
];
