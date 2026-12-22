# Programa 09: Formatos de Datos — CSV (RFC 4180), JSON y URLs con la stdlib de Demantoid
module DataFormatsCsvJson
import std.csv
import std.json
import std.url
import std.string
import std.io

def main -> Int64
  # === 1. CSV ===
  puts section_banner("STD.CSV — PARSEO RFC 4180 Y GENERACION")

  csv_doc = "id,nombre,ciudad,notas\n1,Ana,\"Buenos Aires, AR\",\"Cliente \"\"VIP\"\"\"\n2,Luis,Madrid,Regular\n"
  rows = csv_rows(csv_doc)
  print_kv("Filas CSV", "#{rows.size}")
  assert rows.size == 3

  ciudad_ana = csv_get_by_header(csv_doc, 0, "ciudad")
  notas_ana  = csv_get_by_header(csv_doc, 0, "notas")
  nombre_luis = csv_get_by_header(csv_doc, 1, "nombre")
  print_kv("Ana -> ciudad", ciudad_ana)
  print_kv("Ana -> notas", notas_ana)
  print_kv("Luis -> nombre", nombre_luis)

  assert ciudad_ana == "Buenos Aires, AR"
  assert notas_ana == "Cliente \"VIP\""
  assert nombre_luis == "Luis"

  # Generar una fila CSV con escapado automático
  out_fields = Array[String].new
  out_fields.push!("3")
  out_fields.push!("Sofía, Jr.")
  out_fields.push!("Dice \"Hola\"")
  csv_line = csv_join_row(out_fields)
  print_kv("CSV generado", csv_line)
  assert csv_line == "3,\"Sofía, Jr.\",\"Dice \"\"Hola\"\"\""

  # === 2. JSON ===
  puts section_banner("STD.JSON — PARSEO, RUTAS ANIDADAS Y BUILDER")

  json_doc = "{\"app\":\"Demantoid\",\"version\":1,\"verified\":true,\"server\":{\"host\":\"127.0.0.1\",\"port\":8080},\"targets\":[\"x86_64\",\"arm64\",\"arm32\"]}"
  assert json_valid?(json_doc)
  assert !json_valid?("{\"roto\": ")
  assert json_has?(json_doc, "app")
  assert !json_has?(json_doc, "missing")

  app_name = json_get_str(json_doc, "app")
  ver = json_get_i64(json_doc, "version")
  is_ver = json_get_bool?(json_doc, "verified")
  port = json_path_raw(json_doc, "server.port").to_i64
  targets_raw = json_get_raw(json_doc, "targets")
  t_len = json_array_len(targets_raw)
  t1 = json_unescape(json_array_get(targets_raw, 1))

  print_kv("app", app_name)
  print_kv("version", "#{ver}")
  print_kv("verified?", "#{is_ver}")
  print_kv("server.port", "#{port}")
  print_kv("targets[1] de #{t_len}", t1)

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
  print_kv("JSON construido", built_json)
  assert json_valid?(built_json)
  assert json_get_str(built_json, "quote") == "Ruby + \"Rust\""
  assert json_get_i64(built_json, "year") == 2026
  assert json_get_bool?(built_json, "zero_gc")

  # === 3. URL & Query Strings ===
  puts section_banner("STD.URL — PARSEO ZERO-COPY Y PERCENT-ENCODING")

  u = "https://api.demantoid.dev:8443/v1/search?q=ruby+rust&page=2#top"
  qs = url_query(u)
  print_kv("scheme", url_scheme(u))
  print_kv("host", url_host(u))
  print_kv("path", url_path(u))
  print_kv("query q", url_decode(query_get(qs, "q")))
  print_kv("fragment", url_fragment(u))

  assert url_scheme(u) == "https"
  assert url_host(u) == "api.demantoid.dev:8443"
  assert url_path(u) == "/v1/search"
  assert query_get(qs, "page") == "2"
  assert url_decode(query_get(qs, "q")) == "ruby rust"
  assert url_fragment(u) == "top"

  encoded = url_encode("hola mundo/100%")
  print_kv("url_encode", encoded)
  assert encoded == "hola%20mundo%2F100%25"
  assert url_decode(encoded) == "hola mundo/100%"

  0
end
