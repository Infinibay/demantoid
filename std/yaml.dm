# Demantoid Standard Library — YAML (.yaml / .yml subset limpio y práctico)
# Soporta claves raíz y anidadas por indentación (`server.port`), listas `- item`
# y flow lists `[a, b, c]`, comentarios `#`, escalares entrecomillados con escapes y `YamlBuilder`.

module StdYaml

def yaml_indent(line: Str) -> Int64
  i = 0
  len = line.size.to_int
  while i < len && line.byte_at(i) == 32_u8
    i += 1
  end
  i
end

def yaml_strip_comment(line: Str) -> Str
  len = line.size.to_int
  in_dq = false
  in_sq = false
  i = 0
  while i < len
    b = line.byte_at(i)
    if b == 92_u8 && in_dq && i + 1 < len
      i += 2
      next
    elsif b == 34_u8 && !in_sq
      in_dq = !in_dq
    elsif b == 39_u8 && !in_dq
      in_sq = !in_sq
    elsif b == 35_u8 && !in_dq && !in_sq && (i == 0 || line.byte_at(i - 1) == 32_u8)
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def yaml_strip_outer_quotes(val: Str) -> Str
  t = val.trim
  len = t.size.to_int
  if len >= 2
    f = t.byte_at(0)
    l = t.byte_at(len - 1)
    if (f == 34_u8 && l == 34_u8) || (f == 39_u8 && l == 39_u8)
      return t.slice(1, len - 1)
    end
  end
  t
end

def yaml_unquote(val: Str) -> String
  t = val.trim
  len = t.size.to_int
  return t.to_string if len < 2
  f = t.byte_at(0)
  l = t.byte_at(len - 1)
  if f == 39_u8 && l == 39_u8
    # Single-quoted YAML string: '' -> '
    buf = StringBuf.with_capacity(len.to_size)
    i = 1
    limit = len - 1
    while i < limit
      b = t.byte_at(i)
      if b == 39_u8 && i + 1 < limit && t.byte_at(i + 1) == 39_u8
        buf.push_byte!(39_u8)
        i += 2
      else
        buf.push_byte!(b)
        i += 1
      end
    end
    return buf.freeze
  end
  if f == 34_u8 && l == 34_u8
    # Double-quoted YAML string with \" \n \r \t \\ escapes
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

# Obtiene el valor crudo zero-copy en YAML por sección raíz (`section`, o `""` para nivel superior) y `key`
pub def yaml_get_raw(text: Str, section: Str, key: Str) -> Str
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = yaml_indent(raw_line)
    line = yaml_strip_comment(raw_line)

    if !line.empty? && !line.starts_with?("-")
      colon = line.index_of(':')
      if colon > 0
        k = line.slice(0, colon).trim
        v = line.slice(colon + 1, line.size).trim
        if ind == 0
          if v.empty?
            cur_sec = k
          else
            cur_sec = ""
            if section.empty? && k == key
              return v
            end
          end
        elsif cur_sec == section && k == key
          return v
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

# Obtiene un valor en YAML (descomillado con soporte de escapes)
pub def yaml_get(text: Str, section: Str, key: Str) -> String
  raw = yaml_get_raw(text, section, key)
  return "" if raw.empty?
  yaml_unquote(raw)
end

pub def yaml_get_or(text: Str, section: Str, key: Str, fallback: Str) -> String
  raw = yaml_get_raw(text, section, key)
  return fallback.to_string if raw.empty?
  yaml_unquote(raw)
end

pub def yaml_has?(text: Str, section: Str, key: Str) -> Bool
  !yaml_get_raw(text, section, key).empty?
end

pub def yaml_get_i64(text: Str, section: Str, key: Str, fallback: Int64) -> Int64
  v = yaml_strip_outer_quotes(yaml_get_raw(text, section, key))
  if v.empty? then fallback else v.to_i64 end
end

pub def yaml_get_f64(text: Str, section: Str, key: Str, fallback: Float64) -> Float64
  v = yaml_strip_outer_quotes(yaml_get_raw(text, section, key))
  if v.empty? then fallback else v.to_f64 end
end

pub def yaml_get_bool?(text: Str, section: Str, key: Str) -> Bool
  v = yaml_strip_outer_quotes(yaml_get_raw(text, section, key))
  v.casecmp?("true") || v.casecmp?("yes") || v.casecmp?("on")
end

# Extrae una lista YAML bajo `list_key:` (ej. `targets:\n  - x86_64\n  - arm64`)
pub def yaml_get_list(text: Str, list_key: Str) -> Array[String]
  items = Array[String].new
  in_list = false
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = yaml_indent(raw_line)
    line = yaml_strip_comment(raw_line)

    if !line.empty?
      if in_list
        if line.starts_with?("- ")
          items.push!(yaml_unquote(line.strip_prefix("- ")))
        elsif ind == 0
          in_list = false
        end
      end
      if !in_list && ind == 0
        colon = line.index_of(':')
        if colon > 0
          k = line.slice(0, colon).trim
          v = line.slice(colon + 1, line.size).trim
          if k == list_key && v.empty?
            in_list = true
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  items
end

# Extrae una flow list YAML inline `[a, "b, c", 'd']` bajo `section` y `key`
pub def yaml_get_flow_list(text: Str, section: Str, key: Str) -> Array[String]
  out = Array[String].new
  raw = yaml_get_raw(text, section, key)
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
        out.push!(yaml_unquote(item))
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

pub struct YamlBuilder
  buf: StringBuf
end

impl YamlBuilder
  pub def new -> YamlBuilder
    YamlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def kv!(key: Str, val: Str)
    @buf << "#{key}: #{val}\n"
  end

  pub def set_i64!(key: Str, val: Int64)
    @buf << "#{key}: #{val}\n"
  end

  pub def set_bool!(key: Str, val: Bool)
    @buf << "#{key}: #{val}\n"
  end

  pub def section!(name: Str)
    @buf << "#{name}:\n"
  end

  pub def nested_kv!(key: Str, val: Str)
    @buf << "  #{key}: #{val}\n"
  end

  pub def list_item!(val: Str)
    @buf << "  - #{val}\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
