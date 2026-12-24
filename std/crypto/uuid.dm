# Demantoid Standard Library — Cryptographically Secure UUID (v4/v5/v7, RFC 9562)
# Uses OS CSPRNG (`std.crypto.rand.csprng_u64`) for UUIDv4 & UUIDv7 and `std.crypto.sha1` for UUIDv5.

module StdCryptoUuid

import std.prelude
import std.error
import std.crypto
import std.crypto.rand

# ============================================================================
# Formally Verified RFC 9562 Version / Variant Bitmask & Hex Kernels
# ============================================================================

pub verified total def uuid_set_version_byte(b: UInt64, version: UInt64) -> res: UInt64
  requires b <= 255_u64 && version <= 15_u64
  ensures  res <= 255_u64 && (res / 16_u64) == version && (res % 16_u64) == (b % 16_u64)

  version * 16_u64 + (b % 16_u64)
end

pub verified total def uuid_set_rfc4122_variant(b: UInt64) -> res: UInt64
  requires b <= 255_u64
  ensures  res >= 128_u64 && res <= 191_u64 && (res / 64_u64) == 2_u64 && (res % 64_u64) == (b % 64_u64)

  128_u64 + (b % 64_u64)
end

# ============================================================================
# Internal Hex Helpers
# ============================================================================

def hex_nibble(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 87_u8 + v end
end

def hex_nibble_upper(n: UInt32) -> UInt8
  v = (n & 15_u32).to_u8
  if v < 10_u8 then 48_u8 + v else 55_u8 + v end
end

def push_hex_byte_upper!(mut buf: String, b: UInt8)
  v = b.to_u32
  buf.push_byte!(hex_nibble_upper(v >> 4_u32))
  buf.push_byte!(hex_nibble_upper(v & 15_u32))
end

def hex_decode_nibble(ch: UInt8) -> Int64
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

def push_hex_byte!(mut buf: String, b: UInt8)
  v = b.to_u32
  buf.push_byte!(hex_nibble(v >> 4_u32))
  buf.push_byte!(hex_nibble(v & 15_u32))
end

# ============================================================================
# Uuid Value Type (128-bit FixedArray[UInt8, 16])
# ============================================================================

pub struct Uuid
  bytes: FixedArray[UInt8, 16]
end

impl Equatable for Uuid
  pub def equals?(other: Self) -> Bool
    i = 0
    while i < 16
      return false if @bytes[i] != other.bytes[i]
      i += 1
    end
    true
  end
end

impl Comparable for Uuid
  pub def compare(other: Self) -> Int64
    i = 0
    while i < 16
      a = @bytes[i]
      b = other.bytes[i]
      return -1 if a < b
      return 1 if a > b
      i += 1
    end
    0
  end
end

impl Hashable for Uuid
  pub def hash64 -> UInt64
    h: UInt64 = 0xcbf29ce484222325_u64
    i = 0
    while i < 16
      h = (h ^ @bytes[i].to_u64) * 0x100000001b3_u64
      i += 1
    end
    h
  end
end

impl Printable for Uuid
  pub def to_s -> String
    mut buf = String.with_capacity(36)
    i = 0
    while i < 16
      if i == 4 || i == 6 || i == 8 || i == 10
        buf.push_byte!(45_u8)
      end
      push_hex_byte!(mut buf, @bytes[i])
      i += 1
    end
    buf
  end
end

impl Debug for Uuid
  pub def inspect -> String
    "Uuid(#{to_s})"
  end
end

impl Default for Uuid
  pub def default -> Self
    Uuid.nil
  end
end

impl Clone for Uuid
  pub def clone -> Self
    Uuid.new(bytes: @bytes)
  end
end

impl Uuid
  pub def nil -> Uuid
    b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
    Uuid.new(bytes: b)
  end

  pub def from_bytes(b: FixedArray[UInt8, 16]) -> Uuid
    Uuid.new(bytes: b)
  end

  pub def namespace_dns -> Uuid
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

  pub def namespace_url -> Uuid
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
  pub def v4 -> Uuid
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
    b[6] = (b[6] & 0x0f_u8) | 0x40_u8
    b[8] = (b[8] & 0x3f_u8) | 0x80_u8
    Uuid.new(bytes: b)
  end

  # Timestamp-ordered UUIDv7 (RFC 9562 Section 5.7) with explicit Unix ms timestamp
  pub def v7_with_ts(ts_ms: UInt64) -> Uuid
    r1 = csprng_u64
    r2 = csprng_u64
    b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
    b[0] = ((ts_ms >> 40_u64) & 255_u64).to_u8
    b[1] = ((ts_ms >> 32_u64) & 255_u64).to_u8
    b[2] = ((ts_ms >> 24_u64) & 255_u64).to_u8
    b[3] = ((ts_ms >> 16_u64) & 255_u64).to_u8
    b[4] = ((ts_ms >> 8_u64) & 255_u64).to_u8
    b[5] = (ts_ms & 255_u64).to_u8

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

  # Timestamp-ordered UUIDv7 using current wall-clock Unix ms + OS CSPRNG
  pub def v7 -> Uuid
    ts = Clock.now_ms
    ts_u64 = if ts < 0 then 0_u64 else ts.to_u64 end
    Uuid.v7_with_ts(ts_u64)
  end

  # Deterministic RFC 9562 UUIDv5 (SHA-1(namespace || name))
  pub def v5(ns: Uuid, name: StrView) -> Uuid
    payload = Array[UInt8].with_capacity((16 + name.size).to_u64)
    i = 0
    while i < 16
      payload.push!(ns.bytes[i])
      i += 1
    end
    n = name.size
    i = 0
    while i < n
      payload.push!(name.byte_at(i))
      i += 1
    end
    digest = sha1(payload.as_bytes)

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

  # Strict parser: canonical 36-char, compact 32-char, or urn:uuid: prefix
  pub def parse(s: StrView) -> Result[Uuid, ParseError]
    work = s
    prefix_off = 0
    if work.starts_with?("urn:uuid:")
      work = work.slice(9, work.size)
      prefix_off = 9
    end
    n = work.size
    b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)

    if n == 36
      if work.byte_at(8) != 45_u8 || work.byte_at(13) != 45_u8 || work.byte_at(18) != 45_u8 || work.byte_at(23) != 45_u8
        return Err(ParseError.at(prefix_off + 8, "Uuid.parse: expected hyphens at positions 8, 13, 18, 23"))
      end
      bi = 0
      pos = 0
      while bi < 16
        if pos == 8 || pos == 13 || pos == 18 || pos == 23
          pos += 1
        end
        hi = hex_decode_nibble(work.byte_at(pos))
        if hi < 0
          return Err(ParseError.at(prefix_off + pos, "Uuid.parse: invalid hex character"))
        end
        lo = hex_decode_nibble(work.byte_at(pos + 1))
        if lo < 0
          return Err(ParseError.at(prefix_off + pos + 1, "Uuid.parse: invalid hex character"))
        end
        b[bi] = ((hi << 4) | lo).to_u8
        bi += 1
        pos += 2
      end
      return Ok(Uuid.new(bytes: b))
    elsif n == 32
      bi = 0
      while bi < 16
        hi = hex_decode_nibble(work.byte_at(bi * 2))
        if hi < 0
          return Err(ParseError.at(prefix_off + bi * 2, "Uuid.parse: invalid hex character"))
        end
        lo = hex_decode_nibble(work.byte_at(bi * 2 + 1))
        if lo < 0
          return Err(ParseError.at(prefix_off + bi * 2 + 1, "Uuid.parse: invalid hex character"))
        end
        b[bi] = ((hi << 4) | lo).to_u8
        bi += 1
      end
      return Ok(Uuid.new(bytes: b))
    end

    Err(ParseError.at(prefix_off + n, "Uuid.parse: invalid UUID length (expected 36 or 32 characters)"))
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

  pub def to_urn -> String
    mut buf = String.with_capacity(45)
    buf.push!("urn:uuid:")
    i = 0
    while i < 16
      if i == 4 || i == 6 || i == 8 || i == 10
        buf.push_byte!(45_u8)
      end
      push_hex_byte!(mut buf, @bytes[i])
      i += 1
    end
    buf
  end

  # Compact 32-character lowercase hexadecimal representation without hyphens.
  pub def to_simple -> String
    mut buf = String.with_capacity(32)
    i = 0
    while i < 16
      push_hex_byte!(mut buf, @bytes[i])
      i += 1
    end
    buf
  end

  # Canonical 36-character uppercase hyphenated representation.
  pub def to_upper -> String
    mut buf = String.with_capacity(36)
    i = 0
    while i < 16
      if i == 4 || i == 6 || i == 8 || i == 10
        buf.push_byte!(45_u8)
      end
      push_hex_byte_upper!(mut buf, @bytes[i])
      i += 1
    end
    buf
  end

  # Extracts the 48-bit Unix millisecond timestamp from a UUIDv7 (returns None for non-v7 UUIDs).
  pub def v7_timestamp_ms -> Option[UInt64]
    return None if version != 7
    ts: UInt64 = (@bytes[0].to_u64 << 40_u64) |
      (@bytes[1].to_u64 << 32_u64) |
      (@bytes[2].to_u64 << 24_u64) |
      (@bytes[3].to_u64 << 16_u64) |
      (@bytes[4].to_u64 << 8_u64) |
      @bytes[5].to_u64
    Some(ts)
  end
