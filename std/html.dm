# Demantoid Standard Library — HTML (XSS-Safe Escaping, Unescaping & Builder)

module StdHtml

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

# Desescapa entidades HTML estándar (&amp; &lt; &gt; &quot; &#39; &apos; y numéricas ASCII)
pub def html_unescape(text: Str) -> String
  len = text.size.to_int
  buf = StringBuf.with_capacity(text.size)
  i = 0
  while i < len
    b = text.byte_at(i)
    if b == 38_u8
      rest = text.slice(i, len)
      semi = rest.index_of(';')
      if semi > 1 && semi <= 10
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
        elsif ent.size.to_int >= 2 && ent.byte_at(0) == 35_u8
          # Entidad numérica &#NNN; o &#xHH;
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
              j += 1
            end
          end
          if valid && code > 0 && code <= 127
            buf.push_byte!(code.to_u8)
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
