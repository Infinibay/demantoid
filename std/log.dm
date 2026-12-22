# Demantoid Standard Library — Structured & Leveled Logger (Text & JSON modes + Lean 4 Verified Filter)

module StdLog

import std.time

pub enum LogLevel = Trace | Debug | Info | Warn | Error | Fatal

pub verified total def log_should_emit?(msg_level: Int64, min_level: Int64) -> res: Bool
  ensures res == (msg_level >= min_level)

  msg_level >= min_level
end

pub def log_level_code(lvl: LogLevel) -> Int64
  if lvl == LogLevel::Trace
    -1
  elsif lvl == LogLevel::Debug
    0
  elsif lvl == LogLevel::Info
    1
  elsif lvl == LogLevel::Warn
    2
  elsif lvl == LogLevel::Error
    3
  else
    4
  end
end

pub def log_level_name(level: Int64) -> Str
  if level <= -1
    "TRACE"
  elsif level == 0
    "DEBUG"
  elsif level == 1
    "INFO"
  elsif level == 2
    "WARN"
  elsif level == 3
    "ERROR"
  else
    "FATAL"
  end
end

def log_hex_char(n: UInt8) -> UInt8
  if n < 10_u8 then 48_u8 + n else 87_u8 + n end
end

# Complete RFC 8259 JSON escaping including ALL control bytes < 0x20 as \u00XX
def log_write_json_escaped!(mut buf: StringBuf, s: Str)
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
      buf.push_byte!(log_hex_char((b >> 4_u8) & 15_u8))
      buf.push_byte!(log_hex_char(b & 15_u8))
    else
      buf.push_byte!(b)
    end
    i += 1
  end
end

pub def log_iso_timestamp -> String
  utc_format_iso8601(utc_from_unix(Clock.now_ms / 1000))
end

# ---------------------------------------------------------------------------
# Multi-KV Structured LogRecord (`log_kv_pair`, `LogRecord`)
# ---------------------------------------------------------------------------

pub struct LogKv
  key: String
  val: String
end

pub def log_kv_pair(k: Str, v: Str) -> LogKv
  LogKv.new(key: k.to_string, val: v.to_string)
end

pub struct LogRecord
  level: Int64
  logger: String
  msg: String
  timestamp: String
  fields: Array[LogKv]
end

impl LogRecord
  pub def create(level: Int64, logger: Str, msg: Str) -> LogRecord
    LogRecord.new(
      level: level,
      logger: logger.to_string,
      msg: msg.to_string,
      timestamp: log_iso_timestamp,
      fields: Array[LogKv].new
    )
  end

  pub def with_timestamp(level: Int64, logger: Str, msg: Str, ts: Str) -> LogRecord
    LogRecord.new(
      level: level,
      logger: logger.to_string,
      msg: msg.to_string,
      timestamp: ts.to_string,
      fields: Array[LogKv].new
    )
  end

  pub def field!(k: Str, v: Str)
    @fields.push!(log_kv_pair(k, v))
  end

  pub def format_text -> String
    lvl_str = log_level_name(@level)
    buf = StringBuf.with_capacity(96)
    if !@timestamp.empty?
      buf << "#{@timestamp} "
    end
    buf << "[#{lvl_str}] [#{@logger}] #{@msg}"
    n = @fields.size.to_int
    i = 0
    while i < n
      buf << " #{@fields[i].key}=#{@fields[i].val}"
      i += 1
    end
    buf.freeze
  end

  pub def format_json -> String
    lvl_str = log_level_name(@level)
    buf = StringBuf.with_capacity(128)
    buf << "{"
    if !@timestamp.empty?
      buf << "\"ts\":\""
      log_write_json_escaped!(mut buf, @timestamp)
      buf << "\","
    end
    buf << "\"level\":\"#{lvl_str}\",\"logger\":\""
    log_write_json_escaped!(mut buf, @logger)
    buf << "\",\"msg\":\""
    log_write_json_escaped!(mut buf, @msg)
    buf << "\""
    n = @fields.size.to_int
    i = 0
    while i < n
      buf << ",\""
      log_write_json_escaped!(mut buf, @fields[i].key)
      buf << "\":\""
      log_write_json_escaped!(mut buf, @fields[i].val)
      buf << "\""
      i += 1
    end
    buf << "}"
    buf.freeze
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
  file_path: String
  include_ts: Bool
