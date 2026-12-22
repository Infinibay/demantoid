# Demantoid Standard Library — Structured & Leveled Logger (Text & JSON modes + Lean 4 Verified Filter)

module StdLog

pub enum LogLevel = Debug | Info | Warn | Error

pub verified total def log_should_emit?(msg_level: Int64, min_level: Int64) -> res: Bool
  ensures res == (msg_level >= min_level)

  msg_level >= min_level
end

pub def log_level_code(lvl: LogLevel) -> Int64
  if lvl == LogLevel::Debug
    0
  elsif lvl == LogLevel::Info
    1
  elsif lvl == LogLevel::Warn
    2
  else
    3
  end
end

pub def log_level_name(level: Int64) -> Str
  if level <= 0
    "DEBUG"
  elsif level == 1
    "INFO"
  elsif level == 2
    "WARN"
  else
    "ERROR"
  end
end

def log_write_json_escaped!(mut buf: StringBuf, s: Str)
  len = s.size.to_int
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 34_u8
      buf << "\\\""
    elsif b == 92_u8
      buf << "\\\\"
    elsif b == 10_u8
      buf << "\\n"
    elsif b == 13_u8
      buf << "\\r"
    elsif b == 9_u8
      buf << "\\t"
    else
      buf.push_byte!(b)
    end
    i += 1
  end
end

def log_format_line_impl(name: Str, json_mode: Bool, level: Int64, msg: Str) -> String
  lvl_str = log_level_name(level)
  if json_mode
    buf = StringBuf.with_capacity(name.size + msg.size + 48)
    buf << "{\"level\":\"#{lvl_str}\",\"logger\":\""
    log_write_json_escaped!(mut buf, name)
    buf << "\",\"msg\":\""
    log_write_json_escaped!(mut buf, msg)
    buf << "\"}"
    buf.freeze
  else
    buf = StringBuf.with_capacity(name.size + msg.size + 16)
    buf << "[#{lvl_str}] [#{name}] #{msg}"
    buf.freeze
  end
end

def log_format_kv_impl(name: Str, json_mode: Bool, level: Int64, msg: Str, k: Str, v: Str) -> String
  lvl_str = log_level_name(level)
  if json_mode
    buf = StringBuf.with_capacity(name.size + msg.size + k.size + v.size + 56)
    buf << "{\"level\":\"#{lvl_str}\",\"logger\":\""
    log_write_json_escaped!(mut buf, name)
    buf << "\",\"msg\":\""
    log_write_json_escaped!(mut buf, msg)
    buf << "\",\""
    log_write_json_escaped!(mut buf, k)
    buf << "\":\""
    log_write_json_escaped!(mut buf, v)
    buf << "\"}"
    buf.freeze
  else
    buf = StringBuf.with_capacity(name.size + msg.size + k.size + v.size + 24)
    buf << "[#{lvl_str}] [#{name}] #{msg} #{k}=#{v}"
    buf.freeze
  end
end

pub struct Logger
  name: String
  min_level: Int64
  json_mode: Bool
end

impl Logger
  pub def new(name: Str) -> Logger
    Logger.new(name: name.to_string, min_level: 1, json_mode: false)
  end

  pub def with_level(name: Str, level: Int64) -> Logger
    Logger.new(name: name.to_string, min_level: level, json_mode: false)
  end

  pub def json(name: Str, level: Int64) -> Logger
    Logger.new(name: name.to_string, min_level: level, json_mode: true)
  end

  pub def format_line(level: Int64, msg: Str) -> String
    log_format_line_impl(@name, @json_mode, level, msg)
  end

  pub def format_kv(level: Int64, msg: Str, k: Str, v: Str) -> String
    log_format_kv_impl(@name, @json_mode, level, msg, k, v)
  end

  pub def debug!(msg: Str)
    if log_should_emit?(0, @min_level)
      puts log_format_line_impl(@name, @json_mode, 0, msg)
    end
  end

  pub def info!(msg: Str)
    if log_should_emit?(1, @min_level)
      puts log_format_line_impl(@name, @json_mode, 1, msg)
    end
  end

  pub def warn!(msg: Str)
    if log_should_emit?(2, @min_level)
      eputs log_format_line_impl(@name, @json_mode, 2, msg)
    end
  end

  pub def error!(msg: Str)
    if log_should_emit?(3, @min_level)
      eputs log_format_line_impl(@name, @json_mode, 3, msg)
    end
  end
end
