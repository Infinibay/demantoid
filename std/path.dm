# Demantoid Standard Library — Path Manipulation (POSIX / Ruby Pathname ergonomics)
# Zero-copy `Str` views wherever possible (`path_dirname`, `path_basename`, `path_extname`, `path_stem`).

module StdPath

pub def path_absolute?(p: Str) -> Bool
  p.starts_with?("/")
end

pub def path_relative?(p: Str) -> Bool
  !p.starts_with?("/")
end

def path_trim_trailing_slashes(p: Str) -> Str
  len = p.size.to_int
  return p if len <= 1
  end_idx = len
  while end_idx > 1 && p.byte_at(end_idx - 1) == 47_u8
    end_idx -= 1
  end
  p.slice(0, end_idx)
end

pub def path_join(a: Str, b: Str) -> String
  return b.to_string if a.empty?
  return a.to_string if b.empty?
  return b.to_string if path_absolute?(b)

  left = path_trim_trailing_slashes(a)
  if left == "/"
    buf = StringBuf.with_capacity(b.size + 1)
    buf << "/"
    buf << b
    return buf.freeze
  end

  buf = StringBuf.with_capacity(left.size + b.size + 1)
  buf << left
  buf.push_byte!(47_u8)
  buf << b
  buf.freeze
end

pub def path_join3(a: Str, b: Str, c: Str) -> String
  ab = path_join(a, b)
  path_join(ab, c)
end

pub def path_dirname(p: Str) -> Str
  return "." if p.empty?
  trimmed = path_trim_trailing_slashes(p)
  return "/" if trimmed == "/"

  slash = trimmed.rindex_of('/')
  return "." if slash < 0
  return "/" if slash == 0

  path_trim_trailing_slashes(trimmed.slice(0, slash))
end

pub def path_basename(p: Str) -> Str
  return "" if p.empty?
  trimmed = path_trim_trailing_slashes(p)
  return "/" if trimmed == "/"

  slash = trimmed.rindex_of('/')
  if slash < 0
    trimmed
  else
    trimmed.slice(slash + 1, trimmed.size)
  end
end

pub def path_extname(p: Str) -> Str
  base = path_basename(p)
  return "" if base.empty? || base == "/" || base == "." || base == ".."

  dot = base.rindex_of('.')
  if dot <= 0
    ""
  else
    base.slice(dot, base.size)
  end
end

pub def path_stem(p: Str) -> Str
  base = path_basename(p)
  ext = path_extname(base)
  if ext.empty?
    base
  else
    base.slice(0, base.size.to_int - ext.size.to_int)
  end
end

pub def path_with_ext(p: Str, ext: Str) -> String
  trimmed = path_trim_trailing_slashes(p)
  old_ext = path_extname(trimmed)
  prefix_len = trimmed.size.to_int - old_ext.size.to_int
  prefix = trimmed.slice(0, prefix_len)

  return prefix.to_string if ext.empty?

  need_dot = !ext.starts_with?(".")
  extra = if need_dot then ext.size + 1 else ext.size end
  buf = StringBuf.with_capacity(prefix.size + extra)
  buf << prefix
  if need_dot
    buf.push_byte!(46_u8)
  end
  buf << ext
  buf.freeze
end

pub def path_has_ext?(p: Str, ext: Str) -> Bool
  actual = path_extname(p)
  return false if actual.empty?
  if ext.starts_with?(".")
    actual.casecmp?(ext)
  else
    actual.strip_prefix(".").casecmp?(ext)
  end
end

pub def path_normalize(p: Str) -> String
  return "." if p.empty?
  is_abs = p.starts_with?("/")

  segs = Array[String].new
  sp = 0
  len = p.size.to_int
  pos = 0

  while pos <= len
    # Skip consecutive '/'
    while pos < len && p.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= len

    start = pos
    while pos < len && p.byte_at(pos) != 47_u8
      pos += 1
    end
    seg = p.slice(start, pos)

    if seg == "."
      # skip current dir segment
    elsif seg == ".."
      if sp > 0 && segs[sp - 1] != ".."
        sp -= 1
      elsif !is_abs
        if sp < segs.size.to_int
          segs[sp] = ".."
        else
          segs.push!("..")
        end
        sp += 1
      end
    else
      if sp < segs.size.to_int
        segs[sp] = seg.to_string
      else
        segs.push!(seg.to_string)
      end
      sp += 1
    end
  end

  if sp == 0
    if is_abs
      return "/"
    else
      return "."
    end
  end

  buf = StringBuf.with_capacity(p.size + 2)
  if is_abs
    buf.push_byte!(47_u8)
  end
  i = 0
  while i < sp
    if i > 0
      buf.push_byte!(47_u8)
    end
    buf << segs[i]
    i += 1
  end
  buf.freeze
end
