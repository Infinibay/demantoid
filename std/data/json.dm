# Demantoid Standard Library — JSON (Strict RFC 8259 Parser, ValueArena DOM, Stringifier & Fast Query)

module StdDataJson

import std.prelude
import std.error
import std.data.value

# ============================================================
# Formally Verified RFC 8259 Surrogate Pair & Hex Digit Kernels
# ============================================================

pub verified total def json_hex_val(b: Int64) -> res: Int64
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

pub verified total def json_surrogate_codepoint(hi: Int64, lo: Int64) -> res: Int64
  requires hi >= 0xD800 && hi <= 0xDBFF
  requires lo >= 0xDC00 && lo <= 0xDFFF
  ensures  res >= 0x10000 && res <= 0x10FFFF

  0x10000 + ((hi - 0xD800) * 1024) + (lo - 0xDC00)
end

# ============================================================
# Internal Low-Level Scanning Helpers
# ============================================================

def is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

def is_digit?(b: UInt8) -> Bool
  b >= 48_u8 && b <= 57_u8
end

def hex_val(b: UInt8) -> Int64
  json_hex_val(b.to_i64)
end

def hex_char(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

def skip_ws_len(s: StrView, pos: Int64, len: Int64) -> Int64
  i = pos
  while i < len
    b = s.byte_at(i)
    break if b > 32_u8 || (b != 32_u8 && b != 9_u8 && b != 10_u8 && b != 13_u8)
    i += 1
  end
  i
end

# Fast SIMD-backed string skipper (assumes s[start] == '"')
def skip_string_fast(s: StrView, start: Int64, len: Int64) -> Int64
  i = start + 1
  while i < len
    if q = s.slice(i, len).find_char('"')
      pos = i + q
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
    else
      return -1
    end
  end
  -1
end

def skip_value_fast(s: StrView, start: Int64, len: Int64, depth: Int64) -> Int64
  return -1 if depth > 64
  i = start
  return -1 if i >= len
  b = s.byte_at(i)
  if b <= 32_u8
    i = skip_ws_len(s, i, len)
    return -1 if i >= len
    b = s.byte_at(i)
  end

  if b == 34_u8
    return skip_string_fast(s, i, len)
  elsif b == 123_u8 || b == 91_u8
    open_b = b
    close_b = if open_b == 123_u8 then 125_u8 else 93_u8 end
    nest = 1
    i += 1
    while i < len && nest > 0
      c = s.byte_at(i)
      if c == 34_u8
        i = skip_string_fast(s, i, len)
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
    if nest == 0 then return i else return -1 end
  elsif b == 116_u8
    if i + 4 <= len then return i + 4 else return -1 end
  elsif b == 102_u8
    if i + 5 <= len then return i + 5 else return -1 end
  elsif b == 110_u8
    if i + 4 <= len then return i + 4 else return -1 end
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
def parse_string_body(s: StrView, start: Int64, len: Int64) -> Int64
  i = start + 1
  while i < len
    b = s.byte_at(i)
    if b > 34_u8 && b != 92_u8
      i += 1
    elsif b == 34_u8
      return i + 1
    elsif b < 32_u8
      return -1
    elsif b == 92_u8
      return -1 if i + 1 >= len
      esc = s.byte_at(i + 1)
      if esc == 34_u8 || esc == 92_u8 || esc == 47_u8 || esc == 98_u8 || esc == 102_u8 || esc == 110_u8 || esc == 114_u8 || esc == 116_u8
        i += 2
      elsif esc == 117_u8
        return -1 if i + 5 >= len
        h0 = hex_val(s.byte_at(i + 2))
        h1 = hex_val(s.byte_at(i + 3))
        h2 = hex_val(s.byte_at(i + 4))
        h3 = hex_val(s.byte_at(i + 5))
        return -1 if h0 < 0 || h1 < 0 || h2 < 0 || h3 < 0
        cp = (h0 * 4096) + (h1 * 256) + (h2 * 16) + h3
        if cp >= 0xD800 && cp <= 0xDBFF
          # High surrogate MUST be followed by a valid low surrogate `\uDC00..\uDFFF`
          return -1 if i + 11 >= len || s.byte_at(i + 6) != 92_u8 || s.byte_at(i + 7) != 117_u8
          l0 = hex_val(s.byte_at(i + 8))
          l1 = hex_val(s.byte_at(i + 9))
          l2 = hex_val(s.byte_at(i + 10))
          l3 = hex_val(s.byte_at(i + 11))
          return -1 if l0 < 0 || l1 < 0 || l2 < 0 || l3 < 0
          lo_cp = (l0 * 4096) + (l1 * 256) + (l2 * 16) + l3
          return -1 if lo_cp < 0xDC00 || lo_cp > 0xDFFF
          i += 12
        elsif cp >= 0xDC00 && cp <= 0xDFFF
          # Unpaired low surrogate is invalid UTF-8
          return -1
        else
          i += 6
        end
      else
        return -1
      end
    else
      i += 1
    end
  end
  -1
end

def parse_string_len(s: StrView, start: Int64, len: Int64) -> Int64
  return -1 if start >= len || s.byte_at(start) != 34_u8
  parse_string_body(s, start, len)
end

# Strict RFC 8259 number parser: returns index after number or -1
def parse_number_len(s: StrView, start: Int64, len: Int64, first_byte: UInt8) -> Int64
  i = start
  first = first_byte
  if first == 45_u8
    i += 1
    return -1 if i >= len
    first = s.byte_at(i)
  end
  if first == 48_u8
    i += 1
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

def token_is_float?(num_s: StrView) -> Bool
  len = num_s.size
  i = 0
  while i < len
    b = num_s.byte_at(i)
    return true if b == 46_u8 || b == 101_u8 || b == 69_u8
    i += 1
  end
  false
end

# Strict Int64 parser (returns None if overflow or non-integer)
def parse_strict_i64(num_s: StrView) -> Option[Int64]
  len = num_s.size
  return None if len == 0
  neg = false
  i = 0
  if num_s.byte_at(0) == 45_u8
    neg = true
    i = 1
  end
  return None if i >= len
  # Handle Int64::MIN explicitly
  if neg && num_s == "-9223372036854775808"
    return Some(Int64::MIN)
  end
  acc = 0
  while i < len
    b = num_s.byte_at(i)
    return None if b < 48_u8 || b > 57_u8
    d = (b - 48_u8).to_i64
    if acc > 922337203685477580 || (acc == 922337203685477580 && d > 7)
      return None
    end
    acc = acc * 10 + d
    i += 1
  end
  if neg then Some(-acc) else Some(acc) end
end

def parse_value_len(s: StrView, start: Int64, len: Int64, depth: Int64) -> Int64
  return -1 if depth > 64
  i = start
  return -1 if i >= len
  b = s.byte_at(i)
  if b <= 32_u8
    i = skip_ws_len(s, i, len)
    return -1 if i >= len
    b = s.byte_at(i)
  end

  if b == 34_u8
    return parse_string_body(s, i, len)
  elsif b == 123_u8
    i += 1
    return -1 if i >= len
    c = s.byte_at(i)
    if c <= 32_u8
      i = skip_ws_len(s, i, len)
      return -1 if i >= len
      c = s.byte_at(i)
    end
    return i + 1 if c == 125_u8
    while true
      return -1 if c != 34_u8
      key_end = parse_string_body(s, i, len)
      return -1 if key_end < 0
      i = key_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = skip_ws_len(s, i, len)
        return -1 if i >= len
        c = s.byte_at(i)
      end
      return -1 if c != 58_u8
      val_end = parse_value_len(s, i + 1, len, depth + 1)
      return -1 if val_end < 0
      i = val_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = skip_ws_len(s, i, len)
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
          i = skip_ws_len(s, i, len)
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
    i += 1
    return -1 if i >= len
    c = s.byte_at(i)
    if c <= 32_u8
      i = skip_ws_len(s, i, len)
      return -1 if i >= len
      c = s.byte_at(i)
    end
    return i + 1 if c == 93_u8
    while true
      val_end = parse_value_len(s, i, len, depth + 1)
      return -1 if val_end < 0
      i = val_end
      return -1 if i >= len
      c = s.byte_at(i)
      if c <= 32_u8
        i = skip_ws_len(s, i, len)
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
          i = skip_ws_len(s, i, len)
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
    if i + 4 <= len && s.byte_at(i + 1) == 114_u8 && s.byte_at(i + 2) == 117_u8 && s.byte_at(i + 3) == 101_u8
      return i + 4
    end
    return -1
  elsif b == 102_u8
    if i + 5 <= len && s.byte_at(i + 1) == 97_u8 && s.byte_at(i + 2) == 108_u8 && s.byte_at(i + 3) == 115_u8 && s.byte_at(i + 4) == 101_u8
      return i + 5
    end
    return -1
  elsif b == 110_u8
    if i + 4 <= len && s.byte_at(i + 1) == 117_u8 && s.byte_at(i + 2) == 108_u8 && s.byte_at(i + 3) == 108_u8
      return i + 4
    end
    return -1
  elsif b == 45_u8 || (b >= 48_u8 && b <= 57_u8)
    return parse_number_len(s, i, len, b)
  else
    return -1
  end
end

# ============================================================
# Escaping & Unescaping
# ============================================================

pub def unescape(raw: StrView) -> String
  t = raw.trim
  len = t.size
  return t.to_string if len < 2 || t.byte_at(0) != 34_u8
  inner = t.slice(1, len - 1)
  return inner.to_string if inner.find_char('\\').none?
  mut buf = String.with_capacity(len)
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
        h0 = hex_val(t.byte_at(i + 2))
        h1 = hex_val(t.byte_at(i + 3))
        h2 = hex_val(t.byte_at(i + 4))
        h3 = hex_val(t.byte_at(i + 5))
        if h0 >= 0 && h1 >= 0 && h2 >= 0 && h3 >= 0
          cp = (h0 * 4096) + (h1 * 256) + (h2 * 16) + h3
          if cp >= 0xD800 && cp <= 0xDBFF && i + 11 < limit && t.byte_at(i + 6) == 92_u8 && t.byte_at(i + 7) == 117_u8
            l0 = hex_val(t.byte_at(i + 8))
            l1 = hex_val(t.byte_at(i + 9))
            l2 = hex_val(t.byte_at(i + 10))
            l3 = hex_val(t.byte_at(i + 11))
            if l0 >= 0 && l1 >= 0 && l2 >= 0 && l3 >= 0
              lo_cp = (l0 * 4096) + (l1 * 256) + (l2 * 16) + l3
              if lo_cp >= 0xDC00 && lo_cp <= 0xDFFF
                full_cp = 0x10000 + ((cp - 0xD800) * 1024) + (lo_cp - 0xDC00)
                buf.push_byte!((240 + (full_cp / 262144)).to_u8)
                buf.push_byte!((128 + ((full_cp / 4096) % 64)).to_u8)
                buf.push_byte!((128 + ((full_cp / 64) % 64)).to_u8)
                buf.push_byte!((128 + (full_cp % 64)).to_u8)
                i += 12
                next
              end
            end
          end
          if cp >= 0xD800 && cp <= 0xDFFF
            # Lone surrogate fallback: emit U+FFFD replacement char (valid UTF-8, never CESU-8)
            buf.push_byte!(0xEF_u8)
            buf.push_byte!(0xBF_u8)
            buf.push_byte!(0xBD_u8)
          elsif cp <= 127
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
  buf
end

pub def write_escaped!(mut buf: String, val: StrView)
  i = 0
  chunk_start = 0
  len = val.size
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
        buf.push_byte!(hex_char(b >> 4))
        buf.push_byte!(hex_char(b & 15_u8))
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

pub def escape(val: StrView) -> String
  mut buf = String.with_capacity(val.size + 8)
  write_escaped!(mut buf, val)
  buf
end

# ============================================================
# Strict RFC 8259 Validator & ValueArena DOM Parser
# ============================================================

pub def valid?(raw: StrView) -> Bool
  len = raw.size
  return false if len == 0
  start = if raw.byte_at(0) <= 32_u8 then skip_ws_len(raw, 0, len) else 0 end
  return false if start >= len
  end_pos = parse_value_len(raw, start, len, 0)
  return false if end_pos < 0
  return true if end_pos == len
  after = skip_ws_len(raw, end_pos, len)
  after == len
end

struct ParsedSpan
  node_id: Int64
  next_pos: Int64
end

def parse_into_arena!(mut arena: ValueArena, s: StrView, start: Int64, len: Int64, depth: Int64) -> Result[ParsedSpan, ParseError]
  return Err(ParseError.at_src(s, start, "JSON nesting depth exceeds 64")) if depth > 64
  i = skip_ws_len(s, start, len)
  return Err(ParseError.at_src(s, i, "unexpected end of JSON input")) if i >= len
  b = s.byte_at(i)

  if b == 34_u8
    end_s = parse_string_body(s, i, len)
    return Err(ParseError.at_src(s, i, "invalid JSON string")) if end_s < 0
    val = unescape(s.slice(i, end_s))
    id = arena.add_str!(val)
    Ok(ParsedSpan.new(node_id: id, next_pos: end_s))
  elsif b == 123_u8
    obj_id = arena.add_object!
    i = skip_ws_len(s, i + 1, len)
    return Err(ParseError.at_src(s, i, "unclosed JSON object")) if i >= len
    if s.byte_at(i) == 125_u8
      return Ok(ParsedSpan.new(node_id: obj_id, next_pos: i + 1))
    end
    while true
      return Err(ParseError.at_src(s, i, "expected string key in JSON object")) if s.byte_at(i) != 34_u8
      k_end = parse_string_body(s, i, len)
      return Err(ParseError.at_src(s, i, "invalid JSON object key")) if k_end < 0
      child_key = unescape(s.slice(i, k_end))
      i = skip_ws_len(s, k_end, len)
      return Err(ParseError.at_src(s, i, "expected ':' after JSON object key")) if i >= len || s.byte_at(i) != 58_u8
      val_span = try parse_into_arena!(mut arena, s, i + 1, len, depth + 1)
      arena.object_set!(obj_id, child_key, val_span.node_id)
      i = skip_ws_len(s, val_span.next_pos, len)
      return Err(ParseError.at_src(s, i, "unclosed JSON object")) if i >= len
      c = s.byte_at(i)
      if c == 125_u8
        return Ok(ParsedSpan.new(node_id: obj_id, next_pos: i + 1))
      elsif c == 44_u8
        i = skip_ws_len(s, i + 1, len)
        return Err(ParseError.at_src(s, i, "trailing comma in JSON object")) if i >= len || s.byte_at(i) == 125_u8
      else
        return Err(ParseError.at_src(s, i, "expected ',' or '}' in JSON object"))
      end
    end
    Err(ParseError.at_src(s, i, "unclosed JSON object"))
  elsif b == 91_u8
    arr_id = arena.add_array!
    i = skip_ws_len(s, i + 1, len)
    return Err(ParseError.at_src(s, i, "unclosed JSON array")) if i >= len
    if s.byte_at(i) == 93_u8
      return Ok(ParsedSpan.new(node_id: arr_id, next_pos: i + 1))
    end
    while true
      val_span = try parse_into_arena!(mut arena, s, i, len, depth + 1)
      arena.array_push!(arr_id, val_span.node_id)
      i = skip_ws_len(s, val_span.next_pos, len)
      return Err(ParseError.at_src(s, i, "unclosed JSON array")) if i >= len
      c = s.byte_at(i)
      if c == 93_u8
        return Ok(ParsedSpan.new(node_id: arr_id, next_pos: i + 1))
      elsif c == 44_u8
        i = skip_ws_len(s, i + 1, len)
        return Err(ParseError.at_src(s, i, "trailing comma in JSON array")) if i >= len || s.byte_at(i) == 93_u8
      else
        return Err(ParseError.at_src(s, i, "expected ',' or ']' in JSON array"))
      end
    end
    Err(ParseError.at_src(s, i, "unclosed JSON array"))
  elsif b == 116_u8
    if i + 4 <= len && s.slice(i, i + 4) == "true"
      id = arena.add_bool!(true)
      Ok(ParsedSpan.new(node_id: id, next_pos: i + 4))
    else
      Err(ParseError.at_src(s, i, "invalid JSON literal"))
    end
  elsif b == 102_u8
    if i + 5 <= len && s.slice(i, i + 5) == "false"
      id = arena.add_bool!(false)
      Ok(ParsedSpan.new(node_id: id, next_pos: i + 5))
    else
      Err(ParseError.at_src(s, i, "invalid JSON literal"))
    end
  elsif b == 110_u8
    if i + 4 <= len && s.slice(i, i + 4) == "null"
      id = arena.add_null!
      Ok(ParsedSpan.new(node_id: id, next_pos: i + 4))
    else
      Err(ParseError.at_src(s, i, "invalid JSON literal"))
    end
  elsif b == 45_u8 || is_digit?(b)
    n_end = parse_number_len(s, i, len, b)
    return Err(ParseError.at_src(s, i, "invalid JSON number")) if n_end < 0
    num_s = s.slice(i, n_end)
    if token_is_float?(num_s)
      id = arena.add_float!(num_s.to_f64)
      Ok(ParsedSpan.new(node_id: id, next_pos: n_end))
    else
      if iv = parse_strict_i64(num_s)
        id = arena.add_int!(iv)
        Ok(ParsedSpan.new(node_id: id, next_pos: n_end))
      else
        id = arena.add_float!(num_s.to_f64)
        Ok(ParsedSpan.new(node_id: id, next_pos: n_end))
      end
    end
  else
    Err(ParseError.at_src(s, i, "unexpected token in JSON"))
  end
end

pub def parse(raw: StrView) -> Result[ValueArena, ParseError]
  len = raw.size
  return Err(ParseError.at_src(raw, 0, "empty JSON input")) if len == 0
  arena = ValueArena.new
  span = try parse_into_arena!(mut arena, raw, 0, len, 0)
  after = skip_ws_len(raw, span.next_pos, len)
  if after != len
    return Err(ParseError.at_src(raw, after, "trailing characters after JSON value"))
  end
  arena.set_root!(span.node_id)
  Ok(arena)
end

pub def validate(raw: StrView) -> Result[Unit, ParseError]
  _ = try parse(raw)
  Ok(Unit)
end

# ============================================================
# ValueArena JSON Serialization (Compact & Pretty)
# ============================================================

def push_indent!(mut buf: String, spaces: Int64)
  i = 0
  while i < spaces
    buf.push_byte!(32_u8)
    i += 1
  end
end

def write_arena_node!(mut buf: String, arena: ValueArena, id: Int64, indent: Int64, depth: Int64)
  if id < 0 || id >= arena.size || depth > 128
    buf << "null"
    return
  end
  match arena.kind(id)
    when ValueKind::Null
      buf << "null"
    when ValueKind::Bool
      if b = arena.as_bool(id)
        if b then buf << "true" else buf << "false" end
      else
        buf << "false"
      end
    when ValueKind::Int
      if iv = arena.as_int(id)
        buf << "#{iv}"
      else
        buf << "0"
      end
    when ValueKind::Float
      if fv = arena.as_float(id)
        if Math.finite?(fv)
          buf << "#{fv}"
        else
          buf << "null"
        end
      else
        buf << "0.0"
      end
    when ValueKind::Str
      buf.push_byte!(34_u8)
      if sv = arena.as_str(id)
        write_escaped!(mut buf, sv)
      end
      buf.push_byte!(34_u8)
    when ValueKind::Array
      n = arena.array_len(id)
      if n == 0
        buf << "[]"
        return
      end
      buf.push_byte!(91_u8)
      i = 0
      while i < n
        if i > 0
          buf.push_byte!(44_u8)
        end
        if indent > 0
          buf.push_byte!(10_u8)
          push_indent!(mut buf, (depth + 1) * indent)
        end
        if cid = arena.array_at(id, i)
          write_arena_node!(mut buf, arena, cid, indent, depth + 1)
        else
          buf << "null"
        end
        i += 1
      end
      if indent > 0
        buf.push_byte!(10_u8)
        push_indent!(mut buf, depth * indent)
      end
      buf.push_byte!(93_u8)
    when ValueKind::Object
      ks = arena.object_keys(id)
      n = ks.size.to_int
      if n == 0
        buf << "{}"
        return
      end
      buf.push_byte!(123_u8)
      i = 0
      while i < n
        if i > 0
          buf.push_byte!(44_u8)
        end
        if indent > 0
          buf.push_byte!(10_u8)
          push_indent!(mut buf, (depth + 1) * indent)
        end
        k = ks[i]
        buf.push_byte!(34_u8)
        write_escaped!(mut buf, k)
        if indent > 0
          buf << "\": "
        else
          buf << "\":"
        end
        if cid = arena.object_get(id, k)
          write_arena_node!(mut buf, arena, cid, indent, depth + 1)
        else
          buf << "null"
        end
        i += 1
      end
      if indent > 0
        buf.push_byte!(10_u8)
        push_indent!(mut buf, depth * indent)
      end
      buf.push_byte!(125_u8)
  end
end

pub def stringify_node(arena: ValueArena, id: Int64) -> String
  mut buf = String.with_capacity(128)
  write_arena_node!(mut buf, arena, id, 0, 0)
  buf
end

pub def stringify(arena: ValueArena) -> String
  stringify_node(arena, arena.root)
end

pub def stringify_node_pretty(arena: ValueArena, id: Int64, indent: Int64) -> String
  step = if indent < 1 then 2 else indent end
  mut buf = String.with_capacity(256)
  write_arena_node!(mut buf, arena, id, step, 0)
  buf
end

pub def stringify_pretty(arena: ValueArena, indent: Int64) -> String
  stringify_node_pretty(arena, arena.root, indent)
end

# ============================================================
# Fast Zero-Copy Query Helpers, Formatting & RFC 6901 Pointer
# ============================================================

pub def value_type(raw: StrView) -> StrView
  return "invalid" if !valid?(raw)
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
  elsif b == 45_u8 || is_digit?(b)
    "number"
  else
    "invalid"
  end
end

def get_raw_inner(json: StrView, key: StrView) -> StrView
  len = json.size
  return "" if len < 2
  i = 0
  c = json.byte_at(0)
  if c <= 32_u8
    i = skip_ws_len(json, 0, len)
    return "" if i >= len
    c = json.byte_at(i)
  end
  return "" if c != 123_u8
  key_len = key.size

  i += 1
  return "" if i >= len
  c = json.byte_at(i)
  if c <= 32_u8
    i = skip_ws_len(json, i, len)
    return "" if i >= len
    c = json.byte_at(i)
  end
  while c != 125_u8
    return "" if c != 34_u8
    key_end = skip_string_fast(json, i, len)
    return "" if key_end < 0
    raw_key_inner = json.slice(i + 1, key_end - 1)
    matched = if raw_key_inner.find_char('\\').none?
      (key_end - i - 2 == key_len) && (raw_key_inner == key)
    else
      unescape(json.slice(i, key_end)) == key
    end

    i = key_end
    return "" if i >= len
    c = json.byte_at(i)
    if c <= 32_u8
      i = skip_ws_len(json, i, len)
      return "" if i >= len
      c = json.byte_at(i)
    end
    return "" if c != 58_u8
    val_start = i + 1
    return "" if val_start >= len
    if json.byte_at(val_start) <= 32_u8
      val_start = skip_ws_len(json, val_start, len)
    end
    val_end = skip_value_fast(json, val_start, len, 0)
    return "" if val_end < 0

    if matched
      return json.slice(val_start, val_end)
    end

    i = val_end
    return "" if i >= len
    c = json.byte_at(i)
    if c <= 32_u8
      i = skip_ws_len(json, i, len)
      return "" if i >= len
      c = json.byte_at(i)
    end
    if c == 44_u8
      i += 1
      return "" if i >= len
      c = json.byte_at(i)
      if c <= 32_u8
        i = skip_ws_len(json, i, len)
        return "" if i >= len
        c = json.byte_at(i)
      end
    else
      break
    end
  end
  ""
end

pub def get_raw(json: StrView, key: StrView) -> Option[StrView]
  v = get_raw_inner(json, key)
  if v.empty? then None else Some(v) end
end

pub def has?(json: StrView, key: StrView) -> Bool
  !get_raw_inner(json, key).empty?
end

pub def is_null?(json: StrView, key: StrView) -> Bool
  get_raw_inner(json, key) == "null"
end

pub def null?(json: StrView, key: StrView) -> Bool
  is_null?(json, key)
end

pub def to_json_string(arena: ValueArena) -> String
  stringify(arena)
end

pub def parse_json(raw: StrView) -> Result[ValueArena, ParseError]
  parse(raw)
end

pub def get_str(json: StrView, key: StrView) -> Option[String]
  raw = get_raw_inner(json, key)
  return None if raw.empty? || raw.byte_at(0) != 34_u8
  Some(unescape(raw))
end

pub def get_i64(json: StrView, key: StrView) -> Option[Int64]
  raw = get_raw_inner(json, key)
  return None if raw.empty?
  b = raw.byte_at(0)
  return None if !(b == 45_u8 || is_digit?(b))
  parse_strict_i64(raw)
end

pub def get_f64(json: StrView, key: StrView) -> Option[Float64]
  raw = get_raw_inner(json, key)
  return None if raw.empty?
  b = raw.byte_at(0)
  return None if !(b == 45_u8 || is_digit?(b))
  return None if parse_number_len(raw, 0, raw.size, b) != raw.size
  Some(raw.to_f64)
end

pub def get_bool(json: StrView, key: StrView) -> Option[Bool]
  raw = get_raw_inner(json, key)
  if raw == "true"
    Some(true)
  elsif raw == "false"
    Some(false)
  else
    None
  end
end

pub def keys(json: StrView) -> Array[String]
  out = Array[String].new
  t = json.trim
  len = t.size
  return out if len < 2 || t.byte_at(0) != 123_u8

  i = skip_ws_len(t, 1, len)
  while i < len && t.byte_at(i) != 125_u8
    break if t.byte_at(i) != 34_u8
    key_end = parse_string_len(t, i, len)
    break if key_end < 0
    out.push!(unescape(t.slice(i, key_end)))

    i = skip_ws_len(t, key_end, len)
    break if i >= len || t.byte_at(i) != 58_u8
    val_end = parse_value_len(t, i + 1, len, 0)
    break if val_end < 0

    i = skip_ws_len(t, val_end, len)
    if i < len && t.byte_at(i) == 44_u8
      i = skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  out
end

pub def path_raw(json: StrView, path: StrView) -> Option[StrView]
  return Some(json.trim) if path.empty?
  cur = json
  rest = path
  while !rest.empty?
    dot = rest.find_char('.')
    seg = if d = dot then rest.slice(0, d) else rest end
    cur = get_raw_inner(cur, seg)
    return None if cur.empty?
    if d = dot
      rest = rest.slice(d + 1, rest.size)
    else
      break
    end
  end
  Some(cur)
end

pub def array_len(json: StrView) -> Int64
  t = json.trim
  len = t.size
  return 0 if len < 2 || t.byte_at(0) != 91_u8
  i = skip_ws_len(t, 1, len)
  return 0 if i < len && t.byte_at(i) == 93_u8

  count = 0
  while i < len && t.byte_at(i) != 93_u8
    nxt = parse_value_len(t, i, len, 0)
    break if nxt < 0
    count += 1
    i = skip_ws_len(t, nxt, len)
    if i < len && t.byte_at(i) == 44_u8
      i = skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  count
end

pub def array_get(json: StrView, target_idx: Int64) -> Option[StrView]
  t = json.trim
  len = t.size
  return None if len < 2 || t.byte_at(0) != 91_u8 || target_idx < 0
  i = skip_ws_len(t, 1, len)
  idx = 0

  while i < len && t.byte_at(i) != 93_u8
    nxt = parse_value_len(t, i, len, 0)
    return None if nxt < 0
    if idx == target_idx
      return Some(t.slice(i, nxt).trim)
    end
    idx += 1
    i = skip_ws_len(t, nxt, len)
    if i < len && t.byte_at(i) == 44_u8
      i = skip_ws_len(t, i + 1, len)
    else
      break
    end
  end
  None
end

pub def minify(raw: StrView) -> String
  len = raw.size
  mut buf = String.with_capacity(len)
  in_str = false
  i = 0
  while i < len
    b = raw.byte_at(i)
    if in_str
      buf.push_byte!(b)
      if b == 92_u8 && i + 1 < len
        i += 1
        buf.push_byte!(raw.byte_at(i))
      elsif b == 34_u8
        in_str = false
      end
    else
      if b == 34_u8
        in_str = true
        buf.push_byte!(b)
      elsif !is_ws?(b)
        buf.push_byte!(b)
      end
    end
    i += 1
  end
  buf
end

pub def pretty(raw: StrView, indent: Int64) -> String
  step = if indent < 0 then 0 else indent end
  len = raw.size
  mut buf = String.with_capacity(len * 2 + 16)
  depth = 0
  in_str = false
  i = 0
  while i < len
    b = raw.byte_at(i)
    if in_str
      buf.push_byte!(b)
      if b == 92_u8 && i + 1 < len
        i += 1
        buf.push_byte!(raw.byte_at(i))
      elsif b == 34_u8
        in_str = false
      end
      i += 1
    elsif is_ws?(b)
      i += 1
    elsif b == 34_u8
      in_str = true
      buf.push_byte!(b)
      i += 1
    elsif b == 123_u8 || b == 91_u8
      close_ch = if b == 123_u8 then 125_u8 else 93_u8 end
      nxt = skip_ws_len(raw, i + 1, len)
      if nxt < len && raw.byte_at(nxt) == close_ch
        buf.push_byte!(b)
        buf.push_byte!(close_ch)
        i = nxt + 1
      else
        buf.push_byte!(b)
        depth += 1
        buf.push_byte!(10_u8)
        push_indent!(mut buf, depth * step)
        i += 1
      end
    elsif b == 125_u8 || b == 93_u8
      if depth > 0
        depth -= 1
      end
      buf.push_byte!(10_u8)
      push_indent!(mut buf, depth * step)
      buf.push_byte!(b)
      i += 1
    elsif b == 44_u8
      buf.push_byte!(44_u8)
      buf.push_byte!(10_u8)
      push_indent!(mut buf, depth * step)
      i += 1
    elsif b == 58_u8
      buf << ": "
      i += 1
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf
end

def pointer_unescape_seg(seg: StrView) -> String
  return seg.to_string if seg.find_char('~').none?
  len = seg.size
  mut buf = String.with_capacity(len)
  i = 0
  while i < len
    b = seg.byte_at(i)
    if b == 126_u8 && i + 1 < len
      nxt = seg.byte_at(i + 1)
      if nxt == 49_u8
        buf.push_byte!(47_u8)
        i += 2
        next
      elsif nxt == 48_u8
        buf.push_byte!(126_u8)
        i += 2
        next
      end
    end
    buf.push_byte!(b)
    i += 1
  end
  buf
end

def is_nonneg_int?(s: StrView) -> Bool
  len = s.size
  return false if len == 0
  return false if len > 1 && s.byte_at(0) == 48_u8
  i = 0
  while i < len
    return false if !is_digit?(s.byte_at(i))
    i += 1
  end
  true
end

pub def pointer(raw: StrView, ptr: StrView) -> Option[StrView]
  return Some(raw.trim) if ptr.empty?
  return None if ptr.byte_at(0) != 47_u8
  cur = raw.trim
  rest = ptr.slice(1, ptr.size)
  while true
    return None if cur.empty?
    slash = rest.find_char('/')
    seg_raw = if s = slash then rest.slice(0, s) else rest end
    seg = pointer_unescape_seg(seg_raw)
    c0 = cur.byte_at(0)
    if c0 == 123_u8
      cur = get_raw_inner(cur, seg)
    elsif c0 == 91_u8
      return None if !is_nonneg_int?(seg)
      if elem = array_get(cur, seg.to_i64)
        cur = elem
      else
        return None
      end
    else
      return None
    end
    if s = slash
      rest = rest.slice(s + 1, rest.size)
    else
      break
    end
  end
  if cur.empty? then None else Some(cur) end
end

# ============================================================
# Zero-Temp-Alloc Streaming Builders (`JsonBuilder`, `JsonArrayBuilder`)
# ============================================================

pub struct JsonBuilder
  buf: String
  count: Int64
end

impl JsonBuilder
  pub def object -> JsonBuilder
    mut b = String.with_capacity(128)
    b << "{"
    JsonBuilder.new(buf: take b, count: 0)
  end

  def write_key!(key: StrView)
    if @count > 0
      @buf.push_byte!(44_u8)
    end
    @count += 1
    @buf.push_byte!(34_u8)
    write_escaped!(mut @buf, key)
    @buf << "\":"
  end

  pub def kv_str!(key: StrView, val: StrView)
    write_key!(key)
    @buf.push_byte!(34_u8)
    write_escaped!(mut @buf, val)
    @buf.push_byte!(34_u8)
  end

  pub def kv_i64!(key: StrView, val: Int64)
    write_key!(key)
    @buf << "#{val}"
  end

  pub def kv_f64!(key: StrView, val: Float64)
    write_key!(key)
    if Math.finite?(val)
      @buf << "#{val}"
    else
      @buf << "null"
    end
  end

  pub def kv_bool!(key: StrView, val: Bool)
    write_key!(key)
    @buf << "#{val}"
  end

  pub def kv_null!(key: StrView)
    write_key!(key)
    @buf << "null"
  end

  pub def kv_raw!(key: StrView, raw_json: StrView)
    write_key!(key)
    @buf << raw_json
  end

  pub def finish_object! -> String
    @buf.push_byte!(125_u8)
    @buf.clone
  end
end

pub struct JsonArrayBuilder
  buf: String
  count: Int64
end

impl JsonArrayBuilder
  pub def new -> JsonArrayBuilder
    mut b = String.with_capacity(128)
    b << "["
    JsonArrayBuilder.new(buf: take b, count: 0)
  end

  def comma!
    if @count > 0
      @buf.push_byte!(44_u8)
    end
    @count += 1
  end

  pub def push_str!(val: StrView)
    comma!
    @buf.push_byte!(34_u8)
    write_escaped!(mut @buf, val)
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

  pub def push_raw!(raw_json: StrView)
    comma!
    @buf << raw_json
  end

  pub def finish! -> String
    @buf.push_byte!(93_u8)
    @buf.clone
  end
end
