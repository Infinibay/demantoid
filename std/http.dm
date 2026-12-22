# Demantoid Standard Library — HTTP (Verified Status, MIME, Zero-Copy ReqLine, Headers & Cookies)

module StdHttp

# ============================================================
# Verified HTTP Status Classifiers (Lean 4)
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
  # Recortar \r y \n al final
  end_i = len
  while end_i > 0 && (line.byte_at(end_i - 1) == 10_u8 || line.byte_at(end_i - 1) == 13_u8 || line.byte_at(end_i - 1) == 32_u8)
    end_i -= 1
  end
  # Saltar espacios iniciales
  start_i = 0
  while start_i < end_i && line.byte_at(start_i) == 32_u8
    start_i += 1
  end

  # Método
  i = start_i
  while i < end_i && line.byte_at(i) != 32_u8
    i += 1
  end
  m_end = i

  # Saltar espacios
  while i < end_i && line.byte_at(i) == 32_u8
    i += 1
  end
  t_start = i
  while i < end_i && line.byte_at(i) != 32_u8
    i += 1
  end
  t_end = i

  # Saltar espacios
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
# Case-Insensitive HTTP Headers (Zero-Alloc Lookup + Builder)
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

  pub def set!(name: Str, val: Str)
    n = @names.size.to_int
    i = 0
    while i < n
      if @names[i].as_str.casecmp?(name)
        @vals[i] = val.to_string
        return
      end
      i += 1
    end
    @names.push!(name.to_string)
    @vals.push!(val.to_string)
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

# Extrae el valor de una cookie desde un header `Cookie: a=1; session=xyz` (zero-copy Str)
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

# Construye un header `Set-Cookie` conforme a RFC 6265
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
