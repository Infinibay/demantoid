# Demantoid Standard Library — YAML (Parser to ValueArena, Stringifier, Direct Queries & Builder)

module StdDataYaml

import std.prelude
import std.error
import std.data.value

# ============================================================
# Internal Scanning, Quoting & Scalar Helpers
# ============================================================

def count_indent(line: Str) -> Int64
  i = 0
  len = line.size.to_int
  while i < len && line.byte_at(i) == 32_u8
    i += 1
  end
  i
end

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
    elsif b == 35_u8 && !in_dq && !in_sq && (i == 0 || line.byte_at(i - 1) == 32_u8 || line.byte_at(i - 1) == 9_u8)
      return line.slice(0, i).trim
    end
    i += 1
  end
  line.trim
end

def strip_outer_quotes(val: Str) -> Str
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

def unquote(val: Str) -> String
  t = val.trim
  len = t.size.to_int
  return t.to_string if len < 2
  f = t.byte_at(0)
  l = t.byte_at(len - 1)
  if f == 39_u8 && l == 39_u8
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

def find_colon(line: Str) -> Int64
  len = line.size.to_int
  in_dq = false
  in_sq = false
  nest = 0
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
    elsif !in_dq && !in_sq
      if b == 91_u8 || b == 123_u8
        nest += 1
      elsif (b == 93_u8 || b == 125_u8) && nest > 0
        nest -= 1
      elsif b == 58_u8 && nest == 0
        if i + 1 == len || line.byte_at(i + 1) == 32_u8 || line.byte_at(i + 1) == 9_u8
          return i
        end
      end
    end
    i += 1
  end
  -1
end

def is_seq_item?(line: Str) -> Bool
  line == "-" || line.starts_with?("- ")
end

def is_block_scalar?(v: Str) -> Bool
  v == "|" || v == "|-" || v == "|+" || v == ">" || v == ">-" || v == ">+"
end

def parse_int_strict(raw: Str) -> Option[Int64]
  len = raw.size.to_int
  return None if len == 0
  neg = false
  i = 0
  if raw.byte_at(0) == 45_u8
    neg = true
    i = 1
  elsif raw.byte_at(0) == 43_u8
    i = 1
  end
  return None if i >= len
  if neg && raw == "-9223372036854775808"
    return Some(Int64::MIN)
  end
  acc = 0
  while i < len
    b = raw.byte_at(i)
    return None if b < 48_u8 || b > 57_u8
    d = (b - 48_u8).to_i64
    if acc > 922337203685477580 || (acc == 922337203685477580 && d > 7)
      return None
    end
    acc = acc * 10 + d
    i += 1
  end
  Some(if neg then -acc else acc end)
end

def parse_float_strict(raw: Str) -> Option[Float64]
  len = raw.size.to_int
  return None if len == 0
  i = 0
  if raw.byte_at(0) == 45_u8 || raw.byte_at(0) == 43_u8
    i = 1
  end
  return None if i >= len
  saw_digit = false
  saw_dot_or_exp = false
  while i < len
    b = raw.byte_at(i)
    if b >= 48_u8 && b <= 57_u8
      saw_digit = true
      i += 1
    elsif b == 46_u8
      return None if saw_dot_or_exp || !saw_digit
      saw_dot_or_exp = true
      i += 1
      return None if i >= len || raw.byte_at(i) < 48_u8 || raw.byte_at(i) > 57_u8
    elsif b == 101_u8 || b == 69_u8
      return None if !saw_digit
      saw_dot_or_exp = true
      i += 1
      if i < len && (raw.byte_at(i) == 43_u8 || raw.byte_at(i) == 45_u8)
        i += 1
      end
      return None if i >= len || raw.byte_at(i) < 48_u8 || raw.byte_at(i) > 57_u8
      while i < len
        eb = raw.byte_at(i)
        return None if eb < 48_u8 || eb > 57_u8
        i += 1
      end
      break
    else
      return None
    end
  end
  return None if !saw_digit || !saw_dot_or_exp
  Some(raw.to_f64)
end

