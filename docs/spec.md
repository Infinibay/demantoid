# Formal Specification of the **Demantoid** Language (v0.2 / Pre-v1.0)

> **Status:** Active specification of the Demantoid compiler (Rust frontend + MIR/AST optimizer + LLVM 23 backend + native pure-Rust formal verifier + LSP).
> **Supported targets:** `x86_64` (AMD64), `arm64` (`aarch64`), `x86` (i686), `arm32` (ARMv7), `riscv64`, `wasm32`.
> **Operating systems (`--os` / `#[cfg(target_os = "...")]`):** `linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`.

---

## 1. Philosophy and Design Principles

1. **Ruby readability + TypeScript ergonomics:** `def ... end` blocks (and short form `= expr`), `@field` for `struct` state access, `"#{expr}"` interpolation, raw strings `r"..."`/`r#"..."#`, bidirectional numeric literal inference, `if Some(x) = expr` / `while Some(x) = expr` pattern binding, `name?` predicates, explicit `name!` mutation, zero-GC inlined blocks `do |x| ... end` / `{ it * 2 }` / `&:method`, scoped read-only lambda captures (`arr.filter(|x| x > threshold)`), `#[derive(Serialize, Deserialize)]`, default parameters, `Option[T]` narrowing, `cfg with { ... }`, `{ a, b } = s`, `[...a, ...b]`, and `|>`.
2. **Deterministic memory without GC or `<'a>`:** 5-layer *Mutable Value Semantics* (MVS) + deterministic RAII (`impl Drop` LIFO):
   - Layer 1: `struct` owns its fields (no stored borrowed references), immutable borrow by default, exclusive `mut`, `take` to transfer ownership, `uses(@field)` for partial borrows.
   - Layer 2: 2nd-class views (`StrView`, `Bytes`/`Slice[T]`, `view struct`, `view def`) that live exclusively on the stack/in registers and never escape into a regular `struct`.
   - Layer 3: typed lexical regions (`region do |arena|`) as explicit capabilities for phase-scoped string arena memory (`arena.alloc_string`, `arena.used`).
   - Layer 4: dynamic lifetimes via `Pool[T]` + `Handle[T]` (8-byte generational handles) and `Shared[T]` (immutable acyclic ARC — typechecked, codegen/runtime on roadmap).
   - Layer 5: structured dual-executor concurrency (`task_scope do |s| ... s.spawn { ... } ... end` for CPU threads + `io_scope do |s| ... end` for I/O tasks, safe even inside `while`/`for` loops), `async def` returning `Task[T]` (`.await`/`.wait`/`.join`), `s.spawn(take x)`, `Locked[T].lock!` (no `Clone` bound), and detached tasks (`spawn_detached`).
3. **High-performance ergonomic text (2 core string types):** clean separation between **`String`** (owned, 24B/12B, 4-state tagged: 23B/11B inline SSO + `.rodata` Static + ARC Heap + Region + free `\0` terminator, mutable under `mut` via COW + inline SSO with `String.new`/`String.with_capacity(n)`/`<<`/`push!`/`push_str!`/`push_byte!`/`push_char!`/`clear!`/`reserve!`/`truncate!`, and O(1) ARC `.clone`) and **`StrView`** (16B/8B `Copy` 2nd-class borrowed view with automatic coercion from `String` and literals, unified `extend StrView` methods auto-dispatched on `String`, and heterogeneous `Map[String, V]` lookup), plus **`ffi.CStr`** (`std.os.ffi`) strictly for C FFI pointers (`String.as_cstr -> ffi.CStr`). **67 standard library modules** span 11 hierarchical domains + 3 root modules, including pure-Demantoid `std.crypto.tls` and `std.crypto.x509`.
4. **Composition without inheritance:** `trait` + `impl` (including default methods with `yield` such as `Enumerable[T]` and impls on primitive types), monomorphized static polymorphism by default (`x: Drawable`), explicit dynamic dispatch (`any Drawable`), closed sum types (`enum ... via variants`), delegation (`impl T for S via @field`, `delegate :m to: @field`), and lexical extensions (`extend`).
5. **First-class modern x86_64 and ARM64 hardware:** 128-bit integers (`Int128`/`UInt128`) + double-width arithmetic (`widening_mul`, `carrying_add`, `borrowing_sub`, `div_rem_u64`), half-precision floats (`Float16`/`BFloat16`), native SIMD (`Vec[T, N]` and aliases `u8x16`..`f64x4`), `saturating do ... end` blocks, dynamic CPU dispatch (`dispatch cpu`, `#[target_feature]`, `#[multiversion]`), explicit alignment (`#[repr(C, align(N))]`), 128-bit atomics (`Atomic.*_u128` / `AtomicU128` → `CMPXCHG16B`/`CASP`), bit iteration (`for bit in mask.ones` → `TZCNT`+`BLSR`), hardware bit-ops (`rotl`/`rotr`/`bit_reverse`/`pext`/`pdep`/`clmul`), CPU/cache primitives (`Cpu.*`, `Mem.prefetch_*`/`stream_store_*`/`stream_copy!`), and crypto/CRC acceleration (`CryptoHw.*`).
6. **Native formal verification in pure Rust (0 external dependencies):** `requires` / `ensures` / `invariant` / `decreases` contracts and inline `where` refinements, `verified` / `total` / `pure` modifiers, mathematical `spec def` functions, `proof { ... }` blocks, `trusted(reason: "...")` boundary, and `extern_spec`, built on a pure functional **VIR** (exact LIA solver + GMI cuts + bitwise reasoning + 8..128-bit integers + MVS + concrete counterexamples + `specs.lock`).

