# Demantoid Standard Library — WebSockets (RFC 6455 Framing, Masking, Handshake & Lean 4 Verified Bounds)

module StdWs

import std.encoding

# ============================================================
# RFC 6455 Opcodes & Status Codes
# ============================================================

pub const WS_OP_CONT: UInt8 = 0_u8
pub const WS_OP_TEXT: UInt8 = 1_u8
pub const WS_OP_BINARY: UInt8 = 2_u8
pub const WS_OP_CLOSE: UInt8 = 8_u8
pub const WS_OP_PING: UInt8 = 9_u8
pub const WS_OP_PONG: UInt8 = 10_u8

pub const WS_CLOSE_NORMAL: UInt16 = 1000_u16
pub const WS_CLOSE_GOING_AWAY: UInt16 = 1001_u16
pub const WS_CLOSE_PROTOCOL_ERROR: UInt16 = 1002_u16

# ============================================================
# Verified RFC 6455 Frame Header Bounds (Lean 4)
# ============================================================

pub verified total def ws_valid_opcode?(op: Int64) -> res: Bool
  ensures res == (op == 0 || op == 1 || op == 2 || op == 8 || op == 9 || op == 10)

  op == 0 || op == 1 || op == 2 || op == 8 || op == 9 || op == 10
end

pub verified total def ws_is_control_opcode?(op: Int64) -> res: Bool
  ensures res == (op >= 8 && op <= 15)

  op >= 8 && op <= 15
end

pub verified total def ws_control_payload_valid?(op: Int64, payload_len: Int64) -> res: Bool
  requires payload_len >= 0
  ensures  ((op >= 8 && op <= 15) ==> (res == (payload_len <= 125)))

  if op >= 8 && op <= 15
    payload_len <= 125
  else
    true
  end
end

pub verified total def ws_header_len(payload_len: Int64, masked: Bool) -> res: Int64
  requires payload_len >= 0 && payload_len <= 1000000000
  ensures  res >= 2 && res <= 14

  base = if payload_len < 126
    2
  else
    if payload_len <= 65535
      4
    else
      10
    end
  end
  if masked
    base + 4
  else
    base
  end
end

# ============================================================
# Internal SHA-1 (RFC 3174) — Strictly for RFC 6455 Sec-WebSocket-Accept
# ============================================================

def ws_rotl32(x: UInt32, n: UInt32) -> UInt32
  (x << n) | (x >> (32_u32 - n))
end

struct WsSha1Words
  w: FixedArray[UInt32, 80]
end

