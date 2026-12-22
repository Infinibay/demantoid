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
