# Demantoid Standard Library — CSV (RFC 4180 Multiline Parser, Typed Columns & Builder)
# Quote-aware multiline RFC 4180 scanning, zero-copy row lookup, single-pass quoting,
# typed column extraction (Str/Float64/Int64) and streaming CsvBuilder.

module StdCsv

# Strips optional UTF-8 BOM (0xEF 0xBB 0xBF) from CSV input (zero-copy!)
pub def csv_strip_bom(text: Str) -> Str
  if text.size.to_int >= 3 && text.byte_at(0) == 0xEF_u8 && text.byte_at(1) == 0xBB_u8 && text.byte_at(2) == 0xBF_u8
    text.slice(3, text.size)
  else
    text
  end
end

# Scans from `start` to the end of the current RFC 4180 record (index of unquoted '\n' or len)
# 100% SIMD memchr driven: counts '"' parity via index_of('"') so even quoted single-line rows
# avoid per-byte scanning completely, while preserving full multiline quoted RFC 4180 support!
def csv_next_row_end(text: Str, start: Int64) -> Int64
  len = text.size.to_int
  cur = start
  in_quotes = false
  while cur < len
    nl = text.slice(cur, len).index_of('\n')
    cand_end = if nl < 0 then len else cur + nl end
    # Count '"' inside [cur, cand_end) via SIMD memchr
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

def csv_trim_cr(raw: Str) -> Str
  rlen = raw.size.to_int
  if rlen > 0 && raw.byte_at(rlen - 1) == 13_u8
    raw.slice(0, rlen - 1)
  else
    raw
  end
end

# Unescapes a quoted CSV field interior (already stripped of outer quotes)
def csv_unescape_quoted(inner: Str) -> String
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

# Extracts a single field `target_col` from an already-sliced record with 0 StringBuf on unquoted cells
def csv_extract_field_with(line: Str, target_col: Int64, sep_byte: UInt8) -> String
  return "" if target_col < 0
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
          return csv_unescape_quoted(inner)
        else
          return inner.to_string
        end
      else
        if is_comma
          comma = line.slice(i, len).index_of(',')
          end_p = if comma < 0 then len else i + comma end
          return line.slice(i, end_p).to_string
        end
        start_u = i
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
        return line.slice(start_u, i).to_string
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

  ""
end

# Zero-copy header column index lookup with configurable delimiter
def csv_find_header_col_with(header_line: Str, column_name: Str, sep_byte: UInt8) -> Int64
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
        if csv_unescape_quoted(inner).trim == column_name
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

# Zero-copy header column index lookup (comma separator)
def csv_find_header_col(header_line: Str, column_name: Str) -> Int64
  csv_find_header_col_with(header_line, column_name, 44_u8)
end

# Quote-aware RFC 4180 record splitter (handles embedded newlines inside quoted fields + UTF-8 BOM)
pub def csv_rows(text: Str) -> Array[String]
  src = csv_strip_bom(text)
  rows = Array[String].new
  pos = 0
  len = src.size.to_int
  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      rows.push!(line.to_string)
    end
    break if row_end >= len
    pos = row_end + 1
  end
  rows
end

# Zero-copy count of non-blank RFC 4180 rows
pub def csv_row_count(text: Str) -> Int64
  src = csv_strip_bom(text)
  count = 0
  pos = 0
  len = src.size.to_int
  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      count += 1
    end
    break if row_end >= len
    pos = row_end + 1
  end
  count
end

# Parsea una fila CSV con separador arbitrario (`sep_byte`, ej. 44 = ',' o 59 = ';')
pub def csv_parse_row_with(line: Str, sep_byte: UInt8) -> Array[String]
  fields = Array[String].new
  len = line.size.to_int
  i = 0
  is_comma = sep_byte == 44_u8

  while i <= len
    if i < len && line.byte_at(i) == 34_u8
      # Campo entrecomillado "..."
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
      fields.push!(if has_escaped then csv_unescape_quoted(inner) else inner.to_string end)
      if i < len && line.byte_at(i) == 34_u8
        i += 1
      end
      # Avanzar hasta el próximo separador
      if is_comma
        comma = line.slice(i, len).index_of(',')
        i = if comma < 0 then len else i + comma end
      else
        while i < len && line.byte_at(i) != sep_byte
          i += 1
        end
      end
    else
      # Campo sin comillas (0 StringBuf alloc!)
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

# Parsea una fila CSV separada por comas `,`
pub def csv_parse_row(line: Str) -> Array[String]
  csv_parse_row_with(line, 44_u8)
end

# Zero-copy row lookup with custom delimiter byte
pub def csv_cell_with(text: Str, row_idx: Int64, col_idx: Int64, sep_byte: UInt8) -> String
  return "" if row_idx < 0 || col_idx < 0
  src = csv_strip_bom(text)
  pos = 0
  len = src.size.to_int
  cur = 0
  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if cur == row_idx
        return csv_extract_field_with(line, col_idx, sep_byte)
      end
      cur += 1
    end
    break if row_end >= len
    pos = row_end + 1
  end
  ""
end

# Zero-copy row lookup: scans to `row_idx` without allocating intermediate rows
pub def csv_cell(text: Str, row_idx: Int64, col_idx: Int64) -> String
  csv_cell_with(text, row_idx, col_idx, 44_u8)
