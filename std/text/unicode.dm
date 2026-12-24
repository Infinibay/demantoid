# Demantoid Standard Library — Unicode & UTF-8
# Strict RFC 3629 codec, display width, properties, case folding,
# Latin/combining NFD & NFC normalization, and UAX #29 grapheme clusters.

module StdTextUnicode

import std.error

# ============================================================
# Verified RFC 3629 UTF-8 Length & Bounds Kernels (Formally Verified)
# ============================================================

pub verified total def utf8_lead_len(b: UInt8) -> res: Int64
  requires b >= 0_u8 && b <= 255_u8
  ensures  res >= 0 && res <= 4
  ensures  b < 128_u8 ==> res == 1
  ensures  (b >= 128_u8 && b <= 193_u8) ==> res == 0
  ensures  (b >= 194_u8 && b <= 223_u8) ==> res == 2
  ensures  (b >= 224_u8 && b <= 239_u8) ==> res == 3
  ensures  (b >= 240_u8 && b <= 244_u8) ==> res == 4
  ensures  b >= 245_u8 ==> res == 0

  match b
    when 0_u8..127_u8 then 1
    when 194_u8..223_u8 then 2
    when 224_u8..239_u8 then 3
    when 240_u8..244_u8 then 4
    when _ then 0
  end
end

pub verified total def encoded_len(cp: Int64) -> res: Int64
  ensures res >= 0 && res <= 4
  ensures (cp < 0 || cp > 1114111) ==> res == 0
  ensures (cp >= 55296 && cp <= 57343) ==> res == 0
  ensures (cp >= 0 && cp <= 127) ==> res == 1
  ensures (cp >= 128 && cp <= 2047) ==> res == 2
  ensures (cp >= 2048 && cp <= 55295) ==> res == 3
  ensures (cp >= 57344 && cp <= 65535) ==> res == 3
  ensures (cp >= 65536 && cp <= 1114111) ==> res == 4

  match cp
    when 0..127 then 1
    when 128..2047 then 2
    when 2048..55295, 57344..65535 then 3
    when 65536..1114111 then 4
    when _ then 0
  end
end

# ============================================================
# Strict RFC 3629 UTF-8 Decoding & Encoding
# ============================================================

def is_cont_byte?(b: UInt8) -> Bool
  b >= 128_u8 && b <= 191_u8
end

pub def valid_codepoint?(cp: Int64) -> Bool
  cp >= 0 && cp <= 1114111 && !(cp >= 55296 && cp <= 57343)
end

def decode_raw(s: StrView, pos: Int64) -> (Int64, Int64)
  len = s.size
  return (-1, 0) if pos < 0 || pos >= len

  b0 = s.byte_at(pos)
  if b0 < 128_u8
    return (b0.to_i64, 1)
  end

  seq_len = utf8_lead_len(b0)
  return (-1, 0) if seq_len == 0 || pos + seq_len > len

  if seq_len == 2
    b1 = s.byte_at(pos + 1)
    return (-1, 0) if !is_cont_byte?(b1)
    cp = ((b0.to_i64 & 31) << 6) | (b1.to_i64 & 63)
    (cp, 2)
  elsif seq_len == 3
    b1 = s.byte_at(pos + 1)
    b2 = s.byte_at(pos + 2)
    return (-1, 0) if !is_cont_byte?(b2)
    if b0 == 224_u8
      return (-1, 0) if b1 < 160_u8 || b1 > 191_u8
    elsif b0 == 237_u8
      return (-1, 0) if b1 < 128_u8 || b1 > 159_u8
    else
      return (-1, 0) if !is_cont_byte?(b1)
    end
    cp = ((b0.to_i64 & 15) << 12) | ((b1.to_i64 & 63) << 6) | (b2.to_i64 & 63)
    (cp, 3)
  else
    b1 = s.byte_at(pos + 1)
    b2 = s.byte_at(pos + 2)
    b3 = s.byte_at(pos + 3)
    return (-1, 0) if !is_cont_byte?(b2) || !is_cont_byte?(b3)
    if b0 == 240_u8
      return (-1, 0) if b1 < 144_u8 || b1 > 191_u8
    elsif b0 == 244_u8
      return (-1, 0) if b1 < 128_u8 || b1 > 143_u8
    else
      return (-1, 0) if !is_cont_byte?(b1)
    end
    cp = ((b0.to_i64 & 7) << 18) | ((b1.to_i64 & 63) << 12) | ((b2.to_i64 & 63) << 6) | (b3.to_i64 & 63)
    (cp, 4)
  end
end

pub def decode_at(s: StrView, pos: Int64) -> Option[(Int64, Int64)]
  cp, step = decode_raw(s, pos)
  if step == 0 || cp < 0
    None
  else
    Some((cp, step))
  end
end

pub def valid?(s: StrView) -> Bool = s.valid_utf8?
pub def codepoints(s: StrView) -> Array[Int64] = s.codepoints
pub def char_count(s: StrView) -> Int64 = s.char_count