def parse_inline_value!(mut arena: ValueArena, raw_v: Str, src: Str, offset: Int64, depth: Int64) -> Result[Int64, ParseError]
  return Err(ParseError.at_src(src, offset, "YAML nesting depth exceeds 64")) if depth > 64
  v = raw_v.trim
  len = v.size.to_int
  return Ok(arena.add_null!) if len == 0

  b0 = v.byte_at(0)
  if b0 == 34_u8
    return Err(ParseError.at_src(src, offset, "unclosed double-quoted YAML string")) if len < 2 || v.byte_at(len - 1) != 34_u8
    return Ok(arena.add_str!(unquote(v).as_str))
  elsif b0 == 39_u8
    return Err(ParseError.at_src(src, offset, "unclosed single-quoted YAML string")) if len < 2 || v.byte_at(len - 1) != 39_u8
    return Ok(arena.add_str!(unquote(v).as_str))
  elsif b0 == 91_u8
    return Err(ParseError.at_src(src, offset, "unclosed YAML flow sequence")) if v.byte_at(len - 1) != 93_u8
    arr_id = arena.add_array!
    inner = v.slice(1, len - 1).trim
    return Ok(arr_id) if inner.empty?
    ilen = inner.size.to_int
    i = 0
    start = 0
    in_dq = false
    in_sq = false
    nest = 0
    while i <= ilen
      at_end = i == ilen
      is_sep = !at_end && !in_dq && !in_sq && nest == 0 && inner.byte_at(i) == 44_u8
      if at_end || is_sep
        item = inner.slice(start, i).trim
        if !item.empty?
          cid = try parse_inline_value!(mut arena, item, src, offset, depth + 1)
          arena.array_push!(arr_id, cid)
        end
        start = i + 1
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
    return Ok(arr_id)
  elsif b0 == 123_u8
    return Err(ParseError.at_src(src, offset, "unclosed YAML flow mapping")) if v.byte_at(len - 1) != 125_u8
    obj_id = arena.add_object!
    inner = v.slice(1, len - 1).trim
    return Ok(obj_id) if inner.empty?
    ilen = inner.size.to_int
    i = 0
    start = 0
    in_dq = false
    in_sq = false
    nest = 0
    while i <= ilen
      at_end = i == ilen
      is_sep = !at_end && !in_dq && !in_sq && nest == 0 && inner.byte_at(i) == 44_u8
      if at_end || is_sep
        pair = inner.slice(start, i).trim
        if !pair.empty?
          colon = find_colon(pair)
          return Err(ParseError.at_src(src, offset, "expected ':' in YAML flow mapping")) if colon <= 0
          k = unquote(pair.slice(0, colon).trim)
          pv = pair.slice(colon + 1, pair.size).trim
          cid = try parse_inline_value!(mut arena, pv, src, offset, depth + 1)
          arena.object_set!(obj_id, k.as_str, cid)
        end
        start = i + 1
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
  elsif v == "null" || v == "Null" || v == "NULL" || v == "~"
    return Ok(arena.add_null!)
  elsif v == "true" || v == "True" || v == "TRUE"
    return Ok(arena.add_bool!(true))
  elsif v == "false" || v == "False" || v == "FALSE"
    return Ok(arena.add_bool!(false))
  else
    if iv = parse_int_strict(v)
      return Ok(arena.add_int!(iv))
    end
    if fv = parse_float_strict(v)
      return Ok(arena.add_float!(fv))
    end
    return Ok(arena.add_str!(v))
  end
  Ok(arena.add_str!(v))
end

# ============================================================
# Full YAML Block Parser -> ValueArena
# ============================================================

struct YamlLine
  indent: Int64
  content: String
  raw_line: String
  offset: Int64
  next_offset: Int64
end

