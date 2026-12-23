# Especificación Formal del Lenguaje **Demantoid** (v0.2 / Pre-v1.0)

> **Estado:** Especificación vigente del compilador Demantoid (Frontend en Rust + Optimizador MIR/AST + Backend LLVM 23 + Verificador Formal Nativo en Rust puro + LSP).
> **Targets soportados:** `x86_64` (AMD64), `arm64` (`aarch64`), `x86` (i686), `arm32` (ARMv7), `riscv64`, `wasm32`.
> **Sistemas operativos (`--target-os` / `#[cfg(target_os = "...")]`):** `linux`, `macos`, `windows`, `freebsd`, `wasi`, `none`.

---

## 1. Filosofía y Principios de Diseño

1. **Legibilidad de Ruby + ergonomía de TypeScript:** bloques `def ... end` (y forma corta `= expr`), `@campo` para acceso al estado del `struct`, interpolación `"#{expr}"`, raw strings `r"..."`/`r#"..."#`, predicados `nombre?`, mutación explícita `nombre!`, bloques inlined zero-GC `do |x| ... end` / `{ it * 2 }` / `&:metodo`, parámetros por defecto, narrowing de `Option[T]`, `cfg with { ... }`, `{ a, b } = s`, `[...a, ...b]` y `|>`.
2. **Memoria determinista sin GC y sin `<'a>`:** *Mutable Value Semantics* (MVS) en 5 capas + RAII determinista (`impl Drop` LIFO):
   - Capa 1: `struct` dueño de sus campos (sin referencias prestadas almacenadas), préstamo inmutable por defecto, `mut` exclusivo, `take` para transferir propiedad, `uses(@campo)` para préstamos parciales.
   - Capa 2: vistas de 2ª clase (`Str`, `Bytes`/`Slice[T]`, `view struct`, `view def`) que viven solo en stack/registros y jamás escapan a un `struct` normal.
   - Capa 3: regiones léxicas tipadas (`region do |arena|`) como capacidades explícitas para memoria de fase.
   - Capa 4: vidas dinámicas mediante `Pool[T]` + `Handle[T]` (8 bytes generacionales) y `Shared[T]` (ARC acíclico inmutable).
   - Capa 5: concurrencia estructurada (`task_scope do |s| ... s.spawn { ... } ... end`, seguro incluso dentro de bucles `while`/`for`) y tareas desacopladas (`spawn_detached`).
3. **Texto ergonómico de alto rendimiento:** separación entre `String` (propio, 24B/12B, `.rodata` + SSO 23B/11B + `\0` gratis para C FFI), `Str` (vista 16B/8B con coerción automática desde `String`/`StringBuf`), `StringBuf` (mutable con `.freeze` O(1) zero-copy), `Path` y `CStr`.
4. **Composición sin herencia:** `trait` + `impl` (incluyendo métodos por defecto con `yield` como `Enumerable[T]` e impls sobre tipos primitivos), polimorfismo estático monomorfizado por defecto (`x: Drawable`), dinámico explícito (`any Drawable`), suma cerrada (`enum ... via variants`), delegación (`impl T for S via @campo`, `delegate :m to: @campo`) y extensiones léxicas (`extend`).
5. **Hardware moderno x86_64 y ARM64 de primera clase:** enteros de 128 bits (`Int128`/`UInt128`) + aritmética de doble ancho (`widening_mul`, `carrying_add`, `borrowing_sub`, `div_rem_u64`), media precisión (`Float16`/`BFloat16`), SIMD nativo (`Vec[T, N]` y alias `u8x16`..`f64x4`), bloques `saturating do ... end`, despacho dinámico de CPU (`dispatch cpu`, `#[target_feature]`, `#[multiversion]`), alineación explícita (`#[repr(C, align(N))]`), atómicos de 128 bits (`Atomic.*_u128` / `AtomicU128` → `CMPXCHG16B`/`CASP`), iteración de bits (`for bit in mask.ones` → `TZCNT`+`BLSR`), bit-ops hardware (`rotl`/`rotr`/`bit_reverse`/`pext`/`pdep`/`clmul`), primitivas de CPU/caché (`Cpu.*`, `Mem.prefetch_*`/`stream_store_*`/`stream_copy!`) y aceleración cripto/CRC (`CryptoHw.*`).
6. **Verificación formal nativa en Rust puro (0 dependencias externas):** contratos `requires` / `ensures` / `invariant` / `decreases` y `where` inline, modificadores `verified` / `total` / `pure`, funciones matemáticas `spec def`, bloques `proof { ... }`, frontera `trusted(reason: "...")` y `extern_spec`, sobre un **VIR funcional puro** (motor exacto LIA + cortes GMI + bitwise + enteros 8..128 bits + MVS + contraejemplos concretos + `specs.lock`).