def push_encoded_cp!(mut buf: String, cp: Int64)
  c = if encoded_len(cp) == 0 then 65533 else cp end
  n = encoded_len(c)
  if n == 1
    buf.push_byte!(c.to_u8)
  elsif n == 2
    buf.push_byte!((192 | ((c >> 6) & 31)).to_u8)
    buf.push_byte!((128 | (c & 63)).to_u8)
  elsif n == 3
    buf.push_byte!((224 | ((c >> 12) & 15)).to_u8)
    buf.push_byte!((128 | ((c >> 6) & 63)).to_u8)
    buf.push_byte!((128 | (c & 63)).to_u8)
  else
    buf.push_byte!((240 | ((c >> 18) & 7)).to_u8)
    buf.push_byte!((128 | ((c >> 12) & 63)).to_u8)
    buf.push_byte!((128 | ((c >> 6) & 63)).to_u8)
    buf.push_byte!((128 | (c & 63)).to_u8)
  end
end

pub def encode_char(cp: Int64) -> Result[String, ParseError]
  n = encoded_len(cp)
  if n == 0
    return Err(ParseError.simple("invalid Unicode scalar value: #{cp}"))
  end
  mut buf = String.with_capacity(n)
  push_encoded_cp!(mut buf, cp)
  Ok(buf)
end

pub def from_codepoints(cps: Array[Int64]) -> String
  n = cps.size.to_int
  return "" if n == 0
  mut buf = String.with_capacity(n * 2)
  i = 0
  while i < n
    push_encoded_cp!(mut buf, cps[i])
    i += 1
  end
  buf
end

# ============================================================
# Unicode Character Properties & Display Width
# ============================================================

pub def is_combining?(cp: Int64) -> Bool
  return true if cp >= 768 && cp <= 879       # U+0300..U+036F Combining Diacritical Marks
  return true if cp >= 6832 && cp <= 6911     # U+1AB0..U+1AFF Combining Diacritical Marks Extended
  return true if cp >= 7616 && cp <= 7679     # U+1DC0..U+1DFF Combining Diacritical Marks Supplement
  return true if cp >= 8400 && cp <= 8447     # U+20D0..U+20FF Combining Diacritical Marks for Symbols
  return true if cp >= 65056 && cp <= 65071   # U+FE20..U+FE2F Combining Half Marks
  false
end

def is_zero_width_format?(cp: Int64) -> Bool
  return true if cp >= 8203 && cp <= 8205     # U+200B..U+200D ZWSP / ZWNJ / ZWJ
  return true if cp >= 65024 && cp <= 65039   # U+FE00..U+FE0F Variation Selectors
  return true if cp == 65279                  # U+FEFF BOM / ZWNBSP
  return true if cp >= 917760 && cp <= 917999 # U+E0100..U+E01EF Variation Selectors Supplement
  false
end

pub def is_wide?(cp: Int64) -> Bool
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

pub def char_width(cp: Int64) -> Int64
  return 0 if cp < 32 || (cp >= 127 && cp <= 159)
  return 0 if is_combining?(cp) || is_zero_width_format?(cp)
  return 2 if is_wide?(cp)
  1
end

pub def display_width(s: StrView) -> Int64 = s.display_width

pub def is_whitespace?(cp: Int64) -> Bool
  return true if cp == 32 || (cp >= 9 && cp <= 13)
  return true if cp == 133 || cp == 160         # U+0085 NEL, U+00A0 NBSP
  return true if cp == 5760                     # U+1680 OGHAM SPACE MARK
  return true if cp >= 8192 && cp <= 8202       # U+2000..U+200A En/Em/Thin spaces
  return true if cp == 8232 || cp == 8233       # U+2028 Line Sep, U+2029 Para Sep
  return true if cp == 8239 || cp == 8287       # U+202F NNBSP, U+205F Math Space
  return true if cp == 12288                    # U+3000 Ideographic Space
  false
end

pub def is_digit?(cp: Int64) -> Bool
  return true if cp >= 48 && cp <= 57           # ASCII 0-9
  return true if cp >= 65296 && cp <= 65305     # Fullwidth 0-9 (U+FF10..U+FF19)
  return true if cp >= 1632 && cp <= 1641       # Arabic-Indic (U+0660..U+0669)
  return true if cp >= 1776 && cp <= 1785       # Extended Arabic-Indic (U+06F0..U+06F9)
  return true if cp >= 2406 && cp <= 2415       # Devanagari (U+0966..U+096F)
  false
end

pub def is_letter?(cp: Int64) -> Bool
  return true if (cp >= 65 && cp <= 90) || (cp >= 97 && cp <= 122) # ASCII
  return true if cp == 170 || cp == 181 || cp == 186               # ª µ º
  return true if cp >= 192 && cp <= 214                            # Latin-1 U+00C0..U+00D6
  return true if cp >= 216 && cp <= 246                            # Latin-1 U+00D8..U+00F6
  return true if cp >= 248 && cp <= 255                            # Latin-1 U+00F8..U+00FF
  return true if cp >= 256 && cp <= 591                            # Latin Ext-A & Ext-B (U+0100..U+024F)
  return true if cp >= 7680 && cp <= 7935                          # Latin Ext Additional (U+1E00..U+1EFF)
  # Greek & Coptic
  return true if cp == 902 || (cp >= 904 && cp <= 906) || cp == 908 || (cp >= 910 && cp <= 929)
  return true if cp >= 931 && cp <= 1023                           # U+03A3..U+03FF
  # Cyrillic
  return true if cp >= 1024 && cp <= 1153                          # U+0400..U+0481
  return true if cp >= 1162 && cp <= 1327                          # U+048A..U+052F
  # Hebrew, Arabic, Devanagari, Kana, CJK, Hangul
  return true if cp >= 1488 && cp <= 1514                          # Hebrew
  return true if cp >= 1568 && cp <= 1610                          # Arabic
  return true if cp >= 2308 && cp <= 2361                          # Devanagari
  return true if cp >= 12353 && cp <= 12438                        # Hiragana
  return true if cp >= 12449 && cp <= 12538                        # Katakana
  return true if cp >= 19968 && cp <= 40959                        # CJK Unified Ideographs
  return true if cp >= 44032 && cp <= 55203                        # Hangul Syllables
  false
