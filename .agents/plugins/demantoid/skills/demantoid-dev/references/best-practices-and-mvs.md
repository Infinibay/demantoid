# Idiomatic Demantoid, MVS Architecture & Concurrency Best Practices

Write Demantoid by leaning into **Mutable Value Semantics (MVS)**, **composition over inheritance**, **panic-free error handling**, and **structured concurrency** — never fighting the compiler by porting Rust lifetime patterns, Ruby monkey-patching, or C raw pointers.

---

## 1. MVS Ownership & Value Categories

Demantoid has **three value categories** and **zero garbage collection / zero `<'a>` lifetimes**:

1. **`Copy` (stack/register bitwise copy, 0 heap)**:
   - Primitives (`Int8..Int128`, `UInt8..UInt128`, `Float16..Float64`, `Float8*`, `Float4*`, `Bool`, `Unit`), SIMD `Vec[T, N]`, `Handle[T]`, `StrView`, `Bytes`, `GpuSlice[T]`, `PoolCursor[T]`, `RawPtr`, and POD structs containing only `Copy` fields.
2. **Clonable Owned (RAII, deterministic LIFO `Drop`)**:
   - **`String`**: 24B (64-bit), 4-state tagged (23B inline SSO + `.rodata` Static + ARC Heap + Region). Cloning is **O(1)** (atomic refcount bump or inline copy).
   - **`Array[T]`**: **Unique-owner O(N) deep copy (NOT COW!)**. `Map[K, V]` and `Set[T]` are likewise owned collections.
   - Plain `struct`s containing owned fields: `b = a`, `arr.push!(a)`, `S.new(f: a)` clone `a` (`a` remains usable). Use **`take a`** for a guaranteed **0-copy move** (`M0001` prevents reusing `a`). `return local` is always a 0-copy move.
