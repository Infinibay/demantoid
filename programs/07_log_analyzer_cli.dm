# Programa 07: Utilidad práctica CLI — Escritura, Lectura y Análisis de Logs con std.io.fs y std.text.string
module LogAnalyzerCli
import std.text.string
import std.io.fs

def main -> Int64
  puts "=== ANALIZADOR DE LOGS (STD.IO.FS + STD.TEXT.STRING) ==="

  log_path = "/tmp/demantoid_sample.log"
  sample = "INFO:server_started\nWARN:high_latency\nERROR:db_timeout\nINFO:req_ok\nERROR:disk_full\n"

  _ = fs.write_string(log_path, sample).unwrap
  assert fs.exists?(log_path)

  content = fs.read_string(log_path).unwrap
  lines_n = string.count_char(content, '\n')
  puts "  Archivo:      #{log_path}"
  puts "  Bytes leidos: #{content.size}"
  puts "  Lineas:       #{lines_n}"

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
    level = string.before_char(line, ':')
    detail = string.after_char(line, ':')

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

  puts "--------------------------------------------"
  puts "  INFO:  #{infos}"
  puts "  WARN:  #{warns}"
  puts "  ERROR: #{errors}"

  _ = fs.remove_file(log_path)
  assert infos == 2
  assert warns == 1
  assert errors == 2
  0
end
