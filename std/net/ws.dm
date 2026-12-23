# Demantoid Standard Library — WebSockets (RFC 6455 Handshake, Framing & Generic Stream I/O)
# Architecture:
#   - Reuses `std.crypto.sha1` and `std.crypto.encoding.base64_encode` (zero duplicated SHA-1)
#   - Generic `write_frame![W: Writer]` and `read_frame![R: Reader]` work over `TcpStream` (`ws://`),
#     `TlsStream` (`wss://`), and `Cursor` seamlessly
#   - Unified `Result[T, IoError]` from `std.error`
#   - Non-trivial formally verified RFC 6455 frame header length kernel

module StdNetWs

import std.prelude
import std.error
import std.io
import std.crypto
import std.crypto.encoding

# ============================================================
# 1. RFC 6455 Opcodes & Status Codes
# ============================================================

pub const OP_CONT: UInt8 = 0_u8
pub const OP_TEXT: UInt8 = 1_u8
pub const OP_BINARY: UInt8 = 2_u8
pub const OP_CLOSE: UInt8 = 8_u8
pub const OP_PING: UInt8 = 9_u8
pub const OP_PONG: UInt8 = 10_u8

pub const CLOSE_NORMAL: UInt16 = 1000_u16
pub const CLOSE_GOING_AWAY: UInt16 = 1001_u16
pub const CLOSE_PROTOCOL_ERROR: UInt16 = 1002_u16

# ============================================================
# 2. Verified RFC 6455 Frame Header Length Kernel (Formally Verified)
# ============================================================

pub verified total def header_len(payload_len: Int64, masked: Bool) -> res: Int64
  requires payload_len >= 0 && payload_len <= 1000000000
  ensures  res >= 2 && res <= 14 && (masked ==> res >= 6) && (!masked ==> res <= 10)

  base = if payload_len < 126
    2
  elsif payload_len <= 65535
    4
  else
    10
  end
  if masked
    base + 4
  else
    base
  end
end

def valid_opcode?(op: Int64) -> Bool
  op == 0 || op == 1 || op == 2 || op == 8 || op == 9 || op == 10
end

def is_control_opcode?(op: Int64) -> Bool
  op >= 8 && op <= 15
end

# ============================================================
# 3. RFC 6455 Handshake Helpers (Reusing `std.crypto.sha1`)
# ============================================================

# Computes `Sec-WebSocket-Accept = Base64(SHA-1(client_key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))`.
pub def accept_key(client_key: Str) -> String
  combined = "#{client_key.trim}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
  digest = crypto.sha1(combined.as_bytes)
  arr = Array[UInt8].with_capacity(20_u64)
  i = 0
  while i < 20
    arr.push!(digest[i])
    i += 1
  end
  encoding.base64_encode(arr.as_bytes)
end

def sanitize_ws_hdr_val(s: Str, allow_space: Bool) -> String
  n = s.size.to_int
  sb = StringBuf.with_capacity(n.to_size)
  i = 0
  while i < n
    b = s.byte_at(i)
    ok = if allow_space
      b >= 32_u8 && b != 127_u8
    else
      b > 32_u8 && b != 127_u8
    end
    if ok
      sb.push_byte!(b)
    end
    i += 1
  end
  sb.freeze
end

pub def handshake_request(host: Str, path: Str, client_key: Str) -> String
  p_raw = if path.empty? then "/" else path end
  p_safe = sanitize_ws_hdr_val(p_raw, false)
  p = if p_safe.empty? then "/".to_string else p_safe end
  h = sanitize_ws_hdr_val(host, false)
  k = sanitize_ws_hdr_val(client_key, false)
  "GET #{p} HTTP/1.1\r\nHost: #{h}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: #{k}\r\nSec-WebSocket-Version: 13\r\n\r\n"
end

pub def handshake_response(client_key: Str) -> String
  acc = accept_key(client_key)
  "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: #{acc}\r\n\r\n"
