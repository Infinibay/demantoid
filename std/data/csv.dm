# Demantoid Standard Library — CSV (RFC 4180 Multiline Parser, Typed Columns, Builder & Streaming Writer)

module StdDataCsv

import std.prelude
import std.error
import std.io

# ============================================================
# BOM & Low-Level RFC 4180 Helpers
# ============================================================

pub def strip_bom(text: Str) -> Str
  if text.size.to_int >= 3 && text.byte_at(0) == 0xEF_u8 && text.byte_at(1) == 0xBB_u8 && text.byte_at(2) == 0xBF_u8
    text.slice(3, text.size)
  else
    text
  end
end

def next_row_end(text: Str, start: Int64) -> Int64
  len = text.size.to_int
  cur = start
  in_quotes = false
  while cur < len
    nl = text.slice(cur, len).index_of('\n')
    cand_end = if nl < 0 then len else cur + nl end
    scan = cur
    while scan < cand_end
      q = text.slice(scan, cand_end).index_of('"')
      break if q < 0
      in_quotes = !in_quotes
      scan = scan + q + 1
    end
    return cand_end if !in_quotes
    break if nl < 0
    cur = cand_end + 1
  end
  len
end

def trim_cr(raw: Str) -> Str
  rlen = raw.size.to_int
  if rlen > 0 && raw.byte_at(rlen - 1) == 13_u8
    raw.slice(0, rlen - 1)
  else
    raw
  end
end

def unescape_quoted(inner: Str) -> String
  if inner.index_of('"') < 0
    return inner.to_string
  end
  len = inner.size.to_int
  buf = StringBuf.with_capacity(len.to_u64)
  i = 0
  while i < len
    b = inner.byte_at(i)
    if b == 34_u8 && i + 1 < len && inner.byte_at(i + 1) == 34_u8
      buf.push_byte!(34_u8)
      i += 2
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf.freeze
end

# Extracts a single field `target_col` from an already-sliced record; returns None if out of bounds
def extract_field_opt(line: Str, target_col: Int64, sep_byte: UInt8) -> Option[String]
  return None if target_col < 0
  len = line.size.to_int
  i = 0
  col = 0
  is_comma = sep_byte == 44_u8

  while i <= len
    if col == target_col
      if i < len && line.byte_at(i) == 34_u8
        start_q = i + 1
        i = start_q
        has_escaped = false
        while i < len
          b = line.byte_at(i)
          if b == 34_u8
            if i + 1 < len && line.byte_at(i + 1) == 34_u8
              has_escaped = true
              i += 2
            else
              break
            end
          else
            i += 1
          end
        end
        inner = line.slice(start_q, i)
        if has_escaped
          return Some(unescape_quoted(inner))
        else
          return Some(inner.to_string)
        end
      else
        if is_comma
          comma = line.slice(i, len).index_of(',')
          end_p = if comma < 0 then len else i + comma end
          return Some(line.slice(i, end_p).to_string)
        end
        start_u = i
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
        return Some(line.slice(start_u, i).to_string)
      end
    end

    # Skip field `col`
    if i < len && line.byte_at(i) == 34_u8
      i += 1
      while i < len
        b = line.byte_at(i)
        if b == 34_u8
          if i + 1 < len && line.byte_at(i + 1) == 34_u8
            i += 2
          else
            i += 1
            break
          end
        else
          i += 1
        end
      end
      if is_comma
        comma = line.slice(i, len).index_of(',')
        i = if comma < 0 then len else i + comma end
      else
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
      end
    elsif is_comma
      comma = line.slice(i, len).index_of(',')
      i = if comma < 0 then len else i + comma end
    else
      while i < len && line.byte_at(i) != sep_byte
        i += 1
      end
    end

    break if i >= len
    i += 1
    col += 1
  end

  None
end

