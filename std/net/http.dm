# Demantoid Standard Library — Production HTTP/1.1 & HTTPS Client, Server, Router, Multipart & Streaming
# Architecture:
#   - Full HTTP/1.1 + HTTPS transport over `std.net.TcpStream` and `std.net.tls.TlsStream`
#   - Reusable `TlsAcceptor` + `HttpsServer` and concurrent `HttpServer` with graceful shutdown
#   - DoS-hardened incremental RFC 9112 parser (`max_header_bytes`->431, `max_body_bytes`->413, chunked, 100-continue)
#   - Binary-safe `HttpRequest` / `HttpResponse`, `MultipartBuilder` + `parse_multipart`, SSE, static files (`Range`/ETag)
#   - Case-insensitive O(1) indexed `HttpHeaders` with RFC 9110 `tchar` validation & CRLF guard
#   - Keep-Alive (server + `HttpConnection` client) & hardened redirect credential stripping (cross-host + https->http)
#   - First-class `HttpRouter` with `Fn(HttpRequest) -> HttpResponse` handlers, trailing blocks, middleware, 405 Allow, HEAD fallback
#   - Formally verified status class & redirect clamping kernels

module StdNetHttp

import std.prelude
import std.error
import std.io
import std.io.compress
import std.io.fs
import std.io.path
import std.col.map
import std.crypto.encoding
import std.crypto.rand
import std.net
import std.net.tls
import std.net.url
import std.sync.atomic

extern_spec("dm_rt")
  def http_rt_set_timeouts(fd: Int32, read_ms: Int32, write_ms: Int32) -> Int32 as "dm_net_set_timeouts"
  def http_rt_tcp_accept(listen_fd: Int32, mut out_ip: String, mut out_port: Int32) -> Int32 as "dm_net_tcp_accept"
end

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
# 2. Status Reason Phrases, MIME Types & RFC 9110 Validation Guards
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
  elsif code == 416
    "Range Not Satisfiable"
  elsif code == 418
    "I'm a Teapot"
  elsif code == 422
    "Unprocessable Entity"
  elsif code == 429
    "Too Many Requests"
  elsif code == 431
    "Request Header Fields Too Large"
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

# RFC 9110 §5.6.2 full `tchar` token validation for HTTP header names & methods:
# `! # $ % & ' * + - . ^ _ ` | ~` plus ASCII alphanumeric.
pub def header_name_safe?(name: Str) -> Bool
  len = name.size.to_int
  return false if len == 0
  i = 0
  while i < len
    b = name.byte_at(i)
    ok = (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) ||
      (b >= 48_u8 && b <= 57_u8) ||
      b == 33_u8 || b == 35_u8 || b == 36_u8 || b == 37_u8 || b == 38_u8 ||
      b == 39_u8 || b == 42_u8 || b == 43_u8 || b == 45_u8 || b == 46_u8 ||
      b == 94_u8 || b == 95_u8 || b == 96_u8 || b == 124_u8 || b == 126_u8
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

def push_bytes_slice!(mut out: Array[UInt8], data: Bytes)
  n = data.size.to_int
  i = 0
  while i < n
    out.push!(data[i])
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

def slice_byte_array(arr: Array[UInt8], start: Int64, stop: Int64) -> Array[UInt8]
  return Array[UInt8].new if stop <= start
  out = Array[UInt8].with_capacity((stop - start).to_size)
  i = start
  while i < stop
    out.push!(arr[i])
    i += 1
  end
  out
end

def find_crlfcrlf_from(buf: Array[UInt8], start: Int64) -> Int64
  n = buf.size.to_int
  i = if start < 0 then 0 else start end
  while i + 3 < n
    if buf[i] == 13_u8 && buf[i + 1] == 10_u8 && buf[i + 2] == 13_u8 && buf[i + 3] == 10_u8
      return i
    end
    i += 1
  end
  -1
end

def find_crlfcrlf(buf: Array[UInt8]) -> Int64
  find_crlfcrlf_from(buf, 0)
end

def find_crlf_from(buf: Array[UInt8], start: Int64) -> Int64
  n = buf.size.to_int
  i = if start < 0 then 0 else start end
  while i + 1 < n
    if buf[i] == 13_u8 && buf[i + 1] == 10_u8
      return i
    end
    i += 1
  end
  -1
end

def find_bytes_pattern(hay: Bytes, start: Int64, pat: Array[UInt8]) -> Int64
  hlen = hay.size.to_int
  plen = pat.size.to_int
  return start if plen == 0
  return -1 if start < 0 || start + plen > hlen
  first = pat[0]
  limit = hlen - plen
  i = start
  while i <= limit
    if hay[i] == first
      j = 1
      while j < plen && hay[i + j] == pat[j]
        j += 1
      end
      return i if j == plen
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

def sanitize_quoted_param(s: Str) -> String
  len = s.size.to_int
  sb = StringBuf.with_capacity((len + 8).to_size)
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 0_u8 || b == 10_u8 || b == 13_u8
      # strip CR/LF/NUL to prevent header injection
    elsif b == 34_u8 || b == 92_u8
      sb.push_byte!(92_u8)
      sb.push_byte!(b)
    else
      sb.push_byte!(b)
    end
    i += 1
  end
  sb.freeze
end

def sanitize_header_val(s: Str) -> String
  len = s.size.to_int
  sb = StringBuf.with_capacity(s.size)
  i = 0
  while i < len
    b = s.byte_at(i)
    if b != 0_u8 && b != 10_u8 && b != 13_u8
      sb.push_byte!(b)
    end
    i += 1
  end
  sb.freeze
end

def bytes_to_hex_str(raw: Array[UInt8]) -> String
  n = raw.size.to_int
  sb = StringBuf.with_capacity((n * 2).to_size)
  i = 0
  while i < n
    v = raw[i].to_i64
    hi = (v >> 4) & 15
    lo = v & 15
    sb.push_byte!(if hi < 10 then (48 + hi).to_u8 else (87 + hi).to_u8 end)
    sb.push_byte!(if lo < 10 then (48 + lo).to_u8 else (87 + lo).to_u8 end)
    i += 1
  end
  sb.freeze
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
# 5. Case-Insensitive O(1)-Indexed Multi-Value `HttpHeaders` & `HttpHeader`
# ============================================================

pub struct HttpHeader
  name: String
  value: String
end

impl HttpHeader
  pub def of(name: Str, value: Str) -> HttpHeader
    HttpHeader.new(name: name.to_string, value: value.to_string)
  end
end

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

  # Replaces all occurrences of `name` with `val` (ignores invalid header names or unsafe CRLF input).
  pub def set!(name: Str, val: Str)
    return if !header_name_safe?(name) || !header_safe?(val)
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
    return if !header_name_safe?(name) || !header_safe?(val)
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

  pub def to_array -> Array[HttpHeader]
    n = @names.size.to_int
    out = Array[HttpHeader].with_capacity(n.to_size)
    i = 0
    while i < n
      out.push!(HttpHeader.new(name: @names[i].to_string, value: @vals[i].to_string))
      i += 1
    end
    out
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
# 6. Cookies, Chunked Codec, Form, Binary Multipart, SSE & Auth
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

pub def chunked_encode_bytes(body: Bytes, chunk_size: Int64) -> Array[UInt8]
  len = body.size.to_int
  out = Array[UInt8].with_capacity((len + 32).to_size)
  if len == 0
    push_str_bytes!(mut out, "0\r\n\r\n")
    return out
  end
  step = if chunk_size <= 0 then len else chunk_size end
  pos = 0
  while pos < len
    rem = len - pos
    take_n = if rem < step then rem else step end
    hex = int_to_hex(take_n)
    push_str_bytes!(mut out, hex.as_str)
    push_str_bytes!(mut out, "\r\n")
    k = 0
    while k < take_n
      out.push!(body[pos + k])
      k += 1
    end
    push_str_bytes!(mut out, "\r\n")
    pos += take_n
  end
  push_str_bytes!(mut out, "0\r\n\r\n")
  out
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

# ---- Multipart/form-data (Server Parser + Binary Client Builder) ----

pub struct MultipartPart
  name: String
  filename: Option[String]
  content_type: Option[String]
  headers: Array[HttpHeader]
  data: Array[UInt8]
end

impl MultipartPart
  pub def data_str -> String
    bytes_to_string(@data)
  end

  pub def is_file? -> Bool
    @filename.some?
  end

  pub def header(name: Str) -> Option[String]
    n = @headers.size.to_int
    i = 0
    while i < n
      if @headers[i].name.as_str.casecmp?(name)
        return Some(@headers[i].value.to_string)
      end
      i += 1
    end
    None
  end
end

def unescape_quoted_string(s: Str) -> String
  len = s.size.to_int
  sb = StringBuf.with_capacity(s.size)
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 92_u8 && i + 1 < len
      sb.push_byte!(s.byte_at(i + 1))
      i += 2
    else
      sb.push_byte!(b)
      i += 1
    end
  end
  sb.freeze
end

def extract_header_param(header_val: Str, param_name: Str) -> Option[String]
  len = header_val.size.to_int
  pos = 0
  while pos < len
    # Skip leading whitespace / semicolons
    while pos < len && (header_val.byte_at(pos) == 32_u8 || header_val.byte_at(pos) == 9_u8 || header_val.byte_at(pos) == 59_u8)
      pos += 1
    end
    break if pos >= len
    # Read parameter name up to '=' or ';'
    k_start = pos
    while pos < len && header_val.byte_at(pos) != 61_u8 && header_val.byte_at(pos) != 59_u8
      pos += 1
    end
    k = header_val.slice(k_start, pos).trim
    if pos >= len || header_val.byte_at(pos) == 59_u8
      pos += 1
      next
    end
    # Skip '=' and optional spaces
    pos += 1
    while pos < len && (header_val.byte_at(pos) == 32_u8 || header_val.byte_at(pos) == 9_u8)
      pos += 1
    end
    val = ""
    if pos < len && header_val.byte_at(pos) == 34_u8
      # Quoted string
      pos += 1
      v_start = pos
      while pos < len
        b = header_val.byte_at(pos)
        if b == 92_u8 && pos + 1 < len
          pos += 2
        elsif b == 34_u8
          break
        else
          pos += 1
        end
      end
      val = unescape_quoted_string(header_val.slice(v_start, pos))
      if pos < len && header_val.byte_at(pos) == 34_u8
        pos += 1
      end
      # Advance to next ';'
      while pos < len && header_val.byte_at(pos) != 59_u8
        pos += 1
      end
    else
      v_start = pos
      while pos < len && header_val.byte_at(pos) != 59_u8
        pos += 1
      end
      val = header_val.slice(v_start, pos).trim.to_string
    end
    if k.casecmp?(param_name)
      return Some(val)
    end
  end
  None
end

