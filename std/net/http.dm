# Demantoid Standard Library — HTTP/1.1 & HTTPS Client, Server, Router & Binary-Safe Framing
# Architecture:
#   - Full HTTP/1.1 + HTTPS transport over `std.net.TcpStream` and `std.net.tls.TlsStream`
#   - Binary-safe `HttpRequest` / `HttpResponse` (`body_bytes: Array[UInt8]` + `.body_str`)
#   - Case-insensitive O(1) indexed `HttpHeaders` (`std.col.map.Map`) with multi-value support & CRLF guard
#   - RFC 9112 §6.3 smuggling guard, `Transfer-Encoding: chunked` codec, automatic `gzip`/`deflate` decompression
#   - Redirect handling (stripping `Authorization` cross-host), `HttpRouter` (`:param`, `*wild`), `HttpServer`
#   - Non-trivial formally verified status class & redirect clamping kernels

module StdNetHttp

import std.prelude
import std.error
import std.io
import std.io.compress
import std.col.map
import std.crypto.encoding
import std.net
import std.net.tls
import std.net.url

# ============================================================
# 1. Verified HTTP Status Class & Redirect Clamping Kernels (Formally Verified)
# ============================================================

pub verified total def status_class(code: Int64) -> res: Int64
  requires code >= 100 && code <= 599
  ensures  res >= 1 && res <= 5 && code >= res * 100 && code <= res * 100 + 99

  code / 100
end

pub verified total def clamp_redirects(n: Int64) -> res: Int64
  ensures res >= 0 && res <= 20

  if n < 0
    0
  elsif n > 20
    20
  else
    n
  end
end

pub def status_info?(code: Int64) -> Bool = code >= 100 && code <= 199
pub def status_ok?(code: Int64) -> Bool = code >= 200 && code <= 299
pub def status_redirect?(code: Int64) -> Bool = code >= 300 && code <= 399
pub def status_client_error?(code: Int64) -> Bool = code >= 400 && code <= 499
pub def status_server_error?(code: Int64) -> Bool = code >= 500 && code <= 599

# ============================================================
# 2. Status Reason Phrases, MIME Types & CRLF Injection Guards
# ============================================================

pub def status_text(code: Int64) -> Str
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

pub def header_safe?(s: Str) -> Bool
  len = s.size.to_int
  i = 0
  while i < len
    b = s.byte_at(i)
    return false if b == 0_u8 || b == 10_u8 || b == 13_u8
    i += 1
  end
  true
end

