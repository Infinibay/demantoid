# Demantoid Standard Library — TOML (Parser & Builder, Ruby-style)
# Soporta tablas `[server]` y punteadas `[server.tls]`, strings `"..."` y `'...'`,
# enteros con guiones bajos (`8_080`), flotantes, booleanos, arrays inline `["a", "b"]` y comentarios `#`.

module StdToml

def toml_strip_comment(line: Str) -> Str
  len = line.size.to_int
  in_dq = false
  in_sq = false
  i = 0
  while i < len
    b = line.byte_at(i)
    if b == 92_u8 && in_dq
      i += 2
      next
    elsif b == 34_u8 && !in_sq
      in_dq = !in_dq
    elsif b == 39_u8 && !in_dq
      in_sq = !in_sq
    elsif b == 35_u8 && !in_dq && !in_sq
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def toml_strip_underscores(raw: Str) -> String
  return raw.to_string if raw.index_of('_') < 0
  len = raw.size.to_int
  buf = StringBuf.with_capacity(len.to_size)
  i = 0
  while i < len
    b = raw.byte_at(i)
    if b != 95_u8
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.freeze
end

# Parses TOML v1.0 integers: decimal with `_`, `0x` hex, `0o` octal, `0b` binary, optional +/-
pub def toml_parse_i64(raw: Str, fallback: Int64) -> Int64
  clean = toml_strip_underscores(raw.trim)
  len = clean.size.to_int
  return fallback if len == 0

  neg = false
  pos = 0
  if clean.byte_at(0) == 45_u8
    neg = true
    pos = 1
  elsif clean.byte_at(0) == 43_u8
    pos = 1
  end
  return fallback if pos >= len

  # Check 0x / 0o / 0b prefixes
  if pos + 2 <= len && clean.byte_at(pos) == 48_u8
    p = clean.byte_at(pos + 1)
    if p == 120_u8 || p == 88_u8
      # Hex
      i = pos + 2
      return fallback if i >= len
      acc = 0
      while i < len
        b = clean.byte_at(i)
        d = if b >= 48_u8 && b <= 57_u8
          (b - 48_u8).to_i64
        elsif b >= 65_u8 && b <= 70_u8
          (b - 55_u8).to_i64
        elsif b >= 97_u8 && b <= 102_u8
          (b - 87_u8).to_i64
        else
          -1
        end
        return fallback if d < 0
        acc = acc * 16 + d
        i += 1
      end
      res_hex = if neg then -acc else acc end
      return res_hex
    elsif p == 111_u8 || p == 79_u8
      # Octal
      i = pos + 2
      return fallback if i >= len
      acc = 0
      while i < len
        b = clean.byte_at(i)
        return fallback if b < 48_u8 || b > 55_u8
        acc = acc * 8 + (b - 48_u8).to_i64
        i += 1
      end
      res_oct = if neg then -acc else acc end
      return res_oct
    elsif p == 98_u8 || p == 66_u8
      # Binary
      i = pos + 2
      return fallback if i >= len
      acc = 0
      while i < len
        b = clean.byte_at(i)
        return fallback if b != 48_u8 && b != 49_u8
        acc = acc * 2 + (b - 48_u8).to_i64
        i += 1
      end
      res_bin = if neg then -acc else acc end
      return res_bin
    end
  end

  # Standard decimal
  i = pos
  acc = 0
  while i < len
    b = clean.byte_at(i)
    return fallback if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  if neg then -acc else acc end
end

def toml_join_path(prefix: Str, suffix: Str) -> String
  if prefix.empty?
    suffix.to_string
  elsif suffix.empty?
    prefix.to_string
  else
    buf = StringBuf.with_capacity(prefix.size + suffix.size + 1)
    buf << prefix
    buf.push_byte!(46_u8)
    buf << suffix
    buf.freeze
  end
end

