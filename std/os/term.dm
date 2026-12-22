# Demantoid Standard Library — Terminal / TTY, ANSI Styling, Progress Bar & Unicode TableBuilder
# Consolidates TTY introspection, cursor/screen escapes, ANSI SGR styling, verified progress bar
# math, and Unicode display-width-aligned tables via `std.text.unicode`.

module StdOsTerm

import std.prelude
import std.os
import std.text.unicode

extern_spec("dm_rt")
  def term_rt_isatty(fd: Int32) -> Bool as "dm_os_isatty"
  def term_rt_cols -> Int64 as "dm_os_term_cols"
  def term_rt_rows -> Int64 as "dm_os_term_rows"
end

# ============================================================
# 1. Verified Geometry, Color & Progress Bar Kernels (Lean 4)
# ============================================================

pub verified total def clamp_coord(pos: Int64) -> res: Int64
  ensures res >= 1 && res <= 9999

  if pos < 1
    1
  else
    if pos > 9999 then 9999 else pos end
  end
end

pub verified total def effective_dim(detected: Int64, fallback: Int64) -> res: Int64
  requires fallback > 0
  ensures  res > 0

  if detected > 0
    detected
  else
    fallback
  end
end

pub verified total def clamp_u8(v: Int64) -> res: Int64
  ensures res >= 0 && res <= 255

  if v < 0
    0
  else
    if v > 255 then 255 else v end
  end
end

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

# ============================================================
# 2. TTY Detection & Terminal Size
# ============================================================

pub def isatty?(fd: Int32) -> Bool
  trusted(reason: "dm_os_isatty invokes read-only POSIX isatty(fd)") do
    dm_rt.term_rt_isatty(fd)
  end
end

pub def isatty_stdin? -> Bool = isatty?(0_i32)
pub def isatty_stdout? -> Bool = isatty?(1_i32)
pub def isatty_stderr? -> Bool = isatty?(2_i32)

# Follows https://no-color.org/ and TERM=dumb convention.
pub def no_color? -> Bool
  nc = os.env("NO_COLOR")
  if nc.some? && !nc.unwrap.empty?
    return true
  end
  t = os.env("TERM")
  if t.some? && t.unwrap == "dumb"
    return true
  end
  false
end

pub def cols -> Int64
  raw = trusted(reason: "dm_os_term_cols queries terminal column count via ioctl(TIOCGWINSZ)") do
    dm_rt.term_rt_cols
  end
  effective_dim(raw, 80)
end

pub def rows -> Int64
  raw = trusted(reason: "dm_os_term_rows queries terminal row count via ioctl(TIOCGWINSZ)") do
    dm_rt.term_rt_rows
  end
  effective_dim(raw, 24)
end

# Returns (cols, rows).
pub def size -> (Int64, Int64)
  (cols, rows)
end

# ============================================================
# 3. ANSI Cursor & Screen Control Escapes
# ============================================================

def csi(seq: Str) -> String
  buf = StringBuf.with_capacity(seq.size + 4_u64)
  buf.push_byte!(27_u8)
  buf.push_byte!(91_u8)
  buf << seq
  buf.freeze
end

pub def reset -> String = csi("0m")
pub def clear_screen -> String = csi("2J")
pub def clear_line -> String = csi("2K")
pub def clear_to_eol -> String = csi("K")
pub def cursor_home -> String = csi("H")
pub def cursor_hide -> String = csi("?25l")
pub def cursor_show -> String = csi("?25h")
pub def alt_screen_enter -> String = csi("?1049h")
pub def alt_screen_leave -> String = csi("?1049l")

pub def cursor_to(row: Int64, col: Int64) -> String
  r = clamp_coord(row)
  c = clamp_coord(col)
  csi("#{r};#{c}H")
end

pub def cursor_up(n: Int64) -> String = csi("#{clamp_coord(n)}A")
pub def cursor_down(n: Int64) -> String = csi("#{clamp_coord(n)}B")
pub def cursor_right(n: Int64) -> String = csi("#{clamp_coord(n)}C")
pub def cursor_left(n: Int64) -> String = csi("#{clamp_coord(n)}D")

# ============================================================
# 4. ANSI SGR Styling & Escape Stripping
# ============================================================

