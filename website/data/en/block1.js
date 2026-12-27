// Demantoid Documentation — Block 1: Language Fundamentals (Chapters 1.1 – 1.5)
// Loaded before website/data/en/guide.js

window.DEMANTOID_BLOCK1_EN = [
  // ===========================================================================
  // CHAPTER 1.1: SYNTAX, VARIABLES, CONSTANTS & PRIMITIVE TYPES
  // ===========================================================================
  {
    slug: "syntax-and-primitives",
    part: "bloque-1",
    number: "1.1",
    title: "Syntax, Variables, Constants & Primitive Types",
    shortTitle: "Syntax & Primitives",
    level: "Beginner",
    readMinutes: 14,
    cardSummary:
      "Lexical rules, immutable vs mut bindings, compile-time const, the complete primitive catalog (Int8..Int128, FP8/FP4), literal suffixes, bitwise XOR masks, and operator precedence.",
    summary:
      "Demantoid's lexical structure, `const` vs local bindings vs exclusive `mut` parameters, the complete primitive type catalog including 128-bit integers and OCP FP8/FP4 formats, explicit numeric conversions, bitwise operators without unary `~`, and the full 18-level Pratt operator precedence table.",
    badges: ["Primitives", "FP8 / FP4", "Bitwise", "Precedence"],
    sections: [
      {
        id: "lexical-bindings-const",
        title: "Lexical Rules, Bindings, `mut`, and Compile-Time `const`",
        blocks: [
          {
            type: "p",
            text: "Demantoid uses **newline-terminated statements** and Ruby-style `def ... end` / `if ... end` delimiters — no curly braces for blocks of statements and no mandatory semicolons (though `;` can separate multiple statements on one line). Single-line comments start with `#` and run to the end of the line."
          },
          {
            type: "p",
            text: "Variable bindings follow **Mutable Value Semantics (MVS)**: **local variables are mutable by default** (`x = 1; x += 1`, or explicitly typed `mask: UInt32 = 0xFF_u32`). Writing `mut` on a local declaration is optional and automatically stripped by `dm fix`. Function parameters, however, are **immutable borrows by default** — mutating a caller's value requires marking both the parameter and the call site with `mut` so the compiler can enforce exclusivity and emit LLVM `noalias` (see [Ch. 3.1](#guide/mvs-ownership-raii))."
          },
          {
            type: "p",
            text: "Module-level compile-time constants use `const NAME: Type = expr` (private by default; prefix with `pub const` to export). Because `const` values are evaluated at compile time, they can be used as `FixedArray[T, N]` lengths, `match` patterns, and formal verification bounds."
          },
          {
            type: "concept",
            why: "Separating local mutability from function-boundary `mut` eliminates accidental aliasing and lets LLVM emit `noalias` and `readonly` attributes without a borrow-checker lifetime syntax.",
            when: "Use `const` for fixed protocol/domain limits, plain `x = expr` for local state, and `mut x: T` on parameters whenever a function mutates caller-owned data in place.",
            how: "The parser treats newlines as statement terminators unless an expression is clearly incomplete (e.g., trailing binary operator, open `(`, `[`, `{`, or a leading `|>` pipeline on the next line)."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I reassign a variable inside `if`/`for`, change its type, or overflow a literal?",
            text: "(1) **Reassignment vs. shadowing:** writing `x = 10` inside an `if` or `for` **reassigns** the outer `x` if it already exists in an enclosing scope (a new local binding is created only if `x` was unseen). (2) **Fixed static types:** once inferred or annotated, a variable's type never changes — assigning a `String` to an `Int64` variable fails `dm check`. (3) **Compile-time `const` & out-of-range literals:** `const` requires compile-time constant expressions, and out-of-range literals like `x: UInt8 = 300` fail `dm check`."
          }
        ]
      },
      {
        id: "primitive-type-catalog",
        title: "Complete Primitive Type Catalog",
        blocks: [
          {
            type: "p",
            text: "Every primitive in Demantoid has an **exact bit width** and is `Copy` (passed in registers or on the stack with zero heap allocation). Most application code only needs five **everyday types**, while systems, binary-protocol, and AI/ML/GPU code can reach for exact-width integers, 128-bit math, and OCP FP8/FP4 formats ([Ch. 5.4](#guide/gpu-compute-and-ml))."
          },
          {
            type: "table",
            caption: "Everyday types you will use in 95% of Demantoid code",
            headers: ["Type (aliases)", "Width", "Format / Semantics", "Primary Use"],
            rows: [
              ["`Int64` (`Int`, `I64`)", "8 B", "Two's-complement signed (`-2^63 .. 2^63 - 1`)", "Default type for integer literals (`count = 42`)."],
              ["`Float64` (`Float`, `F64`)", "8 B", "IEEE 754 binary64", "Default type for floating-point literals (`pi = 3.14`)."],
              ["`Bool`", "1 B", "`true` or `false`", "Predicates (`?`), branch conditions, and logical contracts."],
              ["`Char`", "4 B", "Unicode scalar value (`U+0000 .. U+10FFFF`)", "Single characters (`'A'`, `'é'`, `'\\n'`)."],
              ["`String` / `StrView`", "24 B / 16 B", "Owned UTF-8 (23B SSO + ARC COW) / 2nd-class slice", "All text storage (`String`) and read-only text params (`StrView`, [Ch. 2.4](#guide/strings-and-views))."],
              ["`Unit` (`Void`)", "0 B", "Single value `Unit`", "Procedures returning no data and `Result[Unit, E]`."]
            ]
          },
          {
            type: "table",
            caption: "Systems, fixed-width, and ML/GPU primitive types",
            headers: ["Type (aliases)", "Width", "Range / Format", "Primary Use"],
            rows: [
              ["`Int8` (`I8`), `Int16` (`I16`), `Int32` (`I32`)", "1, 2, 4 B", "Fixed-width signed (`_i8`, `_i16`, `_i32`)", "Binary protocols, compact structs, and C ABI interop."],
              ["`Int128` (`I128`)", "16 B", "`-2^127 .. 2^127 - 1` (`_i128`)", "Overflow-free financial math, wide accumulators, and formal verification."],
              ["`UInt8` (`U8`, `Byte`) .. `UInt64` (`UInt`, `U64`)", "1, 2, 4, 8 B", "Unsigned (`0 .. 2^n - 1`)", "Bytes (`UInt8`), ports (`UInt16`), MMIO/CRC (`UInt32`), hashes/IDs (`UInt64`)."],
              ["`UInt128` (`U128`)", "16 B", "`0 .. 2^128 - 1` (`_u128`)", "Double-width `widening_mul`, UUIDs, IPv6, `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize` / `ISize`", "Ptr width (8 B on 64-bit)", "Address-width unsigned (`Size`/`USize`) or signed (`ISize`)", "Collection lengths, array indices, `FixedArray` bounds, and C `size_t` / `ptrdiff_t`."],
              ["`Float32` (`F32`)", "4 B", "IEEE 754 binary32 (`_f32`)", "DSP, graphics, SIMD `f32x4`/`f32x8`, and GPU kernels."],
              ["`Float16` (`F16`), `BFloat16` (`BF16`)", "2 B / 2 B", "LLVM `half` (`_f16`) and `bfloat` (`_bf16`)", "ML inference/training weights, HDR rendering, and `f16x8`/`bf16x8` SIMD."],
              ["`Float8E4M3` (`FP8`), `Float8E5M2`", "1 B / 1 B", "OCP FP8 (E4M3 for weights/activations, E5M2 for gradients)", "Low-precision tensor compute and quantization with `.to_f8e4m3` / `.to_f8e5m2` / `.to_f32`."],
              ["`Float4E2M1` (`FP4`), `Float4x2` (`FP4x2`)", "4-bit / 1 B packed", "OCP FP4; `Float4x2.pack(lo, hi)` packs two FP4 values into 1 byte (`.lo`, `.hi`)", "Sub-byte LLM weight packing and quantized GPU kernels."],
              ["`RawPtr` (`Ptr`)", "Ptr width", "Opaque untyped C pointer (`void *`)", "C FFI handles inside `extern_spec` and `trusted(reason: ...)` ([Ch. 4.4](#guide/c-ffi-and-audit))."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "No silent narrowing conversions",
            text: "Demantoid **never** silently truncates or sign-converts integers or floats (`u8: UInt8 = some_i64` is a compile error). Always convert explicitly with `.to_i8`..`.to_i128`, `.to_u8`..`.to_u128`, `.to_f16`, `.to_bf16`, `.to_f32`, `.to_f64`, `.to_f8e4m3`, `.to_f8e5m2`, or `.to_f4`. Inside `verified` functions, use `.to_u64_exact` / `.to_i64_exact` to statically prove no truncation occurs."
          }
        ]
      },
      {
        id: "literals-bitwise-precedence",
        title: "Literals, Bitwise Operators (No `~`), and Operator Precedence",
        blocks: [
          {
            type: "p",
            text: "Numeric literals accept `_` visual separators, four integer bases (`10_000`, `0xFF_u8`, `0b1010_u64`, `0o755`), scientific notation (`1.5e-6_f64`), and optional width suffixes (`_i8`..`_i128`, `_u8`..`_u128`, `_f16`, `_bf16`, `_f32`, `_f64`). **Bidirectional literal inference** lets unsuffixed numeric literals adopt the expected numeric type in typed bindings, assignments, binary operations, and call arguments (e.g., `energy: UInt64 = 100`, `energy -= 10`, `ratio: Float32 = 0.5`). When no expected type is present, integer literals default to `Int64` and floating-point literals default to `Float64`. Silent `Float <-> Int` coercions between typed variables are rejected at compile time."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Why Demantoid has no unary `~` operator",
            text: "In C and C++, unary `~` triggers implicit integer promotion to `int`, producing subtle sign-extension bugs on 8-bit and 16-bit masks. Demantoid omits `~` entirely: invert bits explicitly with XOR (`^`) and a width-matched mask — **`UInt8`:** `x ^ 0xFF_u8`, **`UInt16`:** `x ^ 0xFFFF_u16`, **`UInt32`:** `x ^ 0xFFFFFFFF_u32`, **`UInt64`:** `x ^ 0xFFFFFFFFFFFFFFFF_u64`. All binary bitwise operators (`&`, `|`, `^`, `<<`, `>>`) work across every integer width (8..128 bits) and are natively understood by `dm verify`."
          },
          {
            type: "table",
            caption: "Complete operator precedence table (Level 1 binds tightest, Level 18 outermost)",
            headers: ["Level", "Operators / Forms", "Assoc.", "Notes"],
            rows: [
              ["**1**", "`.f`, `.m()`, `?.`, `[i]`, `(args)`, `::`, `with { ... }`, `do ... end`, `{ ... }`", "Left", "Member access, optional chaining `?.` on `Option`, calls, indexing/slicing, functional update, and inline blocks."],
              ["**2**", "`!`, unary `-`, `try`, `take`, `mut`, prefix `..b` / `..=b` / `...b`", "Right", "`try` propagates `Err`; `take` moves ownership; **no unary `~`**."],
              ["**3**", "`*`, `/`, `%`", "Left", "Multiplicative (`/` and `%` emit `DivSafe` obligations in `verified` code)."],
              ["**4**", "`+`, `-`", "Left", "Additive (wraps to saturating ops inside `saturating do ... end`)."],
              ["**5**", "`<<`, `>>`", "Left", "Bit shifts; `<<` also appends to `mut String`."],
              ["**6 – 8**", "`&` (6), `^` (7), `|` (8)", "Left", "Bitwise AND, XOR, OR (higher than comparisons, unlike C)."],
              ["**9**", "`..`, `..=`, `...` (and postfix `a..`)", "None", "Ruby-style ranges: `..` and `..=` are inclusive `[a, b]`; `...` is exclusive `[a, b)`."],
              ["**10**", "`==`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `not in`, `!in`", "Chainable", "Chained comparisons (`0 <= x <= 8`) and membership tests."],
              ["**11 – 12**", "`&&` (11), `||` (12)", "Left", "Short-circuit boolean logic (propagates `Option` narrowing on RHS)."],
              ["**13**", "`??`", "Right", "Lazy `Option[T]` coalescing (`a ?? b ?? default`)."],
              ["**14**", "`cond ? a : b`", "Right", "Ternary conditional expression."],
              ["**15**", "`|>`", "Left", "Pipeline operator (`x |> f(1)` → `f(x, 1)`)."],
              ["**16**", "`==>`", "Right", "Logical implication (`P ==> Q`) for formal contracts."],
              ["**17**", "`or return`, `or next`, `or break`, `or do ... end`, `or expr`", "Left", "Fallback control flow on `Option` and `Result`."],
              ["**18**", "`=`, `+=`, `-=`, `*=`, `/=`, `??=`", "Right", "Assignment, compound assignment, and lazy coalescing assignment."]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "What Happens at Runtime on Overflow, Div-by-Zero, or Out-of-Range Casts?",
            text: "(1) **Integer arithmetic:** default `+`, `-`, `*` compile to native two's-complement arithmetic (and integer `/` or `%` by zero traps in hardware); when you need explicit bounds protection, use `checked_*` methods (returning `Option`), `saturating do ... end` blocks (clamping arithmetic), or `verified` functions where `dm verify` enforces `DivSafe` and overflow proof obligations. (2) **Explicit casts:** narrowing casts like `300.to_u8` or `(-5).to_u8` truncate/wrap in two's complement unless you guard bounds first (like `clamp_u8` below) or use `.to_u64_exact` in `verified` code. (3) **Bit shifts & floats:** `>>` is arithmetic (sign-extending) on signed integers and logical (zero-filling) on unsigned integers; floats follow IEEE-754 (`NaN != NaN`, `1.0 / 0.0 == Inf`)."
          },
          {
            type: "code",
            lang: "dm",
            title: "primitives_and_bits.dm — Literals, FP8/FP4x2, conversions & XOR masks",
            doctest: true,
            code: "module PrimitivesAndBits\n\nconst MAX_PORTS: Int64 = 65_535\nconst BYTE_MASK: UInt32 = 0xFF_u32\n\ndef clamp_u8(val: Int64) -> UInt8\n  if val < 0\n    0_u8\n  elsif val > 255\n    255_u8\n  else\n    val.to_u8\n  end\nend\n\ndef invert_low_byte(flags: UInt32) -> UInt32\n  # No unary `~` in Demantoid: invert with an explicit width-matched XOR mask\n  (flags ^ 0xFFFFFFFF_u32) & BYTE_MASK\nend\n\ndef main -> Int64\n  # Explicit widths & literal bases\n  dec_count: Int64 = 10_000\n  hex_byte: UInt8 = 0xAF_u8\n  bin_flags: UInt64 = 0b1010_0101_u64\n  oct_mode: UInt32 = 0o755_u32\n  wide: UInt128 = 0x1_0000_0000_0000_0000_u128\n\n  # Floating-point + half-precision + OCP FP8/FP4\n  pi: Float64 = 3.1415926535_f64\n  half_val: Float16 = 1.5_f16\n  bf_val: BFloat16 = 2.0_bf16\n  fp8: Float8E4M3 = 1.5_f32.to_f8e4m3\n  packed: Float4x2 = Float4x2.pack(1.0_f32.to_f4, 2.0_f32.to_f4)\n\n  # Explicit conversions (no silent narrowing)\n  clamped = clamp_u8(300)\n  inverted = invert_low_byte(0x0F_u32)\n  total_f64 = pi + half_val.to_f64 + bf_val.to_f64 + fp8.to_f64 + packed.lo.to_f64\n\n  puts \"max=#{MAX_PORTS} dec=#{dec_count} hex=#{hex_byte} bin=#{bin_flags} oct=#{oct_mode}\"\n  puts \"wide=#{wide} clamped=#{clamped} inv=#{inverted} sum=#{total_f64}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "How do you invert all 32 bits of `flags: UInt32` in Demantoid?",
        options: [
          "`~flags`",
          "`!flags`",
          "`flags ^ 0xFFFFFFFF_u32`",
          "`flags.not()`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid intentionally omits unary `~` to prevent silent integer-promotion bugs. Always invert bits with XOR (`^`) against a width-matched mask such as `0xFFFFFFFF_u32`."
      },
      {
        question: "What happens if you assign an `Int64` variable directly to a `UInt8` variable (`b: UInt8 = n`)?",
        options: [
          "It silently truncates to the low 8 bits",
          "It compiles to a runtime panic if `n > 255`",
          "It fails at compile time because Demantoid forbids silent narrowing conversions",
          "It widens `b` automatically to `Int64`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid forbids silent narrowing and sign conversions. You must convert explicitly (e.g., `n.to_u8` after range-checking, or `.to_u64_exact` in verified code)."
      },
      {
        question: "What is the default inferred type of `n = 10_000` and `x = 3.14`?",
        options: [
          "`Int32` and `Float32`",
          "`Int64` and `Float64`",
          "`USize` and `Float64`",
          "Explicit suffixes are mandatory on every literal"
        ],
        answerIndex: 1,
        explanation:
          "Unannotated integer literals default to `Int64` and unannotated floating-point literals default to `Float64`."
      },
      {
        question: "How does `Float4x2` store OCP 4-bit floating-point values?",
        options: [
          "As two heap-allocated `Float32` objects",
          "As two `Float4E2M1` values packed into a single byte, constructed via `Float4x2.pack(lo, hi)` and read via `.lo` / `.hi`",
          "As a 16-byte SIMD vector",
          "It is only valid inside `unsafe` C FFI blocks"
        ],
        answerIndex: 1,
        explanation:
          "`Float4x2` packs two 4-bit OCP `Float4E2M1` scalars into 1 byte (`Float4x2.pack(lo, hi)`), exposing `.lo` and `.hi` for sub-byte ML weight storage."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 1.2: CONTROL FLOW, RUBY RANGES & PATTERN MATCHING
  // ===========================================================================
  {
    slug: "control-flow-and-matching",
    part: "bloque-1",
    number: "1.2",
    title: "Control Flow, Ruby Ranges & Pattern Matching",
    shortTitle: "Control Flow & Match",
    level: "Beginner",
    readMinutes: 16,
    cardSummary:
      "Expression-oriented if/elsif/unless, postfix guards, if v = opt, chained comparisons, Ruby-style .. vs ... ranges, for-in / mask.ones loops, and exhaustive match/case.",
    summary:
      "Expression-oriented branching (`if`/`elsif`/`else`, `unless`, ternary, postfix guards, `if v = opt`), chained comparisons (`0 <= x <= 8`), `in`/`not in`/`!in`, Ruby-style ranges (`..` inclusive vs `...` exclusive) across the entire language, `while`/`for`/`mask.ones`, and exhaustive `match`/`case` with real compiler diagnostics.",
    badges: ["Ruby Ranges", "Pattern Match", "Chained Cmp", "mask.ones"],
    sections: [
      {
        id: "conditionals-and-guards",
        title: "Conditionals, Postfix Guards, `if v = opt` & Comparisons",
        blocks: [
          {
            type: "p",
            text: "In Demantoid, `if ... elsif ... else ... end` and `match`/`case` are **expressions** that yield the value of their last expression, eliminating temporary mutable variables just to initialize a value. For single-line guard clauses, postfix `if` and `unless` attach to `return`, `break`, `next`, or any statement (`return 0 if n == 0`, `next unless valid`)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`if v = opt` / `if Some(x) = opt` / `if Ok(v) = res` binding conditions:** unwraps `Option[T]` (`T?`), `Result[T, E]`, or enum variants directly into scoped bindings inside the `if` branch without a separate `match`.",
              "**Ternary operator:** `cond ? then_expr : else_expr` for concise inline expressions.",
              "**Chained comparisons:** `0 <= x <= 8` and `100 <= code <= 599` desugar directly to `(lo <= x) && (x <= hi)` without evaluating `x` twice.",
              "**Membership operators:** `x in 0..9`, `port not in (3306, 5432)`, `port !in 0..1023`, `\"bar\" in \"foobar\"`, and `key in map`."
            ]
          },
          {
            type: "concept",
            why: "Postfix guards (`return ... if`, `next unless`) and chained comparisons keep the happy path at the left margin and make range bounds read like mathematics.",
            when: "Use postfix guards for preconditions and loop filtering; use `if v = opt` when you want to bind the inner value of an `Option[T]` and also handle the `else` branch.",
            how: "Both `if` and `match` require all branches to produce compatible types when used as a value expression; `unless` is the exact negation of `if` (no `elsif` allowed with `unless`)."
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I put a number or `String` in an `if`, or write `if` without `else`?",
            text: "Demantoid has **no implicit truthiness** (unlike Ruby or JS): `if` and `unless` require a strict `Bool` (`if count` or `if name` fail `dm check`; write `if count != 0` or `if !name.empty?`). The only exception is `if v = opt`, which unwraps `Option[T]` with `v` scoped strictly to the `if` branch. An `if` without `else` evaluates to `Unit` (usable only as a statement), and `unless` cannot have `elsif`."
          }
        ]
      },
      {
        id: "ruby-style-ranges",
        title: "Ruby-Style Ranges Everywhere (`..`, `..=`, `...`)",
        blocks: [
          {
            type: "p",
            text: "Unlike Rust (where `..` is exclusive), Demantoid follows **Ruby's range convention consistently everywhere** — in `for` loops, `in` membership tests, `match`/`case` arms, string/array slicing, and formal `forall` quantifiers:"
          },
          {
            type: "table",
            caption: "All range forms in Demantoid",
            headers: ["Syntax", "Interval", "Semantics", "Canonical Examples"],
            rows: [
              ["`a..b`", "`[a, b]`", "**Inclusive** — includes both `a` and `b`", "`for i in 1..5`, `x in 0..100`, `when 400..499`"],
              ["`a..=b`", "`[a, b]`", "**Explicitly inclusive** synonym for `a..b`", "`when 500..=599`, `s[0..=3]`"],
              ["`a...b`", "`[a, b)`", "**Exclusive / half-open** — includes `a`, excludes `b`", "`for i in 0...arr.size`, `when 300...400`, `forall k in 0...i:`"],
              ["`a..`", "`[a, ∞)`", "Right-open slice from `a` to the end", "`text[4..]`, `arr[1..]`"],
              ["`..b` / `..=b`", "`(-∞, b]`", "Left-open slice up to and including `b`", "`arr[..2]`"],
              ["`...b`", "`(-∞, b)`", "Left-open slice of the first `b` elements", "`word[...3]`"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Critical habit for Rust/Python/C++ developers: `0...n` for half-open bounds",
            text: "Because `0..n` **includes `n`**, indexing `arr[i]` inside `for i in 0..arr.size` is an out-of-bounds bug on the final iteration! Always write `for i in 0...arr.size` for index loops, `s[a...b]` for half-open slices, and `forall k in 0...i:` for loop prefix invariants in `dm verify` ([Ch. 5.1](#guide/formal-verification-1))."
          }
        ]
      },
      {
        id: "loops-and-iteration",
        title: "`while`, `for pat in iter`, `mask.ones`, `break` & `next`",
        blocks: [
          {
            type: "p",
            text: "Demantoid provides `while cond ... end` and pattern-binding **`while Some(x) = expr ... end`** (and `while Ok(v) = expr ... end`) for condition-driven loops, plus `for pat in iterable ... end` for zero-overhead iteration over ranges, `Array[T]`, `FixedArray[T, N]`, `StrView`/`Bytes`, `Map[K, V]` (`for (k, v) in map`), and any type implementing `Iterator[T]` or `Enumerable[T]` ([Ch. 2.5](#guide/generics-traits-extend)). Inside any loop, `break` exits the loop and `next` advances to the next iteration."
          },
          {
            type: "p",
            text: "For bitboard and bitmask algorithms, `for bit in mask.ones ... end` iterates over the 0-based index of every set bit in a `UInt64` (or `UInt32`) mask, lowering directly to a zero-allocation **`TZCNT` + `BLSR`** (`mask &= mask - 1`) hardware loop."
          },
          {
            type: "callout",
            kind: "info",
            title: "Edge cases in ranges, indexing, and loops",
            text: "(1) **Empty or reversed ranges:** `for i in 5..1` and `for i in 0...0` execute **0 iterations** cleanly. (2) **Out-of-bounds indexing:** `arr[99]` **traps at runtime**; use `arr.get(idx)` for a safe `Option[T]`. (3) **String slicing:** `s[a...b]` indexes **bytes (`UInt8`)**, not Unicode code points — see [Ch. 2.4](#guide/strings-and-views) for safe UTF-8 handling. (4) **Infinite & nested loops:** `while true ... end` expresses open-ended loops, and `break`/`next` always affect the innermost loop."
          }
        ]
      },
      {
        id: "exhaustive-matching",
        title: "Exhaustive `match` / `case` & Pattern Matching",
        blocks: [
          {
            type: "p",
            text: "`match` and `case` are synonymous keywords introducing pattern matching with `when <pattern> then <expr>` arms (or multi-line bodies). The type checker enforces **compile-time exhaustiveness** on enums, `Option`, `Result`, and `Bool`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Literals & negative literals:** `when 0`, `when -1`, `when \"-i\"`, `when true`.",
              "**Or-patterns:** `when 4, 6, 9, 11 then 30` or `when \"-i\", \"--ignore-case\"`.",
              "**Range patterns:** `when 0..9`, `when 10...20`, `when 500..=599`.",
              "**Tuples & ADTs:** `when (0, y)`, `when Some(v)`, `when Ok(val)`, `when HttpStatus::Redirect(loc)`.",
              "**Wildcard:** `when _` matches any remaining case."
            ]
          },
          {
            type: "compare",
            leftTitle: "incomplete_match.dm (missing variant)",
            leftLang: "dm",
            leftCode: "enum HttpStatus = Ok(Int64) | Redirect(StrView) | ServerErr\n\ndef summary(st: HttpStatus) -> StrView\n  match st\n  when HttpStatus::Ok(_)       then \"ok\"\n  when HttpStatus::Redirect(_) then \"redirect\"\n  end\nend",
            rightTitle: "Real `dm check` exhaustiveness error",
            rightLang: "text",
            rightCode: "$ dm check incomplete_match.dm\nerror: non-exhaustive `match` on enum `HttpStatus`: missing variant(s) ServerErr\n  --> incomplete_match.dm:4:3\n   |\n  4|   match st\n   |   ^^^^^^^"
          },
          {
            type: "callout",
            kind: "info",
            title: "What if arms overlap, use guards, or match on `Int64`/`String`?",
            text: "(1) **Order & zero fallthrough:** arms are tested top-to-bottom and the **first match wins** with zero fallthrough. (2) **Guarded arms:** a guarded arm (`when x if x > 0`) does not count as exhaustive without a fallback arm. (3) **Qualified constructors:** `Some`, `None`, `Ok`, and `Err` live in the global prelude (unqualified), while custom enums use `Type::Variant`. (4) **Open types:** matching on `Int64` or `String` always requires a `when _` catch-all arm."
          },
          {
            type: "p",
            text: "The following program ties these constructs together (note: `Int64?` on `first_positive` is shorthand for `Option[Int64]`, covered in depth in [Ch. 2.3](#guide/error-handling)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "control_flow_tour.dm — Guards, Ruby ranges & slicing, while Some, tuple match & mask.ones",
            doctest: true,
            code: "module ControlFlowTour\n\nimport std.prelude\nimport std.col.map\n\nenum HttpStatus = Ok(Int64) | Redirect(StrView) | ClientErr(Int64) | ServerErr\n\ndef classify_code(code: Int64) -> StrView\n  return \"invalid\" unless 100 <= code <= 599\n  case code\n  when 200, 201, 204 then \"success\"\n  when 300...400     then \"redirect\"\n  when 400..499      then \"client_error\"\n  when 500..=599     then \"server_error\"\n  when _             then \"other\"\n  end\nend\n\n# Tuple patterns + multi-line `when` arms\ndef quadrant(pt: (Int64, Int64)) -> StrView\n  match pt\n  when (0, 0)\n    \"origin\"\n  when (0, _)\n    \"y-axis\"\n  when (_, 0)\n    \"x-axis\"\n  when (x, y)\n    (x > 0 && y > 0) ? \"Q1\" : \"other\"\n  end\nend\n\ndef describe_status(st: HttpStatus) -> String\n  match st\n  when HttpStatus::Ok(bytes)       then \"200 OK (#{bytes}B)\"\n  when HttpStatus::Redirect(loc)   then \"302 -> #{loc}\"\n  when HttpStatus::ClientErr(code) then \"4xx (#{code})\"\n  when HttpStatus::ServerErr       then \"500 Internal Error\"\n  end\nend\n\ndef first_positive(nums: Array[Int64]) -> Int64?\n  for n in nums\n    next if n <= 0\n    return Some(n)\n  end\n  None\nend\n\ndef main -> Int64\n  # 1. `if v = opt` binding condition & chained comparisons\n  opt = first_positive([-3, 0, 7, 12])\n  found = if v = opt\n    v * 10\n  else\n    -1\n  end\n\n  # 2. Ruby-style ranges & half-open slicing (`0...3`, `text[4..]`)\n  inc_sum = 0\n  for i in 1..5\n    inc_sum += i\n  end\n\n  items = [10, 20, 30, 40]\n  exc_sum = 0\n  for idx in 0...items.size\n    exc_sum += items[idx]\n  end\n  text = \"GET /health\"\n  verb = text[0...3]\n  path = text[4..]\n\n  # 3. `while Some(x) =` pattern-binding loop\n  stack = [10, 20, 30]\n  popped_sum = 0\n  while Some(x) = stack.pop!\n    popped_sum += x\n  end\n\n  # 4. Membership `in` / `not in` / `!in`\n  port = 8080\n  safe = (port in 1024..65_535) && (port not in (3306, 5432)) && (port !in 0..1023)\n\n  # 5. `for (k, v) in map` & `for bit in mask.ones` (TZCNT + BLSR)\n  scores = { \"ada\" => 95, \"linus\" => 90 }\n  map_total = 0\n  for (name, pts) in scores\n    map_total += pts if name != \"\"\n  end\n\n  mask: UInt64 = 0b10110_u64\n  bit_sum: UInt64 = 0_u64\n  for bit in mask.ones\n    bit_sum += bit\n  end\n\n  puts \"found=#{found} inc=#{inc_sum} exc=#{exc_sum} slice=#{verb}:#{path} popped=#{popped_sum}\"\n  puts \"safe=#{safe} quad=#{quadrant((3, 4))} map=#{map_total} bits=#{bit_sum} cls=#{classify_code(302)} #{describe_status(HttpStatus::Ok(512))}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which loop safely iterates over every valid index of `items: Array[Int64]`?",
        options: [
          "`for i in 0..items.size`",
          "`for i in 0..=items.size`",
          "`for i in 0...items.size`",
          "`for i in 1...items.size`"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid uses Ruby-style ranges: `0...items.size` is half-open `[0, items.size)`, whereas `0..items.size` includes `items.size`."
      },
      {
        question: "What does `for bit in mask.ones` compile down to on modern x86_64/ARM64 CPUs?",
        options: [
          "A heap-allocated `Array[UInt64]` of bit positions",
          "A 64-iteration loop checking every bit one by one",
          "A zero-allocation `TZCNT` + `BLSR` loop visiting only set bits",
          "A runtime reflection call"
        ],
        answerIndex: 2,
        explanation:
          "`mask.ones` lowers directly to a zero-allocation trailing-zero-count (`TZCNT`) and clear-lowest-set-bit (`BLSR`) loop."
      },
      {
        question: "What does `if v = opt` do when `opt` has type `Int64?`?",
        options: [
          "Assigns `opt` to `v` even if `opt` is `None`",
          "Enters the `if` branch only when `opt` is `Some(x)`, binding `v: Int64` to `x`",
          "Fails to compile because assignment is not allowed in `if`",
          "Compares `v` to `opt` for equality"
        ],
        answerIndex: 1,
        explanation:
          "`if v = opt` is a pattern-binding condition on `Option[T]` that unwraps `Some(x)` into `v: T` inside the `then` branch."
      },
      {
        question: "What happens if a `match` on an `enum` omits one of its variants and has no `when _` arm?",
        options: [
          "It returns `nil` at runtime",
          "It panics only if that variant is encountered",
          "`dm check` rejects it at compile time with a non-exhaustive `match` error listing the missing variant(s)",
          "It silently falls through to the last arm"
        ],
        answerIndex: 2,
        explanation:
          "Demantoid statically enforces exhaustiveness on `enum`, `Option`, `Result`, and `Bool` matches during `dm check`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 1.3: FUNCTIONS, PARAMETERS & RUBY+TS ERGONOMICS
  // ===========================================================================
  {
    slug: "functions-and-ergonomics",
    part: "bloque-1",
    number: "1.3",
    title: "Functions, Parameters & Ruby+TS Ergonomics",
    shortTitle: "Functions & Ergonomics",
    level: "Beginner",
    readMinutes: 14,
    cardSummary:
      "def...end and = shorthand, parenless calls, defaults, named args & punning, tuple/struct destructuring, parallel swap, array spread, map literals, |>, and ?/! naming conventions.",
    summary:
      "Function declarations (`def ... end` and `=` expression shorthand), general parenless calls, default and named arguments with field punning, tuple and struct destructuring, parallel multi-assignment and swap, array spread (`[...a, x, ...b]`), map literals, the `|>` pipeline operator, and `?`/`!` naming semantics.",
    badges: ["Ruby + TS", "Destructuring", "Pipelines |>", "Named Args"],
    sections: [
      {
        id: "definitions-and-calls",
        title: "Function Definitions, Shorthand `=`, Parenless Calls & Conventions",
        blocks: [
          {
            type: "p",
            text: "Functions use `def name(param: Type, ...) -> RetType ... end` and implicitly return their final expression (omit `-> RetType` for `Unit`). Single-expression helpers support the concise `=` shorthand: `def double(x: Int64) -> Int64 = x * 2`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**General parenless calls:** statements like `puts \"hi\"` or `log_metric \"latency\", 42` omit parentheses cleanly while keeping nested calls unambiguous.",
              "**Default parameters & named arguments:** `def format_addr(host: StrView, port: Int64 = 8080, tls: Bool = false)` can be called positionally, partially (`format_addr(\"api\", tls: true)`), or fully named (`format_addr(host: \"db\", port: 5432)`).",
              "**Named argument & field punning:** when a local variable shares the parameter or field name, write `Endpoint.new(host:, port:, tls: false)` instead of `host: host, port: port`.",
              "**Semantic `?` and `!` suffixes:** `?` is reserved strictly for boolean predicates (`empty?`, `valid_port?`, `contains?`) — **never** error propagation (`Result` uses prefix `try`, see [Ch. 2.3](#guide/error-handling)). `!` marks in-place mutators (`push!`, `sort!`, `push_clamped!`) paired with `mut`."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I omit `-> RetType`, overload a name, or call before declaring?",
            text: "(1) **Default `Unit` return:** omitting `-> RetType` defaults to `-> Unit`; returning a non-`Unit` value fails `dm check`. (2) **No ad-hoc overloading:** two `def`s in the same module cannot share a name with different signatures (use distinct names, default arguments, or traits in [Ch. 2.5](#guide/generics-traits-extend)). (3) **Forward references & recursion:** both work in any declaration order within a module. (4) **Fresh defaults:** default parameter expressions are evaluated fresh on every call (never shared mutable defaults like Python). (5) **Parentheses:** paren-free calls work on statements and zero-arg getters (`xs.size`); use parentheses inside nested expressions."
          }
        ]
      },
      {
        id: "destructuring-spread-maps",
        title: "Destructuring, Parallel Assignment, Spread & Map Literals",
        blocks: [
          {
            type: "p",
            text: "Demantoid blends TypeScript's structural ergonomics with Ruby's collection literals — all statically typed and compiled to direct stack/register moves:"
          },
          {
            type: "table",
            caption: "Everyday data ergonomics in Demantoid",
            headers: ["Feature", "Syntax", "Semantics"],
            rows: [
              ["**Tuple destructuring**", "`lo, hi = min_max(42, 7)` or `(lo, hi) = min_max(42, 7)`", "Unpacks positional tuple fields into local bindings."],
              ["**Struct destructuring**", "`{ host, port } = ep` or `{ host: h, port: p } = ep`", "Extracts named fields (with optional local renaming) without boilerplate."],
              ["**Functional struct update**", "`prod = ep with { tls: true }`", "Produces a new struct copying/cloning untouched fields safely."],
              ["**Parallel assignment & swap**", "`a, b = b, a` · `f0, f1 = f1, f0 + f1`", "Evaluates the entire RHS before writing LHS — swap without a temp variable."],
              ["**Array spread**", "`merged = [...left, 3, ...right]`", "Splices array elements flat into a new `Array[T]` literal."],
              ["**Map literals**", "`codes = { \"ok\" => 200, \"not_found\" => 404 }`", "Constructs a typed `Map[K, V]` (`std.col.map`) with `=>` pairs."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Key details when destructuring and building collections",
            text: "(1) **Partial destructuring & ignoring values:** use `_` to discard tuple elements (`lo, _ = min_max(42, 7)`), and in structs simply list only the fields you need (`{ host } = ep`). (2) **Empty array `[]`:** an unconstrained empty literal needs a type annotation (`xs: Array[Int64] = []`). (3) **Map literals:** `{ \"k\" => v }` requires `import std.col.map` in the module."
          }
        ]
      },
      {
        id: "pipelines-and-composition",
        title: "Pipelines with `|>` & Idiomatic Composition",
        blocks: [
          {
            type: "p",
            text: "The left-associative pipeline operator `|>` injects the left-hand value as the **first argument** of the right-hand call (`x |> f |> g(10)` desugars to `g(f(x), 10)`). Newlines are allowed before `|>`, making multi-stage transformations read top-to-bottom."
          },
          {
            type: "tabs",
            title: "Three ways to express the same data transformation",
            tabs: [
              {
                label: "Pipeline |> (Idiomatic)",
                lang: "dm",
                intro: "Reads left-to-right / top-to-bottom with zero intermediate names.",
                code: "result = raw_value\n  |> double\n  |> add_offset(12)"
              },
              {
                label: "Nested Calls",
                lang: "dm",
                intro: "Reads inside-out; harder to scan as stages grow.",
                code: "result = add_offset(double(raw_value), 12)"
              },
              {
                label: "Step Bindings",
                lang: "dm",
                intro: "Useful when you need to inspect or log intermediate values.",
                code: "doubled = double(raw_value)\nresult = add_offset(doubled, 12)"
              }
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I need to pass the value to a later argument or combine `|>` with `try`?",
            text: "`|>` always injects the left-hand result as the **first argument** of the next call. When a function expects the value in another position, or when an intermediate step returns a `Result` needing `try`, bind an intermediate variable or extract a tiny `def ... =` helper."
          },
          {
            type: "code",
            lang: "dm",
            title: "functions_ergonomics.dm — Complete ergonomics showcase",
            doctest: true,
            code: "module FunctionsErgonomics\n\nimport std.prelude\nimport std.col.map\n\nstruct Endpoint\n  host: String\n  port: Int64\n  tls: Bool\nend\n\n# Expression shorthand & `?` predicate convention\ndef double(x: Int64) -> Int64 = x * 2\ndef add_offset(x: Int64, offset: Int64) -> Int64 = x + offset\ndef valid_port?(p: Int64) -> Bool = 1 <= p <= 65_535\n\n# Default parameters + named arguments\ndef format_addr(host: StrView, port: Int64 = 8080, tls: Bool = false) -> String\n  scheme = tls ? \"https\" : \"http\"\n  \"#{scheme}://#{host}:#{port}\"\nend\n\n# `!` mutator convention with exclusive `mut`\ndef push_clamped!(mut out: Array[Int64], val: Int64, lo: Int64, hi: Int64)\n  clamped = val < lo ? lo : (val > hi ? hi : val)\n  out.push!(clamped)\nend\n\ndef min_max(a: Int64, b: Int64) -> (Int64, Int64)\n  a <= b ? (a, b) : (b, a)\nend\n\ndef main -> Int64\n  # Parenless calls, default args, named args\n  puts format_addr(\"localhost\")\n  puts format_addr(\"api.local\", tls: true)\n\n  # Named arg punning, `with` functional update, struct destructuring\n  host = \"db.internal\"\n  port = 5432\n  ep = Endpoint.new(host:, port:, tls: false)\n  prod = ep with { tls: true }\n  { host: h, port: p, tls: secure } = prod\n\n  # Tuple destructuring & parallel swap\n  lo, hi = min_max(42, 7)\n  a, b = 10, 20\n  a, b = b, a\n\n  # Array spread & map literal\n  left = [1, 2]\n  right = [4, 5]\n  mut merged = [...left, 3, ...right]\n  push_clamped!(mut merged, 99, 0, 10)\n  status_codes = { \"ok\" => 200, \"not_found\" => 404 }\n\n  # Pipeline operator `|>`\n  piped = 15 |> double |> add_offset(12)\n\n  puts \"#{h}:#{p} tls=#{secure} valid=#{valid_port?(p)} range=#{lo}..#{hi} swap=#{a},#{b}\"\n  puts \"merged=#{merged.size} codes=#{status_codes.size} piped=#{piped}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What does `15 |> double |> add_offset(12)` desugar to?",
        options: [
          "`add_offset(12, double(15))`",
          "`add_offset(double(15), 12)`",
          "`double(add_offset(15, 12))`",
          "A syntax error because `add_offset` takes two arguments"
        ],
        answerIndex: 1,
        explanation:
          "The pipeline operator `|>` always inserts the left-hand expression as the **first** argument of the right-hand call."
      },
      {
        question: "What is the exact role of the `?` suffix on a Demantoid identifier like `valid_port?`?",
        options: [
          "Postfix error propagation for `Result`",
          "Marks an `Option`-returning function",
          "Boolean predicate naming convention (error propagation uses prefix `try`)",
          "Marks a function as `no_alloc`"
        ],
        answerIndex: 2,
        explanation:
          "In Demantoid, `?` is purely a boolean predicate identifier suffix (following Ruby). Error propagation uses the prefix `try` keyword."
      },
      {
        question: "What does `Endpoint.new(host:, port:, tls: false)` mean?",
        options: [
          "Passes `None` for `host` and `port`",
          "Field/argument punning shorthand for `Endpoint.new(host: host, port: port, tls: false)`",
          "Declares two new uninitialized variables",
          "Only works inside `match` arms"
        ],
        answerIndex: 1,
        explanation:
          "Named argument punning (`host:`) binds the named parameter `host` to the in-scope local variable of the same name."
      },
      {
        question: "How does `a, b = b, a` behave in Demantoid?",
        options: [
          "Sets both `a` and `b` to `b`'s original value",
          "Evaluates the entire right-hand side first and swaps `a` and `b` cleanly with no temporary variable",
          "Requires `mut` on both sides",
          "Only works on `Int64` variables"
        ],
        answerIndex: 1,
        explanation:
          "Parallel multi-assignment evaluates all RHS expressions before assigning to the LHS targets, making `a, b = b, a` an atomic value swap."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 1.4: ZERO-GC BLOCKS, YIELD, IT & LAMBDAS
  // ===========================================================================
  {
    slug: "blocks-and-lambdas",
    part: "bloque-1",
    number: "1.4",
    title: "Zero-GC Blocks, `yield`, `it` & Lambdas",
    shortTitle: "Blocks & Lambdas",
    level: "Intermediate",
    readMinutes: 15,
    cardSummary:
      "Non-escaping inline blocks (do |x|, { |x| }, it, &:method), yield, zero-GC compilation vs closures, non-local break/next/return/try, and first-class Fn(A, B) -> R lambdas.",
    summary:
      "How Demantoid's compile-time inlined blocks (`do |x| ... end`, `{ |x| ... }`, `it`, `&:method`) and `yield` deliver Ruby's ergonomics with zero heap allocation, real non-local `break`/`next`/`return`/`try`, and when to use first-class non-capturing `Fn(A, B) -> R` function values instead.",
    badges: ["Zero-GC Blocks", "yield", "it & &:sym", "Fn(...)"],
    sections: [
      {
        id: "inline-blocks-and-yield",
        title: "Inline Blocks (`do |x|`, `{ |x| }`, `it`, `&:method`) & `yield`",
        blocks: [
          {
            type: "p",
            text: "Demantoid distinguishes two fundamentally different constructs that most languages conflate: **non-escaping inline blocks** (for iteration, transformations, and scoped resource helpers) and **first-class `Fn(...)` function values** (for storing callbacks in structs or tables)."
          },
          {
            type: "table",
            caption: "The four inline block forms and custom `yield` iterators",
            headers: ["Form", "Example", "When to use it"],
            rows: [
              ["**`do |x| ... end`**", "`each_multiple(30, 4) do |m| ... end`", "Multi-line bodies, mutating local state, or `break`/`next`/`return`/`try`."],
              ["**`{ |x| ... }`**", "`nums.select { |x| x % 2 == 0 }`", "Single-line inline filters, maps, and predicates."],
              ["**Implicit `it`**", "`evens.map { it * 3 }`", "Single-parameter blocks where naming `|x|` adds noise."],
              ["**Symbol-to-proc `&:method`**", "`words.map(&:size)` · `users.select(&:active?)`", "Delegating directly to a zero-arg method (including `?` or `!`)."],
              ["**Custom `yield`**", "`def each_multiple(limit, step) ... yield i ... end`", "Writing zero-cost higher-order iterators and `Enumerable[T]` methods."]
            ]
          },
          {
            type: "concept",
            why: "In Ruby, JS, and Go, passing a closure to `.map` or `.each` typically allocates a closure environment on the heap (unless escape analysis gets lucky) and breaks `return`/`break` across the boundary.",
            when: "Reach for inline blocks (`do |x|`, `{ ... }`, `it`, `&:method`) for 95% of higher-order code: collection pipelines, custom iterators, and RAII-scoped helpers.",
            how: "Every `yield` call site is **monomorphized and inlined at compile time**. The block runs directly in the caller's stack frame, mutates caller locals directly, and works inside `no_alloc` modules."
          }
        ]
      },
      {
        id: "zero-gc-control-flow",
        title: "Zero-GC Semantics & Natural `break`, `next`, `return`, `try`",
        blocks: [
          {
            type: "p",
            text: "Because an inline block never escapes its caller's stack frame, control-flow keywords inside a block behave **the way your intuition expects** — with deterministic RAII `Drop` and `defer` execution guaranteed along every exit path:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`next`:** skips the remainder of the current block invocation and continues the yielding loop.",
              "**`break`:** immediately terminates the yielding loop and resumes after the block call.",
              "**`return val`:** performs a real **non-local return** from the enclosing function (running all pending `defer` and `Drop` destructors cleanly).",
              "**`try expr`:** propagates `Err(e)` straight out of the enclosing `Result`-returning function without boxing or re-wrapping."
            ]
          },
          {
            type: "table",
            caption: "Inline blocks vs. scoped capturing lambdas vs. first-class `Fn(...)` function values",
            headers: ["Property", "Inline Block (`do |x|`, `{ ... }`, `yield`)", "Scoped Read-Only Capturing Lambda (`nums.filter(|x| x > t)`)", "First-Class `Fn(A, B) -> R`"],
            rows: [
              ["**Heap allocation**", "0 bytes (inlined at compile time)", "0 bytes (inlined on caller's stack frame)", "0 bytes (plain function pointer)"],
              ["**Capture outer locals?**", "Yes — read & mutate directly on caller's stack", "Yes — **read-only** capture in non-escaping iterator methods", "No — strictly non-capturing (`T0012` error on capture)"],
              ["**Can store in `struct` or `Array`?**", "No (non-escaping)", "No (non-escaping)", "Yes (`handler: Fn(Int64) -> Int64`)"],
              ["**`break` / `next` / non-local `return` / `try`**", "Supported natively", "Expression body only", "N/A (independent function body)"],
              ["**`no_alloc` compatible?**", "Yes", "Yes", "Yes"]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I omit the block on a yielding `def`, nest `it`, or `break` in nested loops?",
            text: "(1) **Mandatory block & no recursion:** calling a `yield`ing `def` without a block is a compile error; because `yield` is statically inlined, yielding functions cannot recurse. (2) **Capturing the block's value:** capture the value returned by the block via `res = yield x`. (3) **Nested `it`:** inner `it` shadows outer `it` — prefer explicit `do |x|` parameters when nesting. (4) **Scope of `break`/`next`:** inside an inline block, `break` and `next` exit or continue only that innermost yielding call (not an outer `for`)."
          }
        ]
      },
      {
        id: "typed-lambdas-and-fn",
        title: "Typed Lambdas `|x: T| expr` & First-Class `Fn(A, B) -> R`",
        blocks: [
          {
            type: "p",
            text: "When you genuinely need a **storable function value** — for dispatch tables, router structs (`handler: Fn(Int64) -> Int64`), or comparator arguments — use the `Fn(Arg1, Arg2) -> Ret` type. You can pass either a named `def` (`combine(6, 7, multiply)`), an explicitly typed lambda (`|x: Int64, y: Int64| x + y`), or a context-inferred lambda (`|x, y| x - y`)."
          },
          {
            type: "p",
            text: "When a lambda is passed directly to a **non-escaping collection/iterator method** (`filter`, `select`, `reject`, `map`, `each`, `find`, `any?`, `all?`, `reduce`, `sort_by`), Demantoid inlines it on the caller's stack frame with **zero-heap read-only scoped captures** — so `nums.filter(|x| x > threshold)` and `nums.map(|x| x + offset)` work directly without GC or heap closures. By contrast, escaping **`Fn(...)` values** stored in structs or returned from functions are strictly **non-capturing function pointers**; attempting to capture an outer local variable in an escaping `Fn(...)` lambda is rejected statically by `dm check`:"
          },
          {
            type: "compare",
            leftTitle: "capturing_fn.dm (illegal capture in Fn)",
            leftLang: "dm",
            leftCode: "def apply(f: Fn(Int64) -> Int64, x: Int64) -> Int64 = f(x)\n\ndef main -> Int64\n  offset = 10\n  apply(|x| x + offset, 5)\nend",
            rightTitle: "Real `dm check` diagnostic",
            rightLang: "text",
            rightCode: "$ dm check capturing_fn.dm\nerror: cannot capture local variable `offset` in non-capturing `Fn` lambda\n  --> capturing_fn.dm:5:17\n   |\n  5|   apply(|x| x + offset, 5)\n   |                 ^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "What if I DO need a stateful callback in a `struct` or `Array`?",
            text: "You have two clean zero-GC patterns: (1) store the context fields in a `struct` alongside a non-capturing `Fn(Ctx, Arg) -> Ret` pointer (e.g. a `struct Scaler` with fields `factor: Int64` and `apply: Fn(Int64, Int64) -> Int64`), or (2) define a `trait` and implement it on a `struct` owning the state ([Ch. 2.5](#guide/generics-traits-extend)). Also keep in mind the iterator syntax distinction: an **inline block** `{ |x| sum += x }` allows **mutable capture**, whereas a **parenthesized lambda** `(|x| x > threshold)` allows **read-only capture** only."
          },
          {
            type: "code",
            lang: "dm",
            title: "blocks_and_lambdas.dm — yield, it, &:method, non-local return & Fn values",
            doctest: true,
            code: "module BlocksAndLambdas\n\n# 1. Zero-GC inline higher-order function using `yield`\ndef each_multiple(limit: Int64, step: Int64)\n  i = step\n  while i <= limit\n    yield i\n    i += step\n  end\nend\n\n# Non-local `return` inside an inline block exits `find_first_above` cleanly\ndef find_first_above(limit: Int64, step: Int64, threshold: Int64) -> Int64?\n  each_multiple(limit, step) do |n|\n    return Some(n) if n > threshold\n  end\n  None\nend\n\n# 2. First-class non-capturing function type `Fn(A, B) -> R`\nstruct BinOp\n  name: String\n  apply: Fn(Int64, Int64) -> Int64\nend\n\ndef combine(a: Int64, b: Int64, op: Fn(Int64, Int64) -> Int64) -> Int64 = op(a, b)\n\ndef multiply(a: Int64, b: Int64) -> Int64 = a * b\n\ndef main -> Int64\n  # Inline blocks: explicit `|x|`, implicit `it`, and `&:method`\n  nums = [1, 2, 3, 4, 5, 6]\n  evens = nums.select { |x| x % 2 == 0 }\n  tripled = evens.map { it * 3 }\n  words = [\"zero\", \"gc\", \"blocks\"]\n  lengths = words.map(&:size)\n\n  # Scoped read-only capturing lambda in a non-escaping iterator method (0 heap)\n  threshold = 3\n  above = nums.filter(|x| x > threshold)\n\n  # Mutating local variable + `break` inside `do |x| ... end` (0 heap)\n  sum = 0\n  each_multiple(30, 4) do |m|\n    break if m > 16\n    sum += m\n  end\n\n  first_hit = find_first_above(50, 7, 25) ?? -1\n\n  # First-class `Fn` values: typed lambda, inferred lambda, named function\n  adder = BinOp.new(name: \"add\", apply: |x: Int64, y: Int64| x + y)\n  r1 = adder.apply(10, 32)\n  r2 = combine(6, 7, multiply)\n  r3 = combine(20, 5, |x, y| x - y)\n\n  puts \"tripled=#{tripled.size} above=#{above.size} lens=#{lengths.size} sum=#{sum} hit=#{first_hit}\"\n  puts \"fn_results=#{r1},#{r2},#{r3}\"\n  0\nend"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why do Demantoid's `do |x| ... end` and `{ |x| ... }` blocks incur zero GC and zero heap overhead?",
        options: [
          "They are allocated in a thread-local garbage collector",
          "They are non-escaping and expanded inline at the `yield` call site at compile time",
          "They cannot access local variables from the outer scope",
          "They only run at `-O3`"
        ],
        answerIndex: 1,
        explanation:
          "Inline blocks never escape their caller; the compiler expands them inline at each `yield` site directly in the caller's stack frame."
      },
      {
        question: "What happens when `return Some(n)` executes inside an inline `do |n| ... end` block?",
        options: [
          "It returns from the block only, continuing the loop",
          "It is a compile error",
          "It returns cleanly from the enclosing function, running all `defer` and RAII `Drop` cleanups",
          "It panics if the loop has not finished"
        ],
        answerIndex: 2,
        explanation:
          "Because inline blocks execute in the enclosing function's frame, `return`, `break`, `next`, and `try` work naturally while preserving RAII and `defer`."
      },
      {
        question: "When should you use `Fn(A, B) -> R` instead of an inline block with `yield`?",
        options: [
          "Whenever you want to mutate a local variable inside a loop",
          "When you need to store a callback in a `struct` field, an `Array`, or pass a first-class function pointer",
          "Whenever you need `return` or `break`",
          "Always, because `yield` allocates on the heap"
        ],
        answerIndex: 1,
        explanation:
          "Use `Fn(...)` for storable, non-capturing function values (dispatch tables, router structs); use inline blocks + `yield` for loops and local-state capture."
      },
      {
        question: "What does `words.map(&:size)` mean?",
        options: [
          "Takes the memory address of `size`",
          "Symbol-to-proc shorthand equivalent to `words.map { |w| w.size }`",
          "Computes the bitwise AND of each word with `size`",
          "Creates a `Fn` pointer to a global variable"
        ],
        answerIndex: 1,
        explanation:
          "`&:method` is Ruby-style symbol-to-proc sugar that forwards each element to a zero-argument method (including `?` and `!` methods)."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 1.5: GUIDED PROJECT I — BUILDING `dmgrep` (FAST CLI SEARCH)
  // ===========================================================================
  {
    slug: "project-dmgrep",
    part: "bloque-1",
    number: "1.5",
    title: "Guided Project I: Building `dmgrep` (Fast CLI Search)",
    shortTitle: "Project: dmgrep",
    level: "Intermediate",
    readMinutes: 16,
    cardSummary:
      "Tie Block 1 together by building a native CLI file searcher using std.os, std.io.fs, and std.text.string with flags, case-insensitive matching, and clean exit codes.",
    summary:
      "A hands-on guided project combining everything from Block 1: parsing CLI flags (`-i`/`--ignore-case`, `-n`/`--line-number`) via `std.os`, reading files with `std.io.fs`, splitting and matching lines with `std.text.string`, returning POSIX exit codes (`0` match, `1` no match, `2` error), and compiling natively with `dm check`, `dm run`, and `dm build`.",
    badges: ["Guided Project", "std.os", "std.io.fs", "CLI"],
    sections: [
      {
        id: "project-architecture",
        title: "Project Architecture & CLI Contract",
        blocks: [
          {
            type: "p",
            text: "Let's put every Block 1 primitive — structs, `Result`, `case`/`match`, Ruby ranges (`0...n`), postfix guards (`next unless`), `?` predicates, punning, and `std/` imports — to work by building **`dmgrep`**, a fast native CLI search utility modeled after `grep`:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**CLI signature:** `dmgrep [-i|--ignore-case] [-n|--line-number] <pattern> <file>`.",
              "**Standard exit codes:** `0` if at least one line matched, `1` if the file was read cleanly with zero matches, `2` on invalid arguments or I/O errors.",
              "**Modules used:** `std.os` (`os.args`), `std.io.fs` (`fs.read_string`), and `std.text.string` (`.lines`, `string.ascii_to_lower`)."
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Scaffold the project with `dm init`",
            code: "dm init dmgrep && cd dmgrep"
          }
        ]
      },
      {
        id: "step-by-step-implementation",
        title: "Step-by-Step Implementation Breakdown",
        blocks: [
          {
            type: "h3",
            text: "Step 1 — Argument Parsing into `SearchConfig`"
          },
          {
            type: "p",
            text: "`os.args` returns `Array[String]` where `argv[0]` is the executable path and `argv[1...argv.size]` are the user's arguments. Notice how `for i in 1...argv.size` uses the **exclusive** Ruby range `...`, and `case arg` handles both short and long flags with Or-patterns (`when \"-i\", \"--ignore-case\"`). Because `argv` is a borrowed parameter and `positional[0]` belongs to the local array, `arg.clone` and `positional[0].clone` produce an owned `String` for `SearchConfig` in **O(1)** via COW+SSO (covered in [Ch. 2.4](#guide/strings-and-views) & [Ch. 3.1](#guide/mvs-ownership-raii))."
          },
          {
            type: "h3",
            text: "Step 2 — Reading the File & Propagating `IoError`"
          },
          {
            type: "p",
            text: "`fs.read_string(cfg.path)` returns `Result[String, IoError]`. Matching on `Ok(text)` / `Err(e)` converts low-level OS errors into a clean user-facing message without panicking or leaking file descriptors (the underlying `File` uses deterministic RAII)."
          },
          {
            type: "h3",
            text: "Step 3 — Line Splitting, Case-Insensitive Matching & Output"
          },
          {
            type: "p",
            text: "`content.lines` (from `std.text.string`, auto-dispatched on owned `String`) splits the file into lines. For exact matching, Demantoid's built-in substring membership operator `pattern in line` checks containment in one expression; for `-i`, `ascii_downcase` maps each byte through the formally verified `string.ascii_to_lower` kernel."
          }
        ]
      },
      {
        id: "complete-dmgrep",
        title: "Complete `dmgrep` Program & Running It Natively",
        blocks: [
          {
            type: "code",
            lang: "dm",
            title: "src/main.dm — Complete standalone `dmgrep` CLI",
            doctest: true,
            code: "module DmGrep\n\nimport std.os\nimport std.io.fs\nimport std.text.string\n\nstruct SearchConfig\n  pattern: String\n  path: String\n  ignore_case: Bool\n  line_numbers: Bool\nend\n\ndef ascii_downcase(s: StrView) -> String\n  mut out = String.with_capacity(s.size)\n  for i in 0...s.size\n    out.push_byte!(string.ascii_to_lower(s[i]))\n  end\n  out\nend\n\ndef line_matches?(line: StrView, pattern: StrView, ignore_case: Bool) -> Bool\n  if ignore_case\n    low_line = ascii_downcase(line)\n    low_pat = ascii_downcase(pattern)\n    low_pat in low_line\n  else\n    pattern in line\n  end\nend\n\ndef parse_config(argv: Array[String]) -> Result[SearchConfig, String]\n  ignore_case = false\n  line_numbers = false\n  positional: Array[String] = []\n\n  # argv[0] is the executable path; iterate from index 1\n  for i in 1...argv.size\n    arg = argv[i]\n    case arg\n    when \"-i\", \"--ignore-case\" then ignore_case = true\n    when \"-n\", \"--line-number\" then line_numbers = true\n    when _                     then positional.push!(arg.clone)\n    end\n  end\n\n  if positional.size < 2\n    return Err(\"usage: dmgrep [-i|--ignore-case] [-n|--line-number] <pattern> <file>\")\n  end\n\n  Ok(SearchConfig.new(\n    pattern: positional[0].clone,\n    path: positional[1].clone,\n    ignore_case:,\n    line_numbers:\n  ))\nend\n\ndef search_file(cfg: SearchConfig) -> Result[Int64, String]\n  content = match fs.read_string(cfg.path)\n  when Ok(text) then text\n  when Err(e)   then return Err(\"cannot read '#{cfg.path}': #{e.message}\")\n  end\n\n  lines = content.lines\n  matches = 0\n\n  for i in 0...lines.size\n    line = lines[i]\n    next unless line_matches?(line, cfg.pattern, cfg.ignore_case)\n    matches += 1\n    if cfg.line_numbers\n      puts \"#{i + 1}:#{line}\"\n    else\n      puts line\n    end\n  end\n\n  Ok(matches)\nend\n\ndef main -> Int64\n  cfg = match parse_config(os.args)\n  when Ok(c)    then c\n  when Err(msg) then\n    puts msg\n    return 2\n  end\n\n  match search_file(cfg)\n  when Ok(count) then count > 0 ? 0 : 1\n  when Err(msg)  then\n    puts \"dmgrep: #{msg}\"\n    2\n  end\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Type-check, run with flags, and build an optimized native binary",
            code: "# 1. Type-check and validate MVS ownership\ndm check src/main.dm\n\n# 2. Run directly, forwarding flags after `--`\ndm run src/main.dm -- -n -i \"searchconfig\" src/main.dm\n# 7:struct SearchConfig\n# 32:def parse_config(argv: Array[String]) -> Result[SearchConfig, String]\n# 51:  Ok(SearchConfig.new(\n# 59:def search_file(cfg: SearchConfig) -> Result[Int64, String]\n\n# 3. Compile an optimized standalone native binary\ndm build -O2 src/main.dm -o dmgrep\n./dmgrep -n \"module\" src/main.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "What if I search non-ASCII UTF-8 text, pass an unknown flag, or pipe output?",
            text: "(1) **UTF-8 text like `\"café\"` or `\"Árbol\"`:** `ascii_downcase` only transforms ASCII bytes (`A`–`Z`) and leaves bytes `>= 0x80` untouched, so it never corrupts multi-byte UTF-8 sequences; for full Unicode case folding use `std.text.unicode` ([Ch. 2.4](#guide/strings-and-views) & [Ch. 6.1](#guide/std-collections-and-text)). (2) **Unknown flags like `--typo`:** this minimal version falls into `when _` and treats them as positional args — a great exercise is rejecting any unrecognized leading `\"-\"` flag in `parse_config`. (3) **Errors when piping output:** in a production CLI, print error messages with `eputs` (to `stderr`) instead of `puts` so errors never pollute matched lines on `stdout`."
          },
          {
            type: "callout",
            kind: "tip",
            title: "Where to take `dmgrep` next in Block 2 & Block 6",
            text: "Now that you have a working native CLI, Block 2 dives deep into [structs and invariants](#guide/structs-and-invariants), [Result & `try` error propagation](#guide/error-handling), and [COW+SSO `String` vs zero-copy `StrView`](#guide/strings-and-views). In [Ch. 6.2](#guide/std-io-fs-and-os), you can upgrade `dmgrep` to stream multi-gigabyte files with `BufReader` and parse structured flags with `std.os.cli`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `parse_config` iterate with `for i in 1...argv.size` instead of `0..argv.size`?",
        options: [
          "Demantoid arrays are 1-indexed",
          "`argv[0]` is the executable path, and `...` is exclusive so `argv.size` is never indexed out of bounds",
          "`os.args` omits the last argument if you use `..`",
          "`for` only accepts `...` ranges"
        ],
        answerIndex: 1,
        explanation:
          "Index `0` in `os.args` holds the program name, and `1...argv.size` is half-open `[1, argv.size)` so every user argument is visited without going out of bounds."
      },
      {
        question: "How do you pass CLI arguments to your program when running via `dm run`?",
        options: [
          "Put them before the `.dm` filename",
          "Pass them after `--`, e.g. `dm run src/main.dm -- -n -i pattern file.txt`",
          "Set the `DM_ARGS` environment variable",
          "`dm run` does not support CLI arguments"
        ],
        answerIndex: 1,
        explanation:
          "`dm run` treats everything after `--` as arguments forwarded directly to the compiled program's `os.args`."
      },
      {
        question: "Why does `ascii_downcase` accept `s: StrView` even when called with `line: String`?",
        options: [
          "It allocates a copy of `line` at every call site",
          "`String` auto-coerces to `StrView` with zero copies, letting one function accept both owned strings and views",
          "`StrView` and `String` are aliases for the same type",
          "It only works because `std.text.string` is imported"
        ],
        answerIndex: 1,
        explanation:
          "Owned `String` values and string literals auto-coerce to zero-copy `StrView` parameters, so functions reading text should always take `StrView`."
      }
    ]
  }
];