pub def header_name_safe?(name: Str) -> Bool
  len = name.size.to_int
  return false if len == 0
  i = 0
  while i < len
    b = name.byte_at(i)
    ok = (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) ||
      (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8
    return false if !ok
    i += 1
  end
  true
end

# ============================================================
# 3. Private Byte / String Conversion & Scanning Helpers
# ============================================================

def bytes_to_string(arr: Array[UInt8]) -> String
  n = arr.size.to_int
  return "" if n == 0
  sb = StringBuf.with_capacity(arr.size)
  i = 0
  while i < n
    sb.push_byte!(arr[i])
    i += 1
  end
  sb.freeze
end

def bytes_slice_to_string(arr: Array[UInt8], start: Int64, stop: Int64) -> String
  return "" if stop <= start
  sb = StringBuf.with_capacity((stop - start).to_size)
  i = start
  while i < stop
    sb.push_byte!(arr[i])
    i += 1
  end
  sb.freeze
end

def str_to_byte_array(s: Str) -> Array[UInt8]
  n = s.size.to_int
  out = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    out.push!(s.byte_at(i))
    i += 1
  end
  out
end

def push_str_bytes!(mut out: Array[UInt8], s: Str)
  n = s.size.to_int
  i = 0
  while i < n
    out.push!(s.byte_at(i))
    i += 1
  end
end

def copy_byte_array(arr: Array[UInt8]) -> Array[UInt8]
  n = arr.size.to_int
  out = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    out.push!(arr[i])
    i += 1
  end
  out
end

def find_crlfcrlf(buf: Array[UInt8]) -> Int64
  n = buf.size.to_int
  i = 0
  while i + 3 < n
    if buf[i] == 13_u8 && buf[i + 1] == 10_u8 && buf[i + 2] == 13_u8 && buf[i + 3] == 10_u8
      return i
    end
    i += 1
  end
  -1
end

def find_crlf_from(buf: Array[UInt8], start: Int64) -> Int64
  n = buf.size.to_int
  i = start
  while i + 1 < n
    if buf[i] == 13_u8 && buf[i + 1] == 10_u8
      return i
    end
    i += 1
  end
  -1
end

def ascii_lower(s: Str) -> String
  n = s.size.to_int
  sb = StringBuf.with_capacity(s.size)
  i = 0
  while i < n
    b = s.byte_at(i)
    if b >= 65_u8 && b <= 90_u8
      sb.push_byte!(b + 32_u8)
    else
      sb.push_byte!(b)
    end
    i += 1
  end
  sb.freeze
end

def parse_nonneg_dec(s: Str) -> Int64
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

def int_to_hex(n: Int64) -> String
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

def parse_hex_i64(s: Str) -> Int64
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

# ============================================================
# 4. Zero-Copy HTTP Request Line View Struct & Header Lookup
# ============================================================

pub view struct HttpReqLine
  method: Str
  target: Str
  version: Str
end

pub def parse_req_line(line: Str) -> HttpReqLine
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

pub def header_get(raw_headers: Str, name: Str) -> Str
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

# ============================================================
# 5. Case-Insensitive O(1)-Indexed Multi-Value `HttpHeaders`
# ============================================================

pub struct HttpHeaders
  names: Array[String]
  vals: Array[String]
  index: Map[String, Int64]
end

impl HttpHeaders
  pub def new -> HttpHeaders
    HttpHeaders.new(
      names: Array[String].new,
      vals: Array[String].new,
      index: Map[String, Int64].new
    )
  end

  def rebuild_index!
    @index.clear!
    n = @names.size.to_int
    i = 0
    while i < n
      lc = ascii_lower(@names[i].as_str)
      if !@index.has?(lc)
        @index.set!(lc, i)
      end
      i += 1
    end
  end

  # Replaces all occurrences of `name` with `val` (ignores unsafe CRLF input).
  pub def set!(name: Str, val: Str)
    return if !header_safe?(name) || !header_safe?(val)
    lc = ascii_lower(name)
    if !@index.has?(lc)
      idx = @names.size.to_int
      @names.push!(name.to_string)
      @vals.push!(val.to_string)
      @index.set!(lc, idx)
      return
    end
    n = @names.size.to_int
    found = false
    new_names = Array[String].with_capacity(n.to_size)
    new_vals = Array[String].with_capacity(n.to_size)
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
    @names = take new_names
    @vals = take new_vals
    rebuild_index!
  end

  pub def set_checked!(name: Str, val: Str) -> Result[Unit, ParseError]
    if !header_name_safe?(name)
      return Err(ParseError.simple("HTTP invalid or unsafe header name"))
    end
    if !header_safe?(val)
      return Err(ParseError.simple("HTTP CRLF/NUL injection rejected in header value"))
    end
    set!(name, val)
    Ok(Unit)
  end

  # Appends a header value without overwriting existing entries (supports multi-headers like `Set-Cookie`).
  pub def append!(name: Str, val: Str)
    return if !header_safe?(name) || !header_safe?(val)
    idx = @names.size.to_int
    @names.push!(name.to_string)
    @vals.push!(val.to_string)
    lc = ascii_lower(name)
    if !@index.has?(lc)
      @index.set!(lc, idx)
    end
  end

  pub def append_checked!(name: Str, val: Str) -> Result[Unit, ParseError]
    if !header_name_safe?(name)
      return Err(ParseError.simple("HTTP invalid or unsafe header name"))
    end
    if !header_safe?(val)
      return Err(ParseError.simple("HTTP CRLF/NUL injection rejected in header value"))
    end
    append!(name, val)
    Ok(Unit)
  end

  # O(1) case-insensitive header lookup.
  pub def get(name: Str) -> String
    lc = ascii_lower(name)
    if idx = @index.get(lc)
      return @vals[idx].to_string
    end
    ""
  end

  pub def get_opt(name: Str) -> Option[String]
    lc = ascii_lower(name)
    if idx = @index.get(lc)
      Some(@vals[idx].to_string)
    else
      None
    end
  end

  pub def get_all(name: Str) -> Array[String]
    out = Array[String].new
    lc = ascii_lower(name)
    return out if !@index.has?(lc)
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
    lc = ascii_lower(name)
    return false if !@index.has?(lc)
    n = @names.size.to_int
    new_names = Array[String].with_capacity(n.to_size)
    new_vals = Array[String].with_capacity(n.to_size)
    i = 0
    while i < n
      if !@names[i].as_str.casecmp?(name)
        new_names.push!(@names[i].to_string)
        new_vals.push!(@vals[i].to_string)
      end
      i += 1
    end
    @names = take new_names
    @vals = take new_vals
    rebuild_index!
    true
  end

  # O(1) case-insensitive presence check.
  pub def has?(name: Str) -> Bool
    @index.has?(ascii_lower(name))
  end

  pub def size -> Int64
    @names.size.to_int
  end

  pub def clone -> HttpHeaders
    out = HttpHeaders.new
    n = @names.size.to_int
    i = 0
    while i < n
      out.append!(@names[i].as_str, @vals[i].as_str)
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
# 6. Cookies, Chunked Transfer-Encoding, Form, Multipart & Auth
# ============================================================

pub def cookie_get(cookie_hdr: Str, name: Str) -> Str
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

pub def set_cookie(name: Str, val: Str, path: Str, max_age: Int64, http_only: Bool, secure: Bool) -> String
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

pub def chunked_encode_sized(body: Str, chunk_size: Int64) -> String
  len = body.size.to_int
  return "0\r\n\r\n" if len == 0
  step = if chunk_size <= 0 then len else chunk_size end
  buf = StringBuf.with_capacity((len + 32).to_size)
  pos = 0
  while pos < len
    rem = len - pos
    take_n = if rem < step then rem else step end
    buf << int_to_hex(take_n)
    buf << "\r\n"
    buf << body.slice(pos, pos + take_n)
    buf << "\r\n"
    pos += take_n
  end
  buf << "0\r\n\r\n"
  buf.freeze
end

pub def chunked_encode(body: Str) -> String
  chunked_encode_sized(body, body.size.to_int)
end

# Binary-safe RFC 9112 §7.1 Transfer-Encoding: chunked decoder.
pub def chunked_decode_bytes(raw: Array[UInt8], start_off: Int64) -> Result[Array[UInt8], ParseError]
  len = raw.size.to_int
  pos = start_off
  out = Array[UInt8].new
  while true
    if pos >= len
      return Err(ParseError.at(pos, "HTTP chunked body truncated before terminating 0-chunk"))
    end
    crlf = find_crlf_from(raw, pos)
    if crlf < 0
      return Err(ParseError.at(pos, "HTTP chunked size line missing CRLF"))
    end
    size_line = bytes_slice_to_string(raw, pos, crlf)
    sv = size_line.as_str
    semi = sv.index_of(';')
    hex_part = if semi < 0 then sv else sv.slice(0, semi) end
    chunk_len = parse_hex_i64(hex_part)
    if chunk_len < 0
      return Err(ParseError.at(pos, "HTTP invalid chunk size hex"))
    end
    pos = crlf + 2
    if chunk_len == 0
      return Ok(out)
    end
    if pos + chunk_len + 2 > len
      return Err(ParseError.at(pos, "HTTP chunked payload truncated"))
    end
    k = 0
    while k < chunk_len
      out.push!(raw[pos + k])
      k += 1
    end
    if raw[pos + chunk_len] != 13_u8 || raw[pos + chunk_len + 1] != 10_u8
      return Err(ParseError.at(pos + chunk_len, "HTTP chunked payload missing trailing CRLF"))
    end
    pos = pos + chunk_len + 2
  end
  Ok(out)
end

pub def chunked_decode(raw: Str) -> Result[String, ParseError]
  arr = str_to_byte_array(raw)
  decoded = try chunked_decode_bytes(arr, 0)
  Ok(bytes_to_string(decoded))
end

pub def form_encode(keys: Array[String], vals: Array[String]) -> String
  n = keys.size.to_int
  nv = vals.size.to_int
  lim = if n < nv then n else nv end
  buf = StringBuf.with_capacity(64)
  i = 0
  while i < lim
    if i > 0
      buf.push_byte!(38_u8)
    end
    buf << url.form_encode(keys[i].as_str)
    buf.push_byte!(61_u8)
    buf << url.form_encode(vals[i].as_str)
    i += 1
  end
  buf.freeze
end

pub def form_decode(body: Str) -> Array[(String, String)]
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
        out.push!((url.form_decode_lossy(pair), ""))
      else
        k = url.form_decode_lossy(pair.slice(0, eq))
        v = url.form_decode_lossy(pair.slice(eq + 1, pair.size))
        out.push!((k, v))
      end
    end
    break if amp < 0
    pos = pos + amp + 1
  end
  out
end

pub def multipart_content_type(boundary: Str) -> String
  "multipart/form-data; boundary=#{boundary}"
end

pub def multipart_build(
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

pub def basic_auth(user: Str, pass: Str) -> String
  creds = "#{user}:#{pass}"
  "Basic #{encoding.base64_encode(creds.as_bytes)}"
end

pub def bearer_auth(token: Str) -> String
  "Bearer #{token}"
end

# ============================================================
# 7. Binary-Safe `HttpRequest` & `HttpResponse`
# ============================================================

pub struct HttpRequest
  method: String
  path: String
  query: String
  version: String
  headers: HttpHeaders
  body_bytes: Array[UInt8]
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
      body_bytes: str_to_byte_array(body),
      param_keys: Array[String].new,
      param_vals: Array[String].new
    )
  end

  pub def with_bytes(method: Str, target: Str, body: Array[UInt8]) -> HttpRequest
    q = target.index_of('?')
    p = if q < 0 then target else target.slice(0, q) end
    qs = if q < 0 then "" else target.slice(q + 1, target.size) end
    HttpRequest.new(
      method: method.to_string,
      path: if p.empty? then "/" else p.to_string end,
      query: qs.to_string,
      version: "HTTP/1.1",
      headers: HttpHeaders.new,
      body_bytes: copy_byte_array(body),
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
    url.query_get(@query.as_str, name).unwrap_or("")
  end

  pub def body_str -> String
    bytes_to_string(@body_bytes)
  end

  pub def format_bytes -> Array[UInt8]
    blen = @body_bytes.size.to_int
    out = Array[UInt8].with_capacity((blen + 192).to_size)
    push_str_bytes!(mut out, @method.as_str)
    out.push!(32_u8)
    push_str_bytes!(mut out, @path.as_str)
    if !@query.empty?
      out.push!(63_u8)
      push_str_bytes!(mut out, @query.as_str)
    end
    out.push!(32_u8)
    push_str_bytes!(mut out, @version.as_str)
    push_str_bytes!(mut out, "\r\n")
    hdr_s = @headers.format
    push_str_bytes!(mut out, hdr_s.as_str)
    if !@headers.has?("Content-Length") && !@headers.has?("Transfer-Encoding") && blen > 0
      cl = "Content-Length: #{blen}\r\n"
      push_str_bytes!(mut out, cl.as_str)
    end
    push_str_bytes!(mut out, "\r\n")
    i = 0
    while i < blen
      out.push!(@body_bytes[i])
      i += 1
    end
    out
  end

  pub def format -> String
    bytes_to_string(format_bytes)
  end
end

pub struct HttpResponse
  status: Int64
  reason: String
  version: String
  headers: HttpHeaders
  body_bytes: Array[UInt8]
end

impl HttpResponse
  pub def of(status: Int64, body: Str) -> HttpResponse
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: HttpHeaders.new,
      body_bytes: str_to_byte_array(body)
    )
  end

  pub def bytes(status: Int64, content_type: Str, body: Array[UInt8]) -> HttpResponse
    hdrs = HttpHeaders.new
    if !content_type.empty?
      hdrs.set!("Content-Type", content_type)
    end
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: copy_byte_array(body)
    )
  end

  pub def text(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "text/plain; charset=utf-8")
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: str_to_byte_array(body)
    )
  end

  pub def json(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "application/json")
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: str_to_byte_array(body)
    )
  end

  pub def html(status: Int64, body: Str) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "text/html; charset=utf-8")
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: str_to_byte_array(body)
    )
  end

  pub def redirect(location: Str, status: Int64) -> HttpResponse
    code = if status_redirect?(status) then status else 302 end
    hdrs = HttpHeaders.new
    hdrs.set!("Location", location)
    HttpResponse.new(
      status: code,
      reason: status_text(code).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: Array[UInt8].new
    )
  end

  pub def ok? -> Bool
    status_ok?(@status)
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

  pub def body_str -> String
    bytes_to_string(@body_bytes)
  end

  pub def format_bytes -> Array[UInt8]
    blen = @body_bytes.size.to_int
    out = Array[UInt8].with_capacity((blen + 192).to_size)
    head = "#{@version} #{@status} #{@reason}\r\n"
    push_str_bytes!(mut out, head.as_str)
    hdr_s = @headers.format
    push_str_bytes!(mut out, hdr_s.as_str)
    if !@headers.has?("Content-Length") && !@headers.has?("Transfer-Encoding")
      cl = "Content-Length: #{blen}\r\n"
      push_str_bytes!(mut out, cl.as_str)
    end
    push_str_bytes!(mut out, "\r\n")
    i = 0
    while i < blen
      out.push!(@body_bytes[i])
      i += 1
    end
    out
  end

  pub def format -> String
    bytes_to_string(format_bytes)
  end
