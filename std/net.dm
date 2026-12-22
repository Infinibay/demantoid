# Demantoid Standard Library — Networking (IPv4/IPv6, SocketAddr, RAII TCP/UDP/Unix Sockets)
# Architecture:
#   - Unified `Result[T, IoError]` / `Result[T, ParseError]` from `std.error`
#   - `Ipv4Addr`, `Ipv6Addr` (full + `::` compression, RFC 5952 formatting), `IpAddr`, `SocketAddr`
#   - `TcpStream` and `UnixStream` implement `Reader`, `Writer` (`std.io`), and RAII `Drop`
#   - `TcpListener`, `UdpSocket`, and `UnixListener` implement deterministic RAII `Drop`
#   - Lean 4 verified non-trivial CIDR prefix mask kernels

module StdNet

import std.prelude
import std.error
import std.io

# ============================================================
# 1. Runtime C ABI Shims (Audited TCB Boundary)
# ============================================================

extern_spec("dm_rt")
  def net_rt_tcp_listen(host: Str, port: Int32, backlog: Int32) -> Int32 as "dm_net_tcp_listen"
  def net_rt_tcp_accept(listen_fd: Int32, mut out_ip: String, mut out_port: Int32) -> Int32 as "dm_net_tcp_accept"
  def net_rt_tcp_connect(host: Str, port: Int32, timeout_ms: Int32) -> Int32 as "dm_net_tcp_connect"
  def net_rt_tcp_local_port(fd: Int32) -> Int32 as "dm_net_tcp_local_port"
  def net_rt_set_nodelay(fd: Int32, on: Int32) -> Int32 as "dm_net_set_nodelay"
  def net_rt_set_timeouts(fd: Int32, read_ms: Int32, write_ms: Int32) -> Int32 as "dm_net_set_timeouts"
  def net_rt_shutdown(fd: Int32, how: Int32) -> Int32 as "dm_net_shutdown"
  def net_rt_udp_bind(host: Str, port: Int32) -> Int32 as "dm_net_udp_bind"
  def net_rt_udp_send_to(fd: Int32, buf: RawPtr, len: Int64, host: Str, port: Int32) -> Int64 as "dm_net_udp_send_to"
  def net_rt_udp_recv_from(fd: Int32, buf: RawPtr, cap: Int64, mut out_ip: String, mut out_port: Int32) -> Int64 as "dm_net_udp_recv_from"
  def net_rt_unix_listen(path: Str, backlog: Int32) -> Int32 as "dm_net_unix_listen"
  def net_rt_unix_connect(path: Str) -> Int32 as "dm_net_unix_connect"
  def net_rt_unix_accept(listen_fd: Int32) -> Int32 as "dm_net_unix_accept"
  def net_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
  def net_rt_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_read"
  def net_rt_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64 as "dm_fs_write"
end

# ============================================================
# 2. Verified CIDR Prefix Mask Kernels (Lean 4)
# ============================================================

pub def valid_port?(port: Int64) -> Bool
  port >= 0 && port <= 65535
end

pub def valid_cidr_prefix?(plen: Int64) -> Bool
  plen >= 0 && plen <= 32
end

pub verified total def cidr_octet_mask(bits: Int64) -> res: Int64
  requires bits >= 0 && bits <= 8
  ensures  res >= 0 && res <= 255
  ensures  (bits == 0 ==> res == 0)
  ensures  (bits == 8 ==> res == 255)

  if bits == 0
    0
  else
    if bits == 1
      128
    else
      if bits == 2
        192
      else
        if bits == 3
          224
        else
          if bits == 4
            240
          else
            if bits == 5
              248
            else
              if bits == 6
                252
              else
                if bits == 7
                  254
                else
                  255
                end
              end
            end
          end
        end
      end
    end
  end
end

pub verified total def cidr_prefix_mask(plen: Int64) -> res: Int64
  requires plen >= 0 && plen <= 32
  ensures  res >= 0 && res <= 4294967295
  ensures  (plen == 0 ==> res == 0)
  ensures  (plen == 32 ==> res == 4294967295)

  if plen == 0
    0
  else
    if plen == 1
      2147483648
    else
      if plen == 2
        3221225472
      else
        if plen == 3
          3758096384
        else
          if plen == 4
            4026531840
          else
            if plen == 5
              4160749568
            else
              if plen == 6
                4227858432
              else
                if plen == 7
                  4261412864
                else
                  if plen == 8
                    4278190080
                  else
                    if plen == 9
                      4286578688
                    else
                      if plen == 10
                        4290772992
                      else
                        if plen == 11
                          4292870144
                        else
                          if plen == 12
                            4293918720
                          else
                            if plen == 13
                              4294443008
                            else
                              if plen == 14
                                4294705152
                              else
                                if plen == 15
                                  4294836224
                                else
                                  if plen == 16
                                    4294901760
                                  else
                                    if plen == 17
                                      4294934528
                                    else
                                      if plen == 18
                                        4294950912
                                      else
                                        if plen == 19
                                          4294959104
                                        else
                                          if plen == 20
                                            4294963200
                                          else
                                            if plen == 21
                                              4294965248
                                            else
                                              if plen == 22
                                                4294966272
                                              else
                                                if plen == 23
                                                  4294966784
                                                else
                                                  if plen == 24
                                                    4294967040
                                                  else
                                                    if plen == 25
                                                      4294967168
                                                    else
                                                      if plen == 26
                                                        4294967232
                                                      else
                                                        if plen == 27
                                                          4294967264
                                                        else
                                                          if plen == 28
                                                            4294967280
                                                          else
                                                            if plen == 29
                                                              4294967288
                                                            else
                                                              if plen == 30
                                                                4294967292
                                                              else
                                                                if plen == 31
                                                                  4294967294
                                                                else
                                                                  4294967295
                                                                end
                                                              end
                                                            end
                                                          end
                                                        end
                                                      end
                                                    end
                                                  end
                                                end
                                              end
                                            end
                                          end
                                        end
                                      end
                                    end
                                  end
                                end
                              end
                            end
                          end
                        end
                      end
                    end
                  end
                end
              end
            end
          end
        end
      end
    end
  end
