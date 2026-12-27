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
    readMinutes: 16,
    cardSummary:
      "Start from the intuition of independent values and walk step by step through `x: T`, `mut`, `take`, `uses(@field)`, the 3 type categories, real `dm check` rejections, and deterministic LIFO cleanup (`Drop` & `defer`).",
    summary:
      "A step-by-step guide to Demantoid's zero-GC, zero-`<'a>` memory model: the independent-value mental model (MVS), how data passes into functions one mode at a time (`x: T`, `mut`, `take`, `uses`), when a type copies, clones, or moves, how `dm check` rejects memory bugs, and how LIFO cleanup works with `impl Drop` and `defer`.",
    badges: ["MVS Layer 1", "mut / take / uses", "Zero <'a>", "LIFO RAII", "LLVM noalias"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.1.1 The Core Idea: What Is MVS? (2-Minute Mental Model)
      // -----------------------------------------------------------------------
      {
        id: "mvs-mental-model",
        title: "The Core Idea: What Is MVS? (2-Minute Mental Model)",
        blocks: [
          {
            type: "p",
            text: "Before any compiler rules or memory layers, start with one simple intuition. When you write `a = 5; b = a; b = 10`, nobody is surprised that `a` is still `5` — numbers are **independent values**."
          },
          {
            type: "p",
            text: "In many languages (Java, Python, JavaScript, or pointers in Go/C++), objects and lists break that intuition: `b = a` makes two variables point to the same heap memory. Mutating `b` can silently change `a` from elsewhere in the program. That hidden sharing is **mutable aliasing**, and it is the root cause of iterator invalidation, data races, and dangling pointers."
          },
          {
            type: "p",
            text: "**Mutable Value Semantics (MVS)** extends the intuition of numbers to *all* your data (`struct`s, `String`, `Array[T]`, `Map`): every variable owns an independent value. Modifying `b` can never silently mutate `a`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "value_independence.dm — Every variable owns its own independent value",
            doctest: true,
            code: "module ValueIndependence\n\ndef main -> Int64\n  a = [1, 2, 3]\n  b = a          # `b` gets its own independent copy\n  b.push!(4)\n\n  # Mutating `b` never alters `a`\n  assert a.size == 3\n  assert b.size == 4\n  puts \"a=#{a.size} items, b=#{b.size} items\"\n  0\nend",
            caption: "Output: `a=3 items, b=4 items`. No hidden shared references and no spooky action at a distance."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Wait — does Demantoid copy an array every time I pass it to a function? No!",
            text: "You never have to write `&`, `ref`, or `const`: **passing a variable to a function (`sum_all(nums)`) is a read-only reference by default (O(1), 0 copies)**, equivalent to `&T` in Rust or `const T&` in C++. Copying only happens when you actually create a **second independent owner** (such as `b = a` or storing it in a `struct` without `take`)."
          },
          {
            type: "p",
            text: "From that single idea, all of **Layer 1** in Demantoid comes down to **3 straightforward rules**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Single owner**: every value belongs to exactly one variable. When that variable leaves its block, its memory (or file/socket) is freed immediately — no Garbage Collector.",
              "**Explicit, exclusive borrows**: by default, functions only *read* their arguments (`x: T`). If a function modifies your variable, you write `mut` at both the parameter and the call site, and the compiler forbids passing the same variable twice as `mut`.",
              "**No stored references in regular structs**: a regular `struct` always owns its fields. That is why you never need `<'a>` lifetime annotations like in Rust."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.2 The Big Picture: The 5 Memory Layers (+ no_alloc)
      // -----------------------------------------------------------------------
      {
        id: "five-layer-architecture",
        title: "The Big Picture: The 5 Memory Layers (+ `no_alloc`)",
        blocks: [
          {
            type: "p",
            text: "You do not need to memorize all 5 layers today: **80% of everyday code lives in Layer 1** (this chapter). Demantoid adds extra layers only for the specific patterns that need them, and each one is introduced gently in the upcoming chapters:"
          },
          {
            type: "table",
            caption: "Map of the 5 MVS memory layers (and where each is covered)",
            headers: ["Layer", "When you need it", "Core primitives", "Covered in"],
            rows: [
              [
                "**Layer 1 · Ownership + RAII**",
                "Everyday code: structs, collections, owned recursive trees (ASTs), files, and sockets.",
                "`x: T`, `mut`, `take`, `uses(@f)`, `Box[T]`/`indirect`, `Drop`, `defer`",
                "**This chapter (3.1)**"
              ],
              [
                "**Layer 2 · 2nd-Class Views**",
                "Slicing strings, byte buffers, or traversing `Pool` nodes with zero copies.",
                "`StrView`, `Bytes`, `Slice[T]`, `view struct`, `PoolCursor[T]`",
                "[Ch. 3.2](#guide/second-class-views)"
              ],
              [
                "**Layer 3 · Lexical Regions**",
                "Allocating many short-lived objects per request/frame and freeing them all at once.",
                "`region do |arena| ... end`",
                "[Ch. 3.3](#guide/regions-and-pools)"
              ],
              [
                "**Layer 4 · Generational Pools**",
                "Cyclic graphs, shared targets, or parent-linked trees.",
                "`Pool[T]` + `Handle[T]?` *(8 B niche)* + `pool.at(h)`",
                "[Ch. 3.3](#guide/regions-and-pools)"
              ],
              [
                "**Layer 5 · Structured Concurrency**",
                "Multi-core parallel work without data races.",
                "`task_scope`, `Channel[T]`, `Locked[T]`, `Atomic*`",
                "[Ch. 4.1](#guide/concurrency-task-scope)"
              ],
              [
                "**Bare-Metal Mode (`no_alloc`)**",
                "Firmware, kernels, drivers, or Wasm where heap allocation is forbidden.",
                "`no_alloc`, `FixedArray[T, N]`, `std.core.*`",
                "[Ch. 3.4](#guide/no-alloc-and-dme)"
              ]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Bonus: why this also supercharges the verifier and LLVM 23",
            text: "Because two `mut` parameters can never point to the same memory, the formal verifier ([Ch. 5.1](#guide/formal-verification-1)) proves contracts without worrying about aliasing, and LLVM 23 ([Ch. 5.3](#guide/llvm-proof-optimization)) automatically receives `noalias` and `readonly` to emit faster machine code."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.3 How Data Flows Into Functions (Step by Step)
      // -----------------------------------------------------------------------
      {
        id: "parameter-passing-modes",
        title: "How Data Flows Into Functions (Step by Step)",
        blocks: [
          {
            type: "p",
            text: "Whenever you call a function in Demantoid, the compiler makes **what the function does with each argument** explicit: just read it, mutate it in place, or take ownership of it. Let's walk through each mode one at a time, from most common to most specialized."
          },
          {
            type: "h3",
            text: "Step 1 · Read-Only Reference (`x: T`, default) vs In-Place Mutation (`mut x: T`)"
          },
          {
            type: "p",
            text: "How do you pass an `Array[Int64]`, `Map`, or large `struct` as a **read-only reference without copying**? **Just pass it as-is**, with no extra keyword. In Demantoid, every regular parameter `x: T` is automatically a read-only borrow (`readonly` in LLVM: **0 copies, 0 allocations**)."
          },
          {
            type: "p",
            text: "By contrast, when a function needs to modify the caller's variable in place (also with **0 copies**), you write `mut` **both in the signature and at the call site** — so any reader immediately sees which variables can change:"
          },
          {
            type: "code",
            lang: "dm",
            title: "step1_read_and_mut.dm — Read-only reference (`x: T`, 0 copies) and explicit mutation (`mut x: T`)",
            doctest: true,
            code: "module Step1ReadAndMut\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\n# Regular param `xs: Array[Int64]` = read-only reference (0 copies, like `&Vec<i64>`)\ndef sum_all(xs: Array[Int64]) -> Int64\n  total = 0\n  for x in xs\n    total += x\n  end\n  total\nend\n\n# Same for any struct: `acc: Account` is borrowed read-only (0 copies)\ndef summary(acc: Account) -> String\n  \"#{acc.owner}: $#{acc.balance}\"\nend\n\n# To mutate in place (also 0 copies), write `mut` at BOTH the signature and call site\ndef deposit!(mut acc: Account, amount: Int64)\n  acc.balance += amount\nend\n\n# Two `mut` parameters are always disjoint (LLVM `noalias`)\ndef transfer!(mut src: Account, mut dst: Account, amount: Int64) -> Bool\n  return false if amount <= 0 || src.balance < amount\n  src.balance -= amount\n  dst.balance += amount\n  true\nend\n\ndef main -> Int64\n  nums = [10, 20, 30, 40]\n  # `nums` is NOT copied or moved: it is passed by read-only reference\n  assert sum_all(nums) == 100 && nums.size == 4\n\n  # Local bindings are mutable by default\n  alice = Account.new(owner: \"Alice\".to_string, balance: 500)\n  bob   = Account.new(owner: \"Bob\".to_string,   balance: 200)\n\n  deposit!(mut alice, 50)\n  ok = transfer!(mut alice, mut bob, 150)\n  assert ok && alice.balance == 400 && bob.balance == 350\n\n  puts summary(alice)\n  puts summary(bob)\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Easy rule of thumb: locals vs parameters",
            text: "**Local variables** (`alice = Account.new(...)`) are mutable by default — you don't need to write `mut` when declaring them. **Function parameters**, by contrast, are read-only by default: if a function modifies an argument, you write `mut` in both the definition (`def deposit!(mut acc: Account, ...)`) and the call (`deposit!(mut alice, 50)`)."
          },
          {
            type: "h3",
            text: "Step 2 · Hand Over Ownership Without Copying (`take x: T`)"
          },
          {
            type: "p",
            text: "Sometimes you don't want to \"lend\" a value and get it back — you want to **hand it off permanently** (for example, closing an account or moving a large `Array[T]` into a struct without copying it). That is what `take` is for: it transfers ownership in O(1) with zero copy, and the compiler forbids touching the original variable afterwards:"
          },
          {
            type: "code",
            lang: "dm",
            title: "step2_take_move.dm — Explicit ownership transfer with `take`",
            doctest: true,
            code: "module Step2TakeMove\n\nstruct Account\n  owner: String\n  balance: Int64\nend\n\n# `take` moves ownership in O(1) with zero copy; `close_account` now owns `acc`\ndef close_account(take acc: Account) -> Int64\n  acc.balance\nend\n\ndef main -> Int64\n  alice = Account.new(owner: \"Alice\".to_string, balance: 350)\n\n  final_bal = close_account(take alice)\n  # From here on, `alice` has been moved: using it again triggers M0001\n  assert final_bal == 350\n  puts \"Closed account with final balance: #{final_bal}\"\n  0\nend"
          },
          {
            type: "h3",
            text: "Step 3 · Fine-Grained Control in Methods: Field Allowlists (`uses(@field)`)"
          },
          {
            type: "p",
            text: "**The problem:** on a `struct` with multiple fields (like `Ledger` with `@fee_bps`, `@balances`, and `@frozen`), a regular method inside `impl` can silently read or modify **any `@field`**. Looking only at `def apply_fee!(mut target: Array[Int64])`, you cannot tell which internal fields of `self` it touches — and if a developer accidentally writes `@fee_bps = 0` or touches `@frozen`, the compiler won't stop them."
          },
          {
            type: "p",
            text: "**The solution:** adding `uses(...)` as the first parameter turns the signature into a **compile-time allowlist checked by `dm check`**. The method can only touch the fields you list, and can only write to the ones marked `mut`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`uses(@fee_bps)`**: the method can **only read `@fee_bps`**. Trying to mutate `@fee_bps = 0` or access an unlisted field (like `@frozen`) fails compilation with `error[M0002]`.",
              "**`uses(mut @frozen)`**: allows mutating only `@frozen` while blocking access to `@fee_bps` and `@balances`.",
              "**`uses(@fee_bps, mut @balances)`**: documents and enforces at a glance that the method reads `@fee_bps`, mutates `@balances`, and never touches `@frozen`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "step3_uses_partial.dm — Restricting which fields of `self` a method can read or mutate",
            doctest: true,
            code: "module Step3UsesPartial\n\nstruct Ledger\n  fee_bps: Int64\n  balances: Array[Int64]\n  frozen: Bool\nend\n\nimpl Ledger\n  # Allowlist: can ONLY read `@fee_bps`.\n  # Writing `@fee_bps = 0` or reading `@frozen` here triggers M0002 in `dm check`.\n  pub def apply_fee!(uses(@fee_bps), mut target: Array[Int64])\n    n = target.size.to_i64\n    for i in 0...n\n      amt = target[i]\n      target[i] = amt - (amt * @fee_bps) / 10_000\n    end\n  end\n\n  # Allowlist with write permission ONLY on `@frozen`\n  pub def freeze!(uses(mut @frozen))\n    @frozen = true\n  end\n\n  # Declares both permissions: reads `@fee_bps`, mutates `@balances` (never touches `@frozen`)\n  pub def settle_all!(uses(@fee_bps, mut @balances))\n    apply_fee!(mut @balances)\n  end\nend\n\ndef main -> Int64\n  ledger = Ledger.new(fee_bps: 100, balances: [10_000, 20_000], frozen: false)\n  ledger.settle_all!\n  assert ledger.balances[0] == 9_900 && ledger.balances[1] == 19_800\n  ledger.freeze!\n  assert ledger.frozen\n  0\nend"
          },
          {
            type: "table",
            caption: "Summary of the 4 parameter passing modes",
            headers: ["Mode", "Signature & call", "What it does", "What `dm check` guarantees"],
            rows: [
              [
                "**Read-only** *(default)*",
                "`def f(x: T)` → `f(val)`",
                "Borrows `val` with zero copies or moves (`readonly` in LLVM).",
                "Cannot mutate `x`, pass `mut x.field`, or move it with `take`."
              ],
              [
                "**Exclusive mutation**",
                "`def f!(mut x: T)` → `f!(mut val)`",
                "Mutates `val` in place (`noalias` in LLVM).",
                "Forbids passing `mut a` twice or mixing `mut a` with any other access to `a`."
              ],
              [
                "**Ownership transfer (move)**",
                "`def f(take x: T)` → `f(take val)`",
                "Moves ownership in O(1); `f` drops the value when done.",
                "Forbids reusing `val` afterwards (`M0001`) and runs `drop!` exactly once."
              ],
              [
                "**Field allowlist**",
                "`def m(uses(@a, mut @b))`",
                "Restricts the method to reading only `@a` and mutating only `@b`.",
                "Rejects writing to `@a` or touching any unlisted field (`M0002`)."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.4 Copy, Clone, or Move? The 3 Type Categories
      // -----------------------------------------------------------------------
      {
        id: "value-taxonomy-cheat-sheet",
        title: "Copy, Clone, or Move? The 3 Type Categories",
        blocks: [
          {
            type: "p",
            text: "Now that you know how function calls work, the next natural question is: **what happens when I write `b = a` or store a variable in a struct (`User.new(tags: tags)`)?** Every type in Demantoid falls into exactly one of **3 categories**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**`Copy` types (small & flat)**: numbers (`Int64`, `Float64`), `Bool`, `Char`, `Handle[T]`, and views like `StrView`. Assigning copies a few bytes in registers (0 heap); both variables remain valid.",
              "**Clonable owned types**: `String`, `Array[T]`, `Map[K, V]`, `Set[T]`, `Box[T]`/`indirect`, and plain structs containing them. Assigning without `take` **clones** to keep values independent (`a` stays valid). Writing **`take a`** skips cloning and moves in O(1).",
              "**Move-only resources**: `File`, `Pool[T]`, C handles, or any `struct` with `impl Drop`. Silently duplicating an open file makes no sense, so these **always move** and are never implicitly cloned."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "three_categories_demo.dm — Copy vs implicit clone vs O(1) `take`",
            doctest: true,
            code: "module ThreeCategoriesDemo\n\nstruct User\n  name: String\n  tags: Array[Int64]\nend\n\ndef main -> Int64\n  # 1. Copy (stack): trivial bitwise copy\n  x = 42\n  y = x\n  assert x == 42 && y == 42\n\n  # 2a. String (O(1) COW + 23B SSO): cloning is practically free\n  label = \"admin\".to_string\n  label_copy = label\n\n  # 2b. Array[T] (NOT COW): without `take` it deep-copies O(N); with `take` it moves O(1)\n  tags = [10, 20, 30]\n  u1 = User.new(name: label_copy, tags: tags)        # O(N) deep copy; `tags` stays valid\n  u2 = User.new(name: take label, tags: take tags)   # O(1) zero-copy move; `tags` moved\n\n  assert u1.tags.size == 3 && u2.tags.size == 3\n  0\nend"
          },
          {
            type: "table",
            caption: "At a glance: when does a copy happen and when does it NOT? (with `nums: Array[Int64]`)",
            headers: ["What you write", "What happens in memory", "Cost"],
            rows: [
              ["`sum_all(nums)` *(regular param `x: T`)*", "**Read-only reference** (`readonly` in LLVM, like `&T` or `const T&`). `nums` stays valid.", "**O(1) · 0 copies**"],
              ["`sort!(mut nums)` *(`mut x: T` param)*", "**Exclusive mutable reference** (`noalias` in LLVM, like `&mut T`).", "**O(1) · 0 copies**"],
              ["`User.new(tags: take nums)` / `f(take nums)`", "**Ownership move** (`nums` cannot be used again: `M0001`).", "**O(1) · 0 copies**"],
              ["`b = nums` or `User.new(tags: nums)` *(no `take`)*", "**Clone** so the destination becomes an independent owner (`String` = O(1) COW; `Array`/`Map` = O(N) deep copy).", "**O(N) on `Array`**"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "#1 Performance Trap: `String` is O(1) COW, `Array[T]` is O(N) Deep Copy When Stored",
            text: "Remember the table above: **passing** an `Array[T]` to `def sum_all(xs: Array[Int64])` makes **0 copies**. The O(N) deep copy only happens when you **assign (`b = tags`) or store it in a struct/collection without `take` (`User.new(tags: tags)`)**, because `Array[T]` is NOT COW (unlike `String`, which uses O(1) COW + 23-byte SSO). Whenever you no longer need the local array while storing it, write `take tags` to move it in **O(1) with zero copies**."
          },
          {
            type: "table",
            caption: "Quick reference: the 3 value categories",
            headers: ["Category", "Examples", "On assign / store (`b = a`, `S.new(f: a)`)", "With `take a` or `return local`"],
            rows: [
              [
                "**1. `Copy`**",
                "Numbers, `Bool`, `Char`, `Handle[T]`, `StrView`, `Bytes`, POD structs",
                "Bitwise copy (0 heap); `a` stays valid.",
                "Always trivial bitwise copy (0 heap)."
              ],
              [
                "**2. Clonable Owned**",
                "`String` *(O(1) COW)*, `Array[T]` *(O(N) deep copy)*, `Box[T]`/`indirect`, `Map`, `Set`, regular structs",
                "Automatically clones `a` (`a` stays valid).",
                "`take a` and `return local` move in **O(1) zero-copy** (`M0001` if `a` is reused)."
              ],
              [
                "**3. Move-Only**",
                "`struct` with `impl Drop`, `Pool[T]`, `File`, FFI handles",
                "**Always moves**, never clones silently (`M0001` on reuse, `M0006` if moved out of a borrow).",
                "Single owner; `drop!` runs exactly once."
              ]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.5 What Happens When You Break an MVS Rule? (No <'a> Lifetimes)
      // -----------------------------------------------------------------------
      {
        id: "why-mvs-needs-no-lifetimes",
        title: "What Happens When You Break an MVS Rule? (No `<'a>` Lifetimes Needed)",
        blocks: [
          {
            type: "p",
            text: "If you are coming from Rust, you might wonder: *how does Demantoid prevent dangling pointers, iterator invalidation, and aliasing without `<'a>` lifetime generics?* The secret is that **no regular `struct` can store borrowed references**, and **every borrow lasts only for a single call**. Because of that, `dm check` never has to solve global lifetime graphs — it only checks 4 local rules right at each call site."
          },
          {
            type: "p",
            text: "Explore the 4 most common Layer-1 mistakes one by one, along with the verbatim `dm check` diagnostic that stops compilation:"
          },
          {
            type: "contract_guard",
            eyebrow: "MVS Rules · Compile-Time Rejection in `dm check`",
            title: "4 real MVS bugs rejected at compile time",
            subtitle: "Instead of hitting memory corruption or use-after-free in production, `dm check` rejects each violation with an exact code (`M0001`–`M0004`) and a concrete fix. Click each case:",
            cases: [
              {
                label: "1. Aliasing",
                errorCode: "M0004",
                intro: "Trying to pass the same variable `v1` **twice as `mut`** in the same call (`transfer!(mut v1, mut v1)`). That would break exclusive mutability and LLVM's `noalias` guarantee.",
                codeTitle: "m0004_alias.dm — Two `mut` borrows of the same value",
                stage: "MVS Rule 3",
                statusLabel: "✕ MVS aliasing",
                bugLines: [13],
                code: "struct Vault\n  balance: Int64\nend\n\ndef transfer!(mut a: Vault, mut b: Vault)\n  a.balance -= 10\n  b.balance += 10\nend\n\ndef main\n  v1 = Vault.new(balance: 100)\n  # Bug: passing `v1` twice as `mut` in the same call\n  transfer!(mut v1, mut v1)\nend",
                command: "dm check m0004_alias.dm",
                output: "error[M0004]: cannot pass `mut v1` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> m0004_alias.dm:13:21\n   |\n13 |   transfer!(mut v1, mut v1)\n   |                     ^^^^^^ second mutable access to `v1` in this call\n   |\n   = help: MVS requires exclusive mutable access: copy/clone one value or split into two separate calls",
                whyTitle: "How to fix it",
                explanation: "Pass two distinct values (`transfer!(mut v1, mut v2)`), split the work into two separate statements, or `.clone` if you genuinely want two independent copies. Even passing two disjoint fields of the same struct (`swap!(mut p.x, mut p.y)`) triggers `M0004` because exclusivity is checked on the root binding `p` — copy to locals or use `uses(@x)` inside an `impl` method."
              },
              {
                label: "2. Use after take",
                errorCode: "M0001",
                intro: "Handing ownership of `v1` to `consume(take v1)` and then trying to read `v1.name` on the next line after `v1` is no longer ours.",
                codeTitle: "m0001_use_after_take.dm — Using a moved value",
                stage: "Moved ownership",
                statusLabel: "✕ Use-after-move",
                bugLines: [12],
                code: "struct Vault\n  name: String\n  balance: Int64\nend\n\ndef consume(take v: Vault) -> Int64 = v.balance\n\ndef main\n  v1 = Vault.new(name: \"A\".to_string, balance: 100)\n  _ = consume(take v1)\n  # Bug: `v1` was already moved above via `take`\n  puts v1.name\nend",
                command: "dm check m0001_use_after_take.dm",
                output: "error[M0001]: use of moved value `v1` (ownership was already transferred via `take`)\n  --> m0001_use_after_take.dm:12:8\n   |\n12 |   puts v1.name\n   |        ^^ `v1` used here after move\n...\n10 |   _ = consume(take v1)\n   |               ------- `v1` was moved here\n   |\n   = help: ownership of this value was already transferred (via `take` or `consumes`); pass by borrow or `.clone` first if you need to reuse it",
                whyTitle: "How to fix it",
                explanation: "If you still need `v1` afterwards, read `v1.name` before the `take`, change `consume` to borrow (`v: Vault`) instead of `take`, or clone explicitly."
              },
              {
                label: "3. Projected mut",
                errorCode: "M0003",
                intro: "Accepting an immutable parameter `v: Vault` and trying to sneak one of its fields (`mut v.name`) into a mutating function.",
                codeTitle: "m0003_projected_mut.dm — Mutating a field of an immutable parameter",
                stage: "Projected mutability",
                statusLabel: "✕ Immutable param",
                bugLines: [12],
                code: "struct Vault\n  name: String\nend\n\ndef rename!(mut s: String)\n  s << \"!\"\nend\n\n# `v: Vault` is an immutable borrow by default\ndef bad_project(v: Vault)\n  # Bug: you cannot borrow `mut v.name` when `v` is not `mut`\n  rename!(mut v.name)\nend",
                command: "dm check m0003_projected_mut.dm",
                output: "error[M0003]: cannot pass immutable parameter `v` as `mut` (MVS rule: declare parameter as `mut v`)\n  --> m0003_projected_mut.dm:12:11\n   |\n12 |   rename!(mut v.name)\n   |           ^^^^^^^^^^ `v` is immutable\n   |\n   = help: change the parameter declaration to `mut v`",
                whyTitle: "How to fix it",
                explanation: "Mutability always flows from the enclosing binding: if `bad_project` modifies `v.name`, declare it as `def bad_project!(mut v: Vault)` so the caller sees it too."
              },
              {
                label: "4. Read-only uses",
                errorCode: "M0002",
                intro: "Inside a method with a partial borrow `uses(@balance)`, attempting to write to `@balance` when only read access was requested.",
                codeTitle: "m0002_readonly_uses.dm — Writing to a read-only `uses` field",
                stage: "Partial field borrow",
                statusLabel: "✕ Read-only field",
                bugLines: [9],
                code: "struct Vault\n  balance: Int64\nend\n\nimpl Vault\n  # `@balance` was declared read-only in `uses(...)`\n  def inspect(uses(@balance))\n    # Bug: writing to a read-only field\n    @balance = 99\n  end\nend",
                command: "dm check m0002_readonly_uses.dm",
                output: "error[M0002]: cannot mutate `@balance`: declared read-only in `uses(...)`; use `uses(mut @balance)`\n  --> m0002_readonly_uses.dm:9:5\n   |\n 9 |     @balance = 99\n   |     ^^^^^^^^ `@balance` is read-only in `uses(...)`\n   |\n   = help: change `@balance` to `mut @balance` in `uses(...)`",
                whyTitle: "How to fix it",
                explanation: "Change the signature to `def inspect!(uses(mut @balance))` if the method genuinely needs to modify `@balance`, or remove the assignment if it should remain read-only."
              }
            ]
          },
          {
            type: "table",
            caption: "Complete MVS diagnostic reference (`M0001`–`M0006` & `M0010`)",
            headers: ["Code", "What happened", "How to fix it"],
            rows: [
              ["`M0001`", "Use of a moved value (after `take`, moving a `Drop` resource, or `s.spawn(take x)`).", "Do not reuse the variable after moving it, or `.clone` first if a copy is needed."],
              ["`M0002`", "Mutating an immutable parameter or a read-only `uses(@field)`.", "Declare `mut x: T` or change `uses(@f)` to `uses(mut @f)`."],
              ["`M0003`", "Passing an immutable parameter (or field `mut v.name`) as `mut`.", "Declare the enclosing parameter as `mut v: T`."],
              ["`M0004`", "Mutable aliasing in the same call (`mut a, mut a`, or `mut a` + read/`take` of `a`), or using a `PoolCursor` after mutating its `Pool`.", "Use two distinct values, split into two statements, or re-acquire `pool.at(h)` after mutating."],
              ["`M0005`", "Second-class view escape: storing `StrView`/`Bytes`/`PoolCursor[T]` in a regular `struct` or returning a view of a local.", "Store `String`/offsets/`Handle[T]` or use `view struct` ([Ch. 3.2](#guide/second-class-views))."],
              ["`M0006`", "Moving a move-only `Drop` resource out of a borrowed parameter or `@field`.", "Accept it as `take x: T`, borrow it, or extract via `Option`."],
              ["`M0010`", "Concurrent MVS violation in `task_scope` (mutating an unsynchronized shared local).", "Move via `s.spawn(take x)` or synchronize with `Locked[T]` / `Atomic*` / `Channel[T]` ([Ch. 4.1](#guide/concurrency-task-scope))."]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.1.6 Automatic Cleanup on Scope Exit: impl Drop and defer
      // -----------------------------------------------------------------------
      {
        id: "deterministic-lifo-raii",
        title: "Automatic Cleanup on Scope Exit: `impl Drop` and `defer`",
        blocks: [
          {
            type: "p",
            text: "With no Garbage Collector, when does a file, socket, or lock get closed? **At the exact `end` of the block where it was created**, in **LIFO** order (*Last-In, First-Out*, like a stack of plates: the last resource you open is the first one closed). This happens on every exit path — normal fallthrough, `return`, `break`, or early error return via `try`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`impl Drop for MyType`** (`def drop!`): use this when designing a **reusable resource type** (`File`, `TcpStream`, a C handle, or `Lease`). Callers can never forget to close it.",
              "**`defer { ... }`**: use this for a **one-off cleanup action** tied to the current block (such as releasing a lock or logging teardown). Unlike Go, Demantoid's `defer` runs at the end of the **block** (not the whole function), so using `defer` inside a loop never accumulates leaks."
            ]
          },
          {
            type: "p",
            text: "Trace this example step by step: `run_tx` creates `outer` (`#1`), registers a `defer`, opens two resources inside an `if` block (`#2` and `#3`), and then aborts early with an error at `try charge(50, 100)`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "raii_defer_demo.dm — Strict LIFO order even on early `try` exit",
            doctest: true,
            code: "module RaiiDeferDemo\n\nenum TxError = InsufficientFunds\n\nstruct Lease\n  id: Int64\n  label: String\nend\n\nimpl Drop for Lease\n  def drop!\n    puts \"  [drop!] lease ##{@id} (#{@label})\"\n  end\nend\n\ndef charge(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  return Err(TxError::InsufficientFunds) if cost > balance\n  Ok(balance - cost)\nend\n\ndef run_tx(balance: Int64, cost: Int64) -> Result[Int64, TxError]\n  outer = Lease.new(id: 1, label: \"outer\".to_string)\n  defer { puts \"  [defer] releasing lock before outer drops (id=#{outer.id})\" }\n\n  if true\n    _inner_a = Lease.new(id: 2, label: \"inner_a\".to_string)\n    _inner_b = Lease.new(id: 3, label: \"inner_b\".to_string)\n    # At this `end`: #3 drops first, then #2 drops (strict LIFO)\n  end\n\n  # `charge(50, 100)` returns Err -> `try` exits early, running `defer` and then `outer.drop!`\n  remaining = try charge(balance, cost)\n  Ok(remaining)\nend\n\ndef main -> Int64\n  match run_tx(50, 100)\n  when Ok(rem) then puts \"Remaining: #{rem}\"\n  when Err(_)  then puts \"Transaction aborted cleanly with LIFO cleanup\"\n  end\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Actual output of `dm run raii_defer_demo.dm`",
            code: "$ dm run raii_defer_demo.dm\n  [drop!] lease #3 (inner_b)                              # 1) last opened in `if` drops first\n  [drop!] lease #2 (inner_a)                              # 2) first opened in `if` drops second\n  [defer] releasing lock before outer drops (id=1)        # 3) `try` fails -> `defer` runs\n  [drop!] lease #1 (outer)                                # 4) `outer` drops last\nTransaction aborted cleanly with LIFO cleanup",
            caption: "Every resource is cleaned up in exact reverse creation order — zero leaks even on error paths."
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
          "To restrict the method with a compile-time allowlist: it can only read `@fee_bps`, and `dm check` rejects writes to it or access to unlisted fields (`M0002`)",
          "To make `@fee_bps` globally mutable across threads",
          "To allocate `@fee_bps` inside a lexical `region`",
          "To disable `Drop` on the struct"
        ],
        answerIndex: 0,
        explanation:
          "`uses(@field)` / `uses(mut @field)` turns the method signature into a compile-time allowlist: writing to a read-only field or touching any unlisted field triggers `error[M0002]`."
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
        title: "What Is a View and What Does \"Second-Class\" Mean?",
        blocks: [
          {
            type: "p",
            text: "Imagine you receive a 10 KB HTTP request inside a `String` (`raw = \"GET /users/42 HTTP/1.1\\r\\n...\"`) and only want to read the method (`\"GET\"`) and path (`\"/users/42\"`). Creating a brand-new `String` for each piece wastes CPU and memory copying text that is **already in memory**."
          },
          {
            type: "p",
            text: "A **view** (`StrView`, `Bytes`, `Slice[T]`) is simply a **read-only window** into text or bytes owned by someone else: under the hood it is just two numbers (*where it starts* and *how long it is* — **0 copies, 0 heap**)."
          },
          {
            type: "p",
            text: "Because a view **does not own** the memory it points to, there is only one danger: **the owner gets destroyed while the view is still pointing there** (a dangling pointer). Rust solves this by requiring `<'a>` lifetime annotations everywhere. Demantoid takes a much simpler route: views are **temporary (\"second-class\")** — you can use them *right now*, but **you cannot save them for later**. That comes down to just **2 easy-to-remember rules**:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Do not store a view inside a regular `struct` (MVS Rule 1):** if a regular `struct` (like a cache) stored a `StrView`, that cache could outlive the original buffer by hours. If you need to keep text long-term, store an owned `String` (or if you just want to group views temporarily while parsing, use a `view struct`).",
              "**Do not return a view of a variable created inside the same function (MVS Rule 2):** if you create `local = \"temporary\".to_string` inside a function, `local` is destroyed at `end`; returning `local.as_str` would point to freed memory. By contrast, you **can** return a view sliced from a **parameter** passed by the caller, because the caller keeps that buffer alive."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "good_views.dm — ✅ What IS allowed: returning a view of a parameter",
            doctest: true,
            code: "module GoodViews\n\n# ✅ Allowed: the returned view comes from parameter `line`,\n# which stays alive in the caller after `extract_path` returns.\ndef extract_path(line: StrView) -> StrView\n  line.trim\nend\n\ndef main -> Int64\n  raw = \"   /api/v1/users   \".to_string\n  path = extract_path(raw)   # `raw` stays alive; `path` is a zero-copy window\n  assert path == \"/api/v1/users\"\n  0\nend",
            caption: "`path` points directly into the bytes inside `raw` with 0 copies. Because `raw` is still alive in `main`, this is 100% safe."
          },
          {
            type: "p",
            text: "Now look at **what is NOT allowed**: breaking either of the 2 rules is rejected immediately at compile time with `M0005`:"
          },
          {
            type: "contract_guard",
            eyebrow: "Second-Class Views · Compile-Time Rejection in `dm check`",
            title: "2 view escapes rejected by `M0005`",
            subtitle: "With zero `<'a>` lifetime annotations, `dm check` blocks storing views in persistent structs and escaping views of dropped locals. Explore each case:",
            cases: [
              {
                label: "1. Persistent struct",
                errorCode: "M0005",
                intro: "Trying to store a `StrView` field inside a normal persistent `struct` (`BadCache`), which would allow the view to outlive its backing buffer.",
                codeTitle: "m0005_store_in_struct.dm — View field inside a persistent struct",
                stage: "MVS Rule 1",
                statusLabel: "✕ Struct escape",
                bugLines: [5],
                code: "module ErrStore\n\n# Persistent struct storing a second-class view\nstruct BadCache\n  key: StrView\n  hits: Int64\nend",
                command: "dm check m0005_store_in_struct.dm",
                output: "error[M0005]: persistent struct `BadCache` cannot store second-class view field `key` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `BadCache` as `view struct`\n  --> m0005_store_in_struct.dm:5:3\n   |\n 5 |   key: StrView\n   |   ^^^^^^^^^^^^ second-class view field `key` in persistent struct\n   |\n   = help: store an owned type (`String`, `Array[UInt8]`, `Handle[T]`) or declare `view struct BadCache`",
                whyTitle: "How to fix it",
                explanation: "Store an owned `String` (or `Range[Size]` offsets / `Handle[T]`) if the struct must outlive the current call, or declare `view struct BadCache` if it only lives on the stack."
              },
              {
                label: "2. Return local",
                errorCode: "M0005",
                intro: "Creating a local `String` inside `dangle` and returning a view (`local.as_str`) that would point to freed memory as soon as the function exits.",
                codeTitle: "m0005_return_local.dm — Returning a view of a dropped local",
                stage: "MVS Rule 2",
                statusLabel: "✕ Dangling view",
                bugLines: [6],
                code: "module ErrReturn\n\n# Returning a view derived from a local String\ndef dangle -> StrView\n  local = \"temporary\".to_string\n  local.as_str\nend",
                command: "dm check m0005_return_local.dm",
                output: "error[M0005]: cannot return second-class view derived from a local variable dropped at end of scope (MVS view escape rule); return owned `String`/struct or borrow from a parameter\n  --> m0005_return_local.dm:6:3\n   |\n 6 |   local.as_str\n   |   ^^^^^^^^^^^^ view derived from local variable cannot escape this function\n   |\n   = help: return an owned `String` (`.to_string`) or return a view borrowed from a function parameter",
                whyTitle: "How to fix it",
                explanation: "Return the owned `String` directly (`-> String`, moved in O(1) with zero copy), or derive the returned view from a function parameter whose owner outlives the call."
              }
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Key rules: mutating the owner, `Option`/`Result`, and `task_scope`",
            text: "Never mutate or clear (`<<`, `push!`, `clear!`, `truncate!`) an owning `String` or `Array` while a `StrView` or `view struct` derived from it is still in use — finish reading the view or copy `.to_string` first. Stack wrappers such as `Option[StrView]` and `Result[HttpRequest, ParseError]` (as well as stack-local literal slices/arrays that do not escape) inherit second-class status: they work freely on the stack and in return types, but cannot be stored in persistent structs or captured/moved into `task_scope` threads."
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
                "`PoolCursor[T]`",
                "**16 B / 8 B** `(pool_ptr, Handle[T])`",
                "`Copy`, 2nd-class *(non-escapable)*",
                "Ephemeral cursor created via `pool.at(h)` for multi-hop graph/tree traversal like `cur.parent?.parent?.name` without repeating `pool[...]` ([Ch. 3.3](#guide/regions-and-pools))."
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
            text: "Two compiler guarantees make returning views effortless and completely allocation-free: (1) returning `StrView` directly from `@field` (`def host_view -> StrView = @host`) borrows directly from the receiver's field without copying into a callee-local SSO slot (no dangling pointers even at `-O0`), and (2) `if`/`match` expressions mixing owned `String` and `StrView` branches automatically widen to `StrView` with **0 heap allocations** (however, if *any* branch returns a view derived from a local `String` dropped at scope exit, `dm check` rejects the entire expression with `M0005`):"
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
    title: "Layers 1, 3 & 4: `indirect`/`Box[T]` Trees, `region` Arenas & `Pool[T]`/`Handle[T]?`",
    shortTitle: "Trees, Regions & Pools",
    level: "Intermediate",
    readMinutes: 18,
    cardSummary:
      "When to use owned recursive trees (`indirect` / `Box[T]`) vs graphs and shared targets (`Pool[T]` + 8-byte `Handle[T]?` + `pool.at(h)` cursor), plus O(1) bump arenas (`region do |arena|`) and `Shared[T]`.",
    summary:
      "Complete guide to dynamic and linked structures with zero GC and zero `<'a>`: owned recursive trees & ASTs via `indirect` / `Box[T]` (Layer 1), phase-scoped `region do |arena|` arenas (Layer 3), graphs/parent pointers/shared targets via `Pool[T]`, 8-byte niche `Handle[T]?`, and `PoolCursor[T]` (`pool.at(h)`, Layer 4), plus `Shared[T]` and the architectural decision matrix.",
    badges: ["indirect / Box[T]", "region Arena", "Pool[T] / Handle[T]?", "PoolCursor[T]", "Shared[T]"],
    sections: [
      // -----------------------------------------------------------------------
      // 3.3.1 Owned Recursive Trees: indirect & Box[T] (Zero Pool!)
      // -----------------------------------------------------------------------
      {
        id: "owned-recursive-trees",
        title: "First: Is It an Owned Tree? Use `indirect` / `Box[T]` (Zero `Pool`)",
        blocks: [
          {
            type: "p",
            text: "Before reaching for `Pool[T]`, ask one simple question: **does every child node have a single owner** (an AST, binary tree, or singly-linked list), **or do multiple objects point to the same node / need cycles and parent pointers**?"
          },
          {
            type: "p",
            text: "**The problem:** if you write a plain recursive AST like `enum Expr = Lit(Int64) | Add(Expr, Expr)`, Demantoid lays out enums and structs **unboxed and inline**, so `Expr` would contain another `Expr` forever. `dm check` immediately rejects it with **`error[T0025]`**. Forcing you to spin up a `Pool[Expr]` and thread `pool` into every recursive function would be unnecessary boilerplate when your tree has no cycles and no shared targets."
          },
          {
            type: "p",
            text: "**The solution (Layer 1 · `indirect` and `Box[T]`):** add a single keyword — **`indirect`** — to insert a uniquely owned heap pointer (`Box[T]`, 8 bytes on 64-bit):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`indirect enum Expr = ...`**: automatically boxes recursive variant payloads in `Box[Expr]`. Construction (`Expr::Add(Expr::Lit(2), ...)`) and pattern matching (`when Expr::Add(a, b)`) auto-box and auto-unbox **100% transparently**.",
              "**`tail: indirect ListNode?`**: desugars to `Option[Box[ListNode]]`, which uses an **8-byte niche pointer** (`null` = `None`, non-null = `Some(Box[ListNode])`, **0 extra tag bytes**) and chains cleanly with safe navigation `node.tail?.tail?.head`.",
              "**Explicit `Box[T]` (`Box.new(val)`)**: unique heap owner with field/method auto-deref (`b.head = 99`), `.value` / `.unbox`, deep clone on copy, O(1) move on `take`, automatic recursive `Drop` on scope exit, and native support in `dm verify`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "recursive_ast_box_demo.dm — Owned recursive AST & list with `indirect` and `Box[T]` (zero `Pool`)",
            doctest: true,
            code: "module RecursiveAstBoxDemo\n\n# 1) Owned AST: `indirect enum` avoids infinite size (T0025) with zero Pool boilerplate\nindirect enum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)\n  | Mul(Expr, Expr)\n\ndef eval(e: Expr) -> Int64\n  match e\n  when Expr::Lit(n)    then n\n  when Expr::Add(a, b) then eval(a) + eval(b)\n  when Expr::Mul(a, b) then eval(a) * eval(b)\n  end\nend\n\n# 2) Recursive struct: `indirect ListNode?` compiles to an 8-byte niche pointer (null = None)\nstruct ListNode\n  head: Int64\n  tail: indirect ListNode?\nend\n\ndef main -> Int64\n  ast = Expr::Add(Expr::Lit(2), Expr::Mul(Expr::Lit(3), Expr::Lit(4)))\n  assert eval(ast) == 14\n\n  n3 = ListNode.new(head: 30, tail: nil)\n  n2 = ListNode.new(head: 20, tail: n3)\n  n1 = ListNode.new(head: 10, tail: n2)\n  assert (n1.tail?.tail?.head ?? -1) == 30\n\n  # 3) Explicit `Box[T]`: field reads and mutations auto-deref transparently\n  b = Box.new(ListNode.new(head: 7, tail: nil))\n  b.head = 99\n  assert b.head == 99\n  puts \"eval=#{eval(ast)}, third=#{n1.tail?.tail?.head ?? -1}, box=#{b.head}\"\n  0\nend",
            caption: "Output: `eval=14, third=30, box=99`. At the end of `main`, every node is freed recursively via RAII (0 GC, 0 `<'a>`). See the full verified example in `examples/08_recursive_ast_box.dm`."
          },
          {
            type: "callout",
            kind: "tip",
            title: "One-sentence rule of thumb: `indirect`/`Box[T]` vs `Pool[T]`?",
            text: "If **every node has a single owner** (ASTs, expression trees, singly-linked lists, binary trees without parent pointers), use **`indirect` / `Box[T]`**. If **two objects point to the same node**, or you need **parent pointers** (`child.parent`) or **cycles** (graphs, UI scene trees, game entities), use **`Pool[T]` + `Handle[T]?`** below."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.2 Layer 3: Lexical region Arenas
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
              "**O(1) bump allocation with dynamic slab chaining:** `arena.alloc_string(s)` writes sequentially into the active region slab without general-purpose allocator lock contention, and automatically chains additional slabs for large scratch phases (for arena-like graphs of arbitrary structs, use `Pool[T]`).",
              "**Safe mutation (COW detach):** mutating a region string (`route << \"/x\"`) automatically detaches it onto the heap without corrupting the region slab or reading a heap header.",
              "**Live telemetry:** `arena.used` returns the exact byte count allocated in the current phase (`UInt64`), composable with `std.core.mem` helpers like `mem.align16_up`.",
              "**Deterministic O(1) bulk reclamation:** At `end`, the entire arena resets/frees in one step—zero per-object `free()` loops, zero GC pauses."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Never escape a `DM_TAG_REGION` string outside its `region` block",
            text: "Because `region` frees its entire slab in O(1) at `end`, escaping a `DM_TAG_REGION` string without copying it is a **use-after-free hazard**. Whenever a value computed inside the arena must be returned or stored in an outer struct/collection, always promote it to a heap-owned `String` via `.to_string` before exiting the `region` block."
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
      // 3.3.3 Layer 4: Pool[T], 8-Byte Niche Handle[T]? & PoolCursor[T]
      // -----------------------------------------------------------------------
      {
        id: "generational-pools",
        title: "Layer 4: `Pool[T]`, Generational `Handle[T]?` & `PoolCursor[T]` (`pool.at(h)`)",
        blocks: [
          {
            type: "p",
            text: "Now suppose `indirect` / `Box[T]` is **no longer enough** because **two towers** (`tower_a` and `tower_b`) target **the exact same enemy** (`Orc`), or in a UI scene tree every button points back to its parent panel (`parent: Handle[Node]?`) while the panel holds a list of its children."
          },
          {
            type: "h3",
            text: "The problem: why do the 3 obvious attempts fail?"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Attempt 1 — Storing `target: Entity` (or `Box[Entity]`) inside `Tower`:** in Layer 1 every value has a single owner, so `Tower.new(target: orc)` would **copy** the Orc. When `tower_a` subtracts 15 HP from its private copy, the real Orc is untouched — and a parent and child owning each other creates an impossible cycle.",
              "**Attempt 2 — Storing a borrowed reference/view inside `Tower`:** regular `struct`s cannot store borrowed views (MVS Rule 1 — the rule that eliminates `<'a>` lifetimes).",
              "**Attempt 3 — Putting everything in an `Array[Entity]` and storing `target_idx: Int64 = 1`:** when the **Orc** at slot `1` dies and a **Villager** later spawns in slot `1`, `tower_a` still holds `target_idx = 1` and **shoots the Villager thinking it is still the Orc!**"
            ]
          },
          {
            type: "h3",
            text: "The solution: `Pool[T]` (single owner) + `Handle[T]?` (8-byte ticket with generation & `pool_id`)"
          },
          {
            type: "p",
            text: "**`Pool[Entity]`** is the **single owner** of all entities (cache-contiguous, cycle-free, running element-wise `Drop` on removal and on pool exit). On insertion it returns a **`Handle[Entity]`**: an **8-byte `Copy` ticket** packing `(idx: 32 bits, pool_id: 12 bits, gen: 20 bits)`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Zero ABA bugs:** removing the Orc (`remove!` or `take!`) bumps the slot's `gen`. When the Villager reuses that slot, it gets a brand-new `gen`, immediately invalidating every stale ticket.",
              "**Zero cross-pool confusion:** the embedded 12-bit `pool_id` automatically rejects handles coming from any other `Pool` (`world.get(other_handle) == nil`).",
              "**8-byte `Handle[T]?` (`gen == 0` niche):** expressing \"no target\" or \"no parent\" is simply `target: Handle[Entity]? = nil` — **0 extra bytes**, with no sentinel `Handle.new` or `has_parent: Bool` flags."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_targets_demo.dm — Shared targets, `Handle[Entity]?`, `get`, `take!`, `with_pair!`, and `each_mut`",
            doctest: true,
            code: "module PoolTargetsDemo\n\nstruct Entity\n  name: String\n  hp: Int64\nend\n\nstruct Tower\n  target: Handle[Entity]?  # 8-byte niche (`nil` = no target; `Copy`)\nend\n\ndef main -> Int64\n  world = Pool[Entity].new\n\n  hero = world.insert!(Entity.new(name: \"Hero\".to_string, hp: 100))\n  orc  = world.insert!(Entity.new(name: \"Orc\".to_string,  hp: 30))\n\n  # Two towers target THE SAME real Orc (no copy, no `<'a>` lifetimes)\n  tower_a = Tower.new(target: orc)\n  tower_b = Tower.new(target: orc)\n\n  # Safely mutate 2 disjoint nodes simultaneously via `with_pair!` (rejects same handle)\n  swapped = world.with_pair!(hero, orc) do |mut h, mut o|\n    h.hp += 10\n    o.hp -= 15\n  end\n  assert swapped && world[hero].hp == 110 && world[orc].hp == 15\n\n  # `take!` extracts the owned Orc and bumps the slot generation in one step\n  if fallen = world.take!(orc)\n    assert fallen.name == \"Orc\"\n  end\n\n  # A Villager spawns in the SAME slot, but with a strictly newer `gen`\n  villager = world.insert!(Entity.new(name: \"Villager\".to_string, hp: 50))\n  assert villager.idx == orc.idx && villager.gen != orc.gen\n\n  # `world.get(h) -> Entity?` never traps: tower_a's stale ticket cleanly returns `nil`\n  if t = tower_a.target\n    assert world.get(t) == nil\n  end\n  if t = tower_b.target\n    assert !world.contains?(t)\n  end\n\n  # Traverse all live nodes with `for (h, e) in world` and `each_mut`\n  world.each_mut do |_h, mut e|\n    e.hp += 1\n  end\n  total_hp = 0\n  for (_h, e) in world\n    total_hp += e.hp\n  end\n  assert total_hp == 162\n  puts \"Villager safe (hp=#{world[villager].hp}), total_hp=#{total_hp}\"\n  0\nend",
            caption: "Output: `Villager safe (hp=51), total_hp=162`. `Handle[T]?`, `get`, `take!`, `for (h, e) in pool`, `each_mut`, and `with_pair!` eliminate manual sentinels and accidental traps."
          },
          {
            type: "h3",
            text: "Ergonomic Multi-Hop Navigation: `PoolCursor[T]` (`pool.at(h)`)"
          },
          {
            type: "p",
            text: "**The problem:** walking several hops up a tree or across a graph with raw handles (`tree[tree[tree[leaf].parent].parent].name`) is noisy and forces manual checks at every step in case a link is `nil` or points to a removed node."
          },
          {
            type: "p",
            text: "**The solution:** **`tree.at(leaf)`** returns a **`PoolCursor[Node]?`** (a 16-byte **2nd-class view** `{ pool_ptr, Handle[Node] }`, niche `null = None`). On a cursor, accessing any same-type `Handle[Node]` or `Handle[Node]?` field **automatically dereferences** to `PoolCursor[Node]?`, letting you chain hops cleanly with `?.` — while `dm check` statically blocks using a cursor after mutating the pool (`M0004`) or storing it in a persistent `struct` (`M0005`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "pool_cursor_tree_demo.dm — Chaining `cur.parent?.parent?.name` without repeating `tree[...]`",
            doctest: true,
            code: "module PoolCursorTreeDemo\n\nstruct UiNode\n  name: String\n  parent: Handle[UiNode]?   # 8 B niche (`nil` at the root)\nend\n\ndef main -> Int64\n  tree = Pool[UiNode].new\n  root = tree.insert!(UiNode.new(name: \"Window\".to_string, parent: nil))\n  bar  = tree.insert!(UiNode.new(name: \"Toolbar\".to_string, parent: root))\n  btn  = tree.insert!(UiNode.new(name: \"SaveBtn\".to_string, parent: bar))\n\n  # `tree.at(btn)` returns `PoolCursor[UiNode]?`: chain hops cleanly with `?.`\n  if cur = tree.at(btn)\n    parent_name = cur.parent?.name ?? \"none\"\n    grand_name  = cur.parent?.parent?.name ?? \"none\"\n    assert cur.name == \"SaveBtn\" && cur.handle == btn\n    assert parent_name == \"Toolbar\" && grand_name == \"Window\"\n    puts \"#{cur.name} -> #{parent_name} -> #{grand_name}\"\n  end\n\n  # If the parent is removed, following the link safely returns `nil` (no trap)\n  assert tree.remove!(bar)\n  if cur = tree.at(btn)\n    assert cur.parent == nil\n  end\n  0\nend",
            caption: "Output: `SaveBtn -> Toolbar -> Window`. To hop to an external handle (e.g., from a children array), call `cur.go(child_h) -> PoolCursor[T]?`."
          },
          {
            type: "table",
            caption: "Complete `Pool[T]`, `Handle[T]?`, and `PoolCursor[T]` operations",
            headers: ["Operation", "Complexity", "Semantics"],
            rows: [
              ["`pool = Pool[T].new`", "O(1)", "Creates an empty contiguous generational pool with a unique `pool_id` (runs element-wise `Drop` on scope exit)."],
              ["`h = pool.insert!(val)`", "Amortized O(1)", "Stores `val` (reusing freed slots when available) and returns an 8-byte `Copy` `Handle[T]`."],
              ["`pool.get(h) -> T?`", "O(1)", "**Safe non-trapping lookup:** returns `Some(val)` if `h` belongs to this pool and is alive, or `nil` if stale or from another pool."],
              ["`pool[h]` / `pool[h].field = ...`", "O(1)", "Direct generation- and `pool_id`-checked read or in-place mutation (**traps if `h` is stale**)."],
              ["`pool.remove!(h) -> Bool` / `pool.take!(h) -> T?`", "O(1)", "`remove!` runs `Drop` on the element and bumps generation; `take!` moves the owned `T?` out instead of dropping it."],
              ["`for (h, node) in pool` / `pool.each_mut do |h, mut node|`", "O(N)", "Iterates all live slots skipping free holes (read-only or in-place mutable)."],
              ["`pool.with_pair!(h1, h2) do |mut a, mut b|`", "O(1)", "Borrows two distinct live nodes mutably at once (returns `false` if `h1 == h2` or either is invalid)."],
              ["`pool.at(h) -> PoolCursor[T]?`", "O(1)", "Opens an ephemeral 2nd-class view with auto-deref `cur.parent?.parent?.name`, `cur.handle`, and `cur.go(h2)`."],
              ["`pool.contains?(h)`, `pool.size`, `pool.empty?`, `h.idx`, `h.gen`", "O(1)", "Non-trapping liveness check, active element count, 32-bit slot index, and 20-bit generation tag."]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "Compile-Time Safety · T0025, M0004 & M0005",
            title: "3 common tree and pool bugs rejected by `dm check`",
            subtitle: "Neither infinite-size recursion, nor using a cursor after mutating its `Pool`, nor escaping a `PoolCursor` into a persistent `struct` can ever reach runtime. Click each case:",
            cases: [
              {
                label: "1. Missing indirect",
                errorCode: "T0025",
                intro: "Defining a recursive enum without `indirect` or `Box[T]`: because enums are laid out unboxed and inline, it would have infinite size.",
                codeTitle: "t0025_recursive.dm — Recursive enum without indirection",
                stage: "Type layout",
                statusLabel: "✕ Infinite size",
                bugLines: [3],
                code: "module BadRecursive\n\nenum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)",
                command: "dm check t0025_recursive.dm",
                output: "error[T0025]: recursive type `Expr` has infinite size (Expr -> Expr)\n  --> t0025_recursive.dm:3:1\n   |\n 3 | enum Expr =\n   | ^^^^^^^^^^^ recursive without indirection (`Expr -> Expr`)\n   |\n   = help: add indirection with `indirect` (e.g. `indirect enum ...` or `next: indirect Node?`) or `Box[T]` for owned trees, or use `Pool[T]` + `Handle[T]` for graphs",
                whyTitle: "How to fix it",
                explanation: "If every node has a single owner (AST/tree), change line 3 to `indirect enum Expr =` (or wrap child fields in `Box[Expr]`). If the structure has cycles or shared targets, use `Pool[Expr]` + `Handle[Expr]`."
              },
              {
                label: "2. Cursor after mut",
                errorCode: "M0004",
                intro: "Holding a `PoolCursor` (`cur = tree.at(r)`), mutating the `Pool` (`tree.remove!(r)` or `tree.insert!(...)`), and reading `cur.name` afterwards.",
                codeTitle: "m0004_cursor_mut.dm — Using a `PoolCursor` after mutating its `Pool`",
                stage: "MVS exclusivity",
                statusLabel: "✕ Invalidated cursor",
                bugLines: [12, 13],
                code: "module CursorMut\n\nstruct Node\n  name: String\n  parent: Handle[Node]?\nend\n\ndef main\n  tree = Pool[Node].new\n  r = tree.insert!(Node.new(name: \"Root\".to_string, parent: nil))\n  if cur = tree.at(r)\n    tree.remove!(r)\n    puts cur.name\n  end\nend",
                command: "dm check m0004_cursor_mut.dm",
                output: "error[M0004]: cannot use `PoolCursor` `cur` after mutating backing `Pool` `tree` (MVS exclusive mutability)\n  --> m0004_cursor_mut.dm:13:10\n   |\n13 |     puts cur.name\n   |          ^^^ `cur` used here after `tree` was mutated\n...\n12 |     tree.remove!(r)\n   |     --------------- `tree` was mutated here\n   |\n   = help: re-acquire a fresh cursor via `tree.at(h)` after mutating `tree`, or extract `cur.handle` beforehand",
                whyTitle: "How to fix it",
                explanation: "Mutating `tree` can reallocate its backing array or destroy the node. Finish reading or save `h = cur.handle` **before** mutating `tree`, then re-acquire a fresh cursor via `tree.at(h)` afterwards."
              },
              {
                label: "3. Escaping cursor",
                errorCode: "M0005",
                intro: "Attempting to store a `PoolCursor[Node]` inside a regular persistent `struct` (`BadCache`) instead of storing a `Handle[Node]`.",
                codeTitle: "m0005_cursor_struct.dm — PoolCursor in struct",
                stage: "2nd-class view",
                statusLabel: "✕ View escape",
                bugLines: [8],
                code: "module CursorStruct\n\nstruct Node\n  name: String\nend\n\nstruct BadCache\n  saved: PoolCursor[Node]\nend",
                command: "dm check m0005_cursor_struct.dm",
                output: "error[M0005]: persistent struct `BadCache` cannot store second-class view field `saved` (MVS rule: structs own their fields, zero <'a>); use owned `String`, `Range[Size]`, `Handle[T]`, or mark `BadCache` as `view struct`\n  --> m0005_cursor_struct.dm:8:3\n   |\n 8 |   saved: PoolCursor[Node]\n   |   ^^^^^^^^^^^^^^^^^^^^^^^ second-class view field `saved` in persistent struct\n   |\n   = help: store an owned type (`String`, `Array[UInt8]`, `Handle[T]`) or declare `view struct BadCache`",
                whyTitle: "How to fix it",
                explanation: "`PoolCursor[T]` holds a borrowed pointer into the `Pool` (a 2nd-class view). To persist a node reference inside a `struct`, store **`Handle[Node]`** (or `Handle[Node]?`, 8-byte `Copy`) and open a cursor via `pool.at(cache.saved)` when traversing."
              }
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Pool growth, idempotent removal & cross-pool safety",
            text: "If `Pool[T]` grows during `insert!`, all existing `Handle[T]` values stay 100% valid across reallocations because handles store `(idx, pool_id, gen)` indices, never raw pointers. Calling `remove!(h)` or `take!(h)` twice is safe and idempotent (`false` / `nil`). And thanks to the embedded 12-bit `pool_id`, passing a handle from `pool_a` into `pool_b.get(h)` or `pool_b.contains?(h)` cleanly returns `nil` / `false` instead of reading the wrong node."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 3.3.4 Immutable Acyclic Sharing with Shared[T] (O(1) ARC)
      // -----------------------------------------------------------------------
      {
        id: "shared-acyclic-rc",
        title: "Immutable Acyclic Sharing with `Shared[T]`",
        blocks: [
          {
            type: "p",
            text: "**The problem:** imagine loading a large configuration snapshot, routing table, or read-only lookup model that **multiple structs or parallel `task_scope` workers** need to read at the same time. In Layer 1, cloning a `struct` with arrays costs **O(N)**; wrapping it in `Locked[T]` (a mutex) adds needless lock contention when nobody mutates it."
          },
          {
            type: "p",
            text: "**The solution (`Shared[T]`):** wrap the value once via `Shared.new(val)` in an **atomic reference-counted (ARC)** heap block. Calling `cfg.clone` only bumps an atomic counter in **O(1) with zero payload copy**, reading fields (`cfg.host`, `cfg.port`) and read-only methods (`cfg.endpoint`) works via **direct zero-copy auto-deref**, and `Drop` runs **exactly once** when the last handle goes out of scope."
          },
          {
            type: "concept",
            why: "Lets you share large immutable data across multiple owners or `task_scope` threads in O(1) without deep-cloning the payload or paying `Mutex` lock contention.",
            when: "Use it for configuration snapshots, routing tables, read-only dictionaries, or immutable telemetry events read from many places or parallel tasks.",
            how: "`Shared[T]` is **strictly immutable**: `dm check` rejects with `M0002` any attempt to mutate a field or call a mutating method through `Shared[T]`. Without interior mutability, **reference cycles are mathematically impossible** — zero memory leaks and zero GC."
          },
          {
            type: "code",
            lang: "dm",
            title: "shared_arc_demo.dm — Sharing immutable config in O(1) across `task_scope` threads",
            doctest: true,
            code: "module SharedArcDemo\n\nstruct ServerConfig\n  host: String\n  port: Int64\n  max_conns: Int64\nend\n\nimpl ServerConfig\n  pub def endpoint -> String = \"#{@host}:#{@port}\"\nend\n\ndef read_budget(cfg: Shared[ServerConfig]) -> Int64\n  # Read-only auto-deref: accesses fields directly without cloning `ServerConfig`\n  cfg.port + cfg.max_conns\nend\n\ndef main -> Int64\n  cfg = Shared.new(ServerConfig.new(\n    host: \"api.demantoid.dev\".to_string,\n    port: 8443,\n    max_conns: 512\n  ))\n  assert cfg.strong_count == 1\n\n  # `.clone` only bumps the atomic refcount in O(1) (points to the same allocation)\n  cfg2 = cfg.clone\n  assert cfg.ptr_eq?(cfg2) && cfg.strong_count == 2\n  assert cfg.endpoint == \"api.demantoid.dev:8443\"\n\n  # Zero-copy, race-free sharing across parallel `task_scope` workers\n  total = task_scope do |scope|\n    w1 = scope.spawn { read_budget(cfg) }\n    w2 = scope.spawn { cfg.port + cfg.host.size }\n    w3 = scope.spawn { read_budget(cfg2) }\n    w1.join + w2.join + w3.join\n  end\n\n  assert cfg.strong_count == 2\n  puts \"endpoint=#{cfg.endpoint}, parallel_total=#{total}\"\n  0\nend",
            caption: "Output: `endpoint=api.demantoid.dev:8443, parallel_total=26370`. On exit from `main`, `cfg2` and `cfg` decrement the atomic refcount and free `ServerConfig` exactly once. See the full custom-`Drop` example in `examples/09_shared_acyclic_arc.dm`."
          },
          {
            type: "table",
            caption: "`Shared[T]` operations",
            headers: ["Operation", "Complexity", "Semantics"],
            rows: [
              ["`s = Shared.new(val)`", "O(1)", "Moves `val` into an ARC heap allocation (`strong_count = 1`); forbidden in `no_alloc` (`N0001`) and rejects 2nd-class views (`M0005`)."],
              ["`s.field` / `s.read_method`", "O(1)", "**Read-only auto-deref** directly into the inner value (never clones the enclosing struct; rejects writes and mutators with `M0002`)."],
              ["`s2 = s.clone`", "O(1)", "Atomically increments the refcount and returns another handle to the **same** heap allocation."],
              ["`s.get -> T`", "O(1) / O(N)", "Extracts an independent owned clone of `T` when you need a local mutable copy."],
              ["`s.strong_count -> Int64` / `s.ptr_eq?(s2) -> Bool`", "O(1)", "Queries how many live handles share the block and whether two handles point to the exact same allocation."]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "Shared[T] Guarantees · M0002, M0005 & N0001",
            title: "3 `Shared[T]` bugs rejected at compile time",
            subtitle: "`Shared[T]` makes cycles impossible by banning interior mutation (`M0002`), prevents dangling views (`M0005`), and honors `no_alloc` (`N0001`). Click each case:",
            cases: [
              {
                label: "1. Mutate Shared",
                errorCode: "M0002",
                intro: "Trying to write a field through `Shared[Config]` (`cfg.port = 9000`): allowing that would open the door to data races and reference cycles.",
                codeTitle: "m0002_shared_mut.dm — Mutating a Shared[T] field",
                stage: "Immutable ARC",
                statusLabel: "✕ Read-only",
                bugLines: [9],
                code: "module SharedMut\n\nstruct Config\n  port: Int64\nend\n\ndef main\n  cfg = Shared.new(Config.new(port: 8443))\n  cfg.port = 9000\nend",
                command: "dm check m0002_shared_mut.dm",
                output: "error[M0002]: cannot mutate through immutable `Shared` binding `cfg` (acyclic ARC is strictly read-only to prevent reference cycles)\n  --> m0002_shared_mut.dm:9:3\n   |\n 9 |   cfg.port = 9000\n   |   ^^^^^^^^ `cfg` is an immutable `Shared[T]`\n   |\n   = help: extract an owned copy via `.get`, or use `Locked[T]` (`std.sync.mutex`) for shared mutable state",
                whyTitle: "How to fix it",
                explanation: "If you want a modified local copy, extract it via `local = cfg.get` (or `cfg.get with { port: 9000 }`). If multiple threads need to **mutate** shared state, use `Locked[T]` (`std.sync.mutex`, [Ch. 4.1](#guide/concurrency-task-scope))."
              },
              {
                label: "2. View in Shared",
                errorCode: "M0005",
                intro: "Trying to wrap a 2nd-class view (`StrView`) inside `Shared.new(v)` to move it onto the heap.",
                codeTitle: "m0005_shared_view.dm — StrView inside Shared",
                stage: "2nd-class view",
                statusLabel: "✕ View escape",
                bugLines: [4],
                code: "module SharedView\n\ndef wrap(v: StrView) -> Int64\n  s = Shared.new(v)\n  s.strong_count\nend",
                command: "dm check m0005_shared_view.dm",
                output: "error[M0005]: `Shared.new` cannot store borrowed view type `StrView` on the heap\n  --> m0005_shared_view.dm:4:7\n   |\n 4 |   s = Shared.new(v)\n   |       ^^^^^^^^^^^^^ view type cannot escape into `Shared[T]`\n   |\n   = help: convert views to owned values (e.g., `.to_string`) before wrapping in `Shared.new`",
                whyTitle: "How to fix it",
                explanation: "Convert the view to an owned value first (`Shared.new(v.to_string)`) so the ARC allocation owns its bytes independently of any stack frame."
              },
              {
                label: "3. In no_alloc",
                errorCode: "N0001",
                intro: "Calling `Shared.new(42)` inside a `no_alloc` module where every dynamic heap allocation is forbidden.",
                codeTitle: "n0001_shared_no_alloc.dm — Shared in no_alloc",
                stage: "no_alloc check",
                statusLabel: "✕ Heap forbidden",
                bugLines: [5],
                code: "module SharedNoAlloc\n  no_alloc\n\ndef make_shared -> Int64\n  s = Shared.new(42)\n  s.get\nend",
                command: "dm check n0001_shared_no_alloc.dm",
                output: "error[N0001]: `Shared.new` allocates on the heap, which is forbidden in a `no_alloc` module\n  --> n0001_shared_no_alloc.dm:5:7\n   |\n 5 |   s = Shared.new(42)\n   |       ^^^^^^^^^^ heap allocation forbidden in `no_alloc`\n   |\n   = help: use stack/fixed-capacity types (`FixedArray[T, N]`, `StrView`, `Bytes`, `std.core.*`) or remove `no_alloc`",
                whyTitle: "How to fix it",
                explanation: "Inside `no_alloc` modules, stick to stack values, `const`/`static` tables, or fixed-capacity buffers (`FixedArray[T, N]`)."
              }
            ]
          },
          {
            type: "table",
            caption: "Architectural decision matrix: choosing the right memory strategy",
            headers: ["Pattern / Requirement", "Use This Primitive", "Why"],
            rows: [
              ["Default structs, files, sockets, local collections", "**Layer 1 (Normal MVS):** `T`, `mut T`, `take T`, `impl Drop`", "Zero overhead, LLVM `noalias`, deterministic LIFO RAII."],
              ["Owned recursive trees, ASTs, singly-linked lists (single owner)", "**Layer 1 (`indirect` / `Box[T]`):** `indirect enum`, `indirect Node?`, `Box[T]`", "Zero Pool boilerplate, 8 B `Box[T]?` niche, recursive `Drop`, and `dm verify` compatible."],
              ["Zero-copy parsing, slicing, ephemeral pool traversal", "**Layer 2 (Views):** `StrView`, `Bytes`, `view struct`, `PoolCursor[T]`", "0 heap allocs, 0 copies, 0 `<'a>` lifetimes."],
              ["Many short-lived strings in a request/frame/pass", "**Layer 3 (`region`):** `region do |arena|`", "O(1) bump alloc + O(1) bulk free, zero fragmentation."],
              ["Graphs, shared targets, parent pointers, ECS entities", "**Layer 4 (`Pool[T]`):** `Pool[T]` + `Handle[T]?` + `pool.at(h)`", "Cache-contiguous, zero cycles, 8 B `Handle[T]?`, `gen` + `pool_id` checks, and element-wise `Drop`."],
              ["Immutable snapshots shared across multiple owners or threads", "**Layer 4 (`Shared[T]`):** `Shared.new(val)` + `.clone` + auto-deref", "O(1) atomic ARC, zero-copy lock-free reads, cycles impossible (`M0002`), single `Drop`."],
              ["Dynamic JSON/TOML/YAML trees without per-node heap churn", "**Arena (`std.data.value`):** `ValueArena`", "Flat O(1)-indexed arena for heterogeneous document trees; freed in one drop."],
              ["Shared mutable state across `task_scope` threads", "**Layer 5 (`std.sync`):** `s.spawn(take x)`, `Locked[T].lock!`, `Channel[T]`, `Atomic*`", "Data-race-free multi-core concurrency (`M0010`) with explicit synchronization."],
              ["Hard real-time, IRQs, kernels, Wasm32", "**Bare-Metal (`no_alloc`):** `no_alloc` + `FixedArray`", "Compile-time proof of 0 heap allocations."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "You need to represent a recursive arithmetic AST (`Lit`, `Add`, `Mul`) where every parent uniquely owns its subtrees (no cycles, no parent pointers). What is the cleanest solution?",
        options: [
          "Create a `Pool[Expr]` and thread the pool through every recursive function",
          "Declare `indirect enum Expr = | Lit(Int64) | Add(Expr, Expr) | Mul(Expr, Expr)` (or `Box[Expr]`) in Layer 1",
          "Write a plain `enum Expr` without `indirect`",
          "Store `PoolCursor[Expr]` inside the enum"
        ],
        answerIndex: 1,
        explanation:
          "`indirect enum` / `Box[T]` solves single-owner recursive trees in Layer 1 with zero Pool boilerplate, deterministic recursive `Drop`, and direct `dm verify` support."
      },
      {
        question: "Why does `dm check` reject with `M0004` using a `PoolCursor` (`cur = tree.at(h)`) after calling `tree.remove!(h)` or `tree.insert!(...)`?",
        options: [
          "Because `PoolCursor[T]` cannot read `String` fields",
          "Because `PoolCursor[T]` is a 2nd-class view into the `Pool` and mutating the pool can reallocate its storage or invalidate the node",
          "Because `Pool[T]` is immutable after creation",
          "Because `PoolCursor[T]` only works in `no_alloc` modules"
        ],
        answerIndex: 1,
        explanation:
          "Just like Layer 2 views, `PoolCursor[T]` enforces MVS exclusivity: finish reading it (or save `cur.handle`) before mutating the `Pool`, then open a fresh cursor with `tree.at(h)`."
      },
      {
        question: "How does `Pool[T]` + `Handle[T]?` prevent both the ABA bug and accidentally mixing handles between two different pools?",
        options: [
          "It never reuses freed slots",
          "Each `Handle[T]` packs `(idx, pool_id, gen)` into 8 bytes: `remove!`/`take!` bumps `gen` on free and `pool_id` identifies the owning pool (with `gen == 0` encoding `None` in `Handle[T]?`)",
          "It pauses all threads to scan the stack for old handles",
          "It wraps every node in `Shared[T]`"
        ],
        answerIndex: 1,
        explanation:
          "The 8-byte `(idx: 32b, pool_id: 12b, gen: 20b)` ticket rejects in O(1) both stale handles after slot reuse and handles minted by another `Pool`, while `Handle[T]?` uses `gen == 0` as a zero-overhead niche."
      },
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
                "`Box[T]` / `indirect`, `Pool[T]`, `Map[K, V]`, `Set[T]`, `Deque[T]`, `BinaryHeap[T]`, `LruCache[K, V]`, `Shared[T]`"
              ],
              [
                "All **9 `no_alloc` stdlib modules**: `std.core.bits`, `std.core.checksum`, `std.core.cpu`, `std.core.endian`, `std.core.mem`, `std.core.mmio`, `std.core.simd`, `std.math.decimal`, `std.sync.thread`",
                "`region do |arena|`, `Env.get`, `Math.fmt_f64`, or calling any function inferred to allocate on the heap"
              ]
            ]
          },
          {
            type: "contract_guard",
            eyebrow: "`no_alloc` Boundary · Compile-Time Rejection in `dm check`",
            title: "2 heap allocations blocked by `N0001`",
            subtitle: "Inside a `no_alloc` module, any dynamic container or interpolation is stopped at compile time with `N0001` and the exact zero-heap replacement. Explore both cases:",
            cases: [
              {
                label: "1. Dynamic array",
                errorCode: "N0001",
                intro: "Using a dynamic array literal `[1, 2, 3]` inside a `no_alloc` module triggers a forbidden heap allocation.",
                codeTitle: "n0001_no_alloc_vec.dm — Dynamic `Array` literal in `no_alloc`",
                stage: "no_alloc check",
                statusLabel: "✕ Heap forbidden",
                bugLines: [5],
                code: "module BareDriver\n  no_alloc\n\ndef make_samples -> Int64\n  xs = [1, 2, 3]\n  xs.size.to_i64\nend",
                command: "dm check n0001_no_alloc_vec.dm",
                output: "error[N0001]: dynamic array literal `[...]` allocates on the heap, which is forbidden in a `no_alloc` module; use `FixedArray`\n  --> n0001_no_alloc_vec.dm:5:8\n   |\n 5 |   xs = [1, 2, 3]\n   |        ^^^^^^^^^ heap allocation forbidden in `no_alloc`\n   |\n   = help: use `FixedArray[T, N]` (stack-allocated) instead of a dynamic `[...]` literal",
                whyTitle: "How to fix it",
                explanation: "Replace the dynamic array with a stack-allocated `FixedArray[Int64, 3]` (or `FixedArray.filled(0)`), sized conservatively for embedded stack budgets (e.g., 8 KiB) — or keep large buffers static/global."
              },
              {
                label: "2. Interpolation #{...}",
                errorCode: "N0001",
                intro: "Writing a short interpolation like `\"count=#{n}\"` inside a `no_alloc` module — even when the result would fit inside 23-byte SSO.",
                codeTitle: "n0001_no_alloc_interp.dm — String interpolation in `no_alloc`",
                stage: "no_alloc check",
                statusLabel: "✕ Interpolation forbidden",
                bugLines: [5],
                code: "module BareDriver\n  no_alloc\n\ndef format_count(n: Int64) -> Int64\n  msg = \"count=#{n}\"\n  msg.byte_len\nend",
                command: "dm check n0001_no_alloc_interp.dm",
                output: "error[N0001]: string interpolation allocates dynamic memory, which is forbidden in a `no_alloc` module\n  --> n0001_no_alloc_interp.dm:5:9\n   |\n 5 |   msg = \"count=#{n}\"\n   |         ^^^^^^^^^^^^ `#{...}` allocates a heap `String`\n   |\n   = help: use static `StrView` literals or write directly into a fixed `Bytes` buffer",
                whyTitle: "How to fix it",
                explanation: "`no_alloc` conservatively forbids all string interpolation statically because runtime length cannot be guaranteed `<= 23` bytes SSO in general. Use static `StrView` literals or format bytes directly into a `FixedArray[UInt8, N]`."
              }
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Boundary between `no_alloc` modules and normal modules (and tests)",
            text: "Normal modules (such as `dm test` harnesses) CAN freely import and call functions from `no_alloc` modules. Conversely, a function inside a `no_alloc` module cannot call heap-allocating functions (`N0001`). Also, on microcontrollers with tight stacks (e.g., 8 KiB), size every `FixedArray` conservatively for target stack limits or place large buffers in static/global storage."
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
            text: "Combining `no_alloc` with `FixedArray` and `verified total def` (as in `examples/04_baremetal_uart_ringbuf.dm` and `examples/05_zero_copy_packet_parser.dm`) gives you a double compile-time guarantee: **zero heap allocations** AND **mathematically proven bounds safety**. Note that inside the 0-argument `pub def new` factory, `FixedRing64.new(data:, head:, len:)` calls the struct's built-in named-field constructor. Because the native pure-Rust verifier proves `tail < 64` and `@head < 64`, LLVM eliminates bounds checks completely:"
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
            title: "Allocator Isolation, OOM, `--os none` & `[DME FFI TRAP]`",
            text: "DME memory is completely disjoint from `libc` `malloc`/`free` and third-party C heaps (`sqlite3_free`, `OPENSSL_free`). On out-of-memory (OOM), DME aborts cleanly rather than returning null/UB pointers; `DM_ALLOC_PROFILE` overrides the runtime profile without recompiling; and bare-metal `--os none` `no_alloc` objects omit DME entirely. Enabling `DM_ALLOC_DEBUG=1` (or running `dm test --ffi-debug`) activates freed-slot quarantine poisoning and O(1) `dme_owns_ptr` validation—immediately aborting with `[DME FFI TRAP]` if foreign C memory is passed to DME or vice versa. See [Ch. 4.3 — C FFI & Audit](#guide/c-ffi-and-audit) for RAII FFI wrappers (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`)."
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
