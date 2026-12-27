// Documentación de Demantoid — Bloque 2: Datos, Errores y Abstracción (Capítulos 2.1 - 2.6)
// Cargado antes de website/data/es/guide.js

window.DEMANTOID_BLOCK2_ES = [
  // ===========================================================================
  // CAPÍTULO 2.1: STRUCTS, MÉTODOS, ACTUALIZACIONES `with` E INVARIANTES
  // ===========================================================================
  {
    slug: "structs-and-invariants",
    part: "bloque-2",
    number: "2.1",
    title: "Structs, Métodos, Actualizaciones `with` e Invariantes",
    shortTitle: "Structs e Invariantes",
    level: "Intermedio",
    readMinutes: 14,
    cardSummary:
      "Structs con propiedad por valor, métodos @field, actualizaciones funcionales `with`, desestructuración e invariantes verificados en runtime y formalmente.",
    summary:
      "Cómo modela Demantoid los datos compuestos con structs por valor en lugar de jerarquías de clases: bloques `struct` e `impl`, acceso `@field`, constructores, actualizaciones inmutables `with`, desestructuración de campos y cláusulas `invariant` aplicadas tanto en runtime como estáticamente con `dm verify`.",
    badges: ["struct", "@field", "with", "invariant"],
    sections: [
      {
        id: "value-structs-vs-classes",
        title: "Por qué los Structs por Valor Superan a la Herencia de Clases",
        blocks: [
          {
            type: "concept",
            why: "Las jerarquías de clases acoplan el layout de memoria al comportamiento, fomentan clases base frágiles e introducen silenciosamente asignaciones en heap, indirección por vtable y estado mutable compartido.",
            when: "Siempre que modeles entidades de dominio, cabeceras de protocolo, configuraciones o servicios con estado.",
            how: "Declara un `struct` propietario para los datos, adjunta métodos en `impl`, compone comportamiento con `trait` + `via`/`delegate` y expresa reglas de integridad directamente con `invariant`."
          },
          {
            type: "p",
            text: "En Demantoid, todo `struct` normal es un **tipo de valor propietario** regido por Mutable Value Semantics (MVS). Un struct posee todos sus campos directamente en un layout plano y predecible: sin cabeceras ocultas de objeto, sin aliasing implícito por referencia y sin árbol de herencia. Al pasarlo a una función, la firma declara explícitamente si el receptor obtiene un préstamo de solo lectura (`cfg: Config`), un préstamo mutable exclusivo (`mut cfg: Config`) o la propiedad (`take cfg: Config`)."
          },
          {
            type: "table",
            caption: "`struct` propietario por valor frente a `class` OOP tradicional",
            headers: ["Dimensión", "`struct` en Demantoid", "`class` OOP tradicional"],
            rows: [
              ["**Layout de memoria**", "Campos contiguos inline (en stack o embebidos en el contenedor padre); cero punteros vtable ocultos.", "Habitualmente en heap con cabecera de objeto y puntero a vtable."],
              ["**Aliasing y mutación**", "Préstamos `mut` exclusivos; cero estado mutable compartido oculto entre referencias.", "Aliasing arbitrario de referencias; mutar un handle altera silenciosamente a otros."],
              ["**Reutilización**", "Composición plana (`via @field`, `delegate`) e `impl` de `trait` de costo cero ([Cap. 2.5](#guide/generics-traits-extend)).", "Herencia de implementación con sobrescritura virtual y acoplamiento a clases base frágiles."],
              ["**Integridad de datos**", "Cláusulas `invariant` de primera clase comprobadas en dev y demostradas estáticamente con `dm verify`.", "Aserciones ad-hoc dispersas por constructores y setters."]
            ]
          }
        ]
      },
      {
        id: "fields-impl-constructors",
        title: "`struct`, `impl`, `@field`, Constructores y Disciplina de Nombres",
        blocks: [
          {
            type: "p",
            text: "Un `struct` declara sus campos tipados; el comportamiento reside en uno o más bloques `impl Tipo ... end`. Dentro de `impl`, `@field` accede a los campos del receptor implícito `self` sin prefijos repetitivos `self.`. Todo struct recibe un constructor nombrado automático `Tipo.new(campo: val, ...)` (con shorthand al estilo TypeScript `Tipo.new(id:, host:)` cuando la variable local coincide con el nombre del campo)."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Los predicados terminan en `?`:** consultas booleanas de solo lectura como `empty?`, `tls_enabled?` o `valid?` toman un préstamo inmutable de `self`.",
              "**Los mutadores in-place terminan en `!`:** los sufijos `?` y `!` son **convenciones de nombres** verificadas por estilo/linter para que las mutaciones salten a la vista; la mutabilidad real la impone MVS estáticamente (modificar `@field` exige un receptor `mut` en la llamada sin importar el nombre).",
              "**Constructores fábrica:** define métodos asociados como `def open(...) -> Account` dentro de `impl` para validar entradas, calcular valores por defecto o promover parámetros `StrView` a `String` propietarios mediante `.to_string`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Layout de struct, métodos `impl`, `@field` y shorthand de argumentos",
            code: "pub struct ServerConfig\n  host: String\n  port: UInt16\n  tls: Bool\n  max_conns: Int64\nend\n\nimpl ServerConfig\n  pub def local(port: UInt16 = 8080_u16) -> ServerConfig\n    host = \"127.0.0.1\".to_string\n    ServerConfig.new(host:, port:, tls: false, max_conns: 128)\n  end\n\n  pub def secure? -> Bool = @tls && @port == 443_u16\n\n  pub def scale_pool!(limit: Int64)\n    @max_conns = limit\n  end\nend"
          }
        ]
      },
      {
        id: "with-and-destructuring",
        title: "Actualizaciones Funcionales (`with`) y Desestructuración de Campos",
        blocks: [
          {
            type: "p",
            text: "Cuando quieres derivar una copia modificada de una configuración o instantánea de estado sin mutar la original, usa la actualización funcional `cfg with { campo: nuevo_val }`. El compilador construye un nuevo valor copiando/clonando los campos no modificados y aplicando tus cambios — incluyendo shorthand (`cfg with { port:, tls: true }`). Combínalo con la desestructuración estilo TypeScript (`{ host, port } = cfg` o `{ host: h, port: p } = cfg`) para extraer solo los campos que necesitas."
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Qué ocurre con cada campo no modificado en `with`?",
            text: "Los campos `String` se clonan en **O(1)** (ARC COW o copia SSO de 23B). Los campos `Array[T]` no modificados se **clonan en profundidad O(N)** salvo que construyas el struct moviéndolos con `take`. Y si el struct contiene un **recurso solo-movimiento con `impl Drop`** (como `File` o `Pool[T]`), `with` no puede clonarlo implícitamente: reconstruye el valor pasando `take` explícitamente."
          },
          {
            type: "tabs",
            title: "Mutación in-place (`mut`) frente a actualización funcional (`with`) + desestructuración",
            tabs: [
              {
                label: "`with` funcional (inmutable)",
                lang: "dm",
                intro: "Deja `base` intacto y devuelve un valor nuevo; además funciona de forma limpia dentro de funciones `verified`.",
                code: "base = ServerConfig.local(8080_u16)\nport = 443_u16\n\n# Actualización funcional con shorthand (`port:`) + override (`tls: true`)\nprod = base with { port:, tls: true }\n\n# Desestructuración con shorthand y renombrado\n{ host, port: p, tls } = prod\nputs \"#{host}:#{p} tls=#{tls} (base sigue en #{base.port})\""
              },
              {
                label: "Mutación in-place (`!`)",
                lang: "dm",
                intro: "Las variables locales son mutables por defecto (mutación in-place con cero asignaciones); los parámetros de función exigen `mut` explícito para garantizar exclusividad.",
                code: "cfg = ServerConfig.local(8080_u16)\ncfg.scale_pool!(512)\n\n# Las variables locales son mutables por defecto; los parámetros exigen `mut`\nputs \"max_conns escalado=#{cfg.max_conns}\""
              }
            ]
          }
        ]
      },
      {
        id: "struct-invariants",
        title: "Cláusulas `invariant` en Structs (Runtime + Prueba Estática)",
        blocks: [
          {
            type: "p",
            text: "Un `struct` puede declarar una o más cláusulas **`invariant`** directamente en su cuerpo. Esto convierte reglas de dominio como `@balance <= @credit_limit` o `@head < @capacity` en especificaciones ejecutables:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**En `dm verify` / `dm build --verified`:** el verificador formal nativo en Rust puro **asume** automáticamente cada `invariant` directo y anidado al entrar en un método `verified` y **demuestra** que sigue cumpliéndose en constructores (`Tipo.new`), expresiones `with` y salidas de métodos `mut`.",
              "**Si un invariante se rompe en código no verificado (`Tipo.new`, `with` o salida de método):** las guardias en runtime permanecen activas por defecto y abortan rápido con código de salida `101` (salvo que desactives explícitamente los contratos en runtime con `--no-runtime-contracts`).",
              "**Rotura temporal a mitad de método:** un método puede violar temporalmente el invariante entre dos líneas intermedias (p. ej. al actualizar `@balance` y `@credit_limit` por separado), siempre que el invariante vuelva a cumplirse antes de retornar.",
              "**Mutación directa desde código externo (`acc.balance = ...`):** asignar campos directamente desde fuera elude los métodos de validación; para blindar invariantes de dominio entre módulos, mantén el estado encapsulado y expón constructores y mutadores validados en `impl`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            verify: true,
            title: "account_invariants.dm — `invariant` de struct, métodos `verified`, `with` y desestructuración",
            code: "module AccountInvariants\n\npub struct LedgerAccount\n  id: UInt64\n  owner: String\n  balance: UInt64\n  credit_limit: UInt64\n\n  invariant @balance <= @credit_limit\nend\n\nimpl LedgerAccount\n  pub def open(id: UInt64, owner: StrView, credit_limit: UInt64) -> LedgerAccount\n    LedgerAccount.new(id:, owner: owner.to_string, balance: 0_u64, credit_limit:)\n  end\n\n  pub def empty? -> Bool = @balance == 0_u64\n\n  pub verified total def deposit!(amount: UInt64) -> Bool\n    requires amount <= @credit_limit - @balance\n    ensures  @balance == old(@balance) + amount\n\n    @balance += amount\n    true\n  end\n\n  pub verified total def withdraw!(amount: UInt64) -> Bool\n    requires amount <= @balance\n    ensures  @balance == old(@balance) - amount\n\n    @balance -= amount\n    true\n  end\nend\n\ndef main -> Int64\n  acc = LedgerAccount.open(1_u64, \"Ada\", 10_000_u64)\n  acc.deposit!(3_500_u64)\n  acc.withdraw!(500_u64)\n\n  # Actualización funcional (`with`): clona de forma segura los campos propietarios no modificados\n  upgraded = acc with { credit_limit: 50_000_u64 }\n\n  # Desestructuración con shorthand y renombrado de campos\n  { owner, balance: bal, credit_limit: cap } = upgraded\n  puts \"#{owner}: #{bal}/#{cap} (empty=#{upgraded.empty?})\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Los `struct` persistentes poseen todos sus campos — nunca `StrView` ni `Bytes`",
            text: "Como Demantoid elimina las anotaciones de lifetime `<'a>`, un `struct` normal no puede almacenar vistas de segunda clase como `StrView` o `Bytes`. Guarda un `String` propietario (24B con SSO inline de 23B) en structs persistentes, o declara un `view struct` de stack para parsers zero-copy (ver [Cap. 3.2](#guide/second-class-views) y [Cap. 5.1](#guide/formal-verification-1))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué ocurre con los campos propietarios no modificados (como un `String`) al evaluar `prod = base with { port: 443_u16 }`?",
        options: [
          "Se mueven fuera de `base`, invalidando `base`",
          "Se clonan de forma segura en `prod` (clon ARC O(1) para `String` en heap, copia bit a bit para SSO), dejando `base` intacto",
          "Quedan en aliasing mediante un puntero mutable compartido",
          "`with` solo funciona en structs `Copy` sin campos propietarios"
        ],
        answerIndex: 1,
        explanation:
          "Las actualizaciones funcionales `with` preservan la semántica por valor MVS: los campos propietarios no modificados se clonan de forma segura para que `base` y `prod` sigan siendo independientes."
      },
      {
        question: "¿Cómo trata `dm verify` la cláusula `invariant @balance <= @credit_limit` de un `struct`?",
        options: [
          "Como un comentario de documentación ignorado por el compilador",
          "Asume que el invariante se cumple al entrar en métodos `verified` y demuestra estáticamente que sigue cumpliéndose al salir",
          "Solo lo comprueba en `dm test` y lo ignora en `dm verify`",
          "Recorta silenciosamente `@balance` si supera `@credit_limit`"
        ],
        answerIndex: 1,
        explanation:
          "Los `invariant` de struct se asumen como precondiciones al entrar en métodos `verified` y generan obligaciones de prueba al salir, garantizando que el invariante nunca se rompa."
      },
      {
        question: "¿Por qué `dm check` rechaza `struct User { name: StrView }`?",
        options: [
          "`StrView` está obsoleto",
          "Los `struct` persistentes deben poseer sus campos bajo MVS para prescindir de `<'a>`; las vistas viven en parámetros o `view struct`",
          "`StrView` solo admite caracteres ASCII",
          "Todos los campos de un `struct` deben ser `Copy`"
        ],
        answerIndex: 1,
        explanation:
          "Mantener las vistas de segunda clase (`StrView`, `Bytes`, `view struct`) fuera de structs persistentes impide referencias colgantes por construcción sin parámetros de lifetime."
      },
      {
        question: "¿Qué hace `{ owner, balance: bal } = upgraded`?",
        options: [
          "Crea un `Map` nuevo con dos claves",
          "Desestructura `upgraded.owner` en `owner` y `upgraded.balance` en un enlace renombrado `bal`",
          "Muta `upgraded.balance` para igualarlo a `bal`",
          "Comprueba igualdad estructural entre `owner` y `bal`"
        ],
        answerIndex: 1,
        explanation:
          "La desestructuración de structs admite tanto enlaces abreviados (`owner`) como renombrados (`balance: bal`), igual que en TypeScript."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2.2: ENUMS CON PAYLOAD (ADTs) Y ESTADOS ILEGALES IRREPRESENTABLES
  // ===========================================================================
  {
    slug: "enums-and-adts",
    part: "bloque-2",
    number: "2.2",
    title: "Enums con Payload (ADTs) y Estados Ilegales Irrepresentables",
    shortTitle: "Enums y ADTs",
    level: "Intermedio",
    readMinutes: 13,
    cardSummary:
      "Enums unitarios y con payload, uniones etiquetadas compactas, optimización niche de Option, layout solapado de Result y máquinas de estados exhaustivas.",
    summary:
      "Cómo los Tipos de Datos Algebraicos (ADTs) en Demantoid combinan layouts de memoria compactos sin boxing con `match` exhaustivo en compilación para eliminar combinaciones inválidas por construcción.",
    badges: ["enum", "ADTs", "Layout Niche", "match Exhaustivo"],
    sections: [
      {
        id: "unit-and-payload-enums",
        title: "Enums Unitarios y Enums con Payload (Tipos Suma)",
        blocks: [
          {
            type: "concept",
            why: "Las banderas booleanas y campos anulables (`is_shipped: Bool`, `tracking: String?`, `cancel_reason: String?`) se multiplican en 2^N combinaciones, la mayoría imposibles (como un pedido enviado y cancelado a la vez).",
            when: "Siempre que un valor sea estrictamente uno de varios casos mutuamente excluyentes, cada uno con sus propios datos.",
            how: "Declara un `enum` unitario para discriminantes puros o un `enum` con payload (unión etiquetada) donde cada variante transporte solo los campos válidos en ese estado, y maneja todos los casos con `match` exhaustivo."
          },
          {
            type: "p",
            text: "Demantoid soporta tanto **enums unitarios** (discriminantes enteros compactos) como **enums con payload** (ADTs / tipos suma) donde cada variante lleva cero, uno o varios campos tipados. La construcción y el pattern matching siempre usan la ruta explícita `NombreEnum::Variante` para evitar colisiones entre módulos."
          },
          {
            type: "code",
            lang: "dm",
            title: "Enums unitarios y enums con payload con datos tipados por variante",
            code: "# Enum unitario: solo discriminante compacto\npub enum HttpMethod = Get | Post | Put | Delete\n\n# Enum con payload (ADT): cada variante lleva sus datos exactos\npub enum Shape =\n  Circle(Float64) |\n  Rect(Float64, Float64) |\n  Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.141592653589793 * r * r\n  when Shape::Rect(w, h) then w * h\n  when Shape::Empty      then 0.0\n  end\nend"
          }
        ]
      },
      {
        id: "memory-layout-niche",
        title: "Layout Compacto Alineado, Optimización Niche de `Option` y `Result` Solapado",
        blocks: [
          {
            type: "p",
            text: "A diferencia de las jerarquías con boxing en heap de Java/Go o los objetos etiquetados con punteros de lenguajes de scripting, Demantoid coloca enums, `Option[T]` y `Result[T, E]` **sin boxing e inline** con alineación óptima para LLVM:"
          },
          {
            type: "table",
            caption: "Layout de memoria de bajo nivel de los tipos suma en Demantoid",
            headers: ["Tipo", "Representación en memoria", "Por qué importa"],
            rows: [
              ["**`enum` unitario**", "Un único discriminante entero compacto (`i8` / `i32`)", "Cero sobrecarga de payload; cabe en un registro de CPU y baja a jump tables."],
              ["**`enum` con payload**", "Tag discriminante + unión alineada al tamaño de la variante mayor", "El tamaño es `tag + padding + max(sizeof(variante))`, nunca la suma de todas las variantes y sin boxing en heap."],
              ["**`Option[T]` (`T?`)**", "Optimización *niche* cuando `T` posee patrones de bits inválidos (`Bool`, `Box[T]?` en 8 B con `null = None`, `Handle[T]?` en 8 B con `gen == 0`, tags no nulos); si no, `{ i8, T }` sin boxing", "Cero byte extra de tag en tipos con niche (`Box[T]?`, `Handle[T]?`, `Bool?`); amigable con stack/registros y cero punteros GC."],
              ["**`Result[T, E]`**", "Unión solapada `{ i8, union(T, E) }`", "`Ok(T)` y `Err(E)` comparten el mismo espacio de payload en lugar de reservar `sizeof(T) + sizeof(E)`."]
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Polimorfismo sin asignaciones, enums recursivos (`indirect enum`) y métodos `impl`",
            text: "Cuando el conjunto de variantes se conoce en compilación (nodos AST, widgets UI, tramas de protocolo), un `enum` con payload combinado con `impl Trait for MiEnum via variants` ([Cap. 2.5](#guide/generics-traits-extend)) ofrece despacho polimórfico con **cero heap y cero indirección de vtable**. Los enums también admiten bloques `impl MiEnum` propios, y cuando una variante tiene varios campos conviene envolver un `struct` nombrado dentro de ella (p. ej. `Shipped(ShipmentInfo)`). ¿Y si necesitas un **enum recursivo** como un árbol AST (`Lit(Int64) | Add(Expr, Expr)`)? Sin indirección tendría tamaño infinito y `dm check` lo rechaza con **`T0025`**: basta añadir la palabra clave **`indirect enum Expr = ...`** (que empaqueta los payloads recursivos en `Box[T]` automáticamente, con un único dueño y `Drop` recursivo, sin necesitar `Pool[T]`). Reserva `Pool[T]` + `Handle[T]?` solo para grafos, objetivos compartidos o punteros al padre ([Cap. 3.3](#guide/regions-and-pools))."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "indirect_ast_expr.dm — AST recursivo propio con `indirect enum` (Capa 1, cero Pool)",
            code: "module IndirectAstExpr\n\n# `indirect enum` añade indirección `Box[T]` automática a las cargas recursivas (0 Pool, 0 <'a>)\nindirect enum Expr =\n  | Lit(Int64)\n  | Add(Expr, Expr)\n  | Mul(Expr, Expr)\n\ndef eval(e: Expr) -> Int64\n  match e\n  when Expr::Lit(n)    then n\n  when Expr::Add(a, b) then eval(a) + eval(b)\n  when Expr::Mul(a, b) then eval(a) * eval(b)\n  end\nend\n\ndef main -> Int64\n  tree = Expr::Add(Expr::Lit(2), Expr::Mul(Expr::Lit(3), Expr::Lit(4)))\n  assert eval(tree) == 14\n  puts \"eval(2 + 3 * 4) = #{eval(tree)}\"\n  0\nend",
            caption: "Cada subárbol tiene un único dueño y se libera recursivamente al salir de `main` (detalles completos de `indirect` y `Box[T]` en el [Cap. 3.3](#guide/regions-and-pools))."
          }
        ]
      },
      {
        id: "illegal-states-unrepresentable",
        title: "Hacer Irrepresentables los Estados Ilegales en Máquinas de Estados",
        blocks: [
          {
            type: "p",
            text: "El mayor beneficio de los enums con payload es codificar ciclos de vida de protocolos o negocio directamente en el sistema de tipos. En lugar de comprobar `if order.shipped && order.tracking != nil && !order.cancelled` en diez sitios, cada estado transporta **únicamente** los datos que existen en ese estado:"
          },
          {
            type: "compare",
            leftTitle: "Struct frágil con sopa de booleanos (estados ilegales posibles)",
            leftLang: "dm",
            leftCode: "struct BadOrder\n  cents: Int64\n  submitted: Bool\n  shipped: Bool\n  cancelled: Bool\n  invoice_id: String?\n  tracking: String?\n  cancel_reason: String?\nend\n# Nada impide `shipped: true, cancelled: true, tracking: nil`.",
            rightTitle: "Máquina de estados ADT (estados ilegales irrepresentables)",
            rightLang: "dm",
            rightCode: "enum OrderState =\n  Draft(Int64) |\n  Submitted(Int64, String) |\n  Shipped(Int64, String, String) |\n  Cancelled(String)\n# Un pedido `Shipped` SIEMPRE tiene cents, invoice_id y tracking.\n# Un pedido `Draft` NO PUEDE tener número de seguimiento."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "order_state_machine.dm — Máquina de estados ADT completa con `match` exhaustivo",
            code: "module OrderStateMachine\n\nenum OrderState =\n  Draft(Int64) |\n  Submitted(Int64, String) |\n  Shipped(Int64, String, String) |\n  Cancelled(String)\n\ndef submit(state: OrderState, invoice_id: StrView) -> Result[OrderState, StrView]\n  match state\n  when OrderState::Draft(cents)\n    return Err(\"cannot submit empty order\") if cents <= 0\n    Ok(OrderState::Submitted(cents, invoice_id.to_string))\n  when OrderState::Submitted(_, _) then Err(\"already submitted\")\n  when OrderState::Shipped(_, _, _) then Err(\"already shipped\")\n  when OrderState::Cancelled(_) then Err(\"order was cancelled\")\n  end\nend\n\ndef ship(state: OrderState, tracking: StrView) -> Result[OrderState, StrView]\n  match state\n  when OrderState::Submitted(cents, inv)\n    Ok(OrderState::Shipped(cents, inv, tracking.to_string))\n  when OrderState::Draft(_) then Err(\"submit before shipping\")\n  when OrderState::Shipped(_, _, _) then Err(\"already shipped\")\n  when OrderState::Cancelled(_) then Err(\"order was cancelled\")\n  end\nend\n\ndef describe(state: OrderState) -> String\n  match state\n  when OrderState::Draft(cents)          then \"draft(#{cents}c)\"\n  when OrderState::Submitted(cents, inv) then \"submitted(#{inv}: #{cents}c)\"\n  when OrderState::Shipped(_, inv, trk)  then \"shipped(#{inv}, tracking=#{trk})\"\n  when OrderState::Cancelled(reason)     then \"cancelled(#{reason})\"\n  end\nend\n\ndef main -> Int64\n  s0 = OrderState::Draft(4_999)\n  s1 = submit(s0, \"INV-1042\") or return 1\n  s2 = ship(s1, \"TRK-9981\") or return 1\n  puts describe(s2)\n  0\nend"
          },
          {
            type: "p",
            text: "Cuando haces `match` sobre un enum prestado con payloads propietarios como `String` (`when OrderState::Submitted(cents, inv)`), enlazar `inv` presta o clona `String` en O(1) COW dejando el enum original intacto. Si una variante transporta un recurso solo-movimiento con `impl Drop` (como `File`), extraerlo por valor exige poseer el enum mediante `take` (de lo contrario `dm check` lo rechaza con `M0006`). Además, los enums unitarios admiten `==`/`!=` directamente, mientras que los enums con payload requieren `#[derive(Equatable)]` o un `impl Equatable` explícito."
          }
        ]
      },
      {
        id: "exhaustiveness-and-evolution",
        title: "`match` Exhaustivo como Red de Seguridad al Refactorizar",
        blocks: [
          {
            type: "p",
            text: "`dm check` verifica **exhaustividad** en todo `match` sobre `enum`, `Option`, `Result` y `Bool`. Cuando tu producto evoluciona y añades una variante nueva — por ejemplo `Refunded(Int64, String)` a `OrderState` — el compilador señala al instante cada `match` del proyecto que debe contemplarla, siempre que evites comodines `when _` innecesarios. Ten en cuenta también que las ramas con guarda (`when Shape::Circle(r) if r > 0.0`) se evalúan en runtime y **no satisfacen la exhaustividad** por sí solas: necesitarás una rama sin guarda de respaldo (como `when Shape::Circle(_)`) para cubrir el resto de valores."
          },
          {
            type: "compare",
            leftTitle: "Variante olvidada en `match`",
            leftLang: "dm",
            leftCode: "enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty\n\ndef area(s: Shape) -> Float64\n  match s\n  when Shape::Circle(r)  then 3.14159 * r * r\n  when Shape::Rect(w, h) then w * h\n  end\nend",
            rightTitle: "Diagnóstico real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check shape_incomplete.dm\nerror: non-exhaustive `match` on enum `Shape`: missing variant(s) Empty\n  --> shape_incomplete.dm:4:3\n   |\n  4|   match s\n   |   ^^^^^^^"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Evita `when _` en máquinas de estados de dominio",
            text: "Listar cada variante explícitamente convierte futuras ampliaciones del enum en una lista de tareas verificada por el compilador. Usa `when _` solo cuando realmente quieras decir «cualquier otra variante, incluidas las futuras» (ver [Cap. 1.2](#guide/control-flow-and-matching) para multipatrones y patrones de rango)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cómo se dispone en memoria un `enum` con payload en Demantoid (como `enum Shape = Circle(Float64) | Rect(Float64, Float64) | Empty`)?",
        options: [
          "Cada variante se asigna en heap tras un puntero GC",
          "Sin boxing e inline: un discriminante más una unión alineada del tamaño de la variante más grande",
          "Concatenando la suma de tamaños de todas las variantes",
          "Como un mapa hash de nombres de campo a valores en caja"
        ],
        answerIndex: 1,
        explanation:
          "Los enums con payload son uniones etiquetadas sin boxing: el almacenamiento del payload se solapa entre variantes, por lo que el tamaño depende de la variante mayor y no de la suma."
      },
      {
        question: "¿Por qué modelar un ciclo de vida como `enum OrderState = Draft(...) | Submitted(...) | Shipped(...) | Cancelled(...)` supera a un struct lleno de `Bool` y `Option`?",
        options: [
          "Porque los structs no admiten campos `Bool`",
          "Porque cada estado lleva solo los campos válidos en ese estado, haciendo irrepresentables las combinaciones contradictorias en compilación",
          "Porque los enums se serializan automáticamente a JSON",
          "Porque los enums evitan la comprobación de exhaustividad de `dm check`"
        ],
        answerIndex: 1,
        explanation:
          "Codificar estados como variantes ADT impide combinaciones inválidas (como `shipped: true` con `tracking: nil`) por construcción, y `match` exhaustivo garantiza tratar cada estado."
      },
      {
        question: "¿Por qué conviene listar todas las variantes explícitamente en lugar de escribir `when _` en un `match` sobre un enum de estado de dominio?",
        options: [
          "`when _` es un error de sintaxis en enums con payload",
          "`when _` es más lento en tiempo de ejecución",
          "Las ramas explícitas aseguran que `dm check` señale cada `match` automáticamente si se añade una variante nueva en el futuro",
          "`when _` desactiva la optimización niche de LLVM"
        ],
        answerIndex: 2,
        explanation:
          "Un comodín `when _` absorbe silenciosamente las variantes nuevas, ocultando los puntos donde la lógica de dominio debe actualizarse."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2.3: MANEJO DE ERRORES: `Option`, `Result`, `try` Y `or`
  // ===========================================================================
  {
    slug: "error-handling",
    part: "bloque-2",
    number: "2.3",
    title: "Manejo de Errores: `Option`, `Result`, `try` y `or`",
    shortTitle: "Manejo de Errores",
    level: "Intermedio",
    readMinutes: 16,
    cardSummary:
      "La regla `?` vs `try`, estrechamiento de flujo en Option[T], Result[T, E] con prefijo `try` y RAII/defer, fallbacks `or` y std.error.",
    summary:
      "Manejo explícito de errores sin excepciones en Demantoid: por qué `?` se reserva para predicados y opcionales mientras la propagación usa siempre el prefijo `try`, estrechamiento y ensanchamiento automático de `Option[T]`, `Result[T, E]` + fallbacks `or` con `defer`/RAII determinista, y la jerarquía unificada de `std.error`.",
    badges: ["Option[T]", "Result[T, E]", "try", "or", "std.error"],
    sections: [
      {
        id: "why-try-not-question-mark",
        title: "La Regla `?` frente a `try`",
        blocks: [
          {
            type: "concept",
            why: "En Ruby, `?` al final de un identificador (`empty?`, `valid?`) indica un predicado booleano puro. Sobrecargar `?` postfijo para propagar errores (como en Rust) genera ambigüedad visual entre consultar un predicado (`file.open?`) y abortar el flujo con retorno temprano.",
            when: "Cada vez que leas o escribas código falible en Demantoid.",
            how: "Reserva `?` estrictamente para predicados booleanos (`empty?`), tipos opcionales (`T?`), navegación segura (`?.`) y coalescencia (`??`, `??=`). Usa siempre el prefijo **`try`** para propagar errores, de modo que cada salida temprana destaque a la izquierda."
          },
          {
            type: "table",
            caption: "Separación limpia entre `?` (predicados/opcionales) y `try` (propagación de errores)",
            headers: ["Sintaxis", "Función", "Ejemplo"],
            rows: [
              ["`nombre?`", "Método o función predicado booleano", "`items.empty?`, `err.not_found?`, `res.ok?`"],
              ["`T?`", "Abreviatura de `Option[T]`", "`port: Int64?`, `user: User?`"],
              ["`a?.b` / `a&.b`", "Navegación segura sobre `Option[T]`", "`city = profile?.address?.city`"],
              ["`a ?? b` / `a ??= b`", "Coalescencia perezosa / asignación coalescente", "`timeout = cfg.timeout ?? 30`"],
              ["`try expr`", "**Propagación prefija de errores** sobre `Result[T, E]` u `Option[T]`", "`cfg = try load_config(path)`"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Sin excepciones ni `.unwrap` (`T0020`) — y qué significa «panic-free»",
            text: "A diferencia de Rust, Demantoid no tiene excepciones y **prohíbe `.unwrap` y `.unwrap_err` en compilación** con **`T0020`** (*«`.unwrap` does not exist in Demantoid (Demantoid is a panic-free language)»*). Todo `Option[T]` y `Result[T, E]` se maneja explícitamente con `??`, `??=`, `?.`, `try`, `or return`/`or next`/`or break`, `if v = opt` o `match` exhaustivo. Las trampas en tiempo de ejecución (índice fuera de rango, división por cero o `invariant` roto en código no verificado) existen solo como redes de seguridad *fail-fast* y se eliminan estáticamente en código `verified`."
          }
        ]
      },
      {
        id: "option-and-narrowing",
        title: "`Option[T]` / `T?`: Estrechamiento por Flujo de Control y Ensanchamiento Automático",
        blocks: [
          {
            type: "p",
            text: "Demantoid no tiene punteros nulos implícitos. Los valores ausentes se expresan explícitamente con `Option[T]` (`T?`), construidos con `Some(v)` o `None` (`nil`). Al estilo de TypeScript, el comprobador de tipos analiza guardias de control de flujo — `if opt != nil`, `if opt.some?`, `return ... if opt == nil`, `while opt != nil` — y **estrecha automáticamente** `opt` de `T?` a `T` con cero copias y cero `.unwrap`. También puedes desenrollar directamente con `if v = opt ... else ... end`."
          },
          {
            type: "table",
            caption: "Métodos y operadores esenciales sobre `Option[T]`",
            headers: ["Forma", "Comportamiento"],
            rows: [
              ["`Some(v)` / `None` / `nil`", "Construye un `Option[T]` presente o ausente."],
              ["`.some?` / `.none?`", "Predicados booleanos (también reconocidos por el estrechamiento de flujo)."],
              ["`opt ?? fallback`", "Coalescencia perezosa: evalúa `fallback` solo si `opt` es `None`."],
              ["`opt ??= init`", "Asignación coalescente perezosa: evalúa y guarda `init` solo si `opt` es `None`."],
              ["`if v = opt ... end`", "Desenvuelve `opt` en un enlace `v: T` válido dentro de la rama `then`."],
              ["`opt or return ...` / `or do ... end`", "Extrae `T`, diverge (`return`/`next`/`break`) o calcula un fallback multilínea."]
            ]
          },
          {
            type: "p",
            text: "El estrechamiento aplica a **variables locales y parámetros** y es **sólido ante mutaciones**: si a una variable `mut` estrechada se le vuelve a asignar `nil` (u otro `Option[T]`), el comprobador de tipos la **ensancha inmediatamente** de vuelta a `Option[T]`. Para campos de `struct` (como `prof.address`), enlaza primero una variable local con `if addr = prof.address ... end` para trabajar sobre un valor estrechado estable:"
          },
          {
            type: "compare",
            leftTitle: "widening_error.dm (reasignar `nil` revierte el estrechamiento)",
            leftLang: "dm",
            leftCode: "def add_one(mut x: Int64?) -> Int64\n  return 0 if x == nil\n  # Aquí `x` está estrechado a `Int64`...\n  x = nil\n  # Reasignar `nil` ensancha `x` de inmediato a `Option[Int64]`\n  x + 1\nend",
            rightTitle: "Salida real de `dm check`",
            rightLang: "text",
            rightCode: "$ dm check widening_error.dm\nerror: return type mismatch: expected `Int64`, found `Option(Int64)`\n  --> widening_error.dm:6:3\n   |\n  6|   x + 1\n   |   ^^^^^"
          }
        ]
      },
      {
        id: "result-try-or-raii",
        title: "`Result[T, E]`, Prefijo `try` con RAII/`defer` y Fallbacks `or`",
        blocks: [
          {
            type: "p",
            text: "Los fallos recuperables devuelven `Result[T, E]` (`Ok(val)` o `Err(err)`). El prefijo `try expr` extrae `Ok(v)` o retorna `Err(e)` inmediatamente de la función actual — **ejecutando de forma determinista cada bloque `defer` activo y cada destructor `impl Drop` en orden LIFO** antes de salir. Sin runtime de desenrollado de excepciones ni fugas de recursos."
          },
          {
            type: "p",
            text: "Cuando prefieres controlar el flujo localmente en lugar de propagar el error tal cual, usa las formas **`or`** (válidas tanto en `Option[T]` como en `Result[T, E]`):"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`val = expr or return Err(...)`:** transforma un `Option` o error de bajo nivel en un error de dominio al salir.",
              "**`val = expr or next` / `or break`:** salta registros corruptos o detiene bucles limpiamente.",
              "**`val = expr or fallback`:** sustituye con un valor por defecto en una sola expresión.",
              "**`val = expr or do ... end`:** registra logs, métricas o recuperación multipaso y devuelve un valor alternativo."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si `try` se usa con `Option[T]`, `main -> Int64` o tipos de error distintos?",
            text: "`try` funciona sobre `Result[T, E]` (retornando `Err(e)`) y sobre `Option[T]` (retornando `None`) cuando la función contenedora devuelve un tipo compatible; usar `try` dentro de `def main -> Int64` es error de compilación (manéjalo con `match`, `??` u `or return 1`). Si los tipos de error difieren (`Result[T, E1]` dentro de `-> Result[U, E2]`), **no hay conversiones implícitas ocultas**: mapea explícitamente con `.map_err(...)` u `or return Err(...)`. Y si necesitas inspeccionar el valor `e` del error, usa `match` (ya que `or return` / `or do ... end` tratan el fallo sin enlazar `e`)."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "error_flow_demo.dm — Estrechamiento, `?.`, `??=`, `.map_err`, `or next`/`or break`, `try` y `defer` en bucles",
            code: "module ErrorFlowDemo\nimport std.error\nimport std.text.string\n\nenum ConfigError = MissingHost | InvalidPort(Int64) | BadPortText\n\nstruct Address\n  city: String\nend\n\nstruct Profile\n  address: Address?\nend\n\nstruct Endpoint\n  host: String\n  port: Int64\nend\n\ndef parse_port(raw: Int64?) -> Result[Int64, ConfigError]\n  # Estrechamiento por flujo de control: `raw` pasa de `Int64?` a `Int64`\n  return Ok(8080) if raw == nil\n  return Err(ConfigError::InvalidPort(raw)) unless 1 <= raw <= 65_535\n  Ok(raw)\nend\n\ndef parse_port_text(raw: StrView) -> Result[Int64, ConfigError]\n  # `.map_err` convierte errores de parseo en errores de dominio antes de `try`\n  n = try raw.trim.parse_int.map_err(|_| ConfigError::BadPortText)\n  parse_port(Some(n))\nend\n\ndef build_endpoint(host: StrView?, raw_port: Int64?) -> Result[Endpoint, ConfigError]\n  # `defer` de función se ejecuta en TODA salida (incluso cuando `try` retorna `Err`)\n  defer { puts \"releasing validation lock\" }\n\n  h = host or return Err(ConfigError::MissingHost)\n  port = try parse_port(raw_port)\n  Ok(Endpoint.new(host: h.to_string, port:))\nend\n\ndef sum_valid_ports(entries: Array[StrView]) -> Int64\n  total = 0\n  for raw in entries\n    # `defer` dentro de un bucle se ejecuta al final de CADA iteración\n    defer { }\n    break if raw == \"STOP\"\n    port = parse_port_text(raw) or next\n    total += port\n  end\n  total\nend\n\ndef main -> Int64\n  # Navegación segura `?.` + asignación coalescente perezosa `??=`\n  prof: Profile? = Some(Profile.new(address: Some(Address.new(city: \"Zurich\".to_string))))\n  city = prof?.address?.city ?? \"unknown\"\n  cached_port: Int64? = nil\n  cached_port ??= 443\n\n  ep = build_endpoint(Some(\"api.demantoid.dev\"), cached_port) or do\n    puts \"falling back to local endpoint\"\n    Endpoint.new(host: \"127.0.0.1\".to_string, port: 8080)\n  end\n  total = sum_valid_ports([\"80\", \"bad\", \"443\", \"STOP\", \"9000\"])\n  puts \"#{ep.host}:#{ep.port} city=#{city} sum=#{total}\"\n  0\nend"
          }
        ]
      },
      {
        id: "std-error-hierarchy",
        title: "Errores Estructurados Estándar (`std.error` y el Trait `Error`)",
        blocks: [
          {
            type: "p",
            text: "En lugar de pasar cadenas sin tipar entre subsistemas, `std.error` proporciona una jerarquía unificada de structs de error que implementan el trait **`Error`** de `std.prelude` (`def message -> StrView`, `def code -> Int64`) y `Printable` (`def to_s -> String`):"
          },
          {
            type: "table",
            caption: "Tipos de error estructurados en `std.error`",
            headers: ["Tipo de Error", "Dominio y metadatos clave", "Predicados / Categorías"],
            rows: [
              ["`IoError`", "Archivos, syscalls OS, pipes, sockets (`kind: IoErrorKind`, `os_code: Int32`, `detail: String`).", "`not_found?`, `permission_denied?`, `already_exists?`, `would_block?`, `timed_out?`"],
              ["`ParseError`", "JSON, TOML, YAML, CSV, URLs, parsers numéricos/fechas (`line`, `col`, `detail`).", "Diagnósticos estructurados con línea y columna."],
              ["`NetError`", "Resolución DNS, TCP/UDP/HTTP/WebSocket (`kind: NetErrorKind`, `os_code`, `detail`).", "Clasifica timeouts, conexiones rechazadas y fallos de protocolo."],
              ["`CryptoError`", "Fallos de autenticación AEAD, claves débiles, falta de entropía (`kind: CryptoErrorKind`, `detail`).", "`auth_failed?`, `weak_key?`, `entropy_unavailable?`"],
              ["`TlsError`", "Handshake y verificación de certificados OpenSSL TLS 1.2/1.3 (`os_code: Int64`, `detail`).", "Conserva el código TLS subyacente y el detalle legible."],
              ["`DbError`", "Errores de SQLite3 en prepare/bind/step (`sqlite_code: Int64`, `detail`).", "Transporta el código exacto de SQLite y el contexto SQL."]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Limpieza determinista con RAII + `try`",
            text: "Cada `File`, `TcpStream`, `TlsStream` y `PreparedStmt` implementa `impl Drop`, por lo que combinar `try` con RAII garantiza que sockets, descriptores y transacciones jamás se fuguen en rutas de error (ver [Cap. 3.1](#guide/mvs-ownership-raii) y [Cap. 6.3](#guide/std-net-crypto-and-data))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué Demantoid usa el prefijo `try expr` en lugar del postfijo `expr?` para propagar `Result`?",
        options: [
          "Porque `?` no es un carácter ASCII válido en Demantoid",
          "Porque `?` se reserva para predicados booleanos (`empty?`, `ok?`) y operadores opcionales (`T?`, `?.`, `??`), de modo que `try` hace inconfundible cada retorno temprano",
          "Porque `try` captura excepciones de C++",
          "Porque Demantoid no admite operadores postfijos"
        ],
        answerIndex: 1,
        explanation:
          "Reservar `?` en exclusiva para predicados y opcionales elimina toda ambigüedad visual entre consultas puras (`file.open?`) y propagación con retorno temprano (`try file.open`)."
      },
      {
        question: "Cuando `port = try parse_port(raw)` recibe un `Err(e)`, ¿qué ocurre con los bloques `defer` activos y los valores RAII (`impl Drop`) locales?",
        options: [
          "Se omiten porque `try` hace un salto directo",
          "Se ejecutan todos de forma determinista en orden LIFO antes de retornar `Err(e)`",
          "Solo se ejecuta `defer`; `impl Drop` se omite",
          "Solo se ejecutan si se compila con `--verified`"
        ],
        answerIndex: 1,
        explanation:
          "El prefijo `try` baja a un retorno temprano estructurado que ejecuta todos los bloques `defer` y destructores `Drop` activos en estricto orden LIFO."
      },
      {
        question: "¿Qué hace `val = opt ?? compute_default()` cuando `opt` es `Some(10)`?",
        options: [
          "Evalúa `compute_default()` de forma ansiosa y descarta el resultado",
          "Devuelve `10` sin llegar a evaluar `compute_default()` (cortocircuito perezoso)",
          "Devuelve `Some(10)`",
          "Falla al compilar porque `??` solo funciona sobre `Result`"
        ],
        answerIndex: 1,
        explanation:
          "A diferencia de `.unwrap_or(fallback)` que evalúa su argumento de forma ansiosa, `??` y `??=` son perezosos y nunca evalúan el lado derecho cuando el izquierdo es `Some`."
      },
      {
        question: "¿Qué dos métodos exige el trait `Error` de `std.prelude`?",
        options: [
          "`def to_s -> String` y `def backtrace -> String`",
          "`def message -> StrView` y `def code -> Int64`",
          "`def cause -> Error?` y `def fatal? -> Bool`",
          "`def panic! -> Unit` y `def retry? -> Bool`"
        ],
        answerIndex: 1,
        explanation:
          "Todos los tipos de `std.error` (`IoError`, `ParseError`, `NetError`, `CryptoError`, `TlsError`, `DbError`) implementan `Error` mediante `message -> StrView` y `code -> Int64`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2.4: STRINGS A FONDO: `String` (COW+SSO), `StrView` Y UNICODE
  // ===========================================================================
  {
    slug: "strings-and-views",
    part: "bloque-2",
    number: "2.4",
    title: "Strings a Fondo: `String` (COW+SSO), `StrView` y Unicode",
    shortTitle: "Strings y Vistas",
    level: "Intermedio",
    readMinutes: 16,
    cardSummary:
      "Arquitectura de 2 strings (String + StrView, y ffi.CStr en la frontera C), internos de 24B con 4 estados COW+SSO, raw strings, interpolación y Unicode.",
    summary:
      "Por qué Demantoid solo necesita dos tipos de texto centrales (`String` y `StrView`), cómo la representación de 24 bytes y 4 estados de `String` ofrece SSO inline de 23B, clones ARC COW en O(1) y terminación `\\0` gratuita sin `StringBuf`, y cómo `extend StrView` unifica las APIs de texto y Unicode.",
    badges: ["String (24B)", "COW + SSO", "StrView", "Unicode", "ffi.CStr"],
    sections: [
      {
        id: "two-string-architecture",
        title: "Por qué Exactamente 2 Tipos de String (Más `ffi.CStr` Solo en la Frontera C)",
        blocks: [
          {
            type: "concept",
            why: "Muchos lenguajes de sistemas fragmentan el texto en 5 o más tipos (`String`, `&str`, `Cow<'a, str>`, `StringBuilder`/`StringBuf`, `CString`, `CStr`), obligando a conversiones y ceremonia constantes.",
            when: "Cada vez que almacenes texto en un `struct`, construyas cadenas en bucles, pases texto a funciones o cruces hacia FFI de C.",
            how: "Usa **`String`** para todo texto propietario (incluida la mutación in-place bajo `mut`), **`StrView`** para parámetros de solo lectura y slices, y **`ffi.CStr`** estrictamente al invocar funciones C en `extern_spec`."
          },
          {
            type: "p",
            text: "Siguiendo el principio MVS de Demantoid — *la mutabilidad pertenece a `mut` en tipos de valor propietarios, no a tipos `*Buf` separados* — **no existe `StringBuf`** ni **`Cow<'a, str>`**. Un único `String` propietario cubre literales, cadenas cortas inline, buffers en heap, asignaciones en regiones, clones O(1) y terminación `\\0` para C de forma transparente."
          },
          {
            type: "table",
            caption: "Arquitectura de 2 strings de Demantoid + tipo de frontera C FFI",
            headers: ["Tipo", "Tamaño (64b / 32b)", "Propiedad y almacenamiento", "Rol principal"],
            rows: [
              ["**`String`**", "24 B / 12 B", "Propietario (RAII, almacenable en `struct`/`Array`/`Map`), mutable bajo `mut`.", "Texto propietario, campos de struct, construcción de cadenas (`<<`, `push!`), `.clone` O(1)."],
              ["**`StrView`**", "16 B / 8 B", "Vista `Copy` de 2ª clase `(ptr, len)` — solo stack/parámetros/`view struct`.", "Parámetros de solo lectura, slices zero-copy (`s[a...b]`), texto en `no_alloc`."],
              ["**`ffi.CStr`**", "8 B / 4 B", "`const char *` `Copy` terminado en `\\0` (`std.os.ffi`).", "Solo frontera C FFI — obtenido en O(1) mediante `owned_str.as_cstr`."]
            ]
          }
        ]
      },
      {
        id: "string-cow-sso-internals",
        title: "Por Dentro de `String`: Layout de 24 Bytes en 4 Estados, SSO, ARC COW y `mut`",
        blocks: [
          {
            type: "p",
            text: "Cada `String` ocupa 24 bytes en 64 bits (12 bytes en 32 bits) cuyos bits superiores codifican **4 representaciones en runtime** — y **las 4 garantizan un byte `\\0` final**, haciendo que `String.as_cstr` sea O(1) sin ninguna asignación:"
          },
          {
            type: "table",
            caption: "Los 4 estados internos de `String` (`crates/demantoid-rt`)",
            headers: ["Estado / Tag", "Dónde viven los bytes", "Costo de asignación y clon", "Mutación bajo `mut`"],
            rows: [
              ["**1. SSO Inline** (`<= 23 B` en 64b, `<= 11 B` en 32b)", "Directamente dentro del propio struct de 24B (¡sin puntero!).", "**0 asignaciones en heap**; copia bit a bit en `.clone`.", "Muta in-place en el stack; promueve a Heap solo si supera 23B."],
              ["**2. Estático (`.rodata`)**", "Segmento de datos de solo lectura del binario compilado.", "**0 asignaciones en heap**; copia O(1) de `(ptr, len)`.", "Se desacopla a un buffer Heap único en la primera mutación (COW)."],
              ["**3. Heap ARC (COW)**", "Buffer en heap con cabecera `DmHeapStrHeader` de 16B (`rc`, `cap`).", "`.clone` O(1) mediante `rc += 1` atómico.", "Si `rc == 1` (Acquire), muta/redimensiona **in-place**; si `rc > 1`, se desacopla a una copia única (COW)."],
              ["**4. Arena de Región**", "Asignado por bump dentro de `region do |arena|` ([Cap. 3.3](#guide/regions-and-pools)).", "Asignación bump O(1); liberado en bloque al salir de la región.", "Se desacopla a Heap si se muta fuera de la arena; nunca lee una cabecera de heap."]
            ]
          },
          {
            type: "h3",
            text: "Mutar `String` bajo `mut` (Sin Tipo Builder Separado)"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Constructores:** `String.new` (SSO inline vacío, 0 allocs) y `String.with_capacity(n)` (buffer heap único preasignado cuando conoces el tamaño final).",
              "**Anexado:** `s << \"trozo\"` (encadenable: `s << a << b`), `s.push!(\"trozo\")`, `s.push_str!(view)`, `s.push_byte!(0x0A_u8)`, `s.push_char!('λ')`.",
              "**Capacidad y recorte:** `s.reserve!(extra)`, `s.clear!` (conserva la capacidad para reutilizarla en bucles) y `s.truncate!(nuevo_byte_len)`.",
              "**Compartición (`b = a` vs `b = a.clone`):** para `String`, tanto `b = a` como `b = a.clone` ejecutan la misma copia O(1) (bit a bit en SSO/Static o incremento atómico `rc += 1` en Heap); `.clone` se usa de forma explícita al extraer una copia propietaria desde parámetros prestados o contenedores, y mutar cualquiera de las copias desacopla por COW solo si sigue compartida."
            ]
          },
          {
            type: "callout",
            kind: "info",
            title: "Interpolaciones cortas sin heap",
            text: "Como todo `String` de hasta **23 bytes** vive inline en SSO, interpolaciones cortas como `\"id=#{id}\"` o `\"#{host}:#{port}\"` (si miden `<= 23B`) nunca invocan `malloc` ni `free`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Traza de desacoplamiento COW en `String` (`rc == 1` in-place vs `rc > 1` detach)",
            code: "a = String.with_capacity(64)\na << \"demantoid-runtime-buffer-header\"   # Heap, rc == 1 -> muta in-place\nb = a.clone                               # O(1) rc += 1 atómico -> ahora rc == 2 (compartido)\nb << \"-v2\"                                # Ve rc > 1 -> desacopla b a buffer único (rc == 1); a intacto\nb << \"-rc1\"                               # Ahora b tiene rc == 1 -> muta in-place otra vez (0 copias)"
          },
          {
            type: "callout",
            kind: "tip",
            title: "`String` (COW O(1)) frente a `Array[T]` (copia profunda O(N) salvo `take`)",
            text: "`String.clone` es **O(1)** (copia bit a bit en SSO/Static, `rc += 1` atómico en Heap con Copy-on-Write al mutar). En cambio, `Array[T]` es estrictamente de propiedad única: `arr.clone` realiza una **copia profunda O(N)** de sus elementos. Para transferir la propiedad de un `Array[T]` grande sin copiar, pásalo explícitamente con `take arr` (ver [Cap. 3.1](#guide/mvs-ownership-raii))."
          }
        ]
      },
      {
        id: "strview-coercion-and-literals",
        title: "`StrView`, Coerción Automática, Raw Strings e Interpolación",
        blocks: [
          {
            type: "p",
            text: "Declara los parámetros como `StrView` siempre que la función solo necesite leer texto. Tanto los literales (`\"hola\"`) como los `String` propietarios **coercionan automáticamente a `StrView`** en cada llamada con cero copias. Incluso `Map[String, V]` admite **búsqueda heterogénea** con claves `StrView` (`map[view]`, `map.get(view)`, `view in map`) para no asignar un `String` temporal solo para consultar un mapa."
          },
          {
            type: "tabs",
            title: "Literales, slicing, coerción y C FFI",
            tabs: [
              {
                label: "Interpolación y Raw Strings",
                lang: "dm",
                intro: "Las cadenas con comillas dobles soportan interpolación `#{expr}` y escapes (`\\n`, `\\t`, `\\xNN`, `\\#`). Los raw strings (`r\"...\"`, `r#\"...\"#`) desactivan escapes e interpolación.",
                code: "user = \"Ada\"\ncount = 3\nmsg = \"user=#{user}, count=#{count * 2}\"\n\n# Raw strings: ideales para regex, rutas Windows y fragmentos JSON\nregex = r\"\\d{4}-\\d{2}-\\d{2}\"\nquoted = r#\"{\"name\": \"Ada\", \"raw\": \"#{no_interpolado}\"}\"#\nputs \"#{msg} | #{regex} | #{quoted}\""
              },
              {
                label: "Indexación de Bytes y Slicing",
                lang: "dm",
                intro: "`.byte_len` (`.len`/`.size`) devuelve `Int64`; `s[i]` devuelve `UInt8`; el slicing estilo Ruby `s[a...b]` (exclusivo) o `s[a..b]` (inclusivo) corta **bytes** en un `StrView` zero-copy. Cortar fuera de rango aborta en runtime y cortar a mitad de un carácter UTF-8 multibyte (como `\"café 🚀\"[0...4]`) parte la secuencia: usa `std.text.unicode` (`char_indices`, `graphemes`, `truncate`) para mantener fronteras UTF-8 válidas.",
                code: "line: StrView = \"GET /health HTTP/1.1\"\nmethod: StrView = line[0...3]           # \"GET\" (0 copias)\nfirst_byte: UInt8 = line[0]             # 71_u8 ('G')\npos: Int64? = line.find(\"/health\")      # Some(4)\nputs \"#{method} first=#{first_byte} pos=#{pos ?? -1}\""
              },
              {
                label: "C FFI (`ffi.CStr`)",
                lang: "dm",
                intro: "Solo `String` propietario ofrece `.as_cstr -> ffi.CStr` (O(1), `\\0` garantizado). Guarda siempre `owned = label.to_string` en una variable local antes de llamar `.as_cstr` — hacerlo sobre un temporal liberaría el buffer al instante dejando un puntero colgante — y recuerda que las funciones C se detienen en el primer byte `\\0`.",
                code: "import std.os.ffi\n\ndef pass_to_c(label: StrView)\n  owned = label.to_string    # garantiza '\\0' final\n  c_ptr: ffi.CStr = owned.as_cstr\n  # pasa `c_ptr` dentro de `trusted(reason: \"...\") do ... end`\nend"
              }
            ]
          }
        ]
      },
      {
        id: "extend-strview-and-unicode",
        title: "Despacho Unificado `extend StrView` y UTF-8 / Unicode",
        blocks: [
          {
            type: "p",
            text: "Las cadenas de Demantoid son UTF-8 válido. Como los métodos definidos mediante `extend StrView` (los 29 helpers de `std.text.string` y los 8 métodos Unicode de `std.text.unicode`) **se despachan automáticamente también sobre `String` propietarios**, escribes una sola extensión en `StrView` y todos los invocadores (`String` y `StrView`) la reciben automáticamente."
          },
          {
            type: "p",
            text: "Distingue siempre **bytes, escalares y grafemas**: `.byte_len` mide bytes en O(1), `unicode.char_count` / `char_indices` / `take_chars` / `truncate` opera sobre escalares UTF-8 (`Char`) respetando límites multibyte, y `.graphemes` de `std.text.unicode` divide caracteres percibidos por el usuario (UAX #29, incluyendo tildes combinadas y emojis compuestos). Además, nunca conserves un `StrView` prestado a través de una mutación (`<<`, `clear!`, `truncate!`) que pueda realojar o sobrescribir su `String` propietario: termina de leer la vista (o promuévela con `.to_string`) antes de mutar."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "strings_in_depth.dm — SSO, COW, autocoerción, `extend StrView` y Unicode",
            code: "module StringsInDepth\nimport std.text.string\nimport std.text.unicode\n\ndef greet_len(view: StrView) -> Int64\n  # Los métodos `extend StrView` de `std.text.string` funcionan en `StrView`...\n  view.trim.byte_len\nend\n\ndef main -> Int64\n  # 1. String SSO inline (<= 23 bytes, cero asignación en heap)\n  mut s = String.new\n  s << \"  Hello, \" << \"Demantoid!\"\n\n  # 2. Autocoerción `String -> StrView` y autodespacho de `extend StrView` en `String`\n  trimmed = s.trim\n  n = greet_len(s)\n\n  # 3. Clon ARC O(1) + mutación copy-on-write bajo `mut`\n  mut copy = s.clone\n  copy.push_str!(\" v0.2\")\n\n  # 4. Raw strings e inspección de escalares/grafemas Unicode\n  pattern = r#\"^user=\"\\w+\"$\"#\n  emoji = \"café 🚀\"\n  puts \"trimmed='#{trimmed}' len=#{n} copy='#{copy.trim}'\"\n  puts \"raw=#{pattern} bytes=#{emoji.byte_len} chars=#{unicode.char_count(emoji)}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "warning",
            title: "Frontera `no_alloc` para strings",
            text: "En un módulo `no_alloc` ([Cap. 3.4](#guide/no-alloc-and-dme)), `StrView` y `Bytes` siguen 100% disponibles, mientras que los constructores, mutadores (`<<`, `push!`), `.clone`, concatenación e interpolación de `String` son rechazados estáticamente por `dm check`. Consulta las APIs completas en [Cap. 6.1](#guide/std-collections-and-text) y [Cap. 3.2](#guide/second-class-views)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuántos bytes ocupa un `String` propietario en arquitecturas de 64 bits y cuál es su capacidad máxima SSO inline?",
        options: [
          "16 bytes en total, 15 bytes SSO inline",
          "24 bytes en total, 23 bytes SSO inline (cero asignación en heap + `\\0` gratuito)",
          "32 bytes en total, 31 bytes SSO inline",
          "8 bytes (siempre un puntero al heap)"
        ],
        answerIndex: 1,
        explanation:
          "En 64 bits `String` ocupa 24 bytes con 4 estados etiquetados, almacenando hasta 23 bytes inline en el stack (12B / 11B en 32 bits) con un `\\0` final garantizado."
      },
      {
        question: "¿Por qué `StrView` NO tiene método `.as_cstr`, mientras que `String` sí lo tiene?",
        options: [
          "Porque `StrView` usa UTF-16",
          "Porque un `StrView` puede ser un sub-slice de un buffer mayor sin byte `\\0` final, mientras que todo `String` garantiza el `\\0`",
          "Porque `StrView` no puede pasarse a funciones",
          "Porque `ffi.CStr` solo existe en Windows"
        ],
        answerIndex: 1,
        explanation:
          "Un slice zero-copy como `s[0...3]` apunta al interior de un buffer sin terminador NUL. Escribir `view.to_string.as_cstr` hace explícita la creación del buffer terminado en NUL."
      },
      {
        question: "¿Qué ocurre al hacer `copy = s.clone` sobre un `String` de 100 bytes en heap y luego mutar `copy.push_str!(\"!\")`?",
        options: [
          "`s.clone` copia inmediatamente los 100 bytes y `push_str!` los vuelve a copiar",
          "`s.clone` incrementa el contador ARC atómico en O(1); `push_str!` detecta `rc > 1` y desacopla `copy` a su propio buffer heap único (COW), dejando `s` intacto",
          "`push_str!` muta también a `s`",
          "Falla al compilar porque `String` es inmutable"
        ],
        answerIndex: 1,
        explanation:
          "El `String` en heap usa ARC Copy-on-Write: `.clone` es O(1), los buffers únicos (`rc == 1`) mutan in-place y los compartidos (`rc > 1`) se desacoplan antes de mutar."
      },
      {
        question: "¿Por qué puedes invocar `s.trim` (definido mediante `extend StrView` en `std.text.string`) directamente sobre un `String` propietario?",
        options: [
          "Porque `std.text.string` duplica los 29 métodos para `String`",
          "Porque el compilador despacha automáticamente los métodos `extend StrView` sobre receptores `String` mediante coerción zero-copy",
          "Porque `String` hereda de `StrView`",
          "Porque `trim` es una macro"
        ],
        answerIndex: 1,
        explanation:
          "Cualquier método añadido con `extend StrView` puede invocarse automáticamente tanto en `StrView` como en `String` sin duplicar código ni asignar memoria."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2.5: GENÉRICOS, TRAITS, COMPOSICIÓN (`via`/`delegate`) Y `extend`
  // ===========================================================================
  {
    slug: "generics-traits-extend",
    part: "bloque-2",
    number: "2.5",
    title: "Genéricos, Traits, Composición (`via`/`delegate`) y `extend`",
    shortTitle: "Genéricos, Traits y extend",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Genéricos monomorfizados y const, traits del prelude, despacho estático vs `any Trait`, composición `via`/`delegate`, `extend` léxico y `Enumerable[T]`.",
    summary:
      "Abstracción de costo cero en Demantoid: genéricos de tipo y `const` monomorfizados, traits centrales del prelude y despacho de operadores, polimorfismo estático frente a `any Trait`, composición en una línea (`via @field`, `via variants`, `delegate`), unidades léxicas con `extend` y `Enumerable[T]` con `yield` inline.",
    badges: ["Genéricos", "const N", "Traits", "via / delegate", "extend"],
    sections: [
      {
        id: "monomorphized-and-const-generics",
        title: "Genéricos Monomorfizados y Genéricos `const`",
        blocks: [
          {
            type: "concept",
            why: "Los genéricos con borrado de tipos (como en Java) encajan primitivos en el heap y pagan indirección en cada acceso; por otro lado, los buffers embebidos de capacidad fija necesitan tamaños en tiempo de compilación dentro del propio tipo.",
            when: "Al diseñar contenedores reutilizables, algoritmos, kernels matemáticos o buffers de tamaño fijo en `no_alloc`.",
            how: "Parametriza `struct`, `enum`, `trait`, `impl` y `def` con `[T: Bound1 + Bound2]` y `[const N: Size]`. El compilador monomorfiza cada instanciación concreta a código máquina especializado."
          },
          {
            type: "p",
            text: "Los parámetros genéricos usan corchetes `[T]` con cotas de trait opcionales (`[K: Hashable + Equatable]`); pasar un tipo que no satisfaga todas las cotas requeridas es rechazado en compilación por `dm check`. Los **genéricos `const`** (`[const N: Size]`) propagan enteros de compilación directamente al layout de `FixedArray[T, N]` — clave para ring buffers, bloques criptográficos y código `no_alloc`."
          },
          {
            type: "code",
            lang: "dm",
            title: "Genéricos de tipo acotados y genéricos `const`",
            code: "struct Pair[A, B]\n  first: A\n  second: B\nend\n\n# Función genérica acotada: monomorfizada por cada tipo concreto `K`\ndef contains_key?[K: Hashable + Equatable, V](m: Map[K, V], key: K) -> Bool\n  m.contains?(key)\nend\n\n# Buffer en stack con genérico `const`: cero heap, capacidad `N` en compilación\nstruct RingBuf[T: Copy, const N: Size]\n  slots: FixedArray[T, N]\n  head: Size\n  len: Size\nend"
          }
        ]
      },
      {
        id: "prelude-traits-and-operators",
        title: "Traits Centrales del Prelude y Despacho de Operadores",
        blocks: [
          {
            type: "p",
            text: "Demantoid incluye un conjunto conciso de traits fundamentales en `std.prelude` (más los intrínsecos `Copy` y `Drop`) que conectan tus structs directamente con los operadores del lenguaje y las colecciones genéricas de `std/`:"
          },
          {
            type: "table",
            caption: "Traits centrales y qué desbloquean en operadores y `std/`",
            headers: ["Trait", "Método(s) requeridos", "Qué desbloquea"],
            rows: [
              ["`Equatable`", "`def equals?(other: Self) -> Bool`", "Operadores `==` y `!=`; igualdad de claves en mapas y conjuntos."],
              ["`Comparable`", "`def compare(other: Self) -> Int64`", "Operadores `<`, `<=`, `>`, `>=`; `algo.sort!`, `binary_search`, `BinaryHeap`."],
              ["`Hashable`", "`def hash64 -> UInt64`", "Claves en `Map[K, V]`, `Set[T]`, `LruCache[K, V]` (junto con `Equatable`)."],
              ["`Printable`", "`def to_s -> String`", "Formato legible e interpolación `\"#{val}\"`."],
              ["`Debug`", "`def inspect -> String`", "Formato estructural de depuración (derivable con `#[derive(Debug)]`)."],
              ["`Default`", "`def default -> Self`", "Valores iniciales neutros `MiTipo.default` en contenedores genéricos."],
              ["`Clone`", "`def clone -> Self`", "Clonado explícito de valores propietarios (`OnceCell[T: Clone]`, `Array.clone`; nota: `Locked[T]` muta in-place sin exigir `Clone`)."],
              ["`Error`", "`def message -> StrView`, `def code -> Int64`", "Interfaz uniforme de errores tipados en `std.error`."],
              ["`Copy` / `Drop`", "Marcador del compilador / `def drop!`", "Valores copiables bit a bit en stack (`Copy`) y limpieza RAII LIFO (`Drop`)."]
            ]
          },
          {
            type: "p",
            text: "Los tipos numéricos o geométricos propios también pueden sobrecargar operadores aritméticos y unarios implementando `add`, `sub`, `mul`, `div`, `neg` (y `+=` se despacha automáticamente a través de `add`) dentro de `impl MiTipo`."
          }
        ]
      },
      {
        id: "static-vs-dynamic-dispatch",
        title: "Despacho Estático por Defecto frente a Despacho Dinámico `any Trait`",
        blocks: [
          {
            type: "p",
            text: "Escribir un trait directamente en un parámetro (`def render(item: Drawable)`) usa **despacho estático por defecto**: cero vtable e inlining completo. Cuando realmente necesitas una colección heterogénea abierta (como plugins UI cargados en runtime), opta explícitamente por **`any Trait`** (`Array[any Drawable]`)."
          },
          {
            type: "compare",
            leftTitle: "Despacho estático y suma cerrada (0 vtable, 0 heap)",
            leftLang: "dm",
            leftCode: "# 1. Polimorfismo estático (monomorfizado, inline)\ndef render_one(item: Drawable, mut canvas: Canvas)\n  item.draw(mut canvas)\nend\n\n# 2. Suma cerrada: 0 heap, despacho por match generado por el compilador\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants",
            rightTitle: "Despacho dinámico abierto explícito (`any Trait`)",
            rightLang: "dm",
            rightCode: "# Colección heterogénea abierta (p. ej. plugins en runtime)\n# Small-Object Optimization (SOO) inline — sin `Box::new`\ndef build_toolbar(take btn: Button, take lbl: Label) -> Array[any Drawable]\n  [take btn, take lbl]\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Límites de `any Trait`: buffer SOO, métodos `-> Self` y sin downcasting",
            text: "En Demantoid, tener un método solo-estático como `def clone_self -> Self` en `Drawable` **no** impide usar `any Drawable` para llamar a `draw`: únicamente ese método `-> Self` se rechaza a través de `any Drawable`. Si un valor supera el buffer inline SOO de `any Trait`, se aloja transparentemente en heap (por eso conviene evitar `any Trait` en `no_alloc`). Tampoco existe downcasting en runtime: cuando necesites distinguir tipos concretos sobre un conjunto cerrado, usa un `enum` ADT con `via variants`."
          }
        ]
      },
      {
        id: "composition-via-delegate",
        title: "Composición sin Boilerplate (`via @field`, `via variants`, `delegate`)",
        blocks: [
          {
            type: "p",
            text: "La queja clásica contra «prefiere composición sobre herencia» es escribir decenas de métodos puente triviales. Demantoid elimina ese boilerplate con tres formas declarativas:"
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`impl Trait for Struct via @field`:** delega toda la implementación de un trait a un campo compuesto en una sola línea, sin ocultamiento silencioso.",
              "**`impl Trait for Enum via variants`:** genera un `match` exhaustivo que reenvía cada método del trait a la implementación propia de cada variante (cero vtable); si falta el trait en alguna variante, `dm check` lo rechaza en compilación.",
              "**`delegate :m1, :m2 to: @field`:** reenvía métodos inherentes seleccionados dentro de un bloque `impl Struct` directamente a un componente interno, permitiendo sobrescribir métodos concretos en el mismo `impl`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Delegación de traits y métodos en una línea (de `examples/03_graph_and_ui_traits.dm`)",
            code: "struct Button\n  label: String\n  audit: AuditInfo\n  logger: Logger\nend\n\n# Reenvía todo el trait `Timestamped` a `@audit`\nimpl Timestamped for Button via @audit\n\n# Reenvía métodos inherentes seleccionados a `@logger`\nimpl Button\n  delegate :info, :warn to: @logger\nend\n\n# Reenvía `Drawable` a cada variante de un enum cerrado\nenum UiElement = Button | Label\nimpl Drawable for UiElement via variants"
          }
        ]
      },
      {
        id: "lexical-extend-and-enumerable",
        title: "Unidades Léxicas con `extend` y `Enumerable[T]` con `yield` Inline",
        blocks: [
          {
            type: "p",
            text: "**`extend Tipo ... end`** trae los DSL expresivos de Ruby (`5.seconds`, `64.kb`, `text.blank?`) a un lenguaje de sistemas compilado **sin monkey-patching global**: las extensiones son 100% estáticas, de costo cero y tienen alcance léxico (`import std.os.time` activa automáticamente los bloques `extend` de ese módulo en el archivo importador; `using LocalMod` activa los bloques `extend` de un módulo anidado en el mismo archivo). Si dos traits o módulos `extend` definen el mismo nombre de método, `dm check` reporta un error de ambigüedad en compilación: desambigua llamando de forma cualificada (`mod.func(x)`) o sobrescribiendo en `impl`."
          },
          {
            type: "p",
            text: "Del mismo modo, implementar **`Enumerable[T]`** con un único método `def each` que llame a **`yield item`** desbloquea automáticamente 19 métodos por defecto al estilo Ruby sin GC ni closures en heap (`map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `count`, `take`, `drop`, `min_by`, `max_by`, etc.). Ten presente que los métodos transformadores de `Enumerable` como `.select` y `.map` materializan un `Array[T]` resultado; cuando necesites **cero arrays intermedios**, encadena los adaptadores perezosos de `Iterator[T]`."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "traits_and_composition.dm — Genéricos `const`, `via`/`delegate`, `extend` propio (primitivo + struct) y `Enumerable[T]`",
            code: "module TraitsAndComposition\nimport std.prelude\nimport std.col.iter\nimport std.os.time\nimport std.core.mem\n\n# 1. Struct genérico con capacidad `const`\nstruct SmallBuf[T: Copy, const N: Size]\n  data: FixedArray[T, N]\n  len: Size\nend\n\n# 2. Trait + composición sin boilerplate (`via @field` y `delegate`)\ntrait Auditable\n  def audit_tag -> StrView\nend\n\nstruct AuditMeta\n  tag: String\n  rev: Int64\nend\n\nimpl Auditable for AuditMeta\n  pub def audit_tag -> StrView = @tag\nend\n\nimpl AuditMeta\n  pub def bump_rev!\n    @rev += 1\n  end\nend\n\nstruct Invoice\n  cents: Int64\n  audit: AuditMeta\nend\n\nimpl Auditable for Invoice via @audit\n\nimpl Invoice\n  delegate :bump_rev! to: @audit\nend\n\n# 3. `extend` léxico: unidades propias en `Int64` Y extensión sobre un `struct` de usuario\nmodule FinanceUnits\n  extend Int64\n    pub def dollars -> Int64 = self * 100\n    pub def bps_of(amount: Int64) -> Int64 = (amount * self) / 10_000\n  end\n\n  extend Invoice\n    pub def summary_line -> String = \"#{self.audit_tag}: $#{self.cents / 100}\"\n  end\nend\n\nusing FinanceUnits\n\n# 4. `Enumerable[T]` con `yield` desbloquea 19 métodos por defecto sin GC\nstruct StepRange\n  start_v: Int64\n  stop_v: Int64\nend\n\nimpl Enumerable[Int64] for StepRange\n  pub def each\n    i = @start_v\n    while i < @stop_v\n      yield i\n      i += 1\n    end\n  end\nend\n\ndef main -> Int64\n  inv = Invoice.new(cents: 25.dollars, audit: AuditMeta.new(tag: \"INV-1\".to_string, rev: 1))\n  inv.bump_rev!\n  fee = 250.bps_of(inv.cents)\n\n  # Unidades léxicas `extend` de `std.os.time` y `std.core.mem`\n  timeout = 5.seconds\n  buf_cap = 64.kb\n\n  # Métodos por defecto de `Enumerable[Int64]` (`select`, `map`, `reduce`)\n  r = StepRange.new(start_v: 1, stop_v: 6)\n  evens_sum = r.select { |x| x % 2 == 0 }.reduce(0) { |acc, x| acc + x }\n\n  puts \"#{inv.summary_line} fee=#{fee}c rev=#{inv.audit.rev} timeout=#{timeout.as_ms}ms cap=#{buf_cap}B sum=#{evens_sum}\"\n  0\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Bloques inline e iteradores perezosos",
            text: "Aprende cómo `yield`, `it` y `&:method` compilan a bucles sin GC en [Cap. 1.4](#guide/blocks-and-lambdas), y explora los adaptadores perezosos de `Iterator[T]` (`TakeIter`, `ZipIter`, `EnumerateIter`) en [Cap. 6.1](#guide/std-collections-and-text)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué diferencia hay entre `def draw_one(w: Drawable)` y `Array[any Drawable]`?",
        options: [
          "Ambos usan vtables asignadas en heap",
          "`w: Drawable` usa despacho estático monomorfizado por defecto (0 vtable); `any Drawable` activa despacho dinámico explícito para colecciones heterogéneas abiertas",
          "`any Drawable` solo es válido en módulos `no_alloc`",
          "`w: Drawable` exige `Box::new` en el punto de llamada"
        ],
        answerIndex: 1,
        explanation:
          "Demantoid aplica despacho estático por defecto en parámetros de trait y reserva `any Trait` para el despacho dinámico abierto explícito con Small-Object Optimization inline."
      },
      {
        question: "¿Qué genera `impl Auditable for Invoice via @audit`?",
        options: [
          "Búsquedas por reflexión en runtime sobre `@audit`",
          "Una implementación estática del trait que reenvía cada método de `Auditable` a `@audit` sin boilerplate",
          "Una relación de subclase donde `Invoice` hereda de `AuditMeta`",
          "Una copia superficial de `@audit` en cada llamada"
        ],
        answerIndex: 1,
        explanation:
          "`via @field` ofrece composición declarativa verificada en compilación sin herencia ni métodos puente escritos a mano."
      },
      {
        question: "¿Por qué `extend Int64` es seguro frente al monkey-patching de Ruby?",
        options: [
          "Porque `extend` se ejecuta en un sandbox en runtime",
          "Porque `extend` es 100% estático y de alcance léxico: solo los módulos que hacen `import` o `using` explícitamente ven esos métodos",
          "Porque `extend` solo funciona sobre structs definidos por el usuario",
          "Porque `extend` no permite métodos con parámetros"
        ],
        answerIndex: 1,
        explanation:
          "El alcance léxico impide la contaminación global y las colisiones silenciosas, compilando a llamadas estáticas directas."
      },
      {
        question: "¿Qué único método debe implementar un tipo para desbloquear los 19 métodos por defecto de `Enumerable[T]`?",
        options: [
          "`def next! -> Option[T]`",
          "`def each` (llamando a `yield item`)",
          "`def to_a -> Array[T]`",
          "`def map -> Enumerable[T]`"
        ],
        answerIndex: 1,
        explanation:
          "Implementar `def each` con `yield` desbloquea `map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `min_by`, `max_by` y más mediante bloques inline sin GC."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 2.6: MÓDULOS, `#[derive]`, `#[cfg]` Y `demantoid.toml`
  // ===========================================================================
  {
    slug: "modules-attributes-projects",
    part: "bloque-2",
    number: "2.6",
    title: "Módulos, `#[derive]`, `#[cfg]` y `demantoid.toml`",
    shortTitle: "Módulos, Atributos y Proyectos",
    level: "Intermedio",
    readMinutes: 14,
    cardSummary:
      "Jerarquía de módulos, visibilidad import/as/using/pub, #[derive(...)] determinista, #[cfg(...)] condicional y manifiestos demantoid.toml.",
    summary:
      "Organización de proyectos reales en Demantoid: espacios de nombres `module` y submódulos anidados, visibilidad `import`/`as`/`using`/`pub`, `#[derive(...)]` determinista en AST (incluyendo reglas `no_alloc`), compilación condicional `#[cfg(...)]` y puertas de verificación en `demantoid.toml`.",
    badges: ["module", "#[derive]", "#[cfg]", "demantoid.toml"],
    sections: [
      {
        id: "modules-imports-visibility",
        title: "`module`, Módulos Anidados, `import`/`as`, `using` y `pub`",
        blocks: [
          {
            type: "concept",
            why: "Los proyectos grandes requieren visibilidad predecible de símbolos y espacios de nombres sin colisiones ni ceremonia pesada de sistemas de build.",
            when: "Siempre que dividas un programa en varios archivos, agrupes helpers internos o expongas una API pública.",
            how: "Declara un `module Nombre` de archivo (y bloques anidados opcionales `module Sub ... end`), mantén lo interno privado por defecto, marca la API pública con `pub` e importa dependencias con `import ruta [as alias]`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Privado por defecto y `pub struct`:** cada `def`, `struct`, `enum`, `trait`, `type` y `const` es privado al módulo salvo que lleve `pub`. Marcar `pub struct` exporta el tipo y sus campos siguen las reglas de visibilidad del módulo mientras los helpers sin `pub` permanecen internos.",
              "**Rutas multi-archivo, colisiones y ciclos:** en proyectos con `src/`, el archivo `src/billing/tax.dm` se importa como `import billing.tax` (cualificado por el segmento final: `tax.calc(...)`). Los imports circulares se rechazan en compilación, y si dos módulos comparten nombre final usa un alias (`import a.cfg as a_cfg`).",
              "**Módulos anidados `module Sub ... end`:** agrupa helpers de plataforma, constantes o submódulos internos en un mismo archivo e invócalos con `Sub.helper(...)`.",
              "**`using ExtModule`:** activa los métodos léxicos `extend` definidos dentro de un módulo de extensión local o importado."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Estructura de módulos, espacios anidados, `import ... as` y `using`",
            code: "module Billing\nimport std.data.json as js\nimport std.os.time\n\nmodule TextHelpers\n  extend StrView\n    pub def blank? -> Bool = self.trim.empty?\n  end\nend\n\nusing TextHelpers\n\n# Constante privada del módulo\nconst DEFAULT_TTL_SECS: Int64 = 30\n\n# API pública\npub def valid_payload?(raw: StrView) -> Bool\n  !raw.blank? && js.valid?(raw)\nend"
          }
        ]
      },
      {
        id: "deterministic-derive",
        title: "Expansión Determinista `#[derive(...)]` en el AST",
        blocks: [
          {
            type: "p",
            text: "Demantoid integra **derivación determinista directamente en el AST** para los traits estructurales y de serialización más usados — sin sobrecarga de macros procedurales en compilación y con semántica 100% predecible por orden de campos:"
          },
          {
            type: "table",
            caption: "Traits soportados por `#[derive(...)]` en Demantoid",
            headers: ["Trait derivado", "Implementación generada", "¿Apto para `no_alloc`?"],
            rows: [
              ["`Equatable`", "`equals?` campo por campo (desbloquea `==` y `!=`).", "**Sí**"],
              ["`Comparable`", "`compare` lexicográfico en orden de declaración (desbloquea `<`, `<=`, `>`, `>=`, `sort!`).", "**Sí**"],
              ["`Hashable`", "Hash determinista de 64 bits combinando todos los campos.", "**Sí**"],
              ["`Default`", "Invoca `.default` en cada campo. En `enum`, exige marcar una variante unitaria con `#[default]`.", "**Sí** (si los campos lo son)"],
              ["`Clone`", "Invoca `.clone` en campos propietarios y copia campos `Copy`.", "**Sí** (para campos `Copy`)"],
              ["`Debug`", "Genera `def inspect -> String` (`Tipo(campo: val, ...)`).", "**No** (asigna `String`)"],
              ["`Serialize`", "Genera `to_value(mut arena: ValueArena) -> Int64` y `to_json -> String` sobre `std.data.value` y `std.data.json`.", "**No** (asigna `String`/`ValueArena`)"],
              ["`Deserialize`", "Genera `from_value(arena: ValueArena, id: Int64) -> Result[Self, String]` y `from_json(raw: StrView) -> Result[Self, String]`.", "**No** (asigna `ValueArena`)"]
            ]
          },
          {
            type: "callout",
            kind: "warning",
            title: "Casos borde de `#[derive(...)]` y `#[alias(...)]`",
            text: "`#[derive(...)]` falla en compilación si algún campo no implementa el trait derivado. Evita `#[derive(Default)]` en structs cuyos valores cero violen un `invariant`, y recuerda que en enums exige marcar una variante unitaria con `#[default]`. En `no_alloc`, `#[derive(Debug)]` está prohibido (asigna `String`), mientras que `Equatable`/`Comparable`/`Hashable`/`Default`/`Clone` son 100% seguros. Al deserializar, `from_json` devuelve `Err(...)` de forma segura ante JSON malformado o campos obligatorios ausentes. En el ejemplo inferior, `#[alias(\"greet_user\")]` registra sinónimos en compilación de costo cero para funciones o métodos."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "serde_and_alias.dm — Roundtrip JSON con `#[derive(Serialize, Deserialize)]` y `#[alias(...)]`",
            code: "module SerdeAndAlias\nimport std.data.value\nimport std.data.json\n\n#[derive(Serialize, Deserialize)]\npub struct UserRecord\n  name: String\n  age: Int64\n  active: Bool\nend\n\n# Alias estilo Ruby para funciones y métodos con `#[alias(\"nombre1\", \"nombre2\")]`\n#[alias(\"greet_user\")]\ndef format_greeting(name: StrView) -> String\n  \"hello, #{name}\"\nend\n\nimpl UserRecord\n  #[alias(\"summary\", \"to_s\")]\n  pub def describe -> String\n    \"#{@name} (age=#{@age}, active=#{@active})\"\n  end\nend\n\ndef main -> Int64\n  u = UserRecord.new(name: \"Ada\".to_string, age: 36, active: true)\n  raw_json = u.to_json\n  restored = UserRecord.from_json(raw_json.as_str) or return 1\n  puts \"#{greet_user(restored.name)} | #{restored.summary} | json=#{raw_json}\"\n  0\nend"
          }
        ]
      },
      {
        id: "conditional-compilation-cfg",
        title: "Compilación Condicional con `#[cfg(...)]`",
        blocks: [
          {
            type: "p",
            text: "`#[cfg(...)]` descarta el código no coincidente **después del parseo sintáctico y antes del type checker y codegen**: las ramas inactivas siguen validando su sintaxis, pero solo se verifican en tipos al compilar para ese target (`dm check --target ...`), de modo que syscalls de plataforma, helpers de test o benchmarks nunca contaminan otros objetivos. Si ninguna rama `#[cfg]` coincide con el target activo, invocar el símbolo ausente falla limpiamente en `dm check`. Puedes aplicar `#[cfg(...)]` a **ítems de nivel superior, ítems de módulos anidados, campos de struct, variantes de enum, ramas de `match` y sentencias**."
          },
          {
            type: "table",
            caption: "Predicados y combinadores soportados en `#[cfg(...)]`",
            headers: ["Categoría", "Predicados / Sintaxis", "Notas"],
            rows: [
              ["**Sistema operativo**", "`os = \"linux\"`, `target_os = \"macos\"`, `linux`, `macos`, `windows`, `wasm`, `unix`", "Banderas abreviadas (`#[cfg(windows)]`) o clave-valor (`#[cfg(target_os = \"linux\")]`)."],
              ["**Arquitectura**", "`arch = \"x86_64\"`, `target_arch = \"aarch64\"` (`arm64`, `x86`, `arm32`, `riscv64`, `wasm32`)", "Coincide con `--target` en compilación cruzada ([Cap. 4.5](#guide/cross-compilation))."],
              ["**Familia de target**", "`family = \"unix\"`, `family = \"windows\"`, `family = \"wasm\"`", "Agrupa familias de SO limpiamente."],
              ["**Modo de build**", "`test` (`dm test` / `dm check --test`), `bench` / `bench = \"nombre\"` (`dm bench`), `no_alloc`", "Aísla código de pruebas, benchmarks y alternativas `no_alloc`."],
              ["**Combinadores booleanos**", "`all(p1, p2)`, `any(p1, p2)`, `not(p)`", "Anidables arbitrariamente: `#[cfg(all(unix, not(macos)))]`."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "config_project.dm — `module` anidado, `#[cfg(...)]` y `#[derive(...)]`",
            code: "module ConfigProject\nimport std.prelude\n\nmodule Platform\n  #[cfg(windows)]\n  pub def path_sep -> StrView = \"\\\\\"\n\n  #[cfg(not(windows))]\n  pub def path_sep -> StrView = \"/\"\nend\n\n#[derive(Equatable, Comparable, Hashable, Debug, Default, Clone)]\npub struct ServiceId\n  region: Int64\n  shard: Int64\nend\n\n#[derive(Equatable, Debug, Default, Clone)]\npub enum LogLevel =\n  #[default]\n  Info |\n  Warn |\n  Error\n\ndef main -> Int64\n  a = ServiceId.new(region: 1, shard: 2)\n  b = ServiceId.default\n  lvl = LogLevel.default\n  puts \"sep=#{Platform.path_sep} eq=#{a == b} lt=#{b < a} dbg=#{a.inspect} lvl=#{lvl.inspect}\"\n  0\nend"
          }
        ]
      },
      {
        id: "project-manifest-toml",
        title: "Manifiesto de Proyecto (`demantoid.toml`) y Política de Verificación",
        blocks: [
          {
            type: "p",
            text: "`demantoid.toml` es **100% opcional**: un archivo `.dm` suelto siempre se ejecuta directamente con `dm run archivo.dm`. En proyectos multi-archivo, `dm init mi_servicio` crea un manifiesto declarativo leído automáticamente por `dm run`, `dm build`, `dm check`, `dm verify` y `dm test` (permitiendo ejecutar `dm run` o `dm test` sin repetir rutas ni flags `-l`):"
          },
          {
            type: "code",
            lang: "toml",
            title: "demantoid.toml",
            code: "[package]\nname = \"ledger_service\"\nversion = \"0.1.0\"\nedition = \"2026\"\nentry = \"src/main.dm\"\n\n[link]\nlibs = [\"sqlite3\"]\ndirs = []\nc_sources = []\n\n[verify]\nverify_gate = true\nspecs_lock = \"specs/specs.lock\"\n\n[dependencies]\n# shared = { path = \"../shared\" }"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Flujo de trabajo de proyecto de extremo a extremo",
            text: "Combina `demantoid.toml` con `dm check`, `dm test`, `dm verify --check-lock specs/specs.lock` y `dm build --verified` para que ni regresiones de tipos ni contratos debilitados lleguen jamás a producción (ver [Cap. 0.2](#guide/install-and-tour) y [Cap. 5.2](#guide/formal-verification-2))."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Cuál es la visibilidad por defecto de un `def`, `struct`, `enum` o `const` en un módulo de Demantoid?",
        options: [
          "Pública en todos los archivos",
          "Privada al módulo; debes prefijarla con `pub` para exponerla a importadores externos",
          "Protegida (visible solo para subclases)",
          "Pública únicamente cuando `#[cfg(test)]` está activo"
        ],
        answerIndex: 1,
        explanation:
          "Todas las declaraciones son privadas al módulo por defecto. El uso explícito de `pub` mantiene las fronteras de cada módulo limpias e intencionales."
      },
      {
        question: "¿Cuál de los siguientes casos produce un error de compilación con `#[derive(...)]`?",
        options: [
          "`#[derive(Equatable, Comparable, Hashable)]` en un módulo `no_alloc`",
          "`#[derive(Default)]` en un `enum` sin etiquetar una variante unitaria con `#[default]`, O `#[derive(Debug)]` dentro de un módulo `no_alloc`",
          "`#[derive(Clone)]` en un `struct` con un campo `String`",
          "`#[derive(Debug)]` en un `struct` normal con heap"
        ],
        answerIndex: 1,
        explanation:
          "`#[derive(Default)]` en enums requiere una variante `#[default]` explícita para que el compilador nunca adivine, y `#[derive(Debug)]` asigna un `String` por lo que está prohibido en `no_alloc`."
      },
      {
        question: "¿Qué predicado `#[cfg(...)]` coincide con Linux y macOS, pero excluye Windows?",
        options: [
          "`#[cfg(all(unix, not(windows)))]` o `#[cfg(not(windows))]`",
          "`#[cfg(os == \"posix\")]`",
          "`#[cfg(windows == false)]`",
          "`#[cfg(unless(windows))]`"
        ],
        answerIndex: 0,
        explanation:
          "`#[cfg(...)]` en Demantoid soporta `unix`, `windows`, `linux`, `macos`, `wasm`, predicados clave-valor (`os = \"...\"`, `arch = \"...\"`, `family = \"...\"`) y combinadores `all(...)`, `any(...)` y `not(...)`."
      }
    ]
  }
];