end

# ============================================================
# 3. Private Error & Formatting Helpers
# ============================================================

def io_err_i32(rc: Int32, ctx: Str) -> IoError
  IoError.from_errno_ctx(rc, ctx)
end

def io_err_i64(rc: Int64, ctx: Str) -> IoError
  code: Int32 = rc
  IoError.from_errno_ctx(code, ctx)
end

def format_peer_addr(ip: Str, port: Int64) -> String
  if ip.index_of(':') >= 0 && !ip.starts_with?("[")
    "[#{ip}]:#{port}"
  else
    "#{ip}:#{port}"
  end
end

def parse_octet(s: Str) -> Int64
  len = s.size.to_int
  return -1 if len == 0 || len > 3
  return -1 if len > 1 && s.byte_at(0) == 48_u8
  acc = 0
  i = 0
  while i < len
    ch = s.byte_at(i)
    return -1 if ch < 48_u8 || ch > 57_u8
    acc = acc * 10 + (ch - 48_u8).to_i64
    i += 1
  end
  if acc >= 0 && acc <= 255 then acc else -1 end
end

def parse_hex_u16(s: Str) -> Int64
  len = s.size.to_int
  return -1 if len == 0 || len > 4
  acc = 0
  i = 0
  while i < len
    b = s.byte_at(i)
    d = if b >= 48_u8 && b <= 57_u8
      (b - 48_u8).to_i64
    elsif b >= 65_u8 && b <= 70_u8
      (b - 55_u8).to_i64
    elsif b >= 97_u8 && b <= 102_u8
      (b - 87_u8).to_i64
    else
      -1
    end
    return -1 if d < 0
    acc = (acc * 16) + d
    i += 1
  end
  acc
end

def push_hex_u16!(mut sb: StringBuf, v: UInt16)
  n = v.to_i64
  if n == 0
    sb.push_byte!(48_u8)
    return
  end
  started = false
  shift = 12
  while shift >= 0
    nib = (n >> shift) & 15
    if nib != 0 || started
      started = true
      ch = if nib < 10 then (48 + nib).to_u8 else (87 + nib).to_u8 end
      sb.push_byte!(ch)
    end
    shift -= 4
  end
end

# ============================================================
# 4. Ipv4Addr, Ipv6Addr, IpAddr & SocketAddr
# ============================================================

pub struct Ipv4Addr
  a: UInt8
  b: UInt8
  c: UInt8
  d: UInt8
end

impl Equatable for Ipv4Addr
  pub def equals?(other: Self) -> Bool
    @a == other.a && @b == other.b && @c == other.c && @d == other.d
  end
end

impl Printable for Ipv4Addr
  pub def to_s -> String
    "#{@a.to_i64}.#{@b.to_i64}.#{@c.to_i64}.#{@d.to_i64}"
  end
end

