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

def toml_unquote(raw: Str) -> String
  t = raw.trim
  len = t.size.to_int
  return t.to_string if len < 2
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
pub def toml_get_raw(text: Str, table: Str, key: Str) -> Str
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
  if raw.empty? then fallback else raw.to_i64 end
end

pub def toml_get_f64(text: Str, table: Str, key: Str, fallback: Float64) -> Float64
  raw = toml_get_raw(text, table, key)
  if raw.empty? then fallback else raw.to_f64 end
end

pub def toml_get_bool?(text: Str, table: Str, key: Str) -> Bool
  toml_get_raw(text, table, key) == "true"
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
