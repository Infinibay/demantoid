# Demantoid Standard Library — HTML (XSS-Safe Escaping, Unicode Unescaping, Tag Stripping, Allowlist Sanitizer & Builder)

module StdHtml

# ============================================================
# Verified UTF-8 Codepoint Length Kernel (Lean 4)
# ============================================================

pub verified total def html_utf8_len(cp: Int64) -> res: Int64
  requires cp >= 0 && cp <= 1114111
  ensures  res >= 1 && res <= 4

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

pub verified total def html_valid_unicode_scalar?(cp: Int64) -> res: Bool
  ensures res == (cp >= 1 && cp <= 1114111 && !(cp >= 55296 && cp <= 57343))

  cp >= 1 && cp <= 1114111 && !(cp >= 55296 && cp <= 57343)
end

# ============================================================
# XSS-Safe Escaping & Unicode Entity Unescaping
# ============================================================

# Escribe `text` escapado contra XSS directamente en `buf` (0 alocaciones temporales, span-batched!)
pub def html_write_escaped!(mut buf: StringBuf, text: Str)
  len = text.size.to_int
  i = 0
  chunk_start = 0
  while i < len
    b = text.byte_at(i)
    if b > 62_u8 || (b != 38_u8 && b != 60_u8 && b != 62_u8 && b != 34_u8 && b != 39_u8)
      i += 1
    else
      if i > chunk_start
        buf << text.slice(chunk_start, i)
      end
      if b == 38_u8
        buf << "&amp;"
      elsif b == 60_u8
        buf << "&lt;"
      elsif b == 62_u8
        buf << "&gt;"
      elsif b == 34_u8
        buf << "&quot;"
      else
        buf << "&#39;"
      end
      i += 1
      chunk_start = i
    end
  end
  if chunk_start < len
    buf << text.slice(chunk_start, len)
  end
end

# Escapa &, <, >, ", ' a entidades HTML seguras
pub def html_escape(text: Str) -> String
  buf = StringBuf.with_capacity(text.size + 16)
  html_write_escaped!(mut buf, text)
  buf.freeze
end

def html_hex_val(b: UInt8) -> Int64
  if b >= 48_u8 && b <= 57_u8
    (b - 48_u8).to_i64
  elsif b >= 65_u8 && b <= 70_u8
    (b - 55_u8).to_i64
  elsif b >= 97_u8 && b <= 102_u8
    (b - 87_u8).to_i64
  else
    -1
  end
end

def html_push_utf8!(mut buf: StringBuf, cp: Int64)
  return if !html_valid_unicode_scalar?(cp)
  if cp <= 0x7F
    buf.push_byte!(cp.to_u8)
  elsif cp <= 0x7FF
    buf.push_byte!((0xC0 | ((cp >> 6) & 0x1F)).to_u8)
    buf.push_byte!((0x80 | (cp & 0x3F)).to_u8)
  elsif cp <= 0xFFFF
    buf.push_byte!((0xE0 | ((cp >> 12) & 0x0F)).to_u8)
    buf.push_byte!((0x80 | ((cp >> 6) & 0x3F)).to_u8)
    buf.push_byte!((0x80 | (cp & 0x3F)).to_u8)
  else
    buf.push_byte!((0xF0 | ((cp >> 18) & 0x07)).to_u8)
    buf.push_byte!((0x80 | ((cp >> 12) & 0x3F)).to_u8)
    buf.push_byte!((0x80 | ((cp >> 6) & 0x3F)).to_u8)
    buf.push_byte!((0x80 | (cp & 0x3F)).to_u8)
  end
end

