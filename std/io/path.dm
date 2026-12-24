# Demantoid Standard Library — Path Manipulation & `FilePath`
# Zero-copy `StrView` views (`dirname`, `basename`, `extname`, `stem`), formally verified traversal guards,
# and ergonomic owned `FilePath` struct implementing `Printable`, `Equatable`, `Hashable`.

module StdIoPath

import std.prelude

# ============================================================
# 1. Formally Verified Path-Traversal & Depth Kernels
# ============================================================

# Tracks directory depth during relative traversal:
#   kind == 0: "." (no change)
#   kind == 1: normal component (+1)
#   kind == 2: ".." (-1; returns -1 if attempting to escape above root)
pub verified total def depth_step(depth: Int64, kind: Int64) -> res: Int64
  requires depth >= 0 && depth < Int64::MAX && kind >= 0 && kind <= 2
  ensures  res == -1 || res >= 0

  if kind == 0
    depth
  elsif kind == 1
    depth + 1
  elsif depth == 0
    -1
  else
    depth - 1
  end
end

# Verified boundary check ensuring `/srv/app2` is NEVER considered within `/srv/app`:
# target must start with root AND either match root exactly or be followed by `/`.
pub verified total def prefix_within?(
    root_len: Int64,
    target_len: Int64,
    prefix_matches: Bool,
    next_is_sep: Bool
  ) -> res: Bool
  requires root_len >= 0 && target_len >= 0
  ensures  !res || (prefix_matches && root_len <= target_len && (target_len == root_len || next_is_sep))

  if !prefix_matches
    false
  elsif target_len < root_len
    false
  elsif target_len == root_len
    true
  else
    next_is_sep
  end
end

# ============================================================
# 2. Cross-Platform Separator & Drive Helpers
# ============================================================

#[cfg(windows)]
pub def sep -> StrView = "\\"

#[cfg(not(windows))]
pub def sep -> StrView = "/"

pub def separator -> StrView = sep

#[cfg(windows)]
pub def list_sep -> StrView = ";"

#[cfg(not(windows))]
pub def list_sep -> StrView = ":"

#[cfg(windows)]
def sep_byte -> UInt8 = 92_u8

#[cfg(not(windows))]
def sep_byte -> UInt8 = 47_u8

# Cross-platform separator predicate: recognizes both `/` and `\` across platforms
# (preserved for compatibility with existing cross-platform path tests).
pub def is_sep?(b: UInt8) -> Bool
  b == 47_u8 || b == 92_u8
end

# OS-native separator predicate: `/` and `\` on Windows, strictly `/` on Unix
# (where `\` is a valid filename byte, not a directory separator).
#[cfg(windows)]
pub def is_native_sep?(b: UInt8) -> Bool
  b == 47_u8 || b == 92_u8
end

#[cfg(not(windows))]
pub def is_native_sep?(b: UInt8) -> Bool
  b == 47_u8
end

def is_ascii_alpha?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
end

pub def has_windows_drive?(p: StrView) -> Bool
  len = p.size
  return false if len < 2
  is_ascii_alpha?(p.byte_at(0)) && p.byte_at(1) == 58_u8
end

pub def is_unc?(p: StrView) -> Bool
  len = p.size
  return false if len < 2
  is_sep?(p.byte_at(0)) && is_sep?(p.byte_at(1))
end

pub def to_posix(p: StrView) -> String
  len = p.size
  return "" if len == 0
  buf = String.with_capacity(len)
  i = 0
  while i < len
    b = p.byte_at(i)
    if b == 92_u8
      buf.push_byte!(47_u8)
    else
      buf.push_byte!(b)
    end
    i += 1
  end
  buf
end

# ============================================================
# 3. Core POSIX Path Functions (Module-Scoped Clean Names)
# ============================================================

#[cfg(windows)]
def p_absolute?(p: StrView) -> Bool
  len = p.size
  return false if len == 0
  if has_windows_drive?(p) && len >= 3 && is_sep?(p.byte_at(2))
    return true
  end
  is_unc?(p)
end

#[cfg(not(windows))]
def p_absolute?(p: StrView) -> Bool
  p.starts_with?("/")
end

pub def absolute?(p: StrView) -> Bool
  p_absolute?(p)
end

def p_relative?(p: StrView) -> Bool
  !p_absolute?(p)
end

pub def relative?(p: StrView) -> Bool
  p_relative?(p)
end

