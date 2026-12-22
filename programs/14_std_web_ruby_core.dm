# Programa 14: Demantoid Stdlib v1.0 — Web, Ruby-Core, Collections, HTML/MD/JSON/URL/HTTP & ANSI TUI
module StdWebRubyCore

import std.string
import std.map
import std.set
import std.range
import std.html
import std.md
import std.json
import std.url
import std.http
import std.ansi

def main -> Int64
  # ============================================================
  # 1. STD.STRING — Ruby Core + Verified ASCII
  # ============================================================
  puts section_banner("1. STD.STRING")

  assert ascii_digit?(48_u8) && ascii_digit?(57_u8) && !ascii_digit?(65_u8)
  assert ascii_upper?(65_u8) && ascii_upper?(90_u8) && !ascii_upper?(97_u8)
  assert ascii_lower?(97_u8) && ascii_lower?(122_u8) && !ascii_lower?(65_u8)
  assert ascii_alpha?(65_u8) && ascii_alpha?(122_u8) && !ascii_alpha?(48_u8)
  assert ascii_alnum?(53_u8) && ascii_alnum?(90_u8) && !ascii_alnum?(45_u8)
  assert ascii_space?(32_u8) && ascii_space?(9_u8) && ascii_space?(10_u8) && !ascii_space?(65_u8)
  assert ascii_to_lower(65_u8) == 97_u8 && ascii_to_lower(97_u8) == 97_u8
  assert ascii_to_upper(122_u8) == 90_u8 && ascii_to_upper(90_u8) == 90_u8

  assert first_word("  ruby rust  ") == "ruby"
  assert before_char("key=val", '=') == "key"
  assert after_char("key=val", '=') == "val"
  assert repeat_str("ab", 3) == "ababab"
  assert repeat_str("ab", 0) == ""
  assert pad_left_str("42", 5, "0") == "00042"
  assert pad_left_str("x", 3, "ab") == "ababx"
  assert count_char("banana", 'a') == 3

  parts = str_split("a::b::c", "::")
  assert parts.size == 3 && parts[0] == "a" && parts[1] == "b" && parts[2] == "c"

  cparts = str_split_char("x,y,z", ',')
  assert cparts.size == 3 && cparts[0] == "x" && cparts[2] == "z"

  lns = str_lines("one\r\ntwo\nthree")
  assert lns.size == 3 && lns[0] == "one" && lns[1] == "two" && lns[2] == "three"

  wds = str_words("  hello\tworld \n demantoid  ")
  assert wds.size == 3 && wds[0] == "hello" && wds[1] == "world" && wds[2] == "demantoid"

  assert str_replace("foo bar foo", "foo", "baz") == "baz bar baz"
  assert str_replace_first("foo bar foo", "foo", "baz") == "baz bar foo"
  assert str_ljust("hi", 5, ".") == "hi..."
  assert str_rjust("hi", 5, ".") == "...hi"
  assert str_center("hi", 6, "-") == "--hi--"
  assert str_chomp("hello\r\n") == "hello"
  assert str_chomp("hello\n") == "hello"
  assert str_chomp("hello") == "hello"
  assert str_lstrip("  \t abc ") == "abc "
  assert str_rstrip(" abc \t\n") == " abc"
  assert str_truncate("Hello Demantoid", 8, "...") == "Hello..."
  assert str_truncate("Short", 10, "...") == "Short"
  assert str_before_last("a/b/c.dm", '/') == "a/b"
  assert str_after_last("a/b/c.dm", '/') == "c.dm"
  assert str_reverse("demantoid") == "diotnamed"
  assert str_snake_case("HelloWorld") == "hello_world"
  assert str_snake_case("HTTPServer") == "http_server"
  assert str_snake_case("foo-bar baz") == "foo_bar_baz"
  assert str_kebab_case("HelloWorld") == "hello-world"
  assert str_camel_case("hello_world-foo bar") == "helloWorldFooBar"
  assert str_indent("a\n\nb", 2) == "  a\n\n  b"
  puts "std.string OK"

  # ============================================================
  # 2. STD.MAP — StrMap & IntMap (Growth, Delete, Tombstones, Tally)
  # ============================================================
  puts section_banner("2. STD.MAP")

  assert map_next_cap(0) == 16
  assert map_next_cap(16) == 32
  assert map_probe_slot(14, 5, 16) == 3
  assert map_needs_grow?(12, 16)
  assert !map_needs_grow?(5, 16)

  sm = StrMap.new
  assert sm.empty? && sm.size == 0
  sm.set!("lang", "Demantoid")
  sm.set!("style", "Ruby")
  sm.set!("lang", "Demantoid v1")
  assert sm.size == 2
  assert sm.has?("lang") && !sm.has?("missing")
  assert sm.get("lang") == "Demantoid v1"
  assert sm.get_or("missing", "fallback") == "fallback"

  # Stress growth + delete + tombstone reuse over 120 keys
  i = 0
  while i < 120
    sm.set!("key_#{i}", "val_#{i}")
    i += 1
  end
  assert sm.size == 122
  assert sm.get("key_0") == "val_0"
  assert sm.get("key_119") == "val_119"

  # Delete half (even keys) to exercise tombstones
  i = 0
  while i < 120
    if (i % 2) == 0
      assert sm.delete!("key_#{i}")
    end
    i += 1
  end
  assert !sm.delete!("key_0")
  assert sm.size == 62
  assert !sm.has?("key_42")
  assert sm.has?("key_43") && sm.get("key_43") == "val_43"

  # Re-insert deleted keys (tombstone reuse)
  i = 0
  while i < 40
    sm.set!("key_#{i * 2}", "reborn_#{i * 2}")
    i += 1
  end
  assert sm.size == 102
  assert sm.get("key_0") == "reborn_0"
  assert sm.get("key_78") == "reborn_78"
  assert sm.keys.size == 102 && sm.values.size == 102

  sm.clear!
  assert sm.empty? && sm.size == 0 && !sm.has?("lang")

  # IntMap + Ruby tally via .inc!
  im = IntMap.new
  corpus = str_words("ruby rust lean ruby demantoid ruby rust")
  j = 0
  while j < corpus.size.to_int
    im.inc!(corpus[j].as_str, 1)
    j += 1
  end
  assert im.get("ruby") == 3
  assert im.get("rust") == 2
  assert im.get("lean") == 1
  assert im.get("demantoid") == 1
  assert im.get_or("missing", -1) == -1
  assert im.inc!("ruby", 7) == 10
  assert im.delete!("lean") && !im.has?("lean")

  # IntMap growth test
  k = 0
  while k < 80
    im.set!("n_#{k}", k * 10)
    k += 1
  end
  assert im.get("n_79") == 790
  assert im.size == 83
  im.clear!
  assert im.empty?
  puts "std.map OK"

  # ============================================================
  # 3. STD.SET — StrSet, IntSet & Set Algebra
  # ============================================================
  puts section_banner("3. STD.SET")

  sa = StrSet.new
  assert sa.empty?
  assert sa.add!("ruby")
  assert !sa.add!("ruby")
  assert sa.add!("rust")
  assert sa.add!("lean")
  assert sa.size == 3 && sa.has?("rust")

  sb = StrSet.new
  sb.add!("rust")
  sb.add!("llvm")
  sb.add!("c11")

  su = strset_union(sa, sb)
  si = strset_intersection(sa, sb)
  sd = strset_difference(sa, sb)
  assert su.size == 5 && su.has?("ruby") && su.has?("llvm")
  assert si.size == 1 && si.has?("rust")
  assert sd.size == 2 && sd.has?("ruby") && sd.has?("lean") && !sd.has?("rust")
  assert strset_subset?(si, sa) && strset_subset?(si, sb) && !strset_subset?(sa, sb)

  assert sa.remove!("lean") && !sa.has?("lean") && sa.size == 2
  sa.clear!
  assert sa.empty?

  # IntSet growth + algebra
  ia = IntSet.new
  m = 0
  while m < 60
    assert ia.add!(m)
    m += 1
  end
  assert ia.size == 60 && ia.has?(0) && ia.has?(59) && !ia.has?(60)

  ib = IntSet.new
  m = 50
  while m < 70
    ib.add!(m)
    m += 1
  end
  iu = intset_union(ia, ib)
  ii = intset_intersection(ia, ib)
  idiff = intset_difference(ia, ib)
  assert iu.size == 70
  assert ii.size == 10 && ii.has?(50) && ii.has?(59) && !ii.has?(49)
  assert idiff.size == 50 && idiff.has?(0) && !idiff.has?(50)
  assert intset_subset?(ii, ia) && intset_subset?(ii, ib)
  assert ia.remove!(10) && !ia.has?(10) && ia.size == 59
  assert ii.to_array.size == 10
  puts "std.set OK"

  # ============================================================
  # 4. STD.RANGE — IntRange + Verified Kernels
  # ============================================================
  puts section_banner("4. STD.RANGE")

  assert range_len_excl(2, 10) == 8
  assert range_len_excl(10, 2) == 0
  assert range_len_incl(1, 10) == 10
  assert range_contains_excl?(5, 1, 10) && !range_contains_excl?(10, 1, 10)
  assert range_overlap_excl?(1, 5, 4, 8) && !range_overlap_excl?(1, 5, 5, 8)
  assert range_sum_incl(1, 100) == 5050
  assert range_sum_incl(10, 5) == 0

  ri = IntRange.inclusive(1, 10)
  assert ri.size == 10 && !ri.empty?
  assert ri.contains?(1) && ri.contains?(10) && !ri.contains?(11)
  assert ri.clamp(-5) == 1 && ri.clamp(50) == 10 && ri.clamp(7) == 7
  assert ri.sum == 55
  arr_r = ri.to_array
  assert arr_r.size == 10 && arr_r[0] == 1 && arr_r[9] == 10

  re = IntRange.exclusive(5, 15)
  assert re.size == 10 && re.contains?(5) && !re.contains?(15)
  assert re.clamp(20) == 14
  assert ri.overlap?(re)
  assert !IntRange.exclusive(1, 5).overlap?(IntRange.exclusive(5, 10))
  assert IntRange.inclusive(-3, 3).sum == 0
  assert IntRange.exclusive(5, 5).empty? && IntRange.exclusive(5, 5).sum == 0
  puts "std.range OK"

  # ============================================================
  # 5. STD.HTML — XSS-Safe Escaping & HtmlBuilder
  # ============================================================
  puts section_banner("5. STD.HTML")

  xss = "<script>alert(\"x'&y\")</script>"
  esc = html_escape(xss)
  assert esc == "&lt;script&gt;alert(&quot;x&#39;&amp;y&quot;)&lt;/script&gt;"
  assert html_unescape(esc) == xss
  assert html_unescape("&#65;&#x42;&apos;") == "AB'"

  hb = HtmlBuilder.new
  hb.open_attr!("div", "data-title", "a\"b<c>")
  hb.tag_class!("h1", "hero\"x", "Hello <World>")
  hb.tag!("p", "1 < 2 & 3 > 2")
  hb.void_tag!("br", "")
  hb.text!("safe & sound")
  hb.raw!("<span>raw</span>")
  hb.close!("div")
  doc = hb.build!
  assert doc.contains?("data-title=\"a&quot;b&lt;c&gt;\"")
  assert doc.contains?("<h1 class=\"hero&quot;x\">Hello &lt;World&gt;</h1>")
  assert doc.contains?("<p>1 &lt; 2 &amp; 3 &gt; 2</p>")
  assert doc.contains?("<br>safe &amp; sound<span>raw</span></div>")
  puts "std.html OK"

  # ============================================================
  # 6. STD.MD — XSS-Safe Markdown + Extended Blocks
  # ============================================================
  puts section_banner("6. STD.MD")

  # XSS payloads inside inline bold, italic, code, links, and fenced blocks MUST be escaped
  evil_inline = md_inline_to_html("**<img src=x>** *<script>1</script>* `<b>` ~~<del>~~ [bad](javascript:alert(1)) [ok](https://a.com\"x)")
  assert !evil_inline.contains?("<img")
  assert !evil_inline.contains?("<script>")
  assert !evil_inline.contains?("javascript:")
  assert evil_inline.contains?("<strong>&lt;img src=x&gt;</strong>")
  assert evil_inline.contains?("<em>&lt;script&gt;1&lt;/script&gt;</em>")
  assert evil_inline.contains?("<code>&lt;b&gt;</code>")
  assert evil_inline.contains?("<del>&lt;del&gt;</del>")
  assert evil_inline.contains?("<a href=\"#\">bad</a>")
  assert evil_inline.contains?("<a href=\"https://a.com&quot;x\">ok</a>")

  mb = MdBuilder.new
  mb.h1!("Title")
  mb.h2!("Sub")
  mb.h3!("Deep")
  mb.quote!("Wisdom")
  mb.hr!
  mb.paragraph!("#### H4 Heading\n1. First\n2. Second\n\n~~old~~ and **new**")
  mb.code_block!("html", "<script>alert(1)</script>")
  md_src = mb.build!

  assert md_extract_title(md_src) == "Title"
  assert md_count_headings(md_src) == 4
  hs = md_headings(md_src)
  assert hs.size == 4 && hs[0] == "Title" && hs[3] == "H4 Heading"

  rendered_md = md_to_html(md_src)
  assert rendered_md.contains?("<h1>Title</h1>")
  assert rendered_md.contains?("<h3>Deep</h3>")
  assert rendered_md.contains?("<h4>H4 Heading</h4>")
  assert rendered_md.contains?("<blockquote>Wisdom</blockquote>")
  assert rendered_md.contains?("<hr>")
  assert rendered_md.contains?("<ol>")
  assert rendered_md.contains?("  <li>First</li>")
  assert rendered_md.contains?("<del>old</del>")
  assert rendered_md.contains?("class=\"language-html\"")
  assert rendered_md.contains?("<pre><code>")
  assert !rendered_md.contains?("<script>")
  assert rendered_md.contains?("&lt;script&gt;alert(1)&lt;/script&gt;")
  puts "std.md OK"

  # ============================================================
  # 7. STD.JSON — Strict RFC 8259 Validator, Types & Builders
  # ============================================================
  puts section_banner("7. STD.JSON")

  # Valid JSON
  assert json_valid?("{}")
  assert json_valid?("[]")
  assert json_valid?("{\"a\":1,\"b\":[true,false,null,-3.14e+2,\"hi\\u0041\"]}")
  assert json_valid?("  0  ")

  # Strictly rejected malformed JSON!
  assert !json_valid?("")
  assert !json_valid?("   ")
  assert !json_valid?("garbage")
  assert !json_valid?("{123}")
  assert !json_valid?("[1,]")
  assert !json_valid?("{\"a\":1,}")
  assert !json_valid?("01")
  assert !json_valid?("1.")
  assert !json_valid?("1e")
  assert !json_valid?("\"\\x\"")
  assert !json_valid?("\"unclosed")
  assert !json_valid?("tru")
  assert !json_valid?("[1 2]")
  assert !json_valid?("{\"a\"}")
  assert !json_valid?("{\"a\":1} extra")

  # Control-char escaping & \u00XX unescape
  ctrl = "a\x01\nb"
  assert json_escape(ctrl) == "a\\u0001\\nb"
  assert json_unescape("\"\\u0041\\n\\t\"") == "A\n\t"

  # Type classifier
  assert json_type("{\"k\":1}") == "object"
  assert json_type("[1,2]") == "array"
  assert json_type("\"hi\"") == "string"
  assert json_type("-42.5") == "number"
  assert json_type("true") == "bool"
  assert json_type("null") == "null"
  assert json_type("{bad}") == "invalid"

  # JsonBuilder + JsonArrayBuilder + typed getters
  jab = JsonArrayBuilder.new
  jab.push_str!("x\"y")
  jab.push_i64!(42)
  jab.push_f64!(3.5)
  jab.push_bool!(true)
  jab.push_null!
  arr_json = jab.finish!
  assert json_valid?(arr_json)
  assert json_array_len(arr_json) == 5
  assert json_unescape(json_array_get(arr_json, 0)) == "x\"y"

  jb = JsonBuilder.object
  jb.kv_str!("name", "Demantoid")
  jb.kv_i64!("port", 8080)
  jb.kv_f64!("pi", 3.14)
  jb.kv_bool!("fast", true)
  jb.kv_null!("gc")
  jb.kv_raw!("items", arr_json)
  obj_json = jb.finish_object!
  assert json_valid?(obj_json)
  assert json_get_str_or(obj_json, "name", "x") == "Demantoid"
  assert json_get_str_or(obj_json, "missing", "def") == "def"
  assert json_get_i64_or(obj_json, "port", 0) == 8080
  assert json_get_i64_or(obj_json, "missing", 99) == 99
  assert json_get_f64(obj_json, "pi", 0.0) > 3.13 && json_get_f64(obj_json, "pi", 0.0) < 3.15
  assert json_get_f64(obj_json, "missing", 9.5) == 9.5
  assert json_is_null?(obj_json, "gc") && !json_is_null?(obj_json, "name")
  jkeys = json_keys(obj_json)
  assert jkeys.size == 6 && jkeys[0] == "name" && jkeys[5] == "items"
  puts "std.json OK"

  # ============================================================
  # 8. STD.URL — `#` Bugfix, Zero-Copy UrlParts & QueryBuilder
  # ============================================================
  puts section_banner("8. STD.URL")

  assert url_is_unreserved?(65_u8) && url_is_unreserved?(126_u8) && !url_is_unreserved?(32_u8)
  # Critical `#` bugfix!
  assert url_host("https://x.com#f") == "x.com"
  assert url_host("https://x.com:8443#f") == "x.com:8443"
  assert url_hostname("https://x.com:8443/a") == "x.com"
  assert url_port("https://x.com:8443/a") == 8443
  assert url_port("https://x.com/a") == -1
  assert url_hostname("http://[::1]:9000/test") == "[::1]"
  assert url_port("http://[::1]:9000/test") == 9000

  up = url_parse("https://api.demantoid.dev:443/v1/items?q=hello+world&tag=a%2Fb#sec2")
  assert up.scheme == "https"
  assert up.host == "api.demantoid.dev:443"
  assert up.path == "/v1/items"
  assert up.query == "q=hello+world&tag=a%2Fb"
  assert up.fragment == "sec2"
  assert query_get_decoded(up.query, "q") == "hello world"
  assert query_get_decoded(up.query, "tag") == "a/b"

  up2 = url_parse("https://x.com#top")
  assert up2.scheme == "https" && up2.host == "x.com" && up2.path == "/" && up2.query == "" && up2.fragment == "top"

  assert url_join("https://example.com/docs/intro.html", "guide.html") == "https://example.com/docs/guide.html"
  assert url_join("https://example.com/docs/intro.html", "/api/v2") == "https://example.com/api/v2"

  qb = QueryBuilder.new
  qb.add!("q", "ruby & rust")
  qb.add_i64!("page", 3)
  qs_built = qb.build!
  assert qs_built == "q=ruby%20%26%20rust&page=3"
  assert query_get_decoded(qs_built, "q") == "ruby & rust"
  puts "std.url OK"

  # ============================================================
  # 9. STD.HTTP — Status, MIME, Zero-Copy ReqLine, Headers & Cookies
  # ============================================================
  puts section_banner("9. STD.HTTP")

  assert http_status_class(200) == 2 && http_status_class(404) == 4 && http_status_class(503) == 5
  assert http_status_info?(101) && http_status_ok?(204) && http_status_redirect?(301)
  assert http_status_client_error?(404) && http_status_server_error?(500)
  assert !http_status_ok?(404)
  assert http_status_text(200) == "OK" && http_status_text(404) == "Not Found" && http_status_text(418) == "I'm a Teapot"

  assert mime_from_ext(".json") == "application/json"
  assert mime_from_ext("HTML") == "text/html; charset=utf-8"
  assert mime_from_ext(".wasm") == "application/wasm"
  assert mime_from_ext(".unknownext") == "application/octet-stream"

  rl = http_parse_req_line("POST /api/v1/users?active=1 HTTP/1.1\r\n")
  assert rl.method == "POST" && rl.target == "/api/v1/users?active=1" && rl.version == "HTTP/1.1"

  raw_hdrs = "Host: api.example.com\r\nContent-Type: application/json\r\nX-Custom: hello\r\n"
  assert http_header_get(raw_hdrs, "content-type") == "application/json"
  assert http_header_get(raw_hdrs, "HOST") == "api.example.com"
  assert http_header_get(raw_hdrs, "missing") == ""

  hdrs = HttpHeaders.new
  hdrs.set!("Content-Type", "text/plain")
  hdrs.set!("content-type", "application/json")
  hdrs.set!("X-Powered-By", "Demantoid")
  assert hdrs.size == 2
  assert hdrs.has?("CONTENT-TYPE")
  assert hdrs.get("content-type") == "application/json"
  formatted_h = hdrs.format
  assert formatted_h.contains?("Content-Type: application/json\r\n")
  assert formatted_h.contains?("X-Powered-By: Demantoid\r\n")

  assert http_cookie_get("theme=dark; session_id=abc123; lang=es", "session_id") == "abc123"
  assert http_cookie_get("theme=dark; session_id=abc123", "missing") == ""
  sc = http_set_cookie("sid", "tok99", "/", 3600, true, true)
  assert sc == "sid=tok99; Path=/; Max-Age=3600; HttpOnly; Secure"
  puts "std.http OK"

  # ============================================================
  # 10. STD.ANSI — Styling, Strip, Progress Bar & TableBuilder
  # ============================================================
  puts section_banner("10. STD.ANSI")

  assert progress_percent(0, 100) == 0
  assert progress_percent(50, 200) == 25
  assert progress_percent(150, 100) == 100
  assert progress_filled_cols(5, 10, 20) == 10
  assert progress_filled_cols(10, 10, 20) == 20

  styled = ansi_bold(ansi_green("PASS"))
  assert styled != "PASS"
  assert ansi_strip(styled) == "PASS"
  assert ansi_strip(ansi_red("ERR") + " " + ansi_cyan("INFO")) == "ERR INFO"

  pbar = progress_bar(3, 10, 10)
  assert pbar == "[###-------] 30%"
  assert progress_bar(10, 10, 10) == "[##########] 100%"

  tb = TableBuilder.new
  h_cols = Array[String].new
  h_cols.push!("Module")
  h_cols.push!("Status")
  tb.header!(h_cols)

  r1 = Array[String].new
  r1.push!("std.map")
  r1.push!(ansi_green("OK"))
  tb.row!(r1)

  r2 = Array[String].new
  r2.push!("std.http")
  r2.push!(ansi_cyan("VERIFIED"))
  tb.row!(r2)

  tbl = tb.render
  puts tbl
  plain_tbl = ansi_strip(tbl)
  assert plain_tbl.contains?("| Module   | Status   |")
  assert plain_tbl.contains?("|----------|----------|")
  assert plain_tbl.contains?("| std.map  | OK       |")
  assert plain_tbl.contains?("| std.http | VERIFIED |")
  puts "std.ansi OK"

  puts ansi_green("ALL 10 STD-WEB MODULES PASSED!")
  0
end
