# Program 09: Data Formats — CSV (RFC 4180), JSON, and URLs with the Demantoid stdlib
module DataFormatsCsvJson
import std.data.csv
import std.data.json
import std.net.url

def main -> Int64
  # === 1. CSV ===
  puts "=== STD.DATA.CSV — RFC 4180 PARSING AND GENERATION ==="

  csv_doc = "id,name,city,notes\n1,Ana,\"New York, NY\",\"Client \"\"VIP\"\"\"\n2,Luis,London,Regular\n"
  rows = csv.parse_rows(csv_doc) or return 1
  puts "  CSV rows: #{rows.size}"
  assert rows.size == 3

  city_ana  = csv.get_by_header(csv_doc, 0, "city") or return 1
  notes_ana = csv.get_by_header(csv_doc, 0, "notes") or return 1
  name_luis = csv.get_by_header(csv_doc, 1, "name") or return 1
  puts "  Ana -> city:  #{city_ana}"
  puts "  Ana -> notes: #{notes_ana}"
  puts "  Luis -> name: #{name_luis}"

  assert city_ana == "New York, NY"
  assert notes_ana == "Client \"VIP\""
  assert name_luis == "Luis"

  # Generate a CSV row with automatic escaping
  out_fields = Array[String].new
  out_fields.push!("3")
  out_fields.push!("Sophia, Jr.")
  out_fields.push!("Says \"Hello\"")
  csv_line = csv.join_row(out_fields)
  puts "  Generated CSV: #{csv_line}"
  assert csv_line == "3,\"Sophia, Jr.\",\"Says \"\"Hello\"\"\""

  # === 2. JSON ===
  puts "=== STD.DATA.JSON — PARSING, NESTED PATHS, AND BUILDER ==="

  json_doc = "{\"app\":\"Demantoid\",\"version\":1,\"verified\":true,\"server\":{\"host\":\"127.0.0.1\",\"port\":8080},\"targets\":[\"x86_64\",\"arm64\",\"arm32\"]}"
  assert json.valid?(json_doc)
  assert !json.valid?("{\"broken\": ")
  assert json.has?(json_doc, "app")
  assert !json.has?(json_doc, "missing")

  app_name = json.get_str(json_doc, "app") or return 1
  ver = json.get_i64(json_doc, "version") or return 1
  is_ver = json.get_bool(json_doc, "verified") or return 1
  port_raw = json.path_raw(json_doc, "server.port") or return 1
  port = port_raw.to_i64
  targets_raw = json.get_raw(json_doc, "targets") or return 1
  t_len = json.array_len(targets_raw)
  t1_raw = json.array_get(targets_raw, 1) or return 1
  t1 = json.unescape(t1_raw)

  puts "  app:         #{app_name}"
  puts "  version:     #{ver}"
  puts "  verified?:   #{is_ver}"
  puts "  server.port: #{port}"
  puts "  targets[1] of #{t_len}: #{t1}"

  assert app_name == "Demantoid"
  assert ver == 1
  assert is_ver
  assert port == 8080
  assert t_len == 3
  assert t1 == "arm64"

  # Building with JsonBuilder + round-trip
  jb = JsonBuilder.object
  jb.kv_str!("lang", "Demantoid")
  jb.kv_str!("quote", "Ruby + \"Rust\"")
  jb.kv_i64!("year", 2026)
  jb.kv_bool!("zero_gc", true)
  jb.kv_null!("gc")
  built_json = jb.finish_object!
  puts "  Built JSON: #{built_json}"
  assert json.valid?(built_json)
  assert json.get_str(built_json, "quote").unwrap_or("") == "Ruby + \"Rust\""
  assert json.get_i64(built_json, "year").unwrap_or(0) == 2026
  assert json.get_bool(built_json, "zero_gc").unwrap_or(false)

  # === 3. URL & Query Strings ===
  puts "=== STD.NET.URL — ZERO-COPY PARSING AND PERCENT-ENCODING ==="

  u = "https://api.demantoid.dev:8443/v1/search?q=ruby+rust&page=2#top"
  qs = url.query(u)
  puts "  scheme:   #{url.scheme(u)}"
  puts "  host:     #{url.host(u)}"
  puts "  path:     #{url.path(u)}"
  puts "  query q:  #{url.query_get(qs, "q").unwrap_or("")}"
  puts "  fragment: #{url.fragment(u)}"

  assert url.scheme(u) == "https"
  assert url.host(u) == "api.demantoid.dev:8443"
  assert url.path(u) == "/v1/search"
  assert url.query_get(qs, "page").unwrap_or("") == "2"
  assert url.query_get(qs, "q").unwrap_or("") == "ruby rust"
  assert url.fragment(u) == "top"

  encoded = url.encode("hello world/100%")
  puts "  url.encode: #{encoded}"
  assert encoded == "hello%20world%2F100%25"
  assert url.decode(encoded).unwrap_or("") == "hello world/100%"

  0
end
