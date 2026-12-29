# Auditable C FFI, DME↔`libc` Safety, Supply-Chain Auditing & Freestanding/OS

Demantoid treats every foreign memory boundary, unsafe block, and external capability as an **explicit, machine-auditable Trusted Computing Base (TCB)**.

---

## 1. The DME ↔ `libc` Allocator Boundary

Demantoid heap objects (`String`, `Array`, `Pool`, `Region`, `Box`, `Shared`) live in the **Demantoid Memory Engine (DME)** — a pure-Rust slab allocator completely disjoint from `libc` `malloc`/`free` and third-party C heaps (`sqlite3_free`, `OPENSSL_free`, Windows DLL CRTs):
- **Never** free a DME pointer with `libc::free` or vice versa. At runtime, `ffi.free(dme_ptr)` triggers a deterministic `[DME FFI TRAP]` via O(1) `dme_owns_ptr`.
- Run tests with **`DM_ALLOC_DEBUG=1`** or **`dm test --ffi-debug`** to enable double-free bitmap checks, memory poisoning, and quarantine (`[DME DEBUG TRAP]`).
- **`ffi.CStr` safety**: Only owned **`String.as_cstr -> ffi.CStr`** exists (O(1), zero-alloc, guaranteed `\0`). Convert `StrView` via `owned = label.to_string; owned.as_cstr` so the backing `String` outlives the C call.

---

## 2. Idiomatic Auditable C FFI Wrapper Template

Follow this 4-step pattern so `dm audit --strict-ffi` passes cleanly:

```ruby
module MyLibWrapper
import std.os.ffi

# 1. Match exact C ABI layout (use #[repr(C, align(N))] or #[repr(C, packed)] if needed)
#[repr(C)]
struct Vec2C
  x: Float64
  y: Float64
end

# 2. Declare C symbols with explicit allocator, sandbox, and ownership semantics
extern_spec("mylib", link: "mylib", allocator: :libc, sandbox: :none)
  safe def c_hypot(x: Float64, y: Float64) -> Float64              as "hypot"
  def create(borrows label: ffi.CStr, init: Int64) -> returns_owned RawPtr as "mylib_counter_create"
  def inc!(borrows_mut handle: RawPtr) -> Int64                    as "mylib_counter_inc"
  def destroy!(consumes handle: RawPtr)                            as "mylib_counter_free"
  def vec_scale!(borrows_mut v: Vec2C, factor: Float64)            as "mylib_vec2_scale"
end

# 3. Safe RAII wrapper encapsulating RawPtr + deterministic single Drop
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
    owned = label.to_string
    ptr = trusted(reason: "mylib_counter_create copies NUL-terminated label and returns owned libc handle") do
      mylib.create(owned.as_cstr, init)
    end
    Counter.new(raw: ptr)
  end

  pub def open? -> Bool = !ffi.null?(@raw)

  pub def inc! -> Int64
    return 0 if ffi.null?(@raw)
    trusted(reason: "@raw checked non-null before calling mylib_counter_inc") do
      mylib.inc!(@raw)
    end
  end

  pub def close!
    if !ffi.null?(@raw)
      trusted(reason: "Frees opaque C handle at most once and zeroes @raw") do
        mylib.destroy!(@raw)
      end
      @raw = ffi.null
    end
  end
end
```

### FFI Annotations & `std.os.ffi` RAII Types
- **`extern_spec` options**: `link: "name"`, `allocator: :libc | :dme | :custom(free: "sym") | :none`, `sandbox: :none | :wasm | :process`.
- **Ownership qualifiers**: `borrows`, `borrows_mut`, `consumes`, `out_owned`, `returns_owned`, `borrows_from(param)`, `borrows_static`.
- **`safe def`**: Pure/scalar C functions callable without a `trusted` block.
- **`#[extern_c(no_unwind)]`**: Required on Demantoid callback functions passed into C.
- **`pub trusted def`**: Marks a public API whose safety depends on caller-enforced preconditions (surfaced in `dm audit`).
- **`std.os.ffi` RAII wrappers** (keep allocator domains disjoint):
  - `CAllocBuf` (`:libc` heap buffer) vs `DmeRawBuf` (`:dme` buffer)
  - `CString` (owned NUL-terminated C string)
  - `ForeignHandle` (with `transfer_if!`), `OutSlot` (C out-parameter slot)
  - `DmeScopedCTracker` (verifies zero leaks on DME C allocator hooks)
  - `TaintedBytes`, `SandboxResult`, `run_process_sandbox` (process-isolated execution of untrusted C parsers/codecs)

