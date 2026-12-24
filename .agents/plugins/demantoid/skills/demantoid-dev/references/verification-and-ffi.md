# Native Formal Verification & C FFI Patterns

## 1. Native Pure-Rust Formal Verification Recipes (`dm verify`)

Demantoid's built-in verifier (`demantoid-verify`) proves contracts natively in pure Rust with **zero external dependencies**, using exact arbitrary-precision linear integer arithmetic (Simplex + Gomory Mixed-Integer cuts), bitwise reasoning, ADTs (`Option`/`Result`/`nil`), McCarthy Read-Over-Write arrays (`Select`/`Store`), direct & nested `struct` `invariant`s, `while` loops with `invariant`/`decreases`/`forall`, `spec def`/`proof` sequence lemmas, call-site `requires` verification, and concrete counterexample generation.

### Pattern A: MVS `mut` Struct Conservation Proof (`old(...)`)
Because MVS statically forbids mutable aliasing between `mut from` and `mut to`, the native verifier models the mutation as a pure state transform without separation logic:

```ruby
type PositiveU64 = UInt64 where self > 0

struct Account
  id: UInt64
  balance: UInt64
end

verified total def transfer!(mut from: Account, mut to: Account, amount: PositiveU64)
  requires from.balance >= amount
  requires to.balance + amount <= UInt64::MAX
  ensures  from.balance + to.balance == old(from.balance) + old(to.balance)
  ensures  from.balance == old(from.balance) - amount
  ensures  to.balance   == old(to.balance) + amount

  from.balance -= amount
  to.balance   += amount
end
```

### Pattern B: `match`/`case` Or & Range Patterns, `elsif`, Ternary & Inline `where`
The native verifier lowers `if`/`elsif`/`else`, `match`/`case` (including Or `when 4, 6, 9, 11` and Range `when 0..9` / `10..=19` / `20...30`), ternary `a < b ? a : b`, chained comparisons `0 <= x <= 8`, `in`/`not in`, `cfg with { ... }`, `{ a, b } = pair`, and inline `where` refinements directly into exact path-guarded VIR:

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

### Pattern C: Bitwise Masks, Shifts & Guarded Returns
Bitwise `&`, `|`, `^`, `<<`, `>>` and guarded returns (`return ... if` / `unless`) are natively verified:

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

### Pattern D: Call-Site `requires` Verification & Separating Loops
Calling a `verified total def` from another `verified total def` automatically proves the callee's `requires` at the call site:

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

Keep `Float64`/`Float32`, `StrView`/`String` heap operations, and unannotated loops outside `verified total def`, and extract pure arithmetic/index/mask invariants into `verified total def` helpers (or annotate `while` loops with `invariant` + `decreases` as shown below).

### Pattern E: `impl` Struct Invariants, Array `Select`/`Store`, `while` + `forall` & ADT `match`
Remember Demantoid's Ruby-style range syntax: `0...i` is half-open (`[0, i)`), while `0..i` and `0..=i` are inclusive (`[0, i]`).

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

### Pattern F: Contract-Driven LLVM Optimizations (`@llvm.assume`, `willreturn`, `noalias`)
Once `dm verify` passes, building with `--verified --no-runtime-contracts` at `-O2`/`-O3`/`-Ofast` strips runtime contract checks and feeds proven facts into LLVM:
- Verified `requires` (without `forall`) emit `call void @llvm.assume(i1 ...)`.
- `total def` emits `willreturn`; pure/readonly functions emit `memory(none)` / `memory(read)`; MVS `mut` / `Borrow` params emit `noalias` / `readonly`.

```bash
dm build --verified --no-runtime-contracts -O3 src/main.dm -o bin/app
```

### Debugging Verification Failures
1. Read the concrete **counterexample** printed directly by `dm verify file.dm` (e.g., `counterexample: b = 0` or `a = -9223372036854775808, b = -1`).
2. Run `dm verify file.dm --emit-cert /tmp/dm_certs` to inspect the `.vir.txt` verification certificate with `[PROVED]`/`[FAILED]` obligations.
3. Common causes:
   - Missing `requires` overflow or division guard (`a <= Int64::MAX - b`, `b > 0`, `!(a == Int64::MIN && b == -1)`).
   - Narrow integer (`UInt8`/`UInt16`/`UInt32`) missing explicit range bounds when arithmetic relies on them.
   - Violated callee `requires` at a call site inside a `verified total def`.
4. Lock contracts in CI:
   ```bash
   dm verify src/core.dm --lock-specs specs.lock
   dm verify src/core.dm --check-lock specs.lock
   dm build --verified src/main.dm -o bin/app
   ```

---

## 2. Idiomatic C FFI Library Wrapper Template

Wrap any C11 library (`.c` source or system `-l<lib>`) cleanly while keeping the TCB small and auditable via `dm audit`:

```ruby
module MyLibWrapper
import std.os.ffi

# 1. Exact C ABI layout
#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

# 2. External declarations with auto-link and Ruby-style aliasing
extern_spec("mylib", link: "mylib")
  def create(label: ffi.CStr, init: Int64) -> RawPtr as "mylib_counter_create"
  def inc!(handle: RawPtr) -> Int64                   as "mylib_counter_inc"
  def destroy!(handle: RawPtr)                        as "mylib_counter_free"
  def vec_scale!(mut v: Vec2C, factor: Float64)       as "mylib_vec2_scale"
end

# 3. Safe RAII wrapper around the opaque C handle
pub struct Counter
  raw: RawPtr
end

impl Drop for Counter
  def drop!
    close!
  end
end

impl Counter
  pub def open(label: StrView, init: Int64) -> Counter
    owned_label = label.to_string
    ptr = trusted(reason: "mylib_counter_create copies NUL-terminated label and returns owned handle") do
      mylib.create(owned_label.as_cstr, init)
    end
    Counter.new(raw: ptr)
  end

  pub def open? -> Bool = !ffi.null?(@raw)

  pub def inc! -> Int64
    return 0 if ffi.null?(@raw)
    trusted(reason: "@raw verified non-null before calling mylib_counter_inc") do
      mylib.inc!(@raw)
    end
  end

  pub def close!
    if !ffi.null?(@raw)
      trusted(reason: "Releases opaque C handle at most once and zeroes @raw") do
        mylib.destroy!(@raw)
      end
      @raw = ffi.null
    end
  end
end
```

### Compiling, Linking & Auditing
```bash
# Link directly against a C source file:
dm run --c-src csrc/mylib.c src/main.dm

# Link against a system/local library (or rely on `link:` inside extern_spec):
dm build -L /usr/local/lib -l mylib src/main.dm -o app

# Audit every extern_spec & trusted boundary (human-readable or CI JSON):
dm audit src/main.dm
dm audit src/main.dm --json
```
