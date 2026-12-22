# Demantoid Standard Library — Safe XML Tokenizer, Parser & Builder (XXE-Immune + Lean 4 Verified)
# Strictly rejects `<!DOCTYPE` and `<!ENTITY` declarations to prevent XXE / Billion Laughs attacks.

module StdXml

# ---------------------------------------------------------------------------
# Lean 4 Verified Depth & Tag Name Kernels
# ---------------------------------------------------------------------------

pub verified total def xml_depth_valid?(depth: Int64, max_depth: Int64) -> res: Bool
  requires max_depth >= 1 && max_depth <= 1024
  ensures  res == (depth >= 0 && depth <= max_depth)

  depth >= 0 && depth <= max_depth
end

pub verified total def xml_is_name_start_byte?(b: Int64) -> res: Bool
  requires b >= 0 && b <= 255
  ensures  res == ((b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 95 || b == 58)

  (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || b == 95 || b == 58
end

pub verified total def xml_is_name_byte?(b: Int64) -> res: Bool
  requires b >= 0 && b <= 255
  ensures  res == ((b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 95 || b == 58 || b == 45 || b == 46)

  (b >= 65 && b <= 90) || (b >= 97 && b <= 122) || (b >= 48 && b <= 57) || b == 95 || b == 58 || b == 45 || b == 46
end

# ---------------------------------------------------------------------------
# XML Escaping & Entity Unescaping
# ---------------------------------------------------------------------------

pub def xml_write_escaped!(mut buf: StringBuf, s: Str)
  len = s.size.to_int
  i = 0
  chunk_start = 0
  while i < len
    b = s.byte_at(i)
    if b == 38_u8 || b == 60_u8 || b == 62_u8 || b == 34_u8 || b == 39_u8
      if i > chunk_start
        buf << s.slice(chunk_start, i)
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
        buf << "&apos;"
      end
      i += 1
      chunk_start = i
    else
      i += 1
    end
  end
  if chunk_start < len
    buf << s.slice(chunk_start, len)
  end
end

pub def xml_escape(s: Str) -> String
  buf = StringBuf.with_capacity(s.size + 16)
  xml_write_escaped!(mut buf, s)
  buf.freeze
end

def xml_push_utf8!(mut buf: StringBuf, cp: Int64)
  if cp <= 0 || cp > 0x10FFFF
    return
  end
  if cp <= 127
    buf.push_byte!(cp.to_u8)
  elsif cp <= 2047
    buf.push_byte!((192 + (cp / 64)).to_u8)
    buf.push_byte!((128 + (cp % 64)).to_u8)
  elsif cp <= 65535
    buf.push_byte!((224 + (cp / 4096)).to_u8)
    buf.push_byte!((128 + ((cp / 64) % 64)).to_u8)
    buf.push_byte!((128 + (cp % 64)).to_u8)
  else
    buf.push_byte!((240 + (cp / 262144)).to_u8)
    buf.push_byte!((128 + ((cp / 4096) % 64)).to_u8)
    buf.push_byte!((128 + ((cp / 64) % 64)).to_u8)
    buf.push_byte!((128 + (cp % 64)).to_u8)
  end
end

def xml_parse_char_ref(ent: Str) -> Int64
  len = ent.size.to_int
  return -1 if len < 2 || ent.byte_at(0) != 35_u8
  if ent.byte_at(1) == 120_u8 || ent.byte_at(1) == 88_u8
    return -1 if len < 3
    val = 0
    i = 2
    while i < len
      b = ent.byte_at(i)
      d = if b >= 48_u8 && b <= 57_u8
        (b - 48_u8).to_i64
      elsif b >= 65_u8 && b <= 70_u8
        (b - 55_u8).to_i64
      elsif b >= 97_u8 && b <= 102_u8
        (b - 87_u8).to_i64
      else
        -1
      end
      return -1 if d < 0
      val = val * 16 + d
      return -1 if val > 0x10FFFF
      i += 1
    end
    val
  else
    val = 0
    i = 1
    while i < len
      b = ent.byte_at(i)
      return -1 if b < 48_u8 || b > 57_u8
      val = val * 10 + (b - 48_u8).to_i64
      return -1 if val > 0x10FFFF
      i += 1
    end
    val
  end
end

pub def xml_unescape(s: Str) -> String
  return s.to_string if s.index_of('&') < 0
  len = s.size.to_int
  buf = StringBuf.with_capacity(len.to_size)
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 38_u8
      semi = s.slice(i + 1, len).index_of(';')
      if semi > 0 && semi <= 12
        ent = s.slice(i + 1, i + 1 + semi)
        if ent == "amp"
          buf.push_byte!(38_u8)
          i = i + 2 + semi
          next
        elsif ent == "lt"
          buf.push_byte!(60_u8)
          i = i + 2 + semi
          next
        elsif ent == "gt"
          buf.push_byte!(62_u8)
          i = i + 2 + semi
          next
        elsif ent == "quot"
          buf.push_byte!(34_u8)
          i = i + 2 + semi
          next
        elsif ent == "apos"
          buf.push_byte!(39_u8)
          i = i + 2 + semi
          next
        elsif ent.byte_at(0) == 35_u8
          cp = xml_parse_char_ref(ent)
          if cp > 0
            xml_push_utf8!(mut buf, cp)
            i = i + 2 + semi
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

# ---------------------------------------------------------------------------
# XXE / DTD Security Check
# ---------------------------------------------------------------------------

def xml_starts_with_ci?(src: Str, pos: Int64, needle: Str) -> Bool
  nlen = needle.size.to_int
  return false if pos + nlen > src.size.to_int
  src.slice(pos, pos + nlen).casecmp?(needle)
end

pub def xml_check_safe(src: Str) -> Result[Bool, String]
  len = src.size.to_int
  i = 0
  while i + 1 < len
    if src.byte_at(i) == 60_u8 && src.byte_at(i + 1) == 33_u8
      if xml_starts_with_ci?(src, i, "<!DOCTYPE")
        return Err("XXE protection: <!DOCTYPE declarations are forbidden")
      elsif xml_starts_with_ci?(src, i, "<!ENTITY")
        return Err("XXE protection: <!ENTITY declarations are forbidden")
      elsif xml_starts_with_ci?(src, i, "<!ELEMENT")
        return Err("XXE protection: <!ELEMENT declarations are forbidden")
      elsif xml_starts_with_ci?(src, i, "<!ATTLIST")
        return Err("XXE protection: <!ATTLIST declarations are forbidden")
      end
    end
    i += 1
  end
  Ok(true)
end

# ---------------------------------------------------------------------------
# XML AST Nodes & Safe Streaming Parser
# ---------------------------------------------------------------------------

pub struct XmlAttr
  name: String
  value: String
end

pub struct XmlNode
  tag: String
  text: String
  attrs: Array[XmlAttr]
  depth: Int64
  self_closing: Bool
end

def xml_is_ws?(b: UInt8) -> Bool
  b == 32_u8 || b == 9_u8 || b == 10_u8 || b == 13_u8
end

def xml_skip_ws(s: Str, pos: Int64, len: Int64) -> Int64
  i = pos
  while i < len && xml_is_ws?(s.byte_at(i))
    i += 1
  end
  i
end

pub def xml_parse_tags(src: Str) -> Result[Array[XmlNode], String]
  _safe = try xml_check_safe(src)

  len = src.size.to_int
  # Parallel flat arrays avoid mutating structs with owned Arrays in-place
  n_tags = Array[String].new
  n_texts = Array[String].new
  n_depths = Array[Int64].new
  n_self_close = Array[Bool].new

  attr_owner = Array[Int64].new
  attr_names = Array[String].new
  attr_vals = Array[String].new

  # Open element stack using explicit `open_depth` pointer (no array reassignment inside loop)
  open_tags = Array[String].new
  open_idx = Array[Int64].new
  open_depth = 0
  max_depth = 128

  i = 0
  while i < len
    if src.byte_at(i) == 60_u8
      # Processing instruction <? ... ?>
      if i + 1 < len && src.byte_at(i + 1) == 63_u8
        end_pi = src.slice(i + 2, len).index_of_str("?>")
        return Err("unterminated XML processing instruction") if end_pi < 0
        i = i + 2 + end_pi + 2
        next
      end
      # Comment <!-- ... -->
      if i + 3 < len && src.slice(i, i + 4) == "<!--"
        end_c = src.slice(i + 4, len).index_of_str("-->")
        return Err("unterminated XML comment") if end_c < 0
        i = i + 4 + end_c + 3
        next
      end
      # CDATA <![CDATA[ ... ]]>
      if i + 8 < len && src.slice(i, i + 9) == "<![CDATA["
        end_cd = src.slice(i + 9, len).index_of_str("]]>")
        return Err("unterminated XML CDATA section") if end_cd < 0
        cdata_txt = src.slice(i + 9, i + 9 + end_cd)
        if open_depth > 0
          top_i = open_idx[open_depth - 1]
          buf = StringBuf.with_capacity(n_texts[top_i].size + cdata_txt.size)
          buf << n_texts[top_i]
          buf << cdata_txt
          n_texts[top_i] = buf.freeze
        end
        i = i + 9 + end_cd + 3
        next
      end
      # Reject any other <! declaration
      if i + 1 < len && src.byte_at(i + 1) == 33_u8
        return Err("XXE/DTD declaration rejected")
      end

      # Closing tag </tag>
      if i + 1 < len && src.byte_at(i + 1) == 47_u8
        j = xml_skip_ws(src, i + 2, len)
        name_start = j
        while j < len && xml_is_name_byte?(src.byte_at(j).to_i64)
          j += 1
        end
        close_name = src.slice(name_start, j)
        j = xml_skip_ws(src, j, len)
        return Err("malformed closing tag </#{close_name}>") if j >= len || src.byte_at(j) != 62_u8
        return Err("unexpected closing tag </#{close_name}> with empty stack") if open_depth == 0
        expected = open_tags[open_depth - 1]
        return Err("mismatched closing tag: expected </#{expected}>, got </#{close_name}>") if expected != close_name
        open_depth -= 1
        i = j + 1
        next
      end

      # Opening / self-closing tag <tag attr="val" ...>
      j = i + 1
      return Err("unexpected EOF in XML tag") if j >= len
      return Err("invalid XML tag start character") if !xml_is_name_start_byte?(src.byte_at(j).to_i64)
      name_start = j
      j += 1
      while j < len && xml_is_name_byte?(src.byte_at(j).to_i64)
        j += 1
      end
      tag_name = src.slice(name_start, j)
      node_idx = n_tags.size.to_int
      self_closing = false

      while j < len
        j = xml_skip_ws(src, j, len)
        return Err("unterminated start tag <#{tag_name}>") if j >= len
        c = src.byte_at(j)
        if c == 62_u8
          j += 1
          break
        elsif c == 47_u8 && j + 1 < len && src.byte_at(j + 1) == 62_u8
          self_closing = true
          j += 2
          break
        else
          # Parse attribute name="value" or name='value'
          return Err("invalid XML attribute name in <#{tag_name}>") if !xml_is_name_start_byte?(c.to_i64)
          a_start = j
          j += 1
          while j < len && xml_is_name_byte?(src.byte_at(j).to_i64)
            j += 1
          end
          a_name = src.slice(a_start, j)
          j = xml_skip_ws(src, j, len)
          return Err("expected '=' after XML attribute #{a_name}") if j >= len || src.byte_at(j) != 61_u8
          j = xml_skip_ws(src, j + 1, len)
          return Err("expected quote for XML attribute #{a_name}") if j >= len
          q = src.byte_at(j)
          return Err("XML attribute value must be quoted") if q != 34_u8 && q != 39_u8
          v_start = j + 1
          j = v_start
          while j < len && src.byte_at(j) != q
            j += 1
          end
          return Err("unterminated XML attribute value for #{a_name}") if j >= len
          a_val = xml_unescape(src.slice(v_start, j))
          attr_owner.push!(node_idx)
          attr_names.push!(a_name.to_string)
          attr_vals.push!(a_val)
          j += 1
        end
      end

      return Err("XML nesting depth exceeds limit") if !xml_depth_valid?(open_depth, max_depth)

      n_tags.push!(tag_name.to_string)
      n_texts.push!("")
      n_depths.push!(open_depth)
      n_self_close.push!(self_closing)

      if !self_closing
        if open_depth < open_tags.size.to_int
          open_tags[open_depth] = tag_name.to_string
          open_idx[open_depth] = node_idx
        else
          open_tags.push!(tag_name.to_string)
          open_idx.push!(node_idx)
        end
        open_depth += 1
      end
      i = j
    else
      # Text content up to next '<'
      t_start = i
      lt = src.slice(i, len).index_of('<')
      t_end = if lt < 0 then len else i + lt end
      if open_depth > 0
        raw_t = src.slice(t_start, t_end)
        if !raw_t.blank?
          unesc = xml_unescape(raw_t.trim)
          top_i = open_idx[open_depth - 1]
          buf = StringBuf.with_capacity(n_texts[top_i].size + unesc.size + 1)
          buf << n_texts[top_i]
          buf << unesc
          n_texts[top_i] = buf.freeze
        end
      end
      i = t_end
    end
  end

  if open_depth > 0
    return Err("unclosed XML tag <#{open_tags[open_depth - 1]}>")
  end

  # Assemble owned XmlNode array cleanly
  total_nodes = n_tags.size.to_int
  total_attrs = attr_owner.size.to_int
  nodes = Array[XmlNode].with_capacity(total_nodes)
  ni = 0
  ai = 0
  while ni < total_nodes
    n_attrs = Array[XmlAttr].new
    while ai < total_attrs && attr_owner[ai] == ni
      n_attrs.push!(XmlAttr.new(name: attr_names[ai].to_string, value: attr_vals[ai].to_string))
      ai += 1
    end
    nodes.push!(XmlNode.new(
        tag: n_tags[ni].to_string,
        text: n_texts[ni].to_string,
        attrs: take n_attrs,
        depth: n_depths[ni],
        self_closing: n_self_close[ni]
    ))
    ni += 1
  end
  Ok(nodes)
end

pub def xml_attr(node: XmlNode, attr_name: Str) -> Option[String]
  n = node.attrs.size.to_int
  i = 0
  while i < n
    if node.attrs[i].name == attr_name
      return Some(node.attrs[i].value.to_string)
    end
    i += 1
  end
  None
end

pub def xml_attr_or(node: XmlNode, attr_name: Str, fallback: Str) -> String
  match xml_attr(node, attr_name)
    when Some(v) then v
    when None then fallback.to_string
  end
end

pub def xml_text(src: Str, tag_name: Str) -> Result[Option[String], String]
  nodes = try xml_parse_tags(src)
  n = nodes.size.to_int
  i = 0
  while i < n
    if nodes[i].tag == tag_name
      return Ok(Some(nodes[i].text.to_string))
    end
    i += 1
  end
  Ok(None)
end

pub def xml_find_all(nodes: Array[XmlNode], tag_name: Str) -> Array[XmlNode]
  out = Array[XmlNode].new
  n = nodes.size.to_int
  i = 0
  while i < n
    if nodes[i].tag == tag_name
      acopy = Array[XmlAttr].with_capacity(nodes[i].attrs.size.to_int)
      ai = 0
      an = nodes[i].attrs.size.to_int
      while ai < an
        acopy.push!(XmlAttr.new(name: nodes[i].attrs[ai].name.to_string, value: nodes[i].attrs[ai].value.to_string))
        ai += 1
      end
      out.push!(XmlNode.new(
          tag: nodes[i].tag.to_string,
          text: nodes[i].text.to_string,
          attrs: take acopy,
          depth: nodes[i].depth,
          self_closing: nodes[i].self_closing
      ))
    end
    i += 1
  end
  out
end

# ---------------------------------------------------------------------------
# Ergonomic Safe XmlBuilder
# ---------------------------------------------------------------------------

pub struct XmlBuilder
  buf: StringBuf
end

impl XmlBuilder
  pub def new -> XmlBuilder
    XmlBuilder.new(buf: StringBuf.with_capacity(128))
  end

  pub def prolog!
    @buf << "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n"
  end

  pub def open!(tag: Str)
    @buf.push_byte!(60_u8)
    @buf << tag
    @buf.push_byte!(62_u8)
  end

  pub def open_start!(tag: Str)
    @buf.push_byte!(60_u8)
    @buf << tag
  end

  pub def attr!(name: Str, value: Str)
    @buf.push_byte!(32_u8)
    @buf << name
    @buf << "=\""
    xml_write_escaped!(mut @buf, value)
    @buf.push_byte!(34_u8)
  end

  pub def open_end!
    @buf.push_byte!(62_u8)
  end

  pub def open_self_close!
    @buf << "/>"
  end

  pub def text!(val: Str)
    xml_write_escaped!(mut @buf, val)
  end

  pub def close!(tag: Str)
    @buf << "</"
    @buf << tag
    @buf.push_byte!(62_u8)
  end

  pub def elem!(tag: Str, val: Str)
    open!(tag)
    text!(val)
    close!(tag)
  end

  pub def comment!(val: Str)
    @buf << "<!-- "
    @buf << val
    @buf << " -->"
  end

  pub def build! -> String
    @buf.freeze
  end
end