def read_block_scalar(doc: Str, start_pos: Int64, parent_ind: Int64, indicator: Str) -> String
  folded = indicator.starts_with?(">")
  strip_chomp = indicator.ends_with?("-")
  keep_chomp = indicator.ends_with?("+")
  len = doc.size.to_int
  pos = start_pos
  base_ind = -1
  lines = Array[String].new
  trailing_blanks = 0

  while pos < len
    rest = doc.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    if raw_line.blank?
      if base_ind >= 0
        lines.push!("")
        trailing_blanks += 1
      end
    else
      ind = count_indent(raw_line)
      break if ind <= parent_ind
      if base_ind < 0
        base_ind = ind
      end
      cut = if ind >= base_ind then base_ind else ind end
      lines.push!(raw_line.slice(cut, raw_line.size).to_string)
      trailing_blanks = 0
    end
    break if nl < 0
    pos = pos + nl + 1
  end

  n = lines.size.to_int
  if !keep_chomp
    while n > 0 && lines[n - 1].empty?
      n -= 1
    end
  end
  return "" if n == 0

  buf = StringBuf.with_capacity(128)
  i = 0
  while i < n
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
  if !strip_chomp
    buf.push_byte!(10_u8)
  end
  buf.freeze
end

def tokenize_yaml_lines(raw: Str) -> Result[Array[YamlLine], ParseError]
  out = Array[YamlLine].new
  pos = 0
  len = raw.size.to_int
  while pos < len
    rest = raw.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    next_pos = if nl < 0 then len else pos + nl + 1 end
    ind = count_indent(raw_line)
    if ind < raw_line.size.to_int && raw_line.byte_at(ind) == 9_u8
      return Err(ParseError.at_src(raw, pos + ind, "tabs are not allowed for YAML indentation"))
    end
    content = strip_comment(raw_line)
    if content == "..."
      break
    end
    if !content.empty? && content != "---"
      out.push!(YamlLine.new(
        indent: ind,
        content: content.to_string,
        raw_line: raw_line.to_string,
        offset: pos,
        next_offset: next_pos
      ))
    end
    break if nl < 0
    pos = next_pos
  end
  Ok(out)
end

def parse_yaml_block!(mut arena: ValueArena, lines: Array[YamlLine], mut idx: Int64, expected_indent: Int64, raw: Str, depth: Int64) -> Result[Int64, ParseError]
  return Err(ParseError.at_src(raw, 0, "YAML nesting depth exceeds 64")) if depth > 64
  n = lines.size.to_int
  return Ok(arena.add_null!) if idx >= n

  first = lines[idx]
  if is_seq_item?(first.content.as_str)
    parse_yaml_sequence!(mut arena, lines, mut idx, first.indent, raw, depth)
  elsif find_colon(first.content.as_str) > 0
    parse_yaml_mapping!(mut arena, lines, mut idx, first.indent, raw, depth)
  else
    idx += 1
    parse_inline_value!(mut arena, first.content.as_str, raw, first.offset, depth)
  end
end

def parse_yaml_sequence!(mut arena: ValueArena, lines: Array[YamlLine], mut idx: Int64, seq_indent: Int64, raw: Str, depth: Int64) -> Result[Int64, ParseError]
  arr_id = arena.add_array!
  n = lines.size.to_int
  while idx < n
    cur = lines[idx]
    break if cur.indent < seq_indent
    if cur.indent > seq_indent
      return Err(ParseError.at_src(raw, cur.offset, "unexpected indentation in YAML sequence"))
    end
    cstr = cur.content.as_str
    break if !is_seq_item?(cstr)
    idx += 1

    item_rest = if cstr.size.to_int <= 1 then "" else cstr.slice(1, cstr.size).trim end
    if item_rest.empty?
      if idx < n && lines[idx].indent > seq_indent
        cid = try parse_yaml_block!(mut arena, lines, mut idx, lines[idx].indent, raw, depth + 1)
        arena.array_push!(arr_id, cid)
      else
        arena.array_push!(arr_id, arena.add_null!)
      end
    elsif find_colon(item_rest) > 0 && !item_rest.starts_with?("{") && !item_rest.starts_with?("[")
      # Inline mapping inside sequence item: `- name: foo\n  age: 30`
      obj_id = arena.add_object!
      colon = find_colon(item_rest)
      k = unquote(item_rest.slice(0, colon).trim)
      v = item_rest.slice(colon + 1, item_rest.size).trim
      item_map_indent = seq_indent + 2
      if is_block_scalar?(v)
        bs = read_block_scalar(raw, cur.next_offset, item_map_indent, v)
        arena.object_set!(obj_id, k.as_str, arena.add_str!(bs.as_str))
        while idx < n && lines[idx].indent > item_map_indent
          idx += 1
        end
      elsif v.empty?
        if idx < n && lines[idx].indent > item_map_indent
          cid = try parse_yaml_block!(mut arena, lines, mut idx, lines[idx].indent, raw, depth + 1)
          arena.object_set!(obj_id, k.as_str, cid)
        else
          arena.object_set!(obj_id, k.as_str, arena.add_null!)
        end
      else
        cid = try parse_inline_value!(mut arena, v, raw, cur.offset, depth + 1)
        arena.object_set!(obj_id, k.as_str, cid)
      end

      # Parse additional sibling keys indented past seq_indent
      if idx < n && lines[idx].indent > seq_indent && !is_seq_item?(lines[idx].content.as_str)
        sib_ind = lines[idx].indent
        try parse_yaml_mapping_into!(mut arena, obj_id, lines, mut idx, sib_ind, raw, depth + 1)
      end
      arena.array_push!(arr_id, obj_id)
    else
      cid = try parse_inline_value!(mut arena, item_rest, raw, cur.offset, depth + 1)
      arena.array_push!(arr_id, cid)
    end
  end
  Ok(arr_id)
