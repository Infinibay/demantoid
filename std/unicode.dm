# Demantoid Standard Library — Unicode & UTF-8 (RFC 3629 Codec, Display Width & Lean 4 Kernels)

module StdUnicode

# ============================================================
# Verified UTF-8 & Codepoint Kernels (Lean 4 Proved)
# ============================================================

pub verified total def unicode_is_cont_byte?(b: UInt8) -> res: Bool
  ensures res == (b >= 128_u8 && b <= 191_u8)

  b >= 128_u8 && b <= 191_u8
end

pub verified total def unicode_utf8_lead_len(b: UInt8) -> res: Int64
  ensures res == 0 || res == 1 || res == 2 || res == 3 || res == 4
  ensures b < 128_u8 ==> res == 1
  ensures (b >= 194_u8 && b <= 223_u8) ==> res == 2
  ensures (b >= 224_u8 && b <= 239_u8) ==> res == 3
  ensures (b >= 240_u8 && b <= 244_u8) ==> res == 4

  if b < 128_u8
    1
  else
    if b >= 194_u8 && b <= 223_u8
      2
    else
      if b >= 224_u8 && b <= 239_u8
        3
      else
        if b >= 240_u8 && b <= 244_u8
          4
        else
          0
        end
      end
    end
  end
end

pub verified total def unicode_valid_codepoint?(cp: Int64) -> res: Bool
  ensures res == (cp >= 0 && cp <= 1114111 && !(cp >= 55296 && cp <= 57343))

  cp >= 0 && cp <= 1114111 && !(cp >= 55296 && cp <= 57343)
end

pub verified total def unicode_encoded_len(cp: Int64) -> res: Int64
  ensures res >= 0 && res <= 4
  ensures (cp >= 0 && cp <= 127) ==> res == 1
  ensures (cp >= 128 && cp <= 2047) ==> res == 2
  ensures (cp >= 2048 && cp <= 55295) ==> res == 3
  ensures (cp >= 57344 && cp <= 65535) ==> res == 3
  ensures (cp >= 65536 && cp <= 1114111) ==> res == 4

  if cp < 0 || cp > 1114111 || (cp >= 55296 && cp <= 57343)
    0
  else
    if cp <= 127
      1
    else
      if cp <= 2047
        2
      else
        if cp <= 65535
          3
        else
          4
        end
      end
    end
  end
end

# ============================================================
# Internal RFC 3629 Strict UTF-8 Decoder
# Returns (codepoint, byte_len), or (-1, 0) on invalid UTF-8
# ============================================================

pub def unicode_decode_at(s: Str, pos: Int64) -> (Int64, Int64)
  len = s.size.to_int
  return (-1, 0) if pos < 0 || pos >= len

  b0 = s.byte_at(pos)
  if b0 < 128_u8
    return (b0.to_i64, 1)
  end

  seq_len = unicode_utf8_lead_len(b0)
  return (-1, 0) if seq_len == 0 || pos + seq_len > len

  if seq_len == 2
    b1 = s.byte_at(pos + 1)
    return (-1, 0) if !unicode_is_cont_byte?(b1)
    cp = ((b0.to_i64 & 31) << 6) | (b1.to_i64 & 63)
    (cp, 2)
  elsif seq_len == 3
    b1 = s.byte_at(pos + 1)
    b2 = s.byte_at(pos + 2)
    return (-1, 0) if !unicode_is_cont_byte?(b2)
    # Reject overlong 3-byte sequences (b0 == 0xE0 requires b1 >= 0xA0)
    if b0 == 224_u8
      return (-1, 0) if b1 < 160_u8 || b1 > 191_u8
      # Reject UTF-16 surrogates U+D800..U+DFFF (b0 == 0xED requires b1 <= 0x9F)
    elsif b0 == 237_u8
      return (-1, 0) if b1 < 128_u8 || b1 > 159_u8
    else
      return (-1, 0) if !unicode_is_cont_byte?(b1)
    end
    cp = ((b0.to_i64 & 15) << 12) | ((b1.to_i64 & 63) << 6) | (b2.to_i64 & 63)
    (cp, 3)
  else
    b1 = s.byte_at(pos + 1)
    b2 = s.byte_at(pos + 2)
    b3 = s.byte_at(pos + 3)
    return (-1, 0) if !unicode_is_cont_byte?(b2) || !unicode_is_cont_byte?(b3)
    # Reject overlong 4-byte sequences (b0 == 0xF0 requires b1 >= 0x90)
    if b0 == 240_u8
      return (-1, 0) if b1 < 144_u8 || b1 > 191_u8
      # Reject codepoints > U+10FFFF (b0 == 0xF4 requires b1 <= 0x8F)
    elsif b0 == 244_u8
      return (-1, 0) if b1 < 128_u8 || b1 > 143_u8
    else
      return (-1, 0) if !unicode_is_cont_byte?(b1)
    end
    cp = ((b0.to_i64 & 7) << 18) | ((b1.to_i64 & 63) << 12) | ((b2.to_i64 & 63) << 6) | (b3.to_i64 & 63)
    (cp, 4)
  end
