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
    title: "Encyclopedia of Native Formal Verification (dm verify)",
    shortTitle: "Formal Verification",
    level: "Advanced",
    readMinutes: 22,
    summary:
      "Exhaustive reference for the native pure-Rust mathematical verifier (0 external dependencies): AST → VIR pipeline → rational Simplex with BigInt + GMI cuts + bitwise + ADTs + McCarthy ROW arrays + EUF, all contract clauses, division safety and exact casts, struct invariants and while loops with forall, spec def + proof, real counterexamples, .vir.txt certificates, and specs.lock.",
    badges: ["dm verify", "Pure Rust (0 deps)", "LIA + GMI", "McCarthy ROW", "specs.lock"],
    sections: [
      // -----------------------------------------------------------------------
      // 6.1 ARCHITECTURE OF THE NATIVE VERIFIER
      // -----------------------------------------------------------------------
      {
        id: "arquitectura-verificador",
        title: "Architecture of the Native Pure-Rust Verifier (0 Dependencies)",
        blocks: [
          {
            type: "p",
            text: "Unlike verification systems that shell out to external processes like Z3 or CVC5, **`demantoid-verify`** is implemented entirely in **pure Rust with zero external dependencies**. When you run `dm verify` (or `dm build --verified`), the program already validated by `demantoid-typeck` (types, MVS, views, and `no_alloc`) passes through a deterministic four-stage pipeline:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**AST → pure functional VIR lowering (`crates/demantoid-verify/src/vir.rs`):** because **MVS** ([Ch. 5](#guide/memoria-mvs-no-alloc)) guarantees at compile time that two `mut` parameters can never alias, imperative mutations (`from.balance -= amount`, `@data[tail] = byte`) lower without *separation logic* or *heap frames* into pure functional `VirExpr` expressions (`Let`, `Ite`, `StructUpdate`, `Ctor`/`IsVariant`/`CtorArg`, `Select`/`Store`, `ForallRange`, `CountBool`, `SeqSum`).",
              "**Obligation generation (`VirObligation`):** every function or method marked `verified` or `total` produces an explicit set of theorems (`assumptions ⊢ goal`) classified into the 10 variants of `ObligationKind`.",
              "**Native multi-theory SMT solver (`solver.rs` + `simplex.rs` + `bigint.rs`):** negates each goal (`assumptions ∧ ¬goal`) and searches for unsatisfiability via symbolic *case splitting* combined with **exact LIA** (Dutertre–de Moura rational Simplex with arbitrary-precision `BigInt`/`BigRat` + exact GCD tightening + **Gomory Mixed-Integer (GMI) cuts** + *Branch-and-Bound*), **bitwise theory** (`&`, `|`, `^`, `<<`, `>>`), **ADTs** (`Option`/`Result`/enums), **McCarthy ROW array theory** (`select`/`store`), **EUF congruence**, and **bounded `forall` quantifiers**.",
              "**Counterexample extraction and certificates:** if all branches are `UNSAT`, the obligation is `[PROVED]`; if any branch is `SAT`, the solver evaluates the integer model it found and reports a **concrete counterexample** (e.g., `a = -9223372036854775808, b = -1`) pointing to the exact source *span*."
            ]
          },
          {
            type: "table",
            caption: "The 10 obligation classes (`ObligationKind`) emitted by `demantoid-verify`",
            headers: ["ObligationKind", "Diagnostic label", "What it proves mathematically"],
            rows: [
              ["`DivSafe`", "`division safety`", "That every `/` and `%` avoids division by zero and, for signed integers, `IntN::MIN / -1` overflow."],
              ["`CallRequires`", "`call precondition for <fn>`", "That every call site satisfies all `requires` clauses and `where` refinements of the callee."],
              ["`Decreases`", "`termination (decreases) for <fn>`", "That every recursive call strictly decreases the termination measure (`0 <= m_rec < m_caller`)."],
              ["`ExactCast`", "`exact integer cast bounds`", "That `.to_u64_exact` / `.to_i64_exact` / narrowing conversions fit in the target type without truncation."],
              ["`Ensures`", "`postcondition (ensures)`", "That every return path satisfies each `ensures` clause and the return type's `where` refinements."],
              ["`StructInvariant`", "`struct invariant for <S>`", "That verified methods preserve all `invariant` clauses of the struct (both direct and nested structs)."],
              ["`LoopInvariantInit`", "`loop invariant initiation`", "That each `invariant` of a `while` loop holds upon entering the loop for the first time."],
              ["`LoopInvariantPreserve`", "`loop invariant preservation`", "That assuming `invariant && cond`, one iteration (and every `next`) preserves the `invariant`."],
              ["`LoopDecreases`", "`loop termination (decreases)`", "That the `decreases` measure of a `while` loop strictly decreases and stays `>= 0`."],
              ["`ProofLemma`", "`proof lemma <name>`", "That the arguments to a lemma inside `proof { ... }` (e.g., `Seq.lemma_sum_two_updates`) satisfy its hypotheses."]
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "Real verification in production: 319+ theorems in `std/` and 49 in `examples/`",
            text: "The native verifier currently proves over **319 theorems** across **44 modules** of the standard library and verifies the repository's reference examples end-to-end: `examples/02_verified_ledger.dm` (**9/9** in ~26 ms), `examples/04_baremetal_uart_ringbuf.dm` (**16/16**), `examples/05_zero_copy_packet_parser.dm` (**7/7**), and `examples/06_slab_allocator_and_ffi.dm` (**17/17**)."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.2 EXHAUSTIVE TABLE OF CLAUSES AND MODIFIERS
      // -----------------------------------------------------------------------
      {
        id: "clausulas-y-modificadores",
        title: "Exhaustive Table of Verification Clauses and Modifiers",
        blocks: [
          {
            type: "p",
            text: "All specification primitives are native language syntax (no external macros or magic comments). Specifications are checked with `dm verify`, frozen with `specs.lock`, and—once proven—feed directly into the LLVM 23 optimizer ([Ch. 7](#guide/optimizacion-llvm))."
          },
          {
            type: "table",
            caption: "Complete reference of verification modifiers and clauses in Demantoid",
            headers: ["Clause / Modifier", "Scope", "What it guarantees / checks", "Quick example"],
            rows: [
              ["`verified def`", "Function or `impl` method", "Proves `DivSafe`, `ExactCast`, `CallRequires`, `Ensures`, and `StructInvariant`.", "`verified def parse_positive_amount(s: StrView) -> Result[PositiveU64, StrView]`"],
              ["`total def`", "Function or `impl` method", "Requires guaranteed termination: loops with `decreases`, bounded recursion, and no traps.", "`total def fib_step(a: UInt64, b: UInt64) -> UInt64`"],
              ["`verified total def`", "Function or `impl` method", "Combines full functional correctness + finite termination; enables `willreturn` in LLVM.", "`verified total def transfer!(mut from: Account, mut to: Account, amount: PositiveU64)`"],
              ["`requires <pred>`", "Function/method header", "Precondition assumed in the body and obligatorily proved at every *call-site*.", "`requires from.balance >= amount`"],
              ["`ensures <pred>`", "Function/method header", "Postcondition proved at every exit and imported by callers after the call.", "`ensures res >= 0 && res <= price`"],
              ["`old(<expr>)`", "Inside `ensures`", "Captures the value of a `mut` parameter or `@field` prior to executing the body.", "`ensures @free_count == old(@free_count) - 1`"],
              ["`-> res: T`", "Return signature", "Names the return value (`res`, `fee`, `pushed`, etc.) to reference it in `ensures` or `where`.", "`-> fee: UInt64` / `-> res: Result[Unit, TransferError]`"],
              ["`where` (alias and inline)", "`type` aliases and signatures", "Refinement type: predicate injected as `requires` on parameters and `ensures` on return.", "`type PositiveU64 = UInt64 where self > 0` / `m: Int64 where 1 <= m <= 12`"],
              ["`invariant <pred>` (struct)", "`struct` body", "Data invariant assumed on entry to verified methods and proved on exit.", "`invariant @head < N` / `invariant @len <= N`"],
              ["`invariant <pred>` (while)", "`while` header", "Inductive invariant proved on entry (`Init`) and after every iteration (`Preserve`).", "`invariant i <= CAPACITY`"],
              ["`decreases <expr>`", "`while` or `def` header", "Non-negative integer measure that strictly decreases (`0 <= m_after < m_before`).", "`decreases CAPACITY - i` / `decreases n`"],
              ["`forall k in a...b: <p>`", "Invariants and `ensures`", "Universal quantifier over a bounded range (`a...b` = `[a, b)`, `a..b` = `[a, b]`).", "`invariant forall k in 0...i: @used[k]`"],
              ["`spec def`", "Top-level or `impl`", "Pure mathematical specification function; 100% erased at compile time (0 runtime cost).", "`spec def total_supply -> Int`"],
              ["`proof { ... }`", "Verified function body", "Invokes verified inductive lemmas (`ProofLemma`) to close proofs; erased at runtime.", "`proof { Seq.lemma_sum_two_updates(@accounts.view, i, -d, j, d) }`"],
              ["`extern_spec`", "C FFI declaration", "Declares `requires`/`ensures` contracts at the C boundary (audited in `dm audit` as TCB).", "`def open(p: ffi.CStr, f: Int32) -> Int32` + `ensures result >= -1`"]
            ]
          },
          {
            type: "p",
            text: "The synergy between **MVS** and `verified total def` is clear in `examples/02_verified_ledger.dm`: because the compiler forbids passing the same value to two `mut` parameters (`transfer!(mut a, mut a, 10)` fails `dm check`), you do not need to clutter contracts with `requires from != to`. Furthermore, at the input boundary (network/CLI), the *“Parse, Don't Validate”* pattern constructs refined types without using `trusted`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Real excerpt from `examples/02_verified_ledger.dm` — MVS + `ensures match` + refined boundary",
            code: "type PositiveU64 = UInt64 where self > 0\n\nstruct Account\n  id: UInt64\n  balance: UInt64\n  frozen: Bool\nend\n\nenum TransferError = AccountFrozen | InsufficientFunds | BalanceOverflow\n\n# MVS guarantees disjointness between `mut from` and `mut to` -> no `requires from != to`\nverified total def transfer!(\n  mut from: Account,\n  mut to: Account,\n  amount: PositiveU64\n) -> res: Result[Unit, TransferError]\n  ensures match res\n    when Ok(_)\n      !old(from.frozen) && !old(to.frozen) &&\n      from.balance == old(from.balance) - amount &&\n      to.balance   == old(to.balance) + amount &&\n      from.balance.to_int + to.balance.to_int ==\n        old(from.balance).to_int + old(to.balance).to_int\n    when Err(_)\n      from == old(from) && to == old(to)\n  end\n\n  return Err(TransferError::AccountFrozen) if from.frozen || to.frozen\n  return Err(TransferError::InsufficientFunds) if from.balance < amount\n\n  new_to = to.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n  from.balance -= amount\n  to.balance    = new_to\n  Ok(Unit)\nend\n\n# \"Parse, Don't Validate\" boundary: promotes to `PositiveU64` without `trusted`\nverified def parse_positive_amount(raw_text: StrView) -> Result[PositiveU64, StrView]\n  val = try raw_text.trim.parse_u64.map_err(|_| \"not a valid integer\")\n  if val > 0\n    Ok(PositiveU64.from(val)) # The verifier sees the `val > 0` guard\n  else\n    Err(\"amount must be greater than zero\")\n  end\nend"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.3 AUTOMATIC DIVISION SAFETY, INTEGER WIDTHS, AND EXACT CASTS
      // -----------------------------------------------------------------------
      {
        id: "division-anchos-casts",
        title: "Automatic Division Safety, Integer Widths, and Exact Casts",
        blocks: [
          {
            type: "p",
            text: "Inside any verified function, **every `/` or `%` operator automatically emits a width-aware `DivSafe` obligation**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Signed integers (`Int8`, `Int16`, `Int32`, `Int64`, `Int128`):** requires proving `rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`. In two's complement, `-IntN::MIN` does not fit in `IntN` and division triggers a hardware trap (`#DE` / `SIGFPE`) on x86-64.",
              "**Unsigned integers (`UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128`, `Size`, `USize`):** requires proving `rhs != 0`.",
              "**Lossless casts and verified exact casts:** to prevent intermediate overflows (for example when computing fees in basis points `amount * bps / 10_000`), widen first with `.to_u128` / `.to_i128` and narrow back to the target width with `.to_u64_exact` / `.to_i64_exact`. This automatically emits an `ExactCast` obligation requiring proof that `0 <= expr <= UInt64::MAX` (or `Int64::MIN <= expr <= Int64::MAX`)."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Verified `safe_div` and `compute_fee` (`examples/02_verified_ledger.dm`)",
            code: "type BasisPoints = UInt64 where self <= 10_000\ntype NonZeroI64  = Int64  where self != 0\n\n# Rules out both b == 0 (via `NonZeroI64`) and the `Int64::MIN / -1` hardware trap\nverified total def safe_div(a: Int64, b: NonZeroI64) -> res: Int64\n  requires !(a == Int64::MIN && b == -1)\n  ensures  res.to_int == a.to_int.trunc_div(b.to_int)\n\n  a / b\nend\n\n# Intermediate UInt128 arithmetic + `.to_u64_exact` proved free of truncation\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact # `ExactCast` obligation: bps <= 10_000 ==> wide <= amount <= UInt64::MAX\nend"
          },
          {
            type: "p",
            text: "**What happens if you forget to rule out `Int64::MIN / -1`?** Even though `b: NonZeroI64` already prevents division by zero, the verifier pinpoints the exact single pair of 64-bit values that would trigger a CPU trap:"
          },
          {
            type: "compare",
            leftTitle: "safe_div_bug.dm (missing MIN / -1 guard)",
            leftLang: "dm",
            leftCode: "type NonZeroI64 = Int64 where self != 0\n\nverified total def safe_div_bug(\n  a: Int64,\n  b: NonZeroI64\n) -> res: Int64\n  ensures res.to_int == a.to_int.trunc_div(b.to_int)\n  a / b\nend",
            rightTitle: "Real output of `dm verify safe_div_bug.dm`",
            rightLang: "text",
            rightCode: "error: formal verification failed in Demantoid native verifier\n  (module `Main`, fn `safe_div_bug`,\n   obligation `safe_div_bug_div_safe_0` [division safety]):\n  postcondition or safety obligation is not entailed on a reachable branch\n  goal: ((b != 0) && !(((a == -9223372036854775808) && (b == -1))))\n  counterexample: a = -9223372036854775808, b = -1\n  --> safe_div_bug.dm:8:3\n   |\n 8 |   a / b\n   |   ^^^^^"
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.4 BITWISE, MATCH (OR/RANGE/ADT), AND CALL-SITE REQUIRES
      // -----------------------------------------------------------------------
      {
        id: "bitwise-match-callsites",
        title: "Bitwise Arithmetic, `match` (Or/Range/ADT), and Call-Site `requires`",
        blocks: [
          {
            type: "p",
            text: "The solver natively models bitwise identities (`&`, `|`, `^`, `<<`, `>>`)—such as the equivalence between power-of-two masks and modulo `(addr & (2^k - 1)) == (addr % 2^k)`, mask bounds `(x & mask) <= mask`, and arithmetic/logical shifts—as well as `match`/`case` patterns with **Or** alternatives, **ranges**, and **ADTs** (`Option`/`Result`/`nil`). In addition, every call to a verified function or `impl` method automatically propagates its `requires` as a `CallRequires` obligation at the call site:"
          },
          {
            type: "code",
            lang: "dm",
            title: "bitwise_match_callsites.dm — 100% verified by `dm verify`",
            code: "# 1. Bitwise <-> modulo equivalence for page alignment (4 KiB)\nverified total def page_aligned?(addr: UInt64) -> res: Bool\n  ensures res == ((addr % 4096) == 0)\n  (addr & 4095) == 0\nend\n\n# 2. Mask bounds, XOR (reminder: Demantoid uses `^`, NOT `~`), and shifts\nverified total def mask_low_nibble(b: UInt8) -> res: UInt8\n  ensures res <= 15_u8\n  b & 0x0F_u8\nend\n\nverified total def clear_self_xor(x: UInt32) -> res: UInt32\n  ensures res == 0_u32\n  x ^ x\nend\n\nverified total def ipv4_header_bytes(ver_ihl: UInt64) -> res: UInt64\n  ensures res <= 60_u64\n  (ver_ihl & 15_u64) << 2\nend\n\n# 3. `case` with Or multi-patterns, `in`, and inline refinements\nverified total def days_in_month(\n  m: Int64 where 1 <= m <= 12\n) -> res: Int64 where 28 <= res <= 31\n  ensures (m in (4, 6, 9, 11) ==> res == 30)\n  ensures (m == 2 ==> res == 28)\n\n  case m\n  when 4, 6, 9, 11 then 30\n  when 2           then 28\n  when _           then 31\n  end\nend\n\n# 4. `match` over ADTs (`Option[T]` / `Result[T, E]`)\nverified total def unwrap_or_zero(opt: Option[Int64]) -> res: Int64\n  ensures match opt\n    when Some(v) then res == v\n    when None    then res == 0\n  end\n\n  match opt\n  when Some(v) then v\n  when None    then 0\n  end\nend\n\n# 5. `requires` propagation across functions (as in `05_zero_copy_packet_parser.dm`)\nverified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16\n  requires offset + 2 <= buf.size\n\n  hi = buf[offset].to_u16 << 8\n  lo = buf[offset + 1].to_u16\n  hi | lo\nend\n\nverified total def parse_port(pkt: Bytes) -> Option[UInt16]\n  return nil if pkt.size < 4\n  # Here `pkt.size >= 4` automatically proves `2 + 2 <= pkt.size` (`CallRequires`)!\n  Some(read_be_u16(pkt, 2))\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Linear arithmetic in parsers and ring buffers",
            text: "In `examples/05_zero_copy_packet_parser.dm`, chaining simple guards (`return Err(...) if pkt.size < 20` and `if total_len < ihl || total_len > pkt.size`) lets `dm verify` prove **7/7 theorems** across `parse_ethernet` → `parse_ipv4` → `parse_udp` → `inspect_dns_query`, eliminating *Heartbleed*-style out-of-bounds reads at the root."
          }
        ]
      },

      // -----------------------------------------------------------------------
      // 6.5 STRUCT INVARIANTS AND ARRAY THEORY (MCCARTHY ROW)
      // -----------------------------------------------------------------------
      {
        id: "invariantes-struct-arrays",
        title: "`struct` Invariants (Direct and Nested) and Array Theory (`Select`/`Store`)",
        blocks: [
          {
            type: "p",
            text: "A `struct` can declare one or more `invariant` clauses over its fields (`@field`) and generic `const` parameters (`N`, `CAPACITY`). The verifier enforces the standard inductive discipline:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**On entry** to any verified method on the struct (or receiving the struct as a parameter), its `invariant` clauses are assumed true—including the invariants of **nested structs** (for example, when `UartDriver` holds `rx_buf: FixedRingBuf[UInt8, 256]` and `tx_buf: FixedRingBuf[UInt8, 256]` in `examples/04_baremetal_uart_ringbuf.dm`).",
              "**On exit** from each verified method (along every return path), the verifier emits a `StructInvariant` obligation requiring proof that every `invariant` still holds after the mutations.",
              "**McCarthy ROW (*Read-Over-Write*) Array Theory:** reads `a[j]` and field-granular writes `@data[i] = v` or `@accounts[i].balance = ...` are modeled in VIR with `select(a, j)` and `store(a, i, v)`, governed by the exact axiom `select(store(a, i, v), j) == ite(i == j, v, select(a, j))`. If you modify `arr[i]` and want to prove that `arr[j]` did not change, the solver requires proving `i != j`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Verified `FixedRingBuf[T, const N]` (`examples/04_baremetal_uart_ringbuf.dm`) + disjoint ROW",
            code: "struct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  verified total def push!(byte: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n\n    # Linear arithmetic (no `%`): solver proves `0 <= tail < N` and `@len + 1 <= N`\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n\n    @data[tail] = byte\n    @len += 1\n    true\n  end\nend\n\n# McCarthy ROW axiom: with `i != j`, `select(store(arr, i, v), j) == select(arr, j)`\nverified total def write_preserves_other(\n  mut arr: FixedArray[Int64, 4],\n  i: Size,\n  j: Size,\n  v: Int64\n) -> res: Int64\n  requires i < 4 && j < 4 && i != j\n  ensures  res == old(arr[j])\n\n  arr[i] = v\n  arr[j]\nend"
          },
          {
            type: "p",
            text: "**What happens if a method violates a struct `invariant` or reads a potentially aliased index `arr[j]` without `i != j`?** `dm verify` catches both errors immediately and constructs concrete counterexamples:"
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
      // 6.6 VERIFIED WHILE LOOPS AND BOUNDED RECURSION
      // -----------------------------------------------------------------------
      {
        id: "bucles-while-recursion",
        title: "Verified `while` Loops (`invariant`, `decreases`, `forall`) and Bounded Recursion",
        blocks: [
          {
            type: "p",
            text: "`while` loops inside `verified total def` are not heuristically unrolled or *bounded model checked*: they are proved by **complete mathematical induction** for any number of iterations via exactly three obligations:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Initiation (`LoopInvariantInit`):** the state prior to the loop must entail every `invariant` before the first iteration.",
              "**Inductive preservation (`LoopInvariantPreserve`):** starting from fresh symbolic variables (`__while_i`, `__while_acc`) satisfying `invariant && cond`, the loop body (and every `next` jump) must re-establish `invariant`. If a `return` occurs inside the loop, that branch directly proves `ensures` and struct invariants; a `break` exits to the code following the loop while retaining all facts accumulated along that branch.",
              "**Termination (`LoopDecreases`):** the `decreases m` expression must satisfy `0 <= m_after < m_before` on every iteration that continues looping. Likewise, **every recursive `verified`/`total` function requires a `decreases` clause** in its header."
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Critical range rule in `forall`: `0...i` (exclusive) vs `0..i` (inclusive)",
            text: "In Demantoid, `a...b` is half-open `[a, b)` and `a..b` is inclusive `[a, b]` ([Ch. 2](#guide/sintaxis-ergonomia)). In a loop scanning `i = 0, 1, ..., CAPACITY - 1`, before inspecting position `i` you have only checked indices `0, 1, ..., i - 1`—that is, **`invariant forall k in 0...i: @used[k]`**. Upon entry with `i = 0`, `0...0` is the empty range (vacuously true). If you accidentally write `0..i`, on entry with `i = 0` the range `0..0` contains `k = 0` and requires proving `@used[0]` before checking it, immediately failing `LoopInvariantInit`."
          },
          {
            type: "code",
            lang: "dm",
            title: "`while` loop with `forall k in 0...i` (`examples/06_slab_allocator_and_ffi.dm`) + recursion with `decreases`",
            code: "struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE >= 8 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nimpl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]\n  verified total def alloc! -> res: BlockToken?\n    ensures match res\n      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n\n    return nil if @free_count == 0\n\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return BlockToken.new(index: i)\n      end\n      i += 1\n    end\n    nil # Unreachable: `@free_count > 0` and `forall k in 0...CAPACITY: @used[k]` contradict each other!\n  end\nend\n\n# Verified recursion: mandatory `decreases n` proves 0 <= n - 1 < n\nverified total def sum_up_to(n: UInt64) -> res: UInt64\n  requires n <= 1_000\n  ensures  res >= n\n  decreases n\n\n  if n == 0 then 0 else n + sum_up_to(n - 1) end\nend"
          },
          {
            type: "p",
            text: "Let's look at the real `dm verify` diagnostics for the three classic loop and recursion mistakes: (1) using `0..i` instead of `0...i`, (2) writing a non-inductive invariant (`acc += 2` with `invariant acc == i`), and (3) forgetting `decreases` on a recursive function:"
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
      // 6.7 SPEC DEF MATHEMATICAL MODELS AND PROOF BLOCKS
      // -----------------------------------------------------------------------
      {
        id: "spec-def-y-proof",
        title: "`spec def` Mathematical Models and `proof { ... }` Blocks",
        blocks: [
          {
            type: "p",
            text: "To express global properties over entire collections—such as conservation of total monetary supply in a ledger or the exact count of free slots in a slab—Demantoid provides two *ghost* tools that are completely erased before machine code generation:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`spec def`:** pure mathematical functions over arbitrary-precision integers `Int` and functional views (`.view.map(|a| a.balance.to_int).sum` lowered to `SeqSum`, or `.view.count(|u| !u)` lowered to `CountBool`). Never emitted into LLVM IR and never consumes runtime cycles.",
              "**`proof { ... }`:** proof-assistance blocks (also erased at runtime) that invoke core inductive lemmas, such as `Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)`."
            ]
          },
          {
            type: "callout",
            kind: "verified",
            title: "`proof { ... }` is NOT `trusted` in disguise",
            text: "A `proof` block **never** introduces unchecked axioms or bypasses the verifier. When lowering `Seq.lemma_sum_two_updates(seq, i, d1, j, d2)` to VIR, `demantoid-verify` emits a `ProofLemma` obligation requiring proof that: (1) `0 <= i < seq.size`, (2) `0 <= j < seq.size`, (3) `i != j`, and (4) the actual mutations applied to both positions match `d1` and `d2` exactly. Only then does it supply the fact `sum(seq_after) == sum(seq_before) + d1 + d2` to the solver."
          },
          {
            type: "code",
            lang: "dm",
            title: "Verified global conservation (`examples/02_verified_ledger.dm`)",
            code: "struct Ledger\n  accounts: Array[Account]\nend\n\nimpl Ledger\n  # Ghost mathematical model: 0 bytes and 0 instructions at runtime\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(\n    i: Size,\n    j: Size,\n    amount: PositiveU64\n  ) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      # Emits `ProofLemma` checking bounds, `i != j`, and deltas (-amount, +amount)\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n\n    Ok(Unit)\n  end\nend"
          },
          {
            type: "p",
            text: "Let's verify with `dm verify` that `proof { ... }` cannot be fooled: if you remove `requires i != j` or add `amount` to both accounts (breaking conservation of money), the verifier rejects both functions with exact counterexamples:"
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
      // 6.8 CERTIFICATES, SPECS.LOCK, AND BOUNDARIES
      // -----------------------------------------------------------------------
      {
        id: "certificados-specslock-fronteras",
        title: "`--emit-cert` Certificates, Anti-*Spec-Gaming* `specs.lock`, and Boundaries",
        blocks: [
          {
            type: "p",
            text: "A real risk in verified codebases (especially across large teams or with coding agents) is ***spec gaming***: “fixing” a failing proof by silently weakening an `ensures` clause, dropping an `invariant`, or wrapping the function in `trusted`. Demantoid defends against this with two CI-auditable mechanisms:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Human-readable certificates `--emit-cert <dir>`:** writes `<Module>.vir.txt` containing every generated VIR obligation, its `[PROVED]`/`[FAILED]` status, the number of branches explored, and exact elapsed milliseconds.",
              "**Cryptographic `specs.lock` fingerprint (`--lock-specs` / `--check-lock`):** computes a canonical SHA-256 over all contracts (`requires`, `ensures`, `invariant`, `where`, `const`, `verified`/`total`/`trusted` signatures, and `extern_spec`). In CI, `--check-lock` runs **before** the solver and fails instantly if any contract or TCB boundary drifted from the approved lockfile."
            ]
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
            type: "table",
            caption: "Honest boundaries: what `demantoid-verify` proves natively vs. what should stay outside",
            headers: ["Domain / Construct", "Support in `dm verify`", "Design recommendation"],
            rows: [
              ["Exact integer arithmetic (`Int8..64`, `UInt8..64`, `Size`, `Int` in `spec`), LIA, GMI, `/` and `%`", "**Full native**", "Ideal core for accounting, indices, protocols, calendars, and bounds."],
              ["Bitwise (`&`, `|`, `^`, `<<`, `>>`), power-of-2 alignment, masks", "**Full native**", "Perfect for MMIO drivers, binary parsers, and bitfields."],
              ["MVS structs, direct/nested invariants, `FixedArray`/`Array`/`Bytes` (McCarthy ROW)", "**Full native**", "Use disjoint indices (`i != j`) and linear arithmetic in ring buffers."],
              ["ADTs (`Option`/`Result`/enums), Or/Range `match`, `while` with `invariant`/`decreases`/`forall`, recursion with `decreases`", "**Full native**", "Use `0...i` (exclusive) in `forall` and always bound `decreases`."],
              ["`spec def` (`.sum`, `.count`) and `proof { Seq.lemma_sum_two_updates }`", "**Full native**", "Global conservation and free-slot counting at zero runtime cost."],
              ["IEEE 754 floating point (`Float32`/`Float64`)", "**Outside SMT core**", "Keep floating-point math in regular functions; verify indices/sizes in `verified total def` helpers (like `std.core.simd`)."],
              ["Heap `String`/`StrView` operations (regex, formatting, JSON) and I/O / sockets", "**Opaque (outside `verified`)**", "Separate the I/O and text layer from mathematical logic; validate at the boundary with “Parse, Don't Validate”."],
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
    readMinutes: 18,
    summary:
      "How every contract proved by demantoid-verify, every where refinement, MVS rules, and no_alloc translate inside demantoid-opt and LLVM 23 into @llvm.assume, range(iN lo, hi), nsw/nuw, noalias, willreturn, nofree, nosync, portable SIMD (std.core.simd), auto-parallelism, and multi-tier benchmarking with dm bench.",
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
            type: "p",
            text: "In most languages, adding contracts, domain checks, or invariants hurts runtime performance. In Demantoid the relationship is the exact inverse: **the more you prove statically, the more mathematical information LLVM 23 receives and the faster your binary compiles and runs**."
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
            text: "Below is a real `no_alloc` module with refinements (`PositiveU64`, `BasisPoints`, inline `where`), `requires`, MVS `mut`, and `verified total def`, compared side by side with the **actual LLVM 23 IR** produced by `./target/debug/dm build --verified -O3 --emit-llvm`:"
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
            type: "p",
            text: "Demantoid exposes 7 optimization levels (`OptLevel` in `crates/demantoid-opt/src/config.rs`), plus fine-grained flags on `dm build`, `dm run`, and `dm bench` to control LTO, runtime contracts, target architecture, and parallelism:"
          },
          {
            type: "table",
            caption: "The 7 optimization levels of `dm build` and their defaults",
            headers: ["Level", "LLVM", "Default LTO", "Auto-parallel", "Fast-math", "When to use it"],
            rows: [
              ["`-O0`", "0", "`none`", "`false`", "`false`", "Fast debugging; disables `demantoid-opt` and preserves the literal control flow."],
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
              ["`--verified`", "Runs `demantoid-verify` before compiling (fails if any theorem fails). Additionally, at `-O2`/`-O3`/`-Os`/`-Oz`/`-Ofast` it **automatically disables redundant runtime checks** and unlocks all proof-driven optimizations (`@llvm.assume`, `range`, `willreturn`, `nofree`, `nsw`/`nuw`)."],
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
            type: "p",
            text: "When you need to squeeze maximum throughput out of vector units and multi-core CPUs without writing assembly or sacrificing safety, Demantoid combines three tools:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`std.core.simd` (100% `no_alloc`):** exposes four portable vector types that lower directly to LLVM vector types (`Vec4f64` → `<4 x double>`, `Vec4f32` → `<4 x float>`, `Vec4i32` → `<4 x i32>`, `Vec16u8` → `<16 x i8>`) with `add`, `sub`, `mul`, `fma`, `min`, `max`, `dot`, `hsum`, `clamp`, and `xor` on x86-64 (SSE/AVX2/FMA), ARM64 (NEON), and Wasm SIMD, plus 5 **formally verified** index helpers (`lane_clamp`, `align4_down`, `align16_down`, `chunks4`, `chunks16`).",
              "**Auto-parallelization of reduction loops (`--auto-parallel`):** at `-O3`/`-Ofast`, `demantoid-opt` detects `while i < n` loops with `+1`-strided `Int64` induction and a pure reduction (`+=` or `*=` over `Int64` or `Float64`, with no loop-carried dependencies) and generates multi-threaded *pthreads* code when `n >= --par-threshold` (default `262144`).",
              "**`dm bench`:** compiles multiple tiers in parallel (`--levels O0,O1,O2,O3,Ofast`), measuring compile time, binary size, and average sequential runtime across `--runs k` executions."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "simd_and_parallel.dm — `Vec4f64`/`Vec4f32`/`Vec4i32`/`Vec16u8` + auto-parallel reduction",
            code: "module SimdDemo\nimport std.core.simd\n\n# 1. AVX2/NEON dot product using `Vec4f64` and aligned scalar tail via `simd.align4_down`\ndef dot_f64_simd(xs: Array[Float64], ys: Array[Float64]) -> Float64\n  n = if xs.size < ys.size then xs.size else ys.size end\n  limit = simd.align4_down(n) # Verified helper: limit <= n && (limit % 4) == 0\n  acc = Vec4f64.zero\n  i: Size = 0\n  while i < limit\n    vx = Vec4f64.from4(xs[i], xs[i + 1], xs[i + 2], xs[i + 3])\n    vy = Vec4f64.from4(ys[i], ys[i + 1], ys[i + 2], ys[i + 3])\n    acc = vx.fma(vy, acc)     # Emits native vector FMA\n    i += 4\n  end\n  total = acc.hsum\n  while i < n\n    total += xs[i] * ys[i]\n    i += 1\n  end\n  total\nend\n\n# 2. Other portable widths: `Vec4f32`, `Vec4i32`, and `Vec16u8`\ndef demo_vectors\n  dot32 = Vec4f32.from4(1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32).dot(Vec4f32.splat(2.0_f32))\n  sum32 = Vec4i32.from4(10_i32, 20_i32, 30_i32, 40_i32).mul(Vec4i32.splat(3_i32)).hsum\n  u8sum = Vec16u8.splat(100_u8).add(Vec16u8.splat(55_u8)).clamp(0_u8, 128_u8).hsum\n  puts \"dot32=#{dot32}, sum32=#{sum32}, u8_hsum=#{u8sum}\"\nend\n\n# 3. Pure reduction detected as `Parallel reduction loops: 1` with `--auto-parallel`\ndef sum_squares_par(n: Int64) -> Int64\n  acc: Int64 = 0\n  i: Int64 = 0\n  while i < n\n    acc += i * i\n    i += 1\n  end\n  acc\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Compiling with auto-parallelism and multi-tier benchmarking via `dm bench`",
            code: "# Compile with SIMD + auto-parallelization (100k iteration threshold) and inspect report:\ndm build -O3 --auto-parallel --par-threshold 100000 --opt-report simd_and_parallel.dm -o bin/simd_par\n# => Vectorizable loops: 9 | Parallel reduction loops: 1 | Intrinsics lowered: 30\n\n# Multi-tier benchmark comparing O0, O2, O3, and Ofast (5 runs per level):\ndm bench --verified --levels O0,O2,O3,Ofast --runs 5 programs/17_stdlib_benchmarks.dm"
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
      {
        id: "hardware-x86-arm64-simd-cpu",
        title: "Complex x86_64 & ARM64 Instructions: `Vec[T, N]` SIMD, `dispatch cpu`, `saturating do`, and 128-Bit",
        blocks: [
          {
            type: "p",
            text: "Beyond LLVM's automatic optimizations, Demantoid provides **first-class, ergonomic, safe syntax** to exploit complex **x86_64** and **ARM64 (AArch64)** instructions without dropping into unreadable inline assembly or losing portability:"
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
            type: "code",
            lang: "dm",
            title: "hardware_x86_arm64.dm — Native SIMD, `saturating do`, `dispatch cpu`, `#[multiversion]`, `AtomicU128`, and cache control",
            code: "module HardwareShowcase\nimport std.core.cpu\nimport std.core.mem\nimport std.sync.atomic\n\n# 1. Explicit C ABI alignment to avoid false-sharing or use CMPXCHG16B\n#[repr(C, align(16))]\nstruct TaggedHead\n  ptr_addr: UInt64\n  gen: UInt64\nend\n\n# 2. Automatic multiversioning: the compiler clones variants and dispatches by CPU at runtime\n#[multiversion(\"x86_64:avx2,fma\", \"x86_64:sse4.2\", \"aarch64:neon\")]\ndef count_saturated(a: u8x16, b: u8x16) -> UInt64\n  c = saturating do\n    a + b                      # PADDUSB on x86_64 / UQADD on ARM64\n  end\n  (c == 255_u8).bitmask.popcount\nend\n\n# 3. Explicit CPU dispatch with target-feature isolation\ndef crc32c_word(seed: UInt32, x: UInt64) -> UInt32\n  dispatch cpu\n    when x86_64(\"sse4.2\")\n      CryptoHw.crc32c_u64(seed, x)     # Emits `crc32q` isolated with +sse4.2,+crc32\n    when aarch64(\"crc\")\n      CryptoHw.crc32c_u64(seed, x)     # Emits `crc32cx` isolated with +crc\n    else\n      CryptoHw.crc32c_u64(seed, x)     # Portable fallback\n  end\nend\n\ndef demo_hardware -> Int64\n  # 128-bit and double-width arithmetic with `(lo, hi)` destructuring\n  (lo, hi) = 0xFFFF_FFFF_FFFF_FFFF_u64.widening_mul(2_u64)\n  (q, r)   = (100_000_000_000_000_000_000_u128).div_rem_u64(1_000_000_000_u64)\n\n  # Half precision Float16 / BFloat16\n  h: Float16   = 1.5_f16 + 2.5_f16\n  bf: BFloat16 = 3.0_bf16 * 4.0_bf16\n\n  # SIMD quote scan + `mask.ones` loop (TZCNT + BLSR, 0 heap)\n  buf: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)\n  buf[2] = 34_u8; buf[11] = 34_u8\n  mask = (u8x16.from_array(buf) == 34_u8).bitmask\n  pos_sum: UInt64 = 0_u64\n  for bit in mask.ones\n    pos_sum += bit\n  end\n\n  # 128-bit atomic (LOCK CMPXCHG16B / ARM64 CASP) + cycle telemetry and spin_hint\n  atom = AtomicU128.new(1_u128)\n  _ = atom.compare_exchange!(1_u128, 2_u128)\n  t0 = Cpu.cycles\n  Cpu.spin_hint\n  t1 = Cpu.cycles\n\n  puts \"lo=#{lo} hi=#{hi} q=#{q} r=#{r} h=#{h.to_f64} bf=#{bf.to_f32} pos=#{pos_sum} dt=#{t1 - t0} align=#{Mem.align_of[TaggedHead]()}\"\n  0\nend"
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
