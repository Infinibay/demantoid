# Demantoid Standard Library — POSIX ustar TAR Archive (Zip-Slip Hardened + Lean 4 Verified Alignment)
# 100% pure Demantoid POSIX ustar writer & reader:
#   - 512-byte header/block alignment verified in Lean 4 (`0 sorry`)
#   - Strict zip-slip / path-traversal rejection (`..`, leading `/`, `\`, NUL, drive letters)
#   - Header checksum computation & verification

module StdArchive

# ---------------------------------------------------------------------------
# Lean 4 Verified 512-Byte Block Alignment Kernels
# ---------------------------------------------------------------------------

pub verified total def arch_tar_pad_size(size: Int64) -> res: Int64
  requires size >= 0 && size <= 1000000000000
  ensures  res >= 0 && res < 512 && ((size + res) % 512) == 0

  if (size % 512) == 0
    0
  else
    512 - (size % 512)
  end
end

pub verified total def arch_tar_aligned_size(size: Int64) -> res: Int64
  requires size >= 0 && size <= 1000000000000
  ensures  res >= size && (res % 512) == 0 && res < size + 512

  if (size % 512) == 0
    size
  else
    size + (512 - (size % 512))
  end
end

pub verified total def arch_tar_blocks(size: Int64) -> res: Int64
  requires size >= 0 && size <= 1000000000000
  ensures  res >= 0 && res * 512 >= size

  (size + 511) / 512
end

# ---------------------------------------------------------------------------
# Strict Zip-Slip / Path-Traversal Guard
# ---------------------------------------------------------------------------

pub def arch_is_safe_path?(path: Str) -> Bool
  len = path.size.to_int
  return false if len == 0 || len > 255
  first = path.byte_at(0)
  # Reject leading '/' or '\'
  return false if first == 47_u8 || first == 92_u8
  # Reject Windows drive prefix like "C:"
  if len >= 2 && path.byte_at(1) == 58_u8
    return false
  end

  # Reject NUL bytes, backslashes, and any ".." path segment
  seg_start = 0
  i = 0
  while i <= len
    at_end = i == len
    b = if at_end then 47_u8 else path.byte_at(i) end
    return false if !at_end && (b == 0_u8 || b == 92_u8)
    if b == 47_u8
      seg_len = i - seg_start
      if seg_len == 2 && path.byte_at(seg_start) == 46_u8 && path.byte_at(seg_start + 1) == 46_u8
        return false
      end
      seg_start = i + 1
    end
    i += 1
  end
  true
end

# ---------------------------------------------------------------------------
# TarEntry Representation
# ---------------------------------------------------------------------------

pub struct TarEntry
  name: String
  size: Int64
  mode: Int64
  mtime: Int64
  typeflag: UInt8
  data: Array[UInt8]
end

impl TarEntry
  pub def file(name: Str, data: Array[UInt8]) -> TarEntry
    sz = data.size.to_int
    copy = Array[UInt8].with_capacity(sz)
    i = 0
    while i < sz
      copy.push!(data[i])
      i += 1
    end
    TarEntry.new(name: name.to_string, size: sz, mode: 420, mtime: 0, typeflag: 48_u8, data: take copy)
  end

  pub def text_file(name: Str, content: Str) -> TarEntry
    n = content.size.to_int
    arr = Array[UInt8].with_capacity(n)
    i = 0
    while i < n
      arr.push!(content.byte_at(i))
      i += 1
    end
    TarEntry.new(name: name.to_string, size: n, mode: 420, mtime: 0, typeflag: 48_u8, data: take arr)
  end

  pub def dir(name: Str) -> TarEntry
    empty = Array[UInt8].new
    TarEntry.new(name: name.to_string, size: 0, mode: 493, mtime: 0, typeflag: 53_u8, data: take empty)
  end

  pub def is_dir? -> Bool
    @typeflag == 53_u8
  end

  pub def data_as_string -> String
    n = @data.size.to_int
    buf = StringBuf.with_capacity(n.to_size)
    i = 0
    while i < n
      buf.push_byte!(@data[i])
      i += 1
    end
    buf.freeze
  end
end

# ---------------------------------------------------------------------------
# Internal Octal & Header Helpers
# ---------------------------------------------------------------------------

def arch_write_str_field!(mut hdr: Array[UInt8], off: Int64, max_len: Int64, s: Str)
  slen = s.size.to_int
  lim = if slen < max_len then slen else max_len end
  i = 0
  while i < lim
    hdr[off + i] = s.byte_at(i)
    i += 1
  end