def ws_sha1_raw(data: Bytes) -> String
  h0: UInt32 = 0x67452301_u32
  h1: UInt32 = 0xEFCDAB89_u32
  h2: UInt32 = 0x98BADCFE_u32
  h3: UInt32 = 0x10325476_u32
  h4: UInt32 = 0xC3D2E1F0_u32

  orig_len = data.size.to_int
  bit_len: UInt64 = orig_len.to_u64 * 8_u64

  # Build padded message (multiple of 64 bytes)
  pad_rem = (orig_len + 9) % 64
  total_len = if pad_rem == 0 then orig_len + 9 else orig_len + 9 + (64 - pad_rem) end
  msg = Array[UInt8].with_capacity(total_len.to_size)
  i = 0
  while i < orig_len
    msg.push!(data.byte_at(i))
    i += 1
  end
  msg.push!(0x80_u8)
  while msg.size.to_int < total_len - 8
    msg.push!(0_u8)
  end
  msg.push!(((bit_len >> 56_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 48_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 40_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 32_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 24_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 16_u64) & 255_u64).to_u8)
  msg.push!(((bit_len >> 8_u64) & 255_u64).to_u8)
  msg.push!((bit_len & 255_u64).to_u8)

  sw = WsSha1Words.new
  off = 0
  while off < total_len
    j = 0
    while j < 16
      k = off + j * 4
      sw.w[j] = (msg[k].to_u32 << 24_u32) | (msg[k + 1].to_u32 << 16_u32) | (msg[k + 2].to_u32 << 8_u32) | msg[k + 3].to_u32
      j += 1
    end
    while j < 80
      sw.w[j] = ws_rotl32(sw.w[j - 3] ^ sw.w[j - 8] ^ sw.w[j - 14] ^ sw.w[j - 16], 1_u32)
      j += 1
    end

    a = h0
    b = h1
    c = h2
    d = h3
    e = h4

    t = 0
    while t < 80
      f: UInt32 = 0_u32
      kc: UInt32 = 0_u32
      if t < 20
        f = (b & c) | ((b ^ 0xFFFFFFFF_u32) & d)
        kc = 0x5A827999_u32
      elsif t < 40
        f = b ^ c ^ d
        kc = 0x6ED9EBA1_u32
      elsif t < 60
        f = (b & c) | (b & d) | (c & d)
        kc = 0x8F1BBCDC_u32
      else
        f = b ^ c ^ d
        kc = 0xCA62C1D6_u32
      end
      tmp = ws_rotl32(a, 5_u32) + f + e + kc + sw.w[t]
      e = d
      d = c
      c = ws_rotl32(b, 30_u32)
      b = a
      a = tmp
      t += 1
    end

    h0 = h0 + a
    h1 = h1 + b
    h2 = h2 + c
    h3 = h3 + d
    h4 = h4 + e
    off += 64
  end

  out = StringBuf.with_capacity(20)
  out.push_byte!(((h0 >> 24_u32) & 255_u32).to_u8)
  out.push_byte!(((h0 >> 16_u32) & 255_u32).to_u8)
  out.push_byte!(((h0 >> 8_u32) & 255_u32).to_u8)
  out.push_byte!((h0 & 255_u32).to_u8)
  out.push_byte!(((h1 >> 24_u32) & 255_u32).to_u8)
  out.push_byte!(((h1 >> 16_u32) & 255_u32).to_u8)
  out.push_byte!(((h1 >> 8_u32) & 255_u32).to_u8)
  out.push_byte!((h1 & 255_u32).to_u8)
  out.push_byte!(((h2 >> 24_u32) & 255_u32).to_u8)
  out.push_byte!(((h2 >> 16_u32) & 255_u32).to_u8)
  out.push_byte!(((h2 >> 8_u32) & 255_u32).to_u8)
  out.push_byte!((h2 & 255_u32).to_u8)
  out.push_byte!(((h3 >> 24_u32) & 255_u32).to_u8)
  out.push_byte!(((h3 >> 16_u32) & 255_u32).to_u8)
  out.push_byte!(((h3 >> 8_u32) & 255_u32).to_u8)
  out.push_byte!((h3 & 255_u32).to_u8)
  out.push_byte!(((h4 >> 24_u32) & 255_u32).to_u8)
  out.push_byte!(((h4 >> 16_u32) & 255_u32).to_u8)
  out.push_byte!(((h4 >> 8_u32) & 255_u32).to_u8)
  out.push_byte!((h4 & 255_u32).to_u8)
  out.freeze
end

# ============================================================
# RFC 6455 Handshake Helpers
# ============================================================

# Calcula `Sec-WebSocket-Accept = Base64(SHA-1(client_key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"))`
pub def ws_accept_key(client_key: Str) -> String
  combined = "#{client_key.trim}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
  digest = ws_sha1_raw(combined.bytes)
  base64_encode(digest.bytes)
end

pub def ws_handshake_request(host: Str, path: Str, client_key: Str) -> String
  p = if path.empty? then "/" else path end
  "GET #{p} HTTP/1.1\r\nHost: #{host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: #{client_key}\r\nSec-WebSocket-Version: 13\r\n\r\n"
end

pub def ws_handshake_response(client_key: Str) -> String
  acc = ws_accept_key(client_key)
  "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: #{acc}\r\n\r\n"
end

# ============================================================
# WsFrame & RFC 6455 Frame Encoder / Decoder
# ============================================================

pub struct WsMaskKey
  k0: UInt8
  k1: UInt8
  k2: UInt8
  k3: UInt8
end

impl WsMaskKey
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
    return -1 if @opcode != WS_OP_CLOSE || @payload.size.to_int < 2
    (@payload[0].to_i64 * 256) + @payload[1].to_i64
  end
end

def ws_str_to_u8_array(s: Str) -> Array[UInt8]
  n = s.size.to_int
  arr = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    arr.push!(s.byte_at(i))
    i += 1
  end
  arr
end

pub def ws_mask_key(k0: UInt8, k1: UInt8, k2: UInt8, k3: UInt8) -> WsMaskKey
  WsMaskKey.new(k0: k0, k1: k1, k2: k2, k3: k3)
end

pub def ws_text_frame(text: Str, masked: Bool, mask_key: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: WS_OP_TEXT, masked: masked, mask_key: mask_key, payload: ws_str_to_u8_array(text))
end