end

# ============================================================
# 4. WsMaskKey, WsFrame & Frame Constructors
# ============================================================

pub struct WsMaskKey
  k0: UInt8
  k1: UInt8
  k2: UInt8
  k3: UInt8
end

impl WsMaskKey
  pub def none -> WsMaskKey
    WsMaskKey.new(k0: 0_u8, k1: 0_u8, k2: 0_u8, k3: 0_u8)
  end

  pub def byte_at(idx: Int64) -> UInt8
    m = idx & 3
    if m == 0
      @k0
    elsif m == 1
      @k1
    elsif m == 2
      @k2
    else
      @k3
    end
  end
end

pub struct WsFrame
  fin: Bool
  opcode: UInt8
  masked: Bool
  mask_key: WsMaskKey
  payload: Array[UInt8]
end

impl WsFrame
  pub def payload_str -> String
    n = @payload.size.to_int
    buf = StringBuf.with_capacity(n.to_size)
    i = 0
    while i < n
      buf.push_byte!(@payload[i])
      i += 1
    end
    buf.freeze
  end

  pub def close_code -> Int64
    return -1 if @opcode != OP_CLOSE || @payload.size.to_int < 2
    (@payload[0].to_i64 * 256) + @payload[1].to_i64
  end
end

def str_to_u8_array(s: Str) -> Array[UInt8]
  n = s.size.to_int
  arr = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    arr.push!(s.byte_at(i))
    i += 1
  end
  arr
end

pub def mask_key(k0: UInt8, k1: UInt8, k2: UInt8, k3: UInt8) -> WsMaskKey
  WsMaskKey.new(k0: k0, k1: k1, k2: k2, k3: k3)
end

pub def text_frame(text: Str, masked: Bool, mk: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: OP_TEXT, masked: masked, mask_key: mk, payload: str_to_u8_array(text))
end

pub def binary_frame(data: Array[UInt8], masked: Bool, mk: WsMaskKey) -> WsFrame
  n = data.size.to_int
  copy = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    copy.push!(data[i])
    i += 1
  end
  WsFrame.new(fin: true, opcode: OP_BINARY, masked: masked, mask_key: mk, payload: take copy)
end

pub def ping_frame(data: Str, masked: Bool, mk: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: OP_PING, masked: masked, mask_key: mk, payload: str_to_u8_array(data))
end

pub def pong_frame(data: Str, masked: Bool, mk: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: OP_PONG, masked: masked, mask_key: mk, payload: str_to_u8_array(data))
end

pub def close_frame(code: UInt16, reason: Str, masked: Bool, mk: WsMaskKey) -> WsFrame
  rlen = reason.size.to_int
  arr = Array[UInt8].with_capacity((2 + rlen).to_size)
  c = code.to_i64
  arr.push!(((c >> 8) & 255).to_u8)
  arr.push!((c & 255).to_u8)
  i = 0
  while i < rlen
    arr.push!(reason.byte_at(i))
    i += 1
  end
  WsFrame.new(fin: true, opcode: OP_CLOSE, masked: masked, mask_key: mk, payload: take arr)
end

# ============================================================
# 5. RFC 6455 Wire Frame Encoder & Decoder
# ============================================================

