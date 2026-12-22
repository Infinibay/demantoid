# Demantoid Standard Library — HTTP/1.1 (Verified Status, Multi-Headers, Chunked Framing, Smuggling Guard, Form/Multipart/Auth, Real HttpClient & HttpServer/HttpRouter)

module StdHttp

import std.net
import std.url
import std.encoding

# ============================================================
# Verified HTTP Status & Header Byte Predicates (Lean 4)
# ============================================================

pub verified total def http_status_class(code: Int64) -> res: Int64
  requires code >= 100 && code <= 599
  ensures  res >= 1 && res <= 5

  code / 100
end

pub verified total def http_status_info?(code: Int64) -> res: Bool
  ensures res == (code >= 100 && code <= 199)

  code >= 100 && code <= 199
end

pub verified total def http_status_ok?(code: Int64) -> res: Bool
  ensures res == (code >= 200 && code <= 299)

  code >= 200 && code <= 299
end

pub verified total def http_status_redirect?(code: Int64) -> res: Bool
  ensures res == (code >= 300 && code <= 399)

  code >= 300 && code <= 399
end

pub verified total def http_status_client_error?(code: Int64) -> res: Bool
  ensures res == (code >= 400 && code <= 499)

  code >= 400 && code <= 499
end

pub verified total def http_status_server_error?(code: Int64) -> res: Bool
  ensures res == (code >= 500 && code <= 599)

  code >= 500 && code <= 599
end

pub verified total def http_valid_header_byte?(b: UInt8) -> res: Bool
  ensures res == (b != 0_u8 && b != 10_u8 && b != 13_u8)

  b != 0_u8 && b != 10_u8 && b != 13_u8
end

# ============================================================
# Status Reason Phrases & MIME Types (Zero-Alloc Str)
# ============================================================

pub def http_status_text(code: Int64) -> Str
  if code == 100
    "Continue"
  elsif code == 101
    "Switching Protocols"
  elsif code == 200
    "OK"
  elsif code == 201
    "Created"
  elsif code == 202
    "Accepted"
  elsif code == 204
    "No Content"
  elsif code == 206
    "Partial Content"
  elsif code == 301
    "Moved Permanently"
  elsif code == 302
    "Found"
  elsif code == 303
    "See Other"
  elsif code == 304
    "Not Modified"
  elsif code == 307
    "Temporary Redirect"
  elsif code == 308
    "Permanent Redirect"
  elsif code == 400
    "Bad Request"
  elsif code == 401
    "Unauthorized"
  elsif code == 403
    "Forbidden"
  elsif code == 404
    "Not Found"
  elsif code == 405
    "Method Not Allowed"
  elsif code == 408
    "Request Timeout"
  elsif code == 409
    "Conflict"
  elsif code == 410
    "Gone"
  elsif code == 413
    "Payload Too Large"
  elsif code == 415
    "Unsupported Media Type"
  elsif code == 418
    "I'm a Teapot"
  elsif code == 422
    "Unprocessable Entity"
  elsif code == 429
    "Too Many Requests"
  elsif code == 500
    "Internal Server Error"
  elsif code == 501
    "Not Implemented"
  elsif code == 502
    "Bad Gateway"
  elsif code == 503
    "Service Unavailable"
  elsif code == 504
    "Gateway Timeout"
  else
    "Unknown"
  end
end

pub def mime_from_ext(ext: Str) -> Str
  e = ext.trim.strip_prefix(".")
  if e.casecmp?("html") || e.casecmp?("htm")
    "text/html; charset=utf-8"
  elsif e.casecmp?("css")
    "text/css; charset=utf-8"
  elsif e.casecmp?("js") || e.casecmp?("mjs")
    "text/javascript; charset=utf-8"
  elsif e.casecmp?("json")
    "application/json"
  elsif e.casecmp?("xml")
    "application/xml"
  elsif e.casecmp?("txt") || e.casecmp?("log")
    "text/plain; charset=utf-8"
  elsif e.casecmp?("csv")
    "text/csv; charset=utf-8"
  elsif e.casecmp?("md") || e.casecmp?("markdown")
    "text/markdown; charset=utf-8"
  elsif e.casecmp?("svg")
    "image/svg+xml"
  elsif e.casecmp?("png")
    "image/png"
  elsif e.casecmp?("jpg") || e.casecmp?("jpeg")
    "image/jpeg"
  elsif e.casecmp?("gif")
    "image/gif"
  elsif e.casecmp?("webp")
    "image/webp"
  elsif e.casecmp?("ico")
    "image/x-icon"
  elsif e.casecmp?("pdf")
    "application/pdf"
  elsif e.casecmp?("wasm")
    "application/wasm"
  elsif e.casecmp?("zip")
    "application/zip"
  elsif e.casecmp?("gz")
    "application/gzip"
  elsif e.casecmp?("mp3")
    "audio/mpeg"
  elsif e.casecmp?("mp4")
    "video/mp4"
  elsif e.casecmp?("webm")
    "video/webm"
  elsif e.casecmp?("woff2")
    "font/woff2"
  elsif e.casecmp?("woff")
    "font/woff"
  elsif e.casecmp?("ttf")
    "font/ttf"
  elsif e.casecmp?("toml")
    "application/toml"
  elsif e.casecmp?("yaml") || e.casecmp?("yml")
    "application/yaml"
  else
    "application/octet-stream"
  end
end

# ============================================================
# CRLF Injection Guard
# ============================================================

# Rechaza `\r`, `\n` y `\0` para prevenir HTTP Response Splitting / CRLF injection
pub def http_header_safe?(s: Str) -> Bool
  len = s.size.to_int
  i = 0
  while i < len
    return false if !http_valid_header_byte?(s.byte_at(i))
    i += 1
  end
  true
end