# Binary-safe RFC 7578 / RFC 2046 `multipart/form-data` parser.
pub def parse_multipart(content_type: Str, body: Bytes) -> Result[Array[MultipartPart], IoError]
  ct_low = ascii_lower(content_type)
  if !ct_low.as_str.trim.starts_with?("multipart/")
    return Err(IoError.invalid("multipart: Content-Type is not multipart/*"))
  end
  b_opt = extract_header_param(content_type, "boundary")
  if b_opt.none?
    return Err(IoError.invalid("multipart: missing boundary parameter in Content-Type"))
  end
  boundary = b_opt.unwrap
  blen = boundary.size.to_int
  if blen == 0 || blen > 70 || !header_safe?(boundary.as_str)
    return Err(IoError.invalid("multipart: invalid boundary length or characters"))
  end

  first_delim = str_to_byte_array("--#{boundary}".as_str)
  next_delim = str_to_byte_array("\r\n--#{boundary}".as_str)
  total = body.size.to_int

  pos = find_bytes_pattern(body, 0, first_delim)
  if pos < 0
    return Err(IoError.invalid("multipart: opening boundary not found"))
  end
  pos = pos + first_delim.size.to_int

  parts = Array[MultipartPart].new
  while pos < total
    # Closing boundary "--"
    if pos + 1 < total && body[pos] == 45_u8 && body[pos + 1] == 45_u8
      return Ok(parts)
    end
    # Optional linear whitespace before CRLF
    while pos < total && (body[pos] == 32_u8 || body[pos] == 9_u8)
      pos += 1
    end
    if pos + 1 >= total || body[pos] != 13_u8 || body[pos + 1] != 10_u8
      return Err(IoError.invalid("multipart: expected CRLF after boundary"))
    end
    pos += 2

    # Find end of part headers (\r\n\r\n) or empty header block (\r\n)
    hdr_end = -1
    data_start = -1
    if pos + 1 < total && body[pos] == 13_u8 && body[pos + 1] == 10_u8
      hdr_end = pos
      data_start = pos + 2
    else
      sep_pat = str_to_byte_array("\r\n\r\n")
      sep = find_bytes_pattern(body, pos, sep_pat)
      if sep < 0
        return Err(IoError.invalid("multipart: part header block missing CRLFCRLF terminator"))
      end
      hdr_end = sep
      data_start = sep + 4
    end

    # Parse part headers
    part_hdrs = Array[HttpHeader].new
    p_name = ""
    p_filename: Option[String] = None
    p_ct: Option[String] = None

    if hdr_end > pos
      hsb = StringBuf.with_capacity((hdr_end - pos).to_size)
      hi = pos
      while hi < hdr_end
        hsb.push_byte!(body[hi])
        hi += 1
      end
      hblock = hsb.freeze
      hstr = hblock.as_str
      hpos = 0
      hlen = hstr.size.to_int
      while hpos < hlen
        rest = hstr.slice(hpos, hlen)
        eol = rest.index_of_str("\r\n")
        line = if eol < 0 then rest else rest.slice(0, eol) end
        colon = line.index_of(':')
        if colon > 0
          kn = line.slice(0, colon).trim
          kv = line.slice(colon + 1, line.size).trim
          part_hdrs.push!(HttpHeader.new(name: kn.to_string, value: kv.to_string))
          if kn.casecmp?("Content-Disposition")
            if n_opt = extract_header_param(kv, "name")
              p_name = n_opt
            end
            if fn_opt = extract_header_param(kv, "filename")
              p_filename = Some(fn_opt)
            end
          elsif kn.casecmp?("Content-Type")
            p_ct = Some(kv.to_string)
          end
        end
        break if eol < 0
        hpos = hpos + eol + 2
      end
    end

    # Find next boundary delimiter in binary body
    delim_pos = find_bytes_pattern(body, data_start, next_delim)
    if delim_pos < 0
      return Err(IoError.invalid("multipart: truncated part (missing next/closing boundary)"))
    end

    part_len = delim_pos - data_start
    pdata = Array[UInt8].with_capacity(part_len.to_size)
    k = 0
    while k < part_len
      pdata.push!(body[data_start + k])
      k += 1
    end

    parts.push!(MultipartPart.new(
      name: p_name,
      filename: take p_filename,
      content_type: take p_ct,
      headers: take part_hdrs,
      data: take pdata
    ))

    pos = delim_pos + next_delim.size.to_int
  end

  Err(IoError.invalid("multipart: missing closing '--boundary--' marker"))
end

# Client-side binary-safe `multipart/form-data` builder with CSPRNG boundary & header-injection protection.
pub struct MultipartBuilder
  boundary: String
  body: Array[UInt8]
end

impl MultipartBuilder
  pub def new -> MultipartBuilder
    rnd = rand.csprng_bytes(16)
    hex = bytes_to_hex_str(rnd)
    MultipartBuilder.new(
      boundary: "----DemantoidForm#{hex}",
      body: Array[UInt8].with_capacity(256_u64)
    )
  end

  pub def with_boundary(boundary: Str) -> MultipartBuilder
    clean = sanitize_header_val(boundary)
    b = if clean.empty? then "----DemantoidFormBoundary" else clean end
    MultipartBuilder.new(
      boundary: b,
      body: Array[UInt8].with_capacity(256_u64)
    )
  end

  pub def field!(name: Str, value: Str)
    safe_name = sanitize_quoted_param(name)
    push_str_bytes!(mut @body, "--")
    push_str_bytes!(mut @body, @boundary.as_str)
    push_str_bytes!(mut @body, "\r\nContent-Disposition: form-data; name=\"")
    push_str_bytes!(mut @body, safe_name.as_str)
    push_str_bytes!(mut @body, "\"\r\n\r\n")
    push_str_bytes!(mut @body, value)
    push_str_bytes!(mut @body, "\r\n")
  end

  pub def file_bytes!(field_name: Str, filename: Str, content_type: Str, data: Bytes)
    safe_field = sanitize_quoted_param(field_name)
    safe_file = sanitize_quoted_param(filename)
    ct_raw = if content_type.empty? then "application/octet-stream" else content_type end
    safe_ct = sanitize_header_val(ct_raw)
    push_str_bytes!(mut @body, "--")
    push_str_bytes!(mut @body, @boundary.as_str)
    push_str_bytes!(mut @body, "\r\nContent-Disposition: form-data; name=\"")
    push_str_bytes!(mut @body, safe_field.as_str)
    push_str_bytes!(mut @body, "\"; filename=\"")
    push_str_bytes!(mut @body, safe_file.as_str)
    push_str_bytes!(mut @body, "\"\r\nContent-Type: ")
    push_str_bytes!(mut @body, safe_ct.as_str)
    push_str_bytes!(mut @body, "\r\n\r\n")
    push_bytes_slice!(mut @body, data)
    push_str_bytes!(mut @body, "\r\n")
  end

  pub def file!(field_name: Str, filename: Str, content_type: Str, data: Str)
    file_bytes!(field_name, filename, content_type, data.as_bytes)
  end

  pub def content_type -> String
    "multipart/form-data; boundary=#{@boundary}"
  end

  pub def build -> Array[UInt8]
    out = copy_byte_array(@body)
    push_str_bytes!(mut out, "--")
    push_str_bytes!(mut out, @boundary.as_str)
    push_str_bytes!(mut out, "--\r\n")
    out
  end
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
    safe_fn = sanitize_quoted_param(field_names[i].as_str)
    buf << "--#{boundary}\r\n"
    buf << "Content-Disposition: form-data; name=\"#{safe_fn}\"\r\n\r\n"
    buf << field_vals[i]
    buf << "\r\n"
    i += 1
  end
  if !file_field.empty?
    ct = if file_content_type.empty? then "application/octet-stream" else file_content_type end
    safe_ff = sanitize_quoted_param(file_field)
    safe_f = sanitize_quoted_param(file_name)
    safe_ct = sanitize_header_val(ct)
    buf << "--#{boundary}\r\n"
    buf << "Content-Disposition: form-data; name=\"#{safe_ff}\"; filename=\"#{safe_f}\"\r\n"
    buf << "Content-Type: #{safe_ct}\r\n\r\n"
    buf << file_data
    buf << "\r\n"
  end
  buf << "--#{boundary}--\r\n"
  buf.freeze
end

# ---- Server-Sent Events (SSE / text/event-stream) ----

pub struct SseEvent
  event: String
  data: String
  id: String
  retry_ms: Int64
end

impl SseEvent
  pub def data(data: Str) -> SseEvent
    SseEvent.new(event: "", data: data.to_string, id: "", retry_ms: -1)
  end

  pub def named(event: Str, data: Str) -> SseEvent
    SseEvent.new(event: sanitize_header_val(event), data: data.to_string, id: "", retry_ms: -1)
  end

  pub def with_id!(id: Str)
    @id = sanitize_header_val(id)
  end

  pub def with_retry!(ms: Int64)
    @retry_ms = ms
  end

  pub def format -> String
    sb = StringBuf.with_capacity(@data.size + 64_u64)
    if !@id.empty?
      sb << "id: #{@id}\n"
    end
    if !@event.empty?
      sb << "event: #{@event}\n"
    end
    if @retry_ms >= 0
      sb << "retry: #{@retry_ms}\n"
    end
    d = @data.as_str
    dlen = d.size.to_int
    if dlen == 0
      sb << "data:\n"
    else
      pos = 0
      while pos <= dlen
        rest = d.slice(pos, dlen)
        nl = rest.index_of('\n')
        raw_line = if nl < 0 then rest else rest.slice(0, nl) end
        line = raw_line.strip_suffix("\r")
        sb << "data: "
        sb << line
        sb.push_byte!(10_u8)
        break if nl < 0
        pos = pos + nl + 1
      end
    end
    sb.push_byte!(10_u8)
    sb.freeze
  end
end

pub def basic_auth(user: Str, pass: Str) -> String
  creds = "#{user}:#{pass}"
  "Basic #{encoding.base64_encode(creds.as_bytes)}"
end

pub def bearer_auth(token: Str) -> String
  "Bearer #{token}"
end

# ============================================================
# 7. Binary-Safe `HttpRequest`, `HttpResponse` & Static File Helpers
# ============================================================

pub struct HttpRequest
  method: String
  path: String
  raw_query: String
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
      raw_query: qs.to_string,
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
      raw_query: qs.to_string,
      version: "HTTP/1.1",
      headers: HttpHeaders.new,
      body_bytes: copy_byte_array(body),
      param_keys: Array[String].new,
      param_vals: Array[String].new
    )
  end

  pub def target -> String
    if @raw_query.empty?
      @path.to_string
    else
      "#{@path}?#{@raw_query}"
    end
  end

  pub def query_string -> String
    @raw_query.to_string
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

  pub def query(name: Str) -> String
    url.query_get(@raw_query.as_str, name).unwrap_or("")
  end

  pub def query_param(name: Str) -> String
    url.query_get(@raw_query.as_str, name).unwrap_or("")
  end

  pub def query_all(name: Str) -> Array[String]
    url.query_get_all(@raw_query.as_str, name)
  end

  pub def form_fields -> Array[(String, String)]
    form_decode(body_str.as_str)
  end

  pub def form_field(name: Str) -> String
    fields = form_fields
    n = fields.size.to_int
    i = 0
    while i < n
      k, v = fields[i]
      return v if k.as_str == name
      i += 1
    end
    ""
  end

  pub def multipart_parts -> Result[Array[MultipartPart], IoError]
    ct = @headers.get("Content-Type")
    parse_multipart(ct.as_str, @body_bytes.as_bytes)
  end

  pub def body_str -> String
    bytes_to_string(@body_bytes)
  end

  pub def clone -> HttpRequest
    pk = Array[String].with_capacity(@param_keys.size)
    pv = Array[String].with_capacity(@param_vals.size)
    i = 0
    while i < @param_keys.size.to_int
      pk.push!(@param_keys[i].to_string)
      i += 1
    end
    j = 0
    while j < @param_vals.size.to_int
      pv.push!(@param_vals[j].to_string)
      j += 1
    end
    HttpRequest.new(
      method: @method.to_string,
      path: @path.to_string,
      raw_query: @raw_query.to_string,
      version: @version.to_string,
      headers: @headers.clone,
      body_bytes: copy_byte_array(@body_bytes),
      param_keys: take pk,
      param_vals: take pv
    )
  end

  pub def format_bytes -> Array[UInt8]
    blen = @body_bytes.size.to_int
    out = Array[UInt8].with_capacity((blen + 192).to_size)
    push_sanitized_target_bytes!(mut out, @method.as_str)
    out.push!(32_u8)
    push_sanitized_target_bytes!(mut out, @path.as_str)
    if !@raw_query.empty?
      out.push!(63_u8)
      push_sanitized_target_bytes!(mut out, @raw_query.as_str)
    end
    out.push!(32_u8)
    push_sanitized_target_bytes!(mut out, @version.as_str)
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