end

def parse_yaml_mapping_into!(mut arena: ValueArena, obj_id: Int64, lines: Array[YamlLine], mut idx: Int64, map_indent: Int64, raw: Str, depth: Int64) -> Result[Unit, ParseError]
  n = lines.size.to_int
  while idx < n
    cur = lines[idx]
    break if cur.indent < map_indent
    if cur.indent > map_indent
      return Err(ParseError.at_src(raw, cur.offset, "unexpected indentation in YAML mapping"))
    end
    cstr = cur.content.as_str
    break if is_seq_item?(cstr)
    colon = find_colon(cstr)
    return Err(ParseError.at_src(raw, cur.offset, "expected ':' in YAML mapping entry")) if colon <= 0
    k = unquote(cstr.slice(0, colon).trim)
    v = cstr.slice(colon + 1, cstr.size).trim
    idx += 1

    if is_block_scalar?(v)
      bs = read_block_scalar(raw, cur.next_offset, map_indent, v)
      arena.object_set!(obj_id, k.as_str, arena.add_str!(bs.as_str))
      while idx < n && lines[idx].indent > map_indent
        idx += 1
      end
    elsif v.empty?
      if idx < n && (lines[idx].indent > map_indent || (lines[idx].indent == map_indent && is_seq_item?(lines[idx].content.as_str)))
        cid = try parse_yaml_block!(mut arena, lines, mut idx, lines[idx].indent, raw, depth + 1)
        arena.object_set!(obj_id, k.as_str, cid)
      else
        arena.object_set!(obj_id, k.as_str, arena.add_null!)
      end
    else
      cid = try parse_inline_value!(mut arena, v, raw, cur.offset + colon + 1, depth + 1)
      arena.object_set!(obj_id, k.as_str, cid)
    end
  end
  Ok(Unit)
end

def parse_yaml_mapping!(mut arena: ValueArena, lines: Array[YamlLine], mut idx: Int64, map_indent: Int64, raw: Str, depth: Int64) -> Result[Int64, ParseError]
  obj_id = arena.add_object!
  try parse_yaml_mapping_into!(mut arena, obj_id, lines, mut idx, map_indent, raw, depth)
  Ok(obj_id)
end

pub def parse(raw: Str) -> Result[ValueArena, ParseError]
  lines = try tokenize_yaml_lines(raw)
  arena = ValueArena.new
  if lines.empty?
    root = arena.add_null!
    arena.set_root!(root)
    return Ok(arena)
  end
  idx = 0
  root = try parse_yaml_block!(mut arena, lines, mut idx, lines[0].indent, raw, 0)
  if idx < lines.size.to_int
    return Err(ParseError.at_src(raw, lines[idx].offset, "unexpected trailing content in YAML document"))
  end
  arena.set_root!(root)
  Ok(arena)
end

# ============================================================
# Safe Quoting & ValueArena -> YAML Stringifier
# ============================================================