end

# ============================================================
# 8. HTTP/1.1 Parser (Smuggling Guard + Chunked + Gzip/Deflate)
# ============================================================

def parse_header_block(block: Str) -> Result[HttpHeaders, ParseError]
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
        return Err(ParseError.at(pos, "HTTP header count exceeds limit (128)"))
      end
      colon = line.index_of(':')
      if colon <= 0
        return Err(ParseError.at(pos, "HTTP malformed header line (missing ':')"))
      end
      hname = line.slice(0, colon)
      hval = line.slice(colon + 1, line.size).trim
      if !header_name_safe?(hname)
        return Err(ParseError.at(pos, "HTTP invalid header name"))
      end
      if !header_safe?(hval)
        return Err(ParseError.at(pos, "HTTP unsafe header value"))
      end
      hdrs.append!(hname, hval)
    end
    break if crlf < 0
    pos = pos + crlf + 2
  end
  Ok(hdrs)
end

def decode_framed_body_bytes(hdrs: HttpHeaders, raw: Array[UInt8], body_off: Int64) -> Result[Array[UInt8], ParseError]
  has_cl = hdrs.has?("Content-Length")
  has_te = hdrs.has?("Transfer-Encoding")
  # RFC 9112 §6.3 Request Smuggling Guard
  if has_cl && has_te
    return Err(ParseError.at(body_off, "HTTP smuggling guard: both Content-Length and Transfer-Encoding present"))
  end
  if has_te
    te = ascii_lower(hdrs.get("Transfer-Encoding").as_str)
    if te.as_str.contains?("chunked")
      return chunked_decode_bytes(raw, body_off)
    end
    return Err(ParseError.at(body_off, "HTTP unsupported Transfer-Encoding: #{hdrs.get("Transfer-Encoding")}"))
  end
  avail = raw.size.to_int - body_off
  if has_cl
    cls = hdrs.get_all("Content-Length")
    first_cl = parse_nonneg_dec(cls[0].as_str)
    if first_cl < 0
      return Err(ParseError.at(body_off, "HTTP invalid Content-Length value"))
    end
    i = 1
    while i < cls.size.to_int
      other = parse_nonneg_dec(cls[i].as_str)
      if other != first_cl
        return Err(ParseError.at(body_off, "HTTP smuggling guard: conflicting duplicate Content-Length headers"))
      end
      i += 1
    end
    if avail < first_cl
      return Err(ParseError.at(body_off, "HTTP body shorter than Content-Length (#{avail} < #{first_cl})"))
    end
    out = Array[UInt8].with_capacity(first_cl.to_size)
    k = 0
    while k < first_cl
      out.push!(raw[body_off + k])
      k += 1
    end
    return Ok(out)
  end
  out = Array[UInt8].with_capacity(if avail > 0 then avail.to_size else 0_u64 end)
  k = 0
  while k < avail
    out.push!(raw[body_off + k])
    k += 1
  end
  Ok(out)
