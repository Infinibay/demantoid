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
import std.os.ffi

# ============================================================
# 1. OpenSSL & Runtime C ABI Shims (Audited TCB Boundary)
# ============================================================

#[cfg(unix)]
extern_spec("ssl", link: "ssl", allocator: :custom(free: "SSL_free"))
  def tls_client_method -> borrows_static RawPtr as "TLS_client_method"
  def tls_server_method -> borrows_static RawPtr as "TLS_server_method"
  def ssl_ctx_new(meth: RawPtr) -> RawPtr as "SSL_CTX_new"
  def ssl_ctx_free(ctx: RawPtr) as "SSL_CTX_free"
  def ssl_ctx_set_default_verify_paths(ctx: RawPtr) -> Int32 as "SSL_CTX_set_default_verify_paths"
  def ssl_ctx_load_verify_file(ctx: RawPtr, file: ffi.CStr) -> Int32 as "SSL_CTX_load_verify_file"
  def ssl_ctx_load_verify_dir(ctx: RawPtr, dir: ffi.CStr) -> Int32 as "SSL_CTX_load_verify_dir"
  def ssl_ctx_set_verify(ctx: RawPtr, mode: Int32, cb: RawPtr) as "SSL_CTX_set_verify"
  def ssl_ctx_ctrl(ctx: RawPtr, cmd: Int32, larg: Int64, parg: RawPtr) -> Int64 as "SSL_CTX_ctrl"
  def ssl_ctx_use_certificate_chain_file(ctx: RawPtr, file: ffi.CStr) -> Int32 as "SSL_CTX_use_certificate_chain_file"
  def ssl_ctx_use_private_key_file(ctx: RawPtr, file: ffi.CStr, ftype: Int32) -> Int32 as "SSL_CTX_use_PrivateKey_file"
  def ssl_ctx_use_certificate(ctx: RawPtr, x: RawPtr) -> Int32 as "SSL_CTX_use_certificate"
  def ssl_ctx_use_private_key(ctx: RawPtr, pkey: RawPtr) -> Int32 as "SSL_CTX_use_PrivateKey"
  def ssl_ctx_check_private_key(ctx: RawPtr) -> Int32 as "SSL_CTX_check_private_key"
  def ssl_ctx_set_session_id_context(ctx: RawPtr, sid_ctx: RawPtr, sid_ctx_len: UInt32) -> Int32 as "SSL_CTX_set_session_id_context"
  def ssl_ctx_set_alpn_protos(ctx: RawPtr, protos: RawPtr, len: UInt32) -> Int32 as "SSL_CTX_set_alpn_protos"
  def ssl_ctx_set_alpn_select_cb(ctx: RawPtr, cb: Fn(RawPtr, RawPtr, RawPtr, RawPtr, UInt32, RawPtr) -> Int32, arg: RawPtr) as "SSL_CTX_set_alpn_select_cb"
  def ssl_select_next_proto(out: RawPtr, outlen: RawPtr, server: RawPtr, server_len: UInt32, client: RawPtr, client_len: UInt32) -> Int32 as "SSL_select_next_proto"
  def ssl_new(ctx: RawPtr) -> RawPtr as "SSL_new"
  def ssl_free(s: RawPtr) as "SSL_free"
  def ssl_set_fd(s: RawPtr, fd: Int32) -> Int32 as "SSL_set_fd"
  def ssl_ctrl_sni(s: RawPtr, cmd: Int32, larg: Int64, parg: ffi.CStr) -> Int64 as "SSL_ctrl"
  def ssl_set1_host(s: RawPtr, host: ffi.CStr) -> Int32 as "SSL_set1_host"
  def ssl_get0_param(s: RawPtr) -> RawPtr as "SSL_get0_param"
  def ssl_connect(s: RawPtr) -> Int32 as "SSL_connect"
  def ssl_accept(s: RawPtr) -> Int32 as "SSL_accept"
  def ssl_read(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_read"
  def ssl_write(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_write"
  def ssl_shutdown(s: RawPtr) -> Int32 as "SSL_shutdown"
  def ssl_get_version(s: RawPtr) -> ffi.CStr as "SSL_get_version"
  def ssl_get1_peer_certificate(s: RawPtr) -> RawPtr as "SSL_get1_peer_certificate"
  def ssl_get_verify_result(s: RawPtr) -> Int64 as "SSL_get_verify_result"
  def ssl_get_error(s: RawPtr, ret: Int32) -> Int32 as "SSL_get_error"
end

#[cfg(windows)]
extern_spec("ssl", link: "libssl", allocator: :custom(free: "SSL_free"))
  def tls_client_method -> borrows_static RawPtr as "TLS_client_method"
  def tls_server_method -> borrows_static RawPtr as "TLS_server_method"
  def ssl_ctx_new(meth: RawPtr) -> RawPtr as "SSL_CTX_new"
  def ssl_ctx_free(ctx: RawPtr) as "SSL_CTX_free"
  def ssl_ctx_set_default_verify_paths(ctx: RawPtr) -> Int32 as "SSL_CTX_set_default_verify_paths"
  def ssl_ctx_load_verify_file(ctx: RawPtr, file: ffi.CStr) -> Int32 as "SSL_CTX_load_verify_file"
  def ssl_ctx_load_verify_dir(ctx: RawPtr, dir: ffi.CStr) -> Int32 as "SSL_CTX_load_verify_dir"
  def ssl_ctx_set_verify(ctx: RawPtr, mode: Int32, cb: RawPtr) as "SSL_CTX_set_verify"
  def ssl_ctx_ctrl(ctx: RawPtr, cmd: Int32, larg: Int32, parg: RawPtr) -> Int32 as "SSL_CTX_ctrl"
  def ssl_ctx_use_certificate_chain_file(ctx: RawPtr, file: ffi.CStr) -> Int32 as "SSL_CTX_use_certificate_chain_file"
  def ssl_ctx_use_private_key_file(ctx: RawPtr, file: ffi.CStr, ftype: Int32) -> Int32 as "SSL_CTX_use_PrivateKey_file"
  def ssl_ctx_use_certificate(ctx: RawPtr, x: RawPtr) -> Int32 as "SSL_CTX_use_certificate"
  def ssl_ctx_use_private_key(ctx: RawPtr, pkey: RawPtr) -> Int32 as "SSL_CTX_use_PrivateKey"
  def ssl_ctx_check_private_key(ctx: RawPtr) -> Int32 as "SSL_CTX_check_private_key"
  def ssl_ctx_set_session_id_context(ctx: RawPtr, sid_ctx: RawPtr, sid_ctx_len: UInt32) -> Int32 as "SSL_CTX_set_session_id_context"
  def ssl_ctx_set_alpn_protos(ctx: RawPtr, protos: RawPtr, len: UInt32) -> Int32 as "SSL_CTX_set_alpn_protos"
  def ssl_ctx_set_alpn_select_cb(ctx: RawPtr, cb: Fn(RawPtr, RawPtr, RawPtr, RawPtr, UInt32, RawPtr) -> Int32, arg: RawPtr) as "SSL_CTX_set_alpn_select_cb"
  def ssl_select_next_proto(out: RawPtr, outlen: RawPtr, server: RawPtr, server_len: UInt32, client: RawPtr, client_len: UInt32) -> Int32 as "SSL_select_next_proto"
  def ssl_new(ctx: RawPtr) -> RawPtr as "SSL_new"
  def ssl_free(s: RawPtr) as "SSL_free"
  def ssl_set_fd(s: RawPtr, fd: Int32) -> Int32 as "SSL_set_fd"
  def ssl_ctrl_sni(s: RawPtr, cmd: Int32, larg: Int32, parg: ffi.CStr) -> Int32 as "SSL_ctrl"
  def ssl_set1_host(s: RawPtr, host: ffi.CStr) -> Int32 as "SSL_set1_host"
  def ssl_get0_param(s: RawPtr) -> RawPtr as "SSL_get0_param"
  def ssl_connect(s: RawPtr) -> Int32 as "SSL_connect"
  def ssl_accept(s: RawPtr) -> Int32 as "SSL_accept"
  def ssl_read(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_read"
  def ssl_write(s: RawPtr, buf: RawPtr, num: Int32) -> Int32 as "SSL_write"
  def ssl_shutdown(s: RawPtr) -> Int32 as "SSL_shutdown"
  def ssl_get_version(s: RawPtr) -> ffi.CStr as "SSL_get_version"
  def ssl_get1_peer_certificate(s: RawPtr) -> RawPtr as "SSL_get1_peer_certificate"
  def ssl_get_verify_result(s: RawPtr) -> Int32 as "SSL_get_verify_result"
  def ssl_get_error(s: RawPtr, ret: Int32) -> Int32 as "SSL_get_error"
end

#[cfg(unix)]
extern_spec("crypto", link: "crypto", allocator: :custom(free: "OPENSSL_free"))
  def err_clear_error as "ERR_clear_error"
  def err_get_error -> UInt64 as "ERR_get_error"
  def err_error_string_n(e: UInt64, buf: RawPtr, len: Size) as "ERR_error_string_n"
  def bio_new_mem_buf(buf: RawPtr, len: Int32) -> RawPtr as "BIO_new_mem_buf"
  def bio_free(b: RawPtr) -> Int32 as "BIO_free"
  def pem_read_bio_x509(bp: RawPtr, x: RawPtr, cb: RawPtr, u: RawPtr) -> RawPtr as "PEM_read_bio_X509"
  def pem_read_bio_private_key(bp: RawPtr, x: RawPtr, cb: RawPtr, u: RawPtr) -> RawPtr as "PEM_read_bio_PrivateKey"
  def x509_free(a: RawPtr) as "X509_free"
  def evp_pkey_free(pkey: RawPtr) as "EVP_PKEY_free"
  def x509_verify_param_set1_ip_asc(param: RawPtr, ipasc: ffi.CStr) -> Int32 as "X509_VERIFY_PARAM_set1_ip_asc"
end

#[cfg(windows)]
extern_spec("crypto", link: "libcrypto", allocator: :custom(free: "OPENSSL_free"))
  def err_clear_error as "ERR_clear_error"
  def err_get_error -> UInt32 as "ERR_get_error"
  def err_error_string_n(e: UInt32, buf: RawPtr, len: Size) as "ERR_error_string_n"
  def bio_new_mem_buf(buf: RawPtr, len: Int32) -> RawPtr as "BIO_new_mem_buf"
  def bio_free(b: RawPtr) -> Int32 as "BIO_free"
  def pem_read_bio_x509(bp: RawPtr, x: RawPtr, cb: RawPtr, u: RawPtr) -> RawPtr as "PEM_read_bio_X509"
  def pem_read_bio_private_key(bp: RawPtr, x: RawPtr, cb: RawPtr, u: RawPtr) -> RawPtr as "PEM_read_bio_PrivateKey"
  def x509_free(a: RawPtr) as "X509_free"
  def evp_pkey_free(pkey: RawPtr) as "EVP_PKEY_free"
  def x509_verify_param_set1_ip_asc(param: RawPtr, ipasc: ffi.CStr) -> Int32 as "X509_VERIFY_PARAM_set1_ip_asc"
end

#[cfg(unix)]
def call_ssl_ctx_ctrl(ctx: RawPtr, cmd: Int32, larg: Int64, parg: RawPtr) -> Int64
  trusted(reason: "Unix LP64 OpenSSL SSL_CTX_ctrl takes C long (64-bit)") do
    ssl.ssl_ctx_ctrl(ctx, cmd, larg, parg)
  end
end

#[cfg(windows)]
def call_ssl_ctx_ctrl(ctx: RawPtr, cmd: Int32, larg: Int64, parg: RawPtr) -> Int64
  l32: Int32 = larg
  trusted(reason: "Windows LLP64 OpenSSL SSL_CTX_ctrl takes C long (32-bit)") do
    ssl.ssl_ctx_ctrl(ctx, cmd, l32, parg).to_i64
  end
end

#[cfg(unix)]
def call_ssl_ctrl_sni(s: RawPtr, cmd: Int32, larg: Int64, parg: ffi.CStr) -> Int64
  trusted(reason: "Unix LP64 OpenSSL SSL_ctrl takes C long (64-bit)") do
    ssl.ssl_ctrl_sni(s, cmd, larg, parg)
  end
end

#[cfg(windows)]
def call_ssl_ctrl_sni(s: RawPtr, cmd: Int32, larg: Int64, parg: ffi.CStr) -> Int64
  l32: Int32 = larg
  trusted(reason: "Windows LLP64 OpenSSL SSL_ctrl takes C long (32-bit)") do
    ssl.ssl_ctrl_sni(s, cmd, l32, parg).to_i64
  end
end

#[cfg(unix)]
def call_ssl_get_verify_result(s: RawPtr) -> Int64
  trusted(reason: "Unix LP64 OpenSSL SSL_get_verify_result returns C long (64-bit)") do
    ssl.ssl_get_verify_result(s)
  end
end

#[cfg(windows)]
def call_ssl_get_verify_result(s: RawPtr) -> Int64
  trusted(reason: "Windows LLP64 OpenSSL SSL_get_verify_result returns C long (32-bit)") do
    ssl.ssl_get_verify_result(s).to_i64
  end
end

#[cfg(unix)]
def call_err_get_error -> UInt64
  trusted(reason: "Unix LP64 OpenSSL ERR_get_error returns unsigned long (64-bit)") do
    crypto.err_get_error
  end
end

#[cfg(windows)]
def call_err_get_error -> UInt64
  trusted(reason: "Windows LLP64 OpenSSL ERR_get_error returns unsigned long (32-bit)") do
    crypto.err_get_error.to_u64
  end
end

#[cfg(unix)]
def call_err_error_string_n(code: UInt64, buf: RawPtr, len: Size)
  trusted(reason: "Unix LP64 OpenSSL ERR_error_string_n takes unsigned long (64-bit)") do
    crypto.err_error_string_n(code, buf, len)
  end
end

#[cfg(windows)]
def call_err_error_string_n(code: UInt64, buf: RawPtr, len: Size)
  c32: UInt32 = code.to_u32
  trusted(reason: "Windows LLP64 OpenSSL ERR_error_string_n takes unsigned long (32-bit)") do
    crypto.err_error_string_n(c32, buf, len)
  end
end

extern_spec("dm_rt")
  def tls_rt_close(fd: Int32) -> Int32 as "dm_net_close"
  def tls_rt_set_timeouts(fd: Int32, read_ms: Int32, write_ms: Int32) -> Int32 as "dm_net_set_timeouts"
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
const SSL_VERIFY_FAIL_IF_NO_PEER_CERT: Int32 = 2_i32
const SSL_FILETYPE_PEM: Int32 = 1_i32
const SSL_CTRL_EXTRA_CHAIN_CERT: Int32 = 14_i32
const SSL_CTRL_MODE: Int32 = 33_i32
const SSL_MODE_AUTO_RETRY: Int64 = 4
const SSL_CTRL_SET_SESS_CACHE_MODE: Int32 = 44_i32
const SSL_SESS_CACHE_SERVER: Int64 = 2
const SSL_CTRL_SET_TLSEXT_HOSTNAME: Int32 = 55_i32
const SSL_CTRL_SET_MIN_PROTO_VERSION: Int32 = 123_i32
const TLSEXT_NAMETYPE_HOST_NAME: Int64 = 0
const SSL_ERROR_WANT_READ: Int32 = 2_i32
const SSL_ERROR_WANT_WRITE: Int32 = 3_i32
const SSL_ERROR_SYSCALL: Int32 = 5_i32
const SSL_ERROR_ZERO_RETURN: Int32 = 6_i32
const SSL_TLSEXT_ERR_OK: Int32 = 0_i32
const SSL_TLSEXT_ERR_NOACK: Int32 = 3_i32
const OPENSSL_NPN_NEGOTIATED: Int32 = 1_i32
const SSL_WANT_IO_MAX_RETRIES: Int64 = 64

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
  call_err_error_string_n(code, buf.as_mut_ptr, 256_u64)
  mut sb = String.with_capacity(128)
  i = 0
  while i < 256
    b = buf[i]
    break if b == 0_u8
    sb.push_byte!(b)
    i += 1
  end
  sb
end

def openssl_last_error(ctx_msg: StrView) -> TlsError
  code = call_err_get_error()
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

# SAFETY (L10 + H3): OpenSSL's `SSL_select_next_proto` stores a pointer into `proto` into `*out`,
# which OpenSSL reads AFTER this callback returns. Therefore `proto` MUST remain a compile-time
# string literal (`DM_TAG_STATIC`, immutable static storage), NEVER a local/SSO/heap string!
#[extern_c(no_unwind)]
def alpn_select_http11(s: RawPtr, out: RawPtr, outlen: RawPtr, in_p: RawPtr, inlen: UInt32, arg: RawPtr) -> Int32
  _ = s
  _ = arg
  proto = "\x08http/1.1"
  rc = trusted(reason: "SSL_select_next_proto selects http/1.1 from static ALPN wire bytes") do
    ssl.ssl_select_next_proto(out, outlen, proto.as_bytes.as_ptr, 9_u32, in_p, inlen)
  end
  if rc == OPENSSL_NPN_NEGOTIATED then SSL_TLSEXT_ERR_OK else SSL_TLSEXT_ERR_NOACK end
end

#[extern_c(no_unwind)]
def alpn_select_h2_http11(s: RawPtr, out: RawPtr, outlen: RawPtr, in_p: RawPtr, inlen: UInt32, arg: RawPtr) -> Int32
  _ = s
  _ = arg
  proto = "\x02h2\x08http/1.1"
  rc = trusted(reason: "SSL_select_next_proto selects h2 or http/1.1 from static ALPN wire bytes") do
    ssl.ssl_select_next_proto(out, outlen, proto.as_bytes.as_ptr, 12_u32, in_p, inlen)
  end
  if rc == OPENSSL_NPN_NEGOTIATED then SSL_TLSEXT_ERR_OK else SSL_TLSEXT_ERR_NOACK end
end

#[extern_c(no_unwind)]
def alpn_select_h2(s: RawPtr, out: RawPtr, outlen: RawPtr, in_p: RawPtr, inlen: UInt32, arg: RawPtr) -> Int32
  _ = s
  _ = arg
  proto = "\x02h2"
  rc = trusted(reason: "SSL_select_next_proto selects h2 from static ALPN wire bytes") do
    ssl.ssl_select_next_proto(out, outlen, proto.as_bytes.as_ptr, 3_u32, in_p, inlen)
  end
  if rc == OPENSSL_NPN_NEGOTIATED then SSL_TLSEXT_ERR_OK else SSL_TLSEXT_ERR_NOACK end
end

def ssl_connect_retry(s: RawPtr) -> Int32
  retries = 0
  while retries < SSL_WANT_IO_MAX_RETRIES
    openssl_clear_errors!()
    rc = trusted(reason: "SSL_connect performs TLS client handshake on valid SSL handle") do
      ssl.ssl_connect(s)
    end
    return rc if rc == 1_i32
    serr = trusted(reason: "SSL_get_error inspects SSL_connect return code") do
      ssl.ssl_get_error(s, rc)
    end
    if serr == SSL_ERROR_WANT_READ || serr == SSL_ERROR_WANT_WRITE
      retries += 1
      next
    end
    return rc
  end
  -1_i32
end

def ssl_accept_retry(s: RawPtr) -> Int32
  retries = 0
  while retries < SSL_WANT_IO_MAX_RETRIES
    openssl_clear_errors!()
    rc = trusted(reason: "SSL_accept performs TLS server handshake on valid SSL handle") do
      ssl.ssl_accept(s)
    end
    return rc if rc == 1_i32
    serr = trusted(reason: "SSL_get_error inspects SSL_accept return code") do
      ssl.ssl_get_error(s, rc)
    end
    if serr == SSL_ERROR_WANT_READ || serr == SSL_ERROR_WANT_WRITE
      retries += 1
      next
    end
    return rc
  end
  -1_i32
end

def encode_alpn_wire(protos: Array[String]) -> Result[Array[UInt8], TlsError]
  out = Array[UInt8].new
  n = protos.size.to_int
  i = 0
  while i < n
    p = protos[i].as_str
    plen = p.size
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
      min_version: 0x0303_u16,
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
      min_version: 0x0303_u16,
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
    retries = 0
    while retries < SSL_WANT_IO_MAX_RETRIES
      openssl_clear_errors!()
      n = trusted(reason: "buf is resized to want bytes and @ssl is an active OpenSSL handle") do
        ssl.ssl_read(@ssl, buf.as_mut_ptr, want32)
      end
      if n > 0_i32
        buf.resize!(n.to_i64.to_size)
        return Ok(n.to_i64)
      end
      ssl_err = trusted(reason: "SSL_get_error inspects result of SSL_read on active handle") do
        ssl.ssl_get_error(@ssl, n)
      end
      if ssl_err == SSL_ERROR_WANT_READ || ssl_err == SSL_ERROR_WANT_WRITE
        retries += 1
        next
      end
      buf.resize!(0_u64)
      if ssl_err == SSL_ERROR_ZERO_RETURN
        return Ok(0)
      end
      q_err = trusted(reason: "ERR_get_error checks OpenSSL error queue after SSL_read") do
        call_err_get_error()
      end
      if ssl_err == SSL_ERROR_SYSCALL && q_err == 0_u64
        return Err(IoError.unexpected_eof("TlsError: unexpected EOF without close_notify (possible TLS truncation)"))
      end
      if q_err != 0_u64
        msg = openssl_format_err(q_err)
        return Err(IoError.other("TlsError: tls read failed: #{msg}"))
      end
      return Err(IoError.other("TlsError: tls read failed (ssl_err=#{ssl_err.to_i64})"))
    end
    buf.resize!(0_u64)
    Err(IoError.new_kind(IoErrorKind::WouldBlock, "TlsError: tls read exceeded WANT_READ/WANT_WRITE retry limit"))
  end
end

impl Writer for TlsStream
  pub def write!(data: Bytes) -> Result[Int64, IoError]
    return Err(IoError.invalid("tls write on closed stream")) if @closed || Ffi.null?(@ssl)
    len = data.size.to_i64
    return Ok(0) if len == 0
    chunk = if len > 2147483647 then 2147483647 else len end
    chunk32: Int32 = chunk
    retries = 0
    while retries < SSL_WANT_IO_MAX_RETRIES
      openssl_clear_errors!()
      n = trusted(reason: "data.as_ptr points to at least chunk valid bytes and @ssl is an active OpenSSL handle") do
        ssl.ssl_write(@ssl, data.as_ptr, chunk32)
      end
      if n > 0_i32
        return Ok(n.to_i64)
      end
      ssl_err = trusted(reason: "SSL_get_error inspects result of SSL_write on active handle") do
        ssl.ssl_get_error(@ssl, n)
      end
      if ssl_err == SSL_ERROR_WANT_READ || ssl_err == SSL_ERROR_WANT_WRITE
        retries += 1
        next
      end
      err = openssl_last_error("tls write failed (ssl_err=#{ssl_err.to_i64})")
      return Err(IoError.other(err.detail))
    end
    Err(IoError.new_kind(IoErrorKind::WouldBlock, "TlsError: tls write exceeded WANT_READ/WANT_WRITE retry limit"))
  end

  pub def flush! -> Result[Unit, IoError]
    return Err(IoError.invalid("tls flush on closed stream")) if @closed || Ffi.null?(@ssl)
    Ok(Unit)
  end
end

impl TlsStream
  # Connects a TLS 1.2 / 1.3 client to `host:port` using `config`.
  pub def connect(host: StrView, port: Int64, config: TlsConfig) -> Result[TlsStream, TlsError]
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
    _ = trusted(reason: "SSL_CTX_ctrl sets minimum TLS protocol version and auto-retry on valid SSL_CTX") do
      _ = call_ssl_ctx_ctrl(ctx, SSL_CTRL_SET_MIN_PROTO_VERSION, min_ver, Ffi.null)
      _ = call_ssl_ctx_ctrl(ctx, SSL_CTRL_MODE, SSL_MODE_AUTO_RETRY, Ffi.null)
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
      rc_chk = trusted(reason: "SSL_CTX_check_private_key validates client cert and private key match") do
        ssl.ssl_ctx_check_private_key(ctx)
      end
      if rc_chk != 1_i32
        err = openssl_last_error("SSL_CTX_check_private_key failed (client cert/key mismatch)")
        trusted(reason: "freeing SSL_CTX on key mismatch") do ssl.ssl_ctx_free(ctx) end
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

    sni_str = if config.sni.empty? then host.to_string else config.sni.clone end
    if !sni_str.empty?
      is_ip = is_ip_literal?(sni_str)
      if !is_ip
        # RFC 6066 §3: SNI MUST contain a DNS hostname, never a literal IPv4/IPv6 address
        _ = trusted(reason: "SSL_ctrl sets SNI DNS hostname using NUL-terminated CStr") do
          call_ssl_ctrl_sni(s, SSL_CTRL_SET_TLSEXT_HOSTNAME, TLSEXT_NAMETYPE_HOST_NAME, sni_str.as_cstr)
        end
      end
      if config.verify_peer
        if !is_ip
          rc_host = trusted(reason: "SSL_set1_host configures expected certificate DNS hostname") do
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
        else
          ip_clean = strip_ip_brackets(sni_str).to_string
          vparam = trusted(reason: "SSL_get0_param returns borrowed X509_VERIFY_PARAM for active SSL handle") do
            ssl.ssl_get0_param(s)
          end
          if Ffi.null?(vparam)
            trusted(reason: "freeing SSL and SSL_CTX when SSL_get0_param is null (fail closed)") do
              ssl.ssl_free(s)
              ssl.ssl_ctx_free(ctx)
            end
            close_fd_raw!(raw_fd)
            return Err(TlsError.of("TLS IP verification failed: SSL_get0_param returned null"))
          end
          rc_ip = trusted(reason: "X509_VERIFY_PARAM_set1_ip_asc validates peer certificate IP SAN") do
            crypto.x509_verify_param_set1_ip_asc(vparam, ip_clean.as_cstr)
          end
          if rc_ip != 1_i32
            err = openssl_last_error("X509_VERIFY_PARAM_set1_ip_asc('#{ip_clean}') failed")
            trusted(reason: "freeing SSL and SSL_CTX on IP verify setup error") do
              ssl.ssl_free(s)
              ssl.ssl_ctx_free(ctx)
            end
            close_fd_raw!(raw_fd)
            return Err(err)
          end
        end
      end
    end

    rc_conn = ssl_connect_retry(s)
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
      peer_cert = trusted(reason: "SSL_get1_peer_certificate verifies peer actually presented a certificate") do
        ssl.ssl_get1_peer_certificate(s)
      end
      if Ffi.null?(peer_cert)
        trusted(reason: "shutting down and freeing SSL when peer presented no certificate") do
          ssl.ssl_shutdown(s)
          ssl.ssl_free(s)
          ssl.ssl_ctx_free(ctx)
        end
        close_fd_raw!(raw_fd)
        return Err(TlsError.of("TLS peer certificate verification failed: peer presented no certificate"))
      end
      trusted(reason: "freeing owned X509 reference returned by SSL_get1_peer_certificate") do
        crypto.x509_free(peer_cert)
      end
      vr = call_ssl_get_verify_result(s)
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

  pub def connect_default(host: StrView, port: Int64) -> Result[TlsStream, TlsError]
    cfg = TlsConfig.default(host)
    TlsStream.connect(host, port, cfg)
  end

  # Performs a TLS server handshake on an accepted `tcp_fd` (takes ownership of `tcp_fd`).
  pub def accept(tcp_fd: Int32, cert_file: StrView, key_file: StrView) -> Result[TlsStream, TlsError]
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
      _ = call_ssl_ctx_ctrl(ctx, SSL_CTRL_SET_MIN_PROTO_VERSION, VER_1_2, Ffi.null)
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

    rc_chk = trusted(reason: "SSL_CTX_check_private_key validates server cert and key match") do
      ssl.ssl_ctx_check_private_key(ctx)
    end
    if rc_chk != 1_i32
      err = openssl_last_error("SSL_CTX_check_private_key failed (server cert/key mismatch)")
      trusted(reason: "freeing server SSL_CTX on key mismatch") do ssl.ssl_ctx_free(ctx) end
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

    rc_acc = ssl_accept_retry(s)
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
  pub def accept_stream(take stream: TcpStream, cert_file: StrView, key_file: StrView) -> Result[TlsStream, TlsError]
    raw_fd = stream.into_raw_fd!
    TlsStream.accept(raw_fd, cert_file, key_file)
  end

  # Reads from the TLS stream, returning typed `TlsError` on truncation or protocol error.
  pub def read_tls!(mut buf: Array[UInt8], max_len: Int64) -> Result[Int64, TlsError]
    res = read!(mut buf, max_len)
    if res.ok?
      Ok(res.unwrap)
    else
      e = res.unwrap_err
      Err(TlsError.with_code(e.os_code.to_i64, e.detail))
    end
  end

  pub def set_timeouts!(read_ms: Int64, write_ms: Int64) -> Result[Unit, IoError]
    return Err(IoError.invalid("tls set_timeouts on closed stream")) if @closed || @fd < 0_i32
    r32: Int32 = read_ms
    w32: Int32 = write_ms
    rc = trusted(reason: "dm_net_set_timeouts configures SO_RCVTIMEO/SO_SNDTIMEO on owned TLS socket fd") do
      dm_rt.tls_rt_set_timeouts(@fd, r32, w32)
    end
    if rc < 0_i32
      return Err(IoError.from_errno_ctx(rc, "tls set_timeouts"))
    end
    Ok(Unit)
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
    mut sb = String.with_capacity(n)
    i = 0
    while i < n
      sb.push_byte!(raw[i])
      i += 1
    end
    Ok(sb)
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

  pub def write_all_str!(s: StrView) -> Result[Unit, IoError]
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
# 6B. Reusable TLS Server Configuration & Acceptor (`TlsServerConfig`, `TlsAcceptor`)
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
      min_version: 0x0303_u16,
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
      min_version: 0x0303_u16,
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
end

# Reusable TLS server acceptor holding a single shared `SSL_CTX` across all accepted connections.
pub struct TlsAcceptor
  ctx: RawPtr
  closed: Bool
  handshake_timeout_ms: Int64
end

impl Drop for TlsAcceptor
  def drop!
    close!
  end
end

def load_pem_memory_into_ctx(ctx: RawPtr, cert_pem: StrView, key_pem: StrView) -> Result[Unit, TlsError]
  clen = cert_pem.size
  klen = key_pem.size
  if clen <= 0 || clen > 16777216 || klen <= 0 || klen > 16777216
    return Err(TlsError.of("TlsAcceptor: invalid PEM buffer size"))
  end

  openssl_clear_errors!()
  # SAFETY (L3 pinned borrow): `BIO_new_mem_buf` does NOT copy `cert_pem`; `cert_pem` must remain
  # alive and unmutated for the entire lifetime of `cbio` until `BIO_free(cbio)` below.
  cbio = trusted(reason: "BIO_new_mem_buf creates read-only BIO borrowing cert_pem until BIO_free(cbio)") do
    crypto.bio_new_mem_buf(cert_pem.as_bytes.as_ptr, clen.to_i32)
  end
  if Ffi.null?(cbio)
    return Err(openssl_last_error("BIO_new_mem_buf (cert) failed"))
  end

  leaf = trusted(reason: "PEM_read_bio_X509 parses leaf X509 certificate from memory BIO") do
    crypto.pem_read_bio_x509(cbio, Ffi.null, Ffi.null, Ffi.null)
  end
  if Ffi.null?(leaf)
    err = openssl_last_error("PEM_read_bio_X509 failed to parse certificate")
    trusted(reason: "freeing cert BIO on parse failure") do _ = crypto.bio_free(cbio) end
    return Err(err)
  end

  rc_cert = trusted(reason: "SSL_CTX_use_certificate installs parsed leaf X509 cert (refcounted)") do
    ssl.ssl_ctx_use_certificate(ctx, leaf)
  end
  trusted(reason: "X509_free releases local reference to leaf certificate") do
    crypto.x509_free(leaf)
  end
  if rc_cert != 1_i32
    err = openssl_last_error("SSL_CTX_use_certificate failed")
    trusted(reason: "freeing cert BIO on SSL_CTX_use_certificate failure") do _ = crypto.bio_free(cbio) end
    return Err(err)
  end

  # Load any additional intermediate CA certificates from the PEM chain
  while true
    extra = trusted(reason: "PEM_read_bio_X509 parses optional chain certificate from memory BIO") do
      crypto.pem_read_bio_x509(cbio, Ffi.null, Ffi.null, Ffi.null)
    end
    break if Ffi.null?(extra)
    rc_chain = trusted(reason: "SSL_CTX_ctrl(SSL_CTRL_EXTRA_CHAIN_CERT) adds intermediate chain cert") do
      call_ssl_ctx_ctrl(ctx, SSL_CTRL_EXTRA_CHAIN_CERT, 0, extra)
    end
    if rc_chain != 1
      err = openssl_last_error("SSL_CTX_add_extra_chain_cert failed")
      trusted(reason: "freeing extra chain X509 and cert BIO on failure") do
        crypto.x509_free(extra)
        _ = crypto.bio_free(cbio)
      end
      return Err(err)
    end
  end
  openssl_clear_errors!()
  trusted(reason: "BIO_free releases cert memory BIO") do _ = crypto.bio_free(cbio) end

  kbio = trusted(reason: "BIO_new_mem_buf creates read-only BIO over key_pem bytes") do
    crypto.bio_new_mem_buf(key_pem.as_bytes.as_ptr, klen.to_i32)
  end
  if Ffi.null?(kbio)
    return Err(openssl_last_error("BIO_new_mem_buf (key) failed"))
  end

  pkey = trusted(reason: "PEM_read_bio_PrivateKey parses private key from memory BIO") do
    crypto.pem_read_bio_private_key(kbio, Ffi.null, Ffi.null, Ffi.null)
  end
  trusted(reason: "BIO_free releases key memory BIO") do _ = crypto.bio_free(kbio) end
  if Ffi.null?(pkey)
    return Err(openssl_last_error("PEM_read_bio_PrivateKey failed to parse private key"))
  end

  rc_key = trusted(reason: "SSL_CTX_use_PrivateKey installs parsed private key (refcounted)") do
    ssl.ssl_ctx_use_private_key(ctx, pkey)
  end
  trusted(reason: "EVP_PKEY_free releases local reference to private key") do
    crypto.evp_pkey_free(pkey)
  end
  if rc_key != 1_i32
    return Err(openssl_last_error("SSL_CTX_use_PrivateKey failed"))
  end
  Ok(Unit)
end

impl TlsAcceptor
  # Creates ONE reusable OpenSSL `SSL_CTX` configured from `TlsServerConfig`.
  pub def bind(config: TlsServerConfig) -> Result[TlsAcceptor, TlsError]
    if !config.valid?
      return Err(TlsError.of("TlsAcceptor: invalid TlsServerConfig (require TLS 1.2+, cert+key, and CA for mTLS)"))
    end

    openssl_clear_errors!()
    meth = trusted(reason: "TLS_server_method returns static OpenSSL server SSL_METHOD") do
      ssl.tls_server_method
    end
    if Ffi.null?(meth)
      return Err(openssl_last_error("TLS_server_method failed"))
    end

    ctx = trusted(reason: "SSL_CTX_new allocates reusable OpenSSL server context") do
      ssl.ssl_ctx_new(meth)
    end
    if Ffi.null?(ctx)
      return Err(openssl_last_error("SSL_CTX_new (TlsAcceptor) failed"))
    end

    min_v = if config.min_version.to_i64 < VER_1_2 then VER_1_2 else config.min_version.to_i64 end
    _ = trusted(reason: "SSL_CTX_ctrl configures minimum TLS version (>= 1.2) and auto-retry") do
      _ = call_ssl_ctx_ctrl(ctx, SSL_CTRL_SET_MIN_PROTO_VERSION, min_v, Ffi.null)
      _ = call_ssl_ctx_ctrl(ctx, SSL_CTRL_MODE, SSL_MODE_AUTO_RETRY, Ffi.null)
    end

    if config.session_cache
      sid_ctx = "demantoid-tls"
      _ = trusted(reason: "SSL_CTX_ctrl enables server session caching and sets session ID context") do
        call_ssl_ctx_ctrl(ctx, SSL_CTRL_SET_SESS_CACHE_MODE, SSL_SESS_CACHE_SERVER, Ffi.null)
        ssl.ssl_ctx_set_session_id_context(ctx, sid_ctx.as_bytes.as_ptr, 13_u32)
      end
    end

    if !config.cert_pem.empty? && !config.key_pem.empty?
      mem_res = load_pem_memory_into_ctx(ctx, config.cert_pem, config.key_pem)
      if mem_res.err?
        trusted(reason: "freeing SSL_CTX after PEM memory load error") do ssl.ssl_ctx_free(ctx) end
        return Err(mem_res.unwrap_err)
      end
    else
      rc_cert = trusted(reason: "SSL_CTX_use_certificate_chain_file loads server PEM cert chain") do
        ssl.ssl_ctx_use_certificate_chain_file(ctx, config.cert_file.as_cstr)
      end
      if rc_cert != 1_i32
        err = openssl_last_error("SSL_CTX_use_certificate_chain_file('#{config.cert_file}') failed")
        trusted(reason: "freeing SSL_CTX on cert load error") do ssl.ssl_ctx_free(ctx) end
        return Err(err)
      end
      rc_key = trusted(reason: "SSL_CTX_use_PrivateKey_file loads server PEM private key") do
        ssl.ssl_ctx_use_private_key_file(ctx, config.key_file.as_cstr, SSL_FILETYPE_PEM)
      end
      if rc_key != 1_i32
        err = openssl_last_error("SSL_CTX_use_PrivateKey_file('#{config.key_file}') failed")
        trusted(reason: "freeing SSL_CTX on key load error") do ssl.ssl_ctx_free(ctx) end
        return Err(err)
      end
    end

    # Fail fast if private key does not match the loaded certificate
    rc_chk = trusted(reason: "SSL_CTX_check_private_key validates certificate/key correspondence") do
      ssl.ssl_ctx_check_private_key(ctx)
    end
    if rc_chk != 1_i32
      err = openssl_last_error("SSL_CTX_check_private_key failed (certificate and private key mismatch)")
      trusted(reason: "freeing SSL_CTX on cert/key mismatch") do ssl.ssl_ctx_free(ctx) end
      return Err(err)
    end

    # Configure ALPN server protocol selection callback
    if !config.alpn.empty?
      has_h2 = false
      has_h1 = false
      ai = 0
      while ai < config.alpn.size.to_int
        ap = config.alpn[ai].as_str
        if ap == "h2"
          has_h2 = true
        elsif ap == "http/1.1"
          has_h1 = true
        end
        ai += 1
      end
      if has_h2 && has_h1
        trusted(reason: "SSL_CTX_set_alpn_select_cb registers static h2+http/1.1 ALPN selector") do
          ssl.ssl_ctx_set_alpn_select_cb(ctx, alpn_select_h2_http11, Ffi.null)
        end
      elsif has_h2
        trusted(reason: "SSL_CTX_set_alpn_select_cb registers static h2 ALPN selector") do
          ssl.ssl_ctx_set_alpn_select_cb(ctx, alpn_select_h2, Ffi.null)
        end
      else
        trusted(reason: "SSL_CTX_set_alpn_select_cb registers static http/1.1 ALPN selector") do
          ssl.ssl_ctx_set_alpn_select_cb(ctx, alpn_select_http11, Ffi.null)
        end
      end
    end

    # Optional mTLS client certificate authentication
    if config.require_client_cert
      if !config.client_ca_file.empty?
        rc_ca = trusted(reason: "SSL_CTX_load_verify_file loads client CA file for mTLS") do
          ssl.ssl_ctx_load_verify_file(ctx, config.client_ca_file.as_cstr)
        end
        if rc_ca != 1_i32
          err = openssl_last_error("SSL_CTX_load_verify_file('#{config.client_ca_file}') failed")
          trusted(reason: "freeing SSL_CTX on mTLS CA load error") do ssl.ssl_ctx_free(ctx) end
          return Err(err)
        end
      end
      if !config.client_ca_dir.empty?
        rc_dir = trusted(reason: "SSL_CTX_load_verify_dir loads client CA dir for mTLS") do
          ssl.ssl_ctx_load_verify_dir(ctx, config.client_ca_dir.as_cstr)
        end
        if rc_dir != 1_i32
          err = openssl_last_error("SSL_CTX_load_verify_dir('#{config.client_ca_dir}') failed")
          trusted(reason: "freeing SSL_CTX on mTLS CA dir load error") do ssl.ssl_ctx_free(ctx) end
          return Err(err)
        end
      end
      verify_flags: Int32 = SSL_VERIFY_PEER | SSL_VERIFY_FAIL_IF_NO_PEER_CERT
      trusted(reason: "SSL_CTX_set_verify enforces mandatory client certificate verification (mTLS)") do
        ssl.ssl_ctx_set_verify(ctx, verify_flags, Ffi.null)
      end
    end

    Ok(TlsAcceptor.new(ctx: ctx, closed: false, handshake_timeout_ms: config.handshake_timeout_ms))
  end

  pub def from_pem_files(cert_file: StrView, key_file: StrView) -> Result[TlsAcceptor, TlsError]
    TlsAcceptor.bind(TlsServerConfig.from_pem_files(cert_file, key_file))
  end

  pub def from_pem_memory(cert_pem: StrView, key_pem: StrView) -> Result[TlsAcceptor, TlsError]
    TlsAcceptor.bind(TlsServerConfig.from_pem_memory(cert_pem, key_pem))
  end

  # Accepts a TLS server connection on `tcp_fd` reusing this acceptor's shared `SSL_CTX` (takes ownership of `tcp_fd`).
  pub def accept_fd(tcp_fd: Int32) -> Result[TlsStream, TlsError]
    if @closed || Ffi.null?(@ctx)
      close_fd_raw!(tcp_fd)
      return Err(TlsError.of("TlsAcceptor: acceptor is closed"))
    end
    trusted(reason: "@ctx is owned by this live TlsAcceptor and stays alive during accept_fd_shared") do
      TlsAcceptor.accept_fd_shared(@ctx, @handshake_timeout_ms, tcp_fd)
    end
  end

  # Thread-safe helper accepting on a shared `SSL_CTX` borrowed from a live `TlsAcceptor` (e.g. inside `task_scope`).
  pub trusted def accept_fd_shared(shared_ctx: RawPtr, handshake_timeout_ms: Int64, tcp_fd: Int32) -> Result[TlsStream, TlsError]
    if Ffi.null?(shared_ctx)
      close_fd_raw!(tcp_fd)
      return Err(TlsError.of("TlsAcceptor: null shared SSL_CTX"))
    end
    if tcp_fd < 0_i32
      return Err(TlsError.of("TlsAcceptor: invalid socket fd"))
    end
    if handshake_timeout_ms > 0
      t32: Int32 = handshake_timeout_ms
      _ = trusted(reason: "dm_net_set_timeouts applies TLS handshake timeout on accepted fd") do
        dm_rt.tls_rt_set_timeouts(tcp_fd, t32, t32)
      end
    end

    openssl_clear_errors!()
    # SSL_new increments OpenSSL's internal refcount on shared_ctx; SSL_free decrements it.
    s = trusted(reason: "SSL_new creates server SSL session sharing acceptor SSL_CTX") do
      ssl.ssl_new(shared_ctx)
    end
    if Ffi.null?(s)
      err = openssl_last_error("SSL_new (TlsAcceptor) failed")
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    rc_fd = trusted(reason: "SSL_set_fd binds accepted socket fd to server SSL session") do
      ssl.ssl_set_fd(s, tcp_fd)
    end
    if rc_fd != 1_i32
      err = openssl_last_error("SSL_set_fd (TlsAcceptor) failed")
      trusted(reason: "freeing SSL on set_fd failure") do ssl.ssl_free(s) end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    rc_acc = ssl_accept_retry(s)
    if rc_acc != 1_i32
      err = openssl_last_error("TLS server handshake (TlsAcceptor::accept_fd) failed")
      trusted(reason: "freeing SSL on handshake failure") do ssl.ssl_free(s) end
      close_fd_raw!(tcp_fd)
      return Err(err)
    end

    # ctx is Ffi.null because TlsAcceptor owns the SSL_CTX handle (OpenSSL refcount keeps it alive until SSL_free).
    Ok(TlsStream.new(ctx: Ffi.null, ssl: s, fd: tcp_fd, closed: false))
  end

  # Consumes an accepted `TcpStream` and upgrades it to a server `TlsStream` reusing the shared `SSL_CTX`.
  pub def accept(take stream: TcpStream) -> Result[TlsStream, TlsError]
    raw_fd = stream.into_raw_fd!
    accept_fd(raw_fd)
  end

  pub trusted def raw_ctx -> RawPtr
    @ctx
  end

  pub def open? -> Bool
    !@closed && !Ffi.null?(@ctx)
  end

  pub def close!
    return if @closed
    @closed = true
    if !Ffi.null?(@ctx)
      trusted(reason: "TlsAcceptor::close! frees owned shared SSL_CTX handle once") do
        ssl.ssl_ctx_free(@ctx)
      end
      @ctx = Ffi.null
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