end

def arch_write_octal!(mut hdr: Array[UInt8], off: Int64, width: Int64, val: Int64)
  # Write `width - 1` octal digits followed by NUL
  digits = width - 1
  v = if val < 0 then 0 else val end
  i = digits - 1
  while i >= 0
    hdr[off + i] = (48 + (v % 8)).to_u8
    v = v / 8
    i -= 1
  end
  hdr[off + digits] = 0_u8
end

def arch_read_cstr(archive: Array[UInt8], off: Int64, max_len: Int64) -> String
  buf = StringBuf.with_capacity(max_len.to_size)
  i = 0
  while i < max_len
    b = archive[off + i]
    break if b == 0_u8
    buf.push_byte!(b)
    i += 1
  end
  buf.freeze
end

def arch_read_octal(archive: Array[UInt8], off: Int64, width: Int64) -> Result[Int64, String]
  i = 0
  # Skip leading spaces/NULs
  while i < width && (archive[off + i] == 32_u8 || archive[off + i] == 0_u8)
    i += 1
  end
  val = 0
  while i < width
    b = archive[off + i]
    break if b == 0_u8 || b == 32_u8
    return Err("invalid octal digit in TAR header") if b < 48_u8 || b > 55_u8
    val = (val * 8) + (b - 48_u8).to_i64
    i += 1
  end
  Ok(val)
end

def arch_block_is_zero?(archive: Array[UInt8], off: Int64) -> Bool
  i = 0
  while i < 512
    return false if archive[off + i] != 0_u8
    i += 1
  end
  true
end

def arch_verify_header_checksum(archive: Array[UInt8], off: Int64) -> Result[Bool, String]
  stored = try arch_read_octal(archive, off + 148, 8)
  sum = 0
  i = 0
  while i < 512
    if i >= 148 && i < 156
      sum += 32
    else
      sum += archive[off + i].to_i64
    end
    i += 1
  end
  if sum == stored
    Ok(true)
  else
    Err("TAR header checksum mismatch")
  end
end

# ---------------------------------------------------------------------------
# POSIX ustar TAR Writer
# ---------------------------------------------------------------------------

pub def arch_tar_create(entries: Array[TarEntry]) -> Result[Array[UInt8], String]
  out = Array[UInt8].new
  n = entries.size.to_int
  idx = 0
  while idx < n
    if !arch_is_safe_path?(entries[idx].name)
      return Err("unsafe archive entry path rejected: #{entries[idx].name}")
    end
    if entries[idx].name.size.to_int > 100
      return Err("TAR entry name exceeds 100-byte ustar name field")
    end
    dlen = entries[idx].data.size.to_int
    return Err("TAR entry size mismatch") if dlen != entries[idx].size && entries[idx].typeflag != 53_u8

    hdr = Array[UInt8].with_capacity(512)
    hi = 0
    while hi < 512
      hdr.push!(0_u8)
      hi += 1
    end
    arch_write_str_field!(mut hdr, 0, 100, entries[idx].name)
    arch_write_octal!(mut hdr, 100, 8, entries[idx].mode)
    arch_write_octal!(mut hdr, 108, 8, 0)
    arch_write_octal!(mut hdr, 116, 8, 0)
    arch_write_octal!(mut hdr, 124, 12, dlen)
    arch_write_octal!(mut hdr, 136, 12, entries[idx].mtime)

    # Fill checksum field (148..156) with spaces before summing
    ci = 148
    while ci < 156
      hdr[ci] = 32_u8
      ci += 1
    end

    hdr[156] = entries[idx].typeflag
    # POSIX ustar magic ("ustar\0") and version ("00")
    arch_write_str_field!(mut hdr, 257, 6, "ustar")
    hdr[262] = 0_u8
    hdr[263] = 48_u8
    hdr[264] = 48_u8

    # Compute unsigned byte checksum
    chksum = 0
    k = 0
    while k < 512
      chksum += hdr[k].to_i64
      k += 1
    end
    arch_write_octal!(mut hdr, 148, 7, chksum)
    hdr[155] = 32_u8

    # Emit header block
    k = 0
    while k < 512
      out.push!(hdr[k])
      k += 1
    end

    # Emit payload + zero padding to 512-byte boundary
    k = 0
    while k < dlen
      out.push!(entries[idx].data[k])
      k += 1
    end
    pad = arch_tar_pad_size(dlen)
    k = 0
    while k < pad
      out.push!(0_u8)
      k += 1
    end

    idx += 1
  end

  # Two 512-byte zero blocks mark end-of-archive
  z = 0
  while z < 1024
    out.push!(0_u8)
    z += 1
  end

  Ok(out)