#[cfg(windows)]
def trim_trailing_slashes(p: StrView) -> StrView
  len = p.size
  return p if len <= 1
  min_len = if has_windows_drive?(p) && len >= 3 && is_sep?(p.byte_at(2))
    3
  elsif is_unc?(p)
    2
  else
    1
  end
  end_idx = len
  while end_idx > min_len && is_sep?(p.byte_at(end_idx - 1))
    end_idx -= 1
  end
  p.slice(0, end_idx)
end

#[cfg(not(windows))]
def trim_trailing_slashes(p: StrView) -> StrView
  len = p.size
  return p if len <= 1
  end_idx = len
  while end_idx > 1 && p.byte_at(end_idx - 1) == 47_u8
    end_idx -= 1
  end
  p.slice(0, end_idx)
end

#[cfg(windows)]
def rfind_sep(p: StrView) -> Option[Int64]
  i = p.size - 1
  while i >= 0
    return Some(i) if is_sep?(p.byte_at(i))
    i -= 1
  end
  None
end

#[cfg(not(windows))]
def rfind_sep(p: StrView) -> Option[Int64]
  p.rfind_char('/')
end

#[cfg(windows)]
def p_join(a: StrView, b: StrView) -> String
  return b.to_string if a.empty?
  return a.to_string if b.empty?
  return b.to_string if p_absolute?(b)

  left = trim_trailing_slashes(a)
  llen = left.size
  if llen > 0 && is_sep?(left.byte_at(llen - 1))
    buf = String.with_capacity(left.size + b.size)
    buf << left
    buf << b
    return buf
  end

  buf = String.with_capacity(left.size + b.size + 1)
  buf << left
  buf.push_byte!(sep_byte)
  buf << b
  buf
end

#[cfg(not(windows))]
def p_join(a: StrView, b: StrView) -> String
  return b.to_string if a.empty?
  return a.to_string if b.empty?
  return b.to_string if p_absolute?(b)

  left = trim_trailing_slashes(a)
  if left == "/"
    buf = String.with_capacity(b.size + 1)
    buf << "/"
    buf << b
    return buf
  end

  buf = String.with_capacity(left.size + b.size + 1)
  buf << left
  buf.push_byte!(47_u8)
  buf << b
  buf
end

pub def join(a: StrView, b: StrView) -> String
  p_join(a, b)
end

pub def join3(a: StrView, b: StrView, c: StrView) -> String
  ab = join(a, b)
  join(ab, c)
end

pub def join_all(parts: Array[String]) -> String
  n = parts.size.to_int
  return "" if n == 0
  acc = parts[0].to_string
  i = 1
  while i < n
    acc = join(acc, parts[i])
    i += 1
  end
  acc
end

#[cfg(windows)]
pub def dirname(p: StrView) -> StrView
  return "." if p.empty?
  trimmed = trim_trailing_slashes(p)
  return trimmed if trimmed == "/" || trimmed == "\\"
  if has_windows_drive?(trimmed) && trimmed.size == 3 && is_native_sep?(trimmed.byte_at(2))
    return trimmed
  end

  match rfind_sep(trimmed)
    when None then "."
    when Some(slash)
      return trimmed.slice(0, 1) if slash == 0
      if has_windows_drive?(trimmed) && slash == 2
        return trimmed.slice(0, 3)
      end
      trim_trailing_slashes(trimmed.slice(0, slash))
  end
end

#[cfg(not(windows))]
pub def dirname(p: StrView) -> StrView
  return "." if p.empty?
  trimmed = trim_trailing_slashes(p)
  return "/" if trimmed == "/"

  match rfind_sep(trimmed)
    when None then "."
    when Some(slash)
      return "/" if slash == 0
      trim_trailing_slashes(trimmed.slice(0, slash))
  end
end

#[cfg(windows)]
pub def basename(p: StrView) -> StrView
  return "" if p.empty?
  trimmed = trim_trailing_slashes(p)
  return trimmed if trimmed == "/" || trimmed == "\\"
  if has_windows_drive?(trimmed) && trimmed.size == 3 && is_native_sep?(trimmed.byte_at(2))
    return trimmed
  end

  match rfind_sep(trimmed)
    when None then trimmed
    when Some(slash) then trimmed.slice(slash + 1, trimmed.size)
  end
end

#[cfg(not(windows))]
pub def basename(p: StrView) -> StrView
  return "" if p.empty?
  trimmed = trim_trailing_slashes(p)
  return "/" if trimmed == "/"

  match rfind_sep(trimmed)
    when None then trimmed
    when Some(slash) then trimmed.slice(slash + 1, trimmed.size)
  end
