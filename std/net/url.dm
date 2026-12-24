# Demantoid Standard Library — URL & Query Strings (Zero-Copy UrlParts, Strict RFC 3986 Codec & QueryBuilder)
# Architecture:
#   - Zero-copy `view struct UrlParts` (`parse`, `parse_strict -> Result[UrlParts, ParseError]`)
#   - Strict percent-decoding (`decode -> Result[String, ParseError]`) & form encoding/decoding
#   - Path normalization, relative URL resolution (`join`), `query_get`, `query_get_all`, `QueryBuilder`

module StdNetUrl

import std.prelude
import std.error

# ============================================================
# Formally Verified RFC 3986 Port & Percent-Encoding Kernels
# ============================================================

pub verified total def url_port_valid?(port: Int64) -> res: Bool
  ensures res == (port >= 1 && port <= 65535)

  port >= 1 && port <= 65535
end

pub verified total def url_hex_digit(b: Int64) -> res: Int64
  ensures res >= -1 && res <= 15

  if b >= 48 && b <= 57
    b - 48
  elsif b >= 65 && b <= 70
    b - 55
  elsif b >= 97 && b <= 102
    b - 87
  else
    -1
  end
end

pub verified total def url_pct_byte(hi: Int64, lo: Int64) -> res: Int64
  requires hi >= 0 && hi <= 15 && lo >= 0 && lo <= 15
  ensures  res >= 0 && res <= 255 && (res / 16) == hi && (res % 16) == lo

  hi * 16 + lo
end

# ============================================================
# 1. Single-Pass Zero-Copy URL View Struct
# ============================================================

pub view struct UrlParts
  scheme: StrView
  host: StrView
  path: StrView
  query: StrView
  fragment: StrView
end