# Parses a single HTTP `Range: bytes=start-end` header against `total_len`.
# Returns (status_code, start, end): status 206 on valid range, 416 on unsatisfiable, 200 if not a byte range.
def parse_byte_range(range_hdr: Str, total_len: Int64) -> (Int64, Int64, Int64)
  r = range_hdr.trim
  return (200, 0, total_len - 1) if r.empty?
  low = ascii_lower(r)
  if !low.as_str.starts_with?("bytes=")
    return (200, 0, total_len - 1)
  end
  spec = r.slice(6, r.size).trim
  # Only single range supported; ignore multi-range or take first if needed -> treat comma as full 200
  if spec.index_of(',') >= 0
    return (200, 0, total_len - 1)
  end
  dash = spec.index_of('-')
  return (416, 0, 0) if dash < 0 || total_len <= 0
  left = spec.slice(0, dash).trim
  right = spec.slice(dash + 1, spec.size).trim
  if left.empty?
    # Suffix range: bytes=-N
    suffix = parse_nonneg_dec(right)
    return (416, 0, 0) if suffix <= 0
    start_b = if suffix >= total_len then 0 else total_len - suffix end
    return (206, start_b, total_len - 1)
  end
  start_b = parse_nonneg_dec(left)
  return (416, 0, 0) if start_b < 0 || start_b >= total_len
  if right.empty?
    return (206, start_b, total_len - 1)
  end
  end_b = parse_nonneg_dec(right)
  return (416, 0, 0) if end_b < 0 || end_b < start_b
  clamped_end = if end_b >= total_len then total_len - 1 else end_b end
  (206, start_b, clamped_end)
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

  # Builds a `Transfer-Encoding: chunked` binary-safe HTTP response.
  pub def chunked(status: Int64, content_type: Str, body: Bytes) -> HttpResponse
    hdrs = HttpHeaders.new
    if !content_type.empty?
      hdrs.set!("Content-Type", content_type)
    end
    hdrs.set!("Transfer-Encoding", "chunked")
    encoded = chunked_encode_bytes(body, 8192)
    HttpResponse.new(
      status: status,
      reason: status_text(status).to_string,
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: take encoded
    )
  end

  # Builds a `text/event-stream` Server-Sent Events response from a list of `SseEvent`s.
  pub def sse(events: Array[SseEvent]) -> HttpResponse
    hdrs = HttpHeaders.new
    hdrs.set!("Content-Type", "text/event-stream")
    hdrs.set!("Cache-Control", "no-cache")
    sb = StringBuf.with_capacity(256)
    i = 0
    while i < events.size.to_int
      sb << events[i].format
      i += 1
    end
    body_s = sb.freeze
    HttpResponse.new(
      status: 200,
      reason: "OK",
      version: "HTTP/1.1",
      headers: take hdrs,
      body_bytes: str_to_byte_array(body_s.as_str)
    )
  end

  # Serves a static file under `root_dir` with path-traversal protection, MIME detection, ETag, and optional `Range` / `If-None-Match`.
  pub def file_with_range(root_dir: Str, rel_path: Str, range_hdr: Str, if_none_match: Str) -> HttpResponse
    return HttpResponse.text(403, "Forbidden") if root_dir.empty?
    dec_res = url.decode(rel_path)
    if dec_res.err?
      return HttpResponse.text(400, "Bad Request")
    end
    decoded = dec_res.unwrap
    ds = decoded.as_str
    # Reject NUL bytes and backslashes
    i = 0
    while i < ds.size.to_int
      b = ds.byte_at(i)
      return HttpResponse.text(403, "Forbidden") if b == 0_u8 || b == 92_u8
      i += 1
    end
    # Strip leading slashes
    rel = ds
    while rel.starts_with?("/")
      rel = rel.slice(1, rel.size)
    end
    rel_final = if rel.empty? then "index.html".to_string else rel.to_string end
    # Explicit segment check for ".." before joining
    segs = path.split_components(rel_final.as_str)
    si = 0
    while si < segs.size.to_int
      if segs[si].as_str == ".."
        return HttpResponse.text(403, "Forbidden")
      end
      si += 1
    end
    if !path.is_within_root?(root_dir, rel_final.as_str)
      return HttpResponse.text(403, "Forbidden")
    end

    root_real_res = fs.realpath(root_dir)
    if root_real_res.err?
      return HttpResponse.text(404, "Not Found")
    end
    root_real = root_real_res.unwrap

    candidate = path.join(root_real.as_str, rel_final.as_str)
    if fs.is_dir?(candidate.as_str)
      candidate = path.join(candidate.as_str, "index.html")
    end

    file_real_res = fs.realpath(candidate.as_str)
    if file_real_res.err?
      return HttpResponse.text(404, "Not Found")
    end
    file_real = file_real_res.unwrap
    # Re-verify canonical realpath stays inside root_real (blocks symlink escape!)
    if !path.is_within_root?(root_real.as_str, file_real.as_str)
      return HttpResponse.text(403, "Forbidden")
    end

    meta_res = fs.stat(file_real.as_str)
    if meta_res.err?
      return HttpResponse.text(404, "Not Found")
    end
    meta = meta_res.unwrap
    if !meta.is_file?
      return HttpResponse.text(404, "Not Found")
    end

    etag = "\"#{meta.size}-#{meta.modified_ms}-#{meta.inode}\""
    mime = mime_from_ext(path.extname(file_real.as_str))

    if !if_none_match.empty? && if_none_match.trim == etag.as_str
      res304 = HttpResponse.of(304, "")
      res304.set_header!("ETag", etag.as_str)
      res304.set_header!("Accept-Ranges", "bytes")
      return res304
    end

    raw_res = fs.read_bytes(file_real.as_str)
    if raw_res.err?
      return HttpResponse.text(500, "Internal Server Error")
    end
    raw = raw_res.unwrap
    total = raw.size.to_int

    if !range_hdr.empty?
      r_status, r_start, r_end = parse_byte_range(range_hdr, total)
      if r_status == 416
        res416 = HttpResponse.text(416, "Range Not Satisfiable")
        res416.set_header!("Content-Range", "bytes */#{total}")
        res416.set_header!("Accept-Ranges", "bytes")
        return res416
      elsif r_status == 206
        part = slice_byte_array(raw, r_start, r_end + 1)
        res206 = HttpResponse.bytes(206, mime, part)
        res206.set_header!("Content-Range", "bytes #{r_start}-#{r_end}/#{total}")
        res206.set_header!("Accept-Ranges", "bytes")
        res206.set_header!("ETag", etag.as_str)
        return res206
      end
    end

    res = HttpResponse.bytes(200, mime, raw)
    res.set_header!("ETag", etag.as_str)
    res.set_header!("Accept-Ranges", "bytes")
    res
  end

  pub def file(root_dir: Str, rel_path: Str) -> HttpResponse
    HttpResponse.file_with_range(root_dir, rel_path, "", "")
  end

  pub def file_for_request(root_dir: Str, rel_path: Str, req: HttpRequest) -> HttpResponse
    HttpResponse.file_with_range(root_dir, rel_path, req.header("Range").as_str, req.header("If-None-Match").as_str)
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

  pub def clone -> HttpResponse
    HttpResponse.new(
      status: @status,
      reason: @reason.to_string,
      version: @version.to_string,
      headers: @headers.clone,
      body_bytes: copy_byte_array(@body_bytes)
    )
  end

  pub def with_header(name: Str, val: Str) -> HttpResponse
    out = clone
    out.set_header!(name, val)
    out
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

# ---- Streaming Chunked & SSE Writers (Generic over any `Writer`) ----

pub def write_chunk_head![W: Writer](mut stream: W, status: Int64, content_type: Str, headers: HttpHeaders) -> Result[Unit, IoError]
  hdrs = headers.clone
  if !content_type.empty? && !hdrs.has?("Content-Type")
    hdrs.set!("Content-Type", content_type)
  end
  _ = hdrs.remove!("Content-Length")
  hdrs.set!("Transfer-Encoding", "chunked")
  head = "HTTP/1.1 #{status} #{status_text(status)}\r\n#{hdrs.format}\r\n"
  try io.write_all!(mut stream, head.as_bytes)
  try stream.flush!
  Ok(Unit)
end

pub def write_chunk![W: Writer](mut stream: W, data: Bytes) -> Result[Unit, IoError]
  len = data.size.to_int
  return Ok(Unit) if len == 0
  prefix = "#{int_to_hex(len)}\r\n"
  try io.write_all!(mut stream, prefix.as_bytes)
  try io.write_all!(mut stream, data)
  try io.write_all!(mut stream, "\r\n".as_bytes)
  try stream.flush!
  Ok(Unit)
end

pub def write_chunk_end![W: Writer](mut stream: W) -> Result[Unit, IoError]
  try io.write_all!(mut stream, "0\r\n\r\n".as_bytes)
  try stream.flush!
  Ok(Unit)
end

pub def write_sse_headers![W: Writer](mut stream: W) -> Result[Unit, IoError]
  head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\nTransfer-Encoding: chunked\r\n\r\n"
  try io.write_all!(mut stream, head.as_bytes)
  try stream.flush!
  Ok(Unit)
end

pub def write_sse_event![W: Writer](mut stream: W, ev: SseEvent) -> Result[Unit, IoError]
  formatted = ev.format
  write_chunk!(mut stream, formatted.as_bytes)
end

# ============================================================
# 8. HTTP/1.1 Parser (Smuggling Guard + Limits + Chunked + Gzip/Deflate)
# ============================================================

def parse_header_block_limit(block: Str, max_headers: Int64) -> Result[HttpHeaders, ParseError]
  hdrs = HttpHeaders.new
  len = block.size.to_int
  pos = 0
  count = 0
  lim = if max_headers > 0 then max_headers else 128 end
  while pos < len
    rest = block.slice(pos, len)
    crlf = rest.index_of_str("\r\n")
    line = if crlf < 0 then rest else rest.slice(0, crlf) end
    if !line.empty?
      count += 1
      if count > lim
        return Err(ParseError.at(pos, "HTTP header count exceeds limit (#{lim})"))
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

def parse_header_block(block: Str) -> Result[HttpHeaders, ParseError]
  parse_header_block_limit(block, 128)
end

# RFC 9112 §3.2 request-target safety guard: rejects whitespace, CRLF, NUL, and control chars (CWE-113 / CWE-444).
pub def request_target_safe?(s: Str) -> Bool
  n = s.size.to_int
  return false if n == 0
  i = 0
  while i < n
    b = s.byte_at(i)
    return false if b <= 32_u8 || b >= 127_u8
    i += 1
  end
  true
end

def push_sanitized_target_bytes!(mut out: Array[UInt8], s: Str)
  n = s.size.to_int
  i = 0
  while i < n
    b = s.byte_at(i)
    if b > 32_u8 && b < 127_u8
      out.push!(b)
    end
    i += 1
  end
end

# RFC 9112 §6.3 strict Transfer-Encoding validator across ALL Transfer-Encoding header lines:
# accepts ONLY a single final `chunked` coding (rejects obfuscated/stacked/duplicate chunked codings).
def te_is_valid_chunked?(hdrs: HttpHeaders) -> Bool
  tes = hdrs.get_all("Transfer-Encoding")
  n = tes.size.to_int
  return false if n == 0
  chunked_count = 0
  total_codings = 0
  i = 0
  while i < n
    raw = tes[i].as_str
    rlen = raw.size.to_int
    pos = 0
    while pos < rlen
      c_idx = raw.slice(pos, rlen).index_of(',')
      seg_end = if c_idx < 0 then rlen else pos + c_idx end
      tok = ascii_lower(raw.slice(pos, seg_end).trim)
      if !tok.empty?
        total_codings += 1
        if tok == "chunked"
          chunked_count += 1
        else
          return false
        end
      end
      pos = seg_end + 1
    end
    i += 1
  end
  total_codings == 1 && chunked_count == 1
end

def decode_framed_body_bytes(hdrs: HttpHeaders, raw: Array[UInt8], body_off: Int64) -> Result[Array[UInt8], ParseError]
  has_cl = hdrs.has?("Content-Length")
  has_te = hdrs.has?("Transfer-Encoding")
  # RFC 9112 §6.3 Request Smuggling Guard
  if has_cl && has_te
    return Err(ParseError.at(body_off, "HTTP smuggling guard: both Content-Length and Transfer-Encoding present"))
  end
  if has_te
    if te_is_valid_chunked?(hdrs)
      return chunked_decode_bytes(raw, body_off)
    end
    return Err(ParseError.at(body_off, "HTTP unsupported or invalid Transfer-Encoding: #{hdrs.get("Transfer-Encoding")}"))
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
    raw_query: qs.to_string,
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
# 9. DoS-Hardened Incremental HTTP/1.1 Stream I/O (Shared by HTTP & HTTPS)
# ============================================================