end

# ============================================================
# Case Conversion & Case Folding (ASCII, Latin-1, Latin Ext-A, Greek, Cyrillic)
# ============================================================

pub def to_lower_cp(cp: Int64) -> Int64
  # ASCII A-Z -> a-z
  return cp + 32 if cp >= 65 && cp <= 90
  # Latin-1 Supplement U+00C0..U+00D6, U+00D8..U+00DE
  return cp + 32 if (cp >= 192 && cp <= 214) || (cp >= 216 && cp <= 222)
  # Latin Extended-A U+0100..U+017F
  if cp >= 256 && cp <= 383
    return cp + 1 if cp <= 302 && (cp % 2) == 0
    return 105 if cp == 304 # İ -> i
    return cp + 1 if cp >= 306 && cp <= 310 && (cp % 2) == 0
    return cp + 1 if cp >= 313 && cp <= 327 && (cp % 2) == 1
    return cp + 1 if cp >= 330 && cp <= 374 && (cp % 2) == 0
    return 255 if cp == 376 # Ÿ -> ÿ
    return cp + 1 if cp >= 377 && cp <= 381 && (cp % 2) == 1
    return cp
  end
  # Greek U+0386..U+03AB
  return 940 if cp == 902                           # Ά -> ά
  return cp + 37 if cp >= 904 && cp <= 906          # ΈΉΊ -> έήί
  return 972 if cp == 908                           # Ό -> ό
  return cp + 63 if cp == 910 || cp == 911          # ΎΏ -> ύώ
  return cp + 32 if (cp >= 913 && cp <= 929) || (cp >= 931 && cp <= 939) # Α..Ρ, Σ..Ϋ
  # Cyrillic U+0400..U+042F & extended pairs
  return cp + 80 if cp >= 1024 && cp <= 1039        # Ѐ..Џ (incl. Ё -> ё)
  return cp + 32 if cp >= 1040 && cp <= 1071        # А..Я -> а..я
  return cp + 1 if cp >= 1120 && cp <= 1152 && (cp % 2) == 0
  return cp + 1 if cp >= 1162 && cp <= 1214 && (cp % 2) == 0
  return cp + 1 if cp >= 1217 && cp <= 1229 && (cp % 2) == 1
  return cp + 1 if cp >= 1232 && cp <= 1278 && (cp % 2) == 0
  cp
end

pub def to_upper_cp(cp: Int64) -> Int64
  # ASCII a-z -> A-Z
  return cp - 32 if cp >= 97 && cp <= 122
  # Latin-1 Supplement
  return 924 if cp == 181                           # µ -> Μ
  return cp - 32 if (cp >= 224 && cp <= 246) || (cp >= 248 && cp <= 254)
  return 376 if cp == 255                           # ÿ -> Ÿ
  # Latin Extended-A U+0100..U+017F
  if cp >= 256 && cp <= 383
    return cp - 1 if cp >= 257 && cp <= 303 && (cp % 2) == 1
    return 73 if cp == 305 # ı -> I
    return cp - 1 if cp >= 307 && cp <= 311 && (cp % 2) == 1
    return cp - 1 if cp >= 314 && cp <= 328 && (cp % 2) == 0
    return cp - 1 if cp >= 331 && cp <= 375 && (cp % 2) == 1
    return cp - 1 if cp >= 378 && cp <= 382 && (cp % 2) == 0
    return 83 if cp == 383 # ſ -> S
    return cp
  end
  # Greek U+03AC..U+03CE
  return 902 if cp == 940                           # ά -> Ά
  return cp - 37 if cp >= 941 && cp <= 943          # έήί -> ΈΉΊ
  return 908 if cp == 972                           # ό -> Ό
  return cp - 63 if cp == 973 || cp == 974          # ύώ -> ΎΏ
  return 931 if cp == 962                           # ς (final sigma) -> Σ
  return cp - 32 if (cp >= 945 && cp <= 961) || (cp >= 963 && cp <= 971) # α..ρ, σ..ϋ
  # Cyrillic U+0430..U+045F & extended pairs
  return cp - 32 if cp >= 1072 && cp <= 1103        # а..я -> А..Я
  return cp - 80 if cp >= 1104 && cp <= 1119        # ѐ..џ (incl. ё -> Ё)
  return cp - 1 if cp >= 1121 && cp <= 1153 && (cp % 2) == 1
  return cp - 1 if cp >= 1163 && cp <= 1215 && (cp % 2) == 1
  return cp - 1 if cp >= 1218 && cp <= 1230 && (cp % 2) == 0
  return cp - 1 if cp >= 1233 && cp <= 1279 && (cp % 2) == 1
  cp
