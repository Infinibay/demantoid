# Demantoid Standard Library — Networking (Verified IPv4/CIDR, RAII TCP/UDP/Unix Sockets)

module StdNet

extern_spec("dm_rt")
  def dm_net_tcp_listen(host: Str, port: Int32, backlog: Int32) -> Int32
  def dm_net_tcp_accept(listen_fd: Int32, mut out_ip: String, mut out_port: Int32) -> Int32
  def dm_net_tcp_connect(host: Str, port: Int32, timeout_ms: Int32) -> Int32
  def dm_net_tcp_local_port(fd: Int32) -> Int32
  def dm_net_set_nodelay(fd: Int32, on: Int32) -> Int32
  def dm_net_set_timeouts(fd: Int32, read_ms: Int32, write_ms: Int32) -> Int32
  def dm_net_shutdown(fd: Int32, how: Int32) -> Int32
  def dm_net_udp_bind(host: Str, port: Int32) -> Int32
  def dm_net_udp_send_to(fd: Int32, buf: RawPtr, len: Int64, host: Str, port: Int32) -> Int64
  def dm_net_udp_recv_from(fd: Int32, buf: RawPtr, cap: Int64, mut out_ip: String, mut out_port: Int32) -> Int64
  def dm_net_unix_listen(path: Str, backlog: Int32) -> Int32
  def dm_net_unix_connect(path: Str) -> Int32
  def dm_net_unix_accept(listen_fd: Int32) -> Int32
  def dm_fs_close(fd: Int32) -> Int32
  def dm_fs_read(fd: Int32, buf: RawPtr, len: Int64) -> Int64
  def dm_fs_write(fd: Int32, buf: RawPtr, len: Int64) -> Int64
end

# ============================================================
# Verified Port & CIDR Prefix Mask Kernels (Lean 4)
# ============================================================

pub verified total def net_valid_port?(port: Int64) -> res: Bool
  ensures res == (port >= 0 && port <= 65535)

  port >= 0 && port <= 65535
end

pub verified total def net_valid_cidr_prefix?(plen: Int64) -> res: Bool
  ensures res == (plen >= 0 && plen <= 32)

  plen >= 0 && plen <= 32
end

pub verified total def net_cidr_octet_mask(bits: Int64) -> res: Int64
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

pub verified total def net_cidr_prefix_mask(plen: Int64) -> res: Int64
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
# IPv4 & SocketAddr
# ============================================================

pub struct Ipv4Addr
  a: UInt8
  b: UInt8
  c: UInt8
  d: UInt8
end

def net_parse_octet(s: Str) -> Int64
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

impl Ipv4Addr
  pub def of(a: UInt8, b: UInt8, c: UInt8, d: UInt8) -> Ipv4Addr
    Ipv4Addr.new(a: a, b: b, c: c, d: d)
  end

  pub def localhost -> Ipv4Addr
    Ipv4Addr.new(a: 127_u8, b: 0_u8, c: 0_u8, d: 1_u8)
  end

  pub def unspecified -> Ipv4Addr
    Ipv4Addr.new(a: 0_u8, b: 0_u8, c: 0_u8, d: 0_u8)
  end

  pub def parse(s: Str) -> Result[Ipv4Addr, String]
    len = s.size.to_int
    o0: UInt8 = 0_u8
    o1: UInt8 = 0_u8
    o2: UInt8 = 0_u8
    o3: UInt8 = 0_u8
    pos = 0
    idx = 0
    while idx < 4
      if pos >= len
        return Err("invalid IPv4 address: too few octets")
      end
      rest = s.slice(pos, len)
      dot = rest.index_of('.')
      v = -1
      if idx < 3
        if dot < 0
          return Err("invalid IPv4 address: missing dot")
        end
        seg = rest.slice(0, dot)
        v = net_parse_octet(seg)
        if v < 0
          return Err("invalid IPv4 octet")
        end
        pos = pos + dot + 1
      else
        if dot >= 0
          return Err("invalid IPv4 address: too many octets")
        end
        v = net_parse_octet(rest)
        if v < 0
          return Err("invalid IPv4 octet")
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
    "#{@a.to_i64}.#{@b.to_i64}.#{@c.to_i64}.#{@d.to_i64}"
  end

  pub def loopback? -> Bool
    @a == 127_u8
  end

  pub def private? -> Bool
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

  pub def link_local? -> Bool
    @a == 169_u8 && @b == 254_u8
  end

  pub def unspecified? -> Bool
    @a == 0_u8 && @b == 0_u8 && @c == 0_u8 && @d == 0_u8
  end

  pub def broadcast? -> Bool
    @a == 255_u8 && @b == 255_u8 && @c == 255_u8 && @d == 255_u8
  end

  pub def in_cidr?(network: Ipv4Addr, prefix: Int64) -> Bool
    return false if !net_valid_cidr_prefix?(prefix)
    mask = net_cidr_prefix_mask(prefix).to_u32
    me = (@a.to_u32 << 24_u32) | (@b.to_u32 << 16_u32) | (@c.to_u32 << 8_u32) | @d.to_u32
    (me & mask) == (network.to_u32 & mask)
  end
