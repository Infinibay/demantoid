# Demantoid Standard Library — TOML (Parser to ValueArena, Stringifier, Direct Queries & Builder)

module StdDataToml

import std.prelude
import std.error
import std.data.value

# ============================================================
# Formally Verified TOML Key & Depth Bound Kernels
# ============================================================

pub verified total def toml_bare_key_byte?(b: Int64) -> res: Bool
  ensures (b < 45 || b > 122) ==> res == false

  (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 45 || b == 95
end

pub verified total def toml_depth_allowed?(depth: Int64, max_depth: Int64) -> res: Bool
  requires depth >= 0 && max_depth > 0
  ensures  res == (depth < max_depth)

  depth < max_depth
end

# ============================================================
# Internal Scanning & Value Helpers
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
    elsif b == 35_u8 && !in_dq && !in_sq
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def strip_underscores(raw: StrView) -> String
  return raw.to_string if raw.find_char('_').none?
  len = raw.size
  mut buf = String.with_capacity(len)
  i = 0
  while i < len
    b = raw.byte_at(i)
    if b != 95_u8
      buf.push_byte!(b)
    end
    i += 1
  end
  buf
end

def hex_val(b: UInt8) -> Int64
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

def parse_int_strict(raw: StrView) -> Option[Int64]
  clean = strip_underscores(raw.trim)
  len = clean.size
  return None if len == 0

  neg = false
  pos = 0
  if clean.byte_at(0) == 45_u8
    neg = true
    pos = 1
  elsif clean.byte_at(0) == 43_u8
    pos = 1
  end
  return None if pos >= len

  if pos + 2 <= len && clean.byte_at(pos) == 48_u8
    p = clean.byte_at(pos + 1)
    if p == 120_u8 || p == 88_u8
      i = pos + 2
      return None if i >= len
      acc = 0
      while i < len
        d = hex_val(clean.byte_at(i))
        return None if d < 0
        acc = acc * 16 + d
        i += 1
      end
      return Some(if neg then -acc else acc end)
    elsif p == 111_u8 || p == 79_u8
      i = pos + 2
      return None if i >= len
      acc = 0
      while i < len
        b = clean.byte_at(i)
        return None if b < 48_u8 || b > 55_u8
        acc = acc * 8 + (b - 48_u8).to_i64
        i += 1
      end
      return Some(if neg then -acc else acc end)
    elsif p == 98_u8 || p == 66_u8
      i = pos + 2
      return None if i >= len
      acc = 0
      while i < len
        b = clean.byte_at(i)
        return None if b != 48_u8 && b != 49_u8
        acc = acc * 2 + (b - 48_u8).to_i64
        i += 1
      end
      return Some(if neg then -acc else acc end)
    end
  end

  if neg && clean == "-9223372036854775808"
    return Some(Int64::MIN)
  end

  i = pos
  acc = 0
  while i < len
    b = clean.byte_at(i)
    return None if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  Some(if neg then -acc else acc end)
end

def parse_float_strict(raw: StrView) -> Option[Float64]
  clean = strip_underscores(raw.trim)
  len = clean.size
  return None if len == 0
  i = 0
  if clean.byte_at(0) == 45_u8 || clean.byte_at(0) == 43_u8
    i = 1
  end
  return None if i >= len
  saw_digit = false
  saw_dot_or_exp = false
  while i < len
    b = clean.byte_at(i)
    if b >= 48_u8 && b <= 57_u8
      saw_digit = true
      i += 1
    elsif b == 46_u8
      return None if saw_dot_or_exp || !saw_digit
      saw_dot_or_exp = true
      i += 1
      return None if i >= len || clean.byte_at(i) < 48_u8 || clean.byte_at(i) > 57_u8
    elsif b == 101_u8 || b == 69_u8
      return None if !saw_digit
      saw_dot_or_exp = true
      i += 1
      if i < len && (clean.byte_at(i) == 43_u8 || clean.byte_at(i) == 45_u8)
        i += 1
      end
      return None if i >= len || clean.byte_at(i) < 48_u8 || clean.byte_at(i) > 57_u8
      while i < len
        eb = clean.byte_at(i)
        return None if eb < 48_u8 || eb > 57_u8
        i += 1
      end
      break
    else
      return None
    end
  end
  return None if !saw_digit || !saw_dot_or_exp
  Some(clean.to_f64)
end

def unescape_basic_inner(inner: StrView) -> String
  ilen = inner.size
  mut buf = String.with_capacity(ilen)
  i = 0
  while i < ilen
    b = inner.byte_at(i)
    if b == 92_u8 && i + 1 < ilen
      nxt = inner.byte_at(i + 1)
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
      elsif nxt == 117_u8 && i + 5 < ilen
        h0 = hex_val(inner.byte_at(i + 2))
        h1 = hex_val(inner.byte_at(i + 3))
        h2 = hex_val(inner.byte_at(i + 4))
        h3 = hex_val(inner.byte_at(i + 5))
        if h0 >= 0 && h1 >= 0 && h2 >= 0 && h3 >= 0
          cp = (h0 * 4096) + (h1 * 256) + (h2 * 16) + h3
          if cp >= 55296 && cp <= 57343
            # Reject lone UTF-16 surrogates (invalid in UTF-8/TOML) with U+FFFD
            buf.push_byte!(239_u8)
            buf.push_byte!(191_u8)
            buf.push_byte!(189_u8)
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

def unquote(raw: StrView) -> String
  t = raw.trim
  len = t.size
  return t.to_string if len < 2
  if len >= 6 && t.starts_with?("'''") && t.ends_with?("'''")
    inner = t.slice(3, len - 3)
    if inner.starts_with?("\r\n")
      return inner.slice(2, inner.size).to_string
    elsif inner.starts_with?("\n")
      return inner.slice(1, inner.size).to_string
    end
    return inner.to_string
  end
  if len >= 6 && t.starts_with?("\"\"\"") && t.ends_with?("\"\"\"")
    inner = t.slice(3, len - 3)
    if inner.starts_with?("\r\n")
      inner = inner.slice(2, inner.size)
    elsif inner.starts_with?("\n")
      inner = inner.slice(1, inner.size)
    end
    return unescape_basic_inner(inner)
  end
  first = t.byte_at(0)
  last = t.byte_at(len - 1)
  if first == 39_u8 && last == 39_u8
    return t.slice(1, len - 1).to_string
  end
  if first == 34_u8 && last == 34_u8
    return unescape_basic_inner(t.slice(1, len - 1))
  end
  t.to_string
end

def write_escaped!(mut buf: String, val: StrView)
  len = val.size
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
    elsif b == 8_u8
      buf << "\\b"
    elsif b == 12_u8
      buf << "\\f"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
end

def is_bare_key_char?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8 || b == 45_u8
end

def is_bare_key?(k: StrView) -> Bool
  len = k.size
  return false if len == 0
  i = 0
  while i < len
    return false if !is_bare_key_char?(k.byte_at(i))
    i += 1
  end
  true
end

def write_toml_key!(mut buf: String, k: StrView)
  if is_bare_key?(k)
    buf << k
  else
    buf.push_byte!(34_u8)
    write_escaped!(mut buf, k)
    buf.push_byte!(34_u8)
  end
end

def join_path(prefix: StrView, suffix: StrView) -> String
  if prefix.empty?
    suffix.to_string
  elsif suffix.empty?
    prefix.to_string
  else
    mut buf = String.with_capacity(prefix.size + suffix.size + 1)
    buf << prefix
    buf.push_byte!(46_u8)
    buf << suffix
    buf
  end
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

# Splits a TOML dotted key path like `a."b.c".d` into unquoted segments
def split_key_path(raw_key: StrView, src: StrView, offset: Int64) -> Result[Array[String], ParseError]
  out = Array[String].new
  t = raw_key.trim
  len = t.size
  return Err(ParseError.at_src(src, offset, "empty TOML key")) if len == 0
  i = 0
  while i < len
    while i < len && (t.byte_at(i) == 32_u8 || t.byte_at(i) == 9_u8)
      i += 1
    end
    return Err(ParseError.at_src(src, offset, "empty TOML key segment")) if i >= len
    b = t.byte_at(i)
    if b == 34_u8
      j = i + 1
      closed = false
      while j < len
        cb = t.byte_at(j)
        if cb == 92_u8 && j + 1 < len
          j += 2
        elsif cb == 34_u8
          closed = true
          break
        else
          j += 1
        end
      end
      return Err(ParseError.at_src(src, offset, "unclosed quoted TOML key")) if !closed
      out.push!(unescape_basic_inner(t.slice(i + 1, j)))
      i = j + 1
    elsif b == 39_u8
      j = i + 1
      closed = false
      while j < len
        if t.byte_at(j) == 39_u8
          closed = true
          break
        end
        j += 1
      end
      return Err(ParseError.at_src(src, offset, "unclosed literal TOML key")) if !closed
      out.push!(t.slice(i + 1, j).to_string)
      i = j + 1
    else
      start = i
      while i < len && is_bare_key_char?(t.byte_at(i))
        i += 1
      end
      return Err(ParseError.at_src(src, offset, "invalid character in TOML key")) if i == start
      out.push!(t.slice(start, i).to_string)
    end
    while i < len && (t.byte_at(i) == 32_u8 || t.byte_at(i) == 9_u8)
      i += 1
    end
    if i < len
      return Err(ParseError.at_src(src, offset, "expected '.' in dotted TOML key")) if t.byte_at(i) != 46_u8
      i += 1
      return Err(ParseError.at_src(src, offset, "trailing '.' in TOML key")) if i >= len
    end
  end
  Ok(out)
end

# Finds the '=' separating key and value outside quotes
def find_key_eq(line: StrView) -> Int64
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
    elsif b == 61_u8 && !in_dq && !in_sq
      return i
    end
    i += 1
  end
  -1
end

# ============================================================
# Full TOML Parser -> ValueArena
# ============================================================

def ensure_object_path!(mut arena: ValueArena, start_obj: Int64, segs: Array[String], count: Int64, src: StrView, offset: Int64) -> Result[Int64, ParseError]
  cur = start_obj
  i = 0
  while i < count
    seg = segs[i]
    if existing = arena.object_get(cur, seg)
      match arena.kind(existing)
        when ValueKind::Object
          cur = existing
        when ValueKind::Array
          alen = arena.array_len(existing)
          return Err(ParseError.at_src(src, offset, "cannot navigate through empty array '#{seg}'")) if alen == 0
          if last_id = arena.array_at(existing, alen - 1)
            match arena.kind(last_id)
              when ValueKind::Object
                cur = last_id
              when _
                return Err(ParseError.at_src(src, offset, "key '#{seg}' is not a table"))
            end
          else
            return Err(ParseError.at_src(src, offset, "key '#{seg}' is not a table"))
          end
        when _
          return Err(ParseError.at_src(src, offset, "cannot redefine non-table key '#{seg}' as table"))
      end
    else
      sub = arena.add_object!
      arena.object_set!(cur, seg, sub)
      cur = sub
    end
    i += 1
  end
  Ok(cur)
end

def parse_toml_value!(mut arena: ValueArena, raw_val: StrView, src: StrView, offset: Int64, depth: Int64) -> Result[Int64, ParseError]
  return Err(ParseError.at_src(src, offset, "TOML nesting depth exceeds 64")) if depth > 64
  v = raw_val.trim
  len = v.size
  return Err(ParseError.at_src(src, offset, "missing TOML value")) if len == 0

  b0 = v.byte_at(0)
  if v.starts_with?("\"\"\"")
    return Err(ParseError.at_src(src, offset, "unclosed multiline basic string")) if len < 6 || !v.ends_with?("\"\"\"")
    return Ok(arena.add_str!(unquote(v)))
  elsif v.starts_with?("'''")
    return Err(ParseError.at_src(src, offset, "unclosed multiline literal string")) if len < 6 || !v.ends_with?("'''")
    return Ok(arena.add_str!(unquote(v)))
  elsif b0 == 34_u8
    return Err(ParseError.at_src(src, offset, "unclosed TOML basic string")) if len < 2 || v.byte_at(len - 1) != 34_u8
    return Ok(arena.add_str!(unquote(v)))
  elsif b0 == 39_u8
    return Err(ParseError.at_src(src, offset, "unclosed TOML literal string")) if len < 2 || v.byte_at(len - 1) != 39_u8
    return Ok(arena.add_str!(unquote(v)))
  elsif b0 == 91_u8
    return Err(ParseError.at_src(src, offset, "unclosed TOML array")) if v.byte_at(len - 1) != 93_u8
    arr_id = arena.add_array!
    inner = v.slice(1, len - 1).trim
    return Ok(arr_id) if inner.empty?
    ilen = inner.size
    i = 0
    item_start = 0
    in_dq = false
    in_sq = false
    nest = 0
    while i <= ilen
      at_end = i == ilen
      is_sep = !at_end && !in_dq && !in_sq && nest == 0 && inner.byte_at(i) == 44_u8
      if at_end || is_sep
        item_s = strip_comment(inner.slice(item_start, i)).trim
        if !item_s.empty?
          cid = try parse_toml_value!(mut arena, item_s, src, offset, depth + 1)
          arena.array_push!(arr_id, cid)
        end
        item_start = i + 1
      elsif !at_end
        c = inner.byte_at(i)
        if c == 92_u8 && in_dq && i + 1 < ilen
          i += 2
          next
        elsif c == 34_u8 && !in_sq
          in_dq = !in_dq
        elsif c == 39_u8 && !in_dq
          in_sq = !in_sq
        elsif !in_dq && !in_sq
          if c == 35_u8
            # Skip inline comment inside multiline array until newline
            while i < ilen && inner.byte_at(i) != 10_u8
              i += 1
            end
          elsif c == 91_u8 || c == 123_u8
            nest += 1
          elsif (c == 93_u8 || c == 125_u8) && nest > 0
            nest -= 1
          end
        end
      end
      i += 1
    end
    return Ok(arr_id)
  elsif b0 == 123_u8
    return Err(ParseError.at_src(src, offset, "unclosed TOML inline table")) if v.byte_at(len - 1) != 125_u8
    obj_id = arena.add_object!
    inner = v.slice(1, len - 1).trim
    return Ok(obj_id) if inner.empty?
    ilen = inner.size
    i = 0
    pair_start = 0
    in_dq = false
    in_sq = false
    nest = 0
    while i <= ilen
      at_end = i == ilen
      is_sep = !at_end && !in_dq && !in_sq && nest == 0 && inner.byte_at(i) == 44_u8
      if at_end || is_sep
        pair = inner.slice(pair_start, i).trim
        if !pair.empty?
          eq = find_key_eq(pair)
          return Err(ParseError.at_src(src, offset, "expected '=' in TOML inline table")) if eq <= 0
          k_raw = pair.slice(0, eq)
          v_raw = pair.slice(eq + 1, pair.size)
          segs = try split_key_path(k_raw, src, offset)
          sn = segs.size.to_int
          target = try ensure_object_path!(mut arena, obj_id, segs, sn - 1, src, offset)
          cid = try parse_toml_value!(mut arena, v_raw, src, offset, depth + 1)
          arena.object_set!(target, segs[sn - 1], cid)
        end
        pair_start = i + 1
      elsif !at_end
        c = inner.byte_at(i)
        if c == 92_u8 && in_dq && i + 1 < ilen
          i += 2
          next
        elsif c == 34_u8 && !in_sq
          in_dq = !in_dq
        elsif c == 39_u8 && !in_dq
          in_sq = !in_sq
        elsif !in_dq && !in_sq
          if c == 91_u8 || c == 123_u8
            nest += 1
          elsif (c == 93_u8 || c == 125_u8) && nest > 0
            nest -= 1
          end
        end
      end
      i += 1
    end
    return Ok(obj_id)
  elsif v == "true"
    return Ok(arena.add_bool!(true))
  elsif v == "false"
    return Ok(arena.add_bool!(false))
  else
    if iv = parse_int_strict(v)
      return Ok(arena.add_int!(iv))
    end
    if fv = parse_float_strict(v)
      return Ok(arena.add_float!(fv))
    end
    return Err(ParseError.at_src(src, offset, "invalid TOML value '#{v}'"))
  end
  Err(ParseError.at_src(src, offset, "invalid TOML value '#{v}'"))
end

# Counts unclosed '[' or '{' bracket depth on a line fragment outside strings/comments
def bracket_delta(s: StrView) -> Int64
  len = s.size
  in_dq = false
  in_sq = false
  delta = 0
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 92_u8 && in_dq && i + 1 < len
      i += 2
      next
    elsif b == 34_u8 && !in_sq
      in_dq = !in_dq
    elsif b == 39_u8 && !in_dq
      in_sq = !in_sq
    elsif !in_dq && !in_sq
      if b == 35_u8
        break
      elsif b == 91_u8 || b == 123_u8
        delta += 1
      elsif b == 93_u8 || b == 125_u8
        delta -= 1
      end
    end
    i += 1
  end
  delta
end

pub def parse(raw: StrView) -> Result[ValueArena, ParseError]
  arena = ValueArena.new
  root_id = arena.add_object!
  arena.set_root!(root_id)
  cur_table = root_id

  pos = 0
  len = raw.size
  while pos < len
    line_offset = pos
    rest = raw.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line_no_cr = raw_line.strip_suffix("\r")
    trimmed = line_no_cr.trim
    next_pos = if p = nl then pos + p + 1 else len end

    if !trimmed.empty? && !trimmed.starts_with?("#")
      if trimmed.starts_with?("[[")
        hdr = strip_comment(line_no_cr)
        return Err(ParseError.at_src(raw, line_offset, "unclosed array-of-tables header")) if !hdr.ends_with?("]]") || hdr.size < 5
        inner_name = hdr.slice(2, hdr.size - 2).trim
        segs = try split_key_path(inner_name, raw, line_offset)
        sn = segs.size.to_int
        parent = try ensure_object_path!(mut arena, root_id, segs, sn - 1, raw, line_offset)
        last_key = segs[sn - 1]
        arr_id = if ex = arena.object_get(parent, last_key)
          match arena.kind(ex)
            when ValueKind::Array then ex
            when _ then return Err(ParseError.at_src(raw, line_offset, "cannot redefine non-array '#{last_key}' as [[array]]"))
          end
        else
          a = arena.add_array!
          arena.object_set!(parent, last_key, a)
          a
        end
        elem_obj = arena.add_object!
        arena.array_push!(arr_id, elem_obj)
        cur_table = elem_obj
      elsif trimmed.starts_with?("[")
        hdr = strip_comment(line_no_cr)
        return Err(ParseError.at_src(raw, line_offset, "unclosed TOML table header")) if !hdr.ends_with?("]") || hdr.size < 3
        inner_name = hdr.slice(1, hdr.size - 1).trim
        segs = try split_key_path(inner_name, raw, line_offset)
        cur_table = try ensure_object_path!(mut arena, root_id, segs, segs.size.to_int, raw, line_offset)
      else
        eq = find_key_eq(line_no_cr)
        return Err(ParseError.at_src(raw, line_offset, "expected '=' in TOML key-value assignment")) if eq <= 0
        k_raw = line_no_cr.slice(0, eq)
        v_after_eq = line_no_cr.slice(eq + 1, line_no_cr.size).trim
        segs = try split_key_path(k_raw, raw, line_offset)
        sn = segs.size.to_int
        target = try ensure_object_path!(mut arena, cur_table, segs, sn - 1, raw, line_offset)

        # Check multiline """ or ''' strings
        is_ml_dq = v_after_eq.starts_with?("\"\"\"") && (v_after_eq.size < 6 || !v_after_eq.ends_with?("\"\"\""))
        is_ml_sq = v_after_eq.starts_with?("'''") && (v_after_eq.size < 6 || !v_after_eq.ends_with?("'''"))
        if is_ml_dq || is_ml_sq
          delim = if is_ml_dq then "\"\"\"" else "'''" end
          val_col = eq + 1
          while val_col < line_no_cr.size && (line_no_cr.byte_at(val_col) == 32_u8 || line_no_cr.byte_at(val_col) == 9_u8)
            val_col += 1
          end
          abs_start = pos + val_col
          after_open = abs_start + 3
          close_opt = if after_open < len then raw.slice(after_open, len).find(delim) else None end
          if close_rel = close_opt
            abs_end = after_open + close_rel + 3
            cid = try parse_toml_value!(mut arena, raw.slice(abs_start, abs_end), raw, abs_start, 0)
            arena.object_set!(target, segs[sn - 1], cid)
            after_close = raw.slice(abs_end, len)
            pos = if nl2 = after_close.find_char('\n') then abs_end + nl2 + 1 else len end
            next
          else
            return Err(ParseError.at_src(raw, abs_start, "unclosed multiline TOML string"))
          end
        end

        # Check multiline array starting with '['
        v_clean = strip_comment(v_after_eq)
        if v_clean.starts_with?("[") && bracket_delta(v_after_eq) > 0
          mut acc = String.with_capacity(128)
          acc << v_clean
          depth_open = bracket_delta(v_after_eq)
          scan_pos = next_pos
          while depth_open > 0 && scan_pos < len
            srest = raw.slice(scan_pos, len)
            snl = srest.find_char('\n')
            sline = (if p = snl then srest.slice(0, p) else srest end).strip_suffix("\r")
            depth_open += bracket_delta(sline)
            sclean = strip_comment(sline)
            if !sclean.empty?
              acc.push_byte!(10_u8)
              acc << sclean
            end
            scan_pos = if p = snl then scan_pos + p + 1 else len end
          end
          return Err(ParseError.at_src(raw, line_offset, "unclosed multiline TOML array")) if depth_open > 0
          cid = try parse_toml_value!(mut arena, acc, raw, line_offset, 0)
          arena.object_set!(target, segs[sn - 1], cid)
          pos = scan_pos
          next
        end

        cid = try parse_toml_value!(mut arena, v_clean, raw, line_offset + eq + 1, 0)
        arena.object_set!(target, segs[sn - 1], cid)
      end
    end

    break if nl.none?
    pos = next_pos
  end

  Ok(arena)
end

# ============================================================
# ValueArena -> TOML Stringifier
# ============================================================

def write_toml_float!(mut buf: String, v: Float64)
  s = "#{v}"
  buf << s
  if s.find_char('.').none? && s.find_char('e').none? && s.find_char('E').none?
    buf << ".0"
  end
end

def write_toml_inline_value!(mut buf: String, arena: ValueArena, id: Int64, depth: Int64)
  if depth > 128
    buf << "\"\""
    return
  end
  match arena.kind(id)
    when ValueKind::Null
      buf << "\"\""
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
        write_toml_float!(mut buf, fv)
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
      buf.push_byte!(91_u8)
      n = arena.array_len(id)
      i = 0
      while i < n
        if i > 0
          buf << ", "
        end
        if cid = arena.array_at(id, i)
          write_toml_inline_value!(mut buf, arena, cid, depth + 1)
        end
        i += 1
      end
      buf.push_byte!(93_u8)
    when ValueKind::Object
      buf << "{ "
      ks = arena.object_keys(id)
      n = ks.size.to_int
      first = true
      i = 0
      while i < n
        k = ks[i]
        if cid = arena.object_get(id, k)
          if !arena.is_null?(cid)
            if !first
              buf << ", "
            end
            first = false
            write_toml_key!(mut buf, k)
            buf << " = "
            write_toml_inline_value!(mut buf, arena, cid, depth + 1)
          end
        end
        i += 1
      end
      buf << " }"
  end
end

def format_table_segment(k: StrView) -> String
  mut buf = String.with_capacity(k.size + 4)
  write_toml_key!(mut buf, k)
  buf
end

def write_toml_table!(mut buf: String, arena: ValueArena, obj_id: Int64, prefix: StrView, depth: Int64)
  return if depth > 128
  ks = arena.object_keys(obj_id)
  n = ks.size.to_int

  # Pass 1: emit non-table keys first
  i = 0
  while i < n
    k = ks[i]
    if cid = arena.object_get(obj_id, k)
      match arena.kind(cid)
        when ValueKind::Object
          # handled in Pass 2
        when ValueKind::Null
          # TOML has no null type; omit null properties
        when _
          write_toml_key!(mut buf, k)
          buf << " = "
          write_toml_inline_value!(mut buf, arena, cid, depth + 1)
          buf.push_byte!(10_u8)
      end
    end
    i += 1
  end

  # Pass 2: emit subtables
  i = 0
  while i < n
    k = ks[i]
    if cid = arena.object_get(obj_id, k)
      match arena.kind(cid)
        when ValueKind::Object
          seg = format_table_segment(k)
          sub_path = join_path(prefix, seg)
          if buf.size > 0
            buf.push_byte!(10_u8)
          end
          buf << "[#{sub_path}]\n"
          write_toml_table!(mut buf, arena, cid, sub_path, depth + 1)
        when _
          # already emitted
      end
    end
    i += 1
  end
end

pub def stringify(arena: ValueArena) -> String
  return "" if arena.root < 0 || arena.root >= arena.size
  mut buf = String.with_capacity(256)
  match arena.kind(arena.root)
    when ValueKind::Object
      write_toml_table!(mut buf, arena, arena.root, "", 0)
    when _
      write_toml_inline_value!(mut buf, arena, arena.root, 0)
  end
  buf
end

# ============================================================
# Fast Direct Query Helpers
# ============================================================

def inline_get_raw(inline_table: StrView, key: StrView) -> StrView
  t = inline_table.trim
  len = t.size
  return "" if len < 2 || t.byte_at(0) != 123_u8 || t.byte_at(len - 1) != 125_u8
  inner = t.slice(1, len - 1).trim
  return "" if inner.empty?
  ilen = inner.size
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
      if eq = pair.find_char('=')
        if eq > 0
          pk = pair.slice(0, eq).trim
          pv = pair.slice(eq + 1, pair.size).trim
          if pk == key
            return pv
          end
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

def get_raw_inner(text: StrView, table: StrView, key: StrView) -> StrView
  cur_table = ""
  in_array_table = false
  target_full = join_path(table, key)
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line_no_cr = raw_line.strip_suffix("\r")
    trimmed = line_no_cr.trim

    if !trimmed.empty? && !trimmed.starts_with?("#")
      if trimmed.starts_with?("[[") && trimmed.ends_with?("]]")
        in_array_table = true
        cur_table = ""
      elsif trimmed.starts_with?("[") && trimmed.ends_with?("]")
        hdr = strip_comment(line_no_cr)
        if hdr.starts_with?("[") && hdr.ends_with?("]") && !hdr.starts_with?("[[")
          cur_table = hdr.slice(1, hdr.size - 1).trim
          in_array_table = false
        end
      elsif !in_array_table
        if eq = line_no_cr.find_char('=')
          if eq > 0
            k = line_no_cr.slice(0, eq).trim
            v_after_eq = line_no_cr.slice(eq + 1, line_no_cr.size).trim

            is_ml_dq = v_after_eq.starts_with?("\"\"\"") && (v_after_eq.size < 6 || !v_after_eq.ends_with?("\"\"\""))
            is_ml_sq = v_after_eq.starts_with?("'''") && (v_after_eq.size < 6 || !v_after_eq.ends_with?("'''"))
            if is_ml_dq || is_ml_sq
              delim = if is_ml_dq then "\"\"\"" else "'''" end
              val_col = eq + 1
              while val_col < line_no_cr.size && (line_no_cr.byte_at(val_col) == 32_u8 || line_no_cr.byte_at(val_col) == 9_u8)
                val_col += 1
              end
              abs_start = pos + val_col
              after_open = abs_start + 3
              close_opt = if after_open < len then text.slice(after_open, len).find(delim) else None end
              if close_rel = close_opt
                abs_end = after_open + close_rel + 3
                full_k = join_path(cur_table, k)
                if (cur_table == table && k == key) || full_k == target_full
                  return text.slice(abs_start, abs_end)
                end
                after_close = text.slice(abs_end, len)
                if nl2 = after_close.find_char('\n')
                  pos = abs_end + nl2 + 1
                  next
                else
                  break
                end
              end
            end

            v = strip_comment(v_after_eq)
            full_k = join_path(cur_table, k)
            if (cur_table == table && k == key) || full_k == target_full
              return v
            end
            if v.starts_with?("{") && v.ends_with?("}")
              if full_k == table
                found = inline_get_raw(v, key)
                return found if !found.empty?
              end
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
  ""
end

pub def get_raw(text: StrView, table: StrView, key: StrView) -> Option[StrView]
  v = get_raw_inner(text, table, key)
  if v.empty? then None else Some(v) end
end

pub def has?(text: StrView, table: StrView, key: StrView) -> Bool
  !get_raw_inner(text, table, key).empty?
end

pub def get_str(text: StrView, table: StrView, key: StrView) -> Option[String]
  raw = get_raw_inner(text, table, key)
  return None if raw.empty?
  Some(unquote(raw))
end

pub def get_i64(text: StrView, table: StrView, key: StrView) -> Option[Int64]
  raw = get_raw_inner(text, table, key)
  return None if raw.empty?
  parse_int_strict(raw)
end

pub def get_f64(text: StrView, table: StrView, key: StrView) -> Option[Float64]
  raw = get_raw_inner(text, table, key)
  return None if raw.empty?
  if fv = parse_float_strict(raw)
    Some(fv)
  elsif iv = parse_int_strict(raw)
    Some(iv.to_f64)
  else
    None
  end
end

pub def get_bool(text: StrView, table: StrView, key: StrView) -> Option[Bool]
  raw = get_raw_inner(text, table, key)
  if raw == "true"
    Some(true)
  elsif raw == "false"
    Some(false)
  else
    None
  end
end

pub def get_array(text: StrView, table: StrView, key: StrView) -> Array[String]
  out = Array[String].new
  raw = get_raw_inner(text, table, key)
  len = raw.size
  return out if len < 2 || raw.byte_at(0) != 91_u8 || raw.byte_at(len - 1) != 93_u8

  inner = raw.slice(1, len - 1).trim
  return out if inner.empty?

  i = 0
  ilen = inner.size
  start = 0
  in_dq = false
  in_sq = false
  while i <= ilen
    at_end = i == ilen
    is_sep = !at_end && !in_dq && !in_sq && inner.byte_at(i) == 44_u8
    if at_end || is_sep
      item = inner.slice(start, i).trim
      if !item.empty?
        out.push!(unquote(item))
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

pub def tables(text: StrView) -> Array[String]
  out = Array[String].new
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if line.starts_with?("[") && line.ends_with?("]") && !line.starts_with?("[[") && line.size >= 2
      tbl = line.slice(1, line.size - 1).trim
      if !tbl.empty? && !str_array_contains?(out, tbl)
        out.push!(tbl.to_string)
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

pub def keys(text: StrView, table: StrView) -> Array[String]
  out = Array[String].new
  cur_table = ""
  pos = 0
  len = text.size

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))

    if !line.empty?
      if line.starts_with?("[") && line.ends_with?("]") && !line.starts_with?("[[")
        cur_table = line.slice(1, line.size - 1).trim
      elsif cur_table == table
        if eq = line.find_char('=')
          if eq > 0
            k = line.slice(0, eq).trim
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

