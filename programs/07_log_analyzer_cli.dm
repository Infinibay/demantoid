# Programa 07: Utilidad práctica CLI — Escritura, Lectura y Análisis de Logs con std.io y std.string
module LogAnalyzerCli
import std.string
import std.io

def main -> Int64
  puts section_banner("ANALIZADOR DE LOGS (STD.IO + STD.STRING)")

  log_path = "/tmp/demantoid_sample.log"
  sample = "INFO:server_started\nWARN:high_latency\nERROR:db_timeout\nINFO:req_ok\nERROR:disk_full\n"

  ok = write_text(log_path, sample)
  assert ok
  assert file_exists?(log_path)

  content = read_text(log_path)
  lines_n = count_char(content, '\n')
  print_kv("Archivo", log_path)
  print_kv("Bytes leidos", "#{content.size}")
  print_kv("Lineas", "#{lines_n}")

  # Procesamiento zero-copy recorriendo offsets sobre `content` (Str)
  errors = 0
  warns  = 0
  infos  = 0
  pos = 0
  len = content.size.to_int

  while pos < len
    rest = content.slice(pos, len)
    nl = rest.index_of('\n')
    line = if nl < 0 then rest else rest.slice(0, nl) end
    level = before_char(line, ':')
    detail = after_char(line, ':')

    if level == "ERROR"
      errors += 1
      puts "  [!] ERROR detectado -> #{detail}"
    elsif level == "WARN"
      warns += 1
    elsif level == "INFO"
      infos += 1
    end

    if nl < 0
      break
    end
    pos = pos + nl + 1
  end

  print_divider(44)
  print_kv("INFO", "#{infos}")
  print_kv("WARN", "#{warns}")
  print_kv("ERROR", "#{errors}")

  assert infos == 2
  assert warns == 1
  assert errors == 2
  0
end
