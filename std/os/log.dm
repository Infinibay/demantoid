# Demantoid Standard Library — Structured & Leveled Logger (Text, JSON & Generic `Writer`)
# Uses `std.os.time` for ISO-8601 timestamps and `std.io.Writer` for pluggable sinks.

module StdOsLog

import std.prelude
import std.error
import std.io
import std.os.time

pub enum LogLevel = Debug | Info | Warn | Error

pub verified total def level_rank(lvl: LogLevel) -> res: Int64
  ensures res >= 0 && res <= 3

  match lvl
    when LogLevel::Debug then 0
    when LogLevel::Info then 1
    when LogLevel::Warn then 2
    when LogLevel::Error then 3
  end
end

pub verified total def level_enabled?(msg_level: LogLevel, min_level: LogLevel) -> res: Bool
  ensures res == (level_rank(msg_level) >= level_rank(min_level))

  level_rank(msg_level) >= level_rank(min_level)
end

pub total def level_name(lvl: LogLevel) -> StrView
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
def write_json_escaped!(mut buf: String, s: StrView)
  len = s.size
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

pub def field(k: StrView, v: StrView) -> LogField
  LogField.new(key: k.to_string, val: v.to_string)
end

def format_entry_impl(
    name: StrView,
    json_mode: Bool,
    include_ts: Bool,
    level: LogLevel,
    msg: StrView,
    fields: Array[LogField]
  ) -> String
  lvl_str = level_name(level)
  ts = if include_ts then DateTime.now_utc.to_iso8601 else "" end
  nf = fields.size.to_int
  if json_mode
    buf = String.with_capacity(name.size + msg.size + 64)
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
    buf
  else
    buf = String.with_capacity(name.size + msg.size + 48)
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
    buf
  end
end

pub struct Logger
  name: String
  min_level: LogLevel
  json_mode: Bool
  include_ts: Bool
end

impl Logger
  pub def new(name: StrView) -> Logger
    Logger.new(
      name: name.to_string,
      min_level: LogLevel::Info,
      json_mode: false,
      include_ts: true
    )
  end

  pub def with_level(name: StrView, level: LogLevel) -> Logger
    Logger.new(
      name: name.to_string,
      min_level: level,
      json_mode: false,
      include_ts: true
    )
  end

  pub def json(name: StrView, level: LogLevel) -> Logger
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

  pub def format_entry(level: LogLevel, msg: StrView) -> String
    empty = Array[LogField].new
    format_entry_impl(@name, @json_mode, @include_ts, level, msg, empty)
  end

  pub def format_fields(level: LogLevel, msg: StrView, fields: Array[LogField]) -> String
    format_entry_impl(@name, @json_mode, @include_ts, level, msg, fields)
  end

  def emit_console!(level: LogLevel, line: StrView)
    if level_rank(level) >= level_rank(LogLevel::Warn)
      eputs line
    else
      puts line
    end
  end

  pub def log!(level: LogLevel, msg: StrView)
    if should_emit?(level, @min_level)
      emit_console!(level, format_entry(level, msg))
    end
  end

  pub def log_fields!(level: LogLevel, msg: StrView, fields: Array[LogField])
    if should_emit?(level, @min_level)
      emit_console!(level, format_fields(level, msg, fields))
    end
  end

  pub def debug!(msg: StrView) = log!(LogLevel::Debug, msg)
  pub def info!(msg: StrView) = log!(LogLevel::Info, msg)
  pub def warn!(msg: StrView) = log!(LogLevel::Warn, msg)
  pub def error!(msg: StrView) = log!(LogLevel::Error, msg)
end

# Writes a formatted log entry (with trailing newline) to any `std.io.Writer` sink.
pub def write_entry![W: Writer](mut w: W, logger: Logger, level: LogLevel, msg: StrView) -> Result[Unit, IoError]
  return Ok(Unit) if !should_emit?(level, logger.min_level)
  line = logger.format_entry(level, msg)
  line.push_byte!(10_u8)
  try io.write_all!(mut w, line.as_bytes)
  Ok(Unit)
end

pub def write_entry_fields![W: Writer](
    mut w: W,
    logger: Logger,
    level: LogLevel,
    msg: StrView,
    fields: Array[LogField]
  ) -> Result[Unit, IoError]
  return Ok(Unit) if !should_emit?(level, logger.min_level)
  line = logger.format_fields(level, msg, fields)
  line.push_byte!(10_u8)
  try io.write_all!(mut w, line.as_bytes)
  Ok(Unit)
end

# ============================================================
# Ergonomic Module-Level Logging (respects `DM_LOG` & `DM_LOG_FORMAT`)
# ============================================================

# Short alias for `field(key, value)` to keep structured log calls concise.
pub def kv(key: StrView, value: StrView) -> LogField
  LogField.of(key, value)
end

def env_log_level -> LogLevel
  if !Env.has?("DM_LOG")
    return LogLevel::Info
  end
  raw = Env.get("DM_LOG")
  if raw == "debug" || raw == "DEBUG"
    LogLevel::Debug
  elsif raw == "warn" || raw == "WARN" || raw == "warning" || raw == "WARNING"
    LogLevel::Warn
  elsif raw == "error" || raw == "ERROR"
    LogLevel::Error
  else
    LogLevel::Info
  end
end

pub def default_logger -> Logger
  lvl = env_log_level
  is_json = Env.has?("DM_LOG_FORMAT") && (Env.get("DM_LOG_FORMAT") == "json" || Env.get("DM_LOG_FORMAT") == "JSON")
  if is_json
    Logger.json("app", lvl)
  else
    Logger.text("app", lvl)
  end
end

pub def debug!(msg: StrView)
  default_logger.debug!(msg)
end

pub def info!(msg: StrView)
  default_logger.info!(msg)
end

pub def warn!(msg: StrView)
  default_logger.warn!(msg)
end

pub def error!(msg: StrView)
  default_logger.error!(msg)
end

pub def debug_kv!(msg: StrView, fields: Array[LogField])
  default_logger.log_fields!(LogLevel::Debug, msg, fields)
end

pub def info_kv!(msg: StrView, fields: Array[LogField])
  default_logger.log_fields!(LogLevel::Info, msg, fields)
end

pub def warn_kv!(msg: StrView, fields: Array[LogField])
  default_logger.log_fields!(LogLevel::Warn, msg, fields)
end

pub def error_kv!(msg: StrView, fields: Array[LogField])
  default_logger.log_fields!(LogLevel::Error, msg, fields)
end
