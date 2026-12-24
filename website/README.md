# Demantoid Official Interactive Documentation & Tutorial

A **zero-dependency** static web application (pure HTML5 + CSS3 + vanilla JavaScript — no `node_modules` and no build step) offering the full step-by-step tutorial (including vendor-neutral GPU compute, FP8/FP4, and `std.ml`), language reference, interactive 65-module `std/` explorer, and live **Formal Verifier → LLVM 23** optimization pipeline visualizer, with built-in **English (default) and Spanish (`EN` / `ES`)** translation.

## Quick Start

### Option 1 — Included Launcher (Recommended)

```bash
./website/serve.sh          # Serves at http://localhost:8080
./website/serve.sh 3000     # Custom port
```

The script automatically uses `python3 -m http.server`, falling back to `python`, `npx serve`, or `ruby`.

### Option 2 — Manual Python Server

```bash
python3 -m http.server -d website 8080
```

### Option 3 — Direct Local File (`file://`)

Open `website/index.html` directly in your browser. All scripts load cleanly without ES modules or CORS fetches.

## Key Features

- **Bilingual English & Spanish (`EN` / `ES`)**: English is the default language, with an instant `EN | ES` toggle in the header (persisted in `localStorage`, and shareable via `?lang=en` or `?lang=es`). Switching languages preserves your exact chapter, section anchor, standard library filters, and saved tutorial progress.
- **Demantoid Gem Design System**: Obsidian dark theme by default with emerald/prismatic accents and an instant porcelain light mode toggle (saved in `localStorage`).
- **8-Block / 34-Chapter Progressive Curriculum**: Structured from Block 0 (Getting Started, 15-Minute Tour & "Coming from Rust/Go/Ruby/TS/C++") through Fundamentals, Data/Errors/Strings, 5-Layer MVS Memory Safety, Concurrency/Systems/SIMD/FFI, Formal Verification/LLVM 23/GPU, Domain Stdlib Guides, and RSpec BDD Testing/Tooling/Cookbook.
- **Interactive Code Tabs & Local Progress**: Switch between Rust/Go/Ruby/TS/C++ comparisons, OS install steps, or verified vs LLVM IR views; mark chapters complete and solve end-of-chapter quizzes with instant feedback.
- **Automated Doc Validation & Doctests**: Run `node website/scripts/validate_docs.mjs --check-dm` to verify JS syntax, 100% EN/ES parity, zero broken `#guide/` links, and run `dm check` / `dm verify` on standalone `.dm` examples.
- **Native Demantoid Syntax Highlighter (`highlighter.js`)**: Single-pass tokenizer for formal verification and GPU keywords (`verified`, `total`, `requires`, `ensures`, `invariant`, `forall`, `proof`, `old`, `no_alloc`, `trusted`, `extern_spec`, `gpu`, `kernel`, `fast_math`, `dispatch`), `@fields`, `:symbols`, ranges `..`/`..=`/`...`, `==>`, `|>`, `#{interpolation}`, and raw strings `r#"..."#`, plus `bash`, `llvm`, `c`, `toml`, and `json`.
- **Instant Search (`Ctrl+K` / `Cmd+K` or `/`)**: Accent-tolerant search across all chapters, sections, `dm` CLI commands, and all 65 `std/` modules in the active language with full keyboard navigation (`↑`, `↓`, `Enter`, `Esc`).
- **Standard Library Explorer (`#stdlib`)**: Live filtering across all 12 domains (`Root`, `std.core.*`, `std.col.*`, `std.text.*`, `std.io.*`, `std.os.*`, `std.sync.*`, `std.crypto.*`, `std.net.*`, `std.data.*`, `std.math.*`, `std.gpu / std.ml`), `no_alloc` / `verified` toggle chips, and expandable API cards with copyable imports and examples.
- **Interactive Verifier → LLVM 23 Pipeline**: Visually demonstrates how `requires`, `ensures`, `total`, `MVS`, and `no_alloc` lower to `@llvm.assume`, `range(...)`, `willreturn`, `noalias`, and `nofree`.

## File Structure

```text
website/
├── index.html          # Semantic shell, Demantoid SVG mark, EN/ES switcher & search modal
├── styles.css          # Dark/light design system, typography & responsive layout
├── highlighter.js      # Syntax highlighter for .dm, LLVM IR, Bash, C, TOML & JSON
├── app.js              # Bilingual i18n engine, hash router (#home, #guide, #stdlib, #cli), quizzes & progress
├── scripts/
│   └── validate_docs.mjs # JS syntax, EN/ES parity, link integrity & dm check/verify doctest runner
├── serve.sh            # Zero-dependency local HTTP server launcher
├── README.md           # This guide
└── data/
    ├── stdlib-api.js   # Source-extracted API signatures & contracts for all 65 std/ modules
    ├── en/             # English tutorial (block0.js..block7.js), guide metadata & 65-module stdlib catalog
    └── es/             # Spanish tutorial (block0.js..block7.js), guide metadata & 65-module stdlib catalog
```

## Deep-Link Hash Routes

- `#home` — Overview, key metrics, interactive pipeline, and chapter roadmap.
- `#guide/<slug>` — Specific tutorial chapter (and `#guide/<slug>/<section>`).
- `#stdlib` & `#stdlib/<module>` — Standard library explorer (auto-expands the linked module).
- `#cli` — Quick reference for all 11 `dm` subcommands and the proof-guided optimizer.