---

## 2. Estructura Léxica

### 2.1 Comentarios y Terminadores
- Comentarios de línea: `#` hasta el final de línea (`\n`).
- Terminadores de sentencia: salto de línea (`\n`) o `;`.
- Los saltos de línea se ignoran automáticamente dentro de `(...)`, `[...]` y tras operadores infijos o `,`, `->`, `=`, `|`, `:`.

### 2.2 Palabras Clave Reservadas y Contextuales
```text
# Reservadas
module   no_alloc  import   using    end      def      pub      struct   view
enum     trait     impl     for      via      delegate to       extend
const    type      where    mut      take     uses     any      self
Self     if        elsif    else     then     unless   while    match
case     when      return   break    next     do       try      or
defer    region    yield    with     as       not      in
verified total     pure     spec     trusted  extern_spec
requires ensures   invariant decreases proof  old      forall
true     false     nil

# Contextuales (siguen siendo identificadores válidos fuera de su forma sintáctica)
saturating (en `saturating do ... end`)
dispatch   (en `dispatch cpu when ... else ... end`)
cpu        (tras `dispatch`)
task_scope (en `task_scope do |s| ... end`)
```

### 2.3 Identificadores, Sufijos y Sigils
- **Identificador normal:** `[a-z_][a-zA-Z0-9_]*` con sufijo opcional `?` (predicado booleano) o `!` (mutación in-place).
  - *Regla de no-colisión:* `?` como sufijo forma parte del nombre del método (`empty?`, `has_feature?`). La propagación de errores sobre `Result` usa siempre el prefijo `try` (jamás `?` sufijo). `Option[T]` usa `T?` en posición de tipo y `?.` / `&.` / `??` / `??=` en expresiones.
- **Identificador de Tipo / Constante:** `[A-Z][a-zA-Z0-9_]*` (más los alias SIMD en minúscula `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4`).
- **Acceso a campo de instancia:** `@ident` (solo válido dentro de `impl` y `invariant` de `struct`).
- **Símbolo léxico:** `:ident` (`delegate :info, :warn to: @logger`) y *symbol-to-proc* `&:ident` (`words.map(&:size)`).

### 2.4 Literales
- **Enteros:** decimales (`42`, `10_000`), hexadecimales (`0x0800`), binarios (`0b1010`), octales (`0o755`), con sufijo opcional `_i8`, `_i16`, `_i32`, `_i64`, `_i128`, `_u8`, `_u16`, `_u32`, `_u64`, `_u128`, `_isize`, `_usize`, `_size`.
- **Flotantes:** `3.14`, `1.5e-6`, `1.0_f32`, `1.5_f16`, `2.0_bf16`, `3.14_f64`.
- **Caracteres:** `'a'`, `'é'`, `'\n'`, `'\0'`, `'\x41'`.
- **Strings e Interpolación:** `"texto #{expr} más texto"` (escapes `\n`, `\r`, `\t`, `\\`, `\"`, `\#`, `\0`, `\xNN`).
- **Raw Strings:** `r"sin\nescapes"`, `r#"contiene "comillas" y #{no_interp}"#`.

---

