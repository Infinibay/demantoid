# Demantoid Workspace Rules

Apply these rules whenever editing or creating `.dm` files or working in a Demantoid project:

1. **Always check before finishing**: Run `dm check <file.dm>` on every modified `.dm` file. If the file contains `verified total def`, `requires`, `ensures`, or `invariant` clauses, also run `dm verify <file.dm>` and confirm Lean 4 proves all theorems with `0 sorry`.
2. **Preserve `no_alloc` boundaries**: In any module declaring `no_alloc`, never introduce heap allocations (`StringBuf`, `Array`, `Pool`, `String` concatenation/interpolation, or heap-allocating `std/` calls). Prefer `FixedArray`, `Str`, `Bytes`, `view struct`, and `no_alloc` stdlib modules (`std.bits`, `std.endian`, `std.checksum`, `std.ringbuf`, `std.prelude`), and cross-check with `dm build --target arm64` when targeting embedded/low-level code.
3. **Audit every C FFI & unsafe boundary**: Keep raw C calls inside `extern_spec("lib", ...)` and minimal `trusted(reason: "...") do ... end` blocks with concrete safety justifications. Pair every acquired C handle with `defer` or `impl Drop` (`def drop!`), wrap `RawPtr`/`CStr` in safe Demantoid structs, and run `dm audit <file.dm>` to review the TCB surface.
4. **Prefer `std/` over hand-rolling**: Check the 38 `std/` modules (`std.map`, `std.set`, `std.string`, `std.array`, `std.algo`, `std.json`, `std.csv`, `std.toml`, `std.yaml`, `std.conf`, `std.http`, `std.url`, `std.html`, `std.md`, `std.crypto`, `std.encoding`, `std.time`, `std.path`, `std.cli`, `std.log`, `std.semver`, `std.glob`, `std.math`, `std.stats`, `std.linalg`, `std.bits`, `std.endian`, `std.checksum`, `std.ringbuf`, `std.bytes`, `std.region`, `std.pool`, `std.ffi`, `std.io`, `std.rand`, `std.range`, `std.ansi`, `std.prelude`) before implementing utilities from scratch.
5. **Respect Demantoid compiler & Lean 4 invariants**:
   - Inside `verified total def`: never use `elsif` (use nested `if ... else if ... end end`), bitwise ops (`&`, `|`, `^`, `<<`, `>>`), `while`, `Float64`, or `Str`/`String`/`Array`.
   - Unary bitwise NOT `~` does not exist; use XOR masks (`x ^ 0xFFFFFFFF_u32`, `x ^ 255_u8`).
   - Prefix new top-level module functions (`mymod_*`) to avoid symbol collisions across imported modules.
6. **Guard formal specifications against drift**: When a project maintains a `specs.lock` file, verify with `dm verify --check-lock specs.lock` and never weaken `requires`/`ensures` contracts without explicit user approval.
