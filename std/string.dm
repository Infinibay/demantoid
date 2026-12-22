# Demantoid Standard Library — String & Str (Ruby-style ergonomics, 0 <'a>, Verified ASCII)

module StdString

# ============================================================
# Verified ASCII Predicates & Conversions (Lean 4)
# ============================================================

pub verified total def ascii_digit?(b: UInt8) -> res: Bool
  ensures res == (b >= 48_u8 && b <= 57_u8)

  b >= 48_u8 && b <= 57_u8
end

pub verified total def ascii_upper?(b: UInt8) -> res: Bool
  ensures res == (b >= 65_u8 && b <= 90_u8)

  b >= 65_u8 && b <= 90_u8
end

pub verified total def ascii_lower?(b: UInt8) -> res: Bool
  ensures res == (b >= 97_u8 && b <= 122_u8)

  b >= 97_u8 && b <= 122_u8
end

pub verified total def ascii_alpha?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8))

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
end

pub verified total def ascii_alnum?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8))

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8)
end

pub verified total def ascii_space?(b: UInt8) -> res: Bool
  ensures res == (b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8 || b == 11_u8 || b == 12_u8)

  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8 || b == 11_u8 || b == 12_u8
end

pub verified total def ascii_to_lower(b: UInt8) -> res: UInt8
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0_u8 && res <= 255_u8 && ((b >= 65_u8 && b <= 90_u8) ==> (res == b + 32_u8))

  if b >= 65_u8 && b <= 90_u8
    b + 32_u8
  else
    b
  end
end

pub verified total def ascii_to_upper(b: UInt8) -> res: UInt8
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0_u8 && res <= 255_u8 && ((b >= 97_u8 && b <= 122_u8) ==> (res == b - 32_u8))

  if b >= 97_u8 && b <= 122_u8
    b - 32_u8
  else
    b
  end
end

# ============================================================
# Core Backwards-Compatible String Helpers
# ============================================================

# Devuelve la primera palabra de un texto sin copiar bytes (vista Str de 2ª clase)
pub def first_word(text: Str) -> Str
  t = text.trim
  idx = t.index_of(' ')
  if idx < 0
    t
  else
    t.slice(0, idx)
  end
end

# Devuelve el resto después del primer separador `sep` (vista Str zero-copy)
pub def after_char(text: Str, sep: Char) -> Str
  idx = text.index_of(sep)
  if idx < 0
    ""
  else
    text.slice(idx + 1, text.size)
  end
end

# Devuelve la parte anterior al primer separador `sep` (vista Str zero-copy)
pub def before_char(text: Str, sep: Char) -> Str
  idx = text.index_of(sep)
  if idx < 0
    text
  else
    text.slice(0, idx)
  end
end

# Repite un texto `n` veces usando StringBuf (1 sola alocación limpia)
pub def repeat_str(text: Str, n: Int64) -> String
  return "" if n <= 0 || text.empty?
  buf = StringBuf.with_capacity(text.size * n.to_u64)
  n.times do
    buf << text
  end
  buf.freeze
end

# Rellena a la izquierda hasta `width` caracteres con `pad`
pub def pad_left_str(text: Str, width: Int64, pad: Str) -> String
  len = text.size.to_int
  return text.to_string if len >= width
  p = if pad.empty? then " " else pad end
  missing = width - len
  buf = StringBuf.with_capacity((len + missing * p.size.to_int).to_u64)
  missing.times do
    buf << p
  end
  buf << text
  buf.freeze
end

# Construye un encabezado visual limpio al estilo Ruby (1 sola alocación de StringBuf)
pub def section_banner(title: Str) -> String
  line_len = title.size.to_int + 8
  total_cap = line_len * 3 + 2
  buf = StringBuf.with_capacity(total_cap.to_u64)
  i = 0
  while i < line_len
    buf.push_byte!(61_u8)
    i += 1
  end
  buf << "\n=== "
  buf << title
  buf << " ===\n"
  i = 0
  while i < line_len
    buf.push_byte!(61_u8)
    i += 1
  end
  buf.freeze
end

# Cuenta cuántas veces aparece un carácter ASCII en una vista Str (0 alocaciones)
pub def count_char(text: Str, target: Char) -> Int64
  total = 0
  i = 0
  len = text.size.to_int
  t_byte = target.to_i64
  while i < len
    if text.byte_at(i).to_i64 == t_byte
      total += 1
    end
    i += 1
  end
  total