impl Ipv4Addr
  pub def new(a: UInt8, b: UInt8, c: UInt8, d: UInt8) -> Ipv4Addr
    Ipv4Addr.new(a: a, b: b, c: c, d: d)
  end

  pub def of(a: UInt8, b: UInt8, c: UInt8, d: UInt8) -> Ipv4Addr
    Ipv4Addr.new(a: a, b: b, c: c, d: d)
  end

  pub def localhost -> Ipv4Addr
    Ipv4Addr.new(a: 127_u8, b: 0_u8, c: 0_u8, d: 1_u8)
  end

  pub def unspecified -> Ipv4Addr
    Ipv4Addr.new(a: 0_u8, b: 0_u8, c: 0_u8, d: 0_u8)
  end

  pub def parse(s: Str) -> Result[Ipv4Addr, ParseError]
    len = s.size.to_int
    return Err(ParseError.at(0, "empty IPv4 address")) if len == 0
    o0: UInt8 = 0_u8
    o1: UInt8 = 0_u8
    o2: UInt8 = 0_u8
    o3: UInt8 = 0_u8
    pos = 0
    idx = 0
    while idx < 4
      if pos >= len
        return Err(ParseError.at(pos, "invalid IPv4 address: too few octets"))
      end
      rest = s.slice(pos, len)
      dot = rest.index_of('.')
      v = -1
      if idx < 3
        if dot < 0
          return Err(ParseError.at(pos, "invalid IPv4 address: missing dot"))
        end
        seg = rest.slice(0, dot)
        v = parse_octet(seg)
        if v < 0
          return Err(ParseError.at(pos, "invalid IPv4 octet"))
        end
        pos = pos + dot + 1
      else
        if dot >= 0
          return Err(ParseError.at(pos + dot, "invalid IPv4 address: too many octets"))
        end
        v = parse_octet(rest)
        if v < 0
          return Err(ParseError.at(pos, "invalid IPv4 octet"))
        end
        pos = len
      end
      if idx == 0
        o0 = v.to_u8
      elsif idx == 1
        o1 = v.to_u8
      elsif idx == 2
        o2 = v.to_u8
      else
        o3 = v.to_u8
      end
      idx += 1
    end
    Ok(Ipv4Addr.new(a: o0, b: o1, c: o2, d: o3))
  end

  pub def to_u32 -> UInt32
    (@a.to_u32 << 24_u32) | (@b.to_u32 << 16_u32) | (@c.to_u32 << 8_u32) | @d.to_u32
  end

  pub def format -> String
    to_s
  end

  pub def is_loopback? -> Bool
    @a == 127_u8
  end

  pub def loopback? -> Bool
    @a == 127_u8
  end

  pub def is_private? -> Bool
    if @a == 10_u8
      true
    elsif @a == 172_u8 && @b >= 16_u8 && @b <= 31_u8
      true
    elsif @a == 192_u8 && @b == 168_u8
      true
    else
      false
    end
  end

  pub def private? -> Bool
    is_private?
  end

  pub def is_link_local? -> Bool
    @a == 169_u8 && @b == 254_u8
  end

  pub def is_unspecified? -> Bool
    @a == 0_u8 && @b == 0_u8 && @c == 0_u8 && @d == 0_u8
  end

  pub def is_broadcast? -> Bool
    @a == 255_u8 && @b == 255_u8 && @c == 255_u8 && @d == 255_u8
  end

  pub def in_cidr?(network: Ipv4Addr, prefix: Int64) -> Bool
    return false if !valid_cidr_prefix?(prefix)
    mask = cidr_prefix_mask(prefix).to_u32
    me = (@a.to_u32 << 24_u32) | (@b.to_u32 << 16_u32) | (@c.to_u32 << 8_u32) | @d.to_u32
    (me & mask) == (network.to_u32 & mask)
  end
end

pub struct Ipv6Addr
  segments: FixedArray[UInt16, 8]
end

impl Equatable for Ipv6Addr
  pub def equals?(other: Self) -> Bool
    i = 0
    while i < 8
      return false if @segments[i] != other.segments[i]
      i += 1
    end
    true
  end
end

impl Printable for Ipv6Addr
  pub def to_s -> String
    # RFC 5952: find longest run of >= 2 consecutive zero segments
    best_start = -1
    best_len = 0
    cur_start = -1
    cur_len = 0
    i = 0
    while i < 8
      if @segments[i] == 0_u16
        if cur_start < 0
          cur_start = i
          cur_len = 1
        else
          cur_len += 1
        end
        if cur_len > best_len
          best_start = cur_start
          best_len = cur_len
        end
      else
        cur_start = -1
        cur_len = 0
      end
      i += 1
    end
    if best_len < 2
      best_start = -1
      best_len = 0
    end

    sb = StringBuf.with_capacity(40)
    i = 0
    while i < 8
      if i == best_start
        sb << "::"
        i += best_len
        next
      end
      if i > 0 && i != best_start + best_len
        sb.push_byte!(58_u8)
      end
      push_hex_u16!(mut sb, @segments[i])
      i += 1
    end
    sb.freeze
  end
end

def parse_ipv6_groups(part: Str, mut out: Array[UInt16], base_off: Int64) -> Result[Unit, ParseError]
  len = part.size.to_int
  return Ok(Unit) if len == 0
  pos = 0
  while pos < len
    rest = part.slice(pos, len)
    colon = rest.index_of(':')
    seg = if colon < 0 then rest else rest.slice(0, colon) end
    if seg.empty?
      return Err(ParseError.at(base_off + pos, "invalid IPv6 address: empty group"))
    end
    # Allow IPv4-embedded trailing segment (e.g. ::ffff:192.0.2.128)
    if colon < 0 && seg.index_of('.') >= 0
      v4 = try Ipv4Addr.parse(seg)
      hi = ((v4.a.to_u16 << 8_u16) | v4.b.to_u16)
      lo = ((v4.c.to_u16 << 8_u16) | v4.d.to_u16)
      out.push!(hi)
      out.push!(lo)
      return Ok(Unit)
    end
    v = parse_hex_u16(seg)
    if v < 0
      return Err(ParseError.at(base_off + pos, "invalid IPv6 hex group"))
    end
    out.push!(v.to_u16)
    break if colon < 0
    if pos + colon + 1 == len
      return Err(ParseError.at(base_off + pos + colon, "invalid IPv6 address: trailing ':'"))
    end
    pos = pos + colon + 1
  end
  Ok(Unit)