---

## 2. Lexical Structure

### 2.1 Comments and Statement Terminators
- Line comments: `#` through end of line (`\n`).
- Statement terminators: newline (`\n`) or `;`.
- Newlines are automatically ignored inside `(...)`, `[...]`, and after infix operators or `,`, `->`, `=`, `|`, `:`.

### 2.2 Reserved and Contextual Keywords
```text
# Reserved
module   no_alloc  import   using    end      def      pub      struct   view
enum     trait     impl     for      via      delegate to       extend
const    type      where    mut      take     uses     any      self
Self     if        elsif    else     then     unless   while    match
case     when      return   break    next     do       try      or
defer    region    yield    with     as       not      in
verified total     pure     spec     trusted  extern_spec
requires ensures   invariant decreases proof  old      forall
true     false     nil

# Contextual (remain valid identifiers outside their syntactic forms)
saturating (in `saturating do ... end`)
dispatch   (in `dispatch cpu when ... else ... end` and `dispatch gpu ...`)
cpu / gpu  (after `dispatch` or `gpu kernel def`)
task_scope (in `task_scope do |s| ... end`)
io_scope   (in `io_scope do |s| ... end`)
async      (in `async def ...`)
```

### 2.3 Identifiers, Suffixes, and Sigils
- **Regular identifier:** `[a-z_][a-zA-Z0-9_]*` with optional `?` suffix (boolean predicate) or `!` suffix (in-place mutation).
  - *Non-collision rule:* `?` as a suffix is part of the method name (`empty?`, `has_feature?`). Error propagation on `Result` always uses the `try` prefix (never a trailing `?`). `Option[T]` uses `T?` in type position and `?.` / `&.` / `??` / `??=` in expressions.
- **Type / Constant identifier:** `[A-Z][a-zA-Z0-9_]*` (plus lowercase SIMD aliases `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4`).
- **Instance field access:** `@ident` (valid only inside `impl` blocks and `struct` `invariant` clauses).
- **Lexical symbol:** `:ident` (`delegate :info, :warn to: @logger`) and *symbol-to-proc* `&:ident` (`words.map(&:size)`).

### 2.4 Literals
- **Integers:** decimal (`42`, `10_000`), hexadecimal (`0x0800`), binary (`0b1010`), octal (`0o755`), with optional suffix `_i8`, `_i16`, `_i32`, `_i64`, `_i128`, `_u8`, `_u16`, `_u32`, `_u64`, `_u128`, `_isize`, `_usize`, `_size`. Unsuffixed integer literals use **bidirectional type inference**: they adopt the expected integer type from type annotations, function parameters, return types, struct fields, or typed binary operands (range-checked at compile time), defaulting to `Int64` when unconstrained.
- **Floating-point:** `3.14`, `1.5e-6`, `1.0_f32`, `1.5_f16`, `2.0_bf16`, `3.14_f64`. Unsuffixed float literals bidirectionally infer `Float32`/`Float64`/`Float16`/`BFloat16` from context, defaulting to `Float64` when unconstrained.
- **Characters:** `'a'`, `'é'`, `'\n'`, `'\0'`, `'\x41'`.
- **Strings and Interpolation:** `"text #{expr} more text"` (escapes `\n`, `\r`, `\t`, `\\`, `\"`, `\#`, `\0`, `\xNN`).
- **Raw Strings:** `r"no\nescapes"`, `r#"contains "quotes" and #{no_interp}"#`.

---

## 3. Formal Grammar (EBNF — Core v0.2)

