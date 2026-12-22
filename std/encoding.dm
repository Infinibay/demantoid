# Demantoid Standard Library — Hex & Base64 Encoding (RFC 4648 + Lean 4 Verified Kernels)

module StdEncoding

pub verified total def hex_nibble_to_ascii(n: Int64) -> res: Int64
  requires n >= 0 && n <= 15
  ensures  (res >= 48 && res <= 57) || (res >= 65 && res <= 70)

  if n < 10
    48 + n
  else
    55 + n
  end
end

pub verified total def ascii_to_hex_nibble(b: Int64) -> res: Int64
  ensures res >= -1 && res <= 15

  if b >= 48 && b <= 57
    b - 48
  else
    if b >= 65 && b <= 70
      b - 55
    else
      if b >= 97 && b <= 102
        b - 87
      else
        -1
      end
    end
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

pub verified total def enc_base32_encoded_len(n: Int64) -> res: Int64
  requires n >= 0 && n <= 1000000000
  ensures  res >= 0 && (res % 8) == 0 && res >= n

  ((n + 4) / 5) * 8
end

def encoding_hex_lower_nibble(n: Int64) -> UInt8
  if n < 10 then (48 + n).to_u8 else (87 + n).to_u8 end
end

pub def hex_encode(data: Bytes) -> String
  len = data.size.to_int
  return "" if len == 0
  buf = StringBuf.with_capacity((len * 2).to_size)
  i = 0
  while i < len
    b = data.byte_at(i)
    hi = b >> 4_u8
    lo = b & 15_u8
    buf.push_byte!(if hi < 10_u8 then 48_u8 + hi else 55_u8 + hi end)
    buf.push_byte!(if lo < 10_u8 then 48_u8 + lo else 55_u8 + lo end)
    i += 1
  end
  buf.freeze
end

pub def hex_encode_lower(data: Bytes) -> String
  len = data.size.to_int
  return "" if len == 0
  buf = StringBuf.with_capacity((len * 2).to_size)
  i = 0
  while i < len
    b = data.byte_at(i)
    hi = b >> 4_u8
    lo = b & 15_u8
    buf.push_byte!(if hi < 10_u8 then 48_u8 + hi else 87_u8 + hi end)
    buf.push_byte!(if lo < 10_u8 then 48_u8 + lo else 87_u8 + lo end)
    i += 1
  end
  buf.freeze
end

pub def hex_valid?(hex: Str) -> Bool
  len = hex.size.to_int
  return false if (len % 2) != 0
  i = 0
  while i < len
    return false if ascii_to_hex_nibble(hex.byte_at(i).to_i64) < 0
    i += 1
  end
  true
end

pub def hex_decode(hex: Str) -> String
  len = hex.size.to_int
  return "" if len == 0 || (len % 2) != 0
  buf = StringBuf.with_capacity((len / 2).to_size)
  i = 0
  while i < len
    hi = ascii_to_hex_nibble(hex.byte_at(i).to_i64)
    lo = ascii_to_hex_nibble(hex.byte_at(i + 1).to_i64)
    return "" if hi < 0 || lo < 0
    buf.push_byte!((hi * 16 + lo).to_u8)
    i += 2
  end
  buf.freeze
end

def encoding_b64_char(idx: UInt32, url_safe: Bool) -> UInt8
  v = idx.to_u8
  if v < 26_u8
    65_u8 + v
  elsif v < 52_u8
    97_u8 + (v - 26_u8)
  elsif v < 62_u8
    48_u8 + (v - 52_u8)
  elsif v == 62_u8
    if url_safe then 45_u8 else 43_u8 end
  else
    if url_safe then 95_u8 else 47_u8 end
  end
end

def encoding_b64_val(b: UInt8, url_safe: Bool) -> Int64
  if b >= 65_u8 && b <= 90_u8
    (b - 65_u8).to_i64
  elsif b >= 97_u8 && b <= 122_u8
    (b - 97_u8).to_i64 + 26
  elsif b >= 48_u8 && b <= 57_u8
    (b - 48_u8).to_i64 + 52
  elsif !url_safe && b == 43_u8
    62
  elsif !url_safe && b == 47_u8
    63
  elsif url_safe && b == 45_u8
    62
  elsif url_safe && b == 95_u8
    63
  else
    -1
  end
end

def encoding_b64_encode_impl(data: Bytes, url_safe: Bool, pad: Bool) -> String
  len = data.size.to_int
  return "" if len == 0
  cap = ((len + 2) / 3) * 4
  buf = StringBuf.with_capacity(cap.to_size)

  # Stack 64-byte lookup table (zero branches in inner loop, 0 heap alloc)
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

  buf.freeze
end