pub def wrap(code: Str, text: Str) -> String
  buf = StringBuf.with_capacity(text.size + code.size + 8_u64)
  buf.push_byte!(27_u8)
  buf.push_byte!(91_u8)
  buf << code
  buf.push_byte!(109_u8)
  buf << text
  buf.push_byte!(27_u8)
  buf << "[0m"
  buf.freeze
end

pub def bold(text: Str) -> String = wrap("1", text)
pub def dim(text: Str) -> String = wrap("2", text)
pub def italic(text: Str) -> String = wrap("3", text)
pub def underline(text: Str) -> String = wrap("4", text)
pub def inverse(text: Str) -> String = wrap("7", text)
pub def strike(text: Str) -> String = wrap("9", text)

pub def black(text: Str) -> String = wrap("30", text)
pub def red(text: Str) -> String = wrap("31", text)
pub def green(text: Str) -> String = wrap("32", text)
pub def yellow(text: Str) -> String = wrap("33", text)
pub def blue(text: Str) -> String = wrap("34", text)
pub def magenta(text: Str) -> String = wrap("35", text)
pub def cyan(text: Str) -> String = wrap("36", text)
pub def white(text: Str) -> String = wrap("37", text)

pub def bright_black(text: Str) -> String = wrap("90", text)
pub def bright_red(text: Str) -> String = wrap("91", text)
pub def bright_green(text: Str) -> String = wrap("92", text)
pub def bright_yellow(text: Str) -> String = wrap("93", text)
pub def bright_blue(text: Str) -> String = wrap("94", text)
pub def bright_magenta(text: Str) -> String = wrap("95", text)
pub def bright_cyan(text: Str) -> String = wrap("96", text)
pub def bright_white(text: Str) -> String = wrap("97", text)

pub def fg256(color: Int64, text: Str) -> String
  wrap("38;5;#{clamp_u8(color)}", text)
end

pub def bg256(color: Int64, text: Str) -> String
  wrap("48;5;#{clamp_u8(color)}", text)
end

pub def rgb(r: Int64, g: Int64, b: Int64, text: Str) -> String
  wrap("38;2;#{clamp_u8(r)};#{clamp_u8(g)};#{clamp_u8(b)}", text)
end

pub def bg_rgb(r: Int64, g: Int64, b: Int64, text: Str) -> String
  wrap("48;2;#{clamp_u8(r)};#{clamp_u8(g)};#{clamp_u8(b)}", text)
end

# Strips all ANSI CSI escape sequences (`ESC [ ... <final>`) from `text`.
pub def strip(text: Str) -> String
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
        break if c >= 64_u8 && c <= 126_u8
      end
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  buf.freeze
end

# Unicode display width after stripping ANSI CSI sequences.
pub def visible_width(s: Str) -> Int64
  plain = strip(s)
  unicode.display_width(plain)
end

# ============================================================
# 5. Progress Bar Renderer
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
# 6. Unicode Display-Width & ANSI-Aware TableBuilder
# ============================================================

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
    return "".to_string if @num_cols <= 0

    widths = Array[Int64].with_capacity(@num_cols.to_u64)
    c = 0
    while c < @num_cols
      widths.push!(0)
      c += 1
    end

    hn = @headers.size.to_int
    c = 0
    while c < hn
      w = visible_width(@headers[c].as_str)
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
        w = visible_width(@cells[off + c].as_str)
        if w > widths[c]
          widths[c] = w
        end
        c += 1
      end
      off += rl
      r += 1
    end

    buf = StringBuf.with_capacity(256_u64)

    if hn > 0
      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        cell = if c < hn then @headers[c].as_str else "" end
        pad = widths[c] - visible_width(cell)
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

      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        buf.push_byte!(32_u8)
        d = 0
        while d < widths[c]
          buf.push_byte!(45_u8)
          d += 1
        end
        buf << " |"
        c += 1
      end
      if nrows > 0
        buf.push_byte!(10_u8)
      end
    end

    r = 0
    off = 0
    while r < nrows
      rl = @row_lens[r]
      buf.push_byte!(124_u8)
      c = 0
      while c < @num_cols
        cell = if c < rl then @cells[off + c].as_str else "" end
        pad = widths[c] - visible_width(cell)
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
      if r + 1 < nrows
        buf.push_byte!(10_u8)
      end
      off += rl
      r += 1
    end

    buf.freeze
  end
end
