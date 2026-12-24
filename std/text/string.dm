# Demantoid Standard Library — Text String Utilities (Ruby-style ergonomics, 0 <'a>, Verified ASCII)

module StdTextString

# ============================================================
# ASCII Predicates & Verified Case Conversions (Formally Verified)
# ============================================================

pub def ascii_digit?(b: UInt8) -> Bool
  b >= 48_u8 && b <= 57_u8
end

pub def ascii_upper?(b: UInt8) -> Bool
  b >= 65_u8 && b <= 90_u8
end

pub def ascii_lower?(b: UInt8) -> Bool
  b >= 97_u8 && b <= 122_u8
end

pub def ascii_alpha?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
end

pub def ascii_alnum?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8)
end

pub def ascii_space?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8 || b == 11_u8 || b == 12_u8
end

pub verified total def ascii_to_lower(b: UInt8) -> res: UInt8
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0_u8 && res <= 255_u8
  ensures  (b >= 65_u8 && b <= 90_u8) ==> (res >= 97_u8 && res <= 122_u8 && res == b + 32_u8)
  ensures  !(b >= 65_u8 && b <= 90_u8) ==> res == b
  ensures  !(res >= 65_u8 && res <= 90_u8)

  if b >= 65_u8 && b <= 90_u8
    b + 32_u8
  else
    b
  end
end

pub verified total def ascii_to_upper(b: UInt8) -> res: UInt8
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0_u8 && res <= 255_u8
  ensures  (b >= 97_u8 && b <= 122_u8) ==> (res >= 65_u8 && res <= 90_u8 && res == b - 32_u8)
  ensures  !(b >= 97_u8 && b <= 122_u8) ==> res == b
  ensures  !(res >= 97_u8 && res <= 122_u8)

  if b >= 97_u8 && b <= 122_u8
    b - 32_u8
  else
    b
  end
end

# ============================================================
# Internal Helpers
# ============================================================

def write_pad_bytes!(mut buf: String, count: Int64, pad: StrView)
  return if count <= 0
  p = if pad.empty? then " " else pad end
  p_len = p.size
  written = 0
  while written < count
    rem = count - written
    if rem >= p_len
      buf << p
      written += p_len
    else
      buf << p.slice(0, rem)
      written += rem
    end
  end
end

def case_convert(text: StrView, sep_byte: UInt8) -> String
  len = text.size
  mut buf = String.with_capacity(len + 8)
  i = 0
  prev_was_sep = true
  prev_was_lower_or_digit = false
  while i < len
    b = text.byte_at(i)
    if ascii_alnum?(b)
      is_up = ascii_upper?(b)
      if is_up && !prev_was_sep
        next_is_lower = (i + 1 < len) && ascii_lower?(text.byte_at(i + 1))
        if prev_was_lower_or_digit || next_is_lower
          buf.push_byte!(sep_byte)
        end
      end
      buf.push_byte!(ascii_to_lower(b))
      prev_was_sep = false
      prev_was_lower_or_digit = !is_up
    else
      if !prev_was_sep
        buf.push_byte!(sep_byte)
        prev_was_sep = true
      end
      prev_was_lower_or_digit = false
    end
    i += 1
  end
  rlen = buf.size
  if rlen > 0 && buf.byte_at(rlen - 1) == sep_byte
    buf.truncate!(rlen - 1)
  end
  buf
end

# ============================================================
# Unified Methods on StrView (auto-dispatched on both StrView and String)
# ============================================================