end

pub struct SocketAddr
  host: String
  port: Int64
end

impl SocketAddr
  pub def of(host: Str, port: Int64) -> SocketAddr
    SocketAddr.new(host: host.to_string, port: port)
  end

  pub def parse(s: Str) -> Result[SocketAddr, String]
    len = s.size.to_int
    return Err("empty socket address") if len == 0
    host_s = ""
    port_s = ""
    if s.byte_at(0) == 91_u8
      rb = s.index_of(']')
      if rb < 0 || rb + 2 >= len || s.byte_at(rb + 1) != 58_u8
        return Err("invalid bracketed IPv6 socket address")
      end
      host_s = s.slice(1, rb).to_string
      port_s = s.slice(rb + 2, len).to_string
    else
      colon = s.rindex_of(':')
      if colon <= 0 || colon + 1 >= len
        return Err("invalid socket address: expected host:port")
      end
      host_s = s.slice(0, colon).to_string
      port_s = s.slice(colon + 1, len).to_string
    end
    ps = port_s.as_str
    plen = ps.size.to_int
    if plen == 0 || plen > 5
      return Err("invalid port in socket address")
    end
    p = 0
    i = 0
    while i < plen
      b = ps.byte_at(i)
      if b < 48_u8 || b > 57_u8
        return Err("non-numeric port in socket address")
      end
      p = p * 10 + (b - 48_u8).to_i64
      i += 1
    end
    if !net_valid_port?(p)
      return Err("port out of range 0..65535")
    end
    Ok(SocketAddr.new(host: host_s, port: p))
  end

  pub def format -> String
    h = @host.as_str
    if h.index_of(':') >= 0 && !h.starts_with?("[")
      "[#{h}]:#{@port}"
    else
      "#{h}:#{@port}"
    end
  end
end

# ============================================================
# Shutdown Constants
# ============================================================

pub const NET_SHUTDOWN_READ: Int64 = 0
pub const NET_SHUTDOWN_WRITE: Int64 = 1
pub const NET_SHUTDOWN_BOTH: Int64 = 2

# ============================================================
# TcpStream (RAII `impl Drop`)
# ============================================================

pub struct TcpStream
  fd: Int32
end