end

# ============================================================
# Public UTF-8 Validation, Decoding, Encoding & Predicates
# ============================================================

pub def utf8_valid?(s: Str) -> Bool
  len = s.size.to_int
  pos = 0
  while pos < len
    cp, step = unicode_decode_at(s, pos)
    return false if step == 0 || cp < 0
    pos += step
  end
  true
end

pub def unicode_utf8_valid?(s: Str) -> Bool
  utf8_valid?(s)
end

pub def utf8_codepoints(s: Str) -> Array[Int64]
  len = s.size.to_int
  out = Array[Int64].with_capacity(len.to_u64)
  pos = 0
  while pos < len
    cp, step = unicode_decode_at(s, pos)
    if step == 0
      out.push!(65533)
      pos += 1
    else
      out.push!(cp)
      pos += step
    end
  end
  out
end

pub def utf8_char_count(s: Str) -> Int64
  len = s.size.to_int
  count = 0
  pos = 0
  while pos < len
    cp, step = unicode_decode_at(s, pos)
    if step == 0
      pos += 1
    else
      pos += step
    end
    count += 1
  end
  count
end

pub def utf8_encode_cp(cp: Int64) -> String
  n = unicode_encoded_len(cp)
  return "" if n == 0
  buf = StringBuf.with_capacity(n.to_u64)
  if n == 1
    buf.push_byte!(cp.to_u8)
  elsif n == 2
    buf.push_byte!((192 | ((cp >> 6) & 31)).to_u8)
    buf.push_byte!((128 | (cp & 63)).to_u8)
  elsif n == 3
    buf.push_byte!((224 | ((cp >> 12) & 15)).to_u8)
    buf.push_byte!((128 | ((cp >> 6) & 63)).to_u8)
    buf.push_byte!((128 | (cp & 63)).to_u8)
  else
    buf.push_byte!((240 | ((cp >> 18) & 7)).to_u8)
    buf.push_byte!((128 | ((cp >> 12) & 63)).to_u8)
    buf.push_byte!((128 | ((cp >> 6) & 63)).to_u8)
    buf.push_byte!((128 | (cp & 63)).to_u8)
  end
  buf.freeze
end

pub def unicode_is_combining?(cp: Int64) -> Bool
  return true if cp >= 768 && cp <= 879       # U+0300..U+036F Combining Diacritical Marks
  return true if cp >= 6832 && cp <= 6911     # U+1AB0..U+1AFF Combining Diacritical Marks Extended
  return true if cp >= 7616 && cp <= 7679     # U+1DC0..U+1DFF Combining Diacritical Marks Supplement
  return true if cp >= 8400 && cp <= 8447     # U+20D0..U+20FF Combining Diacritical Marks for Symbols
  return true if cp >= 65056 && cp <= 65071   # U+FE20..U+FE2F Combining Half Marks
  return true if cp >= 8203 && cp <= 8205     # U+200B..U+200D ZWSP / ZWNJ / ZWJ
  return true if cp >= 65024 && cp <= 65039   # U+FE00..U+FE0F Variation Selectors
  return true if cp == 65279                  # U+FEFF BOM / ZWNBSP
  false
