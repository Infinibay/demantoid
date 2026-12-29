# Mastering `dm verify`, Contracts (`requires`/`ensures`/`invariant`) & Proof Engineering

Demantoid's built-in formal verifier (`demantoid-verify`) compiles `verified` / `total` functions into a pure functional Verification IR (VIR) and proves every obligation natively in **pure Rust with zero external SMT solvers**, using exact arbitrary-precision Linear Integer Arithmetic (Simplex + Gomory Mixed-Integer cuts), bitwise semantics, McCarthy Read-Over-Write (`Select`/`Store`) arrays, EUF congruence, ADT/pattern reasoning, and MVS state transforms.

---

## 1. Choosing the Right Verification & Contract Level

Not every function should be `verified total def`. Pick the right level for each layer of your program:

| Mechanism | Checked When | Use For |
| :--- | :--- | :--- |
| **`verified total def`** | Compile-time (`dm verify`) — proves termination + all `requires`/`ensures`/`DivSafe`/casts/invariants | Core algorithms, bounds/index math, financial conservation, alignment, bitwise codecs, protocol framing, ring buffers, schedulers, state transitions |
| **`verified def`** (without `total`) | Compile-time (`dm verify`) — proves safety & postconditions without requiring termination | Verified state loops where termination depends on external events (rare; prefer `verified total def`) |
| **`verified gpu kernel def`** | Compile-time (`dm verify`) — automatically proves `GpuBoundsSafe` (`V0010`), convergent `gpu.barrier!` (`V0014`), and race-free writes (`V0015`) | Every custom GPU kernel operating on `GpuSlice[T]` |
| **Regular `def` + `requires`/`ensures`** | Runtime (`--contracts=always\|debug\|off`, default `always`) | Public API boundaries, I/O wrappers, `Float64`/string functions where mathematical proof isn't applicable |
| **Refined `type` alias** (`type X = T where ...`) | Compile-time in `verified` + runtime `X.try_new(val) -> Result[X, String]` at boundaries | Domain invariants like `PositiveU64`, `Port`, `Percentage`, `NonZeroI64` |
| **`struct` `invariant`** | Assumed on entry, proved on exit of every `verified` method / constructor | Data-structure invariants (e.g., `RingBuf` `@len <= CAP`, `FixedSlab` `@free_count == @used.view.count(...)`) |

### The Golden Architecture: Verified Core + Imperative Shell
Keep `Float64`/`Float32`, `StrView`/`String` heap ops, FFI, and I/O in an outer regular `def`, and extract the integer/bounds/mask/conservation/state-machine logic into `verified total def` kernels. At the boundary, validate untrusted input with `Type.try_new(...)` or `if` guards, then call the verified kernel — `dm verify` checks every call-site `requires` automatically (`V0006`).

---

## 2. How to Write High-Quality `requires` & `ensures` (and Avoid Spec Bugs)

### Rules for Good `requires` (Preconditions)
1. **State the minimal domain assumptions** the function genuinely needs:
   - Division/remainder safety: `requires d != 0` (and for signed division `a / b`, `requires !(a == Int64::MIN && b == -1)` when `b` can be `-1`).
   - Overflow safety: `requires a <= Int64::MAX - b` or tighter domain bounds like `requires 0 <= n <= 1_000_000`.
   - Slice/buffer relationships: `requires len >= 0 && offset <= len && count <= len - offset`.
2. **Never write contradictory preconditions** (e.g., `requires x > 10 && x < 5` or `requires x < 0` on a `UInt64`). Contradictory preconditions make **every** `ensures` pass vacuously (`false ==> anything`).
3. **Prefer inline `where` refinements or `type` aliases** for reusable preconditions:
   ```ruby
   type Percentage = Int64 where 0 <= self <= 100
   verified total def clamp_pct(x: Int64) -> r: Percentage
     ...
   end
   ```