end

def case_fold_cp(cp: Int64) -> Int64
  # Greek final sigma ς (U+03C2) folds to σ (U+03C3)
  return 963 if cp == 962
  to_lower_cp(cp)
end

pub def to_lower(s: StrView) -> String
  len = s.size
  return "" if len == 0
  mut buf = String.with_capacity(len)
  pos = 0
  while pos < len
    cp, step = decode_raw(s, pos)
    if step == 0
      push_encoded_cp!(mut buf, 65533)
      pos += 1
    else
      push_encoded_cp!(mut buf, to_lower_cp(cp))
      pos += step
    end
  end
  buf
end

pub def to_upper(s: StrView) -> String
  len = s.size
  return "" if len == 0
  mut buf = String.with_capacity(len)
  pos = 0
  while pos < len
    cp, step = decode_raw(s, pos)
    if step == 0
      push_encoded_cp!(mut buf, 65533)
      pos += 1
    else
      push_encoded_cp!(mut buf, to_upper_cp(cp))
      pos += step
    end
  end
  buf
end

# ============================================================
# Unicode Normalization (NFD & NFC — Latin, Accented & Combining)
# ============================================================

def combining_class(cp: Int64) -> Int64
  return 0 if cp < 768 || cp > 879
  # Overlay (CCC 1)
  return 1 if cp >= 820 && cp <= 824
  # Attached Below (CCC 202): cedilla U+0327, ogonek U+0328, palatalized/retroflex hooks
  return 202 if cp == 801 || cp == 802 || cp == 807 || cp == 808
  # Attached Above Right (CCC 216): horn U+031B
  return 216 if cp == 795
  # Below (CCC 220)
  return 220 if (cp >= 790 && cp <= 793) || (cp >= 796 && cp <= 800) || (cp >= 803 && cp <= 806)
  return 220 if (cp >= 809 && cp <= 819) || (cp >= 825 && cp <= 828) || (cp >= 839 && cp <= 841)
  return 220 if cp == 845 || cp == 846 || (cp >= 851 && cp <= 854) || cp == 857 || cp == 858
  # Above (CCC 230)
  return 230 if (cp >= 768 && cp <= 788) || (cp >= 829 && cp <= 836) || cp == 838
  return 230 if (cp >= 842 && cp <= 844) || (cp >= 848 && cp <= 850) || cp == 855 || cp == 859
  return 230 if cp >= 867 && cp <= 879
  # Above Right (CCC 232)
  return 232 if cp == 789 || cp == 794
  # Double Below (CCC 233) / Double Above (CCC 234)
  return 233 if cp == 860 || cp == 863 || cp == 866
  return 234 if cp == 861 || cp == 862 || cp == 864 || cp == 865
  # Iota Subscript (CCC 240)
  return 240 if cp == 837
  0
end

