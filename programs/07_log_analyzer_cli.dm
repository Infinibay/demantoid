# Program 07: Practical CLI Utility — Writing, Reading, and Analyzing Logs with std.io.fs and std.text.string
module LogAnalyzerCli
import std.text.string
import std.io.fs

def main -> Int64
  puts "=== LOG ANALYZER (STD.IO.FS + STD.TEXT.STRING) ==="

  log_path = "/tmp/demantoid_sample.log"
  sample = "INFO:server_started\nWARN:high_latency\nERROR:db_timeout\nINFO:req_ok\nERROR:disk_full\n"

  _ = fs.write_string(log_path, sample) or return 1
  assert fs.exists?(log_path)

  content = fs.read_string(log_path) or return 1
  lines_n = string.count_char(content, '\n')
  puts "  File:       #{log_path}"
  puts "  Bytes read: #{content.size}"
  puts "  Lines:      #{lines_n}"

  # Zero-copy processing walking offsets over `content` (StrView)
  errors = 0
  warns  = 0
  infos  = 0
  pos = 0
  len = content.size

  while pos < len
    rest = content.slice(pos, len)
    nl_opt = rest.find_char('\n')
    line = if nl = nl_opt then rest.slice(0, nl) else rest end
    level = string.before_char(line, ':')
    detail = string.after_char(line, ':')

    if level == "ERROR"
      errors += 1
      puts "  [!] ERROR detected -> #{detail}"
    elsif level == "WARN"
      warns += 1
    elsif level == "INFO"
      infos += 1
    end

    if nl = nl_opt
      pos = pos + nl + 1
    else
      break
    end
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
