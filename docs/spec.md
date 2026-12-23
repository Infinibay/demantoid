# Especificación Formal del Lenguaje **Demantoid** (v0.1)

> **Estado:** Especificación del compilador Demantoid (Frontend en Rust + Backend LLVM 23 + Verificador Formal Nativo en Rust puro).
> **Targets previstos:** `x86` (i686), `x86-64`, `ARM32` (Cortex/ARMv7), `ARM64` (AArch64).

---

## 1. Filosofía y Principios de Diseño

1. **Legibilidad de Ruby:** bloques `def ... end` (y forma corta `= expr`), `@campo` para acceso al estado del `struct`, interpolación `"#{expr}"`, predicados `nombre?`, mutación explícita `nombre!`, bloques inlined `do |x| ... end` y `{ |x| ... }`.
2. **Memoria determinista sin GC y sin `<'a>`:** *Mutable Value Semantics* (MVS) en 5 capas:
   - Capa 1: `struct` dueño de sus campos (sin referencias prestadas almacenadas), préstamo inmutable por defecto, `mut` exclusivo, `take` para transferir propiedad, `uses(@campo)` para préstamos parciales.
   - Capa 2: vistas de 2ª clase (`Str`, `Bytes`/`Slice[T]`, `view struct`, `view def`) que viven solo en el stack/registros y jamás escapan a un `struct` normal.
   - Capa 3: regiones léxicas tipadas (`region do |arena|`) como capacidades explícitas para memoria de fase (`NoDrop` $O(1)$, `Drop` $O(D)$).
   - Capa 4: vidas dinámicas mediante `Pool[T]` + `Handle[T]` (8 bytes generacionales) y `Shared[T]` (ARC acíclico estrictamente inmutable).
   - Capa 5: concurrencia estructurada (`task_scope`) y tareas desacopladas (`spawn_detached` con frontera `Isolated`).
3. **Texto ergonómico de alto rendimiento:** separación entre `String` (propio, 24B/12B, `.rodata` + SSO 23B/11B + `\0` gratis + sin subslices compartidos), `Str` (vista 16B/8B con coerción automática desde `String`/`StringBuf`), `StringBuf` (mutable con fusión de interpolación), `Path` y `CStr`.
4. **Composición sin herencia:** `trait` + `impl`, polimorfismo estático por defecto (`x: Drawable`), dinámico explícito (`any Drawable`), suma cerrada (`enum ... via variants`), delegación (`impl T for S via @campo`, `delegate :m to: @campo`) y extensiones léxicas (`extend` + `using`).
5. **Verificación formal nativa en Rust puro (0 dependencias externas):** contratos `requires` / `ensures` / `invariant` / `decreases` y `where` inline, modificadores `verified` / `total` / `pure`, funciones matemáticas `spec def`, bloques `proof { ... }`, frontera `trusted(reason: "...")` y `extern_spec`, sobre un único **VIR funcional puro** (motor exacto LIA + GMI + bitwise + MVS + contraejemplos concretos + `specs.lock`).

---

## 2. Estructura Léxica

### 2.1 Comentarios y Terminadores
- Comentarios de línea: `#` hasta el final de línea (`\n`).
- Terminadores de sentencia: salto de línea (`\n`) o `;`.
- Los saltos de línea se ignoran automáticamente dentro de `(...)`, `[...]` y tras operadores infijos o `,`, `->`, `=`, `|`, `:`.

### 2.2 Palabras Clave Reservadas
```text
module   no_alloc  using    end      def      pub      struct   view
enum     trait     impl     for      via      delegate to       extend
const    type      where    mut      take     uses     any      self
Self     if        elsif    else     then     unless   while    match
when     return    break    next     do       try      or       defer
region   verified  total    pure     spec     trusted  extern_spec
requires ensures   invariant decreases proof  old      forall   in
true     false     nil
```

### 2.3 Identificadores, Sufijos y Sigils
- **Identificador normal:** `[a-z_][a-zA-Z0-9_]*` con sufijo opcional `?` (predicado booleano) o `!` (mutación in-place).
  - *Regla de no-colisión:* `?` como sufijo de un identificador forma parte del nombre del método (`empty?`, `hit_test?`). La propagación de errores sobre `Result` usa siempre el prefijo `try` (jamás `?` sufijo). `Option[T]` usa `T?` en posición de tipo y `?.` / `&.` / `??` en expresiones.