## 3. Gramática Formal (EBNF — Núcleo v0.2)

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
(* Ejemplos: #[repr(C)], #[repr(C, align(16))], #[align(64)],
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
ExternSpecDecl ::= "extern_spec" "(" StringLit ("," "link" ":" StringLit)? ")" Term
                   FnDecl* "end" Term

FnDecl         ::= FnModifier* "def" Ident GenericParams? ParamList?
                   ("->" ReturnSpec)? ("as" StringLit)?
                   ( "=" Expr Term
                   | Term ContractClause* BlockStmt* "end" Term
                   | Term                  (* firma abstracta en trait / extern_spec *)
                   )

FnModifier     ::= "pub" | "verified" | "total" | "pure" | "spec" | "view"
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
TypeArg        ::= Expr | Type  (* soporta `FixedArray[UInt8, N]`, `Vec[Float32, 8]`, `Array[mod.Type]` *)

SaturatingExpr ::= "saturating" "do" Term BlockStmt* "end"
DispatchCpuExpr::= "dispatch" "cpu" Term
                   ("when" Ident "(" StringLit ("," StringLit)* ")" Term BlockStmt*)+
                   "else" Term BlockStmt* "end"
```

### 3.1 Sentencias y Expresiones (Precedencia de Menor a Mayor)

| Nivel | Operadores / Formas | Asociatividad |
| :-: | :--- | :--- |
| 1 | `=`, `+=`, `-=`, `*=`, `/=`, `??=` (asignación, destructuring `a, b = expr`, `(a, b) = expr`, `{ a, b } = s`, anotación `x: T = expr`) | Derecha |
| 2 | `if` / `unless` postfijo en sentencias (`return 0 if n == 0`, `next unless ok`) | Postfijo |
| 3 | `or` (fallback de control: `expr or return ...`, `expr or next`, `expr or break`, `expr or do ... end`, `expr or fallback`) | Izquierda |
| 4 | `? :` (ternario `cond ? a : b`) | Derecha |
| 5 | `==>` (implicación lógica en contratos/invariantes) | Derecha |
| 6 | `\|>` (pipeline `x \|> f \|> g`) | Izquierda |
| 7 | `??` (coalescencia perezosa sobre `Option`) | Derecha |
| 8 | `\|\|` | Izquierda |
| 9 | `&&` | Izquierda |
| 10 | `==`, `!=`, `<`, `<=`, `>`, `>=` (encadenables: `0 <= x <= 8`), `in`, `not in`, `!in` | No asociativo |
| 11 | `..`, `..=`, `...` (rangos: `..`/`..=` inclusivos `[a, b]`, `...` exclusivo `[a, b)`) | No asociativo |
| 12 | `\|` (OR bit a bit) | Izquierda |
| 13 | `^` (XOR bit a bit) | Izquierda |
| 14 | `&` (AND bit a bit) | Izquierda |
| 15 | `<<`, `>>` (shift / append `buf << str`) | Izquierda |
| 16 | `+`, `-` | Izquierda |
| 17 | `*`, `/`, `%` | Izquierda |
| 18 | Prefijos: `!`, `-`, `try`, `take`, `mut` | Derecha |
| 19 | Postfijos: `.m`, `?.m`, `&.m`, `(args)`, `[idx]`, `::Item`, `with { ... }`, bloques `do \|p\| ... end` / `{ \|p\| ... }` | Izquierda |

---

## 4. Tipos Numéricos Extendidos, SIMD, Hardware x86_64 / ARM64 y Atributos

### 4.1 Tipos de 128 bits y Media Precisión
- **`Int128` (`_i128`) / `UInt128` (`_u128`)**: 16 bytes, alineación 16 bytes (`i128` nativo en LLVM). Soportan aritmética, bitwise, desplazamientos, `Int128::MIN`/`MAX`, `UInt128::MIN`/`MAX`, `.abs`, interpolación `"#{x}"`, `puts`, y verificación formal nativa en `dm verify`.
- **Aritmética de doble ancho sobre `UInt64` / `UInt128`**:
  - `(lo, hi) = a.widening_mul(b)` (`MULQ`/`MULX` en x86_64, `MUL`+`UMULH` en ARM64).
  - `(sum, carry) = a.carrying_add(b, cin)` y `(diff, borrow) = a.borrowing_sub(b, bin)`.
  - `(q, r) = x128.div_rem_u64(d)` (división exacta `128 ÷ 64`).
- **`Float16` (`_f16`) y `BFloat16` (`_bf16`)**: 2 bytes (`half` y `bfloat` en LLVM 23), con aritmética nativa y conversiones `.to_f32` / `.to_f64`.

### 4.2 Vectores SIMD Nativos (`Vec[T, N]`) y `saturating do`
- **Tipos:** `Vec[T, N]` y los alias ergonómicos `u8x16`, `u8x32`, `i8x16`, `i32x4`, `i32x8`, `u32x4`, `u64x2`, `u64x4`, `f16x8`, `bf16x8`, `f32x4`, `f32x8`, `f64x2`, `f64x4`.
- **Operaciones:** `+`, `-`, `*`, `/`, `&`, `|`, `^`, `==`, `!=`, `<`, `<=`, `>`, `>=` (con broadcast automático de escalares, p. ej. `vraw == 34_u8`), indexado `v[i]`, `.splat(x)`, `.from_array(arr)`, `.to_array`, `.load(ptr)`, `.load_aligned(ptr)`, `.store(ptr)`, `.store_aligned(ptr)`, `.stream_store(ptr)`, `.shuffle(idx)` (`PSHUFB`/`VPSHUFB`/`TBL`), `.bitmask` (`PMOVMSKB`/NEON), `.fma(b, c)`, `.sum`, `.dot(b)`, `.dot_i8x16(b)`, `.min(b)`, `.max(b)`, `.sat_add(b)`, `.sat_sub(b)`.
- **Bloque `saturating do ... end`:** toda suma o resta (`+`, `-`) de enteros escalares o vectores SIMD dentro del bloque se compila a intrínsecos saturados sin wrap-around (`@llvm.uadd.sat.*`, `@llvm.sadd.sat.*`, `@llvm.usub.sat.*`, `@llvm.ssub.sat.*` → `PADDUSB`/`PSUBUSB`/`UQADD`/`UQSUB`).
- **Iteración rápida de máscaras (`mask.ones`):** `for bit in mask.ones` itera los índices de los bits en `1` usando `TZCNT` (`ctz`) + `BLSR` (`mask & (mask - 1)`) sin asignaciones.

### 4.3 Despacho Dinámico de CPU, Multiversioning y Atributos de Layout / Compilación
- **`dispatch cpu`:**
  ```ruby
  dispatch cpu
    when x86_64("avx2", "fma")
      # Bajado a helper `noinline` con "target-features"="+avx2,+fma"
    when aarch64("neon")
      # Bajado a helper `noinline` con "target-features"="+neon"
    else
      # Fallback portable
  end
  ```
  Las features se detectan una sola vez en runtime con caché atómico (`CPUID` en x86_64; `getauxval(AT_HWCAP)`/`sysctl` en ARM64) mediante `dm_cpu_feature_mask`.
- **`#[target_feature("avx2,fma")]`**: anota explícitamente las extensiones LLVM de una función.
- **`#[multiversion("x86_64:avx2,fma", "x86_64:sse4.2", "aarch64:neon")]`**: clona automáticamente el cuerpo de la función por cada variante y genera un despachador en runtime.
- **`#[repr(C)]`, `#[repr(C, align(N))]`, `#[align(N)]`**: controla el layout ABI C y fuerza alineación potencia de 2 (p. ej. `align(16)` para `CMPXCHG16B`/SIMD o `align(64)` para aislar líneas de caché). Consultable en tiempo de compilación vía `Mem.size_of[T]()` y `Mem.align_of[T]()`.
- **`#[cfg(...)]`**: compilación condicional sobre módulos, imports, structs, campos, funciones y sentencias (`target_os`, `target_arch`, `target_family`, `test`, `all(...)`, `any(...)`, `not(...)`).

### 4.4 Primitivas Hardware Integrales
- **Bit-ops:** `x.popcount`, `x.clz`, `x.ctz`, `x.rotl(n)`, `x.rotr(n)` (`fshl`/`fshr`), `x.bit_reverse` (`bitreverse`/`RBIT`), `x.pext(mask)` / `x.pdep(mask)` (BMI2 en x86_64 con fallback portable), `a.clmul(b)` (`PCLMULQDQ`/`PMULL` con fallback portable).
- **Atómicos 128-bit:** `Atomic.load_u128(ptr)`, `Atomic.store_u128(ptr, val)`, `Atomic.cas_u128(ptr, expected, desired)` (emiten `LOCK CMPXCHG16B` en x86_64 y `CASP` en ARM64; expuestos con seguridad de alineación en `std.sync.atomic.AtomicU128`).
- **CPU y Caché:** `Cpu.has_feature?(name)`, `Cpu.feature_mask`, `Cpu.spin_hint` (`pause`/`yield`), `Cpu.cycles` (`rdtsc`/`CNTVCT_EL0`), `Mem.prefetch_read(ptr, locality)`, `Mem.prefetch_write(ptr, locality)` (`prefetcht0`/`prfm`), `Mem.stream_store_u64(ptr, val)`, `Mem.stream_store_u128(ptr, val)` (`movnti`), `Mem.stream_copy!(dst, src, len)`.
- **Criptografía y Checksums Hardware (`CryptoHw.*`):** `crc32c_u8`, `crc32c_u64` (`SSE4.2` / `ARMv8-CRC`), `clmul64`, `aes_enc_round`, `aes_enc_last`, `aes_dec_round`, `aes_dec_last`, `aes_imc` (`AES-NI` / `ARMv8-AES`), `sha256_rnds2`, `sha256_msg1`, `sha256_msg2` (`SHA-NI` / `ARMv8-SHA2`).

---

## 5. Reglas Semánticas del Núcleo (MVS, ABI y Verificación)

### 5.1 Propiedad, Préstamos y Vistas (MVS sin `<'a>`)
1. **Un `struct` normal es dueño exclusivo de sus campos:** ningún campo de un `struct` normal puede tener tipo vista (`Str`, `Bytes`, `Slice[T]`, `view struct`).
2. **Parámetros:**
   - `x: T` (sin modificador): préstamo inmutable durante la llamada (cero copias, cero moves).
   - `mut x: T`: préstamo mutable exclusivo (dos argumentos `mut` jamás pueden solaparse → atributo LLVM `noalias`).
   - `take x: T`: transfiere la propiedad al llamado (el llamador no puede volver a usar `x`).
3. **Vistas de 2ª clase (`view struct`, `Str`, `Bytes`, `view def`):** acotadas léxicamente a la intersección de sus fuentes prestadas, sin anotaciones `<'a>`.
4. **Bloques vs. Closures:** `do |x| ... end` y `{ |x| ... }` son **bloques inlined no-escapables** por defecto (0 heap, soportan `break`/`next`/`return`/`try` con RAII). Lambdas `|x: T| expr` y tipos `Fn(...) -> R` permiten callbacks tipados.
5. **Scoping léxico independiente por rama:** las variables locales introducidas en ramas `if`/`elsif`/`else` o `match` no filtran su tipo ni truncan variables homónimas en ramas hermanas.

### 5.2 Layout de Memoria ABI
- **`String`:** 24 bytes (64-bit) / 12 bytes (32-bit). SSO 23B/11B + `.rodata` + heap + terminador `\0` gratis para C FFI.
- **`Str` / `Bytes`:** 16 bytes (64-bit) / 8 bytes (32-bit), `Copy`, `(ptr, len)`. Coerción implícita desde `String`/`StringBuf`.
- **`StringBuf`:** mismo ABI 24B/12B con SBO inline y `.freeze` O(1) zero-copy.
- **`Option[T]` / `Result[T, E]`:** unboxed `{ i8, T }` y `{ i8, T, E }`.
- **`no_alloc`:** prohíbe estáticamente cualquier invocación o tipo que requiera el allocator global del heap.

### 5.3 Verificación Formal (3 Perfiles)
- **Dev (`dm run` / `dm build`):** contratos compilados como aserciones en runtime (< 200 ms).
- **Verify (`dm verify`):** Verificador formal nativo en Rust puro (`demantoid-verify`: LIA + GMI + bitwise + enteros 8..128 bits + `DivSafe` + `ExactCast` + `CallRequires` + `while`/`forall`/`decreases` + `spec def`/`proof` + contraejemplos concretos) y certificados opcionales `.vir.txt` (`--emit-cert`).
- **Release Verified (`dm build --verified -O2|-O3`):** exige verificación completa, valida `specs.lock` y reporta TCB con `dm audit --json`; elimina chequeos redundantes en runtime e inyecta `@llvm.assume`, `range(...)`, `nsw`/`nuw` y `willreturn`.

---

## 6. Arquitectura del Compilador (10 Crates en Rust + LLVM 23)

```text
crates/
├── demantoid-ast/          # Span, AST completo, atributos (#[cfg], #[repr], #[multiversion]), pretty-printer
├── demantoid-lexer/        # Lexer con interpolación `#{...}`, raw strings, sufijos 128b/f16/bf16, `?`/`!`, `@campo`
├── demantoid-parser/       # Parser descendiente recursivo + Pratt + `dispatch cpu` + `saturating do`
├── demantoid-typeck/       # Type checker, genéricos, traits, MVS, views, Option narrowing, SIMD/CPU builtins, `no_alloc`
├── demantoid-verify/       # Verificador formal nativo en Rust puro (VIR + LIA/GMI/Bitwise/128-bit/MVS) + `specs.lock` + audit
├── demantoid-opt/          # Análisis de pureza, rangos, vectorización, auto-paralelización y reportes `--opt-report`
├── demantoid-codegen-llvm/ # Emisor LLVM 23 IR (6 arquitecturas, LTO, SIMD, target-features, CMPXCHG16B/CASP, C FFI)
├── demantoid-rt/           # Runtime Rust (`no_std`-friendly C ABI: String/Array/Pool/Region/Task/IO/Crypto/CPU/Atomics)
├── demantoid-lsp/          # Language Server stdio JSON-RPC 2.0 (zero-dependency)
└── demantoid-cli/          # Binario `dm` (11 subcomandos: init, parse, check, verify, build, run, bench, audit, test, fmt, lsp)
```
