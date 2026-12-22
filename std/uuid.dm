# Demantoid Standard Library — Cryptographically Secure UUID (v4/v5/v7, RFC 9562) & ULID
# Uses OS CSPRNG (`std.rand.csprng_u64`) for UUIDv4, UUIDv7, and ULID randomness.

module StdUuid

import std.rand
import std.crypto

# ============================================================================
# Lean 4 Verified UUID & ULID Length / Version Kernels
# ============================================================================

pub verified total def uuid_is_canonical_len?(len: Int64) -> res: Bool
  ensures res == (len == 36)

  len == 36
end

pub verified total def uuid_is_valid_version?(v: Int64) -> res: Bool
  ensures res == (v >= 1 && v <= 8)

  v >= 1 && v <= 8
end

pub verified total def ulid_is_valid_len?(len: Int64) -> res: Bool
  ensures res == (len == 26)

  len == 26
end

# ============================================================================
# Internal Hex & Crockford Base32 Helpers
# ============================================================================

def uuid_hex_nibble(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

def uuid_hex_decode_nibble(ch: UInt8) -> Int64
  if ch >= 48_u8 && ch <= 57_u8
    (ch - 48_u8).to_i64
  elsif ch >= 97_u8 && ch <= 102_u8
    (ch - 87_u8).to_i64
  elsif ch >= 65_u8 && ch <= 70_u8
    (ch - 55_u8).to_i64
  else
    -1
  end
end

def uuid_push_hex_byte!(mut buf: StringBuf, b: UInt8)
  v = b.to_u32
  buf.push_byte!(uuid_hex_nibble(v >> 4_u32))
  buf.push_byte!(uuid_hex_nibble(v & 15_u32))
end

def ulid_crockford_char(v: UInt64) -> UInt8
  # Crockford Base32 alphabet: 0123456789ABCDEFGHJKMNPQRSTVWXYZ
  idx = (v & 31_u64).to_i64
  if idx < 10
    (48 + idx).to_u8
  elsif idx < 18
    # 10..17 -> A..H (65..72)
    (55 + idx).to_u8
  elsif idx < 20
    # 18..19 -> J, K (74, 75)
    (56 + idx).to_u8
  elsif idx < 22
    # 20..21 -> M, N (77, 78)
    (57 + idx).to_u8
  elsif idx < 27
    # 22..26 -> P, Q, R, S, T (80..84)
    (58 + idx).to_u8
  else
    # 27..31 -> V, W, X, Y, Z (86..90)
    (59 + idx).to_u8
  end
end

def ulid_is_crockford_byte?(ch: UInt8) -> Bool
  if ch >= 48_u8 && ch <= 57_u8
    return true
  end
  c = if ch >= 97_u8 && ch <= 122_u8 then ch - 32_u8 else ch end
  if c >= 65_u8 && c <= 90_u8
    # Excludes I (73), L (76), O (79), U (85)
    return c != 73_u8 && c != 76_u8 && c != 79_u8 && c != 85_u8
  end
  false
end

# ============================================================================
# Uuid Value Type (128-bit FixedArray)
# ============================================================================

pub struct Uuid
  bytes: FixedArray[UInt8, 16]
end

impl Uuid
  pub def nil -> Uuid
    b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
    Uuid.new(bytes: b)
  end

  pub def from_bytes(b: FixedArray[UInt8, 16]) -> Uuid
    Uuid.new(bytes: b)
  end

  pub def nil? -> Bool
    i = 0
    while i < 16
      return false if @bytes[i] != 0_u8
      i += 1
    end
    true
  end

  pub def version -> Int64
    ((@bytes[6] >> 4_u8) & 15_u8).to_i64
  end

  pub def variant -> Int64
    b = @bytes[8]
    if (b & 0x80_u8) == 0_u8
      0
    elsif (b & 0xC0_u8) == 0x80_u8
      1
    elsif (b & 0xE0_u8) == 0xC0_u8
      2
    else
      3
    end
  end

  pub def eq?(other: Uuid) -> Bool
    i = 0
    while i < 16
      return false if @bytes[i] != other.bytes[i]
      i += 1
    end
    true
  end

  pub def to_string -> String
    buf = StringBuf.with_capacity(36)
    i = 0
    while i < 16
      if i == 4 || i == 6 || i == 8 || i == 10
        buf.push_byte!(45_u8)
      end
      uuid_push_hex_byte!(mut buf, @bytes[i])
      i += 1
    end
    buf.freeze
  end

  pub def to_urn -> String
    buf = StringBuf.with_capacity(45)
    buf.push!("urn:uuid:")
    i = 0
    while i < 16
      if i == 4 || i == 6 || i == 8 || i == 10
        buf.push_byte!(45_u8)
      end
      uuid_push_hex_byte!(mut buf, @bytes[i])
      i += 1
    end
    buf.freeze
  end
end

# ============================================================================
# Standard Namespaces & UUID Generators (v4, v5, v7, v8-SHA256)
# ============================================================================

pub def uuid_nil -> Uuid
  Uuid.nil
end

pub def uuid_namespace_dns -> Uuid
  # 6ba7b810-9dad-11d1-80b4-00c04fd430c8
  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  b[0]  = 0x6b_u8
  b[1]  = 0xa7_u8
  b[2]  = 0xb8_u8
  b[3]  = 0x10_u8
  b[4]  = 0x9d_u8
  b[5]  = 0xad_u8
  b[6]  = 0x11_u8
  b[7]  = 0xd1_u8
  b[8]  = 0x80_u8
  b[9]  = 0xb4_u8
  b[10] = 0x00_u8
  b[11] = 0xc0_u8
  b[12] = 0x4f_u8
  b[13] = 0xd4_u8
  b[14] = 0x30_u8
  b[15] = 0xc8_u8
  Uuid.new(bytes: b)
end

pub def uuid_namespace_url -> Uuid
  # 6ba7b811-9dad-11d1-80b4-00c04fd430c8
  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  b[0]  = 0x6b_u8
  b[1]  = 0xa7_u8
  b[2]  = 0xb8_u8
  b[3]  = 0x11_u8
  b[4]  = 0x9d_u8
  b[5]  = 0xad_u8
  b[6]  = 0x11_u8
  b[7]  = 0xd1_u8
  b[8]  = 0x80_u8
  b[9]  = 0xb4_u8
  b[10] = 0x00_u8
  b[11] = 0xc0_u8
  b[12] = 0x4f_u8
  b[13] = 0xd4_u8
  b[14] = 0x30_u8
  b[15] = 0xc8_u8
  Uuid.new(bytes: b)
end

# Cryptographically secure UUIDv4 backed by OS CSPRNG
pub def uuid_v4_secure -> Uuid
  hi = csprng_u64
  lo = csprng_u64
  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 8
    shift = ((7 - i) * 8).to_u64
    b[i] = ((hi >> shift) & 255_u64).to_u8
    b[i + 8] = ((lo >> shift) & 255_u64).to_u8
    i += 1
  end
  # Version 4 (0100xxxx) and RFC 4122/9562 variant (10xxxxxx)
  b[6] = (b[6] & 0x0f_u8) | 0x40_u8
  b[8] = (b[8] & 0x3f_u8) | 0x80_u8
  Uuid.new(bytes: b)
end

# Timestamp-ordered UUIDv7 (RFC 9562 Section 5.7) with explicit millisecond timestamp
pub def uuid_v7_with_ts(ts_ms: UInt64) -> Uuid
  r1 = csprng_u64
  r2 = csprng_u64
  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  # 48-bit big-endian Unix timestamp in milliseconds
  b[0] = ((ts_ms >> 40_u64) & 255_u64).to_u8
  b[1] = ((ts_ms >> 32_u64) & 255_u64).to_u8
  b[2] = ((ts_ms >> 24_u64) & 255_u64).to_u8
  b[3] = ((ts_ms >> 16_u64) & 255_u64).to_u8
  b[4] = ((ts_ms >> 8_u64) & 255_u64).to_u8
  b[5] = (ts_ms & 255_u64).to_u8

  # 12-bit rand_a + 62-bit rand_b from CSPRNG
  b[6] = ((r1 & 15_u64).to_u8) | 0x70_u8
  b[7] = ((r1 >> 8_u64) & 255_u64).to_u8
  b[8] = (((r2 >> 56_u64) & 63_u64).to_u8) | 0x80_u8
  b[9] = ((r2 >> 48_u64) & 255_u64).to_u8
  b[10] = ((r2 >> 40_u64) & 255_u64).to_u8
  b[11] = ((r2 >> 32_u64) & 255_u64).to_u8
  b[12] = ((r2 >> 24_u64) & 255_u64).to_u8
  b[13] = ((r2 >> 16_u64) & 255_u64).to_u8
  b[14] = ((r2 >> 8_u64) & 255_u64).to_u8
  b[15] = (r2 & 255_u64).to_u8
  Uuid.new(bytes: b)
end

# Timestamp-ordered UUIDv7 using current wall-clock Unix milliseconds + OS CSPRNG
pub def uuid_v7 -> Uuid
  ts = Clock.now_ms
  ts_u64 = if ts < 0 then 0_u64 else ts.to_u64 end
  uuid_v7_with_ts(ts_u64)
end

# Deterministic RFC 4122 / 9562 UUIDv5 (SHA-1(namespace || name))
pub def uuid_v5(ns: Uuid, name: Str) -> Uuid
  sb = StringBuf.with_capacity((16 + name.size.to_int).to_u64)
  i = 0
  while i < 16
    sb.push_byte!(ns.bytes[i])
    i += 1
  end
  sb.push!(name)
  payload = sb.freeze
  digest = sha1_bytes(payload.bytes)

  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 16
    b[i] = digest[i]
    i += 1
  end
  b[6] = (b[6] & 0x0f_u8) | 0x50_u8
  b[8] = (b[8] & 0x3f_u8) | 0x80_u8
  Uuid.new(bytes: b)
end

# Deterministic SHA-256 based UUIDv8 (RFC 9562 custom hash namespace)
pub def uuid_v8_sha256(ns: Uuid, name: Str) -> Uuid
  h = Sha256Hasher.new
  i = 0
  while i < 16
    h.update_byte!(ns.bytes[i])
    i += 1
  end
  h.update_str!(name)
  digest = h.finalize_bytes

  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
  i = 0
  while i < 16
    b[i] = digest[i]
    i += 1
  end
  b[6] = (b[6] & 0x0f_u8) | 0x80_u8
  b[8] = (b[8] & 0x3f_u8) | 0x80_u8
  Uuid.new(bytes: b)
end

# ============================================================================
# Strict UUID Parser (canonical 36-char, compact 32-char, or urn:uuid: prefix)
# ============================================================================

pub def uuid_parse(s: Str) -> Result[Uuid, String]
  work = s
  if work.starts_with?("urn:uuid:")
    work = work.slice(9, work.size.to_int)
  end
  n = work.size.to_int
  b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)

  if n == 36
    # Validate hyphen positions: 8, 13, 18, 23
    if work.byte_at(8) != 45_u8 || work.byte_at(13) != 45_u8 || work.byte_at(18) != 45_u8 || work.byte_at(23) != 45_u8
      return Err("uuid_parse: expected hyphens at positions 8, 13, 18, 23")
    end
    bi = 0
    pos = 0
    while bi < 16
      if pos == 8 || pos == 13 || pos == 18 || pos == 23
        pos += 1
      end
      hi = uuid_hex_decode_nibble(work.byte_at(pos))
      lo = uuid_hex_decode_nibble(work.byte_at(pos + 1))
      if hi < 0 || lo < 0
        return Err("uuid_parse: invalid hex character")
      end
      b[bi] = ((hi << 4) | lo).to_u8
      bi += 1
      pos += 2
    end
    return Ok(Uuid.new(bytes: b))
  elsif n == 32
    bi = 0
    while bi < 16
      hi = uuid_hex_decode_nibble(work.byte_at(bi * 2))
      lo = uuid_hex_decode_nibble(work.byte_at(bi * 2 + 1))
      if hi < 0 || lo < 0
        return Err("uuid_parse: invalid hex character")
      end
      b[bi] = ((hi << 4) | lo).to_u8
      bi += 1
    end
    return Ok(Uuid.new(bytes: b))
  end

  Err("uuid_parse: invalid UUID length (expected 36 or 32 characters)")
