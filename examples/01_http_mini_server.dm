# Ejemplo 01: Mini Servidor HTTP — Zero-Copy, String/Str/StringBuf, Regiones y Concurrencia
# Demuestra:
# - `view struct` (vista de 2ª clase sobre el buffer crudo, 0 <'a>, 0 copias)
# - `String` (propio, sin pinning) vs `Str` (prestado con coerción automática)
# - `StringBuf` con fusión de interpolación en bucle caliente
# - `Hash[String, V].get(str_view)` sin alocar
# - `region do |arena|` + `task_scope` estructurada + `spawn_detached`
# - Propagación de errores con `try` y `or` (sin chocar con predicados `?`)

module HttpMini

struct Session
  user_id: String
  role: String
end

struct Product
  name: String
  price_cents: UInt64
end

struct HttpResponse
  status: UInt16
  content_type: String
  body: String
end

# Vista de 2ª clase (estilo Swift ~Escapable / C# ref struct):
# Puede contener `Str` y `Bytes` SIN anotaciones <'a>.
# Regla única: vive en el stack/registros y JAMÁS puede guardarse en un `struct` normal ni en un `Array`.
view struct HttpRequest
  method: Str
  path: Str
  auth_token: Str?
  body: Str
end

enum ParseError = EmptyRequest | MalformedLine | MissingHeader

# Parsea un request crudo de hasta varios MB con 0 alocaciones en heap y 0 <'a>.
def parse_request(raw: Str) -> Result[HttpRequest, ParseError]
  head, body = raw.split_once("\r\n\r\n") or return Err(ParseError::MalformedLine)
  lines = head.lines

  first_line = lines.next! or return Err(ParseError::EmptyRequest)
  method, rest = first_line.split_once(' ') or return Err(ParseError::MalformedLine)
  path, _proto = rest.split_once(' ') or return Err(ParseError::MalformedLine)

  token: Str? = nil
  lines.each do |line|
    key, val = line.split_once(':') or next
    if key.trim.eq_ignore_ascii_case?("Authorization")
      token = val.trim.strip_prefix("Bearer ")
      break
    end
  end

  Ok(HttpRequest.new(method: method, path: path, auth_token: token, body: body))
end

# Renderizado HTML en bucle caliente:
# `buf << "<li>..."` fusiona la interpolación directo sobre el buffer (0 Strings temporales).
def render_catalog(user_name: Str, products: Slice[Product]) -> String
  buf = StringBuf.with_capacity(products.size * 64 + 128)
  buf << "<h1>Catálogo de #{Html.escaped(user_name.take_graphemes(32))}</h1><ul>"

  products.each do |p|
    dollars = p.price_cents / 100
    cents   = p.price_cents % 100
    buf << "<li>#{Html.escaped(p.name)} — $#{dollars}.#{cents.pad_left(2, '0')}</li>"
  end

  buf << "</ul>"
  buf.freeze # O(1): transfiere el buffer directo a String sin copiar bytes
end

# Helper reutilizable que aloca memoria temporal en CUALQUIER región que le pase el llamador
def decode_query_params[R](path: Str, using arena: Arena[R]) -> Ref[Array[(Str, Str)], R]
  pairs = arena.alloc(Array[(Str, Str)].new)
  if _, qs = path.split_once('?')
    qs.split('&').each do |pair|
      if k, v = pair.split_once('=')
        pairs.push!((k, v))
      end
    end
  end
  pairs
end

# Handler principal: une parseo zero-copy, lookup sin alocar, arena de request y paralelismo seguro
def handle_connection(
  raw_frame: Str,
  sessions: Hash[String, Session],
  catalog: Slice[Product],
  mut audit_log: Channel[Shared[String]]
) -> Result[HttpResponse, ParseError]
  req = try parse_request(raw_frame)

  # Búsqueda en `Hash[String, Session]` usando un `Str` prestado: 0 alocaciones, sin `.as_str()`
  session = if tok = req.auth_token
    sessions.get(tok)
  else
    nil
  end

  user_label: Str = session&.user_id ?? "Invitado"

  # Región léxica para datos temporales del request (se libera al cerrar `region`)
  region do |arena|
    params = decode_query_params(req.path, using: arena)

    # Concurrencia estructurada: los hilos prestan `req`, `params` y `catalog` SIN clonar nada.
    # El compilador prueba que ambos hilos terminan antes de liberar `arena` y `raw_frame`.
    html, metrics_tag = task_scope do |s|
      t_html = s.spawn { render_catalog(user_label, catalog) }
      t_meta = s.spawn { "path=#{req.path} params=#{params.size}" }
      (t_html.join, t_meta.join)
    end

    # Si queremos guardar un dato que sobreviva a `raw_frame` (ej. telemetría en segundo plano),
    # `.to_string` copia SOLO los pocos bytes necesarios y libera los posibles 50 MB de `raw_frame`.
    log_entry = Shared.new("#{req.method} #{metrics_tag} user=#{user_label}")
    spawn_detached(take log_entry) do |msg|
      audit_log.send!(msg)
    end

    Ok(HttpResponse.new(
      status: 200,
      content_type: "text/html; charset=utf-8", # Literal `.rodata`: 0 alocaciones!
      body: take html
    ))
  end
end
