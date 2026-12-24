# Demantoid Standard Library — Hex, Base64, Base64URL & Base32 Codecs (RFC 4648 + Formally Verified Kernels)

module StdCryptoEncoding

import std.error

# ============================================================================
# Formally Verified Encoding / Decoding Length & Nibble Kernels
# ============================================================================

pub verified total def hex_nibble_to_ascii(n: Int64) -> res: Int64
  requires n >= 0 && n <= 15
  ensures  (res >= 48 && res <= 57) || (res >= 97 && res <= 102)

  if n < 10
    48 + n
  else
    87 + n
  end
end

pub verified total def ascii_to_hex_nibble(b: Int64) -> res: Int64
  ensures res >= -1 && res <= 15

  match b
    when 48..57 then b - 48
    when 65..70 then b - 55
    when 97..102 then b - 87
    when _ then -1
  end
end

pub verified total def base64_encoded_len(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 0 && (res % 4) == 0 && res >= n

  ((n + 2) / 3) * 4
end

pub verified total def base64_decoded_max_len(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 0 && res <= n

  (n * 3) / 4
end

pub verified total def base32_encoded_len(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 0 && (res % 8) == 0 && res >= n

  ((n + 4) / 5) * 8
end

pub verified total def base32_decoded_max_len(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 0 && res <= n

  (n * 5) / 8
end

# ============================================================================
# Hexadecimal Codec (RFC 4648 Section 8)
# ============================================================================

pub def hex_encode(data: Bytes) -> String
  len = data.size.to_int
  return "" if len == 0
  mut buf = String.with_capacity(len * 2)
  i = 0
  while i < len
    b = data.byte_at(i)
    buf.push_byte!(hex_nibble_to_ascii((b >> 4_u8).to_i64).to_u8)
    buf.push_byte!(hex_nibble_to_ascii((b & 15_u8).to_i64).to_u8)
    i += 1
  end
  buf
end

pub def hex_encode_upper(data: Bytes) -> String
  len = data.size.to_int
  return "" if len == 0
  mut buf = String.with_capacity(len * 2)
  i = 0
  while i < len
    b = data.byte_at(i)
    hi = b >> 4_u8
    lo = b & 15_u8
    buf.push_byte!(if hi < 10_u8 then 48_u8 + hi else 55_u8 + hi end)
    buf.push_byte!(if lo < 10_u8 then 48_u8 + lo else 55_u8 + lo end)
    i += 1
  end
  buf
end

pub def hex_valid?(hex: StrView) -> Bool
  len = hex.size
  return false if (len % 2) != 0
  i = 0
  while i < len
    return false if ascii_to_hex_nibble(hex.byte_at(i).to_i64) < 0
    i += 1
  end
  true
end

pub def hex_decode(hex: StrView) -> Result[Array[UInt8], ParseError]
  len = hex.size
  out = Array[UInt8].with_capacity(if len > 0 then (len / 2).to_u64 else 1_u64 end)
  return Ok(out) if len == 0
  if (len % 2) != 0
    return Err(ParseError.at(len, "hex_decode: odd input length"))
  end
  i = 0
  while i < len
    hi = ascii_to_hex_nibble(hex.byte_at(i).to_i64)
    if hi < 0
      return Err(ParseError.at(i, "hex_decode: invalid hex character"))
    end
    lo = ascii_to_hex_nibble(hex.byte_at(i + 1).to_i64)
    if lo < 0
      return Err(ParseError.at(i + 1, "hex_decode: invalid hex character"))
    end
    out.push!(((hi << 4) | lo).to_u8)
    i += 2
  end
  Ok(out)
end

# ============================================================================
# Base64 & Base64URL Codecs (RFC 4648 Sections 4 & 5)
# ============================================================================

verified total def b64_val_i64(b: Int64, url_safe: Bool) -> res: Int64
  ensures res >= -1 && res <= 63

  if b >= 65 && b <= 90
    b - 65
  elsif b >= 97 && b <= 122
    b - 97 + 26
  elsif b >= 48 && b <= 57
    b - 48 + 52
  elsif !url_safe && b == 43
    62
  elsif !url_safe && b == 47
    63
  elsif url_safe && b == 45
    62
  elsif url_safe && b == 95
    63
  else
    -1
  end
end

def b64_val(b: UInt8, url_safe: Bool) -> Int64
  b64_val_i64(b.to_i64, url_safe)
end

def b64_encode_impl(data: Bytes, url_safe: Bool, pad: Bool) -> String
  len = data.size.to_int
  return "" if len == 0
  cap = if len <= 1000000000 then base64_encoded_len(len) else ((len + 2) / 3) * 4 end
  mut buf = String.with_capacity(cap)

  tbl: FixedArray[UInt8, 64] = FixedArray.filled(0_u8)
  k = 0
  while k < 26
    tbl[k] = (65 + k).to_u8
    tbl[26 + k] = (97 + k).to_u8
    k += 1
  end
  k = 0
  while k < 10
    tbl[52 + k] = (48 + k).to_u8
    k += 1
  end
  tbl[62] = if url_safe then 45_u8 else 43_u8 end
  tbl[63] = if url_safe then 95_u8 else 47_u8 end

  i = 0
  while i + 3 <= len
    b0 = data.byte_at(i).to_u32
    b1 = data.byte_at(i + 1).to_u32
    b2 = data.byte_at(i + 2).to_u32
    n = (b0 << 16_u32) | (b1 << 8_u32) | b2
    buf.push_byte!(tbl[((n >> 18_u32) & 63_u32).to_size])
    buf.push_byte!(tbl[((n >> 12_u32) & 63_u32).to_size])
    buf.push_byte!(tbl[((n >> 6_u32) & 63_u32).to_size])
    buf.push_byte!(tbl[(n & 63_u32).to_size])
    i += 3
  end

  rem = len - i
  if rem == 1
    b0 = data.byte_at(i).to_u32
    buf.push_byte!(tbl[((b0 >> 2_u32) & 63_u32).to_size])
    buf.push_byte!(tbl[((b0 << 4_u32) & 63_u32).to_size])
    if pad
      buf.push_byte!(61_u8)
      buf.push_byte!(61_u8)
    end
  elsif rem == 2
    b0 = data.byte_at(i).to_u32
    b1 = data.byte_at(i + 1).to_u32
    buf.push_byte!(tbl[((b0 >> 2_u32) & 63_u32).to_size])
    buf.push_byte!(tbl[(((b0 << 4_u32) | (b1 >> 4_u32)) & 63_u32).to_size])
    buf.push_byte!(tbl[((b1 << 2_u32) & 63_u32).to_size])
    if pad
      buf.push_byte!(61_u8)
    end
  end

  buf
end

def b64_decode_impl(s: StrView, url_safe: Bool) -> Result[Array[UInt8], ParseError]
  len = s.size
  cap = if len > 0 then (len * 3) / 4 + 1 else 1 end
  out = Array[UInt8].with_capacity(cap.to_u64)
  return Ok(out) if len == 0

  acc: UInt32 = 0_u32
  bits: UInt32 = 0_u32
  data_syms = 0
  pad_count = 0
  seen_pad = false
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 32_u8 || b == 10_u8 || b == 13_u8 || b == 9_u8
      i += 1
      next
    end
    if b == 61_u8
      seen_pad = true
      pad_count += 1
      if pad_count > 2
        return Err(ParseError.at(i, "base64_decode: excess padding characters"))
      end
      i += 1
      next
    end
    if seen_pad
      return Err(ParseError.at(i, "base64_decode: unexpected character after padding"))
    end
    v = b64_val(b, url_safe)
    if v < 0
      return Err(ParseError.at(i, "base64_decode: invalid base64 character"))
    end
    acc = ((acc << 6_u32) | v.to_u32) & 0xFFFFFF_u32
    bits += 6_u32
    data_syms += 1
    if bits >= 8_u32
      bits -= 8_u32
      out.push!(((acc >> bits) & 255_u32).to_u8)
    end
    i += 1
  end

  rem = data_syms % 4
  if rem == 1
    return Err(ParseError.at(len, "base64_decode: invalid trailing quantum (1 symbol)"))
  end
  if seen_pad && ((data_syms + pad_count) % 4) != 0
    return Err(ParseError.at(len, "base64_decode: invalid padding length"))
  end
  Ok(out)
end

pub def base64_encode(data: Bytes) -> String
  b64_encode_impl(data, false, true)
end

pub def base64_decode(s: StrView) -> Result[Array[UInt8], ParseError]
  b64_decode_impl(s, false)
end

pub def base64url_encode(data: Bytes) -> String
  b64_encode_impl(data, true, false)
end

pub def base64url_decode(s: StrView) -> Result[Array[UInt8], ParseError]
  b64_decode_impl(s, true)
end

# Strict canonical Base64 decoder (RFC 4648 Section 3.5: rejects whitespace & non-zero trailing bits)
pub def base64_decode_strict(s: StrView) -> Result[Array[UInt8], ParseError]
  len = s.size
  out = Array[UInt8].with_capacity(if len > 0 then ((len * 3) / 4).to_u64 else 1_u64 end)
  return Ok(out) if len == 0
  if (len % 4) != 0
    return Err(ParseError.at(len, "base64_decode_strict: length must be a multiple of 4"))
  end

  i = 0
  while i < len
    b0 = s.byte_at(i)
    b1 = s.byte_at(i + 1)
    b2 = s.byte_at(i + 2)
    b3 = s.byte_at(i + 3)

    v0 = b64_val(b0, false)
    if v0 < 0
      return Err(ParseError.at(i, "base64_decode_strict: invalid base64 character"))
    end
    v1 = b64_val(b1, false)
    if v1 < 0
      return Err(ParseError.at(i + 1, "base64_decode_strict: invalid base64 character"))
    end

    is_last = (i + 4) == len
    if b2 == 61_u8
      if !is_last || b3 != 61_u8
        return Err(ParseError.at(i + 2, "base64_decode_strict: invalid base64 padding"))
      end
      if (v1 & 15) != 0
        return Err(ParseError.at(i + 1, "base64_decode_strict: non-canonical trailing bits"))
      end
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
    elsif b3 == 61_u8
      if !is_last
        return Err(ParseError.at(i + 3, "base64_decode_strict: invalid base64 padding"))
      end
      v2 = b64_val(b2, false)
      if v2 < 0
        return Err(ParseError.at(i + 2, "base64_decode_strict: invalid base64 character"))
      end
      if (v2 & 3) != 0
        return Err(ParseError.at(i + 2, "base64_decode_strict: non-canonical trailing bits"))
      end
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
      out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
    else
      v2 = b64_val(b2, false)
      if v2 < 0
        return Err(ParseError.at(i + 2, "base64_decode_strict: invalid base64 character"))
      end
      v3 = b64_val(b3, false)
      if v3 < 0
        return Err(ParseError.at(i + 3, "base64_decode_strict: invalid base64 character"))
      end
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
      out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
      out.push!((((v2 & 3) << 6) | v3).to_u8)
    end
    i += 4
  end
  Ok(out)
end

# Strict canonical Base64URL decoder (RFC 4648 Sections 5 & 3.5:
# rejects whitespace, standard '+'/'/', invalid padding, and non-zero trailing bits).
pub def base64url_decode_strict(s: StrView) -> Result[Array[UInt8], ParseError]
  len = s.size
  out = Array[UInt8].with_capacity(if len > 0 then ((len * 3) / 4 + 1).to_u64 else 1_u64 end)
  return Ok(out) if len == 0

  # Strip valid trailing padding if present (must be 1 or 2 '=' and total length multiple of 4)
  data_len = len
  if s.byte_at(len - 1) == 61_u8
    if (len % 4) != 0
      return Err(ParseError.at(len, "base64url_decode_strict: padded input length must be a multiple of 4"))
    end
    data_len -= 1
    if data_len > 0 && s.byte_at(data_len - 1) == 61_u8
      data_len -= 1
    end
    if data_len == 0
      return Err(ParseError.at(0, "base64url_decode_strict: padding with no data"))
    end
  end

  rem = data_len % 4
  if rem == 1
    return Err(ParseError.at(data_len, "base64url_decode_strict: invalid trailing quantum (1 symbol)"))
  end

  full = data_len - rem
  i = 0
  while i < full
    v0 = b64_val(s.byte_at(i), true)
    return Err(ParseError.at(i, "base64url_decode_strict: invalid base64url character")) if v0 < 0
    v1 = b64_val(s.byte_at(i + 1), true)
    return Err(ParseError.at(i + 1, "base64url_decode_strict: invalid base64url character")) if v1 < 0
    v2 = b64_val(s.byte_at(i + 2), true)
    return Err(ParseError.at(i + 2, "base64url_decode_strict: invalid base64url character")) if v2 < 0
    v3 = b64_val(s.byte_at(i + 3), true)
    return Err(ParseError.at(i + 3, "base64url_decode_strict: invalid base64url character")) if v3 < 0
    out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
    out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
    out.push!((((v2 & 3) << 6) | v3).to_u8)
    i += 4
  end

  if rem == 2
    v0 = b64_val(s.byte_at(full), true)
    return Err(ParseError.at(full, "base64url_decode_strict: invalid base64url character")) if v0 < 0
    v1 = b64_val(s.byte_at(full + 1), true)
    return Err(ParseError.at(full + 1, "base64url_decode_strict: invalid base64url character")) if v1 < 0
    if (v1 & 15) != 0
      return Err(ParseError.at(full + 1, "base64url_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
  elsif rem == 3
    v0 = b64_val(s.byte_at(full), true)
    return Err(ParseError.at(full, "base64url_decode_strict: invalid base64url character")) if v0 < 0
    v1 = b64_val(s.byte_at(full + 1), true)
    return Err(ParseError.at(full + 1, "base64url_decode_strict: invalid base64url character")) if v1 < 0
    v2 = b64_val(s.byte_at(full + 2), true)
    return Err(ParseError.at(full + 2, "base64url_decode_strict: invalid base64url character")) if v2 < 0
    if (v2 & 3) != 0
      return Err(ParseError.at(full + 2, "base64url_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
    out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
  end
  Ok(out)
end

# ============================================================================
# Base32 Codec (RFC 4648 Section 6 — Alphabet A-Z, 2-7, '=' padding)
# ============================================================================

def b32_char(idx: UInt64) -> UInt8
  if idx < 26_u64
    (65_u64 + idx).to_u8
  else
    (50_u64 + (idx - 26_u64)).to_u8
  end
end

def b32_val(b: UInt8) -> Int64
  if b >= 65_u8 && b <= 90_u8
    (b - 65_u8).to_i64
  elsif b >= 97_u8 && b <= 122_u8
    (b - 97_u8).to_i64
  elsif b >= 50_u8 && b <= 55_u8
    (b - 50_u8).to_i64 + 26
  else
    -1
  end
end

pub def base32_encode(data: Bytes) -> String
  n = data.size.to_int
  return "" if n == 0
  cap = ((n + 4) / 5) * 8
  mut buf = String.with_capacity(cap)

  i = 0
  while i < n
    rem = n - i
    chunk = if rem >= 5 then 5 else rem end
    b0: UInt64 = data.byte_at(i).to_u64
    b1: UInt64 = if chunk >= 2 then data.byte_at(i + 1).to_u64 else 0_u64 end
    b2: UInt64 = if chunk >= 3 then data.byte_at(i + 2).to_u64 else 0_u64 end
    b3: UInt64 = if chunk >= 4 then data.byte_at(i + 3).to_u64 else 0_u64 end
    b4: UInt64 = if chunk >= 5 then data.byte_at(i + 4).to_u64 else 0_u64 end

    bits = (b0 << 32_u64) | (b1 << 24_u64) | (b2 << 16_u64) | (b3 << 8_u64) | b4
    out_chars = if chunk == 1
      2
    elsif chunk == 2
      4
    elsif chunk == 3
      5
    elsif chunk == 4
      7
    else
      8
    end

    c = 0
    while c < 8
      if c < out_chars
        shift = (35 - c * 5).to_u64
        buf.push_byte!(b32_char((bits >> shift) & 31_u64))
      else
        buf.push_byte!(61_u8)
      end
      c += 1
    end
    i += chunk
  end
  buf
end

pub def base32_decode(s: StrView) -> Result[Array[UInt8], ParseError]
  len = s.size
  cap = if len > 0 then (len * 5) / 8 + 1 else 1 end
  out = Array[UInt8].with_capacity(cap.to_u64)
  return Ok(out) if len == 0

  acc: UInt64 = 0_u64
  bits = 0
  data_syms = 0
  pad_count = 0
  seen_pad = false
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 61_u8
      seen_pad = true
      pad_count += 1
      if pad_count > 6
        return Err(ParseError.at(i, "base32_decode: excess padding characters"))
      end
      i += 1
      next
    end
    if b == 32_u8 || b == 10_u8 || b == 13_u8 || b == 9_u8
      i += 1
      next
    end
    if seen_pad
      return Err(ParseError.at(i, "base32_decode: unexpected character after padding"))
    end
    v = b32_val(b)
    if v < 0
      return Err(ParseError.at(i, "base32_decode: invalid base32 character"))
    end
    acc = (acc << 5_u64) | v.to_u64
    bits += 5
    data_syms += 1
    if bits >= 8
      bits -= 8
      out.push!(((acc >> bits.to_u64) & 255_u64).to_u8)
    end
    i += 1
  end
  rem = data_syms % 8
  if rem == 1 || rem == 3 || rem == 6
    return Err(ParseError.at(len, "base32_decode: invalid trailing base32 quantum"))
  end
  if seen_pad && (data_syms == 0 || ((data_syms + pad_count) % 8) != 0)
    return Err(ParseError.at(len, "base32_decode: invalid padding length"))
  end
  Ok(out)
end

# Strict canonical Base32 decoder (RFC 4648 Sections 6 & 3.5:
# rejects whitespace, invalid padding, and non-zero trailing bits).
pub def base32_decode_strict(s: StrView) -> Result[Array[UInt8], ParseError]
  len = s.size
  out = Array[UInt8].with_capacity(if len > 0 then ((len * 5) / 8 + 1).to_u64 else 1_u64 end)
  return Ok(out) if len == 0

  data_len = len
  pad_count = 0
  while data_len > 0 && s.byte_at(data_len - 1) == 61_u8
    data_len -= 1
    pad_count += 1
  end
  if pad_count > 0
    if (len % 8) != 0 || data_len == 0
      return Err(ParseError.at(len, "base32_decode_strict: invalid base32 padding length"))
    end
    if pad_count != 1 && pad_count != 3 && pad_count != 4 && pad_count != 6
      return Err(ParseError.at(data_len, "base32_decode_strict: invalid base32 padding count"))
    end
  end

  rem = data_len % 8
  if rem == 1 || rem == 3 || rem == 6
    return Err(ParseError.at(data_len, "base32_decode_strict: invalid trailing base32 quantum"))
  end

  full = data_len - rem
  i = 0
  while i < full
    v0 = b32_val(s.byte_at(i))
    return Err(ParseError.at(i, "base32_decode_strict: invalid base32 character")) if v0 < 0
    v1 = b32_val(s.byte_at(i + 1))
    return Err(ParseError.at(i + 1, "base32_decode_strict: invalid base32 character")) if v1 < 0
    v2 = b32_val(s.byte_at(i + 2))
    return Err(ParseError.at(i + 2, "base32_decode_strict: invalid base32 character")) if v2 < 0
    v3 = b32_val(s.byte_at(i + 3))
    return Err(ParseError.at(i + 3, "base32_decode_strict: invalid base32 character")) if v3 < 0
    v4 = b32_val(s.byte_at(i + 4))
    return Err(ParseError.at(i + 4, "base32_decode_strict: invalid base32 character")) if v4 < 0
    v5 = b32_val(s.byte_at(i + 5))
    return Err(ParseError.at(i + 5, "base32_decode_strict: invalid base32 character")) if v5 < 0
    v6 = b32_val(s.byte_at(i + 6))
    return Err(ParseError.at(i + 6, "base32_decode_strict: invalid base32 character")) if v6 < 0
    v7 = b32_val(s.byte_at(i + 7))
    return Err(ParseError.at(i + 7, "base32_decode_strict: invalid base32 character")) if v7 < 0

    out.push!(((v0 << 3) | (v1 >> 2)).to_u8)
    out.push!((((v1 & 3) << 6) | (v2 << 1) | (v3 >> 4)).to_u8)
    out.push!((((v3 & 15) << 4) | (v4 >> 1)).to_u8)
    out.push!((((v4 & 1) << 7) | (v5 << 2) | (v6 >> 3)).to_u8)
    out.push!((((v6 & 7) << 5) | v7).to_u8)
    i += 8
  end

  if rem == 2
    v0 = b32_val(s.byte_at(full))
    return Err(ParseError.at(full, "base32_decode_strict: invalid base32 character")) if v0 < 0
    v1 = b32_val(s.byte_at(full + 1))
    return Err(ParseError.at(full + 1, "base32_decode_strict: invalid base32 character")) if v1 < 0
    if (v1 & 3) != 0
      return Err(ParseError.at(full + 1, "base32_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 3) | (v1 >> 2)).to_u8)
  elsif rem == 4
    v0 = b32_val(s.byte_at(full))
    return Err(ParseError.at(full, "base32_decode_strict: invalid base32 character")) if v0 < 0
    v1 = b32_val(s.byte_at(full + 1))
    return Err(ParseError.at(full + 1, "base32_decode_strict: invalid base32 character")) if v1 < 0
    v2 = b32_val(s.byte_at(full + 2))
    return Err(ParseError.at(full + 2, "base32_decode_strict: invalid base32 character")) if v2 < 0
    v3 = b32_val(s.byte_at(full + 3))
    return Err(ParseError.at(full + 3, "base32_decode_strict: invalid base32 character")) if v3 < 0
    if (v3 & 15) != 0
      return Err(ParseError.at(full + 3, "base32_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 3) | (v1 >> 2)).to_u8)
    out.push!((((v1 & 3) << 6) | (v2 << 1) | (v3 >> 4)).to_u8)
  elsif rem == 5
    v0 = b32_val(s.byte_at(full))
    return Err(ParseError.at(full, "base32_decode_strict: invalid base32 character")) if v0 < 0
    v1 = b32_val(s.byte_at(full + 1))
    return Err(ParseError.at(full + 1, "base32_decode_strict: invalid base32 character")) if v1 < 0
    v2 = b32_val(s.byte_at(full + 2))
    return Err(ParseError.at(full + 2, "base32_decode_strict: invalid base32 character")) if v2 < 0
    v3 = b32_val(s.byte_at(full + 3))
    return Err(ParseError.at(full + 3, "base32_decode_strict: invalid base32 character")) if v3 < 0
    v4 = b32_val(s.byte_at(full + 4))
    return Err(ParseError.at(full + 4, "base32_decode_strict: invalid base32 character")) if v4 < 0
    if (v4 & 1) != 0
      return Err(ParseError.at(full + 4, "base32_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 3) | (v1 >> 2)).to_u8)
    out.push!((((v1 & 3) << 6) | (v2 << 1) | (v3 >> 4)).to_u8)
    out.push!((((v3 & 15) << 4) | (v4 >> 1)).to_u8)
  elsif rem == 7
    v0 = b32_val(s.byte_at(full))
    return Err(ParseError.at(full, "base32_decode_strict: invalid base32 character")) if v0 < 0
    v1 = b32_val(s.byte_at(full + 1))
    return Err(ParseError.at(full + 1, "base32_decode_strict: invalid base32 character")) if v1 < 0
    v2 = b32_val(s.byte_at(full + 2))
    return Err(ParseError.at(full + 2, "base32_decode_strict: invalid base32 character")) if v2 < 0
    v3 = b32_val(s.byte_at(full + 3))
    return Err(ParseError.at(full + 3, "base32_decode_strict: invalid base32 character")) if v3 < 0
    v4 = b32_val(s.byte_at(full + 4))
    return Err(ParseError.at(full + 4, "base32_decode_strict: invalid base32 character")) if v4 < 0
    v5 = b32_val(s.byte_at(full + 5))
    return Err(ParseError.at(full + 5, "base32_decode_strict: invalid base32 character")) if v5 < 0
    v6 = b32_val(s.byte_at(full + 6))
    return Err(ParseError.at(full + 6, "base32_decode_strict: invalid base32 character")) if v6 < 0
    if (v6 & 7) != 0
      return Err(ParseError.at(full + 6, "base32_decode_strict: non-canonical trailing bits"))
    end
    out.push!(((v0 << 3) | (v1 >> 2)).to_u8)
    out.push!((((v1 & 3) << 6) | (v2 << 1) | (v3 >> 4)).to_u8)
    out.push!((((v3 & 15) << 4) | (v4 >> 1)).to_u8)
    out.push!((((v4 & 1) << 7) | (v5 << 2) | (v6 >> 3)).to_u8)
  end
  Ok(out)
end