end

# ============================================================================
# ULID (Universally Unique Lexicographically Sortable Identifier — Crockford Base32)
# ============================================================================

# 26-char Crockford Base32 ULID from explicit 48-bit Unix ms timestamp + 80-bit CSPRNG
pub def ulid_from_ts(ts_ms: UInt64) -> String
  buf = StringBuf.with_capacity(26)
  # 10 chars encode 48-bit timestamp (bits 47..0, 5 bits per char; top char uses bits 47..45)
  buf.push_byte!(ulid_crockford_char(ts_ms >> 45_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 40_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 35_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 30_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 25_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 20_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 15_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 10_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms >> 5_u64))
  buf.push_byte!(ulid_crockford_char(ts_ms))

  # 16 chars encode 80 bits of CSPRNG entropy (12 chars from r1 = 60 bits, 4 chars from r2 = 20 bits)
  r1 = csprng_u64
  r2 = csprng_u64
  shift = 55
  while shift >= 0
    buf.push_byte!(ulid_crockford_char(r1 >> shift.to_u64))
    shift -= 5
  end
  buf.push_byte!(ulid_crockford_char(r2 >> 15_u64))
  buf.push_byte!(ulid_crockford_char(r2 >> 10_u64))
  buf.push_byte!(ulid_crockford_char(r2 >> 5_u64))
  buf.push_byte!(ulid_crockford_char(r2))
  buf.freeze
end

pub def ulid_new -> String
  ts = Clock.now_ms
  ts_u64 = if ts < 0 then 0_u64 else ts.to_u64 end
  ulid_from_ts(ts_u64)
end

pub def ulid_valid?(s: Str) -> Bool
  return false if s.size.to_int != 26
  # Highest timestamp char must be '0'..'7' (48-bit timestamp limit)
  c0 = s.byte_at(0)
  return false if c0 < 48_u8 || c0 > 55_u8
  i = 0
  while i < 26
    return false if !ulid_is_crockford_byte?(s.byte_at(i))
    i += 1
  end
  true
end
