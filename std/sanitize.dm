# Demantoid Standard Library — Defensive Input Sanitization (Tier A + Lean 4 Verified)
#
# Pure, cross-platform sanitization & validation primitives protecting against:
#   - NUL byte injection (`sanitize_has_nul?`, `sanitize_no_nul`)
#   - Control-character & ANSI terminal/log forging (`sanitize_no_ctrl`, `sanitize_log_line`)
#   - HTTP header / CRLF response splitting (`sanitize_has_crlf?`, `sanitize_header_value`)
#   - Path traversal & unsafe filenames (`sanitize_filename`, `sanitize_path_within?`)
#   - URL scheme confusion (`sanitize_url_safe_scheme?`)
#   - SQL identifier injection (`sanitize_sql_ident`, `sanitize_sql_quote_ident`)
#   - HTML / XSS text injection (`sanitize_html_text`)

module StdSanitize

# ============================================================
# Verified Byte-Classification Kernels (Lean 4 Proved)
# ============================================================

pub verified total def sanitize_is_nul?(b: UInt8) -> res: Bool
  ensures res == (b == 0_u8)

  b == 0_u8
end

pub verified total def sanitize_is_crlf?(b: UInt8) -> res: Bool
  ensures res == (b == 10_u8 || b == 13_u8)

  b == 10_u8 || b == 13_u8
end

pub verified total def sanitize_is_ctrl?(b: UInt8) -> res: Bool
  ensures res == (b < 32_u8 || b == 127_u8)

  b < 32_u8 || b == 127_u8
end

pub verified total def sanitize_is_header_bad_byte?(b: UInt8) -> res: Bool
  ensures res == (b == 0_u8 || b == 10_u8 || b == 13_u8 || (b < 32_u8 && b != 9_u8) || b == 127_u8)

  b == 0_u8 || b == 10_u8 || b == 13_u8 || (b < 32_u8 && b != 9_u8) || b == 127_u8
end

pub verified total def sanitize_is_ident_start?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || b == 95_u8)

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || b == 95_u8
end

pub verified total def sanitize_is_ident_cont?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8)

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 95_u8
end

pub verified total def sanitize_is_filename_bad_byte?(b: UInt8) -> res: Bool
  ensures res == (b < 32_u8 || b == 127_u8 || b == 47_u8 || b == 92_u8 || b == 58_u8 || b == 42_u8 || b == 63_u8 || b == 34_u8 || b == 60_u8 || b == 62_u8 || b == 124_u8)

  b < 32_u8 || b == 127_u8 || b == 47_u8 || b == 92_u8 || b == 58_u8 || b == 42_u8 || b == 63_u8 || b == 34_u8 || b == 60_u8 || b == 62_u8 || b == 124_u8
end

pub verified total def sanitize_is_html_special?(b: UInt8) -> res: Bool
  ensures res == (b == 38_u8 || b == 60_u8 || b == 62_u8 || b == 34_u8 || b == 39_u8)

  b == 38_u8 || b == 60_u8 || b == 62_u8 || b == 34_u8 || b == 39_u8
end

pub verified total def sanitize_is_url_ignorable?(b: UInt8) -> res: Bool
  ensures res == (b <= 32_u8 || b == 127_u8)

  b <= 32_u8 || b == 127_u8
end

pub verified total def sanitize_ascii_lower(b: UInt8) -> res: UInt8
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0_u8 && res <= 255_u8 && ((b >= 65_u8 && b <= 90_u8) ==> (res == b + 32_u8))

  if b >= 65_u8 && b <= 90_u8
    b + 32_u8
  else
    b
  end
end

pub verified total def sanitize_is_drive_letter?(b: UInt8) -> res: Bool
  ensures res == ((b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8))

  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8)
end

# ============================================================
# NUL & Control Character Guards
# ============================================================

pub def sanitize_has_nul?(s: Str) -> Bool
  len = s.size.to_int
  i = 0
  while i < len
    return true if sanitize_is_nul?(s.byte_at(i))
    i += 1
  end
  false
