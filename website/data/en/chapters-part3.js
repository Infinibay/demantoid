// Demantoid Interactive Documentation — Part III: Formal Verification & LLVM 23 Performance
// Chapters 6 (`verificacion-formal`) & 7 (`optimizacion-llvm`)
// Loaded before `data/guide.js` via <script src="data/en/chapters-part3.js"></script>

window.DEMANTOID_CHAPTERS_P3_EN = [
  // ===========================================================================
  // CHAPTER 6: NATIVE FORMAL VERIFICATION (`dm verify`)
  // ===========================================================================
  {
    slug: "verificacion-formal",
    part: "verificacion-rendimiento",
    number: 6,
    title: "Native Formal Verification (dm verify)",
    shortTitle: "Formal Verification",
    level: "Advanced",
    readMinutes: 24,
    cardSummary:
      "Prove mathematically that critical functions never divide by zero, overflow, or violate invariants using the zero-dependency native verifier. Learn requires, ensures, where refinements, struct invariants, verified loops, and specs.lock step by step.",
    summary:
      "A practical, progressive guide to Demantoid's zero-dependency native verifier: from your first verified contract and concrete counterexamples to where refinements, division safety, bitwise proofs, struct invariants, McCarthy ROW arrays, verified while loops, ghost spec def + proof blocks, and anti-spec-gaming specs.lock.",
    badges: ["dm verify", "Pure Rust (0 deps)", "LIA + GMI", "McCarthy ROW", "specs.lock"],
    sections: [
      // -----------------------------------------------------------------------
      // 6.1 WHY FORMAL VERIFICATION?
      // -----------------------------------------------------------------------
      {
        id: "por-que-verificar",
        title: "Why Formal Verification? (Unit Tests vs. Mathematical Proofs)",
        blocks: [
          {
            type: "concept",
            why: "Unit tests only check the handful of inputs you think to write (say 5 or 50 cases). A single `Int64` has over 18 quintillion (`2^64`) values—leaving edge cases like `Int64::MIN / -1`, off-by-one slices, or missed upper bounds hidden until production.",
            when: "Mark high-stakes logic `verified total def`: money/fee math, bounds and index calculations, binary protocol parsers, ring buffers, schedulers, and access checks. Leave I/O, JSON formatting, and UI glue in regular `def` functions.",
            how: "Declare what a function guarantees using `ensures` and run `dm verify`. Demantoid's built-in pure-Rust solver checks **every reachable execution path and every possible input** simultaneously—and if a bug exists, it hands you an exact failing input (counterexample)."
          },
          {
            type: "p",
            text: "Start with a 10-line function that clamps any signed 64-bit integer into the range `[0, 100]`. Instead of guessing a few unit tests, we attach a single `ensures` postcondition and ask `dm verify` to prove it across all `2^64` inputs:"
          },
          {
            type: "code",
            lang: "dm",
            title: "clamp_ok.dm — Your first mathematically verified function",
            code: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  if v < 0\n    0\n  elsif v > 100\n    100\n  else\n    v\n  end\nend\n# $ dm verify clamp_ok.dm\n# VERIFIED clamp_ok.dm (module=Main, theorems=1/1, verifier=PASS, tcb_entries=0)",
            caption: "`verified` proves the postcondition across all 2^64 values of `v`; `total` also guarantees the function always terminates without trapping."
          },
          {
            type: "h3",
            text: "What happens when a subtle bug slips in?"
          },
          {
            type: "p",
            text: "Imagine a tiny typo: `elsif v > 1000` instead of `elsif v > 100`. A unit test suite checking `-5`, `0`, `50`, `100`, and `5000` would pass 100% green—yet `dm verify` catches the bug immediately and prints the exact failing value `v = 101`:"
          },
          {
            type: "compare",
            leftTitle: "clamp_bug.dm (typo: `v > 1000`)",
            leftLang: "dm",
            leftCode: "verified total def clamp_percentage(v: Int64) -> res: Int64\n  ensures res >= 0 && res <= 100\n\n  if v < 0\n    0\n  elsif v > 1000   # BUG: should be 100\n    100\n  else\n    v\n  end\nend",
            rightTitle: "Real output of `dm verify clamp_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `clamp_percentage`,\n   obligation `clamp_percentage_ensures_0`\n   [postcondition (`ensures`)]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: (if (v < 0) then ((0 >= 0) && (0 <= 100))\n         else (if (v > 1000) then ((100 >= 0) && (100 <= 100))\n               else ((v >= 0) && (v <= 100))))\n  counterexample: v = 101\n  --> clamp_bug.dm:2:3\n   |\n 2 |   ensures res >= 0 && res <= 100\n   |   ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Use formal contracts for real invariants, not tautologies",
            text: "Every `verified` function should prove something genuinely useful—bounds, overflow/division safety, alignment, conservation, or protocol framing. Avoid trivial 1-line wrappers whose `ensures` just repeats the body."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.2 PRECONDITIONS (`requires`), POSTCONDITIONS (`ensures`), AND `old(...)`
      // -----------------------------------------------------------------------
      {
        id: "contratos-requires-ensures",
        title: "Preconditions (`requires`), Postconditions (`ensures`), and `old(...)`",
        blocks: [
          {
            type: "concept",
            why: "Functions always carry implicit rules (\"discount cannot exceed 100%\", \"balance never disappears on failure\"). Comments go stale and runtime assertions fire too late—in production. Contracts make the compiler enforce both sides of the bargain.",
            when: "Add `requires` when the **caller** must establish a condition before calling; add `ensures` to promise what the **callee** returns or updates; use `old(...)` whenever a `mut` parameter or `@field` changes state.",
            how: "Name the return value (`-> res: T`) so `ensures` can refer to it. Inside `ensures`, `old(expr)` captures the value before the body ran, letting you prove exact state transitions (and even branch per `Result` variant with `ensures match res`)."
          },
          {
            type: "h3",
            text: "1. Pure function contract with named return (`-> res: T`)"
          },
          {
            type: "p",
            text: "In `apply_discount`, `requires` states what every caller must prove (percentage is at most 100 and price won't overflow multiplication), and `ensures res <= price` proves the discounted price can never exceed the original:"
          },
          {
            type: "code",
            lang: "dm",
            title: "apply_discount.dm — Caller obligation (`requires`) + callee promise (`ensures`)",
            code: "verified total def apply_discount(price: UInt64, pct: UInt64) -> res: UInt64\n  requires pct <= 100\n  requires price <= 1_000_000_000\n  ensures  res <= price\n\n  discount = (price * pct) / 100\n  price - discount\nend\n# $ dm verify apply_discount.dm\n# VERIFIED apply_discount.dm (module=Main, theorems=4/4, verifier=PASS, tcb_entries=0)"
          },
          {
            type: "h3",
            text: "2. State mutations with MVS `mut`, `old(...)`, and `ensures match`"
          },
          {
            type: "p",
            text: "When a function mutates parameters, `old(...)` lets you compare the state *before* and *after*. Notice the synergy with **MVS** ([Ch. 5](#guide/memoria-mvs-no-alloc)): because the compiler already forbids aliasing two `mut` arguments (`transfer!(mut a, mut a, 10)` fails `dm check`), you never need to write `requires from != to`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Real excerpt from `examples/02_verified_ledger.dm` — MVS `mut` + `old(...)` + `ensures match`",
            code: "type PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\n# MVS guarantees `mut from` and `mut to` never alias -> no `requires from != to`\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend",
            caption: "On `Ok(_)`, exact money conservation is proved mathematically; on `Err(_)`, both accounts are guaranteed completely untouched."
          },
          {
            type: "h3",
            text: "Quick reference: all verification clauses and modifiers"
          },
          {
            type: "p",
            text: "Every specification construct in Demantoid is first-class language syntax—no external macros or magic comments. Here is the complete toolbox we will walk through in this chapter:"
          },
          {
            type: "table",
            caption: "Summary of verification modifiers and contract clauses in Demantoid",
            headers: ["Clause / Modifier", "Where used", "What it guarantees", "Quick example"],
            rows: [
              ["`verified def`", "Function / `impl` method", "Proves `DivSafe`, `ExactCast`, `CallRequires`, `Ensures`, and `StructInvariant`.", "`verified def parse_port(s: StrView) -> Result[Port, StrView]`"],
              ["`total def`", "Function / `impl` method", "Proves guaranteed termination (bounded loops/recursion, no traps).", "`total def fib_step(a: UInt64, b: UInt64) -> UInt64`"],
              ["`verified total def`", "Function / `impl` method", "Full functional proof + finite termination; unlocks `willreturn` in LLVM.", "`verified total def transfer!(mut from: Account, mut to: Account, ...)`"],
              ["`requires <pred>`", "Function header", "Assumed inside the body; proved obligatorily at every call site.", "`requires from.balance >= amount`"],
              ["`ensures <pred>`", "Function header", "Proved on every return path; imported as a fact by callers.", "`ensures res >= 0 && res <= price`"],
              ["`old(<expr>)`", "Inside `ensures`", "Captures the pre-call value of a `mut` argument or `@field`.", "`ensures @free_count == old(@free_count) - 1`"],
              ["`-> res: T`", "Return signature", "Names the return value so `ensures` or `where` can constrain it.", "`-> fee: UInt64`"],
              ["`where`", "`type` alias or param/return", "Refinement type injected as `requires` on inputs and `ensures` on outputs.", "`type PositiveU64 = UInt64 where self > 0`"],
              ["`invariant <pred>`", "`struct` or `while`", "Data invariant preserved by methods, or inductive loop invariant.", "`invariant @head < N` / `invariant i <= CAPACITY`"],
              ["`decreases <expr>`", "`while` or recursive `def`", "Non-negative measure strictly dropping every step (`0 <= m' < m`).", "`decreases CAPACITY - i` / `decreases n`"],
              ["`forall k in a...b: <p>`", "Invariants & `ensures`", "Universal quantifier over a bounded range (`a...b` = `[a, b)`).", "`invariant forall k in 0...i: @used[k]`"],
              ["`spec def`", "Top-level / `impl`", "Pure mathematical ghost function over `Int`; 100% erased at compile time.", "`spec def total_supply -> Int`"],
              ["`proof { ... }`", "Verified function body", "Invokes verified inductive lemmas (`ProofLemma`); erased at runtime.", "`proof { Seq.lemma_sum_two_updates(...) }`"],
              ["`extern_spec`", "C FFI declaration", "Contracts at the C boundary (audited by `dm audit` as TCB).", "`ensures result >= -1`"]
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.3 REFINEMENT TYPES (`where`) AND "PARSE, DON'T VALIDATE"
      // -----------------------------------------------------------------------
      {
        id: "tipos-refinados-where",
        title: "Refinement Types (`where`) and \"Parse, Don't Validate\"",
        blocks: [
          {
            type: "concept",
            why: "Repeating `requires amount > 0` or `if port == 0` in ten functions clutters your codebase and invites forgetting one check. Refinement types bake the invariant directly into the type name.",
            when: "Use `type Name = Base where <pred>` for domain values with universal rules (`Port`, `BasisPoints`, `PositiveU64`), and inline `where` for one-off bounds (like `m: Int64 where 1 <= m <= 12`).",
            how: "Validate raw untrusted input **once** at the I/O boundary (CLI, HTTP, JSON) inside a `verified def`—no `trusted` block needed. Downstream, `dm verify` automatically treats parameter refinements as `requires` and return refinements as `ensures`, eliminating redundant runtime checks."
          },
          {
            type: "p",
            text: "Notice how `parse_port` validates raw text once under a plain `if val >= 1` guard. Because `dm verify` sees that guard, `Port.from(val)` is proved safe with **zero `trusted` code**, and every downstream function receiving `Port`, `PositiveU64`, or `BasisPoints` can rely on their bounds without re-checking:"
          },
          {
            type: "code",
            lang: "dm",
            title: "refinements_boundary.dm — Parse once at the boundary, trust mathematically everywhere",
            code: "type Port        = UInt16 where self >= 1\ntype BasisPoints = UInt64 where self <= 10_000\ntype PositiveU64 = UInt64 where self > 0\n\n# 1. Validate ONCE at the I/O boundary (zero `trusted` needed)\nverified def parse_port(raw: StrView) -> Result[Port, StrView]\n  val = try raw.trim.parse_u16.map_err(|_| \"not a valid u16\")\n  if val >= 1\n    Ok(Port.from(val)) # The verifier sees the `val >= 1` guard!\n  else\n    Err(\"port must be >= 1\")\n  end\nend\n\n# 2. Downstream functions rely on `PositiveU64` and `BasisPoints`\n#    without repeating `if amount == 0` or `if bps > 10_000`\nverified total def calculate_fee(\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> fee: UInt64\n  ensures fee <= amount\n\n  ((amount.to_u128 * bps.to_u128) / 10_000_u128).to_u64_exact\nend\n# $ dm verify refinements_boundary.dm\n# VERIFIED refinements_boundary.dm (module=Main, theorems=4/4, verifier=PASS, tcb_entries=0)",
            caption: "Under `dm build --verified -O3`, those same `where` predicates are handed to LLVM 23 as `range(iN lo, hi)` attributes (Ch. 7)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.4 AUTOMATIC DIVISION SAFETY & EXACT INTEGER CASTS
      // -----------------------------------------------------------------------
      {
        id: "division-anchos-casts",
        title: "Automatic Division Safety & Exact Integer Casts",
        blocks: [
          {
            type: "concept",
            why: "Integer division hides two instant CPU crashes (`x / 0` and signed `Int64::MIN / -1`, which overflows two's complement and fires a hardware `SIGFPE` trap), while naive integer narrowing silently truncates high bits in financial or sizing formulas.",
            when: "Division safety (`DivSafe`) activates automatically on **every `/` and `%`** inside verified code. Use widening (`.to_u128` / `.to_i128`) plus `.to_u64_exact` / `.to_i64_exact` whenever intermediate products could overflow 64 bits.",
            how: "For unsigned `/` and `%`, `dm verify` requires proving `rhs != 0`. For signed integers (`Int8`..`Int128`), it requires `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Calling `.to_u64_exact` emits an `ExactCast` obligation proving `0 <= expr <= UInt64::MAX`."
          },
          {
            type: "h3",
            text: "1. Signed division safety and the `Int64::MIN / -1` trap"
          },
          {
            type: "p",
            text: "Even when `b: NonZeroI64` rules out division by zero, `-Int64::MIN` (`+9223372036854775808`) does not fit in a signed 64-bit integer (`Int64::MAX = 9223372036854775807`). Compare the verified version against what happens when you forget that single guard:"
          },
          {
            type: "code",
            lang: "dm",
            title: "safe_div.dm — Ruling out both `b == 0` and `Int64::MIN / -1`",
            code: "type NonZeroI64 = Int64 where self != 0\n\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  res.to_int == a.to_int.trunc_div(b.to_int)\n\n  a / b\nend"
          },
          {
            type: "compare",
            leftTitle: "safe_div_bug.dm (missing `MIN / -1` guard)",
            leftLang: "dm",
            leftCode: "type NonZeroI64 = Int64 where self != 0\n\nverified total def safe_div_bug(\n  a: Int64,\n  b: NonZeroI64\n) -> res: Int64\n  ensures res.to_int == a.to_int.trunc_div(b.to_int)\n  a / b\nend",
            rightTitle: "Real output of `dm verify safe_div_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `safe_div_bug`,\n   obligation `safe_div_bug_div_safe_0` [division safety]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: ((b != 0) && !(((a == -9223372036854775808) && (b == -1))))\n  counterexample: a = -9223372036854775808, b = -1\n  --> safe_div_bug.dm:8:3\n   |\n 8 |   a / b\n   |   ^^^^^"
          },
          {
            type: "h3",
            text: "2. Widening to `UInt128` + narrowing with `.to_u64_exact`"
          },
          {
            type: "p",
            text: "In fee calculations like `amount * bps / 10_000`, multiplying two `UInt64` values directly can overflow 64 bits even though the final quotient always fits back in `UInt64`. Widen with `.to_u128`, divide safely, and let `.to_u64_exact` mathematically prove zero truncation:"
          },
          {
            type: "code",
            lang: "dm",
            title: "compute_fee.dm (`examples/02_verified_ledger.dm`) — Exact 128-to-64 narrowing",
            code: "type BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact # `ExactCast`: bps <= 10_000 ==> wide <= amount <= UInt64::MAX\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.5 BITWISE PROOFS, EXHAUSTIVE `match`, AND CALL-SITE `requires`
      // -----------------------------------------------------------------------
      {
        id: "bitwise-match-callsites",
        title: "Bitwise Proofs, Exhaustive `match`, and Call-Site `requires`",
        blocks: [
          {
            type: "concept",
            why: "Real systems code mixes bitmasks for page alignment and packet headers, pattern matching on ADTs/ranges, and layered helper functions. If a verifier couldn't reason through those, you would be forced to drop verification right where bugs are costliest.",
            when: "Use bitwise contracts for alignment, bitfields, and headers; use `case`/`match` for total domain dispatch; and structure parsers as small verified helpers whose `requires` propagate cleanly to callers.",
            how: "The solver natively models `&`, `|`, `^`, `<<`, `>>` (such as `(addr & (2^k - 1)) == addr % 2^k` and `(x & mask) <= mask`), tracks branch facts across `case`/`match` (Or-patterns, ranges, `Option`/`Result`/enums), and emits a `CallRequires` proof obligation at every call site."
          },
          {
            type: "h3",
            text: "1. Bitwise ↔ modulo alignment and mask upper bounds"
          },
          {
            type: "p",
            text: "Low-level code replaces expensive `% 4096` with `& 4095` and extracts header fields with masks and shifts. `dm verify` proves these bit-level identities directly (remember: Demantoid uses XOR `^` for bit inversion, not `~`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "bitwise_proofs.dm — Page alignment, masks, XOR, and IPv4 header sizing",
            code: "# Bitwise <-> modulo equivalence for 4 KiB page alignment\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\n# Mask bounds & left shifts: IPv4 IHL (4 bits) * 4 bytes <= 60 bytes\nverified total def ipv4_header_bytes(ver_ihl: UInt64) -> res: UInt64\n  ensures res <= 60_u64\n  (ver_ihl & 15_u64) << 2\nend\n\n# Self-XOR identity (Demantoid uses `^`, NOT `~`)\nverified total def clear_self_xor(x: UInt32) -> res: UInt32\n  ensures res == 0_u32\n  x ^ x\nend"
          },
          {
            type: "h3",
            text: "2. Exhaustive `case`/`match` over ranges, Or-patterns, and ADTs"
          },
          {
            type: "p",
            text: "Each branch of `case` or `match` injects its pattern condition into the solver context, supporting multi-value Or-patterns (`4, 6, 9, 11`), `in` membership, inline `where` refinements, and `Option`/`Result` ADTs:"
          },
          {
            type: "code",
            lang: "dm",
            title: "match_proofs.dm — Inline `where` + Or-patterns + `Option[T]` ADT matching",
            code: "verified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend\n\nverified total def unwrap_or_zero(opt: Option[Int64]) -> res: Int64\n  ensures match opt\n    when Some(v) then res == v\n    when None    then res == 0\n  end\n\n  match opt\n  when Some(v) then v\n  when None    then 0\n  end\nend"
          },
          {
            type: "h3",
            text: "3. Zero-copy packet parsing and call-site `requires` propagation"
          },
          {
            type: "p",
            text: "When `parse_port` calls `read_be_u16(pkt, 2)`, the verifier checks `read_be_u16`'s precondition (`offset + 2 <= buf.size`) using the earlier guard `return nil if pkt.size < 4`. If you forget that guard, `dm verify` rejects the call site before compilation:"
          },
          {
            type: "code",
            lang: "dm",
            title: "packet_callsite.dm — Proving slice bounds across helper calls",
            code: "verified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16\n  requires offset + 2 <= buf.size\n\n  hi = buf[offset].to_u16 << 8\n  lo = buf[offset + 1].to_u16\n  hi | lo\nend\n\nverified total def parse_port(pkt: Bytes) -> Option[UInt16]\n  return nil if pkt.size < 4\n  # Guard `pkt.size >= 4` automatically proves `2 + 2 <= pkt.size` (`CallRequires`)!\n  Some(read_be_u16(pkt, 2))\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Scaling up to full protocol parsers",
            text: "In `examples/05_zero_copy_packet_parser.dm`, chaining simple guards (`return Err(...) if pkt.size < 20` and `if total_len < ihl || total_len > pkt.size`) lets `dm verify` prove **7/7 theorems** across `parse_ethernet` → `parse_ipv4` → `parse_udp` → `inspect_dns_query`, eliminating *Heartbleed*-style over-reads at compile time."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.6 STRUCT INVARIANTS AND ARRAY THEORY (MCCARTHY ROW)
      // -----------------------------------------------------------------------
      {
        id: "invariantes-struct-arrays",
        title: "Struct Invariants and Array Theory (McCarthy ROW)",
        blocks: [
          {
            type: "concept",
            why: "Stateful containers like ring buffers, bounded counters, and slabs stay safe only when relationships between fields (`@head < N`, `@len <= N`) hold across every method—and writing to `arr[i]` must not silently overwrite `arr[j]`.",
            when: "Declare `invariant` inside any `struct` whose fields must obey persistent rules (including structs nested inside larger drivers). Use array contracts whenever indexed mutations must preserve untouched slots.",
            how: "On entry to every verified method, `dm verify` **assumes** the struct's invariants (and nested structs' invariants); on every return path, it **proves** `StructInvariant`. Array accesses use McCarthy's Read-Over-Write (ROW) axiom: `select(store(arr, i, v), j)` equals `v` when `i == j` and `select(arr, j)` when `i != j`."
          },
          {
            type: "h3",
            text: "1. Struct invariants in action: `FixedRingBuf[T, const N]`"
          },
          {
            type: "p",
            text: "Inside `FixedRingBuf` (from `examples/04_baremetal_uart_ringbuf.dm`), the three `invariant` clauses are assumed true when `push!` starts and must be re-proved before it returns. Notice how linear wraparound (`if @len < dist`) avoids `%` while keeping the proof instant—and if a larger `UartDriver` embeds two `FixedRingBuf` fields, `dm verify` automatically assumes and preserves those nested invariants too:"
          },
          {
            type: "code",
            lang: "dm",
            title: "ringbuf_invariant.dm — Verified `FixedRingBuf[T, const N]` (`examples/04_baremetal_uart_ringbuf.dm`)",
            code: "struct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  verified total def push!(byte: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n\n    # Linear wraparound (no `%`): solver proves `0 <= tail < N` and `@len + 1 <= N`\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n\n    @data[tail] = byte\n    @len += 1\n    true\n  end\nend"
          },
          {
            type: "h3",
            text: "2. Array Theory (McCarthy ROW): why `i != j` is required"
          },
          {
            type: "p",
            text: "MVS guarantees that two different `mut` array parameters never alias, **but two integer indices `i` and `j` into the same array can still be equal**. By McCarthy's Read-Over-Write axiom, reading `arr[j]` after writing `arr[i] = v` only returns `old(arr[j])` if you explicitly prove `i != j`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "row_disjoint.dm — Proving a write to `arr[i]` leaves `arr[j]` untouched",
            code: "# McCarthy ROW axiom: select(store(arr, i, v), j) == ite(i == j, v, select(arr, j))\nverified total def write_preserves_other(\n  mut arr: FixedArray[Int64, 4],\n  i: Size,\n  j: Size,\n  v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 && i != j\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend"
          },
          {
            type: "h3",
            text: "Counterexamples: violated invariant & aliased index"
          },
          {
            type: "p",
            text: "Forget a guard before mutating a bounded counter, or omit `i != j` on an array write, and `dm verify` catches both immediately with concrete counterexamples:"
          },
          {
            type: "compare",
            leftTitle: "broken_struct_and_array.dm (2 violations)",
            leftLang: "dm",
            leftCode: "struct BoundedCounter\n  val: UInt64\n  limit: UInt64\n\n  invariant @limit > 0\n  invariant @val <= @limit\nend\n\nimpl BoundedCounter\n  verified total def inc_unsafe!\n    @val += 1 # Missing `requires @val < @limit`\n  end\nend\n\nverified total def write_then_read_aliased(\n  mut arr: FixedArray[Int64, 4],\n  i: Size, j: Size, v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 # Missing `i != j`!\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend",
            rightTitle: "Real output of `dm verify broken_struct_and_array.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (fn `BoundedCounter.inc_unsafe!`,\n   obligation `BoundedCounter.inc_unsafe!_struct_inv_1`\n   [struct invariant for `BoundedCounter`]):\n  goal: ((self with { val: (self.val + 1) }).val\n         <= (self with { val: (self.val + 1) }).limit)\n  counterexample: self.limit = 1, self.val = 1\n  --> broken_struct_and_array.dm:6:13\n\nerror: formal verification failed in Demantoid native verifier\n  (fn `write_then_read_aliased`,\n   obligation `write_then_read_aliased_ensures_0` [postcondition]):\n  goal: (select(store(arr, i, v), j) == select(arr, j))\n  counterexample: i = 0, j = 0, v = -1\n  --> broken_struct_and_array.dm:20:3"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.7 VERIFIED `while` LOOPS AND BOUNDED RECURSION
      // -----------------------------------------------------------------------
      {
        id: "bucles-while-recursion",
        title: "Verified `while` Loops (`invariant`, `decreases`, `forall`) and Recursion",
        blocks: [
          {
            type: "concept",
            why: "Loops and recursion can execute millions of times—or hang forever. Testing 10 iterations cannot prove a loop stays in bounds at 10 million iterations or terminates on every input.",
            when: "Required whenever a `verified total def` contains a `while` loop or calls itself recursively. (Loops that only perform I/O or logging belong in regular `def` functions outside `verified`.)",
            how: "Instead of unrolling loops, `dm verify` uses **mathematical induction** via three proof obligations: Initiation (true before iteration 1), Preservation (true after one step), and Termination (`decreases` stays `>= 0` and strictly drops). Recursive verified functions also require a `decreases` measure."
          },
          {
            type: "p",
            text: "Every verified `while` loop is proved for **all possible iteration counts** by checking exactly three obligations:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Initiation (`LoopInvariantInit`):** the state right before the `while` must entail every `invariant` prior to the first iteration.",
              "**Preservation (`LoopInvariantPreserve`):** assuming an arbitrary state satisfying `invariant && cond`, running one iteration (including any `next` jump) must re-establish `invariant`. An early `return` inside the loop proves `ensures` and struct invariants directly; a `break` carries its branch facts to the code after the loop.",
              "**Termination (`LoopDecreases`):** the `decreases m` integer measure must satisfy `0 <= m_after < m_before` on every continuing iteration—proving the loop can never hang. Recursive `verified`/`total` functions enforce the exact same rule via `decreases` in the function header."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Critical range rule in `forall`: `0...i` (exclusive) vs `0..i` (inclusive)",
            text: "In Demantoid, `a...b` is half-open `[a, b)` and `a..b` is inclusive `[a, b]` ([Ch. 2](#guide/sintaxis-ergonomia)). In a loop scanning `i = 0, 1, ..., CAPACITY - 1`, before checking slot `i` you have only inspected `0, 1, ..., i - 1`—so write **`invariant forall k in 0...i: @used[k]`**. At entry (`i = 0`), `0...0` is empty (vacuously true). Writing `0..i` makes `0..0` include `k = 0`, demanding proof of `@used[0]` before inspecting it and immediately failing `LoopInvariantInit`."
          },
          {
            type: "h3",
            text: "1. Verified `while` loop with `forall k in 0...i`: `FixedSlab.alloc!`"
          },
          {
            type: "p",
            text: "In this real slab allocator from `examples/06_slab_allocator_and_ffi.dm`, notice how `forall k in 0...i: @used[k]` proves the fallback `nil` after the loop is mathematically unreachable whenever `@free_count > 0`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "slab_alloc_loop.dm (`examples/06_slab_allocator_and_ffi.dm`) — Inductive `while` loop",
            code: "struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE >= 8 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nimpl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]\n  verified total def alloc! -> res: BlockToken?\n    ensures match res\n      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n\n    return nil if @free_count == 0\n\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return BlockToken.new(index: i)\n      end\n      i += 1\n    end\n    nil # Unreachable: `@free_count > 0` and `forall k in 0...CAPACITY: @used[k]` contradict!\n  end\nend"
          },
          {
            type: "h3",
            text: "2. Verified recursion with `decreases`"
          },
          {
            type: "p",
            text: "For recursive verified functions, attach `decreases` to the header so `dm verify` proves every recursive call strictly approaches zero:"
          },
          {
            type: "code",
            lang: "dm",
            title: "sum_up_to.dm — Proved terminating recursion with `decreases n`",
            code: "# Mandatory `decreases n` proves 0 <= n - 1 < n on every recursive call\nverified total def sum_up_to(n: UInt64) -> res: UInt64\n  requires n <= 1_000\n  ensures  res >= n\n  decreases n\n\n  if n == 0 then 0 else n + sum_up_to(n - 1) end\nend"
          },
          {
            type: "h3",
            text: "Counterexamples: the 3 classic loop & recursion mistakes"
          },
          {
            type: "p",
            text: "Here are the real `dm verify` diagnostics for (1) writing inclusive `0..i` instead of `0...i`, (2) writing a non-inductive invariant (`acc += 2` with `invariant acc == i`), and (3) omitting `decreases` on a recursive function:"
          },
          {
            type: "compare",
            leftTitle: "broken_loops_and_rec.dm (3 classic mistakes)",
            leftLang: "dm",
            leftCode: "# 1) Inclusive range `0..i` -> false on entry (i = 0)\nverified total def bad_forall_inclusive(\n  arr: FixedArray[Bool, 4]\n) -> res: Bool\n  i: Size = 0\n  while i < 4\n    invariant i <= 4\n    invariant forall k in 0..i: arr[k] # BUG: must be 0...i\n    decreases 4 - i\n    return false if !arr[i]\n    i += 1\n  end\n  true\nend\n\n# 2) Non-inductive step: `acc += 2` breaks `acc == i`\nverified total def non_inductive_loop(n: UInt64) -> res: UInt64\n  requires n <= 100\n  i: UInt64 = 0\n  acc: UInt64 = 0\n  while i < n\n    invariant i <= n\n    invariant acc == i\n    decreases n - i\n    acc += 2\n    i += 1\n  end\n  acc\nend\n\n# 3) Recursion without `decreases`\nverified total def rec_no_decreases(n: UInt64) -> res: UInt64\n  ensures res >= 0\n  if n == 0 then 0 else rec_no_decreases(n - 1) + 1 end\nend",
            rightTitle: "Real `dm verify` outputs",
            rightLang: "text",
            rightCode: "# Error 1 — Initiation failure (`0..0` = `0..(0 + 1)`):\nerror: formal verification failed (fn `bad_forall_inclusive`,\n  obligation `bad_forall_inclusive_loop_inv_init_1`\n  [loop invariant initiation]):\n  goal: (forall __q_k_7 in 0..(0 + 1): select(arr, __q_k_7))\n\n# Error 2 — Inductive preservation failure:\nerror: formal verification failed (fn `non_inductive_loop`,\n  obligation `non_inductive_loop_loop_inv_preserve_3`\n  [loop invariant preservation]):\n  goal: (let __let_20 = (__while_acc_16 + 2);\n         (let __let_21 = (__while_i_17 + 1); (__let_20 == __let_21)))\n  counterexample: n = 1, __while_acc_16 = 0, __while_i_17 = 0\n\n# Error 3 — Recursion missing termination measure:\nerror: recursive verified/total function `rec_no_decreases`\n  requires a `decreases` termination measure\n  --> broken_loops_and_rec.dm:33:25"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.8 GHOST MODELS (`spec def`) AND INDUCTIVE `proof { ... }` BLOCKS
      // -----------------------------------------------------------------------
      {
        id: "spec-def-y-proof",
        title: "Ghost Models (`spec def`) and Inductive `proof { ... }` Blocks",
        blocks: [
          {
            type: "concept",
            why: "Global properties—like \"the sum of every account balance in a ledger never changes during a transfer\"—span an entire collection. Recomputing that sum at runtime on every transaction would cost O(n) CPU time.",
            when: "Write a `spec def` to define a mathematical model over a collection (`.sum`, `.count`), and add a `proof { ... }` block when the solver needs an explicit inductive lemma connecting individual element updates to that global total.",
            how: "Both `spec def` (using unbounded mathematical `Int`) and `proof { ... }` are **ghost code**: completely erased before LLVM IR emission (0 bytes, 0 runtime cycles). Crucially, `proof { ... }` is mathematically checked—it is never an unchecked `trusted` bypass."
          },
          {
            type: "callout",
            kind: "verified",
            title: "`proof { ... }` is NOT `trusted` in disguise",
            text: "A `proof` block **never** introduces unchecked axioms. When lowering `Seq.lemma_sum_two_updates(seq, i, d1, j, d2)` to VIR, `demantoid-verify` emits a `ProofLemma` obligation requiring proof that: (1) `0 <= i < seq.size`, (2) `0 <= j < seq.size`, (3) `i != j`, and (4) the real mutations applied to both indices match `d1` and `d2` exactly. Only after proving all four does the solver receive `sum(seq_after) == sum(seq_before) + d1 + d2`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Verified global conservation (`examples/02_verified_ledger.dm`)",
            code: "struct Ledger\n  accounts: Array[Account]\nend\n\nimpl Ledger\n  # Ghost mathematical model: 0 bytes and 0 instructions at runtime\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(\n    i: Size,\n    j: Size,\n    amount: PositiveU64\n  ) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      # Emits `ProofLemma` checking bounds, `i != j`, and exact deltas (-amount, +amount)\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n\n    Ok(Unit)\n  end\nend"
          },
          {
            type: "h3",
            text: "Proof that `proof { ... }` cannot be fooled"
          },
          {
            type: "p",
            text: "Remove `requires i != j` or accidentally add `+amount` to both accounts instead of subtracting from one, and `dm verify` rejects both with exact counterexamples:"
          },
          {
            type: "compare",
            leftTitle: "invalid_proof.dm (missing `i != j` and broken sum)",
            leftLang: "dm",
            leftCode: "# Case A: missing `requires i != j` -> `ProofLemma` fails\nverified total def transfer_missing_neq!(\n  i: Size, j: Size, amount: PositiveU64\n)\n  requires i < @accounts.size && j < @accounts.size\n  requires @accounts[i].balance >= amount\n  requires @accounts[j].balance + amount <= UInt64::MAX\n  ensures  total_supply == old(total_supply)\n\n  @accounts[i].balance -= amount\n  @accounts[j].balance += amount\n  proof {\n    Seq.lemma_sum_two_updates(\n      @accounts.view, i, -amount.to_int, j, amount.to_int\n    )\n  }\nend\n\n# Case B: adds `+amount` to both accounts -> breaks conservation\nverified total def transfer_broken_sum!(\n  i: Size, j: Size, amount: PositiveU64\n)\n  requires i < @accounts.size && j < @accounts.size\n  requires i != j\n  requires @accounts[i].balance + amount <= UInt64::MAX\n  requires @accounts[j].balance + amount <= UInt64::MAX\n  ensures  total_supply == old(total_supply)\n\n  @accounts[i].balance += amount\n  @accounts[j].balance += amount\n  proof {\n    Seq.lemma_sum_two_updates(\n      @accounts.view, i, amount.to_int, j, amount.to_int\n    )\n  }\nend",
            rightTitle: "Real output of `dm verify invalid_proof.dm`",
            rightLang: "text",
            rightCode: "# Case A — `ProofLemma` rejected since i == j is possible:\nerror: formal verification failed in Demantoid native verifier\n  (fn `Ledger.transfer_missing_neq!`,\n   obligation `Ledger.transfer_missing_neq!_proof_lemma_0`\n   [proof lemma `Seq.lemma_sum_two_updates`]):\n  counterexample: i = 0, j = 0, amount = 1, self.accounts.size = 1\n\n# Case B — `ensures` rejected because total_supply grows by 2*amount:\nerror: formal verification failed in Demantoid native verifier\n  (fn `Ledger.transfer_broken_sum!`,\n   obligation `Ledger.transfer_broken_sum!_ensures_0`\n   [postcondition (`ensures`)]):\n  goal: (Ledger.total_supply(...) == Ledger.total_supply(self))\n  counterexample: i = 0, j = 1, amount = 1, self.accounts.size = 2"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.9 UNDER THE HOOD: PURE-RUST SOLVER, `--emit-cert`, `specs.lock`, AND BOUNDARIES
      // -----------------------------------------------------------------------
      {
        id: "arquitectura-certificados-fronteras",
        title: "Under the Hood: Pure-Rust Solver, `--emit-cert`, `specs.lock`, and Honest Boundaries",
        blocks: [
          {
            type: "concept",
            why: "External SMT solvers (like Z3 or CVC5) pull in heavy C++ dependencies and version drift, while large teams—and AI coding agents—face ***spec gaming***: \"fixing\" a failing proof by silently weakening an `ensures` or wrapping a function in `trusted`.",
            when: "Emit `.vir.txt` certificates (`--emit-cert`) for audits and compliance reviews, and enforce `--check-lock specs.lock` in CI on every PR touching verified modules.",
            how: "`demantoid-verify` compiles AST → pure functional VIR and solves all 10 `ObligationKind` classes in pure Rust (0 external deps) with deterministic rational Simplex + GMI cuts + bitwise + ROW + ADTs. `specs.lock` checks a canonical SHA-256 over every contract and TCB boundary before the solver runs."
          },
          {
            type: "h3",
            text: "1. The 4-stage pure-Rust verification pipeline (0 external dependencies)"
          },
          {
            type: "p",
            text: "When you run `dm verify` (or `dm build --verified`), code already type-, MVS-, view-, and `no_alloc`-checked by `demantoid-typeck` passes through four deterministic stages inside `crates/demantoid-verify`:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**AST → pure functional VIR (`vir.rs`):** because **MVS** guarantees disjoint `mut` parameters at compile time, imperative mutations (`from.balance -= amount`, `@data[tail] = byte`) lower without *separation logic* or *heap frames* into pure `VirExpr` terms (`Let`, `Ite`, `StructUpdate`, `Ctor`/`IsVariant`/`CtorArg`, `Select`/`Store`, `ForallRange`, `CountBool`, `SeqSum`).",
              "**Obligation generation (`VirObligation`):** each verified function emits explicit theorems (`assumptions ⊢ goal`) across the 10 `ObligationKind` classes below.",
              "**Multi-theory native solver (`solver.rs` + `simplex.rs` + `bigint.rs`):** checks `assumptions ∧ ¬goal` for unsatisfiability using symbolic case splitting, exact **LIA** (Dutertre–de Moura rational Simplex over arbitrary-precision `BigInt`/`BigRat` + GCD tightening + **Gomory Mixed-Integer (GMI) cuts** + *Branch-and-Bound*), **bitwise**, **ADTs**, **McCarthy ROW arrays**, **EUF congruence**, and bounded `forall`.",
              "**Counterexamples & certificates:** if every branch is `UNSAT`, the theorem is `[PROVED]`; if any branch is `SAT`, the solver evaluates its model into a concrete source-located counterexample."
            ]
          },
          {
            type: "table",
            caption: "The 10 obligation classes (`ObligationKind`) checked by `demantoid-verify`",
            headers: ["ObligationKind", "Diagnostic label", "What it proves mathematically"],
            rows: [
              ["`DivSafe`", "`division safety`", "Every `/` and `%` avoids zero divisors and signed `IntN::MIN / -1` overflow."],
              ["`CallRequires`", "`call precondition for <fn>`", "Every call site satisfies all `requires` and `where` refinements of the callee."],
              ["`Decreases`", "`termination (decreases) for <fn>`", "Every recursive call strictly decreases its termination measure (`0 <= m_rec < m_caller`)."],
              ["`ExactCast`", "`exact integer cast bounds`", "Narrowing casts (`.to_u64_exact` / `.to_i64_exact`) fit in the target type without truncation."],
              ["`Ensures`", "`postcondition (ensures)`", "Every return path satisfies each `ensures` clause and return `where` refinement."],
              ["`StructInvariant`", "`struct invariant for <S>`", "Verified methods preserve every direct and nested struct `invariant`."],
              ["`LoopInvariantInit`", "`loop invariant initiation`", "Each `while` `invariant` holds upon entering the loop."],
              ["`LoopInvariantPreserve`", "`loop invariant preservation`", "Assuming `invariant && cond`, one iteration (and every `next`) preserves `invariant`."],
              ["`LoopDecreases`", "`loop termination (decreases)`", "The loop `decreases` measure strictly decreases and stays `>= 0`."],
              ["`ProofLemma`", "`proof lemma <name>`", "Arguments to a lemma inside `proof { ... }` satisfy all its hypotheses."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Proven at scale: 319+ theorems in `std/` and 49 in `examples/`",
            text: "The native pure-Rust verifier proves over **319 theorems** across **44 `std/` modules** and verifies the repository's flagship examples end-to-end: `examples/02_verified_ledger.dm` (**9/9** in ~26 ms), `examples/04_baremetal_uart_ringbuf.dm` (**16/16**), `examples/05_zero_copy_packet_parser.dm` (**7/7**), and `examples/06_slab_allocator_and_ffi.dm` (**17/17**)."
          },
          {
            type: "h3",
            text: "2. Audit certificates (`--emit-cert`) and anti-spec-gaming (`specs.lock`)"
          },
          {
            type: "p",
            text: "Use `--emit-cert <dir>` to archive human-readable `<Module>.vir.txt` proof reports, and `--lock-specs` / `--check-lock` to freeze the SHA-256 fingerprint of every contract, invariant, and `trusted`/`extern_spec` boundary in CI:"
          },
          {
            type: "compare",
            leftTitle: "Real certificate (`--emit-cert`) for `02_verified_ledger.dm`",
            leftLang: "text",
            leftCode: "$ dm verify examples/02_verified_ledger.dm --emit-cert /tmp/certs\nVERIFIED examples/02_verified_ledger.dm\n  (module=VerifiedLedger, theorems=9/9, verifier=PASS, tcb_entries=0)\n\n# /tmp/certs/VerifiedLedger.vir.txt (real excerpt):\n# Demantoid Native Formal Verification Certificate (module `VerifiedLedger`)\n# Engine: demantoid-verify pure-Rust exact LIA + GMI + Bitwise + MVS\n# Obligations: 9\n\n[PROVED] safe_div_div_safe_0 (division safety, 4 branches):\n  ((b != 0) && !(((a == -9223372036854775808) && (b == -1))))\n[PROVED] compute_fee_exact_cast_0 (exact integer cast bounds, 2 branches):\n  ((0 <= ((amount * bps) / 10000)) && (((amount * bps) / 10000) <= 18446744073709551615))\n[PROVED] compute_fee_ensures_0 (postcondition (`ensures`), 1 branch):\n  (let __let_11 = ((amount * bps) / 10000); (__let_11 <= amount))\n[PROVED] Ledger.transfer_by_index!_proof_lemma_0\n  (proof lemma `Seq.lemma_sum_two_updates`, 4 branches): ...\n[PROVED] Ledger.transfer_by_index!_ensures_0\n  (postcondition (`ensures`), 6 branches): ...\n\n# Summary: 9/9 proved in 26.34 ms",
            rightTitle: "Real anti-spec-gaming lock (`--lock-specs` / `--check-lock`)",
            rightLang: "bash",
            rightCode: "# 1. Generate specs.lock after human review of contracts:\n$ dm verify clamp.dm --lock-specs specs/clamp.lock\nLOCKED specs.lock -> specs/clamp.lock\n  (972f56bb387f9ffec9c00866ec552e0e4fd40fcd81edab809970592bcd336567)\nVERIFIED clamp.dm (module=Main, theorems=1/1, verifier=PASS, tcb_entries=0)\n\n# 2. Someone weakens `ensures res >= 0 && res <= 100` to `ensures res >= 0`\n# 3. In CI, `--check-lock` aborts before compilation:\n$ dm verify clamp.dm --check-lock specs/clamp.lock\nerror: specs.lock mismatch! Contracts or trusted boundaries changed.\n  expected: 972f56bb387f9ffec9c00866ec552e0e4fd40fcd81edab809970592bcd336567\n  actual:   98143cd56c5404c0c90b5cfae6794c103f5582ae086f3d76772b40ff422f97ef"
          },
          {
            type: "h3",
            text: "3. Honest boundaries: what belongs in `verified` vs. regular code"
          },
          {
            type: "table",
            caption: "What `demantoid-verify` proves natively vs. what should stay outside `verified`",
            headers: ["Domain / Construct", "Support in `dm verify`", "Design recommendation"],
            rows: [
              ["Exact integer arithmetic (`Int8..64`, `UInt8..64`, `Size`, `Int` in `spec`), LIA, GMI, `/` and `%`", "**Full native**", "Ideal core for accounting, indices, protocols, calendars, and bounds."],
              ["Bitwise (`&`, `|`, `^`, `<<`, `>>`), power-of-2 alignment, masks", "**Full native**", "Perfect for MMIO drivers, binary parsers, and bitfields."],
              ["MVS structs, direct/nested invariants, `FixedArray`/`Array`/`Bytes` (McCarthy ROW)", "**Full native**", "Use disjoint indices (`i != j`) and linear arithmetic in ring buffers."],
              ["ADTs (`Option`/`Result`/enums), Or/Range `match`, `while` with `invariant`/`decreases`/`forall`, recursion with `decreases`", "**Full native**", "Use `0...i` (exclusive) in `forall` and always bound `decreases`."],
              ["`spec def` (`.sum`, `.count`) and `proof { Seq.lemma_sum_two_updates }`", "**Full native**", "Global conservation and free-slot counting at zero runtime cost."],
              ["IEEE 754 floating point (`Float32`/`Float64`)", "**Outside SMT core**", "Keep floating-point math in regular functions; verify indices/sizes in `verified total def` helpers (like `std.core.simd`)."],
              ["Heap `String`/`StrView` operations (regex, formatting, JSON) and I/O / sockets", "**Opaque (outside `verified`)**", "Separate I/O and text parsing from mathematical logic; validate once at the boundary with \"Parse, Don't Validate\"."],
              ["Unannotated `while` loops without `invariant`/`decreases` or unbounded recursion", "**Rejected in `verified total`**", "Add an invariant and `decreases` measure, or keep the loop in a regular function outside `verified`."],
              ["Direct C FFI calls", "**Via `extern_spec`**", "Isolate inside RAII wrappers with `trusted(reason: ...)` and audit with `dm audit` ([Ch. 8](#guide/c-ffi-auditoria))."]
            ]
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why does `dm verify` reject `a / b` when `a: Int64` and `b: NonZeroI64` if `requires !(a == Int64::MIN && b == -1)` is missing?",
        options: [
          "Because `NonZeroI64` only works for unsigned integers",
          "Because in 64-bit two's complement `Int64::MIN / -1` overflows and triggers a hardware trap (`#DE` / `SIGFPE`), so `DivSafe` requires ruling out that pair",
          "Because `/` is not supported in `verified total def` functions",
          "Because `b` must be a power of 2"
        ],
        answerIndex: 1,
        explanation:
          "The `DivSafe` obligation for signed integers checks `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. Without that guard, `dm verify` produces the exact counterexample `a = -9223372036854775808, b = -1`."
      },
      {
        question: "In a `while i < CAPACITY` loop starting at `i = 0`, why does `invariant forall k in 0..i: @used[k]` fail `LoopInvariantInit` while `0...i` succeeds?",
        options: [
          "Because `..` is not valid inside `forall`",
          "Because `0..0` is inclusive (`[0, 0]`) and demands proving `@used[0]` before inspecting it, whereas `0...0` is the empty range `[0, 0)` (vacuously true)",
          "Because `0...i` disables the initiation check",
          "Because `0..i` only accepts constant literals"
        ],
        answerIndex: 1,
        explanation:
          "In Demantoid `a...b` is half-open `[a, b)` and `a..b` is inclusive `[a, b]`. Upon entering with `i = 0`, the already-inspected indices are `0...0` (none); `0..0` includes `k = 0`."
      },
      {
        question: "After executing `arr[i] = v` on a `FixedArray[Int64, 4]`, what precondition does `dm verify` need (by the McCarthy ROW axioms) to prove `ensures arr[j] == old(arr[j])`?",
        options: [
          "None, because MVS always guarantees `i` and `j` are distinct",
          "`requires i != j` (in addition to both indices being in bounds), since `select(store(arr, i, v), j)` equals `v` when `i == j`",
          "`requires v == 0`",
          "Wrapping `arr[j]` in a `trusted` block"
        ],
        answerIndex: 1,
        explanation:
          "MVS guarantees disjointness between distinct `mut` parameters, but two integer indices `i` and `j` into the same array can still be equal (`i = 0, j = 0`). The ROW axiom requires `i != j`."
      },
      {
        question: "What happens if you write a `proof { Seq.lemma_sum_two_updates(...) }` block inside a function that omitted `requires i != j` or violates total conservation?",
        options: [
          "`proof` acts like `trusted` and forces the proof to pass",
          "`dm verify` rejects the program: it first checks all lemma hypotheses (`ProofLemma`: bounds, `i != j`, and exact deltas) and then verifies `ensures`",
          "The code compiles but throws an exception at runtime",
          "It is only checked when `--emit-cert` is passed"
        ],
        answerIndex: 1,
        explanation:
          "`proof { ... }` is never `trusted` in disguise: it emits a `ProofLemma` obligation verified by the solver and is completely erased at compile time."
      },
      {
        question: "What is the purpose of `dm verify app.dm --check-lock specs/app.lock` in a CI pipeline?",
        options: [
          "Verifying that the resulting binary does not exceed 1 MB",
          "Preventing *spec gaming* by checking that the canonical SHA-256 hash of all contracts, invariants, and TCB boundaries matches the approved lockfile exactly",
          "Pinning the LLVM version used to compile",
          "Automatically synthesizing `while` loop invariants"
        ],
        answerIndex: 1,
        explanation:
          "`specs.lock` freezes the SHA-256 fingerprint of all contracts and `trusted`/`extern_spec` entries; if someone weakens an `ensures`, `--check-lock` fails immediately even before running the solver."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 7: VERIFICATION-DRIVEN OPTIMIZATIONS AND LLVM 23
  // ===========================================================================
  {
    slug: "optimizacion-llvm",
    part: "verificacion-rendimiento",
    number: 7,
    title: "Verification-Driven Optimizations and Maximum Performance in LLVM 23",
    shortTitle: "LLVM 23 Optimization",
    level: "Advanced",
    readMinutes: 19,
    cardSummary:
      "See how formal proofs, where refinements, MVS exclusivity, and no_alloc translate into faster LLVM 23 machine code via @llvm.assume, range attributes, nsw/nuw, portable Vec SIMD, dispatch cpu, and dm bench.",
    summary:
      "How every contract proved by demantoid-verify, every where refinement, MVS rules, and no_alloc translate inside demantoid-opt and LLVM 23 into @llvm.assume, range(iN lo, hi), nsw/nuw, noalias, willreturn, nofree, nosync, portable SIMD (std.core.simd & Vec[T, N]), dispatch cpu, auto-parallelism, and multi-tier benchmarking with dm bench.",
    badges: ["LLVM 23", "@llvm.assume", "range(iN)", "SIMD", "dm bench"],
    sections: [
      // -----------------------------------------------------------------------
      // 7.1 INTERACTIVE PIPELINE
      // -----------------------------------------------------------------------
      {
        id: "pipeline-verificacion-llvm",
        title: "From the Formal Verifier to the LLVM 23 Optimizer",
        blocks: [
          {
            type: "concept",
            why: "In most languages, adding contracts, domain checks, or safety invariants slows programs down. In Demantoid the relationship flips: **the more you prove statically, the more mathematical facts LLVM 23 receives—making your binary smaller and faster**.",
            when: "Use `dm run` (`-O1`, runtime contracts active) while iterating locally, then build releases with `dm build --verified -O2` or `-O3` so proven contracts strip runtime checks and unlock full IR optimization.",
            how: "`demantoid-opt` folds proven comparisons and computes call-graph purity (`memory(none)`, `willreturn`, `nofree`, `nosync`), then `demantoid-codegen-llvm` emits sound `@llvm.assume`, `range(iN lo, hi)`, `noalias`, and `nsw`/`nuw` hints for LLVM 23 + LTO."
          },
          {
            type: "pipeline",
            title: "Interactive pipeline: From `.dm` contracts to a native LLVM 23 binary"
          },
          {
            type: "p",
            text: "When you compile with `dm build --verified -O2` (or `-O3` / `-Ofast`), the compiler chains three engines in sequence:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**`demantoid-opt` (`passes.rs` + `analysis.rs`):** runs up to 3 fixed-point AST rounds (constant folding, intra-block propagation, algebraic simplification, elimination of dead comparisons proved by `where` refinements via `simplify_verified_bounds_fn`, dead function elimination) followed by a parallel interprocedural analysis (multi-threaded when `>= 16` functions) computing purity, `willreturn`, `nofree`, `nosync`, `noalias`, `IntRangeBound`, vectorizable loops, and parallel reductions.",
              "**`demantoid-codegen-llvm` (`lib.rs`):** elides redundant runtime checks for already-proved contracts and injects 100% *sound* facts into LLVM 23 IR (`@llvm.assume`, `noundef range(iN lo, hi)`, `noalias`, `readonly`, `nonnull dereferenceable(N) align A`, `nsw`/`nuw`, `getelementptr inbounds`, `!llvm.loop.vectorize.enable` metadata).",
              "**LLVM 23 backend (`opt` + LTO + `clang`/`lld`):** exploits every attribute and intrinsic to eliminate dead branches, promote values to registers, vectorize to AVX2/NEON/Wasm SIMD, and merge modules via `thin` or `full` LTO."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.2 COMPLETE MATRIX OF UNLOCKED OPTIMIZATIONS
      // -----------------------------------------------------------------------
      {
        id: "matriz-optimizaciones-llvm",
        title: "Complete Matrix of Optimizations Unlocked by Verification and Validation",
        blocks: [
          {
            type: "p",
            text: "Every optimization emitted by `demantoid-opt` and `demantoid-codegen-llvm` is gated by a strict ***soundness*** condition so it can never introduce *Undefined Behavior* (UB). The master table below maps the language's **11 guarantee sources** to their exact representation in LLVM 23:"
          },
          {
            type: "table",
            caption: "Complete map of Demantoid guarantees → LLVM 23 IR emission → unlocked passes",
            headers: ["#", "Demantoid guarantee", "Emission in `demantoid-opt` / LLVM 23 IR", "*Soundness* condition", "Unlocked LLVM passes"],
            rows: [
              ["1", "Verified `requires` (top-level & `impl`)", "`call void @llvm.assume(i1 ...)` at function/method entry.", "`--verified` (or `--no-runtime-contracts`) at `-O2`+, non-`trusted` function, and `is_safe_assume_expr` expression (no side effects, `old`, `forall`, or `spec`).", "Dead branch elimination, *Correlated Value Propagation* (CVP), and range propagation."],
              ["2", "`where` refinements on parameters and returns (`PositiveU64`, `BasisPoints`, `NonZeroI64`, inline)", "`@llvm.assume` + `noundef range(iN lo, hi)` + AST folding in `simplify_verified_bounds_fn`.", "Unmutated parameter, non-empty/non-full modular interval (`lo != hi`), and proved contract.", "`InstCombine`, `IPSCCP`, `CVP`, and deletion of redundant checks in both AST and IR."],
              ["3", "`struct` invariants (on `self` and struct parameters of verified methods)", "`@llvm.assume` at method entry for every safe clause of the `invariant`.", "Verified non-`trusted` method, guaranteed `self_nonnull`, and real struct fields (`AssumeBaseTy::Struct`).", "Elimination of *bounds checks* on `@head < N` and `@len <= N`."],
              ["4", "Verified `while` loop invariants (`invariant` + `decreases`)", "`@llvm.assume` in header + `!llvm.loop.vectorize.enable` / `!llvm.loop.interleave.count`.", "Loop inside a `verified` function bounded with `invariant`/`decreases` and a pure vectorizable body.", "Automatic SIMD vectorization, *loop unrolling*, and target-specific *interleaving*."],
              ["5", "`ensures` of verified callees and `extern_spec`", "`@llvm.assume` at the call site + `range(iN lo, hi)` on `declare @c_sym` (preserving `tail call`).", "`verified` callee or `extern_spec` with a safe postcondition; for `extern_spec`, all `declare`s of the symbol agree on range.", "Range propagation across function boundaries and C FFI calls without breaking *tail calls*."],
              ["6", "Verified division safety (`DivSafe`)", "`@llvm.assume(rhs != 0)` and `!(lhs == MIN && rhs == -1)` before `sdiv`/`udiv`/`srem`.", "`verified` function with `!runtime_contracts` at `-O2`+.", "LICM (*Loop-Invariant Code Motion*) and safe division speculation."],
              ["7", "`total def` (proved termination)", "Function attributes `willreturn nounwind` (and `mustprogress` in LLVM).", "No unbounded loops and no aborting runtime contracts (`!has_rt_contracts`).", "DCE of unused calls, LICM, and loop fusion."],
              ["8", "`pure` / interprocedural purity analysis (call-graph fixed point)", "`memory(none)`, `memory(read)`, `memory(argmem: write)`, or `memory(read, argmem: readwrite)`.", "No global writes, I/O, or impure calls anywhere in the transitive callee subgraph.", "CSE, GVN, *hoisting* out of loops, and register caching."],
              ["9", "`no_alloc` and `nofree` / `nosync` analysis", "`nofree` and `nosync` propagated across the call graph.", "No heap deallocations (`free`/freeing drops) and no synchronization/thread/atomic primitives in the subgraph.", "Keeps fields and pointers in registers across calls without reloading from memory."],
              ["10", "MVS (disjoint `mut`, `Borrow`, `%self`, `%_ret`)", "`noalias`, `readonly`, `nonnull dereferenceable(N) align A`.", "`mut` exclusivity checked by MVS + interprocedural aliasing analysis at call sites.", "SROA, redundant load elimination, and SIMD vectorization without runtime alias checks."],
              ["11", "Induction and proved overflow-free ranges (`IntRangeBound`)", "`add`/`sub`/`mul nsw`/`nuw` and `getelementptr inbounds`.", "`add_no_overflow`/`sub_no_overflow`/`mul_no_overflow` proved exact in `i128` against type bounds.", "*Scalar Evolution* (SCEV), strength reduction, and optimal indexed addressing."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Strict soundness: zero UB in unverified or `trusted` code",
            text: "`demantoid-codegen-llvm` **never** emits `@llvm.assume`, `range(...)`, or contract-derived `nsw`/`nuw` on functions without `verified`, on `trusted` functions, or when `runtime_contracts = true`. Furthermore, `is_safe_assume_expr` filters out any expression invoking side-effecting methods (even parenthesisless getters like `opt.unwrap`), `old(...)`, `forall`, or `spec def`."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.3 REAL COMPARISON: .DM -> LLVM 23 IR
      // -----------------------------------------------------------------------
      {
        id: "comparativa-dm-llvm-ir",
        title: "Real Comparison: Verified `.dm` Code → Emitted LLVM 23 IR",
        blocks: [
          {
            type: "p",
            text: "Below is a real `no_alloc` module with refinements (`PositiveU64`, `BasisPoints`, inline `where`), `requires`, MVS `mut`, and `verified total def`, compared side by side with the **actual LLVM 23 IR** produced by `dm build --verified -O3 --emit-llvm`:"
          },
          {
            type: "compare",
            leftTitle: "fast_finance.dm (`no_alloc` + `verified total`)",
            leftLang: "dm",
            leftCode: "module FastFinance\n  no_alloc\n\ntype PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nstruct Wallet\n  balance: UInt64\n  fees_paid: UInt64\nend\n\npub verified total def charge_fee!(\n  mut w: Wallet,\n  amount: PositiveU64,\n  bps: BasisPoints\n) -> res: UInt64\n  requires amount <= 1_000_000_000\n  requires w.balance >= amount\n  requires w.fees_paid <= 1_000_000_000\n  ensures  res <= amount\n\n  fee = (amount * bps) / 10_000\n  w.balance   -= fee\n  w.fees_paid += fee\n  fee\nend\n\npub verified total def add_bounded(\n  a: UInt64 where a <= 1_000_000,\n  b: UInt64 where b <= 1_000_000\n) -> res: UInt64 where res <= 2_000_000\n  a + b\nend",
            rightTitle: "Real LLVM 23 IR (`dm build --verified -O3 --emit-llvm`)",
            rightLang: "llvm",
            rightCode: "define noundef range(i64 0, 1000000001) i64 @dm_fn_charge_fee_bang(\n  ptr noalias nofree noundef nonnull align 8\n      captures(none) dereferenceable(16) %arg_w,\n  i64 noundef range(i64 1, 1000000001) %arg_amount,\n  i64 noundef range(i64 0, 10001) %arg_bps\n) local_unnamed_addr #0 {\nentry:\n  %t5 = load i64, ptr %arg_w, align 8\n  %t7 = icmp uge i64 %t5, %arg_amount\n  tail call void @llvm.assume(i1 %t7)\n  %t8 = getelementptr inbounds nuw i8, ptr %arg_w, i64 8\n  %t9 = load i64, ptr %t8, align 8\n  %t10 = icmp ult i64 %t9, 1000000001\n  tail call void @llvm.assume(i1 %t10)\n  %t17 = mul nuw nsw i64 %arg_bps, %arg_amount\n  %t18 = udiv i64 %t17, 10000\n  %t23 = sub i64 %t5, %t18\n  store i64 %t23, ptr %arg_w, align 8\n  %t27 = add nuw nsw i64 %t9, %t18\n  store i64 %t27, ptr %t8, align 8\n  ret i64 %t18\n}\n\n; Attrs: alwaysinline mustprogress nofree norecurse\n;        nosync nounwind willreturn memory(none)\ndefine noundef range(i64 0, 2000001) i64 @dm_fn_add_bounded(\n  i64 noundef range(i64 0, 1000001) %arg_a,\n  i64 noundef range(i64 0, 1000001) %arg_b\n) local_unnamed_addr #2 {\nentry:\n  %t37 = add nuw nsw i64 %arg_b, %arg_a\n  ret i64 %t37\n}"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`ptr noalias nofree noundef nonnull align 8 dereferenceable(16) %arg_w`:** comes directly from MVS (`mut w: Wallet`, 16 bytes, alignment 8) plus `no_alloc` (`nofree`).",
              "**`range(i64 1, 1000000001) %arg_amount` and `range(i64 0, 10001) %arg_bps`:** combine the `PositiveU64` (`> 0`), `BasisPoints` (`<= 10_000`), and `requires amount <= 1_000_000_000` refinements into LLVM 23 half-open intervals; LLVM also infers the return range `range(i64 0, 1000000001)`.",
              "**`tail call void @llvm.assume(i1 %t7)` and `%t10`:** inject `w.balance >= amount` and `w.fees_paid <= 1_000_000_000` without emitting a single branch or call to `@dm_contract_fail`.",
              "**`mul nuw nsw` and `add nuw nsw`:** knowing `amount <= 10^9` and `bps <= 10^4`, the product `<= 10^13` can never overflow 64 bits; in `add_bounded`, the entire function collapses to **a single `add nuw nsw` instruction** with `memory(none)` and `willreturn`."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.4 OPTIMIZATION LEVELS, CLI FLAGS, AND --OPT-REPORT
      // -----------------------------------------------------------------------
      {
        id: "niveles-flags-opt-report",
        title: "Optimization Levels, CLI Flags, and Reading `--opt-report`",
        blocks: [
          {
            type: "concept",
            why: "Optimizations should never be a black box. Without visibility into which contracts became `@llvm.assume`, which loops vectorized, or whether runtime checks were actually stripped, tuning performance is guesswork.",
            when: "Use `-O1` (default in `dm run`) for instant dev loops, `-O2` for fast production builds, `-O3 --verified` for peak throughput, `-Os`/`-Oz` for firmware/Wasm, and `--opt-report` whenever auditing hot paths.",
            how: "`--verified` runs `demantoid-verify` first and automatically flips `contracts=false` at `-O2`+, unlocking all proof-driven attributes. Adding `--opt-report` prints exact pass counts, emitted assumes/ranges, and IR line reduction."
          },
          {
            type: "table",
            caption: "The 7 optimization levels of `dm build` and their defaults",
            headers: ["Level", "LLVM", "Default LTO", "Auto-parallel", "Fast-math", "When to use it"],
            rows: [
              ["`-O0`", "0", "`none`", "`false`", "`false`", "Fast debugging; disables `demantoid-opt` and preserves literal control flow."],
              ["`-O1`", "1", "`none`", "`false`", "`false`", "Default for `dm run`: 1 fast AST folding round + light optimization."],
              ["`-O2`", "2", "`thin`", "`false`", "`false`", "Default for `dm build`: 3 AST rounds + full analysis + verification→LLVM."],
              ["`-O3`", "3", "`full`", "`true`* (POSIX)", "`false`", "Maximum performance: full LTO, aggressive vectorization, and auto-parallelization."],
              ["`-Os`", "2 (size)", "`thin`", "`false`", "`false`", "Compact binaries while keeping `-O2` speed optimizations."],
              ["`-Oz`", "2 (minsize)", "`thin`", "`false`", "`false`", "Absolute minimum size (embedded firmware, Wasm32, minimal containers)."],
              ["`-Ofast`", "3", "`full`", "`true`* (POSIX)", "`true`", "Like `-O3` plus floating-point reassociation/FMA (`--fast-math`) for numerical computing."]
            ]
          },
          {
            type: "table",
            caption: "Key optimization and inspection flags in `dm build` (`crates/demantoid-cli/src/main.rs`)",
            headers: ["CLI flag", "Exact behavior"],
            rows: [
              ["`--verified`", "Runs `demantoid-verify` before compiling (fails if any theorem fails). At `-O2`/`-O3`/`-Os`/`-Oz`/`-Ofast` it **automatically disables redundant runtime checks** and unlocks `@llvm.assume`, `range`, `willreturn`, `nofree`, and `nsw`/`nuw`."],
              ["`--runtime-contracts` / `--no-runtime-contracts`", "Explicitly forces keeping or removing runtime contract checks (overrides the automatic behavior of `--verified`)."],
              ["`--lto none|thin|full`", "Overrides the default LTO (*Link-Time Optimization*) mode for the selected level."],
              ["`--cpu <arch>` / `--features <f1,f2>`", "Sets the target microarchitecture (e.g., `native`, `x86-64-v3`, `apple-m2`) and ISA extensions (e.g., `+avx2,+fma`)."],
              ["`--auto-parallel` / `--no-auto-parallel`", "Enables or disables automatic pthread parallelization of pure reduction loops."],
              ["`--par-threshold <n>`", "Minimum iteration count to spawn threads in a parallel loop (default `262144`)."],
              ["`--fast-math`", "Allows aggressive floating-point algebraic transformations beyond strict IEEE."],
              ["`--opt-report`", "Prints the full `Demantoid Optimization Report` with exact pass counts and IR line reduction."],
              ["`--emit-llvm <f.ll>` / `--emit-llvm-unopt <f.ll>`", "Saves optimized LLVM IR (after `opt`) or pre-`opt` IR emitted by `demantoid-codegen-llvm`."],
              ["`--emit-bc <f.bc>` / `--emit-asm <f.s>`", "Emits LLVM bitcode or native assembly for the selected target."]
            ]
          },
          {
            type: "h3",
            text: "Reading a real `--opt-report`"
          },
          {
            type: "p",
            text: "Here is the **100% real** output when compiling `programs/02_verified_bank_and_math.dm` with `--verified -O3 --opt-report` (producing a final native binary of just **12 KB**):"
          },
          {
            type: "code",
            lang: "text",
            title: "Real output of `dm build programs/02_verified_bank_and_math.dm --verified -O3 --opt-report`",
            code: "VERIFIED programs/02_verified_bank_and_math.dm (4/4 theorems proved by native Demantoid verifier)\nBUILT programs/02_verified_bank_and_math.dm -> bin/bank (target=x86_64-pc-linux-gnu, opt=-O3, lto=full)\n=== Demantoid Optimization Report ===\n  Target:                      x86_64 (x86_64-pc-linux-gnu)\n  Opt Level:                   -O3 (LLVM -O3, LTO: full)\n  CPU:                         native\n  Features:                    (cpu default)\n  Flags:                       fast-math=false, auto-parallel=true (threshold=262144), contracts=false\n--- AST & Interprocedural Passes ---\n  Constants folded:            0\n  Constants propagated:        0\n  Algebraic simplifications:   0\n  Dead branches removed:       0\n  Dead stmts removed:          0\n  Dead fns eliminated:         62\n--- Semantic & Loop Analyses ---\n  Pure fns (memory(none)):     12\n  ReadOnly fns (memory(read)): 52\n  WillReturn fns:              59\n  NoFree fns (no_alloc/pure):  72\n  NoSync fns:                  77\n  Inline hints applied:        83\n  NoAlias params verified:     2\n  NonNull/Deref params:        97\n  Tail-recursive fns:          0\n  Vectorizable loops:          3\n  Verified bounded while loops: 0\n  Parallel reduction loops:    0\n--- Verification-Driven Optimizations ---\n  Assumes emitted:             29\n    Refinements assumed:       2\n    Struct invariants assumed: 0\n    Callee ensures assumed:    18\n  Range attrs emitted:         7\n  Proven nsw/nuw ops:          5\n  Verified elided checks:      0\n--- Backend & IR ---\n  Intrinsics lowered:          4\n  LLVM IR lines:               2461 -> 1190 (-51.6%)\n  Timing:                      ast=6ms, llvm=58ms (total=64ms)"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`Flags: ... contracts=false`:** confirms that `--verified` at `-O3` automatically eliminated runtime contract checks.",
              "**`Assumes emitted: 29` (`Refinements assumed: 2`, `Callee ensures assumed: 18`):** the contracts of `transfer!` and `apply_discount` plus the `ensures` of `std.math` (`safe_div`, `clamp_i64`, `abs_i64`, `gcd`, `lcm`, `isqrt`) turned into 29 `@llvm.assume` calls.",
              "**`Range attrs emitted: 7` and `Proven nsw/nuw ops: 5`:** parameters and returns annotated with `range(i64 ...)` and overflow-free arithmetic (`sub nsw`, etc.).",
              "**`Pure: 12`, `ReadOnly: 52`, `WillReturn: 59`, `NoFree: 72`, `NoSync: 77`, `NoAlias: 2`, `NonNull/Deref: 97`:** interprocedural analysis across the entire module and used `std.math` functions after eliminating **62 dead functions**.",
              "**`LLVM IR lines: 2461 -> 1190 (-51.6%)`:** more than half of the IR vanished in 58 ms of LLVM time, producing a **12 KB** native executable."
            ]
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.5 PORTABLE SIMD, AUTO-PARALLELISM, AND DM BENCH
      // -----------------------------------------------------------------------
      {
        id: "simd-paralelismo-bench",
        title: "Portable SIMD (`std.core.simd`), Auto-Parallelism, and `dm bench`",
        blocks: [
          {
            type: "concept",
            why: "Scalar loops leave 4×–16× of your CPU's vector ALU width—and all your extra cores—sitting idle, while writing raw assembly breaks portability between x86-64, ARM64, and Wasm.",
            when: "Use `std.core.simd` for portable vector kernels (dot products, matrix math, image filters), `--auto-parallel` for large pure numeric reductions (`>= 262k` iterations), and `dm bench` to verify every speedup empirically.",
            how: "`Vec4f64`/`Vec4f32`/`Vec4i32`/`Vec16u8` lower straight to LLVM vector IR with formally verified alignment helpers (`simd.align4_down`); `--auto-parallel` splits pure `while` reductions across pthreads; `dm bench` compiles and times multiple `-O` tiers side by side."
          },
          {
            type: "h3",
            text: "1. Portable SIMD dot product with verified alignment (`std.core.simd`)"
          },
          {
            type: "p",
            text: "`std.core.simd` is 100% `no_alloc` and pairs portable vector types (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`) with 5 formally verified index helpers (`lane_clamp`, `align4_down`, `align16_down`, `chunks4`, `chunks16`) so the vector loop and scalar tail never go out of bounds:"
          },
          {
            type: "code",
            lang: "dm",
            title: "dot_simd.dm — AVX2/NEON FMA dot product + verified scalar tail",
            code: "module SimdDemo\nimport std.core.simd\n\ndef dot_f64_simd(xs: Array[Float64], ys: Array[Float64]) -> Float64\n  n = if xs.size < ys.size then xs.size else ys.size end\n  limit = simd.align4_down(n) # Verified helper: limit <= n && (limit % 4) == 0\n  acc = Vec4f64.zero\n  i: Size = 0\n  while i < limit\n    vx = Vec4f64.from4(xs[i], xs[i + 1], xs[i + 2], xs[i + 3])\n    vy = Vec4f64.from4(ys[i], ys[i + 1], ys[i + 2], ys[i + 3])\n    acc = vx.fma(vy, acc)     # Emits native vector FMA\n    i += 4\n  end\n  total = acc.hsum\n  while i < n\n    total += xs[i] * ys[i]\n    i += 1\n  end\n  total\nend"
          },
          {
            type: "h3",
            text: "2. Pure auto-parallel reductions (`--auto-parallel`) and `dm bench`"
          },
          {
            type: "p",
            text: "At `-O3`/`-Ofast`, `demantoid-opt` automatically detects `+1`-strided `Int64` loops performing pure `+=` or `*=` reductions and parallelizes them across pthreads whenever `n >= --par-threshold` (default `262144`):"
          },
          {
            type: "code",
            lang: "dm",
            title: "parallel_reduction.dm — Detected as `Parallel reduction loops: 1`",
            code: "def sum_squares_par(n: Int64) -> Int64\n  acc: Int64 = 0\n  i: Int64 = 0\n  while i < n\n    acc += i * i\n    i += 1\n  end\n  acc\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Compiling with auto-parallelism and multi-tier benchmarking via `dm bench`",
            code: "# Compile with SIMD + auto-parallelization (100k iteration threshold) and inspect report:\ndm build -O3 --auto-parallel --par-threshold 100000 --opt-report parallel_reduction.dm -o bin/simd_par\n# => Parallel reduction loops: 1\n\n# Multi-tier benchmark comparing O0, O2, O3, and Ofast (5 runs per level):\ndm bench --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm"
          },
          {
            type: "table",
            caption: "Real results from the `programs/17_stdlib_benchmarks.dm` suite (`-O2` vs `-O3`)",
            headers: ["Benchmark", "Baseline (`-O2`)", "Optimized (`-O3`)", "Speedup"],
            rows: [
              ["`matmul` 64×64 `Float64` (`Vec4f64` SIMD)", "1.055 ms", "0.676 ms", "**1.56×**"],
              ["`sha256_hex` (640 KB)", "4.775 ms", "2.707 ms (231 MB/s)", "**1.76×**"],
              ["`json_valid?` + `json_path_raw` (5k)", "8.481 ms", "4.598 ms", "**1.84×**"],
              ["`csv_get_by_header` (2k lookups)", "3.390 ms", "1.147 ms", "**2.96×**"],
              ["`RingBuf256` (200k push/pop, `no_alloc`)", "0.299 ms", "0.263 ms", "**1.14×**"],
              ["**Full suite**", "**28.990 ms**", "**16.892 ms**", "**1.72× (-41.7%)**"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Golden rule for production profiles",
            text: "During development use `dm run` (`-O1`, instant compiles and active runtime contracts). For production or critical *releases*, always build through `dm build --verified -O3 --opt-report` (verified in CI with `specs.lock` and `dm audit`, see [Ch. 10](#guide/tooling-testing-lsp)) to combine mathematical proofs with maximum speed."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 7.6 NATIVE `Vec[T, N]` SIMD, `dispatch cpu`, `saturating do`, AND 128-BIT
      // -----------------------------------------------------------------------
      {
        id: "hardware-x86-arm64-simd-cpu",
        title: "Complex x86_64 & ARM64 Instructions: `Vec[T, N]` SIMD, `dispatch cpu`, `saturating do`, and 128-Bit",
        blocks: [
          {
            type: "concept",
            why: "Auto-vectorization can't express specialized CPU instructions—like `pshufb`/`tbl` byte shuffles, `pmovmskb` quote scanning, saturating pixel addition (`paddusb`/`uqadd`), hardware CRC32C/AES-NI, or 128-bit `cmpxchg16b`—and compiling with `-C target-cpu=native` crashes with `SIGILL` on older machines.",
            when: "Use native `Vec[T, N]` (`u8x16`..`f64x4`), `saturating do`, `Int128`/`UInt128`, `Float16`/`BFloat16`, and `dispatch cpu` / `#[multiversion]` when writing ultra-fast parsers, codecs, audio/image pipelines, crypto, or lock-free data structures.",
            how: "Demantoid provides safe, portable syntax that lowers straight to x86_64 and ARM64 hardware instructions. Each `dispatch cpu` branch and `#[multiversion]` variant is outlined into a `noinline` helper with its exact LLVM `target-features`, using cached runtime `CPUID`/`AT_HWCAP` detection so one binary runs safely everywhere."
          },
          {
            type: "table",
            caption: "Map of language features to real x86_64 and ARM64 hardware instructions (verified against `llc -O2`)",
            headers: ["Feature / Syntax", "Emitted x86_64", "Emitted ARM64 (AArch64)", "Primary use case"],
            rows: [
              ["`Int128` / `UInt128` + `.widening_mul` / `.carrying_add` / `.borrowing_sub` / `.div_rem_u64`", "`mulq` / `mulx` / `adcq` / `sbbq` / `divq`", "`mul` + `umulh` / `adds`+`adcs` / `subs`+`sbcs`", "Exact finance, TSC/HPET timers, cryptography, and overflow-free bigints."],
              ["`Float16` (`_f16`) / `BFloat16` (`_bf16`)", "`f16c` / `avx512bf16` conversion / soft-FP", "Native ARMv8.2+ FP16 / BF16", "AI/ML inference, HDR graphics, and tensor compression."],
              ["`Vec[T, N]` (`u8x16`..`f64x4`), `.shuffle`, `.bitmask`, `.fma`, `.dot_i8x16`", "`pshufb`/`vpshufb`, `pmovmskb`, `vfmadd*`, SSE/AVX2", "`tbl`, NEON extraction, `fmla`, `sdot`", "Ultra-fast parsers (JSON/UTF-8), BGRA↔RGBA swizzles, quantized AI."],
              ["`saturating do ... end` (scalars and SIMD)", "`paddusb`/`psubusb` (`@llvm.uadd.sat.*`)", "`uqadd`/`uqsub`/`sqadd`/`sqsub`", "Pixel processing, PCM audio, and wrap-free counters."],
              ["`for bit in mask.ones`", "`tzcnt` + `blsr` (`mask & (mask - 1)`)", "`rbit`+`clz` + bit clear", "Scanning dirty-page bitmaps, IRQ masks, and `.bitmask` results."],
              ["`dispatch cpu` / `#[target_feature]` / `#[multiversion]`", "One-time `CPUID` detection + `noinline` helper with `+avx2,+sse4.2,+crc32,+aes,+bmi2`", "`AT_HWCAP`/`sysctl` detection + helper with `+neon,+crc,+aes,+pmull`", "Portable binaries that activate AVX2/AES-NI/CRC32C/NEON at runtime without SIGILL."],
              ["`#[repr(C, align(N))]` / `AtomicU128` (`Atomic.*_u128`)", "`lock cmpxchg16b` (`+cx16`)", "`casp` (`+lse`) / `ldaxp`+`stlxp`", "ABA-free lock-free queues (pointer + generation), cache-line isolation (`align(64)`)."],
              ["`x.rotl`/`rotr`, `x.bit_reverse`, `x.pext`/`pdep`, `a.clmul(b)`", "`rol`/`ror`, `pext`/`pdep` (BMI2), `pclmulqdq`", "`ror`, `rbit`, BMI2 fallback, `pmull`", "Page tables, curves/GHASH/GCM, CRC, and bit compression."],
              ["`Cpu.spin_hint`, `Cpu.cycles`, `Mem.prefetch_*`, `Mem.stream_store_*` / `stream_copy!`", "`pause`, `rdtsc`, `prefetcht0`, `movnti`", "`yield`, `mrs ..., CNTVCT_EL0`, `prfm`, streaming stores", "Efficient spinlocks, ns telemetry, prefetch, and framebuffer copies without polluting L1/L2/L3."],
              ["`CryptoHw.*` (`std.core.checksum.crc32c`, `std.crypto.aes256_encrypt_block`)", "`crc32q`/`crc32b`, `aesenc`/`aesenclast`/`aesdec`", "`crc32cx`/`crc32cb`, `aese`+`aesmc`", "Hardware-accelerated storage/network checksums and AES-256-GCM encryption."]
            ]
          },
          {
            type: "h3",
            text: "1. Runtime CPU dispatch: `#[multiversion]`, `saturating do`, and `dispatch cpu`"
          },
          {
            type: "code",
            lang: "dm",
            title: "cpu_dispatch_simd.dm — Portable saturating SIMD and hardware CRC32C",
            code: "# Automatic multiversioning: clones variants and dispatches by CPU at runtime\n#[multiversion(\"x86_64:avx2,fma\", \"x86_64:sse4.2\", \"aarch64:neon\")]\ndef count_saturated(a: u8x16, b: u8x16) -> UInt64\n  c = saturating do\n    a + b                      # PADDUSB on x86_64 / UQADD on ARM64\n  end\n  (c == 255_u8).bitmask.popcount\nend\n\n# Explicit CPU dispatch with target-feature isolation\ndef crc32c_word(seed: UInt32, x: UInt64) -> UInt32\n  dispatch cpu\n    when x86_64(\"sse4.2\")\n      CryptoHw.crc32c_u64(seed, x)     # Emits `crc32q` isolated with +sse4.2,+crc32\n    when aarch64(\"crc\")\n      CryptoHw.crc32c_u64(seed, x)     # Emits `crc32cx` isolated with +crc\n    else\n      CryptoHw.crc32c_u64(seed, x)     # Portable fallback\n  end\nend"
          },
          {
            type: "h3",
            text: "2. 128-bit arithmetic, `Float16`/`BFloat16`, `.bitmask` + `mask.ones`, and `AtomicU128`"
          },
          {
            type: "code",
            lang: "dm",
            title: "hardware_primitives.dm — Double-width math, SIMD byte scan, and 128-bit atomics",
            code: "import std.core.cpu\nimport std.core.mem\nimport std.sync.atomic\n\n#[repr(C, align(16))]\nstruct TaggedHead\n  ptr_addr: UInt64\n  gen: UInt64\nend\n\ndef demo_hardware -> Int64\n  # 128-bit and double-width arithmetic with `(lo, hi)` destructuring\n  (lo, hi) = 0xFFFF_FFFF_FFFF_FFFF_u64.widening_mul(2_u64)\n  (q, r)   = (100_000_000_000_000_000_000_u128).div_rem_u64(1_000_000_000_u64)\n\n  # Half precision Float16 / BFloat16\n  h: Float16   = 1.5_f16 + 2.5_f16\n  bf: BFloat16 = 3.0_bf16 * 4.0_bf16\n\n  # SIMD quote scan + `mask.ones` loop (TZCNT + BLSR, 0 heap)\n  buf: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)\n  buf[2] = 34_u8; buf[11] = 34_u8\n  mask = (u8x16.from_array(buf) == 34_u8).bitmask\n  pos_sum: UInt64 = 0_u64\n  for bit in mask.ones\n    pos_sum += bit\n  end\n\n  # 128-bit atomic (LOCK CMPXCHG16B / ARM64 CASP) + cycle telemetry\n  atom = AtomicU128.new(1_u128)\n  _ = atom.compare_exchange!(1_u128, 2_u128)\n  t0 = Cpu.cycles\n  Cpu.spin_hint\n  t1 = Cpu.cycles\n\n  puts \"lo=#{lo} hi=#{hi} q=#{q} r=#{r} h=#{h.to_f64} bf=#{bf.to_f32} pos=#{pos_sum} dt=#{t1 - t0} align=#{Mem.align_of[TaggedHead]()}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "SIGILL safety in `dispatch cpu` and `#[multiversion]`",
            text: "Each `when arch(\"feat\")` branch of `dispatch cpu` and each variant of `#[multiversion]` is outlined into a `noinline` helper function carrying the exact LLVM `\"target-features\"` attribute. That way LLVM never hoists AVX2/SSE4.2/AES-NI/CRC instructions into the base function body, guaranteeing that the same binary runs safely on any CPU while taking the fast path whenever hardware supports it."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "How does `dispatch cpu` guarantee that an AVX2 or AES-NI instruction will not trigger `SIGILL` on a CPU that lacks it?",
        options: [
          "By catching the `SIGILL` signal with a POSIX signal handler",
          "By detecting real capabilities at runtime (`CPUID`/`AT_HWCAP` with atomic caching) and isolating each `when` branch in a `noinline` helper with its own LLVM `target-features` attribute",
          "By recompiling the binary with a JIT at runtime",
          "By forcing `-C target-cpu=native` on all targets"
        ],
        answerIndex: 1,
        explanation:
          "Isolating each branch into a `noinline` helper with its own `target-features` prevents LLVM from hoisting advanced instructions out of the CPU detection branch."
      },
      {
        question: "What automatically happens to runtime contract checks when you run `dm build --verified -O3 app.dm` (without passing `--runtime-contracts`)?",
        options: [
          "They stay active at runtime and double execution time",
          "After passing `demantoid-verify`, redundant runtime checks are eliminated (`contracts=false`) and proved contracts are injected as `@llvm.assume`, `range(...)`, and `nsw`/`nuw`",
          "They are only removed if the file uses `no_alloc`",
          "They are turned into warnings printed to `stderr`"
        ],
        answerIndex: 1,
        explanation:
          "At `-O2`/`-O3`/`-Os`/`-Oz`/`-Ofast`, `--verified` first proves all obligations and then automatically disables redundant runtime checks to unlock all proof-driven optimizations (unless you explicitly request `--runtime-contracts`)."
      },
      {
        question: "What combination of LLVM attributes does `demantoid-codegen-llvm` emit for a `mut w: Wallet` parameter (16-byte struct) in a `no_alloc` module?",
        options: [
          "`ptr %arg_w` with no attributes",
          "`ptr noalias nofree noundef nonnull align 8 dereferenceable(16) %arg_w`",
          "`ptr volatile readnone %arg_w`",
          "`ptr byval %arg_w` with a heap copy"
        ],
        answerIndex: 1,
        explanation:
          "MVS `mut` exclusivity provides `noalias` and `nonnull dereferenceable(16) align 8`, while `no_alloc` (along with `nofree` analysis) adds `nofree`, allowing LLVM to keep fields in registers with zero alias checks."
      },
      {
        question: "Why does `verified total def` allow LLVM 23 to add the `willreturn` attribute (alongside `nounwind`)?",
        options: [
          "Because `total` forbids returning `Unit`",
          "Because `total` guarantees finite termination (loops and recursion with `decreases`) and verification rules out traps, ensuring the call always returns",
          "Because `total` forces `alwaysinline` on every function",
          "Because `total` enables `--fast-math`"
        ],
        answerIndex: 1,
        explanation:
          "In LLVM, a call without `willreturn` could enter an infinite loop and therefore cannot be eliminated even if its result is unused, nor hoisted out of a loop (LICM). `total` proves termination."
      },
      {
        question: "Which `dm build` flag adjusts the minimum number of iterations required for a pure reduction loop to run in parallel under `--auto-parallel`?",
        options: [
          "`--parallel-threshold <n>`",
          "`--par-threshold <n>` (default `262144`)",
          "`--threads <n>`",
          "`--simd-width <n>`"
        ],
        answerIndex: 1,
        explanation:
          "The exact flag in `crates/demantoid-cli/src/main.rs` is `--par-threshold <n>` (defaulting to `262144` iterations) alongside `--auto-parallel`."
      }
    ]
  }
];
