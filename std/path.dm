# Demantoid Standard Library — Path Manipulation (POSIX / Cross-Platform / Verified Traversal Guard)
# Zero-copy `Str` views wherever possible (`path_dirname`, `path_basename`, `path_extname`, `path_stem`).
# Backwards-compatible with v0.1/v0.2 APIs + v1.0 upgrades (`path_join_all`, `path_is_within_root?`,
# `path_relative_to`, `path_split_components`, cross-platform separator helpers).

module StdPath

# ---------------------------------------------------------------------------
# 1. Lean-4 Verified Path-Traversal & Depth Kernels (Tier A)
# ---------------------------------------------------------------------------

# Tracks directory depth during relative traversal:
#   kind == 0: "." (no change)
#   kind == 1: normal component (+1)
#   kind == 2: ".." (-1; returns -1 if attempting to escape above root)
pub verified total def path_depth_step(depth: Int64, kind: Int64) -> res: Int64
  requires depth >= 0 && kind >= 0 && kind <= 2
  ensures  res == -1 || res >= 0

  if kind == 0
    depth
  else
    if kind == 1
      depth + 1
    else
      if depth == 0 then -1 else depth - 1 end
    end
  end
end

# Verified boundary check ensuring `/srv/app2` is NEVER considered within `/srv/app`:
# target must start with root AND either match root exactly or be followed by `/`.
pub verified total def path_prefix_within?(
    root_len: Int64,
    target_len: Int64,
    prefix_matches: Bool,
    next_is_sep: Bool
  ) -> res: Bool
  requires root_len >= 0 && target_len >= 0
  ensures  !res || (prefix_matches && root_len <= target_len && (target_len == root_len || next_is_sep))

  if !prefix_matches
    false
  else
    if target_len < root_len
      false
    else
      if target_len == root_len
        true
      else
        next_is_sep
      end
    end
  end
end

pub verified total def path_within_depth_safe?(min_depth: Int64) -> res: Bool
  ensures res == (min_depth >= 0)

  min_depth >= 0
end

# ---------------------------------------------------------------------------
# 2. Cross-Platform Separator & Drive Helpers
# ---------------------------------------------------------------------------

pub def path_separator -> Str = "/"

pub def path_is_sep?(b: UInt8) -> Bool
  b == 47_u8 || b == 92_u8
end

def path_is_ascii_alpha?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
end

pub def path_has_windows_drive?(p: Str) -> Bool
  len = p.size.to_int
  return false if len < 2
  path_is_ascii_alpha?(p.byte_at(0)) && p.byte_at(1) == 58_u8
end

pub def path_to_posix(p: Str) -> String
  len = p.size.to_int
  return "" if len == 0
  buf = StringBuf.with_capacity(p.size)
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
  buf.freeze
end

# ---------------------------------------------------------------------------
# 3. Core POSIX Path API (100% Backwards-Compatible)
# ---------------------------------------------------------------------------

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

pub def path_join_all(parts: Array[String]) -> String
  n = parts.size.to_int
  return "" if n == 0
  acc = parts[0].to_string
  i = 1
  while i < n
    acc = path_join(acc, parts[i])
    i += 1
  end
  acc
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

# ---------------------------------------------------------------------------
# 4. v1.0 Path Components, Relative Computation & Verified Traversal Guard
# ---------------------------------------------------------------------------

def path_contains_nul?(p: Str) -> Bool
  len = p.size.to_int
  i = 0
  while i < len
    return true if p.byte_at(i) == 0_u8
    i += 1
  end
  false
end

pub def path_split_components(p: Str) -> Array[String]
  out = Array[String].new
  return out if p.empty?

  norm = path_to_posix(p)
  len = norm.size.to_int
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
# Rejects NUL bytes, Windows backslash smuggling, and sibling-prefix confusion (`/srv/app2` vs `/srv/app`).
pub def path_is_within_root?(root: Str, target: Str) -> Bool
  return false if root.empty? || target.empty?
  return false if path_contains_nul?(root) || path_contains_nul?(target)

  root_posix = path_to_posix(root)
  target_posix = path_to_posix(target)

  norm_root = path_normalize(root_posix)
  # If target is relative, resolve it against norm_root (tracking depth with verified kernel)
  resolved = if path_absolute?(target_posix)
    path_normalize(target_posix)
  else
    # Verify relative steps never escape above root (e.g. `../etc/passwd` when root is relative)
    comps = path_split_components(target_posix)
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
      depth = path_depth_step(depth, kind)
      return false if !path_within_depth_safe?(depth)
      i += 1
    end
    path_normalize(path_join(norm_root, target_posix))
  end

  if norm_root == "/"
    return path_absolute?(resolved)
  end

  rlen = norm_root.size.to_int
  tlen = resolved.size.to_int
  prefix_matches = resolved.starts_with?(norm_root)
  next_is_sep = if tlen > rlen then resolved.byte_at(rlen) == 47_u8 else false end
  path_prefix_within?(rlen, tlen, prefix_matches, next_is_sep)
end

# Computes the relative path from `base` to `target`.
# Returns `None` if one path is absolute and the other is relative (or NUL present).
pub def path_relative_to(base: Str, target: Str) -> Option[String]
  return None if path_contains_nul?(base) || path_contains_nul?(target)

  base_p = path_normalize(path_to_posix(base))
  targ_p = path_normalize(path_to_posix(target))

  return None if path_absolute?(base_p) != path_absolute?(targ_p)
  return Some(".") if base_p == targ_p

  b_parts = path_split_components(base_p)
  t_parts = path_split_components(targ_p)

  # Strip leading "/" component if absolute (both are absolute here)
  b_start = if b_parts.size.to_int > 0 && b_parts[0] == "/" then 1 else 0 end
  t_start = if t_parts.size.to_int > 0 && t_parts[0] == "/" then 1 else 0 end

  # Handle "." normalized form
  b_len = if b_parts.size.to_int == 1 && b_parts[0] == "." then 0 else b_parts.size.to_int end
  t_len = if t_parts.size.to_int == 1 && t_parts[0] == "." then 0 else t_parts.size.to_int end

  # Find longest common prefix
  bi = b_start
  ti = t_start
  while bi < b_len && ti < t_len && b_parts[bi] == t_parts[ti]
    bi += 1
    ti += 1
  end

  out = Array[String].new
  # For each remaining segment in base, go up one level
  while bi < b_len
    return None if b_parts[bi] == ".."
    out.push!("..")
    bi += 1
  end
  # Append remaining segments from target
  while ti < t_len
    out.push!(t_parts[ti])
    ti += 1
  end

  return Some(".") if out.empty?
  Some(path_join_all(out))
end

pub def path_expand_tilde(p: Str, home: Str) -> String
  return home.to_string if p == "~"
  if p.starts_with?("~/")
    return path_join(home, p.slice(2, p.size))
  end
  p.to_string
end