pub def ws_binary_frame(data: Array[UInt8], masked: Bool, mask_key: WsMaskKey) -> WsFrame
  n = data.size.to_int
  copy = Array[UInt8].with_capacity(n.to_size)
  i = 0
  while i < n
    copy.push!(data[i])
    i += 1
  end
  WsFrame.new(fin: true, opcode: WS_OP_BINARY, masked: masked, mask_key: mask_key, payload: copy)
end

pub def ws_ping_frame(data: Str, masked: Bool, mask_key: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: WS_OP_PING, masked: masked, mask_key: mask_key, payload: ws_str_to_u8_array(data))
end

pub def ws_pong_frame(data: Str, masked: Bool, mask_key: WsMaskKey) -> WsFrame
  WsFrame.new(fin: true, opcode: WS_OP_PONG, masked: masked, mask_key: mask_key, payload: ws_str_to_u8_array(data))
end

pub def ws_close_frame(code: UInt16, reason: Str, masked: Bool, mask_key: WsMaskKey) -> WsFrame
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
  WsFrame.new(fin: true, opcode: WS_OP_CLOSE, masked: masked, mask_key: mask_key, payload: arr)
end

# Codifica un `WsFrame` en bytes wire-format RFC 6455 (7/16/64-bit length + masking XOR)
pub def ws_encode_frame(frame: WsFrame) -> Result[Array[UInt8], String]
  op = frame.opcode.to_i64
  if !ws_valid_opcode?(op)
    return Err("WS invalid opcode: #{op}")
  end
  plen = frame.payload.size.to_int
  if !ws_control_payload_valid?(op, plen)
    return Err("WS control frame payload exceeds 125 bytes")
  end
  if ws_is_control_opcode?(op) && !frame.fin
    return Err("WS control frame must not be fragmented (FIN=1 required)")
  end

  hlen = ws_header_len(plen, frame.masked)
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

# Decodifica un frame RFC 6455 desde `buf[offset..]` y devuelve `(WsFrame, next_offset)` con payload desenmascarado
pub def ws_decode_frame(buf: Array[UInt8], offset: Int64) -> Result[(WsFrame, Int64), String]
  total = buf.size.to_int
  if offset < 0 || offset + 2 > total
    return Err("WS frame truncated (need at least 2 bytes)")
  end
  b0 = buf[offset]
  b1 = buf[offset + 1]

  if (b0 & 0x70_u8) != 0_u8
    return Err("WS non-zero RSV bits without negotiated extension")
  end
  fin = (b0 & 0x80_u8) != 0_u8
  opcode = b0 & 0x0F_u8
  op_i = opcode.to_i64
  if !ws_valid_opcode?(op_i)
    return Err("WS unknown opcode: #{op_i}")
  end
  if ws_is_control_opcode?(op_i) && !fin
    return Err("WS fragmented control frame rejected")
  end

  masked = (b1 & 0x80_u8) != 0_u8
  len7 = (b1 & 0x7F_u8).to_i64
  pos = offset + 2
  plen = len7

  if len7 == 126
    if pos + 2 > total
      return Err("WS truncated 16-bit payload length")
    end
    plen = (buf[pos].to_i64 * 256) + buf[pos + 1].to_i64
    pos += 2
  elsif len7 == 127
    if pos + 8 > total
      return Err("WS truncated 64-bit payload length")
    end
    if (buf[pos] & 0x80_u8) != 0_u8
      return Err("WS 64-bit payload length has MSB set")
    end
    plen = (buf[pos].to_i64 << 56) | (buf[pos + 1].to_i64 << 48) | (buf[pos + 2].to_i64 << 40) | (buf[pos + 3].to_i64 << 32) | (buf[pos + 4].to_i64 << 24) | (buf[pos + 5].to_i64 << 16) | (buf[pos + 6].to_i64 << 8) | buf[pos + 7].to_i64
    pos += 8
  end

  if !ws_control_payload_valid?(op_i, plen)
    return Err("WS control frame payload exceeds 125 bytes")
  end

  mk = WsMaskKey.new(k0: 0_u8, k1: 0_u8, k2: 0_u8, k3: 0_u8)
  if masked
    if pos + 4 > total
      return Err("WS truncated masking key")
    end
    mk = WsMaskKey.new(k0: buf[pos], k1: buf[pos + 1], k2: buf[pos + 2], k3: buf[pos + 3])
    pos += 4
  end

  if pos + plen > total
    return Err("WS frame payload truncated (need #{plen} bytes)")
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

  frame = WsFrame.new(fin: fin, opcode: opcode, masked: masked, mask_key: mk, payload: payload)
  Ok((frame, pos + plen))
end
