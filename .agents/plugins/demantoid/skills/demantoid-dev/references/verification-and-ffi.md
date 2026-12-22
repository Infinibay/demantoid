# Lean 4 Verification & C FFI Patterns

## 1. Lean 4 Verification Recipes (`dm verify`)

### Pattern A: MVS `mut` Struct Conservation Proof (`old(...)`)
Because MVS statically forbids mutable aliasing between `mut from` and `mut to`, Lean 4 models the mutation as a pure state transform:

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

### Pattern B: Branching with `elsif` (Lowered to Lean 4 VIR)
`if ... elsif ... else ... end` is lowered directly to nested `if/then/else` terms in Lean 4 VIR, including division-safety path guards:

```ruby
verified total def clamp_i64(x: Int64, lo: Int64, hi: Int64) -> res: Int64
  requires lo <= hi
  ensures  res >= lo && res <= hi

  if x < lo
    lo
  elsif x > hi
    hi
  else
    x
  end
end
```

### Pattern C: Division Safety & Overflow Guards
Every `/` or `%` triggers an automatic `_div_safe` theorem (`rhs != 0 && !(lhs == Int64::MIN && rhs == -1)`). Add explicit `requires` bounds for overflow-free `omega` proofs:

```ruby
verified total def div_ceil_i64(a: Int64, b: Int64) -> res: Int64
  requires a >= 0 && b > 0 && a <= Int64::MAX - b
  ensures  res >= 0 && res * b >= a && (res == 0 || (res - 1) * b < a)

  if a == 0
    0
  else
    (a + b - 1) / b
  end
end
```

### Pattern D: Separating Loops from Verified Kernels
Keep loops, bitwise ops, `Float64`, and `Bytes`/`Array` indexing in normal functions, and extract pure arithmetic/index invariants into `verified total def` helpers (just like `std/ringbuf.dm`, `std/checksum.dm`, and `std/linalg.dm`).

### Debugging Lean 4 Proof Failures
1. Run `dm verify file.dm --emit-lean /tmp/dm_lean` and inspect the generated `.lean` theorem that failed.
2. Common causes:
   - Missing `requires` overflow guard (e.g., `a <= Int64::MAX - b`, `b > 0`, `!(a == Int64::MIN && b == -1)`).
   - Narrow integer (`UInt8`/`UInt16`/`UInt32`) missing explicit `requires x <= 255` bound.
   - Using bitwise operators, `while`, or calling a `verified total def` without an `ensures` clause.
3. Lock contracts in CI:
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
import std.ffi

# 1. Exact C ABI layout
#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

# 2. External declarations with auto-link and Ruby-style aliasing
extern_spec("mylib", link: "mylib")
  def create(label: CStr, init: Int64) -> RawPtr as "mylib_counter_create"
  def inc!(handle: RawPtr) -> Int64               as "mylib_counter_inc"
  def destroy!(handle: RawPtr)                    as "mylib_counter_free"
  def vec_scale!(mut v: Vec2C, factor: Float64)   as "mylib_vec2_scale"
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
  pub def open(label: Str, init: Int64) -> Counter
    ptr = trusted(reason: "mylib_counter_create copies NUL-terminated label and returns owned handle") do
      mylib.create(label.as_cstr, init)
    end
    Counter.new(raw: ptr)
  end

  pub def open? -> Bool = !ffi_null?(@raw)

  pub def inc! -> Int64
    return 0 if ffi_null?(@raw)
    trusted(reason: "@raw verified non-null before calling mylib_counter_inc") do
      mylib.inc!(@raw)
    end
  end

  pub def close!
    if !ffi_null?(@raw)
      trusted(reason: "Releases opaque C handle at most once and zeroes @raw") do
        mylib.destroy!(@raw)
      end
      @raw = ffi_null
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
