# Demantoid Standard Library — Pure-Demantoid Native TLS 1.3 Transport (`std.net.tls`) + RFC 8446 Record Codec
# Architecture:
#   - 100% pure Demantoid native TLS 1.3 transport backed by `std.crypto.tls` (ZERO OpenSSL / ZERO C TLS deps!)
#   - `TlsStream` implements `Reader`, `Writer` (`std.io`), and deterministic RAII `Drop`
#   - Peer certificate verification (system CA trust store, custom CA file/PEM, SNI, hostname/SAN check)
#   - Reusable `TlsAcceptor` backed by `Shared[NativeTlsServerConfig]` (lock-free ARC across `task_scope` workers)
#   - Pure RFC 8446 TLS record header codec & SNI extension encoder + formally verified record size kernel

module StdNetTls

import std.prelude
import std.error
import std.io
import std.net
import std.crypto.tls

# ============================================================
# 1. Runtime Socket Timeout Helper (Thin Audited Boundary)
# ============================================================

extern_spec("dm_rt")
  def tls_rt_set_timeouts(fd: Int32, read_ms: Int32, write_ms: Int32) -> Int32 as "dm_net_set_timeouts"
end

# ============================================================
# 2. TLS Protocol Constants (RFC 5246 / RFC 8446)
# ============================================================

pub const CT_CHANGE_CIPHER_SPEC: Int64 = 20
pub const CT_ALERT: Int64 = 21
pub const CT_HANDSHAKE: Int64 = 22
pub const CT_APPLICATION_DATA: Int64 = 23

pub const VER_1_0: Int64 = 0x0301
pub const VER_1_1: Int64 = 0x0302
pub const VER_1_2: Int64 = 0x0303
pub const VER_1_3: Int64 = 0x0304

pub const MAX_PLAINTEXT: Int64 = 16384
pub const MAX_CIPHERTEXT: Int64 = 16640

# ============================================================
# 3. Verified RFC 8446 Record Size Kernel (Formally Verified)
# ============================================================

pub verified total def record_total_size(payload_len: Int64) -> res: Int64
  requires payload_len >= 0 && payload_len <= 16640
  ensures  res == payload_len + 5 && res >= 5 && res <= 16645

  payload_len + 5
end

# ============================================================
# 4. Hostname & IP Literal Helpers
# ============================================================

# Returns true if `host` is a numeric IPv4 or IPv6 literal (which MUST NOT be sent in TLS SNI per RFC 6066 §3).
pub def is_ip_literal?(host: StrView) -> Bool
  return false if host.empty?
  trimmed = if host.starts_with?("[") && host.ends_with?("]") && host.size >= 2
    host.slice(1, host.size - 1)
  else
    host
  end
  return true if trimmed.find_char(':').some?
  net.parse_ip(trimmed).ok?
end

def strip_ip_brackets(host: StrView) -> StrView
  if host.starts_with?("[") && host.ends_with?("]") && host.size >= 2
    host.slice(1, host.size - 1)
  else
    host
  end
end

# ============================================================
# 5. TLS Client Configuration (`TlsConfig`)
# ============================================================

pub struct TlsConfig
  sni: String
  alpn: Array[String]
  verify_peer: Bool
  ca_file: String
  ca_dir: String
  cert_file: String
  key_file: String
  min_version: UInt16
  timeout_ms: Int64
end

