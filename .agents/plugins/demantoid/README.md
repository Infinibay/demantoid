# Demantoid Agent Skill & Plugin (`demantoid-dev`)

Portable AI coding-agent bundle for **Demantoid** (`.dm`), designed to work seamlessly across **Google Antigravity**, **OpenAI Codex**, **Claude Code**, **Cursor**, and any tool implementing the open **Agent Skills** specification.

## Included Customizations

- **Portable Skill (`skills/demantoid-dev/SKILL.md`)** + **6 Progressive-Disclosure Reference Guides (`skills/demantoid-dev/references/`)**:
  - `best-practices-and-mvs.md` — Idiomatic Demantoid, 5-layer MVS ownership decision tree (`struct`, `view struct`, `indirect`/`Box[T]`, `Shared[T]`, `Pool[T]`/`Handle[T]?`/`PoolCursor[T]`, `region`, `linear view struct`), panic-free error handling (`T0020` `.unwrap` ban), composition/delegation, structured concurrency (`task_scope` vs `io_scope`, `Locked[T].lock!` deadlock prevention `M0040`/`M0041`), RSpec/factories/mocks testing, and migration pitfalls.
  - `verification-guide.md` — Mastering `dm verify`, writing high-signal `requires`/`ensures`/`invariant`/`decreases`, catching vacuous/tautological/weak specs via `--audit-specs`, proof recipes (MVS `old(...)`, McCarthy ROW arrays, `while`/`forall`, `spec def`/`proof`, `indirect`/`Box`, verified GPU kernels `V0010`/`V0014`/`V0015`), debugging `V0001`–`V0015`, `--retain-guards`, and `specs.lock`.
  - `performance-and-codegen.md` — LLVM 23 optimization, AOT bounds-check elimination (BCE) loop rules, avoiding hidden `Array` O(N) clones, `String` 23B SSO+COW, DME `--alloc-profile`, native SIMD `Vec[T, N]`, `dispatch cpu`/`#[multiversion]`, `--opt-report`, PGO/LTO, 4 KB dead-stripping, and vendor-neutral GPU compute.
  - `ffi-freestanding-and-audit.md` — Auditable C FFI (`extern_spec`, ownership qualifiers, `std.os.ffi` DME↔`libc` RAII wrappers, `DM_ALLOC_DEBUG=1`), supply-chain capability auditing (`dm audit --strict-ffi --check-caps`, `demantoid.toml` `[capabilities]`), and bare-metal `no_alloc` / `freestanding` OS kernels.
  - `stdlib.md` — Complete 68-module hierarchical `std/` index (including `std.core.sync`, native TLS 1.3 `std.crypto.tls`/`x509`, `std.io.compress`, `std.gpu`, `std.ml`).
  - `cli-diagnostics-and-workflow.md` — All 16 `dm` subcommands, `demantoid.toml`/`demantoid.lock`, full diagnostic code matrix (`L`/`P`/`D`/`T`/`M`/`W`/`N`/`F`/`V`/`G`/`C`), debug env vars, and CI pipelines.
- **Workspace Rules (`rules/AGENTS.md`)**: Always-on engineering guardrails for Demantoid repositories (`dm check` / `dm verify --audit-specs`, `no_alloc` boundaries, `dm audit --strict-ffi --check-caps`, preferring `std/` modules, and compiler/runtime soundness checks).

---

## Installation Across AI Coding Agents

### 1. Universal Installer (`npx skills` — Antigravity, Codex, Claude Code, Cursor, etc.)
```bash
npx skills add Infinibay/demantoid --skill demantoid-dev
```

### 2. Google Antigravity
- **Automatic in this repository**: Antigravity discovers `.agents/plugins/demantoid/` directly.
- **Global install (available in every workspace)**:
  ```bash
  mkdir -p ~/.gemini/config/skills
  cp -R .agents/plugins/demantoid/skills/demantoid-dev ~/.gemini/config/skills/demantoid-dev
  ```

### 3. OpenAI Codex
Copy the skill folder into your user or project `.agents/skills/` directory:
```bash
# User-wide
mkdir -p ~/.agents/skills
cp -R .agents/plugins/demantoid/skills/demantoid-dev ~/.agents/skills/demantoid-dev

# Or per-project
mkdir -p .agents/skills
cp -R path/to/demantoid/.agents/plugins/demantoid/skills/demantoid-dev .agents/skills/demantoid-dev
```

### 4. Claude Code
Copy the skill folder into `~/.claude/skills/` (user-wide) or `.claude/skills/` (per-project):
```bash
# User-wide
mkdir -p ~/.claude/skills
cp -R .agents/plugins/demantoid/skills/demantoid-dev ~/.claude/skills/demantoid-dev

# Or per-project
mkdir -p .claude/skills
cp -R path/to/demantoid/.agents/plugins/demantoid/skills/demantoid-dev .claude/skills/demantoid-dev
```

### 5. Optional: Project-Wide Rules (`AGENTS.md` / `CLAUDE.md`)
To also enable the always-on guardrails in any external Demantoid project, copy `rules/AGENTS.md` into your project root as `AGENTS.md` (Codex / Antigravity / Cursor) or append it to `CLAUDE.md` (Claude Code).