pub struct HttpServerConfig
  max_header_bytes: Int64
  max_headers: Int64
  max_body_bytes: Int64
  read_timeout_ms: Int64
  write_timeout_ms: Int64
  keep_alive_timeout_ms: Int64
  max_keep_alive_requests: Int64
  max_workers: Int64
end

impl HttpServerConfig
  pub def default -> HttpServerConfig
    HttpServerConfig.new(
      max_header_bytes: 65536,
      max_headers: 128,
      max_body_bytes: 10485760,
      read_timeout_ms: 15000,
      write_timeout_ms: 15000,
      keep_alive_timeout_ms: 5000,
      max_keep_alive_requests: 100,
      max_workers: 8
    )
  end

  pub def with_max_header_bytes!(n: Int64)
    @max_header_bytes = n
  end

  pub def with_max_headers!(n: Int64)
    @max_headers = n
  end

  pub def with_max_body_bytes!(n: Int64)
    @max_body_bytes = n
  end

  pub def with_read_timeout!(ms: Int64)
    @read_timeout_ms = ms
  end

  pub def with_write_timeout!(ms: Int64)
    @write_timeout_ms = ms
  end

  pub def with_keep_alive_timeout!(ms: Int64)
    @keep_alive_timeout_ms = ms
  end

  pub def with_max_keep_alive_requests!(n: Int64)
    @max_keep_alive_requests = n
  end

  pub def with_max_workers!(n: Int64)
    @max_workers = n
  end

  pub def clone -> HttpServerConfig
    HttpServerConfig.new(
      max_header_bytes: @max_header_bytes,
      max_headers: @max_headers,
      max_body_bytes: @max_body_bytes,
      read_timeout_ms: @read_timeout_ms,
      write_timeout_ms: @write_timeout_ms,
      keep_alive_timeout_ms: @keep_alive_timeout_ms,
      max_keep_alive_requests: @max_keep_alive_requests,
      max_workers: @max_workers
    )
  end
end

struct HttpReadErr
  status: Int64
  detail: String
end

struct HttpReadOutcome
  eof: Bool
  error_status: Int64
  error_detail: String
  req: HttpRequest
end

def read_outcome_eof -> HttpReadOutcome
  HttpReadOutcome.new(
    eof: true,
    error_status: 0,
    error_detail: "",
    req: HttpRequest.of("GET", "/", "")
  )
end

def read_outcome_err(status: Int64, detail: Str) -> HttpReadOutcome
  HttpReadOutcome.new(
    eof: false,
    error_status: status,
    error_detail: detail.to_string,
    req: HttpRequest.of("GET", "/", "")
  )
end

def read_outcome_ok(take req: HttpRequest) -> HttpReadOutcome
  HttpReadOutcome.new(
    eof: false,
    error_status: 0,
    error_detail: "",
    req: take req
  )
end

def read_more_into![R: Reader](mut stream: R, mut buf: Array[UInt8], max_chunk: Int64) -> Result[Int64, IoError]
  tmp = Array[UInt8].new
  n = try stream.read!(mut tmp, max_chunk)
  i = 0
  while i < n
    buf.push!(tmp[i])
    i += 1
  end
  Ok(n)
end

def compact_buffer!(mut buf: Array[UInt8], mut pos: Int64)
  return if pos <= 0
  n = buf.size.to_int
  if pos >= n
    buf.clear!
    pos = 0
    return
  end
  rem = n - pos
  i = 0
  while i < rem
    buf[i] = buf[pos + i]
    i += 1
  end
  buf.resize!(rem.to_size)
  pos = 0
end

def copy_tail_into!(src: Array[UInt8], start: Int64, mut dst: Array[UInt8])
  dst.clear!
  n = src.size.to_int
  i = start
  while i < n
    dst.push!(src[i])
    i += 1
  end
end

# Real incremental RFC 9112 §7.1 chunked body reader (O(N), binary-safe, immune to embedded "0\r\n\r\n", enforces max_body_bytes).
def read_chunked_body_incremental![R: Reader](
    mut stream: R,
    mut buf: Array[UInt8],
    mut pos: Int64,
    max_body_bytes: Int64,
    max_trailer_bytes: Int64
  ) -> Result[Array[UInt8], HttpReadErr]
  out = Array[UInt8].new
  max_b = if max_body_bytes >= 0 then max_body_bytes else 10485760 end
  max_t = if max_trailer_bytes > 0 then max_trailer_bytes else 65536 end

  while true
    # 1. Read until CRLF for chunk-size line
    crlf = find_crlf_from(buf, pos)
    while crlf < 0
      if buf.size.to_int - pos > 4096
        return Err(HttpReadErr.new(status: 400, detail: "HTTP chunk size line too long"))
      end
      r = read_more_into!(mut stream, mut buf, 4096)
      if r.err?
        return Err(HttpReadErr.new(status: 400, detail: r.unwrap_err.detail.as_str.to_string))
      end
      if r.unwrap == 0
        return Err(HttpReadErr.new(status: 400, detail: "HTTP unexpected EOF reading chunk size"))
      end
      crlf = find_crlf_from(buf, pos)
    end

    size_line = bytes_slice_to_string(buf, pos, crlf)
    sv = size_line.as_str
    semi = sv.index_of(';')
    hex_part = if semi < 0 then sv else sv.slice(0, semi) end
    chunk_len = parse_hex_i64(hex_part)
    if chunk_len < 0
      return Err(HttpReadErr.new(status: 400, detail: "HTTP invalid chunk size hex"))
    end
    pos = crlf + 2

    # 2. Terminating 0-chunk + optional trailer-section + final CRLF
    if chunk_len == 0
      trailer_bytes = 0
      while true
        tcrlf = find_crlf_from(buf, pos)
        while tcrlf < 0
          if trailer_bytes + (buf.size.to_int - pos) > max_t
            return Err(HttpReadErr.new(status: 431, detail: "HTTP chunked trailer section too large"))
          end
          r = read_more_into!(mut stream, mut buf, 4096)
          if r.err?
            return Err(HttpReadErr.new(status: 400, detail: r.unwrap_err.detail.as_str.to_string))
          end
          if r.unwrap == 0
            return Err(HttpReadErr.new(status: 400, detail: "HTTP unexpected EOF in chunked trailers"))
          end
          tcrlf = find_crlf_from(buf, pos)
        end
        line_len = tcrlf - pos
        pos = tcrlf + 2
        if line_len == 0
          break
        end
        trailer_bytes += line_len + 2
        if trailer_bytes > max_t
          return Err(HttpReadErr.new(status: 431, detail: "HTTP chunked trailer section exceeds limit"))
        end
      end
      return Ok(out)
    end

    # 3. Enforce max_body_bytes BEFORE buffering chunk payload
    if out.size.to_int + chunk_len > max_b
      return Err(HttpReadErr.new(status: 413, detail: "HTTP chunked body exceeds max_body_bytes (#{max_b})"))
    end

    # 4. Ensure exact `chunk_len + 2` bytes are available (data + trailing CRLF)
    need = chunk_len + 2
    while buf.size.to_int - pos < need
      rem_need = need - (buf.size.to_int - pos)
      to_read = if rem_need > 16384 then 16384 elsif rem_need < 4096 then 4096 else rem_need end
      r = read_more_into!(mut stream, mut buf, to_read)
      if r.err?
        return Err(HttpReadErr.new(status: 400, detail: r.unwrap_err.detail.as_str.to_string))
      end
      if r.unwrap == 0
        return Err(HttpReadErr.new(status: 400, detail: "HTTP unexpected EOF reading chunk payload"))
      end
    end

    # 5. Copy exact `chunk_len` bytes (immune to any embedded "0\r\n\r\n"!)
    k = 0
    while k < chunk_len
      out.push!(buf[pos + k])
      k += 1
    end
    if buf[pos + chunk_len] != 13_u8 || buf[pos + chunk_len + 1] != 10_u8
      return Err(HttpReadErr.new(status: 400, detail: "HTTP chunk payload missing trailing CRLF"))
    end
    pos = pos + chunk_len + 2

    if pos >= 16384
      compact_buffer!(mut buf, mut pos)
    end
  end
  Ok(out)
end

# Validates Content-Length / Transfer-Encoding headers per RFC 9112 §6.3.
# Returns (is_chunked, content_length) or HttpReadErr (400 / 413).
def inspect_body_framing(hdrs: HttpHeaders, max_body_bytes: Int64) -> Result[(Bool, Int64), HttpReadErr]
  has_cl = hdrs.has?("Content-Length")
  has_te = hdrs.has?("Transfer-Encoding")
  if has_cl && has_te
    return Err(HttpReadErr.new(status: 400, detail: "HTTP smuggling guard: both Content-Length and Transfer-Encoding present"))
  end
  if has_te
    if te_is_valid_chunked?(hdrs)
      return Ok((true, 0))
    end
    return Err(HttpReadErr.new(status: 400, detail: "HTTP unsupported or invalid Transfer-Encoding"))
  end
  if has_cl
    cls = hdrs.get_all("Content-Length")
    first_cl = parse_nonneg_dec(cls[0].as_str)
    if first_cl < 0
      return Err(HttpReadErr.new(status: 400, detail: "HTTP invalid Content-Length value"))
    end
    i = 1
    while i < cls.size.to_int
      other = parse_nonneg_dec(cls[i].as_str)
      if other != first_cl
        return Err(HttpReadErr.new(status: 400, detail: "HTTP smuggling guard: conflicting duplicate Content-Length headers"))
      end
      i += 1
    end
    if max_body_bytes >= 0 && first_cl > max_body_bytes
      return Err(HttpReadErr.new(status: 413, detail: "HTTP Content-Length #{first_cl} exceeds max_body_bytes (#{max_body_bytes})"))
    end
    return Ok((false, first_cl))
  end
  Ok((false, 0))
end

def read_request_headers_into![R: Reader](
    mut stream: R,
    mut buf: Array[UInt8],
    cfg: HttpServerConfig,
    mut out_sep: Int64,
    mut out_chunked: Bool,
    mut out_cl: Int64
  ) -> HttpReadOutcome
  max_h = if cfg.max_header_bytes > 0 then cfg.max_header_bytes else 65536 end
  max_hc = if cfg.max_headers > 0 then cfg.max_headers else 128 end

  sep = find_crlfcrlf(buf)
  while sep < 0
    if buf.size.to_int > max_h
      return read_outcome_err(431, "HTTP request headers exceed max_header_bytes (#{max_h})")
    end
    r = read_more_into!(mut stream, mut buf, 4096)
    if r.err?
      if buf.empty?
        return read_outcome_eof
      end
      return read_outcome_err(400, r.unwrap_err.detail.as_str)
    end
    if r.unwrap == 0
      if buf.empty?
        return read_outcome_eof
      end
      return read_outcome_err(400, "HTTP request truncated before header terminator")
    end
    sep = find_crlfcrlf(buf)
  end

  if sep + 4 > max_h
    return read_outcome_err(431, "HTTP request headers exceed max_header_bytes (#{max_h})")
  end

  head_str = bytes_slice_to_string(buf, 0, sep)
  head = head_str.as_str
  first_eol = head.index_of_str("\r\n")
  req_line_str = if first_eol < 0 then head else head.slice(0, first_eol) end
  hdr_block = if first_eol < 0 then "" else head.slice(first_eol + 2, head.size) end

  rl = parse_req_line(req_line_str)
  if rl.method.empty? || rl.target.empty? || rl.version.empty?
    return read_outcome_err(400, "HTTP malformed request line")
  end
  if !header_name_safe?(rl.method)
    return read_outcome_err(400, "HTTP invalid request method")
  end
  if rl.version != "HTTP/1.1" && rl.version != "HTTP/1.0"
    return read_outcome_err(400, "HTTP unsupported version")
  end

  hdrs_res = parse_header_block_limit(hdr_block, max_hc)
  if hdrs_res.err?
    msg = hdrs_res.unwrap_err.detail
    st = if msg.as_str.contains?("count exceeds") then 431 else 400 end
    return read_outcome_err(st, msg.as_str)
  end
  hdrs = hdrs_res.unwrap

  frame_res = inspect_body_framing(hdrs, cfg.max_body_bytes)
  if frame_res.err?
    fe = frame_res.unwrap_err
    return read_outcome_err(fe.status, fe.detail.as_str)
  end
  is_chunked, content_len = frame_res.unwrap

  q = rl.target.index_of('?')
  p = if q < 0 then rl.target else rl.target.slice(0, q) end
  qs = if q < 0 then "" else rl.target.slice(q + 1, rl.target.size) end

  out_sep = sep
  out_chunked = is_chunked
  out_cl = content_len

  req = HttpRequest.new(
    method: rl.method.to_string,
    path: p.to_string,
    raw_query: qs.to_string,
    version: rl.version.to_string,
    headers: take hdrs,
    body_bytes: Array[UInt8].new,
    param_keys: Array[String].new,
    param_vals: Array[String].new
  )
  read_outcome_ok(take req)