```bash
dm run --c-src csrc/mylib.c src/main.dm
dm build -L /usr/local/lib -l mylib src/main.dm -o bin/app
dm test --ffi-debug
```

---

## 3. TCB & Supply-Chain Capability Auditing (`dm audit`)

Demantoid statically analyzes every module (root + imported dependencies) across **7 security capabilities**:
`Fs`, `Net`, `Process`, `Env`, `Ffi`, `Unsafe`, `Gpu`. Modules using none are marked **`pure: true`**.

### CLI Commands
```bash
# Human-readable TCB & capability report
dm audit src/main.dm

# Enforce strict FFI ownership/allocator annotations + capability allowlist in CI
dm audit src/main.dm --strict-ffi --check-caps --allow-caps Fs,Net

# Machine-readable JSON report (entries, strict_ffi_violations, module_capabilities, specs_hash)
dm audit src/main.dm --strict-ffi --check-caps --json
```

### Enforcing Pure Dependencies in `demantoid.toml`
Lock down third-party dependencies so a pure parsing library can never silently gain `Net`, `Process`, or `Fs` access on an upgrade:
```toml
[capabilities]
enforce_pure_deps = true
http_kit = ["Net"]
db_driver = ["Fs", "Ffi"]
```
When `enforce_pure_deps = true` is set, `dm audit` fails automatically if any non-stdlib imported dependency uses capabilities outside its explicit allowlist.

---

## 4. Bare-Metal `no_alloc` & `freestanding` OS/Kernel Development

### Level 1: `no_alloc` Modules (Embedded, Drivers, Real-Time, Firmware)
Declare `no_alloc` right under `module Name`:
- Statically forbids all heap allocations (`N0001`): `Array`, `Pool`, `Box`, `Shared`, `String` constructors/mutators/`clone`/concat/interpolation are rejected.
- **100% allowed in `no_alloc`**: `FixedArray[T, N]`, `StrView`, `Bytes`, `view struct`, `linear view struct`, SIMD `Vec[T, N]`, all 8 `std.core.*` modules (`bits`, `cpu`, `endian`, `checksum`, `mem`, `mmio`, `simd`, `sync`), `std.prelude`, and `std.math.decimal`.
- Cross-check early with `dm build --target arm64 -O3 driver.dm -o driver.o`.

### Level 2: `freestanding` Mode (OS Kernels, Bootloaders, Hypervisors)
Declare `freestanding` under `module Name` (see `examples/os_minikernel/kernel.dm` for a complete QEMU-bootable x86_64 kernel):
- **Assembly**: `global_asm("...", reason: "...")` at module level and inline `asm(...)` inside `trusted(reason: "...") do ... end`.
- **Kernel hooks**: `#[entry]` (`_start`), `#[panic_handler]`, `#[alloc]` / `#[free]`, `#[section(".bss")]`, `#[align(N)]`, `static mut`.
- **Hardware layouts**:
  ```ruby
  #[repr(C, packed)]
  pub struct Gdtr
    limit: UInt16
    base:  UInt64
  end

  #[repr(u64)]
  pub bitfield struct PageEntry
    present:  1
    writable: 1
    user:     1
    _res:     9
    frame:    40
    _avail:   11
    no_exec:  1
  end
  ```
- **Bare-metal sync (`std.core.sync`)**: Zero-OS-dependency `SpinLock`, RAII `SpinGuard`, and `OnceFlag` built on LLVM acquire/release atomics + `Cpu.spin_hint`, paired with verified backoff (`next_spin_budget`).
- **Cross-compilation targets**: `--target x86_64|x86|arm64|arm32|riscv64|wasm32` and `--os linux|macos|windows|freebsd|wasi`, with 3-tier runtime linking (`no_std` `demantoid-rt-core`) producing binaries as small as ~4 KB.