pub def encode_frame(frame: WsFrame) -> Result[Array[UInt8], IoError]
  op = frame.opcode.to_i64
  if !valid_opcode?(op)
    return Err(IoError.invalid("WS invalid opcode: #{op}"))
  end
  plen = frame.payload.size.to_int
  if is_control_opcode?(op) && plen > 125
    return Err(IoError.invalid("WS control frame payload exceeds 125 bytes"))
  end
  if is_control_opcode?(op) && !frame.fin
    return Err(IoError.invalid("WS control frame must not be fragmented (FIN=1 required)"))
  end

  hlen = header_len(plen, frame.masked)
  out = Array[UInt8].with_capacity((hlen + plen).to_size)

  b0: UInt8 = (if frame.fin then 0x80_u8 else 0_u8 end) | (frame.opcode & 0x0F_u8)
  out.push!(b0)

  mask_bit: UInt8 = if frame.masked then 0x80_u8 else 0_u8 end
  if plen < 126
    out.push!(mask_bit | plen.to_u8)
  elsif plen <= 65535
    out.push!(mask_bit | 126_u8)
    out.push!(((plen >> 8) & 255).to_u8)
    out.push!((plen & 255).to_u8)
  else
    out.push!(mask_bit | 127_u8)
    u64len = plen.to_u64
    out.push!(((u64len >> 56_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 48_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 40_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 32_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 24_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 16_u64) & 255_u64).to_u8)
    out.push!(((u64len >> 8_u64) & 255_u64).to_u8)
    out.push!((u64len & 255_u64).to_u8)
  end

  if frame.masked
    out.push!(frame.mask_key.k0)
    out.push!(frame.mask_key.k1)
    out.push!(frame.mask_key.k2)
    out.push!(frame.mask_key.k3)
    i = 0
    while i < plen
      out.push!(frame.payload[i] ^ frame.mask_key.byte_at(i))
      i += 1
    end
  else
    i = 0
    while i < plen
      out.push!(frame.payload[i])
      i += 1
    end
  end

  Ok(out)
end

pub def decode_frame(buf: Array[UInt8], offset: Int64) -> Result[(WsFrame, Int64), IoError]
  total = buf.size.to_int
  if offset < 0 || total < 2 || offset > total - 2
    return Err(IoError.unexpected_eof("WS frame truncated (need at least 2 bytes)"))
  end
  b0 = buf[offset]
  b1 = buf[offset + 1]

  if (b0 & 0x70_u8) != 0_u8
    return Err(IoError.invalid("WS non-zero RSV bits without negotiated extension"))
  end
  fin = (b0 & 0x80_u8) != 0_u8
  opcode = b0 & 0x0F_u8
  op_i = opcode.to_i64
  if !valid_opcode?(op_i)
    return Err(IoError.invalid("WS unknown opcode: #{op_i}"))
  end
  if is_control_opcode?(op_i) && !fin
    return Err(IoError.invalid("WS fragmented control frame rejected"))
  end

  masked = (b1 & 0x80_u8) != 0_u8
  len7 = (b1 & 0x7F_u8).to_i64
  pos = offset + 2
  plen = len7

  if len7 == 126
    if total - pos < 2
      return Err(IoError.unexpected_eof("WS truncated 16-bit payload length"))
    end
    plen = (buf[pos].to_i64 * 256) + buf[pos + 1].to_i64
    if plen < 126
      return Err(IoError.invalid("WS non-canonical 16-bit payload length"))
    end
    pos += 2
  elsif len7 == 127
    if total - pos < 8
      return Err(IoError.unexpected_eof("WS truncated 64-bit payload length"))
    end
    if (buf[pos] & 0x80_u8) != 0_u8
      return Err(IoError.invalid("WS 64-bit payload length has MSB set"))
    end
    plen = (buf[pos].to_i64 << 56) | (buf[pos + 1].to_i64 << 48) | (buf[pos + 2].to_i64 << 40) |
      (buf[pos + 3].to_i64 << 32) | (buf[pos + 4].to_i64 << 24) | (buf[pos + 5].to_i64 << 16) |
      (buf[pos + 6].to_i64 << 8) | buf[pos + 7].to_i64
    if plen <= 65535
      return Err(IoError.invalid("WS non-canonical 64-bit payload length"))
    end
    pos += 8
  end

  if is_control_opcode?(op_i) && plen > 125
    return Err(IoError.invalid("WS control frame payload exceeds 125 bytes"))
  end

  mk = WsMaskKey.none
  if masked
    if total - pos < 4
      return Err(IoError.unexpected_eof("WS truncated masking key"))
    end
    mk = WsMaskKey.new(k0: buf[pos], k1: buf[pos + 1], k2: buf[pos + 2], k3: buf[pos + 3])
    pos += 4
  end

  if plen < 0 || plen > total - pos
    return Err(IoError.unexpected_eof("WS frame payload truncated (need #{plen} bytes)"))
  end

  payload = Array[UInt8].with_capacity(plen.to_size)
  i = 0
  if masked
    while i < plen
      payload.push!(buf[pos + i] ^ mk.byte_at(i))
      i += 1
    end
  else
    while i < plen
      payload.push!(buf[pos + i])
      i += 1
    end
  end

  frame = WsFrame.new(fin: fin, opcode: opcode, masked: masked, mask_key: mk, payload: take payload)
  Ok((take frame, pos + plen))