# Canonical 2-codepoint decomposition (returns (-1, -1) if none)
def decompose_pair(cp: Int64) -> (Int64, Int64)
  # Latin-1 Supplement U+00C0..U+00FF
  if cp >= 192 && cp <= 255
    return (65, 768) if cp == 192  # À
    return (65, 769) if cp == 193  # Á
    return (65, 770) if cp == 194  # Â
    return (65, 771) if cp == 195  # Ã
    return (65, 776) if cp == 196  # Ä
    return (65, 778) if cp == 197  # Å
    return (67, 807) if cp == 199  # Ç
    return (69, 768) if cp == 200  # È
    return (69, 769) if cp == 201  # É
    return (69, 770) if cp == 202  # Ê
    return (69, 776) if cp == 203  # Ë
    return (73, 768) if cp == 204  # Ì
    return (73, 769) if cp == 205  # Í
    return (73, 770) if cp == 206  # Î
    return (73, 776) if cp == 207  # Ï
    return (78, 771) if cp == 209  # Ñ
    return (79, 768) if cp == 210  # Ò
    return (79, 769) if cp == 211  # Ó
    return (79, 770) if cp == 212  # Ô
    return (79, 771) if cp == 213  # Õ
    return (79, 776) if cp == 214  # Ö
    return (85, 768) if cp == 217  # Ù
    return (85, 769) if cp == 218  # Ú
    return (85, 770) if cp == 219  # Û
    return (85, 776) if cp == 220  # Ü
    return (89, 769) if cp == 221  # Ý
    return (97, 768) if cp == 224  # à
    return (97, 769) if cp == 225  # á
    return (97, 770) if cp == 226  # â
    return (97, 771) if cp == 227  # ã
    return (97, 776) if cp == 228  # ä
    return (97, 778) if cp == 229  # å
    return (99, 807) if cp == 231  # ç
    return (101, 768) if cp == 232 # è
    return (101, 769) if cp == 233 # é
    return (101, 770) if cp == 234 # ê
    return (101, 776) if cp == 235 # ë
    return (105, 768) if cp == 236 # ì
    return (105, 769) if cp == 237 # í
    return (105, 770) if cp == 238 # î
    return (105, 776) if cp == 239 # ï
    return (110, 771) if cp == 241 # ñ
    return (111, 768) if cp == 242 # ò
    return (111, 769) if cp == 243 # ó
    return (111, 770) if cp == 244 # ô
    return (111, 771) if cp == 245 # õ
    return (111, 776) if cp == 246 # ö
    return (117, 768) if cp == 249 # ù
    return (117, 769) if cp == 250 # ú
    return (117, 770) if cp == 251 # û
    return (117, 776) if cp == 252 # ü
    return (121, 769) if cp == 253 # ý
    return (121, 776) if cp == 255 # ÿ
    return (-1, -1)
  end

  # Latin Extended-A U+0100..U+017E
  if cp >= 256 && cp <= 382
    return (65, 772) if cp == 256  # Ā
    return (97, 772) if cp == 257  # ā
    return (65, 774) if cp == 258  # Ă
    return (97, 774) if cp == 259  # ă
    return (65, 808) if cp == 260  # Ą
    return (97, 808) if cp == 261  # ą
    return (67, 769) if cp == 262  # Ć
    return (99, 769) if cp == 263  # ć
    return (67, 770) if cp == 264  # Ĉ
    return (99, 770) if cp == 265  # ĉ
    return (67, 775) if cp == 266  # Ċ
    return (99, 775) if cp == 267  # ċ
    return (67, 780) if cp == 268  # Č
    return (99, 780) if cp == 269  # č
    return (68, 780) if cp == 270  # Ď
    return (100, 780) if cp == 271 # ď
    return (69, 772) if cp == 274  # Ē
    return (101, 772) if cp == 275 # ē
    return (69, 774) if cp == 276  # Ĕ
    return (101, 774) if cp == 277 # ĕ
    return (69, 775) if cp == 278  # Ė
    return (101, 775) if cp == 279 # ė
    return (69, 808) if cp == 280  # Ę
    return (101, 808) if cp == 281 # ę
    return (69, 780) if cp == 282  # Ě
    return (101, 780) if cp == 283 # ě
    return (71, 770) if cp == 284  # Ĝ
    return (103, 770) if cp == 285 # ĝ
    return (71, 774) if cp == 286  # Ğ
    return (103, 774) if cp == 287 # ğ
    return (71, 775) if cp == 288  # Ġ
    return (103, 775) if cp == 289 # ġ
    return (71, 807) if cp == 290  # Ģ
    return (103, 807) if cp == 291 # ģ
    return (72, 770) if cp == 292  # Ĥ
    return (104, 770) if cp == 293 # ĥ
    return (73, 771) if cp == 296  # Ĩ
    return (105, 771) if cp == 297 # ĩ
    return (73, 772) if cp == 298  # Ī
    return (105, 772) if cp == 299 # ī
    return (73, 774) if cp == 300  # Ĭ
    return (105, 774) if cp == 301 # ĭ
    return (73, 808) if cp == 302  # Į
    return (105, 808) if cp == 303 # į
    return (73, 775) if cp == 304  # İ
    return (74, 770) if cp == 308  # Ĵ
    return (106, 770) if cp == 309 # ĵ
    return (75, 807) if cp == 310  # Ķ
    return (107, 807) if cp == 311 # ķ
    return (76, 769) if cp == 313  # Ĺ
    return (108, 769) if cp == 314 # ĺ
    return (76, 807) if cp == 315  # Ļ
    return (108, 807) if cp == 316 # ļ
    return (76, 780) if cp == 317  # Ľ
    return (108, 780) if cp == 318 # ľ
    return (78, 769) if cp == 323  # Ń
    return (110, 769) if cp == 324 # ń
    return (78, 807) if cp == 325  # Ņ
    return (110, 807) if cp == 326 # ņ
    return (78, 780) if cp == 327  # Ň
    return (110, 780) if cp == 328 # ň
    return (79, 772) if cp == 332  # Ō
    return (111, 772) if cp == 333 # ō
    return (79, 774) if cp == 334  # Ŏ
    return (111, 774) if cp == 335 # ŏ
    return (79, 779) if cp == 336  # Ő
    return (111, 779) if cp == 337 # ő
    return (82, 769) if cp == 340  # Ŕ
    return (114, 769) if cp == 341 # ŕ
    return (82, 807) if cp == 342  # Ŗ
    return (114, 807) if cp == 343 # ŗ
    return (82, 780) if cp == 344  # Ř
    return (114, 780) if cp == 345 # ř
    return (83, 769) if cp == 346  # Ś
    return (115, 769) if cp == 347 # ś
    return (83, 770) if cp == 348  # Ŝ
    return (115, 770) if cp == 349 # ŝ
    return (83, 807) if cp == 350  # Ş
    return (115, 807) if cp == 351 # ş
    return (83, 780) if cp == 352  # Š
    return (115, 780) if cp == 353 # š
    return (84, 807) if cp == 354  # Ţ
    return (116, 807) if cp == 355 # ţ
    return (84, 780) if cp == 356  # Ť
    return (116, 780) if cp == 357 # ť
    return (85, 771) if cp == 360  # Ũ
    return (117, 771) if cp == 361 # ũ
    return (85, 772) if cp == 362  # Ū
    return (117, 772) if cp == 363 # ū
    return (85, 774) if cp == 364  # Ŭ
    return (117, 774) if cp == 365 # ŭ
    return (85, 778) if cp == 366  # Ů
    return (117, 778) if cp == 367 # ů
    return (85, 779) if cp == 368  # Ű
    return (117, 779) if cp == 369 # ű
    return (85, 808) if cp == 370  # Ų
    return (117, 808) if cp == 371 # ų
    return (87, 770) if cp == 372  # Ŵ
    return (119, 770) if cp == 373 # ŵ
    return (89, 770) if cp == 374  # Ŷ
    return (121, 770) if cp == 375 # ŷ
    return (89, 776) if cp == 376  # Ÿ
    return (90, 769) if cp == 377  # Ź
    return (122, 769) if cp == 378 # ź
    return (90, 775) if cp == 379  # Ż
    return (122, 775) if cp == 380 # ż
    return (90, 780) if cp == 381  # Ž
    return (122, 780) if cp == 382 # ž
    return (-1, -1)
  end

  # Cyrillic canonical pairs & Angstrom sign
  return (1045, 776) if cp == 1025 # Ё -> Е + diaeresis
  return (1077, 776) if cp == 1105 # ё -> е + diaeresis
  return (1048, 774) if cp == 1049 # Й -> И + breve
  return (1080, 774) if cp == 1081 # й -> и + breve
  return (65, 778) if cp == 8491   # Å (Angstrom) -> A + ring above
  (-1, -1)
