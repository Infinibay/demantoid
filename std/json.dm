# Demantoid Standard Library — JSON (Strict RFC 8259 Validator, Query & Zero-Temp-Alloc Builders)

module StdJson

def json_is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

def json_is_digit?(b: UInt8) -> Bool
  b >= 48_u8 && b <= 57_u8
end

def json_hex_val(b: UInt8) -> Int64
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

def json_hex_char(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

def json_skip_ws_len(s: Str, pos: Int64, len: Int64) -> Int64
  i = pos
  while i < len
    b = s.byte_at(i)
    break if b > 32_u8 || (b != 32_u8 && b != 9_u8 && b != 10_u8 && b != 13_u8)
    i += 1
  end
  i
end

# Fast SIMD-backed string skipper for key/value lookup (assumes s[start] == '"')
def json_skip_string_fast(s: Str, start: Int64, len: Int64) -> Int64
  i = start + 1
  while i < len
    q = s.slice(i, len).index_of('"')
    return -1 if q < 0
    pos = i + q
    # Check if escaped by counting contiguous preceding backslashes
    bs = 0
    k = pos - 1
    while k >= start + 1 && s.byte_at(k) == 92_u8
      bs += 1
      k -= 1
    end
    if (bs & 1) == 0
      return pos + 1
    end
    i = pos + 1
  end
  -1
end

# Fast value skipper for json_get_raw (skips strings via SIMD memchr instead of per-byte validation)
def json_skip_value_fast(s: Str, start: Int64, len: Int64, depth: Int64) -> Int64
  return -1 if depth > 64
  i = start
  return -1 if i >= len
  b = s.byte_at(i)
  if b <= 32_u8
    i = json_skip_ws_len(s, i, len)
    return -1 if i >= len
    b = s.byte_at(i)
  end

  if b == 34_u8
    return json_skip_string_fast(s, i, len)
  elsif b == 123_u8 || b == 91_u8
    open_b = b
    close_b = if open_b == 123_u8 then 125_u8 else 93_u8 end
    nest = 1
    i += 1
    while i < len && nest > 0
      c = s.byte_at(i)
      if c == 34_u8
        i = json_skip_string_fast(s, i, len)
        return -1 if i < 0
      elsif c == open_b
        nest += 1
        i += 1
      elsif c == close_b
        nest -= 1
        i += 1
      else
        i += 1
      end
    end
    if nest == 0
      return i
    else
      return -1
    end
  elsif b == 116_u8
    if i + 4 <= len
      return i + 4
    else
      return -1
    end
  elsif b == 102_u8
    if i + 5 <= len
      return i + 5
    else
      return -1
    end
  elsif b == 110_u8
    if i + 4 <= len
      return i + 4
    else
      return -1
    end
  elsif b == 45_u8 || (b >= 48_u8 && b <= 57_u8)
    i += 1
    while i < len
      c = s.byte_at(i)
      break if c == 44_u8 || c == 125_u8 || c == 93_u8 || c <= 32_u8
      i += 1
    end
    return i
  else
    return -1
  end
end

# Strict RFC 8259 string parser (caller ensures s.byte_at(start) == '"'): returns index after closing `"` or -1
def json_parse_string_body(s: Str, start: Int64, len: Int64) -> Int64
  i = start + 1
  while i < len
    b = s.byte_at(i)
    if b > 34_u8 && b != 92_u8
      i += 1
    elsif b == 34_u8
      return i + 1
    elsif b < 32_u8
      # Unescaped control character is forbidden by RFC 8259
      return -1
    elsif b == 92_u8
      return -1 if i + 1 >= len
      esc = s.byte_at(i + 1)
      if esc == 34_u8 || esc == 92_u8 || esc == 47_u8 || esc == 98_u8 || esc == 102_u8 || esc == 110_u8 || esc == 114_u8 || esc == 116_u8
        i += 2
      elsif esc == 117_u8
        # \uXXXX: must be 4 valid hex digits
        return -1 if i + 5 >= len
        if json_hex_val(s.byte_at(i + 2)) < 0 || json_hex_val(s.byte_at(i + 3)) < 0 || json_hex_val(s.byte_at(i + 4)) < 0 || json_hex_val(s.byte_at(i + 5)) < 0
          return -1
        end
        i += 6
      else
        return -1
      end
    else
      i += 1
    end
  end
  -1
end

def json_parse_string_len(s: Str, start: Int64, len: Int64) -> Int64
  return -1 if start >= len || s.byte_at(start) != 34_u8
  json_parse_string_body(s, start, len)
end

# Strict RFC 8259 number parser: returns index after number or -1
def json_parse_number_len(s: Str, start: Int64, len: Int64, first_byte: UInt8) -> Int64
  i = start
  first = first_byte
  if first == 45_u8
    i += 1
    return -1 if i >= len
    first = s.byte_at(i)
  end
  # Integer part: '0' OR [1-9][0-9]*
  if first == 48_u8
    i += 1
    # Leading zeros like 01 are invalid
    if i < len
      nb = s.byte_at(i)
      return -1 if nb >= 48_u8 && nb <= 57_u8
    end
  elsif first >= 49_u8 && first <= 57_u8
    i += 1
    while i < len
      nb = s.byte_at(i)
      break if nb < 48_u8 || nb > 57_u8
      i += 1
    end
  else
    return -1
  end
  return i if i >= len
  cur = s.byte_at(i)
  # Optional fraction: '.' [0-9]+
  if cur == 46_u8
    i += 1
    return -1 if i >= len
    fb = s.byte_at(i)
    return -1 if fb < 48_u8 || fb > 57_u8
    i += 1
    while i < len
      nb = s.byte_at(i)
      if nb < 48_u8 || nb > 57_u8
        cur = nb
        break
      end
      i += 1
    end
    return i if i >= len
  end
  # Optional exponent: ('e'|'E') ('+'|'-')? [0-9]+
  if cur == 101_u8 || cur == 69_u8
    i += 1
    return -1 if i >= len
    sb = s.byte_at(i)
    if sb == 43_u8 || sb == 45_u8
      i += 1
      return -1 if i >= len
      sb = s.byte_at(i)
    end
    return -1 if sb < 48_u8 || sb > 57_u8
    i += 1
    while i < len
      nb = s.byte_at(i)
      break if nb < 48_u8 || nb > 57_u8
      i += 1
    end
  end
  i
end

# Strict RFC 8259 recursive value parser with nesting depth limit (max 64)
# Caches the current byte across token transitions to eliminate duplicate byte_at calls!
def json_parse_value_len(s: Str, start: Int64, len: Int64, depth: Int64) -> Int64
  return -1 if depth > 64
  i = start
  return -1 if i >= len
  b = s.byte_at(i)
  if b <= 32_u8
    i = json_skip_ws_len(s, i, len)
    return -1 if i >= len
    b = s.byte_at(i)
  end

  if b == 34_u8
    return json_parse_string_body(s, i, len)
  elsif b == 123_u8
    # Object: { (string : value (, string : value)*)? }
    i += 1
    return -1 if i >= len
    c = s.byte_at(i)
    if c <= 32_u8
      i = json_skip_ws_len(s, i, len)
      return -1 if i >= len
      c = s.byte_at(i)
    end
    return i + 1 if c == 125_u8
    while true
      return -1 if c != 34_u8
      key_end = json_parse_string_body(s, i, len)
      return -1 if key_end < 0
      i = key_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = json_skip_ws_len(s, i, len)
        return -1 if i >= len
        c = s.byte_at(i)
      end
      return -1 if c != 58_u8
      val_end = json_parse_value_len(s, i + 1, len, depth + 1)
      return -1 if val_end < 0
      i = val_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = json_skip_ws_len(s, i, len)
        return -1 if i >= len
        c = s.byte_at(i)
      end
      if c == 125_u8
        return i + 1
      elsif c == 44_u8
        i += 1
        return -1 if i >= len
        c = s.byte_at(i)
        if c <= 32_u8
          i = json_skip_ws_len(s, i, len)
          return -1 if i >= len
          c = s.byte_at(i)
        end
        return -1 if c == 125_u8
      else
        return -1
      end
    end
    return -1
  elsif b == 91_u8
    # Array: [ (value (, value)*)? ]
    i += 1
    return -1 if i >= len
    c = s.byte_at(i)
    if c <= 32_u8
      i = json_skip_ws_len(s, i, len)
      return -1 if i >= len
      c = s.byte_at(i)
    end
    return i + 1 if c == 93_u8
    while true
      val_end = json_parse_value_len(s, i, len, depth + 1)
      return -1 if val_end < 0
      i = val_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = json_skip_ws_len(s, i, len)
        return -1 if i >= len
        c = s.byte_at(i)
      end
      if c == 93_u8
        return i + 1
      elsif c == 44_u8
        i += 1
        return -1 if i >= len
        c = s.byte_at(i)
        if c <= 32_u8
          i = json_skip_ws_len(s, i, len)
          return -1 if i >= len
          c = s.byte_at(i)
        end
        return -1 if c == 93_u8
      else
        return -1
      end
    end
    return -1
  elsif b == 116_u8
    # true
    if i + 4 <= len && s.byte_at(i + 1) == 114_u8 && s.byte_at(i + 2) == 117_u8 && s.byte_at(i + 3) == 101_u8
      return i + 4
    end
    return -1
  elsif b == 102_u8
    # false
    if i + 5 <= len && s.byte_at(i + 1) == 97_u8 && s.byte_at(i + 2) == 108_u8 && s.byte_at(i + 3) == 115_u8 && s.byte_at(i + 4) == 101_u8
      return i + 5
    end
    return -1
  elsif b == 110_u8
    # null
    if i + 4 <= len && s.byte_at(i + 1) == 117_u8 && s.byte_at(i + 2) == 108_u8 && s.byte_at(i + 3) == 108_u8
      return i + 4
    end
    return -1
  elsif b == 45_u8 || (b >= 48_u8 && b <= 57_u8)
    return json_parse_number_len(s, i, len, b)
  else
    return -1
  end
end

# Desescapa un literal JSON `"..."` a `String`
pub def json_unescape(raw: Str) -> String
  t = raw.trim
  len = t.size.to_int
  return t.to_string if len < 2 || t.byte_at(0) != 34_u8
  inner = t.slice(1, len - 1)
  return inner.to_string if inner.index_of('\\') < 0
  buf = StringBuf.with_capacity(len.to_u64)
  i = 1
  limit = len - 1
  while i < limit
    b = t.byte_at(i)
    if b == 92_u8 && i + 1 < limit
      nxt = t.byte_at(i + 1)
      if nxt == 110_u8
        buf.push_byte!(10_u8)
        i += 2
      elsif nxt == 114_u8
        buf.push_byte!(13_u8)
        i += 2
      elsif nxt == 116_u8
        buf.push_byte!(9_u8)
        i += 2
      elsif nxt == 98_u8
        buf.push_byte!(8_u8)
        i += 2
      elsif nxt == 102_u8
        buf.push_byte!(12_u8)
        i += 2
      elsif nxt == 34_u8
        buf.push_byte!(34_u8)
        i += 2
      elsif nxt == 92_u8
        buf.push_byte!(92_u8)
        i += 2
      elsif nxt == 47_u8
        buf.push_byte!(47_u8)
        i += 2
      elsif nxt == 117_u8 && i + 5 < limit
        h0 = json_hex_val(t.byte_at(i + 2))
        h1 = json_hex_val(t.byte_at(i + 3))
        h2 = json_hex_val(t.byte_at(i + 4))
        h3 = json_hex_val(t.byte_at(i + 5))
        if h0 >= 0 && h1 >= 0 && h2 >= 0 && h3 >= 0
          cp = (h0 * 4096) + (h1 * 256) + (h2 * 16) + h3
          if cp <= 127
            buf.push_byte!(cp.to_u8)
          elsif cp <= 2047
            buf.push_byte!((192 + (cp / 64)).to_u8)
            buf.push_byte!((128 + (cp % 64)).to_u8)
          else
            buf.push_byte!((224 + (cp / 4096)).to_u8)
            buf.push_byte!((128 + ((cp / 64) % 64)).to_u8)
            buf.push_byte!((128 + (cp % 64)).to_u8)
          end
          i += 6
        else
          buf.push_byte!(nxt)
          i += 2
        end
      else
        buf.push_byte!(nxt)
        i += 2
      end
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf.freeze
end

# Escribe texto escapado como literal JSON directamente en `buf` (0 alocaciones temporales, batched!)
# Escapa ", \, \b, \f, \n, \r, \t y cualquier byte de control < 0x20 como \u00XX
pub def json_write_escaped!(mut buf: StringBuf, val: Str)
  i = 0
  chunk_start = 0
  len = val.size.to_int
  while i < len
    b = val.byte_at(i)
    if b > 34_u8 && b != 92_u8
      i += 1
    elsif b == 34_u8 || b == 92_u8 || b < 32_u8
      if i > chunk_start
        buf << val.slice(chunk_start, i)
      end
      if b == 34_u8
        buf << "\\\""
      elsif b == 92_u8
        buf << "\\\\"
      elsif b == 8_u8
        buf << "\\b"
      elsif b == 12_u8
        buf << "\\f"
      elsif b == 10_u8
        buf << "\\n"
      elsif b == 13_u8
        buf << "\\r"
      elsif b == 9_u8
        buf << "\\t"
      else
        buf << "\\u00"
        buf.push_byte!(json_hex_char(b >> 4))
        buf.push_byte!(json_hex_char(b & 15_u8))
      end
      i += 1
      chunk_start = i
    else
      i += 1
    end
  end
  if chunk_start < len
    buf << val.slice(chunk_start, len)
  end
end

# Escapa un texto plano a literal JSON seguro (sin las comillas externas)
pub def json_escape(val: Str) -> String
  buf = StringBuf.with_capacity(val.size + 8)
  json_write_escaped!(mut buf, val)
  buf.freeze
end

# Verifica estrictamente (RFC 8259) si una cadena JSON está bien formada
pub def json_valid?(text: Str) -> Bool
  len = text.size.to_int
  return false if len == 0
  start = if text.byte_at(0) <= 32_u8 then json_skip_ws_len(text, 0, len) else 0 end
  return false if start >= len
  end_pos = json_parse_value_len(text, start, len, 0)
  return false if end_pos < 0
  return true if end_pos == len
  after = json_skip_ws_len(text, end_pos, len)
  after == len
end

# Clasifica el tipo JSON de un valor crudo: "object"|"array"|"string"|"number"|"bool"|"null"|"invalid"
pub def json_type(raw: Str) -> Str
  return "invalid" if !json_valid?(raw)
  t = raw.trim
  return "invalid" if t.empty?
  b = t.byte_at(0)
  if b == 123_u8
    "object"
  elsif b == 91_u8
    "array"
  elsif b == 34_u8
    "string"
  elsif b == 116_u8 || b == 102_u8
    "bool"
  elsif b == 110_u8
    "null"
  elsif b == 45_u8 || json_is_digit?(b)
    "number"
  else
    "invalid"
  end
end

# Obtiene el valor JSON crudo (como vista `Str` zero-copy) para una clave en un objeto JSON
pub def json_get_raw(json: Str, key: Str) -> Str
  len = json.size.to_int
  return "" if len < 2
  i = 0
  c = json.byte_at(0)
  if c <= 32_u8
    i = json_skip_ws_len(json, 0, len)
    return "" if i >= len
    c = json.byte_at(i)
  end
  return "" if c != 123_u8
  key_len = key.size.to_int

  i += 1
  return "" if i >= len
  c = json.byte_at(i)
  if c <= 32_u8
    i = json_skip_ws_len(json, i, len)
    return "" if i >= len
    c = json.byte_at(i)
  end
  while c != 125_u8
    return "" if c != 34_u8
    key_end = json_skip_string_fast(json, i, len)
    return "" if key_end < 0
    matched = (key_end - i - 2 == key_len) && (json.slice(i + 1, key_end - 1) == key)

    i = key_end
    return "" if i >= len
    c = json.byte_at(i)
    if c <= 32_u8
      i = json_skip_ws_len(json, i, len)
      return "" if i >= len
      c = json.byte_at(i)
    end
    return "" if c != 58_u8
    val_start = i + 1
    return "" if val_start >= len
    if json.byte_at(val_start) <= 32_u8
      val_start = json_skip_ws_len(json, val_start, len)
    end
    val_end = json_skip_value_fast(json, val_start, len, 0)
    return "" if val_end < 0

    if matched
      return json.slice(val_start, val_end)
    end

    i = val_end
    return "" if i >= len
    c = json.byte_at(i)
    if c <= 32_u8
      i = json_skip_ws_len(json, i, len)
      return "" if i >= len
      c = json.byte_at(i)
    end
    if c == 44_u8
      i += 1
      return "" if i >= len
      c = json.byte_at(i)
      if c <= 32_u8
        i = json_skip_ws_len(json, i, len)
        return "" if i >= len
        c = json.byte_at(i)
      end
    else
      break
    end
  end
  ""
end

pub def json_has?(json: Str, key: Str) -> Bool
  !json_get_raw(json, key).empty?
end

pub def json_is_null?(json: Str, key: Str) -> Bool
  json_get_raw(json, key) == "null"
end

pub def json_get_str(json: Str, key: Str) -> String
  raw = json_get_raw(json, key)
  return "" if raw.empty?
  json_unescape(raw)
end

pub def json_get_str_or(json: Str, key: Str, fallback: Str) -> String
  raw = json_get_raw(json, key)
  return fallback.to_string if raw.empty? || raw.byte_at(0) != 34_u8
  json_unescape(raw)
end

pub def json_get_i64(json: Str, key: Str) -> Int64
  raw = json_get_raw(json, key)
  return 0 if raw.empty?
  raw.to_i64
end

pub def json_get_i64_or(json: Str, key: Str, fallback: Int64) -> Int64
  raw = json_get_raw(json, key)
  return fallback if raw.empty?
  b = raw.byte_at(0)
  return fallback if !(b == 45_u8 || json_is_digit?(b))
  raw.to_i64
end

pub def json_get_f64(json: Str, key: Str, fallback: Float64) -> Float64
  raw = json_get_raw(json, key)
  return fallback if raw.empty?
  b = raw.byte_at(0)
  return fallback if !(b == 45_u8 || json_is_digit?(b))
  raw.to_f64
end

pub def json_get_bool?(json: Str, key: Str) -> Bool
  raw = json_get_raw(json, key)
  raw == "true"
end

# Devuelve todas las claves de primer nivel de un objeto JSON
pub def json_keys(json: Str) -> Array[String]
  out = Array[String].new
  t = json.trim
  len = t.size.to_int
  return out if len < 2 || t.byte_at(0) != 123_u8

  i = json_skip_ws_len(t, 1, len)
  while i < len && t.byte_at(i) != 125_u8
    break if t.byte_at(i) != 34_u8
    key_end = json_parse_string_len(t, i, len)
    break if key_end < 0
    out.push!(json_unescape(t.slice(i, key_end)))

    i = json_skip_ws_len(t, key_end, len)
    break if i >= len || t.byte_at(i) != 58_u8
    val_end = json_parse_value_len(t, i + 1, len, 0)
    break if val_end < 0

    i = json_skip_ws_len(t, val_end, len)
    if i < len && t.byte_at(i) == 44_u8
      i = json_skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  out
end

# Navega una ruta punteada como "server.tls.port" en objetos JSON anidados (zero-copy!)
pub def json_path_raw(json: Str, path: Str) -> Str
  cur = json
  rest = path
  while !rest.empty?
    dot = rest.index_of('.')
    seg = if dot < 0 then rest else rest.slice(0, dot) end
    cur = json_get_raw(cur, seg)
    return "" if cur.empty?
    break if dot < 0
    rest = rest.slice(dot + 1, rest.size)
  end
  cur
end

# Cuenta elementos en un array JSON `[a, b, c]`
pub def json_array_len(json: Str) -> Int64
  t = json.trim
  len = t.size.to_int
  return 0 if len < 2 || t.byte_at(0) != 91_u8
  i = json_skip_ws_len(t, 1, len)
  return 0 if i < len && t.byte_at(i) == 93_u8

  count = 0
  while i < len && t.byte_at(i) != 93_u8
    nxt = json_parse_value_len(t, i, len, 0)
    break if nxt < 0
    count += 1
    i = json_skip_ws_len(t, nxt, len)
    if i < len && t.byte_at(i) == 44_u8
      i = json_skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  count
end

# Obtiene el elemento `target_idx` de un array JSON como vista `Str` cruda
pub def json_array_get(json: Str, target_idx: Int64) -> Str
  t = json.trim
  len = t.size.to_int
  return "" if len < 2 || t.byte_at(0) != 91_u8 || target_idx < 0
  i = json_skip_ws_len(t, 1, len)
  idx = 0

  while i < len && t.byte_at(i) != 93_u8
    nxt = json_parse_value_len(t, i, len, 0)
    return "" if nxt < 0
    if idx == target_idx
      return t.slice(i, nxt).trim
    end
    idx += 1
    i = json_skip_ws_len(t, nxt, len)
    if i < len && t.byte_at(i) == 44_u8
      i = json_skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  ""
end

# Constructor ergonómico estilo Ruby para emitir objetos JSON válidos (0 temp allocs por KV)
pub struct JsonBuilder
  buf: StringBuf
  count: Int64
end

impl JsonBuilder
  pub def object -> JsonBuilder
    b = StringBuf.with_capacity(128)
    b << "{"
    JsonBuilder.new(buf: take b, count: 0)
  end

  def write_key!(key: Str)
    if @count > 0
      @buf.push_byte!(44_u8)
    end
    @count += 1
    @buf.push_byte!(34_u8)
    json_write_escaped!(mut @buf, key)
    @buf << "\":"
  end

  pub def kv_str!(key: Str, val: Str)
    write_key!(key)
    @buf.push_byte!(34_u8)
    json_write_escaped!(mut @buf, val)
    @buf.push_byte!(34_u8)
  end

  pub def kv_i64!(key: Str, val: Int64)
    write_key!(key)
    @buf << "#{val}"
  end

  pub def kv_f64!(key: Str, val: Float64)
    write_key!(key)
    if Math.finite?(val)
      @buf << "#{val}"
    else
      @buf << "null"
    end
  end

  pub def kv_bool!(key: Str, val: Bool)
    write_key!(key)
    @buf << "#{val}"
  end

  pub def kv_null!(key: Str)
    write_key!(key)
    @buf << "null"
  end

  pub def kv_raw!(key: Str, raw_json: Str)
    write_key!(key)
    @buf << raw_json
  end

  pub def finish_object! -> String
    @buf.push_byte!(125_u8)
    @buf.freeze
  end
end

# Constructor ergonómico para emitir arrays JSON válidos (0 temp allocs)
pub struct JsonArrayBuilder
  buf: StringBuf
  count: Int64
end

impl JsonArrayBuilder
  pub def new -> JsonArrayBuilder
    b = StringBuf.with_capacity(128)
    b << "["
    JsonArrayBuilder.new(buf: take b, count: 0)
  end

  def comma!
    if @count > 0
      @buf.push_byte!(44_u8)
    end
    @count += 1
  end

  pub def push_str!(val: Str)
    comma!
    @buf.push_byte!(34_u8)
    json_write_escaped!(mut @buf, val)
    @buf.push_byte!(34_u8)
  end

  pub def push_i64!(val: Int64)
    comma!
    @buf << "#{val}"
  end

  pub def push_f64!(val: Float64)
    comma!
    if Math.finite?(val)
      @buf << "#{val}"
    else
      @buf << "null"
    end
  end

  pub def push_bool!(val: Bool)
    comma!
    @buf << "#{val}"
  end

  pub def push_null!
    comma!
    @buf << "null"
  end

  pub def push_raw!(raw_json: Str)
    comma!
    @buf << raw_json
  end

  pub def finish! -> String
    @buf.push_byte!(93_u8)
    @buf.freeze
  end
end
