# Demantoid Standard Library — URL & Query Strings (Zero-Copy UrlParts, Verified RFC 3986, QueryBuilder)

module StdUrl

# ============================================================
# Verified RFC 3986 Unreserved Byte Predicate (Lean 4)
# ============================================================

pub verified total def url_is_unreserved?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8 || b == 126_u8)

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8 || b == 126_u8
end

# ============================================================
# Single-Pass Zero-Copy URL View Struct
# ============================================================

pub view struct UrlParts
  scheme: Str
  host: Str
  path: Str
  query: Str
  fragment: Str
end

# Parsea una URL en un solo recorrido sin alocaciones en el heap
pub def url_parse(u: Str) -> UrlParts
  len = u.size.to_int
  s_idx = u.index_of_str("://")
  scheme_end = if s_idx < 0 then 0 else s_idx end
  host_start = if s_idx < 0 then 0 else s_idx + 3 end

  # Host termina en '/', '?', '#' o fin de cadena
  i = host_start
  while i < len
    b = u.byte_at(i)
    break if b == 47_u8 || b == 63_u8 || b == 35_u8
    i += 1
  end
  host_end = i

  # Path: si empieza por '/', llega hasta '?', '#' o fin; si no, "/"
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

  # Query: si sigue '?', llega hasta '#' o fin
  has_q = i < len && u.byte_at(i) == 63_u8
  q_start = if has_q then i + 1 else len end
  if has_q
    i = q_start
    while i < len && u.byte_at(i) != 35_u8
      i += 1
    end
  end
  q_end = if has_q then i else len end

  # Fragment: si sigue '#', el resto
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

# ============================================================
# Component Extractors (Zero-Copy Str)
# ============================================================

# Devuelve el esquema de la URL (ej. "https" en "https://example.com/a?x=1")
pub def url_scheme(url: Str) -> Str
  idx = url.index_of_str("://")
  if idx < 0 then "" else url.slice(0, idx) end
end

# Devuelve el host (con puerto si existe) de la URL — corta en '/', '?' y '#'
pub def url_host(url: Str) -> Str
  idx = url.index_of_str("://")
  start = if idx < 0 then 0 else idx + 3 end
  len = url.size.to_int
  i = start
  while i < len
    b = url.byte_at(i)
    break if b == 47_u8 || b == 63_u8 || b == 35_u8
    i += 1
  end
  url.slice(start, i)
end

# Devuelve el hostname sin `:port` (soporta IPv6 `[::1]:8080`)
pub def url_hostname(u: Str) -> Str
  h = url_host(u)
  hlen = h.size.to_int
  return h if hlen == 0
  if h.byte_at(0) == 91_u8
    # IPv6 literal [::1]:port
    rb = h.index_of(']')
    if rb >= 0
      return h.slice(0, rb + 1)
    end
    return h
  end
  colon = h.rindex_of(':')
  if colon < 0 then h else h.slice(0, colon) end
end

# Devuelve el puerto numérico explícito o -1 si no hay puerto
pub def url_port(u: Str) -> Int64
  h = url_host(u)
  hlen = h.size.to_int
  return -1 if hlen == 0
  port_start = -1
  if h.byte_at(0) == 91_u8
    rb = h.index_of(']')
    if rb >= 0 && rb + 1 < hlen && h.byte_at(rb + 1) == 58_u8
      port_start = rb + 2
    end
  else
    colon = h.rindex_of(':')
    if colon >= 0 && colon + 1 < hlen
      port_start = colon + 1
    end
  end
  return -1 if port_start < 0 || port_start >= hlen
  p_str = h.slice(port_start, hlen)
  i = 0
  plen = p_str.size.to_int
  while i < plen
    b = p_str.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    i += 1
  end
  p_str.to_i64
end

# Devuelve el path (ej. "/api/v1/users") sin query ni fragmento
pub def url_path(url: Str) -> Str
  idx = url.index_of_str("://")
  start = if idx < 0 then 0 else idx + 3 end
  rest = url.slice(start, url.size)
  slash = rest.index_of('/')
  return "/" if slash < 0
  after = rest.slice(slash, rest.size)
  q = after.index_of('?')
  h = after.index_of('#')
  end_p = if q >= 0 && (h < 0 || q < h)
    q
  elsif h >= 0
    h
  else
    after.size.to_int
  end
  after.slice(0, end_p)
end