end

# Canonical composition of (starter, combining_mark) -> precomposed codepoint, or -1
def compose_pair(base: Int64, mark: Int64) -> Int64
  # Grave U+0300 (768)
  if mark == 768
    return 192 if base == 65
    return 200 if base == 69
    return 204 if base == 73
    return 210 if base == 79
    return 217 if base == 85
    return 224 if base == 97
    return 232 if base == 101
    return 236 if base == 105
    return 242 if base == 111
    return 249 if base == 117
    return -1
  end
  # Acute U+0301 (769)
  if mark == 769
    return 193 if base == 65
    return 262 if base == 67
    return 201 if base == 69
    return 205 if base == 73
    return 313 if base == 76
    return 323 if base == 78
    return 211 if base == 79
    return 340 if base == 82
    return 346 if base == 83
    return 218 if base == 85
    return 221 if base == 89
    return 377 if base == 90
    return 225 if base == 97
    return 263 if base == 99
    return 233 if base == 101
    return 237 if base == 105
    return 314 if base == 108
    return 324 if base == 110
    return 243 if base == 111
    return 341 if base == 114
    return 347 if base == 115
    return 250 if base == 117
    return 253 if base == 121
    return 378 if base == 122
    return -1
  end
  # Circumflex U+0302 (770)
  if mark == 770
    return 194 if base == 65
    return 264 if base == 67
    return 202 if base == 69
    return 284 if base == 71
    return 292 if base == 72
    return 206 if base == 73
    return 308 if base == 74
    return 212 if base == 79
    return 348 if base == 83
    return 219 if base == 85
    return 372 if base == 87
    return 374 if base == 89
    return 226 if base == 97
    return 265 if base == 99
    return 234 if base == 101
    return 285 if base == 103
    return 293 if base == 104
    return 238 if base == 105
    return 309 if base == 106
    return 244 if base == 111
    return 349 if base == 115
    return 251 if base == 117
    return 373 if base == 119
    return 375 if base == 121
    return -1
  end
  # Tilde U+0303 (771)
  if mark == 771
    return 195 if base == 65
    return 296 if base == 73
    return 209 if base == 78
    return 213 if base == 79
    return 360 if base == 85
    return 227 if base == 97
    return 297 if base == 105
    return 241 if base == 110
    return 245 if base == 111
    return 361 if base == 117
    return -1
  end
  # Macron U+0304 (772)
  if mark == 772
    return 256 if base == 65
    return 274 if base == 69
    return 298 if base == 73
    return 332 if base == 79
    return 362 if base == 85
    return 257 if base == 97
    return 275 if base == 101
    return 299 if base == 105
    return 333 if base == 111
    return 363 if base == 117
    return -1
  end
  # Breve U+0306 (774)
  if mark == 774
    return 258 if base == 65
    return 276 if base == 69
    return 286 if base == 71
    return 300 if base == 73
    return 334 if base == 79
    return 364 if base == 85
    return 259 if base == 97
    return 277 if base == 101
    return 287 if base == 103
    return 301 if base == 105
    return 335 if base == 111
    return 365 if base == 117
    return 1049 if base == 1048 # И + breve -> Й
    return 1081 if base == 1080 # и + breve -> й
    return -1
  end
  # Dot above U+0307 (775)
  if mark == 775
    return 266 if base == 67
    return 278 if base == 69
    return 288 if base == 71
    return 304 if base == 73
    return 379 if base == 90
    return 267 if base == 99
    return 279 if base == 101
    return 289 if base == 103
    return 380 if base == 122
    return -1
  end
  # Diaeresis U+0308 (776)
  if mark == 776
    return 196 if base == 65
    return 203 if base == 69
    return 207 if base == 73
    return 214 if base == 79
    return 220 if base == 85
    return 376 if base == 89
    return 228 if base == 97
    return 235 if base == 101
    return 239 if base == 105
    return 246 if base == 111
    return 252 if base == 117
    return 255 if base == 121
    return 1025 if base == 1045 # Е + diaeresis -> Ё
    return 1105 if base == 1077 # е + diaeresis -> ё
    return -1
  end
  # Ring above U+030A (778)
  if mark == 778
    return 197 if base == 65
    return 366 if base == 85
    return 229 if base == 97
    return 367 if base == 117
    return -1
  end
  # Double acute U+030B (779)
  if mark == 779
    return 336 if base == 79
    return 368 if base == 85
    return 337 if base == 111
    return 369 if base == 117
    return -1
  end
  # Caron U+030C (780)
  if mark == 780
    return 268 if base == 67
    return 270 if base == 68
    return 282 if base == 69
    return 317 if base == 76
    return 327 if base == 78
    return 344 if base == 82
    return 352 if base == 83
    return 356 if base == 84
    return 381 if base == 90
    return 269 if base == 99
    return 271 if base == 100
    return 283 if base == 101
    return 318 if base == 108
    return 328 if base == 110
    return 345 if base == 114
    return 353 if base == 115
    return 357 if base == 116
    return 382 if base == 122
    return -1
  end
  # Cedilla U+0327 (807)
  if mark == 807
    return 199 if base == 67
    return 290 if base == 71
    return 310 if base == 75
    return 315 if base == 76
    return 325 if base == 78
    return 342 if base == 82
    return 350 if base == 83
    return 354 if base == 84
    return 231 if base == 99
    return 291 if base == 103
    return 311 if base == 107
    return 316 if base == 108
    return 326 if base == 110
    return 343 if base == 114
    return 351 if base == 115
    return 355 if base == 116
    return -1
  end
  # Ogonek U+0328 (808)
  if mark == 808
    return 260 if base == 65
    return 280 if base == 69
    return 302 if base == 73
    return 370 if base == 85
    return 261 if base == 97
    return 281 if base == 101
    return 303 if base == 105
    return 371 if base == 117
    return -1
  end
  -1