### Rules for Good `ensures` (Postconditions)
1. **Specify observable behavioral properties, not tautologies**:
   - **Bad (tautological)**: `ensures r >= 0` on a `UInt64` (already guaranteed by the type alone!), or `ensures r == r`, or `ensures x > 0 ==> x > 0`.
   - **Bad (too weak)**: `ensures r >= 0` for a `clamp(x, lo, hi)` function (misses `lo <= r <= hi` and exact clamping behavior).
   - **Good**: `ensures lo <= r <= hi && (x < lo ==> r == lo) && (x > hi ==> r == hi) && (lo <= x <= hi ==> r == x)`.
2. **State conservation & frame properties on `mut` parameters using `old(...)`**:
   - On `Err(_)` branches, prove **atomicity / rollback**: `from == old(from) && to == old(to)`.
   - On `Ok(_)` branches, prove **conservation**: `from.balance + to.balance == old(from.balance) + old(to.balance)`.
3. **Name the return value** (`-> res: Int64` or `-> r: Result[Unit, Err]`) so `ensures` clauses read cleanly.

### Always Run `--audit-specs` to Catch Weak, Vacuous, or Tautological Contracts!
```bash
dm verify src/core.dm --suggest --audit-specs
```
`--audit-specs` runs 3 formal integrity checks on every verified function:
1. **`[VACUOUS_REQUIRES]`**: Proves `pre_assumptions ==> false`. If triggered, your preconditions are impossible to satisfy — fix them immediately!
2. **`[TAUTOLOGICAL_ENSURES]`**: Checks whether an `ensures` clause holds for an **arbitrary unconstrained** output while ignoring the body. If triggered, the postcondition says nothing about what the function actually computes.
3. **Adversarial Contract Witnesses**: Ignoring the implementation body, synthesizes concrete extreme `(input, output)` pairs permitted by `requires && ensures` (probing `0`, `Int64::MAX`, `1_000_000`, `Int64::MIN`, `-1`). Inspect these witnesses: if a witness shows an output you would consider a bug (e.g., `res = 0` when inputs are positive), your `ensures` clause is too weak and should be strengthened!

---

## 3. Native Verifier Capabilities & Proof Recipes

### Recipe A: MVS `mut` Struct Conservation & Atomic Rollback (`old(...)`)
Because MVS statically guarantees `mut from` and `mut to` never alias, no `requires from != to` or separation logic is needed:
```ruby
type PositiveU64 = UInt64 where self > 0
enum TransferError = InsufficientFunds | Overflow

struct Account
  balance: UInt64
end

verified total def transfer!(
  mut from: Account,
  mut to: Account,
  amount: PositiveU64
) -> res: Result[Unit, TransferError]
  ensures match res
    when Ok(_)
      from.balance + to.balance == old(from.balance) + old(to.balance) &&
      from.balance == old(from.balance) - amount &&
      to.balance   == old(to.balance) + amount
    when Err(_)
      from == old(from) && to == old(to)
  end

  return Err(TransferError::InsufficientFunds) if from.balance < amount
  return Err(TransferError::Overflow)          if to.balance > UInt64::MAX - amount
  from.balance -= amount
  to.balance   += amount
  Ok(Unit)
end
```

### Recipe B: `match`/`case` Or & Range Patterns, Chained Comparisons & Inline `where`
```ruby
verified total def days_in_month(m: Int64 where 1 <= m <= 12) -> res: Int64 where 28 <= res <= 31
  ensures (m in (4, 6, 9, 11) ==> res == 30)
  ensures (m == 2 ==> res == 28)

  case m
  when 4, 6, 9, 11 then 30
  when 2           then 28
  when _           then 31
  end
end
```