end

pub def unicode_is_wide?(cp: Int64) -> Bool
  return true if cp >= 4352 && cp <= 4447       # U+1100..U+115F Hangul Jamo
  return true if cp == 9001 || cp == 9002       # U+2329..U+232A Angle Brackets
  return true if cp >= 11904 && cp <= 12350     # U+2E80..U+303E CJK Radicals & Symbols
  return true if cp >= 12352 && cp <= 42191     # U+3040..U+A4CF Kana, Bopomofo, CJK Unified, Yi
  return true if cp >= 44032 && cp <= 55203     # U+AC00..U+D7A3 Hangul Syllables
  return true if cp >= 63744 && cp <= 64255     # U+F900..U+FAFF CJK Compatibility Ideographs
  return true if cp >= 65040 && cp <= 65049     # U+FE10..U+FE19 Vertical Forms
  return true if cp >= 65072 && cp <= 65135     # U+FE30..U+FE6F CJK Compatibility Forms
  return true if cp >= 65280 && cp <= 65376     # U+FF00..U+FF60 Fullwidth Forms
  return true if cp >= 65504 && cp <= 65510     # U+FFE0..U+FFE6 Fullwidth Symbols
  return true if cp >= 127744 && cp <= 129791   # U+1F300..U+1FAFF Emojis & Pictographs
  return true if cp >= 131072 && cp <= 196605   # U+20000..U+2FFFD CJK Ext B..F
  return true if cp >= 196608 && cp <= 262141   # U+30000..U+3FFFD CJK Ext G+
  false
end

pub def unicode_cp_width(cp: Int64) -> Int64
  return 0 if cp < 32 || (cp >= 127 && cp <= 159)
  return 0 if unicode_is_combining?(cp)
  return 2 if unicode_is_wide?(cp)
  1
end

pub def utf8_display_width(s: Str) -> Int64
  len = s.size.to_int
  width = 0
  pos = 0
  while pos < len
    cp, step = unicode_decode_at(s, pos)
    if step == 0
      width += 1
      pos += 1
    else
      width += unicode_cp_width(cp)
      pos += step
    end
  end
  width
end

pub def unicode_is_whitespace?(cp: Int64) -> Bool
  return true if cp == 32 || (cp >= 9 && cp <= 13)
  return true if cp == 133 || cp == 160         # U+0085 NEL, U+00A0 NBSP
  return true if cp == 5760                     # U+1680 OGHAM SPACE MARK
  return true if cp >= 8192 && cp <= 8202       # U+2000..U+200A En/Em/Thin spaces
  return true if cp == 8232 || cp == 8233       # U+2028 Line Sep, U+2029 Para Sep
  return true if cp == 8239 || cp == 8287       # U+202F NNBSP, U+205F Math Space
  return true if cp == 12288                    # U+3000 Ideographic Space
  false
end

pub def unicode_reverse(s: Str) -> String
  len = s.size.to_int
  return "" if len == 0
  starts = Array[Int64].with_capacity(len.to_u64)
  lens = Array[Int64].with_capacity(len.to_u64)
  pos = 0
  while pos < len
    cp, step = unicode_decode_at(s, pos)
    actual = if step == 0 then 1 else step end
    starts.push!(pos)
    lens.push!(actual)
    pos += actual
  end
  buf = StringBuf.with_capacity(len.to_u64)
  i = starts.size.to_int - 1
  while i >= 0
    st = starts[i]
    ln = lens[i]
    buf << s.slice(st, st + ln)
    i -= 1
  end
  buf.freeze
end

pub def unicode_truncate(s: Str, max_chars: Int64) -> String
  return "" if max_chars <= 0 || s.empty?
  len = s.size.to_int
  pos = 0
  chars = 0
  while pos < len && chars < max_chars
    cp, step = unicode_decode_at(s, pos)
    actual = if step == 0 then 1 else step end
    pos += actual
    chars += 1
  end
  s.slice(0, pos).to_string
end