def find_header_col_with(header_line: Str, column_name: Str, sep_byte: UInt8) -> Int64
  len = header_line.size.to_int
  i = 0
  col = 0
  is_comma = sep_byte == 44_u8

  while i <= len
    if i < len && header_line.byte_at(i) == 34_u8
      start_q = i + 1
      i = start_q
      has_escaped = false
      while i < len
        b = header_line.byte_at(i)
        if b == 34_u8
          if i + 1 < len && header_line.byte_at(i + 1) == 34_u8
            has_escaped = true
            i += 2
          else
            break
          end
        else
          i += 1
        end
      end
      inner = header_line.slice(start_q, i)
      if has_escaped
        if unescape_quoted(inner).trim == column_name
          return col
        end
      elsif inner.trim == column_name
        return col
      end
      if i < len && header_line.byte_at(i) == 34_u8
        i += 1
      end
      if is_comma
        comma = header_line.slice(i, len).index_of(',')
        break if comma < 0
        i = i + comma + 1
      else
        while i < len && header_line.byte_at(i) != sep_byte
          i += 1
        end
        break if i >= len
        i += 1
      end
      col += 1
    else
      if is_comma
        comma = header_line.slice(i, len).index_of(',')
        end_p = if comma < 0 then len else i + comma end
        if header_line.slice(i, end_p).trim == column_name
          return col
        end
        break if comma < 0
        i = end_p + 1
      else
        start_u = i
        while i < len && header_line.byte_at(i) != sep_byte
          i += 1
        end
        if header_line.slice(start_u, i).trim == column_name
          return col
        end
        break if i >= len
        i += 1
      end
      col += 1
    end
  end
  -1
end

# ============================================================
# Strict RFC 4180 Multiline Parser (`parse_rows`)
# ============================================================

pub def parse_rows_with(text: Str, sep_byte: UInt8) -> Result[Array[Array[String]], ParseError]
  src = strip_bom(text)
  bom_off = text.size.to_int - src.size.to_int
  rows = Array[Array[String]].new
  len = src.size.to_int
  i = 0

  while i < len
    # Skip empty lines (CR/LF)
    if src.byte_at(i) == 10_u8
      i += 1
      next
    elsif src.byte_at(i) == 13_u8
      if i + 1 < len && src.byte_at(i + 1) == 10_u8
        i += 2
      else
        i += 1
      end
      next
    end

    row = Array[String].new
    while true
      if i < len && src.byte_at(i) == 34_u8
        q_start = i
        i += 1
        start_inner = i
        has_escaped = false
        closed = false
        while i < len
          b = src.byte_at(i)
          if b == 34_u8
            if i + 1 < len && src.byte_at(i + 1) == 34_u8
              has_escaped = true
              i += 2
            else
              closed = true
              break
            end
          else
            i += 1
          end
        end
        if !closed
          return Err(ParseError.at_src(text, bom_off + q_start, "unclosed quoted CSV field"))
        end
        inner = src.slice(start_inner, i)
        row.push!(if has_escaped then unescape_quoted(inner) else inner.to_string end)
        i += 1 # skip closing '"'

        if i < len
          nxt = src.byte_at(i)
          if nxt == sep_byte
            i += 1
            if i == len
              row.push!("")
              break
            end
            next
          elsif nxt == 10_u8
            i += 1
            break
          elsif nxt == 13_u8
            i += 1
            if i < len && src.byte_at(i) == 10_u8
              i += 1
            end
            break
          else
            return Err(ParseError.at_src(text, bom_off + i, "unexpected character after closing quote in CSV"))
          end
        else
          break
        end
      else
        start_u = i
        while i < len
          b = src.byte_at(i)
          break if b == sep_byte || b == 10_u8 || b == 13_u8
          if b == 34_u8
            return Err(ParseError.at_src(text, bom_off + i, "unescaped quote inside unquoted CSV field"))
          end
          i += 1
        end
        row.push!(src.slice(start_u, i).to_string)
        if i < len
          nxt = src.byte_at(i)
          if nxt == sep_byte
            i += 1
            if i == len
              row.push!("")
              break
            end
            next
          elsif nxt == 10_u8
            i += 1
            break
          elsif nxt == 13_u8
            i += 1
            if i < len && src.byte_at(i) == 10_u8
              i += 1
            end
            break
          end
        else
          break
        end
      end
    end
    rows.push!(row)
  end

  Ok(rows)
end

pub def parse_rows(text: Str) -> Result[Array[Array[String]], ParseError]
  parse_rows_with(text, 44_u8)
end