pub def array_table_count(text: StrView, table_name: StrView) -> Int64
  count = 0
  pos = 0
  len = text.size
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))
    if line.starts_with?("[[") && line.ends_with?("]]") && line.size >= 4
      name = line.slice(2, line.size - 2).trim
      if name == table_name
        count += 1
      end
    end
    if p = nl
      pos = pos + p + 1
    else
      break
    end
  end
  count
end

def array_table_get_raw(text: StrView, table_name: StrView, idx: Int64, key: StrView) -> StrView
  return "" if idx < 0
  cur_arr = ""
  cur_idx = -1
  pos = 0
  len = text.size
  while pos < len
    rest = text.slice(pos, len)
    nl = rest.find_char('\n')
    raw_line = if p = nl then rest.slice(0, p) else rest end
    line = strip_comment(raw_line.strip_suffix("\r"))
    if !line.empty?
      if line.starts_with?("[[") && line.ends_with?("]]") && line.size >= 4
        name = line.slice(2, line.size - 2).trim
        if name == table_name
          cur_arr = name
          cur_idx += 1
        else
          cur_arr = ""
        end
      elsif line.starts_with?("[") && line.ends_with?("]")
        cur_arr = ""
      elsif cur_arr == table_name && cur_idx == idx
        if eq = line.find_char('=')
          if eq > 0
            k = line.slice(0, eq).trim
            if k == key
              return line.slice(eq + 1, line.size).trim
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
  ""