end

def finish_request_body_into![R: Reader](
    mut stream: R,
    mut body_out: Array[UInt8],
    is_chunked: Bool,
    content_len: Int64,
    mut buf: Array[UInt8],
    body_off: Int64,
    mut leftover: Array[UInt8],
    cfg: HttpServerConfig
  ) -> (Int64, String)
  pos = body_off
  body_out.clear!
  if is_chunked
    ch_res = read_chunked_body_incremental!(mut stream, mut buf, mut pos, cfg.max_body_bytes, cfg.max_header_bytes)
    if ch_res.err?
      ce = ch_res.unwrap_err
      return (ce.status, ce.detail)
    end
    decoded = ch_res.unwrap
    k = 0
    while k < decoded.size.to_int
      body_out.push!(decoded[k])
      k += 1
    end
    copy_tail_into!(buf, pos, mut leftover)
    return (0, "")
  end

  if content_len > 0
    while buf.size.to_int - pos < content_len
      rem = content_len - (buf.size.to_int - pos)
      to_read = if rem > 16384 then 16384 elsif rem < 4096 then 4096 else rem end
      r = read_more_into!(mut stream, mut buf, to_read)
      if r.err?
        return (400, r.unwrap_err.detail.as_str.to_string)
      end
      if r.unwrap == 0
        return (400, "HTTP unexpected EOF reading request body".to_string)
      end
    end
    k = 0
    while k < content_len
      body_out.push!(buf[pos + k])
      k += 1
    end
    pos = pos + content_len
  end

  copy_tail_into!(buf, pos, mut leftover)
  (0, "")
end

# Reads one full HTTP/1.1 request from any `Reader` (`TcpStream`, `TlsStream`, `Cursor`) with default DoS limits.
pub def read_request_from![R: Reader](mut stream: R) -> Result[HttpRequest, IoError]
  cfg = HttpServerConfig.default
  buf = Array[UInt8].new
  leftover = Array[UInt8].new
  sep = -1
  is_chunked = false
  content_len = 0
  hdr_out = read_request_headers_into!(mut stream, mut buf, cfg, mut sep, mut is_chunked, mut content_len)
  if hdr_out.eof
    return Err(IoError.unexpected_eof("HTTP connection closed before request"))
  end
  if hdr_out.error_status != 0
    return Err(IoError.invalid(hdr_out.error_detail.as_str))
  end
  req = hdr_out.req.clone
  body_buf = Array[UInt8].new
  err_st, err_msg = finish_request_body_into!(mut stream, mut body_buf, is_chunked, content_len, mut buf, sep + 4, mut leftover, cfg)
  if err_st != 0
    return Err(IoError.invalid(err_msg.as_str))
  end
  req.body_bytes = take body_buf
  Ok(req)
end

# Reads one full HTTP/1.1 request on a `Reader + Writer` stream, handling `Expect: 100-continue`, keep-alive leftovers, and HTTP status error codes (400/413/431).
def read_request_rw![S: Reader + Writer](
    mut stream: S,
    mut leftover: Array[UInt8],
    cfg: HttpServerConfig
  ) -> HttpReadOutcome
  buf = copy_byte_array(leftover)
  leftover.clear!
  sep = -1
  is_chunked = false
  content_len = 0
  hdr_out = read_request_headers_into!(mut stream, mut buf, cfg, mut sep, mut is_chunked, mut content_len)
  if hdr_out.eof || hdr_out.error_status != 0
    return hdr_out
  end
  req = hdr_out.req.clone

  # RFC 9110 §10.1.1: Expect: 100-continue
  if req.version.as_str == "HTTP/1.1" && (is_chunked || content_len > 0)
    exp = ascii_lower(req.header("Expect").as_str)
    if exp.as_str.contains?("100-continue")
      w = io.write_all!(mut stream, "HTTP/1.1 100 Continue\r\n\r\n".as_bytes)
      if w.err?
        return read_outcome_err(400, "failed to write 100 Continue")
      end
      _ = stream.flush!
    end
  end

  body_buf = Array[UInt8].new
  err_st, err_msg = finish_request_body_into!(mut stream, mut body_buf, is_chunked, content_len, mut buf, sep + 4, mut leftover, cfg)
  if err_st != 0
    return read_outcome_err(err_st, err_msg.as_str)
  end
  req.body_bytes = take body_buf
  read_outcome_ok(take req)
end

# Incremental HTTP/1.1 response reader supporting keep-alive (stops cleanly at Content-Length / chunked 0-chunk / 204 / 304 / HEAD).
pub def read_response_from![R: Reader](
    mut stream: R,
    mut leftover: Array[UInt8],
    head_method: Bool,
    auto_decompress: Bool
  ) -> Result[HttpResponse, IoError]
  buf = copy_byte_array(leftover)
  leftover.clear!
  max_h = 65536
  max_b = 67108864 # 64 MiB

  # Skip any 1xx interim responses (e.g. 100 Continue)
  while true
    sep = find_crlfcrlf(buf)
    while sep < 0
      if buf.size.to_int > max_h
        return Err(IoError.invalid("HTTP response headers exceed limit"))
      end
      n = try read_more_into!(mut stream, mut buf, 4096)
      if n == 0
        return Err(IoError.unexpected_eof("HTTP response missing header terminator"))
      end
      sep = find_crlfcrlf(buf)
    end

    head_str = bytes_slice_to_string(buf, 0, sep)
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

    pos = sep + 4
    if code >= 100 && code <= 199 && code != 101
      # Interim response (e.g. 100 Continue): discard and read final response
      compact_buffer!(mut buf, mut pos)
      next
    end

    hdrs_res = parse_header_block_limit(hdr_block, 256)
    if hdrs_res.err?
      return Err(IoError.invalid(hdrs_res.unwrap_err.detail.as_str))
    end
    hdrs = hdrs_res.unwrap

    framed = Array[UInt8].new
    no_body = head_method || code == 204 || code == 304 || (code >= 100 && code <= 199)
    if !no_body
      has_cl = hdrs.has?("Content-Length")
      has_te = hdrs.has?("Transfer-Encoding")
      if has_cl && has_te
        return Err(IoError.invalid("HTTP response smuggling guard: both Content-Length and Transfer-Encoding present"))
      end
      if has_te
        if !te_is_valid_chunked?(hdrs)
          return Err(IoError.invalid("HTTP response unsupported or invalid Transfer-Encoding"))
        end
        ch_res = read_chunked_body_incremental!(mut stream, mut buf, mut pos, max_b, max_h)
        if ch_res.err?
          return Err(IoError.invalid(ch_res.unwrap_err.detail.as_str))
        end
        framed = ch_res.unwrap
      elsif has_cl
        cls = hdrs.get_all("Content-Length")
        cl_val = parse_nonneg_dec(cls[0].as_str)
        if cl_val < 0 || cl_val > max_b
          return Err(IoError.invalid("HTTP response invalid Content-Length"))
        end
        ci = 1
        while ci < cls.size.to_int
          other_cl = parse_nonneg_dec(cls[ci].as_str)
          if other_cl != cl_val
            return Err(IoError.invalid("HTTP response smuggling guard: conflicting duplicate Content-Length headers"))
          end
          ci += 1
        end
        while buf.size.to_int - pos < cl_val
          rem = cl_val - (buf.size.to_int - pos)
          to_read = if rem > 16384 then 16384 elsif rem < 4096 then 4096 else rem end
          n = try read_more_into!(mut stream, mut buf, to_read)
          if n == 0
            return Err(IoError.unexpected_eof("HTTP response body truncated"))
          end
        end
        framed = slice_byte_array(buf, pos, pos + cl_val)
        pos = pos + cl_val
      else
        # Read until EOF
        while true
          n = try read_more_into!(mut stream, mut buf, 8192)
          break if n == 0
          if buf.size.to_int - pos > max_b
            return Err(IoError.invalid("HTTP response body exceeds max limit"))
          end
        end
        framed = slice_byte_array(buf, pos, buf.size.to_int)
        pos = buf.size.to_int
      end
    end

    copy_tail_into!(buf, pos, mut leftover)

    body = try maybe_decompress_body(hdrs, framed, auto_decompress)
    return Ok(HttpResponse.new(
      status: code,
      reason: if reason_str.empty? then status_text(code).to_string else reason_str.to_string end,
      version: ver.to_string,
      headers: take hdrs,
      body_bytes: take body
    ))
  end
  Err(IoError.other("HTTP response read terminated unexpectedly"))
end

# Writes a complete HTTP/1.1 response to any `Writer` (`TcpStream`, `TlsStream`, `Cursor`).
pub def write_response_to![W: Writer](mut stream: W, res: HttpResponse) -> Result[Unit, IoError]
  wire = res.format_bytes
  try io.write_all!(mut stream, wire.as_bytes)
  try stream.flush!
  Ok(Unit)
end

# ============================================================
# 10. Real HTTP/1.1 + HTTPS Client (`HttpClient`) & Persistent `HttpConnection`
# ============================================================

# Reusable HTTP/1.1 or HTTPS Keep-Alive client connection (RAII `Drop`).
pub struct HttpConnection
  tcp: Option[TcpStream]
  tls: Option[TlsStream]
  is_tls: Bool
  host: String
  port: Int64
  leftover: Array[UInt8]
  auto_decompress: Bool
  closed: Bool
end

impl Drop for HttpConnection
  def drop!
    close!
  end
end