impl TlsConfig
  pub def default(sni: StrView) -> TlsConfig
    alpn = Array[String].new
    alpn.push!("http/1.1")
    TlsConfig.new(
      sni: sni.to_string,
      alpn: take alpn,
      verify_peer: true,
      ca_file: "",
      ca_dir: "",
      cert_file: "",
      key_file: "",
      min_version: 0x0304_u16,
      timeout_ms: 10000
    )
  end

  pub def insecure(sni: StrView) -> TlsConfig
    alpn = Array[String].new
    alpn.push!("http/1.1")
    TlsConfig.new(
      sni: sni.to_string,
      alpn: take alpn,
      verify_peer: false,
      ca_file: "",
      ca_dir: "",
      cert_file: "",
      key_file: "",
      min_version: 0x0304_u16,
      timeout_ms: 10000
    )
  end

  pub def with_ca_file!(path: StrView)
    @ca_file = path.to_string
  end

  pub def with_ca_dir!(path: StrView)
    @ca_dir = path.to_string
  end

  pub def with_cert_key!(cert: StrView, key: StrView)
    @cert_file = cert.to_string
    @key_file = key.to_string
  end

  pub def with_verify!(verify: Bool)
    @verify_peer = verify
  end

  pub def with_alpn!(proto: StrView)
    @alpn.push!(proto.to_string)
  end

  pub def set_alpn!(protos: Array[String])
    @alpn.clear!
    i = 0
    while i < protos.size.to_int
      @alpn.push!(protos[i].clone)
      i += 1
    end
  end

  pub def with_min_version!(ver: UInt16)
    @min_version = ver
  end

  pub def with_timeout!(ms: Int64)
    @timeout_ms = ms
  end

  pub def clone -> TlsConfig
    alpn_copy = Array[String].new
    i = 0
    while i < @alpn.size.to_int
      alpn_copy.push!(@alpn[i].clone)
      i += 1
    end
    TlsConfig.new(
      sni: @sni.clone,
      alpn: take alpn_copy,
      verify_peer: @verify_peer,
      ca_file: @ca_file.clone,
      ca_dir: @ca_dir.clone,
      cert_file: @cert_file.clone,
      key_file: @key_file.clone,
      min_version: @min_version,
      timeout_ms: @timeout_ms
    )
  end

  pub def valid? -> Bool
    v = @min_version.to_i64
    return false if v < 0x0300 || v > 0x0304
    has_cert = !@cert_file.empty?
    has_key = !@key_file.empty?
    return false if has_cert != has_key
    true
  end

  def to_native_config(fallback_host: StrView) -> NativeTlsClientConfig
    eff_sni = if !@sni.empty?
      strip_ip_brackets(@sni)
    else
      strip_ip_brackets(fallback_host)
    end
    ncfg = if @verify_peer
      NativeTlsClientConfig.default(eff_sni)
    else
      NativeTlsClientConfig.insecure(eff_sni)
    end
    if !@ca_file.empty?
      ncfg.with_ca_file!(@ca_file)
    end
    i = 0
    while i < @alpn.size.to_int
      ncfg.with_alpn!(@alpn[i])
      i += 1
    end
    ncfg
  end
end

# ============================================================
# 6. TlsStream (Pure-Demantoid Native TLS 1.3 `Reader` + `Writer` + `Drop`)
# ============================================================

pub struct TlsStream
  inner: NativeTlsStream
  raw_fd: Int32
  closed: Bool
end

impl Drop for TlsStream
  def drop!
    self.close!
  end
end

impl Reader for TlsStream
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("tls read on closed stream")) if @closed
    @inner.read!(mut buf, max_len)
  end
end

impl Writer for TlsStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("tls write on closed stream")) if @closed
    @inner.write!(data)
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("tls flush on closed stream")) if @closed
    Ok(Unit)
  end
end

impl TlsStream
  # Connects a TCP socket and completes a pure-Demantoid TLS 1.3 client handshake.
  pub def connect(host: StrView, port: Int64, config: TlsConfig) -> Result[TlsStream, TlsError]
    if !config.valid?
      return Err(TlsError.of("invalid TlsConfig"))
    end
    tcp = match TcpStream.connect_timeout(host, port, config.timeout_ms)
      when Ok(s) then s
      when Err(e) then return Err(TlsError.of("TCP connect failed: #{e.message}"))
    end
    if config.timeout_ms > 0
      _ = tcp.set_timeouts!(config.timeout_ms, config.timeout_ms)
    end
    _ = tcp.set_nodelay!(true)
    fd_val = tcp.fd
    ncfg = config.to_native_config(host)
    ns = match NativeTlsStream.connect_stream(take tcp, ncfg)
      when Ok(s) then s
      when Err(e) then return Err(e)
    end
    Ok(TlsStream.new(inner: take ns, raw_fd: fd_val, closed: false))
  end

  pub def connect_default(host: StrView, port: Int64) -> Result[TlsStream, TlsError]
    TlsStream.connect(host, port, TlsConfig.default(host))
  end

  # Completes a pure-Demantoid TLS 1.3 server handshake over an accepted socket fd.
  pub def accept(tcp_fd: Int32, cert_file: StrView, key_file: StrView) -> Result[TlsStream, TlsError]
    tcp = TcpStream.from_fd(tcp_fd)
    TlsStream.accept_stream(take tcp, cert_file, key_file)
  end

  pub def accept_stream(take stream: TcpStream, cert_file: StrView, key_file: StrView) -> Result[TlsStream, TlsError]
    fd_val = stream.fd
    scfg = match NativeTlsServerConfig.from_pem_files(cert_file, key_file)
      when Ok(c) then c
      when Err(e) then return Err(e)
    end
    ns = match NativeTlsStream.accept(take stream, scfg)
      when Ok(s) then s
      when Err(e) then return Err(e)
    end
    Ok(TlsStream.new(inner: take ns, raw_fd: fd_val, closed: false))
  end

  pub def read_tls!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, TlsError]
    match self.read!(mut buf, max_len)
      when Ok(n) then Ok(n)
      when Err(e) then Err(TlsError.of(e.message))
    end
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("tls set_timeouts on closed stream")) if @closed || @raw_fd < 0_i32
    r32: Int32 = read_ms
    w32: Int32 = write_ms
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on valid socket fd") do
      dm_rt.tls_rt_set_timeouts(@raw_fd, r32, w32)
    end
    if rc < 0_i32
      return Err(IoError.other("tls set_timeouts failed"))
    end
    Ok(Unit)
  end

  pub def read_all! -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("tls read_all on closed stream")) if @closed
    @inner.read_all!
  end

  pub def read_all_str! -> Result[String, IoError]
    return Err(IoError.invalid("tls read_all_str on closed stream")) if @closed
    @inner.read_all_str!
  end

  pub def write_all!(data: Bytes) -> Result[Unit, IoError]
    return Err(IoError.invalid("tls write_all on closed stream")) if @closed
    @inner.write_all!(data)
  end

  pub def write_all_str!(s: StrView) -> Result[Unit, IoError]
    self.write_all!(s.as_bytes)
  end

  pub def protocol_version -> String
    return "closed" if @closed
    "TLSv1.3"
  end

  pub def fd -> Int32
    @raw_fd
  end

  pub def open? -> Bool
    !@closed && @raw_fd >= 0_i32
  end

  pub def close!
    if !@closed
      @closed = true
      @raw_fd = -1_i32
      @inner.close!
    end
  end