end

impl Ipv6Addr
  pub def new(s0: UInt16, s1: UInt16, s2: UInt16, s3: UInt16, s4: UInt16, s5: UInt16, s6: UInt16, s7: UInt16) -> Ipv6Addr
    segs: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)
    segs[0] = s0
    segs[1] = s1
    segs[2] = s2
    segs[3] = s3
    segs[4] = s4
    segs[5] = s5
    segs[6] = s6
    segs[7] = s7
    Ipv6Addr.new(segments: segs)
  end

  pub def from_segments(segs: FixedArray[UInt16, 8]) -> Ipv6Addr
    Ipv6Addr.new(segments: segs)
  end

  pub def localhost -> Ipv6Addr
    segs: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)
    segs[7] = 1_u16
    Ipv6Addr.new(segments: segs)
  end

  pub def unspecified -> Ipv6Addr
    segs: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)
    Ipv6Addr.new(segments: segs)
  end

  pub def parse(s: Str) -> Result[Ipv6Addr, ParseError]
    len = s.size.to_int
    return Err(ParseError.at(0, "empty IPv6 address")) if len == 0
    segs: FixedArray[UInt16, 8] = FixedArray.filled(0_u16)

    dc = s.index_of_str("::")
    if dc >= 0
      # Reject more than one "::"
      after_dc = s.slice(dc + 2, len)
      if after_dc.index_of_str("::") >= 0
        return Err(ParseError.at(dc + 2, "invalid IPv6 address: multiple '::' compressions"))
      end
      left_part = s.slice(0, dc)
      right_part = after_dc
      # Reject leading/trailing single colon adjacent to :: (e.g. ":::1")
      if !left_part.empty? && left_part.byte_at(left_part.size.to_int - 1) == 58_u8
        return Err(ParseError.at(dc, "invalid IPv6 address: ':::'"))
      end
      if !right_part.empty? && right_part.byte_at(0) == 58_u8
        return Err(ParseError.at(dc + 2, "invalid IPv6 address: ':::'"))
      end

      left = Array[UInt16].new
      right = Array[UInt16].new
      try parse_ipv6_groups(left_part, mut left, 0)
      try parse_ipv6_groups(right_part, mut right, dc + 2)
      ln = left.size.to_int
      rn = right.size.to_int
      if ln + rn > 7
        return Err(ParseError.at(dc, "invalid IPv6 address: too many groups around '::'"))
      end
      i = 0
      while i < ln
        segs[i] = left[i]
        i += 1
      end
      start_r = 8 - rn
      j = 0
      while j < rn
        segs[start_r + j] = right[j]
        j += 1
      end
      return Ok(Ipv6Addr.new(segments: segs))
    end

    # No "::" compression: must have exact 8 groups (or 6 + IPv4 = 8)
    groups = Array[UInt16].new
    try parse_ipv6_groups(s, mut groups, 0)
    if groups.size.to_int != 8
      return Err(ParseError.at(0, "invalid IPv6 address: expected 8 groups without '::'"))
    end
    i = 0
    while i < 8
      segs[i] = groups[i]
      i += 1
    end
    Ok(Ipv6Addr.new(segments: segs))
  end

  pub def format -> String
    to_s
  end

  pub def is_loopback? -> Bool
    @segments[0] == 0_u16 && @segments[1] == 0_u16 && @segments[2] == 0_u16 && @segments[3] == 0_u16 &&
      @segments[4] == 0_u16 && @segments[5] == 0_u16 && @segments[6] == 0_u16 && @segments[7] == 1_u16
  end

  pub def is_unspecified? -> Bool
    @segments[0] == 0_u16 && @segments[1] == 0_u16 && @segments[2] == 0_u16 && @segments[3] == 0_u16 &&
      @segments[4] == 0_u16 && @segments[5] == 0_u16 && @segments[6] == 0_u16 && @segments[7] == 0_u16
  end

  pub def is_multicast? -> Bool
    (@segments[0] & 0xFF00_u16) == 0xFF00_u16
  end

  pub def is_link_local? -> Bool
    (@segments[0] & 0xFFC0_u16) == 0xFE80_u16
  end
end

pub enum IpAddr = V4(Ipv4Addr) | V6(Ipv6Addr)

pub def parse_ip(s: Str) -> Result[IpAddr, ParseError]
  if s.index_of(':') >= 0
    v6 = try Ipv6Addr.parse(s)
    Ok(IpAddr::V6(v6))
  else
    v4 = try Ipv4Addr.parse(s)
    Ok(IpAddr::V4(v4))
  end
