# Demantoid Standard Library — TLS 1.2 / 1.3 Client & Server Transport (OpenSSL) + RFC 8446 Record Codec
# Architecture:
#   - Real encrypted client & server transport via system OpenSSL (`libssl` + `libcrypto`)
#   - `TlsStream` implements `Reader`, `Writer` (`std.io`), and deterministic RAII `Drop`
#   - Peer certificate verification (default trust store, custom CA file/dir, SNI, hostname check)
#   - Pure RFC 8446 TLS record header codec & SNI extension encoder + formally verified record size kernel

module StdNetTls

import std.prelude
import std.error
import std.io
import std.net

# ============================================================
# 1. OpenSSL & Runtime C ABI Shims (Audited TCB Boundary)
# ============================================================

extern_spec("ssl", link: "ssl")
  def tls_client_method -> RawPtr as "TLS_client_method"
  def tls_server_method -> RawPtr as "TLS_server_method"
  def ssl_ctx_new(meth: RawPtr) -> RawPtr as "SSL_CTX_new"
  def ssl_ctx_free(ctx: RawPtr) as "SSL_CTX_free"
  def ssl_ctx_set_default_verify_paths(ctx: RawPtr) -> Int32 as "SSL_CTX_set_default_verify_paths"
  def ssl_ctx_load_verify_file(ctx: RawPtr, file: CStr) -> Int32 as "SSL_CTX_load_verify_file"
  def ssl_ctx_load_verify_dir(ctx: RawPtr, dir: CStr) -> Int32 as "SSL_CTX_load_verify_dir"
  def ssl_ctx_set_verify(ctx: RawPtr, mode: Int32, cb: RawPtr) as "SSL_CTX_set_verify"
  def ssl_ctx_ctrl(ctx: RawPtr, cmd: Int32, larg: Int64, parg: RawPtr) -> Int64 as "SSL_CTX_ctrl"
  def ssl_ctx_use_certificate_chain_file(ctx: RawPtr, file: CStr) -> Int32 as "SSL_CTX_use_certificate_chain_file"
  def ssl_ctx_use_private_key_file(ctx: RawPtr, file: CStr, ftype: Int32) -> Int32 as "SSL_CTX_use_PrivateKey_file"
  def ssl_ctx_set_alpn_protos(ctx: RawPtr, protos: RawPtr, len: UInt32) -> Int32 as "SSL_CTX_set_alpn_protos"
  def ssl_new(ctx: RawPtr) -> RawPtr as "SSL_new"
  def ssl_free(s: RawPtr) as "SSL_free"
  def ssl_set_fd(s: RawPtr, fd: Int32) -> Int32 as "SSL_set_fd"
  def ssl_ctrl_sni(s: RawPtr, cmd: Int32, larg: Int64, parg: CStr) -> Int64 as "SSL_ctrl"
  def ssl_set1_host(s: RawPtr, host: CStr) -> Int32 as "SSL_set1_host"
  def ssl_connect(s: RawPtr) -> Int32 as "SSL_connect"
  def ssl_accept(s: RawPtr) -> Int32 as "SSL_accept"
  def ssl_read(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_read"
  def ssl_write(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_write"
  def ssl_shutdown(s: RawPtr) -> Int32 as "SSL_shutdown"
  def ssl_get_version(s: RawPtr) -> CStr as "SSL_get_version"
  def ssl_get_verify_result(s: RawPtr) -> Int64 as "SSL_get_verify_result"
  def ssl_get_error(s: RawPtr, ret: Int32) -> Int32 as "SSL_get_error"
end

extern_spec("crypto", link: "crypto")
  def err_clear_error as "ERR_clear_error"
  def err_get_error -> UInt64 as "ERR_get_error"
  def err_error_string_n(e: UInt64, buf: RawPtr, len: Size) as "ERR_error_string_n"
end

extern_spec("dm_rt")
  def tls_rt_close(fd: Int32) -> Int32 as "dm_fs_close"
end

# ============================================================
# 2. TLS Protocol Constants (RFC 5246 / RFC 8446 / OpenSSL)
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

const SSL_VERIFY_NONE: Int32 = 0_i32
const SSL_VERIFY_PEER: Int32 = 1_i32
const SSL_FILETYPE_PEM: Int32 = 1_i32
const SSL_CTRL_SET_TLSEXT_HOSTNAME: Int32 = 55_i32
const SSL_CTRL_SET_MIN_PROTO_VERSION: Int32 = 123_i32
const TLSEXT_NAMETYPE_HOST_NAME: Int64 = 0
const SSL_ERROR_SYSCALL: Int32 = 5_i32
const SSL_ERROR_ZERO_RETURN: Int32 = 6_i32

# ============================================================
# 3. Verified RFC 8446 Record Size Kernel (Formally Verified)
# ============================================================

pub verified total def record_total_size(payload_len: Int64) -> res: Int64
  requires payload_len >= 0 && payload_len <= 16640
  ensures  res == payload_len + 5 && res >= 5 && res <= 16645

  payload_len + 5
end

# ============================================================
# 4. Private OpenSSL Error & ALPN Helpers
# ============================================================

def openssl_format_err(code: UInt64) -> String
  buf = Array[UInt8].with_capacity(256_u64)
  buf.resize!(256_u64)
  trusted(reason: "buf is resized to 256 bytes for ERR_error_string_n NUL-terminated output") do
    crypto.err_error_string_n(code, buf.as_mut_ptr, 256_u64)
  end
  sb = StringBuf.with_capacity(128)
  i = 0
  while i < 256
    b = buf[i]
    break if b == 0_u8
    sb.push_byte!(b)
    i += 1
  end
  sb.freeze
end

def openssl_last_error(ctx_msg: Str) -> TlsError
  code = trusted(reason: "ERR_get_error reads and pops the thread-local OpenSSL error queue") do
    crypto.err_get_error
  end
  if code == 0_u64
    TlsError.of(ctx_msg)
  else
    detail = openssl_format_err(code)
    TlsError.with_code(code.to_i64, "#{ctx_msg}: #{detail}")
  end
end

def openssl_clear_errors!
  trusted(reason: "ERR_clear_error clears the thread-local OpenSSL error queue") do
    crypto.err_clear_error
  end
end

def close_fd_raw!(fd: Int32)
  if fd >= 0_i32
    trusted(reason: "closing owned POSIX socket fd during TLS cleanup") do
      dm_rt.tls_rt_close(fd)
    end
  end
end

def encode_alpn_wire(protos: Array[String]) -> Result[Array[UInt8], TlsError]
  out = Array[UInt8].new
  n = protos.size.to_int
  i = 0
  while i < n
    p = protos[i].as_str
    plen = p.size.to_int
    if plen <= 0 || plen > 255
      return Err(TlsError.of("TLS ALPN protocol length must be 1..255 bytes"))
    end
    out.push!(plen.to_u8)
    j = 0
    while j < plen
      out.push!(p.byte_at(j))
      j += 1
    end
    i += 1
  end
  Ok(out)
end

# ============================================================
# 5. TLS Configuration (`TlsConfig`)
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
  pub def default(sni: Str) -> TlsConfig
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
      min_version: 0x0303_u16,
      timeout_ms: 10000
    )
  end

  pub def insecure(sni: Str) -> TlsConfig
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
      min_version: 0x0303_u16,
      timeout_ms: 10000
    )
  end

  pub def with_ca_file!(path: Str)
    @ca_file = path.to_string
  end

  pub def with_ca_dir!(path: Str)
    @ca_dir = path.to_string
  end

  pub def with_cert_key!(cert: Str, key: Str)
    @cert_file = cert.to_string
    @key_file = key.to_string
  end

  pub def with_verify!(verify: Bool)
    @verify_peer = verify
  end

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
      alpn_copy.push!(@alpn[i].to_string)
      i += 1
    end
    TlsConfig.new(
      sni: @sni.to_string,
      alpn: take alpn_copy,
      verify_peer: @verify_peer,
      ca_file: @ca_file.to_string,
      ca_dir: @ca_dir.to_string,
      cert_file: @cert_file.to_string,
      key_file: @key_file.to_string,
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
end

# ============================================================
# 6. TlsStream (OpenSSL TLS 1.2/1.3 `Reader` + `Writer` + `Drop`)
# ============================================================

pub struct TlsStream
  ctx: RawPtr
  ssl: RawPtr
  fd: Int32
  closed: Bool
end

impl Drop for TlsStream
  def drop!
    close!
  end
end

impl Reader for TlsStream
  pub def read!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, IoError]
    return Err(IoError.invalid("tls read on closed stream")) if @closed || Ffi.null?(@ssl)
    if max_len <= 0
      buf.resize!(0_u64)
      return Ok(0)
    end
    want = if max_len > 2147483647 then 2147483647 else max_len end
    buf.resize!(want.to_size)
    want32: Int32 = want
    openssl_clear_errors!()
    n = trusted(reason: "buf is resized to want bytes and @ssl is an active OpenSSL handle") do
      ssl.ssl_read(@ssl, buf.as_mut_ptr, want32)
    end
    if n > 0_i32
      buf.resize!(n.to_i64.to_size)
      return Ok(n.to_i64)
    end
    buf.resize!(0_u64)
    if n == 0_i32
      return Ok(0)
    end
    ssl_err = trusted(reason: "SSL_get_error inspects result of SSL_read on active handle") do
      ssl.ssl_get_error(@ssl, n)
    end
    if ssl_err == SSL_ERROR_ZERO_RETURN
      return Ok(0)
    end
    q_err = trusted(reason: "ERR_get_error checks OpenSSL error queue after SSL_read") do
      crypto.err_get_error
    end
    if ssl_err == SSL_ERROR_SYSCALL && q_err == 0_u64
      return Ok(0)
    end
    if q_err != 0_u64
      msg = openssl_format_err(q_err)
      return Err(IoError.other("tls read failed: #{msg}"))
    end
    Err(IoError.other("tls read failed (ssl_err=#{ssl_err.to_i64})"))
  end
