# Demantoid Standard Library — Formatting (Radix, Grouping, Padding, Bytes, Scientific & Tables)

module StdFmt
import std.unicode

# ============================================================
# Verified Formatting Bound Kernels (Lean 4 Proved)
# ============================================================

pub verified total def fmt_pad_needed(cur_width: Int64, target_width: Int64) -> res: Int64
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

pub verified total def fmt_center_left_pad(missing: Int64) -> res: Int64
  requires missing >= 0 && missing <= 1000000000
  ensures  res >= 0 && res <= missing

  missing / 2
end

pub verified total def fmt_group_sep_count(digits: Int64) -> res: Int64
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
# Radix Formatting (Hex, Binary, Octal)
# ============================================================

def fmt_radix_u64(n: UInt64, base: UInt64, upper: Bool) -> String
  return "0" if n == 0_u64
  digits = Array[UInt8].with_capacity(64_u64)
  v = n
  while v > 0_u64
    rem = (v % base).to_u8
    ch = if rem < 10_u8
      48_u8 + rem
    elsif upper
      55_u8 + rem
    else
      87_u8 + rem
    end
    digits.push!(ch)
    v = v / base
  end
  buf = StringBuf.with_capacity(digits.size)
  i = digits.size.to_int - 1
  while i >= 0
    buf.push_byte!(digits[i])
    i -= 1
  end
  buf.freeze
end

pub def fmt_hex_u64(n: UInt64) -> String
  fmt_radix_u64(n, 16_u64, false)
end

pub def fmt_hex_upper_u64(n: UInt64) -> String
  fmt_radix_u64(n, 16_u64, true)
end

pub def fmt_bin_u64(n: UInt64) -> String
  fmt_radix_u64(n, 2_u64, false)
end

pub def fmt_oct_u64(n: UInt64) -> String
  fmt_radix_u64(n, 8_u64, false)
end

# ============================================================
# Integer Thousands Grouping
# ============================================================

pub def fmt_int_grouped(n: Int64, sep: Str) -> String
  raw = "#{n}"
  rlen = raw.size.to_int
  neg = rlen > 0 && raw.byte_at(0) == 45_u8
  digits = if neg then raw.slice(1, rlen) else raw.as_str end
  dlen = digits.size.to_int
  return raw if dlen <= 3 || sep.empty?

  seps = fmt_group_sep_count(dlen)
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

# ============================================================
# UTF-8 Display-Width Aware Padding & Alignment
# ============================================================

def fmt_append_pad!(mut buf: StringBuf, missing: Int64, pad: Str)
  return if missing <= 0
  p = if pad.empty? then " " else pad end
  pw = utf8_display_width(p)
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

pub def fmt_pad_left(s: Str, width: Int64, pad: Str) -> String
  w = utf8_display_width(s)
  missing = fmt_pad_needed(w, width)
  return s.to_string if missing == 0
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  fmt_append_pad!(mut buf, missing, pad)
  buf << s
  buf.freeze
end

pub def fmt_pad_right(s: Str, width: Int64, pad: Str) -> String
  w = utf8_display_width(s)
  missing = fmt_pad_needed(w, width)
  return s.to_string if missing == 0
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  buf << s
  fmt_append_pad!(mut buf, missing, pad)
  buf.freeze
end

pub def fmt_center(s: Str, width: Int64, pad: Str) -> String
  w = utf8_display_width(s)
  missing = fmt_pad_needed(w, width)
  return s.to_string if missing == 0
  left_n = fmt_center_left_pad(missing)
  right_n = missing - left_n
  buf = StringBuf.with_capacity((s.size.to_int + missing * 4).to_u64)
  fmt_append_pad!(mut buf, left_n, pad)
  buf << s
  fmt_append_pad!(mut buf, right_n, pad)
  buf.freeze
end

# ============================================================
# Human-Readable Byte Sizes (IEC Binary Units: KiB, MiB, GiB...)
# ============================================================

pub def fmt_bytes_human(n: Int64) -> String
  neg = n < 0
  abs_f = if neg then (-n).to_f64 else n.to_f64 end
  prefix = if neg then "-" else "" end

  if abs_f < 1024.0
    if neg
      return "-#{-n} B"
    else
      return "#{n} B"
    end
  end

  val = abs_f / 1024.0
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

  "#{prefix}#{Math.fmt_f64(val, 2)} #{unit}"
end

# ============================================================
# Scientific Notation Formatting for Float64
# ============================================================

pub def fmt_sci_f64(v: Float64, prec: Int64) -> String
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
    return "#{sign_str}#{Math.fmt_f64(0.0, p)}e+00"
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

  # Check rounding carry (e.g. 9.999 with prec 2 rounds to 10.00 -> 1.00e+...)
  mant_s = Math.fmt_f64(x, p)
  if mant_s.size.to_int >= 2 && mant_s.byte_at(0) == 49_u8 && mant_s.byte_at(1) == 48_u8
    x = x / 10.0
    exp += 1
    mant_s = Math.fmt_f64(x, p)
  end

  exp_sign = if exp < 0 then "-" else "+" end
  abs_exp = if exp < 0 then -exp else exp end
  exp_s = if abs_exp < 10 then "0#{abs_exp}" else "#{abs_exp}" end

  "#{sign_str}#{mant_s}e#{exp_sign}#{exp_s}"
end

# ============================================================
# Formatted ASCII Table Builder
# ============================================================

def fmt_table_border!(mut buf: StringBuf, widths: Array[Int64])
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

def fmt_table_row!(mut buf: StringBuf, cells: Array[String], widths: Array[Int64])
  ncols = widths.size.to_int
  n_cells = cells.size.to_int
  buf.push_byte!(124_u8) # '|'
  c = 0
  while c < ncols
    cell = if c < n_cells then cells[c].as_str else "" end
    buf.push_byte!(32_u8)
    buf << fmt_pad_right(cell, widths[c], " ")
    buf.push_byte!(32_u8)
    buf.push_byte!(124_u8) # '|'
    c += 1
  end
  buf.push_byte!(10_u8)
end

pub def fmt_table(headers: Array[String], rows: Array[Array[String]]) -> String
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
    w = if c < headers.size.to_int then utf8_display_width(headers[c]) else 0 end
    widths.push!(w)
    c += 1
  end

  r = 0
  while r < nrows
    row = rows[r]
    rc = row.size.to_int
    c = 0
    while c < rc
      w = utf8_display_width(row[c])
      if w > widths[c]
        widths[c] = w
      end
      c += 1
    end
    r += 1
  end

  buf = StringBuf.with_capacity(256_u64)
  fmt_table_border!(mut buf, widths)
  if headers.size.to_int > 0
    fmt_table_row!(mut buf, headers, widths)
    fmt_table_border!(mut buf, widths)
  end
  r = 0
  while r < nrows
    fmt_table_row!(mut buf, rows[r], widths)
    r += 1
  end
  fmt_table_border!(mut buf, widths)
  buf.freeze
end
