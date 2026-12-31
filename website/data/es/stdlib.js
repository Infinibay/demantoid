// Demantoid Standard Library Complete Reference (67 Modules · 12 Domains · ES)
// Auto-loaded via <script src="data/es/stdlib.js"></script>

window.DEMANTOID_I18N = window.DEMANTOID_I18N || {};
window.DEMANTOID_I18N.es = window.DEMANTOID_I18N.es || {};
window.DEMANTOID_I18N.es.stdlib = {
  "domains": [
    {
      "id": "root",
      "label": "Raíz",
      "prefix": "std",
      "description": "Traits fundamentales con implementaciones primitivas, jerarquía de errores portable y framework nativo de pruebas y micro-benchmarks."
    },
    {
      "id": "core",
      "label": "std.core.*",
      "prefix": "std.core",
      "description": "7 módulos 100% no_alloc (cero heap) para sistemas, bare-metal, introspección de CPU, caché, CRC32C por hardware y SIMD nativo.",
      "noAlloc": true
    },
    {
      "id": "col",
      "label": "std.col.*",
      "prefix": "std.col",
      "description": "Colecciones genéricas monomorfizadas, Iterator y Enumerable con bloques inline zero-GC, adaptadores perezosos, ordenamiento y rangos."
    },
    {
      "id": "text",
      "label": "std.text.*",
      "prefix": "std.text",
      "description": "Utilidades de texto estilo Ruby, Unicode completo (UTF-8, case folding, NFC/NFD, grafemas), formateo, regex NFA Thompson y glob sin ReDoS."
    },
    {
      "id": "io",
      "label": "std.io.*",
      "prefix": "std.io",
      "description": "Traits componibles Reader/Writer/Seeker, I/O con buffer, buffers de bytes, sistema de archivos RAII, rutas seguras y DEFLATE/Gzip/Zlib/LZ4/ZIP/Bzip2/Zstd/TAR en Demantoid puro."
    },
    {
      "id": "os",
      "label": "std.os.*",
      "prefix": "std.os",
      "description": "Entorno y argumentos, syscalls POSIX, subprocesos RAII, Duration y zonas TZif, parsing declarativo de CLI, terminal ANSI, logging y C FFI."
    },
    {
      "id": "sync",
      "label": "std.sync.*",
      "prefix": "std.sync",
      "description": "Atómicos C11, mutexes y candados, canales genéricos sobre task_scope, paralelismo de datos y reactor de eventos multi-fd."
    },
    {
      "id": "crypto",
      "label": "std.crypto.*",
      "prefix": "std.crypto",
      "description": "Criptografía moderna en Demantoid puro con zeroize! volátil y comparación en tiempo constante (SHA-2/3, BLAKE2s, HMAC, AEAD, X25519, Ed25519, P-256, RSA-PSS), TLS 1.3 nativo, X.509/ASN.1 DER/PEM, CSPRNG, codecs y UUIDs."
    },
    {
      "id": "net",
      "label": "std.net.*",
      "prefix": "std.net",
      "description": "Sockets RAII IPv4/IPv6/TCP/UDP/Unix, DNS, TLS 1.2/1.3 vía OpenSSL, URLs zero-copy, cliente/servidor HTTP/HTTPS y WebSockets RFC 6455."
    },
    {
      "id": "data",
      "label": "std.data.*",
      "prefix": "std.data",
      "description": "DOM O(1) ValueArena compartido por JSON, TOML y YAML, CSV en streaming, parsers .env/.ini y driver SQLite3 tipado con PreparedStmt RAII."
    },
    {
      "id": "math",
      "label": "std.math.*",
      "prefix": "std.math",
      "description": "Kernels enteros verificados, teoría de números, Complex, Decimal financiero no_alloc, BigInt, estadística Welford/OLS y álgebra lineal SIMD con FFT."
    },
    {
      "id": "gpu",
      "label": "std.gpu / std.ml",
      "prefix": "std.gpu",
      "description": "Cómputo GPU agnóstico al fabricante compilado con LLVM 23 a PTX, AMDGCN, SPIR-V y CPU, buffers VRAM RAII, FP8/FP4 y primitivas LLM."
    }
  ],
  "modules": [
    {
      "name": "std.prelude",
      "domain": "root",
      "sourceFile": "std/prelude.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Traits fundamentales de valor, implementaciones primitivas y predicados enteros verificados.",
      "summary": "Proporciona los siete traits base de composición de Demantoid (`Equatable`, `Comparable`, `Hashable`, `Printable`, `Default`, `Clone`, `Error`), junto con implementaciones listas para todos los primitivos (`Int64`, `UInt64`, `Float64`, `Bool`, `String`, `StrView`, `Bytes`) y predicados numéricos seguros.",
      "why": "Las colecciones genéricas, los algoritmos de ordenamiento, las aserciones de prueba y los tipos de error estructurados necesitan un contrato uniforme para igualdad, orden, hashing, formateo y clonación sin jerarquías de herencia ni reflexión en tiempo de ejecución.",
      "when": "Importa `std.prelude` cuando implementes traits estándar en tus propios structs, restrinjas funciones genéricas (`T: Hashable + Equatable`) o necesites predicados enteros compartidos como `divisible_by?` y `between?`. Evítalo en módulos bare-metal estrictos con `no_alloc`, ya que `Printable#to_s` devuelve `String` en heap.",
      "how": "El despacho de traits se monomorfiza estáticamente al compilar sin tablas virtuales por defecto, mientras que `String#clone` comparte búferes inmutables en O(1) mediante conteo de referencias atómico (COW). `divisible_by?` está verificado formalmente con `verified total def` para prevenir división por cero y desbordamiento en `INT64_MIN / -1`.",
      "types": [
        "Equatable",
        "Comparable",
        "Hashable",
        "Printable",
        "Default",
        "Clone",
        "Error"
      ],
      "functions": [
        "even?",
        "odd?",
        "positive?",
        "negative?",
        "zero?",
        "nonzero?",
        "between?",
        "in_range?",
        "divisible_by?",
        "print_printable"
      ],
      "typeDocs": {
        "Equatable": "Define igualdad estructural de valores mediante `equals?(other: Self) -> Bool` para colecciones genéricas y aserciones.",
        "Comparable": "Define un orden total mediante `compare(other: Self) -> Int64` devolviendo un valor negativo, cero o positivo.",
        "Hashable": "Produce un hash determinista de 64 bits mediante `hash64 -> UInt64` para mapas, conjuntos y cachés.",
        "Printable": "Formatea un valor en un `String` propio legible por humanos mediante `to_s -> String`.",
        "Default": "Construye un valor inicial canónico o neutro para un tipo mediante `default -> Self`.",
        "Clone": "Crea una copia explícita mediante `clone -> Self`, usando retención ARC O(1) para cadenas copy-on-write.",
        "Error": "Interfaz común para tipos de fallo estructurados que expone `message -> StrView` sin copias y `code -> Int64`."
      },
      "fnDocs": {
        "Equatable#equals?": "Devuelve `true` cuando `self` y `other` representan valores iguales.",
        "Comparable#compare": "Compara `self` con `other`, devolviendo `< 0`, `0` o `> 0` para un orden total.",
        "Hashable#hash64": "Calcula un resumen hash de 64 bits apto para indexar tablas hash.",
        "Printable#to_s": "Convierte el receptor en un `String` formateado propio.",
        "Default#default": "Devuelve la instancia por defecto canónica del tipo.",
        "Clone#clone": "Duplica el receptor según su semántica de valor o ARC copy-on-write.",
        "Error#message": "Devuelve una vista `StrView` sin copias describiendo el error sin asignar memoria.",
        "Error#code": "Devuelve el código entero de estado o error del sistema operativo asociado al fallo.",
        "even?": "Devuelve `true` cuando `n` es divisible por 2.",
        "odd?": "Devuelve `true` cuando `n` es impar.",
        "positive?": "Devuelve `true` cuando `n > 0`.",
        "negative?": "Devuelve `true` cuando `n < 0`.",
        "zero?": "Devuelve `true` cuando `n == 0`.",
        "nonzero?": "Devuelve `true` cuando `n != 0`.",
        "between?": "Devuelve `true` cuando `x` pertenece al intervalo cerrado `[lo, hi]`.",
        "in_range?": "Devuelve `true` cuando `x` pertenece al intervalo semiabierto `[lo, hi)`.",
        "divisible_by?": "Predicado total verificado formalmente que comprueba `n % d == 0`, devolviendo `false` de forma segura si `d == 0` y evitando el desbordamiento `INT64_MIN / -1`.",
        "print_printable": "Imprime en la salida estándar cualquier valor que implemente `Printable`."
      },
      "examples": [
        {
          "title": "Implementar Traits del Preludio para Claves de Dominio",
          "caption": "Implementa Equatable, Comparable, Hashable y Printable en un struct para usarlo directamente con Map, algo.sort! y formateo.",
          "code": "module CustomKeyExample\n\nimport std.prelude\nimport std.col.map\nimport std.col.algo\n\npub struct TenantId\n  region: Int64\n  account: Int64\nend\n\nimpl Equatable for TenantId\n  pub def equals?(other: TenantId) -> Bool\n    @region == other.region && @account == other.account\n  end\nend\n\nimpl Comparable for TenantId\n  pub def compare(other: TenantId) -> Int64\n    return @region - other.region if @region != other.region\n    @account - other.account\n  end\nend\n\nimpl Hashable for TenantId\n  pub def hash64 -> UInt64\n    (@region.to_u64 * 0x9E3779B97F4A7C15_u64) ^ @account.to_u64\n  end\nend\n\nimpl Printable for TenantId\n  pub def to_s -> String\n    \"r#{@region}:#{@account}\"\n  end\nend\n\ndef main -> Int64\n  quotas = Map[TenantId, Int64].new\n  t1 = TenantId.new(region: 2, account: 104)\n  t2 = TenantId.new(region: 1, account: 88)\n  quotas.set!(t1, 5000)\n  quotas.set!(t2, 12000)\n\n  # Ordena las claves gracias a Comparable\n  ids = quotas.keys\n  algo.sort!(mut ids)\n  for id in ids\n    q = quotas.get_or(id, 0)\n    puts \"#{id.to_s} -> #{q} req/min\"\n  end\n  0\nend"
        },
        {
          "title": "Restricciones Genéricas y Predicados Seguros",
          "caption": "Combina restricciones de traits del preludio con divisibilidad verificada formalmente y comprobación de rangos para validar lotes.",
          "code": "module BatchValidation\n\nimport std.prelude\n\ndef clamp_or_warn[T: Comparable + Printable](val: T, lo: T, hi: T) -> T\n  if val.compare(lo) < 0\n    puts \"Por debajo del mínimo (#{val.to_s}), ajustando a #{lo.to_s}\"\n    return lo\n  elsif val.compare(hi) > 0\n    puts \"Por encima del máximo (#{val.to_s}), ajustando a #{hi.to_s}\"\n    return hi\n  end\n  val\nend\n\ndef valid_shard_batch?(batch_size: Int64, shards: Int64) -> Bool\n  return false if !prelude.between?(batch_size, 1, 10000)\n  return false if !prelude.positive?(shards)\n  # Seguro incluso ante divisores inválidos\n  prelude.divisible_by?(batch_size, shards)\nend\n\ndef main -> Int64\n  workers = clamp_or_warn(128, 1, 64)\n  puts \"Workers activos: #{workers}\"\n  puts \"¿256 elementos en 64 particiones válidos? #{valid_shard_batch?(256, workers)}\"\n  puts \"¿Guardia de divisor cero segura? #{prelude.divisible_by?(256, 0)}\"\n  0\nend"
        }
      ],
      "snippet": "module CustomKeyExample\n\nimport std.prelude\nimport std.col.map\nimport std.col.algo\n\npub struct TenantId\n  region: Int64\n  account: Int64\nend\n\nimpl Equatable for TenantId\n  pub def equals?(other: TenantId) -> Bool\n    @region == other.region && @account == other.account\n  end\nend\n\nimpl Comparable for TenantId\n  pub def compare(other: TenantId) -> Int64\n    return @region - other.region if @region != other.region\n    @account - other.account\n  end\nend\n\nimpl Hashable for TenantId\n  pub def hash64 -> UInt64\n    (@region.to_u64 * 0x9E3779B97F4A7C15_u64) ^ @account.to_u64\n  end\nend\n\nimpl Printable for TenantId\n  pub def to_s -> String\n    \"r#{@region}:#{@account}\"\n  end\nend\n\ndef main -> Int64\n  quotas = Map[TenantId, Int64].new\n  t1 = TenantId.new(region: 2, account: 104)\n  t2 = TenantId.new(region: 1, account: 88)\n  quotas.set!(t1, 5000)\n  quotas.set!(t2, 12000)\n\n  # Ordena las claves gracias a Comparable\n  ids = quotas.keys\n  algo.sort!(mut ids)\n  for id in ids\n    q = quotas.get_or(id, 0)\n    puts \"#{id.to_s} -> #{q} req/min\"\n  end\n  0\nend"
    },
    {
      "name": "std.error",
      "domain": "root",
      "sourceFile": "std/error.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Jerarquía unificada de errores estructurados para E/S, parsing, red, criptografía, TLS y SQLite.",
      "summary": "Define la jerarquía portable y tipada de errores de Demantoid (`IoError`, `ParseError`, `NetError`, `CryptoError`, `TlsError`, `DbError`) junto con sus enums algebraicos (`IoErrorKind`, `NetErrorKind`, `CryptoErrorKind`). Cada tipo implementa `Error` y `Printable` para propagarse limpiamente con `Result[T, E]` y `try`.",
      "why": "Devolver cadenas sin formato o códigos enteros `errno` dependientes de plataforma hace frágil el manejo de errores entre Linux, macOS y BSD. Los errores estructurados permiten clasificar fallos de forma semántica preservando el contexto legible y las coordenadas de origen.",
      "when": "Importa `std.error` al escribir parsers, capas de E/S, protocolos de red o envolturas criptográficas que devuelvan `Result[T, E]`, o al inspeccionar errores devueltos por `std.io`, `std.net`, `std.data` y `std.crypto`. En código bare-metal `no_alloc`, prefiere enums de dominio pequeños porque `detail` almacena un `String` propio.",
      "how": "`IoError.from_errno` delega en `dm_os_errno_to_kind` y `strerror_r` seguro para hilos dentro de bloques `trusted` auditados, evitando tablas Linux hardcodeadas. `ParseError.at_src` recorre la entrada una sola vez para calcular línea y columna base 1, y `io_error_kind_code` está verificado formalmente dentro de `[0, 16]`.",
      "types": [
        "IoErrorKind",
        "IoError",
        "ParseError",
        "NetErrorKind",
        "NetError",
        "CryptoErrorKind",
        "CryptoError",
        "TlsError",
        "DbError"
      ],
      "functions": [
        "io_error_kind_code"
      ],
      "typeDocs": {
        "IoErrorKind": "Enum algebraico que clasifica 17 categorías portables de fallo de E/S como `NotFound`, `PermissionDenied`, `WouldBlock` y `UnexpectedEof`.",
        "IoError": "Error estructurado de E/S que combina `IoErrorKind`, `os_code: Int32` del SO y `detail: String` contextual.",
        "ParseError": "Diagnóstico estructurado de parsing con `offset` en bytes, coordenadas `line` y `col` base 1 y mensaje `detail`.",
        "NetErrorKind": "Enum algebraico con 10 categorías de fallo de red como `ConnectionRefused`, `TimedOut`, `DnsResolution` e `InvalidAddress`.",
        "NetError": "Error estructurado de sockets y red con `NetErrorKind`, `os_code` opcional y detalle, convertible desde `IoError`.",
        "CryptoErrorKind": "Enum algebraico que distingue 9 fallos criptográficos como `AuthFailed`, `InvalidKey`, `InvalidNonce`, `WeakKey` y `EntropyUnavailable`.",
        "CryptoError": "Error criptográfico estructurado que combina `CryptoErrorKind` con texto de diagnóstico y predicados auxiliares.",
        "TlsError": "Error estructurado de handshake o transporte TLS con código numérico `os_code` y mensaje `detail`.",
        "DbError": "Error estructurado de base de datos que almacena `sqlite_code: Int64` y un mensaje `detail`."
      },
      "fnDocs": {
        "IoError#new_kind": "Construye un `IoError` con una categoría semántica `IoErrorKind` y mensaje personalizado.",
        "IoError#invalid": "Crea un error `IoErrorKind::InvalidInput` con el detalle indicado.",
        "IoError#unexpected_eof": "Crea un error `IoErrorKind::UnexpectedEof` para flujos o paquetes truncados.",
        "IoError#from_errno": "Traduce un código `errno` de la plataforma a un `IoError` portable usando `strerror_r` seguro para hilos.",
        "IoError#from_errno_ctx": "Traduce un código `errno` a un `IoError` anteponiendo contexto como una ruta de archivo.",
        "IoError#not_found?": "Devuelve `true` si la categoría es `IoErrorKind::NotFound`.",
        "IoError#would_block?": "Devuelve `true` si la operación bloquearía en un descriptor no bloqueante.",
        "IoError#timed_out?": "Devuelve `true` si la categoría es `IoErrorKind::TimedOut`.",
        "ParseError#at": "Crea un `ParseError` ubicado en un desplazamiento en bytes sin calcular línea ni columna.",
        "ParseError#at_src": "Crea un `ParseError` en un desplazamiento en bytes calculando automáticamente `line` y `col` base 1 desde `src`.",
        "ParseError#simple": "Crea un `ParseError` solo con mensaje cuando no hay desplazamiento de origen.",
        "NetError#from_io": "Convierte un `IoError` al `NetError` equivalente preservando `os_code` y detalle.",
        "NetError#timed_out?": "Devuelve `true` cuando el fallo de red es `NetErrorKind::TimedOut`.",
        "CryptoError#auth_failed": "Construye un `CryptoErrorKind::AuthFailed` para fallos de etiqueta AEAD o MAC.",
        "CryptoError#auth_failed?": "Devuelve `true` cuando el error indica fallo de autenticación criptográfica.",
        "TlsError#with_code": "Construye un `TlsError` capturando el código de error OpenSSL/TLS y el mensaje.",
        "DbError#of": "Construye un `DbError` con un código de resultado SQLite y mensaje de diagnóstico.",
        "io_error_kind_code": "Función total verificada formalmente que acota un ordinal de tipo de error dentro de `0..16`."
      },
      "examples": [
        {
          "title": "Diagnósticos con Línea y Columna usando ParseError.at_src",
          "caption": "Valida un fragmento de configuración multilínea y genera errores precisos de línea y columna con ParseError.at_src y Result.",
          "code": "module ConfigValidator\n\nimport std.prelude\nimport std.error\n\ndef parse_port_line(src: StrView) -> Result[Int64, ParseError]\n  n = src.len\n  i = 0\n  while i < n\n    ch = src.byte_at(i.to_u64)\n    if ch == 61_u8 # '='\n      val_start = i + 1\n      if val_start >= n\n        return Err(ParseError.at_src(src, val_start, \"falta el número de puerto tras '='\"))\n      end\n      port = 0\n      j = val_start\n      while j < n && src.byte_at(j.to_u64) != 10_u8\n        d = src.byte_at(j.to_u64)\n        if d < 48_u8 || d > 57_u8\n          return Err(ParseError.at_src(src, j, \"se esperaba un dígito ASCII en el puerto\"))\n        end\n        port = port * 10 + (d.to_i64 - 48)\n        j += 1\n      end\n      if port < 1 || port > 65535\n        return Err(ParseError.at_src(src, val_start, \"puerto fuera de rango 1..65535\"))\n      end\n      return Ok(port)\n    end\n    i += 1\n  end\n  Err(ParseError.simple(\"no se encontró ninguna asignación '='\"))\nend\n\ndef main -> Int64\n  bad_cfg = \"host=localhost\nport=80a0\n\"\n  match parse_port_line(bad_cfg[15...bad_cfg.len])\n    when Ok(p) then puts \"Puerto leído: #{p}\"\n    when Err(e)\n      puts \"Error de configuración en línea #{e.line}, col #{e.col}: #{e.message}\"\n  end\n  0\nend"
        },
        {
          "title": "Clasificar Errores Reintentables vs Fatales en Red y Criptografía",
          "caption": "Convierte un IoError en NetError y decide si reintentar con backoff o abortar de inmediato.",
          "code": "module RetryPolicy\n\nimport std.prelude\nimport std.error\n\ndef retryable_net?(err: NetError) -> Bool\n  return true if err.timed_out?\n  match err.kind\n    when NetErrorKind::WouldBlock then true\n    when NetErrorKind::ConnectionReset then true\n    when _ then false\n  end\nend\n\ndef log_failure(err: Error)\n  puts \"[código=#{err.code}] #{err.message}\"\nend\n\ndef main -> Int64\n  io_err = IoError.new_kind(IoErrorKind::TimedOut, \"tiempo de espera agotado al leer socket\")\n  net_err = NetError.from_io(io_err)\n  log_failure(net_err)\n\n  if retryable_net?(net_err)\n    puts \"Programando reintento con backoff exponencial\"\n  else\n    puts \"Error de red fatal: #{net_err.to_s}\"\n  end\n\n  auth_err = CryptoError.auth_failed(\"etiqueta Poly1305 inválida en trama #42\")\n  puts \"¿Paquete manipulado? #{auth_err.auth_failed?} -> #{auth_err.to_s}\"\n  0\nend"
        }
      ],
      "snippet": "module ConfigValidator\n\nimport std.prelude\nimport std.error\n\ndef parse_port_line(src: StrView) -> Result[Int64, ParseError]\n  n = src.len\n  i = 0\n  while i < n\n    ch = src.byte_at(i.to_u64)\n    if ch == 61_u8 # '='\n      val_start = i + 1\n      if val_start >= n\n        return Err(ParseError.at_src(src, val_start, \"falta el número de puerto tras '='\"))\n      end\n      port = 0\n      j = val_start\n      while j < n && src.byte_at(j.to_u64) != 10_u8\n        d = src.byte_at(j.to_u64)\n        if d < 48_u8 || d > 57_u8\n          return Err(ParseError.at_src(src, j, \"se esperaba un dígito ASCII en el puerto\"))\n        end\n        port = port * 10 + (d.to_i64 - 48)\n        j += 1\n      end\n      if port < 1 || port > 65535\n        return Err(ParseError.at_src(src, val_start, \"puerto fuera de rango 1..65535\"))\n      end\n      return Ok(port)\n    end\n    i += 1\n  end\n  Err(ParseError.simple(\"no se encontró ninguna asignación '='\"))\nend\n\ndef main -> Int64\n  bad_cfg = \"host=localhost\nport=80a0\n\"\n  match parse_port_line(bad_cfg[15...bad_cfg.len])\n    when Ok(p) then puts \"Puerto leído: #{p}\"\n    when Err(e)\n      puts \"Error de configuración en línea #{e.line}, col #{e.col}: #{e.message}\"\n  end\n  0\nend"
    },
    {
      "name": "std.test",
      "domain": "root",
      "sourceFile": "std/test.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Aserciones nativas de prueba unitaria, suites BDD estilo RSpec, matchers y micro-benchmarks.",
      "summary": "Proporciona el conjunto nativo de pruebas y micro-benchmarking de Demantoid: aserciones clásicas (`eq!`, `approx!`, `ok!`, `some!`), expectativas encadenables (`expect`, `expect_str`, `expect_res`), matchers extensibles (`Matcher[T]`), un DSL estilo RSpec (`SpecSuite`, `describe!`, `context!`, `it!`, hooks) y `BenchTimer` en nanosegundos.",
      "why": "Contar con diagnósticos consistentes, hooks de inicialización y limpieza por ámbito, recolección de fallos suaves y medición monotónica en nanosegundos elimina código repetitivo en suites `*_test.dm` y pruebas de rendimiento.",
      "when": "Importa `std.test` en archivos `*_test.dm` ejecutados con `dm test` o en bancos de pruebas de rendimiento. Usa aserciones clásicas (`eq!`, `ok!`) para comprobaciones rápidas, o `SpecSuite` + `expect_*` al organizar especificaciones anidadas con hooks y filtrado mediante `DM_TEST_FILTER`.",
      "how": "Dentro de un bloque `SpecSuite#it!`, las llamadas `expect_*` registran fallos suaves para que los hooks `after_each!`/`after_all!` y los demás ejemplos continúen ejecutándose antes de que `finish!` muestre el resumen y falle si hubo errores. `BenchTimer` usa `Clock.monotonic_ns`, mientras `in_closed_range?` y `clamp_bench_iters` están verificados formalmente.",
      "types": [
        "Matcher",
        "BePositiveMatcher",
        "BeEvenMatcher",
        "InRangeMatcher",
        "Expectation",
        "BoolExpectation",
        "FloatExpectation",
        "StrExpectation",
        "OptionExpectation",
        "ResultExpectation",
        "SpecFailure",
        "SpecSuite",
        "BenchTimer"
      ],
      "functions": [
        "in_closed_range?",
        "clamp_bench_iters",
        "eq!",
        "ne!",
        "approx!",
        "true!",
        "false!",
        "ok!",
        "err!",
        "some!",
        "none!",
        "fail_expectation!",
        "be_positive",
        "be_even",
        "be_in_range",
        "expect_to_match",
        "expect_not_to_match",
        "expect",
        "expect_bool",
        "expect_f64",
        "expect_str",
        "expect_opt",
        "expect_res",
        "run_specs!",
        "describe",
        "expect_snapshot!"
      ],
      "typeDocs": {
        "Matcher": "Trait genérico extensible (`matches?`, `failure_message`, `negated_failure_message`) para predicados de prueba personalizados.",
        "BePositiveMatcher": "`Matcher[Int64]` integrado que comprueba que un entero sea estrictamente mayor que cero.",
        "BeEvenMatcher": "`Matcher[Int64]` integrado que comprueba que un entero sea par.",
        "InRangeMatcher": "`Matcher[Int64]` integrado que comprueba pertenencia al intervalo cerrado `[lo, hi]`.",
        "Expectation": "Envoltura fluida encadenable devuelta por `expect(val)` con igualdad, orden y `to_satisfy`.",
        "BoolExpectation": "Envoltura fluida encadenable para valores `Bool` (`to_be_true`, `to_be_false`, `to_eq`).",
        "FloatExpectation": "Envoltura fluida para `Float64` con tolerancias (`to_approx`) y comprobaciones de NaN.",
        "StrExpectation": "Envoltura fluida para cadenas con comprobaciones de subcadena, prefijo, sufijo, vacío y longitud.",
        "OptionExpectation": "Envoltura fluida para `Option[T]` que comprueba `Some`, `None` o igualdad exacta del contenido.",
        "ResultExpectation": "Envoltura fluida para `Result[T, E]` que comprueba `Ok`, `Err` o igualdad del valor `Ok`.",
        "SpecFailure": "Registro con el nombre jerárquico completo y el detalle diagnóstico de un ejemplo fallido.",
        "SpecSuite": "Ejecutor de especificaciones estilo RSpec con `describe!`/`context!` anidados, hooks de ciclo de vida, filtrado y reporte ANSI.",
        "BenchTimer": "Temporizador monotónico de micro-benchmarks en nanosegundos que reporta tiempo total y ns/op."
      },
      "fnDocs": {
        "eq!": "Comprueba que `actual.equals?(expected)` e imprime ambos valores con `Printable` si falla.",
        "ne!": "Comprueba que `actual` sea distinto de `unexpected`.",
        "approx!": "Comprueba que dos `Float64` no sean NaN y difieran como máximo en `eps`.",
        "ok!": "Extrae el valor `Ok(v)` de `Result[T, E]` o aborta mostrando el error formateado.",
        "expect_snapshot!": "Compara `actual` contra `__snapshots__/<name>.snap`; crea o actualiza el archivo cuando `DM_UPDATE_SNAPSHOTS=1` (`dm test --update-snapshots`) está activo.",
        "err!": "Extrae el valor `Err(e)` de `Result[T, E]` o aborta si el resultado fue `Ok`.",
        "some!": "Extrae el valor de `Option[T]` si es `Some(v)` o aborta si es `None`.",
        "none!": "Comprueba que un `Option[T]` sea `None`.",
        "expect": "Envuelve cualquier valor en una `Expectation[T]` encadenable.",
        "expect_f64": "Envuelve un `Float64` en `FloatExpectation` para comparaciones aproximadas y de NaN.",
        "expect_str": "Envuelve un `StrView` en `StrExpectation` para comprobar prefijos, sufijos, subcadenas y longitud.",
        "expect_opt": "Envuelve un `Option[T]` en `OptionExpectation[T]`.",
        "expect_res": "Envuelve un `Result[T, E]` en `ResultExpectation[T, E]`.",
        "expect_to_match": "Evalúa un `Matcher[T]` personalizado contra `actual` y registra un fallo si no coincide.",
        "be_in_range": "Construye un `InRangeMatcher` para el rango inclusivo `[lo, hi]`.",
        "run_specs!": "Crea un `SpecSuite`, ejecuta el bloque de especificaciones, imprime el resumen y falla si hubo errores.",
        "SpecSuite#describe!": "Abre un grupo de especificaciones con nombre y su propio ámbito de hooks.",
        "SpecSuite#it!": "Ejecuta un ejemplo individual con hooks activos y captura de fallos suaves.",
        "BenchTimer#start": "Inicia un temporizador monotónico en nanosegundos para `iters` iteraciones.",
        "BenchTimer#report": "Imprime el tiempo transcurrido en milisegundos y los nanosegundos por operación."
      },
      "examples": [
        {
          "title": "SpecSuite Estilo RSpec con Expectativas Fluidas y Matchers",
          "caption": "Organiza pruebas de comportamiento con describe!/context! anidados, expectativas encadenables y matchers integrados.",
          "code": "module PricingSpec\n\nimport std.prelude\nimport std.test\nimport std.error\n\ndef apply_discount(cents: Int64, pct: Int64) -> Result[Int64, IoError]\n  if pct < 0 || pct > 90\n    return Err(IoError.invalid(\"el descuento debe estar entre 0..90\"))\n  end\n  Ok(cents - (cents * pct) / 100)\nend\n\ndef main -> Int64\n  test.run_specs! do |mut s|\n    s.describe!(\"apply_discount\") do |mut g|\n      g.context!(\"porcentajes válidos\") do |mut c|\n        c.it!(\"reduce el precio correctamente\") do\n          res = apply_discount(2500, 20)\n          _ = test.expect_res(res).to_be_ok.to_be_ok_eq(2000)\n          test.expect_to_match(2000, test.be_in_range(1000, 2500))\n        end\n      end\n\n      g.context!(\"porcentajes inválidos\") do |mut c|\n        c.it!(\"rechaza descuentos mayores al 90%\") do\n          res = apply_discount(2500, 95)\n          _ = test.expect_res(res).to_be_err\n          err = test.err!(res)\n          _ = test.expect_str(err.message).to_contain(\"0..90\")\n        end\n      end\n    end\n  end\n  0\nend"
        },
        {
          "title": "Micro-Benchmarking con BenchTimer y Aserciones Clásicas",
          "caption": "Verifica la corrección con eq! y approx!, y mide un bucle crítico en nanosegundos por operación con BenchTimer.",
          "code": "module HashBench\n\nimport std.prelude\nimport std.test\n\ndef fnv1a_u64(data: Bytes) -> UInt64\n  h: UInt64 = 14695981039346656037_u64\n  i: Size = 0_u64\n  while i < data.size\n    h = (h ^ data.byte_at(i).to_u64) * 1099511628211_u64\n    i += 1_u64\n  end\n  h\nend\n\ndef main -> Int64\n  payload = \"demantoid-benchmark-payload\".bytes\n  expected = fnv1a_u64(payload)\n  test.eq!(fnv1a_u64(payload), expected)\n  test.ne!(expected, 0_u64)\n\n  iters = test.clamp_bench_iters(50000)\n  timer = BenchTimer.start(\"fnv1a_u64(27B)\", iters)\n  sink: UInt64 = 0_u64\n  i = 0\n  while i < iters\n    sink = sink ^ fnv1a_u64(payload)\n    i += 1\n  end\n  timer.report\n  test.true!(timer.elapsed_ns >= 0, \"tiempo monotónico no negativo\")\n  test.approx!(timer.ns_per_op, timer.ns_per_op, 0.001)\n  0\nend"
        }
      ],
      "snippet": "module PricingSpec\n\nimport std.prelude\nimport std.test\nimport std.error\n\ndef apply_discount(cents: Int64, pct: Int64) -> Result[Int64, IoError]\n  if pct < 0 || pct > 90\n    return Err(IoError.invalid(\"el descuento debe estar entre 0..90\"))\n  end\n  Ok(cents - (cents * pct) / 100)\nend\n\ndef main -> Int64\n  test.run_specs! do |mut s|\n    s.describe!(\"apply_discount\") do |mut g|\n      g.context!(\"porcentajes válidos\") do |mut c|\n        c.it!(\"reduce el precio correctamente\") do\n          res = apply_discount(2500, 20)\n          _ = test.expect_res(res).to_be_ok.to_be_ok_eq(2000)\n          test.expect_to_match(2000, test.be_in_range(1000, 2500))\n        end\n      end\n\n      g.context!(\"porcentajes inválidos\") do |mut c|\n        c.it!(\"rechaza descuentos mayores al 90%\") do\n          res = apply_discount(2500, 95)\n          _ = test.expect_res(res).to_be_err\n          err = test.err!(res)\n          _ = test.expect_str(err.message).to_contain(\"0..90\")\n        end\n      end\n    end\n  end\n  0\nend"
    },
    {
      "name": "std.core.bits",
      "domain": "core",
      "sourceFile": "std/core/bits.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Intrínsecos de bits por hardware sin heap, alineación verificada y bitsets en pila.",
      "summary": "Módulo 100% `no_alloc` de manipulación de bits que expone intrínsecos de hardware (`popcount`, `clz`, `ctz`, rotaciones, `bswap`, `bit_reverse`, `pext64`/`pdep64` BMI2, multiplicación sin acarreo `clmul64` y aritmética ensanchada de 128 bits), conjuntos de bits en pila (`BitSet64`, `BitSet256`) y 19 kernels verificados formalmente.",
      "why": "Los asignadores de memoria, códecs de compresión, criptografía, indexado espacial Morton y planificadores por mapa de bits requieren instrucciones de hardware sin ramas y aritmética de alineación libre de desbordamientos difíciles de escribir a mano sin errores.",
      "when": "Importa `std.core.bits` para bitsets de tamaño fijo (hasta 64 o 256 banderas), alineación a potencias de dos, extremidades multiprecisión con acarreo o extracción/depósito paralelo de bits. Elige `std.col.deque` (`BitVec`) cuando necesites un vector de bits dinámico en heap mayor a 256 bits.",
      "how": "Declarado `no_alloc` para compatibilidad bare-metal y WASM sin heap. Las operaciones compilan directamente a intrínsecos LLVM (`ctpop`, `ctlz`, `cttz`, `fshl`/`fshr`, `bitreverse`, `PCLMULQDQ`/`PMULL`) y `dispatch cpu` para x86_64 BMI2 (`PEXT`/`PDEP`) con respaldo portable, mientras 19 kernels poseen pruebas formales en el verificador nativo.",
      "types": [
        "BitSet64",
        "BitSet256"
      ],
      "functions": [
        "popcount",
        "clz",
        "ctz",
        "bswap64",
        "bswap32",
        "rotl32",
        "rotr32",
        "rotl64",
        "rotr64",
        "get?",
        "set",
        "clear",
        "toggle",
        "is_pow2?",
        "next_pow2",
        "reverse64",
        "extract_u64",
        "deposit_u64",
        "align_down",
        "align_up",
        "align64_down",
        "align64_up",
        "div_ceil",
        "saturating_add",
        "saturating_sub",
        "clamp",
        "bit_reverse64",
        "bit_reverse32",
        "pext64",
        "pdep64",
        "clmul64",
        "widening_mul64",
        "carrying_add64",
        "borrowing_sub64",
        "div_rem_u128_u64"
      ],
      "typeDocs": {
        "BitSet64": "Conjunto de 64 banderas en pila respaldado por un `UInt64` con `set!`, `clear!`, `toggle!` y `has?` verificados formalmente.",
        "BitSet256": "Conjunto de 256 banderas en pila sobre `FixedArray[UInt64, 4]` con consultas O(1), conteo de bits y álgebra de conjuntos."
      },
      "fnDocs": {
        "popcount": "Cuenta el número de bits en 1 de un `UInt64` usando la instrucción `POPCNT`/`CNT`.",
        "clz": "Cuenta los ceros iniciales de un `UInt64` (devuelve 64 si `x == 0`).",
        "ctz": "Cuenta los ceros finales de un `UInt64` (devuelve 64 si `x == 0`).",
        "rotl64": "Rota `x` hacia la izquierda `r` bits mediante desplazamiento en embudo LLVM (`fshl`).",
        "rotr64": "Rota `x` hacia la derecha `r` bits mediante desplazamiento en embudo LLVM (`fshr`).",
        "is_pow2?": "Predicado verificado formalmente que devuelve `true` solo si `x` es potencia de dos no nula.",
        "next_pow2": "Redondea `x` hacia arriba a la menor potencia de dos `>= x`.",
        "align_down": "Alineación verificada formalmente que redondea `addr` hacia abajo a múltiplo de la potencia de dos `align`.",
        "align_up": "Alineación verificada formalmente que redondea `addr` hacia arriba a múltiplo de `align` sin desbordar.",
        "div_ceil": "División techo verificada `ceil(a / b)` protegida contra el desbordamiento de `a + b - 1`.",
        "saturating_add": "Suma saturada de `UInt64` verificada formalmente que acota en `UInt64::MAX`.",
        "saturating_sub": "Resta saturada de `UInt64` verificada formalmente que acota en `0_u64`.",
        "pext64": "Extracción paralela de bits (`PEXT` en CPUs BMI2 con respaldo portable) reuniendo los bits indicados por `mask`.",
        "pdep64": "Depósito paralelo de bits (`PDEP` en CPUs BMI2 con respaldo portable) distribuyendo los bits bajos según `mask`.",
        "clmul64": "Multiplicación polinomial sin acarreo 64x64->128 bits sobre GF(2) acelerada por `PCLMULQDQ`/`PMULL`.",
        "widening_mul64": "Multiplica dos `UInt64` y devuelve `(lo, hi)` con los 128 bits exactos del producto.",
        "carrying_add64": "Suma dos palabras `UInt64` más un acarreo de entrada y devuelve `(sum, carry_out)`.",
        "BitSet64#set!": "Mutador verificado formalmente que activa el bit `pos` si `pos < 64` y no modifica nada fuera de rango.",
        "BitSet256#union": "Devuelve un nuevo `BitSet256` con el OR bit a bit de ambos conjuntos de 256 bits."
      },
      "examples": [
        {
          "title": "Codificación Espacial Morton 2D con BMI2 pdep64 / pext64",
          "caption": "Intercala y desintercala coordenadas 2D en un código Morton de 64 bits amigable con caché usando PDEP/PEXT por hardware.",
          "code": "module MortonCodec\nno_alloc\n\nimport std.core.bits\n\nconst EVEN_BITS: UInt64 = 0x5555555555555555_u64\nconst ODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\n\npub def encode_morton2d(x: UInt32, y: UInt32) -> UInt64\n  bits.pdep64(x.to_u64, EVEN_BITS) | bits.pdep64(y.to_u64, ODD_BITS)\nend\n\npub def decode_morton2d(code: UInt64) -> (UInt32, UInt32)\n  x = bits.pext64(code, EVEN_BITS).to_u32\n  y = bits.pext64(code, ODD_BITS).to_u32\n  (x, y)\nend\n\ndef main -> Int64\n  # Codificación y decodificación sin asignaciones en heap\n  code = encode_morton2d(1024_u32, 777_u32)\n  (rx, ry) = decode_morton2d(code)\n  assert rx == 1024_u32 && ry == 777_u32\n  assert bits.is_pow2?(1024_u64)\n  0\nend"
        },
        {
          "title": "Planificador de Bloques sin Heap con BitSet64 y Alineación Verificada",
          "caption": "Administra 64 ranuras libres con BitSet64 y calcula páginas DMA alineadas mediante kernels verificados formalmente.",
          "code": "module SlabPlanner\nno_alloc\n\nimport std.core.bits\n\npub def pages_needed(payload_bytes: UInt64) -> UInt64\n  aligned = bits.align_up(payload_bytes, 4096_u64)\n  bits.div_ceil(aligned, 4096_u64)\nend\n\npub def first_free_slot(used: BitSet64) -> Option[UInt64]\n  # Invierte la máscara con XOR para hallar el primer bit en 0\n  free_mask = used.bits ^ 0xFFFFFFFFFFFFFFFF_u64\n  return None if free_mask == 0_u64\n  Some(bits.ctz(free_mask))\nend\n\ndef main -> Int64\n  slots = BitSet64.new\n  slots.set!(0_u64)\n  slots.set!(1_u64)\n  slots.set!(3_u64)\n\n  if next_id = first_free_slot(slots)\n    assert next_id == 2_u64\n    slots.set!(next_id)\n  end\n\n  assert slots.count == 4_u64\n  assert pages_needed(9000_u64) == 3_u64\n  0\nend"
        }
      ],
      "snippet": "module MortonCodec\nno_alloc\n\nimport std.core.bits\n\nconst EVEN_BITS: UInt64 = 0x5555555555555555_u64\nconst ODD_BITS:  UInt64 = 0xAAAAAAAAAAAAAAAA_u64\n\npub def encode_morton2d(x: UInt32, y: UInt32) -> UInt64\n  bits.pdep64(x.to_u64, EVEN_BITS) | bits.pdep64(y.to_u64, ODD_BITS)\nend\n\npub def decode_morton2d(code: UInt64) -> (UInt32, UInt32)\n  x = bits.pext64(code, EVEN_BITS).to_u32\n  y = bits.pext64(code, ODD_BITS).to_u32\n  (x, y)\nend\n\ndef main -> Int64\n  # Codificación y decodificación sin asignaciones en heap\n  code = encode_morton2d(1024_u32, 777_u32)\n  (rx, ry) = decode_morton2d(code)\n  assert rx == 1024_u32 && ry == 777_u32\n  assert bits.is_pow2?(1024_u64)\n  0\nend"
    },
    {
      "name": "std.core.cpu",
      "domain": "core",
      "sourceFile": "std/core/cpu.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Detección de características de CPU sin heap, contador de ciclos y backoff de espera activa.",
      "summary": "Módulo 100% `no_alloc` para introspección en tiempo de ejecución de capacidades de CPU (`has_feature?`, `feature_mask`, `mask_matches?`), lectura del contador de ciclos por hardware (`cycles`), sugerencias de espera activa (`spin_hint`, `spin_pause`) y un kernel verificado formalmente de backoff exponencial (`backoff_next`).",
      "why": "Los kernels de alto rendimiento y bucles lock-free necesitan consultar extensiones ISA en ejecución (AVX2, AES, CRC, NEON) y emitir instrucciones de pausa o ciclos sin escribir ensamblador en línea ni cadenas de `#ifdef`.",
      "when": "Importa `std.core.cpu` para registrar extensiones SIMD/cripto disponibles, perfilar micro-kernels en ciclos de CPU o implementar espera con backoff acotado en estructuras sin bloqueos. Para generación multiversión automática usa `dispatch cpu` o `#[multiversion]`; para tiempos de reloj real usa `std.os.time` (`Instant`).",
      "how": "Declarado `no_alloc` para x86_64 y ARM64. Las capacidades se consultan una sola vez vía `CPUID`, `AT_HWCAP` o `sysctl` y se almacenan en caché en una máscara de 64 bits; `spin_hint` emite `PAUSE` (x86_64) o `YIELD` (ARM64), `cycles` lee `RDTSC` o `CNTVCT_EL0`, y `backoff_next` está probado formalmente dentro de `1..max_spins`.",
      "types": [],
      "functions": [
        "backoff_next",
        "feature_mask",
        "has_feature?",
        "mask_matches?",
        "spin_hint",
        "cycles",
        "spin_pause"
      ],
      "typeDocs": {},
      "fnDocs": {
        "backoff_next": "Paso de backoff exponencial verificado formalmente que duplica `spins` garantizando que el resultado permanezca en `[1, max_spins]`.",
        "feature_mask": "Devuelve la máscara de bits de 64 bits en caché con las capacidades detectadas por `CPUID`/`AT_HWCAP`.",
        "has_feature?": "Comprueba si la CPU soporta una extensión o lista separada por comas como `\"avx2,fma\"` o `\"crc\"`.",
        "mask_matches?": "Comprobación rápida por máscara de bits que verifica que todos los bits de `required_mask` estén presentes.",
        "spin_hint": "Emite una instrucción nativa de pausa de espera activa (`PAUSE` en x86_64, `YIELD` en ARM64) para reducir contención.",
        "cycles": "Lee el contador de ciclos/marca temporal del hardware (`RDTSC` en x86_64, `CNTVCT_EL0` en ARM64).",
        "spin_pause": "Ejecuta `count` instrucciones `spin_hint` consecutivas para pausas acotadas de backoff."
      },
      "examples": [
        {
          "title": "Bucle de Espera Activa con Backoff Exponencial Acotado",
          "caption": "Combina backoff_next y spin_pause para esperar en un bucle lock-free sin saturar el bus de memoria.",
          "code": "module SpinBackoff\nno_alloc\n\nimport std.core.cpu\n\npub def wait_until_ready(max_attempts: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  attempts: UInt64 = 0_u64\n  t0 = cpu.cycles\n\n  while attempts < max_attempts\n    cpu.spin_pause(spins)\n    # Duplica la pausa hasta el límite verificado de 64 ciclos de espera\n    spins = cpu.backoff_next(spins, 64_u64)\n    attempts += 1_u64\n  end\n\n  cpu.cycles - t0\nend\n\ndef main -> Int64\n  elapsed_cycles = wait_until_ready(6_u64)\n  assert elapsed_cycles >= 0_u64\n  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64\n  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64\n  0\nend"
        },
        {
          "title": "Reporte de Capacidades ISA y Perfilado en Ciclos",
          "caption": "Inspecciona extensiones de hardware cacheadas al arranque y mide un kernel aritmético en ciclos puros de CPU.",
          "code": "module CpuProfile\n\nimport std.core.cpu\n\ndef sum_squares(n: UInt64) -> UInt64\n  acc: UInt64 = 0_u64\n  i: UInt64 = 1_u64\n  while i <= n\n    acc += i * i\n    i += 1_u64\n  end\n  acc\nend\n\ndef main -> Int64\n  mask = cpu.feature_mask\n  puts \"Máscara de CPU: #{mask}\"\n  puts \"AVX2 + FMA: #{cpu.has_feature?(\"avx2,fma\")}\"\n  puts \"AES por hardware: #{cpu.has_feature?(\"aes\")}\"\n  puts \"CRC por hardware: #{cpu.has_feature?(\"crc\")}\"\n\n  t0 = cpu.cycles\n  total = sum_squares(10000_u64)\n  dt = cpu.cycles - t0\n  puts \"sum_squares(10000)=#{total} en #{dt} ciclos\"\n  0\nend"
        }
      ],
      "snippet": "module SpinBackoff\nno_alloc\n\nimport std.core.cpu\n\npub def wait_until_ready(max_attempts: UInt64) -> UInt64\n  spins: UInt64 = 1_u64\n  attempts: UInt64 = 0_u64\n  t0 = cpu.cycles\n\n  while attempts < max_attempts\n    cpu.spin_pause(spins)\n    # Duplica la pausa hasta el límite verificado de 64 ciclos de espera\n    spins = cpu.backoff_next(spins, 64_u64)\n    attempts += 1_u64\n  end\n\n  cpu.cycles - t0\nend\n\ndef main -> Int64\n  elapsed_cycles = wait_until_ready(6_u64)\n  assert elapsed_cycles >= 0_u64\n  assert cpu.backoff_next(32_u64, 64_u64) == 64_u64\n  assert cpu.backoff_next(64_u64, 64_u64) == 64_u64\n  0\nend"
    },
    {
      "name": "std.core.endian",
      "domain": "core",
      "sourceFile": "std/core/endian.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Códecs big/little-endian sin copias, varints LEB128 y cursor ByteReader.",
      "summary": "Módulo 100% `no_alloc` de lectura y serialización binaria big-endian y little-endian, códecs estrictos de varint LEB128, intercambio de bytes por hardware, 6 teoremas verificados de empaquetado y el cursor sin copias `view struct ByteReader`.",
      "why": "Decodificar cabeceras de red, formatos binarios o tramas tipo protobuf a mano con desplazamientos y controles de límites es propenso a errores sutiles. `std.core.endian` elimina lecturas desalineadas, truncamientos silenciosos y copias innecesarias en heap.",
      "when": "Importa `std.core.endian` al leer o escribir protocolos de red de ancho fijo, cabeceras binarias o varints LEB128, especialmente en parsers `no_alloc` y controladores. Usa `std.io.bytes` (`ByteBuf`) si necesitas un búfer dinámico de escritura en heap en lugar de arreglos en pila.",
      "how": "Declarado `no_alloc`. `ByteReader` es un `view struct` de segunda clase que toma prestada una vista `Bytes` en pila/registros sin anotaciones de tiempo de vida `<'a>`; sus métodos `try_read_*` devuelven `Option[T]` sin avanzar en caso de EOF o desbordamiento (>64 bits en `try_read_varint!`). Seis teoremas de empaquetado están verificados formalmente.",
      "types": [
        "ByteReader"
      ],
      "functions": [
        "pack_be_u16",
        "pack_le_u16",
        "unpack_u16_hi",
        "unpack_u16_lo",
        "pack_be_u32",
        "pack_le_u32",
        "bswap16",
        "bswap32",
        "bswap64",
        "try_read_be_u16",
        "try_read_le_u16",
        "try_read_be_u32",
        "try_read_le_u32",
        "try_read_be_u64",
        "try_read_le_u64",
        "try_read_le_i32",
        "try_read_be_i32",
        "try_read_le_i64",
        "try_read_be_i64",
        "read_be_u16",
        "read_le_u16",
        "read_be_u32",
        "read_le_u32",
        "read_be_u64",
        "read_le_u64",
        "read_le_i32",
        "read_be_i32",
        "read_le_i64",
        "read_be_i64",
        "write_be_u16",
        "write_le_u16",
        "write_be_u32",
        "write_le_u32",
        "write_be_u64",
        "write_le_u64",
        "write_varint!",
        "try_read_varint!",
        "read_varint!"
      ],
      "typeDocs": {
        "ByteReader": "Cursor `view struct` de segunda clase sin copias sobre `Bytes` para leer enteros big/little-endian, sub-slices y varints LEB128."
      },
      "fnDocs": {
        "ByteReader#from_bytes": "Crea un `ByteReader` posicionado al inicio de `b` sin asignaciones en heap.",
        "ByteReader#remaining": "Devuelve el número de bytes pendientes por leer en la vista.",
        "ByteReader#eof?": "Devuelve `true` cuando el cursor alcanzó el final de los datos.",
        "ByteReader#seek!": "Mueve el cursor a `new_pos` si está dentro de los límites, devolviendo `false` si no.",
        "ByteReader#skip!": "Avanza el cursor `n` bytes si hay suficientes datos disponibles, o devuelve `false`.",
        "ByteReader#try_read_u8!": "Lee un `UInt8` y avanza el cursor, devolviendo `None` al final del flujo.",
        "ByteReader#try_read_be_u16!": "Lee un `UInt16` big-endian si quedan al menos 2 bytes, o `None` en caso contrario.",
        "ByteReader#try_read_be_u32!": "Lee un `UInt32` big-endian si quedan al menos 4 bytes, o `None` en caso contrario.",
        "ByteReader#try_read_le_u64!": "Lee un `UInt64` little-endian si quedan al menos 8 bytes, o `None` en caso contrario.",
        "ByteReader#read_bytes!": "Extrae sin copias hasta `n` bytes desde la posición actual y avanza el cursor.",
        "ByteReader#try_read_varint!": "Decodifica un `UInt64` LEB128 sin signo, devolviendo `None` sin mover `@pos` ante EOF o desbordamiento de 64 bits.",
        "pack_be_u16": "Teorema verificado formalmente que empaqueta dos bytes en un entero big-endian de 16 bits.",
        "pack_le_u32": "Teorema verificado formalmente que empaqueta cuatro bytes en un entero little-endian de 32 bits.",
        "bswap32": "Invierte el orden de los 4 bytes de un `UInt32` por hardware.",
        "bswap64": "Invierte el orden de los 8 bytes de un `UInt64` por hardware.",
        "try_read_be_u32": "Lectura sin estado con comprobación de límites de un `UInt32` big-endian en `off`.",
        "write_be_u32": "Serializa un `UInt32` a un `FixedArray[UInt8, 4]` big-endian en pila.",
        "write_le_u64": "Serializa un `UInt64` a un `FixedArray[UInt8, 8]` little-endian en pila.",
        "write_varint!": "Codifica `val` como LEB128 sin signo en `out: FixedArray[UInt8, 10]` y devuelve los bytes escritos."
      },
      "examples": [
        {
          "title": "Decodificador Binario Sin Copias con ByteReader",
          "caption": "Decodifica una cabecera de paquete de red (versión, tipo, longitud big-endian e ID LEB128) validando truncamientos.",
          "code": "module FrameDecoder\nno_alloc\n\nimport std.core.endian\n\npub struct FrameHeader\n  version: UInt8\n  kind: UInt8\n  payload_len: UInt16\n  stream_id: UInt64\nend\n\npub def decode_header(packet: Bytes) -> Option[FrameHeader]\n  rd = ByteReader.from_bytes(packet)\n  ver = rd.try_read_u8! or return None\n  kind = rd.try_read_u8! or return None\n  plen = rd.try_read_be_u16! or return None\n  sid = rd.try_read_varint! or return None\n  # Verifica que el cuerpo completo esté presente\n  return None if rd.remaining < plen.to_u64\n  Some(FrameHeader.new(version: ver, kind: kind, payload_len: plen, stream_id: sid))\nend\n\ndef main -> Int64\n  raw: FixedArray[UInt8, 9] = FixedArray.filled(0_u8)\n  raw[0] = 1_u8; raw[1] = 2_u8       # versión=1, tipo=2\n  raw[2] = 0_u8; raw[3] = 3_u8       # longitud=3 (big-endian)\n  raw[4] = 0xAC_u8; raw[5] = 0x02_u8 # stream_id=300 (LEB128)\n  raw[6] = 65_u8; raw[7] = 66_u8; raw[8] = 67_u8\n  if hdr = decode_header(raw.as_bytes)\n    assert hdr.version == 1_u8\n    assert hdr.payload_len == 3_u16\n    assert hdr.stream_id == 300_u64\n  else\n    assert false\n  end\n  0\nend"
        },
        {
          "title": "Serialización Endian y Varint LEB128 en Pila",
          "caption": "Codifica una cabecera big-endian de 32 bits y un varint LEB128 en búferes fijos de pila verificando el ida y vuelta.",
          "code": "module VarintRoundTrip\nno_alloc\n\nimport std.core.endian\n\ndef main -> Int64\n  # Serializa un U32 big-endian en pila (cero heap)\n  hdr_bytes = endian.write_be_u32(0xDEADBEEF_u32)\n  assert hdr_bytes[0] == 0xDE_u8 && hdr_bytes[3] == 0xEF_u8\n\n  # Codifica un contador de 64 bits en LEB128 sin signo\n  var_buf: FixedArray[UInt8, 10] = FixedArray.filled(0_u8)\n  written = endian.write_varint!(123456789_u64, mut var_buf)\n  assert written == 4_u64\n\n  rd = ByteReader.from_bytes(var_buf.as_bytes[0_u64...written])\n  if decoded = rd.try_read_varint!\n    assert decoded == 123456789_u64\n    assert rd.eof?\n  else\n    assert false\n  end\n  0\nend"
        }
      ],
      "snippet": "module FrameDecoder\nno_alloc\n\nimport std.core.endian\n\npub struct FrameHeader\n  version: UInt8\n  kind: UInt8\n  payload_len: UInt16\n  stream_id: UInt64\nend\n\npub def decode_header(packet: Bytes) -> Option[FrameHeader]\n  rd = ByteReader.from_bytes(packet)\n  ver = rd.try_read_u8! or return None\n  kind = rd.try_read_u8! or return None\n  plen = rd.try_read_be_u16! or return None\n  sid = rd.try_read_varint! or return None\n  # Verifica que el cuerpo completo esté presente\n  return None if rd.remaining < plen.to_u64\n  Some(FrameHeader.new(version: ver, kind: kind, payload_len: plen, stream_id: sid))\nend\n\ndef main -> Int64\n  raw: FixedArray[UInt8, 9] = FixedArray.filled(0_u8)\n  raw[0] = 1_u8; raw[1] = 2_u8       # versión=1, tipo=2\n  raw[2] = 0_u8; raw[3] = 3_u8       # longitud=3 (big-endian)\n  raw[4] = 0xAC_u8; raw[5] = 0x02_u8 # stream_id=300 (LEB128)\n  raw[6] = 65_u8; raw[7] = 66_u8; raw[8] = 67_u8\n  if hdr = decode_header(raw.as_bytes)\n    assert hdr.version == 1_u8\n    assert hdr.payload_len == 3_u16\n    assert hdr.stream_id == 300_u64\n  else\n    assert false\n  end\n  0\nend"
    },
    {
      "name": "std.core.checksum",
      "domain": "core",
      "sourceFile": "std/core/checksum.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "CRC-32C por hardware, CRC-32 incremental, Adler-32, xxHash64 y SipHash-2-4 sin heap.",
      "summary": "Módulo 100% `no_alloc` de sumas de verificación y hashes rápidos no criptográficos sobre vistas `Bytes` sin copias: `Crc32` incremental, CRC-32 IEEE, `crc32c` Castagnoli acelerado por hardware, CRC-16/CCITT-FALSE, CRC-64/ECMA, Adler-32, Fletcher-16, XOR-8 SIMD, xxHash64 y SipHash-2-4 con clave.",
      "why": "Los motores de almacenamiento, formatos comprimidos (Gzip/Zlib/ZIP), tramas de telemetría y tablas hash necesitan sumas de verificación rápidas conformes a estándares sin depender de criptografía pesada ni búferes en heap.",
      "when": "Importa `std.core.checksum` para detectar corrupción accidental (CRC-32C para WAL/bloques de disco, CRC-32 IEEE para Gzip/PNG, Adler-32 para Zlib), hashing rápido de contenido (`xxhash64`) o claves resistentes a inundación hash (`siphash24`). Nunca uses CRC ni xxHash64 para seguridad o integridad ante atacantes: usa `std.crypto`.",
      "how": "Declarado `no_alloc`. `crc32c` usa `dispatch cpu` para emitir instrucciones x86_64 SSE4.2 (`crc32q`/`crc32b`) y ARM64 ARMv8-CRC (`crc32cx`/`crc32cb`) con respaldo portable. `adler32` y `fletcher16` difieren el módulo en bloques desenrollados 4x con 4 kernels verificados formalmente, mientras `xor8` vectoriza con `u8x16`.",
      "types": [
        "Crc32"
      ],
      "functions": [
        "adler_step",
        "fletcher_step",
        "adler_pack",
        "fletcher_pack",
        "crc32_ieee",
        "crc16_ccitt",
        "adler32",
        "fletcher16",
        "xor8",
        "crc32c",
        "crc64_ecma",
        "xxhash64",
        "siphash24"
      ],
      "typeDocs": {
        "Crc32": "Acumulador IEEE 802.3 CRC-32 en pila para cómputo incremental (`update!`, `finish`, `reset!`) sobre múltiples fragmentos."
      },
      "fnDocs": {
        "Crc32#new": "Inicializa un nuevo acumulador incremental IEEE CRC-32 con su tabla de 16 nibbles.",
        "Crc32#update!": "Alimenta un fragmento `Bytes` sin copias al estado CRC-32 acumulado.",
        "Crc32#finish": "Finaliza y devuelve el resumen IEEE CRC-32 sin mutar el acumulador.",
        "Crc32#reset!": "Reinicia el acumulador incremental a su estado inicial para reutilizarlo.",
        "crc32_ieee": "Calcula en una pasada la suma IEEE 802.3 CRC-32 de `data` (vector estándar para `\"123456789\"`: `0xCBF43926`).",
        "crc32c": "Calcula CRC-32C Castagnoli acelerado por hardware (SSE4.2 o ARMv8-CRC vía `dispatch cpu`) con respaldo portable.",
        "crc16_ccitt": "Calcula CRC-16/CCITT-FALSE (polinomio `0x1021`, inicio `0xFFFF`) para tramas serie y telemetría.",
        "crc64_ecma": "Calcula una suma de verificación CRC-64/ECMA-182 de 64 bits para archivos grandes.",
        "adler32": "Calcula una suma Adler-32 compatible con Zlib usando módulo diferido y empaquetado verificado.",
        "fletcher16": "Calcula una suma Fletcher de 16 bits desenrollada 4x sobre `data`.",
        "xor8": "Calcula un byte de paridad XOR de 8 bits acelerado con vectores SIMD `u8x16`.",
        "xxhash64": "Calcula un hash xxHash64 de alto rendimiento de 64 bits parametrizado por `seed`.",
        "siphash24": "Calcula una función pseudoaleatoria SipHash-2-4 con clave secreta de 128 bits `(k0, k1)` contra ataques hash-flooding.",
        "adler_step": "Paso acumulador modular verificado formalmente que demuestra `res < 65521`.",
        "adler_pack": "Kernel verificado formalmente que empaqueta `(s1, s2)` en un entero Adler-32 de 32 bits."
      },
      "examples": [
        {
          "title": "CRC-32 IEEE Incremental sobre Fragmentos sin Heap",
          "caption": "Procesa un flujo dividido en múltiples bloques con Crc32 y comprueba que coincide con crc32_ieee en una pasada.",
          "code": "module StreamingCrc\nno_alloc\n\nimport std.core.checksum\n\ndef main -> Int64\n  # Acumula varios fragmentos usando Crc32 en pila\n  acc = Crc32.new\n  acc.update!(\"1234\".bytes)\n  acc.update!(\"56789\".bytes)\n  streamed = acc.finish\n\n  one_shot = checksum.crc32_ieee(\"123456789\".bytes)\n  assert streamed == one_shot\n  assert streamed == 0xCBF43926_u32\n\n  # Reutiliza el acumulador para la siguiente trama\n  acc.reset!\n  acc.update!(\"cabecera-trama\".bytes)\n  assert acc.finish == checksum.crc32_ieee(\"cabecera-trama\".bytes)\n  0\nend"
        },
        {
          "title": "Verificación de Bloques WAL con CRC-32C por Hardware y SipHash",
          "caption": "Protege páginas de bitácora WAL con CRC-32C acelerado por hardware y distribuye claves con SipHash-2-4.",
          "code": "module WalIntegrity\n\nimport std.core.checksum\n\npub struct WalPage\n  crc32c: UInt32\n  shard_hash: UInt64\nend\n\npub def seal_record(key: StrView, body: Bytes, k0: UInt64, k1: UInt64) -> WalPage\n  page_crc = checksum.crc32c(body)\n  shard = checksum.siphash24(key.bytes, k0, k1)\n  WalPage.new(crc32c: page_crc, shard_hash: shard)\nend\n\npub def verify_record?(page: WalPage, body: Bytes) -> Bool\n  checksum.crc32c(body) == page.crc32c\nend\n\ndef main -> Int64\n  body = \"TXN|42|TRANSFERENCIA|500\".bytes\n  page = seal_record(\"cta:42\", body, 0x0706050403020100_u64, 0x0F0E0D0C0B0A0908_u64)\n  puts \"CRC-32C=#{page.crc32c} partición=#{page.shard_hash % 16_u64}\"\n  assert verify_record?(page, body)\n  assert checksum.xxhash64(body, 0_u64) != 0_u64\n  0\nend"
        }
      ],
      "snippet": "module StreamingCrc\nno_alloc\n\nimport std.core.checksum\n\ndef main -> Int64\n  # Acumula varios fragmentos usando Crc32 en pila\n  acc = Crc32.new\n  acc.update!(\"1234\".bytes)\n  acc.update!(\"56789\".bytes)\n  streamed = acc.finish\n\n  one_shot = checksum.crc32_ieee(\"123456789\".bytes)\n  assert streamed == one_shot\n  assert streamed == 0xCBF43926_u32\n\n  # Reutiliza el acumulador para la siguiente trama\n  acc.reset!\n  acc.update!(\"cabecera-trama\".bytes)\n  assert acc.finish == checksum.crc32_ieee(\"cabecera-trama\".bytes)\n  0\nend"
    },
    {
      "name": "std.core.mem",
      "domain": "core",
      "sourceFile": "std/core/mem.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Búferes circulares no_alloc, pools fijos, arenas bump, prefetch de caché y unidades de memoria.",
      "summary": "Módulo 100% `no_alloc` de primitivas de memoria determinista con 46 contratos verificados formalmente: búferes circulares en pila (`RingBuf64`, `RingBuf256`, `RingBufI64`), `FixedPool64` O(1) por máscara de bits, `BumpArena256` alineada, `PoolStats`, extensiones de unidades (`.kb`, `.mb`, `.gb`), prefetch/escritura no temporal y borrado seguro en tiempo constante.",
      "why": "El firmware embebido, las tuberías de audio o telemetría en tiempo real y los bucles sin GC no admiten asignaciones dinámicas en heap, latencia impredecible, eliminación por el compilador de borrados de secretos ni contaminación de caché L1.",
      "when": "Importa `std.core.mem` para colas deterministas en pila, pools de ranuras fijas, arenas temporales alineadas, tamaños legibles (`64.kb`, `16.mb`), borrado volátil de claves (`zero_secure_64!`) o prefetching (`prefetch_read`, `stream_copy!`). Elige `std.col.deque` (`Deque[T]`) cuando necesites una cola dinámica en heap.",
      "how": "Declarado `no_alloc` con 46 métodos e invariantes de struct verificados formalmente (`@head < 64 && @len <= 64`, `@offset <= 256`, `@free_slots <= @capacity`). El borrado seguro emplea escrituras volátiles y barrera de compilador para impedir optimizaciones de LLVM `-O3`, mientras `prefetch_*` y `stream_store_*` emiten `PREFETCHT0`/`PRFM` y `MOVNTI`/`STNP`.",
      "types": [
        "GraphNode",
        "PoolStats",
        "RingBuf64",
        "RingBuf256",
        "RingBufI64",
        "FixedPool64",
        "BumpArena256"
      ],
      "functions": [
        "align_down",
        "align_up",
        "align16_up",
        "align_page_up",
        "pad_bytes",
        "kb",
        "mb",
        "gb",
        "aligned?",
        "slab_slots",
        "bump_can_alloc?",
        "pool_next_gen",
        "pool_next_cap",
        "ring_next_idx",
        "ring_tail_idx",
        "ring_free_space",
        "zero_secure_ptr!",
        "zero_secure_64!",
        "zero_secure_256!",
        "fill_64!",
        "copy_64!",
        "ct_eq_64?",
        "ct_eq_bytes?",
        "prefetch_read",
        "prefetch_write",
        "stream_store_u64!",
        "stream_store_u128!",
        "stream_copy!"
      ],
      "typeDocs": {
        "GraphNode": "Nodo ligero de árbol o grafo con etiqueta, peso e índice entero del padre para grafos en arena.",
        "PoolStats": "Instantánea verificada de ocupación (`invariant @free_slots <= @capacity`) con ranuras activas, porcentaje libre y contadores.",
        "RingBuf64": "Búfer circular de 64 bytes en pila verificado formalmente (`invariant @head < 64 && @len <= 64`) para colas UART/bytes sin heap.",
        "RingBuf256": "Búfer circular de 256 bytes en pila verificado formalmente (`invariant @head < 256 && @len <= 256`) para tramas fijas.",
        "RingBufI64": "Búfer circular en pila de 64 elementos `Int64` verificado formalmente para telemetría y ventanas deslizantes.",
        "FixedPool64": "Pool slab O(1) en pila que gestiona 64 ranuras `Int64` mediante una máscara `UInt64` con `clear_secure!` volátil.",
        "BumpArena256": "Asignador bump de 256 bytes alineado a 64 bytes en pila (`invariant @offset <= 256`) con `alloc_aligned!` verificado y `reset_secure!`."
      },
      "fnDocs": {
        "Int64#kb": "Extensión de unidad que convierte una cantidad `Int64` de kibibytes en bytes (`n * 1024`).",
        "Int64#mb": "Extensión de unidad que convierte una cantidad `Int64` de mebibytes en bytes (`n * 1024 * 1024`).",
        "Int64#gb": "Extensión de unidad que convierte una cantidad `Int64` de gibibytes en bytes (`n * 1024^3`).",
        "align_up": "Kernel verificado formalmente que redondea `addr` hacia arriba al múltiplo de la potencia de dos `align`.",
        "align_page_up": "Kernel verificado formalmente que redondea `addr` al siguiente límite de página de 4 KiB.",
        "pad_bytes": "Kernel verificado formalmente que calcula el relleno exacto en bytes para alcanzar el siguiente límite `align`.",
        "RingBuf64#push!": "Inserción verificada formalmente que agrega un byte si hay espacio, devolviendo `false` si está lleno.",
        "RingBuf64#pop_or_zero!": "Extracción verificada que saca el byte más antiguo (o `0_u8` si está vacío) preservando los invariantes.",
        "FixedPool64#alloc!": "Asigna la primera ranura libre en O(1) mediante `ctz` sobre la máscara y guarda `val`, devolviendo `None` si está lleno.",
        "FixedPool64#free!": "Limpia y libera `slot`, devolviendo `false` si está fuera de rango o ya libre.",
        "BumpArena256#alloc_aligned!": "Asignación bump verificada formalmente que devuelve el desplazamiento alineado `Some(off)` o `None` si falta espacio.",
        "BumpArena256#reset_secure!": "Reinicia el puntero de la arena a 0 y borra los 256 bytes con barrera volátil.",
        "zero_secure_64!": "Pone a cero de forma volátil un búfer de 64 bytes en pila para que el compilador no elimine la limpieza.",
        "ct_eq_bytes?": "Comparación de vistas de bytes en tiempo constante sin fugas temporales por salida temprana.",
        "prefetch_read": "Precarga la línea de caché en `ptr` para lectura (`PREFETCHT0/1/2/NTA` en x86_64, `PRFM` en ARM64).",
        "stream_store_u64!": "Escritura no temporal de 64 bits (`MOVNTI`/`STNP`) que evita contaminar cachés L1/L2.",
        "stream_copy!": "Copia grandes regiones DMA o framebuffers mediante escrituras no temporales."
      },
      "examples": [
        {
          "title": "Tubería de Telemetría sin Heap con RingBufI64 y BumpArena256",
          "caption": "Almacena muestras en tiempo real en un búfer circular verificado en pila y reserva bloques alineados en BumpArena256.",
          "code": "module SensorPipeline\nno_alloc\n\nimport std.core.mem\n\ndef main -> Int64\n  # 1. Almacena muestras de ventana deslizante en pila\n  samples = RingBufI64.new\n  assert samples.push!(410)\n  assert samples.push!(425)\n  assert samples.push!(418)\n  assert samples.size == 3_u64\n\n  first = samples.pop_or_zero!\n  assert first == 410 && samples.remaining == 62_u64\n\n  # 2. Asigna regiones temporales alineadas a 16 bytes en BumpArena256\n  arena = BumpArena256.new\n  if off1 = arena.alloc_aligned!(12_u64, 8_u64)\n    assert off1 == 0_u64\n    assert arena.write_byte!(off1, 0xA5_u8)\n  end\n  if off2 = arena.alloc_aligned!(32_u64, 16_u64)\n    assert off2 == 16_u64\n  end\n\n  # Limpia la memoria temporal de forma segura antes de salir\n  _ = arena.reset_secure!\n  assert arena.used == 0_u64\n  0\nend"
        },
        {
          "title": "Gestor Slab FixedPool64 O(1) y Unidades de Presupuesto de Memoria",
          "caption": "Administra identificadores en un pool por máscara sin heap y calcula presupuestos alineados a página con .kb y .mb.",
          "code": "module SlabBudget\n\nimport std.core.mem\n\ndef main -> Int64\n  budget = 64.kb + 2.mb\n  page_aligned = mem.align_page_up(budget.to_u64 + 137_u64)\n  pad = mem.pad_bytes(budget.to_u64 + 137_u64, 4096_u64)\n  puts \"Presupuesto=#{budget} B, alineado=#{page_aligned} B (relleno=#{pad} B)\"\n\n  pool = FixedPool64.new\n  s0 = pool.alloc!(1001) or return 1\n  s1 = pool.alloc!(1002) or return 1\n  assert pool.used_count == 2_u64\n  assert pool.free!(s0)\n\n  stats = PoolStats.from_counts(pool.used_count, pool.capacity, 2_u64, 1_u64)\n  puts \"Pool activo=#{stats.active}/#{stats.capacity} libre=#{stats.free_pct}%\"\n  _ = pool.clear_secure!\n  assert pool.empty?\n  0\nend"
        }
      ],
      "snippet": "module SensorPipeline\nno_alloc\n\nimport std.core.mem\n\ndef main -> Int64\n  # 1. Almacena muestras de ventana deslizante en pila\n  samples = RingBufI64.new\n  assert samples.push!(410)\n  assert samples.push!(425)\n  assert samples.push!(418)\n  assert samples.size == 3_u64\n\n  first = samples.pop_or_zero!\n  assert first == 410 && samples.remaining == 62_u64\n\n  # 2. Asigna regiones temporales alineadas a 16 bytes en BumpArena256\n  arena = BumpArena256.new\n  if off1 = arena.alloc_aligned!(12_u64, 8_u64)\n    assert off1 == 0_u64\n    assert arena.write_byte!(off1, 0xA5_u8)\n  end\n  if off2 = arena.alloc_aligned!(32_u64, 16_u64)\n    assert off2 == 16_u64\n  end\n\n  # Limpia la memoria temporal de forma segura antes de salir\n  _ = arena.reset_secure!\n  assert arena.used == 0_u64\n  0\nend"
    },
    {
      "name": "std.core.mmio",
      "domain": "core",
      "sourceFile": "std/core/mmio.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Registros MMIO volátiles por hardware, campos de bits y alineación verificada.",
      "summary": "Módulo 100% `no_alloc` para controladores y sistemas embebidos que provee registros MMIO volátiles LLVM nativos de 8/16/32/64 bits (`HwMmioReg8`..`HwMmioReg64`), envolturas simulables `MmioReg32`/`MmioReg64` con máscaras de escritura, campos de bits libres de UB, barreras de memoria/compilador y 5 teoremas verificados de alineación y desplazamiento.",
      "why": "Los registros de hardware requieren anchos exactos de lectura/escritura volátil, preservación de bits de solo lectura, alineación estricta y barreras de memoria para que el compilador nunca fusione, reordene ni elimine accesos a periféricos.",
      "when": "Importa `std.core.mmio` al desarrollar firmware bare-metal, drivers PCIe/DMA o simuladores de registros. Usa `HwMmioReg8`/`16`/`32`/`64` para direcciones físicas reales o punteros BAR mapeados con `mmap`, y `MmioReg32`/`MmioReg64` para probar máquinas de estado de registros en el host.",
      "how": "Declarado `no_alloc` sin dependencias en C. `volatile_read_*` y `volatile_write_*` emiten instrucciones nativas LLVM `load volatile` / `store volatile`; las máscaras de escritura preservan bits de solo lectura mediante XOR, y `align_reg32_up`, `align_reg64_up`, `reg32_offset`, `reg64_offset` y `field_high_bit` están verificados formalmente.",
      "types": [
        "MmioReg32",
        "MmioReg64",
        "HwMmioReg8",
        "HwMmioReg16",
        "HwMmioReg32",
        "HwMmioReg64"
      ],
      "functions": [
        "align_reg32_up",
        "align_reg64_up",
        "reg32_offset",
        "reg64_offset",
        "field_high_bit",
        "field_valid_u32?",
        "field_valid_u64?",
        "bit_valid_u32?",
        "bit_valid_u64?",
        "aligned_u16?",
        "aligned_u32?",
        "aligned_u64?",
        "reg_offset_valid?",
        "mask32",
        "extract32",
        "insert32",
        "set_bits32",
        "clear_bits32",
        "toggle_bits32",
        "test_bit32?",
        "mask64",
        "extract64",
        "insert64",
        "set_bits64",
        "clear_bits64",
        "toggle_bits64",
        "test_bit64?",
        "volatile_read_u8",
        "volatile_read_u16",
        "volatile_read_u32",
        "volatile_read_u64",
        "volatile_read_u8_ptr",
        "volatile_read_u16_ptr",
        "volatile_read_u32_ptr",
        "volatile_read_u64_ptr",
        "volatile_write_u8",
        "volatile_write_u16",
        "volatile_write_u32",
        "volatile_write_u64",
        "volatile_write_u8_ptr",
        "volatile_write_u16_ptr",
        "volatile_write_u32_ptr",
        "volatile_write_u64_ptr",
        "memory_barrier",
        "compiler_barrier"
      ],
      "typeDocs": {
        "MmioReg32": "Abstracción de registro MMIO de 32 bits con valor sombra, máscara de escritura, campos de bits y acceso opcional `read_hw`/`write_hw!`.",
        "MmioReg64": "Abstracción de registro MMIO de 64 bits con valor sombra, máscara de escritura, campos de bits y acceso opcional `read_hw`/`write_hw!`.",
        "HwMmioReg8": "Registro hardware volátil LLVM directo de 8 bits por dirección física o `RawPtr` con máscara de escritura.",
        "HwMmioReg16": "Registro hardware volátil LLVM directo de 16 bits por dirección física o `RawPtr` con alineación y máscara.",
        "HwMmioReg32": "Registro hardware volátil LLVM directo de 32 bits con escrituras enmascaradas, campos de bits y conmutación de bits.",
        "HwMmioReg64": "Registro hardware volátil LLVM directo de 64 bits con escrituras enmascaradas, campos de bits y operaciones por bit."
      },
      "fnDocs": {
        "align_reg32_up": "Teorema verificado formalmente que redondea una dirección al siguiente límite de registro de 32 bits (4 bytes).",
        "align_reg64_up": "Teorema verificado formalmente que redondea una dirección al siguiente límite de registro de 64 bits (8 bytes).",
        "reg32_offset": "Cálculo verificado formalmente de `base + index * 4` para un arreglo de registros de 32 bits.",
        "reg64_offset": "Cálculo verificado formalmente de `base + index * 8` para un arreglo de registros de 64 bits.",
        "field_high_bit": "Cálculo verificado formalmente del bit más alto inclusivo `lsb + width - 1`.",
        "mask32": "Construye una máscara de 32 bits de ancho `width` a partir de `lsb` sin desplazamientos indefinidos.",
        "extract32": "Extrae un campo de bits sin signo `(lsb, width)` desde una palabra de registro de 32 bits.",
        "insert32": "Inserta `val` en el campo `(lsb, width)` de una palabra de 32 bits preservando los demás bits.",
        "clear_bits32": "Limpia los bits indicados por `mask` en una palabra de 32 bits usando enmascarado XOR.",
        "volatile_read_u32": "Emite una lectura volátil LLVM nativa de 32 bits desde la dirección `addr`.",
        "volatile_write_u32": "Emite una escritura volátil LLVM nativa de 32 bits de `val` en la dirección `addr`.",
        "memory_barrier": "Emite una barrera completa de memoria en hardware ordenando accesos MMIO previos y posteriores.",
        "compiler_barrier": "Impide que el compilador reordene instrucciones a través de la barrera sin emitir fence de CPU.",
        "MmioReg32#with_mask": "Crea una envoltura de registro de 32 bits aplicando `write_mask` para proteger bits de solo lectura.",
        "MmioReg32#write_field!": "Modifica únicamente el campo `(lsb, width)` sujeto a la `write_mask` del registro.",
        "HwMmioReg32#from_ptr": "Vincula un registro hardware volátil directo de 32 bits a un `RawPtr` mapeado (por ejemplo un BAR PCIe)."
      },
      "examples": [
        {
          "title": "Lógica de Controlador UART con Máscaras de Escritura",
          "caption": "Modela y prueba un registro de control UART de 32 bits donde los bits superiores son de solo lectura y los campos configuran baudios.",
          "code": "module UartDriver\nno_alloc\n\nimport std.core.mmio\n\nconst UART_BASE: UInt64 = 0x4000C000_u64\nconst UART_CTRL_WRITABLE: UInt32 = 0x0000FFFF_u32 # los 16 bits altos son estado RO\n\ndef main -> Int64\n  ctrl_addr = mmio.reg32_offset(UART_BASE, 2_u64)\n  assert mmio.aligned_u32?(ctrl_addr)\n\n  # El valor de reinicio activa el bit 16 (TX_READY) en la mitad de solo lectura\n  ctrl = MmioReg32.with_mask(ctrl_addr, 0x00010000_u32, UART_CTRL_WRITABLE)\n\n  # Configura divisor de baudios (bits 0..7) = 115 y habilita RX/TX (bits 8..9)\n  ctrl.write_field!(0_u32, 8_u32, 115_u32)\n  ctrl.set_bits!(0x0300_u32)\n\n  # El bit 16 de solo lectura queda protegido automáticamente\n  assert ctrl.test_bit?(16_u32)\n  assert ctrl.read_field(0_u32, 8_u32) == 115_u32\n  assert ctrl.test_bit?(8_u32) && ctrl.test_bit?(9_u32)\n  0\nend"
        },
        {
          "title": "Acceso Volátil sobre Memoria Mapeada y Campos de Bits",
          "caption": "Usa HwMmioReg32.from_ptr sobre una palabra en pila con memory_barrier para comprobar lectura-modificación-escritura volátil.",
          "code": "module VolatileMmioDemo\nno_alloc\n\nimport std.core.mmio\n\ndef main -> Int64\n  # Palabra de 32 bits que simula un registro mapeado en memoria\n  reg_storage: UInt32 = 0x00000000_u32\n  reg = HwMmioReg32.from_ptr_masked(Mem.addr_of(mut reg_storage), 0x00FFFFFF_u32)\n\n  # Escribe modo=5 en bits [4..6] y activa bit IRQ 0 con RMW volátil\n  reg.write_field!(4_u32, 3_u32, 5_u32)\n  reg.set_bits!(1_u32)\n  mmio.memory_barrier\n\n  assert reg.read_field(4_u32, 3_u32) == 5_u32\n  assert reg.test_bit?(0_u32)\n\n  # Manipulación sin estado sobre una captura del registro\n  snap = reg.read\n  updated = mmio.insert32(snap, 8_u32, 4_u32, 9_u32)\n  assert mmio.extract32(updated, 8_u32, 4_u32) == 9_u32\n  0\nend"
        }
      ],
      "snippet": "module UartDriver\nno_alloc\n\nimport std.core.mmio\n\nconst UART_BASE: UInt64 = 0x4000C000_u64\nconst UART_CTRL_WRITABLE: UInt32 = 0x0000FFFF_u32 # los 16 bits altos son estado RO\n\ndef main -> Int64\n  ctrl_addr = mmio.reg32_offset(UART_BASE, 2_u64)\n  assert mmio.aligned_u32?(ctrl_addr)\n\n  # El valor de reinicio activa el bit 16 (TX_READY) en la mitad de solo lectura\n  ctrl = MmioReg32.with_mask(ctrl_addr, 0x00010000_u32, UART_CTRL_WRITABLE)\n\n  # Configura divisor de baudios (bits 0..7) = 115 y habilita RX/TX (bits 8..9)\n  ctrl.write_field!(0_u32, 8_u32, 115_u32)\n  ctrl.set_bits!(0x0300_u32)\n\n  # El bit 16 de solo lectura queda protegido automáticamente\n  assert ctrl.test_bit?(16_u32)\n  assert ctrl.read_field(0_u32, 8_u32) == 115_u32\n  assert ctrl.test_bit?(8_u32) && ctrl.test_bit?(9_u32)\n  0\nend"
    },
    {
      "name": "std.core.simd",
      "domain": "core",
      "sourceFile": "std/core/simd.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Vectores SIMD portables no_alloc, búsqueda de bytes AVX2/NEON y producto punto int8 cuantizado.",
      "summary": "Kit SIMD portable 100% `no_alloc` con vectores alineados a 32/16 bytes (`Vec4f64`, `Vec4f32`, `Vec4i32`, `Vec16u8`), escaneo vectorial de bytes (`find_byte`, `eq_byte_mask16`), producto punto cuantizado `dot_i8x16` y 5 teoremas verificados formalmente de partición y acotamiento de carriles.",
      "why": "Los filtros de imagen, DSP de audio, parsers de texto y kernels de ML cuantizado obtienen aceleraciones de 4x-16x con SIMD, pero programar intrínsecos SSE/AVX2/NEON a mano fragmenta el código por arquitectura.",
      "when": "Importa `std.core.simd` para matemática vectorial paralela portable, búsqueda rápida de bytes estilo `memchr` (`find_byte`), mezcla saturada de píxeles (`Vec16u8#saturating_add`) o productos punto int8 (`dot_i8x16`). Para matrices completas o FFT usa `std.math.linalg`; para GPU usa `std.gpu` / `std.ml`.",
      "how": "Declarado `no_alloc`. Las estructuras compilan a IR vectorial nativo de LLVM (`<4 x double>`, `<4 x float>`, `<4 x i32>`, `<16 x i8>`) en x86_64 (SSE/AVX2/FMA/SSSE3), ARM64 (NEON/SDOT) y WASM SIMD; `find_byte` usa `dispatch cpu` para elegir AVX2 de 32 bytes o SSE/NEON de 16 bytes, y `lane_clamp`/`chunks4`/`chunks16` están verificados formalmente.",
      "types": [
        "Vec4f64",
        "Vec4f32",
        "Vec4i32",
        "Vec16u8"
      ],
      "functions": [
        "lane_clamp",
        "align4_down",
        "align16_down",
        "chunks4",
        "chunks16",
        "eq_byte_mask16",
        "find_byte",
        "dot_i8x16"
      ],
      "typeDocs": {
        "Vec4f64": "Vector SIMD de 4 carriles `Float64` alineado a 32 bytes con FMA, producto punto, suma horizontal, min/max, clamp y abs.",
        "Vec4f32": "Vector SIMD de 4 carriles `Float32` alineado a 16 bytes con FMA, producto punto, suma horizontal y escalado.",
        "Vec4i32": "Vector SIMD de 4 carriles `Int32` alineado a 16 bytes con suma/resta/multiplicación por carril, suma horizontal y producto punto.",
        "Vec16u8": "Vector SIMD de 16 carriles `UInt8` alineado a 16 bytes con aritmética saturada, máscaras de igualdad, `shuffle` y suma de diferencias absolutas (`sad`)."
      },
      "fnDocs": {
        "Vec4f64#from4": "Construye un vector SIMD de 4 carriles `Float64` a partir de cuatro escalares.",
        "Vec4f64#fma": "Calcula multiplicación-suma fusionada `self * b + c` en los 4 carriles `Float64` con un solo redondeo.",
        "Vec4f64#dot": "Calcula el producto interno de 4 carriles entre dos vectores `Vec4f64`.",
        "Vec4f64#clamp": "Acota los 4 carriles `Float64` al rango `[lo, hi]` mediante min/max SIMD.",
        "Vec4f32#fma": "Calcula multiplicación-suma fusionada `self * b + c` en 4 carriles `Float32`.",
        "Vec4i32#dot": "Calcula el producto punto entero con signo de 4 carriles devolviendo `Int32`.",
        "Vec16u8#from_bytes": "Carga 16 bytes desde `data` a partir de `offset` en un `Vec16u8` (rellenando con ceros al final).",
        "Vec16u8#saturating_add": "Suma 16 bytes sin signo saturando en 255 (ideal para brillo y mezcla de píxeles).",
        "Vec16u8#saturating_sub": "Resta 16 bytes sin signo saturando en 0.",
        "Vec16u8#eq_mask": "Compara 16 bytes carril a carril y devuelve una máscara de igualdad de 16 bits.",
        "Vec16u8#shuffle": "Permuta 16 carriles de bytes según `indices` usando `PSHUFB` (x86_64) o `TBL` (ARM64).",
        "Vec16u8#sad": "Calcula la suma de diferencias absolutas en 16 bytes para coincidencia de bloques de imagen o video.",
        "find_byte": "Búsqueda SIMD de bytes (32B AVX2 / 16B SSE-NEON) que devuelve el primer índice de `needle` o `-1`.",
        "eq_byte_mask16": "Compara un vector nativo `u8x16` contra `needle` devolviendo una máscara de 16 bits.",
        "dot_i8x16": "Calcula el producto punto cuantizado de 16 carriles `Int8` acumulando en `Int32` (`SDOT`/`VPMADDUBSW`).",
        "chunks16": "Cálculo verificado formalmente de cuántos bloques completos de 16 bytes caben en `len`.",
        "align4_down": "Alineación verificada formalmente que redondea una longitud de bucle hacia abajo a múltiplo de 4."
      },
      "examples": [
        {
          "title": "Filtro Vectorial FMA con Vec4f64 y Partición Verificada",
          "caption": "Mezcla señales de 4 canales con multiplicación-suma fusionada, acotado y producto punto sin asignar memoria en heap.",
          "code": "module SimdDsp\nno_alloc\n\nimport std.core.simd\n\npub def mix_and_energy(dry: Vec4f64, wet: Vec4f64, gain: Float64) -> Float64\n  g = Vec4f64.splat(gain)\n  # Multiplicación-suma fusionada: wet * gain + dry, acotado a [-1.0, 1.0]\n  mixed = wet.fma(g, dry).clamp(-1.0, 1.0)\n  mixed.dot(mixed)\nend\n\ndef main -> Int64\n  dry = Vec4f64.from4(0.25, -0.5, 0.75, 0.1)\n  wet = Vec4f64.from4(0.5, 0.25, 0.5, 0.4)\n  energy = mix_and_energy(dry, wet, 0.5)\n  assert energy > 1.0 && energy < 2.0\n\n  # Divide un búfer de 103 elementos en bloques de 4 carriles + cola escalar\n  vec_len = simd.align4_down(103_u64)\n  assert vec_len == 100_u64 && simd.chunks4(103_u64) == 25_u64\n  0\nend"
        },
        {
          "title": "Escaneo SIMD de Delimitadores, Brillo Saturado y Producto Punto Int8",
          "caption": "Localiza saltos de línea HTTP con find_byte, aclara 16 píxeles sin desbordar con Vec16u8 y ejecuta dot_i8x16.",
          "code": "module SimdBytesAndMl\nno_alloc\n\nimport std.core.simd\n\ndef main -> Int64\n  # 1. Búsqueda rápida AVX2/NEON de salto de línea (0x0A)\n  req = \"GET /v1/health HTTP/1.1\nHost: api.local\n\".bytes\n  nl = simd.find_byte(req, 10_u8)\n  assert nl == 23\n\n  # 2. Aumento de brillo saturado en 16 píxeles (acota en 255 sin envolver)\n  pixels = Vec16u8.splat(240_u8)\n  boost = Vec16u8.splat(30_u8)\n  bright = pixels.saturating_add(boost)\n  assert bright.get(0_u64) == 255_u8\n  assert pixels.sad(bright) == 240_u64 # 16 carriles * |255 - 240|\n\n  # 3. Producto punto cuantizado int8 (16 carriles -> Int32)\n  weights = i8x16.splat(3_i8)\n  acts = i8x16.splat(4_i8)\n  assert simd.dot_i8x16(weights, acts) == 192_i32\n  0\nend"
        }
      ],
      "snippet": "module SimdDsp\nno_alloc\n\nimport std.core.simd\n\npub def mix_and_energy(dry: Vec4f64, wet: Vec4f64, gain: Float64) -> Float64\n  g = Vec4f64.splat(gain)\n  # Multiplicación-suma fusionada: wet * gain + dry, acotado a [-1.0, 1.0]\n  mixed = wet.fma(g, dry).clamp(-1.0, 1.0)\n  mixed.dot(mixed)\nend\n\ndef main -> Int64\n  dry = Vec4f64.from4(0.25, -0.5, 0.75, 0.1)\n  wet = Vec4f64.from4(0.5, 0.25, 0.5, 0.4)\n  energy = mix_and_energy(dry, wet, 0.5)\n  assert energy > 1.0 && energy < 2.0\n\n  # Divide un búfer de 103 elementos en bloques de 4 carriles + cola escalar\n  vec_len = simd.align4_down(103_u64)\n  assert vec_len == 100_u64 && simd.chunks4(103_u64) == 25_u64\n  0\nend"
    },
    {
      "name": "std.col.iter",
      "domain": "col",
      "sourceFile": "std/col/iter.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Traits Iterator y Enumerable con métodos yield sin GC y adaptadores perezosos.",
      "summary": "Define los dos pilares de iteración en Demantoid—`Iterator[T]` (`next!`) y `Enumerable[T]` (19 métodos por defecto sin GC basados en `yield` en línea)—junto con iteradores concretos (`RangeIter`, `ArrayIter[T]`) y adaptadores perezosos (`TakeIter`, `DropIter`, `StepByIter`, `ZipIter`, `EnumerateIter`).",
      "why": "Cada colección no debería reimplementar `map`, `select`, `reduce`, `find`, `any?` o `min_by`, ni componer paginación o emparejamiento debería forzar arreglos intermedios en heap.",
      "when": "Importa `std.col.iter` para implementar `Enumerable[T]` en tus propios tipos (basta definir `each`), encadenar iteradores perezosos sin materializar copias intermedias o crear cursores `RangeIter` y `ArrayIter[T]`. Para utilidades directas sobre arreglos, `std.col.array` suele ser más conciso.",
      "how": "Todos los métodos por defecto de `Enumerable[T]` compilan mediante bloques `yield` monomorfizados en línea sin clausuras en heap ni GC. Los adaptadores perezosos almacenan solo iteradores por valor y contadores en pila, respaldados por 2 kernels verificados formalmente (`iter_remaining`, `iter_step_count`).",
      "types": [
        "Iterator",
        "Enumerable",
        "RangeIter",
        "ArrayIter",
        "TakeIter",
        "DropIter",
        "StepByIter",
        "ZipIter",
        "EnumerateIter"
      ],
      "functions": [
        "iter_remaining",
        "iter_step_count",
        "range_iter",
        "range_iter_step",
        "array_iter",
        "take_iter",
        "drop_iter",
        "step_by_iter",
        "zip_iter",
        "enumerate_iter",
        "count_range"
      ],
      "typeDocs": {
        "Iterator": "Trait de iteración bajo demanda que avanza un elemento por llamada con `next! -> Option[T]`.",
        "Enumerable": "Trait de iteración interna estilo Ruby que solo exige `each` y aporta 19 métodos por defecto sin GC (`map`, `select`, `reject`, `reduce`, `find`, `any?`, `all?`, `min_by`, `max_by`, etc.).",
        "RangeIter": "Iterador perezoso de secuencias enteras con paso que implementa `Iterator[Int64]` y `Enumerable[Int64]`.",
        "ArrayIter": "Iterador indexado sobre `Array[T]` con `peek`, `remaining`, `reset!` y constructores de adaptadores perezosos.",
        "TakeIter": "Adaptador perezoso sin asignaciones que produce como máximo `n` elementos de un `Iterator[T]` interno.",
        "DropIter": "Adaptador perezoso sin asignaciones que omite los primeros `n` elementos antes de emitir.",
        "StepByIter": "Adaptador perezoso sin asignaciones que toma uno de cada `step` elementos.",
        "ZipIter": "Adaptador perezoso sin asignaciones que empareja elementos `(A, B)` de dos iteradores hasta que uno termine.",
        "EnumerateIter": "Adaptador perezoso sin asignaciones que produce tuplas `(índice, elemento)` desde 0."
      },
      "fnDocs": {
        "Iterator#next!": "Avanza el iterador y devuelve `Some(item)`, o `None` cuando se agota.",
        "Enumerable#each": "Método requerido de iteración interna que cede cada elemento al bloque llamador.",
        "Enumerable#map": "Transforma cada elemento mediante un bloque `yield` y recolecta los resultados en `Array[U]`.",
        "Enumerable#select": "Recolecta los elementos para los cuales el predicado `yield` devuelve `true`.",
        "Enumerable#reject": "Recolecta los elementos para los cuales el predicado `yield` devuelve `false`.",
        "Enumerable#reduce": "Pliega todos los elementos en un acumulador partiendo de `init`.",
        "Enumerable#find": "Devuelve el primer elemento que cumple el predicado `yield` como `Option[T]`.",
        "Enumerable#any?": "Evalúa en cortocircuito y devuelve `true` si algún elemento satisface el predicado.",
        "Enumerable#all?": "Evalúa en cortocircuito y devuelve `true` si todos los elementos satisfacen el predicado.",
        "Enumerable#min_by": "Devuelve el elemento que minimiza la clave `Comparable` devuelta por el bloque `yield`.",
        "Enumerable#max_by": "Devuelve el elemento que maximiza la clave `Comparable` devuelta por el bloque `yield`.",
        "range_iter": "Construye un `RangeIter` semiabierto desde `start` hasta `stop` con paso 1.",
        "range_iter_step": "Construye un `RangeIter` con paso positivo o negativo explícito.",
        "array_iter": "Envuelve un `Array[T]` en un cursor `ArrayIter[T]`.",
        "take_iter": "Envuelve cualquier `Iterator[T]` en un `TakeIter` perezoso limitado a `n` elementos.",
        "drop_iter": "Envuelve cualquier `Iterator[T]` en un `DropIter` perezoso que omite los primeros `n` elementos.",
        "zip_iter": "Empareja dos iteradores en un `ZipIter` perezoso que produce tuplas `(A, B)`.",
        "enumerate_iter": "Envuelve un iterador en un `EnumerateIter` perezoso que produce pares `(Int64, T)`.",
        "iter_remaining": "Kernel total verificado formalmente que calcula los elementos restantes `max(0, len - pos)`.",
        "iter_step_count": "Kernel total verificado formalmente que calcula cuántos elementos produce un iterador con paso."
      },
      "examples": [
        {
          "title": "Paginación Perezosa y Emparejamiento sin Arreglos Intermedios",
          "caption": "Encadena drop_iter, take_iter, zip_iter y Enumerable#reduce para procesar series métricas paginadas de forma perezosa.",
          "code": "module LazyPipeline\n\nimport std.prelude\nimport std.col.iter\n\ndef main -> Int64\n  # Procesa perezosamente la página 2 (omite 5, toma 4) emparejada con pesos\n  timestamps = iter.range_iter_step(100, 200, 2)\n  page = iter.take_iter(iter.drop_iter(timestamps, 5), 4)\n  weights = iter.array_iter([10, 20, 30, 40, 50])\n\n  paired = iter.zip_iter(page, weights)\n  weighted_sum = paired.reduce(0) do |acc, pair|\n    (ts, w) = pair\n    acc + ts * w\n  end\n\n  puts \"Suma ponderada de página: #{weighted_sum}\"\n  assert weighted_sum > 0\n  0\nend"
        },
        {
          "title": "Implementar Enumerable[T] en un Struct Propio",
          "caption": "Implementa solo `each` en una secuencia Fibonacci personalizada para obtener map, select, find y reduce automáticamente.",
          "code": "module CustomEnumerable\n\nimport std.prelude\nimport std.col.iter\n\npub struct FibLimit\n  limit: Int64\nend\n\nimpl Enumerable[Int64] for FibLimit\n  pub def each\n    a = 0\n    b = 1\n    while a <= @limit\n      yield a\n      nxt = a + b\n      a = b\n      b = nxt\n    end\n  end\nend\n\ndef main -> Int64\n  fibs = FibLimit.new(limit: 100)\n  evens = fibs.select do |x| x % 2 == 0 end\n  sum_evens = fibs.reduce(0) do |acc, x|\n    if x % 2 == 0 then acc + x else acc end\n  end\n  first_big = fibs.find do |x| x > 50 end\n\n  puts \"Fibs pares <= 100: cantidad=#{evens.size}, suma=#{sum_evens}\"\n  assert sum_evens == 44\n  assert (first_big ?? 0) == 55\n  0\nend"
        }
      ],
      "snippet": "module LazyPipeline\n\nimport std.prelude\nimport std.col.iter\n\ndef main -> Int64\n  # Procesa perezosamente la página 2 (omite 5, toma 4) emparejada con pesos\n  timestamps = iter.range_iter_step(100, 200, 2)\n  page = iter.take_iter(iter.drop_iter(timestamps, 5), 4)\n  weights = iter.array_iter([10, 20, 30, 40, 50])\n\n  paired = iter.zip_iter(page, weights)\n  weighted_sum = paired.reduce(0) do |acc, pair|\n    (ts, w) = pair\n    acc + ts * w\n  end\n\n  puts \"Suma ponderada de página: #{weighted_sum}\"\n  assert weighted_sum > 0\n  0\nend"
    },
    {
      "name": "std.col.map",
      "domain": "col",
      "sourceFile": "std/col/map.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Tabla hash genérica Map[K, V] de direccionamiento abierto con tally y group_by.",
      "summary": "Proporciona la tabla hash genérica monomorfizada `Map[K: Hashable + Equatable, V]`, su iterador `MapIter[K, V]`, 4 kernels verificados formalmente de capacidad y sondeo abierto, y las utilidades funcionales `tally` y `group_by`.",
      "why": "El indexado clave-valor, el conteo de frecuencias y el agrupamiento por cubetas son ubicuos en aplicaciones y compiladores, y requieren direccionamiento abierto amigable con caché y propiedad sin GC.",
      "when": "Importa `std.col.map` para diccionarios asociativos generales, histogramas de frecuencia (`tally`) o particiones agrupadas (`group_by`). Usa `std.col.deque` (`LruCache[K, V]`) si necesitas capacidad acotada con expulsión LRU automática, o `std.col.set` cuando solo almacenes claves.",
      "how": "Usa direccionamiento abierto con sondeo lineal en capacidades potencia de dos, lápidas de borrado (`0 = Vacío`, `1 = Ocupado`, `2 = Lápida`) y rehash automático al superar el 70% de carga (`map_max_load`). Implementa `Enumerable[(K, V)]` para bucles `for (k, v) in m` y soporta búsquedas heterogéneas sin copias con `StrView` sobre `Map[String, V]`.",
      "types": [
        "Map",
        "MapIter"
      ],
      "functions": [
        "map_next_cap",
        "map_probe_slot",
        "map_max_load",
        "map_probe_advance",
        "tally",
        "group_by"
      ],
      "typeDocs": {
        "Map": "Tabla hash monomorfizada de direccionamiento abierto `Map[K: Hashable + Equatable, V]` con acceso O(1) amortizado y soporte `Enumerable[(K, V)]`.",
        "MapIter": "Iterador sobre una instantánea de pares clave-valor que implementa `Iterator[(K, V)]` y `Enumerable[(K, V)]`."
      },
      "fnDocs": {
        "Map#with_capacity": "Preasigna un `Map[K, V]` dimensionado para al menos `n` entradas antes de rehashear.",
        "Map#new": "Crea un `Map[K, V]` vacío con capacidad inicial por defecto.",
        "Map#set!": "Inserta o sobrescribe el valor asociado a `k`, rehasheando automáticamente si la carga supera el 70%.",
        "Map#get": "Busca `k` y devuelve `Some(v)` si existe o `None` en caso contrario.",
        "Map#get_or": "Devuelve el valor almacenado para `k`, o `fallback` si la clave no está presente.",
        "Map#has?": "Devuelve `true` si la clave `k` existe actualmente en el mapa.",
        "Map#delete!": "Elimina `k` marcando una lápida y devuelve el valor anterior como `Option[V]`.",
        "Map#keys": "Recolecta todas las claves activas en un nuevo `Array[K]`.",
        "Map#values": "Recolecta todos los valores activos en un nuevo `Array[V]`.",
        "Map#size": "Devuelve el número de entradas clave-valor activas.",
        "Map#clear!": "Elimina todas las entradas conservando el búfer interno.",
        "Map#iter": "Devuelve un `MapIter[K, V]` sobre los pares `(K, V)` actuales.",
        "tally": "Cuenta frecuencias de elementos en `items`, devolviendo `Map[K, Int64]`.",
        "group_by": "Agrupa los elementos de `items` en `Map[K, Array[T]]` según la clave devuelta por el bloque `yield`.",
        "map_next_cap": "Kernel verificado formalmente de crecimiento que garantiza nueva capacidad par `> cap`.",
        "map_probe_slot": "Cálculo verificado formalmente del índice de sondeo envolvente sin desbordamiento."
      },
      "examples": [
        {
          "title": "Análisis de Frecuencias y Agrupamiento con tally y group_by",
          "caption": "Cuenta códigos de estado HTTP con map.tally y agrupa rutas por clase de estado con map.group_by.",
          "code": "module LogAggregator\n\nimport std.prelude\nimport std.col.map\n\npub struct RequestLog\n  path: String\n  status: Int64\nend\n\ndef main -> Int64\n  codes = [200, 200, 404, 500, 200, 404, 201]\n  counts = map.tally(codes)\n  puts \"Total 200 OK: #{counts.get_or(200, 0)}\"\n  assert counts.get_or(404, 0) == 2\n\n  logs = [\n    RequestLog.new(path: \"/health\", status: 200),\n    RequestLog.new(path: \"/orders\", status: 201),\n    RequestLog.new(path: \"/missing\", status: 404),\n    RequestLog.new(path: \"/pay\", status: 500)\n  ]\n  # Agrupa registros por centena de estado (2xx, 4xx, 5xx)\n  by_class = map.group_by(logs) do |r| r.status / 100 end\n\n  for (cls, entries) in by_class\n    puts \"#{cls}xx -> #{entries.size} solicitud(es)\"\n  end\n  if Some(ok_entries) = by_class.get(2) then assert ok_entries.size == 2_u64 else assert false end\n  0\nend"
        },
        {
          "title": "Tabla de Configuración Preasignada con Borrado Seguro",
          "caption": "Construye un mapa predimensionado, consulta valores por defecto con get_or, elimina claves obsoletas e itera pares.",
          "code": "module EnvConfig\n\nimport std.prelude\nimport std.col.map\n\ndef main -> Int64\n  cfg = Map[String, Int64].with_capacity(32)\n  cfg.set!(\"max_conns\", 256)\n  cfg.set!(\"timeout_ms\", 5000)\n  cfg.set!(\"retries\", 3)\n\n  retries = cfg.get_or(\"retries\", 1)\n  workers = cfg.get_or(\"workers\", 8)\n  assert retries == 3 && workers == 8\n\n  if removed = cfg.delete!(\"retries\")\n    puts \"Clave obsoleta eliminada: retries=#{removed}\"\n  end\n  assert !cfg.has?(\"retries\") && cfg.size == 2\n\n  for (k, v) in cfg\n    puts \"  #{k} = #{v}\"\n  end\n  0\nend"
        }
      ],
      "snippet": "module LogAggregator\n\nimport std.prelude\nimport std.col.map\n\npub struct RequestLog\n  path: String\n  status: Int64\nend\n\ndef main -> Int64\n  codes = [200, 200, 404, 500, 200, 404, 201]\n  counts = map.tally(codes)\n  puts \"Total 200 OK: #{counts.get_or(200, 0)}\"\n  assert counts.get_or(404, 0) == 2\n\n  logs = [\n    RequestLog.new(path: \"/health\", status: 200),\n    RequestLog.new(path: \"/orders\", status: 201),\n    RequestLog.new(path: \"/missing\", status: 404),\n    RequestLog.new(path: \"/pay\", status: 500)\n  ]\n  # Agrupa registros por centena de estado (2xx, 4xx, 5xx)\n  by_class = map.group_by(logs) do |r| r.status / 100 end\n\n  for (cls, entries) in by_class\n    puts \"#{cls}xx -> #{entries.size} solicitud(es)\"\n  end\n  if Some(ok_entries) = by_class.get(2) then assert ok_entries.size == 2_u64 else assert false end\n  0\nend"
    },
    {
      "name": "std.col.set",
      "domain": "col",
      "sourceFile": "std/col/set.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Conjunto hash genérico Set[T] con pertenencia O(1) y álgebra de conjuntos completa.",
      "summary": "Proporciona un conjunto hash genérico monomorfizado `Set[T: Hashable + Equatable]` con pertenencia, inserción y borrado O(1) amortizado, álgebra completa (`union`, `intersection`, `difference`, `subset?`, `disjoint?`), `SetIter[T]`, `Enumerable[T]` y 3 kernels verificados formalmente.",
      "why": "Deduplicar eventos, validar permisos RBAC, rastrear nodos visitados en grafos y calcular diferencias entre etiquetas resulta mucho más claro y rápido con una API de conjuntos que simulándola con `Map[T, Bool]`.",
      "when": "Importa `std.col.set` para claves arbitrarias `Hashable + Equatable` como cadenas, identificadores o structs. Para enteros densos no negativos, prefiere `BitSet64`/`BitSet256` (`std.core.bits`) o `BitVec` (`std.col.deque`) para menor consumo de memoria y mayor velocidad.",
      "how": "Emplea direccionamiento abierto con sondeo lineal en potencias de dos, lápidas y rehash automático regido por 3 kernels verificados formalmente (`set_next_cap`, `set_max_load`, `set_probe_advance`). Implementa `Enumerable[T]` para bucles `for x in set`, `.select` y `.reduce` sin GC.",
      "types": [
        "Set",
        "SetIter"
      ],
      "functions": [
        "set_next_cap",
        "set_max_load",
        "set_probe_advance"
      ],
      "typeDocs": {
        "Set": "Conjunto hash genérico de direccionamiento abierto `Set[T: Hashable + Equatable]` con acceso O(1) amortizado, álgebra de conjuntos y `Enumerable[T]`.",
        "SetIter": "Iterador sobre una instantánea de los elementos del conjunto que implementa `Iterator[T]` y `Enumerable[T]`."
      },
      "fnDocs": {
        "Set#with_capacity": "Preasigna un `Set[T]` con espacio para al menos `n` elementos antes de rehashear.",
        "Set#new": "Crea un `Set[T]` vacío con capacidad inicial por defecto.",
        "Set#add!": "Inserta `v` en el conjunto y devuelve `true` si es nuevo o `false` si ya existía.",
        "Set#remove!": "Elimina `v` del conjunto y devuelve `true` si estaba presente.",
        "Set#has?": "Devuelve `true` si `v` pertenece al conjunto en tiempo O(1) amortizado.",
        "Set#size": "Devuelve el número de elementos únicos almacenados.",
        "Set#empty?": "Devuelve `true` cuando el conjunto no contiene elementos.",
        "Set#to_array": "Materializa todos los elementos del conjunto en un nuevo `Array[T]`.",
        "Set#clear!": "Vacía el conjunto conservando el búfer subyacente.",
        "Set#union": "Devuelve un nuevo `Set[T]` con los elementos presentes en `self` o en `other`.",
        "Set#intersection": "Devuelve un nuevo `Set[T]` con los elementos comunes a `self` y `other`.",
        "Set#difference": "Devuelve un nuevo `Set[T]` con los elementos de `self` ausentes en `other`.",
        "Set#subset?": "Devuelve `true` si todos los elementos de `self` también pertenecen a `other`.",
        "Set#disjoint?": "Devuelve `true` si `self` y `other` no comparten ningún elemento.",
        "set_next_cap": "Kernel verificado formalmente que asegura crecimiento par estrictamente mayor a `cap`.",
        "set_probe_advance": "Paso de sondeo lineal verificado formalmente dentro de `0...cap`."
      },
      "examples": [
        {
          "title": "Validación de Permisos RBAC y Diferencias de Roles",
          "caption": "Verifica permisos requeridos con subset?, detecta ámbitos prohibidos con disjoint? y calcula nuevos permisos con difference.",
          "code": "module RbacPolicy\n\nimport std.prelude\nimport std.col.set\n\ndef make_set(items: Array[String]) -> Set[String]\n  s = Set[String].with_capacity(items.size.to_int)\n  for item in items\n    _ = s.add!(item)\n  end\n  s\nend\n\ndef main -> Int64\n  user_perms = make_set([\"read:orders\", \"write:orders\", \"read:profile\"])\n  required   = make_set([\"read:orders\", \"write:orders\"])\n  admin_only = make_set([\"delete:tenant\", \"rotate:keys\"])\n\n  assert required.subset?(user_perms)\n  assert user_perms.disjoint?(admin_only)\n\n  # Calcula qué permisos agregaría una actualización de rol\n  target_role = user_perms.union(make_set([\"export:csv\", \"read:audit\"]))\n  added = target_role.difference(user_perms)\n  puts \"Nuevos permisos otorgados: #{added.size}\"\n  assert added.has?(\"export:csv\") && added.size == 2\n  0\nend"
        },
        {
          "title": "Deduplicación en Flujo en Una Sola Pasada",
          "caption": "Aprovecha el booleano devuelto por Set#add! para emitir únicamente la primera aparición de cada evento.",
          "code": "module EventDedup\n\nimport std.prelude\nimport std.col.set\n\ndef main -> Int64\n  incoming = [101, 204, 101, 309, 204, 412, 309]\n  seen = Set[Int64].with_capacity(incoming.size.to_int)\n  unique = Array[Int64].new\n\n  for id in incoming\n    # add! devuelve true solo la primera vez que se inserta el ID\n    if seen.add!(id)\n      unique.push!(id)\n    end\n  end\n\n  puts \"Aceptados #{unique.size} eventos únicos de #{incoming.size}\"\n  assert unique.size == 4_u64\n  assert seen.has?(412) && !seen.has?(999)\n  0\nend"
        }
      ],
      "snippet": "module RbacPolicy\n\nimport std.prelude\nimport std.col.set\n\ndef make_set(items: Array[String]) -> Set[String]\n  s = Set[String].with_capacity(items.size.to_int)\n  for item in items\n    _ = s.add!(item)\n  end\n  s\nend\n\ndef main -> Int64\n  user_perms = make_set([\"read:orders\", \"write:orders\", \"read:profile\"])\n  required   = make_set([\"read:orders\", \"write:orders\"])\n  admin_only = make_set([\"delete:tenant\", \"rotate:keys\"])\n\n  assert required.subset?(user_perms)\n  assert user_perms.disjoint?(admin_only)\n\n  # Calcula qué permisos agregaría una actualización de rol\n  target_role = user_perms.union(make_set([\"export:csv\", \"read:audit\"]))\n  added = target_role.difference(user_perms)\n  puts \"Nuevos permisos otorgados: #{added.size}\"\n  assert added.has?(\"export:csv\") && added.size == 2\n  0\nend"
    },
    {
      "name": "std.col.deque",
      "domain": "col",
      "sourceFile": "std/col/deque.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Deque, BinaryHeap min-heap, LruCache O(1), BitVec dinámico y UnionFind (DSU).",
      "summary": "Reúne cinco estructuras algorítmicas de producción respaldadas por 11 invariantes y kernels de índices verificados formalmente: cola circular `Deque[T]`, cola de prioridad min-heap `BinaryHeap[T: Comparable]`, caché `LruCache[K, V]` O(1), `BitVec` dinámico y `UnionFind` (conjuntos disjuntos con compresión de caminos y unión por rango).",
      "why": "Las colas BFS, planificadores de prioridad (Dijkstra/A*), cachés acotadas, cribas de bits dinámicas y agrupamiento de componentes conexas aparecen constantemente en sistemas y algoritmos, y son delicadas de implementar en O(1)/O(log n).",
      "when": "Importa `std.col.deque` cuando necesites inserción/extracción O(1) en ambos extremos (`Deque`), extracción del mínimo (`BinaryHeap`), caché con expulsión LRU (`LruCache`), vectores de bits dinámicos grandes (`BitVec`) o clases de equivalencia (`UnionFind`). En código `no_alloc` en pila usa `std.core.mem` (`RingBuf*`) o `std.core.bits` (`BitSet64`/`BitSet256`).",
      "how": "`Deque[T]` utiliza un búfer circular con aritmética envolvente verificada (`ring_next`, `ring_prev`, `ring_index`) e implementa `Enumerable[T]`. `BinaryHeap[T]` es un min-heap respaldado por kernels verificados de padre/hijos. `LruCache[K, V]` combina una tabla hash abierta con una lista doblemente enlazada indexada en arena (cero punteros colgantes, cero GC), y `UnionFind` verifica `@count <= @n`.",
      "types": [
        "Deque",
        "DequeIter",
        "BinaryHeap",
        "LruCache",
        "BitVec",
        "UnionFind"
      ],
      "functions": [
        "ring_next",
        "ring_prev",
        "ring_index",
        "heap_parent",
        "heap_left",
        "heap_right",
        "bitvec_word",
        "bitvec_offset"
      ],
      "typeDocs": {
        "Deque": "Cola circular doblemente terminada `Deque[T]` con push/pop O(1) amortizado en ambos extremos y soporte `Enumerable[T]`.",
        "DequeIter": "Iterador sobre una instantánea de `Deque[T]` que implementa `Iterator[T]` y `Enumerable[T]`.",
        "BinaryHeap": "Cola de prioridad genérica min-heap `BinaryHeap[T: Comparable]` que extrae el menor elemento en O(log n).",
        "LruCache": "Caché LRU acotada O(1) `LruCache[K: Hashable + Equatable, V]` basada en lista doblemente enlazada en arena y tabla hash abierta.",
        "BitVec": "Vector de bits dinámico en heap (`invariant @nbits >= 0`) con conteo de bits y operaciones `union`/`intersect`/`difference`.",
        "UnionFind": "Estructura de conjuntos disjuntos (DSU, `invariant @count <= @n`) con compresión de caminos, unión por rango y tamaño de componente."
      },
      "fnDocs": {
        "Deque#push_back!": "Agrega `val` al final de la cola en tiempo O(1) amortizado.",
        "Deque#push_front!": "Agrega `val` al frente de la cola en tiempo O(1) amortizado.",
        "Deque#pop_front!": "Extrae y devuelve el elemento frontal como `Option[T]` en O(1).",
        "Deque#pop_back!": "Extrae y devuelve el último elemento como `Option[T]` en O(1).",
        "BinaryHeap#push!": "Inserta `val` en el min-heap y restaura la propiedad en O(log n).",
        "BinaryHeap#pop!": "Extrae y devuelve el elemento mínimo (`Option[T]`) en O(log n).",
        "BinaryHeap#peek": "Devuelve `Some(min_val)` sin extraerlo, o `None` si está vacío.",
        "LruCache#with_capacity": "Crea una `LruCache[K, V]` acotada a `cap` entradas antes de expulsar la menos usada.",
        "LruCache#get!": "Consulta `k` en O(1) y lo promueve como el más recientemente usado.",
        "LruCache#put!": "Inserta o actualiza `(k, v)` en O(1), expulsando la entrada LRU si está llena.",
        "BitVec#with_bits": "Crea un `BitVec` inicializado en cero con `n` bits direccionables.",
        "BitVec#set!": "Activa el bit `idx` a 1.",
        "BitVec#count": "Cuenta todos los bits en 1 usando `popcount` por hardware en cada palabra de 64 bits.",
        "UnionFind#new": "Inicializa `n` conjuntos disjuntos unitarios `0...n`.",
        "UnionFind#union!": "Une las componentes de `a` y `b` por rango, devolviendo `true` si estaban separadas.",
        "UnionFind#connected!": "Devuelve `true` si `a` y `b` pertenecen a la misma componente conexa.",
        "UnionFind#components": "Método verificado formalmente que devuelve el número actual de componentes disjuntas."
      },
      "examples": [
        {
          "title": "LruCache Acotada O(1) y Planificador Min-Heap",
          "caption": "Combina LruCache para consultas calientes con BinaryHeap (min-heap) para despachar primero los trabajos con vencimiento más cercano.",
          "code": "module CacheAndScheduler\n\nimport std.prelude\nimport std.col.deque\n\npub struct Job\n  deadline_ms: Int64\n  id: Int64\nend\n\nimpl Comparable for Job\n  pub def compare(other: Job) -> Int64\n    @deadline_ms - other.deadline_ms\n  end\nend\n\ndef main -> Int64\n  # 1. Caché LRU acotada a capacidad 2\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"alpha\", 10)\n  cache.put!(\"beta\", 20)\n  assert (cache.get!(\"alpha\") ?? 0) == 10 # promueve \"alpha\"\n  cache.put!(\"gamma\", 30)                # expulsa \"beta\"\n  assert !cache.has?(\"beta\") && cache.has?(\"alpha\")\n\n  # 2. Planificador min-heap extrae el menor vencimiento primero\n  pq = BinaryHeap[Job].new\n  pq.push!(Job.new(deadline_ms: 500, id: 1))\n  pq.push!(Job.new(deadline_ms: 120, id: 2))\n  pq.push!(Job.new(deadline_ms: 300, id: 3))\n\n  first = pq.pop! or return 1\n  puts \"Siguiente trabajo id=#{first.id} vence en #{first.deadline_ms}ms\"\n  assert first.id == 2\n  0\nend"
        },
        {
          "title": "Componentes Conexas con UnionFind y Cola Deque",
          "caption": "Agrupa servidores en clústeres con UnionFind y gestiona tareas en ambos extremos con Deque.",
          "code": "module ClusterTopology\n\nimport std.prelude\nimport std.col.deque\n\ndef main -> Int64\n  # 6 servidores: enlaza (0,1), (1,2) y (3,4)\n  uf = UnionFind.new(6)\n  assert uf.union!(0, 1)\n  assert uf.union!(1, 2)\n  assert uf.union!(3, 4)\n\n  assert uf.connected!(0, 2)\n  assert !uf.connected!(0, 3)\n  assert uf.component_size!(0) == 3\n  assert uf.components == 3 # {0,1,2}, {3,4}, {5}\n\n  # Cola FIFO/LIFO con Deque\n  q = Deque[Int64].new\n  q.push_back!(10)\n  q.push_back!(20)\n  q.push_front!(5)\n  assert (q.pop_front! ?? 0) == 5\n  assert (q.pop_back! ?? 0) == 20\n  puts \"Clústeres=#{uf.components}, cola restante=#{q.size}\"\n  0\nend"
        }
      ],
      "snippet": "module CacheAndScheduler\n\nimport std.prelude\nimport std.col.deque\n\npub struct Job\n  deadline_ms: Int64\n  id: Int64\nend\n\nimpl Comparable for Job\n  pub def compare(other: Job) -> Int64\n    @deadline_ms - other.deadline_ms\n  end\nend\n\ndef main -> Int64\n  # 1. Caché LRU acotada a capacidad 2\n  cache = LruCache[String, Int64].with_capacity(2)\n  cache.put!(\"alpha\", 10)\n  cache.put!(\"beta\", 20)\n  assert (cache.get!(\"alpha\") ?? 0) == 10 # promueve \"alpha\"\n  cache.put!(\"gamma\", 30)                # expulsa \"beta\"\n  assert !cache.has?(\"beta\") && cache.has?(\"alpha\")\n\n  # 2. Planificador min-heap extrae el menor vencimiento primero\n  pq = BinaryHeap[Job].new\n  pq.push!(Job.new(deadline_ms: 500, id: 1))\n  pq.push!(Job.new(deadline_ms: 120, id: 2))\n  pq.push!(Job.new(deadline_ms: 300, id: 3))\n\n  first = pq.pop! or return 1\n  puts \"Siguiente trabajo id=#{first.id} vence en #{first.deadline_ms}ms\"\n  assert first.id == 2\n  0\nend"
    },
    {
      "name": "std.col.array",
      "domain": "col",
      "sourceFile": "std/col/array.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Corte, partición en lotes, ventanas deslizantes, deduplicación, join y linspace sobre Array[T].",
      "summary": "Proporciona utilidades genéricas seguras sobre `Array[T]`: accesores seguros (`first`, `last`, `min`, `max`, `index_of`), particionamiento (`take`, `drop`, `slice`, `chunks`, `windows`), composición (`concat`, `zip`, `flatten`, `uniq`, `fill`, `join`), reductores numéricos (`sum_i64`, `sum_f64`, `product_i64`, `linspace`) y 2 kernels verificados formalmente.",
      "why": "Operaciones cotidianas como agrupar solicitudes en lotes fijos, calcular promedios móviles por ventana, eliminar duplicados preservando orden o unir elementos formateables no deberían requerir bucles manuales de índices.",
      "when": "Importa `std.col.array` para transformaciones concisas de alto nivel sobre `Array[T]`. Para ordenamiento, inversión o búsqueda binaria en sitio sin asignaciones usa `std.col.algo`; para flujos perezosos sin arreglos intermedios usa `std.col.iter`.",
      "how": "Todas las funciones genéricas se monomorfizan estáticamente sobre `Array[T]` exigiendo traits del preludio (`Equatable`, `Comparable`, `Hashable`, `Printable`) solo cuando se necesitan. `chunk_count` y `window_count` están verificados formalmente contra división por cero y subdesbordamiento negativo.",
      "types": [],
      "functions": [
        "chunk_count",
        "window_count",
        "first",
        "last",
        "min",
        "max",
        "contains?",
        "index_of",
        "take",
        "drop",
        "slice",
        "concat",
        "uniq",
        "zip",
        "fill",
        "chunks",
        "windows",
        "flatten",
        "join",
        "sum_i64",
        "sum_f64",
        "product_i64",
        "linspace"
      ],
      "typeDocs": {},
      "fnDocs": {
        "chunk_count": "Kernel total verificado formalmente que calcula cuántos bloques de tamaño `chunk_size` cubren `n` elementos.",
        "window_count": "Kernel total verificado formalmente que calcula cuántas ventanas contiguas de tamaño `win_size` existen en `n` elementos.",
        "first": "Devuelve `Some(arr[0])` o `None` si el arreglo está vacío.",
        "last": "Devuelve el último elemento como `Option[T]`, o `None` si está vacío.",
        "min": "Devuelve el elemento mínimo de un arreglo `Comparable`, o `None` si está vacío.",
        "max": "Devuelve el elemento máximo de un arreglo `Comparable`, o `None` si está vacío.",
        "contains?": "Busca linealmente si `target` existe en `arr` usando `Equatable`.",
        "index_of": "Devuelve el primer índice base 0 de `target` como `Option[Int64]`.",
        "slice": "Devuelve un nuevo `Array[T]` copiando los elementos en el rango semiabierto acotado `[start, stop)`.",
        "uniq": "Devuelve un nuevo `Array[T]` eliminando duplicados mediante `Set[T]` y preservando el orden original.",
        "zip": "Combina dos arreglos en `Array[(A, B)]` truncado a la longitud del más corto.",
        "chunks": "Divide `arr` en subarreglos disjuntos de hasta `size` elementos.",
        "windows": "Genera ventanas deslizantes contiguas solapadas de longitud exacta `size`.",
        "flatten": "Aplana un nivel de `Array[Array[T]]` en un único `Array[T]`.",
        "join": "Formatea cada elemento `Printable` y los concatena separados por `sep`.",
        "sum_f64": "Suma todos los elementos de un `Array[Float64]`.",
        "linspace": "Genera `count` muestras `Float64` equiespaciadas en `[start, stop]`."
      },
      "examples": [
        {
          "title": "Lotes de API con chunks y Media Móvil con windows",
          "caption": "Divide IDs en lotes de tamaño fijo con array.chunks y calcula una media móvil de 3 muestras con array.windows y sum_f64.",
          "code": "module BatchAndSmooth\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  # 1. Divide 7 IDs de trabajo en lotes de API de tamaño 3\n  ids = [101, 102, 103, 104, 105, 106, 107]\n  batches = array.chunks(ids, 3)\n  assert batches.size.to_int == array.chunk_count(7, 3)\n  for b in batches\n    puts \"Lote: [#{array.join(b, \", \")}]\"\n  end\n\n  # 2. Media móvil de 3 muestras sobre lecturas de sensor\n  readings = [10.0, 14.0, 12.0, 18.0, 20.0]\n  wins = array.windows(readings, 3)\n  assert wins.size.to_int == array.window_count(5, 3)\n  avgs = Array[Float64].new\n  for w in wins\n    avgs.push!(array.sum_f64(w) / 3.0)\n  end\n  puts \"Medias móviles: [#{array.join(avgs, \", \")}]\"\n  assert (array.first(avgs) ?? 0.0) == 12.0\n  0\nend"
        },
        {
          "title": "Deduplicación con Orden Preservado, Aplanado y Malla Linspace",
          "caption": "Aplana grupos anidados de etiquetas, elimina duplicados preservando orden y genera una malla equiespaciada.",
          "code": "module TagsAndGrid\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  groups = [\n    [\"core\", \"simd\", \"no_alloc\"],\n    [\"simd\", \"verified\", \"core\"]\n  ]\n  merged = array.uniq(array.flatten(groups))\n  puts \"Etiquetas únicas: #{array.join(merged, \" | \")}\"\n  assert merged.size == 4_u64\n  assert (array.index_of(merged, \"verified\") ?? -1) == 3\n\n  # Genera 5 puntos equiespaciados entre 0.0 y 1.0\n  grid = array.linspace(0.0, 1.0, 5)\n  assert grid.size == 5_u64\n  assert (array.first(grid) ?? -1.0) == 0.0 && (array.last(grid) ?? -1.0) == 1.0\n  0\nend"
        }
      ],
      "snippet": "module BatchAndSmooth\n\nimport std.prelude\nimport std.col.array\n\ndef main -> Int64\n  # 1. Divide 7 IDs de trabajo en lotes de API de tamaño 3\n  ids = [101, 102, 103, 104, 105, 106, 107]\n  batches = array.chunks(ids, 3)\n  assert batches.size.to_int == array.chunk_count(7, 3)\n  for b in batches\n    puts \"Lote: [#{array.join(b, \", \")}]\"\n  end\n\n  # 2. Media móvil de 3 muestras sobre lecturas de sensor\n  readings = [10.0, 14.0, 12.0, 18.0, 20.0]\n  wins = array.windows(readings, 3)\n  assert wins.size.to_int == array.window_count(5, 3)\n  avgs = Array[Float64].new\n  for w in wins\n    avgs.push!(array.sum_f64(w) / 3.0)\n  end\n  puts \"Medias móviles: [#{array.join(avgs, \", \")}]\"\n  assert (array.first(avgs) ?? 0.0) == 12.0\n  0\nend"
    },
    {
      "name": "std.col.algo",
      "domain": "col",
      "sourceFile": "std/col/algo.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Introsort en sitio sin heap, búsqueda binaria, dedup, Kadane y distancia Levenshtein.",
      "summary": "Proporciona algoritmos genéricos en sitio sobre `Array[T]` (`sort!`, `sorted?`, `binary_search`, `lower_bound`, `upper_bound`, `reverse!`, `dedup!`), kernels de programación dinámica (`kadane_f64`, `levenshtein`) y 3 auxiliares aritméticos verificados formalmente (`bsearch_midpoint`, `merge_end`, `min3_i64`).",
      "why": "Las búsquedas binarias manuales sufren desbordamientos en `(lo + hi) / 2` y errores de borde, mientras un quicksort ingenuo se degrada a O(n^2). `std.col.algo` ofrece ordenamiento O(n log n) garantizado en peor caso y puntos medios verificados.",
      "when": "Importa `std.col.algo` para ordenar arreglos en sitio, consultar tablas ordenadas con búsqueda binaria exacta o por rango, deduplicar adyacentes (`dedup!`), hallar el subarreglo de suma máxima (`kadane_f64`) o medir similitud de texto (`levenshtein`). Para deduplicar arreglos sin ordenar preservando orden usa `std.col.array` (`uniq`).",
      "how": "`sort![T: Comparable]` implementa un introsort iterativo en sitio (quicksort Hoare mediana de 3, insertion sort para tramos <= 16 y respaldo heapsort a profundidad `2 * floor(log2(n))`) usando una pila fija de 64 entradas con cero asignaciones en heap. `bsearch_midpoint` está verificado formalmente para calcular `lo + (hi - lo) / 2` sin desbordamiento.",
      "types": [],
      "functions": [
        "bsearch_midpoint",
        "merge_end",
        "min3_i64",
        "sort!",
        "sorted?",
        "binary_search",
        "lower_bound",
        "upper_bound",
        "reverse!",
        "dedup!",
        "kadane_f64",
        "levenshtein"
      ],
      "typeDocs": {},
      "fnDocs": {
        "bsearch_midpoint": "Kernel total verificado formalmente que calcula `lo + (hi - lo) / 2` inmune al desbordamiento de `(lo + hi)`.",
        "merge_end": "Kernel total verificado formalmente que acota el límite de mezcla `min(start + width, n)`.",
        "min3_i64": "Auxiliar verificado formalmente del mínimo entre tres enteros usado en distancia de edición.",
        "sort!": "Ordena `arr` ascendentemente en sitio mediante introsort iterativo (O(n log n) en peor caso, cero asignaciones en heap).",
        "sorted?": "Comprueba en O(n) si `arr` está ordenado de forma no decreciente.",
        "binary_search": "Busca en un `Array[T]` ordenado en O(log n), devolviendo `Some(idx)` si existe o `None`.",
        "lower_bound": "Devuelve el primer índice en un arreglo ordenado donde `arr[i] >= target`.",
        "upper_bound": "Devuelve el primer índice en un arreglo ordenado donde `arr[i] > target`.",
        "reverse!": "Invierte los elementos de `arr` en sitio en tiempo O(n) sin asignaciones.",
        "dedup!": "Elimina duplicados consecutivos en sitio (habitualmente tras llamar a `sort!`).",
        "kadane_f64": "Calcula la suma máxima de subarreglo contiguo en `Array[Float64]` en tiempo O(n) con el algoritmo de Kadane.",
        "levenshtein": "Calcula la distancia de edición exacta de Levenshtein (inserciones, borrados y sustituciones) entre dos `StrView`."
      },
      "examples": [
        {
          "title": "Ordenar, Deduplicar y Consultar Ventanas de Marcas Temporales",
          "caption": "Ordena marcas de tiempo en sitio sin heap, elimina duplicados con dedup! y cuenta eventos en un rango usando lower_bound/upper_bound.",
          "code": "module TimeWindowIndex\n\nimport std.prelude\nimport std.col.algo\n\ndef count_in_window(sorted_ts: Array[Int64], lo: Int64, hi: Int64) -> Int64\n  left = algo.lower_bound(sorted_ts, lo)\n  right = algo.upper_bound(sorted_ts, hi)\n  right - left\nend\n\ndef main -> Int64\n  ts = [1700, 1200, 1500, 1200, 1900, 1500, 1350]\n  algo.sort!(mut ts)\n  assert algo.sorted?(ts)\n\n  # Elimina duplicados adyacentes en sitio\n  algo.dedup!(mut ts) # [1200, 1350, 1500, 1700, 1900]\n  assert ts.size == 5_u64\n\n  if idx = algo.binary_search(ts, 1500)\n    puts \"Encontrado 1500 en índice #{idx}\"\n    assert idx == 2\n  end\n\n  in_win = count_in_window(ts, 1300, 1750)\n  puts \"Eventos en [1300..1750]: #{in_win}\"\n  assert in_win == 3\n  0\nend"
        },
        {
          "title": "Sugerencias Difusas de Comandos CLI y Mejor Racha con Kadane",
          "caption": "Sugiere el subcomando válido más cercano con algo.levenshtein y calcula la mayor racha contigua de retorno con algo.kadane_f64.",
          "code": "module FuzzyAndKadane\n\nimport std.prelude\nimport std.col.algo\n\ndef closest_command(typed: StrView, commands: Array[String]) -> String\n  best = commands[0]\n  best_dist = algo.levenshtein(typed, best)\n  for cmd in commands\n    d = algo.levenshtein(typed, cmd)\n    if d < best_dist\n      best_dist = d\n      best = cmd\n    end\n  end\n  best\nend\n\ndef main -> Int64\n  cmds = [\"build\", \"check\", \"verify\", \"audit\", \"test\"]\n  suggestion = closest_command(\"verfy\", cmds)\n  puts \"¿Quisiste decir '#{suggestion}'?\"\n  assert suggestion == \"verify\"\n\n  daily_pnl = [-2.5, 4.0, -1.0, 6.5, -3.0, 1.5]\n  best_streak = algo.kadane_f64(daily_pnl)\n  puts \"Máximo retorno contiguo: #{best_streak}\"\n  assert best_streak == 9.5\n  0\nend"
        }
      ],
      "snippet": "module TimeWindowIndex\n\nimport std.prelude\nimport std.col.algo\n\ndef count_in_window(sorted_ts: Array[Int64], lo: Int64, hi: Int64) -> Int64\n  left = algo.lower_bound(sorted_ts, lo)\n  right = algo.upper_bound(sorted_ts, hi)\n  right - left\nend\n\ndef main -> Int64\n  ts = [1700, 1200, 1500, 1200, 1900, 1500, 1350]\n  algo.sort!(mut ts)\n  assert algo.sorted?(ts)\n\n  # Elimina duplicados adyacentes en sitio\n  algo.dedup!(mut ts) # [1200, 1350, 1500, 1700, 1900]\n  assert ts.size == 5_u64\n\n  if idx = algo.binary_search(ts, 1500)\n    puts \"Encontrado 1500 en índice #{idx}\"\n    assert idx == 2\n  end\n\n  in_win = count_in_window(ts, 1300, 1750)\n  puts \"Eventos en [1300..1750]: #{in_win}\"\n  assert in_win == 3\n  0\nend"
    },
    {
      "name": "std.col.range",
      "domain": "col",
      "sourceFile": "std/col/range.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Intervalos IntRange de primera clase con suma de Gauss O(1), acotado e intersección.",
      "summary": "Proporciona el tipo de valor `IntRange` para intervalos enteros inclusivos (`lo..hi`) o semiabiertos (`lo...hi`) junto con 7 teoremas y métodos verificados formalmente para pertenencia, acotado (`clamp`), solapamiento, suma de Gauss O(1), intersección exacta (`intersect`) e iteración `Enumerable[Int64]`.",
      "why": "Las ventanas de programación, rangos de puertos, desplazamientos de páginas y particiones requieren intervalos reutilizables que se puedan acotar, intersectar, sumar en O(1) e iterar sin confundir extremos inclusivos y exclusivos.",
      "when": "Importa `std.col.range` al pasar intervalos enteros como valores, intersectar ventanas de tiempo o memoria, calcular sumas aritméticas O(1) o aplicar métodos `Enumerable[Int64]`. Para contadores simples en bucles, la sintaxis nativa estilo Ruby (`0...n` exclusivo o `0..n` inclusivo) no requiere importación.",
      "how": "`IntRange` almacena `(lo, hi, inclusive)` como un struct por valor ligero que implementa `Enumerable[Int64]` y se convierte en un `RangeIter` perezoso mediante `.iter`. Siete contratos—incluyendo `empty?`, `inclusive?`, `contains?`, `range_len_excl`, `range_len_incl`, `range_sum_incl` y `range_clamp_bound`—están verificados formalmente.",
      "types": [
        "IntRange"
      ],
      "functions": [
        "range_len_excl",
        "range_len_incl",
        "range_sum_incl",
        "range_clamp_bound",
        "intersect"
      ],
      "typeDocs": {
        "IntRange": "Struct por valor que representa un intervalo `Int64` inclusivo `[lo, hi]` o exclusivo `[lo, hi)` con `.sum` O(1), `.clamp`, `.overlap?` y `Enumerable[Int64]`."
      },
      "fnDocs": {
        "IntRange#inclusive": "Construye un `IntRange` cerrado `[lo, hi]` (equivalente a `lo..hi`).",
        "IntRange#exclusive": "Construye un `IntRange` semiabierto `[lo, hi)` (equivalente a `lo...hi`).",
        "IntRange#size": "Devuelve la cantidad de enteros contenidos en el intervalo (0 si está vacío).",
        "IntRange#empty?": "Predicado verificado formalmente que devuelve `true` cuando el intervalo no contiene enteros.",
        "IntRange#inclusive?": "Predicado verificado formalmente que indica si `hi` está incluido.",
        "IntRange#contains?": "Comprobación de pertenencia verificada formalmente que respeta el extremo inclusivo o exclusivo.",
        "IntRange#clamp": "Acota `x` a los límites inclusivos del intervalo (devuelve `@lo` si está vacío).",
        "IntRange#overlap?": "Devuelve `true` si dos intervalos no vacíos comparten al menos un entero.",
        "IntRange#sum": "Calcula la suma exacta de todos los enteros del intervalo en tiempo O(1) mediante la fórmula de Gauss.",
        "IntRange#iter": "Convierte el intervalo en un `RangeIter` perezoso.",
        "IntRange#step_array": "Materializa cada `step`-ésimo entero del intervalo en un `Array[Int64]`.",
        "IntRange#reverse_array": "Materializa el intervalo en orden descendente en un `Array[Int64]`.",
        "intersect": "Devuelve la intersección exacta `Option[IntRange]` entre `a` y `b`, o `None` si son disjuntos.",
        "range_len_excl": "Longitud verificada formalmente del intervalo semiabierto `[lo, hi)`.",
        "range_len_incl": "Longitud verificada formalmente del intervalo cerrado `[lo, hi]`.",
        "range_sum_incl": "Suma de Gauss O(1) verificada formalmente sobre `[lo, hi]` no negativo.",
        "range_clamp_bound": "Kernel de acotado verificado formalmente que demuestra `lo <= res <= hi`."
      },
      "examples": [
        {
          "title": "Intersección de Ventanas de Mantenimiento y Acotado",
          "caption": "Encuentra ventanas compartidas de despliegue con range.intersect y acota parámetros de concurrencia con IntRange#clamp.",
          "code": "module WindowPlanner\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # Ventanas de mantenimiento en minutos desde medianoche (extremo exclusivo)\n  db_window  = IntRange.exclusive(120, 300) # 02:00..05:00\n  app_window = IntRange.exclusive(240, 420) # 04:00..07:00\n\n  assert db_window.overlap?(app_window)\n  if shared = range.intersect(db_window, app_window)\n    puts \"Ventana común de despliegue: #{shared.lo}...#{shared.hi} (#{shared.size} min)\"\n    assert shared.size == 60 && shared.contains?(240)\n  end\n\n  # Acota el tamaño de pool solicitado a los límites inclusivos [4, 64]\n  allowed_pool = IntRange.inclusive(4, 64)\n  assert allowed_pool.clamp(2) == 4\n  assert allowed_pool.clamp(128) == 64\n  assert allowed_pool.clamp(16) == 16\n  0\nend"
        },
        {
          "title": "Suma de Gauss O(1) y Transformaciones Enumerable",
          "caption": "Suma intervalos grandes al instante con IntRange#sum, genera saltos regulares y filtra valores con Enumerable[Int64].",
          "code": "module SeriesAnalytics\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # Suma de Gauss O(1) de 1..1000 sin iterar\n  one_to_k = IntRange.inclusive(1, 1000)\n  assert one_to_k.sum == 500500\n  assert range.range_sum_incl(1, 1000) == 500500\n\n  # Usa métodos de Enumerable[Int64] directamente sobre IntRange\n  ports = IntRange.inclusive(8000, 8010)\n  even_ports = ports.select do |p| p % 2 == 0 end\n  stepped = ports.step_array(3)\n\n  puts \"Puertos pares: #{even_ports.size}, salto(3): #{stepped.size}\"\n  assert even_ports.size == 6_u64\n  assert stepped[0] == 8000 && stepped[1] == 8003\n  0\nend"
        }
      ],
      "snippet": "module WindowPlanner\n\nimport std.prelude\nimport std.col.range\n\ndef main -> Int64\n  # Ventanas de mantenimiento en minutos desde medianoche (extremo exclusivo)\n  db_window  = IntRange.exclusive(120, 300) # 02:00..05:00\n  app_window = IntRange.exclusive(240, 420) # 04:00..07:00\n\n  assert db_window.overlap?(app_window)\n  if shared = range.intersect(db_window, app_window)\n    puts \"Ventana común de despliegue: #{shared.lo}...#{shared.hi} (#{shared.size} min)\"\n    assert shared.size == 60 && shared.contains?(240)\n  end\n\n  # Acota el tamaño de pool solicitado a los límites inclusivos [4, 64]\n  allowed_pool = IntRange.inclusive(4, 64)\n  assert allowed_pool.clamp(2) == 4\n  assert allowed_pool.clamp(128) == 64\n  assert allowed_pool.clamp(16) == 16\n  0\nend"
    },
    {
      "name": "std.text.string",
      "domain": "text",
      "sourceFile": "std/text/string.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Corte, división, relleno y cambio de formato estilo Ruby mediante extensiones StrView sin copias.",
      "summary": "Ofrece 29 métodos ergonómicos de texto adjuntos directamente vía `extend StrView` (autodespachados tanto en `StrView` como en `String` propietario) junto con funciones del módulo, predicados ASCII y conversiones `ascii_to_lower`/`ascii_to_upper` verificadas formalmente.",
      "why": "Indexar bytes manualmente resulta tedioso y propenso a errores al parsear archivos de configuración, logs, cabeceras o identificadores. `std.text.string` aporta la legibilidad de Ruby—como `.chomp`, `.before_char`, `.snake_case`, `.dedent` y `.truncate`—manteniendo el rendimiento sin GC y la semántica de valores de Demantoid.",
      "when": "Importa `std.text.string` para manipulación cotidiana de texto ASCII/UTF-8, división por delimitadores, cambio de estilo de identificadores y limpieza de sangrías. Usa `std.text.unicode` cuando necesites grafemas, normalización NFC/NFD o ancho visual en terminal, y `std.text.regex` para búsqueda por patrones.",
      "how": "Las operaciones de corte sin asignación (`chomp`, `lstrip`, `rstrip`, `first_word`, `before_char`, `after_char`, `before_last`, `after_last`) devuelven vistas `StrView` sin copias sobre el búfer original. Los métodos de transformación (`replace`, `snake_case`, `center`, `dedent`) asignan un único `String` propietario, y `ascii_to_lower`/`ascii_to_upper` son funciones totales verificadas formalmente.",
      "types": [],
      "functions": [
        "ascii_digit?",
        "ascii_upper?",
        "ascii_lower?",
        "ascii_alpha?",
        "ascii_alnum?",
        "ascii_space?",
        "ascii_to_lower",
        "ascii_to_upper",
        "index_of",
        "rindex_of",
        "first_word",
        "before_char",
        "after_char",
        "before_last",
        "after_last",
        "chomp",
        "lstrip",
        "rstrip",
        "split",
        "split_char",
        "lines",
        "words",
        "count_char",
        "count_substr",
        "repeat",
        "replace",
        "replace_first",
        "ljust",
        "rjust",
        "center",
        "truncate",
        "reverse",
        "snake_case",
        "kebab_case",
        "camel_case",
        "pascal_case",
        "title_case",
        "indent",
        "dedent"
      ],
      "typeDocs": {},
      "fnDocs": {
        "ascii_digit?": "Devuelve `true` si el byte `b` es un dígito decimal ASCII (`'0'`–`'9'`).",
        "ascii_alpha?": "Devuelve `true` si el byte `b` es una letra ASCII (`'A'`–`'Z'` o `'a'`–`'z'`).",
        "ascii_alnum?": "Devuelve `true` si el byte `b` es una letra o dígito ASCII.",
        "ascii_space?": "Devuelve `true` si el byte `b` es espacio en blanco ASCII (`' '`, `\\t`, `\\n`, `\\r`, `\\v`, `\\f`).",
        "ascii_to_lower": "Conversión total verificada formalmente que pasa `'A'`–`'Z'` a minúscula y deja intactos los demás bytes.",
        "ascii_to_upper": "Conversión total verificada formalmente que pasa `'a'`–`'z'` a mayúscula y deja intactos los demás bytes.",
        "index_of": "Busca el primer índice en bytes de `needle` dentro de `text`, devolviendo `None` si no existe.",
        "rindex_of": "Busca el último índice en bytes de `needle` dentro de `text`, devolviendo `None` si no existe.",
        "chomp": "Devuelve un `StrView` sin copias eliminando un único salto de línea final `\\n` o `\\r\\n`.",
        "lstrip": "Devuelve un `StrView` sin copias eliminando los espacios ASCII iniciales.",
        "rstrip": "Devuelve un `StrView` sin copias eliminando los espacios ASCII finales.",
        "before_char": "Devuelve el prefijo `StrView` sin copias anterior a la primera aparición de `sep` (o toda la vista si falta).",
        "after_char": "Devuelve el sufijo `StrView` sin copias posterior a la primera aparición de `sep` (o vacío si falta).",
        "before_last": "Devuelve el prefijo `StrView` sin copias anterior a la última aparición de `sep`.",
        "after_last": "Devuelve el sufijo `StrView` sin copias posterior a la última aparición de `sep`.",
        "split": "Divide el texto por cada aparición del separador `sep` devolviendo un `Array[String]`.",
        "split_char": "Divide el texto por cada aparición del carácter `sep` devolviendo un `Array[String]`.",
        "lines": "Divide el texto en líneas propietarias manejando saltos LF (`\\n`) y CRLF (`\\r\\n`).",
        "words": "Divide el texto por secuencias contiguas de espacio en blanco ASCII en tokens no vacíos.",
        "replace": "Devuelve un nuevo `String` reemplazando todas las apariciones no solapadas de `from` por `to`.",
        "replace_first": "Devuelve un nuevo `String` reemplazando únicamente la primera aparición de `from` por `to`.",
        "truncate": "Acorta el texto a un máximo de `max_len` bytes añadiendo `ellipsis` cuando se recorta.",
        "snake_case": "Convierte texto en camelCase, PascalCase, kebab-case o con espacios a `snake_case`.",
        "kebab_case": "Convierte identificadores o frases a `kebab-case` en minúsculas.",
        "camel_case": "Convierte palabras separadas o capitalizadas a `camelCase`.",
        "pascal_case": "Convierte palabras separadas o en camelCase a `PascalCase`.",
        "title_case": "Capitaliza la primera letra ASCII de cada palabra.",
        "indent": "Añade `spaces` espacios ASCII al inicio de cada línea.",
        "dedent": "Elimina la sangría común mínima de todas las líneas no vacías."
      },
      "examples": [
        {
          "title": "Parseo sin copias de cabeceras clave-valor",
          "caption": "Usa métodos `extend StrView` (`chomp`, `lstrip`, `rstrip`, `before_char`, `after_char`) para extraer cabeceras tipo HTTP sin asignaciones intermedias en heap.",
          "code": "import std.text.string\n\n# Parsea una línea de cabecera HTTP sin copias intermedias\ndef parse_header_line(raw: StrView) -> Option[(String, String)]\n  line = raw.chomp.lstrip.rstrip\n  return None if line.empty?\n  key = line.before_char(':').rstrip.kebab_case\n  val = line.after_char(':').lstrip\n  return None if key.empty?\n  Some((key, val.to_string))\nend\n\ndef demo_headers\n  sample = \"  Content_Type: application/json; charset=utf-8\\r\\n\"\n  match parse_header_line(sample)\n    when Some((k, v)) then puts \"#{k} => #{v}\"\n    when None         then puts \"cabecera vacía\"\n  end\nend"
        },
        {
          "title": "Normalización de identificadores y limpieza de sangrías",
          "caption": "Convierte nombres de campos de API entre convenciones de estilo y limpia bloques multilínea con `dedent`, `indent` y `truncate`.",
          "code": "import std.text.string\n\n# Convierte nombres de campos entre snake_case, camelCase y PascalCase\ndef normalize_api_fields(raw_names: Array[String]) -> Array[String]\n  out: Array[String] = []\n  for name in raw_names\n    clean = name.lstrip.rstrip\n    snake = clean.snake_case\n    camel = snake.camel_case\n    out.push!(\"#{snake} -> #{camel} (#{clean.pascal_case})\")\n  end\n  out\nend\n\ndef format_snippet(raw_block: StrView) -> String\n  cleaned = raw_block.dedent.replace(\"\\t\", \"  \")\n  preview = cleaned.truncate(64, \"...\")\n  preview.indent(2)\nend\n\ndef demo_normalize\n  fields = normalize_api_fields([\"  user-firstName \", \"HTTPStatusCode\", \"max_retry_count\"])\n  for f in fields\n    puts f\n  end\n  puts format_snippet(\"    def greet\\n      puts \\\"hola\\\"\\n    end\")\nend"
        }
      ],
      "snippet": "import std.text.string\n\n# Parsea una línea de cabecera HTTP sin copias intermedias\ndef parse_header_line(raw: StrView) -> Option[(String, String)]\n  line = raw.chomp.lstrip.rstrip\n  return None if line.empty?\n  key = line.before_char(':').rstrip.kebab_case\n  val = line.after_char(':').lstrip\n  return None if key.empty?\n  Some((key, val.to_string))\nend\n\ndef demo_headers\n  sample = \"  Content_Type: application/json; charset=utf-8\\r\\n\"\n  match parse_header_line(sample)\n    when Some((k, v)) then puts \"#{k} => #{v}\"\n    when None         then puts \"cabecera vacía\"\n  end\nend"
    },
    {
      "name": "std.text.unicode",
      "domain": "text",
      "sourceFile": "std/text/unicode.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Validación UTF-8 RFC 3629 estricta, ancho visual, case folding, normalización NFC/NFD y grafemas UAX #29.",
      "summary": "Implementación en Demantoid puro de Unicode y UTF-8 estricto (RFC 3629) con kernels verificados de longitud (`utf8_lead_len`, `encoded_len`), 8 métodos `extend StrView`, ancho visual de terminal, case folding multiescritura, normalización NFD/NFC y segmentación de grafemas UAX #29.",
      "why": "La longitud en bytes (`.size`) falla con tildes, ideogramas CJK, marcas combinantes y emojis—provocando truncados corruptos, tablas desalineadas en terminal y comparaciones internacionales incorrectas. `std.text.unicode` maneja escalares, columnas visuales, equivalencia canónica y grafemas de forma segura.",
      "when": "Importa `std.text.unicode` al validar entrada UTF-8 no confiable, alinear texto multilingüe en terminales, normalizar identificadores o nombres de archivo (NFC/NFD), comparar sin distinción de mayúsculas en latín/griego/cirílico, o recortar texto sin romper secuencias multibyte.",
      "how": "La decodificación UTF-8 rechaza codificaciones sobre-largas, sustitutos UTF-16 (`U+D800`–`U+DFFF`) y valores sobre `U+10FFFF` según RFC 3629, respaldada por `utf8_lead_len` y `encoded_len` verificados. El ancho visual considera marcas combinantes de ancho cero y caracteres CJK/emoji de ancho doble; `extend StrView` expone los 8 métodos más frecuentes directamente en `StrView` y `String`.",
      "types": [],
      "functions": [
        "utf8_lead_len",
        "encoded_len",
        "valid_codepoint?",
        "decode_at",
        "valid?",
        "codepoints",
        "char_count",
        "encode_char",
        "from_codepoints",
        "is_combining?",
        "is_wide?",
        "char_width",
        "display_width",
        "is_whitespace?",
        "is_digit?",
        "is_letter?",
        "to_lower_cp",
        "to_upper_cp",
        "to_lower",
        "to_upper",
        "normalize_nfd",
        "normalize_nfc",
        "case_fold_eq?",
        "graphemes",
        "grapheme_count",
        "reverse",
        "truncate"
      ],
      "typeDocs": {},
      "fnDocs": {
        "utf8_lead_len": "Kernel verificado que devuelve la longitud UTF-8 esperada (1–4) según el byte inicial, o 0 si es inválido.",
        "encoded_len": "Kernel verificado que devuelve los bytes UTF-8 (1–4) necesarios para codificar el escalar `cp`, o 0 si es inválido.",
        "valid_codepoint?": "Devuelve `true` si `cp` es un valor escalar Unicode válido (excluye sustitutos y valores mayores que `0x10FFFF`).",
        "decode_at": "Decodifica un escalar RFC 3629 estricto en el desplazamiento `pos`, devolviendo `Some((codepoint, next_pos))` o `None`.",
        "valid?": "Valida que toda la secuencia de bytes en `s` sea UTF-8 RFC 3629 estricta.",
        "valid_utf8?": "Método de extensión sobre `StrView`/`String` que comprueba validez UTF-8 RFC 3629 estricta.",
        "codepoints": "Decodifica `s` en un `Array[Int64]` de valores escalares Unicode.",
        "char_count": "Cuenta el número de valores escalares Unicode en `s`.",
        "encode_char": "Codifica un único escalar Unicode `cp` a un `String` UTF-8, o devuelve `ParseError` si es inválido.",
        "from_codepoints": "Codifica un arreglo de escalares Unicode en un único `String` UTF-8.",
        "char_width": "Devuelve el ancho en columnas de terminal monoespaciada (0, 1 o 2) del escalar `cp`.",
        "display_width": "Calcula el ancho total en columnas de terminal de `s`, considerando caracteres anchos CJK y marcas combinantes.",
        "to_lower": "Convierte `s` a minúsculas cubriendo ASCII, Latin-1, Latin Extended-A, griego y cirílico.",
        "to_upper": "Convierte `s` a mayúsculas cubriendo ASCII, Latin-1, Latin Extended-A, griego y cirílico.",
        "case_fold_eq?": "Compara dos cadenas por equivalencia completa de case folding Unicode (p. ej. `\"Straße\"` igual a `\"STRASSE\"`).",
        "normalize_nfd": "Descompone caracteres acentuados en secuencias canónicas NFD de base + marca combinante.",
        "normalize_nfc": "Compone secuencias canónicas de base + marca combinante a su forma precompuesta NFC.",
        "graphemes": "Segmenta `s` en clústeres de grafemas extendidos UAX #29 percibidos por el usuario.",
        "grapheme_count": "Cuenta los clústeres de grafemas UAX #29 presentes en `s`.",
        "reverse": "Invierte `s` respetando límites de escalares Unicode sin corromper secuencias UTF-8.",
        "truncate": "Trunca `s` a un máximo de `max_chars` escalares Unicode sin partir secuencias UTF-8."
      },
      "examples": [
        {
          "title": "Deduplicación canónica de nombres de archivo y búsqueda case-folding",
          "caption": "Normaliza nombres NFD de macOS frente a NFC de Linux y realiza comparaciones internacionales insensibles a mayúsculas con `case_fold_eq?`.",
          "code": "import std.text.unicode\n\n# Compara nombres de archivo independientemente de NFD/NFC o mayúsculas\ndef canonical_match?(stored_name: StrView, query: StrView) -> Bool\n  return false unless stored_name.valid_utf8? && query.valid_utf8?\n  a = stored_name.normalize_nfc\n  b = query.normalize_nfc\n  unicode.case_fold_eq?(a, b)\nend\n\ndef demo_canonical_lookup\n  mac_nfd = \"Cafe\\u0301_Straße.txt\"\n  linux_nfc = \"café_STRASSE.txt\"\n  puts \"coincide=#{canonical_match?(mac_nfd, linux_nfc)}\"\n  puts \"nfc_chars=#{mac_nfd.normalize_nfc.char_count} nfd_chars=#{mac_nfd.char_count}\"\nend"
        },
        {
          "title": "Truncado seguro en terminal e inspección de grafemas",
          "caption": "Mide columnas reales de terminal para texto mixto latín, CJK y emoji e inspecciona clústeres de grafemas.",
          "code": "import std.text.unicode\n\n# Resume una etiqueta midiendo su ancho visual real en columnas\ndef summarize_label(label: StrView, max_chars: Int64) -> String\n  short = unicode.truncate(label, max_chars)\n  cols = short.display_width\n  clusters = short.grapheme_count\n  \"#{short} [cols=#{cols}, grafemas=#{clusters}]\"\nend\n\ndef demo_graphemes\n  title = \"Café 東京 🚀\"\n  puts summarize_label(title, 9)\n  for g in title.graphemes\n    puts \"  grafema=#{g} ancho=#{g.display_width}\"\n  end\nend"
        }
      ],
      "snippet": "import std.text.unicode\n\n# Compara nombres de archivo independientemente de NFD/NFC o mayúsculas\ndef canonical_match?(stored_name: StrView, query: StrView) -> Bool\n  return false unless stored_name.valid_utf8? && query.valid_utf8?\n  a = stored_name.normalize_nfc\n  b = query.normalize_nfc\n  unicode.case_fold_eq?(a, b)\nend\n\ndef demo_canonical_lookup\n  mac_nfd = \"Cafe\\u0301_Straße.txt\"\n  linux_nfc = \"café_STRASSE.txt\"\n  puts \"coincide=#{canonical_match?(mac_nfd, linux_nfc)}\"\n  puts \"nfc_chars=#{mac_nfd.normalize_nfc.char_count} nfd_chars=#{mac_nfd.char_count}\"\nend"
    },
    {
      "name": "std.text.fmt",
      "domain": "text",
      "sourceFile": "std/text/fmt.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Relleno consciente del ancho Unicode, formato numérico/radix, tamaños IEC y tablas ASCII.",
      "summary": "Formatea enteros en cualquier base, flotantes fijos o científicos, números agrupados por miles, tamaños en unidades IEC, columnas alineadas por ancho visual Unicode, colecciones `Printable`, pares clave-valor y tablas ASCII, con kernels verificados `pad_needed` y `group_sep_count`.",
      "why": "La interpolación básica basta para valores simples, pero las herramientas CLI, diagnósticos y reportes necesitan volcados hexadecimales/binarios, métricas con decimales fijos, tamaños legibles (`GiB`/`MiB`) y tablas alineadas incluso con texto CJK o acentuado.",
      "when": "Importa `std.text.fmt` para formatear números, tablas de telemetría, líneas clave-valor o informes en texto plano. Si además necesitas colores ANSI, barras de progreso o detección de TTY, combínalo con `std.os.term`.",
      "how": "Las funciones de relleno (`pad_left`, `pad_right`, `pad_center`) y `table` miden el ancho de cada celda con `std.text.unicode.display_width` y calculan el relleno exacto no negativo usando el kernel verificado `pad_needed`. `group_sep_count` verifica la cantidad de separadores para `int_grouped`.",
      "types": [],
      "functions": [
        "pad_needed",
        "group_sep_count",
        "int_radix",
        "hex_u64",
        "bin_u64",
        "oct_u64",
        "float_fixed",
        "int_grouped",
        "bytes_human",
        "sci_f64",
        "pad_left",
        "pad_right",
        "pad_center",
        "join_printable",
        "write_kv!",
        "table"
      ],
      "typeDocs": {},
      "fnDocs": {
        "pad_needed": "Kernel verificado que devuelve el número no negativo de columnas de relleno necesarias para alcanzar `target_width`.",
        "group_sep_count": "Kernel verificado que devuelve el número exacto de separadores de miles requeridos para `digits` dígitos.",
        "int_radix": "Formatea el entero con signo `n` en cualquier base entre 2 y 36.",
        "hex_u64": "Formatea `UInt64` en hexadecimal, usando mayúsculas (`A`–`F`) cuando `upper` es `true`.",
        "bin_u64": "Formatea `UInt64` como cadena binaria de bits.",
        "oct_u64": "Formatea `UInt64` como cadena octal.",
        "float_fixed": "Formatea `Float64` en notación de punto fijo con `prec` dígitos decimales.",
        "sci_f64": "Formatea `Float64` en notación científica (p. ej. `4.20e-04`) con `prec` dígitos fraccionarios.",
        "int_grouped": "Formatea un `Int64` con separador de miles `sep` (p. ej. `\",\"` o `\"_\"`).",
        "bytes_human": "Formatea un conteo de bytes en unidades IEC legibles (`B`, `KiB`, `MiB`, `GiB`, `TiB`).",
        "pad_left": "Alinea `s` a la derecha hasta `width` columnas visuales anteponiendo `ch`.",
        "pad_right": "Alinea `s` a la izquierda hasta `width` columnas visuales añadiendo `ch` al final.",
        "pad_center": "Centra `s` dentro de `width` columnas visuales usando la cadena de relleno `ch`.",
        "join_printable": "Une cualquier `Array[T]` que implemente `Printable` usando el separador `sep`.",
        "write_kv!": "Añade una entrada estructurada `clave=valor` al búfer mutable `buf`.",
        "table": "Renderiza una tabla ASCII con bordes cuyos anchos de columna respetan el ancho visual Unicode."
      },
      "examples": [
        {
          "title": "Reporte de telemetría del sistema en tabla ASCII",
          "caption": "Combina `bytes_human`, `int_grouped`, `float_fixed`, `sci_f64` y `table` para generar un resumen de diagnóstico alineado.",
          "code": "import std.text.fmt\n\n# Genera una tabla de métricas formateada para terminal o logs\ndef build_metrics_report(mem_bytes: UInt64, reqs: Int64, p99_ms: Float64, err_rate: Float64) -> String\n  rows = [\n    [\"Memoria RSS\",  fmt.bytes_human(mem_bytes)],\n    [\"Peticiones\",   fmt.int_grouped(reqs, \",\")],\n    [\"Latencia p99\", \"#{fmt.float_fixed(p99_ms, 2)} ms\"],\n    [\"Tasa error\",   fmt.sci_f64(err_rate, 2)]\n  ]\n  fmt.table([\"Métrica\", \"Valor\"], rows)\nend\n\ndef demo_report\n  puts build_metrics_report(2_684_354_560_u64, 14_820_310, 12.438, 0.00017)\nend"
        },
        {
          "title": "Volcado de registros y línea estructurada clave-valor",
          "caption": "Usa `hex_u64`, `bin_u64`, `pad_left` y `write_kv!` para formatear banderas de bajo nivel y eventos clave-valor.",
          "code": "import std.text.fmt\n\n# Formatea un registro de 64 bits en hexadecimal y sus 8 bits bajos en binario\ndef format_register(name: StrView, reg: UInt64) -> String\n  hex = fmt.pad_left(fmt.hex_u64(reg, true), 8, \"0\")\n  bits = fmt.pad_left(fmt.bin_u64(reg & 0xFF_u64), 8, \"0\")\n  \"#{fmt.pad_right(name, 8, \" \")} 0x#{hex} (low8=#{bits})\"\nend\n\ndef format_event(svc: StrView, status: Int64, bytes: UInt64) -> String\n  mut line = \"\"\n  fmt.write_kv!(mut line, \"servicio\", svc)\n  fmt.write_kv!(mut line, \"estado\", fmt.int_radix(status, 10))\n  fmt.write_kv!(mut line, \"carga\", fmt.bytes_human(bytes))\n  line\nend\n\ndef demo_low_level_fmt\n  puts format_register(\"CR0\", 0x8005_0033_u64)\n  puts format_event(\"ingesta\", 200, 49_152_u64)\nend"
        }
      ],
      "snippet": "import std.text.fmt\n\n# Genera una tabla de métricas formateada para terminal o logs\ndef build_metrics_report(mem_bytes: UInt64, reqs: Int64, p99_ms: Float64, err_rate: Float64) -> String\n  rows = [\n    [\"Memoria RSS\",  fmt.bytes_human(mem_bytes)],\n    [\"Peticiones\",   fmt.int_grouped(reqs, \",\")],\n    [\"Latencia p99\", \"#{fmt.float_fixed(p99_ms, 2)} ms\"],\n    [\"Tasa error\",   fmt.sci_f64(err_rate, 2)]\n  ]\n  fmt.table([\"Métrica\", \"Valor\"], rows)\nend\n\ndef demo_report\n  puts build_metrics_report(2_684_354_560_u64, 14_820_310, 12.438, 0.00017)\nend"
    },
    {
      "name": "std.text.regex",
      "domain": "text",
      "sourceFile": "std/text/regex.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Motor regex Thompson NFA en Demantoid puro con tiempo lineal O(N*M) y cero backtracking ReDoS.",
      "summary": "Compila expresiones regulares en un motor de bytecode Thompson NFA que se ejecuta en tiempo garantizado `O(N*M)`, inmune por construcción al backtracking catastrófico (ReDoS). Soporta anclas, cuantificadores, alternancia, grupos, clases de caracteres y escapes, devolviendo `ParseError` ante sintaxis inválida.",
      "why": "Los motores regex con backtracking pueden congelar servidores durante minutos ante entradas maliciosas como `(a+)+b` sobre `\"aaaa...c\"`. `std.text.regex` elimina el ReDoS desde su arquitectura ofreciendo a la vez extracción, división y anonimización expresivas.",
      "when": "Importa `std.text.regex` para validar tokens estructurados (correos, etiquetas semver, patrones de log), extraer todas las coincidencias, dividir por delimitadores variables o censurar secretos. Compila una sola vez con `Regex.compile` dentro de bucles; usa `std.text.glob` para comodines de rutas.",
      "how": "Los patrones se compilan a arreglos planos de instrucciones NFA (`Regex`) y se simulan avanzando conjuntos de estados activos en paralelo sobre los bytes de entrada sin recursión ni backtracking. El kernel verificado `next_search_pos` garantiza progreso estricto incluso en coincidencias vacías para que `find_all` y `replace_all` siempre terminen.",
      "types": [
        "RegexMatch",
        "Regex"
      ],
      "functions": [
        "next_search_pos",
        "compile",
        "is_match?",
        "find",
        "find_all",
        "replace_all"
      ],
      "typeDocs": {
        "RegexMatch": "Representa una coincidencia regex con desplazamientos en bytes (`start`, `finish`), texto propietario (`text`) y métodos verificados `len`/`empty?`.",
        "Regex": "Autómata Thompson NFA compilado con métodos en tiempo lineal `is_match?`, `find`, `find_all`, `replace`, `replace_all` y `split`."
      },
      "fnDocs": {
        "next_search_pos": "Kernel verificado formalmente que avanza el cursor tras coincidencias vacías o no vacías garantizando terminación.",
        "compile": "Compila el patrón `pat` en un autómata `Regex`, devolviendo `Err(ParseError)` si la sintaxis es inválida.",
        "is_match?": "Ayudante de un solo paso que devuelve `true` si `pat` compila y coincide en algún punto de `text`.",
        "find": "Ayudante de un solo paso que devuelve el primer `RegexMatch` de `pat` en `text`, o `None`.",
        "find_all": "Ayudante de un solo paso que devuelve todas las coincidencias no solapadas de `pat` en `text`.",
        "replace_all": "Ayudante de un solo paso que sustituye cada coincidencia de `pat` en `text` por `repl`.",
        "Regex#compile": "Compila `pat` en un autómata `Regex` reutilizable o devuelve `ParseError`.",
        "Regex#is_match?": "Devuelve `true` si el patrón compilado coincide en algún punto dentro de `text`.",
        "Regex#find": "Devuelve el primer `RegexMatch` de izquierda a derecha en `text`, o `None`.",
        "Regex#find_all": "Devuelve todas las coincidencias no solapadas en `text` en orden.",
        "Regex#replace": "Reemplaza únicamente la primera coincidencia en `text` por `repl`.",
        "Regex#replace_all": "Reemplaza todas las coincidencias no solapadas en `text` por `repl`.",
        "Regex#split": "Divide `text` en cada coincidencia del patrón compilado.",
        "RegexMatch#len": "Longitud en bytes verificada formalmente de la coincidencia (`finish - start`).",
        "RegexMatch#empty?": "Predicado verificado formalmente que devuelve `true` cuando `start == finish`.",
        "RegexMatch#as_str": "Devuelve una vista `StrView` sin copias de la subcadena coincidente."
      },
      "examples": [
        {
          "title": "Reutilización de regex compilado para extracción y censura en logs",
          "caption": "Compila patrones una sola vez con `Regex.compile`, extrae versiones semver con `find_all` y censura tokens hexadecimales en tiempo lineal.",
          "code": "import std.text.regex\nimport std.error\n\n# Extrae versiones y censura tokens sensibles en una línea de auditoría\ndef sanitize_audit_log(log_text: StrView) -> Result[(Array[String], String), ParseError]\n  ver_re = try Regex.compile(r\"v\\d+\\.\\d+\\.\\d+\")\n  tok_re = try Regex.compile(r\"tok_[0-9a-fA-F]+\")\n  versions: Array[String] = []\n  for m in ver_re.find_all(log_text)\n    versions.push!(m.as_str.to_string)\n  end\n  redacted = tok_re.replace_all(log_text, \"tok_REDACTED\")\n  Ok((versions, redacted))\nend\n\ndef demo_log_scrub -> Result[Unit, ParseError]\n  sample = \"despliegue v1.4.2 auth=tok_9f3a81c0 mejora v1.5.0\"\n  (vers, clean) = try sanitize_audit_log(sample)\n  puts \"versiones=#{vers.size} limpio=#{clean}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Validación con anclas y división por delimitadores variables",
          "caption": "Valida identificadores estrictos con `^`/`$` y divide listas con separadores irregulares usando `Regex#split`.",
          "code": "import std.text.regex\nimport std.error\n\n# Divide una lista de etiquetas y conserva solo identificadores válidos\ndef parse_tag_list(raw: StrView) -> Result[Array[String], ParseError]\n  sep_re = try Regex.compile(r\"[\\s,;]+\")\n  id_re  = try Regex.compile(r\"^[a-z][a-z0-9_-]*$\")\n  valid: Array[String] = []\n  for part in sep_re.split(raw)\n    if id_re.is_match?(part)\n      valid.push!(part)\n    end\n  end\n  Ok(valid)\nend\n\ndef demo_tags -> Result[Unit, ParseError]\n  tags = try parse_tag_list(\"web, api-v2;  ETIQUETA_MAL   cache_1\")\n  puts \"etiquetas_validas=#{tags.size}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.text.regex\nimport std.error\n\n# Extrae versiones y censura tokens sensibles en una línea de auditoría\ndef sanitize_audit_log(log_text: StrView) -> Result[(Array[String], String), ParseError]\n  ver_re = try Regex.compile(r\"v\\d+\\.\\d+\\.\\d+\")\n  tok_re = try Regex.compile(r\"tok_[0-9a-fA-F]+\")\n  versions: Array[String] = []\n  for m in ver_re.find_all(log_text)\n    versions.push!(m.as_str.to_string)\n  end\n  redacted = tok_re.replace_all(log_text, \"tok_REDACTED\")\n  Ok((versions, redacted))\nend\n\ndef demo_log_scrub -> Result[Unit, ParseError]\n  sample = \"despliegue v1.4.2 auth=tok_9f3a81c0 mejora v1.5.0\"\n  (vers, clean) = try sanitize_audit_log(sample)\n  puts \"versiones=#{vers.size} limpio=#{clean}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.text.glob",
      "domain": "text",
      "sourceFile": "std/text/glob.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Emparejador glob iterativo O(P*T) sin ReDoS con soporte para *, ?, clases de caracteres y ** recursivo.",
      "summary": "Empareja rutas y cadenas frente a patrones glob estilo shell (`*`, `?`, `[abc]`, `[a-z]`, `[!a-z]` y `**` / `**/`) en tiempo acotado `O(P*T)` sin backtracking recursivo, respaldado por kernels verificados de rango y avance.",
      "why": "Las herramientas de compilación, linters, archivos de exclusión (`.gitignore`) y ejecutores de pruebas necesitan comodines de rutas con directorios recursivos (`**/*.dm`) sin la verbosidad de las regex ni los riesgos de desbordamiento de pila o ReDoS de implementaciones recursivas.",
      "when": "Importa `std.text.glob` para comprobar o filtrar rutas de archivo, listas de exclusión o objetivos de compilación. Combínalo con `std.io.fs.walk` para filtrado recursivo en disco; elige `std.text.regex` si necesitas alternancia o extracción de texto.",
      "how": "El emparejador ejecuta un bucle iterativo sobre los bytes del patrón y el texto en tiempo `O(P*T)` en el peor caso y con cero recursión. Las comprobaciones de rango (`glob_in_char_range?`) y el avance seguro del cursor (`glob_next_pos`) son kernels totales verificados formalmente.",
      "types": [],
      "functions": [
        "glob_in_char_range?",
        "glob_next_pos",
        "match?",
        "filter"
      ],
      "typeDocs": {},
      "fnDocs": {
        "glob_in_char_range?": "Kernel verificado que comprueba si el byte `ch` pertenece al rango inclusivo de clase `[lo, hi]`.",
        "glob_next_pos": "Kernel verificado que avanza el cursor `pos` de forma segura dentro de `[0, len]` sin desbordar.",
        "match?": "Devuelve `true` si `text` coincide con el patrón glob `pattern` (soporta `*`, `?`, `[...]`, `[!...]` y `**`).",
        "filter": "Devuelve un nuevo `Array[String]` con los elementos de `items` que coinciden con `pattern`."
      },
      "examples": [
        {
          "title": "Filtrado de archivos fuente y reglas de exclusión",
          "caption": "Selecciona archivos fuente con `glob.filter` mientras descarta artefactos generados con `glob.match?`.",
          "code": "import std.text.glob\n\n# Selecciona fuentes .dm excluyendo archivos autogenerados\ndef select_build_inputs(paths: Array[String]) -> Array[String]\n  candidates = glob.filter(\"src/**/*.dm\", paths)\n  out: Array[String] = []\n  for p in candidates\n    next if glob.match?(\"src/**/generated_*.dm\", p)\n    out.push!(p)\n  end\n  out\nend\n\ndef demo_glob_filter\n  repo = [\n    \"src/main.dm\",\n    \"src/net/http.dm\",\n    \"src/net/generated_routes.dm\",\n    \"tests/http_test.dm\"\n  ]\n  selected = select_build_inputs(repo)\n  puts \"seleccionados=#{selected.size}\"\n  for s in selected\n    puts \"  #{s}\"\n  end\nend"
        },
        {
          "title": "Clasificación de fragmentos de log con clases de caracteres",
          "caption": "Usa `?`, `[0-9]` y clases negadas `[!...]` para validar nombres de archivos de log versionados.",
          "code": "import std.text.glob\n\n# Filtra fragmentos de log activos con clases de caracteres\ndef active_shard_files(entries: Array[String]) -> Array[String]\n  out: Array[String] = []\n  for name in entries\n    if glob.match?(\"events-202?-0[1-9].log\", name) && !glob.match?(\"*[!a-z0-9.-]*\", name)\n      out.push!(name)\n    end\n  end\n  out\nend\n\ndef demo_shards\n  files = [\"events-2026-04.log\", \"events-2026-12.log\", \"events-2026-05.tmp\", \"events-2026-07.log\"]\n  matched = active_shard_files(files)\n  puts \"fragmentos_activos=#{matched.size}\"\nend"
        }
      ],
      "snippet": "import std.text.glob\n\n# Selecciona fuentes .dm excluyendo archivos autogenerados\ndef select_build_inputs(paths: Array[String]) -> Array[String]\n  candidates = glob.filter(\"src/**/*.dm\", paths)\n  out: Array[String] = []\n  for p in candidates\n    next if glob.match?(\"src/**/generated_*.dm\", p)\n    out.push!(p)\n  end\n  out\nend\n\ndef demo_glob_filter\n  repo = [\n    \"src/main.dm\",\n    \"src/net/http.dm\",\n    \"src/net/generated_routes.dm\",\n    \"tests/http_test.dm\"\n  ]\n  selected = select_build_inputs(repo)\n  puts \"seleccionados=#{selected.size}\"\n  for s in selected\n    puts \"  #{s}\"\n  end\nend"
    },
    {
      "name": "std.io",
      "domain": "io",
      "sourceFile": "std/io.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Traits componibles Reader, Writer y Seeker, adaptadores RAII con búfer, Cursor y flujos de consola.",
      "summary": "Define la base de E/S componible de Demantoid: traits `Reader`, `Writer` y `Seeker` (`SeekFrom`), algoritmos genéricos (`read_all!`, `read_exact!`, `read_to_string!`, `write_all!`, `copy!`), adaptadores con búfer (`BufReader[R]`, `BufWriter[W]` con vaciado RAII en `Drop`), `Cursor` en memoria y manejadores `Stdin`/`Stdout`/`Stderr`.",
      "why": "Escribir rutas de código distintas para archivos, tuberías, sockets y memoria duplica lógica y dificulta las pruebas unitarias. Los traits componibles permiten que algoritmos, parsers y loggers funcionen igual sobre `File`, `OwnedFd`, `Cursor` o `BufWriter`.",
      "when": "Importa `std.io` al escribir funciones genéricas de streaming (`[R: Reader]`, `[W: Writer]`), envolver archivos o descriptores en `BufReader`/`BufWriter` para lecturas por línea o escrituras agrupadas, probar pipelines en memoria con `Cursor` o acceder directamente a la consola.",
      "how": "`BufReader[R]` y `BufWriter[W]` toman propiedad (`take inner`) y acotan el tamaño del búfer con el kernel verificado `buf_cap_clamp` (8 KiB por defecto). `BufWriter[W]` implementa `Drop` para vaciar automáticamente los bytes pendientes al salir del ámbito, y `Cursor` mantiene `@pos >= 0` junto al kernel verificado `seek_target`.",
      "types": [
        "SeekFrom",
        "Reader",
        "Writer",
        "Seeker",
        "BufReader",
        "BufWriter",
        "Cursor",
        "Stdin",
        "Stdout",
        "Stderr"
      ],
      "functions": [
        "buf_cap_clamp",
        "seek_target",
        "read_all!",
        "read_exact!",
        "read_to_string!",
        "write_all!",
        "copy!",
        "stdin",
        "stdout",
        "stderr",
        "stdin_read_line",
        "stdin_read_all",
        "eprint_str",
        "stdout_flush!",
        "stderr_flush!"
      ],
      "typeDocs": {
        "SeekFrom": "Enum algebraico de origen de desplazamiento: `Start(offset)`, `Current(delta)` o `End(delta)`.",
        "Reader": "Trait base de lectura que requiere `read!(mut buf, max_len) -> Result[Int64, IoError]`.",
        "Writer": "Trait base de escritura que requiere `write!(data: Bytes) -> Result[Int64, IoError]` y `flush!`.",
        "Seeker": "Trait de posicionamiento aleatorio que requiere `seek!(pos: SeekFrom) -> Result[Int64, IoError]`.",
        "BufReader": "Lector genérico con búfer sobre cualquier `R: Reader`, con lectura por líneas y delimitadores (`read_line!`, `read_until!`, `read_byte!`).",
        "BufWriter": "Escritor genérico con búfer sobre cualquier `W: Writer` que agrupa escrituras pequeñas y vacía en `impl Drop`.",
        "Cursor": "Búfer en memoria que implementa `Reader`, `Writer` y `Seeker` para pruebas y streaming sin llamadas al SO.",
        "Stdin": "Manejador de entrada estándar que implementa `Reader` más ayudantes `read_line` y `read_all`.",
        "Stdout": "Manejador de salida estándar que implementa `Writer` más `write_str!`.",
        "Stderr": "Manejador de error estándar que implementa `Writer` más `write_str!`."
      },
      "fnDocs": {
        "buf_cap_clamp": "Kernel verificado formalmente que acota la capacidad solicitada del búfer a un rango seguro.",
        "seek_target": "Kernel verificado que calcula el destino acotado de un desplazamiento a partir de origen, posición, longitud y delta.",
        "read_all!": "Lee completamente cualquier `Reader` hasta EOF en un `Array[UInt8]`.",
        "read_exact!": "Lee exactamente `count` bytes de cualquier `Reader` o devuelve `IoError` por EOF inesperado.",
        "read_to_string!": "Lee completamente cualquier `Reader` hasta EOF devolviendo un `String` propietario.",
        "write_all!": "Itera sobre `write!` hasta escribir todos los bytes de `data` en `w` o devolver error.",
        "copy!": "Transfiere todos los bytes desde cualquier `Reader` hacia cualquier `Writer` devolviendo el total copiado.",
        "BufReader#new": "Envuelve `take inner` en un `BufReader` con búfer interno de 8 KiB por defecto.",
        "BufReader#read_line!": "Lee una línea eliminando el salto final `\\n` o `\\r\\n`; devuelve `Ok(None)` en EOF.",
        "BufReader#read_all_lines!": "Lee todas las líneas restantes del flujo con búfer en un `Array[String]`.",
        "BufWriter#new": "Envuelve `take inner` en un `BufWriter` de 8 KiB con vaciado automático en `Drop`.",
        "BufWriter#write_line!": "Escribe `s` seguido de un salto de línea (`\\n`) en el escritor con búfer.",
        "Cursor#from_str": "Crea un `Cursor` en memoria legible y reposicionable inicializado desde `StrView` `s`.",
        "Cursor#seek!": "Desplaza la posición del cursor según `SeekFrom` usando comprobaciones verificadas.",
        "eprint_str": "Escribe una cadena directamente en la salida de error estándar sin añadir salto de línea."
      },
      "examples": [
        {
          "title": "Filtro genérico de flujos sobre cualquier Reader y Writer",
          "caption": "Muestra un pipeline reutilizable parametrizado por `[R: Reader, W: Writer]` probado en memoria con `Cursor`.",
          "code": "import std.io\nimport std.error\n\n# Copia solo líneas no vacías entre cualquier Reader y cualquier Writer\ndef copy_non_empty_lines![R: Reader, W: Writer](take src: R, take dst: W) -> Result[Int64, IoError]\n  br = BufReader[R].new(take src)\n  bw = BufWriter[W].new(take dst)\n  mut kept = 0\n  while true\n    match try br.read_line!\n      when Some(line)\n        if !line.empty?\n          try bw.write_line!(line)\n          kept += 1\n        end\n      when None then break\n    end\n  end\n  try bw.flush!\n  Ok(kept)\nend\n\ndef demo_filter -> Result[Int64, IoError]\n  input = Cursor.from_str(\"alfa\\n\\nbeta\\n\\ngamma\\n\")\n  output = Cursor.new\n  copy_non_empty_lines!(take input, take output)\nend"
        },
        {
          "title": "Acceso aleatorio con SeekFrom y lectura exacta en Cursor",
          "caption": "Usa `Cursor`, `SeekFrom`, `io.read_exact!` e `io.copy!` para inspeccionar una carga binaria en memoria.",
          "code": "import std.io\nimport std.error\n\n# Lee una cabecera fija de 4 bytes y copia el resto a otro Cursor\ndef inspect_payload(raw: StrView) -> Result[(Int64, String), IoError]\n  mut cur = Cursor.from_str(raw)\n  hdr = try io.read_exact!(mut cur, 4)\n  _ = try cur.seek!(SeekFrom::Start(4))\n  mut sink = Cursor.new\n  copied = try io.copy!(mut cur, mut sink)\n  puts \"bytes_cabecera=#{hdr.size} copiados=#{copied}\"\n  Ok((copied, sink.to_string))\nend\n\ndef demo_seek -> Result[Unit, IoError]\n  (n, body) = try inspect_payload(\"HDR1cuerpo-util\")\n  puts \"n=#{n} cuerpo=#{body}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.io\nimport std.error\n\n# Copia solo líneas no vacías entre cualquier Reader y cualquier Writer\ndef copy_non_empty_lines![R: Reader, W: Writer](take src: R, take dst: W) -> Result[Int64, IoError]\n  br = BufReader[R].new(take src)\n  bw = BufWriter[W].new(take dst)\n  mut kept = 0\n  while true\n    match try br.read_line!\n      when Some(line)\n        if !line.empty?\n          try bw.write_line!(line)\n          kept += 1\n        end\n      when None then break\n    end\n  end\n  try bw.flush!\n  Ok(kept)\nend\n\ndef demo_filter -> Result[Int64, IoError]\n  input = Cursor.from_str(\"alfa\\n\\nbeta\\n\\ngamma\\n\")\n  output = Cursor.new\n  copy_non_empty_lines!(take input, take output)\nend"
    },
    {
      "name": "std.io.bytes",
      "domain": "io",
      "sourceFile": "std/io/bytes.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Utilidades Bytes sin copias y ByteBuf dinámico para tramas binarias endian-safe y varints LEB128.",
      "summary": "Combina utilidades `Bytes` sin copias (`eq?`, `starts_with?`, `index_of`, `compare`, `hexdump`, códecs ZigZag) con el búfer binario dinámico `ByteBuf` para lecturas/escrituras de 16/32/64 bits big/little-endian, varints LEB128 y decodificación secuencial verificada con `slice_len` y `varint_len_u64`.",
      "why": "Los protocolos de red, formatos binarios y tramas RPC exigen orden de bytes exacto, varints compactos y decodificación con control de límites sin aritmética manual propensa a desbordamientos. `ByteBuf` combina almacenamiento y cursor de lectura mientras `Bytes` inspecciona búferes sin copiar.",
      "when": "Importa `std.io.bytes` al serializar o parsear protocolos binarios, cabeceras de paquetes, varints LEB128 estilo protobuf o inspeccionar cargas crudas con `hexdump`. Para primitivas de orden de bytes `no_alloc` en entornos embebidos, usa `std.core.endian`.",
      "how": "`ByteBuf` envuelve un `Array[UInt8]` contiguo y un cursor secuencial (`rpos`), exponiendo vistas sin copias (`as_bytes`, `unread_bytes`) y devolviendo `Result[T, IoError]` en cada `read_*!` ante truncamiento. `varint_len_u64` está verificado formalmente para devolver 1–10 bytes en todo `UInt64`, y `zigzag_encode_i64`/`zigzag_decode_i64` compactan enteros con signo cercanos a cero.",
      "types": [
        "ByteBuf"
      ],
      "functions": [
        "slice_len",
        "varint_len_u64",
        "eq?",
        "starts_with?",
        "ends_with?",
        "index_of",
        "count",
        "compare",
        "to_string",
        "hexdump",
        "zigzag_encode_i64",
        "zigzag_decode_i64"
      ],
      "typeDocs": {
        "ByteBuf": "Búfer binario extensible con cursor de lectura secuencial que soporta enteros con endianness explícito, varints LEB128/ZigZag, vistas sin copias y lecturas con comprobación de límites."
      },
      "fnDocs": {
        "slice_len": "Kernel verificado que calcula la longitud segura del corte `[start, end_pos)` acotado a `len`.",
        "varint_len_u64": "Kernel verificado que devuelve la longitud exacta en bytes LEB128 sin signo (siempre en `1..=10`) para todo `UInt64`.",
        "eq?": "Compara dos vistas `Bytes` por igualdad exacta byte a byte.",
        "starts_with?": "Devuelve `true` si `data` comienza con la secuencia `prefix`.",
        "ends_with?": "Devuelve `true` si `data` termina con la secuencia `suffix`.",
        "index_of": "Busca el primer índice del byte `needle` en `hay`, devolviendo `None` si no aparece.",
        "count": "Cuenta las apariciones del byte `needle` en `hay`.",
        "compare": "Compara lexicográficamente dos vistas `Bytes`, devolviendo `Int64` negativo, cero o positivo.",
        "hexdump": "Formatea `Bytes` en un volcado clásico hexadecimal + ASCII de `width` bytes por fila.",
        "zigzag_encode_i64": "Mapea enteros `Int64` con signo cercanos a cero a valores `UInt64` pequeños para codificación varint compacta.",
        "zigzag_decode_i64": "Invierte `zigzag_encode_i64`, recuperando el `Int64` con signo original.",
        "ByteBuf#with_capacity": "Crea un `ByteBuf` vacío con capacidad preasignada de `cap` bytes.",
        "ByteBuf#push_be_u32!": "Añade un entero sin signo de 32 bits en orden big-endian (orden de red).",
        "ByteBuf#push_varint!": "Codifica y añade un entero sin signo de 64 bits en formato varint LEB128.",
        "ByteBuf#push_varint_i64!": "Codifica con ZigZag y añade un entero con signo de 64 bits como varint compacto.",
        "ByteBuf#read_be_u32!": "Lee un `UInt32` big-endian en el cursor actual o devuelve `IoError` si faltan bytes.",
        "ByteBuf#read_varint!": "Decodifica un varint LEB128 sin signo en el cursor actual verificando EOF y desbordamiento.",
        "ByteBuf#as_bytes": "Devuelve una vista `Bytes` sin copias sobre todos los bytes escritos en el búfer.",
        "ByteBuf#unread_bytes": "Devuelve una vista `Bytes` sin copias solo sobre los bytes aún no consumidos por `read_*!`."
      },
      "examples": [
        {
          "title": "Códec de tramas binarias de telemetría (Big-Endian + Varints)",
          "caption": "Codifica un registro binario con firma mágica, secuencia varint, delta con signo y nombre prefijado por longitud, y lo decodifica comprobando límites.",
          "code": "import std.io.bytes\nimport std.error\n\n# Serializa una trama binaria compacta de telemetría\ndef encode_telemetry(seq: UInt64, temp_delta: Int64, sensor: StrView) -> ByteBuf\n  buf = ByteBuf.with_capacity(64)\n  buf.push_be_u16!(0xD001_u16)\n  buf.push_varint!(seq)\n  buf.push_varint_i64!(temp_delta)\n  buf.push_varint!(sensor.size.to_u64)\n  buf.push_str!(sensor)\n  buf\nend\n\ndef decode_telemetry(mut buf: ByteBuf) -> Result[(UInt16, UInt64, Int64, String), IoError]\n  magic = try buf.read_be_u16!\n  seq   = try buf.read_varint!\n  delta = try buf.read_varint_i64!\n  slen  = try buf.read_varint!\n  name  = try buf.read_string!(slen.to_i64)\n  Ok((magic, seq, delta, name))\nend\n\ndef demo_frame -> Result[Unit, IoError]\n  mut pkt = encode_telemetry(4096_u64, -15, \"rack-04\")\n  (magic, seq, delta, name) = try decode_telemetry(mut pkt)\n  puts \"magia=#{magic} seq=#{seq} delta=#{delta} sensor=#{name}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Inspección de firmas sin copias y volcado hexadecimal",
          "caption": "Verifica prefijos mágicos con `bytes.starts_with?`, localiza delimitadores con `bytes.index_of` e imprime un `hexdump` de diagnóstico.",
          "code": "import std.io.bytes\n\n# Inspecciona cabecera y genera un volcado hexadecimal de diagnóstico\ndef inspect_packet(raw: Bytes)\n  is_dm  = bytes.starts_with?(raw, \"DMv1\".as_bytes)\n  sep_at = bytes.index_of(raw, 0_u8)\n  zeros  = bytes.count(raw, 0_u8)\n  puts \"dm_v1=#{is_dm} ceros=#{zeros} primer_nul=#{sep_at ?? -1}\"\n  puts bytes.hexdump(raw, 16)\nend\n\ndef demo_sniff\n  buf = ByteBuf.from_str(\"DMv1\")\n  buf.push_u8!(0_u8)\n  buf.push_le_u32!(1024_u32)\n  inspect_packet(buf.as_bytes)\nend"
        }
      ],
      "snippet": "import std.io.bytes\nimport std.error\n\n# Serializa una trama binaria compacta de telemetría\ndef encode_telemetry(seq: UInt64, temp_delta: Int64, sensor: StrView) -> ByteBuf\n  buf = ByteBuf.with_capacity(64)\n  buf.push_be_u16!(0xD001_u16)\n  buf.push_varint!(seq)\n  buf.push_varint_i64!(temp_delta)\n  buf.push_varint!(sensor.size.to_u64)\n  buf.push_str!(sensor)\n  buf\nend\n\ndef decode_telemetry(mut buf: ByteBuf) -> Result[(UInt16, UInt64, Int64, String), IoError]\n  magic = try buf.read_be_u16!\n  seq   = try buf.read_varint!\n  delta = try buf.read_varint_i64!\n  slen  = try buf.read_varint!\n  name  = try buf.read_string!(slen.to_i64)\n  Ok((magic, seq, delta, name))\nend\n\ndef demo_frame -> Result[Unit, IoError]\n  mut pkt = encode_telemetry(4096_u64, -15, \"rack-04\")\n  (magic, seq, delta, name) = try decode_telemetry(mut pkt)\n  puts \"magia=#{magic} seq=#{seq} delta=#{delta} sensor=#{name}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.io.fs",
      "domain": "io",
      "sourceFile": "std/io/fs.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "File RAII, OpenOptions, bloqueos flock, escrituras atómicas seguras, recorrido recursivo y TempDir/TempFile.",
      "summary": "Módulo completo de sistema de archivos basado en recursos RAII deterministas (`File`, `TempFile`, `TempDir`) con `IoError` portable, integración con `Reader`/`Writer`/`Seeker`, bloqueos `flock`, escritura atómica `write_atomic`, metadatos (`stat`/`lstat`), enlaces simbólicos y recorrido recursivo `walk`.",
      "why": "Los descriptores fugados, las escrituras parciales tras un corte eléctrico y los directorios temporales huérfanos son fallos clásicos en sistemas. `std.io.fs` garantiza limpieza determinista vía `impl Drop`, escritura atómica escribir-fsync-renombrar y manejo explícito de `Result[T, IoError]`.",
      "when": "Importa `std.io.fs` para leer o escribir archivos, guardar configuración o estado atómicamente (`write_str_atomic`), coordinar acceso multiproceso con `lock_exclusive!`, recorrer directorios o crear espacios temporales autolimpiables (`TempDir`, `TempFile`). Combínalo con `std.io.path` para rutas seguras.",
      "how": "`File`, `TempFile` y `TempDir` implementan `Drop`: `File` cierra su descriptor del SO, `TempFile` cierra y elimina el archivo salvo que se llame a `.keep!`, y `TempDir` borra recursivamente su carpeta salvo `.keep!`. `write_atomic` crea un temporal único en el mismo directorio (`O_CREAT | O_EXCL`), escribe, ejecuta `fsync`, cierra y renombra atómicamente; `clamp_mode` es un kernel verificado de permisos.",
      "types": [
        "FileType",
        "Metadata",
        "DirEntry",
        "WalkEntry",
        "OpenOptions",
        "File",
        "TempFile",
        "TempDir"
      ],
      "functions": [
        "clamp_mode",
        "read_bytes",
        "read_string",
        "write_bytes",
        "write_string",
        "write_atomic",
        "write_str_atomic",
        "append_string",
        "copy_file",
        "remove_file",
        "rename",
        "stat",
        "lstat",
        "exists?",
        "is_file?",
        "is_dir?",
        "is_symlink?",
        "mkdir",
        "mkdir_all",
        "rmdir",
        "read_dir",
        "remove_dir_all",
        "walk",
        "symlink",
        "read_link",
        "realpath",
        "chmod"
      ],
      "typeDocs": {
        "FileType": "Enum algebraico que clasifica entradas del sistema de archivos: `Regular`, `Dir`, `Symlink`, `Other` o `Missing`.",
        "Metadata": "Metadatos devueltos por `stat`/`lstat` con `file_type`, `size`, `mode`, marcas de tiempo, `uid`, `gid` e `inode`.",
        "DirEntry": "Entrada individual devuelta por `read_dir` con `name`, ruta completa `path` y `file_type`.",
        "WalkEntry": "Entrada de recorrido recursivo devuelta por `walk` con `path`, `name`, profundidad `depth` y `file_type`.",
        "OpenOptions": "Constructor fluido para configurar banderas de lectura, escritura, anexado, creación exclusiva, truncado y modo POSIX.",
        "File": "Manejador RAII de archivo del SO (`impl Drop`) que implementa `Reader`, `Writer` y `Seeker` además de `sync!`, `truncate!` y bloqueos `flock`.",
        "TempFile": "Archivo temporal único RAII que se cierra y borra automáticamente al salir del ámbito salvo llamada a `.keep!`.",
        "TempDir": "Directorio temporal único RAII que se elimina recursivamente al salir del ámbito salvo llamada a `.keep!`."
      },
      "fnDocs": {
        "clamp_mode": "Kernel verificado formalmente que acota bits de permisos POSIX a `0..=0o7777`.",
        "read_bytes": "Lee un archivo completo en un `Array[UInt8]` en una sola llamada.",
        "read_string": "Lee un archivo completo en un `String` propietario en una sola llamada.",
        "write_bytes": "Crea o trunca `p` y escribe todos los bytes de `data`.",
        "write_string": "Crea o trunca `p` y escribe `content`.",
        "write_atomic": "Escritura atómica resistente a fallos: escribe en un temporal único en el mismo directorio, ejecuta fsync, cierra y renombra sobre `p`.",
        "write_str_atomic": "Escritura atómica de cadenas respaldada por `write_atomic`.",
        "append_string": "Abre `p` en modo anexado (creándolo si no existe) y añade `content`.",
        "stat": "Consulta los metadatos de `p` siguiendo enlaces simbólicos.",
        "lstat": "Consulta los metadatos de `p` sin seguir el enlace simbólico final.",
        "mkdir_all": "Crea recursivamente el directorio `p` y los padres faltantes con permisos `mode`.",
        "read_dir": "Lista los hijos inmediatos del directorio `p` como `Array[DirEntry]`.",
        "walk": "Recorre recursivamente `root` hasta `max_depth` niveles devolviendo `Array[WalkEntry]`.",
        "File#open": "Abre un archivo existente para lectura con gestión RAII del descriptor.",
        "File#lock_exclusive!": "Adquiere un bloqueo exclusivo consultivo (`flock`) sobre el archivo abierto.",
        "File#sync!": "Sincroniza los búferes del SO y metadatos a almacenamiento durable (`fsync`).",
        "OpenOptions#open": "Abre o crea `p` aplicando las banderas configuradas en el constructor.",
        "TempDir#create": "Crea un directorio temporal único autolimpiable con el prefijo indicado."
      },
      "examples": [
        {
          "title": "Persistencia atómica de configuración dentro de un TempDir autolimpiable",
          "caption": "Usa `TempDir.create`, `write_str_atomic`, `stat` y `walk` para guardar configuración de forma atómica con limpieza automática.",
          "code": "import std.io.fs\nimport std.error\n\n# Guarda configuración atómicamente dentro de un TempDir con limpieza RAII\ndef save_and_inspect_config -> Result[String, IoError]\n  dir = try TempDir.create(\"dm_cfg_\")\n  cfg = dir.child_path(\"settings.toml\")\n  try fs.write_str_atomic(cfg, \"workers = 4\\nlog_level = \\\"info\\\"\\n\")\n  meta = try fs.stat(cfg)\n  tree = try fs.walk(dir.dir_path, 3)\n  puts \"tam=#{meta.size} solo_lectura=#{meta.readonly?} entradas=#{tree.size}\"\n  fs.read_string(cfg)\nend"
        },
        {
          "title": "Bloqueo exclusivo de archivo y registro con OpenOptions",
          "caption": "Abre un archivo diario con `OpenOptions`, adquiere un bloqueo exclusivo `flock`, escribe, ejecuta `sync!` y libera automáticamente al salir.",
          "code": "import std.io.fs\nimport std.error\n\n# Anexa un registro protegido por bloqueo exclusivo y fsync\ndef append_locked_record(log_path: StrView, record: StrView) -> Result[Int64, IoError]\n  opts = OpenOptions.new.write(true).create(true).append(true).mode(0o640_i32)\n  f = try opts.open(log_path)\n  try f.lock_exclusive!\n  written = try f.write_str!(\"#{record}\\n\")\n  try f.sync!\n  try f.unlock!\n  Ok(written)\nend"
        }
      ],
      "snippet": "import std.io.fs\nimport std.error\n\n# Guarda configuración atómicamente dentro de un TempDir con limpieza RAII\ndef save_and_inspect_config -> Result[String, IoError]\n  dir = try TempDir.create(\"dm_cfg_\")\n  cfg = dir.child_path(\"settings.toml\")\n  try fs.write_str_atomic(cfg, \"workers = 4\\nlog_level = \\\"info\\\"\\n\")\n  meta = try fs.stat(cfg)\n  tree = try fs.walk(dir.dir_path, 3)\n  puts \"tam=#{meta.size} solo_lectura=#{meta.readonly?} entradas=#{tree.size}\"\n  fs.read_string(cfg)\nend"
    },
    {
      "name": "std.io.path",
      "domain": "io",
      "sourceFile": "std/io/path.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Corte de rutas sin copias, normalización, tipo FilePath y guardas anti-traversal verificadas formalmente.",
      "summary": "Manipulación segura y multiplataforma de rutas con extractores `StrView` sin copias (`dirname`, `basename`, `extname`, `stem`), normalización léxica, `relative_to`, `expand_tilde`, el tipo propietario `FilePath` (`Printable`, `Equatable`, `Hashable`) y la guarda anti-traversal `is_within_root?` respaldada por kernels verificados.",
      "why": "Concatenar rutas manualmente falla con barras duplicadas, separadores de Windows frente a POSIX y—peor aún—ataques de salto de directorio `../../etc/passwd` o confusión de prefijos (`/srv/app2` coincidiendo con `/srv/app`). `std.io.path` previene tanto errores ergonómicos como vulnerabilidades de traversal.",
      "when": "Importa `std.io.path` al construir rutas de archivo, extraer nombres base o extensiones, normalizar rutas proporcionadas por usuarios o confinar servidores de archivos estáticos y extractores con `is_within_root?`. Usa `std.io.fs.realpath` si además necesitas resolver symlinks en disco.",
      "how": "Los extractores (`dirname`, `basename`, `extname`, `stem`) cortan directamente el `StrView` de entrada sin asignar heap. `is_within_root?` se apoya en dos kernels totales verificados: `depth_step` (detecta escapes con `..`) y `prefix_within?` (garantiza separación por barra para que `/srv/app2` nunca quede dentro de `/srv/app`).",
      "types": [
        "FilePath"
      ],
      "functions": [
        "depth_step",
        "prefix_within?",
        "sep",
        "sep",
        "separator",
        "list_sep",
        "list_sep",
        "is_sep?",
        "is_native_sep?",
        "is_native_sep?",
        "has_windows_drive?",
        "is_unc?",
        "to_posix",
        "absolute?",
        "relative?",
        "join",
        "join3",
        "join_all",
        "dirname",
        "dirname",
        "basename",
        "basename",
        "extname",
        "stem",
        "with_ext",
        "has_ext?",
        "normalize",
        "split_components",
        "is_within_root?",
        "relative_to",
        "expand_tilde"
      ],
      "typeDocs": {
        "FilePath": "Tipo de ruta propietario que implementa `Printable`, `Equatable` y `Hashable`, con métodos fluidos `join`, `parent`, `with_ext`, `normalize` y vistas sin copias `stem`/`ext`/`file_name`."
      },
      "fnDocs": {
        "depth_step": "Kernel verificado que actualiza la profundidad relativa para `.`, componentes normales y `..` (devolviendo `-1` si escapa).",
        "prefix_within?": "Guarda verificada de frontera que prueba que el destino coincide exactamente con `root` o sigue tras un separador.",
        "join": "Une dos segmentos de ruta limpiamente sin barras duplicadas (devuelve `b` si `b` es absoluta).",
        "join_all": "Une un arreglo de componentes en una sola cadena de ruta.",
        "dirname": "Devuelve un `StrView` sin copias con el directorio padre de `p`.",
        "basename": "Devuelve un `StrView` sin copias con el componente final de la ruta.",
        "extname": "Devuelve un `StrView` sin copias con la extensión incluyendo el punto inicial (o vacío).",
        "stem": "Devuelve un `StrView` sin copias con el nombre del archivo sin su extensión final.",
        "with_ext": "Devuelve una nueva ruta sustituyendo su extensión por `ext`.",
        "normalize": "Colapsa léxicamente `.`, `..` y separadores redundantes en una ruta canónica.",
        "is_within_root?": "Guarda verificada anti-path-traversal que devuelve `true` solo si `target` permanece estrictamente dentro de `root`.",
        "relative_to": "Calcula la ruta relativa desde `base` hasta `target`, o `None` si no son comparables.",
        "expand_tilde": "Reemplaza un `~` o `~/` inicial por el directorio `home` indicado.",
        "to_posix": "Convierte barras invertidas estilo Windows a barras POSIX `/`.",
        "FilePath#of": "Construye un `FilePath` propietario a partir de un `StrView`.",
        "FilePath#join": "Devuelve un nuevo `FilePath` añadiendo `part`.",
        "FilePath#with_ext": "Devuelve un nuevo `FilePath` reemplazando su extensión por `new_ext`."
      },
      "examples": [
        {
          "title": "Resolvedor confinado de archivos estáticos (anti-path-traversal)",
          "caption": "Normaliza rutas HTTP no confiables y rechaza escapes `..` y colisiones de prefijo mediante `is_within_root?`.",
          "code": "import std.io.path\n\n# Resuelve un archivo estático asegurando que nunca escape de web_root\ndef resolve_static_file(web_root: StrView, req_path: StrView) -> Option[String]\n  candidate = path.normalize(path.join(web_root, req_path))\n  return None unless path.is_within_root?(web_root, candidate)\n  Some(candidate)\nend\n\ndef demo_sandbox\n  ok_path  = resolve_static_file(\"/srv/www\", \"assets/app.js\")\n  bad_up   = resolve_static_file(\"/srv/www\", \"../../etc/passwd\")\n  bad_sib  = path.is_within_root?(\"/srv/www\", \"/srv/www2/secret.txt\")\n  puts \"ok=#{ok_path ?? \"bloqueado\"} escape=#{bad_up ?? \"bloqueado\"} hermano=#{bad_sib}\"\nend"
        },
        {
          "title": "Derivación de rutas de compilación con FilePath",
          "caption": "Usa métodos de `FilePath` (`join`, `with_ext`, `stem`, `normalize`) y `relative_to` para mapear fuentes a objetos.",
          "code": "import std.io.path\n\n# Deriva la ruta del archivo objeto .o a partir del código fuente\ndef object_path_for(project_root: StrView, src_file: StrView) -> FilePath\n  rel = path.relative_to(project_root, src_file) ?? src_file.to_string\n  out = FilePath.of(project_root).join(\"build\").join(rel).with_ext(\".o\").normalize\n  puts \"base=#{out.stem} ext=#{out.ext} padre=#{out.parent}\"\n  out\nend\n\ndef demo_build_paths\n  obj = object_path_for(\"/work/app\", \"/work/app/src/core/parser.dm\")\n  puts \"artefacto=#{obj}\"\nend"
        }
      ],
      "snippet": "import std.io.path\n\n# Resuelve un archivo estático asegurando que nunca escape de web_root\ndef resolve_static_file(web_root: StrView, req_path: StrView) -> Option[String]\n  candidate = path.normalize(path.join(web_root, req_path))\n  return None unless path.is_within_root?(web_root, candidate)\n  Some(candidate)\nend\n\ndef demo_sandbox\n  ok_path  = resolve_static_file(\"/srv/www\", \"assets/app.js\")\n  bad_up   = resolve_static_file(\"/srv/www\", \"../../etc/passwd\")\n  bad_sib  = path.is_within_root?(\"/srv/www\", \"/srv/www2/secret.txt\")\n  puts \"ok=#{ok_path ?? \"bloqueado\"} escape=#{bad_up ?? \"bloqueado\"} hermano=#{bad_sib}\"\nend"
    },
    {
      "name": "std.io.compress",
      "domain": "io",
      "sourceFile": "std/io/compress.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "RLE, LZ4, DEFLATE, Gzip, Zlib, ZIP, Bzip2, Zstd, xxHash64 y archivos TAR protegidos contra zip-slip en Demantoid puro.",
      "summary": "Suite de compresión y archivado sin dependencias C que implementa PackBits RLE, LZ4 por bloques, DEFLATE RFC 1951 (Huffman dinámico), Gzip, Zlib, PKZIP (`zip_pack`/`zip_unpack`), Bzip2 (`bzip2_*`/`tarbz2_*`), Zstandard RFC 8878 (`zstd_*`/`tarzst_*`), `xxh64` y archivos POSIX ustar TAR protegidos contra zip-slip con 7 kernels verificados de cotas y cabeceras.",
      "why": "Enlazar librerías C externas (`libz`, `liblz4`, `libarchive`) complica compilaciones estáticas y cruzadas, mientras los archivos no confiables suelen ocultar bombas de descompresión y ataques zip-slip (`../`). `std.io.compress` ofrece códecs autocontenidos con límites `max_out` explícitos y validación de rutas.",
      "when": "Importa `std.io.compress` para cuerpos HTTP Gzip/Deflate, flujos Zlib, cachés rápidas con LZ4 o empaquetado/extracción de `.tar` y `.tar.gz` sin dependencias nativas.",
      "how": "Cada descompresor exige un tope `max_out: Int64` contra bombas zip y devuelve `IoError` si se excede el límite o fallan las sumas de control (CRC-32 en Gzip, Adler-32 en Zlib). TAR alinea bloques a 512 bytes con los kernels verificados `tar_pad_size`/`tar_aligned_size` y valida rutas con `tar_safe_path?`.",
      "types": [
        "TarEntry",
        "ZipEntry"
      ],
      "functions": [
        "lz4_compress_bound",
        "deflate_stored_blocks",
        "tar_pad_size",
        "tar_aligned_size",
        "rle_compress",
        "rle_decompress",
        "lz4_compress",
        "lz4_decompress",
        "deflate_compress",
        "deflate_store",
        "deflate_decompress",
        "gzip_compress",
        "gzip_decompress",
        "zlib_compress",
        "zlib_decompress",
        "tar_safe_path?",
        "tar_pack",
        "tar_unpack",
        "tar_list",
        "tar_extract_entry",
        "targz_pack",
        "targz_unpack",
        "zip_local_header_len",
        "bzip2_block_limit",
        "zstd_block_header_size",
        "zip_pack",
        "zip_list",
        "zip_unpack",
        "zip_extract_entry",
        "bzip2_compress",
        "bzip2_decompress",
        "tarbz2_pack",
        "tarbz2_unpack",
        "xxh64",
        "zstd_compress",
        "zstd_decompress",
        "tarzst_pack",
        "tarzst_unpack"
      ],
      "typeDocs": {
        "TarEntry": "Representa un miembro de archivo POSIX ustar con `name`, `size`, `mode`, `mtime`, `typeflag` y `data`, además de constructores `file`, `text_file` y `dir`.",
        "ZipEntry": "Representa una entrada de archivo PKZIP con `name`, método de compresión, CRC-32 y `data`, junto con los constructores `file`, `stored_file`, `text_file` y `dir`."
      },
      "fnDocs": {
        "lz4_compress_bound": "Kernel verificado que devuelve el tamaño comprimido máximo en el peor caso para un bloque LZ4 de `n` bytes.",
        "deflate_stored_blocks": "Kernel verificado que calcula el número exacto de bloques DEFLATE stored de 65535 bytes para `n` bytes.",
        "tar_pad_size": "Kernel verificado que calcula los 0..=511 bytes de relleno necesarios para alinear `size` a 512 bytes.",
        "tar_aligned_size": "Kernel verificado que redondea `size` al siguiente múltiplo de 512 bytes.",
        "rle_compress": "Comprime bytes usando codificación por longitudes PackBits RLE.",
        "rle_decompress": "Descomprime bytes PackBits RLE respetando el límite de memoria `max_out`.",
        "lz4_compress": "Comprime bytes en un bloque LZ4 de alta velocidad.",
        "lz4_decompress": "Descomprime un bloque LZ4 aplicando el límite `max_out` y validando desplazamientos.",
        "deflate_compress": "Comprime bytes a DEFLATE crudo RFC 1951 mediante LZ77 + Huffman.",
        "deflate_decompress": "Descomprime DEFLATE RFC 1951 (stored, Huffman fijo y dinámico) hasta `max_out` bytes.",
        "gzip_compress": "Comprime bytes a formato Gzip RFC 1952 con cabecera, CRC-32 y pie ISIZE.",
        "gzip_decompress": "Descomprime y verifica CRC-32/ISIZE de un flujo Gzip RFC 1952 hasta `max_out` bytes.",
        "zlib_compress": "Comprime bytes a formato Zlib RFC 1950 con suma de integridad Adler-32.",
        "zlib_decompress": "Descomprime y verifica Adler-32 de un flujo Zlib RFC 1950 hasta `max_out` bytes.",
        "tar_safe_path?": "Devuelve `true` solo si la ruta de entrada es relativa y carece de saltos `..` (anti zip-slip).",
        "tar_pack": "Empaqueta un arreglo de `TarEntry` en un archivo `.tar` POSIX ustar.",
        "tar_unpack": "Desempaqueta un `.tar` POSIX ustar rechazando rutas inseguras y cabeceras corruptas.",
        "tar_list": "Lista los nombres de entradas en un `.tar` sin copiar el contenido de los archivos.",
        "tar_extract_entry": "Extrae una entrada `TarEntry` específica por nombre desde un `.tar`.",
        "targz_pack": "Empaqueta entradas `TarEntry` en un archivo `.tar.gz` comprimido con Gzip.",
        "targz_unpack": "Descomprime (acotado por `max_out`) y desempaqueta de forma segura un archivo `.tar.gz`.",
        "TarEntry#text_file": "Construye un `TarEntry` de archivo regular a partir de texto UTF-8.",
        "TarEntry#data_as_string": "Convierte los bytes de contenido de la entrada en un `String` propietario.",
        "zip_local_header_len": "Kernel verificado que devuelve el tamaño exacto en bytes de una cabecera local PKZIP (`30 + name_len + extra_len`).",
        "bzip2_block_limit": "Kernel verificado que devuelve el tamaño exacto de bloque Bzip2 (`level * 100_000`) para niveles `1..=9`.",
        "zstd_block_header_size": "Kernel verificado que demuestra la cota de 3 bytes de la cabecera de bloque Zstandard RFC 8878.",
        "zip_pack": "Empaqueta un arreglo de `ZipEntry` en un archivo PKZIP `.zip` estándar con CRC-32 y Directorio Central.",
        "zip_list": "Lista los nombres de entrada desde el Directorio Central de un `.zip` sin descomprimir cargas.",
        "zip_unpack": "Desempaqueta un archivo `.zip` aplicando límite `max_out`, verificación CRC-32 y protección contra zip-slip.",
        "zip_extract_entry": "Extrae una única entrada `ZipEntry` por nombre desde un `.zip` acotado por `max_out`.",
        "bzip2_compress": "Comprime bytes usando Bzip2 en Demantoid puro (BWT + MTF + Huffman).",
        "bzip2_decompress": "Descomprime y verifica el CRC de un flujo Bzip2 hasta `max_out` bytes.",
        "tarbz2_pack": "Empaqueta elementos `TarEntry` en un archivo `.tar.bz2` comprimido con Bzip2.",
        "tarbz2_unpack": "Descomprime (acotado por `max_out`) y desempaqueta un archivo `.tar.bz2` de forma segura.",
        "xxh64": "Calcula la suma de verificación xxHash64 de 64 bits usada para hashing rápido y checksums de Zstd.",
        "zstd_compress": "Comprime bytes en un frame Zstandard RFC 8878 (`.zst`) con integridad xxHash64.",
        "zstd_decompress": "Descomprime y valida un frame Zstandard RFC 8878 hasta `max_out` bytes.",
        "tarzst_pack": "Empaqueta elementos `TarEntry` en un archivo `.tar.zst` comprimido con Zstd.",
        "tarzst_unpack": "Descomprime (acotado por `max_out`) y desempaqueta un archivo `.tar.zst` de forma segura."
      },
      "examples": [
        {
          "title": "Creación y verificación segura de un paquete .tar.gz",
          "caption": "Empaqueta archivos en `.tar.gz` en Demantoid puro, los extrae con límite `max_out` anti-bomba y comprueba cada ruta.",
          "code": "import std.io.compress\nimport std.error\n\n# Crea un .tar.gz en memoria y valida todas las rutas extraídas\ndef build_and_verify_bundle -> Result[Int64, IoError]\n  entries = [\n    TarEntry.dir(\"release/\"),\n    TarEntry.text_file(\"release/manifest.toml\", \"version = \\\"1.2.0\\\"\\n\"),\n    TarEntry.text_file(\"release/NOTAS.md\", \"# Versión 1.2.0\\nPruebas superadas.\\n\")\n  ]\n  tgz = try compress.targz_pack(entries)\n  extracted = try compress.targz_unpack(tgz, 4_194_304)\n  for e in extracted\n    return Err(IoError.other(\"ruta insegura\")) unless compress.tar_safe_path?(e.name)\n    if !e.is_dir?\n      puts \"#{e.name}: #{e.size} bytes\"\n    end\n  end\n  Ok(tgz.size.to_i64)\nend"
        },
        {
          "title": "Comparativa de Gzip frente a LZ4 para caché de cargas",
          "caption": "Comprime telemetría con Gzip (transporte en red) y LZ4 (caché de baja latencia) comprobando la integridad ida y vuelta.",
          "code": "import std.io.compress\nimport std.error\n\n# Compara tamaño y verifica ida y vuelta con Gzip y LZ4\ndef benchmark_codecs(payload: StrView) -> Result[Unit, IoError]\n  raw = payload.as_bytes.to_array\n  gz  = compress.gzip_compress(raw)\n  lz4 = compress.lz4_compress(raw)\n  restored_gz  = try compress.gzip_decompress(gz, 1_048_576)\n  restored_lz4 = try compress.lz4_decompress(lz4, 1_048_576)\n  puts \"orig=#{raw.size} gzip=#{gz.size} lz4=#{lz4.size} ok=#{restored_gz.size == restored_lz4.size}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Empaquetar un Archivo ZIP y Comprimir con Zstd + Bzip2",
          "caption": "Construye un archivo `.zip` en Demantoid puro, extrae una entrada individual y verifica ida y vuelta con Zstd (`zstd_compress`) y Bzip2 (`bzip2_compress`) sin librerías C.",
          "code": "import std.io.compress\nimport std.error\n\ndef zip_and_zstd_demo -> Result[Unit, IoError]\n  entries = [\n    ZipEntry.text_file(\"docs/README.txt\", \"ZIP puro en Demantoid\\n\"),\n    ZipEntry.stored_file(\"meta/version.txt\", \"0.2.0\".as_bytes.to_array)\n  ]\n  archive = try compress.zip_pack(entries)\n  readme = try compress.zip_extract_entry(archive, \"docs/README.txt\", 65_536)\n  assert readme.data_as_string == \"ZIP puro en Demantoid\\n\"\n\n  raw = \"compresión zstd + bzip2 en Demantoid puro! \".as_bytes.to_array\n  zst = compress.zstd_compress(raw)\n  bz2 = compress.bzip2_compress(raw)\n  out_zst = try compress.zstd_decompress(zst, 65_536)\n  out_bz2 = try compress.bzip2_decompress(bz2, 65_536)\n  assert compress.xxh64(out_zst, 0_u64) == compress.xxh64(out_bz2, 0_u64)\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.io.compress\nimport std.error\n\n# Crea un .tar.gz en memoria y valida todas las rutas extraídas\ndef build_and_verify_bundle -> Result[Int64, IoError]\n  entries = [\n    TarEntry.dir(\"release/\"),\n    TarEntry.text_file(\"release/manifest.toml\", \"version = \\\"1.2.0\\\"\\n\"),\n    TarEntry.text_file(\"release/NOTAS.md\", \"# Versión 1.2.0\\nPruebas superadas.\\n\")\n  ]\n  tgz = try compress.targz_pack(entries)\n  extracted = try compress.targz_unpack(tgz, 4_194_304)\n  for e in extracted\n    return Err(IoError.other(\"ruta insegura\")) unless compress.tar_safe_path?(e.name)\n    if !e.is_dir?\n      puts \"#{e.name}: #{e.size} bytes\"\n    end\n  end\n  Ok(tgz.size.to_i64)\nend"
    },
    {
      "name": "std.os",
      "domain": "os",
      "sourceFile": "std/os.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Variables de entorno portables, argv, directorios estándar XDG/SO e introspección del proceso y host.",
      "summary": "Proporciona acceso multiplataforma a variables de entorno (`env`, `env_or`, `env_required`, `env_i64`, `env_bool`, `env_all`, `set_env!`), argumentos (`args`, `arg0`), directorio actual (`cwd`, `chdir!`), carpetas de usuario estándar (`home_dir`, `config_dir`, `cache_dir`, `data_dir`, `temp_dir`) e información del sistema (`pid`, `cpu_count`, `page_size`, `hostname`), con kernels verificados `clamp_exit_code` y `clamp_workers`.",
      "why": "Todo servicio o CLI en producción lee configuración del entorno, descubre rutas estándar de configuración y caché según el SO, dimensiona pools de hilos según los núcleos disponibles e inspecciona su PID. `std.os` ofrece una sola API portable en lugar de condicionales dispersos.",
      "when": "Importa `std.os` para configuración en tiempo de ejecución, dimensionamiento de workers, carpetas estándar y consultas de entorno. Para parseo declarativo de flags usa `std.os.cli`; para subprocesos usa `std.os.process`; para descriptores POSIX/mmap/señales usa `std.os.sys`.",
      "how": "Las diferencias de plataforma (`:` en Unix frente a `;` en Windows para `PATH`, XDG en Linux frente a `Library/` en macOS y `%APPDATA%` en Windows) se resuelven en compilación vía `#[cfg]`. Los ayudantes tipados (`env_i64`, `env_bool`, `env_required`) evitan código repetitivo, mientras `clamp_exit_code` y `clamp_workers` están verificados formalmente.",
      "types": [],
      "functions": [
        "clamp_exit_code",
        "clamp_workers",
        "env_has?",
        "env",
        "env_or",
        "env_required",
        "env_i64",
        "env_bool",
        "set_env!",
        "remove_env!",
        "env_all",
        "args",
        "arg0",
        "path_list_sep",
        "path_list_sep",
        "split_paths",
        "path_entries",
        "pid",
        "ppid",
        "uid",
        "gid",
        "page_size",
        "cpu_count",
        "hostname",
        "cwd",
        "chdir!",
        "temp_dir",
        "temp_dir",
        "home_dir",
        "home_dir",
        "config_dir",
        "config_dir",
        "config_dir",
        "cache_dir",
        "cache_dir",
        "cache_dir",
        "data_dir",
        "data_dir",
        "data_dir",
        "exit!"
      ],
      "typeDocs": {},
      "fnDocs": {
        "clamp_exit_code": "Kernel verificado que acota cualquier código de salida al rango POSIX válido `0..=255`.",
        "clamp_workers": "Kernel verificado que acota el conteo de CPUs detectado a `1..=max_workers` para dimensionar pools de forma segura.",
        "env": "Lee la variable de entorno `key`, devolviendo `None` si no está definida.",
        "env_or": "Lee la variable de entorno `key` o devuelve `fallback` si está ausente.",
        "env_required": "Lee la variable obligatoria `key`, devolviendo `Err(IoError)` si falta.",
        "env_i64": "Lee y parsea la variable `key` como `Int64`, devolviendo `None` si falta o es inválida.",
        "env_bool": "Lee la variable `key` como booleano (`1`/`true`/`yes`/`on` frente a `0`/`false`/`no`/`off`).",
        "set_env!": "Establece la variable de entorno `key` con el valor `val` en el proceso actual.",
        "remove_env!": "Elimina la variable de entorno `key` del proceso actual.",
        "env_all": "Devuelve una instantánea de todas las variables de entorno como `Map[String, String]`.",
        "args": "Devuelve todos los argumentos de línea de comandos incluyendo `argv[0]`.",
        "path_entries": "Divide la variable `PATH` actual en sus directorios individuales.",
        "cpu_count": "Devuelve el número de núcleos lógicos visibles para el proceso.",
        "cwd": "Devuelve el directorio de trabajo actual como `String` propietario.",
        "config_dir": "Devuelve el directorio de configuración de usuario del SO (XDG en Linux, Application Support en macOS, AppData en Windows).",
        "cache_dir": "Devuelve el directorio de caché de usuario apropiado para el SO.",
        "data_dir": "Devuelve el directorio de datos de aplicación de usuario apropiado para el SO.",
        "exit!": "Finaliza inmediatamente el proceso con el código de salida `code`."
      },
      "examples": [
        {
          "title": "Configuración tipada estilo 12-Factor desde el entorno",
          "caption": "Lee puertos, banderas booleanas y número de workers acotado por CPU con `env_or`, `env_i64`, `env_bool` y `clamp_workers`.",
          "code": "import std.os\nimport std.error\n\nstruct RuntimeConfig\n  env_name: String\n  port: Int64\n  debug: Bool\n  workers: Int64\nend\n\n# Carga configuración de servicio tipada desde variables de entorno\ndef load_runtime_config -> Result[RuntimeConfig, IoError]\n  env_name = os.env_or(\"APP_ENV\", \"production\")\n  port     = os.env_i64(\"APP_PORT\") ?? 8080\n  debug    = os.env_bool(\"APP_DEBUG\") ?? false\n  workers  = os.clamp_workers(os.cpu_count, 32)\n  Ok(RuntimeConfig.new(env_name: env_name, port: port, debug: debug, workers: workers))\nend\n\ndef demo_env_config -> Result[Unit, IoError]\n  cfg = try load_runtime_config\n  puts \"host=#{os.hostname} env=#{cfg.env_name} puerto=#{cfg.port} workers=#{cfg.workers} debug=#{cfg.debug}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Rutas portables de configuración y caché de usuario",
          "caption": "Resuelve carpetas estándar del sistema (`config_dir`, `cache_dir`, `temp_dir`) y el directorio actual sin rutas fijas.",
          "code": "import std.os\nimport std.io.path\nimport std.error\n\n# Resuelve directorios estándar del SO para configuración y caché\ndef resolve_app_dirs(app_name: StrView) -> Result[(String, String), IoError]\n  base_cfg   = os.config_dir ?? (try os.cwd)\n  base_cache = os.cache_dir ?? os.temp_dir\n  cfg_path   = path.join(base_cfg, app_name)\n  cache_path = path.join(base_cache, app_name)\n  Ok((cfg_path, cache_path))\nend\n\ndef demo_dirs -> Result[Unit, IoError]\n  (cfg, cache) = try resolve_app_dirs(\"demantoid-cli\")\n  puts \"pid=#{os.pid} pagina=#{os.page_size} cfg=#{cfg} cache=#{cache}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os\nimport std.error\n\nstruct RuntimeConfig\n  env_name: String\n  port: Int64\n  debug: Bool\n  workers: Int64\nend\n\n# Carga configuración de servicio tipada desde variables de entorno\ndef load_runtime_config -> Result[RuntimeConfig, IoError]\n  env_name = os.env_or(\"APP_ENV\", \"production\")\n  port     = os.env_i64(\"APP_PORT\") ?? 8080\n  debug    = os.env_bool(\"APP_DEBUG\") ?? false\n  workers  = os.clamp_workers(os.cpu_count, 32)\n  Ok(RuntimeConfig.new(env_name: env_name, port: port, debug: debug, workers: workers))\nend\n\ndef demo_env_config -> Result[Unit, IoError]\n  cfg = try load_runtime_config\n  puts \"host=#{os.hostname} env=#{cfg.env_name} puerto=#{cfg.port} workers=#{cfg.workers} debug=#{cfg.debug}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.os.sys",
      "domain": "os",
      "sourceFile": "std/os/sys.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Syscalls POSIX RAII: OwnedFd, Pipe IPC, Mmap anónimo, poll_fd, eventfd/memfd y banderas atómicas de señal.",
      "summary": "Envuelve syscalls POSIX y Linux de bajo nivel en recursos RAII deterministas (`OwnedFd`, `Pipe`, `Mmap`) con diagnósticos `IoError`, `poll_fd`, `ioctl_ptr`/`ioctl_val`, `eventfd`/`memfd_create`, trampas de señales atómicas async-signal-safe (`install_flag!`, `take_flag!`, `ignore_pipe!`) y 4 kernels verificados de alineación de páginas y protección.",
      "why": "Invocar `open`/`pipe`/`mmap`/`sigaction` directamente expone a fugas de descriptores, memoria sin desmapear, errores W^X y comportamiento indefinido en manejadores de señal. `std.os.sys` aísla las syscalls inseguras tras recursos `impl Drop` y banderas atómicas.",
      "when": "Importa `std.os.sys` al construir tuberías IPC, regiones de memoria virtual alineadas a página, bucles de eventos personalizados (`poll_fd`, `eventfd`), apagado limpio ante `SIGINT`/`SIGTERM` o envoltorios `ioctl`. Para archivos usa `std.io.fs`; para reactores multi-fd considera `std.sync.reactor`.",
      "how": "`OwnedFd` (que implementa `Drop`, `Reader` y `Writer`) cierra automáticamente descriptores válidos al salir del ámbito, `Pipe` posee dos `OwnedFd` y `Mmap` invoca `munmap` en `Drop`. Los manejadores de señal solo escriben en una tabla atómica leída con `take_flag!` (sin carreras TOCTOU), mientras `page_align_up`, `page4k_align_up`, `page_count` y `prot_flags` están verificados formalmente.",
      "types": [
        "OwnedFd",
        "Pipe",
        "Mmap"
      ],
      "functions": [
        "page_align_up",
        "page4k_align_up",
        "page_count",
        "prot_flags",
        "page_align_down",
        "prot_valid?",
        "prot_is_wx?",
        "mmap_span_valid?",
        "errno",
        "strerror",
        "fcntl_nonblock",
        "poll_fd",
        "ioctl_ptr",
        "ioctl_val",
        "eventfd",
        "eventfd",
        "memfd_create",
        "memfd_create",
        "madvise_dontneed",
        "pipe",
        "mmap_anon",
        "mmap_anon_rw",
        "valid_signal?",
        "catchable_signal?",
        "signal_name",
        "install_flag!",
        "check_flag?",
        "clear_flag!",
        "take_flag!",
        "ignore!",
        "ignore_pipe!",
        "send_signal!",
        "raise_signal!"
      ],
      "typeDocs": {
        "OwnedFd": "Envoltorio RAII sobre un descriptor POSIX (`impl Drop`, `Reader`, `Writer`) con modo no bloqueante, `poll` y E/S segura.",
        "Pipe": "Par de tubería anónima POSIX RAII propietario de `reader: OwnedFd` y `writer: OwnedFd` con ayudantes de sondeo.",
        "Mmap": "Mapeo anónimo de memoria virtual RAII (`impl Drop` invoca `munmap`) con `mprotect!`, `advise_dontneed!` y acceso seguro."
      },
      "fnDocs": {
        "page_align_up": "Kernel verificado que redondea `size` hacia arriba a un múltiplo de `page_size` sin desbordamiento.",
        "page4k_align_up": "Kernel verificado que redondea `size` al siguiente límite de página de 4 KiB.",
        "page_count": "Kernel verificado que calcula el número exacto de páginas requeridas para `size` bytes.",
        "prot_flags": "Kernel verificado que compone máscaras POSIX `PROT_READ`/`PROT_WRITE`/`PROT_EXEC`.",
        "prot_is_wx?": "Devuelve `true` si las banderas solicitan escritura y ejecución simultáneas (violación W^X).",
        "poll_fd": "Sondea un descriptor de archivo por disponibilidad `POLLIN`/`POLLOUT` con tiempo límite en milisegundos.",
        "eventfd": "Crea un `eventfd(2)` de Linux envuelto en un `OwnedFd` RAII (`EFD_CLOEXEC` por defecto).",
        "memfd_create": "Crea un archivo anónimo en memoria en Linux vía `memfd_create(2)` envuelto en un `OwnedFd` RAII.",
        "install_flag!": "Instala un manejador atómico async-signal-safe para la señal `sig` (p. ej. `SIGINT`, `SIGTERM`).",
        "take_flag!": "Consulta y limpia atómicamente la bandera de la señal `sig` sin ventana de carrera TOCTOU.",
        "ignore_pipe!": "Ignora `SIGPIPE` globalmente para que tuberías o sockets rotos devuelvan `EPIPE` en vez de terminar el proceso.",
        "Pipe#create": "Crea un nuevo par de tubería anónima POSIX con gestión RAII.",
        "Pipe#poll_readable": "Sondea el extremo de lectura de la tubería hasta `timeout_ms` ms buscando datos.",
        "Mmap#anon_rw": "Mapea una región anónima de lectura/escritura de `len` bytes con `munmap` automático al salir.",
        "Mmap#mprotect!": "Modifica los permisos de protección de la región mapeada (p. ej. sellar a `PROT_READ`).",
        "OwnedFd#set_nonblocking!": "Activa o desactiva `O_NONBLOCK` en el descriptor propietario mediante `fcntl`."
      },
      "examples": [
        {
          "title": "Apagado limpio mediante banderas atómicas de señales",
          "caption": "Ignora `SIGPIPE`, instala trampas atómicas para `SIGINT`/`SIGTERM` y procesa eventos con `take_flag!` y `Pipe#poll_readable`.",
          "code": "import std.os.sys\nimport std.error\n\n# Demuestra manejo de señales async-signal-safe junto con una tubería IPC\ndef run_signal_safe_demo -> Result[String, IoError]\n  try sys.ignore_pipe!\n  try sys.install_flag!(sys.SIGINT)\n  try sys.install_flag!(sys.SIGTERM)\n\n  p = try Pipe.create\n  try p.write_str!(\"aviso-apagado\")\n  try sys.raise_signal!(sys.SIGTERM)\n\n  terminated = sys.take_flag!(sys.SIGTERM)\n  ready = try p.poll_readable(50_i32)\n  msg = if ready then try p.read_string!(64) else \"\".to_string end\n  puts \"terminado=#{terminated} senal=#{sys.signal_name(sys.SIGTERM)} msg=#{msg}\"\n  Ok(msg)\nend"
        },
        {
          "title": "Mmap anónimo alineado a página y sellado a solo lectura",
          "caption": "Calcula un tamaño alineado a 4 KiB verificado, escribe en un `Mmap` RAII, verifica W^X y sella las páginas con `mprotect!`.",
          "code": "import std.os.sys\nimport std.error\n\n# Reserva memoria anónima alineada a 4 KiB y la sella como solo lectura\ndef create_sealed_buffer(payload: StrView) -> Result[String, IoError]\n  aligned = sys.page4k_align_up(payload.size.to_u64 + 1_u64)\n  region  = try Mmap.anon_rw(aligned.to_i64)\n  try region.write_str!(payload)\n  ro_prot = sys.prot_flags(true, false, false).to_i32\n  try region.mprotect!(ro_prot)\n  puts \"tam=#{region.size} legible=#{region.readable?} wx=#{sys.prot_is_wx?(region.prot_bits)}\"\n  region.read_cstr\nend"
        }
      ],
      "snippet": "import std.os.sys\nimport std.error\n\n# Demuestra manejo de señales async-signal-safe junto con una tubería IPC\ndef run_signal_safe_demo -> Result[String, IoError]\n  try sys.ignore_pipe!\n  try sys.install_flag!(sys.SIGINT)\n  try sys.install_flag!(sys.SIGTERM)\n\n  p = try Pipe.create\n  try p.write_str!(\"aviso-apagado\")\n  try sys.raise_signal!(sys.SIGTERM)\n\n  terminated = sys.take_flag!(sys.SIGTERM)\n  ready = try p.poll_readable(50_i32)\n  msg = if ready then try p.read_string!(64) else \"\".to_string end\n  puts \"terminado=#{terminated} senal=#{sys.signal_name(sys.SIGTERM)} msg=#{msg}\"\n  Ok(msg)\nend"
    },
    {
      "name": "std.os.process",
      "domain": "os",
      "sourceFile": "std/os/process.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Subprocesos sin inyección vía execvp, constructor Command, Child RAII con tuberías, which y shlex.",
      "summary": "Ejecuta programas externos de forma segura vía `execvp` directo (cero inyección de shell) con el constructor `Command`, captura salida en `ProcessOutput`, soporta interacción en vivo con `Child` RAII (`Drop` cierra tuberías y evita procesos zombi), timeouts acotados (`clamp_timeout_ms`), búsqueda `which` y escapado/tokenización POSIX (`quote_arg`, `join_command`, `split_shell`).",
      "why": "Invocar `system()` o concatenar cadenas en `/bin/sh -c` abre vulnerabilidades de inyección de comandos, mientras usar `fork`/`exec`/`waitpid` a mano suele filtrar descriptores y dejar procesos zombi. `std.os.process` pasa vectores argv directamente y garantiza limpieza al salir del ámbito.",
      "when": "Importa `std.os.process` para invocar herramientas de compilación, Git, linters o subprocesos interactivos, buscar binarios en `PATH` o formatear/parsear líneas de comandos POSIX de manera segura.",
      "how": "`Command` arma el vector argv, directorio de trabajo, variables de entorno, entrada estándar y timeout acotado por el kernel verificado `clamp_timeout_ms`. `spawn!` devuelve un `Child` RAII cuyo `Drop` cierra tuberías y recoge hijos pendientes evitando zombis.",
      "types": [
        "ProcessOutput",
        "Child",
        "Command"
      ],
      "functions": [
        "clamp_timeout_ms",
        "run",
        "which",
        "which",
        "find_in_path",
        "safe_arg?",
        "quote_arg",
        "join_command",
        "split_shell"
      ],
      "typeDocs": {
        "ProcessOutput": "Resultado capturado de un subproceso terminado con `exit_code`, `stdout`, `stderr` y predicados `success?`/`ok?`.",
        "Child": "Manejador RAII de un subproceso en ejecución (`impl Drop`) con tuberías stdin/stdout/stderr, `wait!`, `try_wait!` y `kill!`.",
        "Command": "Constructor mutable de subprocesos para configurar programa, argumentos, directorio, entorno, stdin, tuberías y timeout."
      },
      "fnDocs": {
        "clamp_timeout_ms": "Kernel verificado que acota el tiempo límite en milisegundos a un rango seguro no negativo.",
        "run": "Ejecutor rápido de un solo paso que corre `program` con `args` y captura `ProcessOutput`.",
        "which": "Busca un ejecutable llamado `name` en `PATH`, devolviendo su ruta o `None`.",
        "find_in_path": "Alias de `which` para localizar un ejecutable en los directorios de `PATH`.",
        "safe_arg?": "Devuelve `true` si `arg` no está vacío y es seguro emitirlo sin comillas en shells POSIX.",
        "quote_arg": "Entrecomilla `arg` de forma segura para sh/bash/zsh POSIX escapando comillas simples.",
        "join_command": "Formatea un vector de argumentos como línea de comandos POSIX escapada para logs o diagnóstico.",
        "split_shell": "Tokenizador POSIX estilo shlex que soporta comillas simples/dobles, escapes y comentarios `#`.",
        "Command#new": "Crea un nuevo constructor `Command` apuntando a `program` (sin invocar shell).",
        "Command#args!": "Añade varios argumentos al vector argv del comando.",
        "Command#cwd!": "Establece el directorio de trabajo del proceso hijo.",
        "Command#env!": "Añade o sobrescribe una variable de entorno (`k=v`) para el subproceso.",
        "Command#timeout_ms!": "Fija un tiempo máximo de ejecución en milisegundos.",
        "Command#output!": "Ejecuta el comando hasta finalizar y devuelve `ProcessOutput` capturado.",
        "Command#spawn!": "Inicia el proceso hijo de forma asíncrona devolviendo un manejador `Child` RAII.",
        "Child#write_stdin!": "Escribe datos en la entrada estándar conectada del subproceso.",
        "Child#read_stdout_all!": "Lee toda la salida restante de la tubería stdout del hijo.",
        "Child#wait!": "Espera a que termine el subproceso y devuelve su código de salida."
      },
      "examples": [
        {
          "title": "Ejecución de herramientas externas con timeout, entorno y registro seguro",
          "caption": "Localiza `git` con `which`, configura `Command` con directorio de trabajo, `LC_ALL=C` y timeout, y muestra el comando escapado.",
          "code": "import std.os.process\nimport std.error\n\n# Obtiene el hash corto de HEAD con timeout acotado y sin shell\ndef git_head_commit(repo_dir: StrView) -> Result[String, IoError]\n  git = process.which(\"git\") ?? \"git\".to_string\n  cmd = Command.new(git)\n  cmd.args!([\"rev-parse\", \"--short\", \"HEAD\"])\n  cmd.cwd!(repo_dir)\n  cmd.env!(\"LC_ALL\", \"C\")\n  cmd.timeout_ms!(3_000)\n  out = try cmd.output!\n  if !out.success?\n    return Err(IoError.other(\"git falló (#{out.exit_code}): #{out.stderr}\"))\n  end\n  puts \"ejecutado: #{process.join_command([\"git\", \"rev-parse\", \"--short\", \"HEAD\"])}\"\n  Ok(out.stdout)\nend"
        },
        {
          "title": "Subproceso interactivo con tuberías Child RAII",
          "caption": "Lanza un subproceso filtro con tuberías, escribe en stdin, cierra stdin para señalar EOF, lee stdout y espera su código de salida.",
          "code": "import std.os.process\nimport std.error\n\n# Envía líneas por stdin a `sort` y recoge el resultado ordenado\ndef sort_lines_external(lines: StrView) -> Result[String, IoError]\n  cmd = Command.new(\"sort\")\n  cmd.pipe_stdio!(true, true, false)\n  child = try cmd.spawn!\n  _ = try child.write_stdin!(lines)\n  child.close_stdin!\n  sorted = try child.read_stdout_all!\n  code = try child.wait!\n  if code != 0_i32\n    return Err(IoError.other(\"sort terminó con #{code}\"))\n  end\n  Ok(sorted)\nend"
        }
      ],
      "snippet": "import std.os.process\nimport std.error\n\n# Obtiene el hash corto de HEAD con timeout acotado y sin shell\ndef git_head_commit(repo_dir: StrView) -> Result[String, IoError]\n  git = process.which(\"git\") ?? \"git\".to_string\n  cmd = Command.new(git)\n  cmd.args!([\"rev-parse\", \"--short\", \"HEAD\"])\n  cmd.cwd!(repo_dir)\n  cmd.env!(\"LC_ALL\", \"C\")\n  cmd.timeout_ms!(3_000)\n  out = try cmd.output!\n  if !out.success?\n    return Err(IoError.other(\"git falló (#{out.exit_code}): #{out.stderr}\"))\n  end\n  puts \"ejecutado: #{process.join_command([\"git\", \"rev-parse\", \"--short\", \"HEAD\"])}\"\n  Ok(out.stdout)\nend"
    },
    {
      "name": "std.os.time",
      "domain": "os",
      "sourceFile": "std/os/time.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Instant monotónico, Duration con extensiones de unidad en Int64 (5.seconds), DateTime civil y TZif puro.",
      "summary": "Ofrece medición monotónica (`Instant`), `Duration` tipado con literales `extend Int64` estilo Ruby (`250.ms`, `5.seconds`, `2.hours`, `7.days`), calendario civil O(1) de Howard Hinnant (`DateTime` con ISO-8601/RFC 2822) y parser binario RFC 8536 TZif v1–v4 en Demantoid puro (`TimeZone`), con 4 kernels verificados.",
      "why": "Mezclar enteros crudos en milisegundos y segundos provoca errores de timeout, el reloj del sistema puede retroceder por NTP y las reglas de horario de verano (DST) son notoriamente complejas. `std.os.time` separa relojes monotónicos de fechas civiles y lee directamente bases TZif reales.",
      "when": "Importa `std.os.time` para medir latencias (`Instant.now`), expresar timeouts legibles (`500.ms`, `30.seconds`), formatear o parsear marcas ISO-8601 o convertir épocas UTC a zonas horarias IANA con soporte DST (`TimeZone.load`).",
      "how": "`Instant` envuelve un reloj monotónico en nanosegundos inmune a saltos del reloj del sistema. `DateTime` aplica el algoritmo O(1) de Howard Hinnant, `TimeZone` parsea archivos binarios RFC 8536 TZif del sistema en Demantoid puro, y `is_leap_year?`, `days_in_month`, `secs_to_ns` y `clamp_tz_offset` están verificados formalmente.",
      "types": [
        "Duration",
        "Instant",
        "DateTime",
        "TimeZone"
      ],
      "functions": [
        "is_leap_year?",
        "days_in_month",
        "secs_to_ns",
        "clamp_tz_offset",
        "now_ms",
        "now_secs",
        "monotonic_ns",
        "sleep_ms",
        "sleep",
        "parse",
        "parse_iso8601"
      ],
      "typeDocs": {
        "Duration": "Intervalo en nanosegundos que implementa `Equatable`, `Comparable` y `Printable`, con conversiones, aritmética (`add`/`sub`) y `humanize`.",
        "Instant": "Marca de reloj monotónico (`Instant.now`) para medir tiempos transcurridos de forma segura frente a ajustes de hora.",
        "DateTime": "Fecha y hora civil con desplazamiento UTC y nombre de zona explícitos, soporte ISO-8601, RFC 2822, `format`/`parse` y consultas de calendario.",
        "TimeZone": "Base de zona horaria IANA RFC 8536 TZif parseada con consultas históricas y de DST (`offset_at`, `is_dst_at?`, `to_local`)."
      },
      "fnDocs": {
        "is_leap_year?": "Predicado gregoriano de año bisiesto verificado formalmente.",
        "days_in_month": "Kernel verificado que devuelve los días exactos (28–31) del mes `m` en el año `y`.",
        "secs_to_ns": "Conversión verificada de segundos a nanosegundos protegida contra desbordamiento.",
        "clamp_tz_offset": "Kernel verificado que acota desplazamientos horarios UTC a límites válidos.",
        "now_ms": "Devuelve la época Unix actual del reloj de pared en milisegundos.",
        "now_secs": "Devuelve la época Unix actual del reloj de pared en segundos.",
        "monotonic_ns": "Devuelve nanosegundos crudos del reloj monotónico.",
        "sleep": "Suspende el hilo actual durante la duración `d`.",
        "sleep_ms": "Suspende el hilo actual durante `ms` milisegundos.",
        "parse_iso8601": "Parsea una cadena ISO-8601 / RFC 3339 a un `DateTime`.",
        "Int64#ms": "Método de extensión que crea una `Duration` de `self` milisegundos (p. ej. `250.ms`).",
        "Int64#seconds": "Método de extensión que crea una `Duration` de `self` segundos (p. ej. `5.seconds`).",
        "Int64#hours": "Método de extensión que crea una `Duration` de `self` horas (p. ej. `2.hours`).",
        "Instant#elapsed": "Devuelve la `Duration` monotónica transcurrida desde que se capturó este `Instant`.",
        "Duration#humanize": "Formatea la duración en una cadena compacta legible (p. ej. `\"1.25s\"`, `\"42ms\"`).",
        "DateTime#to_iso8601": "Formatea el `DateTime` como cadena ISO-8601 / RFC 3339.",
        "DateTime#format": "Formatea el `DateTime` con especificadores estilo strftime (`%Y`, `%m`, `%d`, `%H`, `%M`, `%S`, `%z`, `%Z`).",
        "TimeZone#load": "Carga una zona IANA (p. ej. `\"Europe/Madrid\"`) desde los archivos TZif del sistema.",
        "TimeZone#to_local": "Convierte un timestamp Unix UTC a un `DateTime` local con el desplazamiento DST exacto."
      },
      "examples": [
        {
          "title": "Medición monotónica de latencia y presupuestos SLA",
          "caption": "Combina `Instant.now` con literales de duración `extend Int64` (`250.ms`, `1.seconds`) para medir tiempos y comprobar límites.",
          "code": "import std.os.time\n\n# Mide una operación con reloj monotónico y comprueba el presupuesto SLA\ndef measure_step -> Duration\n  start = Instant.now\n  budget = 1.seconds.add(500.ms)\n  time.sleep(5.ms)\n  elapsed = start.elapsed\n  within_sla = elapsed.as_ns <= budget.as_ns\n  puts \"transcurrido=#{elapsed.humanize} limite=#{budget.humanize} ok=#{within_sla}\"\n  elapsed\nend"
        },
        {
          "title": "Parseo ISO-8601 y conversión a zonas horarias IANA",
          "caption": "Parsea una fecha ISO-8601 entrante y la convierte a hora regional con detección de horario de verano usando `TimeZone.load`.",
          "code": "import std.os.time\nimport std.error\n\n# Convierte un timestamp ISO-8601 UTC a la zona IANA solicitada\ndef format_for_region(iso_ts: StrView, iana_tz: StrView) -> Result[String, ParseError]\n  dt = try DateTime.parse_iso8601(iso_ts)\n  unix_s = dt.to_unix\n  match TimeZone.load(iana_tz)\n    when Ok(tz)\n      local = tz.to_local(unix_s)\n      dst = tz.is_dst_at?(unix_s)\n      Ok(\"#{local.format(\"%Y-%m-%d %H:%M %Z\")} (dst=#{dst})\")\n    when Err(_)\n      Ok(dt.to_rfc2822)\n  end\nend\n\ndef demo_tz -> Result[Unit, ParseError]\n  puts try format_for_region(\"2026-07-15T18:30:00Z\", \"Europe/Madrid\")\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os.time\n\n# Mide una operación con reloj monotónico y comprueba el presupuesto SLA\ndef measure_step -> Duration\n  start = Instant.now\n  budget = 1.seconds.add(500.ms)\n  time.sleep(5.ms)\n  elapsed = start.elapsed\n  within_sla = elapsed.as_ns <= budget.as_ns\n  puts \"transcurrido=#{elapsed.humanize} limite=#{budget.humanize} ok=#{within_sla}\"\n  elapsed\nend"
    },
    {
      "name": "std.os.cli",
      "domain": "os",
      "sourceFile": "std/os/cli.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parser CLI declarativo (CliSpec) y ad-hoc con respaldo en entorno, subcomandos, --help y sugerencias.",
      "summary": "Ofrece tanto un constructor declarativo (`CliSpec`) como un parser ad-hoc (`cli.parse`) con flags booleanos y acumulativos (`-vvv`), opciones con valores por defecto y respaldo automático en entorno, opciones repetibles (`multi_opt!`), posicionales, subcomandos, `--help`/`--version` automáticos y sugerencias de escritura respaldadas por kernels verificados.",
      "why": "Parsear `os.args` a mano falla con banderas agrupadas (`-vv`), `--opt=val`, precedencia de variables de entorno, argumentos faltantes y mensajes de ayuda útiles. `std.os.cli` aporta una experiencia CLI profesional sin dependencias externas.",
      "when": "Importa `std.os.cli` en cualquier binario de línea de comandos. Usa `CliSpec` para CLIs de producción que requieran ayuda, validación, respaldo en entorno y subcomandos; usa `cli.parse` en scripts breves de extracción rápida.",
      "how": "`CliSpec` valida banderas, opciones, posicionales requeridos y subcomandos generando un `CliArgs` (o `ParseError` con sugerencias por distancia de Levenshtein mediante los kernels verificados `min3` y `suggest_threshold`). Las opciones consultan primero CLI, luego `os.env(env_var)` y finalmente `default_val`.",
      "types": [
        "CliArgs",
        "CliSpec"
      ],
      "functions": [
        "min3",
        "suggest_threshold",
        "parse",
        "process_args"
      ],
      "typeDocs": {
        "CliSpec": "Constructor declarativo de esquema CLI para registrar banderas, contadores, opciones (con valor por defecto y variable de entorno), opciones múltiples, posicionales y subcomandos.",
        "CliArgs": "Resultado parseado con accesores tipados (`has_flag?`, `flag_count`, `get_opt`, `get_opt_i64`, `get_all`, `pos_by_name`, `subcommand`, `help_text`)."
      },
      "fnDocs": {
        "min3": "Kernel verificado que devuelve el mínimo de tres enteros para calcular distancia de edición.",
        "suggest_threshold": "Kernel verificado que determina el umbral máximo de distancia de Levenshtein para sugerir correcciones.",
        "parse": "Parser ad-hoc que extrae banderas, opciones y posicionales de `raw` sin declarar un `CliSpec`.",
        "process_args": "Devuelve los argumentos del proceso excluyendo `argv[0]`, listos para `spec.parse`.",
        "CliSpec#new": "Crea una especificación CLI declarativa con `name`, `version` y descripción `about`.",
        "CliSpec#flag!": "Registra una bandera booleana con nombre largo, corto opcional y texto de ayuda.",
        "CliSpec#count_flag!": "Registra una bandera acumulativa (p. ej. `-v`, `-vv`, `-vvv`).",
        "CliSpec#opt!": "Registra una opción de valor único con valor por defecto y variable de entorno de respaldo.",
        "CliSpec#multi_opt!": "Registra una opción repetible varias veces (recuperable con `get_all`).",
        "CliSpec#pos!": "Registra un argumento posicional nombrado (obligatorio u opcional).",
        "CliSpec#subcommand!": "Registra un subcomando con su resumen de ayuda.",
        "CliSpec#parse": "Parsea `raw` frente al esquema devolviendo `Result[CliArgs, ParseError]`.",
        "CliSpec#parse_env": "Parsea directamente `argv[1..]` del proceso actual contra el esquema.",
        "CliArgs#get_opt_i64": "Parsea el valor de la opción nombrada como `Int64`, devolviendo `ParseError` si es inválido.",
        "CliArgs#help_requested?": "Devuelve `true` si el usuario indicó `-h` o `--help`.",
        "CliArgs#subcommand": "Devuelve el nombre del subcomando elegido, o `None`."
      },
      "examples": [
        {
          "title": "CLI de servidor con respaldo en entorno y subcomandos",
          "caption": "Declara subcomandos, banderas acumulativas de verbosidad, opciones repetibles `--header` y respaldo `DM_PORT` con `CliSpec`.",
          "code": "import std.os.cli\nimport std.error\n\n# Define y parsea la interfaz CLI de un proxy HTTP\ndef parse_server_cli(argv: Array[String]) -> Result[String, ParseError]\n  spec = CliSpec.new(\"dm-proxy\", \"1.0.0\", \"Proxy inverso de alto rendimiento\")\n  spec.subcommand!(\"serve\", \"Inicia el servidor proxy\")\n  spec.subcommand!(\"check\", \"Valida el archivo de configuración\")\n  spec.count_flag!(\"verbose\", \"v\", \"Aumenta el nivel de detalle\")\n  spec.opt!(\"port\", \"p\", \"8080\", \"DM_PORT\", \"Puerto de escucha\")\n  spec.multi_opt!(\"header\", \"H\", \"Cabecera extra de respuesta (repetible)\")\n  spec.pos!(\"config\", false, \"Ruta al archivo de configuración\")\n\n  args = try spec.parse(argv)\n  return Ok(args.help_text) if args.help_requested?\n  return Ok(args.version_text) if args.version_requested?\n\n  port = try args.get_opt_i64(\"port\")\n  sub  = args.subcommand ?? \"serve\".to_string\n  hdrs = args.get_all(\"header\")\n  Ok(\"sub=#{sub} puerto=#{port} v=#{args.flag_count(\"verbose\")} cabeceras=#{hdrs.size}\")\nend"
        },
        {
          "title": "Parseo ad-hoc sin esquema para scripts rápidos",
          "caption": "Usa `cli.parse` directamente en utilidades ligeras que solo requieren banderas y posicionales básicos.",
          "code": "import std.os.cli\nimport std.error\n\n# Extrae banderas y posicionales al vuelo en un script auxiliar\ndef run_quick_script(argv: Array[String]) -> Result[Unit, ParseError]\n  args = try cli.parse(argv)\n  dry_run = args.has_flag?(\"dry-run\")\n  out_dir = args.get_opt_or(\"out\", \"./dist\")\n  target  = args.pos(0) ?? \"index.dm\".to_string\n  puts \"objetivo=#{target} salida=#{out_dir} simulacion=#{dry_run}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.os.cli\nimport std.error\n\n# Define y parsea la interfaz CLI de un proxy HTTP\ndef parse_server_cli(argv: Array[String]) -> Result[String, ParseError]\n  spec = CliSpec.new(\"dm-proxy\", \"1.0.0\", \"Proxy inverso de alto rendimiento\")\n  spec.subcommand!(\"serve\", \"Inicia el servidor proxy\")\n  spec.subcommand!(\"check\", \"Valida el archivo de configuración\")\n  spec.count_flag!(\"verbose\", \"v\", \"Aumenta el nivel de detalle\")\n  spec.opt!(\"port\", \"p\", \"8080\", \"DM_PORT\", \"Puerto de escucha\")\n  spec.multi_opt!(\"header\", \"H\", \"Cabecera extra de respuesta (repetible)\")\n  spec.pos!(\"config\", false, \"Ruta al archivo de configuración\")\n\n  args = try spec.parse(argv)\n  return Ok(args.help_text) if args.help_requested?\n  return Ok(args.version_text) if args.version_requested?\n\n  port = try args.get_opt_i64(\"port\")\n  sub  = args.subcommand ?? \"serve\".to_string\n  hdrs = args.get_all(\"header\")\n  Ok(\"sub=#{sub} puerto=#{port} v=#{args.flag_count(\"verbose\")} cabeceras=#{hdrs.size}\")\nend"
    },
    {
      "name": "std.os.term",
      "domain": "os",
      "sourceFile": "std/os/term.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Detección TTY, estilos ANSI/TrueColor con NO_COLOR, control de cursor, barras de progreso y TableBuilder.",
      "summary": "Ofrece introspección de TTY y tamaño (`isatty_stdout?`, `size`, `no_color?`), secuencias ANSI CSI de cursor y pantalla alterna, estilos 16/256/24-bit TrueColor respetando `NO_COLOR`, limpieza de escapes (`strip`, `visible_width`), barras de progreso y `TableBuilder` alineado por ancho Unicode, con 5 kernels verificados de geometría, color y progreso.",
      "why": "Escribir códigos ANSI crudos ensucia logs redirigidos, ignora `NO_COLOR=1` y desalinea tablas cuando las celdas contienen escapes invisibles o caracteres Unicode anchos. `std.os.term` gestiona TTY, `NO_COLOR` y ancho visible sin escapes automáticamente.",
      "when": "Importa `std.os.term` para reportes CLI interactivos, diagnósticos con color, barras de progreso, actualizaciones de pantalla TUI y tablas estilizadas. Para tablas ASCII simples sin color o formato numérico, usa `std.text.fmt`.",
      "how": "Los ayudantes de estilo consultan `no_color?` (`NO_COLOR` o `TERM=dumb`). `visible_width` elimina secuencias CSI (`ESC [ ...`) antes de delegar a `std.text.unicode.display_width`, permitiendo que `TableBuilder` alinee celdas con color, CJK o emojis. Cinco kernels (`clamp_coord`, `effective_dim`, `clamp_u8`, `progress_percent`, `progress_filled_cols`) están verificados formalmente.",
      "types": [
        "TableBuilder"
      ],
      "functions": [
        "clamp_coord",
        "effective_dim",
        "clamp_u8",
        "progress_percent",
        "progress_filled_cols",
        "isatty?",
        "isatty_stdin?",
        "isatty_stdout?",
        "isatty_stderr?",
        "no_color?",
        "cols",
        "rows",
        "size",
        "reset",
        "clear_screen",
        "clear_line",
        "clear_to_eol",
        "cursor_home",
        "cursor_hide",
        "cursor_show",
        "alt_screen_enter",
        "alt_screen_leave",
        "cursor_to",
        "cursor_up",
        "cursor_down",
        "cursor_right",
        "cursor_left",
        "wrap",
        "bold",
        "dim",
        "italic",
        "underline",
        "inverse",
        "strike",
        "black",
        "red",
        "green",
        "yellow",
        "blue",
        "magenta",
        "cyan",
        "white",
        "bright_black",
        "bright_red",
        "bright_green",
        "bright_yellow",
        "bright_blue",
        "bright_magenta",
        "bright_cyan",
        "bright_white",
        "fg256",
        "bg256",
        "rgb",
        "bg_rgb",
        "strip",
        "visible_width",
        "progress_bar"
      ],
      "typeDocs": {
        "TableBuilder": "Constructor incremental de tablas consciente de Unicode y escapes ANSI (`header!`, `row!`, `render`) que alinea columnas por ancho visible."
      },
      "fnDocs": {
        "clamp_coord": "Kernel verificado que acota coordenadas de cursor ANSI (base 1) a límites seguros.",
        "effective_dim": "Kernel verificado que devuelve la dimensión detectada del terminal o un respaldo seguro si es inválida.",
        "clamp_u8": "Kernel verificado que acota componentes de color RGB al rango `0..=255`.",
        "progress_percent": "Kernel verificado que calcula el porcentaje entero de avance en `0..=100` sin división por cero.",
        "progress_filled_cols": "Kernel verificado que calcula columnas rellenas de la barra de progreso en `0..=width`.",
        "isatty_stdout?": "Devuelve `true` si la salida estándar está conectada a un terminal interactivo.",
        "no_color?": "Devuelve `true` cuando `NO_COLOR` está definida o `TERM=dumb` (según no-color.org).",
        "size": "Devuelve las dimensiones actuales del terminal como `(cols, rows)` con respaldos seguros.",
        "bold": "Envuelve `text` en negrita ANSI (o devuelve texto plano si `no_color?`).",
        "green": "Estiliza `text` en color verde ANSI.",
        "red": "Estiliza `text` en color rojo ANSI.",
        "rgb": "Estiliza `text` con color TrueColor de 24 bits `(r, g, b)` acotado con `clamp_u8`.",
        "strip": "Elimina todas las secuencias de escape ANSI CSI de `text`.",
        "visible_width": "Mide las columnas visibles reales de `s` tras eliminar secuencias ANSI CSI.",
        "progress_bar": "Renderiza una barra de progreso textual de `width` columnas para `done` sobre `total`.",
        "cursor_to": "Devuelve la secuencia ANSI CSI que posiciona el cursor en `(row, col)` (base 1).",
        "TableBuilder#render": "Renderiza las cabeceras y filas acumuladas como una tabla alineada."
      },
      "examples": [
        {
          "title": "Tabla resumen de CI con barra de progreso y color",
          "caption": "Muestra un título TrueColor, barra de progreso verificada y `TableBuilder` estilizado que se degrada limpiamente bajo `NO_COLOR`.",
          "code": "import std.os.term\n\n# Imprime un resumen de compilación con barra de progreso y tabla alineada\ndef print_ci_summary(passed: Int64, total: Int64)\n  banner = term.bold(term.rgb(80, 220, 150, \"Pipeline CI de Demantoid\"))\n  bar = term.progress_bar(passed, total, 24)\n  pct = term.progress_percent(passed, total)\n  tbl = TableBuilder.new\n  tbl.header!([\"Fase\", \"Resultado\", \"Duración\"])\n  tbl.row!([\"dm check\",  term.green(\"OK\"), \"14 ms\"])\n  tbl.row!([\"dm verify\", term.cyan(\"319/319\"), \"29 ms\"])\n  tbl.row!([\"LLVM -O3\",  term.yellow(\"nativo\"), \"61 ms\"])\n  puts banner\n  puts \"Progreso: #{bar} #{pct}%\"\n  puts tbl.render\nend"
        },
        {
          "title": "Diseño adaptable y medición de ancho sin escapes ANSI",
          "caption": "Consulta el estado TTY y dimensiones `(cols, rows)` y verifica el ancho visible tras eliminar códigos ANSI.",
          "code": "import std.os.term\n\n# Imprime una insignia de estado y mide su ancho real en terminal\ndef print_status_badge(label: StrView, ok: Bool)\n  (w, h) = term.size\n  badge = if ok then term.green(\"[OK]\") else term.red(\"[FALLO]\") end\n  line = \"#{badge} #{term.bold(label)}\"\n  plain = term.strip(line)\n  puts line\n  puts \"tty=#{term.isatty_stdout?} term=#{w}x#{h} visible=#{term.visible_width(line)} plano=#{plain}\"\nend"
        }
      ],
      "snippet": "import std.os.term\n\n# Imprime un resumen de compilación con barra de progreso y tabla alineada\ndef print_ci_summary(passed: Int64, total: Int64)\n  banner = term.bold(term.rgb(80, 220, 150, \"Pipeline CI de Demantoid\"))\n  bar = term.progress_bar(passed, total, 24)\n  pct = term.progress_percent(passed, total)\n  tbl = TableBuilder.new\n  tbl.header!([\"Fase\", \"Resultado\", \"Duración\"])\n  tbl.row!([\"dm check\",  term.green(\"OK\"), \"14 ms\"])\n  tbl.row!([\"dm verify\", term.cyan(\"319/319\"), \"29 ms\"])\n  tbl.row!([\"LLVM -O3\",  term.yellow(\"nativo\"), \"61 ms\"])\n  puts banner\n  puts \"Progreso: #{bar} #{pct}%\"\n  puts tbl.render\nend"
    },
    {
      "name": "std.os.log",
      "domain": "os",
      "sourceFile": "std/os/log.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Logger estructurado por niveles que emite texto legible o JSON escapado a consola o cualquier std.io.Writer.",
      "summary": "Proporciona un logger estructurado por niveles (`LogLevel`: `Debug`, `Info`, `Warn`, `Error`) que soporta salida en texto legible o JSON escapado con marcas de tiempo ISO-8601 (`std.os.time`), pares clave-valor `LogField`, filtrado verificado formalmente (`level_rank`, `level_enabled?`) y envío a cualquier `std.io.Writer`.",
      "why": "Depurar con `puts` ad-hoc resulta insuficiente en producción, donde los logs deben filtrarse por severidad, incluir campos clave-valor correlacionados, emitirse como JSON válido para agregadores y dirigirse a archivos, búferes o cursores de prueba.",
      "when": "Importa `std.os.log` en servicios, demonios y herramientas CLI para observabilidad estructurada. Usa `Logger.new` en desarrollo local, `Logger.json` en producción y `write_entry!`/`write_entry_fields!` para dirigir salidas a `File`, `BufWriter` o `Cursor`.",
      "how": "`Logger` es un struct de valor configurado mediante métodos fluidos `.with_*`; el filtrado de severidad usa los kernels totales verificados `level_rank` y `level_enabled?`. El modo JSON escapa comillas, barras invertidas y caracteres de control para no producir jamás JSON malformado.",
      "types": [
        "LogLevel",
        "LogField",
        "Logger"
      ],
      "functions": [
        "level_rank",
        "level_enabled?",
        "level_name",
        "should_emit?",
        "field",
        "kv",
        "default_logger",
        "debug!",
        "info!",
        "warn!",
        "error!",
        "debug_kv!",
        "info_kv!",
        "warn_kv!",
        "error_kv!",
        "write_entry!",
        "write_entry_fields!"
      ],
      "typeDocs": {
        "LogLevel": "Enum de severidad ordenado `Debug < Info < Warn < Error`.",
        "LogField": "Par estructurado clave-valor adjunto a entradas de log (creado con `log.field(k, v)`).",
        "Logger": "Logger configurable por niveles que soporta texto o JSON escapado, timestamps ISO-8601, salida por consola y destinos `Writer` genéricos."
      },
      "fnDocs": {
        "level_rank": "Función total verificada que asigna a cada variante `LogLevel` un rango entero creciente (`0..=3`).",
        "level_enabled?": "Predicado verificado que devuelve `true` solo si `msg_level` iguala o supera `min_level`.",
        "level_name": "Función total que devuelve la etiqueta canónica en mayúsculas (`\"DEBUG\"`, `\"INFO\"`, `\"WARN\"`, `\"ERROR\"`).",
        "should_emit?": "Devuelve `true` si un mensaje de nivel `lvl` debe emitirse bajo el umbral `min_lvl`.",
        "field": "Construye un par estructurado clave-valor `LogField`.",
        "kv": "Alias conciso de `field(key, value)` para entradas de log estructuradas.",
        "default_logger": "Construye el logger por defecto leyendo `DM_LOG` (`debug|info|warn|error`) y `DM_LOG_FORMAT=json`.",
        "info!": "Emite un mensaje `Info` usando `default_logger` (existen también `debug!`, `warn!` y `error!`).",
        "info_kv!": "Emite un mensaje `Info` con `Array[LogField]` usando `default_logger` (existen también `debug_kv!`, `warn_kv!` y `error_kv!`).",
        "write_entry!": "Formatea y escribe una línea de log (si cumple `logger.min_level`) en cualquier destino `W: Writer`.",
        "write_entry_fields!": "Formatea y escribe una línea estructurada con metadatos `LogField` en cualquier destino `W: Writer`.",
        "Logger#new": "Crea un `Logger` en modo texto con nombre `name` y nivel por defecto `Info`.",
        "Logger#with_level": "Crea un `Logger` en modo texto con un `LogLevel` mínimo explícito.",
        "Logger#json": "Crea un `Logger` en modo JSON con nombre `name` y `LogLevel` mínimo.",
        "Logger#with_timestamps": "Devuelve una copia del logger activando o desactivando timestamps ISO-8601.",
        "Logger#format_fields": "Formatea un mensaje y su `Array[LogField]` sin realizar operaciones de E/S.",
        "Logger#log_fields!": "Emite directamente un mensaje estructurado con campos si cumple `min_level`.",
        "Logger#info!": "Emite un mensaje de nivel `Info` si está habilitado.",
        "Logger#warn!": "Emite un mensaje de nivel `Warn` si está habilitado.",
        "Logger#error!": "Emite un mensaje de nivel `Error` si está habilitado."
      },
      "examples": [
        {
          "title": "Registro JSON de peticiones HTTP hacia cualquier Writer genérico",
          "caption": "Configura un `Logger` JSON con timestamps y escribe campos estructurados en cualquier `std.io.Writer` (probado en memoria con `Cursor`).",
          "code": "import std.os.log\nimport std.io\nimport std.error\n\n# Escribe un evento HTTP estructurado en JSON hacia cualquier Writer\ndef log_http_request[W: Writer](mut sink: W, method: StrView, path: StrView, status: Int64) -> Result[Unit, IoError]\n  lg = Logger.json(\"http-api\", LogLevel::Info).with_timestamps(true)\n  fields = [\n    log.field(\"method\", method),\n    log.field(\"path\", path),\n    log.field(\"status\", \"#{status}\")\n  ]\n  lvl = if status >= 500 then LogLevel::Error elsif status >= 400 then LogLevel::Warn else LogLevel::Info end\n  log.write_entry_fields!(mut sink, lg, lvl, \"peticion completada\", fields)\nend\n\ndef demo_json_logs -> Result[String, IoError]\n  mut buf = Cursor.new\n  try log_http_request(mut buf, \"POST\", \"/v1/orders\", 201)\n  try log_http_request(mut buf, \"GET\", \"/v1/missing\", 404)\n  Ok(buf.to_string)\nend"
        },
        {
          "title": "Logger de texto configurado por entorno con filtrado por nivel",
          "caption": "Alterna dinámicamente entre `Debug` e `Info` desde `APP_DEBUG` y emite entradas estructuradas en texto.",
          "code": "import std.os.log\nimport std.os\n\n# Selecciona nivel de log según APP_DEBUG\ndef build_app_logger(component: StrView) -> Logger\n  debug_on = os.env_bool(\"APP_DEBUG\") ?? false\n  min_lvl = if debug_on then LogLevel::Debug else LogLevel::Info end\n  Logger.with_level(component, min_lvl).with_timestamps(true)\nend\n\ndef demo_text_logger\n  lg = build_app_logger(\"worker\")\n  lg.debug!(\"inicializando cache\")\n  lg.info!(\"worker listo\")\n  lg.log_fields!(LogLevel::Warn, \"reintento programado\", [log.field(\"intento\", \"2\"), log.field(\"espera\", \"250ms\")])\nend"
        }
      ],
      "snippet": "import std.os.log\nimport std.io\nimport std.error\n\n# Escribe un evento HTTP estructurado en JSON hacia cualquier Writer\ndef log_http_request[W: Writer](mut sink: W, method: StrView, path: StrView, status: Int64) -> Result[Unit, IoError]\n  lg = Logger.json(\"http-api\", LogLevel::Info).with_timestamps(true)\n  fields = [\n    log.field(\"method\", method),\n    log.field(\"path\", path),\n    log.field(\"status\", \"#{status}\")\n  ]\n  lvl = if status >= 500 then LogLevel::Error elsif status >= 400 then LogLevel::Warn else LogLevel::Info end\n  log.write_entry_fields!(mut sink, lg, lvl, \"peticion completada\", fields)\nend\n\ndef demo_json_logs -> Result[String, IoError]\n  mut buf = Cursor.new\n  try log_http_request(mut buf, \"POST\", \"/v1/orders\", 201)\n  try log_http_request(mut buf, \"GET\", \"/v1/missing\", 404)\n  Ok(buf.to_string)\nend"
    },
    {
      "name": "std.os.ffi",
      "domain": "os",
      "sourceFile": "std/os/ffi.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Wrappers RAII por allocator (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`), `CString`, `DmeScopedCTracker`, `sandbox: :process` y primitivas `trusted` C FFI.",
      "summary": "Proporciona la capa idiomática para interoperar con bibliotecas C junto a `#[repr(C)]`, `extern_spec` y `trusted(reason: \"...\")`: wrappers RAII disjuntos por allocator (`CAllocBuf` en `:libc`, `DmeRawBuf` en `:dme`, `ForeignHandle` con destructores propios, `OutSlot`, `CString`), rastreo de fugas DME (`DmeScopedCTracker`, `dme_owns_ptr?`), aislamiento por proceso (`run_process_sandbox`, `TaintedBytes`, `SandboxResult`), primitivas `trusted` de memoria cruda y kernels verificados de alineación y límites.",
      "why": "Interactuar con la ABI de C introduce desreferencias nulas, mezcla de allocators (DME vs `libc` vs allocators propios de librerías C), cadenas sin terminador NUL y fugas en caminos de error. `std.os.ffi` separa los heaps en el sistema de tipos, atrapa cruces ilegales en O(1) (`[DME FFI TRAP]`) y mantiene auditable la superficie `trusted` con `dm audit --strict-ffi`.",
      "when": "Importa `std.os.ffi` al escribir enlaces sobre bibliotecas C, gestionar búferes `:libc` (`CAllocBuf`) o `:dme` (`DmeRawBuf`), encapsular handles opacos (`ForeignHandle`), validar cadenas C (`CString`), auditar hooks DME (`DmeScopedCTracker`) o aislar código C no confiable (`run_process_sandbox`).",
      "how": "Todas las funciones que manipulan `RawPtr` crudo (`alloc`, `free`, `read_*`, `write_*!`, `memmove!`, `memset!`, `from_cstr`, `bytes_from_ptr`, `string_from_ptr`) están marcadas `pub trusted def` y requieren un bloque `trusted(reason: \"...\")` en el llamador. Los wrappers RAII (`CAllocBuf`, `DmeRawBuf`, `ForeignHandle`, `CString`, `DmeScopedCTracker`) encapsulan la limpieza determinista vía `impl Drop`.",
      "types": [
        "CAllocBuf",
        "DmeRawBuf",
        "CString",
        "ForeignHandle",
        "OutSlot",
        "DmeScopedCTracker",
        "TaintedBytes",
        "SandboxResult"
      ],
      "functions": [
        "ffi_align_size",
        "ffi_offset_in_bounds?",
        "null",
        "null?",
        "dme_owns_ptr?",
        "dme_ptr_kind",
        "from_cstr",
        "bytes_from_ptr",
        "string_from_ptr",
        "cstr_len",
        "alloc",
        "free",
        "c_strlen",
        "c_atoi",
        "c_abs",
        "c_getpid",
        "c_memcmp",
        "ptr_to_u64",
        "u64_to_ptr",
        "ptr_add",
        "read_u8",
        "read_u16",
        "read_u32",
        "read_u64",
        "write_u8!",
        "write_u16!",
        "write_u32!",
        "write_u64!",
        "memmove!",
        "memset!",
        "run_process_sandbox"
      ],
      "typeDocs": {
        "CAllocBuf": "Búfer RAII (`impl Drop`) en el heap `libc` (`alloc`, `from_raw`, `realloc!`, `as_ptr`, `into_raw!`, `free!`). Disjunto de `DmeRawBuf`; `from_raw` rechaza punteros DME.",
        "DmeRawBuf": "Búfer RAII (`impl Drop`) en el allocator DME (`alloc`, `from_raw`, `realloc!`, `usable_size`, `as_ptr`, `into_raw!`, `free!`).",
        "CString": "Cadena C validada sin bytes `\\0` interiores (`try_new`, `as_cstr`, `as_str`, `len`).",
        "ForeignHandle": "Handle RAII opaco con destructor `Fn(RawPtr)` (`from_raw`, `as_ptr`, `into_raw!`, `transfer_if!`, `close!`).",
        "OutSlot": "Ranura inicializada en `NULL` para parámetros de salida C `T**` (`empty`, `null?`, `get`, `set!`, `take_raw!`).",
        "DmeScopedCTracker": "Rastreador RAII de asignaciones activas en DME para bibliotecas C con hooks `dm_rt_dme_*` (`begin`, `live_count`, `live_bytes`, `finish!`).",
        "TaintedBytes": "Bytes copiados desde un sandbox aislado (copy-on-verify) que requieren validación explícita (`verify_max_len`, `verify_non_empty`).",
        "SandboxResult": "Resultado tipado de `run_process_sandbox`: `Ok(TaintedBytes, Int32) | Crashed | Timeout | SpawnError`."
      },
      "fnDocs": {
        "ffi_align_size": "Kernel verificado que redondea el tamaño `len` hacia arriba a una alineación potencia de dos `align`.",
        "ffi_offset_in_bounds?": "Kernel verificado que prueba que `[offset, offset + elem_size)` cabe en `total_len` sin desbordamiento.",
        "null": "Devuelve un `RawPtr` nulo tipado.",
        "null?": "Devuelve `true` si `ptr` es nulo.",
        "dme_owns_ptr?": "Consulta O(1) lock-free en el registro de segmentos DME: devuelve `true` si `p` pertenece a DME.",
        "dme_ptr_kind": "Devuelve el tipo de segmento DME: `0=FOREIGN`, `1=NORMAL`, `2=HUGE_HEAD`, `3=HUGE_CONT`.",
        "alloc": "`trusted`: reserva `bytes` inicializados a cero en el heap `libc` (`calloc`).",
        "free": "`trusted`: libera un puntero de `libc` (aborta con `[DME FFI TRAP]` si `ptr` pertenece a DME).",
        "from_cstr": "`trusted`: copia una cadena C terminada en NUL (`CStr`) a un `String` propietario (vacío si es nulo).",
        "bytes_from_ptr": "`trusted`: construye una vista `Bytes` zero-copy de `len` bytes sobre `ptr` (el llamador garantiza la validez de `ptr`).",
        "string_from_ptr": "`trusted`: copia `len` bytes desde `ptr` en un `String` propietario (vacío si es nulo).",
        "ptr_add": "`trusted`: calcula `base + offset` en bytes usando aritmética puntero-entero segura.",
        "read_u32": "`trusted`: lee un `UInt32` no alineado en endianness del host en `base + offset` (devuelve `0` si `base` es nulo).",
        "read_u64": "`trusted`: lee un `UInt64` no alineado en endianness del host en `base + offset` (devuelve `0` si `base` es nulo).",
        "write_u32!": "`trusted`: escribe un `UInt32` en endianness del host en `base + offset` (no-op si `base` es nulo).",
        "write_u64!": "`trusted`: escribe un `UInt64` en endianness del host en `base + offset` (no-op si `base` es nulo).",
        "memmove!": "`trusted`: copia `len` bytes de `src` a `dst` de forma segura incluso si las regiones se solapan.",
        "memset!": "`trusted`: rellena `len` bytes a partir de `dst` con el valor `byte`.",
        "c_strlen": "Envoltorio seguro sobre `strlen` de `libc`.",
        "c_memcmp": "Envoltorio seguro que compara `n` bytes de dos vistas `Bytes` mediante `memcmp`.",
        "c_getpid": "Devuelve el identificador de proceso del SO actual como `Int32`.",
        "run_process_sandbox": "`trusted`: ejecuta un worker C en un proceso hijo aislado con límites de memoria/CPU y timeout, devolviendo `SandboxResult`."
      },
      "examples": [
        {
          "title": "Búfer RAII `CAllocBuf` con alineación y límites verificados + acceso `trusted`",
          "caption": "Alinea el tamaño con `ffi_align_size`, reserva en `libc` mediante `CAllocBuf` (con `impl Drop`), verifica desplazamientos con `ffi_offset_in_bounds?` y aísla las lecturas/escrituras crudas en `trusted(reason: \"...\")`.",
          "code": "import std.os.ffi\n\n# Reserva un búfer `:libc` con limpieza RAII y acceso verificado dentro de `trusted`\ndef demo_verified_c_buffer -> UInt64\n  total = ffi.ffi_align_size(24_u64, 8_u64)\n  match CAllocBuf.alloc(total)\n    when None then 0_u64\n    when Some(buf) then\n      assert !ffi.dme_owns_ptr?(buf.as_ptr)\n      val = trusted(reason: \"offsets 0..4 and 8..16 are verified in bounds of live CAllocBuf\") do\n        ffi.memset!(buf.as_ptr, 0_u8, total)\n        if ffi.ffi_offset_in_bounds?(0_u64, 4_u64, total) && ffi.ffi_offset_in_bounds?(8_u64, 8_u64, total)\n          ffi.write_u32!(buf.as_ptr, 0_u64, 0xCAFE_BABE_u32)\n          ffi.write_u64!(buf.as_ptr, 8_u64, 987_654_321_u64)\n        end\n        hdr = ffi.read_u32(buf.as_ptr, 0_u64)\n        v = ffi.read_u64(buf.as_ptr, 8_u64)\n        puts \"cab=#{hdr} val=#{v} pid=#{ffi.c_getpid}\"\n        v\n      end\n      val\n  end\nend"
        },
        {
          "title": "`DmeRawBuf`, `CString` y `DmeScopedCTracker` (0 fugas verificadas)",
          "caption": "Combina `DmeRawBuf` (`:dme`), `CString` (sin NUL interno) y `DmeScopedCTracker` para comprobar que las asignaciones DME se liberan por completo.",
          "code": "import std.os.ffi\n\ndef demo_dme_buf_and_tracker\n  cstr = CString.try_new(\"ok\") or return\n  tracker = DmeScopedCTracker.begin\n  match DmeRawBuf.alloc(32_u64)\n    when Some(b) then\n      assert ffi.dme_owns_ptr?(b.as_ptr)\n      preview = trusted(reason: \"filling and reading 8 bytes inside live 32-byte DmeRawBuf\") do\n        ffi.memset!(b.as_ptr, 65_u8, 32_u64)\n        ffi.string_from_ptr(b.as_ptr, 8_u64)\n      end\n      puts \"vista=#{preview} strlen=#{ffi.c_strlen(cstr.as_str)}\"\n      b.free!\n    when None then puts \"reserva fallida\"\n  end\n  assert tracker.finish! == 0\nend"
        }
      ],
      "snippet": "import std.os.ffi\n\n# Reserva un búfer `:libc` con limpieza RAII y acceso verificado dentro de `trusted`\ndef demo_verified_c_buffer -> UInt64\n  total = ffi.ffi_align_size(24_u64, 8_u64)\n  match CAllocBuf.alloc(total)\n    when None then 0_u64\n    when Some(buf) then\n      assert !ffi.dme_owns_ptr?(buf.as_ptr)\n      trusted(reason: \"offsets 0..4 and 8..16 are verified in bounds of live CAllocBuf\") do\n        ffi.memset!(buf.as_ptr, 0_u8, total)\n        if ffi.ffi_offset_in_bounds?(0_u64, 4_u64, total) && ffi.ffi_offset_in_bounds?(8_u64, 8_u64, total)\n          ffi.write_u32!(buf.as_ptr, 0_u64, 0xCAFE_BABE_u32)\n          ffi.write_u64!(buf.as_ptr, 8_u64, 987_654_321_u64)\n        end\n        ffi.read_u64(buf.as_ptr, 8_u64)\n      end\n  end\nend"
    },
    {
      "name": "std.os.dynlib",
      "domain": "os",
      "sourceFile": "std/os/dynlib.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Cargador en runtime con políticas para Librerías Dinámicas Nativas de Demantoid (DLLD) e introspección DMMETA v1.",
      "summary": "Abre librerías `.so`, `.dylib` y `.dll` compiladas con `--shared --dm-abi`, decodifica su sección embebida `DMMETA v1`, aplica `DynLibPolicy` (`no_alloc`, `--verified`, capacidades, `specs_hash`, `abi_hash`), introspecciona modos MVS (`Borrow`/`Mut`/`Take`/`View`) y banderas `linear`, y resuelve punteros validados para `Ffi.call`.",
      "why": "Invocar `dlopen`/`LoadLibraryA` directamente omite las garantías de propiedad, linealidad, `no_alloc`, capacidades y verificación formal de Demantoid. `std.os.dynlib` falla de forma segura (fail-closed): rechaza librerías C sin `DMMETA v1` y exige políticas antes de exponer cualquier símbolo.",
      "when": "Importa `std.os.dynlib` al construir hosts de plugins nativos, módulos DSP/riesgo recargables o extensiones dinámicas de código cerrado que deban cumplir políticas estrictas de `no_alloc`, capacidades o `specs_hash`.",
      "how": "Envuelve la carga dinámica multiplataforma (`dlopen`/`dlsym`/`dlclose` en Unix y `LoadLibraryA`/`GetProcAddress`/`FreeLibrary` en Windows) en `demantoid-rt` tras un handle RAII `DynLib` (`impl Drop`). Invoca `@__dm_abi_descriptor(ptr %out_len)`, decodifica `DMMETA v1` con comprobación de límites y expone `param_mode_from_u8` (`verified total def`) junto a introspección y validación de políticas.",
      "types": [
        "DynLib",
        "DynLibPolicy",
        "ParamMode"
      ],
      "keySymbols": {
        "DynLib.open": "Abre una DLLD y decodifica `DMMETA v1`; rechaza librerías C planas sin `__dm_abi_descriptor`.",
        "DynLib.open_with_policy": "Abre una DLLD y valida `DynLibPolicy` (`no_alloc`, `--verified`, `allowed_caps`, `expected_specs_hash`, `expected_abi_hash`).",
        "DynLibPolicy.strict_pure": "Construye una política estricta que exige `no_alloc`, `--verified`, `CAP_NONE` y un `specs_hash` exacto.",
        "DynLib.symbol_param_mode": "Devuelve `ParamMode::Borrow | Mut | Take | View` para un parámetro desde `DMMETA v1`.",
        "DynLib.symbol_param_linear?": "Devuelve `true` si el parámetro corresponde a un `linear view struct`.",
        "DynLib.resolve_ptr": "Resuelve un puntero de símbolo exportado y validado listo para `Ffi.call[Ret](fp, ...)`."
      },
      "examples": [
        {
          "title": "Cargar un plugin DLLD puro y verificado con `DynLibPolicy.strict_pure`",
          "caption": "Valida `no_alloc`, `--verified`, cero capacidades y `specs_hash` exacto, y luego resuelve e invoca `safe_add_fee` dinámicamente.",
          "code": "import std.os.dynlib\nimport std.os.ffi\n\ndef load_and_call(path: StrView, specs_hash: StrView) -> UInt64\n  pol = dynlib.DynLibPolicy.strict_pure(specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(path, pol)\n    when Ok(l) then l\n    when Err(_) then return 0_u64\n  end\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n    when Ok(p) then p\n    when Err(_) then return 0_u64\n  end\n  trusted(reason: \"invocar símbolo safe_add_fee validado por DMMETA\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\nend"
        }
      ],
      "snippet": "import std.os.dynlib\nimport std.os.ffi\n\ndef load_and_call(path: StrView, specs_hash: StrView) -> UInt64\n  pol = dynlib.DynLibPolicy.strict_pure(specs_hash)\n  lib = match dynlib.DynLib.open_with_policy(path, pol)\n    when Ok(l) then l\n    when Err(_) then return 0_u64\n  end\n  fp = match lib.resolve_ptr(\"safe_add_fee\")\n    when Ok(p) then p\n    when Err(_) then return 0_u64\n  end\n  trusted(reason: \"invocar símbolo safe_add_fee validado por DMMETA\") do\n    Ffi.call[UInt64](fp, 1000_u64, 250_u64)\n  end\nend"
    },
    {
      "name": "std.sync.atomic",
      "domain": "sync",
      "sourceFile": "std/sync/atomic.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Celdas atómicas de hardware, CAS de 128 bits, órdenes de memoria y barreras para hilos sin bloqueos.",
      "summary": "Provee primitivas atómicas de hardware seguras entre hilos (`AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicBool`, celdas inline sin heap `InlineAtomic*` y `AtomicU128` alineada a 16 bytes) junto con órdenes de memoria explícitos y barreras de hardware.",
      "why": "Compartir contadores mutables, banderas de apagado o estado sin bloqueos entre hilos del sistema operativo sin sincronización produce condiciones de carrera y comportamiento indefinido. Aunque los mutex resuelven esto de forma segura, bloquear en cada incremento o verificación introduce contención en rutas críticas.",
      "when": "Importa `std.sync.atomic` para contadores lock-free, banderas de publicación, punteros versionados libres de ABA (`AtomicU128`) y estructuras concurrentes de bajo nivel compartidas en `task_scope`. Usa `std.sync.mutex` (`Locked[T]`, `RwLock`) al coordinar invariantes de múltiples campos, o `std.sync.channel` al transferir mensajes entre trabajadores.",
      "how": "Los atómicos en heap (`AtomicI64`, `AtomicU64`, `AtomicI32`, `AtomicBool`) envuelven celdas C11 `<stdatomic.h>` en `dm_rt` con limpieza determinista `impl Drop` para que las copias superficiales capturadas en `task_scope` apunten a la misma celda. Los tipos `InlineAtomic*` incrustan la palabra atómica directamente en un struct sin heap, mientras `AtomicU128` usa `#[repr(C, align(16))]` para emitir `LOCK CMPXCHG16B` en x86_64 y `CASP` en ARM64; `clamp_order` está verificado formalmente para acotar los órdenes de memoria.",
      "types": [
        "AtomicI64",
        "AtomicBool",
        "AtomicU64",
        "AtomicI32",
        "InlineAtomicI64",
        "InlineAtomicU64",
        "InlineAtomicI32",
        "InlineAtomicBool",
        "AtomicU128"
      ],
      "functions": [
        "clamp_order",
        "fence!",
        "fence_acquire",
        "fence_release",
        "fence_seq_cst"
      ],
      "typeDocs": {
        "AtomicI64": "Entero atómico de 64 bits con signo en heap y limpieza RAII, seguro para compartir entre hilos de `task_scope`.",
        "AtomicBool": "Booleano atómico en heap con gestión RAII, ideal para señales de disponibilidad y banderas de parada entre hilos.",
        "AtomicU64": "Entero atómico de 64 bits sin signo en heap con operaciones aritméticas y de máscaras de bits RMW.",
        "AtomicI32": "Entero atómico de 32 bits con signo en heap para contadores compactos y máquinas de estado lock-free.",
        "InlineAtomicI64": "Celda atómica inline de 64 bits con signo y cero asignaciones en heap, incrustable en structs.",
        "InlineAtomicU64": "Celda atómica inline de 64 bits sin signo con operaciones relaxed, acquire/release y seq_cst.",
        "InlineAtomicI32": "Celda atómica inline de 32 bits con signo y acceso directo a `RawPtr` mediante `as_ptr`.",
        "InlineAtomicBool": "Booleano atómico inline sin heap almacenado en una palabra de 32 bits para estructuras lock-free.",
        "AtomicU128": "Atómico de doble ancho de 128 bits alineado a 16 bytes (`#[repr(C, align(16))]`) para CAS etiquetado (`CMPXCHG16B` / `CASP`)."
      },
      "fnDocs": {
        "clamp_order": "Función total verificada formalmente que acota cualquier orden entero al rango válido `[ORDER_RELAXED, ORDER_SEQ_CST]`.",
        "fence!": "Emite una barrera de memoria de hardware con el orden C11 especificado (`ORDER_ACQUIRE`, `ORDER_RELEASE`, `ORDER_ACQ_REL` u `ORDER_SEQ_CST`).",
        "fence_acquire": "Emite una barrera acquire que impide reordenar lecturas o escrituras posteriores antes de este punto.",
        "fence_release": "Emite una barrera release que garantiza visibilidad de escrituras previas antes de almacenamientos posteriores.",
        "fence_seq_cst": "Emite una barrera de memoria completa secuencialmente consistente entre todos los hilos.",
        "AtomicI64#new": "Reserva un nuevo `AtomicI64` seguro entre hilos inicializado en `init` con limpieza `Drop` determinista.",
        "AtomicI64#load": "Carga atómicamente el valor `Int64` actual con orden secuencialmente consistente.",
        "AtomicI64#load_ord": "Carga atómicamente el valor `Int64` actual usando una constante explícita de orden de memoria.",
        "AtomicI64#store!": "Escribe `val` atómicamente con orden secuencialmente consistente.",
        "AtomicI64#store_ord!": "Escribe `val` atómicamente usando un orden explícito como `ORDER_RELEASE`.",
        "AtomicI64#fetch_add!": "Suma `delta` de forma atómica y devuelve el valor anterior.",
        "AtomicI64#compare_exchange!": "Reemplaza `expected` por `desired` atómicamente si coinciden, devolviendo `true` en caso de éxito.",
        "AtomicBool#load_ord": "Carga la bandera booleana con orden explícito (típicamente `ORDER_ACQUIRE` en el consumidor).",
        "AtomicBool#store_ord!": "Almacena la bandera booleana con orden explícito (típicamente `ORDER_RELEASE` en el publicador).",
        "AtomicU128#pack": "Empaqueta una carga útil de 64 bits (`lo`) y una etiqueta de versión de 64 bits (`hi`) en un `UInt128` para CAS libre de ABA.",
        "AtomicU128#compare_exchange!": "Ejecuta una comparación e intercambio atómico de 128 bits en hardware (`LOCK CMPXCHG16B` / `CASP`), devolviendo `true` si actualizó."
      },
      "examples": [
        {
          "title": "Contador sin bloqueos entre hilos y señal Release/Acquire",
          "caption": "Comparte un contador `AtomicI64` y una bandera `AtomicBool` entre hilos reales del SO dentro de `task_scope` sin mutex.",
          "code": "import std.sync.atomic\n\ndef parallel_metrics_demo\n  processed = AtomicI64.new(0)\n  done = AtomicBool.new(false)\n\n  task_scope do |s|\n    w1 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    w2 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    _ = w1.join + w2.join\n    # Publicar el conteo final con semántica release\n    done.store_ord!(true, atomic.ORDER_RELEASE)\n  end\n\n  if done.load_ord(atomic.ORDER_ACQUIRE)\n    # Reclamar una transición CAS final de 20_000 -> 0\n    reset_ok = processed.compare_exchange!(20_000, 0)\n    puts \"reset=#{reset_ok} final=#{processed.load}\"\n  end\nend"
        },
        {
          "title": "Estado versionado libre de ABA con AtomicU128",
          "caption": "Empaqueta un valor de 64 bits y un contador de generación en `AtomicU128` para un CAS de doble ancho.",
          "code": "import std.sync.atomic\n\ndef versioned_cas_update(mut cell: AtomicU128, new_payload: UInt64) -> Bool\n  cur = cell.load_acquire\n  old_payload = AtomicU128.unpack_lo(cur)\n  old_gen = AtomicU128.unpack_hi(cur)\n\n  next_val = AtomicU128.pack(new_payload, old_gen + 1_u64)\n  updated = cell.compare_exchange!(cur, next_val)\n  puts \"carga #{old_payload} -> #{new_payload} (gen #{old_gen} -> #{old_gen + 1_u64}) ok=#{updated}\"\n  updated\nend\n\ndef demo_u128\n  mut head = AtomicU128.new(AtomicU128.pack(100_u64, 1_u64))\n  _ = versioned_cas_update(mut head, 250_u64)\n  atomic.fence_seq_cst\nend"
        }
      ],
      "snippet": "import std.sync.atomic\n\ndef parallel_metrics_demo\n  processed = AtomicI64.new(0)\n  done = AtomicBool.new(false)\n\n  task_scope do |s|\n    w1 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    w2 = s.spawn do\n      i = 0\n      while i < 10_000\n        processed.fetch_add!(1)\n        i += 1\n      end\n      0\n    end\n\n    _ = w1.join + w2.join\n    # Publicar el conteo final con semántica release\n    done.store_ord!(true, atomic.ORDER_RELEASE)\n  end\n\n  if done.load_ord(atomic.ORDER_ACQUIRE)\n    # Reclamar una transición CAS final de 20_000 -> 0\n    reset_ok = processed.compare_exchange!(20_000, 0)\n    puts \"reset=#{reset_ok} final=#{processed.load}\"\n  end\nend"
    },
    {
      "name": "std.sync.mutex",
      "domain": "sync",
      "sourceFile": "std/sync/mutex.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Mutex POSIX, RwLock, Condvar, Barrier, Semaphore y contenedores seguros Locked[T] y OnceCell[T].",
      "summary": "Proporciona un kit completo de sincronización POSIX con limpieza RAII determinista (`Mutex`, `MutexI64`, `RwLock`, `Condvar`, `Barrier`, `OnceFlag`, `Semaphore`) junto con los contenedores seguros entre hilos `Locked[T]` (bloque con alcance `lock! do |mut v| ... end`, sin requisito `Clone`) y `OnceCell[T: Clone]`.",
      "why": "Coordinar estado compartido complejo, cachés con muchas lecturas, límites de concurrencia y pipelines por fases requiere primitivas bloqueantes del sistema operativo en lugar de espera activa sobre atómicos. Gestionar punteros pthread a mano es propenso a errores y fugas en retornos tempranos.",
      "when": "Usa `Locked[T]` y `OnceCell[T]` para compartir estado sin carreras e inicializar recursos una sola vez entre hilos de `task_scope`. Usa `RwLock` para configuraciones mayormente de lectura, `Semaphore` para limitar trabajos simultáneos, `Barrier` para algoritmos por fases y `Mutex` + `Condvar` para esperas personalizadas; prefiere `std.sync.channel` para colas productor-consumidor.",
      "how": "`Mutex`, `RwLock` y `Condvar` envuelven `pthread_mutex_t`, `pthread_rwlock_t` y `pthread_cond_t` vía `dm_rt` con destructores `impl Drop`. Los genéricos `Locked[T]` y `OnceCell[T]` alojan su valor en un arreglo de un elemento protegido por `Mutex` (más un camino rápido con `AtomicBool` en `OnceCell`) para que las capturas en `task_scope` compartan la misma celda; `barrier_next_gen` y `semaphore_add_permits` están verificados formalmente contra desbordamiento.",
      "types": [
        "Mutex",
        "MutexI64",
        "RwLock",
        "Condvar",
        "Barrier",
        "OnceFlag",
        "Semaphore",
        "Locked",
        "OnceCell"
      ],
      "functions": [
        "barrier_next_gen",
        "semaphore_add_permits"
      ],
      "typeDocs": {
        "Mutex": "Candado de exclusión mutua POSIX (`pthread_mutex_t`) con limpieza RAII determinista vía `Drop`.",
        "MutexI64": "Entero de 64 bits protegido por mutex con métodos convenientes `get`, `set!`, `add!` y `swap!`.",
        "RwLock": "Candado lector-escritor (`pthread_rwlock_t`) que permite múltiples lectores simultáneos o un único escritor exclusivo.",
        "Condvar": "Variable de condición (`pthread_cond_t`) para suspender hilos hasta que un predicado protegido por `Mutex` se cumpla.",
        "Barrier": "Barrera reutilizable de sincronización que libera a todos los `parties` a la vez y elige exactamente un líder por generación.",
        "OnceFlag": "Compuerta atómica ligera de ejecución única que garantiza que una inicialización ocurra a lo sumo una vez.",
        "Semaphore": "Semáforo contador construido con `Mutex` + `Condvar` + `AtomicI64` para limitar concurrencia sobre un recurso.",
        "Locked": "Envoltorio genérico `Locked[T]` (sin restricción `Clone`) que empareja una ranura en heap con un `Mutex`; accede o muta `T` exclusivamente dentro de `locked.lock! do |mut v| ... end`.",
        "OnceCell": "Contenedor genérico `OnceCell[T: Clone]` seguro entre hilos que se inicializa una única vez con lecturas rápidas tras publicarse."
      },
      "fnDocs": {
        "barrier_next_gen": "Kernel verificado formalmente que avanza la generación de una barrera sin desbordamiento entero.",
        "semaphore_add_permits": "Kernel verificado formalmente que suma permisos a un semáforo evitando desbordamiento con signo.",
        "Mutex#lock!": "Bloquea el hilo actual hasta adquirir la propiedad exclusiva del mutex.",
        "Mutex#try_lock!": "Intenta adquirir el mutex sin bloquear, devolviendo `true` si lo consigue.",
        "Mutex#unlock!": "Libera la propiedad exclusiva del mutex para permitir avanzar a otros hilos en espera.",
        "RwLock#read_lock!": "Adquiere acceso compartido de lectura permitiendo múltiples lectores concurrentes mientras bloquea escritores.",
        "RwLock#write_lock!": "Adquiere acceso exclusivo de escritura bloqueando hasta que terminen lectores y escritores activos.",
        "Condvar#wait!": "Libera `mtx` atómicamente, suspende el hilo hasta recibir notificación y vuelve a adquirir `mtx` antes de retornar.",
        "Condvar#wait_timeout_ms!": "Espera hasta `timeout_ms` milisegundos por una notificación, devolviendo `true` si despertó antes de expirar.",
        "Barrier#wait!": "Bloquea hasta que lleguen todos los `parties`; devuelve `true` solo al hilo líder elegido y `false` al resto.",
        "Semaphore#acquire!": "Consume un permiso disponible, bloqueando hasta que otro hilo llame `release!` si no quedan permisos.",
        "Semaphore#release!": "Devuelve un permiso al semáforo y despierta a un hilo que esté esperando.",
        "OnceCell#get_or_init!": "Inicializa la celda con `val` en el primer invocador y devuelve el valor ganador a todos los hilos.",
        "Locked#new": "Crea una nueva celda protegida por mutex `Locked[T]` tomando propiedad de `val` (`Locked[T].new(take val)`).",
        "Locked#lock!": "Adquiere el mutex, cede acceso exclusivo `mut v: T` al bloque inline (`locked.lock! do |mut v| ... end`) y garantiza el desbloqueo al salir."
      },
      "examples": [
        {
          "title": "Concurrencia acotada con Semaphore y configuración en OnceCell",
          "caption": "Inicializa la configuración una sola vez con `OnceCell[String]` y limita trabajadores simultáneos con `Semaphore` y `defer`.",
          "code": "import std.sync.mutex\nimport std.sync.thread\n\ndef bounded_pool_demo\n  endpoint = OnceCell[String].new\n  permits = Semaphore.new(2)\n  completed = MutexI64.new(0)\n\n  task_scope do |s|\n    i = 0\n    while i < 4\n      id = i\n      _ = s.spawn do\n        url = endpoint.get_or_init!(take \"https://api.example.com\".to_string)\n        permits.acquire!\n        defer { permits.release! }\n\n        thread.sleep_ms(10)\n        n = completed.add!(1)\n        puts \"trabajador=#{id} url=#{url} listo=#{n}\"\n        0\n      end\n      i += 1\n    end\n  end\n\n  puts \"total_completados=#{completed.get} permisos_libres=#{permits.available}\"\nend"
        },
        {
          "title": "Cómputo paralelo en dos fases con Barrier y Locked[T]",
          "caption": "Sincroniza tres hilos entre fases con `Barrier`, elige un único líder para actualizar el estado dentro de `Locked[String].lock! do |mut v| ... end` y lo lee de forma segura.",
          "code": "import std.sync.mutex\n\ndef phased_pipeline_demo\n  bar = Barrier.new(3)\n  stage = Locked[String].new(take \"iniciando\".to_string)\n\n  leaders = task_scope do |s|\n    w1 = s.spawn do\n      is_leader = bar.wait!\n      if is_leader then stage.lock! do |mut st| st = \"fase-2\".to_string end end\n      _ = bar.wait!\n      if is_leader then 1 else 0 end\n    end\n\n    w2 = s.spawn do\n      is_leader = bar.wait!\n      if is_leader then stage.lock! do |mut st| st = \"fase-2\".to_string end end\n      _ = bar.wait!\n      if is_leader then 1 else 0 end\n    end\n\n    main_leader = bar.wait!\n    if main_leader then stage.lock! do |mut st| st = \"fase-2\".to_string end end\n    _ = bar.wait!\n\n    (if main_leader then 1 else 0 end) + w1.join + w2.join\n  end\n\n  stage.lock! do |mut st|\n    puts \"lideres_elegidos=#{leaders} etapa=#{st}\"\n  end\nend"
        }
      ],
      "snippet": "import std.sync.mutex\nimport std.sync.thread\n\ndef bounded_pool_demo\n  endpoint = OnceCell[String].new\n  permits = Semaphore.new(2)\n  completed = MutexI64.new(0)\n\n  task_scope do |s|\n    i = 0\n    while i < 4\n      id = i\n      _ = s.spawn do\n        url = endpoint.get_or_init!(take \"https://api.example.com\".to_string)\n        permits.acquire!\n        defer { permits.release! }\n\n        thread.sleep_ms(10)\n        n = completed.add!(1)\n        puts \"trabajador=#{id} url=#{url} listo=#{n}\"\n        0\n      end\n      i += 1\n    end\n  end\n\n  puts \"total_completados=#{completed.get} permisos_libres=#{permits.available}\"\nend"
    },
    {
      "name": "std.sync.channel",
      "domain": "sync",
      "sourceFile": "std/sync/channel.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Canales MPMC acotados y no acotados seguros entre hilos más un buffer circular SPSC sin heap.",
      "summary": "Provee canales multiproductor-multiconsumidor (`Channel[T]`, `ChannelI64`, `ChannelStr`) con contrapresión y cierre limpio para hilos de `task_scope`, además del buffer circular en pila `SpscRingI64`.",
      "why": "Pasar tareas, resultados o eventos entre hilos combinando manualmente mutexes, variables de condición y colas suele introducir notificaciones perdidas, interbloqueos al cerrar o crecimiento descontrolado de memoria bajo picos de carga.",
      "when": "Usa `Channel[T].bounded(cap)` cuando los productores deban aplicar contrapresión a los consumidores en `task_scope`, o `Channel[T].unbounded` para colas con ráfagas. Elige `ChannelI64` / `ChannelStr` para colas pthread nativas sin sobrecarga genérica, o `SpscRingI64` para tuberías SPSC de ultra baja latencia de 256 ranuras.",
      "how": "El genérico `Channel[T]` combina un `Mutex`, dos `Condvar` (`not_empty` y `not_full`) y una `Deque[T]` dentro de un slot compartido en heap para que las capturas en `task_scope` compartan la misma cola. `ChannelI64` y `ChannelStr` envuelven colas pthread nativas en `dm_rt` con `impl Drop`. `SpscRingI64` está alineado a línea de caché (`#[repr(C, align(64))]`) separando `head` y `tail` para evitar false sharing, con kernels verificados `spsc_next` y `spsc_len`.",
      "types": [
        "Channel",
        "ChannelI64",
        "ChannelStr",
        "SpscRingI64"
      ],
      "functions": [
        "spsc_next",
        "spsc_len",
        "select_first"
      ],
      "typeDocs": {
        "Channel": "Canal MPMC genérico seguro entre hilos (`Channel[T]`) con contrapresión acotada, modo no acotado y vaciado limpio al cerrar.",
        "ChannelI64": "Canal MPMC nativo sobre pthread en `dm_rt` especializado para mensajes `Int64` con `impl Drop` determinista.",
        "ChannelStr": "Canal MPMC nativo sobre pthread en `dm_rt` para mensajes de texto (`StrView` entrada, `String` salida) con `impl Drop`.",
        "SpscRingI64": "Buffer circular SPSC de 256 ranuras en pila, alineado a 64 bytes (`#[repr(C, align(64))]`) y con cero asignaciones en heap."
      },
      "fnDocs": {
        "spsc_next": "Kernel verificado formalmente que envuelve el índice circular garantizando permanecer dentro de `0...cap`.",
        "spsc_len": "Kernel verificado formalmente que calcula la distancia circular de elementos ocupados en `0...cap` sin subdesbordamiento.",
        "Channel#bounded": "Crea un `Channel[T]` MPMC acotado que bloquea a los emisores cuando hay `cap` elementos hasta que se consuman.",
        "Channel#unbounded": "Crea un `Channel[T]` MPMC sin límite de capacidad cuyo `send!` nunca bloquea por llenado.",
        "Channel#send!": "Mueve `v` al canal, bloqueando si está lleno y devolviendo `Err(IoError)` si el canal ya fue cerrado.",
        "Channel#try_send!": "Intenta encolar `v` sin bloquear, devolviendo `Err(IoError)` si está lleno o cerrado.",
        "Channel#recv!": "Bloquea hasta recibir un elemento devolviendo `Some(v)`, o `None` cuando el canal se cierra y vacía por completo.",
        "Channel#try_recv!": "Recepción no bloqueante que devuelve `Some(v)` si hay datos disponibles o `None` si está vacío.",
        "Channel#recv_timeout!": "Recepción bloqueante con límite de tiempo en milisegundos (`Option[T]`).",
        "select_first": "Espera sobre dos canales `a` y `b` devolviendo el primer elemento disponible antes de `timeout_ms` (o `None`).",
        "Channel#close!": "Marca el canal como cerrado y despierta a emisores y receptores bloqueados para drenar los elementos pendientes.",
        "ChannelI64#bounded": "Crea un canal `Int64` acotado respaldado por pthread nativo con capacidad `cap`.",
        "ChannelStr#send!": "Envía un `StrView` al canal nativo de cadenas, copiándolo en la cola interna.",
        "SpscRingI64#push!": "Inserta un `Int64` en el buffer circular de 256 ranuras, devolviendo `false` si está lleno.",
        "SpscRingI64#pop!": "Extrae y devuelve el `Int64` más antiguo del buffer circular, o `None` si está vacío."
      },
      "examples": [
        {
          "title": "Pool MPMC acotado con vaciado limpio al cerrar",
          "caption": "Distribuye trabajos entre dos hilos consumidores con `Channel[Int64].bounded(16)`, cierra limpiamente al terminar el productor y suma resultados.",
          "code": "import std.sync.channel\n\ndef mpmc_pipeline -> Int64\n  jobs = Channel[Int64].bounded(16)\n\n  total = task_scope do |s|\n    prod = s.spawn do\n      i = 1\n      while i <= 50\n        _ = jobs.send!(take i)\n        i += 1\n      end\n      jobs.close!\n      0\n    end\n\n    c1 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    c2 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    _ = prod.join\n    c1.join + c2.join\n  end\n\n  puts \"suma_trabajos_duplicados=#{total}\"\n  total\nend"
        },
        {
          "title": "Agrupación de telemetría sin heap con SpscRingI64",
          "caption": "Almacena muestras de latencia en un buffer circular `SpscRingI64` alineado a caché sin asignar en el heap.",
          "code": "import std.sync.channel\n\ndef flush_latency_batch\n  ring = SpscRingI64.new\n  samples = [120, 145, 98, 210, 134]\n  for us in samples\n    break if !ring.push!(us)\n  end\n\n  puts \"en_buffer=#{ring.size} capacidad=#{ring.capacity}\"\n  total = 0\n  count = 0\n  while !ring.empty?\n    if v = ring.pop!\n      total += v\n      count += 1\n    end\n  end\n  puts \"promedio_us=#{if count > 0 then total / count else 0 end}\"\nend"
        }
      ],
      "snippet": "import std.sync.channel\n\ndef mpmc_pipeline -> Int64\n  jobs = Channel[Int64].bounded(16)\n\n  total = task_scope do |s|\n    prod = s.spawn do\n      i = 1\n      while i <= 50\n        _ = jobs.send!(take i)\n        i += 1\n      end\n      jobs.close!\n      0\n    end\n\n    c1 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    c2 = s.spawn do\n      acc = 0\n      while Some(item) = jobs.recv!\n        acc += item * 2\n      end\n      acc\n    end\n\n    _ = prod.join\n    c1.join + c2.join\n  end\n\n  puts \"suma_trabajos_duplicados=#{total}\"\n  total\nend"
    },
    {
      "name": "std.sync.thread",
      "domain": "sync",
      "sourceFile": "std/sync/thread.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Control de hilos del SO sin heap: pausas, yield cooperativo, IDs, núcleos y Deadline monotónico.",
      "summary": "Módulo `no_alloc` que ofrece control de ejecución de hilos del SO (`sleep_ns`, `sleep_ms`, `yield_now!`, `current_id`, `available_parallelism`) y el presupuesto de tiempo monotónico `Deadline`.",
      "why": "Los bucles de reintento, esperas progresivas y sondeos acotados necesitan plazos monotónicos inmunes a saltos del reloj NTP, junto con pausas portables, cesión al planificador y conteo de núcleos sin depender del heap.",
      "when": "Importa `std.sync.thread` para regular bucles de reintento, dimensionar pools con `available_parallelism`, etiquetar logs con `current_id` o imponer timeouts globales con `Deadline`. Para lanzar hilos usa la estructura nativa `task_scope do |s|`; para reducciones paralelas usa `std.sync.par`.",
      "how": "Declarado `no_alloc`, delega directamente a envoltorios en `dm_rt` sobre `nanosleep`, `sched_yield`, `pthread_self`, `sysconf(_SC_NPROCESSORS_ONLN)` y `CLOCK_MONOTONIC`. Los kernels `ms_to_ns_safe` y `remaining_ns` están verificados formalmente para saturar sin desbordamiento ni valores negativos.",
      "types": [
        "Deadline"
      ],
      "functions": [
        "ms_to_ns_safe",
        "remaining_ns",
        "sleep_ns",
        "sleep_ms",
        "yield_now!",
        "current_id",
        "available_parallelism"
      ],
      "typeDocs": {
        "Deadline": "Presupuesto temporal monotónico (`deadline_ns: Int64`) que rastrea si un plazo expiró y cuánto tiempo resta."
      },
      "fnDocs": {
        "ms_to_ns_safe": "Conversión verificada formalmente de milisegundos a nanosegundos que acota negativos a cero y evita desbordamiento de 64 bits.",
        "remaining_ns": "Cálculo verificado formalmente que devuelve los nanosegundos restantes hasta `deadline_ns`, acotado a cero al expirar.",
        "sleep_ns": "Suspende el hilo actual del SO durante al menos `ns` nanosegundos (sin efecto si es menor o igual a cero).",
        "sleep_ms": "Suspende el hilo actual del SO durante al menos `ms` milisegundos con conversión segura ante desbordamiento.",
        "yield_now!": "Sugiere al planificador del SO ceder la rodaja actual de CPU a otro hilo listo para ejecutarse.",
        "current_id": "Devuelve un identificador `UInt64` único por plataforma para el hilo del SO en ejecución.",
        "available_parallelism": "Consulta el número de núcleos lógicos de CPU disponibles para el proceso (siempre al menos 1).",
        "Deadline#after_ns": "Construye un `Deadline` que expira `ns` nanosegundos después del reloj monotónico actual.",
        "Deadline#after_ms": "Construye un `Deadline` que expira dentro de `ms` milisegundos.",
        "Deadline#expired?": "Devuelve `true` cuando el reloj monotónico alcanza o supera el plazo.",
        "Deadline#remaining_ns": "Devuelve los nanosegundos restantes antes de expirar, o `0` si ya venció.",
        "Deadline#remaining_ms": "Devuelve los milisegundos completos restantes antes de expirar, o `0` si ya venció."
      },
      "examples": [
        {
          "title": "Bucle de reintento acotado con backoff exponencial y Deadline",
          "caption": "Reintenta una operación con espera progresiva acotada hasta lograr éxito o vencer el `Deadline` monotónico.",
          "code": "import std.sync.thread\n\ndef wait_for_service(budget_ms: Int64) -> Bool\n  dl = Deadline.after_ms(budget_ms)\n  delay = 5\n  attempts = 0\n\n  while !dl.expired?\n    attempts += 1\n    # Sondeo simulado de disponibilidad (éxito en el 4.º intento)\n    return true if attempts >= 4\n\n    rem = dl.remaining_ms\n    wait = if delay < rem then delay else rem end\n    thread.sleep_ms(wait) if wait > 0\n    delay = if delay * 2 <= 50 then delay * 2 else 50 end\n  end\n  false\nend\n\ndef demo_deadline\n  ready = wait_for_service(200)\n  puts \"tid=#{thread.current_id} listo=#{ready}\"\nend"
        },
        {
          "title": "Dimensionado de workers según hardware y yield cooperativo",
          "caption": "Consulta `available_parallelism` para elegir el número de hilos y cede el turno limpiamente.",
          "code": "import std.sync.thread\n\ndef recommend_workers(max_cap: Int64) -> Int64\n  cores = thread.available_parallelism\n  if cores > max_cap then max_cap else cores end\nend\n\ndef demo_thread_info\n  workers = recommend_workers(8)\n  puts \"nucleos_logicos=#{thread.available_parallelism} workers_elegidos=#{workers}\"\n  thread.yield_now!\n  puts \"ejecutando_en_hilo=#{thread.current_id}\"\nend"
        }
      ],
      "snippet": "import std.sync.thread\n\ndef wait_for_service(budget_ms: Int64) -> Bool\n  dl = Deadline.after_ms(budget_ms)\n  delay = 5\n  attempts = 0\n\n  while !dl.expired?\n    attempts += 1\n    # Sondeo simulado de disponibilidad (éxito en el 4.º intento)\n    return true if attempts >= 4\n\n    rem = dl.remaining_ms\n    wait = if delay < rem then delay else rem end\n    thread.sleep_ms(wait) if wait > 0\n    delay = if delay * 2 <= 50 then delay * 2 else 50 end\n  end\n  false\nend\n\ndef demo_deadline\n  ready = wait_for_service(200)\n  puts \"tid=#{thread.current_id} listo=#{ready}\"\nend"
    },
    {
      "name": "std.sync.par",
      "domain": "sync",
      "sourceFile": "std/sync/par.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Reducciones paralelas de arreglos, producto punto, escalado y particionado de rangos verificado.",
      "summary": "Acelera reducciones numéricas de arreglos (`sum_i64`, `sum_f64`, `dot_f64`, `min_i64`, `max_i64`) y transformaciones en sitio (`scale_f64!`) sobre hilos `task_scope` con respaldo secuencial automático en entradas pequeñas.",
      "why": "Escribir manualmente la distribución en hilos, partición de índices y guardas de límites para cada bucle paralelo es repetitivo y propenso a errores de borde o sobrecarga de hilos que ralentiza arreglos pequeños.",
      "when": "Importa `std.sync.par` para arreglos numéricos grandes donde el paralelismo multinúcleo supera el costo de lanzar hilos, o usa `chunk_range` y `num_threads` para particionar bucles propios. Para vectorización en un núcleo usa `std.core.simd` o `std.math.linalg`; para GPU usa `std.gpu`.",
      "how": "Cada reducción consulta el umbral paralelo de ejecución (configurable con `--par-threshold <n>`), recurriendo a un bucle secuencial rápido para tamaños pequeños y repartiendo dinámicamente entre `num_threads` hilos en un `task_scope` para bloques grandes. Tres kernels verificados formalmente (`chunk_bounds`, `clamp_threads`, `effective_chunks`) garantizan rangos estrictamente dentro de `[0, total]` sin solapamientos.",
      "types": [],
      "functions": [
        "chunk_bounds",
        "clamp_threads",
        "effective_chunks",
        "num_threads",
        "chunk_range",
        "sum_i64_with_threads",
        "sum_i64",
        "sum_f64_with_threads",
        "sum_f64",
        "dot_f64_with_threads",
        "dot_f64",
        "min_i64_with_threads",
        "min_i64",
        "max_i64_with_threads",
        "max_i64",
        "scale_f64_with_threads!",
        "scale_f64!",
        "try_map"
      ],
      "typeDocs": {},
      "fnDocs": {
        "chunk_bounds": "Kernel total verificado formalmente que acota `start + chunk_size` en `[start, total]` sin desbordamiento.",
        "clamp_threads": "Kernel verificado formalmente que acota la cantidad de hilos solicitada a un rango positivo seguro.",
        "effective_chunks": "Kernel verificado formalmente que calcula cuántos bloques crear dados `total`, `max_threads` y `min_chunk`.",
        "num_threads": "Devuelve el número activo de hilos trabajadores para operaciones paralelas según los núcleos disponibles.",
        "chunk_range": "Calcula el rango semiabierto `[start, end)` de índices asignado al bloque `idx` de `num_chunks`.",
        "sum_i64": "Calcula la suma de un `Array[Int64]` en paralelo con el umbral y conteo de hilos por defecto.",
        "sum_i64_with_threads": "Calcula la suma de un `Array[Int64]` especificando explícitamente `req_threads`.",
        "sum_f64": "Calcula la suma de un `Array[Float64]` en paralelo por bloques.",
        "dot_f64": "Calcula en paralelo el producto punto de dos vectores `Array[Float64]`.",
        "min_i64": "Encuentra el elemento mínimo de un `Array[Int64]` en paralelo, devolviendo `None` si está vacío.",
        "max_i64": "Encuentra el elemento máximo de un `Array[Int64]` en paralelo, devolviendo `None` si está vacío.",
        "scale_f64!": "Multiplica cada elemento de `mut arr` por `factor` en sitio usando trabajadores paralelos.",
        "scale_f64_with_threads!": "Escala `mut arr` en sitio por `factor` usando explícitamente `req_threads` hilos.",
        "try_map": "Aplica `f: Fn(T) -> Result[U, E]` sobre un arreglo propagando el primer `Err(e)`."
      },
      "examples": [
        {
          "title": "Reducciones numéricas paralelas y normalización de vectores",
          "caption": "Calcula producto punto y suma en paralelo, escala un vector en sitio y obtiene mínimo y máximo.",
          "code": "import std.sync.par\n\ndef analyze_signals\n  weights = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]\n  readings = [10.0, 12.5, 9.0, 14.0, 11.5, 13.0, 15.0, 16.5]\n\n  weighted_sum = par.dot_f64(weights, readings)\n  par.scale_f64!(mut readings, 0.5)\n  half_total = par.sum_f64(readings)\n\n  latencies = [42, 18, 95, 31, 77, 12, 64]\n  lo = par.min_i64(latencies) ?? 0\n  hi = par.max_i64(latencies) ?? 0\n  puts \"dot=#{weighted_sum} suma_escalada=#{half_total} rango=[#{lo}, #{hi}]\"\nend"
        },
        {
          "title": "Bucle paralelo personalizado con chunk_range verificado",
          "caption": "Usa `par.num_threads` y `par.chunk_range` para repartir trabajo propio en rebanadas limpias.",
          "code": "import std.sync.par\n\ndef count_above_threshold(data: Array[Int64], threshold: Int64) -> Int64\n  total = data.size.to_int\n  chunks = par.effective_chunks(total, par.num_threads, 1024)\n  (lo0, hi0) = par.chunk_range(total, chunks, 0)\n\n  # Procesa el bloque 0 en el hilo actual y puede lanzar el resto en task_scope\n  puts \"total=#{total} bloques=#{chunks} primer_rango=#{lo0}...#{hi0}\"\n  matches = 0\n  i = lo0\n  while i < hi0\n    matches += 1 if data[i] > threshold\n    i += 1\n  end\n  matches\nend"
        }
      ],
      "snippet": "import std.sync.par\n\ndef analyze_signals\n  weights = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0]\n  readings = [10.0, 12.5, 9.0, 14.0, 11.5, 13.0, 15.0, 16.5]\n\n  weighted_sum = par.dot_f64(weights, readings)\n  par.scale_f64!(mut readings, 0.5)\n  half_total = par.sum_f64(readings)\n\n  latencies = [42, 18, 95, 31, 77, 12, 64]\n  lo = par.min_i64(latencies) ?? 0\n  hi = par.max_i64(latencies) ?? 0\n  puts \"dot=#{weighted_sum} suma_escalada=#{half_total} rango=[#{lo}, #{hi}]\"\nend"
    },
    {
      "name": "std.sync.reactor",
      "domain": "sync",
      "sourceFile": "std/sync/reactor.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Bucle de eventos POSIX poll(2) multi-fd, TimerQueue O(log N) y CancelToken atómico cooperativo.",
      "summary": "Combina un multiplexor POSIX `poll(2)` para múltiples descriptores (`PollSet`, `PollEvent`), un `TimerQueue` O(log N) basado en montículo mínimo con poda automática de cancelados y un `CancelToken` RAII.",
      "why": "Lanzar un hilo del SO por cada socket inactivo o temporizador desperdicia pilas del kernel y cambios de contexto, mientras que arreglos lineales de temporizadores degradan a O(N) y acumulan entradas canceladas.",
      "when": "Importa `std.sync.reactor` al multiplexar múltiples tuberías, sockets no bloqueantes y temporizadores en un solo hilo de eventos, o al coordinar apagado cooperativo con `CancelToken`. Para servidores HTTP estándar, `std.net.http.HttpServer` ya gestiona su ciclo con `serve_until!`.",
      "how": "`PollSet` empaqueta descriptores y máscaras `POLL_IN`/`POLL_OUT` en arreglos contiguos enviados a `dm_sys_poll_many` (`poll(2)`). `TimerQueue` ordena `TimerEntry` en un `BinaryHeap[TimerEntry]` junto a conjuntos `cancelled` y `live_ids` (`Set[Int64]`) que podan entradas obsoletas automáticamente. `CancelToken` envuelve un `AtomicBool` con `impl Drop`, y tres kernels verificados (`clamp_timeout_ms`, `min_timeout_ms`, `effective_timeout_ms`) fusionan tiempos de espera de forma segura.",
      "types": [
        "CancelToken",
        "PollEvent",
        "PollSet",
        "TimerEntry",
        "TimerQueue"
      ],
      "functions": [
        "clamp_timeout_ms",
        "min_timeout_ms",
        "effective_timeout_ms"
      ],
      "typeDocs": {
        "CancelToken": "Bandera de cancelación cooperativa segura entre hilos respaldada por `AtomicBool` con `impl Drop` RAII.",
        "PollEvent": "Notificación de disponibilidad devuelta por `PollSet#poll!` que asocia un descriptor (`fd`) con su máscara `revents`.",
        "PollSet": "Conjunto de interés POSIX `poll(2)` multi-fd con registro dinámico, modificación de máscaras y esperas con timeout.",
        "TimerEntry": "Entrada ordenada de montículo que empareja un plazo monotónico en nanosegundos con un ID único (`Comparable`).",
        "TimerQueue": "Planificador de temporizadores O(log N) con programación en ms/ns, cancelación O(1) y poda automática de entradas canceladas."
      },
      "fnDocs": {
        "clamp_timeout_ms": "Kernel verificado formalmente que acota timeouts de `poll` a valores no negativos o `-1` (infinito).",
        "min_timeout_ms": "Kernel verificado formalmente que devuelve el menor de dos timeouts tratando negativos como infinito.",
        "effective_timeout_ms": "Kernel verificado formalmente que combina el presupuesto del bucle con `TimerQueue#next_deadline_ms`.",
        "PollSet#register!": "Registra el descriptor `fd` en el conjunto con la máscara de eventos solicitada (`POLL_IN`/`POLL_OUT`).",
        "PollSet#modify!": "Actualiza la máscara monitoreada para un `fd` ya registrado, devolviendo `true` si existía.",
        "PollSet#deregister!": "Elimina `fd` del conjunto de sondeo, devolviendo `true` si estaba registrado.",
        "PollSet#poll!": "Bloquea en `poll(2)` hasta `timeout_ms` milisegundos y devuelve todos los `PollEvent` listos.",
        "PollEvent#readable?": "Devuelve `true` si `POLL_IN` está activo en `revents`, indicando lectura disponible sin bloquear.",
        "PollEvent#writable?": "Devuelve `true` si `POLL_OUT` está activo en `revents`.",
        "PollEvent#hangup?": "Devuelve `true` si el extremo remoto cerró la conexión o tubería (`POLL_HUP`).",
        "TimerQueue#schedule_after_ms!": "Programa un temporizador para dentro de `delay_ms` milisegundos y devuelve su ID único.",
        "TimerQueue#cancel!": "Cancela un temporizador pendiente por ID en tiempo amortizado O(1), devolviendo `true` si seguía activo.",
        "TimerQueue#next_deadline_ms": "Devuelve los milisegundos hasta el próximo temporizador activo, o `-1` si no hay ninguno.",
        "TimerQueue#pop_expired!": "Extrae y devuelve los IDs de todos los temporizadores cuyo plazo ya venció.",
        "CancelToken#cancel!": "Señala la cancelación cooperativa de forma inmediatamente visible para todos los hilos que comparten el token.",
        "CancelToken#cancelled?": "Comprueba si `cancel!` ya fue invocado sobre este token."
      },
      "examples": [
        {
          "title": "Multiplexor de tubería en un hilo con TimerQueue fusionado",
          "caption": "Sondea un `Pipe` POSIX junto a un `TimerQueue` usando `effective_timeout_ms` para despertar al instante ante E/S sin perder precisión de temporizadores.",
          "code": "import std.sync.reactor\nimport std.os.sys\nimport std.error\n\ndef reactor_tick_demo -> Result[Int64, IoError]\n  p = try Pipe.create\n  pset = PollSet.new\n  pset.register!(p.read_fd, reactor.POLL_IN)\n\n  timers = TimerQueue.new\n  heartbeat_id = timers.schedule_after_ms!(50)\n  try p.write_str!(\"ping\")\n\n  wait_ms = reactor.effective_timeout_ms(200, timers.next_deadline_ms)\n  events = try pset.poll!(wait_ms)\n\n  ready_fds = 0\n  for ev in events\n    if ev.readable?\n      ready_fds += 1\n      puts \"fd=#{ev.fd} legible=true hup=#{ev.hangup?}\"\n    end\n  end\n\n  _ = timers.cancel!(heartbeat_id)\n  _ = pset.deregister!(p.read_fd)\n  Ok(ready_fds)\nend"
        },
        {
          "title": "Apagado cooperativo de trabajadores con CancelToken",
          "caption": "Comparte un `CancelToken` entre un hilo trabajador en `task_scope` y el coordinador para detenerlo limpiamente.",
          "code": "import std.sync.reactor\nimport std.sync.thread\n\ndef cooperative_shutdown_demo\n  token = CancelToken.new\n\n  ticks = task_scope do |s|\n    worker = s.spawn do\n      n = 0\n      while !token.cancelled?\n        thread.sleep_ms(5)\n        n += 1\n      end\n      n\n    end\n\n    thread.sleep_ms(30)\n    token.cancel!\n    worker.join\n  end\n\n  puts \"ciclos_antes_de_cancelar=#{ticks} cancelado=#{token.cancelled?}\"\nend"
        }
      ],
      "snippet": "import std.sync.reactor\nimport std.os.sys\nimport std.error\n\ndef reactor_tick_demo -> Result[Int64, IoError]\n  p = try Pipe.create\n  pset = PollSet.new\n  pset.register!(p.read_fd, reactor.POLL_IN)\n\n  timers = TimerQueue.new\n  heartbeat_id = timers.schedule_after_ms!(50)\n  try p.write_str!(\"ping\")\n\n  wait_ms = reactor.effective_timeout_ms(200, timers.next_deadline_ms)\n  events = try pset.poll!(wait_ms)\n\n  ready_fds = 0\n  for ev in events\n    if ev.readable?\n      ready_fds += 1\n      puts \"fd=#{ev.fd} legible=true hup=#{ev.hangup?}\"\n    end\n  end\n\n  _ = timers.cancel!(heartbeat_id)\n  _ = pset.deregister!(p.read_fd)\n  Ok(ready_fds)\nend"
    },
    {
      "name": "std.crypto",
      "domain": "crypto",
      "sourceFile": "std/crypto.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Criptografía de producción: SHA-256/384/512/SHA-3, BLAKE2s, HMAC, HKDF, PBKDF2, ChaCha20-Poly1305, AES-128/256-GCM, X25519, Ed25519, P-256 y RSA-PSS.",
      "summary": "Criptografía moderna en Demantoid puro endurecida con comparaciones en tiempo constante (`ct_eq?`), limpieza volátil de memoria (`zeroize!`), aceleración por hardware `dispatch cpu`, SHA-256/384/512/SHA-3, AES-128/256-GCM, ChaCha20-Poly1305, X25519, Ed25519, ECDSA/ECDH P-256 y RSA PKCS#1 v1.5 / RSA-PSS.",
      "why": "Las aplicaciones necesitan hashing, derivación de claves y contraseñas, cifrado autenticado, intercambio de claves y firmas digitales sin exponerse a canales laterales de tiempo, borrados eliminados por el compilador o código C frágil de OpenSSL.",
      "when": "Importa `std.crypto` para hashes (`sha256`, `blake2s`, `sha3_256`), MACs de webhooks o tokens (`hmac_sha256`), derivación de claves (`hkdf_sha256`, `pbkdf2_sha256`), cifrado AEAD (`aes256_gcm_*`, `chacha20_poly1305_*`), ECDH X25519 y firmas Ed25519. Usa `std.crypto.rand` para claves/nonces y `std.net.tls` para transporte TLS.",
      "how": "Todos los algoritmos están escritos en Demantoid puro con aceleración dinámica vía `dispatch cpu` para SHA-NI, AES-NI / ARMv8-AES y PCLMULQDQ / PMULL GHASH, con respaldo automático a implementaciones algebraicas en tiempo constante en CPUs sin esas instrucciones. `ct_eq?` y `zeroize!` invocan primitivas endurecidas de `dm_rt`, y cuatro kernels de padding y bloques (`sha256_padded_len`, `sha512_padded_len`, `pad16_len`, `hkdf_blocks`) están verificados formalmente.",
      "types": [
        "Sha256Hasher",
        "Sha384Hasher",
        "Sha512Hasher",
        "Sha1Hasher",
        "Blake2sHasher",
        "Sha3_256Hasher",
        "AeadCiphertext"
      ],
      "functions": [
        "sha256_padded_len",
        "sha512_padded_len",
        "pad16_len",
        "hkdf_blocks",
        "ct_eq?",
        "zeroize!",
        "zeroize_fixed32!",
        "zeroize_fixed64!",
        "ct_eq_fixed16?",
        "ct_eq_fixed32?",
        "fnv1a_64",
        "fnv1a_32",
        "djb2_64",
        "bytes_to_hex",
        "fixed16_to_hex",
        "fixed20_to_hex",
        "fixed32_to_hex",
        "fixed64_to_hex",
        "sha256",
        "sha256_hex",
        "sha512",
        "sha512_hex",
        "sha1",
        "sha1_hex",
        "blake2s",
        "blake2s_hex",
        "sha3_256",
        "sha3_256_hex",
        "hmac_sha256",
        "hmac_sha256_hex",
        "hmac_sha512",
        "hmac_sha512_hex",
        "hkdf_sha256_extract",
        "try_hkdf_sha256_expand",
        "hkdf_sha256_expand",
        "try_hkdf_sha256",
        "hkdf_sha256",
        "hkdf_sha256_hex",
        "try_pbkdf2_sha256",
        "pbkdf2_sha256",
        "pbkdf2_sha256_hex",
        "chacha20_block",
        "chacha20_xor",
        "poly1305_mac",
        "chacha20_poly1305_encrypt",
        "chacha20_poly1305_decrypt",
        "aes256_gcm_encrypt",
        "aes256_gcm_decrypt",
        "x25519",
        "try_x25519",
        "x25519_valid_shared?",
        "x25519_public_key",
        "ed25519_public_key",
        "ed25519_sign",
        "ed25519_verify",
        "sha384",
        "sha384_hex",
        "hmac_sha384",
        "hmac_sha384_hex",
        "hkdf_sha384_extract",
        "hkdf_sha384_expand",
        "hkdf_sha384",
        "aes128_gcm_encrypt",
        "aes128_gcm_decrypt",
        "p256_public_key",
        "p256_ecdh",
        "p256_sign",
        "p256_verify",
        "rsa_pkcs1_v15_sign_sha256",
        "rsa_pkcs1_v15_verify_sha256",
        "rsa_pkcs1_v15_verify_sha384",
        "rsa_pss_sign_sha256",
        "rsa_pss_verify_sha256",
        "rsa_pss_verify_sha384"
      ],
      "typeDocs": {
        "Sha256Hasher": "Hasher incremental en flujo FIPS 180-4 SHA-256 que produce un resumen de 32 bytes o cadena hexadecimal.",
        "Sha512Hasher": "Hasher incremental en flujo FIPS 180-4 SHA-512 que produce un resumen de 64 bytes o cadena hexadecimal.",
        "Sha1Hasher": "Hasher incremental SHA-1 mantenido para compatibilidad heredada (handshakes WebSocket RFC 6455 y UUIDv5).",
        "Blake2sHasher": "Hasher incremental RFC 7693 BLAKE2s-256 de alto rendimiento en arquitecturas de 32 y 64 bits.",
        "Sha3_256Hasher": "Hasher esponja incremental FIPS 202 SHA3-256 (Keccak-f[1600]) con salida de 32 bytes.",
        "AeadCiphertext": "Resultado de cifrado autenticado que agrupa `ciphertext: Array[UInt8]` con su etiqueta `tag` de 16 bytes.",
        "Sha384Hasher": "Hasher incremental FIPS 180-4 SHA-384 que produce un resumen de 48 bytes o cadena hexadecimal en minúsculas."
      },
      "fnDocs": {
        "ct_eq?": "Comparación de bytes en tiempo constante que previene ataques de temporización al verificar MACs, tokens o hashes.",
        "zeroize!": "Sobrescribe cada byte de `mut buf` con ceros mediante un borrado volátil de `dm_rt` que el optimizador no puede omitir.",
        "zeroize_fixed32!": "Borra de forma volátil una clave o semilla fija de 32 bytes en pila (`FixedArray[UInt8, 32]`).",
        "sha256_hex": "Calcula el resumen SHA-256 (FIPS 180-4) de `data` como cadena hexadecimal en minúsculas de 64 caracteres.",
        "sha3_256_hex": "Calcula el resumen SHA3-256 (FIPS 202) de `data` en formato hexadecimal.",
        "blake2s_hex": "Calcula el resumen BLAKE2s-256 (RFC 7693) de `data` en formato hexadecimal.",
        "hmac_sha256": "Calcula una etiqueta de autenticación HMAC-SHA256 (RFC 2104) de 32 bytes para `msg` bajo `key`.",
        "hkdf_sha256": "Ejecuta HKDF-Extract + HKDF-Expand (RFC 5869) con SHA-256 para derivar `out_len` bytes de clave.",
        "try_pbkdf2_sha256": "Deriva una clave de `dk_len` bytes desde `password` y `salt` con PBKDF2-HMAC-SHA256, devolviendo `CryptoError` ante parámetros inválidos.",
        "chacha20_poly1305_encrypt": "Cifra `plaintext` y autentica `aad` con ChaCha20-Poly1305 (RFC 8439) usando clave de 32 bytes y nonce de 12 bytes.",
        "chacha20_poly1305_decrypt": "Verifica la etiqueta Poly1305 de 16 bytes en tiempo constante y descifra el texto, devolviendo `CryptoError` si fue alterado.",
        "aes256_gcm_encrypt": "Cifra y autentica datos con AES-256-GCM (NIST SP 800-38D), acelerado por hardware AES-NI/PCLMULQDQ cuando está disponible.",
        "aes256_gcm_decrypt": "Verifica la etiqueta GHASH de 16 bytes en tiempo constante y descifra AES-256-GCM, rechazando etiquetas o AAD falsificados.",
        "x25519_public_key": "Deriva la clave pública Curve25519 de 32 bytes desde un escalar secreto de 32 bytes según RFC 7748.",
        "try_x25519": "Calcula el secreto compartido X25519 de 32 bytes y rechaza puntos de orden bajo todo en ceros con `CryptoError`.",
        "ed25519_sign": "Produce una firma determinista Ed25519 (RFC 8032) de 64 bytes sobre `msg` usando una semilla privada de 32 bytes.",
        "ed25519_verify": "Verifica una firma Ed25519 de 64 bytes frente a `pub_key` y `msg`, devolviendo `true` solo si es válida.",
        "sha384_hex": "Calcula el resumen FIPS 180-4 SHA-384 de `data` como cadena hexadecimal de 96 caracteres.",
        "hmac_sha384": "Calcula una etiqueta de autenticación HMAC-SHA384 (RFC 2104) de 48 bytes para `msg` bajo `key`.",
        "hkdf_sha384": "Ejecuta HKDF-Extract + HKDF-Expand (RFC 5869) con SHA-384 (usado por `TLS_AES_256_GCM_SHA384`).",
        "aes128_gcm_encrypt": "Cifra y autentica datos usando NIST SP 800-38D AES-128-GCM con clave de 16 bytes y nonce de 12 bytes.",
        "aes128_gcm_decrypt": "Verifica la etiqueta GHASH de 16 bytes en tiempo constante y descifra texto cifrado AES-128-GCM.",
        "p256_public_key": "Deriva la clave pública NIST P-256 (`secp256r1`) sin comprimir de 65 bytes desde un escalar privado de 32 bytes.",
        "p256_ecdh": "Calcula el secreto compartido ECDH de 32 bytes en NIST P-256 (`secp256r1`).",
        "p256_sign": "Firma `msg` con ECDSA P-256 / SHA-256 (nonce determinista RFC 6979), devolviendo una firma `(r || s)` de 64 bytes.",
        "p256_verify": "Verifica una firma ECDSA P-256 / SHA-256 de 64 bytes frente a `pub_key` y `msg`.",
        "rsa_pkcs1_v15_sign_sha256": "Genera una firma RSASSA-PKCS1-v1_5 SHA-256 usando módulo RSA `n` y exponente privado `d` en big-endian.",
        "rsa_pkcs1_v15_verify_sha256": "Verifica una firma RSASSA-PKCS1-v1_5 SHA-256 frente a `(n, e)` en big-endian.",
        "rsa_pss_sign_sha256": "Genera una firma RSASSA-PSS (RFC 8017) SHA-256 con salt proporcionada.",
        "rsa_pss_verify_sha256": "Verifica una firma RSASSA-PSS (RFC 8017) SHA-256 frente a `(n, e)` en big-endian."
      },
      "examples": [
        {
          "title": "Intercambio X25519 + HKDF + Sobre autenticado AES-256-GCM",
          "caption": "Ejecuta Diffie-Hellman efímero, deriva una clave de sesión con HKDF-SHA256, cifra con AAD y limpia los secretos con `zeroize_fixed32!`.",
          "code": "import std.crypto\nimport std.crypto.rand\nimport std.error\n\ndef random_key32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef random_nonce12 -> FixedArray[UInt8, 12]\n  raw = rand.csprng_bytes(12)\n  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 12\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef sealed_envelope_demo -> Result[Bool, CryptoError]\n  mut alice_priv = random_key32\n  mut bob_priv = random_key32\n  defer {\n    crypto.zeroize_fixed32!(mut alice_priv)\n    crypto.zeroize_fixed32!(mut bob_priv)\n  }\n\n  shared = try crypto.try_x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  dk = try crypto.try_hkdf_sha256(\"app-salt\".as_bytes, crypto.fixed32_to_hex(shared).as_bytes, \"session-v1\".as_bytes, 32)\n  sess_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    sess_key[i] = dk[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut sess_key) }\n\n  nonce = random_nonce12\n  aad = \"cliente:42\"\n  pt = \"factura confidencial\"\n  sealed = crypto.aes256_gcm_encrypt(sess_key, nonce, aad.as_bytes, pt.as_bytes)\n  opened = try crypto.aes256_gcm_decrypt(sess_key, nonce, aad.as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  Ok(crypto.ct_eq?(opened.as_bytes, pt.as_bytes))\nend"
        },
        {
          "title": "Firma de artefactos Ed25519 y verificación SHA-256 en flujo",
          "caption": "Calcula un hash SHA-256 por bloques, firma el resumen con Ed25519 y verifica su autenticidad.",
          "code": "import std.crypto\nimport std.crypto.rand\n\ndef sign_and_verify_release -> Bool\n  raw_seed = rand.csprng_bytes(32)\n  seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw_seed[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut seed) }\n\n  hasher = Sha256Hasher.new\n  hasher.update_str!(\"release-v1.0.0\\n\")\n  hasher.update_str!(\"manifiesto-binario\")\n  digest_hex = hasher.finalize_hex\n\n  pub_key = crypto.ed25519_public_key(seed)\n  sig = crypto.ed25519_sign(seed, digest_hex.as_bytes)\n\n  valid = crypto.ed25519_verify(pub_key, digest_hex.as_bytes, sig)\n  rejected = !crypto.ed25519_verify(pub_key, \"alterado\".as_bytes, sig)\n  puts \"sha256=#{digest_hex} valido=#{valid} alteracion_rechazada=#{rejected}\"\n  valid && rejected\nend"
        },
        {
          "title": "ECDH + Firma ECDSA NIST P-256 y Cifrado AEAD AES-128-GCM",
          "caption": "Realiza acuerdo de claves P-256, firma un mensaje con ECDSA P-256 determinista y lo cifra con AES-128-GCM.",
          "code": "import std.crypto\nimport std.error\n\ndef p256_and_aes128_demo -> Result[Unit, CryptoError]\n  mut alice: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  mut bob: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  alice[31] = 11_u8\n  bob[31] = 29_u8\n  alice_pub = try crypto.p256_public_key(alice)\n  bob_pub = try crypto.p256_public_key(bob)\n  sh_a = try crypto.p256_ecdh(alice, bob_pub.as_bytes)\n  sh_b = try crypto.p256_ecdh(bob, alice_pub.as_bytes)\n  assert crypto.ct_eq_fixed32?(sh_a, sh_b)\n\n  msg = \"signed-p256-payload\".as_bytes\n  sig = try crypto.p256_sign(alice, msg)\n  assert crypto.p256_verify(alice_pub.as_bytes, msg, sig.as_bytes)\n\n  mut k128: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 16\n    k128[i] = sh_a[i]\n    i += 1\n  end\n  nonce: FixedArray[UInt8, 12] = FixedArray.filled(3_u8)\n  sealed = crypto.aes128_gcm_encrypt(k128, nonce, \"v1\".as_bytes, msg)\n  opened = try crypto.aes128_gcm_decrypt(k128, nonce, \"v1\".as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  assert opened.size == msg.size.to_u64\n  crypto.zeroize_fixed32!(mut alice)\n  crypto.zeroize_fixed32!(mut bob)\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.crypto\nimport std.crypto.rand\nimport std.error\n\ndef random_key32 -> FixedArray[UInt8, 32]\n  raw = rand.csprng_bytes(32)\n  out: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef random_nonce12 -> FixedArray[UInt8, 12]\n  raw = rand.csprng_bytes(12)\n  out: FixedArray[UInt8, 12] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 12\n    out[i] = raw[i]\n    i += 1\n  end\n  out\nend\n\ndef sealed_envelope_demo -> Result[Bool, CryptoError]\n  mut alice_priv = random_key32\n  mut bob_priv = random_key32\n  defer {\n    crypto.zeroize_fixed32!(mut alice_priv)\n    crypto.zeroize_fixed32!(mut bob_priv)\n  }\n\n  shared = try crypto.try_x25519(alice_priv, crypto.x25519_public_key(bob_priv))\n  dk = try crypto.try_hkdf_sha256(\"app-salt\".as_bytes, crypto.fixed32_to_hex(shared).as_bytes, \"session-v1\".as_bytes, 32)\n  sess_key: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    sess_key[i] = dk[i]\n    i += 1\n  end\n  defer { crypto.zeroize_fixed32!(mut sess_key) }\n\n  nonce = random_nonce12\n  aad = \"cliente:42\"\n  pt = \"factura confidencial\"\n  sealed = crypto.aes256_gcm_encrypt(sess_key, nonce, aad.as_bytes, pt.as_bytes)\n  opened = try crypto.aes256_gcm_decrypt(sess_key, nonce, aad.as_bytes, sealed.ciphertext.as_bytes, sealed.tag)\n  Ok(crypto.ct_eq?(opened.as_bytes, pt.as_bytes))\nend"
    },
    {
      "name": "std.crypto.tls",
      "domain": "crypto",
      "sourceFile": "std/crypto/tls.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "TLS 1.3 nativo 100% en Demantoid puro (RFC 8446) para cliente y servidor sin dependencia de OpenSSL.",
      "summary": "Implementación en Demantoid puro de TLS 1.3 (RFC 8446) con soporte para `TLS_AES_128_GCM_SHA256`, `TLS_AES_256_GCM_SHA384` y `TLS_CHACHA20_POLY1305_SHA256`, intercambio de claves X25519 y secp256r1 (P-256), verificación de certificados Ed25519 / ECDSA P-256 / RSA-PSS / RSA-PKCS#1 v1.5, contratos verificados de entramado (`tls13_record_ciphertext_len`, `tls13_hkdf_label_len`) y `NativeTlsStream` RAII implementando `Reader`, `Writer` y `Drop`.",
      "why": "Enlazar OpenSSL o BoringSSL complica la compilación cruzada estática, aumenta el tamaño del binario e introduce una gran TCB en C. `std.crypto.tls` ofrece una pila TLS 1.3 auditable, segura en memoria y sin dependencias C construida sobre `std.crypto` y `std.crypto.x509`.",
      "when": "Importa `std.crypto.tls` cuando quieras transporte TLS 1.3 cliente/servidor en Demantoid puro sin librerías C externas (binarios estáticos, servicios embebidos/edge, microservicios Ed25519 autofirmados). Usa `std.net.tls` si necesitas interoperabilidad heredada con TLS 1.2 vía OpenSSL.",
      "how": "Implementa el calendario completo de claves RFC 8446 (`tls13_hkdf_extract`, `tls13_hkdf_expand_label`, `tls13_derive_secret`, `tls13_derive_traffic_keys`, `tls13_compute_finished`) y registros cifrados sobre `TcpStream`. `NativeTlsClientConfig` verifica cadenas X.509 y nombres de host vía `std.crypto.x509`; `NativeTlsServerConfig.self_signed_ed25519` genera identidades Ed25519 efímeras al vuelo. Tanto el tamaño de registro cifrado como la longitud de etiquetas HKDF están demostrados formalmente con `dm verify`.",
      "types": [
        "Tls13TrafficKeys",
        "NativeTlsClientConfig",
        "NativeTlsServerConfig",
        "NativeTlsStream"
      ],
      "functions": [
        "tls13_record_ciphertext_len",
        "tls13_hkdf_label_len",
        "tls13_hash",
        "tls13_hmac",
        "tls13_hkdf_extract",
        "tls13_hkdf_expand_label",
        "tls13_derive_secret",
        "tls13_derive_secret_from_hash",
        "tls13_derive_traffic_keys",
        "tls13_compute_finished"
      ],
      "typeDocs": {
        "Tls13TrafficKeys": "Par derivado de clave AEAD (`key`) e `iv` de 12 bytes para la suite negociada en TLS 1.3.",
        "NativeTlsClientConfig": "Configuración de cliente TLS 1.3 con SNI, raíces CA de confianza (`with_ca_pem!`, `with_ca_file!`) y ALPN (`with_alpn!`).",
        "NativeTlsServerConfig": "Identidad de servidor TLS 1.3 cargada desde PEM en memoria/archivo (`from_pem_memory`, `from_pem_files`) o generada con `self_signed_ed25519`.",
        "NativeTlsStream": "Conexión TLS 1.3 RAII (`connect`, `connect_stream`, `accept`) que implementa `Reader`, `Writer` y `Drop`."
      },
      "fnDocs": {
        "tls13_record_ciphertext_len": "Kernel total verificado que demuestra que la longitud exacta del registro cifrado TLS 1.3 (`plaintext_len + 17`) respeta los límites RFC 8446.",
        "tls13_hkdf_label_len": "Kernel total verificado que calcula la longitud exacta en bytes de una estructura `HkdfLabel` RFC 8446.",
        "tls13_hash": "Calcula el hash de transcripción usando SHA-256 o SHA-384 según la suite negociada.",
        "tls13_hmac": "Calcula HMAC-SHA256 o HMAC-SHA384 para los pasos del calendario de claves TLS 1.3.",
        "tls13_hkdf_extract": "Ejecuta `HKDF-Extract(salt, IKM)` RFC 8446 con SHA-256 o SHA-384.",
        "tls13_hkdf_expand_label": "Ejecuta `HKDF-Expand-Label(Secret, Label, Context, Length)` RFC 8446 con el prefijo `tls13 `.",
        "tls13_derive_secret": "Deriva un secreto TLS 1.3 desde `secret`, `label` y la transcripción de handshake.",
        "tls13_derive_secret_from_hash": "Deriva un secreto TLS 1.3 a partir de un hash de transcripción precalculado.",
        "tls13_derive_traffic_keys": "Deriva `Tls13TrafficKeys` (`key` + `iv`) desde un secreto de tráfico para la suite negociada.",
        "tls13_compute_finished": "Calcula el MAC `verify_data` del mensaje `Finished` RFC 8446 sobre la transcripción.",
        "NativeTlsClientConfig#default": "Crea una configuración segura por defecto para cliente TLS 1.3 verificando certificados para `sni`.",
        "NativeTlsClientConfig#with_ca_pem!": "Añade uno o más certificados CA codificados en PEM al almacén de confianza del cliente.",
        "NativeTlsServerConfig#self_signed_ed25519": "Genera en memoria un certificado X.509 Ed25519 autofirmado y su clave privada para `common_name`.",
        "NativeTlsStream#connect": "Abre una conexión TCP y completa un handshake de cliente TLS 1.3 en Demantoid puro.",
        "NativeTlsStream#accept": "Completa un handshake de servidor TLS 1.3 en Demantoid puro sobre un `TcpStream` aceptado."
      },
      "examples": [
        {
          "title": "Servidor y Cliente TLS 1.3 Loopback en Demantoid Puro (Cero OpenSSL)",
          "caption": "Genera un certificado Ed25519 en memoria, completa un handshake TLS 1.3 sobre `TcpListener`/`TcpStream` e intercambia datos cifrados sin ninguna dependencia C.",
          "code": "import std.net\nimport std.crypto.tls\nimport std.error\n\ndef native_tls13_echo -> Result[String, TlsError]\n  srv_cfg = try NativeTlsServerConfig.self_signed_ed25519(\"localhost\")\n  listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(TlsError.handshake(\"falló bind\"))\n  port = listener.local_port or return Err(TlsError.handshake(\"falló port\"))\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((tcp, _peer)) = listener.accept!\n        if Ok(mut tls_srv) = NativeTlsStream.accept(take tcp, srv_cfg)\n          if Ok(msg) = tls_srv.read_all_str!\n            _ = tls_srv.write_all_str!(\"tls13-echo: #{msg}\")\n          end\n          tls_srv.close!\n        end\n      end\n      0\n    end\n\n    mut cli_cfg = NativeTlsClientConfig.default(\"localhost\")\n    cli_cfg.with_ca_pem!(srv_cfg.cert_pem)\n    mut cli = try NativeTlsStream.connect(\"127.0.0.1\", port, cli_cfg)\n    _ = cli.write_all_str!(\"hola tls 1.3 nativo\")\n    got = cli.read_all_str! or return Err(TlsError.handshake(\"falló lectura\"))\n    cli.close!\n    _ = srv.join\n    got\n  end\n  Ok(reply)\nend"
        }
      ],
      "snippet": "import std.net\nimport std.crypto.tls\nimport std.error\n\ndef native_tls13_echo -> Result[String, TlsError]\n  srv_cfg = try NativeTlsServerConfig.self_signed_ed25519(\"localhost\")\n  listener = TcpListener.bind(\"127.0.0.1\", 0) or return Err(TlsError.handshake(\"falló bind\"))\n  port = listener.local_port or return Err(TlsError.handshake(\"falló port\"))\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((tcp, _peer)) = listener.accept!\n        if Ok(mut tls_srv) = NativeTlsStream.accept(take tcp, srv_cfg)\n          if Ok(msg) = tls_srv.read_all_str!\n            _ = tls_srv.write_all_str!(\"tls13-echo: #{msg}\")\n          end\n          tls_srv.close!\n        end\n      end\n      0\n    end\n\n    mut cli_cfg = NativeTlsClientConfig.default(\"localhost\")\n    cli_cfg.with_ca_pem!(srv_cfg.cert_pem)\n    mut cli = try NativeTlsStream.connect(\"127.0.0.1\", port, cli_cfg)\n    _ = cli.write_all_str!(\"hola tls 1.3 nativo\")\n    got = cli.read_all_str! or return Err(TlsError.handshake(\"falló lectura\"))\n    cli.close!\n    _ = srv.join\n    got\n  end\n  Ok(reply)\nend"
    },
    {
      "name": "std.crypto.x509",
      "domain": "crypto",
      "sourceFile": "std/crypto/x509.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "ASN.1 DER, PEM, parseo de certificados X.509 v3, verificación de cadena/hostname y generación Ed25519 en Demantoid puro.",
      "summary": "Base PKI sin dependencias C que implementa codificación/decodificación ASN.1 DER TLV estricta (con kernels verificados `der_length_octets` y `der_tlv_total_len`), códecs PEM, parseo de certificados X.509 v3 y claves privadas PKCS#8/SEC1/PKCS#1, validación de hostnames SAN/CN (`dns_pattern_matches?`, `matches_hostname?`), verificación de cadenas (`verify_cert_chain`) y generación de certificados Ed25519 autofirmados.",
      "why": "Los analizadores ASN.1 DER en C tienen un largo historial de CVEs por desbordamiento de longitud y lecturas fuera de rango. `std.crypto.x509` analiza certificados, claves y firmas ECDSA DER en Demantoid con comprobación de límites y aritmética TLV verificada formalmente.",
      "when": "Importa `std.crypto.x509` para inspeccionar certificados X.509 PEM/DER, verificar cadenas de confianza y comodines DNS SAN, parsear claves privadas PKCS#8/EC/RSA, codificar/decodificar firmas ECDSA DER o generar certificados Ed25519 autofirmados para mTLS y pruebas.",
      "how": "Analiza elementos DER TLV de forma estricta (`der_read`, `der_read_children`) con límites sin desbordamiento demostrados por `der_length_octets` y `der_tlv_total_len`. Despacha la verificación de firmas (`verify_issued_by?`) entre Ed25519, ECDSA P-256, RSA PKCS#1 v1.5 y RSA-PSS usando primitivas puras de `std.crypto`.",
      "types": [
        "DerElem",
        "PemBlock",
        "X509SigAlg",
        "X509PublicKey",
        "X509PrivateKey",
        "X509Cert"
      ],
      "functions": [
        "der_length_octets",
        "der_tlv_total_len",
        "der_read",
        "der_slice",
        "der_value_bytes",
        "der_raw_bytes",
        "der_read_children",
        "der_encode_tlv",
        "der_encode_integer",
        "der_encode_ecdsa_sig",
        "der_decode_ecdsa_sig",
        "pem_decode_all",
        "pem_decode_first",
        "pem_encode",
        "parse_cert_der",
        "parse_certs_pem",
        "parse_private_key_der",
        "parse_private_key_pem",
        "dns_pattern_matches?",
        "verify_cert_chain",
        "generate_self_signed_ed25519_der",
        "encode_ed25519_pkcs8_pem"
      ],
      "typeDocs": {
        "DerElem": "Cabecera ASN.1 DER TLV analizada (`tag`, `start`, `value_start`, `value_len`, `next_off`).",
        "PemBlock": "Bloque PEM decodificado que empareja `label: String` (p. ej. `\"CERTIFICATE\"`) con los `bytes` DER crudos.",
        "X509SigAlg": "Enum de algoritmos de firma de certificados (`Ed25519`, `EcdsaSha256`, `RsaSha256`, `RsaSha384`, `RsaPssSha256`, `RsaPssSha384`, `Unknown`).",
        "X509PublicKey": "Tipo suma SubjectPublicKeyInfo (`Ed25519`, `EcP256`, `Rsa(n, e)`, `Unknown`).",
        "X509PrivateKey": "Tipo suma de clave privada PKCS#8/SEC1/PKCS#1 (`Ed25519`, `EcP256`, `Rsa(n, e, d)`).",
        "X509Cert": "Certificado X.509 v3 parseado que expone `subject_cn`, `issuer_cn`, `san_dns`, `is_ca`, `sig_alg`, `pub_key`, `matches_hostname?` y `verify_issued_by?`."
      },
      "fnDocs": {
        "der_length_octets": "Kernel total verificado que devuelve el número exacto de octetos de longitud DER (`1..=5`) para `content_len`.",
        "der_tlv_total_len": "Kernel total verificado que demuestra la longitud total exacta de un TLV DER (`1 + len_octets + content_len`).",
        "der_read": "Lee un elemento ASN.1 DER TLV estricto en `off`, rechazando longitudes truncadas o indefinidas.",
        "der_encode_tlv": "Codifica una etiqueta DER, longitud definida y contenido en un arreglo de bytes.",
        "der_encode_ecdsa_sig": "Codifica una firma ECDSA P-256 de 64 bytes `(r || s)` como `SEQUENCE { INTEGER r, INTEGER s }` en ASN.1 DER.",
        "der_decode_ecdsa_sig": "Decodifica una firma ECDSA ASN.1 DER en un búfer fijo de 64 bytes `(r || s)`.",
        "pem_decode_all": "Decodifica todos los bloques PEM de `pem_text` en `Array[PemBlock]`.",
        "pem_encode": "Codifica bytes DER en formato PEM Base64 de 64 columnas con la etiqueta `label`.",
        "parse_cert_der": "Analiza un certificado X.509 v3 codificado en DER en `X509Cert`.",
        "parse_certs_pem": "Analiza un paquete PEM con uno o más certificados X.509.",
        "parse_private_key_pem": "Analiza una clave privada PKCS#8, SEC1 EC o PKCS#1 RSA desde PEM.",
        "dns_pattern_matches?": "Compara un patrón DNS SAN/CN (incluyendo comodines `*` de una etiqueta) contra `host`.",
        "verify_cert_chain": "Verifica una cadena de certificados X.509 frente a `roots` y comprueba la coincidencia del nombre `host`.",
        "generate_self_signed_ed25519_der": "Genera un certificado X.509 v3 autofirmado en DER con SAN para `common_name` a partir de una semilla Ed25519 de 32 bytes.",
        "encode_ed25519_pkcs8_pem": "Codifica una semilla Ed25519 de 32 bytes como cadena PEM PKCS#8 `PRIVATE KEY`.",
        "X509Cert#matches_hostname?": "Devuelve `true` si `host` coincide con alguna entrada DNS SAN (o CN) del certificado.",
        "X509Cert#verify_issued_by?": "Verifica criptográficamente la firma TBS de este certificado usando la clave pública de `issuer`."
      },
      "examples": [
        {
          "title": "Generar, Parsear y Verificar un Certificado X.509 v3 Ed25519 Autofirmado",
          "caption": "Genera un certificado X.509 v3 en DER y PEM a partir de una semilla de 32 bytes, lo parsea de vuelta y verifica la cadena de firma y el hostname.",
          "code": "import std.crypto.x509\nimport std.crypto.rand\nimport std.error\n\ndef demo_x509_roundtrip -> Result[Unit, CryptoError]\n  raw = rand.csprng_bytes(32)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw[i]\n    i += 1\n  end\n\n  der = x509.generate_self_signed_ed25519_der(seed, \"api.internal.local\")\n  pem = x509.pem_encode(\"CERTIFICATE\", der.as_bytes)\n  certs = try x509.parse_certs_pem(pem)\n  try x509.verify_cert_chain(certs, certs, \"api.internal.local\")\n  assert certs[0].matches_hostname?(\"api.internal.local\")\n  assert !certs[0].matches_hostname?(\"evil.example.com\")\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.crypto.x509\nimport std.crypto.rand\nimport std.error\n\ndef demo_x509_roundtrip -> Result[Unit, CryptoError]\n  raw = rand.csprng_bytes(32)\n  mut seed: FixedArray[UInt8, 32] = FixedArray.filled(0_u8)\n  i = 0\n  while i < 32\n    seed[i] = raw[i]\n    i += 1\n  end\n\n  der = x509.generate_self_signed_ed25519_der(seed, \"api.internal.local\")\n  pem = x509.pem_encode(\"CERTIFICATE\", der.as_bytes)\n  certs = try x509.parse_certs_pem(pem)\n  try x509.verify_cert_chain(certs, certs, \"api.internal.local\")\n  assert certs[0].matches_hostname?(\"api.internal.local\")\n  assert !certs[0].matches_hostname?(\"evil.example.com\")\n  Ok(Unit)\nend"
    },
    {
      "name": "std.crypto.rand",
      "domain": "crypto",
      "sourceFile": "std/crypto/rand.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "CSPRNG del kernel del SO, PRNGs deterministas SplitMix64 y Xoshiro256++, distribuciones y shuffle.",
      "summary": "Provee entropía criptográfica del kernel (`csprng_bytes`, `try_fill!`, `csprng_range`) junto a PRNGs rápidos con semilla (`Rng`, `Xoshiro256`), distribuciones normal y exponencial, y `shuffle!` genérico Fisher-Yates.",
      "why": "Las claves, nonces y tokens de sesión deben provenir directamente del CSPRNG del sistema operativo, mientras que simulaciones, pruebas y generación procedural requieren generadores deterministas, reproducibles y de alta velocidad.",
      "when": "Usa siempre `try_bytes`, `try_fill!`, `csprng_bytes` o `csprng_range` para claves criptográficas, sales, nonces y tokens. Usa `Xoshiro256.seeded(seed)` (estado de 256 bits) para simulaciones Monte Carlo o juegos, y `Rng.seeded(seed)` (SplitMix64) para pruebas ligeras reproducibles.",
      "how": "La ruta CSPRNG invoca `getrandom(2)` en Linux (con respaldo seguro a `/dev/urandom` ante `ENOSYS`) y equivalentes en macOS/Windows, exponiendo fallos de entropía como `Result[_, CryptoError]` en las funciones `try_*`. `Rng` implementa SplitMix64 y `Xoshiro256` implementa Xoshiro256++ (Blackman & Vigna), con muestreo normal Box-Muller y tres kernels verificados formalmente (`range_span`, `map_index`, `clamp_count`).",
      "types": [
        "Rng",
        "Xoshiro256"
      ],
      "functions": [
        "range_span",
        "map_index",
        "clamp_count",
        "try_fill!",
        "try_bytes",
        "try_u64",
        "csprng_u64",
        "csprng_fill!",
        "csprng_bytes",
        "csprng_range",
        "normal_f64!",
        "exp_f64!",
        "shuffle!",
        "shuffle_xoshiro!"
      ],
      "typeDocs": {
        "Rng": "PRNG SplitMix64 rápido de 64 bits con semilla, ideal para pruebas deterministas, barajado y jitter.",
        "Xoshiro256": "PRNG Xoshiro256++ de alta calidad y 256 bits de estado (Blackman & Vigna) para simulaciones y Monte Carlo."
      },
      "fnDocs": {
        "range_span": "Kernel verificado formalmente que calcula el ancho no negativo seguro de un intervalo inclusivo `[lo, hi]`.",
        "map_index": "Kernel verificado formalmente que proyecta un entero en `0...span` sin residuos negativos.",
        "clamp_count": "Kernel verificado formalmente que acota cantidades de bytes solicitadas a límites no negativos.",
        "try_fill!": "Rellena `mut buf` con entropía criptográfica del SO y devuelve `Result[Int64, CryptoError]`.",
        "try_bytes": "Reserva y devuelve `n` bytes criptográficamente aleatorios del CSPRNG del SO.",
        "try_u64": "Lee un `UInt64` criptográficamente aleatorio desde el CSPRNG del SO.",
        "csprng_bytes": "Atajo que devuelve `n` bytes del CSPRNG del SO para claves, sales o tokens.",
        "csprng_range": "Obtiene un entero criptográficamente uniforme en el rango inclusivo `[lo, hi]` mediante muestreo por rechazo.",
        "shuffle!": "Barajado genérico Fisher-Yates en sitio de `Array[T]` impulsado por un `Rng` mutable.",
        "shuffle_xoshiro!": "Barajado genérico Fisher-Yates en sitio de `Array[T]` impulsado por un `Xoshiro256` mutable.",
        "Rng#seeded": "Construye un `Rng` SplitMix64 determinista a partir de una semilla de 64 bits.",
        "Rng#from_csprng": "Construye un `Rng` sembrado directamente con entropía del CSPRNG del kernel.",
        "Xoshiro256#seeded": "Construye un generador `Xoshiro256` determinista expandiendo la semilla de 64 bits con SplitMix64.",
        "Xoshiro256#normal_f64!": "Muestrea una variable gaussiana con `mean` y `stddev` dados usando Box-Muller."
      },
      "examples": [
        {
          "title": "Generación de tokens API criptográficos con el CSPRNG del SO",
          "caption": "Extrae 32 bytes de entropía del kernel con `try_bytes` y los codifica como token URL-safe.",
          "code": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef issue_api_token -> Result[String, CryptoError]\n  secret_bytes = try rand.try_bytes(32)\n  token = encoding.base64url_encode(secret_bytes.as_bytes)\n  otp_pin = rand.csprng_range(100_000, 999_999)\n  puts \"prefijo_token=#{token.as_str.slice(0, 12)}... pin=#{otp_pin}\"\n  Ok(\"dm_live_#{token}\")\nend"
        },
        {
          "title": "Simulación reproducible y barajado genérico Fisher-Yates",
          "caption": "Usa `Xoshiro256.seeded` para muestrear latencias gaussianas y barajar elementos de forma reproducible.",
          "code": "import std.crypto.rand\n\ndef reproducible_ab_experiment\n  mut rng = Xoshiro256.seeded(2026_u64)\n  mut buckets = [\"control\".to_string, \"variante_a\".to_string, \"variante_b\".to_string, \"variante_c\".to_string]\n  rand.shuffle_xoshiro!(mut rng, mut buckets)\n\n  sample_ms = rng.normal_f64!(45.0, 8.0)\n  arrivals_gap = rng.exp_f64!(0.5)\n  puts \"primer_grupo=#{buckets[0]} latencia_ms=#{sample_ms} brecha=#{arrivals_gap}\"\nend"
        }
      ],
      "snippet": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef issue_api_token -> Result[String, CryptoError]\n  secret_bytes = try rand.try_bytes(32)\n  token = encoding.base64url_encode(secret_bytes.as_bytes)\n  otp_pin = rand.csprng_range(100_000, 999_999)\n  puts \"prefijo_token=#{token.as_str.slice(0, 12)}... pin=#{otp_pin}\"\n  Ok(\"dm_live_#{token}\")\nend"
    },
    {
      "name": "std.crypto.encoding",
      "domain": "crypto",
      "sourceFile": "std/crypto/encoding.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Codecs RFC 4648 Hex, Base64, Base64URL y Base32 con decodificadores estrictos y límites verificados.",
      "summary": "Implementa codificaciones binario-a-texto RFC 4648 (`hex_*`, `base64_*`, `base64url_*`, `base32_*`) con decodificadores estándar y estrictos no maleables respaldados por kernels verificados formalmente.",
      "why": "Protocolos como JWT, HTTP Basic Auth, secretos TOTP, certificados PEM y resúmenes hexadecimales exigen codificación RFC 4648 exacta. Los decodificadores permisivos que ignoran bits sobrantes distintos de cero pueden causar maleabilidad de firmas y evasión de controles.",
      "when": "Importa `std.crypto.encoding` para serialización hexadecimal, cargas Base64, segmentos URL-safe Base64URL para JWT/tokens y claves Base32 TOTP. Prefiere siempre `base64_decode_strict`, `base64url_decode_strict` y `base32_decode_strict` en entradas sensibles de seguridad.",
      "how": "Calcula previamente la capacidad exacta de salida mediante seis kernels verificados formalmente (`hex_nibble_to_ascii`, `ascii_to_hex_nibble`, `base64_encoded_len`, `base64_decoded_max_len`, `base32_encoded_len`, `base32_decoded_max_len`) asignando una sola vez sin redimensionar. Las variantes estrictas validan relleno canónico y bits finales en cero devolviendo `ParseError` ante anomalías.",
      "types": [],
      "functions": [
        "hex_nibble_to_ascii",
        "ascii_to_hex_nibble",
        "base64_encoded_len",
        "base64_decoded_max_len",
        "base32_encoded_len",
        "base32_decoded_max_len",
        "hex_encode",
        "hex_encode_upper",
        "hex_valid?",
        "hex_decode",
        "base64_encode",
        "base64_decode",
        "base64url_encode",
        "base64url_decode",
        "base64_decode_strict",
        "base64url_decode_strict",
        "base32_encode",
        "base32_decode",
        "base32_decode_strict"
      ],
      "typeDocs": {},
      "fnDocs": {
        "hex_nibble_to_ascii": "Kernel verificado formalmente que convierte un nibble de 4 bits (`0..15`) a su byte ASCII hexadecimal minúscula.",
        "ascii_to_hex_nibble": "Kernel verificado formalmente que decodifica un carácter ASCII hexadecimal en `0..15` (o `-1` si es inválido).",
        "base64_encoded_len": "Kernel verificado formalmente que calcula la longitud exacta de salida Base64 con relleno para `n` bytes.",
        "base64_decoded_max_len": "Cota superior verificada formalmente del número de bytes decodificados para una cadena Base64 de longitud `n`.",
        "base32_encoded_len": "Kernel verificado formalmente que calcula la longitud exacta de salida Base32 con relleno para `n` bytes.",
        "hex_encode": "Codifica `data` en una `String` hexadecimal en minúsculas conforme a RFC 4648.",
        "hex_encode_upper": "Codifica `data` en una `String` hexadecimal en mayúsculas.",
        "hex_valid?": "Devuelve `true` si `hex` tiene longitud par y contiene únicamente dígitos hexadecimales válidos.",
        "hex_decode": "Decodifica una cadena hexadecimal a bytes crudos, devolviendo `ParseError` ante longitud impar o dígitos inválidos.",
        "base64_encode": "Codifica bytes en Base64 estándar RFC 4648 (`+`, `/` y relleno `=`).",
        "base64_decode": "Decodifica Base64 estándar a bytes crudos, devolviendo `ParseError` ante entrada inválida.",
        "base64_decode_strict": "Decodifica Base64 exigiendo relleno canónico y bits sobrantes en cero para evitar maleabilidad.",
        "base64url_encode": "Codifica bytes en Base64URL seguro para URLs y archivos (`-`, `_`, sin relleno), ideal para JWT.",
        "base64url_decode_strict": "Decodifica Base64URL de forma estricta rechazando bits sobrantes no canónicos y caracteres inválidos.",
        "base32_encode": "Codifica bytes usando el alfabeto Base32 RFC 4648 (`A-Z`, `2-7`, relleno `=`), ideal para secretos TOTP.",
        "base32_decode_strict": "Decodifica Base32 estrictamente validando relleno canónico y bits finales en cero."
      },
      "examples": [
        {
          "title": "Codificación estricta de JWT y verificación no maleable",
          "caption": "Codifica cabecera y carga JSON con `base64url_encode`, firma con HMAC-SHA256 y decodifica con `base64url_decode_strict`.",
          "code": "import std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef make_and_decode_token(secret: StrView, payload_json: StrView) -> Result[String, ParseError]\n  hdr_b64 = encoding.base64url_encode(\"{\\\"alg\\\":\\\"HS256\\\",\\\"typ\\\":\\\"JWT\\\"}\".as_bytes)\n  body_b64 = encoding.base64url_encode(payload_json.as_bytes)\n  signing_input = \"#{hdr_b64}.#{body_b64}\"\n\n  mac = crypto.hmac_sha256(secret.as_bytes, signing_input.as_bytes)\n  sig_hex = crypto.fixed32_to_hex(mac)\n  raw_sig = try encoding.hex_decode(sig_hex.as_str)\n  sig_b64 = encoding.base64url_encode(raw_sig.as_bytes)\n\n  # La decodificación estricta rechaza bits finales no canónicos\n  decoded = try encoding.base64url_decode_strict(body_b64.as_str)\n  puts \"longitud_jwt=#{signing_input.size + 1 + sig_b64.size} bytes_payload=#{decoded.size}\"\n  Ok(\"#{signing_input}.#{sig_b64}\")\nend"
        },
        {
          "title": "Secreto TOTP en Base32 y validación hexadecimal",
          "caption": "Genera una semilla TOTP de 20 bytes con CSPRNG formateada en Base32 RFC 4648 y valida su huella hex.",
          "code": "import std.crypto.rand\nimport std.crypto.encoding\nimport std.error\n\ndef create_totp_secret -> Result[String, ParseError]\n  seed = rand.csprng_bytes(20)\n  b32 = encoding.base32_encode(seed.as_bytes)\n  roundtrip = try encoding.base32_decode_strict(b32.as_str)\n\n  hex_id = encoding.hex_encode_upper(roundtrip.as_bytes)\n  puts \"secreto_base32=#{b32} hex_valido=#{encoding.hex_valid?(hex_id.as_str)}\"\n  Ok(b32)\nend"
        }
      ],
      "snippet": "import std.crypto\nimport std.crypto.encoding\nimport std.error\n\ndef make_and_decode_token(secret: StrView, payload_json: StrView) -> Result[String, ParseError]\n  hdr_b64 = encoding.base64url_encode(\"{\\\"alg\\\":\\\"HS256\\\",\\\"typ\\\":\\\"JWT\\\"}\".as_bytes)\n  body_b64 = encoding.base64url_encode(payload_json.as_bytes)\n  signing_input = \"#{hdr_b64}.#{body_b64}\"\n\n  mac = crypto.hmac_sha256(secret.as_bytes, signing_input.as_bytes)\n  sig_hex = crypto.fixed32_to_hex(mac)\n  raw_sig = try encoding.hex_decode(sig_hex.as_str)\n  sig_b64 = encoding.base64url_encode(raw_sig.as_bytes)\n\n  # La decodificación estricta rechaza bits finales no canónicos\n  decoded = try encoding.base64url_decode_strict(body_b64.as_str)\n  puts \"longitud_jwt=#{signing_input.size + 1 + sig_b64.size} bytes_payload=#{decoded.size}\"\n  Ok(\"#{signing_input}.#{sig_b64}\")\nend"
    },
    {
      "name": "std.crypto.uuid",
      "domain": "crypto",
      "sourceFile": "std/crypto/uuid.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "UUID RFC 9562 v4, v5 determinista, v7 ordenable por tiempo, UuidV7Generator monotónico y parser estricto.",
      "summary": "Implementa valores `Uuid` compactos de 16 bytes (v4 CSPRNG, v5 determinista por espacio de nombres SHA-1 y v7 ordenable por marca de tiempo Unix) con parseo estricto, formatos URN/simple y el generador monotónico `UuidV7Generator`.",
      "why": "Las bases de datos distribuidas y registros de eventos necesitan identificadores globalmente únicos que eviten fragmentación en índices B-tree (UUIDv7), soporten claves de idempotencia deterministas (UUIDv5) o sean impredecibles (UUIDv4).",
      "when": "Usa `Uuid.v7` o `UuidV7Generator` para claves primarias y bitácoras donde el orden cronológico mejora la localidad de índice. Usa `Uuid.v4` para IDs de sesión o trazas impredecibles, y `Uuid.v5` al mapear nombres externos o URLs de forma determinista.",
      "how": "`Uuid` almacena sus 128 bits inline en `FixedArray[UInt8, 16]` e implementa `Equatable`, `Comparable`, `Hashable`, `Printable`, `Default` y `Clone`, funcionando directamente como clave en `Map` y `Set`. `v4` y `v7` obtienen entropía del CSPRNG de `std.crypto.rand`, `UuidV7Generator` mantiene un contador de secuencia submilisegundo de 12 bits para monotonicidad estricta, y `uuid_set_version_byte` / `uuid_set_rfc4122_variant` están verificados formalmente.",
      "types": [
        "Uuid",
        "UuidV7Generator"
      ],
      "functions": [
        "uuid_set_version_byte",
        "uuid_set_rfc4122_variant"
      ],
      "typeDocs": {
        "Uuid": "Identificador RFC 9562 compacto de 16 bytes (`FixedArray[UInt8, 16]`) con generación v4/v5/v7, parseo estricto, hashing y orden lexicográfico.",
        "UuidV7Generator": "Generador UUIDv7 monotónico con estado que incrementa una secuencia submilisegundo para garantizar orden estricto dentro del mismo milisegundo."
      },
      "fnDocs": {
        "uuid_set_version_byte": "Kernel de máscara de bits verificado formalmente que escribe el nibble de versión RFC 9562 en el octeto 6.",
        "uuid_set_rfc4122_variant": "Kernel de máscara de bits verificado formalmente que fija los bits de variante `10xxxxxx` en el octeto 8.",
        "Uuid#v4": "Genera un UUIDv4 RFC 9562 aleatorio con 122 bits de entropía del CSPRNG del SO.",
        "Uuid#v7": "Genera un UUIDv7 RFC 9562 ordenable por tiempo incrustando la marca Unix actual en milisegundos.",
        "Uuid#v7_with_ts": "Genera un UUIDv7 con una marca de tiempo explícita `ts_ms` (útil para pruebas o carga histórica).",
        "Uuid#v5": "Calcula un UUIDv5 determinista SHA-1 a partir de un espacio de nombres `ns` (ej. `Uuid.namespace_dns`) y `name`.",
        "Uuid#parse": "Parsea formatos con guiones, simple de 32 caracteres, entre llaves o `urn:uuid:`, devolviendo `ParseError` si es inválido.",
        "Uuid#v7_timestamp_ms": "Extrae la marca Unix de 48 bits en milisegundos si el UUID es versión 7, o `None` en otro caso.",
        "Uuid#to_s": "Formatea el UUID en forma canónica minúscula con guiones `8-4-4-4-12`.",
        "Uuid#to_urn": "Formatea el UUID con el prefijo `urn:uuid:` según RFC 9562.",
        "Uuid#to_simple": "Formatea el UUID como 32 dígitos hexadecimales minúsculas continuos sin guiones.",
        "Uuid#version": "Devuelve el número de versión de 4 bits (`4`, `5`, `7`, etc.).",
        "UuidV7Generator#new": "Crea un nuevo generador UUIDv7 monotónico inicializado con secuencia 0.",
        "UuidV7Generator#next!": "Emite el siguiente UUIDv7 estrictamente creciente usando el reloj del sistema."
      },
      "examples": [
        {
          "title": "Claves primarias ordenadas por tiempo con UuidV7Generator",
          "caption": "Genera registros UUIDv7 estrictamente crecientes dentro del mismo milisegundo y extrae su marca de tiempo Unix.",
          "code": "import std.crypto.uuid\n\ndef generate_order_ids\n  mut gen = UuidV7Generator.new\n  id1 = gen.next!\n  id2 = gen.next!\n  id3 = gen.next!\n\n  ordered = id1.compare(id2) < 0 && id2.compare(id3) < 0\n  ts_ms = id1.v7_timestamp_ms ?? 0_u64\n  puts \"ordenados=#{ordered} ts_ms=#{ts_ms}\"\n  puts \"primero=#{id1.to_s} ultimo=#{id3.to_s}\"\nend"
        },
        {
          "title": "Claves de idempotencia deterministas UUIDv5 y parseo estricto",
          "caption": "Deriva IDs reproducibles desde URLs usando `Uuid.v5` y verifica un ciclo completo en formato URN.",
          "code": "import std.crypto.uuid\nimport std.error\n\ndef idempotency_key_demo(resource_url: StrView) -> Result[Uuid, ParseError]\n  stable = Uuid.v5(Uuid.namespace_url, resource_url)\n  urn = stable.to_urn\n  parsed = try Uuid.parse(urn.as_str)\n\n  trace_id = Uuid.v4\n  puts \"v5=#{parsed.to_s} coincide=#{parsed.equals?(stable)} traza=#{trace_id.to_simple}\"\n  Ok(parsed)\nend"
        }
      ],
      "snippet": "import std.crypto.uuid\n\ndef generate_order_ids\n  mut gen = UuidV7Generator.new\n  id1 = gen.next!\n  id2 = gen.next!\n  id3 = gen.next!\n\n  ordered = id1.compare(id2) < 0 && id2.compare(id3) < 0\n  ts_ms = id1.v7_timestamp_ms ?? 0_u64\n  puts \"ordenados=#{ordered} ts_ms=#{ts_ms}\"\n  puts \"primero=#{id1.to_s} ultimo=#{id3.to_s}\"\nend"
    },
    {
      "name": "std.net",
      "domain": "net",
      "sourceFile": "std/net.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Direcciones IPv4/IPv6, subredes CIDR y sockets TCP, UDP y Unix RAII compatibles con Reader/Writer.",
      "summary": "Provee parseo tipado de direcciones IP y predicados CIDR (`Ipv4Addr`, `Ipv6Addr`, `IpAddr`, `SocketAddr`) junto a primitivas de red RAII (`TcpStream`, `TcpListener`, `UdpSocket`, `UnixStream`, `UnixListener`) integradas con `std.io`.",
      "why": "Programar directamente sobre sockets POSIX exige conversiones propensas a fallos de `sockaddr`, cierres manuales `close(2)`, bucles de lectura/escritura parcial y configuración no portable de timeouts.",
      "when": "Importa `std.net` para construir protocolos binarios TCP/UDP propios, servicios IPC con sockets Unix, listas permitidas CIDR (`in_cidr?`) o servidores de bajo nivel. Prefiere `std.net.tls` para conexiones cifradas y `std.net.http` / `std.net.ws` para protocolos web.",
      "how": "Los sockets envuelven descriptores POSIX vía `dm_rt` con cierre determinista `impl Drop` y errores tipados `Result[T, IoError]`. `TcpStream` y `UnixStream` implementan `std.io.Reader` y `std.io.Writer`, conectándose directamente con `BufReader`, `std.net.ws` y `std.net.http`. Las máscaras CIDR usan los kernels verificados formalmente `cidr_octet_mask` y `cidr_prefix_mask`.",
      "types": [
        "Ipv4Addr",
        "Ipv6Addr",
        "IpAddr",
        "SocketAddr",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "UnixListener"
      ],
      "functions": [
        "valid_port?",
        "valid_cidr_prefix?",
        "cidr_octet_mask",
        "cidr_prefix_mask",
        "parse_ip",
        "ip_equals?",
        "ip_to_s",
        "ip_is_v4?",
        "ip_is_v6?",
        "ip_is_loopback?"
      ],
      "typeDocs": {
        "Ipv4Addr": "Dirección IPv4 de cuatro octetos con parseo, formateo, predicados de ámbito (privada/loopback/link-local) y coincidencia CIDR.",
        "Ipv6Addr": "Dirección IPv6 de ocho segmentos (`FixedArray[UInt16, 8]`) con parseo/formateo comprimido RFC 5952 y predicados de ámbito.",
        "IpAddr": "Enumeración algebraica (`V4(Ipv4Addr) | V6(Ipv6Addr)`) que representa una dirección IPv4 o IPv6.",
        "SocketAddr": "Par host y puerto (`host: String`, `port: Int64`) con `parse` y `format` compatibles con corchetes IPv6.",
        "TcpStream": "Socket TCP conectado RAII que implementa `Reader`, `Writer`, timeouts, `TCP_NODELAY`, keepalive y semicierre `shutdown!`.",
        "TcpListener": "Socket servidor TCP RAII vinculado a host y puerto (incluido puerto efímero `0`) que acepta clientes `TcpStream`.",
        "UdpSocket": "Socket de datagramas UDP sin conexión RAII con `send_to!`, `recv_from!`, timeouts y modo no bloqueante.",
        "UnixStream": "Socket de flujo de dominio Unix (`AF_UNIX`) conectado RAII que implementa `Reader` y `Writer` para IPC local rápido.",
        "UnixListener": "Escuchador de socket de dominio Unix RAII vinculado a una ruta del sistema de archivos para aceptar clientes `UnixStream`."
      },
      "fnDocs": {
        "cidr_octet_mask": "Kernel verificado formalmente que calcula la máscara de subred de 8 bits para `0..8` bits de prefijo.",
        "cidr_prefix_mask": "Kernel verificado formalmente que calcula la máscara IPv4 de 32 bits para un prefijo CIDR `0..32`.",
        "parse_ip": "Parsea un literal IPv4 o IPv6 devolviendo la variante correspondiente de `IpAddr`.",
        "Ipv4Addr#parse": "Parsea una cadena IPv4 decimal con puntos rechazando octetos malformados o fuera de rango.",
        "Ipv4Addr#in_cidr?": "Comprueba si esta dirección IPv4 pertenece a la subred CIDR `network/prefix`.",
        "Ipv6Addr#parse": "Parsea una dirección IPv6 completa o comprimida con `::` en un `Ipv6Addr`.",
        "TcpListener#bind": "Vincula y escucha en `host:port` (usa `0` para un puerto efímero asignado por el SO).",
        "TcpListener#accept!": "Acepta la siguiente conexión entrante devolviendo `(TcpStream, direccion_remota)`.",
        "TcpStream#connect_timeout": "Conecta a `host:port` aplicando un límite de tiempo de conexión en milisegundos.",
        "TcpStream#set_timeouts!": "Configura timeouts de lectura y escritura del socket (`SO_RCVTIMEO` / `SO_SNDTIMEO`) en milisegundos.",
        "TcpStream#write_all_str!": "Itera hasta escribir la totalidad del `StrView` en el socket TCP.",
        "TcpStream#read_all_str!": "Lee hasta EOF y devuelve la carga recibida como `String` propia.",
        "TcpStream#shutdown!": "Cierra parcialmente la lectura (`SHUTDOWN_READ`), escritura (`SHUTDOWN_WRITE`) o ambos sentidos del socket TCP.",
        "UdpSocket#send_to!": "Envía un datagrama UDP `data` hacia `host:port` y devuelve los bytes transmitidos.",
        "UdpSocket#recv_from!": "Recibe un único datagrama UDP de hasta `max_len` bytes devolviendo `(carga, direccion_origen)`.",
        "UnixListener#bind": "Crea y vincula un escuchador local `AF_UNIX` en la ruta de archivo `path`."
      },
      "examples": [
        {
          "title": "Intercambio TCP Echo local dentro de task_scope",
          "caption": "Vincula un `TcpListener` en puerto efímero, lanza un intercambio en `task_scope` con `shutdown!` y cierra limpiamente vía RAII.",
          "code": "import std.net\nimport std.error\n\ndef tcp_echo_demo -> Result[String, IoError]\n  listener = try TcpListener.bind(\"127.0.0.1\", 0)\n  port = try listener.local_port\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((peer, _addr)) = listener.accept!\n        if Ok(msg) = peer.read_all_str!\n          _ = peer.write_all_str!(\"eco: #{msg}\")\n          _ = peer.shutdown!(net.SHUTDOWN_WRITE)\n        end\n      end\n      0\n    end\n\n    cli = try TcpStream.connect_timeout(\"127.0.0.1\", port, 2000)\n    try cli.set_nodelay!(true)\n    try cli.write_all_str!(\"hola tcp\")\n    try cli.shutdown!(net.SHUTDOWN_WRITE)\n    got = try cli.read_all_str!\n    _ = srv.join\n    got\n  end\n\n  puts \"recibido=#{reply}\"\n  Ok(reply)\nend"
        },
        {
          "title": "Validación IPv4/IPv6 y lista permitida por subred CIDR",
          "caption": "Parsea direcciones dual-stack con `parse_ip` y verifica pertenencia a una subred corporativa con `Ipv4Addr#in_cidr?`.",
          "code": "import std.net\nimport std.error\n\ndef allowed_client?(raw_ip: StrView) -> Result[Bool, ParseError]\n  corp_net = Ipv4Addr.new(10_u8, 24_u8, 0_u8, 0_u8)\n  ip = try net.parse_ip(raw_ip)\n\n  allowed = match ip\n    when IpAddr::V4(v4) then v4.is_loopback? || v4.in_cidr?(corp_net, 16)\n    when IpAddr::V6(v6) then v6.is_loopback?\n  end\n  puts \"ip=#{net.ip_to_s(ip)} permitido=#{allowed}\"\n  Ok(allowed)\nend"
        }
      ],
      "snippet": "import std.net\nimport std.error\n\ndef tcp_echo_demo -> Result[String, IoError]\n  listener = try TcpListener.bind(\"127.0.0.1\", 0)\n  port = try listener.local_port\n\n  reply = task_scope do |s|\n    srv = s.spawn do\n      if Ok((peer, _addr)) = listener.accept!\n        if Ok(msg) = peer.read_all_str!\n          _ = peer.write_all_str!(\"eco: #{msg}\")\n          _ = peer.shutdown!(net.SHUTDOWN_WRITE)\n        end\n      end\n      0\n    end\n\n    cli = try TcpStream.connect_timeout(\"127.0.0.1\", port, 2000)\n    try cli.set_nodelay!(true)\n    try cli.write_all_str!(\"hola tcp\")\n    try cli.shutdown!(net.SHUTDOWN_WRITE)\n    got = try cli.read_all_str!\n    _ = srv.join\n    got\n  end\n\n  puts \"recibido=#{reply}\"\n  Ok(reply)\nend"
    },
    {
      "name": "std.net.dns",
      "domain": "net",
      "sourceFile": "std/net/dns.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Resolución DNS del SO vía getaddrinfo más un codec RFC 1035 en formato binario en Demantoid puro.",
      "summary": "Combina la resolución de nombres del sistema (`lookup`, `lookup_first`) con un constructor y parser de paquetes RFC 1035 en Demantoid puro (`build_query`, `encode_name`, `decode_name`, `parse_header`) respaldado por kernels de límites verificados.",
      "why": "Las aplicaciones suelen necesitar resolución simple de nombres para diagnósticos o listas permitidas, mientras que sondas y clientes DNS propios también requieren codificación/decodificación RFC 1035 inmune a bucles de punteros y desbordamientos de etiquetas.",
      "when": "Importa `std.net.dns` para resolver nombres explícitamente antes de conectar, inspeccionar todas las direcciones A/AAAA devueltas o construir consultas DNS UDP/DoH (`TYPE_A`, `TYPE_AAAA`, `TYPE_MX`, `TYPE_TXT`, `TYPE_CNAME`, `TYPE_NS`). `TcpStream.connect` y `HttpClient` ya resuelven nombres automáticamente.",
      "how": "`lookup` y `lookup_first` delegan al resolvedor del SO (`getaddrinfo` vía `dm_rt`). El codec RFC 1035 está escrito en Demantoid puro con decodificación segura de punteros de compresión y tres kernels verificados (`dns_label_len_valid?`, `dns_name_len_valid?`, `dns_header_in_bounds?`) que garantizan límites de 63 bytes por etiqueta y 253 bytes por nombre.",
      "types": [
        "DnsHeader"
      ],
      "functions": [
        "dns_label_len_valid?",
        "dns_name_len_valid?",
        "dns_header_in_bounds?",
        "lookup",
        "lookup_first",
        "encode_name",
        "decode_name",
        "build_query",
        "parse_header"
      ],
      "typeDocs": {
        "DnsHeader": "Cabecera DNS RFC 1035 parseada de 12 bytes que expone el `id` de transacción, `flags` y contadores de secciones (`qdcount`, `ancount`, `nscount`, `arcount`)."
      },
      "fnDocs": {
        "dns_label_len_valid?": "Predicado verificado formalmente que exige longitudes de etiqueta RFC 1035 entre `1..63` bytes.",
        "dns_name_len_valid?": "Predicado verificado formalmente que exige longitudes totales de dominio entre `1..253` bytes.",
        "dns_header_in_bounds?": "Predicado verificado formalmente que confirma que un paquete contiene al menos la cabecera de 12 bytes.",
        "lookup": "Resuelve `host` mediante `getaddrinfo` del SO y devuelve todas las direcciones IP resueltas.",
        "lookup_first": "Resuelve `host` mediante `getaddrinfo` del SO y devuelve la primera dirección IP encontrada.",
        "encode_name": "Codifica un nombre de dominio separado por puntos en etiquetas RFC 1035 con prefijo de longitud terminadas en cero.",
        "decode_name": "Decodifica un nombre de dominio RFC 1035 desde `start_offset` (manejando punteros de compresión), devolviendo `(nombre, siguiente_offset)`.",
        "build_query": "Construye un paquete de consulta DNS recursiva RFC 1035 para `name` y tipo de registro `qtype` (`TYPE_A`, `TYPE_AAAA`, `TYPE_MX`, `TYPE_TXT`, etc.).",
        "parse_header": "Parsea los 12 bytes iniciales de un paquete DNS en un struct `DnsHeader`.",
        "DnsHeader#is_response?": "Devuelve `true` si el bit QR indica un paquete de respuesta DNS.",
        "DnsHeader#rcode": "Extrae el código de respuesta de 4 bits (`0` = NOERROR, `3` = NXDOMAIN, etc.).",
        "DnsHeader#recursion_desired?": "Devuelve `true` si el bit RD (Recursion Desired) está activo."
      },
      "examples": [
        {
          "title": "Resolución de nombres e inspección de IPs devueltas",
          "caption": "Resuelve un dominio con `dns.lookup`, clasifica cada IP con `std.net.parse_ip` y cuenta registros IPv4 e IPv6.",
          "code": "import std.net.dns\nimport std.net\nimport std.error\n\ndef inspect_host_ips(host: StrView) -> Result[Int64, IoError]\n  ips = try dns.lookup(host)\n  v4_count = 0\n  v6_count = 0\n\n  for raw in ips\n    match net.parse_ip(raw.as_str)\n      when Ok(ip)\n        if net.ip_is_v4?(ip) then v4_count += 1 else v6_count += 1 end\n      when Err(_) then 0\n    end\n  end\n\n  puts \"host=#{host} total=#{ips.size} v4=#{v4_count} v6=#{v6_count}\"\n  Ok(ips.size.to_int)\nend"
        },
        {
          "title": "Construcción y análisis de una consulta binaria RFC 1035",
          "caption": "Crea una consulta DNS `TXT` con `build_query`, analiza su cabecera de 12 bytes y decodifica el nombre preguntado.",
          "code": "import std.net.dns\nimport std.error\n\ndef build_and_inspect_txt_query(domain: StrView) -> Result[String, ParseError]\n  pkt = try dns.build_query(0x42A1_u16, domain, dns.TYPE_TXT)\n  hdr = try dns.parse_header(pkt)\n  (qname, next_off) = try dns.decode_name(pkt, 12)\n\n  puts \"txid=#{hdr.id} rd=#{hdr.recursion_desired?} qd=#{hdr.qdcount} rcode=#{hdr.rcode}\"\n  puts \"consulta=#{qname} siguiente_offset=#{next_off} total_bytes=#{pkt.size}\"\n  Ok(qname)\nend"
        }
      ],
      "snippet": "import std.net.dns\nimport std.net\nimport std.error\n\ndef inspect_host_ips(host: StrView) -> Result[Int64, IoError]\n  ips = try dns.lookup(host)\n  v4_count = 0\n  v6_count = 0\n\n  for raw in ips\n    match net.parse_ip(raw.as_str)\n      when Ok(ip)\n        if net.ip_is_v4?(ip) then v4_count += 1 else v6_count += 1 end\n      when Err(_) then 0\n    end\n  end\n\n  puts \"host=#{host} total=#{ips.size} v4=#{v4_count} v6=#{v6_count}\"\n  Ok(ips.size.to_int)\nend"
    },
    {
      "name": "std.net.tls",
      "domain": "net",
      "sourceFile": "std/net/tls.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Flujos TLS 1.2/1.3 cliente y servidor con OpenSSL, mTLS, ALPN, SNI y codec de registros RFC 8446.",
      "summary": "Provee transporte TLS 1.2/1.3 de producción para cliente (`TlsConfig`, `TlsStream`) y servidor (`TlsServerConfig`, `TlsAcceptor`) respaldado por OpenSSL con auto-enlazado aislado, además de un codec puro de cabeceras RFC 8446 y SNI.",
      "why": "Asegurar conexiones TCP exige verificación estricta de cadena de certificados y nombre de host, SNI, negociación ALPN, autenticación mTLS y gestión limpia del ciclo de vida de `SSL`/`SSL_CTX` sin fugas ni enlazar `libssl` en binarios que no usan TLS.",
      "when": "Importa `std.net.tls` para envolver protocolos TCP propios en TLS 1.2/1.3, configurar autoridades CA propias o certificados cliente mTLS para `HttpClient`/`HttpsServer`, o analizar cabeceras de registro TLS. Para servicios HTTPS, pasa `TlsConfig` / `TlsServerConfig` directamente a `std.net.http`.",
      "how": "Usa `extern_spec(\"ssl\", link: \"ssl\")` y `extern_spec(\"crypto\", link: \"crypto\")` para enlazar `libssl` y `libcrypto` únicamente cuando se importa `std.net.tls`. `TlsStream` implementa `std.io.Reader`, `std.io.Writer` y `impl Drop` determinista; `TlsAcceptor` compila un `SSL_CTX` reutilizable (desde archivos o PEM en memoria) para aceptar conexiones concurrentes. `record_total_size` está verificado formalmente frente a los límites RFC 8446.",
      "types": [
        "TlsConfig",
        "TlsStream",
        "TlsServerConfig",
        "TlsAcceptor",
        "TlsRecordHeader"
      ],
      "functions": [
        "record_total_size",
        "is_ip_literal?",
        "parse_record_header",
        "encode_record_header",
        "encode_sni_extension"
      ],
      "typeDocs": {
        "TlsConfig": "Configuración TLS cliente para SNI, verificación de pares, archivo/directorio CA, certificado/clave mTLS, ALPN, versión mínima y timeout.",
        "TlsStream": "Flujo cifrado TLS 1.2/1.3 RAII que implementa `std.io.Reader` y `std.io.Writer` con limpieza determinista de OpenSSL en `Drop`.",
        "TlsServerConfig": "Configuración TLS servidor compatible con archivos PEM o PEM en memoria, ALPN, caché de sesión, timeouts y verificación mTLS de clientes.",
        "TlsAcceptor": "Contexto servidor OpenSSL (`SSL_CTX`) reutilizable y RAII que promueve `TcpStream` o fds a `TlsStream` sin recargar certificados por conexión.",
        "TlsRecordHeader": "Cabecera de registro TLS RFC 8446 de 5 bytes (`content_type`, `legacy_version`, `length`) con métodos legibles de inspección."
      },
      "fnDocs": {
        "record_total_size": "Kernel verificado formalmente que devuelve la longitud total del registro TLS (`5 + payload_len`) dentro de límites RFC 8446.",
        "is_ip_literal?": "Devuelve `true` si `host` es un literal IPv4 o IPv6 (que no debe enviarse como nombre DNS en SNI).",
        "parse_record_header": "Parsea una cabecera de registro TLS RFC 8446 de 5 bytes desde `data` en `offset`.",
        "encode_record_header": "Codifica una cabecera de registro TLS de 5 bytes a partir de tipo de contenido, versión y longitud.",
        "encode_sni_extension": "Codifica la carga útil de la extensión SNI (RFC 6066) de ClientHello para el nombre `sni`.",
        "TlsConfig#default": "Crea una `TlsConfig` cliente segura por defecto para `sni` con verificación de certificado y hostname activa.",
        "TlsConfig#with_ca_file!": "Configura un archivo PEM de CA personalizado para verificar certificados privados o autofirmados.",
        "TlsConfig#with_cert_key!": "Configura certificado y clave privada PEM del cliente para autenticación mutua TLS (mTLS).",
        "TlsConfig#with_min_version!": "Exige una versión mínima de protocolo (por ejemplo `tls.VER_1_3.to_u16` para solo TLS 1.3).",
        "TlsStream#connect": "Establece una conexión TCP y completa el handshake TLS usando `config`.",
        "TlsStream#connect_default": "Conecta a `host:port` sobre TLS usando el almacén de confianza del sistema y verificación segura.",
        "TlsStream#protocol_version": "Devuelve la versión TLS negociada (por ejemplo `\"TLSv1.3\"` o `\"TLSv1.2\"`).",
        "TlsServerConfig#from_pem_files": "Crea una `TlsServerConfig` cargando la cadena de certificados y clave privada desde archivos PEM.",
        "TlsServerConfig#with_client_auth!": "Activa TLS mutuo (mTLS) exigiendo y verificando certificados de cliente contra `ca_file`.",
        "TlsAcceptor#bind": "Construye un aceptador OpenSSL `SSL_CTX` reutilizable a partir de una `TlsServerConfig` válida.",
        "TlsAcceptor#accept": "Promueve un `TcpStream` entrante (movido con `take`) a un `TlsStream` autenticado."
      },
      "examples": [
        {
          "title": "Cliente TLS 1.3 con CA personalizada y negociación ALPN",
          "caption": "Configura `TlsConfig` exigiendo TLS 1.3 con un paquete CA propio y envía una solicitud cifrada por `TlsStream`.",
          "code": "import std.net.tls\nimport std.error\n\ndef tls_health_probe(host: StrView, port: Int64, ca_pem: StrView) -> Result[String, TlsError]\n  cfg = TlsConfig.default(host)\n  cfg.with_ca_file!(ca_pem)\n  cfg.with_alpn!(\"http/1.1\")\n  cfg.with_min_version!(tls.VER_1_3.to_u16)\n  cfg.with_timeout!(5_000)\n\n  stream = try TlsStream.connect(host, port, cfg)\n  proto = stream.protocol_version\n  _ = stream.write_all_str!(\"GET /health HTTP/1.1\\r\\nHost: #{host}\\r\\nConnection: close\\r\\n\\r\\n\")\n  puts \"negociado=#{proto} abierto=#{stream.open?}\"\n  Ok(proto)\nend"
        },
        {
          "title": "Aceptador servidor mTLS reutilizable e inspección RFC 8446",
          "caption": "Configura un `TlsAcceptor` con certificados de cliente obligatorios y codifica una cabecera de registro RFC 8446.",
          "code": "import std.net.tls\nimport std.net\nimport std.error\n\ndef build_mtls_acceptor(cert: StrView, key: StrView, client_ca: StrView) -> Result[TlsAcceptor, TlsError]\n  scfg = TlsServerConfig.from_pem_files(cert, key)\n  scfg.with_min_version!(tls.VER_1_3.to_u16)\n  scfg.with_client_auth!(client_ca)\n  scfg.with_handshake_timeout!(3_000)\n\n  # Auxiliar puro RFC 8446 (sin llamadas a OpenSSL)\n  hdr_bytes = try tls.encode_record_header(tls.CT_HANDSHAKE.to_u8, tls.VER_1_2.to_u16, 256_u16)\n  puts \"tamano_registro=#{tls.record_total_size(256)} cabecera=#{hdr_bytes.size}\"\n  TlsAcceptor.bind(scfg)\nend"
        }
      ],
      "snippet": "import std.net.tls\nimport std.error\n\ndef tls_health_probe(host: StrView, port: Int64, ca_pem: StrView) -> Result[String, TlsError]\n  cfg = TlsConfig.default(host)\n  cfg.with_ca_file!(ca_pem)\n  cfg.with_alpn!(\"http/1.1\")\n  cfg.with_min_version!(tls.VER_1_3.to_u16)\n  cfg.with_timeout!(5_000)\n\n  stream = try TlsStream.connect(host, port, cfg)\n  proto = stream.protocol_version\n  _ = stream.write_all_str!(\"GET /health HTTP/1.1\\r\\nHost: #{host}\\r\\nConnection: close\\r\\n\\r\\n\")\n  puts \"negociado=#{proto} abierto=#{stream.open?}\"\n  Ok(proto)\nend"
    },
    {
      "name": "std.net.url",
      "domain": "net",
      "sourceFile": "std/net/url.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parseo URL RFC 3986 sin copias (view struct UrlParts), join relativo, codificación porcentual y QueryBuilder.",
      "summary": "Parsea, valida, une y construye URLs y cadenas de consulta RFC 3986 mediante el `view struct UrlParts` sin asignaciones, decodificación porcentual estricta, verificación de esquemas seguros y `QueryBuilder`.",
      "why": "Dividir cadenas manualmente por `:`, `/` y `?` falla con literales IPv6, credenciales en authority, segmentos `..`, delimitadores codificados y esquemas peligrosos como `javascript:` o `file:`.",
      "when": "Importa `std.net.url` al parsear URLs no confiables (`parse_strict`, `safe_scheme?`), resolver enlaces relativos o redirecciones (`join`), leer parámetros de consulta (`query_get`, `query_get_all`) o armar URLs de API bien escapadas (`QueryBuilder`).",
      "how": "`url.parse` y `url.parse_strict` recorren la entrada en una sola pasada devolviendo un `view struct UrlParts` de segunda clase con vistas `StrView` directas sobre la cadena original y cero heap. La validación de puertos y decodificación porcentual usan tres kernels verificados formalmente (`url_port_valid?`, `url_hex_digit`, `url_pct_byte`).",
      "types": [
        "UrlParts",
        "QueryBuilder"
      ],
      "functions": [
        "url_port_valid?",
        "url_hex_digit",
        "url_pct_byte",
        "parse",
        "parse_strict",
        "scheme",
        "authority",
        "userinfo",
        "username",
        "password",
        "host",
        "hostname",
        "port",
        "default_port",
        "effective_port",
        "path",
        "query",
        "fragment",
        "normalize_path",
        "safe_scheme?",
        "join",
        "encode",
        "form_encode",
        "decode",
        "form_decode",
        "form_decode_lossy",
        "query_get",
        "query_has?",
        "query_get_all"
      ],
      "typeDocs": {
        "UrlParts": "`view struct` de segunda clase sin copias con vistas prestadas `StrView` para `scheme`, `host`, `path`, `query` y `fragment`.",
        "QueryBuilder": "Constructor incremental de cadenas de consulta que codifica automáticamente claves y valores separados por `&`."
      },
      "fnDocs": {
        "url_port_valid?": "Predicado verificado formalmente que comprueba que un puerto esté en el rango válido `1..65535`.",
        "url_hex_digit": "Kernel verificado formalmente que convierte un byte ASCII hexadecimal en `0..15` (o `-1` si es inválido).",
        "url_pct_byte": "Kernel verificado formalmente que combina dos dígitos hexadecimales en un byte decodificado `0..255`.",
        "parse": "Parser URL de una sola pasada y cero copias que devuelve un `view struct UrlParts` sin asignar heap.",
        "parse_strict": "Valida la sintaxis RFC 3986 (esquema, authority y puerto) devolviendo `Result[UrlParts, ParseError]`.",
        "effective_port": "Devuelve el puerto explícito de `u` o el puerto por defecto del esquema (`80`, `443`, `22`, etc.).",
        "safe_scheme?": "Devuelve `true` solo para esquemas web seguros (`http`, `https`, `ws`, `wss`), bloqueando inyección `javascript:`/`data:`.",
        "normalize_path": "Resuelve segmentos `.` y `..` en una ruta URL conforme a RFC 3986 Sección 5.2.4.",
        "join": "Resuelve una referencia relativa `rel` sobre una URL `base`, normalizando segmentos de ruta.",
        "encode": "Codifica `text` con escape porcentual RFC 3986 (los espacios se convierten en `%20`).",
        "decode": "Decodifica secuencias `%XX` de forma estricta en una `String`, devolviendo `ParseError` ante escapes inválidos.",
        "form_encode": "Codifica `text` como `application/x-www-form-urlencoded` (los espacios se convierten en `+`).",
        "query_get": "Busca y decodifica el primer valor para `key` en la consulta `qs`, devolviendo `Option[String]`.",
        "query_get_all": "Devuelve todos los valores decodificados asociados a un parámetro repetido `key` en `qs`.",
        "QueryBuilder#add!": "Agrega un parámetro `key=val` codificado para formularios al constructor.",
        "QueryBuilder#build!": "Finaliza y devuelve la cadena de consulta ensamblada."
      },
      "examples": [
        {
          "title": "Validación de redirecciones no confiables y resolución relativa",
          "caption": "Usa `parse_strict`, `safe_scheme?` y `join` para sanear URLs de redirección antes de seguirlas.",
          "code": "import std.net.url\nimport std.error\n\ndef resolve_safe_redirect(base_url: StrView, location: StrView) -> Result[String, ParseError]\n  resolved = url.join(base_url, location)\n  parts = try url.parse_strict(resolved.as_str)\n\n  if !url.safe_scheme?(resolved.as_str)\n    return Err(ParseError.of(\"esquema de redireccion inseguro: #{parts.scheme}\"))\n  end\n\n  puts \"host=#{parts.host} puerto=#{url.effective_port(resolved.as_str)} ruta=#{parts.path}\"\n  Ok(resolved)\nend"
        },
        {
          "title": "Lectura de filtros repetidos y armado de consultas API",
          "caption": "Extrae parámetros `tag` repetidos con `query_get_all` y construye la siguiente página con `QueryBuilder`.",
          "code": "import std.net.url\n\ndef build_next_page_url(current_url: StrView, next_page: Int64) -> String\n  parts = url.parse(current_url)\n  search = url.query_get(parts.query, \"q\") ?? \"\"\n  tags = url.query_get_all(parts.query, \"tag\")\n\n  qb = QueryBuilder.new\n  qb.add!(\"q\", search.as_str)\n  for t in tags\n    qb.add!(\"tag\", t.as_str)\n  end\n  qb.add_i64!(\"page\", next_page)\n\n  \"https://#{parts.host}#{parts.path}?#{qb.build!}\"\nend"
        }
      ],
      "snippet": "import std.net.url\nimport std.error\n\ndef resolve_safe_redirect(base_url: StrView, location: StrView) -> Result[String, ParseError]\n  resolved = url.join(base_url, location)\n  parts = try url.parse_strict(resolved.as_str)\n\n  if !url.safe_scheme?(resolved.as_str)\n    return Err(ParseError.of(\"esquema de redireccion inseguro: #{parts.scheme}\"))\n  end\n\n  puts \"host=#{parts.host} puerto=#{url.effective_port(resolved.as_str)} ruta=#{parts.path}\"\n  Ok(resolved)\nend"
    },
    {
      "name": "std.net.http",
      "domain": "net",
      "sourceFile": "std/net/http.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Cliente y servidor HTTP/1.1 y HTTPS con conexiones persistentes, router con middleware, multipart y SSE.",
      "summary": "Stack completo de cliente y servidor HTTP/1.1 y HTTPS (`HttpClient`, `HttpConnection`, `HttpRouter`, `HttpServer`, `HttpsServer`) con parser endurecido contra DoS, descompresión gzip/deflate automática, cargas multipart, SSE y archivos estáticos con rangos.",
      "why": "Construir APIs y clientes web resilientes exige protegerse contra request smuggling, inyección CRLF en cabeceras, cargas sobredimensionadas, fuga de credenciales al redirigir entre dominios y fugas de sockets, sin depender de frameworks externos pesados.",
      "when": "Importa `std.net.http` para consumir APIs REST/HTTPS (`HttpClient`, `http.get`, `http.post`), reutilizar sesiones keep-alive (`HttpConnection`) o servir backends (`HttpRouter` + `HttpServer` / `HttpsServer`). Combínalo con `std.data.json` para APIs JSON y `std.net.ws` para WebSockets.",
      "how": "Comparte un único motor incremental RFC 9112 (`serve_connection![S: Reader + Writer]`, `read_request_from!`, `read_response_from!`) tanto sobre `TcpStream` como sobre `TlsStream` (OpenSSL). `HttpHeaders` usa un índice `Map` O(1) insensible a mayúsculas con validación RFC 9110/anti-CRLF, las redirecciones eliminan `Authorization`/`Cookie` al cambiar de host o degradar `https->http`, `HttpServerConfig` aplica límites (`431`/`413`), y `status_class` / `clamp_redirects` están verificados formalmente.",
      "types": [
        "HttpReqLine",
        "HttpHeader",
        "HttpHeaders",
        "MultipartPart",
        "MultipartBuilder",
        "SseEvent",
        "HttpRequest",
        "HttpResponse",
        "HttpServerConfig",
        "HttpConnection",
        "HttpClient",
        "HttpRouteMatch",
        "HttpRouter",
        "StatefulRouter",
        "HttpServer",
        "HttpsServer"
      ],
      "functions": [
        "status_class",
        "clamp_redirects",
        "status_info?",
        "status_ok?",
        "status_redirect?",
        "status_client_error?",
        "status_server_error?",
        "status_text",
        "mime_from_ext",
        "header_safe?",
        "header_name_safe?",
        "parse_req_line",
        "header_get",
        "cookie_get",
        "set_cookie",
        "chunked_encode_bytes",
        "chunked_encode_sized",
        "chunked_encode",
        "chunked_decode_bytes",
        "chunked_decode",
        "form_encode",
        "form_decode",
        "parse_multipart",
        "multipart_content_type",
        "multipart_build",
        "basic_auth",
        "bearer_auth",
        "write_chunk_head!",
        "write_chunk!",
        "write_chunk_end!",
        "write_sse_headers!",
        "write_sse_event!",
        "request_target_safe?",
        "parse_request_bytes",
        "parse_request",
        "parse_response_bytes",
        "parse_response",
        "read_request_from!",
        "read_response_from!",
        "write_response_to!",
        "strip_redirect_headers!",
        "get",
        "post",
        "get_json",
        "serve_connection!"
      ],
      "typeDocs": {
        "HttpReqLine": "`view struct` sin copias con vistas prestadas `method`, `target` y `version` de una línea de solicitud HTTP.",
        "HttpHeader": "Par propio `(name, value)` que representa una cabecera HTTP individual.",
        "HttpHeaders": "Colección de cabeceras HTTP indexada en O(1) insensible a mayúsculas (`get_opt`), con soporte multivalor y mutación verificada anti-CRLF (`set_checked!`).",
        "StatefulRouter": "Router HTTP genérico `StatefulRouter[S]` que pasa estado de aplicación `S` a cada handler `Fn(HttpRequest, S) -> HttpResponse` y middleware, con soporte de parámetros `:id` (`req.param_opt`), `HEAD -> GET` y `405 Allow`.",
        "MultipartPart": "Campo o archivo subido parseado desde un cuerpo `multipart/form-data`.",
        "MultipartBuilder": "Constructor seguro para datos binarios de cuerpos `multipart/form-data` RFC 7578 con campos y archivos.",
        "SseEvent": "Evento Server-Sent Events (`text/event-stream`) con tipo `event`, `id`, `retry_ms` y carga `data` opcionales.",
        "HttpRequest": "Solicitud HTTP/1.1 segura para binarios que expone método, ruta, cabeceras, parámetros `:param`, consultas, formularios y multipart.",
        "HttpResponse": "Respuesta HTTP/1.1 segura para binarios con constructores (`text`, `json`, `html`, `bytes`, `redirect`, `chunked`, `sse`, `file_for_request`).",
        "HttpServerConfig": "Configuración contra DoS que controla límites de cabeceras/cuerpo, timeouts de lectura/escritura/keep-alive, solicitudes por conexión y workers.",
        "HttpConnection": "Conexión cliente HTTP/HTTPS persistente keep-alive que reutiliza un `TcpStream` o `TlsStream` en múltiples solicitudes.",
        "HttpClient": "Cliente HTTP/HTTPS de alto nivel con timeouts, redirecciones seguras, cabeceras por defecto, `TlsConfig` propio, auto-gzip y multipart.",
        "HttpRouteMatch": "Resultado de coincidencia de ruta en `HttpRouter` con los parámetros `:param` y `*wild` extraídos.",
        "HttpRouter": "Enrutador HTTP de primera clase con patrones `:param`/`*wild`, manejadores closure (`get!`, `post!`, etc.), middlewares `use_before!`/`use_after!`, `405 Allow` y respaldo `HEAD`.",
        "HttpServer": "Servidor HTTP/1.1 RAII sobre `TcpListener` con modos unitario, acotado, concurrente y apagado limpio `serve_until!`.",
        "HttpsServer": "Servidor HTTPS RAII que combina `TcpListener` con un `TlsAcceptor` compartido (`SSL_CTX`) y endurecimiento `HttpServerConfig`."
      },
      "fnDocs": {
        "status_class": "Kernel total verificado formalmente que mapea un código de estado HTTP a su clase (`1`..`5`, o `0` fuera de rango).",
        "clamp_redirects": "Kernel verificado formalmente que acota el máximo de redirecciones evitando bucles infinitos.",
        "get": "Atajo directo para una solicitud `GET` HTTP/HTTPS devolviendo `Result[HttpResponse, IoError]`.",
        "post": "Atajo directo para una solicitud `POST` HTTP/HTTPS con `content_type` y `body` textual.",
        "parse_multipart": "Parsea un cuerpo binario `multipart/form-data` usando el delimitador de `Content-Type`.",
        "bearer_auth": "Formatea un valor de cabecera `Authorization` del tipo `Bearer <token>`.",
        "set_cookie": "Construye una cabecera `Set-Cookie` con ruta, `Max-Age`, `HttpOnly` y `Secure`.",
        "HttpClient#new": "Crea un `HttpClient` con timeouts sensatos, límite de redirecciones y descompresión automática gzip/deflate.",
        "HttpClient#get": "Ejecuta una solicitud `GET` hacia `target_url` (HTTP o HTTPS) siguiendo redirecciones seguras.",
        "HttpClient#post": "Ejecuta una solicitud `POST` con `content_type` y `body`.",
        "HttpClient#post_multipart_builder": "Envía una carga armada con `MultipartBuilder` hacia `target_url` con su cabecera de boundary.",
        "HttpConnection#get!": "Envía una solicitud `GET` sobre una conexión keep-alive ya abierta.",
        "HttpRouter#get!": "Registra una ruta `GET` (`:param` / `*wild`) atendida por un closure o bloque `Fn(HttpRequest) -> HttpResponse`.",
        "HttpRouter#use_before!": "Registra un middleware previo que puede cortar la petición devolviendo `Some(HttpResponse)`.",
        "HttpRouter#use_after!": "Registra un middleware posterior que transforma `(req, resp)` antes de serializar (p. ej. cabeceras CORS o seguridad).",
        "HttpServer#bind_with_config": "Vincula un `HttpServer` con límites DoS y timeouts explícitos de `HttpServerConfig`.",
        "HttpServer#serve_until!": "Atiende solicitudes hasta que se active `stop_flag: AtomicBool` para un apagado ordenado.",
        "HttpsServer#bind_pem": "Vincula un servidor HTTPS directamente desde rutas de certificado y clave privada PEM."
      },
      "examples": [
        {
          "title": "Router REST con middleware de autenticación y HttpServer con apagado limpio",
          "caption": "Configura `HttpRouter` con autenticación Bearer en `use_before!`, cabeceras de seguridad en `use_after!`, parámetros `:id` y `HttpServerConfig`.",
          "code": "import std.net.http\nimport std.sync.atomic\nimport std.error\n\ndef build_api_router -> HttpRouter\n  router = HttpRouter.new\n\n  router.use_before! do |req|\n    if req.path.as_str.starts_with?(\"/api/\") && req.header(\"Authorization\").empty?\n      Some(HttpResponse.json(401, \"{\\\"error\\\":\\\"falta token\\\"}\"))\n    else\n      None\n    end\n  end\n\n  router.use_after! do |_req, res|\n    res.with_header(\"X-Content-Type-Options\", \"nosniff\")\n  end\n\n  router.get!(\"/health\") do |_req|\n    HttpResponse.json(200, \"{\\\"status\\\":\\\"ok\\\"}\")\n  end\n\n  router.get!(\"/api/users/:id\") do |req|\n    uid = req.param(\"id\")\n    HttpResponse.json(200, \"{\\\"id\\\":\\\"#{uid}\\\",\\\"rol\\\":\\\"miembro\\\"}\")\n  end\n\n  router\nend\n\ndef run_api_server(stop: AtomicBool) -> Result[Int64, IoError]\n  cfg = HttpServerConfig.default\n  cfg.with_max_body_bytes!(1_048_576)\n  cfg.with_read_timeout!(5_000)\n\n  srv = try HttpServer.bind_with_config(\"127.0.0.1\", 8080, cfg)\n  srv.serve_until!(build_api_router, stop)\nend"
        },
        {
          "title": "Cliente HTTPS con Bearer Auth y carga Multipart",
          "caption": "Configura `HttpClient` con timeout y token Bearer, arma un envío `MultipartBuilder` y comprueba la clase de estado.",
          "code": "import std.net.http\nimport std.error\n\ndef upload_report(endpoint: StrView, token: StrView, csv_body: StrView) -> Result[String, IoError]\n  client = HttpClient.new\n  client.with_timeout!(10_000)\n  client.with_max_redirects!(3)\n  client.set_header!(\"Authorization\", http.bearer_auth(token).as_str)\n\n  mb = MultipartBuilder.new\n  mb.field!(\"entorno\", \"produccion\")\n  mb.file!(\"reporte\", \"metricas.csv\", \"text/csv\", csv_body)\n\n  res = try client.post_multipart_builder(endpoint, mb)\n  cls = http.status_class(res.status)\n  puts \"estado=#{res.status} (#{http.status_text(res.status)}) clase=#{cls}xx\"\n  Ok(res.body_str)\nend"
        }
      ],
      "snippet": "import std.net.http\nimport std.sync.atomic\nimport std.error\n\ndef build_api_router -> HttpRouter\n  router = HttpRouter.new\n\n  router.use_before! do |req|\n    if req.path.as_str.starts_with?(\"/api/\") && req.header(\"Authorization\").empty?\n      Some(HttpResponse.json(401, \"{\\\"error\\\":\\\"falta token\\\"}\"))\n    else\n      None\n    end\n  end\n\n  router.use_after! do |_req, res|\n    res.with_header(\"X-Content-Type-Options\", \"nosniff\")\n  end\n\n  router.get!(\"/health\") do |_req|\n    HttpResponse.json(200, \"{\\\"status\\\":\\\"ok\\\"}\")\n  end\n\n  router.get!(\"/api/users/:id\") do |req|\n    uid = req.param(\"id\")\n    HttpResponse.json(200, \"{\\\"id\\\":\\\"#{uid}\\\",\\\"rol\\\":\\\"miembro\\\"}\")\n  end\n\n  router\nend\n\ndef run_api_server(stop: AtomicBool) -> Result[Int64, IoError]\n  cfg = HttpServerConfig.default\n  cfg.with_max_body_bytes!(1_048_576)\n  cfg.with_read_timeout!(5_000)\n\n  srv = try HttpServer.bind_with_config(\"127.0.0.1\", 8080, cfg)\n  srv.serve_until!(build_api_router, stop)\nend"
    },
    {
      "name": "std.net.ws",
      "domain": "net",
      "sourceFile": "std/net/ws.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Handshake WebSocket RFC 6455, enmascarado, codec de tramas y E/S genérica Reader/Writer para ws:// y wss://.",
      "summary": "Implementa handshakes de actualización HTTP WebSocket RFC 6455, constructores de tramas (`text_frame`, `binary_frame`, `ping_frame`, `pong_frame`, `close_frame`), codec binario y E/S genérica `write_frame!` / `read_frame!` sobre cualquier flujo `Reader`/`Writer`.",
      "why": "La mensajería bidireccional en tiempo real exige derivación exacta de claves RFC 6455, longitudes extendidas de 16/64 bits, enmascarado XOR cliente-servidor y manejo de tramas de control ping/pong/close tanto sobre `ws://` como sobre `wss://`.",
      "when": "Importa `std.net.ws` para construir paneles en vivo, servidores de chat, flujos de datos de mercado o RPC bidireccional sobre `TcpStream` (`ws://`), `TlsStream` (`wss://`) o buffers `Cursor` en pruebas de protocolo.",
      "how": "Reutiliza `std.crypto.sha1` y `std.crypto.encoding.base64_encode` para `accept_key` (cero código SHA-1 duplicado). Las funciones genéricas `write_frame![W: Writer]` y `read_frame![R: Reader]` operan de forma idéntica sobre `TcpStream`, `TlsStream` y `Cursor` con errores unificados `Result[_, IoError]`; `header_len` está verificado formalmente para calcular cabeceras exactas de 2 a 14 bytes.",
      "types": [
        "WsMaskKey",
        "WsFrame"
      ],
      "functions": [
        "header_len",
        "accept_key",
        "handshake_request",
        "handshake_response",
        "mask_key",
        "text_frame",
        "binary_frame",
        "ping_frame",
        "pong_frame",
        "close_frame",
        "encode_frame",
        "decode_frame",
        "write_frame!",
        "read_frame!"
      ],
      "typeDocs": {
        "WsMaskKey": "Clave de enmascarado RFC 6455 de 4 bytes (`k0`..`k3`) aplicada a tramas cliente-servidor (o `WsMaskKey.none` para servidor).",
        "WsFrame": "Trama WebSocket decodificada o saliente con `fin`, `opcode`, `masked`, `mask_key` y carga cruda `payload: Array[UInt8]`."
      },
      "fnDocs": {
        "header_len": "Kernel total verificado formalmente que calcula el tamaño exacto de cabecera RFC 6455 (2–14 bytes) desde `payload_len` y `masked`.",
        "accept_key": "Calcula el valor `Sec-WebSocket-Accept` RFC 6455 a partir de `Sec-WebSocket-Key` usando SHA-1 y Base64.",
        "handshake_request": "Formatea una solicitud HTTP/1.1 `Upgrade: websocket` del cliente para `host`, `path` y `client_key`.",
        "handshake_response": "Formatea la respuesta del servidor `101 Switching Protocols` para `client_key`.",
        "mask_key": "Construye una `WsMaskKey` de 4 bytes aleatorios (obligatoria en todas las tramas enviadas por clientes).",
        "text_frame": "Crea una trama finalizada `OP_TEXT` que transporta texto UTF-8.",
        "binary_frame": "Crea una trama finalizada `OP_BINARY` que transporta bytes binarios crudos.",
        "ping_frame": "Crea una trama de control `OP_PING` para comprobación de latido.",
        "pong_frame": "Crea una trama de respuesta `OP_PONG` devolviendo la carga recibida en el ping.",
        "close_frame": "Crea una trama de control `OP_CLOSE` con código de estado de 16 bits (p. ej. `CLOSE_NORMAL`) y motivo UTF-8.",
        "encode_frame": "Serializa un `WsFrame` a su formato binario RFC 6455 aplicando enmascarado XOR cuando `masked` es verdadero.",
        "decode_frame": "Decodifica un `WsFrame` desde `offset` en `buf`, devolviendo `(WsFrame, bytes_consumidos)`.",
        "write_frame!": "Escritor genérico que codifica y envía un `WsFrame` a cualquier `W: Writer` (`TcpStream`, `TlsStream`, `Cursor`).",
        "read_frame!": "Lector genérico que lee y decodifica el siguiente `WsFrame` desde cualquier `R: Reader`.",
        "WsFrame#payload_str": "Decodifica la carga de bytes de la trama como una `String` UTF-8 propia.",
        "WsFrame#close_code": "Extrae el código de cierre big-endian de 16 bits de una trama `OP_CLOSE`."
      },
      "examples": [
        {
          "title": "Handshake cliente WebSocket e intercambio de tramas enmascaradas",
          "caption": "Genera una clave cliente de 16 bytes y máscara de 4 bytes con `std.crypto.rand`, arma la petición RFC 6455 e intercambia tramas en un flujo genérico.",
          "code": "import std.net.ws\nimport std.crypto.rand\nimport std.crypto.encoding\nimport std.io\nimport std.error\n\ndef ws_client_roundtrip -> Result[String, IoError]\n  key_raw = rand.csprng_bytes(16)\n  client_key = encoding.base64_encode(key_raw.as_bytes)\n  req_http = ws.handshake_request(\"stream.example.com\", \"/live\", client_key.as_str)\n  expected_accept = ws.accept_key(client_key.as_str)\n\n  m = rand.csprng_bytes(4)\n  mk = ws.mask_key(m[0], m[1], m[2], m[3])\n  out_frame = ws.text_frame(\"{\\\"suscribir\\\":\\\"BTC-USD\\\"}\", true, mk)\n\n  # La misma API write_frame!/read_frame! sirve para TcpStream, TlsStream o Cursor\n  wire = Cursor.new\n  try ws.write_frame!(mut wire, out_frame)\n  wire.rewind!\n  got = try ws.read_frame!(mut wire)\n\n  puts \"bytes_req=#{req_http.size} accept=#{expected_accept} payload=#{got.payload_str}\"\n  Ok(got.payload_str)\nend"
        },
        {
          "title": "Despachador servidor de tramas de control (Ping/Pong y Close)",
          "caption": "Procesa códigos de operación WebSocket sobre cualquier flujo `Reader + Writer`, respondiendo pings con pongs sin máscara y cerrando limpiamente.",
          "code": "import std.net.ws\nimport std.io\nimport std.error\n\ndef handle_ws_frame![S: Reader + Writer](mut stream: S) -> Result[Bool, IoError]\n  frame = try ws.read_frame!(mut stream)\n\n  if frame.opcode == ws.OP_PING\n    pong = ws.pong_frame(frame.payload_str.as_str, false, WsMaskKey.none)\n    try ws.write_frame!(mut stream, pong)\n    Ok(true)\n  elsif frame.opcode == ws.OP_CLOSE\n    code = frame.close_code\n    ack = ws.close_frame(ws.CLOSE_NORMAL, \"adios\", false, WsMaskKey.none)\n    try ws.write_frame!(mut stream, ack)\n    puts \"par cerrado limpiamente con codigo=#{code}\"\n    Ok(false)\n  else\n    puts \"opcode=#{frame.opcode} bytes=#{frame.payload.size} cab=#{ws.header_len(frame.payload.size.to_int, frame.masked)}\"\n    Ok(true)\n  end\nend"
        }
      ],
      "snippet": "import std.net.ws\nimport std.crypto.rand\nimport std.crypto.encoding\nimport std.io\nimport std.error\n\ndef ws_client_roundtrip -> Result[String, IoError]\n  key_raw = rand.csprng_bytes(16)\n  client_key = encoding.base64_encode(key_raw.as_bytes)\n  req_http = ws.handshake_request(\"stream.example.com\", \"/live\", client_key.as_str)\n  expected_accept = ws.accept_key(client_key.as_str)\n\n  m = rand.csprng_bytes(4)\n  mk = ws.mask_key(m[0], m[1], m[2], m[3])\n  out_frame = ws.text_frame(\"{\\\"suscribir\\\":\\\"BTC-USD\\\"}\", true, mk)\n\n  # La misma API write_frame!/read_frame! sirve para TcpStream, TlsStream o Cursor\n  wire = Cursor.new\n  try ws.write_frame!(mut wire, out_frame)\n  wire.rewind!\n  got = try ws.read_frame!(mut wire)\n\n  puts \"bytes_req=#{req_http.size} accept=#{expected_accept} payload=#{got.payload_str}\"\n  Ok(got.payload_str)\nend"
    },
    {
      "name": "std.data.value",
      "domain": "data",
      "sourceFile": "std/data/value.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "DOM ValueArena unificado con acceso O(1) compartido por JSON, TOML y YAML sin ciclos de referencia.",
      "summary": "Provee el modelo de documento compartido `ValueArena` (`ValueKind`, `ValueNode`, `ValueArena`) usado por `std.data.json`, `std.data.toml` y `std.data.yaml` para construir, inspeccionar y convertir árboles de datos estructurados en memoria contigua.",
      "why": "Los árboles DOM recursivos con punteros dispersan pequeñas asignaciones en el heap, complican la propiedad bajo Semántica de Valor Mutable y duplican estructuras entre parsers de JSON, TOML y YAML. `ValueArena` sustituye los grafos de punteros por un arreglo plano indexado con `Int64` para que todos los formatos compartan una sola representación libre de ciclos.",
      "when": "Importa `std.data.value` cuando necesites construir documentos dinámicos programáticamente, recorrer o transformar árboles JSON/TOML/YAML de forma uniforme, o transcodificar entre formatos. Si solo necesitas leer uno o dos campos de un texto crudo, prefiere los helpers sin DOM del módulo de cada formato.",
      "how": "Todos los nodos viven en un único `Array[ValueNode]` contiguo direccionado mediante IDs `Int64`, respaldado por kernels verificados formalmente (`arena_valid_id?`, `arena_next_id`). Cada nodo `ValueKind::Object` mantiene una lista ordenada de claves (`obj_keys`) y un mapa hash `Map[String, Int64]` (`obj_map`) para búsqueda O(1), mientras que `path` recorre rutas separadas por puntos en una sola llamada.",
      "types": [
        "ValueKind",
        "ValueNode",
        "ValueArena"
      ],
      "functions": [
        "arena_valid_id?",
        "arena_next_id"
      ],
      "typeDocs": {
        "ValueKind": "Enumeración algebraica que clasifica cada nodo de la arena como `Null`, `Bool`, `Int`, `Float`, `Str`, `Array` u `Object`.",
        "ValueNode": "Celda contigua dentro de `ValueArena` que almacena la etiqueta `ValueKind`, valor escalar, índices de elementos y mapa O(1) de propiedades.",
        "ValueArena": "Arena de documentos libre de ciclos e indexada por `Int64` que almacena árboles compartidos por JSON, TOML y YAML."
      },
      "fnDocs": {
        "arena_valid_id?": "Predicado verificado formalmente que comprueba que `id` esté dentro del rango `[0, count)`.",
        "arena_next_id": "Función verificada formalmente que devuelve el siguiente ID no negativo sin desbordamiento.",
        "ValueKind#equals?": "Compara dos variantes `ValueKind` por igualdad (`Equatable`).",
        "ValueKind#to_s": "Devuelve el nombre textual canónico de una variante `ValueKind` (`Printable`).",
        "ValueArena.new": "Crea una `ValueArena` vacía con capacidad inicial por defecto y sin nodo raíz.",
        "ValueArena.with_capacity": "Preasigna una `ValueArena` vacía con capacidad para `n` nodos y evita realojamientos.",
        "ValueArena#size": "Devuelve la cantidad total de nodos almacenados actualmente en la arena.",
        "ValueArena#empty?": "Devuelve `true` si la arena contiene cero nodos.",
        "ValueArena#set_root!": "Define el ID del nodo raíz del árbol del documento.",
        "ValueArena#add_null!": "Agrega un nodo `ValueKind::Null` y devuelve su ID `Int64`.",
        "ValueArena#add_bool!": "Agrega un nodo booleano y devuelve su ID `Int64`.",
        "ValueArena#add_int!": "Agrega un nodo entero de 64 bits con signo y devuelve su ID `Int64`.",
        "ValueArena#add_float!": "Agrega un nodo de punto flotante de 64 bits y devuelve su ID `Int64`.",
        "ValueArena#add_str!": "Agrega un nodo de texto copiado desde un `StrView` y devuelve su ID `Int64`.",
        "ValueArena#add_array!": "Agrega un nodo contenedor de arreglo vacío y devuelve su ID `Int64`.",
        "ValueArena#add_object!": "Agrega un nodo contenedor de objeto vacío y devuelve su ID `Int64`.",
        "ValueArena#array_push!": "Inserta `child_id` al final del arreglo identificado por `arr_id`.",
        "ValueArena#object_set!": "Inserta o actualiza `key` con `val_id` en el objeto `obj_id` en tiempo promedio O(1).",
        "ValueArena#kind": "Devuelve la etiqueta `ValueKind` del nodo `id` (o `ValueKind::Null` si está fuera de rango).",
        "ValueArena#is_null?": "Devuelve `true` si el nodo `id` es `ValueKind::Null` o está fuera de rango.",
        "ValueArena#as_bool": "Extrae `Some(Bool)` si el nodo `id` es booleano, o `None` en caso contrario.",
        "ValueArena#as_int": "Extrae `Some(Int64)` si el nodo `id` es entero, o `None` en caso contrario.",
        "ValueArena#as_float": "Extrae `Some(Float64)` si el nodo `id` es flotante, o `None` en caso contrario.",
        "ValueArena#as_number": "Extrae `Some(Float64)` de un nodo `Float` o `Int`, promoviendo enteros automáticamente.",
        "ValueArena#as_str": "Devuelve una vista sin copias `Option[StrView]` hacia la cadena del nodo `id`.",
        "ValueArena#array_len": "Devuelve la cantidad de elementos del arreglo `id`, o `0` si no es un arreglo.",
        "ValueArena#array_at": "Devuelve `Some(child_id)` para el índice `idx` del arreglo `id`, o `None` si está fuera de rango.",
        "ValueArena#object_len": "Devuelve el número de pares clave-valor del objeto `id`, o `0` si no es un objeto.",
        "ValueArena#object_get": "Realiza una búsqueda O(1) de `key` en el objeto `id` y devuelve `Option[Int64]`.",
        "ValueArena#object_has?": "Devuelve `true` si el objeto `id` contiene la clave `key`.",
        "ValueArena#object_keys": "Devuelve la lista ordenada de claves presentes en el objeto `id`.",
        "ValueArena#path": "Recorre una ruta separada por puntos (p. ej. `\"db.replicas.0\"`) desde `id` y devuelve el ID destino.",
        "ValueArena#len": "Alias de `ValueArena#size`: devuelve el número total de nodos en la arena.",
        "ValueArena#null?": "Alias idiomático de `ValueArena#is_null?`.",
        "ValueArena#obj_set_str!": "Crea un nodo de texto y lo asigna a `key` en el objeto `obj_id` (existen también `obj_set_int!`, `obj_set_float!`, `obj_set_bool!`, `obj_set_null!`).",
        "ValueArena#obj_get_str": "Lee `key` del objeto `obj_id` como `Option[String]` (existen también `obj_get_int`, `obj_get_float`, `obj_get_bool`)."
      },
      "examples": [
        {
          "title": "Construir y recorrer una configuración anidada de servicio",
          "caption": "Crea un árbol de configuración en una ValueArena preasignada y consulta campos profundos y elementos de arreglo mediante rutas por puntos.",
          "code": "import std.data.value\n\ndef build_service_config\n  arena = ValueArena.with_capacity(12)\n  root = arena.add_object!\n  db = arena.add_object!\n  replicas = arena.add_array!\n\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.11:5432\"))\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.12:5432\"))\n  arena.object_set!(db, \"primary\", arena.add_str!(\"10.0.1.10:5432\"))\n  arena.object_set!(db, \"pool_max\", arena.add_int!(32))\n  arena.object_set!(db, \"replicas\", replicas)\n  arena.object_set!(root, \"db\", db)\n  arena.set_root!(root)\n\n  if max_id = arena.path(arena.root, \"db.pool_max\")\n    puts \"pool_max=#{arena.as_int(max_id) ?? 0}\"\n  end\n  if rep_id = arena.path(arena.root, \"db.replicas\")\n    n = arena.array_len(rep_id)\n    if first_id = arena.array_at(rep_id, 0)\n      puts \"replicas=#{n} first=#{arena.as_str(first_id) ?? \"\"}\"\n    end\n  end\nend"
        },
        {
          "title": "Inspección independiente del formato y transcodificación",
          "caption": "Parsea JSON en la ValueArena compartida, inspecciona claves y variantes ValueKind de manera uniforme y serializa el mismo DOM a YAML.",
          "code": "import std.data.value\nimport std.data.json\nimport std.data.yaml\nimport std.error\n\ndef json_to_yaml_with_audit(raw_json: StrView) -> Result[String, ParseError]\n  arena = try json.parse(raw_json)\n  keys = arena.object_keys(arena.root)\n  for k in keys\n    if id = arena.object_get(arena.root, k)\n      k_name = arena.kind(id).to_s\n      puts \"campo=#{k} tipo=#{k_name}\"\n    end\n  end\n  # Sin conversión intermedia: yaml.stringify lee directamente la misma ValueArena\n  Ok(yaml.stringify(arena))\nend"
        }
      ],
      "snippet": "import std.data.value\n\ndef build_service_config\n  arena = ValueArena.with_capacity(12)\n  root = arena.add_object!\n  db = arena.add_object!\n  replicas = arena.add_array!\n\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.11:5432\"))\n  arena.array_push!(replicas, arena.add_str!(\"10.0.1.12:5432\"))\n  arena.object_set!(db, \"primary\", arena.add_str!(\"10.0.1.10:5432\"))\n  arena.object_set!(db, \"pool_max\", arena.add_int!(32))\n  arena.object_set!(db, \"replicas\", replicas)\n  arena.object_set!(root, \"db\", db)\n  arena.set_root!(root)\n\n  if max_id = arena.path(arena.root, \"db.pool_max\")\n    puts \"pool_max=#{arena.as_int(max_id) ?? 0}\"\n  end\n  if rep_id = arena.path(arena.root, \"db.replicas\")\n    n = arena.array_len(rep_id)\n    if first_id = arena.array_at(rep_id, 0)\n      puts \"replicas=#{n} first=#{arena.as_str(first_id) ?? \"\"}\"\n    end\n  end\nend"
    },
    {
      "name": "std.data.json",
      "domain": "data",
      "sourceFile": "std/data/json.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parser JSON RFC 8259 estricto, serializador ValueArena, consultas RFC 6901 y builders lineales.",
      "summary": "Implementa un validador JSON RFC 8259 estricto, parser DOM hacia `ValueArena` con serialización compacta o indentada, consultas sin DOM (incluido JSON Pointer RFC 6901) y constructores lineales `JsonBuilder` y `JsonArrayBuilder`.",
      "why": "Las APIs de red y pipelines de telemetría necesitan tanto validación RFC 8259 estricta con ubicación exacta de errores como serialización y lectura rápida de campos sin construir un DOM completo cuando solo se consultan pocas claves.",
      "when": "Usa `json.parse` cuando requieras validación completa, múltiples lecturas o conversión entre formatos vía `ValueArena`. Usa `get_str`/`get_i64`/`pointer` para leer pocos campos directo del texto sin asignar DOM, y `JsonBuilder`/`JsonArrayBuilder` para emitir respuestas JSON escapadas linealmente.",
      "how": "El parser aplica la gramática RFC 8259 estricta (rechazando comas finales, bytes de control sin escapar y números inválidos) y decodifica pares subrogados UTF-16 mediante kernels verificados formalmente (`json_hex_val`, `json_surrogate_codepoint`). Los helpers directos escanean `StrView` en sitio sin asignar DOM, y los builders escriben en un único `String` con escape automático.",
      "types": [
        "JsonBuilder",
        "JsonArrayBuilder"
      ],
      "functions": [
        "json_hex_val",
        "json_surrogate_codepoint",
        "unescape",
        "write_escaped!",
        "escape",
        "valid?",
        "parse",
        "validate",
        "stringify_node",
        "stringify",
        "stringify_node_pretty",
        "stringify_pretty",
        "value_type",
        "get_raw",
        "has?",
        "is_null?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "keys",
        "path_raw",
        "array_len",
        "array_get",
        "minify",
        "pretty",
        "pointer"
      ],
      "typeDocs": {
        "JsonBuilder": "Serializador lineal de objetos JSON que gestiona comas y escapa cadenas automáticamente en un buffer `String`.",
        "JsonArrayBuilder": "Serializador lineal de arreglos JSON con soporte para primitivos tipados, nulos y elementos JSON crudos."
      },
      "fnDocs": {
        "json_hex_val": "Kernel verificado formalmente que convierte un byte hexadecimal ASCII en su valor `0..=15` (o `-1` si es inválido).",
        "json_surrogate_codepoint": "Kernel verificado formalmente que combina subrogados UTF-16 alto y bajo en un escalar Unicode en `U+10000..=U+10FFFF`.",
        "parse": "Parsea estrictamente un documento JSON RFC 8259 en una `ValueArena`, devolviendo `ParseError` con desplazamiento en caso de fallo.",
        "validate": "Valida la sintaxis RFC 8259 sin retener un DOM, devolviendo `Ok(Unit)` o un `ParseError`.",
        "valid?": "Atajo booleano que devuelve `true` si `raw` es JSON RFC 8259 estrictamente válido.",
        "stringify": "Serializa un documento `ValueArena` en JSON compacto de una sola línea.",
        "stringify_pretty": "Serializa un documento `ValueArena` en JSON legible con sangría de `indent` espacios por nivel.",
        "stringify_node": "Serializa un subárbol de `ValueArena` a partir del nodo `id` en JSON compacto.",
        "escape": "Escapa caracteres de control, comillas y barras invertidas en `val` para incrustarlo como cadena JSON.",
        "unescape": "Decodifica secuencias de escape JSON (incluidos `\\uXXXX` y pares subrogados) a UTF-8.",
        "get_raw": "Escanea un objeto JSON crudo (`StrView`) buscando `key` y devuelve su valor sin asignar un DOM.",
        "get_str": "Extrae y desescapa una propiedad de texto `key` directamente desde un objeto JSON crudo.",
        "get_i64": "Extrae una propiedad entera `Int64` llamada `key` directamente desde un objeto JSON crudo.",
        "get_f64": "Extrae una propiedad flotante `Float64` llamada `key` directamente desde un objeto JSON crudo.",
        "get_bool": "Extrae una propiedad booleana `Bool` llamada `key` directamente desde un objeto JSON crudo.",
        "pointer": "Evalúa un JSON Pointer RFC 6901 (como `\"/items/0/price\"`) sobre un texto JSON crudo.",
        "path_raw": "Evalúa una ruta separada por puntos sobre JSON crudo y devuelve el fragmento `StrView`.",
        "minify": "Elimina espacios en blanco no significativos fuera de cadenas para producir JSON compacto.",
        "pretty": "Reformatea texto JSON crudo con sangría de `indent` espacios.",
        "JsonBuilder.object": "Inicia un nuevo constructor de objeto JSON inicializado con `{`.",
        "JsonBuilder#kv_str!": "Agrega un campo de cadena escapado `\"key\": \"val\"` al objeto.",
        "JsonBuilder#kv_i64!": "Agrega un campo entero de 64 bits al objeto.",
        "JsonBuilder#kv_f64!": "Agrega un campo de punto flotante al objeto.",
        "JsonBuilder#kv_bool!": "Agrega un campo booleano al objeto.",
        "JsonBuilder#kv_null!": "Agrega un campo `null` al objeto.",
        "JsonBuilder#kv_raw!": "Agrega una clave asociada a un valor JSON ya serializado (como un objeto o arreglo anidado).",
        "JsonBuilder#finish_object!": "Cierra el objeto con `}` y devuelve el `String` JSON resultante.",
        "JsonArrayBuilder.new": "Inicia un nuevo constructor de arreglo JSON inicializado con `[`.",
        "JsonArrayBuilder#push_str!": "Agrega una cadena JSON escapada al arreglo.",
        "JsonArrayBuilder#push_raw!": "Agrega un elemento JSON ya serializado (objeto o subarreglo).",
        "JsonArrayBuilder#finish!": "Cierra el arreglo con `]` y devuelve el `String` JSON resultante."
      },
      "examples": [
        {
          "title": "Validar y consultar un webhook con JSON Pointer",
          "caption": "Valida el JSON entrante, extrae campos anidados mediante JSON Pointer RFC 6901 sin crear un DOM y formatea la ValueArena para registro.",
          "code": "import std.data.json\nimport std.error\n\ndef inspect_webhook(payload: StrView) -> Result[String, ParseError]\n  try json.validate(payload)\n  event_type = json.get_str(payload, \"event\") ?? \"desconocido\"\n  amount_raw = json.pointer(payload, \"/data/charge/amount\") ?? \"0\"\n  currency   = json.pointer(payload, \"/data/charge/currency\") ?? \"\\\"USD\\\"\"\n\n  puts \"evento=#{event_type} monto=#{amount_raw} moneda=#{currency}\"\n  arena = try json.parse(payload)\n  Ok(json.stringify_pretty(arena, 2))\nend"
        },
        {
          "title": "Construir una respuesta API anidada con JsonBuilder",
          "caption": "Arma un arreglo JSON de etiquetas con JsonArrayBuilder, lo incrusta con kv_raw! en un JsonBuilder y genera JSON compacto.",
          "code": "import std.data.json\n\ndef build_status_response(service: StrView, uptime_s: Int64, ok: Bool) -> String\n  tags = JsonArrayBuilder.new\n  tags.push_str!(\"v1\")\n  tags.push_str!(\"eu-west\")\n  tags.push_str!(\"sin-gc\")\n  tags_json = tags.finish!\n\n  jb = JsonBuilder.object\n  jb.kv_str!(\"service\", service)\n  jb.kv_bool!(\"healthy\", ok)\n  jb.kv_i64!(\"uptime_sec\", uptime_s)\n  jb.kv_f64!(\"load_avg\", 0.42)\n  jb.kv_raw!(\"tags\", tags_json)\n  jb.finish_object!\nend"
        }
      ],
      "snippet": "import std.data.json\nimport std.error\n\ndef inspect_webhook(payload: StrView) -> Result[String, ParseError]\n  try json.validate(payload)\n  event_type = json.get_str(payload, \"event\") ?? \"desconocido\"\n  amount_raw = json.pointer(payload, \"/data/charge/amount\") ?? \"0\"\n  currency   = json.pointer(payload, \"/data/charge/currency\") ?? \"\\\"USD\\\"\"\n\n  puts \"evento=#{event_type} monto=#{amount_raw} moneda=#{currency}\"\n  arena = try json.parse(payload)\n  Ok(json.stringify_pretty(arena, 2))\nend"
    },
    {
      "name": "std.data.toml",
      "domain": "data",
      "sourceFile": "std/data/toml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parser TOML hacia ValueArena, serializador, consultas de tablas y arreglos de tablas, y TomlBuilder.",
      "summary": "Ofrece un parser de configuración TOML hacia `ValueArena`, serializador `stringify`, consultas directas por tabla/clave y arreglos de tablas `[[item]]`, además de un `TomlBuilder` ergonómico.",
      "why": "Los manifiestos escritos por humanos como `demantoid.toml`, perfiles de compilación y archivos de configuración prefieren comentarios, escalares tipados y encabezados de sección frente a la sintaxis estricta de JSON. `std.data.toml` parsea TOML directo a la `ValueArena` compartida y ofrece lecturas en una línea.",
      "when": "Usa `std.data.toml` para manifiestos de proyecto, configuración de herramientas CLI y ajustes tipados con tablas o listas `[[item]]`. Elige `std.data.envfile` para `.env`/`.ini` planos o `std.data.yaml` para manifiestos de Kubernetes y CI.",
      "how": "La clasificación verificada de claves simples (`toml_bare_key_byte?`) y límites de profundidad (`toml_depth_allowed?`) protegen al parser contra claves malformadas y anidación patológica. Los documentos parseados pueblan nodos `ValueArena` para interoperar entre formatos, mientras los helpers directos escanean el `StrView` sin construir el árbol.",
      "types": [
        "TomlBuilder"
      ],
      "functions": [
        "toml_bare_key_byte?",
        "toml_depth_allowed?",
        "parse",
        "stringify",
        "get_raw",
        "has?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "get_array",
        "tables",
        "keys",
        "array_table_count",
        "array_table_get_str",
        "array_table_get_i64"
      ],
      "typeDocs": {
        "TomlBuilder": "Generador fluido de documentos TOML que emite comentarios, encabezados `[table]` y pares clave-valor tipados en un `String`."
      },
      "fnDocs": {
        "toml_bare_key_byte?": "Predicado verificado formalmente que comprueba si un byte es válido en una clave TOML sin comillas (`A-Za-z0-9_-`).",
        "toml_depth_allowed?": "Guarda verificada formalmente que limita la profundidad máxima de anidación de tablas y arreglos en línea.",
        "parse": "Parsea un documento TOML en una `ValueArena`, devolviendo `ParseError` ante errores de sintaxis.",
        "stringify": "Serializa una `ValueArena` a texto TOML con encabezados de tabla y valores tipados.",
        "get_raw": "Obtiene el fragmento `StrView` crudo de `key` bajo `[table]` sin construir un DOM.",
        "has?": "Devuelve `true` si `key` existe en `[table]` (usa `\"\"` para claves de nivel superior).",
        "get_str": "Lee y quita comillas de una cadena `key` en `[table]`.",
        "get_i64": "Lee un entero de 64 bits `key` en `[table]`.",
        "get_f64": "Lee un número de punto flotante `key` en `[table]`.",
        "get_bool": "Lee un booleano `key` en `[table]`.",
        "get_array": "Lee un arreglo de cadenas `key` en `[table]` como `Array[String]`.",
        "tables": "Lista todos los nombres de secciones `[table]` declarados en el documento TOML.",
        "keys": "Lista todas las claves definidas dentro de una tabla `[table]` específica.",
        "array_table_count": "Cuenta cuántas entradas `[[table_name]]` aparecen en el documento.",
        "array_table_get_str": "Lee la cadena `key` de la entrada `idx` de un arreglo de tablas `[[table_name]]`.",
        "array_table_get_i64": "Lee el entero `Int64` `key` de la entrada `idx` de un arreglo de tablas `[[table_name]]`.",
        "TomlBuilder.new": "Crea un `TomlBuilder` vacío.",
        "TomlBuilder#table!": "Emite un encabezado de tabla `[name]`.",
        "TomlBuilder#comment!": "Emite una línea de comentario `# text`.",
        "TomlBuilder#set_str!": "Emite una entrada de cadena con comillas `key = \"val\"`.",
        "TomlBuilder#set_i64!": "Emite una entrada entera `key = val`.",
        "TomlBuilder#set_f64!": "Emite una entrada flotante `key = val`.",
        "TomlBuilder#set_bool!": "Emite una entrada booleana `key = true/false`.",
        "TomlBuilder#build!": "Devuelve el documento TOML ensamblado como `String`."
      },
      "examples": [
        {
          "title": "Leer un manifiesto de proyecto y entradas [[target]]",
          "caption": "Extrae ajustes tipados del paquete, arreglos de características y tablas repetidas [[target]] directamente desde un manifiesto TOML.",
          "code": "import std.data.toml\n\ndef read_manifest(raw: StrView)\n  pkg_name = toml.get_str(raw, \"package\", \"name\") ?? \"sin-nombre\"\n  opt_lvl  = toml.get_i64(raw, \"build\", \"opt_level\") ?? 2\n  lto      = toml.get_bool(raw, \"build\", \"lto\") ?? false\n  features = toml.get_array(raw, \"package\", \"features\")\n\n  puts \"pkg=#{pkg_name} opt=#{opt_lvl} lto=#{lto} features=#{features.size}\"\n  n_targets = toml.array_table_count(raw, \"target\")\n  for i in 0...n_targets\n    arch = toml.array_table_get_str(raw, \"target\", i, \"arch\") ?? \"host\"\n    jobs = toml.array_table_get_i64(raw, \"target\", i, \"jobs\") ?? 4\n    puts \"  target[#{i}]: arch=#{arch} jobs=#{jobs}\"\n  end\nend"
        },
        {
          "title": "Generar y validar configuración con TomlBuilder",
          "caption": "Construye una configuración comentada de servidor con TomlBuilder, la valida parseando a ValueArena y muestra las tablas detectadas.",
          "code": "import std.data.toml\nimport std.error\n\ndef create_default_config -> Result[String, ParseError]\n  tb = TomlBuilder.new\n  tb.comment!(\"Generado por el inicializador de servicio Demantoid\")\n  tb.table!(\"server\")\n  tb.set_str!(\"bind\", \"0.0.0.0:8080\")\n  tb.set_i64!(\"workers\", 8)\n  tb.set_bool!(\"tls_enabled\", true)\n  tb.table!(\"limits\")\n  tb.set_f64!(\"timeout_sec\", 15.5)\n  raw = tb.build!\n\n  arena = try toml.parse(raw)\n  puts \"tablas=#{toml.tables(raw).size} nodos=#{arena.size}\"\n  Ok(toml.stringify(arena))\nend"
        }
      ],
      "snippet": "import std.data.toml\n\ndef read_manifest(raw: StrView)\n  pkg_name = toml.get_str(raw, \"package\", \"name\") ?? \"sin-nombre\"\n  opt_lvl  = toml.get_i64(raw, \"build\", \"opt_level\") ?? 2\n  lto      = toml.get_bool(raw, \"build\", \"lto\") ?? false\n  features = toml.get_array(raw, \"package\", \"features\")\n\n  puts \"pkg=#{pkg_name} opt=#{opt_lvl} lto=#{lto} features=#{features.size}\"\n  n_targets = toml.array_table_count(raw, \"target\")\n  for i in 0...n_targets\n    arch = toml.array_table_get_str(raw, \"target\", i, \"arch\") ?? \"host\"\n    jobs = toml.array_table_get_i64(raw, \"target\", i, \"jobs\") ?? 4\n    puts \"  target[#{i}]: arch=#{arch} jobs=#{jobs}\"\n  end\nend"
    },
    {
      "name": "std.data.yaml",
      "domain": "data",
      "sourceFile": "std/data/yaml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parser YAML en bloque hacia ValueArena, serializador con comillas seguras, rutas y YamlBuilder.",
      "summary": "Parsea mapeos YAML anidados por sangría, secuencias `- item`, bloques escalares y cadenas entrecomilladas en `ValueArena`, además de ofrecer serialización segura (`stringify`, `quote_safe`), consultas por ruta y `YamlBuilder`.",
      "why": "Los manifiestos de despliegue en la nube, flujos de CI y pipelines DevOps usan YAML de forma masiva. `std.data.yaml` procesa YAML en bloque de forma segura sin etiquetas de tipo inseguras ni deserialización arbitraria, proyectando todo sobre la `ValueArena` compartida.",
      "when": "Usa `std.data.yaml` al leer o generar manifiestos de Kubernetes, Docker Compose, GitHub Actions u OpenAPI, o al convertir YAML a JSON/TOML mediante `ValueArena`. Para APIs máquina a máquina prefiere `std.data.json` y para manifiestos locales prefiere `std.data.toml`.",
      "how": "La jerarquía de sangría se valida con kernels verificados formalmente (`yaml_child_indent_valid?`, `yaml_indent_spaces`) al construir nodos contiguos en `ValueArena`. Al serializar, `quote_safe` detecta valores ambiguos en YAML (booleanos, dos puntos, puntuación inicial) y los entrecomilla automáticamente.",
      "types": [
        "YamlBuilder"
      ],
      "functions": [
        "yaml_child_indent_valid?",
        "yaml_indent_spaces",
        "parse",
        "quote_safe",
        "stringify",
        "get_raw",
        "has?",
        "get_str",
        "get_i64",
        "get_f64",
        "get_bool",
        "get_list",
        "get_path"
      ],
      "typeDocs": {
        "YamlBuilder": "Constructor estructurado de documentos YAML con soporte para claves raíz, escalares tipados, secciones indentadas y listas `- item`."
      },
      "fnDocs": {
        "yaml_child_indent_valid?": "Predicado verificado formalmente que asegura que un bloque hijo tenga mayor sangría que su padre.",
        "yaml_indent_spaces": "Helper verificado formalmente que calcula el ancho exacto de sangría (2 espacios por nivel).",
        "parse": "Parsea un documento YAML en bloque hacia una `ValueArena`, devolviendo `ParseError` ante errores de sangría o sintaxis.",
        "stringify": "Serializa una `ValueArena` en YAML limpio con sangría de 2 espacios usando `quote_safe`.",
        "quote_safe": "Entrecomilla `val` solo cuando es necesario para evitar ambigüedades de YAML (palabras reservadas, dos puntos o símbolos).",
        "get_raw": "Busca el valor crudo `StrView` de `key` dentro de `section` sin construir un DOM.",
        "has?": "Devuelve `true` si `key` existe en `section` (o en el nivel raíz cuando `section` es `\"\"`).",
        "get_str": "Lee y desentrecomilla una cadena `key` dentro de `section`.",
        "get_i64": "Lee un entero `Int64` para `key` dentro de `section`.",
        "get_f64": "Lee un flotante `Float64` para `key` dentro de `section`.",
        "get_bool": "Lee un booleano `Bool` para `key` dentro de `section`.",
        "get_list": "Extrae todos los elementos `- item` de la secuencia `list_key` como `Array[String]`.",
        "get_path": "Consulta una ruta anidada separada por puntos (p. ej. `\"spec.tls.min_version\"`) directo sobre YAML crudo.",
        "YamlBuilder.new": "Crea un `YamlBuilder` vacío.",
        "YamlBuilder#kv!": "Agrega una entrada raíz `key: val` con entrecomillado seguro.",
        "YamlBuilder#set_i64!": "Agrega una entrada entera raíz `key: val`.",
        "YamlBuilder#set_bool!": "Agrega una entrada booleana raíz `key: val`.",
        "YamlBuilder#section!": "Abre un nuevo bloque indentado `name:` para mapeos o listas.",
        "YamlBuilder#nested_kv!": "Agrega una entrada `key: val` indentada 2 espacios dentro de la sección actual.",
        "YamlBuilder#list_item!": "Agrega un elemento de secuencia `- val` indentado 2 espacios dentro de la sección actual.",
        "YamlBuilder#build!": "Devuelve el documento YAML generado como `String`."
      },
      "examples": [
        {
          "title": "Inspeccionar un manifiesto de despliegue con rutas y listas",
          "caption": "Lee campos anidados mediante yaml.get_path y yaml.get_i64, extrae listas con yaml.get_list y valida el documento completo en ValueArena.",
          "code": "import std.data.yaml\nimport std.error\n\ndef inspect_deploy_yaml(doc: StrView) -> Result[Int64, ParseError]\n  arena = try yaml.parse(doc)\n  service  = yaml.get_str(doc, \"\", \"service\") ?? \"desconocido\"\n  replicas = yaml.get_i64(doc, \"\", \"replicas\") ?? 1\n  tls_ver  = yaml.get_path(doc, \"tls.min_version\") ?? \"1.2\"\n  regions  = yaml.get_list(doc, \"regions\")\n\n  puts \"servicio=#{service} replicas=#{replicas} tls=#{tls_ver}\"\n  puts \"regiones=#{regions.size} nodos_arena=#{arena.size}\"\n  Ok(replicas)\nend"
        },
        {
          "title": "Emitir un flujo de CI con YamlBuilder",
          "caption": "Genera un archivo YAML de pipeline con YamlBuilder y muestra yaml.quote_safe para valores que YAML interpretaría como booleanos.",
          "code": "import std.data.yaml\n\ndef generate_ci_yaml(branch: StrView) -> String\n  yb = YamlBuilder.new\n  yb.kv!(\"name\", \"demantoid-ci\")\n  yb.set_i64!(\"timeout_minutes\", 20)\n  yb.set_bool!(\"fail_fast\", true)\n  yb.section!(\"trigger\")\n  yb.nested_kv!(\"branch\", branch)\n  yb.nested_kv!(\"country_code\", yaml.quote_safe(\"NO\"))\n  yb.section!(\"steps\")\n  yb.list_item!(\"dm check src/main.dm\")\n  yb.list_item!(\"dm verify src/main.dm\")\n  yb.list_item!(\"dm test\")\n  yb.build!\nend"
        }
      ],
      "snippet": "import std.data.yaml\nimport std.error\n\ndef inspect_deploy_yaml(doc: StrView) -> Result[Int64, ParseError]\n  arena = try yaml.parse(doc)\n  service  = yaml.get_str(doc, \"\", \"service\") ?? \"desconocido\"\n  replicas = yaml.get_i64(doc, \"\", \"replicas\") ?? 1\n  tls_ver  = yaml.get_path(doc, \"tls.min_version\") ?? \"1.2\"\n  regions  = yaml.get_list(doc, \"regions\")\n\n  puts \"servicio=#{service} replicas=#{replicas} tls=#{tls_ver}\"\n  puts \"regiones=#{regions.size} nodos_arena=#{arena.size}\"\n  Ok(replicas)\nend"
    },
    {
      "name": "std.data.csv",
      "domain": "data",
      "sourceFile": "std/data/csv.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parser CSV y TSV RFC 4180 con citas multilínea, columnas tipadas, CsvBuilder y escritura por streaming.",
      "summary": "Implementa parsing estricto RFC 4180 para CSV y delimitadores personalizados (TSV/punto y coma) con campos multilínea entrecomillados, eliminación de BOM UTF-8, extracción de columnas tipadas (`column_i64`, `column_f64`), `CsvBuilder` y escritura en streaming hacia cualquier `std.io.Writer`.",
      "why": "Dividir líneas con `split(\",\")` corrompe silenciosamente hojas de cálculo reales que contienen comas internas, comillas dobles escapadas (`\"\"`), notas multilínea o encabezados BOM UTF-8 de Excel. `std.data.csv` resuelve el RFC 4180 completo con máquina de estados.",
      "when": "Usa `std.data.csv` para reportes tabulares, estados financieros, datasets analíticos y logs TSV. Pasa un separador de un byte (como `9_u8` para tabulador o `59_u8` para `;`) a las funciones `*_with` en formatos europeos o TSV; usa `write_row!` con `BufWriter` para exportaciones grandes.",
      "how": "Kernels verificados formalmente (`csv_quoted_max_len`, `csv_col_in_bounds?`) acotan el tamaño máximo al entrecomillar y verifican índices de columna. `parse_rows` ejecuta una máquina de estados RFC 4180 con soporte CRLF/LF y celdas multilínea, mientras `write_row![W: Writer]` ensambla cada fila en un buffer predimensionado antes de un solo `write_all!`.",
      "types": [
        "CsvBuilder"
      ],
      "functions": [
        "csv_quoted_max_len",
        "csv_col_in_bounds?",
        "strip_bom",
        "parse_rows_with",
        "parse_rows",
        "parse_row_with",
        "parse_row",
        "row_count",
        "headers_with",
        "headers",
        "cell_with",
        "cell",
        "get_by_header_with",
        "get_by_header",
        "column_str_with",
        "column_str",
        "column_i64",
        "column_f64",
        "quote",
        "join_row",
        "join_row_with",
        "write_row_with!",
        "write_row!"
      ],
      "typeDocs": {
        "CsvBuilder": "Constructor de tablas CSV en memoria que entrecomilla cada campo según RFC 4180 y cuenta las filas emitidas."
      },
      "fnDocs": {
        "csv_quoted_max_len": "Cota superior verificada formalmente (`2 * len + 2`) de longitud en bytes de un campo citado RFC 4180.",
        "csv_col_in_bounds?": "Predicado verificado formalmente de límites de columna que comprueba `0 <= col < ncols`.",
        "strip_bom": "Elimina un BOM UTF-8 inicial (`0xEF 0xBB 0xBF`) de CSV exportados por Excel devolviendo un `StrView` sin copias.",
        "parse_rows": "Parsea un documento CSV RFC 4180 completo (incluidas celdas multilínea entrecomilladas) en filas de cadenas.",
        "parse_rows_with": "Parsea un documento multilínea delimitado usando un separador de byte `sep_byte` (p. ej. `9_u8` para TSV).",
        "parse_row": "Parsea una única línea CSV en un `Array[String]` de valores desescapados.",
        "parse_row_with": "Parsea una única línea delimitada usando `sep_byte`.",
        "row_count": "Cuenta registros lógicos CSV sin materializar todas las filas en memoria.",
        "headers": "Extrae los nombres de columna de la primera fila de un documento CSV.",
        "cell": "Recupera una celda concreta en `(row_idx, col_idx)` como `Option[String]`.",
        "get_by_header": "Busca una celda por índice de fila de datos `data_row_idx` (base 0, sin encabezado) y `column_name`.",
        "column_str": "Extrae todos los valores de la columna `col_name` como `Array[String]`.",
        "column_i64": "Extrae y parsea todos los enteros de `col_name` como `Array[Int64]`.",
        "column_f64": "Extrae y parsea todos los flotantes de `col_name` como `Array[Float64]`.",
        "quote": "Escapa y envuelve `val` en comillas dobles cuando lo exige RFC 4180.",
        "join_row": "Formatea un `Array[String]` en una línea CSV RFC 4180 separada por comas.",
        "write_row!": "Escribe por streaming una fila CSV citada y terminada en `\\n` en cualquier `std.io.Writer`.",
        "write_row_with!": "Escribe por streaming una fila delimitada con `sep` en cualquier `std.io.Writer`.",
        "CsvBuilder.new": "Crea un `CsvBuilder` vacío.",
        "CsvBuilder#row!": "Agrega una fila de campos con entrecomillado RFC 4180 automático.",
        "CsvBuilder#build!": "Devuelve el documento CSV completo como `String`."
      },
      "examples": [
        {
          "title": "Analizar un reporte CSV exportado desde Excel por columna",
          "caption": "Elimina el BOM UTF-8 inicial, valida filas multilínea RFC 4180 y suma ingresos directamente desde columnas Float64 tipadas.",
          "code": "import std.data.csv\nimport std.error\n\ndef summarize_sales_csv(raw: StrView) -> Result[Float64, ParseError]\n  clean = csv.strip_bom(raw)\n  rows = try csv.parse_rows(clean)\n  cols = csv.headers(clean)\n  revenues = csv.column_f64(clean, \"revenue_usd\")\n  units    = csv.column_i64(clean, \"units\")\n\n  total_rev = 0.0\n  for r in revenues\n    total_rev += r\n  end\n  first_sku = csv.get_by_header(clean, 0, \"sku\") ?? \"n/d\"\n  puts \"filas=#{rows.size} columnas=#{cols.size} unidades=#{units.size} primero=#{first_sku}\"\n  Ok(total_rev)\nend"
        },
        {
          "title": "Emitir filas CSV y TSV por streaming a un Writer",
          "caption": "Construye un CSV con CsvBuilder (entrecomillando comas y comillas internas) y escribe filas TSV en un std.io.Cursor en memoria.",
          "code": "import std.data.csv\nimport std.io\nimport std.error\n\ndef export_catalog -> Result[String, IoError]\n  cb = CsvBuilder.new\n  cb.row!([\"sku\", \"descripcion\", \"precio\"])\n  cb.row!([\"DM-01\", \"Widget, Edicion \\\"Pro\\\"\", \"49.99\"])\n  csv_doc = cb.build!\n\n  mut cur = Cursor.new\n  try csv.write_row_with!(mut cur, [\"sku\", \"precio\"], \"\\t\")\n  try csv.write_row_with!(mut cur, [\"DM-01\", \"49.99\"], \"\\t\")\n  puts \"bytes_tsv=#{cur.position}\"\n  Ok(csv_doc)\nend"
        }
      ],
      "snippet": "import std.data.csv\nimport std.error\n\ndef summarize_sales_csv(raw: StrView) -> Result[Float64, ParseError]\n  clean = csv.strip_bom(raw)\n  rows = try csv.parse_rows(clean)\n  cols = csv.headers(clean)\n  revenues = csv.column_f64(clean, \"revenue_usd\")\n  units    = csv.column_i64(clean, \"units\")\n\n  total_rev = 0.0\n  for r in revenues\n    total_rev += r\n  end\n  first_sku = csv.get_by_header(clean, 0, \"sku\") ?? \"n/d\"\n  puts \"filas=#{rows.size} columnas=#{cols.size} unidades=#{units.size} primero=#{first_sku}\"\n  Ok(total_rev)\nend"
    },
    {
      "name": "std.data.envfile",
      "domain": "data",
      "sourceFile": "std/data/envfile.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Parsers y cargadores para archivos .env y .ini/.conf con interpolación e IniBuilder.",
      "summary": "Proporciona parsing de `.env` y carga en el entorno del proceso (`dotenv_parse`, `dotenv_load!`, `dotenv_load_file!`) junto con consultas de secciones `.ini`/`.conf`, interpolación `%(key)s` (`ini_get_interpolated`) e `IniBuilder`.",
      "why": "Los servicios modernos usan archivos `.env` en desarrollo local mientras que demonios del sistema, Git y herramientas heredadas emplean `.ini`/`.conf`. Reunir ambos en un módulo ligero con prefijos explícitos `dotenv_*` e `ini_*` evita colisiones con `std.os`.",
      "when": "Importa `std.data.envfile` al arrancar tu aplicación para cargar `.env` sin sobrescribir variables de CI/contenedores (`dotenv_load_file!`), o para leer y emitir archivos `.ini`. Para tipos anidados y arreglos prefiere `std.data.toml` o `std.data.yaml`.",
      "how": "Predicados de bytes verificados formalmente (`env_key_start_byte?`, `env_key_cont_byte?`) validan identificadores de variables. El parser `.env` soporta prefijos `export `, comillas simples/dobles, escapes y comentarios `#`; las consultas `.ini` manejan secciones `[section]`, desescape (`ini_get_unescaped`) e interpolación `%(key)s` con protección contra ciclos.",
      "types": [
        "IniBuilder"
      ],
      "functions": [
        "env_key_start_byte?",
        "env_key_cont_byte?",
        "dotenv_parse",
        "dotenv_load!",
        "dotenv_load_override!",
        "dotenv_load_file!",
        "dotenv_load_file_override!",
        "dotenv_has?",
        "dotenv_get",
        "dotenv_get_i64",
        "dotenv_get_bool?",
        "ini_has?",
        "ini_get",
        "ini_get_unescaped",
        "ini_get_interpolated",
        "ini_get_i64",
        "ini_get_bool?",
        "ini_sections",
        "ini_keys"
      ],
      "typeDocs": {
        "IniBuilder": "Constructor lineal de archivos `.ini`/`.conf` con comentarios, encabezados `[section]` y entradas de texto, entero o booleano."
      },
      "fnDocs": {
        "env_key_start_byte?": "Predicado verificado formalmente que comprueba que el primer byte de una clave sea letra ASCII o `_`.",
        "env_key_cont_byte?": "Predicado verificado formalmente que valida los bytes posteriores (`A-Za-z0-9_`) de una clave de entorno.",
        "dotenv_parse": "Parsea texto `.env` (con `export`, comillas y escapes) a un `Map[String, String]`.",
        "dotenv_load!": "Carga pares `.env` en el entorno del proceso sin sobrescribir variables existentes del sistema.",
        "dotenv_load_override!": "Carga pares `.env` en el entorno del proceso sobrescribiendo variables existentes.",
        "dotenv_load_file!": "Lee un archivo `.env` del disco y carga sus variables sin sobrescribir las existentes.",
        "dotenv_load_file_override!": "Lee un archivo `.env` del disco y carga sus variables sobrescribiendo las existentes.",
        "dotenv_has?": "Devuelve `true` si `key` está definida en el texto `.env`.",
        "dotenv_get": "Devuelve el valor sin comillas de `key` en texto `.env` como `Option[String]`.",
        "dotenv_get_i64": "Lee y parsea `key` desde texto `.env` como `Option[Int64]`.",
        "dotenv_get_bool?": "Evalúa banderas booleanas `.env` (`true`, `1`, `yes`, `on`) para `key`.",
        "ini_has?": "Devuelve `true` si `key` existe dentro de `[section]` en un texto `.ini`.",
        "ini_get": "Lee el valor textual crudo de `key` dentro de `[section]`.",
        "ini_get_unescaped": "Lee `key` dentro de `[section]` decodificando secuencias de escape con barra invertida.",
        "ini_get_interpolated": "Lee `key` dentro de `[section]` expandiendo referencias `%(otra_clave)s` de la misma sección.",
        "ini_get_i64": "Lee y parsea un valor `Int64` para `key` dentro de `[section]`.",
        "ini_get_bool?": "Evalúa un ajuste booleano `.ini` para `key` dentro de `[section]`.",
        "ini_sections": "Devuelve todos los nombres de `[section]` presentes en un documento `.ini`.",
        "ini_keys": "Devuelve todas las claves definidas dentro de `[section]`.",
        "IniBuilder.new": "Crea un `IniBuilder` vacío.",
        "IniBuilder#section!": "Emite un encabezado de sección `[name]`.",
        "IniBuilder#set!": "Emite una línea de texto `key = val`.",
        "IniBuilder#set_i64!": "Emite una línea entera `key = val`.",
        "IniBuilder#set_bool!": "Emite una línea booleana `key = true/false`.",
        "IniBuilder#comment!": "Emite una línea de comentario `# text`.",
        "IniBuilder#build!": "Devuelve el documento `.ini` resultante como `String`."
      },
      "examples": [
        {
          "title": "Inicializar ajustes de servicio desde un archivo .env",
          "caption": "Parsea texto .env con prefijos export y comillas, lee puerto y modo depuración tipados, y carga las variables al entorno sin pisar las existentes.",
          "code": "import std.data.envfile\nimport std.error\n\ndef bootstrap_env(env_text: StrView) -> Result[Int64, IoError]\n  port  = envfile.dotenv_get_i64(env_text, \"PORT\") ?? 8080\n  debug = envfile.dotenv_get_bool?(env_text, \"DEBUG\")\n  dsn   = envfile.dotenv_get(env_text, \"DATABASE_URL\") ?? \"sqlite://:memory:\"\n\n  # Respeta variables ya inyectadas por Docker/Kubernetes\n  loaded = try envfile.dotenv_load!(env_text)\n  puts \"cargadas=#{loaded} puerto=#{port} debug=#{debug} dsn=#{dsn}\"\n  Ok(port)\nend"
        },
        {
          "title": "Generar e interpolar configuración .ini de un demonio",
          "caption": "Construye una configuración .ini con marcadores %(base_dir)s mediante IniBuilder y resuelve rutas interpoladas con ini_get_interpolated.",
          "code": "import std.data.envfile\n\ndef build_and_resolve_ini -> String\n  ib = IniBuilder.new\n  ib.comment!(\"Configuracion del demonio trabajador\")\n  ib.section!(\"paths\")\n  ib.set!(\"base_dir\", \"/var/lib/demantoid\")\n  ib.set!(\"data_dir\", \"%(base_dir)s/data\")\n  ib.section!(\"runtime\")\n  ib.set_i64!(\"threads\", 4)\n  ib.set_bool!(\"metrics\", true)\n  cfg = ib.build!\n\n  resolved = envfile.ini_get_interpolated(cfg, \"paths\", \"data_dir\") ?? \"\"\n  threads  = envfile.ini_get_i64(cfg, \"runtime\", \"threads\") ?? 1\n  puts \"secciones=#{envfile.ini_sections(cfg).size} datos=#{resolved} hilos=#{threads}\"\n  cfg\nend"
        }
      ],
      "snippet": "import std.data.envfile\nimport std.error\n\ndef bootstrap_env(env_text: StrView) -> Result[Int64, IoError]\n  port  = envfile.dotenv_get_i64(env_text, \"PORT\") ?? 8080\n  debug = envfile.dotenv_get_bool?(env_text, \"DEBUG\")\n  dsn   = envfile.dotenv_get(env_text, \"DATABASE_URL\") ?? \"sqlite://:memory:\"\n\n  # Respeta variables ya inyectadas por Docker/Kubernetes\n  loaded = try envfile.dotenv_load!(env_text)\n  puts \"cargadas=#{loaded} puerto=#{port} debug=#{debug} dsn=#{dsn}\"\n  Ok(port)\nend"
    },
    {
      "name": "std.data.sqlite",
      "domain": "data",
      "sourceFile": "std/data/sqlite.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Driver SQLite3 de producción con SqlValue tipado, PreparedStmt RAII y transacciones con rollback automático.",
      "summary": "Envuelve `libsqlite3` en una API Demantoid segura en memoria con RAII, incorporando la enumeración tipada `SqlValue` (`Null | Int | Real | Text | Blob`), `PreparedStmt` reutilizable, guardas `Transaction` con rollback automático al salir de ámbito, modo WAL y análisis de marcadores SQL.",
      "why": "Los bindings C crudos de SQLite filtran manejadores en retornos tempranos, convierten `NULL` en cadenas vacías o ceros, y exponen caídas por uso tras cierre si una sentencia sobrevive a su conexión. `std.data.sqlite` elimina esos riesgos con destructores RAII, valores tipados y enlace parametrizado.",
      "when": "Usa `std.data.sqlite` para estado embebido de aplicaciones, cachés locales, almacenes analíticos, bases de metadatos CLI y servicios transaccionales sin servidor de base de datos externo. Prefiere `PreparedStmt` en bucles de inserción y `db.transaction!` para escrituras atómicas.",
      "how": "Los bindings auditados `extern_spec(\"sqlite3\")` se aíslan en bloques `trusted`. `SqliteDb`, `PreparedStmt` y `Transaction` comparten un bloque de control con conteo de referencias que impide uso tras cierre; `impl Drop` ejecuta automáticamente `sqlite3_finalize`, `sqlite3_close` o `ROLLBACK` en transacciones sin confirmar. Kernels verificados (`sqlite_bind_index`, `sqlite_col_in_bounds?`) resguardan índices de parámetros y columnas.",
      "types": [
        "SqlValue",
        "SqlQuery",
        "SqliteRow",
        "PreparedStmt",
        "Transaction",
        "SqliteDb"
      ],
      "functions": [
        "sqlite_bind_index",
        "sqlite_col_in_bounds?",
        "ident_safe?",
        "placeholder_count",
        "validate_query",
        "libversion"
      ],
      "typeDocs": {
        "SqlValue": "ADT tipado de SQLite (`Null | Int(Int64) | Real(Float64) | Text(String) | Blob(Array[UInt8])`) que mantiene SQL `NULL` distinto del texto vacío.",
        "SqlQuery": "Contenedor de consulta SQL parametrizada que empareja la plantilla SQL con argumentos posicionales `SqlValue`.",
        "SqliteRow": "Fila de resultados materializada con nombres de columna, accesores tipados en base 0 (`get_int`, `get_text`, `get_real`, `get_blob`) y búsqueda por nombre.",
        "PreparedStmt": "Sentencia preparada SQLite con RAII (`impl Drop` invoca `sqlite3_finalize`), enlace posicional y por nombre, avance por filas y reinicio mediante `reset!`.",
        "Transaction": "Guarda RAII de transacción que ejecuta `ROLLBACK` automáticamente al salir del ámbito salvo que se llame a `commit!`.",
        "SqliteDb": "Conexión RAII a SQLite3 (`impl Drop` invoca `sqlite3_close`) compatible con disco, solo lectura, banderas personalizadas, `:memory:`, modo WAL y transacciones."
      },
      "fnDocs": {
        "sqlite_bind_index": "Kernel verificado formalmente que convierte un índice base 0 al índice de enlace base 1 de SQLite.",
        "sqlite_col_in_bounds?": "Comprobación verificada formalmente de límites de columna que garantiza `0 <= col < ncols`.",
        "ident_safe?": "Valida que un identificador SQL dinámico de tabla o columna use solo bytes ASCII seguros (`[A-Za-z_][A-Za-z0-9_]*`, máx. 128 bytes).",
        "placeholder_count": "Cuenta marcadores `?`, `?N` y `$N` omitiendo comentarios SQL (`--`, `/* */`) y literales entrecomillados.",
        "validate_query": "Verifica que un `SqlQuery` tenga coincidencia exacta entre marcadores SQL y parámetros enlazados.",
        "libversion": "Devuelve la cadena de versión de `libsqlite3` en tiempo de ejecución.",
        "SqliteDb.open": "Abre o crea una base de datos SQLite de lectura/escritura en `path`.",
        "SqliteDb.open_readonly": "Abre una base de datos SQLite existente en modo estricto de solo lectura.",
        "SqliteDb.open_memory": "Abre una base de datos SQLite aislada en memoria (`:memory:`).",
        "SqliteDb.open_with_flags": "Abre una base de datos con máscara explícita de banderas `SQLITE_OPEN_*`.",
        "SqliteDb#enable_wal!": "Activa el modo Write-Ahead Logging (`PRAGMA journal_mode=WAL`) para lectores concurrentes.",
        "SqliteDb#set_busy_timeout!": "Configura cuántos milisegundos reintenta SQLite cuando otra conexión retiene un bloqueo.",
        "SqliteDb#exec!": "Ejecuta una sentencia SQL que no devuelve filas y retorna el número de filas afectadas.",
        "SqliteDb#exec_batch!": "Ejecuta un script SQL de múltiples sentencias (como migraciones de esquema).",
        "SqliteDb#prepare": "Compila una sentencia SQL en un `PreparedStmt` RAII reutilizable.",
        "SqliteDb#transaction!": "Inicia una transacción y devuelve una guarda RAII `Transaction` que hace rollback automático si no se confirma.",
        "SqliteDb#query_rows!": "Valida y ejecuta un `SqlQuery` parametrizado devolviendo todas las filas resultantes.",
        "SqliteDb#exec_query!": "Ejecuta una sentencia DML `SqlQuery` parametrizada y devuelve las filas afectadas.",
        "PreparedStmt#bind_named_text!": "Enlaza un `StrView` a un parámetro SQL con nombre (como `\":email\"`).",
        "PreparedStmt#bind_named_int!": "Enlaza un `Int64` a un parámetro SQL con nombre.",
        "PreparedStmt#exec_step!": "Ejecuta una sentencia DML preparada hasta completarla y devuelve los cambios realizados.",
        "PreparedStmt#step_row!": "Avanza una consulta preparada devolviendo `Ok(Some(SqliteRow))` por fila y `Ok(None)` al finalizar.",
        "PreparedStmt#reset!": "Reinicia una sentencia preparada para reutilizarla con nuevos enlaces sin recompilar el SQL.",
        "Transaction#commit!": "Confirma la transacción activa y desactiva el rollback automático al destruirse.",
        "Transaction#rollback!": "Revierte explícitamente la transacción activa.",
        "SqlQuery.of": "Crea un nuevo `SqlQuery` a partir de una cadena SQL parametrizada.",
        "SqliteRow#get_by_name": "Busca el `SqlValue` tipado de una columna por su nombre."
      },
      "examples": [
        {
          "title": "Inserción por lotes con Transaction RAII y parámetros nombrados",
          "caption": "Abre una base SQLite en memoria con WAL y busy timeout, crea el esquema e inserta filas reutilizando PreparedStmt dentro de una Transaction con rollback automático.",
          "code": "import std.data.sqlite\nimport std.error\n\ndef seed_accounts -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.set_busy_timeout!(3000_i32)\n  try db.enable_wal!\n  try db.exec_batch!(\"CREATE TABLE accounts (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, cents INTEGER NOT NULL);\")\n\n  # Revierte automaticamente si algun `try` retorna antes de `tx.commit!`\n  tx = try db.transaction!\n  stmt = try tx.prepare(\"INSERT INTO accounts (owner, cents) VALUES (:owner, :cents)\")\n  owners = [\"alice\", \"bob\", \"carol\"]\n  for i in 0...owners.size.to_int\n    try stmt.bind_named_text!(\":owner\", owners[i])\n    try stmt.bind_named_int!(\":cents\", (i + 1) * 2500)\n    try stmt.exec_step!\n    try stmt.reset!\n  end\n  try tx.commit!\n  Ok(db.last_insert_rowid)\nend"
        },
        {
          "title": "Consultas parametrizadas y manejo explícito de SqlValue::Null",
          "caption": "Ejecuta un SqlQuery parametrizado y desestructura las variantes de SqlValue para distinguir SQL NULL de una cadena vacía.",
          "code": "import std.data.sqlite\nimport std.error\n\ndef lookup_user_notes(db: SqliteDb, min_id: Int64) -> Result[Int64, DbError]\n  q = SqlQuery.of(\"SELECT id, name, note FROM users WHERE id >= ? ORDER BY id\")\n  q.bind_int!(min_id)\n  try sqlite.validate_query(q)\n\n  rows = try db.query_rows!(q)\n  for row in rows\n    name = row.get_text(1) ?? \"<anonimo>\"\n    if val = row.get_by_name(\"note\")\n      match val\n        when SqlValue::Text(note) then puts \"#{name}: #{note}\"\n        when SqlValue::Null       then puts \"#{name}: <sin nota>\"\n        when _                    then puts \"#{name}: <no textual>\"\n      end\n    end\n  end\n  Ok(rows.size.to_int)\nend"
        }
      ],
      "snippet": "import std.data.sqlite\nimport std.error\n\ndef seed_accounts -> Result[Int64, DbError]\n  db = try SqliteDb.open_memory\n  try db.set_busy_timeout!(3000_i32)\n  try db.enable_wal!\n  try db.exec_batch!(\"CREATE TABLE accounts (id INTEGER PRIMARY KEY, owner TEXT NOT NULL, cents INTEGER NOT NULL);\")\n\n  # Revierte automaticamente si algun `try` retorna antes de `tx.commit!`\n  tx = try db.transaction!\n  stmt = try tx.prepare(\"INSERT INTO accounts (owner, cents) VALUES (:owner, :cents)\")\n  owners = [\"alice\", \"bob\", \"carol\"]\n  for i in 0...owners.size.to_int\n    try stmt.bind_named_text!(\":owner\", owners[i])\n    try stmt.bind_named_int!(\":cents\", (i + 1) * 2500)\n    try stmt.exec_step!\n    try stmt.reset!\n  end\n  try tx.commit!\n  Ok(db.last_insert_rowid)\nend"
    },
    {
      "name": "std.math",
      "domain": "math",
      "sourceFile": "std/math.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Aritmética entera verificada, tipos de refinamiento, teoría de números, IEEE-754 y números complejos.",
      "summary": "Biblioteca matemática central que reúne 9 kernels enteros verificados contra desbordamiento, tipos de refinamiento (`NonZeroI64`, `NonNegI64`), teoría de números, funciones trascendentes IEEE-754 `Float64` y aritmética de números `Complex`.",
      "why": "El desbordamiento entero en `midpoint`, los residuos negativos de `%` y la división por cero son fuentes clásicas de errores en código de sistemas, mientras que el software científico y de señales requiere trascendentes precisas (`hypot`, `fma`, `expm1`, `atan2`) y `Complex`.",
      "when": "Importa `std.math` para operaciones enteras verificadas, teoría de números (`gcd`, `ext_gcd`, `is_prime?`, `mod_pow`), geometría flotante o cálculo complejo (usado también por `std.math.linalg.fft`). Para dinero exacto usa `std.math.decimal`; para enteros mayores a 64 bits usa `std.math.bigint`.",
      "how": "Los 9 kernels enteros (`abs_i64`, `clamp_i64`, `safe_div`, `div_ceil`, `mod_euclid`, `midpoint`, `saturating_add`, `saturating_sub`, `sum_range`) llevan contratos `requires`/`ensures` probados por el verificador nativo de Demantoid (incluidos los casos límite de `INT64_MIN`). Las trascendentes flotantes bajan directo a intrínsecos libm/LLVM y `Complex` es un struct por valor de 16 bytes.",
      "types": [
        "NonZeroI64",
        "NonNegI64",
        "ExtGcdResult",
        "Complex"
      ],
      "functions": [
        "abs_i64",
        "clamp_i64",
        "safe_div",
        "div_ceil",
        "mod_euclid",
        "midpoint",
        "saturating_add",
        "saturating_sub",
        "sum_range",
        "min_i64",
        "max_i64",
        "sign_i64",
        "gcd",
        "lcm",
        "pow_i64",
        "isqrt",
        "factorial",
        "binomial",
        "is_prime?",
        "mod_pow",
        "ext_gcd",
        "PI",
        "E",
        "TAU",
        "sqrt",
        "cbrt",
        "sin",
        "cos",
        "tan",
        "atan2",
        "exp",
        "ln",
        "log2",
        "log10",
        "pow",
        "floor",
        "ceil",
        "round",
        "fmod",
        "abs_f64",
        "min_f64",
        "max_f64",
        "clamp_f64",
        "deg_to_rad",
        "rad_to_deg",
        "lerp",
        "approx_eq?",
        "nan?",
        "finite?",
        "inf?",
        "fmt_f64",
        "atan",
        "asin",
        "acos",
        "expm1",
        "ln1p",
        "sinh",
        "cosh",
        "tanh",
        "hypot",
        "trunc",
        "copysign",
        "fma"
      ],
      "typeDocs": {
        "NonZeroI64": "Alias de tipo de refinamiento `Int64 where self != 0` que excluye estáticamente divisores iguales a cero.",
        "NonNegI64": "Alias de tipo de refinamiento `Int64 where self >= 0` para conteos o índices enteros no negativos.",
        "ExtGcdResult": "Registro devuelto por `ext_gcd(a, b)` con el `gcd` y los coeficientes de Bézout `x`, `y` tales que `a*x + b*y == gcd`.",
        "Complex": "Número complejo de doble precisión (`re: Float64`, `im: Float64`) con construcción cartesiana/polar, aritmética, conjugado, norma, fase y `exp`."
      },
      "fnDocs": {
        "abs_i64": "Valor absoluto entero verificado formalmente (protegido contra desbordamiento en `Int64::MIN`).",
        "clamp_i64": "Acotado entero verificado formalmente dentro del intervalo cerrado `[lo, hi]`.",
        "safe_div": "División entera verificada formalmente que acepta `NonZeroI64` y evita `INT64_MIN / -1`.",
        "div_ceil": "División entera con redondeo hacia arriba `ceil(a / b)` verificada formalmente.",
        "mod_euclid": "Módulo euclidiano verificado formalmente, garantizado en `0 <= res < b` incluso con `a` negativo.",
        "midpoint": "Punto medio entero verificado formalmente sin desbordamiento para cualquier `a` y `b`.",
        "saturating_add": "Suma verificada formalmente que satura en `Int64::MAX`/`Int64::MIN` en lugar de envolver.",
        "saturating_sub": "Resta verificada formalmente que satura en `Int64::MAX`/`Int64::MIN` en lugar de envolver.",
        "sum_range": "Suma de Gauss O(1) verificada formalmente sobre todos los enteros en `[lo, hi]`.",
        "gcd": "Calcula el máximo común divisor no negativo de `a` y `b` mediante el algoritmo de Euclides.",
        "lcm": "Calcula el mínimo común múltiplo de `a` y `b`.",
        "ext_gcd": "Ejecuta el algoritmo extendido de Euclides devolviendo `ExtGcdResult { gcd, x, y }`.",
        "is_prime?": "Prueba determinista de primalidad para enteros de 64 bits.",
        "mod_pow": "Calcula `(base^exp) mod modulus` mediante exponenciación binaria.",
        "isqrt": "Calcula la raíz cuadrada entera exacta `floor(sqrt(n))`.",
        "binomial": "Calcula el coeficiente binomial `C(n, k)`.",
        "hypot": "Calcula `sqrt(x^2 + y^2)` evitando desbordamiento o subdesbordamiento intermedio.",
        "fma": "Calcula multiplicación-suma fusionada `a * b + c` con un único paso de redondeo.",
        "lerp": "Interpola linealmente entre `a` y `b` según el parámetro `t`.",
        "approx_eq?": "Comprueba si `|a - b| <= eps` para comparaciones flotantes con tolerancia.",
        "Complex.from_polar": "Construye un número `Complex` `r * (cos(theta) + i*sin(theta))` desde coordenadas polares.",
        "Complex#mul": "Multiplica dos números `Complex`.",
        "Complex#div": "Divide `self` entre `other` mediante división compleja numéricamente estable.",
        "Complex#conj": "Devuelve el conjugado complejo `(re, -im)`.",
        "Complex#norm": "Devuelve la magnitud euclidiana `sqrt(re^2 + im^2)`.",
        "Complex#arg": "Devuelve el ángulo de fase en radianes mediante `atan2(im, re)`.",
        "Complex#exp": "Calcula la exponencial compleja `e^(re + i*im)`."
      },
      "examples": [
        {
          "title": "Particionado sin desbordamiento y teoría de números",
          "caption": "Combina kernels enteros verificados formalmente (midpoint, div_ceil, mod_euclid, clamp_i64) con MCD extendido y exponenciación modular.",
          "code": "import std.math\n\ndef partition_and_hash(total_items: Int64, page_size: Int64, offset: Int64)\n  pages   = math.div_ceil(total_items, page_size)\n  bucket  = math.mod_euclid(offset, 16) # Siempre en 0...16 aunque offset < 0\n  mid     = math.midpoint(1_500_000_000, 2_000_000_000)\n  clamped = math.clamp_i64(pages, 1, 1000)\n\n  eg = math.ext_gcd(240, 46)\n  inv_check = math.mod_pow(7, 12, 13)\n  puts \"paginas=#{clamped} bucket=#{bucket} medio=#{mid}\"\n  puts \"mcd=#{eg.gcd} bezout=(#{eg.x}, #{eg.y}) mod_pow=#{inv_check}\"\nend"
        },
        {
          "title": "Rotación de fasores y geometría con Complex",
          "caption": "Rota un vector de señal 2D usando multiplicación polar Complex y calcula normas estables con hypot y mezcla con fma.",
          "code": "import std.math\n\ndef rotate_signal(amp: Float64, deg: Float64)\n  rad     = math.deg_to_rad(deg)\n  z       = Complex.from_polar(amp, rad)\n  rot90   = Complex.imag_unit\n  z_rot   = z.mul(rot90)\n\n  dist    = math.hypot(z_rot.re, z_rot.im)\n  blended = math.fma(amp, 0.75, 0.25)\n  ok      = math.approx_eq?(dist, z.norm, 1e-9)\n  puts \"rotado=#{z_rot.to_s} |z|=#{dist} mezcla=#{blended} norma_ok=#{ok}\"\nend"
        }
      ],
      "snippet": "import std.math\n\ndef partition_and_hash(total_items: Int64, page_size: Int64, offset: Int64)\n  pages   = math.div_ceil(total_items, page_size)\n  bucket  = math.mod_euclid(offset, 16) # Siempre en 0...16 aunque offset < 0\n  mid     = math.midpoint(1_500_000_000, 2_000_000_000)\n  clamped = math.clamp_i64(pages, 1, 1000)\n\n  eg = math.ext_gcd(240, 46)\n  inv_check = math.mod_pow(7, 12, 13)\n  puts \"paginas=#{clamped} bucket=#{bucket} medio=#{mid}\"\n  puts \"mcd=#{eg.gcd} bezout=(#{eg.x}, #{eg.y}) mod_pow=#{inv_check}\"\nend"
    },
    {
      "name": "std.math.decimal",
      "domain": "math",
      "sourceFile": "std/math/decimal.dm",
      "noAlloc": true,
      "verified": true,
      "shortDesc": "Aritmética decimal financiera base-10 100% no_alloc con redondeo bancario y kernels verificados.",
      "summary": "Aritmética decimal exacta base-10 sin heap (`no_alloc`) con `Decimal`, `DecimalBuf` y `DecimalError`, hasta 9 decimales exactos, operaciones con detección de desbordamiento, redondeo half-up y bancario (half-even) y 14 funciones verificadas formalmente.",
      "why": "Los flotantes binarios IEEE-754 (`Float64`) no pueden representar exactamente `0.10` ni `0.20`, provocando derivas de centavos en facturas, impuestos y libros contables. `std.math.decimal` opera en base 10 exacta con cero asignaciones en el heap, apto para motores de pago y sistemas embebidos `no_alloc`.",
      "when": "Usa siempre `std.math.decimal` para precios, impuestos, tasas de interés, saldos contables y cualquier cálculo decimal `no_alloc` de hasta 9 decimales. Emplea `checked_add`/`checked_sub`/`checked_mul`/`div` en producción financiera para capturar desbordamientos o división por cero vía `Result[Decimal, DecimalError]`; usa `std.math.bigint` si requieres precisión entera arbitraria.",
      "how": "Cada `Decimal` guarda una mantisa `Int64` y una escala `scale` acotada a `0..=9` (`valor = mantissa / 10^scale`). El formateo escribe directamente en un `FixedArray[UInt8, 32]` en pila (`DecimalBuf`) sin tocar el heap. Catorce kernels `verified total def` —incluidos `clamp_scale`, `pow10`, `mul_drop_scale`, `round_half_up_pos`, `round_cents_from_milli` y `transfer_conserved?`— son demostrados por el verificador de Demantoid.",
      "types": [
        "DecimalError",
        "Decimal",
        "DecimalBuf"
      ],
      "functions": [
        "clamp_scale",
        "pow10",
        "mul_drop_scale",
        "round_half_up_pos",
        "round_cents_from_milli",
        "transfer_conserved?",
        "parse"
      ],
      "typeDocs": {
        "DecimalError": "Enumeración de error tipado (`Empty | MissingDigits | MultipleDots | Overflow | InvalidChar | DivByZero`) con `code` verificado y `message` sin heap.",
        "Decimal": "Valor decimal base-10 de escala fija (`mantissa: Int64`, `scale: Int64` en `0..=9`) con cero asignaciones en el heap.",
        "DecimalBuf": "Buffer ASCII de 32 bytes en pila (`FixedArray[UInt8, 32]` + `len: Size`) que contiene un `Decimal` formateado sin heap."
      },
      "fnDocs": {
        "clamp_scale": "Kernel verificado formalmente que acota cualquier escala al rango válido `0..=9`.",
        "pow10": "Tabla exacta verificada formalmente que devuelve `10^scale` para `scale` en `0..=9`.",
        "mul_drop_scale": "Kernel verificado formalmente que calcula cuántos dígitos fraccionarios recortar al multiplicar dos decimales para mantenerse en escala <= 9.",
        "round_half_up_pos": "Paso de redondeo positivo half-up verificado formalmente respecto a `factor`.",
        "round_cents_from_milli": "Redondeo verificado formalmente de milésimas a centavos.",
        "transfer_conserved?": "Invariante contable verificado formalmente que garantiza que debitar `delta` de `a` y acreditarlo a `b` conserva `a + b`.",
        "parse": "Atajo a nivel de módulo que parsea un `StrView` decimal en `Result[Decimal, DecimalError]`.",
        "Decimal.of": "Constructor verificado formalmente que crea un `Decimal` con mantisa y escala acotada.",
        "Decimal.from_int": "Constructor verificado formalmente que crea un `Decimal` de escala 0 desde un `Int64`.",
        "Decimal.from_cents": "Constructor verificado formalmente que crea un `Decimal` monetario de escala 2 a partir de centavos enteros.",
        "Decimal.zero": "Constructor verificado formalmente que devuelve exactamente `0`.",
        "Decimal.parse": "Parsea una cadena decimal base-10 (p. ej. `\"-129.95\"`) en `Result[Decimal, DecimalError]`.",
        "Decimal#checked_add": "Suma dos valores `Decimal` alineando escalas y devolviendo `Err(DecimalError::Overflow)` ante desbordamiento.",
        "Decimal#checked_sub": "Resta dos valores `Decimal` alineando escalas y devolviendo `Err(DecimalError::Overflow)` ante desbordamiento.",
        "Decimal#checked_mul": "Multiplica dos valores `Decimal` con detección de desbordamiento.",
        "Decimal#div": "Divide `self` entre `other` con `target_scale` decimales, devolviendo `Err(DecimalError::DivByZero)` si `other` es cero.",
        "Decimal#round": "Redondea `self` a `places` decimales alejando empates del cero (half-up).",
        "Decimal#round_half_even": "Redondea `self` a `places` decimales con redondeo bancario (half-to-even).",
        "Decimal#rescale": "Reescala `self` a `new_scale` posiciones decimales.",
        "Decimal#compare": "Compara dos `Decimal` por su valor numérico exacto aunque tengan distinta escala (`-1`, `0` o `1`).",
        "Decimal#format": "Formatea `self` en un `DecimalBuf` en pila con cero asignaciones en el heap.",
        "Decimal#format_into": "Escribe la representación decimal ASCII directamente en un `FixedArray[UInt8, 32]` del llamador.",
        "DecimalBuf#size": "Longitud en bytes verificada formalmente del decimal formateado en el buffer de pila.",
        "DecimalBuf#eq_str?": "Compara el `DecimalBuf` formateado con un `StrView` sin asignar un `String`."
      },
      "examples": [
        {
          "title": "Cálculo exacto de factura no_alloc con redondeo bancario",
          "caption": "Calcula subtotal, IVA con round_half_even, total general y división en cuotas usando aritmética verificada y formateo en pila.",
          "code": "import std.math.decimal\n\ndef compute_invoice(qty: Int64) -> Result[DecimalBuf, DecimalError]\n  unit_price = try Decimal.parse(\"49.95\")\n  tax_rate   = try Decimal.parse(\"0.0825\")\n\n  subtotal = try unit_price.checked_mul(Decimal.from_int(qty))\n  tax_raw  = try subtotal.checked_mul(tax_rate)\n  tax      = tax_raw.round_half_even(2)\n  total    = try subtotal.checked_add(tax)\n  half     = try total.div(Decimal.from_int(2), 2)\n\n  # DecimalBuf asignado en pila (cero asignaciones en heap)\n  Ok(half.format)\nend"
        },
        {
          "title": "Transferencia contable de doble partida con conservación verificada",
          "caption": "Ejecuta una transferencia entre dos cuentas en centavos comprobando desbordamientos y verificando la conservación con transfer_conserved?.",
          "code": "import std.math.decimal\n\ndef transfer_cents(src_cents: Int64, dst_cents: Int64, delta_cents: Int64) -> Result[Decimal, DecimalError]\n  src   = Decimal.from_cents(src_cents)\n  dst   = Decimal.from_cents(dst_cents)\n  delta = Decimal.from_cents(delta_cents)\n\n  if src.compare(delta) < 0\n    return Err(DecimalError::Overflow)\n  end\n  new_src = try src.checked_sub(delta)\n  new_dst = try dst.checked_add(delta)\n  ok = decimal.transfer_conserved?(src_cents, dst_cents, delta_cents)\n  puts \"conservado=#{ok} long_dst=#{new_dst.format.size}\"\n  Ok(new_src)\nend"
        }
      ],
      "snippet": "import std.math.decimal\n\ndef compute_invoice(qty: Int64) -> Result[DecimalBuf, DecimalError]\n  unit_price = try Decimal.parse(\"49.95\")\n  tax_rate   = try Decimal.parse(\"0.0825\")\n\n  subtotal = try unit_price.checked_mul(Decimal.from_int(qty))\n  tax_raw  = try subtotal.checked_mul(tax_rate)\n  tax      = tax_raw.round_half_even(2)\n  total    = try subtotal.checked_add(tax)\n  half     = try total.div(Decimal.from_int(2), 2)\n\n  # DecimalBuf asignado en pila (cero asignaciones en heap)\n  Ok(half.format)\nend"
    },
    {
      "name": "std.math.bigint",
      "domain": "math",
      "sourceFile": "std/math/bigint.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Enteros BigInt con signo de precisión arbitraria en base 10^9 y kernels de acarreo verificados.",
      "summary": "Implementa aritmética entera con signo de precisión arbitraria (`BigInt`, `BigIntDivRem`) sobre extremidades en base 10^9 y 5 kernels verificados formalmente de acarreo, préstamo y multiplicación, con `div_rem`, `pow`, `gcd` y exponenciación modular `mod_pow`.",
      "why": "Los tipos de ancho fijo `Int64` e `Int128` se desbordan en combinatoria, teoría de números criptográfica, contabilidad de tokens y serialización exacta de enteros grandes. `std.math.bigint` escala a cientos o miles de dígitos sin dependencias C externas como GMP.",
      "when": "Usa `std.math.bigint` cuando las magnitudes enteras exactas superen los 128 bits o requieras `mod_pow`, `gcd` o `pow` de precisión arbitraria. Para aritmética fija de 128 bits usa los tipos nativos `Int128`/`UInt128`, y para moneda fija usa `std.math.decimal` (`no_alloc`).",
      "how": "`BigInt` almacena un signo y un arreglo `Array[UInt32]` little-endian en base `10^9` (9 dígitos decimales por extremidad), logrando `parse` y `to_s` lineales sin costosas conversiones de base. Cinco kernels `verified total def` (`limb_add_digit`, `limb_add_carry`, `limb_sub_digit`, `limb_sub_borrow`, `limb_mul_lo`) demuestran que cada dígito y acarreo permanece dentro de `[0, 10^9)`.",
      "types": [
        "BigInt",
        "BigIntDivRem"
      ],
      "functions": [
        "limb_add_digit",
        "limb_add_carry",
        "limb_sub_digit",
        "limb_sub_borrow",
        "limb_mul_lo",
        "parse"
      ],
      "typeDocs": {
        "BigInt": "Entero con signo de precisión arbitraria en extremidades `UInt32` base 10^9 little-endian, implementando `Equatable`, `Comparable`, `Printable`, `Default` y `Clone`.",
        "BigIntDivRem": "Estructura de cociente y residuo (`quot: BigInt`, `rem: BigInt`) devuelta por `BigInt#div_rem`."
      },
      "fnDocs": {
        "limb_add_digit": "Suma de extremidades base 10^9 verificada formalmente que devuelve el dígito bajo en `0...10^9`.",
        "limb_add_carry": "Bit de acarreo (`0` o `1`) verificado formalmente de la suma de extremidades base 10^9.",
        "limb_sub_digit": "Resta de extremidades base 10^9 verificada formalmente que devuelve el dígito resultante en `0...10^9`.",
        "limb_sub_borrow": "Bit de préstamo (`0` o `1`) verificado formalmente de la resta de extremidades base 10^9.",
        "limb_mul_lo": "Multiplicación con acarreo en base 10^9 verificada formalmente que devuelve el dígito bajo.",
        "parse": "Atajo a nivel de módulo que parsea una cadena decimal (con `+`/`-` opcional) en `Result[BigInt, ParseError]`.",
        "BigInt.zero": "Devuelve la identidad aditiva `0`.",
        "BigInt.one": "Devuelve la identidad multiplicativa `1`.",
        "BigInt.from_i64": "Convierte cualquier `Int64` (incluido `Int64::MIN`) en un `BigInt` exacto.",
        "BigInt.parse": "Parsea una cadena entera en base 10 en `Result[BigInt, ParseError]`.",
        "BigInt#zero?": "Devuelve `true` si `self == 0`.",
        "BigInt#neg?": "Devuelve `true` si `self < 0`.",
        "BigInt#odd?": "Devuelve `true` si `self` es impar.",
        "BigInt#even?": "Devuelve `true` si `self` es par.",
        "BigInt#add": "Calcula la suma exacta de precisión arbitraria `self + other`.",
        "BigInt#sub": "Calcula la resta exacta de precisión arbitraria `self - other`.",
        "BigInt#mul": "Calcula el producto exacto de precisión arbitraria `self * other`.",
        "BigInt#div_rem": "Divide `self` entre `other`, devolviendo `Ok(BigIntDivRem)` o `Err(ParseError)` ante división por cero.",
        "BigInt#pow": "Eleva `self` a un exponente `Int64` no negativo mediante exponenciación binaria.",
        "BigInt#gcd": "Calcula el máximo común divisor no negativo de dos valores `BigInt`.",
        "BigInt#mod_pow": "Calcula `(self^exp) mod modulus` mediante exponenciación modular binaria.",
        "BigInt#compare": "Ordena dos valores `BigInt` (`Comparable`: `-1`, `0` o `1`).",
        "BigInt#to_s": "Formatea el `BigInt` en una cadena `String` decimal exacta (`Printable`)."
      },
      "examples": [
        {
          "title": "Exponenciación modular grande y MCD",
          "caption": "Parsea enteros decimales de más de 100 bits, comprueba coprimalidad con BigInt#gcd y calcula exponenciación modular mediante mod_pow.",
          "code": "import std.math.bigint\nimport std.error\n\ndef modular_demo -> Result[String, ParseError]\n  msg = try BigInt.parse(\"31415926535897932384626433832795\")\n  exp = BigInt.from_i64(65537)\n  mod_n = try BigInt.parse(\"999999999999999999999999999999997\")\n\n  g = msg.gcd(mod_n)\n  cipher = try msg.mod_pow(exp, mod_n)\n  puts \"mcd=#{g.to_s} par=#{cipher.even?}\"\n  Ok(cipher.to_s)\nend"
        },
        {
          "title": "Potencias exactas de 256 bits y división cociente-residuo",
          "caption": "Calcula 2^256 - 1 de forma exacta y lo descompone en cociente y residuo módulo 10^18 usando div_rem.",
          "code": "import std.math.bigint\nimport std.error\n\ndef split_u256_max -> Result[Unit, ParseError]\n  two = BigInt.from_i64(2)\n  max_u256 = two.pow(256).sub(BigInt.one)\n  chunk = try BigInt.parse(\"1000000000000000000\")\n\n  dr = try max_u256.div_rem(chunk)\n  reconstructed = dr.quot.mul(chunk).add(dr.rem)\n  puts \"2^256-1=#{max_u256.to_s}\"\n  puts \"ida_y_vuelta_exacta=#{reconstructed.equals?(max_u256)}\"\n  Ok(Unit)\nend"
        }
      ],
      "snippet": "import std.math.bigint\nimport std.error\n\ndef modular_demo -> Result[String, ParseError]\n  msg = try BigInt.parse(\"31415926535897932384626433832795\")\n  exp = BigInt.from_i64(65537)\n  mod_n = try BigInt.parse(\"999999999999999999999999999999997\")\n\n  g = msg.gcd(mod_n)\n  cipher = try msg.mod_pow(exp, mod_n)\n  puts \"mcd=#{g.to_s} par=#{cipher.even?}\"\n  Ok(cipher.to_s)\nend"
    },
    {
      "name": "std.math.stats",
      "domain": "math",
      "sourceFile": "std/math/stats.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Estadística descriptiva, Welford en línea, regresión OLS, prueba t de Welch, normal y series de tiempo.",
      "summary": "Ofrece estadística en streaming numéricamente estable (`WelfordStats`), resumen de 5 números (`Summary5`), correlaciones de Pearson y Spearman, regresión lineal OLS (`LinearFit`), prueba t de Welch (`WelchTTest`), PDF/CDF normal, normalización, promedios móviles e histogramas.",
      "why": "Las fórmulas ingenuas de varianza en una pasada (`E[X^2] - E[X]^2`) sufren cancelación catastrófica con valores grandes, y los scripts analíticos suelen reimplementar cuantiles, regresiones y ventanas móviles. `std.math.stats` brinda estadística descriptiva, inferencial y temporal estable lista para usar.",
      "when": "Importa `std.math.stats` para métricas de observabilidad, evaluación de experimentos A/B (`t_test_welch`), preprocesamiento de características (`z_scores`, `min_max_scale`) o suavizado de telemetría (`moving_avg`, `ema`). Para descomposiciones matriciales, normas vectoriales o FFT usa `std.math.linalg`.",
      "how": "`WelfordStats` actualiza `count`, `mean` y `m2` en memoria O(1) sin cancelación catastrófica. Los cuantiles ordenan una copia mediante `std.col.algo.sort!`, `moving_avg` usa suma deslizante O(N), y 3 kernels verificados formalmente (`histogram_bucket`, `moving_avg_len`, `percentile_rank`) garantizan índices seguros de cubetas y ventanas.",
      "types": [
        "WelfordStats",
        "Summary5",
        "LinearFit",
        "WelchTTest"
      ],
      "functions": [
        "histogram_bucket",
        "moving_avg_len",
        "percentile_rank",
        "mean",
        "variance",
        "sample_variance",
        "stddev",
        "sample_stddev",
        "quantile",
        "median",
        "iqr",
        "summary",
        "covariance",
        "pearson_corr",
        "linear_regression",
        "z_scores",
        "min_max_scale",
        "moving_avg",
        "ema",
        "histogram",
        "weighted_mean",
        "skewness",
        "kurtosis",
        "spearman_corr",
        "normal_pdf",
        "normal_cdf",
        "t_test_welch"
      ],
      "typeDocs": {
        "WelfordStats": "Acumulador en línea de una sola pasada (`count`, `mean`, `m2`) que implementa el algoritmo estable de Welford.",
        "Summary5": "Registro de resumen estadístico completo (`count`, `min`, `q1`, `median`, `q3`, `max`, `mean`, `stddev`).",
        "LinearFit": "Resultado de regresión lineal por mínimos cuadrados ordinarios (`slope`, `intercept`, `r2`) con método `predict(x)`.",
        "WelchTTest": "Resultado de la prueba t de Welch para dos muestras con varianzas desiguales (`t_stat`, grados de libertad `df` y `mean_diff`)."
      },
      "fnDocs": {
        "histogram_bucket": "Kernel verificado formalmente que mapea una posición escalada a un índice válido en `0...num_buckets`.",
        "moving_avg_len": "Kernel verificado formalmente que devuelve la longitud exacta de salida de una media móvil.",
        "percentile_rank": "Kernel verificado formalmente que calcula el índice de rango acotado para el percentil `p` sobre `n` datos.",
        "WelfordStats.empty": "Inicializa un acumulador `WelfordStats` vacío con `count == 0`.",
        "WelfordStats#push!": "Incorpora una nueva muestra `x` en tiempo O(1) actualizando `mean` y `m2` de forma estable.",
        "WelfordStats#variance": "Devuelve la varianza poblacional `m2 / count`.",
        "WelfordStats#sample_variance": "Devuelve la varianza muestral con corrección de Bessel `m2 / (count - 1)`.",
        "WelfordStats#stddev": "Devuelve la desviación estándar poblacional.",
        "WelfordStats#sample_stddev": "Devuelve la desviación estándar muestral insesgada.",
        "mean": "Calcula la media aritmética de `xs`.",
        "variance": "Calcula la varianza poblacional de `xs`.",
        "sample_variance": "Calcula la varianza muestral con corrección de Bessel de `xs`.",
        "stddev": "Calcula la desviación estándar poblacional de `xs`.",
        "sample_stddev": "Calcula la desviación estándar muestral de `xs`.",
        "quantile": "Calcula el cuantil interpolado `q` en `[0.0, 1.0]` de `xs`.",
        "median": "Calcula el percentil 50 (mediana) de `xs`.",
        "iqr": "Calcula el rango intercuartílico `Q3 - Q1` de `xs`.",
        "summary": "Calcula el perfil completo `Summary5` (`min`, `q1`, `median`, `q3`, `max`, `mean`, `stddev`).",
        "pearson_corr": "Calcula el coeficiente de correlación lineal de Pearson `r` en `[-1, 1]`.",
        "spearman_corr": "Calcula el coeficiente de correlación por rangos de Spearman entre `xs` y `ys`.",
        "linear_regression": "Ajusta una recta por mínimos cuadrados `y = slope * x + intercept` y calcula `r2`.",
        "LinearFit#predict": "Evalúa la recta de regresión ajustada en `x`.",
        "z_scores": "Estandariza `xs` a media cero y desviación estándar unitaria.",
        "min_max_scale": "Reescala `xs` linealmente al intervalo `[0.0, 1.0]`.",
        "moving_avg": "Calcula una media móvil simple O(N) con ventana deslizante de tamaño `window`.",
        "ema": "Calcula una media móvil exponencial con factor de suavizado `alpha` en `(0, 1]`.",
        "histogram": "Agrupa `xs` en `num_buckets` intervalos de igual ancho sobre `[min(xs), max(xs)]`.",
        "normal_pdf": "Evalúa la función de densidad normal `N(mu, sd^2)` en `x`.",
        "normal_cdf": "Evalúa la función de distribución acumulada normal `P(X <= x)`.",
        "t_test_welch": "Ejecuta la prueba t de Welch de dos muestras devolviendo `WelchTTest`."
      },
      "examples": [
        {
          "title": "Telemetría de latencias en streaming y perfil de distribución",
          "caption": "Registra muestras en línea con WelfordStats, calcula el resumen de 5 números e IQR para detectar atípicos y genera un histograma de 4 cubetas.",
          "code": "import std.math.stats\n\ndef analyze_latencies(ms_samples: Array[Float64])\n  stream = WelfordStats.empty\n  for x in ms_samples\n    stream.push!(x)\n  end\n\n  s5 = stats.summary(ms_samples)\n  spread = stats.iqr(ms_samples)\n  p95 = stats.quantile(ms_samples, 0.95)\n  bins = stats.histogram(ms_samples, 4)\n\n  puts \"n=#{stream.count} media=#{stream.mean} sd=#{stream.sample_stddev}\"\n  puts \"mediana=#{s5.median} p95=#{p95} iqr=#{spread} cubetas=#{bins.size}\"\nend"
        },
        {
          "title": "Significancia de prueba A/B y pronóstico por regresión",
          "caption": "Compara grupos control y tratamiento con la prueba t de Welch, ajusta una tendencia OLS para predecir el día siguiente y suaviza con EMA.",
          "code": "import std.math.stats\n\ndef evaluate_experiment\n  control   = [12.1, 11.8, 12.5, 11.9, 12.2, 12.0]\n  treatment = [13.4, 13.9, 13.1, 13.6, 13.8, 13.5]\n  tt = stats.t_test_welch(treatment, control)\n\n  days   = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]\n  fit    = stats.linear_regression(days, treatment)\n  rho    = stats.spearman_corr(days, treatment)\n  smooth = stats.ema(treatment, 0.4)\n\n  puts \"welch_t=#{tt.t_stat} df=#{tt.df} dif=#{tt.mean_diff}\"\n  puts \"pred_dia7=#{fit.predict(7.0)} r2=#{fit.r2} spearman=#{rho} ema_ult=#{smooth[5]}\"\nend"
        }
      ],
      "snippet": "import std.math.stats\n\ndef analyze_latencies(ms_samples: Array[Float64])\n  stream = WelfordStats.empty\n  for x in ms_samples\n    stream.push!(x)\n  end\n\n  s5 = stats.summary(ms_samples)\n  spread = stats.iqr(ms_samples)\n  p95 = stats.quantile(ms_samples, 0.95)\n  bins = stats.histogram(ms_samples, 4)\n\n  puts \"n=#{stream.count} media=#{stream.mean} sd=#{stream.sample_stddev}\"\n  puts \"mediana=#{s5.median} p95=#{p95} iqr=#{spread} cubetas=#{bins.size}\"\nend"
    },
    {
      "name": "std.math.linalg",
      "domain": "math",
      "sourceFile": "std/math/linalg.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Álgebra lineal acelerada con SIMD, descomposiciones matriciales (LU, QR, Cholesky) y FFT Radix-2.",
      "summary": "Provee cálculo vectorial `Float64` acelerado con SIMD LLVM `f64x4` FMA (`dot`, `matmul`), resolución de sistemas y descomposiciones densas sobre `Matrix` (`lu_solve`, `det`, `inverse`, `qr_decomp`, `cholesky`), activaciones (`softmax`, `sigmoid`, `relu`) y `fft`/`ifft` Radix-2.",
      "why": "La computación científica, robótica, búsqueda de embeddings y procesamiento de señales requieren productos punto rápidos, factorizaciones matriciales y transformadas de Fourier sin depender de librerías externas BLAS/LAPACK. `std.math.linalg` compila kernels SIMD puros en Demantoid con límites de índice verificados.",
      "when": "Usa `std.math.linalg` para álgebra vectorial/matricial `Float64` en CPU, sistemas lineales `A*x = b`, factorizaciones QR/Cholesky, similitud coseno o FFT/IFFT 1D. Para cargas masivas `Float32` de redes neuronales en GPU usa `std.ml` y `std.gpu`.",
      "how": "Los bucles calientes de `dot` y `matmul` (que transpone `B` previamente para cargas contiguas) usan instrucciones nativas `f64x4.load` + `fma` respaldadas por 4 kernels verificados formalmente (`mat_index`, `mat_transpose_index`, `simd4_limit`, `tile4_end`). Las descomposiciones aplican eliminación gaussiana con pivoteo parcial (`lu_solve`, `det`, `inverse`), Gram-Schmidt modificado (`qr_decomp`) y Cholesky (`cholesky`), mientras `fft`/`ifft` ejecutan mariposas Cooley-Tukey Radix-2 sobre `Array[Complex]`.",
      "types": [
        "Matrix",
        "QrDecomp"
      ],
      "functions": [
        "mat_index",
        "mat_transpose_index",
        "simd4_limit",
        "tile4_end",
        "zeros_vec",
        "dot",
        "l1_norm",
        "l2_norm",
        "normalize",
        "vec_add",
        "vec_sub",
        "vec_scale",
        "cosine_sim",
        "euclidean_dist",
        "argmax",
        "argmin",
        "sigmoid",
        "relu",
        "softmax",
        "matmul",
        "matvec",
        "trace",
        "det_2x2",
        "det_3x3",
        "solve_2x2",
        "lu_solve",
        "det",
        "inverse",
        "qr_decomp",
        "cholesky",
        "fft",
        "ifft"
      ],
      "typeDocs": {
        "Matrix": "Matriz densa `Float64` por filas (`rows`, `cols`, arreglo plano `data: Array[Float64]`) con aritmética, transpuesta, traza, norma de Frobenius y `matmul` SIMD.",
        "QrDecomp": "Registro de factorización QR delgada (`q: Matrix`, `r: Matrix`) devuelto por `qr_decomp` tal que `A = Q * R`."
      },
      "fnDocs": {
        "mat_index": "Índice por filas verificado formalmente `r * cols + c` con límites estrictos de dimensión.",
        "mat_transpose_index": "Índice transpuesto verificado formalmente `c * rows + r`.",
        "simd4_limit": "Mayor múltiplo de 4 `<= n` verificado formalmente para bucles vectoriales SIMD de 4 carriles.",
        "tile4_end": "Límite superior verificado formalmente de un bloque SIMD de 4 elementos dentro de `[0, n)`.",
        "dot": "Producto punto `f64x4` SIMD FMA de 4 carriles sobre dos `Array[Float64]`.",
        "l2_norm": "Calcula la norma euclidiana L2 `sqrt(dot(a, a))`.",
        "normalize": "Devuelve una copia unitaria del vector `a` (o ceros si su norma es 0).",
        "cosine_sim": "Calcula la similitud coseno `dot(a, b) / (||a|| * ||b||)` para búsqueda de embeddings.",
        "euclidean_dist": "Calcula la distancia euclidiana `||a - b||_2` entre dos vectores.",
        "argmax": "Devuelve el índice del elemento máximo en `a`.",
        "softmax": "Calcula probabilidades softmax numéricamente estables sobre `Array[Float64]`.",
        "Matrix.zeros": "Construye una `Matrix` de dimensiones `rows x cols` rellena de ceros.",
        "Matrix.identity": "Construye una `Matrix` identidad `n x n`.",
        "Matrix.from_rows": "Construye una `Matrix` desde filas anidadas, devolviendo `ParseError` si las filas tienen longitudes desiguales.",
        "Matrix#transpose": "Devuelve la matriz transpuesta de dimensiones `cols x rows`.",
        "Matrix#matmul": "Multiplica `self * other` usando `B` transpuesta y SIMD `f64x4` FMA de 4 carriles.",
        "Matrix#matvec": "Multiplica `self` por el vector columna `v`, devolviendo `Result[Array[Float64], ParseError]`.",
        "lu_solve": "Resuelve `A * x = b` mediante eliminación gaussiana con pivoteo parcial.",
        "det": "Calcula el determinante general `N x N` mediante eliminación LU con pivoteo parcial.",
        "inverse": "Calcula la inversa general `N x N` mediante Gauss-Jordan con pivoteo parcial.",
        "qr_decomp": "Calcula la descomposición QR delgada (`A = Q * R`) vía Gram-Schmidt modificado para `m >= n`.",
        "cholesky": "Calcula el factor triangular inferior de Cholesky `L` (`A = L * L^T`) para matrices simétricas definidas positivas.",
        "fft": "Calcula la Transformada Rápida de Fourier Radix-2 sobre un `Array[Complex]` de longitud potencia de dos.",
        "ifft": "Calcula la Transformada Inversa Rápida de Fourier Radix-2 sobre `Array[Complex]`."
      },
      "examples": [
        {
          "title": "Resolver sistemas lineales y factorizar matrices",
          "caption": "Construye una matriz simétrica definida positiva, resuelve A*x = b con pivoteo parcial LU, verifica el residuo con matvec y calcula Cholesky y QR.",
          "code": "import std.math.linalg\nimport std.error\n\ndef solve_and_factor -> Result[Unit, ParseError]\n  a = try Matrix.from_rows([\n    [4.0, 2.0, 0.0],\n    [2.0, 5.0, 1.0],\n    [0.0, 1.0, 3.0]\n  ])\n  b = [8.0, 15.0, 11.0]\n\n  x    = try linalg.lu_solve(a, b)\n  chol = try linalg.cholesky(a)\n  qr   = try linalg.qr_decomp(a)\n  ax   = try a.matvec(x)\n\n  err = linalg.euclidean_dist(ax, b)\n  puts \"det=#{linalg.det(a)} residuo=#{err}\"\n  puts \"L00=#{chol.get(0, 0)} Q00=#{qr.q.get(0, 0)} R00=#{qr.r.get(0, 0)}\"\n  Ok(Unit)\nend"
        },
        {
          "title": "Búsqueda SIMD de embeddings e ida y vuelta FFT Radix-2",
          "caption": "Puntúa embeddings consulta-documento con cosine_sim SIMD y softmax, y transforma una señal Complex de 4 puntos mediante fft e ifft.",
          "code": "import std.math\nimport std.math.linalg\n\ndef embeddings_and_fft\n  query = linalg.normalize([0.9, 0.2, 0.1, 0.4])\n  doc_a = linalg.normalize([0.85, 0.25, 0.05, 0.45])\n  doc_b = linalg.normalize([0.1, 0.9, 0.3, 0.0])\n\n  scores = [linalg.cosine_sim(query, doc_a), linalg.cosine_sim(query, doc_b)]\n  probs  = linalg.softmax(scores)\n  best   = linalg.argmax(probs)\n\n  sig = [\n    Complex.new(re: 1.0, im: 0.0),\n    Complex.new(re: 0.0, im: 0.0),\n    Complex.new(re: -1.0, im: 0.0),\n    Complex.new(re: 0.0, im: 0.0)\n  ]\n  spec = linalg.fft(sig)\n  back = linalg.ifft(spec)\n  puts \"mejor_doc=#{best} prob=#{probs[best]} pico_fft=#{spec[1].norm} vuelta0=#{back[0].re}\"\nend"
        }
      ],
      "snippet": "import std.math.linalg\nimport std.error\n\ndef solve_and_factor -> Result[Unit, ParseError]\n  a = try Matrix.from_rows([\n    [4.0, 2.0, 0.0],\n    [2.0, 5.0, 1.0],\n    [0.0, 1.0, 3.0]\n  ])\n  b = [8.0, 15.0, 11.0]\n\n  x    = try linalg.lu_solve(a, b)\n  chol = try linalg.cholesky(a)\n  qr   = try linalg.qr_decomp(a)\n  ax   = try a.matvec(x)\n\n  err = linalg.euclidean_dist(ax, b)\n  puts \"det=#{linalg.det(a)} residuo=#{err}\"\n  puts \"L00=#{chol.get(0, 0)} Q00=#{qr.q.get(0, 0)} R00=#{qr.r.get(0, 0)}\"\n  Ok(Unit)\nend"
    },
    {
      "name": "std.gpu",
      "domain": "gpu",
      "sourceFile": "std/gpu.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Runtime GPU agnóstico de fabricante, buffers VRAM RAII, grillas verificadas y códecs OCP FP8/FP4x2.",
      "summary": "Expone el runtime GPU independiente de fabricante de Demantoid (`available?`, `device_name`, `backend_name`, `has_capability?`, `sync!`), buffers de dispositivo RAII (`GpuBufF32`, `GpuBufI32` con `impl Drop`), dimensionamiento verificado de grilla 1D (`grid_1d_for_256`) y utilidades OCP FP8 (`Float8E4M3`, `Float8E5M2`) y FP4 empaquetado (`Float4x2`).",
      "why": "Los stacks GPU tradicionales atan el código fuente a un único fabricante (CUDA vs HIP vs SYCL/OneAPI) y filtran VRAM en retornos tempranos. `std.gpu` brinda una sola API portátil orientada a capacidades con gestión RAII de memoria y respaldo automático en CPU cuando no hay driver GPU.",
      "when": "Importa `std.gpu` cuando escribas kernels personalizados `verified gpu kernel def`, gestiones buffers persistentes en dispositivo entre múltiples lanzamientos (`GpuBufF32`, `GpuBufI32`), consultes capacidades de hardware o empaquetes pesos FP8/FP4. Si solo necesitas activaciones de LLM, `matmul` o `adamw_step!`, importa `std.ml` directamente.",
      "how": "En compilación, LLVM 23 genera código para NVIDIA PTX, AMD AMDGCN, Intel SPIR-V y un bucle CPU host por cada `gpu kernel def`. En ejecución, el runtime carga dinámicamente `libcuda.so.1`, `libamdhip64.so` o `libze_loader.so.1` vía `dlopen` (sin dependencia en tiempo de enlace) y recurre a CPU si no hay GPU. `GpuBufF32` y `GpuBufI32` liberan VRAM determinísticamente mediante `impl Drop` (`Gpu.free!`) y se pasan directo a `Gpu.launch` como `GpuSlice[T]`.",
      "types": [
        "GpuBufF32",
        "GpuBufI32"
      ],
      "functions": [
        "grid_1d_for_256",
        "grid_1d",
        "available?",
        "device_count",
        "device_name",
        "backend_name",
        "vram_bytes",
        "subgroup_size",
        "capability_mask",
        "has_capability?",
        "sync!",
        "to_fp8_e4m3",
        "from_fp8_e4m3",
        "to_fp8_e5m2",
        "from_fp8_e5m2",
        "to_fp4",
        "from_fp4",
        "pack_fp4x2",
        "unpack_fp4x2_lo",
        "unpack_fp4x2_hi"
      ],
      "typeDocs": {
        "GpuBufF32": "Buffer RAII en memoria de dispositivo para `Float32` (`impl Drop` invoca `Gpu.free!`) utilizable directamente en `Gpu.launch` para `GpuSlice[Float32]`.",
        "GpuBufI32": "Buffer RAII en memoria de dispositivo para `Int32` (`impl Drop` invoca `Gpu.free!`) utilizable directamente en `Gpu.launch` para `GpuSlice[Int32]`."
      },
      "fnDocs": {
        "grid_1d_for_256": "Cálculo verificado formalmente de grilla 1D que garantiza `res >= 1` y `res * 256 >= total_threads` sin desbordamiento.",
        "grid_1d": "Calcula el número de bloques 1D por exceso para cualquier `total_threads` y `block_size`.",
        "available?": "Devuelve `true` si se detectó un backend GPU de hardware en tiempo de ejecución.",
        "device_count": "Devuelve la cantidad de dispositivos GPU visibles (o `0` en modo respaldo CPU).",
        "device_name": "Devuelve el nombre legible del dispositivo GPU activo (o etiqueta de respaldo CPU).",
        "backend_name": "Devuelve el identificador del backend activo (p. ej. CUDA, ROCm, Level Zero o CPU).",
        "vram_bytes": "Devuelve la capacidad total de VRAM del dispositivo en bytes.",
        "subgroup_size": "Devuelve el ancho de warp/wavefront/subgrupo del hardware (p. ej. 32 o 64).",
        "capability_mask": "Devuelve la máscara de bits de capacidades de hardware agnósticas soportadas por el dispositivo.",
        "has_capability?": "Consulta si la GPU activa soporta una capacidad por nombre (como `\"fp8\"` o `\"bf16\"`) sin comprobar fabricantes.",
        "sync!": "Bloquea el hilo host hasta que finalicen todos los kernels GPU lanzados previamente.",
        "GpuBufF32.zeros": "Asigna un buffer de dispositivo `Float32` de `n` elementos inicializado en ceros.",
        "GpuBufF32.from_array": "Asigna un buffer en VRAM y copia un `Array[Float32]` del host al dispositivo (H2D).",
        "GpuBufF32#to_array": "Copia el buffer `Float32` del dispositivo de vuelta a un `Array[Float32]` del host (D2H).",
        "GpuBufF32#zero!": "Rellena el buffer de dispositivo con ceros en sitio mediante `Gpu.memset_zero!`.",
        "GpuBufF32#size": "Devuelve la cantidad de elementos `Float32` almacenados en el buffer.",
        "GpuBufF32#byte_len": "Devuelve el tamaño asignado del buffer en bytes (`size * 4`).",
        "GpuBufI32.zeros": "Asigna un buffer de dispositivo `Int32` de `n` elementos inicializado en ceros.",
        "GpuBufI32.from_array": "Asigna un buffer en VRAM y copia un `Array[Int32]` del host al dispositivo.",
        "GpuBufI32#to_array": "Copia el buffer `Int32` del dispositivo de vuelta a un `Array[Int32]` del host.",
        "to_fp8_e4m3": "Cuantiza un escalar `Float32` a OCP `Float8E4M3`.",
        "from_fp8_e4m3": "Descuantiza un escalar OCP `Float8E4M3` a `Float32`.",
        "to_fp8_e5m2": "Cuantiza un escalar `Float32` a OCP `Float8E5M2` (mayor rango dinámico para gradientes).",
        "from_fp8_e5m2": "Descuantiza un escalar OCP `Float8E5M2` a `Float32`.",
        "pack_fp4x2": "Empaqueta dos valores `Float32` en un único byte `Float4x2` (dos nibbles OCP E2M1).",
        "unpack_fp4x2_lo": "Extrae y descuantiza el nibble FP4 inferior de un byte `Float4x2`.",
        "unpack_fp4x2_hi": "Extrae y descuantiza el nibble FP4 superior de un byte `Float4x2`."
      },
      "examples": [
        {
          "title": "Escribir y lanzar un kernel GPU SAXPY verificado con VRAM RAII",
          "caption": "Declara un kernel SAXPY verificado agnóstico de fabricante con fast_math, sube arreglos a buffers RAII GpuBufF32, lanza en GPU (o CPU) y lee el resultado.",
          "code": "import std.gpu\n\nverified gpu kernel def saxpy_kernel(\n  a: Float32,\n  x: GpuSlice[Float32],\n  mut y: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    y[i] = a * x[i] + y[i]\n  end\nend\n\ndef run_saxpy -> Array[Float32]\n  d_x = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  Gpu.launch(saxpy_kernel, d_x.size, 2.5_f32, d_x, d_y, d_x.size)\n  gpu.sync!\n  puts \"backend=#{gpu.backend_name} dispositivo=#{gpu.device_name} subgrupo=#{gpu.subgroup_size}\"\n  d_y.to_array\nend"
        },
        {
          "title": "Introspección de capacidades, grilla verificada y empaquetado FP8/FP4x2",
          "caption": "Consulta capacidades de la GPU sin nombres de fabricante, calcula una grilla verificada de 256 hilos y prueba los códecs OCP FP8 y FP4x2.",
          "code": "import std.gpu\n\ndef inspect_gpu_and_quant\n  blocks = gpu.grid_1d_for_256(100_000)\n  has_fp8 = gpu.has_capability?(\"fp8\")\n  puts \"gpu=#{gpu.available?} dispositivos=#{gpu.device_count} vram=#{gpu.vram_bytes}\"\n  puts \"bloques_256=#{blocks} fp8_hw=#{has_fp8}\"\n\n  q8 = gpu.to_fp8_e4m3(1.75_f32)\n  r8 = gpu.from_fp8_e4m3(q8)\n  packed = gpu.pack_fp4x2(1.5_f32, -3.0_f32)\n  lo = gpu.unpack_fp4x2_lo(packed)\n  hi = gpu.unpack_fp4x2_hi(packed)\n  puts \"fp8=#{r8} fp4x2=(#{lo}, #{hi})\"\nend"
        }
      ],
      "snippet": "import std.gpu\n\nverified gpu kernel def saxpy_kernel(\n  a: Float32,\n  x: GpuSlice[Float32],\n  mut y: GpuSlice[Float32],\n  n: Int64\n)\n  requires n >= 0 && x.len == n && y.len == n\n  i = gpu.id\n  return if i >= n\n  fast_math do\n    y[i] = a * x[i] + y[i]\n  end\nend\n\ndef run_saxpy -> Array[Float32]\n  d_x = GpuBufF32.from_array([1.0_f32, 2.0_f32, 3.0_f32, 4.0_f32])\n  d_y = GpuBufF32.from_array([10.0_f32, 20.0_f32, 30.0_f32, 40.0_f32])\n  Gpu.launch(saxpy_kernel, d_x.size, 2.5_f32, d_x, d_y, d_x.size)\n  gpu.sync!\n  puts \"backend=#{gpu.backend_name} dispositivo=#{gpu.device_name} subgrupo=#{gpu.subgroup_size}\"\n  d_y.to_array\nend"
    },
    {
      "name": "std.ml",
      "domain": "gpu",
      "sourceFile": "std/ml.dm",
      "noAlloc": false,
      "verified": true,
      "shortDesc": "Primitivas de LLM y tensores listas para usar sobre kernels GPU verificados agnósticos de fabricante.",
      "summary": "Proporciona bloques de alto nivel para ML y LLMs (`silu`, `gelu`, `swiglu`, `geglu`, `softcap`, `matmul`, `rms_norm`, `layer_norm`, `softmax`, `rope_apply!`, `adamw_step!`, cuantización FP8/FP4x2) junto con sus kernels `verified gpu kernel def` y el indexado verificado `gqa_kv_head`.",
      "why": "Implementar inferencia o ajuste fino de transformers modernos suele obligar a elegir entre frameworks gigantes de Python/C++ o escribir kernels CUDA sin verificar a mano. `std.ml` ofrece kernels GPU demostrados matemáticamente y operaciones de una línea sobre `Array[Float32]` / `GpuBufF32` que corren igual en NVIDIA, AMD, Intel o CPU.",
      "when": "Importa `std.ml` al construir motores de inferencia LLM, bloques transformer (estilo LLaMA/Gemma/Mistral con RMSNorm, RoPE, SwiGLU, GQA y softcap), bucles de entrenamiento AdamW en dispositivo o cuantización de pesos FP8/FP4. Usa las funciones de alto nivel para prototipado rápido o lanza los `*_kernel` directo sobre `GpuBufF32` persistentes para evitar copias entre capas.",
      "how": "Nueve kernels elemento a elemento y de optimizador (`silu_kernel`, `gelu_kernel`, `relu_kernel`, `relu2_kernel`, `quick_gelu_kernel`, `swiglu_kernel`, `geglu_kernel`, `softcap_kernel`, `adamw_kernel`) más `gqa_kv_head` están verificados formalmente en límites de memoria (`27/27` teoremas probados por `dm verify`). Los wrappers gestionan `GpuBufF32` temporales RAII automáticamente, mientras `adamw_step!` actualiza parámetros y momentos en sitio en VRAM.",
      "types": [],
      "functions": [
        "gqa_kv_head",
        "silu_kernel",
        "gelu_kernel",
        "relu_kernel",
        "relu2_kernel",
        "quick_gelu_kernel",
        "swiglu_kernel",
        "geglu_kernel",
        "softcap_kernel",
        "matmul_f32_kernel",
        "adamw_kernel",
        "silu",
        "gelu",
        "relu",
        "relu2",
        "quick_gelu",
        "swiglu",
        "geglu",
        "softcap",
        "matmul",
        "rms_norm",
        "layer_norm",
        "softmax",
        "rope_apply!",
        "argmax",
        "adamw_step!",
        "quantize_fp8_e4m3",
        "dequantize_fp8_e4m3",
        "quantize_fp4x2",
        "dequantize_fp4x2"
      ],
      "typeDocs": {},
      "fnDocs": {
        "gqa_kv_head": "Indexado verificado formalmente de Grouped-Query Attention que mapea la cabeza de consulta `q_head` a su cabeza KV en `0...kv_heads`.",
        "silu": "Aplica la activación SiLU / Swish (`x / (1 + exp(-x))`) acelerada en GPU sobre `Array[Float32]`.",
        "gelu": "Aplica la activación GELU aproximada con tanh acelerada en GPU sobre `Array[Float32]`.",
        "relu": "Aplica ReLU (`max(x, 0)`) acelerada en GPU sobre `Array[Float32]`.",
        "relu2": "Aplica ReLU al cuadrado (`max(x, 0)^2`) acelerada en GPU sobre `Array[Float32]`.",
        "quick_gelu": "Aplica QuickGELU (`x / (1 + exp(-1.702 * x))`) acelerada en GPU sobre `Array[Float32]`.",
        "swiglu": "Calcula SwiGLU fusionado en GPU (`silu(gate) * up`) usado en bloques FFN de LLMs modernos.",
        "geglu": "Calcula GeGLU fusionado en GPU (`gelu(gate) * up`) usado en MLPs con compuerta.",
        "softcap": "Aplica acotado suave de logits estilo Gemma en GPU (`cap * tanh(x / cap)`).",
        "matmul": "Calcula multiplicación matricial `Float32` por filas en GPU `(m x k) * (k x n) -> (m x n)`.",
        "rms_norm": "Aplica Root Mean Square Layer Normalization (`x * rsqrt(mean(x^2) + eps) * weight`).",
        "layer_norm": "Aplica Layer Normalization afín centrada por media con `weight` y `bias`.",
        "softmax": "Calcula probabilidades softmax `Float32` estables con desplazamiento por máximo.",
        "rope_apply!": "Aplica Rotary Positional Embeddings (RoPE) en sitio sobre un vector consulta/clave en la posición `pos`.",
        "argmax": "Devuelve el índice del token con mayor probabilidad en un arreglo `Float32` de logits.",
        "adamw_step!": "Ejecuta un paso fusionado y verificado de AdamW en GPU en sitio sobre tensores `GpuBufF32`.",
        "quantize_fp8_e4m3": "Cuantiza un tensor `Array[Float32]` a pesos OCP `Array[Float8E4M3]`.",
        "dequantize_fp8_e4m3": "Descuantiza pesos `Array[Float8E4M3]` de vuelta a `Array[Float32]`.",
        "quantize_fp4x2": "Empaqueta pares de pesos `Float32` en `Array[Float4x2]` de 4 bits (4x menos memoria que FP16).",
        "dequantize_fp4x2": "Desempaqueta `count` valores `Float32` desde un buffer `Array[Float4x2]`.",
        "swiglu_kernel": "Kernel GPU verificado agnóstico de fabricante para SwiGLU fusionado sobre `GpuSlice[Float32]` persistentes.",
        "matmul_f32_kernel": "Kernel GPU agnóstico de fabricante para multiplicación matricial `Float32` acumulada con FMA.",
        "adamw_kernel": "Kernel GPU verificado agnóstico de fabricante que implementa actualizaciones AdamW fusionadas con corrección de sesgo."
      },
      "examples": [
        {
          "title": "Paso de capa Transformer moderna (RMSNorm, RoPE, GQA, SwiGLU y Softcap)",
          "caption": "Encadena mapeo verificado GQA, RMSNorm, rotación RoPE en sitio, matmul GPU, activación fusionada SwiGLU, softcap de logits y decodificación argmax.",
          "code": "import std.ml\n\ndef transformer_step(pos: Int64) -> Int64\n  # Mapea cabeza de consulta 6 en GQA 32Q/8KV (verificado en 0...8)\n  kv_idx = ml.gqa_kv_head(6, 8, 4)\n\n  hidden = ml.rms_norm([1.2_f32, -0.8_f32, 0.5_f32, 2.0_f32], [1.0_f32, 1.0_f32, 1.0_f32, 1.0_f32])\n  mut q_vec = [hidden[0], hidden[1], hidden[2], hidden[3]]\n  ml.rope_apply!(mut q_vec, pos, 4)\n\n  gate = ml.matmul(q_vec, [0.5_f32, -0.2_f32, 0.3_f32, 0.7_f32, 0.1_f32, 0.4_f32, -0.3_f32, 0.6_f32], 1, 2, 4)\n  up   = [1.1_f32, 0.9_f32]\n  ffn  = ml.swiglu(gate, up)\n\n  logits = ml.softcap([ffn[0], ffn[1], 0.4_f32, -0.2_f32], 30.0_f32)\n  probs  = ml.softmax(logits)\n  token  = ml.argmax(probs)\n  puts \"cabeza_kv=#{kv_idx} token=#{token} prob=#{probs[token]}\"\n  token\nend"
        },
        {
          "title": "Paso AdamW fusionado en GPU y cuantización de pesos FP8/FP4x2",
          "caption": "Ejecuta un paso verificado de AdamW directamente sobre buffers GpuBufF32 RAII persistentes en VRAM y cuantiza los pesos actualizados a FP8 y FP4x2.",
          "code": "import std.gpu\nimport std.ml\n\ndef train_step_and_quantize\n  mut param = GpuBufF32.from_array([1.0_f32, -0.5_f32, 2.0_f32, 0.25_f32])\n  grad      = GpuBufF32.from_array([0.1_f32, -0.2_f32, 0.05_f32, 0.3_f32])\n  mut m_buf = GpuBufF32.zeros(4)\n  mut v_buf = GpuBufF32.zeros(4)\n\n  # Actualiza param, m_buf y v_buf en sitio en VRAM con el kernel verificado adamw_kernel\n  ml.adamw_step!(mut param, grad, mut m_buf, mut v_buf, 0.001_f32, 0.9_f32, 0.999_f32, 0.01_f32, 1e-8_f32, 1)\n  updated = param.to_array\n\n  w_fp8 = ml.quantize_fp8_e4m3(updated)\n  w_fp4 = ml.quantize_fp4x2(updated)\n  restored = ml.dequantize_fp4x2(w_fp4, 4)\n  puts \"w0=#{updated[0]} len_fp8=#{w_fp8.len} bytes_fp4=#{w_fp4.len} restaurado0=#{restored[0]}\"\nend"
        }
      ],
      "snippet": "import std.ml\n\ndef transformer_step(pos: Int64) -> Int64\n  # Mapea cabeza de consulta 6 en GQA 32Q/8KV (verificado en 0...8)\n  kv_idx = ml.gqa_kv_head(6, 8, 4)\n\n  hidden = ml.rms_norm([1.2_f32, -0.8_f32, 0.5_f32, 2.0_f32], [1.0_f32, 1.0_f32, 1.0_f32, 1.0_f32])\n  mut q_vec = [hidden[0], hidden[1], hidden[2], hidden[3]]\n  ml.rope_apply!(mut q_vec, pos, 4)\n\n  gate = ml.matmul(q_vec, [0.5_f32, -0.2_f32, 0.3_f32, 0.7_f32, 0.1_f32, 0.4_f32, -0.3_f32, 0.6_f32], 1, 2, 4)\n  up   = [1.1_f32, 0.9_f32]\n  ffn  = ml.swiglu(gate, up)\n\n  logits = ml.softcap([ffn[0], ffn[1], 0.4_f32, -0.2_f32], 30.0_f32)\n  probs  = ml.softmax(logits)\n  token  = ml.argmax(probs)\n  puts \"cabeza_kv=#{kv_idx} token=#{token} prob=#{probs[token]}\"\n  token\nend"
    }
  ]
};