end

impl Writer for TlsStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("tls write on closed stream")) if @closed || Ffi.null?(@ssl)
    len = data.size.to_i64
    return Ok(0) if len == 0
    chunk = if len > 2147483647 then 2147483647 else len end
    chunk32: Int32 = chunk
    openssl_clear_errors!()
    n = trusted(reason: "data.as_ptr points to at least chunk valid bytes and @ssl is an active OpenSSL handle") do
      ssl.ssl_write(@ssl, data.as_ptr, chunk32)
    end
    if n > 0_i32
      return Ok(n.to_i64)
    end
    err = openssl_last_error("tls write failed")
    Err(IoError.other(err.detail.as_str))
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("tls flush on closed stream")) if @closed || Ffi.null?(@ssl)
    Ok(Unit)
  end
end

impl TlsStream
  # Connects a TLS 1.2 / 1.3 client to `host:port` using `config`.
  pub def connect(host: Str, port: Int64, config: TlsConfig) -> Result[TlsStream, TlsError]
    if !config.valid?
      return Err(TlsError.of("TLS config invalid: check min_version and paired cert/key files"))
    end
    if port < 1 || port > 65535
      return Err(TlsError.of("TLS invalid target port: #{port}"))
    end

    tcp_res = TcpStream.connect_timeout(host, port, config.timeout_ms)
    if tcp_res.err?
      e = tcp_res.unwrap_err
      return Err(TlsError.with_code(e.os_code.to_i64, "TLS TCP connect failed: #{e.detail}"))
    end
    tcp = tcp_res.unwrap
    if config.timeout_ms > 0
      _ = tcp.set_timeouts!(config.timeout_ms, config.timeout_ms)
    end
    _ = tcp.set_nodelay!(true)
    raw_fd = tcp.into_raw_fd!

    openssl_clear_errors!()
    meth = trusted(reason: "TLS_client_method returns static OpenSSL client SSL_METHOD") do
      ssl.tls_client_method
    end
    if Ffi.null?(meth)
      close_fd_raw!(raw_fd)
      return Err(openssl_last_error("TLS_client_method failed"))
    end

    ctx = trusted(reason: "SSL_CTX_new allocates OpenSSL context from valid SSL_METHOD") do
      ssl.ssl_ctx_new(meth)
    end
    if Ffi.null?(ctx)
      close_fd_raw!(raw_fd)
      return Err(openssl_last_error("SSL_CTX_new failed"))
    end

    min_ver = config.min_version.to_i64
    _ = trusted(reason: "SSL_CTX_ctrl sets minimum TLS protocol version on valid SSL_CTX") do
      ssl.ssl_ctx_ctrl(ctx, SSL_CTRL_SET_MIN_PROTO_VERSION, min_ver, Ffi.null)
    end

    if config.verify_peer
      trusted(reason: "SSL_CTX_set_verify enables SSL_VERIFY_PEER on valid SSL_CTX") do
        ssl.ssl_ctx_set_verify(ctx, SSL_VERIFY_PEER, Ffi.null)
      end
      has_custom_ca = false
      if !config.ca_file.empty?
        has_custom_ca = true
        rc_ca = trusted(reason: "SSL_CTX_load_verify_file loads PEM CA bundle from NUL-terminated path") do
          ssl.ssl_ctx_load_verify_file(ctx, config.ca_file.as_cstr)
        end
        if rc_ca != 1_i32
          err = openssl_last_error("SSL_CTX_load_verify_file('#{config.ca_file}') failed")
          trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
          close_fd_raw!(raw_fd)
          return Err(err)
        end
      end
      if !config.ca_dir.empty?
        has_custom_ca = true
        rc_dir = trusted(reason: "SSL_CTX_load_verify_dir loads CA directory from NUL-terminated path") do
          ssl.ssl_ctx_load_verify_dir(ctx, config.ca_dir.as_cstr)
        end
        if rc_dir != 1_i32
          err = openssl_last_error("SSL_CTX_load_verify_dir('#{config.ca_dir}') failed")
          trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
          close_fd_raw!(raw_fd)
          return Err(err)
        end
      end
      if !has_custom_ca
        rc_def = trusted(reason: "SSL_CTX_set_default_verify_paths loads system CA store") do
          ssl.ssl_ctx_set_default_verify_paths(ctx)
        end
        if rc_def != 1_i32
          err = openssl_last_error("SSL_CTX_set_default_verify_paths failed")
          trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
          close_fd_raw!(raw_fd)
          return Err(err)
        end
      end
    else
      trusted(reason: "SSL_CTX_set_verify disables peer verification when config.verify_peer is false") do
        ssl.ssl_ctx_set_verify(ctx, SSL_VERIFY_NONE, Ffi.null)
      end
    end

    if !config.cert_file.empty? && !config.key_file.empty?
      rc_cert = trusted(reason: "SSL_CTX_use_certificate_chain_file loads client PEM cert") do
        ssl.ssl_ctx_use_certificate_chain_file(ctx, config.cert_file.as_cstr)
      end
      if rc_cert != 1_i32
        err = openssl_last_error("SSL_CTX_use_certificate_chain_file('#{config.cert_file}') failed")
        trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
        close_fd_raw!(raw_fd)
        return Err(err)
      end
      rc_key = trusted(reason: "SSL_CTX_use_PrivateKey_file loads client PEM key") do
        ssl.ssl_ctx_use_private_key_file(ctx, config.key_file.as_cstr, SSL_FILETYPE_PEM)
      end
      if rc_key != 1_i32
        err = openssl_last_error("SSL_CTX_use_PrivateKey_file('#{config.key_file}') failed")
        trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
        close_fd_raw!(raw_fd)
        return Err(err)
      end
    end

    if !config.alpn.empty?
      alpn_res = encode_alpn_wire(config.alpn)
      if alpn_res.err?
        trusted(reason: "freeing SSL_CTX on ALPN encode error") do ssl.ssl_ctx_free(ctx) end
        close_fd_raw!(raw_fd)
        return Err(alpn_res.unwrap_err)
      end
      wire = alpn_res.unwrap
      rc_alpn = trusted(reason: "SSL_CTX_set_alpn_protos reads wire.size valid bytes from wire.as_ptr") do
        ssl.ssl_ctx_set_alpn_protos(ctx, wire.as_ptr, wire.size.to_u32)
      end
      if rc_alpn != 0_i32
        err = openssl_last_error("SSL_CTX_set_alpn_protos failed")
        trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
        close_fd_raw!(raw_fd)
        return Err(err)
      end
    end

    s = trusted(reason: "SSL_new creates SSL session object from valid SSL_CTX") do
      ssl.ssl_new(ctx)
    end
    if Ffi.null?(s)
      err = openssl_last_error("SSL_new failed")
      trusted(reason: "freeing SSL_CTX on error path") do ssl.ssl_ctx_free(ctx) end
      close_fd_raw!(raw_fd)
      return Err(err)
    end

    rc_fd = trusted(reason: "SSL_set_fd attaches valid POSIX socket fd to SSL session") do
      ssl.ssl_set_fd(s, raw_fd)
    end
    if rc_fd != 1_i32
      err = openssl_last_error("SSL_set_fd failed")
      trusted(reason: "freeing SSL and SSL_CTX on error path") do
        ssl.ssl_free(s)
        ssl.ssl_ctx_free(ctx)
      end
      close_fd_raw!(raw_fd)
      return Err(err)
    end

    sni_str = if config.sni.empty? then host.to_string else config.sni.to_string end
    if !sni_str.empty?
      _ = trusted(reason: "SSL_ctrl sets SNI hostname using NUL-terminated CStr") do
        ssl.ssl_ctrl_sni(s, SSL_CTRL_SET_TLSEXT_HOSTNAME, TLSEXT_NAMETYPE_HOST_NAME, sni_str.as_cstr)
      end
      if config.verify_peer
        rc_host = trusted(reason: "SSL_set1_host configures expected certificate hostname") do
          ssl.ssl_set1_host(s, sni_str.as_cstr)
        end
        if rc_host != 1_i32
          err = openssl_last_error("SSL_set1_host('#{sni_str}') failed")
          trusted(reason: "freeing SSL and SSL_CTX on error path") do
            ssl.ssl_free(s)
            ssl.ssl_ctx_free(ctx)
          end
          close_fd_raw!(raw_fd)
          return Err(err)
        end
      end
    end

    rc_conn = trusted(reason: "SSL_connect performs TLS client handshake on valid SSL handle") do
      ssl.ssl_connect(s)
    end
    if rc_conn != 1_i32
      err = openssl_last_error("TLS handshake failed for #{host}:#{port}")
      trusted(reason: "freeing SSL and SSL_CTX on handshake error") do
        ssl.ssl_free(s)
        ssl.ssl_ctx_free(ctx)
      end
      close_fd_raw!(raw_fd)
      return Err(err)
    end

    if config.verify_peer
      vr = trusted(reason: "SSL_get_verify_result returns X509_V_OK (0) on verified peer cert") do
        ssl.ssl_get_verify_result(s)
      end
      if vr != 0
        trusted(reason: "shutting down and freeing SSL after verification failure") do
          ssl.ssl_shutdown(s)
          ssl.ssl_free(s)
          ssl.ssl_ctx_free(ctx)
        end
        close_fd_raw!(raw_fd)
        return Err(TlsError.with_code(vr, "TLS peer certificate verification failed (X509_V_ERR=#{vr})"))
      end
    end

    Ok(TlsStream.new(ctx: ctx, ssl: s, fd: raw_fd, closed: false))
  end

  pub def connect_default(host: Str, port: Int64) -> Result[TlsStream, TlsError]
    cfg = TlsConfig.default(host)
    TlsStream.connect(host, port, cfg)
  end

  # Performs a TLS server handshake on an accepted `tcp_fd` (takes ownership of `tcp_fd`).
  pub def accept(tcp_fd: Int32, cert_file: Str, key_file: Str) -> Result[TlsStream, TlsError]
    if tcp_fd < 0_i32
      return Err(TlsError.of("TLS accept: invalid socket fd"))
    end
    if cert_file.empty? || key_file.empty?
      close_fd_raw!(tcp_fd)
      return Err(TlsError.of("TLS accept: cert_file and key_file are required"))
    end

    openssl_clear_errors!()
    meth = trusted(reason: "TLS_server_method returns static OpenSSL server SSL_METHOD") do
      ssl.tls_server_method
    end
    if Ffi.null?(meth)
      close_fd_raw!(tcp_fd)
      return Err(openssl_last_error("TLS_server_method failed"))
    end

    ctx = trusted(reason: "SSL_CTX_new allocates OpenSSL server context") do
      ssl.ssl_ctx_new(meth)
    end
    if Ffi.null?(ctx)
      close_fd_raw!(tcp_fd)
      return Err(openssl_last_error("SSL_CTX_new (server) failed"))
    end

    _ = trusted(reason: "SSL_CTX_ctrl enforces TLS 1.2+ minimum on server SSL_CTX") do
      ssl.ssl_ctx_ctrl(ctx, SSL_CTRL_SET_MIN_PROTO_VERSION, VER_1_2, Ffi.null)
    end

    cert_owned = cert_file.to_string
    key_owned = key_file.to_string
    rc_cert = trusted(reason: "SSL_CTX_use_certificate_chain_file loads server PEM certificate") do
      ssl.ssl_ctx_use_certificate_chain_file(ctx, cert_owned.as_cstr)
    end
    if rc_cert != 1_i32
      err = openssl_last_error("SSL_CTX_use_certificate_chain_file('#{cert_file}') failed")
      trusted(reason: "freeing server SSL_CTX on cert load failure") do ssl.ssl_ctx_free(ctx) end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    rc_key = trusted(reason: "SSL_CTX_use_PrivateKey_file loads server PEM private key") do
      ssl.ssl_ctx_use_private_key_file(ctx, key_owned.as_cstr, SSL_FILETYPE_PEM)
    end
    if rc_key != 1_i32
      err = openssl_last_error("SSL_CTX_use_PrivateKey_file('#{key_file}') failed")
      trusted(reason: "freeing server SSL_CTX on key load failure") do ssl.ssl_ctx_free(ctx) end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    s = trusted(reason: "SSL_new creates server SSL session object") do
      ssl.ssl_new(ctx)
    end
    if Ffi.null?(s)
      err = openssl_last_error("SSL_new (server) failed")
      trusted(reason: "freeing server SSL_CTX on error") do ssl.ssl_ctx_free(ctx) end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    rc_fd = trusted(reason: "SSL_set_fd binds accepted socket fd to server SSL session") do
      ssl.ssl_set_fd(s, tcp_fd)
    end
    if rc_fd != 1_i32
      err = openssl_last_error("SSL_set_fd (server) failed")
      trusted(reason: "freeing server SSL and SSL_CTX on error") do
        ssl.ssl_free(s)
        ssl.ssl_ctx_free(ctx)
      end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    rc_acc = trusted(reason: "SSL_accept performs TLS server handshake on valid SSL handle") do
      ssl.ssl_accept(s)
    end
    if rc_acc != 1_i32
      err = openssl_last_error("TLS server handshake (SSL_accept) failed")
      trusted(reason: "freeing server SSL and SSL_CTX on handshake error") do
        ssl.ssl_free(s)
        ssl.ssl_ctx_free(ctx)
      end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    Ok(TlsStream.new(ctx: ctx, ssl: s, fd: tcp_fd, closed: false))
  end

  # Consumes an accepted `TcpStream` and upgrades it to a server `TlsStream`.
  pub def accept_stream(take stream: TcpStream, cert_file: Str, key_file: Str) -> Result[TlsStream, TlsError]
    raw_fd = stream.into_raw_fd!
    TlsStream.accept(raw_fd, cert_file, key_file)
  end

  pub def read_all! -> Result[Array[UInt8], IoError]
    return Err(IoError.invalid("tls read_all on closed stream")) if @closed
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
    return Err(IoError.invalid("tls write_all on closed stream")) if @closed
    total = data.size.to_i64
    return Ok(Unit) if total == 0
    written = 0
    while written < total
      slice = data.slice(written.to_size, data.size)
      n = try write!(slice)
      if n <= 0
        return Err(IoError.new_kind(IoErrorKind::BrokenPipe, "tls write_all returned 0 bytes"))
      end
      written += n
    end
    Ok(Unit)
  end

  pub def write_all_str!(s: Str) -> Result[Unit, IoError]
    write_all!(s.as_bytes)
  end

  pub def protocol_version -> String
    return "closed" if @closed || Ffi.null?(@ssl)
    cstr = trusted(reason: "SSL_get_version returns static NUL-terminated protocol version string") do
      ssl.ssl_get_version(@ssl)
    end
    Ffi.from_cstr(cstr)
  end

  pub def fd -> Int32
    @fd
  end

  pub def open? -> Bool
    !@closed && @fd >= 0_i32 && !Ffi.null?(@ssl)
  end

  pub def close!
    return if @closed
    @closed = true
    if !Ffi.null?(@ssl)
      trusted(reason: "TlsStream::close! sends TLS close_notify and frees OpenSSL SSL handle once") do
        ssl.ssl_shutdown(@ssl)
        ssl.ssl_free(@ssl)
      end
      @ssl = Ffi.null
    end
    if !Ffi.null?(@ctx)
      trusted(reason: "TlsStream::close! frees OpenSSL SSL_CTX handle once") do
        ssl.ssl_ctx_free(@ctx)
      end
      @ctx = Ffi.null
    end
    if @fd >= 0_i32
      close_fd_raw!(@fd)
      @fd = -1_i32
    end
  end
end

# ============================================================
# 7. Pure RFC 8446 TLS Record Header Parser & SNI Extension Encoder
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
pub def encode_sni_extension(sni: Str) -> Result[Array[UInt8], TlsError]
  n = sni.size.to_int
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