pub def parse_row_with(line: Str, sep_byte: UInt8) -> Array[String]
  fields = Array[String].new
  len = line.size.to_int
  i = 0
  is_comma = sep_byte == 44_u8

  while i <= len
    if i < len && line.byte_at(i) == 34_u8
      start_q = i + 1
      i = start_q
      has_escaped = false
      while i < len
        b = line.byte_at(i)
        if b == 34_u8
          if i + 1 < len && line.byte_at(i + 1) == 34_u8
            has_escaped = true
            i += 2
          else
            break
          end
        else
          i += 1
        end
      end
      inner = line.slice(start_q, i)
      fields.push!(if has_escaped then unescape_quoted(inner) else inner.to_string end)
      if i < len && line.byte_at(i) == 34_u8
        i += 1
      end
      if is_comma
        comma = line.slice(i, len).index_of(',')
        i = if comma < 0 then len else i + comma end
      else
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
      end
    else
      if is_comma
        comma = line.slice(i, len).index_of(',')
        end_p = if comma < 0 then len else i + comma end
        fields.push!(line.slice(i, end_p).to_string)
        i = end_p
      else
        start_u = i
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
        fields.push!(line.slice(start_u, i).to_string)
      end
    end

    break if i >= len
    i += 1
  end

  fields
end

pub def parse_row(line: Str) -> Array[String]
  parse_row_with(line, 44_u8)
end

# ============================================================
# Zero-Copy Queries, Headers & Typed Columns
# ============================================================

pub def row_count(text: Str) -> Int64
  src = strip_bom(text)
  count = 0
  pos = 0
  len = src.size.to_int
  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      count += 1
    end
    break if row_end >= len
    pos = row_end + 1
  end
  count
end

pub def headers_with(text: Str, sep_byte: UInt8) -> Array[String]
  src = strip_bom(text)
  pos = 0
  len = src.size.to_int
  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      raw = parse_row_with(line, sep_byte)
      n = raw.size.to_int
      out = Array[String].with_capacity(n.to_u64)
      i = 0
      while i < n
        out.push!(raw[i].trim.to_string)
        i += 1
      end
      return out
    end
    break if row_end >= len
    pos = row_end + 1
  end
  Array[String].new
end

pub def headers(text: Str) -> Array[String]
  headers_with(text, 44_u8)
end

pub def cell_with(text: Str, row_idx: Int64, col_idx: Int64, sep_byte: UInt8) -> Option[String]
  return None if row_idx < 0 || col_idx < 0
  src = strip_bom(text)
  pos = 0
  len = src.size.to_int
  cur = 0
  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if cur == row_idx
        return extract_field_opt(line, col_idx, sep_byte)
      end
      cur += 1
    end
    break if row_end >= len
    pos = row_end + 1
  end
  None
end

pub def cell(text: Str, row_idx: Int64, col_idx: Int64) -> Option[String]
  cell_with(text, row_idx, col_idx, 44_u8)
end

pub def get_by_header_with(text: Str, data_row_idx: Int64, column_name: Str, sep_byte: UInt8) -> Option[String]
  return None if data_row_idx < 0
  src = strip_bom(text)
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false
  cur_data = 0

  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = find_header_col_with(line, column_name, sep_byte)
        return None if target_col < 0
        found_header = true
      else
        if cur_data == data_row_idx
          return extract_field_opt(line, target_col, sep_byte)
        end
        cur_data += 1
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  None
end

pub def get_by_header(text: Str, data_row_idx: Int64, column_name: Str) -> Option[String]
  get_by_header_with(text, data_row_idx, column_name, 44_u8)
end

pub def column_str_with(text: Str, col_name: Str, sep_byte: UInt8) -> Array[String]
  src = strip_bom(text)
  out = Array[String].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = find_header_col_with(line, col_name, sep_byte)
        return out if target_col < 0
        found_header = true
      else
        opt = extract_field_opt(line, target_col, sep_byte)
        if opt.some?
          out.push!(opt.unwrap)
        else
          out.push!("")
        end
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

pub def column_str(text: Str, col_name: Str) -> Array[String]
  column_str_with(text, col_name, 44_u8)
end

pub def column_i64(text: Str, col_name: Str) -> Array[Int64]
  src = strip_bom(text)
  out = Array[Int64].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = find_header_col_with(line, col_name, 44_u8)
        return out if target_col < 0
        found_header = true
      else
        opt = extract_field_opt(line, target_col, 44_u8)
        if opt.some?
          out.push!(opt.unwrap.trim.to_i64)
        else
          out.push!(0)
        end
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