end

pub def ip_equals?(a: IpAddr, b: IpAddr) -> Bool
  match a
    when IpAddr::V4(x) then
      match b
        when IpAddr::V4(y) then x.equals?(y)
        when IpAddr::V6(_) then false
      end
    when IpAddr::V6(x) then
      match b
        when IpAddr::V6(y) then x.equals?(y)
        when IpAddr::V4(_) then false
      end
  end
end

pub def ip_to_s(ip: IpAddr) -> String
  match ip
    when IpAddr::V4(a) then a.to_s
    when IpAddr::V6(a) then a.to_s
  end
end

pub def ip_is_v4?(ip: IpAddr) -> Bool
  match ip
    when IpAddr::V4(_) then true
    when IpAddr::V6(_) then false
  end
end

pub def ip_is_v6?(ip: IpAddr) -> Bool
  match ip
    when IpAddr::V6(_) then true
    when IpAddr::V4(_) then false
  end
end

pub def ip_is_loopback?(ip: IpAddr) -> Bool
  match ip
    when IpAddr::V4(a) then a.is_loopback?
    when IpAddr::V6(a) then a.is_loopback?
  end
end

pub struct SocketAddr
  host: String
  port: Int64
end

impl Equatable for SocketAddr
  pub def equals?(other: Self) -> Bool
    @host == other.host && @port == other.port
  end
end

impl Printable for SocketAddr
  pub def to_s -> String
    format_peer_addr(@host.as_str, @port)
  end
end

impl SocketAddr
  pub def of(host: Str, port: Int64) -> SocketAddr
    SocketAddr.new(host: host.to_string, port: port)
  end

  pub def parse(s: Str) -> Result[SocketAddr, ParseError]
    len = s.size.to_int
    return Err(ParseError.at(0, "empty socket address")) if len == 0
    host_s = ""
    port_s = ""
    if s.byte_at(0) == 91_u8
      rb = s.index_of(']')
      if rb < 0 || rb + 2 >= len || s.byte_at(rb + 1) != 58_u8
        return Err(ParseError.at(0, "invalid bracketed IPv6 socket address"))
      end
      inner = s.slice(1, rb)
      _v6 = try Ipv6Addr.parse(inner)
      host_s = inner.to_string
      port_s = s.slice(rb + 2, len).to_string
    else
      colon = s.rindex_of(':')
      if colon <= 0 || colon + 1 >= len
        return Err(ParseError.at(0, "invalid socket address: expected host:port"))
      end
      raw_h = s.slice(0, colon)
      if raw_h.index_of(':') >= 0
        return Err(ParseError.at(colon, "unbracketed IPv6 address requires [host]:port"))
      end
      host_s = raw_h.to_string
      port_s = s.slice(colon + 1, len).to_string
    end
    ps = port_s.as_str
    plen = ps.size.to_int
    if plen == 0 || plen > 5
      return Err(ParseError.at(len - plen, "invalid port in socket address"))
    end
    p = 0
    i = 0
    while i < plen
      b = ps.byte_at(i)
      if b < 48_u8 || b > 57_u8
        return Err(ParseError.at(len - plen + i, "non-numeric port in socket address"))
      end
      p = p * 10 + (b - 48_u8).to_i64
      i += 1
    end
    if !valid_port?(p)
      return Err(ParseError.at(len - plen, "port out of range 0..65535"))
    end
    Ok(SocketAddr.new(host: host_s, port: p))
  end

  pub def format -> String
    to_s
  end
end

# ============================================================
# 5. Shutdown Constants
# ============================================================

pub const SHUTDOWN_READ: Int64 = 0
pub const SHUTDOWN_WRITE: Int64 = 1
pub const SHUTDOWN_BOTH: Int64 = 2

# ============================================================
# 6. TcpStream (`Reader` + `Writer` + RAII `Drop`)
# ============================================================

pub struct TcpStream
  fd: Int32
end

impl Drop for TcpStream
  def drop!
    if @fd >= 0_i32
      trusted(reason: "TcpStream::drop! closes owned POSIX socket fd exactly once") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl Reader for TcpStream
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("tcp read on closed stream")) if @fd < 0_i32
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    buf.resize!(max_len.to_size)
    n = trusted(reason: "buf resized to max_len guarantees writable storage for dm_fs_read") do
      dm_rt.net_rt_read(@fd, buf.as_mut_ptr, max_len)
    end
    if n < 0
      buf.resize!(0_u64)
      return Err(io_err_i64(n, "tcp read"))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end
end

impl Writer for TcpStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("tcp write on closed stream")) if @fd < 0_i32
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for dm_fs_write") do
      dm_rt.net_rt_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(io_err_i64(n, "tcp write"))
    else
      Ok(n)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("tcp flush on closed stream")) if @fd < 0_i32
    Ok(Unit)
  end
end