pub def quote_safe(val: Str) -> String
  len = val.size.to_int
  return "\"\"" if len == 0
  needs = false
  if val == "true" || val == "false" || val == "True" || val == "False" || val == "TRUE" || val == "FALSE" ||
    val == "null" || val == "Null" || val == "NULL" || val == "~"
    needs = true
  end
  if !needs
    if iv = parse_int_strict(val)
      _ = iv
      needs = true
    elsif fv = parse_float_strict(val)
      _ = fv
      needs = true
    end
  end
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

def push_spaces!(mut buf: StringBuf, n: Int64)
  i = 0
  while i < n
    buf.push_byte!(32_u8)
    i += 1
  end
end

def write_yaml_scalar!(mut buf: StringBuf, arena: ValueArena, id: Int64)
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
        s = "#{fv}"
        buf << s
        if s.index_of('.') < 0 && s.index_of('e') < 0 && s.index_of('E') < 0
          buf << ".0"
        end
      else
        buf << "0.0"
      end
    when ValueKind::Str
      if sv = arena.as_str(id)
        buf << quote_safe(sv)
      else
        buf << "\"\""
      end
    when ValueKind::Array
      buf << "[]"
    when ValueKind::Object
      buf << "{}"
  end
end

def is_nonempty_container?(arena: ValueArena, id: Int64) -> Bool
  match arena.kind(id)
    when ValueKind::Array then arena.array_len(id) > 0
    when ValueKind::Object then arena.object_len(id) > 0
    when _ then false
  end
end

def write_yaml_node!(mut buf: StringBuf, arena: ValueArena, id: Int64, indent: Int64)
  if indent > 256
    push_spaces!(mut buf, indent)
    buf << "null\n"
    return
  end
  match arena.kind(id)
    when ValueKind::Array
      n = arena.array_len(id)
      if n == 0
        push_spaces!(mut buf, indent)
        buf << "[]\n"
        return
      end
      i = 0
      while i < n
        push_spaces!(mut buf, indent)
        if cid = arena.array_at(id, i)
          if is_nonempty_container?(arena, cid)
            buf << "-\n"
            write_yaml_node!(mut buf, arena, cid, indent + 2)
          else
            buf << "- "
            write_yaml_scalar!(mut buf, arena, cid)
            buf.push_byte!(10_u8)
          end
        else
          buf << "- null\n"
        end
        i += 1
      end
    when ValueKind::Object
      ks = arena.object_keys(id)
      n = ks.size.to_int
      if n == 0
        push_spaces!(mut buf, indent)
        buf << "{}\n"
        return
      end
      i = 0
      while i < n
        k = ks[i].as_str
        push_spaces!(mut buf, indent)
        buf << quote_safe(k)
        if cid = arena.object_get(id, k)
          if is_nonempty_container?(arena, cid)
            buf << ":\n"
            write_yaml_node!(mut buf, arena, cid, indent + 2)
          else
            buf << ": "
            write_yaml_scalar!(mut buf, arena, cid)
            buf.push_byte!(10_u8)
          end
        else
          buf << ": null\n"
        end
        i += 1
      end
    when _
      push_spaces!(mut buf, indent)
      write_yaml_scalar!(mut buf, arena, id)
      buf.push_byte!(10_u8)
  end
end

pub def stringify(arena: ValueArena) -> String
  return "" if arena.root < 0 || arena.root >= arena.size
  buf = StringBuf.with_capacity(256)
  write_yaml_node!(mut buf, arena, arena.root, 0)
  buf.freeze
end

# ============================================================
# Direct Query Helpers
# ============================================================

def get_raw_inner(text: Str, section: Str, key: Str) -> Str
  cur_sec = ""
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = count_indent(raw_line)
    line = strip_comment(raw_line)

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

pub def get_raw(text: Str, section: Str, key: Str) -> Option[Str]
  v = get_raw_inner(text, section, key)
  if v.empty? then None else Some(v) end
end

pub def has?(text: Str, section: Str, key: Str) -> Bool
  !get_raw_inner(text, section, key).empty?
end

pub def get_str(text: Str, section: Str, key: Str) -> Option[String]
  raw = get_raw_inner(text, section, key)
  return None if raw.empty?
  Some(unquote(raw))
end