extend StrView
  pub def first_word -> StrView
    t = self.trim
    match t.find_char(' ')
      when Some(idx) then t.slice(0, idx)
      when None then t
    end
  end

  pub def before_char(sep: Char) -> StrView
    match self.find_char(sep)
      when Some(idx) then self.slice(0, idx)
      when None then self
    end
  end

  pub def after_char(sep: Char) -> StrView
    match self.find_char(sep)
      when Some(idx) then self.slice(idx + 1, self.size)
      when None then ""
    end
  end

  pub def before_last(sep: Char) -> StrView
    match self.rfind_char(sep)
      when Some(idx) then self.slice(0, idx)
      when None then self
    end
  end

  pub def after_last(sep: Char) -> StrView
    match self.rfind_char(sep)
      when Some(idx) then self.slice(idx + 1, self.size)
      when None then ""
    end
  end

  pub def chomp -> StrView
    len = self.size
    return self if len == 0
    last = self.byte_at(len - 1)
    if last == 10_u8
      if len >= 2 && self.byte_at(len - 2) == 13_u8
        return self.slice(0, len - 2)
      end
      return self.slice(0, len - 1)
    elsif last == 13_u8
      return self.slice(0, len - 1)
    end
    self
  end

  pub def lstrip -> StrView
    len = self.size
    i = 0
    while i < len && ascii_space?(self.byte_at(i))
      i += 1
    end
    self.slice(i, len)
  end

  pub def rstrip -> StrView
    len = self.size
    j = len
    while j > 0 && ascii_space?(self.byte_at(j - 1))
      j -= 1
    end
    self.slice(0, j)
  end

  pub def split(sep: StrView) -> Array[String]
    out = Array[String].new
    len = self.size
    return out if len == 0
    sep_len = sep.size
    if sep_len == 0
      i = 0
      while i < len
        out.push!(self.slice(i, i + 1).to_string)
        i += 1
      end
      return out
    end
    pos = 0
    while pos <= len
      rest = self.slice(pos, len)
      match rest.find(sep)
        when Some(idx)
          out.push!(rest.slice(0, idx).to_string)
          pos = pos + idx + sep_len
        when None
          out.push!(rest.to_string)
          break
      end
    end
    out
  end

  pub def split_char(sep: Char) -> Array[String]
    out = Array[String].new
    len = self.size
    return out if len == 0
    pos = 0
    while pos <= len
      rest = self.slice(pos, len)
      match rest.find_char(sep)
        when Some(idx)
          out.push!(rest.slice(0, idx).to_string)
          pos = pos + idx + 1
        when None
          out.push!(rest.to_string)
          break
      end
    end
    out
  end

  pub def lines -> Array[String]
    out = Array[String].new
    len = self.size
    pos = 0
    while pos < len
      rest = self.slice(pos, len)
      match rest.find_char('\n')
        when Some(nl)
          out.push!(rest.slice(0, nl).strip_suffix("\r").to_string)
          pos = pos + nl + 1
        when None
          out.push!(rest.strip_suffix("\r").to_string)
          break
      end
    end
    out
  end

  pub def words -> Array[String]
    out = Array[String].new
    len = self.size
    i = 0
    while i < len
      while i < len && ascii_space?(self.byte_at(i))
        i += 1
      end
      break if i >= len
      start = i
      while i < len && !ascii_space?(self.byte_at(i))
        i += 1
      end
      out.push!(self.slice(start, i).to_string)
    end
    out
  end

  pub def count_char(target: Char) -> Int64
    total = 0
    i = 0
    len = self.size
    t_byte = target.to_i64
    while i < len
      if self.byte_at(i).to_i64 == t_byte
        total += 1
      end
      i += 1
    end
    total
  end

  pub def count_substr(sub: StrView) -> Int64
    sub_len = sub.size
    len = self.size
    return 0 if sub_len == 0 || sub_len > len
    count = 0
    pos = 0
    while pos + sub_len <= len
      rest = self.slice(pos, len)
      match rest.find(sub)
        when Some(idx)
          count += 1
          pos = pos + idx + sub_len
        when None
          break
      end
    end
    count
  end

  pub def repeat(n: Int64) -> String
    return "" if n <= 0 || self.empty?
    mut buf = String.with_capacity(self.size * n)
    n.times do
      buf << self
    end
    buf
  end

  pub def replace(from: StrView, to: StrView) -> String
    from_len = from.size
    return self.to_string if from_len == 0 || self.empty?
    len = self.size
    mut buf = String.with_capacity(len + 16)
    pos = 0
    while pos < len
      rest = self.slice(pos, len)
      match rest.find(from)
        when Some(idx)
          buf << rest.slice(0, idx)
          buf << to
          pos = pos + idx + from_len
        when None
          buf << rest
          break
      end
    end
    buf
  end

  pub def replace_first(from: StrView, to: StrView) -> String
    from_len = from.size
    return self.to_string if from_len == 0 || self.empty?
    match self.find(from)
      when None then self.to_string
      when Some(idx)
        len = self.size
        mut buf = String.with_capacity(len - from_len + to.size)
        buf << self.slice(0, idx)
        buf << to
        buf << self.slice(idx + from_len, len)
        buf
    end
  end

  pub def ljust(width: Int64, pad: StrView) -> String
    len = self.size
    return self.to_string if len >= width
    mut buf = String.with_capacity(width)
    buf << self
    write_pad_bytes!(mut buf, width - len, pad)
    buf
  end

  pub def rjust(width: Int64, pad: StrView) -> String
    len = self.size
    return self.to_string if len >= width
    mut buf = String.with_capacity(width)
    write_pad_bytes!(mut buf, width - len, pad)
    buf << self
    buf
  end

  pub def center(width: Int64, pad: StrView) -> String
    len = self.size
    return self.to_string if len >= width
    missing = width - len
    left_pad = missing / 2
    right_pad = missing - left_pad
    mut buf = String.with_capacity(width)
    write_pad_bytes!(mut buf, left_pad, pad)
    buf << self
    write_pad_bytes!(mut buf, right_pad, pad)
    buf
  end

  pub def truncate(max_len: Int64, ellipsis: StrView) -> String
    return "" if max_len <= 0
    len = self.size
    return self.to_string if len <= max_len
    el_len = ellipsis.size
    if max_len <= el_len
      return ellipsis.slice(0, max_len).to_string
    end
    keep = max_len - el_len
    mut buf = String.with_capacity(max_len)
    buf << self.slice(0, keep)
    buf << ellipsis
    buf
  end

  pub def reverse -> String
    len = self.size
    mut buf = String.with_capacity(len)
    i = len - 1
    while i >= 0
      buf.push_byte!(self.byte_at(i))
      i -= 1
    end
    buf
  end

  pub def snake_case -> String
    case_convert(self, 95_u8)
  end

  pub def kebab_case -> String
    case_convert(self, 45_u8)
  end

  pub def camel_case -> String
    len = self.size
    mut buf = String.with_capacity(len)
    i = 0
    cap_next = false
    started = false
    while i < len
      b = self.byte_at(i)
      if ascii_alnum?(b)
        if !started
          buf.push_byte!(ascii_to_lower(b))
          started = true
          cap_next = false
        elsif cap_next
          buf.push_byte!(ascii_to_upper(b))
          cap_next = false
        else
          buf.push_byte!(ascii_to_lower(b))
        end
      else
        if started
          cap_next = true
        end
      end
      i += 1
    end
    buf
  end

  pub def pascal_case -> String
    len = self.size
    mut buf = String.with_capacity(len)
    i = 0
    cap_next = true
    while i < len
      b = self.byte_at(i)
      if ascii_alnum?(b)
        if cap_next
          buf.push_byte!(ascii_to_upper(b))
          cap_next = false
        else
          buf.push_byte!(ascii_to_lower(b))
        end
      else
        cap_next = true
      end
      i += 1
    end
    buf
  end

  pub def title_case -> String
    len = self.size
    mut buf = String.with_capacity(len)
    i = 0
    cap_next = true
    while i < len
      b = self.byte_at(i)
      if ascii_alpha?(b)
        if cap_next
          buf.push_byte!(ascii_to_upper(b))
          cap_next = false
        else
          buf.push_byte!(ascii_to_lower(b))
        end
      else
        buf.push_byte!(b)
        cap_next = !ascii_digit?(b)
      end
      i += 1
    end
    buf
  end

  pub def indent(spaces: Int64) -> String
    return self.to_string if spaces <= 0 || self.empty?
    len = self.size
    mut buf = String.with_capacity(len + spaces * 4)
    pos = 0
    while pos < len
      rest = self.slice(pos, len)
      match rest.find_char('\n')
        when Some(nl)
          line = rest.slice(0, nl)
          if !line.empty?
            s = 0
            while s < spaces
              buf.push_byte!(32_u8)
              s += 1
            end
            buf << line
          end
          buf.push_byte!(10_u8)
          pos = pos + nl + 1
        when None
          if !rest.empty?
            s = 0
            while s < spaces
              buf.push_byte!(32_u8)
              s += 1
            end
            buf << rest
          end
          break
      end
    end
    buf
  end

  pub def dedent -> String
    len = self.size
    return "" if len == 0

    min_indent = -1
    pos = 0
    while pos < len
      rest = self.slice(pos, len)
      nl_opt = rest.find_char('\n')
      line = match nl_opt
        when Some(nl) then rest.slice(0, nl)
        when None then rest
      end
      llen = line.size
      j = 0
      while j < llen && (line.byte_at(j) == 32_u8 || line.byte_at(j) == 9_u8)
        j += 1
      end
      if j < llen
        if min_indent < 0 || j < min_indent
          min_indent = j
        end
      end
      match nl_opt
        when Some(nl) then pos = pos + nl + 1
        when None then break
      end
    end

    return self.to_string if min_indent <= 0

    mut buf = String.with_capacity(len)
    pos = 0
    while pos < len
      rest = self.slice(pos, len)
      nl_opt = rest.find_char('\n')
      line = match nl_opt
        when Some(nl) then rest.slice(0, nl)
        when None then rest
      end
      llen = line.size
      strip = 0
      while strip < min_indent && strip < llen && (line.byte_at(strip) == 32_u8 || line.byte_at(strip) == 9_u8)
        strip += 1
      end
      buf << line.slice(strip, llen)
      match nl_opt
        when Some(nl)
          buf.push_byte!(10_u8)
          pos = pos + nl + 1
        when None
          break
      end
    end
    buf
  end
