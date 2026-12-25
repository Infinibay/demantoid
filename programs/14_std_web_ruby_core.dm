# Program 14: Demantoid Stdlib — Web, Ruby-Core, Generic Collections, JSON/URL/HTTP & Terminal TUI
module StdWebRubyCore

import std.prelude
import std.text.string
import std.col.map
import std.col.set
import std.col.range
import std.data.json
import std.net.url
import std.net.http
import std.os.term

def main -> Int64
  # ============================================================
  # 1. STD.TEXT.STRING — Ruby Core + Verified ASCII
  # ============================================================
  puts "=== 1. STD.TEXT.STRING ==="

  assert string.ascii_digit?(48_u8) && string.ascii_digit?(57_u8) && !string.ascii_digit?(65_u8)
  assert string.ascii_upper?(65_u8) && string.ascii_upper?(90_u8) && !string.ascii_upper?(97_u8)
  assert string.ascii_lower?(97_u8) && string.ascii_lower?(122_u8) && !string.ascii_lower?(65_u8)
  assert string.ascii_alpha?(65_u8) && string.ascii_alpha?(122_u8) && !string.ascii_alpha?(48_u8)
  assert string.ascii_alnum?(53_u8) && string.ascii_alnum?(90_u8) && !string.ascii_alnum?(45_u8)
  assert string.ascii_space?(32_u8) && string.ascii_space?(9_u8) && string.ascii_space?(10_u8) && !string.ascii_space?(65_u8)
  assert string.ascii_to_lower(65_u8) == 97_u8 && string.ascii_to_lower(97_u8) == 97_u8
  assert string.ascii_to_upper(122_u8) == 90_u8 && string.ascii_to_upper(90_u8) == 90_u8

  assert string.first_word("  ruby rust  ") == "ruby"
  assert string.before_char("key=val", '=') == "key"
  assert string.after_char("key=val", '=') == "val"
  assert string.repeat("ab", 3) == "ababab"
  assert string.repeat("ab", 0) == ""
  assert string.rjust("42", 5, "0") == "00042"
  assert string.count_char("banana", 'a') == 3

  parts = string.split("a::b::c", "::")
  assert parts.size == 3 && parts[0] == "a" && parts[1] == "b" && parts[2] == "c"

  cparts = string.split_char("x,y,z", ',')
  assert cparts.size == 3 && cparts[0] == "x" && cparts[2] == "z"

  lns = string.lines("one\r\ntwo\nthree")
  assert lns.size == 3 && lns[0] == "one" && lns[1] == "two" && lns[2] == "three"

  wds = string.words("  hello\tworld \n demantoid  ")
  assert wds.size == 3 && wds[0] == "hello" && wds[1] == "world" && wds[2] == "demantoid"

  assert string.replace("foo bar foo", "foo", "baz") == "baz bar baz"
  assert string.replace_first("foo bar foo", "foo", "baz") == "baz bar foo"
  assert string.ljust("hi", 5, ".") == "hi..."
  assert string.rjust("hi", 5, ".") == "...hi"
  assert string.center("hi", 6, "-") == "--hi--"
  assert string.chomp("hello\r\n") == "hello"
  assert string.chomp("hello\n") == "hello"
  assert string.chomp("hello") == "hello"
  assert string.lstrip("  \t abc ") == "abc "
  assert string.rstrip(" abc \t\n") == " abc"
  assert string.truncate("Hello Demantoid", 8, "...") == "Hello..."
  assert string.truncate("Short", 10, "...") == "Short"
  assert string.before_last("a/b/c.dm", '/') == "a/b"
  assert string.after_last("a/b/c.dm", '/') == "c.dm"
  assert string.reverse("demantoid") == "diotnamed"
  assert string.snake_case("HelloWorld") == "hello_world"
  assert string.snake_case("HTTPServer") == "http_server"
  assert string.snake_case("foo-bar baz") == "foo_bar_baz"
  assert string.kebab_case("HelloWorld") == "hello-world"
  assert string.camel_case("hello_world-foo bar") == "helloWorldFooBar"
  assert string.indent("a\n\nb", 2) == "  a\n\n  b"
  puts "std.text.string OK"

  # ============================================================
  # 2. STD.COL.MAP — Generic Map[K, V] (Growth, Delete, Tombstones, Tally)
  # ============================================================
  puts "=== 2. STD.COL.MAP ==="

  assert map.map_next_cap(0) == 16
  assert map.map_next_cap(16) == 32
  assert map.map_probe_slot(14, 5, 16) == 3
  assert map.map_max_load(16) == 11

  sm = Map[String, String].new
  assert sm.empty? && sm.size == 0
  sm.set!("lang", "Demantoid")
  sm.set!("style", "Ruby")
  sm.set!("lang", "Demantoid v1")
  assert sm.size == 2
  assert sm.has?("lang") && !sm.has?("missing")
  assert sm.get("lang").unwrap_or("") == "Demantoid v1"
  assert sm.get_or("missing", "fallback") == "fallback"

  # Stress growth + delete + tombstone reuse over 120 keys
  i = 0
  while i < 120
    sm.set!("key_#{i}", "val_#{i}")
    i += 1
  end
  assert sm.size == 122
  assert sm.get("key_0").unwrap_or("") == "val_0"
  assert sm.get("key_119").unwrap_or("") == "val_119"

  # Delete half (even keys) to exercise tombstones
  i = 0
  while i < 120
    if (i % 2) == 0
      assert sm.delete!("key_#{i}").some?
    end
    i += 1
  end
  assert sm.delete!("key_0").none?
  assert sm.size == 62
  assert !sm.has?("key_42")
  assert sm.has?("key_43") && sm.get("key_43").unwrap_or("") == "val_43"

  # Re-insert deleted keys (tombstone reuse)
  i = 0
  while i < 40
    sm.set!("key_#{i * 2}", "reborn_#{i * 2}")
    i += 1
  end
  assert sm.size == 102
  assert sm.get("key_0").unwrap_or("") == "reborn_0"
  assert sm.get("key_78").unwrap_or("") == "reborn_78"
  assert sm.keys.size == 102 && sm.values.size == 102

  sm.clear!
  assert sm.empty? && sm.size == 0 && !sm.has?("lang")

  # Generic map.tally on String words
  corpus = string.words("ruby rust lean ruby demantoid ruby rust")
  im = map.tally(corpus)
  assert im.get("ruby").unwrap_or(-1) == 3
  assert im.get("rust").unwrap_or(-1) == 2
  assert im.get("lean").unwrap_or(-1) == 1
  assert im.get("demantoid").unwrap_or(-1) == 1
  assert im.get_or("missing", -1) == -1
  assert im.delete!("lean").unwrap_or(-1) == 1 && !im.has?("lean")

  # Map[String, Int64] growth test
  k = 0
  while k < 80
    im.set!("n_#{k}", k * 10)
    k += 1
  end
  assert im.get("n_79").unwrap_or(-1) == 790
  assert im.size == 83
  im.clear!
  assert im.empty?
  puts "std.col.map OK"

  # ============================================================
  # 3. STD.COL.SET — Generic Set[T] & Set Algebra
  # ============================================================
  puts "=== 3. STD.COL.SET ==="

  sa = Set[String].new
  assert sa.empty?
  assert sa.add!("ruby")
  assert !sa.add!("ruby")
  assert sa.add!("rust")
  assert sa.add!("lean")
  assert sa.size == 3 && sa.has?("rust")

  sb = Set[String].new
  sb.add!("rust")
  sb.add!("llvm")
  sb.add!("c11")

  su = sa.union(sb)
  si = sa.intersection(sb)
  sd = sa.difference(sb)
  assert su.size == 5 && su.has?("ruby") && su.has?("llvm")
  assert si.size == 1 && si.has?("rust")
  assert sd.size == 2 && sd.has?("ruby") && sd.has?("lean") && !sd.has?("rust")
  assert si.subset?(sa) && si.subset?(sb) && !sa.subset?(sb)

  assert sa.remove!("lean") && !sa.has?("lean") && sa.size == 2
  sa.clear!
  assert sa.empty?

  # Set[Int64] growth + algebra
  ia = Set[Int64].new
  m = 0
  while m < 60
    assert ia.add!(m)
    m += 1
  end
  assert ia.size == 60 && ia.has?(0) && ia.has?(59) && !ia.has?(60)

  ib = Set[Int64].new
  m = 50
  while m < 70
    ib.add!(m)
    m += 1
  end
  iu = ia.union(ib)
  ii = ia.intersection(ib)
  idiff = ia.difference(ib)
  assert iu.size == 70
  assert ii.size == 10 && ii.has?(50) && ii.has?(59) && !ii.has?(49)
  assert idiff.size == 50 && idiff.has?(0) && !idiff.has?(50)
  assert ii.subset?(ia) && ii.subset?(ib)
  assert ia.remove!(10) && !ia.has?(10) && ia.size == 59
  assert ii.to_array.size == 10
  puts "std.col.set OK"

  # ============================================================
  # 4. STD.COL.RANGE — IntRange + Verified Kernels
  # ============================================================
  puts "=== 4. STD.COL.RANGE ==="

  assert range.range_len_excl(2, 10) == 8
  assert range.range_len_excl(10, 2) == 0
  assert range.range_len_incl(1, 10) == 10
  assert range.range_sum_incl(1, 100) == 5050
  assert range.range_sum_incl(10, 5) == 0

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
  puts "std.col.range OK"

  # ============================================================
  # 5. STD.DATA.JSON — Strict RFC 8259 Validator, Types & Builders
  # ============================================================
  puts "=== 5. STD.DATA.JSON ==="

  assert json.valid?("{}")
  assert json.valid?("[]")
  assert json.valid?("{\"a\":1,\"b\":[true,false,null,-3.14e+2,\"hi\\u0041\"]}")
  assert json.valid?("  0  ")

  assert !json.valid?("")
  assert !json.valid?("   ")
  assert !json.valid?("garbage")
  assert !json.valid?("{123}")
  assert !json.valid?("[1,]")
  assert !json.valid?("{\"a\":1,}")
  assert !json.valid?("01")
  assert !json.valid?("1.")
  assert !json.valid?("1e")
  assert !json.valid?("\"\\x\"")
  assert !json.valid?("\"unclosed")
  assert !json.valid?("tru")
  assert !json.valid?("[1 2]")
  assert !json.valid?("{\"a\"}")
  assert !json.valid?("{\"a\":1} extra")

  ctrl = "a\x01\nb"
  assert json.escape(ctrl) == "a\\u0001\\nb"
  assert json.unescape("\"\\u0041\\n\\t\"") == "A\n\t"

  assert json.value_type("{\"k\":1}") == "object"
  assert json.value_type("[1,2]") == "array"
  assert json.value_type("\"hi\"") == "string"
  assert json.value_type("-42.5") == "number"
  assert json.value_type("true") == "bool"
  assert json.value_type("null") == "null"
  assert json.value_type("{bad}") == "invalid"

  jab = JsonArrayBuilder.new
  jab.push_str!("x\"y")
  jab.push_i64!(42)
  jab.push_f64!(3.5)
  jab.push_bool!(true)
  jab.push_null!
  arr_json = jab.finish!
  assert json.valid?(arr_json)
  assert json.array_len(arr_json) == 5
  assert json.unescape(json.array_get(arr_json, 0).unwrap_or("")) == "x\"y"

  jb = JsonBuilder.object
  jb.kv_str!("name", "Demantoid")
  jb.kv_i64!("port", 8080)
  jb.kv_f64!("pi", 3.14)
  jb.kv_bool!("fast", true)
  jb.kv_null!("gc")
  jb.kv_raw!("items", arr_json)
  obj_json = jb.finish_object!
  assert json.valid?(obj_json)
  assert json.get_str(obj_json, "name").unwrap_or("") == "Demantoid"
  assert json.get_str(obj_json, "missing").none?
  assert json.get_i64(obj_json, "port").unwrap_or(-1) == 8080
  assert json.get_i64(obj_json, "missing").none?
  pi_v = json.get_f64(obj_json, "pi").unwrap_or(0.0)
  assert pi_v > 3.13 && pi_v < 3.15
  assert json.get_f64(obj_json, "missing").none?
  assert json.is_null?(obj_json, "gc") && !json.is_null?(obj_json, "name")
  jkeys = json.keys(obj_json)
  assert jkeys.size == 6 && jkeys[0] == "name" && jkeys[5] == "items"
  puts "std.data.json OK"

  # ============================================================
  # 6. STD.NET.URL — Zero-Copy UrlParts & QueryBuilder
  # ============================================================
  puts "=== 6. STD.NET.URL ==="

  assert url.host("https://x.com#f") == "x.com"
  assert url.host("https://x.com:8443#f") == "x.com:8443"
  assert url.hostname("https://x.com:8443/a") == "x.com"
  assert url.port("https://x.com:8443/a") == 8443
  assert url.port("https://x.com/a") == -1
  assert url.hostname("http://[::1]:9000/test") == "[::1]"
  assert url.port("http://[::1]:9000/test") == 9000

  up = url.parse("https://api.demantoid.dev:443/v1/items?q=hello+world&tag=a%2Fb#sec2")
  assert up.scheme == "https"
  assert up.host == "api.demantoid.dev:443"
  assert up.path == "/v1/items"
  assert up.query == "q=hello+world&tag=a%2Fb"
  assert up.fragment == "sec2"
  assert url.query_get(up.query, "q").unwrap_or("") == "hello world"
  assert url.query_get(up.query, "tag").unwrap_or("") == "a/b"

  up2 = url.parse("https://x.com#top")
  assert up2.scheme == "https" && up2.host == "x.com" && up2.path == "/" && up2.query == "" && up2.fragment == "top"

  assert url.join("https://example.com/docs/intro.html", "guide.html") == "https://example.com/docs/guide.html"
  assert url.join("https://example.com/docs/intro.html", "/api/v2") == "https://example.com/api/v2"

  qb = QueryBuilder.new
  qb.add!("q", "ruby & rust")
  qb.add_i64!("page", 3)
  qs_built = qb.build!
  assert qs_built == "q=ruby%20%26%20rust&page=3"
  assert url.query_get(qs_built, "q").unwrap_or("") == "ruby & rust"
  puts "std.net.url OK"

  # ============================================================
  # 7. STD.NET.HTTP — Status, MIME, Zero-Copy ReqLine, Headers & Cookies
  # ============================================================
  puts "=== 7. STD.NET.HTTP ==="

  assert http.status_class(200) == 2 && http.status_class(404) == 4 && http.status_class(503) == 5
  assert http.status_info?(101) && http.status_ok?(204) && http.status_redirect?(301)
  assert http.status_client_error?(404) && http.status_server_error?(500)
  assert !http.status_ok?(404)
  assert http.status_text(200) == "OK" && http.status_text(404) == "Not Found" && http.status_text(418) == "I'm a Teapot"

  assert http.mime_from_ext(".json") == "application/json"
  assert http.mime_from_ext("HTML") == "text/html; charset=utf-8"
  assert http.mime_from_ext(".wasm") == "application/wasm"
  assert http.mime_from_ext(".unknownext") == "application/octet-stream"

  rl = http.parse_req_line("POST /api/v1/users?active=1 HTTP/1.1\r\n")
  assert rl.method == "POST" && rl.target == "/api/v1/users?active=1" && rl.version == "HTTP/1.1"

  raw_hdrs = "Host: api.example.com\r\nContent-Type: application/json\r\nX-Custom: hello\r\n"
  assert http.header_get(raw_hdrs, "content-type") == "application/json"
  assert http.header_get(raw_hdrs, "HOST") == "api.example.com"
  assert http.header_get(raw_hdrs, "missing") == ""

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

  assert http.cookie_get("theme=dark; session_id=abc123; lang=es", "session_id") == "abc123"
  assert http.cookie_get("theme=dark; session_id=abc123", "missing") == ""
  sc = http.set_cookie("sid", "tok99", "/", 3600, true, true)
  assert sc == "sid=tok99; Path=/; Max-Age=3600; HttpOnly; Secure"
  puts "std.net.http OK"

  # ============================================================
  # 8. STD.OS.TERM — ANSI Styling, Strip, Progress Bar & TableBuilder
  # ============================================================
  puts "=== 8. STD.OS.TERM ==="

  assert term.progress_percent(0, 100) == 0
  assert term.progress_percent(50, 200) == 25
  assert term.progress_percent(150, 100) == 100
  assert term.progress_filled_cols(5, 10, 20) == 10
  assert term.progress_filled_cols(10, 10, 20) == 20

  styled = term.bold(term.green("PASS"))
  assert styled != "PASS"
  assert term.strip(styled) == "PASS"
  assert term.strip(term.red("ERR") + " " + term.cyan("INFO")) == "ERR INFO"

  pbar = term.progress_bar(3, 10, 10)
  assert pbar == "[###-------] 30%"
  assert term.progress_bar(10, 10, 10) == "[##########] 100%"

  tb = TableBuilder.new
  h_cols = Array[String].new
  h_cols.push!("Module")
  h_cols.push!("Status")
  tb.header!(h_cols)

  r1 = Array[String].new
  r1.push!("std.col.map")
  r1.push!(term.green("OK"))
  tb.row!(r1)

  r2 = Array[String].new
  r2.push!("std.net.http")
  r2.push!(term.cyan("VERIFIED"))
  tb.row!(r2)

  tbl = tb.render
  puts tbl
  plain_tbl = term.strip(tbl)
  assert plain_tbl.contains?("| Module       | Status   |")
  assert plain_tbl.contains?("| std.col.map  | OK       |")
  assert plain_tbl.contains?("| std.net.http | VERIFIED |")
  puts "std.os.term OK"

  puts term.green("ALL 8 WEB, COLLECTIONS & TERMINAL MODULES PASSED!")
  0
end
