# Demantoid Standard Library — Text Formatting
# Radix formatting, fixed/scientific floats, IEC byte sizes, Unicode display-width padding,
# Printable joining, key-value formatting, and ASCII tables.

module StdTextFmt

import std.prelude
import std.text.unicode

# ============================================================
# Verified Formatting Bound Kernels (Formally Verified)
# ============================================================

pub verified total def pad_needed(cur_width: Int64, target_width: Int64) -> res: Int64
  requires cur_width >= 0 && cur_width <= 1000000000
  requires target_width >= 0 && target_width <= 1000000000
  ensures  res >= 0
  ensures  cur_width >= target_width ==> res == 0
  ensures  cur_width < target_width ==> res == target_width - cur_width

  if cur_width >= target_width
    0
  else
    target_width - cur_width
  end
end

pub verified total def group_sep_count(digits: Int64) -> res: Int64
  requires digits >= 0 && digits <= 1000000000
  ensures  res >= 0
  ensures  digits <= 3 ==> res == 0

  if digits <= 3
    0
  else
    (digits - 1) / 3
  end
end

# ============================================================
# Radix & Numeric Formatting
# ============================================================

def radix_u64(n: UInt64, base: UInt64, upper: Bool) -> String
  return "0" if n == 0_u64
  b = if base < 2_u64 || base > 36_u64 then 10_u64 else base end
  digits = Array[UInt8].with_capacity(64_u64)
  v = n
  while v > 0_u64
    rem = (v % b).to_u8
    ch = if rem < 10_u8
      48_u8 + rem
    elsif upper
      55_u8 + rem
    else
      87_u8 + rem
    end
    digits.push!(ch)
    v = v / b
  end
  buf = StringBuf.with_capacity(digits.size)
  i = digits.size.to_int - 1
  while i >= 0
    buf.push_byte!(digits[i])
    i -= 1
  end
  buf.freeze
end

pub def int_radix(n: Int64, base: Int64) -> String
  b = if base < 2 || base > 36 then 10_u64 else base.to_u64 end
  return "0" if n == 0
  if n < 0
    mag = (-(n + 1)).to_u64 + 1_u64
    body = radix_u64(mag, b, false)
    buf = StringBuf.with_capacity(body.size + 1_u64)
    buf.push_byte!(45_u8)
    buf << body
    return buf.freeze
  end
  radix_u64(n.to_u64, b, false)
end

pub def hex_u64(n: UInt64, upper: Bool) -> String
  radix_u64(n, 16_u64, upper)
end

pub def bin_u64(n: UInt64) -> String
  radix_u64(n, 2_u64, false)
end

pub def oct_u64(n: UInt64) -> String
  radix_u64(n, 8_u64, false)
end

pub def float_fixed(v: Float64, prec: Int64) -> String
  return "NaN" if Math.nan?(v)
  if !Math.finite?(v)
    return "-Inf" if v < 0.0
    return "Inf"
  end
  p = if prec < 0 then 0 else prec end
  Math.fmt_f64(v, p.to_i32)
end

pub def int_grouped(n: Int64, sep: Str) -> String
  raw = "#{n}"
  rlen = raw.size.to_int
  neg = rlen > 0 && raw.byte_at(0) == 45_u8
  digits = if neg then raw.slice(1, rlen) else raw.as_str end
  dlen = digits.size.to_int
  return raw if dlen <= 3 || sep.empty?

  seps = group_sep_count(dlen)
  buf = StringBuf.with_capacity((rlen + seps * sep.size.to_int).to_u64)
  if neg
    buf.push_byte!(45_u8)
  end
  first_group = dlen % 3
  if first_group == 0
    first_group = 3
  end
  i = 0
  while i < dlen
    if i > 0 && ((i - first_group) % 3) == 0 && i >= first_group
      buf << sep
    end
    buf.push_byte!(digits.byte_at(i))
    i += 1
  end
  buf.freeze
end

pub def bytes_human(bytes: UInt64) -> String
  if bytes < 1024_u64
    return "#{bytes} B"
  end

  val = bytes.to_f64 / 1024.0
  unit = "KiB"
  if val >= 1024.0
    val = val / 1024.0
    unit = "MiB"
  end
  if val >= 1024.0
    val = val / 1024.0
    unit = "GiB"
  end
  if val >= 1024.0
    val = val / 1024.0
    unit = "TiB"
  end
  if val >= 1024.0
    val = val / 1024.0
    unit = "PiB"
  end
  if val >= 1024.0
    val = val / 1024.0
    unit = "EiB"
  end

  "#{Math.fmt_f64(val, 2_i32)} #{unit}"
end

