# Demantoid Standard Library — ANSI Terminal Styling, Progress Bars & Tables (Verified Math)

module StdAnsi

# ============================================================
# Verified Progress Bar Arithmetic (Lean 4)
# ============================================================

pub verified total def progress_percent(done: Int64, total: Int64) -> res: Int64
  requires done >= 0 && total > 0 && done <= 1000000000000
  ensures  res >= 0 && res <= 100

  p = (done * 100) / total
  if done >= total
    100
  else
    if p < 0
      0
    else
      if p > 100 then 100 else p end
    end
  end
end

pub verified total def progress_filled_cols(done: Int64, total: Int64, width: Int64) -> res: Int64
  requires done >= 0 && total > 0 && width >= 0 && done <= 1000000000 && width <= 10000
  ensures  res >= 0 && res <= width

  f = (done * width) / total
  if done >= total
    width
  else
    if f < 0
      0
    else
      if f > width then width else f end
    end
  end
end

pub verified total def ansi_clamp_u8(v: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  if v < 0
    0
  else
    if v > 255 then 255 else v end
  end
end

# ============================================================
# ANSI SGR Styling & Escape Stripping
# ============================================================

pub def ansi_wrap(code: Str, text: Str) -> String
  buf = StringBuf.with_capacity(text.size + code.size + 8)
  buf.push_byte!(27_u8)
  buf.push_byte!(91_u8)
  buf << code
  buf.push_byte!(109_u8)
  buf << text
  buf.push_byte!(27_u8)
  buf << "[0m"
  buf.freeze
end

pub def ansi_bold(text: Str) -> String
  ansi_wrap("1", text)
end

pub def ansi_dim(text: Str) -> String
  ansi_wrap("2", text)
end

pub def ansi_italic(text: Str) -> String
  ansi_wrap("3", text)
end

pub def ansi_underline(text: Str) -> String
  ansi_wrap("4", text)
end

pub def ansi_inverse(text: Str) -> String
  ansi_wrap("7", text)
end

pub def ansi_strike(text: Str) -> String
  ansi_wrap("9", text)
end

pub def ansi_black(text: Str) -> String
  ansi_wrap("30", text)
end

pub def ansi_red(text: Str) -> String
  ansi_wrap("31", text)
end

pub def ansi_green(text: Str) -> String
  ansi_wrap("32", text)
end

pub def ansi_yellow(text: Str) -> String
  ansi_wrap("33", text)
end

pub def ansi_blue(text: Str) -> String
  ansi_wrap("34", text)
end

pub def ansi_magenta(text: Str) -> String
  ansi_wrap("35", text)
end

pub def ansi_cyan(text: Str) -> String
  ansi_wrap("36", text)
end

pub def ansi_white(text: Str) -> String
  ansi_wrap("37", text)
end

pub def ansi_bright_black(text: Str) -> String
  ansi_wrap("90", text)
end

pub def ansi_bright_red(text: Str) -> String
  ansi_wrap("91", text)
end

pub def ansi_bright_green(text: Str) -> String
  ansi_wrap("92", text)
end

pub def ansi_bright_yellow(text: Str) -> String
  ansi_wrap("93", text)
end

pub def ansi_bright_blue(text: Str) -> String
  ansi_wrap("94", text)
end

pub def ansi_bright_magenta(text: Str) -> String
  ansi_wrap("95", text)
end

pub def ansi_bright_cyan(text: Str) -> String
  ansi_wrap("96", text)
end

pub def ansi_bright_white(text: Str) -> String
  ansi_wrap("97", text)
end

pub def ansi_fg256(color: Int64, text: Str) -> String
  c = ansi_clamp_u8(color)
  ansi_wrap("38;5;#{c}", text)
end

pub def ansi_bg256(color: Int64, text: Str) -> String
  c = ansi_clamp_u8(color)
  ansi_wrap("48;5;#{c}", text)
end

pub def ansi_rgb(r: Int64, g: Int64, b: Int64, text: Str) -> String
  cr = ansi_clamp_u8(r)
  cg = ansi_clamp_u8(g)
  cb = ansi_clamp_u8(b)
  ansi_wrap("38;2;#{cr};#{cg};#{cb}", text)
end

pub def ansi_bg_rgb(r: Int64, g: Int64, b: Int64, text: Str) -> String
  cr = ansi_clamp_u8(r)
  cg = ansi_clamp_u8(g)
  cb = ansi_clamp_u8(b)
  ansi_wrap("48;2;#{cr};#{cg};#{cb}", text)
end

# Elimina todas las secuencias ANSI CSI (`ESC [ ... <final>`) de `text`
pub def ansi_strip(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(text.size)
  i = 0
  while i < len
    b = text.byte_at(i)
    if b == 27_u8 && i + 1 < len && text.byte_at(i + 1) == 91_u8
      i += 2
      while i < len
        c = text.byte_at(i)
        i += 1
        # Final byte of CSI sequence is in 0x40..0x7E ('@'..'~')
        break if c >= 64_u8 && c <= 126_u8
      end
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf.freeze
end

# ============================================================
# Progress Bar Renderer
# ============================================================

pub def progress_bar(done: Int64, total: Int64, width: Int64) -> String
  w = if width <= 0 then 20 else if width > 10000 then 10000 else width end end
  d = if done < 0 then 0 else done end
  t = if total <= 0 then 1 else total end
  d_clamped = if d > t then t else d end
  filled = progress_filled_cols(d_clamped, t, w)
  pct = progress_percent(d_clamped, t)
  buf = StringBuf.with_capacity((w + 12).to_u64)
  buf.push_byte!(91_u8)
  i = 0
  while i < filled
    buf.push_byte!(35_u8)
    i += 1
  end
  while i < w
    buf.push_byte!(45_u8)
    i += 1
  end
  buf << "] #{pct}%"
  buf.freeze
end

# ============================================================
# Auto-Sized Terminal TableBuilder (ANSI-aware column widths)
# ============================================================

def ansi_visible_len(s: Str) -> Int64
  len = s.size.to_int
  vis = 0
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 27_u8 && i + 1 < len && s.byte_at(i + 1) == 91_u8
      i += 2
      while i < len
        c = s.byte_at(i)
        i += 1
        break if c >= 64_u8 && c <= 126_u8
      end
    else
      vis += 1
      i += 1
    end
  end
  vis
end

pub struct TableBuilder
  headers: Array[String]
  cells: Array[String]
  row_lens: Array[Int64]
  num_cols: Int64
end

impl TableBuilder
  pub def new -> TableBuilder
    TableBuilder.new(
      headers: Array[String].new,
      cells: Array[String].new,
      row_lens: Array[Int64].new,
      num_cols: 0
    )
  end

  pub def header!(cols: Array[String])
    @headers.clear!
    n = cols.size.to_int
    i = 0
    while i < n
      @headers.push!(cols[i].to_string)
      i += 1
    end
    if n > @num_cols
      @num_cols = n
    end
  end

  pub def row!(cols: Array[String])
    n = cols.size.to_int
    i = 0
    while i < n
      @cells.push!(cols[i].to_string)
      i += 1
    end
    @row_lens.push!(n)
    if n > @num_cols
      @num_cols = n
    end
  end

  pub def render -> String
    return "" if @num_cols <= 0

    # Calcular anchos máximos por columna (ignorando códigos ANSI)
    widths = Array[Int64].with_capacity(@num_cols.to_u64)
    c = 0
    while c < @num_cols
      widths.push!(0)
      c += 1
    end

    hn = @headers.size.to_int
    c = 0
    while c < hn
      w = ansi_visible_len(@headers[c].as_str)
      if w > widths[c]
        widths[c] = w
      end
      c += 1
    end

    nrows = @row_lens.size.to_int
    r = 0
    off = 0
    while r < nrows
      rl = @row_lens[r]
      c = 0
      while c < rl
        w = ansi_visible_len(@cells[off + c].as_str)
        if w > widths[c]
          widths[c] = w
        end
        c += 1
      end
      off += rl
      r += 1
    end

    buf = StringBuf.with_capacity(256)

    # Renderizar encabezados + separador si hay headers
    if hn > 0
      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        cell = if c < hn then @headers[c].as_str else "" end
        pad = widths[c] - ansi_visible_len(cell)
        buf.push_byte!(32_u8)
        buf << cell
        p = 0
        while p < pad
          buf.push_byte!(32_u8)
          p += 1
        end
        buf << " |"
        c += 1
      end
      buf.push_byte!(10_u8)

      # Separador |---|---|
      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        d = 0
        dash_n = widths[c] + 2
        while d < dash_n
          buf.push_byte!(45_u8)
          d += 1
        end
        buf.push_byte!(124_u8)
        c += 1
      end
      buf.push_byte!(10_u8)
    end

    # Renderizar filas de datos
    r = 0
    off = 0
    while r < nrows
      rl = @row_lens[r]
      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        cell = if c < rl then @cells[off + c].as_str else "" end
        pad = widths[c] - ansi_visible_len(cell)
        buf.push_byte!(32_u8)
        buf << cell
        p = 0
        while p < pad
          buf.push_byte!(32_u8)
          p += 1
        end
        buf << " |"
        c += 1
      end
      buf.push_byte!(10_u8)
      off += rl
      r += 1
    end

    buf.freeze
  end
end
