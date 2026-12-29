# Example 01: Mini HTTP Server — Zero-Copy, String/StrView, Regions & Concurrency
# Demonstrates:
# - `view struct` (2nd-class view over the raw buffer, 0 <'a>, 0 copies)
# - `String` (owned, COW-mutable under `mut`) vs `StrView` (borrowed with automatic coercion)
# - `mut String` with fused interpolation in a hot loop
# - `Hash[String, V].get(str_view)` without allocating
# - `region do |arena|` + structured `task_scope` + `spawn_detached`
# - Error propagation with `try` and `or` (without clashing with `?` predicates)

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

# 2nd-class view (Swift ~Escapable / C# ref struct style):
# Can hold `StrView` and `Bytes` WITHOUT <'a> annotations.
# Single rule: lives on the stack/registers and can NEVER be stored in a normal `struct` or `Array`.
view struct HttpRequest
  method: StrView
  path: StrView
  auth_token: StrView?
  body: StrView
end

enum ParseError = EmptyRequest | MalformedLine | MissingHeader

# Parses a raw request up to several MB with 0 heap allocations and 0 <'a>.
def parse_request(raw: StrView) -> Result[HttpRequest, ParseError]
  head, body = raw.split_once("\r\n\r\n") or return Err(ParseError::MalformedLine)
  lines = head.lines

  first_line = lines.next! or return Err(ParseError::EmptyRequest)
  method, rest = first_line.split_once(' ') or return Err(ParseError::MalformedLine)
  path, _proto = rest.split_once(' ') or return Err(ParseError::MalformedLine)

  token: StrView? = nil
  lines.each do |line|
    key, val = line.split_once(':') or next
    if key.trim.eq_ignore_ascii_case?("Authorization")
      token = val.trim.strip_prefix("Bearer ")
      break
    end
  end

  Ok(HttpRequest.new(method: method, path: path, auth_token: token, body: body))
end

# HTML rendering in a hot loop:
# `buf << "<li>..."` fuses interpolation directly into the buffer (0 temporary Strings).
def render_catalog(user_name: StrView, products: Slice[Product]) -> String
  mut buf = String.with_capacity(products.size * 64 + 128)
  buf << "<h1>Catalog for #{Html.escaped(user_name.take_chars(32))}</h1><ul>"

  products.each do |p|
    dollars = p.price_cents / 100
    cents   = p.price_cents % 100
    cents_str = if cents < 10 then "0#{cents}" else "#{cents}" end
    buf << "<li>#{Html.escaped(p.name)} — $#{dollars}.#{cents_str}</li>"
  end

  buf << "</ul>"
  buf
end

# Reusable helper that allocates temporary memory in ANY region passed by the caller
def decode_query_params[R](path: StrView, using arena: Arena[R]) -> Ref[Array[(StrView, StrView)], R]
  pairs = arena.alloc(Array[(StrView, StrView)].new)
  if _, qs = path.split_once('?')
    qs.split('&').each do |pair|
      if k, v = pair.split_once('=')
        pairs.push!((k, v))
      end
    end
  end
  pairs
end

# Main handler: combines zero-copy parsing, allocation-free lookup, request arena, and safe parallelism
def handle_connection(
  raw_frame: StrView,
  sessions: Hash[String, Session],
  catalog: Slice[Product],
  mut audit_log: Channel[Shared[String]]
) -> Result[HttpResponse, ParseError]
  req = try parse_request(raw_frame)

  # Lookup in `Hash[String, Session]` using a borrowed `StrView`: 0 allocations, no `.as_str()`
  session = if tok = req.auth_token
    sessions.get(tok)
  else
    nil
  end

  user_label: StrView = session&.user_id ?? "Guest"

  # Lexical region for temporary request data (freed when `region` exits)
  region do |arena|
    params = decode_query_params(req.path, using: arena)

    # Structured concurrency: threads borrow `req`, `params`, and `catalog` WITHOUT cloning anything.
    # The compiler proves both threads finish before `arena` and `raw_frame` are freed.
    html, metrics_tag = task_scope do |s|
      t_html = s.spawn { render_catalog(user_label, catalog) }
      t_meta = s.spawn { "path=#{req.path} params=#{params.size}" }
      (t_html.join, t_meta.join)
    end

    # If we want to keep data that outlives `raw_frame` (e.g., background telemetry),
    # `.to_string` copies ONLY the few needed bytes and releases the potentially 50 MB `raw_frame`.
    log_entry = Shared.new("#{req.method} #{metrics_tag} user=#{user_label}")
    spawn_detached(take log_entry) do |msg|
      audit_log.send!(msg)
    end

    Ok(HttpResponse.new(
      status: 200,
      content_type: "text/html; charset=utf-8", # `.rodata` literal: 0 allocations!
      body: take html
    ))
  end
end