# Lookup a key inside an inline table `{ a = 1, b = "x" }`
pub def toml_inline_get_raw(inline_table: Str, key: Str) -> Str
  t = inline_table.trim
  len = t.size.to_int
  return "" if len < 2 || t.byte_at(0) != 123_u8 || t.byte_at(len - 1) != 125_u8
  inner = t.slice(1, len - 1).trim
  return "" if inner.empty?
  ilen = inner.size.to_int
  i = 0
  start = 0
  in_dq = false
  in_sq = false
  depth = 0
  while i <= ilen
    at_end = i == ilen
    is_sep = !at_end && !in_dq && !in_sq && depth == 0 && inner.byte_at(i) == 44_u8
    if at_end || is_sep
      pair = inner.slice(start, i).trim
      eq = pair.index_of('=')
      if eq > 0
        pk = pair.slice(0, eq).trim
        pv = pair.slice(eq + 1, pair.size).trim
        if pk == key
          return pv
        end
        # Nested dotted key inside inline table: a.b = v
        if pk.starts_with?(key) && pk.size.to_int > key.size.to_int && pk.byte_at(key.size.to_int) == 46_u8
          # handled by caller when splitting segments
        end
      end
      start = i + 1
    elsif !at_end
      b = inner.byte_at(i)
      if b == 92_u8 && in_dq && i + 1 < ilen
        i += 2
        next
      elsif b == 34_u8 && !in_sq
        in_dq = !in_dq
      elsif b == 39_u8 && !in_dq
        in_sq = !in_sq
      elsif !in_dq && !in_sq
        if b == 123_u8 || b == 91_u8
          depth += 1
        elsif (b == 125_u8 || b == 93_u8) && depth > 0
          depth -= 1
        end
      end
    end
    i += 1
  end
  ""
end

# Unescapes basic strings `"..."`, literal `'...'`, and multiline `"""..."""` / `'''...'''`
def toml_unquote(raw: Str) -> String
  t = raw.trim
  len = t.size.to_int
  return t.to_string if len < 2
  # Multiline literal '''...'''
  if len >= 6 && t.starts_with?("'''") && t.ends_with?("'''")
    inner = t.slice(3, len - 3)
    if inner.starts_with?("\r\n")
      return inner.slice(2, inner.size).to_string
    elsif inner.starts_with?("\n")
      return inner.slice(1, inner.size).to_string
    end
    return inner.to_string
  end
  # Multiline basic """..."""
  if len >= 6 && t.starts_with?("\"\"\"") && t.ends_with?("\"\"\"")
    inner = t.slice(3, len - 3)
    if inner.starts_with?("\r\n")
      inner = inner.slice(2, inner.size)
    elsif inner.starts_with?("\n")
      inner = inner.slice(1, inner.size)
    end
    ilen = inner.size.to_int
    buf = StringBuf.with_capacity(ilen.to_size)
    i = 0
    while i < ilen
      b = inner.byte_at(i)
      if b == 92_u8 && i + 1 < ilen
        nxt = inner.byte_at(i + 1)
        if nxt == 110_u8
          buf.push_byte!(10_u8)
        elsif nxt == 114_u8
          buf.push_byte!(13_u8)
        elsif nxt == 116_u8
          buf.push_byte!(9_u8)
        elsif nxt == 34_u8
          buf.push_byte!(34_u8)
        elsif nxt == 92_u8
          buf.push_byte!(92_u8)
        else
          buf.push_byte!(nxt)
        end
        i += 2
      else
        buf.push_byte!(b)
        i += 1
      end
    end
    return buf.freeze
  end
  first = t.byte_at(0)
  last = t.byte_at(len - 1)
  if first == 39_u8 && last == 39_u8
    # Literal string '...' sin escapes
    return t.slice(1, len - 1).to_string
  end
  if first == 34_u8 && last == 34_u8
    # Basic string "..." con escapes
    buf = StringBuf.with_capacity(len.to_size)
    i = 1
    limit = len - 1
    while i < limit
      b = t.byte_at(i)
      if b == 92_u8 && i + 1 < limit
        nxt = t.byte_at(i + 1)
        if nxt == 110_u8
          buf.push_byte!(10_u8)
        elsif nxt == 114_u8
          buf.push_byte!(13_u8)
        elsif nxt == 116_u8
          buf.push_byte!(9_u8)
        elsif nxt == 34_u8
          buf.push_byte!(34_u8)
        elsif nxt == 92_u8
          buf.push_byte!(92_u8)
        else
          buf.push_byte!(nxt)
        end
        i += 2
      else
        buf.push_byte!(b)
        i += 1
      end
    end
    return buf.freeze
  end
  t.to_string
end

def toml_write_escaped!(mut buf: StringBuf, val: Str)
  len = val.size.to_int
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == 92_u8
      buf << "\\\\"
    elsif b == 34_u8
      buf << "\\\""
    elsif b == 10_u8
      buf << "\\n"
    elsif b == 13_u8
      buf << "\\r"
    elsif b == 9_u8
      buf << "\\t"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
end

def toml_str_array_contains?(arr: Array[String], needle: Str) -> Bool
  i = 0
  n = arr.size.to_int
  while i < n
    return true if arr[i] == needle
    i += 1
  end
  false
end