end

# ============================================================
# 7. TLS Server Configuration & Reusable Acceptor (`TlsServerConfig`, `TlsAcceptor`)
# ============================================================

pub struct TlsServerConfig
  cert_file: String
  key_file: String
  cert_pem: String
  key_pem: String
  alpn: Array[String]
  min_version: UInt16
  session_cache: Bool
  require_client_cert: Bool
  client_ca_file: String
  client_ca_dir: String
  handshake_timeout_ms: Int64
end

impl TlsServerConfig
  pub def from_pem_files(cert_file: StrView, key_file: StrView) -> TlsServerConfig
    alpn = Array[String].new
    alpn.push!("http/1.1")
    TlsServerConfig.new(
      cert_file: cert_file.to_string,
      key_file: key_file.to_string,
      cert_pem: "",
      key_pem: "",
      alpn: take alpn,
      min_version: 0x0304_u16,
      session_cache: true,
      require_client_cert: false,
      client_ca_file: "",
      client_ca_dir: "",
      handshake_timeout_ms: 10000
    )
  end

  pub def from_pem_memory(cert_pem: StrView, key_pem: StrView) -> TlsServerConfig
    alpn = Array[String].new
    alpn.push!("http/1.1")
    TlsServerConfig.new(
      cert_file: "",
      key_file: "",
      cert_pem: cert_pem.to_string,
      key_pem: key_pem.to_string,
      alpn: take alpn,
      min_version: 0x0304_u16,
      session_cache: true,
      require_client_cert: false,
      client_ca_file: "",
      client_ca_dir: "",
      handshake_timeout_ms: 10000
    )
  end

  pub def with_min_version!(ver: UInt16)
    @min_version = ver
  end

  pub def with_alpn!(proto: StrView)
    @alpn.push!(proto.to_string)
  end

  pub def set_alpn!(protos: Array[String])
    @alpn.clear!
    i = 0
    while i < protos.size.to_int
      @alpn.push!(protos[i].clone)
      i += 1
    end
  end

  pub def with_session_cache!(enabled: Bool)
    @session_cache = enabled
  end

  pub def with_client_auth!(ca_file: StrView)
    @require_client_cert = true
    @client_ca_file = ca_file.to_string
  end

  pub def with_require_client_cert!(req: Bool)
    @require_client_cert = req
  end

  pub def with_client_ca_file!(ca_file: StrView)
    @client_ca_file = ca_file.to_string
  end

  pub def with_client_ca_dir!(ca_dir: StrView)
    @client_ca_dir = ca_dir.to_string
  end

  pub def with_handshake_timeout!(ms: Int64)
    @handshake_timeout_ms = ms
  end

  pub def clone -> TlsServerConfig
    alpn_copy = Array[String].new
    i = 0
    while i < @alpn.size.to_int
      alpn_copy.push!(@alpn[i].clone)
      i += 1
    end
    TlsServerConfig.new(
      cert_file: @cert_file.clone,
      key_file: @key_file.clone,
      cert_pem: @cert_pem.clone,
      key_pem: @key_pem.clone,
      alpn: take alpn_copy,
      min_version: @min_version,
      session_cache: @session_cache,
      require_client_cert: @require_client_cert,
      client_ca_file: @client_ca_file.clone,
      client_ca_dir: @client_ca_dir.clone,
      handshake_timeout_ms: @handshake_timeout_ms
    )
  end

  pub def valid? -> Bool
    v = @min_version.to_i64
    return false if v < VER_1_2 || v > VER_1_3
    has_files = !@cert_file.empty? && !@key_file.empty?
    has_mem = !@cert_pem.empty? && !@key_pem.empty?
    return false if !has_files && !has_mem
    if @require_client_cert && @client_ca_file.empty? && @client_ca_dir.empty?
      return false
    end
    true
  end

  def to_native_server_config -> Result[NativeTlsServerConfig, TlsError]
    if !@cert_pem.empty? && !@key_pem.empty?
      NativeTlsServerConfig.from_pem_memory(@cert_pem, @key_pem)
    else
      NativeTlsServerConfig.from_pem_files(@cert_file, @key_file)
    end
  end