### Recipe C: Bitwise Masks, Shifts, Exact Casts & Division Safety (`DivSafe`)
Every `/` and `%` automatically generates a width-aware `DivSafe` obligation (`rhs != 0 && !(lhs == IntN::MIN && rhs == -1)`). Exact narrowing casts (`.to_u64_exact`, `.to_i64_exact`) check target bounds (`V0002`).
```ruby
verified total def page_aligned?(addr: UInt64) -> res: Bool
  ensures res == ((addr % 4096) == 0)
  (addr & 4095) == 0
end

verified total def safe_ratio(a: Int64, b: Int64) -> res: Int64
  requires !(a == Int64::MIN && b == -1)
  ensures  (b == 0 ==> res == 0)
  ensures  (b != 0 ==> res == a / b)

  return 0 if b == 0
  a / b
end
```

### Recipe D: Modular Call-Site `requires` Chaining
Calling one `verified` function from another automatically checks the callee's `requires` at the call site (`V0006`) and assumes its `ensures` afterward:
```ruby
verified total def checked_half(x: Int64) -> res: Int64
  requires 0 <= x <= 1000
  ensures  0 <= res <= 500 && res * 2 <= x
  x / 2
end

verified total def caller_ok(n: Int64) -> res: Int64
  requires 0 <= n <= 500
  ensures  0 <= res <= 500
  checked_half(n * 2)
end
```

### Recipe E: Struct `invariant`, McCarthy ROW Arrays, `while` + `forall` + `decreases`
Remember Ruby range syntax: **`0...i` is half-open `[0, i)`**, while `0..i` is inclusive `[0, i]`!
Simple monotonic counter loops (`i = 0; while i < n; i += 1`) auto-infer `decreases` and basic counter bounds; complex loops should specify `invariant` and `decreases` explicitly:
```ruby
struct FixedSlab[const CAPACITY: Size]
  used: FixedArray[Bool, CAPACITY]
  free_count: Size

  invariant CAPACITY > 0
  invariant @free_count <= CAPACITY
  invariant @free_count == @used.view.count(|u| !u)
end

impl[const CAPACITY: Size] FixedSlab[CAPACITY]
  verified total def alloc! -> res: Size?
    ensures match res
      when Some(idx) then idx < CAPACITY && @used[idx] && @free_count == old(@free_count) - 1
      when None      then @free_count == 0
    end

    return nil if @free_count == 0
    i: Size = 0
    while i < CAPACITY
      invariant i <= CAPACITY
      invariant forall k in 0...i: @used[k]
      decreases CAPACITY - i

      if !@used[i]
        @used[i] = true
        @free_count -= 1
        return i
      end
      i += 1
    end
    nil
  end
end
```

### Recipe F: `spec def` Pure Models & `proof` Sequence Lemmas
For aggregate invariants across array elements (like sum conservation across two updated accounts), use `spec def` with `.view.map(...).sum` / `.view.count(...)` and invoke `proof { Seq.lemma_sum_two_updates(...) }` (verified for bounds, `i != j`, and exact deltas — never blindly trusted).

### Recipe G: Recursive Termination (`decreases`) & `indirect`/`Box[T]`
Every recursive `verified`/`total`/`spec` function requires a `decreases` measure (`V0011` if missing, `V0005` if not strictly decreasing while `>= 0`). `indirect enum` and `Box[T]` are lowered transparently in VIR:
```ruby
verified total def fib_bounded(n: Int64) -> r: Int64
  requires 0 <= n <= 30
  ensures  r >= 0
  decreases n

  return n if n <= 1
  fib_bounded(n - 1) + fib_bounded(n - 2)
end
```

### Recipe H: Verified GPU Kernels (`V0010`, `V0014`, `V0015`)
```ruby
verified gpu kernel def vec_saxpy(
  alpha: Float32,
  x: GpuSlice[Float32],
  y: GpuSlice[Float32],
  mut out: GpuSlice[Float32],
  n: Int64
)
  requires n >= 0 && x.len == n && y.len == n && out.len == n
  i = gpu.id
  return if i >= n
  fast_math do
    out[i] = alpha * x[i] + y[i]
  end
end
```
- **`V0010` (`GpuBoundsSafe`)**: Every `slice[idx]` must satisfy `0 <= idx < slice.len`.
- **`V0014` (`GpuBarrierConvergent`)**: Never place `gpu.barrier!` inside thread-divergent `if`/`while`/`match` (depending on `gpu.id`/`gpu.thread_id`) or after a thread-divergent early `return`.
- **`V0015` (`GpuDataRaceFree`)**: Every write to `mut out: GpuSlice[T]` must prove distinct threads write disjoint indices (`t1 != t2 ==> idx(t1) != idx(t2)`).