end

# ---------------------------------------------------------------------------
# POSIX ustar TAR Reader (with Checksum & Zip-Slip Verification)
# ---------------------------------------------------------------------------

def arch_parse_entry_name(archive: Array[UInt8], off: Int64) -> String
  name = arch_read_cstr(archive, off, 100)
  prefix = arch_read_cstr(archive, off + 345, 155)
  if prefix.empty?
    name
  else
    buf = StringBuf.with_capacity(prefix.size + name.size + 2)
    buf << prefix
    buf.push_byte!(47_u8)
    buf << name
    buf.freeze
  end
end

pub def arch_tar_list(archive: Array[UInt8]) -> Result[Array[String], String]
  total = archive.size.to_int
  return Err("TAR archive shorter than 512 bytes") if total < 512
  names = Array[String].new
  off = 0
  while off + 512 <= total
    break if arch_block_is_zero?(archive, off)
    _ok = try arch_verify_header_checksum(archive, off)
    name = arch_parse_entry_name(archive, off)
    if !arch_is_safe_path?(name)
      return Err("zip-slip path traversal rejected in TAR entry: #{name}")
    end
    fsize = try arch_read_octal(archive, off + 124, 12)
    return Err("negative TAR entry size") if fsize < 0
    aligned = arch_tar_aligned_size(fsize)
    return Err("truncated TAR entry payload") if off + 512 + aligned > total
    names.push!(name)
    off = off + 512 + aligned
  end
  Ok(names)
end

pub def arch_tar_read_all(archive: Array[UInt8]) -> Result[Array[TarEntry], String]
  total = archive.size.to_int
  return Err("TAR archive shorter than 512 bytes") if total < 512
  entries = Array[TarEntry].new
  off = 0
  while off + 512 <= total
    break if arch_block_is_zero?(archive, off)
    _ok = try arch_verify_header_checksum(archive, off)
    name = arch_parse_entry_name(archive, off)
    if !arch_is_safe_path?(name)
      return Err("zip-slip path traversal rejected in TAR entry: #{name}")
    end
    mode = try arch_read_octal(archive, off + 100, 8)
    fsize = try arch_read_octal(archive, off + 124, 12)
    mtime = try arch_read_octal(archive, off + 136, 12)
    typeflag = archive[off + 156]
    return Err("negative TAR entry size") if fsize < 0
    aligned = arch_tar_aligned_size(fsize)
    return Err("truncated TAR entry payload") if off + 512 + aligned > total

    payload = Array[UInt8].with_capacity(fsize)
    k = 0
    while k < fsize
      payload.push!(archive[off + 512 + k])
      k += 1
    end
    entries.push!(TarEntry.new(name: name, size: fsize, mode: mode, mtime: mtime, typeflag: typeflag, data: take payload))
    off = off + 512 + aligned
  end
  Ok(entries)
end

pub def arch_tar_extract_entry(archive: Array[UInt8], target_name: Str) -> Result[TarEntry, String]
  return Err("unsafe target path rejected") if !arch_is_safe_path?(target_name)
  total = archive.size.to_int
  return Err("TAR archive shorter than 512 bytes") if total < 512
  off = 0
  while off + 512 <= total
    break if arch_block_is_zero?(archive, off)
    _ok = try arch_verify_header_checksum(archive, off)
    name = arch_parse_entry_name(archive, off)
    if !arch_is_safe_path?(name)
      return Err("zip-slip path traversal rejected in TAR entry: #{name}")
    end
    mode = try arch_read_octal(archive, off + 100, 8)
    fsize = try arch_read_octal(archive, off + 124, 12)
    mtime = try arch_read_octal(archive, off + 136, 12)
    typeflag = archive[off + 156]
    return Err("negative TAR entry size") if fsize < 0
    aligned = arch_tar_aligned_size(fsize)
    return Err("truncated TAR entry payload") if off + 512 + aligned > total

    if name == target_name
      payload = Array[UInt8].with_capacity(fsize)
      k = 0
      while k < fsize
        payload.push!(archive[off + 512 + k])
        k += 1
      end
      return Ok(TarEntry.new(name: name, size: fsize, mode: mode, mtime: mtime, typeflag: typeflag, data: take payload))
    end
    off = off + 512 + aligned
  end
  Err("TAR entry not found: #{target_name}")
end