pub def column_f64(text: Str, col_name: Str) -> Array[Float64]
  src = strip_bom(text)
  out = Array[Float64].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = next_row_end(src, pos)
    line = trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = find_header_col_with(line, col_name, 44_u8)
        return out if target_col < 0
        found_header = true
      else
        opt = extract_field_opt(line, target_col, 44_u8)
        if opt.some?
          out.push!(opt.unwrap.trim.to_f64)
        else
          out.push!(0.0)
        end
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

# ============================================================
# RFC 4180 Quoting, Joining, Builder & Streaming Writer
# ============================================================

def write_quoted_with!(mut buf: StringBuf, val: Str, sep_byte: UInt8)
  len = val.size.to_int
  needs = false
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == sep_byte || b == 34_u8 || b == 10_u8 || b == 13_u8
      needs = true
      break
    end
    i += 1
  end

  if !needs
    buf << val
    return
  end

  buf.push_byte!(34_u8)
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == 34_u8
      buf.push_byte!(34_u8)
      buf.push_byte!(34_u8)
    else
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.push_byte!(34_u8)
end

pub def quote(val: Str) -> String
  len = val.size.to_int
  needs = false
  i = 0
  while i < len
    b = val.byte_at(i)
    if b == 44_u8 || b == 34_u8 || b == 10_u8 || b == 13_u8
      needs = true
      break
    end
    i += 1
  end
  return val.to_string unless needs

  buf = StringBuf.with_capacity((len + 4).to_u64)
  write_quoted_with!(mut buf, val, 44_u8)
  buf.freeze
end

pub def join_row(fields: Array[String]) -> String
  buf = StringBuf.with_capacity(fields.size * 16 + 16)
  n = fields.size.to_int
  i = 0
  while i < n
    if i > 0
      buf.push_byte!(44_u8)
    end
    write_quoted_with!(mut buf, fields[i].as_str, 44_u8)
    i += 1
  end
  buf.freeze
end

pub def join_row_with(fields: Array[String], sep: Str) -> String
  sep_byte = if sep.size.to_int > 0 then sep.byte_at(0) else 44_u8 end
  buf = StringBuf.with_capacity(fields.size * 16 + 16)
  n = fields.size.to_int
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    write_quoted_with!(mut buf, fields[i].as_str, sep_byte)
    i += 1
  end
  buf.freeze
end

pub def write_row_with![W: Writer](mut w: W, cols: Array[String], sep: Str) -> Result[Unit, IoError]
  sep_byte = if sep.size.to_int > 0 then sep.byte_at(0) else 44_u8 end
  buf = StringBuf.with_capacity(cols.size * 16 + 17)
  n = cols.size.to_int
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    write_quoted_with!(mut buf, cols[i].as_str, sep_byte)
    i += 1
  end
  buf.push_byte!(10_u8)
  line = buf.freeze
  try write_all!(mut w, line.as_bytes)
  Ok(Unit)
end

pub def write_row![W: Writer](mut w: W, cols: Array[String]) -> Result[Unit, IoError]
  buf = StringBuf.with_capacity(cols.size * 16 + 17)
  n = cols.size.to_int
  i = 0
  while i < n
    if i > 0
      buf.push_byte!(44_u8)
    end
    write_quoted_with!(mut buf, cols[i].as_str, 44_u8)
    i += 1
  end
  buf.push_byte!(10_u8)
  line = buf.freeze
  try write_all!(mut w, line.as_bytes)
  Ok(Unit)
end

pub struct CsvBuilder
  buf: StringBuf
  row_count: Int64
end

impl CsvBuilder
  pub def new -> CsvBuilder
    CsvBuilder.new(buf: StringBuf.with_capacity(256), row_count: 0)
  end

  pub def row!(fields: Array[String])
    n = fields.size.to_int
    i = 0
    while i < n
      if i > 0
        @buf.push_byte!(44_u8)
      end
      write_quoted_with!(mut @buf, fields[i].as_str, 44_u8)
      i += 1
    end
    @buf.push_byte!(10_u8)
    @row_count += 1
  end

  pub def build! -> String
    @buf.freeze
  end
end