end

impl Logger
  pub def new(name: Str) -> Logger
    Logger.new(name: name.to_string, min_level: 1, json_mode: false, file_path: "", include_ts: false)
  end

  pub def with_level(name: Str, level: Int64) -> Logger
    Logger.new(name: name.to_string, min_level: level, json_mode: false, file_path: "", include_ts: false)
  end

  pub def json(name: Str, level: Int64) -> Logger
    Logger.new(name: name.to_string, min_level: level, json_mode: true, file_path: "", include_ts: false)
  end

  pub def with_file(path: Str) -> Logger
    Logger.new(name: @name.to_string, min_level: @min_level, json_mode: @json_mode, file_path: path.to_string, include_ts: @include_ts)
  end

  pub def with_timestamps(enabled: Bool) -> Logger
    Logger.new(name: @name.to_string, min_level: @min_level, json_mode: @json_mode, file_path: @file_path.to_string, include_ts: enabled)
  end

  pub def format_line(level: Int64, msg: Str) -> String
    if @include_ts
      rec = LogRecord.create(level, @name, msg)
      if @json_mode then rec.format_json else rec.format_text end
    else
      log_format_line_impl(@name, @json_mode, level, msg)
    end
  end

  pub def format_kv(level: Int64, msg: Str, k: Str, v: Str) -> String
    log_format_kv_impl(@name, @json_mode, level, msg, k, v)
  end

  pub def format_record(rec: LogRecord) -> String
    if @json_mode then rec.format_json else rec.format_text end
  end

  def emit_str!(level: Int64, formatted: Str)
    if !@file_path.empty?
      line = StringBuf.with_capacity(formatted.size + 1)
      line << formatted
      line.push_byte!(10_u8)
      File.append(@file_path, line.freeze)
    elsif level >= 2
      eputs formatted
    else
      puts formatted
    end
  end

  pub def emit_record!(rec: LogRecord)
    if log_should_emit?(rec.level, @min_level)
      formatted = format_record(rec)
      emit_str!(rec.level, formatted)
    end
  end

  pub def trace!(msg: Str)
    if log_should_emit?(-1, @min_level)
      emit_str!(-1, format_line(-1, msg))
    end
  end

  pub def debug!(msg: Str)
    if log_should_emit?(0, @min_level)
      emit_str!(0, format_line(0, msg))
    end
  end

  pub def info!(msg: Str)
    if log_should_emit?(1, @min_level)
      emit_str!(1, format_line(1, msg))
    end
  end

  pub def warn!(msg: Str)
    if log_should_emit?(2, @min_level)
      emit_str!(2, format_line(2, msg))
    end
  end

  pub def error!(msg: Str)
    if log_should_emit?(3, @min_level)
      emit_str!(3, format_line(3, msg))
    end
  end

  pub def fatal!(msg: Str)
    if log_should_emit?(4, @min_level)
      emit_str!(4, format_line(4, msg))
    end
  end

  pub def info_kv!(msg: Str, fields: Array[LogKv])
    if log_should_emit?(1, @min_level)
      fcopy = Array[LogKv].with_capacity(fields.size.to_int)
      fi = 0
      fn_len = fields.size.to_int
      while fi < fn_len
        fcopy.push!(log_kv_pair(fields[fi].key, fields[fi].val))
        fi += 1
      end
      rec = LogRecord.new(
        level: 1,
        logger: @name.to_string,
        msg: msg.to_string,
        timestamp: if @include_ts then log_iso_timestamp else "" end,
        fields: take fcopy
      )
      emit_str!(1, format_record(rec))
    end
  end
end