end

pub def extname(p: StrView) -> StrView
  base = basename(p)
  return "" if base.empty? || base == "/" || base == "." || base == ".."

  match base.rfind_char('.')
    when None then ""
    when Some(dot)
      if dot <= 0
        ""
      else
        base.slice(dot, base.size)
      end
  end
end

def p_stem(p: StrView) -> StrView
  base = basename(p)
  ext = extname(base)
  if ext.empty?
    base
  else
    base.slice(0, base.size - ext.size)
  end
end

pub def stem(p: StrView) -> StrView
  p_stem(p)
end

def p_with_ext(p: StrView, ext: StrView) -> String
  trimmed = trim_trailing_slashes(p)
  old_ext = extname(trimmed)
  prefix_len = trimmed.size - old_ext.size
  prefix = trimmed.slice(0, prefix_len)

  return prefix.to_string if ext.empty?

  need_dot = !ext.starts_with?(".")
  extra = if need_dot then ext.size + 1 else ext.size end
  buf = String.with_capacity(prefix.size + extra)
  buf << prefix
  if need_dot
    buf.push_byte!(46_u8)
  end
  buf << ext
  buf
end

pub def with_ext(p: StrView, ext: StrView) -> String
  p_with_ext(p, ext)
end

def p_has_ext?(p: StrView, ext: StrView) -> Bool
  actual = extname(p)
  return false if actual.empty?
  if ext.starts_with?(".")
    actual.casecmp?(ext)
  else
    actual.strip_prefix(".").casecmp?(ext)
  end
end

pub def has_ext?(p: StrView, ext: StrView) -> Bool
  p_has_ext?(p, ext)
end

#[cfg(windows)]
def p_normalize(p: StrView) -> String
  return "." if p.empty?
  len = p.size
  prefix = ""
  is_abs = false
  pos = 0

  if has_windows_drive?(p) && len >= 3 && is_sep?(p.byte_at(2))
    pb = String.with_capacity(3)
    pb.push_byte!(p.byte_at(0))
    pb.push_byte!(58_u8)
    pb.push_byte!(92_u8)
    prefix = pb
    is_abs = true
    pos = 3
  elsif is_unc?(p)
    prefix = "\\\\"
    is_abs = true
    pos = 2
  elsif is_sep?(p.byte_at(0))
    prefix = "\\"
    is_abs = true
    pos = 1
  end

  segs = Array[String].new
  sp = 0

  while pos <= len
    while pos < len && is_sep?(p.byte_at(pos))
      pos += 1
    end
    break if pos >= len

    start = pos
    while pos < len && !is_sep?(p.byte_at(pos))
      pos += 1
    end
    seg = p.slice(start, pos)

    if seg == "."
      # skip current-dir marker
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
      return prefix
    else
      return "."
    end
  end

  buf = String.with_capacity(p.size + 4)
  if is_abs
    buf << prefix
  end
  i = 0
  while i < sp
    if i > 0
      buf.push_byte!(92_u8)
    end
    buf << segs[i]
    i += 1
  end
  buf
end

#[cfg(not(windows))]
def p_normalize(p: StrView) -> String
  return "." if p.empty?
  is_abs = p.starts_with?("/")

  segs = Array[String].new
  sp = 0
  len = p.size
  pos = 0

  while pos <= len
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
      # skip current-dir marker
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

  buf = String.with_capacity(p.size + 2)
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
  buf
end

pub def normalize(p: StrView) -> String
  p_normalize(p)
end

def contains_nul?(p: StrView) -> Bool
  len = p.size
  i = 0
  while i < len
    return true if p.byte_at(i) == 0_u8
    i += 1
  end
  false
end

pub def split_components(p: StrView) -> Array[String]
  out = Array[String].new
  return out if p.empty?

  norm = to_posix(p)
  len = norm.size
  pos = 0
  if norm.byte_at(0) == 47_u8
    out.push!("/")
    while pos < len && norm.byte_at(pos) == 47_u8
      pos += 1
    end
  end

  while pos < len
    while pos < len && norm.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= len
    start = pos
    while pos < len && norm.byte_at(pos) != 47_u8
      pos += 1
    end
    out.push!(norm.slice(start, pos).to_string)
  end
  out
end