end

def canonical_order!(mut cps: Array[Int64])
  n = cps.size.to_int
  i = 0
  while i < n
    if combining_class(cps[i]) == 0
      i += 1
      next
    end
    start = i
    while i < n && combining_class(cps[i]) > 0
      i += 1
    end
    # Stable insertion sort on cps[start...i] by canonical combining class
    j = start + 1
    while j < i
      key = cps[j]
      key_ccc = combining_class(key)
      k = j - 1
      while k >= start && combining_class(cps[k]) > key_ccc
        cps[k + 1] = cps[k]
        k -= 1
      end
      cps[k + 1] = key
      j += 1
    end
  end
end

def to_nfd_codepoints(s: StrView) -> Array[Int64]
  len = s.size
  out = Array[Int64].with_capacity(len.to_u64)
  pos = 0
  while pos < len
    cp, step = decode_raw(s, pos)
    if step == 0
      out.push!(65533)
      pos += 1
    else
      a, b = decompose_pair(cp)
      if a >= 0
        out.push!(a)
        out.push!(b)
      else
        out.push!(cp)
      end
      pos += step
    end
  end
  canonical_order!(mut out)
  out
end

pub def normalize_nfd(s: StrView) -> String = s.normalize_nfd
pub def normalize_nfc(s: StrView) -> String = s.normalize_nfc

pub def case_fold_eq?(a: StrView, b: StrView) -> Bool
  na = to_nfd_codepoints(a)
  nb = to_nfd_codepoints(b)
  len_a = na.size.to_int
  return false if len_a != nb.size.to_int
  i = 0
  while i < len_a
    return false if case_fold_cp(na[i]) != case_fold_cp(nb[i])
    i += 1
  end
  true
end

# ============================================================
# Grapheme Cluster Segmentation (UAX #29 Practical Rules)
# Handles CRLF, combining marks, variation selectors, skin tone
# modifiers, ZWJ emoji sequences, and regional indicator pairs.
# ============================================================

def is_regional_indicator?(cp: Int64) -> Bool
  cp >= 127462 && cp <= 127487 # U+1F1E6..U+1F1FF
end

def is_grapheme_extend?(cp: Int64) -> Bool
  return true if is_combining?(cp)
  return true if cp >= 65024 && cp <= 65039     # U+FE00..U+FE0F Variation Selectors
  return true if cp >= 917760 && cp <= 917999   # U+E0100..U+E01EF Variation Selectors Supp
  return true if cp >= 127995 && cp <= 127999   # U+1F3FB..U+1F3FF Emoji Skin Tone Modifiers
  return true if cp == 8204                     # U+200C ZWNJ
  return true if cp == 8419                     # U+20E3 Combining Enclosing Keycap
  return true if cp >= 917536 && cp <= 917631   # U+E0020..U+E007F Tag Characters
  false
end