end

# ============================================================
# 6. Generic Stream Framing (`TcpStream` ws://, `TlsStream` wss://, `Cursor`)
# ============================================================

pub def write_frame![W: Writer](mut w: W, frame: WsFrame) -> Result[Unit, IoError]
  wire = try encode_frame(frame)
  try io.write_all!(mut w, wire.as_bytes)
  try w.flush!
  Ok(Unit)
end

pub def read_frame![R: Reader](mut r: R) -> Result[WsFrame, IoError]
  hdr = try io.read_exact!(mut r, 2)
  b0 = hdr[0]
  b1 = hdr[1]

  if (b0 & 0x70_u8) != 0_u8
    return Err(IoError.invalid("WS non-zero RSV bits without negotiated extension"))
  end
  fin = (b0 & 0x80_u8) != 0_u8
  opcode = b0 & 0x0F_u8
  op_i = opcode.to_i64
  if !valid_opcode?(op_i)
    return Err(IoError.invalid("WS unknown opcode: #{op_i}"))
  end
  if is_control_opcode?(op_i) && !fin
    return Err(IoError.invalid("WS fragmented control frame rejected"))
  end

  masked = (b1 & 0x80_u8) != 0_u8
  len7 = (b1 & 0x7F_u8).to_i64
  plen = len7

  if len7 == 126
    ext = try io.read_exact!(mut r, 2)
    plen = (ext[0].to_i64 * 256) + ext[1].to_i64
    if plen < 126
      return Err(IoError.invalid("WS non-canonical 16-bit payload length"))
    end
  elsif len7 == 127
    ext = try io.read_exact!(mut r, 8)
    if (ext[0] & 0x80_u8) != 0_u8
      return Err(IoError.invalid("WS 64-bit payload length has MSB set"))
    end
    plen = (ext[0].to_i64 << 56) | (ext[1].to_i64 << 48) | (ext[2].to_i64 << 40) |
      (ext[3].to_i64 << 32) | (ext[4].to_i64 << 24) | (ext[5].to_i64 << 16) |
      (ext[6].to_i64 << 8) | ext[7].to_i64
    if plen <= 65535
      return Err(IoError.invalid("WS non-canonical 64-bit payload length"))
    end
  end

  if is_control_opcode?(op_i) && plen > 125
    return Err(IoError.invalid("WS control frame payload exceeds 125 bytes"))
  end
  if plen > 67108864
    return Err(IoError.invalid("WS frame payload exceeds 64 MiB limit"))
  end

  mk = WsMaskKey.none
  if masked
    mbytes = try io.read_exact!(mut r, 4)
    mk = WsMaskKey.new(k0: mbytes[0], k1: mbytes[1], k2: mbytes[2], k3: mbytes[3])
  end

  payload = try io.read_exact!(mut r, plen)
  if masked
    i = 0
    while i < plen
      payload[i] = payload[i] ^ mk.byte_at(i)
      i += 1
    end
  end

  Ok(WsFrame.new(fin: fin, opcode: opcode, masked: masked, mask_key: mk, payload: take payload))
end
