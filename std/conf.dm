# Demantoid Standard Library — CONF / INI / ENV (Configuración limpia al estilo Ruby)
# Soporta archivos `.conf`, `.ini` y `.env`:
# - Secciones `[database]`, `[server]` (o `""` para claves globales top-level)
# - Prefijo opcional `export ` en `.env`
# - Comentarios `#` y `;` (línea completa o inline fuera de comillas)
# - Valores entrecomillados `"..."` o `'...'` y sin comillas

module StdConf

def conf_strip_comment(line: Str) -> Str
  len = line.size.to_int
  in_dq = false
  in_sq = false
  i = 0
  while i < len
    b = line.byte_at(i)
    if b == 34_u8 && !in_sq
      in_dq = !in_dq
    elsif b == 39_u8 && !in_dq
      in_sq = !in_sq
    elsif !in_dq && !in_sq && (b == 35_u8 || b == 59_u8)
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def conf_unquote(val: Str) -> Str
  t = val.trim
  len = t.size.to_int
  if len >= 2
    first = t.byte_at(0)
    last = t.byte_at(len - 1)
    if (first == 34_u8 && last == 34_u8) || (first == 39_u8 && last == 39_u8)
      return t.slice(1, len - 1)
    end
  end
  t
end

def conf_clean_key(raw_key: Str, in_root: Bool) -> Str
  k = raw_key.trim
  if in_root
    if k.starts_with?("export ")
      return k.strip_prefix("export ").trim
    elsif k.starts_with?("export\t")
      return k.strip_prefix("export\t").trim
    end
  end
  k
end

def conf_str_array_contains?(arr: Array[String], needle: Str) -> Bool
  i = 0
  n = arr.size.to_int
  while i < n
    return true if arr[i] == needle
    i += 1
  end
  false
end

# Obtiene una clave dentro de `section` (usa `""` para claves globales / `.env`)
pub def conf_get(text: Str, section: Str, key: Str) -> Str
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = conf_strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = conf_clean_key(line.slice(0, eq), cur_sec.empty?)
          if k == key
            v = line.slice(eq + 1, line.size)
            return conf_unquote(v)
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

# Comprueba presencia real de la clave (incluso si su valor es `""`)
pub def conf_has?(text: Str, section: Str, key: Str) -> Bool
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = conf_strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = conf_clean_key(line.slice(0, eq), cur_sec.empty?)
          return true if k == key
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  false
end

pub def conf_get_or(text: Str, section: Str, key: Str, fallback: Str) -> Str
  if !conf_has?(text, section, key)
    return fallback
  end
  v = conf_get(text, section, key)
  if v.empty? then fallback else v end
end

pub def conf_get_i64(text: Str, section: Str, key: Str, fallback: Int64) -> Int64
  v = conf_get(text, section, key)
  if v.empty? then fallback else v.to_i64 end
end

pub def conf_get_bool?(text: Str, section: Str, key: Str) -> Bool
  v = conf_get(text, section, key)
  v.casecmp?("true") || v.casecmp?("yes") || v == "1" || v.casecmp?("on")
end

pub def conf_sections(text: Str) -> Array[String]
  out = Array[String].new
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = conf_strip_comment(raw_line.strip_suffix("\r"))

    if line.starts_with?("[") && line.ends_with?("]") && line.size.to_int >= 2
      sec = line.slice(1, line.size.to_int - 1).trim
      if !sec.empty? && !conf_str_array_contains?(out, sec)
        out.push!(sec.to_string)
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

pub def conf_keys(text: Str, section: Str) -> Array[String]
  out = Array[String].new
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = conf_strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = conf_clean_key(line.slice(0, eq), cur_sec.empty?)
          if !k.empty? && !conf_str_array_contains?(out, k)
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

# Helpers directos para archivos `.env` (claves top-level sin sección)
pub def env_get(text: Str, key: Str) -> Str
  conf_get(text, "", key)
end

pub def env_get_or(text: Str, key: Str, fallback: Str) -> Str
  conf_get_or(text, "", key, fallback)
end

pub def env_get_i64(text: Str, key: Str, fallback: Int64) -> Int64
  conf_get_i64(text, "", key, fallback)
end

pub def env_get_bool?(text: Str, key: Str) -> Bool
  conf_get_bool?(text, "", key)
end

# Builder ergonómico para generar archivos `.conf` / `.ini`
pub struct ConfBuilder
  buf: StringBuf
end

impl ConfBuilder
  pub def new -> ConfBuilder
    ConfBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def section!(name: Str)
    @buf << "[#{name}]\n"
  end

  pub def set!(key: Str, val: Str)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_i64!(key: Str, val: Int64)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_bool!(key: Str, val: Bool)
    @buf << "#{key} = #{val}\n"
  end

  pub def comment!(text: Str)
    @buf << "# #{text}\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