impl Drop for TcpStream
  def drop!
    if @fd >= 0_i32
      trusted(reason: "TcpStream::drop! closes owned POSIX socket fd exactly once") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl TcpStream
  pub def connect(host: Str, port: Int64) -> Result[TcpStream, String]
    TcpStream.connect_timeout(host, port, 0)
  end

  pub def connect_timeout(host: Str, port: Int64, timeout_ms: Int64) -> Result[TcpStream, String]
    if !net_valid_port?(port) || port == 0
      return Err("tcp connect: invalid port #{port}")
    end
    fd = trusted(reason: "dm_net_tcp_connect opens a POSIX TCP socket and returns fd >= 0 or -errno") do
      dm_rt.dm_net_tcp_connect(host, port, timeout_ms)
    end
    if fd < 0_i32
      return Err("tcp connect to #{host}:#{port} failed (code=#{fd.to_i64})")
    end
    Ok(TcpStream.new(fd: fd))
  end

  pub def raw_fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def read_bytes!(max_len: Int64) -> Result[Array[UInt8], String]
    return Err("tcp read on closed stream") if @fd < 0_i32
    cap = if max_len <= 0 then 0 else max_len end
    out = Array[UInt8].with_capacity(cap.to_size)
    return Ok(out) if cap == 0
    out.resize!(cap.to_size)
    n = trusted(reason: "out has been resized to cap bytes so as_mut_ptr points to valid writable storage") do
      dm_rt.dm_fs_read(@fd, out.as_mut_ptr, cap)
    end
    if n < 0
      return Err("tcp read failed (code=#{n})")
    end
    out.resize!(n.to_size)
    Ok(out)
  end

  pub def read_str!(max_len: Int64) -> Result[String, String]
    return Err("tcp read on closed stream") if @fd < 0_i32
    cap = if max_len <= 0 then 0 else max_len end
    return Ok("") if cap == 0
    buf = Array[UInt8].with_capacity(cap.to_size)
    buf.resize!(cap.to_size)
    n = trusted(reason: "buf is resized to cap bytes for dm_fs_read") do
      dm_rt.dm_fs_read(@fd, buf.as_mut_ptr, cap)
    end
    if n < 0
      return Err("tcp read failed (code=#{n})")
    end
    return Ok("") if n == 0
    s = trusted(reason: "dm_fs_read initialized n bytes at buf.as_ptr") do
      Ffi.string_from_ptr(buf.as_ptr, n.to_size)
    end
    Ok(s)
  end

  pub def read_all_str! -> Result[String, String]
    return Err("tcp read_all on closed stream") if @fd < 0_i32
    sb = StringBuf.with_capacity(1024)
    buf = Array[UInt8].with_capacity(4096)
    buf.resize!(4096_u64)
    while true
      n = trusted(reason: "buf is sized to 4096 bytes for chunked dm_fs_read") do
        dm_rt.dm_fs_read(@fd, buf.as_mut_ptr, 4096)
      end
      if n < 0
        return Err("tcp read_all failed (code=#{n})")
      end
      break if n == 0
      chunk = trusted(reason: "dm_fs_read initialized n bytes at buf.as_ptr") do
        Ffi.string_from_ptr(buf.as_ptr, n.to_size)
      end
      sb << chunk
    end
    Ok(sb.freeze)
  end

  pub def write_bytes!(data: Bytes) -> Result[Int64, String]
    return Err("tcp write on closed stream") if @fd < 0_i32
    len = data.size.to_int
    return Ok(0) if len == 0
    n = trusted(reason: "data.as_ptr is valid for data.size bytes during dm_fs_write") do
      dm_rt.dm_fs_write(@fd, data.as_ptr, len)
    end
    if n < 0
      return Err("tcp write failed (code=#{n})")
    end
    Ok(n)
  end

  pub def write_str!(s: Str) -> Result[Int64, String]
    return Err("tcp write on closed stream") if @fd < 0_i32
    bs = s.bytes
    len = bs.size.to_int
    return Ok(0) if len == 0
    n = trusted(reason: "s.bytes.as_ptr is valid for s.size bytes during dm_fs_write") do
      dm_rt.dm_fs_write(@fd, bs.as_ptr, len)
    end
    if n < 0
      return Err("tcp write failed (code=#{n})")
    end
    Ok(n)
  end

  pub def write_all!(s: Str) -> Result[Int64, String]
    return Err("tcp write_all on closed stream") if @fd < 0_i32
    total = s.size.to_int
    sent = 0
    while sent < total
      rem = s.slice(sent, total)
      bs = rem.bytes
      n = trusted(reason: "rem.bytes.as_ptr is valid for rem.size bytes during dm_fs_write") do
        dm_rt.dm_fs_write(@fd, bs.as_ptr, bs.size.to_int)
      end
      if n <= 0
        return Err("tcp write_all failed after #{sent} bytes (code=#{n})")
      end
      sent += n
    end
    Ok(sent)
  end

  pub def set_nodelay!(on: Bool) -> Result[Bool, String]
    return Err("tcp set_nodelay on closed stream") if @fd < 0_i32
    flag: Int32 = if on then 1_i32 else 0_i32 end
    rc = trusted(reason: "dm_net_set_nodelay sets TCP_NODELAY on valid fd") do
      dm_rt.dm_net_set_nodelay(@fd, flag)
    end
    if rc < 0_i32
      return Err("tcp set_nodelay failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Bool, String]
    return Err("tcp set_timeouts on closed stream") if @fd < 0_i32
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on valid fd") do
      dm_rt.dm_net_set_timeouts(@fd, read_ms, write_ms)
    end
    if rc < 0_i32
      return Err("tcp set_timeouts failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def shutdown!(how: Int64) -> Result[Bool, String]
    return Err("tcp shutdown on closed stream") if @fd < 0_i32
    rc = trusted(reason: "dm_net_shutdown shuts down valid socket fd") do
      dm_rt.dm_net_shutdown(@fd, how)
    end
    if rc < 0_i32
      return Err("tcp shutdown failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "TcpStream::close! closes valid socket fd idempotently") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# TcpListener (RAII `impl Drop`)
# ============================================================

pub struct TcpListener
  fd: Int32
end

impl Drop for TcpListener
  def drop!
    if @fd >= 0_i32
      trusted(reason: "TcpListener::drop! closes owned listening socket fd exactly once") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl TcpListener
  pub def bind(host: Str, port: Int64) -> Result[TcpListener, String]
    TcpListener.bind_backlog(host, port, 128)
  end

  pub def bind_backlog(host: Str, port: Int64, backlog: Int64) -> Result[TcpListener, String]
    if !net_valid_port?(port)
      return Err("tcp bind: invalid port #{port}")
    end
    fd = trusted(reason: "dm_net_tcp_listen binds and listens on a POSIX TCP socket") do
      dm_rt.dm_net_tcp_listen(host, port, backlog)
    end
    if fd < 0_i32
      return Err("tcp bind #{host}:#{port} failed (code=#{fd.to_i64})")
    end
    Ok(TcpListener.new(fd: fd))
  end

  pub def accept -> Result[(TcpStream, String, Int64), String]
    return Err("tcp accept on closed listener") if @fd < 0_i32
    peer_ip = ""
    peer_port: Int32 = 0_i32
    cfd = trusted(reason: "dm_net_tcp_accept accepts a client socket and populates peer_ip and peer_port") do
      dm_rt.dm_net_tcp_accept(@fd, mut peer_ip, mut peer_port)
    end
    if cfd < 0_i32
      return Err("tcp accept failed (code=#{cfd.to_i64})")
    end
    Ok((TcpStream.new(fd: cfd), peer_ip, peer_port.to_i64))
  end

  pub def local_port -> Result[Int64, String]
    return Err("tcp local_port on closed listener") if @fd < 0_i32
    p = trusted(reason: "dm_net_tcp_local_port queries getsockname on valid listener fd") do
      dm_rt.dm_net_tcp_local_port(@fd)
    end
    if p < 0_i32
      return Err("tcp local_port failed (code=#{p.to_i64})")
    end
    Ok(p.to_i64)
  end

  pub def raw_fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "TcpListener::close! closes valid listening fd idempotently") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# UdpSocket (RAII `impl Drop`)
# ============================================================

pub struct UdpSocket
  fd: Int32
end

impl Drop for UdpSocket
  def drop!
    if @fd >= 0_i32
      trusted(reason: "UdpSocket::drop! closes owned UDP socket fd exactly once") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl UdpSocket
  pub def bind(host: Str, port: Int64) -> Result[UdpSocket, String]
    if !net_valid_port?(port)
      return Err("udp bind: invalid port #{port}")
    end
    fd = trusted(reason: "dm_net_udp_bind binds a POSIX UDP datagram socket") do
      dm_rt.dm_net_udp_bind(host, port)
    end
    if fd < 0_i32
      return Err("udp bind #{host}:#{port} failed (code=#{fd.to_i64})")
    end
    Ok(UdpSocket.new(fd: fd))
  end

  pub def local_port -> Result[Int64, String]
    return Err("udp local_port on closed socket") if @fd < 0_i32
    p = trusted(reason: "dm_net_tcp_local_port uses getsockname which works on both TCP and UDP fds") do
      dm_rt.dm_net_tcp_local_port(@fd)
    end
    if p < 0_i32
      return Err("udp local_port failed (code=#{p.to_i64})")
    end
    Ok(p.to_i64)
  end

  pub def send_to_str!(data: Str, host: Str, port: Int64) -> Result[Int64, String]
    return Err("udp send_to on closed socket") if @fd < 0_i32
    if !net_valid_port?(port) || port == 0
      return Err("udp send_to: invalid port #{port}")
    end
    bs = data.bytes
    n = trusted(reason: "bs.as_ptr is valid for bs.size bytes during dm_net_udp_send_to") do
      dm_rt.dm_net_udp_send_to(@fd, bs.as_ptr, bs.size.to_int, host, port)
    end
    if n < 0
      return Err("udp send_to failed (code=#{n})")
    end
    Ok(n)
  end

  pub def recv_from_str!(max_len: Int64) -> Result[(String, String, Int64), String]
    return Err("udp recv_from on closed socket") if @fd < 0_i32
    cap = if max_len <= 0 then 1 else max_len end
    buf = Array[UInt8].with_capacity(cap.to_size)
    buf.resize!(cap.to_size)
    peer_ip = ""
    peer_port: Int32 = 0_i32
    n = trusted(reason: "buf is resized to cap bytes for dm_net_udp_recv_from") do
      dm_rt.dm_net_udp_recv_from(@fd, buf.as_mut_ptr, cap, mut peer_ip, mut peer_port)
    end
    if n < 0
      return Err("udp recv_from failed (code=#{n})")
    end
    if n == 0
      return Ok(("", peer_ip, peer_port.to_i64))
    end
    s = trusted(reason: "dm_net_udp_recv_from initialized n bytes at buf.as_ptr") do
      Ffi.string_from_ptr(buf.as_ptr, n.to_size)
    end
    Ok((s, peer_ip, peer_port.to_i64))
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Bool, String]
    return Err("udp set_timeouts on closed socket") if @fd < 0_i32
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on valid UDP fd") do
      dm_rt.dm_net_set_timeouts(@fd, read_ms, write_ms)
    end
    if rc < 0_i32
      return Err("udp set_timeouts failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def raw_fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UdpSocket::close! closes valid UDP fd idempotently") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

# ============================================================
# UnixStream & UnixListener (RAII `impl Drop`)
# ============================================================

pub struct UnixStream
  fd: Int32
end

impl Drop for UnixStream
  def drop!
    if @fd >= 0_i32
      trusted(reason: "UnixStream::drop! closes owned AF_UNIX socket fd exactly once") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl UnixStream
  pub def connect(path: Str) -> Result[UnixStream, String]
    fd = trusted(reason: "dm_net_unix_connect connects to a POSIX AF_UNIX stream socket") do
      dm_rt.dm_net_unix_connect(path)
    end
    if fd < 0_i32
      return Err("unix connect #{path} failed (code=#{fd.to_i64})")
    end
    Ok(UnixStream.new(fd: fd))
  end

  pub def read_str!(max_len: Int64) -> Result[String, String]
    return Err("unix read on closed stream") if @fd < 0_i32
    cap = if max_len <= 0 then 0 else max_len end
    return Ok("") if cap == 0
    buf = Array[UInt8].with_capacity(cap.to_size)
    buf.resize!(cap.to_size)
    n = trusted(reason: "buf is resized to cap bytes for dm_fs_read on AF_UNIX socket") do
      dm_rt.dm_fs_read(@fd, buf.as_mut_ptr, cap)
    end
    if n < 0
      return Err("unix read failed (code=#{n})")
    end
    return Ok("") if n == 0
    s = trusted(reason: "dm_fs_read initialized n bytes at buf.as_ptr") do
      Ffi.string_from_ptr(buf.as_ptr, n.to_size)
    end
    Ok(s)
  end

  pub def read_all_str! -> Result[String, String]
    return Err("unix read_all on closed stream") if @fd < 0_i32
    sb = StringBuf.with_capacity(512)
    buf = Array[UInt8].with_capacity(4096)
    buf.resize!(4096_u64)
    while true
      n = trusted(reason: "buf is sized to 4096 bytes for chunked dm_fs_read on AF_UNIX") do
        dm_rt.dm_fs_read(@fd, buf.as_mut_ptr, 4096)
      end
      if n < 0
        return Err("unix read_all failed (code=#{n})")
      end
      break if n == 0
      chunk = trusted(reason: "dm_fs_read initialized n bytes at buf.as_ptr") do
        Ffi.string_from_ptr(buf.as_ptr, n.to_size)
      end
      sb << chunk
    end
    Ok(sb.freeze)
  end

  pub def write_str!(s: Str) -> Result[Int64, String]
    return Err("unix write on closed stream") if @fd < 0_i32
    bs = s.bytes
    return Ok(0) if bs.size == 0_u64
    n = trusted(reason: "bs.as_ptr is valid for bs.size bytes during dm_fs_write on AF_UNIX") do
      dm_rt.dm_fs_write(@fd, bs.as_ptr, bs.size.to_int)
    end
    if n < 0
      return Err("unix write failed (code=#{n})")
    end
    Ok(n)
  end

  pub def write_all!(s: Str) -> Result[Int64, String]
    return Err("unix write_all on closed stream") if @fd < 0_i32
    total = s.size.to_int
    sent = 0
    while sent < total
      rem = s.slice(sent, total)
      bs = rem.bytes
      n = trusted(reason: "rem.bytes.as_ptr is valid for rem.size bytes during dm_fs_write") do
        dm_rt.dm_fs_write(@fd, bs.as_ptr, bs.size.to_int)
      end
      if n <= 0
        return Err("unix write_all failed after #{sent} bytes (code=#{n})")
      end
      sent += n
    end
    Ok(sent)
  end

  pub def shutdown!(how: Int64) -> Result[Bool, String]
    return Err("unix shutdown on closed stream") if @fd < 0_i32
    rc = trusted(reason: "dm_net_shutdown shuts down valid AF_UNIX fd") do
      dm_rt.dm_net_shutdown(@fd, how)
    end
    if rc < 0_i32
      return Err("unix shutdown failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Bool, String]
    return Err("unix set_timeouts on closed stream") if @fd < 0_i32
    rc = trusted(reason: "dm_net_set_timeouts configures timeouts on valid AF_UNIX fd") do
      dm_rt.dm_net_set_timeouts(@fd, read_ms, write_ms)
    end
    if rc < 0_i32
      return Err("unix set_timeouts failed (code=#{rc.to_i64})")
    end
    Ok(true)
  end

  pub def raw_fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UnixStream::close! closes valid AF_UNIX fd idempotently") do
        dm_rt.dm_fs_close(@fd)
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
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end

impl UnixListener
  pub def bind(path: Str) -> Result[UnixListener, String]
    fd = trusted(reason: "dm_net_unix_listen binds and listens on a POSIX AF_UNIX stream socket") do
      dm_rt.dm_net_unix_listen(path, 128_i32)
    end
    if fd < 0_i32
      return Err("unix bind #{path} failed (code=#{fd.to_i64})")
    end
    Ok(UnixListener.new(fd: fd))
  end

  pub def accept -> Result[UnixStream, String]
    return Err("unix accept on closed listener") if @fd < 0_i32
    cfd = trusted(reason: "dm_net_unix_accept accepts a client on a valid AF_UNIX listener fd") do
      dm_rt.dm_net_unix_accept(@fd)
    end
    if cfd < 0_i32
      return Err("unix accept failed (code=#{cfd.to_i64})")
    end
    Ok(UnixStream.new(fd: cfd))
  end

  pub def raw_fd -> Int32
    @fd
  end

  pub def open? -> Bool
    @fd >= 0_i32
  end

  pub def close!
    if @fd >= 0_i32
      trusted(reason: "UnixListener::close! closes valid AF_UNIX listening fd idempotently") do
        dm_rt.dm_fs_close(@fd)
      end
      @fd = -1_i32
    end
  end
end