end

# ============================================================
# Ruby-Style String Core Suite
# ============================================================

# Divide `text` por el separador `sep` (si `sep` está vacío, divide por byte)
pub def str_split(text: Str, sep: Str) -> Array[String]
  out = Array[String].new
  len = text.size.to_int
  return out if len == 0
  sep_len = sep.size.to_int
  if sep_len == 0
    i = 0
    while i < len
      out.push!(text.slice(i, i + 1).to_string)
      i += 1
    end
    return out
  end
  pos = 0
  while pos <= len
    rest = text.slice(pos, len)
    idx = rest.index_of_str(sep)
    if idx < 0
      out.push!(rest.to_string)
      break
    end
    out.push!(rest.slice(0, idx).to_string)
    pos = pos + idx + sep_len
  end
  out
end

# Divide `text` por un carácter `sep`
pub def str_split_char(text: Str, sep: Char) -> Array[String]
  out = Array[String].new
  len = text.size.to_int
  return out if len == 0
  pos = 0
  while pos <= len
    rest = text.slice(pos, len)
    idx = rest.index_of(sep)
    if idx < 0
      out.push!(rest.to_string)
      break
    end
    out.push!(rest.slice(0, idx).to_string)
    pos = pos + idx + 1
  end
  out
end

# Divide `text` en líneas (soporta `\n` y `\r\n`, sin incluir el salto final)
pub def str_lines(text: Str) -> Array[String]
  out = Array[String].new
  len = text.size.to_int
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw = if nl < 0 then rest else rest.slice(0, nl) end
    out.push!(raw.strip_suffix("\r").to_string)
    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

# Divide `text` en palabras separadas por cualquier espacio ASCII
pub def str_words(text: Str) -> Array[String]
  out = Array[String].new
  len = text.size.to_int
  i = 0
  while i < len
    while i < len && ascii_space?(text.byte_at(i))
      i += 1
    end
    break if i >= len
    start = i
    while i < len && !ascii_space?(text.byte_at(i))
      i += 1
    end
    out.push!(text.slice(start, i).to_string)
  end
  out
end

# Reemplaza todas las ocurrencias de `from` por `to` (1 StringBuf)
pub def str_replace(text: Str, from: Str, to: Str) -> String
  from_len = from.size.to_int
  return text.to_string if from_len == 0 || text.empty?
  len = text.size.to_int
  buf = StringBuf.with_capacity(text.size + 16)
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    idx = rest.index_of_str(from)
    if idx < 0
      buf << rest
      break
    end
    buf << rest.slice(0, idx)
    buf << to
    pos = pos + idx + from_len
  end
  buf.freeze
end

# Reemplaza solo la primera ocurrencia de `from` por `to`
pub def str_replace_first(text: Str, from: Str, to: Str) -> String
  from_len = from.size.to_int
  return text.to_string if from_len == 0 || text.empty?
  idx = text.index_of_str(from)
  return text.to_string if idx < 0
  len = text.size.to_int
  buf = StringBuf.with_capacity((len - from_len + to.size.to_int).to_u64)
  buf << text.slice(0, idx)
  buf << to
  buf << text.slice(idx + from_len, len)
  buf.freeze
end

def str_write_pad_bytes!(mut buf: StringBuf, count: Int64, pad: Str)
  return if count <= 0
  p = if pad.empty? then " " else pad end
  p_len = p.size.to_int
  written = 0
  while written < count
    rem = count - written
    if rem >= p_len
      buf << p
      written += p_len
    else
      buf << p.slice(0, rem)
      written += rem
    end
  end
end

# Alinea a la izquierda rellenando a la derecha hasta `width` bytes
pub def str_ljust(text: Str, width: Int64, pad: Str) -> String
  len = text.size.to_int
  return text.to_string if len >= width
  buf = StringBuf.with_capacity(width.to_u64)
  buf << text
  str_write_pad_bytes!(mut buf, width - len, pad)
  buf.freeze
end

# Alinea a la derecha rellenando a la izquierda hasta `width` bytes
pub def str_rjust(text: Str, width: Int64, pad: Str) -> String
  len = text.size.to_int
  return text.to_string if len >= width
  buf = StringBuf.with_capacity(width.to_u64)
  str_write_pad_bytes!(mut buf, width - len, pad)
  buf << text
  buf.freeze