end

# Reusable pure-Demantoid TLS 1.3 server acceptor backed by `Shared[NativeTlsServerConfig]`.
pub struct TlsAcceptor
  cfg: Shared[NativeTlsServerConfig]
  handshake_timeout_ms: Int64
  closed: Bool
end

impl Drop for TlsAcceptor
  def drop!
    self.close!
  end
end

impl TlsAcceptor
  pub def bind(config: TlsServerConfig) -> Result[TlsAcceptor, TlsError]
    if !config.valid?
      return Err(TlsError.of("invalid TlsServerConfig (cert/key required, min_version >= TLS 1.2)"))
    end
    ncfg = match config.to_native_server_config
      when Ok(c) then c
      when Err(e) then return Err(e)
    end
    Ok(TlsAcceptor.new(
      cfg: Shared.new(take ncfg),
      handshake_timeout_ms: config.handshake_timeout_ms,
      closed: false
    ))
  end

  pub def from_pem_files(cert_file: StrView, key_file: StrView) -> Result[TlsAcceptor, TlsError]
    TlsAcceptor.bind(TlsServerConfig.from_pem_files(cert_file, key_file))
  end

  pub def from_pem_memory(cert_pem: StrView, key_pem: StrView) -> Result[TlsAcceptor, TlsError]
    TlsAcceptor.bind(TlsServerConfig.from_pem_memory(cert_pem, key_pem))
  end

  pub def shared_config -> Shared[NativeTlsServerConfig]
    @cfg.clone
  end

  pub def accept_fd_shared(
      shared_cfg: Shared[NativeTlsServerConfig],
      handshake_timeout_ms: Int64,
      tcp_fd: Int32
    ) -> Result[TlsStream, TlsError]
    tcp = TcpStream.from_fd(tcp_fd)
    if handshake_timeout_ms > 0
      _ = tcp.set_timeouts!(handshake_timeout_ms, handshake_timeout_ms)
    end
    _ = tcp.set_nodelay!(true)
    scfg = shared_cfg.get
    ns = match NativeTlsStream.accept(take tcp, scfg)
      when Ok(s) then s
      when Err(e) then return Err(e)
    end
    Ok(TlsStream.new(inner: take ns, raw_fd: tcp_fd, closed: false))
  end

  pub def accept_fd(tcp_fd: Int32) -> Result[TlsStream, TlsError]
    return Err(TlsError.of("TlsAcceptor is closed")) if @closed
    TlsAcceptor.accept_fd_shared(@cfg.clone, @handshake_timeout_ms, tcp_fd)
  end

  pub def accept(take stream: TcpStream) -> Result[TlsStream, TlsError]
    return Err(TlsError.of("TlsAcceptor is closed")) if @closed
    fd_val = stream.fd
    if @handshake_timeout_ms > 0
      _ = stream.set_timeouts!(@handshake_timeout_ms, @handshake_timeout_ms)
    end
    _ = stream.set_nodelay!(true)
    scfg = @cfg.get
    ns = match NativeTlsStream.accept(take stream, scfg)
      when Ok(s) then s
      when Err(e) then return Err(e)
    end
    Ok(TlsStream.new(inner: take ns, raw_fd: fd_val, closed: false))
  end

  pub def open? -> Bool
    !@closed
  end

  pub def close!
    @closed = true
  end
