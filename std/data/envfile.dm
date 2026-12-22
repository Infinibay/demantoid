# Demantoid Standard Library — `.env` & `.ini`/`.conf` File Parsers & Builder
# Zero symbol collision with `std.os`: uses `dotenv_*` and `ini_*` prefixes cleanly.

module StdDataEnvFile

import std.prelude
import std.error
import std.col.map

# ============================================================
# Internal Helpers
# ============================================================

def strip_comment(line: Str) -> Str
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
    elsif !in_dq && !in_sq && (b == 35_u8 || b == 59_u8)
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def strip_dotenv_comment(line: Str) -> Str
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
    elsif !in_dq && !in_sq && b == 35_u8
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def unescape_dq(val: Str) -> String
  return val.to_string if val.index_of('\\') < 0
  len = val.size.to_int
  buf = StringBuf.with_capacity(len.to_size)
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == 92_u8 && i + 1 < len
      nxt = val.byte_at(i + 1)
      if nxt == 34_u8
        buf.push_byte!(34_u8)
      elsif nxt == 92_u8
        buf.push_byte!(92_u8)
      elsif nxt == 110_u8
        buf.push_byte!(10_u8)
      elsif nxt == 114_u8
        buf.push_byte!(13_u8)
      elsif nxt == 116_u8
        buf.push_byte!(9_u8)
      else
        buf.push_byte!(nxt)
      end
      i += 2
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf.freeze
end

def unquote_value(val: Str) -> String
  t = val.trim
  len = t.size.to_int
  if len >= 2
    first = t.byte_at(0)
    last = t.byte_at(len - 1)
    if first == 34_u8 && last == 34_u8
      return unescape_dq(t.slice(1, len - 1))
    elsif first == 39_u8 && last == 39_u8
      return t.slice(1, len - 1).to_string
    end
  end
  t.to_string
end

def clean_key(raw_key: Str, allow_export: Bool) -> Str
  k = raw_key.trim
  if allow_export
    if k.starts_with?("export ")
      return k.strip_prefix("export ").trim
    elsif k.starts_with?("export\t")
      return k.strip_prefix("export\t").trim
    end
  end
  k
end

def str_array_contains?(arr: Array[String], needle: Str) -> Bool
  i = 0
  n = arr.size.to_int
  while i < n
    return true if arr[i] == needle
    i += 1
  end
  false
end

def parse_i64_strict(s: Str) -> Option[Int64]
  t = s.trim
  len = t.size.to_int
  return None if len == 0
  neg = false
  i = 0
  if t.byte_at(0) == 45_u8
    neg = true
    i = 1
  elsif t.byte_at(0) == 43_u8
    i = 1
  end
  return None if i >= len
  if neg && t == "-9223372036854775808"
    return Some(Int64::MIN)
  end
  acc = 0
  while i < len
    b = t.byte_at(i)
    return None if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  Some(if neg then -acc else acc end)
end

# ============================================================
# 1. `.env` File Parser & Direct Lookups
# ============================================================

pub def dotenv_parse(text: Str) -> Result[Map[String, String], ParseError]
  out = Map[String, String].new
  pos = 0
  len = text.size.to_int

  while pos < len
    line_off = pos
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    trimmed = raw_line.trim

    if !trimmed.empty? && !trimmed.starts_with?("#")
      line = strip_dotenv_comment(raw_line)
      if !line.empty?
        eq = line.index_of('=')
        if eq <= 0
          return Err(ParseError.at_src(text, line_off, "expected KEY=VALUE in .env file"))
        end
        k = clean_key(line.slice(0, eq), true)
        if k.empty?
          return Err(ParseError.at_src(text, line_off, "empty key in .env assignment"))
        end
        v_raw = line.slice(eq + 1, line.size).trim
        vlen = v_raw.size.to_int
        if vlen > 0 && v_raw.byte_at(0) == 34_u8
          if vlen < 2 || v_raw.byte_at(vlen - 1) != 34_u8
            return Err(ParseError.at_src(text, line_off + eq + 1, "unclosed double-quoted value in .env"))
          end
          out.set!(k.to_string, unescape_dq(v_raw.slice(1, vlen - 1)))
        elsif vlen > 0 && v_raw.byte_at(0) == 39_u8
          if vlen < 2 || v_raw.byte_at(vlen - 1) != 39_u8
            return Err(ParseError.at_src(text, line_off + eq + 1, "unclosed single-quoted value in .env"))
          end
          out.set!(k.to_string, v_raw.slice(1, vlen - 1).to_string)
        else
          out.set!(k.to_string, v_raw.to_string)
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end

  Ok(out)
end

pub def dotenv_has?(text: Str, key: Str) -> Bool
  pos = 0
  len = text.size.to_int
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    line = strip_dotenv_comment(raw_line)
    if !line.empty?
      eq = line.index_of('=')
      if eq > 0
        k = clean_key(line.slice(0, eq), true)
        return true if k == key
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  false
end