impl TcpStream
  pub def connect(host: Str, port: Int64) -> Result[TcpStream, IoError]
    TcpStream.connect_timeout(host, port, 0)
  end

  pub def connect_timeout(host: Str, port: Int64, timeout_ms: Int64) -> Result[TcpStream, IoError]
    if !valid_port?(port) || port == 0
      return Err(IoError.invalid("tcp connect: invalid port #{port}"))
    end
    p32: Int32 = port
    t32: Int32 = timeout_ms
    fd = trusted(reason: "dm_net_tcp_connect opens a POSIX TCP socket and returns fd >= 0 or -errno") do
      dm_rt.net_rt_tcp_connect(host, p32, t32)
    end
    if fd < 0_i32
      return Err(io_err_i32(fd, "tcp connect #{host}:#{port}"))
    end
    Ok(TcpStream.new(fd: fd))
  end

  pub def from_fd(fd: Int32) -> TcpStream
    TcpStream.new(fd: fd)
  end

  pub def fd -> Int32
    @fd
  end

  # Transfers ownership of the underlying fd to the caller without closing it on Drop.
  pub def into_raw_fd! -> Int32
    f = @fd
    @fd = -1_i32
    f
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def read_exact!(count: Int64) -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("tcp read_exact on closed stream")) if @fd < 0_i32
    return Err(IoError.invalid("negative read_exact count")) if count < 0
    out = Array[UInt8].with_capacity(count.to_size)
    return Ok(out) if count == 0
    chunk = Array[UInt8].new
    rem = count
    while rem > 0
      want = if rem > 8192 then 8192 else rem end
      n = try read!(mut chunk, want)
      if n == 0
        return Err(IoError.unexpected_eof("unexpected EOF in TcpStream.read_exact!"))
      end
      i = 0
      while i < n
        out.push!(chunk[i])
        i += 1
      end
      rem -= n
    end
    Ok(out)
  end

  pub def read_all! -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("tcp read_all on closed stream")) if @fd < 0_i32
    out = Array[UInt8].new
    chunk = Array[UInt8].new
    while true
      n = try read!(mut chunk, 8192)
      break if n == 0
      i = 0
      while i < n
        out.push!(chunk[i])
        i += 1
      end
    end
    Ok(out)
  end

  pub def read_all_str! -> Result[String, IoError]
    raw = try read_all!
    n = raw.size.to_i64
    return Ok("") if n == 0
    sb = StringBuf.with_capacity(raw.size)
    i = 0
    while i < n
      sb.push_byte!(raw[i])
      i += 1
    end
    Ok(sb.freeze)
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    return Err(IoError.invalid("tcp write_all on closed stream")) if @fd < 0_i32
    total = data.size.to_i64
    return Ok(Unit) if total == 0
    written = 0
    while written < total
      slice = data.slice(written.to_size, data.size)
      n = try write!(slice)
      if n <= 0
        return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "tcp write_all returned 0 bytes"))
      end
      written += n
    end
    Ok(Unit)
  end

  pub def write_all_str!(s: Str) -> Result[Unit, IoError]
    write_all!(s.as_bytes)
  end

  pub def set_nodelay!(on: Bool) -> Result[Unit, IoError]
    return Err(IoError.invalid("tcp set_nodelay on closed stream")) if @fd < 0_i32
    flag: Int32 = if on then 1_i32 else 0_i32 end
    rc = trusted(reason: "dm_net_set_nodelay sets TCP_NODELAY on valid fd") do
      dm_rt.net_rt_set_nodelay(@fd, flag)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "tcp set_nodelay"))
    end
    Ok(Unit)
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("tcp set_timeouts on closed stream")) if @fd < 0_i32
    r32: Int32 = read_ms
    w32: Int32 = write_ms
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on valid fd") do
      dm_rt.net_rt_set_timeouts(@fd, r32, w32)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "tcp set_timeouts"))
    end
    Ok(Unit)
  end

  pub def shutdown!(how: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("tcp shutdown on closed stream")) if @fd < 0_i32
    h32: Int32 = how
    rc = trusted(reason: "dm_net_shutdown shuts down valid socket fd") do
      dm_rt.net_rt_shutdown(@fd, h32)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "tcp shutdown"))
    end
    Ok(Unit)
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "TcpStream::close! closes valid socket fd idempotently") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# 7. TcpListener (RAII `Drop`)
# ============================================================

pub struct TcpListener
  fd: Int32
end