impl HttpConnection
  pub def connect(host: Str, port: Int64, timeout_ms: Int64) -> Result[HttpConnection, IoError]
    stream = try TcpStream.connect_timeout(host, port, timeout_ms)
    if timeout_ms > 0
      _ = stream.set_timeouts!(timeout_ms, timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    Ok(HttpConnection.new(
      tcp: Some(take stream),
      tls: None,
      is_tls: false,
      host: host.to_string,
      port: port,
      leftover: Array[UInt8].new,
      auto_decompress: true,
      closed: false
    ))
  end

  pub def connect_tls(host: Str, port: Int64, cfg: TlsConfig) -> Result[HttpConnection, IoError]
    match TlsStream.connect(host, port, cfg)
      when Err(te) then
        Err(IoError.other(te.to_s.as_str))
      when Ok(tstream) then
        Ok(HttpConnection.new(
          tcp: None,
          tls: Some(take tstream),
          is_tls: true,
          host: host.to_string,
          port: port,
          leftover: Array[UInt8].new,
          auto_decompress: true,
          closed: false
        ))
    end
  end

  pub def with_auto_decompress!(on: Bool)
    @auto_decompress = on
  end

  pub def open? -> Bool
    !@closed
  end

  pub def send!(method: Str, target: Str, headers: HttpHeaders, body: Bytes) -> Result[HttpResponse, IoError]
    return Err(IoError.invalid("HttpConnection is closed")) if @closed
    if !header_name_safe?(method)
      return Err(IoError.invalid("HTTP invalid method"))
    end
    if !target.empty? && !request_target_safe?(target)
      return Err(IoError.invalid("HTTP invalid request target (whitespace/CRLF/control byte rejected)"))
    end
    req_hdrs = headers.clone
    default_p = if @is_tls then 443 else 80 end
    if !req_hdrs.has?("Host")
      host_hdr = if @port == default_p then @host.to_string else "#{@host}:#{@port}" end
      req_hdrs.set!("Host", host_hdr.as_str)
    end
    if !req_hdrs.has?("Connection")
      req_hdrs.set!("Connection", "keep-alive")
    end
    if !req_hdrs.has?("User-Agent")
      req_hdrs.set!("User-Agent", "Demantoid-Http/1.0")
    end
    if @auto_decompress && !req_hdrs.has?("Accept-Encoding")
      req_hdrs.set!("Accept-Encoding", "gzip")
    end

    q = target.index_of('?')
    p = if q < 0 then target else target.slice(0, q) end
    qs = if q < 0 then "" else target.slice(q + 1, target.size) end
    req = HttpRequest.new(
      method: method.to_string,
      path: if p.empty? then "/" else p.to_string end,
      raw_query: qs.to_string,
      version: "HTTP/1.1",
      headers: take req_hdrs,
      body_bytes: body.to_array,
      param_keys: Array[String].new,
      param_vals: Array[String].new
    )
    wire = req.format_bytes
    is_head = method.casecmp?("HEAD")

    if @is_tls
      if ts = @tls
        @tls = None
        w_res = ts.write_all!(wire.as_bytes)
        if w_res.err?
          ts.close!
          @closed = true
          return Err(w_res.unwrap_err)
        end
        r_res = read_response_from!(mut ts, mut @leftover, is_head, @auto_decompress)
        if r_res.err?
          ts.close!
          @closed = true
          return Err(r_res.unwrap_err)
        end
        resp = r_res.unwrap
        conn_hdr = ascii_lower(resp.header("Connection").as_str)
        if conn_hdr.as_str.contains?("close")
          ts.close!
          @closed = true
        else
          @tls = Some(take ts)
        end
        return Ok(resp)
      end
      @closed = true
      return Err(IoError.invalid("HttpConnection TLS stream missing"))
    else
      if s = @tcp
        @tcp = None
        w_res = s.write_all!(wire.as_bytes)
        if w_res.err?
          s.close!
          @closed = true
          return Err(w_res.unwrap_err)
        end
        r_res = read_response_from!(mut s, mut @leftover, is_head, @auto_decompress)
        if r_res.err?
          s.close!
          @closed = true
          return Err(r_res.unwrap_err)
        end
        resp = r_res.unwrap
        conn_hdr = ascii_lower(resp.header("Connection").as_str)
        if conn_hdr.as_str.contains?("close")
          s.close!
          @closed = true
        else
          @tcp = Some(take s)
        end
        return Ok(resp)
      end
      @closed = true
      return Err(IoError.invalid("HttpConnection TCP stream missing"))
    end
  end

  pub def get!(target: Str) -> Result[HttpResponse, IoError]
    send!("GET", target, HttpHeaders.new, "".as_bytes)
  end

  pub def post!(target: Str, content_type: Str, body: Str) -> Result[HttpResponse, IoError]
    h = HttpHeaders.new
    h.set!("Content-Type", content_type)
    send!("POST", target, h, body.as_bytes)
  end

  pub def close!
    return if @closed
    @closed = true
    if s = @tcp
      @tcp = None
      s.close!
    end
    if ts = @tls
      @tls = None
      ts.close!
    end
  end
end

def request_once(
    method: Str,
    target_url: Str,
    headers: HttpHeaders,
    body: Bytes,
    timeout_ms: Int64,
    tls_cfg_opt: Option[TlsConfig],
    auto_decompress: Bool,
    keep_alive: Bool
  ) -> Result[HttpResponse, IoError]
  if !header_name_safe?(method)
    return Err(IoError.invalid("HTTP invalid method"))
  end
  if !request_target_safe?(target_url)
    return Err(IoError.invalid("HTTP invalid URL (whitespace/CRLF/control byte rejected)"))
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
    req_hdrs.set!("Connection", if keep_alive then "keep-alive" else "close" end)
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
    raw_query: parts.query.to_string,
    version: "HTTP/1.1",
    headers: take req_hdrs,
    body_bytes: body.to_array,
    param_keys: Array[String].new,
    param_vals: Array[String].new
  )

  raw_req = req.format_bytes
  is_head = method.casecmp?("HEAD")
  leftover = Array[UInt8].new

  if is_https
    use_cfg = if custom = tls_cfg_opt
      c = custom.clone
      if c.sni.empty? || !c.sni.as_str.casecmp?(connect_host)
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
    match TlsStream.connect(connect_host, p, use_cfg)
      when Err(te) then
        Err(IoError.other(te.to_s.as_str))
      when Ok(tstream) then
        w_res = tstream.write_all!(raw_req.as_bytes)
        if w_res.err?
          tstream.close!
          Err(w_res.unwrap_err)
        else
          r_res = read_response_from!(mut tstream, mut leftover, is_head, auto_decompress)
          tstream.close!
          r_res
        end
    end
  else
    stream = try TcpStream.connect_timeout(connect_host, p, timeout_ms)
    if timeout_ms > 0
      _ = stream.set_timeouts!(timeout_ms, timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    try stream.write_all!(raw_req.as_bytes)
    resp = try read_response_from!(mut stream, mut leftover, is_head, auto_decompress)
    stream.close!
    Ok(resp)
  end
end

# Strips sensitive credentials on cross-host/port redirects AND https->http downgrades (P0 security fix).
pub def strip_redirect_headers!(mut hdrs: HttpHeaders, cur_url: Str, next_url: Str)
  cur_parts = url.parse(cur_url)
  next_parts = url.parse(next_url)
  cur_host = url.hostname(cur_url)
  next_host = url.hostname(next_url)
  cur_port = url.effective_port(cur_url)
  next_port = url.effective_port(next_url)

  cross_origin = !cur_host.casecmp?(next_host) || cur_port != next_port
  scheme_downgrade = cur_parts.scheme.casecmp?("https") && next_parts.scheme.casecmp?("http")

  if cross_origin
    _ = hdrs.remove!("Authorization")
    _ = hdrs.remove!("Proxy-Authorization")
    _ = hdrs.remove!("Cookie")
    _ = hdrs.remove!("Host")
  elsif scheme_downgrade
    _ = hdrs.remove!("Authorization")
    _ = hdrs.remove!("Proxy-Authorization")
    _ = hdrs.remove!("Cookie")
  end
end

def request_with_redirects(
    method: Str,
    target_url: Str,
    headers: HttpHeaders,
    body: Bytes,
    timeout_ms: Int64,
    max_redirects: Int64,
    tls_cfg_opt: Option[TlsConfig],
    auto_decompress: Bool,
    keep_alive: Bool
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
      auto_decompress,
      keep_alive
    )
    is_redir = resp.status == 301 || resp.status == 302 || resp.status == 303 || resp.status == 307 || resp.status == 308
    if is_redir && hops < lim
      loc = resp.header("Location")
      if !loc.empty?
        next_url = url.join(cur_url.as_str, loc.as_str)
        strip_redirect_headers!(mut cur_hdrs, cur_url.as_str, next_url.as_str)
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
  keep_alive: Bool
end

impl HttpClient
  pub def new -> HttpClient
    HttpClient.new(
      timeout_ms: 10000,
      max_redirects: 5,
      default_headers: HttpHeaders.new,
      tls_config: None,
      auto_decompress: true,
      keep_alive: false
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

  pub def with_keep_alive!(on: Bool)
    @keep_alive = on
  end

  pub def set_header!(name: Str, val: Str)
    @default_headers.set!(name, val)
  end

  # Opens a persistent keep-alive `HttpConnection` to the target URL's host/port (HTTP or HTTPS).
  pub def open_connection(target_url: Str) -> Result[HttpConnection, IoError]
    parts = url.parse(target_url)
    is_https = parts.scheme.casecmp?("https")
    h = url.hostname(target_url)
    return Err(IoError.invalid("HTTP missing host in URL: #{target_url}")) if h.empty?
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
    if is_https
      use_cfg = if custom = @tls_config
        c = custom.clone
        if c.sni.empty?
          c.sni = connect_host.to_string
        end
        if @timeout_ms > 0 && c.timeout_ms <= 0
          c.with_timeout!(@timeout_ms)
        end
        c
      else
        c = TlsConfig.default(connect_host)
        if @timeout_ms > 0
          c.with_timeout!(@timeout_ms)
        end
        c
      end
      conn = try HttpConnection.connect_tls(connect_host, p, use_cfg)
      conn.with_auto_decompress!(@auto_decompress)
      Ok(conn)
    else
      conn = try HttpConnection.connect(connect_host, p, @timeout_ms)
      conn.with_auto_decompress!(@auto_decompress)
      Ok(conn)
    end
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
      @auto_decompress,
      @keep_alive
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
      @auto_decompress,
      @keep_alive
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
      @auto_decompress,
      @keep_alive
    )
  end

  pub def post_bytes(target_url: Str, content_type: Str, body: Bytes) -> Result[HttpResponse, IoError]
    merged = @default_headers.clone
    merged.set!("Content-Type", content_type)
    request_with_redirects(
      "POST",
      target_url,
      merged,
      body,
      @timeout_ms,
      @max_redirects,
      @tls_config,
      @auto_decompress,
      @keep_alive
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
      @auto_decompress,
      @keep_alive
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
      @auto_decompress,
      @keep_alive
    )
  end

  pub def post_multipart_builder(target_url: Str, builder: MultipartBuilder) -> Result[HttpResponse, IoError]
    ct = builder.content_type
    payload = builder.build
    post_bytes(target_url, ct.as_str, payload.as_bytes)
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
# 11. HttpRouter (`Fn(HttpRequest) -> HttpResponse`, Middleware, 405 Allow, HEAD Fallback)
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

def str_array_contains?(arr: Array[String], needle: Str) -> Bool
  i = 0
  while i < arr.size.to_int
    return true if arr[i].as_str.casecmp?(needle)
    i += 1
  end
  false
end

# Built-in route action kinds:
# 0 = handler_id only, 1 = text, 2 = json, 3 = echo, 4 = chunked, 5 = redirect, 6 = Fn(HttpRequest) -> HttpResponse
pub struct HttpRouter
  methods: Array[String]
  patterns: Array[String]
  handler_ids: Array[String]
  action_kinds: Array[Int64]
  action_statuses: Array[Int64]
  action_bodies: Array[String]
  action_handlers: Array[Option[Fn(HttpRequest) -> HttpResponse]]
  before_mw: Array[Fn(HttpRequest) -> Option[HttpResponse]]
  after_mw: Array[Fn(HttpRequest, HttpResponse) -> HttpResponse]
end

impl HttpRouter
  pub def new -> HttpRouter
    HttpRouter.new(
      methods: Array[String].new,
      patterns: Array[String].new,
      handler_ids: Array[String].new,
      action_kinds: Array[Int64].new,
      action_statuses: Array[Int64].new,
      action_bodies: Array[String].new,
      action_handlers: Array[Option[Fn(HttpRequest) -> HttpResponse]].new,
      before_mw: Array[Fn(HttpRequest) -> Option[HttpResponse]].new,
      after_mw: Array[Fn(HttpRequest, HttpResponse) -> HttpResponse].new
    )
  end

  pub def add!(method: Str, pattern: Str, handler_id: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!(handler_id.to_string)
    @action_kinds.push!(0)
    @action_statuses.push!(200)
    @action_bodies.push!("")
    @action_handlers.push!(None)
  end

  # Registers a first-class function/lambda/trailing-block handler for any HTTP method.
  pub def route!(method: Str, pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("fn")
    @action_kinds.push!(6)
    @action_statuses.push!(200)
    @action_bodies.push!("")
    @action_handlers.push!(Some(handler))
  end

  pub def get!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("GET", pattern, handler)
  end

  pub def post!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("POST", pattern, handler)
  end

  pub def put!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("PUT", pattern, handler)
  end

  pub def patch!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("PATCH", pattern, handler)
  end

  pub def delete!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("DELETE", pattern, handler)
  end

  pub def head!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("HEAD", pattern, handler)
  end

  pub def options!(pattern: Str, handler: Fn(HttpRequest) -> HttpResponse)
    route!("OPTIONS", pattern, handler)
  end

  # Registers a pre-dispatch middleware (`Some(resp)` short-circuits routing; `None` continues).
  pub def use_before!(mw: Fn(HttpRequest) -> Option[HttpResponse])
    @before_mw.push!(mw)
  end

  # Registers a post-dispatch middleware transforming `(req, resp) -> resp`.
  pub def use_after!(mw: Fn(HttpRequest, HttpResponse) -> HttpResponse)
    @after_mw.push!(mw)
  end

  pub def route_text!(method: Str, pattern: Str, status: Int64, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("text")
    @action_kinds.push!(1)
    @action_statuses.push!(status)
    @action_bodies.push!(body_tmpl.to_string)
    @action_handlers.push!(None)
  end

  pub def route_json!(method: Str, pattern: Str, status: Int64, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("json")
    @action_kinds.push!(2)
    @action_statuses.push!(status)
    @action_bodies.push!(body_tmpl.to_string)
    @action_handlers.push!(None)
  end

  pub def route_echo!(method: Str, pattern: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("echo")
    @action_kinds.push!(3)
    @action_statuses.push!(200)
    @action_bodies.push!("")
    @action_handlers.push!(None)
  end

  pub def route_chunked!(method: Str, pattern: Str, body_tmpl: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("chunked")
    @action_kinds.push!(4)
    @action_statuses.push!(200)
    @action_bodies.push!(body_tmpl.to_string)
    @action_handlers.push!(None)
  end

  pub def route_redirect!(method: Str, pattern: Str, status: Int64, location: Str)
    @methods.push!(method.to_string)
    @patterns.push!(pattern.to_string)
    @handler_ids.push!("redirect")
    @action_kinds.push!(5)
    @action_statuses.push!(status)
    @action_bodies.push!(location.to_string)
    @action_handlers.push!(None)
  end

  pub def clone -> HttpRouter
    out = HttpRouter.new
    n = @methods.size.to_int
    i = 0
    while i < n
      out.methods.push!(@methods[i].to_string)
      out.patterns.push!(@patterns[i].to_string)
      out.handler_ids.push!(@handler_ids[i].to_string)
      out.action_kinds.push!(@action_kinds[i])
      out.action_statuses.push!(@action_statuses[i])
      out.action_bodies.push!(@action_bodies[i].to_string)
      out.action_handlers.push!(@action_handlers[i])
      i += 1
    end
    bi = 0
    while bi < @before_mw.size.to_int
      out.before_mw.push!(@before_mw[bi])
      bi += 1
    end
    ai = 0
    while ai < @after_mw.size.to_int
      out.after_mw.push!(@after_mw[ai])
      ai += 1
    end
    out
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

  def find_route_idx(method: Str, p: Str, mut out_keys: Array[String], mut out_vals: Array[String]) -> Int64
    n = @methods.size.to_int
    i = 0
    while i < n
      m = @methods[i].as_str
      if m == "*" || m.casecmp?(method)
        out_keys.clear!
        out_vals.clear!
        if match_pattern(@patterns[i].as_str, p, mut out_keys, mut out_vals)
          return i
        end
      end
      i += 1
    end
    -1
  end

  def allowed_methods_for(p: Str) -> Array[String]
    allowed = Array[String].new
    n = @methods.size.to_int
    tmp_k = Array[String].new
    tmp_v = Array[String].new
    i = 0
    while i < n
      tmp_k.clear!
      tmp_v.clear!
      if match_pattern(@patterns[i].as_str, p, mut tmp_k, mut tmp_v)
        m = @methods[i].as_str
        if m != "*" && !str_array_contains?(allowed, m)
          allowed.push!(m.to_string)
        end
      end
      i += 1
    end
    # RFC 9110: if GET is allowed, HEAD is implicitly allowed via fallback
    if str_array_contains?(allowed, "GET") && !str_array_contains?(allowed, "HEAD")
      allowed.push!("HEAD")
    end
    allowed
  end

  pub def dispatch(req: HttpRequest) -> HttpResponse
    pkeys = Array[String].new
    pvals = Array[String].new
    is_head = req.method.as_str.casecmp?("HEAD")

    idx = find_route_idx(req.method.as_str, req.path.as_str, mut pkeys, mut pvals)
    # Automatic HEAD -> GET fallback when no explicit HEAD route is defined
    if idx < 0 && is_head
      idx = find_route_idx("GET", req.path.as_str, mut pkeys, mut pvals)
    end

    # Populate matched route params into request context
    req_ctx = req.clone
    if idx >= 0
      req_ctx.param_keys = Array[String].with_capacity(pkeys.size)
      req_ctx.param_vals = Array[String].with_capacity(pvals.size)
      pi = 0
      while pi < pkeys.size.to_int
        req_ctx.param_keys.push!(pkeys[pi].to_string)
        req_ctx.param_vals.push!(pvals[pi].to_string)
        pi += 1
      end
    end

    # Run before_middleware (can short-circuit for auth / CORS / rate-limit)
    bi = 0
    while bi < @before_mw.size.to_int
      bf = @before_mw[bi]
      if early = bf(req_ctx)
        if is_head
          if !early.headers.has?("Content-Length") && !early.headers.has?("Transfer-Encoding")
            early.set_header!("Content-Length", "#{early.body_bytes.size.to_int}")
          end
          early.body_bytes.clear!
        end
        return early
      end
      bi += 1
    end

    resp = if idx < 0
      allowed = allowed_methods_for(req_ctx.path.as_str)
      if !allowed.empty?
        sb = StringBuf.with_capacity(32)
        ai = 0
        while ai < allowed.size.to_int
          if ai > 0
            sb << ", "
          end
          sb << allowed[ai]
          ai += 1
        end
        allow_hdr = sb.freeze
        r405 = HttpResponse.text(405, "Method Not Allowed")
        r405.set_header!("Allow", allow_hdr.as_str)
        r405
      else
        HttpResponse.text(404, "Not Found")
      end
    else
      kind = @action_kinds[idx]
      status = @action_statuses[idx]
      tmpl = @action_bodies[idx].as_str
      h_id = @handler_ids[idx].as_str
      if kind == 6
        if h = @action_handlers[idx]
          h(req_ctx)
        else
          HttpResponse.text(500, "Internal Server Error")
        end
      elsif kind == 1
        expanded = expand_template(tmpl, pkeys, pvals)
        HttpResponse.text(status, expanded.as_str)
      elsif kind == 2
        expanded = expand_template(tmpl, pkeys, pvals)
        HttpResponse.json(status, expanded.as_str)
      elsif kind == 3
        res = HttpResponse.text(status, req_ctx.body_str.as_str)
        res.set_header!("X-Echo-Method", req_ctx.method.as_str)
        xh = req_ctx.header("X-Test-Header")
        if !xh.empty?
          res.set_header!("X-Echo-Header", xh.as_str)
        end
        res
      elsif kind == 4
        expanded = expand_template(tmpl, pkeys, pvals)
        chunked_body = chunked_encode_sized(expanded.as_str, 8)
        res = HttpResponse.of(status, chunked_body.as_str)
        res.set_header!("Content-Type", "text/plain; charset=utf-8")
        res.set_header!("Transfer-Encoding", "chunked")
        res
      elsif kind == 5
        HttpResponse.redirect(tmpl, status)
      else
        HttpResponse.text(status, h_id)
      end
    end

    # Run after_middleware in registration order
    ai = 0
    while ai < @after_mw.size.to_int
      af = @after_mw[ai]
      resp = af(req_ctx, take resp)
      ai += 1
    end

    # RFC 9110 §9.3.2: HEAD responses carry identical headers (including Content-Length) with empty body
    if is_head
      if !resp.headers.has?("Content-Length") && !resp.headers.has?("Transfer-Encoding")
        resp.set_header!("Content-Length", "#{resp.body_bytes.size.to_int}")
      end
      resp.body_bytes.clear!
    end
    resp
  end
end

# ============================================================
# 12. Shared Connection Protocol Engine, `HttpServer` & `HttpsServer`
# ============================================================

def should_keep_alive?(req: HttpRequest, handled_so_far: Int64, max_reqs: Int64) -> Bool
  return false if handled_so_far + 1 >= max_reqs
  conn = ascii_lower(req.header("Connection").as_str)
  cs = conn.as_str
  return false if cs.contains?("close")
  if req.version.as_str == "HTTP/1.1"
    true
  else
    cs.contains?("keep-alive")
  end
end

# Serves 1..max_keep_alive_requests over ANY `Reader + Writer` (`TcpStream` for HTTP, `TlsStream` for HTTPS).
# Zero protocol duplication between HTTP and HTTPS!
pub def serve_connection![S: Reader + Writer](
    mut stream: S,
    router: HttpRouter,
    config: HttpServerConfig
  ) -> Result[Int64, IoError]
  max_reqs = if config.max_keep_alive_requests > 0 then config.max_keep_alive_requests else 1 end
  leftover = Array[UInt8].new
  handled = 0

  while handled < max_reqs
    out = read_request_rw!(mut stream, mut leftover, config)
    if out.error_status != 0
      code = if out.error_status >= 400 && out.error_status <= 599 then out.error_status else 400 end
      err_resp = HttpResponse.text(code, status_text(code))
      err_resp.set_header!("Connection", "close")
      _ = write_response_to!(mut stream, err_resp)
      return Ok(handled + 1)
    end
    if out.eof
      break
    end
    req = out.req.clone
    keep = should_keep_alive?(req, handled, max_reqs)

    resp = router.dispatch(req)
    resp_conn = ascii_lower(resp.header("Connection").as_str)
    if resp_conn.as_str.contains?("close")
      keep = false
    end
    if keep
      resp.set_header!("Connection", "keep-alive")
      ka_secs = if config.keep_alive_timeout_ms > 0 then config.keep_alive_timeout_ms / 1000 else 5 end
      rem_reqs = max_reqs - (handled + 1)
      resp.set_header!("Keep-Alive", "timeout=#{ka_secs}, max=#{rem_reqs}")
    else
      resp.set_header!("Connection", "close")
    end

    w_res = write_response_to!(mut stream, resp)
    if w_res.err?
      return Err(w_res.unwrap_err)
    end
    handled += 1
    break if !keep
  end
  Ok(handled)
end

def accept_raw_fd(listen_fd: Int32) -> Result[Int32, IoError]
  peer_ip = ""
  peer_port: Int32 = 0_i32
  cfd = trusted(reason: "dm_net_tcp_accept accepts a client socket on live listening fd") do
    dm_rt.http_rt_tcp_accept(listen_fd, mut peer_ip, mut peer_port)
  end
  if cfd < 0_i32
    return Err(IoError.from_errno_ctx(cfd, "http accept"))
  end
  Ok(cfd)
end

def configure_listener_poll!(fd: Int32, poll_ms: Int64)
  return if fd < 0_i32
  ms32: Int32 = poll_ms
  _ = trusted(reason: "dm_net_set_timeouts configures accept poll timeout on live listener fd") do
    dm_rt.http_rt_set_timeouts(fd, ms32, ms32)
  end
end

def http_worker_loop(
    listen_fd: Int32,
    router: HttpRouter,
    cfg: HttpServerConfig,
    served: AtomicI64,
    max_requests: Int64
  ) -> Int64
  local_handled = 0
  while served.load < max_requests
    acc = accept_raw_fd(listen_fd)
    if acc.err?
      e = acc.unwrap_err
      if e.would_block? || e.timed_out?
        next
      end
      break
    end
    stream = TcpStream.from_fd(acc.unwrap)
    if cfg.read_timeout_ms > 0 || cfg.write_timeout_ms > 0
      _ = stream.set_timeouts!(cfg.read_timeout_ms, cfg.write_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    res = serve_connection!(mut stream, router, cfg)
    _ = stream.shutdown!(SHUTDOWN_WRITE)
    stream.close!
    if res.ok?
      n = res.unwrap
      if n > 0
        local_handled += n
        _ = served.fetch_add!(n)
      end
    end
  end
  local_handled
end

def run_http_workers_rec(
    workers: Int64,
    listen_fd: Int32,
    router: HttpRouter,
    cfg: HttpServerConfig,
    served: AtomicI64,
    max_requests: Int64
  ) -> Int64
  if workers <= 1
    return http_worker_loop(listen_fd, router, cfg, served, max_requests)
  end
  half = workers / 2
  task_scope do |s|
    left = s.spawn { run_http_workers_rec(half, listen_fd, router, cfg, served, max_requests) }
    right = run_http_workers_rec(workers - half, listen_fd, router, cfg, served, max_requests)
    left.join + right
  end
end

def https_worker_loop(
    listen_fd: Int32,
    shared_ctx: RawPtr,
    handshake_timeout_ms: Int64,
    router: HttpRouter,
    cfg: HttpServerConfig,
    served: AtomicI64,
    max_requests: Int64
  ) -> Int64
  local_handled = 0
  while served.load < max_requests
    acc = accept_raw_fd(listen_fd)
    if acc.err?
      e = acc.unwrap_err
      if e.would_block? || e.timed_out?
        next
      end
      break
    end
    cfd = acc.unwrap
    match TlsAcceptor.accept_fd_shared(shared_ctx, handshake_timeout_ms, cfd)
      when Err(_) then
        next
      when Ok(tstream) then
        if cfg.read_timeout_ms > 0 || cfg.write_timeout_ms > 0
          _ = tstream.set_timeouts!(cfg.read_timeout_ms, cfg.write_timeout_ms)
        end
        res = serve_connection!(mut tstream, router, cfg)
        tstream.close!
        if res.ok?
          n = res.unwrap
          if n > 0
            local_handled += n
            _ = served.fetch_add!(n)
          end
        end
    end
  end
  local_handled
end

def run_https_workers_rec(
    workers: Int64,
    listen_fd: Int32,
    shared_ctx: RawPtr,
    handshake_timeout_ms: Int64,
    router: HttpRouter,
    cfg: HttpServerConfig,
    served: AtomicI64,
    max_requests: Int64
  ) -> Int64
  if workers <= 1
    return https_worker_loop(listen_fd, shared_ctx, handshake_timeout_ms, router, cfg, served, max_requests)
  end
  half = workers / 2
  task_scope do |s|
    left = s.spawn { run_https_workers_rec(half, listen_fd, shared_ctx, handshake_timeout_ms, router, cfg, served, max_requests) }
    right = run_https_workers_rec(workers - half, listen_fd, shared_ctx, handshake_timeout_ms, router, cfg, served, max_requests)
    left.join + right
  end
end

# ---- HttpServer ----

pub struct HttpServer
  listener: TcpListener
  config: HttpServerConfig
end

impl Drop for HttpServer
  def drop!
    @listener.close!
  end
end

impl HttpServer
  pub def bind(host: Str, port: Int64) -> Result[HttpServer, IoError]
    HttpServer.bind_with_config(host, port, HttpServerConfig.default)
  end

  pub def bind_with_config(host: Str, port: Int64, config: HttpServerConfig) -> Result[HttpServer, IoError]
    ln = try TcpListener.bind(host, port)
    Ok(HttpServer.new(listener: take ln, config: config.clone))
  end

  pub def bind_addr(addr: Str, config: HttpServerConfig) -> Result[HttpServer, IoError]
    sa_res = SocketAddr.parse(addr)
    if sa_res.err?
      return Err(IoError.invalid(sa_res.unwrap_err.detail.as_str))
    end
    sa = sa_res.unwrap
    HttpServer.bind_with_config(sa.host.as_str, sa.port, config)
  end

  pub def local_port -> Result[Int64, IoError]
    @listener.local_port
  end

  pub def set_timeout!(ms: Int64)
    @config.read_timeout_ms = ms
    @config.write_timeout_ms = ms
  end

  pub def accept_request! -> Result[(TcpStream, HttpRequest), IoError]
    stream, _peer = try @listener.accept!
    if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
      _ = stream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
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
    if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
      _ = stream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    res = serve_connection!(mut stream, router, @config)
    _ = stream.shutdown!(SHUTDOWN_WRITE)
    stream.close!
    if res.err?
      return Ok(false)
    end
    Ok(res.unwrap > 0)
  end

  pub def serve_n!(router: HttpRouter, count: Int64) -> Result[Int64, IoError]
    served = 0
    while served < count
      stream, _peer = try @listener.accept!
      if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
        _ = stream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
      end
      _ = stream.set_nodelay!(true)
      res = serve_connection!(mut stream, router, @config)
      _ = stream.shutdown!(SHUTDOWN_WRITE)
      stream.close!
      if res.ok?
        n = res.unwrap
        served += if n > 0 then n else 1 end
      else
        served += 1
      end
    end
    Ok(served)
  end

  # Runs the HTTP server loop until the listener is closed or returns a fatal error.
  pub def serve!(router: HttpRouter) -> Result[Int64, IoError]
    served = 0
    while @listener.open?
      acc = accept_raw_fd(@listener.fd)
      if acc.err?
        e = acc.unwrap_err
        if e.would_block? || e.timed_out?
          next
        end
        return Ok(served)
      end
      stream = TcpStream.from_fd(acc.unwrap)
      if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
        _ = stream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
      end
      _ = stream.set_nodelay!(true)
      res = serve_connection!(mut stream, router, @config)
      _ = stream.shutdown!(SHUTDOWN_WRITE)
      stream.close!
      if res.ok?
        served += res.unwrap
      end
    end
    Ok(served)
  end

  # Graceful shutdown loop: polls accept with a short timeout and exits cleanly when `stop_flag.load` is true.
  pub def serve_until!(router: HttpRouter, stop_flag: AtomicBool) -> Result[Int64, IoError]
    configure_listener_poll!(@listener.fd, 150)
    served = 0
    while !stop_flag.load && @listener.open?
      acc = accept_raw_fd(@listener.fd)
      if acc.err?
        e = acc.unwrap_err
        if e.would_block? || e.timed_out?
          next
        end
        break
      end
      stream = TcpStream.from_fd(acc.unwrap)
      if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
        _ = stream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
      end
      _ = stream.set_nodelay!(true)
      res = serve_connection!(mut stream, router, @config)
      _ = stream.shutdown!(SHUTDOWN_WRITE)
      stream.close!
      if res.ok?
        served += res.unwrap
      end
    end
    Ok(served)
  end

  # Serves up to `max_requests` concurrently across `@config.max_workers` OS worker threads via `task_scope`.
  pub def serve_concurrent!(router: HttpRouter, max_requests: Int64) -> Result[Int64, IoError]
    return Ok(0) if max_requests <= 0
    w = if @config.max_workers < 1 then 1 elsif @config.max_workers > 64 then 64 else @config.max_workers end
    if w > max_requests
      w = max_requests
    end
    configure_listener_poll!(@listener.fd, 100)
    served = AtomicI64.new(0)
    _ = run_http_workers_rec(w, @listener.fd, router, @config, served, max_requests)
    Ok(served.load)
  end

  pub def close!
    @listener.close!
  end
end

# ---- HttpsServer (Reusable `TlsAcceptor` + Shared HTTP/1.1 Protocol Engine) ----

pub struct HttpsServer
  listener: TcpListener
  acceptor: TlsAcceptor
  config: HttpServerConfig
  handshake_timeout_ms: Int64
end

impl Drop for HttpsServer
  def drop!
    @acceptor.close!
    @listener.close!
  end
end

impl HttpsServer
  pub def bind_with_config(
      host: Str,
      port: Int64,
      tls_config: TlsServerConfig,
      http_config: HttpServerConfig
    ) -> Result[HttpsServer, IoError]
    match TlsAcceptor.bind(tls_config)
      when Err(te) then
        Err(IoError.other(te.to_s.as_str))
      when Ok(acc) then
        ln_res = TcpListener.bind(host, port)
        if ln_res.err?
          acc.close!
          Err(ln_res.unwrap_err)
        else
          ln = ln_res.unwrap
          Ok(HttpsServer.new(
            listener: take ln,
            acceptor: take acc,
            config: http_config.clone,
            handshake_timeout_ms: tls_config.handshake_timeout_ms
          ))
        end
    end
  end

  pub def bind(host: Str, port: Int64, tls_config: TlsServerConfig) -> Result[HttpsServer, IoError]
    HttpsServer.bind_with_config(host, port, tls_config, HttpServerConfig.default)
  end

  pub def bind_pem(host: Str, port: Int64, cert_path: Str, key_path: Str) -> Result[HttpsServer, IoError]
    HttpsServer.bind(host, port, TlsServerConfig.from_pem_files(cert_path, key_path))
  end

  pub def bind_addr(addr: Str, tls_config: TlsServerConfig, http_config: HttpServerConfig) -> Result[HttpsServer, IoError]
    sa_res = SocketAddr.parse(addr)
    if sa_res.err?
      return Err(IoError.invalid(sa_res.unwrap_err.detail.as_str))
    end
    sa = sa_res.unwrap
    HttpsServer.bind_with_config(sa.host.as_str, sa.port, tls_config, http_config)
  end

  pub def local_port -> Result[Int64, IoError]
    @listener.local_port
  end

  pub def set_timeout!(ms: Int64)
    @config.read_timeout_ms = ms
    @config.write_timeout_ms = ms
  end

  pub def serve_one!(router: HttpRouter) -> Result[Bool, IoError]
    cfd = try accept_raw_fd(@listener.fd)
    match @acceptor.accept_fd(cfd)
      when Err(_) then
        Ok(false)
      when Ok(tstream) then
        if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
          _ = tstream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
        end
        res = serve_connection!(mut tstream, router, @config)
        tstream.close!
        if res.err?
          Ok(false)
        else
          Ok(res.unwrap > 0)
        end
    end
  end

  pub def serve_n!(router: HttpRouter, count: Int64) -> Result[Int64, IoError]
    served = 0
    while served < count
      cfd = try accept_raw_fd(@listener.fd)
      match @acceptor.accept_fd(cfd)
        when Err(_) then
          served += 1
        when Ok(tstream) then
          if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
            _ = tstream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
          end
          res = serve_connection!(mut tstream, router, @config)
          tstream.close!
          if res.ok?
            n = res.unwrap
            served += if n > 0 then n else 1 end
          else
            served += 1
          end
      end
    end
    Ok(served)
  end

  pub def serve!(router: HttpRouter) -> Result[Int64, IoError]
    served = 0
    while @listener.open? && @acceptor.open?
      acc = accept_raw_fd(@listener.fd)
      if acc.err?
        e = acc.unwrap_err
        if e.would_block? || e.timed_out?
          next
        end
        return Ok(served)
      end
      cfd = acc.unwrap
      match @acceptor.accept_fd(cfd)
        when Err(_) then
          next
        when Ok(tstream) then
          if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
            _ = tstream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
          end
          res = serve_connection!(mut tstream, router, @config)
          tstream.close!
          if res.ok?
            served += res.unwrap
          end
      end
    end
    Ok(served)
  end

  pub def serve_until!(router: HttpRouter, stop_flag: AtomicBool) -> Result[Int64, IoError]
    configure_listener_poll!(@listener.fd, 150)
    served = 0
    while !stop_flag.load && @listener.open? && @acceptor.open?
      acc = accept_raw_fd(@listener.fd)
      if acc.err?
        e = acc.unwrap_err
        if e.would_block? || e.timed_out?
          next
        end
        break
      end
      cfd = acc.unwrap
      match @acceptor.accept_fd(cfd)
        when Err(_) then
          next
        when Ok(tstream) then
          if @config.read_timeout_ms > 0 || @config.write_timeout_ms > 0
            _ = tstream.set_timeouts!(@config.read_timeout_ms, @config.write_timeout_ms)
          end
          res = serve_connection!(mut tstream, router, @config)
          tstream.close!
          if res.ok?
            served += res.unwrap
          end
      end
    end
    Ok(served)
  end

  pub def serve_concurrent!(router: HttpRouter, max_requests: Int64) -> Result[Int64, IoError]
    return Ok(0) if max_requests <= 0 || !@acceptor.open?
    w = if @config.max_workers < 1 then 1 elsif @config.max_workers > 64 then 64 else @config.max_workers end
    if w > max_requests
      w = max_requests
    end
    configure_listener_poll!(@listener.fd, 100)
    served = AtomicI64.new(0)
    _ = run_https_workers_rec(w, @listener.fd, @acceptor.raw_ctx, @handshake_timeout_ms, router, @config, served, max_requests)
    Ok(served.load)
  end

  pub def close!
    @acceptor.close!
    @listener.close!
  end
end
