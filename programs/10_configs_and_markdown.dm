# Programa 10: Configuración (.conf / .env / .toml / .yaml) y Markdown (.md -> HTML)
module ConfigsAndMarkdown
import std.conf
import std.toml
import std.yaml
import std.md
import std.string
import std.array
import std.io

def main -> Int64
  # === 1. .CONF / .INI / .ENV ===
  puts section_banner("STD.CONF — ARCHIVOS .CONF / .INI Y .ENV")

  conf_doc = "# Config principal\n[server]\nhost = \"0.0.0.0\" # bind local\nport = 8080\ntls = yes\n\n[database]\nurl = 'postgres://localhost/dm'\nmax_conns = 32\n"
  print_kv("server.host", conf_get(conf_doc, "server", "host"))
  print_kv("server.port", "#{conf_get_i64(conf_doc, "server", "port", 80)}")
  print_kv("server.tls?", "#{conf_get_bool?(conf_doc, "server", "tls")}")
  print_kv("database.url", conf_get(conf_doc, "database", "url"))

  assert conf_get(conf_doc, "server", "host") == "0.0.0.0"
  assert conf_get_i64(conf_doc, "server", "port", 80) == 8080
  assert conf_get_bool?(conf_doc, "server", "tls")
  assert conf_get_or(conf_doc, "server", "missing", "default_val") == "default_val"
  assert conf_get_i64(conf_doc, "database", "max_conns", 1) == 32

  env_doc = "APP_ENV=production\nSECRET_KEY=\"super-secret\"\n"
  assert env_get(env_doc, "APP_ENV") == "production"
  assert env_get(env_doc, "SECRET_KEY") == "super-secret"

  cb = ConfBuilder.new
  cb.comment!("Generado por Demantoid")
  cb.section!("cache")
  cb.set!("engine", "memory")
  cb.set_i64!("ttl", 600)
  built_conf = cb.build!
  assert conf_get(built_conf, "cache", "engine") == "memory"
  assert conf_get_i64(built_conf, "cache", "ttl", 0) == 600

  # === 2. .TOML ===
  puts section_banner("STD.TOML — TABLAS, ENTEROS CON '_' Y ARRAYS")

  toml_doc = "title = \"Demantoid Project\"\n\n[package]\nname = \"demantoid\"\nedition = 2026\nverified = true\ntargets = [\"x86_64\", \"x86\", \"arm64\", \"arm32\"]\n\n[server.tls]\nport = 8_443 # puerto HTTPS\n"
  assert toml_has?(toml_doc, "", "title")
  assert toml_get_str(toml_doc, "", "title") == "Demantoid Project"
  assert toml_get_str(toml_doc, "package", "name") == "demantoid"
  assert toml_get_i64(toml_doc, "package", "edition", 0) == 2026
  assert toml_get_bool?(toml_doc, "package", "verified")
  assert toml_get_i64(toml_doc, "server.tls", "port", 0) == 8443

  t_targets = toml_get_array(toml_doc, "package", "targets")
  print_kv("TOML title", toml_get_str(toml_doc, "", "title"))
  print_kv("TOML server.tls.port", "#{toml_get_i64(toml_doc, "server.tls", "port", 0)}")
  print_kv("TOML targets", join_strings(t_targets, ", "))
  assert t_targets.size == 4
  assert t_targets[2] == "arm64"

  tb = TomlBuilder.new
  tb.set_str!("name", "app")
  tb.table!("compiler")
  tb.set_bool!("llvm", true)
  tb.set_i64!("opt_level", 3)
  built_toml = tb.build!
  assert toml_get_bool?(built_toml, "compiler", "llvm")
  assert toml_get_i64(built_toml, "compiler", "opt_level", 0) == 3

  # === 3. .YAML ===
  puts section_banner("STD.YAML — SECCIONES ANIDADAS Y LISTAS")

  yaml_doc = "name: demantoid\nserver:\n  host: localhost\n  port: 3000\n  debug: true\ntargets:\n  - x86_64\n  - arm64\n  - arm32\n"
  assert yaml_get(yaml_doc, "", "name") == "demantoid"
  assert yaml_get(yaml_doc, "server", "host") == "localhost"
  assert yaml_get_i64(yaml_doc, "server", "port", 0) == 3000
  assert yaml_get_bool?(yaml_doc, "server", "debug")

  y_targets = yaml_get_list(yaml_doc, "targets")
  print_kv("YAML server.host", yaml_get(yaml_doc, "server", "host"))
  print_kv("YAML targets", join_strings(y_targets, ", "))
  assert y_targets.size == 3
  assert y_targets[0] == "x86_64"

  # === 4. MARKDOWN (.md -> HTML) ===
  puts section_banner("STD.MD — MARKDOWN PARSER Y RENDERIZADO A HTML")

  mb = MdBuilder.new
  mb.h1!("Guía de Demantoid")
  mb.paragraph!("Simple como **Ruby**, rápido como *Rust* y verificado con `Lean 4`.")
  mb.h2!("Características")
  mb.bullet!("Compilado a [LLVM 23](https://llvm.org)")
  mb.bullet!("Cero GC y cero `<'a>`")
  mb.code_block!("ruby", "puts \"Hola Demantoid\"")
  md_doc = mb.build!

  title = md_extract_title(md_doc)
  headings = md_count_headings(md_doc)
  html = md_to_html(md_doc)

  print_kv("Título extraído", title)
  print_kv("Cantidad de headings", "#{headings}")
  puts "HTML renderizado:"
  puts html

  assert title == "Guía de Demantoid"
  assert headings == 2
  assert html.contains?("<h1>Guía de Demantoid</h1>")
  assert html.contains?("<strong>Ruby</strong>")
  assert html.contains?("<em>Rust</em>")
  assert html.contains?("<code>Lean 4</code>")
  assert html.contains?("<a href=\"https://llvm.org\">LLVM 23</a>")
  assert html.contains?("<ul>")
  assert html.contains?("<pre><code>")

  0
end
