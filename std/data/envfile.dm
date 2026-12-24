# Demantoid Standard Library — `.env` & `.ini`/`.conf` File Parsers & Builder
# Zero symbol collision with `std.os`: uses `dotenv_*` and `ini_*` prefixes cleanly.

module StdDataEnvFile

import std.prelude
import std.error
import std.col.map
import std.os
import std.io.fs

# ============================================================
# Formally Verified Env/INI Key Identifier Classification
# ============================================================

pub verified total def env_key_start_byte?(b: Int64) -> res: Bool
  ensures (b < 65 || b > 122) ==> res == false

  (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 95
end

pub verified total def env_key_cont_byte?(b: Int64) -> res: Bool
  ensures (b < 45 || b > 122) ==> res == false

  (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 95 || b == 45 || b == 46
end

# ============================================================
# Internal Helpers
# ============================================================

def strip_comment(line: StrView) -> StrView
  len = line.size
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

def strip_dotenv_comment(line: StrView) -> StrView
  len = line.size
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

def unescape_dq(val: StrView) -> String
  return val.to_string if val.find_char('\\').none?
  len = val.size
  mut buf = String.with_capacity(len)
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
  buf
end

def unquote_value(val: StrView) -> String
  t = val.trim
  len = t.size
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

def clean_key(raw_key: StrView, allow_export: Bool) -> StrView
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

def str_array_contains?(arr: Array[String], needle: StrView) -> Bool
  i = 0
  n = arr.size.to_int
  while i < n
    return true if arr[i] == needle
    i += 1
  end
  false
end

def parse_i64_strict(s: StrView) -> Option[Int64]
  t = s.trim
  len = t.size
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
  limit: UInt64 = if neg then 9223372036854775808_u64 else 9223372036854775807_u64 end
  acc: UInt64 = 0_u64
  while i < len
    b = t.byte_at(i)
    return None if b < 48_u8 || b > 57_u8
    digit = (b - 48_u8).to_u64
    return None if acc > (limit - digit) / 10_u64
    acc = acc * 10_u64 + digit
    i += 1
  end
  if neg
    if acc == 9223372036854775808_u64
      Some(Int64::MIN)
    else
      Some(0 - acc.to_i64)
    end
  else
    Some(acc.to_i64)
  end
end

# Expands `${VAR}` and `${VAR:-default}` references against already-parsed `.env` entries
# and process environment variables (`os.env`). Depth-capped to prevent cycles.
def dotenv_expand(val: StrView, parsed: Map[String, String], depth: Int64) -> String
  return val.to_string if depth > 8 || val.find("${").none?
  len = val.size
  mut buf = String.with_capacity(len + 16)
  i = 0
  while i < len
    if val.byte_at(i) == 36_u8 && i + 1 < len && val.byte_at(i + 1) == 123_u8
      # Find matching closing `}` supporting nested braces inside default values
      j = i + 2
      brace_depth = 1
      while j < len && brace_depth > 0
        ch = val.byte_at(j)
        if ch == 123_u8
          brace_depth += 1
        elsif ch == 125_u8
          brace_depth -= 1
        end
        j += 1 if brace_depth > 0
      end
      if j < len && brace_depth == 0
        expr = val.slice(i + 2, j)
        def_opt = expr.find(":-")
        has_default = def_opt.some?
        var_name = if di = def_opt then expr.slice(0, di).trim else expr.trim end
        default_raw = if di = def_opt then expr.slice(di + 2, expr.size) else "" end

        resolved = String.new
        found = false
        if !var_name.empty?
          p_opt = parsed.get(var_name)
          if p_opt.some?
            pv = p_opt.unwrap
            if !pv.empty? || !has_default
              resolved = pv
              found = true
            end
          else
            e_opt = os.env(var_name)
            if e_opt.some?
              ev = e_opt.unwrap
              if !ev.empty? || !has_default
                resolved = ev
                found = true
              end
            end
          end
        end
        if found
          buf << dotenv_expand(resolved, parsed, depth + 1)
        elsif has_default
          buf << dotenv_expand(default_raw, parsed, depth + 1)
        end
        i = j + 1
        next
      end
    end
    buf.push_byte!(val.byte_at(i))
    i += 1
  end
  buf
end

def dotenv_parse_entries(
    text: StrView,
    mut out_map: Map[String, String],
    mut out_keys: Array[String],
    mut out_vals: Array[String]
  ) -> Result[Unit, ParseError]
  pos = 0
  len = text.size

  while pos < len
    line_off = pos
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = (if p = nl then rest.slice(0, p) else rest end).strip_suffix("\r")
    trimmed = raw_line.trim

    if !trimmed.empty? && !trimmed.starts_with?("#")
      line = strip_dotenv_comment(raw_line)
      if !line.empty?
        eq = line.find_char('=').unwrap_or(-1)
        if eq <= 0
          return Err(ParseError.at_src(text, line_off, "expected KEY=VALUE in .env file"))
        end
        k = clean_key(line.slice(0, eq), true)
        if k.empty?
          return Err(ParseError.at_src(text, line_off, "empty key in .env assignment"))
        end
        v_raw = line.slice(eq + 1, line.size).trim
        vlen = v_raw.size
        val = if vlen > 0 && v_raw.byte_at(0) == 34_u8
          if vlen < 2 || v_raw.byte_at(vlen - 1) != 34_u8
            return Err(ParseError.at_src(text, line_off + eq + 1, "unclosed double-quoted value in .env"))
          end
          unesc = unescape_dq(v_raw.slice(1, vlen - 1))
          dotenv_expand(unesc, out_map, 0)
        elsif vlen > 0 && v_raw.byte_at(0) == 39_u8
          if vlen < 2 || v_raw.byte_at(vlen - 1) != 39_u8
            return Err(ParseError.at_src(text, line_off + eq + 1, "unclosed single-quoted value in .env"))
          end
          # Single-quoted strings are literal (no interpolation)
          v_raw.slice(1, vlen - 1).to_string
        else
          dotenv_expand(v_raw, out_map, 0)
        end
        k_str = k.to_string
        out_map.set!(k_str.clone, val.clone)
        out_keys.push!(k_str)
        out_vals.push!(val)
      end
    end

    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end

  Ok(Unit)
end

# ============================================================
# 1. `.env` File Parser, Loader & Direct Lookups
# ============================================================

pub def dotenv_parse(text: StrView) -> Result[Map[String, String], ParseError]
  out = Map[String, String].new
  keys = Array[String].new
  vals = Array[String].new
  try dotenv_parse_entries(text, mut out, mut keys, mut vals)
  Ok(out)
end

def dotenv_load_impl!(text: StrView, override_existing: Bool) -> Result[Int64, IoError]
  out = Map[String, String].new
  keys = Array[String].new
  vals = Array[String].new
  pr = dotenv_parse_entries(text, mut out, mut keys, mut vals)
  if pr.err?
    return Err(IoError.invalid(pr.unwrap_err.message))
  end
  loaded: Int64 = 0
  n = keys.size.to_int
  i = 0
  while i < n
    k = keys[i]
    v = vals[i]
    if override_existing || !os.env_has?(k)
      try os.set_env!(k, v)
      loaded += 1
    end
    i += 1
  end
  Ok(loaded)
end

# Loads `.env` key-value pairs into the process environment without overwriting existing variables.
pub def dotenv_load!(text: StrView) -> Result[Int64, IoError]
  dotenv_load_impl!(text, false)
end

# Loads `.env` key-value pairs into the process environment, overwriting existing variables.
pub def dotenv_load_override!(text: StrView) -> Result[Int64, IoError]
  dotenv_load_impl!(text, true)
end

# Reads a `.env` file from disk and loads its variables without overwriting existing ones.
pub def dotenv_load_file!(path: StrView) -> Result[Int64, IoError]
  content = try fs.read_string(path)
  dotenv_load!(content)
end

# Reads a `.env` file from disk and loads its variables, overwriting existing ones.
pub def dotenv_load_file_override!(path: StrView) -> Result[Int64, IoError]
  content = try fs.read_string(path)
  dotenv_load_override!(content)
end

pub def dotenv_has?(text: StrView, key: StrView) -> Bool
  pos = 0
  len = text.size
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = (if p = nl then rest.slice(0, p) else rest end).strip_suffix("\r")
    line = strip_dotenv_comment(raw_line)
    if !line.empty?
      if eq = line.find_char('=')
        if eq > 0
          k = clean_key(line.slice(0, eq), true)
          return true if k == key
        end
      end
    end
    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  false
end

pub def dotenv_get(text: StrView, key: StrView) -> Option[String]
  found = false
  result = String.new
  pos = 0
  len = text.size
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = (if p = nl then rest.slice(0, p) else rest end).strip_suffix("\r")
    line = strip_dotenv_comment(raw_line)
    if !line.empty?
      if eq = line.find_char('=')
        if eq > 0
          k = clean_key(line.slice(0, eq), true)
          if k == key
            result = unquote_value(line.slice(eq + 1, line.size))
            found = true
          end
        end
      end
    end
    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  if found then Some(result) else None end
end

pub def dotenv_get_i64(text: StrView, key: StrView) -> Option[Int64]
  opt = dotenv_get(text, key)
  if opt.some?
    v = opt.unwrap
    parse_i64_strict(v)
  else
    None
  end
end

pub def dotenv_get_bool?(text: StrView, key: StrView) -> Bool
  opt = dotenv_get(text, key)
  if opt.some?
    v = opt.unwrap
    v.casecmp?("true") || v.casecmp?("yes") || v == "1" || v.casecmp?("on")
  else
    false
  end
end

# ============================================================
# 2. `.ini` / `.conf` Queries & Builder
# ============================================================

pub def ini_has?(text: StrView, section: StrView, key: StrView) -> Bool
  cur_sec = ""
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size - 1).trim
      elsif cur_sec == section
        if eq = line.find_char('=')
          if eq > 0
            k = clean_key(line.slice(0, eq), cur_sec.empty?)
            return true if k == key
          end
        end
      end
    end

    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  false
end

pub def ini_get(text: StrView, section: StrView, key: StrView) -> Option[String]
  cur_sec = ""
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size - 1).trim
      elsif cur_sec == section
        if eq = line.find_char('=')
          if eq > 0
            k = clean_key(line.slice(0, eq), cur_sec.empty?)
            if k == key
              return Some(unquote_value(line.slice(eq + 1, line.size)))
            end
          end
        end
      end
    end

    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  None