```ebnf
Program        ::= ModuleHeader? Directive* TopItem* EOF

ModuleHeader   ::= "module" PathIdent Term
Directive      ::= Attribute* (
                     "no_alloc"
                   | "import" PathIdent ("as" Ident)?
                   | "using" PathIdent
                   ) Term

TopItem        ::= Attribute* (
                     ModuleBlock
                   | ConstDecl
                   | TypeAliasDecl
                   | StructDecl
                   | EnumDecl
                   | TraitDecl
                   | ImplDecl
                   | ExtendDecl
                   | ExternSpecDecl
                   | FnDecl
                   )

Attribute      ::= "#[" Ident ("(" AttrArgs? ")")? "]" Term?
(* Examples: #[repr(C)], #[repr(C, align(16))], #[align(64)],
             #[derive(Equatable, Comparable, Hashable, Printable, Clone, Default, Serialize, Deserialize)],
             #[alias("alt_name")], #[extern_c(no_unwind)],
             #[cfg(all(target_os = "linux", not(test)))],
             #[target_feature("avx2,fma")],
             #[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")] *)

ModuleBlock    ::= "module" PathIdent Term Directive* TopItem* "end" Term
ConstDecl      ::= "pub"? "const" Ident ":" Type "=" Expr Term
TypeAliasDecl  ::= "pub"? "type" Ident GenericParams? "=" Type ("where" Expr)? Term

StructDecl     ::= "pub"? "view"? "struct" Ident GenericParams? Term
                   (Attribute* FieldDecl | InvariantClause)*
                   "end" Term
FieldDecl      ::= Ident ":" Type Term
InvariantClause::= "invariant" Expr Term

EnumDecl       ::= "pub"? "enum" Ident GenericParams? "=" EnumVariant ("|" EnumVariant)* Term
EnumVariant    ::= Ident ("(" TypeList ")")?

TraitDecl      ::= "pub"? "trait" Ident GenericParams? (
                     "=" Type Term
                   | Term TraitMember* "end" Term
                   )
TraitMember    ::= FnDecl

ImplDecl       ::= "impl" GenericParams? Type ("for" Type)? (
                     "via" (FieldRef | "variants") Term
                   | Term ImplMember* "end" Term
                   )
ImplMember     ::= Attribute* (DelegateDecl | FnDecl)
DelegateDecl   ::= "delegate" Symbol ("," Symbol)* "to" ":" FieldRef Term

ExtendDecl     ::= "extend" Type Term FnDecl* "end" Term
ExternSpecDecl ::= "extern_spec" "(" StringLit ("," ExternSpecOpt)* ")" Term
                   (Attribute* ExternFnDecl)* "end" Term
ExternSpecOpt  ::= ("link" | "allocator" | "sandbox") ":" StringLit
ExternFnDecl   ::= "safe"? FnDecl  (* parameters accept `borrows`, `borrows_mut`, `consumes`, `out_owned`; returns accept `returns_owned` *)

FnDecl         ::= FnModifier* "def" Ident GenericParams? ParamList?
                   ("->" ReturnSpec)? ("as" StringLit)?
                   ( "=" Expr Term
                   | Term ContractClause* BlockStmt* "end" Term
                   | Term                  (* abstract signature in trait / extern_spec *)
                   )

FnModifier     ::= "pub" | "async" | "verified" | "total" | "pure" | "spec" | "view" | "safe"
                 | "trusted" ("(" NamedArgList? ")")?

ParamList      ::= "(" (Param ("," Param)* ","?)? ")"
Param          ::= "uses" "(" UsesItem ("," UsesItem)* ")"
                 | ("mut" | "take" | "using")? Ident ":" Type ("where" Expr)? ("=" Expr)?
UsesItem       ::= "mut"? FieldRef

ReturnSpec     ::= Ident ":" Type ("where" Expr)? | Type
ContractClause ::= ("requires" | "ensures" | "invariant" | "decreases") Expr Term

GenericParams  ::= "[" GenericParam ("," GenericParam)* "]"
GenericParam   ::= "const" Ident ":" Type
                 | Ident (":" Type)?

Type           ::= "any" Type
                 | "mut" Type
                 | "Fn" "(" TypeList? ")" ("->" Type)?
                 | TypeAtom ("+" TypeAtom)*
TypeAtom       ::= ( PathIdent ("[" TypeArgList "]")?
                   | "(" (Type ("," Type)*)? ")"
                   ) "?"?
TypeArgList    ::= TypeArg ("," TypeArg)*
TypeArg        ::= Expr | Type  (* supports `FixedArray[UInt8, N]`, `Vec[Float32, 8]`, `Array[mod.Type]` *)

SaturatingExpr ::= "saturating" "do" Term BlockStmt* "end"
DispatchCpuExpr::= "dispatch" "cpu" Term
                   ("when" Ident "(" StringLit ("," StringLit)* ")" Term BlockStmt*)+
                   "else" Term BlockStmt* "end"
```

### 3.1 Statements and Expressions (Precedence from Lowest to Highest)

| Level | Operators / Forms | Associativity |
| :-: | :--- | :--- |
| 1 | `=`, `+=`, `-=`, `*=`, `/=`, `??=` (assignment, destructuring `a, b = expr`, `(a, b) = expr`, `{ a, b } = s`, type annotation `x: T = expr`) | Right |
| 2 | Postfix `if` / `unless` on statements (`return 0 if n == 0`, `next unless ok`) | Postfix |
| 3 | `or` (control-flow fallback: `expr or return ...`, `expr or next`, `expr or break`, `expr or do ... end`, `expr or fallback`) | Left |
| 4 | `? :` (ternary `cond ? a : b`) | Right |
| 5 | `==>` (logical implication in contracts/invariants) | Right |
| 6 | `\|>` (pipeline `x \|> f \|> g`) | Left |
| 7 | `??` (lazy null-coalescing on `Option`) | Right |
| 8 | `\|\|` | Left |
| 9 | `&&` | Left |
| 10 | `==`, `!=`, `<`, `<=`, `>`, `>=` (chainable: `0 <= x <= 8`), `in`, `not in`, `!in` | Non-associative |
| 11 | `..`, `..=`, `...` (ranges: `..`/`..=` inclusive `[a, b]`, `...` exclusive `[a, b)`) | Non-associative |
| 12 | `\|` (bitwise OR) | Left |
| 13 | `^` (bitwise XOR) | Left |
| 14 | `&` (bitwise AND) | Left |
| 15 | `<<`, `>>` (bit shift / append `buf << str`) | Left |
| 16 | `+`, `-` | Left |
| 17 | `*`, `/`, `%` | Left |
| 18 | Prefix: `!`, `-`, `try`, `take`, `mut` | Right |
| 19 | Postfix: `.m`, `?.m`, `&.m`, `(args)`, `[idx]`, `::Item`, `with { ... }`, blocks `do \|p\| ... end` / `{ \|p\| ... }` | Left |

### 3.2 Control-Flow Pattern Binding, Derives, and Refinement Constructors
- **Pattern-binding `if` / `while`:** `if Some(x) = expr ... else ... end`, `if Ok(v) = expr ... end`, `if Err(e) = expr ... end`, and `while Some(x) = iter.next ... end` destructure `Option[T]` / `Result[T, E]` / enum variants directly in the condition, scoping bound identifiers to the loop or branch body.
- **Derive macros (`#[derive(...)]`):** `Equatable`, `Comparable`, `Hashable`, `Printable`, `Clone`, `Default`, `Serialize` (emits `to_json -> String`), and `Deserialize` (emits `from_json(raw: StrView) -> Result[Self, ParseError]`).
- **Refinement type constructors (`Type.try_new`):** Every refinement type alias `type Name = Base where pred` synthesizes `pub def try_new(val: Base) -> Result[Name, String]` (unless user-defined), evaluating `pred` at runtime and returning `Ok(val)` or a descriptive `Err(...)`.

