# Demantoid Standard Library — Terminal / TTY Detection & Cursor/Screen Control

module StdTerm

extern_spec("dm_rt")
  def term_rt_isatty(fd: Int32) -> Bool as "dm_os_isatty"
  def term_rt_cols -> Int64 as "dm_os_term_cols"
  def term_rt_rows -> Int64 as "dm_os_term_rows"
end

# ============================================================
# Verified Terminal Geometry & Cursor Math (Lean 4)
# ============================================================

pub verified total def term_clamp_coord(pos: Int64) -> res: Int64
  ensures res >= 1 && res <= 9999

  if pos < 1
    1
  else
    if pos > 9999 then 9999 else pos end
  end
end

pub verified total def term_effective_dim(detected: Int64, fallback: Int64) -> res: Int64
  requires fallback > 0
  ensures  res > 0

  if detected > 0
    detected
  else
    fallback
  end
end

# ============================================================
# TTY & Color Support Detection
# ============================================================

pub def term_isatty?(fd: Int32) -> Bool
  trusted(reason: "dm_os_isatty invokes read-only POSIX isatty(fd)") do
    dm_rt.term_rt_isatty(fd)
  end
end

pub def term_isatty_stdin? -> Bool
  term_isatty?(0_i32)
end

pub def term_isatty_stdout? -> Bool
  term_isatty?(1_i32)
end

pub def term_isatty_stderr? -> Bool
  term_isatty?(2_i32)
end

# Follows the https://no-color.org/ convention and TERM=dumb check.
pub def term_no_color? -> Bool
  if Env.has?("NO_COLOR")
    nc = Env.get("NO_COLOR")
    return true if !nc.empty?
  end
  if Env.has?("TERM")
    t = Env.get("TERM")
    return true if t == "dumb"
  end
  false
end

pub def term_raw_cols -> Int64
  trusted(reason: "dm_os_term_cols queries terminal column count via ioctl(TIOCGWINSZ)") do
    dm_rt.term_rt_cols
  end
end

pub def term_raw_rows -> Int64
  trusted(reason: "dm_os_term_rows queries terminal row count via ioctl(TIOCGWINSZ)") do
    dm_rt.term_rt_rows
  end
end

pub def term_cols -> Int64
  term_effective_dim(term_raw_cols, 80)
end

pub def term_rows -> Int64
  term_effective_dim(term_raw_rows, 24)
end

# ============================================================
# ANSI Cursor & Screen Control Escape Helpers
# ============================================================

def term_csi(seq: Str) -> String
  buf = StringBuf.with_capacity(seq.size + 4_u64)
  buf.push_byte!(27_u8)
  buf.push_byte!(91_u8)
  buf << seq
  buf.freeze
end

pub def term_reset -> String
  term_csi("0m")
end

pub def term_clear_screen -> String
  term_csi("2J")
end

pub def term_clear_line -> String
  term_csi("2K")
end

pub def term_clear_to_eol -> String
  term_csi("K")
end

pub def term_cursor_home -> String
  term_csi("H")
end

pub def term_cursor_to(row: Int64, col: Int64) -> String
  r = term_clamp_coord(row)
  c = term_clamp_coord(col)
  term_csi("#{r};#{c}H")
end

pub def term_cursor_up(n: Int64) -> String
  k = term_clamp_coord(n)
  term_csi("#{k}A")
end

pub def term_cursor_down(n: Int64) -> String
  k = term_clamp_coord(n)
  term_csi("#{k}B")
end

pub def term_cursor_right(n: Int64) -> String
  k = term_clamp_coord(n)
  term_csi("#{k}C")
end

pub def term_cursor_left(n: Int64) -> String
  k = term_clamp_coord(n)
  term_csi("#{k}D")
end

pub def term_cursor_hide -> String
  term_csi("?25l")
end

pub def term_cursor_show -> String
  term_csi("?25h")
end

pub def term_alt_screen_enter -> String
  term_csi("?1049h")
end

pub def term_alt_screen_leave -> String
  term_csi("?1049l")
end