end

pub def sanitize_has_crlf?(s: Str) -> Bool
  len = s.size.to_int
  i = 0
  while i < len
    return true if sanitize_is_crlf?(s.byte_at(i))
    i += 1
  end
  false
end

pub def sanitize_no_nul(s: Str) -> Result[String, String]
  if sanitize_has_nul?(s)
    Err("input contains NUL byte")
  else
    Ok(s.to_string)
  end
end

# Strips all ASCII control characters (< 0x20 and 0x7F DEL)
pub def sanitize_no_ctrl(s: Str) -> String
  len = s.size.to_int
  buf = StringBuf.with_capacity(s.size)
  i = 0
  while i < len
    b = s.byte_at(i)
    if !sanitize_is_ctrl?(b)
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.freeze
end

# ============================================================
# Identifier & SQL Identifier Guards
# ============================================================

pub def sanitize_ident(s: Str) -> Result[String, String]
  len = s.size.to_int
  if len == 0
    return Err("identifier must not be empty")
  end
  if !sanitize_is_ident_start?(s.byte_at(0))
    return Err("identifier must start with ASCII letter or '_'")
  end
  i = 1
  while i < len
    if !sanitize_is_ident_cont?(s.byte_at(i))
      return Err("identifier contains invalid character")
    end
    i += 1
  end
  Ok(s.to_string)
end

pub def sanitize_sql_ident(ident: Str) -> Result[String, String]
  len = ident.size.to_int
  if len == 0
    return Err("SQL identifier must not be empty")
  end
  if len > 128
    return Err("SQL identifier exceeds maximum length of 128 bytes")
  end
  if !sanitize_is_ident_start?(ident.byte_at(0))
    return Err("SQL identifier must start with ASCII letter or '_'")
  end
  i = 1
  while i < len
    if !sanitize_is_ident_cont?(ident.byte_at(i))
      return Err("SQL identifier contains invalid character")
    end
    i += 1
  end
  Ok(ident.to_string)
end

pub def sanitize_sql_quote_ident(ident: Str) -> Result[String, String]
  clean = try sanitize_sql_ident(ident)
  buf = StringBuf.with_capacity(clean.size + 2)
  buf.push_byte!(34_u8)
  buf << clean
  buf.push_byte!(34_u8)
  Ok(buf.freeze)
end

# ============================================================
# Filename & Path-Traversal Guards
# ============================================================

def sanitize_is_windows_reserved?(stem: Str) -> Bool
  len = stem.size.to_int
  return false if len < 3 || len > 4
  b0 = sanitize_ascii_lower(stem.byte_at(0))
  b1 = sanitize_ascii_lower(stem.byte_at(1))
  b2 = sanitize_ascii_lower(stem.byte_at(2))
  if len == 3
    # CON, PRN, AUX, NUL
    return true if b0 == 99_u8 && b1 == 111_u8 && b2 == 110_u8
    return true if b0 == 112_u8 && b1 == 114_u8 && b2 == 110_u8
    return true if b0 == 97_u8 && b1 == 117_u8 && b2 == 120_u8
    return true if b0 == 110_u8 && b1 == 117_u8 && b2 == 108_u8
    return false
  end
  # COM1..COM9, LPT1..LPT9
  b3 = stem.byte_at(3)
  return false if b3 < 49_u8 || b3 > 57_u8
  return true if b0 == 99_u8 && b1 == 111_u8 && b2 == 109_u8
  return true if b0 == 108_u8 && b1 == 112_u8 && b2 == 116_u8
  false
end