# Desescapa entidades HTML estándar, entidades HTML5 comunes y entidades numéricas Unicode (`&#NNN;` / `&#xHHHH;`)
pub def html_unescape(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(text.size)
  i = 0
  while i < len
    b = text.byte_at(i)
    if b == 38_u8
      rest = text.slice(i, len)
      semi = rest.index_of(';')
      if semi > 1 && semi <= 12
        ent = rest.slice(1, semi)
        if ent == "amp"
          buf.push_byte!(38_u8)
          i = i + semi + 1
          next
        elsif ent == "lt"
          buf.push_byte!(60_u8)
          i = i + semi + 1
          next
        elsif ent == "gt"
          buf.push_byte!(62_u8)
          i = i + semi + 1
          next
        elsif ent == "quot"
          buf.push_byte!(34_u8)
          i = i + semi + 1
          next
        elsif ent == "apos" || ent == "#39" || ent == "#x27" || ent == "#X27"
          buf.push_byte!(39_u8)
          i = i + semi + 1
          next
        elsif ent == "nbsp"
          html_push_utf8!(mut buf, 0x00A0)
          i = i + semi + 1
          next
        elsif ent == "copy"
          html_push_utf8!(mut buf, 0x00A9)
          i = i + semi + 1
          next
        elsif ent == "reg"
          html_push_utf8!(mut buf, 0x00AE)
          i = i + semi + 1
          next
        elsif ent == "ndash"
          html_push_utf8!(mut buf, 0x2013)
          i = i + semi + 1
          next
        elsif ent == "mdash"
          html_push_utf8!(mut buf, 0x2014)
          i = i + semi + 1
          next
        elsif ent == "hellip"
          html_push_utf8!(mut buf, 0x2026)
          i = i + semi + 1
          next
        elsif ent == "euro"
          html_push_utf8!(mut buf, 0x20AC)
          i = i + semi + 1
          next
        elsif ent == "trade"
          html_push_utf8!(mut buf, 0x2122)
          i = i + semi + 1
          next
        elsif ent.size.to_int >= 2 && ent.byte_at(0) == 35_u8
          # Entidad numérica Unicode &#NNN; o &#xHHHH;
          code = 0
          valid = true
          if ent.size.to_int >= 3 && (ent.byte_at(1) == 120_u8 || ent.byte_at(1) == 88_u8)
            j = 2
            while j < ent.size.to_int
              d = html_hex_val(ent.byte_at(j))
              if d < 0
                valid = false
                break
              end
              code = code * 16 + d
              if code > 0x10FFFF
                valid = false
                break
              end
              j += 1
            end
          else
            j = 1
            while j < ent.size.to_int
              c = ent.byte_at(j)
              if c < 48_u8 || c > 57_u8
                valid = false
                break
              end
              code = code * 10 + (c - 48_u8).to_i64
              if code > 0x10FFFF
                valid = false
                break
              end
              j += 1
            end
          end
          if valid && html_valid_unicode_scalar?(code)
            html_push_utf8!(mut buf, code)
            i = i + semi + 1
            next
          end
        end
      end
    end
    buf.push_byte!(b)
    i += 1
  end
  buf.freeze
end

# ============================================================
# HTML Tag Stripping & Allowlist XSS Sanitizer
# ============================================================

def html_is_space?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8 || b == 12_u8
end

def html_is_name_char?(b: UInt8) -> Bool
  (b >= 65_u8 && b <= 90_u8) || (b >= 97_u8 && b <= 122_u8) || (b >= 48_u8 && b <= 57_u8) || b == 45_u8 || b == 95_u8 || b == 58_u8
end

def html_drop_content_tag?(tag: Str) -> Bool
  tag == "script" || tag == "style" || tag == "iframe" || tag == "object" || tag == "embed" || tag == "svg" || tag == "math" || tag == "noscript" || tag == "template" || tag == "textarea" || tag == "title"
end

def html_allowed_tag?(tag: Str) -> Bool
  tag == "p" || tag == "br" || tag == "hr" || tag == "b" || tag == "i" || tag == "u" || tag == "s" || tag == "em" || tag == "strong" || tag == "small" || tag == "sub" || tag == "sup" || tag == "mark" || tag == "code" || tag == "pre" || tag == "blockquote" || tag == "ul" || tag == "ol" || tag == "li" || tag == "dl" || tag == "dt" || tag == "dd" || tag == "h1" || tag == "h2" || tag == "h3" || tag == "h4" || tag == "h5" || tag == "h6" || tag == "div" || tag == "span" || tag == "a" || tag == "img" || tag == "table" || tag == "thead" || tag == "tbody" || tag == "tfoot" || tag == "tr" || tag == "th" || tag == "td" || tag == "caption" || tag == "del" || tag == "ins" || tag == "abbr" || tag == "cite" || tag == "q"
end

def html_void_tag?(tag: Str) -> Bool
  tag == "br" || tag == "hr" || tag == "img"
end

def html_allowed_attr?(tag: Str, attr: Str) -> Bool
  return false if attr.starts_with?("on")
  return true if attr == "class" || attr == "id" || attr == "title" || attr == "alt" || attr == "colspan" || attr == "rowspan" || attr == "width" || attr == "height" || attr == "rel" || attr == "target"
  return true if tag == "a" && attr == "href"
  return true if tag == "img" && attr == "src"
  false
end

# Valida que una URL en `href`/`src` no use esquemas peligrosos (`javascript:`, `vbscript:`, `data:`)
pub def html_safe_url?(url: Str) -> Bool
  decoded = html_unescape(url)
  dstr = decoded.as_str
  clean = StringBuf.with_capacity(dstr.size)
  len = dstr.size.to_int
  i = 0
  while i < len
    b = dstr.byte_at(i)
    if b > 32_u8 && b != 127_u8
      clean.push_byte!(b)
    end
    i += 1
  end
  s = clean.freeze
  sv = s.as_str
  return true if sv.empty?
  return true if sv.starts_with?("/") || sv.starts_with?("#") || sv.starts_with?("?")
  colon = sv.index_of(':')
  slash = sv.index_of('/')
  return true if colon < 0 || (slash >= 0 && slash < colon)
  scheme = sv.slice(0, colon)
  scheme.casecmp?("http") || scheme.casecmp?("https") || scheme.casecmp?("mailto")
end

def html_find_tag_end(s: Str, start: Int64) -> Int64
  len = s.size.to_int
  i = start
  quote: UInt8 = 0_u8
  while i < len
    b = s.byte_at(i)
    if quote != 0_u8
      if b == quote
        quote = 0_u8
      end
    else
      if b == 34_u8 || b == 39_u8
        quote = b
      elsif b == 62_u8
        return i
      end
    end
    i += 1
  end
  len - 1
end

def html_skip_until_close(s: Str, start: Int64, tag_lower: Str) -> Int64
  len = s.size.to_int
  i = start
  while i < len
    if s.byte_at(i) == 60_u8 && i + 2 < len && s.byte_at(i + 1) == 47_u8
      j = i + 2
      while j < len && html_is_space?(s.byte_at(j))
        j += 1
      end
      t_start = j
      while j < len && html_is_name_char?(s.byte_at(j))
        j += 1
      end
      cand = s.slice(t_start, j).downcase
      if cand.as_str == tag_lower
        gt = html_find_tag_end(s, j)
        return gt + 1
      end
    end
    i += 1
  end
  len
end

# Elimina todas las etiquetas HTML, comentarios y bloques `<script>`/`<style>`, devolviendo texto plano decodificado
pub def html_strip_tags(html: Str) -> String
  len = html.size.to_int
  buf = StringBuf.with_capacity(html.size)
  i = 0
  while i < len
    b = html.byte_at(i)
    if b == 60_u8
      # Comment <!-- ... -->
      if i + 3 < len && html.slice(i, i + 4) == "<!--"
        rest = html.slice(i + 4, len)
        end_c = rest.index_of_str("-->")
        if end_c < 0
          break
        else
          i = i + 4 + end_c + 3
          next
        end
      end
      gt = html_find_tag_end(html, i + 1)
      # Check if opening script/style tag
      j = i + 1
      while j < gt && html_is_space?(html.byte_at(j))
        j += 1
      end
      if j < gt && html.byte_at(j) != 47_u8
        t_start = j
        while j < gt && html_is_name_char?(html.byte_at(j))
          j += 1
        end
        t_low = html.slice(t_start, j).downcase
        if t_low.as_str == "script" || t_low.as_str == "style"
          i = html_skip_until_close(html, gt + 1, t_low.as_str)
          next
        end
      end
      i = gt + 1
    else
      buf.push_byte!(b)
      i += 1
    end
  end
  raw_text = buf.freeze
  html_unescape(raw_text.as_str)
end

# Sanitizador HTML por allowlist anti-XSS: elimina `<script>`/`<style>`/`<iframe>`/`<svg>`,
# atributos `on*`/`style`, y URLs peligrosas (`javascript:`/`data:`/`vbscript:`), preservando HTML seguro.
pub def html_sanitize(raw: Str) -> String
  len = raw.size.to_int
  buf = StringBuf.with_capacity(raw.size)
  i = 0
  while i < len
    b = raw.byte_at(i)
    if b != 60_u8
      if b == 62_u8
        buf << "&gt;"
      else
        buf.push_byte!(b)
      end
      i += 1
      next
    end

    # Strip HTML comments <!-- ... -->
    if i + 3 < len && raw.slice(i, i + 4) == "<!--"
      rest = raw.slice(i + 4, len)
      end_c = rest.index_of_str("-->")
      if end_c < 0
        break
      else
        i = i + 4 + end_c + 3
        next
      end
    end

    gt = html_find_tag_end(raw, i + 1)
    # Parse tag inside raw[i+1 .. gt]
    j = i + 1
    while j < gt && html_is_space?(raw.byte_at(j))
      j += 1
    end
    is_close = false
    if j < gt && raw.byte_at(j) == 47_u8
      is_close = true
      j += 1
      while j < gt && html_is_space?(raw.byte_at(j))
        j += 1
      end
    end
    t_start = j
    while j < gt && html_is_name_char?(raw.byte_at(j))
      j += 1
    end
    if j == t_start
      # Lone '<' — escape it
      buf << "&lt;"
      i += 1
      next
    end

    t_low_s = raw.slice(t_start, j).downcase
    t_low = t_low_s.as_str

    if !is_close && html_drop_content_tag?(t_low)
      i = html_skip_until_close(raw, gt + 1, t_low)
      next
    end

    if !html_allowed_tag?(t_low)
      i = gt + 1
      next
    end

    if is_close
      if !html_void_tag?(t_low)
        buf << "</"
        buf << t_low
        buf << ">"
      end
      i = gt + 1
      next
    end

    # Opening allowed tag: parse & filter attributes
    buf << "<"
    buf << t_low
    p = j
    while p < gt
      while p < gt && (html_is_space?(raw.byte_at(p)) || raw.byte_at(p) == 47_u8)
        p += 1
      end
      break if p >= gt
      a_start = p
      while p < gt && html_is_name_char?(raw.byte_at(p))
        p += 1
      end
      if p == a_start
        p += 1
        next
      end
      attr_s = raw.slice(a_start, p).downcase
      attr = attr_s.as_str

      while p < gt && html_is_space?(raw.byte_at(p))
        p += 1
      end
      val = ""
      has_val = false
      if p < gt && raw.byte_at(p) == 61_u8
        has_val = true
        p += 1
        while p < gt && html_is_space?(raw.byte_at(p))
          p += 1
        end
        if p < gt && (raw.byte_at(p) == 34_u8 || raw.byte_at(p) == 39_u8)
          q = raw.byte_at(p)
          p += 1
          v_start = p
          while p < gt && raw.byte_at(p) != q
            p += 1
          end
          val = raw.slice(v_start, p)
          if p < gt && raw.byte_at(p) == q
            p += 1
          end
        else
          v_start = p
          while p < gt && !html_is_space?(raw.byte_at(p))
            p += 1
          end
          val = raw.slice(v_start, p)
        end
      end

      if html_allowed_attr?(t_low, attr)
        if attr == "href" || attr == "src"
          if has_val && html_safe_url?(val)
            buf << " "
            buf << attr
            buf << "=\""
            html_write_escaped!(mut buf, val)
            buf << "\""
          end
        else
          buf << " "
          buf << attr
          if has_val
            buf << "=\""
            html_write_escaped!(mut buf, val)
            buf << "\""
          end
        end
      end
    end
    buf << ">"
    i = gt + 1
  end
  buf.freeze
end

# ============================================================
# XSS-Safe HtmlBuilder
# ============================================================

# Constructor ergonómico XSS-safe de documentos HTML (0 alocaciones temporales por texto)
pub struct HtmlBuilder
  buf: StringBuf
end

impl HtmlBuilder
  pub def new -> HtmlBuilder
    HtmlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def open!(tag: Str)
    @buf << "<"
    @buf << tag
    @buf << ">"
  end

  pub def open_attr!(tag: Str, attr: Str, val: Str)
    @buf << "<"
    @buf << tag
    @buf << " "
    @buf << attr
    @buf << "=\""
    html_write_escaped!(mut @buf, val)
    @buf << "\">"
  end

  pub def close!(tag: Str)
    @buf << "</"
    @buf << tag
    @buf << ">"
  end

  pub def tag!(tag: Str, text: Str)
    @buf << "<"
    @buf << tag
    @buf << ">"
    html_write_escaped!(mut @buf, text)
    @buf << "</"
    @buf << tag
    @buf << ">"
  end

  pub def tag_class!(tag: Str, cls: Str, text: Str)
    @buf << "<"
    @buf << tag
    @buf << " class=\""
    html_write_escaped!(mut @buf, cls)
    @buf << "\">"
    html_write_escaped!(mut @buf, text)
    @buf << "</"
    @buf << tag
    @buf << ">"
  end

  pub def void_tag!(tag: Str, attrs: Str)
    @buf << "<"
    @buf << tag
    if !attrs.empty?
      @buf << " "
      @buf << attrs
    end
    @buf << ">"
  end

  pub def text!(text: Str)
    html_write_escaped!(mut @buf, text)
  end

  pub def raw!(html: Str)
    @buf << html
  end

  pub def build! -> String
    @buf.freeze
  end
end