# Obtiene el valor crudo de `table` (ej. `"server.tls"` o `""` para raíz) y `key`
# Soporta claves punteadas (`a.b = 1`), tablas inline (`p = { x = 1 }`) y strings multilínea `"""..."""` / `'''...'''`
pub def toml_get_raw(text: Str, table: Str, key: Str) -> Str
  cur_table = ""
  in_array_table = false
  target_full = toml_join_path(table, key)
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line_no_cr = raw_line.strip_suffix("\r")
    trimmed = line_no_cr.trim

    if !trimmed.empty? && !trimmed.starts_with?("#")
      if trimmed.starts_with?("[[") && trimmed.ends_with?("]]")
        in_array_table = true
        cur_table = ""
      elsif trimmed.starts_with?("[") && trimmed.ends_with?("]")
        hdr = toml_strip_comment(line_no_cr)
        if hdr.starts_with?("[") && hdr.ends_with?("]") && !hdr.starts_with?("[[")
          cur_table = hdr.slice(1, hdr.size.to_int - 1).trim
          in_array_table = false
        end
      elsif !in_array_table
        eq = line_no_cr.index_of('=')
        if eq > 0
          k = line_no_cr.slice(0, eq).trim
          v_after_eq = line_no_cr.slice(eq + 1, line_no_cr.size).trim

          # Check multiline """ or ''' string spanning multiple lines
          is_ml_dq = v_after_eq.starts_with?("\"\"\"") && (v_after_eq.size.to_int < 6 || !v_after_eq.ends_with?("\"\"\""))
          is_ml_sq = v_after_eq.starts_with?("'''") && (v_after_eq.size.to_int < 6 || !v_after_eq.ends_with?("'''"))
          if is_ml_dq || is_ml_sq
            delim = if is_ml_dq then "\"\"\"" else "'''" end
            # Find opening delimiter position in `text`
            val_start_in_line = eq + 1
            while val_start_in_line < line_no_cr.size.to_int && (line_no_cr.byte_at(val_start_in_line) == 32_u8 || line_no_cr.byte_at(val_start_in_line) == 9_u8)
              val_start_in_line += 1
            end
            abs_start = pos + val_start_in_line
            after_open = abs_start + 3
            close_rel = if after_open < len then text.slice(after_open, len).index_of_str(delim) else -1 end
            if close_rel >= 0
              abs_end = after_open + close_rel + 3
              full_k = toml_join_path(cur_table, k)
              if (cur_table == table && k == key) || full_k == target_full
                return text.slice(abs_start, abs_end)
              end
              # Advance pos past closing delimiter line
              after_close = text.slice(abs_end, len)
              nl2 = after_close.index_of('\n')
              break if nl2 < 0
              pos = abs_end + nl2 + 1
              next
            end
          end

          v = toml_strip_comment(v_after_eq)
          full_k = toml_join_path(cur_table, k)
          if (cur_table == table && k == key) || full_k == target_full
            return v
          end
          # Inline table lookup: e.g. `point = { x = 1, y = 2 }` queried with table="point", key="x"
          if v.starts_with?("{") && v.ends_with?("}")
            if full_k == table
              found = toml_inline_get_raw(v, key)
              return found if !found.empty?
            end
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

pub def toml_has?(text: Str, table: Str, key: Str) -> Bool
  !toml_get_raw(text, table, key).empty?
end

pub def toml_get_str(text: Str, table: Str, key: Str) -> String
  raw = toml_get_raw(text, table, key)
  return "" if raw.empty?
  toml_unquote(raw)
end

pub def toml_get_str_or(text: Str, table: Str, key: Str, fallback: Str) -> String
  raw = toml_get_raw(text, table, key)
  return fallback.to_string if raw.empty?
  toml_unquote(raw)
end

pub def toml_get_i64(text: Str, table: Str, key: Str, fallback: Int64) -> Int64
  raw = toml_get_raw(text, table, key)
  return fallback if raw.empty?
  toml_parse_i64(raw, fallback)
end

pub def toml_get_f64(text: Str, table: Str, key: Str, fallback: Float64) -> Float64
  raw = toml_get_raw(text, table, key)
  return fallback if raw.empty?
  toml_strip_underscores(raw).to_f64
end

pub def toml_get_bool?(text: Str, table: Str, key: Str) -> Bool
  toml_get_raw(text, table, key) == "true"
end