end

# Zero-copy header + data row lookup with custom delimiter byte (0-based `data_row_idx` after header)
pub def csv_get_by_header_with(text: Str, data_row_idx: Int64, column_name: Str, sep_byte: UInt8) -> String
  return "" if data_row_idx < 0
  src = csv_strip_bom(text)
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false
  cur_data = 0

  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = csv_find_header_col_with(line, column_name, sep_byte)
        return "" if target_col < 0
        found_header = true
      else
        if cur_data == data_row_idx
          return csv_extract_field_with(line, target_col, sep_byte)
        end
        cur_data += 1
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  ""
end

# Zero-copy header + data row lookup (0-based `data_row_idx` after header)
pub def csv_get_by_header(text: Str, data_row_idx: Int64, column_name: Str) -> String
  csv_get_by_header_with(text, data_row_idx, column_name, 44_u8)
end

# Returns trimmed header column names from the first non-blank row using custom delimiter byte
pub def csv_headers_with(text: Str, sep_byte: UInt8) -> Array[String]
  src = csv_strip_bom(text)
  pos = 0
  len = src.size.to_int
  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      raw = csv_parse_row_with(line, sep_byte)
      n = raw.size.to_int
      out = Array[String].with_capacity(n)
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

# Returns trimmed header column names from the first non-blank row
pub def csv_headers(text: Str) -> Array[String]
  csv_headers_with(text, 44_u8)
end

# Extracts all data cells in `col_name` using custom delimiter byte
pub def csv_column_str_with(text: Str, col_name: Str, sep_byte: UInt8) -> Array[String]
  src = csv_strip_bom(text)
  out = Array[String].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = csv_find_header_col_with(line, col_name, sep_byte)
        return out if target_col < 0
        found_header = true
      else
        out.push!(csv_extract_field_with(line, target_col, sep_byte))
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

# Extracts all data cells in `col_name` as `Array[String]`
pub def csv_column_str(text: Str, col_name: Str) -> Array[String]
  csv_column_str_with(text, col_name, 44_u8)
end

# Extracts all data cells in `col_name` parsed as `Float64`
pub def csv_column_f64(text: Str, col_name: Str) -> Array[Float64]
  src = csv_strip_bom(text)
  out = Array[Float64].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = csv_find_header_col(line, col_name)
        return out if target_col < 0
        found_header = true
      else
        cell = csv_extract_field_with(line, target_col, 44_u8)
        out.push!(cell.trim.to_f64)
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

# Extracts all data cells in `col_name` parsed as `Int64`
pub def csv_column_i64(text: Str, col_name: Str) -> Array[Int64]
  src = csv_strip_bom(text)
  out = Array[Int64].new
  pos = 0
  len = src.size.to_int
  target_col = -1
  found_header = false

  while pos < len
    row_end = csv_next_row_end(src, pos)
    line = csv_trim_cr(src.slice(pos, row_end))
    if !line.blank?
      if !found_header
        target_col = csv_find_header_col(line, col_name)
        return out if target_col < 0
        found_header = true
      else
        cell = csv_extract_field_with(line, target_col, 44_u8)
        out.push!(cell.trim.to_i64)
      end
    end
    break if row_end >= len
    pos = row_end + 1
  end
  out
end

# Single-pass streaming RFC 4180 field writer with custom separator byte
def csv_write_quoted_with!(mut buf: StringBuf, val: Str, sep_byte: UInt8)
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

# Single-pass streaming RFC 4180 field writer (comma separator)
pub def csv_write_quoted!(mut buf: StringBuf, val: Str)
  csv_write_quoted_with!(mut buf, val, 44_u8)
end

# Escapa y entrecomilla un valor si contiene comas, comillas o saltos de línea (single-pass check)
pub def csv_quote(val: Str) -> String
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

  buf = StringBuf.with_capacity(len + 4)
  csv_write_quoted_with!(mut buf, val, 44_u8)
  buf.freeze
end

# Convierte un Array[String] en una fila CSV válida con escapado RFC 4180 (0 temp Strings)
pub def csv_join_row(fields: Array[String]) -> String
  buf = StringBuf.with_capacity(fields.size * 16 + 16)
  n = fields.size.to_int
  i = 0
  while i < n
    if i > 0
      buf.push_byte!(44_u8)
    end
    csv_write_quoted!(mut buf, fields[i])
    i += 1
  end
  buf.freeze
end

# Joins an Array[String] with a custom separator string (e.g. ";" or "\t")
pub def csv_join_row_with(fields: Array[String], sep: Str) -> String
  sep_byte = if sep.size.to_int > 0 then sep.byte_at(0) else 44_u8 end
  buf = StringBuf.with_capacity(fields.size * 16 + 16)
  n = fields.size.to_int
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    csv_write_quoted_with!(mut buf, fields[i], sep_byte)
    i += 1
  end
  buf.freeze
end

# Streaming RFC 4180 CSV Builder (0 temporary Strings per field)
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
      csv_write_quoted!(mut @buf, fields[i])
      i += 1
    end
    @buf.push_byte!(10_u8)
    @row_count += 1
  end

  pub def build! -> String
    @buf.freeze
  end
end
