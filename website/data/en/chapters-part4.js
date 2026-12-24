// Demantoid Interactive Documentation — Part IV (Chapters 8, 9, 10, 11)
// Safe C FFI & TCB Audit, Real Projects Walkthrough, Testing/Tooling/LSP/CI, and Vendor-Neutral GPU Compute & LLM Primitives
// Auto-loaded before `data/guide.js` via <script src="data/en/chapters-part4.js"></script>

window.DEMANTOID_CHAPTERS_P4_EN = [
  // ===========================================================================
  // CHAPTER 8: FIRST-CLASS SAFE C FFI AND TCB AUDIT (`dm audit`)
  // ===========================================================================
  {
    slug: "c-ffi-auditoria",
    part: "ecosistema",
    number: 8,
    title: "First-Class Safe C FFI and TCB Audit (`dm audit`)",
    shortTitle: "C FFI & TCB Audit",
    level: "Advanced",
    readMinutes: 15,
    cardSummary:
      "Call C11 libraries at zero overhead with exact C ABI layouts, zero-allocation C strings, deterministic RAII handle wrappers, and machine-auditable TCB reports.",
    summary:
      "Native interoperability with C11 libraries at zero overhead: auditable TCB boundary, `#[repr(C)]` ABI, zero-allocation `String.as_cstr`, `extern_spec` with `as` aliases and `ensures` contracts, RAII wrappers (`impl Drop`/`defer`), real `dm check` diagnostics, and `dm audit --json` CI gates.",
    badges: ["C FFI", "#[repr(C)]", "trusted", "dm audit"],
    sections: [
      {
        id: "frontera-tcb",
        title: "The TCB Boundary Model (`extern_spec` + `trusted`)",
        blocks: [
          {
            type: "concept",
            why: "C libraries live outside Demantoid's type, MVS, and formal verification guarantees—one unchecked call can hide buffer overflows, leaks, or use-after-free bugs.",
            when: "Use `extern_spec` for every C symbol you bind and wrap only the narrowest call site crossing into C or MMIO inside `trusted(reason: \"...\")`.",
            how: "`dm audit` walks the entire import graph, lists every `extern_spec` and `trusted` block with its `reason:`, and hashes the trust surface into `specs.lock`."
          },
          {
            type: "p",
            text: "Demantoid isolates every surface that the formal verifier cannot prove on its own behind **two and only two auditable mechanisms**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`extern_spec(\"lib\", link: \"...\")`:** declares the exact C signature, real linker symbol (`as \"c_sym\"`), optional library to auto-link, and optional `ensures` postconditions.",
              "**`trusted(reason: \"...\") do ... end` (or `trusted(reason: \"...\")` function):** marks the exact call into external code and requires a human-readable justification explaining *why* C's preconditions hold."
            ]
          },
          {
            type: "p",
            text: "Start with the smallest possible FFI call: binding `hypot` from the standard math library `libm`. Notice how `link: \"m\"` automatically passes `-lm` to the linker without manual CLI flags:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Minimal first C call: `libm.hypot` with module-scoped auto-link",
            code: "module FirstCInterop\n\n# 1. Declare the C function; `link: \"m\"` auto-links `-lm` for this module only\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\n# 2. Isolate the single C call inside a minimal, justified `trusted` block\npub def hypotenuse(a: Float64, b: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure IEEE-754 math with no pointers or side effects\") do\n    libm.c_hypot(a, b)\n  end\nend\n\ndef main\n  puts \"hypot(3, 4) = #{hypotenuse(3.0, 4.0)}\"  # => 5.0\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`trusted` never disables types or MVS",
            text: "Even inside `trusted(reason: \"...\")`, `dm check` still enforces strict type checking (`String` vs `ffi.CStr`) and [MVS](#guide/memoria-mvs-no-alloc) mutable exclusivity (forbidding passing `mut v` twice to C). `trusted` solely marks the human-reviewed boundary where external code enters the TCB."
          }
        ]
      },
      {
        id: "abi-c-y-repr-c",
        title: "C11 ABI, `#[repr(C)]`, and Zero-Alloc `String.as_cstr`",
        blocks: [
          {
            type: "concept",
            why: "The compiler may reorder fields in normal structs, and borrowed `StrView` slices are not guaranteed to end with `\\0`—passing either blindly to C causes silent corruption.",
            when: "Annotate every struct shared with C using `#[repr(C)]`, and call `.as_cstr` on an owned `String` (or convert `StrView` via `.to_string.as_cstr`) whenever C expects `const char *`.",
            how: "`#[repr(C)]` fixes C11 field order and alignment (`Mem.size_of[T]()`), while every owned `String` keeps a native trailing `\\0` byte so `.as_cstr -> ffi.CStr` runs in O(1) with 0 allocations."
          },
          {
            type: "p",
            text: "Demantoid guarantees exact binary correspondence with standard C11 types (`<stdint.h>` and `<stddef.h>`) with zero serialization overhead:"
          },
          {
            type: "table",
            caption: "ABI type mapping between Demantoid and C11",
            headers: ["Demantoid type", "Equivalent C11 type", "Size / ABI", "FFI usage notes"],
            rows: [
              ["`Int8` / `UInt8`", "`int8_t` / `uint8_t`", "1 byte", "Raw bytes, flags, and buffers."],
              ["`Int16` / `UInt16`", "`int16_t` / `uint16_t`", "2 bytes", "Ports, network headers, and audio."],
              ["`Int32` / `UInt32`", "`int32_t` / `uint32_t`", "4 bytes", "POSIX descriptors (`fd`), return codes (`int`)."],
              ["`Int64` / `UInt64`", "`int64_t` / `uint64_t`", "8 bytes", "Exact 64-bit integers and counters."],
              ["`Int128` / `UInt128`", "`__int128` / `unsigned __int128`", "16 bytes (align 16)", "Native 128-bit integers and `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize`", "`size_t` / `uintptr_t`", "8 B (64-bit) · 4 B (32-bit)", "Buffer lengths and physical addresses."],
              ["`Float16` / `BFloat16`", "`_Float16` / `__bf16`", "2 bytes (`half` / `bfloat`)", "Half precision for ML/graphics."],
              ["`Float32` / `Float64`", "`float` / `double`", "4 bytes / 8 bytes IEEE 754", "Direct interop with `libm` and BLAS."],
              ["`Bool`", "`_Bool` / `bool`", "1 byte", "Boolean values `0` / `1`."],
              ["`RawPtr`", "`void *`", "Native pointer (`Copy`)", "Opaque C handles; always check `ffi.null?`."],
              ["`ffi.CStr`", "`const char *`", "NUL-terminated pointer (`Copy`, `std.os.ffi`)", "C strings; obtained O(1) zero-alloc via `String.as_cstr -> ffi.CStr`."],
              ["`#[repr(C)]` / `#[repr(C, align(N))]` / `#[align(N)]`", "`struct T` / `_Alignas(N) struct T`", "Exact layout and alignment", "MVS guarantees non-aliasing (`noalias`); inspectable via `Mem.size_of[T]()` and `Mem.align_of[T]()`."]
            ]
          },
          {
            type: "h3",
            text: "1. Passing and Mutating `#[repr(C)]` Structs"
          },
          {
            type: "p",
            text: "Annotate structs with `#[repr(C)]` to share them directly by value or by mutable pointer (`mut v: Vec2C`) with zero copies:"
          },
          {
            type: "compare",
            leftTitle: "programs/c_lib_demo/counter_c.c (C11)",
            leftLang: "c",
            leftCode: "#include <stdint.h>\n\ntypedef struct DmDemoVec2 {\n  double x;\n  double y;\n} DmDemoVec2;\n\ndouble vec2_dot(const DmDemoVec2 *a, const DmDemoVec2 *b) {\n  return a->x * b->x + a->y * b->y;\n}\n\nvoid vec2_scale(DmDemoVec2 *v, double factor) {\n  v->x *= factor;\n  v->y *= factor;\n}\n\nDmDemoVec2 vec2_add(const DmDemoVec2 *a, const DmDemoVec2 *b) {\n  DmDemoVec2 out = { a->x + b->x, a->y + b->y };\n  return out;\n}",
            rightTitle: "Equivalent Demantoid declaration (.dm)",
            rightLang: "dm",
            rightCode: "#[repr(C)]\nstruct Vec2C\n  x: Float64\n  y: Float64\nend\n\nextern_spec(\"counter_c\")\n  def dot(a: Vec2C, b: Vec2C) -> Float64 as \"vec2_dot\"\n  def scale!(mut v: Vec2C, factor: Float64) as \"vec2_scale\"\n  def add_vec(a: Vec2C, b: Vec2C) -> Vec2C as \"vec2_add\"\nend\n\n# `scale!` mutates `Vec2C` in place via a C pointer with zero copies;\n# `add_vec` returns the 16-byte `Vec2C` directly by ABI value."
          },
          {
            type: "h3",
            text: "2. Zero-Alloc `String.as_cstr` vs `StrView.to_string.as_cstr`"
          },
          {
            type: "p",
            text: "Every owned `String` (inline SSO, `.rodata` Static, ARC Heap, and Region) maintains a **native trailing `\\0` byte**. Because a `StrView` can be a sub-slice ending mid-buffer, calling `.as_cstr` on `StrView` is rejected at compile time—materialize an owned `String` first:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Passing owned `String` (0 alloc) vs borrowed `StrView` to C `const char *`",
            code: "import std.os.ffi\n\nextern_spec(\"libc\")\n  def c_strlen(s: ffi.CStr) -> Size as \"strlen\"\nend\n\n# Case A: Owned `String` -> O(1), 0 allocations (already NUL-terminated)\npub def len_owned(name: String) -> Size\n  trusted(reason: \"owned String always carries a trailing NUL byte for this call\") do\n    libc.c_strlen(name.as_cstr)\n  end\nend\n\n# Case B: Borrowed `StrView` slice -> convert to owned `String` first\n# (`view.as_cstr` is a compile error because slices are not guaranteed NUL-terminated)\npub def len_view(view: StrView) -> Size\n  owned = view.to_string\n  trusted(reason: \"owned.as_cstr guarantees a NUL-terminated buffer for libc strlen\") do\n    libc.c_strlen(owned.as_cstr)\n  end\nend"
          }
        ]
      },
      {
        id: "extern-spec-contratos-autolink",
        title: "`extern_spec` Aliases (`as \"c_sym\"`), FFI Contracts (`ensures`), and Auto-Link",
        blocks: [
          {
            type: "concept",
            why: "Raw C APIs have verbose prefixes, undocumented return ranges, and global linker flags that easily bloat unrelated binaries.",
            when: "Use `as \"c_sym\"` to expose idiomatic `?`/`!` names, `ensures` to feed proven C postconditions into `verified` callers, and `link: \"lib\"` on library bindings.",
            how: "`as` binds the exact C symbol name, `ensures` supplies verifier axioms and LLVM `range(...)` hints, and `link:` appends `-llib` only if the declaring module is imported."
          },
          {
            type: "h3",
            text: "1. Attaching `ensures` Contracts to POSIX Calls"
          },
          {
            type: "p",
            text: "When a verified function calls POSIX `open` or `read`, `ensures` clauses state what the OS guarantees so downstream proofs remain valid:"
          },
          {
            type: "code",
            lang: "dm",
            title: "POSIX `extern_spec` with `ensures` contracts (`examples/06_slab_allocator_and_ffi.dm`)",
            code: "extern_spec(\"libc\")\n  def open(path: ffi.CStr, flags: Int32) -> Int32\n    ensures result >= -1\n  end\n\n  def read(fd: Int32, mut buf: Bytes) -> Int64\n    ensures result == -1 || (0 <= result && result.to_int <= buf.size.to_int)\n  end\n\n  def close(fd: Int32) -> Int32\nend"
          },
          {
            type: "h3",
            text: "2. Idiomatic `as \"c_sym\"` Aliases and Module-Scoped `link:`"
          },
          {
            type: "p",
            text: "Combine `as \"c_sym\"` with `link: \"lib\"` to map C symbols cleanly to Demantoid naming conventions while keeping linker dependencies strictly scoped to modules you actually import:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Symbol aliasing and isolated auto-linking (`programs/16_c_ffi_library.dm`)",
            code: "# Idiomatic `!` mutators mapped to real C11 symbols\nextern_spec(\"counter_c\")\n  def inc!(handle: RawPtr) -> Int64  as \"dm_demo_counter_inc\"\n  def free!(handle: RawPtr)          as \"dm_demo_counter_free\"\nend\n\n# Isolated auto-link: `-lm` is added ONLY when a program imports this module\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`as \"c_sym\"` alias:** lets Demantoid code call `counter_c.inc!(@raw)` or `libm.c_hypot(3.0, 4.0)` while the linker resolves exact symbols `dm_demo_counter_inc` and `hypot`.",
              "**`ensures` contracts on C:** `dm verify` treats `result >= -1` and `result.to_int <= buf.size.to_int` as axioms in downstream proofs, and LLVM 23 lowers them to `range(...)` metadata where applicable. Every `extern_spec` symbol appears in `dm audit` for human review.",
              "**Module-isolated auto-link:** `extern_spec(\"ssl\", link: \"ssl\")` (in `std.net.tls`) or `extern_spec(\"sqlite3\", link: \"sqlite3\")` (in `std.data.sqlite`) adds `-lssl` or `-lsqlite3` only if your program actually imports that module."
            ]
          }
        ]
      },
      {
        id: "raii-handles-y-std-os-ffi",
        title: "Safe RAII Wrappers for Opaque C Handles (`RawPtr` + `impl Drop` + `defer`)",
        blocks: [
          {
            type: "concept",
            why: "Exposing raw `RawPtr` handles across an application invites resource leaks on early `return`/`try`, NULL dereferences, and catastrophic double-free bugs.",
            when: "Wrap every heap- or OS-owned C handle (`FILE*`, `sqlite3*`, `SSL*`, custom C structs) in an owning struct with `impl Drop`, and use `defer` for short-lived local descriptors.",
            how: "Store `raw: RawPtr` privately, check `ffi.null?(@raw)` before every C call, clear `@raw = ffi.null` inside an idempotent `close!`, and invoke `close!` from `impl Drop`."
          },
          {
            type: "p",
            text: "Follow this **5-step deterministic recipe** to wrap any opaque C handle with zero leaks and zero *double-free*:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Encapsulate `RawPtr` inside an owning `struct`** (never leak raw pointers into your public API).",
              "**Check `ffi.null?(@raw)`** in every method before crossing the C boundary.",
              "**Isolate each C call** inside the smallest possible `trusted(reason: \"...\")` block.",
              "**Convert output strings/buffers NULL-safely** using `ffi.from_cstr`, `ffi.string_from_ptr`, or `ffi.bytes_from_ptr`.",
              "**Guarantee idempotent cleanup via `impl Drop` (or `defer`)**, setting `@raw = ffi.null` immediately after freeing."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Safe RAII `Counter` wrapper around `DmDemoCounter*` (based on `programs/16_c_ffi_library.dm`)",
            code: "module CounterWrapper\nimport std.os.ffi\n\nextern_spec(\"counter_c\")\n  def create(label: ffi.CStr, initial: Int64, step: Int64) -> RawPtr as \"dm_demo_counter_create\"\n  def inc!(handle: RawPtr) -> Int64                                  as \"dm_demo_counter_inc\"\n  def label(handle: RawPtr) -> ffi.CStr                              as \"dm_demo_counter_label\"\n  def free!(handle: RawPtr)                                          as \"dm_demo_counter_free\"\nend\n\npub struct Counter\n  raw: RawPtr\nend\n\n# Deterministic RAII: frees the handle even on early `return` or `try`\nimpl Drop for Counter\n  def drop!\n    close!\n  end\nend\n\nimpl Counter\n  pub def open(label: StrView, initial: Int64, step: Int64) -> Counter\n    owned_label = label.to_string\n    ptr = trusted(reason: \"dm_demo_counter_create copies NUL-terminated label and returns owned handle\") do\n      counter_c.create(owned_label.as_cstr, initial, step)\n    end\n    Counter.new(raw: ptr)\n  end\n\n  pub def open? -> Bool = !ffi.null?(@raw)\n\n  pub def inc! -> Int64\n    return 0 if ffi.null?(@raw)\n    trusted(reason: \"@raw is checked non-null before calling dm_demo_counter_inc\") do\n      counter_c.inc!(@raw)\n    end\n  end\n\n  pub def label -> String\n    return \"\" if ffi.null?(@raw)\n    trusted(reason: \"dm_demo_counter_label returns a NUL-terminated buffer owned by DmDemoCounter\") do\n      ffi.from_cstr(counter_c.label(@raw))\n    end\n  end\n\n  # Idempotent: calling `close!` manually (or via `defer`) followed by `drop!` never double-frees\n  pub def close!\n    if !ffi.null?(@raw)\n      trusted(reason: \"dm_demo_counter_free releases the opaque C handle at most once\") do\n        counter_c.free!(@raw)\n      end\n      @raw = ffi.null\n    end\n  end\nend"
          },
          {
            type: "h3",
            text: "Defensive Bounds Clamping Before `trusted` (`std.os.ffi`)"
          },
          {
            type: "p",
            text: "When wrapping C buffer functions like `memcmp`, enforce length invariants in safe Demantoid code **before** entering `trusted`. Here is the exact pattern used in `std/os/ffi.dm`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Defensive bounds clamping in `std/os/ffi.dm` (`c_memcmp`)",
            code: "extern_spec(\"libc\")\n  def ffi_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as \"memcmp\"\nend\n\npub def c_memcmp(a: Bytes, b: Bytes, n: Size) -> Int32\n  max_a = a.size\n  max_b = b.size\n  limit = if max_a < max_b then max_a else max_b end\n  cmp_n = if n < limit then n else limit end\n  return 0_i32 if cmp_n == 0_u64\n  trusted(reason: \"cmp_n is bounded by min(a.size, b.size) before calling libc memcmp\") do\n    libc.ffi_c_memcmp(a.as_ptr, b.as_ptr, cmp_n)\n  end\nend"
          }
        ]
      },
      {
        id: "errores-frontera-ffi",
        title: "What Happens When You Break FFI Rules?",
        blocks: [
          {
            type: "concept",
            why: "Catching ABI mismatches and aliasing bugs before linking prevents silent memory corruption, while flagging unjustified `trusted` blocks stops undocumented escape hatches.",
            when: "Run `dm check` on every edit (or via `dm lsp`) and run `dm audit` on every pull request that touches `extern_spec` or `trusted`.",
            how: "`dm check` rejects type mismatches (`String` vs `CStr`) and duplicate `mut` aliases even inside `trusted`; `dm audit` tags any bare `trusted` block as `<unspecified>`."
          },
          {
            type: "p",
            text: "Here are three common FFI mistakes on the left and the exact diagnostics produced by `dm check` and `dm audit` on the right:"
          },
          {
            type: "compare",
            leftTitle: "Common FFI boundary mistakes (.dm)",
            leftLang: "dm",
            leftCode: "# Error 1: passing `String` where C expects `ffi.CStr` (missing `.as_cstr`)\ndef open_bad(path: String) -> Int32\n  trusted(reason: \"open\") do\n    libc.c_open(path, 0_i32)\n  end\nend\n\n# Error 2: mutable aliasing into C (violates MVS even inside `trusted`)\ndef bad_alias(mut v: Vec2C)\n  trusted(reason: \"calling C swap\") do\n    counter_c.swap_vecs!(mut v, mut v)\n  end\nend\n\n# Bad practice 3: `trusted` without `reason:` (flagged by `dm audit`)\ndef without_reason(x: Float64, y: Float64) -> Float64\n  trusted do\n    libm.c_hypot(x, y)\n  end\nend",
            rightTitle: "Real `dm check` and `dm audit` outputs",
            rightLang: "text",
            rightCode: "$ dm check ffi_arg_mismatch.dm\nerror: type mismatch for argument `path` in call to `c_open`: expected `CStr`, found `String`\n  --> ffi_arg_mismatch.dm:9:17\n   |\n  9|     libc.c_open(path, 0_i32)\n   |                 ^^^^\n\n$ dm check ffi_mut_aliasing.dm\nerror: cannot pass `mut v` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> ffi_mut_aliasing.dm:14:33\n   |\n 14|     counter_c.swap_vecs!(mut v, mut v)\n   |                                 ^^^^^\n\n$ dm audit ffi_no_reason_audit.dm\nTCB Audit Report for ffi_no_reason_audit.dm (module=FfiAuditDemo)\n  trusted/extern TCB: 2 entries\n    - [extern_spec] libm::c_hypot: external C/FFI contract from `libm` (alias `hypot`), link: -lm\n    - [trusted_block] without_reason: <unspecified>"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Recommended CI policy: zero `<unspecified>` and mandatory `specs.lock`",
            text: "Although the parser allows writing `trusted do ... end` without `reason:` during quick prototyping, `dm audit` immediately records `\"reason\": \"<unspecified>\"` and changes the `specs_hash`. In real projects, pair `dm verify --check-lock specs.lock` with a `jq` check over `dm audit --json` to reject any `trusted` block lacking a reviewed justification."
          }
        ]
      },
      {
        id: "compilacion-y-auditoria-tcb",
        title: "Compiling with C (`--c-src`, `-L`, `-l`) and Automated CI Auditing (`dm audit --json`)",
        blocks: [
          {
            type: "concept",
            why: "Shipping a mixed Demantoid + C codebase shouldn't require fragile custom build scripts or manual grepping to audit security-critical FFI boundaries.",
            when: "Use `--c-src`, `-L`, and `-l` whenever linking local C11 files or system libraries, and run `dm audit --json` in CI to enforce TCB budgets automatically.",
            how: "`dm build`/`run`/`bench` compiles `.c` files with Clang and merges module `link:` flags; `dm audit --json` outputs structured TCB entries and a SHA-256 `specs_hash`."
          },
          {
            type: "p",
            text: "`dm build`, `dm run`, and `dm bench` compile additional C11 sources with `--c-src <file.c>`, search library directories with `-L <dir>`, and link external libraries with `-l <lib>`, while automatically applying any `link: \"...\"` declared in `extern_spec`:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Compiling and running with C11 sources and native libraries",
            code: "# 1. Compile and run `programs/16_c_ffi_library.dm` linking `counter_c.c` (`-lm` is automatic)\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n# === Program 16: Real C11 Library + std.os.ffi Aliasing & Auto-Link Demo ===\n#   [OK] std.os.ffi aliased libc & memory helpers (pid=1257402)\n#   [OK] Counter C handle wrapper (aliased symbols): requests_total = 150\n#   [defer] Counter deterministically freed (open?=false)\n#   [OK] Vec2 #[repr(C)] + libm auto-link (-lm): hypot(3,4)=5.0, hypot(5,12)=13, v3=(9.5, 9)\n# ALL C FFI LIBRARY TESTS PASSED!\n\n# 2. Link against native libraries in custom directories\ndm build -L /usr/local/lib -l mylib --c-src csrc/bridge.c src/app.dm -o bin/app"
          },
          {
            type: "p",
            text: "Below is the **exact real output** of `dm audit` in human-readable mode and in `--json` mode on `examples/06_slab_allocator_and_ffi.dm`:"
          },
          {
            type: "compare",
            leftTitle: "dm audit examples/06_slab_allocator_and_ffi.dm",
            leftLang: "text",
            leftCode: "TCB Audit Report for examples/06_slab_allocator_and_ffi.dm (module=LowLevelAllocAndFfi)\n  verified functions: 3\n  total functions:    3\n  specs.lock hash:    c8d6dcd29bdc839200562213e5f8b41043464eb1e0b7142cc82506ef6f77c855\n  trusted/extern TCB: 6 entries\n    - [extern_spec] libc::open: external C/FFI contract from `libc`\n    - [extern_spec] libc::read: external C/FFI contract from `libc`\n    - [extern_spec] libc::close: external C/FFI contract from `libc`\n    - [trusted_block] read_small_config: POSIX open with validated NUL-terminated CStr\n    - [trusted_block] read_small_config: Closing owned valid fd\n    - [trusted_block] read_small_config: POSIX read into valid mutable slice",
            rightTitle: "dm audit examples/06_slab_allocator_and_ffi.dm --json",
            rightLang: "json",
            rightCode: "{\n  \"module\": \"LowLevelAllocAndFfi\",\n  \"verified_fns\": 3,\n  \"total_fns\": 3,\n  \"specs_hash\": \"c8d6dcd29bdc839200562213e5f8b41043464eb1e0b7142cc82506ef6f77c855\",\n  \"tcb_entries\": [\n    {\"kind\": \"extern_spec\", \"name\": \"libc::open\", \"reason\": \"external C/FFI contract from `libc`\"},\n    {\"kind\": \"extern_spec\", \"name\": \"libc::read\", \"reason\": \"external C/FFI contract from `libc`\"},\n    {\"kind\": \"extern_spec\", \"name\": \"libc::close\", \"reason\": \"external C/FFI contract from `libc`\"},\n    {\"kind\": \"trusted_block\", \"name\": \"read_small_config\", \"reason\": \"POSIX open with validated NUL-terminated CStr\"},\n    {\"kind\": \"trusted_block\", \"name\": \"read_small_config\", \"reason\": \"Closing owned valid fd\"},\n    {\"kind\": \"trusted_block\", \"name\": \"read_small_config\", \"reason\": \"POSIX read into valid mutable slice\"}\n  ]\n}"
          },
          {
            type: "code",
            lang: "bash",
            title: "Automated CI TCB security gate with `dm audit --json` + `jq`",
            code: "# 1. Generate an auditable JSON report across the entire import graph\ndm audit examples/06_slab_allocator_and_ffi.dm --json > tcb_report.json\n\n# 2. Fail if any `trusted` block lacks a `reason:` (<unspecified>)\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' tcb_report.json\n\n# 3. Fail if the TCB entry count exceeds the approved budget\njq -e '.tcb_entries | length <= 6' tcb_report.json"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Why can `owned.as_cstr` pass an owned `String` to C functions with 0 heap allocations?",
        options: [
          "Because Demantoid copies the text into a shared static global buffer",
          "Because every owned `String` maintains a native trailing `\\0` byte in its in-memory layout",
          "Because C functions accept non-NUL-terminated pointers",
          "Because `ffi.CStr` automatically triggers the garbage collector"
        ],
        answerIndex: 1,
        explanation:
          "The native layout of every owned `String` includes a trailing `\\0`, exposing a `const char *` (`ffi.CStr`) in O(1) time with 0 `malloc` calls. (`StrView` slices are not guaranteed NUL-terminated and must convert via `.to_string.as_cstr`.)"
      },
      {
        question: "What happens if a `trusted` block is written without `reason: \"...\"` and you run `dm audit`?",
        options: [
          "`dm audit` ignores it and omits it from the report",
          "`dm audit` explicitly reports it with `reason` set to `<unspecified>` and alters the `specs_hash` fingerprint",
          "The compiler automatically turns it into a `verified total` function",
          "It only affects Wasm32 compilation"
        ],
        answerIndex: 1,
        explanation:
          "Every `trusted` block enters the TCB reported by `dm audit` (both text and `--json`); omitting `reason:` shows up as `<unspecified>`, making it trivial for CI to reject."
      },
      {
        question: "What does wrapping a C `RawPtr` with `impl Drop` and setting `@raw = ffi.null` inside `close!` guarantee?",
        options: [
          "It deterministically frees the resource even on early `return` or `try`, and prevents *double-free* if `close!` is called manually before `drop!`",
          "It disables `dm check` type checking",
          "It makes the C handle safe to share across threads without a `Mutex`",
          "It eliminates the need to declare `extern_spec`"
        ],
        answerIndex: 0,
        explanation:
          "RAII runs `drop!` upon exiting any lexical scope, and setting `@raw = ffi.null` after `free!` makes `close!` 100% idempotent."
      },
      {
        question: "When does the compiler add `-lm` if a `std/` module declares `extern_spec(\"libm\", link: \"m\")`?",
        options: [
          "Always in every Demantoid binary, even if it doesn't use math",
          "Only if the program (directly or transitively) imports the module containing that `extern_spec`",
          "Never; the user must always pass `-lm` manually on the CLI",
          "Only when the `--fast-math` flag is passed"
        ],
        answerIndex: 1,
        explanation:
          "Auto-linking is isolated per imported module: `-l<lib>` flags are only added for modules actually present in the dependency graph."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 9: DEEP WALKTHROUGH OF THE 6 PROJECTS AND 29 PROGRAMS
  // ===========================================================================
  {
    slug: "proyectos-reales",
    part: "ecosistema",
    number: 9,
    title: "Deep Walkthrough: the 6 Projects in `examples/` and the 29 Programs in `programs/`",
    shortTitle: "Real Projects",
    level: "Intermediate",
    readMinutes: 18,
    cardSummary:
      "Walk through 6 complete reference architectures proving 49 formal theorems—from zero-copy HTTP and bare-metal UART to a verified ledger—plus a map of all 29 runnable programs.",
    summary:
      "Guided architectural breakdown of the 6 official reference designs in `examples/` (49 proved theorems in total: zero-copy HTTP, financial ledger, UI/scene graph with `Pool`, bare-metal `no_alloc` UART, Ethernet/IPv4/UDP parser, and slab allocator + FFI) plus the complete categorized map of all 29 runnable programs in `programs/`.",
    badges: ["6 Examples", "29 Programs", "49 Theorems"],
    sections: [
      {
        id: "mapa-ejemplos",
        title: "Architectural Map of the 6 Official Projects (`examples/`)",
        blocks: [
          {
            type: "p",
            text: "The `examples/` directory contains **6 complete reference designs** spanning from a concurrent web server down to *bare-metal* `no_alloc` firmware and a linear-token *slab allocator*. Together they prove **49 formal theorems** without a single external SMT dependency:"
          },
          {
            type: "table",
            caption: "Verified summary of the 6 official projects in `examples/`",
            headers: ["File", "Domain", "Mode", "Theorems (`dm verify`)", "TCB (`dm audit`)", "Key techniques"],
            rows: [
              ["`01_http_mini_server.dm`", "Web Backend", "Standard", "— (MVS checked)", "0 entries", "`view struct`, `mut String <<`, `region`, `task_scope`, `spawn_detached`."],
              ["`02_verified_ledger.dm`", "Finance / Formal", "Standard", "**9/9 PROVED**", "**0 entries**", "`PositiveU64`, `BasisPoints`, MVS `transfer!`, `.to_u64_exact`, `spec def` + `proof`."],
              ["`03_graph_and_ui_traits.dm`", "UI / Graphs", "Standard", "— (MVS checked)", "0 entries", "`trait`, `via @audit`, `delegate`, `any Drawable`, `enum via variants`, `Pool[T]`, `uses(@config)`."],
              ["`04_baremetal_uart_ringbuf.dm`", "Embedded / Driver", "**`no_alloc`**", "**16/16 PROVED**", "3 (MMIO `trusted_fn`)", "`FixedRingBuf[T: Copy, N]`, struct invariants, `#[repr(C)] Pl011Regs`, bounded `on_rx_irq!`."],
              ["`05_zero_copy_packet_parser.dm`", "Network / Kernel", "**`no_alloc`**", "**7/7 PROVED**", "**0 entries**", "Chained `view struct`s (Ethernet → IPv4 → UDP), module `const`s, `read_be_u16/u32`."],
              ["`06_slab_allocator_and_ffi.dm`", "Systems / Allocator", "Standard", "**17/17 PROVED**", "6 (`libc` + `trusted`)", "`FixedSlab[BLOCK_SIZE, CAPACITY]`, linear `BlockToken` (`take`), `forall k in 0...i`, `with_cstr` + `defer`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Real validation and verification commands on `examples/`",
            code: "# Check types, MVS, views, traits, and `no_alloc` rules across all 6 examples\ndm check examples/01_http_mini_server.dm examples/02_verified_ledger.dm \\\n         examples/03_graph_and_ui_traits.dm examples/04_baremetal_uart_ringbuf.dm \\\n         examples/05_zero_copy_packet_parser.dm examples/06_slab_allocator_and_ffi.dm\n\n# Prove all 49 native formal theorems\ndm verify examples/02_verified_ledger.dm         # VERIFIED ... theorems=9/9,  verifier=PASS, tcb_entries=0\ndm verify examples/04_baremetal_uart_ringbuf.dm  # VERIFIED ... theorems=16/16, verifier=PASS, tcb_entries=3\ndm verify examples/05_zero_copy_packet_parser.dm # VERIFIED ... theorems=7/7,  verifier=PASS, tcb_entries=0\ndm verify examples/06_slab_allocator_and_ffi.dm  # VERIFIED ... theorems=17/17, verifier=PASS, tcb_entries=6"
          }
        ]
      },
      {
        id: "ejemplo-01-http",
        title: "01 · Zero-Copy HTTP Server (`examples/01_http_mini_server.dm`)",
        blocks: [
          {
            type: "p",
            text: "This example shows how to build a high-performance HTTP server with Ruby-clean syntax yet **zero copies during parsing**, **zero GC pauses**, and **zero `<'a>` lifetime annotations**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`view struct HttpRequest`:** holds `StrView` slices (`method`, `path`, `auth_token`, `body`) pointing straight into the incoming network buffer. Being a second-class view, it lives on the stack/registers and the compiler forbids storing it in persistent collections.",
              "**`mut out = String.with_capacity(...)` + `out << \"<li>...\"`:** renders HTML by fusing string interpolation directly into the pre-sized mutable `String` (COW + inline SSO, 0 temporary `String`s) and returns it directly with zero extra conversion.",
              "**`Map[String, Session].get(tok)`:** heterogeneous lookup accepts the borrowed `StrView` from the `Authorization: Bearer ...` header directly without allocating a temporary `String`.",
              "**`region do |arena|` + `task_scope` + `spawn_detached`:** query parameters allocate in a request-scoped arena freed wholesale on exit; `task_scope` runs HTML rendering and metrics in parallel borrowing `req`, `params`, and `catalog` without cloning; and `spawn_detached(take log_entry)` dispatches lightweight telemetry in the background while releasing the raw request buffer."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/01_http_mini_server.dm`",
            code: "view struct HttpRequest\n  method: StrView\n  path: StrView\n  auth_token: StrView?\n  body: StrView\nend\n\ndef handle_connection(\n  raw_frame: StrView,\n  sessions: Map[String, Session],\n  catalog: Slice[Product],\n  mut audit_log: Channel[Shared[String]]\n) -> Result[HttpResponse, ParseError]\n  req = try parse_request(raw_frame)          # 0 allocations, 0 <'a>\n  session = if tok = req.auth_token then sessions.get(tok) else nil end\n  user_label: StrView = session&.user_id ?? \"Guest\"\n\n  region do |arena|\n    params = decode_query_params(req.path, using: arena)\n\n    # Structured threads borrow `req`, `params`, and `catalog` without cloning\n    html, metrics_tag = task_scope do |s|\n      t_html = s.spawn { render_catalog(user_label, catalog) }\n      t_meta = s.spawn { \"path=#{req.path} params=#{params.size}\" }\n      (t_html.join, t_meta.join)\n    end\n\n    log_entry = Shared.new(\"#{req.method} #{metrics_tag} user=#{user_label}\")\n    spawn_detached(take log_entry) { |msg| audit_log.send!(msg) }\n\n    Ok(HttpResponse.new(status: 200, content_type: \"text/html; charset=utf-8\", body: take html))\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-02-ledger",
        title: "02 · Verified Financial Engine (`examples/02_verified_ledger.dm`) — 9/9 PROVED",
        blocks: [
          {
            type: "p",
            text: "This module showcases the seamless synergy between **refinement types (`where`)**, **MVS exclusivity**, **wide integer arithmetic**, and **inductive sequence lemmas**—all with **0 TCB entries** (`tcb_entries=0`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Domain types `PositiveU64` and `BasisPoints`:** encode `self > 0` and `self <= 10_000` (0.00%..100.00%) directly in the type system.",
              "**`safe_div`:** explicitly rules out `!(a == Int64::MIN && b == -1)` to prevent hardware traps (`SIGFPE` / `#DE`).",
              "**`transfer!(mut from, mut to, amount)`:** thanks to MVS, calling `transfer!(mut a, mut a, 10)` is illegal at compile time; the verifier proves exact conservation (`from.balance + to.balance == old(...)`) and atomicity on `Err(_)` without writing `requires from != to`.",
              "**`compute_fee`:** computes `(amount.to_u128 * bps.to_u128) / 10_000_u128` without intermediate overflow and narrows with `.to_u64_exact`, proving `fee <= amount <= UInt64::MAX` with zero truncation.",
              "**`Ledger.transfer_by_index!` + `spec def total_supply` + `proof`:** when operating on an `Array[Account]` by indices `i, j` (which could coincide), the contract requires `i != j` and closes global conservation with `Seq.lemma_sum_two_updates` (erased at runtime).",
              "**“Parse, Don't Validate” boundary (`parse_positive_amount`):** converts untrusted `StrView` input into `PositiveU64` using a plain `if val > 0` without `trusted`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/02_verified_ledger.dm` (`dm verify` → 9/9 PROVED)",
            code: "type PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\nimpl Ledger\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n    Ok(Unit)\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-03-grafo-ui",
        title: "03 · UI Scene Graph, Traits, and Composition Without Inheritance (`examples/03_graph_and_ui_traits.dm`)",
        blocks: [
          {
            type: "p",
            text: "GUIs with parent-child trees and heterogeneous widgets are notoriously painful in GC-free languages (in Rust they force `Rc<RefCell<T>>` or fighting the *borrow checker*). This example shows how Demantoid solves them cleanly:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Composition without inheritance:** `Button` reuses state and methods from `AuditInfo` and `Logger` in a single line using `impl Timestamped for Button via @audit` and `delegate :info, :warn to: @logger`.",
              "**Three polymorphism modes side by side:** static by default (`item: Drawable`), closed sum with zero vtable and zero heap (`enum UiElement = Button | Label` + `impl Drawable for UiElement via variants`), and open collections for plugins (`Array[any Drawable]`).",
              "**Parent-pointer tree with zero cycles:** `SceneTree` stores all nodes in a contiguous `Pool[SceneNode]` and links them via 8-byte generational `Handle[SceneNode]`s.",
              "**Partial borrow `uses(@config)`:** lets you call `apply_theme_to(mut node)` while `@nodes.each_mut` mutates nodes, because the compiler knows `@config` and `@nodes` are disjoint fields."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/03_graph_and_ui_traits.dm`",
            code: "# Clean composition without base classes\nimpl Timestamped for Button via @audit\n\nimpl Button\n  delegate :info, :warn to: @logger\n  def valid_label? -> Bool = !@label.blank?   # via `extend StrView` + `using TextExt`\nend\n\n# Closed sum without vtable vs open collection with `any`\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants\n\ndef build_plugin_toolbar(btn: Button, lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend\n\n# Partial borrow `uses(@config)`: disjoint from `mut @nodes`!\nimpl SceneTree\n  pub def apply_theme_to(uses(@config), mut node: SceneNode)\n    if @config.dark_mode\n      # adjusts contrast using `@config.scale`\n    end\n  end\n\n  pub def refresh_all!\n    @nodes.each_mut { |node| apply_theme_to(mut node) }\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-04-uart",
        title: "04 · Bare-Metal `no_alloc` PL011 UART Driver (`examples/04_baremetal_uart_ringbuf.dm`) — 16/16 PROVED",
        blocks: [
          {
            type: "p",
            text: "This driver for an ARM PL011 UART peripheral proves Demantoid works down at firmware and kernel level with **zero dynamic allocations** (`no_alloc`), **bounded IRQ latency**, and **16/16 formal theorems**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`no_alloc` directive:** the compiler rejects any heap usage or dynamic `String` in the module at compile time.",
              "**`FixedRingBuf[T: Copy, const N: Size]`:** maintains three verified struct invariants (`N > 0 && N <= 65_536`, `@head < N`, `@len <= N`). In `push!`, it avoids nonlinear `%` by computing `dist = N - @head` and `tail = if @len < dist then @head + @len else @len - dist end`, so `dm verify` proves `tail < N` in milliseconds and LLVM elides the *bounds check*.",
              "**Typed MMIO registers (`#[repr(C)] Pl011Regs`):** separates read/write registers (`MmioReg[UInt32]`) from read-only registers (`MmioReadReg[UInt32]`) with `volatile` semantics.",
              "**Minimal TCB (3 entries):** only the 3 hardware accessors (`regs_write_dr`, `regs_read_fr`, `regs_read_dr`) are `trusted`. The interrupt service routine `verified total def on_rx_irq!` caps draining at `32.times` to guarantee termination and bounded latency."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/04_baremetal_uart_ringbuf.dm` (`dm verify` → 16/16 PROVED)",
            code: "module BareMetalUart\n  no_alloc\n\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  verified total def push!(byte: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = byte    # `tail < N` proved -> 0 runtime bounds check\n    @len += 1\n    true\n  end\nend\n\n#[repr(C)]\nstruct Pl011Regs\n  dr: MmioReg[UInt32]       # 0x00 Data Register\n  _pad: FixedArray[UInt32, 5]\n  fr: MmioReadReg[UInt32]   # 0x18 Flag Register (read-only)\nend\n\n# Interrupt service routine (IRQ): O(1), 0 heap, proved termination\nverified total def on_rx_irq!\n  32.times do\n    break if (regs_read_fr & UART_FR_RXFE) != 0\n    @rx_buf.push!(regs_read_dr)\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-05-packet",
        title: "05 · Zero-Copy Ethernet/IPv4/UDP Parser (`examples/05_zero_copy_packet_parser.dm`) — 7/7 PROVED",
        blocks: [
          {
            type: "p",
            text: "Network protocol parsers are a historic source of critical vulnerabilities (*Heartbleed*-style out-of-bounds reads). This `no_alloc` module with **0 TCB entries** chains three `view struct`s over the raw NIC DMA buffer and proves mathematically that **no index or slice can ever exceed the packet's true size**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Module constants (`ETH_HEADER_LEN = 14`, `ETHERTYPE_IPV4 = 0x0800`, `IP_PROTO_UDP = 17`, `UDP_HEADER_LEN = 8`):** injected directly into the formal verifier's environment.",
              "**Verified big-endian readers (`read_be_u16`, `read_be_u32`):** declare `requires offset + 2 <= buf.size` and `requires offset + 4 <= buf.size`; every *call-site* must prove that precondition statically.",
              "**Validation of forged IPv4 and UDP fields:** `parse_ipv4` checks `ihl < 20 || ihl > pkt.size` and `total_len < ihl || total_len > pkt.size` before returning `pkt[ihl..total_len]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/05_zero_copy_packet_parser.dm` (`dm verify` → 7/7 PROVED)",
            code: "module NetPacketParser\n  no_alloc\n\nconst ETH_HEADER_LEN: Size   = 14\nconst ETHERTYPE_IPV4: UInt16 = 0x0800\nconst IP_PROTO_UDP: UInt8    = 17\nconst UDP_HEADER_LEN: Size   = 8\n\nverified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16\n  requires offset + 2 <= buf.size\n  (buf[offset].to_u16 << 8) | buf[offset + 1].to_u16\nend\n\nverified total def parse_ipv4(pkt: Bytes) -> Result[Ipv4Packet, NetError]\n  return Err(NetError::InvalidIpv4Header) if pkt.size < 20\n  version = pkt[0] >> 4\n  ihl     = (pkt[0] & 0x0F).to_size * 4\n  return Err(NetError::InvalidIpv4Header) if version != 4 || ihl < 20 || ihl > pkt.size\n\n  total_len = read_be_u16(pkt, 2).to_size\n  return Err(NetError::InvalidIpv4Header) if total_len < ihl || total_len > pkt.size\n\n  Ok(Ipv4Packet.new(\n    ihl_bytes: ihl, protocol: pkt[9],\n    src_ip: read_be_u32(pkt, 12), dst_ip: read_be_u32(pkt, 16),\n    payload: pkt[ihl..total_len]\n  ))\nend\n\nverified total def inspect_dns_query(nic_frame: Bytes) -> Result[UdpDatagram, NetError]\n  eth = try parse_ethernet(nic_frame)\n  return Err(NetError::UnsupportedEthertype) unless eth.ethertype == ETHERTYPE_IPV4\n  ip  = try parse_ipv4(eth.payload)\n  return Err(NetError::NotUdp) unless ip.protocol == IP_PROTO_UDP\n  Ok(try parse_udp(ip.payload))\nend"
          }
        ]
      },
      {
        id: "ejemplo-06-slab-ffi",
        title: "06 · Deterministic Slab Allocator + POSIX FFI (`examples/06_slab_allocator_and_ffi.dm`) — 17/17 PROVED",
        blocks: [
          {
            type: "p",
            text: "The sixth project combines **advanced formal verification** (17/17 theorems on a custom allocator with a quantified `while` loop and linear tokens) with **clean POSIX C FFI** (`open`/`read`/`close` + `Path.with_cstr` + `defer`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]`:** allocates a contiguous `FixedArray[UInt8, BLOCK_SIZE * CAPACITY]` using `const`-generic arithmetic and proves `@free_count == @used.view.count(|u| !u)`.",
              "**Linear `BlockToken` + `take tok`:** because it does not implement `Copy`, passing `take tok` to `free!` consumes the token at compile time—making ***double-free* and *use-after-free* impossible**.",
              "**Verified `while` loop with `forall k in 0...i`:** uses the half-open range `0...i` and `decreases CAPACITY - i` measure to prove that whenever `@free_count > 0`, a free slot is always found.",
              "**Zero-copy `bytes_mut!` access and `defer` C FFI:** exposes the block as `mut Bytes` with no raw pointers and reads POSIX files via `path.with_cstr` (0 `malloc`) while closing `fd` deterministically via `defer`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Key excerpt from `examples/06_slab_allocator_and_ffi.dm` (`dm verify` → 17/17 PROVED)",
            code: "struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE >= 8 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nstruct BlockToken\n  index: Size\nend\n\nimpl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]\n  verified total def alloc! -> res: BlockToken?\n    ensures match res\n      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n    return nil if @free_count == 0\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return BlockToken.new(index: i)\n      end\n      i += 1\n    end\n    nil\n  end\n\n  verified total def free!(take tok: BlockToken)\n    requires tok.index < CAPACITY && @used[tok.index]\n    ensures  !@used[tok.index] && @free_count == old(@free_count) + 1\n    @used[tok.index] = false\n    @free_count += 1\n  end\nend"
          }
        ]
      },
      {
        id: "mapa-29-programas",
        title: "Categorized Map of the 29 Runnable Programs (`programs/`)",
        blocks: [
          {
            type: "p",
            text: "Alongside the 6 architectural designs in `examples/`, the repository includes **29 complete runnable programs** in `programs/` covering the entire language and all 65 standard library modules. You can run any of them directly with `dm run <file>`:"
          },
          {
            type: "table",
            caption: "Complete catalog of the 29 runnable programs in `programs/`",
            headers: ["Category", "Program", "What it demonstrates / Key modules", "Recommended command"],
            rows: [
              ["**Fundamentals**", "`01_hello_ruby_style.dm`", "Strings, `StrView`, interpolation, zero-GC blocks, and `defer`.", "`dm run programs/01_hello_ruby_style.dm`"],
              ["**Fundamentals**", "`03_traits_and_delegation.dm`", "`trait` + `impl` + `via` + `delegate` composition and monomorphization.", "`dm run programs/03_traits_and_delegation.dm`"],
              ["**Fundamentals**", "`04_collections_and_stats.dm`", "Ruby-style collections (`Array`, `map`, `select`, `count`, `sum`) + mutable `String` (`<<`).", "`dm run programs/04_collections_and_stats.dm`"],
              ["**Fundamentals**", "`18_generics_option_result.dm`", "v0.2 generics, `Option[T]`/`T?`, `Result[T, E]`, and payload enums.", "`dm run programs/18_generics_option_result.dm`"],
              ["**MVS / RAII / Conc.**", "`05_graph_pool_handles.dm`", "Safe graphs and trees with `Pool[T]` + `Handle[T]` (0 cycles, 0 `<'a>`).", "`dm run programs/05_graph_pool_handles.dm`"],
              ["**MVS / RAII / Conc.**", "`08_region_arena_demo.dm`", "Lexical regions `region do |arena|` — phase-based allocation without GC.", "`dm run programs/08_region_arena_demo.dm`"],
              ["**MVS / RAII / Conc.**", "`19_raii_and_task_scope.dm`", "Deterministic `impl Drop` destructors (LIFO) and `task_scope` parallelism.", "`dm run programs/19_raii_and_task_scope.dm`"],
              ["**Verification / Perf**", "`02_verified_bank_and_math.dm`", "Real formal verification (`dm verify`) + native LLVM execution.", "`dm run --verified programs/02_verified_bank_and_math.dm`"],
              ["**Verification / Perf**", "`06_lowlevel_ringbuf_packet.dm`", "`no_alloc` with `FixedRingBuf` + cross-compilable zero-copy `view struct`.", "`dm run --verified programs/06_lowlevel_ringbuf_packet.dm`"],
              ["**Verification / Perf**", "`11_std_lowlevel_noalloc.dm`", "`no_alloc` suite: `std.core.bits`, `endian`, `checksum`, and `mem` (0 heap).", "`dm run programs/11_std_lowlevel_noalloc.dm`"],
              ["**Verification / Perf**", "`12_std_lowlevel_mem.dm`", "`std.io.bytes`, `std.core.mem` (regions, pools), and `std.text.fmt`.", "`dm run programs/12_std_lowlevel_mem.dm`"],
              ["**Verification / Perf**", "`17_stdlib_benchmarks.dm`", "Multi-domain micro-benchmark suite with `Instant` and assertions.", "`dm bench --levels O0,O2,O3 programs/17_stdlib_benchmarks.dm`"],
              ["**Verification / Perf**", "`20_optimizer_simd_parallel_bench.dm`", "Optimizer passes, `Vec4f64` SIMD, and LLVM 23 auto-parallelization.", "`dm bench --levels O0,O2,O3,Ofast programs/20_optimizer_simd_parallel_bench.dm`"],
              ["**FFI / OS / IO / CLI**", "`07_log_analyzer_cli.dm`", "CLI utility: writing, reading, and analyzing logs (`std.io.fs`, `std.text.string`).", "`dm run programs/07_log_analyzer_cli.dm`"],
              ["**FFI / OS / IO / CLI**", "`13_std_systems_devops.dm`", "14 systems/DevOps modules with NIST/RFC test vectors (CLI, crypto, UUID, log, glob).", "`dm run programs/13_std_systems_devops.dm`"],
              ["**FFI / OS / IO / CLI**", "`16_c_ffi_library.dm`", "Real C11 library (`counter_c.c`) wrapped via `std.os.ffi`, `as` aliases, and `-lm`.", "`dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm`"],
              ["**FFI / OS / IO / CLI**", "`21_std_fs_io_buf.dm`", "Filesystem, `Reader`/`Writer`/`Seeker` traits, `BufReader`/`BufWriter`, `ByteBuf`, `FilePath`.", "`dm run programs/21_std_fs_io_buf.dm`"],
              ["**FFI / OS / IO / CLI**", "`22_std_sys_os_kernel.dm`", "OS, POSIX syscalls, UTF-8 ANSI terminal, and bare-metal `std.core.mmio` / `mem`.", "`dm run programs/22_std_sys_os_kernel.dm`"],
              ["**FFI / OS / IO / CLI**", "`23_std_process_shell_cli.dm`", "Subprocesses, shell quoting, declarative CLI, and TZif time zones.", "`dm run programs/23_std_process_shell_cli.dm`"],
              ["**Net / Crypto / Sync**", "`14_std_web_ruby_core.dm`", "Web, Ruby-style core, generic collections, JSON/URL/HTTP, and TUI terminal.", "`dm run programs/14_std_web_ruby_core.dm`"],
              ["**Net / Crypto / Sync**", "`24_std_net_http_ws.dm`", "IPv4/IPv6 networking, DNS, TLS, URL, HTTP/1.1 client+server, and WebSockets.", "`dm run programs/24_std_net_http_ws.dm`"],
              ["**Net / Crypto / Sync**", "`25_std_sync_crypto_uuid.dm`", "SHA3-256, AES-256-GCM, X25519, Ed25519, CSPRNG/UUID, `Mutex`/`Channel`/`PollSet`/`TimerQueue`.", "`dm run programs/25_std_sync_crypto_uuid.dm`"],
              ["**Net / Crypto / Sync**", "`29_std_https_tls_gzip.dm`", "Flagship demo: HTTPS (OpenSSL TLS 1.3) + Auto-Gzip, Ed25519+X25519+AES-GCM, and typed SQLite.", "`dm run programs/29_std_https_tls_gzip.dm`"],
              ["**Data / Col / Math**", "`09_data_formats_csv_json.dm`", "Data formats: CSV (RFC 4180), JSON, and URLs.", "`dm run programs/09_data_formats_csv_json.dm`"],
              ["**Data / Col / Math**", "`10_configs_and_markdown.dm`", "Configuration (`.env`/`.ini`/`.toml`/`.yaml`) and unified `std.data.value` DOM.", "`dm run programs/10_configs_and_markdown.dm`"],
              ["**Data / Col / Math**", "`15_std_datasci_algo.dm`", "Data science and algorithms: `std.math`, `stats`, `linalg`, `col.algo`, `col.array`, `csv`.", "`dm run programs/15_std_datasci_algo.dm`"],
              ["**Data / Col / Math**", "`26_std_collections_regex_unicode.dm`", "Generic collections, Unicode NFC/NFD/graphemes, formatting, Thompson NFA regex, and glob.", "`dm run programs/26_std_collections_regex_unicode.dm`"],
              ["**Data / Col / Math**", "`27_std_formats_compress_db.dm`", "Compression/archives, `ValueArena` (JSON/TOML/YAML), CSV/Env, and SQLite (`SqlValue`, Blob, transactions).", "`dm run programs/27_std_formats_compress_db.dm`"],
              ["**Data / Col / Math**", "`28_std_numeric_simd_hashes.dm`", "Real LLVM SIMD, `std.math.decimal` (`no_alloc`), `BigInt`, `Complex`, `stats`, `linalg`, and Radix-2 FFT.", "`dm run programs/28_std_numeric_simd_hashes.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Audit any program before running it",
            text: "You can run `dm audit programs/29_std_https_tls_gzip.dm` or `dm check programs/*.dm` to inspect dynamic link dependencies (`-lssl`, `-lcrypto`, `-lsqlite3`, `-lz`) in seconds and validate the entire catalog."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "In `examples/02_verified_ledger.dm`, why does `transfer!(mut from, mut to, amount)` NOT need `requires from != to`, whereas `transfer_by_index!(i, j, amount)` DOES require `requires i != j`?",
        options: [
          "Because `transfer!` is not formally verified",
          "Because MVS already forbids passing the same account twice as `mut`, whereas two integer indices `i` and `j` into an `Array` can have the same value",
          "Because `Array` only supports a single element",
          "Because `transfer_by_index!` uses C FFI"
        ],
        answerIndex: 1,
        explanation:
          "MVS exclusivity guarantees at compile time that `mut from` and `mut to` occupy disjoint locations. With `i, j: Size` indices, the type does not prevent `i == j`, so the contract must require `requires i != j`."
      },
      {
        question: "In `examples/06_slab_allocator_and_ffi.dm`, what mechanism prevents freeing the same slab block twice (*double-free*)?",
        options: [
          "A background garbage collector",
          "`BlockToken` does not implement `Copy` and `free!(take tok: BlockToken)` consumes its ownership by value",
          "A global mutex-synchronized hash table",
          "The `#[repr(C)]` attribute"
        ],
        answerIndex: 1,
        explanation:
          "By consuming `take tok: BlockToken`, the caller loses access to the token; any second use in `free!` or `bytes_mut!` fails at compile time."
      },
      {
        question: "In `examples/04_baremetal_uart_ringbuf.dm`, why does `on_rx_irq!` drain at most 32 bytes with `32.times do ... end` instead of an unbounded `while` loop until the FIFO is empty?",
        options: [
          "Because Demantoid does not support `while` loops",
          "To guarantee finite termination (`verified total`) and strictly bounded real-time interrupt (IRQ) latency",
          "Because `FixedRingBuf` only holds 32 bytes",
          "Because `MmioReadReg` can only be read 32 times"
        ],
        answerIndex: 1,
        explanation:
          "In *bare-metal* firmware, a FIFO continuously receiving bytes could stall an IRQ indefinitely; capping it at `32.times` guarantees termination (`total`) and deterministic latency."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 10: TESTING, FORMATTING, LSP, BENCHMARKS, AND PROFESSIONAL WORKFLOW
  // ===========================================================================
  {
    slug: "tooling-testing-lsp",
    part: "ecosistema",
    number: 10,
    title: "Testing, Formatting, LSP, Benchmarks, and Professional Workflow",
    shortTitle: "Testing, LSP & CI",
    level: "Intermediate",
    readMinutes: 13,
    cardSummary:
      "Master the integrated developer toolchain: native unit tests and micro-benchmarks, canonical 2-space formatting, zero-dependency LSP support, and a fail-fast CI/CD pipeline.",
    summary:
      "Complete guide to the professional Demantoid toolchain: native testing with `dm test` and `std.test` (`eq!`, `ne!`, `approx!`, `ok!`, `err!`, `BenchTimer`), canonical `dm fmt` formatter, UTF-16 `dm lsp` server and IDE extension, full CI/CD pipeline, and best-practices checklist.",
    badges: ["dm test", "dm fmt", "dm lsp", "CI/CD"],
    sections: [
      {
        id: "testing-std-test",
        title: "Native Testing with `dm test` and `std.test`",
        blocks: [
          {
            type: "concept",
            why: "Fragmented external test runners, formatters, and linters slow teams down and drift out of sync with compiler diagnostics and formal proofs.",
            when: "Use `dm test`, `dm fmt`, and `dm lsp` throughout daily development, and chain them with `dm verify`, `dm audit`, and `dm bench` in CI.",
            how: "A single `dm` binary runs AST-aware formatting, discovers `*_test.dm` files compiled natively via LLVM 23, serves zero-dependency UTF-16 LSP, and validates CI gates."
          },
          {
            type: "p",
            text: "`dm test` automatically discovers all `*_test.dm` files (recursively inside `tests/` or the given path, ignoring `target/`, `.git`, and `node_modules`), automatically enables `#[cfg(test)]`, supports `--filter <pattern>` to run specific subsets (exposing `DM_TEST_FILTER`), checks types/MVS, compiles them natively via LLVM 23 (defaulting to `-O1`), and runs each suite reporting timings while capturing `stdout`/`stderr` on assertion failures. You can also enable `#[cfg(test)]` during type checking with `dm check --test` and compile platform-specific code with `#[cfg(target_os = \"linux\")]`, `#[cfg(target_arch = \"x86_64\")]`, `all(...)`, `any(...)`, and `not(...)`."
          },
          {
            type: "p",
            text: "The `std.test` module (`std/test.dm`) provides 9 typed assertions and `BenchTimer` for high-precision micro-benchmarks on the monotonic clock:"
          },
          {
            type: "table",
            caption: "Complete API of `std.test` (`std/test.dm`)",
            headers: ["Function / Type", "Exact signature", "Failure behavior / Usage"],
            rows: [
              ["`test.eq!`", "`eq![T: Equatable + Printable](actual: T, expected: T)`", "Fails printing `expected` and `got` if `!actual.equals?(expected)`."],
              ["`test.ne!`", "`ne![T: Equatable + Printable](actual: T, unexpected: T)`", "Fails if `actual.equals?(unexpected)`."],
              ["`test.approx!`", "`approx!(actual: Float64, expected: Float64, eps: Float64)`", "Fails if `|actual - expected| > eps` or if `actual.nan?`."],
              ["`test.true!`", "`true!(cond: Bool, label: StrView)`", "Fails with the descriptive label if `!cond`."],
              ["`test.false!`", "`false!(cond: Bool, label: StrView)`", "Fails with the descriptive label if `cond`."],
              ["`test.ok!`", "`ok![T, E: Printable](res: Result[T, E]) -> T`", "Unwraps `Ok(v)` or fails printing `Err(e.to_s)`."],
              ["`test.err!`", "`err![T, E](res: Result[T, E]) -> E`", "Unwraps `Err(e)` or fails if given `Ok`."],
              ["`test.some!`", "`some![T](opt: Option[T]) -> T`", "Unwraps `Some(v)` or fails if given `None`."],
              ["`test.none!`", "`none![T](opt: Option[T])`", "Verifies that the `Option[T]` is `None` / `nil`."],
              ["`BenchTimer`", "`start(name, iters)`, `elapsed_ns`, `elapsed_ms`, `ns_per_op`, `report`", "Measures latency with `Clock.monotonic_ns` and prints `[BENCH] name: X ms (N iters, Y ns/op)`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "tests/math_suite_test.dm (verified with `dm test` and `dm fmt --check`)",
            code: "module MathSuiteTest\n\nimport std.test\nimport std.math\nimport std.math.decimal\nimport std.data.json\n\ndef parse_port(raw: StrView) -> Result[Int64, String]\n  if raw == \"8080\"\n    Ok(8080)\n  else\n    Err(\"unsupported port: #{raw}\")\n  end\nend\n\ndef main\n  # Equality, inequality, and floating-point epsilon assertions\n  test.eq!(math.gcd(48, 18), 6)\n  test.ne!(math.clamp_i64(150, 0, 100), 150)\n  test.approx!(math.sqrt(2.0), 1.41421356, 1.0e-6)\n  test.true!(math.is_prime?(97), \"97 must be prime\")\n  test.false!(math.is_prime?(98), \"98 is composite\")\n\n  # Result[T, E] and Option[T]\n  port = test.ok!(parse_port(\"8080\"))\n  test.eq!(port, 8080)\n  err_msg = test.err!(parse_port(\"9999\"))\n  test.true!(err_msg.contains?(\"9999\"), \"message includes port\")\n\n  opt_val = test.some!(Some(42))\n  test.eq!(opt_val, 42)\n  test.none!(None)\n\n  # Exact decimal arithmetic (no_alloc) and JSON\n  price  = decimal.parse(\"19.95\").unwrap\n  double = price.add(price)\n  test.true!(double.format.eq_str?(\"39.90\"), \"exact decimal sum\")\n  test.true!(json.valid?(\"{\\\"ok\\\":true}\"), \"valid JSON\")\n\n  # Built-in micro-benchmark with BenchTimer\n  timer = BenchTimer.start(\"gcd_10k\", 10_000)\n  10_000.times { |i| math.gcd(i + 48, 18) }\n  timer.report\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Real `dm test` output and `BenchTimer` execution",
            code: "$ dm test tests/math_suite_test.dm\nrunning 1 test file(s)\ntest tests/math_suite_test.dm ... ok (755ms)\n\ntest result: ok. 1 passed; 0 failed\n\n# Run directly with `dm run` to see the `[BENCH]` line on stdout\n$ dm run -O3 tests/math_suite_test.dm\n  [BENCH] gcd_10k: 0.000 ms (10000 iters, 0.0 ns/op)\n\n# Discover and run the whole project suite at `-O2`\n$ dm test -O2"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Trait bounds in `std.test`",
            text: "`test.eq!` and `test.ne!` require `Equatable + Printable`, and `test.ok!` requires `E: Printable` in order to print helpful diagnostics on failure. If you test a `Result[T, MyError]` whose error does not implement `Printable` yet, implement `Printable` or assert with `test.true!(res.ok?, \"...\")` / `res.unwrap`."
          }
        ]
      },
      {
        id: "formateador-dm-fmt",
        title: "Canonical Formatter (`dm fmt` and `dm fmt --check`)",
        blocks: [
          {
            type: "p",
            text: "`dm fmt` enforces a single official style across the entire Demantoid ecosystem: **canonical Ruby-style 2-space indentation**, ending formatting bikeshedding in code reviews."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**AST-aware:** distinguishes between `module Foo` file headers and `module Foo ... end` blocks, as well as abstract signatures in `trait`/`extern_spec` versus default methods with bodies.",
              "**Exact literal preservation:** keeps `#` comments, `#[repr(C)]` attributes, `r#\"...\"#` raw strings, and nested `\"#{...}\"` interpolations intact.",
              "**CI check mode (`--check`):** modifies no files; prints `OK   <path>` or `DIFF <path>` and returns a non-zero exit code if any file diverges."
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Local formatting and CI verification",
            code: "# Format in place (prints `FMT  <path>` for each modified file)\ndm fmt src/*.dm tests/*_test.dm\n\n# Verify in CI or pre-commit without modifying files\ndm fmt --check src/*.dm tests/*_test.dm\n# OK   src/main.dm\n# OK   tests/math_suite_test.dm"
          }
        ]
      },
      {
        id: "lsp-y-ide",
        title: "Language Server (`dm lsp`) and IDE Extension (`editors/demantoid-vscode/`)",
        blocks: [
          {
            type: "p",
            text: "The compiler ships with the `demantoid-lsp` crate, a **JSON-RPC 2.0 LSP server over `stdio` with zero external dependencies** (both the Rust backend and the `extension.js` IDE client run with zero `node_modules`). It includes a `LineIndex` converter from UTF-8 byte offsets to **UTF-16** code units per the LSP spec, so diagnostics, hover tooltips, and go-to-definition stay exact even in files with accented characters or emoji."
          },
          {
            type: "table",
            caption: "Built-in capabilities of `dm lsp` (v0.2.0)",
            headers: ["LSP capability", "Triggers / Events", "What it provides in the editor"],
            rows: [
              ["**Live diagnostics**", "`didOpen`, `didChange`, `didSave`, `didClose`", "Immediate lexer, parser, type, MVS, second-class view, and `no_alloc` errors."],
              ["**Rich hover**", "`textDocument/hover`", "Full signatures, inferred types, `verified`/`requires`/`ensures` contracts, and documentation."],
              ["**Autocompletion**", "`textDocument/completion` (triggers `.`, `@`, `:`)", "`@fields`, struct/trait methods, keywords, and the full catalog of `std.*` modules."],
              ["**Go-to-Definition**", "`textDocument/definition`", "Jumps to local definitions and directly into nested stdlib files (`std/<domain>/<mod>.dm`)."]
            ]
          },
          {
            type: "p",
            text: "The `editors/demantoid-vscode/` directory provides a ready-to-install VSIX package for **Antigravity IDE** and **VS Code**, featuring a TextMate grammar (distinct highlighting for verification and FFI clauses), 12 snippets (`def`, `vdef`, `struct`, `vstruct`, `trait`, `impl`, `implvia`, `extern`, `region`, `tscope`, `match`, `main`), and 4 built-in commands (`Run Current File`, `Verify Contracts`, `Audit TCB`, `Restart Language Server`):"
          },
          {
            type: "code",
            lang: "bash",
            title: "Installing the extension in Antigravity IDE / VS Code and rebuilding the VSIX",
            code: "# Install the prebuilt VSIX in Antigravity IDE or VS Code\nantigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\ncode        --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\n\n# (Optional) Repackage the VSIX after editing the extension (only needs python3, 0 npm)\ncd editors/demantoid-vscode && ./package_vsix.sh"
          },
          {
            type: "code",
            lang: "json",
            title: "Optional configuration in `.vscode/settings.json`",
            code: "{\n  \"demantoid.compilerPath\": \"${workspaceFolder}/target/release/dm\",\n  \"demantoid.enableLsp\": true\n}"
          }
        ]
      },
      {
        id: "benchmarks-y-perfilado",
        title: "Multi-Tier Benchmarks with `dm bench`, `#[cfg(bench)]`, and `--opt-report`",
        blocks: [
          {
            type: "p",
            text: "Use `BenchTimer` inside your tests when you want a quick regression check on a specific function, and **`dm bench`** when you want an apples-to-apples comparison across LLVM 23 optimization levels (`O0,O1,O2,O3,Ofast`), `--verified`, and `--cpu`. **`dm bench` automatically enables `#[cfg(bench)]`** so benchmark harnesses stay isolated from production binaries with **zero overhead** (disabled items and statements are pruned from the AST before type checking and LLVM IR generation)."
          },
          {
            type: "p",
            text: "When a file contains multiple benchmarks, tag each case with **`#[cfg(bench = \"name\")]`** and keep shared setup helpers under **`#[cfg(bench)]`**: running `dm bench file.dm` without a filter executes all benchmarks, while passing **`--name <name>`** (or `--filter <name>` / `--bench=<name>`) compiles and measures only that benchmark. You can also toggle benchmark mode in `dm check`, `dm build`, `dm run`, `dm verify`, and `dm audit` via `--bench` or `--bench=<name>`, and `dm lsp` automatically enables `#[cfg(bench)]` for `*_bench.dm` files."
          },
          {
            type: "code",
            lang: "demantoid",
            title: "Isolating and filtering benchmarks with `#[cfg(bench)]` and `#[cfg(bench = \"name\")]`",
            code: "module SortBench\n\n#[cfg(bench)]\ndef generate_data(n: Int64) -> Int64 = n * 2\n\n#[cfg(bench = \"sort\")]\ndef bench_sort -> Int64\n  generate_data(1000) + 1\nend\n\n#[cfg(bench = \"hash\")]\ndef bench_hash -> Int64\n  generate_data(1000) + 99\nend\n\n#[cfg(not(bench))]\ndef prod_mode -> Int64 = 0\n\ndef main -> Int64\n  #[cfg(not(bench))]\n  return prod_mode\n  #[cfg(bench = \"sort\")]\n  _s = bench_sort\n  #[cfg(bench = \"hash\")]\n  _h = bench_hash\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Multi-tier benchmarking and named selection with `dm bench`",
            code: "# Compare O0, O1, O2, O3, and Ofast with 5 runs each + pass report\ndm bench --verified --levels O0,O1,O2,O3,Ofast --runs 5 --opt-report \\\n  programs/17_stdlib_benchmarks.dm\n\n# Run only the `sort` benchmark (`hash` is pruned before LLVM codegen)\ndm bench sort_bench.dm --name sort --levels O2,O3,Ofast --runs 5\n\n# Check or run a single named benchmark with `dm check` / `dm run`\ndm check --bench=sort sort_bench.dm\ndm run --bench=sort sort_bench.dm\n\n# Measure SIMD and auto-parallelization on the local CPU with a custom threshold\ndm bench --levels O2,O3,Ofast --runs 5 --par-threshold 2048 \\\n  programs/20_optimizer_simd_parallel_bench.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Zero production overhead and boolean composition",
            text: "`#[cfg(bench)]` and `#[cfg(bench = \"name\")]` support full boolean predicates (`not(bench)`, `any(bench = \"sort\", bench = \"hash\")`, `all(bench, target_arch = \"x86_64\")`). In normal builds (`dm build` / `dm run` without `--bench`), zero benchmark symbols, branches, or `extern_spec` link libraries reach LLVM IR."
          }
        ]
      },
      {
        id: "pipeline-cicd",
        title: "Production-Ready CI/CD Pipeline",
        blocks: [
          {
            type: "p",
            text: "A professional Demantoid pipeline chains guarantees from cheapest to most expensive (*fail-fast*): style (`dm fmt --check`) → types/MVS (`dm check`) → mathematical proofs and anti-*spec-gaming* lock (`dm verify --check-lock`) → TCB policy (`dm audit --json`) → native tests (`dm test`) → final verified binary (`dm build --verified -O3 --opt-report`)."
          },
          {
            type: "code",
            lang: "bash",
            title: "scripts/ci_gate.sh — Production-ready pipeline (local or GitHub Actions)",
            code: "#!/usr/bin/env bash\nset -euo pipefail\n\nmkdir -p artifacts/certs dist\n\n# 1. Canonical 2-space style\ndm fmt --check src/*.dm tests/*_test.dm\n\n# 2. Type, MVS, view, trait, and `no_alloc` checking\ndm check src/*.dm\n\n# 3. Formal verification + anti-spec-gaming `specs.lock` + VIR certificates\ndm verify src/core_ledger.dm \\\n  --check-lock specs/core_ledger.lock \\\n  --emit-cert artifacts/certs\n\n# 4. JSON TCB audit: forbid `trusted` blocks missing `reason:` (<unspecified>)\ndm audit src/main.dm --json > artifacts/tcb.json\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' artifacts/tcb.json\n\n# 5. Native test suite (`*_test.dm`)\ndm test tests/ -O2\n\n# 6. Production binary: formal proofs + LLVM -O3 + full LTO + report\ndm build --verified -O3 --lto full --opt-report src/main.dm -o dist/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Deliberately generating or updating `specs.lock`",
            text: "Whenever you intentionally change a contract or add a code-reviewed `extern_spec`/`trusted` entry, regenerate the lockfile with `dm verify src/core_ledger.dm --lock-specs specs/core_ledger.lock` and commit the updated file alongside the change."
          }
        ]
      },
      {
        id: "checklist-buenas-practicas",
        title: "Decision Guide and Best-Practices Checklist",
        blocks: [
          {
            type: "p",
            text: "Use this decision matrix to design clean, fast, and easily verifiable Demantoid systems:"
          },
          {
            type: "table",
            caption: "When to choose each mechanism in Demantoid",
            headers: ["Design decision", "Recommendation", "Why"],
            rows: [
              ["`verified total def` vs regular `def`", "Put arithmetic, index, bitmask, parser, and financial cores in `verified total def`; keep I/O, networking, dynamic strings, and floats in `def`.", "The native verifier solves LIA/GMI, arrays, and bitwise in milliseconds and feeds `@llvm.assume` + `willreturn`."],
              ["Enabling `no_alloc`", "Firmware, kernels, IRQ handlers, packet parsers, and strict-latency *hot paths*.", "Rejects heap at compile time, emits `nofree` in LLVM, and pairs directly with `std.core.*` and `std.math.decimal`."],
              ["Generics vs `enum via variants` vs `any Trait`", "1) `[T: Trait]` generics by default; 2) `enum ... via variants` for closed sets; 3) `any Trait` only for open plugin surfaces.", "Generics and `enum` have 0 vtable and 0 boxing; `any Trait` pays dynamic dispatch only where genuinely needed."],
              ["Keeping the TCB minimal", "Wrap every C handle in an RAII struct with `impl Drop` and 1–3 line `trusted(reason: \"...\")` blocks.", "Shrinks human-auditable code and keeps the `specs.lock` fingerprint stable."],
              ["Debugging `dm verify` counterexamples", "Read `goal:` and `counterexample:`, check edge cases (`Int64::MIN / -1`, `0...i` vs `0..i`), avoid nonlinear `%`, and inspect `--emit-cert`.", "Concrete counterexamples pinpoint the exact input that breaks the mathematical property."]
            ]
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Prefer `StrView` and `Bytes` for read-only parameters:** avoid unnecessary `String` clones (and remember `String` auto-coerces to `StrView` and `Map[String, V]` accepts `StrView` keys directly); use `String` in structs that own the data or under `mut` for COW+SSO string building.",
              "**Use module-qualified calls with `std/`:** `json.parse(...)`, `math.gcd(...)`, `decimal.parse(...)`, `ffi.from_cstr(...)` keep every symbol's origin explicit.",
              "**Remember Ruby-style ranges everywhere:** `0...n` is half-open `[0, n)` (mandatory in `forall k in 0...i:`), whereas `1..n` and `1..=n` are inclusive `[1, n]`.",
              "**Invert bits with XOR masks, never `~`:** write `x ^ 0xFFFFFFFF_u32` or use `std.core.bits`.",
              "**Apply “Parse, Don't Validate” at boundaries:** convert raw input into refined types (`PositiveU64`, `BasisPoints`) once on system entry.",
              "**Use `Pool[T]` + `Handle[T]` for graphs and parent-pointer trees:** zero cycles, zero `<'a>`, and O(1) deletion with generational detection.",
              "**Automate the entire workflow in CI:** `dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm audit --json` → `dm test` → `dm build --verified -O3 --opt-report`."
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Next step: explore the Standard Library and CLI Reference",
            text: "Now that you master the core language, formal verification, C FFI, and CI/CD, continue to [Chapter 11: Vendor-Neutral GPU Compute, FP8/FP4 & LLM Primitives](#guide/gpu-ml-computo), or explore the interactive browser for all [**65 `std/` modules**](#stdlib) and the [**CLI & LLVM Optimizer Reference**](#cli)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which file pattern does `dm test` automatically discover, and at what optimization level does it compile by default?",
        options: [
          "`test_*.dm` at `-O3`",
          "`*_test.dm` at `-O1` (configurable with `-O0..-O3`, `-Os`, `-Oz`, `-Ofast`)",
          "`*.spec.dm` at `-O0`",
          "Any `.dm` inside `src/` at `-O2`"
        ],
        answerIndex: 1,
        explanation:
          "`dm test` recursively discovers files ending in `_test.dm` (prioritizing `tests/`) and compiles them natively via LLVM at `-O1` by default."
      },
      {
        question: "What additional condition does `test.approx!(actual, expected, eps)` check besides `|actual - expected| > eps`?",
        options: [
          "It rejects negative numbers",
          "It automatically detects and fails on `NaN` values (`actual.nan?`)",
          "It converts both values to `Int64`",
          "It only accepts `eps == 0.0`"
        ],
        answerIndex: 1,
        explanation:
          "In IEEE 754, `NaN > eps` evaluates to `false`; therefore `std/test.dm` explicitly checks `if diff > eps || actual.nan?` to prevent false positives."
      },
      {
        question: "Why does `dm lsp` translate internal UTF-8 offsets to UTF-16 positions (`LineIndex`)?",
        options: [
          "Because Demantoid stores all `.dm` files in UTF-16",
          "Because the LSP protocol defines columns (`character`) in UTF-16 code units, guaranteeing accuracy with accented characters and emoji",
          "To save memory in `no_alloc` mode",
          "It is only used on Windows"
        ],
        answerIndex: 1,
        explanation:
          "LSP's JSON-RPC 2.0 specification measures column positions in UTF-16 code units; `demantoid-lsp` performs the exact conversion so underlines and hover match in every editor."
      },
      {
        question: "What is the recommended *fail-fast* sequence in a professional Demantoid CI/CD pipeline?",
        options: [
          "`dm build -O0` → `dm fmt`",
          "`dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm audit --json` → `dm test` → `dm build --verified -O3`",
          "Only `dm run src/main.dm`",
          "`dm parse` → `dm lsp`"
        ],
        answerIndex: 1,
        explanation:
          "This order validates formatting and types in milliseconds first, enforces mathematical proofs and `specs.lock` integrity, audits the TCB boundary, runs native tests, and finally emits the optimized binary."
      }
    ]
  },

  // ===========================================================================
  // CHAPTER 11: VENDOR-NEUTRAL GPU COMPUTE, FP8/FP4, AND LLM PRIMITIVES
  // ===========================================================================
  {
    slug: "gpu-ml-computo",
    part: "ecosistema",
    number: 11,
    title: "Vendor-Neutral GPU Compute, FP8/FP4, and LLM Primitives",
    shortTitle: "GPU Compute & ML",
    level: "Advanced",
    readMinutes: 16,
    cardSummary:
      "Write single-source GPU kernels compiling directly to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and CPU fallback with zero vendor SDKs, verified VRAM bounds, FP8/FP4, and LLM primitives.",
    summary:
      "First-class, 100% vendor-neutral GPU programming in Demantoid: single-source LLVM 23 compilation to NVIDIA PTX, AMD AMDGCN, Intel SPIR-V, and host CPU fallback with zero CUDA/ROCm/oneAPI SDKs required at compile time; formally verified VRAM bounds (`verified gpu kernel def`); capability-based `dispatch gpu`; OCP sub-byte floats (`Float8E4M3`, `Float8E5M2`, `Float4E2M1`, `Float4x2`); and high-level LLM blocks in `std.ml`.",
    badges: ["GPU", "PTX / AMDGCN / SPIR-V", "FP8 / FP4", "std.ml"],
    sections: [
      {
        id: "gpu-arquitectura-neutral",
        title: "Single-Source, Zero-SDK, 100% Vendor-Neutral GPU Compilation",
        blocks: [
          {
            type: "concept",
            why: "Traditional GPU code locks teams into vendor-specific dialects (CUDA, HIP, SYCL), gigabytes of compile-time SDKs, and silent out-of-bounds VRAM corruption.",
            when: "Write `verified gpu kernel def` for custom parallel kernels, or call `std.ml` directly for verified transformer activations, norms, matmul, and FP8/FP4 quantization.",
            how: "LLVM 23 compiles one `.dm` kernel directly to PTX, AMDGCN, SPIR-V, and a host CPU fallback while `dm verify` proves `GpuBoundsSafe` and `demantoid-rt` loads drivers via `dlopen`."
          },
          {
            type: "p",
            text: "Traditionally, GPU programming locks your codebase into a single vendor's language and gigabytes of proprietary toolchains: CUDA (`nvcc`) for NVIDIA, HIP (`hipcc`) for AMD, or SYCL (`icpx`) for Intel. Demantoid eliminates vendor lock-in at the language and compiler level."
          },
          {
            type: "p",
            text: "When you write a single `gpu kernel def` in `.dm`, the compiler lowers it to LLVM 23 Intermediate Representation (IR) and emits device code for **every major GPU architecture directly from LLVM**, plus an automatic host CPU fallback thunk — **with zero vendor SDKs installed on your machine**:"
          },
          {
            type: "table",
            caption: "Targets emitted automatically from a single `gpu kernel def` (zero compile-time vendor SDKs)",
            headers: ["Target Backend", "LLVM 23 Triple", "Runtime Library (`dlopen`)", "Compile-Time SDK Needed"],
            rows: [
              ["NVIDIA GPUs", "`nvptx64-nvidia-cuda` (PTX)", "`libcuda.so.1`", "**None** (no `nvcc` / CUDA Toolkit)"],
              ["AMD GPUs", "`amdgcn-amd-amdhsa` (AMDGCN)", "`libamdhip64.so`", "**None** (no `hipcc` / ROCm SDK)"],
              ["Intel GPUs", "`spirv64-unknown-unknown` (SPIR-V)", "`libze_loader.so.1`", "**None** (no `icpx` / oneAPI)"],
              ["CPU Fallback / CI", "Host native (`x86_64` / `arm64`)", "Built-in `demantoid-rt`", "**None** (runs anywhere, including CI)"]
            ]
          },
          {
            type: "p",
            text: "At runtime, the pure-Rust Hardware Abstraction Layer (`demantoid-rt`) probes for the user's installed GPU driver via `dlopen`. If a GPU driver is present, your compiled binary runs natively on that GPU; if no GPU is installed (or when you set `DEMANTOID_GPU_BACKEND=cpu` in CI), the exact same binary transparently executes the host CPU fallback."
          },
          {
            type: "callout",
            kind: "info",
            title: "Self-contained device math (zero `libdevice` / OCML)",
            text: "Transcendentals like `.exp` and `.tanh` inside `gpu kernel def` compile to self-contained IEEE-754 polynomial approximations in LLVM IR. Kernels compile cleanly to PTX, AMDGCN, and SPIR-V without external device bitcode libraries."
          }
        ]
      },
      {
        id: "gpu-kernels-buffers",
        title: "Writing & Launching Kernels (`gpu kernel def`, `GpuSlice`, `GpuBufF32`)",
        blocks: [
          {
            type: "p",
            text: "GPU kernels are regular Demantoid functions decorated with `gpu kernel def` (and optionally `verified`). Inside any `gpu` function, **`no_alloc` is enforced automatically** so host heap allocations can never leak into device code. Device buffers are typed with `GpuSlice[T]` on the device side and managed via RAII structs (`GpuBufF32`, `GpuBufI32` with `impl Drop`) on the host side — freeing VRAM deterministically with zero leaks:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Verified vendor-neutral SwiGLU kernel + RAII VRAM buffers",
            code: "import std.gpu\n\nverified gpu kernel def swiglu_kernel(\n  gate: GpuSlice[Float32],\n  up: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && gate.len == n && up.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n\n  fast_math do\n    g = gate[i]\n    silu_g = g / (1.0_f32 + (-g).exp)\n    out[i] = silu_g * up[i]\n  end\nend\n\ndef main -> Int64\n  d_gate = GpuBufF32.from_array([1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32])\n  d_up   = GpuBufF32.from_array([2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32])\n  d_out  = GpuBufF32.zeros(4)\n\n  Gpu.launch(swiglu_kernel, 4, d_gate, d_up, d_out, 4)\n  res = d_out.to_array\n  puts \"backend=#{gpu.backend_name} device=#{gpu.device_name} out[0]=#{res[0]}\"\n  0\nend  # d_gate, d_up, d_out free VRAM automatically via Drop"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Device coordinates (`gpu.*`):** `gpu.id` (global 1D thread index, `gpu.id_x`), `gpu.id_y`, `gpu.id_z`, `gpu.local_id`, `gpu.group_id`, `gpu.group_size`, `gpu.grid_size`, `gpu.lane_id`, `gpu.subgroup_size`, and `gpu.barrier!` for workgroup synchronization.",
              "**Scoped `fast_math do ... end`:** opts specific math expressions into LLVM fast-math FMA/reciprocal contraction without sacrificing IEEE-754 precision across the rest of the program.",
              "**Zero-copy RAII VRAM (`GpuBufF32` / `GpuBufI32`):** created via `.zeros(n)` or `.from_array(arr)`, copied back with `.to_array`, and automatically released when leaving scope."
            ]
          }
        ]
      },
      {
        id: "gpu-verificacion-vram",
        title: "Formal Verification of GPU Memory Bounds (`GpuBoundsSafe`)",
        blocks: [
          {
            type: "p",
            text: "Out-of-bounds VRAM accesses on GPUs silently corrupt adjacent tensors or crash drivers with cryptic illegal-address errors. In Demantoid, marking a kernel `verified gpu kernel def` runs the native pure-Rust verifier (`dm verify`) over every `GpuSlice` index before a single instruction reaches the GPU."
          },
          {
            type: "p",
            text: "The verifier injects symbolic hardware coordinate axioms (`0 <= gpu.id`, `0 <= gpu.local_id < gpu.group_size`, `0 <= gpu.lane_id < gpu.subgroup_size`) and proves a `GpuBoundsSafe` obligation (`0 <= idx && idx < slice.len`) for every device read and write — including accesses nested inside `fast_math do` blocks:"
          },
          {
            type: "compare",
            leftTitle: "Rejected by `dm verify` (missing bounds guard)",
            leftLang: "dm",
            leftCode: "verified gpu kernel def bad_scale(\n  x: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && out.len == n\n\n  i = gpu.id\n  # BUG: forgot `return if i >= n`!\n  # When grid_size > n, thread i reads out of bounds:\n  out[i] = x[i] * 2.0_f32\nend\n# ✗ dm verify fails with counterexample: n = 0, i = 0",
            rightTitle: "Proved by `dm verify` (`GpuBoundsSafe` PASS)",
            rightLang: "dm",
            rightCode: "verified gpu kernel def safe_scale(\n  x: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n  # Verifier knows: 0 <= i < n == x.len == out.len\n  out[i] = x[i] * 2.0_f32\nend\n# ✓ dm verify proves 100% of VRAM bounds statically"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Proven across the entire `std.ml` kernel suite",
            text: "All **27 theorems** in `std/ml.dm` and all **4 theorems** in `std/gpu.dm` (including `grid_1d_for_256` and `gqa_kv_head`) are mathematically proved by `dm verify` with zero external SMT solvers."
          }
        ]
      },
      {
        id: "gpu-dispatch-capacidades",
        title: "Capability-Based `dispatch gpu` (Zero Vendor Names)",
        blocks: [
          {
            type: "p",
            text: "Different GPUs support different hardware accelerators (matrix/tensor units, BF16, FP8, FP4, subgroup shuffles). Instead of writing fragile `#ifdef CUDA` or vendor branches, Demantoid provides **`dispatch gpu`** — which selects an implementation strictly by **hardware capability**, mirroring `dispatch cpu`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Vendor-neutral capability dispatch across NVIDIA, AMD, Intel, and CPU",
            code: "def select_matmul_tier -> Int64\n  dispatch gpu\n  when cap(\"matrix_fp8\")\n    # Runs on NVIDIA Ada/Hopper/Blackwell, AMD CDNA3/RDNA4, Intel Xe2+\n    3\n  when cap(\"matrix_bf16\")\n    # Runs on Ampere+, CDNA/RDNA3+, Intel Xe-HPG/HPC\n    2\n  when cap(\"subgroup_shuffle\")\n    1\n  else\n    0\n  end\nend"
          },
          {
            type: "table",
            caption: "Canonical vendor-neutral GPU capability names (`dispatch gpu` and `gpu.has_capability?(cap: StrView)`)",
            headers: ["Capability", "Hardware Meaning", "Cross-Vendor Mapping"],
            rows: [
              ["`\"fp16\"` / `\"bf16\"`", "Native 16-bit floating-point ALU", "NVIDIA Volta+/Ampere+, AMD RDNA/CDNA, Intel Xe"],
              ["`\"fp8\"` / `\"fp4\"`", "Hardware FP8 (E4M3/E5M2) / FP4 (E2M1)", "NVIDIA Ada/Hopper/Blackwell, AMD CDNA3+/RDNA4, Intel Xe2+"],
              ["`\"matrix_fp16\"` / `\"matrix_bf16\"`", "Matrix-multiply engines (FP16/BF16)", "Tensor Cores / Matrix Cores (MFMA/WMMA) / XMX"],
              ["`\"matrix_fp8\"` / `\"matrix_fp4\"`", "Sub-byte matrix-multiply engines", "4th/5th-gen Tensor Cores, CDNA3/4 MFMA, Xe2 XMX"],
              ["`\"subgroup_shuffle\"`", "Lane-to-lane register exchange", "CUDA warp shuffle / ROCm DPP-ds_bpermute / SPIR-V SubgroupShuffle"],
              ["`\"subgroup_reduce\"`", "Hardware warp/wavefront reductions", "Warp reduce / Wave reduce / Subgroup arithmetic"],
              ["`\"shared_mem\"`", "Fast workgroup-local scratchpad", "Shared memory / LDS / SLM"],
              ["`\"atomic_f32\"` / `\"async_copy\"`", "FP32 atomics & async global→local copy", "Global FP32 atomicAdd & TMA / async DMA"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Vendor names are a compile-time error",
            text: "Writing `when cap(\"cuda\")`, `when cap(\"rocm\")`, `when cap(\"nvidia\")`, `when cap(\"amd\")`, or `when cap(\"intel\")` is **rejected by `dm check`**. Capabilities guarantee your code stays portable to any current or future GPU that implements the feature."
          }
        ]
      },
      {
        id: "gpu-fp8-fp4",
        title: "First-Class OCP Sub-Byte Floats (`FP8` and `FP4`)",
        blocks: [
          {
            type: "p",
            text: "Modern LLM inference and quantization rely heavily on 8-bit and 4-bit floating-point formats to cut VRAM bandwidth by 4× to 8× compared to `Float32`. Demantoid implements the **OCP Microscaling (MX) / FP8** specifications as first-class primitive types with exact IEEE-style round-to-nearest-even codecs in `demantoid-rt`:"
          },
          {
            type: "table",
            caption: "Sub-byte floating-point types in Demantoid",
            headers: ["Type (Aliases)", "Layout", "Storage", "Dynamic Range", "Primary Use"],
            rows: [
              ["`Float8E4M3` (`F8E4M3`, `FP8`)", "1 sign · 4 exp · 3 mantissa", "1 byte (`i8`)", "±448 (finite-only, NaN at `0x7F`/`0xFF`)", "LLM weights & forward activations"],
              ["`Float8E5M2` (`F8E5M2`)", "1 sign · 5 exp · 2 mantissa", "1 byte (`i8`)", "±57,344 (IEEE Inf + NaN)", "Backprop gradients & wide range"],
              ["`Float4E2M1` (`F4E2M1`, `FP4`)", "1 sign · 2 exp · 1 mantissa", "1 byte scalar (4-bit value)", "±6.0 (16 discrete values)", "Ultra-compact MXFP4/NVFP4 weights"],
              ["`Float4x2` (`FP4x2`)", "2 × `Float4E2M1` nibbles", "1 byte packed (2 weights/B)", "2 × ±6.0 per byte", "2× VRAM compression for LLM weights"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "FP8 / FP4 literals, conversions, and packed `Float4x2` weights",
            code: "import std.gpu\n\ndef demo_low_precision\n  w8 = 1.5_f8          # Float8E4M3 (alias FP8)\n  g8 = 128.0_f8e5m2    # Float8E5M2\n  w4 = 3.0_f4          # Float4E2M1 (alias FP4)\n\n  # Pack two FP4 weights into a single byte (Float4x2):\n  packed = gpu.pack_fp4x2(1.5_f32, -4.0_f32)\n  lo = gpu.unpack_fp4x2_lo(packed)  # 1.5\n  hi = gpu.unpack_fp4x2_hi(packed)  # -4.0\n  puts \"w8=#{w8.to_f32} g8=#{g8.to_f32} w4=#{w4.to_f32} pair=(#{lo}, #{hi})\"\nend"
          }
        ]
      },
      {
        id: "gpu-std-ml",
        title: "Simple, Obvious LLM Building Blocks (`std.ml`)",
        blocks: [
          {
            type: "p",
            text: "Following Demantoid's philosophy — *if you want X, you call X* — `std.ml` wraps formally verified GPU kernels behind a direct, zero-boilerplate API. You can call `ml.swiglu`, `ml.rms_norm`, `ml.matmul`, `ml.softmax`, `ml.rope_apply!`, or `ml.adamw_step!` directly on regular arrays without manually managing grids or pointers:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Complete LLM transformer building blocks in `examples/gpu_llm_demo.dm`",
            code: "import std.gpu\nimport std.ml\n\ndef main -> Int64\n  # 1. Activations (SiLU, GELU, ReLU², SwiGLU, GeGLU, Gemma softcap)\n  gate = [1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32]\n  up   = [2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32]\n  ffn  = ml.swiglu(gate, up)\n  cap  = ml.softcap([10.0_f32, -10.0_f32], 30.0_f32)\n\n  # 2. RMSNorm, Matrix Multiply, Softmax & Rotary Embeddings (RoPE)\n  normed = ml.rms_norm([3.0_f32, 4.0_f32], [1.0_f32, 1.0_f32])\n  mm     = ml.matmul([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32], [5.0_f32, 6.0_f32, 7.0_f32, 8.0_f32], 2, 2, 2)\n  probs  = ml.softmax([1.0_f32, 2.0_f32, 3.0_f32])\n\n  # 3. Grouped-Query Attention (GQA) verified head mapping + FP4x2 quantization\n  kv_head = ml.gqa_kv_head(5, 8, 2)\n  q4      = ml.quantize_fp4x2([1.5_f32, -4.0_f32, 0.5_f32, 6.0_f32])\n  deq4    = ml.dequantize_fp4x2(q4)\n\n  puts \"backend=#{gpu.backend_name} ffn[0]=#{ffn[0]} mm[0]=#{mm[0]} top=#{ml.argmax(probs)} kv=#{kv_head} deq4=#{deq4[1]}\"\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Verify every kernel and run on live GPU or deterministic CPU fallback",
            code: "# 1. Prove all GPU bounds & invariants mathematically (0 external solvers)\ndm verify examples/gpu_llm_demo.dm\n\n# 2. Run on your machine's NVIDIA / AMD / Intel GPU automatically\ndm run --verified examples/gpu_llm_demo.dm\n\n# 3. Run the exact same binary on CPU in CI (zero GPU hardware needed)\nDEMANTOID_GPU_BACKEND=cpu dm run --verified examples/gpu_llm_demo.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Dive deeper into the Standard Library",
            text: "Inspect every function signature and copyable example in [**`std.gpu`**](#stdlib/std.gpu) and [**`std.ml`**](#stdlib/std.ml), or read the full hardware mapping reference in `docs/gpu.md`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "Which vendor SDKs must be installed on your machine to compile a Demantoid `gpu kernel def` for NVIDIA, AMD, and Intel GPUs?",
        options: [
          "CUDA Toolkit (`nvcc`), ROCm (`hipcc`), and Intel oneAPI (`icpx`)",
          "None — LLVM 23 emits PTX, AMDGCN, SPIR-V, and a CPU fallback directly, and `demantoid-rt` loads the user's driver via `dlopen` at runtime",
          "Only CUDA Toolkit (`nvcc`)",
          "Docker with an NVIDIA runtime container"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid lowers `gpu kernel def` straight to LLVM 23 device IR (`nvptx64`, `amdgcn`, `spirv64`) plus a host CPU thunk, requiring zero vendor SDKs at compile time."
      },
      {
        question: "What happens if you write `dispatch gpu when cap(\"cuda\")` in Demantoid?",
        options: [
          "It compiles and runs only on NVIDIA GPUs",
          "`dm check` rejects it at compile time because `dispatch gpu` strictly enforces vendor-neutral hardware capabilities like `\"matrix_fp8\"` or `\"subgroup_shuffle\"`",
          "It falls back silently to CPU",
          "It requires a `trusted` block"
        ],
        answerIndex: 1,
        explanation:
          "To prevent vendor lock-in, the typechecker rejects vendor names (`cuda`, `rocm`, `nvidia`, `amd`, `intel`) and only allows canonical hardware capabilities."
      },
      {
        question: "How does `dm verify` protect `verified gpu kernel def` functions against out-of-bounds VRAM corruption?",
        options: [
          "It inserts a garbage collector on the GPU",
          "It models symbolic GPU coordinates (`0 <= gpu.id`, etc.) and mathematically proves a `GpuBoundsSafe` obligation (`0 <= idx < slice.len`) for every `GpuSlice` access before compilation",
          "It disables bounds checks completely",
          "It only checks array bounds at runtime on the CPU"
        ],
        answerIndex: 1,
        explanation:
          "The native verifier checks every `GpuSlice` index symbolically and rejects kernels that omit guards like `return if i >= n` with a concrete counterexample."
      },
      {
        question: "How many `Float4E2M1` (FP4) weights fit inside a single byte using Demantoid's `Float4x2` type?",
        options: [
          "1 weight per byte",
          "2 weights per byte (low and high 4-bit nibbles), giving 8× VRAM savings over `Float32`",
          "4 weights per byte",
          "8 weights per byte"
        ],
        answerIndex: 1,
        explanation:
          "`Float4x2` packs two 4-bit OCP E2M1 floating-point values into 1 byte (`gpu.pack_fp4x2` / `ml.quantize_fp4x2`), cutting weight memory by 8× compared to 32-bit `Float32`."
      }
    ]
  }
];