end

def maybe_decompress_body(hdrs: HttpHeaders, body: Array[UInt8], auto_decompress: Bool) -> Result[Array[UInt8], IoError]
  return Ok(copy_byte_array(body)) if !auto_decompress || body.empty?
  ce = ascii_lower(hdrs.get("Content-Encoding").as_str)
  ces = ce.as_str
  return Ok(copy_byte_array(body)) if ces.empty? || ces == "identity"
  max_out = 67108864 # 64 MiB decompression guard
  if ces.contains?("gzip")
    return compress.gzip_decompress(body, max_out)
  elsif ces.contains?("deflate")
    zres = compress.zlib_decompress(body, max_out)
    if zres.ok?
      return zres
    end
    return compress.deflate_decompress(body, max_out)
  end
  Ok(copy_byte_array(body))
end

pub def parse_request_bytes(raw: Array[UInt8]) -> Result[HttpRequest, ParseError]
  sep = find_crlfcrlf(raw)
  if sep < 0
    return Err(ParseError.at(0, "HTTP request missing CRLFCRLF header terminator"))
  end
  head_str = bytes_slice_to_string(raw, 0, sep)
  head = head_str.as_str
  first_eol = head.index_of_str("\r\n")
  req_line_str = if first_eol < 0 then head else head.slice(0, first_eol) end
  hdr_block = if first_eol < 0 then "" else head.slice(first_eol + 2, head.size) end

  rl = parse_req_line(req_line_str)
  if rl.method.empty? || rl.target.empty? || rl.version.empty?
    return Err(ParseError.at(0, "HTTP malformed request line"))
  end
  if rl.version != "HTTP/1.1" && rl.version != "HTTP/1.0"
    return Err(ParseError.at(0, "HTTP unsupported version: #{rl.version}"))
  end

  hdrs = try parse_header_block(hdr_block)
  body = try decode_framed_body_bytes(hdrs, raw, sep + 4)

  q = rl.target.index_of('?')
  p = if q < 0 then rl.target else rl.target.slice(0, q) end
  qs = if q < 0 then "" else rl.target.slice(q + 1, rl.target.size) end

  Ok(HttpRequest.new(
    method: rl.method.to_string,
    path: p.to_string,
    query: qs.to_string,
    version: rl.version.to_string,
    headers: take hdrs,
    body_bytes: take body,
    param_keys: Array[String].new,
    param_vals: Array[String].new
  ))