# Array-of-tables `[[name]]` support (TOML v1.0)
pub def toml_array_table_count(text: Str, table_name: Str) -> Int64
  count = 0
  pos = 0
  len = text.size.to_int
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = toml_strip_comment(raw_line.strip_suffix("\r"))
    if line.starts_with?("[[") && line.ends_with?("]]") && line.size.to_int >= 4
      name = line.slice(2, line.size.to_int - 2).trim
      if name == table_name
        count += 1
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  count
end

pub def toml_array_table_get_raw(text: Str, table_name: Str, idx: Int64, key: Str) -> Str
  return "" if idx < 0
  cur_arr = ""
  cur_idx = -1
  pos = 0
  len = text.size.to_int
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = toml_strip_comment(raw_line.strip_suffix("\r"))
    if !line.empty?
      if line.starts_with?("[[") && line.ends_with?("]]") && line.size.to_int >= 4
        name = line.slice(2, line.size.to_int - 2).trim
        if name == table_name
          cur_arr = name
          cur_idx += 1
        else
          cur_arr = ""
        end
      elsif line.starts_with?("[") && line.ends_with?("]")
        cur_arr = ""
      elsif cur_arr == table_name && cur_idx == idx
        eq = line.index_of('=')
        if eq > 0
          k = line.slice(0, eq).trim
          if k == key
            return line.slice(eq + 1, line.size).trim
          end
        end
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

pub def toml_array_table_get_str(text: Str, table_name: Str, idx: Int64, key: Str) -> String
  raw = toml_array_table_get_raw(text, table_name, idx, key)
  return "" if raw.empty?
  toml_unquote(raw)
end

pub def toml_array_table_get_i64(text: Str, table_name: Str, idx: Int64, key: Str, fallback: Int64) -> Int64
  raw = toml_array_table_get_raw(text, table_name, idx, key)
  return fallback if raw.empty?
  toml_parse_i64(raw, fallback)
end

pub def toml_tables(text: Str) -> Array[String]
  out = Array[String].new
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = toml_strip_comment(raw_line.strip_suffix("\r"))

    if line.starts_with?("[") && line.ends_with?("]") && !line.starts_with?("[[") && line.size.to_int >= 2
      tbl = line.slice(1, line.size.to_int - 1).trim
      if !tbl.empty? && !toml_str_array_contains?(out, tbl)
        out.push!(tbl.to_string)
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

pub def toml_keys(text: Str, table: Str) -> Array[String]
  out = Array[String].new
  cur_table = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = toml_strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]") && !line.starts_with?("[[")
        cur_table = line.slice(1, line.size.to_int - 1).trim
      elsif cur_table == table
        eq = line.index_of('=')
        if eq > 0
          k = line.slice(0, eq).trim
          if !k.empty? && !toml_str_array_contains?(out, k)
            out.push!(k.to_string)
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

# Parsea un array TOML inline como `["x86_64", "arm64", "say \"hi\""]`
pub def toml_get_array(text: Str, table: Str, key: Str) -> Array[String]
  out = Array[String].new
  raw = toml_get_raw(text, table, key)
  len = raw.size.to_int
  return out if len < 2 || raw.byte_at(0) != 91_u8 || raw.byte_at(len - 1) != 93_u8

  inner = raw.slice(1, len - 1).trim
  return out if inner.empty?

  i = 0
  ilen = inner.size.to_int
  start = 0
  in_dq = false
  in_sq = false
  while i <= ilen
    at_end = i == ilen
    is_sep = !at_end && !in_dq && !in_sq && inner.byte_at(i) == 44_u8
    if at_end || is_sep
      item = inner.slice(start, i).trim
      if !item.empty?
        out.push!(toml_unquote(item))
      end
      start = i + 1
    elsif !at_end
      b = inner.byte_at(i)
      if b == 92_u8 && in_dq && i + 1 < ilen
        i += 2
        next
      elsif b == 34_u8 && !in_sq
        in_dq = !in_dq
      elsif b == 39_u8 && !in_dq
        in_sq = !in_sq
      end
    end
    i += 1
  end
  out
end

# Builder ergonómico para generar archivos `.toml`
pub struct TomlBuilder
  buf: StringBuf
end

impl TomlBuilder
  pub def new -> TomlBuilder
    TomlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def table!(name: Str)
    @buf << "\n[#{name}]\n"
  end

  pub def comment!(text: Str)
    @buf << "# #{text}\n"
  end

  pub def set_str!(key: Str, val: Str)
    @buf << "#{key} = \""
    toml_write_escaped!(mut @buf, val)
    @buf << "\"\n"
  end

  pub def set_i64!(key: Str, val: Int64)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_f64!(key: Str, val: Float64)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_bool!(key: Str, val: Bool)
    @buf << "#{key} = #{val}\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
