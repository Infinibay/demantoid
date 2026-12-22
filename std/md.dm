# Demantoid Standard Library — Markdown (.md Parser, Inspector & XSS-Safe HTML Renderer)
# Soporta:
# - Encabezados `#` .. `######` (H1–H6)
# - Bloques de código ```lang ... ``` con escape HTML completo y `class="language-..."`
# - Listas no ordenadas (`- ` / `* `), listas ordenadas (`1. `), citas `> `, separadores `---`
# - Formato inline XSS-safe: `**negrita**`, `*cursiva*`, `~~tachado~~`, `` `código` ``, `[texto](url)`
# - Inspección: `md_extract_title`, `md_count_headings`, `md_headings` y constructor `MdBuilder`

module StdMd

import std.html

# Strips ASCII control characters (<= 0x20 and 0x7F) before validating URL scheme against XSS
pub def md_is_safe_url?(url: Str) -> Bool
  len = url.size.to_int
  buf = StringBuf.with_capacity(len.to_size)
  i = 0
  while i < len
    b = url.byte_at(i)
    if b > 32_u8 && b != 127_u8
      buf.push_byte!(b)
    end
    i += 1
  end
  clean = buf.freeze
  clen = clean.size.to_int
  return true if clen == 0
  if clen >= 11 && clean.slice(0, 11).casecmp?("javascript:")
    return false
  end
  if clen >= 9 && clean.slice(0, 9).casecmp?("vbscript:")
    return false
  end
  if clen >= 5 && clean.slice(0, 5).casecmp?("data:")
    return false
  end
  true
end

def md_ordered_item_offset(trimmed: Str) -> Int64
  len = trimmed.size.to_int
  i = 0
  while i < len
    b = trimmed.byte_at(i)
    if b >= 48_u8 && b <= 57_u8
      i += 1
    else
      break
    end
  end
  if i > 0 && i + 1 < len && trimmed.byte_at(i) == 46_u8 && trimmed.byte_at(i + 1) == 32_u8
    return i + 2
  end
  -1
end

def md_heading_level(trimmed: Str) -> Int64
  len = trimmed.size.to_int
  i = 0
  while i < len && i < 6 && trimmed.byte_at(i) == 35_u8
    i += 1
  end
  if i >= 1 && i <= 6 && i < len && trimmed.byte_at(i) == 32_u8
    return i
  end
  0
end