---

## 4. Extended Numeric Types, SIMD, x86_64 / ARM64 Hardware, and Attributes

### 4.1 128-Bit Integers and Half-Precision Floats
- **`Int128` (`_i128`) / `UInt128` (`_u128`):** 16 bytes, 16-byte alignment (native `i128` in LLVM). Support arithmetic, bitwise ops, shifts, `Int128::MIN`/`MAX`, `UInt128::MIN`/`MAX`, `.abs`, `"#{x}"` interpolation, `puts`, and native formal verification in `dm verify`.
- **Double-width arithmetic on `UInt64` / `UInt128`:**
  - `(lo, hi) = a.widening_mul(b)` (`MULQ`/`MULX` on x86_64, `MUL`+`UMULH` on ARM64).
  - `(sum, carry) = a.carrying_add(b, cin)` and `(diff, borrow) = a.borrowing_sub(b, bin)`.
  - `(q, r) = x128.div_rem_u64(d)` (exact `128 ÷ 64` division).
- **`Float16` (`_f16`) and `BFloat16` (`_bf16`):** 2 bytes (`half` and `bfloat` in LLVM 23), with native arithmetic and `.to_f32` / `.to_f64` conversions.
- **OCP Sub-Byte Floats (`Float8E4M3` / `F8E4M3` / `FP8`, `Float8E5M2` / `F8E5M2`, `Float4E2M1` / `F4E2M1` / `FP4`, and packed `Float4x2` / `FP4x2`):** 1-byte storage (`i8` in LLVM 23) with literal suffixes `_f8`/`_f8e4m3`, `_f8e5m2`, `_f4`/`_f4e2m1`, packed 2×FP4 helpers (`Float4x2.pack(lo, hi)`, `.lo`, `.hi`), full arithmetic (promoted to `Float32` and rounded back), unary `-` sign-bit flip, and `.to_f8e4m3`/`.to_f8`/`.to_f8e5m2`/`.to_f4`/`.to_f32`/`.to_f64` conversions.
- **Device & Host Float Math Methods:** `Float32` and `Float64` expose `.abs`, `.sqrt`, `.rsqrt`, `.exp`, `.ln`, `.log2`, `.sin`, `.cos`, `.tanh`, `.floor`, `.ceil`, `.round`, `.min`, `.max`, `.fma`, and `.powf`.

### 4.2 Native SIMD Vectors (`Vec[T, N]`) and `saturating do`
- **Types:** `Vec[T, N]` and ergonomic aliases `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4`.
- **Operations:** `+`, `-`, `*`, `/`, `&`, `|`, `^`, `==`, `!=`, `<`, `<=`, `>`, `>=` (with automatic scalar broadcast, e.g., `vraw == 34_u8`), indexing `v[i]`, `.splat(x)`, `.from_array(arr)`, `.to_array`, `.load(ptr)`, `.load_aligned(ptr)`, `.store(ptr)`, `.store_aligned(ptr)`, `.stream_store(ptr)`, `.shuffle(idx)` (`PSHUFB`/`VPSHUFB`/`TBL`), `.bitmask` (`PMOVMSKB`/NEON), `.fma(b, c)`, `.sum`, `.dot(b)`, `.dot_i8x16(b)`, `.min(b)`, `.max(b)`, `.sat_add(b)`, `.sat_sub(b)`.
- **`saturating do ... end` block:** every integer scalar or SIMD vector addition or subtraction (`+`, `-`) inside the block compiles to saturating intrinsics without wrap-around (`@llvm.uadd.sat.*`, `@llvm.sadd.sat.*`, `@llvm.usub.sat.*`, `@llvm.ssub.sat.*` → `PADDUSB`/`PSUBUSB`/`UQADD`/`UQSUB`).
- **Fast bitmask iteration (`mask.ones`):** `for bit in mask.ones` iterates over set-bit indices using `TZCNT` (`ctz`) + `BLSR` (`mask & (mask - 1)`) with zero allocations.

### 4.3 Dynamic CPU Dispatch, Multiversioning, and Layout / Compilation Attributes
- **`dispatch cpu`:**
  ```ruby
  dispatch cpu
    when x86_64("avx2", "fma")
      # Lowered to a `noinline` helper with "target-features"="+avx2,+fma"
    when aarch64("neon")
      # Lowered to a `noinline` helper with "target-features"="+neon"
    else
      # Portable fallback
  end
  ```
  CPU features are detected once at runtime with an atomic cache (`CPUID` on x86_64; `getauxval(AT_HWCAP)`/`sysctl` on ARM64) via `dm_cpu_feature_mask`.
- **`#[target_feature("avx2,fma")]`:** explicitly annotates the LLVM target extensions of a function.
- **`#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]`:** automatically clones the function body per variant and generates a runtime dispatcher.
- **`#[repr(C)]`, `#[repr(C, align(N))]`, `#[align(N)]`:** controls C ABI layout and enforces power-of-2 alignment (e.g., `align(16)` for `CMPXCHG16B`/SIMD or `align(64)` for cache-line isolation). Queryable at compile time via `Mem.size_of[T]()` and `Mem.align_of[T]()`.
- **`#[cfg(...)]`:** conditional compilation on modules, imports, structs, fields, functions, and statements (`target_os`, `target_arch`, `target_family`, `test`, `all(...)`, `any(...)`, `not(...)`).

