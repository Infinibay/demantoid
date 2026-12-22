# Demantoid Standard Library — Structured & Leveled Logger (Text, JSON & Generic `Writer`)
# Uses `std.os.time` for ISO-8601 timestamps and `std.io.Writer` for pluggable sinks.

module StdOsLog

import std.prelude
import std.error
import std.io
import std.os.time

pub enum LogLevel = Debug | Info | Warn | Error

pub def level_rank(lvl: LogLevel) -> Int64
  match lvl
    when LogLevel::Debug then 0
    when LogLevel::Info then 1
    when LogLevel::Warn then 2
    when LogLevel::Error then 3
  end
end

pub def level_name(lvl: LogLevel) -> Str
  match lvl
    when LogLevel::Debug then "DEBUG"
    when LogLevel::Info then "INFO"
    when LogLevel::Warn then "WARN"
    when LogLevel::Error then "ERROR"
  end
end

pub def should_emit?(lvl: LogLevel, min_lvl: LogLevel) -> Bool
  level_rank(lvl) >= level_rank(min_lvl)
end

def hex_char(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

# RFC 8259 JSON string escaping (including all control bytes < 0x20 as \u00XX).
def write_json_escaped!(mut buf: StringBuf, s: Str)
  len = s.size.to_int
  i = 0
  while i < len
    b = s.byte_at(i)
    if b == 34_u8
      buf << "\\\""
    elsif b == 92_u8
      buf << "\\\\"
    elsif b == 8_u8
      buf << "\\b"
    elsif b == 12_u8
      buf << "\\f"
    elsif b == 10_u8
      buf << "\\n"
    elsif b == 13_u8
      buf << "\\r"
    elsif b == 9_u8
      buf << "\\t"
    elsif b < 32_u8
      buf << "\\u00"
      buf.push_byte!(hex_char((b >> 4_u8) & 15_u8))
      buf.push_byte!(hex_char(b & 15_u8))
    else
      buf.push_byte!(b)
    end
    i += 1
  end
end

pub struct LogField
  key: String
  val: String
end

pub def field(k: Str, v: Str) -> LogField
  LogField.new(key: k.to_string, val: v.to_string)
end

def format_entry_impl(
    name: Str,
    json_mode: Bool,
    include_ts: Bool,
    level: LogLevel,
    msg: Str,
    fields: Array[LogField]
  ) -> String
  lvl_str = level_name(level)
  ts = if include_ts then DateTime.now_utc.to_iso8601 else "".to_string end
  nf = fields.size.to_int
  if json_mode
    buf = StringBuf.with_capacity(name.size + msg.size + 64_u64)
    buf << "{"
    if !ts.empty?
      buf << "\"ts\":\""
      write_json_escaped!(mut buf, ts)
      buf << "\","
    end
    buf << "\"level\":\"#{lvl_str}\",\"logger\":\""
    write_json_escaped!(mut buf, name)
    buf << "\",\"msg\":\""
    write_json_escaped!(mut buf, msg)
    buf << "\""
    i = 0
    while i < nf
      buf << ",\""
      write_json_escaped!(mut buf, fields[i].key)
      buf << "\":\""
      write_json_escaped!(mut buf, fields[i].val)
      buf << "\""
      i += 1
    end
    buf << "}"
    buf.freeze
  else
    buf = StringBuf.with_capacity(name.size + msg.size + 48_u64)
    if !ts.empty?
      buf << ts
      buf.push_byte!(32_u8)
    end
    buf << "[#{lvl_str}] [#{name}] #{msg}"
    i = 0
    while i < nf
      buf << " #{fields[i].key}=#{fields[i].val}"
      i += 1
    end
    buf.freeze
  end
end

pub struct Logger
  name: String
  min_level: LogLevel
  json_mode: Bool
  include_ts: Bool
end

impl Logger
  pub def new(name: Str) -> Logger
    Logger.new(
      name: name.to_string,
      min_level: LogLevel::Info,
      json_mode: false,
      include_ts: true
    )
  end

  pub def with_level(name: Str, level: LogLevel) -> Logger
    Logger.new(
      name: name.to_string,
      min_level: level,
      json_mode: false,
      include_ts: true
    )
  end

  pub def json(name: Str, level: LogLevel) -> Logger
    Logger.new(
      name: name.to_string,
      min_level: level,
      json_mode: true,
      include_ts: true
    )
  end

  pub def with_timestamps(enabled: Bool) -> Logger
    Logger.new(
      name: @name.to_string,
      min_level: @min_level,
      json_mode: @json_mode,
      include_ts: enabled
    )
  end

  pub def with_json(enabled: Bool) -> Logger
    Logger.new(
      name: @name.to_string,
      min_level: @min_level,
      json_mode: enabled,
      include_ts: @include_ts
    )
  end

  pub def with_min_level(level: LogLevel) -> Logger
    Logger.new(
      name: @name.to_string,
      min_level: level,
      json_mode: @json_mode,
      include_ts: @include_ts
    )
  end

  pub def format_entry(level: LogLevel, msg: Str) -> String
    empty = Array[LogField].new
    format_entry_impl(@name, @json_mode, @include_ts, level, msg, empty)
  end

  pub def format_fields(level: LogLevel, msg: Str, fields: Array[LogField]) -> String
    format_entry_impl(@name, @json_mode, @include_ts, level, msg, fields)
  end

  def emit_console!(level: LogLevel, line: Str)
    if level_rank(level) >= level_rank(LogLevel::Warn)
      eputs line
    else
      puts line
    end
  end

  pub def log!(level: LogLevel, msg: Str)
    if should_emit?(level, @min_level)
      emit_console!(level, format_entry(level, msg))
    end
  end

  pub def log_fields!(level: LogLevel, msg: Str, fields: Array[LogField])
    if should_emit?(level, @min_level)
      emit_console!(level, format_fields(level, msg, fields))
    end
  end

  pub def debug!(msg: Str) = log!(LogLevel::Debug, msg)
  pub def info!(msg: Str) = log!(LogLevel::Info, msg)
  pub def warn!(msg: Str) = log!(LogLevel::Warn, msg)
  pub def error!(msg: Str) = log!(LogLevel::Error, msg)
end

# Writes a formatted log entry (with trailing newline) to any `std.io.Writer` sink.
pub def write_entry![W: Writer](mut w: W, logger: Logger, level: LogLevel, msg: Str) -> Result[Unit, IoError]
  return Ok(Unit) if !should_emit?(level, logger.min_level)
  line = logger.format_entry(level, msg)
  buf = StringBuf.with_capacity(line.size + 1_u64)
  buf << line
  buf.push_byte!(10_u8)
  out = buf.freeze
  try io.write_all!(mut w, out.as_bytes)
  Ok(Unit)
end

pub def write_entry_fields![W: Writer](
    mut w: W,
    logger: Logger,
    level: LogLevel,
    msg: Str,
    fields: Array[LogField]
  ) -> Result[Unit, IoError]
  return Ok(Unit) if !should_emit?(level, logger.min_level)
  line = logger.format_fields(level, msg, fields)
  buf = StringBuf.with_capacity(line.size + 1_u64)
  buf << line
  buf.push_byte!(10_u8)
  out = buf.freeze
  try io.write_all!(mut w, out.as_bytes)
  Ok(Unit)
end