end

# ============================================================
# Module-Scoped Wrappers (Backwards-Compatible `string.*` API)
# ============================================================

pub def index_of(text: StrView, needle: StrView) -> Option[Int64] = text.find(needle)
pub def rindex_of(text: StrView, needle: StrView) -> Option[Int64] = text.rfind(needle)
pub def first_word(text: StrView) -> StrView = text.first_word
pub def before_char(text: StrView, sep: Char) -> StrView = text.before_char(sep)
pub def after_char(text: StrView, sep: Char) -> StrView = text.after_char(sep)
pub def before_last(text: StrView, sep: Char) -> StrView = text.before_last(sep)
pub def after_last(text: StrView, sep: Char) -> StrView = text.after_last(sep)
pub def chomp(text: StrView) -> StrView = text.chomp
pub def lstrip(text: StrView) -> StrView = text.lstrip
pub def rstrip(text: StrView) -> StrView = text.rstrip
pub def split(text: StrView, sep: StrView) -> Array[String] = text.split(sep)
pub def split_char(text: StrView, sep: Char) -> Array[String] = text.split_char(sep)
pub def lines(text: StrView) -> Array[String] = text.lines
pub def words(text: StrView) -> Array[String] = text.words
pub def count_char(text: StrView, target: Char) -> Int64 = text.count_char(target)
pub def count_substr(text: StrView, sub: StrView) -> Int64 = text.count_substr(sub)
pub def repeat(text: StrView, n: Int64) -> String = text.repeat(n)
pub def replace(text: StrView, from: StrView, to: StrView) -> String = text.replace(from, to)
pub def replace_first(text: StrView, from: StrView, to: StrView) -> String = text.replace_first(from, to)
pub def ljust(text: StrView, width: Int64, pad: StrView) -> String = text.ljust(width, pad)
pub def rjust(text: StrView, width: Int64, pad: StrView) -> String = text.rjust(width, pad)
pub def center(text: StrView, width: Int64, pad: StrView) -> String = text.center(width, pad)
pub def truncate(text: StrView, max_len: Int64, ellipsis: StrView) -> String = text.truncate(max_len, ellipsis)
pub def reverse(text: StrView) -> String = text.reverse
pub def snake_case(text: StrView) -> String = text.snake_case
pub def kebab_case(text: StrView) -> String = text.kebab_case
pub def camel_case(text: StrView) -> String = text.camel_case
pub def pascal_case(text: StrView) -> String = text.pascal_case
pub def title_case(text: StrView) -> String = text.title_case
pub def indent(text: StrView, spaces: Int64) -> String = text.indent(spaces)
pub def dedent(text: StrView) -> String = text.dedent