3. **Move-Only Resources (never implicitly cloned)**:
   - Any `struct` implementing `impl Drop`, `Pool[T]`, `DmRegion`, `File`, `OwnedFd`, `GpuBufF32`/`GpuBufI32`, and FFI RAII handles (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`). Attempting implicit clone triggers `M0001` / `M0006`; transfer ownership explicitly with `take`.

### Parameter Passing Rules (Best Practices)
- **Default to immutable borrow (`x: T`)**: Zero copies, zero moves; mutating `x` or projecting `mut x.field` is rejected (`M0002` / `M0003`).
- **Use `mut x: T` for exclusive in-place mutation**: Must be written at **both** definition and call site (`normalize!(mut buf)`). The compiler statically forbids aliasing (`M0004`) and emits LLVM `noalias`.
- **Use `take x: T` when consuming ownership**: Always use `take` for move-only resources, `linear view struct`s, or when transferring a large `Array[T]` into a struct/worker to avoid O(N) cloning.
- **Use `uses(@field)` / `uses(mut @field)` for partial borrows on `self`**: Avoids borrow conflicts when calling a helper method while iterating over another field:
  ```ruby
  impl SceneTree
    pub def apply_theme_to(uses(@config), mut node: SceneNode)
      # Reads only @config -> statically disjoint from `mut @nodes`
    end

    pub def refresh_all!
      @nodes.each_mut { |_h, mut node| apply_theme_to(mut node) }
    end
  end
  ```
- **Local bindings are mutable by default**: Write `total = 0` (not `mut total = 0` — `dm fix` strips redundant `mut` on locals).

---

## 2. Choosing the Right Data Structure & Memory Layer

### Regular `struct` vs `view struct`
- Regular `struct` **exclusively owns** its fields. It **cannot** hold `StrView`, `Bytes`, `GpuSlice[T]`, `PoolCursor[T]`, or another `view struct` (`M0005`).
- Use **`view struct`** for zero-copy parsers, protocol headers, and cursors that live strictly on the stack/registers:
  ```ruby
  view struct HttpRequestLine
    method: StrView
    path:   StrView
    version: StrView
  end
  ```
- Mixed `String` + `StrView` branches in `if`/`match` automatically widen to `StrView` with 0 heap allocations unless the target type is owned `String`.

### Recursive Trees & ASTs: `indirect enum` and `Box[T]`
Prefer **`indirect`** over `Pool[T]` whenever your structure is an owned tree/AST/list without back-pointers or cycles:
```ruby
pub indirect enum Expr =
  | Lit(Int64)
  | Add(Expr, Expr)
  | Mul(Expr, Expr)
  | Neg(Expr)

pub struct ListNode
  head: Int64
  tail: indirect ListNode?   # 8-byte niche pointer (null = None, 0 tag overhead!)
end
```
- Single-owner recursive RAII `Drop` (0 GC, 0 `<'a>`).
- `Box.new(val)` auto-derefs fields and methods (`boxed.head = 99`).
- Transparent in `dm verify` (`verified total def` works directly over `indirect enum` and `Box[T]`).
- Direct infinite-size recursion without `indirect` / `Box[T]` is caught by `T0025`.

### Read-Only Multi-Owner Sharing: `Shared[T]`
Use **`Shared[T]`** for immutable snapshots, route tables, or configs shared across `task_scope` workers or components without deep copies:
```ruby
cfg = Shared.new(ServerConfig.new(host: "api.demantoid.dev".to_string, port: 8443))
cfg2 = cfg.clone                 # O(1) atomic ARC bump
puts cfg.port                    # Zero-copy read-only auto-deref
puts cfg.endpoint                # Calls immutable methods directly
```
- Any attempt to mutate through `Shared[T]` fails with `M0002`, making reference cycles and data races impossible.
- `Drop` executes deterministically once when `strong_count` reaches `0`.

### Graphs, Parent Pointers & ECS: `Pool[T]`, `Handle[T]?`, `PoolCursor[T]`
Use **`Pool[T]`** when nodes need parent links, DAG/graph edges, or stable O(1) handles without cycles:
```ruby
struct TreeNode
  name:   String
  value:  Int64
  parent: Handle[TreeNode]?      # 8-byte niche (gen == 0 encodes None)
end

tree = Pool[TreeNode].new
root_h = tree.insert!(TreeNode.new(name: "Root".to_string, value: 100, parent: nil))
leaf_h = tree.insert!(TreeNode.new(name: "Leaf".to_string, value: 25,  parent: root_h))

# 2nd-class PoolCursor[T] with automatic `?.` handle chaining (M0004/M0005 safe)
if cur = tree.at(leaf_h)
  parent_name = cur.parent?.name ?? "none"
end

# Non-trapping lookup & extraction
if node = tree.get(leaf_h) ... end
if owned = tree.take!(leaf_h) ... end

# Disjoint dual-node mutation (returns false if h1 == h2)
tree.with_pair!(h1, h2) do |mut a, mut b|
  a.value -= 5
  b.value += 5
end
```
- `Handle[T]` packs a **12-bit `pool_id` + 20-bit generation** + 32-bit index, rejecting both stale ABA handles and handles from a different `Pool[T]`.
- `tree[h]` traps on stale handles; prefer `tree.get(h)` / `tree.at(h)` / `tree.contains?(h)` on untrusted handles.

### Phase-Scoped Scratch Memory: `region do |arena| ... end`
Use lexical bump arenas for request/frame-scoped temporary strings:
```ruby
region do |arena|
  tmp = arena.alloc_string("scratch")
  # O(1) bulk reclamation on `end`; promote with `tmp.to_string` if returning
end
```

### Must-Use Protocol Enforcement: `linear view struct`
Use **`linear view struct`** when silently dropping a value would be a bug (uncommitted transactions, unacknowledged packets, unclosed state-machine transitions):
```ruby
linear view struct TxGuard
  id: Int64
end

def commit!(take tx: TxGuard) -> Int64
  { id } = tx
  id
end

def rollback!(take tx: TxGuard) -> Int64
  { id } = tx
  -id
end
```
- Compiler statically enforces consumption via `take` or destructuring on **every** control-flow path:
  - `M0042`: linear value silently dropped at scope exit or early `return`.
  - `M0043`: linear value consumed in one `if`/`match` branch but not another.
  - `M0005`: cannot store a `linear view struct` inside a regular `struct`.

---

## 3. Panic-Free Error Handling (`T0020` Ban on `.unwrap`)

Calling `.unwrap` or `.unwrap_err` is a **compile error (`T0020`)**. Use the idiomatic Demantoid pattern for each situation:

| Situation | Idiomatic Demantoid |
| :--- | :--- |
| Propagate `Err`/`None` to caller | `val = try parse_int(raw)` (runs `defer` & RAII `Drop` on early return) |
| Default value (lazy) | `port = env_port ?? 8080` or `res.unwrap_or(0)` |
| Lazy initialize optional | `cache ??= compute_expensive` |
| Guarded early exit | `val = parse_int(raw) or return Err(ParseError.new(...))` |
| Loop skip / exit | `item = next_item or next` / `item = next_item or break` |
| Multi-line recovery | `cfg = load_cfg(path) or do log.warn!("using defaults"); default_cfg end` |
| Pattern binding | `if Some(v) = opt ... end`, `if Ok(v) = res ... end`, `while Some(v) = it.next! ... end` |
| Flow narrowing | `return 0 if opt == nil; opt + 1` (compiler narrows `opt` to `T` automatically) |
| Runtime refinement boundary | `pos = try PositiveU64.try_new(raw_amount)` |
| Exhaustive branching | `match res when Ok(v) ... when Err(e) ... end` |

---

## 4. Composition Over Inheritance

Demantoid has **no classes and no inheritance**. Build clean abstractions with:

- **Static polymorphism by default**: Passing `item: Drawable` or `[T: Drawable]` monomorphizes with zero vtable overhead.
- **Composite trait aliases**: `trait InteractiveWidget = Drawable + Clickable`.
- **Closed dispatch (0 heap, 0 vtable)**: `enum UiElement = Button | Label` + `impl Drawable for UiElement via variants`.
- **Open heterogeneous collections**: `Array[any Drawable]` (explicit dynamic dispatch only where plugins/open extensibility require it; static-only methods like `def clone_self -> Self` do not block `any Drawable` for other methods).
- **1-line delegation**: `impl Timestamped for Button via @audit` and `delegate :info, :warn to: @logger`.
- **Scoped lexical extensions (no global monkey-patching)**:
  ```ruby
  module TextExt
    extend StrView
      def blank? -> Bool = self.trim.empty?
    end
  end
  using TextExt
  ```
- **Method aliases**: `#[alias("length")] def size -> Int64` (zero-overhead compile-time alias).
- **Derives**: `#[derive(Eq, Ord, Hash, Show, Default, Clone, Serialize, Deserialize)]`.

---

## 5. Structured Concurrency & Deadlock Prevention

Demantoid provides **two structured executors** — pick the right one for your workload:

1. **CPU-bound parallelism → `task_scope`** (OS threads / `pthreads`, auto-joined on scope exit):
   ```ruby
   total = task_scope do |scope|
     a = scope.spawn(take left_buf)  { |buf| compute(buf) }
     b = scope.spawn(take right_buf) { |buf| compute(buf) }
     a.join + b.join
   end
   ```
   - Read-only `Shared[T]` handles and `String` (O(1) COW) share safely across spawns with zero data races.
   - Mutating an outer non-sync local inside `spawn` or mutating a local while borrowed by an active spawn fails with **`M0010`**.
   - Dropping a non-`_` task handle without `.join`/`.await`/`.wait` emits **`W0001`**.

2. **I/O-bound concurrency → `io_scope` + `async def`** (cooperative single-threaded `poll(2)` reactor fibers, zero extra OS threads):
   ```ruby
   async def fetch_metric(id: Int64) -> Int64
     # ...
   end

   io_scope do |io|
     t1 = fetch_metric(1)
     t2 = fetch_metric(2)
     sum = t1.await + t2.await
   end
   ```

3. **Shared mutable state → `Locked[T].lock!`** (`std.sync.mutex`):
   ```ruby
   counter = Locked[Int64].new(0)
   val = counter.lock! do |mut c|
     c += 1
     c
   end
   ```
   - Requires **no `Clone` bound** and guarantees RAII unlock on block exit/early return.
   - **Static deadlock prevention**:
     - **`M0040`**: Nested `Locked[T].lock!` blocks are rejected statically (prevents AB-BA lock-order deadlocks). Keep critical sections short, sequential, and flat.
     - **`M0041`**: Calling `.await` while holding a `Locked[T].lock!` guard is rejected statically (prevents stalling the cooperative executor). Extract data, exit `lock!`, then `.await`.

---

## 6. Testing Best Practices (`dm test`)

Place tests in `*_test.dm` or `*_spec.dm` under `tests/` or `spec/`. Everything inside `#[cfg(test)]` / `dm test` has **zero production overhead** (0 bytes, 0 branches in `dm build`, `#[repr(C)]` layouts and `dm verify` VIR untouched).

- **RSpec BDD DSL** (`import std.test`): `describe`, `context`, `it`, `xit`, `pending`, `before_each`/`after_each`/`before_all`/`after_all`, fluent `expect(x).to_eq(...)` / `to_be_ok_eq(...)` / `to_be_some_eq(...)` / `to_contain(...)` / `to_approx(...)`, and snapshot tests `expect_snapshot!("name", actual)` (`dm test --update-snapshots`).
- **Typed Factories**:
  ```ruby
  factory User do
    sequence(:id) { |n| n }
    sequence(:email) { |n, ctx| "user#{n}@#{ctx.domain}" }
    name "Alice"
    transient do domain "example.com" end
    trait :admin do name "Admin" end
  end
  u = Factory.build(User, :admin, domain: "demantoid.dev")
  ```
- **Compile-time Checked Mocks, Stubs & Trait Doubles**:
  - `allow(Clock.monotonic_ns).to_return_sequence([1000, 2000])`
  - `allow(obj.method).to_return(val)` (MVS-safe per-instance stubbing; never alters `#[repr(C)]` or `view struct`)
  - `mock(BlockStore) do |m| m.expect(:read_sector).with(0_u64).once.and_return(Ok(0xAA55)); m.expect(:flush!).never end`
  - Run `dm test --ffi-debug` whenever code touches C FFI or raw allocations to activate DME poisoning and double-free traps.

---

## 7. Anti-Pattern Migration Guide (Coming from Ruby / Rust / TS / C)

| Habit from Other Language | Wrong in Demantoid | Idiomatic Demantoid |
| :--- | :--- | :--- |
| Rust `?` postfix | `val = parse(s)?` | `val = try parse(s)` (`?` is for predicates like `empty?`) |
| Rust `.unwrap()` | `opt.unwrap` (`T0020` error!) | `try opt`, `opt ?? default`, `if Some(v) = opt`, `match` |
| Rust `<'a>` refs in struct | `struct Foo { s: StrView }` (`M0005`) | Store `String` in `struct`, or declare `view struct Foo` |
| C/Rust bitwise NOT `~x` | `~mask` (parse error) | `mask ^ 0xFFFFFFFF_u32` (XOR mask of matching width) |
| Rust half-open `0..n` | `for i in 0..arr.len` (OOB!) | `for i in 0...arr.len` (`..` is inclusive, `...` is half-open) |
| Rust `Rc<RefCell<Node>>` | Cycles / runtime borrow panics | `indirect enum`/`Box[T]` for trees, `Pool[T]`+`Handle[T]?` for graphs, `Shared[T]` for read-only DAGs |
| Python/JS ref-copying lists | `b = big_array` in loop (O(N) clone!) | Borrow `big_array` as param, `mut big_array`, or `take big_array` |
| Ruby global monkey-patching | Modifying core classes globally | Lexical `module MyExt; extend StrView ... end; end` + `using MyExt` |
| Passing `StrView` to C | `c_fn(view.as_cstr)` (forbidden) | `owned = view.to_string; c_fn(owned.as_cstr)` |
| Nested mutex locks | `a.lock! { b.lock! { ... } }` (`M0040`) | Lock sequentially, or group coupled state in one `Locked[State]` |