# Recursive depth-bounded inline formatter supporting nested spans, images `![alt](url)`,
# links `[label](url)`, bold `**...**`, italic `*...*`, strikethrough `~~...~~`, code `` `...` ``
def md_write_inline_html_depth!(mut buf: StringBuf, text: Str, depth: Int64)
  if depth > 8
    html_write_escaped!(mut buf, text)
    return
  end
  len = text.size.to_int
  i = 0
  chunk_start = 0

  while i < len
    b = text.byte_at(i)

    # Fast path for ordinary text bytes (skip dispatch and flush entire run via one memcpy)
    if b != 33_u8 && b != 42_u8 && b != 126_u8 && b != 96_u8 && b != 91_u8 && b != 38_u8 && b != 60_u8 && b != 62_u8 && b != 34_u8 && b != 39_u8
      i += 1
      next
    end

    # Imagen: ![alt](url) — escapado XSS + bloqueo de URLs inseguras
    if b == 33_u8 && i + 1 < len && text.byte_at(i + 1) == 91_u8
      rest = text.slice(i + 2, len)
      mid = rest.index_of_str("](")
      if mid >= 0
        after_mid = rest.slice(mid + 2, rest.size)
        close_p = after_mid.index_of(')')
        if close_p >= 0
          if i > chunk_start
            buf << text.slice(chunk_start, i)
          end
          alt = rest.slice(0, mid)
          url = after_mid.slice(0, close_p)
          safe_url = if md_is_safe_url?(url) then url else "#" end
          buf << "<img src=\""
          html_write_escaped!(mut buf, safe_url)
          buf << "\" alt=\""
          html_write_escaped!(mut buf, alt)
          buf << "\">"
          i = i + 2 + mid + 2 + close_p + 1
          chunk_start = i
          next
        end
      end
    end

    # Negrita: **...** (soporta spans inline anidados)
    if b == 42_u8 && i + 1 < len && text.byte_at(i + 1) == 42_u8
      rest = text.slice(i + 2, len)
      close = rest.index_of_str("**")
      if close >= 0
        if i > chunk_start
          buf << text.slice(chunk_start, i)
        end
        buf << "<strong>"
        md_write_inline_html_depth!(mut buf, rest.slice(0, close), depth + 1)
        buf << "</strong>"
        i = i + 2 + close + 2
        chunk_start = i
        next
      end
    end

    # Tachado: ~~...~~ (soporta spans inline anidados)
    if b == 126_u8 && i + 1 < len && text.byte_at(i + 1) == 126_u8
      rest = text.slice(i + 2, len)
      close = rest.index_of_str("~~")
      if close >= 0
        if i > chunk_start
          buf << text.slice(chunk_start, i)
        end
        buf << "<del>"
        md_write_inline_html_depth!(mut buf, rest.slice(0, close), depth + 1)
        buf << "</del>"
        i = i + 2 + close + 2
        chunk_start = i
        next
      end
    end

    # Cursiva: *...* (soporta spans inline anidados)
    if b == 42_u8
      rest = text.slice(i + 1, len)
      close = rest.index_of('*')
      if close > 0
        if i > chunk_start
          buf << text.slice(chunk_start, i)
        end
        buf << "<em>"
        md_write_inline_html_depth!(mut buf, rest.slice(0, close), depth + 1)
        buf << "</em>"
        i = i + 1 + close + 1
        chunk_start = i
        next
      end
    end

    # Código inline: `...` (no anida formato Markdown)
    if b == 96_u8
      rest = text.slice(i + 1, len)
      close = rest.index_of('`')
      if close >= 0
        if i > chunk_start
          buf << text.slice(chunk_start, i)
        end
        buf << "<code>"
        html_write_escaped!(mut buf, rest.slice(0, close))
        buf << "</code>"
        i = i + 1 + close + 1
        chunk_start = i
        next
      end
    end

    # Enlace: [label](url) — escapado XSS + bloqueo de javascript:/data:/vbscript:
    if b == 91_u8
      rest = text.slice(i + 1, len)
      mid = rest.index_of_str("](")
      if mid >= 0
        after_mid = rest.slice(mid + 2, rest.size)
        close_p = after_mid.index_of(')')
        if close_p >= 0
          if i > chunk_start
            buf << text.slice(chunk_start, i)
          end
          label = rest.slice(0, mid)
          url = after_mid.slice(0, close_p)
          safe_url = if md_is_safe_url?(url) then url else "#" end
          buf << "<a href=\""
          html_write_escaped!(mut buf, safe_url)
          buf << "\">"
          md_write_inline_html_depth!(mut buf, label, depth + 1)
          buf << "</a>"
          i = i + 1 + mid + 2 + close_p + 1
          chunk_start = i
          next
        end
      end
    end

    # Escape HTML completo para caracteres especiales
    if b == 38_u8 || b == 60_u8 || b == 62_u8 || b == 34_u8 || b == 39_u8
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
    else
      # Unmatched markdown marker (!, *, ~, `, [): keep it in the plain chunk
      i += 1
    end
  end

  if chunk_start < len
    buf << text.slice(chunk_start, len)
  end
end

# Escribe formato inline de Markdown escapado contra XSS directo en `buf` (0 temp Strings, span-batched!)
pub def md_write_inline_html!(mut buf: StringBuf, text: Str)
  md_write_inline_html_depth!(mut buf, text, 0)
end

# GFM table helpers
def md_is_table_sep_row?(line: Str) -> Bool
  t = line.trim
  return false if t.empty? || t.index_of('-') < 0 || t.index_of('|') < 0
  len = t.size.to_int
  i = 0
  while i < len
    b = t.byte_at(i)
    if b != 124_u8 && b != 45_u8 && b != 58_u8 && b != 32_u8 && b != 9_u8
      return false
    end
    i += 1
  end
  true
end

def md_split_table_cells(line: Str) -> Array[String]
  out = Array[String].new
  t = line.trim
  if t.starts_with?("|")
    t = t.slice(1, t.size)
  end
  if t.ends_with?("|") && t.size.to_int > 0
    t = t.slice(0, t.size.to_int - 1)
  end
  len = t.size.to_int
  start = 0
  i = 0
  while i <= len
    if i == len || t.byte_at(i) == 124_u8
      out.push!(t.slice(start, i).trim.to_string)
      start = i + 1
    end
    i += 1
  end
  out
end

def md_peek_next_line(md: Str, next_pos: Int64, len: Int64) -> Str
  return "" if next_pos >= len
  rest = md.slice(next_pos, len)
  nl = rest.index_of('\n')
  raw = if nl < 0 then rest else rest.slice(0, nl) end
  raw.strip_suffix("\r").trim
end

# Renderiza formato inline de Markdown (`**bold**`, `*italic*`, `~~del~~`, `` `code` ``, `[text](url)`) a HTML
pub def md_inline_to_html(text: Str) -> String
  buf = StringBuf.with_capacity(text.size + 32)
  md_write_inline_html!(mut buf, text)
  buf.freeze
