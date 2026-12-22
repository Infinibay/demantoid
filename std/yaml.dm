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

# ---------------------------------------------------------------------------
# Multi-Level Dotted Path Lookup (`yaml_get_path`) & Block Scalars (`|` / `>`)
# ---------------------------------------------------------------------------

def yaml_is_block_scalar?(v: Str) -> Bool
  v == "|" || v == "|-" || v == "|+" || v == ">" || v == ">-" || v == ">+"
end

def yaml_read_block_scalar(text: Str, start_pos: Int64, parent_ind: Int64, indicator: Str) -> String
  len = text.size.to_int
  folded = indicator.starts_with?(">")
  strip_trail = indicator.ends_with?("-")
  keep_trail = indicator.ends_with?("+")

  lines = Array[String].new
  block_ind = -1
  pos = start_pos

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    if raw_line.blank?
      lines.push!("")
    else
      ind = yaml_indent(raw_line)
      break if ind <= parent_ind
      if block_ind < 0
        block_ind = ind
      end
      cut = if ind >= block_ind then block_ind else ind end
      lines.push!(raw_line.slice(cut, raw_line.size).to_string)
    end
    break if nl < 0
    pos = pos + nl + 1
  end

  # Remove trailing blank lines unless keep_trail (`|+`/`>+`)
  n = lines.size.to_int
  eff_n = n
  if !keep_trail
    while eff_n > 0 && lines[eff_n - 1].empty?
      eff_n -= 1
    end
  end

  buf = StringBuf.with_capacity(64)
  i = 0
  while i < eff_n
    if i > 0
      if folded
        if lines[i].empty? || lines[i - 1].empty?
          buf.push_byte!(10_u8)
        else
          buf.push_byte!(32_u8)
        end
      else
        buf.push_byte!(10_u8)
      end
    end
    buf << lines[i]
    i += 1
  end
  if !strip_trail && eff_n > 0
    buf.push_byte!(10_u8)
  end
  buf.freeze
end

def yaml_build_path(keys: Array[String], count: Int64) -> String
  buf = StringBuf.with_capacity(64)
  i = 0
  while i < count
    if i > 0
      buf.push_byte!(46_u8)
    end
    buf << keys[i]
    i += 1
  end
  buf.freeze
end

# Multi-level dotted path lookup (e.g. `yaml_get_path(doc, "a.b.c")`), supporting `|` and `>` block scalars!
pub def yaml_get_path(doc: Str, path: Str) -> String
  stack_keys = Array[String].new
  stack_ind = Array[Int64].new
  depth = 0
  pos = 0
  len = doc.size.to_int

  while pos < len
    rest = doc.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = yaml_indent(raw_line)
    line = yaml_strip_comment(raw_line)
    next_pos = if nl < 0 then len else pos + nl + 1 end

    if !line.empty? && !line.starts_with?("-") && line != "---" && line != "..."
      colon = line.index_of(':')
      if colon > 0
        k = line.slice(0, colon).trim
        v = line.slice(colon + 1, line.size).trim

        # Pop stack entries with indent >= current indent
        while depth > 0 && stack_ind[depth - 1] >= ind
          depth -= 1
        end

        if depth < stack_keys.size.to_int
          stack_keys[depth] = k.to_string
          stack_ind[depth] = ind
        else
          stack_keys.push!(k.to_string)
          stack_ind.push!(ind)
        end
        depth += 1

        cur_path = yaml_build_path(stack_keys, depth)
        if cur_path == path
          if yaml_is_block_scalar?(v)
            return yaml_read_block_scalar(doc, next_pos, ind, v)
          elsif !v.empty?
            return yaml_unquote(v)
          end
        end

        # If this key starts a block scalar that isn't our target, skip its indented body
        if yaml_is_block_scalar?(v)
          skip_pos = next_pos
          while skip_pos < len
            srest = doc.slice(skip_pos, len)
            snl = srest.index_of('\n')
            sraw = (if snl < 0 then srest else srest.slice(0, snl) end).strip_suffix("\r")
            if !sraw.blank? && yaml_indent(sraw) <= ind
              break
            end
            skip_pos = if snl < 0 then len else skip_pos + snl + 1 end
          end
          pos = skip_pos
          next
        end

        if !v.empty?
          # Leaf key: pop it back off the nesting stack
          depth -= 1
        end
      end
    end

    break if nl < 0
    pos = next_pos
  end
  ""
end

pub def yaml_get_path_or(doc: Str, path: Str, fallback: Str) -> String
  v = yaml_get_path(doc, path)
  if v.empty? then fallback.to_string else v end
end

pub def yaml_get_path_i64(doc: Str, path: Str, fallback: Int64) -> Int64
  v = yaml_get_path(doc, path)
  if v.empty? then fallback else v.to_i64 end
end

pub def yaml_get_path_bool?(doc: Str, path: Str) -> Bool
  v = yaml_get_path(doc, path)
  v.casecmp?("true") || v.casecmp?("yes") || v.casecmp?("on")
end

# Quotes YAML scalar values safely when they contain special syntax characters
pub def yaml_quote_safe(val: Str) -> String
  len = val.size.to_int
  return "\"\"" if len == 0
  needs = false
  first = val.byte_at(0)
  last = val.byte_at(len - 1)
  if first == 32_u8 || last == 32_u8 || first == 34_u8 || first == 39_u8 || first == 45_u8 ||
    first == 91_u8 || first == 123_u8 || first == 38_u8 || first == 42_u8 || first == 33_u8 ||
    first == 124_u8 || first == 62_u8 || first == 37_u8 || first == 64_u8 || first == 96_u8
    needs = true
  end
  i = 0
  while !needs && i < len
    b = val.byte_at(i)
    if b == 10_u8 || b == 13_u8 || b == 9_u8 || b == 34_u8 || b == 92_u8 || b == 35_u8 || b == 58_u8
      needs = true
    end
    i += 1
  end
  return val.to_string if !needs
  buf = StringBuf.with_capacity((len + 8).to_size)
  buf.push_byte!(34_u8)
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == 34_u8
      buf << "\\\""
    elsif b == 92_u8
      buf << "\\\\"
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
  buf.push_byte!(34_u8)
  buf.freeze
end

pub struct YamlBuilder
  buf: StringBuf
end

impl YamlBuilder
  pub def new -> YamlBuilder
    YamlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def kv!(key: Str, val: Str)
    q = yaml_quote_safe(val)
    @buf << "#{key}: #{q}\n"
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
    q = yaml_quote_safe(val)
    @buf << "  #{key}: #{q}\n"
  end

  pub def list_item!(val: Str)
    q = yaml_quote_safe(val)
    @buf << "  - #{q}\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
