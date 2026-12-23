# Demantoid Antigravity Plugin

Antigravity agent bundle for developing in **Demantoid** (`.dm`).

## Included Customizations

- **Skill (`skills/demantoid-dev/SKILL.md`)**: Complete Demantoid language guide covering Ruby + TypeScript syntax sugar, MVS memory safety without lifetimes, x86_64/ARM64 complex types & instructions (`Int128`/`UInt128`, `Float16`/`BFloat16`, native `Vec[T, N]` SIMD, `saturating do`, `dispatch cpu`, `#[multiversion]`, `#[repr(C, align(N))]`, `AtomicU128`, `#[cfg]`), all 63 hierarchical `std/` modules (`Enumerable[T]`, lazy iterators, `extend` units, `std.core.cpu`), native pure-Rust `verified total def` proofs, C FFI library wrapping, and the `dm` CLI, with progressive-disclosure reference files in `skills/demantoid-dev/references/`.
- **Workspace Rules (`rules/AGENTS.md`)**: Always-on engineering guardrails for Demantoid projects (`dm check` / `dm verify`, `no_alloc` hygiene, `dm audit` on `trusted`/`extern_spec`, and preferring `std/` modules).