- **Identificador de Tipo / Constante:** `[A-Z][a-zA-Z0-9_]*`.
- **Acceso a campo de instancia:** `@ident` (solo válido dentro de `impl` y `invariant` de `struct`).
- **Símbolo léxico:** `:ident` (usado en `delegate :info, :warn to: @logger`).

### 2.4 Literales
- **Enteros:** decimales (`42`, `10_000`), hexadecimales (`0x0800`), binarios (`0b1010`), con sufijo de tipo opcional (`0_u8`, `10_000_u128`, `1_i64`).
- **Flotantes:** `3.14`, `1.0_f32`.
- **Caracteres:** `'a'`, `'\n'`, `'\0'`.
- **Strings e Interpolación:** `"texto #{expr} más texto"`. Escapes estándar (`\n`, `\r`, `\t`, `\\`, `\"`, `\#`, `\0`). El lexer descompone los strings interpolados en segmentos literales y subexpresiones balanceadas por `{ ... }`.

---

## 3. Gramática Formal (EBNF — Núcleo v0.1)

```ebnf
Program        ::= ModuleHeader? Directive* TopItem* EOF

ModuleHeader   ::= "module" PathIdent Term
Directive      ::= ("no_alloc" | "using" PathIdent) Term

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

ModuleBlock    ::= "module" PathIdent Term Directive* TopItem* "end" Term
ConstDecl      ::= "pub"? "const" Ident ":" Type "=" Expr Term
TypeAliasDecl  ::= "pub"? "type" Ident GenericParams? "=" Type ("where" Expr)? Term

StructDecl     ::= "pub"? "view"? "struct" Ident GenericParams? Term
                   (FieldDecl | InvariantClause)*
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
ImplMember     ::= DelegateDecl | FnDecl
DelegateDecl   ::= "delegate" Symbol ("," Symbol)* "to" ":" FieldRef Term

ExtendDecl     ::= "extend" Type Term FnDecl* "end" Term
ExternSpecDecl ::= "extern_spec" "(" StringLit ")" Term FnDecl* "end" Term

FnDecl         ::= FnModifier* "def" Ident GenericParams? ParamList?
                   ("->" ReturnSpec)?
                   ( "=" Expr Term
                   | Term ContractClause* BlockStmt* "end" Term
                   | Term                  (* solo firma abstracta dentro de trait / extern_spec *)
                   )

FnModifier     ::= "pub" | "verified" | "total" | "pure" | "spec" | "view"
                 | "trusted" ("(" NamedArgList? ")")?

ParamList      ::= "(" (Param ("," Param)* ","?)? ")"
Param          ::= "uses" "(" UsesItem ("," UsesItem)* ")"
                 | ("mut" | "take" | "using")? Ident ":" Type
UsesItem       ::= "mut"? FieldRef

ReturnSpec     ::= Ident ":" Type | Type
ContractClause ::= ("requires" | "ensures" | "invariant" | "decreases") Expr Term

GenericParams  ::= "[" GenericParam ("," GenericParam)* "]"
GenericParam   ::= "const" Ident ":" Type
                 | Ident (":" Type)?

Type           ::= "any" Type
                 | "mut" Type
                 | TypeAtom ("+" TypeAtom)*
TypeAtom       ::= ( PathIdent ("[" TypeArgList "]")?
                   | "(" (Type ("," Type)*)? ")"
                   ) "?"?
TypeArgList    ::= TypeArg ("," TypeArg)*
TypeArg        ::= Expr | Type  (* soporta `FixedArray[UInt8, BLOCK_SIZE * CAPACITY]` *)
```

### 3.1 Sentencias y Expresiones (Precedencia de Menor a Mayor)

| Nivel | Operadores / Formas | Asociatividad |
| :-: | :--- | :--- |
| 1 | `=`, `+=`, `-=`, `*=`, `/=` (asignación, destructuring `a, b = expr`, anotación `x: T = expr`) | Derecha |
| 2 | `or` (fallback de control: `expr or return ...`, `expr or next`, `expr or \|e\| expr`) | Izquierda |
| 3 | `==>` (implicación lógica en contratos/invariantes) | Derecha |
| 4 | `??` (coalescencia sobre `Option`) | Derecha |
| 5 | `\|\|` | Izquierda |
| 6 | `&&` | Izquierda |
| 7 | `==`, `!=`, `<`, `<=`, `>`, `>=` | No asociativo |
| 8 | `..`, `...` (rangos inclusivos/exclusivos, unarios `a..`, `..b`) | No asociativo |
| 9 | `\|` (OR bit a bit) | Izquierda |
| 10 | `^` (XOR bit a bit) | Izquierda |
| 11 | `&` (AND bit a bit) | Izquierda |
| 12 | `<<`, `>>` (shift / append `buf << str`) | Izquierda |
| 13 | `+`, `-` | Izquierda |
| 14 | `*`, `/`, `%` | Izquierda |
| 15 | Prefijos: `!`, `-`, `try`, `take`, `mut` | Derecha |
| 16 | Postfijos: `.m`, `&.m`, `(args)`, `[idx]`, `::Item`, bloques `do \|p\| ... end` / `{ \|p\| ... }` | Izquierda |

