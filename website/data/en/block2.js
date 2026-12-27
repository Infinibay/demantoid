// Demantoid Documentation — Block 2: Data, Errors & Abstraction (Chapters 2.1 - 2.6)
// Loaded before website/data/en/guide.js

window.DEMANTOID_BLOCK2_EN = [
  // ===========================================================================
  // CHAPTER 2.1: STRUCTS, METHODS, `with` UPDATES & INVARIANTS
  // ===========================================================================
  {
    slug: "structs-and-invariants",
    part: "bloque-2",
    number: "2.1",
    title: "Structs, Methods, `with` Updates & Invariants",
    shortTitle: "Structs & Invariants",
    level: "Intermediate",
    readMinutes: 14,
    cardSummary:
      "Value-owned structs, @field methods, functional `with` updates, destructuring, and runtime + formally verified `invariant` clauses.",
    summary:
      "How Demantoid models composite data with owned value structs instead of class hierarchies: `struct` and `impl` blocks, `@field` access, constructors, immutable `with` updates, field destructuring, and `invariant` clauses enforced both at runtime and statically by `dm verify`.",
    badges: ["struct", "@field", "with", "invariant"],
    sections: [
      {
        id: "value-structs-vs-classes",
        title: "Why Value Structs Beat Class Inheritance",
        blocks: [
          {
            type: "concept",
            why: "Class hierarchies tangle memory layout with behavior, encourage deep fragile base classes, and quietly introduce heap allocations, vtable indirection, and aliased mutable state.",
            when: "Whenever you model domain entities, protocol headers, configuration records, or stateful services.",
            how: "Declare a plain owned `struct` for data, attach methods in `impl`, compose shared behavior via `trait` + `via`/`delegate`, and state data constraints directly with `invariant`."
          },
          {
            type: "p",
            text: "In Demantoid, every normal `struct` is an **owned value type** governed by Mutable Value Semantics (MVS). A struct owns all of its fields directly in a flat, predictable memory layout — there is no hidden object header, no implicit reference-type aliasing, and no inheritance tree. When you pass a struct to a function, the signature explicitly declares whether the callee gets a read-only borrow (`cfg: Config`), an exclusive mutable borrow (`mut cfg: Config`), or ownership (`take cfg: Config`)."
          },
          {
            type: "table",
            caption: "Owned value `struct` vs traditional OOP class",
            headers: ["Dimension", "Demantoid `struct`", "Traditional OOP `class`"],
            rows: [
              ["**Memory layout**", "Contiguous inline fields (stack or embedded in parent container); zero hidden vtable pointer.", "Typically heap-allocated with object header and vtable pointer."],
              ["**Aliasing & mutation**", "Exclusive `mut` borrows; zero hidden shared mutable state across references.", "Arbitrary reference aliasing; mutating through one handle silently mutates others."],
              ["**Reuse mechanism**", "Flat composition (`via @field`, `delegate`) and zero-cost `trait` impls ([Ch. 2.5](#guide/generics-traits-extend)).", "Implementation inheritance with virtual overrides and fragile base-class coupling."],
              ["**Data integrity**", "First-class `invariant` clauses checked in dev and proven statically with `dm verify`.", "Ad-hoc runtime assertions scattered across constructors and setters."]
            ]
          }
        ]
      },
      {
        id: "fields-impl-constructors",
        title: "`struct`, `impl`, `@field`, Constructors & Naming Discipline",
        blocks: [
          {
            type: "p",
            text: "A `struct` declares its typed fields; behavior lives in one or more `impl TypeName ... end` blocks. Inside `impl`, `@field` accesses fields on the implicit receiver `self` without repetitive `self.` prefixes. Every struct gets a built-in named-field constructor `TypeName.new(field: val, ...)` (supporting TypeScript-style field punning `TypeName.new(id:, host:)` when local variable names match field names)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Predicates end in `?`:** read-only boolean queries such as `empty?`, `tls_enabled?`, or `valid?` take an immutable borrow of `self`.",
              "**In-place mutators end in `!`:** the `?` and `!` suffixes are **naming conventions** checked by style/linter so mutations stand out visually; actual mutability is enforced statically by MVS (writing `@field` requires a `mut` receiver at the call site regardless of method name).",
              "**Factory constructors:** define associated methods like `def open(...) -> Account` inside `impl` to enforce validation, compute defaults, or promote `StrView` parameters into owned `String` fields via `.to_string`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Struct layout, `impl` methods, `@field`, and named punning",
            code: "pub struct ServerConfig\n  host: String\n  port: UInt16\n  tls: Bool\n  max_conns: Int64\nend\n\nimpl ServerConfig\n  pub def local(port: UInt16 = 8080_u16) -> ServerConfig\n    host = \"127.0.0.1\".to_string\n    ServerConfig.new(host:, port:, tls: false, max_conns: 128)\n  end\n\n  pub def secure? -> Bool = @tls && @port == 443_u16\n\n  pub def scale_pool!(limit: Int64)\n    @max_conns = limit\n  end\nend"
          }
        ]
      },
      {
        id: "with-and-destructuring",
        title: "Functional Updates (`with`) & Field Destructuring",
        blocks: [
          {
            type: "p",
            text: "When you want to derive a modified copy of a configuration or state snapshot without mutating the original, use the functional update expression `cfg with { field: new_val }`. The compiler constructs a new struct value by copying/cloning non-updated fields and applying your overrides — including shorthand punning (`cfg with { port:, tls: true }`). Pair it with TypeScript-style field destructuring (`{ host, port } = cfg` or `{ host: h, port: p } = cfg`) to unpack only the fields you need."
          },
          {
            type: "callout",
            kind: "info",
            title: "What happens to untouched fields in `with`?",
            text: "`String` fields are cloned in **O(1)** (ARC COW or 23B SSO copy). Untouched `Array[T]` fields perform an **O(N) deep clone** unless you rebuild the struct manually moving them with `take`. And if the struct holds a **move-only `impl Drop` resource** (such as `File` or `Pool[T]`), `with` cannot implicitly clone it — construct the new value explicitly using `take` instead."
          },
          {
            type: "tabs",
            title: "In-place `mut` update vs functional `with` update + destructuring",
            tabs: [
              {
                label: "Functional `with` (immutable)",
                lang: "dm",
                intro: "Leaves the original `base` untouched and returns a fresh value; works cleanly inside `verified` functions too.",
                code: "base = ServerConfig.local(8080_u16)\nport = 443_u16\n\n# Functional update with punning (`port:`) + explicit override (`tls: true`)\nprod = base with { port:, tls: true }\n\n# Destructure with shorthand and alias renaming\n{ host, port: p, tls } = prod\nputs \"#{host}:#{p} tls=#{tls} (base still #{base.port})\""
              },
              {
                label: "In-place `!` mutation",
                lang: "dm",
                intro: "Local variables are mutable by default (mutating in place with zero allocations); function parameters require explicit `mut` for exclusivity.",
                code: "cfg = ServerConfig.local(8080_u16)\ncfg.scale_pool!(512)\n\n# Local variables are mutable by default; function params require `mut`\nputs \"scaled max_conns=#{cfg.max_conns}\""
              }
            ]
          }
        ]
      },
      {
        id: "struct-invariants",
        title: "Structural `invariant` Clauses (Runtime + Static Proof)",
        blocks: [
          {
            type: "p",
            text: "A `struct` can declare one or more **`invariant`** clauses directly inside its body. This turns domain rules like `@balance <= @credit_limit` or `@head < @capacity` into executable specifications:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**In `dm verify` / `dm build --verified`:** the native pure-Rust formal verifier automatically **assumes** every direct and nested struct `invariant` on entry to a `verified` method and **proves** that every invariant still holds across constructors (`Type.new`), `with` updates, and `mut` method exits.",
              "**If an invariant is violated in unverified code (`Type.new`, `with`, or method exit):** runtime guards remain active by default and fail fast with exit code `101` (unless runtime contracts are explicitly disabled via `--no-runtime-contracts`).",
              "**Temporarily breaking an invariant mid-method:** a method is allowed to break an invariant between intermediate lines (e.g., updating `@balance` and `@credit_limit` across two lines), as long as the invariant holds again before returning.",
              "**Direct external field writes (`acc.balance = ...`):** mutating fields directly from outside bypasses method checks; to enforce domain invariants across module boundaries, encapsulate state and expose validated constructors and mutators inside `impl`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            verify: true,
            title: "account_invariants.dm — Struct `invariant`, `verified` methods, `with`, and destructuring",
            code: "module AccountInvariants\n\npub struct LedgerAccount\n  id: UInt64\n  owner: String\n  balance: UInt64\n  credit_limit: UInt64\n\n  invariant @balance <= @credit_limit\nend\n\nimpl LedgerAccount\n  pub def open(id: UInt64, owner: StrView, credit_limit: UInt64) -> LedgerAccount\n    LedgerAccount.new(id:, owner: owner.to_string, balance: 0_u64, credit_limit:)\n  end\n\n  pub def empty? -> Bool = @balance == 0_u64\n\n  pub verified total def deposit!(amount: UInt64) -> Bool\n    requires amount <= @credit_limit - @balance\n    ensures  @balance == old(@balance) + amount\n\n    @balance += amount\n    true\n  end\n\n  pub verified total def withdraw!(amount: UInt64) -> Bool\n    requires amount <= @balance\n    ensures  @balance == old(@balance) - amount\n\n    @balance -= amount\n    true\n  end\nend\n\ndef main -> Int64\n  acc = LedgerAccount.open(1_u64, \"Ada\", 10_000_u64)\n  acc.deposit!(3_500_u64)\n  acc.withdraw!(500_u64)\n\n  # Functional update (`with`) clones non-updated owned fields safely\n  upgraded = acc with { credit_limit: 50_000_u64 }\n\n  # Destructuring with shorthand and field renaming\n  { owner, balance: bal, credit_limit: cap } = upgraded\n  puts \"#{owner}: #{bal}/#{cap} (empty=#{upgraded.empty?})\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Persistent `struct`s own all their fields — no `StrView` or `Bytes` inside",
            text: "Because Demantoid eliminates `<'a>` lifetime annotations, a normal `struct` cannot store second-class views like `StrView` or `Bytes`. Store an owned `String` (24B with 23B inline SSO) in persistent structs, or declare a stack-only `view struct` for zero-copy parsers (see [Ch. 3.2](#guide/second-class-views) and [Ch. 5.1](#guide/formal-verification-1))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What happens to non-updated owned fields (such as a `String` field) when you evaluate `prod = base with { port: 443_u16 }`?",
        options: [
          "They are moved out of `base`, invalidating `base`",
          "They are safely cloned into `prod` (O(1) ARC clone for heap `String`s, bitwise copy for SSO), leaving `base` intact",
          "They are aliased via a shared mutable pointer",
          "`with` only works on `Copy` structs with no owned fields"
        ],
        answerIndex: 1,
        explanation:
          "Functional `with` updates preserve MVS value semantics: non-updated owned fields are safely cloned so both `base` and `prod` remain independent, valid values."
      },
      {
        question: "How does `dm verify` treat a `struct`'s `invariant @balance <= @credit_limit` clause?",
        options: [
          "As a documentation comment ignored by the compiler",
          "It assumes the invariant holds on entry to `verified` methods and statically proves it still holds on exit",
          "It only checks it during `dm test` and ignores it in `dm verify`",
          "It silently clamps `@balance` whenever it exceeds `@credit_limit`"
        ],
        answerIndex: 1,
        explanation:
          "Struct `invariant` clauses are assumed as preconditions on entry to `verified` methods and generated as proof obligations on exit, guaranteeing the invariant can never be broken."
      },
      {
        question: "Why does `dm check` reject `struct User { name: StrView }`?",
        options: [
          "`StrView` is deprecated",
          "Persistent `struct`s must own their fields under MVS so no `<'a>` lifetime annotations are needed; views belong in parameters or `view struct`s",
          "`StrView` can only hold ASCII characters",
          "`struct` fields must all be `Copy`"
        ],
        answerIndex: 1,
        explanation:
          "Keeping second-class views (`StrView`, `Bytes`, `view struct`) out of persistent structs prevents dangling references by construction without lifetime parameters."
      },
      {
        question: "What does `{ owner, balance: bal } = upgraded` do?",
        options: [
          "Creates a new `Map` with two keys",
          "Destructures `upgraded.owner` into `owner` and `upgraded.balance` into a renamed binding `bal`",
          "Mutates `upgraded.balance` to equal `bal`",
          "Checks structural equality between `owner` and `bal`"
        ],
        answerIndex: 1,
        explanation:
          "Struct destructuring supports both shorthand field bindings (`owner`) and renamed bindings (`balance: bal`), just like TypeScript."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2.2: PAYLOAD ENUMS (ADTs) & MAKING ILLEGAL STATES UNREPRESENTABLE
  // ===========================================================================
  {
    slug: "enums-and-adts",
    part: "bloque-2",
    number: "2.2",
    title: "Payload Enums (ADTs) & Making Illegal States Unrepresentable",
    shortTitle: "Enums & ADTs",
    level: "Intermediate",
    readMinutes: 13,
    cardSummary:
      "Unit and payload enums, compact aligned tagged unions, Option niche optimization, overlapping Result layouts, and exhaustive state machines.",
    summary:
      "How Algebraic Data Types (ADTs) in Demantoid combine compact, unboxed memory layouts with exhaustive compile-time `match` checking to eliminate invalid state combinations by construction.",
    badges: ["enum", "ADTs", "Niche Layout", "Exhaustive match"],
    sections: [
      {
        id: "unit-and-payload-enums",
        title: "Unit Enums & Payload Enums (Sum Types)",
        blocks: [
          {
            type: "concept",
            why: "Boolean flags and nullable fields (`is_shipped: Bool`, `tracking: String?`, `cancel_reason: String?`) multiply into 2^N combinations — most of them nonsensical (like a simultaneously shipped and cancelled order).",
            when: "Whenever a value is strictly one of several mutually exclusive cases, each carrying its own case-specific data.",
            how: "Declare a unit `enum` for pure discriminants or a payload `enum` (tagged union) where each variant carries only the fields valid in that state, then handle every case with exhaustive `match`."
          },
          {
            type: "p",
            text: "Demantoid supports both **unit enums** (compact integer discriminants) and **payload enums** (Algebraic Data Types / sum types) where each variant carries zero, one, or multiple typed fields. Variant construction and pattern matching always use the explicit `EnumName::Variant` path so names never collide across modules."
          },
          {
            type: "code",
            lang: "dm",
            title: "Unit enums and payload enums with typed variant data",
            code: "# Unit enum: compact discriminant only\npub enum HttpMethod = Get | Post | Put | Delete\n\n# Payload enum (ADT): each variant carries its exact data\npub enum Shape =\n  Circle(Float64) |\n  Rect(Float64, Float64) |\n  Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.141592653589793 * r * r\n  when Shape::Rect(w, h) then w * h\n  when Shape::Empty      then 0.0\n  end\nend"
          }
        ]
      },
      {
        id: "memory-layout-niche",
        title: "Compact Aligned Layout, `Option` Niche Optimization & Overlapping `Result`",
        blocks: [
          {
            type: "p",
            text: "Unlike heap-boxed class hierarchies in Java/Go or pointer-indirected tagged objects in scripting languages, Demantoid lays out enums, `Option[T]`, and `Result[T, E]` **unboxed and inline** with LLVM-friendly alignment:"
          },
          {
            type: "table",
            caption: "Low-level memory layout of Demantoid sum types",
            headers: ["Type", "Memory representation", "Why it matters"],
            rows: [
              ["**Unit `enum`**", "Single compact integer tag (`i8` / `i32`)", "Zero payload overhead; fits in a single CPU register and lowers to jump tables."],
              ["**Payload `enum`**", "Discriminant tag + max-variant aligned union payload", "Size is `tag + padding + max(sizeof(variant))` — never the sum of all variants and zero heap boxing."],
              ["**`Option[T]` (`T?`)**", "Niche-optimized when `T` has invalid bit patterns (`Bool`, 8 B `Box[T]?` with `null = None`, 8 B `Handle[T]?` with `gen == 0`, non-null tags), else unboxed `{ i8, T }`", "Zero extra tag byte for niche-eligible types (`Box[T]?`, `Handle[T]?`, `Bool?`); stack/register friendly with zero GC pointers."],
              ["**`Result[T, E]`**", "Overlapping union `{ i8, union(T, E) }`", "`Ok(T)` and `Err(E)` share the same payload storage instead of allocating `sizeof(T) + sizeof(E)`."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Zero-allocation polymorphism, recursive enums (`indirect enum`) & `impl` methods",
            text: "When the set of variants is known at compile time (AST nodes, UI widgets, protocol frames), a payload `enum` paired with `impl Trait for MyEnum via variants` ([Ch. 2.5](#guide/generics-traits-extend)) gives you polymorphic dispatch with **zero heap allocation and zero vtable indirection**. Enums can also have their own `impl MyEnum` blocks, and when a variant needs several fields, wrapping a named `struct` inside the variant (e.g., `Shipped(ShipmentInfo)`) is idiomatic. What if you need a **recursive enum** like an AST (`Lit(Int64) | Add(Expr, Expr)`)? Without indirection it has infinite size and `dm check` rejects it with **`T0025`**: simply add the **`indirect enum Expr = ...`** modifier (which automatically heap-boxes recursive payloads via `Box[T]` with single ownership and recursive `Drop` — no `Pool[T]` needed). Reserve `Pool[T]` + `Handle[T]?` for graphs, shared targets, and parent pointers ([Ch. 3.3](#guide/regions-and-pools))."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "indirect_ast_expr.dm — Owned recursive AST with `indirect enum` (Layer 1, zero Pool)",
            code: "module IndirectAstExpr\n\n# `indirect enum` automatically adds `Box[T]` indirection to recursive payloads (0 Pool, 0 <'a>)\nindirect enum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)\n  | Mul(Expr, Expr)\n\ndef eval(e: Expr) -> Int64\n  match e\n  when Expr::Lit(n)    then n\n  when Expr::Add(a, b) then eval(a) + eval(b)\n  when Expr::Mul(a, b) then eval(a) * eval(b)\n  end\nend\n\ndef main -> Int64\n  tree = Expr::Add(Expr::Lit(2), Expr::Mul(Expr::Lit(3), Expr::Lit(4)))\n  assert eval(tree) == 14\n  puts \"eval(2 + 3 * 4) = #{eval(tree)}\"\n  0\nend",
            caption: "Each subtree has a single owner and is freed recursively when leaving `main` (full `indirect` & `Box[T]` guide in [Ch. 3.3](#guide/regions-and-pools))."
          }
        ]
      },
      {
        id: "illegal-states-unrepresentable",
        title: "Making Illegal States Unrepresentable in State Machines",
        blocks: [
          {
            type: "p",
            text: "The highest-leverage use of payload enums is encoding protocol or business lifecycles directly in the type system. Instead of checking `if order.shipped && order.tracking != nil && !order.cancelled` in ten places, each state carries **only** the data that exists in that state:"
          },
          {
            type: "compare",
            leftTitle: "Fragile boolean-soup struct (illegal states possible)",
            leftLang: "dm",
            leftCode: "struct BadOrder\n  cents: Int64\n  submitted: Bool\n  shipped: Bool\n  cancelled: Bool\n  invoice_id: String?\n  tracking: String?\n  cancel_reason: String?\nend\n# Nothing stops `shipped: true, cancelled: true, tracking: nil`!",
            rightTitle: "ADT state machine (illegal states unrepresentable)",
            rightLang: "dm",
            rightCode: "enum OrderState =\n  Draft(Int64) |\n  Submitted(Int64, String) |\n  Shipped(Int64, String, String) |\n  Cancelled(String)\n# A `Shipped` order ALWAYS has cents, invoice_id, and tracking.\n# A `Draft` order CANNOT have a tracking number."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "order_state_machine.dm — Complete ADT state machine with exhaustive `match`",
            code: "module OrderStateMachine\n\nenum OrderState =\n  Draft(Int64) |\n  Submitted(Int64, String) |\n  Shipped(Int64, String, String) |\n  Cancelled(String)\n\ndef submit(state: OrderState, invoice_id: StrView) -> Result[OrderState, StrView]\n  match state\n  when OrderState::Draft(cents)\n    return Err(\"cannot submit empty order\") if cents <= 0\n    Ok(OrderState::Submitted(cents, invoice_id.to_string))\n  when OrderState::Submitted(_, _) then Err(\"already submitted\")\n  when OrderState::Shipped(_, _, _) then Err(\"already shipped\")\n  when OrderState::Cancelled(_) then Err(\"order was cancelled\")\n  end\nend\n\ndef ship(state: OrderState, tracking: StrView) -> Result[OrderState, StrView]\n  match state\n  when OrderState::Submitted(cents, inv)\n    Ok(OrderState::Shipped(cents, inv, tracking.to_string))\n  when OrderState::Draft(_) then Err(\"submit before shipping\")\n  when OrderState::Shipped(_, _, _) then Err(\"already shipped\")\n  when OrderState::Cancelled(_) then Err(\"order was cancelled\")\n  end\nend\n\ndef describe(state: OrderState) -> String\n  match state\n  when OrderState::Draft(cents)          then \"draft(#{cents}c)\"\n  when OrderState::Submitted(cents, inv) then \"submitted(#{inv}: #{cents}c)\"\n  when OrderState::Shipped(_, inv, trk)  then \"shipped(#{inv}, tracking=#{trk})\"\n  when OrderState::Cancelled(reason)     then \"cancelled(#{reason})\"\n  end\nend\n\ndef main -> Int64\n  s0 = OrderState::Draft(4_999)\n  s1 = submit(s0, \"INV-1042\") or return 1\n  s2 = ship(s1, \"TRK-9981\") or return 1\n  puts describe(s2)\n  0\nend"
          },
          {
            type: "p",
            text: "When matching a borrowed enum carrying owned payloads like `String` (`when OrderState::Submitted(cents, inv)`), binding `inv` borrows or clones the `String` in O(1) COW while leaving the original enum usable. If a variant holds a move-only `impl Drop` payload (such as `File`), moving it out requires owning the enum via `take` (otherwise `dm check` rejects with `M0006`). For equality, unit enums support `==`/`!=` directly, whereas payload enums use `#[derive(Equatable)]` or an explicit `impl Equatable`."
          }
        ]
      },
      {
        id: "exhaustiveness-and-evolution",
        title: "Exhaustive `match` as a Refactoring Safety Net",
        blocks: [
          {
            type: "p",
            text: "Every `match` over an `enum`, `Option`, `Result`, or `Bool` is checked for **exhaustiveness** by `dm check`. When your product evolves and you add a new variant — say `Refunded(Int64, String)` to `OrderState` — the compiler immediately pinpoints every `match` expression across your codebase that needs to handle it, as long as you avoid unnecessary wildcard `when _` catch-alls. Note also that guarded arms (`when Shape::Circle(r) if r > 0.0`) are evaluated at runtime and **do not satisfy exhaustiveness** on their own: you still need an unguarded fallback arm (such as `when Shape::Circle(_)`) to cover the remaining values."
          },
          {
            type: "compare",
            leftTitle: "Missing variant in `match`",
            leftLang: "dm",
            leftCode: "enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend",
            rightTitle: "Real `dm check` diagnostic",
            rightLang: "text",
            rightCode: "$ dm check shape_incomplete.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> shape_incomplete.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Avoid `when _` on domain state machines",
            text: "Listing every variant explicitly turns future enum additions into compile-time TODO lists. Use `when _` only when you intentionally mean \"every other variant, including future ones\" (see [Ch. 1.2](#guide/control-flow-and-matching) for multi-patterns and range patterns)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "How is a Demantoid payload `enum` (such as `enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`) laid out in memory?",
        options: [
          "Each variant is heap-allocated and referenced through a GC pointer",
          "Unboxed inline as a discriminant tag plus an aligned union sized to the largest variant",
          "The sum of all variant sizes concatenated together",
          "As a hash map of field names to boxed values"
        ],
        answerIndex: 1,
        explanation:
          "Payload enums are unboxed tagged unions: the payload storage overlaps across variants, so size scales with the largest variant rather than the sum of all variants."
      },
      {
        question: "Why is modeling a lifecycle as `enum OrderState = Draft(...) | Submitted(...) | Shipped(...) | Cancelled(...)` superior to a struct full of `Bool` and `Option` fields?",
        options: [
          "Because structs cannot hold `Bool` fields",
          "Because each state carries only the fields valid in that state, making contradictory combinations unrepresentable at compile time",
          "Because enums automatically serialize to JSON",
          "Because enums bypass `dm check` exhaustiveness rules"
        ],
        answerIndex: 1,
        explanation:
          "Encoding states as ADT variants prevents invalid combinations (such as `shipped: true` with `tracking: nil`) by construction, and exhaustive `match` guarantees every state is handled."
      },
      {
        question: "Why should you prefer listing all variants explicitly over writing `when _` in a `match` on a domain state enum?",
        options: [
          "`when _` is a syntax error on payload enums",
          "`when _` is slower at runtime",
          "Explicit arms ensure `dm check` flags every `match` site automatically whenever a new variant is added later",
          "`when _` disables LLVM niche optimization"
        ],
        answerIndex: 2,
        explanation:
          "A wildcard `when _` silently absorbs newly added variants, hiding places where domain logic must be updated."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2.3: ERROR HANDLING: `Option`, `Result`, `try` & `or`
  // ===========================================================================
  {
    slug: "error-handling",
    part: "bloque-2",
    number: "2.3",
    title: "Error Handling: `Option`, `Result`, `try` & `or`",
    shortTitle: "Error Handling",
    level: "Intermediate",
    readMinutes: 16,
    cardSummary:
      "The `?` vs `try` rule, Option[T] control-flow narrowing, Result[T, E] with prefix `try` and RAII/defer, `or` fallbacks, and std.error.",
    summary:
      "Explicit, zero-exception error handling in Demantoid: why `?` is strictly for predicates and optionals while propagation is always prefix `try`, TypeScript-style `Option[T]` narrowing and widening, `Result[T, E]` + `or` fallbacks with deterministic `defer`/RAII, and the unified `std.error` hierarchy.",
    badges: ["Option[T]", "Result[T, E]", "try", "or", "std.error"],
    sections: [
      {
        id: "why-try-not-question-mark",
        title: "The `?` vs `try` Rule",
        blocks: [
          {
            type: "concept",
            why: "In Ruby, `?` on an identifier (`empty?`, `valid?`) means a pure boolean predicate. Overloading postfix `?` to also mean early-return error propagation (as in Rust) creates visual ambiguity between reading a predicate (`file.open?`) and short-circuiting control flow (`file.open?`).",
            when: "Every time you read or write fallible code in Demantoid.",
            how: "Reserve `?` strictly for boolean predicates (`empty?`), optional types (`T?`), safe navigation (`?.`), and coalescing (`??`, `??=`). Always write prefix **`try`** for error propagation so every early-exit point stands out at the left of the expression."
          },
          {
            type: "table",
            caption: "Clean separation between `?` (predicates/optionals) and `try` (error propagation)",
            headers: ["Syntax", "Role", "Example"],
            rows: [
              ["`name?`", "Boolean predicate method/function", "`items.empty?`, `err.not_found?`, `res.ok?`"],
              ["`T?`", "Shorthand for `Option[T]`", "`port: Int64?`, `user: User?`"],
              ["`a?.b` / `a&.b`", "Safe navigation on `Option[T]`", "`city = profile?.address?.city`"],
              ["`a ?? b` / `a ??= b`", "Lazy nullish coalescing / assignment", "`timeout = cfg.timeout ?? 30`"],
              ["`try expr`", "**Prefix error propagation** on `Result[T, E]` or `Option[T]`", "`cfg = try load_config(path)`"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "No Exceptions or `.unwrap` (`T0020`) — and What \"Panic-Free\" Means",
            text: "Unlike Rust, Demantoid has no exceptions and **forbids `.unwrap` and `.unwrap_err` at compile time** with **`T0020`** (*\"`.unwrap` does not exist in Demantoid (Demantoid is a panic-free language)\"*). Every `Option[T]` and `Result[T, E]` must be handled explicitly with `??`, `??=`, `?.`, `try`, `or return`/`or next`/`or break`, `if v = opt`, or exhaustive `match`. Runtime traps (out-of-bounds indexing, integer division by zero, or a broken unverified `invariant`) exist only as fail-fast safety nets and are statically eliminated in `verified` code."
          }
        ]
      },
      {
        id: "option-and-narrowing",
        title: "`Option[T]` / `T?`: Control-Flow Narrowing & Automatic Widening",
        blocks: [
          {
            type: "p",
            text: "Demantoid has no implicit null pointers. Absent values are represented explicitly by `Option[T]` (written `T?`), constructed with `Some(v)` or `None` (`nil`). Like TypeScript, the type checker tracks control-flow guards — `if opt != nil`, `if opt.some?`, `return ... if opt == nil`, `while opt != nil` — and **automatically narrows** `opt` from `T?` to `T` with zero copies and zero `.unwrap` calls. You can also bind directly with `if v = opt ... else ... end`."
          },
          {
            type: "table",
            caption: "Essential `Option[T]` methods and operators",
            headers: ["Form", "Behavior"],
            rows: [
              ["`Some(v)` / `None` / `nil`", "Constructs a present or absent `Option[T]`."],
              ["`.some?` / `.none?`", "Boolean predicates (also recognized by control-flow narrowing)."],
              ["`opt ?? fallback`", "Lazy coalescing: evaluates `fallback` only when `opt` is `None`."],
              ["`opt ??= init`", "Lazy coalescing assignment: evaluates and stores `init` only if `opt` is `None`."],
              ["`if v = opt ... end`", "Unwraps `opt` into a scoped binding `v: T` inside the `then` branch."],
              ["`opt or return ...` / `or do ... end`", "Extracts `T` or diverges (`return`/`next`/`break`) or computes a multi-line fallback."]
            ]
          },
          {
            type: "p",
            text: "Control-flow narrowing tracks **local variables and parameters** and is **sound under mutation**: if a narrowed `mut` variable is later reassigned `nil` (or another `Option[T]`), the type checker immediately **widens** it back to `Option[T]`. For **struct fields** (like `prof.address`), bind a local first (`if addr = prof.address ... end`) so the narrowed value is guaranteed stable:"
          },
          {
            type: "compare",
            leftTitle: "widening_error.dm (reassignment reverts narrowing)",
            leftLang: "dm",
            leftCode: "def add_one(mut x: Int64?) -> Int64\n  return 0 if x == nil\n  # Narrowed to `Int64` here...\n  x = nil\n  # Reassigning `nil` immediately widens `x` back to `Option[Int64]`!\n  x + 1\nend",
            rightTitle: "Real `dm check` output",
            rightLang: "text",
            rightCode: "$ dm check widening_error.dm\nerror: return type mismatch: expected `Int64`, found `Option(Int64)`\n  --> widening_error.dm:6:3\n   |\n  6|   x + 1\n   |   ^^^^^"
          }
        ]
      },
      {
        id: "result-try-or-raii",
        title: "`Result[T, E]`, Prefix `try` with RAII/`defer`, and `or` Fallbacks",
        blocks: [
          {
            type: "p",
            text: "Recoverable failures return `Result[T, E]` (`Ok(val)` or `Err(err)`). Prefix `try expr` unwraps `Ok(v)` or immediately returns `Err(e)` from the enclosing function — **deterministically running every active `defer` block and `impl Drop` destructor in LIFO order** before returning. There is no stack-unwinding runtime overhead and no forgotten cleanup."
          },
          {
            type: "p",
            text: "When you want local control flow instead of bubbling the error straight out, use Demantoid's **`or` fallback** forms (which work uniformly on both `Option[T]` and `Result[T, E]`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`val = expr or return Err(...)`:** convert an `Option` or lower-level error into a domain error on early exit.",
              "**`val = expr or next` / `or break`:** skip malformed records or stop cleanly inside loops.",
              "**`val = expr or fallback`:** substitute a single-expression default.",
              "**`val = expr or do ... end`:** run logging, metrics, or multi-step recovery and yield a fallback value."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "What if `try` is used with `Option[T]`, `main -> Int64`, or mismatched error types?",
            text: "`try` works on `Result[T, E]` (returning `Err(e)`) and on `Option[T]` (returning `None`) when the enclosing function has a matching return type; using `try` inside `def main -> Int64` is a compile error (handle it with `match`, `??`, or `or return 1`). When error types differ (`Result[T, E1]` inside `-> Result[U, E2]`), there are **no hidden implicit conversions**: map explicitly with `.map_err(...)` or `or return Err(...)`. And whenever you need to inspect the error value `e`, use `match` (since `or return` / `or do ... end` handle failure without binding `e`)."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "error_flow_demo.dm — Narrowing, `?.`, `??=`, `.map_err`, `or next`/`or break`, `try`, and loop-scoped `defer`",
            code: "module ErrorFlowDemo\nimport std.error\nimport std.text.string\n\nenum ConfigError = MissingHost | InvalidPort(Int64) | BadPortText\n\nstruct Address\n  city: String\nend\n\nstruct Profile\n  address: Address?\nend\n\nstruct Endpoint\n  host: String\n  port: Int64\nend\n\ndef parse_port(raw: Int64?) -> Result[Int64, ConfigError]\n  # Control-flow narrowing: `raw` narrows from `Int64?` to `Int64`\n  return Ok(8080) if raw == nil\n  return Err(ConfigError::InvalidPort(raw)) unless 1 <= raw <= 65_535\n  Ok(raw)\nend\n\ndef parse_port_text(raw: StrView) -> Result[Int64, ConfigError]\n  # `.map_err` converts lower-level parse errors into domain errors before `try`\n  n = try raw.trim.parse_int.map_err(|_| ConfigError::BadPortText)\n  parse_port(Some(n))\nend\n\ndef build_endpoint(host: StrView?, raw_port: Int64?) -> Result[Endpoint, ConfigError]\n  # Function-scoped `defer` runs on EVERY exit path (even when `try` returns `Err`)\n  defer { puts \"releasing validation lock\" }\n\n  h = host or return Err(ConfigError::MissingHost)\n  port = try parse_port(raw_port)\n  Ok(Endpoint.new(host: h.to_string, port:))\nend\n\ndef sum_valid_ports(entries: Array[StrView]) -> Int64\n  total = 0\n  for raw in entries\n    # Block-scoped `defer` inside a loop runs at the end of EACH iteration\n    defer { }\n    break if raw == \"STOP\"\n    port = parse_port_text(raw) or next\n    total += port\n  end\n  total\nend\n\ndef main -> Int64\n  # Safe navigation `?.` + lazy coalescing assignment `??=`\n  prof: Profile? = Some(Profile.new(address: Some(Address.new(city: \"Zurich\".to_string))))\n  city = prof?.address?.city ?? \"unknown\"\n  cached_port: Int64? = nil\n  cached_port ??= 443\n\n  ep = build_endpoint(Some(\"api.demantoid.dev\"), cached_port) or do\n    puts \"falling back to local endpoint\"\n    Endpoint.new(host: \"127.0.0.1\".to_string, port: 8080)\n  end\n  total = sum_valid_ports([\"80\", \"bad\", \"443\", \"STOP\", \"9000\"])\n  puts \"#{ep.host}:#{ep.port} city=#{city} sum=#{total}\"\n  0\nend"
          }
        ]
      },
      {
        id: "std-error-hierarchy",
        title: "Structured Standard Errors (`std.error` & the `Error` Trait)",
        blocks: [
          {
            type: "p",
            text: "Rather than returning untyped strings across subsystems, `std.error` provides a unified hierarchy of typed error structs that all implement `std.prelude`'s **`Error`** trait (`def message -> StrView`, `def code -> Int64`) and `Printable` (`def to_s -> String`):"
          },
          {
            type: "table",
            caption: "Standard structured error types in `std.error`",
            headers: ["Error Type", "Domain & Key Metadata", "Predicates / Kinds"],
            rows: [
              ["`IoError`", "Files, OS syscalls, pipes, sockets (`kind: IoErrorKind`, `os_code: Int32`, `detail: String`).", "`not_found?`, `permission_denied?`, `already_exists?`, `would_block?`, `timed_out?`"],
              ["`ParseError`", "JSON, TOML, YAML, CSV, URLs, numeric/date parsing (`line`, `col`, `detail`).", "Structured line/column diagnostics for parsers."],
              ["`NetError`", "DNS resolution, TCP/UDP/HTTP/WebSocket failures (`kind: NetErrorKind`, `os_code`, `detail`).", "Categorizes timeouts, refused connections, protocol errors."],
              ["`CryptoError`", "AEAD auth failures, weak keys, entropy exhaustion (`kind: CryptoErrorKind`, `detail`).", "`auth_failed?`, `weak_key?`, `entropy_unavailable?`"],
              ["`TlsError`", "OpenSSL TLS 1.2/1.3 handshake & certificate verification (`os_code: Int64`, `detail`).", "Preserves underlying TLS error code + human detail."],
              ["`DbError`", "SQLite3 prepare/bind/step errors (`sqlite_code: Int64`, `detail`).", "Carries exact SQLite result code + SQL context."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Deterministic cleanup with RAII + `try`",
            text: "Every `File`, `TcpStream`, `TlsStream`, and `PreparedStmt` implements `impl Drop`, so combining `try` with RAII guarantees sockets, file descriptors, and transactions never leak on error paths (see [Ch. 3.1](#guide/mvs-ownership-raii) and [Ch. 6.3](#guide/std-net-crypto-and-data))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does Demantoid use prefix `try expr` instead of postfix `expr?` for `Result` propagation?",
        options: [
          "Because `?` is not a valid ASCII character in Demantoid",
          "Because `?` is reserved for boolean predicates (`empty?`, `ok?`) and optional operators (`T?`, `?.`, `??`), so prefix `try` makes every early-return exit visually unambiguous",
          "Because `try` catches C++ exceptions",
          "Because postfix operators do not exist in Demantoid"
        ],
        answerIndex: 1,
        explanation:
          "Keeping `?` exclusively for predicates and optionals eliminates visual confusion between pure queries (`file.open?`) and early-return propagation (`try file.open`)."
      },
      {
        question: "When `port = try parse_port(raw)` encounters an `Err(e)`, what happens to active `defer` blocks and local RAII values (`impl Drop`)?",
        options: [
          "They are skipped because `try` performs a raw jump",
          "They all execute deterministically in LIFO order before `Err(e)` is returned",
          "Only `defer` runs; `impl Drop` is skipped",
          "They run only if compiled with `--verified`"
        ],
        answerIndex: 1,
        explanation:
          "Prefix `try` lowers to a structured early return that runs all active `defer` blocks and `Drop` destructors in strict LIFO order."
      },
      {
        question: "What does `val = opt ?? compute_default()` do when `opt` is `Some(10)`?",
        options: [
          "Evaluates `compute_default()` eagerly and then discards its result",
          "Returns `10` without evaluating `compute_default()` at all (lazy short-circuiting)",
          "Returns `Some(10)`",
          "Fails to compile because `??` only works on `Result`"
        ],
        answerIndex: 1,
        explanation:
          "Unlike `.unwrap_or(fallback)` which evaluates its argument eagerly, `??` and `??=` are lazy and never evaluate the right-hand side when the left-hand side is `Some`."
      },
      {
        question: "Which two methods does the `Error` trait in `std.prelude` require?",
        options: [
          "`def to_s -> String` and `def backtrace -> String`",
          "`def message -> StrView` and `def code -> Int64`",
          "`def cause -> Error?` and `def fatal? -> Bool`",
          "`def panic! -> Unit` and `def retry? -> Bool`"
        ],
        answerIndex: 1,
        explanation:
          "All `std.error` types (`IoError`, `ParseError`, `NetError`, `CryptoError`, `TlsError`, `DbError`) implement `Error` via `message -> StrView` and `code -> Int64`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2.4: STRINGS IN DEPTH: `String` (COW+SSO), `StrView` & UNICODE
  // ===========================================================================
  {
    slug: "strings-and-views",
    part: "bloque-2",
    number: "2.4",
    title: "Strings in Depth: `String` (COW+SSO), `StrView` & Unicode",
    shortTitle: "Strings & Views",
    level: "Intermediate",
    readMinutes: 16,
    cardSummary:
      "Demantoid's 2-string architecture (String + StrView, plus ffi.CStr at C boundaries), 24B 4-state COW+SSO internals, raw strings, interpolation, and Unicode.",
    summary:
      "Why Demantoid needs only two core string types (`String` and `StrView`), how `String`'s 24-byte 4-state tagged representation delivers 23B inline SSO, O(1) ARC COW clones, and free `\\0` termination without a separate `StringBuf`, and how `extend StrView` unifies text and Unicode APIs.",
    badges: ["String (24B)", "COW + SSO", "StrView", "Unicode", "ffi.CStr"],
    sections: [
      {
        id: "two-string-architecture",
        title: "Why Exactly 2 Core String Types (Plus `ffi.CStr` Only at the C Boundary)",
        blocks: [
          {
            type: "concept",
            why: "Systems languages often fracture text across 5+ types (`String`, `&str`, `Cow<'a, str>`, `StringBuilder`/`StringBuf`, `CString`, `CStr`), forcing constant conversions and ceremony.",
            when: "Every time you store text in a `struct`, build strings in a loop, pass text to a function, or cross into C FFI.",
            how: "Use **`String`** for all owned text (including in-place mutation under `mut`), **`StrView`** for all read-only parameters and slices, and **`ffi.CStr`** strictly when calling C `extern_spec` functions."
          },
          {
            type: "p",
            text: "Following Demantoid's MVS design principle — *mutability belongs to `mut` on owned value types, not separate `*Buf` types* — there is **no `StringBuf`** and **no `Cow<'a, str>`**. One owned `String` handles literals, short inline strings, heap buffers, region allocations, O(1) clones, and C `\\0` termination transparently."
          },
          {
            type: "table",
            caption: "Demantoid's 2-string architecture + C FFI boundary type",
            headers: ["Type", "Size (64b / 32b)", "Ownership & Storage", "Primary Role"],
            rows: [
              ["**`String`**", "24 B / 12 B", "Owned (RAII, storable in `struct`/`Array`/`Map`), mutable under `mut`.", "Owned text, struct fields, string building (`<<`, `push!`), O(1) `.clone`."],
              ["**`StrView`**", "16 B / 8 B", "2nd-class `Copy` view `(ptr, len)` — stack/params/`view struct` only.", "Read-only function parameters, zero-copy slices (`s[a...b]`), `no_alloc` text."],
              ["**`ffi.CStr`**", "8 B / 4 B", "`Copy` `\\0`-terminated `const char *` (`std.os.ffi`).", "C FFI boundary only — obtained in O(1) via `owned_str.as_cstr`."]
            ]
          }
        ]
      },
      {
        id: "string-cow-sso-internals",
        title: "Inside `String`: 24-Byte 4-State Tagged Layout, SSO, ARC COW & `mut`",
        blocks: [
          {
            type: "p",
            text: "Every `String` is a 24-byte value on 64-bit targets (12 bytes on 32-bit) whose top tag bits encode **4 runtime representations** — and **all 4 guarantee a trailing `\\0` byte**, making `String.as_cstr` O(1) with zero allocation:"
          },
          {
            type: "table",
            caption: "The 4 internal states of `String` (`crates/demantoid-rt`)",
            headers: ["State / Tag", "Where bytes live", "Allocation & Clone Cost", "Mutation Behavior under `mut`"],
            rows: [
              ["**1. Inline SSO** (`<= 23 B` on 64b, `<= 11 B` on 32b)", "Directly inside the 24B struct itself (no pointer!).", "**0 heap allocs**; bitwise copy on `.clone`.", "Mutates in place on the stack; promotes to Heap only if growth exceeds 23B."],
              ["**2. Static (`.rodata`)**", "Compiled binary's read-only data segment.", "**0 heap allocs**; O(1) copy of `(ptr, len)`.", "Detaches to a unique Heap buffer on first mutation (COW)."],
              ["**3. ARC Heap (COW)**", "Heap buffer with 16-byte `DmHeapStrHeader` (`rc`, `cap`).", "O(1) `.clone` via atomic `rc += 1`.", "If `rc == 1` (Acquire), mutates/reallocs **in place**; if `rc > 1`, detaches to a unique copy (COW)."],
              ["**4. Region Arena**", "Bump-allocated inside `region do |arena|` ([Ch. 3.3](#guide/regions-and-pools)).", "O(1) bump alloc; freed in bulk at region exit.", "Detaches to Heap if mutated past arena slice; never reads a heap header."]
            ]
          },
          {
            type: "h3",
            text: "Mutating `String` Under `mut` (Zero Separate Builder Type)"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Constructors:** `String.new` (empty inline SSO, 0 allocs) and `String.with_capacity(n)` (pre-allocated unique heap buffer when you know the target size).",
              "**Appending:** `s << \"chunk\"` (chainable: `s << a << b`), `s.push!(\"chunk\")`, `s.push_str!(view)`, `s.push_byte!(0x0A_u8)`, `s.push_char!('λ')`.",
              "**Capacity & trimming:** `s.reserve!(extra)`, `s.clear!` (keeps allocated capacity for reuse in loops), and `s.truncate!(new_byte_len)`.",
              "**Sharing (`b = a` vs `b = a.clone`):** for `String`, both `b = a` and `b = a.clone` perform the same O(1) copy (bitwise for SSO/Static, single atomic `rc += 1` for Heap); `.clone` is explicit when extracting an owned copy from borrowed parameters or containers, and mutating either copy triggers COW detachment only if still shared."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Zero-allocation short interpolations",
            text: "Because any `String` up to **23 bytes** lives inline in SSO, short string interpolations like `\"id=#{id}\"` or `\"#{host}:#{port}\"` (when `<= 23B`) never touch `malloc` or `free`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Tracing `String` COW detachment (`rc == 1` in-place vs `rc > 1` detach)",
            code: "a = String.with_capacity(64)\na << \"demantoid-runtime-buffer-header\"   # Heap, rc == 1 -> mutates in place\nb = a.clone                               # O(1) atomic rc += 1 -> now rc == 2 (shared)\nb << \"-v2\"                                # Sees rc > 1 -> detaches b to unique buffer (rc == 1); a untouched\nb << \"-rc1\"                               # Now b has rc == 1 -> mutates in place again (0 copies)"
          },
          {
            type: "callout",
            kind: "tip",
            title: "`String` (O(1) COW) vs `Array[T]` (O(N) deep copy unless `take`)",
            text: "`String.clone` is **O(1)** (bitwise copy for SSO/Static, atomic `rc += 1` for Heap with Copy-on-Write on mutation). By contrast, `Array[T]` is strictly uniquely owned: `arr.clone` performs an **O(N) deep copy** of its elements. When transferring ownership of a large `Array[T]` without copying, pass it explicitly with `take arr` (see [Ch. 3.1](#guide/mvs-ownership-raii))."
          }
        ]
      },
      {
        id: "strview-coercion-and-literals",
        title: "`StrView`, Automatic Coercion, Raw Strings & Interpolation",
        blocks: [
          {
            type: "p",
            text: "Write function parameters as `StrView` whenever the function only needs to read text. Both string literals (`\"hello\"`) and owned `String` values **coerce automatically to `StrView`** at call sites with zero copies. Even `Map[String, V]` supports **heterogeneous lookup** with `StrView` keys (`map[view]`, `map.get(view)`, `view in map`) so you never allocate a temporary `String` just to probe a map."
          },
          {
            type: "tabs",
            title: "Literals, slicing, coercion, and C FFI",
            tabs: [
              {
                label: "Interpolation & Raw Strings",
                lang: "dm",
                intro: "Double-quoted strings support `#{expr}` interpolation and escapes (`\\n`, `\\t`, `\\xNN`, `\\#`). Raw strings (`r\"...\"`, `r#\"...\"#`) disable all escapes and interpolation.",
                code: "user = \"Ada\"\ncount = 3\nmsg = \"user=#{user}, count=#{count * 2}\"\n\n# Raw strings: ideal for regexes, Windows paths, and JSON snippets\nregex = r\"\\d{4}-\\d{2}-\\d{2}\"\nquoted = r#\"{\"name\": \"Ada\", \"raw\": \"#{not_interpolated}\"}\"#\nputs \"#{msg} | #{regex} | #{quoted}\""
              },
              {
                label: "Byte Indexing & Slicing",
                lang: "dm",
                intro: "`.byte_len` (`.len`/`.size`) returns `Int64`; `s[i]` returns `UInt8`; Ruby-style slicing `s[a...b]` (exclusive) or `s[a..b]` (inclusive) slices **bytes** into a zero-copy `StrView`. Slicing out of bounds traps at runtime, and slicing mid-UTF-8 codepoint (like `\"café 🚀\"[0...4]`) splits a multi-byte sequence: use `std.text.unicode` (`char_indices`, `graphemes`, `truncate`) to stay on valid UTF-8 boundaries.",
                code: "line: StrView = \"GET /health HTTP/1.1\"\nmethod: StrView = line[0...3]           # \"GET\" (0 copies)\nfirst_byte: UInt8 = line[0]             # 71_u8 ('G')\npos: Int64? = line.find(\"/health\")      # Some(4)\nputs \"#{method} first=#{first_byte} pos=#{pos ?? -1}\""
              },
              {
                label: "C FFI (`ffi.CStr`)",
                lang: "dm",
                intro: "Only owned `String` provides `.as_cstr -> ffi.CStr` (O(1), guaranteed `\\0`). Always bind `owned = label.to_string` in a local variable before calling `.as_cstr` — calling it on a temporary would drop the buffer immediately, leaving a dangling C pointer — and remember C strings stop at the first `\\0` byte.",
                code: "import std.os.ffi\n\ndef pass_to_c(label: StrView)\n  owned = label.to_string    # guarantees trailing '\\0'\n  c_ptr: ffi.CStr = owned.as_cstr\n  # pass `c_ptr` inside `trusted(reason: \"...\") do ... end`\nend"
              }
            ]
          }
        ]
      },
      {
        id: "extend-strview-and-unicode",
        title: "Unified `extend StrView` Dispatch & UTF-8 / Unicode",
        blocks: [
          {
            type: "p",
            text: "Demantoid strings are valid UTF-8. Because methods defined via `extend StrView` (such as the 29 helpers in `std.text.string` and 8 Unicode methods in `std.text.unicode`) **auto-dispatch on owned `String` as well**, you write one extension on `StrView` and every `String` and `StrView` caller gets it automatically."
          },
          {
            type: "p",
            text: "Be deliberate about **bytes vs scalars vs grapheme clusters**: `.byte_len` is O(1) bytes, `unicode.char_count` / `char_indices` / `take_chars` / `truncate` operates on UTF-8 Unicode scalar values (`Char`) along valid boundaries, and `std.text.unicode`'s `.graphemes` splits user-perceived characters (UAX #29, handling accented letters and multi-codepoint emoji). Also, never hold a borrowed `StrView` across a mutation (`<<`, `clear!`, `truncate!`) that could reallocate or overwrite its owning `String` — finish reading the view (or copy via `.to_string`) before mutating."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "strings_in_depth.dm — SSO, COW, auto-coercion, `extend StrView`, and Unicode",
            code: "module StringsInDepth\nimport std.text.string\nimport std.text.unicode\n\ndef greet_len(view: StrView) -> Int64\n  # `extend StrView` methods from `std.text.string` work on `StrView`...\n  view.trim.byte_len\nend\n\ndef main -> Int64\n  # 1. Inline SSO String (<= 23 bytes, zero heap allocation)\n  mut s = String.new\n  s << \"  Hello, \" << \"Demantoid!\"\n\n  # 2. Auto-coercion `String -> StrView` and `extend StrView` auto-dispatch on `String`\n  trimmed = s.trim\n  n = greet_len(s)\n\n  # 3. O(1) ARC clone + copy-on-write mutation under `mut`\n  mut copy = s.clone\n  copy.push_str!(\" v0.2\")\n\n  # 4. Raw strings & Unicode scalar/grapheme inspection\n  pattern = r#\"^user=\"\\w+\"$\"#\n  emoji = \"café 🚀\"\n  puts \"trimmed='#{trimmed}' len=#{n} copy='#{copy.trim}'\"\n  puts \"raw=#{pattern} bytes=#{emoji.byte_len} chars=#{unicode.char_count(emoji)}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "`no_alloc` boundary for strings",
            text: "In a `no_alloc` module ([Ch. 3.4](#guide/no-alloc-and-dme)), `StrView` and `Bytes` remain 100% available, while `String` constructors, mutators (`<<`, `push!`), `.clone`, concatenation, and interpolation are statically rejected by `dm check`. For full string & Unicode APIs, see [Ch. 6.1](#guide/std-collections-and-text) and [Ch. 3.2](#guide/second-class-views)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "How many bytes does an owned `String` occupy on 64-bit targets, and what is the maximum inline SSO length?",
        options: [
          "16 bytes total, 15 bytes inline SSO",
          "24 bytes total, 23 bytes inline SSO (zero heap allocation + free `\\0`)",
          "32 bytes total, 31 bytes inline SSO",
          "8 bytes (always a heap pointer)"
        ],
        answerIndex: 1,
        explanation:
          "On 64-bit targets `String` is 24 bytes with 4 tagged states, storing up to 23 bytes inline on the stack (12B / 11B on 32-bit) with a guaranteed trailing `\\0`."
      },
      {
        question: "Why does `StrView` NOT have a `.as_cstr` method, whereas `String` does?",
        options: [
          "Because `StrView` is UTF-16",
          "Because a `StrView` can be a sub-slice of a larger buffer with no trailing `\\0` byte, whereas every `String` guarantees a trailing `\\0`",
          "Because `StrView` cannot be passed to functions",
          "Because `ffi.CStr` is only for Windows"
        ],
        answerIndex: 1,
        explanation:
          "A zero-copy slice like `s[0...3]` points into the middle of a buffer without a NUL terminator. Converting `view.to_string.as_cstr` makes the NUL-terminated buffer explicit."
      },
      {
        question: "What happens when you call `copy = s.clone` on a 100-byte heap `String` and then mutate `copy.push_str!(\"!\")`?",
        options: [
          "`s.clone` immediately copies all 100 bytes; `push_str!` copies them again",
          "`s.clone` does an O(1) atomic ARC refcount increment; `push_str!` sees `rc > 1` and detaches `copy` into its own unique heap buffer (COW) while leaving `s` unchanged",
          "`push_str!` mutates `s` as well",
          "It fails to compile because `String` is immutable"
        ],
        answerIndex: 1,
        explanation:
          "Heap `String` uses ARC Copy-on-Write: `.clone` is O(1), unique buffers (`rc == 1`) mutate in place, and shared buffers (`rc > 1`) detach cleanly before mutation."
      },
      {
        question: "Why can you call `s.trim` (defined via `extend StrView` in `std.text.string`) directly on an owned `String`?",
        options: [
          "Because `std.text.string` duplicates all 29 methods for `String`",
          "Because the compiler automatically dispatches `extend StrView` methods on owned `String` receivers via zero-copy coercion",
          "Because `String` inherits from `StrView`",
          "Because `trim` is a macro"
        ],
        answerIndex: 1,
        explanation:
          "Any method added with `extend StrView` is automatically callable on both `StrView` and `String` with zero boilerplate and zero allocation."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2.5: GENERICS, TRAITS, COMPOSITION (`via`/`delegate`) & `extend`
  // ===========================================================================
  {
    slug: "generics-traits-extend",
    part: "bloque-2",
    number: "2.5",
    title: "Generics, Traits, Composition (`via`/`delegate`) & `extend`",
    shortTitle: "Generics, Traits & extend",
    level: "Intermediate",
    readMinutes: 18,
    cardSummary:
      "Monomorphized & const generics, core prelude traits, static vs `any Trait` dispatch, `via`/`delegate` composition, lexical `extend`, and `Enumerable[T]`.",
    summary:
      "Zero-cost abstraction in Demantoid: monomorphized type and `const` generics, the core prelude traits and operator dispatch, static vs `any Trait` dynamic polymorphism, one-line composition (`via @field`, `via variants`, `delegate`), lexical `extend` units, and `Enumerable[T]` with inline `yield`.",
    badges: ["Generics", "const N", "Traits", "via / delegate", "extend"],
    sections: [
      {
        id: "monomorphized-and-const-generics",
        title: "Monomorphized Generics & `const` Generics",
        blocks: [
          {
            type: "concept",
            why: "Type-erased generics (like Java) box primitives onto the heap and pay pointer indirection on every access; meanwhile, fixed-capacity embedded buffers need compile-time sizes in the type itself.",
            when: "When writing reusable containers, algorithms, math kernels, or `no_alloc` fixed-size buffers.",
            how: "Parameterize `struct`, `enum`, `trait`, `impl`, and `def` with `[T: Bound1 + Bound2]` and `[const N: Size]`. The compiler monomorphizes each concrete instantiation into specialized machine code."
          },
          {
            type: "p",
            text: "Generic parameters use square brackets `[T]` with optional trait bounds (`[K: Hashable + Equatable]`); passing a type that does not satisfy every required bound is rejected at compile time by `dm check`. **`const` generics** (`[const N: Size]`) propagate compile-time integers directly into `FixedArray[T, N]` layouts — essential for ring buffers, crypto blocks, and `no_alloc` code."
          },
          {
            type: "code",
            lang: "dm",
            title: "Bounded type generics and `const` generics",
            code: "struct Pair[A, B]\n  first: A\n  second: B\nend\n\n# Bounded generic function: monomorphized per concrete `K`\ndef contains_key?[K: Hashable + Equatable, V](m: Map[K, V], key: K) -> Bool\n  m.contains?(key)\nend\n\n# `const` generic stack buffer: zero heap allocation, compile-time capacity `N`\nstruct RingBuf[T: Copy, const N: Size]\n  slots: FixedArray[T, N]\n  head: Size\n  len: Size\nend"
          }
        ]
      },
      {
        id: "prelude-traits-and-operators",
        title: "Core Prelude Traits & Operator Dispatch",
        blocks: [
          {
            type: "p",
            text: "Demantoid ships a focused set of foundational traits in `std.prelude` (plus compiler intrinsics `Copy` and `Drop`) that connect user-defined structs directly to operators and generic `std/` collections:"
          },
          {
            type: "table",
            caption: "Core traits and how operators / `std/` bind to them",
            headers: ["Trait", "Required Method(s)", "What It Unlocks"],
            rows: [
              ["`Equatable`", "`def equals?(other: Self) -> Bool`", "`==` and `!=` operators; map/set key equality."],
              ["`Comparable`", "`def compare(other: Self) -> Int64`", "`<`, `<=`, `>`, `>=` operators; `algo.sort!`, `binary_search`, `BinaryHeap`."],
              ["`Hashable`", "`def hash64 -> UInt64`", "Keys in `Map[K, V]`, `Set[T]`, `LruCache[K, V]` (pair with `Equatable`)."],
              ["`Printable`", "`def to_s -> String`", "Display formatting and `\"#{val}\"` string interpolation."],
              ["`Debug`", "`def inspect -> String`", "Developer-facing structural formatting (derivable via `#[derive(Debug)]`)."],
              ["`Default`", "`def default -> Self`", "`MyType.default` neutral initial values in generic containers."],
              ["`Clone`", "`def clone -> Self`", "Explicit cloning of owned values (`OnceCell[T: Clone]`, `Array.clone`; note `Locked[T]` mutates in place without requiring `Clone`)."],
              ["`Error`", "`def message -> StrView`, `def code -> Int64`", "Uniform typed error reporting across `std.error`."],
              ["`Copy` / `Drop`", "Compiler marker / `def drop!`", "Bitwise-copyable stack values (`Copy`) and deterministic LIFO RAII cleanup (`Drop`)."]
            ]
          },
          {
            type: "p",
            text: "Custom numeric and geometric types can also overload arithmetic and unary operators by implementing `add`, `sub`, `mul`, `div`, `neg` (and compound `+=` automatically dispatches through `add`) inside `impl MyType`."
          }
        ]
      },
      {
        id: "static-vs-dynamic-dispatch",
        title: "Static Dispatch by Default vs `any Trait` Dynamic Dispatch",
        blocks: [
          {
            type: "p",
            text: "Writing a trait name directly in a parameter (`def render(item: Drawable)`) uses **static dispatch by default** — zero vtable, full inlining. When you genuinely need an open heterogeneous collection (like UI plugins loaded at runtime), opt in explicitly with **`any Trait`** (`Array[any Drawable]`)."
          },
          {
            type: "compare",
            leftTitle: "Static & closed-sum dispatch (0 vtable, 0 heap)",
            leftLang: "dm",
            leftCode: "# 1. Static polymorphism (monomorphized, inlined)\ndef render_one(item: Drawable, mut canvas: Canvas)\n  item.draw(mut canvas)\nend\n\n# 2. Closed sum: 0 heap, compiler-generated match dispatch\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants",
            rightTitle: "Explicit open dynamic dispatch (`any Trait`)",
            rightLang: "dm",
            rightCode: "# Open heterogeneous collection (e.g., runtime plugins)\n# Inline Small-Object Optimization (SOO) — no `Box::new`!\ndef build_toolbar(take btn: Button, take lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "`any Trait` boundaries: SOO overflow, `-> Self` methods, and no downcasting",
            text: "In Demantoid, having a static-only method like `def clone_self -> Self` on `Drawable` does **not** poison the entire trait from being used as `any Drawable` for calling `draw`: only the `-> Self` method is rejected through `any Drawable`. Values larger than `any Trait`'s inline SOO buffer transparently box onto the heap (so avoid `any Trait` in `no_alloc` modules). Runtime downcasting is not supported — use a closed `enum` ADT with `via variants` when you need to match concrete types."
          }
        ]
      },
      {
        id: "composition-via-delegate",
        title: "Zero-Boilerplate Composition (`via @field`, `via variants`, `delegate`)",
        blocks: [
          {
            type: "p",
            text: "The classic complaint against \"favor composition over inheritance\" is writing dozens of trivial forwarding methods. Demantoid eliminates that boilerplate with three declarative forms:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`impl Trait for Struct via @field`:** delegates an entire trait implementation to a composed field in one line, with zero silent shadowing.",
              "**`impl Trait for Enum via variants`:** generates an exhaustive `match` forwarding every trait method to each variant's own implementation (zero vtable); if any variant is missing the trait, `dm check` rejects it at compile time.",
              "**`delegate :m1, :m2 to: @field`:** forwards specific inherent methods inside an `impl Struct` block directly to a composed component, while still letting you override individual methods in the same `impl` block."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "One-line trait and method delegation (from `examples/03_graph_and_ui_traits.dm`)",
            code: "struct Button\n  label: String\n  audit: AuditInfo\n  logger: Logger\nend\n\n# Forward the entire `Timestamped` trait to `@audit`\nimpl Timestamped for Button via @audit\n\n# Forward selected inherent methods to `@logger`\nimpl Button\n  delegate :info, :warn to: @logger\nend\n\n# Forward `Drawable` across every variant of a closed enum\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants"
          }
        ]
      },
      {
        id: "lexical-extend-and-enumerable",
        title: "Lexical `extend` Units & `Enumerable[T]` with Inline `yield`",
        blocks: [
          {
            type: "p",
            text: "**`extend Type ... end`** brings Ruby's expressive domain DSLs (`5.seconds`, `64.kb`, `text.blank?`) to a compiled systems language **without global monkey-patching**: extensions are 100% static, zero-cost, and lexically scoped (`import std.os.time` automatically activates that module's `extend` methods in the importing file; `using LocalMod` activates `extend` blocks defined inside a nested module in the same file). If two traits or `extend` modules define the same method name, `dm check` reports a compile-time ambiguity error — disambiguate with a module-qualified call (`mod.func(x)`) or an explicit `impl` override."
          },
          {
            type: "p",
            text: "Similarly, implementing **`Enumerable[T]`** with a single `def each` method that calls **`yield item`** automatically unlocks 19 zero-GC Ruby-style default methods (`map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `count`, `take`, `drop`, `min_by`, `max_by`, and more) — all inlined with zero heap closures. Note that transforming `Enumerable` methods like `.select` and `.map` allocate a result `Array[T]`; when you want **zero intermediate arrays**, chain lazy `Iterator[T]` adapters."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "traits_and_composition.dm — `const` generics, `via`/`delegate`, custom `extend` (primitive + user struct), and `Enumerable[T]`",
            code: "module TraitsAndComposition\nimport std.prelude\nimport std.col.iter\nimport std.os.time\nimport std.core.mem\n\n# 1. Generic struct with `const` generic capacity\nstruct SmallBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  len: Size\nend\n\n# 2. Trait + zero-boilerplate composition (`via @field` and `delegate`)\ntrait Auditable\n  def audit_tag -> StrView\nend\n\nstruct AuditMeta\n  tag: String\n  rev: Int64\nend\n\nimpl Auditable for AuditMeta\n  pub def audit_tag -> StrView = @tag\nend\n\nimpl AuditMeta\n  pub def bump_rev!\n    @rev += 1\n  end\nend\n\nstruct Invoice\n  cents: Int64\n  audit: AuditMeta\nend\n\nimpl Auditable for Invoice via @audit\n\nimpl Invoice\n  delegate :bump_rev! to: @audit\nend\n\n# 3. Lexical `extend`: custom domain units on `Int64` AND extending a user `struct`\nmodule FinanceUnits\n  extend Int64\n    pub def dollars -> Int64 = self * 100\n    pub def bps_of(amount: Int64) -> Int64 = (amount * self) / 10_000\n  end\n\n  extend Invoice\n    pub def summary_line -> String = \"#{self.audit_tag}: $#{self.cents / 100}\"\n  end\nend\n\nusing FinanceUnits\n\n# 4. Enumerable[T] with `yield` unlocks 19 zero-GC default methods\nstruct StepRange\n  start_v: Int64\n  stop_v: Int64\nend\n\nimpl Enumerable[Int64] for StepRange\n  pub def each\n    i = @start_v\n    while i < @stop_v\n      yield i\n      i += 1\n    end\n  end\nend\n\ndef main -> Int64\n  inv = Invoice.new(cents: 25.dollars, audit: AuditMeta.new(tag: \"INV-1\".to_string, rev: 1))\n  inv.bump_rev!\n  fee = 250.bps_of(inv.cents)\n\n  # Lexical `extend` units from `std.os.time` and `std.core.mem`\n  timeout = 5.seconds\n  buf_cap = 64.kb\n\n  # `Enumerable[Int64]` default methods (`select`, `map`, `reduce`)\n  r = StepRange.new(start_v: 1, stop_v: 6)\n  evens_sum = r.select { |x| x % 2 == 0 }.reduce(0) { |acc, x| acc + x }\n\n  puts \"#{inv.summary_line} fee=#{fee}c rev=#{inv.audit.rev} timeout=#{timeout.as_ms}ms cap=#{buf_cap}B sum=#{evens_sum}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Inline blocks & lazy iterators",
            text: "Learn how `yield`, `it`, and `&:method` compile to zero-GC loops in [Ch. 1.4](#guide/blocks-and-lambdas), and explore lazy `Iterator[T]` adapters (`TakeIter`, `ZipIter`, `EnumerateIter`) in [Ch. 6.1](#guide/std-collections-and-text)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What is the difference between `def draw_one(w: Drawable)` and `Array[any Drawable]`?",
        options: [
          "Both use heap-allocated vtables",
          "`w: Drawable` uses static monomorphized dispatch by default (0 vtable); `any Drawable` opts into explicit dynamic dispatch for open heterogeneous collections",
          "`any Drawable` is only valid in `no_alloc` modules",
          "`w: Drawable` requires `Box::new` at the call site"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid defaults to static dispatch for trait parameters and reserves `any Trait` for explicit open dynamic dispatch with inline Small-Object Optimization."
      },
      {
        question: "What does `impl Auditable for Invoice via @audit` generate?",
        options: [
          "Runtime reflection lookups on `@audit`",
          "A compile-time trait implementation that forwards every `Auditable` method to `@audit` with zero boilerplate",
          "A subclass relationship where `Invoice` inherits from `AuditMeta`",
          "A shallow copy of `@audit` on every method call"
        ],
        answerIndex: 1,
        explanation:
          "`via @field` provides declarative, statically checked composition without inheritance or hand-written forwarding methods."
      },
      {
        question: "Why is `extend Int64` safe compared to Ruby monkey-patching?",
        options: [
          "Because `extend` runs at runtime inside a sandbox",
          "Because `extend` is 100% static and lexically scoped — only modules that explicitly `import` or `using` the extension see those methods",
          "Because `extend` only works on user-defined structs",
          "Because `extend` cannot define methods with parameters"
        ],
        answerIndex: 1,
        explanation:
          "Lexical scoping prevents global namespace pollution and silent method collisions while compiling to direct static function calls."
      },
      {
        question: "Which single method must a type implement to unlock all 19 default methods of `Enumerable[T]`?",
        options: [
          "`def next! -> Option[T]`",
          "`def each` (calling `yield item`)",
          "`def to_a -> Array[T]`",
          "`def map -> Enumerable[T]`"
        ],
        answerIndex: 1,
        explanation:
          "Implementing `def each` with `yield` unlocks `map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `min_by`, `max_by`, and more via zero-GC inline blocks."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 2.6: MODULES, `#[derive]`, `#[cfg]` & `demantoid.toml`
  // ===========================================================================
  {
    slug: "modules-attributes-projects",
    part: "bloque-2",
    number: "2.6",
    title: "Modules, `#[derive]`, `#[cfg]` & `demantoid.toml`",
    shortTitle: "Modules, Attributes & Projects",
    level: "Intermediate",
    readMinutes: 14,
    cardSummary:
      "Module hierarchy, import/as/using/pub visibility, deterministic #[derive(...)], conditional #[cfg(...)], and demantoid.toml manifests.",
    summary:
      "Organizing real Demantoid codebases: file and nested `module` namespaces, `import`/`as`/`using`/`pub` visibility, deterministic AST `#[derive(...)]` (including `no_alloc` rules), fine-grained `#[cfg(...)]` conditional compilation, and `demantoid.toml` verification gates.",
    badges: ["module", "#[derive]", "#[cfg]", "demantoid.toml"],
    sections: [
      {
        id: "modules-imports-visibility",
        title: "`module`, Nested Modules, `import`/`as`, `using` & `pub`",
        blocks: [
          {
            type: "concept",
            why: "Large codebases need predictable symbol visibility and zero-collision namespaces without heavyweight build-system ceremony.",
            when: "Whenever you split a program across files, group internal helpers, or expose a library API.",
            how: "Declare a top-level `module Name` (and optional nested `module Sub ... end` blocks), keep internals private by default, mark public APIs with `pub`, and import dependencies with `import path [as alias]`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Private by default & `pub struct`:** every `def`, `struct`, `enum`, `trait`, `type`, and `const` is module-private unless prefixed with `pub`. Marking `pub struct` exports the type and its fields follow module visibility rules while non-`pub` helpers remain internal.",
              "**Multi-file paths, collisions & cycles:** relative to `src/`, a file at `src/billing/tax.dm` is imported as `import billing.tax` (qualified by its final segment: `tax.calc(...)`). Circular module imports are rejected at compile time, and colliding final names are disambiguated with an alias (`import a.cfg as a_cfg`).",
              "**Nested `module Sub ... end`:** group platform helpers, constants, or internal submodules inside a single file and call them via `Sub.helper(...)`.",
              "**`using ExtModule`:** activates lexical `extend` methods defined inside a local or imported extension module."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Module structure, nested namespaces, `import ... as`, and `using`",
            code: "module Billing\nimport std.data.json as js\nimport std.os.time\n\nmodule TextHelpers\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\nusing TextHelpers\n\n# Module-private constant\nconst DEFAULT_TTL_SECS: Int64 = 30\n\n# Public API\npub def valid_payload?(raw: StrView) -> Bool\n  !raw.blank? && js.valid?(raw)\nend"
          }
        ]
      },
      {
        id: "deterministic-derive",
        title: "Deterministic AST `#[derive(...)]`",
        blocks: [
          {
            type: "p",
            text: "Demantoid provides **deterministic, compiler-built AST derivation** for 8 structural and serialization traits — zero proc-macro compile-time tax and 100% predictable field-order semantics:"
          },
          {
            type: "table",
            caption: "All 8 `#[derive(...)]` traits in Demantoid",
            headers: ["Derived Trait", "Generated Implementation", "`no_alloc` Safe?"],
            rows: [
              ["`Equatable`", "Field-by-field `equals?` (unlocks `==` and `!=`).", "**Yes**"],
              ["`Comparable`", "Lexicographic `compare` in declaration order (unlocks `<`, `<=`, `>`, `>=`, `sort!`).", "**Yes**"],
              ["`Hashable`", "Deterministic 64-bit FNV-1a / golden-ratio hash combining all fields.", "**Yes**"],
              ["`Default`", "Calls `.default` on every field. On `enum`s, requires marking one unit variant with `#[default]`.", "**Yes** (if fields are)"],
              ["`Clone`", "Calls `.clone` on owned fields and copies `Copy` fields.", "**Yes** (for `Copy` fields)"],
              ["`Debug`", "Generates `def inspect -> String` (`TypeName(field: val, ...)`).", "**No** (allocates `String`)"],
              ["`Serialize`", "Generates `to_value(mut arena: ValueArena) -> Int64` and `to_json -> String` for structs (via `std.data.value` & `std.data.json`).", "**No** (allocates `ValueArena`/`String`)"],
              ["`Deserialize`", "Generates `from_value(arena: ValueArena, id: Int64) -> Result[Self, String]` and `from_json(raw: StrView) -> Result[Self, String]` for structs.", "**No** (allocates `ValueArena`/`String`)"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "`#[derive(...)]` edge cases & `#[alias(...)]`",
            text: "`#[derive(...)]` fails at compile time if any field lacks the required trait. Avoid `#[derive(Default)]` on structs whose zero values would violate a struct `invariant`, and on enums remember to tag one unit variant with `#[default]`. In `no_alloc` modules, `#[derive(Debug)]` is rejected (it allocates `String`), whereas `Equatable`/`Comparable`/`Hashable`/`Default`/`Clone` are 100% safe. When deserializing, `from_json` returns `Err(...)` cleanly on malformed JSON or missing required fields. In the example below, `#[alias(\"greet_user\")]` registers zero-cost compile-time synonyms for functions or methods."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "serde_and_alias.dm — `#[derive(Serialize, Deserialize)]` JSON roundtrip & `#[alias(...)]`",
            code: "module SerdeAndAlias\nimport std.data.value\nimport std.data.json\n\n#[derive(Serialize, Deserialize)]\npub struct UserRecord\n  name: String\n  age: Int64\n  active: Bool\nend\n\n# Ruby-style function & method aliases with `#[alias(\"name1\", \"name2\")]`\n#[alias(\"greet_user\")]\ndef format_greeting(name: StrView) -> String\n  \"hello, #{name}\"\nend\n\nimpl UserRecord\n  #[alias(\"summary\", \"to_s\")]\n  pub def describe -> String\n    \"#{@name} (age=#{@age}, active=#{@active})\"\n  end\nend\n\ndef main -> Int64\n  u = UserRecord.new(name: \"Ada\".to_string, age: 36, active: true)\n  raw_json = u.to_json\n  restored = UserRecord.from_json(raw_json.as_str) or return 1\n  puts \"#{greet_user(restored.name)} | #{restored.summary} | json=#{raw_json}\"\n  0\nend"
          }
        ]
      },
      {
        id: "conditional-compilation-cfg",
        title: "Conditional Compilation with `#[cfg(...)]`",
        blocks: [
          {
            type: "p",
            text: "`#[cfg(...)]` strips non-matching code **after syntax parsing and before type checking and codegen**: inactive branches are still syntax-parsed, but are type-checked only when compiling for that target (`dm check --target ...`), so platform-specific syscalls, test-only helpers, or benchmark harnesses never leak into unrelated targets. If no `#[cfg]` branch matches the active target, calling the missing symbol fails `dm check` cleanly. You can attach `#[cfg(...)]` to **top-level items, nested module items, struct fields, enum variants, `match` arms, and statements**."
          },
          {
            type: "table",
            caption: "Supported `#[cfg(...)]` predicates and combinators",
            headers: ["Category", "Predicates / Syntax", "Notes"],
            rows: [
              ["**Operating system**", "`os = \"linux\"`, `target_os = \"macos\"`, `linux`, `macos`, `windows`, `wasm`, `unix`", "Shorthand flags (`#[cfg(windows)]`) or key-value (`#[cfg(target_os = \"linux\")]`)."],
              ["**Architecture**", "`arch = \"x86_64\"`, `target_arch = \"aarch64\"` (`arm64`, `x86`, `arm32`, `riscv64`, `wasm32`)", "Matches `--target` during cross-compilation ([Ch. 4.5](#guide/cross-compilation))."],
              ["**Target family**", "`family = \"unix\"`, `family = \"windows\"`, `family = \"wasm\"`", "Groups OS families cleanly."],
              ["**Build mode**", "`test` (`dm test` / `dm check --test`), `bench` / `bench = \"name\"` (`dm bench`), `no_alloc`", "Isolates test/bench code and `no_alloc` fallbacks."],
              ["**Boolean combinators**", "`all(p1, p2)`, `any(p1, p2)`, `not(p)`", "Arbitrarily nestable: `#[cfg(all(unix, not(macos)))]`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "config_project.dm — Nested `module`, `#[cfg(...)]`, and `#[derive(...)]`",
            code: "module ConfigProject\nimport std.prelude\n\nmodule Platform\n  #[cfg(windows)]\n  pub def path_sep -> StrView = \"\\\\\"\n\n  #[cfg(not(windows))]\n  pub def path_sep -> StrView = \"/\"\nend\n\n#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]\npub struct ServiceId\n  region: Int64\n  shard: Int64\nend\n\n#[derive(Equatable, Debug, Default, Clone)]\npub enum LogLevel =\n  #[default]\n  Info |\n  Warn |\n  Error\n\ndef main -> Int64\n  a = ServiceId.new(region: 1, shard: 2)\n  b = ServiceId.default\n  lvl = LogLevel.default\n  puts \"sep=#{Platform.path_sep} eq=#{a == b} lt=#{b < a} dbg=#{a.inspect} lvl=#{lvl.inspect}\"\n  0\nend"
          }
        ]
      },
      {
        id: "project-manifest-toml",
        title: "Project Manifest (`demantoid.toml`) & Verification Policy",
        blocks: [
          {
            type: "p",
            text: "`demantoid.toml` is **100% optional** — single `.dm` scripts run directly with `dm run file.dm` without any manifest. For multi-file projects, `dm init my_service` scaffolds a declarative `demantoid.toml` at the project root so `dm run`, `dm build`, `dm check`, `dm test`, and `dm verify` resolve the entry point (`src/main.dm`) automatically without passing paths. The `[verify]` table also lets teams enforce formal verification gates and anti-spec-gaming SHA-256 contract locks (`specs.lock`) across CI:"
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml",
            code: "[package]\nname = \"ledger_service\"\nversion = \"0.1.0\"\nedition = \"2026\"\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\""
          },
          {
            type: "callout",
            kind: "verified",
            title: "End-to-end project workflow",
            text: "Pair `demantoid.toml` with `dm check`, `dm test`, `dm verify --check-lock specs/specs.lock`, and `dm build --verified` so neither type regressions nor weakened formal contracts can slip into production (see [Ch. 0.2](#guide/install-and-tour) and [Ch. 5.2](#guide/formal-verification-2))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What is the default visibility of a `def`, `struct`, `enum`, or `const` in a Demantoid module?",
        options: [
          "Public across all files",
          "Module-private; you must prefix it with `pub` to expose it to external importers",
          "Protected (visible to subclasses)",
          "Public only when `#[cfg(test)]` is active"
        ],
        answerIndex: 1,
        explanation:
          "All declarations are module-private by default. Explicit `pub` keeps module boundaries clean and intentional."
      },
      {
        question: "Which of the following causes a compile error with `#[derive(...)]`?",
        options: [
          "`#[derive(Equatable, Comparable, Hashable)]` in a `no_alloc` module",
          "`#[derive(Default)]` on an `enum` without tagging a unit variant with `#[default]`, OR `#[derive(Debug)]` inside a `no_alloc` module",
          "`#[derive(Clone)]` on a `struct` containing a `String`",
          "`#[derive(Debug)]` on a regular heap-allocating `struct`"
        ],
        answerIndex: 1,
        explanation:
          "`#[derive(Default)]` on enums needs an explicit `#[default]` variant so the compiler never guesses, and `#[derive(Debug)]` allocates a `String` so it is forbidden in `no_alloc`."
      },
      {
        question: "Which `#[cfg(...)]` predicate matches Linux and macOS, but excludes Windows?",
        options: [
          "`#[cfg(all(unix, not(windows)))]` or `#[cfg(not(windows))]`",
          "`#[cfg(os == \"posix\")]`",
          "`#[cfg(windows == false)]`",
          "`#[cfg(unless(windows))]`"
        ],
        answerIndex: 0,
        explanation:
          "Demantoid `#[cfg(...)]` supports `unix`, `windows`, `linux`, `macos`, `wasm`, key-value predicates (`os = \"...\"`, `arch = \"...\"`, `family = \"...\"`), and boolean combinators `all(...)`, `any(...)`, and `not(...)`."
      }
    ]
  }
];