def encoding_b64_decode_impl(s: Str, url_safe: Bool) -> String
  len = s.size.to_int
  return "" if len == 0
  cap = base64_decoded_max_len(len)
  buf = StringBuf.with_capacity(cap.to_size)

  acc: UInt32 = 0_u32
  bits: UInt32 = 0_u32
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 61_u8
      break
    end
    # Skip ASCII whitespace
    if b == 32_u8 || b == 10_u8 || b == 13_u8 || b == 9_u8
      i += 1
      next
    end
    v = encoding_b64_val(b, url_safe)
    return "" if v < 0
    acc = ((acc << 6_u32) | v.to_u32) & 0xFFFFFF_u32
    bits += 6_u32
    if bits >= 8_u32
      bits -= 8_u32
      out_byte = ((acc >> bits) & 255_u32).to_u8
      buf.push_byte!(out_byte)
    end
    i += 1
  end

  buf.freeze
end

pub def base64_encode(data: Bytes) -> String
  encoding_b64_encode_impl(data, false, true)
end

pub def base64_decode(s: Str) -> String
  encoding_b64_decode_impl(s, false)
end

pub def base64url_encode(data: Bytes) -> String
  encoding_b64_encode_impl(data, true, false)
end

pub def base64url_decode(s: Str) -> String
  encoding_b64_decode_impl(s, true)
end

# ---------------------------------------------------------------------------
# Strict Canonical Base64 Decoder (RFC 4648 Section 3.5)
# ---------------------------------------------------------------------------

pub def base64_decode_strict(s: Str) -> Result[Array[UInt8], String]
  len = s.size.to_int
  out = Array[UInt8].new
  return Ok(out) if len == 0
  return Err("strict base64 length must be a multiple of 4") if (len % 4) != 0

  i = 0
  while i < len
    b0 = s.byte_at(i)
    b1 = s.byte_at(i + 1)
    b2 = s.byte_at(i + 2)
    b3 = s.byte_at(i + 3)

    v0 = encoding_b64_val(b0, false)
    v1 = encoding_b64_val(b1, false)
    return Err("invalid base64 character at offset #{i}") if v0 < 0 || v1 < 0

    is_last = (i + 4) == len
    if b2 == 61_u8
      return Err("invalid base64 padding") if !is_last || b3 != 61_u8
      # Canonical check: lower 4 bits of v1 must be 0
      return Err("non-canonical base64 trailing bits") if (v1 & 15) != 0
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
    elsif b3 == 61_u8
      return Err("invalid base64 padding") if !is_last
      v2 = encoding_b64_val(b2, false)
      return Err("invalid base64 character at offset #{i + 2}") if v2 < 0
      # Canonical check: lower 2 bits of v2 must be 0
      return Err("non-canonical base64 trailing bits") if (v2 & 3) != 0
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
      out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
    else
      v2 = encoding_b64_val(b2, false)
      v3 = encoding_b64_val(b3, false)
      return Err("invalid base64 character at offset #{i + 2}") if v2 < 0 || v3 < 0
      out.push!(((v0 << 2) | (v1 >> 4)).to_u8)
      out.push!((((v1 & 15) << 4) | (v2 >> 2)).to_u8)
      out.push!((((v2 & 3) << 6) | v3).to_u8)
    end
    i += 4
  end
  Ok(out)
end

# ---------------------------------------------------------------------------
# RFC 4648 Base32 Codec (Alphabet A-Z, 2-7, '=' padding)
# ---------------------------------------------------------------------------

def enc_b32_char(idx: UInt64) -> UInt8
  if idx < 26_u64
    (65_u64 + idx).to_u8
  else
    (50_u64 + (idx - 26_u64)).to_u8
  end
end

def enc_b32_val(b: UInt8) -> Int64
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
  cap = enc_base32_encoded_len(n)
  buf = StringBuf.with_capacity(cap.to_size)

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
        buf.push_byte!(enc_b32_char((bits >> shift) & 31_u64))
      else
        buf.push_byte!(61_u8)
      end
      c += 1
    end
    i += chunk
  end
  buf.freeze
end

pub def base32_decode(s: Str) -> Result[Array[UInt8], String]
  len = s.size.to_int
  out = Array[UInt8].new
  return Ok(out) if len == 0

  acc: UInt64 = 0_u64
  bits = 0
  seen_pad = false
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 61_u8
      seen_pad = true
      i += 1
      next
    end
    if b == 32_u8 || b == 10_u8 || b == 13_u8 || b == 9_u8
      i += 1
      next
    end
    return Err("unexpected base32 data after padding") if seen_pad
    v = enc_b32_val(b)
    return Err("invalid base32 character at offset #{i}") if v < 0
    acc = (acc << 5_u64) | v.to_u64
    bits += 5
    if bits >= 8
      bits -= 8
      out.push!(((acc >> bits.to_u64) & 255_u64).to_u8)
    end
    i += 1
  end
  Ok(out)
end