### 4.4 Built-In Hardware Primitives
- **Bit-ops:** `x.popcount`, `x.clz`, `x.ctz`, `x.rotl(n)`, `x.rotr(n)` (`fshl`/`fshr`), `x.bit_reverse` (`bitreverse`/`RBIT`), `x.pext(mask)` / `x.pdep(mask)` (BMI2 on x86_64 with portable fallback), `a.clmul(b)` (`PCLMULQDQ`/`PMULL` with portable fallback).
- **128-bit atomics:** `Atomic.load_u128(ptr)`, `Atomic.store_u128(ptr, val)`, `Atomic.cas_u128(ptr, expected, desired)` (emit `LOCK CMPXCHG16B` on x86_64 and `CASP` on ARM64; exposed with alignment safety in `std.sync.atomic.AtomicU128`).
- **CPU and Cache:** `Cpu.has_feature?(name)`, `Cpu.feature_mask`, `Cpu.spin_hint` (`pause`/`yield`), `Cpu.cycles` (`rdtsc`/`CNTVCT_EL0`), `Mem.prefetch_read(ptr, locality)`, `Mem.prefetch_write(ptr, locality)` (`prefetcht0`/`prfm`), `Mem.stream_store_u64(ptr, val)`, `Mem.stream_store_u128(ptr, val)` (`movnti`), `Mem.stream_copy!(dst, src, len)`.
- **Hardware Cryptography and Checksums (`CryptoHw.*`):** `crc32c_u8`, `crc32c_u64` (`SSE4.2` / `ARMv8-CRC`), `clmul64`, `aes_enc_round`, `aes_enc_last`, `aes_dec_round`, `aes_dec_last`, `aes_imc` (`AES-NI` / `ARMv8-AES`), `sha256_rnds2`, `sha256_msg1`, `sha256_msg2` (`SHA-NI` / `ARMv8-SHA2`).

### 4.5 First-Class Vendor-Neutral GPU Compute (`gpu kernel def`, `GpuSlice[T]`, `fast_math do`, `dispatch gpu`)
See [docs/gpu.md](gpu.md) for the complete GPU & ML guide.
- **Kernels (`gpu kernel def` / `gpu def`):** Launchable kernels enforce `no_alloc` statically and compile from a single `.dm` source through LLVM 23 to **NVIDIA PTX (`nvptx64-nvidia-cuda`)**, **AMD AMDGCN (`amdgcn-amd-amdhsa`)**, **Intel Level Zero SPIR-V (`spirv64-unknown-unknown`)**, and a **host CPU fallback thunk** — with zero compile-time vendor SDK dependencies. At runtime, `demantoid-rt` dynamically loads `libcuda.so.1`, `libamdhip64.so`, or `libze_loader.so.1` via `dlopen` (or runs the CPU fallback when no GPU is available or `DEMANTOID_GPU_BACKEND=cpu` is set).
- **2nd-Class Device Views (`GpuSlice[T]`):** Represented as `(ptr, len)` on host and unpacked to flat `(ptr addrspace(1), i64)` kernel arguments with `readonly` (immutable) or `noalias` (`mut`) LLVM attributes.
- **Device Intrinsics (`gpu.*`):** `gpu.id` (`global_id_x`), `global_id_y/z`, `block_id(_x/y/z)`, `thread_id(_x/y/z)`, `block_dim(_x/y/z)`, `grid_dim(_x/y/z)`, `subgroup_size`, `lane_id`, and `gpu.barrier!`.
- **`fast_math do ... end`:** Enables LLVM `fast` floating-point flags on operations inside the lexical block.
- **Capability-Only `dispatch gpu`:** Dispatches on vendor-neutral hardware capabilities (`f16`, `bf16`, `fp8`, `fp4`, `f64`, `matrix_f16`, `matrix_bf16`, `matrix_fp8`, `matrix_fp4`, `subgroup_shuffle`, `async_copy`, `graph_capture`, `hardware_gpu`, `shared_mem`, `atomics_f32`) queried via `dm_gpu_capability_mask`. Vendor names (`cuda`, `rocm`, `intel`, etc.) are statically rejected.
- **Verified GPU Bounds (`verified gpu kernel def`):** `demantoid-verify` models symbolic GPU coordinates and automatically proves `GpuBoundsSafe` (`0 <= idx < slice.len`) on every `GpuSlice` read/write.

---

## 5. Core Semantic Rules (MVS, ABI, and Verification)