impl Drop for TcpListener
  def drop!
    if @fd >= 0_i32
      trusted(reason: "TcpListener::drop! closes owned listening socket fd exactly once") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl TcpListener
  pub def bind(host: Str, port: Int64) -> Result[TcpListener, IoError]
    TcpListener.bind_backlog(host, port, 128)
  end

  pub def bind_backlog(host: Str, port: Int64, backlog: Int64) -> Result[TcpListener, IoError]
    if !valid_port?(port)
      return Err(IoError.invalid("tcp bind: invalid port #{port}"))
    end
    p32: Int32 = port
    b32: Int32 = backlog
    fd = trusted(reason: "dm_net_tcp_listen binds and listens on a POSIX TCP socket") do
      dm_rt.net_rt_tcp_listen(host, p32, b32)
    end
    if fd < 0_i32
      return Err(io_err_i32(fd, "tcp bind #{host}:#{port}"))
    end
    Ok(TcpListener.new(fd: fd))
  end

  pub def local_port -> Result[Int64, IoError]
    return Err(IoError.invalid("tcp local_port on closed listener")) if @fd < 0_i32
    p = trusted(reason: "dm_net_tcp_local_port queries getsockname on valid listener fd") do
      dm_rt.net_rt_tcp_local_port(@fd)
    end
    if p < 0_i32
      return Err(io_err_i32(p, "tcp local_port"))
    end
    Ok(p.to_i64)
  end

  pub def accept! -> Result[(TcpStream, String), IoError]
    return Err(IoError.invalid("tcp accept on closed listener")) if @fd < 0_i32
    peer_ip = ""
    peer_port: Int32 = 0_i32
    cfd = trusted(reason: "dm_net_tcp_accept accepts a client socket and populates peer_ip and peer_port") do
      dm_rt.net_rt_tcp_accept(@fd, mut peer_ip, mut peer_port)
    end
    if cfd < 0_i32
      return Err(io_err_i32(cfd, "tcp accept"))
    end
    peer = format_peer_addr(peer_ip.as_str, peer_port.to_i64)
    Ok((TcpStream.new(fd: cfd), peer))
  end

  pub def fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "TcpListener::close! closes valid listening fd idempotently") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# 8. UdpSocket (RAII `Drop`)
# ============================================================

pub struct UdpSocket
  fd: Int32
end

impl Drop for UdpSocket
  def drop!
    if @fd >= 0_i32
      trusted(reason: "UdpSocket::drop! closes owned UDP socket fd exactly once") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl UdpSocket
  pub def bind(host: Str, port: Int64) -> Result[UdpSocket, IoError]
    if !valid_port?(port)
      return Err(IoError.invalid("udp bind: invalid port #{port}"))
    end
    p32: Int32 = port
    fd = trusted(reason: "dm_net_udp_bind binds a POSIX UDP datagram socket") do
      dm_rt.net_rt_udp_bind(host, p32)
    end
    if fd < 0_i32
      return Err(io_err_i32(fd, "udp bind #{host}:#{port}"))
    end
    Ok(UdpSocket.new(fd: fd))
  end

  pub def local_port -> Result[Int64, IoError]
    return Err(IoError.invalid("udp local_port on closed socket")) if @fd < 0_i32
    p = trusted(reason: "dm_net_tcp_local_port uses getsockname which works on both TCP and UDP fds") do
      dm_rt.net_rt_tcp_local_port(@fd)
    end
    if p < 0_i32
      return Err(io_err_i32(p, "udp local_port"))
    end
    Ok(p.to_i64)
  end

  pub def send_to!(data: Bytes, host: Str, port: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("udp send_to on closed socket")) if @fd < 0_i32
    if !valid_port?(port) || port == 0
      return Err(IoError.invalid("udp send_to: invalid port #{port}"))
    end
    p32: Int32 = port
    n = trusted(reason: "data.as_ptr is valid for data.size bytes during dm_net_udp_send_to") do
      dm_rt.net_rt_udp_send_to(@fd, data.as_ptr, data.size.to_i64, host, p32)
    end
    if n < 0
      return Err(io_err_i64(n, "udp send_to #{host}:#{port}"))
    end
    Ok(n)
  end

  pub def recv_from!(max_len: Int64) -> Result[(Array[UInt8], String), IoError]
    return Err(IoError.invalid("udp recv_from on closed socket")) if @fd < 0_i32
    cap = if max_len <= 0 then 1 else max_len end
    buf = Array[UInt8].with_capacity(cap.to_size)
    buf.resize!(cap.to_size)
    peer_ip = ""
    peer_port: Int32 = 0_i32
    n = trusted(reason: "buf is resized to cap bytes for dm_net_udp_recv_from") do
      dm_rt.net_rt_udp_recv_from(@fd, buf.as_mut_ptr, cap, mut peer_ip, mut peer_port)
    end
    if n < 0
      return Err(io_err_i64(n, "udp recv_from"))
    end
    buf.resize!(n.to_size)
    peer = format_peer_addr(peer_ip.as_str, peer_port.to_i64)
    Ok((take buf, peer))
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("udp set_timeouts on closed socket")) if @fd < 0_i32
    r32: Int32 = read_ms
    w32: Int32 = write_ms
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on valid UDP fd") do
      dm_rt.net_rt_set_timeouts(@fd, r32, w32)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "udp set_timeouts"))
    end
    Ok(Unit)
  end

  pub def fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UdpSocket::close! closes valid UDP fd idempotently") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# 9. UnixStream (`Reader` + `Writer` + RAII `Drop`) & UnixListener
# ============================================================

pub struct UnixStream
  fd: Int32
end