# Strips `/`, `\`, `..`, NUL, control chars, forbidden chars, and guards Windows reserved names.
pub def sanitize_filename(name: Str) -> Result[String, String]
  len = name.size.to_int
  buf = StringBuf.with_capacity(name.size)
  i = 0
  while i < len
    b = name.byte_at(i)
    if sanitize_is_filename_bad_byte?(b)
      i += 1
      next
    end
    # Strip any consecutive ".." sequences
    if b == 46_u8 && i + 1 < len && name.byte_at(i + 1) == 46_u8
      while i < len && name.byte_at(i) == 46_u8
        i += 1
      end
      next
    end
    buf.push_byte!(b)
    i += 1
  end

  cleaned = buf.freeze
  # Trim leading/trailing dots and spaces
  clen = cleaned.size.to_int
  lo = 0
  while lo < clen && (cleaned.byte_at(lo) == 46_u8 || cleaned.byte_at(lo) == 32_u8)
    lo += 1
  end
  hi = clen
  while hi > lo && (cleaned.byte_at(hi - 1) == 46_u8 || cleaned.byte_at(hi - 1) == 32_u8)
    hi -= 1
  end
  if lo >= hi
    return Err("filename is empty after sanitization")
  end

  trimmed = cleaned.slice(lo, hi)
  # Check reserved Windows device names on the stem before the first '.'
  dot = trimmed.index_of('.')
  stem = if dot < 0 then trimmed else trimmed.slice(0, dot) end
  if sanitize_is_windows_reserved?(stem)
    return Err("filename uses a reserved Windows device name")
  end

  Ok(trimmed.to_string)
end

def sanitize_norm_posix(p: Str) -> String
  return "." if p.empty?
  is_abs = p.starts_with?("/")
  segs = Array[String].new
  sp = 0
  len = p.size.to_int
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
      # skip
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

# Strict path-traversal guard: checks that `rel` stays strictly inside `root`.
# Rejects NUL bytes, backslashes, absolute paths, drive-letter prefixes, and `..` escapes.
pub def sanitize_path_within?(root: Str, rel: Str) -> Bool
  return false if root.empty?
  return false if sanitize_has_nul?(root) || sanitize_has_nul?(rel)

  # Reject backslashes in either path (prevents Windows-style traversal bypass)
  rlen = rel.size.to_int
  i = 0
  while i < rlen
    return false if rel.byte_at(i) == 92_u8
    i += 1
  end
  root_len = root.size.to_int
  i = 0
  while i < root_len
    return false if root.byte_at(i) == 92_u8
    i += 1
  end

  # Reject absolute `rel` or Windows drive-letter `rel` (e.g. "C:foo")
  return false if rel.starts_with?("/")
  if rlen >= 2 && sanitize_is_drive_letter?(rel.byte_at(0)) && rel.byte_at(1) == 58_u8
    return false
  end

  # Ensure `rel` itself never escapes above depth 0 at any intermediate step
  depth = 0
  pos = 0
  while pos < rlen
    while pos < rlen && rel.byte_at(pos) == 47_u8
      pos += 1
    end
    break if pos >= rlen
    start = pos
    while pos < rlen && rel.byte_at(pos) != 47_u8
      pos += 1
    end
    seg = rel.slice(start, pos)
    if seg == "."
      # unchanged
    elsif seg == ".."
      depth -= 1
      return false if depth < 0
    else
      depth += 1
    end
  end

  norm_root = sanitize_norm_posix(root)
  joined_buf = StringBuf.with_capacity(norm_root.size + rel.size + 2)
  joined_buf << norm_root
  if norm_root != "/"
    joined_buf.push_byte!(47_u8)
  end
  joined_buf << rel
  norm_target = sanitize_norm_posix(joined_buf.freeze)

  return true if norm_target == norm_root
  if norm_root == "/"
    return norm_target.starts_with?("/")
  end

  prefix_buf = StringBuf.with_capacity(norm_root.size + 1)
  prefix_buf << norm_root
  prefix_buf.push_byte!(47_u8)
  norm_target.starts_with?(prefix_buf.freeze)
end

# ============================================================
# HTTP Header, Log Line, URL Scheme & HTML Text Sanitizers
# ============================================================