end

pub def array_table_get_str(text: StrView, table_name: StrView, idx: Int64, key: StrView) -> Option[String]
  raw = array_table_get_raw(text, table_name, idx, key)
  return None if raw.empty?
  Some(unquote(raw))
end

pub def array_table_get_i64(text: StrView, table_name: StrView, idx: Int64, key: StrView) -> Option[Int64]
  raw = array_table_get_raw(text, table_name, idx, key)
  return None if raw.empty?
  parse_int_strict(raw)
end

# ============================================================
# Ergonomic TOML Builder
# ============================================================

pub struct TomlBuilder
  buf: String
end

impl TomlBuilder
  pub def new -> TomlBuilder
    TomlBuilder.new(buf: String.with_capacity(128))
  end

  pub def table!(name: StrView)
    @buf << "\n[#{name}]\n"
  end

  pub def comment!(text: StrView)
    @buf << "# #{text}\n"
  end

  pub def set_str!(key: StrView, val: StrView)
    @buf << "#{key} = \""
    write_escaped!(mut @buf, val)
    @buf << "\"\n"
  end

  pub def set_i64!(key: StrView, val: Int64)
    @buf << "#{key} = #{val}\n"
  end

  pub def set_f64!(key: StrView, val: Float64)
    @buf << "#{key} = "
    write_toml_float!(mut @buf, val)
    @buf.push_byte!(10_u8)
  end

  pub def set_bool!(key: StrView, val: Bool)
    @buf << "#{key} = #{val}\n"
  end

  pub def build! -> String
    @buf.clone
  end
end