# Verified path-traversal guard: returns true iff `target` resolves safely inside `root`.
pub def is_within_root?(root: StrView, target: StrView) -> Bool
  return false if root.empty? || target.empty?
  return false if contains_nul?(root) || contains_nul?(target)

  root_posix = to_posix(root)
  target_posix = to_posix(target)

  norm_root = normalize(root_posix)
  resolved = if absolute?(target_posix)
    normalize(target_posix)
  else
    comps = split_components(target_posix)
    depth = 0
    i = 0
    n = comps.size.to_int
    while i < n
      c = comps[i]
      kind = if c == "."
        0
      elsif c == ".."
        2
      else
        1
      end
      depth = depth_step(depth, kind)
      return false if depth < 0
      i += 1
    end
    normalize(join(norm_root, target_posix))
  end

  if norm_root == "/" || norm_root == "\\"
    return absolute?(resolved)
  end
  if norm_root == "."
    return !absolute?(resolved) && resolved != ".." && !resolved.starts_with?("../") && !resolved.starts_with?("..\\")
  end

  rlen = norm_root.size
  tlen = resolved.size
  prefix_matches = resolved.starts_with?(norm_root)
  root_ends_with_sep = rlen > 0 && (norm_root.byte_at(rlen - 1) == 47_u8 || norm_root.byte_at(rlen - 1) == 92_u8)
  if root_ends_with_sep
    return prefix_matches
  end
  next_is_sep = if tlen > rlen
    nb = resolved.byte_at(rlen)
    nb == 47_u8 || nb == 92_u8
  else
    false
  end
  prefix_within?(rlen, tlen, prefix_matches, next_is_sep)
end

pub def relative_to(base: StrView, target: StrView) -> Option[String]
  return None if contains_nul?(base) || contains_nul?(target)

  base_p = normalize(to_posix(base))
  targ_p = normalize(to_posix(target))

  return None if absolute?(base_p) != absolute?(targ_p)
  return Some(".") if base_p == targ_p

  b_parts = split_components(base_p)
  t_parts = split_components(targ_p)

  b_start = if b_parts.size.to_int > 0 && b_parts[0] == "/" then 1 else 0 end
  t_start = if t_parts.size.to_int > 0 && t_parts[0] == "/" then 1 else 0 end

  b_len = if b_parts.size.to_int == 1 && b_parts[0] == "." then 0 else b_parts.size.to_int end
  t_len = if t_parts.size.to_int == 1 && t_parts[0] == "." then 0 else t_parts.size.to_int end

  bi = b_start
  ti = t_start
  while bi < b_len && ti < t_len && b_parts[bi] == t_parts[ti]
    bi += 1
    ti += 1
  end

  out = Array[String].new
  while bi < b_len
    return None if b_parts[bi] == ".."
    out.push!("..")
    bi += 1
  end
  while ti < t_len
    out.push!(t_parts[ti])
    ti += 1
  end

  return Some(".") if out.empty?
  Some(join_all(out))
end

pub def expand_tilde(p: StrView, home: StrView) -> String
  return home.to_string if p == "~"
  if p.starts_with?("~/")
    return join(home, p.slice(2, p.size))
  end
  #[cfg(windows)]
  if p.starts_with?("~\\")
    return join(home, p.slice(2, p.size))
  end
  p.to_string
end

# ============================================================
# 4. Owned `FilePath` Value Type
# ============================================================

pub struct FilePath
  raw: String
end

impl Printable for FilePath
  pub def to_s -> String
    @raw.to_string
  end
end

impl Equatable for FilePath
  pub def equals?(other: Self) -> Bool
    @raw == other.raw
  end
end

impl Hashable for FilePath
  pub def hash64 -> UInt64
    @raw.hash64
  end
end

impl FilePath
  pub def of(p: StrView) -> FilePath
    FilePath.new(raw: p.to_string)
  end

  pub def join(part: StrView) -> FilePath
    FilePath.new(raw: p_join(@raw, part))
  end

  pub def parent -> FilePath
    FilePath.new(raw: dirname(@raw).to_string)
  end

  pub def file_name -> StrView
    basename(@raw)
  end

  pub def ext -> StrView
    extname(@raw)
  end

  pub def stem -> StrView
    p_stem(@raw)
  end

  pub def with_ext(new_ext: StrView) -> FilePath
    FilePath.new(raw: p_with_ext(@raw, new_ext))
  end

  pub def normalize -> FilePath
    FilePath.new(raw: p_normalize(@raw))
  end

  pub def absolute? -> Bool
    p_absolute?(@raw)
  end

  pub def relative? -> Bool
    p_relative?(@raw)
  end

  pub def has_ext?(e: StrView) -> Bool
    p_has_ext?(@raw, e)
  end

  pub def as_str -> StrView
    @raw
  end
end