end

# ============================================================
# 8. Pure RFC 8446 TLS Record Header Parser & SNI Extension Encoder
# ============================================================

pub struct TlsRecordHeader
  content_type: UInt8
  legacy_version: UInt16
  length: UInt16
end

impl TlsRecordHeader
  pub def content_type_name -> StrView
    ct = @content_type.to_i64
    if ct == 20
      "ChangeCipherSpec"
    elsif ct == 21
      "Alert"
    elsif ct == 22
      "Handshake"
    elsif ct == 23
      "ApplicationData"
    else
      "Unknown"
    end
  end

  pub def version_name -> StrView
    v = @legacy_version.to_i64
    if v == 0x0301
      "TLS 1.0"
    elsif v == 0x0302
      "TLS 1.1"
    elsif v == 0x0303
      "TLS 1.2"
    elsif v == 0x0304
      "TLS 1.3"
    else
      "SSL/Unknown"
    end
  end

  pub def total_size -> Int64
    record_total_size(@length.to_i64)
  end
end

# Parses and validates a 5-byte TLS record header (RFC 8446 §5.1).
pub def parse_record_header(data: Array[UInt8], offset: Int64) -> Result[TlsRecordHeader, ParseError]
  total = data.size.to_int
  if offset < 0 || offset + 5 > total
    return Err(ParseError.at(offset, "TLS record header truncated (need 5 bytes)"))
  end
  ct = data[offset]
  ct_i = ct.to_i64
  if ct_i < 20 || ct_i > 23
    return Err(ParseError.at(offset, "TLS invalid content type: #{ct_i}"))
  end
  ver = (data[offset + 1].to_i64 * 256) + data[offset + 2].to_i64
  if ver < 0x0300 || ver > 0x0304
    return Err(ParseError.at(offset + 1, "TLS unsupported record version: #{ver}"))
  end
  rlen = (data[offset + 3].to_i64 * 256) + data[offset + 4].to_i64
  if rlen < 0 || rlen > MAX_CIPHERTEXT
    return Err(ParseError.at(offset + 3, "TLS record length exceeds RFC 8446 maximum (16640): #{rlen}"))
  end
  Ok(TlsRecordHeader.new(
    content_type: ct,
    legacy_version: ver.to_u16,
    length: rlen.to_u16
  ))
end

# Encodes a validated 5-byte TLS record header.
pub def encode_record_header(ct: UInt8, version: UInt16, length: UInt16) -> Result[Array[UInt8], TlsError]
  ct_i = ct.to_i64
  if ct_i < 20 || ct_i > 23
    return Err(TlsError.of("TLS invalid content type"))
  end
  v_i = version.to_i64
  if v_i < 0x0300 || v_i > 0x0304
    return Err(TlsError.of("TLS invalid record version"))
  end
  l_i = length.to_i64
  if l_i < 0 || l_i > MAX_CIPHERTEXT
    return Err(TlsError.of("TLS record length exceeds RFC 8446 maximum"))
  end
  out = Array[UInt8].with_capacity(5_u64)
  out.push!(ct)
  out.push!(((v_i >> 8) & 255).to_u8)
  out.push!((v_i & 255).to_u8)
  out.push!(((l_i >> 8) & 255).to_u8)
  out.push!((l_i & 255).to_u8)
  Ok(out)
end

# Encodes a TLS SNI extension (RFC 6066 §3, extension_type = 0x0000) for ClientHello.
pub def encode_sni_extension(sni: StrView) -> Result[Array[UInt8], TlsError]
  n = sni.size
  if n <= 0 || n > 255
    return Err(TlsError.of("TLS SNI hostname must be 1..255 bytes"))
  end
  list_len = n + 3
  ext_len = list_len + 2
  out = Array[UInt8].with_capacity((ext_len + 4).to_size)
  out.push!(0_u8)
  out.push!(0_u8)
  out.push!(((ext_len >> 8) & 255).to_u8)
  out.push!((ext_len & 255).to_u8)
  out.push!(((list_len >> 8) & 255).to_u8)
  out.push!((list_len & 255).to_u8)
  out.push!(0_u8)
  out.push!(((n >> 8) & 255).to_u8)
  out.push!((n & 255).to_u8)
  i = 0
  while i < n
    out.push!(sni.byte_at(i))
    i += 1
  end
  Ok(out)
end