def is_grapheme_control?(cp: Int64) -> Bool
  cp == 10 || cp == 13 || (cp >= 0 && cp < 32) || (cp >= 127 && cp <= 159)
end

def next_grapheme_end(s: StrView, start: Int64, len: Int64) -> Int64
  cp, step = decode_raw(s, start)
  return start + 1 if step == 0
  pos = start + step

  # GB3: CR + LF stays a single grapheme cluster
  if cp == 13
    if pos < len && s.byte_at(pos) == 10_u8
      return pos + 1
    end
    return pos
  end

  # GB4: Break immediately after LF or other control characters
  return pos if is_grapheme_control?(cp)

  ri_odd = is_regional_indicator?(cp)
  after_zwj = false

  while pos < len
    ncp, nstep = decode_raw(s, pos)
    break if nstep == 0
    break if is_grapheme_control?(ncp)

    if after_zwj
      # GB11: Join emoji/pictograph/non-control following ZWJ into same cluster
      pos += nstep
      after_zwj = false
      ri_odd = false
    elsif ncp == 8205 # U+200D ZWJ
      pos += nstep
      after_zwj = true
      ri_odd = false
    elsif is_grapheme_extend?(ncp)
      # GB9: Extend (combining marks, VS, skin tones, keycap, tags)
      pos += nstep
    elsif ri_odd && is_regional_indicator?(ncp)
      # GB12/GB13: Regional Indicator pair (flag)
      pos += nstep
      ri_odd = false
    else
      break
    end
  end

  pos
end

pub def graphemes(s: StrView) -> Array[String] = s.graphemes
pub def grapheme_count(s: StrView) -> Int64 = s.grapheme_count

# ============================================================
# Unified Unicode Methods on StrView (auto-dispatched on StrView & String)
# ============================================================

extend StrView
  pub def valid_utf8? -> Bool
    len = self.size
    pos = 0
    while pos < len
      cp, step = decode_raw(self, pos)
      return false if step == 0 || cp < 0
      pos += step
    end
    true
  end

  pub def codepoints -> Array[Int64]
    len = self.size
    out = Array[Int64].with_capacity(len.to_u64)
    pos = 0
    while pos < len
      cp, step = decode_raw(self, pos)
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

  pub def char_count -> Int64
    len = self.size
    count = 0
    pos = 0
    while pos < len
      cp, step = decode_raw(self, pos)
      if step == 0
        pos += 1
      else
        pos += step
      end
      count += 1
    end
    count
  end

  pub def display_width -> Int64
    len = self.size
    width = 0
    pos = 0
    while pos < len
      cp, step = decode_raw(self, pos)
      if step == 0
        width += 1
        pos += 1
      else
        width += char_width(cp)
        pos += step
      end
    end
    width
  end

  pub def normalize_nfd -> String
    cps = to_nfd_codepoints(self)
    from_codepoints(cps)
  end

  pub def normalize_nfc -> String
    nfd = to_nfd_codepoints(self)
    n = nfd.size.to_int
    return "" if n == 0

    out = Array[Int64].with_capacity(n.to_u64)
    starter_idx = -1
    last_ccc = 0
    i = 0
    while i < n
      ch = nfd[i]
      ccc = combining_class(ch)
      if starter_idx >= 0 && (last_ccc == 0 || last_ccc < ccc)
        comp = compose_pair(out[starter_idx], ch)
        if comp >= 0
          out[starter_idx] = comp
          i += 1
          next
        end
      end
      if ccc == 0
        starter_idx = out.size.to_int
      end
      last_ccc = ccc
      out.push!(ch)
      i += 1
    end
    from_codepoints(out)
  end

  pub def graphemes -> Array[String]
    out = Array[String].new
    len = self.size
    pos = 0
    while pos < len
      nxt = next_grapheme_end(self, pos, len)
      out.push!(self.slice(pos, nxt).to_string)
      pos = nxt
    end
    out
  end

  pub def grapheme_count -> Int64
    len = self.size
    pos = 0
    count = 0
    while pos < len
      pos = next_grapheme_end(self, pos, len)
      count += 1
    end
    count
  end
end

# ============================================================
# Scalar-Safe Reverse & Truncate
# ============================================================

pub def reverse(s: StrView) -> String
  len = s.size
  return "" if len == 0
  starts = Array[Int64].with_capacity(len.to_u64)
  lens = Array[Int64].with_capacity(len.to_u64)
  pos = 0
  while pos < len
    cp, step = decode_raw(s, pos)
    actual = if step == 0 then 1 else step end
    starts.push!(pos)
    lens.push!(actual)
    pos += actual
  end
  mut buf = String.with_capacity(len)
  i = starts.size.to_int - 1
  while i >= 0
    st = starts[i]
    ln = lens[i]
    buf << s.slice(st, st + ln)
    i -= 1
  end
  buf
end

pub def truncate(s: StrView, max_chars: Int64) -> String
  return "" if max_chars <= 0 || s.empty?
  len = s.size
  pos = 0
  chars = 0
  while pos < len && chars < max_chars
    cp, step = decode_raw(s, pos)
    actual = if step == 0 then 1 else step end
    pos += actual
    chars += 1
  end
  s.slice(0, pos).to_string
end
