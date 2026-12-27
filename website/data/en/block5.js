// Demantoid Language Guide — Block 5: Verification, LLVM 23 & GPU/ML (English)
// Chapters 5.1 (`formal-verification-1`), 5.2 (`formal-verification-2`),
//          5.3 (`llvm-proof-optimization`), 5.4 (`gpu-compute-and-ml`)
// Loaded before `data/en/guide.js` via <script src="data/en/block5.js"></script>

window.DEMANTOID_BLOCK5_EN = [
  // ===========================================================================
  // CHAPTER 5.1: NATIVE FORMAL VERIFICATION I
  // ===========================================================================
  {
    slug: "formal-verification-1",
    part: "bloque-5",
    number: "5.1",
    title: "Native Formal Verification I: Contracts, `where`, `old` & Struct Invariants",
    shortTitle: "Verification I: Contracts",
    level: "Advanced",
    readMinutes: 20,
    cardSummary:
      "Prove bounds, overflow safety, division safety, bitwise masks, and struct invariants mathematically with Demantoid's zero-dependency pure-Rust solver.",
    summary:
      "How Demantoid's built-in pure-Rust verifier (0 external SMT dependencies) proves `verified total def` contracts across all possible inputs using exact LIA + Gomory Mixed-Integer cuts, bitwise reasoning, EUF congruence, `where` refinements, width-aware `DivSafe` and exact casts, `old(...)` MVS state transforms, and direct/nested struct `invariant`s.",
    badges: ["dm verify", "Pure Rust (0 deps)", "LIA + GMI", "where", "old(...)"],
    sections: [
      {
        id: "pure-rust-verifier-model",
        title: "Zero-Dependency Pure-Rust Verification (All Inputs vs. Unit Tests)",
        blocks: [
          {
            type: "concept",
            why: "Unit tests only probe the handful of inputs you think to write. A single `Int64` has `2^64` values, leaving hardware traps like `Int64::MIN / -1`, off-by-one masks, or missed upper bounds hidden until production.",
            when: "Use `verified total def` for high-stakes invariants: financial/fee arithmetic, buffer bounds and framing, alignment masks, ring buffers, and state-machine transitions. Leave I/O, formatting, and orchestration in regular `def` functions.",
            how: "`demantoid-verify` compiles AST into pure functional Verification IR (VIR) and solves `assumptions ∧ ¬goal` in pure Rust with **zero external SMT dependencies**—combining arbitrary-precision rational Simplex, Gomory Mixed-Integer (GMI) cuts, bitwise reasoning, EUF congruence, root-cause grouped diagnostics with `secondary_labels`, and concrete counterexamples. Pass `dm verify --suggest` to print candidate `requires`/`invariant`/`decreases` clauses for failing obligations."
          },
          {
            type: "p",
            text: "Unlike languages that shell out to Z3 or CVC5, Demantoid embeds its entire solver inside `dm`. Every `verified` function is checked across **every reachable execution path and every possible input** simultaneously. When a bug slips in—such as a typo `elsif v > 1000` when clamping to `[0, 100]`—the solver immediately halts and prints a concrete failing input:"
          },
          {
            type: "compare",
            leftTitle: "clamp_bug.dm (typo: `v > 1000`)",
            leftLang: "dm",
            leftCode: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures 0 <= res <= 100\n\n  if v < 0\n    0\n  elsif v > 1000   # BUG: should be 100\n    100\n  else\n    v\n  end\nend",
            rightTitle: "Real output of `dm verify clamp_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `clamp_percentage`,\n   obligation `clamp_percentage_ensures_0` [postcondition (`ensures`)]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (if (v < 0) then ((0 >= 0) && (0 <= 100))\n         else (if (v > 1000) then ((100 >= 0) && (100 <= 100))\n               else ((v >= 0) && (v <= 100))))\n  counterexample: v = 101\n  --> clamp_bug.dm:2:3"
          },
          {
            type: "p",
            text: "Keep the three verification modifiers distinct: `verified def` proves all contracts and safety obligations (while allowing loops without a termination proof); `total def` enforces guaranteed finite termination; and `verified total def` proves **both**, unlocking LLVM's `willreturn` attribute. Calling a regular unverified `def` from inside a `verified` function is allowed, but its return value is treated as **opaque/unconstrained** unless it carries verified `ensures` (or is an axiomatic `extern_spec`)."
          },
          {
            type: "callout",
            kind: "tip",
            title: "When to write `verified` contracts (never trivial tautologies)",
            text: "Reserve `verified total def` for **real invariants**: slice/index bounds, overflow and division safety, power-of-2 alignment, bitwise mask ranges, monetary conservation, or binary protocol framing. Avoid 1-line tautological wrappers whose `ensures` merely restates the function body."
          }
        ]
      },
      {
        id: "contracts-where-divsafe-bitwise",
        title: "Contracts, `where` Refinements, `DivSafe`, Exact Casts, Bitwise & `match`",
        blocks: [
          {
            type: "concept",
            why: "Repeating `if bps > 10_000` or `if b == 0` across ten functions clutters business logic and invites forgetting one check—while signed `Int64::MIN / -1` triggers a hardware `SIGFPE` trap even when `b != 0`.",
            when: "Define domain aliases with `type Name = Base where <pred>` for universal rules (`PositiveU64`, `BasisPoints`, `NonZeroI64`), use inline `where` for one-off ranges, and widen intermediate products to `UInt128` before narrowing with `.to_u64_exact`.",
            how: "Parameter `where` predicates inject `requires` at call sites; return `where` predicates inject `ensures`. Every `/` and `%` automatically generates a width-aware `DivSafe` obligation, and `.to_u64_exact` generates an `ExactCast` obligation proving zero truncation."
          },
          {
            type: "p",
            text: "The standalone module below exercises all six core contract mechanisms in one verified file (`14/14` theorems proved in milliseconds): `ensures` bounds, signed `DivSafe` (`Int64::MIN / -1`), 128-bit widening with `.to_u64_exact`, inline `where` + Or-pattern `case`/`match`, and bitwise alignment/mask proofs (remember: Demantoid uses XOR `^` for bit inversion, never `~`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_contracts.dm — Refinements, DivSafe, ExactCast, match & bitwise",
            doctest: true,
            verify: true,
            code: "module Ch51Contracts\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\nverified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures 0 <= res <= 100\n\n  if v < 0\n    0\n  elsif v > 100\n    100\n  else\n    v\n  end\nend\n\n# Signed DivSafe requires ruling out both `b == 0` (via NonZeroI64) AND `Int64::MIN / -1`\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  res.to_int == a.to_int.trunc_div(b.to_int)\n\n  a / b\nend\n\n# Widen to UInt128 to prevent intermediate overflow; `.to_u64_exact` proves 0 truncation\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Inline `where` refinements + Or-pattern `case` + `in` membership\nverified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend\n\n# Bitwise <-> modulo equivalence and masked shift upper bounds\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\nverified total def ipv4_header_bytes(ver_ihl: UInt64) -> res: UInt64\n  ensures res <= 60_u64\n  (ver_ihl & 15_u64) << 2\nend",
            caption: "Verified with `dm verify` (`theorems=14/14, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "p",
            text: "Inside `verified` functions, integer `+`, `-`, and `*` overflow is checked **automatically** as a formal proof obligation (`V0002` with a concrete counterexample whenever an operation can overflow its bit width). At untrusted I/O boundaries (CLI, sockets, JSON), apply **Parse, Don't Validate**: every refinement alias `type Name = Base where <pred>` automatically synthesizes a safe constructor **`Name.try_new(val: Base) -> Result[Name, String]`** (for example, `PositiveU64.try_new(10)` returns `Ok(10)` and `PositiveU64.try_new(0)` returns `Err(...)`). When unverified code calls a `verified` function with arguments that violate `requires`, runtime contract checks guard the boundary by default (trapping cleanly with exit code `101`) unless disabled; across both regular `def` and release builds, `--runtime-contracts` and `--no-runtime-contracts` are shorthand aliases for `--contracts=always` and `--contracts=off` (alongside `--contracts=debug`, see [Chapter 5.3](#guide/llvm-proof-optimization)):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_try_new.dm — Parsing untrusted runtime input via `Type.try_new` into `verified total def`",
            doctest: true,
            verify: true,
            code: "module Ch51TryNewDemo\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: PositiveU64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\n# Boundary parser: validate untrusted runtime input once via `try_new`\ndef quote_fee(raw_amount: UInt64, raw_bps: UInt64) -> Result[UInt64, String]\n  amount = try PositiveU64.try_new(raw_amount)\n  bps    = try BasisPoints.try_new(raw_bps)\n  Ok(compute_fee(amount, bps))\nend\n\ndef main -> Int64\n  assert quote_fee(0_u64, 250_u64).err?\n  assert quote_fee(1000_u64, 15_000_u64).err?\n  match quote_fee(10_000_u64, 250_u64)\n    when Ok(fee) then assert fee == 250_u64\n    when Err(_)  then return 1\n  end\n  0\nend",
            caption: "Verified with `dm verify` (`theorems=4/4, verifier=PASS, tcb_entries=0`). Untrusted inputs are parsed once at the boundary via `try_new`, then handed to the verified core."
          }
        ]
      },
      {
        id: "mvs-old-and-struct-invariants",
        title: "MVS `mut` State Transforms (`old(...)`) and Direct/Nested Struct Invariants",
        blocks: [
          {
            type: "concept",
            why: "In languages with mutable aliasing, proving that transferring money from `from` to `to` conserves total balance requires separation logic or manual `from != to` preconditions. Meanwhile, stateful structs lose safety if any method breaks a field relationship like `@val <= @limit`.",
            when: "Use `old(...)` inside `ensures` whenever a `mut` parameter or `@field` changes, and declare `invariant` clauses inside any `struct` with persistent field rules (see also [Structs & Invariants](#guide/structs-and-invariants) and [MVS Ownership](#guide/mvs-ownership-raii)).",
            how: "MVS statically forbids aliasing `mut from` and `mut to`, so `demantoid-verify` models mutations as pure functional struct updates. For any `struct` with `invariant`s (direct or nested inside a parent struct), verified methods **assume** all invariants on entry and must **re-prove** `StructInvariant` on every exit."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch51_mvs_invariants.dm — MVS conservation (`old`) + `BoundedCounter` invariants",
            doctest: true,
            verify: true,
            code: "module Ch51MvsInvariants\n\ntype PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\n# MVS forbids `transfer!(mut a, mut a, 10)` at compile time -> no `requires from != to`!\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend\n\nstruct BoundedCounter\n  val: UInt64\n  limit: UInt64\n\n  invariant @limit > 0\n  invariant @val <= @limit\nend\n\nimpl BoundedCounter\n  verified total def try_inc! -> ok: Bool\n    ensures ok  ==> (@val == old(@val) + 1)\n    ensures !ok ==> (@val == old(@val))\n\n    return false if @val == @limit\n    @val += 1\n    true\n  end\nend",
            caption: "Verified with `dm verify` (`theorems=5/5, verifier=PASS`). Nested structs (e.g. a `UartDriver` holding two `FixedRingBuf` fields) automatically inherit and re-prove their inner `invariant`s."
          },
          {
            type: "p",
            text: "What happens if someone constructs `BoundedCounter.new(val: 10, limit: 5)`? Inside `verified` code, `dm verify` rejects it statically with a `StructInvariant` counterexample; in unverified code, the runtime invariant check traps immediately (exit code `101`). For subsequent mutations, avoid assigning invariant-bearing fields directly from outside (`c.val = 999`)—encapsulate state transitions in validated `impl` methods."
          },
          {
            type: "table",
            caption: "Core contract clauses covered in Chapter 5.1",
            headers: ["Construct", "Scope", "Verification semantics"],
            rows: [
              ["`verified total def`", "Function / `impl` method", "Proves all functional/safety obligations + guaranteed finite termination (no traps, no infinite loops)."],
              ["`requires <pred>`", "Function header", "Assumed inside body; proved at every verified call site (`CallRequires`)."],
              ["`ensures <pred>`", "Function header", "Proved on every return path (`Ensures`), including `ensures match res` over ADTs."],
              ["`old(<expr>)`", "Inside `ensures`", "Captures the pre-call value of a `mut` argument or `@field`."],
              ["`where <pred>`", "`type` alias / param / return", "Refinement predicate lowered to `requires` on inputs and `ensures` on outputs."],
              ["`invariant <pred>`", "`struct` body", "Assumed on entry and re-proved on exit (`StructInvariant`), recursively across nested structs."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Continue to Part II: loops, arrays, `spec def`, `proof`, and `specs.lock`",
            text: "In [Chapter 5.2](#guide/formal-verification-2), we extend these foundations to inductive `while` loops (`forall k in 0...i`), McCarthy ROW arrays, erased ghost models (`spec def` + `proof`), and SHA-256 contract locking."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `dm verify` reject `a / b` on `a: Int64, b: NonZeroI64` if `requires !(a == Int64::MIN && b == -1)` is omitted?",
        options: [
          "`NonZeroI64` only applies to unsigned integers",
          "In 64-bit two's complement, `Int64::MIN / -1` overflows and raises a hardware trap (`SIGFPE`), so signed `DivSafe` requires ruling it out",
          "Integer division is disallowed inside `verified total def`",
          "The divisor must be a power of 2"
        ],
        answerIndex: 1,
        explanation:
          "Signed `DivSafe` checks `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Omitting that guard produces the concrete counterexample `a = -9223372036854775808, b = -1`."
      },
      {
        question: "Why does `transfer!(mut from: Account, mut to: Account, amount: PositiveU64)` prove balance conservation without `requires from != to`?",
        options: [
          "Because `dm verify` ignores aliasing bugs",
          "Because MVS statically forbids passing the same binding to two `mut` parameters, so `from` and `to` are guaranteed disjoint at compile time",
          "Because `Account` is allocated on a garbage-collected heap",
          "Because `old(...)` disables aliasing checks"
        ],
        answerIndex: 1,
        explanation:
          "MVS exclusive mutability rejects `transfer!(mut a, mut a, 10)` during `dm check`, letting the verifier model mutations as pure functional struct updates without separation logic."
      },
      {
        question: "What proof obligation is generated when you call `.to_u64_exact` on a `UInt128` expression inside `verified total def`?",
        options: [
          "None; `.to_u64_exact` truncates silently",
          "`ExactCast`, proving `0 <= expr <= UInt64::MAX` on every reachable branch before narrowing",
          "A runtime panic handler is inserted unconditionally",
          "It requires a `trusted` block"
        ],
        answerIndex: 1,
        explanation:
          "`.to_u64_exact` emits an `ExactCast` obligation; in `compute_fee`, `bps <= 10_000` proves `(amount * bps) / 10_000 <= amount <= UInt64::MAX`."
      },
      {
        question: "How does `dm verify` treat `invariant` clauses declared inside a `struct` (including nested structs)?",
        options: [
          "As documentation comments ignored by the compiler",
          "Assumed true on entry to verified methods and required to be re-proved (`StructInvariant`) on every exit path",
          "Checked only when `--emit-cert` is passed",
          "Only enforced for top-level structs, never nested fields"
        ],
        answerIndex: 1,
        explanation:
          "Both direct and nested struct invariants are assumed on entry to verified methods and must be preserved on every return path."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 5.2: NATIVE FORMAL VERIFICATION II
  // ===========================================================================
  {
    slug: "formal-verification-2",
    part: "bloque-5",
    number: "5.2",
    title: "Native Formal Verification II: Loops, Arrays, `spec def`, `proof` & `specs.lock`",
    shortTitle: "Verification II: Loops & Proofs",
    level: "Advanced",
    readMinutes: 22,
    cardSummary:
      "Verify `while` loops with `invariant`/`decreases`/`forall k in 0...i`, McCarthy ROW arrays, recursive `decreases`, erased `spec def`/`proof` lemmas, and SHA-256 `specs.lock`.",
    summary:
      "Inductive verification for loops and collections: `while` invariants, termination measures (`decreases`) for loops and recursion, why half-open `0...i` is mandatory in `forall`, field-granular McCarthy Read-Over-Write (`Select`/`Store`), call-site `requires` checking, zero-cost ghost `spec def` + `proof { ... }`, audit certificates (`--emit-cert`), `specs.lock`, and honest solver boundaries.",
    badges: ["while + forall", "McCarthy ROW", "spec def", "proof", "specs.lock"],
    sections: [
      {
        id: "loops-arrays-recursion-callsites",
        title: "Verified `while` Loops, McCarthy ROW Arrays, Recursion & Call-Site `requires`",
        blocks: [
          {
            type: "concept",
            why: "Loops and recursion can execute millions of times—or hang forever—while writing `arr[i] = v` must be proven not to clobber `arr[j]` when indices differ.",
            when: "Annotate every `while` loop inside `verified total def` with `invariant` and `decreases`, attach `decreases` to recursive verified functions, and supply `i != j` when proving non-interference across array indices.",
            how: "`dm verify` checks loops by **mathematical induction** (`LoopInvariantInit`, `LoopInvariantPreserve`, `LoopDecreases`), automatically infers `decreases` measures and simple counter `invariant`s for monotonic `while` loops (such as `i = 0; while i < n; i += 1` or `while x > 0; x -= k`, still formally proved by the solver), models arrays via McCarthy's Read-Over-Write axiom (`select(store(a, i, v), j) == ite(i == j, v, select(a, j))`), and verifies every callee's `requires` at call sites (`CallRequires`)."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Always use half-open `0...i` (never inclusive `0..i`) in `forall` loop invariants",
            text: "Demantoid uses Ruby-style ranges everywhere ([Syntax & Primitives](#guide/syntax-and-primitives)): `a...b` is **exclusive / half-open** `[a, b)`, while `a..b` and `a..=b` are **inclusive** `[a, b]`. At loop entry (`i = 0`), `forall k in 0...0:` is vacuously true because you have inspected zero elements. Writing `0..i` evaluates `0..0` = `[0, 0]`, demanding proof of `arr[0]` before reading it and immediately failing `LoopInvariantInit`."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch52_loops_arrays.dm — McCarthy ROW, `while` + `forall 0...i`, recursive `decreases` & `CallRequires`",
            doctest: true,
            verify: true,
            code: "module Ch52LoopsArrays\n\n# 1. McCarthy Read-Over-Write: requires explicit `i != j` on same-array indices\nverified total def write_preserves_other(\n  mut arr: FixedArray[Int64, 4],\n  i: Size,\n  j: Size,\n  v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 && i != j\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend\n\n# 2. Inductive `while` loop with half-open `forall k in 0...i` and `decreases`\nverified total def all_positive?(arr: FixedArray[Int64, 4]) -> ok: Bool\n  ensures ok ==> (forall k in 0...4: arr[k] > 0)\n\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0...i: arr[k] > 0\n    decreases 4 - i\n\n    return false if arr[i] <= 0\n    i += 1\n  end\n  true\nend\n\n# 3. Verified recursion: `decreases n` proves 0 <= n - 1 < n; upper bound prevents overflow\nverified total def sum_up_to(n: UInt64) -> res: UInt64\n  requires n <= 1_000\n  ensures  res >= n && res <= n * 1_000\n  decreases n\n\n  if n == 0 then 0 else n + sum_up_to(n - 1) end\nend\n\n# 4. Call-site `requires` verification (`CallRequires`)\nverified total def checked_half(x: Int64) -> res: Int64\n  requires 0 <= x <= 1_000\n  ensures  0 <= res <= 500 && res * 2 <= x\n\n  x / 2\nend\n\nverified total def half_of_double(n: Int64) -> res: Int64\n  requires 0 <= n <= 500\n  ensures  0 <= res <= 500\n\n  checked_half(n * 2)\nend",
            caption: "Verified with `dm verify` (`theorems=17/17, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "p",
            text: "Notice how MVS and McCarthy ROW complement each other: MVS proves two distinct `mut` parameters never alias, whereas two integer indices `i` and `j` into the *same* array can still coincide (`i = 0, j = 0`). Omit `i != j`, write `0..i` instead of `0...i`, or drop `decreases` on recursion, and `dm verify` rejects the program immediately with a concrete counterexample."
          },
          {
            type: "callout",
            kind: "info",
            title: "The inductive cut rule: why a loop with a true invariant can still fail after `end`",
            text: "After a `while` loop finishes, the verifier **forgets the loop body** and knows only `invariants && !(loop_cond)`. Your `invariant` must therefore be strong enough to imply `ensures` once the loop exits (in `all_positive?`, `i <= 4` combined with `!(i < 4)` yields `i == 4`, turning `0...i` into `0...4`). Likewise, every `decreases` measure must remain `>= 0` and strictly shrink on every iteration or recursive call—if it can go negative or stall, `dm verify` rejects it. Verified loops also support `break`, `next`, and counted `for i in 0...n` loops."
          }
        ]
      },
      {
        id: "spec-def-and-proof-lemmas",
        title: "Ghost Models (`spec def`) and Checked Inductive Lemmas (`proof { ... }`)",
        blocks: [
          {
            type: "concept",
            why: "Global invariants—such as \"the sum of all account balances in a ledger never changes across a transfer\"—span an entire `Array`. Recomputing `.sum` at runtime on every transaction would cost O(n) CPU time.",
            when: "Write a `spec def` returning unbounded mathematical `Int` to express collection-wide models (`.sum`, `.count`), and invoke verified sequence lemmas inside `proof { ... }` to connect point updates to the global invariant.",
            how: "Both `spec def` and `proof { ... }` are **100% ghost code** erased before LLVM codegen (0 bytes, 0 cycles). Crucially, `proof { ... }` is **never** an unchecked `trusted` escape hatch—every lemma call generates a `ProofLemma` obligation checked by the solver."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch52_spec_proof.dm — Global ledger conservation (`examples/02_verified_ledger.dm`)",
            doctest: true,
            verify: true,
            code: "module Ch52SpecProof\n\ntype PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\nstruct Ledger\n  accounts: Array[Account]\nend\n\nimpl Ledger\n  # Ghost mathematical model over unbounded `Int` (erased at compile time)\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(\n    i: Size,\n    j: Size,\n    amount: PositiveU64\n  ) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      # Checked `ProofLemma`: proves bounds, `i != j`, and exact deltas (-amount, +amount)\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n\n    Ok(Unit)\n  end\nend",
            caption: "Verified with `dm verify` (`theorems=3/3, verifier=PASS, tcb_entries=0`). Removing `requires i != j` or adding `+amount` to both accounts immediately fails `ProofLemma` or `Ensures`."
          },
          {
            type: "p",
            text: "Calling a `spec def` from executable runtime code is rejected at compile time because ghost code is completely erased before machine codegen. `Seq.lemma_*` lemmas (such as `Seq.lemma_sum_two_updates`) are built-in verified sequence axioms shipped with the solver, and you can also write custom `spec def` helpers and `proof { ... }` blocks to guide complex inductive invariants."
          }
        ]
      },
      {
        id: "certificates-specslock-boundaries",
        title: "Audit Certificates (`--emit-cert`), `specs.lock`, and Honest Solver Boundaries",
        blocks: [
          {
            type: "concept",
            why: "In team repos and AI-assisted workflows, a subtle failure mode is *spec gaming*: making a failing proof pass by weakening an `ensures` clause or slipping in a `trusted` block.",
            when: "Emit `.vir.txt` certificates (`--emit-cert`) for compliance audits, and gate CI with `dm verify --check-lock specs.lock` whenever formal contracts must never drift without explicit review.",
            how: "`--lock-specs` hashes the canonical AST of every contract, struct invariant, and `trusted`/`extern_spec` boundary into a SHA-256 lockfile. `--check-lock` verifies that hash **before** running the solver."
          },
          {
            type: "compare",
            leftTitle: "Verification certificate (`--emit-cert`)",
            leftLang: "text",
            leftCode: "$ dm verify examples/02_verified_ledger.dm --emit-cert /tmp/certs\nVERIFIED examples/02_verified_ledger.dm\n  (module=VerifiedLedger, theorems=9/9, verifier=PASS, tcb_entries=0)\n\n# /tmp/certs/VerifiedLedger.vir.txt (excerpt):\n[PROVED] safe_div_div_safe_0 (division safety, 4 branches)\n[PROVED] compute_fee_exact_cast_0 (exact integer cast bounds, 2 branches)\n[PROVED] Ledger.transfer_by_index!_proof_lemma_0 (4 branches)\n[PROVED] Ledger.transfer_by_index!_ensures_0 (6 branches)\n# Summary: 9/9 proved in 26.34 ms",
            rightTitle: "Anti-spec-gaming CI gate (`specs.lock`)",
            rightLang: "bash",
            rightCode: "# 1. Freeze reviewed contracts into specs.lock:\n$ dm verify src/ledger.dm --lock-specs specs/ledger.lock\nLOCKED specs.lock -> specs/ledger.lock (972f56bb...336567)\n\n# 2. Enforce in CI (fails immediately if any contract or TCB changed):\n$ dm verify src/ledger.dm --check-lock specs/ledger.lock\nerror: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: 972f56bb387f9ffec9c00866ec552e0e...\n  actual:   98143cd56c5404c0c90b5cfae6794c10..."
          },
          {
            type: "code",
            lang: "bash",
            title: "Day-to-day CLI & CI workflow: `dm verify --suggest` and `--check-lock specs.lock`",
            code: "# Local iteration: print copy-pasteable `requires`/`invariant`/`decreases` hints for failing obligations\ndm verify --suggest src/ledger.dm\n\n# CI gate: ensure contracts & TCB match the reviewed lockfile before proving all theorems\ndm verify --check-lock specs.lock src/ledger.dm"
          },
          {
            type: "p",
            text: "When a refactor changes only a verified function's **body** without altering contracts or `trusted` blocks, the `specs.lock` SHA-256 fingerprint stays unchanged. When a contract update is intentional and approved in code review, explicitly refresh the lockfile via `dm verify src/ledger.dm --lock-specs specs/ledger.lock` and include the lockfile diff in the same PR."
          },
          {
            type: "h3",
            text: "Honest Solver Boundaries: What Stays Outside `verified total def`"
          },
          {
            type: "p",
            text: "Demantoid's verifier is intentionally predictable and fast rather than an unpredictable general-purpose theorem prover. Know its exact boundaries so you factor verified cores cleanly:"
          },
          {
            type: "table",
            caption: "What `demantoid-verify` proves natively vs. what belongs in regular `def` code",
            headers: ["Construct / Domain", "Verifier support", "Recommended pattern"],
            rows: [
              ["Exact integers (`Int8..128`, `UInt8..128`, `Size`, ghost `Int`), LIA + GMI, `/` & `%`, `.to_u64_exact`", "**Full native**", "Core domain for finance, sizing, framing, calendars, and index math."],
              ["Bitwise (`&`, `|`, `^`, `<<`, `>>`), masks & power-of-2 alignment", "**Full native**", "Ideal for MMIO registers, packet headers, and bitfields."],
              ["MVS structs, direct/nested `invariant`, `FixedArray`/`Array`/`Bytes` (McCarthy ROW), `GpuSlice` (`GpuBoundsSafe`)", "**Full native**", "Use disjoint `i != j` on same-array indices and `return if i >= n` in GPU kernels."],
              ["`if`/`elsif`, `match`/`case` (Or, Range, ADTs), `while` (`invariant`/`decreases`/`forall 0...i`), recursive `decreases`, `spec def` + `proof`", "**Full native**", "Always use half-open `0...i` in `forall` and bound recursive results against overflow."],
              ["Non-linear integer multiplication (`x * y` with two unconstrained variables) & solver timeout / `Opaque` fallback", "**Partial / `Opaque` fallback**", "Linear terms (`k * x`) and constant divisors prove natively; if a non-linear product or complex expression falls back to `Opaque` (with an explicit diagnostic note), bound ranges or factor it through helper lemmas."],
              ["IEEE-754 floats (`Float16`/`BFloat16`/`Float32`/`Float64`)", "**Compute allowed; rounding outside SMT**", "Float computation is allowed inside `verified` and `verified gpu kernel def` ([Chapter 5.4](#guide/gpu-compute-and-ml)) as long as contract predicates constrain exact integers, lengths, and bounds."],
              ["Heap `String`/`StrView` ops (regex, JSON, formatting) & I/O", "**Opaque (outside `verified`)**", "Parse untrusted text once at the boundary into refined types, then pass refined values into `verified total def`."],
              ["Unannotated `while` loops or unbounded recursion", "**Rejected in `verified total`**", "Add `invariant` + `decreases`, or keep event/I/O loops in regular `def`."],
              ["C FFI (`extern_spec`) & `trusted` blocks", "**Axiom boundary (TCB)**", "Wrap in minimal RAII structs and audit with `dm audit` ([C FFI & Audit](#guide/c-ffi-and-audit))."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `invariant forall k in 0..i: arr[k] > 0` fail `LoopInvariantInit` at `i = 0`, whereas `0...i` succeeds?",
        options: [
          "`..` is forbidden inside `while` loops",
          "`0..0` is inclusive (`[0, 0]`) and demands proving `arr[0] > 0` before checking it, while `0...0` is the empty half-open range `[0, 0)`",
          "`0...i` skips the initiation check",
          "`0..i` only works on `UInt64` arrays"
        ],
        answerIndex: 1,
        explanation:
          "In Demantoid's Ruby-style ranges, `0...i` is half-open `[0, i)` and `0..i` is inclusive `[0, i]`. At `i = 0`, `0...0` is empty (vacuously true)."
      },
      {
        question: "By McCarthy's Read-Over-Write axiom, why does `write_preserves_other(mut arr, i, j, v)` require `i != j` to prove `ensures res == old(arr[j])`?",
        options: [
          "Because `FixedArray` is heap-allocated",
          "Because two integer indices into the same array can be equal (`i == j`), in which case `select(store(arr, i, v), j)` returns `v`, not `old(arr[j])`",
          "Because MVS does not apply to arrays",
          "Because `j` must always be greater than `i`"
        ],
        answerIndex: 1,
        explanation:
          "MVS prevents aliasing distinct `mut` parameters, not equal integer indices into the same array. Without `i != j`, the solver returns counterexample `i = 0, j = 0`."
      },
      {
        question: "What happens if a `proof { Seq.lemma_sum_two_updates(...) }` block is called in a method that omitted `requires i != j`?",
        options: [
          "It silently trusts the lemma like a `trusted` block",
          "`dm verify` rejects the method with a `ProofLemma` failure and a concrete counterexample (`i = 0, j = 0`)",
          "It compiles and checks `i != j` at runtime",
          "It only fails when `--emit-cert` is passed"
        ],
        answerIndex: 1,
        explanation:
          "`proof { ... }` is never `trusted` in disguise: the solver checks every hypothesis of the lemma (`ProofLemma`) before granting its conclusion, and erases the block at compile time."
      },
      {
        question: "What does `dm verify src/ledger.dm --check-lock specs/ledger.lock` guard against in CI?",
        options: [
          "Slow compilation times",
          "Spec gaming or accidental drift—by verifying the canonical SHA-256 fingerprint of all contracts, invariants, and TCB boundaries before proving",
          "Missing LLVM 23 passes",
          "Floating-point rounding drift"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` pins the SHA-256 hash of every contract and `trusted`/`extern_spec` boundary so neither a developer nor an AI agent can silently weaken specifications."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 5.3: PROOF-GUIDED LLVM 23 OPTIMIZATION
  // ===========================================================================
  {
    slug: "llvm-proof-optimization",
    part: "bloque-5",
    number: "5.3",
    title: "Proof-Guided LLVM 23 Optimization, LTO, PGO & `--opt-report`",
    shortTitle: "LLVM 23 Optimization",
    level: "Advanced",
    readMinutes: 18,
    cardSummary:
      "See how proven contracts, MVS `mut`, and `no_alloc` lower soundly to `@llvm.assume`, `range(...)`, `nsw`/`nuw`, `noalias`, `willreturn`, LTO, and PGO in LLVM 23.",
    summary:
      "How Demantoid turns formal proofs into faster machine code: the interactive compiler pipeline, the soundness-gated LLVM 23 optimization matrix (`@llvm.assume`, `range`, `nsw`/`nuw`, `noalias`, `willreturn`, `nounwind`, `memory(none|read)`, `nofree`, `captures(none)`), a real `.dm` → LLVM IR comparison, and every build optimization flag including `--lto`, `--rt-lto`, `--pgo-gen`/`--pgo-use`, `--auto-parallel`, and `--opt-report`.",
    badges: ["LLVM 23", "@llvm.assume", "LTO / --rt-lto", "PGO", "--opt-report"],
    sections: [
      {
        id: "proof-to-llvm-pipeline",
        title: "The Proof-Guided LLVM 23 Pipeline",
        blocks: [
          {
            type: "concept",
            why: "In conventional languages, adding domain checks and safety contracts slows code down. In Demantoid the trade-off inverts: **every fact proved by `dm verify`, MVS, and `no_alloc` is fed soundly into LLVM 23—eliminating checks and unlocking tighter machine code**.",
            when: "Iterate locally with `dm run` (`-O1`, runtime contracts active); build releases with `dm build --verified -O3` so proven contracts auto-elide runtime checks and emit full LLVM IR metadata.",
            how: "`demantoid-opt` performs AST constant/range folding and interprocedural purity analysis, `demantoid-codegen-llvm` emits sound `@llvm.assume`, `range(...)`, `nsw`/`nuw`, and pointer attributes, and LLVM 23 + LTO/PGO lowers them to native code."
          },
          {
            type: "pipeline",
            title: "Interactive pipeline: From verified `.dm` contracts to native LLVM 23 machine code"
          },
          {
            type: "p",
            text: "When you run `dm build --verified -O2` (or `-O3` / `-Ofast`), three engines execute in sequence: (1) `demantoid-verify` proves every obligation, automatically flipping `contracts=false` to strip redundant runtime checks; (2) `demantoid-opt` runs up to 3 fixed-point AST rounds plus parallel call-graph analysis (`memory(none|read)`, `willreturn`, `nofree`, `nosync`, `IntRangeBound`); and (3) `demantoid-codegen-llvm` emits LLVM 23 IR for `opt`, LTO, and `lld`."
          }
        ]
      },
      {
        id: "llvm-optimization-matrix",
        title: "Soundness-Gated LLVM 23 Optimization Matrix",
        blocks: [
          {
            type: "p",
            text: "Every attribute and intrinsic emitted by `demantoid-codegen-llvm` is gated by a strict soundness check so unverified or `trusted` functions can never introduce Undefined Behavior (UB):"
          },
          {
            type: "table",
            caption: "How Demantoid guarantees lower to LLVM 23 IR and unlock optimizer passes",
            headers: ["Demantoid guarantee", "LLVM 23 IR emission", "Soundness gate", "Unlocked passes"],
            rows: [
              ["Verified `requires` & struct `invariant`s", "`call void @llvm.assume(i1 ...)` at entry", "`--verified` (or `--no-runtime-contracts`) at `-O2`+, non-`trusted`, side-effect-free `is_safe_assume_expr`", "Dead branch elimination, CVP, bounds-check elision."],
              ["`where` refinements & callee/`extern_spec` `ensures`", "`noundef range(iN lo, hi)` + `@llvm.assume` + AST bound folding", "Proved contract, unmutated param, non-empty/non-full interval (`lo != hi`)", "`InstCombine`, `IPSCCP`, cross-function range propagation."],
              ["Proven overflow-free ranges (`IntRangeBound`)", "`add`/`sub`/`mul nsw`/`nuw` & `getelementptr inbounds`", "Exact `i128` range check against target integer bounds", "SCEV, strength reduction, optimal addressing."],
              ["MVS `mut`, `Borrow`, `%self`", "`noalias`, `readonly`, `nonnull dereferenceable(N) align A`, `captures(none)`", "MVS exclusive mutability + interprocedural escape/alias analysis", "SROA, register promotion, SIMD vectorization without alias checks."],
              ["`verified total def`", "`willreturn nounwind` (and `mustprogress`)", "Bounded loops/recursion (`decreases`) and no aborting runtime contracts", "Dead-call elimination, LICM, loop fusion."],
              ["Interprocedural purity + `no_alloc`", "`memory(none)`, `memory(read)`, `nofree`, `nosync`", "Transitive call-graph fixed point (no global writes, frees, or atomics/ARC)", "CSE, GVN, hoisting out of loops, keeping fields in registers."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Zero UB in unverified or `trusted` code",
            text: "`demantoid-codegen-llvm` never emits `@llvm.assume`, `range(...)`, or contract-derived `nsw`/`nuw` on unverified functions, on `trusted` functions, or when `--runtime-contracts` is active. Built-in ARC mutators (`<<`, `push!*`, `clone`) also clear `nosync` so `-O3` never miscompiles cross-thread atomics."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Soundness at unverified boundaries, C callers & `trusted`/`extern_spec` contracts",
            text: "Under `--verified -O3`, runtime contract checks are elided and `requires` clauses feed `@llvm.assume`: if an unverified or C caller violates `requires`, feeding a false assumption to LLVM causes **Undefined Behavior (UB)**. Always validate untrusted inputs at public API boundaries (e.g., `Type.try_new`) or keep `--runtime-contracts` (`--contracts=always`) whenever untrusted callers invoke verified functions directly. Similarly, a false `ensures` inside `trusted` or `extern_spec` can inject untrue `@llvm.assume` / `range(...)` facts—which is why `dm audit --strict-ffi` and `specs.lock` isolate every TCB entry for mandatory review."
          }
        ]
      },
      {
        id: "real-dm-to-llvm-ir",
        title: "Real `.dm` → LLVM 23 IR Comparison",
        blocks: [
          {
            type: "p",
            text: "Compile the standalone `no_alloc` module below with `dm build --verified -O3 --emit-llvm` and inspect the exact LLVM 23 IR emitted for `charge_fee!` and `add_bounded`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch53_fast_finance.dm — Standalone `no_alloc` + `verified total` benchmark module",
            doctest: true,
            verify: true,
            code: "module FastFinance\n  no_alloc\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Wallet\n  balance: UInt64\n  fees_paid: UInt64\nend\n\npub verified total def charge_fee!(\n  mut w: Wallet,\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> res: UInt64\n  requires amount <= 1_000_000_000\n  requires w.balance >= amount\n  requires w.fees_paid <= 1_000_000_000\n  ensures  res <= amount\n\n  fee = (amount * bps) / 10_000\n  w.balance   -= fee\n  w.fees_paid += fee\n  fee\nend\n\npub verified total def add_bounded(\n  a: UInt64 where a <= 1_000_000,\n  b: UInt64 where b <= 1_000_000\n) -> res: UInt64 where res <= 2_000_000\n  a + b\nend",
            caption: "Verified with `dm verify` (`theorems=5/5, verifier=PASS, tcb_entries=0`)."
          },
          {
            type: "compare",
            leftTitle: "Key `.dm` guarantees in `FastFinance`",
            leftLang: "dm",
            leftCode: "# MVS `mut w: Wallet` + `no_alloc`\n#   -> ptr noalias nofree noundef nonnull\n#      align 8 captures(none) dereferenceable(16)\n#\n# `amount: PositiveU64` + `requires amount <= 1_000_000_000`\n#   -> i64 noundef range(i64 1, 1000000001)\n#\n# `bps: BasisPoints` (<= 10_000)\n#   -> i64 noundef range(i64 0, 10001)\n#\n# `requires w.balance >= amount`\n#   -> tail call void @llvm.assume(i1 %t7)\n#\n# `add_bounded` pure + total + bounded\n#   -> memory(none) willreturn nounwind\n#      single `add nuw nsw` instruction",
            rightTitle: "Real LLVM 23 IR (`dm build --verified -O3 --emit-llvm`)",
            rightLang: "llvm",
            rightCode: "define noundef range(i64 0, 1000000001) i64 @dm_fn_charge_fee_bang(\n  ptr noalias nofree noundef nonnull align 8\n      captures(none) dereferenceable(16) %arg_w,\n  i64 noundef range(i64 1, 1000000001) %arg_amount,\n  i64 noundef range(i64 0, 10001) %arg_bps\n) local_unnamed_addr #0 {\nentry:\n  %t5 = load i64, ptr %arg_w, align 8\n  %t7 = icmp uge i64 %t5, %arg_amount\n  tail call void @llvm.assume(i1 %t7)\n  %t8 = getelementptr inbounds nuw i8, ptr %arg_w, i64 8\n  %t9 = load i64, ptr %t8, align 8\n  %t10 = icmp ult i64 %t9, 1000000001\n  tail call void @llvm.assume(i1 %t10)\n  %t17 = mul nuw nsw i64 %arg_bps, %arg_amount\n  %t18 = udiv i64 %t17, 10000\n  %t23 = sub i64 %t5, %t18\n  store i64 %t23, ptr %arg_w, align 8\n  %t27 = add nuw nsw i64 %t9, %t18\n  store i64 %t27, ptr %t8, align 8\n  ret i64 %t18\n}\n\n; Attrs: alwaysinline mustprogress nofree norecurse\n;        nosync nounwind willreturn memory(none)\ndefine noundef range(i64 0, 2000001) i64 @dm_fn_add_bounded(\n  i64 noundef range(i64 0, 1000001) %arg_a,\n  i64 noundef range(i64 0, 1000001) %arg_b\n) local_unnamed_addr #2 {\nentry:\n  %t37 = add nuw nsw i64 %arg_b, %arg_a\n  ret i64 %t37\n}"
          }
        ]
      },
      {
        id: "build-flags-lto-pgo-opt-report",
        title: "Optimization Levels, LTO/`--rt-lto`, PGO, `--auto-parallel` & `--opt-report`",
        blocks: [
          {
            type: "table",
            caption: "Complete `dm build` optimization, LTO, PGO, and inspection flags",
            headers: ["Flag", "Exact behavior"],
            rows: [
              ["`-O0`, `-O1`, `-O2`, `-O3`, `-Os`, `-Oz`, `-Ofast`", "`-O1` is default for `dm run`; `-O2` (thin LTO) for `dm build`; `-O3` enables full LTO + POSIX auto-parallel; `-Os`/`-Oz` optimize size; `-Ofast` adds `--fast-math` (allows FP reassociation and assumes no `NaN`/`Inf`, so never use it where strict IEEE-754 reproducibility or `NaN` propagation is required)."],
              ["`--verified`", "Runs `demantoid-verify` before codegen (fails build on any unproved theorem) and automatically strips redundant runtime contract checks at `-O2`+."],
              ["`--runtime-contracts` / `--no-runtime-contracts`", "Shorthand aliases for `--contracts=always` and `--contracts=off` (alongside `--contracts=debug`): explicitly keep or strip runtime contract checks, overriding `--verified`'s default."],
              ["`--lto none|thin|full`", "Selects Link-Time Optimization across compiled Demantoid modules."],
              ["`--rt-lto`", "Enables cross-language LTO into `demantoid-rt` bitcode so hot runtime helpers inline directly into user code."],
              ["`--pgo-gen` / `--pgo-use <profile>`", "Two-stage Profile-Guided Optimization: instrument a training binary (`--pgo-gen`), merge with `llvm-profdata`, and rebuild (`--pgo-use`) for hot-path layout and branch weights."],
              ["`--auto-parallel` / `--no-auto-parallel` / `--par-threshold <n>`", "Parallelizes pure `+1`-strided `Int64` and `Float64` `+=`/`*=` reduction loops across pthreads when iterations `>= n` (default `262144`)."],
              ["`--opt-report`", "Prints exact AST folding counts, purity/aliasing totals, emitted `@llvm.assume`/`range`/`nsw`/`nuw` counts, and IR line reduction."],
              ["`--emit-llvm <f.ll>` / `--emit-llvm-unopt <f.ll>` / `--emit-asm <f.s>` / `--emit-bc <f.bc>`", "Dumps optimized IR, pre-`opt` IR, target assembly, or LLVM bitcode for inspection."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Production PGO + `--rt-lto` + `--opt-report` workflow",
            code: "# 1. Inspect proof-driven optimizations directly:\ndm build --verified -O3 --lto full --rt-lto --opt-report src/main.dm -o bin/app\n\n# 2. Two-stage PGO build for peak hot-path throughput:\ndm build --verified -O3 --pgo-gen src/main.dm -o bin/app_pgo\nLLVM_PROFILE_FILE=default.profraw ./bin/app_pgo --workload train\nllvm-profdata merge -o app.profdata default.profraw\ndm build --verified -O3 --lto full --rt-lto --pgo-use app.profdata src/main.dm -o bin/app"
          },
          {
            type: "code",
            lang: "text",
            title: "Real `--opt-report` excerpt (`dm build programs/02_verified_bank_and_math.dm --verified -O3 --opt-report`)",
            code: "VERIFIED programs/02_verified_bank_and_math.dm (4/4 theorems proved by native Demantoid verifier)\nBUILT programs/02_verified_bank_and_math.dm -> bin/bank (target=x86_64-pc-linux-gnu, opt=-O3, lto=full)\n=== Demantoid Optimization Report ===\n  Flags:                       fast-math=false, auto-parallel=true (threshold=262144), contracts=false\n  Dead fns eliminated:         62\n  Pure fns (memory(none)):     12  |  ReadOnly (memory(read)): 52  |  WillReturn: 59\n  NoFree fns:                  72  |  NoSync fns:              77  |  NoAlias params: 2\n  Assumes emitted:             29 (Refinements: 2, Callee ensures: 18)\n  Range attrs emitted:         7   |  Proven nsw/nuw ops:      5\n  LLVM IR lines:               2461 -> 1190 (-51.6%)   |   Timing: total=64ms"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Pair with portable SIMD and `dm bench`",
            text: "For explicit CPU vectorization (`Vec[T, N]`, `dispatch cpu`, `#[multiversion]`), see [SIMD & CPU Dispatch](#guide/simd-and-cpu-dispatch). To compare `-O0`, `-O2`, `-O3`, and `-Ofast` empirically, run `dm bench` ([Tooling, Bench & LSP](#guide/tooling-bench-fmt-lsp))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "What happens to runtime contract checks when compiling with `dm build --verified -O3 app.dm` (without `--runtime-contracts`)?",
        options: [
          "They remain active at runtime for safety",
          "After `demantoid-verify` passes, redundant runtime checks are elided (`contracts=false`) and proven facts lower to `@llvm.assume`, `range(...)`, and `nsw`/`nuw`",
          "They are only removed inside `no_alloc` modules",
          "They are converted to stderr warnings"
        ],
        answerIndex: 1,
        explanation:
          "At `-O2` and above, `--verified` runs the prover first and automatically sets `contracts=false` to unlock proof-guided LLVM IR optimizations."
      },
      {
        question: "Which LLVM 23 attributes are emitted for `mut w: Wallet` (16 bytes, align 8) inside a `no_alloc` verified function?",
        options: [
          "`ptr %arg_w` with no attributes",
          "`ptr noalias nofree noundef nonnull align 8 captures(none) dereferenceable(16) %arg_w`",
          "`ptr volatile readnone %arg_w`",
          "`ptr byval %arg_w`"
        ],
        answerIndex: 1,
        explanation:
          "MVS exclusive mutability provides `noalias`, `nonnull`, `dereferenceable(16)`, and `align 8`; escape analysis adds `captures(none)`; and `no_alloc` adds `nofree`."
      },
      {
        question: "What is the difference between `--lto full` and `--rt-lto` in `dm build`?",
        options: [
          "`--rt-lto` disables link-time optimization",
          "`--lto full` links Demantoid modules together via LTO, while `--rt-lto` additionally performs cross-language LTO into `demantoid-rt` runtime bitcode",
          "`--rt-lto` only works on ARM64",
          "They are identical aliases"
        ],
        answerIndex: 1,
        explanation:
          "`--rt-lto` merges `demantoid-rt` bitcode into the LTO unit so hot runtime helpers can inline directly into compiled Demantoid functions."
      },
      {
        question: "Why does `demantoid-codegen-llvm` refuse to emit `@llvm.assume` for `trusted` or unverified functions?",
        options: [
          "Because LLVM 23 does not support `@llvm.assume` on pointers",
          "To preserve strict soundness—feeding an unproved assumption to LLVM can introduce Undefined Behavior (UB)",
          "Because `trusted` functions cannot take integer arguments",
          "Because `@llvm.assume` is only allowed in `-O0`"
        ],
        answerIndex: 1,
        explanation:
          "An untrue `@llvm.assume` is immediate UB in LLVM. Demantoid only emits assumes when the predicate is mathematically proved by `demantoid-verify` and passes `is_safe_assume_expr`."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 5.4: VENDOR-NEUTRAL GPU COMPUTE, OCP FP8/FP4 & std.ml
  // ===========================================================================
  {
    slug: "gpu-compute-and-ml",
    part: "bloque-5",
    number: "5.4",
    title: "Vendor-Neutral GPU Compute, OCP FP8/FP4 & `std.ml`",
    shortTitle: "GPU Compute & ML",
    level: "Advanced",
    readMinutes: 18,
    cardSummary:
      "Compile single-source `verified gpu kernel def` directly through LLVM 23 to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and CPU fallback with zero vendor SDKs, OCP FP8/FP4, and `std.ml`.",
    summary:
      "Demantoid's vendor-neutral GPU stack: zero-SDK LLVM 23 device compilation (PTX, AMDGCN, SPIR-V, CPU fallback via `dlopen`), `verified gpu kernel def` with automatic `GpuBoundsSafe` VRAM proofs, `GpuSlice[T]`, `Gpu.launch`/`Gpu.launch_grid`, `fast_math do`, RAII `GpuBufF32`/`GpuBufI32`, capability-only `dispatch gpu`, native OCP FP8/FP4 (`Float8E4M3`, `Float8E5M2`, `Float4E2M1`, `Float4x2`), and `std.ml` LLM primitives.",
    badges: ["LLVM 23 GPU", "Zero SDK", "GpuBoundsSafe", "FP8 / FP4", "std.ml"],
    sections: [
      {
        id: "single-source-zero-sdk-gpu",
        title: "Single-Source LLVM 23 GPU Compilation with Zero Vendor SDKs",
        blocks: [
          {
            type: "concept",
            why: "Conventional GPU development locks codebases to a single vendor dialect (CUDA, HIP, SYCL), requires gigabytes of compile-time toolkits (`nvcc`, `hipcc`, `icpx`), and fails silently on out-of-bounds VRAM writes.",
            when: "Write `verified gpu kernel def` for custom parallel compute kernels, or call `std.ml` directly for transformer activations, norms, matmul, RoPE, AdamW, and FP8/FP4 quantization.",
            how: "LLVM 23 compiles each `.dm` kernel directly to `nvptx64-nvidia-cuda` (PTX), `amdgcn-amd-amdhsa` (AMDGCN), `spirv64-unknown-unknown` (SPIR-V), and a host CPU thunk. At runtime, `demantoid-rt` discovers the installed driver via `dlopen` (`libcuda.so.1`, `libamdhip64.so`, `libze_loader.so.1`) or falls back to CPU (`DEMANTOID_GPU_BACKEND=cpu` for CI)."
          },
          {
            type: "table",
            caption: "Backends emitted automatically from one `.dm` file (zero compile-time GPU SDKs)",
            headers: ["Target", "LLVM 23 Triple", "Runtime Discovery (`dlopen`)", "Compile-Time SDK"],
            rows: [
              ["NVIDIA GPUs", "`nvptx64-nvidia-cuda` (PTX)", "`libcuda.so.1`", "**None** (no `nvcc` / CUDA Toolkit)"],
              ["AMD GPUs", "`amdgcn-amd-amdhsa` (AMDGCN)", "`libamdhip64.so`", "**None** (no `hipcc` / ROCm SDK)"],
              ["Intel GPUs", "`spirv64-unknown-unknown` (SPIR-V)", "`libze_loader.so.1`", "**None** (no `icpx` / oneAPI)"],
              ["CPU Fallback / CI", "Host native (`x86_64` / `arm64`)", "Built-in `demantoid-rt`", "**None** (`DEMANTOID_GPU_BACKEND=cpu`)"]
            ]
          },
          {
            type: "p",
            text: "When multiple GPU drivers exist on a machine, `demantoid-rt` probes automatically in priority order—NVIDIA CUDA (`libcuda.so.1`) → AMD ROCm (`libamdhip64.so`) → Intel Level Zero / SPIR-V (`libze_loader.so.1`) → host CPU fallback—and `DEMANTOID_GPU_BACKEND=cpu` forces the deterministic CPU executor at any time. Inside `gpu kernel def`, heap allocation and host I/O (`puts`, files, sockets) are forbidden, and GPU-only features like `shared_mem` or `subgroup_shuffle` are guarded via `dispatch gpu` (falling back cleanly to the `else` arm on CPU)."
          },
          {
            type: "callout",
            kind: "info",
            title: "Self-contained device math (zero `libdevice` or OCML)",
            text: "Inside `gpu kernel def`, `no_alloc` is implicitly enforced, and transcendentals like `.exp` and `.tanh` lower to self-contained range-reduced IEEE-754 LLVM IR—requiring zero vendor bitcode libraries."
          }
        ]
      },
      {
        id: "verified-gpu-kernels-and-dispatch",
        title: "`verified gpu kernel def`, `GpuBoundsSafe`, `GpuBuf` RAII & Capability `dispatch gpu`",
        blocks: [
          {
            type: "concept",
            why: "A single missing `return if i >= n` guard in a GPU kernel silently corrupts neighbor tensors or crashes the GPU driver, while `#ifdef CUDA` locks your architecture to one vendor.",
            when: "Mark kernels `verified gpu kernel def`, pass `GpuSlice[T]` (`readonly` / `mut` → `noalias`), manage host VRAM with RAII `GpuBufF32`/`GpuBufI32`, and branch on hardware features using capability-only `dispatch gpu`.",
            how: "`dm verify` injects symbolic GPU thread axioms (`gpu.id >= 0`, `0 <= thread_id < block_dim`, `0 <= lane_id < subgroup_size`) and proves `GpuBoundsSafe` (`0 <= idx < slice.len`) for every `GpuSlice` access—including inside `fast_math do`. `Gpu.launch` auto-sizes a 1D grid (256 threads/block), while `Gpu.launch_grid(kernel, grid_x, block_x, ...)` gives explicit control."
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_gpu_saxpy.dm — Verified SAXPY kernel, capability `dispatch gpu` & RAII `GpuBufF32`",
            doctest: true,
            verify: true,
            code: "module Ch54GpuSaxpy\n\nimport std.gpu\n\nverified gpu kernel def vec_saxpy(\n  alpha: Float32,\n  x: GpuSlice[Float32],\n  y: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    out[i] = alpha * x[i] + y[i]\n  end\nend\n\ndef main -> Int64\n  # Capability-only dispatch: vendor names (`cuda`, `rocm`, `intel`) are compile errors!\n  tier = dispatch gpu\n    when cap(\"matrix_fp4\") then \"FP4 Matrix Engine\"\n    when cap(\"matrix_fp8\") then \"FP8 Matrix Engine\"\n    when cap(\"matrix_bf16\", \"subgroup_shuffle\") then \"BF16 Matrix + Subgroup\"\n    when cap(\"hardware_gpu\") then \"Portable Hardware GPU\"\n    else \"Host CPU SIMD Fallback\"\n  end\n\n  d_x   = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y   = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  d_out = GpuBufF32.zeros(4)\n\n  Gpu.launch(vec_saxpy, 4, 2.0_f32, d_x, d_y, d_out, 4)\n  res = d_out.to_array\n  puts \"tier=#{tier} backend=#{gpu.backend_name} res[0]=#{res[0]}\"\n  0\nend  # d_x, d_y, d_out free VRAM deterministically via impl Drop",
            caption: "Verified with `dm verify` (`GpuBoundsSafe` proved statically). Removing `return if i >= n` fails immediately with counterexample `n = 0, i = 0`."
          },
          {
            type: "callout",
            kind: "warning",
            title: "Why vendor names are statically rejected in `dispatch gpu`",
            text: "Writing `when cap(\"cuda\")`, `when cap(\"rocm\")`, `when cap(\"nvidia\")`, `when cap(\"amd\")`, or `when cap(\"intel\")` is a **compile-time error in `dm check`**. Dispatching strictly on canonical hardware capabilities (`f16`, `bf16`, `fp8`, `fp4`, `matrix_f16`, `matrix_bf16`, `matrix_fp8`, `matrix_fp4`, `subgroup_shuffle`, `shared_mem`, `async_copy`, `atomics_f32`, `hardware_gpu`) ensures your code automatically accelerates on any current or future GPU that supports the feature."
          },
          {
            type: "callout",
            kind: "info",
            title: "`fast_math do` flags, host bounds, VRAM OOM & GPU inter-thread races",
            text: "`fast_math do ... end` emits LLVM fast-math flags (`nnan ninf reassoc contract` / FMA fusion): omit it whenever inputs may contain `NaN`/`Inf` or require strict IEEE-754 reproducibility. On launch, `Gpu.launch` validates host buffer bounds and VRAM OOM failures and synchronizes before `to_array`; always pass distinct buffers for inputs and `mut out` (never alias `d_x` with `d_out`). Finally, remember that `GpuBoundsSafe` proves **memory bounds safety**, whereas avoiding write-write data races between GPU threads (e.g., giving each thread a unique `out[gid]`) remains the kernel author's responsibility."
          }
        ]
      },
      {
        id: "ocp-fp8-fp4-and-std-ml",
        title: "Native OCP FP8/FP4 Types and Verified `std.ml` LLM Primitives",
        blocks: [
          {
            type: "p",
            text: "Alongside `Float16` (`_f16`) and `BFloat16` (`_bf16`), Demantoid includes first-class **OCP Microscaling FP8 and FP4** primitive types that work identically on every GPU and CPU—cutting LLM weight memory by 4× to 8× compared to `Float32`:"
          },
          {
            type: "table",
            caption: "Native OCP sub-byte floating-point types in Demantoid",
            headers: ["Type (Aliases)", "Literal / Constructor", "Storage", "Format & Dynamic Range"],
            rows: [
              ["`Float8E4M3` (`F8E4M3`, `FP8`)", "`1.5_f8`, `_f8e4m3`", "1 byte", "OCP E4M3FN (1s · 4e bias=7 · 3m), max ±448.0, NaN=`0x7F`/`0xFF`."],
              ["`Float8E5M2` (`F8E5M2`)", "`2.5_f8e5m2`", "1 byte", "OCP E5M2 (1s · 5e bias=15 · 2m), max ±57,344.0, IEEE Inf/NaN."],
              ["`Float4E2M1` (`F4E2M1`, `FP4`)", "`1.5_f4`, `_f4e2m1`", "1 byte (low 4b)", "OCP MXFP4 E2M1: 16 exact values `±{0, 0.5, 1, 1.5, 2, 3, 4, 6}`."],
              ["`Float4x2` (`FP4x2`)", "`Float4x2.pack(lo, hi)`", "1 byte (2 weights)", "Two packed `Float4E2M1` nibbles (`.lo`, `.hi`, `.to_u8`) — 8× smaller than `Float32`."]
            ]
          },
          {
            type: "p",
            text: "On top of `std.gpu`, `std.ml` ships **27 formally verified theorems** covering production LLM primitives—activations (`silu`, `gelu`, `relu`, `relu2`, `quick_gelu`, `swiglu`, `geglu`, `softcap`), transformer layers (`matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax`, `gqa_kv_head`), `adamw_step!`, and FP8/FP4 quantization (`quantize_fp8_e4m3`, `quantize_fp4x2`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_ml_fp8.dm — Verified `std.ml` LLM blocks + OCP FP8/FP4 (grounded in `examples/gpu_llm_demo.dm`)",
            doctest: true,
            code: "module Ch54MlFp8\n\nimport std.gpu\nimport std.ml\n\ndef main -> Int64\n  gate = [1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32]\n  up   = [2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32]\n  ffn  = ml.swiglu(gate, up)\n  normed = ml.rms_norm([3.0_f32, 4.0_f32], [1.0_f32, 1.0_f32])\n  mm     = ml.matmul([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32], [5.0_f32, 6.0_f32, 7.0_f32, 8.0_f32], 2, 2, 2)\n  probs  = ml.softmax([1.0_f32, 2.0_f32, 3.0_f32])\n  kv     = ml.gqa_kv_head(5, 8, 2)\n\n  f8: Float8E4M3    = 1.5_f8\n  f8_e5: Float8E5M2 = 2.5_f8e5m2\n  p4: Float4x2      = Float4x2.pack(1.5_f4, -4.0_f4)\n\n  puts \"ffn[0]=#{ffn[0]} rms[0]=#{normed[0]} mm[0]=#{mm[0]} top=#{ml.argmax(probs)} kv=#{kv} fp8=#{f8} e5=#{f8_e5} fp4=(#{p4.lo}, #{p4.hi})\"\n  0\nend"
          },
          {
            type: "code",
            lang: "dm",
            title: "ch54_quant_dispatch.dm — Capability-based `dispatch gpu` fallback + `Float8E4M3` / `Float4x2` quantization",
            doctest: true,
            code: "module Ch54QuantDispatchDemo\n\nimport std.gpu\nimport std.ml\n\ndef select_weight_format -> StrView\n  dispatch gpu\n    when cap(\"matrix_fp4\") then \"fp4x2\"\n    when cap(\"matrix_fp8\") then \"fp8_e4m3\"\n    else \"fp32_fallback\"\n  end\nend\n\ndef main -> Int64\n  weights = [1.5_f32, -2.0_f32, 0.5_f32, 4.0_f32]\n  fmt = select_weight_format\n\n  # Quantize FP32 weights to OCP FP8 (1 byte/weight) and packed FP4x2 (2 weights/byte)\n  q8 = ml.quantize_fp8_e4m3(weights)\n  r8 = ml.dequantize_fp8_e4m3(q8)\n  q4 = ml.quantize_fp4x2(weights)\n  r4 = ml.dequantize_fp4x2(q4, 4)\n\n  assert q8.size == 4_u64 && r8.size == 4_u64\n  assert q4.size == 2_u64 && r4.size == 4_u64\n  puts \"format=#{fmt} q8_bytes=#{q8.size} q4_bytes=#{q4.size}\"\n  0\nend",
            caption: "Verified with `dm check`. Selects the optimal quantization format via capability-only `dispatch gpu` and round-trips FP32 weights through OCP `Float8E4M3` (4× smaller) and `Float4x2` (8× smaller)."
          },
          {
            type: "callout",
            kind: "info",
            title: "OCP FP8/FP4 saturation, odd lengths, `ml.matmul` shapes & GPU vs. CPU execution",
            text: "Out-of-range values saturate cleanly to each OCP format's finite maximum (`Float8E4M3` clamps to `±448.0`; `Float4E2M1` clamps to `±6.0`). In `ml.quantize_fp4x2`, an odd input length pads the final byte's high nibble with `0.0_f4` (and `dequantize_fp4x2(q4, count)` trims back to the original `count`). Before calling `ml.matmul(a, b, m, n, k)`, ensure `a.len == m * k` and `b.len == k * n`. Finally, in `std.ml`, `GpuBufF32` kernels and `Gpu.launch`-backed wrappers (`silu`, `gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `adamw_step!`) execute on the active GPU backend (falling back cleanly to CPU), while host `Array[Float32]` helpers (`rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `argmax`, and quantization) run directly on CPU."
          },
          {
            type: "code",
            lang: "bash",
            title: "Verify and run `examples/gpu_llm_demo.dm` on live GPU or CI CPU fallback",
            code: "# 1. Prove all GPU bounds and std.ml invariants statically:\ndm verify std/gpu.dm && dm verify std/ml.dm && dm verify examples/gpu_llm_demo.dm\n\n# 2. Execute on detected NVIDIA / AMD / Intel GPU:\ndm run --verified examples/gpu_llm_demo.dm\n\n# 3. Deterministic CPU fallback for GPU-less CI runners:\nDEMANTOID_GPU_BACKEND=cpu dm run --verified examples/gpu_llm_demo.dm"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which vendor toolkits must be installed at compile time to build a Demantoid `gpu kernel def` targeting NVIDIA, AMD, and Intel GPUs?",
        options: [
          "CUDA (`nvcc`), ROCm (`hipcc`), and oneAPI (`icpx`)",
          "None — LLVM 23 emits PTX, AMDGCN, SPIR-V, and a host CPU fallback directly, and `demantoid-rt` loads drivers via `dlopen` at runtime",
          "Only CUDA (`nvcc`)",
          "Vulkan SDK and glslc"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid compiles kernels straight to `nvptx64`, `amdgcn`, `spirv64`, and host CPU via LLVM 23 with zero compile-time vendor SDKs."
      },
      {
        question: "What does `dm verify` automatically prove for every `GpuSlice[T]` access inside a `verified gpu kernel def`?",
        options: [
          "That floating-point rounding matches CPU bit-for-bit",
          "`GpuBoundsSafe` (`0 <= idx < slice.len`), using symbolic thread coordinate axioms like `gpu.id >= 0`",
          "That the GPU has at least 8 GB of VRAM",
          "Nothing; GPU kernels skip verification"
        ],
        answerIndex: 1,
        explanation:
          "Every `GpuSlice` read/write generates a `GpuBoundsSafe` obligation; omitting `return if i >= n` fails verification with a concrete counterexample."
      },
      {
        question: "Why does `dm check` reject `dispatch gpu when cap(\"cuda\")`?",
        options: [
          "Because `dispatch gpu` only runs on CPU",
          "Because `dispatch gpu` strictly enforces vendor-neutral hardware capabilities (`matrix_fp4`, `matrix_bf16`, `subgroup_shuffle`, etc.) to prevent vendor lock-in",
          "Because `cuda` must be capitalized",
          "Because `dispatch gpu` requires a `trusted` block"
        ],
        answerIndex: 1,
        explanation:
          "Vendor names (`cuda`, `rocm`, `nvidia`, `amd`, `intel`) are statically rejected so kernels remain portable across all GPU vendors."
      },
      {
        question: "How much memory does `Float4x2` use per pair of OCP FP4 (`Float4E2M1`) weights?",
        options: [
          "8 bytes",
          "4 bytes",
          "1 byte (two 4-bit nibbles `.lo` and `.hi`, giving 8× VRAM savings over `Float32`)",
          "2 bytes"
        ],
        answerIndex: 2,
        explanation:
          "`Float4x2` packs two 4-bit `Float4E2M1` values into 1 byte, cutting weight storage by 8× compared to 32-bit `Float32`."
      }
    ]
  }
];
