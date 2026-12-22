# Demantoid Standard Library — IO & Files (Ruby-style clean API)

module StdIo

pub def read_text(path: Str) -> String
  File.read(path)
end

pub def write_text(path: Str, content: Str) -> Bool
  File.write(path, content)
end

pub def append_text(path: Str, content: Str) -> Bool
  File.append(path, content)
end

pub def remove_file(path: Str) -> Bool
  File.remove(path)
end

pub def file_exists?(path: Str) -> Bool
  File.exists?(path)
end

pub def file_size(path: Str) -> Int64
  File.size(path)
end

pub def read_lines(path: Str) -> Array[String]
  out = Array[String].new
  content = File.read(path)
  len = content.size.to_int
  return out if len == 0

  pos = 0
  while pos < len
    rest = content.slice(pos, len)
    nl = rest.index_of('\n')
    raw_line = if nl < 0 then rest else rest.slice(0, nl) end
    out.push!(raw_line.strip_suffix("\r").to_string)
    break if nl < 0
    pos = pos + nl + 1
  end
  out
end

pub def write_lines(path: Str, lines: Array[String]) -> Bool
  n = lines.size.to_int
  return File.write(path, "") if n == 0

  total = 0
  i = 0
  while i < n
    total += lines[i].size.to_int + 1
    i += 1
  end

  buf = StringBuf.with_capacity(total.to_size)
  i = 0
  while i < n
    buf << lines[i]
    buf.push_byte!(10_u8)
    i += 1
  end
  File.write(path, buf.freeze)
end

pub def print_kv(label: Str, value: Str)
  puts "  #{label}: #{value}"
end

pub def warn_msg(msg: Str)
  eputs "[WARN] #{msg}"
end

pub def error_msg(msg: Str)
  eputs "[ERROR] #{msg}"
end

pub def print_divider(width: Int64)
  if width <= 0
    puts ""
    return
  end
  chunk = "----------------------------------------------------------------"
  rem = width
  while rem >= 64
    print chunk
    rem -= 64
  end
  if rem > 0
    print chunk.slice(0, rem)
  end
  puts ""
end