end

# Convierte un documento Markdown completo a HTML limpio y seguro contra XSS
# Soporta GFM tables, task lists (`- [x]` / `- [ ]`), imágenes y spans inline anidados
pub def md_to_html(md: Str) -> String
  out = StringBuf.with_capacity(md.size + (md.size >> 1_u64) + 64_u64)
  in_code = false
  code_has_lang = false
  in_ul = false
  in_ol = false
  in_table = false
  pos = 0
  len = md.size.to_int

  while pos < len
    rest = md.slice(pos, len)
    nl = rest.index_of('\n')
    raw_len = if nl < 0 then len - pos else nl end
    raw_end = if raw_len > 0 && rest.byte_at(raw_len - 1) == 13_u8 then raw_len - 1 else raw_len end
    line = rest.slice(0, raw_end)
    next_pos = if nl < 0 then len else pos + nl + 1 end

    if raw_end >= 3 && line.byte_at(0) == 96_u8 && line.byte_at(1) == 96_u8 && line.byte_at(2) == 96_u8
      if in_table
        out << "</tbody></table>\n"
        in_table = false
      end
      if in_ul
        out << "</ul>\n"
        in_ul = false
      end
      if in_ol
        out << "</ol>\n"
        in_ol = false
      end
      if !in_code
        lang = line.slice(3, raw_end).trim
        if !lang.empty?
          out << "<div class=\"language-"
          html_write_escaped!(mut out, lang)
          out << "\"><pre><code>"
          code_has_lang = true
        else
          out << "<pre><code>"
          code_has_lang = false
        end
        in_code = true
      else
        if code_has_lang
          out << "</code></pre></div>\n"
        else
          out << "</code></pre>\n"
        end
        in_code = false
        code_has_lang = false
      end
    elsif in_code
      html_write_escaped!(mut out, line)
      out.push_byte!(10_u8)
    else
      trimmed = line.trim
      tlen = trimmed.size.to_int
      if tlen == 0
        if in_table
          out << "</tbody></table>\n"
          in_table = false
        end
        if in_ul
          out << "</ul>\n"
          in_ul = false
        end
        if in_ol
          out << "</ol>\n"
          in_ol = false
        end
      elsif in_table && trimmed.index_of('|') >= 0
        cells = md_split_table_cells(trimmed)
        out << "<tr>"
        ci = 0
        cn = cells.size.to_int
        while ci < cn
          out << "<td>"
          md_write_inline_html!(mut out, cells[ci])
          out << "</td>"
          ci += 1
        end
        out << "</tr>\n"
      else
        if in_table
          out << "</tbody></table>\n"
          in_table = false
        end
        # Check GFM table header: current line has '|' and next line is separator row
        if trimmed.index_of('|') >= 0 && md_is_table_sep_row?(md_peek_next_line(md, next_pos, len))
          if in_ul
            out << "</ul>\n"
            in_ul = false
          end
          if in_ol
            out << "</ol>\n"
            in_ol = false
          end
          hcells = md_split_table_cells(trimmed)
          out << "<table><thead><tr>"
          ci = 0
          cn = hcells.size.to_int
          while ci < cn
            out << "<th>"
            md_write_inline_html!(mut out, hcells[ci])
            out << "</th>"
            ci += 1
          end
          out << "</tr></thead><tbody>\n"
          in_table = true
          # Skip the separator line as well
          if next_pos < len
            srest = md.slice(next_pos, len)
            snl = srest.index_of('\n')
            pos = if snl < 0 then len else next_pos + snl + 1 end
          else
            pos = len
          end
          next
        end

        first_b = trimmed.byte_at(0)
        is_ul = tlen >= 2 && (first_b == 45_u8 || first_b == 42_u8) && trimmed.byte_at(1) == 32_u8
        ol_off = if first_b >= 48_u8 && first_b <= 57_u8 then md_ordered_item_offset(trimmed) else -1 end
        is_ol = ol_off > 0

        if in_ul && !is_ul
          out << "</ul>\n"
          in_ul = false
        end
        if in_ol && !is_ol
          out << "</ol>\n"
          in_ol = false
        end

        h_lvl = if first_b == 35_u8 then md_heading_level(trimmed) else 0 end

        if tlen == 3 && ((first_b == 45_u8 && trimmed == "---") || (first_b == 42_u8 && trimmed == "***"))
          out << "<hr>\n"
        elsif h_lvl > 0
          body = trimmed.slice(h_lvl + 1, tlen)
          lvl_byte = (48 + h_lvl).to_u8
          out << "<h"
          out.push_byte!(lvl_byte)
          out.push_byte!(62_u8)
          md_write_inline_html!(mut out, body)
          out << "</h"
          out.push_byte!(lvl_byte)
          out << ">\n"
        elsif first_b == 62_u8 && tlen >= 2 && trimmed.byte_at(1) == 32_u8
          out << "<blockquote>"
          md_write_inline_html!(mut out, trimmed.slice(2, tlen))
          out << "</blockquote>\n"
        elsif is_ul
          if !in_ul
            out << "<ul>\n"
            in_ul = true
          end
          item_txt = trimmed.slice(2, tlen)
          if item_txt.starts_with?("[x] ") || item_txt.starts_with?("[X] ")
            out << "  <li class=\"task-list-item\"><input type=\"checkbox\" checked disabled> "
            md_write_inline_html!(mut out, item_txt.slice(4, item_txt.size))
            out << "</li>\n"
          elsif item_txt.starts_with?("[ ] ")
            out << "  <li class=\"task-list-item\"><input type=\"checkbox\" disabled> "
            md_write_inline_html!(mut out, item_txt.slice(4, item_txt.size))
            out << "</li>\n"
          else
            out << "  <li>"
            md_write_inline_html!(mut out, item_txt)
            out << "</li>\n"
          end
        elsif is_ol
          if !in_ol
            out << "<ol>\n"
            in_ol = true
          end
          item_txt = trimmed.slice(ol_off, tlen)
          out << "  <li>"
          md_write_inline_html!(mut out, item_txt)
          out << "</li>\n"
        else
          out << "<p>"
          md_write_inline_html!(mut out, trimmed)
          out << "</p>\n"
        end
      end
    end

    break if nl < 0
    pos = next_pos
  end

  if in_table
    out << "</tbody></table>\n"
  end
  if in_ul
    out << "</ul>\n"
  end
  if in_ol
    out << "</ol>\n"
  end
  if in_code
    if code_has_lang
      out << "</code></pre></div>\n"
    else
      out << "</code></pre>\n"
    end
  end
  out.freeze