---

## 4. Debugging Verification Failures (`V0001`–`V0015`)

Follow this systematic workflow whenever `dm verify` fails:

1. **Run with `--suggest`**: `dm verify file.dm --suggest` groups cascading loop errors by root cause, prints concrete counterexamples, flags any `Opaque` expressions, and suggests copyable `requires`/`invariant` clauses.
2. **Decode the exact error code**:
   - `V0001` (`DivSafe`): Add `requires d != 0` and (for signed division) `!(a == IntN::MIN && b == -1)`, or guard with `return 0 if d == 0`.
   - `V0002` (`ExactCast` / overflow): Bound inputs before arithmetic or narrowing casts (`a <= Int64::MAX - b`).
   - `V0003` (`LoopInvariantInit`): Invariant doesn't hold *before* the loop enters — initialize variables before `while` or weaken the invariant.
   - `V0004` (`LoopInvariantPreserve`): Invariant holds on entry but fails after an iteration — check off-by-one (`0...i` vs `0..i`), missing frame invariant (unchanged variables must be stated if modified elsewhere), or loop condition.
   - `V0005` (`Decreases`): Termination measure can go negative or fail to shrink strictly — guard underflow and verify step `>= 1`.
   - `V0006` (`CallRequires`): Caller didn't establish callee's `requires` — add a guard before the call or propagate the `requires` upward.
   - `V0007` (`Ensures`): Postcondition failed on a reachable path — read the concrete counterexample!
   - `V0008` (`StructInvariant`): Returned/mutated struct violates its `invariant`.
   - `V0009` (`ProofLemma`): Lemma preconditions (`i != j`, bounds, deltas) weren't entailed.
   - `V0010` / `V0014` / `V0015`: GPU bounds, barrier convergence, or write race.
   - `V0011` / `V0012`: Missing `decreases` on recursive or mutually recursive verified function.
3. **Inspect the `.vir.txt` certificate** when a counterexample looks surprising:
   ```bash
   dm verify file.dm --emit-cert /tmp/dm_certs
   ```
   Check for `Opaque(...)` terms: if an unsupported construct (e.g., `Float64`, heap `String`, or unverified helper call) leaked into a verified expression, extract the integer core cleanly.

---

## 5. Production Release Modes, `--retain-guards` & Anti-Spec-Gaming

| Command | Behavior |
| :--- | :--- |
| `dm verify app.dm --suggest --audit-specs` | Prove all contracts + audit for vacuity, tautologies, and weak specs |
| `dm verify app.dm --lock-specs specs/specs.lock` | Prove & write SHA-256 hash of every contract + TCB boundary |
| `dm verify app.dm --check-lock specs/specs.lock` | Fail CI immediately if any `requires`/`ensures`/`invariant` or TCB entry drifted |
| `dm build --verified -O3 app.dm -o app` | Gate on proof, elide proved runtime checks, emit `@llvm.assume` / `willreturn` / `noalias` |
| `dm build --verified --retain-guards -O3 app.dm -o app` | Gate on proof, **keep runtime contract checks intact**, disable `@llvm.assume` (alias `--no-assume`) for defense-in-depth at untrusted FFI/hardware boundaries |
| `dm build --contracts=always\|debug\|off ...` | Control runtime contract checks on non-`verified` `def`s (default: `always`; `debug` checks at `-O0` only) |

In `demantoid.toml`:
```toml
[verify]
verify_gate = true
specs_lock = "specs/specs.lock"
```