# Devuelve la query string sin '?' ni '#fragment'
pub def url_query(url: Str) -> Str
  q = url.index_of('?')
  return "" if q < 0
  after = url.slice(q + 1, url.size)
  h = after.index_of('#')
  if h < 0 then after else after.slice(0, h) end
end

# Devuelve el fragmento después de '#'
pub def url_fragment(url: Str) -> Str
  h = url.index_of('#')
  if h < 0 then "" else url.slice(h + 1, url.size) end
end

# Une una URL base con una ruta relativa o absoluta
pub def url_join(base: Str, rel: Str) -> String
  return base.to_string if rel.empty?
  return rel.to_string if rel.index_of_str("://") >= 0
  parts = url_parse(base)
  buf = StringBuf.with_capacity(base.size + rel.size + 4)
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
      last_slash = p.rindex_of('/')
      if last_slash >= 0
        buf << p.slice(0, last_slash + 1)
      else
        buf << "/"
      end
    end
    buf << rel
  end
  buf.freeze
end

# ============================================================
# Query String Lookup & Percent-Encoding
# ============================================================

# Busca un parámetro en una query string ("a=1&lang=ruby&page=2")
pub def query_get(qs: Str, key: Str) -> Str
  pos = 0
  len = qs.size.to_int
  while pos < len
    rest = qs.slice(pos, len)
    amp = rest.index_of('&')
    pair = if amp < 0 then rest else rest.slice(0, amp) end
    eq = pair.index_of('=')
    if eq > 0
      k = pair.slice(0, eq)
      if k == key
        return pair.slice(eq + 1, pair.size)
      end
    end
    break if amp < 0
    pos = pos + amp + 1
  end
  ""
end

pub def query_has?(qs: Str, key: Str) -> Bool
  !query_get(qs, key).empty?
end

def url_hex_digit(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 55_u8 + n end
end

def url_from_hex(b: UInt8) -> Int64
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

def url_write_encoded!(mut buf: StringBuf, text: Str)
  i = 0
  chunk_start = 0
  len = text.size.to_int
  while i < len
    b = text.byte_at(i)
    if (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 46_u8 || b == 126_u8
      i += 1
    else
      if i > chunk_start
        buf << text.slice(chunk_start, i)
      end
      buf.push_byte!(37_u8)
      buf.push_byte!(url_hex_digit(b >> 4))
      buf.push_byte!(url_hex_digit(b & 15_u8))
      i += 1
      chunk_start = i
    end
  end
  if chunk_start < len
    buf << text.slice(chunk_start, len)
  end
end

# Percent-encoding RFC 3986
pub def url_encode(text: Str) -> String
  buf = StringBuf.with_capacity(text.size + 16)
  url_write_encoded!(mut buf, text)
  buf.freeze
end

# Percent-decoding (soporta `%XX` y `+` como espacio)
pub def url_decode(text: Str) -> String
  buf = StringBuf.with_capacity(text.size)
  i = 0
  len = text.size.to_int
  while i < len
    b = text.byte_at(i)
    if b == 43_u8
      buf.push_byte!(32_u8)
      i += 1
    elsif b == 37_u8 && i + 2 < len
      hi = url_from_hex(text.byte_at(i + 1))
      lo = url_from_hex(text.byte_at(i + 2))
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
  buf.freeze
end

# Busca un parámetro en la query string y lo decodifica con `url_decode`
pub def query_get_decoded(qs: Str, key: Str) -> String
  url_decode(query_get(qs, key))
end

# Constructor ergonómico de query strings con percent-encoding automático (0 temp allocs)
pub struct QueryBuilder
  buf: StringBuf
  count: Int64
end

impl QueryBuilder
  pub def new -> QueryBuilder
    QueryBuilder.new(buf: StringBuf.with_capacity(64), count: 0)
  end

  pub def add!(key: Str, val: Str)
    if @count > 0
      @buf.push_byte!(38_u8)
    end
    @count += 1
    url_write_encoded!(mut @buf, key)
    @buf.push_byte!(61_u8)
    url_write_encoded!(mut @buf, val)
  end

  pub def add_i64!(key: Str, val: Int64)
    if @count > 0
      @buf.push_byte!(38_u8)
    end
    @count += 1
    url_write_encoded!(mut @buf, key)
    @buf << "=#{val}"
  end

  pub def build! -> String
    @buf.freeze
  end
end