end

# Centra el texto rellenando ambos lados hasta `width` bytes
pub def str_center(text: Str, width: Int64, pad: Str) -> String
  len = text.size.to_int
  return text.to_string if len >= width
  missing = width - len
  left_pad = missing / 2
  right_pad = missing - left_pad
  buf = StringBuf.with_capacity(width.to_u64)
  str_write_pad_bytes!(mut buf, left_pad, pad)
  buf << text
  str_write_pad_bytes!(mut buf, right_pad, pad)
  buf.freeze
end

# Elimina un salto de línea final (`\r\n`, `\n` o `\r`) — vista Str zero-copy
pub def str_chomp(text: Str) -> Str
  len = text.size.to_int
  return text if len == 0
  last = text.byte_at(len - 1)
  if last == 10_u8
    if len >= 2 && text.byte_at(len - 2) == 13_u8
      return text.slice(0, len - 2)
    end
    return text.slice(0, len - 1)
  elsif last == 13_u8
    return text.slice(0, len - 1)
  end
  text
end

# Elimina espacios ASCII al inicio — vista Str zero-copy
pub def str_lstrip(text: Str) -> Str
  len = text.size.to_int
  i = 0
  while i < len && ascii_space?(text.byte_at(i))
    i += 1
  end
  text.slice(i, len)
end

# Elimina espacios ASCII al final — vista Str zero-copy
pub def str_rstrip(text: Str) -> Str
  len = text.size.to_int
  j = len
  while j > 0 && ascii_space?(text.byte_at(j - 1))
    j -= 1
  end
  text.slice(0, j)
end

# Trunca `text` a `max_len` bytes añadiendo `ellipsis` si se excede
pub def str_truncate(text: Str, max_len: Int64, ellipsis: Str) -> String
  return "" if max_len <= 0
  len = text.size.to_int
  return text.to_string if len <= max_len
  el_len = ellipsis.size.to_int
  if max_len <= el_len
    return ellipsis.slice(0, max_len).to_string
  end
  keep = max_len - el_len
  buf = StringBuf.with_capacity(max_len.to_u64)
  buf << text.slice(0, keep)
  buf << ellipsis
  buf.freeze
end

# Devuelve la parte anterior a la última aparición de `sep` (zero-copy)
pub def str_before_last(text: Str, sep: Char) -> Str
  idx = text.rindex_of(sep)
  if idx < 0
    text
  else
    text.slice(0, idx)
  end
end

# Devuelve la parte posterior a la última aparición de `sep` (zero-copy)
pub def str_after_last(text: Str, sep: Char) -> Str
  idx = text.rindex_of(sep)
  if idx < 0
    ""
  else
    text.slice(idx + 1, text.size)
  end
end