impl Drop for UnixStream
  def drop!
    if @fd >= 0_i32
      trusted(reason: "UnixStream::drop! closes owned AF_UNIX socket fd exactly once") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl Reader for UnixStream
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("unix read on closed stream")) if @fd < 0_i32
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    buf.resize!(max_len.to_size)
    n = trusted(reason: "buf resized to max_len guarantees writable storage for dm_fs_read on AF_UNIX") do
      dm_rt.net_rt_read(@fd, buf.as_mut_ptr, max_len)
    end
    if n < 0
      buf.resize!(0_u64)
      return Err(io_err_i64(n, "unix read"))
    end
    buf.resize!(n.to_size)
    Ok(n)
  end
end

impl Writer for UnixStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("unix write on closed stream")) if @fd < 0_i32
    len = data.size.to_i64
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr points to data.size valid bytes for dm_fs_write on AF_UNIX") do
      dm_rt.net_rt_write(@fd, data.as_ptr, len)
    end
    if n < 0
      Err(io_err_i64(n, "unix write"))
    else
      Ok(n)
    end
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("unix flush on closed stream")) if @fd < 0_i32
    Ok(Unit)
  end
end

impl UnixStream
  pub def connect(path: Str) -> Result[UnixStream, IoError]
    fd = trusted(reason: "dm_net_unix_connect connects to a POSIX AF_UNIX stream socket") do
      dm_rt.net_rt_unix_connect(path)
    end
    if fd < 0_i32
      return Err(io_err_i32(fd, "unix connect #{path}"))
    end
    Ok(UnixStream.new(fd: fd))
  end

  pub def from_fd(fd: Int32) -> UnixStream
    UnixStream.new(fd: fd)
  end

  pub def read_all! -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("unix read_all on closed stream")) if @fd < 0_i32
    out = Array[UInt8].new
    chunk = Array[UInt8].new
    while true
      n = try read!(mut chunk, 8192)
      break if n == 0
      i = 0
      while i < n
        out.push!(chunk[i])
        i += 1
      end
    end
    Ok(out)
  end

  pub def read_all_str! -> Result[String, IoError]
    raw = try read_all!
    n = raw.size.to_i64
    return Ok("") if n == 0
    sb = StringBuf.with_capacity(raw.size)
    i = 0
    while i < n
      sb.push_byte!(raw[i])
      i += 1
    end
    Ok(sb.freeze)
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    return Err(IoError.invalid("unix write_all on closed stream")) if @fd < 0_i32
    total = data.size.to_i64
    return Ok(Unit) if total == 0
    written = 0
    while written < total
      slice = data.slice(written.to_size, data.size)
      n = try write!(slice)
      if n <= 0
        return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "unix write_all returned 0 bytes"))
      end
      written += n
    end
    Ok(Unit)
  end

  pub def shutdown!(how: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("unix shutdown on closed stream")) if @fd < 0_i32
    h32: Int32 = how
    rc = trusted(reason: "dm_net_shutdown shuts down valid AF_UNIX fd") do
      dm_rt.net_rt_shutdown(@fd, h32)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "unix shutdown"))
    end
    Ok(Unit)
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("unix set_timeouts on closed stream")) if @fd < 0_i32
    r32: Int32 = read_ms
    w32: Int32 = write_ms
    rc = trusted(reason: "dm_net_set_timeouts configures timeouts on valid AF_UNIX fd") do
      dm_rt.net_rt_set_timeouts(@fd, r32, w32)
    end
    if rc < 0_i32
      return Err(io_err_i32(rc, "unix set_timeouts"))
    end
    Ok(Unit)
  end

  pub def fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UnixStream::close! closes valid AF_UNIX fd idempotently") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

pub struct UnixListener
  fd: Int32
end

impl Drop for UnixListener
  def drop!
    if @fd >= 0_i32
      trusted(reason: "UnixListener::drop! closes owned AF_UNIX listening fd exactly once") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl UnixListener
  pub def bind(path: Str) -> Result[UnixListener, IoError]
    fd = trusted(reason: "dm_net_unix_listen binds and listens on a POSIX AF_UNIX stream socket") do
      dm_rt.net_rt_unix_listen(path, 128_i32)
    end
    if fd < 0_i32
      return Err(io_err_i32(fd, "unix bind #{path}"))
    end
    Ok(UnixListener.new(fd: fd))
  end

  pub def accept! -> Result[UnixStream, IoError]
    return Err(IoError.invalid("unix accept on closed listener")) if @fd < 0_i32
    cfd = trusted(reason: "dm_net_unix_accept accepts a client on a valid AF_UNIX listener fd") do
      dm_rt.net_rt_unix_accept(@fd)
    end
    if cfd < 0_i32
      return Err(io_err_i32(cfd, "unix accept"))
    end
    Ok(UnixStream.new(fd: cfd))
  end

  pub def fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UnixListener::close! closes valid AF_UNIX listening fd idempotently") do
        dm_rt.net_rt_close(@fd)
      end
      @fd = -1_i32
    end
  end
end