# ---------------------------------------------------------------------------
# Base58 Codec (Bitcoin Alphabet: 123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz)
# ---------------------------------------------------------------------------

def enc_b58_alphabet -> Str
  "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz"
end

def enc_b58_val(b: UInt8) -> Int64
  alpha = enc_b58_alphabet
  i = 0
  while i < 58
    return i if alpha.byte_at(i) == b
    i += 1
  end
  -1
end

pub def base58_encode(data: Bytes) -> String
  n = data.size.to_int
  return "" if n == 0

  # Count leading zero bytes
  zeros = 0
  while zeros < n && data.byte_at(zeros) == 0_u8
    zeros += 1
  end

  # Base-256 -> Base-58 conversion in little-endian digits
  digits = Array[UInt8].new
  i = zeros
  while i < n
    carry = data.byte_at(i).to_i64
    j = 0
    dlen = digits.size.to_int
    while j < dlen
      val = digits[j].to_i64 * 256 + carry
      digits[j] = (val % 58).to_u8
      carry = val / 58
      j += 1
    end
    while carry > 0
      digits.push!((carry % 58).to_u8)
      carry = carry / 58
    end
    i += 1
  end

  alpha = enc_b58_alphabet
  buf = StringBuf.with_capacity((zeros + digits.size.to_int + 1).to_size)
  z = 0
  while z < zeros
    buf.push_byte!(49_u8) # '1'
    z += 1
  end
  k = digits.size.to_int - 1
  while k >= 0
    buf.push_byte!(alpha.byte_at(digits[k].to_i64))
    k -= 1
  end
  buf.freeze
end

pub def base58_decode(s: Str) -> Result[Array[UInt8], String]
  len = s.size.to_int
  out = Array[UInt8].new
  return Ok(out) if len == 0

  zeros = 0
  while zeros < len && s.byte_at(zeros) == 49_u8
    zeros += 1
  end

  bytes_le = Array[UInt8].new
  i = zeros
  while i < len
    v = enc_b58_val(s.byte_at(i))
    return Err("invalid base58 character at offset #{i}") if v < 0
    carry = v
    j = 0
    blen = bytes_le.size.to_int
    while j < blen
      val = bytes_le[j].to_i64 * 58 + carry
      bytes_le[j] = (val & 255).to_u8
      carry = val >> 8
      j += 1
    end
    while carry > 0
      bytes_le.push!((carry & 255).to_u8)
      carry = carry >> 8
    end
    i += 1
  end

  z = 0
  while z < zeros
    out.push!(0_u8)
    z += 1
  end
  k = bytes_le.size.to_int - 1
  while k >= 0
    out.push!(bytes_le[k])
    k -= 1
  end
  Ok(out)
end

# ---------------------------------------------------------------------------
# LEB128 Unsigned & ZigZag Signed Varint Codec
# ---------------------------------------------------------------------------

pub struct VarintDecoded
  value: UInt64
  bytes_read: Int64
end

pub def varint_encode(val: UInt64) -> Array[UInt8]
  out = Array[UInt8].with_capacity(10)
  v = val
  while true
    byte = (v & 127_u64).to_u8
    v = v >> 7_u64
    if v != 0_u64
      out.push!(byte | 128_u8)
    else
      out.push!(byte)
      break
    end
  end
  out
end

pub def varint_decode(data: Array[UInt8], start: Int64) -> Result[VarintDecoded, String]
  n = data.size.to_int
  return Err("varint start offset out of bounds") if start < 0 || start >= n
  result: UInt64 = 0_u64
  shift: UInt64 = 0_u64
  i = start
  while i < n
    b = data[i].to_u64
    return Err("LEB128 varint overflow (> 10 bytes)") if shift >= 64_u64
    if shift == 63_u64 && (b & 127_u64) > 1_u64
      return Err("LEB128 varint overflows UInt64")
    end
    result = result | ((b & 127_u64) << shift)
    i += 1
    if (b & 128_u64) == 0_u64
      return Ok(VarintDecoded.new(value: result, bytes_read: i - start))
    end
    shift += 7_u64
  end
  Err("truncated LEB128 varint")
end

pub def varint_encode_signed(val: Int64) -> Array[UInt8]
  # ZigZag encoding: 0->0, -1->1, 1->2, -2->3, ...
  zz: UInt64 = if val >= 0
    val.to_u64 << 1_u64
  else
    ((-val - 1).to_u64 << 1_u64) | 1_u64
  end
  varint_encode(zz)
end

pub def varint_decode_signed(data: Array[UInt8], start: Int64) -> Result[Int64, String]
  dec = try varint_decode(data, start)
  zz = dec.value
  if (zz & 1_u64) == 0_u64
    Ok((zz >> 1_u64).to_i64)
  else
    Ok(-((zz >> 1_u64).to_i64) - 1)
  end
end
