# Demantoid Standard Library — TLS Configuration, RFC 8446 Record Layer Parser (Lean 4 Verified) & Client Architecture

module StdTls

# ============================================================
# TLS Protocol Constants (RFC 5246 / RFC 8446)
# ============================================================

pub const TLS_CT_CHANGE_CIPHER_SPEC: Int64 = 20
pub const TLS_CT_ALERT: Int64 = 21
pub const TLS_CT_HANDSHAKE: Int64 = 22
pub const TLS_CT_APPLICATION_DATA: Int64 = 23

pub const TLS_VER_1_0: Int64 = 0x0301
pub const TLS_VER_1_1: Int64 = 0x0302
pub const TLS_VER_1_2: Int64 = 0x0303
pub const TLS_VER_1_3: Int64 = 0x0304

pub const TLS_MAX_PLAINTEXT: Int64 = 16384
pub const TLS_MAX_CIPHERTEXT: Int64 = 16640

# ============================================================
# Verified RFC 8446 TLS Record Layer Bounds (Lean 4)
# ============================================================

pub verified total def tls_valid_content_type?(ct: Int64) -> res: Bool
  ensures res == (ct >= 20 && ct <= 23)

  ct >= 20 && ct <= 23
end

pub verified total def tls_valid_record_version?(ver: Int64) -> res: Bool
  ensures res == (ver >= 768 && ver <= 772)

  ver >= 768 && ver <= 772
end

pub verified total def tls_valid_record_length?(len: Int64) -> res: Bool
  ensures res == (len >= 0 && len <= 16640)

  len >= 0 && len <= 16640
end

pub verified total def tls_valid_plaintext_length?(len: Int64) -> res: Bool
  ensures res == (len >= 0 && len <= 16384)

  len >= 0 && len <= 16384
end

pub verified total def tls_record_total_size(payload_len: Int64) -> res: Int64
  requires payload_len >= 0 && payload_len <= 16640
  ensures  res == payload_len + 5 && res >= 5 && res <= 16645

  payload_len + 5
end

# ============================================================
# TLS Configuration (SNI, ALPN, Certificate Verification)
# ============================================================

pub struct TlsConfig
  sni: String
  alpn: Array[String]
  verify_peer: Bool
  ca_path: String
  cert_path: String
  key_path: String
  min_version: UInt16
end

pub def tls_config_default(sni: Str) -> TlsConfig
  alpn = Array[String].new
  alpn.push!("http/1.1")
  TlsConfig.new(
    sni: sni.to_string,
    alpn: alpn,
    verify_peer: true,
    ca_path: "",
    cert_path: "",
    key_path: "",
    min_version: 0x0303_u16
  )
end

impl TlsConfig
  pub def with_alpn!(proto: Str)
    @alpn.push!(proto.to_string)
  end

  pub def set_alpn!(protos: Array[String])
    @alpn.clear!
    i = 0
    while i < protos.size.to_int
      @alpn.push!(protos[i].to_string)
      i += 1
    end
  end

  pub def with_ca!(path: Str)
    @ca_path = path.to_string
  end

  pub def with_client_cert!(cert: Str, key: Str)
    @cert_path = cert.to_string
    @key_path = key.to_string
  end

  pub def with_verify!(verify: Bool)
    @verify_peer = verify
  end

  pub def with_min_version!(ver: UInt16)
    @min_version = ver
  end

  pub def clone -> TlsConfig
    alpn_copy = Array[String].new
    i = 0
    while i < @alpn.size.to_int
      alpn_copy.push!(@alpn[i].to_string)
      i += 1
    end
    TlsConfig.new(
      sni: @sni.to_string,
      alpn: alpn_copy,
      verify_peer: @verify_peer,
      ca_path: @ca_path.to_string,
      cert_path: @cert_path.to_string,
      key_path: @key_path.to_string,
      min_version: @min_version
    )
  end

  pub def valid? -> Bool
    return false if @verify_peer && @sni.empty?
    return false if !tls_valid_record_version?(@min_version.to_i64)
    has_cert = !@cert_path.empty?
    has_key = !@key_path.empty?
    return false if has_cert != has_key
    true
  end
end

# ============================================================
# Pure RFC 8446 TLS Record Header Parser & Encoder
# ============================================================

pub struct TlsRecordHeader
  content_type: UInt8
  legacy_version: UInt16
  length: UInt16
end