def is_unreserved?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) ||
    (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8 || b == 126_u8
end

def valid_scheme_char?(b: UInt8, first: Bool) -> Bool
  if first
    (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
  else
    (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) ||
      (b >= 48_u8 && b <= 57_u8) || b == 43_u8 || b == 45_u8 || b == 46_u8
  end
end

# Parses a URL in a single pass with zero heap allocations.
# Supports `scheme://[userinfo@]host[:port][/path][?query][#fragment]`.
pub def parse(u: StrView) -> UrlParts
  len = u.size
  s_opt = u.find("://")
  scheme_end = if s = s_opt then s else 0 end
  auth_start = if s = s_opt then s + 3 else 0 end

  i = auth_start
  at_pos = -1
  while i < len
    b = u.byte_at(i)
    break if b == 47_u8 || b == 63_u8 || b == 35_u8
    if b == 64_u8
      at_pos = i
    end
    i += 1
  end
  host_start = if at_pos >= 0 then at_pos + 1 else auth_start end
  host_end = i

  has_path = i < len && u.byte_at(i) == 47_u8
  path_start = i
  if has_path
    while i < len
      b = u.byte_at(i)
      break if b == 63_u8 || b == 35_u8
      i += 1
    end
  end
  path_end = i

  has_q = i < len && u.byte_at(i) == 63_u8
  q_start = if has_q then i + 1 else len end
  if has_q
    i = q_start
    while i < len && u.byte_at(i) != 35_u8
      i += 1
    end
  end
  q_end = if has_q then i else len end

  has_frag = i < len && u.byte_at(i) == 35_u8
  frag_start = if has_frag then i + 1 else len end

  UrlParts.new(
    scheme: u.slice(0, scheme_end),
    host: u.slice(host_start, host_end),
    path: if has_path then u.slice(path_start, path_end) else "/" end,
    query: u.slice(q_start, q_end),
    fragment: u.slice(frag_start, len)
  )
end

# Strictly parses and validates a URL with scheme, host, and optional numeric port (0..65535).
pub def parse_strict(u: StrView) -> Result[UrlParts, ParseError]
  len = u.size
  return Err(ParseError.at(0, "empty URL")) if len == 0
  # Reject ASCII control chars or spaces
  ci = 0
  while ci < len
    cb = u.byte_at(ci)
    if cb <= 32_u8 || cb == 127_u8
      return Err(ParseError.at(ci, "URL contains illegal whitespace or control byte"))
    end
    ci += 1
  end

  s_idx = u.find("://").unwrap_or(-1)
  if s_idx <= 0
    return Err(ParseError.at(0, "URL missing scheme://"))
  end
  si = 0
  while si < s_idx
    if !valid_scheme_char?(u.byte_at(si), si == 0)
      return Err(ParseError.at(si, "URL contains invalid scheme character"))
    end
    si += 1
  end

  parts = parse(u)
  h = parts.host
  hlen = h.size
  if hlen == 0
    return Err(ParseError.at(s_idx + 3, "URL missing host"))
  end

  # Validate bracketed IPv6 host and optional explicit port
  if h.byte_at(0) == 91_u8
    rb = h.find_char(']').unwrap_or(-1)
    if rb <= 1
      return Err(ParseError.at(s_idx + 3, "URL has malformed IPv6 host literal"))
    end
    if rb + 1 < hlen
      if h.byte_at(rb + 1) != 58_u8
        return Err(ParseError.at(s_idx + 3 + rb + 1, "URL expected ':' after IPv6 literal"))
      end
      if port(u) < 0
        return Err(ParseError.at(s_idx + 3 + rb + 2, "URL has invalid port"))
      end
    end
  else
    if first_colon = h.find_char(':')
      colon = h.rfind_char(':').unwrap_or(first_colon)
      if first_colon == 0
        return Err(ParseError.at(s_idx + 3, "URL missing hostname before port"))
      end
      if first_colon != colon
        return Err(ParseError.at(s_idx + 3 + colon, "URL host contains multiple ':' outside IPv6 brackets"))
      end
      if port(u) < 0
        return Err(ParseError.at(s_idx + 3 + colon + 1, "URL has invalid port"))
      end
    end
  end

  Ok(parts)
end

# ============================================================
# 2. Component Extractors (Zero-Copy StrView)
# ============================================================

pub def scheme(u: StrView) -> StrView
  if idx = u.find("://") then u.slice(0, idx) else "" end
end

pub def authority(u: StrView) -> StrView
  start = if idx = u.find("://") then idx + 3 else 0 end
  len = u.size
  i = start
  while i < len
    b = u.byte_at(i)
    break if b == 47_u8 || b == 63_u8 || b == 35_u8
    i += 1
  end
  u.slice(start, i)
end

pub def userinfo(u: StrView) -> StrView
  auth = authority(u)
  if at = auth.rfind_char('@') then auth.slice(0, at) else "" end
end

pub def username(u: StrView) -> StrView
  ui = userinfo(u)
  return "" if ui.empty?
  if colon = ui.find_char(':') then ui.slice(0, colon) else ui end
end

pub def password(u: StrView) -> StrView
  ui = userinfo(u)
  return "" if ui.empty?
  if colon = ui.find_char(':') then ui.slice(colon + 1, ui.size) else "" end
end

pub def host(u: StrView) -> StrView
  auth = authority(u)
  if at = auth.rfind_char('@') then auth.slice(at + 1, auth.size) else auth end
end

# Returns hostname without `:port` (preserves IPv6 brackets `[::1]`).
pub def hostname(u: StrView) -> StrView
  h = host(u)
  hlen = h.size
  return h if hlen == 0
  if h.byte_at(0) == 91_u8
    if rb = h.find_char(']')
      return h.slice(0, rb + 1)
    end
    return h
  end
  if colon = h.rfind_char(':') then h.slice(0, colon) else h end
end

# Returns explicit numeric port (0..65535), or -1 if absent or invalid.
pub def port(u: StrView) -> Int64
  h = host(u)
  hlen = h.size
  return -1 if hlen == 0
  port_start = -1
  if h.byte_at(0) == 91_u8
    if rb = h.find_char(']')
      if rb + 1 < hlen && h.byte_at(rb + 1) == 58_u8
        port_start = rb + 2
      end
    end
  else
    if colon = h.rfind_char(':')
      if colon + 1 < hlen
        port_start = colon + 1
      end
    end
  end
  return -1 if port_start < 0 || port_start >= hlen
  p_str = h.slice(port_start, hlen)
  plen = p_str.size
  return -1 if plen == 0 || plen > 5
  acc = 0
  i = 0
  while i < plen
    b = p_str.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  if acc >= 0 && acc <= 65535 then acc else -1 end
end

pub def default_port(s: StrView) -> Int64
  if s.casecmp?("http") || s.casecmp?("ws")
    80
  elsif s.casecmp?("https") || s.casecmp?("wss")
    443
  elsif s.casecmp?("ftp")
    21
  else
    -1
  end
end

pub def effective_port(u: StrView) -> Int64
  p = port(u)
  if p >= 0 then p else default_port(scheme(u)) end
end

pub def path(u: StrView) -> StrView
  parse(u).path
end

pub def query(u: StrView) -> StrView
  parse(u).query
end

pub def fragment(u: StrView) -> StrView
  if h = u.find_char('#') then u.slice(h + 1, u.size) else "" end
end

# ============================================================
# 3. Path Normalization, Safe Schemes & Relative URL Joining
# ============================================================

pub def normalize_path(p: StrView) -> String
  len = p.size
  return "/" if len == 0
  leading_slash = p.byte_at(0) == 47_u8
  trailing_slash = p.byte_at(len - 1) == 47_u8

  segs = Array[String].new
  pos = 0
  last_was_dot = false
  while pos < len
    while pos < len && p.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= len
    seg_start = pos
    while pos < len && p.byte_at(pos) != 47_u8
      pos += 1
    end
    seg = p.slice(seg_start, pos)
    if seg == "."
      last_was_dot = true
    elsif seg == ".."
      last_was_dot = true
      if !segs.empty?
        _ = segs.pop!
      end
    else
      last_was_dot = false
      segs.push!(seg.to_string)
    end
  end

  mut buf = String.with_capacity(len + 4)
  if leading_slash
    buf.push_byte!(47_u8)
  end
  n = segs.size.to_int
  i = 0
  while i < n
    if i > 0
      buf.push_byte!(47_u8)
    end
    buf << segs[i]
    i += 1
  end
  if n > 0 && (trailing_slash || last_was_dot)
    buf.push_byte!(47_u8)
  end
  if buf.empty?
    if leading_slash
      return "/"
    else
      return ""
    end
  end
  buf
end

# Rejects javascript:, vbscript:, data: schemes (even obfuscated with control bytes).
pub def safe_scheme?(u: StrView) -> Bool
  mut clean = String.with_capacity(u.size)
  len = u.size
  i = 0
  while i < len
    b = u.byte_at(i)
    if b > 32_u8 && b != 127_u8
      clean.push_byte!(b)
    end
    i += 1
  end
  return true if clean.empty?
  return true if clean.starts_with?("/") || clean.starts_with?("#") || clean.starts_with?("?")
  colon_opt = clean.find_char(':')
  return true if colon_opt.none?
  colon = colon_opt.unwrap
  if slash = clean.find_char('/')
    return true if slash < colon
  end
  sc = clean.slice(0, colon)
  sc.casecmp?("http") || sc.casecmp?("https") || sc.casecmp?("mailto")
end

def has_rfc3986_scheme?(s: StrView) -> Bool
  colon = s.find_char(':').unwrap_or(-1)
  return false if colon <= 0
  i = 0
  while i < colon
    return false if !valid_scheme_char?(s.byte_at(i), i == 0)
    i += 1
  end
  true
end

pub def join(base: StrView, rel: StrView) -> String
  return base.to_string if rel.empty?
  return rel.to_string if rel.find("://").some? || has_rfc3986_scheme?(rel)
  parts = parse(base)
  if rel.starts_with?("//") && !parts.scheme.empty?
    return "#{parts.scheme}:#{rel}"
  end
  mut buf = String.with_capacity(base.size + rel.size + 4)
  if !parts.scheme.empty?
    buf << parts.scheme
    buf << "://"
    buf << parts.host
  elsif !parts.host.empty?
    buf << parts.host
  end
  if rel.byte_at(0) == 47_u8
    buf << rel
  elsif rel.byte_at(0) == 63_u8 || rel.byte_at(0) == 35_u8
    buf << parts.path
    buf << rel
  else
    p = parts.path
    if p.ends_with?("/")
      buf << p
    else
      if last_slash = p.rfind_char('/')
        buf << p.slice(0, last_slash + 1)
      else
        buf << "/"
      end
    end
    buf << rel
  end
  buf
end

# ============================================================
# 4. Percent-Encoding / Decoding & Form-Encoding
# ============================================================

def hex_digit(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 55_u8 + n end
end

def from_hex(b: UInt8) -> Int64
  if b >= 48_u8 && b <= 57_u8
    (b - 48_u8).to_i64
  elsif b >= 65_u8 && b <= 70_u8
    (b - 55_u8).to_i64
  elsif b >= 97_u8 && b <= 102_u8
    (b - 87_u8).to_i64
  else
    -1
  end
end

def write_encoded!(mut buf: String, text: StrView)
  i = 0
  chunk_start = 0
  len = text.size
  while i < len
    b = text.byte_at(i)
    if is_unreserved?(b)
      i += 1
    else
      if i > chunk_start
        buf << text.slice(chunk_start, i)
      end
      buf.push_byte!(37_u8)
      buf.push_byte!(hex_digit(b >> 4_u8))
      buf.push_byte!(hex_digit(b & 15_u8))
      i += 1
      chunk_start = i
    end
  end
  if chunk_start < len
    buf << text.slice(chunk_start, len)
  end
end

# RFC 3986 percent-encoding.
pub def encode(text: StrView) -> String
  mut buf = String.with_capacity(text.size + 16)
  write_encoded!(mut buf, text)
  buf
end

# `application/x-www-form-urlencoded` encoding (space -> `+`).
pub def form_encode(text: StrView) -> String
  mut buf = String.with_capacity(text.size + 16)
  i = 0
  len = text.size
  while i < len
    b = text.byte_at(i)
    if b == 32_u8
      buf.push_byte!(43_u8)
    elsif is_unreserved?(b)
      buf.push_byte!(b)
    else
      buf.push_byte!(37_u8)
      buf.push_byte!(hex_digit(b >> 4_u8))
      buf.push_byte!(hex_digit(b & 15_u8))
    end
    i += 1
  end
  buf
end

# Strict RFC 3986 percent-decoding (rejects malformed `%` escapes; does NOT convert `+`).
pub def decode(text: StrView) -> Result[String, ParseError]
  mut buf = String.with_capacity(text.size)
  i = 0
  len = text.size
  while i < len
    b = text.byte_at(i)
    if b == 37_u8
      if i + 2 >= len
        return Err(ParseError.at(i, "truncated percent-escape sequence"))
      end
      hi = from_hex(text.byte_at(i + 1))
      lo = from_hex(text.byte_at(i + 2))
      if hi < 0 || lo < 0
        return Err(ParseError.at(i, "invalid hex digits in percent-escape sequence"))
      end
      buf.push_byte!((hi * 16 + lo).to_u8)
      i += 3
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  Ok(buf)
end

# Strict `application/x-www-form-urlencoded` decoding (`+` -> space, strict `%XX`).
pub def form_decode(text: StrView) -> Result[String, ParseError]
  mut buf = String.with_capacity(text.size)
  i = 0
  len = text.size
  while i < len
    b = text.byte_at(i)
    if b == 43_u8
      buf.push_byte!(32_u8)
      i += 1
    elsif b == 37_u8
      if i + 2 >= len
        return Err(ParseError.at(i, "truncated percent-escape sequence"))
      end
      hi = from_hex(text.byte_at(i + 1))
      lo = from_hex(text.byte_at(i + 2))
      if hi < 0 || lo < 0
        return Err(ParseError.at(i, "invalid hex digits in percent-escape sequence"))
      end
      buf.push_byte!((hi * 16 + lo).to_u8)
      i += 3
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  Ok(buf)
end

# Forgiving form-decoding helper (leaves invalid `%` literals intact).
pub def form_decode_lossy(text: StrView) -> String
  mut buf = String.with_capacity(text.size)
  i = 0
  len = text.size
  while i < len
    b = text.byte_at(i)
    if b == 43_u8
      buf.push_byte!(32_u8)
      i += 1
    elsif b == 37_u8 && i + 2 < len
      hi = from_hex(text.byte_at(i + 1))
      lo = from_hex(text.byte_at(i + 2))
      if hi >= 0 && lo >= 0
        buf.push_byte!((hi * 16 + lo).to_u8)
        i += 3
      else
        buf.push_byte!(b)
        i += 1
      end
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf
end

# ============================================================
# 5. Query String Lookup & QueryBuilder
# ============================================================

# Looks up the first matching query parameter and returns its decoded value.
pub def query_get(qs: StrView, key: StrView) -> Option[String]
  pos = 0
  len = qs.size
  while pos < len
    rest = qs.slice(pos, len)
    amp = rest.find_char('&')
    pair = if a = amp then rest.slice(0, a) else rest end
    eq = pair.find_char('=').unwrap_or(-1)
    if eq > 0
      k = form_decode_lossy(pair.slice(0, eq))
      if k == key
        return Some(form_decode_lossy(pair.slice(eq + 1, pair.size)))
      end
    elsif !pair.empty?
      k = form_decode_lossy(pair)
      if k == key
        return Some("")
      end
    end
    if a = amp
      pos = pos + a + 1
    else
      break
    end
  end
  None
end

pub def query_has?(qs: StrView, key: StrView) -> Bool
  query_get(qs, key).some?
end

# Returns all decoded values for a repeated query parameter (e.g. `tag=a&tag=b`).
pub def query_get_all(qs: StrView, key: StrView) -> Array[String]
  out = Array[String].new
  pos = 0
  len = qs.size
  while pos < len
    rest = qs.slice(pos, len)
    amp = rest.find_char('&')
    pair = if a = amp then rest.slice(0, a) else rest end
    if eq = pair.find_char('=')
      if eq > 0
        k = form_decode_lossy(pair.slice(0, eq))
        if k == key
          out.push!(form_decode_lossy(pair.slice(eq + 1, pair.size)))
        end
      end
    end
    if a = amp
      pos = pos + a + 1
    else
      break
    end
  end
  out
end

pub struct QueryBuilder
  buf: String
  count: Int64
end

impl QueryBuilder
  pub def new -> QueryBuilder
    QueryBuilder.new(buf: String.with_capacity(64), count: 0)
  end

  pub def add!(key: StrView, val: StrView)
    if @count > 0
      @buf.push_byte!(38_u8)
    end
    @count += 1
    write_encoded!(mut @buf, key)
    @buf.push_byte!(61_u8)
    write_encoded!(mut @buf, val)
  end

  pub def add_i64!(key: StrView, val: Int64)
    if @count > 0
      @buf.push_byte!(38_u8)
    end
    @count += 1
    write_encoded!(mut @buf, key)
    @buf << "=#{val}"
  end

  pub def build! -> String
    @buf.clone
  end
end