end

# Monotonic RFC 9562 Section 6.2 UUIDv7 generator: guarantees strictly increasing
# UUIDs even when multiple IDs are generated within the same millisecond.
pub struct UuidV7Generator
  last_ts_ms: UInt64
  seq: UInt16
end

impl UuidV7Generator
  pub def new -> UuidV7Generator
    UuidV7Generator.new(last_ts_ms: 0_u64, seq: 0_u16)
  end

  pub def next_with_ts!(ts_ms: UInt64) -> Uuid
    ts = ts_ms
    if ts > @last_ts_ms
      @last_ts_ms = ts
      @seq = (csprng_u64 & 0x0FFF_u64).to_u16
    else
      # Same millisecond or clock went backwards: increment 12-bit rand_a counter
      if @seq == 0x0FFF_u16
        @last_ts_ms += 1_u64
        @seq = 0_u16
      else
        @seq += 1_u16
      end
      ts = @last_ts_ms
    end
    r2 = csprng_u64
    b: FixedArray[UInt8, 16] = FixedArray.filled(0_u8)
    b[0] = ((ts >> 40_u64) & 255_u64).to_u8
    b[1] = ((ts >> 32_u64) & 255_u64).to_u8
    b[2] = ((ts >> 24_u64) & 255_u64).to_u8
    b[3] = ((ts >> 16_u64) & 255_u64).to_u8
    b[4] = ((ts >> 8_u64) & 255_u64).to_u8
    b[5] = (ts & 255_u64).to_u8

    seq_u = @seq.to_u64
    b[6] = (((seq_u >> 8_u64) & 15_u64).to_u8) | 0x70_u8
    b[7] = (seq_u & 255_u64).to_u8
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

  pub def next! -> Uuid
    now = Clock.now_ms
    ts = if now < 0 then 0_u64 else now.to_u64 end
    next_with_ts!(ts)
  end
end