end

pub def ini_get_unescaped(text: StrView, section: StrView, key: StrView) -> Option[String]
  opt = ini_get(text, section, key)
  if opt.some?
    raw = opt.unwrap
    Some(unescape_dq(raw))
  else
    None
  end
end

def interpolate_depth(text: StrView, section: StrView, val: StrView, depth: Int64) -> String
  return val.to_string if depth > 8 || val.find("${").none?
  len = val.size
  mut buf = String.with_capacity(len + 16)
  i = 0
  while i < len
    if val.byte_at(i) == 36_u8 && i + 1 < len && val.byte_at(i + 1) == 123_u8
      if close = val.slice(i + 2, len).find_char('}')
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
              String.new
            end
          else
            String.new
          end
          buf << interpolate_depth(text, section, resolved, depth + 1)
          i = i + 2 + close + 1
          next
        end
      end
    end
    buf.push_byte!(val.byte_at(i))
    i += 1
  end
  buf
end

pub def ini_get_interpolated(text: StrView, section: StrView, key: StrView) -> Option[String]
  opt = ini_get_unescaped(text, section, key)
  if opt.some?
    unesc = opt.unwrap
    Some(interpolate_depth(text, section, unesc, 0))
  else
    None
  end
end

pub def ini_get_i64(text: StrView, section: StrView, key: StrView) -> Option[Int64]
  opt = ini_get(text, section, key)
  if opt.some?
    v = opt.unwrap
    parse_i64_strict(v)
  else
    None
  end