pub def dotenv_get(text: Str, key: Str) -> Option[String]
  found = false
  result = ""
  pos = 0
  len = text.size.to_int
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    line = strip_dotenv_comment(raw_line)
    if !line.empty?
      eq = line.index_of('=')
      if eq > 0
        k = clean_key(line.slice(0, eq), true)
        if k == key
          result = unquote_value(line.slice(eq + 1, line.size))
          found = true
        end
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  if found then Some(result) else None end
end

pub def dotenv_get_i64(text: Str, key: Str) -> Option[Int64]
  opt = dotenv_get(text, key)
  if opt.some?
    v = opt.unwrap
    parse_i64_strict(v.as_str)
  else
    None
  end
end

pub def dotenv_get_bool?(text: Str, key: Str) -> Bool
  opt = dotenv_get(text, key)
  if opt.some?
    v = opt.unwrap
    vs = v.as_str
    vs.casecmp?("true") || vs.casecmp?("yes") || vs == "1" || vs.casecmp?("on")
  else
    false
  end
end

# ============================================================
# 2. `.ini` / `.conf` Queries & Builder
# ============================================================

pub def ini_has?(text: Str, section: Str, key: Str) -> Bool
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = clean_key(line.slice(0, eq), cur_sec.empty?)
          return true if k == key
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  false
end

pub def ini_get(text: Str, section: Str, key: Str) -> Option[String]
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = clean_key(line.slice(0, eq), cur_sec.empty?)
          if k == key
            return Some(unquote_value(line.slice(eq + 1, line.size)))
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  None
end

pub def ini_get_unescaped(text: Str, section: Str, key: Str) -> Option[String]
  opt = ini_get(text, section, key)
  if opt.some?
    raw = opt.unwrap
    Some(unescape_dq(raw.as_str))
  else
    None
  end
end

def interpolate_depth(text: Str, section: Str, val: Str, depth: Int64) -> String
  return val.to_string if depth > 8 || val.index_of_str("${") < 0
  len = val.size.to_int
  buf = StringBuf.with_capacity((len + 16).to_size)
  i = 0
  while i < len
    if val.byte_at(i) == 36_u8 && i + 1 < len && val.byte_at(i + 1) == 123_u8
      close = val.slice(i + 2, len).index_of('}')
      if close > 0
        var_name = val.slice(i + 2, i + 2 + close).trim
        o1 = ini_get_unescaped(text, section, var_name)
        resolved = if o1.some?
          o1.unwrap
        elsif !section.empty?
          o2 = ini_get_unescaped(text, "", var_name)
          if o2.some?
            o2.unwrap
          else
            "".to_string
          end
        else
          "".to_string
        end
        buf << interpolate_depth(text, section, resolved.as_str, depth + 1)
        i = i + 2 + close + 1
        next
      end
    end
    buf.push_byte!(val.byte_at(i))
    i += 1
  end
  buf.freeze
end

pub def ini_get_interpolated(text: Str, section: Str, key: Str) -> Option[String]
  opt = ini_get_unescaped(text, section, key)
  if opt.some?
    unesc = opt.unwrap
    Some(interpolate_depth(text, section, unesc.as_str, 0))
  else
    None
  end
end

pub def ini_get_i64(text: Str, section: Str, key: Str) -> Option[Int64]
  opt = ini_get(text, section, key)
  if opt.some?
    v = opt.unwrap
    parse_i64_strict(v.as_str)
  else
    None
  end
end

pub def ini_get_bool?(text: Str, section: Str, key: Str) -> Bool
  opt = ini_get(text, section, key)
  if opt.some?
    v = opt.unwrap
    vs = v.as_str
    vs.casecmp?("true") || vs.casecmp?("yes") || vs == "1" || vs.casecmp?("on")
  else
    false
  end
end

pub def ini_sections(text: Str) -> Array[String]
  out = Array[String].new
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if line.starts_with?("[") && line.ends_with?("]") && line.size.to_int >= 2
      sec = line.slice(1, line.size.to_int - 1).trim
      if !sec.empty? && !str_array_contains?(out, sec)
        out.push!(sec.to_string)
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

pub def ini_keys(text: Str, section: Str) -> Array[String]
  out = Array[String].new
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size.to_int - 1).trim
      elsif cur_sec == section
        eq = line.index_of('=')
        if eq > 0
          k = clean_key(line.slice(0, eq), cur_sec.empty?)
          if !k.empty? && !str_array_contains?(out, k)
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

pub struct IniBuilder
  buf: StringBuf
end

impl IniBuilder
  pub def new -> IniBuilder
    IniBuilder.new(buf: StringBuf.with_capacity(128))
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