end

pub def parse_request(raw: Str) -> Result[HttpRequest, ParseError]
  parse_request_bytes(str_to_byte_array(raw))
end

pub def parse_response_bytes(raw: Array[UInt8], auto_decompress: Bool) -> Result[HttpResponse, IoError]
  sep = find_crlfcrlf(raw)
  if sep < 0
    return Err(IoError.invalid("HTTP response missing CRLFCRLF header terminator"))
  end
  head_str = bytes_slice_to_string(raw, 0, sep)
  head = head_str.as_str
  first_eol = head.index_of_str("\r\n")
  status_line = if first_eol < 0 then head else head.slice(0, first_eol) end
  hdr_block = if first_eol < 0 then "" else head.slice(first_eol + 2, head.size) end

  sp1 = status_line.index_of(' ')
  if sp1 <= 0
    return Err(IoError.invalid("HTTP malformed status line"))
  end
  ver = status_line.slice(0, sp1)
  if !ver.starts_with?("HTTP/")
    return Err(IoError.invalid("HTTP invalid response version"))
  end
  after_ver = status_line.slice(sp1 + 1, status_line.size)
  sp2 = after_ver.index_of(' ')
  code_str = if sp2 < 0 then after_ver else after_ver.slice(0, sp2) end
  reason_str = if sp2 < 0 then "" else after_ver.slice(sp2 + 1, after_ver.size).trim end
  code = parse_nonneg_dec(code_str)
  if code < 100 || code > 599
    return Err(IoError.invalid("HTTP invalid status code: #{code_str}"))
  end

  hdrs_res = parse_header_block(hdr_block)
  if hdrs_res.err?
    return Err(IoError.invalid(hdrs_res.unwrap_err.detail.as_str))
  end
  hdrs = hdrs_res.unwrap

  framed_res = decode_framed_body_bytes(hdrs, raw, sep + 4)
  if framed_res.err?
    return Err(IoError.invalid(framed_res.unwrap_err.detail.as_str))
  end
  framed = framed_res.unwrap
  body = try maybe_decompress_body(hdrs, framed, auto_decompress)

  Ok(HttpResponse.new(
    status: code,
    reason: if reason_str.empty? then status_text(code).to_string else reason_str.to_string end,
    version: ver.to_string,
    headers: take hdrs,
    body_bytes: take body
  ))
