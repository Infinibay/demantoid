// Documentación Interactiva de Demantoid — Bloque 7 (Testing, Tooling y Cookbook)
// Capítulos 7.1, 7.2, 7.3
// Cargado automáticamente antes de `data/es/guide.js` vía <script src="data/es/block7.js"></script>

window.DEMANTOID_BLOCK7_ES = [
  // ===========================================================================
  // CAPÍTULO 7.1: TESTING EN PRODUCCIÓN — RSPEC BDD, FACTORIES TIPADAS Y MOCKS DE COSTO CERO
  // ===========================================================================
  {
    slug: "testing-bdd-factories-mocks",
    part: "bloque-7",
    number: "7.1",
    title: "Testing en Producción: RSpec BDD, Factories Tipadas y Mocks de Costo Cero",
    shortTitle: "BDD, Factories y Mocks",
    level: "Intermedio",
    readMinutes: 16,
    cardSummary:
      "Envía suites de producción con descubrimiento nativo `dm test`, BDD estilo RSpec (`describe`/`context`/`it`/`expect`), factories tipadas y mocks/spies/dobles de traits de costo cero.",
    summary:
      "Arquitectura completa de testing en Demantoid: descubrimiento automático de `dm test` (`*_test.dm`, `*_spec.dm`, `--filter`, `#[cfg(test)]`), aserciones clásicas de `std.test`, DSL BDD estilo RSpec con matchers fluidos `expect(val)` y `Matcher[T]` personalizado, constructores tipados `factory T` con secuencias/traits/transients y mocks, stubs, spies y dobles de traits en tiempo de compilación basados en `examples/07_rspec_factories_and_mocks_spec.dm`.",
    badges: ["dm test", "RSpec BDD", "Factories", "Mocks Costo Cero"],
    sections: [
      {
        id: "dm-test-and-assertions",
        title: "Descubrimiento Nativo con `dm test` y Aserciones Clásicas de `std.test`",
        blocks: [
          {
            type: "concept",
            why: "Los runners de tests externos se desincronizan de los diagnósticos del compilador, filtran andamiaje de pruebas en binarios de release y ralentizan el ciclo editar-compilar-probar.",
            when: "Usa `dm test` para toda suite unitaria, de integración o spec (`*_test.dm` y `*_spec.dm`), y recurre a las aserciones clásicas de `std.test` para pruebas de regresión ligeras y rápidas.",
            how: "`dm test` descubre recursivamente `*_test.dm` y `*_spec.dm`, activa `#[cfg(test)]`, compila nativamente vía LLVM 23 (`-O1` por defecto) y elimina todo código `#[cfg(test)]` de los binarios de producción."
          },
          {
            type: "p",
            text: "`dm test` recorre `tests/` (o cualquier directorio/archivo pasado por CLI, o el manifiesto opcional `demantoid.toml`), ignorando automáticamente `target/`, `.git` y `node_modules`. Compila y ejecuta cada suite **en paralelo** con LLVM 23 en `-O1` por defecto (caché `.dm-cache/`, `DM_BACKTRACE=1` activo por defecto para stack traces con archivo:línea), soporta `--filter <patrón>`, `--verified`, `--contracts=always|debug|off`, `--ffi-debug` (`DM_ALLOC_DEBUG=1`), `--update-snapshots` (`DM_UPDATE_SNAPSHOTS=1`), `-L`/`-l`/`--c-src` y `test.expect_snapshot!(name, actual)`."
          },
          {
            type: "table",
            caption: "Aserciones clásicas tipadas en `std.test` (`std/test.dm`)",
            headers: ["Helper", "Firma exacta", "Comportamiento ante fallo / Notas"],
            rows: [
              ["`test.eq!`", "`eq![T: Equatable + Printable](actual: T, expected: T)`", "Falla imprimiendo `expected` y `got` si `!actual.equals?(expected)`."],
              ["`test.ne!`", "`ne![T: Equatable + Printable](actual: T, unexpected: T)`", "Falla si `actual.equals?(unexpected)`."],
              ["`test.approx!`", "`approx!(actual: Float64, expected: Float64, eps: Float64)`", "Falla si `|actual - expected| > eps`, `eps < 0` o cualquier operando es `NaN`."],
              ["`test.true!`", "`true!(cond: Bool, label: StrView)`", "Falla mostrando `label` si `!cond`."],
              ["`test.false!`", "`false!(cond: Bool, label: StrView)`", "Falla mostrando `label` si `cond`."],
              ["`test.ok!`", "`ok![T, E: Printable](res: Result[T, E]) -> T`", "Devuelve `v` si es `Ok(v)` o falla imprimiendo `Err(e.to_s)`."],
              ["`test.err!`", "`err![T, E](res: Result[T, E]) -> E`", "Devuelve `e` si es `Err(e)` o falla si recibe `Ok`."],
              ["`test.some!`", "`some![T](opt: Option[T]) -> T`", "Devuelve `v` si es `Some(v)` o falla con `None`."],
              ["`test.none!`", "`none![T](opt: Option[T])`", "Verifica `opt.none?` y falla si recibe `Some(...)`."],
              ["`test.expect_snapshot!`", "`expect_snapshot!(name: StrView, actual: StrView)`", "Compara contra `__snapshots__/<name>.snap` y actualiza con `--update-snapshots` (`DM_UPDATE_SNAPSHOTS=1`)."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Test unitario ligero con aserciones clásicas de `std.test` (`tests/math_suite_test.dm`)",
            code: "module MathSuiteTest\n\nimport std.test\nimport std.math\n\ndef parse_port(raw: StrView) -> Result[Int64, String]\n  if raw == \"8080\"\n    Ok(8080)\n  else\n    Err(\"unsupported port: #{raw}\")\n  end\nend\n\ndef main\n  test.eq!(math.gcd(48, 18), 6)\n  test.ne!(math.clamp_i64(150, 0, 100), 150)\n  test.approx!(math.sqrt(2.0), 1.41421356, 1.0e-6)\n  test.true!(math.is_prime?(97), \"97 must be prime\")\n  test.false!(math.is_prime?(98), \"98 is composite\")\n\n  port = test.ok!(parse_port(\"8080\"))\n  test.eq!(port, 8080)\n  err_msg = test.err!(parse_port(\"9999\"))\n  test.true!(err_msg.contains?(\"9999\"), \"error includes bad port\")\n\n  val = test.some!(Some(42))\n  test.eq!(val, 42)\n  test.none!(None)\n\n  # Pruebas de snapshot (crea/actualiza __snapshots__/port_report.snap con --update-snapshots)\n  test.expect_snapshot!(\"port_report\", \"port=#{port} status=ok\")\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Ejecutar, filtrar y verificar tipos en suites de pruebas",
            code: "# Descubrir y ejecutar en paralelo todos los *_test.dm y *_spec.dm en tests/\ndm test tests/\n\n# Ejecutar con trampas DME FFI (`DM_ALLOC_DEBUG=1`) o actualizar snapshots\ndm test tests/ --ffi-debug\ndm test tests/ --update-snapshots\n\n# Filtrar ejemplos, activar verificación o validar código #[cfg(test)] sin enlazar\ndm test examples/07_rspec_factories_and_mocks_spec.dm --filter \"Factories\"\ndm check --test src/billing.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "Primera ejecución de `expect_snapshot!` y bloques `describe` junto a código fuente",
            text: "**Snapshots en local y en CI:** `test.expect_snapshot!(name, actual)` compara contra `__snapshots__/<name>.snap` (en la primera ejecución crea la línea base si el archivo aún no existe; una vez confirmado en git, cualquier divergencia falla el test en CI a menos que pases explícitamente `dm test --update-snapshots` o `DM_UPDATE_SNAPSHOTS=1`). **Tests junto al código de producción:** los bloques `#[cfg(test)] describe ... end` pueden vivir tanto en archivos dedicados `*_spec.dm` / `*_test.dm` como directamente dentro de módulos `src/*.dm` normales, ya que `dm build` los elimina por completo del binario de release."
          }
        ]
      },
      {
        id: "rspec-bdd-and-matchers",
        title: "DSL BDD Estilo RSpec, `expect(...)` Fluido y `Matcher[T]` Personalizado",
        blocks: [
          {
            type: "concept",
            why: "Los scripts planos de aserciones abortan en el primer fallo, ocultan la estructura del dominio y se saltan hooks de limpieza cuando una aserción falla.",
            when: "Usa el DSL BDD ambiental estilo RSpec (`describe`, `context`, `it`, `expect`) para specs de comportamiento, hooks de ciclo de vida y reportes legibles.",
            how: "Cada bloque `it` registra fallos suaves de expectativas, ejecuta `before_each`/`after_each` en orden padre→hijo / hijo→padre y cierra automáticamente el scope de mocks antes de pasar al siguiente ejemplo."
          },
          {
            type: "p",
            text: "Demantoid incluye un DSL BDD estilo RSpec de primera clase directamente en `std.test` y en el lowering `#[cfg(test)]` del compilador. Organiza tus suites con grupos anidados `describe` y `context`, marca specs pendientes con `xit` o `pending` y adjunta hooks deterministas con `before_all`, `after_all`, `before_each` y `after_each`."
          },
          {
            type: "table",
            caption: "Matchers fluidos `expect(val)` en `std.test`",
            headers: ["Categoría", "Matchers", "Comportamiento"],
            rows: [
              ["**Igualdad y Orden**", "`to_eq`, `not_to_eq`, `to_be_gt`, `to_be_ge`, `to_be_lt`, `to_be_le`, `to_be_between(lo, hi)`", "Aserciones encadenables para valores `Equatable`/`Comparable`."],
              ["**Booleanos y Flotantes**", "`to_be_true`, `to_be_false`, `to_approx(expected, eps)`, `to_be_nan`, `not_to_be_nan`", "Verificaciones de épsilon seguras frente a `NaN` y aserciones booleanas."],
              ["**Strings y Colecciones**", "`to_contain`, `not_to_contain`, `to_start_with`, `to_end_with`, `to_be_empty`, `not_to_be_empty`, `to_have_len`, `to_include`", "Aserciones expresivas de subcadena, prefijo/sufijo, longitud y pertenencia."],
              ["**ADTs (`Option` / `Result`)**", "`to_be_some`, `to_be_none`, `to_be_some_eq`, `to_be_ok`, `to_be_err`, `to_be_ok_eq`", "Aserciones sin boilerplate sobre `Option[T]` y `Result[T, E]`."],
              ["**Predicados y Extensión**", "`to_satisfy(desc, pred)`, `not_to_satisfy(desc, pred)`, `trait Matcher[T]` + `test.expect_to_match` / `test.expect_not_to_match`", "Predicados en línea `Fn(T) -> Bool` o matchers tipados reutilizables de dominio."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Grupos BDD estilo RSpec, hooks, `expect` fluido y `trait Matcher[T]` personalizado",
            code: "module BillingSpec\n\nimport std.test\n\nstruct MultipleOfMatcher\n  divisor: Int64\nend\n\nimpl Matcher[Int64] for MultipleOfMatcher\n  pub def matches?(actual: Int64) -> Bool = (actual % @divisor) == 0\n  pub def failure_message(actual: Int64) -> String = \"expected #{actual} to be a multiple of #{@divisor}\"\n  pub def negated_failure_message(actual: Int64) -> String = \"expected #{actual} not to be a multiple of #{@divisor}\"\nend\n\ndef be_multiple_of(d: Int64) -> MultipleOfMatcher\n  MultipleOfMatcher.new(divisor: d)\nend\n\n#[cfg(test)]\ndescribe \"Invoice pricing\" do\n  before_all do\n    # Inicialización única de fixtures para este grupo\n  end\n\n  context \"with valid line items\" do\n    it \"evaluates fluent expectations and custom matchers\" do\n      expect(120).to_be_gt(100).to_be_between(100, 150)\n      expect(\"INV-2026-001\").to_contain(\"2026\")\n      expect(Ok(200)).to_be_ok\n      expect(Some(42)).to_be_some\n      expect(42).to_satisfy(\"even and positive\", |x| x > 0 && (x % 2) == 0)\n      test.expect_to_match(120, be_multiple_of(12))\n      test.expect_not_to_match(125, be_multiple_of(12))\n    end\n\n    xit \"handles multi-currency FX rounding\" do\n      expect(1).to_eq(2)\n    end\n\n    pending \"supports VAT reverse-charge rules\"\n  end\nend"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Orden determinista de hooks, fallos suaves vs `assert` y fixtures bajo MVS",
            text: "**Ciclo de vida y fallos en hooks:** `before_each` corre **de afuera hacia adentro** (padre → hijo) y `after_each`/`after_all` **de adentro hacia afuera** (LIFO). Si `before_each` falla, el cuerpo del `it` se omite pero `after_each` sigue ejecutándose para limpiar recursos. **`expect(...)` vs `assert`:** prefiere `expect(...)` dentro de `it` — registra fallos suaves para que `after_each` y los ejemplos siguientes sigan corriendo, mientras que un `assert` duro aborta de inmediato. **Fixtures bajo MVS:** evita globales mutables compartidos; usa funciones helper/factories que devuelvan structs propios nuevos por cada `it`, o reinicia estado propio deterministamente en `before_each`."
          }
        ]
      },
      {
        id: "typed-factories",
        title: "Factories Tipadas (`factory T`, Secuencias, Transients y Traits Componibles)",
        blocks: [
          {
            type: "concept",
            why: "Construir a mano structs anidados en cada test genera boilerplate frágil que rompe decenas de specs cada vez que un struct añade un campo.",
            when: "Define `#[cfg(test)] factory T do ... end` para tus structs de dominio y compón escenarios mediante `trait :nombre`, `transient` y sobreescrituras por nombre.",
            how: "El compilador verifica los tipos de cada campo, secuencia, transient y hook `after_build` contra la definición real de `T` y elimina las factories por completo en builds de producción."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**`sequence(:campo) { |n| ... }` / `{ |n, ctx| ... }`:** contadores monotónicos por campo reiniciables con `Factory.reset_sequences!`.",
              "**`transient do ... end`:** parámetros virtuales en tiempo de construcción (como `domain` o `tag_count`) accesibles vía `ctx` en secuencias y `after_build` sin contaminar el struct.",
              "**`trait :nombre do ... end` componible:** apila varios traits en una sola llamada (`User.factory(:admin, :with_tags, tag_count: 2)`).",
              "**Asociaciones perezosas y herencia:** anida `{ Factory.build(Org) }` o especializa una factory padre con `factory :super_admin, User, parent: User do ... end`.",
              "**Constructores en lote:** `Factory.build(T, ...)`, `T.factory(...)`, `Factory.build_list(T, count, ...)` y `(a, b) = Factory.build_pair(T)`."
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Factories tipadas con secuencias, transients, traits y `parent:` (`examples/07_rspec_factories_and_mocks_spec.dm`)",
            code: "#[cfg(test)]\nfactory Org do\n  sequence(:id) { |n| n * 10 }\n  name \"Demantoid Labs\"\nend\n\n#[cfg(test)]\nfactory User do\n  sequence(:id) { |n| n }\n  sequence(:email) { |n, ctx| \"user#{n}@#{ctx.domain}\" }\n  name   \"  Alice  \"\n  role   Role::Member\n  active true\n  tags   []\n\n  transient do\n    domain \"example.com\"\n    tag_count 0\n  end\n\n  trait :admin do\n    role Role::Admin\n    name \"  Admin  \"\n  end\n\n  trait :with_tags do\n    after_build do |mut u, ctx|\n      i = 0\n      while i < ctx.tag_count\n        u.tags.push!(\"tag-#{i}\")\n        i += 1\n      end\n    end\n  end\n\n  org { Factory.build(Org) }\n  after_build { |mut u| u.normalize! }\nend\n\n#[cfg(test)]\nfactory :super_admin, User, parent: User do\n  role Role::SuperAdmin\n  active true\nend\n\n# Uso dentro de `it`:\n# Factory.reset_sequences!\n# u1 = Factory.build(User)                                          # id=1, email=\"user1@example.com\", name=\"Alice\"\n# u2 = User.factory(:admin, :with_tags, domain: \"demantoid.dev\", tag_count: 2)\n# batch = Factory.build_list(User, 4, :with_tags, tag_count: 3)\n# (p1, p2) = Factory.build_pair(User)"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Persistencia de secuencias y precedencia entre traits",
            text: "Los contadores `sequence(:campo)` persisten de forma monotónica entre specs de la misma ejecución — llama a `Factory.reset_sequences!` dentro de `before_each` siempre que tus pruebas aserten IDs deterministas independientes del orden de ejecución. Al apilar varios traits que modifican el mismo campo (`User.factory(:member, :admin)`), **los traits posteriores sobrescriben a los anteriores**, y las sobreescrituras explícitas por nombre tienen siempre la última palabra."
          }
        ]
      },
      {
        id: "zero-overhead-mocks",
        title: "Mocks, Stubs, Spies y Dobles de Traits Nativos de Costo Cero",
        blocks: [
          {
            type: "concept",
            why: "En la mayoría de los lenguajes de sistemas, mockear obliga a envolver cada dependencia en trait objects en el heap o tablas virtuales, pagando costo en producción solo para poder testear.",
            when: "Usa `allow`, `expect_call`, `expect_no_call`, `spy` y `mock(Trait)` cuando necesites relojes deterministas, inyección de fallos, stubs de FFI o verificación de interacciones.",
            how: "Los hooks de despacho de mocks solo se emiten bajo `#[cfg(test)]`. Los binarios de producción (`dm build` / `dm run`) contienen **0 bytes y 0 ramas** de mocking, e incluso los structs `#[repr(C)]` preservan su tamaño ABI exacto bajo test."
          },
          {
            type: "p",
            text: "El motor nativo de mocking de Demantoid soporta **5 tipos de objetivo**, matchers de argumentos (`any_arg`, `in_range(a..b)`, `matching { |x| ... }`), cardinalidades (`.once`, `.twice`, `.never`, `.at_least(n)`, `.at_most(n)`), orden estricto de llamadas (`.ordered` / `in_order do ... end`) y scopes aislados (`with_mocks do ... end`). Cada bloque `it` limpia automáticamente su scope de mocks al terminar, evitando fugas entre pruebas."
          },
          {
            type: "table",
            caption: "Los 5 objetivos de mock nativos y sus garantías MVS/ABI",
            headers: ["Tipo de objetivo", "Ejemplo de sintaxis", "Garantía clave"],
            rows: [
              ["**1. Función libre / `extern_spec`**", "`allow(libc.abs).with(-13_i32).to_return(777_i32)`", "Los argumentos que no coinciden ejecutan la función real."],
              ["**2. Método estático / `Clock`**", "`allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])`", "Tiempo determinista; repite el último valor al agotarse la secuencia."],
              ["**3. Cualquier instancia (`Type#method`)**", "`spy(AhciController#mmio_write!)` + `expect_call(...).once`", "Los spies ejecutan la implementación real mientras registran y verifican llamadas."],
              ["**4. Instancia concreta (`val.method`)**", "`allow(bus_a.ecam_read).to_return(0x1234_5678_u64)`", "Afecta solo a `bus_a` (no a `bus_b`), sobrevive a `take bus_a` y preserva el layout `#[repr(C)]`."],
              ["**5. Doble de trait en compilación**", "`store = mock(BlockStore) do |m| ... end`", "Sintetiza un struct monomorfizado que implementa `BlockStore` sin boxing en el heap."]
            ]
          },
          {
            type: "code",
            lang: "dm",
            title: "Relojes deterministas, stubs por instancia seguros con MVS, spies, `in_order` y `mock(Trait)` (`examples/07_rspec_factories_and_mocks_spec.dm`)",
            code: "#[cfg(test)]\ndescribe \"Factories & Native Mocks\" do\n  it \"supports MVS-safe instance mocking, Clock sequences, and compile-time trait doubles\" do\n    # 1. Secuencia determinista en el reloj monotónico\n    allow(Clock.monotonic_ns).to_return_sequence([1000, 2000, 5000])\n    expect(Clock.monotonic_ns).to_eq(1000)\n    expect(Clock.monotonic_ns).to_eq(2000)\n    expect(Clock.monotonic_ns).to_eq(5000)\n\n    # 2. Mocking de instancia concreta: stubbea `bus_a` mientras `bus_b` corre código real\n    bus_a = PciBus.new_q35\n    bus_b = PciBus.new_q35\n    allow(bus_a.ecam_read).to_return(0x1234_5678_u64)\n    expect(bus_a.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x1234_5678_u64)\n    expect(bus_b.ecam_read(0xE000_0000_u64, 4_u32)).to_eq(0x29C0_8086_u64)\n\n    # 3. Doble de trait en tiempo de compilación: 0 vtable, 0 costo en producción\n    store = mock(BlockStore) do |m|\n      m.allow(:sector_size).to_return(512_u64)\n      m.expect(:read_sector).with(0_u64).once.and_return(Ok(0xAA55))\n      m.expect(:flush!).never\n    end\n    expect(boot_sector(store)).to_be_ok_eq(0xAA55)\n  end\n\n  it \"verifies spies, argument matchers, and strict call ordering\" do\n    with_mocks do\n      spy(AhciController#mmio_write!)\n      in_order do\n        expect_call(AhciController#mmio_write!).with(0xC002_0004_u64, 4_u32, any_arg).once\n        expect_no_call(dangerous_reset)\n      end\n      mut ahci = AhciController.new(writes: 0)\n      ahci.mmio_write!(0xC002_0004_u64, 4_u32, 0xDEADBEEF_u64)\n      expect(ahci.writes).to_eq(1)\n    end\n  end\nend"
          },
          {
            type: "callout",
            kind: "info",
            title: "Cuándo se verifican las expectativas, métodos no stubbeados y concurrencia",
            text: "**Verificación automática al salir:** las expectativas (`expect_call`, `expect_no_call`, `in_order`) se comprueban al cerrar el bloque `it` o `with_mocks do ... end`; si un método esperado **nunca fue llamado**, se invocó de más o rompió el orden de `in_order`, el spec falla mostrando los conteos esperados frente a los reales. **Métodos sin stub:** invocar un método no configurado sobre un doble `mock(Trait)` falla el test con un diagnóstico claro (en cambio, `allow` sobre funciones o instancias reales deja pasar al código original cuando los argumentos no coinciden). **MVS y concurrencia:** los mocks de instancia sobreviven limpiamente a movimientos `take` y quedan aislados por test; evita compartir estado de mocks sin sincronización entre hilos de `task_scope`."
          },
          {
            type: "callout",
            kind: "verified",
            title: "Verificado en `-O3` y 0 bytes en producción",
            text: "Incluso al ejecutar `dm test -O3`, LLVM nunca elimina el despacho de stubs activos. Mientras tanto, `dm build -O3` compila sin `#[cfg(test)]`, por lo que los binarios de producción pagan literalmente **0 bytes de tamaño en structs y 0 ramas de despacho**."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué patrones de archivo descubre automáticamente `dm test`?",
        options: [
          "Solo `test_*.dm` dentro de `src/`",
          "`*_test.dm` y `*_spec.dm` recursivamente (ignorando `target/`, `.git` y `node_modules`)",
          "Cualquier archivo `.dm` que tenga función `main`",
          "Solo archivos listados manualmente en `demantoid.toml`"
        ],
        answerIndex: 1,
        explanation:
          "`dm test` descubre recursivamente archivos `*_test.dm` y `*_spec.dm`, activa `#[cfg(test)]` y los compila nativamente con LLVM 23 (`-O1` por defecto)."
      },
      {
        question: "¿Cuál es el propósito de un bloque `transient do ... end` dentro de una `factory T`?",
        options: [
          "Asignar el struct en una arena `region` temporal",
          "Declarar parámetros auxiliares en tiempo de construcción accesibles vía `ctx` en secuencias y `after_build` sin añadir campos reales a `T`",
          "Marcar campos excluidos de `#[derive(Equatable)]`",
          "Desactivar la exclusividad MVS dentro de los tests"
        ],
        answerIndex: 1,
        explanation:
          "Los atributos `transient` (como `domain` o `tag_count`) parametrizan secuencias y hooks `after_build` sin existir como campos en el struct `T`."
      },
      {
        question: "¿Qué sobrecarga en tiempo de ejecución añaden los mocks nativos (`allow`, `expect_call`, `spy`, `mock(Trait)`) a los binarios de producción (`dm build -O3`)?",
        options: [
          "Un puntero de vtable por struct",
          "Un mutex global en cada llamada a método",
          "0 bytes y 0 ramas: la instrumentación de mocks solo se emite bajo `#[cfg(test)]`",
          "8 bytes por struct para `__dm_mock_id`"
        ],
        answerIndex: 2,
        explanation:
          "Los hooks de mocking y todo bloque `#[cfg(test)]` se omiten por completo en compilaciones fuera de test, logrando cero costo de memoria y cero ramas en producción."
      },
      {
        question: "¿En qué se diferencia `spy(Type#method)` de `allow(Type#method).to_return(...)`?",
        options: [
          "`spy` solo funciona en funciones C `extern_spec`",
          "`spy` ejecuta la implementación real del método mientras registra llamadas para que `expect_call` verifique argumentos y cardinalidades",
          "`spy` desactiva la limpieza `after_each`",
          "`spy` requiere `#[repr(C)]`"
        ],
        answerIndex: 1,
        explanation:
          "Un spy preserva el comportamiento y efectos reales (como actualizar `ahci.writes`) mientras permite verificar invocaciones con `expect_call(...).with(...).once`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 7.2: FLUJO PROFESIONAL — DM BENCH, DM FMT, DM LSP Y CI/CD
  // ===========================================================================
  {
    slug: "tooling-bench-fmt-lsp",
    part: "bloque-7",
    number: "7.2",
    title: "Flujo Profesional: `dm bench`, `dm fmt`, `dm lsp` y CI/CD",
    shortTitle: "Bench, Fmt, LSP y CI/CD",
    level: "Intermedio",
    readMinutes: 14,
    cardSummary:
      "Mide aceleraciones multi-nivel en LLVM con `dm bench`, impón estilo canónico con `dm fmt`, edita con `dm lsp` sin dependencias y blinda releases con un pipeline CI/CD fail-fast.",
    summary:
      "Guía operativa del toolchain de binario único de Demantoid: benchmarking multi-nivel con `dm bench` (`O0..Ofast`, `--verified`, `#[cfg(bench)]`, `BenchTimer`), formateo canónico consciente del AST con `dm fmt --check`, servidor `dm lsp` UTF-16 sin dependencias + extensión para VS Code / Antigravity y un pipeline CI/CD completo que encadena estilo, tipos, pruebas formales (`specs.lock`), tests, auditoría TCB y compilación `-O3`.",
    badges: ["dm bench", "dm fmt", "dm lsp", "CI/CD"],
    sections: [
      {
        id: "benchmarking-dm-bench",
        title: "Benchmarking Multi-Nivel con `dm bench`, `#[cfg(bench)]` y `BenchTimer`",
        blocks: [
          {
            type: "concept",
            why: "Los scripts de medición improvisados ocultan regresiones del compilador, mezclan código de benchmark en producción y no muestran cuánto acelera `--verified` a LLVM.",
            when: "Usa `BenchTimer` para comprobaciones rápidas de latencia en línea y `dm bench` para comparar niveles de optimización (`O0,O1,O2,O3,Ofast`), `--verified` y `--opt-report` lado a lado.",
            how: "`dm bench` activa `#[cfg(bench)]` (y opcionalmente `#[cfg(bench = \"nombre\")]`), compila cada nivel en paralelo con LLVM 23, promedia `--runs k` ejecuciones y reporta speedup, tamaño del binario y líneas de IR."
          },
          {
            type: "p",
            text: "Etiqueta los helpers compartidos con `#[cfg(bench)]` y cada caso individual con `#[cfg(bench = \"nombre\")]`. Ejecutar `dm bench archivo.dm` corre todos los benchmarks del archivo; pasar `--name sort` (o `--filter sort` / `--bench=sort`) poda los demás del AST antes del type-checker y la generación de código LLVM. En compilaciones normales (`dm build` / `dm run`), cero símbolos de benchmark o llamadas a `BenchTimer` llegan al LLVM IR."
          },
          {
            type: "code",
            lang: "dm",
            doctest: true,
            title: "Aislando benchmarks nombrados con `#[cfg(bench = \"name\")]` y `BenchTimer`",
            code: "module SortBench\n\nimport std.test\n\n#[cfg(bench)]\ndef generate_data(n: Int64) -> Int64 = n * 2\n\n#[cfg(bench = \"sort\")]\ndef bench_sort -> Int64\n  timer = BenchTimer.start(\"sort_10k\", 10_000)\n  acc = 0\n  10_000.times { |i| acc += generate_data(i) }\n  timer.report\n  acc\nend\n\n#[cfg(bench = \"hash\")]\ndef bench_hash -> Int64\n  timer = BenchTimer.start(\"hash_10k\", 10_000)\n  acc = 0\n  10_000.times { |i| acc = acc ^ generate_data(i) }\n  timer.report\n  acc\nend\n\n#[cfg(not(bench))]\ndef prod_mode -> Int64 = 0\n\ndef main -> Int64\n  #[cfg(not(bench))]\n  return prod_mode\n  #[cfg(bench = \"sort\")]\n  _s = bench_sort\n  #[cfg(bench = \"hash\")]\n  _h = bench_hash\n  0\nend"
          },
          {
            type: "code",
            lang: "bash",
            title: "Benchmarking multi-nivel e inspección de aceleración `--verified`",
            code: "# Comparar O0, O1, O2, O3 y Ofast en 5 corridas con optimización guiada por pruebas\ndm bench --levels O0,O1,O2,O3,Ofast --runs 5 --verified --opt-report \\\n  programs/17_stdlib_benchmarks.dm\n\n# Compilar y medir SOLO el benchmark `sort` (`hash` se poda antes del codegen)\ndm bench sort_bench.dm --name sort --levels O2,O3,Ofast --runs 5\n\n# Verificar tipos o ejecutar un benchmark nombrado directamente\ndm check --bench=sort sort_bench.dm\ndm run --bench=sort -O3 sort_bench.dm"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Mide directamente la optimización guiada por pruebas",
            text: "Pasa `--verified --opt-report` a `dm bench` para observar cómo las cláusulas demostradas `requires`/`ensures`/`invariant` inyectan `@llvm.assume`, `range(...)` y `willreturn` en LLVM 23 (consulta [Optimización Guiada por Pruebas en LLVM](#guide/llvm-proof-optimization)). Si alguna prueba falla, `dm bench --verified` aborta **antes de cronometrar** para nunca reportar cifras de código no verificado."
          },
          {
            type: "callout",
            kind: "warning",
            title: "¿Y si LLVM `-O3` pliega a constante o elimina mi bucle de benchmark puro?",
            text: "En bucles puros sin efectos visibles, LLVM `-O3` puede plegar el resultado en tiempo de compilación o eliminar código muerto hasta reducir el tiempo a `0 ns`. Alimenta siempre entradas dependientes de ejecución (o acumula y retorna/inspecciona el resultado final fuera del bucle medido, p. ej. imprimiendo o asertando el checksum) para obligar a que el trabajo real se ejecute en cada iteración."
          }
        ]
      },
      {
        id: "canonical-dm-fmt",
        title: "Formateo Canónico con `dm fmt` y `dm fmt --check`",
        blocks: [
          {
            type: "concept",
            why: "La indentación inconsistente y las discusiones de estilo ensucian los diffs y desperdician tiempo en revisiones de código.",
            when: "Ejecuta `dm fmt` al guardar (o en pre-commit) e impón `dm fmt --check` como la primerísima etapa de CI.",
            how: "`dm fmt` analiza el AST para aplicar indentación canónica de 2 espacios estilo Ruby preservando al byte comentarios `#`, atributos `#[...]`, strings crudos `r#\"...\"#` e interpolaciones anidadas `\"#{...}\"`."
          },
          {
            type: "list",
            ordered: false,
            items: [
              "**Consciente del AST:** distingue limpiamente encabezados `module Foo` de bloques `module Foo ... end` y firmas abstractas en `trait`/`extern_spec` frente a métodos por defecto con cuerpo.",
              "**Cero pérdida de contenido:** jamás reescribe ni borra comentarios, atributos `#[repr(C, align(N))]` ni cláusulas `requires`/`ensures`/`invariant`.",
              "**Compuerta rápida de CI (`--check`):** imprime `OK   <ruta>` o `DIFF <ruta>` sin modificar archivos y retorna código de salida distinto de cero ante cualquier diferencia.",
              "**Herramientas diarias (`dm fix`, `dm repl`, `dm doc`, `.dm-cache/`):** `dm fix [--dry-run]` aplica sugerencias mecánicas `FixIt` del compilador; `dm repl` abre una sesión interactiva `-O0`; `dm doc <ruta> [--out <dir>]` genera documentación Markdown desde firmas `pub` y contratos; y `dm run` reutiliza artefactos incrementales en `.dm-cache/`. Todos los errores llevan códigos de dominio estables (`L`/`P`/`D`/`T`/`M`/`N`/`F`/`V`/`G`/`C`) y soportan `DM_BACKTRACE=1`."
            ]
          },
          {
            type: "p",
            text: "Además del formateo, el binario único incluye tres utilidades complementarias para el día a día: `dm fix` aplica parches `FixIt` seguros sugeridos por el parser y el typechecker (con `--dry-run` para vista previa), `dm repl` ofrece exploración interactiva inmediata y `dm doc` genera referencia Markdown directamente desde tus comentarios `#`, firmas `pub` y contratos `requires`/`ensures`."
          },
          {
            type: "code",
            lang: "bash",
            title: "Formateo, Quick Fixes (`dm fix`), REPL (`dm repl`) y Documentación (`dm doc`)",
            code: "# Formatear archivos en sitio o verificar estilo en CI\ndm fmt src/*.dm tests/*_test.dm tests/*_spec.dm\ndm fmt --check src/*.dm tests/*_test.dm tests/*_spec.dm\n\n# Aplicar automáticamente FixIts seguros (--dry-run previsualiza sin editar)\ndm fix --dry-run src/main.dm\ndm fix src/main.dm\n\n# Sesiones interactivas -O0 y generación de documentación Markdown desde pub + contratos\ndm repl\ndm doc std/os/ffi.dm --out docs/api"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Qué pasa si `dm fmt` o `dm fix` corren sobre un archivo con errores de sintaxis?",
            text: "Ambos abortan de forma segura con código de salida distinto de cero y el diagnóstico del parser **sin modificar ni truncar el archivo en disco**."
          }
        ]
      },
      {
        id: "editor-dm-lsp",
        title: "Herramientas de Editor: `dm lsp` sin Dependencias y Extensión IDE",
        blocks: [
          {
            type: "concept",
            why: "Detectar errores de aliasing MVS, violaciones `no_alloc` o contratos rotos al compilar es bueno; verlos subrayados mientras escribes multiplica tu productividad.",
            when: "Instala el paquete VSIX incluido en Antigravity IDE o VS Code, o conecta cualquier editor compatible con LSP (Neovim, Helix, Zed) a `dm lsp`.",
            how: "`demantoid-lsp` habla JSON-RPC 2.0 sobre `stdio` con cero dependencias externas y convierte offsets de bytes UTF-8 a unidades **UTF-16** exactas (`LineIndex`) para soportar Unicode multibyte sin desfasajes."
          },
          {
            type: "table",
            caption: "Capacidades en vivo ofrecidas por `dm lsp`",
            headers: ["Capacidad LSP", "Método / Disparador", "Qué obtienes en el editor"],
            rows: [
              ["**Diagnósticos en vivo y verificación en `didSave`**", "`didOpen`, `didChange`, `didSave`, `didClose`", "Diagnósticos en tiempo real de sintaxis, tipos, MVS (`mut`/`take`/`uses`), vistas de 2ª clase y `no_alloc`; ejecuta `demantoid-verify` en `didSave` para funciones `verified` y activa `#[cfg(test)]`/`#[cfg(bench)]` según el archivo."],
              ["**Hover semántico e Inlay Hints**", "`textDocument/hover`, `textDocument/inlayHint`", "Tipos inferidos en variables locales sin anotación, pistas `: Type` en línea, firmas completas, estado `verified total` y contratos `requires`/`ensures`."],
              ["**Quick Fixes y Formateo**", "`textDocument/codeAction`, `textDocument/formatting`", "Aplica `FixIt` del compilador en 1 clic (`Ctrl+.`) y formatea canónicamente con `dm fmt` al guardar."],
              ["**Autocompletado y Signature Help**", "`textDocument/completion`, `textDocument/signatureHelp`", "`@campos`, métodos de struct/trait/extend, palabras clave, los 67 módulos `std.*` y firmas de parámetros en vivo con seguimiento de `activeParameter`."],
              ["**Navegación, Símbolos y Renombrado**", "`documentSymbol`, `definition`, `references`, `rename`", "Esquema de símbolos (`Ctrl+Shift+O`), salto a definiciones locales y en `std/`, búsqueda de referencias y renombrado en el documento."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Instalación de la extensión para Antigravity IDE / VS Code (`editors/demantoid-vscode/`)",
            code: "# Instalar el VSIX precompilado (0 node_modules requeridos)\nantigravity --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\ncode        --install-extension editors/demantoid-vscode/demantoid-lang-0.1.0.vsix\n\n# Opcional: reempaquetar el VSIX tras editar snippets o gramática (solo requiere python3)\ncd editors/demantoid-vscode && ./package_vsix.sh"
          },
          {
            type: "code",
            lang: "json",
            title: "Configuración opcional en `.vscode/settings.json` para un binario personalizado",
            code: "{\n  \"demantoid.compilerPath\": \"${workspaceFolder}/target/release/dm\",\n  \"demantoid.enableLsp\": true\n}"
          },
          {
            type: "callout",
            kind: "tip",
            title: "Neovim / Helix / Zed y fluidez de `didSave`",
            text: "Para cualquier editor LSP genérico (Neovim `lspconfig`, Helix `languages.toml`, Zed), basta registrar el comando `dm lsp` sobre `stdio` con marcador de raíz `demantoid.toml` (o `.git`). Al guardar, la verificación formal `demantoid-verify` corre de forma asíncrona/incremental sobre `didSave` sin congelar el teclado ni el autocompletado mientras escribes."
          }
        ]
      },
      {
        id: "production-cicd-pipeline",
        title: "Pipeline CI/CD Completo y Fail-Fast para Producción",
        blocks: [
          {
            type: "concept",
            why: "Ejecutar un build costoso `-O3 --lto full` antes de validar formato, contratos o cambios en la TCB desperdicia minutos de CI y permite que contratos debilitados lleguen a producción.",
            when: "Integra esta compuerta fail-fast de 6 etapas en GitHub Actions, GitLab CI o tu script local previo a release.",
            how: "Ordena las comprobaciones de más barata a más costosa: `dm fmt --check` → `dm check` → `dm verify --check-lock` → `dm test` → `dm audit --json` → `dm build --verified -O3`."
          },
          {
            type: "code",
            lang: "bash",
            title: "scripts/ci_gate.sh — Compuerta CI/CD completa de 6 etapas",
            code: "#!/usr/bin/env bash\nset -euo pipefail\n\nmkdir -p artifacts/certs dist\n\n# 1. Estilo canónico de 2 espacios (milisegundos)\ndm fmt --check src/*.dm tests/*_test.dm tests/*_spec.dm\n\n# 2. Tipos, exclusividad MVS, vistas de 2ª clase, traits y `no_alloc`\ndm check src/*.dm\ndm check --test tests/*_test.dm tests/*_spec.dm\n\n# 3. Verificación formal + lockfile anti-spec-gaming + certificados VIR\ndm verify src/core_ledger.dm \\\n  --check-lock specs/specs.lock \\\n  --emit-cert artifacts/certs\n\n# 4. Suites nativas unitarias y RSpec BDD (`*_test.dm`, `*_spec.dm`)\ndm test tests/ -O2\n\n# 5. Auditoría TCB en JSON: rechazar cualquier `trusted` sin `reason:`\ndm audit src/main.dm --json > artifacts/tcb.json\njq -e '[.tcb_entries[] | select(.reason == \"<unspecified>\")] | length == 0' artifacts/tcb.json\n\n# 6. Binario verificado de producción: LLVM 23 -O3 + Full LTO + reporte de pases\ndm build --verified -O3 --lto full --opt-report src/main.dm -o dist/app"
          },
          {
            type: "callout",
            kind: "verified",
            title: "Protege contra la deriva silenciosa de contratos con `specs.lock`",
            text: "Cuando fortalezcas o actualices intencionalmente un contrato formal o un símbolo FFI auditado, regenera el lockfile con `dm verify src/core_ledger.dm --lock-specs specs/specs.lock` y revisa explícitamente el diff de `specs.lock` en el pull request (ver [Verificación Formal II](#guide/formal-verification-2) y [C FFI y Auditoría TCB](#guide/c-ffi-and-audit))."
          },
          {
            type: "callout",
            kind: "info",
            title: "Consejos prácticos de CI: subdirectorios, caché `.dm-cache/` y cross-compilación",
            text: "**Proyectos anidados:** si `src/` tiene subdirectorios, sustituye `src/*.dm` por `$(find src -name '*.dm')` en las etapas `dm fmt --check` y `dm check`. **Velocidad en CI:** cachea `.dm-cache/` entre ejecuciones del pipeline para reutilizar artefactos incrementales. **Cross-compilación (`--target arm64`):** enlazar un ejecutable para una arquitectura extranjera requiere un sysroot/linker del objetivo instalado en el runner, mientras que `dm build --target arm64 --emit=obj`, `dm check` y `dm verify` funcionan de inmediato sin toolchain cruzada."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Qué ocurre con las funciones `#[cfg(bench = \"sort\")]` y `#[cfg(bench = \"hash\")]` cuando ejecutas `dm bench app.dm --name sort`?",
        options: [
          "Ambas se compilan y ejecutan, pero solo se imprime `sort`",
          "`bench_sort` se compila y mide mientras `bench_hash` se poda del AST antes del type-checker y del codegen LLVM",
          "El compilador falla a menos que también pases `--verified`",
          "Se compilan en una biblioteca compartida"
        ],
        answerIndex: 1,
        explanation:
          "La poda por nombre `#[cfg(bench = \"name\")]` descarta los benchmarks no seleccionados antes del análisis de tipos y del codegen, manteniendo la compilación rápida y las mediciones aisladas."
      },
      {
        question: "¿Por qué `dm lsp` utiliza `LineIndex` para convertir offsets de bytes UTF-8 a unidades de código UTF-16?",
        options: [
          "Porque los archivos fuente de Demantoid deben guardarse en UTF-16",
          "Porque la especificación LSP JSON-RPC 2.0 mide las columnas (`character`) en unidades UTF-16, garantizando precisión con acentos y emojis",
          "Para ahorrar memoria en modo `no_alloc`",
          "Solo para soportar terminales heredadas de Windows"
        ],
        answerIndex: 1,
        explanation:
          "El protocolo LSP define las posiciones de columna en unidades UTF-16; convertir los spans UTF-8 vía `LineIndex` mantiene exactos subrayados, hover e ir-a-definición con cualquier carácter Unicode."
      },
      {
        question: "¿Qué hace `dm fmt --check` en un pipeline de CI?",
        options: [
          "Reformatea los archivos en sitio y crea un commit",
          "Comprueba el formato canónico de 2 espacios sin modificar archivos y retorna código distinto de cero si alguno muestra `DIFF`",
          "Ejecuta `dm verify` sobre cada archivo formateado",
          "Elimina comentarios para reducir el tamaño del binario"
        ],
        answerIndex: 1,
        explanation:
          "`dm fmt --check` es de solo lectura: reporta `OK` o `DIFF` por archivo y falla el job de CI cuando detecta divergencias."
      },
      {
        question: "En la compuerta CI/CD recomendada de 6 etapas, ¿por qué se ejecuta `dm verify --check-lock specs/specs.lock` antes de `dm build --verified -O3`?",
        options: [
          "Porque `dm build` no puede leer archivos `.dm` sin un lockfile",
          "Para fallar rápido si alguna prueba matemática se rompe o un contrato fue debilitado sin una actualización revisada de `specs.lock`",
          "Porque `specs.lock` almacena código máquina de LLVM",
          "Porque `dm test` necesita `specs.lock` para descubrir archivos `*_spec.dm`"
        ],
        answerIndex: 1,
        explanation:
          "Validar `specs.lock` temprano atrapa pruebas rotas y debilitamientos accidentales o maliciosos de contratos antes de invertir tiempo de CI en compilación `-O3 --lto full`."
      }
    ]
  },

  // ===========================================================================
  // CAPÍTULO 7.3: RECETARIO PRÁCTICO Y RECORRIDO POR LOS 8 EXAMPLES/ Y 32 PROGRAMS/
  // ===========================================================================
  {
    slug: "cookbook-and-examples",
    part: "bloque-7",
    number: "7.3",
    title: "Recetario Práctico y Recorrido por los 8 `examples/` y 32 `programs/`",
    shortTitle: "Cookbook y Ejemplos",
    level: "Intermedio",
    readMinutes: 18,
    cardSummary:
      "Recetas de producción listas para usar (ValueArena JSON/TOML, Decimal verificado no_alloc, Ed25519, task_scope + Channel, C FFI seguro) más el mapa completo de los 8 ejemplos y 32 programas.",
    summary:
      "Recetario práctico de Demantoid con 5 recetas autocontenidas verificadas con `dm check`, seguido del mapa arquitectónico completo de los 8 proyectos oficiales en `examples/` (52 teoremas demostrados formalmente, incluyendo RSpec/factories/mocks y GPU/LLM agnóstico de proveedor) y el catálogo categorizado de los 32 programas ejecutables en `programs/`.",
    badges: ["Cookbook", "8 Ejemplos", "32 Programas", "52 Teoremas"],
    sections: [
      {
        id: "production-cookbook",
        title: "Cookbook de Producción: 5 Recetas Listas para Usar",
        blocks: [
          {
            type: "concept",
            why: "Las tablas de API te dicen cómo se llama una función; las recetas completas y verificadas por el compilador muestran cómo encajan los módulos de `std/`, MVS, `no_alloc` y RAII en servicios reales.",
            when: "Usa estas 5 recetas autocontenidas como plantillas base para parseo de configuración, aritmética financiera, firmas criptográficas, pipelines paralelos y wrappers de bibliotecas C.",
            how: "Cada receta está validada directamente con `dm check` (y la Receta 2 demuestra 4/4 teoremas con `dm verify` en modo `no_alloc`)."
          },
          {
            type: "tabs",
            title: "5 Recetas de Producción Verificadas (selecciona una pestaña)",
            tabs: [
              {
                label: "1. JSON/TOML ValueArena",
                lang: "dm",
                title: "Parsear JSON y TOML en un `ValueArena` unificado y consultar con seguridad (`std.data.{value,json,toml}`)",
                intro: "Parsea tanto JSON como TOML en exactamente el mismo DOM O(1) `ValueArena`, consulta rutas anidadas de forma segura y convierte TOML directamente a JSON sin structs intermedios (ver [Redes, Criptografía y Datos](#guide/std-net-crypto-and-data)). Nota: `?? 0` provee un valor por defecto ante claves ausentes o de tipo distinto; para validación estricta de configuración usa `ja.as_int(port_id) or return 1` (o `or return Err(...)`).",
                code: "module RecipeValueArena\n\nimport std.data.value\nimport std.data.json\nimport std.data.toml\n\ndef main -> Int64\n  # 1. Parsear JSON en un ValueArena O(1) y consultar rutas anidadas con seguridad\n  raw_json = \"{\\\"service\\\":{\\\"name\\\":\\\"billing\\\",\\\"port\\\":8080,\\\"replicas\\\":3}}\"\n  ja = json.parse(raw_json) or return 1\n  name_id = ja.path(ja.root, \"service.name\") or return 1\n  port_id = ja.path(ja.root, \"service.port\") or return 1\n  puts \"JSON service=#{ja.as_str(name_id) ?? \"\"} port=#{ja.as_int(port_id) ?? 0}\"\n\n  # 2. Parsear TOML en el mismo ValueArena y convertir TOML -> JSON\n  raw_toml = \"port = 9090\\n[server]\\nhost = \\\"127.0.0.1\\\"\\n\"\n  ta = toml.parse(raw_toml) or return 1\n  host_id = ta.path(ta.root, \"server.host\") or return 1\n  puts \"TOML host=#{ta.as_str(host_id) ?? \"\"} as JSON: #{json.stringify(ta)}\"\n  0\nend"
              },
              {
                label: "2. Decimal no_alloc Verificado",
                lang: "dm",
                title: "Matemática financiera `no_alloc` verificada con `std.math.decimal` (`dm verify` → 4/4 PROVED)",
                intro: "Combina `no_alloc`, un helper de descuento en puntos básicos demostrado formalmente (`dm verify` prueba 0 overflow y cotas exactas) y `std.math.decimal` para redondeo base-10 exacto sin deriva flotante (ver [Matemáticas, Decimal y Álgebra Lineal](#guide/std-math-decimal-linalg)).",
                code: "module RecipeFinancialDecimal\n  no_alloc\n\nimport std.math.decimal\n\nverified total def apply_discount_bps(cents: Int64, bps: Int64) -> res: Int64\n  requires cents >= 0 && cents <= 1_000_000_000\n  requires bps >= 0 && bps <= 10_000\n  ensures  res >= 0 && res <= cents\n\n  discount = (cents * bps) / 10_000\n  cents - discount\nend\n\ndef main -> Int64\n  unit_price = Decimal.from_cents(apply_discount_bps(1999, 1000))\n  subtotal   = unit_price.mul(Decimal.from_int(3))\n  rate       = Decimal.parse(\"0.0825\") or return 1\n  tax        = subtotal.mul(rate).round(2)\n  total      = subtotal.add(tax)\n  assert total.format.eq_str?(\"58.42\")\n  0\nend"
              },
              {
                label: "3. Firma y Verificación Ed25519",
                lang: "dm",
                title: "Firmar y verificar mensajes con Ed25519 + `zeroize!` volátil (`std.crypto`)",
                intro: "Deriva una clave pública Ed25519 a partir de una semilla de 32 bytes (validando `raw.size == 32_u64` antes de copiar para que cadenas hex cortas o largas jamás entren en pánico ni se trunquen silenciosamente), firma y verifica payloads según RFC 8032 y borra el material secreto con escrituras volátiles `crypto.zeroize_fixed32!`.",
                code: "module RecipeEd25519\n\nimport std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef seed_from_hex(hex: StrView) -> Result[FixedArray[UInt8, 32], ParseError]\n  raw = try encoding.hex_decode(hex)\n  return Err(ParseError.at(0, \"expected 32-byte hex seed\")) if raw.size != 32_u64\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  Ok(out)\nend\n\ndef main -> Int64\n  mut seed = seed_from_hex(\"9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60\") or return 1\n  pub_key  = crypto.ed25519_public_key(seed)\n  payload  = \"release-v0.2.0:sha256=abcdef\"\n\n  sig = crypto.ed25519_sign(seed, payload.as_bytes)\n  assert crypto.ed25519_verify(pub_key, payload.as_bytes, sig)\n  assert !crypto.ed25519_verify(pub_key, \"tampered\".as_bytes, sig)\n\n  # Borrar material secreto con escrituras volátiles\n  crypto.zeroize_fixed32!(mut seed)\n  0\nend"
              },
              {
                label: "4. task_scope + Channel",
                lang: "dm",
                title: "Productor/consumidor paralelo estructurado con `task_scope` y `Channel[T]`",
                intro: "Distribuye trabajo entre hilos reales del SO con `task_scope` (con auto-join garantizado al salir del bloque) y coordina contrapresión mediante un `Channel[Int64]` acotado (ver [Concurrencia Estructurada](#guide/concurrency-task-scope)). **Advertencia:** olvidar `ch.close!` — o retornar antes de cerrar el canal — bloquea indefinidamente al consumidor esperando en `ch.recv!`; en producción envuélvelo siempre con `defer { ch.close! }`.",
                code: "module RecipeTaskChannel\n\nimport std.sync.channel\n\ndef main -> Int64\n  ch = Channel[Int64].bounded(16)\n  total = task_scope do |s|\n    prod = s.spawn do\n      defer { ch.close! }\n      i = 1\n      while i <= 50\n        _ = ch.send!(i * i)\n        i += 1\n      end\n      0\n    end\n    cons = s.spawn do\n      acc = 0\n      while Some(item) = ch.recv!\n        acc += item\n      end\n      acc\n    end\n    _ = prod.join\n    cons.join\n  end\n  puts \"Sum of squares 1..50 = #{total}\"\n  0\nend"
              },
              {
                label: "5. C FFI Seguro + Drop",
                lang: "dm",
                title: "Envolver una biblioteca C con `extern_spec`, `trusted(reason: ...)` e `impl Drop`",
                intro: "Encapsula un `RawPtr` opaco de C dentro de un struct propietario con comprobaciones de nulo, `close!` idempotente, `impl Drop` determinista y auto-enlace por módulo (`link: \"m\"`) auditable vía `dm audit` (ver [C FFI y Auditoría TCB](#guide/c-ffi-and-audit)). En producción, comprueba `return None if ffi.null?(ptr)` para devolver `Option[SafeCounter]` si falla la reserva en C, y enlaza tu biblioteca real con `--c-src counter.c` (o `link: \"counter_c\"`).",
                code: "module RecipeCFfiRaii\n\nimport std.os.ffi\n\nextern_spec(\"libm\", link: \"m\")\n  def c_hypot(x: Float64, y: Float64) -> Float64 as \"hypot\"\nend\n\nextern_spec(\"counter_c\")\n  def create(label: ffi.CStr, init: Int64) -> RawPtr as \"dm_counter_create\"\n  def inc!(handle: RawPtr) -> Int64                  as \"dm_counter_inc\"\n  def free!(handle: RawPtr)                          as \"dm_counter_free\"\nend\n\npub struct SafeCounter\n  raw: RawPtr\nend\n\nimpl Drop for SafeCounter\n  def drop!\n    close!\n  end\nend\n\nimpl SafeCounter\n  pub def open(label: StrView, init: Int64) -> SafeCounter\n    owned = label.to_string\n    ptr = trusted(reason: \"dm_counter_create copies NUL-terminated label and returns owned handle\") do\n      counter_c.create(owned.as_cstr, init)\n    end\n    SafeCounter.new(raw: ptr)\n  end\n\n  pub def inc! -> Int64\n    return 0 if ffi.null?(@raw)\n    trusted(reason: \"@raw is verified non-null before calling dm_counter_inc\") do\n      counter_c.inc!(@raw)\n    end\n  end\n\n  pub def close!\n    if !ffi.null?(@raw)\n      trusted(reason: \"dm_counter_free releases handle at most once\") do\n        counter_c.free!(@raw)\n      end\n      @raw = ffi.null\n    end\n  end\nend\n\npub def distance(a: Float64, b: Float64) -> Float64\n  trusted(reason: \"libm hypot is pure IEEE-754 math with no pointers\") do\n    libm.c_hypot(a, b)\n  end\nend"
              }
            ]
          }
        ]
      },
      {
        id: "eight-reference-examples",
        title: "Mapa Arquitectónico Completo de los 8 `examples/` (52 Teoremas Demostrados)",
        blocks: [
          {
            type: "p",
            text: "El directorio `examples/` reúne **8 arquitecturas de referencia completas** que abarcan desde servidores web y finanzas verificadas hasta grafos de UI, firmware ARM `no_alloc`, parseo de paquetes sin copias, un slab allocator verificado + FFI, testing RSpec/factories/mocks y cómputo GPU/LLM agnóstico de proveedor, demostrando **52 teoremas formales nativos** sin dependencias SMT externas:"
          },
          {
            type: "table",
            caption: "Mapa arquitectónico de los 8 proyectos oficiales en `examples/`",
            headers: ["Archivo", "Dominio", "Modo", "Verificación (`dm verify`)", "TCB (`dm audit`)", "Patrones clave demostrados"],
            rows: [
              ["`01_http_mini_server.dm`", "Backend Web", "Estándar", "MVS verificado", "0 entradas", "`view struct HttpRequest` sin copias, `mut String <<`, `region`, `task_scope`, `spawn_detached`."],
              ["`02_verified_ledger.dm`", "Finanzas / Formal", "Estándar", "**9/9 PROVED**", "**0 entradas**", "`PositiveU64`, `BasisPoints`, `transfer!` MVS, `.to_u64_exact`, conservación con `spec def` + `proof`."],
              ["`03_graph_and_ui_traits.dm`", "UI / Grafo Escena", "Estándar", "MVS verificado", "0 entradas", "`via @audit`, `delegate`, `enum via variants`, `any Drawable`, `Pool[T]`/`Handle[T]`, `uses(@config)`."],
              ["`04_baremetal_uart_ringbuf.dm`", "Embebido / Driver", "**`no_alloc`**", "**16/16 PROVED**", "3 (`trusted` MMIO)", "`FixedRingBuf[T: Copy, N]`, invariantes de struct, `#[repr(C)] Pl011Regs`, IRQ acotada `32.times`."],
              ["`05_zero_copy_packet_parser.dm`", "Redes / Kernel", "**`no_alloc`**", "**7/7 PROVED**", "**0 entradas**", "`view struct` encadenados (Ethernet → IPv4 → UDP), `const` de módulo, `read_be_u16/u32` verificado."],
              ["`06_slab_allocator_and_ffi.dm`", "Sistemas / Allocator", "Estándar", "**17/17 PROVED**", "6 (`libc` + `trusted`)", "`FixedSlab[BLOCK, CAP]`, `BlockToken` lineal (`take`), `forall k in 0...i`, `with_cstr` + `defer`."],
              ["`07_rspec_factories_and_mocks_spec.dm`", "Testing Producción", "`#[cfg(test)]`", "`dm test` PASS", "0 en prod", "RSpec `describe`/`it`/`expect`, `factory` (`sequence`, `transient`, `trait`, `parent:`), stubs de `Clock`, mocks de instancia MVS, `mock(BlockStore)`."],
              ["`gpu_llm_demo.dm`", "Cómputo GPU / LLM", "GPU Single-Source", "**3/3 PROVED**", "2 (runtime GPU)", "`verified gpu kernel def vec_saxpy`, `GpuSlice[Float32]`, `dispatch gpu` por capacidades, `std.ml` (`matmul`, `swiglu`, `rms_norm`, `softmax`), `Float8E4M3`/`Float4x2`."]
            ]
          },
          {
            type: "code",
            lang: "bash",
            title: "Validar, demostrar los 52 teoremas y ejecutar las demos de specs y GPU",
            code: "# 1. Verificar tipos en las 8 arquitecturas de referencia\ndm check examples/01_http_mini_server.dm examples/02_verified_ledger.dm \\\n         examples/03_graph_and_ui_traits.dm examples/04_baremetal_uart_ringbuf.dm \\\n         examples/05_zero_copy_packet_parser.dm examples/06_slab_allocator_and_ffi.dm \\\n         examples/gpu_llm_demo.dm\ndm check --test examples/07_rspec_factories_and_mocks_spec.dm\n\n# 2. Demostrar los 52 teoremas formales (9 + 16 + 7 + 17 + 3)\ndm verify examples/02_verified_ledger.dm         # theorems=9/9,  verifier=PASS\ndm verify examples/04_baremetal_uart_ringbuf.dm  # theorems=16/16, verifier=PASS\ndm verify examples/05_zero_copy_packet_parser.dm # theorems=7/7,  verifier=PASS\ndm verify examples/06_slab_allocator_and_ffi.dm  # theorems=17/17, verifier=PASS\ndm verify examples/gpu_llm_demo.dm               # theorems=3/3,  verifier=PASS\n\n# 3. Ejecutar la spec RSpec/Factories/Mocks y la demo GPU agnóstica\ndm test examples/07_rspec_factories_and_mocks_spec.dm\ndm run  examples/gpu_llm_demo.dm"
          },
          {
            type: "callout",
            kind: "info",
            title: "¿Y si mi máquina no tiene GPU (o le faltan librerías C)?",
            text: "`examples/gpu_llm_demo.dm` utiliza automáticamente el **fallback de CPU integrado** si no hay hardware ni drivers de GPU instalados. En Linux, únicamente los programas que enlazan explícitamente OpenSSL o SQLite (como `programs/29_std_https_tls_gzip.dm` y `27_std_formats_compress_db.dm`) requieren los paquetes de desarrollo `libssl-dev` / `libsqlite3-dev`; en cambio, `programs/33_std_native_tls13_test.dm` y `programs/31_std_compress_full_test.dm` corren 100% en Demantoid puro con cero dependencias C."
          }
        ]
      },
      {
        id: "twenty-nine-programs-catalog",
        title: "Tabla de Referencia Categorizada de los 32 `programs/`",
        blocks: [
          {
            type: "p",
            text: "Cada uno de los **32 programas ejecutables** en `programs/` ejercita de extremo a extremo el compilador y los 67 módulos de `std/`. Ejecuta cualquiera directamente con `dm run` o mídelo con `dm bench`:"
          },
          {
            type: "table",
            caption: "Catálogo completo de los 32 programas ejecutables en `programs/`",
            headers: ["Categoría", "Programa", "Qué demuestra / Módulos clave", "Comando recomendado"],
            rows: [
              ["**Fundamentos**", "`01_hello_ruby_style.dm`", "Strings, `StrView`, interpolación, bloques zero-GC y `defer`.", "`dm run programs/01_hello_ruby_style.dm`"],
              ["**Fundamentos**", "`03_traits_and_delegation.dm`", "Composición `trait` + `impl` + `via` + `delegate` y monomorfización.", "`dm run programs/03_traits_and_delegation.dm`"],
              ["**Fundamentos**", "`04_collections_and_stats.dm`", "Colecciones estilo Ruby (`Array`, `map`, `select`, `count`, `sum`) + `String <<` mutable.", "`dm run programs/04_collections_and_stats.dm`"],
              ["**Fundamentos**", "`18_generics_option_result.dm`", "Genéricos, `Option[T]`/`T?`, `Result[T, E]` y ADTs con payload.", "`dm run programs/18_generics_option_result.dm`"],
              ["**MVS / RAII / Conc.**", "`05_graph_pool_handles.dm`", "Grafos y árboles seguros con `Pool[T]` + `Handle[T]` generacional (0 ciclos, 0 `<'a>`).", "`dm run programs/05_graph_pool_handles.dm`"],
              ["**MVS / RAII / Conc.**", "`08_region_arena_demo.dm`", "Regiones léxicas `region do |arena|`: asignación por fases sin GC.", "`dm run programs/08_region_arena_demo.dm`"],
              ["**MVS / RAII / Conc.**", "`19_raii_and_task_scope.dm`", "Destructores LIFO `impl Drop` y paralelismo `task_scope` sobre pthreads del SO.", "`dm run programs/19_raii_and_task_scope.dm`"],
              ["**Verificación / Perf**", "`02_verified_bank_and_math.dm`", "Verificación formal nativa (`dm verify`) + ejecución LLVM.", "`dm run --verified programs/02_verified_bank_and_math.dm`"],
              ["**Verificación / Perf**", "`06_lowlevel_ringbuf_packet.dm`", "`FixedRingBuf` `no_alloc` + `view struct` sin copias cross-compilable.", "`dm run --verified programs/06_lowlevel_ringbuf_packet.dm`"],
              ["**Verificación / Perf**", "`11_std_lowlevel_noalloc.dm`", "Suite `no_alloc`: `std.core.bits`, `endian`, `checksum` y `mem`.", "`dm run programs/11_std_lowlevel_noalloc.dm`"],
              ["**Verificación / Perf**", "`12_std_lowlevel_mem.dm`", "`std.io.bytes`, `std.core.mem` (regiones/pools) y `std.text.fmt`.", "`dm run programs/12_std_lowlevel_mem.dm`"],
              ["**Verificación / Perf**", "`17_stdlib_benchmarks.dm`", "Suite de micro-benchmarks multidominio con `Instant` y aserciones.", "`dm bench --levels O0,O2,O3 programs/17_stdlib_benchmarks.dm`"],
              ["**Verificación / Perf**", "`20_optimizer_simd_parallel_bench.dm`", "Pases de optimización, vectores SIMD y auto-paralelización en LLVM 23.", "`dm bench --levels O0,O2,O3,Ofast programs/20_optimizer_simd_parallel_bench.dm`"],
              ["**FFI / SO / IO / CLI**", "`07_log_analyzer_cli.dm`", "Utilidad CLI: lectura y análisis de logs (`std.io.fs`, `std.text.string`).", "`dm run programs/07_log_analyzer_cli.dm`"],
              ["**FFI / SO / IO / CLI**", "`13_std_systems_devops.dm`", "14 módulos de sistemas/DevOps con vectores NIST/RFC (CLI, crypto, UUID, log, glob).", "`dm run programs/13_std_systems_devops.dm`"],
              ["**FFI / SO / IO / CLI**", "`16_c_ffi_library.dm`", "Biblioteca C11 real (`counter_c.c`) envuelta con `std.os.ffi`, alias `as` y `-lm`.", "`dm run --c-src programs/c_lib_demo/counter_c.c programs/16_c_ffi_library.dm`"],
              ["**FFI / SO / IO / CLI**", "`21_std_fs_io_buf.dm`", "Sistema de archivos, `Reader`/`Writer`/`Seeker`, `BufReader`/`BufWriter`, `ByteBuf`, `FilePath`.", "`dm run programs/21_std_fs_io_buf.dm`"],
              ["**FFI / SO / IO / CLI**", "`22_std_sys_os_kernel.dm`", "SO, syscalls POSIX, terminal ANSI UTF-8 y `std.core.mmio`/`mem` bare-metal.", "`dm run programs/22_std_sys_os_kernel.dm`"],
              ["**FFI / SO / IO / CLI**", "`23_std_process_shell_cli.dm`", "Subprocesos, escapado shell, CLI declarativo y zonas horarias TZif.", "`dm run programs/23_std_process_shell_cli.dm`"],
              ["**Redes / Crypto / Sync**", "`14_std_web_ruby_core.dm`", "Núcleo web estilo Ruby, colecciones genéricas, JSON/URL/HTTP y TUI.", "`dm run programs/14_std_web_ruby_core.dm`"],
              ["**Redes / Crypto / Sync**", "`24_std_net_http_ws.dm`", "Sockets IPv4/IPv6, DNS, TLS, URL, cliente+servidor HTTP/1.1 y WebSockets.", "`dm run programs/24_std_net_http_ws.dm`"],
              ["**Redes / Crypto / Sync**", "`25_std_sync_crypto_uuid.dm`", "SHA3-256, AES-256-GCM, X25519, Ed25519, CSPRNG/UUID, `Mutex`/`Channel`/`PollSet`/`TimerQueue`.", "`dm run programs/25_std_sync_crypto_uuid.dm`"],
              ["**Redes / Crypto / Sync**", "`29_std_https_tls_gzip.dm`", "Demo insignia: HTTPS (OpenSSL TLS 1.3) + Auto-Gzip, Ed25519+X25519+AES-GCM y SQLite tipado.", "`dm run programs/29_std_https_tls_gzip.dm`"],
              ["**Redes / Crypto / Sync**", "`32_std_crypto_full_test.dm`", "Suite completa `std.crypto` + `std.crypto.x509`: SHA-384, AES-128-GCM, NIST P-256 ECDH/ECDSA, RSA PKCS#1 v1.5 y RSA-PSS, DER/PEM.", "`dm run programs/32_std_crypto_full_test.dm`"],
              ["**Redes / Crypto / Sync**", "`33_std_native_tls13_test.dm`", "TLS 1.3 nativo 100% en Demantoid puro (`std.crypto.tls` + `std.crypto.x509`) cliente/servidor sin OpenSSL.", "`dm run programs/33_std_native_tls13_test.dm`"],
              ["**Datos / Col / Mat.**", "`09_data_formats_csv_json.dm`", "Formatos de datos: CSV RFC 4180, JSON y URLs.", "`dm run programs/09_data_formats_csv_json.dm`"],
              ["**Datos / Col / Mat.**", "`10_configs_and_markdown.dm`", "Cargadores de configuración (`.env`/`.ini`/`.toml`/`.yaml`) y DOM unificado `std.data.value`.", "`dm run programs/10_configs_and_markdown.dm`"],
              ["**Datos / Col / Mat.**", "`15_std_datasci_algo.dm`", "Ciencia de datos y algoritmos: `std.math`, `stats`, `linalg`, `col.algo`, `col.array`, `csv`.", "`dm run programs/15_std_datasci_algo.dm`"],
              ["**Datos / Col / Mat.**", "`26_std_collections_regex_unicode.dm`", "Colecciones genéricas, Unicode NFC/NFD/grafemas, formateo, regex Thompson NFA y glob.", "`dm run programs/26_std_collections_regex_unicode.dm`"],
              ["**Datos / Col / Mat.**", "`27_std_formats_compress_db.dm`", "Compresión/TAR, `ValueArena` unificado (JSON/TOML/YAML), CSV/Env y SQLite (`SqlValue`, Blob, transacciones).", "`dm run programs/27_std_formats_compress_db.dm`"],
              ["**Datos / Col / Mat.**", "`28_std_numeric_simd_hashes.dm`", "SIMD LLVM, `std.math.decimal` (`no_alloc`), `BigInt`, `Complex`, `stats`, `linalg` y FFT Radix-2.", "`dm run programs/28_std_numeric_simd_hashes.dm`"],
              ["**Datos / Col / Mat.**", "`31_std_compress_full_test.dm`", "Suite completa `std.io.compress` en Demantoid puro: ZIP (`ZipEntry`), Bzip2 (`tarbz2_*`), Zstd (`tarzst_*`) y `xxh64`.", "`dm run programs/31_std_compress_full_test.dm`"]
            ]
          },
          {
            type: "callout",
            kind: "tip",
            title: "Audita y explora todo el catálogo con un solo comando",
            text: "Ejecuta `dm check programs/*.dm` para validar los 32 programas a la vez, o `dm audit programs/29_std_https_tls_gzip.dm` para inspeccionar sus entradas de TCB y dependencias dinámicas (`-lssl`, `-lcrypto`, `-lsqlite3` — sin `-lz`, ya que `std.io.compress` implementa DEFLATE y Gzip al 100% en Demantoid puro sin `libz`)."
          }
        ]
      }
    ],
    quiz: [
      {
        question: "¿Por qué puedes parsear TOML con `toml.parse(...)` y serializarlo de inmediato como JSON con `json.stringify(...)` en Demantoid?",
        options: [
          "Porque `toml.parse` invoca un subproceso externo de `jq`",
          "Porque `std.data.json`, `std.data.toml` y `std.data.yaml` parsean todos al mismo DOM O(1) unificado `ValueArena`",
          "Porque TOML es un subconjunto estricto de JSON",
          "Porque `json.stringify` vuelve a parsear la cadena TOML cruda"
        ],
        answerIndex: 1,
        explanation:
          "`std.data.value` ofrece una única representación `ValueArena` compartida por `json`, `toml` y `yaml`, habilitando consultas y conversión entre formatos sin pegamento."
      },
      {
        question: "En la receta de Ed25519, ¿por qué llamamos a `crypto.zeroize_fixed32!(mut seed)` después de firmar?",
        options: [
          "Porque Demantoid no libera valores `FixedArray` al salir del scope",
          "Para limpiar los bytes de la clave secreta mediante escrituras volátiles que LLVM no eliminará como dead stores",
          "Para convertir la semilla privada en una clave pública",
          "Para liberar el mutex de `std.crypto`"
        ],
        answerIndex: 1,
        explanation:
          "Las asignaciones normales justo antes del fin de un scope pueden ser eliminadas por optimización de dead-store; `zeroize_fixed32!` usa escrituras volátiles para garantizar el borrado del material secreto."
      },
      {
        question: "¿Cuántos teoremas formales en total se demuestran entre los 8 proyectos oficiales de referencia en `examples/`?",
        options: [
          "17 teoremas",
          "49 teoremas",
          "52 teoremas (9 en ledger + 16 en UART + 7 en parser de paquetes + 17 en slab allocator + 3 en la demo GPU LLM)",
          "100 teoremas"
        ],
        answerIndex: 2,
        explanation:
          "Los 5 proyectos verificados formalmente en `examples/` demuestran 9 + 16 + 7 + 17 + 3 = 52 teoremas nativos con `dm verify`, sin dependencias SMT externas."
      }
    ]
  }
];