end

pub def ini_get_bool?(text: StrView, section: StrView, key: StrView) -> Bool
  opt = ini_get(text, section, key)
  if opt.some?
    v = opt.unwrap
    v.casecmp?("true") || v.casecmp?("yes") || v == "1" || v.casecmp?("on")
  else
    false
  end
end

pub def ini_sections(text: StrView) -> Array[String]
  out = Array[String].new
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if line.starts_with?("[") && line.ends_with?("]") && line.size >= 2
      sec = line.slice(1, line.size - 1).trim
      if !sec.empty? && !str_array_contains?(out, sec)
        out.push!(sec.to_string)
      end
    end

    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  out
end

pub def ini_keys(text: StrView, section: StrView) -> Array[String]
  out = Array[String].new
  cur_sec = ""
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]")
        cur_sec = line.slice(1, line.size - 1).trim
      elsif cur_sec == section
        if eq = line.find_char('=')
          if eq > 0
            k = clean_key(line.slice(0, eq), cur_sec.empty?)
            if !k.empty? && !str_array_contains?(out, k)
              out.push!(k.to_string)
            end
          end
        end
      end
    end

    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  out
end

pub struct IniBuilder
  buf: String
end

impl IniBuilder
  pub def new -> IniBuilder
    IniBuilder.new(buf: String.with_capacity(128))
  end

  pub def section!(name: StrView)
    @buf << "[#{name}]\n"
  end

  pub def set!(key: StrView, val: StrView)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_i64!(key: StrView, val: Int64)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_bool!(key: StrView, val: Bool)
    @buf << "#{key} = #{val}\n"
  end

  pub def comment!(text: StrView)
    @buf << "# #{text}\n"
  end

  pub def build! -> String
    @buf.clone
  end
end
