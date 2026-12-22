# Programa 09: Formatos de Datos — CSV (RFC 4180), JSON y URLs con la stdlib de Demantoid
module DataFormatsCsvJson
import std.data.csv
import std.data.json
import std.net.url

def main -> Int64
  # === 1. CSV ===
  puts "=== STD.DATA.CSV — PARSEO RFC 4180 Y GENERACION ==="

  csv_doc = "id,nombre,ciudad,notas\n1,Ana,\"Buenos Aires, AR\",\"Cliente \"\"VIP\"\"\"\n2,Luis,Madrid,Regular\n"
  rows = csv.parse_rows(csv_doc).unwrap
  puts "  Filas CSV: #{rows.size}"
  assert rows.size == 3

  ciudad_ana = csv.get_by_header(csv_doc, 0, "ciudad").unwrap
  notas_ana  = csv.get_by_header(csv_doc, 0, "notas").unwrap
  nombre_luis = csv.get_by_header(csv_doc, 1, "nombre").unwrap
  puts "  Ana -> ciudad: #{ciudad_ana}"
  puts "  Ana -> notas:  #{notas_ana}"
  puts "  Luis -> nombre: #{nombre_luis}"

  assert ciudad_ana == "Buenos Aires, AR"
  assert notas_ana == "Cliente \"VIP\""
  assert nombre_luis == "Luis"

  # Generar una fila CSV con escapado automático
  out_fields = Array[String].new
  out_fields.push!("3")
  out_fields.push!("Sofía, Jr.")
  out_fields.push!("Dice \"Hola\"")
  csv_line = csv.join_row(out_fields)
  puts "  CSV generado: #{csv_line}"
  assert csv_line == "3,\"Sofía, Jr.\",\"Dice \"\"Hola\"\"\""

  # === 2. JSON ===
  puts "=== STD.DATA.JSON — PARSEO, RUTAS ANIDADAS Y BUILDER ==="

  json_doc = "{\"app\":\"Demantoid\",\"version\":1,\"verified\":true,\"server\":{\"host\":\"127.0.0.1\",\"port\":8080},\"targets\":[\"x86_64\",\"arm64\",\"arm32\"]}"
  assert json.valid?(json_doc)
  assert !json.valid?("{\"roto\": ")
  assert json.has?(json_doc, "app")
  assert !json.has?(json_doc, "missing")

  app_name = json.get_str(json_doc, "app").unwrap
  ver = json.get_i64(json_doc, "version").unwrap
  is_ver = json.get_bool(json_doc, "verified").unwrap
  port = json.path_raw(json_doc, "server.port").unwrap.to_i64
  targets_raw = json.get_raw(json_doc, "targets").unwrap
  t_len = json.array_len(targets_raw)
  t1 = json.unescape(json.array_get(targets_raw, 1).unwrap)

  puts "  app:         #{app_name}"
  puts "  version:     #{ver}"
  puts "  verified?:   #{is_ver}"
  puts "  server.port: #{port}"
  puts "  targets[1] de #{t_len}: #{t1}"

  assert app_name == "Demantoid"
  assert ver == 1
  assert is_ver
  assert port == 8080
  assert t_len == 3
  assert t1 == "arm64"

  # Construcción con JsonBuilder + round-trip
  jb = JsonBuilder.object
  jb.kv_str!("lang", "Demantoid")
  jb.kv_str!("quote", "Ruby + \"Rust\"")
  jb.kv_i64!("year", 2026)
  jb.kv_bool!("zero_gc", true)
  jb.kv_null!("gc")
  built_json = jb.finish_object!
  puts "  JSON construido: #{built_json}"
  assert json.valid?(built_json)
  assert json.get_str(built_json, "quote").unwrap == "Ruby + \"Rust\""
  assert json.get_i64(built_json, "year").unwrap == 2026
  assert json.get_bool(built_json, "zero_gc").unwrap

  # === 3. URL & Query Strings ===
  puts "=== STD.NET.URL — PARSEO ZERO-COPY Y PERCENT-ENCODING ==="

  u = "https://api.demantoid.dev:8443/v1/search?q=ruby+rust&page=2#top"
  qs = url.query(u)
  puts "  scheme:   #{url.scheme(u)}"
  puts "  host:     #{url.host(u)}"
  puts "  path:     #{url.path(u)}"
  puts "  query q:  #{url.query_get(qs, "q").unwrap}"
  puts "  fragment: #{url.fragment(u)}"

  assert url.scheme(u) == "https"
  assert url.host(u) == "api.demantoid.dev:8443"
  assert url.path(u) == "/v1/search"
  assert url.query_get(qs, "page").unwrap == "2"
  assert url.query_get(qs, "q").unwrap == "ruby rust"
  assert url.fragment(u) == "top"

  encoded = url.encode("hola mundo/100%")
  puts "  url.encode: #{encoded}"
  assert encoded == "hola%20mundo%2F100%25"
  assert url.decode(encoded).unwrap == "hola mundo/100%"

  0
end