# Blocks CRLF injection, NUL bytes, and disallowed control characters (allows HTAB 0x09).
pub def sanitize_header_value(val: Str) -> Result[String, String]
  len = val.size.to_int
  i = 0
  while i < len
    b = val.byte_at(i)
    if sanitize_is_header_bad_byte?(b)
      if sanitize_is_crlf?(b)
        return Err("HTTP header value contains CR/LF (CRLF injection blocked)")
      elsif sanitize_is_nul?(b)
        return Err("HTTP header value contains NUL byte")
      else
        return Err("HTTP header value contains control character")
      end
    end
    i += 1
  end
  Ok(val.to_string)
end

# Neutralizes log forging (`\r`, `\n`) and strips ANSI CSI/OSC escape sequences & control bytes.
pub def sanitize_log_line(line: Str) -> String
  len = line.size.to_int
  buf = StringBuf.with_capacity(line.size)
  i = 0
  while i < len
    b = line.byte_at(i)
    if b == 27_u8
      # Strip ANSI escape sequence
      i += 1
      if i < len && line.byte_at(i) == 91_u8
        # CSI: ESC [ ... final byte 0x40..0x7E
        i += 1
        while i < len
          cb = line.byte_at(i)
          i += 1
          break if cb >= 64_u8 && cb <= 126_u8
        end
      elsif i < len && line.byte_at(i) == 93_u8
        # OSC: ESC ] ... BEL (0x07) or ST (ESC \)
        i += 1
        while i < len
          cb = line.byte_at(i)
          i += 1
          break if cb == 7_u8
          if cb == 27_u8 && i < len && line.byte_at(i) == 92_u8
            i += 1
            break
          end
        end
      elsif i < len
        # 2-byte ESC sequence
        i += 1
      end
      next
    elsif b == 10_u8 || b == 13_u8 || b == 9_u8
      buf.push_byte!(32_u8)
      i += 1
      next
    elsif sanitize_is_ctrl?(b)
      i += 1
      next
    end
    buf.push_byte!(b)
    i += 1
  end
  buf.freeze
end

# Strips all ASCII control bytes & whitespace before validating `http:`, `https:`, or `mailto:`.
# Defeats obfuscated payloads like `\tjava\nscript:alert(1)` or `\x01javascript:...`.
pub def sanitize_url_safe_scheme?(url: Str) -> Bool
  len = url.size.to_int
  return false if len == 0

  # Extract lowercased scheme up to first ':' while ignoring control chars & spaces
  scheme_buf = StringBuf.with_capacity(16)
  found_colon = false
  i = 0
  while i < len
    b = url.byte_at(i)
    if sanitize_is_url_ignorable?(b)
      i += 1
      next
    end
    if b == 58_u8
      found_colon = true
      break
    end
    # Stop early if clearly not a scheme character or too long
    if scheme_buf.size.to_int >= 12
      return false
    end
    scheme_buf.push_byte!(sanitize_ascii_lower(b))
    i += 1
  end

  return false if !found_colon
  scheme = scheme_buf.freeze
  if scheme == "http" || scheme == "https"
    # Verify "//" follows ':' after ignoring control bytes
    j = i + 1
    slashes = 0
    while j < len && slashes < 2
      cb = url.byte_at(j)
      if sanitize_is_url_ignorable?(cb)
        j += 1
        next
      end
      return false if cb != 47_u8
      slashes += 1
      j += 1
    end
    return slashes == 2
  elsif scheme == "mailto"
    return true
  end
  false
end

# Escapes `&`, `<`, `>`, `"`, `'` to HTML entities and strips NUL bytes.
pub def sanitize_html_text(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(text.size + 16)
  i = 0
  while i < len
    b = text.byte_at(i)
    if sanitize_is_nul?(b)
      i += 1
      next
    elsif b == 38_u8
      buf << "&amp;"
    elsif b == 60_u8
      buf << "&lt;"
    elsif b == 62_u8
      buf << "&gt;"
    elsif b == 34_u8
      buf << "&quot;"
    elsif b == 39_u8
      buf << "&#39;"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
  buf.freeze
end
