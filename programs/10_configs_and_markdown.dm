# Programa 10: Configuración (.env / .ini / .toml / .yaml) y DOM Unificado (`std.data.value`)
module ConfigsAndUnifiedDom
import std.prelude
import std.col.array
import std.data.envfile
import std.data.toml
import std.data.yaml
import std.data.value
import std.data.json

def main -> Int64
  # === 1. .INI & .ENV (`std.data.envfile`) ===
  puts "=== STD.DATA.ENVFILE — ARCHIVOS .INI Y .ENV ==="

  ini_doc = "# Config principal\n[server]\nhost = \"0.0.0.0\" # bind local\nport = 8080\ntls = yes\n\n[database]\nurl = 'postgres://localhost/dm'\nmax_conns = 32\n"
  puts "  server.host:  #{envfile.ini_get(ini_doc, "server", "host").unwrap}"
  puts "  server.port:  #{envfile.ini_get_i64(ini_doc, "server", "port").unwrap}"
  puts "  server.tls?:  #{envfile.ini_get_bool?(ini_doc, "server", "tls")}"
  puts "  database.url: #{envfile.ini_get(ini_doc, "database", "url").unwrap}"

  assert envfile.ini_get(ini_doc, "server", "host").unwrap == "0.0.0.0"
  assert envfile.ini_get_i64(ini_doc, "server", "port").unwrap == 8080
  assert envfile.ini_get_bool?(ini_doc, "server", "tls")
  assert envfile.ini_get(ini_doc, "server", "missing").none?
  assert envfile.ini_get_i64(ini_doc, "database", "max_conns").unwrap == 32

  env_doc = "APP_ENV=production\nSECRET_KEY=\"super-secret\"\nWORKERS=8\nDEBUG=true\n"
  assert envfile.dotenv_get(env_doc, "APP_ENV").unwrap == "production"
  assert envfile.dotenv_get(env_doc, "SECRET_KEY").unwrap == "super-secret"
  assert envfile.dotenv_get_i64(env_doc, "WORKERS").unwrap == 8
  assert envfile.dotenv_get_bool?(env_doc, "DEBUG")
  env_map = envfile.dotenv_parse(env_doc).unwrap
  assert env_map.get("APP_ENV").unwrap == "production"

  ib = IniBuilder.new
  ib.comment!("Generado por Demantoid")
  ib.section!("cache")
  ib.set!("engine", "memory")
  ib.set_i64!("ttl", 600)
  built_ini = ib.build!
  assert envfile.ini_get(built_ini, "cache", "engine").unwrap == "memory"
  assert envfile.ini_get_i64(built_ini, "cache", "ttl").unwrap == 600

  # === 2. .TOML (`std.data.toml`) ===
  puts "=== STD.DATA.TOML — TABLAS, ENTEROS CON '_' Y ARRAYS ==="

  toml_doc = "title = \"Demantoid Project\"\n\n[package]\nname = \"demantoid\"\nedition = 2026\nverified = true\ntargets = [\"x86_64\", \"x86\", \"arm64\", \"arm32\"]\n\n[server.tls]\nport = 8_443 # puerto HTTPS\n"
  assert toml.has?(toml_doc, "", "title")
  assert toml.get_str(toml_doc, "", "title").unwrap == "Demantoid Project"
  assert toml.get_str(toml_doc, "package", "name").unwrap == "demantoid"
  assert toml.get_i64(toml_doc, "package", "edition").unwrap == 2026
  assert toml.get_bool(toml_doc, "package", "verified").unwrap
  assert toml.get_i64(toml_doc, "server.tls", "port").unwrap == 8443

  t_targets = toml.get_array(toml_doc, "package", "targets")
  puts "  TOML title:           #{toml.get_str(toml_doc, "", "title").unwrap}"
  puts "  TOML server.tls.port: #{toml.get_i64(toml_doc, "server.tls", "port").unwrap}"
  puts "  TOML targets:         #{array.join(t_targets, ", ")}"
  assert t_targets.size == 4
  assert t_targets[2] == "arm64"

  tb = TomlBuilder.new
  tb.set_str!("name", "app")
  tb.table!("compiler")
  tb.set_bool!("llvm", true)
  tb.set_i64!("opt_level", 3)
  built_toml = tb.build!
  assert toml.get_bool(built_toml, "compiler", "llvm").unwrap
  assert toml.get_i64(built_toml, "compiler", "opt_level").unwrap == 3

  # === 3. .YAML (`std.data.yaml`) ===
  puts "=== STD.DATA.YAML — SECCIONES ANIDADAS Y LISTAS ==="

  yaml_doc = "name: demantoid\nserver:\n  host: localhost\n  port: 3000\n  debug: true\ntargets:\n  - x86_64\n  - arm64\n  - arm32\n"
  assert yaml.get_str(yaml_doc, "", "name").unwrap == "demantoid"
  assert yaml.get_str(yaml_doc, "server", "host").unwrap == "localhost"
  assert yaml.get_i64(yaml_doc, "server", "port").unwrap == 3000
  assert yaml.get_bool(yaml_doc, "server", "debug").unwrap

  y_targets = yaml.get_list(yaml_doc, "targets")
  puts "  YAML server.host: #{yaml.get_str(yaml_doc, "server", "host").unwrap}"
  puts "  YAML targets:     #{array.join(y_targets, ", ")}"
  assert y_targets.size == 3
  assert y_targets[0] == "x86_64"

  # === 4. UNIFIED VALUE DOM (`std.data.value` — TOML / YAML -> ValueArena -> JSON) ===
  puts "=== STD.DATA.VALUE — DOM UNIFICADO TOML/YAML/JSON ==="

  t_dom = toml.parse(toml_doc).unwrap
  assert t_dom.kind(t_dom.root) == ValueKind::Object
  pkg_name_id = t_dom.path(t_dom.root, "package.name").unwrap
  pkg_ed_id = t_dom.path(t_dom.root, "package.edition").unwrap
  tls_port_id = t_dom.path(t_dom.root, "server.tls.port").unwrap
  assert t_dom.as_str(pkg_name_id).unwrap == "demantoid"
  assert t_dom.as_int(pkg_ed_id).unwrap == 2026
  assert t_dom.as_int(tls_port_id).unwrap == 8443

  y_dom = yaml.parse(yaml_doc).unwrap
  srv_host_id = y_dom.path(y_dom.root, "server.host").unwrap
  srv_port_id = y_dom.path(y_dom.root, "server.port").unwrap
  srv_dbg_id = y_dom.path(y_dom.root, "server.debug").unwrap
  assert y_dom.as_str(srv_host_id).unwrap == "localhost"
  assert y_dom.as_int(srv_port_id).unwrap == 3000
  assert y_dom.as_bool(srv_dbg_id).unwrap

  # Cross-format conversion through unified ValueArena!
  as_json = json.stringify(y_dom)
  puts "  YAML -> ValueArena -> JSON: #{as_json}"
  assert json.valid?(as_json)
  assert json.get_str(as_json, "name").unwrap == "demantoid"

  # Build a ValueArena programmatically and emit as JSON & YAML
  arena = ValueArena.new
  root = arena.add_object!
  arena.set_root!(root)
  arena.object_set!(root, "engine", arena.add_str!("demantoid"))
  arena.object_set!(root, "zero_gc", arena.add_bool!(true))
  arena.object_set!(root, "version", arena.add_int!(1))
  arr_id = arena.add_array!
  arena.array_push!(arr_id, arena.add_str!("llvm"))
  arena.array_push!(arr_id, arena.add_str!("verifier"))
  arena.object_set!(root, "stack", arr_id)

  built_json = json.stringify(arena)
  built_yaml = yaml.stringify(arena)
  puts "  ValueArena -> JSON: #{built_json}"
  assert json.valid?(built_json)
  assert json.get_str(built_json, "engine").unwrap == "demantoid"
  assert yaml.get_str(built_yaml, "", "engine").unwrap == "demantoid"

  0
end