end

pub def parse_response(raw: Str) -> Result[HttpResponse, IoError]
  parse_response_bytes(str_to_byte_array(raw), true)
end

# ============================================================
# 9. Real HTTP/1.1 + HTTPS Client (`HttpClient`)
# ============================================================

def request_once(
    method: Str,
    target_url: Str,
    headers: HttpHeaders,
    body: Bytes,
    timeout_ms: Int64,
    tls_cfg_opt: Option[TlsConfig],
    auto_decompress: Bool
  ) -> Result[HttpResponse, IoError]
  if !header_name_safe?(method)
    return Err(IoError.invalid("HTTP invalid method"))
  end
  parts = url.parse(target_url)
  is_https = parts.scheme.casecmp?("https")
  if !parts.scheme.empty? && !parts.scheme.casecmp?("http") && !is_https
    return Err(IoError.unsupported("HTTP unsupported URL scheme: #{parts.scheme}"))
  end
  h = url.hostname(target_url)
  if h.empty?
    return Err(IoError.invalid("HTTP missing host in URL: #{target_url}"))
  end
  default_p = if is_https then 443 else 80 end
  p = url.effective_port(target_url)
  if p <= 0
    p = default_p
  end

  connect_host = if h.starts_with?("[") && h.ends_with?("]")
    h.slice(1, h.size.to_int - 1)
  else
    h
  end

  req_hdrs = headers.clone
  if !req_hdrs.has?("Host")
    host_hdr = if p == default_p then h.to_string else "#{h}:#{p}" end
    req_hdrs.set!("Host", host_hdr.as_str)
  end
  if !req_hdrs.has?("Connection")
    req_hdrs.set!("Connection", "close")
  end
  if !req_hdrs.has?("User-Agent")
    req_hdrs.set!("User-Agent", "Demantoid-Http/1.0")
  end
  if auto_decompress && !req_hdrs.has?("Accept-Encoding")
    req_hdrs.set!("Accept-Encoding", "gzip")
  end

  req = HttpRequest.new(
    method: method.to_string,
    path: parts.path.to_string,
    query: parts.query.to_string,
    version: "HTTP/1.1",
    headers: take req_hdrs,
    body_bytes: body.to_array,
    param_keys: Array[String].new,
    param_vals: Array[String].new
  )

  raw_req = req.format_bytes
  raw_resp = Array[UInt8].new

  if is_https
    use_cfg = if custom = tls_cfg_opt
      c = custom.clone
      if c.sni.empty?
        c.sni = connect_host.to_string
      end
      if timeout_ms > 0 && c.timeout_ms <= 0
        c.with_timeout!(timeout_ms)
      end
      c
    else
      c = TlsConfig.default(connect_host)
      if timeout_ms > 0
        c.with_timeout!(timeout_ms)
      end
      c
    end
    t_res = TlsStream.connect(connect_host, p, use_cfg)
    if t_res.err?
      te = t_res.unwrap_err
      return Err(IoError.other(te.to_s.as_str))
    end
    tstream = t_res.unwrap
    try tstream.write_all!(raw_req.as_bytes)
    raw_resp = try tstream.read_all!
    tstream.close!
  else
    stream = try TcpStream.connect_timeout(connect_host, p, timeout_ms)
    if timeout_ms > 0
      _ = stream.set_timeouts!(timeout_ms, timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    try stream.write_all!(raw_req.as_bytes)
    raw_resp = try stream.read_all!
    stream.close!
  end

  parse_response_bytes(raw_resp, auto_decompress)
end

def request_with_redirects(
    method: Str,
    target_url: Str,
    headers: HttpHeaders,
    body: Bytes,
    timeout_ms: Int64,
    max_redirects: Int64,
    tls_cfg_opt: Option[TlsConfig],
    auto_decompress: Bool
  ) -> Result[HttpResponse, IoError]
  cur_method = method.to_string
  cur_url = target_url.to_string
  cur_hdrs = headers.clone
  cur_body = body.to_array
  lim = clamp_redirects(max_redirects)
  hops = 0

  while true
    resp = try request_once(
      cur_method.as_str,
      cur_url.as_str,
      cur_hdrs,
      cur_body.as_bytes,
      timeout_ms,
      tls_cfg_opt,
      auto_decompress
    )
    is_redir = resp.status == 301 || resp.status == 302 || resp.status == 303 || resp.status == 307 || resp.status == 308
    if is_redir && hops < lim
      loc = resp.header("Location")
      if !loc.empty?
        next_url = url.join(cur_url.as_str, loc.as_str)
        # Strip Authorization & Host when redirecting across hosts
        if !url.host(next_url.as_str).casecmp?(url.host(cur_url.as_str))
          _ = cur_hdrs.remove!("Authorization")
          _ = cur_hdrs.remove!("Host")
        end
        if resp.status == 303 || ((resp.status == 301 || resp.status == 302) && cur_method.as_str == "POST")
          cur_method = "GET"
          cur_body.clear!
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
  Err(IoError.other("HTTP redirect loop exceeded"))
end

pub struct HttpClient
  timeout_ms: Int64
  max_redirects: Int64
  default_headers: HttpHeaders
  tls_config: Option[TlsConfig]
  auto_decompress: Bool
end

impl HttpClient
  pub def new -> HttpClient
    HttpClient.new(
      timeout_ms: 10000,
      max_redirects: 5,
      default_headers: HttpHeaders.new,
      tls_config: None,
      auto_decompress: true
    )
  end

  pub def with_timeout!(ms: Int64)
    @timeout_ms = ms
  end

  pub def with_max_redirects!(n: Int64)
    @max_redirects = clamp_redirects(n)
  end

  pub def with_tls_config!(cfg: TlsConfig)
    @tls_config = Some(cfg.clone)
  end

  pub def with_auto_decompress!(on: Bool)
    @auto_decompress = on
  end

  pub def set_header!(name: Str, val: Str)
    @default_headers.set!(name, val)
  end

  pub def request(method: Str, target_url: Str, headers: HttpHeaders, body: Bytes) -> Result[HttpResponse, IoError]
    merged = @default_headers.clone
    n = headers.names.size.to_int
    i = 0
    while i < n
      merged.append!(headers.names[i].as_str, headers.vals[i].as_str)
      i += 1
    end
    request_with_redirects(
      method,
      target_url,
      merged,
      body,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress
    )
  end

  pub def get(target_url: Str) -> Result[HttpResponse, IoError]
    request_with_redirects(
      "GET",
      target_url,
      @default_headers.clone,
      "".as_bytes,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress
    )
  end

  pub def post(target_url: Str, content_type: Str, body: Str) -> Result[HttpResponse, IoError]
    merged = @default_headers.clone
    merged.set!("Content-Type", content_type)
    request_with_redirects(
      "POST",
      target_url,
      merged,
      body.as_bytes,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress
    )
  end

  pub def put(target_url: Str, content_type: Str, body: Str) -> Result[HttpResponse, IoError]
    merged = @default_headers.clone
    merged.set!("Content-Type", content_type)
    request_with_redirects(
      "PUT",
      target_url,
      merged,
      body.as_bytes,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress
    )
  end

  pub def delete(target_url: Str) -> Result[HttpResponse, IoError]
    request_with_redirects(
      "DELETE",
      target_url,
      @default_headers.clone,
      "".as_bytes,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress
    )
  end

  pub def post_multipart(
      target_url: Str,
      boundary: Str,
      field_names: Array[String],
      field_vals: Array[String],
      file_field: Str,
      file_name: Str,
      file_content_type: Str,
      file_data: Str
    ) -> Result[HttpResponse, IoError]
    body = multipart_build(boundary, field_names, field_vals, file_field, file_name, file_content_type, file_data)
    ct = multipart_content_type(boundary)
    post(target_url, ct.as_str, body.as_str)
  end
end

pub def get(target_url: Str) -> Result[HttpResponse, IoError]
  client = HttpClient.new
  client.get(target_url)
end

pub def post(target_url: Str, content_type: Str, body: Str) -> Result[HttpResponse, IoError]
  client = HttpClient.new
  client.post(target_url, content_type, body)
end

# ============================================================
# 10. HttpRouter (Method + Path Params `/users/:id` + Wildcards `*rest`)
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

def split_path_segs(p: Str) -> Array[String]
  out = Array[String].new
  len = p.size.to_int
  pos = 0
  while pos < len
    while pos < len && p.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= len
    start = pos
    while pos < len && p.byte_at(pos) != 47_u8
      pos += 1
    end
    out.push!(p.slice(start, pos).to_string)
  end
  out
end

def match_pattern(pattern: Str, p: Str, mut out_keys: Array[String], mut out_vals: Array[String]) -> Bool
  psegs = split_path_segs(pattern)
  tsegs = split_path_segs(p)
  pn = psegs.size.to_int
  tn = tsegs.size.to_int
  i = 0
  while i < pn
    ps = psegs[i].as_str
    if ps.starts_with?("*")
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
      dec = url.decode(ts)
      out_vals.push!(if dec.ok? then dec.unwrap else ts.to_string end)
    elsif ps != ts
      return false
    end
    i += 1
  end
  i == tn
end

def expand_template(tmpl: Str, keys: Array[String], vals: Array[String]) -> String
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
    add!("GET", pattern, handler_id)
  end

  pub def post!(pattern: Str, handler_id: Str)
    add!("POST", pattern, handler_id)
  end

  pub def put!(pattern: Str, handler_id: Str)
    add!("PUT", pattern, handler_id)
  end

  pub def delete!(pattern: Str, handler_id: Str)
    add!("DELETE", pattern, handler_id)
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

  pub def route(method: Str, p: Str) -> HttpRouteMatch
    n = @methods.size.to_int
    i = 0
    while i < n
      m = @methods[i].as_str
      if m == "*" || m.casecmp?(method)
        pkeys = Array[String].new
        pvals = Array[String].new
        if match_pattern(@patterns[i].as_str, p, mut pkeys, mut pvals)
          return HttpRouteMatch.new(
            matched: true,
            handler_id: @handler_ids[i].to_string,
            route_idx: i,
            param_keys: take pkeys,
            param_vals: take pvals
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
        if match_pattern(@patterns[i].as_str, req.path.as_str, mut pkeys, mut pvals)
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
      expanded = expand_template(tmpl, pkeys, pvals)
      return HttpResponse.text(status, expanded.as_str)
    elsif kind == 2
      expanded = expand_template(tmpl, pkeys, pvals)
      return HttpResponse.json(status, expanded.as_str)
    elsif kind == 3
      res = HttpResponse.text(status, req.body_str.as_str)
      res.set_header!("X-Echo-Method", req.method.as_str)
      xh = req.header("X-Test-Header")
      if !xh.empty?
        res.set_header!("X-Echo-Header", xh.as_str)
      end
      return res
    elsif kind == 4
      expanded = expand_template(tmpl, pkeys, pvals)
      chunked_body = chunked_encode_sized(expanded.as_str, 8)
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
# 11. Generic Stream Request/Response I/O & `HttpServer`
# ============================================================

# Reads one full HTTP/1.1 request from any `Reader` (`TcpStream`, `TlsStream`, `Cursor`).
pub def read_request_from![R: Reader](mut stream: R) -> Result[HttpRequest, IoError]
  buf = Array[UInt8].new
  chunk = Array[UInt8].new
  header_end = -1
  expected_body = -1
  is_chunked = false

  while true
    n = try stream.read!(mut chunk, 4096)
    break if n == 0
    k = 0
    while k < n
      buf.push!(chunk[k])
      k += 1
    end

    if header_end < 0
      sep = find_crlfcrlf(buf)
      if sep >= 0
        header_end = sep + 4
        hdr_s = bytes_slice_to_string(buf, 0, sep)
        te = header_get(hdr_s.as_str, "Transfer-Encoding")
        if !te.empty? && ascii_lower(te).as_str.contains?("chunked")
          is_chunked = true
        else
          cl_s = header_get(hdr_s.as_str, "Content-Length")
          if !cl_s.empty?
            expected_body = parse_nonneg_dec(cl_s)
          else
            expected_body = 0
          end
        end
      end
    end

    if header_end >= 0
      body_len = buf.size.to_int - header_end
      if is_chunked
        body_s = bytes_slice_to_string(buf, header_end, buf.size.to_int)
        if body_s.as_str.contains?("0\r\n\r\n")
          break
        end
      elsif expected_body >= 0 && body_len >= expected_body
        break
      end
    end
  end

  req_res = parse_request_bytes(buf)
  if req_res.err?
    return Err(IoError.invalid(req_res.unwrap_err.detail.as_str))
  end
  Ok(req_res.unwrap)
end

# Writes a complete HTTP/1.1 response to any `Writer` (`TcpStream`, `TlsStream`, `Cursor`).
pub def write_response_to![W: Writer](mut stream: W, res: HttpResponse) -> Result[Unit, IoError]
  wire = res.format_bytes
  try io.write_all!(mut stream, wire.as_bytes)
  try stream.flush!
  Ok(Unit)
end

pub struct HttpServer
  listener: TcpListener
  read_timeout_ms: Int64
end

impl Drop for HttpServer
  def drop!
    @listener.close!
  end
end

impl HttpServer
  pub def bind(host: Str, port: Int64) -> Result[HttpServer, IoError]
    ln = try TcpListener.bind(host, port)
    Ok(HttpServer.new(listener: take ln, read_timeout_ms: 5000))
  end

  pub def local_port -> Result[Int64, IoError]
    @listener.local_port
  end

  pub def set_timeout!(ms: Int64)
    @read_timeout_ms = ms
  end

  pub def accept_request! -> Result[(TcpStream, HttpRequest), IoError]
    stream, _peer = try @listener.accept!
    if @read_timeout_ms > 0
      _ = stream.set_timeouts!(@read_timeout_ms, @read_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    req = try read_request_from!(mut stream)
    Ok((take stream, take req))
  end

  pub def send_response!(mut stream: TcpStream, res: HttpResponse) -> Result[Unit, IoError]
    try write_response_to!(mut stream, res)
    _ = stream.shutdown!(SHUTDOWN_WRITE)
    stream.close!
    Ok(Unit)
  end

  pub def serve_one!(router: HttpRouter) -> Result[Bool, IoError]
    stream, _peer = try @listener.accept!
    if @read_timeout_ms > 0
      _ = stream.set_timeouts!(@read_timeout_ms, @read_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    req_res = read_request_from!(mut stream)
    if req_res.err?
      err_resp = HttpResponse.text(400, "Bad Request")
      _ = write_response_to!(mut stream, err_resp)
      stream.close!
      return Ok(false)
    end
    req = req_res.unwrap
    resp = router.dispatch(req)
    resp.set_header!("Connection", "close")
    try write_response_to!(mut stream, resp)
    _ = stream.shutdown!(SHUTDOWN_WRITE)
    stream.close!
    Ok(true)
  end

  pub def serve_n!(router: HttpRouter, count: Int64) -> Result[Int64, IoError]
    served = 0
    while served < count
      _ = try serve_one!(router)
      served += 1
    end
    Ok(served)
  end

  pub def close!
    @listener.close!
  end
end