---

## 4. Reglas Semánticas del Núcleo v0.1

### 4.1 Propiedad, Préstamos y Vistas (MVS sin `<'a>`)
1. **Un `struct` normal es dueño exclusivo de sus campos:** ningún campo de un `struct` normal puede tener tipo vista (`Str`, `Bytes`, `Slice[T]`, `view struct`).
2. **Parámetros:**
   - `x: T` (sin modificador): préstamo inmutable durante la llamada (cero copias, cero moves).
   - `mut x: T`: préstamo mutable exclusivo (dos argumentos `mut` jamás pueden solaparse).
   - `take x: T`: transfiere la propiedad al llamado (el llamador no puede volver a usar `x`).
3. **Vistas de 2ª clase (`view struct`, `Str`, `Bytes`, `view def`):**
   - Su alcance léxico queda acotado automáticamente a la intersección de los alcances de los argumentos prestados que las originaron.
   - Jamás pueden almacenarse en un `struct` normal, en una colección externa ni devolverse fuera de una función que no reciba su fuente como parámetro.
4. **Bloques vs. Closures:**
   - `do |x| ... end` y `{ |x| ... }` son **bloques inlined no-escapables** por defecto (0 heap, mutan locales del entorno, soportan `break`/`next`/`return`/`try` con RAII).
   - Closures que escapan requieren `|...| ...` con captura por valor/`take`/`Shared`.

### 4.2 Layout de Memoria ABI (x86 / x86-64 / ARM32 / ARM64)
- **`String`:** 24 bytes (64-bit) / 12 bytes (32-bit). Último byte = discriminante (`0..=23` o `0..=11` indica `max_sso - len` → terminador `\0` gratis cuando `len == max_sso`; `0x80` Static `.rodata`; `0x81` Heap Arc; `0x82` Region). Sin subslices compartidos.
- **`Str`:** 16 bytes (64-bit) / 8 bytes (32-bit), `Copy`, `(ptr, len)`. Coerción implícita desde `String` y `StringBuf`.
- **`StringBuf`:** mismo ABI 24B/12B con SBO inline y `.freeze` $O(1)$.
- **`no_alloc`:** prohíbe estáticamente llamar funciones que requieran el allocator global del heap.

### 4.3 Verificación Formal (3 Perfiles)
- **Dev (`dm run` / `dm build`):** contratos compilados como aserciones en runtime (< 200 ms).
- **Verify (`dm verify`):** Verificador formal nativo en Rust puro (`demantoid-verify`: LIA + GMI + bitwise + call-site `requires` + contraejemplos concretos) y certificados opcionales `.vir.txt` (`--emit-cert`).
- **Release Verified (`dm build --verified`):** Verificación formal nativa completa, verificación de `specs.lock` y reporte `dm audit --json` de funciones `trusted` y `extern_spec`.

---

## 5. Arquitectura del Compilador (Rust + LLVM)

```text
crates/
├── demantoid-ast/      # Span, AST completo, pretty-printer y diagnósticos
├── demantoid-lexer/    # Lexer con interpolación de strings y manejo de newlines
├── demantoid-parser/   # Parser descendiente recursivo + Pratt para expresiones
├── demantoid-cli/      # Binario `dm` (`dm parse`, `dm check`, futuro `dm build`/`dm verify`)
└── (próximas fases)
    ├── demantoid-typeck/       # Tipos, traits, MVS & view checker
    ├── demantoid-verify/       # VIR funcional puro -> verificador formal nativo (LIA + GMI + bitwise + MVS)
    └── demantoid-codegen-llvm/ # Generación de IR LLVM (x86 / x86-64 / ARM32 / ARM64)
```
