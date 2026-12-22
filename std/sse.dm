# Demantoid Standard Library — Server-Sent Events (WHATWG text/event-stream)

module StdSse

# ============================================================
# Verified SSE Retry Bound Predicate (Lean 4)
# ============================================================

pub verified total def sse_valid_retry_ms?(ms: Int64) -> res: Bool
  ensures res == (ms >= 0)

  ms >= 0
end

# ============================================================
# SseEvent Struct & Constructors
# ============================================================

pub struct SseEvent
  id: String
  event: String
  data: String
  retry_ms: Int64
end

impl SseEvent
  pub def message(data: Str) -> SseEvent
    SseEvent.new(id: "", event: "message", data: data.to_string, retry_ms: -1)
  end

  pub def named(event: Str, data: Str) -> SseEvent
    SseEvent.new(id: "", event: event.to_string, data: data.to_string, retry_ms: -1)
  end

  pub def full(id: Str, event: Str, data: Str, retry_ms: Int64) -> SseEvent
    SseEvent.new(id: id.to_string, event: event.to_string, data: data.to_string, retry_ms: retry_ms)
  end

  pub def format -> String
    sse_format(SseEvent.new(id: @id.to_string, event: @event.to_string, data: @data.to_string, retry_ms: @retry_ms))
  end
end

# ============================================================
# SSE Formatter & Stream Parser
# ============================================================

def sse_write_single_line!(mut buf: StringBuf, s: Str)
  len = s.size.to_int
  i = 0
  while i < len
    b = s.byte_at(i)
    if b != 10_u8 && b != 13_u8 && b != 0_u8
      buf.push_byte!(b)
    end
    i += 1
  end
end

# Serializa un `SseEvent` en formato estándar `text/event-stream` terminado en `\n\n`
pub def sse_format(ev: SseEvent) -> String
  buf = StringBuf.with_capacity(ev.data.size + ev.event.size + ev.id.size + 48_u64)
  if !ev.id.empty?
    buf << "id: "
    sse_write_single_line!(mut buf, ev.id.as_str)
    buf.push_byte!(10_u8)
  end
  if !ev.event.empty? && ev.event.as_str != "message"
    buf << "event: "
    sse_write_single_line!(mut buf, ev.event.as_str)
    buf.push_byte!(10_u8)
  end
  if sse_valid_retry_ms?(ev.retry_ms)
    buf << "retry: #{ev.retry_ms}\n"
  end

  d = ev.data.as_str
  dlen = d.size.to_int
  if dlen == 0
    buf << "data: \n"
  else
    pos = 0
    while pos <= dlen
      line_start = pos
      while pos < dlen && d.byte_at(pos) != 10_u8
        pos += 1
      end
      line_end = pos
      if line_end > line_start && d.byte_at(line_end - 1) == 13_u8
        line_end -= 1
      end
      buf << "data: "
      buf << d.slice(line_start, line_end)
      buf.push_byte!(10_u8)
      if pos >= dlen
        break
      end
      pos += 1
    end
  end
  buf.push_byte!(10_u8)
  buf.freeze
end

def sse_parse_nonneg_i64(s: Str) -> Int64
  len = s.size.to_int
  return -1 if len == 0 || len > 15
  acc = 0
  i = 0
  while i < len
    b = s.byte_at(i)
    return -1 if b < 48_u8 || b > 57_u8
    acc = acc * 10 + (b - 48_u8).to_i64
    i += 1
  end
  acc
end

# Parsea un flujo `text/event-stream` en un arreglo de eventos `SseEvent`
pub def sse_parse_stream(raw: Str) -> Array[SseEvent]
  out = Array[SseEvent].new
  len = raw.size.to_int
  pos = 0

  cur_id = ""
  cur_event = ""
  cur_retry = -1
  data_buf = StringBuf.with_capacity(64)
  has_data = false
  has_field = false

  while pos < len
    line_start = pos
    while pos < len && raw.byte_at(pos) != 10_u8 && raw.byte_at(pos) != 13_u8
      pos += 1
    end
    line = raw.slice(line_start, pos)
    if pos < len
      if raw.byte_at(pos) == 13_u8 && pos + 1 < len && raw.byte_at(pos + 1) == 10_u8
        pos += 2
      else
        pos += 1
      end
    end

    if line.empty?
      if has_data || has_field
        ev_name = if cur_event.empty? then "message" else cur_event.to_string end
        ev_data = data_buf.freeze
        out.push!(SseEvent.new(id: cur_id.to_string, event: ev_name, data: ev_data, retry_ms: cur_retry))
        data_buf = StringBuf.with_capacity(64)
        cur_event = ""
        cur_retry = -1
        has_data = false
        has_field = false
      end
      next
    end

    # Comentario SSE (`:...`)
    if line.byte_at(0) == 58_u8
      next
    end

    colon = line.index_of(':')
    field = if colon < 0 then line else line.slice(0, colon) end
    val = if colon < 0
      ""
    else
      v0 = line.slice(colon + 1, line.size)
      if !v0.empty? && v0.byte_at(0) == 32_u8
        v0.slice(1, v0.size)
      else
        v0
      end
    end

    if field == "data"
      if has_data
        data_buf.push_byte!(10_u8)
      end
      data_buf << val
      has_data = true
    elsif field == "event"
      cur_event = val.to_string
      has_field = true
    elsif field == "id"
      if val.index_of('\0') < 0
        cur_id = val.to_string
        has_field = true
      end
    elsif field == "retry"
      parsed = sse_parse_nonneg_i64(val)
      if sse_valid_retry_ms?(parsed)
        cur_retry = parsed
        has_field = true
      end
    end
  end

  # Flush trailing event if stream ended without final blank line but had data
  if has_data
    ev_name = if cur_event.empty? then "message" else cur_event.to_string end
    ev_data = data_buf.freeze
    out.push!(SseEvent.new(id: cur_id.to_string, event: ev_name, data: ev_data, retry_ms: cur_retry))
  end

  out
end