end

# Extrae el primer encabezado H1 (`# Título`) de un documento Markdown
pub def md_extract_title(md: Str) -> Str
  pos = 0
  len = md.size.to_int
  in_code = false
  while pos < len
    rest = md.slice(pos, len)
    nl = rest.index_of('\n')
    line = (if nl < 0 then rest else rest.slice(0, nl) end).trim
    if line.starts_with?("```")
      in_code = !in_code
    elsif !in_code && line.starts_with?("# ")
      return line.strip_prefix("# ").trim
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  ""
end

# Cuenta cuántos encabezados (`#`, `##`, `###`, ...) contiene el documento (ignora bloques ```)
pub def md_count_headings(md: Str) -> Int64
  count = 0
  in_code = false
  pos = 0
  len = md.size.to_int
  while pos < len
    rest = md.slice(pos, len)
    nl = rest.index_of('\n')
    line = (if nl < 0 then rest else rest.slice(0, nl) end).trim
    if line.starts_with?("```")
      in_code = !in_code
    elsif !in_code && line.starts_with?("#")
      count += 1
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  count
end

# Extrae el texto de todos los encabezados H1..H6 del documento (ignora bloques ```)
pub def md_headings(md: Str) -> Array[String]
  out = Array[String].new
  in_code = false
  pos = 0
  len = md.size.to_int
  while pos < len
    rest = md.slice(pos, len)
    nl = rest.index_of('\n')
    line = (if nl < 0 then rest else rest.slice(0, nl) end).trim
    if line.starts_with?("```")
      in_code = !in_code
    elsif !in_code
      lvl = md_heading_level(line)
      if lvl > 0
        out.push!(line.slice(lvl + 1, line.size).trim.to_string)
      end
    end
    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

# Constructor ergonómico para generar documentos `.md`
pub struct MdBuilder
  buf: StringBuf
end

impl MdBuilder
  pub def new -> MdBuilder
    MdBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def h1!(title: Str)
    @buf << "# #{title}\n\n"
  end

  pub def h2!(title: Str)
    @buf << "## #{title}\n\n"
  end

  pub def h3!(title: Str)
    @buf << "### #{title}\n\n"
  end

  pub def paragraph!(text: Str)
    @buf << "#{text}\n\n"
  end

  pub def bullet!(item: Str)
    @buf << "- #{item}\n"
  end

  pub def quote!(text: Str)
    @buf << "> #{text}\n\n"
  end

  pub def hr!
    @buf << "---\n\n"
  end

  pub def code_block!(lang: Str, code: Str)
    @buf << "```#{lang}\n#{code}\n```\n\n"
  end

  pub def build! -> String
    @buf.freeze
  end
end