# Invierte los bytes de `text`
pub def str_reverse(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(len.to_u64)
  i = len - 1
  while i >= 0
    buf.push_byte!(text.byte_at(i))
    i -= 1
  end
  buf.freeze
end

def str_case_convert(text: Str, sep_byte: UInt8) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity((len + 8).to_u64)
  i = 0
  prev_was_sep = true
  prev_was_lower_or_digit = false
  while i < len
    b = text.byte_at(i)
    if ascii_alnum?(b)
      is_up = ascii_upper?(b)
      if is_up && !prev_was_sep
        next_is_lower = (i + 1 < len) && ascii_lower?(text.byte_at(i + 1))
        if prev_was_lower_or_digit || next_is_lower
          buf.push_byte!(sep_byte)
        end
      end
      buf.push_byte!(ascii_to_lower(b))
      prev_was_sep = false
      prev_was_lower_or_digit = !is_up
    else
      if !prev_was_sep
        buf.push_byte!(sep_byte)
        prev_was_sep = true
      end
      prev_was_lower_or_digit = false
    end
    i += 1
  end
  res = buf.freeze
  # Quitar separador final si sobró
  rlen = res.size.to_int
  if rlen > 0 && res.byte_at(rlen - 1) == sep_byte
    return res.slice(0, rlen - 1).to_string
  end
  res
end

# Convierte a snake_case ("HelloWorld" -> "hello_world", "HTTPServer" -> "http_server")
pub def str_snake_case(text: Str) -> String
  str_case_convert(text, 95_u8)
end

# Convierte a kebab-case ("HelloWorld" -> "hello-world")
pub def str_kebab_case(text: Str) -> String
  str_case_convert(text, 45_u8)
end

# Convierte a camelCase ("hello_world-foo bar" -> "helloWorldFooBar")
pub def str_camel_case(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(len.to_u64)
  i = 0
  cap_next = false
  started = false
  while i < len
    b = text.byte_at(i)
    if ascii_alnum?(b)
      if !started
        buf.push_byte!(ascii_to_lower(b))
        started = true
        cap_next = false
      elsif cap_next
        buf.push_byte!(ascii_to_upper(b))
        cap_next = false
      else
        buf.push_byte!(ascii_to_lower(b))
      end
    else
      if started
        cap_next = true
      end
    end
    i += 1
  end
  buf.freeze
end

# Indenta cada línea no vacía de `text` con `spaces` espacios
pub def str_indent(text: Str, spaces: Int64) -> String
  return text.to_string if spaces <= 0 || text.empty?
  len = text.size.to_int
  buf = StringBuf.with_capacity((len + spaces * 4).to_u64)
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    line = if nl < 0 then rest else rest.slice(0, nl) end
    if !line.empty?
      s = 0
      while s < spaces
        buf.push_byte!(32_u8)
        s += 1
      end
      buf << line
    end
    if nl >= 0
      buf.push_byte!(10_u8)
      pos = pos + nl + 1
    else
      break
    end
  end
  buf.freeze
end

# Elimina la indentación común mínima de todas las líneas no vacías
pub def str_dedent(text: Str) -> String
  len = text.size.to_int
  return "" if len == 0

  # Pass 1: find minimum leading whitespace (' ' or '\t') across non-empty lines
  min_indent = -1
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    line = if nl < 0 then rest else rest.slice(0, nl) end
    llen = line.size.to_int
    j = 0
    while j < llen && (line.byte_at(j) == 32_u8 || line.byte_at(j) == 9_u8)
      j += 1
    end
    if j < llen
      if min_indent < 0 || j < min_indent
        min_indent = j
      end
    end
    if nl >= 0
      pos = pos + nl + 1
    else
      break
    end
  end

  return text.to_string if min_indent <= 0

  # Pass 2: strip `min_indent` leading whitespace bytes from each line
  buf = StringBuf.with_capacity(len.to_u64)
  pos = 0
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    line = if nl < 0 then rest else rest.slice(0, nl) end
    llen = line.size.to_int
    strip = 0
    while strip < min_indent && strip < llen && (line.byte_at(strip) == 32_u8 || line.byte_at(strip) == 9_u8)
      strip += 1
    end
    buf << line.slice(strip, llen)
    if nl >= 0
      buf.push_byte!(10_u8)
      pos = pos + nl + 1
    else
      break
    end
  end
  buf.freeze
end

# Convierte a PascalCase ("hello_world-foo bar" -> "HelloWorldFooBar")
pub def str_pascal_case(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(len.to_u64)
  i = 0
  cap_next = true
  while i < len
    b = text.byte_at(i)
    if ascii_alnum?(b)
      if cap_next
        buf.push_byte!(ascii_to_upper(b))
        cap_next = false
      else
        buf.push_byte!(ascii_to_lower(b))
      end
    else
      cap_next = true
    end
    i += 1
  end
  buf.freeze
end

# Convierte a Title Case ("hello world-from demantoid" -> "Hello World-From Demantoid")
pub def str_title_case(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(len.to_u64)
  i = 0
  cap_next = true
  while i < len
    b = text.byte_at(i)
    if ascii_alpha?(b)
      if cap_next
        buf.push_byte!(ascii_to_upper(b))
        cap_next = false
      else
        buf.push_byte!(ascii_to_lower(b))
      end
    else
      buf.push_byte!(b)
      cap_next = !ascii_digit?(b)
    end
    i += 1
  end
  buf.freeze
end

# Cuenta las ocurrencias no solapadas de `sub` en `text`
pub def str_count_substr(text: Str, sub: Str) -> Int64
  sub_len = sub.size.to_int
  len = text.size.to_int
  return 0 if sub_len == 0 || sub_len > len
  count = 0
  pos = 0
  while pos + sub_len <= len
    rest = text.slice(pos, len)
    idx = rest.index_of_str(sub)
    break if idx < 0
    count += 1
    pos = pos + idx + sub_len
  end
  count
end