pub def sci_f64(v: Float64, prec: Int64) -> String
  return "NaN" if Math.nan?(v)
  if !Math.finite?(v)
    return "-Inf" if v < 0.0
    return "Inf"
  end

  p = if prec < 0 then 0 else prec end
  neg = v < 0.0
  x = if neg then -v else v end
  sign_str = if neg then "-" else "" end

  if x == 0.0
    return "#{sign_str}#{Math.fmt_f64(0.0, p.to_i32)}e+00"
  end

  exp = 0
  while x >= 10.0
    x = x / 10.0
    exp += 1
  end
  while x < 1.0
    x = x * 10.0
    exp -= 1
  end

  mant_s = Math.fmt_f64(x, p.to_i32)
  if mant_s.size.to_int >= 2 && mant_s.byte_at(0) == 49_u8 && mant_s.byte_at(1) == 48_u8
    x = x / 10.0
    exp += 1
    mant_s = Math.fmt_f64(x, p.to_i32)
  end

  exp_sign = if exp < 0 then "-" else "+" end
  abs_exp = if exp < 0 then -exp else exp end
  exp_s = if abs_exp < 10 then "0#{abs_exp}" else "#{abs_exp}" end

  "#{sign_str}#{mant_s}e#{exp_sign}#{exp_s}"
end

# ============================================================
# Unicode Display-Width Aware Padding & Alignment
# ============================================================

def append_pad!(mut buf: StringBuf, missing: Int64, ch: Str)
  return if missing <= 0
  p = if ch.empty? then " " else ch end
  pw = unicode.display_width(p)
  step_w = if pw <= 0 then 1 else pw end
  rem = missing
  while rem >= step_w
    buf << p
    rem -= step_w
  end
  while rem > 0
    buf.push_byte!(32_u8)
    rem -= 1
  end
end

pub def pad_left(s: Str, width: Int64, ch: Str) -> String
  w = unicode.display_width(s)
  missing = pad_needed(w, width)
  return s.to_string if missing == 0
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  append_pad!(mut buf, missing, ch)
  buf << s
  buf.freeze
end

pub def pad_right(s: Str, width: Int64, ch: Str) -> String
  w = unicode.display_width(s)
  missing = pad_needed(w, width)
  return s.to_string if missing == 0
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  buf << s
  append_pad!(mut buf, missing, ch)
  buf.freeze
end

pub def pad_center(s: Str, width: Int64, ch: Str) -> String
  w = unicode.display_width(s)
  missing = pad_needed(w, width)
  return s.to_string if missing == 0
  left_n = missing / 2
  right_n = missing - left_n
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  append_pad!(mut buf, left_n, ch)
  buf << s
  append_pad!(mut buf, right_n, ch)
  buf.freeze
end

# ============================================================
# Printable Joining, Structured KV & ASCII Table
# ============================================================

pub def join_printable[T: Printable](items: Array[T], sep: Str) -> String
  n = items.size.to_int
  return "" if n == 0
  buf = StringBuf.with_capacity((n * 8).to_u64)
  i = 0
  while i < n
    if i > 0
      buf << sep
    end
    buf << items[i].to_s
    i += 1
  end
  buf.freeze
end

pub def write_kv!(mut buf: StringBuf, k: Str, v: Str)
  buf << k
  buf.push_byte!(61_u8) # '='
  buf << v
end

def table_border!(mut buf: StringBuf, widths: Array[Int64])
  ncols = widths.size.to_int
  buf.push_byte!(43_u8) # '+'
  c = 0
  while c < ncols
    w = widths[c] + 2
    j = 0
    while j < w
      buf.push_byte!(45_u8) # '-'
      j += 1
    end
    buf.push_byte!(43_u8) # '+'
    c += 1
  end
  buf.push_byte!(10_u8)
end

def table_row!(mut buf: StringBuf, cells: Array[String], widths: Array[Int64])
  ncols = widths.size.to_int
  n_cells = cells.size.to_int
  buf.push_byte!(124_u8) # '|'
  c = 0
  while c < ncols
    cell = if c < n_cells then cells[c].as_str else "" end
    buf.push_byte!(32_u8)
    buf << pad_right(cell, widths[c], " ")
    buf.push_byte!(32_u8)
    buf.push_byte!(124_u8) # '|'
    c += 1
  end
  buf.push_byte!(10_u8)
end

pub def table(headers: Array[String], rows: Array[Array[String]]) -> String
  ncols = headers.size.to_int
  nrows = rows.size.to_int
  r = 0
  while r < nrows
    rc = rows[r].size.to_int
    if rc > ncols
      ncols = rc
    end
    r += 1
  end
  return "" if ncols == 0

  widths = Array[Int64].with_capacity(ncols.to_u64)
  c = 0
  while c < ncols
    w = if c < headers.size.to_int then unicode.display_width(headers[c]) else 0 end
    widths.push!(w)
    c += 1
  end

  r = 0
  while r < nrows
    row = rows[r]
    rc = row.size.to_int
    c = 0
    while c < rc
      w = unicode.display_width(row[c])
      if w > widths[c]
        widths[c] = w
      end
      c += 1
    end
    r += 1
  end

  buf = StringBuf.with_capacity(256_u64)
  table_border!(mut buf, widths)
  if headers.size.to_int > 0
    table_row!(mut buf, headers, widths)
    table_border!(mut buf, widths)
  end
  r = 0
  while r < nrows
    table_row!(mut buf, rows[r], widths)
    r += 1
  end
  table_border!(mut buf, widths)
  buf.freeze
end