pub def get_i64(text: Str, section: Str, key: Str) -> Option[Int64]
  v = strip_outer_quotes(get_raw_inner(text, section, key))
  return None if v.empty?
  parse_int_strict(v)
end

pub def get_f64(text: Str, section: Str, key: Str) -> Option[Float64]
  v = strip_outer_quotes(get_raw_inner(text, section, key))
  return None if v.empty?
  if fv = parse_float_strict(v)
    Some(fv)
  elsif iv = parse_int_strict(v)
    Some(iv.to_f64)
  else
    None
  end
end

pub def get_bool(text: Str, section: Str, key: Str) -> Option[Bool]
  v = strip_outer_quotes(get_raw_inner(text, section, key))
  return None if v.empty?
  if v.casecmp?("true") || v.casecmp?("yes") || v.casecmp?("on")
    Some(true)
  elsif v.casecmp?("false") || v.casecmp?("no") || v.casecmp?("off")
    Some(false)
  else
    None
  end
end

pub def get_list(text: Str, list_key: Str) -> Array[String]
  out = Array[String].new
  in_list = false
  key_indent = -1
  pos = 0
  len = text.size.to_int

  while pos < len
    rest = text.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = count_indent(raw_line)
    line = strip_comment(raw_line)

    if !line.empty?
      if in_list
        if line.starts_with?("- ") && ind >= key_indent
          out.push!(unquote(line.slice(2, line.size).trim))
        elsif ind <= key_indent && !line.starts_with?("-")
          break
        end
      else
        colon = line.index_of(':')
        if colon > 0
          k = line.slice(0, colon).trim
          v = line.slice(colon + 1, line.size).trim
          if k == list_key
            if v.starts_with?("[") && v.ends_with?("]") && v.size.to_int >= 2
              inner = v.slice(1, v.size.to_int - 1).trim
              if !inner.empty?
                ilen = inner.size.to_int
                i = 0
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
              end
              return out
            elsif v.empty?
              in_list = true
              key_indent = ind
            end
          end
        end
      end
    end

    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

def build_path(keys: Array[String], count: Int64) -> String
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

pub def get_path(doc: Str, path: Str) -> Option[String]
  stack_keys = Array[String].new
  stack_ind = Array[Int64].new
  depth = 0
  pos = 0
  len = doc.size.to_int

  while pos < len
    rest = doc.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = (if nl < 0 then rest else rest.slice(0, nl) end).strip_suffix("\r")
    ind = count_indent(raw_line)
    line = strip_comment(raw_line)
    next_pos = if nl < 0 then len else pos + nl + 1 end

    if !line.empty? && !line.starts_with?("-") && line != "---" && line != "..."
      colon = line.index_of(':')
      if colon > 0
        k = line.slice(0, colon).trim
        v = line.slice(colon + 1, line.size).trim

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

        cur_path = build_path(stack_keys, depth)
        if cur_path == path
          if is_block_scalar?(v)
            return Some(read_block_scalar(doc, next_pos, ind, v))
          elsif !v.empty?
            return Some(unquote(v))
          end
        end

        if is_block_scalar?(v)
          skip_pos = next_pos
          while skip_pos < len
            srest = doc.slice(skip_pos, len)
            snl = srest.index_of('\n')
            sraw = (if snl < 0 then srest else srest.slice(0, snl) end).strip_suffix("\r")
            if !sraw.blank? && count_indent(sraw) <= ind
              break
            end
            skip_pos = if snl < 0 then len else skip_pos + snl + 1 end
          end
          pos = skip_pos
          next
        end

        if !v.empty?
          depth -= 1
        end
      end
    end

    break if nl < 0
    pos = next_pos
  end
  None
end

# ============================================================
# Ergonomic YAML Builder
# ============================================================

pub struct YamlBuilder
  buf: StringBuf
end

impl YamlBuilder
  pub def new -> YamlBuilder
    YamlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def kv!(key: Str, val: Str)
    q = quote_safe(val)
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
    q = quote_safe(val)
    @buf << "  #{key}: #{q}\n"
  end

  pub def list_item!(val: Str)
    q = quote_safe(val)
    @buf << "  - #{q}\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
