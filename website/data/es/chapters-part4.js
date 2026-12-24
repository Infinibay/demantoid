// Demantoid Interactive Documentation — Part IV (Chapters 8, 9, 10, 11)
// Safe C FFI & TCB Audit, Real Projects Walkthrough, Testing/Tooling/LSP/CI, and Vendor-Neutral GPU Compute & LLM Primitives
// Auto-loaded before `data/guide.js` via <script src="data/chapters-part4.js"></script>

window.DEMANTOID_CHAPTERS_P4_ES = [
  // ===========================================================================
  // CAPÍTULO 8: C FFI SEGURO DE PRIMERA CLASE Y AUDITORÍA TCB (`dm audit`)
  // ===========================================================================
  {
    slug: "c-ffi-auditoria",
    part: "ecosistema",
    number: 8,
    title: "C FFI Seguro de Primera Clase y Auditoría TCB (`dm audit`)",
    shortTitle: "C FFI y Auditoría TCB",
    level: "Avanzado",
    readMinutes: 15,
    cardSummary:
      "Invoca bibliotecas C11 sin sobrecosto con layouts ABI exactos, cadenas C sin alocaciones, envoltorios RAII deterministas y reportes TCB auditables por máquina.",
    summary:
      "Interoperabilidad nativa con bibliotecas C11 sin sobrecosto: frontera TCB auditable, ABI `#[repr(C)]`, `String.as_cstr` con 0 alocaciones, `extern_spec` con alias `as` y contratos `ensures`, envoltorios RAII (`impl Drop`/`defer`), errores reales de `dm check` y puertas CI con `dm audit --json`.",
    badges: ["C FFI", "#[repr(C)]", "trusted", "dm audit"],
    sections: [
      {
        id: "frontera-tcb",
        title: "El Modelo de Frontera TCB (`extern_spec` + `trusted`)",
        blocks: [
          {
            type: "concept",
            why: "El código C vive fuera de las garantías de tipos, MVS y verificación formal de Demantoid: una sola llamada sin control puede ocultar desbordamientos, fugas o use-after-free.",
            when: "Usa `extern_spec` para cada símbolo C que enlaces y envuelve únicamente la llamada más estrecha hacia C o registros MMIO dentro de `trusted(reason: \"...\")`.",
            how: "`dm audit` recorre todo el grafo de imports, enumera cada `extern_spec` y bloque `trusted` con su `reason:`, y calcula una huella SHA-256 en `specs.lock`."
          },
          {
            type: "p",
            text: "Demantoid aísla toda superficie que el verificador formal no puede demostrar por sí mismo detrás de **dos únicos mecanismos auditables**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`extern_spec(\"lib\", link: \"...\")`:** declara la firma exacta en C, el símbolo real del enlazador (`as \"c_sym\"`), la biblioteca opcional a auto-enlazar y postcondiciones `ensures`.",
              "**`trusted(reason: \"...\") do ... end` (o función `trusted(reason: \"...\")`):** marca la llamada puntual al código externo y exige documentar *por qué* se cumplen las precondiciones de C."
            ]
          },
          {
            type: "p",
            text: "Empieza por la llamada C más simple posible: enlazar `hypot` de la biblioteca matemática estándar `libm`. Observa cómo `link: \"m\"` añade `-lm` automáticamente sin banderas manuales en CLI:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Primera llamada C mínima: `libm.hypot` con auto-link por módulo",
            code: "module FirstCInterop\n\n# 1. Declara la función C; `link: \"m\"` auto-enlaza `-lm` solo para este módulo\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\n# 2. Aísla la única llamada C dentro de un bloque `trusted` mínimo y justificado\npub def hypotenuse(a: Float64, b: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure IEEE-754 math with no pointers or side effects\") do\n    libm.c_hypot(a, b)\n  end\nend\n\ndef main\n  puts \"hypot(3, 4) = #{hypotenuse(3.0, 4.0)}\"  # => 5.0\nend"
          },
          {
            type: "callout",
            kind: "verified",
            title: "`trusted` nunca desactiva tipos ni MVS",
            text: "Incluso dentro de `trusted(reason: \"...\")`, `dm check` sigue aplicando el chequeo estricto de tipos (`String` vs `ffi.CStr`) y la exclusividad mutable de [MVS](#guide/memoria-mvs-no-alloc) (prohibiendo pasar `mut v` dos veces a C). `trusted` solo marca la frontera humana donde el código externo entra en la TCB."
          }
        ]
      },
      {
        id: "abi-c-y-repr-c",
        title: "ABI C11, `#[repr(C)]` y `String.as_cstr` con Cero Alocaciones",
        blocks: [
          {
            type: "concept",
            why: "El compilador puede reordenar campos en structs normales y los slices `StrView` no garantizan terminar en `\\0`; pasar cualquiera de los dos a C a ciegas corrompe memoria.",
            when: "Anota con `#[repr(C)]` todo struct compartido con C, y llama a `.as_cstr` sobre un `String` dueño (o convierte `StrView` vía `.to_string.as_cstr`) cuando C espere `const char *`.",
            how: "`#[repr(C)]` fija el orden y alineación C11 (`Mem.size_of[T]()`), mientras todo `String` dueño guarda un `\\0` terminal nativo para que `.as_cstr -> ffi.CStr` sea O(1) con 0 alocaciones."
          },
          {
            type: "p",
            text: "Demantoid garantiza correspondencia binaria exacta con los tipos estándar de C11 (`<stdint.h>` y `<stddef.h>`) sin serialización ni sobrecosto:"
          },
          {
            type: "table",
            caption: "Correspondencia de tipos ABI entre Demantoid y C11",
            headers: ["Tipo Demantoid", "Tipo C11 equivalente", "Tamaño / ABI", "Notas de uso en FFI"],
            rows: [
              ["`Int8` / `UInt8`", "`int8_t` / `uint8_t`", "1 byte", "Bytes crudos, banderas y buffers."],
              ["`Int16` / `UInt16`", "`int16_t` / `uint16_t`", "2 bytes", "Puertos, cabeceras de red y audio."],
              ["`Int32` / `UInt32`", "`int32_t` / `uint32_t`", "4 bytes", "Descriptores POSIX (`fd`), códigos de retorno (`int`)."],
              ["`Int64` / `UInt64`", "`int64_t` / `uint64_t`", "8 bytes", "Enteros de 64 bits exactos y contadores."],
              ["`Int128` / `UInt128`", "`__int128` / `unsigned __int128`", "16 bytes (align 16)", "Enteros nativos de 128 bits y `AtomicU128` (`CMPXCHG16B`/`CASP`)."],
              ["`Size` / `USize`", "`size_t` / `uintptr_t`", "8 B (64-bit) · 4 B (32-bit)", "Longitudes de buffer y direcciones físicas."],
              ["`Float16` / `BFloat16`", "`_Float16` / `__bf16`", "2 bytes (`half` / `bfloat`)", "Media precisión para ML/gráficos."],
              ["`Float32` / `Float64`", "`float` / `double`", "4 bytes / 8 bytes IEEE 754", "Interoperabilidad directa con `libm` y BLAS."],
              ["`Bool`", "`_Bool` / `bool`", "1 byte", "Valores lógicos `0` / `1`."],
              ["`RawPtr`", "`void *`", "Puntero nativo (`Copy`)", "Handles opacos de C; comprueba siempre `ffi.null?`."],
              ["`ffi.CStr`", "`const char *`", "Puntero NUL-terminado (`Copy`, `std.os.ffi`)", "Cadenas C; obtenido en O(1) zero-alloc mediante `String.as_cstr -> ffi.CStr`."],
              ["`#[repr(C)]` / `#[repr(C, align(N))]` / `#[align(N)]`", "`struct T` / `_Alignas(N) struct T`", "Layout y alineación exacta", "MVS garantiza no-aliasing (`noalias`); consultable vía `Mem.size_of[T]()` y `Mem.align_of[T]()`."]
            ]
          },
          {
            type: "h3",
            text: "1. Pasar y Mutar Structs con `#[repr(C)]`"
          },
          {
            type: "p",
            text: "Anota structs con `#[repr(C)]` para intercambiarlos directamente por valor o por puntero mutable (`mut v: Vec2C`) sin copias:"
          },
          {
            type: "compare",
            leftTitle: "programs/c_lib_demo/counter_c.c (C11)",
            leftLang: "c",
            leftCode: "#include <stdint.h>\n\ntypedef struct DmDemoVec2 {\n  double x;\n  double y;\n} DmDemoVec2;\n\ndouble vec2_dot(const DmDemoVec2 *a, const DmDemoVec2 *b) {\n  return a->x * b->x + a->y * b->y;\n}\n\nvoid vec2_scale(DmDemoVec2 *v, double factor) {\n  v->x *= factor;\n  v->y *= factor;\n}\n\nDmDemoVec2 vec2_add(const DmDemoVec2 *a, const DmDemoVec2 *b) {\n  DmDemoVec2 out = { a->x + b->x, a->y + b->y };\n  return out;\n}",
            rightTitle: "Declaración equivalente en Demantoid (.dm)",
            rightLang: "dm",
            rightCode: "#[repr(C)]\nstruct Vec2C\n  x: Float64\n  y: Float64\nend\n\nextern_spec(\"counter_c\")\n  def dot(a: Vec2C, b: Vec2C) -> Float64 as \"vec2_dot\"\n  def scale!(mut v: Vec2C, factor: Float64) as \"vec2_scale\"\n  def add_vec(a: Vec2C, b: Vec2C) -> Vec2C as \"vec2_add\"\nend\n\n# `scale!` muta `Vec2C` en sitio vía puntero C sin copias;\n# `add_vec` devuelve `Vec2C` de 16 bytes directamente por valor ABI."
          },
          {
            type: "h3",
            text: "2. `String.as_cstr` (0 Alocaciones) vs `StrView.to_string.as_cstr`"
          },
          {
            type: "p",
            text: "Todo `String` dueño (SSO inline, `.rodata` Static, ARC Heap y Region) mantiene un **byte `\\0` terminal nativo**. Como un `StrView` puede ser un sub-slice en medio de otro buffer, `.as_cstr` está prohibido en `StrView` — materializa primero un `String` dueño:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Pasar `String` dueño (0 alloc) frente a `StrView` prestado hacia C `const char *`",
            code: "import std.os.ffi\n\nextern_spec(\"libc\")\n  def c_strlen(s: ffi.CStr) -> Size as \"strlen\"\nend\n\n# Caso A: `String` dueño -> O(1), 0 alocaciones (ya termina en '\\0')\npub def len_owned(name: String) -> Size\n  trusted(reason: \"owned String always carries a trailing NUL byte for this call\") do\n    libc.c_strlen(name.as_cstr)\n  end\nend\n\n# Caso B: `StrView` prestado -> convierte primero a `String` dueño\n# (`view.as_cstr` falla en compilación porque los slices no garantizan '\\0')\npub def len_view(view: StrView) -> Size\n  owned = view.to_string\n  trusted(reason: \"owned.as_cstr guarantees a NUL-terminated buffer for libc strlen\") do\n    libc.c_strlen(owned.as_cstr)\n  end\nend"
          }
        ]
      },
      {
        id: "extern-spec-contratos-autolink",
        title: "Alias `extern_spec` (`as \"c_sym\"`), Contratos FFI (`ensures`) y Auto-Link",
        blocks: [
          {
            type: "concept",
            why: "Las APIs C puras usan prefijos verbosos, dejan sus rangos de retorno sin formalizar y suelen arrastrar flags globales de enlace a binarios que no las necesitan.",
            when: "Usa `as \"c_sym\"` para nombres idiomáticos con `?`/`!`, `ensures` para propagar garantías de C a llamadores `verified`, y `link: \"lib\"` en bindings de bibliotecas.",
            how: "`as` enlaza el símbolo C exacto, `ensures` inyecta axiomas para el verificador y metadatos LLVM `range(...)`, y `link:` añade `-llib` solo si el módulo se importa."
          },
          {
            type: "h3",
            text: "1. Adjuntar Contratos `ensures` a Llamadas POSIX"
          },
          {
            type: "p",
            text: "Cuando una función verificada invoca `open` o `read` de POSIX, las cláusulas `ensures` declaran lo que garantiza el sistema operativo para que las pruebas posteriores cierren:"
          },
          {
            type: "code",
            lang: "dm",
            title: "`extern_spec` POSIX con contratos `ensures` (`examples/06_slab_allocator_and_ffi.dm`)",
            code: "extern_spec(\"libc\")\n  def open(path: ffi.CStr, flags: Int32) -> Int32\n    ensures result >= -1\n  end\n\n  def read(fd: Int32, mut buf: Bytes) -> Int64\n    ensures result == -1 || (0 <= result && result.to_int <= buf.size.to_int)\n  end\n\n  def close(fd: Int32) -> Int32\nend"
          },
          {
            type: "h3",
            text: "2. Alias Idiomáticos `as \"c_sym\"` y Auto-Link Aislado (`link:`)"
          },
          {
            type: "p",
            text: "Combina `as \"c_sym\"` con `link: \"lib\"` para exponer símbolos C con convenciones Demantoid manteniendo las dependencias de enlazado estrictamente aisladas al módulo importado:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Alias de símbolos y auto-link aislado por módulo (`programs/16_c_ffi_library.dm`)",
            code: "# Mutadores idiomáticos `!` mapeados a símbolos C11 reales\nextern_spec(\"counter_c\")\n  def inc!(handle: RawPtr) -> Int64  as \"dm_demo_counter_inc\"\n  def free!(handle: RawPtr)          as \"dm_demo_counter_free\"\nend\n\n# Auto-link aislado: `-lm` se añade SOLO si el programa importa este módulo\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Alias `as \"c_sym\"`:** permite llamar a `counter_c.inc!(@raw)` o `libm.c_hypot(3.0, 4.0)` mientras el enlazador resuelve exactamente `dm_demo_counter_inc` y `hypot`.",
              "**Contratos `ensures` sobre C:** `dm verify` asume `result >= -1` y `result.to_int <= buf.size.to_int` como axiomas en pruebas posteriores, y LLVM 23 los baja como metadatos `range(...)` cuando la firma lo permite. Cada símbolo `extern_spec` aparece en `dm audit` para revisión humana.",
              "**Auto-link aislado por módulo:** `extern_spec(\"ssl\", link: \"ssl\")` (en `std.net.tls`) o `extern_spec(\"sqlite3\", link: \"sqlite3\")` (en `std.data.sqlite`) solo añade `-lssl` o `-lsqlite3` si tu programa realmente importa ese módulo."
            ]
          }
        ]
      },
      {
        id: "raii-handles-y-std-os-ffi",
        title: "Envoltorios RAII Seguros para Handles C Opacos (`RawPtr` + `impl Drop` + `defer`)",
        blocks: [
          {
            type: "concept",
            why: "Exponer punteros `RawPtr` crudos por toda la aplicación provoca fugas ante `return`/`try` tempranos, desreferencias NULL y errores catastróficos de double-free.",
            when: "Envuelve todo handle C de heap o del SO (`FILE*`, `sqlite3*`, `SSL*`, structs C propios) en un struct dueño con `impl Drop`, y usa `defer` para descriptores locales efímeros.",
            how: "Guarda `raw: RawPtr` en privado, comprueba `ffi.null?(@raw)` antes de cada llamada C, limpia `@raw = ffi.null` en un `close!` idempotente e invoca `close!` desde `impl Drop`."
          },
          {
            type: "p",
            text: "Sigue esta **receta determinista de 5 pasos** para envolver cualquier handle C opaco sin fugas ni *double-free*:"
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Encapsula `RawPtr` dentro de un `struct` dueño** (no filtres punteros crudos en tu API pública).",
              "**Comprueba `ffi.null?(@raw)`** en cada método antes de cruzar la frontera C.",
              "**Aísla cada llamada C** dentro de un bloque `trusted(reason: \"...\")` lo más pequeño posible.",
              "**Convierte cadenas/buffers de salida de forma NULL-safe** usando `ffi.from_cstr`, `ffi.string_from_ptr` o `ffi.bytes_from_ptr`.",
              "**Garantiza limpieza idempotente con `impl Drop` (o `defer`)**, asignando `@raw = ffi.null` justo tras liberar."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Envoltorio RAII seguro `Counter` sobre `DmDemoCounter*` (basado en `programs/16_c_ffi_library.dm`)",
            code: "module CounterWrapper\nimport std.os.ffi\n\nextern_spec(\"counter_c\")\n  def create(label: ffi.CStr, initial: Int64, step: Int64) -> RawPtr as \"dm_demo_counter_create\"\n  def inc!(handle: RawPtr) -> Int64                                  as \"dm_demo_counter_inc\"\n  def label(handle: RawPtr) -> ffi.CStr                              as \"dm_demo_counter_label\"\n  def free!(handle: RawPtr)                                          as \"dm_demo_counter_free\"\nend\n\npub struct Counter\n  raw: RawPtr\nend\n\n# RAII determinista: libera el handle incluso ante `return` temprano o `try`\nimpl Drop for Counter\n  def drop!\n    close!\n  end\nend\n\nimpl Counter\n  pub def open(label: StrView, initial: Int64, step: Int64) -> Counter\n    owned_label = label.to_string\n    ptr = trusted(reason: \"dm_demo_counter_create copies NUL-terminated label and returns owned handle\") do\n      counter_c.create(owned_label.as_cstr, initial, step)\n    end\n    Counter.new(raw: ptr)\n  end\n\n  pub def open? -> Bool = !ffi.null?(@raw)\n\n  pub def inc! -> Int64\n    return 0 if ffi.null?(@raw)\n    trusted(reason: \"@raw is checked non-null before calling dm_demo_counter_inc\") do\n      counter_c.inc!(@raw)\n    end\n  end\n\n  pub def label -> String\n    return \"\" if ffi.null?(@raw)\n    trusted(reason: \"dm_demo_counter_label returns a NUL-terminated buffer owned by DmDemoCounter\") do\n      ffi.from_cstr(counter_c.label(@raw))\n    end\n  end\n\n  # Idempotente: llamar a `close!` manualmente (o vía `defer`) seguido de `drop!` nunca hace double-free\n  pub def close!\n    if !ffi.null?(@raw)\n      trusted(reason: \"dm_demo_counter_free releases the opaque C handle at most once\") do\n        counter_c.free!(@raw)\n      end\n      @raw = ffi.null\n    end\n  end\nend"
          },
          {
            type: "h3",
            text: "Acotado Defensivo de Límites Antes de `trusted` (`std.os.ffi`)"
          },
          {
            type: "p",
            text: "Al envolver funciones C sobre buffers como `memcmp`, aplica invariantes de longitud en código Demantoid seguro **antes** de entrar a `trusted`. Este es el patrón exacto de `std/os/ffi.dm`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Acotado defensivo en `std/os/ffi.dm` (`c_memcmp`)",
            code: "extern_spec(\"libc\")\n  def ffi_c_memcmp(a: RawPtr, b: RawPtr, n: Size) -> Int32 as \"memcmp\"\nend\n\npub def c_memcmp(a: Bytes, b: Bytes, n: Size) -> Int32\n  max_a = a.size\n  max_b = b.size\n  limit = if max_a < max_b then max_a else max_b end\n  cmp_n = if n < limit then n else limit end\n  return 0_i32 if cmp_n == 0_u64\n  trusted(reason: \"cmp_n is bounded by min(a.size, b.size) before calling libc memcmp\") do\n    libc.ffi_c_memcmp(a.as_ptr, b.as_ptr, cmp_n)\n  end\nend"
          }
        ]
      },
      {
        id: "errores-frontera-ffi",
        title: "¿Qué Pasa Cuando Rompes las Reglas FFI?",
        blocks: [
          {
            type: "concept",
            why: "Detectar errores de ABI y aliasing antes de enlazar evita corrupción silenciosa de memoria, mientras marcar bloques `trusted` sin razón frena escapes indocumentados.",
            when: "Ejecuta `dm check` en cada edición (o vía `dm lsp`) y corre `dm audit` en cada pull request que modifique `extern_spec` o `trusted`.",
            how: "`dm check` rechaza tipos incompatibles (`String` vs `CStr`) y alias `mut` duplicados incluso dentro de `trusted`; `dm audit` marca todo `trusted` sin `reason:` como `<unspecified>`."
          },
          {
            type: "p",
            text: "Estos son tres errores habituales en la frontera FFI a la izquierda y los diagnósticos reales de `dm check` y `dm audit` a la derecha:"
          },
          {
            type: "compare",
            leftTitle: "Errores comunes en frontera FFI (.dm)",
            leftLang: "dm",
            leftCode: "# Error 1: pasar `String` donde C exige `ffi.CStr` (falta `.as_cstr`)\ndef open_bad(path: String) -> Int32\n  trusted(reason: \"open\") do\n    libc.c_open(path, 0_i32)\n  end\nend\n\n# Error 2: aliasing mutable hacia C (viola MVS aun dentro de `trusted`)\ndef bad_alias(mut v: Vec2C)\n  trusted(reason: \"calling C swap\") do\n    counter_c.swap_vecs!(mut v, mut v)\n  end\nend\n\n# Mala práctica 3: `trusted` sin `reason:` (marcado por `dm audit`)\ndef sin_justificacion(x: Float64, y: Float64) -> Float64\n  trusted do\n    libm.c_hypot(x, y)\n  end\nend",
            rightTitle: "Salidas reales de `dm check` y `dm audit`",
            rightLang: "text",
            rightCode: "$ dm check ffi_arg_mismatch.dm\nerror: type mismatch for argument `path` in call to `c_open`: expected `CStr`, found `String`\n  --> ffi_arg_mismatch.dm:9:17\n   |\n  9|     libc.c_open(path, 0_i32)\n   |                 ^^^^\n\n$ dm check ffi_mut_aliasing.dm\nerror: cannot pass `mut v` more than once in the same call (mutable aliasing violates MVS exclusive mutability)\n  --> ffi_mut_aliasing.dm:14:33\n   |\n 14|     counter_c.swap_vecs!(mut v, mut v)\n   |                                 ^^^^^\n\n$ dm audit ffi_no_reason_audit.dm\nTCB Audit Report for ffi_no_reason_audit.dm (module=FfiAuditDemo)\n  trusted/extern TCB: 2 entries\n    - [extern_spec] libm::c_hypot: external C/FFI contract from `libm` (alias `hypot`), link: -lm\n    - [trusted_block] sin_justificacion: <unspecified>"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Política recomendada en CI: cero `<unspecified>` y `specs.lock` obligatorio",
            text: "Aunque el parser permite escribir `trusted do ... end` sin `reason:` durante prototipado rápido, `dm audit` registra inmediatamente `\"reason\": \"<unspecified>\"` y cambia el `specs_hash`. En proyectos reales, combina `dm verify --check-lock specs.lock` con un chequeo `jq` sobre `dm audit --json` para prohibir cualquier bloque `trusted` sin justificación revisada."
          }
        ]
      },
      {
        id: "compilacion-y-auditoria-tcb",
        title: "Compilación con C (`--c-src`, `-L`, `-l`) y Auditoría CI (`dm audit --json`)",
        blocks: [
          {
            type: "concept",
            why: "Mantener proyectos mixtos Demantoid + C no debería requerir Makefiles frágiles ni búsquedas manuales para auditar las fronteras de confianza críticas en seguridad.",
            when: "Usa `--c-src`, `-L` y `-l` al enlazar código C11 local o librerías nativas, y ejecuta `dm audit --json` en CI para controlar el presupuesto TCB automáticamente.",
            how: "`dm build`/`run`/`bench` compila archivos `.c` con Clang y combina los flags `link:` de cada módulo; `dm audit --json` emite entradas estructuradas y un `specs_hash` SHA-256."
          },
          {
            type: "p",
            text: "`dm build`, `dm run` y `dm bench` compilan fuentes C11 adicionales con `--c-src <archivo.c>`, añaden rutas de búsqueda con `-L <dir>` y enlazan bibliotecas externas con `-l <lib>`, aplicando además automáticamente cualquier `link: \"...\"` declarado en `extern_spec`:"
          },
          {
            type: "code",
            lang: "bash",
            title: "Compilar y ejecutar con fuentes C11 y librerías nativas",
            code: "# 1. Compilar y ejecutar `programs/16_c_ffi_library.dm` enlazando `counter_c.c` (`-lm` es automático)\ndm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm\n# === Program 16: Real C11 Library + std.os.ffi Aliasing & Auto-Link Demo ===\n#   [OK] std.os.ffi aliased libc & memory helpers (pid=1257402)\n#   [OK] Counter C handle wrapper (aliased symbols): requests_total = 150\n#   [defer] Counter deterministically freed (open?=false)\n#   [OK] Vec2 #[repr(C)] + libm auto-link (-lm): hypot(3,4)=5.0, hypot(5,12)=13, v3=(9.5, 9)\n# ALL C FFI LIBRARY TESTS PASSED!\n\n# 2. Enlazar contra librerías nativas en directorios personalizados\ndm build -L /usr/local/lib -l mylib --c-src csrc/bridge.c src/app.dm -o bin/app"
          },
          {
            type: "p",
            text: "A continuación se muestra la **salida real exacta** de `dm audit` en modo humano y en modo `--json` sobre `examples/06_slab_allocator_and_ffi.dm`:"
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
            title: "Puerta de seguridad TCB automatizada en CI con `dm audit --json` + `jq`",
            code: "# 1. Generar reporte JSON auditable de todo el grafo de imports\ndm audit examples/06_slab_allocator_and_ffi.dm --json > tcb_report.json\n\n# 2. Fallar si existe algún `trusted` sin `reason:` (<unspecified>)\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' tcb_report.json\n\n# 3. Fallar si el número de entradas TCB supera el presupuesto aprobado\njq -e '.tcb_entries | length <= 6' tcb_report.json"
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué `owned.as_cstr` puede pasar un `String` dueño a funciones C con 0 alocaciones en el heap?",
        options: [
          "Porque Demantoid copia el texto en un buffer global estático compartido",
          "Porque todo `String` dueño mantiene un byte `\\0` terminal nativo en su representación en memoria",
          "Porque las funciones C aceptan punteros sin terminador nulo",
          "Porque `ffi.CStr` activa automáticamente el recolector de basura"
        ],
        answerIndex: 1,
        explanation:
          "El layout nativo de todo `String` dueño incluye un `\\0` terminal, permitiendo exponer un `const char *` (`ffi.CStr`) en tiempo O(1) y con 0 `malloc`. (Los slices `StrView` no garantizan `\\0` y deben convertirse vía `.to_string.as_cstr`.)"
      },
      {
        question: "¿Qué ocurre si un bloque `trusted` se escribe sin `reason: \"...\"` y se ejecuta `dm audit`?",
        options: [
          "`dm audit` lo ignora y no lo incluye en el reporte",
          "`dm audit` lo reporta explícitamente con `reason` igual a `<unspecified>` y altera la huella `specs_hash`",
          "El compilador lo convierte automáticamente en una función `verified total`",
          "Solo afecta a compilación para Wasm32"
        ],
        answerIndex: 1,
        explanation:
          "Cada bloque `trusted` entra en la TCB reportada por `dm audit` (tanto en texto como en `--json`); omitir `reason:` aparece como `<unspecified>`, facilitando que CI lo rechace."
      },
      {
        question: "¿Qué garantiza envolver un `RawPtr` de C con `impl Drop` y poner `@raw = ffi.null` dentro de `close!`?",
        options: [
          "Libera el recurso de forma determinista incluso con `return` temprano o `try`, y evita *double-free* si `close!` se llama manualmente antes del `drop!`",
          "Desactiva las comprobaciones de tipos de `dm check`",
          "Hace que el handle C sea seguro para compartir sin `Mutex` entre hilos",
          "Elimina la necesidad de declarar `extern_spec`"
        ],
        answerIndex: 0,
        explanation:
          "RAII ejecuta `drop!` al salir de cualquier ámbito léxico, y asignar `@raw = ffi.null` después de `free!` garantiza que `close!` sea 100% idempotente."
      },
      {
        question: "¿Cuándo añade el compilador `-lm` si un módulo de `std/` declara `extern_spec(\"libm\", link: \"m\")`?",
        options: [
          "Siempre en todos los binarios Demantoid, aunque no usen matemáticas",
          "Solo si el programa (directa o transitivamente) importa el módulo que contiene ese `extern_spec`",
          "Nunca; el usuario siempre debe pasar `-lm` manualmente en CLI",
          "Solo cuando se pasa el flag `--fast-math`"
        ],
        answerIndex: 1,
        explanation:
          "El auto-link está aislado por módulo importado: únicamente se añaden las banderas `-l<lib>` de los módulos realmente presentes en el grafo de dependencias."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 9: RECORRIDO PROFUNDO POR LOS 6 PROYECTOS Y LOS 29 PROGRAMAS
  // ===========================================================================
  {
    slug: "proyectos-reales",
    part: "ecosistema",
    number: 9,
    title: "Recorrido Profundo: los 6 Proyectos de `examples/` y los 29 Programas de `programs/`",
    shortTitle: "Proyectos Reales",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Recorre 6 arquitecturas de referencia que demuestran 49 teoremas formales—desde HTTP zero-copy y UART bare-metal hasta un ledger verificado—más el mapa de los 29 programas ejecutables.",
    summary:
      "Análisis arquitectónico guiado de los 6 diseños oficiales en `examples/` (49 teoremas probados en total: HTTP zero-copy, ledger financiero, UI/grafo con `Pool`, UART bare-metal `no_alloc`, parser Ethernet/IPv4/UDP y slab allocator + FFI) más el mapa completo y categorizado de los 29 programas ejecutables en `programs/`.",
    badges: ["6 Ejemplos", "29 Programas", "49 Teoremas"],
    sections: [
      {
        id: "mapa-ejemplos",
        title: "Mapa Arquitectónico de los 6 Proyectos Oficiales (`examples/`)",
        blocks: [
          {
            type: "p",
            text: "La carpeta `examples/` contiene **6 diseños de referencia completos** que abarcan desde un servidor web concurrente hasta firmware *bare-metal* `no_alloc` y un *slab allocator* con tokens lineales. Juntos demuestran **49 teoremas formales** sin una sola dependencia SMT externa:"
          },
          {
            type: "table",
            caption: "Resumen verificado de los 6 proyectos oficiales en `examples/`",
            headers: ["Archivo", "Dominio", "Modo", "Teoremas (`dm verify`)", "TCB (`dm audit`)", "Técnicas clave"],
            rows: [
              ["`01_http_mini_server.dm`", "Backend Web", "Estándar", "— (chequeado MVS)", "0 entradas", "`view struct`, `mut String <<`, `region`, `task_scope`, `spawn_detached`."],
              ["`02_verified_ledger.dm`", "Finanzas / Formal", "Estándar", "**9/9 PROVED**", "**0 entradas**", "`PositiveU64`, `BasisPoints`, `transfer!` MVS, `.to_u64_exact`, `spec def` + `proof`."],
              ["`03_graph_and_ui_traits.dm`", "UI / Grafos", "Estándar", "— (chequeado MVS)", "0 entradas", "`trait`, `via @audit`, `delegate`, `any Drawable`, `enum via variants`, `Pool[T]`, `uses(@config)`."],
              ["`04_baremetal_uart_ringbuf.dm`", "Embebido / Driver", "**`no_alloc`**", "**16/16 PROVED**", "3 (`trusted_fn` MMIO)", "`FixedRingBuf[T: Copy, N]`, invariantes de struct, `#[repr(C)] Pl011Regs`, `on_rx_irq!` acotado."],
              ["`05_zero_copy_packet_parser.dm`", "Red / Kernel", "**`no_alloc`**", "**7/7 PROVED**", "**0 entradas**", "`view struct` encadenados (Ethernet → IPv4 → UDP), `const` de módulo, `read_be_u16/u32`."],
              ["`06_slab_allocator_and_ffi.dm`", "Sistemas / Allocator", "Estándar", "**17/17 PROVED**", "6 (`libc` + `trusted`)", "`FixedSlab[BLOCK_SIZE, CAPACITY]`, `BlockToken` lineal (`take`), `forall k in 0...i`, `with_cstr` + `defer`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Comandos reales de validación y verificación sobre `examples/`",
            code: "# Comprobar tipos, MVS, vistas, traits y reglas `no_alloc` en los 6 ejemplos\ndm check examples/01_http_mini_server.dm examples/02_verified_ledger.dm \\\n         examples/03_graph_and_ui_traits.dm examples/04_baremetal_uart_ringbuf.dm \\\n         examples/05_zero_copy_packet_parser.dm examples/06_slab_allocator_and_ffi.dm\n\n# Demostrar los 49 teoremas formales nativos\ndm verify examples/02_verified_ledger.dm         # VERIFIED ... theorems=9/9,  verifier=PASS, tcb_entries=0\ndm verify examples/04_baremetal_uart_ringbuf.dm  # VERIFIED ... theorems=16/16, verifier=PASS, tcb_entries=3\ndm verify examples/05_zero_copy_packet_parser.dm # VERIFIED ... theorems=7/7,  verifier=PASS, tcb_entries=0\ndm verify examples/06_slab_allocator_and_ffi.dm  # VERIFIED ... theorems=17/17, verifier=PASS, tcb_entries=6"
          }
        ]
      },
      {
        id: "ejemplo-01-http",
        title: "01 · Servidor HTTP Zero-Copy (`examples/01_http_mini_server.dm`)",
        blocks: [
          {
            type: "p",
            text: "Este ejemplo muestra cómo construir un servidor HTTP de alto rendimiento con sintaxis tan limpia como Ruby pero con **cero copias durante el parseo**, **cero pausas de GC** y **cero anotaciones de lifetime `<'a>`**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`view struct HttpRequest`:** almacena slices `StrView` (`method`, `path`, `auth_token`, `body`) apuntando directamente al buffer de red de entrada. Al ser una vista de segunda clase, vive en el stack/registros y el compilador prohíbe guardarla en colecciones persistentes.",
              "**`mut out = String.with_capacity(...)` + `out << \"<li>...\"`:** renderiza HTML fusionando la interpolación directamente en el `String` mutable pre-dimensionado (COW + SSO inline, 0 `String` temporales) y lo retorna directamente sin conversión extra.",
              "**`Map[String, Session].get(tok)`:** la búsqueda heterogénea acepta directamente el `StrView` prestado del header `Authorization: Bearer ...` sin alocar un `String` temporal.",
              "**`region do |arena|` + `task_scope` + `spawn_detached`:** los parámetros de query se alocan en una arena ligada al request que se libera entera al salir; `task_scope` ejecuta el render HTML y las métricas en paralelo prestando `req`, `params` y `catalog` sin clonar; y `spawn_detached(take log_entry)` envía telemetría ligera en segundo plano liberando el buffer crudo de la petición."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/01_http_mini_server.dm`",
            code: "view struct HttpRequest\n  method: StrView\n  path: StrView\n  auth_token: StrView?\n  body: StrView\nend\n\ndef handle_connection(\n  raw_frame: StrView,\n  sessions: Map[String, Session],\n  catalog: Slice[Product],\n  mut audit_log: Channel[Shared[String]]\n) -> Result[HttpResponse, ParseError]\n  req = try parse_request(raw_frame)          # 0 alocaciones, 0 <'a>\n  session = if tok = req.auth_token then sessions.get(tok) else nil end\n  user_label: StrView = session&.user_id ?? \"Invitado\"\n\n  region do |arena|\n    params = decode_query_params(req.path, using: arena)\n\n    # Hilos estructurados prestan `req`, `params` y `catalog` sin clonar\n    html, metrics_tag = task_scope do |s|\n      t_html = s.spawn { render_catalog(user_label, catalog) }\n      t_meta = s.spawn { \"path=#{req.path} params=#{params.size}\" }\n      (t_html.join, t_meta.join)\n    end\n\n    log_entry = Shared.new(\"#{req.method} #{metrics_tag} user=#{user_label}\")\n    spawn_detached(take log_entry) { |msg| audit_log.send!(msg) }\n\n    Ok(HttpResponse.new(status: 200, content_type: \"text/html; charset=utf-8\", body: take html))\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-02-ledger",
        title: "02 · Motor Financiero Verificado (`examples/02_verified_ledger.dm`) — 9/9 PROVED",
        blocks: [
          {
            type: "p",
            text: "Este módulo demuestra la sinergia perfecta entre **tipos de refinamiento (`where`)**, **exclusividad MVS**, **aritmética de ancho extendido** y **lemas inductivos sobre secuencias** — todo con **0 entradas TCB** (`tcb_entries=0`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Tipos de dominio `PositiveU64` y `BasisPoints`:** codifican `self > 0` y `self <= 10_000` (0.00%..100.00%) en el sistema de tipos.",
              "**`safe_div`:** descarta explícitamente `!(a == Int64::MIN && b == -1)` para evitar traps de hardware (`SIGFPE` / `#DE`).",
              "**`transfer!(mut from, mut to, amount)`:** gracias a MVS, llamar `transfer!(mut a, mut a, 10)` es ilegal en compilación; el verificador demuestra conservación exacta (`from.balance + to.balance == old(...)`) y atomicidad ante `Err(_)` sin escribir `requires from != to`.",
              "**`compute_fee`:** realiza `(amount.to_u128 * bps.to_u128) / 10_000_u128` sin overflow intermedio y estrecha con `.to_u64_exact`, probando que `fee <= amount <= UInt64::MAX` sin truncamiento.",
              "**`Ledger.transfer_by_index!` + `spec def total_supply` + `proof`:** al operar sobre un `Array[Account]` por índices `i, j` (donde sí podrían coincidir), el contrato exige `i != j` y cierra la conservación global con `Seq.lemma_sum_two_updates` (borrado en runtime).",
              "**Frontera «Parse, Don't Validate» (`parse_positive_amount`):** convierte texto externo `StrView` en `PositiveU64` usando un `if val > 0` normal sin `trusted`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/02_verified_ledger.dm` (`dm verify` → 9/9 PROVED)",
            code: "type PositiveU64 = UInt64 where self > 0\ntype BasisPoints = UInt64 where self <= 10_000\n\nverified total def compute_fee(amount: UInt64, bps: BasisPoints) -> fee: UInt64\n  ensures fee <= amount\n  ensures fee.to_int == (amount.to_int * bps.to_int) / 10_000\n\n  wide = (amount.to_u128 * bps.to_u128) / 10_000_u128\n  wide.to_u64_exact\nend\n\nimpl Ledger\n  spec def total_supply -> Int\n    @accounts.view.map(|a| a.balance.to_int).sum\n  end\n\n  verified total def transfer_by_index!(i: Size, j: Size, amount: PositiveU64) -> res: Result[Unit, TransferError]\n    requires i < @accounts.size && j < @accounts.size\n    requires i != j\n    ensures  total_supply == old(total_supply)\n\n    from_acc = @accounts[i]\n    to_acc   = @accounts[j]\n    return Err(TransferError::AccountFrozen) if from_acc.frozen || to_acc.frozen\n    return Err(TransferError::InsufficientFunds) if from_acc.balance < amount\n    new_to = to_acc.balance.checked_add(amount) or return Err(TransferError::BalanceOverflow)\n\n    @accounts[i].balance = from_acc.balance - amount\n    @accounts[j].balance = new_to\n\n    proof {\n      Seq.lemma_sum_two_updates(@accounts.view, i, -amount.to_int, j, amount.to_int)\n    }\n    Ok(Unit)\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-03-grafo-ui",
        title: "03 · Grafo de Escena UI, Traits y Composición sin Herencia (`examples/03_graph_and_ui_traits.dm`)",
        blocks: [
          {
            type: "p",
            text: "Las interfaces gráficas con árboles padre-hijo y widgets heterogéneos suelen ser el punto más doloroso en lenguajes sin GC (en Rust obligan a `Rc<RefCell<T>>` o a pelear con el *borrow checker*). Este ejemplo muestra cómo Demantoid lo resuelve con elegancia:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Composición sin herencia:** `Button` reutiliza estado y métodos de `AuditInfo` y `Logger` en una sola línea con `impl Timestamped for Button via @audit` y `delegate :info, :warn to: @logger`.",
              "**Tres modos de polimorfismo conviviendo:** estático por defecto (`item: Drawable`), suma cerrada sin vtable ni heap (`enum UiElement = Button | Label` + `impl Drawable for UiElement via variants`) y colección abierta para plugins (`Array[any Drawable]`).",
              "**Árbol con puntero al padre sin ciclos:** `SceneTree` guarda todos los nodos en un `Pool[SceneNode]` contiguo y los enlaza mediante `Handle[SceneNode]` de 8 bytes con generación.",
              "**Préstamo parcial `uses(@config)`:** permite llamar a `apply_theme_to(mut node)` mientras `@nodes.each_mut` muta los nodos, porque el compilador sabe que `@config` y `@nodes` son campos disjuntos."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/03_graph_and_ui_traits.dm`",
            code: "# Composición limpia sin clases base\nimpl Timestamped for Button via @audit\n\nimpl Button\n  delegate :info, :warn to: @logger\n  def valid_label? -> Bool = !@label.blank?   # vía `extend StrView` + `using TextExt`\nend\n\n# Suma cerrada sin vtable vs colección abierta con `any`\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants\n\ndef build_plugin_toolbar(btn: Button, lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend\n\n# Préstamo parcial `uses(@config)`: disjunto de `mut @nodes`!\nimpl SceneTree\n  pub def apply_theme_to(uses(@config), mut node: SceneNode)\n    if @config.dark_mode\n      # ajusta contraste usando `@config.scale`\n    end\n  end\n\n  pub def refresh_all!\n    @nodes.each_mut { |node| apply_theme_to(mut node) }\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-04-uart",
        title: "04 · Driver UART PL011 Bare-Metal `no_alloc` (`examples/04_baremetal_uart_ringbuf.dm`) — 16/16 PROVED",
        blocks: [
          {
            type: "p",
            text: "Este driver para un periférico UART ARM PL011 demuestra que Demantoid funciona a nivel de firmware y kernel con **cero alocaciones dinámicas** (`no_alloc`), **latencia acotada** en interrupciones IRQ y **16/16 teoremas formales**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Directiva `no_alloc`:** el compilador rechaza en tiempo de compilación cualquier uso de heap o `String` dinámico en el módulo.",
              "**`FixedRingBuf[T: Copy, const N: Size]`:** mantiene tres invariantes de struct verificados (`N > 0 && N <= 65_536`, `@head < N`, `@len <= N`). En `push!`, evita el operador `%` no lineal calculando `dist = N - @head` y `tail = if @len < dist then @head + @len else @len - dist end`, de modo que `dm verify` prueba `tail < N` en milisegundos y LLVM elimina el *bounds-check*.",
              "**Registros MMIO tipados (`#[repr(C)] Pl011Regs`):** separa registros de lectura/escritura (`MmioReg[UInt32]`) de registros de solo lectura (`MmioReadReg[UInt32]`) con semántica `volatile`.",
              "**TCB mínima (3 entradas):** solo los 3 accesores físicos (`regs_write_dr`, `regs_read_fr`, `regs_read_dr`) son `trusted`. La rutina de interrupción `verified total def on_rx_irq!` limita el drenado a `32.times` para garantizar terminación y latencia acotada."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/04_baremetal_uart_ringbuf.dm` (`dm verify` → 16/16 PROVED)",
            code: "module BareMetalUart\n  no_alloc\n\nstruct FixedRingBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  head: Size\n  len: Size\n\n  invariant N > 0 && N <= 65_536\n  invariant @head < N\n  invariant @len <= N\nend\n\nimpl[T: Copy, const N: Size] FixedRingBuf[T, N]\n  verified total def push!(byte: T) -> pushed: Bool\n    ensures pushed  ==> (@len == old(@len) + 1)\n    ensures !pushed ==> (@len == old(@len))\n\n    return false if @len == N\n    dist = N - @head\n    tail = if @len < dist then @head + @len else @len - dist end\n    @data[tail] = byte    # `tail < N` probado -> 0 bounds-check en runtime\n    @len += 1\n    true\n  end\nend\n\n#[repr(C)]\nstruct Pl011Regs\n  dr: MmioReg[UInt32]       # 0x00 Data Register\n  _pad: FixedArray[UInt32, 5]\n  fr: MmioReadReg[UInt32]   # 0x18 Flag Register (solo lectura)\nend\n\n# Rutina de interrupción (IRQ): O(1), 0 heap, terminación probada\nverified total def on_rx_irq!\n  32.times do\n    break if (regs_read_fr & UART_FR_RXFE) != 0\n    @rx_buf.push!(regs_read_dr)\n  end\nend"
          }
        ]
      },
      {
        id: "ejemplo-05-packet",
        title: "05 · Parser Zero-Copy Ethernet/IPv4/UDP (`examples/05_zero_copy_packet_parser.dm`) — 7/7 PROVED",
        blocks: [
          {
            type: "p",
            text: "Los parsers de protocolos de red son fuente histórica de vulnerabilidades críticas (lecturas fuera de límites tipo *Heartbleed*). Este módulo `no_alloc` con **0 entradas TCB** encadena tres `view struct` sobre el buffer DMA crudo de la NIC y demuestra matemáticamente que **ningún índice ni slice puede exceder el tamaño real del paquete**:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Constantes de módulo (`ETH_HEADER_LEN = 14`, `ETHERTYPE_IPV4 = 0x0800`, `IP_PROTO_UDP = 17`, `UDP_HEADER_LEN = 8`):** inyectadas directamente en el entorno del verificador formal.",
              "**Lectores big-endian verificados (`read_be_u16`, `read_be_u32`):** declaran `requires offset + 2 <= buf.size` y `requires offset + 4 <= buf.size`; cada *call-site* debe demostrar esa precondición estáticamente.",
              "**Validación de campos forjados en IPv4 y UDP:** `parse_ipv4` comprueba `ihl < 20 || ihl > pkt.size` y `total_len < ihl || total_len > pkt.size` antes de devolver `pkt[ihl..total_len]`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/05_zero_copy_packet_parser.dm` (`dm verify` → 7/7 PROVED)",
            code: "module NetPacketParser\n  no_alloc\n\nconst ETH_HEADER_LEN: Size   = 14\nconst ETHERTYPE_IPV4: UInt16 = 0x0800\nconst IP_PROTO_UDP: UInt8    = 17\nconst UDP_HEADER_LEN: Size   = 8\n\nverified total def read_be_u16(buf: Bytes, offset: Size) -> UInt16\n  requires offset + 2 <= buf.size\n  (buf[offset].to_u16 << 8) | buf[offset + 1].to_u16\nend\n\nverified total def parse_ipv4(pkt: Bytes) -> Result[Ipv4Packet, NetError]\n  return Err(NetError::InvalidIpv4Header) if pkt.size < 20\n  version = pkt[0] >> 4\n  ihl     = (pkt[0] & 0x0F).to_size * 4\n  return Err(NetError::InvalidIpv4Header) if version != 4 || ihl < 20 || ihl > pkt.size\n\n  total_len = read_be_u16(pkt, 2).to_size\n  return Err(NetError::InvalidIpv4Header) if total_len < ihl || total_len > pkt.size\n\n  Ok(Ipv4Packet.new(\n    ihl_bytes: ihl, protocol: pkt[9],\n    src_ip: read_be_u32(pkt, 12), dst_ip: read_be_u32(pkt, 16),\n    payload: pkt[ihl..total_len]\n  ))\nend\n\nverified total def inspect_dns_query(nic_frame: Bytes) -> Result[UdpDatagram, NetError]\n  eth = try parse_ethernet(nic_frame)\n  return Err(NetError::UnsupportedEthertype) unless eth.ethertype == ETHERTYPE_IPV4\n  ip  = try parse_ipv4(eth.payload)\n  return Err(NetError::NotUdp) unless ip.protocol == IP_PROTO_UDP\n  Ok(try parse_udp(ip.payload))\nend"
          }
        ]
      },
      {
        id: "ejemplo-06-slab-ffi",
        title: "06 · Slab Allocator Determinista + FFI POSIX (`examples/06_slab_allocator_and_ffi.dm`) — 17/17 PROVED",
        blocks: [
          {
            type: "p",
            text: "El sexto proyecto combina **verificación formal avanzada** (17/17 teoremas sobre un allocator propio con bucle `while` cuantificado y tokens lineales) con **C FFI POSIX limpio** (`open`/`read`/`close` + `Path.with_cstr` + `defer`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]`:** aloca un bloque contiguo `FixedArray[UInt8, BLOCK_SIZE * CAPACITY]` con aritmética en `const` generics y demuestra `@free_count == @used.view.count(|u| !u)`.",
              "**Token lineal `BlockToken` + `take tok`:** al no implementar `Copy`, pasar `take tok` a `free!` consume el token en compilación — haciendo **imposibles el *double-free* y el *use-after-free***.",
              "**Bucle `while` verificado con `forall k in 0...i`:** usa rango semiabierto `0...i` y medida `decreases CAPACITY - i` para demostrar que si `@free_count > 0` siempre encuentra un slot libre.",
              "**Acceso zero-copy `bytes_mut!` y C FFI con `defer`:** expone el bloque como `mut Bytes` sin punteros crudos y lee archivos POSIX con `path.with_cstr` (0 `malloc`) cerrando `fd` determinísticamente mediante `defer`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Extracto clave de `examples/06_slab_allocator_and_ffi.dm` (`dm verify` → 17/17 PROVED)",
            code: "struct FixedSlab[const BLOCK_SIZE: Size, const CAPACITY: Size]\n  memory: FixedArray[UInt8, BLOCK_SIZE * CAPACITY]\n  used: FixedArray[Bool, CAPACITY]\n  free_count: Size\n\n  invariant BLOCK_SIZE >= 8 && CAPACITY > 0\n  invariant @free_count <= CAPACITY\n  invariant @free_count == @used.view.count(|u| !u)\nend\n\nstruct BlockToken\n  index: Size\nend\n\nimpl[const BLOCK_SIZE: Size, const CAPACITY: Size] FixedSlab[BLOCK_SIZE, CAPACITY]\n  verified total def alloc! -> res: BlockToken?\n    ensures match res\n      when Some(tok) then tok.index < CAPACITY && @used[tok.index] && @free_count == old(@free_count) - 1\n      when None      then @free_count == 0\n    end\n    return nil if @free_count == 0\n    i: Size = 0\n    while i < CAPACITY\n      invariant i <= CAPACITY\n      invariant forall k in 0...i: @used[k]\n      decreases CAPACITY - i\n      if !@used[i]\n        @used[i] = true\n        @free_count -= 1\n        return BlockToken.new(index: i)\n      end\n      i += 1\n    end\n    nil\n  end\n\n  verified total def free!(take tok: BlockToken)\n    requires tok.index < CAPACITY && @used[tok.index]\n    ensures  !@used[tok.index] && @free_count == old(@free_count) + 1\n    @used[tok.index] = false\n    @free_count += 1\n  end\nend"
          }
        ]
      },
      {
        id: "mapa-29-programas",
        title: "Mapa Categorizado de los 29 Programas Ejecutables (`programs/`)",
        blocks: [
          {
            type: "p",
            text: "Además de los 6 diseños de arquitectura en `examples/`, el repositorio incluye **29 programas completos y ejecutables** en `programs/` que cubren todo el lenguaje y los 65 módulos de la librería estándar. Puedes ejecutarlos directamente con `dm run <archivo>`:"
          },
          {
            type: "table",
            caption: "Catálogo completo de los 29 programas ejecutables en `programs/`",
            headers: ["Categoría", "Programa", "Qué demuestra / Módulos clave", "Comando recomendado"],
            rows: [
              ["**Fundamentos**", "`01_hello_ruby_style.dm`", "Strings, `StrView`, interpolación, bloques zero-GC y `defer`.", "`dm run programs/01_hello_ruby_style.dm`"],
              ["**Fundamentos**", "`03_traits_and_delegation.dm`", "Composición `trait` + `impl` + `via` + `delegate` y monomorfización.", "`dm run programs/03_traits_and_delegation.dm`"],
              ["**Fundamentos**", "`04_collections_and_stats.dm`", "Colecciones estilo Ruby (`Array`, `map`, `select`, `count`, `sum`) + `String` mutable (`<<`).", "`dm run programs/04_collections_and_stats.dm`"],
              ["**Fundamentos**", "`18_generics_option_result.dm`", "Genéricos v0.2, `Option[T]`/`T?`, `Result[T, E]` y Payload Enums.", "`dm run programs/18_generics_option_result.dm`"],
              ["**MVS / RAII / Conc.**", "`05_graph_pool_handles.dm`", "Grafos y árboles seguros con `Pool[T]` + `Handle[T]` (0 ciclos, 0 `<'a>`).", "`dm run programs/05_graph_pool_handles.dm`"],
              ["**MVS / RAII / Conc.**", "`08_region_arena_demo.dm`", "Regiones léxicas `region do |arena|` — alocación por fase sin GC.", "`dm run programs/08_region_arena_demo.dm`"],
              ["**MVS / RAII / Conc.**", "`19_raii_and_task_scope.dm`", "Destructores deterministas `impl Drop` (LIFO) y paralelismo `task_scope`.", "`dm run programs/19_raii_and_task_scope.dm`"],
              ["**Verificación / Perf**", "`02_verified_bank_and_math.dm`", "Verificación formal real (`dm verify`) + ejecución nativa LLVM.", "`dm run --verified programs/02_verified_bank_and_math.dm`"],
              ["**Verificación / Perf**", "`06_lowlevel_ringbuf_packet.dm`", "`no_alloc` con `FixedRingBuf` + `view struct` zero-copy cross-compilable.", "`dm run --verified programs/06_lowlevel_ringbuf_packet.dm`"],
              ["**Verificación / Perf**", "`11_std_lowlevel_noalloc.dm`", "Suite `no_alloc`: `std.core.bits`, `endian`, `checksum` y `mem` (0 heap).", "`dm run programs/11_std_lowlevel_noalloc.dm`"],
              ["**Verificación / Perf**", "`12_std_lowlevel_mem.dm`", "`std.io.bytes`, `std.core.mem` (regiones, pools) y `std.text.fmt`.", "`dm run programs/12_std_lowlevel_mem.dm`"],
              ["**Verificación / Perf**", "`17_stdlib_benchmarks.dm`", "Suite de micro-benchmarks multi-dominio con `Instant` y aserciones.", "`dm bench --levels O0,O2,O3 programs/17_stdlib_benchmarks.dm`"],
              ["**Verificación / Perf**", "`20_optimizer_simd_parallel_bench.dm`", "Pases del optimizador, `Vec4f64` SIMD y auto-paralelización LLVM 23.", "`dm bench --levels O0,O2,O3,Ofast programs/20_optimizer_simd_parallel_bench.dm`"],
              ["**FFI / OS / IO / CLI**", "`07_log_analyzer_cli.dm`", "Utilidad CLI: escritura, lectura y análisis de logs (`std.io.fs`, `std.text.string`).", "`dm run programs/07_log_analyzer_cli.dm`"],
              ["**FFI / OS / IO / CLI**", "`13_std_systems_devops.dm`", "14 módulos de sistemas/DevOps con vectores NIST/RFC (CLI, crypto, UUID, log, glob).", "`dm run programs/13_std_systems_devops.dm`"],
              ["**FFI / OS / IO / CLI**", "`16_c_ffi_library.dm`", "Biblioteca C11 real (`counter_c.c`) envuelta con `std.os.ffi`, alias `as` y `-lm`.", "`dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm`"],
              ["**FFI / OS / IO / CLI**", "`21_std_fs_io_buf.dm`", "Filesystem, traits `Reader`/`Writer`/`Seeker`, `BufReader`/`BufWriter`, `ByteBuf`, `FilePath`.", "`dm run programs/21_std_fs_io_buf.dm`"],
              ["**FFI / OS / IO / CLI**", "`22_std_sys_os_kernel.dm`", "OS, syscalls POSIX, terminal ANSI UTF-8 y `std.core.mmio` / `mem` bare-metal.", "`dm run programs/22_std_sys_os_kernel.dm`"],
              ["**FFI / OS / IO / CLI**", "`23_std_process_shell_cli.dm`", "Subprocesos, quoting de shell, CLI declarativo y zonas horarias TZif.", "`dm run programs/23_std_process_shell_cli.dm`"],
              ["**Red / Crypto / Sync**", "`14_std_web_ruby_core.dm`", "Web, núcleo estilo Ruby, colecciones genéricas, JSON/URL/HTTP y terminal TUI.", "`dm run programs/14_std_web_ruby_core.dm`"],
              ["**Red / Crypto / Sync**", "`24_std_net_http_ws.dm`", "Networking IPv4/IPv6, DNS, TLS, URL, cliente+servidor HTTP/1.1 y WebSockets.", "`dm run programs/24_std_net_http_ws.dm`"],
              ["**Red / Crypto / Sync**", "`25_std_sync_crypto_uuid.dm`", "SHA3-256, AES-256-GCM, X25519, Ed25519, CSPRNG/UUID, `Mutex`/`Channel`/`PollSet`/`TimerQueue`.", "`dm run programs/25_std_sync_crypto_uuid.dm`"],
              ["**Red / Crypto / Sync**", "`29_std_https_tls_gzip.dm`", "Demo estrella: HTTPS (OpenSSL TLS 1.3) + Auto-Gzip, Ed25519+X25519+AES-GCM y SQLite tipado.", "`dm run programs/29_std_https_tls_gzip.dm`"],
              ["**Datos / Col / Math**", "`09_data_formats_csv_json.dm`", "Formatos de datos: CSV (RFC 4180), JSON y URLs.", "`dm run programs/09_data_formats_csv_json.dm`"],
              ["**Datos / Col / Math**", "`10_configs_and_markdown.dm`", "Configuración (`.env`/`.ini`/`.toml`/`.yaml`) y DOM unificado `std.data.value`.", "`dm run programs/10_configs_and_markdown.dm`"],
              ["**Datos / Col / Math**", "`15_std_datasci_algo.dm`", "Ciencia de datos y algoritmos: `std.math`, `stats`, `linalg`, `col.algo`, `col.array`, `csv`.", "`dm run programs/15_std_datasci_algo.dm`"],
              ["**Datos / Col / Math**", "`26_std_collections_regex_unicode.dm`", "Colecciones genéricas, Unicode NFC/NFD/grafemas, formato, Regex Thompson NFA y glob.", "`dm run programs/26_std_collections_regex_unicode.dm`"],
              ["**Datos / Col / Math**", "`27_std_formats_compress_db.dm`", "Compresión/archivos, `ValueArena` (JSON/TOML/YAML), CSV/Env y SQLite (`SqlValue`, Blob, transacciones).", "`dm run programs/27_std_formats_compress_db.dm`"],
              ["**Datos / Col / Math**", "`28_std_numeric_simd_hashes.dm`", "SIMD LLVM real, `std.math.decimal` (`no_alloc`), `BigInt`, `Complex`, `stats`, `linalg` y FFT Radix-2.", "`dm run programs/28_std_numeric_simd_hashes.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Audita cualquier programa antes de ejecutarlo",
            text: "Puedes ejecutar `dm audit programs/29_std_https_tls_gzip.dm` o `dm check programs/*.dm` para inspeccionar en segundos los enlaces dinámicos (`-lssl`, `-lcrypto`, `-lsqlite3`, `-lz`) y validar todo el catálogo."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "En `examples/02_verified_ledger.dm`, ¿por qué `transfer!(mut from, mut to, amount)` NO necesita `requires from != to`, pero `transfer_by_index!(i, j, amount)` SÍ exige `requires i != j`?",
        options: [
          "Porque `transfer!` no está verificado formalmente",
          "Porque MVS ya prohíbe pasar la misma cuenta dos veces como `mut`, mientras que dos índices enteros `i` y `j` en un `Array` sí pueden tener el mismo valor",
          "Porque `Array` solo permite un único elemento",
          "Porque `transfer_by_index!` usa C FFI"
        ],
        answerIndex: 1,
        explanation:
          "La exclusividad MVS garantiza en compilación que `mut from` y `mut to` son ubicaciones disjuntas. Con índices `i, j: Size`, el tipo no impide `i == j`, por lo que el contrato debe exigir `requires i != j`."
      },
      {
        question: "En `examples/06_slab_allocator_and_ffi.dm`, ¿qué mecanismo impide liberar el mismo bloque del slab dos veces (*double-free*)?",
        options: [
          "Un recolector de basura en segundo plano",
          "`BlockToken` no implementa `Copy` y `free!(take tok: BlockToken)` consume su propiedad por valor",
          "Una tabla hash global sincronizada con mutex",
          "El atributo `#[repr(C)]`"
        ],
        answerIndex: 1,
        explanation:
          "Al consumir `take tok: BlockToken`, el llamador pierde el acceso al token; cualquier segundo uso en `free!` o `bytes_mut!` falla en compilación."
      },
      {
        question: "En `examples/04_baremetal_uart_ringbuf.dm`, ¿por qué `on_rx_irq!` drena como máximo 32 bytes con `32.times do ... end` en lugar de un `while` infinito hasta vaciar la FIFO?",
        options: [
          "Porque Demantoid no soporta bucles `while`",
          "Para garantizar terminación finita (`verified total`) y latencia de interrupción (IRQ) estrictamente acotada en tiempo real",
          "Porque `FixedRingBuf` solo tiene capacidad de 32 bytes",
          "Porque `MmioReadReg` solo se puede leer 32 veces"
        ],
        answerIndex: 1,
        explanation:
          "En firmware *bare-metal* una FIFO que recibe bytes continuamente podría bloquear una IRQ indefinidamente; acotarla a `32.times` garantiza terminación (`total`) y latencia determinista."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 10: TESTING, FORMATEO, LSP, BENCHMARKS Y FLUJO PROFESIONAL
  // ===========================================================================
  {
    slug: "tooling-testing-lsp",
    part: "ecosistema",
    number: 10,
    title: "Testing, Formateo, LSP, Benchmarks y Flujo de Trabajo Profesional",
    shortTitle: "Testing, LSP y CI",
    level: "Intermedio",
    readMinutes: 13,
    cardSummary:
      "Domina la cadena de herramientas integrada: pruebas unitarias nativas y micro-benchmarks, formateo canónico de 2 espacios, servidor LSP sin dependencias y un pipeline CI/CD fail-fast.",
    summary:
      "Guía completa del ecosistema profesional de Demantoid: pruebas nativas con `dm test` y `std.test` (`eq!`, `ne!`, `approx!`, `ok!`, `err!`, `BenchTimer`), formateador canónico `dm fmt`, servidor `dm lsp` con UTF-16 y extensión IDE, pipeline CI/CD completo y checklist de buenas prácticas.",
    badges: ["dm test", "dm fmt", "dm lsp", "CI/CD"],
    sections: [
      {
        id: "testing-std-test",
        title: "Testing Nativo con `dm test` y `std.test`",
        blocks: [
          {
            type: "concept",
            why: "Depender de ejecutores de pruebas, formateadores y linters externos ralentiza al equipo y se desincroniza de los diagnósticos y pruebas formales del compilador.",
            when: "Usa `dm test`, `dm fmt` y `dm lsp` en el ciclo diario de desarrollo, y encadénalos con `dm verify`, `dm audit` y `dm bench` en CI.",
            how: "Un solo binario `dm` formatea con conciencia del AST, descubre archivos `*_test.dm` compilados nativamente con LLVM 23, sirve LSP UTF-16 sin dependencias y valida puertas CI."
          },
          {
            type: "p",
            text: "`dm test` descubre automáticamente todos los archivos `*_test.dm` (recursivamente dentro de `tests/` o la ruta indicada, ignorando `target/`, `.git` y `node_modules`), activa automáticamente `#[cfg(test)]`, acepta `--filter <patrón>` para ejecutar subconjuntos específicos (exponiendo `DM_TEST_FILTER`), comprueba tipos/MVS, los compila nativamente vía LLVM 23 (por defecto en `-O1`) y ejecuta cada suite reportando tiempos y capturando `stdout`/`stderr` si alguna aserción falla. También puedes activar `#[cfg(test)]` en chequeos con `dm check --test` y compilar código específico por plataforma con `#[cfg(target_os = \"linux\")]`, `#[cfg(target_arch = \"x86_64\")]`, `all(...)`, `any(...)` y `not(...)`."
          },
          {
            type: "p",
            text: "El módulo `std.test` (`std/test.dm`) proporciona 9 aserciones tipadas y `BenchTimer` para micro-benchmarks de alta precisión sobre reloj monotónico:"
          },
          {
            type: "table",
            caption: "API completa de `std.test` (`std/test.dm`)",
            headers: ["Función / Tipo", "Firma exacta", "Comportamiento ante fallo / Uso"],
            rows: [
              ["`test.eq!`", "`eq![T: Equatable + Printable](actual: T, expected: T)`", "Falla imprimiendo `expected` y `got` si `!actual.equals?(expected)`."],
              ["`test.ne!`", "`ne![T: Equatable + Printable](actual: T, unexpected: T)`", "Falla si `actual.equals?(unexpected)`."],
              ["`test.approx!`", "`approx!(actual: Float64, expected: Float64, eps: Float64)`", "Falla si `|actual - expected| > eps` o si `actual.nan?`."],
              ["`test.true!`", "`true!(cond: Bool, label: StrView)`", "Falla con la etiqueta descriptiva si `!cond`."],
              ["`test.false!`", "`false!(cond: Bool, label: StrView)`", "Falla con la etiqueta descriptiva si `cond`."],
              ["`test.ok!`", "`ok![T, E: Printable](res: Result[T, E]) -> T`", "Desenvuelve `Ok(v)` o falla imprimiendo `Err(e.to_s)`."],
              ["`test.err!`", "`err![T, E](res: Result[T, E]) -> E`", "Desenvuelve `Err(e)` o falla si recibió `Ok`."],
              ["`test.some!`", "`some![T](opt: Option[T]) -> T`", "Desenvuelve `Some(v)` o falla si recibió `None`."],
              ["`test.none!`", "`none![T](opt: Option[T])`", "Verifica que el `Option[T]` sea `None` / `nil`."],
              ["`BenchTimer`", "`start(name, iters)`, `elapsed_ns`, `elapsed_ms`, `ns_per_op`, `report`", "Mide latencia con `Clock.monotonic_ns` e imprime `[BENCH] name: X ms (N iters, Y ns/op)`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "tests/math_suite_test.dm (verificada con `dm test` y `dm fmt --check`)",
            code: "module MathSuiteTest\n\nimport std.test\nimport std.math\nimport std.math.decimal\nimport std.data.json\n\ndef parse_port(raw: StrView) -> Result[Int64, String]\n  if raw == \"8080\"\n    Ok(8080)\n  else\n    Err(\"puerto no soportado: #{raw}\")\n  end\nend\n\ndef main\n  # Aserciones de igualdad, desigualdad y punto flotante con epsilon\n  test.eq!(math.gcd(48, 18), 6)\n  test.ne!(math.clamp_i64(150, 0, 100), 150)\n  test.approx!(math.sqrt(2.0), 1.41421356, 1.0e-6)\n  test.true!(math.is_prime?(97), \"97 debe ser primo\")\n  test.false!(math.is_prime?(98), \"98 es compuesto\")\n\n  # Result[T, E] y Option[T]\n  puerto = test.ok!(parse_port(\"8080\"))\n  test.eq!(puerto, 8080)\n  err_msg = test.err!(parse_port(\"9999\"))\n  test.true!(err_msg.contains?(\"9999\"), \"el mensaje incluye el puerto\")\n\n  opt_val = test.some!(Some(42))\n  test.eq!(opt_val, 42)\n  test.none!(None)\n\n  # Aritmética decimal exacta (no_alloc) y JSON\n  precio = decimal.parse(\"19.95\").unwrap\n  doble  = precio.add(precio)\n  test.true!(doble.format.eq_str?(\"39.90\"), \"suma decimal exacta\")\n  test.true!(json.valid?(\"{\\\"ok\\\":true}\"), \"JSON válido\")\n\n  # Micro-benchmark integrado con BenchTimer\n  timer = BenchTimer.start(\"gcd_10k\", 10_000)\n  10_000.times { |i| math.gcd(i + 48, 18) }\n  timer.report\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Salida real de `dm test` y ejecución de `BenchTimer`",
            code: "$ dm test tests/math_suite_test.dm\nrunning 1 test file(s)\ntest tests/math_suite_test.dm ... ok (755ms)\n\ntest result: ok. 1 passed; 0 failed\n\n# Ejecutar directamente con `dm run` para ver la línea `[BENCH]` en stdout\n$ dm run -O3 tests/math_suite_test.dm\n  [BENCH] gcd_10k: 0.000 ms (10000 iters, 0.0 ns/op)\n\n# Descubrir y correr toda la suite del proyecto en `-O2`\n$ dm test -O2"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Trait bounds en `std.test`",
            text: "`test.eq!` y `test.ne!` exigen `Equatable + Printable`, y `test.ok!` exige `E: Printable` para imprimir diagnósticos útiles al fallar. Si pruebas un `Result[T, MiError]` cuyo error aún no implementa `Printable`, implementa `Printable` o verifica `test.true!(res.ok?, \"...\")` / `res.unwrap`."
          }
        ]
      },
      {
        id: "formateador-dm-fmt",
        title: "Formateador Canónico (`dm fmt` y `dm fmt --check`)",
        blocks: [
          {
            type: "p",
            text: "`dm fmt` impone un único estilo oficial en todo el ecosistema Demantoid: **indentación canónica de 2 espacios estilo Ruby**, sin debates de formato en revisiones de código."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Sensible al AST:** distingue entre cabeceras `module Foo` y bloques `module Foo ... end`, y entre firmas abstractas en `trait`/`extern_spec` y métodos por defecto con cuerpo.",
              "**Preservación exacta de literales:** mantiene intactos comentarios `#`, atributos `#[repr(C)]`, raw strings `r#\"...\"#` e interpolaciones anidadas `\"#{...}\"`.",
              "**Modo verificación para CI (`--check`):** no modifica archivos; imprime `OK   <ruta>` o `DIFF <ruta>` y devuelve código de salida distinto de `0` si algún archivo diverge."
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Formateo local y verificación en CI",
            code: "# Formatear in-place (imprime `FMT  <ruta>` para cada archivo modificado)\ndm fmt src/*.dm tests/*_test.dm\n\n# Verificar en CI o pre-commit sin modificar archivos\ndm fmt --check src/*.dm tests/*_test.dm\n# OK   src/main.dm\n# OK   tests/math_suite_test.dm"
          }
        ]
      },
      {
        id: "lsp-y-ide",
        title: "Language Server (`dm lsp`) y Extensión IDE (`editors/demantoid-vscode/`)",
        blocks: [
          {
            type: "p",
            text: "El compilador integra el crate `demantoid-lsp`, un **servidor LSP JSON-RPC 2.0 sobre `stdio` con cero dependencias externas** (tanto el backend en Rust como el cliente `extension.js` de la extensión IDE funcionan sin `node_modules`). Incluye un conversor `LineIndex` de offsets UTF-8 a unidades **UTF-16** según la especificación LSP, de modo que diagnósticos, hover y saltos de definición son exactos incluso en archivos con acentos, tildes o emojis."
          },
          {
            type: "table",
            caption: "Capacidades integradas de `dm lsp` (v0.2.0)",
            headers: ["Capacidad LSP", "Triggers / Eventos", "Qué ofrece en el editor"],
            rows: [
              ["**Diagnósticos en vivo**", "`didOpen`, `didChange`, `didSave`, `didClose`", "Errores inmediatos de lexer, parser, tipos, MVS, vistas de 2ª clase y `no_alloc`."],
              ["**Hover enriquecido**", "`textDocument/hover`", "Firmas completas, tipos inferidos, contratos `verified`/`requires`/`ensures` y documentación."],
              ["**Autocompletado**", "`textDocument/completion` (triggers `.`, `@`, `:`)", "`@campos`, métodos de struct/trait, palabras clave y catálogo completo de módulos `std.*`."],
              ["**Go-to-Definition**", "`textDocument/definition`", "Salta a definiciones locales y directamente a archivos anidados de la stdlib (`std/<dominio>/<mod>.dm`)."]
            ]
          },
          {
            type: "p",
            text: "La carpeta `editors/demantoid-vscode/` incluye el paquete VSIX listo para instalar en **Antigravity IDE** y **VS Code**, con gramática TextMate (resaltado diferenciado para cláusulas de verificación y FFI), 12 snippets (`def`, `vdef`, `struct`, `vstruct`, `trait`, `impl`, `implvia`, `extern`, `region`, `tscope`, `match`, `main`) y 4 comandos integrados (`Run Current File`, `Verify Contracts`, `Audit TCB`, `Restart Language Server`):"
          },
          {
            type: "code",
            lang: "bash",
            title: "Instalar la extensión en Antigravity IDE / VS Code y reconstruir el VSIX",
            code: "# Instalar el VSIX preconstruido en Antigravity IDE o VS Code\nantigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\ncode        --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\n\n# (Opcional) Reempaquetar el VSIX tras editar la extensión (solo requiere python3, 0 npm)\ncd editors/demantoid-vscode && ./package_vsix.sh"
          },
          {
            type: "code",
            lang: "json",
            title: "Configuración opcional en `.vscode/settings.json`",
            code: "{\n  \"demantoid.compilerPath\": \"${workspaceFolder}/target/release/dm\",\n  \"demantoid.enableLsp\": true\n}"
          }
        ]
      },
      {
        id: "benchmarks-y-perfilado",
        title: "Benchmarks Multi-Nivel con `dm bench`, `#[cfg(bench)]` y `--opt-report`",
        blocks: [
          {
            type: "p",
            text: "Usa `BenchTimer` dentro de tus tests cuando necesites comprobar una regresión rápida en una función concreta, y **`dm bench`** cuando quieras comparar de forma justa el efecto de distintos niveles de optimización LLVM 23 (`O0,O1,O2,O3,Ofast`), `--verified` y `--cpu`. Además, **`dm bench` activa automáticamente `#[cfg(bench)]`** para mantener tu código de benchmark aislado de producción con **cero sobrecoste** en el binario final (las funciones y sentencias desactivadas se podan en el AST antes del chequeo de tipos y la generación de IR LLVM)."
          },
          {
            type: "p",
            text: "Cuando un archivo reúne múltiples benchmarks, etiqueta cada caso con **`#[cfg(bench = \"nombre\")]`** y coloca utilidades compartidas bajo **`#[cfg(bench)]`**: al ejecutar `dm bench archivo.dm` sin filtro corren todos, y al pasar **`--name <nombre>`** (o `--filter <nombre>` / `--bench=<nombre>`) solo se compila y mide ese benchmark específico. También puedes activar el modo benchmark en `dm check`, `dm build`, `dm run`, `dm verify` y `dm audit` mediante `--bench` o `--bench=<nombre>`, y el LSP (`dm lsp`) activa automáticamente `#[cfg(bench)]` en archivos `*_bench.dm`."
          },
          {
            type: "code",
            lang: "demantoid",
            title: "Aislar y seleccionar benchmarks con `#[cfg(bench)]` y `#[cfg(bench = \"nombre\")]`",
            code: "module SortBench\n\n#[cfg(bench)]\ndef generar_datos(n: Int64) -> Int64 = n * 2\n\n#[cfg(bench = \"sort\")]\ndef bench_sort -> Int64\n  generar_datos(1000) + 1\nend\n\n#[cfg(bench = \"hash\")]\ndef bench_hash -> Int64\n  generar_datos(1000) + 99\nend\n\n#[cfg(not(bench))]\ndef modo_prod -> Int64 = 0\n\ndef main -> Int64\n  #[cfg(not(bench))]\n  return modo_prod\n  #[cfg(bench = \"sort\")]\n  _s = bench_sort\n  #[cfg(bench = \"hash\")]\n  _h = bench_hash\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Benchmark multi-tier y selección por nombre con `dm bench`",
            code: "# Comparar O0, O1, O2, O3 y Ofast con 5 corridas cada uno + reporte de pases\ndm bench --verified --levels O0,O1,O2,O3,Ofast --runs 5 --opt-report \\\n  programs/17_stdlib_benchmarks.dm\n\n# Ejecutar solo el benchmark `sort` (poda `hash` antes de LLVM)\ndm bench sort_bench.dm --name sort --levels O2,O3,Ofast --runs 5\n\n# Chequear o ejecutar un benchmark puntual con `dm check` / `dm run`\ndm check --bench=sort sort_bench.dm\ndm run --bench=sort sort_bench.dm\n\n# Medir SIMD y auto-paralelización en CPU local con umbral personalizado\ndm bench --levels O2,O3,Ofast --runs 5 --par-threshold 2048 \\\n  programs/20_optimizer_simd_parallel_bench.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Cero overhead en producción y predicados compuestos",
            text: "`#[cfg(bench)]` y `#[cfg(bench = \"nombre\")]` admiten composición booleana completa (`not(bench)`, `any(bench = \"sort\", bench = \"hash\")`, `all(bench, target_arch = \"x86_64\")`). En compilaciones normales (`dm build` / `dm run` sin `--bench`), ningún símbolo, rama ni biblioteca `extern_spec` marcada con `#[cfg(bench)]` llega al IR de LLVM."
          }
        ]
      },
      {
        id: "pipeline-cicd",
        title: "Pipeline CI/CD Completo de Producción",
        blocks: [
          {
            type: "p",
            text: "Un pipeline profesional en Demantoid encadena las garantías de menor a mayor coste (*fail-fast*): estilo (`dm fmt --check`) → tipos/MVS (`dm check`) → pruebas matemáticas y candado anti-*spec-gaming* (`dm verify --check-lock`) → política TCB (`dm audit --json`) → pruebas nativas (`dm test`) → binario final verificado (`dm build --verified -O3 --opt-report`)."
          },
          {
            type: "code",
            lang: "bash",
            title: "scripts/ci_gate.sh — Pipeline listo para producción (local o GitHub Actions)",
            code: "#!/usr/bin/env bash\nset -euo pipefail\n\nmkdir -p artifacts/certs dist\n\n# 1. Estilo canónico de 2 espacios\ndm fmt --check src/*.dm tests/*_test.dm\n\n# 2. Chequeo de tipos, MVS, vistas, traits y reglas `no_alloc`\ndm check src/*.dm\n\n# 3. Verificación formal + bloqueo anti-spec-gaming `specs.lock` + certificados VIR\ndm verify src/core_ledger.dm \\\n  --check-lock specs/core_ledger.lock \\\n  --emit-cert artifacts/certs\n\n# 4. Auditoría TCB en JSON: prohíbe `trusted` sin `reason:` (<unspecified>)\ndm audit src/main.dm --json > artifacts/tcb.json\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' artifacts/tcb.json\n\n# 5. Suite nativa de tests (`*_test.dm`)\ndm test tests/ -O2\n\n# 6. Binario de producción: pruebas formales + LLVM -O3 + LTO completo + reporte\ndm build --verified -O3 --lto full --opt-report src/main.dm -o dist/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Generar o actualizar `specs.lock` conscientemente",
            text: "Cuando cambies deliberadamente un contrato o añadas una entrada `extern_spec`/`trusted` aprobada en revisión de código, regenera el candado con `dm verify src/core_ledger.dm --lock-specs specs/core_ledger.lock` y commitea el nuevo archivo junto con el cambio."
          }
        ]
      },
      {
        id: "checklist-buenas-practicas",
        title: "Guía de Decisiones y Checklist de Buenas Prácticas",
        blocks: [
          {
            type: "p",
            text: "Usa esta matriz de decisiones para diseñar sistemas Demantoid limpios, rápidos y fáciles de verificar:"
          },
          {
            type: "table",
            caption: "Cuándo elegir cada mecanismo en Demantoid",
            headers: ["Decisión de diseño", "Recomendación", "Por qué"],
            rows: [
              ["`verified total def` vs `def` normal", "Pon núcleos de aritmética, índices, máscaras, parsers y finanzas en `verified total def`; deja I/O, red, strings dinámicos y flotantes en `def`.", "El verificador nativo resuelve LIA/GMI, arrays y bitwise en milisegundos y alimenta `@llvm.assume` + `willreturn`."],
              ["Activar `no_alloc`", "Firmware, kernels, rutinas IRQ, parsers de paquetes y *hot paths* de latencia estricta.", "Rechaza heap en compilación, emite `nofree` en LLVM y combina directamente con `std.core.*` y `std.math.decimal`."],
              ["Genéricos vs `enum via variants` vs `any Trait`", "1) Genéricos `[T: Trait]` por defecto; 2) `enum ... via variants` para conjuntos cerrados; 3) `any Trait` solo para plugins abiertos.", "Genéricos y `enum` tienen 0 vtable y 0 boxing; `any Trait` paga despacho dinámico solo donde realmente se necesita."],
              ["Mantener la TCB mínima", "Envuelve cada handle C en un struct RAII con `impl Drop` y bloques `trusted(reason: \"...\")` de 1–3 líneas.", "Reduce el código revisable por humanos y mantiene estable la huella `specs.lock`."],
              ["Depurar contraejemplos de `dm verify`", "Lee `goal:` y `counterexample:`, revisa casos límite (`Int64::MIN / -1`, `0...i` vs `0..i`), evita `%` no lineal e inspecciona `--emit-cert`.", "Los contraejemplos concretos señalan la entrada exacta que rompe la propiedad matemática."]
            ]
          },
          {
            type: "list",
            ordered: true,
            items: [
              "**Prefiere `StrView` y `Bytes` en parámetros de solo lectura:** evita clonar `String` sin necesidad (`String` coacciona automáticamente a `StrView` y `Map[String, V]` acepta claves `StrView` directo); usa `String` en structs dueños del dato o con `mut` para construir texto COW+SSO.",
              "**Usa llamadas calificadas con `std/`:** `json.parse(...)`, `math.gcd(...)`, `decimal.parse(...)`, `ffi.from_cstr(...)` mantienen explícito el origen de cada símbolo.",
              "**Recuerda los rangos estilo Ruby en todo el lenguaje:** `0...n` es semiabierto `[0, n)` (obligatorio en `forall k in 0...i:`), mientras que `1..n` y `1..=n` son inclusivos `[1, n]`.",
              "**Invierte bits con máscaras XOR, nunca con `~`:** escribe `x ^ 0xFFFFFFFF_u32` o usa `std.core.bits`.",
              "**Aplica «Parse, Don't Validate» en las fronteras:** convierte entrada sucia en tipos refinados (`PositiveU64`, `BasisPoints`) una sola vez al entrar al sistema.",
              "**Usa `Pool[T]` + `Handle[T]` para grafos y árboles con padre:** cero ciclos, cero `<'a>` y borrado O(1) con detección generacional.",
              "**Automatiza el flujo completo en CI:** `dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm audit --json` → `dm test` → `dm build --verified -O3 --opt-report`."
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Siguiente paso: explora la Librería Estándar y la Referencia CLI",
            text: "Ahora que dominas el lenguaje, la verificación formal, C FFI y CI/CD, continúa al [Capítulo 11: Cómputo GPU Agnóstico, FP8/FP4 y Primitivas LLM](#guide/gpu-ml-computo), o consulta el explorador interactivo de los [**65 módulos de `std/`**](#stdlib) y la [**Referencia CLI y Optimizador LLVM**](#cli)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué patrón de archivos descubre automáticamente `dm test` y con qué nivel de optimización compila por defecto?",
        options: [
          "`test_*.dm` en `-O3`",
          "`*_test.dm` en `-O1` (configurable con `-O0..-O3`, `-Os`, `-Oz`, `-Ofast`)",
          "`*.spec.dm` en `-O0`",
          "Cualquier `.dm` dentro de `src/` en `-O2`"
        ],
        answerIndex: 1,
        explanation:
          "`dm test` busca recursivamente archivos terminados en `_test.dm` (priorizando `tests/`) y los compila nativamente vía LLVM en `-O1` por defecto."
      },
      {
        question: "¿Qué condición adicional detecta `test.approx!(actual, expected, eps)` aparte de `|actual - expected| > eps`?",
        options: [
          "Rechaza números negativos",
          "Detecta y hace fallar automáticamente valores `NaN` (`actual.nan?`)",
          "Convierte ambos valores a `Int64`",
          "Solo acepta `eps == 0.0`"
        ],
        answerIndex: 1,
        explanation:
          "En IEEE 754, `NaN > eps` evalúa a `false`; por eso `std/test.dm` comprueba explícitamente `if diff > eps || actual.nan?` para evitar falsos positivos."
      },
      {
        question: "¿Por qué `dm lsp` traduce los offsets internos UTF-8 a posiciones UTF-16 (`LineIndex`)?",
        options: [
          "Porque Demantoid almacena todos los archivos `.dm` en UTF-16",
          "Porque el protocolo LSP define las columnas (`character`) en unidades de código UTF-16, garantizando precisión con acentos y emojis",
          "Para ahorrar memoria en `no_alloc`",
          "Solo se usa en Windows"
        ],
        answerIndex: 1,
        explanation:
          "El protocolo JSON-RPC 2.0 de LSP mide posiciones de columna en unidades UTF-16; `demantoid-lsp` realiza la conversión exacta para que los subrayados y hover coincidan en cualquier editor."
      },
      {
        question: "¿Cuál es la secuencia recomendada *fail-fast* en un pipeline de CI/CD profesional para Demantoid?",
        options: [
          "`dm build -O0` → `dm fmt`",
          "`dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm audit --json` → `dm test` → `dm build --verified -O3`",
          "Solo `dm run src/main.dm`",
          "`dm parse` → `dm lsp`"
        ],
        answerIndex: 1,
        explanation:
          "Ese orden valida primero formato y tipos en milisegundos, asegura pruebas matemáticas e integridad de `specs.lock`, audita la frontera TCB, ejecuta los tests nativos y emite el binario optimizado."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 11: CÓMPUTO GPU AGNÓSTICO, FP8/FP4 Y PRIMITIVAS LLM
  // ===========================================================================
  {
    slug: "gpu-ml-computo",
    part: "ecosistema",
    number: 11,
    title: "Cómputo GPU Agnóstico, FP8/FP4 y Primitivas LLM",
    shortTitle: "GPU y ML",
    level: "Avanzado",
    readMinutes: 16,
    cardSummary:
      "Escribe kernels GPU de fuente única compilados a NVIDIA PTX, AMD AMDGCN, Intel SPIR-V y fallback CPU sin SDKs propietarios, con límites de VRAM verificados, FP8/FP4 y primitivas LLM.",
    summary:
      "Programación GPU de primera clase y 100% agnóstica de fabricante en Demantoid: compilación de fuente única con LLVM 23 a NVIDIA PTX, AMD AMDGCN, Intel SPIR-V y fallback CPU sin instalar CUDA/ROCm/oneAPI al compilar; límites de VRAM verificados formalmente (`verified gpu kernel def`); `dispatch gpu` por capacidades; flotantes sub-byte OCP (`Float8E4M3`, `Float8E5M2`, `Float4E2M1`, `Float4x2`); y primitivas LLM directas en `std.ml`.",
    badges: ["GPU", "PTX / AMDGCN / SPIR-V", "FP8 / FP4", "std.ml"],
    sections: [
      {
        id: "gpu-arquitectura-neutral",
        title: "Compilación GPU de Fuente Única, Cero SDKs y 100% Agnóstica",
        blocks: [
          {
            type: "concept",
            why: "La programación GPU tradicional ata el código a dialectos propietarios (CUDA, HIP, SYCL), exige gigabytes de SDKs al compilar y sufre corrupción silenciosa de VRAM fuera de rango.",
            when: "Escribe `verified gpu kernel def` para kernels paralelos propios, o llama a `std.ml` directamente para activaciones Transformer, normas, matmul y cuantización FP8/FP4.",
            how: "LLVM 23 compila un solo kernel `.dm` a PTX, AMDGCN, SPIR-V y fallback CPU mientras `dm verify` demuestra `GpuBoundsSafe` y `demantoid-rt` carga drivers vía `dlopen`."
          },
          {
            type: "p",
            text: "Tradicionalmente, programar GPUs ata tu código a un único fabricante y exige instalar gigabytes de SDKs propietarios: CUDA (`nvcc`) para NVIDIA, HIP (`hipcc`) para AMD o SYCL (`icpx`) para Intel. Demantoid elimina ese acoplamiento desde el diseño del lenguaje y el compilador."
          },
          {
            type: "p",
            text: "Cuando escribes un único `gpu kernel def` en `.dm`, el compilador lo traduce a LLVM 23 IR y genera código de dispositivo para **todas las arquitecturas GPU principales directamente desde LLVM**, más un fallback automático en CPU host — **sin necesidad de instalar ningún SDK de fabricante en tu máquina**:"
          },
          {
            type: "table",
            caption: "Destinos emitidos automáticamente desde un único `gpu kernel def` (cero SDKs al compilar)",
            headers: ["Backend Destino", "Triple LLVM 23", "Biblioteca en Runtime (`dlopen`)", "SDK al Compilar"],
            rows: [
              ["GPUs NVIDIA", "`nvptx64-nvidia-cuda` (PTX)", "`libcuda.so.1`", "**Ninguno** (sin `nvcc` ni CUDA Toolkit)"],
              ["GPUs AMD", "`amdgcn-amd-amdhsa` (AMDGCN)", "`libamdhip64.so`", "**Ninguno** (sin `hipcc` ni ROCm SDK)"],
              ["GPUs Intel", "`spirv64-unknown-unknown` (SPIR-V)", "`libze_loader.so.1`", "**Ninguno** (sin `icpx` ni oneAPI)"],
              ["Fallback CPU / CI", "Nativo del host (`x86_64` / `arm64`)", "Integrado en `demantoid-rt`", "**Ninguno** (corre en cualquier servidor o CI)"]
            ]
          },
          {
            type: "p",
            text: "En tiempo de ejecución, la capa HAL en Rust puro (`demantoid-rt`) busca el driver GPU instalado en la máquina del usuario mediante `dlopen`. Si hay una GPU disponible, el binario corre nativamente en ella; si no hay GPU (o defines `DEMANTOID_GPU_BACKEND=cpu` en CI), exactamente el mismo binario ejecuta de forma transparente el fallback en CPU."
          },
          {
            type: "callout",
            kind: "info",
            title: "Matemática de dispositivo autocontenida (cero `libdevice` / OCML)",
            text: "Funciones trascendentales como `.exp` y `.tanh` dentro de `gpu kernel def` se compilan a aproximaciones polinomiales IEEE-754 autocontenidas en LLVM IR. Tus kernels compilan a PTX, AMDGCN y SPIR-V sin bibliotecas externas de bitcode."
          }
        ]
      },
      {
        id: "gpu-kernels-buffers",
        title: "Escribir y Lanzar Kernels (`gpu kernel def`, `GpuSlice`, `GpuBufF32`)",
        blocks: [
          {
            type: "p",
            text: "Los kernels GPU son funciones Demantoid normales decoradas con `gpu kernel def` (y opcionalmente `verified`). Dentro de toda función `gpu`, **`no_alloc` se aplica automáticamente** para impedir que se cuelen alocaciones del heap del host al dispositivo. Los buffers de dispositivo se tipan como `GpuSlice[T]` dentro del kernel y se gestionan en el host con structs RAII (`GpuBufF32`, `GpuBufI32` con `impl Drop`), liberando VRAM de forma determinista sin fugas:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Kernel SwiGLU agnóstico verificado + buffers VRAM RAII",
            code: "import std.gpu\n\nverified gpu kernel def swiglu_kernel(\n  gate: GpuSlice[Float32],\n  up: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && gate.len == n && up.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n\n  fast_math do\n    g = gate[i]\n    silu_g = g / (1.0_f32 + (-g).exp)\n    out[i] = silu_g * up[i]\n  end\nend\n\ndef main -> Int64\n  d_gate = GpuBufF32.from_array([1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32])\n  d_up   = GpuBufF32.from_array([2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32])\n  d_out  = GpuBufF32.zeros(4)\n\n  Gpu.launch(swiglu_kernel, 4, d_gate, d_up, d_out, 4)\n  res = d_out.to_array\n  puts \"backend=#{gpu.backend_name} device=#{gpu.device_name} out[0]=#{res[0]}\"\n  0\nend  # d_gate, d_up y d_out liberan VRAM automáticamente vía Drop"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Coordenadas de dispositivo (`gpu.*`):** `gpu.id` (índice global 1D, `gpu.id_x`), `gpu.id_y`, `gpu.id_z`, `gpu.local_id`, `gpu.group_id`, `gpu.group_size`, `gpu.grid_size`, `gpu.lane_id`, `gpu.subgroup_size` y `gpu.barrier!` para sincronización del grupo.",
              "**Bloque `fast_math do ... end` acotado:** habilita contracción FMA y recíprocos rápidos de LLVM únicamente sobre las expresiones elegidas, sin perder precisión IEEE-754 en el resto del programa.",
              "**VRAM RAII sin copias extra (`GpuBufF32` / `GpuBufI32`):** créalos con `.zeros(n)` o `.from_array(arr)`, descárgalos al host con `.to_array`, y deja que `Drop` libere la VRAM al salir de ámbito."
            ]
          }
        ]
      },
      {
        id: "gpu-verificacion-vram",
        title: "Verificación Formal de Límites de VRAM (`GpuBoundsSafe`)",
        blocks: [
          {
            type: "p",
            text: "Un acceso fuera de rango en VRAM corrompe tensores vecinos en silencio o tumba el driver con errores crípticos de dirección ilegal. En Demantoid, anotar un kernel con `verified gpu kernel def` ejecuta el verificador formal nativo (`dm verify`) sobre cada índice de `GpuSlice` antes de que una sola instrucción llegue a la GPU."
          },
          {
            type: "p",
            text: "El verificador inyecta axiomas simbólicos de las coordenadas hardware (`0 <= gpu.id`, `0 <= gpu.local_id < gpu.group_size`, `0 <= gpu.lane_id < gpu.subgroup_size`) y demuestra la obligación `GpuBoundsSafe` (`0 <= idx && idx < slice.len`) en cada lectura y escritura — incluso dentro de bloques `fast_math do`:"
          },
          {
            type: "compare",
            leftTitle: "Rechazado por `dm verify` (falta guarda de rango)",
            leftLang: "dm",
            leftCode: "verified gpu kernel def bad_scale(\n  x: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && out.len == n\n\n  i = gpu.id\n  # BUG: ¡faltó `return if i >= n`!\n  # Si grid_size > n, el hilo i accede fuera de VRAM:\n  out[i] = x[i] * 2.0_f32\nend\n# ✗ dm verify falla con contraejemplo: n = 0, i = 0",
            rightTitle: "Demostrado por `dm verify` (`GpuBoundsSafe` PASS)",
            rightLang: "dm",
            rightCode: "verified gpu kernel def safe_scale(\n  x: GpuSlice[Float32],\n  mut out: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && out.len == n\n\n  i = gpu.id\n  return if i >= n\n  # El verificador prueba: 0 <= i < n == x.len == out.len\n  out[i] = x[i] * 2.0_f32\nend\n# ✓ dm verify demuestra el 100% de accesos a VRAM estáticamente"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Verificado en toda la suite de kernels de `std.ml`",
            text: "Los **27 teoremas** de `std/ml.dm` y los **4 teoremas** de `std/gpu.dm` (incluyendo `grid_1d_for_256` y `gqa_kv_head`) se demuestran matemáticamente con `dm verify` sin dependencias ni solvers SMT externos."
          }
        ]
      },
      {
        id: "gpu-dispatch-capacidades",
        title: "`dispatch gpu` Basado en Capacidades (Cero Nombres de Fabricantes)",
        blocks: [
          {
            type: "p",
            text: "Cada GPU ofrece distintas unidades de aceleración (motores matriciales/tensoriales, BF16, FP8, FP4, shuffles de subgrupo). En lugar de escribir frágiles `#ifdef CUDA` o ramas por marca, Demantoid ofrece **`dispatch gpu`**, que elige la ruta óptima estrictamente por **capacidad de hardware**, igual que `dispatch cpu`:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Despacho por capacidades agnóstico entre NVIDIA, AMD, Intel y CPU",
            code: "def select_matmul_tier -> Int64\n  dispatch gpu\n  when cap(\"matrix_fp8\")\n    # Corre en NVIDIA Ada/Hopper/Blackwell, AMD CDNA3/RDNA4, Intel Xe2+\n    3\n  when cap(\"matrix_bf16\")\n    # Corre en Ampere+, CDNA/RDNA3+, Intel Xe-HPG/HPC\n    2\n  when cap(\"subgroup_shuffle\")\n    1\n  else\n    0\n  end\nend"
          },
          {
            type: "table",
            caption: "Capacidades GPU canónicas agnósticas (`dispatch gpu` y `gpu.has_capability?(cap: StrView)`)",
            headers: ["Capacidad", "Significado Hardware", "Mapeo Multi-Fabricante"],
            rows: [
              ["`\"fp16\"` / `\"bf16\"`", "ALU nativa de 16 bits flotante", "NVIDIA Volta+/Ampere+, AMD RDNA/CDNA, Intel Xe"],
              ["`\"fp8\"` / `\"fp4\"`", "Hardware FP8 (E4M3/E5M2) / FP4 (E2M1)", "NVIDIA Ada/Hopper/Blackwell, AMD CDNA3+/RDNA4, Intel Xe2+"],
              ["`\"matrix_fp16\"` / `\"matrix_bf16\"`", "Motores matriciales (FP16/BF16)", "Tensor Cores / Matrix Cores (MFMA/WMMA) / XMX"],
              ["`\"matrix_fp8\"` / `\"matrix_fp4\"`", "Motores matriciales sub-byte", "Tensor Cores 4ª/5ª gen, CDNA3/4 MFMA, Xe2 XMX"],
              ["`\"subgroup_shuffle\"`", "Intercambio directo entre registros de carriles", "CUDA warp shuffle / ROCm DPP-ds_bpermute / SPIR-V SubgroupShuffle"],
              ["`\"subgroup_reduce\"`", "Reducciones hardware de warp/wavefront", "Warp reduce / Wave reduce / Subgroup arithmetic"],
              ["`\"shared_mem\"`", "Memoria rápida local por workgroup", "Shared memory / LDS / SLM"],
              ["`\"atomic_f32\"` / `\"async_copy\"`", "Atómicos FP32 y copia asíncrona global→local", "Global FP32 atomicAdd y TMA / async DMA"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Los nombres de fabricante son un error de compilación",
            text: "Escribir `when cap(\"cuda\")`, `when cap(\"rocm\")`, `when cap(\"nvidia\")`, `when cap(\"amd\")` o `when cap(\"intel\")` es **rechazado por `dm check`**. Usar capacidades garantiza que tu código siga siendo portable a cualquier GPU actual o futura que implemente la función."
          }
        ]
      },
      {
        id: "gpu-fp8-fp4",
        title: "Flotantes Sub-Byte OCP de Primera Clase (`FP8` y `FP4`)",
        blocks: [
          {
            type: "p",
            text: "La inferencia y cuantización moderna de LLMs depende de formatos flotantes de 8 y 4 bits para reducir el ancho de banda de VRAM entre 4× y 8× respecto a `Float32`. Demantoid implementa las especificaciones **OCP Microscaling (MX) / FP8** como tipos primitivos nativos con codecs exactos *round-to-nearest-even* en `demantoid-rt`:"
          },
          {
            type: "table",
            caption: "Tipos flotantes sub-byte en Demantoid",
            headers: ["Tipo (Alias)", "Distribución de Bits", "Almacenamiento", "Rango Dinámico", "Uso Principal"],
            rows: [
              ["`Float8E4M3` (`F8E4M3`, `FP8`)", "1 signo · 4 exp · 3 mantisa", "1 byte (`i8`)", "±448 (solo finitos, NaN en `0x7F`/`0xFF`)", "Pesos de LLMs y activaciones forward"],
              ["`Float8E5M2` (`F8E5M2`)", "1 signo · 5 exp · 2 mantisa", "1 byte (`i8`)", "±57,344 (Inf + NaN IEEE)", "Gradientes en backprop y rango amplio"],
              ["`Float4E2M1` (`F4E2M1`, `FP4`)", "1 signo · 2 exp · 1 mantisa", "1 byte escalar (valor 4-bit)", "±6.0 (16 valores discretos)", "Pesos ultracompactos MXFP4/NVFP4"],
              ["`Float4x2` (`FP4x2`)", "2 × nibbles `Float4E2M1`", "1 byte empaquetado (2 pesos/B)", "2 × ±6.0 por byte", "Compresión 2× de VRAM para pesos LLM"]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Literales FP8 / FP4, conversiones y pesos empaquetados `Float4x2`",
            code: "import std.gpu\n\ndef demo_low_precision\n  w8 = 1.5_f8          # Float8E4M3 (alias FP8)\n  g8 = 128.0_f8e5m2    # Float8E5M2\n  w4 = 3.0_f4          # Float4E2M1 (alias FP4)\n\n  # Empaqueta dos pesos FP4 en un solo byte (Float4x2):\n  packed = gpu.pack_fp4x2(1.5_f32, -4.0_f32)\n  lo = gpu.unpack_fp4x2_lo(packed)  # 1.5\n  hi = gpu.unpack_fp4x2_hi(packed)  # -4.0\n  puts \"w8=#{w8.to_f32} g8=#{g8.to_f32} w4=#{w4.to_f32} par=(#{lo}, #{hi})\"\nend"
          }
        ]
      },
      {
        id: "gpu-std-ml",
        title: "Bloques LLM Simples y Obvios (`std.ml`)",
        blocks: [
          {
            type: "p",
            text: "Siguiendo la filosofía de Demantoid — *si quieres hacer X, llamas a X* — `std.ml` envuelve kernels GPU formalmente verificados detrás de una API directa y sin boilerplate. Puedes llamar a `ml.swiglu`, `ml.rms_norm`, `ml.matmul`, `ml.softmax`, `ml.rope_apply!` o `ml.adamw_step!` sobre arreglos normales sin configurar grids ni punteros a mano:"
          },
          {
            type: "code",
            lang: "dm",
            title: "Bloques completos de Transformer/LLM en `examples/gpu_llm_demo.dm`",
            code: "import std.gpu\nimport std.ml\n\ndef main -> Int64\n  # 1. Activaciones (SiLU, GELU, ReLU², SwiGLU, GeGLU, softcap estilo Gemma)\n  gate = [1.0_f32, 0.0_f32, -1.0_f32, 2.0_f32]\n  up   = [2.0_f32, 2.0_f32,  2.0_f32, 2.0_f32]\n  ffn  = ml.swiglu(gate, up)\n  cap  = ml.softcap([10.0_f32, -10.0_f32], 30.0_f32)\n\n  # 2. RMSNorm, Multiplicación Matricial, Softmax y Rotary Embeddings (RoPE)\n  normed = ml.rms_norm([3.0_f32, 4.0_f32], [1.0_f32, 1.0_f32])\n  mm     = ml.matmul([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32], [5.0_f32, 6.0_f32, 7.0_f32, 8.0_f32], 2, 2, 2)\n  probs  = ml.softmax([1.0_f32, 2.0_f32, 3.0_f32])\n\n  # 3. Mapeo verificado de cabezas GQA + cuantización FP4x2\n  kv_head = ml.gqa_kv_head(5, 8, 2)\n  q4      = ml.quantize_fp4x2([1.5_f32, -4.0_f32, 0.5_f32, 6.0_f32])\n  deq4    = ml.dequantize_fp4x2(q4)\n\n  puts \"backend=#{gpu.backend_name} ffn[0]=#{ffn[0]} mm[0]=#{mm[0]} top=#{ml.argmax(probs)} kv=#{kv_head} deq4=#{deq4[1]}\"\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Verifica cada kernel y ejecuta en GPU real o en fallback CPU determinista",
            code: "# 1. Demuestra matemáticamente todos los límites de GPU e invariantes (0 solvers externos)\ndm verify examples/gpu_llm_demo.dm\n\n# 2. Ejecuta automáticamente en la GPU NVIDIA / AMD / Intel de tu máquina\ndm run --verified examples/gpu_llm_demo.dm\n\n# 3. Ejecuta el mismo binario en CPU en CI (sin hardware GPU)\nDEMANTOID_GPU_BACKEND=cpu dm run --verified examples/gpu_llm_demo.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Profundiza en la Librería Estándar",
            text: "Explora cada firma y ejemplo copiable en [**`std.gpu`**](#stdlib/std.gpu) y [**`std.ml`**](#stdlib/std.ml), o consulta la referencia técnica completa en `docs/gpu.md`."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué SDKs propietarios debes tener instalados para compilar un `gpu kernel def` de Demantoid hacia NVIDIA, AMD e Intel?",
        options: [
          "CUDA Toolkit (`nvcc`), ROCm (`hipcc`) e Intel oneAPI (`icpx`)",
          "Ninguno — LLVM 23 emite PTX, AMDGCN, SPIR-V y fallback CPU directamente, y `demantoid-rt` carga el driver del usuario vía `dlopen` al ejecutar",
          "Solo CUDA Toolkit (`nvcc`)",
          "Docker con un contenedor NVIDIA"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid baja `gpu kernel def` directamente a IR de dispositivo LLVM 23 (`nvptx64`, `amdgcn`, `spirv64`) más un fallback CPU, sin requerir SDKs de fabricantes al compilar."
      },
      {
        question: "¿Qué ocurre si escribes `dispatch gpu when cap(\"cuda\")` en Demantoid?",
        options: [
          "Compila y corre únicamente en GPUs NVIDIA",
          "`dm check` lo rechaza en tiempo de compilación porque `dispatch gpu` solo permite capacidades hardware agnósticas como `\"matrix_fp8\"` o `\"subgroup_shuffle\"`",
          "Cae silenciosamente a CPU",
          "Requiere envolverlo en `trusted`"
        ],
        answerIndex: 1,
        explanation:
          "Para blindar la neutralidad del lenguaje, el typechecker prohíbe nombres de fabricantes (`cuda`, `rocm`, `nvidia`, `amd`, `intel`) y exige capacidades de hardware canónicas."
      },
      {
        question: "¿Cómo protege `dm verify` a los `verified gpu kernel def` contra corrupción de VRAM fuera de rango?",
        options: [
          "Inserta un garbage collector en la GPU",
          "Modela simbólicamente las coordenadas GPU (`0 <= gpu.id`, etc.) y demuestra matemáticamente la obligación `GpuBoundsSafe` (`0 <= idx < slice.len`) en cada acceso a `GpuSlice` antes de compilar",
          "Desactiva por completo los chequeos de límites",
          "Solo comprueba límites en tiempo de ejecución en la CPU"
        ],
        answerIndex: 1,
        explanation:
          "El verificador nativo comprueba cada índice de `GpuSlice` simbólicamente y rechaza con un contraejemplo concreto cualquier kernel que olvide guardas como `return if i >= n`."
      },
      {
        question: "¿Cuántos pesos `Float4E2M1` (FP4) caben dentro de un solo byte usando el tipo `Float4x2` de Demantoid?",
        options: [
          "1 peso por byte",
          "2 pesos por byte (nibbles bajo y alto de 4 bits), ahorrando 8× VRAM frente a `Float32`",
          "4 pesos por byte",
          "8 pesos por byte"
        ],
        answerIndex: 1,
        explanation:
          "`Float4x2` empaqueta dos flotantes OCP E2M1 de 4 bits en 1 byte (`gpu.pack_fp4x2` / `ml.quantize_fp4x2`), reduciendo 8× el consumo de memoria respecto a `Float32`."
      }
    ]
  }
];
