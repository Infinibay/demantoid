# Demantoid Language Extension for Antigravity IDE & VS Code

Official language extension for **Demantoid (`.dm`)** — Ruby + TypeScript ergonomics, Mutable Value Semantics (zero-GC, no `<'a>`), LLVM native compilation, and native pure-Rust formal verification.

## Features

- **Rich Syntax Highlighting (`syntaxes/demantoid.tmLanguage.json`)**:
  - Attributes (`#[repr(C)]`, `#[packed]`) and `#` line comments
  - Strings with nested `#{ ... }` interpolation (including nested `{ ... }` blocks) and escapes (`\n`, `\xNN`, etc.) plus char literals
  - Decimal (`10_000`), hex (`0x0800`), binary (`0b1010`), floats, and numeric type suffixes (`_u8`, `_u64`, `_i64`, `_f32`)
  - Distinct semantic scopes for formal verification & FFI clauses (`verified`, `total`, `pure`, `spec`, `requires`, `ensures`, `invariant`, `decreases`, `proof`, `old`, `forall`, `in`, `trusted`, `extern_spec`, `no_alloc`, `as`, `link`)
  - Core Ruby-like & MVS keywords (`module`, `import`, `using`, `def`, `pub`, `struct`, `view`, `enum`, `trait`, `impl`, `for`, `via`, `delegate`, `to`, `extend`, `const`, `type`, `where`, `mut`, `take`, `uses`, `any`, `defer`, `region`, `task_scope`, `try`, `or`, `match`, `when`, `do`, `end`)
  - `@field` instance variables, `:symbol` literals, `Option`/`Result`/`Some`/`None`/`Ok`/`Err`, predicate `foo?` and mutating `bar!` methods, and Demantoid operators (`==>`, `->`, `??`, `?.`, `&.`, `..`, `...`, `<<`)
- **Smart Editing (`language-configuration.json`)**:
  - Auto-closing pairs (`()`, `[]`, `{}`, `#{ }`, `""`, `''`), `#` comments, `?`/`!`/`@`-aware word selection, and smart indentation & folding for `def` / `struct` / `view struct` / `trait` / `impl` / `module` / `extern_spec` / `extend` / `if` / `while` / `match` / `do` ... `end`.
- **Ergonomic Snippets (`snippets/demantoid.json`)**:
  - `def`, `vdef`, `struct`, `vstruct`, `trait`, `impl`, `implvia`, `extern`, `region`, `tscope`, `match`, `main`
- **Integrated Commands**:
  - `Demantoid: Run Current File` (`dm run`) in an integrated terminal
  - `Demantoid: Verify Contracts` (`dm verify`) in the `Demantoid` output channel
  - `Demantoid: Audit TCB` (`dm audit`) in the `Demantoid` output channel
  - `Demantoid: Restart Language Server`
- **Zero-Dependency LSP Client (`dm lsp`)**:
  - Built-in stdio JSON-RPC 2.0 client (no `node_modules` required!) wiring live diagnostics, hover, completion, and go-to-definition.
  - Auto-discovers `dm` from `demantoid.compilerPath`, `<workspace>/target/release/dm`, `<workspace>/target/debug/dm`, or `PATH`.

---

## Installation

### Option 1: Install from VSIX in Antigravity IDE / VS Code (Recommended)

1. Open the **Extensions** view (`Ctrl+Shift+X` / `Cmd+Shift+X`).
2. Click the **`...`** menu in the top-right corner of the Extensions panel.
3. Choose **Install from VSIX...**.
4. Select `editors/demantoid-vscode/demantoid-lang-0.1.0.vsix`.

### Option 2: Install via CLI

```bash
# Antigravity IDE
antigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix

# VS Code
code --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix
```

### Option 3: Symlink for Local Extension Development

```bash
# Antigravity IDE
mkdir -p ~/.antigravity/extensions
ln -s "$(pwd)/editors/demantoid-vscode" ~/.antigravity/extensions/demantoid.demantoid-lang-0.1.0

# VS Code
mkdir -p ~/.vscode/extensions
ln -s "$(pwd)/editors/demantoid-vscode" ~/.vscode/extensions/demantoid.demantoid-lang-0.1.0
```

Reload the window (`Developer: Reload Window`) after symlinking.

---

## Configuration

| Setting | Default | Description |
| :--- | :--- | :--- |
| `demantoid.compilerPath` | `""` | Explicit path to the `dm` binary. Supports `~` and `${workspaceFolder}`. Empty = auto-discover. |
| `demantoid.enableLsp` | `true` | Enable the built-in `dm lsp` Language Server client. |

---

## Rebuilding the `.vsix` Package

No npm or `vsce` required — only `python3` (and optional `node` for JS syntax checking):

```bash
cd editors/demantoid-vscode
chmod +x package_vsix.sh
./package_vsix.sh
```

This validates all JSON files and `extension.js`, then produces `demantoid-lang-0.1.0.vsix`.