impl TlsRecordHeader
  pub def content_type_name -> Str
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

  pub def version_name -> Str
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
    tls_record_total_size(@length.to_i64)
  end
end

# Parsea y valida un encabezado de registro TLS de 5 bytes (RFC 8446 §5.1)
pub def tls_parse_record_header(data: Array[UInt8], offset: Int64) -> Result[TlsRecordHeader, String]
  total = data.size.to_int
  if offset < 0 || offset + 5 > total
    return Err("TLS record header truncated (need 5 bytes)")
  end
  ct = data[offset]
  if !tls_valid_content_type?(ct.to_i64)
    return Err("TLS invalid content type: #{ct}")
  end
  ver_hi = data[offset + 1].to_i64
  ver_lo = data[offset + 2].to_i64
  ver = (ver_hi * 256) + ver_lo
  if !tls_valid_record_version?(ver)
    return Err("TLS unsupported record version: #{ver}")
  end
  len_hi = data[offset + 3].to_i64
  len_lo = data[offset + 4].to_i64
  rlen = (len_hi * 256) + len_lo
  if !tls_valid_record_length?(rlen)
    return Err("TLS record length exceeds RFC 8446 maximum (16640): #{rlen}")
  end
  Ok(TlsRecordHeader.new(
      content_type: ct,
      legacy_version: ver.to_u16,
      length: rlen.to_u16
  ))
end

# Codifica un encabezado de registro TLS de 5 bytes validado
pub def tls_encode_record_header(ct: UInt8, version: UInt16, length: UInt16) -> Result[Array[UInt8], String]
  if !tls_valid_content_type?(ct.to_i64)
    return Err("TLS invalid content type")
  end
  if !tls_valid_record_version?(version.to_i64)
    return Err("TLS invalid version")
  end
  if !tls_valid_record_length?(length.to_i64)
    return Err("TLS record length exceeds maximum")
  end
  out = Array[UInt8].with_capacity(5)
  out.push!(ct)
  out.push!(((version.to_i64 >> 8) & 255).to_u8)
  out.push!((version.to_i64 & 255).to_u8)
  out.push!(((length.to_i64 >> 8) & 255).to_u8)
  out.push!((length.to_i64 & 255).to_u8)
  Ok(out)
end

# Codifica una extensión SNI (RFC 6066 §3, extension_type = 0x0000) lista para ClientHello
pub def tls_encode_sni_extension(sni: Str) -> Result[Array[UInt8], String]
  n = sni.size.to_int
  if n <= 0 || n > 255
    return Err("TLS SNI hostname must be 1..255 bytes")
  end
  list_len = n + 3
  ext_len = list_len + 2
  out = Array[UInt8].with_capacity((ext_len + 4).to_size)
  # Extension type: server_name (0x0000)
  out.push!(0_u8)
  out.push!(0_u8)
  # Extension data length
  out.push!(((ext_len >> 8) & 255).to_u8)
  out.push!((ext_len & 255).to_u8)
  # Server Name List length
  out.push!(((list_len >> 8) & 255).to_u8)
  out.push!((list_len & 255).to_u8)
  # NameType: host_name (0x00)
  out.push!(0_u8)
  # HostName length
  out.push!(((n >> 8) & 255).to_u8)
  out.push!((n & 255).to_u8)
  i = 0
  while i < n
    out.push!(sni.byte_at(i))
    i += 1
  end
  Ok(out)
end

# ============================================================
# TlsClient Architecture (Ready for OpenSSL / mbedTLS Backend)
# ============================================================

pub struct TlsClient
  config: TlsConfig
  host: String
  port: Int64
  connected: Bool
end

impl TlsClient
  pub def of(config: TlsConfig, host: Str, port: Int64) -> TlsClient
    TlsClient.new(config: config.clone, host: host.to_string, port: port, connected: false)
  end

  pub def backend_available? -> Bool
    false
  end

  pub def sni -> Str
    @config.sni.as_str
  end

  pub def verify_peer? -> Bool
    @config.verify_peer
  end

  pub def connect! -> Result[Bool, String]
    if !@config.valid?
      return Err("TLS config invalid: verify_peer requires non-empty SNI and paired cert/key")
    end
    if @port < 1 || @port > 65535
      return Err("TLS invalid target port: #{@port}")
    end
    Err("TLS crypto backend not linked for #{@host}:#{@port} (link OpenSSL/mbedTLS via extern_spec to enable encrypted transport)")
  end
end