pub def http_header_name_safe?(name: Str) -> Bool
  len = name.size.to_int
  return false if len == 0
  i = 0
  while i < len
    b = name.byte_at(i)
    ok = (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8
    return false if !ok
    i += 1
  end
  true
end

# ============================================================
# Zero-Copy HTTP Request Line View Struct
# ============================================================

pub view struct HttpReqLine
  method: Str
  target: Str
  version: Str
end

# Parsea "GET /api/v1/users?page=2 HTTP/1.1\r\n" en un recorrido sin heap allocs
pub def http_parse_req_line(line: Str) -> HttpReqLine
  len = line.size.to_int
  end_i = len
  while end_i > 0 && (line.byte_at(end_i - 1) == 10_u8 || line.byte_at(end_i - 1) == 13_u8 || line.byte_at(end_i - 1) == 32_u8)
    end_i -= 1
  end
  start_i = 0
  while start_i < end_i && line.byte_at(start_i) == 32_u8
    start_i += 1
  end

  i = start_i
  while i < end_i && line.byte_at(i) != 32_u8
    i += 1
  end
  m_end = i

  while i < end_i && line.byte_at(i) == 32_u8
    i += 1
  end
  t_start = i
  while i < end_i && line.byte_at(i) != 32_u8
    i += 1
  end
  t_end = i

  while i < end_i && line.byte_at(i) == 32_u8
    i += 1
  end
  v_start = i

  HttpReqLine.new(
    method: line.slice(start_i, m_end),
    target: line.slice(t_start, t_end),
    version: line.slice(v_start, end_i)
  )
end

# ============================================================
# Case-Insensitive Multi-Value HTTP Headers (CRLF-Safe)
# ============================================================

# Busca un header en un bloque de headers crudos ("Host: a\r\nContent-Type: b\r\n") sin alocar
pub def http_header_get(raw_headers: Str, name: Str) -> Str
  len = raw_headers.size.to_int
  pos = 0
  while pos < len
    rest = raw_headers.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = raw_line.strip_suffix("\r")
    colon = line.index_of(':')
    if colon > 0
      h_name = line.slice(0, colon).trim
      if h_name.casecmp?(name)
        return line.slice(colon + 1, line.size).trim
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

pub struct HttpHeaders
  names: Array[String]
  vals: Array[String]
end

impl HttpHeaders
  pub def new -> HttpHeaders
    HttpHeaders.new(names: Array[String].new, vals: Array[String].new)
  end

  # Reemplaza todas las ocurrencias de `name` por `val` (rechaza silenciosamente CRLF para compatibilidad)
  pub def set!(name: Str, val: Str)
    return if !http_header_safe?(name) || !http_header_safe?(val)
    n = @names.size.to_int
    found = false
    new_names = Array[String].new
    new_vals = Array[String].new
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        if !found
          new_names.push!(@names[i].to_string)
          new_vals.push!(val.to_string)
          found = true
        end
      else
        new_names.push!(@names[i].to_string)
        new_vals.push!(@vals[i].to_string)
      end
      i += 1
    end
    if !found
      new_names.push!(name.to_string)
      new_vals.push!(val.to_string)
    end
    @names.clear!
    @vals.clear!
    j = 0
    while j < new_names.size.to_int
      @names.push!(new_names[j].to_string)
      @vals.push!(new_vals[j].to_string)
      j += 1
    end
  end

  # Versión con validación estricta que devuelve `Result` ante intentos de CRLF injection
  pub def set_checked!(name: Str, val: Str) -> Result[Bool, String]
    if !http_header_name_safe?(name)
      return Err("HTTP invalid or unsafe header name")
    end
    if !http_header_safe?(val)
      return Err("HTTP CRLF/NUL injection rejected in header value")
    end
    n = @names.size.to_int
    found = false
    new_names = Array[String].new
    new_vals = Array[String].new
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        if !found
          new_names.push!(@names[i].to_string)
          new_vals.push!(val.to_string)
          found = true
        end
      else
        new_names.push!(@names[i].to_string)
        new_vals.push!(@vals[i].to_string)
      end
      i += 1
    end
    if !found
      new_names.push!(name.to_string)
      new_vals.push!(val.to_string)
    end
    @names.clear!
    @vals.clear!
    j = 0
    while j < new_names.size.to_int
      @names.push!(new_names[j].to_string)
      @vals.push!(new_vals[j].to_string)
      j += 1
    end
    Ok(true)
  end

  # Agrega un valor sin sobrescribir entradas previas (soporta multi-headers como `Set-Cookie`)
  pub def append!(name: Str, val: Str)
    return if !http_header_safe?(name) || !http_header_safe?(val)
    @names.push!(name.to_string)
    @vals.push!(val.to_string)
  end

  pub def append_checked!(name: Str, val: Str) -> Result[Bool, String]
    if !http_header_name_safe?(name)
      return Err("HTTP invalid or unsafe header name")
    end
    if !http_header_safe?(val)
      return Err("HTTP CRLF/NUL injection rejected in header value")
    end
    @names.push!(name.to_string)
    @vals.push!(val.to_string)
    Ok(true)
  end

  pub def get(name: Str) -> String
    n = @names.size.to_int
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        return @vals[i].to_string
      end
      i += 1
    end
    ""
  end

  pub def get_all(name: Str) -> Array[String]
    out = Array[String].new
    n = @names.size.to_int
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        out.push!(@vals[i].to_string)
      end
      i += 1
    end
    out
  end

  pub def remove!(name: Str) -> Bool
    n = @names.size.to_int
    removed = false
    new_names = Array[String].new
    new_vals = Array[String].new
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        removed = true
      else
        new_names.push!(@names[i].to_string)
        new_vals.push!(@vals[i].to_string)
      end
      i += 1
    end
    @names.clear!
    @vals.clear!
    j = 0
    while j < new_names.size.to_int
      @names.push!(new_names[j].to_string)
      @vals.push!(new_vals[j].to_string)
      j += 1
    end
    removed
  end

  pub def has?(name: Str) -> Bool
    n = @names.size.to_int
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        return true
      end
      i += 1
    end
    false
  end

  pub def size -> Int64
    @names.size.to_int
  end

  pub def clone -> HttpHeaders
    out = HttpHeaders.new
    n = @names.size.to_int
    i = 0
    while i < n
      out.names.push!(@names[i].to_string)
      out.vals.push!(@vals[i].to_string)
      i += 1
    end
    out
  end

  pub def format -> String
    buf = StringBuf.with_capacity(128)
    n = @names.size.to_int
    i = 0
    while i < n
      buf << @names[i]
      buf << ": "
      buf << @vals[i]
      buf << "\r\n"
      i += 1
    end
    buf.freeze
  end
end

# ============================================================
# HTTP Cookies (Zero-Copy Lookup + Set-Cookie Builder)
# ============================================================

pub def http_cookie_get(cookie_hdr: Str, name: Str) -> Str
  len = cookie_hdr.size.to_int
  pos = 0
  while pos < len
    rest = cookie_hdr.slice(pos, len)
    semi = rest.index_of(';')
    pair = (if semi < 0 then rest else rest.slice(0, semi) end).trim
    eq = pair.index_of('=')
    if eq > 0
      k = pair.slice(0, eq).trim
      if k == name
        return pair.slice(eq + 1, pair.size).trim
      end
    end
    break if semi < 0
    pos = pos + semi + 1
  end
  ""
end

pub def http_set_cookie(name: Str, val: Str, path: Str, max_age: Int64, http_only: Bool, secure: Bool) -> String
  buf = StringBuf.with_capacity(name.size + val.size + path.size + 48)
  buf << name
  buf.push_byte!(61_u8)
  buf << val
  if !path.empty?
    buf << "; Path="
    buf << path
  end
  if max_age >= 0
    buf << "; Max-Age=#{max_age}"
  end
  if http_only
    buf << "; HttpOnly"
  end
  if secure
    buf << "; Secure"
  end
  buf.freeze
end

# ============================================================
# Transfer-Encoding: chunked Encoder & Decoder (RFC 9112 §7.1)
# ============================================================

def http_int_to_hex(n: Int64) -> String
  return "0" if n <= 0
  digits = Array[UInt8].new
  v = n
  while v > 0
    d = v % 16
    ch = if d < 10 then (48 + d).to_u8 else (87 + d).to_u8 end
    digits.push!(ch)
    v = v / 16
  end
  buf = StringBuf.with_capacity(digits.size)
  i = digits.size.to_int - 1
  while i >= 0
    buf.push_byte!(digits[i])
    i -= 1
  end
  buf.freeze
end

def http_parse_hex_i64(s: Str) -> Int64
  t = s.trim
  len = t.size.to_int
  return -1 if len == 0 || len > 15
  acc = 0
  i = 0
  while i < len
    b = t.byte_at(i)
    d = if b >= 48_u8 && b <= 57_u8
      (b - 48_u8).to_i64
    elsif b >= 65_u8 && b <= 70_u8
      (b - 55_u8).to_i64
    elsif b >= 97_u8 && b <= 102_u8
      (b - 87_u8).to_i64
    else
      -1
    end
    return -1 if d < 0
    acc = acc * 16 + d
    i += 1
  end
  acc
end

pub def http_chunked_encode_sized(body: Str, chunk_size: Int64) -> String
  len = body.size.to_int
  return "0\r\n\r\n" if len == 0
  step = if chunk_size <= 0 then len else chunk_size end
  buf = StringBuf.with_capacity((len + 32).to_size)
  pos = 0
  while pos < len
    rem = len - pos
    take_n = if rem < step then rem else step end
    buf << http_int_to_hex(take_n)
    buf << "\r\n"
    buf << body.slice(pos, pos + take_n)
    buf << "\r\n"
    pos += take_n
  end
  buf << "0\r\n\r\n"
  buf.freeze
end

pub def http_chunked_encode(body: Str) -> String
  http_chunked_encode_sized(body, body.size.to_int)
end

pub def http_chunked_decode(raw: Str) -> Result[String, String]
  len = raw.size.to_int
  pos = 0
  buf = StringBuf.with_capacity(len.to_size)
  while true
    if pos >= len
      return Err("HTTP chunked body truncated before terminating 0-chunk")
    end
    rest = raw.slice(pos, len)
    crlf = rest.index_of_str("\r\n")
    if crlf < 0
      return Err("HTTP chunked size line missing CRLF")
    end
    size_line = rest.slice(0, crlf)
    semi = size_line.index_of(';')
    hex_part = if semi < 0 then size_line else size_line.slice(0, semi) end
    chunk_len = http_parse_hex_i64(hex_part)
    if chunk_len < 0
      return Err("HTTP invalid chunk size hex")
    end
    pos = pos + crlf + 2
    if chunk_len == 0
      # Consume optional trailer headers until final CRLF (or immediate CRLF)
      if pos + 2 <= len && raw.slice(pos, pos + 2) == "\r\n"
        return Ok(buf.freeze)
      end
      rem = raw.slice(pos, len)
      end_tr = rem.index_of_str("\r\n\r\n")
      if end_tr >= 0 || rem.empty?
        return Ok(buf.freeze)
      end
      return Err("HTTP chunked stream missing final CRLF")
    end
    if pos + chunk_len + 2 > len
      return Err("HTTP chunked payload truncated")
    end
    buf << raw.slice(pos, pos + chunk_len)
    if raw.byte_at(pos + chunk_len) != 13_u8 || raw.byte_at(pos + chunk_len + 1) != 10_u8
      return Err("HTTP chunked payload missing trailing CRLF")
    end
    pos = pos + chunk_len + 2
  end
  Ok(buf.freeze)
end

# ============================================================
# Form, Multipart & Authorization Codecs
# ============================================================

pub def http_form_encode(keys: Array[String], vals: Array[String]) -> String
  n = keys.size.to_int
  nv = vals.size.to_int
  lim = if n < nv then n else nv end
  buf = StringBuf.with_capacity(64)
  i = 0
  while i < lim
    if i > 0
      buf.push_byte!(38_u8)
    end
    buf << url_form_encode(keys[i].as_str)
    buf.push_byte!(61_u8)
    buf << url_form_encode(vals[i].as_str)
    i += 1
  end
  buf.freeze
end

pub def http_form_decode(body: Str) -> Array[(String, String)]
  out = Array[(String, String)].new
  len = body.size.to_int
  pos = 0
  while pos < len
    rest = body.slice(pos, len)
    amp = rest.index_of('&')
    pair = if amp < 0 then rest else rest.slice(0, amp) end
    if !pair.empty?
      eq = pair.index_of('=')
      if eq < 0
        out.push!((url_form_decode(pair), ""))
      else
        k = url_form_decode(pair.slice(0, eq))
        v = url_form_decode(pair.slice(eq + 1, pair.size))
        out.push!((k, v))
      end
    end
    break if amp < 0
    pos = pos + amp + 1
  end
  out
end

pub def http_multipart_content_type(boundary: Str) -> String
  "multipart/form-data; boundary=#{boundary}"
end

pub def http_multipart_build(
    boundary: Str,
    field_names: Array[String],
    field_vals: Array[String],
    file_field: Str,
    file_name: Str,
    file_content_type: Str,
    file_data: Str
  ) -> String
  buf = StringBuf.with_capacity(file_data.size + 256_u64)
  n = field_names.size.to_int
  nv = field_vals.size.to_int
  lim = if n < nv then n else nv end
  i = 0
  while i < lim
    buf << "--#{boundary}\r\n"
    buf << "Content-Disposition: form-data; name=\"#{field_names[i]}\"\r\n\r\n"
    buf << field_vals[i]
    buf << "\r\n"
    i += 1
  end
  if !file_field.empty?
    ct = if file_content_type.empty? then "application/octet-stream" else file_content_type end
    buf << "--#{boundary}\r\n"
    buf << "Content-Disposition: form-data; name=\"#{file_field}\"; filename=\"#{file_name}\"\r\n"
    buf << "Content-Type: #{ct}\r\n\r\n"
    buf << file_data
    buf << "\r\n"
  end
  buf << "--#{boundary}--\r\n"
  buf.freeze
end

pub def http_basic_auth(user: Str, pass: Str) -> String
  creds = "#{user}:#{pass}"
  "Basic #{base64_encode(creds.bytes)}"
end

pub def http_bearer_auth(token: Str) -> String
  "Bearer #{token}"
end

# ============================================================
# HttpRequest & HttpResponse (Full HTTP/1.1 Framing + Smuggling Guard)
# ============================================================

pub struct HttpRequest
  method: String
  path: String
  query: String
  version: String
  headers: HttpHeaders
  body: String
  param_keys: Array[String]
  param_vals: Array[String]
end

impl HttpRequest
  pub def of(method: Str, target: Str, body: Str) -> HttpRequest
    q = target.index_of('?')
    p = if q < 0 then target else target.slice(0, q) end
    qs = if q < 0 then "" else target.slice(q + 1, target.size) end
    HttpRequest.new(
      method: method.to_string,
      path: if p.empty? then "/" else p.to_string end,
      query: qs.to_string,
      version: "HTTP/1.1",
      headers: HttpHeaders.new,
      body: body.to_string,
      param_keys: Array[String].new,
      param_vals: Array[String].new
    )
  end

  pub def target -> String
    if @query.empty?
      @path.to_string
    else
      "#{@path}?#{@query}"
    end
  end

  pub def header(name: Str) -> String
    @headers.get(name)
  end

  pub def headers_all(name: Str) -> Array[String]
    @headers.get_all(name)
  end

  pub def set_header!(name: Str, val: Str)
    @headers.set!(name, val)
  end

  pub def append_header!(name: Str, val: Str)
    @headers.append!(name, val)
  end

  pub def param(name: Str) -> String
    n = @param_keys.size.to_int
    i = 0
    while i < n
      if @param_keys[i].as_str == name
        return @param_vals[i].to_string
      end
      i += 1
    end
    ""
  end

  pub def query_param(name: Str) -> String
    query_get_decoded(@query.as_str, name)
  end

  pub def format -> String
    buf = StringBuf.with_capacity(@body.size + 192_u64)
    buf << @method
    buf << " "
    if @query.empty?
      buf << @path
    else
      buf << @path
      buf << "?"
      buf << @query
    end
    buf << " "
    buf << @version
    buf << "\r\n"
    buf << @headers.format
    if !@headers.has?("Content-Length") && !@headers.has?("Transfer-Encoding") && !@body.empty?
      buf << "Content-Length: #{@body.size.to_int}\r\n"
    end
    buf << "\r\n"
    buf << @body
    buf.freeze
  end
end

pub struct HttpResponse
  status: Int64
  reason: String
  version: String
  headers: HttpHeaders
  body: String
end

impl HttpResponse
  pub def of(status: Int64, body: Str) -> HttpResponse
    HttpResponse.new(
      status: status,
      reason: http_status_text(status).to_string,
      version: "HTTP/1.1",
      headers: HttpHeaders.new,
      body: body.to_string
    )
  end

  pub def text(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "text/plain; charset=utf-8")
    HttpResponse.new(
      status: status,
      reason: http_status_text(status).to_string,
      version: "HTTP/1.1",
      headers: hdrs,
      body: body.to_string
    )
  end

  pub def json(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "application/json")
    HttpResponse.new(
      status: status,
      reason: http_status_text(status).to_string,
      version: "HTTP/1.1",
      headers: hdrs,
      body: body.to_string
    )
  end

  pub def html(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "text/html; charset=utf-8")
    HttpResponse.new(
      status: status,
      reason: http_status_text(status).to_string,
      version: "HTTP/1.1",
      headers: hdrs,
      body: body.to_string
    )
  end

  pub def redirect(location: Str, status: Int64) -> HttpResponse
    code = if http_status_redirect?(status) then status else 302 end
    hdrs = HttpHeaders.new
    hdrs.set!("Location", location)
    HttpResponse.new(
      status: code,
      reason: http_status_text(code).to_string,
      version: "HTTP/1.1",
      headers: hdrs,
      body: ""
    )
  end

  pub def ok? -> Bool
    http_status_ok?(@status)
  end

  pub def header(name: Str) -> String
    @headers.get(name)
  end

  pub def headers_all(name: Str) -> Array[String]
    @headers.get_all(name)
  end

  pub def set_header!(name: Str, val: Str)
    @headers.set!(name, val)
  end

  pub def append_header!(name: Str, val: Str)
    @headers.append!(name, val)
  end

  pub def format -> String
    buf = StringBuf.with_capacity(@body.size + 192_u64)
    buf << @version
    buf << " #{@status} "
    buf << @reason
    buf << "\r\n"
    buf << @headers.format
    if !@headers.has?("Content-Length") && !@headers.has?("Transfer-Encoding")
      buf << "Content-Length: #{@body.size.to_int}\r\n"
    end
    buf << "\r\n"
    buf << @body
    buf.freeze
  end
end

def http_parse_nonneg_dec(s: Str) -> Int64
  t = s.trim
  len = t.size.to_int
  return -1 if len == 0 || len > 15
  acc = 0
  i = 0
  while i < len
    b = t.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  acc
end

def http_parse_header_block(block: Str) -> Result[HttpHeaders, String]
  hdrs = HttpHeaders.new
  len = block.size.to_int
  pos = 0
  count = 0
  while pos < len
    rest = block.slice(pos, len)
    crlf = rest.index_of_str("\r\n")
    line = if crlf < 0 then rest else rest.slice(0, crlf) end
    if !line.empty?
      count += 1
      if count > 128
        return Err("HTTP header count exceeds limit (128)")
      end
      colon = line.index_of(':')
      if colon <= 0
        return Err("HTTP malformed header line (missing ':')")
      end
      hname = line.slice(0, colon)
      hval = line.slice(colon + 1, line.size).trim
      if !http_header_name_safe?(hname)
        return Err("HTTP invalid header name")
      end
      if !http_header_safe?(hval)
        return Err("HTTP unsafe header value")
      end
      hdrs.append!(hname, hval)
    end
    break if crlf < 0
    pos = pos + crlf + 2
  end
  Ok(hdrs)
end

def http_decode_framed_body(hdrs: HttpHeaders, raw_body: Str) -> Result[String, String]
  has_cl = hdrs.has?("Content-Length")
  has_te = hdrs.has?("Transfer-Encoding")
  # RFC 9112 §6.3 Request Smuggling Guard: reject messages with BOTH Content-Length and Transfer-Encoding
  if has_cl && has_te
    return Err("HTTP smuggling guard: both Content-Length and Transfer-Encoding present")
  end
  if has_te
    te = hdrs.get("Transfer-Encoding").as_str.downcase
    if te.as_str.contains?("chunked")
      return http_chunked_decode(raw_body)
    end
    return Err("HTTP unsupported Transfer-Encoding: #{hdrs.get("Transfer-Encoding")}")
  end
  if has_cl
    cls = hdrs.get_all("Content-Length")
    first_cl = http_parse_nonneg_dec(cls[0].as_str)
    if first_cl < 0
      return Err("HTTP invalid Content-Length value")
    end
    i = 1
    while i < cls.size.to_int
      other = http_parse_nonneg_dec(cls[i].as_str)
      if other != first_cl
        return Err("HTTP smuggling guard: conflicting duplicate Content-Length headers")
      end
      i += 1
    end
    if raw_body.size.to_int < first_cl
      return Err("HTTP body shorter than Content-Length (#{raw_body.size.to_int} < #{first_cl})")
    end
    return Ok(raw_body.slice(0, first_cl).to_string)
  end
  Ok(raw_body.to_string)
end

# Parsea una petición HTTP/1.1 completa (request line, headers multi-valor, Content-Length, chunked, guardia smuggling)
pub def http_parse_request(raw: Str) -> Result[HttpRequest, String]
  sep = raw.index_of_str("\r\n\r\n")
  if sep < 0
    return Err("HTTP request missing CRLFCRLF header terminator")
  end
  head = raw.slice(0, sep)
  raw_body = raw.slice(sep + 4, raw.size)
  first_eol = head.index_of_str("\r\n")
  req_line_str = if first_eol < 0 then head else head.slice(0, first_eol) end
  hdr_block = if first_eol < 0 then "" else head.slice(first_eol + 2, head.size) end

  rl = http_parse_req_line(req_line_str)
  if rl.method.empty? || rl.target.empty? || rl.version.empty?
    return Err("HTTP malformed request line")
  end
  if rl.version != "HTTP/1.1" && rl.version != "HTTP/1.0"
    return Err("HTTP unsupported version: #{rl.version}")
  end

  hdrs = try http_parse_header_block(hdr_block)
  body = try http_decode_framed_body(hdrs, raw_body)

  q = rl.target.index_of('?')
  path = if q < 0 then rl.target else rl.target.slice(0, q) end
  qs = if q < 0 then "" else rl.target.slice(q + 1, rl.target.size) end

  Ok(HttpRequest.new(
      method: rl.method.to_string,
      path: path.to_string,
      query: qs.to_string,
      version: rl.version.to_string,
      headers: hdrs,
      body: body,
      param_keys: Array[String].new,
      param_vals: Array[String].new
  ))
end

# Parsea una respuesta HTTP/1.1 completa (status line, headers multi-valor, Content-Length, chunked, guardia smuggling)
pub def http_parse_response(raw: Str) -> Result[HttpResponse, String]
  sep = raw.index_of_str("\r\n\r\n")
  if sep < 0
    return Err("HTTP response missing CRLFCRLF header terminator")
  end
  head = raw.slice(0, sep)
  raw_body = raw.slice(sep + 4, raw.size)
  first_eol = head.index_of_str("\r\n")
  status_line = if first_eol < 0 then head else head.slice(0, first_eol) end
  hdr_block = if first_eol < 0 then "" else head.slice(first_eol + 2, head.size) end

  sp1 = status_line.index_of(' ')
  if sp1 <= 0
    return Err("HTTP malformed status line")
  end
  ver = status_line.slice(0, sp1)
  if !ver.starts_with?("HTTP/")
    return Err("HTTP invalid response version")
  end
  after_ver = status_line.slice(sp1 + 1, status_line.size)
  sp2 = after_ver.index_of(' ')
  code_str = if sp2 < 0 then after_ver else after_ver.slice(0, sp2) end
  reason_str = if sp2 < 0 then "" else after_ver.slice(sp2 + 1, after_ver.size).trim end
  code = http_parse_nonneg_dec(code_str)
  if code < 100 || code > 599
    return Err("HTTP invalid status code: #{code_str}")
  end

  hdrs = try http_parse_header_block(hdr_block)
  body = try http_decode_framed_body(hdrs, raw_body)

  Ok(HttpResponse.new(
      status: code,
      reason: if reason_str.empty? then http_status_text(code).to_string else reason_str.to_string end,
      version: ver.to_string,
      headers: hdrs,
      body: body
  ))
end

# ============================================================
# Real HttpClient over std.net.TcpStream (Timeouts + Redirects)
# ============================================================

def http_request_once(method: Str, url: Str, headers: HttpHeaders, body: Str, timeout_ms: Int64) -> Result[HttpResponse, String]
  if !http_header_name_safe?(method)
    return Err("HTTP invalid method")
  end
  parts = url_parse(url)
  if parts.scheme.casecmp?("https")
    return Err("HTTPS requires a linked TLS backend (see std.tls)")
  end
  if !parts.scheme.empty? && !parts.scheme.casecmp?("http")
    return Err("HTTP unsupported URL scheme: #{parts.scheme}")
  end
  host = url_hostname(url)
  if host.empty?
    return Err("HTTP missing host in URL: #{url}")
  end
  port = url_effective_port(url)
  if port <= 0
    port = 80
  end

  # Strip IPv6 brackets for connect
  connect_host = if host.starts_with?("[") && host.ends_with?("]")
    host.slice(1, host.size.to_int - 1)
  else
    host
  end

  stream = try TcpStream.connect_timeout(connect_host, port, timeout_ms)
  if timeout_ms > 0
    _ = stream.set_timeouts!(timeout_ms, timeout_ms)
  end
  _ = stream.set_nodelay!(true)

  target = if parts.query.empty?
    parts.path.to_string
  else
    "#{parts.path}?#{parts.query}"
  end

  req_hdrs = headers.clone
  if !req_hdrs.has?("Host")
    host_hdr = if port == 80 then host.to_string else "#{host}:#{port}" end
    req_hdrs.set!("Host", host_hdr.as_str)
  end
  if !req_hdrs.has?("Connection")
    req_hdrs.set!("Connection", "close")
  end
  if !req_hdrs.has?("User-Agent")
    req_hdrs.set!("User-Agent", "Demantoid-Http/1.0")
  end

  req = HttpRequest.new(
    method: method.to_string,
    path: parts.path.to_string,
    query: parts.query.to_string,
    version: "HTTP/1.1",
    headers: req_hdrs,
    body: body.to_string,
    param_keys: Array[String].new,
    param_vals: Array[String].new
  )

  raw_req = req.format
  _ = try stream.write_all!(raw_req.as_str)
  raw_resp = try stream.read_all_str!
  stream.close!
  http_parse_response(raw_resp.as_str)
end

pub def http_request_with_redirects(
    method: Str,
    url: Str,
    headers: HttpHeaders,
    body: Str,
    timeout_ms: Int64,
    max_redirects: Int64
  ) -> Result[HttpResponse, String]
  cur_method = method.to_string
  cur_url = url.to_string
  cur_hdrs = headers.clone
  cur_body = body.to_string
  hops = 0

  while true
    resp = try http_request_once(cur_method.as_str, cur_url.as_str, cur_hdrs, cur_body.as_str, timeout_ms)
    is_redir = resp.status == 301 || resp.status == 302 || resp.status == 303 || resp.status == 307 || resp.status == 308
    if is_redir && hops < max_redirects
      loc = resp.header("Location")
      if !loc.empty?
        next_url = url_join(cur_url.as_str, loc.as_str)
        # Strip Authorization header if redirecting across hosts
        if !url_host(next_url.as_str).casecmp?(url_host(cur_url.as_str))
          _ = cur_hdrs.remove!("Authorization")
          _ = cur_hdrs.remove!("Host")
        end
        if resp.status == 303 || ((resp.status == 301 || resp.status == 302) && cur_method.as_str == "POST")
          cur_method = "GET"
          cur_body = ""
          _ = cur_hdrs.remove!("Content-Length")
          _ = cur_hdrs.remove!("Content-Type")
        end
        cur_url = next_url
        hops += 1
        next
      end
    end
    return Ok(resp)
  end
  Err("HTTP redirect loop exceeded")
end

pub def http_request(method: Str, url: Str, headers: HttpHeaders, body: Str, timeout_ms: Int64) -> Result[HttpResponse, String]
  http_request_with_redirects(method, url, headers, body, timeout_ms, 5)
end

pub def http_get(url: Str) -> Result[HttpResponse, String]
  http_request("GET", url, HttpHeaders.new, "", 10000)
end

pub def http_post(url: Str, content_type: Str, body: Str) -> Result[HttpResponse, String]
  hdrs = HttpHeaders.new
  hdrs.set!("Content-Type", content_type)
  http_request("POST", url, hdrs, body, 10000)
end

pub struct HttpClient
  timeout_ms: Int64
  max_redirects: Int64
  default_headers: HttpHeaders
end

impl HttpClient
  pub def new -> HttpClient
    HttpClient.new(timeout_ms: 10000, max_redirects: 5, default_headers: HttpHeaders.new)
  end

  pub def with_timeout!(ms: Int64)
    @timeout_ms = ms
  end

  pub def with_max_redirects!(n: Int64)
    @max_redirects = n
  end

  pub def set_header!(name: Str, val: Str)
    @default_headers.set!(name, val)
  end

  pub def request(method: Str, url: Str, headers: HttpHeaders, body: Str) -> Result[HttpResponse, String]
    merged = @default_headers.clone
    n = headers.names.size.to_int
    i = 0
    while i < n
      merged.append!(headers.names[i].as_str, headers.vals[i].as_str)
      i += 1
    end
    http_request_with_redirects(method, url, merged, body, @timeout_ms, @max_redirects)
  end

  pub def get(url: Str) -> Result[HttpResponse, String]
    http_request_with_redirects("GET", url, @default_headers.clone, "", @timeout_ms, @max_redirects)
  end

  pub def post(url: Str, content_type: Str, body: Str) -> Result[HttpResponse, String]
    merged = @default_headers.clone
    merged.set!("Content-Type", content_type)
    http_request_with_redirects("POST", url, merged, body, @timeout_ms, @max_redirects)
  end
end

# ============================================================
# HttpRouter (Method + Path Params `/users/:id` + Wildcards `*rest`)
# ============================================================

pub struct HttpRouteMatch
  matched: Bool
  handler_id: String
  route_idx: Int64
  param_keys: Array[String]
  param_vals: Array[String]
end

impl HttpRouteMatch
  pub def param(name: Str) -> String
    n = @param_keys.size.to_int
    i = 0
    while i < n
      if @param_keys[i].as_str == name
        return @param_vals[i].to_string
      end
      i += 1
    end
    ""
  end
end

def http_split_path_segs(path: Str) -> Array[String]
  out = Array[String].new
  len = path.size.to_int
  pos = 0
  while pos < len
    while pos < len && path.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= len
    start = pos
    while pos < len && path.byte_at(pos) != 47_u8
      pos += 1
    end
    out.push!(path.slice(start, pos).to_string)
  end
  out
end

def http_match_pattern(pattern: Str, path: Str, mut out_keys: Array[String], mut out_vals: Array[String]) -> Bool
  psegs = http_split_path_segs(pattern)
  tsegs = http_split_path_segs(path)
  pn = psegs.size.to_int
  tn = tsegs.size.to_int
  i = 0
  while i < pn
    ps = psegs[i].as_str
    if ps.starts_with?("*")
      # Wildcard captures remainder of path
      wname = ps.slice(1, ps.size)
      rem = StringBuf.with_capacity(64)
      j = i
      while j < tn
        if j > i
          rem.push_byte!(47_u8)
        end
        rem << tsegs[j]
        j += 1
      end
      out_keys.push!(wname.to_string)
      out_vals.push!(rem.freeze)
      return true
    end
    return false if i >= tn
    ts = tsegs[i].as_str
    if ps.starts_with?(":")
      out_keys.push!(ps.slice(1, ps.size).to_string)
      out_vals.push!(url_percent_decode(ts))
    elsif ps != ts
      return false
    end
    i += 1
  end
  i == tn
end

def http_expand_template(tmpl: Str, keys: Array[String], vals: Array[String]) -> String
  res = tmpl.to_string
  n = keys.size.to_int
  i = 0
  while i < n
    needle = "{{#{keys[i]}}}"
    cur = res.as_str
    idx = cur.index_of_str(needle.as_str)
    if idx >= 0
      buf = StringBuf.with_capacity(cur.size + vals[i].size)
      pos = 0
      nlen = needle.size.to_int
      clen = cur.size.to_int
      while pos < clen
        rem = cur.slice(pos, clen)
        hit = rem.index_of_str(needle.as_str)
        if hit < 0
          buf << rem
          break
        end
        buf << rem.slice(0, hit)
        buf << vals[i]
        pos = pos + hit + nlen
      end
      res = buf.freeze
    end
    i += 1
  end
  res
end

# Built-in route action kinds:
# 0 = handler_id only, 1 = text, 2 = json, 3 = echo, 4 = chunked, 5 = redirect
pub struct HttpRouter
  methods: Array[String]
  patterns: Array[String]
  handler_ids: Array[String]
  action_kinds: Array[Int64]
  action_statuses: Array[Int64]
  action_bodies: Array[String]
end

impl HttpRouter
  pub def new -> HttpRouter
    HttpRouter.new(
      methods: Array[String].new,
      patterns: Array[String].new,
      handler_ids: Array[String].new,
      action_kinds: Array[Int64].new,
      action_statuses: Array[Int64].new,
      action_bodies: Array[String].new
    )
  end

  pub def add!(method: Str, pattern: Str, handler_id: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def get!(pattern: Str, handler_id: Str)
    @methods.push!("GET")
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def post!(pattern: Str, handler_id: Str)
    @methods.push!("POST")
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def put!(pattern: Str, handler_id: Str)
    @methods.push!("PUT")
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def delete!(pattern: Str, handler_id: Str)
    @methods.push!("DELETE")
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def route_text!(method: Str, pattern: Str, status: Int64, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("text")
    @action_kinds.push!(1)
    @action_statuses.push!(status)
    @action_bodies.push!(body_tmpl.to_string)
  end

  pub def route_json!(method: Str, pattern: Str, status: Int64, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("json")
    @action_kinds.push!(2)
    @action_statuses.push!(status)
    @action_bodies.push!(body_tmpl.to_string)
  end

  pub def route_echo!(method: Str, pattern: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("echo")
    @action_kinds.push!(3)
    @action_statuses.push!(200)
    @action_bodies.push!("")
  end

  pub def route_chunked!(method: Str, pattern: Str, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("chunked")
    @action_kinds.push!(4)
    @action_statuses.push!(200)
    @action_bodies.push!(body_tmpl.to_string)
  end

  pub def route_redirect!(method: Str, pattern: Str, status: Int64, location: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("redirect")
    @action_kinds.push!(5)
    @action_statuses.push!(status)
    @action_bodies.push!(location.to_string)
  end

  pub def route(method: Str, path: Str) -> HttpRouteMatch
    n = @methods.size.to_int
    i = 0
    while i < n
      m = @methods[i].as_str
      if m == "*" || m.casecmp?(method)
        pkeys = Array[String].new
        pvals = Array[String].new
        if http_match_pattern(@patterns[i].as_str, path, mut pkeys, mut pvals)
          return HttpRouteMatch.new(
            matched: true,
            handler_id: @handler_ids[i].to_string,
            route_idx: i,
            param_keys: pkeys,
            param_vals: pvals
          )
        end
      end
      i += 1
    end
    HttpRouteMatch.new(
      matched: false,
      handler_id: "",
      route_idx: -1,
      param_keys: Array[String].new,
      param_vals: Array[String].new
    )
  end

  pub def dispatch(req: HttpRequest) -> HttpResponse
    n = @methods.size.to_int
    idx = -1
    h_id = ""
    pkeys = Array[String].new
    pvals = Array[String].new
    i = 0
    while i < n
      m = @methods[i].as_str
      if m == "*" || m.casecmp?(req.method.as_str)
        pkeys.clear!
        pvals.clear!
        if http_match_pattern(@patterns[i].as_str, req.path.as_str, mut pkeys, mut pvals)
          idx = i
          h_id = @handler_ids[i].to_string
          break
        end
      end
      i += 1
    end
    if idx < 0
      return HttpResponse.text(404, "Not Found")
    end
    kind = @action_kinds[idx]
    status = @action_statuses[idx]
    tmpl = @action_bodies[idx].as_str
    if kind == 1
      expanded = http_expand_template(tmpl, pkeys, pvals)
      return HttpResponse.text(status, expanded.as_str)
    elsif kind == 2
      expanded = http_expand_template(tmpl, pkeys, pvals)
      return HttpResponse.json(status, expanded.as_str)
    elsif kind == 3
      res = HttpResponse.text(status, req.body.as_str)
      res.set_header!("X-Echo-Method", req.method.as_str)
      xh = req.header("X-Test-Header")
      if !xh.empty?
        res.set_header!("X-Echo-Header", xh.as_str)
      end
      return res
    elsif kind == 4
      expanded = http_expand_template(tmpl, pkeys, pvals)
      chunked_body = http_chunked_encode_sized(expanded.as_str, 8)
      res = HttpResponse.of(status, chunked_body.as_str)
      res.set_header!("Content-Type", "text/plain; charset=utf-8")
      res.set_header!("Transfer-Encoding", "chunked")
      return res
    elsif kind == 5
      return HttpResponse.redirect(tmpl, status)
    end
    HttpResponse.text(status, h_id.as_str)
  end
end

# ============================================================
# Real HttpServer over std.net.TcpListener (`serve_one!`, `serve_n!`)
# ============================================================

pub struct HttpServer
  listener: TcpListener
  read_timeout_ms: Int64
end

impl Drop for HttpServer
  def drop!
    @listener.close!
  end
end

def http_read_full_request(mut stream: TcpStream) -> Result[String, String]
  sb = StringBuf.with_capacity(1024)
  header_end = -1
  expected_body = -1
  is_chunked = false

  while true
    chunk = try stream.read_str!(4096)
    break if chunk.empty?
    sb << chunk
    cur = sb.as_str

    if header_end < 0
      sep = cur.index_of_str("\r\n\r\n")
      if sep >= 0
        header_end = sep + 4
        hdr_part = cur.slice(0, sep)
        te = http_header_get(hdr_part, "Transfer-Encoding")
        if !te.empty? && te.downcase.as_str.contains?("chunked")
          is_chunked = true
        else
          cl_s = http_header_get(hdr_part, "Content-Length")
          if !cl_s.empty?
            expected_body = http_parse_nonneg_dec(cl_s)
          else
            expected_body = 0
          end
        end
      end
    end

    if header_end >= 0
      body_len = cur.size.to_int - header_end
      if is_chunked
        body_part = cur.slice(header_end, cur.size)
        if body_part.contains?("0\r\n\r\n")
          break
        end
      elsif expected_body >= 0 && body_len >= expected_body
        break
      end
    end
  end
  Ok(sb.freeze)
end

impl HttpServer
  pub def bind(host: Str, port: Int64) -> Result[HttpServer, String]
    ln = try TcpListener.bind(host, port)
    Ok(HttpServer.new(listener: ln, read_timeout_ms: 5000))
  end

  pub def local_port -> Result[Int64, String]
    @listener.local_port
  end

  pub def set_timeout!(ms: Int64)
    @read_timeout_ms = ms
  end

  pub def accept_request! -> Result[(TcpStream, HttpRequest), String]
    stream, _ip, _port = try @listener.accept
    if @read_timeout_ms > 0
      _ = stream.set_timeouts!(@read_timeout_ms, @read_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    raw = try http_read_full_request(mut stream)
    req = try http_parse_request(raw.as_str)
    Ok((stream, req))
  end

  pub def send_response!(mut stream: TcpStream, res: HttpResponse) -> Result[Int64, String]
    wire = res.format
    n = try stream.write_all!(wire.as_str)
    _ = stream.shutdown!(NET_SHUTDOWN_WRITE)
    stream.close!
    Ok(n)
  end

  # Atiende exactamente 1 petición HTTP usando `router` (ideal para tests deterministas!)
  pub def serve_one!(router: HttpRouter) -> Result[Bool, String]
    stream, _ip, _port = try @listener.accept
    if @read_timeout_ms > 0
      _ = stream.set_timeouts!(@read_timeout_ms, @read_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    raw_res = http_read_full_request(mut stream)
    if raw_res.err?
      err_resp = HttpResponse.text(400, "Bad Request")
      _ = stream.write_all!(err_resp.format.as_str)
      stream.close!
      return Err(raw_res.unwrap_err)
    end
    raw = raw_res.unwrap
    req_res = http_parse_request(raw.as_str)
    if req_res.err?
      err_resp = HttpResponse.text(400, "Bad Request: #{req_res.unwrap_err}")
      _ = stream.write_all!(err_resp.format.as_str)
      stream.close!
      return Ok(false)
    end
    req = req_res.unwrap
    resp = router.dispatch(req)
    resp.set_header!("Connection", "close")
    _ = try stream.write_all!(resp.format.as_str)
    _ = stream.shutdown!(NET_SHUTDOWN_WRITE)
    stream.close!
    Ok(true)
  end

  # Atiende exactamente `count` peticiones HTTP secuenciales usando `router`
  pub def serve_n!(router: HttpRouter, count: Int64) -> Result[Int64, String]
    served = 0
    while served < count
      stream, _ip, _port = try @listener.accept
      if @read_timeout_ms > 0
        _ = stream.set_timeouts!(@read_timeout_ms, @read_timeout_ms)
      end
      _ = stream.set_nodelay!(true)
      raw_res = http_read_full_request(mut stream)
      if raw_res.err?
        err_resp = HttpResponse.text(400, "Bad Request")
        _ = stream.write_all!(err_resp.format.as_str)
        stream.close!
        return Err(raw_res.unwrap_err)
      end
      raw = raw_res.unwrap
      req_res = http_parse_request(raw.as_str)
      if req_res.err?
        err_resp = HttpResponse.text(400, "Bad Request: #{req_res.unwrap_err}")
        _ = stream.write_all!(err_resp.format.as_str)
        stream.close!
      else
        req = req_res.unwrap
        resp = router.dispatch(req)
        resp.set_header!("Connection", "close")
        _ = try stream.write_all!(resp.format.as_str)
        _ = stream.shutdown!(NET_SHUTDOWN_WRITE)
        stream.close!
      end
      served += 1
    end
    Ok(served)
  end

  pub def close!
    @listener.close!
  end
end