### 5.1 Ownership, Value Categories, Borrowing, Views, and Concurrency (MVS without `<'a>`)
1. **Three Value Categories:**
   - **`Copy` (stack/register):** scalars, `Handle[T]`, `StrView`, `Bytes`, `RawPtr`, and POD structs → bitwise copy (0 heap).
   - **Clonable Owned (RAII):** `String` (**O(1) COW + 23B SSO**), `Array[T]` (**unique-owner O(N) deep copy — NOT COW**), `Map[K, V]`/`Set[T]`, and plain structs containing them → `b = a` / `arr.push!(a)` / `S.new(f: a)` clones `a` (`a` remains valid); `take a` performs a 0-copy move (`M0001` on reuse); `return local` is a 0-copy move; `return param`/`@field` clones.
   - **Move-only Resources:** `struct` with `impl Drop`, `Pool[T]`, `DmRegion`, `File`, and FFI handles (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`) → always moved, never implicitly cloned (`M0001`/`M0006`).
2. **A regular `struct` exclusively owns its fields:** no field of a regular `struct` may have a view type (`StrView`, `Bytes`, `GpuSlice[T]`, `Slice[T]`, `view struct`) (`M0005`).
3. **Local `mut` vs Parameter `mut`:**
   - Local bindings are mutable by default (`mut` on locals is optional and stripped by `dm fix`).
   - Function parameters are immutable borrows by default (`x: T`, zero copies, zero moves; mutating triggers `M0002`/`M0003`).
   - `mut x: T`: exclusive mutable borrow required at both declaration and call site (`M0004` forbids aliasing → LLVM `noalias`).
   - `take x: T`: transfers ownership to the callee (`M0001` forbids caller reuse).
   - `uses(@field)` / `uses(mut @field)`: partial field borrows on `self`.
4. **2nd-class views (`view struct`, `StrView`, `Bytes`, `view def`):** lexically bounded to the intersection of their borrowed sources, without `<'a>` annotations (`M0005` forbids escaping local views). Returning `StrView` from `@field` borrows directly without SSO dangling; mixed `String` + `StrView` branches in `if`/`match` widen to `StrView` with 0 heap allocations.
5. **Regions (`region do |arena|`), Pools (`Pool[T]`), and `Shared[T]`:**
   - `region do |arena| ... end` currently exposes O(1) bump string allocation (`arena.alloc_string`, `arena.used`) with O(1) bulk reclamation at `end`. `DM_TAG_REGION` strings must not escape their `region` block (promote with `.to_string` before returning/storing).
   - `Pool[T]` + 8-byte `Copy` `Handle[T]` (`(idx: UInt32, gen: UInt32)`) provides contiguous generational storage: `pool[h]` aborts on stale/invalid handles; guard with `pool.contains?(h)` (or safe `Option` lookup such as `FixedPool64.get(idx)` in `std.core.mem`).
   - `Shared[T]` (immutable acyclic ARC) is recognized by the typechecker as part of the Layer-4 design and is on the codegen/runtime roadmap; today, share across `task_scope` via `String` O(1) COW, `s.spawn(take x)`, or `Locked[T].lock!`.
6. **Structured Dual-Executor Concurrency & `async def`:**
   - `task_scope do |s| ... end` (OS-thread CPU pool) and `io_scope do |s| ... end` (I/O executor) enforce structured join on scope exit.
   - `async def foo(...) -> T` returns a `Task[T]` handle resolved via `.await`, `.wait`, or `.join`; unjoined non-`_` task handles emit warning `W0001`.
   - `s.spawn(take x) do |mut x| ... end` moves ownership into a worker (`M0001` on parent reuse); mutating an outer non-sync local inside `s.spawn` or mutating a local in the parent while borrowed by an active spawn is rejected with `M0010`.
   - `Locked[T].lock!` (`std.sync.mutex`) yields direct mutable access to the inner `T` with RAII unlock and requires **no `Clone` bound**.
7. **Blocks vs. Scoped Lambdas:** `do |x| ... end` and `{ |x| ... }` are **non-escaping inlined blocks** by default (0 heap, supporting `break`/`next`/`return`/`try` with RAII). Lambdas `|x| expr` / `|x: T| expr` passed to array/iterator methods (`filter`, `select`, `map`, `reduce`, `each`, `any?`, `all?`, `find`, etc.) support **scoped read-only captures** of outer locals (e.g., `arr.filter(|x| x > threshold)`), inlined directly into the enclosing stack frame with zero heap allocation and full MVS safety. Non-capturing `Fn(...) -> R` types enable typed function-pointer callbacks.
8. **Independent lexical scoping per branch & panic-free `Option`/`Result`:** local variables introduced in `if`/`elsif`/`else` or `match` branches do not leak their type or shadow/truncate identically named variables in sibling branches. `.unwrap` and `.unwrap_err` are statically banned with **`T0020`** (use `match`, `if Some(x) = ...`, `try`, `??`, `or`, or `.unwrap_or`).
9. **Method aliases (`#[alias("name")]`):** attaches zero-overhead alternative method names resolved at compile time.

### 5.2 ABI Memory Layout
- **`String`:** 24 bytes (64-bit) / 12 bytes (32-bit), 4-state tagged: 23B/11B inline SSO + `.rodata` Static + ARC Heap + Region + free `\0` terminator for C FFI (`String.as_cstr -> ffi.CStr`, O(1) zero-alloc). Mutable under `mut` via COW + inline SSO (`String.new`, `String.with_capacity(n)`, `<<`, `push!`, `push_str!`, `push_byte!`, `push_char!`, `clear!`, `reserve!`, `truncate!`), O(1) ARC `.clone`, zero-alloc SSO for strings and interpolations `<= 23B`.
- **`StrView` / `Bytes`:** 16 bytes (64-bit) / 8 bytes (32-bit), `Copy`, `(ptr, len)`. 2nd-class borrowed views (stack/params/returns/`view struct` only; cannot live in regular `struct`s). `String` and literals auto-coerce to `StrView`; `.byte_len`/`.len`/`.size` return `Int64`; `s[i]` returns `UInt8`; `s[a...b]`/`s[a..b]` and `.slice_bytes(a, b)` return `StrView`; `.find`/`.rfind`/`.find_char`/`.rfind_char` return `Option[Int64]`; `extend StrView` methods auto-dispatch on `String`; `Map[String, V]` supports heterogeneous `StrView` lookups.
- **`ffi.CStr` (`std.os.ffi`):** raw `*const c_char` C FFI pointer only. Only `String.as_cstr -> ffi.CStr` is permitted (convert `StrView` via `.to_string.as_cstr` or bind an owned `String` first).
- **`Option[T]` / `Result[T, E]`:** unboxed `{ i8, T }` and `{ i8, T, E }`.
- **`no_alloc`:** statically forbids any invocation or type that requires the global heap allocator (`StrView` and `Bytes` remain 100% `no_alloc`; `String` constructors/mutators/`clone`/concat/interpolation are statically forbidden in `no_alloc`).

### 5.3 Formal Verification and Runtime Contracts (`--contracts`)
- **Runtime Contracts on Regular `def` (`--contracts=always|debug|off`):**
  - `always` (default): `requires` and `ensures` on non-`verified` `def` functions are checked at runtime at every optimization level.
  - `debug`: checks are emitted at `-O0` and elided at `-O1` and above.
  - `off`: runtime contract checks on non-`verified` `def` functions are elided.
- **Verify (`dm verify [--suggest]`):** Native pure-Rust formal verifier (`demantoid-verify`: LIA + GMI + bitwise + 8..128-bit integers + `DivSafe` + `ExactCast` + `CallRequires` + `GpuBoundsSafe` + `while`/`forall`/`decreases` + `spec def`/`proof` + concrete counterexamples) and optional `.vir.txt` certificates (`--emit-cert`). Simple monotonic counter `while` loops automatically infer `decreases` variants and basic loop invariants. Failed loop obligations are grouped by root cause with secondary labels, and `--suggest` proposes concrete `requires`/`invariant` clauses from counterexamples.
- **Release Verified (`dm build --verified -O2|-O3`):** requires full verification, validates `specs.lock`, and reports TCB via `dm audit --strict-ffi --json`; eliminates redundant runtime checks in `verified def` functions and injects `@llvm.assume`, `range(...)`, `nsw`/`nuw`, and `willreturn`.

### 5.4 C FFI & Allocator Boundary (DME ↔ `libc`)
- **Disjoint Allocator Domains:** Demantoid heap objects (`String`, `Array`, `Pool`, `Region`) live in the **Demantoid Memory Engine (DME)**—a pure-Rust allocator built on lock-free per-thread slabs, workload `AllocHint`s, configurable `--alloc-profile` / `DM_ALLOC_PROFILE` (`balanced`, `low-footprint`, `throughput`, `realtime`), and an O(1) 2-bit radix segment registry (`dme_owns_ptr`)—completely separate from `libc` `malloc`/`free` and third-party C library heaps (`sqlite3_free`, `OPENSSL_free`, Windows DLL CRTs). Cross-allocator frees are prevented statically by ownership wrappers and trapped dynamically in debug mode (`DM_ALLOC_DEBUG=1` / `dm test --ffi-debug`) with quarantine poisoning and `[DME FFI TRAP]` aborts.
- **Extended `extern_spec` & `pub trusted def`:**
  - `extern_spec("lib", link: "...", allocator: "libc"|"dme"|"custom", sandbox: "none"|"process")` declares the C library's memory domain and isolation policy.
  - `safe def` marks total/pure C functions callable without a `trusted` block; `#[extern_c(no_unwind)]` guarantees no unwinding crosses the C ABI boundary; `pub trusted def` encapsulates a vetted safe API over internal `trusted` calls.
  - Parameter and return ownership annotations (`borrows`, `borrows_mut`, `consumes`, `out_owned`, `returns_owned`) document and check pointer transfer semantics across the FFI boundary.
- **RAII Wrappers (`std.os.ffi`) & Strict Auditing:** `CAllocBuf`, `DmeRawBuf`, `CString`, `ForeignHandle`, `OutSlot`, `DmeScopedCTracker`, `TaintedBytes`, and `run_process_sandbox` enforce deterministic ownership and cleanup. `dm audit --strict-ffi` verifies that every `extern_spec` boundary declares explicit ownership/allocator contracts and emits a machine-readable TCB report (`--json`).

### 5.5 Structured Diagnostic Codes & Runtime Backtraces
All compiler diagnostics carry a stable phase prefix and 4-digit code rendered with ANSI colors (`--color=auto|always|never`), source snippets, secondary labels, and actionable hints:

| Prefix | Compiler Phase | Examples |
| :---: | :--- | :--- |
| **`L`** | Lexer (`demantoid-lexer`) | Unterminated string/interpolation, invalid numeric literal or escape (`L0001`–`L0011`) |
| **`P`** | Parser (`demantoid-parser`) | Unexpected token, missing `end`, malformed contract or pattern |
| **`D`** | Derive (`demantoid-ast`) | Unsupported `#[derive(...)]` target or field trait requirement (`D0001`–`D0006`) |
| **`T`** | Type Checker (`demantoid-typeck`) | Type mismatch, undefined symbol (`T0002`), banned `.unwrap`/`.unwrap_err` (`T0020`), trait bound violation, non-exhaustive `match` |
| **`M`** | MVS & Views (`demantoid-typeck`) | Use-after-move (`M0001`), immutable mutation (`M0002`/`M0003`), mutable aliasing (`M0004`), view escape (`M0005`), `Drop` move out (`M0006`), `task_scope` data-race (`M0010`) |
| **`W`** | Warnings (`demantoid-typeck`) | Unused `task_scope` / `async` task handle (`W0001`) |
| **`N`** | `no_alloc` (`demantoid-typeck`) | Heap-allocating type or call inside a `no_alloc` module or GPU kernel |
| **`F`** | FFI Safety (`demantoid-typeck`) | Unwrapped `extern_spec` call outside `trusted`, invalid FFI ABI or ownership annotation |
| **`V`** | Formal Verifier (`demantoid-verify`) | Unproved `requires`/`ensures`/`invariant`/`decreases`, division safety, counterexample (`V0001`–`V0013`) |
| **`G`** | GPU (`demantoid-typeck` / `verify`) | Vendor-specific `dispatch gpu`, unproved `GpuBoundsSafe`, non-kernel launch |
| **`C`** | Codegen (`demantoid-codegen-llvm`) | Target ABI/linking error, unsupported target feature |

In `-O0` debug builds, LLVM emits DWARF (`-g`) and routes panics, array bounds failures, and contract failures through `dm_rt_panic_at`, `dm_rt_oob_abort_at`, and `dm_rt_contract_fail_at` (reporting `file:line`, exiting with code `101`, and printing native stack frames when `DM_BACKTRACE=1`).

### 5.6 Native Testing: RSpec BDD DSL, Typed Factories, Snapshots & Zero-Overhead Mocks (`dm test`)
- **Discovery & RSpec DSL:** `dm test [path] [--filter <substr>] [--ffi-debug] [--update-snapshots]` discovers and executes `*_test.dm` and `*_spec.dm` files in parallel under `tests/` and `spec/` with `#[cfg(test)]` active. Specs support Ruby-style `describe "..." do`, `context "..." do`, `it "..." do`, `xit`, `pending`, lifecycle hooks (`before_all`, `after_all`, `before_each`, `after_each`), snapshot testing (`expect_snapshot!`), unified fluent `expect(val)` matchers (`to_eq`, `not_to_eq`, `to_be_gt/ge/lt/le`, `to_be_between`, `to_be_true/false`, `to_approx`, `to_contain`, `to_start_with`, `to_end_with`, `to_be_empty`, `to_have_len`, `to_include`, `to_be_some/none/some_eq`, `to_be_ok/err/ok_eq`, `to_satisfy`), plus explicit `SpecSuite` and custom `trait Matcher[T]`.
- **Typed Factories (`factory T do ... end`):** Compile-time checked FactoryBot-style builders supporting `sequence(:field) { |n| ... }`, `transient do ... end` parameters, composable `trait :name do ... end`, lazy association blocks (`org { Factory.build(Org) }`), `after_build` hooks, `parent:` inheritance aliases (`factory :alias, T, parent: T`), `Factory.build`, `Factory.build_list`, `Factory.build_pair`, `T.factory(...)`, and `Factory.reset_sequences!`.
- **Zero-Overhead Stubs, Mocks, Spies & Trait Doubles (`#[cfg(test)]` only):**
  - Strictly statically type-checked (`allow`, `expect_call`, `expect_no_call`, `spy`, `mock(Trait)`, `with_mocks`, `in_order`).
  - Covers all 5 targets: global/module/`extern_spec` functions, static/associated struct methods & `Clock.*`, class-wide instance methods (`Type#method`), MVS-safe concrete instance methods (`var.method` via test-only hidden `__dm_mock_id: UInt64` — never injected on `#[repr(C)]` or `view struct`s), and compile-time `trait` doubles (`mock(Trait) do |m| ... end`).
  - Typed argument matchers (`.with(val, any_arg, _, matching { |x| ... }, in_range(lo..hi))`), actions (`.to_return`, `.to_return_sequence`, `.to_call { ... }`, `.and_call_original`), cardinalities (`.once`, `.twice`, `.exactly(n)`, `.at_least(n)`, `.at_most(n)`, `.never`, `.between(lo..hi)`), order verification (`.ordered` / `in_order`), and automatic RAII scope cleanup & verification on `it` / `with_mocks` exit.
  - **Zero production overhead:** in non-test builds (`!cfg(test)`), zero mock symbols, zero branches, and zero `__dm_mock_id` struct fields are emitted; `dm verify` VIR and `no_alloc` boundaries are completely unaffected.

---

## 6. Compiler Architecture (10 Rust Crates + LLVM 23)

```text
crates/
├── demantoid-ast/          # Span, full AST, attributes (#[cfg], #[repr], #[multiversion]), pretty-printer
├── demantoid-lexer/        # Lexer with `#{...}` interpolation, raw strings, 128b/f16/bf16 suffixes, `?`/`!`, `@field`
├── demantoid-parser/       # Recursive-descent + Pratt parser + `dispatch cpu`/`gpu` + `saturating`/`fast_math do`
├── demantoid-typeck/       # Type checker, generics, traits, MVS, views, Option narrowing, SIMD/CPU/GPU/FP8/FP4, `no_alloc`
├── demantoid-verify/       # Native pure-Rust formal verifier (VIR + LIA/GMI/Bitwise/128-bit/MVS/GPU bounds) + `specs.lock` + audit
├── demantoid-opt/          # Purity analysis, range analysis, vectorization, auto-parallelization, and `--opt-report` reports
├── demantoid-codegen-llvm/ # LLVM 23 IR emitter (6 CPU archs + NVPTX/AMDGCN/SPIR-V GPU kernels, LTO, SIMD, C FFI)
├── demantoid-rt/           # Rust runtime (DME allocator + radix registry, `no_std`-friendly C ABI: String/Array/Pool/Region/Task/IO/Crypto/CPU/GPU HAL/FP8-FP4)
├── demantoid-lsp/          # Stdio JSON-RPC 2.0 semantic Language Server (zero-dependency)
└── demantoid-cli/          # `dm` binary (14 subcommands: init, parse, check, verify, build, run, bench, audit, test, fmt, fix, repl, doc, lsp)
```
